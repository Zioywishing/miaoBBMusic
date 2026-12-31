/**
 * Native text leaf primitive wrapping `@lim/signals-widgets`'s `LimText`.
 *
 * Aligns typography defaults with MiaoBili's Rust renderer (`src/ui.rs`):
 * `fontSize: 14`, `fontWeight: 400`, `lineHeight: size * 1.45`.
 *
 * Delegates overflow ellipsis directly to Skia's native `ParagraphStyle::set_ellipsis` via
 * `LimText`'s `ellipsis` prop and supports optional Skia clipping (`clip`) while keeping all
 * `TextProps` 100% compatible.
 */

import { ClipScope, HitMode, taffy } from '@lim/ui-core';
import type { Color4f, TaffyStyle, TaffyStyleFull, VisualSpec } from '@lim/ui-core';
import { LimNode, computed, fixed } from '@lim/signals-runtime';
import type { LimChild, Prop, Scope } from '@lim/signals-runtime';
import { LimText, TextAlign } from '@lim/signals-widgets';
import type { LimTextA11yRole, LimTextHandle } from '@lim/signals-widgets';
import { ensureTextFonts } from '../native/fonts';
import { TYPOGRAPHY } from '../theme/tokens';
import {
  isReactiveAccessor,
  mergeTaffyStyle,
  resolveMaybeProp,
  toOptionalSignalProp,
  toSignalProp,
} from './Flex';
import type { MaybeProp } from './Flex';

export type TextAlignInput = 'left' | 'center' | 'right' | TextAlign;

export interface TextProps {
  readonly text: MaybeProp<string>;
  readonly color: MaybeProp<Color4f>;
  readonly fontSize?: MaybeProp<number | undefined> | undefined;
  readonly fontWeight?: MaybeProp<number | undefined> | undefined;
  readonly lineHeight?: MaybeProp<number | undefined> | undefined;
  readonly fontFamily?: MaybeProp<string | undefined> | undefined;
  readonly letterSpacing?: MaybeProp<number | undefined> | undefined;
  readonly maxLines?: MaybeProp<number | undefined> | undefined;
  readonly maxWidth?: MaybeProp<number | undefined> | undefined;
  readonly align?: MaybeProp<TextAlignInput | undefined> | undefined;
  readonly ellipsis?: MaybeProp<boolean | string | undefined> | undefined;
  readonly clip?: MaybeProp<boolean | undefined> | undefined;
  readonly style?: MaybeProp<TaffyStyle | undefined> | undefined;
  readonly a11yRole?: MaybeProp<LimTextA11yRole | undefined> | undefined;
  readonly a11yLevel?: MaybeProp<number | undefined> | undefined;
  readonly a11yHidden?: MaybeProp<boolean | undefined> | undefined;
  readonly onParagraphReady?: ((ref: LimTextHandle) => void) | undefined;
}

const DEFAULT_FONT_SIZE = TYPOGRAPHY.label;
const DEFAULT_FONT_WEIGHT = 400;
const LINE_HEIGHT_RATIO = TYPOGRAPHY.lineHeightRatio;

function isEllipsisEnabled(value: boolean | string | undefined): boolean {
  return value === true || (typeof value === 'string' && value.length > 0);
}

function mapTextAlign(align: TextAlignInput | undefined): TextAlign {
  switch (align) {
    case 'center':
    case TextAlign.Center:
      return TextAlign.Center;
    case 'right':
    case TextAlign.Right:
      return TextAlign.Right;
    default:
      return TextAlign.Left;
  }
}

