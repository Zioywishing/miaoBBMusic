/**
 * Zero-VDOM Retained Native LIM UI Construction Layer (`ui.ts`).
 *
 * Directly constructs and retains native `lim-ui-core` `NodeHandle` trees via fine-grained
 * `alien-signals` effects — ZERO VDOM, ZERO diffing, ZERO HTML/DOM/CSSOM!
 *
 * Key v2 invariants:
 * - Scope-less blueprints (`LimNode`, `LimPortal`, `Fragment`, `Show`, `For`, `Switch`, `Match`)
 *   receive `mountScope` explicitly down `[LIM_MOUNT]`; zero global `activeScope`!
 * - Control-flow callbacks receive `s: Scope` first (`(s, value)`, `(s, item, index)`, `(s)`),
 *   and `Show` / `Match` uniformly pass `Accessor<NarrowedTruthy<T>>` (updated in-place when
 *   value changes under the same key — zero stale snapshot bug!).
 * - Strict `Prop<T> = Accessor<T> | Static<T>` on `LimNodeProps`; static fields are unpacked
 *   at mount before installing reactive effects so pure static nodes create 0 effects and
 *   mixed dynamic closures never retain `props` or `Static<T>` boxes.
 */

import { engine, taffy } from '@lim/ui-core';
import type { NodeHandle, Portal, TaffyStyle, VisualSpec } from '@lim/ui-core';
import { getBatchDepth } from 'alien-signals';
import {
  flushAll,
  flushPendingVisuals,
  isInUpdate,
  registerAttachmentFlusher,
  registerVisualFlusher,
  schedulePostFlush,
} from './scheduler';
import { asInternalScope, createChildScope, createScope } from './scope';
import type { Scope, ScopeImpl } from './scope';
import { effect, isStaticProp, signal, untrack, unwrapStatic } from './signals';
import type { Accessor, Prop, Signal } from './signals';

// ---------------------------------------------------------------------------
// 1. Composable `attach` Protocol (Explicitly Distinct from Reactive Accessors!)
// ---------------------------------------------------------------------------

export type NodeCleanup = () => void;
export type NodeAttachment = (handle: NodeHandle) => void | NodeCleanup;
export type StaticAttachInput =
  | NodeAttachment
  | readonly (NodeAttachment | null | undefined | false)[]
  | null
  | undefined
  | false;

const REACTIVE_ATTACH = Symbol('lim.reactiveAttach');

export interface ReactiveAttachInput {
  readonly [REACTIVE_ATTACH]: Accessor<StaticAttachInput>;
}

/**
 * Wraps a dynamic attachment list accessor so `LimNode({ attach: reactiveAttach(() => [...]) })`
 * is unambiguously distinguished from a plain single-function `NodeAttachment`!
 */
export function reactiveAttach(getter: Accessor<StaticAttachInput>): ReactiveAttachInput {
  return { [REACTIVE_ATTACH]: getter };
}

export type AttachInput = StaticAttachInput | ReactiveAttachInput;

function isReactiveAttachInput(input: AttachInput): input is ReactiveAttachInput {
  return (
    input !== null &&
    input !== undefined &&
    input !== false &&
    typeof input === 'object' &&
    REACTIVE_ATTACH in input
  );
}

interface ActiveAttachmentRecord {
  readonly fn: NodeAttachment;
  readonly cleanup: NodeCleanup | undefined;
}

function normalizeStaticAttach(input: StaticAttachInput): {
  single: NodeAttachment | null;
  list: NodeAttachment[];
} {
  if (!input) {
    return { single: null, list: [] };
  }
  if (typeof input === 'function') {
    return { single: input, list: [input] };
  }
  const list: NodeAttachment[] = [];
  const seen = new Set<NodeAttachment>();
  for (let i = 0; i < input.length; i++) {
    const item = input[i];
    if (!item) continue;
    if (seen.has(item)) {
      throw new Error('[@lim/signals-runtime] Duplicate attach callback passed to the same node.');
    }
    seen.add(item);
    list.push(item);
  }
  return {
    single: list.length === 1 ? list[0]! : null,
    list,
  };
}

function runAttachmentCleanupList(records: readonly ActiveAttachmentRecord[]): unknown[] {
  const errors: unknown[] = [];
  for (let i = records.length - 1; i >= 0; i--) {
    const cleanup = records[i]!.cleanup;
    if (!cleanup) continue;
    try {
      cleanup();
    } catch (err) {
      errors.push(err);
    }
  }
  return errors;
}

// ---------------------------------------------------------------------------
// 2. Native Host Tree Model (Pure-JS Anchors -> ZERO Engine Anchor Nodes!)
// ---------------------------------------------------------------------------

export enum LimElementTag {
  LimNode = 'LimNode',
  LimPortal = 'LimPortal',
}

enum TreeItemKind {
  Element = 'element',
  Anchor = 'anchor',
}

export interface LimAnchor {
  readonly kind: TreeItemKind.Anchor;
  parent: LimElementNode | null;
}

export interface LimElementNode {
  readonly kind: TreeItemKind.Element;
  readonly tag: LimElementTag;
  readonly viewport: number;
  readonly handle: NodeHandle;
  readonly isRootContainer: boolean;
  parent: LimElementNode | null;
  children: LimTreeItem[];
  removed: boolean;
  unmountNotified: boolean;
  // Single-owner VisualSpec coalescing state
  visualDirty: boolean;
  hasVisualProps: boolean;
  baseVisual: VisualSpec | undefined;
  portalOverride: Portal | null | undefined;
  targetOverride: NodeHandle | null | undefined;
  anchorOverride: NodeHandle | null | undefined;
  zIndexOverride: number | undefined;
  // Composable `attach` state (O(1) single-fn fast path + element-ref diffing)
  singleAttach: NodeAttachment | null;
  desiredAttachments: NodeAttachment[];
  activeAttachments: ActiveAttachmentRecord[];
  attachmentsPendingSync: boolean;
  onUnmountNode: ((handle: NodeHandle) => void) | undefined;
}

