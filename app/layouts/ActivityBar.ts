import {
  batch,
  createSlot,
  LimNode,
  shallowArrayEqual,
  Show,
  signal,
  untrack,
  watch,
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import { hexColor4f, HitMode, skia, SlotKind, taffy, type Vec4 } from '@lim/ui-core';
import { createMatrixTweenController, createScalarTweenController } from '../native/motion';
import { DURATION } from '../theme/motion';

export interface ActivityBarProps {
  readonly loading: Accessor<boolean>;
  readonly width: Accessor<number>;
  readonly top: Accessor<number>;
  readonly dark: Accessor<boolean>;
  readonly reduced: Accessor<boolean>;
}

type ActivityPhase = 'hidden' | 'active' | 'closing';

const DEBOUNCE_SECS = DURATION.micro / 1000;
const FADE_SECS = DURATION.micro / 1000;
const CYCLE_SECS = (DURATION.standard * 6) / 1000;
const BAR_WIDTH_RATIO = 0.3;
const ALPHA_DEBOUNCE_EPS = 1e-4;
const IDENTITY_TRANSFORM: Vec4 = [1, 1, 0, 0];

/**
 * Native `lim-motion` driven top loading bar (zero per-frame JS re-entry).
 * Enforces a 120 ms debounce delay, 120 ms ease fade-in/out, and continuous
 * 960 ms linear sweep across `[-0.3 * w, w]`.
 */
export function ActivityBar(
  scope: Scope,
  props: ActivityBarProps,
): {
  readonly node: LimChild;
  readonly active: () => boolean;
} {
  const t = taffy();
  const px = t.Dimension.length;
  const inset = t.LengthPercentageAuto.length;

  const alphaSlot = createSlot(scope, SlotKind.Scalar, 0);
  const offsetSlot = createSlot(scope, SlotKind.Matrix, skia().Matrix.identity());

  const alphaTween = createScalarTweenController(scope, alphaSlot.handle, {
    initial: 0,
    curve: 'ease',
    durationSecs: FADE_SECS,
  });
  const slideTween = createMatrixTweenController(scope, offsetSlot.handle, {
    pivot: [0, 0],
    initial: IDENTITY_TRANSFORM,
    curve: 'linear',
    durationSecs: CYCLE_SECS,
  });

  const visible = signal(false);
  let phase: ActivityPhase = 'hidden';
  let lastWidth = untrack(props.width);

  const startSlideLoop = (w: number, delaySecs: number): void => {
    lastWidth = w;
    if (w <= 0) {
      slideTween.snap(IDENTITY_TRANSFORM);
      return;
    }
    slideTween.start([1, 1, w, 0], {
      from: [1, 1, -BAR_WIDTH_RATIO * w, 0],
      delaySecs,
      durationSecs: CYCLE_SECS,
      curve: 'linear',
      repeat: 'loop',
      reducedMotion: false,
    });
  };

  const handleFadeOutSettled = (): void => {
    if (scope.disposed || scope.closing) return;
    if (phase !== 'closing') return;
    slideTween.cancel();
    batch(() => {
      phase = 'hidden';
      visible(false);
    });
  };

  watch(
    scope,
    () => [props.loading(), props.reduced()] as const,
    ([loading, reduced]) => {
      const w = untrack(props.width);

      if (reduced) {
        if (loading) {
          phase = 'active';
          visible(true);
          alphaTween.snap(1);
          slideTween.snap(IDENTITY_TRANSFORM);
        } else {
          phase = 'hidden';
          visible(false);
          alphaTween.snap(0);
          slideTween.snap(IDENTITY_TRANSFORM);
        }
        return;
      }

      if (loading) {
        if (phase === 'hidden') {
          phase = 'active';
          visible(true);
          alphaTween.start(1, {
            from: 0,
            delaySecs: DEBOUNCE_SECS,
            durationSecs: FADE_SECS,
            curve: 'ease',
            reducedMotion: false,
          });
          startSlideLoop(w, DEBOUNCE_SECS);
        } else if (phase === 'closing') {
          phase = 'active';
          alphaTween.start(1, {
            delaySecs: 0,
            durationSecs: FADE_SECS,
            curve: 'ease',
            reducedMotion: false,
          });
          if (!slideTween.isActive() && w > 0) {
            startSlideLoop(w, 0);
          }
        } else if (!slideTween.isActive() && w > 0) {
          // Transitioned out of reducedMotion while already visible.
          startSlideLoop(w, 0);
        }
        return;
      }

      if (phase === 'hidden') return;

      if (phase === 'active' && alphaTween.current() <= ALPHA_DEBOUNCE_EPS) {
        alphaTween.cancel();
        slideTween.cancel();
        phase = 'hidden';
        visible(false);
        return;
      }

      if (phase !== 'closing') {
        phase = 'closing';
        alphaTween.start(
          0,
          {
            delaySecs: 0,
            durationSecs: FADE_SECS,
            curve: 'ease',
            reducedMotion: false,
          },
          handleFadeOutSettled,
        );
      }
    },
    { immediate: true, equals: shallowArrayEqual },
  );

  watch(scope, props.width, (nextWidth) => {
    const prevWidth = lastWidth;
    lastWidth = nextWidth;
    if (phase === 'hidden' || untrack(props.reduced)) return;
    if (nextWidth <= 0) {
      slideTween.cancel();
      return;
    }
    if (prevWidth <= 0 || !slideTween.isActive()) {
      startSlideLoop(nextWidth, 0);
      return;
    }
    const curTx = slideTween.current()[2];
    const span = (1 + BAR_WIDTH_RATIO) * prevWidth;
    const frac = Math.max(0, Math.min(1, (curTx + BAR_WIDTH_RATIO * prevWidth) / span));
    if (frac <= 1e-4 || frac >= 1 - 1e-4) {
      startSlideLoop(nextWidth, 0);
      return;
    }
    const newTx = (-BAR_WIDTH_RATIO + (1 + BAR_WIDTH_RATIO) * frac) * nextWidth;
    const remaining = (1 - frac) * CYCLE_SECS;
    slideTween.start(
      [1, 1, nextWidth, 0],
      {
        from: [1, 1, newTx, 0],
        delaySecs: 0,
        durationSecs: remaining,
        curve: 'linear',
        repeat: 'none',
        reducedMotion: false,
      },
      () => {
        if (scope.disposed || scope.closing) return;
        if (phase === 'hidden' || untrack(props.reduced)) return;
        startSlideLoop(untrack(props.width), 0);
      },
    );
  });

  const node = Show({
    when: visible,
    children: () =>
      LimNode({
        style: () => ({
          position: t.Position.Absolute,
          inset: { left: inset(0), top: inset(props.top()) },
          size: {
            width: t.Dimension.percent(props.reduced() ? 1 : BAR_WIDTH_RATIO),
            height: px(2),
          },
        }),
        visual: () => ({
          transform: offsetSlot.handle,
          layer: { opacity: alphaSlot.handle },
          hit: HitMode.IgnoreSubtree,
          content: [
            { op: 'shape', paint: { color: hexColor4f(props.dark() ? '#edeef0' : '#181a1f') } },
          ],
        }),
      }),
  });

  return {
    node,
    active: () => alphaTween.isActive() || slideTween.isActive(),
  };
}
