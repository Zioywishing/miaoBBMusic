/**
 * Visual-Path-Aware Three-Channel Interaction Registry (`@lim/signals-widgets`).
 *
 * Strictly dispatches along `SpatialSnapshot::visual_path` (`[deepest, ..., root]`) supplied by
 * Rust — NEVER walks `eng.parent()` (layout parent), so portals/modals/overlays never bleed
 * clicks or drags into background views.
 *
 * Mirrors static node capabilities, passive pointer observation masks, and native pointer /
 * local-pointer / focus-ring slots directly into `__lim_host_io` so Rust handles target
 * resolution, coordinate projection, and 120Hz uniform streaming without VM crossings.
 */

import { engine } from '@lim/ui-core';
import type { NodeHandle, SlotHandle, SlotKind, Vec2 } from '@lim/ui-core';
import {
  batch,
  createScope,
  flushPendingAttachments,
  flushPendingVisuals,
} from '@lim/signals-runtime';
import { hostIo } from './host';
import type { TextInputDevice } from './host';

export type PointerDevice = 'mouse' | 'touch' | 'stylus';

export type PointerPhase =
  | 'down'
  | 'move'
  | 'up'
  | 'cancel'
  | 'hover'
  | 'add'
  | 'remove'
  | 'panZoomStart'
  | 'panZoomUpdate'
  | 'panZoomEnd';

export type PressEndReason = 'down' | 'up' | 'slop' | 'scroll' | 'cancel' | 'targetLost';

export interface PointerDetail {
  readonly pointerId: number;
  readonly device: PointerDevice;
  readonly phase: PointerPhase;
  readonly viewportPos: Vec2;
  readonly downPos: Vec2 | null;
  readonly localPos: Vec2 | null;
  readonly timestampSecs: number;
  readonly shift: boolean;
  readonly secondary: boolean;
}

export interface PressDetail {
  readonly pointerId: number;
  readonly reason: PressEndReason;
  readonly pointer: PointerDetail | null;
  readonly target: NodeHandle | null;
}

export enum DragPhase {
  Down = 'down',
  Move = 'move',
  Up = 'up',
  Cancel = 'cancel',
}

export type DragAxis = 'any' | 'horizontal' | 'vertical';

export interface DragMeta {
  readonly device?: PointerDevice | undefined;
  readonly shift?: boolean | undefined;
  readonly secondary?: boolean | undefined;
  readonly timestampSecs?: number | undefined;
  readonly pointerId?: number | undefined;
  readonly phase?: PointerPhase | undefined;
  readonly viewportPos?: Vec2 | undefined;
  readonly downPos?: Vec2 | null | undefined;
  readonly localPos?: Vec2 | null | undefined;
}

export type DragHandler = (
  normX: number,
  normY: number,
  phase: DragPhase,
  localX: number,
  localY: number,
  meta?: DragMeta,
) => void;

export interface DragEvent {
  readonly phase: DragPhase;
  readonly pointer: PointerDetail;
  readonly normalizedPos: Vec2 | null;
}

export type DragEventHandler = (ev: DragEvent) => void;

export type PointerObserver = (detail: PointerDetail, dtSecs: number, pressed: boolean) => void;

export interface PointerObserveOptions {
  readonly contact?: boolean | undefined;
  readonly move?: boolean | undefined;
  readonly hover?: boolean | undefined;
}

export enum SelectionGestureType {
  TapDown = 'tapDown',
  TapUp = 'tapUp',
  DragStart = 'dragStart',
  DragUpdate = 'dragUpdate',
  DragEnd = 'dragEnd',
  LongPressStart = 'longPressStart',
  LongPressMove = 'longPressMove',
  LongPressEnd = 'longPressEnd',
  PanStart = 'panStart',
  PanUpdate = 'panUpdate',
  PanEnd = 'panEnd',
  SecondaryClick = 'secondaryClick',
  Cancel = 'cancel',
}

export interface SelectionGestureEvent {
  readonly type: SelectionGestureType;
  readonly device: TextInputDevice;
  readonly localX: number;
  readonly localY: number;
  readonly deltaX: number;
  readonly deltaY: number;
  readonly tapCount: number;
  readonly shift: boolean;
}

export type SelectionGestureHandler = (ev: SelectionGestureEvent) => void;

export interface InteractiveRegistration {
  onClick?: ((handle: NodeHandle, pointer?: PointerDetail | null) => void) | undefined;
  onContextMenu?: ((handle: NodeHandle, pointer: PointerDetail) => void) | undefined;
  onDrag?: DragHandler | undefined;
  onDragEvent?: DragEventHandler | undefined;
  dragAxis?: DragAxis | undefined;
  onPressChange?: ((pressed: boolean, detail?: PressDetail | null) => void) | undefined;
  onPressMove?: ((pointer: PointerDetail) => void) | undefined;
  pressInScroll?: boolean | undefined;
  onHoverChange?: ((hovered: boolean, pointer?: PointerDetail | null) => void) | undefined;
  onLongPress?: ((pointer: PointerDetail) => void) | undefined;
}

export interface StandardInteractionBridge {
  dispatchNodeClick(
    pathOrHandle: NodeHandle | readonly NodeHandle[],
    pointer?: PointerDetail | null,
    target?: NodeHandle | null,
  ): boolean;
  dispatchNodePress(
    pathOrHandle: NodeHandle | readonly NodeHandle[],
    pressed: boolean,
    pointerId?: number,
    detail?: PressDetail | null,
  ): boolean;
  dispatchNodePressMove(handle: NodeHandle, pointer: PointerDetail): boolean;
  dispatchNodeLongPress(handle: NodeHandle, pointer: PointerDetail): boolean;
  dispatchNodeHover(
    pathOrHandle: NodeHandle | readonly NodeHandle[],
    pointer?: PointerDetail | null,
  ): void;
  dispatchNodeDrag(
    handle: NodeHandle,
    localX: number | null,
    localY: number | null,
    phase: DragPhase,
    meta?: DragMeta,
  ): boolean;
  dispatchSelectionGesture(handle: NodeHandle, ev: SelectionGestureEvent): boolean;
  dispatchPointer(detail: PointerDetail, dtSecs: number, pressed: boolean): boolean;
  resolveDragTarget(pathOrHandle: NodeHandle | readonly NodeHandle[]): NodeHandle | null;
}

