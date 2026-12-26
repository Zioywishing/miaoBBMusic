/**
 * Thin Multi-Line Read-Only Selectable Prose Component (`components/LimSelectableText.ts`).
 *
 * Flutter `SelectableText`-aligned read-only text component strictly for curatorial prose:
 * - Binds a multi-line `SkParagraph` (`singleLine: false`) via `__lim_text` with typography
 *   identical to `LimText`.
 * - Owns a read-only multiline `TextEditingController` (`{ readOnly: true, multiline: true }`)
 *   via `__lim_text_input` (with a minimal pure-JS fallback when absent in headless tests).
 * - NEVER opens, syncs, or closes the platform IME soft keyboard.
 * - Renders multi-line rounded 3dp tungsten selection highlights in `underlay` behind crisp glyphs
 *   in `content`, plus endpoint stems in `overlay` when mobile range handles are active.
 * - Delegates context menus strictly to the native OS menu via `__lim_host_io.{show,hide}TextMenu`
 *   with `editable: false, canCut: false, canPaste: false`.
 */

import { HitMode, PaintStyle, PictureCmdOp, SlotKind, engine, skia, taffy } from '@lim/ui-core';
import type {
  Color4f,
  NodeHandle,
  PictureHandle,
  ReactivePictureHandle,
  TaffyStyle,
} from '@lim/ui-core';
import {
  Fragment,
  LimNode,
  computed,
  createSlot,
  deferDisposePictures,
  readProp,
  readPropOr,
  shallowArrayEqual,
  signal,
  untrack,
  watch,
} from '@lim/signals-runtime';
import type { Accessor, LimChild, NodeAttachment, Prop, Scope } from '@lim/signals-runtime';
import { claimA11yToken, removeA11yNode, setA11yNode } from './useA11y';
import type { A11yToken } from './useA11y';
import { useInteractive } from './useInteractive';
import {
  A11yAction,
  A11yRole,
  HapticStyle,
  HostCursorKind,
  TextAffinity,
  TextAlign,
  TextInputDevice,
  TextInputHandleKind,
  TextInputHandleVisibility,
  autoBounds,
  envelopeBounds,
  hostIo,
  hostText,
  hostTextInput,
  makeVisual,
  pictureOp,
} from './host';
import type {
  LimTextInputGlobal,
  ParagraphAlign,
  ParagraphSpec,
  RectTuple,
  RuntimePictureCmd,
  TextEditEffects,
  TextEditingValueSnapshot,
  TextPosition,
} from './host';
import { SelectionGestureType } from './interactionRegistry';
import type { SelectionGestureEvent } from './interactionRegistry';
import { TextEditAction, TextMenuAction, TextMenuEventType } from './textInputBridge';
import type {
  ImeStatePayload,
  NativeTextMenuEvent,
  PublicImeState,
  TextInputDelegate,
} from './textInputBridge';
import { LimColorScheme, resolveWidgetPalette, useLimWidgetsContext } from './context';
import type { LimWidgetPalette } from './context';
import { LimSelectionOverlay, mapNodeLocalPointToScreen } from './LimSelectionOverlay';
import type { HandleDragMovePayload, SelectionAnchorPoint } from './LimSelectionOverlay';

export interface LimSelectableTextProps {
  readonly text: Accessor<string>;
  readonly fontSize?: Prop<number | undefined> | undefined;
  readonly color: Accessor<Color4f>;
  readonly fontFamily?: Prop<string | undefined> | undefined;
  readonly fontWeight?: Prop<number | undefined> | undefined;
  readonly lineHeight?: Prop<number | undefined> | undefined;
  readonly letterSpacing?: Prop<number | undefined> | undefined;
  readonly maxWidth?: Prop<number | undefined> | undefined;
  readonly textAlign?: Prop<TextAlign | undefined> | undefined;
  readonly colorScheme?: Accessor<LimColorScheme> | undefined;
  readonly palette?: Accessor<LimWidgetPalette> | undefined;
  readonly overlayZIndex?: Prop<number | undefined> | undefined;
  readonly isCompact: Accessor<boolean>;
  /** Optional reactive vertical scroll offset/revision from parent scroll container to keep handles/menu synced. */
  readonly scrollRevision?: Prop<number | undefined> | undefined;
}

// ---------------------------------------------------------------------------
// Minimal Pure-JS Read-Only Fallback Controller (ONLY when `__lim_text_input` is absent)
// ---------------------------------------------------------------------------

enum FallbackSelDragKind {
  Char = 'char',
  Word = 'word',
}

enum FallbackHandleDragKind {
  Caret = 'caret',
  Range = 'range',
}

let fallbackIdSeq = -100000;

const EMPTY_EFFECTS: TextEditEffects = {
  textChanged: false,
  selectionChanged: false,
  composingChanged: false,
  syncToIme: false,
  clipboardWrite: null,
  requestPaste: false,
};

interface ReadOnlyFallbackController {
  readonly id: number;
  value(): TextEditingValueSnapshot;
  setText(text: string): TextEditEffects;
  applyAction(action: string, payload?: unknown): TextEditEffects;
  selectPosition(offset: number, affinity: TextAffinity, extend: boolean): TextEditEffects;
  selectWord(start: number, end: number): TextEditEffects;
  beginSelectionDrag(offset: number, affinity: TextAffinity): TextEditEffects;
  beginWordSelectionDrag(start: number, end: number): TextEditEffects;
  updateSelectionDrag(
    offset: number,
    affinity: TextAffinity,
    wordStart: number | null,
    wordEnd: number | null,
  ): TextEditEffects;
  endSelectionDrag(): TextEditEffects;
  beginHandleDrag(handle: TextInputHandleKind): TextEditEffects;
  updateHandleDrag(offset: number, affinity: TextAffinity): TextEditEffects;
  endHandleDrag(): TextEditEffects;
  destroy(): void;
}

