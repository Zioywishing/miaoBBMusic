/**
 * Shared viewport-space anchor measurement helper (`measureAnchor`).
 *
 * Replaces duplicated `engine().withSpatial(...)` + `layout(...)` + pointer fallback code
 * across cards and pages with a single read-only spatial query utility.
 */

import { engine } from '@lim/ui-core';
import type { NodeHandle } from '@lim/ui-core';
import type { PointerDetail } from '@lim/signals-widgets';
import type { AnchorBoxTuple } from './uiIntents';

export interface AnchorRect {
  readonly x: number;
  readonly y: number;
  readonly width: number;
  readonly height: number;
}

export interface MeasureAnchorOptions {
  readonly fallbackWidth?: number | undefined;
  readonly fallbackHeight?: number | undefined;
  readonly pointerWidth?: number | undefined;
  readonly pointerHeight?: number | undefined;
}

function sanitizeDim(value: number | undefined, defaultValue: number): number {
  if (value === undefined || !Number.isFinite(value) || value < 0) {
    return defaultValue;
  }
  return value;
}

/**
 * Resolves a node's world-space anchor rectangle `[x, y, width, height]` via `withSpatial`,
 * falling back to `engine().layout(handle)`, pointer viewport position, and explicit defaults.
 */
export function measureAnchorRect(
  handle: NodeHandle | null,
  pointer?: PointerDetail | null,
  opts?: MeasureAnchorOptions,
): AnchorRect {
  if (handle !== null) {
    const eng = engine();
    try {
      const vp = eng.nodeViewport(handle);
      const world = eng.withSpatial(vp, (snap) =>
        snap.contains(handle) ? snap.worldRect(handle) : null,
      );
      if (world !== null && (world.width > 0 || world.height > 0)) {
        return {
          x: world.x,
          y: world.y,
          width: world.width,
          height: world.height,
        };
      }
    } catch {
      // Fallback below when spatial snapshot is unavailable.
    }
    try {
      const rect = eng.layout(handle);
      if (rect.width > 0 || rect.height > 0) {
        return {
          x: rect.x,
          y: rect.y,
          width: rect.width,
          height: rect.height,
        };
      }
    } catch {
      // Fallback to pointer coordinates below.
    }
  }

  if (pointer?.viewportPos !== undefined) {
    return {
      x: pointer.viewportPos[0],
      y: pointer.viewportPos[1],
      width: sanitizeDim(opts?.pointerWidth, 1),
      height: sanitizeDim(opts?.pointerHeight, 1),
    };
  }

  return {
    x: 0,
    y: 0,
    width: sanitizeDim(opts?.fallbackWidth, 0),
    height: sanitizeDim(opts?.fallbackHeight, 0),
  };
}

/**
 * Tuple convenience wrapper returning `[x, y, width, height]` for typed UI intent anchors.
 */
export function measureAnchorBox(
  handle: NodeHandle | null,
  pointer?: PointerDetail | null,
  opts?: MeasureAnchorOptions,
): AnchorBoxTuple {
  const rect = measureAnchorRect(handle, pointer, opts);
  return [rect.x, rect.y, rect.width, rect.height];
}