// Capability bit flags matching Rust `NodeInteractionCapabilities` 1:1.
const CAP_CLICK = 1 << 0;
const CAP_PRESS = 1 << 1;
const CAP_PRESS_MOVE = 1 << 2;
const CAP_PRESS_IN_SCROLL = 1 << 3;
const CAP_HOVER = 1 << 4;
const CAP_DRAG = 1 << 5;
const CAP_LONG_PRESS = 1 << 6;
const CAP_CONTEXT_MENU = 1 << 7;

// Passive observation bit flags matching Rust `PointerObservationMask` 1:1.
const OBS_CONTACT = 1 << 0;
const OBS_MOVE = 1 << 1;
const OBS_HOVER = 1 << 2;

function nodeKeyOf(handle: NodeHandle): string {
  return engine().nodeKey(handle);
}

function isNodeAlive(handle: NodeHandle): boolean {
  try {
    return engine().containsNode(handle);
  } catch {
    return false;
  }
}

const MAX_HIT_TREE_CONVERGE_PASSES = 8;

interface ScopedEntry<T> {
  readonly token: symbol;
  readonly fn: T;
}

interface ObserverEntry {
  readonly token: symbol;
  readonly fn: PointerObserver;
  readonly mask: number;
}

function isNodeHandleArray(
  value: NodeHandle | readonly NodeHandle[],
): value is readonly NodeHandle[] {
  return Array.isArray(value);
}

// Strictly preserves the Rust `SpatialSnapshot::visual_path` array (never walks `eng.parent()`).
function normalizePath(pathOrHandle: NodeHandle | readonly NodeHandle[]): readonly NodeHandle[] {
  if (isNodeHandleArray(pathOrHandle)) {
    return pathOrHandle;
  }
  return [pathOrHandle];
}

function phaseMaskFor(phase: PointerPhase): number {
  if (phase === 'down' || phase === 'up' || phase === 'cancel') return OBS_CONTACT;
  if (phase === 'move') return OBS_MOVE;
  if (phase === 'hover' || phase === 'remove') return OBS_HOVER;
  return 0;
}

function syncCapabilitiesToHost(handle: NodeHandle, bits: number): void {
  const io = hostIo();
  if (!io) return;
  try {
    if (bits > 0) {
      io.setNodeCapabilities?.(handle, bits);
    } else if (io.clearNodeCapabilities) {
      io.clearNodeCapabilities(handle);
    } else {
      io.setNodeCapabilities?.(handle, 0);
    }
  } catch {
    // Engine handle already torn down during unmount.
  }
}

function syncDragAxisToHost(handle: NodeHandle, axis: DragAxis): void {
  const io = hostIo();
  if (!io) return;
  try {
    io.setNodeDragAxis?.(handle, axis);
  } catch {
    // Engine handle already torn down during unmount.
  }
}

export class InteractionRegistry {
  private readonly handlesByKey = new Map<string, NodeHandle>();
  private readonly actions = new Map<
    string,
    ScopedEntry<(handle: NodeHandle, pointer?: PointerDetail | null) => void>
  >();
  private readonly contextMenuListeners = new Map<
    string,
    ScopedEntry<(handle: NodeHandle, pointer: PointerDetail) => void>
  >();
  private readonly drags = new Map<string, ScopedEntry<DragHandler>>();
  private readonly dragEvents = new Map<string, ScopedEntry<DragEventHandler>>();
  private readonly dragAxes = new Map<
    string,
    { readonly token: symbol; readonly axis: DragAxis }
  >();
  private readonly selectionGestures = new Map<string, ScopedEntry<SelectionGestureHandler>>();
  private readonly pressListeners = new Map<
    string,
    ScopedEntry<(pressed: boolean, detail?: PressDetail | null) => void>
  >();
  private readonly pressMoveListeners = new Map<
    string,
    ScopedEntry<(pointer: PointerDetail) => void>
  >();
  private readonly pressInScrollFlags = new Map<string, symbol>();
  private readonly hoverListeners = new Map<
    string,
    ScopedEntry<(hovered: boolean, pointer?: PointerDetail | null) => void>
  >();
  private readonly longPressListeners = new Map<
    string,
    ScopedEntry<(pointer: PointerDetail) => void>
  >();

  private readonly pointerObservers: ObserverEntry[] = [];
  private pointerSlotToken: symbol | null = null;
  private focusRingSlotToken: symbol | null = null;
  private readonly localPointerSlotTokens = new Map<
    string,
    { readonly token: symbol; readonly handle: NodeHandle }
  >();

  private readonly pressedByPointer = new Map<number, string>();
  private readonly pressedKeyCounts = new Map<string, number>();
  private readonly pressedHandlesByKey = new Map<string, NodeHandle>();
  private activeHoveredKey: string | null = null;
  private activeHoveredHandle: NodeHandle | null = null;

  private batchDepth = 0;
  private readonly hostSyncedCapKeys = new Set<string>();
  private readonly hostRegisteredDragKeys = new Set<string>();
  private readonly dirtyCapKeys = new Map<string, NodeHandle>();
  private readonly dirtyDragTargetKeys = new Map<string, NodeHandle>();
  private readonly dirtyDragAxisKeys = new Map<
    string,
    { readonly handle: NodeHandle; readonly axis: DragAxis }
  >();
  private observationMaskDirty = false;

  private flushObservationMask(): void {
    let mask = 0;
    for (let i = 0; i < this.pointerObservers.length; i++) {
      mask |= this.pointerObservers[i]!.mask;
    }
    try {
      hostIo()?.setPointerObservation?.(mask);
    } catch {
      // Ignore during unmount.
    }
  }

