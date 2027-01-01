/**
 * Native Text Leaf Component (`@lim/signals-widgets`).
 *
 * Delegates directly to `lim-text-rquickjs` (`__lim_text`) with `Dependency::SelfSize` +
 * `revisionSlot` so Taffy's exact resolved container width drives SkParagraph wrapping cleanly
 * across all breakpoints, with deterministic multi-phase Scope picture disposal.
 */

import { HitMode, PictureCmdOp, SlotKind, engine, skia, taffy } from '@lim/ui-core';
import type { AnyPictureHandle, Color4f, NodeHandle, TaffyStyle } from '@lim/ui-core';
import {
  LimNode,
  computed,
  createPicture,
  createSlot,
  deferDisposePicture,
  readProp,
  readPropOr,
  shallowArrayEqual,
  watch,
} from '@lim/signals-runtime';
import type { LimChild, NodeAttachment, Prop, Scope } from '@lim/signals-runtime';
import { getLimWidgetsContext } from './context';
import {
  A11yRole,
  TextAlign,
  autoBounds,
  envelopeBounds,
  hostText,
  makeVisual,
  pictureOp,
} from './host';
import type {
  NativePictureCmd,
  ParagraphAlign,
  ParagraphRunSpec,
  ParagraphSpec,
  RectTuple,
  TextAffinity,
  TextMetrics,
  TextPosition,
} from './host';
import { claimA11yToken, removeA11yNode, setA11yNode } from './useA11y';

export type LimTextA11yRole = A11yRole.Label | A11yRole.Heading;

/**
 * Lightweight read-only query handle for a mounted native `LimText` paragraph.
 */
export interface LimTextHandle {
  readonly paragraphId: number;
  readonly node: NodeHandle;
  lineCount(): number;
  didExceedMaxLines(): boolean;
  measureMetrics(): TextMetrics | null;
  hitTestPosition(x: number, y: number): TextPosition | null;
  selectionRects(startUtf16: number, endUtf16: number): readonly RectTuple[];
  caretRect(offsetUtf16: number, affinity?: TextAffinity): RectTuple | null;
  placeholderRects(): readonly RectTuple[];
}

export interface LimTextProps {
  readonly text: Prop<string>;
  readonly runs?: Prop<readonly ParagraphRunSpec[] | undefined> | undefined;
  readonly fontSize?: Prop<number | undefined> | undefined;
  readonly color: Prop<Color4f>;
  readonly fontFamily?: Prop<string | undefined> | undefined;
  readonly fontWeight?: Prop<number | undefined> | undefined;
  readonly lineHeight?: Prop<number | undefined> | undefined;
  readonly letterSpacing?: Prop<number | undefined> | undefined;
  readonly maxLines?: Prop<number | undefined> | undefined;
  /**
   * Native SkParagraph overflow ellipsis (`ParagraphStyle::set_ellipsis`).
   * Pass `true` for U+2026 (`'…'`), a non-empty custom string, or `false`/`''`/`undefined` to
   * disable. Forwarded faithfully alongside `maxLines` to Skia.
   */
  readonly ellipsis?: Prop<boolean | string | undefined> | undefined;
  readonly maxWidth?: Prop<number | undefined> | undefined;
  readonly textAlign?: Prop<TextAlign | undefined> | undefined;
  readonly nodeStyle?: Prop<TaffyStyle | undefined> | undefined;
  readonly a11yRole?: Prop<LimTextA11yRole | undefined> | undefined;
  readonly a11yLevel?: Prop<number | undefined> | undefined;
  readonly a11yHidden?: Prop<boolean | undefined> | undefined;
  /**
   * Optional hook invoked once the native paragraph is bound to its `NodeHandle`,
   * exposing lightweight metrics and geometry queries with zero overhead when omitted.
   */
  readonly onParagraphReady?: ((ref: LimTextHandle) => void) | undefined;
}

const FALLBACK_FONT_FAMILY = 'sans-serif';
const DEFAULT_ELLIPSIS = '\u2026';

