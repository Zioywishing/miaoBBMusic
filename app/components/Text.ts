/**
 * Native text leaf primitive wrapping `@lim/signals-widgets`'s `LimText`.
 *
 * Aligns typography defaults with MiaoBili's Rust renderer (`src/ui.rs`):
 * `fontSize: 14`, `fontWeight: 400`, `lineHeight: size * 1.45`.
 *
 * Supports optional Unicode-safe ellipsis truncation (`ellipsis` + `truncateTextWithEllipsis`)
 * and automatic Skia clipping (`clip`) while keeping all existing `TextProps` 100% compatible.
 */

import { ClipScope, HitMode, taffy } from '@lim/ui-core';
import type { Color4f, TaffyStyle, TaffyStyleFull, VisualSpec } from '@lim/ui-core';
import { LimNode, computed, fixed } from '@lim/signals-runtime';
import type { LimChild, Prop, Scope } from '@lim/signals-runtime';
import { LimText, TextAlign } from '@lim/signals-widgets';
import type { LimTextA11yRole } from '@lim/signals-widgets';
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

export interface TruncateTextOptions {
  readonly maxWidth: number;
  readonly fontSize: number;
  readonly maxLines?: number | undefined;
  readonly ellipsis?: string | undefined;
}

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
}

const DEFAULT_FONT_SIZE = TYPOGRAPHY.label;
const DEFAULT_FONT_WEIGHT = 400;
const LINE_HEIGHT_RATIO = TYPOGRAPHY.lineHeightRatio;
const DEFAULT_ELLIPSIS = '…';
const NARROW_WIDTH_RATIO = 0.56;
const WIDE_WIDTH_RATIO = 1.0;
const WIDTH_EPSILON = 1e-6;

function isZeroWidthCodePoint(cp: number): boolean {
  return (
    (cp >= 0x0300 && cp <= 0x036f) || // Combining Diacritical Marks
    (cp >= 0x1ab0 && cp <= 0x1aff) || // Combining Diacritical Marks Extended
    (cp >= 0x1dc0 && cp <= 0x1dff) || // Combining Diacritical Marks Supplement
    (cp >= 0x200b && cp <= 0x200d) || // ZWSP / ZWNJ / ZWJ
    (cp >= 0x20d0 && cp <= 0x20ff) || // Combining Marks for Symbols
    (cp >= 0xfe00 && cp <= 0xfe0f) || // Variation Selectors
    cp === 0xfeff || // BOM / ZWNBSP
    (cp >= 0x1f3fb && cp <= 0x1f3ff) || // Emoji Fitzpatrick skin-tone modifiers
    (cp >= 0xe0100 && cp <= 0xe01ef) // Variation Selectors Supplement
  );
}

function isWideCodePoint(cp: number): boolean {
  return (
    cp === 0x2026 || // Horizontal ellipsis '…' (full-em in CJK fonts, conservative in Latin)
    (cp >= 0x1100 && cp <= 0x115f) || // Hangul Jamo
    (cp >= 0x2300 && cp <= 0x23ff) || // Miscellaneous Technical (incl. emoji)
    (cp >= 0x2600 && cp <= 0x27bf) || // Misc Symbols & Dingbats
    (cp >= 0x2e80 && cp <= 0x303e) || // CJK Radicals, Kangxi, Symbols & Punctuation
    (cp >= 0x3040 && cp <= 0x33ff) || // Hiragana, Katakana, Bopomofo, Enclosed CJK
    (cp >= 0x3400 && cp <= 0x4dbf) || // CJK Unified Ideographs Extension A
    (cp >= 0x4e00 && cp <= 0xa4cf) || // CJK Unified Ideographs & Yi
    (cp >= 0xac00 && cp <= 0xd7a3) || // Hangul Syllables
    (cp >= 0xf900 && cp <= 0xfaff) || // CJK Compatibility Ideographs
    (cp >= 0xfe10 && cp <= 0xfe6f) || // CJK Compatibility Forms & Small Form Variants
    (cp >= 0xff00 && cp <= 0xff60) || // Fullwidth ASCII & Punctuation
    (cp >= 0xffe0 && cp <= 0xffe6) || // Fullwidth Currency/Symbols
    (cp >= 0x1f000 && cp <= 0x1fbff) || // Emoji & Pictographs
    (cp >= 0x20000 && cp <= 0x2fa1f) || // CJK Extensions B-F & Compatibility Supplement
    (cp >= 0x30000 && cp <= 0x323af) // CJK Extensions G-I
  );
}

