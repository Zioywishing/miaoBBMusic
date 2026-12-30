import { computed } from '@lim/signals-runtime';
import type { Intent } from '../contracts/controls';
export interface Controls {
  readonly read: () => object;
  accept: (action: Intent) => boolean;
}
export function bindControls<E extends Intent>(
  keys: readonly E['kind'][],
  apply: (e: E) => void,
  read: () => object,
): Controls {
  return {
    read,
    accept(action) {
      if (!keys.includes(action.kind)) return false;
      apply(action as E);
      return true;
    },
  };
}
export function combine(...parts: Controls[]): Controls {
  return {
    accept: (event) => parts.some((p) => p.accept(event)),
    read: computed(() => Object.freeze(Object.assign({}, ...parts.map((p) => p.read()))) as object),
  };
}
