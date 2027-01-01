/**
 * `@lim/signals-runtime` — Zero-VDOM, Zero-DOM Explicit-Scope Signals + Native LIM UI Runtime.
 *
 * Built directly over `alien-signals` and `@lim/ui-core` (`globalThis.__lim_core`).
 */

// Signals primitives & strict `Prop<T>` (`Accessor<T> | Static<T>`)
export {
  signal,
  computed,
  effect,
  scopedEffect,
  watch,
  batch,
  untrack,
  fixed,
  readProp,
  readPropOr,
  shallowArrayEqual,
} from './signals';
export type { Signal, Accessor, Static, Prop, WatchOptions } from './signals';

// Explicit hierarchical Scopes
export { createScope } from './scope';
export type { Disposable, Scope, HostNodeTeardown } from './scope';

// Scheduler & flush controls
export {
  NativeResourcePhase,
  flushPendingVisuals,
  flushPendingAttachments,
  flushDeferredDisposals,
  flushAll,
  hasPendingDisposals,
  pendingDisposalCount,
  pendingFailedDisposalCount,
} from './scheduler';

// First-class LIM native resource primitives (explicit `Scope`)
export {
  createSlot,
  useSharedSlot,
  createDerivedSlot,
  createRuntimeEffect,
  createRuntimeShader,
  createRuntimeBlender,
  createShaderPaint,
  createBackdropFilter,
  createPicture,
  createPictureGroup,
  deferDisposeReactive,
  deferDisposePicture,
  deferDisposePictures,
} from './resources';
export type {
  LimSlotRef,
  LimRuntimeEffectRef,
  LimReactivePaintRef,
  LimReactiveImageFilterRef,
  LimPictureRef,
  PictureCommandInput,
  StaticPictureOptions,
  PictureGroupEntrySpec,
  PictureGroupSpec,
} from './resources';

// Zero-VDOM retained LIM UI layer
export {
  LimElementTag,
  LimNode,
  LimPortal,
  Fragment,
  Show,
  For,
  Switch,
  Match,
  reactiveAttach,
  mountLimApp,
} from './ui';
export type {
  NodeCleanup,
  NodeAttachment,
  StaticAttachInput,
  ReactiveAttachInput,
  AttachInput,
  LimAnchor,
  LimElementNode,
  LimTreeItem,
  LimMountable,
  LimChild,
  LimNodeProps,
  LimPortalProps,
  NarrowedTruthy,
  ShowProps,
  ForProps,
  SwitchBranch,
  MatchProps,
  SwitchProps,
  LimMountTarget,
  LimContainerInput,
  MountedLimApp,
} from './ui';
