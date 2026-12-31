/**
 * Post-flush commit scheduler coordinating:
 * 1. LIM-owned outer `updateDepth` across `alien-signals` `endBatch()` + effect propagation
 *    (so `Show`/`Switch`/`For` never eagerly destroy native slots mid-wave before sibling
 *    effects unbind surviving nodes).
 * 2. Failure-safe coalesced `setVisual` updates strictly BEFORE update-time `attach` sync
 *    strictly BEFORE global phased native resource retirement
 *    (`reactive` -> `picture` -> `effect` -> `slot`), child-first & LIFO within each scope.
 * 3. Unified retirement & explicit failure recovery:
 *    - `flushAll()` drains only newly queued tasks from the active wave (historical failures
 *      never poison subsequent normal updates).
 *    - `flushDeferredDisposals()` shares the exact same commit order (visuals -> attachments ->
 *      phased disposal) and explicitly retries both new and historical failed entries/scopes.
 *
 * Strictly zero DOM / `window` / `document` references — safe in bare QuickJS ES2020 and Bun.
 */

export enum NativeResourcePhase {
  Reactive = 'reactive',
  Picture = 'picture',
  Effect = 'effect',
  Slot = 'slot',
}

export const NATIVE_PHASE_ORDER: readonly NativeResourcePhase[] = [
  NativeResourcePhase.Reactive,
  NativeResourcePhase.Picture,
  NativeResourcePhase.Effect,
  NativeResourcePhase.Slot,
];

export interface DeferredResourceEntry {
  readonly phase: NativeResourcePhase;
  readonly fn: () => void;
  done: boolean;
  /** Original owning scope for managed resources; `null` for external standalone disposals. */
  readonly owner: RetirableScope | null;
}

export interface RetirableScope {
  readonly disposed: boolean;
  _collectDeferredResources(phase: NativeResourcePhase, out: DeferredResourceEntry[]): void;
  _finalizeAfterDeferredFlush(): void;
}

type VoidFn = () => void;

let visualFlusher: VoidFn | null = null;
let attachmentFlusher: VoidFn | null = null;

// Queued in child-first / scope-LIFO execution order (drained forward per phase so
// we NEVER double-reverse child-first subtrees!).
const deferredScopes: RetirableScope[] = [];
const deferredEntries: DeferredResourceEntry[] = [];

// Historical failed retirements awaiting explicit retry via `flushDeferredDisposals()` or
// `scope.dispose()`. Kept separate from normal `flushAll()` waves so an external `SlotInUse`
// never traps unrelated future updates in an infinite error loop.
const failedScopes: RetirableScope[] = [];
const failedEntries: DeferredResourceEntry[] = [];

let updateDepth = 0;
let postFlushScheduled = false;
let isCommitting = false;

const scheduleMicrotask: (cb: VoidFn) => void =
  typeof queueMicrotask === 'function'
    ? queueMicrotask
    : (cb: VoidFn) => {
        void Promise.resolve().then(cb);
      };

export function enterUpdate(): void {
  updateDepth++;
}

export function exitUpdate(): void {
  if (updateDepth > 0) {
    updateDepth--;
  }
}

export function isInUpdate(): boolean {
  return updateDepth > 0;
}

export function registerVisualFlusher(fn: VoidFn): void {
  visualFlusher = fn;
}

export function registerAttachmentFlusher(fn: VoidFn): void {
  attachmentFlusher = fn;
}

export function hasPendingDisposals(): boolean {
  return deferredScopes.length > 0 || deferredEntries.length > 0;
}

/**
 * Returns the total number of queued deferred scope retirements and native resource
 * disposal entries currently awaiting flush.
 */
export function pendingDisposalCount(): number {
  return deferredScopes.length + deferredEntries.length;
}

/**
 * Returns the number of historical failed deferred resource entries (owned or standalone)
 * currently awaiting explicit retry via `flushDeferredDisposals()` or `scope.dispose()`.
 */
export function pendingFailedDisposalCount(): number {
  let count = 0;
  for (let i = 0; i < failedEntries.length; i++) {
    if (!failedEntries[i]!.done) {
      count++;
    }
  }
  return count;
}

/**
 * Synchronously flushes any coalesced `setVisual` updates queued on retained LIM nodes.
 */
export function flushPendingVisuals(): void {
  if (visualFlusher !== null) {
    visualFlusher();
  }
}

/**
 * Synchronously flushes any update-time dynamic `attach` reconciliations queued on live nodes.
 */
export function flushPendingAttachments(): void {
  if (attachmentFlusher !== null) {
    attachmentFlusher();
  }
}

/**
 * Schedules a single microtask that flushes pending visuals, attachments, and deferred disposals.
 */
export function schedulePostFlush(): void {
  if (postFlushScheduled) return;
  postFlushScheduled = true;
  scheduleMicrotask(() => {
    postFlushScheduled = false;
    flushAll();
  });
}

/**
 * Enqueues a `DeferredResourceEntry` (either owned by a live `Scope` or external standalone)
 * to retire strictly AFTER pending `setVisual` updates unbind the handle from live nodes.
 */
export function enqueueDeferredEntry(entry: DeferredResourceEntry): void {
  deferredEntries.push(entry);
  if (updateDepth === 0) {
    schedulePostFlush();
  }
}

/**
 * Enqueues an external standalone native resource disposer (`owner: null`) to run strictly
 * AFTER pending `setVisual` updates unbind the handle from any live nodes.
 */
