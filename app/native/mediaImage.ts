/**
 * Native media image pipeline contract over `globalThis.__lim_media_image`
 * plus the pure-TS `CoverOverlayDecorSpec` registry shared by static cover cards
 * and `<CoverTransitionOverlay>` (zero Rust `CoverDecor` layout/draw round-trip).
 */

import { signal, untrack, watch, type Accessor, type Scope } from '@lim/signals-runtime';
import type {
  NodeHandle,
  ReactivePaintHandle,
  ReactivePictureHandle,
  SlotHandle,
} from '@lim/ui-core';

import { DURATION } from '../theme/motion';

export interface ImageRevealSpec {
  readonly durationMs: number;
  readonly curve: readonly [number, number, number, number];
}

// Quadratic ease-out in cubic Bezier form, preserving the preview's luminance curve.
export const imageReveal: ImageRevealSpec = {
  durationMs: DURATION.standard,
  curve: [1 / 3, 2 / 3, 2 / 3, 1],
};

export type MediaImageRole =
  | 'cover'
  | 'photo'
  | 'thumbnail'
  | 'viewer'
  | 'avatar'
  | 'emote'
  | 'scrub'
  | 'qr';

export type MediaImageFit = 'cover' | 'contain';

export type MediaImageStatus = 'pending' | 'ready' | 'failed';

export type CoverOverlayBadgeTone = 'dark' | 'danger' | 'accent';

/**
 * Serializable pure-data cover decoration specification shared 1:1 between
 * static card `<CoverOverlayDecor>` and flying `<CoverTransitionOverlay>`.
 */
export interface CoverOverlayDecorSpec {
  readonly topLeftText?: string | undefined;
  readonly topLeftTone?: CoverOverlayBadgeTone | undefined;
  readonly leftText?: string | undefined;
  readonly leftIcon?: 'play' | undefined;
  readonly durationText?: string | undefined;
  readonly rightText?: string | undefined;
  readonly badgeInset?: number | undefined;
  readonly badgeRadius?: number | undefined;
  readonly badgeFontSize?: number | undefined;
  readonly badgeShade?: readonly [number, number, number, number] | undefined;
  readonly progress?: number | undefined;
  readonly progressColor?: readonly [number, number, number, number] | undefined;
  readonly progressTrackColor?: readonly [number, number, number, number] | undefined;
  readonly progressHeight?: number | undefined;
  readonly progressInsetX?: number | undefined;
  readonly progressBottom?: number | undefined;
  readonly progressRadius?: number | undefined;
  readonly borderColor?: readonly [number, number, number, number] | undefined;
  readonly tintColor?: readonly [number, number, number, number] | undefined;
}

/** Backwards-compatible alias for pure-data cover decoration specs. */
export type MediaCoverDecorSpec = CoverOverlayDecorSpec;

export interface CoverDecorMetrics {
  readonly width?: number | undefined;
  readonly height?: number | undefined;
  readonly radius?: number | undefined;
}

export interface RegisteredCoverDecorEntry {
  readonly spec: CoverOverlayDecorSpec;
  readonly width?: number | undefined;
  readonly height?: number | undefined;
  readonly radius?: number | undefined;
}

export interface MediaImageBindOptions {
  readonly reveal?: ImageRevealSpec;
  readonly visibilitySlot?: SlotHandle<'scalar'> | undefined;
  readonly fit?: MediaImageFit | undefined;
  readonly width?: number | undefined;
  readonly height?: number | undefined;
  readonly radius?: number | undefined;
  readonly mediaKey?: string | undefined;
  readonly mediaTitle?: string | undefined;
  readonly mediaInstanceKey?: string | undefined;
  /** @deprecated Cover decorations are rendered purely in TS via `<CoverOverlayDecor>` and the TS decor registry. */
  readonly coverDecor?: MediaCoverDecorSpec | null | undefined;
}

export interface MediaImageBindResult {
  readonly id: number;
  readonly picture: ReactivePictureHandle;
  readonly paint?: ReactivePaintHandle;
}

export interface LimMediaImageGlobal {
  bind(
    node: NodeHandle,
    assetKey: string,
    role: MediaImageRole,
    imageSlot: SlotHandle<'image'>,
    alphaSlot: SlotHandle<'scalar'>,
    opts?: MediaImageBindOptions,
  ): MediaImageBindResult;
  update(id: number, assetKey: string, role: MediaImageRole, opts?: MediaImageBindOptions): boolean;
  unbind(id: number): boolean;
  status?(assetKey: string): MediaImageStatus;
}

interface MediaImageGlobalScope {
  __lim_media_image?: LimMediaImageGlobal | undefined;
}

const g = globalThis as unknown as MediaImageGlobalScope;

const statusRevisionSig = signal(0);

// ---------------------------------------------------------------------------
// Pure-TS CoverOverlayDecorSpec Registry (instanceKey / mediaKey / assetKey)
// ---------------------------------------------------------------------------

