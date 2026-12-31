/**
 * Floating MiniPlayer bar aligned 1:1 with `src/controls.rs::mini`,
 * `src/controls/progress.rs::MiniProgress`, and `src/app/overlay_motion.rs`.
 *
 * Key properties:
 * - Two-layer composite transforms:
 *   1. Outer layer drives 160ms fade-in/out + 16dp vertical travel, freezing the last rendered
 *      snapshot during exit so content never blanks abruptly.
 *   2. Inner layer binds `navMiniShiftSlot` from `NavigationBar` for 1:1 lockstep vertical
 *      continuity with the phone bottom bar (zero 1-frame teleport).
 * - Horizontal swipe on the non-dormant main area translates visual content via an isolated
 *   `dragMatrix` Slot (`clamp(dx * 0.4, -36, 36)`), springs back in 160ms on release, and emits
 *   `player.next` / `player.prev` when horizontal displacement reaches `>= 48dp`.
 * - Transport buttons reuse `controlsEvent({ type: 'mini', ... })` directly.
 */

import {
  ClipScope,
  HitMode,
  NodeShapeKind,
  PaintStyle,
  SlotKind,
  skia,
  taffy,
  type Color4f,
  type DrawOp,
  type SlotHandle,
  type TaffyStyle,
  type VisualSpec,
} from '@lim/ui-core';
import {
  For,
  LimNode,
  Show,
  computed,
  createSlot,
  fixed,
  signal,
  untrack,
  watch,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import {
  A11yRole,
  DragPhase,
  autoBounds,
  makeVisual,
  rectShape,
  rrectShape,
  shapeOp,
  useInteractive,
  type DragEvent,
  type InteractionRegistry,
} from '@lim/signals-widgets';
import { Icon } from '../components/Icon';
import { Image } from '../components/Image';
import { Text } from '../components/Text';
import type { IconName } from '../components/icons/lucide';
import { controlsEvent } from '../features/playback/controls';
import { emitUiIntent, type UiIntentCommand } from '../native/uiIntents';
import type { ChromeStore, DockRect, MiniPlayerProjection } from '../stores/chrome';
import { DURATION, easeCurve } from '../theme/motion';
import { NARROW_BREAKPOINT, color4f, resolvePalette } from '../theme/tokens';

export interface MiniPlayerProps {
  readonly store: ChromeStore;
  readonly interactions: InteractionRegistry;
  readonly navMiniShiftSlot: SlotHandle<'matrix'>;
}

export interface MiniPlayerHandle {
  readonly node: LimChild;
  readonly sample: (nowMs: number) => boolean;
  readonly active: () => boolean;
  readonly visible: () => boolean;
  readonly miniMatrixSlot: SlotHandle<'matrix'>;
}

const FADE_DURATION_MS = DURATION.standard; // 160 ms
const DRAG_RETURN_DURATION_MS = DURATION.standard; // 160 ms
const MINI_TRAVEL_DP = 16;
const SWIPE_SLOP_DP = 6;
const SWIPE_TRIGGER_DP = 48;
const SWIPE_OFFSET_FACTOR = 0.4;
const SWIPE_MAX_OFFSET_DP = 36;
const PROGRESS_GLIDE_MS = 260;
const PROGRESS_REBASE_MS = 245;
const PULSE_PERIOD_MS = 1920;
const BUTTON_ICON_SIZE_DP = 17.6;

interface MiniControlItem {
  readonly key: string;
  readonly icon: IconName;
  readonly intent: string | null;
  readonly tone: string;
  readonly a11yLabel: string;
}

interface MiniLayoutMetrics {
  readonly border: number;
  readonly radius: number;
  readonly padLeft: number;
  readonly padRight: number;
  readonly gap: number;
  readonly coverW: number;
  readonly coverH: number;
  readonly coverRadius: number;
  readonly compact: boolean;
  readonly buttonSize: number;
  readonly buttonGap: number;
  readonly controlsWidth: number;
  readonly mainLeft: number;
  readonly controlsLeft: number;
  readonly mainW: number;
  readonly railWidth: number;
}

interface MiniDisplaySnapshot {
  readonly rect: DockRect;
  readonly viewportWidth: number;
  readonly mini: MiniPlayerProjection;
  readonly buttons: readonly MiniControlItem[];
  readonly extra: string;
  readonly error: boolean;
  readonly animate: boolean;
}

function clamp(v: number, lo: number, hi: number): number {
  return Math.max(lo, Math.min(hi, v));
}

function progressRatio(positionMs: number, durationMs: number): number {
  if (!Number.isFinite(durationMs) || durationMs <= 0) return 0;
  if (!Number.isFinite(positionMs) || positionMs <= 0) return 0;
  return clamp(positionMs / durationMs, 0, 1);
}

function mapMiniIntentCommand(intent: string | null): UiIntentCommand | null {
  switch (intent) {
    case 'toggle':
      return 'player.toggle';
    case 'next':
      return 'player.next';
    case 'sleep':
      return 'player.sleep';
    case 'queue':
      return 'player.queue';
    case 'close':
      return 'player.close';
    default:
      return null;
  }
}

function toIconName(raw: string): IconName {
  switch (raw) {
    case 'play':
    case 'pause':
    case 'next':
    case 'history':
    case 'queue':
    case 'close':
      return raw;
    default:
      return 'play';
  }
}

function controlKeyFor(icon: string, intent: string | null, index: number): string {
  if (intent === 'toggle' || icon === 'play' || icon === 'pause') return 'toggle';
  if (intent === 'next' || icon === 'next') return 'next';
  if (intent === 'sleep' || icon === 'history') return 'sleep';
  if (intent === 'queue' || icon === 'queue') return 'queue';
  if (intent === 'close' || icon === 'close') return 'close';
  return `btn:${index}`;
}

function a11yLabelFor(icon: string, intent: string | null): string {
  if (intent === 'toggle' || icon === 'play' || icon === 'pause') {
    return icon === 'play' ? '播放' : '暂停';
  }
  if (intent === 'next' || icon === 'next') return '下一个';
  if (intent === 'sleep' || icon === 'history') return '定时关闭';
  if (intent === 'queue' || icon === 'queue') return '播放队列';
  if (intent === 'close' || icon === 'close') return '关闭迷你播放器';
  return icon;
}

function computeMiniLayout(
  viewportWidth: number,
  rect: DockRect,
  coarse: boolean,
  buttonCount: number,
): MiniLayoutMetrics {
  const mobile = viewportWidth <= NARROW_BREAKPOINT;
  const h = rect.height;
  const w = rect.width;
  const cover = clamp(h * 0.5 + 8, 36, 44);
  const border = mobile ? 0 : 1;
  const radius = mobile ? h * 0.5 : 24;
  const padLeft = mobile ? 8 : 10;
  const padRight = mobile ? 10 : 12;
  const gap = mobile ? 8 : 14;
  const coverW = mobile ? cover : 60;
  const coverH = mobile ? cover : 36;
  const coverRadius = mobile ? coverH * 0.5 : 12;
  const buttonSize = mobile || coarse ? 44 : 36;
  const buttonGap = mobile ? 0 : 4;
  const controlsWidth = buttonCount > 0 ? buttonCount * (buttonSize + buttonGap) - buttonGap : 0;
  const mainLeft = border + padLeft;
  const controlsLeft = w - border - padRight - controlsWidth;
  const mainW = Math.max(0, controlsLeft - gap - mainLeft);
  const railWidth = Math.max(1, w - 2 * radius);

  return {
    border,
    radius,
    padLeft,
    padRight,
    gap,
    coverW,
    coverH,
    coverRadius,
    compact: mobile,
    buttonSize,
    buttonGap,
    controlsWidth,
    mainLeft,
    controlsLeft,
    mainW,
    railWidth,
  };
}

function buildMiniSnapshot(
  viewportWidth: number,
  rect: DockRect,
  mini: MiniPlayerProjection,
  reduced: boolean,
): MiniDisplaySnapshot {
  const mobile = viewportWidth <= NARROW_BREAKPOINT;
  const plan = controlsEvent({
    type: 'mini',
    mobile,
    dormant: mini.dormant,
    paused: mini.paused,
    ended: mini.ended,
    loading: mini.loading,
    error: mini.error,
    reduced,
    canNext: mini.canNext,
    queue: mini.queue,
    sleepMode: mini.sleepMode,
    sleepLabel: mini.sleepLabel.trim().length > 0,
    fading: mini.sleepFading,
  });

  const rawLabel = plan.extra ?? mini.sleepLabel;
  const extra = rawLabel.length > 0 ? `· ${rawLabel}` : '';

  const buttons: MiniControlItem[] = plan.buttons.map((btn, idx) => ({
    key: controlKeyFor(btn.icon, btn.intent, idx),
    icon: toIconName(btn.icon),
    intent: btn.intent,
    tone: btn.tone,
    a11yLabel: a11yLabelFor(btn.icon, btn.intent),
  }));

  return {
    rect,
    viewportWidth,
    mini,
    buttons,
    extra,
    error: plan.error,
    animate: plan.animate,
  };
}

class FadeMotion {
  shown: boolean;
  value: number;
  from: number;
  private startMs: number | null = null;
  private running = false;

  constructor(initialShown: boolean) {
    this.shown = initialShown;
    this.value = initialShown ? 1 : 0;
    this.from = this.value;
  }

  sync(nextShown: boolean, reduced: boolean): void {
    if (reduced) {
      this.shown = nextShown;
      this.value = nextShown ? 1 : 0;
      this.from = this.value;
      this.startMs = null;
      this.running = false;
      return;
    }
    if (nextShown !== this.shown) {
      this.from = this.value;
      this.shown = nextShown;
      this.startMs = null;
      const target = nextShown ? 1 : 0;
      this.running = Math.abs(this.from - target) > 1e-4;
    }
  }

  active(): boolean {
    return this.running;
  }

  step(nowMs: number, reduced: boolean): number {
    const target = this.shown ? 1 : 0;
    if (!this.running) {
      this.value = target;
      return this.value;
    }
    if (reduced) {
      this.value = target;
      this.from = target;
      this.startMs = null;
      this.running = false;
      return this.value;
    }
    if (this.startMs === null) {
      this.startMs = nowMs;
      return this.value;
    }
    const elapsed = Math.max(0, nowMs - this.startMs);
    if (elapsed >= FADE_DURATION_MS) {
      this.value = target;
      this.from = target;
      this.startMs = null;
      this.running = false;
      return this.value;
    }
    const t = easeCurve(elapsed / FADE_DURATION_MS);
    this.value = this.from + (target - this.from) * t;
    return this.value;
  }
}

class DragReturnMotion {
  dx = 0;
  private releaseFrom = 0;
  private releaseStartMs: number | null = null;
  private releasing = false;

  setDirect(nextDx: number): void {
    const clamped = Number.isFinite(nextDx)
      ? clamp(nextDx, -SWIPE_MAX_OFFSET_DP, SWIPE_MAX_OFFSET_DP)
      : 0;
    this.dx = clamped;
    this.releaseFrom = clamped;
    this.releaseStartMs = null;
    this.releasing = false;
  }

  release(reduced: boolean): void {
    if (reduced || Math.abs(this.dx) <= 1e-4) {
      this.reset();
      return;
    }
    if (!this.releasing) {
      this.releaseFrom = this.dx;
      this.releaseStartMs = null;
      this.releasing = true;
    }
  }

  reset(): void {
    this.dx = 0;
    this.releaseFrom = 0;
    this.releaseStartMs = null;
    this.releasing = false;
  }

  active(): boolean {
    return this.releasing;
  }

  step(nowMs: number, reduced: boolean): number {
    if (!this.releasing) {
      return this.dx;
    }
    if (reduced) {
      this.reset();
      return 0;
    }
    if (this.releaseStartMs === null) {
      this.releaseStartMs = nowMs;
      return this.dx;
    }
    const elapsed = Math.max(0, nowMs - this.releaseStartMs);
    if (elapsed >= DRAG_RETURN_DURATION_MS) {
      this.reset();
      return 0;
    }
    const t = easeCurve(elapsed / DRAG_RETURN_DURATION_MS);
    this.dx = this.releaseFrom * (1 - t);
    return this.dx;
  }
}

class ProgressGlideMotion {
  durationMs = 0;
  value = 0;
  private targetMs = 0;
  private from = 0;
  private to = 0;
  private startMs: number | null = null;
  private running = false;
  private trackKey = '';

  sync(
    title: string,
    coverAsset: string,
    positionMs: number,
    durationMs: number,
    dormant: boolean,
    reduced: boolean,
    nowMs: number,
  ): void {
    const key = `${title}\0${coverAsset}\0${durationMs}`;
    const target = progressRatio(positionMs, durationMs);
    if (key !== this.trackKey || dormant || reduced || durationMs <= 0) {
      this.trackKey = key;
      this.durationMs = durationMs;
      this.value = target;
      this.from = target;
      this.to = target;
      this.targetMs = positionMs;
      this.startMs = null;
      this.running = false;
      return;
    }

    if (Math.abs(target - this.to) <= 1e-6) {
      return;
    }

    const elapsed =
      this.startMs === null ? Number.POSITIVE_INFINITY : Math.max(0, nowMs - this.startMs);
    const jumped = target < this.to || Math.abs(positionMs - this.targetMs) > 1000;
    const nextCadence =
      this.running && elapsed >= PROGRESS_REBASE_MS && elapsed < PROGRESS_GLIDE_MS;
    if (!this.running || jumped || nextCadence) {
      this.from = this.value;
      this.to = target;
      this.targetMs = positionMs;
      this.startMs = null;
      this.running = Math.abs(this.from - this.to) > 1e-5;
    }
  }

  active(): boolean {
    return this.running;
  }

  step(nowMs: number, frozen: boolean, reduced: boolean): number {
    if (frozen) {
      this.running = false;
      this.startMs = null;
      return this.value;
    }
    if (!this.running) {
      return this.value;
    }
    if (reduced) {
      this.value = this.to;
      this.from = this.to;
      this.startMs = null;
      this.running = false;
      return this.value;
    }
    if (this.startMs === null) {
      this.startMs = nowMs;
      return this.value;
    }
    const elapsed = Math.max(0, nowMs - this.startMs);
    if (elapsed >= PROGRESS_GLIDE_MS) {
      this.value = this.to;
      this.from = this.to;
      this.startMs = null;
      this.running = false;
      return this.value;
    }
    const t = elapsed / PROGRESS_GLIDE_MS;
    this.value = this.from + (this.to - this.from) * t;
    return this.value;
  }
}

function loadingPulseAlpha(nowMs: number): number {
  const phase = (((nowMs % PULSE_PERIOD_MS) + PULSE_PERIOD_MS) % PULSE_PERIOD_MS) / PULSE_PERIOD_MS;
  const half = phase * 2;
  const tri = half <= 1 ? half : 2 - half;
  return 0.45 + 0.55 * easeCurve(tri);
}

export function MiniPlayer(scope: Scope, props: MiniPlayerProps): MiniPlayerHandle {
  const { store, interactions, navMiniShiftSlot } = props;
  const t = taffy();

  const palette = computed(() => resolvePalette(store.dark()));

  const wantVisible = computed<boolean>(() => {
    const m = store.mini();
    return m !== null && m.visible && !store.fullscreen();
  });

  // Initial snapshot & motion state.
  let initialized = untrack(store.synced);
  const initialWant = untrack(wantVisible);
  const initialMini = untrack(store.mini);
  const initialReduced = untrack(store.reduced);

  const fadeMotion = new FadeMotion(initialWant);
  const dragMotion = new DragReturnMotion();
  const progressMotion = new ProgressGlideMotion();

  const initialSnapshot: MiniDisplaySnapshot | null =
    initialWant && initialMini !== null
      ? buildMiniSnapshot(
          untrack(store.width),
          untrack(store.dock).mini,
          initialMini,
          initialReduced,
        )
      : null;

  if (initialMini !== null && initialWant) {
    progressMotion.sync(
      initialMini.title,
      initialMini.coverAsset,
      initialMini.positionMs,
      initialMini.durationMs,
      initialMini.dormant,
      initialReduced,
      untrack(store.nowMs),
    );
  }

  const displaySnapshotSig = signal<MiniDisplaySnapshot | null>(initialSnapshot);
  const exitingSig = signal<boolean>(false);
  const fadingSig = signal<boolean>(fadeMotion.active());

  // Scope-owned animation slots (zero layout reflow during enter/exit, swipe, and progress).
  const miniMatrixRef = createSlot(
    scope,
    SlotKind.Matrix,
    skia().Matrix.translate(0, MINI_TRAVEL_DP * (1 - fadeMotion.value)),
  );
  const miniAlphaRef = createSlot(scope, SlotKind.Scalar, fadeMotion.value);
  const dragMatrixRef = createSlot(scope, SlotKind.Matrix, skia().Matrix.identity());
  const progressMatrixRef = createSlot(
    scope,
    SlotKind.Matrix,
    skia().Matrix.scale(progressMotion.value, 1),
  );
  const progressAlphaRef = createSlot(scope, SlotKind.Scalar, 1);

  // Active pointer swipe tracking.
  let swipeActive = false;
  let swipeDragging = false;
  let swipeMoved = false;
  let swipeStartX = 0;
  let swipeStartY = 0;
  let swipeLastDx = 0;
  let swipeLastDy = 0;
  let suppressNextRestoreClick = false;

  function applySlots(nowMs: number): void {
    const a = fadeMotion.value;
    miniAlphaRef.set(a);
    const dy = MINI_TRAVEL_DP * (1 - a);
    miniMatrixRef.set(
      Math.abs(dy) > 1e-4 ? skia().Matrix.translate(0, dy) : skia().Matrix.identity(),
    );
    const dx = dragMotion.dx;
    dragMatrixRef.set(
      Math.abs(dx) > 1e-4 ? skia().Matrix.translate(dx, 0) : skia().Matrix.identity(),
    );
    progressMatrixRef.set(skia().Matrix.scale(progressMotion.value, 1));

    const snap = untrack(displaySnapshotSig);
    const pulsing =
      snap !== null &&
      snap.animate &&
      !untrack(exitingSig) &&
      !snap.mini.dormant &&
      progressMotion.value > 0;
    progressAlphaRef.set(pulsing ? loadingPulseAlpha(nowMs) : 1);

    const nextFading = fadeMotion.active();
    if (untrack(fadingSig) !== nextFading) {
      fadingSig(nextFading);
    }
  }

  function cancelSwipe(): void {
    const reduced = untrack(store.reduced);
    swipeActive = false;
    swipeDragging = false;
    swipeMoved = false;
    suppressNextRestoreClick = false;
    dragMotion.release(reduced);
    applySlots(untrack(store.nowMs));
  }

  // Sync store updates -> live snapshot or frozen exit snapshot + fade/progress state.
  watch(
    scope,
    () =>
      [
        store.synced(),
        wantVisible(),
        store.mini(),
        store.dock().mini,
        store.width(),
        store.reduced(),
        store.nowMs(),
      ] as const,
    ([synced, visible, mini, miniRect, width, reduced, nowMs]) => {
      if (!initialized) {
        if (!synced) return;
        initialized = true;
        fadeMotion.sync(visible, true);
        if (visible && mini !== null) {
          displaySnapshotSig(buildMiniSnapshot(width, miniRect, mini, reduced));
          exitingSig(false);
          progressMotion.sync(
            mini.title,
            mini.coverAsset,
            mini.positionMs,
            mini.durationMs,
            mini.dormant,
            reduced,
            nowMs,
          );
        } else {
          displaySnapshotSig(null);
          exitingSig(false);
          dragMotion.reset();
        }
        applySlots(nowMs);
        return;
      }

      fadeMotion.sync(visible, reduced);

      if (visible && mini !== null) {
        if (mini.dormant || reduced) {
          swipeActive = false;
          swipeDragging = false;
          dragMotion.reset();
        }
        displaySnapshotSig(buildMiniSnapshot(width, miniRect, mini, reduced));
        exitingSig(false);
        progressMotion.sync(
          mini.title,
          mini.coverAsset,
          mini.positionMs,
          mini.durationMs,
          mini.dormant,
          reduced,
          nowMs,
        );
      } else {
        swipeActive = false;
        swipeDragging = false;
        if (reduced || !fadeMotion.active()) {
          displaySnapshotSig(null);
          exitingSig(false);
          dragMotion.reset();
        } else {
          // Freeze the last displayed snapshot during the 160ms exit slide/fade.
          exitingSig(true);
          dragMotion.release(reduced);
        }
      }

      applySlots(nowMs);
    },
  );

  // Cancel active swipe when ChromeStore cancels all gestures (e.g. window blur / system cancel).
  watch(
    scope,
    () => store.gestureCancelEpoch(),
    () => {
      cancelSwipe();
    },
  );

  applySlots(untrack(store.nowMs));

  const outerStyle = computed<TaffyStyle>(() => ({
    position: t.Position.Absolute,
    inset: {
      left: t.LengthPercentageAuto.length(0),
      top: t.LengthPercentageAuto.length(0),
    },
    size: {
      width: t.Dimension.length(store.width()),
      height: t.Dimension.length(store.height()),
    },
  }));

  const outerVisual = computed<VisualSpec>(() =>
    makeVisual({
      hit: exitingSig() ? HitMode.IgnoreSubtree : HitMode.PassThroughSelf,
      transform: miniMatrixRef.handle,
      layer: fadingSig() ? { opacity: miniAlphaRef.handle } : null,
    }),
  );

  const innerShiftVisual = computed<VisualSpec>(() => ({
    hit: exitingSig() ? HitMode.IgnoreSubtree : HitMode.PassThroughSelf,
    transform: exitingSig() ? skia().Matrix.identity() : navMiniShiftSlot,
  }));

  const barNode = Show({
    when: () => displaySnapshotSig() !== null,
    children: (barScope) => {
      const snap = computed<MiniDisplaySnapshot>(() => displaySnapshotSig()!);
      const layout = computed<MiniLayoutMetrics>(() => {
        const s = snap();
        return computeMiniLayout(s.viewportWidth, s.rect, s.mini.coarse, s.buttons.length);
      });

      const resolveSwipePoint = (ev: DragEvent): readonly [number, number] => {
        if (ev.pointer.localPos !== null) {
          return ev.pointer.localPos;
        }
        return ev.pointer.viewportPos;
      };

      const mainInteractive = useInteractive(barScope, interactions, {
        dragAxis: 'horizontal',
        onDragEvent: (ev) => {
          const s = untrack(snap);
          const exiting = untrack(exitingSig);
          const reduced = untrack(store.reduced);

          if (ev.phase === DragPhase.Cancel) {
            cancelSwipe();
            return;
          }

          const [px, py] = resolveSwipePoint(ev);
          if (ev.phase === DragPhase.Down) {
            if (exiting) return;
            swipeActive = true;
            swipeDragging = false;
            swipeMoved = false;
            swipeStartX = px;
            swipeStartY = py;
            swipeLastDx = 0;
            swipeLastDy = 0;
            suppressNextRestoreClick = false;
            return;
          }

          if (!swipeActive) return;

          if (ev.phase === DragPhase.Move) {
            if (exiting) return;
            const dx = px - swipeStartX;
            const dy = py - swipeStartY;
            if (Math.abs(dx) > SWIPE_SLOP_DP || Math.abs(dy) > SWIPE_SLOP_DP) {
              swipeMoved = true;
            }
            if (s.mini.dormant) return;
            if (!swipeDragging && Math.abs(dx) > SWIPE_SLOP_DP && Math.abs(dx) >= Math.abs(dy)) {
              swipeDragging = true;
            }
            if (swipeDragging) {
              swipeLastDx = dx;
              swipeLastDy = dy;
              if (!reduced) {
                dragMotion.setDirect(dx * SWIPE_OFFSET_FACTOR);
                applySlots(untrack(store.nowMs));
              }
            }
            return;
          }

          if (ev.phase === DragPhase.Up) {
            const wasDragging = swipeDragging;
            const wasMoved = swipeMoved;
            swipeActive = false;
            swipeDragging = false;
            swipeMoved = false;
            const hasPos = ev.pointer.localPos !== null || ev.pointer.viewportPos !== undefined;
            const finalDx = hasPos ? px - swipeStartX : swipeLastDx;
            const finalDy = hasPos ? py - swipeStartY : swipeLastDy;
            const movedAtUp =
              wasMoved || Math.abs(finalDx) > SWIPE_SLOP_DP || Math.abs(finalDy) > SWIPE_SLOP_DP;

            if (wasDragging) {
              suppressNextRestoreClick = true;
              dragMotion.release(reduced);
              applySlots(untrack(store.nowMs));

              if (
                !exiting &&
                !s.mini.dormant &&
                Math.abs(finalDx) >= SWIPE_TRIGGER_DP &&
                Math.abs(finalDx) > 1.5 * Math.abs(finalDy)
              ) {
                if (finalDx < 0 && s.mini.canNext) {
                  emitUiIntent({ kind: 'run', command: 'player.next' });
                } else if (finalDx > 0 && s.mini.canPrev) {
                  emitUiIntent({ kind: 'run', command: 'player.prev' });
                }
              }
            } else if (movedAtUp) {
              suppressNextRestoreClick = true;
            } else if (!exiting) {
              suppressNextRestoreClick = true;
              emitUiIntent({ kind: 'go', route: 'player' });
            }
          }
        },
        onClick: () => {
          if (suppressNextRestoreClick) {
            suppressNextRestoreClick = false;
            return;
          }
          if (untrack(exitingSig)) return;
          emitUiIntent({ kind: 'go', route: 'player' });
        },
        trackPress: false,
        trackHover: false,
        a11y: () => ({
          role: A11yRole.Button,
          label: snap().mini.title || '迷你播放器',
        }),
      });

      const cardStyle = computed<TaffyStyle>(() => {
        const r = snap().rect;
        return {
          position: t.Position.Absolute,
          inset: {
            left: t.LengthPercentageAuto.length(r.x),
            top: t.LengthPercentageAuto.length(r.y),
          },
          size: {
            width: t.Dimension.length(Math.max(0, r.width)),
            height: t.Dimension.length(Math.max(0, r.height)),
          },
        };
      });

      const cardVisual = computed<VisualSpec>(() => {
        const s = snap();
        const l = layout();
        const p = palette();
        const w = s.rect.width;
        const h = s.rect.height;
        const surface = color4f(p.surfaceElevated);
        const overlay: DrawOp[] | undefined =
          l.border > 0 && w > 1 && h > 1
            ? [
                shapeOp(
                  {
                    color: color4f(p.strong),
                    style: PaintStyle.Stroke,
                    strokeWidth: 1,
                    antiAlias: true,
                  },
                  {
                    geometry: {
                      kind: NodeShapeKind.RRect,
                      rect: [0.5, 0.5, w - 0.5, h - 0.5],
                      rx: Math.max(0, l.radius - 0.5),
                      ry: Math.max(0, l.radius - 0.5),
                    },
                    bounds: autoBounds(),
                  },
                ),
              ]
            : undefined;

        return makeVisual({
          shape: w > 0 && h > 0 ? rrectShape(w, h, l.radius) : { kind: NodeShapeKind.SelfBox },
          hit: exitingSig() ? HitMode.IgnoreSubtree : HitMode.Auto,
          underlay: [shapeOp({ color: surface, antiAlias: true }, { bounds: autoBounds() })],
          ...(overlay !== undefined ? { overlay } : {}),
        });
      });

      const railStyle = computed<TaffyStyle>(() => {
        const s = snap();
        const l = layout();
        return {
          position: t.Position.Absolute,
          inset: {
            left: t.LengthPercentageAuto.length(l.radius),
            top: t.LengthPercentageAuto.length(s.rect.height - 4),
          },
          size: {
            width: t.Dimension.length(l.railWidth),
            height: t.Dimension.length(2),
          },
        };
      });

      const railBaseVisual = computed<VisualSpec>(() =>
        makeVisual({
          hit: HitMode.IgnoreSubtree,
          content: [shapeOp({ color: color4f(palette().line) }, { bounds: autoBounds() })],
        }),
      );

      const railFillVisual = computed<VisualSpec>(() => {
        const s = snap();
        const pulsing = s.animate && !exitingSig() && !s.mini.dormant;
        return makeVisual({
          hit: HitMode.IgnoreSubtree,
          transform: progressMatrixRef.handle,
          layer: pulsing ? { opacity: progressAlphaRef.handle } : null,
          content: [shapeOp({ color: color4f(palette().cta) }, { bounds: autoBounds() })],
        });
      });

      const mainClipStyle = computed<TaffyStyle>(() => {
        const s = snap();
        const l = layout();
        return {
          position: t.Position.Absolute,
          inset: {
            left: t.LengthPercentageAuto.length(l.mainLeft),
            top: t.LengthPercentageAuto.length(0),
          },
          size: {
            width: t.Dimension.length(l.mainW),
            height: t.Dimension.length(s.rect.height),
          },
        };
      });

      const mainClipVisual = computed<VisualSpec>(() => {
        const s = snap();
        const l = layout();
        return makeVisual({
          hit: HitMode.IgnoreSubtree,
          clip: ClipScope.Children,
          shape: rectShape(0, 0, l.mainW, s.rect.height),
        });
      });

      const mainSlideStyle = computed<TaffyStyle>(() => {
        const s = snap();
        const l = layout();
        return {
          position: t.Position.Absolute,
          inset: {
            left: t.LengthPercentageAuto.length(0),
            top: t.LengthPercentageAuto.length(0),
          },
          size: {
            width: t.Dimension.length(l.mainW),
            height: t.Dimension.length(s.rect.height),
          },
        };
      });

      const mainSlideVisual = fixed<VisualSpec>({
        hit: HitMode.IgnoreSubtree,
        transform: dragMatrixRef.handle,
      });

      // Cover dimensions & placement inside mainSlide.
      const coverBoxStyle = computed<TaffyStyle>(() => {
        const s = snap();
        const l = layout();
        const coverX = l.compact ? 2.4 : 4;
        const coverY = (s.rect.height - l.coverH) * 0.5;
        return {
          display: t.Display.Flex,
          alignItems: t.AlignItems.Center,
          justifyContent: t.JustifyContent.Center,
          position: t.Position.Absolute,
          inset: {
            left: t.LengthPercentageAuto.length(coverX),
            top: t.LengthPercentageAuto.length(coverY),
          },
          size: {
            width: t.Dimension.length(l.coverW),
            height: t.Dimension.length(l.coverH),
          },
        };
      });

      const coverBoxVisual = computed<VisualSpec>(() => {
        const l = layout();
        const p = palette();
        const innerStrokeColor: Color4f = p.dark
          ? color4f('#ffffff', 0.08)
          : color4f('#0f172a', 0.08);
        return makeVisual({
          shape: rrectShape(l.coverW, l.coverH, l.coverRadius),
          clip: ClipScope.Content,
          hit: HitMode.IgnoreSubtree,
          underlay: [
            shapeOp({ color: color4f(p.soft), antiAlias: true }, { bounds: autoBounds() }),
          ],
          overlay: [
            shapeOp(
              {
                color: innerStrokeColor,
                style: PaintStyle.Stroke,
                strokeWidth: 1,
                antiAlias: true,
              },
              {
                geometry: {
                  kind: NodeShapeKind.RRect,
                  rect: [0.5, 0.5, Math.max(0.5, l.coverW - 0.5), Math.max(0.5, l.coverH - 0.5)],
                  rx: Math.max(0, l.coverRadius - 0.5),
                  ry: Math.max(0, l.coverRadius - 0.5),
                },
                bounds: autoBounds(),
              },
            ),
          ],
        });
      });

      // Fixed two-line baseline metadata block (title 18.9 + gap 2 + sub 18 = 38.9dp).
      const META_TITLE_H = 18.9;
      const META_SUB_H = 18;
      const META_TOTAL_H = META_TITLE_H + 2 + META_SUB_H;

      const metaWidth = computed<number>(() => {
        const l = layout();
        const coverX = l.compact ? 2.4 : 4;
        const metaLeft = coverX + l.coverW + (l.compact ? 8 : 12);
        return Math.max(0, l.mainW - metaLeft - (l.compact ? 2.4 : 6.4));
      });

      const metaContainerStyle = computed<TaffyStyle>(() => {
        const s = snap();
        const l = layout();
        const coverX = l.compact ? 2.4 : 4;
        const metaLeft = coverX + l.coverW + (l.compact ? 8 : 12);
        const top = (s.rect.height - META_TOTAL_H) * 0.5;
        return {
          display: t.Display.Flex,
          flexDirection: t.FlexDirection.Column,
          position: t.Position.Absolute,
          inset: {
            left: t.LengthPercentageAuto.length(metaLeft),
            top: t.LengthPercentageAuto.length(top),
          },
          size: {
            width: t.Dimension.length(metaWidth()),
            height: t.Dimension.length(META_TOTAL_H),
          },
          gap: {
            width: t.LengthPercentage.length(0),
            height: t.LengthPercentage.length(2),
          },
        };
      });

      const subRowStyle = computed<TaffyStyle>(() => ({
        display: t.Display.Flex,
        flexDirection: t.FlexDirection.Row,
        alignItems: t.AlignItems.Center,
        gap: {
          width: t.LengthPercentage.length(4),
          height: t.LengthPercentage.length(0),
        },
        size: {
          width: t.Dimension.length(metaWidth()),
          height: t.Dimension.length(META_SUB_H),
        },
      }));

      const mainHitStyle = computed<TaffyStyle>(() => {
        const s = snap();
        const l = layout();
        const mainH = Math.max(44, META_TOTAL_H + (l.compact ? 6.4 : 8));
        return {
          position: t.Position.Absolute,
          inset: {
            left: t.LengthPercentageAuto.length(l.mainLeft),
            top: t.LengthPercentageAuto.length((s.rect.height - mainH) * 0.5),
          },
          size: {
            width: t.Dimension.length(l.mainW),
            height: t.Dimension.length(mainH),
          },
        };
      });

      const mainHitVisual = computed<VisualSpec>(() => ({
        hit: exitingSig() ? HitMode.IgnoreSubtree : HitMode.Auto,
      }));

      const controlsRowStyle = computed<TaffyStyle>(() => {
        const s = snap();
        const l = layout();
        return {
          display: t.Display.Flex,
          flexDirection: t.FlexDirection.Row,
          alignItems: t.AlignItems.Center,
          position: t.Position.Absolute,
          inset: {
            left: t.LengthPercentageAuto.length(l.controlsLeft),
            top: t.LengthPercentageAuto.length((s.rect.height - l.buttonSize) * 0.5),
          },
          size: {
            width: t.Dimension.length(l.controlsWidth),
            height: t.Dimension.length(l.buttonSize),
          },
          gap: {
            width: t.LengthPercentage.length(l.buttonGap),
            height: t.LengthPercentage.length(0),
          },
        };
      });

      return LimNode(
        {
          style: cardStyle,
          visual: cardVisual,
        },
        LimNode({
          style: railStyle,
          visual: railBaseVisual,
        }),
        LimNode({
          style: railStyle,
          visual: railFillVisual,
        }),
        LimNode(
          {
            style: mainClipStyle,
            visual: mainClipVisual,
          },
          LimNode(
            {
              style: mainSlideStyle,
              visual: mainSlideVisual,
            },
            LimNode(
              {
                style: coverBoxStyle,
                visual: coverBoxVisual,
              },
              Show({
                when: () => snap().mini.coverAsset.length > 0,
                fallback: (fallbackScope) =>
                  Icon(fallbackScope, {
                    name: fixed('play'),
                    size: fixed(16),
                    color: () => color4f(palette().muted),
                  }),
                children: (imgScope) =>
                  Image(imgScope, {
                    assetKey: () => snap().mini.coverAsset,
                    role: fixed('cover'),
                    width: () => layout().coverW,
                    height: () => layout().coverH,
                    radius: () => layout().coverRadius,
                    fit: fixed('cover'),
                    backdrop: () => color4f(palette().soft),
                  }),
              }),
            ),
            LimNode(
              {
                style: metaContainerStyle,
                visual: fixed({ hit: HitMode.IgnoreSubtree }),
              },
              Text(barScope, {
                text: () => snap().mini.title,
                fontSize: fixed(14),
                fontWeight: fixed(550),
                lineHeight: fixed(META_TITLE_H),
                color: () => color4f(palette().ink),
                maxLines: fixed(1),
                maxWidth: metaWidth,
              }),
              LimNode(
                {
                  style: subRowStyle,
                  visual: fixed({ hit: HitMode.IgnoreSubtree }),
                },
                Show({
                  when: () => snap().mini.author.length > 0,
                  children: (authorScope) =>
                    Text(authorScope, {
                      text: () => snap().mini.author,
                      fontSize: fixed(12),
                      fontWeight: fixed(400),
                      lineHeight: fixed(META_SUB_H),
                      color: () => color4f(palette().muted),
                      maxLines: fixed(1),
                      style: fixed({ flexShrink: 1 }),
                    }),
                }),
                Show({
                  when: () => snap().extra.length > 0,
                  children: (extraScope) =>
                    Text(extraScope, {
                      text: () => snap().extra,
                      fontSize: fixed(12),
                      fontWeight: fixed(400),
                      lineHeight: fixed(META_SUB_H),
                      color: () =>
                        color4f(snap().mini.dormant ? palette().muted : palette().secondary),
                      maxLines: fixed(1),
                      style: fixed({ flexShrink: 0 }),
                    }),
                }),
                Show({
                  when: () => snap().error,
                  children: () =>
                    LimNode({
                      style: fixed({
                        flexShrink: 0,
                        size: {
                          width: t.Dimension.length(6.4),
                          height: t.Dimension.length(6.4),
                        },
                      }),
                      visual: () =>
                        makeVisual({
                          hit: HitMode.IgnoreSubtree,
                          shape: rrectShape(6.4, 6.4, 3.2),
                          content: [
                            shapeOp(
                              { color: color4f(palette().danger), antiAlias: true },
                              { bounds: autoBounds() },
                            ),
                          ],
                        }),
                    }),
                }),
              ),
            ),
          ),
        ),
        LimNode({
          style: mainHitStyle,
          visual: mainHitVisual,
          attach: mainInteractive.attach,
        }),
        LimNode(
          {
            style: controlsRowStyle,
            visual: fixed({ hit: HitMode.PassThroughSelf }),
          },
          For({
            each: () => snap().buttons,
            key: (item) => item.key,
            children: (btnScope, item) => {
              const btnInteractive = useInteractive(btnScope, interactions, {
                onClick: () => {
                  if (untrack(exitingSig)) return;
                  const cmd = mapMiniIntentCommand(untrack(item).intent);
                  if (cmd !== null) {
                    emitUiIntent({ kind: 'run', command: cmd });
                  }
                },
                trackPress: true,
                trackHover: false,
                a11y: () => {
                  const cur = item();
                  return {
                    role: A11yRole.Button,
                    label: cur.a11yLabel,
                    disabled: cur.intent === null,
                  };
                },
              });

              const btnStyle = computed<TaffyStyle>(() => {
                const sz = layout().buttonSize;
                return {
                  display: t.Display.Flex,
                  alignItems: t.AlignItems.Center,
                  justifyContent: t.JustifyContent.Center,
                  flexShrink: 0,
                  size: {
                    width: t.Dimension.length(sz),
                    height: t.Dimension.length(sz),
                  },
                };
              });

              const btnVisual = computed<VisualSpec>(() => {
                const cur = item();
                const sz = layout().buttonSize;
                const p = palette();
                const pressed = cur.intent !== null && btnInteractive.pressed();
                const filled = cur.tone === 'filled';
                return makeVisual({
                  hit: exitingSig() ? HitMode.IgnoreSubtree : HitMode.Auto,
                  ...(filled
                    ? {
                        shape: rrectShape(sz, sz, sz * 0.5),
                        underlay: [
                          shapeOp(
                            { color: color4f(p.soft), antiAlias: true },
                            { bounds: autoBounds() },
                          ),
                        ],
                      }
                    : {}),
                  ...(pressed ? { layer: { opacity: 0.72 } } : {}),
                });
              });

              const iconColor = computed<Color4f>(() => {
                const cur = item();
                const p = palette();
                if (cur.intent === null) return color4f(p.ink, 0.42);
                if (cur.tone === 'muted') return color4f(p.muted);
                return color4f(p.ink);
              });

              return LimNode(
                {
                  style: btnStyle,
                  visual: btnVisual,
                  attach: btnInteractive.attach,
                },
                Icon(btnScope, {
                  name: () => item().icon,
                  size: fixed(BUTTON_ICON_SIZE_DP),
                  color: iconColor,
                }),
              );
            },
          }),
        ),
      );
    },
  });

  const node = LimNode(
    {
      style: outerStyle,
      visual: outerVisual,
    },
    LimNode(
      {
        style: outerStyle,
        visual: innerShiftVisual,
      },
      barNode,
    ),
  );

  function active(): boolean {
    if (untrack(store.reduced)) {
      return false;
    }
    const snap = untrack(displaySnapshotSig);
    const pulsing =
      snap !== null &&
      snap.animate &&
      !untrack(exitingSig) &&
      !snap.mini.dormant &&
      progressMotion.value > 0;
    return fadeMotion.active() || dragMotion.active() || progressMotion.active() || pulsing;
  }

  function sample(nowMs: number): boolean {
    if (!active()) {
      return false;
    }
    const reduced = untrack(store.reduced);
    const wasFading = fadeMotion.active();
    fadeMotion.step(nowMs, reduced);
    dragMotion.step(nowMs, reduced);

    const exiting = untrack(exitingSig);
    const snap = untrack(displaySnapshotSig);
    const frozen = exiting || snap === null || snap.mini.dormant;
    progressMotion.step(nowMs, frozen, reduced);

    if (wasFading && !fadeMotion.active() && !fadeMotion.shown) {
      displaySnapshotSig(null);
      exitingSig(false);
      dragMotion.reset();
    }

    applySlots(nowMs);
    return active();
  }

  return {
    node,
    sample,
    active,
    visible: () => untrack(displaySnapshotSig) !== null,
    miniMatrixSlot: miniMatrixRef.handle,
  };
}
