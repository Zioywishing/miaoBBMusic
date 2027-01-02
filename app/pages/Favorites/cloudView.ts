import {
  For,
  LimNode,
  Show,
  computed,
  fixed,
  untrack,
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import {
  ClipScope,
  HitMode,
  taffy,
  type DrawOp,
  type NodeHandle,
  type NodeShape,
  type TaffyStyle,
  type VisualSpec,
} from '@lim/ui-core';
import { A11yRole, useInteractive } from '@lim/signals-widgets';
import {
  Button,
  Card,
  Column,
  Divider,
  EmptyState,
  Flex,
  Grid,
  Icon,
  IconActionButton,
  Image,
  RetryState,
  Row,
  ScrollView,
  Skeleton,
  Spacer,
  Tabs,
  Text,
  TextInput,
  VirtualList,
  createTabContentFade,
  type SpacingInput,
  type TabItem,
} from '../../components';
import { measureAnchorBox } from '../../native/measureAnchor';
import type { CloudOrderId, FavoritesFolderCardItem } from '../../stores/favorites';
import { HIT_TARGET_MIN, TYPOGRAPHY, color4f } from '../../theme/tokens';
import {
  FAVORITES_CLOUD_RAIL_WIDTH,
  FAVORITES_FOLDER_SKELETON_INDICES,
  FAVORITES_RAIL_GAP,
  LibraryVideoTile,
  QueueBarView,
  StackedFolderCard,
  StackedFolderSkeletonGrid,
  VideoTileSkeleton,
  buildVideoRowSlices,
  computeVideoGridColumns,
  computeVideoRowHeight,
  makeSplitGridTracks,
  resolveInnerBorderColor,
  type FavoritesBranchSharedProps,
} from './shared';

export interface CloudDetailPaneOptions {
  readonly paneWidth: Accessor<number>;
  readonly listWidth: Accessor<number>;
  readonly listHeight: Accessor<number>;
  readonly listPadding: Accessor<SpacingInput>;
  readonly includeTopTabs: boolean;
  readonly showBackButton: Accessor<boolean>;
}

export function CloudDetailPane(
  paneScope: Scope,
  props: FavoritesBranchSharedProps,
  opts: CloudDetailPaneOptions,
): LimChild {
  const t = taffy();
  const cloudData = computed(() => props.store.cloud());
  const videoCols = computed(() => computeVideoGridColumns(opts.paneWidth(), props.width()));
  const videoCardW = computed(() => {
    const cols = videoCols();
    return cols <= 1 ? opts.paneWidth() : (opts.paneWidth() - 16 * (cols - 1)) / cols;
  });
  const videoRowGap = computed(() => (props.isMobile() ? 18.4 : 21.6));
  const isInitialLoading = computed(() => {
    const c = cloudData();
    return c !== null && !c.resourcesError && c.loading && c.videos.length === 0;
  });
  const orderFadeSlot = createTabContentFade(paneScope, props.store.cloudOrder, props.reduced);

  const rows = computed(() => {
    const c = cloudData();
    if (c === null || c.resourcesError || props.initialFailure() !== null) return [];
    return buildVideoRowSlices(c.videos, isInitialLoading(), videoCols(), 'cloud-vid');
  });

  function renderCloudHeaderCard(headerScope: Scope): LimChild {
    const padX = computed(() => (props.isMobile() ? 15.4 : 18.6));
    const padY = computed(() => (props.isMobile() ? 13.8 : 15.4));
    const innerW = computed(() => Math.max(1, opts.paneWidth() - padX() * 2));
    const wrapHeader = computed(() => props.isMobile() || innerW() < 520);

    return Card(
      headerScope,
      {
        palette: props.palette,
        width: opts.paneWidth,
        radius: fixed(16),
        background: () => props.palette().surface,
        padding: () => ({ top: padY(), bottom: padY(), left: padX(), right: padX() }),
        style: fixed({ flexShrink: 0 }),
      },
      Flex(
        headerScope,
        {
          width: innerW,
          direction: () => (wrapHeader() ? 'column' : 'row'),
          align: () => (wrapHeader() ? 'start' : 'center'),
          justify: 'between',
          gap: () => (wrapHeader() ? 13.6 : 16),
          shrink: 0,
        },
        Show({
          when: () => isInitialLoading() && (cloudData()?.detailTitle.length ?? 0) === 0,
          fallback: (titleScope) =>
            Column(
              titleScope,
              { grow: 1, shrink: 1, minWidth: 0, gap: 4 },
              Row(
                titleScope,
                { width: '100%', align: 'center', gap: 7 },
                Text(titleScope, {
                  text: () => cloudData()?.detailTitle ?? '',
                  fontSize: fixed(16),
                  fontWeight: fixed(600),
                  color: () => color4f(props.palette().ink),
                  maxLines: fixed(1),
                  ellipsis: fixed(true),
                  style: fixed({ flexShrink: 1, minSize: { width: t.Dimension.length(0) } }),
                  a11yRole: fixed(A11yRole.Heading),
                  a11yLevel: fixed(2),
                }),
                Show({
                  when: () => cloudData()?.detailPrivate === true,
                  children: (lockScope) =>
                    Icon(lockScope, {
                      name: fixed('lock'),
                      size: fixed(14),
                      color: () => color4f(props.palette().muted),
                    }),
                }),
              ),
              Show({
                when: () => (cloudData()?.detailSubtitle.length ?? 0) > 0,
                children: (subScope) =>
                  Text(subScope, {
                    text: () => cloudData()?.detailSubtitle ?? '',
                    fontSize: fixed(12),
                    color: () => color4f(props.palette().muted),
                    maxLines: fixed(1),
                    ellipsis: fixed(true),
                  }),
              }),
              Show({
                when: () => (cloudData()?.detailIntro.length ?? 0) > 0,
                children: (introScope) =>
                  Text(introScope, {
                    text: () => cloudData()?.detailIntro ?? '',
                    fontSize: fixed(13),
                    color: () => color4f(props.palette().secondary),
                    maxLines: fixed(2),
                    ellipsis: fixed(true),
                  }),
              }),
            ),
          children: (skelScope) =>
            Column(
              skelScope,
              { grow: 1, shrink: 1, minWidth: 0, gap: 8 },
              Skeleton(skelScope, {
                width: () => Math.min(180, innerW() * 0.55),
                height: fixed(18),
                radius: fixed(6),
                color: () => color4f(props.palette().soft),
              }),
              Skeleton(skelScope, {
                width: () => Math.min(110, innerW() * 0.35),
                height: fixed(13),
                radius: fixed(6),
                color: () => color4f(props.palette().soft),
              }),
            ),
        }),
        QueueBarView(headerScope, {
          loading: isInitialLoading,
          queueVisible: props.store.queueVisible,
          playable: props.store.hasPlayableVideos,
          pending: props.store.pending,
          hasMenu: () => cloudData()?.hasDetailMenu === true || isInitialLoading(),
          ctlHeight: props.ctlHeight,
          palette: props.palette,
          interactions: props.interactions,
          reduced: props.reduced,
          onPlayAll: () => props.store.playAll(),
          onEnqueueAll: () => props.store.enqueueAll(),
          onMenu: (anchor) => props.store.openDetailMenu('cloud', anchor),
        }),
      ),
    );
  }

  function renderCloudOrderAndSearch(): LimChild {
    const showControls = computed(() => {
      const c = cloudData();
      if (c === null || c.resourcesError) return false;
      return (
        c.mediaCount > 0 ||
        props.store.cloudKeyword().length > 0 ||
        c.videos.length > 0 ||
        isInitialLoading()
      );
    });
    const showSearch = computed(() => cloudData()?.showSearch === true);
    const wrapSearch = computed(() => props.isMobile() || opts.paneWidth() < 544);
    const inputHeight = computed(() => (props.isMobile() ? 42 : 38));
    const inputWidth = computed(() =>
      props.isMobile() ? opts.paneWidth() : Math.min(288, opts.paneWidth()),
    );

    const orderItems = computed<readonly TabItem<CloudOrderId>[]>(() =>
      (cloudData()?.orders ?? []).map((opt) => ({
        id: opt.id as CloudOrderId,
        label: opt.label,
      })),
    );
    const activeOrderId = computed<CloudOrderId>(() => {
      const orders = cloudData()?.orders ?? [];
      const active = orders.find((opt) => opt.active) ?? orders[0];
      return (active?.id as CloudOrderId | undefined) ?? props.store.cloudOrder();
    });

    return Show({
      when: showControls,
      children: () =>
        Show({
          when: isInitialLoading,
          fallback: (barScope) =>
            Flex(
              barScope,
              {
                width: opts.paneWidth,
                direction: () => (wrapSearch() ? 'column' : 'row'),
                align: () => (wrapSearch() ? 'start' : 'center'),
                justify: 'between',
                gap: () => (props.isMobile() ? 8.8 : 10.4),
                shrink: 0,
              },
              Tabs(barScope, {
                items: orderItems,
                activeId: activeOrderId,
                onSelect: (id) => props.store.setCloudOrder(id),
                variant: 'capsule',
                layout: 'compact',
                height: HIT_TARGET_MIN,
                gap: 6,
                fontSize: 13,
                palette: props.palette,
                interactions: props.interactions,
                reduced: props.reduced,
                style: fixed({
                  margin: {
                    top: t.LengthPercentageAuto.length(-4),
                    bottom: t.LengthPercentageAuto.length(-4),
                  },
                }),
              }),
              Show({
                when: showSearch,
                children: (searchScope) =>
                  TextInput(searchScope, {
                    value: props.store.cloudKeyword,
                    onChange: (kw) => props.store.setCloudKeyword(kw),
                    onSubmit: (kw) => props.store.setCloudKeyword(kw),
                    onClear: () => props.store.setCloudKeyword(''),
                    imeAction: 'search',
                    placeholder: fixed('搜收藏夹…'),
                    leadingIcon: fixed('search'),
                    clearable: fixed(true),
                    variant: 'filled',
                    width: inputWidth,
                    height: inputHeight,
                    radius: untrack(inputHeight) * 0.5,
                    fontSize: fixed(13),
                    a11yLabel: fixed('搜索云端收藏夹'),
                    palette: props.palette,
                    interactions: props.interactions,
                    reduced: props.reduced,
                  }),
              }),
            ),
          children: (skelScope) =>
            Flex(
              skelScope,
              {
                width: opts.paneWidth,
                direction: () => (wrapSearch() ? 'column' : 'row'),
                align: () => (wrapSearch() ? 'start' : 'center'),
                justify: 'between',
                gap: 10,
                shrink: 0,
              },
              Skeleton(skelScope, {
                width: () => Math.min(236, opts.paneWidth()),
                height: fixed(36),
                radius: fixed(18),
                color: () => color4f(props.palette().soft),
              }),
              Show({
                when: showSearch,
                children: (sSkelScope) =>
                  Skeleton(sSkelScope, {
                    width: inputWidth,
                    height: inputHeight,
                    radius: () => inputHeight() * 0.5,
                    color: () => color4f(props.palette().soft),
                  }),
              }),
            ),
        }),
    });
  }

  return VirtualList(paneScope, {
    items: rows,
    keyOf: (row) => row.key,
    fixedItemHeight: () => computeVideoRowHeight(opts.paneWidth(), props.width()),
    primary: true,
    viewportHeight: opts.listHeight,
    width: opts.listWidth,
    gap: videoRowGap,
    overscan: 3,
    padding: opts.listPadding,
    initialOffset: untrack(() => props.store.initialScrollY()),
    onEndReached: () => props.store.loadMore(),
    onController: props.onListController,
    header: (headerScope) =>
      Column(
        headerScope,
        {
          width: opts.paneWidth,
          gap: 18.4,
          padding: { bottom: 18.4 },
          shrink: 0,
        },
        opts.includeTopTabs ? props.renderTopTabs() : null,
        Show({
          when: opts.showBackButton,
          children: (backScope) =>
            Row(
              backScope,
              { width: opts.paneWidth, align: 'center', shrink: 0 },
              Button(backScope, {
                variant: 'ghost',
                icon: fixed('back'),
                iconSize: fixed(17.6),
                label: fixed('返回收藏夹'),
                fontSize: fixed(13),
                fontWeight: fixed(500),
                color: () => props.palette().muted,
                minHitHeight: HIT_TARGET_MIN,
                palette: props.palette,
                interactions: props.interactions,
                reduced: props.reduced,
                onClick: () => props.store.back(),
                style: fixed({
                  minSize: {
                    width: t.Dimension.length(HIT_TARGET_MIN),
                    height: t.Dimension.length(HIT_TARGET_MIN),
                  },
                  margin: {
                    top: t.LengthPercentageAuto.length(-2),
                    bottom: t.LengthPercentageAuto.length(-2),
                  },
                  gap: { width: t.LengthPercentage.length(5.6) },
                  padding: { right: t.LengthPercentage.length(12) },
                }),
              }),
            ),
        }),
        Show({
          when: () => cloudData()?.resourcesError !== true && props.initialFailure() === null,
          children: (detailHdrScope) =>
            Column(
              detailHdrScope,
              { width: opts.paneWidth, gap: 18.4, shrink: 0 },
              renderCloudHeaderCard(detailHdrScope),
              renderCloudOrderAndSearch(),
            ),
        }),
        Show({
          when: props.refreshFailure,
          children: (refreshScope) =>
            RetryState(refreshScope, {
              failure: props.refreshFailure,
              onRetry: () => props.store.retry('refresh'),
              busy: props.store.pending,
              width: opts.paneWidth,
              palette: props.palette,
              interactions: props.interactions,
              reduced: props.reduced,
              pressInScroll: true,
            }),
        }),
      ),
    renderItem: (rowScope, row) =>
      Grid(
        rowScope,
        {
          columns: videoCols,
          columnGap: 16,
          width: opts.paneWidth,
          visual: () => ({
            hit: HitMode.PassThroughSelf,
            ...(orderFadeSlot.active() ? { layer: { opacity: orderFadeSlot.handle } } : {}),
          }),
        },
        Show({
          when: () => row().skeleton,
          fallback: () =>
            For({
              each: () => row().items,
              key: (v) => v.id || v.index,
              children: (tileScope, video) =>
                LibraryVideoTile(tileScope, {
                  item: video,
                  scopeKind: 'cloud',
                  cardWidth: videoCardW,
                  viewportWidth: props.width,
                  coarse: props.store.coarse,
                  palette: props.palette,
                  interactions: props.interactions,
                  reduced: props.reduced,
                  onOpen: () => props.store.openVideo(video().id),
                  onOpenAuthor: (mid) => props.store.openVideoAuthor(mid),
                  onMenu: (anchor) => props.store.openVideoMenu(video().id, anchor),
                  onRemove: () => props.store.removeVideo(video().id),
                }),
            }),
          children: () =>
            For({
              each: () => row().skeletonSlots,
              key: (slot) => slot,
              children: (skelScope) =>
                VideoTileSkeleton(skelScope, videoCardW, props.width, props.palette),
            }),
        }),
      ),
    footer: (footerScope) =>
      Column(
        footerScope,
        { width: opts.paneWidth, align: 'center', shrink: 0 },
        Show({
          when: props.initialFailure,
          children: (retryScope) =>
            RetryState(retryScope, {
              failure: props.initialFailure,
              onRetry: () => props.store.retry('initial'),
              busy: props.store.pending,
              width: opts.paneWidth,
              palette: props.palette,
              interactions: props.interactions,
              reduced: props.reduced,
              pressInScroll: true,
            }),
        }),
        Show({
          when: () => props.initialFailure() === null && cloudData()?.resourcesError === true,
          children: (errScope) =>
            Card(
              errScope,
              {
                palette: props.palette,
                width: opts.paneWidth,
                radius: fixed(16),
                background: () => props.palette().surface,
              },
              EmptyState(errScope, {
                icon: fixed('cloud'),
                iconTone: 'subtle',
                compact: true,
                minHeight: () => Math.max(220, Math.round(props.viewportHeight() * 0.45)),
                title: fixed('暂时无法加载收藏夹视频'),
                actionLabel: fixed('重试'),
                onAction: () => props.store.refresh(),
                palette: props.palette,
                interactions: props.interactions,
                reduced: props.reduced,
              }),
            ),
        }),
        Show({
          when: () => {
            const c = cloudData();
            return (
              props.initialFailure() === null &&
              c !== null &&
              !c.resourcesError &&
              !c.loading &&
              c.videos.length === 0
            );
          },
          children: (emptyScope) =>
            Card(
              emptyScope,
              {
                palette: props.palette,
                width: opts.paneWidth,
                radius: fixed(16),
                background: () => props.palette().surface,
              },
              EmptyState(emptyScope, {
                icon: fixed('cloud'),
                iconTone: 'subtle',
                compact: true,
                minHeight: () => Math.max(220, Math.round(props.viewportHeight() * 0.45)),
                title: () => {
                  const c = cloudData();
                  if (c !== null && c.emptyText.length > 0) return c.emptyText;
                  const kw = props.store.cloudKeyword();
                  return kw.length > 0 ? `未找到包含「${kw}」的收藏视频` : '这个收藏夹还是空的';
                },
                actionLabel: () => (props.store.cloudKeyword().length > 0 ? '清除搜索' : undefined),
                onAction: () => {
                  if (props.store.cloudKeyword().length > 0) {
                    props.store.setCloudKeyword('');
                  }
                },
                palette: props.palette,
                interactions: props.interactions,
                reduced: props.reduced,
              }),
            ),
        }),
        Show({
          when: props.appendFailure,
          children: (appendScope) =>
            Column(
              appendScope,
              { width: opts.paneWidth, padding: { top: 16, bottom: 8 }, shrink: 0 },
              RetryState(appendScope, {
                failure: props.appendFailure,
                onRetry: () => props.store.retry('append'),
                busy: props.store.pending,
                width: opts.paneWidth,
                palette: props.palette,
                interactions: props.interactions,
                reduced: props.reduced,
                pressInScroll: true,
              }),
            ),
        }),
        Show({
          when: () => {
            const c = cloudData();
            return (
              props.initialFailure() === null &&
              props.appendFailure() === null &&
              c !== null &&
              !c.resourcesError &&
              c.hasMore &&
              c.loading &&
              c.videos.length > 0
            );
          },
          children: (moreScope) =>
            Column(
              moreScope,
              { width: '100%', align: 'center', padding: { top: 18, bottom: 8 } },
              Text(moreScope, {
                text: fixed('加载更多…'),
                fontSize: fixed(TYPOGRAPHY.micro),
                color: () => color4f(props.palette().muted),
                align: fixed('center'),
              }),
            ),
        }),
        Show({
          when: () => {
            const c = cloudData();
            return (
              props.initialFailure() === null &&
              props.appendFailure() === null &&
              c !== null &&
              !c.resourcesError &&
              !c.hasMore &&
              !c.loading &&
              c.videos.length > 0 &&
              c.footerText.length > 0
            );
          },
          children: (endScope) =>
            Column(
              endScope,
              { width: '100%', align: 'center', padding: { top: 18, bottom: 8 } },
              Text(endScope, {
                text: () => cloudData()?.footerText ?? '',
                fontSize: fixed(TYPOGRAPHY.micro),
                color: () => color4f(props.palette().muted),
                align: fixed('center'),
              }),
            ),
        }),
      ),
  });
}

export function CloudMobileFoldersBranch(
  branchScope: Scope,
  props: FavoritesBranchSharedProps,
): LimChild {
  const t = taffy();
  const cloudData = computed(() => props.store.cloud());
  const cardW = computed(() => Math.max(80, (props.contentWidth() - 12) * 0.5));

  return ScrollView(
    branchScope,
    {
      axes: 'vertical',
      primary: true,
      width: props.width,
      height: props.viewportHeight,
      contentStyle: () => {
        const g = props.geometry();
        return {
          alignItems: t.AlignItems.Center,
          padding: {
            top: t.LengthPercentage.length(g.paddingTop),
            right: t.LengthPercentage.length(g.paddingRight),
            bottom: t.LengthPercentage.length(g.paddingBottom),
            left: t.LengthPercentage.length(g.paddingLeft),
          },
        };
      },
    },
    props.renderTopTabs(),
    Show({
      when: props.refreshFailure,
      children: (refreshScope) =>
        Column(
          refreshScope,
          { width: props.contentWidth, padding: { bottom: 16 }, shrink: 0 },
          RetryState(refreshScope, {
            failure: props.refreshFailure,
            onRetry: () => props.store.retry('refresh'),
            busy: props.store.pending,
            width: props.contentWidth,
            palette: props.palette,
            interactions: props.interactions,
            reduced: props.reduced,
            pressInScroll: true,
          }),
        ),
    }),
    Show({
      when: props.initialFailure,
      fallback: () =>
        Show({
          when: () =>
            (cloudData()?.folders.length ?? 0) === 0 &&
            (cloudData()?.loading === true || props.store.loading()),
          fallback: () =>
            Show({
              when: () => (cloudData()?.folders.length ?? 0) > 0,
              fallback: (emptyScope) =>
                Card(
                  emptyScope,
                  {
                    palette: props.palette,
                    width: props.contentWidth,
                    radius: fixed(16),
                    background: () => props.palette().surface,
                  },
                  EmptyState(emptyScope, {
                    icon: fixed('cloud'),
                    iconTone: 'subtle',
                    compact: true,
                    minHeight: () => Math.max(220, Math.round(props.viewportHeight() * 0.45)),
                    title: fixed('还没有创建 B 站收藏夹'),
                    actionLabel: () => (cloudData()?.canCreate ? '新建收藏夹' : undefined),
                    onAction: () => props.store.createFolder('cloud'),
                    palette: props.palette,
                    interactions: props.interactions,
                    reduced: props.reduced,
                  }),
                ),
              children: (groupsScope) =>
                Column(
                  groupsScope,
                  { width: props.contentWidth, gap: 24, shrink: 0 },
                  Column(
                    groupsScope,
                    { width: props.contentWidth, gap: 12, shrink: 0 },
                    Row(
                      groupsScope,
                      {
                        width: props.contentWidth,
                        height: HIT_TARGET_MIN,
                        align: 'center',
                        justify: 'between',
                      },
                      Text(groupsScope, {
                        text: fixed('我创建的'),
                        fontSize: fixed(15),
                        fontWeight: fixed(600),
                        color: () => color4f(props.palette().ink),
                        maxLines: fixed(1),
                      }),
                      Show({
                        when: () => cloudData()?.canCreate === true,
                        children: (plusScope) =>
                          IconActionButton(plusScope, {
                            icon: fixed('plus'),
                            iconSize: fixed(19),
                            size: fixed(HIT_TARGET_MIN),
                            tone: fixed('ghost'),
                            label: fixed('新建云端收藏夹'),
                            palette: props.palette,
                            interactions: props.interactions,
                            reduced: props.reduced,
                            pressInScroll: true,
                            onTrigger: (anchor) =>
                              props.store.createFolder('cloud', undefined, anchor),
                          }),
                      }),
                    ),
                    Grid(
                      groupsScope,
                      { columns: 2, columnGap: 12, rowGap: 20, width: props.contentWidth },
                      For({
                        each: props.store.cloudCreatedFolders,
                        key: (folder) => folder.id,
                        children: (cardScope, folder) =>
                          StackedFolderCard(cardScope, {
                            folder,
                            cardWidth: cardW,
                            palette: props.palette,
                            interactions: props.interactions,
                            reduced: props.reduced,
                            onSelect: () => props.store.selectFolder('cloud', folder().id, false),
                            onMenu: (anchor) =>
                              props.store.openFolderMenu('cloud', folder().id, anchor),
                          }),
                      }),
                    ),
                  ),
                  Show({
                    when: () => props.store.cloudSubscribedFolders().length > 0,
                    children: (subScope) =>
                      Column(
                        subScope,
                        { width: props.contentWidth, gap: 12, shrink: 0 },
                        Row(
                          subScope,
                          { width: props.contentWidth, height: HIT_TARGET_MIN, align: 'center' },
                          Text(subScope, {
                            text: fixed('我订阅的'),
                            fontSize: fixed(15),
                            fontWeight: fixed(600),
                            color: () => color4f(props.palette().ink),
                            maxLines: fixed(1),
                          }),
                        ),
                        Grid(
                          subScope,
                          { columns: 2, columnGap: 12, rowGap: 20, width: props.contentWidth },
                          For({
                            each: props.store.cloudSubscribedFolders,
                            key: (folder) => folder.id,
                            children: (cardScope, folder) =>
                              StackedFolderCard(cardScope, {
                                folder,
                                cardWidth: cardW,
                                palette: props.palette,
                                interactions: props.interactions,
                                reduced: props.reduced,
                                onSelect: () =>
                                  props.store.selectFolder('cloud', folder().id, false),
                                onMenu: (anchor) =>
                                  props.store.openFolderMenu('cloud', folder().id, anchor),
                              }),
                          }),
                        ),
                      ),
                  }),
                ),
            }),
          children: (skelScope) =>
            StackedFolderSkeletonGrid(skelScope, '我创建的', props.contentWidth, props.palette),
        }),
      children: (retryScope) =>
        RetryState(retryScope, {
          failure: props.initialFailure,
          onRetry: () => props.store.retry('initial'),
          busy: props.store.pending,
          width: props.contentWidth,
          palette: props.palette,
          interactions: props.interactions,
          reduced: props.reduced,
          pressInScroll: true,
        }),
    }),
    Show({
      when: props.appendFailure,
      children: (appendScope) =>
        Column(
          appendScope,
          { width: props.contentWidth, padding: { top: 16, bottom: 8 }, shrink: 0 },
          RetryState(appendScope, {
            failure: props.appendFailure,
            onRetry: () => props.store.retry('append'),
            busy: props.store.pending,
            width: props.contentWidth,
            palette: props.palette,
            interactions: props.interactions,
            reduced: props.reduced,
            pressInScroll: true,
          }),
        ),
    }),
  );
}

export function CloudWideSplitBranch(
  branchScope: Scope,
  props: FavoritesBranchSharedProps,
): LimChild {
  const t = taffy();
  const cloudData = computed(() => props.store.cloud());
  const detailW = computed(() =>
    Math.max(240, props.contentWidth() - FAVORITES_CLOUD_RAIL_WIDTH - FAVORITES_RAIL_GAP),
  );
  const railInnerW = FAVORITES_CLOUD_RAIL_WIDTH - 29.2;
  const railScrollH = computed(() => Math.max(120, props.splitBodyHeight() - 88));
  const splitTracks = makeSplitGridTracks(FAVORITES_CLOUD_RAIL_WIDTH);

  function renderCloudRailRow(
    rowScope: Scope,
    folder: Accessor<FavoritesFolderCardItem>,
  ): LimChild {
    const isSelected = computed(
      () => folder().active || folder().id === cloudData()?.activeFolderId,
    );
    let rowHandle: NodeHandle | null = null;
    let cancelledByScroll = false;
    const interactive = useInteractive(rowScope, props.interactions, {
      onClick: () => {
        props.store.selectFolder('cloud', folder().id, true);
      },
      onContextMenu: (handle, pointer) => {
        if (folder().hasMenu) {
          props.store.openFolderMenu(
            'cloud',
            folder().id,
            measureAnchorBox(handle ?? rowHandle, pointer, {
              fallbackWidth: Math.max(1, railInnerW),
              fallbackHeight: 56,
            }),
          );
        }
      },
      onPressChange: (pressed, detail) => {
        if (pressed) {
          cancelledByScroll = false;
        } else if (
          detail?.reason === 'scroll' ||
          detail?.reason === 'cancel' ||
          detail?.reason === 'slop'
        ) {
          cancelledByScroll = true;
        }
      },
      onLongPress: (pointer) => {
        if (!cancelledByScroll && folder().hasMenu) {
          props.store.openFolderMenu(
            'cloud',
            folder().id,
            measureAnchorBox(rowHandle, pointer, {
              fallbackWidth: Math.max(1, railInnerW),
              fallbackHeight: 56,
            }),
          );
        }
      },
      trackPress: true,
      trackHover: true,
      pressInScroll: true,
      a11y: () => ({
        role: A11yRole.Button,
        label: folder().title,
        selected: isSelected(),
      }),
    });

    return LimNode(
      {
        style: fixed<TaffyStyle>({
          display: t.Display.Flex,
          flexDirection: t.FlexDirection.Row,
          alignItems: t.AlignItems.Center,
          flexShrink: 0,
          gap: { width: t.LengthPercentage.length(10.4) },
          padding: {
            left: t.LengthPercentage.length(9.8),
            right: t.LengthPercentage.length(9.8),
            top: t.LengthPercentage.length(8.2),
            bottom: t.LengthPercentage.length(8.2),
          },
          size: { width: t.Dimension.length(railInnerW), height: t.Dimension.length(56) },
        }),
        visual: () => {
          const p = props.palette();
          const active = isSelected();
          const hovered = !props.reduced() && interactive.hovered();
          const shape: NodeShape = {
            kind: 'RRect',
            rect: { x: 0, y: 0, width: railInnerW, height: 56 },
            radius: 10,
          };
          const underlay: DrawOp[] = [];
          if (active) {
            underlay.push(
              { op: 'shape', paint: { color: color4f(p.soft), antiAlias: true } },
              {
                op: 'shape',
                geometry: {
                  kind: 'RRect',
                  rect: { x: 0.5, y: 0.5, width: railInnerW - 1, height: 55 },
                  radius: 9.5,
                },
                paint: {
                  style: 'Stroke',
                  strokeWidth: 1,
                  color: color4f(p.line),
                  antiAlias: true,
                },
              },
            );
          } else if (hovered) {
            underlay.push({ op: 'shape', paint: { color: color4f(p.hover), antiAlias: true } });
          }
          const spec: VisualSpec = {
            shape,
            hit: HitMode.Auto,
            ...(underlay.length > 0 ? { underlay } : {}),
          };
          if (interactive.pressed()) spec.layer = { opacity: 0.78 };
          return spec;
        },
        attach: interactive.attach,
        onMountNode: (h) => {
          rowHandle = h;
        },
        onUnmountNode: () => {
          rowHandle = null;
        },
      },
      LimNode(
        {
          style: fixed({
            display: t.Display.Flex,
            position: t.Position.Relative,
            alignItems: t.AlignItems.Center,
            justifyContent: t.JustifyContent.Center,
            flexShrink: 0,
            size: { width: t.Dimension.length(56), height: t.Dimension.length(31.5) },
          }),
          visual: () => ({
            shape: { kind: 'RRect', rect: { x: 0, y: 0, width: 56, height: 31.5 }, radius: 7 },
            clip: ClipScope.Children,
            hit: HitMode.IgnoreSubtree,
            underlay: [
              { op: 'shape', paint: { color: color4f(props.palette().soft), antiAlias: true } },
            ],
            overlay: [
              {
                op: 'shape',
                geometry: {
                  kind: 'RRect',
                  rect: { x: 0.5, y: 0.5, width: 55, height: 30.5 },
                  radius: 6.5,
                },
                paint: {
                  style: 'Stroke',
                  strokeWidth: 1,
                  color: resolveInnerBorderColor(props.palette()),
                  antiAlias: true,
                },
              },
            ],
          }),
        },
        Show({
          when: () => folder().coverAsset.length > 0,
          fallback: (fbScope) =>
            Icon(fbScope, {
              name: fixed('folder'),
              size: fixed(16),
              color: () => color4f(props.palette().muted),
            }),
          children: (imgScope) =>
            Image(imgScope, {
              assetKey: () => folder().coverAsset,
              role: fixed('thumbnail'),
              width: fixed(56),
              height: fixed(31.5),
              radius: fixed(7),
              backdrop: () => color4f(props.palette().soft),
            }),
        }),
      ),
      Column(
        rowScope,
        { grow: 1, shrink: 1, minWidth: 0, gap: 2.8 },
        Text(rowScope, {
          text: () => folder().title,
          fontSize: fixed(13),
          fontWeight: () => (isSelected() ? 600 : 400),
          color: () => color4f(props.palette().ink),
          maxLines: fixed(1),
          ellipsis: fixed(true),
        }),
        Row(
          rowScope,
          { width: '100%', align: 'center', gap: 5 },
          Text(rowScope, {
            text: () => folder().countText || folder().meta,
            fontSize: fixed(11.52),
            color: () => color4f(props.palette().muted),
            maxLines: fixed(1),
            ellipsis: fixed(true),
          }),
          Show({
            when: () => folder().isPrivate,
            children: (lockScope) =>
              Icon(lockScope, {
                name: fixed('lock'),
                size: fixed(12.48),
                color: () => color4f(props.palette().muted),
              }),
          }),
        ),
      ),
    );
  }

  const showEmptyNoFolders = computed(() => {
    const c = cloudData();
    return (
      c !== null &&
      !c.loading &&
      !props.store.loading() &&
      c.folders.length === 0 &&
      c.activeFolderId.length === 0
    );
  });

  return Column(
    branchScope,
    {
      width: props.width,
      height: props.viewportHeight,
      align: 'center',
      padding: () => ({
        top: props.geometry().paddingTop,
        left: props.geometry().paddingLeft,
        right: props.geometry().paddingRight,
      }),
    },
    props.renderTopTabs(),
    Show({
      when: showEmptyNoFolders,
      fallback: (splitScope) =>
        Grid(
          splitScope,
          {
            columns: splitTracks,
            columnGap: FAVORITES_RAIL_GAP,
            width: props.contentWidth,
            height: props.splitBodyHeight,
            align: 'start',
          },
          Card(
            splitScope,
            {
              palette: props.palette,
              width: fixed(FAVORITES_CLOUD_RAIL_WIDTH),
              radius: fixed(16),
              background: () => props.palette().surface,
              padding: fixed(14.6),
              style: fixed({ flexShrink: 0 }),
            },
            Row(
              splitScope,
              {
                width: railInnerW,
                height: HIT_TARGET_MIN,
                align: 'center',
                justify: 'between',
                gap: 4,
              },
              Text(splitScope, {
                text: () =>
                  `我的收藏夹 (${cloudData()?.createdCount ?? props.store.cloudCreatedFolders().length})`,
                fontSize: fixed(12),
                color: () => color4f(props.palette().muted),
                maxLines: fixed(1),
                ellipsis: fixed(true),
                style: fixed({
                  flexGrow: 1,
                  flexShrink: 1,
                  minSize: { width: t.Dimension.length(0) },
                }),
              }),
              Row(
                splitScope,
                { align: 'center', gap: 0, shrink: 0 },
                Show({
                  when: () => cloudData()?.canCreate === true,
                  children: (plusScope) =>
                    IconActionButton(plusScope, {
                      icon: fixed('plus'),
                      iconSize: fixed(14.72),
                      size: fixed(HIT_TARGET_MIN),
                      visualSize: fixed(32),
                      tone: fixed('ghost'),
                      label: fixed('新建云端收藏夹'),
                      palette: props.palette,
                      interactions: props.interactions,
                      reduced: props.reduced,
                      pressInScroll: true,
                      onTrigger: (anchor) => props.store.createFolder('cloud', undefined, anchor),
                    }),
                }),
                IconActionButton(splitScope, {
                  icon: fixed('refresh'),
                  iconSize: fixed(14.72),
                  size: fixed(HIT_TARGET_MIN),
                  visualSize: fixed(32),
                  tone: fixed('ghost'),
                  label: fixed('刷新收藏夹'),
                  palette: props.palette,
                  interactions: props.interactions,
                  reduced: props.reduced,
                  pressInScroll: true,
                  onClick: () => props.store.refresh(),
                }),
              ),
            ),
            Spacer({ height: 12 }),
            Show({
              when: () =>
                (cloudData()?.folders.length ?? 0) === 0 &&
                (cloudData()?.loading === true || props.store.loading()),
              fallback: (railListScope) =>
                ScrollView(
                  railListScope,
                  { axes: 'vertical', width: fixed(railInnerW), height: railScrollH },
                  Column(
                    railListScope,
                    { width: fixed(railInnerW), gap: 4, shrink: 0 },
                    For({
                      each: props.store.cloudCreatedFolders,
                      key: (folder) => folder.id,
                      children: (rowScope, folder) => renderCloudRailRow(rowScope, folder),
                    }),
                    Show({
                      when: () => props.store.cloudSubscribedFolders().length > 0,
                      children: (subScope) =>
                        Column(
                          subScope,
                          { width: fixed(railInnerW), gap: 4, padding: { top: 12 }, shrink: 0 },
                          Divider(subScope, { palette: props.palette }),
                          Row(
                            subScope,
                            { width: fixed(railInnerW), padding: { top: 8, bottom: 4, left: 4 } },
                            Text(subScope, {
                              text: () =>
                                `订阅的收藏夹 (${cloudData()?.subscribedCount ?? props.store.cloudSubscribedFolders().length})`,
                              fontSize: fixed(12),
                              color: () => color4f(props.palette().muted),
                              maxLines: fixed(1),
                            }),
                          ),
                          For({
                            each: props.store.cloudSubscribedFolders,
                            key: (folder) => folder.id,
                            children: (rowScope, folder) => renderCloudRailRow(rowScope, folder),
                          }),
                        ),
                    }),
                  ),
                ),
              children: (skelScope) =>
                Column(
                  skelScope,
                  { width: fixed(railInnerW), gap: 4, shrink: 0 },
                  For({
                    each: () => FAVORITES_FOLDER_SKELETON_INDICES,
                    key: (idx) => idx,
                    children: (rScope) =>
                      Row(
                        rScope,
                        {
                          width: fixed(railInnerW),
                          height: 56,
                          align: 'center',
                          gap: 10.4,
                          padding: { left: 9.8, right: 9.8 },
                        },
                        Skeleton(rScope, {
                          width: fixed(56),
                          height: fixed(31.5),
                          radius: fixed(7),
                          color: () => color4f(props.palette().soft),
                        }),
                        Column(
                          rScope,
                          { grow: 1, shrink: 1, minWidth: 0, gap: 6 },
                          Skeleton(rScope, {
                            width: fixed(104),
                            height: fixed(13),
                            radius: fixed(6),
                            color: () => color4f(props.palette().soft),
                          }),
                          Skeleton(rScope, {
                            width: fixed(68),
                            height: fixed(11),
                            radius: fixed(6),
                            color: () => color4f(props.palette().soft),
                          }),
                        ),
                      ),
                  }),
                ),
            }),
          ),
          CloudDetailPane(splitScope, props, {
            paneWidth: detailW,
            listWidth: detailW,
            listHeight: props.splitBodyHeight,
            listPadding: () => ({ bottom: props.geometry().paddingBottom }),
            includeTopTabs: false,
            showBackButton: () => false,
          }),
        ),
      children: (emptyScope) =>
        ScrollView(
          emptyScope,
          {
            axes: 'vertical',
            primary: true,
            width: props.contentWidth,
            height: props.splitBodyHeight,
            contentStyle: () => ({
              padding: { bottom: t.LengthPercentage.length(props.geometry().paddingBottom) },
            }),
          },
          Show({
            when: props.refreshFailure,
            children: (refreshScope) =>
              Column(
                refreshScope,
                { width: props.contentWidth, padding: { bottom: 16 }, shrink: 0 },
                RetryState(refreshScope, {
                  failure: props.refreshFailure,
                  onRetry: () => props.store.retry('refresh'),
                  busy: props.store.pending,
                  width: props.contentWidth,
                  palette: props.palette,
                  interactions: props.interactions,
                  reduced: props.reduced,
                  pressInScroll: true,
                }),
              ),
          }),
          Show({
            when: props.initialFailure,
            fallback: (cardScope) =>
              Card(
                cardScope,
                {
                  palette: props.palette,
                  width: props.contentWidth,
                  radius: fixed(16),
                  background: () => props.palette().surface,
                },
                EmptyState(cardScope, {
                  icon: fixed('cloud'),
                  iconTone: 'subtle',
                  compact: true,
                  minHeight: () => Math.max(220, Math.round(props.viewportHeight() * 0.45)),
                  title: fixed('还没有创建 B 站收藏夹'),
                  actionLabel: () => (cloudData()?.canCreate ? '新建收藏夹' : undefined),
                  onAction: () => props.store.createFolder('cloud'),
                  palette: props.palette,
                  interactions: props.interactions,
                  reduced: props.reduced,
                }),
              ),
            children: (retryScope) =>
              RetryState(retryScope, {
                failure: props.initialFailure,
                onRetry: () => props.store.retry('initial'),
                busy: props.store.pending,
                width: props.contentWidth,
                palette: props.palette,
                interactions: props.interactions,
                reduced: props.reduced,
                pressInScroll: true,
              }),
          }),
          Show({
            when: props.appendFailure,
            children: (appendScope) =>
              Column(
                appendScope,
                { width: props.contentWidth, padding: { top: 16, bottom: 8 }, shrink: 0 },
                RetryState(appendScope, {
                  failure: props.appendFailure,
                  onRetry: () => props.store.retry('append'),
                  busy: props.store.pending,
                  width: props.contentWidth,
                  palette: props.palette,
                  interactions: props.interactions,
                  reduced: props.reduced,
                  pressInScroll: true,
                }),
              ),
          }),
        ),
    }),
  );
}
