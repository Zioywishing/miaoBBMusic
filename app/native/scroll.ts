/**
 * Native scroll controller wrapper over `globalThis.__lim_scroll` (`lim-scroll-rquickjs`).
 *
 * Gracefully degrades to an in-memory mock controller when `__lim_scroll` is absent
 * (e.g. headless unit tests), guarantees idempotent destruction, and automatically binds
 * teardown to the owning `Scope`.
 */

import { engine } from '@lim/ui-core';
import type { Matrix3, NodeHandle, SlotHandle } from '@lim/ui-core';
import type { Scope } from '@lim/signals-runtime';

export type ScrollAxes = 'vertical' | 'horizontal' | 'both';
export type ScrollAxis = 'x' | 'y';
export type ScrollDerivedSource =
  | 'x'
  | 'y'
  | 'remainingX'
  | 'remainingY'
  | 'pullOffset'
  | 'pullProgress';

export type ScrollTransformSpec =
  | { readonly kind: 'sticky'; readonly axis: ScrollAxis; readonly threshold: number }
  | {
      readonly kind: 'translate';
      readonly source: ScrollDerivedSource;
      readonly axis: ScrollAxis;
      readonly factor?: number | undefined;
      readonly offset?: number | undefined;
    }
  | {
      readonly kind: 'scale';
      readonly source: ScrollDerivedSource;
      readonly from: number;
      readonly to: number;
      readonly start: number;
      readonly end: number;
      readonly pivot?: readonly [number, number] | undefined;
    }
  | {
      readonly kind: 'rotate';
      readonly source: ScrollDerivedSource;
      readonly fromDeg: number;
      readonly toDeg: number;
      readonly start: number;
      readonly end: number;
      readonly pivot?: readonly [number, number] | undefined;
    };

export interface PullOverscrollConfig {
  readonly deadzone: number;
  readonly triggerDistance: number;
  readonly cancelDistance: number;
  readonly resistance: number;
  readonly maxOffset: number;
  readonly progressDistance?: number | undefined;
  readonly enabled?: boolean | undefined;
  readonly offsetSlot: SlotHandle<'scalar'>;
  readonly progressSlot: SlotHandle<'scalar'>;
  readonly armedSlot: SlotHandle<'scalar'>;
}

export interface DerivedBindingHandle {
  dispose(): void;
}

export interface DerivedStickyBindingHandle extends DerivedBindingHandle {
  update(threshold: number): void;
}

export interface DerivedRampBindingHandle extends DerivedBindingHandle {
  update(from: number, to: number, start: number, end: number): void;
}

export type ScrollOverscroll =
  | 'clamp'
  | {
      readonly damped: {
        readonly resistance: number;
        readonly stiffness: number;
        readonly damping: number;
      };
    };

export type ScrollPhysics =
  | 'none'
  | { readonly inertia: { readonly deceleration: number; readonly minVelocity: number } }
  | {
      readonly pageSnap: {
        readonly pageSize: readonly [number, number];
        readonly stiffness: number;
        readonly damping: number;
        readonly projectionSecs: number;
      };
    };

export interface ScrollCreateConfig {
  readonly axes?: ScrollAxes | undefined;
  readonly overscroll?: ScrollOverscroll | undefined;
  readonly physics?: ScrollPhysics | undefined;
  readonly node?: NodeHandle | undefined;
  readonly autoBounds?: boolean | undefined;
  readonly initialOffset?: readonly [number, number] | undefined;
  readonly pull?: PullOverscrollConfig | undefined;
}

export type ScrollChangeReason = 'drag' | 'wheel' | 'animation' | 'jump' | 'bounds' | 'restore';

export interface ScrollStateEvent {
  readonly id: number;
  readonly offset: readonly [number, number];
  readonly targetOffset: readonly [number, number];
  readonly viewport: readonly [number, number];
  readonly content: readonly [number, number];
  readonly maxOffset: readonly [number, number];
  readonly reason: ScrollChangeReason;
  readonly active: boolean;
  readonly settled: boolean;
  readonly pullActive?: boolean | undefined;
  readonly pullEngaged?: boolean | undefined;
  readonly pullArmed?: boolean | undefined;
  readonly pullTriggered?: boolean | undefined;
  readonly pullOffset?: number | undefined;
}

export interface ScrollStateSnapshot {
  readonly offset: readonly [number, number];
  readonly targetOffset: readonly [number, number];
  readonly viewport: readonly [number, number];
  readonly content: readonly [number, number];
  readonly maxOffset: readonly [number, number];
  readonly active: boolean;
  readonly dragging: boolean;
  readonly animating: boolean;
  readonly pullActive?: boolean | undefined;
  readonly pullEngaged?: boolean | undefined;
  readonly pullArmed?: boolean | undefined;
  readonly pullOffset?: number | undefined;
  readonly pullEnabled?: boolean | undefined;
}