export type LimTreeItem = LimElementNode | LimAnchor;

// ---------------------------------------------------------------------------
// 3. Failure-Safe Coalesced `setVisual` & Update-Time `attach` Queues
// ---------------------------------------------------------------------------

const dirtyVisualNodes = new Set<LimElementNode>();
const pendingAttachmentNodes = new Set<LimElementNode>();
let mountDepth = 0;

function composeVisual(el: LimElementNode): VisualSpec {
  const hasPortalProp = el.portalOverride !== undefined;
  const hasTargetProp = el.targetOverride !== undefined;
  const hasAnchorProp = el.anchorOverride !== undefined;
  const hasZIndexProp = el.zIndexOverride !== undefined;

  if (!hasPortalProp && !hasTargetProp && !hasAnchorProp && !hasZIndexProp) {
    return el.baseVisual ?? {};
  }

  const composed: VisualSpec = el.baseVisual !== undefined ? { ...el.baseVisual } : {};

  if (hasZIndexProp && el.zIndexOverride !== undefined) {
    composed.zIndex = el.zIndexOverride;
  }

  if (hasPortalProp && el.portalOverride !== undefined) {
    composed.portal = el.portalOverride;
  } else if (hasTargetProp || hasAnchorProp) {
    const resolvedTarget = hasTargetProp ? el.targetOverride : (composed.portal?.target ?? null);
    if (resolvedTarget !== null && resolvedTarget !== undefined) {
      const resolvedAnchor = hasAnchorProp
        ? (el.anchorOverride ?? null)
        : (composed.portal?.anchor ?? null);
      composed.portal = {
        target: resolvedTarget,
        anchor: resolvedAnchor,
      };
    } else {
      composed.portal = null;
    }
  }

  return composed;
}

function flushSingleNodeVisual(el: LimElementNode): void {
  if (el.removed || !el.visualDirty) return;
  engine().setVisual(el.handle, composeVisual(el));
  el.visualDirty = false;
  dirtyVisualNodes.delete(el);
}

function flushAllPendingVisuals(): void {
  if (dirtyVisualNodes.size === 0) return;
  const snapshot = Array.from(dirtyVisualNodes);
  const eng = engine();

  for (let i = 0; i < snapshot.length; i++) {
    const el = snapshot[i]!;
    if (el.removed || !el.visualDirty) {
      dirtyVisualNodes.delete(el);
      continue;
    }
    // Retain failing node AND all remaining unprocessed nodes on throw!
    eng.setVisual(el.handle, composeVisual(el));
    el.visualDirty = false;
    dirtyVisualNodes.delete(el);
  }
}

function mountInitialAttachments(el: LimElementNode): void {
  const list = el.desiredAttachments;
  if (list.length === 0) return;

  const mounted: ActiveAttachmentRecord[] = [];
  try {
    for (let i = 0; i < list.length; i++) {
      const fn = list[i]!;
      const ret = untrack(() => fn(el.handle));
      mounted.push({ fn, cleanup: typeof ret === 'function' ? ret : undefined });
    }
    el.activeAttachments = mounted;
  } catch (err) {
    runAttachmentCleanupList(mounted);
    throw err;
  }
}

function reconcileAttachmentsOnLiveNode(el: LimElementNode): void {
  if (el.removed) {
    el.attachmentsPendingSync = false;
    pendingAttachmentNodes.delete(el);
    return;
  }

  const nextList = el.desiredAttachments;
  const nextSet = new Set<NodeAttachment>(nextList);
  const prevActive = el.activeAttachments;

  const toRemove: ActiveAttachmentRecord[] = [];
  const surviving: ActiveAttachmentRecord[] = [];
  const survivingSet = new Set<NodeAttachment>();

  for (let i = 0; i < prevActive.length; i++) {
    const rec = prevActive[i]!;
    if (nextSet.has(rec.fn)) {
      surviving.push(rec);
      survivingSet.add(rec.fn);
    } else {
      toRemove.push(rec);
    }
  }

  const cleanupErrors = runAttachmentCleanupList(toRemove);

  const newlyMounted: ActiveAttachmentRecord[] = [];
  let mountError: unknown = undefined;
  let hasMountError = false;

  try {
    for (let i = 0; i < nextList.length; i++) {
      const fn = nextList[i]!;
      if (survivingSet.has(fn)) continue;
      const ret = untrack(() => fn(el.handle));
      newlyMounted.push({ fn, cleanup: typeof ret === 'function' ? ret : undefined });
    }
  } catch (err) {
    mountError = err;
    hasMountError = true;
    runAttachmentCleanupList(newlyMounted);
    newlyMounted.length = 0;
  }

  if (hasMountError) {
    el.activeAttachments = surviving;
    el.attachmentsPendingSync = false;
    pendingAttachmentNodes.delete(el);
    throw mountError;
  }

  const combinedByFn = new Map<NodeAttachment, ActiveAttachmentRecord>();
  for (let i = 0; i < surviving.length; i++) {
    const rec = surviving[i]!;
    combinedByFn.set(rec.fn, rec);
  }
  for (let i = 0; i < newlyMounted.length; i++) {
    const rec = newlyMounted[i]!;
    combinedByFn.set(rec.fn, rec);
  }

  const ordered: ActiveAttachmentRecord[] = [];
  for (let i = 0; i < nextList.length; i++) {
    const rec = combinedByFn.get(nextList[i]!);
    if (rec !== undefined) {
      ordered.push(rec);
    }
  }

  el.activeAttachments = ordered;
  el.attachmentsPendingSync = false;
  pendingAttachmentNodes.delete(el);

  if (cleanupErrors.length > 0) {
    throw cleanupErrors[0];
  }
}

