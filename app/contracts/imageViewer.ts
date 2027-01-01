/**
 * Read-only projection contract for the full-screen `Image` lightbox viewer.
 * Zero raw URLs or local paths cross into QuickJS; slides use opaque `assetKey`
 * handles resolved natively by `MediaImageStore` and `GallerySurfaceStore`.
 */

import type { PageFrame } from './page';

export interface ImageSlideProjection {
  readonly assetKey: string;
  readonly width: number;
  readonly height: number;
  readonly caption: string;
  readonly canCopyOriginal: boolean;
}

export interface ImageViewerProjection {
  readonly frame: PageFrame;
  readonly index: number;
  readonly count: number;
  readonly slides: readonly ImageSlideProjection[];
  readonly canCopyPost: boolean;
  readonly originalFailed: boolean;
  readonly viewerAnchored: boolean;
  readonly coarse: boolean;
}
