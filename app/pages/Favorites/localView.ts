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
  type NodeHandle,
  type NodeShape,
  type TaffyStyle,
  type VisualSpec,
} from '@lim/ui-core';
import { A11yRole, useInteractive } from '@lim/signals-widgets';
import {
  Card,
  Chip,
  Column,
  EmptyState,
  Flex,
  Grid,
  Icon,
  IconActionButton,
  Image,
  PillButton,
  RetryState,
  Row,
  ScrollView,
  Skeleton,
  Spacer,
  Text,
  TextInput,
  VirtualList,
  type SpacingInput,
} from '../../components';
import { measureAnchorBox } from '../../native/measureAnchor';
import type { FavoritesFolderCardItem } from '../../stores/favorites';
import { HIT_TARGET_MIN, color4f } from '../../theme/tokens';
import {
  FAVORITES_FOLDER_SKELETON_INDICES,
  FAVORITES_RAIL_GAP,
  FAVORITES_SMALL_BREAKPOINT,
  LibraryVideoTile,
  QueueBarView,
  StackedFolderCard,
  StackedFolderSkeletonGrid,
  VideoTileSkeleton,
  buildVideoRowSlices,
  computeLocalRailWidth,
  computeVideoGridColumns,
  computeVideoRowHeight,
  makeSplitGridTracks,
  type FavoritesBranchSharedProps,
} from './shared';

export interface LocalDetailPaneOptions {
  readonly paneWidth: Accessor<number>;
  readonly listWidth: Accessor<number>;
  readonly listHeight: Accessor<number>;
  readonly listPadding: Accessor<SpacingInput>;
  readonly includeTopTabs: boolean;
}

