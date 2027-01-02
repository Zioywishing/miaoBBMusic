/**
 * Pure-TS Signals `Image` full-screen lightbox route view (`mountImagePage`).
 *
 * Consumes singleton `ctx.stores.imageViewer` without instantiating any local store.
 */

import { computed, untrack, type Accessor, type LimChild, type Scope } from '@lim/signals-runtime';
import type { InteractionRegistry } from '@lim/signals-widgets';
import type { GlassSurfaceMode } from '../../components';
import type { ImageViewerProjection } from '../../contracts/imageViewer';
import { normalizeLoadFailure } from '../../contracts/loadFailure';
import type { PageFrame } from '../../contracts/page';
import type { PageInput } from '../../contracts/sections';
import { resolveWindowGlassMode, resolveWindowSafeInsets } from '../../contracts/window';
import { ImageViewerPanel } from '../../features/community/ImageViewerPanel';
import type { DomainStores } from '../../stores/domains';
import type { ImageViewerStore } from '../../stores/imageViewer';
import { HIT_TARGET_MIN, resolvePalette } from '../../theme/tokens';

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
  readonly stores: Pick<DomainStores, 'imageViewer'> & Partial<Pick<DomainStores, 'chrome'>>;
}

export interface MountedImagePage {
  readonly node: LimChild;
  readonly sync: (address: ImagePageAddress) => void;
}

export interface ImageViewProps {
  readonly width: Accessor<number>;
  readonly height: Accessor<number>;
  readonly dpr?: Accessor<number> | undefined;
  readonly glassMode?: Accessor<GlassSurfaceMode> | undefined;
  readonly safeTop: Accessor<number>;
  readonly safeRight?: Accessor<number> | undefined;
  readonly safeBottom: Accessor<number>;
  readonly safeLeft?: Accessor<number> | undefined;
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
    dpr: props.dpr,
    glassMode: props.glassMode,
    safeTop: props.safeTop,
    safeRight: props.safeRight,
    safeBottom: props.safeBottom,
    safeLeft: props.safeLeft,
    palette,
    reduced: props.reduced,
    interactions: props.interactions,
  });
}

export function mountImagePage(scope: Scope, ctx: ImagePageContext): MountedImagePage {
  const store = ctx.stores.imageViewer;
  const initial = untrack(ctx.address);
  store.sync(toImageViewerProjection(initial), normalizeLoadFailure(initial.loadFailure));

  const safeInsets = computed(() => {
    const addr = ctx.address();
    const safe = resolveWindowSafeInsets(addr);
    const frame = addr.snapshot?.frame;
    if (!frame) return safe;
    return {
      ...safe,
      top: addr.safeInsets?.top !== undefined || safe.top > 0 ? safe.top : Math.max(0, frame.top),
      bottom:
        addr.safeInsets?.bottom !== undefined || safe.bottom > 0
          ? safe.bottom
          : Math.max(0, frame.bottom),
    };
  });

  const dpr = computed(() => {
    const d = ctx.address().dpr;
    return Number.isFinite(d) && d > 0 ? d : 1;
  });

  const glassMode = computed<GlassSurfaceMode>(() => {
    const addr = ctx.address();
    if (addr.chrome != null) {
      const btnPx = HIT_TARGET_MIN * dpr();
      return resolveWindowGlassMode(addr.chrome, btnPx * btnPx);
    }
    if (ctx.stores.chrome !== undefined) {
      return ctx.stores.chrome.glassMode();
    }
    return 'liquid';
  });

  const node = ImageView(scope, {
    width: () => ctx.address().w,
    height: () => ctx.address().h,
    dpr,
    glassMode,
    safeTop: () => safeInsets().top,
    safeRight: () => safeInsets().right,
    safeBottom: () => safeInsets().bottom,
    safeLeft: () => safeInsets().left,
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
