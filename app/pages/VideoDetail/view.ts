/**
 * Pure TS Signals `VideoDetail` / `Player` native page view (`mountVideoDetailPage`).
 *
 * `0.4.0` three-breakpoint layout parity (`docs/ui-guidelines.md`, `6d8dfca:src/watch.rs`):
 * - Fullscreen / PiP (`fullscreen || pip`): full-viewport `PlayerStageView` (`radius = 0`),
 *   reading column unmounted with zero placeholder.
 * - Wide (`w > 750`): root Taffy Flex `Row`:
 *   - Left: full-height, flush-edge, `radius = 0`, pure black `PlayerStageView`
 *     (`stageWidth = w - railWidth`, `stageHeight = viewportHeight`, `railWidth = 368 / 416 dp`).
 *   - Right rail (`width = railWidth, height = viewportHeight`, theme `bg` `safeTop` inset +
 *     top status fade): naturally measured collapsible warm-grey `WatchInfoHeader` +
 *     continuous white (`palette.surface`) `WatchReadingTabs` (`20dp -> 0dp` top radius).
 * - Narrow (`w <= 750`): root Taffy Flex `Column`:
 *   - Pure black top safe-area filler ONLY when `safeTop > 0`;
 *   - Top 16:9 `PlayerStageView` (`max 52%` height, `radius = 0`);
 *   - Naturally measured collapsible warm-grey `WatchInfoHeader` + continuous white
 *     (`palette.surface`) `WatchReadingTabs` (`20dp -> 0dp` top radius).
 * - UNIQUE STABLE `PlayerStageView` IDENTITY: mounted ONCE across fullscreen, narrow, and wide
 *   transitions so toggling fullscreen or resizing across `750dp` NEVER destroys/recreates it.
 */