export interface LimScrollGlobal {
  create(slot: SlotHandle<'vec2'>, config?: ScrollCreateConfig): number;
  setBounds(
    id: number,
    viewport: readonly [number, number],
    content: readonly [number, number],
  ): void;
  scrollTo(id: number, offset: readonly [number, number]): void;
  animateTo(
    id: number,
    target: readonly [number, number],
    stiffness: number,
    damping: number,
  ): void;
  cancel(id: number): void;
  offset(id: number): readonly [number, number];
  destroy(id: number): void;
  subscribe?(id: number, threshold?: number): void;
  unsubscribe?(id: number): void;
  setEventThreshold?(id: number, threshold: number): void;
  state?(id: number): ScrollStateSnapshot;
  drainEvents?(): readonly ScrollStateEvent[];
  setPullEnabled?(id: number, enabled: boolean): void;
  resetPull?(id: number): void;
  bindStickyTransform?(
    id: number,
    slot: SlotHandle<'matrix'>,
    axis: ScrollAxis,
    threshold: number,
  ): number;
  updateStickyTransform?(id: number, bindingId: number, threshold: number): void;
  bindScrollRamp?(
    id: number,
    slot: SlotHandle<'scalar'>,
    source: ScrollDerivedSource,
    from: number,
    to: number,
    start: number,
    end: number,
  ): number;
  updateScrollRamp?(
    id: number,
    bindingId: number,
    from: number,
    to: number,
    start: number,
    end: number,
  ): void;
  bindScrollTransform?(id: number, slot: SlotHandle<'matrix'>, spec: ScrollTransformSpec): number;
  unbindDerived?(id: number, bindingId: number): void;
}

export interface ScrollControllerHandle {
  readonly id: number | null;
  setBounds(viewport: readonly [number, number], content: readonly [number, number]): void;
  scrollTo(offset: readonly [number, number]): void;
  animateTo(target: readonly [number, number], stiffness: number, damping: number): void;
  cancel(): void;
  offset(): readonly [number, number];
  subscribe(listener: (event: ScrollStateEvent) => void, threshold?: number): () => void;
  setEventThreshold(threshold: number): void;
  state(): ScrollStateSnapshot;
  setPullEnabled(enabled: boolean): void;
  resetPull(): void;
  bindStickyTransform(
    slot: SlotHandle<'matrix'>,
    axis: ScrollAxis,
    threshold: number,
  ): DerivedStickyBindingHandle;
  bindScrollRamp(
    slot: SlotHandle<'scalar'>,
    source: ScrollDerivedSource,
    from: number,
    to: number,
    start: number,
    end: number,
  ): DerivedRampBindingHandle;
  bindScrollTransform(slot: SlotHandle<'matrix'>, spec: ScrollTransformSpec): DerivedBindingHandle;
  destroy(): void;
}

interface ScrollGlobalScope {
  __lim_scroll?: LimScrollGlobal | undefined;
}

const g = globalThis as unknown as ScrollGlobalScope;

type ScrollStateListener = (event: ScrollStateEvent) => void;

interface ScrollListenerEntry {
  readonly listener: ScrollStateListener;
  readonly threshold: number;
}

const scrollStateListeners = new Map<number, Set<ScrollListenerEntry>>();
const nativeEventSinks = new Map<number, ScrollStateListener>();
const nativeSnapshots = new Map<number, ScrollStateSnapshot>();

interface PrimaryScrollEntry {
  readonly token: symbol;
  readonly id: number;
}

const primaryScrollStack: PrimaryScrollEntry[] = [];
let primaryScrollReporter: ((id: number | null) => void) | null = null;

function sanitizeNonNegative(value: number | undefined, fallback = 0): number {
  if (value === undefined || !Number.isFinite(value)) return fallback;
  return Math.max(0, value);
}

function addScrollStateListener(
  id: number,
  listener: ScrollStateListener,
  threshold = 0,
): () => void {
  let set = scrollStateListeners.get(id);
  if (set === undefined) {
    set = new Set();
    scrollStateListeners.set(id, set);
  }
  const entry: ScrollListenerEntry = { listener, threshold };
  set.add(entry);
  let active = true;
  return () => {
    if (!active) return;
    active = false;
    const cur = scrollStateListeners.get(id);
    if (cur === undefined) return;
    cur.delete(entry);
    if (cur.size === 0) {
      scrollStateListeners.delete(id);
    }
  };
}

function sanitizeThreshold(value: number | undefined, fallback = 0): number {
  if (value === undefined || Number.isNaN(value)) return fallback;
  if (value === Number.POSITIVE_INFINITY) return Number.POSITIVE_INFINITY;
  if (!Number.isFinite(value)) return fallback;
  return Math.max(0, value);
}

