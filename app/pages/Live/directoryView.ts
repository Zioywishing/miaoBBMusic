/**
 * Pure TS Signals Live directory view (`LiveDirectoryView`).
 *
 * Top `Tabs` (`热门直播` / `我的关注`), guest login gate for `我的关注`, horizontal parent
 * & sub-area filter `Chip` strips (>= 44 dp), and responsive `VirtualGrid` of `LiveRoomCard`
 * tiles with `primaryScroll`, infinite pagination (`loadMore`), skeleton, and `RetryState`.
 */

import {
  For,
  LimNode,
  Show,
  computed,
  fixed,
  untrack,
  watch,
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import { HitMode, taffy, type TaffyStyle, type VisualSpec } from '@lim/ui-core';
import type { InteractionRegistry } from '@lim/signals-widgets';
import {
  Button,
  Card,
  Chip,
  Column,
  Divider,
  EmptyState,
  Grid,
  RetryState,
  Row,
  ScrollView,
  Skeleton,
  Spinner,
  Tabs,
  Text,
  VirtualGrid,
  createTabContentFade,
  type TabItem,
  type VirtualGridController,
} from '../../components';
import type {
  LiveAreaOption,
  LiveDirectoryTab,
  LiveParentAreaOption,
  LiveRoomCardItem,
} from '../../contracts/live';
import type { LoadFailure } from '../../contracts/loadFailure';
import type { PageFrame } from '../../contracts/page';
import type { LiveStore } from '../../stores/live';
import {
  HIT_TARGET_MIN,
  NARROW_BREAKPOINT,
  RADIUS,
  TYPOGRAPHY,
  WIDE_BREAKPOINT,
  color4f,
  type ThemePalette,
} from '../../theme/tokens';
import { clamp } from '../../utils/collections';
import { LiveRoomCard, computeLiveRoomCardHeight } from './liveRoomCard';

export const LIVE_TABS_HEIGHT = HIT_TARGET_MIN;
export const LIVE_DIRECTORY_TABS: readonly TabItem<LiveDirectoryTab>[] = Object.freeze([
  { id: 'popular', label: '热门直播' },
  { id: 'followed', label: '我的关注' },
]);

const EMPTY_ROOMS: readonly LiveRoomCardItem[] = Object.freeze([]);
const EMPTY_PARENTS: readonly LiveParentAreaOption[] = Object.freeze([]);
const EMPTY_SUB_AREAS: readonly LiveAreaOption[] = Object.freeze([]);
const AREA_SKELETON_WIDTHS: readonly number[] = Object.freeze([64, 76, 72, 84, 68, 74]);

export interface LiveGridMetrics {
  readonly mobile: boolean;
  readonly columns: number;
  readonly columnGap: number;
  readonly rowGap: number;
  readonly cardWidth: number;
  readonly coverHeight: number;
  readonly rowHeight: number;
}

export function computeLiveGridMetrics(
  viewportWidth: number,
  contentWidth: number,
): LiveGridMetrics {
  const safeVp = Number.isFinite(viewportWidth) ? Math.max(1, viewportWidth) : 1;
  const safeContent = Number.isFinite(contentWidth) ? Math.max(1, contentWidth) : 1;
  const mobile = safeVp <= NARROW_BREAKPOINT;
  const columnGap = mobile ? 12 : 16;
  const rowGap = mobile ? 18 : 22;
  const maxCols = mobile ? 2 : safeVp < WIDE_BREAKPOINT ? 3 : 4;
  const rawCols = Math.floor((safeContent + columnGap) / (220 + columnGap));
  const columns = mobile && safeContent >= 340 ? 2 : clamp(rawCols, 1, maxCols);
  const cardWidth = Math.max(1, (safeContent - columnGap * (columns - 1)) / columns);
  return {
    mobile,
    columns,
    columnGap,
    rowGap,
    cardWidth,
    coverHeight: (cardWidth * 9) / 16,
    rowHeight: computeLiveRoomCardHeight(cardWidth),
  };
}

export interface LiveDirectoryViewProps {
  readonly width: Accessor<number>;
  readonly viewportHeight: Accessor<number>;
  readonly frame: Accessor<PageFrame>;
  readonly palette: Accessor<ThemePalette>;
  readonly reduced: Accessor<boolean>;
  readonly interactions: InteractionRegistry;
  readonly store: LiveStore;
  readonly onGridController?: ((ctrl: VirtualGridController) => void) | undefined;
}

function buildSkeletonGrid(
  scope: Scope,
  metrics: Accessor<LiveGridMetrics>,
  contentWidth: Accessor<number>,
  palette: Accessor<ThemePalette>,
): LimChild {
  const softColor = computed(() => color4f(palette().soft));
  const keys = computed<readonly number[]>(() => {
    const cols = Math.max(1, metrics().columns);
    return Array.from({ length: Math.ceil(Math.max(8, cols * 2) / cols) * cols }, (_, i) => i);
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
      each: keys,
      key: (idx) => idx,
      children: (itemScope) => {
        const cardW = computed(() => metrics().cardWidth);
        return Column(
          itemScope,
          { width: cardW, shrink: 0, visual: fixed({ hit: HitMode.IgnoreSubtree }) },
          Skeleton(itemScope, {
            width: cardW,
            height: () => metrics().coverHeight,
            radius: fixed(RADIUS.cover),
            color: softColor,
          }),
          Column(
            itemScope,
            { width: cardW, gap: 6, padding: { top: 8 }, shrink: 0 },
            Skeleton(itemScope, {
              width: cardW,
              height: fixed(14),
              radius: fixed(6),
              color: softColor,
            }),
            Skeleton(itemScope, {
              width: () => Math.max(1, cardW() * 0.68),
              height: fixed(13),
              radius: fixed(6),
              color: softColor,
            }),
            Row(
              itemScope,
              { align: 'center', gap: 8, padding: { top: 4 } },
              Skeleton(itemScope, {
                width: fixed(28),
                height: fixed(28),
                radius: fixed(14),
                color: softColor,
              }),
              Skeleton(itemScope, {
                width: () => Math.max(1, cardW() * 0.48),
                height: fixed(12),
                radius: fixed(5),
                color: softColor,
              }),
            ),
          ),
        );
      },
    }),
  );
}

