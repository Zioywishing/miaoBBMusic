/**
 * Thin Flutter-Aligned Native Text Input / Selectable Text Skin (`components/LimTextInput.ts`).
 *
 * Strictly zero HTML/DOM/CSS. Follows true Flutter separation of concerns:
 * - Pure editing, selection, handle-drag, and horizontal scroll state lives in `__lim_text_input`
 *   (`TextEditingController`, supporting both editable and `readOnly: true` selectable text).
 * - Text shaping, `TextAffinity`-aware `hitTestPosition`, `caretRect`, and `selectionEndpoints`
 *   come from `__lim_text` (`SkParagraph`).
 * - Semantic selection gestures (`tapDown`, `tapUp`, `dragStart/Update/End`, `longPressStart/Move/End`,
 *   `panStart/Update/End`, `secondaryClick`, `cancel`) arrive from Rust's `lim-gestures` arena via
 *   `rt.interactions.registerSelectionGesture(node, ...)`.
 * - Selection chrome (teardrop handles & Mobile Drag Magnifier Loupe Pill) lives in reusable
 *   `LimSelectionOverlay` anchored via live `SpatialSnapshot`.
 * - Context menus (Cut/Copy/Paste/Select All/Share/ProcessText/Look Up) are handed off strictly
 *   to the native OS context menu via `__lim_host_io.{showTextMenu,updateTextMenuAnchor,hideTextMenu}`.
 * - Platform IME lifecycle (`openIme` / `syncIme` / `closeIme` / `setImeCaretRect`) is driven
 *   explicitly through `__lim_host_io` with ZERO echo loops.
 */

