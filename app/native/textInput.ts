/**
 * Native text input controller wrapper over `globalThis.__lim_text_input`
 * (`lim-text-input-rquickjs`).
 *
 * Gracefully degrades to a UTF-16 surrogate-safe pure-JS controller when
 * `__lim_text_input` is absent (e.g. headless Bun unit tests), guarantees
 * idempotent destruction, and automatically binds teardown to the owning `Scope`.
 */

import type { NodeHandle, SlotHandle, SlotKind } from '@lim/ui-core';
import type { Scope } from '@lim/signals-runtime';

export type TextAffinity = 'upstream' | 'downstream';
export type SelectionHandleKind = 'caret' | 'start' | 'end';

export interface TextInputHostFocusOptions {
  readonly caretSlot?: SlotHandle<SlotKind.Vec4>;
  readonly multiline: boolean;
  readonly search: boolean;
  readonly suppressSoftKeyboard?: boolean | undefined;
  readonly richEmotes?: boolean | undefined;
  readonly sending?: boolean | undefined;
  readonly placeholder: string;
  readonly fontSize: number;
  readonly inkArgb: number;
  readonly mutedArgb: number;
}

export type TextInputHostEvent =
  | { readonly kind: 'imeSync'; readonly controllerId: number }
  | { readonly kind: 'submit'; readonly controllerId: number }
  | { readonly kind: 'blur'; readonly controllerId: number }
  | { readonly kind: 'focus'; readonly controllerId: number };

export interface TextInputHostListener {
  readonly onHostImeSync: () => void;
  readonly onHostSubmit: () => void;
  readonly onHostBlur: () => void;
  readonly onHostFocus?: (() => void) | undefined;
}

export interface TextDocumentConfig {
  readonly multiline?: boolean | undefined;
  readonly readOnly?: boolean | undefined;
  readonly obscure?: boolean | undefined;
  readonly maxUtf16Len?: number | undefined;
  readonly maxUndoSteps?: number | undefined;
}

export interface TextEditingSnapshot {
  readonly text: string;
  readonly selectionBase: number;
  readonly selectionExtent: number;
  readonly affinity: TextAffinity;
  readonly composingStart: number | null;
  readonly composingEnd: number | null;
  readonly scrollX: number;
  readonly canUndo: boolean;
  readonly canRedo: boolean;
  readonly revision: number;
}

export interface TextEditEffects {
  readonly textChanged: boolean;
  readonly selectionChanged: boolean;
  readonly composingChanged: boolean;
  readonly syncToIme: boolean;
  readonly clipboardWrite: string | null;
  readonly requestPaste: boolean;
}

export interface ViewportScrollResult {
  readonly changed: boolean;
  readonly scrollX: number;
}

export type TextEditActionName =
  | 'insertText'
  | 'paste'
  | 'deleteBackward'
  | 'deleteForward'
  | 'deleteWordBackward'
  | 'deleteWordForward'
  | 'deleteToLineStart'
  | 'deleteToLineEnd'
  | 'moveLeft'
  | 'moveRight'
  | 'moveWordLeft'
  | 'moveWordRight'
  | 'moveLineStart'
  | 'moveLineEnd'
  | 'moveDocStart'
  | 'moveDocEnd'
  | 'selectAll'
  | 'collapseSelection'
  | 'copy'
  | 'cut'
  | 'undo'
  | 'redo';

export interface LimTextInputGlobal {
  create(config?: TextDocumentConfig): number;
  destroy(id: number): boolean;
  value(id: number): TextEditingSnapshot;
  setText(id: number, text: string): TextEditEffects;
  setValue(
    id: number,
    text: string,
    base: number,
    extent: number,
    affinity?: TextAffinity,
    compStart?: number | null,
    compEnd?: number | null,
  ): TextEditEffects;
  applyImeValue(
    id: number,
    text: string,
    base: number,
    extent: number,
    affinity?: TextAffinity,
    compStart?: number | null,
    compEnd?: number | null,
  ): TextEditEffects;
  applyAction(id: number, actionName: TextEditActionName, payload?: unknown): TextEditEffects;
  selectPosition(
    id: number,
    offset: number,
    affinity?: TextAffinity,
    extend?: boolean,
  ): TextEditEffects;
  selectWord(id: number, start: number, end: number): TextEditEffects;
  beginSelectionDrag(id: number, offset: number, affinity?: TextAffinity): TextEditEffects;
  beginWordSelectionDrag(id: number, start: number, end: number): TextEditEffects;
  updateSelectionDrag(
    id: number,
    offset: number,
    affinity?: TextAffinity,
    wordStart?: number | null,
    wordEnd?: number | null,
  ): TextEditEffects;
  endSelectionDrag(id: number): TextEditEffects;
  beginHandleDrag(id: number, handle: SelectionHandleKind): TextEditEffects;
  updateHandleDrag(id: number, offset: number, affinity?: TextAffinity): TextEditEffects;
  endHandleDrag(id: number): TextEditEffects;
  clampViewportScroll(
    id: number,
    viewportW: number,
    contentW: number,
    caretX: number,
    caretW: number,
  ): ViewportScrollResult;
  panViewportScroll(
    id: number,
    deltaX: number,
    viewportW: number,
    contentW: number,
  ): ViewportScrollResult;
  autoScrollVelocity(localX: number, viewportW: number): number;
  stepAutoScroll(
    id: number,
    dtSecs: number,
    velocity: number,
    viewportW: number,
    contentW: number,
  ): ViewportScrollResult;
  focus?(id: number, node: NodeHandle, options: TextInputHostFocusOptions): void;
  blur?(id: number): void;
  detach?(id?: number | null): void;
  notifyProgrammaticSync?(id: number): void;
  usesNativeEditor?(): boolean;
}

export interface TextInputControllerHandle {
  readonly id: number | null;
  value(): TextEditingSnapshot;
  setText(text: string): TextEditEffects;
  setValue(
    text: string,
    base: number,
    extent: number,
    affinity?: TextAffinity,
    compStart?: number | null,
    compEnd?: number | null,
  ): TextEditEffects;
  applyImeValue(
    text: string,
    base: number,
    extent: number,
    affinity?: TextAffinity,
    compStart?: number | null,
    compEnd?: number | null,
  ): TextEditEffects;
  applyAction(actionName: TextEditActionName, payload?: unknown): TextEditEffects;
  selectPosition(offset: number, affinity?: TextAffinity, extend?: boolean): TextEditEffects;
  selectWord(start: number, end: number): TextEditEffects;
  beginSelectionDrag(offset: number, affinity?: TextAffinity): TextEditEffects;
  beginWordSelectionDrag(start: number, end: number): TextEditEffects;
  updateSelectionDrag(
    offset: number,
    affinity?: TextAffinity,
    wordStart?: number | null,
    wordEnd?: number | null,
  ): TextEditEffects;
  endSelectionDrag(): TextEditEffects;
  beginHandleDrag(handle: SelectionHandleKind): TextEditEffects;
  updateHandleDrag(offset: number, affinity?: TextAffinity): TextEditEffects;
  endHandleDrag(): TextEditEffects;
  clampViewportScroll(
    viewportW: number,
    contentW: number,
    caretX: number,
    caretW: number,
  ): ViewportScrollResult;
  panViewportScroll(deltaX: number, viewportW: number, contentW: number): ViewportScrollResult;
  autoScrollVelocity(localX: number, viewportW: number): number;
  stepAutoScroll(
    dtSecs: number,
    velocity: number,
    viewportW: number,
    contentW: number,
  ): ViewportScrollResult;
  focusHost(node: NodeHandle, options: TextInputHostFocusOptions): void;
  blurHost(): void;
  detachHost(): void;
  notifyProgrammaticSync(): void;
  destroy(): void;
}

