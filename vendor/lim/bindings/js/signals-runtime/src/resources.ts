/**
 * First-class LIM Native Resource Primitives bound to an explicit `Scope` with deterministic
 * ordered disposal (`removeNode` -> `destroyReactive`/`destroyPicture` ->
 * `destroyRuntimeEffect` -> `destroySlot`).
 *
 * Key v2 invariants:
 * - Explicit `scope: Scope` parameter on every resource creator (zero silent unowned leaks).
 * - Strict `SlotKind` and `RuntimeEffectKind` enums (zero magic strings).
 * - Unified 3-form managed resources (`createShaderPaint`, `createBackdropFilter`,
 *   `createPicture`, `createPictureGroup`):
 *     1. Static native spec -> immediate Ref (0 effects).
 *     2. Single-arg reactive builder -> auto-tracks all reads inside builder.
 *     3. Two-arg keyed builder `(scope, keyFn, (key) => spec)` -> tracks only `keyFn`, passes
 *        resolved key into untracked `build(key)`.
 * - Replaced managed handles stay owned by their original `Scope` from retirement until
 *   destruction succeeds (retryable via `flushDeferredDisposals()` or `scope.dispose()`).
 *
 * Zero reactivity proxy overhead on 120Hz `Slot<T>` hot paths!
 */

import { RuntimeEffectKind, SlotKind, engine, skia } from '@lim/ui-core';
import type {
  AnyPictureHandle,
  BackdropFilterBindingSpec,
  NativePictureCmd,
  PictureHandle,
  ReactiveImageFilterHandle,
  ReactivePaintHandle,
  RectInput,
  RuntimeEffectHandle,
  ShaderPaintBindingSpec,
  SlotHandle,
  SlotTypes,
} from '@lim/ui-core';
import { NativeResourcePhase, enqueueDeferredEntry, enqueueDeferredResource } from './scheduler';
import type { DeferredResourceEntry } from './scheduler';
import { asInternalScope } from './scope';
import type { Disposable, Scope } from './scope';
import { effect, signal, untrack } from './signals';
import type { Accessor } from './signals';

function shallowEqualValue(a: unknown, b: unknown): boolean {
  if (Object.is(a, b)) return true;
  if (Array.isArray(a) && Array.isArray(b)) {
    if (a.length !== b.length) return false;
    for (let i = 0; i < a.length; i++) {
      if (!Object.is(a[i], b[i])) return false;
    }
    return true;
  }
  return false;
}

function cloneKeySnapshot(val: unknown): unknown {
  return Array.isArray(val) ? [...(val as readonly unknown[])] : val;
}

function cloneSlotSnapshot<K extends SlotKind>(kind: K, value: SlotTypes[K]): SlotTypes[K] {
  if (kind === SlotKind.Vec2 || kind === SlotKind.Vec4 || kind === SlotKind.Matrix) {
    return [...(value as readonly number[])] as unknown as SlotTypes[K];
  }
  return value;
}

function slotValuesEqual<K extends SlotKind>(kind: K, a: SlotTypes[K], b: SlotTypes[K]): boolean {
  if (Object.is(a, b)) return true;
  if (kind === SlotKind.Vec2 || kind === SlotKind.Vec4 || kind === SlotKind.Matrix) {
    const arrA = a as readonly number[];
    const arrB = b as readonly number[];
    if (arrA.length !== arrB.length) return false;
    for (let i = 0; i < arrA.length; i++) {
      if (!Object.is(arrA[i], arrB[i])) return false;
    }
    return true;
  }
  return false;
}

// ---------------------------------------------------------------------------
// 1. Native Slot Primitives (`createSlot`, `useSharedSlot`, `createDerivedSlot`)
// ---------------------------------------------------------------------------

