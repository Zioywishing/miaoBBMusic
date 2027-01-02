/**
 * Pure TS overlay state store (`TsOverlayStore`) owned by `createOwners.ts`.
 *
 * Manages pure-TS `<Menu>`, confirm dialogs, and input dialogs for all migrated
 * M0-M4 pages so zero Chinese modal/menu copy or pure-UI menu assembly lives in
 * Rust projections. Strictly coordinates mutual exclusion with legacy host modals.
 */

import {
  batch,
  computed,
  signal,
  untrack,
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import type { MenuItemSpec, MenuKind } from '../../components/Menu';
import type { RectBox } from '../../components/Popover';
import type { TileMenuFactsProjection } from '../../contracts/sections';
import type { CommandPaletteHostFacts } from '../../contracts/player';
import type { AnchorBoxTuple, UiIntent } from '../../native/uiIntents';
import { emitUiIntent } from '../../native/uiIntents';
import { detachActiveHostTextInput } from '../../native/textInput';

export interface TsOverlayMenuRequest {
  readonly kind: MenuKind;
  readonly title?: string | null | undefined;
  readonly items: readonly MenuItemSpec[];
  readonly anchor: AnchorBoxTuple | RectBox;
  readonly initialFocusIndex?: number | null | undefined;
  readonly onSelect: (index: number) => void;
  readonly onDismiss?: (() => void) | undefined;
}

export interface TsOverlayConfirmRequest {
  readonly title?: string | undefined;
  readonly message: string;
  readonly confirmLabel?: string | undefined;
  readonly cancelLabel?: string | undefined;
  readonly danger?: boolean | undefined;
  readonly onConfirm: () => void;
  readonly onCancel?: (() => void) | undefined;
}

export interface TsOverlayInputRequest {
  readonly title?: string | undefined;
  readonly label: string;
  readonly placeholder?: string | undefined;
  readonly initialValue?: string | undefined;
  readonly confirmLabel?: string | undefined;
  readonly cancelLabel?: string | undefined;
  readonly maxLength?: number | undefined;
  readonly validate?: ((value: string) => string | null) | undefined;
  readonly onSubmit: (value: string) => void;
  readonly onCancel?: (() => void) | undefined;
}

export interface ComposerLayoutContext {
  readonly wide: Accessor<boolean>;
  readonly width: Accessor<number>;
  readonly imeHeight: Accessor<number>;
  readonly lastImeHeight: Accessor<number>;
  readonly safeBottom: Accessor<number>;
}

export interface TsOverlayComposerRequest {
  readonly render: (scope: Scope, close: () => void, layout?: ComposerLayoutContext) => LimChild;
  readonly isEmoteGridOpen?: Accessor<boolean> | undefined;
  readonly maxWidth?: number | undefined;
  readonly maxHeight?: number | undefined;
  readonly onDismiss?: (() => void) | undefined;
}

export type ActiveTsOverlay =
  | {
      readonly id: number;
      readonly kind: 'menu';
      readonly menuKind: MenuKind;
      readonly title: string | null;
      readonly items: readonly MenuItemSpec[];
      readonly anchor: RectBox;
      readonly initialFocusIndex: number | null;
      readonly onSelect: (index: number) => void;
      readonly onDismiss?: (() => void) | undefined;
    }
  | {
      readonly id: number;
      readonly kind: 'confirm';
      readonly title: string | null;
      readonly message: string;
      readonly confirmLabel: string;
      readonly cancelLabel: string;
      readonly danger: boolean;
      readonly onConfirm: () => void;
      readonly onCancel?: (() => void) | undefined;
    }
  | {
      readonly id: number;
      readonly kind: 'input';
      readonly title: string | null;
      readonly label: string;
      readonly placeholder: string;
      readonly initialValue: string;
      readonly confirmLabel: string;
      readonly cancelLabel: string;
      readonly maxLength: number | null;
      readonly validate?: ((value: string) => string | null) | undefined;
      readonly onSubmit: (value: string) => void;
      readonly onCancel?: (() => void) | undefined;
    }
  | {
      readonly id: number;
      readonly kind: 'composer';
      readonly render: (
        scope: Scope,
        close: () => void,
        layout?: ComposerLayoutContext,
      ) => LimChild;
      readonly isEmoteGridOpen?: Accessor<boolean> | undefined;
      readonly maxWidth: number;
      readonly maxHeight: number;
      readonly onDismiss?: (() => void) | undefined;
    }
  | {
      readonly id: number;
      readonly kind: 'palette';
      readonly facts: CommandPaletteHostFacts;
      readonly onDismiss?: (() => void) | undefined;
    }
  | {
      readonly id: number;
      readonly kind: 'help';
      readonly onDismiss?: (() => void) | undefined;
    };

export type TsOverlayKind = 'menu' | 'confirm' | 'input' | 'composer' | 'palette' | 'help';

export interface ComposerCallbacks {
  readonly insertEmote: (text: string) => void;
  readonly eraseBackward: () => void;
}

export interface TsOverlayStore {
  readonly feedMenu: {
    authenticated: boolean;
    facts: TileMenuFactsProjection | null;
    refresh: ((facts: TileMenuFactsProjection) => void) | null;
  };
  composerCallbacks: ComposerCallbacks | null;
  readonly active: Accessor<ActiveTsOverlay | null>;
  readonly isOpen: Accessor<boolean>;
  readonly activeKind: Accessor<TsOverlayKind | null>;
  readonly immediateSnapToken: Accessor<number>;
  showLoginHint(): void;
  openMenu(req: TsOverlayMenuRequest): number;
  updateMenuItems(
    overlayId: number,
    items: readonly MenuItemSpec[],
    onSelect?: (index: number) => void,
  ): boolean;
  openConfirm(req: TsOverlayConfirmRequest): void;
  openInput(req: TsOverlayInputRequest): void;
  openComposer(req: TsOverlayComposerRequest): number;
  openPalette(facts: CommandPaletteHostFacts, onDismiss?: () => void): number;
  openHelp(onDismiss?: () => void): number;
  selectMenu(index: number): boolean;
  confirmActive(): boolean;
  submitInput(value: string): string | null;
  dismiss(immediate?: boolean): boolean;
  reset(): void;
}

function toRectBox(raw: AnchorBoxTuple | RectBox): RectBox {
  if (Array.isArray(raw)) {
    const [x, y, width, height] = raw as AnchorBoxTuple;
    return {
      x: Number.isFinite(x) ? x : 0,
      y: Number.isFinite(y) ? y : 0,
      width: Number.isFinite(width) ? Math.max(0, width) : 0,
      height: Number.isFinite(height) ? Math.max(0, height) : 0,
    };
  }
  const r = raw as RectBox;
  return {
    x: Number.isFinite(r.x) ? r.x : 0,
    y: Number.isFinite(r.y) ? r.y : 0,
    width: Number.isFinite(r.width) ? Math.max(0, r.width) : 0,
    height: Number.isFinite(r.height) ? Math.max(0, r.height) : 0,
  };
}

export function createTsOverlayStore(
  emitIntent: (intent: UiIntent) => void = emitUiIntent,
): TsOverlayStore {
  let nextId = 1;
  const feedMenu: TsOverlayStore['feedMenu'] = { authenticated: false, facts: null, refresh: null };
  let composerCallbacks: ComposerCallbacks | null = null;
  const activeSig = signal<ActiveTsOverlay | null>(null);
  const immediateSnapTokenSig = signal(0);

  const isOpen = computed<boolean>(() => activeSig() !== null);
  const activeKind = computed<TsOverlayKind | null>(() => activeSig()?.kind ?? null);

  function dismissHostModalIfNeeded(): void {
    emitIntent({ kind: 'run', command: 'ui.dismiss' });
  }

  function prepareOverlay(): void {
    feedMenu.refresh = null;
    composerCallbacks = null;
    detachActiveHostTextInput();
  }

  function openMenu(req: TsOverlayMenuRequest): number {
    if (req.items.length === 0) return 0;
    prepareOverlay();
    dismissHostModalIfNeeded();
    const id = nextId++;
    activeSig({
      id,
      kind: 'menu',
      menuKind: req.kind,
      title: req.title && req.title.length > 0 ? req.title : null,
      items: req.items.slice(),
      anchor: toRectBox(req.anchor),
      initialFocusIndex: req.initialFocusIndex ?? null,
      onSelect: req.onSelect,
      onDismiss: req.onDismiss,
    });
    return id;
  }

  function updateMenuItems(
    overlayId: number,
    items: readonly MenuItemSpec[],
    onSelect?: (index: number) => void,
  ): boolean {
    const cur = untrack(activeSig);
    if (cur === null || cur.kind !== 'menu' || cur.id !== overlayId || items.length === 0) {
      return false;
    }
    activeSig({
      ...cur,
      items: items.slice(),
      onSelect: onSelect ?? cur.onSelect,
    });
    return true;
  }

  function openConfirm(req: TsOverlayConfirmRequest): void {
    prepareOverlay();
    dismissHostModalIfNeeded();
    const id = nextId++;
    activeSig({
      id,
      kind: 'confirm',
      title: req.title && req.title.length > 0 ? req.title : null,
      message: req.message,
      confirmLabel: req.confirmLabel ?? '确定',
      cancelLabel: req.cancelLabel ?? '取消',
      danger: req.danger ?? false,
      onConfirm: req.onConfirm,
      onCancel: req.onCancel,
    });
  }

  function openInput(req: TsOverlayInputRequest): void {
    prepareOverlay();
    dismissHostModalIfNeeded();
    const id = nextId++;
    activeSig({
      id,
      kind: 'input',
      title: req.title && req.title.length > 0 ? req.title : null,
      label: req.label,
      placeholder: req.placeholder ?? '请输入',
      initialValue: req.initialValue ?? '',
      confirmLabel: req.confirmLabel ?? '确定',
      cancelLabel: req.cancelLabel ?? '取消',
      maxLength: req.maxLength ?? null,
      validate: req.validate,
      onSubmit: req.onSubmit,
      onCancel: req.onCancel,
    });
  }

  function openComposer(req: TsOverlayComposerRequest): number {
    prepareOverlay();
    dismissHostModalIfNeeded();
    const id = nextId++;
    activeSig({
      id,
      kind: 'composer',
      render: req.render,
      ...(req.isEmoteGridOpen !== undefined ? { isEmoteGridOpen: req.isEmoteGridOpen } : {}),
      maxWidth: req.maxWidth ?? 640,
      maxHeight: req.maxHeight ?? 520,
      onDismiss: req.onDismiss,
    });
    return id;
  }

  function openPalette(facts: CommandPaletteHostFacts, onDismiss?: () => void): number {
    prepareOverlay();
    const id = nextId++;
    activeSig({
      id,
      kind: 'palette',
      facts,
      onDismiss,
    });
    return id;
  }

  function openHelp(onDismiss?: () => void): number {
    prepareOverlay();
    const id = nextId++;
    activeSig({
      id,
      kind: 'help',
      onDismiss,
    });
    return id;
  }

  function selectMenu(index: number): boolean {
    const cur = untrack(activeSig);
    if (cur === null || cur.kind !== 'menu') return false;
    if (index < 0 || index >= cur.items.length) return false;
    if (cur.items[index]?.enabled === false) return false;
    feedMenu.refresh = null;
    activeSig(null);
    cur.onSelect(index);
    return true;
  }

  function confirmActive(): boolean {
    const cur = untrack(activeSig);
    if (cur === null || cur.kind !== 'confirm') return false;
    activeSig(null);
    cur.onConfirm();
    return true;
  }

  function submitInput(value: string): string | null {
    const cur = untrack(activeSig);
    if (cur === null || cur.kind !== 'input') return null;
    if (cur.validate !== undefined) {
      const err = cur.validate(value);
      if (err !== null && err.length > 0) {
        return err;
      }
    }
    activeSig(null);
    cur.onSubmit(value);
    return null;
  }

  function dismiss(immediate = false): boolean {
    const cur = untrack(activeSig);
    if (cur === null) {
      if (immediate) {
        immediateSnapTokenSig(untrack(immediateSnapTokenSig) + 1);
      }
      return false;
    }
    feedMenu.refresh = null;
    composerCallbacks = null;
    batch(() => {
      if (immediate) {
        immediateSnapTokenSig(untrack(immediateSnapTokenSig) + 1);
      }
      activeSig(null);
    });
    if (
      cur.kind === 'menu' ||
      cur.kind === 'composer' ||
      cur.kind === 'palette' ||
      cur.kind === 'help'
    ) {
      cur.onDismiss?.();
    } else {
      cur.onCancel?.();
    }
    return true;
  }

  function reset(): void {
    feedMenu.authenticated = false;
    feedMenu.facts = null;
    dismiss(true);
  }

  return {
    feedMenu,
    get composerCallbacks() {
      return composerCallbacks;
    },
    set composerCallbacks(value) {
      composerCallbacks = value;
    },
    active: activeSig,
    isOpen,
    activeKind,
    immediateSnapToken: immediateSnapTokenSig,
    showLoginHint: () => emitIntent({ kind: 'run', command: 'ui.loginHint' }),
    openMenu,
    updateMenuItems,
    openConfirm,
    openInput,
    openComposer,
    openPalette,
    openHelp,
    selectMenu,
    confirmActive,
    submitInput,
    dismiss,
    reset,
  };
}