function minListenerThreshold(id: number, fallback = 0): number {
  const set = scrollStateListeners.get(id);
  if (set === undefined || set.size === 0) return fallback;
  let min = Number.POSITIVE_INFINITY;
  for (const entry of set) {
    if (entry.threshold < min) {
      min = entry.threshold;
    }
  }
  return min;
}

export function dispatchScrollStateEvents(events: readonly ScrollStateEvent[]): void {
  for (let i = 0; i < events.length; i++) {
    const ev = events[i];
    if (!ev) continue;
    const prev = nativeSnapshots.get(ev.id);
    const dragging =
      ev.reason === 'drag' ? ev.active : ev.settled ? false : (prev?.dragging ?? false);
    const animating =
      ev.reason === 'animation' ? ev.active : ev.settled ? false : (prev?.animating ?? false);
    nativeSnapshots.set(ev.id, {
      offset: [ev.offset[0], ev.offset[1]],
      targetOffset: [ev.targetOffset[0], ev.targetOffset[1]],
      viewport: [ev.viewport[0], ev.viewport[1]],
      content: [ev.content[0], ev.content[1]],
      maxOffset: [ev.maxOffset[0], ev.maxOffset[1]],
      active: ev.active,
      dragging,
      animating,
    });

    nativeEventSinks.get(ev.id)?.(ev);

    const listeners = scrollStateListeners.get(ev.id);
    if (listeners !== undefined && listeners.size > 0) {
      const snapshot = Array.from(listeners);
      for (let j = 0; j < snapshot.length; j++) {
        snapshot[j]!.listener(ev);
      }
    }
  }
}

export function clearScrollStateListeners(): void {
  scrollStateListeners.clear();
  nativeSnapshots.clear();
}

export function registerScrollOffsetObserver(
  id: number,
  onOffsetY: (offsetY: number) => void,
): () => void {
  return addScrollStateListener(id, (event) => {
    onOffsetY(event.offset[1]);
  });
}

export function notifyScrollOffsets(updates: readonly (readonly [number, number])[]): void {
  if (updates.length === 0) return;
  const events: ScrollStateEvent[] = [];
  for (let i = 0; i < updates.length; i++) {
    const entry = updates[i];
    if (!entry) continue;
    const id = entry[0];
    const offsetY = sanitizeNonNegative(entry[1]);
    const prev = nativeSnapshots.get(id);
    const offsetX = prev ? prev.offset[0] : 0;
    const viewport: readonly [number, number] = prev ? prev.viewport : [0, 0];
    const content: readonly [number, number] = prev ? prev.content : [0, 0];
    const maxOffset: readonly [number, number] = prev ? prev.maxOffset : [0, 0];
    events.push({
      id,
      offset: [offsetX, offsetY],
      targetOffset: [offsetX, offsetY],
      viewport,
      content,
      maxOffset,
      reason: 'drag',
      active: false,
      settled: true,
    });
  }
  if (events.length > 0) {
    dispatchScrollStateEvents(events);
  }
}

export function clearScrollOffsetObservers(): void {
  clearScrollStateListeners();
}

export function getPrimaryScrollId(): number | null {
  return primaryScrollStack.length > 0
    ? primaryScrollStack[primaryScrollStack.length - 1]!.id
    : null;
}

export function setPrimaryScrollReporter(reporter: ((id: number | null) => void) | null): void {
  primaryScrollReporter = reporter;
  if (reporter !== null) {
    const activeId = getPrimaryScrollId();
    if (activeId !== null) {
      reporter(activeId);
    }
  }
}

export function registerPrimaryScroll(id: number): () => void {
  const token = Symbol('primary-scroll');
  const prevTop = getPrimaryScrollId();
  primaryScrollStack.push({ token, id });
  const nextTop = getPrimaryScrollId();
  if (nextTop !== prevTop) {
    primaryScrollReporter?.(nextTop);
  }

  let removed = false;
  return () => {
    if (removed) return;
    removed = true;
    const prev = getPrimaryScrollId();
    const idx = primaryScrollStack.findIndex((entry) => entry.token === token);
    if (idx !== -1) {
      primaryScrollStack.splice(idx, 1);
    }
    const next = getPrimaryScrollId();
    if (next !== prev) {
      primaryScrollReporter?.(next);
    }
  };
}

function unregisterPrimaryScrollById(id: number): void {
  for (let i = drawerScrollStack.length - 1; i >= 0; i--) {
    if (drawerScrollStack[i]!.id === id) {
      drawerScrollStack.splice(i, 1);
    }
  }
  const prev = getPrimaryScrollId();
  let changed = false;
  for (let i = primaryScrollStack.length - 1; i >= 0; i--) {
    if (primaryScrollStack[i]!.id === id) {
      primaryScrollStack.splice(i, 1);
      changed = true;
    }
  }
  if (!changed) return;
  const next = getPrimaryScrollId();
  if (next !== prev) {
    primaryScrollReporter?.(next);
  }
}

const drawerScrollStack: Array<{ readonly token: symbol; readonly id: number }> = [];

