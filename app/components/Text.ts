/**
 * Native text leaf primitive wrapping `@lim/signals-widgets`'s `LimText`.
 *
 * Aligns typography defaults with MiaoBili's Rust renderer (`src/ui.rs`):
 * `fontSize: 14`, `fontWeight: 400`, `lineHeight: size * 1.45`.
 */

import type { Color4f, TaffyStyle } from '@lim/ui-core';
import { fixed } from '@lim/signals-runtime';
import type { LimChild, Prop, Scope } from '@lim/signals-runtime';
import { LimText, TextAlign } from '@lim/signals-widgets';
import type { LimTextA11yRole } from '@lim/signals-widgets';
import { TYPOGRAPHY } from '../theme/tokens';
import { isReactiveAccessor, resolveMaybeProp, toOptionalSignalProp, toSignalProp } from './Flex';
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
  readonly style?: MaybeProp<TaffyStyle | undefined> | undefined;
  readonly a11yRole?: MaybeProp<LimTextA11yRole | undefined> | undefined;
  readonly a11yLevel?: MaybeProp<number | undefined> | undefined;
  readonly a11yHidden?: MaybeProp<boolean | undefined> | undefined;
}

const DEFAULT_FONT_SIZE = TYPOGRAPHY.label;
const DEFAULT_FONT_WEIGHT = 400;
const LINE_HEIGHT_RATIO = TYPOGRAPHY.lineHeightRatio;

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

  const fontFamilyProp = toOptionalSignalProp(props.fontFamily);
  const letterSpacingProp = toOptionalSignalProp(props.letterSpacing);
  const maxLinesProp = toOptionalSignalProp(props.maxLines);
  const maxWidthProp = toOptionalSignalProp(props.maxWidth);
  const nodeStyleProp = toOptionalSignalProp(props.style);
  const a11yRoleProp = toOptionalSignalProp(props.a11yRole);
  const a11yLevelProp = toOptionalSignalProp(props.a11yLevel);
  const a11yHiddenProp = toOptionalSignalProp(props.a11yHidden);

  return LimText(scope, {
    text: toSignalProp(props.text),
    color: toSignalProp(props.color),
    fontSize: fontSizeProp,
    fontWeight: fontWeightProp,
    lineHeight: lineHeightProp,
    textAlign: textAlignProp,
    ...(fontFamilyProp !== undefined ? { fontFamily: fontFamilyProp } : {}),
    ...(letterSpacingProp !== undefined ? { letterSpacing: letterSpacingProp } : {}),
    ...(maxLinesProp !== undefined ? { maxLines: maxLinesProp } : {}),
    ...(maxWidthProp !== undefined ? { maxWidth: maxWidthProp } : {}),
    ...(nodeStyleProp !== undefined ? { nodeStyle: nodeStyleProp } : {}),
    ...(a11yRoleProp !== undefined ? { a11yRole: a11yRoleProp } : {}),
    ...(a11yLevelProp !== undefined ? { a11yLevel: a11yLevelProp } : {}),
    ...(a11yHiddenProp !== undefined ? { a11yHidden: a11yHiddenProp } : {}),
  });
}
