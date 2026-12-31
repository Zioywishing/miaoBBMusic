/**
 * Application interaction registry and global bridge installer (`globalThis.__lim_interactions`).
 *
 * Wraps every native-to-JS interaction dispatch in `batch()` + `flushAll()` so visual updates,
 * attachment changes, and deferred resource disposals commit deterministically per event.
 */

import { batch, flushAll } from '@lim/signals-runtime';
import { InteractionRegistry } from '@lim/signals-widgets';
import type { StandardInteractionBridge } from '@lim/signals-widgets';

interface InteractionsGlobalScope {
  __lim_interactions?: StandardInteractionBridge | undefined;
}

const g = globalThis as unknown as InteractionsGlobalScope;

export interface AppInteractions {
  readonly registry: InteractionRegistry;
  readonly bridge: StandardInteractionBridge;
  installGlobal(): () => void;
}

export function createAppInteractions(): AppInteractions {
  const registry = new InteractionRegistry();
  const bridge = registry.bridge(<R>(fn: () => R): R => {
    const result = batch(fn);
    flushAll();
    return result;
  });

  return {
    registry,
    bridge,
    installGlobal(): () => void {
      g.__lim_interactions = bridge;
      let uninstalled = false;
      return () => {
        if (uninstalled) return;
        uninstalled = true;
        if (g.__lim_interactions === bridge) {
          g.__lim_interactions = undefined;
        }
        registry.clearAll();
      };
    },
  };
}