export interface LimSlotRef<K extends SlotKind = SlotKind> extends Disposable {
  readonly handle: SlotHandle<K>;
  readonly kind: K;
  readonly disposed: boolean;
  /** True if this wrapper owns and destroys the underlying native slot on `.dispose()`. */
  readonly owned: boolean;
  get(): SlotTypes[K];
  set(value: SlotTypes[K]): boolean;
  dispose(): void;
}

function wrapOwnedSlot<K extends SlotKind>(kind: K, handle: SlotHandle<K>): LimSlotRef<K> {
  let isDisposed = false;

  return {
    get handle(): SlotHandle<K> {
      return handle;
    },
    kind,
    owned: true,
    get disposed(): boolean {
      return isDisposed;
    },
    get(): SlotTypes[K] {
      if (isDisposed) {
        throw new Error(`[@lim/signals-runtime] Cannot read disposed "${kind}" slot.`);
      }
      return engine().getSlot(handle);
    },
    set(value: SlotTypes[K]): boolean {
      if (isDisposed) {
        throw new Error(`[@lim/signals-runtime] Cannot write disposed "${kind}" slot.`);
      }
      return engine().setSlot(handle, value);
    },
    dispose(): void {
      if (isDisposed) return;
      // Destroy FIRST; only mark disposed if `destroySlot` succeeds (if `SlotInUse` throws,
      // the slot is still live in `lim-ui-core`!).
      engine().destroySlot(handle);
      isDisposed = true;
    },
  };
}

/**
 * Allocates a native `lim-ui-core` `Slot<K>` owned by `scope` (Phase 3: strictly disposed AFTER
 * `removeNode`, `destroyReactive`, `destroyPicture`, `destroyRuntimeEffect`).
 */
export function createSlot<K extends SlotKind>(
  scope: Scope,
  kind: K,
  initialValue: SlotTypes[K],
): LimSlotRef<K> {
  const owner = asInternalScope(scope);
  owner.assertOpen('allocate native slot');
  const handle = engine().createSlot(kind, initialValue);
  const slotRef = wrapOwnedSlot(kind, handle);
  try {
    owner.onResourceDispose(NativeResourcePhase.Slot, () => slotRef.dispose());
  } catch (err) {
    slotRef.dispose();
    throw err;
  }
  return slotRef;
}

function isLimSlotRef<K extends SlotKind>(
  value: LimSlotRef<K> | SlotHandle<K>,
): value is LimSlotRef<K> {
  return 'handle' in value && typeof value.get === 'function' && typeof value.set === 'function';
}

/**
 * Creates a non-owning view of an existing `SlotHandle<K>` or `LimSlotRef<K>`.
 * Disposing the borrower NEVER destroys the underlying native slot.
 */
export function useSharedSlot<K extends SlotKind>(
  source: LimSlotRef<K> | SlotHandle<K>,
): LimSlotRef<K> {
  const isRef = isLimSlotRef(source);
  const handle: SlotHandle<K> = isRef ? source.handle : source;
  const kind: K = source.kind;

  return {
    get handle(): SlotHandle<K> {
      return handle;
    },
    kind,
    owned: false,
    get disposed(): boolean {
      return isRef ? source.disposed : false;
    },
    get(): SlotTypes[K] {
      if (isRef && source.disposed) {
        throw new Error(
          `[@lim/signals-runtime] Shared "${kind}" slot has been disposed by its owner.`,
        );
      }
      return engine().getSlot(handle);
    },
    set(value: SlotTypes[K]): boolean {
      if (isRef && source.disposed) {
        throw new Error(
          `[@lim/signals-runtime] Shared "${kind}" slot has been disposed by its owner.`,
        );
      }
      return engine().setSlot(handle, value);
    },
    dispose(): void {
      // Non-owning view: never destroys the underlying native slot.
    },
  };
}

/**
 * Allocates a one-way framework-to-native synchronized `LimSlotRef<K>` owned by `scope` and
 * driven by `source()` via a lightweight `effect` (zero `runScope` allocation on updates!).
 */