interface TextInputGlobalScope {
  __lim_text_input?: LimTextInputGlobal | undefined;
}

const g = globalThis as unknown as TextInputGlobalScope;

const hostListeners = new Map<number, TextInputHostListener>();

export function registerTextInputHostListener(
  id: number,
  listener: TextInputHostListener,
): () => void {
  hostListeners.set(id, listener);
  return () => {
    if (hostListeners.get(id) === listener) {
      hostListeners.delete(id);
    }
  };
}

export function dispatchTextInputHostEvent(event: TextInputHostEvent): boolean {
  const listener = hostListeners.get(event.controllerId);
  if (listener === undefined) {
    return false;
  }
  switch (event.kind) {
    case 'imeSync':
      listener.onHostImeSync();
      return true;
    case 'submit':
      listener.onHostSubmit();
      return true;
    case 'blur':
      listener.onHostBlur();
      return true;
    case 'focus':
      listener.onHostFocus?.();
      return true;
  }
}

export function clearTextInputHostListeners(): void {
  hostListeners.clear();
}

export const EMPTY_TEXT_EDIT_EFFECTS: TextEditEffects = Object.freeze({
  textChanged: false,
  selectionChanged: false,
  composingChanged: false,
  syncToIme: false,
  clipboardWrite: null,
  requestPaste: false,
});

const INITIAL_SNAPSHOT: TextEditingSnapshot = Object.freeze({
  text: '',
  selectionBase: 0,
  selectionExtent: 0,
  affinity: 'downstream',
  composingStart: null,
  composingEnd: null,
  scrollX: 0,
  canUndo: false,
  canRedo: false,
  revision: 0,
});

const AUTO_SCROLL_EDGE_DP = 14;
const CARET_SCROLL_MARGIN_DP = 4;
const DEFAULT_MAX_UNDO_STEPS = 64;

export function hostTextInput(): LimTextInputGlobal | null {
  return g.__lim_text_input ?? null;
}

export function usesNativeEditor(): boolean {
  return g.__lim_text_input?.usesNativeEditor?.() === true;
}

export function detachActiveHostTextInput(): void {
  g.__lim_text_input?.detach?.(null);
}

function buildNativeConfig(config?: TextDocumentConfig): TextDocumentConfig | undefined {
  if (config === undefined) return undefined;
  const out: {
    multiline?: boolean;
    readOnly?: boolean;
    obscure?: boolean;
    maxUtf16Len?: number;
    maxUndoSteps?: number;
  } = {};
  if (config.multiline !== undefined) out.multiline = config.multiline;
  if (config.readOnly !== undefined) out.readOnly = config.readOnly;
  if (config.obscure !== undefined) out.obscure = config.obscure;
  if (config.maxUtf16Len !== undefined) out.maxUtf16Len = config.maxUtf16Len;
  if (config.maxUndoSteps !== undefined) out.maxUndoSteps = config.maxUndoSteps;
  return out;
}

// ---------------------------------------------------------------------------
// UTF-16 Surrogate-Safe Helpers (1:1 parity with `lim-text-input`)
// ---------------------------------------------------------------------------

function isHighSurrogate(code: number): boolean {
  return code >= 0xd800 && code <= 0xdbff;
}

function isLowSurrogate(code: number): boolean {
  return code >= 0xdc00 && code <= 0xdfff;
}

function isSurrogateSplit(text: string, offset: number): boolean {
  return (
    offset > 0 &&
    offset < text.length &&
    isHighSurrogate(text.charCodeAt(offset - 1)) &&
    isLowSurrogate(text.charCodeAt(offset))
  );
}

function validateUtf16Offset(text: string, offset: number): void {
  if (
    !Number.isFinite(offset) ||
    !Number.isInteger(offset) ||
    offset < 0 ||
    offset > text.length ||
    isSurrogateSplit(text, offset)
  ) {
    throw new Error(
      'TextInputError: invalid UTF-16 offset (out of bounds or splits surrogate pair)',
    );
  }
}

function validateUtf16Range(text: string, start: number, end: number): void {
  if (
    !Number.isFinite(start) ||
    !Number.isFinite(end) ||
    !Number.isInteger(start) ||
    !Number.isInteger(end) ||
    start < 0 ||
    end < start ||
    end > text.length ||
    isSurrogateSplit(text, start) ||
    isSurrogateSplit(text, end)
  ) {
    throw new Error(
      'TextInputError: invalid UTF-16 range (reversed, out of bounds, or splits surrogate pair)',
    );
  }
}

function clampUtf16Floor(text: string, offset: number): number {
  if (!Number.isFinite(offset) || offset <= 0) return 0;
  const clamped = Math.min(text.length, Math.trunc(offset));
  return isSurrogateSplit(text, clamped) ? clamped - 1 : clamped;
}

function clampUtf16Ceil(text: string, offset: number): number {
  if (!Number.isFinite(offset) || offset <= 0) return 0;
  const clamped = Math.min(text.length, Math.trunc(offset));
  return isSurrogateSplit(text, clamped) ? clamped + 1 : clamped;
}

function truncateUtf16(text: string, maxUnits: number): string {
  const limit = Math.max(0, Math.trunc(maxUnits));
  if (text.length <= limit) return text;
  return text.slice(0, clampUtf16Floor(text, limit));
}

function prevCharUtf16(text: string, offset: number): number {
  const target = Math.max(0, Math.min(text.length, Math.trunc(offset)));
  if (target === 0) return 0;
  const prev = target - 1;
  return isSurrogateSplit(text, prev) ? prev - 1 : prev;
}

function nextCharUtf16(text: string, offset: number): number {
  if (!Number.isFinite(offset) || offset < 0) return 0;
  const start = Math.trunc(offset);
  if (start >= text.length) return text.length;
  const code = text.charCodeAt(start);
  if (
    isHighSurrogate(code) &&
    start + 1 < text.length &&
    isLowSurrogate(text.charCodeAt(start + 1))
  ) {
    return start + 2;
  }
  return start + 1;
}

