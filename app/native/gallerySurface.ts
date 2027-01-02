/** The native surface consumes opaque texture requests and retained TS geometry slots. */
import { skia, SlotKind, type NodeHandle, type SlotHandle } from '@lim/ui-core';
import { createSlot, type Scope } from '@lim/signals-runtime';

import { imageReveal } from './mediaImage';

export interface GallerySlideSpec {
  readonly assetKey: string;
  readonly width: number;
  readonly height: number;
}

export interface GallerySurfaceSlots {
  readonly poseSlot: SlotHandle<SlotKind.Vec4>;
  readonly alphaSlot: SlotHandle<SlotKind.Scalar>;
  readonly loadedSlot: SlotHandle<SlotKind.Scalar>;
  readonly inputSlot: SlotHandle<SlotKind.Vec4>;
  readonly clipSlot: SlotHandle<SlotKind.Vec4>;
  readonly radiusSlot: SlotHandle<SlotKind.Scalar>;
  readonly sizeSlots: readonly [
    SlotHandle<SlotKind.Vec2>,
    SlotHandle<SlotKind.Vec2>,
    SlotHandle<SlotKind.Vec2>,
  ];
  readonly imageSlots: readonly [
    SlotHandle<SlotKind.Image>,
    SlotHandle<SlotKind.Image>,
    SlotHandle<SlotKind.Image>,
  ];
  readonly underlaySlots: readonly [
    SlotHandle<SlotKind.Image>,
    SlotHandle<SlotKind.Image>,
    SlotHandle<SlotKind.Image>,
  ];
  readonly fadeSlots: readonly [
    SlotHandle<SlotKind.Scalar>,
    SlotHandle<SlotKind.Scalar>,
    SlotHandle<SlotKind.Scalar>,
  ];
  readonly underlayFadeSlots: readonly [
    SlotHandle<SlotKind.Scalar>,
    SlotHandle<SlotKind.Scalar>,
    SlotHandle<SlotKind.Scalar>,
  ];
  readonly transformSlots: readonly [
    SlotHandle<SlotKind.Matrix>,
    SlotHandle<SlotKind.Matrix>,
    SlotHandle<SlotKind.Matrix>,
  ];
}

export function createGallerySlots(scope: Scope) {
  const poseSlot = createSlot(scope, SlotKind.Vec4, [1, 0, 0, 0] as const);
  const alphaSlot = createSlot(scope, SlotKind.Scalar, 1);
  const loadedSlot = createSlot(scope, SlotKind.Scalar, 0);
  const triple = <T>(make: () => T): [T, T, T] => [make(), make(), make()];
  const size = () => createSlot(scope, SlotKind.Vec2, [0, 0] as const).handle;
  const image = () => createSlot(scope, SlotKind.Image, null).handle;
  const fade = () => createSlot(scope, SlotKind.Scalar, 1).handle;
  const slots: GallerySurfaceSlots = {
    poseSlot: poseSlot.handle,
    alphaSlot: alphaSlot.handle,
    loadedSlot: loadedSlot.handle,
    inputSlot: createSlot(scope, SlotKind.Vec4, [0, 0, 0, 0] as const).handle,
    clipSlot: createSlot(scope, SlotKind.Vec4, [0, 0, 0, 0] as const).handle,
    radiusSlot: createSlot(scope, SlotKind.Scalar, 0).handle,
    sizeSlots: triple(size),
    imageSlots: triple(image),
    underlaySlots: triple(image),
    fadeSlots: triple(fade),
    underlayFadeSlots: triple(fade),
    transformSlots: triple(
      () => createSlot(scope, SlotKind.Matrix, skia().Matrix.scale(0, 0)).handle,
    ),
  };
  return { poseSlot, alphaSlot, loadedSlot, slots };
}

export interface GallerySurfaceBindSpec {
  readonly slides: readonly GallerySlideSpec[];
  readonly index: number;
  readonly viewportWidth?: number;
  readonly stageRect: readonly [x: number, y: number, width: number, height: number];
  readonly reduced: boolean;
}

interface TextureSpec extends GallerySurfaceBindSpec {
  readonly reveal: typeof imageReveal;
  readonly textures: readonly { slot: number; assetKey: string; original: boolean }[];
}

export function textureRequests(spec: GallerySurfaceBindSpec): TextureSpec {
  return {
    ...spec,
    reveal: imageReveal,
    textures: [1, 0, 2].map((slot) => ({
      slot,
      assetKey: spec.slides[spec.index + slot - 1]?.assetKey ?? '',
      original: slot === 1,
    })),
  };
}

export interface GallerySurfaceBindResult {
  readonly id: number;
}

export interface LimGallerySurfaceGlobal {
  bind(
    node: NodeHandle,
    slideNodes: readonly [NodeHandle, NodeHandle, NodeHandle],
    clipNode: NodeHandle,
    slots: GallerySurfaceSlots,
    spec: TextureSpec,
  ): GallerySurfaceBindResult;
  update(id: number, spec: TextureSpec): void;
  unbind(id: number): boolean;
}

interface GallerySurfaceGlobalScope {
  __lim_gallery_surface?: LimGallerySurfaceGlobal | undefined;
}

const g = globalThis as unknown as GallerySurfaceGlobalScope;

export function hostGallerySurface(): LimGallerySurfaceGlobal | null {
  return g.__lim_gallery_surface ?? null;
}
