/**
 * Explicit hierarchical `Scope` (`ScopeImpl` prototype class with lazy collections) providing
 * deterministic multi-phase, failure-safe native resource disposal:
 *
 *   Phase 0  : Stop all reactive effects in the disposing subtree (no re-entry mid-teardown).
 *   Phase 1a : Notify `attach` cleanups (LIFO) & `onUnmountNode` bottom-up + run user `onCleanup`
 *              callbacks & child scopes in exact interleaved LIFO order while `NodeHandle`s are live.
 *   Phase 1b : Remove owned host nodes (`engine().removeNode`) + detach pure-JS anchors.
 *   Phase 2/3: Native resource retirement (`reactive` -> `picture` -> `effect` -> `slot`),
 *              child-first across scopes and LIFO within each scope:
 *              - When inside an active update wave (`isInUpdate()`), deferred to the global
 *                scheduler so sibling effects can unbind surviving nodes BEFORE native handles
 *                are destroyed.
 *              - When outside an update wave, runs `flushPendingVisuals()` first and then
 *                retires resources synchronously (blocking retirement if `setVisual` fails!).
 *
 * Zero ambient global `activeScope` — ownership is 100% explicit via `Scope` parameters.
 */

import {
  NATIVE_PHASE_ORDER,
  enqueueDeferredScope,
  enterUpdate,
  exitUpdate,
  flushAll,
  flushPendingVisuals,
  hasPendingDisposals,
  isInUpdate,
} from './scheduler';
import type { DeferredResourceEntry, NativeResourcePhase, RetirableScope } from './scheduler';

export interface Disposable {
  dispose(): void;
}

export interface HostNodeTeardown {
  /** Called in Phase 1a (bottom-up) while NodeHandles are still live in `lim-ui-core`. */
  notifyUnmount(): void;
  /** Called in Phase 1b to call `engine().removeNode(...)` / detach pure-JS anchors. */
  removeHost(): void;
}

enum CleanupKind {
  Fn = 'fn',
  Child = 'child',
}

type CleanupItem =
  | { readonly kind: CleanupKind.Fn; readonly fn: () => void }
  | { readonly kind: CleanupKind.Child; readonly scope: ScopeImpl };

export interface Scope extends Disposable {
  readonly disposed: boolean;
  /** True once disposal has started (forbids allocating new resources even if prior disposal threw). */
  readonly closing: boolean;
  /** Number of native resource disposers still pending across this scope (and its disposing subtree). */
  readonly pendingCount: number;
  readonly parent: Scope | null;
  onCleanup(fn: () => void): void;
  own<T extends Disposable>(resource: T): T;
  onResourceDispose(phase: NativeResourcePhase, fn: () => void): void;
  dispose(): void;
}

export class ScopeImpl implements Scope, RetirableScope {
  readonly parent: ScopeImpl | null;

  private _isDisposed = false;
  private _isClosing = false;
  private _structuralDone = false;

  private _effectStops: Array<() => void> | null = null;
  private _cleanups: CleanupItem[] | null = null;
  private _hostNodes: HostNodeTeardown[] | null = null;
  private _resources: DeferredResourceEntry[] | null = null;
  private _retiredEntries: DeferredResourceEntry[] | null = null;
  private _children: Set<ScopeImpl> | null = null;
  private _retainedSubtree: ScopeImpl[] | null = null;

  constructor(parent: ScopeImpl | null) {
    this.parent = parent;
    if (parent !== null) {
      parent.addChild(this);
    }
  }

  get disposed(): boolean {
    return this._isDisposed;
  }

  get closing(): boolean {
    return this._isClosing;
  }

  private _ownPendingCount(): number {
    let n = 0;
    const res = this._resources;
    if (res !== null) {
      for (let i = 0; i < res.length; i++) {
        if (!res[i]!.done) n++;
      }
    }
    const ret = this._retiredEntries;
    if (ret !== null) {
      for (let i = 0; i < ret.length; i++) {
        if (!ret[i]!.done) n++;
      }
    }
    return n;
  }

  get pendingCount(): number {
    const sub = this._retainedSubtree;
    if (sub !== null) {
      let total = 0;
      for (let i = 0; i < sub.length; i++) {
        const member = sub[i]!;
        total += member === this ? this._ownPendingCount() : member.pendingCount;
      }
      return total;
    }
    return this._ownPendingCount();
  }

  assertOpen(action: string): void {
    if (this._isDisposed || this._isClosing) {
      throw new Error(`[@lim/signals-runtime] Cannot ${action} on a disposed/closing Scope.`);
    }
  }