export function createDerivedSlot<K extends SlotKind>(
  scope: Scope,
  kind: K,
  source: Accessor<SlotTypes[K]>,
): LimSlotRef<K> {
  const owner = asInternalScope(scope);
  owner.assertOpen('allocate derived slot');

  const initialValue = untrack(source);
  let lastValue: SlotTypes[K] = cloneSlotSnapshot(kind, initialValue);
  const slotRef = createSlot(owner, kind, initialValue);

  effect(owner, () => {
    const next = source();
    if (slotRef.disposed) return;
    if (slotValuesEqual(kind, lastValue, next)) return;
    slotRef.set(next);
    // Update snapshot strictly AFTER native write succeeds!
    lastValue = cloneSlotSnapshot(kind, next);
  });

  return slotRef;
}

// ---------------------------------------------------------------------------
// 2. Internal Failure-Safe Managed Dynamic Resource Engine
// ---------------------------------------------------------------------------

/**
 * Single stable owning scope managed resource engine:
 * - Creates the candidate handle FIRST before publishing or retiring the previous handle
 *   (if creation throws, the previous valid handle remains intact and live!).
 * - Replaced handles remain owned by `scope` from retirement until destruction succeeds.
 * - Uses lightweight `effect(owner, ...)` (zero per-run `runScope` allocation).
 */
function createManagedNativeResource<T, Key = undefined>(
  scope: Scope,
  phase: NativeResourcePhase.Reactive | NativeResourcePhase.Picture,
  create: (key: Key) => T | null,
  destroy: (handle: T) => void,
  keyFn?: Accessor<Key>,
): Accessor<T | null> {
  const owner = asInternalScope(scope);
  owner.assertOpen('allocate managed native resource');

  let activeHandle: T | null = null;
  let stopped = false;
  const handleSig = signal<T | null>(null);

  function retireOwnedHandle(prev: T): void {
    const entry: DeferredResourceEntry = {
      phase,
      fn: () => destroy(prev),
      done: false,
      owner,
    };
    owner._addRetiredEntry(entry);
    enqueueDeferredEntry(entry);
  }

  function publishCandidate(next: T | null): void {
    if (Object.is(next, activeHandle)) {
      return;
    }
    const prev = activeHandle;
    activeHandle = next;
    handleSig(next);
    if (prev !== null) {
      retireOwnedHandle(prev);
    }
  }

  let stopEffect: () => void = () => {};

  const disposeLive = (): void => {
    stopped = true;
    stopEffect();
    const cur = activeHandle;
    if (cur !== null) {
      destroy(cur);
      activeHandle = null;
      handleSig(null);
    }
  };

  try {
    if (keyFn !== undefined) {
      let initialized = false;
      let lastKey: unknown = undefined;
      stopEffect = effect(owner, () => {
        if (stopped || owner.disposed || owner.closing) {
          return;
        }
        const nextKey = keyFn();
        if (initialized && shallowEqualValue(lastKey, nextKey)) {
          return;
        }
        // Build candidate untracked FIRST so a thrown build leaves `lastKey` & `activeHandle` untouched!
        const candidate = untrack(() => create(nextKey));
        initialized = true;
        lastKey = cloneKeySnapshot(nextKey);
        publishCandidate(candidate);
      });
    } else {
      stopEffect = effect(owner, () => {
        if (stopped || owner.disposed || owner.closing) {
          return;
        }
        const candidate = create(undefined as Key);
        publishCandidate(candidate);
      });
    }

    owner.onCleanup(() => {
      stopped = true;
      stopEffect();
    });
    owner.onResourceDispose(phase, disposeLive);
  } catch (err) {
    disposeLive();
    throw err;
  }

  return () => handleSig();
}

// ---------------------------------------------------------------------------
// 3. Skia RuntimeEffect, ReactivePaint, ReactiveImageFilter & Picture Primitives
// ---------------------------------------------------------------------------

