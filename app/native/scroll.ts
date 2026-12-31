/**
 * Native scroll controller wrapper over `globalThis.__lim_scroll` (`lim-scroll-rquickjs`).
 *
 * Gracefully degrades to an in-memory mock controller when `__lim_scroll` is absent
 * (e.g. headless unit tests), guarantees idempotent destruction, and automatically binds
 * teardown to the owning `Scope`.
 */

import { engine } from '@lim/ui-core';
import type { NodeHandle, SlotHandle } from '@lim/ui-core';
import type { Scope } from '@lim/signals-runtime';

export type ScrollAxes = 'vertical' | 'horizontal' | 'both';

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
}

export interface ScrollControllerHandle {
  readonly id: number | null;
  setBounds(viewport: readonly [number, number], content: readonly [number, number]): void;
  scrollTo(offset: readonly [number, number]): void;
  animateTo(target: readonly [number, number], stiffness: number, damping: number): void;
  cancel(): void;
  offset(): readonly [number, number];
  destroy(): void;
}

interface ScrollGlobalScope {
  __lim_scroll?: LimScrollGlobal | undefined;
}

const g = globalThis as unknown as ScrollGlobalScope;

const scrollOffsetObservers = new Map<number, (offsetY: number) => void>();

export function registerScrollOffsetObserver(
  id: number,
  onOffsetY: (offsetY: number) => void,
): () => void {
  scrollOffsetObservers.set(id, onOffsetY);
  return () => {
    if (scrollOffsetObservers.get(id) === onOffsetY) {
      scrollOffsetObservers.delete(id);
    }
  };
}

export function notifyScrollOffsets(updates: readonly (readonly [number, number])[]): void {
  for (let i = 0; i < updates.length; i++) {
    const entry = updates[i];
    if (!entry) continue;
    const cb = scrollOffsetObservers.get(entry[0]);
    if (cb !== undefined) {
      cb(entry[1]);
    }
  }
}

export function clearScrollOffsetObservers(): void {
  scrollOffsetObservers.clear();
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
  } = {};
  if (config.axes !== undefined) out.axes = config.axes;
  if (config.overscroll !== undefined) out.overscroll = config.overscroll;
  if (config.physics !== undefined) out.physics = config.physics;
  if (config.node !== undefined) out.node = config.node;
  if (config.autoBounds !== undefined) out.autoBounds = config.autoBounds;
  if (config.initialOffset !== undefined) out.initialOffset = config.initialOffset;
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

export function createScrollController(
  scope: Scope,
  slot: SlotHandle<'vec2'>,
  config?: ScrollCreateConfig,
): ScrollControllerHandle {
  const api = hostScroll();

  if (api !== null) {
    const rawId = api.create(slot, buildNativeConfig(config));
    let destroyed = false;
    let lastOffset: readonly [number, number] = config?.initialOffset
      ? [config.initialOffset[0], config.initialOffset[1]]
      : [0, 0];

    const handle: ScrollControllerHandle = {
      get id(): number | null {
        return destroyed ? null : rawId;
      },
      setBounds(viewport, content) {
        if (destroyed) return;
        api.setBounds(rawId, viewport, content);
      },
      scrollTo(offset) {
        if (destroyed) return;
        api.scrollTo(rawId, offset);
      },
      animateTo(target, stiffness, damping) {
        if (destroyed) return;
        api.animateTo(rawId, target, stiffness, damping);
      },
      cancel() {
        if (destroyed) return;
        api.cancel(rawId);
      },
      offset(): readonly [number, number] {
        if (destroyed) return lastOffset;
        const cur = api.offset(rawId);
        lastOffset = [cur[0], cur[1]];
        return lastOffset;
      },
      destroy() {
        if (destroyed) return;
        destroyed = true;
        api.destroy(rawId);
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
  let destroyed = false;
  let hasBounds = false;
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

  const handle: ScrollControllerHandle = {
    get id(): number | null {
      return null;
    },
    setBounds(viewport, content) {
      if (destroyed) return;
      hasBounds = true;
      maxX = Math.max(0, content[0] - viewport[0]);
      maxY = Math.max(0, content[1] - viewport[1]);
      curOffset = resolveTarget(curOffset);
      trySyncSlot(slot, curOffset);
    },
    scrollTo(offset) {
      if (destroyed) return;
      curOffset = resolveTarget(offset);
      trySyncSlot(slot, curOffset);
    },
    animateTo(target, _stiffness, _damping) {
      if (destroyed) return;
      curOffset = resolveTarget(target);
      trySyncSlot(slot, curOffset);
    },
    cancel() {
      if (destroyed) return;
      curOffset = resolveTarget(curOffset);
      trySyncSlot(slot, curOffset);
    },
    offset(): readonly [number, number] {
      return curOffset;
    },
    destroy() {
      destroyed = true;
    },
  };

  scope.onCleanup(() => {
    handle.destroy();
  });
  return handle;
}