function flushAllPendingAttachments(): void {
  if (pendingAttachmentNodes.size === 0) return;
  const snapshot = Array.from(pendingAttachmentNodes);
  let firstError: unknown = undefined;
  let hasError = false;

  for (let i = 0; i < snapshot.length; i++) {
    const el = snapshot[i]!;
    if (el.removed || !el.attachmentsPendingSync) {
      pendingAttachmentNodes.delete(el);
      continue;
    }
    try {
      reconcileAttachmentsOnLiveNode(el);
    } catch (err) {
      if (!hasError) {
        firstError = err;
        hasError = true;
      }
    }
  }

  if (hasError) {
    throw firstError;
  }
}

registerVisualFlusher(flushAllPendingVisuals);
registerAttachmentFlusher(flushAllPendingAttachments);

function markVisualDirty(el: LimElementNode): void {
  if (el.removed) return;
  el.visualDirty = true;
  dirtyVisualNodes.add(el);
  if (mountDepth === 0 && !isInUpdate() && getBatchDepth() === 0) {
    schedulePostFlush();
  }
}

function markAttachmentsDirty(el: LimElementNode): void {
  if (el.removed) return;
  el.attachmentsPendingSync = true;
  pendingAttachmentNodes.add(el);
  if (mountDepth === 0 && !isInUpdate() && getBatchDepth() === 0) {
    schedulePostFlush();
  }
}

// ---------------------------------------------------------------------------
// 4. Low-Level Retained Tree & Anchor Helpers
// ---------------------------------------------------------------------------

function createAnchor(): LimAnchor {
  return { kind: TreeItemKind.Anchor, parent: null };
}

function findNextRealHandle(parent: LimElementNode, startIndex: number): NodeHandle | null {
  const list = parent.children;
  for (let i = startIndex; i < list.length; i++) {
    const item = list[i];
    if (item !== undefined && item.kind === TreeItemKind.Element && !item.removed) {
      return item.handle;
    }
  }
  return null;
}

function insertAnchorBefore(
  parent: LimElementNode,
  anchor: LimAnchor,
  before: LimAnchor | null,
): void {
  if (anchor.parent !== null) {
    const oldList = anchor.parent.children;
    const oldIdx = oldList.indexOf(anchor);
    if (oldIdx !== -1) oldList.splice(oldIdx, 1);
  }
  const idx = before !== null ? parent.children.indexOf(before) : parent.children.length;
  if (idx === -1) {
    throw new Error('[@lim/signals-runtime] Anchor is not a child of target parent node.');
  }
  parent.children.splice(idx, 0, anchor);
  anchor.parent = parent;
}

function removeAnchor(anchor: LimAnchor): void {
  if (anchor.parent === null) return;
  const list = anchor.parent.children;
  const idx = list.indexOf(anchor);
  if (idx !== -1) {
    list.splice(idx, 1);
  }
  anchor.parent = null;
}

function insertElementBefore(
  parent: LimElementNode,
  el: LimElementNode,
  before: LimAnchor | null,
): void {
  if (el.parent !== null) {
    const oldList = el.parent.children;
    const oldIdx = oldList.indexOf(el);
    if (oldIdx !== -1) oldList.splice(oldIdx, 1);
  }

  const idx = before !== null ? parent.children.indexOf(before) : parent.children.length;
  if (idx === -1) {
    throw new Error('[@lim/signals-runtime] insertBefore anchor is not a child of target parent.');
  }

  parent.children.splice(idx, 0, el);
  el.parent = parent;

  if (el.visualDirty) {
    flushSingleNodeVisual(el);
  }

  const nextReal = findNextRealHandle(parent, idx + 1);
  engine().insertBefore(parent.handle, el.handle, nextReal);
}

function notifySubtreeUnmount(el: LimElementNode): void {
  const errors: unknown[] = [];

  for (let i = el.children.length - 1; i >= 0; i--) {
    const child = el.children[i];
    if (child !== undefined && child.kind === TreeItemKind.Element) {
      try {
        notifySubtreeUnmount(child);
      } catch (err) {
        errors.push(err);
      }
    }
  }
  if (el.unmountNotified) {
    if (errors.length > 0) throw errors[0];
    return;
  }
  el.unmountNotified = true;
  el.attachmentsPendingSync = false;
  pendingAttachmentNodes.delete(el);

  if (el.activeAttachments.length > 0) {
    const active = el.activeAttachments.splice(0, el.activeAttachments.length);
    errors.push(...runAttachmentCleanupList(active));
  }
  el.desiredAttachments.length = 0;
  el.singleAttach = null;

  if (el.onUnmountNode !== undefined) {
    const cb = el.onUnmountNode;
    el.onUnmountNode = undefined;
    try {
      cb(el.handle);
    } catch (err) {
      errors.push(err);
    }
  }

  if (errors.length > 0) {
    throw errors[0];
  }
}

function markSubtreeRemoved(el: LimElementNode): void {
  for (let i = el.children.length - 1; i >= 0; i--) {
    const child = el.children[i];
    if (child === undefined) continue;
    child.parent = null;
    if (child.kind === TreeItemKind.Element) {
      markSubtreeRemoved(child);
    }
  }
  el.children.length = 0;
  el.removed = true;
  el.visualDirty = false;
  el.attachmentsPendingSync = false;
  dirtyVisualNodes.delete(el);
  pendingAttachmentNodes.delete(el);
}

