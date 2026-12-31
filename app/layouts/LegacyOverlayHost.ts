/**
 * Lightweight TS motion container hosting remaining M6 legacy overlays
 * (`Modal::Drawer` and `EditorPlacement::{Comment, Inline}`) driven purely by native
 * `lim-motion` tweens + versioned `onSettled` callbacks (zero per-frame JS re-entry).
 */

import {
  ClipScope,
  HitMode,
  SlotKind,
  skia,
  type NodeHandle,
  type Vec2,
  type Vec4,
  type VisualSpec,
} from '@lim/ui-core';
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
  type Scope,
} from '@lim/signals-runtime';
import { useInteractive, type InteractionRegistry } from '@lim/signals-widgets';
import { createMatrixTweenController, createScalarTweenController } from '../native/motion';
import { emitUiIntent } from '../native/uiIntents';
import { screen } from '../theme/layout';
import { DURATION } from '../theme/motion';
import { color4f, resolvePalette } from '../theme/tokens';
import type { LegacyOverlayPayload } from './Shell';

type MotionPhase = 'closed' | 'opening' | 'open' | 'closing';

const STANDARD_DURATION_SECS = DURATION.standard / 1000;
const OPEN_MATRIX: Vec4 = [1, 1, 0, 0];
const IMMEDIATE_CLOSE_MIN_ALPHA = 0.01;

function closedMatrixAndPivot(
  spec: LegacyOverlayPayload,
  vw: number,
  vh: number,
): { readonly closed: Vec4; readonly pivot: Vec2 } {
  switch (spec.variant) {
    case 'bottom-sheet':
      return { closed: [1, 1, 0, spec.sheetHeight], pivot: [0, 0] };
    case 'side-sheet':
      return { closed: [1, 1, spec.sheetWidth, 0], pivot: [0, 0] };
    case 'popover':
      return {
        closed: [0.98, 0.98, 0, -4],
        pivot: [spec.anchorX ?? vw * 0.5, spec.anchorY ?? vh * 0.5],
      };
    case 'dialog':
      return {
        closed: [0.98, 0.98, 0, 8],
        pivot: [vw * 0.5, vh * 0.5],
      };
  }
}

