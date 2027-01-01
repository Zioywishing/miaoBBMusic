/**
 * Native `lim-motion` driven floating action banner (`ActionBanner`),
 * replacing legacy Rust `Notice` / `self.offer` Skia rendering.
 *
 * - Zero per-frame JS re-entry (120 ms ease fade + `dy: 8 <-> 0 dp`).
 * - Both action and dismiss buttons enforce `>= 44 dp` hit targets (`HIT_TARGET_MIN`).
 */

import {
  LimNode,
  Show,
  batch,
  computed,
  createSlot,
  fixed,
  shallowArrayEqual,
  signal,
  untrack,
  watch,
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import { HitMode, SlotKind, skia, taffy, type Vec4, type VisualSpec } from '@lim/ui-core';
import type { InteractionRegistry } from '@lim/signals-widgets';
import { Button, IconActionButton, Row, Text } from '../components';
import type { ActionBannerProjection } from '../contracts/player';
import { createMatrixTweenController, createScalarTweenController } from '../native/motion';
import { emitUiIntent } from '../native/uiIntents';
import { screen } from '../theme/layout';
import { DURATION } from '../theme/motion';
import { RADIUS, color4f, resolvePalette } from '../theme/tokens';

export interface ActionBannerProps {
  readonly banner: Accessor<ActionBannerProjection | null>;
  readonly width: Accessor<number>;
  readonly bottom: Accessor<number>;
  readonly dark: Accessor<boolean>;
  readonly reduced: Accessor<boolean>;
  readonly interactions: InteractionRegistry;
}

type BannerPhase = 'closed' | 'opening' | 'open' | 'closing';

const TRAVEL_DP = 8;
const DURATION_SECS = DURATION.micro / 1000;
const CLOSED_MATRIX: Vec4 = [1, 1, 0, TRAVEL_DP];
const OPEN_MATRIX: Vec4 = [1, 1, 0, 0];

export function ActionBanner(
  scope: Scope,
  props: ActionBannerProps,
): {
  readonly node: LimChild;
  readonly active: () => boolean;
  readonly isClosing: () => boolean;
} {
  const t = taffy();
  const pad = t.LengthPercentage.length;
  const palette = computed(() => resolvePalette(props.dark()));

  const alphaSlot = createSlot(scope, SlotKind.Scalar, 0);
  const shiftSlot = createSlot(scope, SlotKind.Matrix, skia().Matrix.translate(0, TRAVEL_DP));

  const alphaTween = createScalarTweenController(scope, alphaSlot.handle, {
    initial: 0,
    curve: 'ease',
    durationSecs: DURATION_SECS,
  });
  const shiftTween = createMatrixTweenController(scope, shiftSlot.handle, {
    pivot: [0, 0],
    initial: CLOSED_MATRIX,
    curve: 'ease',
    durationSecs: DURATION_SECS,
  });

  const display = signal<ActionBannerProjection | null>(null);
  const closingSig = signal(false);
  let phase: BannerPhase = 'closed';

  const onOpenSettled = (): void => {
    if (scope.disposed || scope.closing) return;
    if (phase === 'opening') phase = 'open';
  };

  const onCloseSettled = (): void => {
    if (scope.disposed || scope.closing) return;
    if (phase !== 'closing') return;
    batch(() => {
      phase = 'closed';
      closingSig(false);
      display(null);
    });
  };

  watch(
    scope,
    () => [props.banner(), props.reduced()] as const,
    ([next, reduced]) => {
      if (next !== null && next.text.length > 0) {
        display(next);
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
            durationSecs: DURATION_SECS,
            curve: 'ease',
            ...(fromClosed ? { from: CLOSED_MATRIX } : {}),
            reducedMotion: false,
          });
          alphaTween.start(
            1,
            {
              durationSecs: DURATION_SECS,
              curve: 'ease',
              ...(fromClosed ? { from: 0 } : {}),
              reducedMotion: false,
            },
            onOpenSettled,
          );
        }
        return;
      }

      if (phase === 'closed') {
        if (untrack(display) !== null) display(null);
        return;
      }

      if (reduced) {
        batch(() => {
          phase = 'closed';
          closingSig(false);
          display(null);
        });
        alphaTween.snap(0);
        shiftTween.snap(CLOSED_MATRIX);
        return;
      }

      if (phase !== 'closing') {
        const curAlpha = alphaTween.current();
        if (curAlpha <= 1e-4) {
          batch(() => {
            phase = 'closed';
            closingSig(false);
            display(null);
          });
          alphaTween.snap(0);
          shiftTween.snap(CLOSED_MATRIX);
          return;
        }
        phase = 'closing';
        closingSig(true);
        shiftTween.start(CLOSED_MATRIX, {
          durationSecs: DURATION_SECS,
          curve: 'ease',
          reducedMotion: false,
        });
        alphaTween.start(
          0,
          {
            durationSecs: DURATION_SECS,
            curve: 'ease',
            reducedMotion: false,
          },
          onCloseSettled,
        );
      }
    },
    { immediate: true, equals: shallowArrayEqual },
  );

  const node = Show({
    when: display,
    children: (childScope, specAcc) =>
      LimNode(
        {
          style: () => ({
            ...screen,
            flexDirection: t.FlexDirection.Column,
            alignItems: t.AlignItems.Center,
            justifyContent: t.JustifyContent.End,
            padding: { bottom: pad(props.bottom() + 20), left: pad(16), right: pad(16) },
          }),
          visual: fixed({ hit: HitMode.PassThroughSelf, zIndex: 94 }),
        },
        LimNode(
          {
            style: () => ({
              flexDirection: t.FlexDirection.Row,
              alignItems: t.AlignItems.Center,
              maxSize: {
                width: t.Dimension.length(Math.min(540, Math.max(240, props.width() - 32))),
              },
              padding: {
                left: pad(16),
                right: pad(8),
                top: pad(6),
                bottom: pad(6),
              },
              gap: { width: pad(8), height: pad(0) },
            }),
            visual: (): VisualSpec => {
              const p = palette();
              return {
                hit: HitMode.SelfOnly,
                shape: { kind: 'SelfRRect', radius: RADIUS.card },
                transform: shiftSlot.handle,
                layer: { opacity: alphaSlot.handle },
                underlay: [
                  { op: 'shape', paint: { color: color4f(p.surface), antiAlias: true } },
                  {
                    op: 'shape',
                    paint: {
                      color: color4f(p.line),
                      style: 'stroke',
                      strokeWidth: 1,
                      antiAlias: true,
                    },
                  },
                ],
              };
            },
          },
          Row(
            childScope,
            { align: 'center', gap: 8 },
            Text(childScope, {
              text: () => specAcc().text,
              fontSize: fixed(14),
              fontWeight: fixed(500),
              lineHeight: fixed(20),
              maxLines: fixed(2),
              color: () => color4f(palette().ink),
            }),
            Button(childScope, {
              label: () => specAcc().actionLabel || '继续',
              variant: 'primary',
              palette,
              reduced: props.reduced,
              interactions: props.interactions,
              onClick: () => {
                emitUiIntent({ kind: 'actionBannerTrigger', ticket: untrack(specAcc).ticket });
              },
            }),
            IconActionButton(childScope, {
              icon: fixed('close'),
              iconSize: fixed(16),
              label: fixed('关闭提示'),
              palette,
              reduced: props.reduced,
              interactions: props.interactions,
              onClick: () => {
                emitUiIntent({ kind: 'actionBannerDismiss' });
              },
            }),
          ),
        ),
      ),
  });

  return {
    node,
    active: () =>
      phase === 'opening' || phase === 'closing' || alphaTween.isActive() || shiftTween.isActive(),
    isClosing: () => untrack(closingSig),
  };
}
