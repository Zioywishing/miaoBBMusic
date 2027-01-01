/**
 * Native media image pipeline contract over `globalThis.__lim_media_image`.
 */

import type { NodeHandle, ReactivePictureHandle, SlotHandle } from '@lim/ui-core';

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

export interface MediaImageBindOptions {
  readonly fit?: MediaImageFit | undefined;
  readonly width?: number | undefined;
  readonly height?: number | undefined;
  readonly radius?: number | undefined;
  readonly mediaKey?: string | undefined;
  readonly mediaTitle?: string | undefined;
}

export interface MediaImageBindResult {
  readonly id: number;
  readonly picture: ReactivePictureHandle;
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
}

interface MediaImageGlobalScope {
  __lim_media_image?: LimMediaImageGlobal | undefined;
}

const g = globalThis as unknown as MediaImageGlobalScope;

export function hostMediaImage(): LimMediaImageGlobal | null {
  return g.__lim_media_image ?? null;
}