  onCleanup(fn: () => void): void {
    this.assertOpen('register cleanup');
    if (this._cleanups === null) {
      this._cleanups = [];
    }
    this._cleanups.push({ kind: CleanupKind.Fn, fn });
  }

  own<T extends Disposable>(resource: T): T {
    this.assertOpen('own resource');
    this.onCleanup(() => resource.dispose());
    return resource;
  }

  onResourceDispose(phase: NativeResourcePhase, fn: () => void): void {
    this.assertOpen('register native resource disposer');
    if (this._resources === null) {
      this._resources = [];
    }
    this._resources.push({ phase, fn, done: false, owner: this });
  }

  /**
   * Tracks a replaced managed handle entry owned by this scope from retirement until `done === true`.
   */
  _addRetiredEntry(entry: DeferredResourceEntry): void {
    if (this._retiredEntries === null) {
      this._retiredEntries = [];
    }
    this._retiredEntries.push(entry);
  }

  trackEffect(stop: () => void): void {
    if (this._isDisposed || this._isClosing) {
      stop();
      return;
    }
    if (this._effectStops === null) {
      this._effectStops = [];
    }
    this._effectStops.push(stop);
  }

  trackHostNode(teardown: HostNodeTeardown): void {
    if (this._isDisposed || this._isClosing) {
      teardown.notifyUnmount();
      teardown.removeHost();
      return;
    }
    if (this._hostNodes === null) {
      this._hostNodes = [];
    }
    this._hostNodes.push(teardown);
  }

  addChild(child: ScopeImpl): void {
    if (this._isDisposed || this._isClosing) {
      child.dispose();
      return;
    }
    if (this._children === null) {
      this._children = new Set();
    }
    if (this._cleanups === null) {
      this._cleanups = [];
    }
    this._children.add(child);
    this._cleanups.push({ kind: CleanupKind.Child, scope: child });
  }

  removeChild(child: ScopeImpl): void {
    this._children?.delete(child);
    const list = this._cleanups;
    if (list === null) return;
    for (let i = list.length - 1; i >= 0; i--) {
      const item = list[i];
      if (item !== undefined && item.kind === CleanupKind.Child && item.scope === child) {
        list.splice(i, 1);
        break;
      }
    }
  }

  _collectSubtree(out: ScopeImpl[]): void {
    if (this._structuralDone) return;
    this._isClosing = true;
    this._structuralDone = true;
    const ch = this._children;
    if (ch !== null && ch.size > 0) {
      const childList = Array.from(ch);
      ch.clear();
      // Post-order: children first (in reverse creation order), then self.
      for (let i = childList.length - 1; i >= 0; i--) {
        childList[i]!._collectSubtree(out);
      }
    }
    out.push(this);
  }

  _stopEffects(recordError: (err: unknown) => void): void {
    const stops = this._effectStops;
    if (stops === null) return;
    for (let i = stops.length - 1; i >= 0; i--) {
      const stop = stops[i];
      if (stop === undefined) continue;
      try {
        stop();
      } catch (err) {
        recordError(err);
      }
    }
    stops.length = 0;
  }

  _runPhase1a(recordError: (err: unknown) => void): void {
    const nodes = this._hostNodes;
    if (nodes !== null) {
      for (let i = nodes.length - 1; i >= 0; i--) {
        const node = nodes[i];
        if (node === undefined) continue;
        try {
          node.notifyUnmount();
        } catch (err) {
          recordError(err);
        }
      }
    }
    const list = this._cleanups;
    if (list !== null) {
      for (let i = list.length - 1; i >= 0; i--) {
        const item = list[i];
        if (item === undefined) continue;
        if (item.kind === CleanupKind.Child) {
          item.scope._runPhase1a(recordError);
        } else {
          try {
            item.fn();
          } catch (err) {
            recordError(err);
          }
        }
      }
      list.length = 0;
    }
  }

  _runPhase1b(recordError: (err: unknown) => void): void {
    const nodes = this._hostNodes;
    if (nodes === null) return;
    for (let i = nodes.length - 1; i >= 0; i--) {
      const node = nodes[i];
      if (node === undefined) continue;
      try {
        node.removeHost();
      } catch (err) {
        recordError(err);
      }
    }
    nodes.length = 0;
  }