type CharClass = 'whitespace' | 'word' | 'cjk' | 'emoji' | 'punctuation';

function isCjkCodePoint(cp: number): boolean {
  return (
    (cp >= 0x3040 && cp <= 0x30ff) ||
    (cp >= 0x3400 && cp <= 0x4dbf) ||
    (cp >= 0x4e00 && cp <= 0x9fff) ||
    (cp >= 0xac00 && cp <= 0xd7af) ||
    (cp >= 0xf900 && cp <= 0xfaff) ||
    (cp >= 0x20000 && cp <= 0x2ebef)
  );
}

function isEmojiCodePoint(cp: number): boolean {
  return (
    cp === 0x200d ||
    (cp >= 0x2300 && cp <= 0x23ff) ||
    (cp >= 0x2600 && cp <= 0x27bf) ||
    (cp >= 0xfe0e && cp <= 0xfe0f) ||
    (cp >= 0x1f000 && cp <= 0x1faff)
  );
}

function classifyCodePoint(cp: number): CharClass {
  const ch = String.fromCodePoint(cp);
  if (/\s/.test(ch)) return 'whitespace';
  if (isCjkCodePoint(cp)) return 'cjk';
  if (isEmojiCodePoint(cp)) return 'emoji';
  if (cp === 0x5f || /[0-9A-Za-z\u00C0-\u024F]/.test(ch)) return 'word';
  return 'punctuation';
}

interface ScalarSpan {
  readonly start: number;
  readonly end: number;
  readonly kind: CharClass;
}

function collectSpans(text: string): ScalarSpan[] {
  const spans: ScalarSpan[] = [];
  let i = 0;
  while (i < text.length) {
    const cp = text.codePointAt(i) ?? 0;
    const width = cp > 0xffff ? 2 : 1;
    spans.push({ start: i, end: i + width, kind: classifyCodePoint(cp) });
    i += width;
  }
  return spans;
}

function prevWordUtf16(text: string, offset: number): number {
  const clamped = clampUtf16Floor(text, offset);
  if (clamped === 0) return 0;
  const spans = collectSpans(text);
  let idx = spans.length;
  for (let i = 0; i < spans.length; i++) {
    const span = spans[i];
    if (span !== undefined && span.start >= clamped) {
      idx = i;
      break;
    }
  }
  while (idx > 0 && spans[idx - 1]?.kind === 'whitespace') {
    idx--;
  }
  if (idx === 0) return 0;
  const targetKind = spans[idx - 1]?.kind;
  while (idx > 0 && spans[idx - 1]?.kind === targetKind) {
    idx--;
  }
  return spans[idx]?.start ?? 0;
}

function nextWordUtf16(text: string, offset: number): number {
  const clamped = clampUtf16Floor(text, offset);
  if (clamped >= text.length) return text.length;
  const spans = collectSpans(text);
  let idx = spans.length;
  for (let i = 0; i < spans.length; i++) {
    const span = spans[i];
    if (span !== undefined && span.start >= clamped) {
      idx = i;
      break;
    }
  }
  while (idx < spans.length && spans[idx]?.kind === 'whitespace') {
    idx++;
  }
  if (idx >= spans.length) return text.length;
  const targetKind = spans[idx]?.kind;
  while (idx < spans.length && spans[idx]?.kind === targetKind) {
    idx++;
  }
  return spans[idx]?.start ?? text.length;
}

function wordRangeAtUtf16(text: string, offset: number): readonly [number, number] {
  if (text.length === 0) return [0, 0];
  let anchor = clampUtf16Floor(text, offset);
  if (anchor >= text.length) {
    anchor = prevCharUtf16(text, text.length);
  }
  const spans = collectSpans(text);
  let idx = spans.length - 1;
  for (let i = 0; i < spans.length; i++) {
    const span = spans[i];
    if (span !== undefined && anchor >= span.start && anchor < span.end) {
      idx = i;
      break;
    }
  }
  const anchorSpan = spans[idx];
  if (anchorSpan === undefined) return [text.length, text.length];
  let startIdx = idx;
  while (startIdx > 0 && spans[startIdx - 1]?.kind === anchorSpan.kind) {
    startIdx--;
  }
  let endIdx = idx + 1;
  while (endIdx < spans.length && spans[endIdx]?.kind === anchorSpan.kind) {
    endIdx++;
  }
  return [spans[startIdx]?.start ?? 0, spans[endIdx - 1]?.end ?? text.length];
}

function lineStartUtf16(text: string, offset: number): number {
  const clamped = clampUtf16Floor(text, offset);
  if (clamped === 0) return 0;
  const idx = text.lastIndexOf('\n', clamped - 1);
  return idx === -1 ? 0 : idx + 1;
}

function lineEndUtf16(text: string, offset: number): number {
  const clamped = clampUtf16Floor(text, offset);
  const idx = text.indexOf('\n', clamped);
  return idx === -1 ? text.length : idx;
}

function remapOffsetStripNewlines(original: string, offset: number): number {
  let origU16 = 0;
  let newU16 = 0;
  while (origU16 < original.length) {
    if (origU16 >= offset) return newU16;
    const cp = original.codePointAt(origU16) ?? 0;
    const len = cp > 0xffff ? 2 : 1;
    origU16 += len;
    if (cp !== 0x0a && cp !== 0x0d) {
      newU16 += len;
    }
  }
  return newU16;
}

function maxViewportScroll(viewportW: number, contentW: number): number {
  if (!Number.isFinite(viewportW) || !Number.isFinite(contentW)) return 0;
  return Math.max(0, contentW - viewportW);
}

function computeAutoScrollVelocity(localX: number, viewportW: number): number {
  if (!Number.isFinite(localX) || !Number.isFinite(viewportW) || viewportW <= 0) {
    return 0;
  }
  const edge = Math.min(AUTO_SCROLL_EDGE_DP, viewportW * 0.5);
  if (localX < edge) {
    const depth = Math.max(1, edge - localX);
    return -Math.min(600, 120 + depth * 8);
  }
  if (localX > viewportW - edge) {
    const depth = Math.max(1, localX - (viewportW - edge));
    return Math.min(600, 120 + depth * 8);
  }
  return 0;
}

function parseBoolFlag(payload: unknown, field: string): boolean {
  if (payload === undefined || payload === null) return false;
  if (typeof payload === 'boolean') return payload;
  if (typeof payload === 'object') {
    const prop = (payload as Record<string, unknown>)[field];
    if (prop === undefined || prop === null) return false;
    if (typeof prop === 'boolean') return prop;
  }
  throw new Error(`TypeMismatch: expected boolean or { ${field}: boolean } for action payload`);
}

