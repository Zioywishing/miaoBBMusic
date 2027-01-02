/** Batch layout and world measurements after presentation, before rasterization. */
import { batch, flushAll } from '@lim/signals-runtime';
import { engine, type NodeHandle } from '@lim/ui-core';

export interface MeasuredBox {
  readonly width: number;
  readonly height: number;
}

export interface WorldRectSample extends MeasuredBox {
  readonly x: number;
  readonly y: number;
  readonly epoch: number;
}

type MeasureCallback = (box: MeasuredBox) => void;
type Observation =
  | { handle: NodeHandle; world: false; callback: MeasureCallback }
  | { handle: NodeHandle; world: true; callback: (box: WorldRectSample) => void };

const observers = new Set<Observation>();
let dirty = false;
let epoch = 0;

function observe(entry: Observation): () => void {
  observers.add(entry);
  dirty = true;
  return () => {
    observers.delete(entry);
  };
}

export function observeNodeLayout(handle: NodeHandle, onBox: MeasureCallback): () => void {
  const stop = observe({ handle, world: false, callback: onBox });
  const eng = engine();
  if (eng.containsNode(handle)) {
    const rect = eng.layout(handle);
    if (rect.width > 0 && rect.height > 0) onBox({ width: rect.width, height: rect.height });
  }
  return stop;
}

/** World samples are copied in one spatial scope. A local box is never a world fallback. */
export function observeWorldRect(
  handle: NodeHandle,
  onRect: (sample: WorldRectSample) => void,
): () => void {
  return observe({ handle, world: true, callback: onRect });
}

export function markObservedLayoutsDirty(): void {
  if (observers.size > 0) dirty = true;
}

export function syncObservedLayouts(viewport: number, force = false): boolean {
  if (observers.size === 0 || (!dirty && !force)) return false;
  dirty = false;
  const current = ++epoch;
  const snapshots: Array<readonly [Observation, WorldRectSample]> = [];
  const eng = engine();
  eng.withSpatial(viewport, (spatial) => {
    for (const entry of observers) {
      const { handle, world } = entry;
      if (!eng.containsNode(handle) || (world && !spatial.contains(handle))) continue;
      const { x, y, width, height } = world ? spatial.worldRect(handle) : eng.layout(handle);
      if (width > 0 && height > 0 && Number.isFinite(x + y + width + height)) {
        snapshots.push([entry, { x, y, width, height, epoch: current }]);
      }
    }
  });
  if (snapshots.length === 0) return false;
  batch(() => {
    for (const [entry, sample] of snapshots) {
      if (!observers.has(entry) || !eng.containsNode(entry.handle)) continue;
      if (entry.world) entry.callback(sample);
      else entry.callback({ width: sample.width, height: sample.height });
    }
  });
  flushAll();
  return true;
}

export function observedLayoutCount(): number {
  return observers.size;
}