  _runResourcePhase(
    phase: NativeResourcePhase,
    attempted: Set<DeferredResourceEntry>,
    recordError: (err: unknown) => void,
  ): void {
    const ret = this._retiredEntries;
    if (ret !== null) {
      for (let i = ret.length - 1; i >= 0; i--) {
        const entry = ret[i]!;
        if (entry.done || entry.phase !== phase || attempted.has(entry)) continue;
        attempted.add(entry);
        try {
          entry.fn();
          entry.done = true;
        } catch (err) {
          recordError(err);
        }
      }
    }
    const res = this._resources;
    if (res !== null) {
      for (let i = res.length - 1; i >= 0; i--) {
        const entry = res[i]!;
        if (entry.done || entry.phase !== phase || attempted.has(entry)) continue;
        attempted.add(entry);
        try {
          entry.fn();
          entry.done = true;
        } catch (err) {
          recordError(err);
        }
      }
    }
  }

  private _compactOwnEntries(): void {
    const res = this._resources;
    if (res !== null) {
      let write = 0;
      for (let i = 0; i < res.length; i++) {
        const entry = res[i]!;
        if (!entry.done) {
          res[write++] = entry;
        }
      }
      res.length = write;
    }
    const ret = this._retiredEntries;
    if (ret !== null) {
      let write = 0;
      for (let i = 0; i < ret.length; i++) {
        const entry = ret[i]!;
        if (!entry.done) {
          ret[write++] = entry;
        }
      }
      ret.length = write;
    }
  }

  _compactMember(): void {
    this._compactOwnEntries();
    // Only mark non-root leaf/member scopes disposed here; a subtree root with
    // `_retainedSubtree !== null` is marked disposed ONLY when its entire subtree reaches 0 pending!
    if (this._structuralDone && this._retainedSubtree === null && this._ownPendingCount() === 0) {
      this._isDisposed = true;
    }
  }

  _collectDeferredResources(phase: NativeResourcePhase, out: DeferredResourceEntry[]): void {
    const sub = this._retainedSubtree;
    if (sub !== null) {
      for (let i = 0; i < sub.length; i++) {
        const member = sub[i]!;
        if (member === this) {
          this._appendOwnPhaseEntries(phase, out);
        } else {
          member._collectDeferredResources(phase, out);
        }
      }
      return;
    }
    this._appendOwnPhaseEntries(phase, out);
  }

  private _appendOwnPhaseEntries(phase: NativeResourcePhase, out: DeferredResourceEntry[]): void {
    const ret = this._retiredEntries;
    if (ret !== null) {
      for (let i = ret.length - 1; i >= 0; i--) {
        const entry = ret[i]!;
        if (!entry.done && entry.phase === phase) {
          out.push(entry);
        }
      }
    }
    const res = this._resources;
    if (res !== null) {
      for (let i = res.length - 1; i >= 0; i--) {
        const entry = res[i]!;
        if (!entry.done && entry.phase === phase) {
          out.push(entry);
        }
      }
    }
  }

  _finalizeAfterDeferredFlush(): void {
    const sub = this._retainedSubtree;
    if (sub !== null) {
      let anyPending = false;
      for (let i = 0; i < sub.length; i++) {
        const member = sub[i]!;
        if (member === this) {
          this._compactOwnEntries();
          if (this._ownPendingCount() > 0) {
            anyPending = true;
          }
        } else {
          member._compactMember();
          if (!member._isDisposed || member._ownPendingCount() > 0) {
            anyPending = true;
          }
        }
      }
      if (!anyPending) {
        this._retainedSubtree = null;
        this._isDisposed = true;
      }
      return;
    }
    this._compactMember();
  }

  private _runStructuralTeardown(subtree: ScopeImpl[], recordError: (err: unknown) => void): void {
    // Phase 0: Stop all reactive effects across the disposing subtree.
    for (let i = 0; i < subtree.length; i++) {
      subtree[i]!._stopEffects(recordError);
    }

    // Phase 1a: Bottom-up `attach` cleanups / `onUnmountNode` + strict interleaved LIFO `onCleanup`.
    this._runPhase1a(recordError);

    // Phase 1b: Remove owned host nodes from `lim-ui-core`.
    for (let i = 0; i < subtree.length; i++) {
      subtree[i]!._runPhase1b(recordError);
    }
  }

