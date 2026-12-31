/**
 * Pure-TS Signals `Image` full-screen lightbox route view (`mountImagePage`).
 *
 * Consumes singleton `ctx.stores.imageViewer` without instantiating any local store.
 */

import { computed, untrack, type Accessor, type LimChild, type Scope } from '@lim/signals-runtime';
import type { InteractionRegistry } from '@lim/signals-widgets';
import type { ImageViewerProjection } from '../../contracts/imageViewer';
import { normalizeLoadFailure } from '../../contracts/loadFailure';
import type { PageFrame } from '../../contracts/page';
import type { PageInput } from '../../contracts/sections';
import { ImageViewerPanel } from '../../features/community/ImageViewerPanel';
import type { DomainStores } from '../../stores/domains';
import type { ImageViewerStore } from '../../stores/imageViewer';
import { resolvePalette } from '../../theme/tokens';

export type ImagePageAddress = PageInput & {
  readonly viewportHeight: number;
  readonly failed: boolean;
  readonly generation: string;
};

export interface ImagePageContext {
  readonly address: Accessor<ImagePageAddress>;
  readonly dark: Accessor<boolean>;
  readonly reduced: Accessor<boolean>;
  readonly interactions: InteractionRegistry;
  readonly stores: Pick<DomainStores, 'imageViewer'>;
}

export interface MountedImagePage {
  readonly node: LimChild;
  readonly sync: (address: ImagePageAddress) => void;
}

export interface ImageViewProps {
  readonly width: Accessor<number>;
  readonly height: Accessor<number>;
  readonly safeTop: Accessor<number>;
  readonly safeBottom: Accessor<number>;
  readonly dark: Accessor<boolean>;
  readonly reduced: Accessor<boolean>;
  readonly store: ImageViewerStore;
  readonly interactions: InteractionRegistry;
}

function resolveImageFrame(address: ImagePageAddress): PageFrame {
  const snapFrame = address.snapshot?.frame;
  if (snapFrame !== undefined && snapFrame.width > 0) {
    return snapFrame;
  }
  const top = Number.isFinite(address.top) ? address.top : 0;
  const bottom = Number.isFinite(address.bottom) ? address.bottom : 0;
  return {
    x: 0,
    y: 0,
    width: Math.max(1, Number.isFinite(address.w) ? address.w : 1),
    height: Math.max(1, Number.isFinite(address.h) ? address.h : 1),
    top,
    bottom,
  };
}

export function toImageViewerProjection(address: ImagePageAddress): ImageViewerProjection {
  const projected = address.snapshot?.imageViewerData;
  const frame = resolveImageFrame(address);
  if (projected !== undefined && projected !== null) {
    return {
      ...projected,
      frame,
    };
  }
  return {
    frame,
    index: 0,
    count: 0,
    slides: [],
    canCopyPost: false,
    originalFailed: false,
    viewerAnchored: false,
    coarse: address.coarse === true,
  };
}

export function ImageView(scope: Scope, props: ImageViewProps): LimChild {
  const palette = computed(() => resolvePalette(props.dark()));
  return ImageViewerPanel(scope, {
    data: props.store.data,
    store: props.store,
    width: props.width,
    height: props.height,
    safeTop: props.safeTop,
    safeBottom: props.safeBottom,
    palette,
    reduced: props.reduced,
    interactions: props.interactions,
  });
}

export function mountImagePage(scope: Scope, ctx: ImagePageContext): MountedImagePage {
  const store = ctx.stores.imageViewer;
  const initial = untrack(ctx.address);
  store.sync(toImageViewerProjection(initial), normalizeLoadFailure(initial.loadFailure));

  const node = ImageView(scope, {
    width: () => ctx.address().w,
    height: () => ctx.address().h,
    safeTop: () => resolveImageFrame(ctx.address()).top,
    safeBottom: () => resolveImageFrame(ctx.address()).bottom,
    dark: ctx.dark,
    reduced: ctx.reduced,
    store,
    interactions: ctx.interactions,
  });

  return {
    node,
    sync(address: ImagePageAddress) {
      store.sync(toImageViewerProjection(address), normalizeLoadFailure(address.loadFailure));
    },
  };
}
