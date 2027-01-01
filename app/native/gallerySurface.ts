/**
 * Scope-managed wrapper for `globalThis.__lim_gallery_surface` bridging the
 * native multi-touch zoomable image viewer canvas (`src/gallery.rs` +
 * `src/bindings/gallery_surface.rs`) to pure-TS `ImageViewerPanel`.
 *
 * All slots are created inside the caller's `Scope` so `signals-runtime`
 * guarantees `removeNode -> unbind -> destroySlot` disposal ordering with
 * zero `SlotInUse` errors and zero `PictureRecorder` allocations.
 */

import type { NodeHandle, SlotHandle, SlotKind } from '@lim/ui-core';

export interface GallerySlideSpec {
  readonly assetKey: string;
  readonly width: number;
  readonly height: number;
}

export interface GallerySurfaceSlots {
  readonly poseSlot: SlotHandle<SlotKind.Vec4>;
  readonly alphaSlot: SlotHandle<SlotKind.Scalar>;
  readonly loadedSlot: SlotHandle<SlotKind.Scalar>;
  readonly cfgSlot: SlotHandle<SlotKind.Scalar>;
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

export interface GallerySurfaceBindSpec {
  readonly slides: readonly GallerySlideSpec[];
  readonly index: number;
  readonly stageRect: readonly [x: number, y: number, width: number, height: number];
  readonly reduced: boolean;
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
    spec: GallerySurfaceBindSpec,
  ): GallerySurfaceBindResult;
  update(id: number, spec: GallerySurfaceBindSpec): void;
  unbind(id: number): boolean;
}

interface GallerySurfaceGlobalScope {
  __lim_gallery_surface?: LimGallerySurfaceGlobal | undefined;
}

const g = globalThis as unknown as GallerySurfaceGlobalScope;

export function hostGallerySurface(): LimGallerySurfaceGlobal | null {
  return g.__lim_gallery_surface ?? null;
}