export interface LimRuntimeEffectRef extends Disposable {
  readonly handle: RuntimeEffectHandle;
  readonly kind: RuntimeEffectKind;
  readonly disposed: boolean;
  dispose(): void;
}

export function createRuntimeEffect(
  scope: Scope,
  kind: RuntimeEffectKind,
  sksl: string,
): LimRuntimeEffectRef {
  const owner = asInternalScope(scope);
  owner.assertOpen('compile runtime effect');
  const handle =
    kind === RuntimeEffectKind.Shader
      ? skia().compileRuntimeShader(sksl)
      : skia().compileRuntimeBlender(sksl);
  let isDisposed = false;

  const refObj: LimRuntimeEffectRef = {
    get handle(): RuntimeEffectHandle {
      return handle;
    },
    kind,
    get disposed(): boolean {
      return isDisposed;
    },
    dispose(): void {
      if (isDisposed) return;
      skia().destroyRuntimeEffect(handle);
      isDisposed = true;
    },
  };

  try {
    owner.onResourceDispose(NativeResourcePhase.Effect, () => refObj.dispose());
  } catch (err) {
    refObj.dispose();
    throw err;
  }
  return refObj;
}

export function createRuntimeShader(scope: Scope, sksl: string): LimRuntimeEffectRef {
  return createRuntimeEffect(scope, RuntimeEffectKind.Shader, sksl);
}

export function createRuntimeBlender(scope: Scope, sksl: string): LimRuntimeEffectRef {
  return createRuntimeEffect(scope, RuntimeEffectKind.Blender, sksl);
}

export interface LimReactivePaintRef extends Disposable {
  readonly handle: ReactivePaintHandle;
  readonly disposed: boolean;
  dispose(): void;
}

export function createShaderPaint(scope: Scope, spec: ShaderPaintBindingSpec): LimReactivePaintRef;
export function createShaderPaint(
  scope: Scope,
  source: () => ShaderPaintBindingSpec | null | undefined,
): Accessor<ReactivePaintHandle | null>;
export function createShaderPaint<Key>(
  scope: Scope,
  key: Accessor<Key>,
  build: (key: Key) => ShaderPaintBindingSpec | null | undefined,
): Accessor<ReactivePaintHandle | null>;
export function createShaderPaint<Key = undefined>(
  scope: Scope,
  specOrSourceOrKey:
    | ShaderPaintBindingSpec
    | (() => ShaderPaintBindingSpec | null | undefined)
    | Accessor<Key>,
  build?: (key: Key) => ShaderPaintBindingSpec | null | undefined,
): LimReactivePaintRef | Accessor<ReactivePaintHandle | null> {
  if (build !== undefined) {
    return createManagedNativeResource(
      scope,
      NativeResourcePhase.Reactive,
      (k: Key) => {
        const spec = build(k);
        return spec != null ? skia().bindShaderPaint(spec) : null;
      },
      (handle) => skia().destroyReactive(handle),
      specOrSourceOrKey as Accessor<Key>,
    );
  }
  if (typeof specOrSourceOrKey === 'function') {
    const source = specOrSourceOrKey as () => ShaderPaintBindingSpec | null | undefined;
    return createManagedNativeResource(
      scope,
      NativeResourcePhase.Reactive,
      () => {
        const spec = source();
        return spec != null ? skia().bindShaderPaint(spec) : null;
      },
      (handle) => skia().destroyReactive(handle),
    );
  }

  const owner = asInternalScope(scope);
  owner.assertOpen('bind shader paint');
  const handle = skia().bindShaderPaint(specOrSourceOrKey);
  let isDisposed = false;

  const refObj: LimReactivePaintRef = {
    get handle(): ReactivePaintHandle {
      return handle;
    },
    get disposed(): boolean {
      return isDisposed;
    },
    dispose(): void {
      if (isDisposed) return;
      skia().destroyReactive(handle);
      isDisposed = true;
    },
  };

  try {
    owner.onResourceDispose(NativeResourcePhase.Reactive, () => refObj.dispose());
  } catch (err) {
    refObj.dispose();
    throw err;
  }
  return refObj;
}