function removeElementFromTree(el: LimElementNode): void {
  if (el.parent !== null) {
    const siblings = el.parent.children;
    const idx = siblings.indexOf(el);
    if (idx !== -1) siblings.splice(idx, 1);
    el.parent = null;
  }
  if (el.removed) return;
  if (el.isRootContainer) {
    throw new Error('[@lim/signals-runtime] Cannot remove viewport root container.');
  }
  markSubtreeRemoved(el);
  engine().removeNode(el.handle);
}

// ---------------------------------------------------------------------------
// 5. Mountable Protocol (`LimChild`, `LimMountable`)
// ---------------------------------------------------------------------------

interface MountContext {
  readonly viewport: number;
}

const LIM_MOUNT = Symbol('lim.mount');

export interface LimMountable {
  readonly [LIM_MOUNT]: (
    ctx: MountContext,
    parent: LimElementNode,
    anchor: LimAnchor | null,
    mountScope: ScopeImpl,
  ) => void;
}

export type LimChild = LimMountable | readonly LimChild[] | null | undefined | false;

function isLimMountable(value: LimChild): value is LimMountable {
  return value !== null && value !== undefined && value !== false && LIM_MOUNT in value;
}

function mountChild(
  ctx: MountContext,
  parent: LimElementNode,
  anchor: LimAnchor | null,
  child: LimChild,
  mountScope: ScopeImpl,
): void {
  if (child === null || child === undefined || child === false) {
    return;
  }
  if (Array.isArray(child)) {
    const list = child as readonly LimChild[];
    for (let i = 0; i < list.length; i++) {
      mountChild(ctx, parent, anchor, list[i], mountScope);
    }
    return;
  }
  if (isLimMountable(child)) {
    child[LIM_MOUNT](ctx, parent, anchor, mountScope);
  }
}

/** Groups multiple `LimChild` items without allocating any native `lim-ui-core` node. */
export function Fragment(...children: readonly LimChild[]): LimMountable {
  return {
    [LIM_MOUNT](ctx, parent, anchor, mountScope) {
      for (let i = 0; i < children.length; i++) {
        mountChild(ctx, parent, anchor, children[i], mountScope);
      }
    },
  };
}

// ---------------------------------------------------------------------------
// 6. Native `LimNode` & `LimPortal` Blueprints (Strict `Prop<T>` + Zero-Effect Static Path)
// ---------------------------------------------------------------------------

export interface LimNodeProps {
  readonly style?: Prop<TaffyStyle | undefined> | undefined;
  readonly visual?: Prop<VisualSpec | undefined> | undefined;
  readonly zIndex?: Prop<number | undefined> | undefined;
  readonly portal?: Prop<Portal | null | undefined> | undefined;
  readonly target?: Prop<NodeHandle | null | undefined> | undefined;
  readonly anchor?: Prop<NodeHandle | null | undefined> | undefined;
  /**
   * Composable node attachment(s) running after initial visual + tree insertion and cleaning up
   * in strict LIFO order before `removeNode`. Pass a single `NodeAttachment` (O(1) fast path),
   * an array of attachments, or `reactiveAttach(() => [...])` for dynamic attachment lists.
   */
  readonly attach?: AttachInput;
  readonly onMountNode?: ((handle: NodeHandle) => void) | undefined;
  readonly onUnmountNode?: ((handle: NodeHandle) => void) | undefined;
}

export interface LimPortalProps extends LimNodeProps {
  readonly target?: Prop<NodeHandle | null | undefined> | undefined;
  readonly anchor?: Prop<NodeHandle | null | undefined> | undefined;
}

function assertValidStyle(style: TaffyStyle | null | undefined): TaffyStyle {
  if (typeof style === 'string') {
    throw new Error(
      '[@lim/signals-runtime] CSS string styles are forbidden in LIM. Pass a native TaffyStyle object.',
    );
  }
  if (style === null || style === undefined) {
    return taffy().Style.default();
  }
  return style;
}

