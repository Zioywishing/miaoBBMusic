/**
 * Stage gesture surface mounted above the video/danmaku/subtitle stack and below `PlayerControls`.
 *
 * Registers its root `NodeHandle` with `StageSurfaceStore` (`gestureNode`) so native Rust pointer
 * routing can also identify stage gestures cleanly, while handling single-tap visibility toggle,
 * double-tap play/pause or ±10s seek, 500 ms long-press 2.0× speed boost, and locked-screen
 * tap-to-flash-lock-button directly in TS without `setTimeout` or frame-by-frame polling.
 */

import { HitMode, SlotKind, taffy, type NodeHandle, type TaffyStyle } from '@lim/ui-core';
import {
  LimNode,
  computed,
  createSlot,
  fixed,
  untrack,
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import { useInteractive, type InteractionRegistry, type PointerDetail } from '@lim/signals-widgets';
import type { GestureHudProjection, PlayerStageProjection } from '../../contracts/player';
import { createScalarTweenController } from '../../native/motion';
import type { PlayerActionIntent } from '../../native/uiIntents';
import type { PlayerControlsStore } from '../../stores/player/controls';

export interface GestureOverlayProps {
  readonly stage: Accessor<PlayerStageProjection>;
  readonly controls: PlayerControlsStore;
  readonly width: Accessor<number>;
  readonly height: Accessor<number>;
  readonly interactions: InteractionRegistry;
  readonly onMountGestureNode?: ((handle: NodeHandle) => void) | undefined;
  readonly onUnmountGestureNode?: (() => void) | undefined;
  readonly onAction: (intent: PlayerActionIntent) => void;
  readonly nowMs?: (() => number) | undefined;
}

const DOUBLE_TAP_WINDOW_MS = 280;
const DOUBLE_TAP_MAX_DIST_DP = 56;
const DOUBLE_TAP_SEEK_MS = 10_000;
const DOUBLE_TAP_HUD_DURATION_SECS = 0.65;

export function GestureOverlay(scope: Scope, props: GestureOverlayProps): LimChild {
  const t = taffy();

  let lastTapMs = 0;
  let lastTapX = 0;
  let preTapVisible = true;
  let localBoosting = false;
  let speedBeforeBoost = 1;
  let hudGen = 0;

  const hudTimerSlot = createSlot(scope, SlotKind.Scalar, 0);
  const hudTimerTween = createScalarTweenController(scope, hudTimerSlot.handle, {
    initial: 0,
    curve: 'linear',
    durationSecs: DOUBLE_TAP_HUD_DURATION_SECS,
  });

  const clearTransientHud = (): void => {
    hudGen += 1;
    hudTimerTween.snap(0);
    props.controls.setGestureHud(null);
  };

  const showTransientHud = (hud: GestureHudProjection): void => {
    const token = ++hudGen;
    props.controls.setGestureHud(hud);
    hudTimerTween.start(
      1,
      {
        from: 0,
        durationSecs: DOUBLE_TAP_HUD_DURATION_SECS,
        curve: 'linear',
        reducedMotion: false,
      },
      () => {
        if (hudGen === token && !scope.disposed) {
          props.controls.setGestureHud(null);
        }
      },
    );
  };

  const readNowMs = (pointer?: PointerDetail | null): number => {
    if (props.nowMs !== undefined) return props.nowMs();
    if (pointer && Number.isFinite(pointer.timestampSecs) && pointer.timestampSecs > 0) {
      return pointer.timestampSecs * 1000;
    }
    return Date.now();
  };

  const endBoostIfActive = (): void => {
    if (!localBoosting) return;
    localBoosting = false;
    const restore = speedBeforeBoost;
    speedBeforeBoost = 1;
    props.controls.setLocalBoost(false);
    props.onAction({ kind: 'playerAction', op: 'setSpeed', speed: restore });
  };

  scope.onCleanup(() => {
    endBoostIfActive();
    clearTransientHud();
  });

  const interactive = useInteractive(scope, props.interactions, {
    trackPress: false,
    trackHover: false,
    onClick: (_handle, pointer) => {
      const st = untrack(props.stage);
      if (localBoosting) {
        endBoostIfActive();
        return;
      }

      // Locked screen: ONLY flash the lock button; never trigger play/pause/seek or other actions.
      if (untrack(props.controls.locked)) {
        lastTapMs = 0;
        props.controls.toggleControls();
        props.onAction({
          kind: 'playerAction',
          op: 'setControlsVisible',
          visible: untrack(props.controls.controlsVisible),
        });
        return;
      }

      // Close any open live popover on stage tap.
      if (untrack(props.controls.activeLivePopover) !== null) {
        props.controls.setActiveLivePopover(null);
        return;
      }

      const now = readNowMs(pointer);
      const w = Math.max(1, untrack(props.width));
      const localX = pointer?.localPos?.[0] ?? w * 0.5;
      const canDoubleTap =
        st.gesturesEnabled &&
        !st.pip &&
        (st.error === null || st.error.length === 0) &&
        (!st.live || st.liveOnline);

      const isDoubleTap =
        canDoubleTap &&
        lastTapMs > 0 &&
        now >= lastTapMs &&
        now - lastTapMs <= DOUBLE_TAP_WINDOW_MS &&
        Math.abs(localX - lastTapX) <= DOUBLE_TAP_MAX_DIST_DP;

      if (isDoubleTap) {
        lastTapMs = 0;
        // Restore bar visibility so the first tap of a double-tap does not leave chrome stuck flipped.
        if (preTapVisible) {
          props.controls.showControls();
        } else {
          props.controls.hideControls();
        }
        props.onAction({
          kind: 'playerAction',
          op: 'setControlsVisible',
          visible: preTapVisible,
        });

        if (!st.live && st.durationMs > 0 && localX < w * 0.33) {
          showTransientHud({
            mode: 'doubleTapSeek',
            deltaMs: -DOUBLE_TAP_SEEK_MS,
          });
          props.onAction({
            kind: 'playerAction',
            op: 'seekRelative',
            deltaMs: -DOUBLE_TAP_SEEK_MS,
          });
        } else if (!st.live && st.durationMs > 0 && localX > w * 0.67) {
          showTransientHud({
            mode: 'doubleTapSeek',
            deltaMs: DOUBLE_TAP_SEEK_MS,
          });
          props.onAction({
            kind: 'playerAction',
            op: 'seekRelative',
            deltaMs: DOUBLE_TAP_SEEK_MS,
          });
        } else {
          showTransientHud({ mode: 'doubleTapToggle' });
          props.onAction({ kind: 'playerAction', op: 'toggle' });
        }
        return;
      }

      // First / single tap: toggle controls visibility immediately.
      preTapVisible = untrack(props.controls.controlsVisible);
      lastTapMs = now;
      lastTapX = localX;
      props.controls.toggleControls();
      props.onAction({
        kind: 'playerAction',
        op: 'setControlsVisible',
        visible: untrack(props.controls.controlsVisible),
      });
    },
    onLongPress: () => {
      const st = untrack(props.stage);
      if (
        untrack(props.controls.locked) ||
        !st.gesturesEnabled ||
        st.live ||
        st.paused ||
        st.ended ||
        st.audioOnly ||
        st.pip ||
        (st.error !== null && st.error.length > 0)
      ) {
        return;
      }
      if (localBoosting) return;
      speedBeforeBoost = Number.isFinite(st.speed) && st.speed >= 0.25 ? st.speed : 1;
      localBoosting = true;
      lastTapMs = 0;
      props.controls.setLocalBoost(true);
      props.onAction({ kind: 'playerAction', op: 'setSpeed', speed: 2.0 });
    },
    onPressChange: (pressed) => {
      if (!pressed) {
        endBoostIfActive();
      }
    },
  });

  const fillStyle = computed<TaffyStyle>(() => ({
    position: t.Position.Absolute,
    inset: {
      left: t.LengthPercentageAuto.length(0),
      top: t.LengthPercentageAuto.length(0),
    },
    size: {
      width: t.Dimension.length(Math.max(0, props.width())),
      height: t.Dimension.length(Math.max(0, props.height())),
    },
  }));

  return LimNode({
    style: fillStyle,
    visual: fixed({ hit: HitMode.SelfOnly }),
    attach: interactive.attach,
    onMountNode: (handle) => {
      props.onMountGestureNode?.(handle);
    },
    onUnmountNode: () => {
      endBoostIfActive();
      clearTransientHud();
      props.onUnmountGestureNode?.();
    },
  });
}
