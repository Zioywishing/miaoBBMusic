/**
 * Glitch-free Signals reactivity kernel over `alien-signals@3.2.1` + strict `Prop<T>` types.
 *
 * Key v2 invariants:
 * - Zero ambient `activeScope`: `effect(s, ...)`, `scopedEffect(s, ...)`, `watch(s, ...)` all
 *   require an explicit live `Scope`.
 * - Lightweight `effect(s, fn)` allocates ZERO per-run `runScope`; isolates `alien-signals`
 *   implicit parent-child effect linking via `setActiveSub(undefined)` around registration;
 *   runs returned cleanup untracked on rerun & in Scope Phase 1a (never Phase 0); and cleans up
 *   synchronously if the initial run throws so zero orphan subscriptions ever survive.
 * - Strict `Prop<T> = Accessor<T> | Static<T>` eliminates accidental bare `T` snapshots at `tsc`
 *   compile time while preserving zero-effect static fast paths via `fixed(v)`.
 *
 * Strictly zero VDOM, zero Proxy, zero DOM, zero `any`.
 */

import {
  computed as alienComputed,
  effect as alienEffect,
  endBatch,
  getBatchDepth,
  setActiveSub,
  signal as alienSignal,
  startBatch,
} from 'alien-signals';
import { enterUpdate, exitUpdate, flushAll, isInUpdate } from './scheduler';
import { asInternalScope, createChildScope } from './scope';
import type { Scope, ScopeImpl } from './scope';

// ---------------------------------------------------------------------------
// 1. Signals, Accessors & Strict `Prop<T>` (`Accessor<T> | Static<T>`)
// ---------------------------------------------------------------------------

export interface Signal<T> {
  (value: T): void;
  (): T;
}

export type Accessor<T> = () => T;

const STATIC_BOX = Symbol('lim.static');

/** Explicit static wrapper preventing accidental unwrapped signal snapshots on `Prop<T>`. */
export interface Static<T> {
  readonly [STATIC_BOX]: T;
}

/**
 * Dual-mode declarative UI prop: either a reactive `Accessor<T>` or an explicit `Static<T>`
 * created via `fixed(value)`. Bare `T` is rejected at `tsc` compile time!
 */
export type Prop<T> = Accessor<T> | Static<T>;

/** Explicitly marks a value as static (non-reactive) for a `Prop<T>` binding. */
export function fixed<T>(value: T): Static<T> {
  return { [STATIC_BOX]: value };
}

/** Internal runtime check distinguishing a `Static<T>` box from an `Accessor<T>`. */
export function isStaticProp<T>(prop: Prop<T>): prop is Static<T> {
  return typeof prop !== 'function';
}

/** Internal unwrapper for a `Static<T>` box. */
export function unwrapStatic<T>(prop: Static<T>): T {
  return prop[STATIC_BOX];
}

/** Reads a required or optional `Prop<T>` (tracks if `Accessor<T>`, unwraps if `Static<T>`). */
export function readProp<T>(prop: Prop<T>): T;
export function readProp<T>(prop: Prop<T> | undefined): T | undefined;
export function readProp<T>(prop: Prop<T> | undefined): T | undefined {
  if (prop === undefined) return undefined;
  return typeof prop === 'function' ? prop() : prop[STATIC_BOX];
}

/**
 * Reads an optional `Prop<T | undefined>`, falling back to `fallback` strictly when the prop
 * is omitted or evaluates to `undefined` (preserving `null`, `false`, `0`, and `""`).
 */
export function readPropOr<T>(prop: Prop<T | undefined> | undefined, fallback: NoInfer<T>): T {
  if (prop === undefined) return fallback;
  const value = typeof prop === 'function' ? prop() : prop[STATIC_BOX];
  return value === undefined ? fallback : value;
}

// ---------------------------------------------------------------------------
// 2. Reactive Primitives (`signal`, `computed`, `untrack`, `batch`)
// ---------------------------------------------------------------------------

let activeEffectBodyDepth = 0;
let pendingWritesDuringEffect = false;

function flushDeferredEffectBatch(): void {
  pendingWritesDuringEffect = false;
  let batchFailed = false;
  enterUpdate();
  try {
    endBatch();
  } catch (err) {
    batchFailed = true;
    throw err;
  } finally {
    exitUpdate();
  }
  if (!batchFailed && !isInUpdate() && getBatchDepth() === 0) {
    flushAll();
  }
}