function createElementMountable(
  tag: LimElementTag,
  props: LimNodeProps | undefined,
  children: readonly LimChild[],
): LimMountable {
  return {
    [LIM_MOUNT](ctx, parent, anchor, mountScope) {
      const handle = engine().createNode(ctx.viewport);

      const el: LimElementNode = {
        kind: TreeItemKind.Element,
        tag,
        viewport: ctx.viewport,
        handle,
        isRootContainer: false,
        parent: null,
        children: [],
        removed: false,
        unmountNotified: false,
        visualDirty: false,
        hasVisualProps: false,
        baseVisual: undefined,
        portalOverride: undefined,
        targetOverride: undefined,
        anchorOverride: undefined,
        zIndexOverride: undefined,
        singleAttach: null,
        desiredAttachments: [],
        activeAttachments: [],
        attachmentsPendingSync: false,
        onUnmountNode: props?.onUnmountNode,
      };

      mountScope.trackHostNode({
        notifyUnmount: () => notifySubtreeUnmount(el),
        removeHost: () => removeElementFromTree(el),
      });

      // 1. Style binding (static -> single setStyle, 0 effects; reactive -> lightweight effect)
      const styleProp = props?.style;
      if (styleProp !== undefined) {
        if (isStaticProp(styleProp)) {
          engine().setStyle(handle, assertValidStyle(unwrapStatic(styleProp)));
        } else {
          const styleGetter = styleProp;
          let initialized = false;
          let prevStyle: TaffyStyle | undefined = undefined;
          effect(mountScope, () => {
            if (el.removed) return;
            const nextRaw = styleGetter();
            const next = assertValidStyle(nextRaw);
            if (initialized && Object.is(next, prevStyle)) {
              return;
            }
            initialized = true;
            prevStyle = next;
            engine().setStyle(handle, next);
          });
        }
      }

      // 2. Single-owner VisualSpec binding: unpack static fields up front so pure-static nodes
      //    create 0 effects and mixed dynamic effects never retain `props` or `Static<T>` boxes!
      if (props !== undefined) {
        const pVisual = props.visual;
        const pZIndex = props.zIndex;
        const pPortal = props.portal;
        const pTarget = props.target;
        const pAnchor = props.anchor;

        const hasVisualKey =
          pVisual !== undefined ||
          pZIndex !== undefined ||
          pPortal !== undefined ||
          pTarget !== undefined ||
          pAnchor !== undefined;

        if (hasVisualKey) {
          el.hasVisualProps = true;

          const visualGetter =
            pVisual !== undefined && !isStaticProp(pVisual) ? pVisual : undefined;
          const staticVisual =
            pVisual !== undefined && isStaticProp(pVisual) ? unwrapStatic(pVisual) : undefined;

          const zIndexGetter =
            pZIndex !== undefined && !isStaticProp(pZIndex) ? pZIndex : undefined;
          const staticZIndex =
            pZIndex !== undefined && isStaticProp(pZIndex) ? unwrapStatic(pZIndex) : undefined;

          const portalGetter =
            pPortal !== undefined && !isStaticProp(pPortal) ? pPortal : undefined;
          const staticPortal =
            pPortal !== undefined && isStaticProp(pPortal) ? unwrapStatic(pPortal) : undefined;

          const targetGetter =
            pTarget !== undefined && !isStaticProp(pTarget) ? pTarget : undefined;
          const staticTarget =
            pTarget !== undefined && isStaticProp(pTarget) ? unwrapStatic(pTarget) : undefined;

          const anchorGetter =
            pAnchor !== undefined && !isStaticProp(pAnchor) ? pAnchor : undefined;
          const staticAnchor =
            pAnchor !== undefined && isStaticProp(pAnchor) ? unwrapStatic(pAnchor) : undefined;

          const anyReactive =
            visualGetter !== undefined ||
            zIndexGetter !== undefined ||
            portalGetter !== undefined ||
            targetGetter !== undefined ||
            anchorGetter !== undefined;

          if (!anyReactive) {
            el.baseVisual = staticVisual;
            el.zIndexOverride = staticZIndex;
            el.portalOverride = staticPortal;
            el.targetOverride = staticTarget;
            el.anchorOverride = staticAnchor;
            el.visualDirty = true;
          } else {
            let initialized = false;
            effect(mountScope, () => {
              if (el.removed) return;
              const nextVisual = visualGetter !== undefined ? visualGetter() : staticVisual;
              const nextZIndex = zIndexGetter !== undefined ? zIndexGetter() : staticZIndex;
              const nextPortal = portalGetter !== undefined ? portalGetter() : staticPortal;
              const nextTarget = targetGetter !== undefined ? targetGetter() : staticTarget;
              const nextAnchor = anchorGetter !== undefined ? anchorGetter() : staticAnchor;

              if (
                initialized &&
                Object.is(nextVisual, el.baseVisual) &&
                Object.is(nextZIndex, el.zIndexOverride) &&
                Object.is(nextPortal, el.portalOverride) &&
                Object.is(nextTarget, el.targetOverride) &&
                Object.is(nextAnchor, el.anchorOverride)
              ) {
                return;
              }
              initialized = true;
              el.baseVisual = nextVisual;
              el.zIndexOverride = nextZIndex;
              el.portalOverride = nextPortal;
              el.targetOverride = nextTarget;
              el.anchorOverride = nextAnchor;
              markVisualDirty(el);
            });
          }
        }
      }

      // 3. Insert into parent (flushes initial visual once before insertBefore), then run
      //    `onMountNode` + composable `attach`, then mount children.
      insertElementBefore(parent, el, anchor);

      if (props?.onMountNode !== undefined) {
        const onMount = props.onMountNode;
        untrack(() => onMount(handle));
      }

      const attachProp = props?.attach;
      if (attachProp !== undefined && attachProp !== null && attachProp !== false) {
        if (isReactiveAttachInput(attachProp)) {
          const getter = attachProp[REACTIVE_ATTACH];
          let initialDone = false;
          effect(mountScope, () => {
            if (el.removed) return;
            const nextInput = getter();
            if (initialDone && typeof nextInput === 'function' && el.singleAttach === nextInput) {
              return;
            }
            const { single, list } = normalizeStaticAttach(nextInput);
            if (!initialDone) {
              initialDone = true;
              el.singleAttach = single;
              el.desiredAttachments = list;
              mountInitialAttachments(el);
              return;
            }
            if (list.length === el.desiredAttachments.length) {
              let same = true;
              for (let i = 0; i < list.length; i++) {
                if (list[i] !== el.desiredAttachments[i]) {
                  same = false;
                  break;
                }
              }
              if (same) {
                el.singleAttach = single;
                return;
              }
            }
            el.singleAttach = single;
            el.desiredAttachments = list;
            markAttachmentsDirty(el);
          });
        } else if (typeof attachProp === 'function') {
          el.singleAttach = attachProp;
          el.desiredAttachments = [attachProp];
          mountInitialAttachments(el);
        } else {
          const { single, list } = normalizeStaticAttach(attachProp);
          el.singleAttach = single;
          el.desiredAttachments = list;
          mountInitialAttachments(el);
        }
      }

      for (let i = 0; i < children.length; i++) {
        mountChild(ctx, el, null, children[i], mountScope);
      }
    },
  };
}

/** Native LIM layout/visual node (`lim-ui-core` Node). */
export function LimNode(props?: LimNodeProps, ...children: readonly LimChild[]): LimMountable {
  return createElementMountable(LimElementTag.LimNode, props, children);
}

