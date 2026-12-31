/**
 * Pure linear progress bar primitive (`ProgressBar`).
 *
 * Renders track and fill using LIM native `NodeShape::SelfRRect` and Taffy percentage
 * width sizing (zero `observeNodeLayout`, works seamlessly at `'100%'` or fixed widths).
 *
 * Strictly zero store/feature/layout/page/router imports.
 */

import { ClipScope, HitMode, taffy } from '@lim/ui-core';
import type { Color4f, NodeShape, TaffyStyle, TaffyStyleFull, VisualSpec } from '@lim/ui-core';
import {
  LimNode,
  computed,
  readProp,
  readPropOr,
  type LimChild,
  type Prop,
  type Scope,
} from '@lim/signals-runtime';
import { color4f, type ThemePalette } from '../theme/tokens';
import { clamp01, sanitizeNonNegative } from '../utils/collections';
import { mergeTaffyStyle, toTaffyDim, type DimensionInput } from './Flex';

export type ProgressBarTone = 'accent' | 'warning' | 'overlay';

export interface ProgressBarProps {
  readonly progress: Prop<number>;
  readonly height?: Prop<number | undefined> | undefined;
  readonly radius?: Prop<number | undefined> | undefined;
  readonly tone?: Prop<ProgressBarTone | undefined> | undefined;
  readonly trackColor?: Prop<Color4f | undefined> | undefined;
  readonly fillColor?: Prop<Color4f | undefined> | undefined;
  readonly palette: Prop<ThemePalette>;
  readonly width?: Prop<DimensionInput | undefined> | undefined;
  readonly style?: Prop<TaffyStyle | undefined> | undefined;
}

const DEFAULT_HEIGHT = 4;
const OVERLAY_TRACK_COLOR = color4f('#0e0f1294');

export function ProgressBar(_scope: Scope, props: ProgressBarProps): LimChild {
  const t = taffy();

  const resolvedProgress = computed<number>(() => clamp01(readProp(props.progress)));
  const resolvedHeight = computed<number>(() =>
    Math.max(1, sanitizeNonNegative(readPropOr(props.height, DEFAULT_HEIGHT), DEFAULT_HEIGHT)),
  );
  const resolvedRadius = computed<number>(() => {
    const explicit = readProp(props.radius);
    if (explicit !== undefined && Number.isFinite(explicit) && explicit >= 0) {
      return explicit;
    }
    return resolvedHeight() * 0.5;
  });
  const resolvedTone = computed<ProgressBarTone>(() => readPropOr(props.tone, 'accent'));

  const resolvedTrackColor = computed<Color4f>(() => {
    const explicit = readProp(props.trackColor);
    if (explicit !== undefined) return explicit;
    if (resolvedTone() === 'overlay') return OVERLAY_TRACK_COLOR;
    return color4f(readProp(props.palette).soft);
  });

  const resolvedFillColor = computed<Color4f>(() => {
    const explicit = readProp(props.fillColor);
    if (explicit !== undefined) return explicit;
    const p = readProp(props.palette);
    return resolvedTone() === 'warning' ? color4f(p.danger) : color4f(p.accent);
  });

  const trackStyle = (): TaffyStyleFull => {
    const st = t.Style.default();
    const extra = readProp(props.style);
    mergeTaffyStyle(st, extra);

    st.display = t.Display.Flex;
    st.flexDirection = t.FlexDirection.Row;
    st.alignItems = t.AlignItems.Stretch;
    if (extra?.flexShrink === undefined) {
      st.flexShrink = 0;
    }
    if (extra?.size?.width === undefined) {
      st.size.width = toTaffyDim(readPropOr(props.width, '100%'));
    }
    if (extra?.size?.height === undefined) {
      st.size.height = t.Dimension.length(resolvedHeight());
    }
    return st;
  };

  const trackVisual = (): VisualSpec => {
    const radius = resolvedRadius();
    const shape: NodeShape = radius > 0 ? { kind: 'SelfRRect', radius } : { kind: 'SelfBox' };
    return {
      shape,
      clip: ClipScope.Children,
      hit: HitMode.IgnoreSubtree,
      underlay: [
        {
          op: 'shape',
          paint: { color: resolvedTrackColor(), antiAlias: true },
        },
      ],
    };
  };

  const fillStyle = computed<TaffyStyle>(() => ({
    flexShrink: 0,
    size: {
      width: t.Dimension.percent(resolvedProgress()),
      height: t.Dimension.percent(1),
    },
  }));

  const fillVisual = (): VisualSpec => {
    const ratio = resolvedProgress();
    const radius = resolvedRadius();
    const shape: NodeShape = radius > 0 ? { kind: 'SelfRRect', radius } : { kind: 'SelfBox' };
    return {
      shape,
      hit: HitMode.IgnoreSubtree,
      content:
        ratio > 0
          ? [
              {
                op: 'shape',
                paint: { color: resolvedFillColor(), antiAlias: true },
              },
            ]
          : [],
    };
  };

  return LimNode(
    {
      style: trackStyle,
      visual: trackVisual,
    },
    LimNode({
      style: fillStyle,
      visual: fillVisual,
    }),
  );
}