function resolveEllipsis(value: boolean | string | undefined): string | undefined {
  if (value === true) return DEFAULT_ELLIPSIS;
  if (typeof value === 'string' && value.length > 0) return value;
  return undefined;
}

function runsSignature(runs: readonly ParagraphRunSpec[] | undefined, fontScale: number): string {
  if (runs === undefined || runs.length === 0) return '';
  let out = '';
  for (let i = 0; i < runs.length; i++) {
    const r = runs[i]!;
    if (r.kind === 'placeholder') {
      out += `P:${r.width},${r.height},${r.baselineOffset ?? 0};`;
    } else {
      const c = r.color;
      const cStr = c ? `${c[0]},${c[1]},${c[2]},${c[3]}` : '';
      const fs = r.fontSize !== undefined ? r.fontSize * fontScale : '';
      out += `T:${r.text.length}:${r.text}|${cStr}|${r.weight ?? ''}|${fs}|${r.fontFamily ?? ''}|${r.underline ? 1 : 0};`;
    }
  }
  return out;
}

function scaleRuns(
  runs: readonly ParagraphRunSpec[] | undefined,
  fontScale: number,
): readonly ParagraphRunSpec[] | undefined {
  if (runs === undefined) return undefined;
  if (fontScale === 1.0) return runs;
  return runs.map((r) =>
    r.kind === 'text' && r.fontSize !== undefined ? { ...r, fontSize: r.fontSize * fontScale } : r,
  );
}

