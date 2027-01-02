/**
 * Reactive store for player stage controls visibility, lock state, scrubbing,
 * gesture HUD, and pause badge trigger.
 *
 * Visibility rules follow `docs/ui-guidelines.md`:
 * - Paused, ended, VOD error, audio-only, open drawer, or active scrub
 *   keep controls persistently visible unless locked.
 * - Normal playback follows host `controlsVisible` (auto-hides after 2.4s VOD / 2.5s live).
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
export interface PlayerControlsStore {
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
    if (st === null) return false;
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

  const controlsVisible = computed<boolean>(() =>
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

  let lastHostControlsVisible: boolean | null = null;
  let lastHostLocked: boolean | null = null;
  let lastHostGestureHud: GestureHudProjection | null = null;

  return {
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
          lastHostLocked = null;
          lastHostGestureHud = null;
          return;
        }

        stageSig(projection);

        // Sync host visibility when first attached or when host transitions visibility state.
        if (
          lastHostControlsVisible === null ||
          lastHostControlsVisible !== projection.controlsVisible
        ) {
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

        // Sync host gesture HUD without clobbering local transient HUD unless host cleared its own.
        if (projection.gestureHud !== null) {
          gestureHudSig(projection.gestureHud);
          lastHostGestureHud = projection.gestureHud;
        } else if (lastHostGestureHud !== null) {
          gestureHudSig(null);
          lastHostGestureHud = null;
        }

        if (!projection.active || projection.live) {
          scrubMsSig(null);
          localBoostSig(false);
        }
      });
    },
    showControls() {
      rawVisibleSig(true);
    },
    hideControls() {
      rawVisibleSig(false);
    },
    toggleControls() {
      const next = !untrack(controlsVisible);
      rawVisibleSig(next);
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
          scrubMsSig(null);
          localBoostSig(false);
          rawVisibleSig(true);
        }
      });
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
          scrubMsSig(null);
          localBoostSig(false);
          rawVisibleSig(true);
        }
      });
    },
    beginScrub(ms) {
      const st = untrack(stageSig);
      if (st !== null && (st.live || st.durationMs <= 0)) return;
      batch(() => {
        rawVisibleSig(true);
        scrubMsSig(clampScrubMs(ms, st));
      });
    },
    updateScrub(ms) {
      const st = untrack(stageSig);
      if (st !== null && (st.live || st.durationMs <= 0)) return;
      scrubMsSig(clampScrubMs(ms, st));
    },
    commitScrub(_ms) {
      scrubMsSig(null);
    },
    cancelScrub() {
      scrubMsSig(null);
    },
    setGestureHud(hud) {
      gestureHudSig(hud);
    },
    setLocalBoost(active) {
      const st = untrack(stageSig);
      if (active && (untrack(lockedSig) || (st !== null && st.live))) {
        localBoostSig(false);
        return;
      }
      localBoostSig(active);
    },
    setBarsAlpha(alpha) {
      barsAlphaOverrideSig(Math.max(0, Math.min(1, Number.isFinite(alpha) ? alpha : 0)));
    },
    reset() {
      batch(() => {
        clearBoxes();
        stageSig(null);
        rawVisibleSig(true);
        lockedSig(false);
        scrubMsSig(null);
        gestureHudSig(null);
        pauseBadgeSeqSig(0);
        localBoostSig(false);
        barsAlphaOverrideSig(null);
        lastHostControlsVisible = null;
        lastHostLocked = null;
        lastHostGestureHud = null;
      });
    },
  };
}