interface CoverDecorSlotRecord {
  readonly token: number;
  entry: RegisteredCoverDecorEntry;
}

let nextCoverDecorToken = 1;
const coverDecorRegistry = new Map<string, CoverDecorSlotRecord[]>();

function normalizeDecorKey(raw: string | null | undefined): string {
  if (raw === null || raw === undefined) return '';
  return raw.trim();
}

/**
 * Registers a pure-TS `CoverOverlayDecorSpec` (and optional card cover metrics)
 * under `key` (`instanceKey`, `mediaKey`, or `assetKey`) for `<CoverTransitionOverlay>`.
 * Returns an idempotent unregister function safe across duplicate keys.
 */
export function registerCoverDecorSpec(
  key: string,
  spec: CoverOverlayDecorSpec,
  metrics?: CoverDecorMetrics,
): () => void {
  const normalized = normalizeDecorKey(key);
  if (normalized.length === 0) {
    return () => {};
  }
  const token = nextCoverDecorToken++;
  const entry: RegisteredCoverDecorEntry = {
    spec,
    ...(metrics?.width !== undefined ? { width: metrics.width } : {}),
    ...(metrics?.height !== undefined ? { height: metrics.height } : {}),
    ...(metrics?.radius !== undefined ? { radius: metrics.radius } : {}),
  };
  let stack = coverDecorRegistry.get(normalized);
  if (stack === undefined) {
    stack = [];
    coverDecorRegistry.set(normalized, stack);
  }
  stack.push({ token, entry });

  let disposed = false;
  return () => {
    if (disposed) return;
    disposed = true;
    const list = coverDecorRegistry.get(normalized);
    if (list === undefined) return;
    for (let i = list.length - 1; i >= 0; i--) {
      if (list[i]!.token === token) {
        list.splice(i, 1);
        break;
      }
    }
    if (list.length === 0) {
      coverDecorRegistry.delete(normalized);
    }
  };
}

/**
 * Looks up the latest registered `CoverOverlayDecorSpec` for `key`.
 */
export function lookupCoverDecorSpec(key: string): CoverOverlayDecorSpec | null {
  return lookupCoverDecorEntry(key)?.spec ?? null;
}

/**
 * Resolves the first registered entry matching `keys` in priority order
 * (e.g. `[instanceKey, mediaKey, assetKey]`).
 */
export function lookupCoverDecorEntry(
  keys: string | readonly (string | null | undefined)[],
): RegisteredCoverDecorEntry | null {
  const list = typeof keys === 'string' ? [keys] : keys;
  for (let i = 0; i < list.length; i++) {
    const normalized = normalizeDecorKey(list[i]);
    if (normalized.length === 0) continue;
    const stack = coverDecorRegistry.get(normalized);
    if (stack !== undefined && stack.length > 0) {
      return stack[stack.length - 1]!.entry;
    }
  }
  return null;
}

/** Clears all registered TS cover decor specs (primarily for tests). */
export function clearCoverDecorRegistry(): void {
  coverDecorRegistry.clear();
}

/**
 * Scope-managed helper that keeps a card's `CoverOverlayDecorSpec` and layout
 * metrics synchronized in the TS decor registry across reactive updates and
 * cleans up deterministically when `scope` disposes.
 */
export function bindCoverDecorSpec(
  scope: Scope,
  keys: Accessor<readonly (string | null | undefined)[]>,
  spec: Accessor<CoverOverlayDecorSpec | null | undefined>,
  metrics?: Accessor<CoverDecorMetrics | undefined>,
): void {
  let cleanups: Array<() => void> = [];

  const releaseAll = (): void => {
    for (let i = 0; i < cleanups.length; i++) {
      cleanups[i]!();
    }
    cleanups = [];
  };

  scope.onCleanup(releaseAll);

  watch(
    scope,
    () => [keys(), spec(), metrics?.()] as const,
    ([nextKeys, nextSpec, nextMetrics]) => {
      releaseAll();
      if (nextSpec === null || nextSpec === undefined) return;
      const seen = new Set<string>();
      for (let i = 0; i < nextKeys.length; i++) {
        const k = normalizeDecorKey(nextKeys[i]);
        if (k.length === 0 || seen.has(k)) continue;
        seen.add(k);
        cleanups.push(registerCoverDecorSpec(k, nextSpec, nextMetrics));
      }
    },
    { immediate: true },
  );
}

export function hostMediaImage(): LimMediaImageGlobal | null {
  return g.__lim_media_image ?? null;
}

export function mediaImageStatusRevision(): number {
  return statusRevisionSig();
}

export function bumpMediaImageStatusRevision(): void {
  statusRevisionSig(untrack(statusRevisionSig) + 1);
}

export function resolveMediaImageStatus(assetKey: string): MediaImageStatus {
  if (!assetKey.trim()) return 'failed';
  const statusFn = hostMediaImage()?.status;
  if (typeof statusFn === 'function') {
    return statusFn(assetKey);
  }
  return 'ready';
}
