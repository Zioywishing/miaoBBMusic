/**
 * Pure TS Signals `VideoDetail` / `Player` native page view (`mountVideoDetailPage`).
 *
 * Responsive three-breakpoint geometry (`docs/ui-guidelines.md`):
 * - Fullscreen / PiP (`fullscreen || pip`): full-viewport `PlayerStageView` (`radius = 0`),
 *   reading column unmounted with zero placeholder.
 * - Narrow (`w <= 750`): black top safe-area fusion + top 16:9 stage (max 52% height,
 *   `radius = 0`) + independent scrollable reading region below.
 * - Wide (`w > 750`): left scrollable column (rounded 16:9 `PlayerStageView` +
 *   `WatchInfoHeader`) + fixed right reading rail (`368 dp` for `750 < w < 1280`,
 *   `416 dp` for `w >= 1280`) hosting `WatchReadingTabs` with active `primaryScroll`.
 */

import { ClipScope, HitMode, taffy, type TaffyStyle } from '@lim/ui-core';
import {
  LimNode,
  Show,
  computed,
  fixed,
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
  Divider,
  EmptyState,
  IconActionButton,
  RetryState,
  Row,
  ScrollView,
  Text,
} from '../../components';
import { normalizeLoadFailure, type LoadFailure } from '../../contracts/loadFailure';
import type { PageFrame } from '../../contracts/page';
import type { PlayerStageProjection } from '../../contracts/player';
import type { PageInput, Snapshot } from '../../contracts/sections';
import type { WatchErrorState, WatchProjection } from '../../contracts/watch';
import { PlayerStageView } from '../../features/playback/PlayerStageView';
import { syncFeedCardMenuFacts } from '../../features/videoCard/feedMenu';
import { emitUiIntent } from '../../native/uiIntents';
import type { DiscussionStore } from '../../stores/discussion';
import type { DomainStores } from '../../stores/domains';
import type { TsOverlayStore } from '../../stores/overlay';
import type { PlayerControlsStore } from '../../stores/player/controls';
import type { WatchStore } from '../../stores/watch';
import {
  HIT_TARGET_MIN,
  NARROW_BREAKPOINT,
  RADIUS,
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

/** Pure three-breakpoint responsive layout calculator for `VideoDetail` / `Player`. */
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
      readingWidth: width,
      readingHeight: Math.max(1, availableHeight - stageHeight - safeBottom),
      availableHeight,
      infoPadding: SPACING.lg,
    };
  }

  const isWide = width >= WIDE_BREAKPOINT;
  const railWidth = isWide ? WATCH_RAIL_WIDE_WIDTH : WATCH_RAIL_MEDIUM_WIDTH;
  const infoPadding = isWide ? SPACING.xxl : SPACING.xl;
  const mainWidth = Math.max(240, width - railWidth);
  const stageWidth = Math.max(160, mainWidth - infoPadding * 2);
  const stageHeight = Math.max(
    120,
    Math.min(Math.floor((stageWidth * 9) / 16), Math.floor(availableHeight * 0.68)),
  );
  const readingHeight = Math.max(1, availableHeight - safeBottom);

  return {
    mode: isWide ? 'wide' : 'medium',
    wide: true,
    readingMounted: true,
    safeTop,
    safeBottom,
    stageTopInset: safeTop,
    railWidth,
    mainWidth,
    stageWidth,
    stageHeight,
    stageRadius: RADIUS.cover,
    readingWidth: railWidth,
    readingHeight,
    availableHeight: readingHeight,
    infoPadding,
  };
}