export function LiveDirectoryView(scope: Scope, props: LiveDirectoryViewProps): LimChild {
  const t = taffy();
  const contentWidth = computed(() => Math.max(1, props.frame().width));
  const leftPad = computed(() => Math.max(0, props.frame().x));
  const rightPad = computed(() => Math.max(0, props.width() - props.frame().x - contentWidth()));

  const activeTab = computed<LiveDirectoryTab>(() => props.store.directory()?.tab ?? 'popular');
  const authenticated = computed(() => props.store.directory()?.authenticated === true);
  const dirLoading = computed(
    () => props.store.directory()?.loading === true || props.store.loading(),
  );
  const dirAppending = computed(() => props.store.directory()?.appending === true);
  const dirHasMore = computed(() => props.store.directory()?.hasMore === true);
  const selectedParentId = computed(() => props.store.directory()?.selectedParentId ?? '0');
  const selectedAreaId = computed(() => props.store.directory()?.selectedAreaId ?? '0');
  const parentAreas = computed(() => props.store.directory()?.parentAreas ?? EMPTY_PARENTS);
  const rooms = computed(() => props.store.directory()?.rooms ?? EMPTY_ROOMS);
  const showFollowLoginGate = computed(() => activeTab() === 'followed' && !authenticated());

  const activeParentId = computed(() => {
    const expanded = props.store.expandedParentId();
    if (expanded.length > 0 && parentAreas().some((p) => p.id === expanded)) return expanded;
    const sel = selectedParentId();
    return sel !== '0' && parentAreas().some((p) => p.id === sel) ? sel : '';
  });
  const activeSubAreas = computed<readonly LiveAreaOption[]>(() => {
    const pid = activeParentId();
    return pid.length === 0
      ? EMPTY_SUB_AREAS
      : (parentAreas().find((p) => p.id === pid)?.children ?? EMPTY_SUB_AREAS);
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

  const bodyViewportHeight = computed(() =>
    Math.max(1, props.viewportHeight() - (props.frame().y + LIVE_TABS_HEIGHT + 1)),
  );
  const gridMetrics = computed(() => computeLiveGridMetrics(props.width(), contentWidth()));
  const tabFade = createTabContentFade(
    scope,
    computed(() => `${activeTab()}:${selectedParentId()}:${selectedAreaId()}`),
    props.reduced,
  );

  let gridCtrl: VirtualGridController | null = null;
  let lastResetToken = untrack(props.store.scrollResetToken);
  watch(scope, props.store.scrollResetToken, (nextToken) => {
    if (nextToken > lastResetToken) gridCtrl?.scrollToOffset(0, !untrack(props.reduced));
    lastResetToken = nextToken;
  });

  const visibleRooms = computed(() => (initialFailure() === null ? rooms() : EMPTY_ROOMS));
  const emptyMessage = computed(() =>
    activeTab() === 'followed'
      ? '关注的主播当前均未开播'
      : selectedParentId() !== '0'
        ? '当前分区暂时没有直播'
        : '暂时没有推荐直播',
  );

  const chipRowContentStyle = fixed<TaffyStyle>({
    alignItems: t.AlignItems.Center,
    gap: { width: t.LengthPercentage.length(8) },
  });

  const makeAreaChip = (
    s: Scope,
    label: string | Accessor<string>,
    selected: Accessor<boolean>,
    onClick: () => void,
  ): LimChild =>
    Chip(s, {
      label: typeof label === 'string' ? fixed(label) : label,
      selected,
      minHitHeight: HIT_TARGET_MIN,
      pressInScroll: true,
      palette: props.palette,
      interactions: props.interactions,
      reduced: props.reduced,
      onClick,
    });

  const renderAreaHeader = (headerScope: Scope): LimChild =>
    Column(
      headerScope,
      {
        width: contentWidth,
        gap: 8,
        padding: { bottom: 12 },
        shrink: 0,
        visual: fixed({ hit: HitMode.PassThroughSelf }),
      },
      Show({
        when: refreshFailure,
        children: (refreshScope) =>
          RetryState(refreshScope, {
            failure: refreshFailure,
            onRetry: () => props.store.retry('refresh'),
            busy: dirLoading,
            width: contentWidth,
            palette: props.palette,
            interactions: props.interactions,
            reduced: props.reduced,
            pressInScroll: true,
          }),
      }),
      Show({
        when: () => activeTab() === 'popular' && (parentAreas().length > 0 || dirLoading()),
        children: (areasScope) =>
          Column(
            areasScope,
            {
              width: contentWidth,
              gap: 4,
              shrink: 0,
              visual: fixed({ hit: HitMode.PassThroughSelf }),
            },
            Show({
              when: () => parentAreas().length > 0,
              fallback: (skelScope) =>
                Row(
                  skelScope,
                  {
                    width: contentWidth,
                    align: 'center',
                    gap: 8,
                    height: HIT_TARGET_MIN,
                    visual: fixed({ hit: HitMode.IgnoreSubtree }),
                  },
                  For({
                    each: () => AREA_SKELETON_WIDTHS,
                    key: (w) => w,
                    children: (cs, wAcc) =>
                      Skeleton(cs, {
                        width: wAcc,
                        height: fixed(32),
                        radius: fixed(RADIUS.pill),
                        color: () => color4f(props.palette().soft),
                      }),
                  }),
                ),
              children: (stripScope) =>
                ScrollView(
                  stripScope,
                  {
                    axes: 'horizontal',
                    width: contentWidth,
                    height: fixed(HIT_TARGET_MIN),
                    contentStyle: chipRowContentStyle,
                  },
                  makeAreaChip(
                    stripScope,
                    '全部分区',
                    () => selectedParentId() === '0',
                    () => props.store.selectArea('0', '0'),
                  ),
                  For({
                    each: parentAreas,
                    key: (area) => area.id,
                    children: (cs, area) =>
                      makeAreaChip(
                        cs,
                        () => area().name,
                        () => selectedParentId() === area().id,
                        () => props.store.selectArea(untrack(area).id, '0'),
                      ),
                  }),
                ),
            }),
            Show({
              when: () => activeSubAreas().length > 0,
              children: (subScope) =>
                ScrollView(
                  subScope,
                  {
                    axes: 'horizontal',
                    width: contentWidth,
                    height: fixed(HIT_TARGET_MIN),
                    contentStyle: chipRowContentStyle,
                  },
                  makeAreaChip(
                    subScope,
                    '全部',
                    () => selectedParentId() === activeParentId() && selectedAreaId() === '0',
                    () => props.store.selectArea(untrack(activeParentId), '0'),
                  ),
                  For({
                    each: activeSubAreas,
                    key: (sub) => sub.id,
                    children: (cs, sub) =>
                      makeAreaChip(
                        cs,
                        () => sub().name,
                        () =>
                          selectedParentId() === activeParentId() && selectedAreaId() === sub().id,
                        () => props.store.selectArea(untrack(activeParentId), untrack(sub).id),
                      ),
                  }),
                ),
            }),
          ),
      }),
    );

  const renderLoginGate = (gateScope: Scope): LimChild =>
    ScrollView(
      gateScope,
      { axes: 'vertical', primary: true, width: props.width, height: bodyViewportHeight },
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
            minSize: { height: t.Dimension.length(Math.max(260, bodyViewportHeight() * 0.7)) },
          })),
          visual: fixed({ hit: HitMode.PassThroughSelf }),
        },
        Card(
          gateScope,
          {
            palette: props.palette,
            radius: fixed(RADIUS.card),
            outlined: fixed(true),
            style: fixed({
              flexShrink: 0,
              size: { width: t.Dimension.percent(1) },
              maxSize: { width: t.Dimension.length(420) },
            }),
          },
          EmptyState(gateScope, {
            icon: fixed('live'),
            title: fixed('登录后查看关注的直播'),
            description: fixed('登录 B 站账号即可查看你关注的主播开播动态'),
            actionLabel: fixed('去登录'),
            onAction: () => props.store.goLogin(),
            palette: props.palette,
            interactions: props.interactions,
            reduced: props.reduced,
          }),
        ),
      ),
    );

  const renderRoomsGrid = (gridScope: Scope): LimChild => {
    const initialOffset = untrack(props.store.initialScrollY);
    return LimNode(
      {
        style: computed<TaffyStyle>(() => ({
          display: t.Display.Flex,
          flexDirection: t.FlexDirection.Column,
          flexShrink: 0,
          size: {
            width: t.Dimension.length(props.width()),
            height: t.Dimension.length(bodyViewportHeight()),
          },
        })),
        visual: (): VisualSpec => ({
          hit: HitMode.PassThroughSelf,
          ...(tabFade.active() ? { layer: { opacity: tabFade.handle } } : {}),
        }),
      },
      VirtualGrid<LiveRoomCardItem>(gridScope, {
        items: visibleRooms,
        keyOf: (room, idx) => (room.roomId.length > 0 ? room.roomId : `live:${idx}`),
        columns: () => gridMetrics().columns,
        columnGap: () => gridMetrics().columnGap,
        rowGap: () => gridMetrics().rowGap,
        rowHeight: () => gridMetrics().rowHeight,
        overscanRows: 1,
        primary: true,
        width: props.width,
        viewportHeight: bodyViewportHeight,
        ...(initialOffset > 0 ? { initialOffset } : {}),
        padding: computed(() => ({
          top: 12,
          left: leftPad(),
          right: rightPad(),
          bottom: props.frame().bottom + 24,
        })),
        onEndReached: () => props.store.loadMore(),
        onController: (ctrl) => {
          gridCtrl = ctrl;
          props.onGridController?.(ctrl);
        },
        header: renderAreaHeader,
        renderItem: (itemScope, room) => {
          const initialUid = untrack(room).uid.trim();
          const hasAuthor = initialUid.length > 0 && initialUid !== '0';
          return LiveRoomCard(itemScope, {
            room,
            width: () => gridMetrics().cardWidth,
            palette: props.palette,
            interactions: props.interactions,
            reduced: props.reduced,
            onClick: () => props.store.openRoom(untrack(room).roomId),
            ...(hasAuthor
              ? { onAuthorClick: () => props.store.openAuthor(untrack(room).uid) }
              : {}),
          });
        },
        footer: (footerScope) =>
          Column(
            footerScope,
            { width: contentWidth, shrink: 0, visual: fixed({ hit: HitMode.PassThroughSelf }) },
            Show({
              when: initialFailure,
              children: (retryScope) =>
                RetryState(retryScope, {
                  failure: initialFailure,
                  onRetry: () => props.store.retry('initial'),
                  busy: dirLoading,
                  width: contentWidth,
                  palette: props.palette,
                  interactions: props.interactions,
                  reduced: props.reduced,
                  pressInScroll: true,
                }),
            }),
            Show({
              when: () => initialFailure() === null && dirLoading() && rooms().length === 0,
              children: (skelScope) =>
                buildSkeletonGrid(skelScope, gridMetrics, contentWidth, props.palette),
            }),
            Show({
              when: () => initialFailure() === null && !dirLoading() && rooms().length === 0,
              children: (emptyScope) =>
                EmptyState(emptyScope, {
                  icon: fixed('live'),
                  title: emptyMessage,
                  actionLabel: fixed('刷新'),
                  onAction: () => props.store.refresh(),
                  secondaryActionLabel: () =>
                    activeTab() === 'popular' && selectedParentId() !== '0'
                      ? '查看全部分区'
                      : undefined,
                  onSecondaryAction: () => props.store.selectArea('0', '0'),
                  palette: props.palette,
                  interactions: props.interactions,
                  reduced: props.reduced,
                }),
            }),
            Show({
              when: appendFailure,
              children: (appendErrScope) =>
                Column(
                  appendErrScope,
                  {
                    width: contentWidth,
                    padding: { top: 16 },
                    shrink: 0,
                    visual: fixed({ hit: HitMode.PassThroughSelf }),
                  },
                  RetryState(appendErrScope, {
                    failure: appendFailure,
                    onRetry: () => props.store.retry('append'),
                    busy: dirAppending,
                    width: contentWidth,
                    palette: props.palette,
                    interactions: props.interactions,
                    reduced: props.reduced,
                    pressInScroll: true,
                  }),
                ),
            }),
            Show({
              when: () => appendFailure() === null && dirAppending() && visibleRooms().length > 0,
              children: (moreScope) =>
                Row(
                  moreScope,
                  {
                    width: contentWidth,
                    align: 'center',
                    justify: 'center',
                    gap: 8,
                    padding: { top: 18, bottom: 12 },
                    shrink: 0,
                  },
                  Spinner(moreScope, {
                    size: fixed(16),
                    color: () => color4f(props.palette().muted),
                    palette: props.palette,
                    reduced: props.reduced,
                  }),
                  Text(moreScope, {
                    text: fixed('正在加载更多直播…'),
                    fontSize: fixed(TYPOGRAPHY.caption),
                    color: () => color4f(props.palette().muted),
                    maxLines: fixed(1),
                  }),
                ),
            }),
            Show({
              when: () =>
                appendFailure() === null &&
                !dirLoading() &&
                !dirAppending() &&
                !dirHasMore() &&
                visibleRooms().length > 0,
              children: (endScope) =>
                Row(
                  endScope,
                  {
                    width: contentWidth,
                    align: 'center',
                    justify: 'center',
                    padding: { top: 20, bottom: 8 },
                    shrink: 0,
                  },
                  Text(endScope, {
                    text: fixed('已浏览全部直播'),
                    fontSize: fixed(TYPOGRAPHY.micro),
                    color: () => color4f(props.palette().muted),
                    maxLines: fixed(1),
                  }),
                ),
            }),
          ),
      }),
    );
  };

  return Column(
    scope,
    {
      width: props.width,
      height: props.viewportHeight,
      shrink: 0,
      visual: () => ({
        hit: HitMode.PassThroughSelf,
        underlay: [{ op: 'shape', paint: { color: color4f(props.palette().bg), antiAlias: true } }],
      }),
    },
    Column(
      scope,
      {
        width: props.width,
        padding: computed(() => ({ top: props.frame().y, left: leftPad(), right: rightPad() })),
        shrink: 0,
        visual: fixed({ hit: HitMode.PassThroughSelf }),
      },
      Row(
        scope,
        {
          width: contentWidth,
          align: 'center',
          justify: 'between',
          height: LIVE_TABS_HEIGHT,
          shrink: 0,
          visual: fixed({ hit: HitMode.PassThroughSelf }),
        },
        Tabs<LiveDirectoryTab>(scope, {
          items: () => LIVE_DIRECTORY_TABS,
          activeId: activeTab,
          onSelect: (tab) => props.store.selectTab(tab),
          itemWidth: () => 96,
          height: LIVE_TABS_HEIGHT,
          palette: props.palette,
          interactions: props.interactions,
          reduced: props.reduced,
        }),
        Button(scope, {
          variant: 'ghost',
          icon: fixed('refresh'),
          label: fixed('刷新'),
          minHitHeight: HIT_TARGET_MIN,
          fontSize: fixed(TYPOGRAPHY.caption),
          disabled: dirLoading,
          palette: props.palette,
          interactions: props.interactions,
          reduced: props.reduced,
          onClick: () => props.store.refresh(),
        }),
      ),
      Divider(scope, { palette: props.palette }),
    ),
    Show({ when: showFollowLoginGate, children: renderLoginGate, fallback: renderRoomsGrid }),
  );
}
