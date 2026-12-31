/**
 * Rounded placeholder block primitive (`Skeleton`).
 *
 * Strictly ignores pointer hit-testing (`HitMode.IgnoreSubtree`) and takes the zero-effect
 * static fast path when all props are static.
 */

import { HitMode, NodeShapeKind, taffy } from '@lim/ui-core';
import type { Color4f, NodeShape, TaffyStyle, TaffyStyleFull, VisualSpec } from '@lim/ui-core';
import { LimNode, computed, fixed, readProp, readPropOr } from '@lim/signals-runtime';
import type { LimChild, Prop, Scope } from '@lim/signals-runtime';
import { autoBounds, makeVisual, rrectShape, shapeOp } from '@lim/signals-widgets';
import { isReactiveAccessor, mergeTaffyStyle, toTaffyDim } from './Flex';

export interface SkeletonProps {
  readonly width: Prop<number | '100%'>;
  readonly height: Prop<number>;
  readonly radius?: Prop<number | undefined> | undefined;
  readonly color: Prop<Color4f>;
  readonly style?: Prop<TaffyStyle | undefined> | undefined;
}

const DEFAULT_RADIUS = 6;

export function Skeleton(_scope: Scope, props: SkeletonProps): LimChild {
  const buildStyle = (): TaffyStyleFull => {
    const t = taffy();
    const st = t.Style.default();
    mergeTaffyStyle(st, readProp(props.style));
    const w = readProp(props.width);
    const h = Math.max(0, readProp(props.height));
    st.flexShrink = 0;
    st.size.width = toTaffyDim(w);
    st.size.height = t.Dimension.length(h);
    return st;
  };

  const buildVisual = (): VisualSpec => {
    const w = readProp(props.width);
    const h = Math.max(0, readProp(props.height));
    const rawR = Math.max(0, readPropOr(props.radius, DEFAULT_RADIUS));
    const color = readProp(props.color);
    let shape: NodeShape = { kind: NodeShapeKind.SelfBox };
    if (typeof w === 'number' && rawR > 0) {
      const clampedW = Math.max(0, w);
      const r = Math.min(rawR, clampedW * 0.5, h * 0.5);
      if (r > 0) {
        shape = rrectShape(clampedW, h, r);
      }
    }
    return makeVisual({
      shape,
      hit: HitMode.IgnoreSubtree,
      content: [shapeOp({ color }, { bounds: autoBounds() })],
    });
  };

  const reactiveStyle =
    isReactiveAccessor(props.width) ||
    isReactiveAccessor(props.height) ||
    isReactiveAccessor(props.style);

  const reactiveVisual =
    isReactiveAccessor(props.width) ||
    isReactiveAccessor(props.height) ||
    isReactiveAccessor(props.radius) ||
    isReactiveAccessor(props.color);

  return LimNode({
    style: reactiveStyle ? computed(buildStyle) : fixed(buildStyle()),
    visual: reactiveVisual ? computed(buildVisual) : fixed(buildVisual()),
  });
}