import {
  ClipScope,
  HitMode,
  PaintStyle,
  PictureCmdOp,
  SlotKind,
  StrokeCap,
  engine,
  skia,
  taffy,
} from '@lim/ui-core';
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
  Show,
  batch,
  computed,
  createSlot,
  deferDisposePicture,
  deferDisposePictures,
  fixed,
  readProp,
  readPropOr,
  shallowArrayEqual,
  signal,
  untrack,
  watch,
} from '@lim/signals-runtime';
import type { Accessor, LimChild, NodeAttachment, Prop, Scope } from '@lim/signals-runtime';
import { claimA11yToken, removeA11yNode, setA11yFocus, setA11yNode } from './useA11y';
import type { A11yToken } from './useA11y';
import { useInteractive } from './useInteractive';
import {
  A11yAction,
  A11yRole,
  HapticStyle,
  HostCursorKind,
  ImeActionKind,
  TextAffinity,
  TextAlign,
  TextInputDevice,
  TextInputHandleKind,
  TextInputHandleVisibility,
  envelopeBounds,
  hostIo,
  hostText,
  hostTextInput,
  makeVisual,
  pictureOp,
  rectShape,
  widgetAbsBox,
} from './host';
import type {
  LimTextInputGlobal,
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
import { LimText } from './LimText';

export type LimTextInputA11yRole = A11yRole.TextInput | A11yRole.SearchInput;

export interface LimTextInputProps {
  readonly modelValue: Accessor<string>;
  readonly placeholder?: Prop<string | undefined> | undefined;
  readonly focused: Accessor<boolean>;
  readonly viewportWidth: Accessor<number>;
  readonly height: Accessor<number>;
  readonly fontSize: Prop<number>;
  readonly colorScheme?: Accessor<LimColorScheme> | undefined;
  readonly palette?: Accessor<LimWidgetPalette> | undefined;
  readonly isCompact: Accessor<boolean>;
  readonly fontFamily?: Prop<string | undefined> | undefined;
  readonly readOnly?: Prop<boolean | undefined> | undefined;
  readonly imeAction?: Prop<ImeActionKind | undefined> | undefined;
  readonly overlayZIndex?: Prop<number | undefined> | undefined;
  /** Optional fallback screen origin used ONLY in headless mock tests lacking SpatialSnapshot. */
  readonly originX?: Prop<number | undefined> | undefined;
  readonly originY?: Prop<number | undefined> | undefined;
  readonly a11yLabel?: Prop<string | undefined> | undefined;
  readonly a11yRole?: Prop<LimTextInputA11yRole | undefined> | undefined;
  readonly onUpdateModelValue?: ((value: string) => void) | undefined;
  readonly onSubmit?: (() => void) | undefined;
  readonly onFocus?: (() => void) | undefined;
  readonly onBlur?: (() => void) | undefined;
}

// ---------------------------------------------------------------------------
// Minimal Pure-JS Fallback Controller (ONLY when `__lim_text_input` is absent)
// ---------------------------------------------------------------------------

enum FallbackSelDragKind {
  Char = 'char',
  Word = 'word',
}

enum FallbackHandleDragKind {
  Caret = 'caret',
  Range = 'range',
}

let fallbackIdSeq = -1;

const EMPTY_EFFECTS: TextEditEffects = {
  textChanged: false,
  selectionChanged: false,
  composingChanged: false,
  syncToIme: false,
  clipboardWrite: null,
  requestPaste: false,
};

interface FallbackController {
  readonly id: number;
  value(): TextEditingValueSnapshot;
  setText(text: string): TextEditEffects;
  applyImeValue(
    text: string,
    base: number,
    extent: number,
    affinity: TextAffinity,
    compStart: number | null,
    compEnd: number | null,
  ): TextEditEffects;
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
  clampViewportScroll(
    viewportW: number,
    contentW: number,
    caretX: number,
    caretW: number,
  ): { changed: boolean; scrollX: number };
  panViewportScroll(
    deltaX: number,
    viewportW: number,
    contentW: number,
  ): { changed: boolean; scrollX: number };
  autoScrollVelocity(localX: number, viewportW: number): number;
  stepAutoScroll(
    dtSecs: number,
    velocity: number,
    viewportW: number,
    contentW: number,
  ): { changed: boolean; scrollX: number };
  destroy(): void;
}

function fallbackAutoScrollVelocity(localX: number, viewportW: number): number {
  const edge = Math.min(14, viewportW * 0.25);
  if (viewportW <= 0 || edge <= 0) return 0;
  if (localX < edge) {
    const ratio = Math.min(1, (edge - localX) / edge);
    return -(60 + 260 * ratio);
  }
  if (localX > viewportW - edge) {
    const ratio = Math.min(1, (localX - (viewportW - edge)) / edge);
    return 60 + 260 * ratio;
  }
  return 0;
}

function createFallbackController(readOnly: boolean): FallbackController {
  const id = fallbackIdSeq--;
  let text = '';
  let selectionBase = 0;
  let selectionExtent = 0;
  let affinity: TextAffinity = TextAffinity.Downstream;
  let composingStart: number | null = null;
  let composingEnd: number | null = null;
  let scrollX = 0;
  let revision = 0;
  let selDragMode:
    | { kind: FallbackSelDragKind.Char; anchor: number }
    | { kind: FallbackSelDragKind.Word; start: number; end: number }
    | null = null;
  let handleDragMode:
    | { kind: FallbackHandleDragKind.Caret }
    | { kind: FallbackHandleDragKind.Range; fixedAnchor: number }
    | null = null;

  const clamp = (v: number) => Math.max(0, Math.min(text.length, Math.trunc(v)));
  const snap = (): TextEditingValueSnapshot => ({
    text,
    selectionBase,
    selectionExtent,
    affinity,
    composingStart,
    composingEnd,
    scrollX,
    canUndo: false,
    canRedo: false,
    revision,
  });

  return {
    id,
    value: snap,
    setText(next) {
      const sanitized = next.replace(/[\r\n]/g, '');
      if (
        sanitized === text &&
        composingStart === null &&
        selectionBase === text.length &&
        selectionExtent === text.length
      ) {
        return EMPTY_EFFECTS;
      }
      text = sanitized;
      composingStart = null;
      composingEnd = null;
      selectionBase = text.length;
      selectionExtent = text.length;
      affinity = TextAffinity.Downstream;
      selDragMode = null;
      handleDragMode = null;
      revision++;
      return {
        ...EMPTY_EFFECTS,
        textChanged: true,
        selectionChanged: true,
        syncToIme: !readOnly,
      };
    },
    applyImeValue(nextText, base, extent, nextAff, cStart, cEnd) {
      if (readOnly) return EMPTY_EFFECTS;
      const sanitized = nextText.replace(/[\r\n]/g, '');
      const modified = sanitized !== nextText;
      const textChanged = sanitized !== text;
      text = sanitized;
      selectionBase = clamp(base);
      selectionExtent = clamp(extent);
      affinity = nextAff;
      composingStart = cStart === null ? null : clamp(cStart);
      composingEnd = cEnd === null ? null : clamp(cEnd);
      revision++;
      return {
        ...EMPTY_EFFECTS,
        textChanged,
        selectionChanged: true,
        composingChanged: true,
        syncToIme: modified,
      };
    },
    applyAction(action, payload) {
      const lo = Math.min(selectionBase, selectionExtent);
      const hi = Math.max(selectionBase, selectionExtent);
      if (action === TextEditAction.InsertText || action === TextEditAction.Paste) {
        if (readOnly) return EMPTY_EFFECTS;
        const ins = (typeof payload === 'string' ? payload : '').replace(/[\r\n]/g, '');
        text = text.slice(0, lo) + ins + text.slice(hi);
        selectionBase = lo + ins.length;
        selectionExtent = selectionBase;
        composingStart = null;
        composingEnd = null;
        revision++;
        return { ...EMPTY_EFFECTS, textChanged: true, selectionChanged: true, syncToIme: true };
      }
      if (action === TextEditAction.DeleteBackward) {
        if (readOnly) return EMPTY_EFFECTS;
        if (lo < hi) {
          text = text.slice(0, lo) + text.slice(hi);
          selectionBase = lo;
          selectionExtent = lo;
        } else if (lo > 0) {
          text = text.slice(0, lo - 1) + text.slice(lo);
          selectionBase = lo - 1;
          selectionExtent = lo - 1;
        }
        revision++;
        return { ...EMPTY_EFFECTS, textChanged: true, selectionChanged: true, syncToIme: true };
      }
      if (action === TextEditAction.SelectAll) {
        selectionBase = 0;
        selectionExtent = text.length;
        revision++;
        return { ...EMPTY_EFFECTS, selectionChanged: true, syncToIme: !readOnly };
      }
      if (action === TextEditAction.CollapseSelection) {
        const toEnd =
          typeof payload === 'boolean'
            ? payload
            : Boolean(
                payload && typeof payload === 'object' && (payload as { toEnd?: boolean }).toEnd,
              );
        const target = toEnd ? hi : lo;
        selectionBase = target;
        selectionExtent = target;
        revision++;
        return { ...EMPTY_EFFECTS, selectionChanged: true, syncToIme: !readOnly };
      }
      if (action === TextEditAction.Copy) {
        if (lo === hi) return EMPTY_EFFECTS;
        return { ...EMPTY_EFFECTS, clipboardWrite: text.slice(lo, hi) };
      }
      if (action === TextEditAction.Cut) {
        if (readOnly || lo === hi) return EMPTY_EFFECTS;
        const copied = text.slice(lo, hi);
        text = text.slice(0, lo) + text.slice(hi);
        selectionBase = lo;
        selectionExtent = lo;
        revision++;
        return {
          ...EMPTY_EFFECTS,
          textChanged: true,
          selectionChanged: true,
          syncToIme: true,
          clipboardWrite: copied,
        };
      }
      return EMPTY_EFFECTS;
    },
    selectPosition(offset, nextAff, extend) {
      selDragMode = null;
      handleDragMode = null;
      const off = clamp(offset);
      selectionBase = extend ? selectionBase : off;
      selectionExtent = off;
      affinity = nextAff;
      composingStart = null;
      composingEnd = null;
      revision++;
      return { ...EMPTY_EFFECTS, selectionChanged: true, syncToIme: !readOnly };
    },
    selectWord(start, end) {
      selDragMode = null;
      handleDragMode = null;
      selectionBase = clamp(start);
      selectionExtent = clamp(end);
      affinity = TextAffinity.Downstream;
      composingStart = null;
      composingEnd = null;
      revision++;
      return { ...EMPTY_EFFECTS, selectionChanged: true, syncToIme: !readOnly };
    },
    beginSelectionDrag(offset, nextAff) {
      handleDragMode = null;
      const off = clamp(offset);
      selDragMode = { kind: FallbackSelDragKind.Char, anchor: off };
      selectionBase = off;
      selectionExtent = off;
      affinity = nextAff;
      revision++;
      return { ...EMPTY_EFFECTS, selectionChanged: true, syncToIme: !readOnly };
    },
    beginWordSelectionDrag(start, end) {
      handleDragMode = null;
      const st = clamp(start);
      const en = clamp(end);
      selDragMode = { kind: FallbackSelDragKind.Word, start: st, end: en };
      selectionBase = st;
      selectionExtent = en;
      affinity = TextAffinity.Downstream;
      revision++;
      return { ...EMPTY_EFFECTS, selectionChanged: true, syncToIme: !readOnly };
    },
    updateSelectionDrag(offset, nextAff, ws, we) {
      if (!selDragMode) return EMPTY_EFFECTS;
      const off = clamp(offset);
      affinity = nextAff;
      if (selDragMode.kind === FallbackSelDragKind.Char) {
        selectionBase = selDragMode.anchor;
        selectionExtent = off;
      } else {
        const ts = ws !== null ? clamp(ws) : off;
        const te = we !== null ? clamp(we) : off;
        if (ts < selDragMode.start && te <= selDragMode.end) {
          selectionBase = selDragMode.end;
          selectionExtent = ts;
        } else if (te > selDragMode.end && ts >= selDragMode.start) {
          selectionBase = selDragMode.start;
          selectionExtent = te;
        } else {
          selectionBase = Math.min(selDragMode.start, ts);
          selectionExtent = Math.max(selDragMode.end, te);
        }
      }
      revision++;
      return { ...EMPTY_EFFECTS, selectionChanged: true, syncToIme: !readOnly };
    },
    endSelectionDrag() {
      selDragMode = null;
      return EMPTY_EFFECTS;
    },
    beginHandleDrag(handle) {
      selDragMode = null;
      const lo = Math.min(selectionBase, selectionExtent);
      const hi = Math.max(selectionBase, selectionExtent);
      handleDragMode =
        handle === TextInputHandleKind.Caret
          ? { kind: FallbackHandleDragKind.Caret }
          : {
              kind: FallbackHandleDragKind.Range,
              fixedAnchor: handle === TextInputHandleKind.Start ? hi : lo,
            };
      return EMPTY_EFFECTS;
    },
    updateHandleDrag(offset, nextAff) {
      if (!handleDragMode) return EMPTY_EFFECTS;
      const off = clamp(offset);
      affinity = nextAff;
      if (handleDragMode.kind === FallbackHandleDragKind.Caret) {
        selectionBase = off;
        selectionExtent = off;
      } else {
        selectionBase = handleDragMode.fixedAnchor;
        selectionExtent = off;
      }
      revision++;
      return { ...EMPTY_EFFECTS, selectionChanged: true, syncToIme: !readOnly };
    },
    endHandleDrag() {
      if (!handleDragMode) return EMPTY_EFFECTS;
      handleDragMode = null;
      if (selectionBase > selectionExtent) {
        const lo = selectionExtent;
        const hi = selectionBase;
        selectionBase = lo;
        selectionExtent = hi;
        revision++;
        return { ...EMPTY_EFFECTS, selectionChanged: true, syncToIme: !readOnly };
      }
      return EMPTY_EFFECTS;
    },
    clampViewportScroll(viewportW, contentW, caretX, caretW) {
      const maxS = Math.max(0, contentW - viewportW);
      let next = Math.max(0, Math.min(maxS, scrollX));
      if (caretX < next + 4) next = caretX - 4;
      else if (caretX + caretW > next + viewportW - 4) next = caretX + caretW - (viewportW - 4);
      next = Math.max(0, Math.min(maxS, next));
      const changed = Math.abs(next - scrollX) > 1e-4;
      if (changed) {
        scrollX = next;
        revision++;
      }
      return { changed, scrollX };
    },
    panViewportScroll(deltaX, viewportW, contentW) {
      const maxS = Math.max(0, contentW - viewportW);
      const next = Math.max(0, Math.min(maxS, scrollX - deltaX));
      const changed = Math.abs(next - scrollX) > 1e-4;
      if (changed) {
        scrollX = next;
        revision++;
      }
      return { changed, scrollX };
    },
    autoScrollVelocity: fallbackAutoScrollVelocity,
    stepAutoScroll(dtSecs, velocity, viewportW, contentW) {
      const maxS = Math.max(0, contentW - viewportW);
      const next = Math.max(0, Math.min(maxS, scrollX + velocity * dtSecs));
      const changed = Math.abs(next - scrollX) > 1e-4;
      if (changed) {
        scrollX = next;
        revision++;
      }
      return { changed, scrollX };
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

const READ_ONLY_ALLOWED_ACTIONS = new Set<string>([
  TextEditAction.MoveLeft,
  TextEditAction.MoveRight,
  TextEditAction.MoveWordLeft,
  TextEditAction.MoveWordRight,
  TextEditAction.MoveLineStart,
  TextEditAction.MoveLineEnd,
  TextEditAction.MoveDocStart,
  TextEditAction.MoveDocEnd,
  TextEditAction.SelectAll,
  TextEditAction.CollapseSelection,
  TextEditAction.Copy,
]);

const MUTATING_EDIT_ACTIONS = new Set<string>([
  TextEditAction.InsertText,
  TextEditAction.Paste,
  TextEditAction.DeleteBackward,
  TextEditAction.DeleteForward,
  TextEditAction.DeleteWordBackward,
  TextEditAction.DeleteWordForward,
  TextEditAction.DeleteToLineStart,
  TextEditAction.DeleteToLineEnd,
  TextEditAction.Cut,
  TextEditAction.Undo,
  TextEditAction.Redo,
]);

function extractPoint(pt: unknown): { x: number; y: number } | null {
  if (
    Array.isArray(pt) &&
    typeof pt[0] === 'number' &&
    typeof pt[1] === 'number' &&
    Number.isFinite(pt[0]) &&
    Number.isFinite(pt[1])
  ) {
    return { x: pt[0], y: pt[1] };
  }
  if (
    pt !== null &&
    typeof pt === 'object' &&
    typeof (pt as { x?: unknown }).x === 'number' &&
    typeof (pt as { y?: unknown }).y === 'number'
  ) {
    const x = (pt as { x: number }).x;
    const y = (pt as { y: number }).y;
    if (Number.isFinite(x) && Number.isFinite(y)) {
      return { x, y };
    }
  }
  return null;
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

export function LimTextInput(s: Scope, props: LimTextInputProps): LimChild {
  const rt = useLimWidgetsContext();
  const viewport = rt.viewport;
  const defaultFont = rt.defaultFontFamily ?? 'sans-serif';
  const textApi = hostText();
  const textInputApi: LimTextInputGlobal | null = hostTextInput();

  const modelValueVal = props.modelValue;
  const placeholderVal = () => readPropOr(props.placeholder, '');
  const focusedVal = props.focused;
  const viewportWidthVal = props.viewportWidth;
  const heightVal = props.height;
  const fontSizeVal = () => readProp(props.fontSize);
  const schemeVal = () => props.colorScheme?.() ?? rt.colorScheme?.() ?? LimColorScheme.Dark;
  const isCompactVal = props.isCompact;
  const fontFamilyVal = () => readPropOr(props.fontFamily, defaultFont);
  const readOnlyVal = () => readPropOr(props.readOnly, false);
  const imeActionVal = () => readPropOr(props.imeAction, ImeActionKind.Done);
  const originXVal = () => readPropOr(props.originX, 0);
  const originYVal = () => readPropOr(props.originY, 0);
  const a11yLabelVal = () => readProp(props.a11yLabel);
  const a11yRoleVal = () => readPropOr(props.a11yRole, A11yRole.TextInput);

  const initialReadOnly = untrack(readOnlyVal);
  const initialFocused = untrack(focusedVal);
  const initialCompact = untrack(isCompactVal);
  const initialModelValue = untrack(modelValueVal);

  let imeOpened = false;

  const fallbackCtrl: FallbackController | null = textInputApi
    ? null
    : createFallbackController(initialReadOnly);
  let controllerId: number | null = textInputApi
    ? textInputApi.create({ multiline: false, readOnly: initialReadOnly })
    : fallbackCtrl!.id;

  s.onCleanup(() => {
    if (imeOpened) {
      imeOpened = false;
      if (controllerId !== null && rt.textInputs.releaseImeOwner(controllerId)) {
        hostIo()?.closeIme?.();
      }
    }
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
    if (textInputApi && controllerId !== null) {
      return textInputApi.value(controllerId);
    }
    return fallbackCtrl!.value();
  }

  function ctrlSetText(text: string): TextEditEffects {
    if (textInputApi && controllerId !== null) return textInputApi.setText(controllerId, text);
    return fallbackCtrl!.setText(text);
  }

  function ctrlApplyImeValue(
    text: string,
    base: number,
    extent: number,
    affinity: TextAffinity,
    compStart: number | null,
    compEnd: number | null,
  ): TextEditEffects {
    if (textInputApi && controllerId !== null) {
      return textInputApi.applyImeValue(
        controllerId,
        text,
        base,
        extent,
        affinity,
        compStart,
        compEnd,
      );
    }
    return fallbackCtrl!.applyImeValue(text, base, extent, affinity, compStart, compEnd);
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

  function ctrlClampViewportScroll(
    viewportW: number,
    contentW: number,
    caretX: number,
    caretW: number,
  ): { changed: boolean; scrollX: number } {
    if (textInputApi && controllerId !== null) {
      return textInputApi.clampViewportScroll(controllerId, viewportW, contentW, caretX, caretW);
    }
    return fallbackCtrl!.clampViewportScroll(viewportW, contentW, caretX, caretW);
  }

  function ctrlPanViewportScroll(
    deltaX: number,
    viewportW: number,
    contentW: number,
  ): { changed: boolean; scrollX: number } {
    if (textInputApi && controllerId !== null) {
      return textInputApi.panViewportScroll(controllerId, deltaX, viewportW, contentW);
    }
    return fallbackCtrl!.panViewportScroll(deltaX, viewportW, contentW);
  }

  function ctrlAutoScrollVelocity(localX: number, viewportW: number): number {
    if (textInputApi) {
      return textInputApi.autoScrollVelocity(localX, viewportW);
    }
    return fallbackCtrl!.autoScrollVelocity(localX, viewportW);
  }

  function ctrlStepAutoScroll(
    dtSecs: number,
    velocity: number,
    viewportW: number,
    contentW: number,
  ): { changed: boolean; scrollX: number } {
    if (textInputApi && controllerId !== null) {
      return textInputApi.stepAutoScroll(controllerId, dtSecs, velocity, viewportW, contentW);
    }
    return fallbackCtrl!.stepAutoScroll(dtSecs, velocity, viewportW, contentW);
  }

  if (initialModelValue.length > 0) {
    ctrlSetText(initialModelValue);
  }

  const effectiveFontSize = computed(() => fontSizeVal() * (rt.fontScale?.() ?? 1.0));
  const val = signal<TextEditingValueSnapshot>(ctrlValue());
  const pal = computed(() =>
    props.palette
      ? props.palette()
      : resolveWidgetPalette(rt, schemeVal(), rt.highContrast?.() ?? false),
  );
  const lineH = computed(() => Math.max(16, Math.round(effectiveFontSize() * 1.35)));
  const textTopY = computed(() => Math.round((heightVal() - lineH()) * 0.5));

  const handles = signal<TextInputHandleVisibility>(TextInputHandleVisibility.None);
  const menuOpen = signal(false);
  const activeMenuToken = signal(0);
  let localMenuSeq = 1;
  const caretVisible = signal(!initialReadOnly && initialFocused);
  const magnifierVisible = signal(false);
  const magnifierLocalX = signal(0);
  const magnifierLocalY = signal(0);
  const magnifierOffset = signal(0);
  const activeDevice = signal<TextInputDevice>(
    initialCompact ? TextInputDevice.Touch : TextInputDevice.Mouse,
  );
  const uiRevision = signal(0);

  const revisionSlot = textApi ? createSlot(s, SlotKind.Scalar, 1) : null;
  const scrollMatrixSlot = createSlot(
    s,
    SlotKind.Matrix,
    skia().Matrix.translate(-untrack(() => val().scrollX), 0),
  );

  const viewportNode = signal<NodeHandle | null>(null);
  let viewportA11yToken: A11yToken | undefined = undefined;
  let paragraphNode: NodeHandle | null = null;
  let paragraphId: number | null = null;
  let paragraphPic: ReactivePictureHandle | null = null;
  let contentWidth = 0;
  let lastParaText = untrack(() => val().text);
  let lastAppliedScrollX = untrack(() => val().scrollX);
  let isHovered = false;

  let selectionDragActive = false;
  let handleDragActive: TextInputHandleKind | null = null;
  let activeAutoScrollVel = 0;
  let lastPointerLocalX = 0;
  let lastPointerLocalY = 0;
  let wasFocusedAtTapDown = initialFocused;

  const underlayPic = signal<PictureHandle | null>(null);
  const overlayPic = signal<PictureHandle | null>(null);
  const fallbackTextPic = signal<PictureHandle | null>(null);

  function buildParagraphSpec(text: string): ParagraphSpec {
    return {
      text,
      fontSize: effectiveFontSize(),
      color: pal().inkPrimary,
      fontFamily: fontFamilyVal(),
      weight: 400,
      lineHeight: 1.35,
      maxLines: 1,
      align: TextAlign.Left,
      singleLine: true,
    };
  }

  function approxCharWidth(): number {
    return Math.max(6, effectiveFontSize() * 0.56);
  }

  function measureContentWidth(): number {
    if (textApi?.measureWidth && paragraphId !== null) {
      const w = textApi.measureWidth(paragraphId);
      return Number.isFinite(w) && w >= 0 ? w : 0;
    }
    return val().text.length * approxCharWidth();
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
        Number.isFinite(r[3]) && r[3] > 0 ? r[3] : lineH(),
      ];
    }
    const off = Math.max(0, Math.min(val().text.length, Math.trunc(offsetUtf16)));
    return [off * approxCharWidth(), 0, 2, lineH()];
  }

  function querySelectionRects(startUtf16: number, endUtf16: number): readonly RectTuple[] {
    const lo = Math.min(startUtf16, endUtf16);
    const hi = Math.max(startUtf16, endUtf16);
    if (lo >= hi || val().text.length === 0) return [];
    if (textApi?.selectionRects && paragraphId !== null) {
      return textApi.selectionRects(paragraphId, lo, hi);
    }
    const cw = approxCharWidth();
    return [[lo * cw, 0, hi * cw, lineH()]];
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

  function queryHitTestPosition(paraX: number, paraY: number): TextPosition {
    if (val().text.length === 0) {
      return { offset: 0, affinity: TextAffinity.Downstream };
    }
    if (textApi?.hitTestPosition && paragraphId !== null) {
      const pos = textApi.hitTestPosition(paragraphId, paraX, paraY);
      return {
        offset: Math.max(0, Math.min(val().text.length, Math.trunc(pos.offset))),
        affinity:
          pos.affinity === TextAffinity.Upstream ? TextAffinity.Upstream : TextAffinity.Downstream,
      };
    }
    if (textApi?.hitTest && paragraphId !== null) {
      return {
        offset: textApi.hitTest(paragraphId, paraX, paraY),
        affinity: TextAffinity.Downstream,
      };
    }
    const cw = approxCharWidth();
    return {
      offset: Math.max(0, Math.min(val().text.length, Math.round(paraX / cw))),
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

  function updateParagraphNodeVisual(): void {
    if (!paragraphNode || !paragraphPic) return;
    engine().setVisual(
      paragraphNode,
      makeVisual({
        hit: HitMode.PassThroughSelf,
        content: [
          pictureOp(paragraphPic, {
            matrix: scrollMatrixSlot.handle,
            bounds: envelopeBounds([-4, -4, viewportWidthVal() + 8, lineH() + 8]),
          }),
        ],
      }),
    );
  }

  function rebuildFallbackTextPic(text: string): void {
    if (textApi) return;
    const prev = fallbackTextPic();
    if (text.length === 0) {
      fallbackTextPic(null);
      deferDisposePictures([prev]);
      return;
    }
    const cmds: RuntimePictureCmd[] = [
      {
        op: PictureCmdOp.DrawText,
        text,
        x: 0,
        y: 0,
        fontSize: effectiveFontSize(),
        color: pal().inkPrimary,
        maxWidth: 1_000_000,
        fontFamily: fontFamilyVal(),
      },
    ];
    fallbackTextPic(skia().recordPicture(cmds));
    deferDisposePictures([prev]);
  }

  function syncParagraphText(text: string, force = false): void {
    if (!force && text === lastParaText) return;
    if (textApi && paragraphId !== null && paragraphNode !== null && revisionSlot) {
      const res = textApi.updateParagraph(
        paragraphId,
        paragraphNode,
        buildParagraphSpec(text),
        revisionSlot.handle,
      );
      lastParaText = text;
      try {
        skia().destroyPicture(res.picture);
      } catch {
        try {
          deferDisposePicture(res.picture);
        } catch {
          // Durably retained in `failedStandaloneEntries` for retry!
        }
      }
      contentWidth = measureContentWidth();
    } else if (!textApi) {
      rebuildFallbackTextPic(text);
      lastParaText = text;
      contentWidth = text.length * approxCharWidth();
    } else {
      lastParaText = text;
    }
  }

  const attachParagraphNode: NodeAttachment = (handle: NodeHandle) => {
    paragraphNode = handle;
    if (textApi && revisionSlot) {
      const res = textApi.bindParagraph(
        handle,
        buildParagraphSpec(val().text),
        revisionSlot.handle,
      );
      paragraphId = res.id;
      paragraphPic = res.picture;
      lastParaText = val().text;
      contentWidth = measureContentWidth();
      updateParagraphNodeVisual();
      syncScrollAndVisuals(true);
    }

    return () => {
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
      if (paragraphNode === handle) {
        paragraphNode = null;
      }
    };
  };

  function queryViewportWorldTransform(): readonly number[] {
    const node = viewportNode();
    if (node) {
      try {
        const eng = engine();
        if (eng.containsNode(node) && typeof eng.withSpatial === 'function') {
          const result = eng.withSpatial(rt.viewportId, (sp) => {
            if (typeof sp.mapPoint !== 'function') return null;
            const p0 = extractPoint(sp.mapPoint(node, null, { x: 0, y: 0 }));
            const px = extractPoint(sp.mapPoint(node, null, { x: 1, y: 0 }));
            const py = extractPoint(sp.mapPoint(node, null, { x: 0, y: 1 }));
            if (!p0 || !px || !py) return null;
            const sx = px.x - p0.x;
            const shY = px.y - p0.y;
            const shX = py.x - p0.x;
            const sy = py.y - p0.y;
            return [sx, shY, 0, 0, shX, sy, 0, 0, 0, 0, 1, 0, p0.x, p0.y, 0, 1] as const;
          });
          if (result) return result;
        }
      } catch {
        // Fall back gracefully when mock engine lacks SpatialSnapshot layout matrices.
      }
    }
    const ox = originXVal();
    const oy = originYVal();
    return [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, ox, oy, 0, 1];
  }

  function reportImeCaretRect(): void {
    if (
      readOnlyVal() ||
      !focusedVal() ||
      !imeOpened ||
      controllerId === null ||
      !rt.textInputs.isImeOwner(controllerId)
    ) {
      return;
    }
    const io = hostIo();
    if (!io?.setImeCaretRect) return;
    const [cx, cy, cw, ch] = queryCaretRect(val().selectionExtent, val().affinity);
    const clampedLocalX = Math.max(0, Math.min(viewportWidthVal(), cx - val().scrollX));
    const localY = textTopY() + cy;
    // ImeGeometry contract (lim-input): caret_rect is in editable-local logical coordinates and
    // transform4x4 maps editable-local -> view-local logical space (prevents double translation!).
    io.setImeCaretRect(
      clampedLocalX,
      localY,
      Math.max(2, cw),
      Math.max(14, ch),
      queryViewportWorldTransform(),
    );
  }

  function openImeIfNeeded(): void {
    if (readOnlyVal() || imeOpened) return;
    imeOpened = true;
    if (controllerId !== null) {
      rt.textInputs.claimImeOwner(controllerId);
    }
    const v = val();
    hostIo()?.openIme?.(
      v.text,
      v.selectionBase,
      v.selectionExtent,
      v.composingStart,
      v.composingEnd,
      { action: imeActionVal(), multiline: false, obscure: false },
    );
    reportImeCaretRect();
  }

  function closeImeIfNeeded(): void {
    if (!imeOpened) return;
    imeOpened = false;
    if (controllerId !== null && !rt.textInputs.releaseImeOwner(controllerId)) {
      return;
    }
    hostIo()?.closeIme?.();
  }

  function syncScrollMatrix(nextScrollX: number): void {
    if (Math.abs(nextScrollX - lastAppliedScrollX) > 1e-4) {
      lastAppliedScrollX = nextScrollX;
      scrollMatrixSlot.set(skia().Matrix.translate(-nextScrollX, 0));
    }
  }

  function rebuildOverlayPicture(): void {
    const v = val();
    const p = pal();
    const ty = textTopY();
    const sx = v.scrollX;
    const ro = readOnlyVal();
    const foc = focusedVal();
    const underCmds: RuntimePictureCmd[] = [];
    const cmds: RuntimePictureCmd[] = [];

    const selStart = Math.min(v.selectionBase, v.selectionExtent);
    const selEnd = Math.max(v.selectionBase, v.selectionExtent);

    if ((foc || ro) && selStart < selEnd && v.text.length > 0) {
      const selColor: Color4f =
        schemeVal() === LimColorScheme.Dark
          ? [218 / 255, 165 / 255, 96 / 255, 0.36]
          : [182 / 255, 122 / 255, 42 / 255, 0.28];
      const rects = querySelectionRects(selStart, selEnd);
      for (let i = 0; i < rects.length; i++) {
        const r = rects[i]!;
        const left = r[0] - sx;
        const right = r[2] - sx;
        if (right - left > 0.25) {
          underCmds.push({
            op: PictureCmdOp.DrawRRect,
            rect: [left, ty + r[1], right, ty + r[3]],
            rx: 3,
            ry: 3,
            paint: { color: selColor, style: PaintStyle.Fill, antiAlias: true },
          });
        }
      }
      if (handles() === TextInputHandleVisibility.Range && rects.length > 0) {
        const first = rects[0]!;
        const last = rects[rects.length - 1]!;
        cmds.push({
          op: PictureCmdOp.DrawRRect,
          rect: [first[0] - sx - 1, ty + first[1], first[0] - sx + 1, ty + first[3]],
          rx: 1,
          ry: 1,
          paint: { color: p.accent, style: PaintStyle.Fill, antiAlias: true },
        });
        cmds.push({
          op: PictureCmdOp.DrawRRect,
          rect: [last[2] - sx - 1, ty + last[1], last[2] - sx + 1, ty + last[3]],
          rx: 1,
          ry: 1,
          paint: { color: p.accent, style: PaintStyle.Fill, antiAlias: true },
        });
      }
    }

    if (
      !ro &&
      v.composingStart !== null &&
      v.composingEnd !== null &&
      v.composingStart < v.composingEnd &&
      v.text.length > 0
    ) {
      const compRects = querySelectionRects(v.composingStart, v.composingEnd);
      for (let i = 0; i < compRects.length; i++) {
        const r = compRects[i]!;
        const underlineY = ty + r[3] - 0.875;
        cmds.push({
          op: PictureCmdOp.DrawLine,
          x0: r[0] - sx,
          y0: underlineY,
          x1: r[2] - sx,
          y1: underlineY,
          paint: {
            color: p.accent,
            style: PaintStyle.Stroke,
            strokeWidth: 1.75,
            strokeCap: StrokeCap.Round,
            antiAlias: true,
          },
        });
      }
    }

    if (
      !ro &&
      foc &&
      caretVisible() &&
      v.selectionBase === v.selectionExtent &&
      v.composingStart === null
    ) {
      const [cx, cy, cw, ch] = queryCaretRect(v.selectionExtent, v.affinity);
      const x = cx - sx;
      const w = Math.max(2, cw);
      cmds.push({
        op: PictureCmdOp.DrawRRect,
        rect: [x, ty + cy + 1, x + w, ty + cy + Math.max(12, ch) - 1],
        rx: 1,
        ry: 1,
        paint: { color: p.accent, style: PaintStyle.Fill, antiAlias: true },
      });
    }

    const prevUnder = underlayPic();
    const prevOver = overlayPic();
    let nextUnder: PictureHandle | null = null;
    let nextOver: PictureHandle | null = null;

    // P1-7: Stage both replacement pictures before mutating signals or retiring old handles!
    try {
      if (underCmds.length > 0) {
        nextUnder = skia().recordPicture(underCmds);
      }
      if (cmds.length > 0) {
        nextOver = skia().recordPicture(cmds);
      }
    } catch (err) {
      if (nextOver !== null) {
        try {
          skia().destroyPicture(nextOver);
        } catch {
          try {
            deferDisposePicture(nextOver);
          } catch {
            // preserve primary error; standalone entry retained for retry
          }
        }
      }
      if (nextUnder !== null) {
        try {
          skia().destroyPicture(nextUnder);
        } catch {
          try {
            deferDisposePicture(nextUnder);
          } catch {
            // preserve primary error; standalone entry retained for retry
          }
        }
      }
      throw err;
    }

    // P1-7: Publish underlay + overlay signals AND defer old pictures atomically inside `batch()`!
    batch(() => {
      underlayPic(nextUnder);
      overlayPic(nextOver);
      deferDisposePictures([prevUnder, prevOver]);
    });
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
    const ty = textTopY();
    const sx = v.scrollX;
    const vw = viewportWidthVal();
    const selStart = Math.min(v.selectionBase, v.selectionExtent);
    const selEnd = Math.max(v.selectionBase, v.selectionExtent);

    let localLeft: number;
    let localTop: number;
    let localRight: number;
    let localBottom: number;

    if (selStart < selEnd && v.text.length > 0) {
      const rects = querySelectionRects(selStart, selEnd);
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
        localLeft = Math.max(0, Math.min(vw, minL - sx));
        localRight = Math.max(localLeft + 2, Math.min(vw, maxR - sx));
        localTop = ty + minT;
        localBottom = ty + Math.max(minT + 14, maxB);
      } else {
        const [cx, cy, cw, ch] = queryCaretRect(v.selectionExtent, v.affinity);
        localLeft = Math.max(0, Math.min(vw, cx - sx));
        localRight = localLeft + Math.max(2, cw);
        localTop = ty + cy;
        localBottom = ty + cy + Math.max(14, ch);
      }
    } else {
      const [cx, cy, cw, ch] = queryCaretRect(v.selectionExtent, v.affinity);
      localLeft = Math.max(0, Math.min(vw, cx - sx));
      localRight = localLeft + Math.max(2, cw);
      localTop = ty + cy;
      localBottom = ty + cy + Math.max(14, ch);
    }

    const tl = mapNodeLocalPointToScreen(
      viewportNode(),
      rt.viewportId,
      localLeft,
      localTop,
      originXVal(),
      originYVal(),
    );
    const br = mapNodeLocalPointToScreen(
      viewportNode(),
      rt.viewportId,
      localRight,
      localBottom,
      originXVal(),
      originYVal(),
    );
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
    const ro = readOnlyVal();
    const lo = Math.min(v.selectionBase, v.selectionExtent);
    const hi = Math.max(v.selectionBase, v.selectionExtent);
    const selectedText = lo < hi ? v.text.slice(lo, hi) : '';
    const hasSel = selectedText.length > 0;
    const hasTxt = v.text.length > 0;
    const isFull = hasTxt && lo === 0 && hi === v.text.length;

    const canCut = !ro && hasSel;
    const canCopy = hasSel;
    const canPaste = !ro;
    const canSelectAll = hasTxt && !isFull;
    const canShare = hasSel;
    const canProcessText = hasSel;

    if (!canCut && !canCopy && !canPaste && !canSelectAll) {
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
        editable: !ro,
        canCut,
        canCopy,
        canPaste,
        canSelectAll,
        canShare,
        canProcessText,
      }) ?? ++localMenuSeq;

    activeMenuToken(token);
    menuOpen(true);
    rt.textInputs.syncPublicFrom(delegate);
  }

  function updateNativeMenuAnchorIfOpen(): void {
    if (!menuOpen() || activeMenuToken() === 0) return;
    const rect = computeSelectionScreenRect();
    hostIo()?.updateTextMenuAnchor?.(activeMenuToken(), rect.x, rect.y, rect.width, rect.height);
  }

  function getPublicState(): PublicImeState {
    const v = val();
    const ro = readOnlyVal();
    return {
      imeSelectionBase: v.selectionBase,
      imeSelectionExtent: v.selectionExtent,
      imeComposingStart: v.composingStart,
      imeComposingEnd: v.composingEnd,
      imeToolbarVisible: menuOpen(),
      activeTextMenuToken: activeMenuToken(),
      selectableSelectionText: ro ? getSelectedText() : '',
      imeHandles: handles(),
      imeCaretVisible: !ro && focusedVal() && caretVisible(),
      imeScrollX: v.scrollX,
    };
  }

  function resetCaretSolid(): void {
    if (!readOnlyVal() && focusedVal()) {
      caretVisible(true);
    }
  }

  function setAutoScroll(vel: number): void {
    const normalized = Math.abs(vel) > 1e-3 ? vel : 0;
    if (Math.abs(normalized - activeAutoScrollVel) > 1e-3) {
      activeAutoScrollVel = normalized;
      const vpNode = viewportNode();
      if (vpNode) {
        hostIo()?.setAutoScrollVelocity?.(vpNode, normalized);
      }
    }
  }

  function clearAutoScroll(): void {
    setAutoScroll(0);
  }

  function updateMagnifierState(localX: number, localY: number, offsetUtf16: number): void {
    magnifierLocalX(Math.max(0, Math.min(viewportWidthVal(), localX)));
    magnifierLocalY(localY);
    magnifierOffset(offsetUtf16);
  }

  function syncScrollAndVisuals(updateScroll: boolean): void {
    if (updateScroll) {
      const [cx, _cy, cw] = queryCaretRect(val().selectionExtent, val().affinity);
      const sr = ctrlClampViewportScroll(viewportWidthVal(), contentWidth, cx, cw);
      if (sr.changed) {
        val(ctrlValue());
      }
    }
    syncScrollMatrix(val().scrollX);
    uiRevision(uiRevision() + 1);
    reportImeCaretRect();
    rebuildOverlayPicture();
    rt.textInputs.syncPublicFrom(delegate);
  }

  function applyEffects(fx: Partial<TextEditEffects>, updateScroll = false): void {
    const next = ctrlValue();
    val(next);

    if (fx.textChanged || fx.selectionChanged || fx.composingChanged) {
      resetCaretSolid();
    }

    if (fx.textChanged || next.text !== lastParaText) {
      syncParagraphText(next.text);
    }

    const ro = readOnlyVal();
    if (!ro && next.text !== modelValueVal()) {
      props.onUpdateModelValue?.(next.text);
    }

    if (fx.clipboardWrite !== null && fx.clipboardWrite !== undefined) {
      hostIo()?.writeClipboard?.(fx.clipboardWrite);
    }

    syncScrollAndVisuals(updateScroll);

    // P1-8: ONLY sync IME when THIS input is focused AND actively owns the open IME connection!
    if (
      !ro &&
      focusedVal() &&
      imeOpened &&
      controllerId !== null &&
      rt.textInputs.isImeOwner(controllerId) &&
      fx.syncToIme === true
    ) {
      const latest = val();
      hostIo()?.syncIme?.(
        latest.text,
        latest.selectionBase,
        latest.selectionExtent,
        latest.composingStart,
        latest.composingEnd,
      );
    }

    if (!ro && fx.requestPaste) {
      const clip = hostIo()?.readClipboard?.();
      if (typeof clip === 'string') {
        const pasteFx = ctrlApplyAction(TextEditAction.Paste, clip);
        applyEffects(pasteFx, true);
      }
    }
  }

  function clearSelection(): void {
    hideNativeMenu();
    handles(TextInputHandleVisibility.None);
    magnifierVisible(false);
    if (val().selectionBase !== val().selectionExtent) {
      const fx = ctrlApplyAction(TextEditAction.CollapseSelection, { toEnd: true });
      applyEffects(fx, false);
    } else {
      syncScrollAndVisuals(false);
    }
  }

  let externalBlurring = false;

  function executeEditAction(action: string, payload?: unknown): boolean {
    const ro = readOnlyVal();
    // V2.7 Priority 5: Editable inputs reject editing/navigation/submit/blur commands while
    // unfocused so stale/misrouted actions can never mutate an inactive editor!
    if (!ro && !focusedVal()) {
      return false;
    }
    if (action === TextEditAction.Blur) {
      if (ro) return false;
      selectionDragActive = false;
      handleDragActive = null;
      clearAutoScroll();
      caretVisible(false);
      handles(TextInputHandleVisibility.None);
      hideNativeMenu();
      magnifierVisible(false);
      if (isHovered) {
        isHovered = false;
        hostIo()?.setCursor?.(HostCursorKind.Default);
      }
      imeOpened = false;
      if (controllerId !== null) {
        rt.textInputs.releaseImeOwner(controllerId);
      }
      // V2.8 + V2.9 P5-B: Keep `externalBlurring = true` when `props.onBlur` flips controlled
      // `focusedVal` inside an outer `batch()`, while resetting `externalBlurring = false` in
      // `finally` whenever `focusedVal` did not change (including if `props.onBlur` threw!) so a
      // later independent focus transition never suppresses its blur callback!
      const wasFocused = focusedVal();
      externalBlurring = true;
      try {
        props.onBlur?.();
      } finally {
        if (wasFocused === focusedVal()) {
          externalBlurring = false;
        }
      }
      if (controllerId !== null) {
        rt.textInputs.setFocused(controllerId, false);
      }
      syncScrollAndVisuals(false);
      return true;
    }
    if (action === TextEditAction.Submit) {
      if (ro) return false;
      hideNativeMenu();
      props.onSubmit?.();
      return true;
    }
    if (action === TextEditAction.Cancel) {
      hideNativeMenu();
      if (val().selectionBase !== val().selectionExtent) {
        const fx = ctrlApplyAction(TextEditAction.CollapseSelection, { toEnd: true });
        handles(TextInputHandleVisibility.None);
        applyEffects(fx, false);
      }
      return true;
    }
    if (ro && !READ_ONLY_ALLOWED_ACTIONS.has(action)) {
      return false;
    }
    if (action === TextEditAction.Paste) {
      let textToPaste: string | null = null;
      if (typeof payload === 'string') {
        textToPaste = payload;
      } else if (
        payload !== null &&
        typeof payload === 'object' &&
        typeof (payload as { text?: unknown }).text === 'string'
      ) {
        textToPaste = (payload as { text: string }).text;
      } else {
        const clip = hostIo()?.readClipboard?.();
        textToPaste = typeof clip === 'string' ? clip : null;
      }
      if (textToPaste === null) {
        hideNativeMenu();
        return false;
      }
      hideNativeMenu();
      handles(TextInputHandleVisibility.None);
      const fx = ctrlApplyAction(TextEditAction.Paste, textToPaste);
      applyEffects(fx, true);
      return true;
    }
    if (!READ_ONLY_ALLOWED_ACTIONS.has(action) && !MUTATING_EDIT_ACTIONS.has(action)) {
      return false;
    }

    if (action === TextEditAction.Copy) {
      hideNativeMenu();
    } else if (action === TextEditAction.SelectAll) {
      const fx = ctrlApplyAction(action, payload);
      applyEffects(fx, true);
      if (activeDevice() !== TextInputDevice.Mouse && val().text.length > 0) {
        handles(TextInputHandleVisibility.Range);
        showNativeMenu();
      } else {
        hideNativeMenu();
      }
      return true;
    } else if (MUTATING_EDIT_ACTIONS.has(action)) {
      hideNativeMenu();
      handles(TextInputHandleVisibility.None);
    } else if (action === TextEditAction.CollapseSelection) {
      hideNativeMenu();
      if (handles() === TextInputHandleVisibility.Range) {
        handles(
          activeDevice() !== TextInputDevice.Mouse && val().text.length > 0
            ? TextInputHandleVisibility.CaretOnly
            : TextInputHandleVisibility.None,
        );
      }
    } else {
      hideNativeMenu();
    }

    const fx = ctrlApplyAction(action, payload);
    applyEffects(fx, true);
    return true;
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
      if (readOnlyVal()) return false;
      handles(TextInputHandleVisibility.None);
      hideNativeMenu();
      const fx = ctrlApplyAction(TextEditAction.InsertText, event.text);
      applyEffects(fx, true);
      return true;
    }
    if (event.type === TextMenuEventType.Action) {
      if (event.action === TextMenuAction.SelectAll) {
        const ok = executeEditAction(TextEditAction.SelectAll);
        if (!ok) {
          hideNativeMenu();
        }
        return ok;
      }
      const ok = executeEditAction(event.action);
      hideNativeMenu();
      return ok;
    }
    return false;
  }

  const delegate: TextInputDelegate = {
    get id() {
      return controllerId ?? -1;
    },
    get readOnly() {
      return readOnlyVal();
    },
    getNodeHandle() {
      return viewportNode();
    },
    isFocused() {
      return focusedVal();
    },
    getPublicState,
    getSelectedText,
    clearSelection,
    handleTextMenuEvent,
    handleImeState(payload: ImeStatePayload): boolean {
      if (readOnlyVal() || !focusedVal()) return false;
      if (payload.text !== val().text) {
        hideNativeMenu();
      }
      const fx = ctrlApplyImeValue(
        payload.text,
        payload.selectionBase,
        payload.selectionExtent,
        payload.affinity ?? TextAffinity.Downstream,
        payload.composingStart,
        payload.composingEnd,
      );
      applyEffects(fx, true);
      return true;
    },
    handleTextEditAction(action: string, payload?: unknown): boolean {
      return executeEditAction(action, payload);
    },
    handleCaretBlink(visible: boolean): void {
      const next = !readOnlyVal() && focusedVal() && visible;
      if (caretVisible() !== next) {
        caretVisible(next);
        rebuildOverlayPicture();
        rt.textInputs.syncPublicFrom(delegate);
      }
    },
    handleAutoScrollTick(dtSecs: number): boolean {
      if (activeAutoScrollVel === 0 || (!selectionDragActive && handleDragActive === null)) {
        return false;
      }
      const sr = ctrlStepAutoScroll(dtSecs, activeAutoScrollVel, viewportWidthVal(), contentWidth);
      if (!sr.changed) {
        return false;
      }
      val(ctrlValue());
      const paraX = lastPointerLocalX + val().scrollX;
      const paraY = Math.max(0, lastPointerLocalY - textTopY());
      const pos = queryHitTestPosition(paraX, paraY);
      if (handleDragActive !== null) {
        const fx = ctrlUpdateHandleDrag(pos.offset, pos.affinity);
        if (magnifierVisible()) {
          updateMagnifierState(lastPointerLocalX, textTopY() + lineH() * 0.5, pos.offset);
        }
        applyEffects(fx, false);
      } else {
        const wb = queryWordBoundary(pos.offset);
        const fx = ctrlUpdateSelectionDrag(pos.offset, pos.affinity, wb[0], wb[1]);
        if (magnifierVisible()) {
          updateMagnifierState(lastPointerLocalX, lastPointerLocalY, pos.offset);
        }
        applyEffects(fx, false);
      }
      return true;
    },
  };

  rt.textInputs.register(delegate);

  function hitAtLocal(
    localX: number,
    localY: number,
  ): { pos: TextPosition; wb: readonly [number, number] } {
    const paraX = localX + val().scrollX;
    const paraY = Math.max(0, localY - textTopY());
    const pos = queryHitTestPosition(paraX, paraY);
    const wb = queryWordBoundary(pos.offset);
    return { pos, wb };
  }

  function onSelectionGesture(ev: SelectionGestureEvent): void {
    activeDevice(ev.device);
    if (ev.type === SelectionGestureType.Cancel) {
      selectionDragActive = false;
      clearAutoScroll();
      magnifierVisible(false);
      const fx = ctrlEndSelectionDrag();
      applyEffects(fx, false);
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

    const foc = focusedVal();
    const ro = readOnlyVal();

    // --- Desktop Mouse ---
    if (ev.device === TextInputDevice.Mouse) {
      if (ev.type === SelectionGestureType.TapDown) {
        if (!foc) props.onFocus?.();
        handles(TextInputHandleVisibility.None);
        hideNativeMenu();
        magnifierVisible(false);
        lastPointerLocalX = ev.localX;
        lastPointerLocalY = ev.localY;
        const { pos, wb } = hitAtLocal(ev.localX, ev.localY);
        let fx: TextEditEffects;
        if (ev.tapCount >= 3) {
          fx = ctrlApplyAction(TextEditAction.SelectAll);
        } else if (ev.tapCount === 2) {
          fx = ctrlSelectWord(wb[0], wb[1]);
        } else {
          fx = ctrlSelectPosition(pos.offset, pos.affinity, ev.shift);
        }
        applyEffects(fx, true);
        return;
      }

      if (ev.type === SelectionGestureType.DragStart) {
        if (!foc) props.onFocus?.();
        handles(TextInputHandleVisibility.None);
        hideNativeMenu();
        magnifierVisible(false);
        selectionDragActive = true;
        lastPointerLocalX = ev.localX;
        lastPointerLocalY = ev.localY;
        const { pos, wb } = hitAtLocal(ev.localX, ev.localY);
        const fx =
          ev.tapCount === 2
            ? ctrlBeginWordSelectionDrag(wb[0], wb[1])
            : ctrlBeginSelectionDrag(pos.offset, pos.affinity);
        applyEffects(fx, false);
        return;
      }

      if (ev.type === SelectionGestureType.DragUpdate) {
        lastPointerLocalX = ev.localX;
        lastPointerLocalY = ev.localY;
        const { pos, wb } = hitAtLocal(ev.localX, ev.localY);
        const fx = ctrlUpdateSelectionDrag(pos.offset, pos.affinity, wb[0], wb[1]);
        setAutoScroll(ctrlAutoScrollVelocity(ev.localX, viewportWidthVal()));
        applyEffects(fx, false);
        return;
      }

      if (ev.type === SelectionGestureType.DragEnd) {
        selectionDragActive = false;
        clearAutoScroll();
        const fx = ctrlEndSelectionDrag();
        applyEffects(fx, false);
        return;
      }

      if (ev.type === SelectionGestureType.SecondaryClick) {
        if (!foc) props.onFocus?.();
        handles(TextInputHandleVisibility.None);
        magnifierVisible(false);
        const { pos } = hitAtLocal(ev.localX, ev.localY);
        const lo = Math.min(val().selectionBase, val().selectionExtent);
        const hi = Math.max(val().selectionBase, val().selectionExtent);
        if (lo === hi || pos.offset < lo || pos.offset > hi) {
          const fx = ctrlSelectPosition(pos.offset, pos.affinity, false);
          applyEffects(fx, true);
          const clickPt = mapNodeLocalPointToScreen(
            viewportNode(),
            rt.viewportId,
            ev.localX,
            textTopY(),
            originXVal(),
            originYVal(),
          );
          showNativeMenu(clampScreenRect(clickPt.x, clickPt.y, 2, lineH()));
        } else {
          syncScrollAndVisuals(false);
          showNativeMenu();
        }
        return;
      }

      if (ev.type === SelectionGestureType.PanUpdate) {
        const sr = ctrlPanViewportScroll(ev.deltaX, viewportWidthVal(), contentWidth);
        if (sr.changed) {
          val(ctrlValue());
          syncScrollAndVisuals(false);
          updateNativeMenuAnchorIfOpen();
        }
        return;
      }
      return;
    }

    // --- Mobile Touch / Stylus ---
    if (ev.type === SelectionGestureType.TapDown) {
      wasFocusedAtTapDown = foc;
      lastPointerLocalX = ev.localX;
      lastPointerLocalY = ev.localY;
      return;
    }

    if (ev.type === SelectionGestureType.TapUp) {
      const alreadyFocused = wasFocusedAtTapDown && foc;
      if (!foc) props.onFocus?.();
      const { pos, wb } = hitAtLocal(ev.localX, ev.localY);
      if (ev.tapCount >= 2) {
        const fx = ctrlSelectWord(wb[0], wb[1]);
        handles(
          val().text.length > 0 ? TextInputHandleVisibility.Range : TextInputHandleVisibility.None,
        );
        magnifierVisible(false);
        hostIo()?.hapticImpact?.(HapticStyle.Selection);
        applyEffects(fx, true);
        showNativeMenu();
      } else if (
        !ro &&
        alreadyFocused &&
        val().selectionBase === val().selectionExtent &&
        Math.abs(val().selectionExtent - pos.offset) <= 1
      ) {
        handles(
          val().text.length > 0
            ? TextInputHandleVisibility.CaretOnly
            : TextInputHandleVisibility.None,
        );
        magnifierVisible(false);
        resetCaretSolid();
        syncScrollAndVisuals(false);
        if (menuOpen()) {
          hideNativeMenu();
        } else {
          showNativeMenu();
        }
      } else {
        const fx = ctrlSelectPosition(pos.offset, pos.affinity, false);
        handles(
          !ro && val().text.length > 0
            ? TextInputHandleVisibility.CaretOnly
            : TextInputHandleVisibility.None,
        );
        hideNativeMenu();
        magnifierVisible(false);
        applyEffects(fx, true);
      }
      wasFocusedAtTapDown = true;
      return;
    }

    if (ev.type === SelectionGestureType.LongPressStart) {
      if (!foc) props.onFocus?.();
      selectionDragActive = true;
      lastPointerLocalX = ev.localX;
      lastPointerLocalY = ev.localY;
      const { pos, wb } = hitAtLocal(ev.localX, ev.localY);
      ctrlSelectWord(wb[0], wb[1]);
      const fx = ctrlBeginWordSelectionDrag(wb[0], wb[1]);
      handles(
        val().text.length > 0 ? TextInputHandleVisibility.Range : TextInputHandleVisibility.None,
      );
      hideNativeMenu();
      magnifierVisible(val().text.length > 0);
      updateMagnifierState(ev.localX, ev.localY, pos.offset);
      hostIo()?.hapticImpact?.(HapticStyle.Selection);
      applyEffects(fx, true);
      return;
    }

    if (ev.type === SelectionGestureType.LongPressMove) {
      lastPointerLocalX = ev.localX;
      lastPointerLocalY = ev.localY;
      const { pos, wb } = hitAtLocal(ev.localX, ev.localY);
      const fx = ctrlUpdateSelectionDrag(pos.offset, pos.affinity, wb[0], wb[1]);
      hideNativeMenu();
      magnifierVisible(val().text.length > 0);
      updateMagnifierState(ev.localX, ev.localY, pos.offset);
      setAutoScroll(ctrlAutoScrollVelocity(ev.localX, viewportWidthVal()));
      applyEffects(fx, false);
      return;
    }

    if (ev.type === SelectionGestureType.LongPressEnd) {
      selectionDragActive = false;
      clearAutoScroll();
      const fx = ctrlEndSelectionDrag();
      val(ctrlValue());
      magnifierVisible(false);
      const hasRange = val().selectionBase !== val().selectionExtent;
      handles(
        val().text.length === 0
          ? TextInputHandleVisibility.None
          : hasRange
            ? TextInputHandleVisibility.Range
            : ro
              ? TextInputHandleVisibility.None
              : TextInputHandleVisibility.CaretOnly,
      );
      applyEffects(fx, false);
      if (hasRange || !ro) {
        showNativeMenu();
      } else {
        hideNativeMenu();
      }
      return;
    }

    if (ev.type === SelectionGestureType.PanStart) {
      hideNativeMenu();
      magnifierVisible(false);
      syncScrollAndVisuals(false);
      return;
    }

    if (ev.type === SelectionGestureType.PanUpdate) {
      const sr = ctrlPanViewportScroll(ev.deltaX, viewportWidthVal(), contentWidth);
      if (sr.changed) {
        val(ctrlValue());
        syncScrollAndVisuals(false);
      }
      return;
    }

    if (ev.type === SelectionGestureType.DragStart) {
      if (!foc) props.onFocus?.();
      selectionDragActive = true;
      hideNativeMenu();
      lastPointerLocalX = ev.localX;
      lastPointerLocalY = ev.localY;
      const { pos, wb } = hitAtLocal(ev.localX, ev.localY);
      const fx =
        ev.tapCount === 2
          ? ctrlBeginWordSelectionDrag(wb[0], wb[1])
          : ctrlBeginSelectionDrag(pos.offset, pos.affinity);
      magnifierVisible(val().text.length > 0);
      updateMagnifierState(ev.localX, ev.localY, pos.offset);
      applyEffects(fx, false);
      return;
    }

    if (ev.type === SelectionGestureType.DragUpdate) {
      lastPointerLocalX = ev.localX;
      lastPointerLocalY = ev.localY;
      const { pos, wb } = hitAtLocal(ev.localX, ev.localY);
      const fx = ctrlUpdateSelectionDrag(pos.offset, pos.affinity, wb[0], wb[1]);
      magnifierVisible(val().text.length > 0);
      updateMagnifierState(ev.localX, ev.localY, pos.offset);
      setAutoScroll(ctrlAutoScrollVelocity(ev.localX, viewportWidthVal()));
      applyEffects(fx, false);
      return;
    }

    if (ev.type === SelectionGestureType.DragEnd) {
      selectionDragActive = false;
      clearAutoScroll();
      const fx = ctrlEndSelectionDrag();
      val(ctrlValue());
      magnifierVisible(false);
      const hasRange = val().selectionBase !== val().selectionExtent;
      handles(
        val().text.length === 0
          ? TextInputHandleVisibility.None
          : hasRange
            ? TextInputHandleVisibility.Range
            : TextInputHandleVisibility.CaretOnly,
      );
      applyEffects(fx, false);
      if (hasRange) {
        showNativeMenu();
      } else {
        hideNativeMenu();
      }
    }
  }

  const viewportInteractive = useInteractive(s, rt.interactions, {
    trackPress: false,
    trackHover: true,
  });

  function buildCharMetrics(text: string): {
    characterPositions?: number[];
    characterWidths?: number[];
  } {
    if (text.length === 0 || text.length > 256) return {};
    const characterPositions: number[] = [];
    const characterWidths: number[] = [];
    let u16 = 0;
    for (const ch of text) {
      const [x0] = queryCaretRect(u16, TextAffinity.Downstream);
      const [x1] = queryCaretRect(u16 + ch.length, TextAffinity.Upstream);
      characterPositions.push(x0);
      characterWidths.push(Math.max(0, x1 - x0));
      u16 += ch.length;
    }
    return { characterPositions, characterWidths };
  }

  function syncInputA11y(): void {
    const handle = viewportNode();
    if (!handle) return;
    const text = val().text;
    const ro = readOnlyVal();
    const ph = placeholderVal();
    const anchorOffset = utf16ToUtf8Offset(text, val().selectionBase);
    const focusOffset = utf16ToUtf8Offset(text, val().selectionExtent);
    const metrics = buildCharMetrics(text);
    setA11yNode(
      handle,
      {
        role: a11yRoleVal(),
        label: a11yLabelVal() ?? (ph || 'Text input'),
        value: text,
        placeholder: ph || undefined,
        readOnly: ro,
        actions: ro
          ? [A11yAction.Focus, A11yAction.SetTextSelection]
          : [A11yAction.Focus, A11yAction.SetValue, A11yAction.SetTextSelection],
        textRuns: [
          {
            text,
            bounds: [0, 0, Math.max(1, viewportWidthVal()), Math.max(1, heightVal())],
            ...metrics,
          },
        ],
        textSelection: {
          anchorRun: 0,
          anchorOffset,
          focusRun: 0,
          focusOffset,
        },
      },
      {
        onFocus: () => {
          props.onFocus?.();
        },
        onSetValue: (nextVal) => {
          if (readOnlyVal()) return;
          const nextStr = String(nextVal);
          if (nextStr !== val().text) {
            props.onUpdateModelValue?.(nextStr);
          }
        },
        onSetTextSelection: ({ anchorOffset: aBytes, focusOffset: fBytes }) => {
          const a16 = utf8ToUtf16Offset(val().text, aBytes);
          const f16 = utf8ToUtf16Offset(val().text, fBytes);
          ctrlSelectPosition(a16, TextAffinity.Downstream, false);
          const fx = ctrlSelectPosition(f16, TextAffinity.Downstream, true);
          applyEffects(fx, true);
        },
      },
      viewportA11yToken,
    );
    if (focusedVal()) {
      setA11yFocus(handle);
    }
  }

  const attachViewportNode: NodeAttachment = (handle: NodeHandle) => {
    const token = claimA11yToken(handle);
    viewportNode(handle);
    viewportA11yToken = token;
    const unregisterGesture = rt.interactions.registerSelectionGestureScoped(
      handle,
      onSelectionGesture,
    );
    hostIo()?.registerTextSelectionTarget?.(handle, !readOnlyVal());
    syncInputA11y();
    if (focusedVal() && !readOnlyVal()) {
      reportImeCaretRect();
    }
    uiRevision(uiRevision() + 1);

    return () => {
      removeA11yNode(handle, token);
      clearAutoScroll();
      hostIo()?.unregisterTextSelectionTarget?.(handle);
      unregisterGesture();
      if (viewportNode() === handle) {
        viewportNode(null);
      }
      if (viewportA11yToken === token) {
        viewportA11yToken = undefined;
      }
    };
  };

  const viewportAttach: readonly NodeAttachment[] = [
    viewportInteractive.attach,
    attachViewportNode,
  ];

  watch(
    s,
    () =>
      [
        val().text,
        val().selectionBase,
        val().selectionExtent,
        focusedVal(),
        placeholderVal(),
        readOnlyVal(),
        a11yLabelVal(),
        a11yRoleVal(),
      ] as const,
    () => syncInputA11y(),
    { equals: shallowArrayEqual },
  );

  watch(
    s,
    () => viewportInteractive.hovered(),
    (inside) => {
      isHovered = inside;
      hostIo()?.setCursor?.(inside ? HostCursorKind.IBeam : HostCursorKind.Default);
    },
  );

  function onHandleDragStart(kind: TextInputHandleKind): void {
    handleDragActive = kind;
    hideNativeMenu();
    const lo = Math.min(val().selectionBase, val().selectionExtent);
    const hi = Math.max(val().selectionBase, val().selectionExtent);
    const activeOff =
      kind === TextInputHandleKind.Start
        ? lo
        : kind === TextInputHandleKind.End
          ? hi
          : val().selectionExtent;
    const [cx, cy] = queryCaretRect(activeOff, val().affinity);
    magnifierVisible(val().text.length > 0);
    updateMagnifierState(cx - val().scrollX, textTopY() + cy + lineH() * 0.5, activeOff);
    hostIo()?.hapticImpact?.(HapticStyle.Selection);
    const fx = ctrlBeginHandleDrag(kind);
    applyEffects(fx, false);
  }

  function onHandleDragMove(payload: HandleDragMovePayload): void {
    lastPointerLocalX = payload.localX;
    lastPointerLocalY = payload.localY;
    const paraX = payload.localX + val().scrollX;
    const pos = queryHitTestPosition(paraX, lineH() * 0.5);
    const fx = ctrlUpdateHandleDrag(pos.offset, pos.affinity);
    magnifierVisible(val().text.length > 0);
    updateMagnifierState(payload.localX, textTopY() + lineH() * 0.5, pos.offset);
    setAutoScroll(ctrlAutoScrollVelocity(payload.localX, viewportWidthVal()));
    applyEffects(fx, true);
  }

  function onHandleDragEnd(_kind: TextInputHandleKind): void {
    handleDragActive = null;
    clearAutoScroll();
    magnifierVisible(false);
    const fx = ctrlEndHandleDrag();
    val(ctrlValue());
    const hasRange = val().selectionBase !== val().selectionExtent;
    handles(
      val().text.length === 0
        ? TextInputHandleVisibility.None
        : hasRange
          ? TextInputHandleVisibility.Range
          : readOnlyVal()
            ? TextInputHandleVisibility.None
            : TextInputHandleVisibility.CaretOnly,
    );
    applyEffects(fx, false);
    if (hasRange) {
      showNativeMenu();
    } else {
      hideNativeMenu();
    }
  }

  function onHandleDragCancel(_kind: TextInputHandleKind): void {
    handleDragActive = null;
    clearAutoScroll();
    magnifierVisible(false);
    const fx = ctrlEndHandleDrag();
    applyEffects(fx, false);
  }

  const showPlaceholder = computed(
    () => val().text.length === 0 && val().composingStart === null && placeholderVal().length > 0,
  );

  const overlayHandles = computed<TextInputHandleVisibility>(() =>
    focusedVal() ? handles() : TextInputHandleVisibility.None,
  );
  const overlayMagnifierVisible = computed(() => focusedVal() && magnifierVisible());

  const selectionAnchors = computed<{
    caret: SelectionAnchorPoint;
    start: SelectionAnchorPoint;
    end: SelectionAnchorPoint;
  }>(() => {
    const v = val();
    const _rev = v.revision + uiRevision();
    const ty = textTopY();
    const vw = viewportWidthVal();
    const clampLocalX = (paraX: number) => Math.max(0, Math.min(vw, paraX - v.scrollX));

    const [cx, cy, _cw, ch] = queryCaretRect(v.selectionExtent, v.affinity);
    const caret: SelectionAnchorPoint = {
      x: clampLocalX(cx),
      y: ty + cy,
      height: Math.max(14, ch),
    };

    const selStart = Math.min(v.selectionBase, v.selectionExtent);
    const selEnd = Math.max(v.selectionBase, v.selectionExtent);
    if (selStart < selEnd) {
      const eps = querySelectionEndpoints(selStart, selEnd);
      if (eps) {
        const [first, last] = eps;
        return {
          caret,
          start: {
            x: clampLocalX(first[0]),
            y: ty + first[1],
            height: Math.max(14, first[3] - first[1]),
          },
          end: {
            x: clampLocalX(last[2]),
            y: ty + last[1],
            height: Math.max(14, last[3] - last[1]),
          },
        };
      }
      const [sx, sy, _sw, sh] = queryCaretRect(selStart, TextAffinity.Downstream);
      const [ex, ey, _ew, eh] = queryCaretRect(selEnd, TextAffinity.Upstream);
      return {
        caret,
        start: { x: clampLocalX(sx), y: ty + sy, height: Math.max(14, sh) },
        end: { x: clampLocalX(ex), y: ty + ey, height: Math.max(14, eh) },
      };
    }

    return { caret, start: caret, end: caret };
  });

  const overlayRevision = computed(() => val().revision + uiRevision());

  const viewportStyle = computed<TaffyStyle>(() => {
    const t = taffy();
    const st = t.Style.default();
    st.display = t.Display.Flex;
    st.flexDirection = t.FlexDirection.Row;
    st.alignItems = t.AlignItems.Center;
    st.flexShrink = 0;
    st.size.width = t.Dimension.length(Math.max(1, viewportWidthVal()));
    st.size.height = t.Dimension.length(Math.max(1, heightVal()));
    st.overflow.x = t.Overflow.Hidden;
    st.overflow.y = t.Overflow.Hidden;
    return st;
  });

  const viewportVisual = computed(() => {
    const vw = Math.max(1, viewportWidthVal());
    const vh = Math.max(1, heightVal());
    const uPic = underlayPic();
    const oPic = overlayPic();
    return makeVisual({
      shape: rectShape(0, 0, vw, vh),
      clip: ClipScope.ContentAndChildren,
      hit: HitMode.Auto,
      underlay: uPic ? [pictureOp(uPic, { bounds: envelopeBounds([0, 0, vw, vh]) })] : undefined,
      overlay: oPic ? [pictureOp(oPic, { bounds: envelopeBounds([0, 0, vw, vh]) })] : undefined,
    });
  });

  const innerTextBoxStyle = computed(() =>
    widgetAbsBox(0, textTopY(), Math.max(1, viewportWidthVal()), lineH()),
  );

  const fallbackTextVisual = computed(() => {
    const fb = fallbackTextPic();
    if (textApi || !fb) return undefined;
    return makeVisual({
      hit: HitMode.PassThroughSelf,
      content: [
        pictureOp(fb, {
          matrix: scrollMatrixSlot.handle,
          bounds: envelopeBounds([-4, -4, viewportWidthVal() + 8, lineH() + 8]),
        }),
      ],
    });
  });

  watch(s, modelValueVal, (next) => {
    if (next !== val().text) {
      hideNativeMenu();
      if (next.length === 0) {
        handles(TextInputHandleVisibility.None);
        magnifierVisible(false);
      }
      const fx = ctrlSetText(next);
      applyEffects(fx, true);
    }
  });

  watch(s, focusedVal, (nextFocused) => {
    if (nextFocused) {
      externalBlurring = false;
      if (!readOnlyVal()) {
        caretVisible(true);
        openImeIfNeeded();
      }
      if (controllerId !== null) {
        rt.textInputs.setFocused(controllerId, true);
      }
      syncScrollAndVisuals(true);
    } else {
      selectionDragActive = false;
      handleDragActive = null;
      clearAutoScroll();
      caretVisible(false);
      handles(TextInputHandleVisibility.None);
      hideNativeMenu();
      magnifierVisible(false);
      if (isHovered) {
        isHovered = false;
        hostIo()?.setCursor?.(HostCursorKind.Default);
      }
      closeImeIfNeeded();
      if (externalBlurring) {
        externalBlurring = false;
      } else {
        props.onBlur?.();
      }
      if (controllerId !== null) {
        rt.textInputs.setFocused(controllerId, false);
      }
      syncScrollAndVisuals(false);
    }
  });

  watch(
    s,
    () =>
      [schemeVal(), effectiveFontSize(), rt.highContrast?.() ?? false, fontFamilyVal()] as const,
    () => {
      syncParagraphText(val().text, true);
      updateParagraphNodeVisual();
      syncScrollAndVisuals(true);
    },
    { equals: shallowArrayEqual },
  );

  watch(
    s,
    () => [viewportWidthVal(), heightVal(), originXVal(), originYVal()] as const,
    () => {
      updateParagraphNodeVisual();
      syncScrollAndVisuals(true);
      updateNativeMenuAnchorIfOpen();
    },
    { equals: shallowArrayEqual },
  );

  // Initial paint & IME open when initially focused
  untrack(() => {
    if (!textApi && val().text.length > 0) {
      rebuildFallbackTextPic(val().text);
    }
    if (focusedVal() && !readOnlyVal()) {
      openImeIfNeeded();
    }
    rebuildOverlayPicture();
    rt.textInputs.syncPublicFrom(delegate);
  });

  s.onCleanup(() => {
    hideNativeMenu();
    clearAutoScroll();
    closeImeIfNeeded();
    if (controllerId !== null) {
      rt.textInputs.unregister(controllerId);
    }
    if (isHovered) {
      isHovered = false;
      hostIo()?.setCursor?.(HostCursorKind.Default);
    }
    const vpNode = viewportNode();
    if (vpNode) {
      removeA11yNode(vpNode, viewportA11yToken);
      viewportA11yToken = undefined;
      hostIo()?.unregisterTextSelectionTarget?.(vpNode);
      rt.interactions.unregisterSelectionGesture(vpNode);
      viewportNode(null);
    }
    if (textInputApi && controllerId !== null) {
      const id = controllerId;
      controllerId = null;
      textInputApi.destroy(id);
    } else if (fallbackCtrl && controllerId !== null) {
      controllerId = null;
      fallbackCtrl.destroy();
    }
    if (textApi && paragraphNode !== null) {
      if (engine().containsNode(paragraphNode)) {
        engine().setVisual(paragraphNode, {});
      }
      if (paragraphId !== null) {
        const pid = paragraphId;
        paragraphId = null;
        textApi.destroyParagraph(pid, paragraphNode);
      }
    }
    const toDispose = [paragraphPic, underlayPic(), overlayPic(), fallbackTextPic()];
    paragraphPic = null;
    underlayPic(null);
    overlayPic(null);
    fallbackTextPic(null);
    deferDisposePictures(toDispose);
  });

  const passThroughVisual = makeVisual({ hit: HitMode.PassThroughSelf });

  return Fragment([
    LimNode(
      {
        style: viewportStyle,
        visual: viewportVisual,
        attach: viewportAttach,
      },
      textApi
        ? LimNode({
            style: innerTextBoxStyle,
            attach: attachParagraphNode,
          })
        : LimNode({
            style: innerTextBoxStyle,
            visual: fallbackTextVisual,
          }),
      Show({
        when: showPlaceholder,
        children: (branchScope) =>
          LimNode(
            { style: innerTextBoxStyle, visual: fixed(passThroughVisual) },
            LimText(branchScope, {
              text: placeholderVal,
              fontFamily: fontFamilyVal,
              fontSize: fontSizeVal,
              color: () => pal().inkTertiary,
              maxLines: fixed(1),
              a11yHidden: fixed(true),
            }),
          ),
      }),
    ),
    LimSelectionOverlay(s, {
      anchorNode: viewportNode,
      fallbackOriginX: originXVal,
      fallbackOriginY: originYVal,
      caretAnchor: () => selectionAnchors().caret,
      startAnchor: () => selectionAnchors().start,
      endAnchor: () => selectionAnchors().end,
      handles: overlayHandles,
      magnifierVisible: overlayMagnifierVisible,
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
