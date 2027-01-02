/**
 * Application interaction registry and global bridge installer (`globalThis.__lim_interactions`).
 *
 * Wraps every native-to-JS interaction dispatch in `batch()` + `flushAll()` so visual updates,
 * attachment changes, and deferred resource disposals commit deterministically per event.
 */

import {
  batch,
  flushAll,
  pendingDisposalCount,
  pendingFailedDisposalCount,
  type Scope,
} from '@lim/signals-runtime';
import type { NodeHandle } from '@lim/ui-core';
import { InteractionRegistry } from '@lim/signals-widgets';
import type { StandardInteractionBridge } from '@lim/signals-widgets';
import { observedLayoutCount } from './layoutMeasure';
import {
  clearMotionSettledListeners,
  dispatchMotionSettledEvents,
  type MotionSettledEvent,
} from './motion';
import {
  clearPrimaryScrolls,
  clearScrollStateListeners,
  dispatchScrollStateEvents,
  primaryScrollStackDepth,
  scrollObserverCount,
  setPrimaryScrollReporter,
  type ScrollStateEvent,
} from './scroll';
import {
  clearTextInputHostListeners,
  dispatchTextInputHostEvent,
  type TextInputHostEvent,
} from './textInput';

import type { CommandPaletteHostFacts } from '../contracts/player';

export type ShellMenuKey =
  | 'Up'
  | 'Down'
  | 'Tab'
  | 'ShiftTab'
  | 'Home'
  | 'End'
  | 'Enter'
  | 'Space'
  | 'Escape';

export type TsOverlayKind = 'menu' | 'confirm' | 'input' | 'composer' | 'palette' | 'help';

export interface ShellNavInspect {
  readonly tracking: boolean;
  readonly selection: number;
  readonly position: number;
  readonly lift: number;
  readonly shown: number;
  readonly navActive: boolean;
  readonly miniActive: boolean;
}

export interface SearchOverlayState {
  readonly open: boolean;
  readonly active: boolean;
  readonly closing: boolean;
}

export interface ShellMotionState {
  readonly navInspect: {
    readonly tracking: boolean;
    readonly selection: number;
    readonly position: number;
    readonly lift: number;
    readonly shown: number;
  };
  readonly navActive: boolean;
  readonly miniVisible: boolean;
  readonly updateActive: boolean;
  readonly updateClosing: boolean;
  readonly tsOverlayOpen: boolean;
  readonly tsOverlayKind: TsOverlayKind | null;
  readonly tsOverlayActive: boolean;
  readonly tsOverlayClosing: boolean;
  readonly drawerOpen: boolean;
  readonly drawerSplit: boolean;
  readonly drawerScrollId?: number | null | undefined;
  readonly searchOpen?: boolean | undefined;
  readonly searchActive?: boolean | undefined;
  readonly searchClosing?: boolean | undefined;
}

export interface TsResourceStats {
  readonly layoutObservers: number;
  readonly scrollObservers: number;
  readonly primaryScrollDepth: number;
  readonly pendingDisposals: number;
  readonly failedDisposals: number;
}

export interface TsOverlayHostControl {
  readonly readRoot: () => NodeHandle | null;
  readonly dismiss: (immediate?: boolean) => boolean;
  readonly submit: () => boolean;
  readonly openPalette?: ((facts: CommandPaletteHostFacts) => void) | undefined;
  readonly openHelp?: (() => void) | undefined;
  readonly openCommentComposerFixture?:
    | ((name: string, payload: Record<string, unknown>) => boolean)
    | undefined;
  readonly insertComposerEmote?: ((text: string) => boolean) | undefined;
  readonly eraseComposerEmote?: (() => boolean) | undefined;
}

export type TransientCaptureMask = () => () => void;

const transientCaptureMasks = new Set<TransientCaptureMask>();
let activeCaptureRestores: Array<() => void> = [];