export function enqueueDeferredResource(phase: NativeResourcePhase, fn: VoidFn): void {
  enqueueDeferredEntry({ phase, fn, done: false, owner: null });
}

/**
 * Enqueues a structurally torn-down `Scope` subtree for global phased native retirement
 * once the active update wave settles and all dirty visuals have flushed.
 */
export function enqueueDeferredScope(scope: RetirableScope): void {
  if (scope.disposed) return;
  if (!deferredScopes.includes(scope)) {
    deferredScopes.push(scope);
  }
  if (updateDepth === 0) {
    schedulePostFlush();
  }
}

function compactFailedQueues(): void {
  let wEntries = 0;
  for (let i = 0; i < failedEntries.length; i++) {
    const entry = failedEntries[i]!;
    if (!entry.done) {
      failedEntries[wEntries++] = entry;
    }
  }
  failedEntries.length = wEntries;

  let wScopes = 0;
  for (let i = 0; i < failedScopes.length; i++) {
    const s = failedScopes[i]!;
    if (!s.disposed) {
      failedScopes[wScopes++] = s;
    }
  }
  failedScopes.length = wScopes;
}

function flushDeferredDisposalsInternal(includeHistoricalFailures: boolean): void {
  const hasNew = deferredScopes.length > 0 || deferredEntries.length > 0;
  const hasFailed =
    includeHistoricalFailures && (failedScopes.length > 0 || failedEntries.length > 0);
  if (!hasNew && !hasFailed) {
    return;
  }
  if (isCommitting) {
    throw new Error(
      '[@lim/signals-runtime] Reentrant resource disposal inside an active disposal phase is forbidden.',
    );
  }
  isCommitting = true;
  try {
    const scopes = deferredScopes.splice(0, deferredScopes.length);
    const entriesBatch = deferredEntries.splice(0, deferredEntries.length);

    if (includeHistoricalFailures) {
      const prevScopes = failedScopes.splice(0, failedScopes.length);
      for (let i = 0; i < prevScopes.length; i++) {
        const s = prevScopes[i]!;
        if (!s.disposed && !scopes.includes(s)) {
          scopes.push(s);
        }
      }
      const prevEntries = failedEntries.splice(0, failedEntries.length);
      for (let i = 0; i < prevEntries.length; i++) {
        const e = prevEntries[i]!;
        if (!e.done) {
          entriesBatch.push(e);
        }
      }
    }

    let firstError: unknown = undefined;
    let hasError = false;
    const attempted = new Set<DeferredResourceEntry>();
    const ownersToFinalize = new Set<RetirableScope>();

    for (let i = 0; i < scopes.length; i++) {
      ownersToFinalize.add(scopes[i]!);
    }
    for (let i = 0; i < entriesBatch.length; i++) {
      const owner = entriesBatch[i]!.owner;
      if (owner !== null) {
        ownersToFinalize.add(owner);
      }
    }

    for (const phase of NATIVE_PHASE_ORDER) {
      const phaseEntries: DeferredResourceEntry[] = [];

      // Replaced/standalone entries first (LIFO within phase).
      for (let i = entriesBatch.length - 1; i >= 0; i--) {
        const entry = entriesBatch[i]!;
        if (!entry.done && entry.phase === phase) {
          phaseEntries.push(entry);
        }
      }

      // Scope resources in child-first order (each scope appends its own entries LIFO).
      for (let i = 0; i < scopes.length; i++) {
        scopes[i]!._collectDeferredResources(phase, phaseEntries);
      }

      for (let i = 0; i < phaseEntries.length; i++) {
        const entry = phaseEntries[i]!;
        if (entry.done || attempted.has(entry)) continue;
        attempted.add(entry);
        try {
          entry.fn();
          entry.done = true;
        } catch (err) {
          if (!hasError) {
            firstError = err;
            hasError = true;
          }
        }
      }
    }

    // Retain any failed entries from `entriesBatch` for explicit retry.
    for (let i = 0; i < entriesBatch.length; i++) {
      const entry = entriesBatch[i]!;
      if (!entry.done && !failedEntries.includes(entry)) {
        failedEntries.push(entry);
      }
    }

    for (const owner of ownersToFinalize) {
      owner._finalizeAfterDeferredFlush();
    }

    for (let i = 0; i < scopes.length; i++) {
      const s = scopes[i]!;
      if (!s.disposed && !failedScopes.includes(s)) {
        failedScopes.push(s);
      }
    }

    compactFailedQueues();

    if (hasError) {
      throw firstError;
    }
  } finally {
    isCommitting = false;
  }
}

/**
 * Explicit commit & failure-recovery flush: executes the full unified commit barrier
 * (`flushPendingVisuals` -> `flushPendingAttachments` -> phased disposal) AND explicitly
 * retries any historical failed deferred disposals and scopes.
 */
export function flushDeferredDisposals(): void {
  flushPendingVisuals();
  flushPendingAttachments();
  flushDeferredDisposalsInternal(true);
}

/**
 * Standard wave commit: flushes coalesced visual updates FIRST (blocking disposal on failure),
 * then update-time dynamic attachments, then newly queued deferred native disposals in strict
 * dependency order (`reactive` -> `picture` -> `effect` -> `slot`).
 */
export function flushAll(): void {
  flushPendingVisuals();
  flushPendingAttachments();
  flushDeferredDisposalsInternal(false);
}