  private recomputeObservationMask(): void {
    if (this.batchDepth > 0) {
      this.observationMaskDirty = true;
      return;
    }
    this.flushObservationMask();
  }

  private computeCapabilityBits(key: string): number {
    let bits = 0;
    if (this.actions.has(key)) bits |= CAP_CLICK;
    if (this.pressListeners.has(key)) bits |= CAP_PRESS;
    if (this.pressMoveListeners.has(key)) bits |= CAP_PRESS_MOVE;
    if (this.pressInScrollFlags.has(key)) bits |= CAP_PRESS_IN_SCROLL;
    if (this.hoverListeners.has(key)) bits |= CAP_HOVER;
    if (this.drags.has(key) || this.dragEvents.has(key)) bits |= CAP_DRAG;
    if (this.longPressListeners.has(key)) bits |= CAP_LONG_PRESS;
    if (this.contextMenuListeners.has(key)) bits |= CAP_CONTEXT_MENU;
    return bits;
  }

  private flushNodeCapabilities(key: string, handle?: NodeHandle, batched = false): void {
    const resolved = handle ?? this.handlesByKey.get(key);
    if (!resolved) return;
    const bits = this.computeCapabilityBits(key);
    if (bits > 0 || this.dragAxes.has(key)) {
      this.handlesByKey.set(key, resolved);
    } else {
      this.handlesByKey.delete(key);
    }
    if (bits > 0) {
      this.hostSyncedCapKeys.add(key);
      syncCapabilitiesToHost(resolved, bits);
    } else {
      const wasSynced = this.hostSyncedCapKeys.delete(key);
      if (!batched || wasSynced) {
        syncCapabilitiesToHost(resolved, 0);
      }
    }
  }

  private syncNodeCapabilities(key: string, handle?: NodeHandle): void {
    const resolved = handle ?? this.handlesByKey.get(key);
    if (!resolved) return;
    if (this.batchDepth > 0) {
      const bits = this.computeCapabilityBits(key);
      if (bits > 0 || this.dragAxes.has(key)) {
        this.handlesByKey.set(key, resolved);
      } else {
        this.handlesByKey.delete(key);
      }
      this.dirtyCapKeys.set(key, resolved);
      return;
    }
    this.flushNodeCapabilities(key, resolved, false);
  }

  private flushDragTarget(key: string, handle: NodeHandle): void {
    const wantDrag = this.drags.has(key) || this.dragEvents.has(key);
    const isRegistered = this.hostRegisteredDragKeys.has(key);
    if (wantDrag && !isRegistered) {
      this.hostRegisteredDragKeys.add(key);
      try {
        hostIo()?.registerDragTarget?.(handle);
      } catch {
        // Engine handle already torn down during unmount.
      }
    } else if (!wantDrag && isRegistered) {
      this.hostRegisteredDragKeys.delete(key);
      try {
        hostIo()?.unregisterDragTarget?.(handle);
      } catch {
        // Engine handle already torn down during unmount.
      }
    }
  }

  private scheduleDragTargetSync(key: string, handle: NodeHandle): void {
    if (this.batchDepth > 0) {
      this.dirtyDragTargetKeys.set(key, handle);
      return;
    }
    this.flushDragTarget(key, handle);
  }

  private scheduleDragAxisSync(key: string, handle: NodeHandle, axis: DragAxis): void {
    if (this.batchDepth > 0) {
      this.dirtyDragAxisKeys.set(key, { handle, axis });
      return;
    }
    syncDragAxisToHost(handle, axis);
  }

  private hasPendingHostState(): boolean {
    return (
      this.dirtyCapKeys.size > 0 ||
      this.dirtyDragTargetKeys.size > 0 ||
      this.dirtyDragAxisKeys.size > 0 ||
      this.observationMaskDirty
    );
  }

  private commitPendingHostState(): void {
    if (this.dirtyCapKeys.size > 0) {
      const caps = Array.from(this.dirtyCapKeys.entries());
      this.dirtyCapKeys.clear();
      for (let i = 0; i < caps.length; i++) {
        const [key, handle] = caps[i]!;
        this.flushNodeCapabilities(key, handle, true);
      }
    }
    if (this.dirtyDragTargetKeys.size > 0) {
      const targets = Array.from(this.dirtyDragTargetKeys.entries());
      this.dirtyDragTargetKeys.clear();
      for (let i = 0; i < targets.length; i++) {
        const [key, handle] = targets[i]!;
        this.flushDragTarget(key, handle);
      }
    }
    if (this.dirtyDragAxisKeys.size > 0) {
      const axes = Array.from(this.dirtyDragAxisKeys.values());
      this.dirtyDragAxisKeys.clear();
      for (let i = 0; i < axes.length; i++) {
        const rec = axes[i]!;
        syncDragAxisToHost(rec.handle, rec.axis);
      }
    }
    if (this.observationMaskDirty) {
      this.observationMaskDirty = false;
      this.flushObservationMask();
    }
  }

  private exposeHitTreeAndConverge(): void {
    for (let pass = 0; pass < MAX_HIT_TREE_CONVERGE_PASSES; pass++) {
      flushPendingVisuals();
      flushPendingAttachments();
      if (!this.hasPendingHostState()) {
        return;
      }
      this.commitPendingHostState();
    }
    flushPendingVisuals();
    flushPendingAttachments();
    if (this.hasPendingHostState()) {
      this.commitPendingHostState();
    }
  }