function createReadOnlyFallbackController(): ReadOnlyFallbackController {
  const id = fallbackIdSeq--;
  let text = '';
  let selectionBase = 0;
  let selectionExtent = 0;
  let affinity: TextAffinity = TextAffinity.Downstream;
  let revision = 0;
  let selDrag:
    | { kind: FallbackSelDragKind.Char; anchor: number }
    | { kind: FallbackSelDragKind.Word; start: number; end: number }
    | null = null;
  let handleDrag:
    | { kind: FallbackHandleDragKind.Caret }
    | { kind: FallbackHandleDragKind.Range; fixedAnchor: number }
    | null = null;

  const clamp = (v: number) => Math.max(0, Math.min(text.length, Math.trunc(v)));
  const snap = (): TextEditingValueSnapshot => ({
    text,
    selectionBase,
    selectionExtent,
    affinity,
    composingStart: null,
    composingEnd: null,
    scrollX: 0,
    canUndo: false,
    canRedo: false,
    revision,
  });

  return {
    id,
    value: snap,
    setText(next) {
      if (next === text && selectionBase === next.length && selectionExtent === next.length) {
        return EMPTY_EFFECTS;
      }
      text = next;
      selectionBase = next.length;
      selectionExtent = next.length;
      affinity = TextAffinity.Downstream;
      selDrag = null;
      handleDrag = null;
      revision++;
      return { ...EMPTY_EFFECTS, textChanged: true, selectionChanged: true };
    },
    applyAction(action, payload) {
      const lo = Math.min(selectionBase, selectionExtent);
      const hi = Math.max(selectionBase, selectionExtent);
      if (action === TextEditAction.SelectAll) {
        selectionBase = 0;
        selectionExtent = text.length;
        revision++;
        return { ...EMPTY_EFFECTS, selectionChanged: true };
      }
      if (action === TextEditAction.Copy) {
        if (lo === hi) return EMPTY_EFFECTS;
        return { ...EMPTY_EFFECTS, clipboardWrite: text.slice(lo, hi) };
      }
      if (action === TextEditAction.CollapseSelection) {
        const toEnd =
          payload === true ||
          Boolean(payload && typeof payload === 'object' && (payload as { toEnd?: boolean }).toEnd);
        const pos = toEnd ? hi : lo;
        selectionBase = pos;
        selectionExtent = pos;
        revision++;
        return { ...EMPTY_EFFECTS, selectionChanged: true };
      }
      return EMPTY_EFFECTS;
    },
    selectPosition(offset, nextAff, extend) {
      selDrag = null;
      handleDrag = null;
      const off = clamp(offset);
      selectionBase = extend ? selectionBase : off;
      selectionExtent = off;
      affinity = nextAff;
      revision++;
      return { ...EMPTY_EFFECTS, selectionChanged: true };
    },
    selectWord(start, end) {
      selDrag = null;
      handleDrag = null;
      selectionBase = clamp(start);
      selectionExtent = clamp(end);
      affinity = TextAffinity.Downstream;
      revision++;
      return { ...EMPTY_EFFECTS, selectionChanged: true };
    },
    beginSelectionDrag(offset, nextAff) {
      handleDrag = null;
      const off = clamp(offset);
      selDrag = { kind: FallbackSelDragKind.Char, anchor: off };
      selectionBase = off;
      selectionExtent = off;
      affinity = nextAff;
      revision++;
      return { ...EMPTY_EFFECTS, selectionChanged: true };
    },
    beginWordSelectionDrag(start, end) {
      handleDrag = null;
      const st = clamp(start);
      const en = clamp(end);
      selDrag = { kind: FallbackSelDragKind.Word, start: st, end: en };
      selectionBase = st;
      selectionExtent = en;
      affinity = TextAffinity.Downstream;
      revision++;
      return { ...EMPTY_EFFECTS, selectionChanged: true };
    },
    updateSelectionDrag(offset, nextAff, ws, we) {
      if (!selDrag) return EMPTY_EFFECTS;
      const off = clamp(offset);
      affinity = nextAff;
      if (selDrag.kind === FallbackSelDragKind.Char) {
        selectionBase = selDrag.anchor;
        selectionExtent = off;
      } else {
        const ts = ws !== null ? clamp(ws) : off;
        const te = we !== null ? clamp(we) : off;
        if (ts < selDrag.start && te <= selDrag.end) {
          selectionBase = selDrag.end;
          selectionExtent = ts;
        } else if (te > selDrag.end && ts >= selDrag.start) {
          selectionBase = selDrag.start;
          selectionExtent = te;
        } else {
          selectionBase = Math.min(selDrag.start, ts);
          selectionExtent = Math.max(selDrag.end, te);
        }
      }
      revision++;
      return { ...EMPTY_EFFECTS, selectionChanged: true };
    },
    endSelectionDrag() {
      selDrag = null;
      return EMPTY_EFFECTS;
    },
    beginHandleDrag(handle) {
      selDrag = null;
      const lo = Math.min(selectionBase, selectionExtent);
      const hi = Math.max(selectionBase, selectionExtent);
      handleDrag =
        handle === TextInputHandleKind.Caret
          ? { kind: FallbackHandleDragKind.Caret }
          : {
              kind: FallbackHandleDragKind.Range,
              fixedAnchor: handle === TextInputHandleKind.Start ? hi : lo,
            };
      return EMPTY_EFFECTS;
    },
    updateHandleDrag(offset, nextAff) {
      if (!handleDrag) return EMPTY_EFFECTS;
      const off = clamp(offset);
      affinity = nextAff;
      selectionBase =
        handleDrag.kind === FallbackHandleDragKind.Caret ? off : handleDrag.fixedAnchor;
      selectionExtent = off;
      revision++;
      return { ...EMPTY_EFFECTS, selectionChanged: true };
    },
    endHandleDrag() {
      if (!handleDrag) return EMPTY_EFFECTS;
      handleDrag = null;
      if (selectionBase > selectionExtent) {
        const lo = selectionExtent;
        selectionExtent = selectionBase;
        selectionBase = lo;
        revision++;
        return { ...EMPTY_EFFECTS, selectionChanged: true };
      }
      return EMPTY_EFFECTS;
    },
    destroy() {},
  };
}

interface ScreenRect {
  readonly x: number;
  readonly y: number;
  readonly width: number;
  readonly height: number;
}

function utf16ToUtf8Offset(str: string, utf16Offset: number): number {
  const clamped = Math.max(0, Math.min(str.length, Math.trunc(utf16Offset)));
  let bytes = 0;
  let i = 0;
  while (i < clamped) {
    const code = str.charCodeAt(i);
    if (code >= 0xd800 && code <= 0xdbff && i + 1 < clamped) {
      const low = str.charCodeAt(i + 1);
      if (low >= 0xdc00 && low <= 0xdfff) {
        bytes += 4;
        i += 2;
        continue;
      }
    }
    bytes += code < 0x80 ? 1 : code < 0x800 ? 2 : 3;
    i += 1;
  }
  return bytes;
}

function utf8ToUtf16Offset(str: string, utf8Offset: number): number {
  const target = Math.max(0, Math.trunc(utf8Offset));
  let bytes = 0;
  let i = 0;
  while (i < str.length && bytes < target) {
    const code = str.charCodeAt(i);
    if (code >= 0xd800 && code <= 0xdbff && i + 1 < str.length) {
      const low = str.charCodeAt(i + 1);
      if (low >= 0xdc00 && low <= 0xdfff) {
        bytes += 4;
        i += 2;
        continue;
      }
    }
    bytes += code < 0x80 ? 1 : code < 0x800 ? 2 : 3;
    i += 1;
  }
  return i;
}

