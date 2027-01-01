/**
 * Pure rounded dark/status cover overlay badge (`CoverOverlayBadge`).
 *
 * Uses LIM native `NodeShape::SelfRRect` exclusively (zero `observeNodeLayout`),
 * ignores pointer hit-testing (`HitMode.IgnoreSubtree`), and supports optional
 * status indicator dot, leading Lucide icon, custom shade, and absolute corner
 * positioning inside relative cover boxes.
 *
 * Strictly zero store/feature/layout/page/router imports.
 */

import { HitMode, taffy } from '@lim/ui-core';
import type { Color4f, NodeShape, TaffyStyle, TaffyStyleFull, VisualSpec } from '@lim/ui-core';
import {
  LimNode,
  Show,
  computed,
  fixed,
  readProp,
  readPropOr,
  type LimChild,
  type Prop,
  type Scope,
} from '@lim/signals-runtime';
import { color4f, type ThemePalette } from '../theme/tokens';
import { sanitizeNonNegative } from '../utils/collections';
import { mergeTaffyStyle } from './Flex';
import { Icon } from './Icon';
import type { IconName } from './icons/lucide';
import { Text } from './Text';

export type CoverOverlayBadgeTone = 'dark' | 'danger' | 'accent';

export interface CoverOverlayPosition {
  readonly top?: number | undefined;
  readonly right?: number | undefined;
  readonly bottom?: number | undefined;
  readonly left?: number | undefined;
}

export interface CoverOverlayBadgeProps {
  readonly text: Prop<string>;
  readonly tone?: Prop<CoverOverlayBadgeTone | undefined> | undefined;
  readonly shade?: Prop<Color4f | undefined> | undefined;
  readonly icon?: Prop<IconName | null | undefined> | undefined;
  readonly iconSize?: Prop<number | undefined> | undefined;
  readonly dotColor?: Prop<string | null | undefined> | undefined;
  readonly fontSize?: Prop<number | undefined> | undefined;
  readonly fontWeight?: Prop<number | undefined> | undefined;
  readonly radius?: Prop<number | undefined> | undefined;
  readonly paddingLeft?: Prop<number | undefined> | undefined;
  readonly paddingX?: Prop<number | undefined> | undefined;
  readonly paddingY?: Prop<number | undefined> | undefined;
  readonly position?: CoverOverlayPosition | undefined;
  readonly palette?: Prop<ThemePalette | undefined> | undefined;
  readonly style?: Prop<TaffyStyle | undefined> | undefined;
}

const DEFAULT_FONT_SIZE = 11;
const DEFAULT_FONT_WEIGHT = 550;
const DEFAULT_RADIUS = 6;
const DEFAULT_PADDING_X = 6;
const DEFAULT_PADDING_Y = 2;
const DEFAULT_ICON_SIZE = 12;
const LINE_HEIGHT_RATIO = 1.35;
const DOT_SIZE = 6;

export const COVER_BADGE_DARK_BG = color4f('#0e0f12b8');
const DANGER_BG = color4f('#dc3545e6');
const ACCENT_BG = color4f('#181a1fe6');
const WHITE_FG = color4f('#ffffff');

