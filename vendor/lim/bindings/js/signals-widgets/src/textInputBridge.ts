/**
 * Active Text Input & Selectable Text Bridge (`@lim/signals-widgets`).
 *
 * Provides deterministic O(1) routing for IME state updates, edit actions, native text context
 * menu events, caret blink flips, and directed edge auto-scroll ticks.
 */

import { engine } from '@lim/ui-core';
import type { NodeHandle } from '@lim/ui-core';
import { TextInputHandleVisibility } from './host';
import type { TextAffinity } from './host';

export enum TextMenuEventType {
  Action = 'action',
  ReplaceSelection = 'replaceSelection',
  Dismissed = 'dismissed',
}

export enum TextMenuAction {
  Cut = 'cut',
  Copy = 'copy',
  Paste = 'paste',
  SelectAll = 'selectAll',
}

export enum TextEditAction {
  InsertText = 'insertText',
  Paste = 'paste',
  DeleteBackward = 'deleteBackward',
  DeleteForward = 'deleteForward',
  DeleteWordBackward = 'deleteWordBackward',
  DeleteWordForward = 'deleteWordForward',
  DeleteToLineStart = 'deleteToLineStart',
  DeleteToLineEnd = 'deleteToLineEnd',
  Cut = 'cut',
  Copy = 'copy',
  Undo = 'undo',
  Redo = 'redo',
  SelectAll = 'selectAll',
  CollapseSelection = 'collapseSelection',
  Cancel = 'cancel',
  Blur = 'blur',
  Submit = 'submit',
  MoveLeft = 'moveLeft',
  MoveRight = 'moveRight',
  MoveWordLeft = 'moveWordLeft',
  MoveWordRight = 'moveWordRight',
  MoveLineStart = 'moveLineStart',
  MoveLineEnd = 'moveLineEnd',
  MoveDocStart = 'moveDocStart',
  MoveDocEnd = 'moveDocEnd',
}

export type NativeTextMenuEvent =
  | {
      readonly type: TextMenuEventType.Action;
      readonly token: number;
      readonly action: TextMenuAction;
    }
  | {
      readonly type: TextMenuEventType.ReplaceSelection;
      readonly token: number;
      readonly text: string;
    }
  | {
      readonly type: TextMenuEventType.Dismissed;
      readonly token: number;
    };

export interface ImeStatePayload {
  readonly text: string;
  readonly selectionBase: number;
  readonly selectionExtent: number;
  readonly affinity?: TextAffinity | undefined;
  readonly composingStart: number | null;
  readonly composingEnd: number | null;
}

export interface PublicImeState {
  readonly imeSelectionBase: number;
  readonly imeSelectionExtent: number;
  readonly imeComposingStart: number | null;
  readonly imeComposingEnd: number | null;
  readonly imeToolbarVisible: boolean;
  readonly activeTextMenuToken: number;
  readonly selectableSelectionText: string;
  readonly imeHandles: TextInputHandleVisibility;
  readonly imeCaretVisible: boolean;
  readonly imeScrollX: number;
}

export const DEFAULT_PUBLIC_IME_STATE: PublicImeState = Object.freeze({
  imeSelectionBase: 0,
  imeSelectionExtent: 0,
  imeComposingStart: null,
  imeComposingEnd: null,
  imeToolbarVisible: false,
  activeTextMenuToken: 0,
  selectableSelectionText: '',
  imeHandles: TextInputHandleVisibility.None,
  imeCaretVisible: false,
  imeScrollX: 0,
});

export interface TextInputDelegate {
  readonly id: number;
  readonly readOnly: boolean;
  getNodeHandle(): NodeHandle | null;
  isFocused(): boolean;
  getPublicState(): PublicImeState;
  getSelectedText(): string;
  clearSelection(): void;
  handleTextMenuEvent(event: NativeTextMenuEvent): boolean;
  handleImeState(payload: ImeStatePayload): boolean;
  handleTextEditAction(action: string, payload?: unknown): boolean;
  handleCaretBlink(visible: boolean): void;
  handleAutoScrollTick(dtSecs: number): boolean;
}

const READ_ONLY_EDIT_ACTIONS = new Set<string>([
  TextEditAction.Copy,
  TextEditAction.SelectAll,
  TextEditAction.Cancel,
  TextEditAction.CollapseSelection,
  TextEditAction.MoveLeft,
  TextEditAction.MoveRight,
  TextEditAction.MoveWordLeft,
  TextEditAction.MoveWordRight,
  TextEditAction.MoveLineStart,
  TextEditAction.MoveLineEnd,
  TextEditAction.MoveDocStart,
  TextEditAction.MoveDocEnd,
]);

export class TextInputRegistry {
  private readonly delegates = new Map<number, TextInputDelegate>();
  private activeId: number | null = null;
  private activeImeOwnerId: number | null = null;
  private fallbackIme: PublicImeState = { ...DEFAULT_PUBLIC_IME_STATE };
  private pendingImePayload: ImeStatePayload | null = null;

  claimImeOwner(id: number): void {
    this.activeImeOwnerId = id;
  }

  isImeOwner(id: number): boolean {
    return this.activeImeOwnerId === id;
  }

  releaseImeOwner(id: number): boolean {
    if (this.activeImeOwnerId === id) {
      this.activeImeOwnerId = null;
      return true;
    }
    return false;
  }

  register(delegate: TextInputDelegate): void {
    this.delegates.set(delegate.id, delegate);
    if (delegate.isFocused() || this.activeId === null) {
      this.activeId = delegate.id;
    }
    if (this.pendingImePayload !== null && delegate.isFocused() && !delegate.readOnly) {
      const pending = this.pendingImePayload;
      this.pendingImePayload = null;
      delegate.handleImeState(pending);
    }
    this.syncPublicFrom(delegate);
  }

