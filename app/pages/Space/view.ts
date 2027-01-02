/**
 * Pure TS Signals native page entrypoint for `Space` (`mountSpacePage`).
 *
 * - Standalone relations (`standalone && (tab === 'followings' || tab === 'followers')`)
 *   render `SpaceRelationsPanel` (`asSheet: false`).
 * - Main space tabs share one primary `VirtualGrid` so `ProfileHeaderCard` and
 *   `Tabs` never remount during tab switches while video grids virtualize cleanly.
 * - Obtains singleton `ctx.stores.space` from `NativePageContext.stores`.
 */

import { contentFrame } from '../../components/ContentFrame';
import {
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
import { HitMode, taffy, type TaffyStyle } from '@lim/ui-core';
import type { InteractionRegistry } from '@lim/signals-widgets';
import {
  Button,
  Card,
  Column,
  EmptyState,
  Icon,
  Menu,
  RetryState,
  Row,
  Skeleton,
  Text,
  VirtualGrid,
  VirtualList,
  createTabContentFade,
  type MenuItemSpec,
  type RectBox,
  type TabItem,
  type VirtualGridController,
  type VirtualListController,
} from '../../components';
import { FilterPills } from '../../components/Tabs';
import type { DynamicPostProjection } from '../../contracts/community';
import { normalizeLoadFailure, type LoadFailure } from '../../contracts/loadFailure';
import type { FeedCardProjection } from '../../contracts/feed';
import type { PageFrame } from '../../contracts/page';
import type { PageInput } from '../../contracts/sections';
import type { SpaceOrder, SpaceProjection, SpaceTab } from '../../contracts/space';
import { resolveWindowSafeInsets, type WindowSafeInsets } from '../../contracts/window';
import {
  DynamicPostCard,
  estimateDynamicPostCardHeight,
} from '../../features/community/DynamicPostCard';
import { ProfileHeaderCard } from '../../features/community/ProfileHeaderCard';
import { SpaceRelationsPanel } from '../../features/community/SpaceRelationsPanel';
import type { DomainStores } from '../../stores/domains';
import type { SpaceStore } from '../../stores/space';
import {
  HIT_TARGET_MIN,
  NARROW_BREAKPOINT,
  RADIUS,
  SPACING,
  TYPOGRAPHY,
  color4f,
  edgeMargin,
  resolvePalette,
  type ThemePalette,
} from '../../theme/tokens';
import { readPageFrame, sanitizeNonNegative } from '../../utils/collections';
import {
  SpaceClipCardItem,
  SpaceClipSkeletonGrid,
  SpaceVideosFilterBar,
  computeSpaceClipMetrics,
  spaceClipEmptyText,
  spaceClipFooterText,
} from './clipsSection';
import { SpaceFoldersSection } from './foldersSection';

export type MainSpaceTab = 'videos' | 'collections' | 'favorites' | 'dynamics' | 'coins' | 'likes';

export const SPACE_MAIN_TABS: readonly TabItem<MainSpaceTab>[] = Object.freeze([
  { id: 'videos', label: '投稿' },
  { id: 'collections', label: '合集' },
  { id: 'favorites', label: '收藏' },
  { id: 'dynamics', label: '动态' },
  { id: 'coins', label: '投币' },
  { id: 'likes', label: '点赞' },
]);

export type SpacePageAddress = PageInput & {
  readonly viewportHeight: number;
  readonly failed: boolean;
  readonly generation: string;
};

export interface SpacePageContext {
  readonly address: Accessor<SpacePageAddress>;
  readonly dark: Accessor<boolean>;
  readonly reduced: Accessor<boolean>;
  readonly interactions: InteractionRegistry;
  readonly stores: Pick<DomainStores, 'space'>;
}

export interface MountedSpacePage {
  readonly node: LimChild;
  readonly sync: (address: SpacePageAddress) => void;
}

export interface SpaceViewProps {
  readonly width: Accessor<number>;
  readonly height: Accessor<number>;
  readonly viewportHeight: Accessor<number>;
  readonly frame: Accessor<PageFrame>;
  readonly safeInsets?: Accessor<WindowSafeInsets> | undefined;
  readonly coarse: Accessor<boolean>;
  readonly dark: Accessor<boolean>;
  readonly reduced: Accessor<boolean>;
  readonly store: SpaceStore;
  readonly interactions: InteractionRegistry;
  readonly onGridController?: ((ctrl: VirtualGridController) => void) | undefined;
  readonly onDynamicsController?: ((ctrl: VirtualListController) => void) | undefined;
}

const EMPTY_VIDEOS: readonly FeedCardProjection[] = Object.freeze([]);
const DYNAMIC_SKELETONS = [0, 1, 2] as const;

function readSpaceInitialScrollY(data: SpaceProjection | null | undefined): number {
  const raw = (data as unknown as { readonly initialScrollY?: unknown } | null | undefined)
    ?.initialScrollY;
  return typeof raw === 'number' && Number.isFinite(raw) && raw > 0 ? raw : 0;
}

function readSpaceResetToken(data: SpaceProjection | null | undefined): number {
  const raw = (data as unknown as { readonly scrollResetToken?: unknown } | null | undefined)
    ?.scrollResetToken;
  return typeof raw === 'number' && Number.isFinite(raw) && raw > 0 ? Math.floor(raw) : 0;
}

export function resolveSpaceFrame(address: SpacePageAddress): PageFrame {
  if (address.snapshot?.frame !== undefined) {
    return readPageFrame(address);
  }
  const safe = resolveWindowSafeInsets(address);
  const margin = edgeMargin(address.w);
  const left = margin + safe.left;
  const right = margin + safe.right;
  const top = Math.max(sanitizeNonNegative(address.top), safe.top);
  const bottom = Math.max(
    sanitizeNonNegative(address.bottom) + sanitizeNonNegative(address.mini),
    safe.bottom,
  );
  const vpH = address.viewportHeight > 0 ? address.viewportHeight : address.h;
  return {
    x: left,
    y: top,
    width: Math.max(1, sanitizeNonNegative(address.w) - left - right),
    height: Math.max(1, sanitizeNonNegative(vpH) - top),
    top,
    bottom,
  };
}

function isVideoTab(tab: SpaceTab): boolean {
  return tab === 'videos' || tab === 'coins' || tab === 'likes';
}

function isMainSpaceTab(tab: SpaceTab): tab is MainSpaceTab {
  return tab !== 'followings' && tab !== 'followers';
}

function privacyCopyForTab(tab: SpaceTab): { readonly title: string; readonly hint: string } {
  if (tab === 'favorites') {
    return {
      title: '该 UP 主未公开收藏夹',
      hint: '该用户已隐藏收藏夹，受隐私设置保护',
    };
  }
  if (tab === 'likes') {
    return { title: '该用户已隐藏最近点赞的视频', hint: '受对方空间隐私设置保护' };
  }
  if (tab === 'coins') {
    return { title: '该用户已隐藏最近投币的视频', hint: '受对方空间隐私设置保护' };
  }
  return { title: '该用户已隐藏空间内容', hint: '受对方空间隐私设置保护' };
}

function LocalErrorNotice(
  scope: Scope,
  props: {
    readonly title: string;
    readonly message: Accessor<string>;
    readonly onRetry: () => void;
    readonly showLogin?: Accessor<boolean> | undefined;
    readonly onGoLogin?: (() => void) | undefined;
    readonly palette: Accessor<ThemePalette>;
    readonly interactions: InteractionRegistry;
    readonly reduced: Accessor<boolean>;
  },
): LimChild {
  const t = taffy();
  return Card(
    scope,
    {
      palette: props.palette,
      radius: RADIUS.thumb,
      outlined: true,
      padding: { top: 12, bottom: 12, left: 16, right: 16 },
      style: fixed({ flexShrink: 0, size: { width: t.Dimension.percent(1) } }),
    },
    Row(
      scope,
      { align: 'center', justify: 'between', wrap: true, gap: SPACING.md, width: '100%' },
      Column(
        scope,
        { gap: 2, grow: 1, shrink: 1, minWidth: 0 },
        Text(scope, {
          text: fixed(props.title),
          fontSize: fixed(TYPOGRAPHY.label),
          fontWeight: fixed(600),
          color: () => color4f(props.palette().ink),
          maxLines: fixed(1),
        }),
        Text(scope, {
          text: props.message,
          fontSize: fixed(TYPOGRAPHY.micro),
          fontWeight: fixed(400),
          color: () => color4f(props.palette().muted),
          maxLines: fixed(2),
        }),
      ),
      Row(
        scope,
        { align: 'center', gap: SPACING.sm, visual: fixed({ hit: HitMode.PassThroughSelf }) },
        Button(scope, {
          variant: 'secondary',
          label: fixed('重试'),
          icon: fixed('refresh'),
          minHitHeight: HIT_TARGET_MIN,
          palette: props.palette,
          interactions: props.interactions,
          reduced: props.reduced,
          pressInScroll: true,
          onClick: props.onRetry,
        }),
        Show({
          when: () => props.showLogin?.() === true && props.onGoLogin !== undefined,
          children: (loginScope) =>
            Button(loginScope, {
              variant: 'primary',
              label: fixed('去登录'),
              minHitHeight: HIT_TARGET_MIN,
              palette: props.palette,
              interactions: props.interactions,
              reduced: props.reduced,
              pressInScroll: true,
              onClick: () => props.onGoLogin?.(),
            }),
        }),
      ),
    ),
  );
}

function DynamicsSkeleton(scope: Scope, palette: Accessor<ThemePalette>): LimChild {
  const softColor = computed(() => color4f(palette().soft));
  return Column(
    scope,
    { width: '100%', gap: SPACING.md, shrink: 0, visual: fixed({ hit: HitMode.IgnoreSubtree }) },
    ...DYNAMIC_SKELETONS.map(() =>
      Card(
        scope,
        {
          palette,
          radius: RADIUS.card,
          outlined: true,
          padding: 16,
          style: fixed({
            flexShrink: 0,
            size: { width: taffy().Dimension.percent(1) },
            gap: { height: taffy().LengthPercentage.length(12) },
          }),
        },
        Row(
          scope,
          { align: 'center', gap: 10 },
          Skeleton(scope, {
            width: fixed(36),
            height: fixed(36),
            radius: fixed(18),
            color: softColor,
          }),
          Skeleton(scope, {
            width: fixed(120),
            height: fixed(14),
            radius: fixed(6),
            color: softColor,
          }),
        ),
        Skeleton(scope, {
          width: fixed('100%'),
          height: fixed(14),
          radius: fixed(6),
          color: softColor,
        }),
        Skeleton(scope, {
          width: fixed(220),
          height: fixed(14),
          radius: fixed(6),
          color: softColor,
        }),
        Skeleton(scope, {
          width: fixed('100%'),
          height: fixed(120),
          radius: fixed(RADIUS.thumb),
          color: softColor,
        }),
      ),
    ),
  );
}

export function SpaceView(scope: Scope, props: SpaceViewProps): LimChild {
  const t = taffy();
  const palette = computed(() => resolvePalette(props.dark()));
  const frame = computed(() =>
    contentFrame(props.width(), props.frame(), Infinity, props.safeInsets?.()),
  );
  const contentWidth = computed(() => frame().contentWidth);
  const isNarrow = computed(() => props.width() <= NARROW_BREAKPOINT);
  const clipMetrics = computed(() => computeSpaceClipMetrics(props.width(), contentWidth()));

  const isStandaloneRelations = computed(() => {
    const cur = props.store.data();
    return cur !== null && cur.standalone && (cur.tab === 'followings' || cur.tab === 'followers');
  });

  const activeTab = computed<SpaceTab>(() => props.store.data()?.tab ?? 'videos');
  const activeMainTab = computed<MainSpaceTab>(() => {
    const tab = activeTab();
    return isMainSpaceTab(tab) ? tab : 'videos';
  });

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

  const contentFadeSlot = createTabContentFade(
    scope,
    computed(() => {
      const cur = props.store.data();
      return `${cur?.tab ?? 'videos'}:${cur?.order ?? 'pubdate'}`;
    }),
    props.reduced,
  );

  let gridCtrl: VirtualGridController | null = null;
  let dynamicsListCtrl: VirtualListController | null = null;
  let tabSwitched = false;
  let lastResetToken = readSpaceResetToken(untrack(props.store.data));
  const initialScrollOffset = readSpaceInitialScrollY(untrack(props.store.data));
  const profileMenuMounted = signal(false);
  const profileMenuAnchor = signal<RectBox | null>(null);
  const profileMenuKey = signal(0);

  const openProfileOverflowMenu = (anchor: readonly [number, number, number, number]): void => {
    batch(() => {
      profileMenuMounted(true);
      profileMenuKey(untrack(profileMenuKey) + 1);
      profileMenuAnchor({
        x: anchor[0],
        y: anchor[1],
        width: anchor[2],
        height: anchor[3],
      });
    });
  };

  const dismissProfileOverflowMenu = (): void => {
    profileMenuAnchor(null);
  };

  const profileMenuItems = computed<readonly MenuItemSpec[]>(() => {
    const cur = props.store.data();
    const blocked = cur?.profileBlocked === true;
    return [
      {
        key: blocked ? 'unblock' : 'block',
        label: blocked ? '取消屏蔽' : '屏蔽此 UP 主',
        icon: 'ban',
        danger: !blocked,
        group: 0,
      },
    ];
  });

  const EMPTY_DYNAMICS: readonly DynamicPostProjection[] = Object.freeze([]);
  const spaceDynamics = computed<readonly DynamicPostProjection[]>(() => {
    const cur = props.store.data();
    if (
      initialFailure() !== null ||
      cur === null ||
      cur.privacyHidden ||
      cur.feedError !== null ||
      cur.tab !== 'dynamics'
    ) {
      return EMPTY_DYNAMICS;
    }
    return cur.dynamics;
  });

  watch(scope, activeTab, () => {
    tabSwitched = true;
    profileMenuAnchor(null);
    gridCtrl?.scrollToOffset(0, false);
    dynamicsListCtrl?.scrollToOffset(0, false);
  });

  watch(
    scope,
    () => readSpaceResetToken(props.store.data()),
    (nextToken) => {
      if (nextToken <= lastResetToken) {
        lastResetToken = nextToken;
        return;
      }
      lastResetToken = nextToken;
      const animated = !untrack(props.reduced);
      if (untrack(activeTab) === 'dynamics') {
        dynamicsListCtrl?.scrollToOffset(0, animated);
      } else {
        gridCtrl?.scrollToOffset(0, animated);
      }
    },
  );

  const rootStyle = computed<TaffyStyle>(() => ({
    display: t.Display.Flex,
    position: t.Position.Absolute,
    flexDirection: t.FlexDirection.Column,
    inset: {
      left: t.LengthPercentageAuto.length(0),
      top: t.LengthPercentageAuto.length(0),
    },
    size: {
      width: t.Dimension.length(Math.max(1, props.width())),
      height: t.Dimension.length(Math.max(1, props.viewportHeight())),
    },
  }));

  const gridPadding = computed(() => {
    const f = props.frame();
    const safe = props.safeInsets?.();
    return {
      left: frame().leftPad,
      right: frame().rightPad,
      top: Math.max(0, f.y, safe?.top ?? 0),
      bottom: Math.max(0, f.bottom, safe?.bottom ?? 0) + 20,
    };
  });

  const gridVideos = computed<readonly FeedCardProjection[]>(() => {
    const cur = props.store.data();
    if (
      cur === null ||
      !isVideoTab(cur.tab) ||
      cur.privacyHidden ||
      cur.feedError !== null ||
      initialFailure() !== null
    ) {
      return EMPTY_VIDEOS;
    }
    return cur.videos;
  });

  const dynamicCallbacks = {
    onOpenAuthor: (mid: string) => props.store.openAuthor(mid),
    onOpenCard: (dynamicId: string) => props.store.openDynamic(dynamicId),
    onOpenVideo: (dynamicId: string, orig?: boolean) =>
      props.store.openDynamicVideo(dynamicId, orig),
    onOpenImage: (dynamicId: string, index: number, orig?: boolean) =>
      props.store.openDynamicImage(dynamicId, index, orig),
    onOpenRichLink: (dynamicId: string, urlIndex: number, orig?: boolean) =>
      props.store.openDynamicRichLink(dynamicId, urlIndex, orig),
    onOpenVideoLink: (videoId: string) => props.store.openDynamicVideoLink(videoId),
    onOpenAttachment: (dynamicId: string, attachmentIndex: number, orig?: boolean) =>
      props.store.openDynamicAttachment(dynamicId, attachmentIndex, orig),
    onOpenComments: (dynamicId: string) => props.store.openDynamicComments(dynamicId),
    onToggleLike: (dynamicId: string, liked: boolean) =>
      props.store.toggleDynamicLike(dynamicId, liked),
    onOpenMenu: (
      post: Parameters<SpaceStore['openDynamicMenu']>[0],
      anchor?: Parameters<SpaceStore['openDynamicMenu']>[1],
    ) => props.store.openDynamicMenu(post, anchor),
  };

  return LimNode(
    {
      style: rootStyle,
      visual: fixed({ hit: HitMode.PassThroughSelf }),
    },
    Show({
      when: isStandaloneRelations,
      children: (relScope) =>
        Column(
          relScope,
          {
            width: props.width,
            height: props.viewportHeight,
            padding: () => ({
              top: Math.max(0, props.frame().y, props.safeInsets?.().top ?? 0),
            }),
            visual: fixed({ hit: HitMode.PassThroughSelf }),
          },
          SpaceRelationsPanel(relScope, {
            data: props.store.data,
            store: props.store,
            width: props.width,
            height: () =>
              Math.max(
                120,
                props.viewportHeight() -
                  Math.max(0, props.frame().y, props.safeInsets?.().top ?? 0),
              ),
            safeBottom: () => Math.max(props.frame().bottom, props.safeInsets?.().bottom ?? 0),
            coarse: props.coarse,
            palette,
            reduced: props.reduced,
            interactions: props.interactions,
            asSheet: false,
          }),
        ),
      fallback: (_mainScope) => {
        const renderSpaceHeader = (headerScope: Scope): LimChild =>
          Column(
            headerScope,
            {
              width: contentWidth,
              gap: SPACING.lg,
              padding: { bottom: SPACING.lg },
              shrink: 0,
              visual: fixed({ hit: HitMode.PassThroughSelf }),
            },
            ProfileHeaderCard(headerScope, {
              profile: () => props.store.data()?.profile ?? null,
              loading: () => props.store.data()?.loading === true,
              isSelf: () => props.store.data()?.isSelf === true,
              authenticated: () => props.store.data()?.authenticated === true,
              pending: () => props.store.data()?.pending === true,
              profileBlocked: () => props.store.data()?.profileBlocked ?? null,
              narrow: isNarrow,
              coarse: props.coarse,
              palette,
              reduced: props.reduced,
              interactions: props.interactions,
              onOpenRelations: (tab) => props.store.openRelations(tab, false),
              onToggleFollow: (mid, following, name) =>
                props.store.toggleFollow(mid, following, name),
              onOpenGroups: (mid) => props.store.openGroups(mid),
              onToggleBlock: (mid, blocked, name) => props.store.toggleBlock(mid, blocked, name),
              onOpenOverflowMenu: openProfileOverflowMenu,
            }),
            Show({
              when: () => {
                const err = props.store.data()?.profileError;
                return err !== null && err !== undefined && err.length > 0 ? err : null;
              },
              children: (errScope, msg) =>
                LocalErrorNotice(errScope, {
                  title: '个人资料加载失败',
                  message: msg,
                  onRetry: () => props.store.retryProfile(),
                  palette,
                  interactions: props.interactions,
                  reduced: props.reduced,
                }),
            }),
            Show({
              when: refreshFailure,
              children: (refScope) =>
                RetryState(refScope, {
                  failure: refreshFailure,
                  onRetry: () => props.store.retry('refresh'),
                  busy: () => props.store.data()?.loading === true,
                  width: contentWidth,
                  palette,
                  interactions: props.interactions,
                  reduced: props.reduced,
                  pressInScroll: true,
                }),
            }),
            FilterPills<MainSpaceTab>(headerScope, {
              items: () => SPACE_MAIN_TABS,
              activeId: activeMainTab,
              onSelect: (tab) => props.store.selectTab(tab),
              height: untrack(props.coarse) || untrack(isNarrow) ? HIT_TARGET_MIN : 36,
              width: contentWidth,
              palette,
              interactions: props.interactions,
              reduced: props.reduced,
            }),
            Show({
              when: () => activeMainTab() === 'videos',
              children: (filterScope) =>
                SpaceVideosFilterBar(filterScope, {
                  order: () => props.store.data()?.order ?? 'pubdate',
                  keyword: () => props.store.data()?.keyword ?? '',
                  isSelf: () => props.store.data()?.isSelf === true,
                  mobile: isNarrow,
                  coarse: props.coarse,
                  palette,
                  reduced: props.reduced,
                  interactions: props.interactions,
                  onSelectOrder: (order) => props.store.setOrder(order),
                  onSubmitKeyword: (kw) => props.store.setKeyword(kw),
                }),
            }),
            Show({
              when: () => {
                const err = props.store.data()?.feedError;
                return err !== null && err !== undefined && err.length > 0 ? err : null;
              },
              children: (feedErrScope, msg) =>
                LocalErrorNotice(feedErrScope, {
                  title: '空间内容加载失败',
                  message: msg,
                  onRetry: () => props.store.retryFeed(),
                  showLogin: () => props.store.data()?.authenticated === false,
                  onGoLogin: () => props.store.goLogin(),
                  palette,
                  interactions: props.interactions,
                  reduced: props.reduced,
                }),
            }),
          );

        return Show({
          when: () => activeTab() === 'dynamics',
          children: (dynTabScope) => {
            const dynInitialOffset = !tabSwitched
              ? Math.max(initialScrollOffset, readSpaceInitialScrollY(untrack(props.store.data)))
              : 0;
            return VirtualList<DynamicPostProjection>(dynTabScope, {
              items: spaceDynamics,
              keyOf: (post, idx) => (post.id.length > 0 ? post.id : `dyn:${idx}`),
              itemHeightOf: (post) => estimateDynamicPostCardHeight(post, untrack(isNarrow)),
              primary: true,
              width: props.width,
              viewportHeight: props.viewportHeight,
              ...(dynInitialOffset > 0 ? { initialOffset: dynInitialOffset } : {}),
              padding: gridPadding,
              gap: SPACING.md,
              overscan: 3,
              onController: (ctrl) => {
                dynamicsListCtrl = ctrl;
                props.onDynamicsController?.(ctrl);
              },
              onEndReached: () => {
                const cur = untrack(props.store.data);
                if (cur === null || !cur.hasMore || cur.loading || cur.appending) return;
                if (untrack(appendFailure) !== null) return;
                props.store.loadMore();
              },
              header: renderSpaceHeader,
              renderItem: (cardScope, postAcc) =>
                DynamicPostCard(cardScope, {
                  post: postAcc,
                  narrow: isNarrow,
                  coarse: props.coarse,
                  palette,
                  reduced: props.reduced,
                  interactions: props.interactions,
                  callbacks: dynamicCallbacks,
                }),
              footer: (dynFooterScope) =>
                Column(
                  dynFooterScope,
                  {
                    width: contentWidth,
                    gap: SPACING.md,
                    shrink: 0,
                    visual: fixed({ hit: HitMode.PassThroughSelf }),
                  },
                  Show({
                    when: initialFailure,
                    children: (retryScope) =>
                      RetryState(retryScope, {
                        failure: initialFailure,
                        onRetry: () => props.store.retry('initial'),
                        busy: () => props.store.data()?.loading === true,
                        width: contentWidth,
                        palette,
                        interactions: props.interactions,
                        reduced: props.reduced,
                        pressInScroll: true,
                      }),
                  }),
                  Show({
                    when: () =>
                      initialFailure() === null && props.store.data()?.privacyHidden === true,
                    children: (privScope) => {
                      const copy = computed(() => privacyCopyForTab(activeTab()));
                      return Column(
                        privScope,
                        { width: contentWidth, align: 'center', padding: { top: 24, bottom: 24 } },
                        Card(
                          privScope,
                          {
                            palette,
                            radius: RADIUS.card,
                            outlined: true,
                            padding: { top: 28, bottom: 28, left: 20, right: 20 },
                            style: fixed({
                              alignItems: t.AlignItems.Center,
                              gap: { height: t.LengthPercentage.length(8) },
                              size: { width: t.Dimension.percent(1) },
                              maxSize: { width: t.Dimension.length(384) },
                            }),
                          },
                          Icon(privScope, {
                            name: fixed('lock'),
                            size: fixed(24),
                            color: () => color4f(palette().muted),
                          }),
                          Text(privScope, {
                            text: () => copy().title,
                            fontSize: fixed(TYPOGRAPHY.label),
                            fontWeight: fixed(600),
                            color: () => color4f(palette().ink),
                            align: fixed('center'),
                          }),
                          Text(privScope, {
                            text: () => copy().hint,
                            fontSize: fixed(TYPOGRAPHY.caption),
                            color: () => color4f(palette().muted),
                            align: fixed('center'),
                          }),
                        ),
                      );
                    },
                  }),
                  Show({
                    when: () => {
                      const cur = props.store.data();
                      return (
                        initialFailure() === null &&
                        cur !== null &&
                        !cur.privacyHidden &&
                        cur.feedError === null &&
                        cur.dynamics.length === 0 &&
                        cur.loading
                      );
                    },
                    children: (skelScope) => DynamicsSkeleton(skelScope, palette),
                  }),
                  Show({
                    when: () => {
                      const cur = props.store.data();
                      return (
                        initialFailure() === null &&
                        cur !== null &&
                        !cur.privacyHidden &&
                        cur.feedError === null &&
                        cur.dynamics.length === 0 &&
                        !cur.loading
                      );
                    },
                    children: (emptyScope) =>
                      EmptyState(emptyScope, {
                        icon: fixed('file-text'),
                        title: () =>
                          props.store.data()?.isSelf === true
                            ? '暂无公开动态'
                            : '该 UP 主暂无公开动态',
                        palette,
                        interactions: props.interactions,
                        reduced: props.reduced,
                      }),
                  }),
                  Show({
                    when: () => {
                      const cur = props.store.data();
                      return (
                        initialFailure() === null &&
                        appendFailure() === null &&
                        cur !== null &&
                        !cur.privacyHidden &&
                        cur.dynamics.length > 0 &&
                        !cur.hasMore
                      );
                    },
                    children: (endScope) =>
                      Row(
                        endScope,
                        {
                          width: contentWidth,
                          align: 'center',
                          justify: 'center',
                          padding: { top: 12, bottom: 8 },
                          shrink: 0,
                          visual: fixed({ hit: HitMode.IgnoreSubtree }),
                        },
                        Text(endScope, {
                          text: fixed('已浏览全部内容'),
                          fontSize: fixed(TYPOGRAPHY.micro),
                          fontWeight: fixed(400),
                          color: () => color4f(palette().muted),
                          align: fixed('center'),
                        }),
                      ),
                  }),
                  Show({
                    when: appendFailure,
                    children: (appScope) =>
                      RetryState(appScope, {
                        failure: appendFailure,
                        onRetry: () => props.store.retry('append'),
                        busy: () => props.store.data()?.appending === true,
                        width: contentWidth,
                        palette,
                        interactions: props.interactions,
                        reduced: props.reduced,
                        pressInScroll: true,
                      }),
                  }),
                ),
            });
          },
          fallback: (gridScope) => {
            const gridInitialOffset = !tabSwitched
              ? Math.max(initialScrollOffset, readSpaceInitialScrollY(untrack(props.store.data)))
              : 0;
            return VirtualGrid<FeedCardProjection>(gridScope, {
              items: gridVideos,
              keyOf: (card) =>
                card.mediaKey.length > 0
                  ? `${activeTab()}:${card.mediaKey}:${card.index}`
                  : `vid:${card.index}`,
              columns: () => clipMetrics().columns,
              columnGap: () => clipMetrics().columnGap,
              rowGap: () => clipMetrics().rowGap,
              rowHeight: () => clipMetrics().rowHeight,
              overscanRows: 1,
              primary: true,
              width: props.width,
              viewportHeight: props.viewportHeight,
              ...(gridInitialOffset > 0 ? { initialOffset: gridInitialOffset } : {}),
              padding: gridPadding,
              onController: (ctrl) => {
                gridCtrl = ctrl;
                props.onGridController?.(ctrl);
              },
              onEndReached: () => {
                const cur = untrack(props.store.data);
                if (cur === null || !cur.hasMore || cur.loading || cur.appending) return;
                if (untrack(appendFailure) !== null) return;
                props.store.loadMore();
              },
              onScrollOffsetChange: (y) => {
                const cur = untrack(props.store.data);
                if (
                  cur === null ||
                  isVideoTab(cur.tab) ||
                  !cur.hasMore ||
                  cur.loading ||
                  cur.appending
                ) {
                  return;
                }
                if (untrack(appendFailure) !== null) return;
                const st = gridCtrl?.nativeController()?.state();
                if (st !== undefined && st.content[1] > 0 && st.maxOffset[1] - y <= 420) {
                  props.store.loadMore();
                }
              },
              header: renderSpaceHeader,
              renderItem: (itemScope, cardAcc) =>
                LimNode(
                  {
                    style: computed<TaffyStyle>(() => ({
                      display: t.Display.Flex,
                      flexShrink: 0,
                      size: {
                        width: t.Dimension.length(clipMetrics().cardWidth),
                        height: t.Dimension.length(clipMetrics().rowHeight),
                      },
                    })),
                    visual: () => ({
                      hit: HitMode.PassThroughSelf,
                      ...(contentFadeSlot.active()
                        ? { layer: { opacity: contentFadeSlot.handle } }
                        : {}),
                    }),
                  },
                  SpaceClipCardItem(itemScope, {
                    card: cardAcc,
                    tab: activeTab,
                    metrics: clipMetrics,
                    coarse: props.coarse,
                    palette,
                    reduced: props.reduced,
                    interactions: props.interactions,
                    onOpenVideo: (idx) => props.store.openVideo(idx),
                    onOpenAuthor: (mid) => props.store.openAuthor(mid),
                    onOpenCardMenu: (card, anchor) => props.store.openCardMenu(card, anchor),
                  }),
                ),
              footer: (_footerScope) =>
                LimNode(
                  {
                    style: computed<TaffyStyle>(() => ({
                      display: t.Display.Flex,
                      flexDirection: t.FlexDirection.Column,
                      flexShrink: 0,
                      gap: { height: t.LengthPercentage.length(SPACING.lg) },
                      size: { width: t.Dimension.length(contentWidth()) },
                    })),
                    visual: () => ({
                      hit: HitMode.PassThroughSelf,
                      ...(contentFadeSlot.active()
                        ? { layer: { opacity: contentFadeSlot.handle } }
                        : {}),
                    }),
                  },
                  Show({
                    when: initialFailure,
                    children: (retryScope) =>
                      RetryState(retryScope, {
                        failure: initialFailure,
                        onRetry: () => props.store.retry('initial'),
                        busy: () => props.store.data()?.loading === true,
                        width: contentWidth,
                        palette,
                        interactions: props.interactions,
                        reduced: props.reduced,
                        pressInScroll: true,
                      }),
                  }),
                  Show({
                    when: () =>
                      initialFailure() === null && props.store.data()?.privacyHidden === true,
                    children: (privScope) => {
                      const copy = computed(() => privacyCopyForTab(activeTab()));
                      return Column(
                        privScope,
                        { width: contentWidth, align: 'center', padding: { top: 24, bottom: 24 } },
                        Card(
                          privScope,
                          {
                            palette,
                            radius: RADIUS.card,
                            outlined: true,
                            padding: { top: 28, bottom: 28, left: 20, right: 20 },
                            style: fixed({
                              alignItems: t.AlignItems.Center,
                              gap: { height: t.LengthPercentage.length(8) },
                              size: { width: t.Dimension.percent(1) },
                              maxSize: { width: t.Dimension.length(384) },
                            }),
                          },
                          Icon(privScope, {
                            name: fixed('lock'),
                            size: fixed(24),
                            color: () => color4f(palette().muted),
                          }),
                          Text(privScope, {
                            text: () => copy().title,
                            fontSize: fixed(TYPOGRAPHY.label),
                            fontWeight: fixed(600),
                            color: () => color4f(palette().secondary),
                            align: fixed('center'),
                          }),
                          Text(privScope, {
                            text: () => copy().hint,
                            fontSize: fixed(TYPOGRAPHY.micro),
                            fontWeight: fixed(400),
                            color: () => color4f(palette().muted),
                            align: fixed('center'),
                          }),
                        ),
                      );
                    },
                  }),
                  // Video tabs (videos / coins / likes) skeleton, empty, and end caption
                  Show({
                    when: () => {
                      const cur = props.store.data();
                      return (
                        initialFailure() === null &&
                        cur !== null &&
                        isVideoTab(cur.tab) &&
                        !cur.privacyHidden &&
                        cur.feedError === null &&
                        cur.videos.length === 0 &&
                        cur.loading
                      );
                    },
                    children: (skelScope) =>
                      SpaceClipSkeletonGrid(skelScope, {
                        metrics: clipMetrics,
                        contentWidth,
                        palette,
                        count: activeTab() === 'videos' ? 8 : 6,
                      }),
                  }),
                  Show({
                    when: () => {
                      const cur = props.store.data();
                      return (
                        initialFailure() === null &&
                        cur !== null &&
                        isVideoTab(cur.tab) &&
                        !cur.privacyHidden &&
                        cur.feedError === null &&
                        cur.videos.length === 0 &&
                        !cur.loading
                      );
                    },
                    children: (emptyScope) =>
                      EmptyState(emptyScope, {
                        icon: fixed('film'),
                        title: () => {
                          const cur = props.store.data();
                          return spaceClipEmptyText(
                            cur?.tab ?? 'videos',
                            cur?.isSelf === true,
                            cur?.keyword ?? '',
                          );
                        },
                        actionLabel: () => {
                          const kw = props.store.data()?.keyword.trim() ?? '';
                          return kw.length > 0 ? '清空筛选' : undefined;
                        },
                        onAction: () => props.store.setKeyword(''),
                        palette,
                        interactions: props.interactions,
                        reduced: props.reduced,
                      }),
                  }),
                  Show({
                    when: () => {
                      const cur = props.store.data();
                      if (
                        initialFailure() !== null ||
                        appendFailure() !== null ||
                        cur === null ||
                        !isVideoTab(cur.tab)
                      ) {
                        return null;
                      }
                      const text = spaceClipFooterText(
                        cur.tab,
                        cur.total,
                        cur.videos.length,
                        cur.hasMore,
                        cur.appending,
                      );
                      return text.length > 0 ? text : null;
                    },
                    children: (endScope, textAcc) =>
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
                          text: textAcc,
                          fontSize: fixed(TYPOGRAPHY.micro),
                          fontWeight: fixed(400),
                          color: () => color4f(palette().muted),
                          align: fixed('center'),
                          maxLines: fixed(1),
                        }),
                      ),
                  }),
                  // Folders tabs (collections / favorites)
                  Show({
                    when: () => {
                      const cur = props.store.data();
                      return (
                        initialFailure() === null &&
                        cur !== null &&
                        !cur.privacyHidden &&
                        cur.feedError === null &&
                        (cur.tab === 'collections' || cur.tab === 'favorites')
                      );
                    },
                    children: (foldersScope) =>
                      SpaceFoldersSection(foldersScope, {
                        folders: () => props.store.data()?.folders ?? [],
                        isFavorites: () => props.store.data()?.tab === 'favorites',
                        isSelf: () => props.store.data()?.isSelf === true,
                        loading: () => props.store.data()?.loading === true,
                        appending: () => props.store.data()?.appending === true,
                        hasMore: () => props.store.data()?.hasMore === true,
                        viewportWidth: props.width,
                        contentWidth,
                        palette,
                        reduced: props.reduced,
                        interactions: props.interactions,
                        onOpenFolder: (idx) => props.store.openFolder(idx),
                      }),
                  }),
                  // Non-video tab manual load-more affordance when more pages exist
                  Show({
                    when: () => {
                      const cur = props.store.data();
                      return (
                        initialFailure() === null &&
                        appendFailure() === null &&
                        cur !== null &&
                        !isVideoTab(cur.tab) &&
                        cur.tab !== 'dynamics' &&
                        !cur.privacyHidden &&
                        cur.hasMore &&
                        !cur.loading &&
                        cur.folders.length > 0
                      );
                    },
                    children: (moreScope) =>
                      Row(
                        moreScope,
                        {
                          width: contentWidth,
                          align: 'center',
                          justify: 'center',
                          padding: { top: 8 },
                        },
                        Button(moreScope, {
                          variant: 'secondary',
                          label: () =>
                            props.store.data()?.appending === true ? '正在加载…' : '加载更多',
                          minHitHeight: HIT_TARGET_MIN,
                          disabled: () => props.store.data()?.appending === true,
                          palette,
                          interactions: props.interactions,
                          reduced: props.reduced,
                          pressInScroll: true,
                          onClick: () => props.store.loadMore(),
                        }),
                      ),
                  }),
                  Show({
                    when: appendFailure,
                    children: (appScope) =>
                      RetryState(appScope, {
                        failure: appendFailure,
                        onRetry: () => props.store.retry('append'),
                        busy: () => props.store.data()?.appending === true,
                        width: contentWidth,
                        palette,
                        interactions: props.interactions,
                        reduced: props.reduced,
                        pressInScroll: true,
                      }),
                  }),
                ),
            });
          },
        });
      },
    }),
    Show({
      when: profileMenuMounted,
      children: (menuScope) =>
        Menu(menuScope, {
          open: () => profileMenuAnchor() !== null,
          presentationKey: profileMenuKey,
          items: profileMenuItems,
          anchor: () => profileMenuAnchor() ?? { x: 0, y: 0, width: 44, height: 44 },
          viewport: () => ({
            x: 0,
            y: 0,
            width: Math.max(1, props.width()),
            height: Math.max(1, props.viewportHeight()),
          }),
          viewportWidth: props.width,
          viewportHeight: props.viewportHeight,
          coarse: props.coarse,
          kind: () => 'follow',
          palette,
          reduced: props.reduced,
          interactions: props.interactions,
          onDismiss: dismissProfileOverflowMenu,
          onSelect: (index) => {
            dismissProfileOverflowMenu();
            if (index !== 0) return;
            const cur = untrack(props.store.data);
            const profile = cur?.profile;
            if (!cur || !profile) return;
            props.store.toggleBlock(profile.mid, cur.profileBlocked === true, profile.name);
          },
        }).node,
    }),
  );
}