  private cancelStaleCaptures(): void {
    let anyCancelled = false;

    if (this.pressedKeyCounts.size > 0 || this.pressedByPointer.size > 0) {
      const pointersByKey = new Map<string, number[]>();
      for (const [pid, key] of this.pressedByPointer) {
        let list = pointersByKey.get(key);
        if (!list) {
          list = [];
          pointersByKey.set(key, list);
        }
        list.push(pid);
      }

      const keysToCheck = new Set<string>(this.pressedKeyCounts.keys());
      for (const key of pointersByKey.keys()) {
        keysToCheck.add(key);
      }

      for (const key of keysToCheck) {
        const hasOwner =
          this.pressListeners.has(key) || this.actions.has(key) || this.pressMoveListeners.has(key);
        const handle = this.handlesByKey.get(key) ?? this.pressedHandlesByKey.get(key);
        const nodeMissing = handle !== undefined && !isNodeAlive(handle);

        if (!hasOwner || nodeMissing) {
          anyCancelled = true;
          const pids = pointersByKey.get(key);
          const primaryPid = pids && pids.length > 0 ? pids[0]! : 0;
          this.dropPressedKeyEntries(key);
          if (hasOwner && nodeMissing) {
            const detail: PressDetail = {
              pointerId: primaryPid,
              reason: 'targetLost',
              pointer: null,
              target: handle,
            };
            this.pressListeners.get(key)?.fn(false, detail);
          }
        }
      }
    }

    if (this.activeHoveredKey !== null) {
      const key = this.activeHoveredKey;
      const hasOwner = this.hoverListeners.has(key);
      const handle = this.handlesByKey.get(key) ?? this.activeHoveredHandle ?? undefined;
      const nodeMissing = handle !== undefined && !isNodeAlive(handle);

      if (!hasOwner || nodeMissing) {
        anyCancelled = true;
        this.activeHoveredKey = null;
        this.activeHoveredHandle = null;
        if (hasOwner && nodeMissing) {
          this.hoverListeners.get(key)?.fn(false, null);
        }
      }
    }

    if (anyCancelled) {
      if (this.hasPendingHostState()) {
        this.commitPendingHostState();
      }
      this.exposeHitTreeAndConverge();
    }
  }

  private runBatchedTransaction<R>(fn: () => R, wrap?: <T>(inner: () => T) => T): R {
    if (this.batchDepth > 0) {
      return fn();
    }

    this.batchDepth++;
    let result!: R;
    const txScope = createScope();
    txScope.onCleanup(() => {
      try {
        // Phase 1: Update nodes & listeners inside a single glitch-free signal batch.
        result = batch(() => (wrap ? wrap(fn) : fn()));

        // Phase 2: Commit coalesced capabilities, drag targets, drag axes & observation mask.
        this.commitPendingHostState();

        // Phase 3: Expose hit tree (flush visuals & dynamic attachments) and converge capabilities.
        this.exposeHitTreeAndConverge();

        // Phase 4: Cancel stale press/hover captures whose targets lost listeners or left the tree.
        this.cancelStaleCaptures();
      } catch (err) {
        try {
          this.commitPendingHostState();
        } catch {
          // Preserve primary error.
        }
        throw err;
      }
    });

    try {
      // Phase 5: `txScope.dispose()` exits the update guard and performs a single tail `flushAll()`
      // to reclaim deferred nodes/resources strictly after Phases 1-4 settle.
      txScope.dispose();
    } finally {
      this.batchDepth--;
    }

    return result;
  }

  private dropPressedKeyEntries(key: string): void {
    this.pressedHandlesByKey.delete(key);
    this.pressedKeyCounts.delete(key);
    for (const [pid, k] of this.pressedByPointer) {
      if (k === key) {
        this.pressedByPointer.delete(pid);
      }
    }
  }

  private releasePointerPress(pointerId: number, detail?: PressDetail | null): boolean {
    const prevKey = this.pressedByPointer.get(pointerId);
    if (prevKey === undefined) return false;
    this.pressedByPointer.delete(pointerId);
    const nextCount = (this.pressedKeyCounts.get(prevKey) ?? 1) - 1;
    if (nextCount <= 0) {
      this.pressedKeyCounts.delete(prevKey);
      this.pressedHandlesByKey.delete(prevKey);
      this.pressListeners.get(prevKey)?.fn(false, detail ?? null);
    } else {
      this.pressedKeyCounts.set(prevKey, nextCount);
    }
    return true;
  }

  private clearActiveIfUnowned(key: string): void {
    if (this.batchDepth > 0) {
      // Deferred to Phase 4 (`cancelStaleCaptures`) within a batched bridge transaction.
      return;
    }
    if (
      !this.pressListeners.has(key) &&
      !this.actions.has(key) &&
      !this.pressMoveListeners.has(key)
    ) {
      this.dropPressedKeyEntries(key);
    }
    if (this.activeHoveredKey === key && !this.hoverListeners.has(key)) {
      this.activeHoveredKey = null;
      this.activeHoveredHandle = null;
    }
  }

