/**
 * Pure numeric, collection, and page-frame utilities shared across components and pages.
 *
 * Strictly zero store/feature/layout/page/router imports.
 */

import { edgeMargin } from '../theme/tokens';

export interface PageFrame {
  readonly x: number;
  readonly y: number;
  readonly width: number;
  readonly height: number;
  readonly top: number;
  readonly bottom: number;
}

export interface PageFrameAddress {
  readonly snapshot?: { readonly frame?: PageFrame | undefined } | null | undefined;
  readonly w: number;
  readonly h: number;
  readonly top: number;
  readonly bottom: number;
  readonly mini: number;
  readonly safeLeft?: number | undefined;
  readonly safeRight?: number | undefined;
}

/** Clamps `value` to `[min, max]`, returning `min` when `value` is `NaN`. */
export function clamp(value: number, min: number, max: number): number {
  if (Number.isNaN(value)) return min;
  if (value < min) return min;
  if (value > max) return max;
  return value;
}

/** Clamps `value` to `[0, 1]`, returning `0` when `value` is `NaN`. */
export function clamp01(value: number): number {
  return clamp(value, 0, 1);
}

/** Quantizes a logical dp measurement to 1/64 dp precision matching `Favorites/view.ts` and Taffy. */
export function quantizeDp(value: number): number {
  if (!Number.isFinite(value)) return 0;
  return Math.trunc(value * 64) / 64;
}

/** Returns `value` clamped to `>= 0`, or `fallback` (default `0`) when undefined or non-finite. */
export function sanitizeNonNegative(value: number | undefined, fallback = 0): number {
  if (value === undefined || !Number.isFinite(value)) return fallback;
  return Math.max(0, value);
}

/** Returns a non-negative integer count, defaulting to `0` for undefined or non-finite inputs. */
export function sanitizeCount(value: number | undefined): number {
  if (value === undefined || !Number.isFinite(value)) return 0;
  return Math.max(0, Math.floor(value));
}

/** Shallow value equality check for two string arrays. */
export function sameStringList(a: readonly string[], b: readonly string[]): boolean {
  if (a === b) return true;
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i++) {
    if (a[i] !== b[i]) return false;
  }
  return true;
}

/** Element-wise equality check for two arrays using a custom comparator. */
export function sameArrayBy<T>(
  a: readonly T[],
  b: readonly T[],
  eq: (left: T, right: T) => boolean,
): boolean {
  if (a === b) return true;
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i++) {
    if (!eq(a[i] as T, b[i] as T)) return false;
  }
  return true;
}

/** Splits a flat array into fixed-column row slices. */
export function chunkIntoRows<T>(items: readonly T[], columns: number): readonly (readonly T[])[] {
  if (items.length === 0) return [];
  const cols = Number.isFinite(columns) ? Math.max(1, Math.floor(columns)) : 1;
  const rows: (readonly T[])[] = [];
  for (let start = 0; start < items.length; start += cols) {
    rows.push(items.slice(start, start + cols));
  }
  return rows;
}

/** Reads the host-computed page frame from a snapshot or derives a safe fallback frame. */
export function readPageFrame(address: PageFrameAddress): PageFrame {
  const f = address.snapshot?.frame;
  if (f !== undefined) {
    return {
      x: f.x,
      y: f.y,
      width: f.width,
      height: f.height,
      top: f.top,
      bottom: f.bottom,
    };
  }
  const margin = edgeMargin(address.w);
  const left = margin + sanitizeNonNegative(address.safeLeft);
  const right = margin + sanitizeNonNegative(address.safeRight);
  const y = sanitizeNonNegative(address.top);
  return {
    x: left,
    y,
    width: Math.max(1, sanitizeNonNegative(address.w) - left - right),
    height: Math.max(1, sanitizeNonNegative(address.h) - y),
    top: y,
    bottom: sanitizeNonNegative(address.bottom) + sanitizeNonNegative(address.mini),
  };
}