export function getDrawerScrollId(): number | null {
  return drawerScrollStack.length > 0 ? drawerScrollStack[drawerScrollStack.length - 1]!.id : null;
}

export function registerDrawerScroll(id: number): () => void {
  const token = Symbol('drawer-scroll');
  drawerScrollStack.push({ token, id });
  let removed = false;
  return () => {
    if (removed) return;
    removed = true;
    const idx = drawerScrollStack.findIndex((entry) => entry.token === token);
    if (idx !== -1) drawerScrollStack.splice(idx, 1);
  };
}

export function clearDrawerScrolls(): void {
  drawerScrollStack.length = 0;
}

export function clearPrimaryScrolls(): void {
  const prev = getPrimaryScrollId();
  primaryScrollStack.length = 0;
  drawerScrollStack.length = 0;
  if (prev !== null) {
    primaryScrollReporter?.(null);
  }
}

export function scrollObserverCount(): number {
  let count = 0;
  for (const set of scrollStateListeners.values()) {
    count += set.size;
  }
  return count;
}

export function primaryScrollStackDepth(): number {
  return primaryScrollStack.length;
}

export function hostScroll(): LimScrollGlobal | null {
  return g.__lim_scroll ?? null;
}

function buildNativeConfig(config?: ScrollCreateConfig): ScrollCreateConfig | undefined {
  if (config === undefined) return undefined;
  const out: {
    axes?: ScrollAxes;
    overscroll?: ScrollOverscroll;
    physics?: ScrollPhysics;
    node?: NodeHandle;
    autoBounds?: boolean;
    initialOffset?: readonly [number, number];
    pull?: PullOverscrollConfig;
  } = {};
  if (config.axes !== undefined) out.axes = config.axes;
  if (config.overscroll !== undefined) out.overscroll = config.overscroll;
  if (config.physics !== undefined) out.physics = config.physics;
  if (config.node !== undefined) out.node = config.node;
  if (config.autoBounds !== undefined) out.autoBounds = config.autoBounds;
  if (config.initialOffset !== undefined) out.initialOffset = config.initialOffset;
  if (config.pull !== undefined) out.pull = config.pull;
  return out;
}

function clampAxis(value: number, max: number, enabled: boolean): number {
  if (!enabled || !Number.isFinite(value)) return 0;
  return Math.max(0, Math.min(max, value));
}

function trySyncSlot(slot: SlotHandle<'vec2'>, offset: readonly [number, number]): void {
  try {
    engine().setSlot(slot, offset);
  } catch {
    // Engine or slot may already be torn down during shutdown.
  }
}

function trySyncScalarSlot(slot: SlotHandle<'scalar'>, value: number): void {
  try {
    engine().setSlot(slot, value);
  } catch {
    // Engine or slot may already be torn down during shutdown.
  }
}

function trySyncMatrixSlot(slot: SlotHandle<'matrix'>, value: Matrix3): void {
  try {
    engine().setSlot(slot, value);
  } catch {
    // Engine or slot may already be torn down during shutdown.
  }
}

function evalDerivedRamp(
  value: number,
  from: number,
  to: number,
  start: number,
  end: number,
): number {
  const span = end - start;
  const t =
    Math.abs(span) <= 1e-6
      ? value >= end
        ? 1
        : 0
      : Math.max(0, Math.min(1, (value - start) / span));
  return from + (to - from) * t;
}

function readDerivedSourceValue(
  source: ScrollDerivedSource,
  offset: readonly [number, number],
  pullOffset = 0,
  pullProgress = 0,
  maxOffset: readonly [number, number] = [0, 0],
): number {
  switch (source) {
    case 'x':
      return offset[0];
    case 'y':
      return offset[1];
    case 'remainingX':
      return Math.max(0, maxOffset[0] - offset[0]);
    case 'remainingY':
      return Math.max(0, maxOffset[1] - offset[1]);
    case 'pullOffset':
      return pullOffset;
    case 'pullProgress':
      return pullProgress;
  }
}

