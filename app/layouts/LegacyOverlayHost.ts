/**
 * Lightweight TS motion container hosting remaining M6 legacy overlays
 * (`Modal::Drawer` and `EditorPlacement::{Comment, Inline}`) so Rust needs
 * zero popup slots or drawing animations (`src/app/popup.rs` deleted in M1).
 */

import {
  ClipScope,
  HitMode,
  SlotKind,
  skia,
  type Matrix3,
  type NodeHandle,
  type VisualSpec,
} from '@lim/ui-core';
import {
  LimNode,
  Show,
  computed,
  createSlot,
  fixed,
  signal,
  untrack,
  watch,
  type Accessor,
  type Scope,
} from '@lim/signals-runtime';
import { useInteractive, type InteractionRegistry } from '@lim/signals-widgets';
import { emitUiIntent } from '../native/uiIntents';
import { screen } from '../theme/layout';
import { DURATION, easeCurve } from '../theme/motion';
import { color4f, resolvePalette } from '../theme/tokens';
import type { LegacyOverlayPayload } from './Shell';

type MotionPhase = 'closed' | 'opening' | 'open' | 'closing';

function computeOverlayMatrix(
  spec: LegacyOverlayPayload,
  vw: number,
  vh: number,
  progress: number,
): Matrix3 {
  const k = 1 - Math.max(0, Math.min(1, progress));
  if (k <= 0) return skia().Matrix.identity();
  switch (spec.variant) {
    case 'bottom-sheet':
      return skia().Matrix.translate(0, spec.sheetHeight * k);
    case 'side-sheet':
      return skia().Matrix.translate(spec.sheetWidth * k, 0);
    case 'popover': {
      const scale = 1 - 0.02 * k;
      const ax = spec.anchorX ?? vw * 0.5;
      const ay = spec.anchorY ?? vh * 0.5;
      return [scale, 0, ax * (1 - scale), 0, scale, ay * (1 - scale) - 4 * k, 0, 0, 1];
    }
    case 'dialog': {
      const scale = 1 - 0.02 * k;
      const cx = vw * 0.5;
      const cy = vh * 0.5;
      return [scale, 0, cx * (1 - scale), 0, scale, cy * (1 - scale) + 8 * k, 0, 0, 1];
    }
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
    readonly nowMs: () => number;
  },
) {
  const matrixSlot = createSlot(scope, SlotKind.Matrix, skia().Matrix.identity());
  const opacitySlot = createSlot(scope, SlotKind.Scalar, 0);
  const palette = computed(() => resolvePalette(props.dark()));

  let phase: MotionPhase = 'closed';
  let currentProgress = 0;
  let originProgress = 0;
  let startedAt: number | null = null;
  let mountedNode: NodeHandle | undefined;

  const frozen = signal<LegacyOverlayPayload | null>(null);
  const closingSig = signal(false);

  const applySlots = (progress: number, spec: LegacyOverlayPayload | null): void => {
    const p = Math.max(0, Math.min(1, progress));
    currentProgress = p;
    if (!matrixSlot.disposed) {
      matrixSlot.set(
        spec
          ? computeOverlayMatrix(spec, untrack(props.width), untrack(props.height), p)
          : skia().Matrix.identity(),
      );
    }
    if (!opacitySlot.disposed) {
      opacitySlot.set(p);
    }
  };

  watch(
    scope,
    () => [props.state(), props.reduced()] as const,
    ([next, reduced]) => {
      if (next !== null) {
        const prev = untrack(frozen);
        frozen(next);
        if (reduced || next.keepSheet) {
          phase = 'open';
          originProgress = 1;
          startedAt = null;
          closingSig(false);
          applySlots(1, next);
          return;
        }
        if (phase === 'closed' || (prev !== null && prev.key !== next.key)) {
          phase = 'opening';
          originProgress = 0;
          startedAt = props.nowMs();
          closingSig(false);
          applySlots(0, next);
        } else if (phase === 'closing') {
          phase = 'opening';
          originProgress = currentProgress;
          startedAt = props.nowMs();
          closingSig(false);
          applySlots(currentProgress, next);
        } else if (phase === 'open') {
          applySlots(1, next);
        }
        return;
      }

      if (phase === 'closed') return;
      if (reduced || currentProgress <= 0) {
        phase = 'closed';
        originProgress = 0;
        startedAt = null;
        closingSig(false);
        frozen(null);
        applySlots(0, null);
        return;
      }
      if (phase !== 'closing') {
        phase = 'closing';
        originProgress = currentProgress;
        startedAt = props.nowMs();
        closingSig(true);
        applySlots(currentProgress, untrack(frozen));
      }
    },
  );

  function sample(nowMs: number): boolean {
    if (phase !== 'opening' && phase !== 'closing') return false;
    const spec = untrack(frozen);
    if (untrack(props.reduced) || spec === null) {
      const target = phase === 'opening' && spec !== null ? 1 : 0;
      phase = target === 1 ? 'open' : 'closed';
      startedAt = null;
      closingSig(false);
      if (target === 0) frozen(null);
      applySlots(target, target === 1 ? spec : null);
      return false;
    }
    if (startedAt === null) {
      startedAt = nowMs;
      return true;
    }
    const elapsed = Math.max(0, nowMs - startedAt);
    const done = elapsed >= DURATION.standard;
    const eased = done ? 1 : easeCurve(elapsed / DURATION.standard);
    if (phase === 'opening') {
      applySlots(done ? 1 : originProgress + (1 - originProgress) * eased, spec);
      if (done) {
        phase = 'open';
        startedAt = null;
        return false;
      }
      return true;
    }
    applySlots(done ? 0 : originProgress * (1 - eased), spec);
    if (done) {
      phase = 'closed';
      originProgress = 0;
      startedAt = null;
      closingSig(false);
      frozen(null);
      return false;
    }
    return true;
  }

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
    sample,
    active: () => phase === 'opening' || phase === 'closing',
    isClosing: () => closingSig(),
    nodeHandle: () => mountedNode,
  };
}
