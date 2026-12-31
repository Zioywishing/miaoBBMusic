/**
 * Shared post-layout measurement bridge for auto-sized rounded primitives (`Button`,
 * `Card`, `Badge`, `Chip`, `Tabs`, `SegmentedControl`, `TextInput`, `VideoCard`).
 *
 * LIM's `NodeShape::SelfBox` has square corners while `NodeShape::RRect` needs the
 * resolved Taffy box `[0, 0, width, height]`. During `onMountNode`, Taffy has not
 * yet run, so `engine().layout(handle)` returns `0x0`. Components register their
 * mounted handles here; `App.ts` performs one batched `engine().withSpatial(...)`
 * read after `present()` / frame changes (zero work on steady-state animation ticks)
 * and commits size updates in a single `batch` + `flushAll` before rasterization.
 */

import { batch, flushAll } from '@lim/signals-runtime';
import { engine, type NodeHandle } from '@lim/ui-core';

export interface MeasuredBox {
  readonly width: number;
  readonly height: number;
}

type MeasureCallback = (box: MeasuredBox) => void;

const observers = new Map<NodeHandle, MeasureCallback>();
let dirty = false;

export function observeNodeLayout(handle: NodeHandle, onBox: MeasureCallback): () => void {
  observers.set(handle, onBox);
  dirty = true;
  try {
    const rect = engine().layout(handle);
    if (rect.width > 0 && rect.height > 0) {
      onBox({ width: rect.width, height: rect.height });
    }
  } catch {
    // Node may not be laid out yet.
  }
  return () => {
    if (observers.get(handle) === onBox) {
      observers.delete(handle);
    }
  };
}

export function markObservedLayoutsDirty(): void {
  if (observers.size > 0) {
    dirty = true;
  }
}

export function syncObservedLayouts(viewport: number, force = false): boolean {
  if (observers.size === 0 || (!dirty && !force)) {
    return false;
  }
  dirty = false;
  const entries = Array.from(observers.entries());
  const snapshots: Array<readonly [MeasureCallback, number, number]> = [];
  engine().withSpatial(viewport, () => {
    const eng = engine();
    for (let i = 0; i < entries.length; i++) {
      const [handle, cb] = entries[i]!;
      if (!eng.containsNode(handle)) continue;
      const rect = eng.layout(handle);
      if (rect.width > 0 && rect.height > 0) {
        snapshots.push([cb, rect.width, rect.height]);
      }
    }
  });
  if (snapshots.length === 0) {
    return false;
  }
  batch(() => {
    for (let i = 0; i < snapshots.length; i++) {
      const [cb, width, height] = snapshots[i]!;
      cb({ width, height });
    }
  });
  flushAll();
  return true;
}

export function observedLayoutCount(): number {
  return observers.size;
}