export function LimText(s: Scope, props: LimTextProps): LimChild {
  const textApi = hostText();
  const revisionSlot = textApi ? createSlot(s, SlotKind.Scalar, 1) : null;
  const ctx = getLimWidgetsContext();
  const defaultFont = ctx?.defaultFontFamily ?? FALLBACK_FONT_FAMILY;

  const textVal = () => readProp(props.text);
  const runsVal = () => readProp(props.runs);
  const fontSizeBase = () => readPropOr(props.fontSize, 14);
  const fontFamilyVal = () => readPropOr(props.fontFamily, defaultFont);
  const fontWeightVal = () => readPropOr(props.fontWeight, 400);
  const lineHeightBase = () => readProp(props.lineHeight);
  const letterSpacingVal = () => readPropOr(props.letterSpacing, 0);
  const maxLinesVal = () => readProp(props.maxLines);
  const ellipsisVal = () => resolveEllipsis(readProp(props.ellipsis));
  const maxWidthVal = () => readProp(props.maxWidth);
  const textAlignVal = () => readPropOr(props.textAlign, TextAlign.Left);
  const colorVal = () => readProp(props.color);
  const a11yRoleVal = () => readProp(props.a11yRole);
  const a11yLevelVal = () => readProp(props.a11yLevel);
  const a11yHiddenVal = () => readPropOr(props.a11yHidden, false);

  const scaledFontSize = computed(() => fontSizeBase() * (ctx?.fontScale?.() ?? 1.0));
  const scaledLineHeight = computed(() => {
    const lh = lineHeightBase();
    return lh !== undefined ? lh * (ctx?.fontScale?.() ?? 1.0) : undefined;
  });

  let mountedNode: NodeHandle | null = null;
  let paragraphId: number | null = null;
  let paragraphPic: AnyPictureHandle | null = null;

  function buildSpec(): ParagraphSpec {
    const scale = ctx?.fontScale?.() ?? 1.0;
    const fSize = scaledFontSize();
    const lHeight = scaledLineHeight();
    const lineHeightMultiplier =
      lHeight !== undefined && fSize > 0 ? Math.max(0.8, lHeight / fSize) : 1.35;
    const rawAlign = textAlignVal();
    const align: ParagraphAlign = rawAlign === TextAlign.Justify ? TextAlign.Left : rawAlign;
    const letterSpacingDp = letterSpacingVal() * fSize;
    const rawRuns = runsVal();
    const scaledRuns = scaleRuns(rawRuns, scale);
    const spec: ParagraphSpec = {
      text: textVal(),
      fontSize: fSize,
      color: colorVal(),
      fontFamily: fontFamilyVal(),
      weight: fontWeightVal(),
      lineHeight: lineHeightMultiplier,
      letterSpacing: letterSpacingDp,
      maxLines: maxLinesVal(),
      align,
    };
    if (scaledRuns !== undefined) {
      spec.runs = scaledRuns;
    }
    const ell = ellipsisVal();
    if (ell !== undefined) {
      spec.ellipsis = ell;
    }
    const mw = maxWidthVal();
    if (mw !== undefined) {
      spec.maxWidth = mw;
    }
    return spec;
  }

  function resolvedA11yText(): string {
    const raw = textVal();
    if (raw.trim().length > 0) return raw;
    const runs = runsVal();
    if (runs === undefined || runs.length === 0) return '';
    return runs.map((r) => (r.kind === 'text' ? r.text : '')).join('');
  }

  function syncTextA11y(): void {
    if (mountedNode === null) return;
    const txt = resolvedA11yText();
    if (a11yHiddenVal() || txt.trim().length === 0) {
      setA11yNode(mountedNode, null);
      return;
    }
    const level = a11yLevelVal();
    const role = a11yRoleVal() ?? (level !== undefined ? A11yRole.Heading : A11yRole.Label);
    setA11yNode(mountedNode, {
      role,
      label: txt,
      level: role === A11yRole.Heading ? (level ?? 2) : undefined,
    });
  }

  const attachTextNode: NodeAttachment = (handle: NodeHandle) => {
    const token = claimA11yToken(handle);
    mountedNode = handle;
    syncTextA11y();
    if (textApi && revisionSlot) {
      const res = textApi.bindParagraph(handle, buildSpec(), revisionSlot.handle);
      paragraphId = res.id;
      paragraphPic = res.picture;
      engine().setVisual(
        handle,
        makeVisual({
          hit: HitMode.PassThroughSelf,
          content: [
            pictureOp(res.picture, {
              bounds: autoBounds(),
            }),
          ],
        }),
      );
      if (props.onParagraphReady !== undefined) {
        const boundId = res.id;
        props.onParagraphReady({
          paragraphId: boundId,
          node: handle,
          lineCount(): number {
            if (paragraphId !== boundId) return 0;
            if (textApi.lineCount) return textApi.lineCount(boundId);
            return textApi.measureMetrics?.(boundId)?.lineCount ?? 0;
          },
          didExceedMaxLines(): boolean {
            if (paragraphId !== boundId) return false;
            if (textApi.didExceedMaxLines) return textApi.didExceedMaxLines(boundId);
            return textApi.measureMetrics?.(boundId)?.didExceedMaxLines ?? false;
          },
          measureMetrics(): TextMetrics | null {
            if (paragraphId !== boundId || !textApi.measureMetrics) return null;
            return textApi.measureMetrics(boundId);
          },
          hitTestPosition(x: number, y: number): TextPosition | null {
            if (paragraphId !== boundId || !textApi.hitTestPosition) return null;
            return textApi.hitTestPosition(boundId, x, y);
          },
          selectionRects(startUtf16: number, endUtf16: number): readonly RectTuple[] {
            if (paragraphId !== boundId || !textApi.selectionRects) return [];
            return textApi.selectionRects(boundId, startUtf16, endUtf16);
          },
          caretRect(offsetUtf16: number, affinity?: TextAffinity): RectTuple | null {
            if (paragraphId !== boundId || !textApi.caretRect) return null;
            return textApi.caretRect(boundId, offsetUtf16, affinity);
          },
          placeholderRects(): readonly RectTuple[] {
            if (paragraphId !== boundId || !textApi.placeholderRects) return [];
            return textApi.placeholderRects(boundId);
          },
        });
      }
    }

    return () => {
      removeA11yNode(handle, token);
      if (textApi && paragraphId !== null) {
        textApi.destroyParagraph(paragraphId, handle);
        paragraphId = null;
      }
      if (paragraphPic !== null) {
        const prev = paragraphPic;
        paragraphPic = null;
        deferDisposePicture(prev);
      }
      if (mountedNode === handle) {
        mountedNode = null;
      }
    };
  };

  const fallbackPic = textApi
    ? null
    : createPicture(
        s,
        () => {
          const c = colorVal();
          return [
            textVal(),
            scaledFontSize(),
            c[0],
            c[1],
            c[2],
            c[3],
            fontFamilyVal(),
            maxWidthVal(),
          ] as const;
        },
        ([text, fontSize, r, g, b, a, fontFamily, maxWidth]): readonly NativePictureCmd[] => [
          {
            op: PictureCmdOp.DrawText,
            text,
            x: 0,
            y: 0,
            fontSize,
            color: [r, g, b, a],
            maxWidth: maxWidth ?? 600,
            fontFamily,
          },
        ],
      );

  if (textApi) {
    watch(
      s,
      () => {
        const c = colorVal();
        const scale = ctx?.fontScale?.() ?? 1.0;
        return [
          textVal(),
          runsSignature(runsVal(), scale),
          scaledFontSize(),
          c[0],
          c[1],
          c[2],
          c[3],
          fontFamilyVal(),
          fontWeightVal(),
          scaledLineHeight(),
          letterSpacingVal(),
          maxLinesVal(),
          ellipsisVal(),
          textAlignVal(),
          maxWidthVal(),
        ] as const;
      },
      () => {
        if (paragraphId !== null && mountedNode !== null && revisionSlot) {
          const res = textApi.updateParagraph(
            paragraphId,
            mountedNode,
            buildSpec(),
            revisionSlot.handle,
          );
          skia().destroyPicture(res.picture);
        }
      },
      { equals: shallowArrayEqual },
    );
  }

  watch(
    s,
    () => [resolvedA11yText(), a11yRoleVal(), a11yLevelVal(), a11yHiddenVal()] as const,
    () => syncTextA11y(),
    { equals: shallowArrayEqual },
  );

  s.onCleanup(() => {
    if (mountedNode !== null) {
      const h = mountedNode;
      mountedNode = null;
      removeA11yNode(h);
      if (textApi && paragraphId !== null) {
        textApi.destroyParagraph(paragraphId, h);
        paragraphId = null;
      }
    }
    if (paragraphPic !== null) {
      const prev = paragraphPic;
      paragraphPic = null;
      deferDisposePicture(prev);
    }
  });

  const effectiveStyle = computed<TaffyStyle>(() => {
    const custom = readProp(props.nodeStyle);
    if (custom !== undefined) {
      return custom;
    }
    const t = taffy();
    const st = t.Style.default();
    st.flexShrink = 1;
    st.minSize.width = t.Dimension.length(0);
    const mw = maxWidthVal();
    if (mw !== undefined) {
      st.maxSize.width = t.Dimension.length(mw);
    }
    return st;
  });

  if (textApi) {
    return LimNode({
      style: effectiveStyle,
      attach: attachTextNode,
    });
  }

  const fallbackVisual = computed(() => {
    const pic = fallbackPic ? fallbackPic() : null;
    if (pic === null) return undefined;
    const maxW = maxWidthVal() ?? 600;
    const fSize = scaledFontSize();
    const txt = textVal();
    const approxW = Math.min(maxW, Math.max(24, txt.length * fSize * 0.62));
    const approxH = (scaledLineHeight() ?? fSize * 1.4) * (maxLinesVal() ?? 1);
    return makeVisual({
      hit: HitMode.PassThroughSelf,
      content: [
        pictureOp(pic, {
          bounds: envelopeBounds([0, 0, approxW + 8, approxH + 8]),
        }),
      ],
    });
  });

  return LimNode({
    style: effectiveStyle,
    visual: fallbackVisual,
    attach: attachTextNode,
  });
}