  unregister(id: number): void {
    this.delegates.delete(id);
    if (this.activeId === id) {
      this.activeId = null;
      for (const d of this.delegates.values()) {
        if (d.isFocused()) {
          this.activeId = d.id;
          break;
        }
      }
      if (this.activeId === null) {
        this.fallbackIme = { ...DEFAULT_PUBLIC_IME_STATE };
      }
    }
  }

  setFocused(id: number, focused: boolean): void {
    const delegate = this.delegates.get(id);
    if (!delegate) return;
    if (focused) {
      this.activeId = id;
      if (!delegate.readOnly) {
        this.clearReadOnlySelections(id);
      }
      if (this.pendingImePayload !== null && !delegate.readOnly) {
        const pending = this.pendingImePayload;
        this.pendingImePayload = null;
        delegate.handleImeState(pending);
      }
    }
    this.syncPublicFrom(delegate);
  }

  setActive(id: number): void {
    const delegate = this.delegates.get(id);
    if (!delegate) return;
    this.activeId = id;
    this.syncPublicFrom(delegate);
  }

  syncPublicFrom(delegate: TextInputDelegate): void {
    if (this.activeId === delegate.id || this.activeId === null) {
      this.fallbackIme = delegate.getPublicState();
    }
  }

  setPendingImeState(payload: ImeStatePayload): void {
    this.pendingImePayload = payload;
    this.fallbackIme = {
      imeSelectionBase: payload.selectionBase,
      imeSelectionExtent: payload.selectionExtent,
      imeComposingStart: payload.composingStart,
      imeComposingEnd: payload.composingEnd,
      imeToolbarVisible: false,
      activeTextMenuToken: 0,
      selectableSelectionText: '',
      imeHandles: TextInputHandleVisibility.None,
      imeCaretVisible: true,
      imeScrollX: 0,
    };
  }

  clearPendingImeState(): void {
    this.pendingImePayload = null;
  }

  clearReadOnlySelections(exceptId?: number): void {
    for (const d of this.delegates.values()) {
      if (d.readOnly && d.id !== exceptId) {
        d.clearSelection();
        this.syncPublicFrom(d);
      }
    }
  }

  private resolveActive(editableOnly = false): TextInputDelegate | null {
    if (this.activeId !== null) {
      const active = this.delegates.get(this.activeId);
      if (active && (!editableOnly || !active.readOnly)) {
        if (active.isFocused()) return active;
      }
    }
    for (const d of this.delegates.values()) {
      if (d.isFocused() && (!editableOnly || !d.readOnly)) {
        this.activeId = d.id;
        return d;
      }
    }
    return null;
  }

  hasFocusedEditable(): boolean {
    return this.resolveActive(true) !== null;
  }

  dispatchImeState(payload: ImeStatePayload): boolean {
    const active = this.resolveActive(true);
    if (!active) {
      return false;
    }
    const handled = active.handleImeState(payload);
    this.syncPublicFrom(active);
    return handled;
  }

  dispatchTextEditAction(action: string, payload?: unknown): boolean {
    const activeEditable = this.resolveActive(true);
    if (activeEditable) {
      const handled = activeEditable.handleTextEditAction(action, payload);
      this.syncPublicFrom(activeEditable);
      return handled;
    }
    const active = this.resolveActive(false);
    if (!active) return false;
    if (active.readOnly && !READ_ONLY_EDIT_ACTIONS.has(action)) {
      return false;
    }
    const handled = active.handleTextEditAction(action, payload);
    this.syncPublicFrom(active);
    return handled;
  }

  dispatchTextMenuEvent(event: NativeTextMenuEvent): boolean {
    if (event.token !== 0) {
      for (const d of this.delegates.values()) {
        if (d.getPublicState().activeTextMenuToken === event.token) {
          this.activeId = d.id;
          const handled = d.handleTextMenuEvent(event);
          this.syncPublicFrom(d);
          return handled;
        }
      }
    }
    const active = this.resolveActive();
    if (!active) return false;
    const handled = active.handleTextMenuEvent(event);
    this.syncPublicFrom(active);
    return handled;
  }

  dispatchCaretBlink(visible: boolean): void {
    const active = this.resolveActive();
    if (!active) return;
    active.handleCaretBlink(visible);
    this.syncPublicFrom(active);
  }

  dispatchAutoScrollTick(dtSecs: number, targetNode?: NodeHandle | null): boolean {
    if (targetNode !== undefined && targetNode !== null) {
      const targetKey = engine().nodeKey(targetNode);
      for (const d of this.delegates.values()) {
        const node = d.getNodeHandle();
        if (node !== null && engine().nodeKey(node) === targetKey) {
          if (d.handleAutoScrollTick(dtSecs)) {
            this.syncPublicFrom(d);
            return true;
          }
          return false;
        }
      }
      return false;
    }
    const active = this.resolveActive();
    if (!active) return false;
    if (active.handleAutoScrollTick(dtSecs)) {
      this.syncPublicFrom(active);
      return true;
    }
    return false;
  }

  getPublicImeState(): PublicImeState {
    const active = this.resolveActive();
    if (active) {
      const state = active.getPublicState();
      return {
        ...state,
        selectableSelectionText: active.readOnly ? active.getSelectedText() : '',
      };
    }
    return { ...this.fallbackIme };
  }

  clearAll(): void {
    this.delegates.clear();
    this.activeId = null;
    this.activeImeOwnerId = null;
    this.pendingImePayload = null;
    this.fallbackIme = { ...DEFAULT_PUBLIC_IME_STATE };
  }
}