/** Native LIM portal node projecting its subtree into `target` at `zIndex`. */
export function LimPortal(props?: LimPortalProps, ...children: readonly LimChild[]): LimMountable {
  return createElementMountable(LimElementTag.LimPortal, props, children);
}

// ---------------------------------------------------------------------------
// 7. Zero-VDOM Control Flow (`Show`, Keyed `For`, `Switch` / `Match`)
// ---------------------------------------------------------------------------

/** Narrowed truthy value type excluding `false`, `null`, and `undefined` (preserving `0` and `""`). */
export type NarrowedTruthy<T> = Exclude<NonNullable<T>, false>;

enum ShowBranchState {
  None = 'none',
  Then = 'then',
  Fallback = 'fallback',
}

export interface ShowProps<T> {
  readonly when: Accessor<T | false | null | undefined>;
  /** When `true`, remounts the branch whenever the truthy value changes by `Object.is`. */
  readonly keyed?: boolean | undefined;
  /** Optional key extractor; remounts the branch only when the extracted key changes. */
  readonly key?: ((value: NarrowedTruthy<T>) => unknown) | undefined;
  readonly fallback?: ((scope: Scope) => LimChild) | undefined;
  readonly children: (scope: Scope, value: Accessor<NarrowedTruthy<T>>) => LimChild;
}

/**
 * Fine-grained conditional mounting primitive.
 * Owns a dedicated child `Scope` for the active branch and passes `(scope, valueAccessor)` to
 * `children`, updating `valueAccessor` in-place whenever `when()` changes under the same key.
 */
export function Show<T>(props: ShowProps<T>): LimMountable {
  return {
    [LIM_MOUNT](ctx, parent, anchor, mountScope) {
      const endAnchor = createAnchor();
      insertAnchorBefore(parent, endAnchor, anchor);

      mountScope.trackHostNode({
        notifyUnmount: () => {},
        removeHost: () => removeAnchor(endAnchor),
      });

      let activeBranchScope: ScopeImpl | null = null;
      let activeState: ShowBranchState = ShowBranchState.None;
      let activeKey: unknown = undefined;
      let activeValueSig: Signal<NarrowedTruthy<T>> | null = null;

      const teardownBranch = (): void => {
        if (activeBranchScope !== null) {
          const prev = activeBranchScope;
          activeBranchScope = null;
          prev.dispose();
        }
        activeState = ShowBranchState.None;
        activeKey = undefined;
        activeValueSig = null;
      };

      effect(mountScope, () => {
        const val = props.when();
        const isTruthy = val !== false && val !== null && val !== undefined;

        if (!isTruthy) {
          if (props.fallback !== undefined) {
            if (activeState === ShowBranchState.Fallback) return;
            teardownBranch();
            activeState = ShowBranchState.Fallback;
            const branchScope = createChildScope(mountScope);
            activeBranchScope = branchScope;
            mountDepth++;
            try {
              untrack(() => {
                mountChild(ctx, parent, endAnchor, props.fallback!(branchScope), branchScope);
              });
            } finally {
              mountDepth--;
            }
            if (mountDepth === 0 && !isInUpdate() && getBatchDepth() === 0) {
              flushAll();
            }
          } else if (activeState !== ShowBranchState.None) {
            teardownBranch();
          }
          return;
        }

        const narrowed = val as NarrowedTruthy<T>;
        const nextKey =
          props.key !== undefined ? props.key(narrowed) : props.keyed === true ? narrowed : true;

        if (activeState === ShowBranchState.Then && Object.is(activeKey, nextKey)) {
          if (activeValueSig !== null && !Object.is(untrack(activeValueSig), narrowed)) {
            activeValueSig(narrowed);
          }
          return;
        }

        teardownBranch();
        activeState = ShowBranchState.Then;
        activeKey = nextKey;
        const branchScope = createChildScope(mountScope);
        activeBranchScope = branchScope;
        const valSig = signal<NarrowedTruthy<T>>(narrowed);
        activeValueSig = valSig;
        mountDepth++;
        try {
          untrack(() => {
            mountChild(ctx, parent, endAnchor, props.children(branchScope, valSig), branchScope);
          });
        } finally {
          mountDepth--;
        }
        if (mountDepth === 0 && !isInUpdate() && getBatchDepth() === 0) {
          flushAll();
        }
      });
    },
  };
}

export interface ForProps<T, K = unknown> {
  readonly each: Accessor<readonly T[]>;
  readonly key: (item: T) => K;
  readonly fallback?: ((scope: Scope) => LimChild) | undefined;
  readonly children: (scope: Scope, item: Accessor<T>, index: Accessor<number>) => LimChild;
}

interface KeyedEntry<T, K> {
  readonly key: K;
  readonly scope: ScopeImpl;
  readonly startAnchor: LimAnchor;
  readonly endAnchor: LimAnchor;
  readonly itemSignal: Signal<T>;
  readonly indexSignal: Signal<number>;
}

function moveEntryBefore<T, K>(
  parent: LimElementNode,
  entry: KeyedEntry<T, K>,
  beforeAnchor: LimAnchor,
): void {
  const list = parent.children;
  const startIdx = list.indexOf(entry.startAnchor);
  const endIdx = list.indexOf(entry.endAnchor);
  if (startIdx === -1 || endIdx === -1 || endIdx < startIdx) {
    throw new Error('[@lim/signals-runtime] Corrupted keyed For anchor range.');
  }

  const beforeIdx = list.indexOf(beforeAnchor);
  if (beforeIdx === endIdx + 1) {
    return;
  }

  const slice = list.splice(startIdx, endIdx - startIdx + 1);
  const insertAt = list.indexOf(beforeAnchor);
  if (insertAt === -1) {
    throw new Error('[@lim/signals-runtime] Keyed For target anchor missing from parent.');
  }

  list.splice(insertAt, 0, ...slice);
  const nextRealHandle = findNextRealHandle(parent, insertAt + slice.length);
  const eng = engine();

  for (let i = 0; i < slice.length; i++) {
    const item = slice[i];
    if (item !== undefined && item.kind === TreeItemKind.Element && !item.removed) {
      eng.insertBefore(parent.handle, item.handle, nextRealHandle);
    }
  }
}

