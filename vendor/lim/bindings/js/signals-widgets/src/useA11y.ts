/**
 * Native AccessKit Accessibility Composable (`@lim/signals-widgets`).
 *
 * Bridges signals semantic metadata directly to `lim-a11y-rquickjs` (`__lim_a11y`) with:
 * - Zero DOM/HTML abstraction
 * - Zero per-frame hot-path work
 * - Token-scoped ownership preventing stale teardowns from clobbering newer owners
 */

import { engine } from '@lim/ui-core';
import type { NodeHandle } from '@lim/ui-core';
import { watch } from '@lim/signals-runtime';
import type { NodeAttachment, Scope } from '@lim/signals-runtime';
import { A11yAction, hostA11y } from './host';
import type { LimA11yNodeSpec } from './host';

export interface A11yActionCallbacks {
  onClick?: ((handle: NodeHandle) => void) | undefined;
  onFocus?: ((handle: NodeHandle) => void) | undefined;
  onBlur?: ((handle: NodeHandle) => void) | undefined;
  onIncrement?: ((handle: NodeHandle) => void) | undefined;
  onDecrement?: ((handle: NodeHandle) => void) | undefined;
  onSetValue?: ((value: string | number, handle: NodeHandle) => void) | undefined;
  onSetTextSelection?:
    | ((selection: { anchorOffset: number; focusOffset: number }, handle: NodeHandle) => void)
    | undefined;
  onScrollUp?: ((handle: NodeHandle) => void) | undefined;
  onScrollDown?: ((handle: NodeHandle) => void) | undefined;
  onScrollLeft?: ((handle: NodeHandle) => void) | undefined;
  onScrollRight?: ((handle: NodeHandle) => void) | undefined;
}

export type A11yToken = symbol;

interface ActionEntry {
  handle: NodeHandle;
  callbacks: A11yActionCallbacks;
}

const actionRegistry = new Map<string, ActionEntry>();
const nodeTokens = new Map<string, A11yToken>();
let actionHandlerInstalled = false;

function nodeKeyOf(handle: NodeHandle): string {
  return engine().nodeKey(handle);
}

export function claimA11yToken(handle: NodeHandle): A11yToken {
  const token: A11yToken = Symbol('lim.a11yOwner');
  nodeTokens.set(nodeKeyOf(handle), token);
  return token;
}

export function resetA11yRegistry(): void {
  actionRegistry.clear();
  nodeTokens.clear();
  actionHandlerInstalled = false;
}

function ensureActionHandlerInstalled(): void {
  if (actionHandlerInstalled) return;
  const api = hostA11y();
  if (!api) return;
  actionHandlerInstalled = true;
  api.setActionHandler((node, action, payload) => {
    if (!node) return false;
    const key = nodeKeyOf(node);
    if (!key) return false;
    const entry = actionRegistry.get(key);
    if (!entry) return false;
    const cb = entry.callbacks;
    switch (action) {
      case A11yAction.Click:
        if (cb.onClick) {
          cb.onClick(node);
          return true;
        }
        return false;
      case A11yAction.Focus:
        if (cb.onFocus) {
          cb.onFocus(node);
          return true;
        }
        return false;
      case A11yAction.Blur:
        if (cb.onBlur) {
          cb.onBlur(node);
          return true;
        }
        return false;
      case A11yAction.Increment:
        if (cb.onIncrement) {
          cb.onIncrement(node);
          return true;
        }
        return false;
      case A11yAction.Decrement:
        if (cb.onDecrement) {
          cb.onDecrement(node);
          return true;
        }
        return false;
      case A11yAction.SetValue:
        if (cb.onSetValue && (typeof payload === 'string' || typeof payload === 'number')) {
          cb.onSetValue(payload, node);
          return true;
        }
        return false;
      case A11yAction.SetTextSelection:
        if (cb.onSetTextSelection && payload !== null && typeof payload === 'object') {
          const obj = payload as Record<string, unknown>;
          const anchorOffset = Number(obj['anchorOffset'] ?? 0);
          const focusOffset = Number(obj['focusOffset'] ?? anchorOffset);
          if (Number.isFinite(anchorOffset) && Number.isFinite(focusOffset)) {
            cb.onSetTextSelection({ anchorOffset, focusOffset }, node);
            return true;
          }
        }
        return false;
      case A11yAction.ScrollUp:
        if (cb.onScrollUp) {
          cb.onScrollUp(node);
          return true;
        }
        return false;
      case A11yAction.ScrollDown:
        if (cb.onScrollDown) {
          cb.onScrollDown(node);
          return true;
        }
        return false;
      case A11yAction.ScrollLeft:
        if (cb.onScrollLeft) {
          cb.onScrollLeft(node);
          return true;
        }
        return false;
      case A11yAction.ScrollRight:
        if (cb.onScrollRight) {
          cb.onScrollRight(node);
          return true;
        }
        return false;
      default:
        return false;
    }
  });
}