export function LocalDetailPane(
  paneScope: Scope,
  props: FavoritesBranchSharedProps,
  opts: LocalDetailPaneOptions,
): LimChild {
  const localData = computed(() => props.store.local());
  const videoCols = computed(() => computeVideoGridColumns(opts.paneWidth(), props.width()));
  const videoCardW = computed(() => {
    const cols = videoCols();
    return cols <= 1 ? opts.paneWidth() : (opts.paneWidth() - 16 * (cols - 1)) / cols;
  });
  const videoRowGap = computed(() => (props.isMobile() ? 18.4 : 21.6));
  const isDetailLoading = computed(() => {
    const l = localData();
    return l !== null && (l.folderLoading || (l.loading && l.videos.length === 0));
  });
  const rows = computed(() => {
    if (props.initialFailure() !== null) return [];
    return buildVideoRowSlices(
      localData()?.videos ?? [],
      isDetailLoading(),
      videoCols(),
      'local-vid',
    );
  });

  function renderToolbarCard(headerScope: Scope): LimChild {
    const tiny = computed(() => props.width() <= FAVORITES_SMALL_BREAKPOINT);
    const padX = computed(() => (tiny() ? 11.4 : props.isMobile() ? 13 : 15.4));
    const padY = computed(() => (tiny() ? 9.8 : 11.4));
    const innerW = computed(() => Math.max(1, opts.paneWidth() - padX() * 2));
    const wrapToolbar = computed(() => props.isMobile() || innerW() < 520);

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
          direction: () => (wrapToolbar() ? 'column' : 'row'),
          align: () => (wrapToolbar() ? 'stretch' : 'center'),
          justify: 'between',
          gap: () => (wrapToolbar() ? 10 : 12),
          shrink: 0,
        },
        Show({
          when: isDetailLoading,
          fallback: (selRowScope) =>
            Row(
              selRowScope,
              {
                align: 'center',
                gap: 6.4,
                grow: () => (wrapToolbar() ? 0 : 1),
                shrink: 1,
                minWidth: 0,
              },
              PillButton(selRowScope, {
                label: () => localData()?.selectedPath || '默认收藏夹',
                a11yLabel: () => `选择收藏夹：${localData()?.selectedPath || '默认收藏夹'}`,
                trailingIcon: fixed('down'),
                variant: fixed('soft'),
                height: props.ctlHeight,
                maxWidth: () => Math.max(96, innerW() - (HIT_TARGET_MIN + 8)),
                style: () => (wrapToolbar() ? { flexGrow: 1 } : undefined),
                palette: props.palette,
                interactions: props.interactions,
                reduced: props.reduced,
                pressInScroll: true,
                onTrigger: (anchor) => props.store.openFolderSelectMenu(anchor),
              }),
              Show({
                when: () => localData()?.canCreateChild === true,
                children: (plusScope) =>
                  IconActionButton(plusScope, {
                    icon: fixed('plus'),
                    iconSize: fixed(17.6),
                    size: fixed(HIT_TARGET_MIN),
                    visualSize: props.ctlHeight,
                    tone: fixed('ghost'),
                    label: fixed('新建子收藏夹'),
                    palette: props.palette,
                    interactions: props.interactions,
                    reduced: props.reduced,
                    pressInScroll: true,
                    onTrigger: (anchor) =>
                      props.store.createFolder(
                        'local',
                        localData()?.activeFolderId || undefined,
                        anchor,
                      ),
                  }),
              }),
            ),
          children: (skelScope) =>
            Skeleton(skelScope, {
              width: fixed(140),
              height: props.ctlHeight,
              radius: () => props.ctlHeight() * 0.5,
              color: () => color4f(props.palette().soft),
            }),
        }),
        QueueBarView(headerScope, {
          loading: isDetailLoading,
          queueVisible: () =>
            props.store.queueVisible() &&
            ((localData()?.videos.length ?? 0) > 0 || isDetailLoading()),
          playable: props.store.hasPlayableVideos,
          pending: props.store.pending,
          hasMenu: () => localData()?.hasDetailMenu === true || isDetailLoading(),
          ctlHeight: props.ctlHeight,
          palette: props.palette,
          interactions: props.interactions,
          reduced: props.reduced,
          onPlayAll: () => props.store.playAll(),
          onEnqueueAll: () => props.store.enqueueAll(),
          onMenu: (anchor) => props.store.openDetailMenu('local', anchor),
        }),
      ),
    );
  }

  function renderFilterBar(): LimChild {
    const showFilter = computed(() => {
      const l = localData();
      return (
        l !== null &&
        (l.videos.length > 0 || props.store.localQuery().length > 0 || isDetailLoading())
      );
    });
    const wrapSearch = computed(() => opts.paneWidth() < 346);
    const inputHeight = computed(() => (props.isMobile() ? 44 : 38));
    const inputWidth = computed(() =>
      wrapSearch()
        ? opts.paneWidth()
        : Math.min(
            props.isMobile() ? opts.paneWidth() : 384,
            Math.max(160, opts.paneWidth() - 132),
          ),
    );

    return Show({
      when: showFilter,
      children: () =>
        Show({
          when: isDetailLoading,
          fallback: (barScope) =>
            Flex(
              barScope,
              {
                width: opts.paneWidth,
                direction: () => (wrapSearch() ? 'column' : 'row'),
                align: () => (wrapSearch() ? 'start' : 'center'),
                justify: 'between',
                gap: 10.4,
                shrink: 0,
              },
              TextInput(barScope, {
                value: props.store.localQuery,
                onChange: (val) => props.store.setLocalQuery(val),
                onSubmit: (val) => props.store.setLocalQuery(val),
                onClear: () => props.store.setLocalQuery(''),
                imeAction: 'search',
                placeholder: fixed('搜收藏夹…'),
                leadingIcon: fixed('search'),
                clearable: fixed(true),
                variant: 'filled',
                width: inputWidth,
                height: inputHeight,
                radius: untrack(inputHeight) * 0.5,
                fontSize: fixed(13),
                a11yLabel: fixed('筛选当前收藏夹'),
                palette: props.palette,
                interactions: props.interactions,
                reduced: props.reduced,
              }),
              PillButton(barScope, {
                label: props.store.localSortLabel,
                a11yLabel: () => `排序方式：${props.store.localSortLabel()}`,
                trailingIcon: fixed('down'),
                variant: fixed('soft'),
                height: props.ctlHeight,
                palette: props.palette,
                interactions: props.interactions,
                reduced: props.reduced,
                pressInScroll: true,
                onTrigger: (anchor) => props.store.openSortMenu(anchor),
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
                gap: 10.4,
                shrink: 0,
              },
              Skeleton(skelScope, {
                width: inputWidth,
                height: inputHeight,
                radius: () => inputHeight() * 0.5,
                color: () => color4f(props.palette().soft),
              }),
              Skeleton(skelScope, {
                width: fixed(112),
                height: props.ctlHeight,
                radius: () => props.ctlHeight() * 0.5,
                color: () => color4f(props.palette().soft),
              }),
            ),
        }),
    });
  }

  function renderChildFolderChips(): LimChild {
    return Show({
      when: () => (localData()?.childFolders.length ?? 0) > 0,
      children: (chipsScope) =>
        Row(
          chipsScope,
          { width: opts.paneWidth, wrap: true, gap: 8, shrink: 0 },
          For({
            each: () => localData()?.childFolders ?? [],
            key: (child) => child.id,
            children: (chipScope, child) =>
              Chip(chipScope, {
                label: () => child().name,
                icon: fixed('folder'),
                palette: props.palette,
                interactions: props.interactions,
                reduced: props.reduced,
                pressInScroll: true,
                onClick: () => props.store.selectFolder('local', child().id, props.isWide()),
              }),
          }),
        ),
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
    onController: props.onListController,
    header: (headerScope) =>
      Column(
        headerScope,
        {
          width: opts.paneWidth,
          gap: () => (props.isMobile() ? 16 : 20),
          padding: () => ({ bottom: props.isMobile() ? 16 : 20 }),
          shrink: 0,
        },
        opts.includeTopTabs ? props.renderTopTabs() : null,
        Show({
          when: () => props.initialFailure() === null,
          children: (hdrScope) =>
            Column(
              hdrScope,
              {
                width: opts.paneWidth,
                gap: () => (props.isMobile() ? 16 : 20),
                shrink: 0,
              },
              renderToolbarCard(hdrScope),
              renderFilterBar(),
              renderChildFolderChips(),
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
        { columns: videoCols, columnGap: 16, width: opts.paneWidth },
        Show({
          when: () => row().skeleton,
          fallback: () =>
            For({
              each: () => row().items,
              key: (v) => v.id || v.index,
              children: (tileScope, video) =>
                LibraryVideoTile(tileScope, {
                  item: video,
                  scopeKind: 'local',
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
          when: () => {
            if (props.initialFailure() !== null) return false;
            const l = localData();
            if (l === null || isDetailLoading() || l.videos.length > 0) return false;
            return l.canClearQuery || l.childFolders.length === 0;
          },
          children: (emptyScope) =>
            Card(
              emptyScope,
              {
                palette: props.palette,
                width: opts.paneWidth,
                radius: fixed(16),
                background: () => props.palette().surface,
                style: fixed({ flexShrink: 0 }),
              },
              EmptyState(emptyScope, {
                icon: fixed('favorites'),
                iconTone: 'subtle',
                compact: true,
                minHeight: () => Math.max(220, Math.round(props.viewportHeight() * 0.45)),
                title: () =>
                  localData()?.emptyText ||
                  (props.store.localQuery().length > 0
                    ? `当前收藏夹中没有匹配「${props.store.localQuery()}」的视频`
                    : '这个收藏夹还是空的'),
                actionLabel: () => (localData()?.canClearQuery ? '清除筛选' : undefined),
                onAction: () => {
                  if (localData()?.canClearQuery) {
                    props.store.setLocalQuery('');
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
      ),
  });
}

export function LocalMobileFoldersBranch(
  branchScope: Scope,
  props: FavoritesBranchSharedProps,
): LimChild {
  const t = taffy();
  const localData = computed(() => props.store.local());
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
            (localData()?.folders.length ?? 0) === 0 &&
            (localData()?.loading === true || props.store.loading()),
          fallback: (readyScope) =>
            Column(
              readyScope,
              { width: props.contentWidth, gap: 12, shrink: 0 },
              Row(
                readyScope,
                {
                  width: props.contentWidth,
                  height: HIT_TARGET_MIN,
                  align: 'center',
                  justify: 'between',
                },
                Text(readyScope, {
                  text: fixed('我的收藏夹'),
                  fontSize: fixed(15),
                  fontWeight: fixed(600),
                  color: () => color4f(props.palette().ink),
                  maxLines: fixed(1),
                }),
                Show({
                  when: () => localData()?.canCreate === true,
                  children: (plusScope) =>
                    IconActionButton(plusScope, {
                      icon: fixed('plus'),
                      iconSize: fixed(19),
                      size: fixed(HIT_TARGET_MIN),
                      tone: fixed('ghost'),
                      label: fixed('新建收藏夹'),
                      palette: props.palette,
                      interactions: props.interactions,
                      reduced: props.reduced,
                      pressInScroll: true,
                      onTrigger: (anchor) => props.store.createFolder('local', undefined, anchor),
                    }),
                }),
              ),
              Grid(
                readyScope,
                { columns: 2, columnGap: 12, rowGap: 20, width: props.contentWidth },
                For({
                  each: () => localData()?.folders ?? [],
                  key: (folder) => folder.id,
                  children: (cardScope, folder) =>
                    StackedFolderCard(cardScope, {
                      folder,
                      cardWidth: cardW,
                      palette: props.palette,
                      interactions: props.interactions,
                      reduced: props.reduced,
                      onSelect: () => props.store.selectFolder('local', folder().id, false),
                      onMenu: (anchor) => props.store.openFolderMenu('local', folder().id, anchor),
                    }),
                }),
              ),
            ),
          children: (skelScope) =>
            StackedFolderSkeletonGrid(skelScope, '我的收藏夹', props.contentWidth, props.palette),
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

export function LocalWideBranch(branchScope: Scope, props: FavoritesBranchSharedProps): LimChild {
  const t = taffy();
  const localData = computed(() => props.store.local());
  const railW = computed(() => computeLocalRailWidth(props.contentWidth()));
  const detailW = computed(() =>
    Math.max(240, props.contentWidth() - railW() - FAVORITES_RAIL_GAP),
  );
  const railScrollH = computed(() => Math.max(144, props.splitBodyHeight() - 52 - 24));
  const splitTracks = computed(() => makeSplitGridTracks(railW()));

  function renderLocalRailRow(
    rowScope: Scope,
    folder: Accessor<FavoritesFolderCardItem>,
  ): LimChild {
    const isSelected = computed(
      () => folder().active || folder().id === localData()?.activeFolderId,
    );
    let rowHandle: NodeHandle | null = null;
    let cancelledByScroll = false;
    const interactive = useInteractive(rowScope, props.interactions, {
      onClick: () => {
        props.store.selectFolder('local', folder().id, true);
      },
      onContextMenu: (handle, pointer) => {
        if (folder().hasMenu) {
          props.store.openFolderMenu(
            'local',
            folder().id,
            measureAnchorBox(handle ?? rowHandle, pointer, {
              fallbackWidth: Math.max(1, railW()),
              fallbackHeight: 60,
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
            'local',
            folder().id,
            measureAnchorBox(rowHandle, pointer, {
              fallbackWidth: Math.max(1, railW()),
              fallbackHeight: 60,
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
        style: computed<TaffyStyle>(() => ({
          display: t.Display.Flex,
          flexDirection: t.FlexDirection.Row,
          alignItems: t.AlignItems.Center,
          flexShrink: 0,
          gap: { width: t.LengthPercentage.length(10) },
          padding: {
            left: t.LengthPercentage.length(10),
            right: t.LengthPercentage.length(10),
          },
          size: { width: t.Dimension.length(railW()), height: t.Dimension.length(60) },
        })),
        visual: () => {
          const p = props.palette();
          const active = isSelected();
          const hovered = !props.reduced() && interactive.hovered();
          const w = railW();
          const shape: NodeShape = {
            kind: 'RRect',
            rect: { x: 0, y: 0, width: w, height: 60 },
            radius: 16,
          };
          const bg = active ? p.surface : hovered ? p.hover : undefined;
          const spec: VisualSpec = {
            shape,
            hit: HitMode.Auto,
            ...(bg !== undefined
              ? { underlay: [{ op: 'shape', paint: { color: color4f(bg), antiAlias: true } }] }
              : {}),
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
            alignItems: t.AlignItems.Center,
            justifyContent: t.JustifyContent.Center,
            flexShrink: 0,
            size: { width: t.Dimension.length(40), height: t.Dimension.length(40) },
          }),
          visual: () => ({
            shape: { kind: 'RRect', rect: { x: 0, y: 0, width: 40, height: 40 }, radius: 10 },
            clip: ClipScope.Children,
            hit: HitMode.IgnoreSubtree,
            underlay: [
              { op: 'shape', paint: { color: color4f(props.palette().soft), antiAlias: true } },
            ],
          }),
        },
        Show({
          when: () => folder().coverAsset.length > 0,
          fallback: (fbScope) =>
            Icon(fbScope, {
              name: fixed('favorites'),
              size: fixed(20),
              color: () => color4f(props.palette().muted),
            }),
          children: (imgScope) =>
            Image(imgScope, {
              assetKey: () => folder().coverAsset,
              role: fixed('thumbnail'),
              width: fixed(40),
              height: fixed(40),
              radius: fixed(10),
              backdrop: () => color4f(props.palette().soft),
            }),
        }),
      ),
      Column(
        rowScope,
        { grow: 1, shrink: 1, minWidth: 0, gap: 3 },
        Text(rowScope, {
          text: () => folder().title,
          fontSize: fixed(14),
          fontWeight: () => (isSelected() ? 600 : 400),
          color: () => color4f(props.palette().ink),
          maxLines: fixed(1),
          ellipsis: fixed(true),
        }),
        Text(rowScope, {
          text: () => folder().countText || folder().meta,
          fontSize: fixed(12),
          color: () => color4f(props.palette().muted),
          maxLines: fixed(1),
          ellipsis: fixed(true),
        }),
      ),
    );
  }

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
    Grid(
      branchScope,
      {
        columns: splitTracks,
        columnGap: FAVORITES_RAIL_GAP,
        width: props.contentWidth,
        height: props.splitBodyHeight,
        align: 'start',
      },
      Column(
        branchScope,
        { width: railW, height: props.splitBodyHeight, shrink: 0 },
        Row(
          branchScope,
          { width: railW, height: HIT_TARGET_MIN, align: 'center', justify: 'between' },
          Text(branchScope, {
            text: fixed('我的收藏夹'),
            fontSize: fixed(15),
            fontWeight: fixed(600),
            color: () => color4f(props.palette().ink),
            maxLines: fixed(1),
          }),
          Show({
            when: () => localData()?.canCreate === true,
            children: (plusScope) =>
              IconActionButton(plusScope, {
                icon: fixed('plus'),
                iconSize: fixed(18),
                size: fixed(HIT_TARGET_MIN),
                tone: fixed('ghost'),
                label: fixed('新建收藏夹'),
                palette: props.palette,
                interactions: props.interactions,
                reduced: props.reduced,
                pressInScroll: true,
                onTrigger: (anchor) => props.store.createFolder('local', undefined, anchor),
              }),
          }),
        ),
        Spacer({ height: 8 }),
        Show({
          when: () =>
            (localData()?.folders.length ?? 0) === 0 &&
            (localData()?.loading === true || props.store.loading()),
          fallback: (railListScope) =>
            ScrollView(
              railListScope,
              { axes: 'vertical', width: railW, height: railScrollH },
              Column(
                railListScope,
                { width: railW, gap: 4, shrink: 0 },
                For({
                  each: () => localData()?.folders ?? [],
                  key: (folder) => folder.id,
                  children: (rowScope, folder) => renderLocalRailRow(rowScope, folder),
                }),
              ),
            ),
          children: (skelScope) =>
            Column(
              skelScope,
              { width: railW, gap: 4, shrink: 0 },
              For({
                each: () => FAVORITES_FOLDER_SKELETON_INDICES,
                key: (idx) => idx,
                children: (rScope) =>
                  Row(
                    rScope,
                    {
                      width: railW,
                      height: 60,
                      align: 'center',
                      gap: 10,
                      padding: { left: 10, right: 10 },
                    },
                    Skeleton(rScope, {
                      width: fixed(40),
                      height: fixed(40),
                      radius: fixed(10),
                      color: () => color4f(props.palette().soft),
                    }),
                    Column(
                      rScope,
                      { grow: 1, shrink: 1, minWidth: 0, gap: 8 },
                      Skeleton(rScope, {
                        width: () => Math.max(40, (railW() - 76) * 0.72),
                        height: fixed(13),
                        radius: fixed(6),
                        color: () => color4f(props.palette().soft),
                      }),
                      Skeleton(rScope, {
                        width: () => Math.max(30, (railW() - 76) * 0.45),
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
      LocalDetailPane(branchScope, props, {
        paneWidth: detailW,
        listWidth: detailW,
        listHeight: props.splitBodyHeight,
        listPadding: () => ({ bottom: props.geometry().paddingBottom }),
        includeTopTabs: false,
      }),
    ),
  );
}
