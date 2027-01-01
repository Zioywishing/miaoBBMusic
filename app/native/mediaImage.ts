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

export interface MediaCoverDecorSpec {
  readonly leftText?: string | undefined;
  readonly leftIcon?: 'play' | undefined;
  readonly rightText?: string | undefined;
  readonly topLeftText?: string | undefined;
  readonly badgeInset?: number | undefined;
  readonly badgeRadius?: number | undefined;
  readonly badgeFontSize?: number | undefined;
  readonly progress?: number | undefined;
  readonly progressColor?: readonly [number, number, number, number] | undefined;
  readonly progressHeight?: number | undefined;
  readonly progressInsetX?: number | undefined;
  readonly progressBottom?: number | undefined;
  readonly progressRadius?: number | undefined;
  readonly borderColor?: readonly [number, number, number, number] | undefined;
  readonly tintColor?: readonly [number, number, number, number] | undefined;
}

export interface MediaImageBindOptions {
  readonly fit?: MediaImageFit | undefined;
  readonly width?: number | undefined;
  readonly height?: number | undefined;
  readonly radius?: number | undefined;
  readonly mediaKey?: string | undefined;
  readonly mediaTitle?: string | undefined;
  readonly mediaInstanceKey?: string | undefined;
  readonly coverDecor?: MediaCoverDecorSpec | null | undefined;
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