  registerScoped(handle: NodeHandle, reg: InteractiveRegistration): () => void {
    const key = nodeKeyOf(handle);
    const token = Symbol('lim.interaction');
    let disposed = false;

    if (reg.onClick) {
      this.actions.set(key, { token, fn: reg.onClick });
    }
    if (reg.onContextMenu) {
      this.contextMenuListeners.set(key, { token, fn: reg.onContextMenu });
    }
    if (reg.onDrag) {
      this.drags.set(key, { token, fn: reg.onDrag });
    }
    if (reg.onDragEvent) {
      this.dragEvents.set(key, { token, fn: reg.onDragEvent });
    }
    if (reg.onDrag || reg.onDragEvent) {
      this.scheduleDragTargetSync(key, handle);
    }
    if (reg.dragAxis !== undefined) {
      this.dragAxes.set(key, { token, axis: reg.dragAxis });
      this.scheduleDragAxisSync(key, handle, reg.dragAxis);
    }
    if (reg.onPressChange) {
      this.pressListeners.set(key, { token, fn: reg.onPressChange });
    }
    if (reg.onPressMove) {
      this.pressMoveListeners.set(key, { token, fn: reg.onPressMove });
    }
    if (reg.pressInScroll === true) {
      this.pressInScrollFlags.set(key, token);
    }
    if (reg.onHoverChange) {
      this.hoverListeners.set(key, { token, fn: reg.onHoverChange });
    }
    if (reg.onLongPress) {
      this.longPressListeners.set(key, { token, fn: reg.onLongPress });
    }
    this.syncNodeCapabilities(key, handle);

    return () => {
      if (disposed) return;
      disposed = true;
      if (this.actions.get(key)?.token === token) {
        this.actions.delete(key);
      }
      if (this.contextMenuListeners.get(key)?.token === token) {
        this.contextMenuListeners.delete(key);
      }
      const hadDrag = this.drags.has(key) || this.dragEvents.has(key);
      if (this.drags.get(key)?.token === token) {
        this.drags.delete(key);
      }
      if (this.dragEvents.get(key)?.token === token) {
        this.dragEvents.delete(key);
      }
      if (this.dragAxes.get(key)?.token === token) {
        this.dragAxes.delete(key);
        this.scheduleDragAxisSync(key, handle, 'any');
      }
      if (hadDrag && !this.drags.has(key) && !this.dragEvents.has(key)) {
        this.scheduleDragTargetSync(key, handle);
      }
      if (this.pressListeners.get(key)?.token === token) {
        this.pressListeners.delete(key);
      }
      if (this.pressMoveListeners.get(key)?.token === token) {
        this.pressMoveListeners.delete(key);
      }
      if (this.pressInScrollFlags.get(key) === token) {
        this.pressInScrollFlags.delete(key);
      }
      if (this.hoverListeners.get(key)?.token === token) {
        this.hoverListeners.delete(key);
      }
      if (this.longPressListeners.get(key)?.token === token) {
        this.longPressListeners.delete(key);
      }
      this.clearActiveIfUnowned(key);
      this.syncNodeCapabilities(key, handle);
    };
  }

  registerActionScoped(
    handle: NodeHandle,
    fn: (handle: NodeHandle, pointer?: PointerDetail | null) => void,
  ): () => void {
    const key = nodeKeyOf(handle);
    const token = Symbol('lim.action');
    let disposed = false;
    this.actions.set(key, { token, fn });
    this.syncNodeCapabilities(key, handle);
    return () => {
      if (disposed) return;
      disposed = true;
      if (this.actions.get(key)?.token === token) {
        this.actions.delete(key);
        this.clearActiveIfUnowned(key);
        this.syncNodeCapabilities(key, handle);
      }
    };
  }

  registerDragScoped(handle: NodeHandle, fn: DragHandler): () => void {
    const key = nodeKeyOf(handle);
    const token = Symbol('lim.drag');
    let disposed = false;
    this.drags.set(key, { token, fn });
    this.scheduleDragTargetSync(key, handle);
    this.syncNodeCapabilities(key, handle);
    return () => {
      if (disposed) return;
      disposed = true;
      if (this.drags.get(key)?.token === token) {
        this.drags.delete(key);
        if (!this.dragEvents.has(key)) {
          this.scheduleDragTargetSync(key, handle);
        }
        this.syncNodeCapabilities(key, handle);
      }
    };
  }

  registerSelectionGestureScoped(handle: NodeHandle, fn: SelectionGestureHandler): () => void {
    const key = nodeKeyOf(handle);
    const token = Symbol('lim.selection');
    let disposed = false;
    this.selectionGestures.set(key, { token, fn });
    return () => {
      if (disposed) return;
      disposed = true;
      if (this.selectionGestures.get(key)?.token === token) {
        this.selectionGestures.delete(key);
      }
    };
  }

  observePointer(handler: PointerObserver, opts?: PointerObserveOptions): () => void {
    let mask = 0;
    if (!opts) {
      mask = OBS_CONTACT | OBS_MOVE | OBS_HOVER;
    } else {
      if (opts.contact === true) mask |= OBS_CONTACT;
      if (opts.move === true) mask |= OBS_MOVE;
      if (opts.hover === true) mask |= OBS_HOVER;
    }
    const token = Symbol('lim.pointerObserver');
    this.pointerObservers.push({ token, fn: handler, mask });
    this.recomputeObservationMask();
    let disposed = false;
    return () => {
      if (disposed) return;
      disposed = true;
      for (let i = this.pointerObservers.length - 1; i >= 0; i--) {
        if (this.pointerObservers[i]!.token === token) {
          this.pointerObservers.splice(i, 1);
          break;
        }
      }
      this.recomputeObservationMask();
    };
  }

  bindPointerSlot(slot: SlotHandle<SlotKind.Vec4>): () => void {
    const token = Symbol('lim.pointerSlot');
    this.pointerSlotToken = token;
    try {
      hostIo()?.setPointerSlot?.(slot);
    } catch {
      // Ignore during unmount.
    }
    let disposed = false;
    return () => {
      if (disposed) return;
      disposed = true;
      if (this.pointerSlotToken === token) {
        this.pointerSlotToken = null;
        try {
          hostIo()?.setPointerSlot?.(null);
        } catch {
          // Ignore during unmount.
        }
      }
    };
  }

  bindFocusRingSlot(slot: SlotHandle<SlotKind.Vec4>): () => void {
    const token = Symbol('lim.focusRingSlot');
    this.focusRingSlotToken = token;
    try {
      hostIo()?.setFocusRingSlot?.(slot);
    } catch {
      // Ignore during unmount.
    }
    let disposed = false;
    return () => {
      if (disposed) return;
      disposed = true;
      if (this.focusRingSlotToken === token) {
        this.focusRingSlotToken = null;
        try {
          hostIo()?.setFocusRingSlot?.(null);
        } catch {
          // Ignore during unmount.
        }
      }
    };
  }

