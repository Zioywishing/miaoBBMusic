/**
 * Reactive store for player stage controls visibility, lock state, scrubbing,
 * gesture HUD, pause badge trigger, and live quality/line popovers.
 *
 * Visibility rules follow `docs/ui-guidelines.md`:
 * - Paused, ended, VOD error, audio-only, open drawer, active scrub, or open live popover
 *   keep controls persistently visible unless locked.
 * - Normal playback follows host `controlsVisible` (auto-hides after 2.4s VOD / 2.5s live).
 * - Buffering (`loading`) NEVER forces controls to pop up — only the independent spinner shows.
 * - Screen lock is valid only in fullscreen non-PiP; when locked, only the lock button flashes.
 */

import { batch, computed, signal, untrack, type Accessor, type Signal } from '@lim/signals-runtime';
import type { GestureHudProjection, PlayerStageProjection } from '../../contracts/player';

export type LivePopoverKind = 'quality' | 'line' | null;

export interface PlayerControlsStore {
  readonly stage: Accessor<PlayerStageProjection | null>;
  readonly controlsVisible: Accessor<boolean>;
  readonly locked: Accessor<boolean>;
  readonly scrubMs: Accessor<number | null>;
  readonly gestureHud: Accessor<GestureHudProjection | null>;
  readonly pauseBadgeActive: Accessor<boolean>;
  readonly pauseBadgeSeq: Accessor<number>;
  readonly activeLivePopover: Accessor<LivePopoverKind>;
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
  setActiveLivePopover(kind: LivePopoverKind): void;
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
  popover: LivePopoverKind,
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
    scrub !== null ||
    popover !== null
  ) {
    return true;
  }
  // Buffering (`stage.loading === true`) intentionally does NOT force controls open.
  return rawVisible;
}

export function createPlayerControlsStore(): PlayerControlsStore {
  const stageSig: Signal<PlayerStageProjection | null> = signal<PlayerStageProjection | null>(null);
  const rawVisibleSig = signal(true);
  const lockedSig = signal(false);
  const scrubMsSig = signal<number | null>(null);
  const gestureHudSig = signal<GestureHudProjection | null>(null);
  const pauseBadgeActiveSig = signal(false);
  const pauseBadgeSeqSig = signal(0);
  const activeLivePopoverSig = signal<LivePopoverKind>(null);
  const localBoostSig = signal(false);
  const barsAlphaOverrideSig = signal<number | null>(null);

  const controlsVisible = computed<boolean>(() =>
    computeEffectiveControlsVisible(
      stageSig(),
      rawVisibleSig(),
      lockedSig(),
      scrubMsSig(),
      activeLivePopoverSig(),
    ),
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
    stage: stageSig,
    controlsVisible,
    locked: lockedSig,
    scrubMs: scrubMsSig,
    gestureHud: gestureHudSig,
    pauseBadgeActive: pauseBadgeActiveSig,
    pauseBadgeSeq: pauseBadgeSeqSig,
    activeLivePopover: activeLivePopoverSig,
    barsAlpha,
    boostActive,
    sync(projection) {
      batch(() => {
        const prev = untrack(stageSig);
        if (projection === null) {
          stageSig(null);
          lockedSig(false);
          scrubMsSig(null);
          gestureHudSig(null);
          pauseBadgeActiveSig(false);
          activeLivePopoverSig(null);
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

        // Trigger pause center badge ONLY when transitioning from playing -> paused on VOD.
        const switchedToPaused =
          prev !== null &&
          prev.active &&
          projection.active &&
          !projection.live &&
          !prev.paused &&
          projection.paused &&
          !projection.ended &&
          (projection.error === null || projection.error.length === 0) &&
          !projection.audioOnly;
        if (switchedToPaused) {
          pauseBadgeActiveSig(true);
          pauseBadgeSeqSig(untrack(pauseBadgeSeqSig) + 1);
        } else if (
          !projection.paused ||
          projection.ended ||
          projection.live ||
          !projection.active ||
          projection.audioOnly ||
          (projection.error !== null && projection.error.length > 0)
        ) {
          pauseBadgeActiveSig(false);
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
        if (!projection.live || untrack(lockedSig)) {
          activeLivePopoverSig(null);
        }
      });
    },
    showControls() {
      rawVisibleSig(true);
    },
    hideControls() {
      rawVisibleSig(false);
      activeLivePopoverSig(null);
    },
    toggleControls() {
      const next = !untrack(controlsVisible);
      rawVisibleSig(next);
      if (!next) {
        activeLivePopoverSig(null);
      }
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
          activeLivePopoverSig(null);
          scrubMsSig(null);
          localBoostSig(false);
          pauseBadgeActiveSig(false);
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
          activeLivePopoverSig(null);
          scrubMsSig(null);
          localBoostSig(false);
          pauseBadgeActiveSig(false);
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
    setActiveLivePopover(kind) {
      const st = untrack(stageSig);
      if (kind !== null && (untrack(lockedSig) || (st !== null && !st.live))) {
        return;
      }
      batch(() => {
        activeLivePopoverSig(kind);
        if (kind !== null) {
          rawVisibleSig(true);
        }
      });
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
        stageSig(null);
        rawVisibleSig(true);
        lockedSig(false);
        scrubMsSig(null);
        gestureHudSig(null);
        pauseBadgeActiveSig(false);
        pauseBadgeSeqSig(0);
        activeLivePopoverSig(null);
        localBoostSig(false);
        barsAlphaOverrideSig(null);
        lastHostControlsVisible = null;
        lastHostLocked = null;
        lastHostGestureHud = null;
      });
    },
  };
}
