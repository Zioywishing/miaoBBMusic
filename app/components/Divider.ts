/**
 * Pure hairline divider primitive (`Divider`).
 *
 * Supports both in-flow horizontal dividers (`position: 'flow'`) and absolute top
 * hairline separators inside relative rows (`position: 'absoluteTop'`), taking the
 * zero-effect static fast path when all props are static.
 *
 * Strictly zero store/feature/layout/page/router imports.
 */

import { HitMode, taffy } from '@lim/ui-core';
import type { Color4f, TaffyStyle, TaffyStyleFull, VisualSpec } from '@lim/ui-core';
import { LimNode, computed, fixed, readProp, readPropOr } from '@lim/signals-runtime';
import type { LimChild, Prop, Scope } from '@lim/signals-runtime';
import { color4f, type ThemePalette } from '../theme/tokens';
import { sanitizeNonNegative } from '../utils/collections';
import { isReactiveAccessor, mergeTaffyStyle } from './Flex';

export type DividerPosition = 'flow' | 'absoluteTop';

export interface DividerProps {
  readonly palette: Prop<ThemePalette>;
  readonly inset?: Prop<number | undefined> | undefined;
  readonly verticalMargin?: Prop<number | undefined> | undefined;
  readonly position?: DividerPosition | undefined;
  readonly thickness?: number | undefined;
  readonly color?: Prop<Color4f | undefined> | undefined;
  readonly style?: Prop<TaffyStyle | undefined> | undefined;
}

const DEFAULT_THICKNESS = 1;

export function Divider(_scope: Scope, props: DividerProps): LimChild {
  const position: DividerPosition = props.position ?? 'flow';
  const thickness = sanitizeNonNegative(props.thickness, DEFAULT_THICKNESS);

  const buildStyle = (): TaffyStyleFull => {
    const t = taffy();
    const st = t.Style.default();
    const extra = readProp(props.style);
    mergeTaffyStyle(st, extra);

    const inset = sanitizeNonNegative(readPropOr(props.inset, 0));
    const vMargin = sanitizeNonNegative(readPropOr(props.verticalMargin, 0));

    if (extra?.size?.height === undefined) {
      st.size.height = t.Dimension.length(thickness);
    }

    if (position === 'absoluteTop') {
      st.position = t.Position.Absolute;
      if (extra?.inset?.left === undefined) {
        st.inset.left = t.LengthPercentageAuto.length(inset);
      }
      if (extra?.inset?.right === undefined) {
        st.inset.right = t.LengthPercentageAuto.length(inset);
      }
      if (extra?.inset?.top === undefined) {
        st.inset.top = t.LengthPercentageAuto.length(0);
      }
      if (vMargin > 0) {
        if (extra?.margin?.top === undefined) {
          st.margin.top = t.LengthPercentageAuto.length(vMargin);
        }
        if (extra?.margin?.bottom === undefined) {
          st.margin.bottom = t.LengthPercentageAuto.length(vMargin);
        }
      }
      return st;
    }

    if (extra?.flexShrink === undefined) {
      st.flexShrink = 0;
    }
    if (inset > 0) {
      if (extra?.alignSelf === undefined) {
        st.alignSelf = t.AlignItems.Stretch;
      }
      if (extra?.margin?.left === undefined) {
        st.margin.left = t.LengthPercentageAuto.length(inset);
      }
      if (extra?.margin?.right === undefined) {
        st.margin.right = t.LengthPercentageAuto.length(inset);
      }
    } else if (extra?.size?.width === undefined) {
      st.size.width = t.Dimension.percent(1);
    }

    if (vMargin > 0) {
      if (extra?.margin?.top === undefined) {
        st.margin.top = t.LengthPercentageAuto.length(vMargin);
      }
      if (extra?.margin?.bottom === undefined) {
        st.margin.bottom = t.LengthPercentageAuto.length(vMargin);
      }
    }
    return st;
  };

  const buildVisual = (): VisualSpec => {
    const explicitColor = readProp(props.color);
    const fillColor = explicitColor ?? color4f(readProp(props.palette).line);
    return {
      hit: HitMode.IgnoreSubtree,
      content: [
        {
          op: 'shape',
          paint: { color: fillColor },
        },
      ],
    };
  };

  const reactiveStyle =
    isReactiveAccessor(props.inset) ||
    isReactiveAccessor(props.verticalMargin) ||
    isReactiveAccessor(props.style);

  const reactiveVisual = isReactiveAccessor(props.color) || isReactiveAccessor(props.palette);

  return LimNode({
    style: reactiveStyle ? computed(buildStyle) : fixed(buildStyle()),
    visual: reactiveVisual ? computed(buildVisual) : fixed(buildVisual()),
  });
}