  bindLocalPointerSlot(handle: NodeHandle, slot: SlotHandle<SlotKind.Vec4>): () => void {
    const key = nodeKeyOf(handle);
    const token = Symbol('lim.localPointerSlot');
    this.localPointerSlotTokens.set(key, { token, handle });
    try {
      hostIo()?.registerLocalPointerSlot?.(handle, slot);
    } catch {
      // Ignore during unmount.
    }
    let disposed = false;
    return () => {
      if (disposed) return;
      disposed = true;
      if (this.localPointerSlotTokens.get(key)?.token === token) {
        this.localPointerSlotTokens.delete(key);
        try {
          hostIo()?.unregisterLocalPointerSlot?.(handle);
        } catch {
          // Ignore during unmount.
        }
      }
    };
  }

  register(handle: NodeHandle, reg: InteractiveRegistration): void {
    const key = nodeKeyOf(handle);
    const token = Symbol('lim.interaction');
    if (reg.onClick) {
      this.actions.set(key, { token, fn: reg.onClick });
    } else {
      this.actions.delete(key);
    }
    if (reg.onContextMenu) {
      this.contextMenuListeners.set(key, { token, fn: reg.onContextMenu });
    } else {
      this.contextMenuListeners.delete(key);
    }
    const hadDrag = this.drags.has(key) || this.dragEvents.has(key);
    if (reg.onDrag) {
      this.drags.set(key, { token, fn: reg.onDrag });
    } else {
      this.drags.delete(key);
    }
    if (reg.onDragEvent) {
      this.dragEvents.set(key, { token, fn: reg.onDragEvent });
    } else {
      this.dragEvents.delete(key);
    }
    const hasDrag = this.drags.has(key) || this.dragEvents.has(key);
    if (hasDrag || hadDrag) {
      this.scheduleDragTargetSync(key, handle);
    }
    const hadDragAxis = this.dragAxes.has(key);
    if (reg.dragAxis !== undefined) {
      this.dragAxes.set(key, { token, axis: reg.dragAxis });
      this.scheduleDragAxisSync(key, handle, reg.dragAxis);
    } else if (hadDragAxis) {
      this.dragAxes.delete(key);
      this.scheduleDragAxisSync(key, handle, 'any');
    }
    if (reg.onPressChange) {
      this.pressListeners.set(key, { token, fn: reg.onPressChange });
    } else {
      this.pressListeners.delete(key);
    }
    if (reg.onPressMove) {
      this.pressMoveListeners.set(key, { token, fn: reg.onPressMove });
    } else {
      this.pressMoveListeners.delete(key);
    }
    if (reg.pressInScroll === true) {
      this.pressInScrollFlags.set(key, token);
    } else {
      this.pressInScrollFlags.delete(key);
    }
    if (reg.onHoverChange) {
      this.hoverListeners.set(key, { token, fn: reg.onHoverChange });
    } else {
      this.hoverListeners.delete(key);
    }
    if (reg.onLongPress) {
      this.longPressListeners.set(key, { token, fn: reg.onLongPress });
    } else {
      this.longPressListeners.delete(key);
    }
    this.clearActiveIfUnowned(key);
    this.syncNodeCapabilities(key, handle);
  }

  registerAction(
    handle: NodeHandle,
    fn: (handle: NodeHandle, pointer?: PointerDetail | null) => void,
  ): void {
    const key = nodeKeyOf(handle);
    this.actions.set(key, { token: Symbol('lim.action'), fn });
    this.syncNodeCapabilities(key, handle);
  }

  unregisterAction(handle: NodeHandle): void {
    try {
      const key = nodeKeyOf(handle);
      this.actions.delete(key);
      this.contextMenuListeners.delete(key);
      this.pressListeners.delete(key);
      this.pressMoveListeners.delete(key);
      this.pressInScrollFlags.delete(key);
      this.hoverListeners.delete(key);
      this.longPressListeners.delete(key);
      this.clearActiveIfUnowned(key);
      this.syncNodeCapabilities(key, handle);
    } catch {
      // Engine handle already torn down during unmount.
    }
  }

  registerDrag(handle: NodeHandle, fn: DragHandler): void {
    const key = nodeKeyOf(handle);
    this.drags.set(key, { token: Symbol('lim.drag'), fn });
    this.scheduleDragTargetSync(key, handle);
    this.syncNodeCapabilities(key, handle);
  }

  unregisterDrag(handle: NodeHandle): void {
    try {
      const key = nodeKeyOf(handle);
      const hadDragAxis = this.dragAxes.has(key);
      this.drags.delete(key);
      this.dragEvents.delete(key);
      this.dragAxes.delete(key);
      if (hadDragAxis || this.batchDepth === 0) {
        this.scheduleDragAxisSync(key, handle, 'any');
      }
      this.scheduleDragTargetSync(key, handle);
      this.syncNodeCapabilities(key, handle);
    } catch {
      // Engine handle already torn down during unmount.
    }
  }

  registerSelectionGesture(handle: NodeHandle, fn: SelectionGestureHandler): void {
    this.selectionGestures.set(nodeKeyOf(handle), { token: Symbol('lim.selection'), fn });
  }

  unregisterSelectionGesture(handle: NodeHandle): void {
    try {
      this.selectionGestures.delete(nodeKeyOf(handle));
    } catch {
      // Engine handle already torn down during unmount.
    }
  }

  unregisterAll(handle: NodeHandle): void {
    this.unregisterAction(handle);
    this.unregisterDrag(handle);
    this.unregisterSelectionGesture(handle);
  }

  clearPressed(): void {
    if (this.pressedKeyCounts.size === 0 && this.pressedByPointer.size === 0) return;
    const keys = Array.from(this.pressedKeyCounts.keys());
    this.pressedByPointer.clear();
    this.pressedKeyCounts.clear();
    this.pressedHandlesByKey.clear();
    for (let i = 0; i < keys.length; i++) {
      this.pressListeners.get(keys[i]!)?.fn(false, null);
    }
  }

  clearHover(): void {
    if (this.activeHoveredKey !== null) {
      const prev = this.activeHoveredKey;
      this.activeHoveredKey = null;
      this.activeHoveredHandle = null;
      this.hoverListeners.get(prev)?.fn(false, null);
    }
  }

