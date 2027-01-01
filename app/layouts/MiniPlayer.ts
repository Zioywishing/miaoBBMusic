/**
 * Floating MiniPlayer bar aligned 1:1 with `src/controls.rs::mini`,
 * `src/controls/progress.rs::MiniProgress`, and `src/app/overlay_motion.rs`.
 *
 * Key properties:
 * - Pure native `lim-motion` tweens + `ClockController` (zero per-frame JS `.sample(now)`):
 *   1. Outer layer drives 160ms fade-in/out + 16dp vertical travel via native Scalar + Matrix
 *      tweens, freezing the last rendered snapshot during exit until `onSettled` fires.
 *   2. Inner layer binds `navMiniShiftSlot` from `NavigationBar` for 1:1 lockstep vertical
 *      continuity with the phone bottom bar (zero 1-frame teleport).
 *   3. Horizontal swipe on the non-dormant main area tracks finger displacement via
 *      `dragTween.snap([1, 1, clampedDx, 0])`, rebounds natively in 160ms on release/cancel,
 *      and emits `player.next` / `player.prev` when displacement reaches `>= 48dp`.
 *   4. Progress rail glides via 260ms `linear` Matrix tween (`scaleX: ratio` around `[0, 0]`);
 *      loading pulse uses `createClockController` running strictly when `animate && !reduced`.
 * - Internal card layout uses Taffy Flexbox (`Row` with growing `mainArea` + fixed `controlsRow`,
 *   zero hand-calculated `controlsLeft` / `mainLeft` / `mainW` coordinates).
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
  type ReactivePaintHandle,
  type SlotHandle,
  type TaffyStyle,
  type Vec4,
  type VisualSpec,
} from '@lim/ui-core';
import {
  For,
  LimNode,
  Show,
  batch,
  computed,
  createDerivedSlot,
  createRuntimeShader,
  createShaderPaint,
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
  rrectShape,
  shapeOp,
  useInteractive,
  type DragEvent,
  type InteractionRegistry,
} from '@lim/signals-widgets';
import { ElevationShadow } from '../components/ElevationShadow';
import { Icon } from '../components/Icon';
import { Image } from '../components/Image';
import { Text } from '../components/Text';
import type { IconName } from '../components/icons/lucide';
import { controlsEvent } from '../features/playback/controls';
import {
  createClockController,
  createMatrixTweenController,
  createScalarTweenController,
} from '../native/motion';
import { emitUiIntent, type UiIntentCommand } from '../native/uiIntents';
import type { ChromeStore, DockRect, MiniPlayerProjection } from '../stores/chrome';
import { DURATION } from '../theme/motion';
import { NARROW_BREAKPOINT, color4f, resolvePalette } from '../theme/tokens';

export interface MiniPlayerProps {
  readonly store: ChromeStore;
  readonly interactions: InteractionRegistry;
  readonly navMiniShiftSlot: SlotHandle<'matrix'>;
}

export interface MiniPlayerHandle {
  readonly node: LimChild;
  readonly active: () => boolean;
  readonly visible: () => boolean;
  readonly miniMatrixSlot: SlotHandle<'matrix'>;
  readonly miniProgressSlot: SlotHandle<'matrix'>;
}

type FadePhase = 'hidden' | 'entering' | 'shown' | 'exiting';

const FADE_DURATION_SECS = DURATION.standard / 1000; // 0.16 s
const DRAG_RETURN_DURATION_SECS = DURATION.standard / 1000; // 0.16 s
const MINI_TRAVEL_DP = 16;
const SWIPE_SLOP_DP = 6;
const SWIPE_TRIGGER_DP = 48;
const SWIPE_OFFSET_FACTOR = 0.4;
const SWIPE_MAX_OFFSET_DP = 36;
const PROGRESS_GLIDE_SECS = 0.26;
const PROGRESS_REBASE_MS = 245;
const PULSE_PERIOD_SECS = 1.92;
const BUTTON_ICON_SIZE_DP = 17.6;
const META_TITLE_H = 18.9;
const META_SUB_H = 18;

const SHOWN_MATRIX: Vec4 = [1, 1, 0, 0];
const HIDDEN_MATRIX: Vec4 = [1, 1, 0, MINI_TRAVEL_DP];
const IDENTITY_VEC4: Vec4 = [1, 1, 0, 0];

const PULSE_RAIL_SKSL = `
uniform float4 u_color;
uniform float u_phase;

half4 main(float2 coord) {
    float tri = 1.0 - abs(fract(u_phase) * 2.0 - 1.0);
    float eased = tri * tri * (3.0 - 2.0 * tri);
    float a = 0.45 + 0.55 * eased;
    float out_a = clamp(u_color.a * a, 0.0, 1.0);
    return half4(half3(u_color.rgb * out_a), half(out_a));
}
`;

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
  const formattedSleepLabel =
    mini.sleepRemainingMinutes != null && mini.sleepRemainingMinutes > 0
      ? `${Math.ceil(mini.sleepRemainingMinutes)} 分钟`
      : (mini.sleepLabel?.trim() ?? '');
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
    sleepLabel: formattedSleepLabel.length > 0,
    fading: mini.sleepFading,
  });

  const rawLabel = plan.extra ?? formattedSleepLabel;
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

export function MiniPlayer(scope: Scope, props: MiniPlayerProps): MiniPlayerHandle {
  const { store, interactions, navMiniShiftSlot } = props;
  const t = taffy();

  const palette = computed(() => resolvePalette(store.dark()));

  const wantVisible = computed<boolean>(() => {
    const m = store.mini();
    return m !== null && m.visible && !store.fullscreen();
  });

  // Initial snapshot & native motion state.
  let initialized = untrack(store.synced);
  const initialWant = untrack(wantVisible);
  const initialMini = untrack(store.mini);
  const initialReduced = untrack(store.reduced);

  let fadePhase: FadePhase = initialWant ? 'shown' : 'hidden';

  const initialSnapshot: MiniDisplaySnapshot | null =
    initialWant && initialMini !== null
      ? buildMiniSnapshot(
          untrack(store.width),
          untrack(store.dock).mini,
          initialMini,
          initialReduced,
        )
      : null;

  const initialRatio =
    initialMini !== null && initialWant
      ? progressRatio(initialMini.positionMs, initialMini.durationMs)
      : 0;

  let progressTrackKey =
    initialMini !== null && initialWant
      ? `${initialMini.title}\0${initialMini.coverAsset}\0${initialMini.durationMs}`
      : '';
  let progressTargetRatio = initialRatio;
  let progressTargetMs = initialMini !== null && initialWant ? initialMini.positionMs : 0;
  let progressStartMs = Number.NEGATIVE_INFINITY;

  const displaySnapshotSig = signal<MiniDisplaySnapshot | null>(initialSnapshot);
  const exitingSig = signal<boolean>(false);

  // Scope-owned animation slots + pure native lim-motion controllers (zero per-frame JS re-entry).
  const miniMatrixRef = createSlot(
    scope,
    SlotKind.Matrix,
    initialWant ? skia().Matrix.identity() : skia().Matrix.translate(0, MINI_TRAVEL_DP),
  );
  const miniAlphaRef = createSlot(scope, SlotKind.Scalar, initialWant ? 1 : 0);
  const dragMatrixRef = createSlot(scope, SlotKind.Matrix, skia().Matrix.identity());
  const progressMatrixRef = createSlot(
    scope,
    SlotKind.Matrix,
    skia().Matrix.scale(initialRatio, 1),
  );
  const pulsePhaseRef = createSlot(scope, SlotKind.Scalar, 0);

  const miniMatrixTween = createMatrixTweenController(scope, miniMatrixRef.handle, {
    pivot: [0, 0],
    initial: initialWant ? SHOWN_MATRIX : HIDDEN_MATRIX,
    curve: 'ease',
    durationSecs: FADE_DURATION_SECS,
  });
  const miniAlphaTween = createScalarTweenController(scope, miniAlphaRef.handle, {
    initial: initialWant ? 1 : 0,
    curve: 'ease',
    durationSecs: FADE_DURATION_SECS,
  });
  const dragTween = createMatrixTweenController(scope, dragMatrixRef.handle, {
    pivot: [0, 0],
    initial: IDENTITY_VEC4,
    curve: 'ease',
    durationSecs: DRAG_RETURN_DURATION_SECS,
  });
  const progressTween = createMatrixTweenController(scope, progressMatrixRef.handle, {
    pivot: [0, 0],
    initial: [initialRatio, 1, 0, 0],
    curve: 'linear',
    durationSecs: PROGRESS_GLIDE_SECS,
  });
  const pulseClock = createClockController(scope, pulsePhaseRef.handle, 1 / PULSE_PERIOD_SECS);

  // Lazily compile the 2dp loading-pulse SkSL shader only when loading animation actually runs.
  let pulsePaintHandle: ReactivePaintHandle | null = null;
  function ensurePulsePaint(): ReactivePaintHandle {
    if (pulsePaintHandle !== null) {
      return pulsePaintHandle;
    }
    const pulseEffect = createRuntimeShader(scope, PULSE_RAIL_SKSL);
    const pulseColorSlot = createDerivedSlot(scope, SlotKind.Vec4, () => {
      const c = color4f(palette().cta);
      return [c[0], c[1], c[2], c[3]] as const;
    });
    pulsePaintHandle = createShaderPaint(scope, {
      effect: pulseEffect.handle,
      uniforms: {
        u_color: pulseColorSlot.handle,
        u_phase: pulsePhaseRef.handle,
      },
    }).handle;
    return pulsePaintHandle;
  }

  // Active pointer swipe tracking.
  let swipeActive = false;
  let swipeDragging = false;
  let swipeMoved = false;
  let swipeStartX = 0;
  let swipeStartY = 0;
  let swipeLastDx = 0;
  let swipeLastDy = 0;
  let suppressNextRestoreClick = false;

  function syncPulseClock(): void {
    const snap = untrack(displaySnapshotSig);
    const reduced = untrack(store.reduced);
    const exiting = untrack(exitingSig);
    const shouldPulse = snap !== null && snap.animate && !exiting && !snap.mini.dormant && !reduced;
    pulseClock.setRunning(shouldPulse);
  }

  function releaseDrag(reduced: boolean): void {
    const curDx = dragTween.current()[2];
    if (reduced || Math.abs(curDx) <= 1e-4) {
      dragTween.snap(IDENTITY_VEC4);
      return;
    }
    dragTween.start(IDENTITY_VEC4, {
      durationSecs: DRAG_RETURN_DURATION_SECS,
      curve: 'ease',
      reducedMotion: false,
    });
  }

  function syncProgress(mini: MiniPlayerProjection, reduced: boolean, nowMs: number): void {
    const key = `${mini.title}\0${mini.coverAsset}\0${mini.durationMs}`;
    const target = progressRatio(mini.positionMs, mini.durationMs);
    if (key !== progressTrackKey || mini.dormant || reduced || mini.durationMs <= 0) {
      progressTrackKey = key;
      progressTargetRatio = target;
      progressTargetMs = mini.positionMs;
      progressStartMs = Number.NEGATIVE_INFINITY;
      progressTween.snap([target, 1, 0, 0]);
      return;
    }

    if (Math.abs(target - progressTargetRatio) <= 1e-6) {
      return;
    }

    const elapsed = Number.isFinite(progressStartMs)
      ? Math.max(0, nowMs - progressStartMs)
      : Number.POSITIVE_INFINITY;
    const jumped =
      target < progressTargetRatio || Math.abs(mini.positionMs - progressTargetMs) > 1000;
    const nextCadence =
      progressTween.isActive() &&
      elapsed >= PROGRESS_REBASE_MS &&
      elapsed < PROGRESS_GLIDE_SECS * 1000;
    if (!progressTween.isActive() || jumped || nextCadence) {
      progressTargetRatio = target;
      progressTargetMs = mini.positionMs;
      progressStartMs = nowMs;
      progressTween.start([target, 1, 0, 0], {
        durationSecs: PROGRESS_GLIDE_SECS,
        curve: 'linear',
        reducedMotion: false,
      });
    }
  }

  const handleEnterSettled = (): void => {
    if (scope.disposed || scope.closing) return;
    if (fadePhase === 'entering') {
      fadePhase = 'shown';
    }
  };

  const handleExitSettled = (): void => {
    if (scope.disposed || scope.closing) return;
    if (fadePhase !== 'exiting') return;
    batch(() => {
      fadePhase = 'hidden';
      displaySnapshotSig(null);
      exitingSig(false);
      dragTween.snap(IDENTITY_VEC4);
      pulseClock.setRunning(false);
    });
  };

  function cancelSwipe(): void {
    const reduced = untrack(store.reduced);
    swipeActive = false;
    swipeDragging = false;
    swipeMoved = false;
    suppressNextRestoreClick = false;
    releaseDrag(reduced);
  }

  // Sync store updates -> live snapshot or frozen exit snapshot + native tweens & pulse clock.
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
        if (visible && mini !== null) {
          fadePhase = 'shown';
          miniMatrixTween.snap(SHOWN_MATRIX);
          miniAlphaTween.snap(1);
          displaySnapshotSig(buildMiniSnapshot(width, miniRect, mini, reduced));
          exitingSig(false);
          syncProgress(mini, true, nowMs);
        } else {
          fadePhase = 'hidden';
          miniMatrixTween.snap(HIDDEN_MATRIX);
          miniAlphaTween.snap(0);
          displaySnapshotSig(null);
          exitingSig(false);
          dragTween.snap(IDENTITY_VEC4);
        }
        syncPulseClock();
        return;
      }

      if (visible && mini !== null) {
        if (mini.dormant || reduced) {
          swipeActive = false;
          swipeDragging = false;
          dragTween.snap(IDENTITY_VEC4);
        }
        displaySnapshotSig(buildMiniSnapshot(width, miniRect, mini, reduced));
        exitingSig(false);

        if (reduced) {
          fadePhase = 'shown';
          miniMatrixTween.snap(SHOWN_MATRIX);
          miniAlphaTween.snap(1);
        } else if (fadePhase === 'hidden' || fadePhase === 'exiting') {
          const fromHidden = fadePhase === 'hidden';
          fadePhase = 'entering';
          miniMatrixTween.start(SHOWN_MATRIX, {
            durationSecs: FADE_DURATION_SECS,
            curve: 'ease',
            ...(fromHidden ? { from: HIDDEN_MATRIX } : {}),
            reducedMotion: false,
          });
          miniAlphaTween.start(
            1,
            {
              durationSecs: FADE_DURATION_SECS,
              curve: 'ease',
              ...(fromHidden ? { from: 0 } : {}),
              reducedMotion: false,
            },
            handleEnterSettled,
          );
        }

        syncProgress(mini, reduced, nowMs);
        syncPulseClock();
        return;
      }

      // Not visible
      swipeActive = false;
      swipeDragging = false;
      if (fadePhase === 'hidden') {
        syncPulseClock();
        return;
      }

      const curAlpha = miniAlphaTween.current();

      if (reduced || curAlpha <= 1e-4) {
        batch(() => {
          fadePhase = 'hidden';
          displaySnapshotSig(null);
          exitingSig(false);
        });
        dragTween.snap(IDENTITY_VEC4);
        progressTween.cancel();
        miniMatrixTween.snap(HIDDEN_MATRIX);
        miniAlphaTween.snap(0);
        syncPulseClock();
        return;
      }

      if (fadePhase !== 'exiting') {
        // Freeze the last displayed snapshot during the 160ms exit slide/fade.
        fadePhase = 'exiting';
        exitingSig(true);
        releaseDrag(false);
        progressTween.cancel();
        miniMatrixTween.start(HIDDEN_MATRIX, {
          durationSecs: FADE_DURATION_SECS,
          curve: 'ease',
          reducedMotion: false,
        });
        miniAlphaTween.start(
          0,
          {
            durationSecs: FADE_DURATION_SECS,
            curve: 'ease',
            reducedMotion: false,
          },
          handleExitSettled,
        );
      }

      syncPulseClock();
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

  syncPulseClock();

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

  // `PushGroupLayer` is zero-save_layer at opacity >= 1.0 and zero-draw skip at opacity <= 0.0,
  // so keeping `layer: { opacity: miniAlphaRef.handle }` bound avoids mid-animation `setVisual`.
  const outerVisual = computed<VisualSpec>(() =>
    makeVisual({
      hit: exitingSig() ? HitMode.IgnoreSubtree : HitMode.PassThroughSelf,
      transform: miniMatrixRef.handle,
      layer: { opacity: miniAlphaRef.handle },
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
        return computeMiniLayout(s.viewportWidth, s.rect, s.mini.coarse);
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
                const rawOffset = dx * SWIPE_OFFSET_FACTOR;
                const clampedDx = Number.isFinite(rawOffset)
                  ? clamp(rawOffset, -SWIPE_MAX_OFFSET_DP, SWIPE_MAX_OFFSET_DP)
                  : 0;
                dragTween.snap([1, 1, clampedDx, 0]);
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
              releaseDrag(reduced);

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
        const l = layout();
        return {
          display: t.Display.Flex,
          flexDirection: t.FlexDirection.Row,
          alignItems: t.AlignItems.Center,
          position: t.Position.Absolute,
          inset: {
            left: t.LengthPercentageAuto.length(r.x),
            top: t.LengthPercentageAuto.length(r.y),
          },
          size: {
            width: t.Dimension.length(Math.max(0, r.width)),
            height: t.Dimension.length(Math.max(0, r.height)),
          },
          padding: {
            left: t.LengthPercentage.length(l.border + l.padLeft),
            right: t.LengthPercentage.length(l.border + l.padRight),
          },
          gap: {
            width: t.LengthPercentage.length(l.gap),
            height: t.LengthPercentage.length(0),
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
                      kind: NodeShapeKind.SelfRRect,
                      radius: l.radius,
                      inset: 0.5,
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
        const pulsing = s.animate && !exitingSig() && !s.mini.dormant && !store.reduced();
        const paint = pulsing ? untrack(ensurePulsePaint) : { color: color4f(palette().cta) };
        return makeVisual({
          hit: HitMode.IgnoreSubtree,
          transform: progressMatrixRef.handle,
          content: [shapeOp(paint, { bounds: autoBounds() })],
        });
      });

      // Flex-growing main interactive region (clips horizontally sliding content cleanly).
      const mainAreaStyle = fixed<TaffyStyle>({
        display: t.Display.Flex,
        flexDirection: t.FlexDirection.Row,
        alignItems: t.AlignItems.Center,
        flexGrow: 1,
        flexShrink: 1,
        minSize: {
          width: t.Dimension.length(0),
          height: t.Dimension.length(44),
        },
        size: {
          height: t.Dimension.percent(1),
        },
        overflow: {
          x: t.Overflow.Clip,
          y: t.Overflow.Clip,
        },
      });

      const mainAreaVisual = computed<VisualSpec>(() =>
        makeVisual({
          hit: exitingSig() ? HitMode.IgnoreSubtree : HitMode.Auto,
          clip: ClipScope.Children,
          shape: { kind: NodeShapeKind.SelfBox },
        }),
      );

      const mainSlideStyle = computed<TaffyStyle>(() => {
        const l = layout();
        return {
          display: t.Display.Flex,
          flexDirection: t.FlexDirection.Row,
          alignItems: t.AlignItems.Center,
          flexGrow: 1,
          flexShrink: 1,
          minSize: { width: t.Dimension.length(0) },
          size: {
            width: t.Dimension.percent(1),
            height: t.Dimension.percent(1),
          },
          padding: {
            left: t.LengthPercentage.length(l.compact ? 2.4 : 4),
            right: t.LengthPercentage.length(l.compact ? 2.4 : 6.4),
          },
          gap: {
            width: t.LengthPercentage.length(l.compact ? 8 : 12),
            height: t.LengthPercentage.length(0),
          },
        };
      });

      const mainSlideVisual = fixed<VisualSpec>({
        hit: HitMode.IgnoreSubtree,
        transform: dragMatrixRef.handle,
      });

      const coverBoxStyle = computed<TaffyStyle>(() => {
        const l = layout();
        return {
          display: t.Display.Flex,
          alignItems: t.AlignItems.Center,
          justifyContent: t.JustifyContent.Center,
          flexShrink: 0,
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
          shape: { kind: NodeShapeKind.SelfRRect, radius: l.coverRadius },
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
                  kind: NodeShapeKind.SelfRRect,
                  radius: l.coverRadius,
                  inset: 0.5,
                },
                bounds: autoBounds(),
              },
            ),
          ],
        });
      });

      const metaContainerStyle = fixed<TaffyStyle>({
        display: t.Display.Flex,
        flexDirection: t.FlexDirection.Column,
        justifyContent: t.JustifyContent.Center,
        flexGrow: 1,
        flexShrink: 1,
        minSize: { width: t.Dimension.length(0) },
        gap: {
          width: t.LengthPercentage.length(0),
          height: t.LengthPercentage.length(2),
        },
      });

      const subRowStyle = fixed<TaffyStyle>({
        display: t.Display.Flex,
        flexDirection: t.FlexDirection.Row,
        alignItems: t.AlignItems.Center,
        flexShrink: 1,
        minSize: { width: t.Dimension.length(0) },
        gap: {
          width: t.LengthPercentage.length(4),
          height: t.LengthPercentage.length(0),
        },
        size: {
          width: t.Dimension.percent(1),
          height: t.Dimension.length(META_SUB_H),
        },
      });

      const controlsRowStyle = computed<TaffyStyle>(() => {
        const l = layout();
        return {
          display: t.Display.Flex,
          flexDirection: t.FlexDirection.Row,
          alignItems: t.AlignItems.Center,
          flexShrink: 0,
          gap: {
            width: t.LengthPercentage.length(l.buttonGap),
            height: t.LengthPercentage.length(0),
          },
        };
      });

      const shadowStyle = computed<TaffyStyle>(() => {
        const r = snap().rect;
        return {
          inset: {
            left: t.LengthPercentageAuto.length(r.x),
            top: t.LengthPercentageAuto.length(r.y),
          },
        };
      });

      return [
        ElevationShadow(barScope, {
          level: fixed('small'),
          dark: store.dark,
          width: () => snap().rect.width,
          height: () => snap().rect.height,
          radius: () => layout().radius,
          style: shadowStyle,
        }),
        LimNode(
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
              style: mainAreaStyle,
              visual: mainAreaVisual,
              attach: mainInteractive.attach,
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
                  style: fixed({
                    flexShrink: 1,
                    minSize: { width: t.Dimension.length(0) },
                    size: { width: t.Dimension.percent(1) },
                  }),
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
                        style: fixed({ flexShrink: 1, minSize: { width: t.Dimension.length(0) } }),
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
                            shape: { kind: NodeShapeKind.SelfRRect, radius: 3.2 },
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
                          shape: { kind: NodeShapeKind.SelfRRect, radius: sz * 0.5 },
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
        ),
      ];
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
    return (
      fadePhase === 'entering' ||
      fadePhase === 'exiting' ||
      miniAlphaTween.isActive() ||
      miniMatrixTween.isActive() ||
      dragTween.isActive() ||
      progressTween.isActive() ||
      pulseClock.isActive()
    );
  }

  return {
    node,
    active,
    visible: () => untrack(displaySnapshotSig) !== null,
    miniMatrixSlot: miniMatrixRef.handle,
    miniProgressSlot: progressMatrixRef.handle,
  };
}