/**
 * Registers a transient visual state mask (e.g. card hover/press scale or HoverMore button)
 * that temporarily snaps to neutral resting values during `Scene::capture_page_offscreen`
 * and restores immediately after `abort_frame()`.
 */
export function registerTransientCaptureMask(scope: Scope, mask: TransientCaptureMask): () => void {
  transientCaptureMasks.add(mask);
  let active = true;
  const unregister = (): void => {
    if (!active) return;
    active = false;
    transientCaptureMasks.delete(mask);
  };
  scope.onCleanup(unregister);
  return unregister;
}

export function setTransientCaptureClean(clean: boolean): void {
  if (clean) {
    if (activeCaptureRestores.length > 0) return;
    const restores: Array<() => void> = [];
    for (const mask of transientCaptureMasks) {
      try {
        restores.push(mask());
      } catch {
        // Ignore disposed transient slots during teardown.
      }
    }
    activeCaptureRestores = restores;
    return;
  }
  if (activeCaptureRestores.length === 0) return;
  const restores = activeCaptureRestores;
  activeCaptureRestores = [];
  for (let i = restores.length - 1; i >= 0; i--) {
    try {
      restores[i]!();
    } catch {
      // Ignore disposed transient slots during teardown.
    }
  }
}

export function clearTransientCaptureMasks(): void {
  activeCaptureRestores = [];
  transientCaptureMasks.clear();
}

export interface CoverOverlayFallbackSize {
  readonly width: number;
  readonly height: number;
  readonly radius: number;
}

export interface AppInteractionBridge extends StandardInteractionBridge {
  dispatchMenuKey(key: string): boolean;
  readNavInspect(): ShellNavInspect | null;
  readShellMotionState(): ShellMotionState | null;
  readSearchOverlayState(): SearchOverlayState | null;
  readTsOverlayRoot(): NodeHandle | null;
  dismissTsOverlay(immediate?: boolean): boolean;
  submitTsOverlay(): boolean;
  openCommandPalette(facts: CommandPaletteHostFacts): boolean;
  openShortcutHelp(): boolean;
  openCommentComposerFixture(name: string, payload: Record<string, unknown>): boolean;
  insertComposerEmote(text: string): boolean;
  eraseComposerEmote(): boolean;
  readTsResourceStats(): TsResourceStats;
  syncPageScrollable(scrollable: boolean): ShellNavInspect | null;
  clearTransitionMask(): void;
  setCaptureClean(active: boolean): void;
  setCoverOverlayPayload(
    keys: readonly (string | null | undefined)[] | null,
    fallbackSize?: CoverOverlayFallbackSize | null,
  ): boolean;
  dispatchScrollEvents(events: readonly ScrollStateEvent[]): void;
  dispatchMotionSettled(events: readonly MotionSettledEvent[]): number;
  dispatchTextInputHostEvent(event: TextInputHostEvent): boolean;
}

interface InteractionsGlobalScope {
  __lim_interactions?: AppInteractionBridge | undefined;
  __limSetPrimaryScroll?: ((id: number | null) => void) | undefined;
}

const g = globalThis as unknown as InteractionsGlobalScope;

const MENU_KEY_SET = new Set<string>([
  'Up',
  'Down',
  'Tab',
  'ShiftTab',
  'Home',
  'End',
  'Enter',
  'Space',
  'Escape',
]);

export interface AppInteractions {
  readonly registry: InteractionRegistry;
  readonly bridge: AppInteractionBridge;
  setMenuKeyHandler(handler: ((key: ShellMenuKey) => boolean) | null): void;
  setNavInspectReader(reader: (() => ShellNavInspect) | null): void;
  setShellMotionReader(reader: (() => ShellMotionState) | null): void;
  setSearchOverlayReader(reader: (() => SearchOverlayState) | null): void;
  setTsOverlayControl(control: TsOverlayHostControl | null): void;
  setPageScrollableHandler(handler: ((scrollable: boolean) => void) | null): void;
  setClearTransitionMaskHandler(handler: (() => void) | null): void;
  setCoverOverlayHandler(
    handler:
      | ((
          keys: readonly (string | null | undefined)[] | null,
          fallbackSize?: CoverOverlayFallbackSize | null,
        ) => boolean)
      | null,
  ): void;
  installGlobal(): () => void;
}