export function CoverOverlayBadge(scope: Scope, props: CoverOverlayBadgeProps): LimChild {
  const t = taffy();

  const resolvedTone = computed<CoverOverlayBadgeTone>(() => readPropOr(props.tone, 'dark'));
  const resolvedFontSize = computed<number>(() =>
    Math.max(
      1,
      sanitizeNonNegative(readPropOr(props.fontSize, DEFAULT_FONT_SIZE), DEFAULT_FONT_SIZE),
    ),
  );
  const resolvedFontWeight = computed<number>(() =>
    Math.max(
      100,
      sanitizeNonNegative(readPropOr(props.fontWeight, DEFAULT_FONT_WEIGHT), DEFAULT_FONT_WEIGHT),
    ),
  );
  const resolvedRadius = computed<number>(() =>
    sanitizeNonNegative(readPropOr(props.radius, DEFAULT_RADIUS), DEFAULT_RADIUS),
  );
  const resolvedPaddingX = computed<number>(() =>
    sanitizeNonNegative(readPropOr(props.paddingX, DEFAULT_PADDING_X), DEFAULT_PADDING_X),
  );
  const resolvedPaddingLeft = computed<number>(() => {
    const explicit = readProp(props.paddingLeft);
    if (explicit !== undefined && Number.isFinite(explicit) && explicit >= 0) {
      return explicit;
    }
    return resolvedPaddingX();
  });
  const resolvedPaddingY = computed<number>(() =>
    sanitizeNonNegative(readPropOr(props.paddingY, DEFAULT_PADDING_Y), DEFAULT_PADDING_Y),
  );
  const resolvedIcon = computed<IconName | null>(() => readProp(props.icon) ?? null);
  const resolvedIconSize = computed<number>(() =>
    Math.max(
      1,
      sanitizeNonNegative(readPropOr(props.iconSize, DEFAULT_ICON_SIZE), DEFAULT_ICON_SIZE),
    ),
  );

  const resolvedColors = computed<{ readonly bg: Color4f; readonly fg: Color4f }>(() => {
    const customShade = readProp(props.shade);
    const tone = resolvedTone();
    const p = readProp(props.palette);
    if (customShade !== undefined && tone === 'dark') {
      return { bg: customShade, fg: WHITE_FG };
    }
    switch (tone) {
      case 'danger':
        return { bg: p !== undefined ? color4f(p.danger) : DANGER_BG, fg: WHITE_FG };
      case 'accent':
        return p !== undefined
          ? { bg: color4f(p.cta), fg: color4f(p.onCta) }
          : { bg: ACCENT_BG, fg: WHITE_FG };
      case 'dark':
      default:
        return { bg: COVER_BADGE_DARK_BG, fg: WHITE_FG };
    }
  });

  const fgColor = computed<Color4f>(() => resolvedColors().fg);

  const resolvedDotHex = computed<string | null>(() => {
    const raw = readProp(props.dotColor);
    if (raw === null || raw === undefined) return null;
    const trimmed = raw.trim();
    return trimmed.length > 0 ? trimmed : null;
  });

  const badgeStyle = (): TaffyStyleFull => {
    const st = t.Style.default();
    const extra = readProp(props.style);
    mergeTaffyStyle(st, extra);

    st.display = t.Display.Flex;
    st.flexDirection = t.FlexDirection.Row;
    st.alignItems = t.AlignItems.Center;
    st.justifyContent = t.JustifyContent.Center;
    st.flexShrink = 0;
    st.gap.width = t.LengthPercentage.length(resolvedIcon() !== null ? 3 : 4);

    const pl = resolvedPaddingLeft();
    const pr = resolvedPaddingX();
    const py = resolvedPaddingY();
    if (extra?.padding?.left === undefined) st.padding.left = t.LengthPercentage.length(pl);
    if (extra?.padding?.right === undefined) st.padding.right = t.LengthPercentage.length(pr);
    if (extra?.padding?.top === undefined) st.padding.top = t.LengthPercentage.length(py);
    if (extra?.padding?.bottom === undefined) st.padding.bottom = t.LengthPercentage.length(py);

    if (props.position !== undefined) {
      st.position = t.Position.Absolute;
      if (props.position.top !== undefined) {
        st.inset.top = t.LengthPercentageAuto.length(props.position.top);
      }
      if (props.position.right !== undefined) {
        st.inset.right = t.LengthPercentageAuto.length(props.position.right);
      }
      if (props.position.bottom !== undefined) {
        st.inset.bottom = t.LengthPercentageAuto.length(props.position.bottom);
      }
      if (props.position.left !== undefined) {
        st.inset.left = t.LengthPercentageAuto.length(props.position.left);
      }
    }

    return st;
  };

  const badgeVisual = (): VisualSpec => {
    const radius = resolvedRadius();
    const shape: NodeShape = radius > 0 ? { kind: 'SelfRRect', radius } : { kind: 'SelfBox' };
    return {
      shape,
      hit: HitMode.IgnoreSubtree,
      underlay: [
        {
          op: 'shape',
          paint: { color: resolvedColors().bg, antiAlias: true },
        },
      ],
    };
  };

  return LimNode(
    {
      style: badgeStyle,
      visual: badgeVisual,
    },
    Show({
      when: resolvedDotHex,
      children: (_dotScope, hexAcc) =>
        LimNode({
          style: fixed<TaffyStyle>({
            flexShrink: 0,
            size: {
              width: t.Dimension.length(DOT_SIZE),
              height: t.Dimension.length(DOT_SIZE),
            },
          }),
          visual: (): VisualSpec => ({
            shape: { kind: 'SelfRRect', radius: DOT_SIZE * 0.5 },
            hit: HitMode.IgnoreSubtree,
            content: [
              {
                op: 'shape',
                paint: { color: color4f(hexAcc()), antiAlias: true },
              },
            ],
          }),
        }),
    }),
    Show({
      when: resolvedIcon,
      children: (iconScope, iconAcc) =>
        Icon(iconScope, {
          name: iconAcc,
          size: resolvedIconSize,
          color: fgColor,
        }),
    }),
    Text(scope, {
      text: props.text,
      fontSize: resolvedFontSize,
      fontWeight: resolvedFontWeight,
      lineHeight: () => resolvedFontSize() * LINE_HEIGHT_RATIO,
      color: fgColor,
      maxLines: fixed(1),
    }),
  );
}