export function setA11yNode(
  handle: NodeHandle,
  spec: LimA11yNodeSpec | null,
  callbacks?: A11yActionCallbacks,
  token?: A11yToken,
): void {
  const api = hostA11y();
  if (!api) return;
  ensureActionHandlerInstalled();
  const key = nodeKeyOf(handle);
  if (token !== undefined && nodeTokens.get(key) !== token) {
    return;
  }
  if (spec === null) {
    actionRegistry.delete(key);
    if (token === undefined) {
      nodeTokens.delete(key);
    }
    if (engine().containsNode(handle)) {
      api.removeNode(handle);
    }
    return;
  }
  api.setNode(handle, spec);
  if (token === undefined) {
    nodeTokens.set(key, Symbol('lim.a11yAnon'));
  }
  if (callbacks) {
    actionRegistry.set(key, { handle, callbacks });
  } else {
    actionRegistry.delete(key);
  }
}

export function removeA11yNode(handle: NodeHandle, token?: A11yToken): void {
  const api = hostA11y();
  const key = nodeKeyOf(handle);
  if (token !== undefined && nodeTokens.get(key) !== token) {
    return;
  }
  actionRegistry.delete(key);
  nodeTokens.delete(key);
  if (!api) return;
  if (engine().containsNode(handle)) {
    api.removeNode(handle);
  }
}

export function setA11yFocus(handle: NodeHandle | null): void {
  const api = hostA11y();
  if (!api) return;
  if (handle !== null && !engine().containsNode(handle)) return;
  api.setFocus(handle);
}

export function announceA11y(message: string, polite = true): void {
  hostA11y()?.announce(message, polite);
}

export interface A11yHandle {
  readonly attach: NodeAttachment;
  syncNow(): void;
}

export function useA11y(
  scope: Scope,
  specSource: () => LimA11yNodeSpec | null,
  callbacks?: A11yActionCallbacks,
): A11yHandle {
  let mountedNode: NodeHandle | null = null;
  let mountedToken: A11yToken | undefined = undefined;

  function syncNow(): void {
    if (!mountedNode) return;
    setA11yNode(mountedNode, specSource(), callbacks, mountedToken);
  }

  const attach: NodeAttachment = (handle: NodeHandle) => {
    const token = claimA11yToken(handle);
    mountedNode = handle;
    mountedToken = token;
    setA11yNode(handle, specSource(), callbacks, token);
    return () => {
      removeA11yNode(handle, token);
      if (mountedNode === handle && mountedToken === token) {
        mountedNode = null;
        mountedToken = undefined;
      }
    };
  };

  watch(scope, specSource, () => {
    syncNow();
  });

  scope.onCleanup(() => {
    if (mountedNode !== null) {
      const h = mountedNode;
      const tok = mountedToken;
      mountedNode = null;
      mountedToken = undefined;
      removeA11yNode(h, tok);
    }
  });

  return {
    attach,
    syncNow,
  };
}