interface UndoEntry {
  readonly text: string;
  readonly selectionBase: number;
  readonly selectionExtent: number;
  readonly affinity: TextAffinity;
}

type SelectionDragMode =
  | { readonly kind: 'char'; readonly anchor: number }
  | { readonly kind: 'word'; readonly start: number; readonly end: number };

type HandleDragMode =
  | { readonly kind: 'caret' }
  | { readonly kind: 'range'; readonly fixedAnchor: number };

function createFallbackController(config?: TextDocumentConfig): TextInputControllerHandle {
  const multiline = config?.multiline ?? false;
  const readOnly = config?.readOnly ?? false;
  const obscure = config?.obscure ?? false;
  const maxUtf16Len = config?.maxUtf16Len;
  const maxUndoSteps = config?.maxUndoSteps ?? DEFAULT_MAX_UNDO_STEPS;

  let destroyed = false;
  let text = '';
  let selectionBase = 0;
  let selectionExtent = 0;
  let affinity: TextAffinity = 'downstream';
  let composingStart: number | null = null;
  let composingEnd: number | null = null;
  let scrollX = 0;
  let revision = 0;

  const undoStack: UndoEntry[] = [];
  const redoStack: UndoEntry[] = [];
  let preComposingUndo: UndoEntry | null = null;
  let selectionDrag: SelectionDragMode | null = null;
  let handleDrag: HandleDragMode | null = null;

  const snap = (): TextEditingSnapshot => ({
    text,
    selectionBase,
    selectionExtent,
    affinity,
    composingStart,
    composingEnd,
    scrollX,
    canUndo: undoStack.length > 0,
    canRedo: redoStack.length > 0,
    revision,
  });

  const pushBounded = (stack: UndoEntry[], entry: UndoEntry): void => {
    if (maxUndoSteps <= 0) return;
    if (stack.length >= maxUndoSteps) {
      stack.shift();
    }
    stack.push(entry);
  };

  const commitComposingInternal = (): boolean => {
    if (composingStart === null && composingEnd === null) return false;
    composingStart = null;
    composingEnd = null;
    if (preComposingUndo !== null) {
      const prev = preComposingUndo;
      preComposingUndo = null;
      if (prev.text !== text) {
        pushBounded(undoStack, prev);
        redoStack.length = 0;
      }
    }
    return true;
  };

  const sanitizeFullText = (input: string): string => {
    let cleaned = multiline ? input : input.replace(/[\r\n]/g, '');
    if (maxUtf16Len !== undefined) {
      cleaned = truncateUtf16(cleaned, maxUtf16Len);
    }
    return cleaned;
  };

  const sanitizeForRange = (rangeStart: number, rangeEnd: number, input: string): string => {
    let cleaned = multiline ? input : input.replace(/[\r\n]/g, '');
    if (maxUtf16Len !== undefined) {
      const remaining = Math.max(0, text.length - (rangeEnd - rangeStart));
      const budget = Math.max(0, maxUtf16Len - remaining);
      cleaned = truncateUtf16(cleaned, budget);
    }
    return cleaned;
  };

  const sanitizeRange = (start: number, end: number): readonly [number, number] => {
    const lo = Math.min(start, end);
    const hi = Math.max(start, end);
    return [clampUtf16Floor(text, lo), clampUtf16Ceil(text, hi)];
  };

  const applyNavigationKeepDrags = (
    nextBase: number,
    nextExtent: number,
    nextAffinity: TextAffinity,
  ): TextEditEffects => {
    const selChanged =
      nextBase !== selectionBase || nextExtent !== selectionExtent || nextAffinity !== affinity;
    const compChanged = !readOnly && commitComposingInternal();
    selectionBase = nextBase;
    selectionExtent = nextExtent;
    affinity = nextAffinity;

    const changed = selChanged || compChanged;
    if (changed) {
      revision++;
    }
    return {
      textChanged: false,
      selectionChanged: selChanged,
      composingChanged: compChanged,
      syncToIme: !readOnly && changed,
      clipboardWrite: null,
      requestPaste: false,
    };
  };

  const applyNavigation = (
    nextBase: number,
    nextExtent: number,
    nextAffinity: TextAffinity = 'downstream',
  ): TextEditEffects => {
    selectionDrag = null;
    handleDrag = null;
    return applyNavigationKeepDrags(nextBase, nextExtent, nextAffinity);
  };

  const replaceRangeAction = (
    targetStart: number,
    targetEnd: number,
    input: string,
  ): TextEditEffects => {
    validateUtf16Range(text, targetStart, targetEnd);
    const sanitized = sanitizeForRange(targetStart, targetEnd, input);
    const hadComposing = composingStart !== null || composingEnd !== null;
    const oldSliceSame = text.slice(targetStart, targetEnd) === sanitized;
    const nextCaret = targetStart + sanitized.length;

    if (
      oldSliceSame &&
      !hadComposing &&
      selectionBase === nextCaret &&
      selectionExtent === nextCaret &&
      affinity === 'downstream'
    ) {
      return EMPTY_TEXT_EDIT_EFFECTS;
    }

    const undoSnapshot: UndoEntry = preComposingUndo ?? {
      text,
      selectionBase,
      selectionExtent,
      affinity,
    };
    preComposingUndo = null;

    const prevBase = selectionBase;
    const prevExtent = selectionExtent;
    const prevAff = affinity;

    text = text.slice(0, targetStart) + sanitized + text.slice(targetEnd);
    composingStart = null;
    composingEnd = null;
    selectionBase = nextCaret;
    selectionExtent = nextCaret;
    affinity = 'downstream';
    selectionDrag = null;
    handleDrag = null;

    const textChanged = !oldSliceSame;
    if (undoSnapshot.text !== text) {
      pushBounded(undoStack, undoSnapshot);
      redoStack.length = 0;
    }

    const selectionChanged =
      selectionBase !== prevBase || selectionExtent !== prevExtent || affinity !== prevAff;
    const composingChanged = hadComposing;
    const changed = textChanged || selectionChanged || composingChanged;
    if (changed) {
      revision++;
    }
    return {
      textChanged,
      selectionChanged,
      composingChanged,
      syncToIme: changed,
      clipboardWrite: null,
      requestPaste: false,
    };
  };

  const applyDelete = (
    rangeForCollapsed: (curText: string, pos: number) => readonly [number, number],
  ): TextEditEffects => {
    if (readOnly) {
      throw new Error('TextInputError: text input is read-only');
    }
    const lo = Math.min(selectionBase, selectionExtent);
    const hi = Math.max(selectionBase, selectionExtent);
    const [delStart, delEnd] = lo < hi ? [lo, hi] : rangeForCollapsed(text, lo);
    if (delStart >= delEnd && composingStart === null && composingEnd === null) {
      return EMPTY_TEXT_EDIT_EFFECTS;
    }
    return replaceRangeAction(delStart, delEnd, '');
  };

  const applyHistoryStep = (isUndo: boolean): TextEditEffects => {
    if (readOnly) {
      throw new Error('TextInputError: text input is read-only');
    }
    const target = isUndo ? undoStack.pop() : redoStack.pop();
    if (target === undefined) {
      return EMPTY_TEXT_EDIT_EFFECTS;
    }
    const current: UndoEntry = { text, selectionBase, selectionExtent, affinity };
    if (isUndo) {
      pushBounded(redoStack, current);
    } else {
      pushBounded(undoStack, current);
    }

    const textChanged = target.text !== text;
    const selectionChanged =
      target.selectionBase !== selectionBase ||
      target.selectionExtent !== selectionExtent ||
      target.affinity !== affinity;
    const composingChanged = composingStart !== null || composingEnd !== null;

    text = target.text;
    selectionBase = target.selectionBase;
    selectionExtent = target.selectionExtent;
    affinity = target.affinity;
    composingStart = null;
    composingEnd = null;
    preComposingUndo = null;
    selectionDrag = null;
    handleDrag = null;

    const changed = textChanged || selectionChanged || composingChanged;
    if (changed) {
      revision++;
    }
    return {
      textChanged,
      selectionChanged,
      composingChanged,
      syncToIme: changed,
      clipboardWrite: null,
      requestPaste: false,
    };
  };

  const parseComposingPair = (
    cStart?: number | null,
    cEnd?: number | null,
  ): readonly [number, number] | null => {
    const hasStart = cStart !== undefined && cStart !== null;
    const hasEnd = cEnd !== undefined && cEnd !== null;
    if (!hasStart && !hasEnd) return null;
    if (hasStart && hasEnd) return [cStart, cEnd];
    throw new Error("InvalidSpec: both 'compStart' and 'compEnd' must be provided together");
  };

  return {
    get id(): number | null {
      return null;
    },
    value(): TextEditingSnapshot {
      return snap();
    },
    setText(nextText: string): TextEditEffects {
      if (destroyed) return EMPTY_TEXT_EDIT_EFFECTS;
      const sanitized = sanitizeFullText(nextText);
      const nextPos = sanitized.length;
      const textChanged = sanitized !== text;
      const selectionChanged =
        selectionBase !== nextPos || selectionExtent !== nextPos || affinity !== 'downstream';
      const composingChanged = composingStart !== null || composingEnd !== null;
      const changed = textChanged || selectionChanged || composingChanged;

      selectionDrag = null;
      handleDrag = null;
      if (!changed) return EMPTY_TEXT_EDIT_EFFECTS;

      text = sanitized;
      selectionBase = nextPos;
      selectionExtent = nextPos;
      affinity = 'downstream';
      composingStart = null;
      composingEnd = null;
      preComposingUndo = null;
      revision++;
      return {
        textChanged,
        selectionChanged,
        composingChanged,
        syncToIme: !readOnly,
        clipboardWrite: null,
        requestPaste: false,
      };
    },
    setValue(
      nextText: string,
      base: number,
      extent: number,
      nextAffinity: TextAffinity = 'downstream',
      compStart: number | null = null,
      compEnd: number | null = null,
    ): TextEditEffects {
      if (destroyed) return EMPTY_TEXT_EDIT_EFFECTS;
      const comp = parseComposingPair(compStart, compEnd);
      validateUtf16Offset(nextText, base);
      validateUtf16Offset(nextText, extent);
      if (comp !== null) {
        validateUtf16Range(nextText, comp[0], comp[1]);
      }
      const nextCompStart = comp !== null ? comp[0] : null;
      const nextCompEnd = comp !== null ? comp[1] : null;

      const textChanged = nextText !== text;
      const selectionChanged =
        base !== selectionBase || extent !== selectionExtent || nextAffinity !== affinity;
      const composingChanged = nextCompStart !== composingStart || nextCompEnd !== composingEnd;
      const changed = textChanged || selectionChanged || composingChanged;

      selectionDrag = null;
      handleDrag = null;
      if (!changed) return EMPTY_TEXT_EDIT_EFFECTS;

      text = nextText;
      selectionBase = base;
      selectionExtent = extent;
      affinity = nextAffinity;
      composingStart = nextCompStart;
      composingEnd = nextCompEnd;
      if (nextCompStart === null) {
        preComposingUndo = null;
      }
      revision++;
      return {
        textChanged,
        selectionChanged,
        composingChanged,
        syncToIme: !readOnly,
        clipboardWrite: null,
        requestPaste: false,
      };
    },
    applyImeValue(
      rawText: string,
      rawBase: number,
      rawExtent: number,
      rawAffinity: TextAffinity = 'downstream',
      rawCompStart: number | null = null,
      rawCompEnd: number | null = null,
    ): TextEditEffects {
      if (destroyed) return EMPTY_TEXT_EDIT_EFFECTS;
      if (readOnly) {
        throw new Error('TextInputError: text input is read-only');
      }
      const comp = parseComposingPair(rawCompStart, rawCompEnd);
      validateUtf16Offset(rawText, rawBase);
      validateUtf16Offset(rawText, rawExtent);
      if (comp !== null) {
        validateUtf16Range(rawText, comp[0], comp[1]);
      }

      let nextText = rawText;
      let nextBase = rawBase;
      let nextExtent = rawExtent;
      let nextCompStart: number | null = comp !== null ? comp[0] : null;
      let nextCompEnd: number | null = comp !== null ? comp[1] : null;
      let modifiedByConfig = false;

      if (!multiline && /[\r\n]/.test(nextText)) {
        modifiedByConfig = true;
        const orig = nextText;
        nextText = orig.replace(/[\r\n]/g, '');
        nextBase = remapOffsetStripNewlines(orig, nextBase);
        nextExtent = remapOffsetStripNewlines(orig, nextExtent);
        if (nextCompStart !== null && nextCompEnd !== null) {
          const s = remapOffsetStripNewlines(orig, nextCompStart);
          const e = remapOffsetStripNewlines(orig, nextCompEnd);
          if (s < e) {
            nextCompStart = s;
            nextCompEnd = e;
          } else {
            nextCompStart = null;
            nextCompEnd = null;
          }
        }
      }

      if (maxUtf16Len !== undefined) {
        const truncated = truncateUtf16(nextText, maxUtf16Len);
        if (truncated.length !== nextText.length) {
          modifiedByConfig = true;
          nextText = truncated;
          nextBase = clampUtf16Floor(nextText, nextBase);
          nextExtent = clampUtf16Floor(nextText, nextExtent);
          if (nextCompStart !== null && nextCompEnd !== null) {
            const s = clampUtf16Floor(nextText, nextCompStart);
            const e = Math.max(s, clampUtf16Floor(nextText, nextCompEnd));
            if (s < e) {
              nextCompStart = s;
              nextCompEnd = e;
            } else {
              nextCompStart = null;
              nextCompEnd = null;
            }
          }
        }
      }

      const textChanged = nextText !== text;
      const selectionChanged =
        nextBase !== selectionBase || nextExtent !== selectionExtent || rawAffinity !== affinity;
      const composingChanged = nextCompStart !== composingStart || nextCompEnd !== composingEnd;

      if (nextCompStart !== null) {
        if (composingStart === null) {
          preComposingUndo = { text, selectionBase, selectionExtent, affinity };
        }
      } else if (textChanged || preComposingUndo !== null) {
        const entry = preComposingUndo ?? { text, selectionBase, selectionExtent, affinity };
        preComposingUndo = null;
        if (entry.text !== nextText) {
          pushBounded(undoStack, entry);
          redoStack.length = 0;
        }
      }

      if (textChanged) {
        selectionDrag = null;
        handleDrag = null;
      }

      text = nextText;
      selectionBase = nextBase;
      selectionExtent = nextExtent;
      affinity = rawAffinity;
      composingStart = nextCompStart;
      composingEnd = nextCompEnd;
      if (composingStart === null) {
        preComposingUndo = null;
      }

      if (textChanged || selectionChanged || composingChanged) {
        revision++;
      }

      return {
        textChanged,
        selectionChanged,
        composingChanged,
        syncToIme: modifiedByConfig,
        clipboardWrite: null,
        requestPaste: false,
      };
    },
    applyAction(actionName: TextEditActionName, payload?: unknown): TextEditEffects {
      if (destroyed) return EMPTY_TEXT_EDIT_EFFECTS;
      const lo = Math.min(selectionBase, selectionExtent);
      const hi = Math.max(selectionBase, selectionExtent);

      switch (actionName) {
        case 'insertText':
        case 'paste': {
          if (readOnly) {
            throw new Error('TextInputError: text input is read-only');
          }
          if (typeof payload !== 'string') {
            throw new Error(`TypeMismatch: '${actionName}' requires a string payload`);
          }
          let targetStart = lo;
          let targetEnd = hi;
          if (lo === hi && composingStart !== null && composingEnd !== null) {
            targetStart = composingStart;
            targetEnd = composingEnd;
          }
          return replaceRangeAction(targetStart, targetEnd, payload);
        }
        case 'deleteBackward':
          return applyDelete((t, pos) => [prevCharUtf16(t, pos), pos]);
        case 'deleteForward':
          return applyDelete((t, pos) => [pos, nextCharUtf16(t, pos)]);
        case 'deleteWordBackward':
          return applyDelete((t, pos) => [prevWordUtf16(t, pos), pos]);
        case 'deleteWordForward':
          return applyDelete((t, pos) => [pos, nextWordUtf16(t, pos)]);
        case 'deleteToLineStart':
          return applyDelete((t, pos) => [lineStartUtf16(t, pos), pos]);
        case 'deleteToLineEnd':
          return applyDelete((t, pos) => [pos, lineEndUtf16(t, pos)]);
        case 'moveLeft': {
          const select = parseBoolFlag(payload, 'select');
          if (select) {
            return applyNavigation(selectionBase, prevCharUtf16(text, selectionExtent));
          }
          const target = lo < hi ? lo : prevCharUtf16(text, lo);
          return applyNavigation(target, target);
        }
        case 'moveRight': {
          const select = parseBoolFlag(payload, 'select');
          if (select) {
            return applyNavigation(selectionBase, nextCharUtf16(text, selectionExtent));
          }
          const target = lo < hi ? hi : nextCharUtf16(text, lo);
          return applyNavigation(target, target);
        }
        case 'moveWordLeft': {
          const select = parseBoolFlag(payload, 'select');
          if (select) {
            return applyNavigation(selectionBase, prevWordUtf16(text, selectionExtent));
          }
          const target = prevWordUtf16(text, lo);
          return applyNavigation(target, target);
        }
        case 'moveWordRight': {
          const select = parseBoolFlag(payload, 'select');
          if (select) {
            return applyNavigation(selectionBase, nextWordUtf16(text, selectionExtent));
          }
          const target = nextWordUtf16(text, hi);
          return applyNavigation(target, target);
        }
        case 'moveLineStart': {
          const select = parseBoolFlag(payload, 'select');
          if (select) {
            return applyNavigation(selectionBase, lineStartUtf16(text, selectionExtent));
          }
          const target = lineStartUtf16(text, lo);
          return applyNavigation(target, target);
        }
        case 'moveLineEnd': {
          const select = parseBoolFlag(payload, 'select');
          if (select) {
            return applyNavigation(selectionBase, lineEndUtf16(text, selectionExtent));
          }
          const target = lineEndUtf16(text, hi);
          return applyNavigation(target, target);
        }
        case 'moveDocStart': {
          const select = parseBoolFlag(payload, 'select');
          return select ? applyNavigation(selectionBase, 0) : applyNavigation(0, 0);
        }
        case 'moveDocEnd': {
          const select = parseBoolFlag(payload, 'select');
          return select
            ? applyNavigation(selectionBase, text.length)
            : applyNavigation(text.length, text.length);
        }
        case 'selectAll':
          return applyNavigation(0, text.length);
        case 'collapseSelection': {
          const toEnd = parseBoolFlag(payload, 'toEnd');
          const pos = toEnd ? hi : lo;
          return applyNavigation(pos, pos);
        }
        case 'copy': {
          if (lo === hi || obscure) return EMPTY_TEXT_EDIT_EFFECTS;
          return {
            ...EMPTY_TEXT_EDIT_EFFECTS,
            clipboardWrite: text.slice(lo, hi),
          };
        }
        case 'cut': {
          if (readOnly) {
            throw new Error('TextInputError: text input is read-only');
          }
          if (lo === hi || obscure) return EMPTY_TEXT_EDIT_EFFECTS;
          const copied = text.slice(lo, hi);
          const fx = replaceRangeAction(lo, hi, '');
          return { ...fx, clipboardWrite: copied };
        }
        case 'undo':
          return applyHistoryStep(true);
        case 'redo':
          return applyHistoryStep(false);
      }
    },
    selectPosition(
      offset: number,
      nextAffinity: TextAffinity = 'downstream',
      extend = false,
    ): TextEditEffects {
      if (destroyed) return EMPTY_TEXT_EDIT_EFFECTS;
      const off = clampUtf16Floor(text, offset);
      return applyNavigation(extend ? selectionBase : off, off, nextAffinity);
    },
    selectWord(start: number, end: number): TextEditEffects {
      if (destroyed) return EMPTY_TEXT_EDIT_EFFECTS;
      const [s, e] = sanitizeRange(start, end);
      return applyNavigation(s, e, 'downstream');
    },
    beginSelectionDrag(offset: number, nextAffinity: TextAffinity = 'downstream'): TextEditEffects {
      if (destroyed) return EMPTY_TEXT_EDIT_EFFECTS;
      handleDrag = null;
      const off = clampUtf16Floor(text, offset);
      selectionDrag = { kind: 'char', anchor: off };
      return applyNavigationKeepDrags(off, off, nextAffinity);
    },
    beginWordSelectionDrag(start: number, end: number): TextEditEffects {
      if (destroyed) return EMPTY_TEXT_EDIT_EFFECTS;
      handleDrag = null;
      const [s, e] = sanitizeRange(start, end);
      selectionDrag = { kind: 'word', start: s, end: e };
      return applyNavigationKeepDrags(s, e, 'downstream');
    },
    updateSelectionDrag(
      offset: number,
      nextAffinity: TextAffinity = 'downstream',
      wordStart: number | null = null,
      wordEnd: number | null = null,
    ): TextEditEffects {
      if (destroyed || selectionDrag === null) return EMPTY_TEXT_EDIT_EFFECTS;
      const off = clampUtf16Floor(text, offset);
      let nextBase: number;
      let nextExtent: number;
      if (selectionDrag.kind === 'char') {
        nextBase = selectionDrag.anchor;
        nextExtent = off;
      } else {
        const [ts, te] =
          wordStart !== null && wordEnd !== null
            ? sanitizeRange(wordStart, wordEnd)
            : wordRangeAtUtf16(text, off);
        if (ts < selectionDrag.start && te <= selectionDrag.end) {
          nextBase = selectionDrag.end;
          nextExtent = ts;
        } else if (te > selectionDrag.end && ts >= selectionDrag.start) {
          nextBase = selectionDrag.start;
          nextExtent = te;
        } else if (ts < selectionDrag.start && te > selectionDrag.end) {
          nextBase = ts;
          nextExtent = te;
        } else {
          nextBase = selectionDrag.start;
          nextExtent = selectionDrag.end;
        }
      }
      if (
        nextBase === selectionBase &&
        nextExtent === selectionExtent &&
        nextAffinity === affinity
      ) {
        return EMPTY_TEXT_EDIT_EFFECTS;
      }
      selectionBase = nextBase;
      selectionExtent = nextExtent;
      affinity = nextAffinity;
      revision++;
      return {
        textChanged: false,
        selectionChanged: true,
        composingChanged: false,
        syncToIme: !readOnly,
        clipboardWrite: null,
        requestPaste: false,
      };
    },
    endSelectionDrag(): TextEditEffects {
      selectionDrag = null;
      return EMPTY_TEXT_EDIT_EFFECTS;
    },
    beginHandleDrag(handle: SelectionHandleKind): TextEditEffects {
      if (destroyed) return EMPTY_TEXT_EDIT_EFFECTS;
      selectionDrag = null;
      const composingChanged = !readOnly && commitComposingInternal();
      const lo = Math.min(selectionBase, selectionExtent);
      const hi = Math.max(selectionBase, selectionExtent);
      handleDrag =
        handle === 'caret'
          ? { kind: 'caret' }
          : { kind: 'range', fixedAnchor: handle === 'start' ? hi : lo };
      if (composingChanged) {
        revision++;
        return {
          textChanged: false,
          selectionChanged: false,
          composingChanged: true,
          syncToIme: !readOnly,
          clipboardWrite: null,
          requestPaste: false,
        };
      }
      return EMPTY_TEXT_EDIT_EFFECTS;
    },
    updateHandleDrag(offset: number, nextAffinity: TextAffinity = 'downstream'): TextEditEffects {
      if (destroyed || handleDrag === null) return EMPTY_TEXT_EDIT_EFFECTS;
      const off = clampUtf16Floor(text, offset);
      const nextBase = handleDrag.kind === 'caret' ? off : handleDrag.fixedAnchor;
      const nextExtent = off;
      if (
        nextBase === selectionBase &&
        nextExtent === selectionExtent &&
        nextAffinity === affinity
      ) {
        return EMPTY_TEXT_EDIT_EFFECTS;
      }
      selectionBase = nextBase;
      selectionExtent = nextExtent;
      affinity = nextAffinity;
      revision++;
      return {
        textChanged: false,
        selectionChanged: true,
        composingChanged: false,
        syncToIme: !readOnly,
        clipboardWrite: null,
        requestPaste: false,
      };
    },
    endHandleDrag(): TextEditEffects {
      if (destroyed || handleDrag === null) return EMPTY_TEXT_EDIT_EFFECTS;
      handleDrag = null;
      if (selectionBase > selectionExtent) {
        const lo = selectionExtent;
        const hi = selectionBase;
        selectionBase = lo;
        selectionExtent = hi;
        revision++;
        return {
          textChanged: false,
          selectionChanged: true,
          composingChanged: false,
          syncToIme: !readOnly,
          clipboardWrite: null,
          requestPaste: false,
        };
      }
      return EMPTY_TEXT_EDIT_EFFECTS;
    },
    clampViewportScroll(
      viewportW: number,
      contentW: number,
      caretX: number,
      caretW: number,
    ): ViewportScrollResult {
      if (
        destroyed ||
        !Number.isFinite(viewportW) ||
        !Number.isFinite(contentW) ||
        !Number.isFinite(caretX) ||
        !Number.isFinite(caretW) ||
        viewportW <= 0
      ) {
        return { changed: false, scrollX };
      }
      const maxS = maxViewportScroll(viewportW, contentW);
      const margin = Math.min(CARET_SCROLL_MARGIN_DP, viewportW * 0.25);
      let next = Math.max(0, Math.min(maxS, scrollX));
      const caretLeft = caretX;
      const caretRight = caretX + Math.max(0, caretW);
      if (caretLeft < next + margin) {
        next = caretLeft - margin;
      } else if (caretRight > next + viewportW - margin) {
        next = caretRight - (viewportW - margin);
      }
      next = Math.max(0, Math.min(maxS, next));
      if (Math.abs(next - scrollX) > 1e-4) {
        scrollX = next;
        revision++;
        return { changed: true, scrollX };
      }
      return { changed: false, scrollX };
    },
    panViewportScroll(deltaX: number, viewportW: number, contentW: number): ViewportScrollResult {
      if (
        destroyed ||
        !Number.isFinite(deltaX) ||
        !Number.isFinite(viewportW) ||
        !Number.isFinite(contentW) ||
        viewportW <= 0
      ) {
        return { changed: false, scrollX };
      }
      const maxS = maxViewportScroll(viewportW, contentW);
      const next = Math.max(0, Math.min(maxS, scrollX + deltaX));
      if (Math.abs(next - scrollX) > 1e-4) {
        scrollX = next;
        revision++;
        return { changed: true, scrollX };
      }
      return { changed: false, scrollX };
    },
    autoScrollVelocity(localX: number, viewportW: number): number {
      return computeAutoScrollVelocity(localX, viewportW);
    },
    stepAutoScroll(
      dtSecs: number,
      velocity: number,
      viewportW: number,
      contentW: number,
    ): ViewportScrollResult {
      if (
        destroyed ||
        !Number.isFinite(dtSecs) ||
        !Number.isFinite(velocity) ||
        !Number.isFinite(viewportW) ||
        !Number.isFinite(contentW) ||
        dtSecs <= 0 ||
        viewportW <= 0 ||
        velocity === 0
      ) {
        return { changed: false, scrollX };
      }
      const maxS = maxViewportScroll(viewportW, contentW);
      const next = Math.max(0, Math.min(maxS, scrollX + velocity * dtSecs));
      if (Math.abs(next - scrollX) > 1e-4) {
        scrollX = next;
        revision++;
        return { changed: true, scrollX };
      }
      return { changed: false, scrollX };
    },
    focusHost(): void {
      // Safe no-op in headless/pure-JS fallback mode.
    },
    blurHost(): void {
      // Safe no-op in headless/pure-JS fallback mode.
    },
    detachHost(): void {
      // Safe no-op in headless/pure-JS fallback mode.
    },
    notifyProgrammaticSync(): void {
      // Safe no-op in headless/pure-JS fallback mode.
    },
    destroy(): void {
      destroyed = true;
    },
  };
}