export function Text(scope: Scope, props: TextProps): LimChild {
  const fontSizeProp: Prop<number> = isReactiveAccessor(props.fontSize)
    ? () => resolveMaybeProp(props.fontSize) ?? DEFAULT_FONT_SIZE
    : fixed(resolveMaybeProp(props.fontSize) ?? DEFAULT_FONT_SIZE);

  const fontWeightProp: Prop<number> = isReactiveAccessor(props.fontWeight)
    ? () => resolveMaybeProp(props.fontWeight) ?? DEFAULT_FONT_WEIGHT
    : fixed(resolveMaybeProp(props.fontWeight) ?? DEFAULT_FONT_WEIGHT);

  const lineHeightProp: Prop<number> =
    isReactiveAccessor(props.lineHeight) || isReactiveAccessor(props.fontSize)
      ? () => {
          const explicit = resolveMaybeProp(props.lineHeight);
          if (explicit !== undefined) return explicit;
          const sz = resolveMaybeProp(props.fontSize) ?? DEFAULT_FONT_SIZE;
          return sz * LINE_HEIGHT_RATIO;
        }
      : fixed(
          resolveMaybeProp(props.lineHeight) ??
            (resolveMaybeProp(props.fontSize) ?? DEFAULT_FONT_SIZE) * LINE_HEIGHT_RATIO,
        );

  const textAlignProp: Prop<TextAlign> = isReactiveAccessor(props.align)
    ? () => mapTextAlign(resolveMaybeProp(props.align))
    : fixed(mapTextAlign(resolveMaybeProp(props.align)));

  ensureTextFonts();
  const textProp = toSignalProp(props.text);
  const fontFamilyProp = toOptionalSignalProp(props.fontFamily);
  const letterSpacingProp = toOptionalSignalProp(props.letterSpacing);
  const ellipsisProp = toOptionalSignalProp(props.ellipsis);
  const maxLinesProp: Prop<number | undefined> | undefined =
    props.maxLines !== undefined
      ? toOptionalSignalProp(props.maxLines)
      : props.ellipsis === undefined
        ? undefined
        : isReactiveAccessor(props.ellipsis)
          ? () => (isEllipsisEnabled(resolveMaybeProp(props.ellipsis)) ? 1 : undefined)
          : isEllipsisEnabled(resolveMaybeProp(props.ellipsis))
            ? fixed(1)
            : undefined;
  const maxWidthProp = toOptionalSignalProp(props.maxWidth);
  const a11yRoleProp = toOptionalSignalProp(props.a11yRole);
  const a11yLevelProp = toOptionalSignalProp(props.a11yLevel);
  const a11yHiddenProp = toOptionalSignalProp(props.a11yHidden);

  const clipIsReactive = isReactiveAccessor(props.clip) || isReactiveAccessor(props.ellipsis);
  const resolveClipEnabled = (): boolean => {
    const explicit = resolveMaybeProp(props.clip);
    if (explicit !== undefined) return explicit;
    return isEllipsisEnabled(resolveMaybeProp(props.ellipsis));
  };

  const needsClipWrapper = clipIsReactive || resolveClipEnabled();

  if (!needsClipWrapper) {
    const nodeStyleProp = toOptionalSignalProp(props.style);
    return LimText(scope, {
      text: textProp,
      color: toSignalProp(props.color),
      fontSize: fontSizeProp,
      fontWeight: fontWeightProp,
      lineHeight: lineHeightProp,
      textAlign: textAlignProp,
      ...(fontFamilyProp !== undefined ? { fontFamily: fontFamilyProp } : {}),
      ...(letterSpacingProp !== undefined ? { letterSpacing: letterSpacingProp } : {}),
      ...(maxLinesProp !== undefined ? { maxLines: maxLinesProp } : {}),
      ...(ellipsisProp !== undefined ? { ellipsis: ellipsisProp } : {}),
      ...(maxWidthProp !== undefined ? { maxWidth: maxWidthProp } : {}),
      ...(nodeStyleProp !== undefined ? { nodeStyle: nodeStyleProp } : {}),
      ...(a11yRoleProp !== undefined ? { a11yRole: a11yRoleProp } : {}),
      ...(a11yLevelProp !== undefined ? { a11yLevel: a11yLevelProp } : {}),
      ...(a11yHiddenProp !== undefined ? { a11yHidden: a11yHiddenProp } : {}),
      ...(props.onParagraphReady !== undefined ? { onParagraphReady: props.onParagraphReady } : {}),
    });
  }

  const buildWrapperStyle = (): TaffyStyleFull => {
    const t = taffy();
    const st = t.Style.default();
    const extra = resolveMaybeProp(props.style);
    mergeTaffyStyle(st, extra);

    st.display = t.Display.Flex;
    if (extra?.flexDirection === undefined) {
      st.flexDirection = t.FlexDirection.Column;
    }
    if (extra?.flexShrink === undefined) {
      st.flexShrink = 1;
    }
    if (extra?.minSize?.width === undefined) {
      st.minSize.width = t.Dimension.length(0);
    }
    const mw = resolveMaybeProp(props.maxWidth);
    if (extra?.maxSize?.width === undefined && mw !== undefined && Number.isFinite(mw)) {
      st.maxSize.width = t.Dimension.length(Math.max(0, mw));
    }
    if (resolveClipEnabled()) {
      st.overflow.x = t.Overflow.Clip;
      st.overflow.y = t.Overflow.Clip;
    }
    return st;
  };

  const wrapperStyleReactive =
    clipIsReactive || isReactiveAccessor(props.style) || isReactiveAccessor(props.maxWidth);
  const wrapperStyleProp: Prop<TaffyStyle> = wrapperStyleReactive
    ? computed(buildWrapperStyle)
    : fixed(buildWrapperStyle());

  const buildWrapperVisual = (): VisualSpec => ({
    hit: HitMode.PassThroughSelf,
    clip: resolveClipEnabled() ? ClipScope.Children : ClipScope.None,
  });

  const wrapperVisualProp: Prop<VisualSpec> = clipIsReactive
    ? computed(buildWrapperVisual)
    : fixed(buildWrapperVisual());

  const innerStyleProp: Prop<TaffyStyle> = isReactiveAccessor(props.maxWidth)
    ? computed(() => {
        const t = taffy();
        const st = t.Style.default();
        st.flexShrink = 1;
        st.minSize.width = t.Dimension.length(0);
        const mw = resolveMaybeProp(props.maxWidth);
        if (mw !== undefined && Number.isFinite(mw)) {
          st.maxSize.width = t.Dimension.length(Math.max(0, mw));
        }
        return st;
      })
    : fixed(
        (() => {
          const t = taffy();
          const st = t.Style.default();
          st.flexShrink = 1;
          st.minSize.width = t.Dimension.length(0);
          const mw = resolveMaybeProp(props.maxWidth);
          if (mw !== undefined && Number.isFinite(mw)) {
            st.maxSize.width = t.Dimension.length(Math.max(0, mw));
          }
          return st;
        })(),
      );

  return LimNode(
    {
      style: wrapperStyleProp,
      visual: wrapperVisualProp,
    },
    LimText(scope, {
      text: textProp,
      color: toSignalProp(props.color),
      fontSize: fontSizeProp,
      fontWeight: fontWeightProp,
      lineHeight: lineHeightProp,
      textAlign: textAlignProp,
      nodeStyle: innerStyleProp,
      ...(fontFamilyProp !== undefined ? { fontFamily: fontFamilyProp } : {}),
      ...(letterSpacingProp !== undefined ? { letterSpacing: letterSpacingProp } : {}),
      ...(maxLinesProp !== undefined ? { maxLines: maxLinesProp } : {}),
      ...(ellipsisProp !== undefined ? { ellipsis: ellipsisProp } : {}),
      ...(maxWidthProp !== undefined ? { maxWidth: maxWidthProp } : {}),
      ...(a11yRoleProp !== undefined ? { a11yRole: a11yRoleProp } : {}),
      ...(a11yLevelProp !== undefined ? { a11yLevel: a11yLevelProp } : {}),
      ...(a11yHiddenProp !== undefined ? { a11yHidden: a11yHiddenProp } : {}),
      ...(props.onParagraphReady !== undefined ? { onParagraphReady: props.onParagraphReady } : {}),
    }),
  );
}
