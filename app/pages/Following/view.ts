/**
 * Pure TS Signals native page entrypoint for `Following` (`mountFollowingPage`).
 *
 * Keeps the followed-creator strip and 3 feed tabs (`视频` / `全部动态` / `图文`)
 * pinned above the scrollable content viewport, renders video grids via `VirtualGrid` +
 * `VideoCard`, dynamic streams via `VirtualList` + `DynamicPostCard`, unifies `RetryState`
 * across initial/refresh/append phases, and explicitly registers `primaryScroll`.
 */

import {
  For,
  LimNode,
  Show,
  batch,
  computed,
  fixed,
  signal,
  untrack,
  watch,
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import { ClipScope, HitMode, taffy, type TaffyStyle, type VisualSpec } from '@lim/ui-core';
import type { InteractionRegistry } from '@lim/signals-widgets';
import {
  Button,
  Card,
  Column,
  EmptyState,
  Grid,
  Icon,
  RetryState,
  Row,
  ScrollView,
  Skeleton,
  Tabs,
  Text,
  VideoCard,
  VirtualGrid,
  VirtualList,
  createTabContentFade,
  type TabItem,
  type VideoCardAnchorRect,
  type VirtualGridController,
  type VirtualListController,
} from '../../components';
import type { DynamicPostProjection } from '../../contracts/community';
import type { FeedCardProjection } from '../../contracts/feed';
import type { FollowingFeedType, FollowingProjection } from '../../contracts/following';
import { normalizeLoadFailure, type LoadFailure } from '../../contracts/loadFailure';
import type { LoadIssue, PageFrame } from '../../contracts/page';
import type { PageInput } from '../../contracts/sections';
import {
  DynamicPostCard,
  estimateDynamicPostCardHeight,
  type DynamicPostCardCallbacks,
} from '../../features/community/DynamicPostCard';
import { PullRefreshIndicator } from '../../features/videoFeed/PullRefreshIndicator';
import type { ScrollControllerHandle } from '../../native/scroll';
import type { DomainStores } from '../../stores/domains';
import {
  computeFeedGridMetrics,
  computeFeedPlaceholderCount,
  formatFeedCardDuration,
  type FeedGridMetrics,
} from '../../stores/feed';
import { FOLLOWING_FEED_TABS, type FollowingStore } from '../../stores/following';
import {
  HIT_TARGET_MIN,
  NARROW_BREAKPOINT,
  RADIUS,
  TYPOGRAPHY,
  WIDE_BREAKPOINT,
  color4f,
  edgeMargin,
  resolvePalette,
  type ThemePalette,
} from '../../theme/tokens';
import { sanitizeNonNegative } from '../../utils/collections';
import { FollowingUpStrip, upStripHeight } from './upStrip';

export const FOLLOWING_TABS_HEIGHT = 44;
export const FOLLOWING_STREAM_MAX_WIDTH = 736;
export const FOLLOWING_MOBILE_BREAKPOINT = 600;

const EMPTY_VIDEOS: readonly FeedCardProjection[] = Object.freeze([]);
const EMPTY_DYNAMICS: readonly DynamicPostProjection[] = Object.freeze([]);
const DYNAMIC_SKELETON_KEYS: readonly number[] = Object.freeze([0, 1, 2]);
const FOLLOWING_TAB_UNDERLINE_WIDTH: Readonly<Record<FollowingFeedType, number>> = Object.freeze({
  video: 24,
  all: 52,
  draw: 24,
});

export type FollowingTabItem = TabItem<FollowingFeedType> & {
  readonly underlineWidth?: number | undefined;
};

export const FOLLOWING_TABS: readonly FollowingTabItem[] = Object.freeze(
  FOLLOWING_FEED_TABS.map((tab) => ({
    ...tab,
    underlineWidth: FOLLOWING_TAB_UNDERLINE_WIDTH[tab.id],
  })),
);

function FollowingEmptyState(
  scope: Scope,
  props: {
    readonly message: string;
    readonly width: Accessor<number>;
    readonly palette: Accessor<ThemePalette>;
  },
): LimChild {
  return Column(
    scope,
    {
      width: props.width,
      align: 'center',
      justify: 'center',
      shrink: 0,
      style: fixed<TaffyStyle>({
        minSize: { height: taffy().Dimension.length(224) },
      }),
      visual: fixed({ hit: HitMode.IgnoreSubtree }),
    },
    Text(scope, {
      text: fixed(props.message),
      fontSize: fixed(TYPOGRAPHY.label),
      fontWeight: fixed(400),
      color: () => color4f(props.palette().muted),
      align: fixed('center'),
      maxLines: fixed(2),
    }),
  );
}

export type FollowingPageAddress = PageInput & {
  readonly viewportHeight: number;
  readonly failed: boolean;
  readonly generation: string;
};

export interface FollowingPageContext {
  readonly address: Accessor<FollowingPageAddress>;
  readonly dark: Accessor<boolean>;
  readonly reduced: Accessor<boolean>;
  readonly interactions: InteractionRegistry;
  readonly stores: Pick<DomainStores, 'following' | 'overlay'>;
}

export interface MountedFollowingPage {
  readonly node: LimChild;
  readonly sync: (address: FollowingPageAddress) => void;
}

export interface FollowingViewProps {
  readonly width: Accessor<number>;
  readonly height: Accessor<number>;
  readonly viewportHeight: Accessor<number>;
  readonly frame: Accessor<PageFrame>;
  readonly dark: Accessor<boolean>;
  readonly reduced: Accessor<boolean>;
  readonly store: FollowingStore;
  readonly interactions: InteractionRegistry;
  readonly onGridController?: ((ctrl: VirtualGridController) => void) | undefined;
  readonly onListController?: ((ctrl: VirtualListController) => void) | undefined;
  readonly onUpStripController?: ((ctrl: ScrollControllerHandle) => void) | undefined;
}

export function readFollowingFrame(address: FollowingPageAddress): PageFrame {
  const f = address.snapshot?.frame;
  if (f !== undefined && f.width > 0) {
    return {
      x: f.x,
      y: f.y,
      width: f.width,
      height: f.height,
      top: f.top,
      bottom: f.bottom,
    };
  }
  const projected = address.snapshot?.followingData?.frame;
  if (projected !== undefined && projected.width > 0) {
    return {
      x: projected.x,
      y: projected.y,
      width: projected.width,
      height: projected.height,
      top: projected.top,
      bottom: projected.bottom,
    };
  }
  const w = Math.max(1, sanitizeNonNegative(address.w, 1));
  const h = Math.max(1, sanitizeNonNegative(address.h, 1));
  const edge = edgeMargin(w);
  const rail = w > NARROW_BREAKPOINT && !address.fullscreen ? 60 + edge : 0;
  const left = Math.min(w * 0.5, edge + rail + sanitizeNonNegative(address.safeLeft));
  const right = Math.min(w * 0.5, edge + sanitizeNonNegative(address.safeRight));
  const available = Math.max(1, w - left - right);
  const limit = w < WIDE_BREAKPOINT ? 1032 : 1248;
  const contentWidth = Math.min(available, limit);
  const x = left + (available - contentWidth) * 0.5;
  const top = sanitizeNonNegative(address.top);
  const y = Math.min(h, top + edge);
  return {
    x,
    y,
    width: contentWidth,
    height: Math.max(1, h - y),
    top,
    bottom: Math.min(
      Math.max(0, h - y),
      sanitizeNonNegative(address.bottom) + sanitizeNonNegative(address.mini),
    ),
  };
}

export function toFollowingProjection(address: FollowingPageAddress): FollowingProjection {
  const projected = address.snapshot?.followingData;
  if (projected !== undefined && projected !== null) {
    return projected;
  }
  const snap = address.snapshot;
  const rawFeedType = address.params?.feedType;
  const feedType: FollowingFeedType =
    rawFeedType === 'all' || rawFeedType === 'draw' ? rawFeedType : 'video';
  const rawHostMid = address.params?.hostMid;
  const hostMid =
    typeof rawHostMid === 'string' && rawHostMid.trim() !== '0'
      ? rawHostMid.trim()
      : typeof rawHostMid === 'number' && Number.isSafeInteger(rawHostMid) && rawHostMid > 0
        ? String(rawHostMid)
        : '';
  return {
    frame: readFollowingFrame(address),
    authenticated: snap?.authenticated === true,
    authKnown: snap !== undefined,
    loginPrompt: snap !== undefined && snap.authenticated !== true,
    portalLoading: false,
    feedType,
    hostMid,
    creators: [],
    videos: [],
    dynamics: [],
    loading: snap?.pending ?? address.loading,
    pending: false,
    appending: false,
    hasMore: snap?.next === true,
    issues: [],
  };
}

export function estimateDynamicCardHeight(post: DynamicPostProjection, narrow: boolean): number {
  return estimateDynamicPostCardHeight(post, narrow);
}

function FollowingIssueBanner(
  scope: Scope,
  props: {
    readonly issue: Accessor<LoadIssue>;
    readonly width: Accessor<number>;
    readonly palette: Accessor<ThemePalette>;
    readonly reduced: Accessor<boolean>;
    readonly interactions: InteractionRegistry;
    readonly onRetry: () => void;
  },
): LimChild {
  const t = taffy();

  const visual = (): VisualSpec => {
    const p = props.palette();
    return {
      shape: { kind: 'SelfRRect', radius: RADIUS.thumb },
      hit: HitMode.PassThroughSelf,
      underlay: [
        { op: 'shape', paint: { color: color4f(p.surface), antiAlias: true } },
        {
          op: 'shape',
          geometry: { kind: 'SelfRRect', radius: RADIUS.thumb, inset: 0.5 },
          paint: {
            style: 'Stroke',
            strokeWidth: 1,
            color: color4f(p.line),
            antiAlias: true,
          },
        },
      ],
    };
  };

  return LimNode(
    {
      style: computed<TaffyStyle>(() => ({
        display: t.Display.Flex,
        flexDirection: t.FlexDirection.Row,
        alignItems: t.AlignItems.Center,
        gap: { width: t.LengthPercentage.length(10) },
        padding: {
          left: t.LengthPercentage.length(12),
          right: t.LengthPercentage.length(10),
          top: t.LengthPercentage.length(8),
          bottom: t.LengthPercentage.length(8),
        },
        flexShrink: 0,
        size: { width: t.Dimension.length(props.width()) },
      })),
      visual,
    },
    Icon(scope, {
      name: fixed('alert-circle'),
      size: fixed(18),
      color: () => color4f(props.palette().danger),
    }),
    Column(
      scope,
      { grow: 1, shrink: 1, minWidth: 0, gap: 2 },
      Text(scope, {
        text: () => `${props.issue().label}加载失败`,
        fontSize: fixed(13),
        fontWeight: fixed(500),
        color: () => color4f(props.palette().ink),
        maxLines: fixed(1),
        ellipsis: fixed(true),
      }),
      Show({
        when: () => {
          const d = props.issue().detail.trim();
          return d.length > 0 ? d : null;
        },
        children: (detailScope, detailText) =>
          Text(detailScope, {
            text: detailText,
            fontSize: fixed(TYPOGRAPHY.micro),
            fontWeight: fixed(400),
            color: () => color4f(props.palette().muted),
            maxLines: fixed(2),
            ellipsis: fixed(true),
          }),
      }),
    ),
    Button(scope, {
      variant: 'secondary',
      label: fixed('重试'),
      minHitHeight: HIT_TARGET_MIN,
      fontSize: fixed(13),
      pressInScroll: true,
      palette: props.palette,
      interactions: props.interactions,
      reduced: props.reduced,
      onClick: props.onRetry,
    }),
  );
}

function buildVideoSkeletonGrid(
  scope: Scope,
  metrics: Accessor<FeedGridMetrics>,
  contentWidth: Accessor<number>,
  palette: Accessor<ThemePalette>,
): LimChild {
  const softColor = computed(() => color4f(palette().soft));
  const placeholderKeys = computed<readonly number[]>(() => {
    const count = computeFeedPlaceholderCount(metrics().columns, 8);
    return Array.from({ length: count }, (_, i) => i);
  });

  return Grid(
    scope,
    {
      columns: () => metrics().columns,
      columnGap: () => metrics().columnGap,
      rowGap: () => metrics().rowGap,
      width: contentWidth,
      style: fixed({ flexShrink: 0 }),
    },
    For({
      each: placeholderKeys,
      key: (idx) => idx,
      children: (cardScope) => {
        const cardW = computed(() => metrics().cardWidth);
        const coverH = computed(() => metrics().coverHeight);
        return Column(
          cardScope,
          {
            width: cardW,
            shrink: 0,
            visual: fixed({ hit: HitMode.IgnoreSubtree }),
          },
          Skeleton(cardScope, {
            width: cardW,
            height: coverH,
            radius: fixed(RADIUS.cover),
            color: softColor,
          }),
          Column(
            cardScope,
            { width: cardW, gap: 6, padding: { top: 10 }, shrink: 0 },
            Skeleton(cardScope, {
              width: cardW,
              height: fixed(13),
              radius: fixed(6),
              color: softColor,
            }),
            Skeleton(cardScope, {
              width: () => Math.max(1, cardW() * 0.72),
              height: fixed(13),
              radius: fixed(6),
              color: softColor,
            }),
            Skeleton(cardScope, {
              width: () => Math.max(1, cardW() * 0.48),
              height: fixed(11),
              radius: fixed(5.5),
              color: softColor,
            }),
          ),
        );
      },
    }),
  );
}

function buildDynamicSkeletonList(
  scope: Scope,
  streamWidth: Accessor<number>,
  palette: Accessor<ThemePalette>,
): LimChild {
  const softColor = computed(() => color4f(palette().soft));
  return Column(
    scope,
    {
      width: streamWidth,
      gap: 14,
      shrink: 0,
      visual: fixed({ hit: HitMode.IgnoreSubtree }),
    },
    For({
      each: () => DYNAMIC_SKELETON_KEYS,
      key: (idx) => idx,
      children: (itemScope) =>
        Card(
          itemScope,
          {
            palette,
            width: streamWidth,
            radius: fixed(RADIUS.card),
            outlined: fixed(true),
            padding: fixed(18),
            style: fixed({ flexShrink: 0, gap: { height: taffy().LengthPercentage.length(12) } }),
          },
          Row(
            itemScope,
            { align: 'center', gap: 12 },
            Skeleton(itemScope, {
              width: fixed(38),
              height: fixed(38),
              radius: fixed(19),
              color: softColor,
            }),
            Column(
              itemScope,
              { gap: 6, grow: 1 },
              Skeleton(itemScope, {
                width: fixed(128),
                height: fixed(14),
                radius: fixed(6),
                color: softColor,
              }),
              Skeleton(itemScope, {
                width: fixed(84),
                height: fixed(11),
                radius: fixed(5),
                color: softColor,
              }),
            ),
          ),
          Skeleton(itemScope, {
            width: fixed('100%'),
            height: fixed(14),
            radius: fixed(6),
            color: softColor,
          }),
          Skeleton(itemScope, {
            width: fixed('100%'),
            height: fixed(120),
            radius: fixed(RADIUS.thumb),
            color: softColor,
          }),
        ),
    }),
  );
}

export function FollowingView(scope: Scope, props: FollowingViewProps): LimChild {
  const t = taffy();
  const palette = computed(() => resolvePalette(props.dark()));
  const narrow = computed(() => props.width() <= FOLLOWING_MOBILE_BREAKPOINT);
  const contentWidth = computed(() => Math.max(1, props.frame().width));
  const leftPad = computed(() => Math.max(0, props.frame().x));
  const rightPad = computed(() => Math.max(0, props.width() - props.frame().x - contentWidth()));
  const streamWidth = computed(() => Math.min(FOLLOWING_STREAM_MAX_WIDTH, contentWidth()));
  const streamLeftPad = computed(() =>
    Math.max(0, props.frame().x + (contentWidth() - streamWidth()) * 0.5),
  );
  const streamRightPad = computed(() =>
    Math.max(0, props.width() - streamLeftPad() - streamWidth()),
  );
  const stripSectionGap = computed(() => (narrow() ? 16 : 18));
  const pinnedHeaderHeight = computed(() => {
    const f = props.frame();
    if (props.store.showLoginGate()) {
      return f.y;
    }
    return f.y + upStripHeight(narrow()) + stripSectionGap() + FOLLOWING_TABS_HEIGHT;
  });
  const bodyViewportHeight = computed(() =>
    Math.max(1, props.viewportHeight() - pinnedHeaderHeight()),
  );

  const gridMetrics = computed<FeedGridMetrics>(() =>
    computeFeedGridMetrics(props.width(), contentWidth(), false, false),
  );

  const initialFailure = computed<LoadFailure | null>(() => {
    const f = props.store.loadFailure();
    return f?.phase === 'initial' ? f : null;
  });
  const refreshFailure = computed<LoadFailure | null>(() => {
    const f = props.store.loadFailure();
    return f?.phase === 'refresh' ? f : null;
  });
  const appendFailure = computed<LoadFailure | null>(() => {
    const f = props.store.loadFailure();
    return f?.phase === 'append' ? f : null;
  });

  const tabContentFade = createTabContentFade(
    scope,
    props.store.contentTransitionKey,
    props.reduced,
  );

  const activePullScrollCtrl = signal<ScrollControllerHandle | null>(null);
  const pullEnabled = computed(() => !props.store.showLoginGate() && !props.store.loading());

  let gridCtrl: VirtualGridController | null = null;
  let listCtrl: VirtualListController | null = null;
  let lastResetToken = untrack(props.store.scrollResetToken);

  scope.onCleanup(() => {
    activePullScrollCtrl(null);
    gridCtrl = null;
    listCtrl = null;
  });

  watch(scope, props.store.feedType, (nextType) => {
    const targetOffset = untrack(props.store.initialScrollY);
    if (nextType !== 'video') {
      listCtrl?.scrollToOffset(targetOffset, false);
    }
  });

  watch(scope, props.store.scrollResetToken, (nextToken) => {
    if (nextToken <= lastResetToken) {
      lastResetToken = nextToken;
      return;
    }
    lastResetToken = nextToken;
    const animated = !untrack(props.reduced);
    if (untrack(props.store.feedType) === 'video') {
      gridCtrl?.scrollToOffset(0, animated);
    } else {
      listCtrl?.scrollToOffset(0, animated);
    }
  });

  const videoItems = computed<readonly FeedCardProjection[]>(() =>
    initialFailure() === null && props.store.mode() === 'videos'
      ? props.store.videos()
      : EMPTY_VIDEOS,
  );
  const dynamicItems = computed<readonly DynamicPostProjection[]>(() =>
    initialFailure() === null && props.store.mode() === 'dynamics'
      ? props.store.dynamics()
      : EMPTY_DYNAMICS,
  );

  const dynamicCallbacks: DynamicPostCardCallbacks = {
    onOpenAuthor: (mid) => props.store.openAuthor(mid),
    onOpenCard: (dynamicId) => props.store.openDynamic(dynamicId),
    onOpenVideo: (dynamicId, orig) => props.store.openDynamicVideo(dynamicId, orig),
    onOpenImage: (dynamicId, index, orig) => props.store.openDynamicImage(dynamicId, index, orig),
    onOpenRichLink: (dynamicId, urlIndex, orig) =>
      props.store.openDynamicRichLink(dynamicId, urlIndex, orig),
    onOpenVideoLink: (videoId) => props.store.openDynamicVideoLink(videoId),
    onOpenAttachment: (dynamicId, attachmentIndex, orig) =>
      props.store.openDynamicAttachment(dynamicId, attachmentIndex, orig),
    onOpenComments: (dynamicId) => props.store.openDynamicComments(dynamicId),
    onToggleLike: (dynamicId, liked) => props.store.toggleDynamicLike(dynamicId, liked),
    onOpenMenu: (post, anchor) => props.store.openDynamicMenu(post, anchor),
  };

  const renderStatusHeader = (headerScope: Scope, bannerWidth: Accessor<number>): LimChild =>
    Column(
      headerScope,
      {
        width: bannerWidth,
        gap: 10,
        shrink: 0,
        visual: fixed({ hit: HitMode.PassThroughSelf }),
      },
      Show({
        when: refreshFailure,
        children: (refreshScope) =>
          Column(
            refreshScope,
            {
              width: bannerWidth,
              padding: { bottom: 8 },
              shrink: 0,
              visual: fixed({ hit: HitMode.PassThroughSelf }),
            },
            RetryState(refreshScope, {
              failure: refreshFailure,
              onRetry: () => props.store.retry('refresh'),
              busy: props.store.loading,
              width: bannerWidth,
              palette,
              interactions: props.interactions,
              reduced: props.reduced,
              pressInScroll: true,
            }),
          ),
      }),
      Show({
        when: () => initialFailure() === null && props.store.issues().length > 0,
        children: (issuesScope) =>
          Column(
            issuesScope,
            {
              width: bannerWidth,
              gap: 8,
              padding: { bottom: 12 },
              shrink: 0,
              visual: fixed({ hit: HitMode.PassThroughSelf }),
            },
            For({
              each: () =>
                props.store.issues().map((issue, idx) => ({
                  key: `${idx}:${issue.label}`,
                  issue,
                })),
              key: (entry) => entry.key,
              children: (rowScope, entry) =>
                FollowingIssueBanner(rowScope, {
                  issue: () => entry().issue,
                  width: bannerWidth,
                  palette,
                  reduced: props.reduced,
                  interactions: props.interactions,
                  onRetry: () => props.store.refresh(),
                }),
            }),
          ),
      }),
    );

  const buildLoginGateBody = (gateScope: Scope): LimChild =>
    ScrollView(
      gateScope,
      {
        axes: 'vertical',
        primary: true,
        width: props.width,
        height: bodyViewportHeight,
      },
      Column(
        gateScope,
        {
          width: props.width,
          align: 'center',
          justify: 'center',
          padding: computed(() => ({
            top: 24,
            left: leftPad(),
            right: rightPad(),
            bottom: props.frame().bottom + 24,
          })),
          style: computed<TaffyStyle>(() => ({
            minSize: { height: t.Dimension.length(Math.max(260, bodyViewportHeight() * 0.72)) },
          })),
          visual: fixed({ hit: HitMode.PassThroughSelf }),
        },
        Card(
          gateScope,
          {
            palette,
            radius: fixed(RADIUS.card),
            outlined: fixed(true),
            style: fixed({
              flexShrink: 0,
              size: { width: t.Dimension.percent(1) },
              maxSize: { width: t.Dimension.length(420) },
            }),
          },
          EmptyState(gateScope, {
            icon: fixed('users'),
            title: fixed('登录后查看关注动态'),
            description: fixed('登录后查看关注 UP 主的最新投稿与动态'),
            actionLabel: fixed('去登录'),
            onAction: () => props.store.goLogin(),
            palette,
            interactions: props.interactions,
            reduced: props.reduced,
          }),
        ),
      ),
    );

  const buildVideoFeedBody = (videoScope: Scope): LimChild => {
    const initialOffset = untrack(props.store.initialScrollY);
    videoScope.onCleanup(() => {
      if (gridCtrl !== null && untrack(activePullScrollCtrl) === gridCtrl.nativeController()) {
        activePullScrollCtrl(null);
      }
      gridCtrl = null;
    });
    return VirtualGrid<FeedCardProjection>(videoScope, {
      items: videoItems,
      keyOf: (card) =>
        card.mediaKey.length > 0 ? `${card.mediaKey}:${card.index}` : `video:${card.index}`,
      columns: () => gridMetrics().columns,
      columnGap: () => gridMetrics().columnGap,
      rowGap: () => gridMetrics().rowGap,
      rowHeight: () => gridMetrics().rowHeight,
      overscanRows: 1,
      primary: true,
      pull: true,
      pullEnabled,
      onPullRefresh: () => props.store.refresh(),
      width: props.width,
      viewportHeight: bodyViewportHeight,
      ...(initialOffset > 0 ? { initialOffset } : {}),
      padding: computed(() => ({
        top: 16,
        left: leftPad(),
        right: rightPad(),
        bottom: props.frame().bottom + 24,
      })),
      onEndReached: () => props.store.loadMore(),
      onController: (ctrl) => {
        gridCtrl = ctrl;
        activePullScrollCtrl(ctrl.nativeController());
        props.onGridController?.(ctrl);
      },
      header: (headerScope) => renderStatusHeader(headerScope, contentWidth),
      renderItem: (itemScope, card) => {
        const cardData = untrack(card);
        const hasAuthor = cardData.authorId.trim().length > 0 && cardData.authorId.trim() !== '0';
        return LimNode(
          {
            style: computed<TaffyStyle>(() => ({
              display: t.Display.Flex,
              flexShrink: 0,
              size: {
                width: t.Dimension.length(gridMetrics().cardWidth),
                height: t.Dimension.length(gridMetrics().rowHeight),
              },
            })),
            visual: fixed({ hit: HitMode.PassThroughSelf }),
          },
          VideoCard(itemScope, {
            width: () => gridMetrics().cardWidth,
            coverAsset: () => card().coverAsset,
            title: () => card().title,
            author: () => card().author,
            mediaKey: () => card().mediaKey,
            playCount: () => card().playCount,
            duration: () => formatFeedCardDuration(card().durationMs),
            publishDate: () => card().publishTs,
            progress: () => card().progress,
            coarse: props.store.coarse,
            palette,
            interactions: props.interactions,
            reduced: props.reduced,
            onClick: () => props.store.openVideo(untrack(card).index),
            ...(hasAuthor
              ? {
                  onAuthorClick: () => props.store.openAuthor(untrack(card).authorId),
                }
              : {}),
            ...(cardData.mediaKey.trim().length > 0 && cardData.canOpenMenu !== false
              ? {
                  onContextMenu: (anchor: VideoCardAnchorRect) => {
                    const cur = untrack(card);
                    if (cur.mediaKey.trim().length === 0 || cur.canOpenMenu === false) return;
                    props.store.openCardMenu(cur, [
                      anchor.x,
                      anchor.y,
                      anchor.width,
                      anchor.height,
                    ]);
                  },
                }
              : {}),
          }),
        );
      },
      footer: (footerScope) =>
        Column(
          footerScope,
          {
            width: contentWidth,
            shrink: 0,
            visual: fixed({ hit: HitMode.PassThroughSelf }),
          },
          Show({
            when: initialFailure,
            children: (retryScope) =>
              RetryState(retryScope, {
                failure: initialFailure,
                onRetry: () => props.store.retry('initial'),
                busy: props.store.loading,
                width: contentWidth,
                palette,
                interactions: props.interactions,
                reduced: props.reduced,
                pressInScroll: true,
              }),
          }),
          Show({
            when: () => initialFailure() === null && props.store.mode() === 'skeleton',
            children: (skelScope) =>
              buildVideoSkeletonGrid(skelScope, gridMetrics, contentWidth, palette),
          }),
          Show({
            when: () => initialFailure() === null && props.store.mode() === 'empty',
            children: (emptyScope) =>
              FollowingEmptyState(emptyScope, {
                message: '关注列表暂时没有新的视频投稿',
                width: contentWidth,
                palette,
              }),
          }),
          Show({
            when: appendFailure,
            children: (appendScope) =>
              Column(
                appendScope,
                {
                  width: contentWidth,
                  padding: { top: 16, bottom: 8 },
                  shrink: 0,
                  visual: fixed({ hit: HitMode.PassThroughSelf }),
                },
                RetryState(appendScope, {
                  failure: appendFailure,
                  onRetry: () => props.store.retry('append'),
                  busy: props.store.appending,
                  width: contentWidth,
                  palette,
                  interactions: props.interactions,
                  reduced: props.reduced,
                  pressInScroll: true,
                }),
              ),
          }),
          Show({
            when: () =>
              initialFailure() === null &&
              appendFailure() === null &&
              props.store.mode() === 'videos' &&
              (props.store.appending() || !props.store.hasMore()),
            children: (endScope) =>
              Row(
                endScope,
                {
                  width: contentWidth,
                  align: 'center',
                  justify: 'center',
                  padding: { top: 20, bottom: 8 },
                  shrink: 0,
                  visual: fixed({ hit: HitMode.IgnoreSubtree }),
                },
                Text(endScope, {
                  text: () => (props.store.appending() ? '正在加载…' : '已浏览全部内容'),
                  fontSize: fixed(TYPOGRAPHY.micro),
                  fontWeight: fixed(400),
                  color: () => color4f(palette().muted),
                  align: fixed('center'),
                  maxLines: fixed(1),
                }),
              ),
          }),
        ),
    });
  };

  const buildDynamicFeedBody = (dynScope: Scope): LimChild => {
    const initialOffset = untrack(props.store.initialScrollY);
    dynScope.onCleanup(() => {
      if (listCtrl !== null && untrack(activePullScrollCtrl) === listCtrl.nativeController()) {
        activePullScrollCtrl(null);
      }
      listCtrl = null;
    });
    return VirtualList<DynamicPostProjection>(dynScope, {
      items: dynamicItems,
      keyOf: (post, idx) => (post.id.length > 0 ? post.id : `dyn:${idx}`),
      itemHeightOf: (post) => estimateDynamicCardHeight(post, narrow()),
      primary: true,
      pull: true,
      pullEnabled,
      onPullRefresh: () => props.store.refresh(),
      width: props.width,
      viewportHeight: bodyViewportHeight,
      gap: 14,
      overscan: 3,
      ...(initialOffset > 0 ? { initialOffset } : {}),
      padding: computed(() => ({
        top: 16,
        left: streamLeftPad(),
        right: streamRightPad(),
        bottom: props.frame().bottom + 24,
      })),
      onEndReached: () => props.store.loadMore(),
      onController: (ctrl) => {
        listCtrl = ctrl;
        activePullScrollCtrl(ctrl.nativeController());
        props.onListController?.(ctrl);
      },
      header: (headerScope) => renderStatusHeader(headerScope, streamWidth),
      renderItem: (itemScope, post) =>
        DynamicPostCard(itemScope, {
          post,
          narrow,
          coarse: props.store.coarse,
          cardWidth: streamWidth,
          palette,
          reduced: props.reduced,
          interactions: props.interactions,
          callbacks: dynamicCallbacks,
        }),
      footer: (footerScope) =>
        Column(
          footerScope,
          {
            width: streamWidth,
            shrink: 0,
            visual: fixed({ hit: HitMode.PassThroughSelf }),
          },
          Show({
            when: initialFailure,
            children: (retryScope) =>
              RetryState(retryScope, {
                failure: initialFailure,
                onRetry: () => props.store.retry('initial'),
                busy: props.store.loading,
                width: streamWidth,
                palette,
                interactions: props.interactions,
                reduced: props.reduced,
                pressInScroll: true,
              }),
          }),
          Show({
            when: () => initialFailure() === null && props.store.mode() === 'skeleton',
            children: (skelScope) => buildDynamicSkeletonList(skelScope, streamWidth, palette),
          }),
          Show({
            when: () => initialFailure() === null && props.store.mode() === 'empty',
            children: (emptyScope) =>
              FollowingEmptyState(emptyScope, {
                message: '关注动态暂时为空',
                width: streamWidth,
                palette,
              }),
          }),
          Show({
            when: appendFailure,
            children: (appendScope) =>
              Column(
                appendScope,
                {
                  width: streamWidth,
                  padding: { top: 16, bottom: 8 },
                  shrink: 0,
                  visual: fixed({ hit: HitMode.PassThroughSelf }),
                },
                RetryState(appendScope, {
                  failure: appendFailure,
                  onRetry: () => props.store.retry('append'),
                  busy: props.store.appending,
                  width: streamWidth,
                  palette,
                  interactions: props.interactions,
                  reduced: props.reduced,
                  pressInScroll: true,
                }),
              ),
          }),
          Show({
            when: () =>
              initialFailure() === null &&
              appendFailure() === null &&
              props.store.mode() === 'dynamics' &&
              (props.store.appending() || !props.store.hasMore()),
            children: (endScope) =>
              Row(
                endScope,
                {
                  width: streamWidth,
                  align: 'center',
                  justify: 'center',
                  padding: { top: 20, bottom: 8 },
                  shrink: 0,
                  visual: fixed({ hit: HitMode.IgnoreSubtree }),
                },
                Text(endScope, {
                  text: () => (props.store.appending() ? '加载更多…' : '已经到底了'),
                  fontSize: fixed(TYPOGRAPHY.micro),
                  fontWeight: fixed(400),
                  color: () => color4f(palette().muted),
                  align: fixed('center'),
                  maxLines: fixed(1),
                }),
              ),
          }),
        ),
    });
  };

  return Column(
    scope,
    {
      width: props.width,
      height: props.viewportHeight,
      style: fixed({
        position: t.Position.Absolute,
        inset: {
          left: t.LengthPercentageAuto.length(0),
          top: t.LengthPercentageAuto.length(0),
        },
      }),
      visual: fixed({ hit: HitMode.PassThroughSelf }),
    },
    Show({
      when: () => !props.store.showLoginGate(),
      fallback: (spacerScope) =>
        Column(spacerScope, {
          width: props.width,
          height: () => props.frame().y,
          shrink: 0,
          visual: fixed({ hit: HitMode.IgnoreSubtree }),
        }),
      children: (headerScope) =>
        Column(
          headerScope,
          {
            width: props.width,
            padding: computed(() => ({
              top: props.frame().y,
              left: leftPad(),
              right: rightPad(),
            })),
            shrink: 0,
            visual: fixed({ hit: HitMode.PassThroughSelf }),
          },
          FollowingUpStrip(headerScope, {
            creators: props.store.creators,
            activeHostMid: props.store.hostMid,
            portalLoading: props.store.portalLoading,
            width: contentWidth,
            narrow,
            palette,
            reduced: props.reduced,
            interactions: props.interactions,
            onOpenRelations: () => props.store.openRelations(),
            onOpenAuthor: (mid) => props.store.openAuthor(mid),
            onScrollController: props.onUpStripController,
          }),
          Column(
            headerScope,
            {
              width: contentWidth,
              padding: computed(() => ({ top: stripSectionGap() })),
              shrink: 0,
              visual: fixed({ hit: HitMode.PassThroughSelf }),
            },
            Tabs<FollowingFeedType>(headerScope, {
              items: () => FOLLOWING_TABS,
              activeId: props.store.feedType,
              onSelect: (nextType) => props.store.selectFeedType(nextType),
              height: FOLLOWING_TABS_HEIGHT,
              variant: 'underline',
              layout: 'compact',
              gap: 28,
              fontSize: 16,
              palette,
              interactions: props.interactions,
              reduced: props.reduced,
            }),
          ),
        ),
    }),
    Column(
      scope,
      {
        width: props.width,
        height: bodyViewportHeight,
        shrink: 0,
        style: fixed<TaffyStyle>({
          position: t.Position.Relative,
        }),
        visual: () => ({
          hit: HitMode.PassThroughSelf,
          clip: ClipScope.Children,
          ...(tabContentFade.active() ? { layer: { opacity: tabContentFade.handle } } : {}),
        }),
      },
      Show({
        when: props.store.showLoginGate,
        fallback: () =>
          Show({
            when: () => props.store.feedType() === 'video',
            fallback: buildDynamicFeedBody,
            children: buildVideoFeedBody,
          }),
        children: buildLoginGateBody,
      }),
      Show({
        when: () => !props.store.showLoginGate(),
        children: (pullScope) =>
          PullRefreshIndicator(pullScope, {
            controller: activePullScrollCtrl,
            width: props.width,
            topOffset: () => 0,
            palette,
            reduced: props.reduced,
          }),
      }),
    ),
  );
}

export function mountFollowingPage(scope: Scope, ctx: FollowingPageContext): MountedFollowingPage {
  const store = ctx.stores.following;
  const initial = untrack(ctx.address);
  batch(() => {
    store.sync(toFollowingProjection(initial), normalizeLoadFailure(initial.loadFailure));
  });

  const node = FollowingView(scope, {
    width: () => ctx.address().w,
    height: () => ctx.address().h,
    viewportHeight: () => ctx.address().viewportHeight,
    frame: () => readFollowingFrame(ctx.address()),
    dark: ctx.dark,
    reduced: ctx.reduced,
    store,
    interactions: ctx.interactions,
  });

  return {
    node,
    sync(address: FollowingPageAddress): void {
      batch(() => {
        store.sync(toFollowingProjection(address), normalizeLoadFailure(address.loadFailure));
      });
    },
  };
}