export function LimSelectableText(s: Scope, props: LimSelectableTextProps): LimChild {
  const rt = useLimWidgetsContext();
  const viewport = rt.viewport;
  const defaultFont = rt.defaultFontFamily ?? 'sans-serif';
  const textApi = hostText();
  const textInputApi: LimTextInputGlobal | null = hostTextInput();

  const textVal = props.text;
  const fontSizeVal = () => readPropOr(props.fontSize, 14);
  const colorVal = props.color;
  const fontFamilyVal = () => readPropOr(props.fontFamily, defaultFont);
  const fontWeightVal = () => readPropOr(props.fontWeight, 400);
  const lineHeightVal = () => readProp(props.lineHeight);
  const letterSpacingVal = () => readPropOr(props.letterSpacing, 0);
  const maxWidthVal = () => readProp(props.maxWidth);
  const textAlignVal = () => readPropOr(props.textAlign, TextAlign.Left);
  const schemeVal = () => props.colorScheme?.() ?? rt.colorScheme?.() ?? LimColorScheme.Dark;
  const isCompactVal = props.isCompact;
  const scrollRevisionVal = () => readPropOr(props.scrollRevision, 0);

  const scaledFontSize = computed(() => fontSizeVal() * (rt.fontScale?.() ?? 1.0));
  const scaledLineHeight = computed(() => {
    const lh = lineHeightVal();
    return lh !== undefined ? lh * (rt.fontScale?.() ?? 1.0) : undefined;
  });

  const fallbackCtrl: ReadOnlyFallbackController | null = textInputApi
    ? null
    : createReadOnlyFallbackController();
  let controllerId: number | null = textInputApi
    ? textInputApi.create({ readOnly: true, multiline: true })
    : fallbackCtrl!.id;

  s.onCleanup(() => {
    if (controllerId !== null) {
      const id = controllerId;
      controllerId = null;
      rt.textInputs.unregister(id);
      if (textInputApi) {
        textInputApi.destroy(id);
      } else if (fallbackCtrl) {
        fallbackCtrl.destroy();
      }
    }
  });

  function ctrlValue(): TextEditingValueSnapshot {
    if (textInputApi && controllerId !== null) return textInputApi.value(controllerId);
    return fallbackCtrl!.value();
  }

  function ctrlSetText(text: string): TextEditEffects {
    if (textInputApi && controllerId !== null) return textInputApi.setText(controllerId, text);
    return fallbackCtrl!.setText(text);
  }

  function ctrlApplyAction(action: string, payload?: unknown): TextEditEffects {
    if (textInputApi && controllerId !== null) {
      return payload !== undefined
        ? textInputApi.applyAction(controllerId, action, payload)
        : textInputApi.applyAction(controllerId, action);
    }
    return fallbackCtrl!.applyAction(action, payload);
  }

  function ctrlSelectPosition(
    offset: number,
    affinity: TextAffinity,
    extend: boolean,
  ): TextEditEffects {
    if (textInputApi && controllerId !== null) {
      return textInputApi.selectPosition(controllerId, offset, affinity, extend);
    }
    return fallbackCtrl!.selectPosition(offset, affinity, extend);
  }

  function ctrlSelectWord(start: number, end: number): TextEditEffects {
    if (textInputApi && controllerId !== null) {
      return textInputApi.selectWord(controllerId, start, end);
    }
    return fallbackCtrl!.selectWord(start, end);
  }

  function ctrlBeginSelectionDrag(offset: number, affinity: TextAffinity): TextEditEffects {
    if (textInputApi && controllerId !== null) {
      return textInputApi.beginSelectionDrag(controllerId, offset, affinity);
    }
    return fallbackCtrl!.beginSelectionDrag(offset, affinity);
  }

  function ctrlBeginWordSelectionDrag(start: number, end: number): TextEditEffects {
    if (textInputApi && controllerId !== null) {
      return textInputApi.beginWordSelectionDrag(controllerId, start, end);
    }
    return fallbackCtrl!.beginWordSelectionDrag(start, end);
  }

  function ctrlUpdateSelectionDrag(
    offset: number,
    affinity: TextAffinity,
    wordStart: number | null,
    wordEnd: number | null,
  ): TextEditEffects {
    if (textInputApi && controllerId !== null) {
      return textInputApi.updateSelectionDrag(controllerId, offset, affinity, wordStart, wordEnd);
    }
    return fallbackCtrl!.updateSelectionDrag(offset, affinity, wordStart, wordEnd);
  }

  function ctrlEndSelectionDrag(): TextEditEffects {
    if (textInputApi && controllerId !== null) {
      return textInputApi.endSelectionDrag(controllerId);
    }
    return fallbackCtrl!.endSelectionDrag();
  }

  function ctrlBeginHandleDrag(handle: TextInputHandleKind): TextEditEffects {
    if (textInputApi && controllerId !== null) {
      return textInputApi.beginHandleDrag(controllerId, handle);
    }
    return fallbackCtrl!.beginHandleDrag(handle);
  }

  function ctrlUpdateHandleDrag(offset: number, affinity: TextAffinity): TextEditEffects {
    if (textInputApi && controllerId !== null) {
      return textInputApi.updateHandleDrag(controllerId, offset, affinity);
    }
    return fallbackCtrl!.updateHandleDrag(offset, affinity);
  }

  function ctrlEndHandleDrag(): TextEditEffects {
    if (textInputApi && controllerId !== null) {
      return textInputApi.endHandleDrag(controllerId);
    }
    return fallbackCtrl!.endHandleDrag();
  }

  // Hydrate initial prose text before mount
  const initText = untrack(textVal);
  if (initText.length > 0) {
    ctrlSetText(initText);
  }

  const val = signal<TextEditingValueSnapshot>(ctrlValue());
  const pal = computed(() =>
    props.palette
      ? props.palette()
      : resolveWidgetPalette(rt, schemeVal(), rt.highContrast?.() ?? false),
  );
  const estimatedLineH = computed(() => {
    const slh = scaledLineHeight();
    return slh !== undefined && slh > 0 ? slh : Math.max(16, Math.round(scaledFontSize() * 1.35));
  });

  const handles = signal<TextInputHandleVisibility>(TextInputHandleVisibility.None);
  const menuOpen = signal(false);
  const activeMenuToken = signal(0);
  let localMenuSeq = 1000;
  const magnifierVisible = signal(false);
  const magnifierLocalX = signal(0);
  const magnifierLocalY = signal(0);
  const magnifierOffset = signal(0);
  const activeDevice = signal<TextInputDevice>(
    untrack(isCompactVal) ? TextInputDevice.Touch : TextInputDevice.Mouse,
  );
  const uiRevision = signal(0);

  const revisionSlot = textApi ? createSlot(s, SlotKind.Scalar, 1) : null;
  const hostNode = signal<NodeHandle | null>(null);
  let hostA11yToken: A11yToken | undefined = undefined;
  let paragraphId: number | null = null;
  let paragraphPic: ReactivePictureHandle | null = null;
  let selectionHighlightPic: PictureHandle | null = null;
  let selectionHighlightBounds: RectTuple | null = null;
  let selectionOverlayPic: PictureHandle | null = null;
  const fallbackPic = signal<PictureHandle | null>(null);
  let isHovered = false;

  function buildParagraphSpec(): ParagraphSpec {
    const fSize = scaledFontSize();
    const lHeight = scaledLineHeight();
    const lineHeightMultiplier =
      lHeight !== undefined && fSize > 0 ? Math.max(0.8, lHeight / fSize) : 1.35;
    const rawAlign = textAlignVal();
    const align: ParagraphAlign = rawAlign === TextAlign.Justify ? TextAlign.Left : rawAlign;
    const letterSpacingDp = letterSpacingVal() * fSize;
    const spec: ParagraphSpec = {
      text: textVal(),
      fontSize: fSize,
      color: colorVal(),
      fontFamily: fontFamilyVal(),
      weight: fontWeightVal(),
      lineHeight: lineHeightMultiplier,
      letterSpacing: letterSpacingDp,
      align,
      singleLine: false,
    };
    const mw = maxWidthVal();
    if (mw !== undefined) {
      spec.maxWidth = mw;
    }
    return spec;
  }

  function approxCharWidth(): number {
    return Math.max(6, fontSizeVal() * 0.56);
  }

  function queryCaretRect(
    offsetUtf16: number,
    affinity: TextAffinity = val().affinity,
  ): readonly [number, number, number, number] {
    if (textApi?.caretRect && paragraphId !== null) {
      const r = textApi.caretRect(paragraphId, Math.max(0, Math.trunc(offsetUtf16)), affinity);
      return [
        Number.isFinite(r[0]) ? r[0] : 0,
        Number.isFinite(r[1]) ? r[1] : 0,
        Number.isFinite(r[2]) && r[2] > 0 ? r[2] : 2,
        Number.isFinite(r[3]) && r[3] > 0 ? r[3] : estimatedLineH(),
      ];
    }
    const off = Math.max(0, Math.min(val().text.length, Math.trunc(offsetUtf16)));
    return [off * approxCharWidth(), 0, 2, estimatedLineH()];
  }

  function querySelectionRects(startUtf16: number, endUtf16: number): readonly RectTuple[] {
    const lo = Math.min(startUtf16, endUtf16);
    const hi = Math.max(startUtf16, endUtf16);
    if (lo >= hi || val().text.length === 0) return [];
    if (textApi?.selectionRects && paragraphId !== null) {
      return textApi.selectionRects(paragraphId, lo, hi);
    }
    const cw = approxCharWidth();
    return [[lo * cw, 0, hi * cw, estimatedLineH()]];
  }

  function querySelectionEndpoints(
    startUtf16: number,
    endUtf16: number,
  ): readonly [RectTuple, RectTuple] | null {
    const lo = Math.min(startUtf16, endUtf16);
    const hi = Math.max(startUtf16, endUtf16);
    if (lo >= hi || val().text.length === 0) return null;
    if (textApi?.selectionEndpoints && paragraphId !== null) {
      const eps = textApi.selectionEndpoints(paragraphId, lo, hi);
      if (eps) return eps;
    }
    const rects = querySelectionRects(lo, hi);
    if (rects.length > 0) {
      return [rects[0]!, rects[rects.length - 1]!];
    }
    return null;
  }

  function queryHitTestPosition(localX: number, localY: number): TextPosition {
    if (val().text.length === 0) {
      return { offset: 0, affinity: TextAffinity.Downstream };
    }
    if (textApi?.hitTestPosition && paragraphId !== null) {
      const pos = textApi.hitTestPosition(paragraphId, localX, localY);
      return {
        offset: Math.max(0, Math.min(val().text.length, Math.trunc(pos.offset))),
        affinity:
          pos.affinity === TextAffinity.Upstream ? TextAffinity.Upstream : TextAffinity.Downstream,
      };
    }
    if (textApi?.hitTest && paragraphId !== null) {
      return {
        offset: textApi.hitTest(paragraphId, localX, localY),
        affinity: TextAffinity.Downstream,
      };
    }
    const cw = approxCharWidth();
    return {
      offset: Math.max(0, Math.min(val().text.length, Math.round(localX / cw))),
      affinity: TextAffinity.Downstream,
    };
  }

  function queryWordBoundary(offsetUtf16: number): readonly [number, number] {
    const t = val().text;
    if (t.length === 0) return [0, 0];
    if (textApi?.wordBoundary && paragraphId !== null) {
      const wb = textApi.wordBoundary(paragraphId, Math.max(0, Math.trunc(offsetUtf16)));
      return [wb[0], wb[1]];
    }
    const isWord = (c: string) => /[A-Za-z0-9_\u4e00-\u9fff]/.test(c);
    const idx = Math.min(t.length - 1, Math.max(0, Math.trunc(offsetUtf16)));
    if (!isWord(t[idx]!)) return [idx, Math.min(t.length, idx + 1)];
    let s = idx;
    while (s > 0 && isWord(t[s - 1]!)) s--;
    let e = idx + 1;
    while (e < t.length && isWord(t[e]!)) e++;
    return [s, e];
  }

  function applyNodeVisualWith(
    underPic: PictureHandle | null,
    underBounds: RectTuple | null,
    overPic: PictureHandle | null,
    overBounds: RectTuple | null,
  ): void {
    const handle = hostNode();
    if (!handle || !textApi || !paragraphPic) return;

    engine().setVisual(
      handle,
      makeVisual({
        hit: HitMode.Auto,
        underlay:
          underPic && underBounds
            ? [
                pictureOp(underPic, {
                  bounds: envelopeBounds(underBounds),
                }),
              ]
            : undefined,
        content: [pictureOp(paragraphPic, { bounds: autoBounds() })],
        overlay:
          overPic && overBounds
            ? [pictureOp(overPic, { bounds: envelopeBounds(overBounds) })]
            : undefined,
      }),
    );
  }

  function rebuildSelectionPicturesAndVisual(): void {
    const v = val();
    const lo = Math.min(v.selectionBase, v.selectionExtent);
    const hi = Math.max(v.selectionBase, v.selectionExtent);

    const prevUnder = selectionHighlightPic;
    const prevOver = selectionOverlayPic;
    let nextUnder: PictureHandle | null = null;
    let nextUnderBounds: RectTuple | null = null;
    let nextOver: PictureHandle | null = null;
    let nextOverBounds: RectTuple | null = null;

    // P1-7: Stage replacement pictures & install visual BEFORE transferring ownership / deferring
    // previous handles so any recordPicture() or setVisual() failure rolls back cleanly!
    try {
      if (lo < hi && v.text.length > 0) {
        const rects = querySelectionRects(lo, hi);
        if (rects.length > 0) {
          const selColor: Color4f =
            schemeVal() === LimColorScheme.Dark
              ? [218 / 255, 165 / 255, 96 / 255, 0.34]
              : [182 / 255, 122 / 255, 42 / 255, 0.26];
          const underCmds: RuntimePictureCmd[] = [];
          let minL = Infinity;
          let minT = Infinity;
          let maxR = -Infinity;
          let maxB = -Infinity;

          for (let i = 0; i < rects.length; i++) {
            const r = rects[i]!;
            if (r[2] - r[0] > 0.25 && r[3] - r[1] > 0.25) {
              underCmds.push({
                op: PictureCmdOp.DrawRRect,
                rect: [r[0], r[1], r[2], r[3]],
                rx: 3,
                ry: 3,
                paint: { color: selColor, style: PaintStyle.Fill, antiAlias: true },
              });
              if (r[0] < minL) minL = r[0];
              if (r[1] < minT) minT = r[1];
              if (r[2] > maxR) maxR = r[2];
              if (r[3] > maxB) maxB = r[3];
            }
          }

          if (underCmds.length > 0 && Number.isFinite(minL)) {
            nextUnder = skia().recordPicture(underCmds);
            nextUnderBounds = [minL - 2, minT - 2, maxR + 2, maxB + 2];
          }

          if (handles() === TextInputHandleVisibility.Range) {
            const first = rects[0]!;
            const last = rects[rects.length - 1]!;
            const accent = pal().accent;
            const overCmds: RuntimePictureCmd[] = [
              {
                op: PictureCmdOp.DrawRRect,
                rect: [first[0] - 1, first[1], first[0] + 1, first[3]],
                rx: 1,
                ry: 1,
                paint: { color: accent, style: PaintStyle.Fill, antiAlias: true },
              },
              {
                op: PictureCmdOp.DrawRRect,
                rect: [last[2] - 1, last[1], last[2] + 1, last[3]],
                rx: 1,
                ry: 1,
                paint: { color: accent, style: PaintStyle.Fill, antiAlias: true },
              },
            ];
            nextOver = skia().recordPicture(overCmds);
            nextOverBounds = [
              Math.min(first[0], last[2]) - 3,
              Math.min(first[1], last[1]) - 2,
              Math.max(first[0], last[2]) + 3,
              Math.max(first[3], last[3]) + 2,
            ];
          }
        }
      }

      applyNodeVisualWith(nextUnder, nextUnderBounds, nextOver, nextOverBounds);
    } catch (err) {
      if (nextOver !== null) skia().destroyPicture(nextOver);
      if (nextUnder !== null) skia().destroyPicture(nextUnder);
      throw err;
    }

    selectionHighlightPic = nextUnder;
    selectionHighlightBounds = nextUnderBounds;
    selectionOverlayPic = nextOver;
    deferDisposePictures([prevUnder, prevOver]);
  }

  function getSelectedText(): string {
    const v = val();
    const lo = Math.min(v.selectionBase, v.selectionExtent);
    const hi = Math.max(v.selectionBase, v.selectionExtent);
    return lo < hi ? v.text.slice(lo, hi) : '';
  }

  function clampScreenRect(x: number, y: number, w: number, h: number): ScreenRect {
    const vpW = Math.max(1, viewport.width());
    const vpH = Math.max(1, viewport.height());
    const left = Math.max(0, Math.min(vpW - 1, x));
    const top = Math.max(0, Math.min(vpH - 1, y));
    const right = Math.max(left + 1, Math.min(vpW, x + Math.max(1, w)));
    const bottom = Math.max(top + 1, Math.min(vpH, y + Math.max(1, h)));
    return {
      x: left,
      y: top,
      width: Math.max(1, right - left),
      height: Math.max(1, bottom - top),
    };
  }

  function computeSelectionScreenRect(): ScreenRect {
    const v = val();
    const lo = Math.min(v.selectionBase, v.selectionExtent);
    const hi = Math.max(v.selectionBase, v.selectionExtent);

    let localLeft = 0;
    let localTop = 0;
    let localRight = 2;
    let localBottom = estimatedLineH();

    if (lo < hi && v.text.length > 0) {
      const rects = querySelectionRects(lo, hi);
      if (rects.length > 0) {
        let minL = Infinity;
        let minT = Infinity;
        let maxR = -Infinity;
        let maxB = -Infinity;
        for (let i = 0; i < rects.length; i++) {
          const r = rects[i]!;
          if (r[0] < minL) minL = r[0];
          if (r[1] < minT) minT = r[1];
          if (r[2] > maxR) maxR = r[2];
          if (r[3] > maxB) maxB = r[3];
        }
        localLeft = minL;
        localTop = minT;
        localRight = Math.max(minL + 2, maxR);
        localBottom = Math.max(minT + 14, maxB);
      }
    } else {
      const [cx, cy, cw, ch] = queryCaretRect(v.selectionExtent, v.affinity);
      localLeft = cx;
      localTop = cy;
      localRight = cx + Math.max(2, cw);
      localBottom = cy + Math.max(14, ch);
    }

    const tl = mapNodeLocalPointToScreen(hostNode(), rt.viewportId, localLeft, localTop, 0, 0);
    const br = mapNodeLocalPointToScreen(hostNode(), rt.viewportId, localRight, localBottom, 0, 0);
    return clampScreenRect(tl.x, tl.y, br.x - tl.x, br.y - tl.y);
  }

  function hideNativeMenu(): void {
    if (!menuOpen() && activeMenuToken() === 0) return;
    const token = activeMenuToken();
    menuOpen(false);
    activeMenuToken(0);
    hostIo()?.hideTextMenu?.(token);
    rt.textInputs.syncPublicFrom(delegate);
  }

  function showNativeMenu(anchorOverride?: ScreenRect): void {
    const v = val();
    const lo = Math.min(v.selectionBase, v.selectionExtent);
    const hi = Math.max(v.selectionBase, v.selectionExtent);
    const selectedText = lo < hi ? v.text.slice(lo, hi) : '';
    const hasSel = selectedText.length > 0;
    const hasTxt = v.text.length > 0;
    const isFull = hasTxt && lo === 0 && hi === v.text.length;

    const canCopy = hasSel;
    const canSelectAll = hasTxt && !isFull;
    const canShare = hasSel;
    const canProcessText = hasSel;

    if (!canCopy && !canSelectAll) {
      hideNativeMenu();
      return;
    }

    const rect = anchorOverride ?? computeSelectionScreenRect();
    const token =
      hostIo()?.showTextMenu?.({
        x: rect.x,
        y: rect.y,
        width: rect.width,
        height: rect.height,
        selectedText,
        editable: false,
        canCut: false,
        canCopy,
        canPaste: false,
        canSelectAll,
        canShare,
        canProcessText,
      }) ?? ++localMenuSeq;

    activeMenuToken(token);
    menuOpen(true);
    rt.textInputs.syncPublicFrom(delegate);
  }

  function syncVisualsAndRegistry(): void {
    val(ctrlValue());
    uiRevision(uiRevision() + 1);
    rebuildSelectionPicturesAndVisual();
    rt.textInputs.syncPublicFrom(delegate);
  }

  function clearSelection(): void {
    hideNativeMenu();
    handles(TextInputHandleVisibility.None);
    magnifierVisible(false);
    if (val().selectionBase !== val().selectionExtent) {
      ctrlApplyAction(TextEditAction.CollapseSelection, { toEnd: true });
    }
    syncVisualsAndRegistry();
  }

  function updateMagnifierState(localX: number, localY: number, offsetUtf16: number): void {
    magnifierLocalX(Math.max(0, localX));
    magnifierLocalY(Math.max(0, localY));
    magnifierOffset(offsetUtf16);
  }

  function getPublicState(): PublicImeState {
    const v = val();
    return {
      imeSelectionBase: v.selectionBase,
      imeSelectionExtent: v.selectionExtent,
      imeComposingStart: null,
      imeComposingEnd: null,
      imeToolbarVisible: menuOpen(),
      activeTextMenuToken: activeMenuToken(),
      selectableSelectionText: getSelectedText(),
      imeHandles: handles(),
      imeCaretVisible: false,
      imeScrollX: 0,
    };
  }

  function executeReadOnlyAction(action: string): boolean {
    if (action === TextEditAction.Copy) {
      const selected = getSelectedText();
      if (selected.length === 0) return false;
      const fx = ctrlApplyAction(TextEditAction.Copy);
      const textToCopy = fx.clipboardWrite ?? selected;
      hostIo()?.writeClipboard?.(textToCopy);
      hideNativeMenu();
      syncVisualsAndRegistry();
      return true;
    }
    if (action === TextEditAction.SelectAll) {
      if (val().text.length === 0) return false;
      ctrlApplyAction(TextEditAction.SelectAll);
      val(ctrlValue());
      if (activeDevice() !== TextInputDevice.Mouse) {
        handles(TextInputHandleVisibility.Range);
        syncVisualsAndRegistry();
        showNativeMenu();
      } else {
        hideNativeMenu();
        syncVisualsAndRegistry();
      }
      return true;
    }
    if (action === TextEditAction.Cancel || action === TextEditAction.CollapseSelection) {
      clearSelection();
      return true;
    }
    return false;
  }

  function handleTextMenuEvent(event: NativeTextMenuEvent): boolean {
    if (event.token !== 0 && activeMenuToken() !== 0 && event.token !== activeMenuToken()) {
      return false;
    }
    if (event.type === TextMenuEventType.Dismissed) {
      if (event.token === 0 || event.token === activeMenuToken()) {
        menuOpen(false);
        activeMenuToken(0);
        rt.textInputs.syncPublicFrom(delegate);
        return true;
      }
      return false;
    }
    if (event.type === TextMenuEventType.ReplaceSelection) {
      return false;
    }
    if (event.type === TextMenuEventType.Action) {
      if (event.action === TextMenuAction.Copy || event.action === TextMenuAction.SelectAll) {
        return executeReadOnlyAction(event.action);
      }
      return false;
    }
    return false;
  }

  const delegate: TextInputDelegate = {
    get id() {
      return controllerId ?? -1;
    },
    get readOnly() {
      return true;
    },
    getNodeHandle() {
      return null;
    },
    isFocused() {
      return (
        val().selectionBase !== val().selectionExtent ||
        handles() !== TextInputHandleVisibility.None ||
        menuOpen()
      );
    },
    getPublicState,
    getSelectedText,
    clearSelection,
    handleTextMenuEvent,
    handleImeState(_payload: ImeStatePayload): boolean {
      return false;
    },
    handleTextEditAction(action: string): boolean {
      return executeReadOnlyAction(action);
    },
    handleCaretBlink(): void {},
    handleAutoScrollTick(): boolean {
      return false;
    },
  };

  rt.textInputs.register(delegate);

  function onSelectionGesture(ev: SelectionGestureEvent): void {
    activeDevice(ev.device);
    if (ev.type === SelectionGestureType.Cancel) {
      magnifierVisible(false);
      ctrlEndSelectionDrag();
      syncVisualsAndRegistry();
      return;
    }
    // V2.7 Priority 5: Claim active interaction delegate ONLY on gesture-initiation events —
    // NEVER on late `dragUpdate`/`dragEnd`/`longPressMove`/`longPressEnd`/`panUpdate` completions!
    if (
      controllerId !== null &&
      (ev.type === SelectionGestureType.TapDown ||
        ev.type === SelectionGestureType.TapUp ||
        ev.type === SelectionGestureType.DragStart ||
        ev.type === SelectionGestureType.SecondaryClick ||
        ev.type === SelectionGestureType.LongPressStart ||
        ev.type === SelectionGestureType.PanStart)
    ) {
      rt.textInputs.setActive(controllerId);
    }

    // --- Desktop Mouse ---
    if (ev.device === TextInputDevice.Mouse) {
      if (ev.type === SelectionGestureType.TapDown) {
        if (controllerId !== null) {
          rt.textInputs.clearReadOnlySelections(controllerId);
        }
        handles(TextInputHandleVisibility.None);
        hideNativeMenu();
        magnifierVisible(false);
        const pos = queryHitTestPosition(ev.localX, ev.localY);
        if (ev.tapCount >= 3) {
          ctrlApplyAction(TextEditAction.SelectAll);
          syncVisualsAndRegistry();
        } else if (ev.tapCount === 2) {
          const wb = queryWordBoundary(pos.offset);
          ctrlSelectWord(wb[0], wb[1]);
          syncVisualsAndRegistry();
        } else if (ev.shift) {
          ctrlSelectPosition(pos.offset, pos.affinity, true);
          syncVisualsAndRegistry();
        } else {
          ctrlSelectPosition(pos.offset, pos.affinity, false);
          clearSelection();
        }
        return;
      }

      if (ev.type === SelectionGestureType.DragStart) {
        if (controllerId !== null) {
          rt.textInputs.clearReadOnlySelections(controllerId);
        }
        handles(TextInputHandleVisibility.None);
        hideNativeMenu();
        magnifierVisible(false);
        const pos = queryHitTestPosition(ev.localX, ev.localY);
        if (ev.tapCount === 2) {
          const wb = queryWordBoundary(pos.offset);
          ctrlBeginWordSelectionDrag(wb[0], wb[1]);
        } else {
          ctrlBeginSelectionDrag(pos.offset, pos.affinity);
        }
        syncVisualsAndRegistry();
        return;
      }

      if (ev.type === SelectionGestureType.DragUpdate) {
        const pos = queryHitTestPosition(ev.localX, ev.localY);
        const wb = queryWordBoundary(pos.offset);
        ctrlUpdateSelectionDrag(pos.offset, pos.affinity, wb[0], wb[1]);
        syncVisualsAndRegistry();
        return;
      }

      if (ev.type === SelectionGestureType.DragEnd) {
        ctrlEndSelectionDrag();
        handles(TextInputHandleVisibility.None);
        syncVisualsAndRegistry();
        return;
      }

      if (ev.type === SelectionGestureType.SecondaryClick) {
        if (controllerId !== null) {
          rt.textInputs.clearReadOnlySelections(controllerId);
        }
        handles(TextInputHandleVisibility.None);
        magnifierVisible(false);
        if (val().selectionBase !== val().selectionExtent) {
          showNativeMenu();
        } else {
          const clickPt = mapNodeLocalPointToScreen(
            hostNode(),
            rt.viewportId,
            ev.localX,
            ev.localY,
            0,
            0,
          );
          showNativeMenu(clampScreenRect(clickPt.x, clickPt.y, 2, estimatedLineH()));
        }
        return;
      }
      return;
    }

    // --- Mobile Touch / Stylus ---
    if (ev.type === SelectionGestureType.LongPressStart) {
      if (controllerId !== null) {
        rt.textInputs.clearReadOnlySelections(controllerId);
      }
      const pos = queryHitTestPosition(ev.localX, ev.localY);
      const wb = queryWordBoundary(pos.offset);
      ctrlBeginWordSelectionDrag(wb[0], wb[1]);
      handles(
        val().text.length > 0 ? TextInputHandleVisibility.Range : TextInputHandleVisibility.None,
      );
      hideNativeMenu();
      magnifierVisible(val().text.length > 0);
      updateMagnifierState(ev.localX, ev.localY, pos.offset);
      hostIo()?.hapticImpact?.(HapticStyle.Light);
      syncVisualsAndRegistry();
      return;
    }

    if (ev.type === SelectionGestureType.LongPressMove) {
      const pos = queryHitTestPosition(ev.localX, ev.localY);
      const wb = queryWordBoundary(pos.offset);
      ctrlUpdateSelectionDrag(pos.offset, pos.affinity, wb[0], wb[1]);
      hideNativeMenu();
      magnifierVisible(val().text.length > 0);
      updateMagnifierState(ev.localX, ev.localY, pos.offset);
      syncVisualsAndRegistry();
      return;
    }

    if (ev.type === SelectionGestureType.LongPressEnd) {
      ctrlEndSelectionDrag();
      val(ctrlValue());
      magnifierVisible(false);
      const hasSel = val().selectionBase !== val().selectionExtent;
      handles(hasSel ? TextInputHandleVisibility.Range : TextInputHandleVisibility.None);
      syncVisualsAndRegistry();
      if (hasSel) {
        showNativeMenu();
      } else {
        hideNativeMenu();
      }
      return;
    }

    if (ev.type === SelectionGestureType.TapUp) {
      if (
        val().selectionBase !== val().selectionExtent ||
        handles() !== TextInputHandleVisibility.None ||
        menuOpen()
      ) {
        clearSelection();
      }
    }
  }

  function onHandleDragStart(kind: TextInputHandleKind): void {
    hideNativeMenu();
    const lo = Math.min(val().selectionBase, val().selectionExtent);
    const hi = Math.max(val().selectionBase, val().selectionExtent);
    const activeOff =
      kind === TextInputHandleKind.Start
        ? lo
        : kind === TextInputHandleKind.End
          ? hi
          : val().selectionExtent;
    const [cx, cy, _cw, ch] = queryCaretRect(activeOff, val().affinity);
    magnifierVisible(val().text.length > 0);
    updateMagnifierState(cx, cy + ch * 0.5, activeOff);
    hostIo()?.hapticImpact?.(HapticStyle.Selection);
    ctrlBeginHandleDrag(kind);
    syncVisualsAndRegistry();
  }

  function onHandleDragMove(payload: HandleDragMovePayload): void {
    const probeY = Math.max(0, payload.localY - 16 - estimatedLineH() * 0.5);
    const pos = queryHitTestPosition(payload.localX, probeY);
    ctrlUpdateHandleDrag(pos.offset, pos.affinity);
    magnifierVisible(val().text.length > 0);
    updateMagnifierState(payload.localX, probeY, pos.offset);
    syncVisualsAndRegistry();
  }

  function onHandleDragEnd(_kind: TextInputHandleKind): void {
    magnifierVisible(false);
    ctrlEndHandleDrag();
    val(ctrlValue());
    const hasSel = val().selectionBase !== val().selectionExtent;
    handles(hasSel ? TextInputHandleVisibility.Range : TextInputHandleVisibility.None);
    syncVisualsAndRegistry();
    if (hasSel) {
      showNativeMenu();
    } else {
      hideNativeMenu();
    }
  }

  function onHandleDragCancel(_kind: TextInputHandleKind): void {
    magnifierVisible(false);
    ctrlEndHandleDrag();
    syncVisualsAndRegistry();
  }

  const hoverInteractive = useInteractive(s, rt.interactions, {
    trackPress: false,
    trackHover: true,
  });

  watch(
    s,
    () => hoverInteractive.hovered(),
    (inside) => {
      isHovered = inside;
      hostIo()?.setCursor?.(inside ? HostCursorKind.IBeam : HostCursorKind.Default);
    },
  );

  function syncProseA11y(): void {
    const handle = hostNode();
    if (!handle) return;
    const text = val().text;
    const anchorOffset = utf16ToUtf8Offset(text, val().selectionBase);
    const focusOffset = utf16ToUtf8Offset(text, val().selectionExtent);
    setA11yNode(
      handle,
      {
        role: A11yRole.Paragraph,
        label: text,
        value: text,
        readOnly: true,
        actions: [A11yAction.Focus, A11yAction.SetTextSelection],
        textRuns: [{ text }],
        textSelection: {
          anchorRun: 0,
          anchorOffset,
          focusRun: 0,
          focusOffset,
        },
      },
      {
        onSetTextSelection: ({ anchorOffset: aBytes, focusOffset: fBytes }) => {
          const a16 = utf8ToUtf16Offset(val().text, aBytes);
          const f16 = utf8ToUtf16Offset(val().text, fBytes);
          ctrlSelectPosition(a16, TextAffinity.Downstream, false);
          ctrlSelectPosition(f16, TextAffinity.Downstream, true);
          syncVisualsAndRegistry();
        },
      },
      hostA11yToken,
    );
  }

  const attachSelectableNode: NodeAttachment = (handle: NodeHandle) => {
    const token = claimA11yToken(handle);
    hostNode(handle);
    hostA11yToken = token;
    const unregisterGesture = rt.interactions.registerSelectionGestureScoped(
      handle,
      onSelectionGesture,
    );
    hostIo()?.registerTextSelectionTarget?.(handle, false);

    if (textApi && revisionSlot) {
      const res = textApi.bindParagraph(handle, buildParagraphSpec(), revisionSlot.handle);
      paragraphId = res.id;
      paragraphPic = res.picture;
      rebuildSelectionPicturesAndVisual();
    }
    syncProseA11y();
    uiRevision(uiRevision() + 1);

    return () => {
      removeA11yNode(handle, token);
      hideNativeMenu();
      hostIo()?.unregisterTextSelectionTarget?.(handle);
      unregisterGesture();
      if (textApi) {
        if (engine().containsNode(handle)) {
          engine().setVisual(handle, {});
        }
        if (paragraphId !== null) {
          const pid = paragraphId;
          paragraphId = null;
          textApi.destroyParagraph(pid, handle);
        }
      }
      if (paragraphPic !== null) {
        const prev = paragraphPic;
        paragraphPic = null;
        deferDisposePictures([prev]);
      }
      if (hostNode() === handle) {
        hostNode(null);
      }
      if (hostA11yToken === token) {
        hostA11yToken = undefined;
      }
    };
  };

  const nodeAttach: readonly NodeAttachment[] = [hoverInteractive.attach, attachSelectableNode];

  function rebuildFallbackPicture(): void {
    if (textApi) return;
    const prev = fallbackPic();
    const cmds: RuntimePictureCmd[] = [
      {
        op: PictureCmdOp.DrawText,
        text: textVal(),
        x: 0,
        y: 0,
        fontSize: fontSizeVal(),
        color: colorVal(),
        maxWidth: maxWidthVal() ?? 600,
        fontFamily: fontFamilyVal(),
      },
    ];
    fallbackPic(skia().recordPicture(cmds));
    deferDisposePictures([prev]);
  }

  if (!textApi) {
    untrack(rebuildFallbackPicture);
  }

  const selectionAnchors = computed<{
    caret: SelectionAnchorPoint;
    start: SelectionAnchorPoint;
    end: SelectionAnchorPoint;
  }>(() => {
    const v = val();
    const _rev = v.revision + uiRevision();

    const [cx, cy, _cw, ch] = queryCaretRect(v.selectionExtent, v.affinity);
    const caret: SelectionAnchorPoint = {
      x: cx,
      y: cy,
      height: Math.max(14, ch),
    };

    const lo = Math.min(v.selectionBase, v.selectionExtent);
    const hi = Math.max(v.selectionBase, v.selectionExtent);
    if (lo < hi) {
      const eps = querySelectionEndpoints(lo, hi);
      if (eps) {
        const [first, last] = eps;
        return {
          caret,
          start: {
            x: first[0],
            y: first[1],
            height: Math.max(14, first[3] - first[1]),
          },
          end: {
            x: last[2],
            y: last[1],
            height: Math.max(14, last[3] - last[1]),
          },
        };
      }
    }
    return { caret, start: caret, end: caret };
  });

  const overlayRevision = computed(() => val().revision + uiRevision() + scrollRevisionVal());

  const effectiveStyle = computed<TaffyStyle>(() => {
    const t = taffy();
    const s = t.Style.default();
    s.flexShrink = 1;
    s.minSize.width = t.Dimension.length(0);
    const mw = maxWidthVal();
    if (mw !== undefined) {
      s.maxSize.width = t.Dimension.length(mw);
    }
    return s;
  });

  const fallbackVisual = computed(() => {
    // P2-3: Subscribe fallback visual to `uiRevision()` & `val().revision` so selection highlight
    // picture updates trigger visual recomputation in fallback (non-`__lim_text`) mode!
    const _rev = uiRevision() + val().revision;
    const fb = fallbackPic();
    if (textApi || fb === null) return undefined;
    const maxW = maxWidthVal() ?? 600;
    const txt = textVal();
    const fs = fontSizeVal();
    const approxW = Math.min(maxW, Math.max(24, txt.length * fs * 0.62));
    const approxH =
      estimatedLineH() * Math.max(1, Math.ceil((txt.length * fs * 0.56) / Math.max(1, maxW)));
    return makeVisual({
      hit: HitMode.Auto,
      underlay:
        selectionHighlightPic && selectionHighlightBounds
          ? [
              pictureOp(selectionHighlightPic, {
                bounds: envelopeBounds(selectionHighlightBounds),
              }),
            ]
          : undefined,
      content: [
        pictureOp(fb, {
          bounds: envelopeBounds([0, 0, approxW + 8, approxH + 8]),
        }),
      ],
    });
  });

  watch(s, textVal, (next) => {
    if (next !== val().text) {
      hideNativeMenu();
      handles(TextInputHandleVisibility.None);
      magnifierVisible(false);
      ctrlSetText(next);
      val(ctrlValue());
    }
  });

  watch(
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
        fontWeightVal(),
        scaledLineHeight(),
        letterSpacingVal(),
        textAlignVal(),
        maxWidthVal(),
        schemeVal(),
      ] as const;
    },
    () => {
      const node = hostNode();
      if (textApi && paragraphId !== null && node !== null && revisionSlot) {
        const res = textApi.updateParagraph(
          paragraphId,
          node,
          buildParagraphSpec(),
          revisionSlot.handle,
        );
        skia().destroyPicture(res.picture);
        rebuildSelectionPicturesAndVisual();
      } else if (!textApi) {
        rebuildFallbackPicture();
        rebuildSelectionPicturesAndVisual();
      }
    },
    { equals: shallowArrayEqual },
  );

  watch(s, scrollRevisionVal, () => {
    if (
      val().selectionBase !== val().selectionExtent ||
      handles() !== TextInputHandleVisibility.None ||
      menuOpen()
    ) {
      uiRevision(uiRevision() + 1);
      if (menuOpen()) {
        hideNativeMenu();
      }
    }
  });

  watch(
    s,
    () => [val().text, val().selectionBase, val().selectionExtent] as const,
    () => syncProseA11y(),
    { equals: shallowArrayEqual },
  );

  s.onCleanup(() => {
    hideNativeMenu();
    if (controllerId !== null) {
      rt.textInputs.unregister(controllerId);
    }
    if (isHovered) {
      isHovered = false;
      hostIo()?.setCursor?.(HostCursorKind.Default);
    }
    const node = hostNode();
    if (node) {
      removeA11yNode(node, hostA11yToken);
      hostA11yToken = undefined;
      hostIo()?.unregisterTextSelectionTarget?.(node);
      rt.interactions.unregisterAll(node);
      if (textApi) {
        if (engine().containsNode(node)) {
          engine().setVisual(node, {});
        }
        if (paragraphId !== null) {
          const pid = paragraphId;
          paragraphId = null;
          textApi.destroyParagraph(pid, node);
        }
      }
      hostNode(null);
    }
    if (textInputApi && controllerId !== null) {
      const id = controllerId;
      controllerId = null;
      textInputApi.destroy(id);
    } else if (fallbackCtrl && controllerId !== null) {
      controllerId = null;
      fallbackCtrl.destroy();
    }
    const toDispose = [paragraphPic, selectionHighlightPic, selectionOverlayPic, fallbackPic()];
    paragraphPic = null;
    selectionHighlightPic = null;
    selectionOverlayPic = null;
    fallbackPic(null);
    deferDisposePictures(toDispose);
  });

  return Fragment([
    textApi
      ? LimNode({
          style: effectiveStyle,
          attach: nodeAttach,
        })
      : LimNode({
          style: effectiveStyle,
          visual: fallbackVisual,
          attach: nodeAttach,
        }),
    LimSelectionOverlay(s, {
      anchorNode: hostNode,
      caretAnchor: () => selectionAnchors().caret,
      startAnchor: () => selectionAnchors().start,
      endAnchor: () => selectionAnchors().end,
      handles,
      magnifierVisible,
      magnifierLocalX,
      magnifierLocalY,
      magnifierText: () => val().text,
      magnifierOffset,
      fontSize: fontSizeVal,
      fontFamily: fontFamilyVal,
      colorScheme: schemeVal,
      palette: pal,
      zIndex: props.overlayZIndex,
      revision: overlayRevision,
      onHandleDragStart,
      onHandleDragMove,
      onHandleDragEnd,
      onHandleDragCancel,
    }),
  ]);
}