function parseSpaceTabParam(raw: unknown): SpaceTab {
  switch (raw) {
    case 'collections':
    case 'favorites':
    case 'dynamics':
    case 'coins':
    case 'likes':
    case 'followings':
    case 'followers':
      return raw;
    default:
      return 'videos';
  }
}

function parseSpaceOrderParam(raw: unknown): SpaceOrder {
  return raw === 'click' || raw === 'stow' ? raw : 'pubdate';
}

export function toSpaceProjection(address: SpacePageAddress): SpaceProjection {
  const projected = address.snapshot?.spaceData;
  if (projected !== undefined && projected !== null) {
    return projected;
  }
  const frame = readPageFrame(address);
  const rawMid = address.params?.mid;
  const mid =
    typeof rawMid === 'string'
      ? rawMid.trim()
      : typeof rawMid === 'number' && Number.isFinite(rawMid)
        ? String(Math.trunc(rawMid))
        : '';
  const authenticated = address.snapshot?.authenticated === true;
  const userId = address.snapshot?.userId ?? '0';
  return {
    frame,
    mid,
    authenticated,
    isSelf: mid.length > 0 && mid !== '0' && userId === mid,
    standalone: address.params?.standalone === true,
    tab: parseSpaceTabParam(address.params?.tab),
    order: parseSpaceOrderParam(address.params?.order),
    keyword: typeof address.params?.keyword === 'string' ? address.params.keyword : '',
    profile: null,
    profileBlocked: null,
    profileError: null,
    feedError: null,
    privacyHidden: false,
    limitedByPrivacy: false,
    videos: [],
    dynamics: [],
    folders: [],
    relations: [],
    total: 0,
    loading: address.loading,
    pending: address.snapshot?.pending === true,
    appending: false,
    hasMore: address.snapshot?.next === true,
    issues: [],
  };
}

export function mountSpacePage(scope: Scope, ctx: SpacePageContext): MountedSpacePage {
  const store = ctx.stores.space;
  const initial = untrack(ctx.address);
  batch(() => {
    store.sync(toSpaceProjection(initial), normalizeLoadFailure(initial.loadFailure));
  });

  const node = SpaceView(scope, {
    width: () => ctx.address().w,
    height: () => ctx.address().h,
    viewportHeight: () => ctx.address().viewportHeight,
    frame: () => resolveSpaceFrame(ctx.address()),
    safeInsets: () => resolveWindowSafeInsets(ctx.address()),
    coarse: () => ctx.address().coarse === true,
    dark: ctx.dark,
    reduced: ctx.reduced,
    store,
    interactions: ctx.interactions,
  });

  return {
    node,
    sync(address: SpacePageAddress): void {
      batch(() => {
        store.sync(toSpaceProjection(address), normalizeLoadFailure(address.loadFailure));
      });
    },
  };
}