export interface LimReactiveImageFilterRef extends Disposable {
  readonly handle: ReactiveImageFilterHandle;
  readonly disposed: boolean;
  dispose(): void;
}

export function createBackdropFilter(
  scope: Scope,
  spec: BackdropFilterBindingSpec,
): LimReactiveImageFilterRef;
export function createBackdropFilter(
  scope: Scope,
  source: () => BackdropFilterBindingSpec | null | undefined,
): Accessor<ReactiveImageFilterHandle | null>;
export function createBackdropFilter<Key>(
  scope: Scope,
  key: Accessor<Key>,
  build: (key: Key) => BackdropFilterBindingSpec | null | undefined,
): Accessor<ReactiveImageFilterHandle | null>;
export function createBackdropFilter<Key = undefined>(
  scope: Scope,
  specOrSourceOrKey:
    | BackdropFilterBindingSpec
    | (() => BackdropFilterBindingSpec | null | undefined)
    | Accessor<Key>,
  build?: (key: Key) => BackdropFilterBindingSpec | null | undefined,
): LimReactiveImageFilterRef | Accessor<ReactiveImageFilterHandle | null> {
  if (build !== undefined) {
    return createManagedNativeResource(
      scope,
      NativeResourcePhase.Reactive,
      (k: Key) => {
        const spec = build(k);
        return spec != null ? skia().bindBackdropFilter(spec) : null;
      },
      (handle) => skia().destroyReactive(handle),
      specOrSourceOrKey as Accessor<Key>,
    );
  }
  if (typeof specOrSourceOrKey === 'function') {
    const source = specOrSourceOrKey as () => BackdropFilterBindingSpec | null | undefined;
    return createManagedNativeResource(
      scope,
      NativeResourcePhase.Reactive,
      () => {
        const spec = source();
        return spec != null ? skia().bindBackdropFilter(spec) : null;
      },
      (handle) => skia().destroyReactive(handle),
    );
  }

  const owner = asInternalScope(scope);
  owner.assertOpen('bind backdrop filter');
  const handle = skia().bindBackdropFilter(specOrSourceOrKey);
  let isDisposed = false;

  const refObj: LimReactiveImageFilterRef = {
    get handle(): ReactiveImageFilterHandle {
      return handle;
    },
    get disposed(): boolean {
      return isDisposed;
    },
    dispose(): void {
      if (isDisposed) return;
      skia().destroyReactive(handle);
      isDisposed = true;
    },
  };

  try {
    owner.onResourceDispose(NativeResourcePhase.Reactive, () => refObj.dispose());
  } catch (err) {
    refObj.dispose();
    throw err;
  }
  return refObj;
}

export interface LimPictureRef extends Disposable {
  readonly handle: PictureHandle;
  readonly disposed: boolean;
  dispose(): void;
}

export interface PictureCommandInput {
  readonly commands: readonly NativePictureCmd[];
  readonly cullRect?: RectInput | undefined;
}

export interface StaticPictureOptions {
  readonly bounds?: RectInput | undefined;
  readonly cullRect?: RectInput | undefined;
}

function recordPictureSpec(
  spec: readonly NativePictureCmd[] | PictureCommandInput | null | undefined,
): PictureHandle | null {
  if (spec == null) return null;
  if (Array.isArray(spec)) {
    return skia().recordPicture(spec);
  }
  const obj = spec as PictureCommandInput;
  return obj.cullRect !== undefined
    ? skia().recordPicture(obj.commands, obj.cullRect)
    : skia().recordPicture(obj.commands);
}