  clearAll(): void {
    this.clearPressed();
    this.clearHover();
    const prevHandles = Array.from(this.handlesByKey.entries());
    const prevDragAxes = new Set(this.dragAxes.keys());
    if (this.batchDepth === 0) {
      this.dirtyCapKeys.clear();
      this.dirtyDragTargetKeys.clear();
      this.dirtyDragAxisKeys.clear();
      this.observationMaskDirty = false;
      for (let i = 0; i < prevHandles.length; i++) {
        const [key, handle] = prevHandles[i]!;
        syncCapabilitiesToHost(handle, 0);
        if (prevDragAxes.has(key)) {
          syncDragAxisToHost(handle, 'any');
        }
        try {
          hostIo()?.unregisterDragTarget?.(handle);
        } catch {
          // Ignore during unmount.
        }
      }
      this.hostSyncedCapKeys.clear();
      this.hostRegisteredDragKeys.clear();
    } else {
      for (let i = 0; i < prevHandles.length; i++) {
        const [key, handle] = prevHandles[i]!;
        this.dirtyCapKeys.set(key, handle);
        if (prevDragAxes.has(key)) {
          this.dirtyDragAxisKeys.set(key, { handle, axis: 'any' });
        }
        if (this.hostRegisteredDragKeys.has(key)) {
          this.dirtyDragTargetKeys.set(key, handle);
        }
      }
    }
    const io = hostIo();
    if (io) {
      for (const rec of this.localPointerSlotTokens.values()) {
        try {
          io.unregisterLocalPointerSlot?.(rec.handle);
        } catch {
          // Ignore during unmount.
        }
      }
      if (this.pointerSlotToken !== null) {
        try {
          io.setPointerSlot?.(null);
        } catch {
          // Ignore during unmount.
        }
      }
      if (this.focusRingSlotToken !== null) {
        try {
          io.setFocusRingSlot?.(null);
        } catch {
          // Ignore during unmount.
        }
      }
    }
    this.handlesByKey.clear();
    this.actions.clear();
    this.contextMenuListeners.clear();
    this.drags.clear();
    this.dragEvents.clear();
    this.dragAxes.clear();
    this.selectionGestures.clear();
    this.pressListeners.clear();
    this.pressMoveListeners.clear();
    this.pressInScrollFlags.clear();
    this.hoverListeners.clear();
    this.longPressListeners.clear();
    this.pointerObservers.length = 0;
    this.localPointerSlotTokens.clear();
    this.pointerSlotToken = null;
    this.focusRingSlotToken = null;
    this.recomputeObservationMask();
  }

  resolveDragTarget(pathOrHandle: NodeHandle | readonly NodeHandle[]): NodeHandle | null {
    const path = normalizePath(pathOrHandle);
    for (let i = 0; i < path.length; i++) {
      const h = path[i]!;
      const key = nodeKeyOf(h);
      if (this.drags.has(key) || this.dragEvents.has(key)) {
        return h;
      }
    }
    return null;
  }

  dispatchPress(
    pathOrHandle: NodeHandle | readonly NodeHandle[],
    pressed: boolean,
    pointerId?: number,
    detail?: PressDetail | null,
  ): boolean {
    const path = normalizePath(pathOrHandle);
    const hasExplicitPointer = typeof pointerId === 'number' && Number.isFinite(pointerId);
    const pid = hasExplicitPointer ? pointerId : 0;
    if (!pressed) {
      if (!hasExplicitPointer && path.length === 0) {
        this.clearPressed();
        return false;
      }
      return this.releasePointerPress(pid, detail);
    }
    if (detail?.target) {
      const targetHandle = detail.target;
      const key = nodeKeyOf(targetHandle);
      if (this.pressListeners.has(key) || this.actions.has(key)) {
        const prevKey = this.pressedByPointer.get(pid);
        if (prevKey === key) return true;
        if (prevKey !== undefined) this.releasePointerPress(pid, null);
        this.pressedByPointer.set(pid, key);
        this.pressedHandlesByKey.set(key, targetHandle);
        const prevCount = this.pressedKeyCounts.get(key) ?? 0;
        this.pressedKeyCounts.set(key, prevCount + 1);
        if (prevCount === 0) {
          this.pressListeners.get(key)?.fn(true, detail);
        }
        return true;
      }
    }
    for (let i = 0; i < path.length; i++) {
      const handle = path[i]!;
      const key = nodeKeyOf(handle);
      if (this.pressListeners.has(key) || this.actions.has(key)) {
        const prevKey = this.pressedByPointer.get(pid);
        if (prevKey === key) {
          return true;
        }
        if (prevKey !== undefined) {
          this.releasePointerPress(pid, null);
        }
        this.pressedByPointer.set(pid, key);
        this.pressedHandlesByKey.set(key, handle);
        const prevCount = this.pressedKeyCounts.get(key) ?? 0;
        this.pressedKeyCounts.set(key, prevCount + 1);
        if (prevCount === 0) {
          this.pressListeners.get(key)?.fn(true, detail ?? null);
        }
        return true;
      }
    }
    this.releasePointerPress(pid, detail);
    return false;
  }

  dispatchPressMove(handle: NodeHandle, pointer: PointerDetail): boolean {
    const entry = this.pressMoveListeners.get(nodeKeyOf(handle));
    if (!entry) return false;
    entry.fn(pointer);
    return true;
  }

  dispatchLongPress(handle: NodeHandle, pointer: PointerDetail): boolean {
    const entry = this.longPressListeners.get(nodeKeyOf(handle));
    if (!entry) return false;
    entry.fn(pointer);
    return true;
  }

