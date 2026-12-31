/**
 * Typed UI intent channel bridging interactive TS components to the host navigation/action layer
 * via `globalThis.__lim_ui_intents`.
 */

import type { Dest } from '../router/routes';

export type UiIntentParams = Readonly<Record<string, string | number | boolean>>;

export type UiIntentCommand =
  | 'history.articleNotice'
  | 'ui.dismiss'
  | 'ui.dismissSessionExpired'
  | 'ui.update.start'
  | 'ui.update.cancel'
  | 'ui.update.browser'
  | 'player.toggle'
  | 'player.next'
  | 'player.prev'
  | 'player.sleep'
  | 'player.queue'
  | 'player.close';

export type UiIntent =
  | {
      readonly kind: 'go';
      readonly route: Dest;
      readonly params?: UiIntentParams | undefined;
    }
  | {
      readonly kind: 'replace';
      readonly route: Dest;
      readonly params?: UiIntentParams | undefined;
    }
  | { readonly kind: 'back' }
  | { readonly kind: 'run'; readonly command: UiIntentCommand }
  | { readonly kind: 'menuSelect'; readonly index: number };

export interface LimUiIntentsGlobal {
  emit(intent: UiIntent): void;
}

interface UiIntentsGlobalScope {
  __lim_ui_intents?: LimUiIntentsGlobal | undefined;
}

const g = globalThis as unknown as UiIntentsGlobalScope;

let testSink: ((intent: UiIntent) => void) | null = null;

export function setTestUiIntentSink(fn: ((intent: UiIntent) => void) | null): void {
  testSink = fn;
}

export function emitUiIntent(intent: UiIntent): void {
  if (testSink !== null) {
    testSink(intent);
  }
  g.__lim_ui_intents?.emit(intent);
}
