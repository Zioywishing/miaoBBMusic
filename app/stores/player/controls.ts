import type { SlotHandle } from '@lim/ui-core';
import type { MotionMappingBuilder } from '../../native/motionMapping';
import { armDeadline } from '../../native/deadline';
import type { GesturePolicy } from '../../native/stageSurface';
/**
 * Reactive store for player stage controls visibility, lock state, scrubbing,
 * gesture HUD, and pause badge trigger.
 *
 * Visibility rules follow `docs/ui-guidelines.md`:
 * - Paused, ended, VOD error, audio-only, open drawer, or active scrub
 *   keep controls persistently visible unless locked.
 * - Playback follows explicit activity events (auto-hides after 2.4s VOD / 2.5s live).
 * - Buffering (`loading`) NEVER forces controls to pop up — only the independent spinner shows.
 * - Screen lock is valid only in fullscreen non-PiP; when locked, only the lock button flashes.
 */

import { batch, computed, signal, untrack, type Accessor, type Signal } from '@lim/signals-runtime';
import type {
  GestureHudProjection,
  PlayerStageProjection,
  StageRectTuple,
} from '../../contracts/player';

export type PlayerRectKey = 'reading' | 'quality' | 'line';
export function gesturePolicy(st: PlayerStageProjection, locked = st.locked): GesturePolicy {
  const allowed =
    st.active &&
    st.gesturesEnabled &&
    !locked &&
    !st.pip &&
    !st.drawerOpen &&
    !st.error &&
    st.foreground !== false;
  return {
    seekMs: allowed && !st.live && st.durationMs > 0 ? 120000 : 0,
    split: 0.5,
    volumeRight: true,
    brightnessMin: 0.1,
    boostSpeed: allowed && !st.live && !st.paused && !st.ended && !st.audioOnly ? 2 : 0,
    vertical: allowed && st.fullscreen,
    rollback: true,
    slop: st.coarse ? 12 : 0,
  };
}
/** Resolve normalized contact motion against the facts captured on press.
 * Only the host applies the resulting request to the device or media session. */
export function mapGesture(
  m: MotionMappingBuilder,
  policy: GesturePolicy,
  contact: SlotHandle<'vec4'>,
  initial: SlotHandle<'vec4'>,
  request: SlotHandle<'vec4'>,
) {
  const horizontal = m.read(contact, 3);
  const right = m.sub(m.read(contact), policy.split);
  const changeVolume = m.select(right, policy.volumeRight ? 1 : 0, policy.volumeRight ? 0 : 1);
  const start = m.read(initial);
  const target = m.floor(
    m.clamp(m.add(start, m.mul(m.read(contact, 1), policy.seekMs)), 0, m.read(initial, 1)),
  );
  const vertical = m.select(
    changeVolume,
    m.clamp(m.sub(m.read(initial, 2), m.read(contact, 2)), 0, 1),
    m.clamp(m.sub(m.read(initial, 3), m.read(contact, 2)), policy.brightnessMin, 1),
  );
  m.write(
    request,
    m.select(
      horizontal,
      policy.seekMs > 0 ? 1 : 0,
      policy.vertical ? m.select(changeVolume, 2, 3) : 0,
    ),
    m.select(horizontal, target, vertical),
    m.select(horizontal, m.sub(target, start), 0),
    0,
  );
}
export interface PlayerControlsStore {
  readonly surfaceCovered: Accessor<boolean>;
  setStageDetached(detached: boolean): void;
  setSurfaceCovered(covered: boolean): void;
  attachControls(onHide: () => void): () => void;
  readonly policy: Accessor<GesturePolicy | null>;
  rect(key: PlayerRectKey): StageRectTuple | null;
  registerRect(key: PlayerRectKey): { update: (rect: StageRectTuple) => void; release: () => void };
  readonly stage: Accessor<PlayerStageProjection | null>;
  readonly controlsVisible: Accessor<boolean>;
  readonly locked: Accessor<boolean>;
  readonly scrubMs: Accessor<number | null>;
  readonly gestureHud: Accessor<GestureHudProjection | null>;
  readonly pauseBadgeActive: Accessor<boolean>;
  readonly pauseBadgeSeq: Accessor<number>;
  readonly barsAlpha: Accessor<number>;
  readonly boostActive: Accessor<boolean>;
  sync(projection: PlayerStageProjection | null): void;
  showControls(): void;
  hideControls(): void;
  toggleControls(): void;
  setLocked(locked: boolean): void;
  toggleLocked(): void;
  beginScrub(ms: number): void;
  updateScrub(ms: number): void;
  commitScrub(ms: number): void;
  cancelScrub(): void;
  setGestureHud(hud: GestureHudProjection | null): void;
  setLocalBoost(active: boolean): void;
  setBarsAlpha(alpha: number): void;
  reset(): void;
}