  dispatchHover(
    pathOrHandle: NodeHandle | readonly NodeHandle[],
    pointer?: PointerDetail | null,
  ): void {
    const path = normalizePath(pathOrHandle);
    let nextKey: string | null = null;
    let nextHandle: NodeHandle | null = null;
    for (let i = 0; i < path.length; i++) {
      const handle = path[i]!;
      const key = nodeKeyOf(handle);
      if (this.hoverListeners.has(key)) {
        nextKey = key;
        nextHandle = handle;
        break;
      }
    }
    if (nextKey === this.activeHoveredKey) {
      if (nextHandle !== null) {
        this.activeHoveredHandle = nextHandle;
      }
      return;
    }
    if (this.activeHoveredKey !== null) {
      this.hoverListeners.get(this.activeHoveredKey)?.fn(false, pointer ?? null);
    }
    this.activeHoveredKey = nextKey;
    this.activeHoveredHandle = nextHandle;
    if (nextKey !== null) {
      this.hoverListeners.get(nextKey)?.fn(true, pointer ?? null);
    }
  }

  dispatchClick(
    pathOrHandle: NodeHandle | readonly NodeHandle[],
    pointer?: PointerDetail | null,
    target?: NodeHandle | null,
  ): boolean {
    if (pointer?.secondary === true) {
      if (target) {
        const entry = this.contextMenuListeners.get(nodeKeyOf(target));
        if (entry) {
          entry.fn(target, pointer);
          return true;
        }
      }
      const path = normalizePath(pathOrHandle);
      for (let i = 0; i < path.length; i++) {
        const h = path[i]!;
        const entry = this.contextMenuListeners.get(nodeKeyOf(h));
        if (entry) {
          entry.fn(h, pointer);
          return true;
        }
      }
      return false;
    }
    if (target) {
      const entry = this.actions.get(nodeKeyOf(target));
      if (entry) {
        entry.fn(target, pointer ?? null);
        return true;
      }
    }
    const path = normalizePath(pathOrHandle);
    for (let i = 0; i < path.length; i++) {
      const h = path[i]!;
      const entry = this.actions.get(nodeKeyOf(h));
      if (entry) {
        entry.fn(h, pointer ?? null);
        return true;
      }
    }
    return false;
  }

  dispatchDrag(
    handle: NodeHandle,
    localX: number | null,
    localY: number | null,
    phase: DragPhase,
    meta?: DragMeta,
  ): boolean {
    const key = nodeKeyOf(handle);
    const eventEntry = this.dragEvents.get(key);
    const legacyEntry = this.drags.get(key);
    if (!eventEntry && !legacyEntry) {
      return false;
    }

    let normalizedPos: Vec2 | null = null;
    if (localX !== null && localY !== null) {
      const lay = engine().layout(handle);
      const w = Math.max(1, lay?.width ?? 1);
      const h = Math.max(1, lay?.height ?? 1);
      normalizedPos = [Math.max(0, Math.min(1, localX / w)), Math.max(0, Math.min(1, localY / h))];
    }

    if (eventEntry) {
      const ptrDetail: PointerDetail = {
        pointerId: meta?.pointerId ?? 0,
        device: meta?.device ?? 'mouse',
        phase: meta?.phase ?? phase,
        viewportPos: meta?.viewportPos ?? [localX ?? 0, localY ?? 0],
        downPos: meta?.downPos ?? null,
        localPos: localX !== null && localY !== null ? [localX, localY] : (meta?.localPos ?? null),
        timestampSecs: meta?.timestampSecs ?? 0,
        shift: meta?.shift === true,
        secondary: meta?.secondary === true,
      };
      eventEntry.fn({ phase, pointer: ptrDetail, normalizedPos });
    }

    if (legacyEntry) {
      const nx = normalizedPos ? normalizedPos[0] : 0;
      const ny = normalizedPos ? normalizedPos[1] : 0;
      legacyEntry.fn(nx, ny, phase, localX ?? 0, localY ?? 0, meta);
    }
    return true;
  }

  dispatchSelectionGesture(handle: NodeHandle, ev: SelectionGestureEvent): boolean {
    const entry = this.selectionGestures.get(nodeKeyOf(handle));
    if (!entry) {
      return false;
    }
    entry.fn(ev);
    return true;
  }

  dispatchPointer(detail: PointerDetail, dtSecs: number, pressed: boolean): boolean {
    if (this.pointerObservers.length === 0) return false;
    const bit = phaseMaskFor(detail.phase);
    if (bit === 0) return false;
    const snapshot = this.pointerObservers.slice();
    let notified = false;
    for (let i = 0; i < snapshot.length; i++) {
      const entry = snapshot[i]!;
      if ((entry.mask & bit) !== 0) {
        entry.fn(detail, dtSecs, pressed);
        notified = true;
      }
    }
    return notified;
  }

  bridge(wrap?: <R>(fn: () => R) => R): StandardInteractionBridge {
    const run = <R>(fn: () => R): R => this.runBatchedTransaction(fn, wrap);
    return {
      dispatchNodeClick: (pathOrHandle, pointer, target) =>
        run(() => this.dispatchClick(pathOrHandle, pointer, target)),
      dispatchNodePress: (pathOrHandle, pressed, pointerId, detail) =>
        run(() => this.dispatchPress(pathOrHandle, pressed, pointerId, detail)),
      dispatchNodePressMove: (handle, pointer) =>
        run(() => this.dispatchPressMove(handle, pointer)),
      dispatchNodeLongPress: (handle, pointer) =>
        run(() => this.dispatchLongPress(handle, pointer)),
      dispatchNodeHover: (pathOrHandle, pointer) => {
        run(() => {
          this.dispatchHover(pathOrHandle, pointer);
        });
      },
      dispatchNodeDrag: (handle, localX, localY, phase, meta) =>
        run(() => this.dispatchDrag(handle, localX, localY, phase, meta)),
      dispatchSelectionGesture: (handle, ev) =>
        run(() => this.dispatchSelectionGesture(handle, ev)),
      dispatchPointer: (detail, dtSecs, pressed) =>
        run(() => this.dispatchPointer(detail, dtSecs, pressed)),
      resolveDragTarget: (pathOrHandle) => this.resolveDragTarget(pathOrHandle),
    };
  }
}