export function createPicture(
  scope: Scope,
  commands: readonly NativePictureCmd[],
  options?: StaticPictureOptions,
): LimPictureRef;
export function createPicture(
  scope: Scope,
  source: () => readonly NativePictureCmd[] | PictureCommandInput | null | undefined,
): Accessor<PictureHandle | null>;
export function createPicture<Key>(
  scope: Scope,
  key: Accessor<Key>,
  build: (key: Key) => readonly NativePictureCmd[] | PictureCommandInput | null | undefined,
): Accessor<PictureHandle | null>;
export function createPicture<Key = undefined>(
  scope: Scope,
  cmdsOrSourceOrKey:
    | readonly NativePictureCmd[]
    | (() => readonly NativePictureCmd[] | PictureCommandInput | null | undefined)
    | Accessor<Key>,
  buildOrOptions?:
    | ((key: Key) => readonly NativePictureCmd[] | PictureCommandInput | null | undefined)
    | StaticPictureOptions,
): LimPictureRef | Accessor<PictureHandle | null> {
  if (typeof buildOrOptions === 'function') {
    const build = buildOrOptions;
    return createManagedNativeResource(
      scope,
      NativeResourcePhase.Picture,
      (k: Key) => recordPictureSpec(build(k)),
      (handle) => skia().destroyPicture(handle),
      cmdsOrSourceOrKey as Accessor<Key>,
    );
  }
  if (typeof cmdsOrSourceOrKey === 'function') {
    const source = cmdsOrSourceOrKey as () =>
      | readonly NativePictureCmd[]
      | PictureCommandInput
      | null
      | undefined;
    return createManagedNativeResource(
      scope,
      NativeResourcePhase.Picture,
      () => recordPictureSpec(source()),
      (handle) => skia().destroyPicture(handle),
    );
  }

  const owner = asInternalScope(scope);
  owner.assertOpen('record picture');
  const rect = buildOrOptions?.cullRect ?? buildOrOptions?.bounds;
  const handle =
    rect !== undefined
      ? skia().recordPicture(cmdsOrSourceOrKey, rect)
      : skia().recordPicture(cmdsOrSourceOrKey);
  let isDisposed = false;

  const refObj: LimPictureRef = {
    get handle(): PictureHandle {
      return handle;
    },
    get disposed(): boolean {
      return isDisposed;
    },
    dispose(): void {
      if (isDisposed) return;
      skia().destroyPicture(handle);
      isDisposed = true;
    },
  };

  try {
    owner.onResourceDispose(NativeResourcePhase.Picture, () => refObj.dispose());
  } catch (err) {
    refObj.dispose();
    throw err;
  }
  return refObj;
}

export type PictureGroupEntrySpec =
  | readonly NativePictureCmd[]
  | PictureCommandInput
  | null
  | undefined;

export type PictureGroupSpec<K extends string> = Readonly<
  Partial<Record<K, PictureGroupEntrySpec>>
>;

interface ManagedPictureGroupBox<K extends string> {
  readonly exposed: Readonly<Partial<Record<K, PictureHandle>>>;
  /** Remaining undestroyed handles (separate from read-only `exposed` so retry never double-destroys!). */
  readonly remaining: PictureHandle[];
}

function buildPictureGroupBox<K extends string>(
  mapSpec: PictureGroupSpec<K> | null | undefined,
): ManagedPictureGroupBox<K> | null {
  if (mapSpec == null) return null;
  const api = skia();
  const created: Partial<Record<K, PictureHandle>> = {};
  const allocated: PictureHandle[] = [];
  try {
    for (const key of Object.keys(mapSpec) as K[]) {
      const pic = recordPictureSpec(mapSpec[key]);
      if (pic === null) continue;
      allocated.push(pic);
      created[key] = pic;
    }
    return { exposed: created, remaining: allocated };
  } catch (err) {
    for (let i = allocated.length - 1; i >= 0; i--) {
      try {
        api.destroyPicture(allocated[i]!);
      } catch {
        // Preserve primary creation error.
      }
    }
    throw err;
  }
}

