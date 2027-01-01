/**
 * Zero-reflow 40×40dp native Slot + `lim-motion` floating pull-to-refresh indicator
 * (`PullRefreshIndicator`).
 *
 * - 120Hz pure-Rust scroll-derived bindings (`lim-scroll-store`):
 *   - `pullTranslateSlot`: `bindScrollTransform({ kind: 'translate', source: 'pullOffset', axis: 'y' })`
 *   - `pullFadeSlot`: `bindScrollRamp('pullProgress', 0, 1, 0, 1 / 3)` (`clamp(progress * 3)`)
 *   - `pullScaleSlot`: `bindScrollTransform({ kind: 'scale', source: 'pullProgress', from: 0.72, to: 1.0, start: 0, end: 1 / 3, pivot: [20, 20] })`
 *   - `iconRotateSlot`: `bindScrollTransform({ kind: 'rotate', source: 'pullProgress', fromDeg: 0, toDeg: 300, start: 0, end: 1, pivot: [9, 9] })`
 * - Zero Picture re-recording on armed state flips: cross-fades two statically pre-recorded
 *   `Icon('refresh', 18dp)` nodes (`muted` <-> `accent`) via 120ms `lim-motion` scalar tweens.
 * - Release / cancel retract: 120ms `lim-motion` ease (`translateY: 0 -> -18dp`, `opacity: 1 -> 0`)
 *   calling `controller.resetPull()` on settle; interrupted immediately if a new pull starts;
 *   snaps instantaneously under `reducedMotion`.
 */