/**
 * Fine-grained keyed list reconciler.
 */
export function For<T, K = unknown>(props: ForProps<T, K>): LimMountable {
  return {
    [LIM_MOUNT](ctx, parent, anchor, mountScope) {
      const listEndAnchor = createAnchor();
      insertAnchorBefore(parent, listEndAnchor, anchor);

      mountScope.trackHostNode({
        notifyUnmount: () => {},
        removeHost: () => removeAnchor(listEndAnchor),
      });

      const entries = new Map<K, KeyedEntry<T, K>>();
      let fallbackScope: ScopeImpl | null = null;

      const teardownFallback = (): void => {
        if (fallbackScope !== null) {
          const prev = fallbackScope;
          fallbackScope = null;
          prev.dispose();
        }
      };

      effect(mountScope, () => {
        const nextItems = props.each();
        const nextKeys: K[] = [];
        const seenKeys = new Set<K>();

        for (let i = 0; i < nextItems.length; i++) {
          const k = props.key(nextItems[i]!);
          if (seenKeys.has(k)) {
            throw new Error(`[@lim/signals-runtime] Duplicate key "${String(k)}" in For().`);
          }
          seenKeys.add(k);
          nextKeys.push(k);
        }

        // 1. Dispose entries whose keys are no longer present.
        for (const [k, entry] of entries) {
          if (!seenKeys.has(k)) {
            entries.delete(k);
            entry.scope.dispose();
          }
        }

        // 2. Empty state fallback handling.
        if (nextItems.length === 0) {
          if (props.fallback !== undefined && fallbackScope === null) {
            const fbScope = createChildScope(mountScope);
            fallbackScope = fbScope;
            mountDepth++;
            try {
              untrack(() => {
                mountChild(ctx, parent, listEndAnchor, props.fallback!(fbScope), fbScope);
              });
            } finally {
              mountDepth--;
            }
            if (mountDepth === 0 && !isInUpdate() && getBatchDepth() === 0) {
              flushAll();
            }
          }
          return;
        }
        teardownFallback();

        // 3. Create new entries and update existing entries' item/index signals.
        const orderedEntries = new Array<KeyedEntry<T, K>>(nextItems.length);
        mountDepth++;
        try {
          for (let i = 0; i < nextItems.length; i++) {
            const item = nextItems[i]!;
            const k = nextKeys[i]!;
            let entry = entries.get(k);
            if (entry !== undefined) {
              if (
                !Object.is(
                  untrack(() => entry!.itemSignal()),
                  item,
                )
              ) {
                entry.itemSignal(item);
              }
              if (untrack(() => entry!.indexSignal()) !== i) {
                entry.indexSignal(i);
              }
              orderedEntries[i] = entry;
            } else {
              const entryScope = createChildScope(mountScope);
              const startAnchor = createAnchor();
              const endAnchor = createAnchor();
              insertAnchorBefore(parent, startAnchor, listEndAnchor);
              insertAnchorBefore(parent, endAnchor, listEndAnchor);

              entryScope.trackHostNode({
                notifyUnmount: () => {},
                removeHost: () => {
                  removeAnchor(startAnchor);
                  removeAnchor(endAnchor);
                },
              });

              const itemSignal = signal<T>(item);
              const indexSignal = signal<number>(i);

              untrack(() => {
                mountChild(
                  ctx,
                  parent,
                  endAnchor,
                  props.children(entryScope, itemSignal, indexSignal),
                  entryScope,
                );
              });

              entry = {
                key: k,
                scope: entryScope,
                startAnchor,
                endAnchor,
                itemSignal,
                indexSignal,
              };
              entries.set(k, entry);
              orderedEntries[i] = entry;
            }
          }

          // 4. Reconcile order backwards with minimal `insertBefore` calls.
          let beforeAnchor: LimAnchor = listEndAnchor;
          for (let i = orderedEntries.length - 1; i >= 0; i--) {
            const entry = orderedEntries[i]!;
            moveEntryBefore(parent, entry, beforeAnchor);
            beforeAnchor = entry.startAnchor;
          }
        } finally {
          mountDepth--;
        }

        if (mountDepth === 0 && !isInUpdate() && getBatchDepth() === 0) {
          flushAll();
        }
      });
    },
  };
}

interface SwitchBranchSession {
  evaluate():
    | { readonly matched: false }
    | {
        readonly matched: true;
        readonly key: unknown;
        readonly render: (scope: Scope) => LimChild;
        readonly updateCurrent: () => void;
      };
  reset(): void;
}

export interface SwitchBranch {
  readonly createSession: () => SwitchBranchSession;
}

export interface MatchProps<T> {
  readonly when: Accessor<T | false | null | undefined>;
  readonly keyed?: boolean | undefined;
  readonly children: (scope: Scope, value: Accessor<NarrowedTruthy<T>>) => LimChild;
}