function clampScrubMs(ms: number, stage: PlayerStageProjection | null): number {
  if (!Number.isFinite(ms) || ms <= 0) return 0;
  const rounded = Math.round(ms);
  const duration = stage?.durationMs ?? 0;
  return duration > 0 ? Math.min(rounded, duration) : rounded;
}

function computeEffectiveControlsVisible(
  stage: PlayerStageProjection | null,
  rawVisible: boolean,
  isLocked: boolean,
  scrub: number | null,
): boolean {
  if (stage === null) {
    return rawVisible;
  }
  if (isLocked) {
    return rawVisible;
  }
  const hasError = stage.error !== null && stage.error.length > 0;
  if (
    stage.paused ||
    stage.ended ||
    (!stage.live && hasError) ||
    stage.audioOnly ||
    stage.drawerOpen ||
    scrub !== null
  ) {
    return true;
  }
  // Buffering (`stage.loading === true`) intentionally does NOT force controls open.
  return rawVisible;
}

export function createPlayerControlsStore(): PlayerControlsStore {
  const boxes = {
    reading: signal<StageRectTuple | null>(null),
    quality: signal<StageRectTuple | null>(null),
    line: signal<StageRectTuple | null>(null),
  };
  const owners = new Map<PlayerRectKey, object>();
  const clearBoxes = () => {
    owners.clear();
    boxes.reading(null);
    boxes.quality(null);
    boxes.line(null);
  };
  const stageSig: Signal<PlayerStageProjection | null> = signal<PlayerStageProjection | null>(null);
  const covered = signal(false);
  const detached = signal(false);
  const rawVisibleSig = signal(true);
  const lockedSig = signal(false);
  const scrubMsSig = signal<number | null>(null);
  const gestureHudSig = signal<GestureHudProjection | null>(null);
  const pauseBadgeSeqSig = signal(0);
  const localBoostSig = signal(false);
  const barsAlphaOverrideSig = signal<number | null>(null);

  // Exact parity with `6d8dfca:src/app/overlay_motion.rs:338-345`:
  // direct state predicate (no playing -> paused edge gate, does NOT exclude `audioOnly`).
  const pauseBadgeActive = computed<boolean>(() => {
    const st = stageSig();
    if (covered() || st === null) return false;
    return (
      st.active &&
      !st.live &&
      st.paused &&
      !st.ended &&
      !st.loading &&
      !lockedSig() &&
      !st.drawerOpen &&
      (st.error === null || st.error.length === 0)
    );
  });

  const controlsVisible = computed<boolean>(
    () =>
      !covered() &&
      computeEffectiveControlsVisible(stageSig(), rawVisibleSig(), lockedSig(), scrubMsSig()),
  );

  const barsAlpha = computed<number>(() => {
    const explicit = barsAlphaOverrideSig();
    if (explicit !== null) return explicit;
    return controlsVisible() ? 1 : 0;
  });

  const boostActive = computed<boolean>(() => {
    const st = stageSig();
    if (st === null || st.live || lockedSig()) return false;
    return st.boostActive || localBoostSig();
  });

  const policy = computed(() => {
    const st = stageSig();
    return st ? gesturePolicy(st, lockedSig()) : null;
  });
  let onHide: (() => void) | undefined;
  let deadline: ReturnType<typeof armDeadline> | undefined;
  let timerKey = '';
  let lastEpoch: number | undefined;
  function schedule(restart = false) {
    const st = untrack(stageSig);
    const locked = untrack(lockedSig);
    const held =
      untrack(covered) ||
      !onHide ||
      !st ||
      !st.active ||
      st.foreground === false ||
      st.pip ||
      st.drawerOpen ||
      !!untrack(gestureHudSig) ||
      untrack(boostActive) ||
      untrack(scrubMsSig) !== null ||
      (!locked && (st.paused || st.ended || !!st.error || st.audioOnly));
    const key =
      held || !untrack(rawVisibleSig)
        ? ''
        : [st.live, st.mediaKey, locked, st.controlsEpoch].join('/');
    if (!restart && key === timerKey) return;
    deadline?.cancel();
    deadline = undefined;
    timerKey = key;
    if (key && st)
      deadline = armDeadline(st.live ? 2500 : 2400, () => {
        deadline = undefined;
        timerKey = '';
        rawVisibleSig(false);
        onHide?.();
      });
  }
  let lastHostControlsVisible: boolean | null = null;
  let lastHostLocked: boolean | null = null;

  return {
    policy,
    surfaceCovered: computed(() => covered() || detached()),
    setStageDetached: detached,
    setSurfaceCovered(next) {
      if (untrack(covered) === next) return;
      batch(() => {
        covered(next);
        if (!next && untrack(pauseBadgeActive)) pauseBadgeSeqSig(untrack(pauseBadgeSeqSig) + 1);
      });
      schedule();
    },
    attachControls(handler) {
      onHide = handler;
      schedule(true);
      return () => {
        if (onHide !== handler) return;
        onHide = undefined;
        deadline?.cancel();
        deadline = undefined;
        timerKey = '';
      };
    },
    rect: (key) => boxes[key](),
    registerRect(key) {
      const lease = {};
      owners.set(key, lease);
      const box = boxes[key];
      box(null);
      return {
        update(next) {
          if (owners.get(key) !== lease) return;
          const prev = untrack(box);
          if (!prev || next.some((v, i) => v !== prev[i])) box(next);
        },
        release() {
          if (owners.get(key) !== lease) return;
          owners.delete(key);
          box(null);
        },
      };
    },
    stage: stageSig,
    controlsVisible,
    locked: lockedSig,
    scrubMs: scrubMsSig,
    gestureHud: gestureHudSig,
    pauseBadgeActive,
    pauseBadgeSeq: pauseBadgeSeqSig,
    barsAlpha,
    boostActive,
    sync(projection) {
      batch(() => {
        const wasBadgeActive = untrack(pauseBadgeActive);
        if (projection === null) {
          clearBoxes();
          stageSig(null);
          lockedSig(false);
          scrubMsSig(null);
          gestureHudSig(null);
          localBoostSig(false);
          barsAlphaOverrideSig(null);
          lastHostControlsVisible = null;
          lastEpoch = undefined;
          lastHostLocked = null;
          return;
        }

        stageSig(projection);

        // Sync host visibility when first attached or when host transitions visibility state.
        if (
          lastHostControlsVisible === null ||
          lastEpoch !== projection.controlsEpoch ||
          lastHostControlsVisible !== projection.controlsVisible
        ) {
          lastEpoch = projection.controlsEpoch;
          lastHostControlsVisible = projection.controlsVisible;
          rawVisibleSig(projection.controlsVisible);
        }

        // Screen lock is only valid in fullscreen non-PiP.
        const effectiveHostLocked = projection.fullscreen && !projection.pip && projection.locked;
        if (!projection.fullscreen || projection.pip) {
          lockedSig(false);
          lastHostLocked = false;
        } else if (lastHostLocked === null || lastHostLocked !== effectiveHostLocked) {
          lastHostLocked = effectiveHostLocked;
          lockedSig(effectiveHostLocked);
        }

        if (!wasBadgeActive && untrack(pauseBadgeActive)) {
          pauseBadgeSeqSig(untrack(pauseBadgeSeqSig) + 1);
        }

        const interrupted =
          !projection.active ||
          !!projection.error ||
          projection.foreground === false ||
          untrack(lockedSig) ||
          projection.drawerOpen ||
          projection.pip ||
          !projection.gesturesEnabled;
        const mode = (['seek', 'volume', 'brightness'] as const)[(projection.gestureKind ?? 0) - 1];
        const current = untrack(gestureHudSig);
        if (interrupted) {
          gestureHudSig(null);
          localBoostSig(false);
          scrubMsSig(null);
        } else if (mode) {
          if (current?.mode !== mode) gestureHudSig({ mode, native: true });
        } else if (current?.native) gestureHudSig(null);
        if (!projection.active || projection.live) {
          scrubMsSig(null);
          localBoostSig(false);
        }
      });
      schedule();
    },
    showControls() {
      rawVisibleSig(true);
      schedule(true);
    },
    hideControls() {
      rawVisibleSig(false);
      schedule(true);
    },
    toggleControls() {
      const next = !untrack(controlsVisible);
      rawVisibleSig(next);
      schedule(true);
    },
    setLocked(next) {
      const st = untrack(stageSig);
      if (st !== null && (!st.fullscreen || st.pip)) {
        lockedSig(false);
        return;
      }
      batch(() => {
        lockedSig(next);
        if (next) {
          gestureHudSig(null);
          scrubMsSig(null);
          localBoostSig(false);
          rawVisibleSig(true);
        }
      });
      schedule(true);
    },
    toggleLocked() {
      const st = untrack(stageSig);
      if (st !== null && (!st.fullscreen || st.pip)) {
        lockedSig(false);
        return;
      }
      const next = !untrack(lockedSig);
      batch(() => {
        lockedSig(next);
        if (next) {
          gestureHudSig(null);
          scrubMsSig(null);
          localBoostSig(false);
          rawVisibleSig(true);
        }
      });
      schedule(true);
    },
    beginScrub(ms) {
      const st = untrack(stageSig);
      if (st !== null && (st.live || st.durationMs <= 0)) return;
      batch(() => {
        rawVisibleSig(true);
        scrubMsSig(clampScrubMs(ms, st));
      });
      schedule(true);
    },
    updateScrub(ms) {
      const st = untrack(stageSig);
      if (st !== null && (st.live || st.durationMs <= 0)) return;
      scrubMsSig(clampScrubMs(ms, st));
      schedule();
    },
    commitScrub(_ms) {
      scrubMsSig(null);
      schedule(true);
    },
    cancelScrub() {
      scrubMsSig(null);
      schedule(true);
    },
    setGestureHud(hud) {
      gestureHudSig(hud);
      schedule(true);
    },
    setLocalBoost(active) {
      const st = untrack(stageSig);
      if (active && (untrack(lockedSig) || (st !== null && st.live))) {
        localBoostSig(false);
        return;
      }
      localBoostSig(active);
      schedule(true);
    },
    setBarsAlpha(alpha) {
      barsAlphaOverrideSig(Math.max(0, Math.min(1, Number.isFinite(alpha) ? alpha : 0)));
    },
    reset() {
      batch(() => {
        clearBoxes();
        stageSig(null);
        covered(false);
        rawVisibleSig(true);
        lockedSig(false);
        scrubMsSig(null);
        gestureHudSig(null);
        pauseBadgeSeqSig(0);
        localBoostSig(false);
        barsAlphaOverrideSig(null);
        lastHostControlsVisible = null;
        lastEpoch = undefined;
        lastHostLocked = null;
      });
      schedule(true);
    },
  };
}