export function createAppInteractions(): AppInteractions {
  const registry = new InteractionRegistry();
  let menuKeyHandler: ((key: ShellMenuKey) => boolean) | null = null;
  let navInspectReader: (() => ShellNavInspect) | null = null;
  let shellMotionReader: (() => ShellMotionState) | null = null;
  let searchOverlayReader: (() => SearchOverlayState) | null = null;
  let tsOverlayControl: TsOverlayHostControl | null = null;
  let pageScrollableHandler: ((scrollable: boolean) => void) | null = null;
  let clearTransitionMaskHandler: (() => void) | null = null;
  let coverOverlayHandler:
    | ((
        keys: readonly (string | null | undefined)[] | null,
        fallbackSize?: CoverOverlayFallbackSize | null,
      ) => boolean)
    | null = null;
  const runBatched = <R>(fn: () => R): R => {
    const result = batch(fn);
    flushAll();
    return result;
  };
  const baseBridge = registry.bridge();
  const bridge: AppInteractionBridge = {
    ...baseBridge,
    dispatchMenuKey(key: string): boolean {
      if (menuKeyHandler === null || !MENU_KEY_SET.has(key)) {
        return false;
      }
      const handler = menuKeyHandler;
      return runBatched(() => handler(key as ShellMenuKey));
    },
    readNavInspect(): ShellNavInspect | null {
      return navInspectReader !== null ? navInspectReader() : null;
    },
    readShellMotionState(): ShellMotionState | null {
      return shellMotionReader !== null ? shellMotionReader() : null;
    },
    readSearchOverlayState(): SearchOverlayState | null {
      return searchOverlayReader !== null ? searchOverlayReader() : null;
    },
    readTsOverlayRoot(): NodeHandle | null {
      return tsOverlayControl !== null ? tsOverlayControl.readRoot() : null;
    },
    dismissTsOverlay(immediate = false): boolean {
      if (tsOverlayControl === null) {
        return false;
      }
      const ctrl = tsOverlayControl;
      return runBatched(() => ctrl.dismiss(immediate));
    },
    submitTsOverlay(): boolean {
      if (tsOverlayControl === null) {
        return false;
      }
      const ctrl = tsOverlayControl;
      return runBatched(() => ctrl.submit());
    },
    openCommandPalette(facts: CommandPaletteHostFacts): boolean {
      if (!tsOverlayControl?.openPalette) {
        return false;
      }
      const openPalette = tsOverlayControl.openPalette;
      runBatched(() => openPalette(facts));
      return true;
    },
    openShortcutHelp(): boolean {
      if (!tsOverlayControl?.openHelp) {
        return false;
      }
      const openHelp = tsOverlayControl.openHelp;
      runBatched(() => openHelp());
      return true;
    },
    openCommentComposerFixture(name: string, payload: Record<string, unknown>): boolean {
      if (!tsOverlayControl?.openCommentComposerFixture) {
        return false;
      }
      const fn = tsOverlayControl.openCommentComposerFixture;
      return runBatched(() => fn(name, payload));
    },
    insertComposerEmote(text: string): boolean {
      if (!tsOverlayControl?.insertComposerEmote) {
        return false;
      }
      const fn = tsOverlayControl.insertComposerEmote;
      return runBatched(() => fn(text));
    },
    eraseComposerEmote(): boolean {
      if (!tsOverlayControl?.eraseComposerEmote) {
        return false;
      }
      const fn = tsOverlayControl.eraseComposerEmote;
      return runBatched(() => fn());
    },
    readTsResourceStats(): TsResourceStats {
      return {
        layoutObservers: observedLayoutCount(),
        scrollObservers: scrollObserverCount(),
        primaryScrollDepth: primaryScrollStackDepth(),
        pendingDisposals: pendingDisposalCount(),
        failedDisposals: pendingFailedDisposalCount(),
      };
    },
    syncPageScrollable(scrollable: boolean): ShellNavInspect | null {
      if (pageScrollableHandler === null) {
        return null;
      }
      const handler = pageScrollableHandler;
      runBatched(() => handler(scrollable));
      return navInspectReader !== null ? navInspectReader() : null;
    },
    clearTransitionMask(): void {
      if (clearTransitionMaskHandler === null) {
        return;
      }
      const handler = clearTransitionMaskHandler;
      runBatched(() => handler());
    },
    setCaptureClean(active: boolean): void {
      setTransientCaptureClean(active);
    },
    setCoverOverlayPayload(
      keys: readonly (string | null | undefined)[] | null,
      fallbackSize?: CoverOverlayFallbackSize | null,
    ): boolean {
      if (coverOverlayHandler === null) {
        return false;
      }
      const handler = coverOverlayHandler;
      // The handler measures the mounted decoration immediately after
      // installing it. Flush the keyed branch before it reads Taffy geometry.
      const result = handler(keys, fallbackSize);
      flushAll();
      return result;
    },
    dispatchScrollEvents(events: readonly ScrollStateEvent[]): void {
      if (!Array.isArray(events) || events.length === 0) return;
      runBatched(() => dispatchScrollStateEvents(events));
    },
    dispatchMotionSettled(events: readonly MotionSettledEvent[]): number {
      if (!Array.isArray(events) || events.length === 0) return 0;
      return runBatched(() => dispatchMotionSettledEvents(events));
    },
    dispatchTextInputHostEvent(event: TextInputHostEvent): boolean {
      if (!event || typeof event !== 'object') return false;
      return runBatched(() => dispatchTextInputHostEvent(event));
    },
  };

  return {
    registry,
    bridge,
    setMenuKeyHandler(handler: ((key: ShellMenuKey) => boolean) | null): void {
      menuKeyHandler = handler;
    },
    setNavInspectReader(reader: (() => ShellNavInspect) | null): void {
      navInspectReader = reader;
    },
    setShellMotionReader(reader: (() => ShellMotionState) | null): void {
      shellMotionReader = reader;
    },
    setSearchOverlayReader(reader: (() => SearchOverlayState) | null): void {
      searchOverlayReader = reader;
    },
    setTsOverlayControl(control: TsOverlayHostControl | null): void {
      tsOverlayControl = control;
    },
    setPageScrollableHandler(handler: ((scrollable: boolean) => void) | null): void {
      pageScrollableHandler = handler;
    },
    setClearTransitionMaskHandler(handler: (() => void) | null): void {
      clearTransitionMaskHandler = handler;
    },
    setCoverOverlayHandler(handler): void {
      coverOverlayHandler = handler;
    },
    installGlobal(): () => void {
      g.__lim_interactions = bridge;
      setPrimaryScrollReporter((id) => {
        g.__limSetPrimaryScroll?.(id);
      });
      let uninstalled = false;
      return () => {
        if (uninstalled) return;
        uninstalled = true;
        menuKeyHandler = null;
        navInspectReader = null;
        shellMotionReader = null;
        searchOverlayReader = null;
        tsOverlayControl = null;
        pageScrollableHandler = null;
        clearTransitionMaskHandler = null;
        coverOverlayHandler = null;
        if (g.__lim_interactions === bridge) {
          g.__lim_interactions = undefined;
        }
        setPrimaryScrollReporter(null);
        clearPrimaryScrolls();
        clearTransientCaptureMasks();
        registry.clearAll();
        clearScrollStateListeners();
        clearMotionSettledListeners();
        clearTextInputHostListeners();
      };
    },
  };
}