import {
  ClipScope,
  HitMode,
  SlotKind,
  skia,
  taffy,
  type NodeHandle,
  type TaffyStyle,
  type VisualSpec,
} from '@lim/ui-core';
import {
  LimNode,
  Show,
  computed,
  createSlot,
  fixed,
  shallowArrayEqual,
  signal,
  untrack,
  watch,
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import type { InteractionRegistry } from '@lim/signals-widgets';
import {
  Column,
  EmptyState,
  IconActionButton,
  RetryState,
  Row,
  Text,
  type GlassSurfaceMode,
} from '../../components';
import { normalizeLoadFailure, type LoadFailure } from '../../contracts/loadFailure';
import type { PageFrame } from '../../contracts/page';
import type { PlayerStageProjection } from '../../contracts/player';
import type { PageInput, Snapshot } from '../../contracts/sections';
import type { WatchErrorState, WatchProjection } from '../../contracts/watch';
import {
  resolveWindowGlassMode,
  resolveWindowSafeInsets,
  type WindowSafeInsets,
} from '../../contracts/window';
import { PlayerStageView } from '../../features/playback/PlayerStageView';
import { computeLocalStageSafeArea, type StageRect } from '../../features/playback/stageSafeArea';
import { syncFeedCardMenuFacts } from '../../features/videoCard/feedMenu';
import { observeNodeLayout } from '../../native/layoutMeasure';
import { emitUiIntent } from '../../native/uiIntents';
import type { DiscussionStore } from '../../stores/discussion';
import type { DomainStores } from '../../stores/domains';
import type { TsOverlayStore } from '../../stores/overlay';
import type { PlayerControlsStore } from '../../stores/player/controls';
import type { WatchStore } from '../../stores/watch';
import {
  HIT_TARGET_MIN,
  NARROW_BREAKPOINT,
  SPACING,
  TYPOGRAPHY,
  WIDE_BREAKPOINT,
  color4f,
  resolvePalette,
} from '../../theme/tokens';
import { sanitizeNonNegative } from '../../utils/collections';
import { WatchInfoHeader } from './infoHeader';
import { WatchReadingTabs } from './readingTabs';

export type WatchLayoutMode = 'fullscreen' | 'narrow' | 'medium' | 'wide';

export interface WatchLayoutInput {
  readonly width: number;
  readonly viewportHeight: number;
  readonly safeTop: number;
  readonly safeBottom: number;
  readonly fullscreen: boolean;
  readonly pip: boolean;
  readonly drawerSplit?: boolean | undefined;
}

export interface WatchLayoutMetrics {
  readonly mode: WatchLayoutMode;
  readonly wide: boolean;
  readonly readingMounted: boolean;
  readonly safeTop: number;
  readonly safeBottom: number;
  readonly stageTopInset: number;
  readonly railWidth: number;
  readonly mainWidth: number;
  readonly stageWidth: number;
  readonly stageHeight: number;
  readonly stageRadius: number;
  readonly stageRect: StageRect;
  readonly readingWidth: number;
  readonly readingHeight: number;
  readonly availableHeight: number;
  readonly infoPadding: number;
}

export type WatchSnapshot = Snapshot & { readonly watchData?: WatchProjection | null | undefined };

export type WatchPageAddress = Omit<PageInput, 'snapshot'> & {
  readonly snapshot?: WatchSnapshot | undefined;
  readonly viewportHeight: number;
  readonly failed: boolean;
  readonly generation: string;
};

export interface VideoDetailPageContext {
  readonly address: Accessor<WatchPageAddress>;
  readonly dark: Accessor<boolean>;
  readonly reduced: Accessor<boolean>;
  readonly interactions: InteractionRegistry;
  readonly stores: Pick<DomainStores, 'discussion' | 'overlay'> & {
    readonly watch: WatchStore;
    readonly playerControls: PlayerControlsStore;
  };
}

export interface MountedVideoDetailPage {
  readonly node: LimChild;
  readonly sync: (address: WatchPageAddress) => void;
}

export interface VideoDetailViewProps {
  readonly width: Accessor<number>;
  readonly viewportHeight: Accessor<number>;
  readonly safeTop: Accessor<number>;
  readonly safeBottom: Accessor<number>;
  readonly safeInsets?: Accessor<WindowSafeInsets> | undefined;
  readonly dpr?: Accessor<number> | undefined;
  readonly glassMode?: Accessor<GlassSurfaceMode> | undefined;
  readonly coarse: Accessor<boolean>;
  readonly dark: Accessor<boolean>;
  readonly reduced: Accessor<boolean>;
  readonly watchStore: WatchStore;
  readonly discussionStore: DiscussionStore;
  readonly playerControlsStore: PlayerControlsStore;
  readonly overlayStore: TsOverlayStore;
  readonly interactions: InteractionRegistry;
}

export const WATCH_RAIL_MEDIUM_WIDTH = 368;
export const WATCH_RAIL_WIDE_WIDTH = 416;

const DEFAULT_STAGE_PROJECTION: PlayerStageProjection = Object.freeze({
  active: false,
  live: false,
  videoReady: false,
  paused: true,
  ended: false,
  loading: false,
  error: null,
  audioOnly: false,
  audioFocus: false,
  fullscreen: false,
  pip: false,
  pipSupported: false,
  locked: false,
  controlsVisible: true,
  drawerOpen: false,
  drawerSplit: false,
  boostActive: false,
  gesturesEnabled: true,
  title: '',
  posterAsset: '',
  aspectRatio: 'fit',
  mirrorHorizontal: false,
  positionMs: 0,
  durationMs: 0,
  bufferedMs: 0,
  scrubMs: null,
  scrubThumbAsset: '',
  scrubChapterTitle: '',
  speed: 1,
  volume: 1,
  muted: false,
  canNext: false,
  canPrev: false,
  showDanmaku: true,
  danmakuEnabled: true,
  showSubtitles: true,
  subtitlesEnabled: false,
  sleepLabel: '',
  sleepEndOfTrack: false,
  loopA: null,
  loopB: null,
  loopCount: 0,
  chapters: [],
  gestureHud: null,
  autoNext: null,
  liveOnline: false,
  liveQuality: 0,
  liveQualityLabel: '',
  liveQualities: [],
  liveLineIndex: 0,
  liveLines: [],
  liveNotice: null,
  coarse: false,
  reduced: false,
  safeTop: 0,
  safeRight: 0,
  safeBottom: 0,
  safeLeft: 0,
});

const SPLIT_DRAWER_WIDTH = 360;
const SPLIT_DRAWER_MIN_VIEWPORT = 960;
const DEFAULT_INFO_HEADER_ESTIMATE = 178;

/** Exact `6d8dfca:src/watch/rail.rs:106-109` corner radius easing (`20dp -> 0dp` over final 20dp of fold). */
export function computeStickyCornerRadius(foldY: number, headerH: number): number {
  const safeH = Math.max(0, headerH);
  const delta = Math.max(0, foldY) - safeH;
  return Math.max(0, Math.min(1, -delta / 20)) * 20;
}

/** Pure three-breakpoint responsive layout calculator for `VideoDetail` / `Player` (`0.4.0` parity). */
export function computeWatchLayout(input: WatchLayoutInput): WatchLayoutMetrics {
  const width = Math.max(1, sanitizeNonNegative(input.width, 1));
  const viewportHeight = Math.max(1, sanitizeNonNegative(input.viewportHeight, 1));
  const safeTop = sanitizeNonNegative(input.safeTop);
  const safeBottom = sanitizeNonNegative(input.safeBottom);

  if (input.fullscreen || input.pip) {
    const splitReserve =
      input.drawerSplit === true && !input.pip && width >= SPLIT_DRAWER_MIN_VIEWPORT
        ? SPLIT_DRAWER_WIDTH
        : 0;
    const stageWidth = Math.max(240, width - splitReserve);
    return {
      mode: 'fullscreen',
      wide: width > NARROW_BREAKPOINT,
      readingMounted: false,
      safeTop,
      safeBottom,
      stageTopInset: 0,
      railWidth: 0,
      mainWidth: stageWidth,
      stageWidth,
      stageHeight: viewportHeight,
      stageRadius: 0,
      stageRect: { x: 0, y: 0, width: stageWidth, height: viewportHeight },
      readingWidth: 0,
      readingHeight: 0,
      availableHeight: viewportHeight,
      infoPadding: SPACING.lg,
    };
  }

  const availableHeight = Math.max(1, viewportHeight - safeTop);
  if (width <= NARROW_BREAKPOINT) {
    const stageHeight = Math.max(
      1,
      Math.min(Math.floor((width * 9) / 16), Math.floor(availableHeight * 0.52)),
    );
    return {
      mode: 'narrow',
      wide: false,
      readingMounted: true,
      safeTop,
      safeBottom,
      stageTopInset: safeTop,
      railWidth: 0,
      mainWidth: width,
      stageWidth: width,
      stageHeight,
      stageRadius: 0,
      stageRect: { x: 0, y: safeTop, width, height: stageHeight },
      readingWidth: width,
      readingHeight: Math.max(1, availableHeight - stageHeight),
      availableHeight,
      infoPadding: SPACING.lg,
    };
  }

  // Wide (`w > 750`): reserve theme `safeTop` above stage & right rail (`6d8dfca:src/watch.rs:5065-5085`).
  const isWide = width >= WIDE_BREAKPOINT;
  const railWidth = isWide ? WATCH_RAIL_WIDE_WIDTH : WATCH_RAIL_MEDIUM_WIDTH;
  const infoPadding = isWide ? SPACING.xxl : SPACING.xl;
  const stageWidth = Math.max(1, width - railWidth);

  return {
    mode: isWide ? 'wide' : 'medium',
    wide: true,
    readingMounted: true,
    safeTop,
    safeBottom,
    stageTopInset: safeTop,
    railWidth,
    mainWidth: stageWidth,
    stageWidth,
    stageHeight: availableHeight,
    stageRadius: 0,
    stageRect: { x: 0, y: safeTop, width: stageWidth, height: availableHeight },
    readingWidth: railWidth,
    readingHeight: availableHeight,
    availableHeight,
    infoPadding,
  };
}

function resolveWatchFrame(address: WatchPageAddress): PageFrame {
  const f = address.snapshot?.frame;
  const rawSafe = resolveWindowSafeInsets(address);
  const top = Math.max(0, address.safeInsets !== undefined ? rawSafe.top : (f?.top ?? address.top));
  const bottom = Math.max(
    0,
    address.safeInsets !== undefined ? rawSafe.bottom : (f?.bottom ?? address.bottom),
  );
  const w = Math.max(1, f?.width && f.width > 0 ? f.width : address.w);
  const vpH = address.viewportHeight > 0 ? address.viewportHeight : address.h;
  return {
    x: f?.x ?? 0,
    y: f?.y ?? top,
    width: w,
    height: Math.max(1, vpH - top - bottom),
    top,
    bottom,
  };
}

export function toWatchProjection(address: WatchPageAddress): WatchProjection {
  const frame = resolveWatchFrame(address);
  const projected = address.snapshot?.watchData;
  if (projected !== undefined && projected !== null) {
    return {
      ...projected,
      frame,
      fullscreen: projected.fullscreen || address.fullscreen,
      pip: projected.pip || address.pip === true,
    };
  }
  const snap = address.snapshot;
  const loadFailure = normalizeLoadFailure(address.loadFailure);
  const rawSafe = resolveWindowSafeInsets(address);
  return {
    frame,
    route: address.route === 'player' ? 'player' : 'detail',
    authenticated: snap?.authenticated === true,
    loading: address.loading && loadFailure === null,
    pending: snap?.pending === true,
    supplemented: false,
    attached: snap?.attached === true,
    fullscreen: address.fullscreen,
    pip: address.pip === true,
    coarse: address.coarse === true,
    loadFailure,
    errorState:
      loadFailure !== null && !address.loading
        ? { kind: 'network', retryable: loadFailure.retryable }
        : null,
    stage: {
      ...DEFAULT_STAGE_PROJECTION,
      fullscreen: address.fullscreen,
      pip: address.pip === true,
      coarse: address.coarse === true,
      reduced: address.reduced,
      safeTop: rawSafe.top,
      safeRight: rawSafe.right,
      safeBottom: rawSafe.bottom,
      safeLeft: rawSafe.left,
    },
    detail: null,
    activeTab: 'comments',
    availableTabs: ['comments', 'related'],
    resumePrompt: null,
    aiSummary: {
      available: false,
      loading: false,
      failed: false,
      unsupported: false,
      summary: '',
      outlines: [],
    },
    discussion: snap?.commentsData ?? null,
    tracks: null,
    episodes: {
      activeList: 'parts',
      availableLists: [],
      queueEnabled: false,
      playMode: 'order',
      autoNext: true,
      currentPartIndex: 0,
      currentQueueIndex: -1,
      parts: [],
      episodes: [],
      seasons: [],
      sections: [],
      selectedSectionIndex: 0,
      chapters: [],
      queueItems: [],
    },
    related: { loading: address.loading, failed: false, items: [] },
    showRelated: true,
    showSubtitles: true,
    showComments: true,
    showChapters: false,
    currentPositionMs: 0,
    initialScrollY: 0,
    scrollResetToken: 0,
  };
}

function errorCopyFor(state: WatchErrorState): { readonly title: string; readonly hint: string } {
  switch (state.kind) {
    case 'classroom':
      return { title: 'B 站课堂内容暂不支持站内播放', hint: '请在官方客户端查看该课程内容。' };
    case 'region':
      return {
        title: '当前地区暂无播放版权',
        hint: '当前网络地区暂不支持播放该剧集，可返回浏览其他内容。',
      };
    case 'vip':
      return {
        title: '该剧集为大会员专享，暂无法播放',
        hint: '可在官方客户端查看，或返回浏览其他内容。',
      };
    default:
      return { title: '视频信息加载失败', hint: '请检查网络连接后重试。' };
  }
}

export function VideoDetailView(scope: Scope, props: VideoDetailViewProps): LimChild {
  const t = taffy();
  const palette = computed(() => resolvePalette(props.dark()));
  const proj = props.watchStore.projection;

  const rawSafeInsets = computed<WindowSafeInsets>(() => {
    if (props.safeInsets !== undefined) {
      return props.safeInsets();
    }
    return {
      top: sanitizeNonNegative(props.safeTop()),
      right: 0,
      bottom: sanitizeNonNegative(props.safeBottom()),
      left: 0,
    };
  });

  const layout = computed<WatchLayoutMetrics>(() => {
    const p = proj();
    const safe = rawSafeInsets();
    return computeWatchLayout({
      width: props.width(),
      viewportHeight: props.viewportHeight(),
      safeTop: safe.top,
      safeBottom: safe.bottom,
      fullscreen: p?.fullscreen === true,
      pip: p?.pip === true,
      drawerSplit: p?.stage.drawerSplit === true,
    });
  });

  const localStageSafeArea = computed<WindowSafeInsets>(() =>
    computeLocalStageSafeArea(
      layout().stageRect,
      props.width(),
      props.viewportHeight(),
      rawSafeInsets(),
    ),
  );

  const stageProj = computed<PlayerStageProjection>(
    () => proj()?.stage ?? DEFAULT_STAGE_PROJECTION,
  );
  const narrow = computed(() => !layout().wide);
  const isFullscreen = computed(() => layout().mode === 'fullscreen');
  const blockingError = computed<WatchErrorState | null>(() => props.watchStore.errorState());

  const refreshFailure = computed<LoadFailure | null>(() => {
    const f = props.watchStore.loadFailure();
    return f !== null && f.phase === 'refresh' && proj()?.detail !== null ? f : null;
  });

  // Naturally measured collapsible WatchInfoHeader height (shared across narrow and wide rail).
  // Shared fold progress (`foldY`) and per-tab reading offsets (`readingScrollByTab`) stay decoupled
  // from Taffy styles so scrolling performs ZERO layout mutations (`6d8dfca:src/watch/rail.rs`).
  const measuredInfoHeight = signal<number | null>(null);
  let foldY = 0;
  const readingScrollByTab = new Map<string, number>();
  let unobserveInfoHeader: (() => void) | undefined;
  const cleanupInfoObserver = (): void => {
    unobserveInfoHeader?.();
    unobserveInfoHeader = undefined;
  };
  scope.onCleanup(cleanupInfoObserver);

  const readingBodyHeight = computed(() => Math.max(160, layout().readingHeight));

  const naturalInfoHeight = computed(() => {
    const m = measuredInfoHeight();
    const raw = m !== null && m > 0 ? m : DEFAULT_INFO_HEADER_ESTIMATE;
    const cap = Math.max(
      120,
      Math.floor(readingBodyHeight() * (props.watchStore.infoExpanded() ? 0.65 : 0.6)),
    );
    return Math.min(raw, cap);
  });

  const readingTabsHeight = computed(() =>
    Math.max(160, readingBodyHeight() - layout().safeBottom),
  );

  // UNIQUE STABLE PlayerStageView mounted ONCE — NEVER destroyed/recreated on fullscreen or breakpoint changes!
  const stageNode = PlayerStageView(scope, {
    stage: stageProj,
    controls: props.playerControlsStore,
    palette,
    interactions: props.interactions,
    reduced: props.reduced,
    width: () => layout().stageWidth,
    height: () => layout().stageHeight,
    windowWidth: props.width,
    localSafeArea: localStageSafeArea,
    ...(props.dpr !== undefined ? { dpr: props.dpr } : {}),
    ...(props.glassMode !== undefined ? { glassMode: props.glassMode } : {}),
    radius: () => layout().stageRadius,
    mediaKey: () => props.watchStore.projection()?.detail?.videoId ?? '',
    onBack: () => props.watchStore.back(),
    onOpenDrawer: (section, anchor) =>
      emitUiIntent({
        kind: 'watchAction',
        op: 'openDrawer',
        section,
        ...(anchor !== undefined ? { anchor } : {}),
      }),
    onRetry: () => emitUiIntent({ kind: 'playerAction', op: 'retry' }),
    onAuthorClick: () => {
      const mid = untrack(proj)?.detail?.authorMid ?? '';
      if (mid.length > 0) props.watchStore.openAuthor(mid);
    },
    onAction: (intent) => emitUiIntent(intent),
  });

  const renderBlockingError = (errScope: Scope, errAcc: Accessor<WatchErrorState>): LimChild =>
    Column(
      errScope,
      {
        style: computed<TaffyStyle>(() => ({
          position: t.Position.Absolute,
          inset: {
            left: t.LengthPercentageAuto.length(0),
            top: t.LengthPercentageAuto.length(0),
          },
          size: {
            width: t.Dimension.length(Math.max(1, props.width())),
            height: t.Dimension.length(Math.max(1, props.viewportHeight())),
          },
        })),
        padding: () => ({ top: layout().safeTop, bottom: layout().safeBottom }),
        visual: () => ({
          hit: HitMode.SelfOnly,
          underlay: [{ op: 'shape', paint: { color: color4f(palette().bg), antiAlias: true } }],
        }),
      },
      Row(
        errScope,
        {
          width: '100%',
          height: 52,
          align: 'center',
          gap: SPACING.sm,
          padding: { left: 12, right: 12 },
        },
        IconActionButton(errScope, {
          icon: fixed('back'),
          size: fixed(HIT_TARGET_MIN),
          visualSize: fixed(38),
          tone: fixed('ghost'),
          label: fixed('返回'),
          palette,
          reduced: props.reduced,
          interactions: props.interactions,
          pressInScroll: false,
          onClick: () => props.watchStore.back(),
        }),
        Text(errScope, {
          text: fixed('视频详情'),
          fontSize: fixed(TYPOGRAPHY.body),
          fontWeight: fixed(600),
          maxLines: fixed(1),
          ellipsis: fixed(true),
          color: () => color4f(palette().ink),
        }),
      ),
      Show({
        when: () => errAcc().kind === 'network' && errAcc().retryable,
        fallback: (nonRetryScope) =>
          EmptyState(nonRetryScope, {
            icon: fixed('info'),
            title: () => errorCopyFor(errAcc()).title,
            description: () => errorCopyFor(errAcc()).hint,
            actionLabel: fixed('返回上一页'),
            onAction: () => props.watchStore.back(),
            palette,
            interactions: props.interactions,
            reduced: props.reduced,
          }),
        children: (netScope) =>
          Column(
            netScope,
            { width: '100%', padding: { left: SPACING.lg, right: SPACING.lg, top: SPACING.xl } },
            RetryState(netScope, {
              failure: () =>
                props.watchStore.loadFailure() ?? {
                  phase: 'initial',
                  message: errorCopyFor(errAcc()).hint,
                  retryable: true,
                },
              title: () => errorCopyFor(errAcc()).title,
              onRetry: () => props.watchStore.retryDetail(),
              palette,
              interactions: props.interactions,
              reduced: props.reduced,
            }),
          ),
      }),
    );

  return LimNode(
    {
      style: computed<TaffyStyle>(() => ({
        position: t.Position.Relative,
        display: t.Display.Flex,
        flexDirection: t.FlexDirection.Column,
        size: {
          width: t.Dimension.length(Math.max(1, props.width())),
          height: t.Dimension.length(Math.max(1, props.viewportHeight())),
        },
      })),
      visual: () => ({
        hit: HitMode.PassThroughSelf,
        underlay: [
          {
            op: 'shape',
            paint: { color: color4f(isFullscreen() ? '#000000' : palette().bg), antiAlias: true },
          },
        ],
      }),
    },
    // Main layout container: Taffy Grid in wide (`w > 750`), Flex Column in narrow (`w <= 750`) / fullscreen.
    // DOM order places Reading FIRST and Stage SECOND (`ClipScope.None`) so the flying stage always paints
    // ABOVE the reading area during fullscreen enter/exit with ZERO reparenting.
    LimNode(
      {
        style: computed<TaffyStyle>(() => {
          const l = layout();
          if (l.wide && !isFullscreen()) {
            return {
              position: t.Position.Relative,
              display: t.Display.Grid,
              gridTemplateColumns: [t.TrackSizing.fr(1), t.TrackSizing.length(l.railWidth)],
              gridTemplateRows: [t.TrackSizing.fr(1)],
              padding: { top: t.LengthPercentage.length(l.safeTop) },
              size: {
                width: t.Dimension.percent(1),
                height: t.Dimension.percent(1),
              },
            };
          }
          return {
            position: t.Position.Relative,
            display: t.Display.Flex,
            flexDirection: t.FlexDirection.Column,
            size: {
              width: t.Dimension.percent(1),
              height: t.Dimension.percent(1),
            },
          };
        }),
        visual: fixed({ hit: HitMode.PassThroughSelf, clip: ClipScope.None }),
      },
      // Narrow black top safe-area filler (ONLY when `safeTop > 0` in narrow non-fullscreen)
      Show({
        when: () => !isFullscreen() && !layout().wide && layout().stageTopInset > 0,
        children: () =>
          LimNode({
            style: () => ({
              flexShrink: 0,
              size: {
                width: t.Dimension.percent(1),
                height: t.Dimension.length(layout().stageTopInset),
              },
            }),
            visual: fixed({
              hit: HitMode.IgnoreSubtree,
              underlay: [{ op: 'shape', paint: { color: color4f('#000000'), antiAlias: false } }],
            }),
          }),
      }),
      // Sibling reading column FIRST in DOM order (Grid col 2 in wide; offset by stageHeight in narrow)
      Show({
        when: () => !isFullscreen() && blockingError() === null,
        children: (readScope) => {
          const headerShiftSlot = createSlot(
            readScope,
            SlotKind.Matrix,
            skia().Matrix.translate(0, -foldY),
          );
          const composerShiftSlot = createSlot(
            readScope,
            SlotKind.Matrix,
            skia().Matrix.translate(0, -(untrack(naturalInfoHeight) - foldY)),
          );
          const sheetClipRectSlot = createSlot(readScope, SlotKind.Vec4, [
            0,
            0,
            untrack(() => layout().readingWidth),
            untrack(readingTabsHeight) + 24,
          ]);
          const sheetCornerRadiusSlot = createSlot(
            readScope,
            SlotKind.Scalar,
            computeStickyCornerRadius(foldY, untrack(naturalInfoHeight)),
          );

          const syncHeaderSlots = (): void => {
            const headerH = untrack(naturalInfoHeight);
            foldY = Math.max(0, Math.min(headerH, foldY));
            headerShiftSlot.set(skia().Matrix.translate(0, -foldY));
            composerShiftSlot.set(skia().Matrix.translate(0, -(headerH - foldY)));
            sheetCornerRadiusSlot.set(computeStickyCornerRadius(foldY, headerH));
          };

          watch(
            readScope,
            () => props.watchStore.projection()?.detail?.videoId ?? '',
            () => {
              foldY = 0;
              readingScrollByTab.clear();
              measuredInfoHeight(null);
              syncHeaderSlots();
            },
          );

          watch(
            readScope,
            () => [naturalInfoHeight(), layout().readingWidth, readingTabsHeight()] as const,
            ([_headerH, w, sheetH]) => {
              sheetClipRectSlot.set([0, 0, w, sheetH + 24]);
              syncHeaderSlots();
            },
            { equals: shallowArrayEqual },
          );

          return LimNode(
            {
              style: computed<TaffyStyle>(() => {
                const l = layout();
                return {
                  position: t.Position.Relative,
                  display: t.Display.Flex,
                  flexDirection: t.FlexDirection.Column,
                  flexShrink: 0,
                  ...(l.wide
                    ? {
                        gridColumn: {
                          start: t.GridPlacement.line(2),
                          end: t.GridPlacement.auto(),
                        },
                        gridRow: {
                          start: t.GridPlacement.line(1),
                          end: t.GridPlacement.auto(),
                        },
                      }
                    : {
                        margin: { top: t.LengthPercentageAuto.length(l.stageHeight) },
                      }),
                  size: {
                    width: t.Dimension.length(l.readingWidth),
                    height: t.Dimension.length(l.readingHeight),
                  },
                };
              }),
              visual: () => ({
                hit: HitMode.PassThroughSelf,
                clip: ClipScope.Children,
                underlay: [
                  { op: 'shape', paint: { color: color4f(palette().bg), antiAlias: false } },
                ],
              }),
            },
            // Optional refresh failure banner
            Show({
              when: () => refreshFailure() !== null,
              children: (rfScope) =>
                Column(
                  rfScope,
                  {
                    width: '100%',
                    shrink: 0,
                    padding: () => ({
                      left: layout().infoPadding,
                      right: layout().infoPadding,
                      top: SPACING.xs,
                    }),
                  },
                  RetryState(rfScope, {
                    failure: refreshFailure,
                    onRetry: () => props.watchStore.retry('refresh'),
                    palette,
                    interactions: props.interactions,
                    reduced: props.reduced,
                  }),
                ),
            }),
            // Sticky header & continuous white reading sheet driven purely via `Slot<Matrix>` + `SlotRRect`
            LimNode(
              {
                style: computed<TaffyStyle>(() => ({
                  position: t.Position.Relative,
                  display: t.Display.Flex,
                  flexDirection: t.FlexDirection.Column,
                  flexGrow: 1,
                  flexShrink: 1,
                  minSize: { height: t.Dimension.length(0) },
                  size: {
                    width: t.Dimension.percent(1),
                    height: t.Dimension.length(readingBodyHeight()),
                  },
                })),
                visual: fixed({ hit: HitMode.PassThroughSelf, clip: ClipScope.Children }),
              },
              // Naturally measured WatchInfoHeader (ZERO scroll Taffy mutations; translated via `headerShiftSlot`)
              LimNode(
                {
                  style: computed<TaffyStyle>(() => {
                    const maxAllowed = Math.max(
                      120,
                      Math.floor(
                        readingBodyHeight() * (props.watchStore.infoExpanded() ? 0.65 : 0.6),
                      ),
                    );
                    return {
                      display: t.Display.Flex,
                      flexDirection: t.FlexDirection.Column,
                      flexShrink: 0,
                      size: { width: t.Dimension.percent(1), height: t.Dimension.auto() },
                      maxSize: { height: t.Dimension.length(maxAllowed) },
                    };
                  }),
                  visual: fixed({
                    hit: HitMode.PassThroughSelf,
                    transform: headerShiftSlot.handle,
                  }),
                  onMountNode: (h: NodeHandle) => {
                    cleanupInfoObserver();
                    unobserveInfoHeader = observeNodeLayout(h, (box) => {
                      if (box.height > 0) {
                        const prev = untrack(measuredInfoHeight);
                        if (prev === null || Math.abs(prev - box.height) > 0.5) {
                          measuredInfoHeight(box.height);
                        }
                      }
                    });
                  },
                  onUnmountNode: () => {
                    cleanupInfoObserver();
                  },
                },
                WatchInfoHeader(readScope, {
                  store: props.watchStore,
                  overlay: props.overlayStore,
                  width: () => layout().readingWidth,
                  paddingX: () => layout().infoPadding,
                  coarse: props.coarse,
                  palette,
                  reduced: props.reduced,
                  interactions: props.interactions,
                }),
              ),
              // Continuous white (`palette.surface`) WatchReadingTabs with native `SlotRRect` top corners (`20dp -> 0dp`)
              LimNode(
                {
                  style: computed<TaffyStyle>(() => ({
                    position: t.Position.Absolute,
                    inset: {
                      left: t.LengthPercentageAuto.length(0),
                      top: t.LengthPercentageAuto.length(naturalInfoHeight()),
                    },
                    display: t.Display.Flex,
                    flexDirection: t.FlexDirection.Column,
                    size: {
                      width: t.Dimension.percent(1),
                      height: t.Dimension.length(readingTabsHeight()),
                    },
                    padding: { bottom: t.LengthPercentage.length(layout().safeBottom) },
                  })),
                  visual: (): VisualSpec => ({
                    hit: HitMode.PassThroughSelf,
                    transform: headerShiftSlot.handle,
                    shape: {
                      kind: 'SlotRRect',
                      rect: sheetClipRectSlot.handle,
                      radius: sheetCornerRadiusSlot.handle,
                    },
                    clip: ClipScope.Children,
                    underlay: [
                      {
                        op: 'shape',
                        paint: { color: color4f(palette().surface), antiAlias: true },
                      },
                    ],
                  }),
                },
                WatchReadingTabs(readScope, {
                  store: props.watchStore,
                  discussionStore: props.discussionStore,
                  overlay: props.overlayStore,
                  width: () => layout().readingWidth,
                  height: readingTabsHeight,
                  paddingX: () => layout().infoPadding,
                  narrow,
                  coarse: props.coarse,
                  primary: true,
                  palette,
                  reduced: props.reduced,
                  interactions: props.interactions,
                  composerShiftSlot: composerShiftSlot.handle,
                  onScrollOffsetChange: (y) => {
                    const headerH = untrack(naturalInfoHeight);
                    const clampedY = Math.max(0, y);
                    const tabKey = untrack(props.watchStore.activeTab);
                    foldY = Math.max(0, Math.min(headerH, clampedY));
                    readingScrollByTab.set(tabKey, Math.max(0, clampedY - headerH));
                    headerShiftSlot.set(skia().Matrix.translate(0, -foldY));
                    composerShiftSlot.set(skia().Matrix.translate(0, -(headerH - foldY)));
                    sheetCornerRadiusSlot.set(computeStickyCornerRadius(foldY, headerH));
                  },
                }),
              ),
            ),
            // Wide right rail top fade edge (softly blends scrolled content under status bar)
            Show({
              when: () => layout().wide && layout().safeTop > 0,
              children: () =>
                LimNode({
                  style: fixed<TaffyStyle>({
                    position: t.Position.Absolute,
                    inset: {
                      left: t.LengthPercentageAuto.length(0),
                      top: t.LengthPercentageAuto.length(0),
                    },
                    size: {
                      width: t.Dimension.percent(1),
                      height: t.Dimension.length(6),
                    },
                  }),
                  visual: (): VisualSpec => {
                    const bgHex = palette().bg;
                    return {
                      hit: HitMode.IgnoreSubtree,
                      underlay: [
                        {
                          op: 'shape',
                          paint: {
                            gradient: {
                              kind: 'linear',
                              start: [0, 0],
                              end: [0, 6],
                              colors: [color4f(bgHex, 1), color4f(bgHex, 0)],
                              positions: [0, 1],
                            },
                          },
                        },
                      ],
                    };
                  },
                }),
            }),
          );
        },
      }),
      // Single stable PlayerStageView instance SECOND in DOM order (`ClipScope.None`) so fullscreen
      // flight paints cleanly ABOVE the reading area with ZERO reparenting!
      LimNode(
        {
          style: computed<TaffyStyle>(() => {
            const l = layout();
            if (isFullscreen()) {
              return {
                position: t.Position.Relative,
                flexShrink: 0,
                size: {
                  width: t.Dimension.length(l.stageWidth),
                  height: t.Dimension.length(l.stageHeight),
                },
              };
            }
            if (l.wide) {
              return {
                position: t.Position.Relative,
                gridColumn: {
                  start: t.GridPlacement.line(1),
                  end: t.GridPlacement.auto(),
                },
                gridRow: {
                  start: t.GridPlacement.line(1),
                  end: t.GridPlacement.auto(),
                },
                size: {
                  width: t.Dimension.length(l.stageWidth),
                  height: t.Dimension.length(l.stageHeight),
                },
              };
            }
            return {
              position: t.Position.Absolute,
              inset: {
                left: t.LengthPercentageAuto.length(0),
                top: t.LengthPercentageAuto.length(l.stageTopInset),
              },
              size: {
                width: t.Dimension.length(l.stageWidth),
                height: t.Dimension.length(l.stageHeight),
              },
            };
          }),
          visual: fixed({
            hit: HitMode.PassThroughSelf,
            clip: ClipScope.None,
            underlay: [{ op: 'shape', paint: { color: color4f('#000000'), antiAlias: false } }],
          }),
        },
        stageNode,
      ),
    ),
    // Blocking error overlay (non-fullscreen)
    Show({
      when: () => (!isFullscreen() ? blockingError() : null),
      children: renderBlockingError,
    }),
  );
}

function syncAllWatchStores(
  address: WatchPageAddress,
  stores: VideoDetailPageContext['stores'],
): void {
  const proj = toWatchProjection(address);
  stores.watch.sync(proj, normalizeLoadFailure(address.loadFailure));
  stores.playerControls.sync(proj.stage);
  stores.discussion.sync(proj.discussion);
  syncFeedCardMenuFacts(address.snapshot?.tileMenuFacts);
}

export function mountVideoDetailPage(
  scope: Scope,
  ctx: VideoDetailPageContext,
): MountedVideoDetailPage {
  let activeDiscussionTargetKey = '';
  const syncAndTrackDrafts = (address: WatchPageAddress): void => {
    const proj = toWatchProjection(address);
    const nextTargetKey = proj.discussion?.targetKey?.trim() ?? '';
    if (
      activeDiscussionTargetKey.length > 0 &&
      nextTargetKey.length > 0 &&
      nextTargetKey !== activeDiscussionTargetKey
    ) {
      ctx.stores.discussion.clearDraftsForTarget(activeDiscussionTargetKey);
    }
    if (nextTargetKey.length > 0) {
      activeDiscussionTargetKey = nextTargetKey;
    }
    syncAllWatchStores(address, ctx.stores);
  };

  scope.onCleanup(() => {
    if (activeDiscussionTargetKey.length > 0) {
      ctx.stores.discussion.clearDraftsForTarget(activeDiscussionTargetKey);
      activeDiscussionTargetKey = '';
    }
  });

  syncAndTrackDrafts(untrack(ctx.address));

  const safeInsets = computed<WindowSafeInsets>(() => resolveWindowSafeInsets(ctx.address()));
  const dpr = computed<number>(() => {
    const raw = ctx.address().dpr;
    return Number.isFinite(raw) && raw > 0 ? raw : 1;
  });
  const glassMode = computed<GlassSurfaceMode>(() => {
    const d = dpr();
    return resolveWindowGlassMode(ctx.address().chrome, 88 * d * (88 * d));
  });

  const node = VideoDetailView(scope, {
    width: () => ctx.address().w,
    viewportHeight: () =>
      ctx.address().viewportHeight > 0 ? ctx.address().viewportHeight : ctx.address().h,
    safeTop: () => safeInsets().top,
    safeBottom: () => safeInsets().bottom,
    safeInsets,
    dpr,
    glassMode,
    coarse: () => ctx.address().coarse === true,
    dark: ctx.dark,
    reduced: ctx.reduced,
    watchStore: ctx.stores.watch,
    discussionStore: ctx.stores.discussion,
    playerControlsStore: ctx.stores.playerControls,
    overlayStore: ctx.stores.overlay,
    interactions: ctx.interactions,
  });

  return {
    node,
    sync(address: WatchPageAddress) {
      syncAndTrackDrafts(address);
    },
  };
}