/** Creates a fine-grained reactive signal backed directly by `alien-signals`. */
export function signal<T>(initialValue: T): Signal<T> {
  const raw = alienSignal(initialValue);
  function wrapped(value: T): void;
  function wrapped(): T;
  function wrapped(...args: [] | [T]): T | void {
    if (args.length === 0) {
      return raw();
    }
    if (activeEffectBodyDepth > 0 && !pendingWritesDuringEffect) {
      pendingWritesDuringEffect = true;
      startBatch();
    }
    // Outside an active batch/effect, hold a LIM-owned update frame across synchronous
    // `alien-signals` effect propagation so all sibling visual updates settle BEFORE
    // deferred native resource retirement!
    if (activeEffectBodyDepth === 0 && !isInUpdate() && getBatchDepth() === 0) {
      enterUpdate();
      let failed = false;
      try {
        raw(args[0]);
      } catch (err) {
        failed = true;
        throw err;
      } finally {
        exitUpdate();
      }
      if (!failed && !isInUpdate() && getBatchDepth() === 0) {
        flushAll();
      }
      return;
    }
    raw(args[0]);
  }
  return wrapped;
}

/** Creates a lazily evaluated, glitch-free memoized computed signal. */
export function computed<T>(getter: (previousValue?: T) => T): Accessor<T> {
  return alienComputed(getter);
}

/** Executes `fn` without tracking any signal reads in the active subscriber. */
export function untrack<T>(fn: () => T): T {
  const prev = setActiveSub(undefined);
  try {
    return fn();
  } finally {
    setActiveSub(prev);
  }
}

/**
 * Batches multiple signal writes into a single glitch-free flush, holding a LIM-owned
 * `updateDepth` across `alien-signals`'s `endBatch()` effect wave so all visual mutations
 * settle BEFORE deferred native resource disposals run.
 *
 * Preserves primary errors cleanly without masking them with secondary flush errors.
 */
export function batch<T>(fn: () => T): T {
  enterUpdate();
  startBatch();
  let result!: T;
  let primaryError: unknown = undefined;
  let hasPrimaryError = false;

  try {
    result = fn();
  } catch (err) {
    primaryError = err;
    hasPrimaryError = true;
  } finally {
    try {
      endBatch();
    } catch (err) {
      if (!hasPrimaryError) {
        primaryError = err;
        hasPrimaryError = true;
      }
    }
    exitUpdate();
  }

  if (hasPrimaryError) {
    throw primaryError;
  }

  if (!isInUpdate() && getBatchDepth() === 0) {
    flushAll();
  }

  return result;
}

// ---------------------------------------------------------------------------
// 3. Explicit-Scope Effects (`effect`, `scopedEffect`, `watch`)
// ---------------------------------------------------------------------------

/**
 * Installs a lightweight reactive effect owned by `scope` (ZERO per-run `runScope` allocation!).
 *
 * - Isolates `alien-signals` implicit parent-child effect linking so outer effect reruns NEVER
 *   silently stop an effect owned by an independent `scope`.
 * - Runs any returned cleanup function untracked before reruns, and in `scope` Phase 1a on
 *   teardown (strictly AFTER Phase 0 stops all effects in the disposing subtree).
 * - Cleans up deterministically if the initial synchronous run throws (zero orphan subscriptions).
 */
export function effect(scope: Scope, fn: () => void | (() => void)): () => void {
  const owner = asInternalScope(scope);
  owner.assertOpen('install effect');

  let stopped = false;
  let userCleanup: (() => void) | undefined = undefined;
  let cleanupRegisteredOnOwner = false;

  const runUserCleanup = (): void => {
    const cb = userCleanup;
    if (cb === undefined) return;
    userCleanup = undefined;
    activeEffectBodyDepth++;
    try {
      untrack(cb);
    } finally {
      activeEffectBodyDepth--;
      if (activeEffectBodyDepth === 0 && pendingWritesDuringEffect) {
        flushDeferredEffectBatch();
      }
    }
  };

  const runBody = (): void => {
    activeEffectBodyDepth++;
    try {
      if (userCleanup !== undefined) {
        const cb = userCleanup;
        userCleanup = undefined;
        untrack(cb);
      }
      const ret = fn();
      if (typeof ret === 'function') {
        userCleanup = ret;
        if (!cleanupRegisteredOnOwner && !owner.closing && !owner.disposed) {
          cleanupRegisteredOnOwner = true;
          owner.onCleanup(runUserCleanup);
        }
      }
    } finally {
      activeEffectBodyDepth--;
      if (activeEffectBodyDepth === 0 && pendingWritesDuringEffect) {
        flushDeferredEffectBatch();
      }
    }
  };

  let initialized = false;
  let failedInit = false;
  let initError: unknown = undefined;

  const prevOuterSub = setActiveSub(undefined);
  let stopRaw!: () => void;
  try {
    stopRaw = alienEffect(() => {
      if (stopped) return;
      if (!initialized) {
        initialized = true;
        try {
          runBody();
        } catch (err) {
          failedInit = true;
          initError = err;
        }
        return;
      }
      runBody();
    });
  } finally {
    setActiveSub(prevOuterSub);
  }

  if (failedInit) {
    stopped = true;
    stopRaw();
    try {
      runUserCleanup();
    } catch {
      // Preserve primary initialization error.
    }
    throw initError;
  }

  const stopSubscription = (): void => {
    if (stopped) return;
    stopped = true;
    stopRaw();
  };

  owner.trackEffect(stopSubscription);

  return (): void => {
    stopSubscription();
    runUserCleanup();
  };
}