function estimateCodePointWidth(ch: string, fontSize: number): number {
  const cp = ch.codePointAt(0);
  if (cp === undefined || cp === 0x0d || cp === 0x0a) return 0;
  if (isZeroWidthCodePoint(cp)) return 0;
  if (isWideCodePoint(cp)) return fontSize * WIDE_WIDTH_RATIO;
  return fontSize * NARROW_WIDTH_RATIO;
}

function estimateStringWidth(text: string, fontSize: number): number {
  let width = 0;
  for (const ch of Array.from(text)) {
    width += estimateCodePointWidth(ch, fontSize);
  }
  return width;
}

interface LayoutLine {
  readonly chars: string[];
  width: number;
  readonly hardBreakBefore: boolean;
}

function isDanglingJoiner(ch: string): boolean {
  const cp = ch.codePointAt(0);
  return cp === 0x200d || (cp !== undefined && cp >= 0xfe00 && cp <= 0xfe0f);
}

/**
 * Unicode-safe text truncation with configurable ellipsis.
 *
 * Uses `Array.from` so surrogate pairs / Emoji are never split in half, estimates CJK/fullwidth
 * glyphs at `~1.0 * fontSize` and narrow/ASCII glyphs at `~0.56 * fontSize`, preserves explicit
 * `\n` breaks without inserting synthetic hard breaks on soft wraps, and guarantees the returned
 * last line plus ellipsis fits within `maxWidth`.
 */
export function truncateTextWithEllipsis(text: string, opts: TruncateTextOptions): string {
  if (text.length === 0) return '';

  const maxWidth = opts.maxWidth;
  const fontSize = opts.fontSize;
  const maxLines = opts.maxLines !== undefined ? Math.floor(opts.maxLines) : 1;
  const ellipsis = opts.ellipsis ?? DEFAULT_ELLIPSIS;

  if (maxLines <= 0) return '';
  if (!Number.isFinite(fontSize) || fontSize <= 0) return text;
  if (!Number.isFinite(maxWidth)) return text;
  if (maxWidth <= 0) return '';

  const codePoints = Array.from(text);
  const lines: LayoutLine[] = [{ chars: [], width: 0, hardBreakBefore: false }];
  let overflowed = false;

  for (let i = 0; i < codePoints.length; i++) {
    const ch = codePoints[i]!;

    if (ch === '\r') {
      if (codePoints[i + 1] === '\n') {
        continue;
      }
      continue;
    }

    if (ch === '\n') {
      if (lines.length < maxLines) {
        lines.push({ chars: [], width: 0, hardBreakBefore: true });
      } else {
        if (i < codePoints.length - 1) {
          overflowed = true;
          break;
        }
      }
      continue;
    }

    const w = estimateCodePointWidth(ch, fontSize);
    const current = lines[lines.length - 1]!;

    if (current.width + w <= maxWidth + WIDTH_EPSILON) {
      current.chars.push(ch);
      current.width += w;
    } else if (
      lines.length < maxLines &&
      current.chars.length > 0 &&
      w <= maxWidth + WIDTH_EPSILON
    ) {
      lines.push({ chars: [ch], width: w, hardBreakBefore: false });
    } else {
      overflowed = true;
      break;
    }
  }

  if (!overflowed) {
    return text;
  }

  const ellipsisWidth = estimateStringWidth(ellipsis, fontSize);
  const lastLine = lines[lines.length - 1]!;

  while (lastLine.chars.length > 0 && lastLine.width + ellipsisWidth > maxWidth + WIDTH_EPSILON) {
    const removed = lastLine.chars.pop()!;
    lastLine.width -= estimateCodePointWidth(removed, fontSize);
    // Clean up any zero-width joiner left dangling at the truncation boundary.
    while (
      lastLine.chars.length > 0 &&
      isDanglingJoiner(lastLine.chars[lastLine.chars.length - 1]!)
    ) {
      lastLine.chars.pop();
    }
  }

  // Also strip any zero-width joiner/variation selector left dangling even if the loop ran 0 times.
  while (
    lastLine.chars.length > 0 &&
    isDanglingJoiner(lastLine.chars[lastLine.chars.length - 1]!)
  ) {
    lastLine.chars.pop();
  }

  // Trim trailing ASCII spaces right before the ellipsis when body characters remain.
  while (lastLine.chars.length > 0 && lastLine.chars[lastLine.chars.length - 1] === ' ') {
    const removed = lastLine.chars.pop()!;
    lastLine.width -= estimateCodePointWidth(removed, fontSize);
  }

  let out = '';
  for (let i = 0; i < lines.length; i++) {
    const line = lines[i]!;
    if (i > 0 && line.hardBreakBefore) {
      out += '\n';
    }
    out += line.chars.join('');
  }

  if (lastLine.chars.length === 0) {
    if (ellipsisWidth <= maxWidth + WIDTH_EPSILON) {
      return out + ellipsis;
    }
    return out;
  }

  if (lastLine.width + ellipsisWidth <= maxWidth + WIDTH_EPSILON) {
    return out + ellipsis;
  }

  return out;
}