  dispose(): void {
    if (this._isDisposed) return;

    let firstError: unknown = undefined;
    let hasError = false;
    const recordError = (err: unknown): void => {
      if (!hasError) {
        firstError = err;
        hasError = true;
      }
    };

    let subtree: ScopeImpl[];
    if (!this._structuralDone) {
      if (this.parent !== null) {
        this.parent.removeChild(this);
      }
      subtree = [];
      this._collectSubtree(subtree);
      this._retainedSubtree = subtree;
      // Hold an update guard across Phase 0 + 1a + 1b so any `deferDisposePicture` /
      // `enqueueVisual` triggered by Phase 1a `onCleanup` callbacks never fires before Phase 1b
      // `removeNode` has unbound all nodes in the disposing subtree.
      enterUpdate();
      try {
        this._runStructuralTeardown(subtree, recordError);
      } finally {
        exitUpdate();
      }
    } else {
      subtree = this._retainedSubtree ?? [this];
    }

    if (isInUpdate()) {
      let hasPendingResources = false;
      for (let i = 0; i < subtree.length; i++) {
        if (subtree[i]!._ownPendingCount() > 0) {
          hasPendingResources = true;
          break;
        }
      }
      if (hasPendingResources) {
        enqueueDeferredScope(this);
      } else {
        this._finalizeAfterDeferredFlush();
      }
      if (hasError) {
        throw firstError;
      }
      return;
    }

    // Outside an update wave: flush pending visuals FIRST; if `setVisual` fails, block
    // dependent native retirement so live nodes never lose handles prematurely!
    let visualFailed = false;
    try {
      flushPendingVisuals();
    } catch (err) {
      visualFailed = true;
      recordError(err);
    }

    if (!visualFailed) {
      const attempted = new Set<DeferredResourceEntry>();
      for (const phase of NATIVE_PHASE_ORDER) {
        for (let i = 0; i < subtree.length; i++) {
          subtree[i]!._runResourcePhase(phase, attempted, recordError);
        }
      }
      this._finalizeAfterDeferredFlush();
      if (hasPendingDisposals()) {
        try {
          flushAll();
        } catch (err) {
          recordError(err);
        }
      }
    }

    if (hasError) {
      throw firstError;
    }
  }

  /**
   * Disposes this scope as a `scopedEffect` re-run cleanup: runs Phase 0 + 1a + 1b immediately
   * and ALWAYS defers native resource retirement until after the next visual flush.
   */
  disposeForRerun(): void {
    if (this._isDisposed) return;
    if (this.parent !== null) {
      this.parent.removeChild(this);
    }

    const subtree: ScopeImpl[] = [];
    this._collectSubtree(subtree);
    this._retainedSubtree = subtree;

    let firstError: unknown = undefined;
    let hasError = false;
    const recordError = (err: unknown): void => {
      if (!hasError) {
        firstError = err;
        hasError = true;
      }
    };

    this._runStructuralTeardown(subtree, recordError);

    let hasPendingResources = false;
    for (let i = 0; i < subtree.length; i++) {
      if (subtree[i]!._ownPendingCount() > 0) {
        hasPendingResources = true;
        break;
      }
    }
    if (hasPendingResources) {
      enqueueDeferredScope(this);
    } else {
      this._finalizeAfterDeferredFlush();
    }

    if (hasError) {
      throw firstError;
    }
  }
}

/** Validates and narrows an external `Scope` reference to `ScopeImpl`. */
export function asInternalScope(scope: Scope): ScopeImpl {
  if (!(scope instanceof ScopeImpl)) {
    throw new Error('[@lim/signals-runtime] Expected a valid Scope created by createScope().');
  }
  return scope;
}

/** Internal helper creating a child scope directly attached to an explicit parent. */
export function createChildScope(parent: ScopeImpl | null): ScopeImpl {
  return new ScopeImpl(parent);
}

/**
 * Creates a new explicit `Scope`.
 * - `createScope()` creates a detached root scope.
 * - `createScope(parent)` creates a child scope owned by `parent`.
 * - Passing a setup callback `fn(scope)` automatically disposes the partially constructed scope
 *   if `fn` throws before re-throwing the error.
 */
export function createScope(): Scope;
export function createScope(parent: Scope): Scope;
export function createScope<T>(fn: (scope: Scope) => T): {
  readonly scope: Scope;
  readonly result: T;
};
export function createScope<T>(
  parent: Scope,
  fn: (scope: Scope) => T,
): { readonly scope: Scope; readonly result: T };
export function createScope<T>(
  parentOrFn?: Scope | ((scope: Scope) => T),
  maybeFn?: (scope: Scope) => T,
): Scope | { readonly scope: Scope; readonly result: T } {
  let parent: ScopeImpl | null = null;
  let fn: ((scope: Scope) => T) | undefined = undefined;

  if (typeof parentOrFn === 'function') {
    fn = parentOrFn;
  } else if (parentOrFn !== undefined) {
    parent = asInternalScope(parentOrFn);
    parent.assertOpen('create child Scope');
    fn = maybeFn;
  }

  const scope = new ScopeImpl(parent);
  if (fn === undefined) {
    return scope;
  }

  try {
    const result = fn(scope);
    return { scope, result };
  } catch (err) {
    scope.dispose();
    throw err;
  }
}