/**
 * Installs a reactive effect that creates a dedicated child `Scope` (`runScope`) on every run,
 * tearing down the previous run via `disposeForRerun()` (deferring native resource retirement
 * until AFTER the next `flushPendingVisuals()`).
 */
export function scopedEffect(scope: Scope, fn: (runScope: Scope) => void): () => void {
  const owner = asInternalScope(scope);
  owner.assertOpen('install scopedEffect');

  const state: { runScope: ScopeImpl | null } = { runScope: null };
  let stopped = false;

  const runBody = (): void => {
    activeEffectBodyDepth++;
    try {
      if (state.runScope !== null) {
        const prevRun = state.runScope;
        state.runScope = null;
        prevRun.disposeForRerun();
      }
      const nextRun = createChildScope(owner);
      state.runScope = nextRun;
      fn(nextRun);
    } finally {
      activeEffectBodyDepth--;
      if (activeEffectBodyDepth === 0 && pendingWritesDuringEffect) {
        flushDeferredEffectBatch();
      }
    }
  };

  let initialized = false;
  let failedInit = false;
  let initError: unknown = undefined;

  const prevOuterSub = setActiveSub(undefined);
  let stopRaw!: () => void;
  try {
    stopRaw = alienEffect(() => {
      if (stopped) return;
      if (!initialized) {
        initialized = true;
        try {
          runBody();
        } catch (err) {
          failedInit = true;
          initError = err;
        }
        return;
      }
      runBody();
    });
  } finally {
    setActiveSub(prevOuterSub);
  }

  if (failedInit) {
    stopped = true;
    stopRaw();
    const failedRun = state.runScope;
    state.runScope = null;
    if (failedRun !== null) {
      try {
        failedRun.dispose();
      } catch {
        // Preserve primary initialization error.
      }
    }
    throw initError;
  }

  const stop = (): void => {
    if (stopped) return;
    stopped = true;
    stopRaw();
    const curRun = state.runScope;
    state.runScope = null;
    if (curRun !== null && !curRun.closing && !curRun.disposed) {
      curRun.dispose();
    }
  };

  owner.trackEffect(stop);

  return stop;
}

export interface WatchOptions<T> {
  readonly immediate?: boolean | undefined;
  readonly equals?: ((a: T, b: T) => boolean) | undefined;
}

/**
 * Shallow equality comparator for fixed-length tuple/array watch sources.
 */
export function shallowArrayEqual<T extends readonly unknown[]>(a: T, b: T): boolean {
  if (a === b) return true;
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i++) {
    if (!Object.is(a[i], b[i])) return false;
  }
  return true;
}

/**
 * Observes `source()` reactively on `scope` and invokes `cb(next, prev)` untracked whenever the
 * value changes under `equals` (default `Object.is`).
 *
 * Keeps `userCleanup` independent from `effect` re-runs so `equals` hits NEVER prematurely clear
 * the active callback cleanup. Both `equals` and cleanup execute untracked.
 */
export function watch<T>(
  scope: Scope,
  source: Accessor<T>,
  cb: (value: T, prevValue: T | undefined) => void | (() => void),
  options?: WatchOptions<T>,
): () => void {
  const owner = asInternalScope(scope);
  owner.assertOpen('install watch');

  const isEqual = options?.equals ?? Object.is;
  let prevBox: { value: T } | null = null;
  let userCleanup: (() => void) | undefined = undefined;

  const runUserCleanup = (): void => {
    const fn = userCleanup;
    if (fn === undefined) return;
    userCleanup = undefined;
    untrack(fn);
  };

  const stopEffect = effect(owner, () => {
    const next = source();
    if (prevBox === null) {
      prevBox = { value: next };
      if (options?.immediate === true) {
        const ret = untrack(() => cb(next, undefined));
        if (typeof ret === 'function') {
          userCleanup = ret;
        }
      }
      return;
    }
    const equal = untrack(() => isEqual(next, prevBox!.value));
    if (equal) {
      return;
    }
    const oldVal = prevBox.value;
    prevBox = { value: next };
    runUserCleanup();
    const ret = untrack(() => cb(next, oldVal));
    if (typeof ret === 'function') {
      userCleanup = ret;
    }
  });

  owner.onCleanup(runUserCleanup);

  return (): void => {
    stopEffect();
    runUserCleanup();
  };
}
