/**
 * Pure window-to-stage local safe-area projection shared by `VideoDetail` and `Live`.
 *
 * Computes the portion of each window edge safe-area inset that actually overlaps the
 * given `stageRect`, clamped to `[0, stageWidth]` / `[0, stageHeight]`.
 */

import type { WindowSafeInsets } from '../../contracts/window';

export interface StageRect {
  readonly x: number;
  readonly y: number;
  readonly width: number;
  readonly height: number;
}

function sanitizeCoord(value: number): number {
  return Number.isFinite(value) ? value : 0;
}

function sanitizeNonNegative(value: number): number {
  return Number.isFinite(value) && value > 0 ? value : 0;
}

function clamp(value: number, min: number, max: number): number {
  if (!Number.isFinite(value)) return min;
  if (value < min) return min;
  if (value > max) return max;
  return value;
}

export function computeLocalStageSafeArea(
  stageRect: StageRect,
  windowWidth: number,
  windowHeight: number,
  windowSafe: WindowSafeInsets,
): WindowSafeInsets {
  const sx = sanitizeCoord(stageRect.x);
  const sy = sanitizeCoord(stageRect.y);
  const sw = sanitizeNonNegative(stageRect.width);
  const sh = sanitizeNonNegative(stageRect.height);
  const ww = sanitizeNonNegative(windowWidth);
  const wh = sanitizeNonNegative(windowHeight);

  const safeTop = sanitizeNonNegative(windowSafe.top);
  const safeRight = sanitizeNonNegative(windowSafe.right);
  const safeBottom = sanitizeNonNegative(windowSafe.bottom);
  const safeLeft = sanitizeNonNegative(windowSafe.left);

  return {
    top: clamp(safeTop - sy, 0, sh),
    left: clamp(safeLeft - sx, 0, sw),
    bottom: clamp(sy + sh - (wh - safeBottom), 0, sh),
    right: clamp(sx + sw - (ww - safeRight), 0, sw),
  };
}
