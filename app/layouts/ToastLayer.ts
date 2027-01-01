import {
  batch,
  createSlot,
  fixed,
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
import { LimText, TextAlign } from '@lim/signals-widgets';
import { ensureTextFonts } from '../native/fonts';
import { createMatrixTweenController, createScalarTweenController } from '../native/motion';
import { screen } from '../theme/layout';
import { DURATION } from '../theme/motion';

export interface ToastLayerProps {
  readonly text: Accessor<string | false>;
  readonly width: Accessor<number>;
  readonly bottom: Accessor<number>;
  readonly dark: Accessor<boolean>;
  readonly reduced: Accessor<boolean>;
}

type ToastPhase = 'closed' | 'opening' | 'open' | 'closing';

const TOAST_TRAVEL_DP = 8;
const TOAST_DURATION_SECS = DURATION.micro / 1000;
const CLOSED_MATRIX: Vec4 = [1, 1, 0, TOAST_TRAVEL_DP];
const OPEN_MATRIX: Vec4 = [1, 1, 0, 0];
const IMMEDIATE_CLOSE_MIN_ALPHA = 0.01;

/**
 * Native `lim-motion` driven toast layer (zero per-frame JS re-entry).
 * Animates 120 ms ease fade + `dy: 8 <-> 0 dp` enter/exit, freezes `displayText`
 * during exit, and unmounts once in `onSettled`.
 */
export function ToastLayer(
  scope: Scope,
  props: ToastLayerProps,
): {
  readonly node: LimChild;
  readonly active: () => boolean;
  readonly isClosing: () => boolean;
} {
  const t = taffy();
  const pad = t.LengthPercentage.length;
  const ignore = fixed({ hit: HitMode.IgnoreSubtree });

  const alphaSlot = createSlot(scope, SlotKind.Scalar, 0);
  const shiftSlot = createSlot(scope, SlotKind.Matrix, skia().Matrix.translate(0, TOAST_TRAVEL_DP));

  const alphaTween = createScalarTweenController(scope, alphaSlot.handle, {
    initial: 0,
    curve: 'ease',
    durationSecs: TOAST_DURATION_SECS,
  });
  const shiftTween = createMatrixTweenController(scope, shiftSlot.handle, {
    pivot: [0, 0],
    initial: CLOSED_MATRIX,
    curve: 'ease',
    durationSecs: TOAST_DURATION_SECS,
  });

  const displayText = signal<string | false>(false);
  const closingSig = signal(false);
  let phase: ToastPhase = 'closed';

  const handleOpenSettled = (): void => {
    if (scope.disposed || scope.closing) return;
    if (phase === 'opening') {
      phase = 'open';
    }
  };

  const handleCloseSettled = (): void => {
    if (scope.disposed || scope.closing) return;
    if (phase !== 'closing') return;
    batch(() => {
      phase = 'closed';
      closingSig(false);
      displayText(false);
    });
  };

  watch(
    scope,
    () => [props.text(), props.reduced()] as const,
    ([nextText, reduced]) => {
      if (nextText !== false) {
        displayText(nextText);
        if (reduced) {
          phase = 'open';
          closingSig(false);
          alphaTween.snap(1);
          shiftTween.snap(OPEN_MATRIX);
          return;
        }
        if (phase === 'closed' || phase === 'closing') {
          const fromClosed = phase === 'closed';
          phase = 'opening';
          closingSig(false);
          shiftTween.start(OPEN_MATRIX, {
            durationSecs: TOAST_DURATION_SECS,
            curve: 'ease',
            ...(fromClosed ? { from: CLOSED_MATRIX } : {}),
            reducedMotion: false,
          });
          alphaTween.start(
            1,
            {
              durationSecs: TOAST_DURATION_SECS,
              curve: 'ease',
              ...(fromClosed ? { from: 0 } : {}),
              reducedMotion: false,
            },
            handleOpenSettled,
          );
        }
        return;
      }

      if (phase === 'closed') {
        if (untrack(displayText) !== false) displayText(false);
        return;
      }

      if (reduced) {
        batch(() => {
          phase = 'closed';
          closingSig(false);
          displayText(false);
        });
        alphaTween.snap(0);
        shiftTween.snap(CLOSED_MATRIX);
        return;
      }

      if (phase !== 'closing') {
        phase = 'closing';
        closingSig(true);
        const curAlpha = alphaTween.current();
        const fromAlpha = curAlpha <= 1e-4 ? IMMEDIATE_CLOSE_MIN_ALPHA : undefined;
        shiftTween.start(CLOSED_MATRIX, {
          durationSecs: TOAST_DURATION_SECS,
          curve: 'ease',
          reducedMotion: false,
        });
        alphaTween.start(
          0,
          {
            durationSecs: TOAST_DURATION_SECS,
            curve: 'ease',
            ...(fromAlpha !== undefined ? { from: fromAlpha } : {}),
            reducedMotion: false,
          },
          handleCloseSettled,
        );
      }
    },
    { immediate: true, equals: shallowArrayEqual },
  );

  const node = Show({
    when: displayText,
    children: (childScope, text) =>
      LimNode(
        {
          style: () => ({
            ...screen,
            flexDirection: t.FlexDirection.Column,
            alignItems: t.AlignItems.Center,
            justifyContent: t.JustifyContent.End,
            padding: { bottom: pad(props.bottom() + 20) },
          }),
          visual: ignore,
        },
        LimNode(
          {
            style: fixed({
              padding: { left: pad(16), right: pad(16), top: pad(10), bottom: pad(10) },
            }),
            visual: () => ({
              hit: HitMode.IgnoreSubtree,
              transform: shiftSlot.handle,
              layer: { opacity: alphaSlot.handle },
              shape: { kind: 'SelfRRect', radius: 10 },
              underlay: [
                {
                  op: 'shape',
                  paint: {
                    color: hexColor4f(props.dark() ? '#edeef0' : '#181a1f'),
                    antiAlias: true,
                  },
                },
              ],
            }),
          },
          (() => {
            ensureTextFonts();
            return LimText(childScope, {
              text,
              fontSize: fixed(14),
              lineHeight: fixed(21),
              fontWeight: fixed(500),
              maxWidth: () => Math.max(1, Math.min(props.width() - 60, 440)),
              maxLines: fixed(3),
              textAlign: fixed(TextAlign.Center),
              color: () => hexColor4f(props.dark() ? '#0e0f12' : '#fff'),
            });
          })(),
        ),
      ),
  });

  return {
    node,
    active: () =>
      phase === 'opening' || phase === 'closing' || alphaTween.isActive() || shiftTween.isActive(),
    isClosing: () => closingSig(),
  };
}