function truncateExplicitLines(text: string, maxLines: number, ellipsis: string): string {
  const limit = Math.floor(maxLines);
  if (limit <= 0) return '';
  const normalized = text.replace(/\r\n/g, '\n');
  const parts = normalized.split('\n');
  if (parts.length <= limit) return text;
  const kept = parts.slice(0, limit);
  kept[kept.length - 1] = `${kept[kept.length - 1]!}${ellipsis}`;
  return kept.join('\n');
}

function resolveEllipsisString(value: boolean | string | undefined): string | null {
  if (value === true) return DEFAULT_ELLIPSIS;
  if (typeof value === 'string' && value.length > 0) return value;
  return null;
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

  const computeDisplayedText = (): string => {
    const raw = resolveMaybeProp(props.text) ?? '';
    const ellipsisStr = resolveEllipsisString(resolveMaybeProp(props.ellipsis));
    if (ellipsisStr === null) return raw;

    const mw = resolveMaybeProp(props.maxWidth);
    const ml = resolveMaybeProp(props.maxLines);
    const fs = resolveMaybeProp(props.fontSize) ?? DEFAULT_FONT_SIZE;

    if (mw !== undefined && Number.isFinite(mw)) {
      return truncateTextWithEllipsis(raw, {
        maxWidth: mw,
        fontSize: fs,
        maxLines: ml,
        ellipsis: ellipsisStr,
      });
    }
    if (ml !== undefined && Number.isFinite(ml)) {
      return truncateExplicitLines(raw, ml, ellipsisStr);
    }
    return raw;
  };

  const hasTruncationInputs = props.ellipsis !== undefined;
  const textIsReactive =
    isReactiveAccessor(props.text) ||
    (hasTruncationInputs &&
      (isReactiveAccessor(props.ellipsis) ||
        isReactiveAccessor(props.maxWidth) ||
        isReactiveAccessor(props.maxLines) ||
        isReactiveAccessor(props.fontSize)));

  const textProp: Prop<string> = !hasTruncationInputs
    ? toSignalProp(props.text)
    : textIsReactive
      ? computed(computeDisplayedText)
      : fixed(computeDisplayedText());

  ensureTextFonts();
  const fontFamilyProp = toOptionalSignalProp(props.fontFamily);
  const letterSpacingProp = toOptionalSignalProp(props.letterSpacing);
  const maxLinesProp = toOptionalSignalProp(props.maxLines);
  const maxWidthProp = toOptionalSignalProp(props.maxWidth);
  const a11yRoleProp = toOptionalSignalProp(props.a11yRole);
  const a11yLevelProp = toOptionalSignalProp(props.a11yLevel);
  const a11yHiddenProp = toOptionalSignalProp(props.a11yHidden);

  const clipIsReactive = isReactiveAccessor(props.clip) || isReactiveAccessor(props.ellipsis);
  const resolveClipEnabled = (): boolean => {
    const explicit = resolveMaybeProp(props.clip);
    if (explicit !== undefined) return explicit;
    return resolveEllipsisString(resolveMaybeProp(props.ellipsis)) !== null;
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
      ...(maxWidthProp !== undefined ? { maxWidth: maxWidthProp } : {}),
      ...(nodeStyleProp !== undefined ? { nodeStyle: nodeStyleProp } : {}),
      ...(a11yRoleProp !== undefined ? { a11yRole: a11yRoleProp } : {}),
      ...(a11yLevelProp !== undefined ? { a11yLevel: a11yLevelProp } : {}),
      ...(a11yHiddenProp !== undefined ? { a11yHidden: a11yHiddenProp } : {}),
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
      ...(maxWidthProp !== undefined ? { maxWidth: maxWidthProp } : {}),
      ...(a11yRoleProp !== undefined ? { a11yRole: a11yRoleProp } : {}),
      ...(a11yLevelProp !== undefined ? { a11yLevel: a11yLevelProp } : {}),
      ...(a11yHiddenProp !== undefined ? { a11yHidden: a11yHiddenProp } : {}),
    }),
  );
}