export function createTextInputController(
  scope: Scope,
  config?: TextDocumentConfig,
): TextInputControllerHandle {
  const api = hostTextInput();

  if (api !== null) {
    const rawId = api.create(buildNativeConfig(config));
    let destroyed = false;
    let hostBound = false;
    let lastSnapshot: TextEditingSnapshot = INITIAL_SNAPSHOT;

    const handle: TextInputControllerHandle = {
      get id(): number | null {
        return destroyed ? null : rawId;
      },
      value(): TextEditingSnapshot {
        if (destroyed) return lastSnapshot;
        lastSnapshot = api.value(rawId);
        return lastSnapshot;
      },
      setText(text) {
        if (destroyed) return EMPTY_TEXT_EDIT_EFFECTS;
        return api.setText(rawId, text);
      },
      setValue(text, base, extent, affinity, compStart, compEnd) {
        if (destroyed) return EMPTY_TEXT_EDIT_EFFECTS;
        return api.setValue(rawId, text, base, extent, affinity, compStart, compEnd);
      },
      applyImeValue(text, base, extent, affinity, compStart, compEnd) {
        if (destroyed) return EMPTY_TEXT_EDIT_EFFECTS;
        return api.applyImeValue(rawId, text, base, extent, affinity, compStart, compEnd);
      },
      applyAction(actionName, payload) {
        if (destroyed) return EMPTY_TEXT_EDIT_EFFECTS;
        return payload !== undefined
          ? api.applyAction(rawId, actionName, payload)
          : api.applyAction(rawId, actionName);
      },
      selectPosition(offset, affinity, extend) {
        if (destroyed) return EMPTY_TEXT_EDIT_EFFECTS;
        return api.selectPosition(rawId, offset, affinity, extend);
      },
      selectWord(start, end) {
        if (destroyed) return EMPTY_TEXT_EDIT_EFFECTS;
        return api.selectWord(rawId, start, end);
      },
      beginSelectionDrag(offset, affinity) {
        if (destroyed) return EMPTY_TEXT_EDIT_EFFECTS;
        return api.beginSelectionDrag(rawId, offset, affinity);
      },
      beginWordSelectionDrag(start, end) {
        if (destroyed) return EMPTY_TEXT_EDIT_EFFECTS;
        return api.beginWordSelectionDrag(rawId, start, end);
      },
      updateSelectionDrag(offset, affinity, wordStart, wordEnd) {
        if (destroyed) return EMPTY_TEXT_EDIT_EFFECTS;
        return api.updateSelectionDrag(rawId, offset, affinity, wordStart, wordEnd);
      },
      endSelectionDrag() {
        if (destroyed) return EMPTY_TEXT_EDIT_EFFECTS;
        return api.endSelectionDrag(rawId);
      },
      beginHandleDrag(handleKind) {
        if (destroyed) return EMPTY_TEXT_EDIT_EFFECTS;
        return api.beginHandleDrag(rawId, handleKind);
      },
      updateHandleDrag(offset, affinity) {
        if (destroyed) return EMPTY_TEXT_EDIT_EFFECTS;
        return api.updateHandleDrag(rawId, offset, affinity);
      },
      endHandleDrag() {
        if (destroyed) return EMPTY_TEXT_EDIT_EFFECTS;
        return api.endHandleDrag(rawId);
      },
      clampViewportScroll(viewportW, contentW, caretX, caretW) {
        if (destroyed) return { changed: false, scrollX: lastSnapshot.scrollX };
        return api.clampViewportScroll(rawId, viewportW, contentW, caretX, caretW);
      },
      panViewportScroll(deltaX, viewportW, contentW) {
        if (destroyed) return { changed: false, scrollX: lastSnapshot.scrollX };
        return api.panViewportScroll(rawId, deltaX, viewportW, contentW);
      },
      autoScrollVelocity(localX, viewportW) {
        return api.autoScrollVelocity(localX, viewportW);
      },
      stepAutoScroll(dtSecs, velocity, viewportW, contentW) {
        if (destroyed) return { changed: false, scrollX: lastSnapshot.scrollX };
        return api.stepAutoScroll(rawId, dtSecs, velocity, viewportW, contentW);
      },
      focusHost(node, options) {
        if (destroyed) return;
        hostBound = true;
        api.focus?.(rawId, node, options);
      },
      blurHost() {
        if (destroyed) return;
        api.blur?.(rawId);
      },
      detachHost() {
        if (destroyed) return;
        hostBound = false;
        api.detach?.(rawId);
      },
      notifyProgrammaticSync() {
        if (destroyed) return;
        api.notifyProgrammaticSync?.(rawId);
      },
      destroy() {
        if (destroyed) return;
        if (hostBound) {
          api.detach?.(rawId);
          hostBound = false;
        }
        // Only mark destroyed and drop host listeners AFTER native destruction succeeds.
        api.destroy(rawId);
        destroyed = true;
        hostListeners.delete(rawId);
      },
    };

    scope.onCleanup(() => {
      handle.destroy();
    });
    return handle;
  }

  const fallback = createFallbackController(config);
  scope.onCleanup(() => {
    fallback.destroy();
  });
  return fallback;
}