export function LegacyOverlayHost(
  scope: Scope,
  props: {
    readonly state: Accessor<LegacyOverlayPayload | null>;
    readonly width: Accessor<number>;
    readonly height: Accessor<number>;
    readonly dark: Accessor<boolean>;
    readonly reduced: Accessor<boolean>;
    readonly interactions: InteractionRegistry;
    readonly nowMs?: (() => number) | undefined;
  },
) {
  const matrixSlot = createSlot(scope, SlotKind.Matrix, skia().Matrix.identity());
  const opacitySlot = createSlot(scope, SlotKind.Scalar, 0);
  const matrixTween = createMatrixTweenController(scope, matrixSlot.handle, {
    pivot: [0, 0],
    initial: OPEN_MATRIX,
    curve: 'ease',
    durationSecs: STANDARD_DURATION_SECS,
  });
  const opacityTween = createScalarTweenController(scope, opacitySlot.handle, {
    initial: 0,
    curve: 'ease',
    durationSecs: STANDARD_DURATION_SECS,
  });
  const palette = computed(() => resolvePalette(props.dark()));

  let phase: MotionPhase = 'closed';
  let mountedNode: NodeHandle | undefined;

  const frozen = signal<LegacyOverlayPayload | null>(null);
  const closingSig = signal(false);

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
      frozen(null);
    });
  };

  watch(
    scope,
    () => [props.state(), props.reduced()] as const,
    ([next, reduced]) => {
      if (next !== null) {
        const prev = untrack(frozen);
        frozen(next);
        const { closed, pivot } = closedMatrixAndPivot(
          next,
          untrack(props.width),
          untrack(props.height),
        );

        if (reduced || next.keepSheet) {
          phase = 'open';
          closingSig(false);
          matrixTween.snap(OPEN_MATRIX, pivot);
          opacityTween.snap(1);
          return;
        }
        if (phase === 'closed' || (prev !== null && prev.key !== next.key)) {
          phase = 'opening';
          closingSig(false);
          matrixTween.start(OPEN_MATRIX, {
            durationSecs: STANDARD_DURATION_SECS,
            curve: 'ease',
            pivot,
            from: closed,
            reducedMotion: false,
          });
          opacityTween.start(
            1,
            {
              durationSecs: STANDARD_DURATION_SECS,
              curve: 'ease',
              from: 0,
              reducedMotion: false,
            },
            handleOpenSettled,
          );
        } else if (phase === 'closing') {
          phase = 'opening';
          closingSig(false);
          matrixTween.start(OPEN_MATRIX, {
            durationSecs: STANDARD_DURATION_SECS,
            curve: 'ease',
            pivot,
            reducedMotion: false,
          });
          opacityTween.start(
            1,
            {
              durationSecs: STANDARD_DURATION_SECS,
              curve: 'ease',
              reducedMotion: false,
            },
            handleOpenSettled,
          );
        } else {
          matrixTween.setPivot(pivot);
        }
        return;
      }

      if (phase === 'closed') return;
      const spec = untrack(frozen);
      if (reduced || spec === null) {
        phase = 'closed';
        closingSig(false);
        frozen(null);
        matrixTween.snap(OPEN_MATRIX, [0, 0]);
        opacityTween.snap(0);
        return;
      }
      if (phase !== 'closing') {
        phase = 'closing';
        closingSig(true);
        const { closed, pivot } = closedMatrixAndPivot(
          spec,
          untrack(props.width),
          untrack(props.height),
        );
        const curOpacity = opacityTween.current();
        const fromOpacity = curOpacity <= 1e-4 ? IMMEDIATE_CLOSE_MIN_ALPHA : undefined;
        matrixTween.start(closed, {
          durationSecs: STANDARD_DURATION_SECS,
          curve: 'ease',
          pivot,
          reducedMotion: false,
        });
        opacityTween.start(
          0,
          {
            durationSecs: STANDARD_DURATION_SECS,
            curve: 'ease',
            ...(fromOpacity !== undefined ? { from: fromOpacity } : {}),
            reducedMotion: false,
          },
          handleCloseSettled,
        );
      }
    },
    { immediate: true, equals: shallowArrayEqual },
  );

  const node = Show({
    when: () => frozen() !== null,
    children: (childScope) => {
      const scrimInteractive = useInteractive(childScope, props.interactions, {
        onClick: () => {
          if (untrack(closingSig)) return;
          emitUiIntent({ kind: 'run', command: 'ui.dismiss' });
        },
        trackPress: false,
        trackHover: false,
      });

      const clipVisual = (): VisualSpec => {
        const spec = frozen();
        const closing = closingSig();
        if (spec !== null && spec.variant === 'side-sheet') {
          return {
            clip: ClipScope.Children,
            shape: {
              kind: 'Rect',
              rect: {
                x: spec.sheetX,
                y: spec.sheetY,
                width: spec.sheetWidth,
                height: spec.sheetHeight,
              },
            },
            hit: closing ? HitMode.IgnoreSubtree : HitMode.PassThroughSelf,
          };
        }
        return { hit: closing ? HitMode.IgnoreSubtree : HitMode.PassThroughSelf };
      };

      const contentVisual = (): VisualSpec => {
        const spec = frozen();
        const closing = closingSig();
        const fade = spec !== null && (spec.variant === 'dialog' || spec.variant === 'popover');
        return {
          hit: closing ? HitMode.IgnoreSubtree : HitMode.PassThroughSelf,
          transform: matrixSlot.handle,
          ...(fade ? { layer: { opacity: opacitySlot.handle } } : {}),
        };
      };

      return LimNode(
        {
          style: fixed(screen),
          visual: fixed({ hit: HitMode.PassThroughSelf }),
        },
        Show({
          when: () => {
            const spec = frozen();
            return spec !== null && !spec.embedded;
          },
          children: () =>
            LimNode({
              style: fixed(screen),
              visual: () => {
                const spec = frozen();
                const closing = closingSig();
                if (spec === null || !spec.showScrim) {
                  return { hit: closing ? HitMode.IgnoreSubtree : HitMode.SelfOnly };
                }
                return {
                  hit: closing ? HitMode.IgnoreSubtree : HitMode.SelfOnly,
                  layer: { opacity: opacitySlot.handle },
                  content: [{ op: 'shape', paint: { color: color4f(palette().scrim) } }],
                };
              },
              attach: scrimInteractive.attach,
            }),
        }),
        LimNode(
          {
            style: fixed(screen),
            visual: clipVisual,
          },
          LimNode({
            style: fixed(screen),
            visual: contentVisual,
            attach: (handle) => {
              mountedNode = handle;
              return () => {
                if (mountedNode === handle) mountedNode = undefined;
              };
            },
          }),
        ),
      );
    },
  });

  return {
    node,
    active: () =>
      phase === 'opening' ||
      phase === 'closing' ||
      opacityTween.isActive() ||
      matrixTween.isActive(),
    isClosing: () => closingSig(),
    nodeHandle: () => mountedNode,
  };
}