function evalDerivedTransform(
  spec: ScrollTransformSpec,
  offset: readonly [number, number],
  pullOffset = 0,
  pullProgress = 0,
  maxOffset: readonly [number, number] = [0, 0],
): Matrix3 {
  switch (spec.kind) {
    case 'sticky': {
      const v = spec.axis === 'x' ? offset[0] : offset[1];
      const shift = Math.max(0, v - spec.threshold);
      return spec.axis === 'x' ? [1, 0, shift, 0, 1, 0, 0, 0, 1] : [1, 0, 0, 0, 1, shift, 0, 0, 1];
    }
    case 'translate': {
      const v = readDerivedSourceValue(spec.source, offset, pullOffset, pullProgress, maxOffset);
      const shift = v * (spec.factor ?? 1) + (spec.offset ?? 0);
      return spec.axis === 'x' ? [1, 0, shift, 0, 1, 0, 0, 0, 1] : [1, 0, 0, 0, 1, shift, 0, 0, 1];
    }
    case 'scale': {
      const v = readDerivedSourceValue(spec.source, offset, pullOffset, pullProgress, maxOffset);
      const s = evalDerivedRamp(v, spec.from, spec.to, spec.start, spec.end);
      const px = spec.pivot?.[0] ?? 0;
      const py = spec.pivot?.[1] ?? 0;
      return [s, 0, px * (1 - s), 0, s, py * (1 - s), 0, 0, 1];
    }
    case 'rotate': {
      const v = readDerivedSourceValue(spec.source, offset, pullOffset, pullProgress, maxOffset);
      const deg = evalDerivedRamp(v, spec.fromDeg, spec.toDeg, spec.start, spec.end);
      const rad = (deg * Math.PI) / 180;
      const c = Math.cos(rad);
      const s = Math.sin(rad);
      const px = spec.pivot?.[0] ?? 0;
      const py = spec.pivot?.[1] ?? 0;
      return [c, -s, px * (1 - c) + py * s, s, c, py * (1 - c) - px * s, 0, 0, 1];
    }
  }
}

