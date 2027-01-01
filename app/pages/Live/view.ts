/**
 * Pure TS Signals native page entrypoint for `Live` (`mountLivePage`).
 *
 * Switches cleanly between `LiveDirectoryView` (popular/followed directory + area filters)
 * and `LiveRoomView` (responsive PlayerStageView + real-time chat room), injecting external
 * `LiveStore`, `PlayerControlsStore`, and `TsOverlayStore` without any local store creation.
 */

import {
  Show,
  batch,
  computed,
  untrack,
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import type { InteractionRegistry } from '@lim/signals-widgets';
import {
  Column,
  RetryState,
  type GlassSurfaceMode,
  type TextInputInstance,
  type VirtualGridController,
  type VirtualListController,
} from '../../components';
import type { LiveDirectoryTab, LiveProjection } from '../../contracts/live';
import { normalizeLoadFailure, type LoadFailure } from '../../contracts/loadFailure';
import type { PageFrame } from '../../contracts/page';
import type { PageInput, Snapshot } from '../../contracts/sections';
import {
  resolveWindowGlassMode,
  resolveWindowSafeInsets,
  type WindowSafeInsets,
} from '../../contracts/window';
import type { LiveStore } from '../../stores/live';
import type { TsOverlayStore } from '../../stores/overlay';
import type { PlayerControlsStore } from '../../stores/player/controls';
import { NARROW_BREAKPOINT, WIDE_BREAKPOINT, edgeMargin, resolvePalette } from '../../theme/tokens';
import { sanitizeNonNegative } from '../../utils/collections';
import { LiveDirectoryView } from './directoryView';
import { LiveRoomView } from './roomView';

export type LivePageSnapshot = Snapshot & {
  readonly liveData?: LiveProjection | null | undefined;
};

export type LivePageAddress = Omit<PageInput, 'snapshot'> & {
  readonly snapshot?: LivePageSnapshot | undefined;
  readonly viewportHeight: number;
  readonly failed: boolean;
  readonly generation: string;
};

export interface LivePageStores {
  readonly live: LiveStore;
  readonly playerControls: PlayerControlsStore;
  readonly overlay: TsOverlayStore;
}

export interface LivePageContext {
  readonly address: Accessor<LivePageAddress>;
  readonly dark: Accessor<boolean>;
  readonly reduced: Accessor<boolean>;
  readonly interactions: InteractionRegistry;
  readonly stores: LivePageStores;
}

export interface MountedLivePage {
  readonly node: LimChild;
  readonly sync: (address: LivePageAddress) => void;
}

export interface LiveViewProps {
  readonly width: Accessor<number>;
  readonly height: Accessor<number>;
  readonly viewportHeight: Accessor<number>;
  readonly frame: Accessor<PageFrame>;
  readonly safeTop: Accessor<number>;
  readonly safeRight: Accessor<number>;
  readonly safeBottom: Accessor<number>;
  readonly safeLeft: Accessor<number>;
  readonly safeInsets?: Accessor<WindowSafeInsets> | undefined;
  readonly dpr?: Accessor<number> | undefined;
  readonly glassMode?: Accessor<GlassSurfaceMode> | undefined;
  readonly coarse?: Accessor<boolean> | undefined;
  readonly dark: Accessor<boolean>;
  readonly reduced: Accessor<boolean>;
  readonly interactions: InteractionRegistry;
  readonly store: LiveStore;
  readonly controls: PlayerControlsStore;
  readonly overlay: TsOverlayStore;
  readonly onGridController?: ((ctrl: VirtualGridController) => void) | undefined;
  readonly onChatListController?: ((ctrl: VirtualListController) => void) | undefined;
  readonly onChatInputController?: ((ctrl: TextInputInstance) => void) | undefined;
}

function parsePositiveParam(raw: unknown): string {
  if (typeof raw === 'number' && Number.isSafeInteger(raw) && raw > 0) {
    return String(raw);
  }
  if (typeof raw === 'string') {
    const trimmed = raw.trim();
    if (trimmed.length > 0 && trimmed !== '0' && /^\d+$/.test(trimmed)) {
      return trimmed;
    }
  }
  return '0';
}

export function readLiveFrame(address: LivePageAddress): PageFrame {
  const snapFrame = address.snapshot?.frame;
  if (snapFrame !== undefined && snapFrame.width > 0) {
    return {
      x: snapFrame.x,
      y: snapFrame.y,
      width: snapFrame.width,
      height: snapFrame.height,
      top: snapFrame.top,
      bottom: snapFrame.bottom,
    };
  }
  const projectedFrame = address.snapshot?.liveData?.frame;
  if (projectedFrame !== undefined && projectedFrame.width > 0) {
    return {
      x: projectedFrame.x,
      y: projectedFrame.y,
      width: projectedFrame.width,
      height: projectedFrame.height,
      top: projectedFrame.top,
      bottom: projectedFrame.bottom,
    };
  }
  const w = Math.max(1, sanitizeNonNegative(address.w, 1));
  const h = Math.max(1, sanitizeNonNegative(address.h, 1));
  const safe = resolveWindowSafeInsets(address);
  const edge = edgeMargin(w);
  const rail = w > NARROW_BREAKPOINT && !address.fullscreen ? 60 + edge : 0;
  const left = Math.min(w * 0.5, edge + rail + safe.left);
  const right = Math.min(w * 0.5, edge + safe.right);
  const available = Math.max(1, w - left - right);
  const limit = w < WIDE_BREAKPOINT ? 1032 : 1248;
  const contentWidth = Math.min(available, limit);
  const x = left + (available - contentWidth) * 0.5;
  const top = safe.top;
  const y = Math.min(h, top + edge);
  return {
    x,
    y,
    width: contentWidth,
    height: Math.max(1, h - y),
    top,
    bottom: Math.min(
      Math.max(0, h - y),
      Math.max(sanitizeNonNegative(address.bottom), safe.bottom) +
        sanitizeNonNegative(address.mini),
    ),
  };
}

export function toLiveProjection(address: LivePageAddress): LiveProjection {
  const projected = address.snapshot?.liveData;
  if (projected !== undefined && projected !== null) {
    return projected;
  }
  const roomId = parsePositiveParam(address.params?.roomId);
  const isRoom = roomId !== '0';
  const tab: LiveDirectoryTab = address.params?.tab === 'followed' ? 'followed' : 'popular';
  const parentId = parsePositiveParam(address.params?.parentAreaId);
  const areaId = parentId === '0' ? '0' : parsePositiveParam(address.params?.areaId);
  const frame = readLiveFrame(address);
  const loading = address.snapshot?.pending ?? address.loading;

  return {
    frame,
    mode: isRoom ? 'room' : 'directory',
    loading,
    pending: false,
    coarse: address.coarse === true,
    fullscreen: address.fullscreen === true,
    loadFailure: normalizeLoadFailure(address.loadFailure),
    directory: isRoom
      ? null
      : {
          tab,
          authenticated: address.snapshot?.authenticated === true,
          loading,
          appending: false,
          hasMore: address.snapshot?.next === true,
          selectedParentId: parentId,
          selectedAreaId: areaId,
          parentAreas: [],
          rooms: [],
        },
    room: null,
    stage: null,
    initialScrollY: 0,
    scrollResetToken: 0,
  };
}

export function LiveView(scope: Scope, props: LiveViewProps): LimChild {
  const palette = computed(() => resolvePalette(props.dark()));
  const rawSafeInsets = computed<WindowSafeInsets>(() => {
    if (props.safeInsets !== undefined) {
      return props.safeInsets();
    }
    return {
      top: sanitizeNonNegative(props.safeTop()),
      right: sanitizeNonNegative(props.safeRight()),
      bottom: sanitizeNonNegative(props.safeBottom()),
      left: sanitizeNonNegative(props.safeLeft()),
    };
  });
  const roomRefreshFailure = computed<LoadFailure | null>(() => {
    if (props.store.mode() !== 'room' || props.store.fullscreen()) return null;
    const failure = props.store.loadFailure();
    return failure?.phase === 'refresh' && props.store.room() !== null ? failure : null;
  });

  return Show({
    when: () => props.store.mode() === 'room',
    children: (roomScope) =>
      Column(
        roomScope,
        {
          width: props.width,
          height: props.height,
          shrink: 0,
        },
        Show({
          when: roomRefreshFailure,
          children: (bannerScope) =>
            Column(
              bannerScope,
              {
                width: props.width,
                padding: { top: 8, left: 12, right: 12, bottom: 4 },
                shrink: 0,
              },
              RetryState(bannerScope, {
                failure: roomRefreshFailure,
                onRetry: () => props.store.retry('refresh'),
                busy: props.store.loading,
                width: () => Math.max(1, props.width() - 24),
                palette,
                interactions: props.interactions,
                reduced: props.reduced,
              }),
            ),
        }),
        LiveRoomView(roomScope, {
          width: props.width,
          height: props.height,
          safeTop: () => rawSafeInsets().top,
          safeRight: () => rawSafeInsets().right,
          safeBottom: () => rawSafeInsets().bottom,
          safeLeft: () => rawSafeInsets().left,
          safeInsets: rawSafeInsets,
          ...(props.dpr !== undefined ? { dpr: props.dpr } : {}),
          ...(props.glassMode !== undefined ? { glassMode: props.glassMode } : {}),
          ...(props.coarse !== undefined ? { coarse: props.coarse } : {}),
          palette,
          reduced: props.reduced,
          interactions: props.interactions,
          store: props.store,
          controls: props.controls,
          overlay: props.overlay,
          onChatListController: props.onChatListController,
          onChatInputController: props.onChatInputController,
        }),
      ),
    fallback: (dirScope) =>
      LiveDirectoryView(dirScope, {
        width: props.width,
        viewportHeight: props.viewportHeight,
        frame: props.frame,
        palette,
        reduced: props.reduced,
        interactions: props.interactions,
        store: props.store,
        onGridController: props.onGridController,
      }),
  });
}

export function mountLivePage(scope: Scope, ctx: LivePageContext): MountedLivePage {
  const { live, playerControls, overlay } = ctx.stores;

  const syncFromAddress = (address: LivePageAddress): void => {
    const projected = toLiveProjection(address);
    const explicitFailure =
      address.loadFailure !== undefined ? normalizeLoadFailure(address.loadFailure) : undefined;
    batch(() => {
      live.sync(projected, explicitFailure);
      playerControls.sync(projected.stage);
    });
  };

  syncFromAddress(untrack(ctx.address));

  const safeInsets = computed<WindowSafeInsets>(() => resolveWindowSafeInsets(ctx.address()));
  const dpr = computed<number>(() => {
    const raw = ctx.address().dpr;
    return Number.isFinite(raw) && raw > 0 ? raw : 1;
  });
  const glassMode = computed<GlassSurfaceMode>(() => resolveWindowGlassMode(ctx.address().chrome));
  const coarse = computed<boolean>(() => ctx.address().coarse === true);

  const node = LiveView(scope, {
    width: () => ctx.address().w,
    height: () => (ctx.address().h > 0 ? ctx.address().h : ctx.address().viewportHeight),
    viewportHeight: () =>
      ctx.address().viewportHeight > 0 ? ctx.address().viewportHeight : ctx.address().h,
    frame: () => readLiveFrame(ctx.address()),
    safeTop: () => safeInsets().top,
    safeRight: () => safeInsets().right,
    safeBottom: () => safeInsets().bottom,
    safeLeft: () => safeInsets().left,
    safeInsets,
    dpr,
    glassMode,
    coarse,
    dark: ctx.dark,
    reduced: ctx.reduced,
    interactions: ctx.interactions,
    store: live,
    controls: playerControls,
    overlay,
  });

  return {
    node,
    sync: syncFromAddress,
  };
}
