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
  type SlotHandle,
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
  ScrollView,
  Text,
  type GlassSurfaceMode,
} from '../../components';
import type { VirtualListExternalScroll } from '../../components/VirtualList';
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
import {
  COMMENT_COMPOSER_BAR_HEIGHT,
  CommentComposerTriggerBar,
  isDiscussionClosed,
} from '../../features/discussion/CommentListPanel';
import { CommentThreadPanel } from '../../features/discussion/CommentThreadPanel';
import { computePauseBadgeDiameter } from '../../features/playback/PlayerControls';
import { PlayerStageView } from '../../features/playback/PlayerStageView';
import { computeLocalStageSafeArea, type StageRect } from '../../features/playback/stageSafeArea';
import { syncFeedCardMenuFacts } from '../../features/videoCard/feedMenu';
import { markObservedLayoutsDirty, observeNodeLayout } from '../../native/layoutMeasure';
import { createMatrixTweenController, createScalarTweenController } from '../../native/motion';
import type {
  DerivedRampBindingHandle,
  DerivedStickyBindingHandle,
  ScrollControllerHandle,
} from '../../native/scroll';
import { emitUiIntent } from '../../native/uiIntents';
import type { DiscussionStore } from '../../stores/discussion';
import type { DomainStores } from '../../stores/domains';
import type { TsOverlayStore } from '../../stores/overlay';
import type { PlayerControlsStore } from '../../stores/player/controls';
import type { WatchStore } from '../../stores/watch';
import { DURATION } from '../../theme/motion';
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
import { WATCH_TAB_BAR_HEIGHT, WatchReadingTabs } from './readingTabs';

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
  readonly fullscreenTransitioning?: boolean | Accessor<boolean> | undefined;
};