export function createScrollController(
  scope: Scope,
  slot: SlotHandle<'vec2'>,
  config?: ScrollCreateConfig,
): ScrollControllerHandle {
  const api = hostScroll();

  if (api !== null) {
    const rawId = api.create(slot, buildNativeConfig(config));
    const hasNativeEvents = typeof api.subscribe === 'function';
    let destroyed = false;
    let lastOffset: readonly [number, number] = config?.initialOffset
      ? [config.initialOffset[0], config.initialOffset[1]]
      : [0, 0];
    let lastTargetOffset: readonly [number, number] = lastOffset;
    let lastViewport: readonly [number, number] = [0, 0];
    let lastContent: readonly [number, number] = [0, 0];
    let lastMaxOffset: readonly [number, number] = [0, 0];
    let lastActive = false;
    let lastDragging = false;
    let lastAnimating = false;

    nativeEventSinks.set(rawId, (ev) => {
      if (destroyed) return;
      lastOffset = [ev.offset[0], ev.offset[1]];
      lastTargetOffset = [ev.targetOffset[0], ev.targetOffset[1]];
      if (ev.viewport[0] > 0 || ev.viewport[1] > 0 || ev.reason === 'bounds') {
        lastViewport = [ev.viewport[0], ev.viewport[1]];
      }
      if (ev.content[0] > 0 || ev.content[1] > 0 || ev.reason === 'bounds') {
        lastContent = [ev.content[0], ev.content[1]];
        lastMaxOffset = [ev.maxOffset[0], ev.maxOffset[1]];
      }
      lastActive = ev.active;
      lastDragging = ev.reason === 'drag' ? ev.active : ev.settled ? false : lastDragging;
      lastAnimating = ev.reason === 'animation' ? ev.active : ev.settled ? false : lastAnimating;
    });

    const emitLegacyEvent = (
      reason: ScrollChangeReason,
      offset: readonly [number, number],
      targetOffset: readonly [number, number],
    ): void => {
      dispatchScrollStateEvents([
        {
          id: rawId,
          offset: [offset[0], offset[1]],
          targetOffset: [targetOffset[0], targetOffset[1]],
          viewport: lastViewport,
          content: lastContent,
          maxOffset: lastMaxOffset,
          reason,
          active: false,
          settled: true,
        },
      ]);
    };

    const handle: ScrollControllerHandle = {
      get id(): number | null {
        return destroyed ? null : rawId;
      },
      setBounds(viewport, content) {
        if (destroyed) return;
        api.setBounds(rawId, viewport, content);
        lastViewport = [sanitizeNonNegative(viewport[0]), sanitizeNonNegative(viewport[1])];
        lastContent = [sanitizeNonNegative(content[0]), sanitizeNonNegative(content[1])];
        lastMaxOffset = [
          Math.max(0, lastContent[0] - lastViewport[0]),
          Math.max(0, lastContent[1] - lastViewport[1]),
        ];
        if (!hasNativeEvents) {
          const cur = api.offset(rawId);
          const next: readonly [number, number] = [cur[0], cur[1]];
          emitLegacyEvent('bounds', next, next);
        }
      },
      scrollTo(offset) {
        if (destroyed) return;
        api.scrollTo(rawId, offset);
        if (!hasNativeEvents) {
          const cur = api.offset(rawId);
          const next: readonly [number, number] = [cur[0], cur[1]];
          emitLegacyEvent('jump', next, next);
        }
      },
      animateTo(target, stiffness, damping) {
        if (destroyed) return;
        if (hasNativeEvents) {
          // Real native mode: never fabricate a terminal event; wait for native frames.
          api.animateTo(rawId, target, stiffness, damping);
          return;
        }
        const before = api.offset(rawId);
        api.animateTo(rawId, target, stiffness, damping);
        const after = api.offset(rawId);
        const movedInMock = after[0] !== before[0] || after[1] !== before[1];
        const snappedToTarget =
          after[0] === target[0] &&
          after[1] === target[1] &&
          (after[0] !== lastOffset[0] || after[1] !== lastOffset[1]);
        if (movedInMock || snappedToTarget) {
          emitLegacyEvent('animation', [after[0], after[1]], [target[0], target[1]]);
        }
      },
      cancel() {
        if (destroyed) return;
        api.cancel(rawId);
        if (!hasNativeEvents) {
          const cur = api.offset(rawId);
          if (cur[0] !== lastOffset[0] || cur[1] !== lastOffset[1]) {
            const next: readonly [number, number] = [cur[0], cur[1]];
            emitLegacyEvent('jump', next, next);
          }
        }
      },
      offset(): readonly [number, number] {
        if (destroyed) return lastOffset;
        const cur = api.offset(rawId);
        lastOffset = [cur[0], cur[1]];
        return lastOffset;
      },
      subscribe(listener, threshold): () => void {
        if (destroyed) return () => {};
        const normalized = sanitizeThreshold(threshold, 0);
        const remove = addScrollStateListener(rawId, listener, normalized);
        api.subscribe?.(rawId, minListenerThreshold(rawId, normalized));
        let active = true;
        return () => {
          if (!active) return;
          active = false;
          remove();
          if (!destroyed) {
            if (!scrollStateListeners.has(rawId)) {
              api.unsubscribe?.(rawId);
            } else {
              api.setEventThreshold?.(rawId, minListenerThreshold(rawId, 0));
            }
          }
        };
      },
      setEventThreshold(threshold) {
        if (destroyed) return;
        api.setEventThreshold?.(rawId, sanitizeThreshold(threshold, 0));
      },
      state(): ScrollStateSnapshot {
        if (!destroyed && typeof api.state === 'function') {
          const snap = api.state(rawId);
          lastOffset = [snap.offset[0], snap.offset[1]];
          lastTargetOffset = [snap.targetOffset[0], snap.targetOffset[1]];
          lastViewport = [snap.viewport[0], snap.viewport[1]];
          lastContent = [snap.content[0], snap.content[1]];
          lastMaxOffset = [snap.maxOffset[0], snap.maxOffset[1]];
          lastActive = snap.active;
          lastDragging = snap.dragging;
          lastAnimating = snap.animating;
          return {
            offset: lastOffset,
            targetOffset: lastTargetOffset,
            viewport: lastViewport,
            content: lastContent,
            maxOffset: lastMaxOffset,
            active: lastActive,
            dragging: lastDragging,
            animating: lastAnimating,
          };
        }
        if (!destroyed) {
          const cur = api.offset(rawId);
          lastOffset = [cur[0], cur[1]];
        }
        return {
          offset: lastOffset,
          targetOffset: lastTargetOffset,
          viewport: lastViewport,
          content: lastContent,
          maxOffset: lastMaxOffset,
          active: lastActive,
          dragging: lastDragging,
          animating: lastAnimating,
        };
      },
      setPullEnabled(enabled) {
        if (destroyed) return;
        api.setPullEnabled?.(rawId, enabled);
      },
      resetPull() {
        if (destroyed) return;
        api.resetPull?.(rawId);
      },
      bindStickyTransform(targetSlot, axis, threshold) {
        if (destroyed || typeof api.bindStickyTransform !== 'function') {
          let curThreshold = threshold;
          const sync = () =>
            trySyncMatrixSlot(
              targetSlot,
              evalDerivedTransform({ kind: 'sticky', axis, threshold: curThreshold }, lastOffset),
            );
          sync();
          return {
            update(nextThreshold) {
              curThreshold = nextThreshold;
              sync();
            },
            dispose() {},
          };
        }
        const bid = api.bindStickyTransform(rawId, targetSlot, axis, threshold);
        let active = true;
        return {
          update(nextThreshold) {
            if (!active || destroyed) return;
            api.updateStickyTransform?.(rawId, bid, nextThreshold);
          },
          dispose() {
            if (!active) return;
            if (!destroyed) {
              api.unbindDerived?.(rawId, bid);
            }
            active = false;
          },
        };
      },
      bindScrollRamp(targetSlot, source, from, to, start, end) {
        if (destroyed || typeof api.bindScrollRamp !== 'function') {
          let cur = { from, to, start, end };
          const sync = () =>
            trySyncScalarSlot(
              targetSlot,
              evalDerivedRamp(
                readDerivedSourceValue(source, lastOffset, 0, 0, lastMaxOffset),
                cur.from,
                cur.to,
                cur.start,
                cur.end,
              ),
            );
          sync();
          return {
            update(nextFrom, nextTo, nextStart, nextEnd) {
              cur = { from: nextFrom, to: nextTo, start: nextStart, end: nextEnd };
              sync();
            },
            dispose() {},
          };
        }
        const bid = api.bindScrollRamp(rawId, targetSlot, source, from, to, start, end);
        let active = true;
        return {
          update(nextFrom, nextTo, nextStart, nextEnd) {
            if (!active || destroyed) return;
            api.updateScrollRamp?.(rawId, bid, nextFrom, nextTo, nextStart, nextEnd);
          },
          dispose() {
            if (!active) return;
            if (!destroyed) {
              api.unbindDerived?.(rawId, bid);
            }
            active = false;
          },
        };
      },
      bindScrollTransform(targetSlot, spec) {
        if (destroyed || typeof api.bindScrollTransform !== 'function') {
          trySyncMatrixSlot(
            targetSlot,
            evalDerivedTransform(spec, lastOffset, 0, 0, lastMaxOffset),
          );
          return { dispose() {} };
        }
        const bid = api.bindScrollTransform(rawId, targetSlot, spec);
        let active = true;
        return {
          dispose() {
            if (!active) return;
            if (!destroyed) {
              api.unbindDerived?.(rawId, bid);
            }
            active = false;
          },
        };
      },
      destroy() {
        if (destroyed) return;
        // Destroy native controller first; only mark destroyed and drop local state after success.
        if (scrollStateListeners.has(rawId)) {
          api.unsubscribe?.(rawId);
        }
        api.destroy(rawId);
        destroyed = true;
        scrollStateListeners.delete(rawId);
        nativeEventSinks.delete(rawId);
        nativeSnapshots.delete(rawId);
        unregisterPrimaryScrollById(rawId);
      },
    };

    scope.onCleanup(() => {
      handle.destroy();
    });
    return handle;
  }

  // Graceful in-memory fallback when `__lim_scroll` is not installed.
  const axes: ScrollAxes = config?.axes ?? 'vertical';
  const allowX = axes === 'horizontal' || axes === 'both';
  const allowY = axes === 'vertical' || axes === 'both';
  const fallbackListeners = new Set<ScrollStateListener>();
  const fallbackDerivedSyncs = new Set<() => void>();
  let destroyed = false;
  let hasBounds = false;
  let pendingRestore = config?.initialOffset !== undefined;
  let pullEnabled = config?.pull !== undefined ? (config.pull.enabled ?? true) : false;
  let viewportSize: readonly [number, number] = [0, 0];
  let contentSize: readonly [number, number] = [0, 0];
  let maxX = Number.POSITIVE_INFINITY;
  let maxY = Number.POSITIVE_INFINITY;
  let curOffset: readonly [number, number] = config?.initialOffset
    ? [
        allowX && Number.isFinite(config.initialOffset[0])
          ? Math.max(0, config.initialOffset[0])
          : 0,
        allowY && Number.isFinite(config.initialOffset[1])
          ? Math.max(0, config.initialOffset[1])
          : 0,
      ]
    : [0, 0];

  if (config?.initialOffset !== undefined) {
    trySyncSlot(slot, curOffset);
  }

  const syncAllFallbackDerived = (): void => {
    for (const fn of fallbackDerivedSyncs) {
      fn();
    }
  };

  const resolveTarget = (target: readonly [number, number]): readonly [number, number] => {
    const x = hasBounds
      ? clampAxis(target[0], maxX, allowX)
      : allowX && Number.isFinite(target[0])
        ? Math.max(0, target[0])
        : 0;
    const y = hasBounds
      ? clampAxis(target[1], maxY, allowY)
      : allowY && Number.isFinite(target[1])
        ? Math.max(0, target[1])
        : 0;
    return [x, y];
  };

  const currentMaxOffset = (): readonly [number, number] =>
    hasBounds ? [allowX ? maxX : 0, allowY ? maxY : 0] : [0, 0];

  const emitFallbackEvent = (reason: ScrollChangeReason): void => {
    if (fallbackListeners.size === 0) return;
    const maxOffset = currentMaxOffset();
    const event: ScrollStateEvent = {
      id: 0,
      offset: [curOffset[0], curOffset[1]],
      targetOffset: [curOffset[0], curOffset[1]],
      viewport: [viewportSize[0], viewportSize[1]],
      content: [contentSize[0], contentSize[1]],
      maxOffset,
      reason,
      active: false,
      settled: true,
    };
    const snapshot = Array.from(fallbackListeners);
    for (let i = 0; i < snapshot.length; i++) {
      snapshot[i]!(event);
    }
  };

  const handle: ScrollControllerHandle = {
    get id(): number | null {
      return null;
    },
    setBounds(viewport, content) {
      if (destroyed) return;
      const isInitialRestore = !hasBounds && pendingRestore;
      pendingRestore = false;
      hasBounds = true;
      viewportSize = [sanitizeNonNegative(viewport[0]), sanitizeNonNegative(viewport[1])];
      contentSize = [sanitizeNonNegative(content[0]), sanitizeNonNegative(content[1])];
      maxX = Math.max(0, contentSize[0] - viewportSize[0]);
      maxY = Math.max(0, contentSize[1] - viewportSize[1]);
      curOffset = resolveTarget(curOffset);
      trySyncSlot(slot, curOffset);
      syncAllFallbackDerived();
      emitFallbackEvent(isInitialRestore ? 'restore' : 'bounds');
    },
    scrollTo(offset) {
      if (destroyed) return;
      pendingRestore = false;
      curOffset = resolveTarget(offset);
      trySyncSlot(slot, curOffset);
      syncAllFallbackDerived();
      emitFallbackEvent('jump');
    },
    animateTo(target, _stiffness, _damping) {
      if (destroyed) return;
      pendingRestore = false;
      curOffset = resolveTarget(target);
      trySyncSlot(slot, curOffset);
      syncAllFallbackDerived();
      emitFallbackEvent('animation');
    },
    cancel() {
      if (destroyed) return;
      curOffset = resolveTarget(curOffset);
      trySyncSlot(slot, curOffset);
      syncAllFallbackDerived();
      emitFallbackEvent('jump');
    },
    offset(): readonly [number, number] {
      return curOffset;
    },
    subscribe(listener): () => void {
      if (destroyed) return () => {};
      fallbackListeners.add(listener);
      let active = true;
      return () => {
        if (!active) return;
        active = false;
        fallbackListeners.delete(listener);
      };
    },
    setEventThreshold() {
      // Fallback emits synchronously on programmatic operations.
    },
    state(): ScrollStateSnapshot {
      return {
        offset: [curOffset[0], curOffset[1]],
        targetOffset: [curOffset[0], curOffset[1]],
        viewport: [viewportSize[0], viewportSize[1]],
        content: [contentSize[0], contentSize[1]],
        maxOffset: currentMaxOffset(),
        active: false,
        dragging: false,
        animating: false,
        pullActive: false,
        pullArmed: false,
        pullOffset: 0,
        pullEnabled,
      };
    },
    setPullEnabled(enabled) {
      if (destroyed) return;
      pullEnabled = enabled && config?.pull !== undefined;
      if (!pullEnabled && config?.pull !== undefined) {
        trySyncScalarSlot(config.pull.offsetSlot, 0);
        trySyncScalarSlot(config.pull.progressSlot, 0);
        trySyncScalarSlot(config.pull.armedSlot, 0);
      }
    },
    resetPull() {
      if (destroyed || config?.pull === undefined) return;
      trySyncScalarSlot(config.pull.offsetSlot, 0);
      trySyncScalarSlot(config.pull.progressSlot, 0);
      trySyncScalarSlot(config.pull.armedSlot, 0);
    },
    bindStickyTransform(targetSlot, axis, threshold) {
      let curThreshold = threshold;
      const sync = () =>
        trySyncMatrixSlot(
          targetSlot,
          evalDerivedTransform({ kind: 'sticky', axis, threshold: curThreshold }, curOffset),
        );
      if (!destroyed) {
        fallbackDerivedSyncs.add(sync);
        sync();
      }
      return {
        update(nextThreshold) {
          curThreshold = nextThreshold;
          if (!destroyed) sync();
        },
        dispose() {
          fallbackDerivedSyncs.delete(sync);
        },
      };
    },
    bindScrollRamp(targetSlot, source, from, to, start, end) {
      let cur = { from, to, start, end };
      const sync = () =>
        trySyncScalarSlot(
          targetSlot,
          evalDerivedRamp(
            readDerivedSourceValue(source, curOffset, 0, 0, currentMaxOffset()),
            cur.from,
            cur.to,
            cur.start,
            cur.end,
          ),
        );
      if (!destroyed) {
        fallbackDerivedSyncs.add(sync);
        sync();
      }
      return {
        update(nextFrom, nextTo, nextStart, nextEnd) {
          cur = { from: nextFrom, to: nextTo, start: nextStart, end: nextEnd };
          if (!destroyed) sync();
        },
        dispose() {
          fallbackDerivedSyncs.delete(sync);
        },
      };
    },
    bindScrollTransform(targetSlot, spec) {
      const sync = () =>
        trySyncMatrixSlot(
          targetSlot,
          evalDerivedTransform(spec, curOffset, 0, 0, currentMaxOffset()),
        );
      if (!destroyed) {
        fallbackDerivedSyncs.add(sync);
        sync();
      }
      return {
        dispose() {
          fallbackDerivedSyncs.delete(sync);
        },
      };
    },
    destroy() {
      if (destroyed) return;
      destroyed = true;
      fallbackListeners.clear();
      fallbackDerivedSyncs.clear();
    },
  };

  scope.onCleanup(() => {
    handle.destroy();
  });
  return handle;
}
