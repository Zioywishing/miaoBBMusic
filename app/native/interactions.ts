/**
 * Application interaction registry and global bridge installer (`globalThis.__lim_interactions`).
 *
 * Wraps every native-to-JS interaction dispatch in `batch()` + `flushAll()` so visual updates,
 * attachment changes, and deferred resource disposals commit deterministically per event.
 */

import { batch, flushAll } from '@lim/signals-runtime';
import { InteractionRegistry } from '@lim/signals-widgets';
import type { StandardInteractionBridge } from '@lim/signals-widgets';
import {
  clearPrimaryScrolls,
  clearScrollStateListeners,
  dispatchScrollStateEvents,
  setPrimaryScrollReporter,
  type ScrollStateEvent,
} from './scroll';
import {
  clearTextInputHostListeners,
  dispatchTextInputHostEvent,
  type TextInputHostEvent,
} from './textInput';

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

export interface ShellNavInspect {
  readonly tracking: boolean;
  readonly selection: number;
  readonly position: number;
  readonly lift: number;
  readonly shown: number;
  readonly navActive: boolean;
  readonly miniActive: boolean;
}

export interface AppInteractionBridge extends StandardInteractionBridge {
  dispatchMenuKey(key: string): boolean;
  readNavInspect(): ShellNavInspect | null;
  syncPageScrollable(scrollable: boolean): ShellNavInspect | null;
  dispatchScrollEvents(events: readonly ScrollStateEvent[]): void;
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
  setPageScrollableHandler(handler: ((scrollable: boolean) => void) | null): void;
  installGlobal(): () => void;
}

export function createAppInteractions(): AppInteractions {
  const registry = new InteractionRegistry();
  let menuKeyHandler: ((key: ShellMenuKey) => boolean) | null = null;
  let navInspectReader: (() => ShellNavInspect) | null = null;
  let pageScrollableHandler: ((scrollable: boolean) => void) | null = null;
  const runBatched = <R>(fn: () => R): R => {
    const result = batch(fn);
    flushAll();
    return result;
  };
  const baseBridge = registry.bridge(runBatched);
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
    syncPageScrollable(scrollable: boolean): ShellNavInspect | null {
      if (pageScrollableHandler === null) {
        return null;
      }
      const handler = pageScrollableHandler;
      runBatched(() => handler(scrollable));
      return navInspectReader !== null ? navInspectReader() : null;
    },
    dispatchScrollEvents(events: readonly ScrollStateEvent[]): void {
      if (!Array.isArray(events) || events.length === 0) return;
      runBatched(() => dispatchScrollStateEvents(events));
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
    setPageScrollableHandler(handler: ((scrollable: boolean) => void) | null): void {
      pageScrollableHandler = handler;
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
        pageScrollableHandler = null;
        if (g.__lim_interactions === bridge) {
          g.__lim_interactions = undefined;
        }
        setPrimaryScrollReporter(null);
        clearPrimaryScrolls();
        registry.clearAll();
        clearScrollStateListeners();
        clearTextInputHostListeners();
      };
    },
  };
}