function resolveWatchFrame(address: WatchPageAddress): PageFrame {
  const f = address.snapshot?.frame;
  const top = Math.max(0, f?.top ?? address.top);
  const bottom = Math.max(0, f?.bottom ?? address.bottom);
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
    return { ...projected, frame, fullscreen: projected.fullscreen || address.fullscreen };
  }
  const snap = address.snapshot;
  const loadFailure = normalizeLoadFailure(address.loadFailure);
  return {
    frame,
    route: address.route === 'player' ? 'player' : 'detail',
    authenticated: snap?.authenticated === true,
    loading: address.loading && loadFailure === null,
    pending: snap?.pending === true,
    supplemented: false,
    attached: snap?.attached === true,
    fullscreen: address.fullscreen,
    pip: false,
    coarse: address.coarse === true,
    loadFailure,
    errorState:
      loadFailure !== null && !address.loading
        ? { kind: 'network', retryable: loadFailure.retryable }
        : null,
    stage: {
      ...DEFAULT_STAGE_PROJECTION,
      fullscreen: address.fullscreen,
      coarse: address.coarse === true,
      reduced: address.reduced,
      safeTop: frame.top,
      safeBottom: frame.bottom,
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

  const layout = computed<WatchLayoutMetrics>(() => {
    const p = proj();
    return computeWatchLayout({
      width: props.width(),
      viewportHeight: props.viewportHeight(),
      safeTop: props.safeTop(),
      safeBottom: props.safeBottom(),
      fullscreen: p?.fullscreen === true,
      pip: p?.pip === true,
      drawerSplit: p?.stage.drawerSplit === true,
    });
  });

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

  const renderStage = (stageScope: Scope): LimChild =>
    PlayerStageView(stageScope, {
      stage: stageProj,
      controls: props.playerControlsStore,
      palette,
      interactions: props.interactions,
      reduced: props.reduced,
      width: () => layout().stageWidth,
      height: () => layout().stageHeight,
      radius: () => layout().stageRadius,
      mediaKey: () => props.watchStore.projection()?.detail?.videoId ?? '',
      onBack: () => props.watchStore.back(),
      onOpenDrawer: (section) => props.watchStore.openDrawer(section),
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
        width: props.width,
        height: props.viewportHeight,
        padding: () => ({ top: layout().safeTop, bottom: layout().safeBottom }),
        visual: () => ({
          hit: HitMode.PassThroughSelf,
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

  const narrowInfoBaseHeight = computed(() =>
    Math.max(
      120,
      Math.floor(layout().readingHeight * (props.watchStore.infoExpanded() ? 0.46 : 0.36)),
    ),
  );
  const narrowCollapseScrollY = signal(0);
  watch(
    scope,
    () => props.watchStore.projection()?.detail?.videoId ?? '',
    () => {
      narrowCollapseScrollY(0);
    },
  );
  const narrowCollapsedHeaderHeight = computed(() => {
    const maxH = narrowInfoBaseHeight();
    const offset = Math.max(0, Math.min(maxH, narrowCollapseScrollY()));
    return Math.max(0, Math.round(maxH - offset));
  });
  const narrowTabsHeight = computed(() =>
    Math.max(160, layout().readingHeight - narrowCollapsedHeaderHeight()),
  );
  const narrowReadingTopRadius = computed(() => (narrowCollapsedHeaderHeight() > 1 ? 12 : 0));
  const wideInfoScrollHeight = computed(() =>
    Math.max(120, layout().availableHeight - layout().stageHeight - SPACING.md),
  );

  return LimNode(
    {
      style: computed<TaffyStyle>(() => ({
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
    Show({
      when: isFullscreen,
      children: renderStage,
      fallback: () =>
        Show({
          when: blockingError,
          children: renderBlockingError,
          fallback: () =>
            Show({
              when: () => layout().wide,
              fallback: (narrowScope) =>
                Column(
                  narrowScope,
                  {
                    width: '100%',
                    height: props.viewportHeight,
                    visual: fixed({ hit: HitMode.PassThroughSelf }),
                  },
                  Show({
                    when: () => layout().stageTopInset > 0,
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
                          underlay: [
                            { op: 'shape', paint: { color: color4f('#000000'), antiAlias: false } },
                          ],
                        }),
                      }),
                  }),
                  renderStage(narrowScope),
                  Show({
                    when: () => refreshFailure() !== null,
                    children: (rfScope) =>
                      Column(
                        rfScope,
                        {
                          width: '100%',
                          padding: { left: SPACING.lg, right: SPACING.lg, top: SPACING.xs },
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
                  LimNode(
                    {
                      style: computed<TaffyStyle>(() => ({
                        display: t.Display.Flex,
                        flexDirection: t.FlexDirection.Column,
                        flexShrink: 0,
                        size: {
                          width: t.Dimension.percent(1),
                          height: t.Dimension.length(narrowCollapsedHeaderHeight()),
                        },
                      })),
                      visual: fixed({
                        clip: ClipScope.Children,
                        hit: HitMode.PassThroughSelf,
                      }),
                    },
                    ScrollView(
                      narrowScope,
                      {
                        axes: 'vertical',
                        primary: false,
                        width: fixed('100%'),
                        height: narrowInfoBaseHeight,
                      },
                      WatchInfoHeader(narrowScope, {
                        store: props.watchStore,
                        overlay: props.overlayStore,
                        width: () => layout().readingWidth,
                        paddingX: () => layout().infoPadding,
                        palette,
                        reduced: props.reduced,
                        interactions: props.interactions,
                      }),
                    ),
                  ),
                  Show({
                    when: () => narrowCollapsedHeaderHeight() > 0,
                    children: (divScope) => Divider(divScope, { palette }),
                  }),
                  LimNode(
                    {
                      style: computed<TaffyStyle>(() => ({
                        display: t.Display.Flex,
                        flexDirection: t.FlexDirection.Column,
                        flexShrink: 0,
                        size: {
                          width: t.Dimension.percent(1),
                          height: t.Dimension.length(narrowTabsHeight()),
                        },
                      })),
                      visual: () => {
                        const r = narrowReadingTopRadius();
                        return {
                          ...(r > 0
                            ? {
                                shape: { kind: 'SelfRRect' as const, radius: r },
                                clip: ClipScope.Children,
                              }
                            : {}),
                          hit: HitMode.PassThroughSelf,
                        };
                      },
                    },
                    WatchReadingTabs(narrowScope, {
                      store: props.watchStore,
                      discussionStore: props.discussionStore,
                      overlay: props.overlayStore,
                      width: () => layout().readingWidth,
                      height: narrowTabsHeight,
                      paddingX: () => layout().infoPadding,
                      narrow,
                      coarse: props.coarse,
                      primary: true,
                      palette,
                      reduced: props.reduced,
                      interactions: props.interactions,
                      onScrollOffsetChange: (y) => {
                        narrowCollapseScrollY(Math.max(0, y));
                      },
                    }),
                  ),
                ),
              children: (wideScope) =>
                Row(
                  wideScope,
                  {
                    width: '100%',
                    height: props.viewportHeight,
                    padding: () => ({ top: layout().safeTop, bottom: layout().safeBottom }),
                    visual: fixed({ hit: HitMode.PassThroughSelf }),
                  },
                  Column(
                    wideScope,
                    {
                      width: () => layout().mainWidth,
                      height: () => layout().availableHeight,
                      shrink: 0,
                      visual: fixed({ hit: HitMode.PassThroughSelf }),
                    },
                    Column(
                      wideScope,
                      {
                        width: '100%',
                        shrink: 0,
                        padding: () => ({
                          top: SPACING.md,
                          left: layout().infoPadding,
                          right: layout().infoPadding,
                        }),
                        visual: fixed({ hit: HitMode.PassThroughSelf }),
                      },
                      Show({
                        when: () => refreshFailure() !== null,
                        children: (rfScope) =>
                          Column(
                            rfScope,
                            { width: '100%', padding: { bottom: SPACING.sm } },
                            RetryState(rfScope, {
                              failure: refreshFailure,
                              onRetry: () => props.watchStore.retry('refresh'),
                              palette,
                              interactions: props.interactions,
                              reduced: props.reduced,
                            }),
                          ),
                      }),
                      renderStage(wideScope),
                    ),
                    ScrollView(
                      wideScope,
                      {
                        axes: 'vertical',
                        primary: false,
                        width: () => layout().mainWidth,
                        height: wideInfoScrollHeight,
                      },
                      WatchInfoHeader(wideScope, {
                        store: props.watchStore,
                        overlay: props.overlayStore,
                        width: () => layout().mainWidth,
                        paddingX: () => layout().infoPadding,
                        palette,
                        reduced: props.reduced,
                        interactions: props.interactions,
                      }),
                    ),
                  ),
                  LimNode({
                    style: () => ({
                      flexShrink: 0,
                      size: {
                        width: t.Dimension.length(1),
                        height: t.Dimension.length(layout().availableHeight),
                      },
                    }),
                    visual: () => ({
                      hit: HitMode.IgnoreSubtree,
                      underlay: [
                        {
                          op: 'shape',
                          paint: { color: color4f(palette().line), antiAlias: false },
                        },
                      ],
                    }),
                  }),
                  WatchReadingTabs(wideScope, {
                    store: props.watchStore,
                    discussionStore: props.discussionStore,
                    overlay: props.overlayStore,
                    width: () => layout().readingWidth,
                    height: () => layout().readingHeight,
                    paddingX: () => layout().infoPadding,
                    narrow,
                    coarse: props.coarse,
                    primary: true,
                    palette,
                    reduced: props.reduced,
                    interactions: props.interactions,
                  }),
                ),
            }),
        }),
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

  const node = VideoDetailView(scope, {
    width: () => ctx.address().w,
    viewportHeight: () =>
      ctx.address().viewportHeight > 0 ? ctx.address().viewportHeight : ctx.address().h,
    safeTop: () => ctx.address().snapshot?.frame?.top ?? ctx.address().top,
    safeBottom: () => ctx.address().snapshot?.frame?.bottom ?? ctx.address().bottom,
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