import {
  LimNode,
  Show,
  createSlot,
  fixed,
  signal,
  untrack,
  watch,
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import {
  ClipScope,
  HitMode,
  SlotKind,
  skia,
  taffy,
  type TaffyStyle,
  type VisualSpec,
} from '@lim/ui-core';
import { ElevationShadow, Icon } from '../../components';
import { createMatrixTweenController, createScalarTweenController } from '../../native/motion';
import type {
  DerivedBindingHandle,
  DerivedRampBindingHandle,
  ScrollControllerHandle,
  ScrollStateEvent,
} from '../../native/scroll';
import { DURATION } from '../../theme/motion';
import { color4f, type ThemePalette } from '../../theme/tokens';

export const PULL_INDICATOR_CONTAINER_SIZE = 40;
const PULL_CIRCLE_SIZE = 36;
const PULL_CIRCLE_RADIUS = 18;
const PULL_CIRCLE_INSET = (PULL_INDICATOR_CONTAINER_SIZE - PULL_CIRCLE_SIZE) * 0.5;
const PULL_ICON_SIZE = 18;
const PULL_RETRACT_SHIFT_Y = -18;
const PULL_MOTION_SECS = DURATION.micro / 1000;
const PULL_EDGE_ONLY_THRESHOLD = Number.POSITIVE_INFINITY;

export interface PullRefreshIndicatorProps {
  readonly controller: Accessor<ScrollControllerHandle | null>;
  readonly width: Accessor<number>;
  readonly topOffset: Accessor<number>;
  readonly palette: Accessor<ThemePalette>;
  readonly reduced: Accessor<boolean>;
}

export function PullRefreshIndicator(scope: Scope, props: PullRefreshIndicatorProps): LimChild {
  const t = taffy();

  // 120Hz scroll-derived slots owned by indicator scope so they stay primed across pulls.
  const pullTranslateSlot = createSlot(scope, SlotKind.Matrix, skia().Matrix.identity());
  const pullFadeSlot = createSlot(scope, SlotKind.Scalar, 0);
  const pullScaleSlot = createSlot(scope, SlotKind.Matrix, skia().Matrix.identity());
  const iconRotateSlot = createSlot(scope, SlotKind.Matrix, skia().Matrix.identity());

  // 120ms lim-motion retract slots (outer wrapper: 0 -> -18dp, opacity 1 -> 0).
  const retractMatrixSlot = createSlot(scope, SlotKind.Matrix, skia().Matrix.identity());
  const retractAlphaSlot = createSlot(scope, SlotKind.Scalar, 1);
  const retractMatrixTween = createMatrixTweenController(scope, retractMatrixSlot.handle, {
    pivot: [0, 0],
    initial: [1, 1, 0, 0],
    durationSecs: PULL_MOTION_SECS,
    curve: 'ease',
  });
  const retractAlphaTween = createScalarTweenController(scope, retractAlphaSlot.handle, {
    initial: 1,
    durationSecs: PULL_MOTION_SECS,
    curve: 'ease',
  });

  // 120ms lim-motion cross-fade slots between statically recorded muted & accent `Icon('refresh')`.
  const mutedAlphaSlot = createSlot(scope, SlotKind.Scalar, 1);
  const accentAlphaSlot = createSlot(scope, SlotKind.Scalar, 0);
  const mutedAlphaTween = createScalarTweenController(scope, mutedAlphaSlot.handle, {
    initial: 1,
    durationSecs: PULL_MOTION_SECS,
    curve: 'smooth',
  });
  const accentAlphaTween = createScalarTweenController(scope, accentAlphaSlot.handle, {
    initial: 0,
    durationSecs: PULL_MOTION_SECS,
    curve: 'smooth',
  });

  const visibleSig = signal(false);
  let activeCtrl: ScrollControllerHandle | null = null;
  let translateBinding: DerivedBindingHandle | null = null;
  let fadeBinding: DerivedRampBindingHandle | null = null;
  let scaleBinding: DerivedBindingHandle | null = null;
  let rotateBinding: DerivedBindingHandle | null = null;
  let unsubScroll: (() => void) | null = null;

  let wasPullEngaged = false;
  let wasArmed = false;
  let retracting = false;
  let retractRunGen = 0;

  const snapIdleState = (resetNative: boolean): void => {
    retractRunGen++;
    retracting = false;
    wasPullEngaged = false;
    wasArmed = false;
    retractMatrixTween.snap([1, 1, 0, 0]);
    retractAlphaTween.snap(1);
    mutedAlphaTween.snap(1);
    accentAlphaTween.snap(0);
    if (resetNative) {
      activeCtrl?.resetPull();
    }
    if (untrack(visibleSig)) {
      visibleSig(false);
    }
  };

  const applyArmedTransition = (armed: boolean, immediate: boolean): void => {
    const targetMuted = armed ? 0 : 1;
    const targetAccent = armed ? 1 : 0;
    if (immediate || untrack(props.reduced)) {
      mutedAlphaTween.snap(targetMuted);
      accentAlphaTween.snap(targetAccent);
    } else {
      mutedAlphaTween.start(targetMuted, { durationSecs: PULL_MOTION_SECS, curve: 'smooth' });
      accentAlphaTween.start(targetAccent, { durationSecs: PULL_MOTION_SECS, curve: 'smooth' });
    }
  };

  const handlePullEvent = (event: ScrollStateEvent): void => {
    const pullEngaged =
      event.pullEngaged !== undefined ? event.pullEngaged === true : event.pullActive === true;
    const pullArmed = event.pullArmed === true;

    if (pullEngaged && !wasPullEngaged) {
      // Enter pull gesture (or interrupt in-flight retract immediately).
      retractRunGen++;
      retracting = false;
      wasPullEngaged = true;
      wasArmed = pullArmed;
      retractMatrixTween.snap([1, 1, 0, 0]);
      retractAlphaTween.snap(1);
      applyArmedTransition(pullArmed, true);
      visibleSig(true);
      return;
    }

    if (pullEngaged) {
      // Finger remains engaged (even if pushed back to pullOffset == 0 deadzone):
      // never retract or call resetPull() mid-gesture so re-pulling arms normally.
      if (pullArmed !== wasArmed) {
        wasArmed = pullArmed;
        applyArmedTransition(pullArmed, false);
      }
      return;
    }

    if (wasPullEngaged) {
      // Edge transition: `pullEngaged: true -> false` (release, system cancel, or pushed past start).
      wasPullEngaged = false;
      wasArmed = false;
      const offsetAlreadyZero = event.pullOffset !== undefined && event.pullOffset <= 0;
      if (untrack(props.reduced) || offsetAlreadyZero) {
        snapIdleState(true);
        return;
      }
      const ctrlForReset = activeCtrl;
      const gen = ++retractRunGen;
      retracting = true;
      retractMatrixTween.start([1, 1, 0, PULL_RETRACT_SHIFT_Y], {
        from: [1, 1, 0, 0],
        durationSecs: PULL_MOTION_SECS,
        curve: 'ease',
      });
      retractAlphaTween.start(
        0,
        {
          from: 1,
          durationSecs: PULL_MOTION_SECS,
          curve: 'ease',
        },
        () => {
          if (gen !== retractRunGen) return;
          retracting = false;
          ctrlForReset?.resetPull();
          retractMatrixTween.snap([1, 1, 0, 0]);
          retractAlphaTween.snap(1);
          mutedAlphaTween.snap(1);
          accentAlphaTween.snap(0);
          visibleSig(false);
        },
      );
    }
  };

  const unbindController = (): void => {
    unsubScroll?.();
    unsubScroll = null;
    translateBinding?.dispose();
    translateBinding = null;
    fadeBinding?.dispose();
    fadeBinding = null;
    scaleBinding?.dispose();
    scaleBinding = null;
    rotateBinding?.dispose();
    rotateBinding = null;
    activeCtrl = null;
  };

  const bindController = (ctrl: ScrollControllerHandle | null): void => {
    unbindController();
    snapIdleState(false);
    if (ctrl === null) return;
    activeCtrl = ctrl;
    translateBinding = ctrl.bindScrollTransform(pullTranslateSlot.handle, {
      kind: 'translate',
      source: 'pullOffset',
      axis: 'y',
    });
    fadeBinding = ctrl.bindScrollRamp(pullFadeSlot.handle, 'pullProgress', 0, 1, 0, 1 / 3);
    scaleBinding = ctrl.bindScrollTransform(pullScaleSlot.handle, {
      kind: 'scale',
      source: 'pullProgress',
      from: 0.72,
      to: 1.0,
      start: 0,
      end: 1 / 3,
      pivot: [PULL_INDICATOR_CONTAINER_SIZE * 0.5, PULL_INDICATOR_CONTAINER_SIZE * 0.5],
    });
    rotateBinding = ctrl.bindScrollTransform(iconRotateSlot.handle, {
      kind: 'rotate',
      source: 'pullProgress',
      fromDeg: 0,
      toDeg: 300,
      start: 0,
      end: 1,
      pivot: [PULL_ICON_SIZE * 0.5, PULL_ICON_SIZE * 0.5],
    });
    unsubScroll = ctrl.subscribe(handlePullEvent, PULL_EDGE_ONLY_THRESHOLD);
  };

  watch(scope, props.controller, bindController);
  bindController(untrack(props.controller));

  watch(scope, props.reduced, (isReduced) => {
    if (isReduced && retracting) {
      snapIdleState(true);
    }
  });

  scope.onCleanup(() => {
    unbindController();
    retractRunGen++;
  });

  const outerBoxStyle = (): TaffyStyle => ({
    display: t.Display.Flex,
    position: t.Position.Absolute,
    alignItems: t.AlignItems.Center,
    justifyContent: t.JustifyContent.Center,
    inset: {
      left: t.LengthPercentageAuto.length(
        Math.max(0, props.width() * 0.5 - PULL_INDICATOR_CONTAINER_SIZE * 0.5),
      ),
      top: t.LengthPercentageAuto.length(props.topOffset() - 42),
    },
    size: {
      width: t.Dimension.length(PULL_INDICATOR_CONTAINER_SIZE),
      height: t.Dimension.length(PULL_INDICATOR_CONTAINER_SIZE),
    },
  });

  const full40Style = fixed<TaffyStyle>({
    display: t.Display.Flex,
    position: t.Position.Relative,
    alignItems: t.AlignItems.Center,
    justifyContent: t.JustifyContent.Center,
    size: {
      width: t.Dimension.length(PULL_INDICATOR_CONTAINER_SIZE),
      height: t.Dimension.length(PULL_INDICATOR_CONTAINER_SIZE),
    },
  });

  return Show({
    when: visibleSig,
    children: (indicatorScope) =>
      // Layer 1: 120ms lim-motion retract wrapper (`translateY: 0 -> -18dp`, `opacity: 1 -> 0`)
      LimNode(
        {
          style: outerBoxStyle,
          visual: fixed<VisualSpec>({
            clip: ClipScope.None,
            hit: HitMode.IgnoreSubtree,
            transform: retractMatrixSlot.handle,
            layer: { opacity: retractAlphaSlot.handle },
          }),
        },
        // Layer 2: 120Hz native `pullOffset` Y translate + `pullProgress` opacity ramp
        LimNode(
          {
            style: full40Style,
            visual: fixed<VisualSpec>({
              clip: ClipScope.None,
              hit: HitMode.IgnoreSubtree,
              transform: pullTranslateSlot.handle,
              layer: { opacity: pullFadeSlot.handle },
            }),
          },
          // Layer 3: 120Hz native `pullProgress` scale (`0.72 -> 1.0`, pivot `[20, 20]`)
          LimNode(
            {
              style: full40Style,
              visual: fixed<VisualSpec>({
                clip: ClipScope.None,
                hit: HitMode.IgnoreSubtree,
                transform: pullScaleSlot.handle,
              }),
            },
            // Analytical GPU outer elevation shadow (`level="small"`, `radius=18`, aligned to 36×36 circle)
            ElevationShadow(indicatorScope, {
              level: fixed('small'),
              dark: () => props.palette().dark,
              width: fixed(PULL_CIRCLE_SIZE),
              height: fixed(PULL_CIRCLE_SIZE),
              radius: fixed(PULL_CIRCLE_RADIUS),
              style: fixed<TaffyStyle>({
                inset: {
                  left: t.LengthPercentageAuto.length(PULL_CIRCLE_INSET),
                  top: t.LengthPercentageAuto.length(PULL_CIRCLE_INSET),
                },
              }),
            }),
            // 36×36dp solid circle (`palette.surface` fill + 1px `palette.line` stroke)
            LimNode(
              {
                style: fixed<TaffyStyle>({
                  display: t.Display.Flex,
                  alignItems: t.AlignItems.Center,
                  justifyContent: t.JustifyContent.Center,
                  size: {
                    width: t.Dimension.length(PULL_CIRCLE_SIZE),
                    height: t.Dimension.length(PULL_CIRCLE_SIZE),
                  },
                }),
                visual: (): VisualSpec => {
                  const p = props.palette();
                  return {
                    shape: { kind: 'SelfRRect', radius: PULL_CIRCLE_RADIUS },
                    hit: HitMode.IgnoreSubtree,
                    underlay: [
                      { op: 'shape', paint: { color: color4f(p.surface), antiAlias: true } },
                      {
                        op: 'shape',
                        geometry: {
                          kind: 'SelfRRect',
                          radius: PULL_CIRCLE_RADIUS,
                          inset: 0.5,
                        },
                        paint: {
                          style: 'Stroke',
                          strokeWidth: 1,
                          color: color4f(p.line),
                          antiAlias: true,
                        },
                      },
                    ],
                  };
                },
              },
              // 18×18dp icon container rotated `0 -> 300 deg` around `[9, 9]` at 120Hz
              LimNode(
                {
                  style: fixed<TaffyStyle>({
                    display: t.Display.Flex,
                    position: t.Position.Relative,
                    size: {
                      width: t.Dimension.length(PULL_ICON_SIZE),
                      height: t.Dimension.length(PULL_ICON_SIZE),
                    },
                  }),
                  visual: fixed<VisualSpec>({
                    hit: HitMode.IgnoreSubtree,
                    transform: iconRotateSlot.handle,
                  }),
                },
                // Static pre-recorded muted refresh icon
                LimNode(
                  {
                    style: fixed<TaffyStyle>({
                      position: t.Position.Absolute,
                      inset: {
                        left: t.LengthPercentageAuto.length(0),
                        top: t.LengthPercentageAuto.length(0),
                      },
                      size: {
                        width: t.Dimension.length(PULL_ICON_SIZE),
                        height: t.Dimension.length(PULL_ICON_SIZE),
                      },
                    }),
                    visual: fixed<VisualSpec>({
                      hit: HitMode.IgnoreSubtree,
                      layer: { opacity: mutedAlphaSlot.handle },
                    }),
                  },
                  Icon(indicatorScope, {
                    name: fixed('refresh'),
                    size: fixed(PULL_ICON_SIZE),
                    color: () => color4f(props.palette().muted),
                  }),
                ),
                // Static pre-recorded accent refresh icon (cross-fades in over 120ms when armed)
                LimNode(
                  {
                    style: fixed<TaffyStyle>({
                      position: t.Position.Absolute,
                      inset: {
                        left: t.LengthPercentageAuto.length(0),
                        top: t.LengthPercentageAuto.length(0),
                      },
                      size: {
                        width: t.Dimension.length(PULL_ICON_SIZE),
                        height: t.Dimension.length(PULL_ICON_SIZE),
                      },
                    }),
                    visual: fixed<VisualSpec>({
                      hit: HitMode.IgnoreSubtree,
                      layer: { opacity: accentAlphaSlot.handle },
                    }),
                  },
                  Icon(indicatorScope, {
                    name: fixed('refresh'),
                    size: fixed(PULL_ICON_SIZE),
                    color: () => color4f(props.palette().accent),
                  }),
                ),
              ),
            ),
          ),
        ),
      ),
  });
}