/** Declares a strongly typed branch inside `Switch(...)`. */
export function Match<T>(props: MatchProps<T>): SwitchBranch {
  return {
    createSession(): SwitchBranchSession {
      let activeValSig: Signal<NarrowedTruthy<T>> | null = null;
      return {
        evaluate() {
          const val = props.when();
          if (val === false || val === null || val === undefined) {
            return { matched: false };
          }
          const narrowed = val as NarrowedTruthy<T>;
          return {
            matched: true,
            key: props.keyed === true ? narrowed : true,
            render: (scope: Scope) => {
              const sig = signal<NarrowedTruthy<T>>(narrowed);
              activeValSig = sig;
              return props.children(scope, sig);
            },
            updateCurrent: () => {
              if (activeValSig !== null && !Object.is(untrack(activeValSig), narrowed)) {
                activeValSig(narrowed);
              }
            },
          };
        },
        reset(): void {
          activeValSig = null;
        },
      };
    },
  };
}

export interface SwitchProps {
  readonly fallback?: ((scope: Scope) => LimChild) | undefined;
  readonly children: readonly SwitchBranch[];
}

/** Mutually exclusive multi-branch conditional mounting primitive. */
export function Switch(props: SwitchProps): LimMountable {
  return {
    [LIM_MOUNT](ctx, parent, anchor, mountScope) {
      const endAnchor = createAnchor();
      insertAnchorBefore(parent, endAnchor, anchor);

      mountScope.trackHostNode({
        notifyUnmount: () => {},
        removeHost: () => removeAnchor(endAnchor),
      });

      const sessions = props.children.map((branch) => branch.createSession());
      let activeBranchScope: ScopeImpl | null = null;
      let activeBranchIdx = -2;
      let activeKey: unknown = undefined;

      const teardown = (): void => {
        if (activeBranchIdx >= 0 && activeBranchIdx < sessions.length) {
          sessions[activeBranchIdx]!.reset();
        }
        if (activeBranchScope !== null) {
          const prev = activeBranchScope;
          activeBranchScope = null;
          prev.dispose();
        }
        activeBranchIdx = -2;
        activeKey = undefined;
      };

      effect(mountScope, () => {
        let matchedIdx = -1;
        let matchedKey: unknown = undefined;
        let matchedRender: ((scope: Scope) => LimChild) | null = null;
        let matchedUpdate: (() => void) | null = null;

        for (let i = 0; i < sessions.length; i++) {
          const evalRes = sessions[i]!.evaluate();
          if (evalRes.matched) {
            matchedIdx = i;
            matchedKey = evalRes.key;
            matchedRender = evalRes.render;
            matchedUpdate = evalRes.updateCurrent;
            break;
          }
        }

        if (matchedIdx === -1) {
          if (props.fallback !== undefined) {
            if (activeBranchIdx === -1) return;
            teardown();
            activeBranchIdx = -1;
            const branchScope = createChildScope(mountScope);
            activeBranchScope = branchScope;
            mountDepth++;
            try {
              untrack(() => {
                mountChild(ctx, parent, endAnchor, props.fallback!(branchScope), branchScope);
              });
            } finally {
              mountDepth--;
            }
            if (mountDepth === 0 && !isInUpdate() && getBatchDepth() === 0) {
              flushAll();
            }
          } else if (activeBranchIdx !== -2) {
            teardown();
          }
          return;
        }

        if (activeBranchIdx === matchedIdx && Object.is(activeKey, matchedKey)) {
          matchedUpdate!();
          return;
        }

        teardown();
        activeBranchIdx = matchedIdx;
        activeKey = matchedKey;
        const branchScope = createChildScope(mountScope);
        activeBranchScope = branchScope;
        mountDepth++;
        try {
          untrack(() => {
            mountChild(ctx, parent, endAnchor, matchedRender!(branchScope), branchScope);
          });
        } finally {
          mountDepth--;
        }
        if (mountDepth === 0 && !isInUpdate() && getBatchDepth() === 0) {
          flushAll();
        }
      });
    },
  };
}

// ---------------------------------------------------------------------------
// 8. Application Mounting (`mountLimApp`)
// ---------------------------------------------------------------------------

export interface LimMountTarget {
  readonly viewport: number;
  readonly root?: NodeHandle | undefined;
}

export type LimContainerInput = number | LimMountTarget;

export interface MountedLimApp {
  readonly viewport: number;
  readonly root: NodeHandle;
  readonly scope: Scope;
  unmount(): void;
}

/**
 * Mounts a zero-VDOM `@lim/signals-runtime` component tree directly onto a `lim-ui-core` viewport,
 * handing the explicit root `appScope` to `rootFn(appScope)`.
 */
export function mountLimApp(
  rootFn: (scope: Scope) => LimChild,
  target: LimContainerInput,
): MountedLimApp {
  const viewport = typeof target === 'number' ? target : target.viewport;
  const rootHandle =
    typeof target === 'number'
      ? engine().viewportRoot(target)
      : (target.root ?? engine().viewportRoot(target.viewport));

  const rootContainer: LimElementNode = {
    kind: TreeItemKind.Element,
    tag: LimElementTag.LimNode,
    viewport,
    handle: rootHandle,
    isRootContainer: true,
    parent: null,
    children: [],
    removed: false,
    unmountNotified: false,
    visualDirty: false,
    hasVisualProps: false,
    baseVisual: undefined,
    portalOverride: undefined,
    targetOverride: undefined,
    anchorOverride: undefined,
    zIndexOverride: undefined,
    singleAttach: null,
    desiredAttachments: [],
    activeAttachments: [],
    attachmentsPendingSync: false,
    onUnmountNode: undefined,
  };

  const ctx: MountContext = { viewport };
  const appScope = asInternalScope(createScope());

  mountDepth++;
  try {
    const child = rootFn(appScope);
    mountChild(ctx, rootContainer, null, child, appScope);
  } catch (err) {
    mountDepth--;
    appScope.dispose();
    flushAll();
    throw err;
  }
  mountDepth--;
  flushPendingVisuals();

  return {
    viewport,
    root: rootHandle,
    scope: appScope,
    unmount(): void {
      appScope.dispose();
      flushAll();
    },
  };
}