function destroyPictureGroupBox<K extends string>(box: ManagedPictureGroupBox<K>): void {
  const api = skia();
  let firstErr: unknown = undefined;
  let hasErr = false;
  const rem = box.remaining;
  let write = 0;
  for (let i = 0; i < rem.length; i++) {
    const pic = rem[i]!;
    try {
      api.destroyPicture(pic);
    } catch (err) {
      rem[write++] = pic;
      if (!hasErr) {
        firstErr = err;
        hasErr = true;
      }
    }
  }
  rem.length = write;
  if (hasErr) {
    throw firstErr;
  }
}

/**
 * Atomic managed group of named `PictureHandle`s (e.g. icon sets or selection overlays).
 * Rolls back partial allocations immediately if any entry throws while keeping previous group live,
 * and tracks per-member destruction state so retries never double-destroy freed handles.
 */
export function createPictureGroup<K extends string>(
  scope: Scope,
  source: () => PictureGroupSpec<K> | null | undefined,
): Accessor<Readonly<Partial<Record<K, PictureHandle>>> | null>;
export function createPictureGroup<Key, K extends string>(
  scope: Scope,
  key: Accessor<Key>,
  build: (key: Key) => PictureGroupSpec<K> | null | undefined,
): Accessor<Readonly<Partial<Record<K, PictureHandle>>> | null>;
export function createPictureGroup<Key, K extends string>(
  scope: Scope,
  sourceOrKey: (() => PictureGroupSpec<K> | null | undefined) | Accessor<Key>,
  build?: (key: Key) => PictureGroupSpec<K> | null | undefined,
): Accessor<Readonly<Partial<Record<K, PictureHandle>>> | null> {
  const boxAccessor =
    build !== undefined
      ? createManagedNativeResource<ManagedPictureGroupBox<K>, Key>(
          scope,
          NativeResourcePhase.Picture,
          (k: Key) => buildPictureGroupBox(build(k)),
          destroyPictureGroupBox,
          sourceOrKey as Accessor<Key>,
        )
      : createManagedNativeResource<ManagedPictureGroupBox<K>>(
          scope,
          NativeResourcePhase.Picture,
          () =>
            buildPictureGroupBox((sourceOrKey as () => PictureGroupSpec<K> | null | undefined)()),
          destroyPictureGroupBox,
        );

  return () => {
    const box = boxAccessor();
    return box !== null ? box.exposed : null;
  };
}

// ---------------------------------------------------------------------------
// 4. Explicit Post-Visual Deferred Disposal Helpers (for External Handles like `lim-text`)
// ---------------------------------------------------------------------------

/**
 * Defers destruction of a replaced `ReactivePaintHandle` or `ReactiveImageFilterHandle` until
 * strictly AFTER `flushPendingVisuals()` has rebound live nodes to the replacement handle.
 */
export function deferDisposeReactive(
  handle: ReactivePaintHandle | ReactiveImageFilterHandle | null | undefined,
): void {
  if (handle === null || handle === undefined) return;
  enqueueDeferredResource(NativeResourcePhase.Reactive, () => {
    skia().destroyReactive(handle);
  });
}

/**
 * Defers destruction of an externally-produced picture handle (including `lim-text`
 * `ReactivePictureHandle`) until strictly AFTER `flushPendingVisuals()`.
 */
export function deferDisposePicture(handle: AnyPictureHandle | null | undefined): void {
  if (handle === null || handle === undefined) return;
  enqueueDeferredResource(NativeResourcePhase.Picture, () => {
    skia().destroyPicture(handle);
  });
}

/**
 * Defers destruction of multiple externally-produced picture handles until AFTER `flushPendingVisuals()`.
 */
export function deferDisposePictures(
  handles: readonly (AnyPictureHandle | null | undefined)[],
): void {
  for (let i = 0; i < handles.length; i++) {
    const h = handles[i];
    if (h !== null && h !== undefined) {
      deferDisposePicture(h);
    }
  }
}