export interface VideoDetailPageContext {
  readonly address: Accessor<WatchPageAddress>;
  readonly dark: Accessor<boolean>;
  readonly reduced: Accessor<boolean>;
  readonly interactions: InteractionRegistry;
  readonly readingAlphaSlot?: SlotHandle<'scalar'> | undefined;
  readonly fullscreenTransitioning?: boolean | Accessor<boolean> | undefined;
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
  readonly readingAlphaSlot?: SlotHandle<'scalar'> | undefined;
  readonly fullscreenTransitioning?: boolean | Accessor<boolean> | undefined;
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
const STICKY_CORNER_RADIUS_DP = 20;
const WIDE_TOP_FADE_MAX_HEIGHT = 6;

function readFullscreenTransitioning(value: boolean | Accessor<boolean> | undefined): boolean {
  return typeof value === 'function' ? value() === true : value === true;
}

/** Smooth top-corner radius ramp (`20dp -> 0dp` over final 20dp of header fold). */
export function computeStickyCornerRadius(foldY: number, headerH: number): number {
  const safeH = Math.max(0, headerH);
  const start = Math.max(0, safeH - 20);
  const span = safeH - start;
  if (span <= 1e-6) return foldY >= safeH ? 0 : STICKY_CORNER_RADIUS_DP;
  const t = Math.max(0, Math.min(1, (Math.max(0, foldY) - start) / span));
  return STICKY_CORNER_RADIUS_DP * (1 - t);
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
    const stageHeight = Math.max(1, Math.min((width * 9) / 16, availableHeight * 0.52));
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

  const nonFullscreenLayout = computed<WatchLayoutMetrics>(() => {
    const safe = rawSafeInsets();
    return computeWatchLayout({
      width: props.width(),
      viewportHeight: props.viewportHeight(),
      safeTop: safe.top,
      safeBottom: safe.bottom,
      fullscreen: false,
      pip: false,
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
  const isFullscreen = computed(() => layout().mode === 'fullscreen');
  const isFsTransitioning = computed(() =>
    readFullscreenTransitioning(props.fullscreenTransitioning),
  );
  const enteringFullscreenFlight = computed(
    () => proj()?.fullscreen === true && proj()?.pip !== true && isFsTransitioning(),
  );
  const readingLayout = computed<WatchLayoutMetrics>(() =>
    enteringFullscreenFlight() ? nonFullscreenLayout() : layout(),
  );
  const narrow = computed(() => !readingLayout().wide);
  const blockingError = computed<WatchErrorState | null>(() => props.watchStore.errorState());

  const refreshFailure = computed<LoadFailure | null>(() => {
    const f = props.watchStore.loadFailure();
    return f !== null && f.phase === 'refresh' && proj()?.detail !== null ? f : null;
  });

  // Naturally measured WatchInfoHeader height (`H`) inside the single primary ScrollView.
  const measuredInfoHeight = signal<number | null>(null);
  let unobserveInfoHeader: (() => void) | undefined;
  const cleanupInfoObserver = (): void => {
    unobserveInfoHeader?.();
    unobserveInfoHeader = undefined;
  };
  let viewDisposed = false;
  scope.onCleanup(() => {
    viewDisposed = true;
    cleanupInfoObserver();
  });

  const topFadeSlot = createSlot(scope, SlotKind.Scalar, 0);
  const readingBodyHeight = computed(() => Math.max(160, readingLayout().readingHeight));

  const naturalInfoHeight = computed(() => {
    const m = measuredInfoHeight();
    return m !== null && m > 0 ? m : DEFAULT_INFO_HEADER_ESTIMATE;
  });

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
            paint: {
              color: color4f(
                isFullscreen() && !enteringFullscreenFlight() ? '#000000' : palette().bg,
              ),
              antiAlias: true,
            },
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
          const rl = readingLayout();
          if (rl.wide && (!isFullscreen() || enteringFullscreenFlight())) {
            return {
              position: t.Position.Relative,
              display: t.Display.Grid,
              gridTemplateColumns: [t.TrackSizing.fr(1), t.TrackSizing.length(rl.railWidth)],
              gridTemplateRows: [t.TrackSizing.fr(1)],
              padding: { top: t.LengthPercentage.length(rl.safeTop) },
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
      // Narrow black top safe-area filler (ONLY when `safeTop > 0` in narrow non-fullscreen / enter flight)
      Show({
        when: () =>
          (!isFullscreen() || enteringFullscreenFlight()) &&
          !readingLayout().wide &&
          readingLayout().stageTopInset > 0,
        children: () =>
          LimNode({
            style: () => ({
              flexShrink: 0,
              size: {
                width: t.Dimension.percent(1),
                height: t.Dimension.length(readingLayout().stageTopInset),
              },
            }),
            visual: fixed({
              hit: HitMode.IgnoreSubtree,
              underlay: [{ op: 'shape', paint: { color: color4f('#000000'), antiAlias: false } }],
            }),
          }),
      }),
      // Wide right-rail top fade strictly inside the final `min(safeTop, 6)` of the `safeTop` safe area
      // (never overlaps the reading area or occludes the sticky tab bar)
      Show({
        when: () =>
          !isFullscreen() && layout().wide && layout().safeTop > 0 && blockingError() === null,
        children: () =>
          LimNode({
            style: computed<TaffyStyle>(() => {
              const l = layout();
              const fadeH = Math.min(l.safeTop, WIDE_TOP_FADE_MAX_HEIGHT);
              return {
                position: t.Position.Absolute,
                inset: {
                  right: t.LengthPercentageAuto.length(0),
                  top: t.LengthPercentageAuto.length(l.safeTop - fadeH),
                },
                size: {
                  width: t.Dimension.length(l.readingWidth),
                  height: t.Dimension.length(fadeH),
                },
              };
            }),
            visual: (): VisualSpec => {
              const bgHex = palette().bg;
              const fadeH = Math.min(layout().safeTop, WIDE_TOP_FADE_MAX_HEIGHT);
              return {
                hit: HitMode.IgnoreSubtree,
                layer: { opacity: topFadeSlot.handle },
                underlay: [
                  {
                    op: 'shape',
                    paint: {
                      gradient: {
                        kind: 'linear',
                        start: [0, 0],
                        end: [0, fadeH],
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
      // Sibling reading column FIRST in DOM order (Grid col 2 in wide; offset by stageHeight in narrow).
      // Stays mounted at non-fullscreen geometry during fullscreen enter flight so readingAlphaSlot fades 1 -> 0.
      Show({
        when: () => (!isFullscreen() || enteringFullscreenFlight()) && blockingError() === null,
        children: (readScope) => {
          type ThreadPhase = 'closed' | 'opening' | 'open' | 'closing';
          const inThread = computed(
            () =>
              props.watchStore.activeTab() === 'comments' &&
              props.discussionStore.data()?.thread !== null,
          );
          const commentsClosed = computed(() => isDiscussionClosed(props.discussionStore.data()));
          const showOuterComposer = computed(
            () => props.watchStore.activeTab() === 'comments' && !commentsClosed(),
          );
          const activeScrollTabKey = computed(() => {
            const tab = props.watchStore.activeTab();
            return tab === 'queue' ? `queue:${props.watchStore.activeEpisodeList()}` : tab;
          });

          const threadDurationSecs = DURATION.standard / 1000;
          const initialThreadOpen = untrack(inThread);
          const threadPhase = signal<ThreadPhase>(initialThreadOpen ? 'open' : 'closed');
          const threadMatrixSlot = createSlot(
            readScope,
            SlotKind.Matrix,
            initialThreadOpen ? skia().Matrix.identity() : skia().Matrix.translate(20, 0),
          );
          const threadAlphaSlot = createSlot(readScope, SlotKind.Scalar, initialThreadOpen ? 1 : 0);
          const threadMatrixTween = createMatrixTweenController(
            readScope,
            threadMatrixSlot.handle,
            {
              pivot: [0, 0],
              initial: initialThreadOpen ? [1, 1, 0, 0] : [1, 1, 20, 0],
              durationSecs: threadDurationSecs,
              curve: 'ease',
            },
          );
          const threadAlphaTween = createScalarTweenController(readScope, threadAlphaSlot.handle, {
            initial: initialThreadOpen ? 1 : 0,
            durationSecs: threadDurationSecs,
            curve: 'ease',
          });
          let threadRunGen = 0;

          watch(
            readScope,
            () => [inThread(), props.reduced()] as const,
            ([open, isReduced]) => {
              const cur = untrack(threadPhase);
              if (open) {
                if (isReduced) {
                  threadRunGen++;
                  threadPhase('open');
                  threadMatrixTween.snap([1, 1, 0, 0]);
                  threadAlphaTween.snap(1);
                  return;
                }
                if (cur === 'closed') {
                  const gen = ++threadRunGen;
                  threadPhase('opening');
                  threadMatrixTween.start([1, 1, 0, 0], {
                    from: [1, 1, 20, 0],
                    durationSecs: threadDurationSecs,
                    curve: 'ease',
                  });
                  threadAlphaTween.start(
                    1,
                    {
                      from: 0.15,
                      durationSecs: threadDurationSecs,
                      curve: 'ease',
                    },
                    () => {
                      if (gen === threadRunGen && untrack(inThread)) {
                        threadPhase('open');
                      }
                    },
                  );
                } else if (cur === 'closing') {
                  const gen = ++threadRunGen;
                  threadPhase('opening');
                  threadMatrixTween.start([1, 1, 0, 0], {
                    durationSecs: threadDurationSecs,
                    curve: 'ease',
                  });
                  threadAlphaTween.start(
                    1,
                    {
                      durationSecs: threadDurationSecs,
                      curve: 'ease',
                    },
                    () => {
                      if (gen === threadRunGen && untrack(inThread)) {
                        threadPhase('open');
                      }
                    },
                  );
                }
                return;
              }
              if (cur === 'closed') return;
              if (isReduced) {
                threadRunGen++;
                threadPhase('closed');
                threadMatrixTween.snap([1, 1, 20, 0]);
                threadAlphaTween.snap(0);
                return;
              }
              if (cur !== 'closing') {
                const gen = ++threadRunGen;
                threadPhase('closing');
                threadMatrixTween.start([1, 1, -16, 0], {
                  durationSecs: threadDurationSecs,
                  curve: 'ease',
                });
                threadAlphaTween.start(
                  0,
                  {
                    durationSecs: threadDurationSecs,
                    curve: 'ease',
                  },
                  () => {
                    if (gen === threadRunGen && !untrack(inThread)) {
                      threadPhase('closed');
                    }
                  },
                );
              }
            },
            { equals: shallowArrayEqual },
          );

          const mainBranchMounted = computed(() => threadPhase() !== 'open');
          const threadBranchMounted = computed(() => threadPhase() !== 'closed');

          watch(
            readScope,
            () => props.watchStore.projection()?.detail?.videoId ?? '',
            (nextId, prevId) => {
              if (prevId === undefined || nextId === prevId) return;
              if (unobserveInfoHeader !== undefined) {
                markObservedLayoutsDirty();
              } else {
                measuredInfoHeight(null);
              }
            },
          );

          return LimNode(
            {
              style: computed<TaffyStyle>(() => {
                const l = readingLayout();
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
                hit: isFsTransitioning() ? HitMode.IgnoreSubtree : HitMode.PassThroughSelf,
                clip: ClipScope.Children,
                ...(props.readingAlphaSlot !== undefined
                  ? { layer: { opacity: props.readingAlphaSlot } }
                  : {}),
                underlay: [
                  { op: 'shape', paint: { color: color4f(palette().bg), antiAlias: false } },
                ],
              }),
            },
            // Main single-scroll reading branch (mounted when not fully inside Reply Thread Detail)
            Show({
              when: mainBranchMounted,
              children: (mainScope) => {
                const mainScrollSlot = createSlot(mainScope, SlotKind.Vec2, [0, 0]);
                const stickyTabSlot = createSlot(
                  mainScope,
                  SlotKind.Matrix,
                  skia().Matrix.identity(),
                );
                const sheetCornerSlot = createSlot(
                  mainScope,
                  SlotKind.Scalar,
                  STICKY_CORNER_RADIUS_DP,
                );
                const mainScrollCtrlSig = signal<ScrollControllerHandle | null>(null);

                let stickyBinding: DerivedStickyBindingHandle | null = null;
                let cornerRampBinding: DerivedRampBindingHandle | null = null;
                let topFadeBinding: DerivedRampBindingHandle | null = null;
                let scrollUnsub: (() => void) | null = null;
                let restoringScroll = false;
                let suppressProgrammaticJump = false;
                let pendingRestore: { readonly tabKey: string; readonly targetY: number } | null =
                  null;
                let anchoredInitialScroll: {
                  readonly tabKey: string;
                  readonly scrollY: number;
                } | null = null;

                const disposeBindings = (): void => {
                  scrollUnsub?.();
                  scrollUnsub = null;
                  stickyBinding?.dispose();
                  stickyBinding = null;
                  cornerRampBinding?.dispose();
                  cornerRampBinding = null;
                  topFadeBinding?.dispose();
                  topFadeBinding = null;
                  if (!viewDisposed) {
                    try {
                      topFadeSlot.set(0);
                    } catch {
                      // Slot may already be torn down on root unmount.
                    }
                  }
                };

                mainScope.onCleanup(() => {
                  disposeBindings();
                  cleanupInfoObserver();
                  mainScrollCtrlSig(null);
                });

                const scrollViewportHeight = computed(() => {
                  const base = readingBodyHeight();
                  const composerReserve = showOuterComposer()
                    ? COMMENT_COMPOSER_BAR_HEIGHT + 1 + readingLayout().safeBottom
                    : 0;
                  return Math.max(120, base - composerReserve);
                });

                const applyScrollTarget = (
                  tabKey: string,
                  rawTargetY: number,
                  headerH: number,
                  anchorInitial: boolean,
                ): void => {
                  const targetY = Math.max(0, Number.isFinite(rawTargetY) ? rawTargetY : 0);
                  if (anchorInitial) {
                    props.watchStore.recordReadingScroll(tabKey, targetY, headerH);
                    anchoredInitialScroll = targetY > 0 ? { tabKey, scrollY: targetY } : null;
                  }
                  const ctrl = untrack(mainScrollCtrlSig);
                  if (ctrl === null) {
                    pendingRestore = targetY > 0 ? { tabKey, targetY } : null;
                    return;
                  }
                  const snap = ctrl.state();
                  pendingRestore =
                    targetY > 0 && snap.maxOffset[1] + 0.5 < targetY ? { tabKey, targetY } : null;
                  suppressProgrammaticJump = true;
                  restoringScroll = true;
                  try {
                    ctrl.scrollTo([0, targetY]);
                  } finally {
                    restoringScroll = false;
                  }
                };

                const restoreScrollFor = (tabKey: string, headerH: number): void => {
                  const targetY = props.watchStore.computeRestoreScrollY(tabKey, headerH);
                  applyScrollTarget(tabKey, targetY, headerH, false);
                };

                watch(mainScope, activeScrollTabKey, (nextTabKey, prevTabKey) => {
                  if (prevTabKey === undefined || nextTabKey === prevTabKey) return;
                  if (
                    anchoredInitialScroll !== null &&
                    anchoredInitialScroll.tabKey !== nextTabKey
                  ) {
                    anchoredInitialScroll = null;
                  }
                  restoreScrollFor(nextTabKey, untrack(naturalInfoHeight));
                });

                watch(mainScope, naturalInfoHeight, (nextH, prevH) => {
                  if (prevH === undefined || Math.abs(nextH - prevH) <= 0.5) return;
                  stickyBinding?.update(nextH);
                  cornerRampBinding?.update(
                    STICKY_CORNER_RADIUS_DP,
                    0,
                    Math.max(0, nextH - 20),
                    nextH,
                  );
                  const tabKey = untrack(activeScrollTabKey);
                  if (anchoredInitialScroll !== null && anchoredInitialScroll.tabKey === tabKey) {
                    props.watchStore.recordReadingScroll(
                      tabKey,
                      anchoredInitialScroll.scrollY,
                      nextH,
                    );
                  }
                  const ctrl = untrack(mainScrollCtrlSig);
                  if (ctrl === null) return;
                  const snap = ctrl.state();
                  if (snap.dragging) return;
                  const targetY = props.watchStore.computeRestoreScrollY(tabKey, nextH);
                  if (pendingRestore !== null && pendingRestore.tabKey === tabKey) {
                    pendingRestore =
                      targetY > 0 && snap.maxOffset[1] + 0.5 < targetY ? { tabKey, targetY } : null;
                  }
                  if (Math.abs(snap.offset[1] - targetY) > 0.5) {
                    restoreScrollFor(tabKey, nextH);
                  }
                });

                watch(
                  mainScope,
                  () =>
                    [
                      props.watchStore.projection()?.detail?.videoId ?? '',
                      props.watchStore.initialScrollSeq(),
                    ] as const,
                  ([nextId, nextSeq], prev) => {
                    if (prev === undefined) return;
                    const [prevId, prevSeq] = prev;
                    if (nextId === prevId && nextSeq === prevSeq) return;
                    const tabKey = untrack(activeScrollTabKey);
                    const headerH = untrack(naturalInfoHeight);
                    const consumed = props.watchStore.consumeInitialScrollY(tabKey, headerH);
                    if (consumed !== null) {
                      applyScrollTarget(tabKey, consumed, headerH, true);
                      return;
                    }
                    if (nextId !== prevId) {
                      anchoredInitialScroll = null;
                      props.watchStore.resetFoldState();
                      applyScrollTarget(tabKey, 0, headerH, false);
                    }
                  },
                  { equals: shallowArrayEqual },
                );

                const initialTabKey = untrack(activeScrollTabKey);
                const initialHeaderH = untrack(naturalInfoHeight);
                const consumedInitialY = props.watchStore.consumeInitialScrollY(
                  initialTabKey,
                  initialHeaderH,
                );
                const initialY =
                  consumedInitialY !== null
                    ? consumedInitialY
                    : untrack(() =>
                        props.watchStore.computeRestoreScrollY(initialTabKey, initialHeaderH),
                      );
                if (consumedInitialY !== null && consumedInitialY > 0) {
                  anchoredInitialScroll = { tabKey: initialTabKey, scrollY: consumedInitialY };
                  pendingRestore = { tabKey: initialTabKey, targetY: consumedInitialY };
                }

                const externalScroll: VirtualListExternalScroll = {
                  controller: mainScrollCtrlSig,
                  scrollSlot: mainScrollSlot.handle,
                  contentTopOffset: () => naturalInfoHeight() + WATCH_TAB_BAR_HEIGHT,
                  viewportHeight: scrollViewportHeight,
                };

                return LimNode(
                  {
                    style: fixed<TaffyStyle>({
                      position: t.Position.Relative,
                      display: t.Display.Flex,
                      flexDirection: t.FlexDirection.Column,
                      flexGrow: 1,
                      flexShrink: 1,
                      minSize: { height: t.Dimension.length(0) },
                      size: { width: t.Dimension.percent(1), height: t.Dimension.percent(1) },
                    }),
                    visual: fixed({ hit: HitMode.PassThroughSelf }),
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
                            left: readingLayout().infoPadding,
                            right: readingLayout().infoPadding,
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
                  // Single primary ScrollView containing WatchInfoHeader -> Sheet (SelfRRect 20->0) -> Sticky Tabs -> Embedded Tab Content
                  ScrollView(
                    mainScope,
                    {
                      axes: 'vertical',
                      primary: true,
                      scrollSlot: mainScrollSlot.handle,
                      width: fixed('100%'),
                      height: scrollViewportHeight,
                      ...(initialY > 0 ? { initialOffset: [0, initialY] as const } : {}),
                      style: fixed<TaffyStyle>({
                        flexGrow: 1,
                        flexShrink: 1,
                        minSize: { height: t.Dimension.length(0) },
                      }),
                      onScrollController: (ctrl) => {
                        disposeBindings();
                        const H = untrack(naturalInfoHeight);
                        stickyBinding = ctrl.bindStickyTransform(stickyTabSlot.handle, 'y', H);
                        cornerRampBinding = ctrl.bindScrollRamp(
                          sheetCornerSlot.handle,
                          'y',
                          STICKY_CORNER_RADIUS_DP,
                          0,
                          Math.max(0, H - 20),
                          H,
                        );
                        topFadeBinding = ctrl.bindScrollRamp(topFadeSlot.handle, 'y', 0, 1, 0, 16);
                        scrollUnsub = ctrl.subscribe((ev) => {
                          if (restoringScroll) return;
                          if (ev.reason === 'bounds' || ev.reason === 'restore') {
                            if (
                              pendingRestore !== null &&
                              pendingRestore.tabKey === untrack(activeScrollTabKey)
                            ) {
                              const desired = pendingRestore.targetY;
                              const clamped = Math.min(desired, ev.maxOffset[1]);
                              if (ev.maxOffset[1] + 0.5 >= desired) {
                                pendingRestore = null;
                              }
                              if (Math.abs(ev.offset[1] - clamped) > 0.5) {
                                suppressProgrammaticJump = true;
                                restoringScroll = true;
                                try {
                                  ctrl.scrollTo([0, clamped]);
                                } finally {
                                  restoringScroll = false;
                                }
                              }
                            }
                            return;
                          }
                          if (ev.reason === 'jump' && suppressProgrammaticJump) {
                            suppressProgrammaticJump = false;
                            return;
                          }
                          if (ev.reason === 'drag' || ev.reason === 'wheel') {
                            pendingRestore = null;
                            anchoredInitialScroll = null;
                            suppressProgrammaticJump = false;
                          } else if (ev.reason === 'jump') {
                            pendingRestore = null;
                          } else if (ev.reason === 'animation' && pendingRestore !== null) {
                            return;
                          }
                          if (
                            ev.reason === 'drag' ||
                            ev.reason === 'wheel' ||
                            ev.reason === 'animation' ||
                            ev.reason === 'jump'
                          ) {
                            props.watchStore.recordReadingScroll(
                              untrack(activeScrollTabKey),
                              ev.offset[1],
                              untrack(naturalInfoHeight),
                            );
                          }
                        }, 16);
                        mainScrollCtrlSig(ctrl);
                        if (
                          pendingRestore !== null &&
                          pendingRestore.tabKey === untrack(activeScrollTabKey)
                        ) {
                          const desired = pendingRestore.targetY;
                          const snap = ctrl.state();
                          if (snap.maxOffset[1] + 0.5 >= desired) {
                            pendingRestore = null;
                            if (Math.abs(snap.offset[1] - desired) > 0.5) {
                              suppressProgrammaticJump = true;
                              restoringScroll = true;
                              try {
                                ctrl.scrollTo([0, desired]);
                              } finally {
                                restoringScroll = false;
                              }
                            }
                          }
                        }
                      },
                    },
                    // 1. WatchInfoHeader directly in scroll flow (1:1 drag anywhere on header)
                    LimNode(
                      {
                        style: fixed<TaffyStyle>({
                          display: t.Display.Flex,
                          flexDirection: t.FlexDirection.Column,
                          flexShrink: 0,
                          size: { width: t.Dimension.percent(1), height: t.Dimension.auto() },
                        }),
                        visual: fixed({ hit: HitMode.PassThroughSelf }),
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
                      WatchInfoHeader(mainScope, {
                        store: props.watchStore,
                        overlay: props.overlayStore,
                        width: () => readingLayout().readingWidth,
                        paddingX: () => readingLayout().infoPadding,
                        coarse: props.coarse,
                        palette,
                        reduced: props.reduced,
                        interactions: props.interactions,
                      }),
                    ),
                    // 2. Continuous surface Sheet (SelfRRect 20->0) + Sticky 52dp Tab Bar + Embedded Tab Body
                    WatchReadingTabs(mainScope, {
                      store: props.watchStore,
                      discussionStore: props.discussionStore,
                      overlay: props.overlayStore,
                      width: () => readingLayout().readingWidth,
                      viewportHeight: scrollViewportHeight,
                      headerHeight: naturalInfoHeight,
                      paddingX: () => readingLayout().infoPadding,
                      safeBottom: () => (showOuterComposer() ? 0 : readingLayout().safeBottom),
                      narrow,
                      coarse: props.coarse,
                      palette,
                      reduced: props.reduced,
                      interactions: props.interactions,
                      externalScroll,
                      stickyTransformSlot: stickyTabSlot.handle,
                      cornerRadiusSlot: sheetCornerSlot.handle,
                    }),
                  ),
                  // Independent bottom CommentComposer trigger bar OUTSIDE ScrollView (`flexShrink: 0`)
                  Show({
                    when: showOuterComposer,
                    children: (compScope) =>
                      CommentComposerTriggerBar(compScope, {
                        store: props.discussionStore,
                        overlay: props.overlayStore,
                        horizontalPad: () => readingLayout().infoPadding,
                        safeBottom: () => readingLayout().safeBottom,
                        coarse: props.coarse,
                        palette,
                        reduced: props.reduced,
                        interactions: props.interactions,
                      }),
                  }),
                );
              },
            }),
            // Independent Reply Thread Detail branch (`160ms` `+20dp->0 / 0->-16dp` slide + `0.15->1` fade)
            Show({
              when: threadBranchMounted,
              children: (threadScope) =>
                LimNode(
                  {
                    style: fixed<TaffyStyle>({
                      position: t.Position.Absolute,
                      inset: {
                        left: t.LengthPercentageAuto.length(0),
                        top: t.LengthPercentageAuto.length(0),
                        right: t.LengthPercentageAuto.length(0),
                        bottom: t.LengthPercentageAuto.length(0),
                      },
                      display: t.Display.Flex,
                      flexDirection: t.FlexDirection.Column,
                    }),
                    visual: (): VisualSpec => ({
                      hit: HitMode.SelfOnly,
                      zIndex: 4,
                      transform: threadMatrixSlot.handle,
                      ...(threadPhase() !== 'open'
                        ? { layer: { opacity: threadAlphaSlot.handle } }
                        : {}),
                      underlay: [
                        {
                          op: 'shape',
                          paint: { color: color4f(palette().surface), antiAlias: true },
                        },
                      ],
                    }),
                  },
                  CommentThreadPanel(threadScope, {
                    store: props.discussionStore,
                    overlay: props.overlayStore,
                    width: () => readingLayout().readingWidth,
                    height: () => readingLayout().readingHeight,
                    paddingX: () => readingLayout().infoPadding,
                    safeBottom: () => readingLayout().safeBottom,
                    coarse: props.coarse,
                    palette,
                    reduced: props.reduced,
                    interactions: props.interactions,
                    primary: true,
                  }),
                ),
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
            if (enteringFullscreenFlight()) {
              return {
                position: t.Position.Absolute,
                inset: {
                  left: t.LengthPercentageAuto.length(0),
                  top: t.LengthPercentageAuto.length(0),
                },
                size: {
                  width: t.Dimension.length(l.stageWidth),
                  height: t.Dimension.length(l.stageHeight),
                },
              };
            }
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
          visual: (): VisualSpec => ({
            hit: HitMode.PassThroughSelf,
            clip: ClipScope.None,
            ...(!enteringFullscreenFlight()
              ? {
                  underlay: [
                    { op: 'shape', paint: { color: color4f('#000000'), antiAlias: false } },
                  ],
                }
              : {}),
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
    const addr = ctx.address();
    const safe = safeInsets();
    const proj = ctx.stores.watch.projection();
    const fullscreen = proj?.fullscreen === true || addr.fullscreen;
    const pip = proj?.pip === true || addr.pip === true;
    const viewportHeight = addr.viewportHeight > 0 ? addr.viewportHeight : addr.h;
    const watchLayout = computeWatchLayout({
      width: addr.w,
      viewportHeight,
      safeTop: safe.top,
      safeBottom: safe.bottom,
      fullscreen,
      pip,
      drawerSplit: proj?.stage.drawerSplit === true,
    });
    const diam = computePauseBadgeDiameter(
      addr.w,
      watchLayout.stageWidth,
      watchLayout.stageHeight,
      fullscreen,
    );
    const d = dpr();
    return resolveWindowGlassMode(addr.chrome, diam * d * (diam * d));
  });
  const fullscreenTransitioning = computed<boolean>(
    () =>
      readFullscreenTransitioning(ctx.fullscreenTransitioning) ||
      readFullscreenTransitioning(ctx.address().fullscreenTransitioning),
  );

  const node = VideoDetailView(scope, {
    width: () => ctx.address().w,
    viewportHeight: () =>
      ctx.address().viewportHeight > 0 ? ctx.address().viewportHeight : ctx.address().h,
    safeTop: () => safeInsets().top,
    safeBottom: () => safeInsets().bottom,
    safeInsets,
    dpr,
    glassMode,
    ...(ctx.readingAlphaSlot !== undefined ? { readingAlphaSlot: ctx.readingAlphaSlot } : {}),
    fullscreenTransitioning,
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
