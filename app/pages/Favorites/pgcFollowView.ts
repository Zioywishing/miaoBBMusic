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
import { HitMode, taffy, type NodeHandle, type TaffyStyle, type VisualSpec } from '@lim/ui-core';
import { A11yRole, useInteractive } from '@lim/signals-widgets';
import {
  Card,
  Column,
  Divider,
  EmptyState,
  Grid,
  Icon,
  IconActionButton,
  RetryState,
  Row,
  SegmentedControl,
  Skeleton,
  Spacer,
  Tabs,
  Text,
  VirtualList,
  createTabContentFade,
} from '../../components';
import type { LoadFailure } from '../../contracts/loadFailure';
import { measureAnchorBox } from '../../native/measureAnchor';
import { createTactileScale } from '../../native/motion';
import type { FavoritesPgcSeasonView, FavoritesPgcTabOption } from '../../stores/favorites';
import { SCALE } from '../../theme/motion';
import { HIT_TARGET_MIN, TYPOGRAPHY, color4f } from '../../theme/tokens';
import { chunkIntoRows, quantizeDp } from '../../utils/collections';
import {
  PosterFrame,
  activePgcOptionId,
  findPgcOptionById,
  pgcOptionsToTabItems,
  type PgcViewProps,
} from './shared';

export const PGC_COMPACT_BREAKPOINT = 680;
export const PGC_SMALL_BREAKPOINT = 420;
export const PGC_SEASON_SKELETON_COUNT = 6;

const POSTER_ASPECT_RATIO = 4 / 3;
const NOTICE_CARD_MAX_WIDTH = 448;

export interface PgcCardMetrics {
  readonly pad: number;
  readonly gap: number;
  readonly posterWidth: number;
  readonly posterHeight: number;
  readonly cardHeight: number;
}

export function computePgcSeasonColumns(contentWidth: number, viewportWidth: number): number {
  if (viewportWidth <= PGC_COMPACT_BREAKPOINT) return 1;
  return Math.max(1, Math.floor((contentWidth + 16) / 320));
}

export function computePgcSeasonCardMetrics(viewportWidth: number): PgcCardMetrics {
  const small = viewportWidth <= PGC_SMALL_BREAKPOINT;
  const pad = small ? 13 : quantizeDp(14.6);
  const gap = small ? 12 : quantizeDp(14.4);
  const posterWidth = small ? 72 : 88;
  const posterHeight = quantizeDp(posterWidth * POSTER_ASPECT_RATIO);
  return {
    pad,
    gap,
    posterWidth,
    posterHeight,
    cardHeight: Math.ceil(posterHeight + pad * 2),
  };
}

interface SeasonRowSlice {
  readonly key: string;
  readonly skeleton: boolean;
  readonly items: readonly FavoritesPgcSeasonView[];
  readonly skeletonSlots: readonly number[];
}

export function PgcFollowView(scope: Scope, props: PgcViewProps): LimChild {
  const t = taffy();

  const pgcData = computed(() => props.store.pgc());
  const isCompact = computed(() => props.width() <= PGC_COMPACT_BREAKPOINT);
  const isSmall = computed(() => props.width() <= PGC_SMALL_BREAKPOINT);
  const touchControls = computed(() => props.width() <= 600 || props.store.coarse());

  const columns = computed(() => computePgcSeasonColumns(props.contentWidth(), props.width()));
  const metrics = computed(() => computePgcSeasonCardMetrics(props.width()));
  const rowGap = computed(() => (isCompact() ? 12 : 16));

  const kindOptions = computed<readonly FavoritesPgcTabOption[]>(() => pgcData()?.kindTabs ?? []);
  const statusOptions = computed<readonly FavoritesPgcTabOption[]>(
    () => pgcData()?.statusTabs ?? [],
  );
  const kindItems = computed(() => pgcOptionsToTabItems(kindOptions()));
  const statusItems = computed(() => pgcOptionsToTabItems(statusOptions()));
  const activeKindId = computed(() => activePgcOptionId(kindOptions()));
  const activeStatusId = computed(() => activePgcOptionId(statusOptions()));
  const segWidth = computed(() => Math.min(isCompact() ? 216 : 228, props.contentWidth()));
  const initialSegHeight = untrack(() => (props.width() <= PGC_COMPACT_BREAKPOINT ? 40 : 36));

  const fadeKey = computed(() => `${activeKindId()}|${activeStatusId()}`);
  const contentFadeSlot = createTabContentFade(scope, fadeKey, props.reduced);

  const showNotice = computed(() => pgcData()?.notice !== null && pgcData()?.notice !== undefined);
  const showSkeleton = computed(() => {
    const p = pgcData();
    return p !== null && p.notice === null && p.loading && p.items.length === 0;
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

  const rowSlices = computed<readonly SeasonRowSlice[]>(() => {
    const p = pgcData();
    if (p === null || p.notice !== null || initialFailure() !== null) return [];
    const cols = columns();
    if (p.loading && p.items.length === 0) {
      const rows: SeasonRowSlice[] = [];
      for (let i = 0; i < PGC_SEASON_SKELETON_COUNT; i += cols) {
        const count = Math.min(cols, PGC_SEASON_SKELETON_COUNT - i);
        rows.push({
          key: `pgc-skel-row-${i}-${cols}`,
          skeleton: true,
          items: [],
          skeletonSlots: Array.from({ length: count }, (_, offset) => i + offset),
        });
      }
      return rows;
    }
    if (p.items.length === 0) return [];
    return chunkIntoRows(p.items, cols).map((slice) => ({
      key: `pgc-row-${slice.map((item) => item.seasonId || item.index).join(',')}`,
      skeleton: false,
      items: slice,
      skeletonSlots: [],
    }));
  });

  function renderSeasonCardSkeleton(cardScope: Scope): LimChild {
    const pad = () => metrics().pad;
    const gap = () => metrics().gap;
    const pw = () => metrics().posterWidth;
    const ph = () => metrics().posterHeight;
    const h = () => metrics().cardHeight;

    return Card(
      cardScope,
      {
        palette: props.palette,
        height: h,
        radius: fixed(12),
        background: () => props.palette().surface,
        padding: pad,
        style: fixed({ flexShrink: 0, size: { width: t.Dimension.percent(1) } }),
      },
      Row(
        cardScope,
        { width: '100%', height: ph, gap, align: 'start' },
        Skeleton(cardScope, {
          width: pw,
          height: ph,
          radius: fixed(10),
          color: () => color4f(props.palette().soft),
        }),
        Column(
          cardScope,
          { grow: 1, shrink: 1, minWidth: 0, height: ph, justify: 'between' },
          Column(
            cardScope,
            { width: '100%', gap: 8 },
            Skeleton(cardScope, {
              width: fixed('100%'),
              height: fixed(16),
              radius: fixed(6),
              color: () => color4f(props.palette().soft),
            }),
            Skeleton(cardScope, {
              width: fixed(120),
              height: fixed(13),
              radius: fixed(6),
              color: () => color4f(props.palette().soft),
            }),
          ),
          Skeleton(cardScope, {
            width: fixed(140),
            height: fixed(13),
            radius: fixed(6),
            color: () => color4f(props.palette().soft),
          }),
        ),
      ),
    );
  }

  function renderSeasonCard(cardScope: Scope, item: Accessor<FavoritesPgcSeasonView>): LimChild {
    const pad = computed(() => metrics().pad);
    const gap = computed(() => metrics().gap);
    const pw = computed(() => metrics().posterWidth);
    const ph = computed(() => metrics().posterHeight);
    const cardH = computed(() => metrics().cardHeight);
    const cardW = computed(() => {
      const cols = columns();
      return Math.max(1, (props.contentWidth() - 16 * (cols - 1)) / cols);
    });
    const menuVisualSize = computed(() => (touchControls() ? 40 : 32));
    let cardHandle: NodeHandle | null = null;
    let cancelledByScroll = false;

    const triggerSeasonMenu = (anchor: readonly [number, number, number, number]): void => {
      const cur = item();
      props.store.openSeasonMenu(cur.seasonId, cur.followStatus, cur.title, anchor);
    };

    const interactive = useInteractive(cardScope, props.interactions, {
      onClick: () => {
        props.store.openSeason(item().index);
      },
      onContextMenu: (handle, pointer) => {
        triggerSeasonMenu(
          measureAnchorBox(handle ?? cardHandle, pointer, {
            fallbackWidth: cardW(),
            fallbackHeight: cardH(),
          }),
        );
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
        if (cancelledByScroll) return;
        triggerSeasonMenu(
          measureAnchorBox(cardHandle, pointer, {
            fallbackWidth: cardW(),
            fallbackHeight: cardH(),
          }),
        );
      },
      trackPress: true,
      trackHover: true,
      pressInScroll: true,
      a11y: () => ({
        role: A11yRole.Button,
        label: item().title,
        description: item().metaText,
      }),
    });

    const tactileScale = createTactileScale(cardScope, {
      width: cardW,
      height: cardH,
      pressed: () => !props.reduced() && interactive.pressed(),
      hovered: () => !props.reduced() && !props.store.coarse() && interactive.hovered(),
      reduced: props.reduced,
      pressScale: SCALE.press,
      hoverScale: SCALE.hover,
    });

    const cardStyle = computed<TaffyStyle>(() => {
      const p = pad();
      const lp = t.LengthPercentage.length(p);
      return {
        display: t.Display.Flex,
        flexDirection: t.FlexDirection.Row,
        alignItems: t.AlignItems.FlexStart,
        flexShrink: 0,
        gap: { width: t.LengthPercentage.length(gap()) },
        padding: { top: lp, right: lp, bottom: lp, left: lp },
        size: {
          width: t.Dimension.percent(1),
          height: t.Dimension.length(cardH()),
        },
      };
    });

    const cardVisual = (): VisualSpec => ({
      shape: { kind: 'SelfRRect', radius: 12 },
      hit: HitMode.Auto,
      transform: tactileScale.handle,
      underlay: [
        {
          op: 'shape',
          paint: { color: color4f(props.palette().surface), antiAlias: true },
        },
      ],
    });

    const hasWatchedProgress = computed(() => {
      const cur = item();
      return cur.progressText.length > 0 && cur.progressText !== '尚未观看';
    });

    return LimNode(
      {
        style: cardStyle,
        visual: cardVisual,
        attach: interactive.attach,
        onMountNode: (handle) => {
          cardHandle = handle;
        },
        onUnmountNode: () => {
          cardHandle = null;
        },
      },
      PosterFrame(cardScope, {
        assetKey: () => item().coverAsset,
        mediaKey: () => item().mediaKey,
        mediaTitle: () => item().title,
        width: pw,
        height: ph,
        radius: 10,
        palette: props.palette,
      }),
      Column(
        cardScope,
        {
          grow: 1,
          shrink: 1,
          minWidth: 0,
          height: ph,
          justify: 'between',
        },
        Column(
          cardScope,
          { width: '100%', gap: 5.6, style: fixed({ position: t.Position.Relative }) },
          Row(
            cardScope,
            {
              width: '100%',
              minHeight: 40,
              align: 'start',
              padding: () => ({ right: menuVisualSize() + 2 }),
            },
            Text(cardScope, {
              text: () => item().title,
              fontSize: () => (isSmall() ? 14 : 14.72),
              fontWeight: fixed(600),
              lineHeight: () => (isSmall() ? 14 : 14.72) * 1.4,
              color: () => color4f(props.palette().ink),
              maxLines: fixed(2),
              ellipsis: fixed(true),
              style: fixed({
                flexGrow: 1,
                flexShrink: 1,
                minSize: { width: t.Dimension.length(0) },
              }),
            }),
          ),
          IconActionButton(cardScope, {
            icon: fixed('more'),
            iconSize: fixed(16),
            size: fixed(HIT_TARGET_MIN),
            visualSize: menuVisualSize,
            tone: fixed('ghost'),
            label: () => `更多操作 ${item().title}`,
            palette: props.palette,
            interactions: props.interactions,
            reduced: props.reduced,
            pressInScroll: true,
            style: fixed({
              position: t.Position.Absolute,
              inset: {
                top: t.LengthPercentageAuto.length(-6),
                right: t.LengthPercentageAuto.length(-6),
              },
            }),
            onTrigger: triggerSeasonMenu,
          }),
          Show({
            when: () => item().metaText.length > 0,
            children: (metaScope) =>
              Text(metaScope, {
                text: () => item().metaText,
                fontSize: fixed(12.5),
                color: () => color4f(props.palette().muted),
                maxLines: fixed(1),
                ellipsis: fixed(true),
              }),
          }),
        ),
        Show({
          when: hasWatchedProgress,
          fallback: (fbScope) =>
            Text(fbScope, {
              text: () => (item().progressText.length > 0 ? item().progressText : '尚未观看'),
              fontSize: fixed(12.48),
              color: () => color4f(props.palette().muted),
              maxLines: fixed(1),
              ellipsis: fixed(true),
            }),
          children: (progScope) =>
            Row(
              progScope,
              { width: '100%', align: 'center', gap: 5.6 },
              Icon(progScope, {
                name: fixed('history'),
                size: fixed(13),
                color: () => color4f(props.palette().muted),
              }),
              Text(progScope, {
                text: () => item().progressText,
                fontSize: fixed(12.48),
                color: () => color4f(props.palette().secondary),
                maxLines: fixed(1),
                ellipsis: fixed(true),
                style: fixed({
                  flexGrow: 1,
                  flexShrink: 1,
                  minSize: { width: t.Dimension.length(0) },
                }),
              }),
            ),
        }),
      ),
    );
  }

  function renderPgcHeader(headerScope: Scope): LimChild {
    const segControl = (segScope: Scope): LimChild =>
      SegmentedControl(segScope, {
        items: kindItems,
        activeId: activeKindId,
        onSelect: (id) => {
          const opt = findPgcOptionById(kindOptions(), id);
          if (opt !== undefined) props.store.selectPgcTarget(opt);
        },
        palette: props.palette,
        interactions: props.interactions,
        reduced: props.reduced,
        width: segWidth,
        height: initialSegHeight,
        pill: true,
      });

    const countNode = (): LimChild =>
      Show({
        when: () => {
          const text = pgcData()?.countText ?? '';
          return text.length > 0 ? text : null;
        },
        children: (textScope, countText) =>
          Text(textScope, {
            text: countText,
            fontSize: fixed(TYPOGRAPHY.micro),
            color: () => color4f(props.palette().muted),
            maxLines: fixed(1),
          }),
      });

    const statusTabsBar = (tabsScope: Scope): LimChild =>
      Tabs(tabsScope, {
        items: statusItems,
        activeId: activeStatusId,
        onSelect: (id) => {
          const opt = findPgcOptionById(statusOptions(), id);
          if (opt !== undefined) props.store.selectPgcTarget(opt);
        },
        variant: 'underline',
        layout: 'compact',
        fontSize: 13,
        height: 44,
        palette: props.palette,
        interactions: props.interactions,
        reduced: props.reduced,
      });

    return Column(
      headerScope,
      {
        width: props.contentWidth,
        shrink: 0,
        padding: { bottom: 16 },
      },
      props.topHeader !== undefined ? props.topHeader(headerScope) : null,
      Show({
        when: isCompact,
        fallback: (wideScope) =>
          Row(
            wideScope,
            { width: props.contentWidth, align: 'center', gap: 16, shrink: 0 },
            segControl(wideScope),
            Show({
              when: () => statusOptions().length > 0,
              children: (stScope) => statusTabsBar(stScope),
            }),
            Spacer({ grow: 1 }),
            countNode(),
          ),
        children: (compactScope) =>
          Column(
            compactScope,
            { width: props.contentWidth, gap: 7.2, shrink: 0 },
            Row(
              compactScope,
              { width: props.contentWidth, align: 'center', justify: 'between', gap: 12 },
              segControl(compactScope),
              countNode(),
            ),
            Show({
              when: () => statusOptions().length > 0,
              children: (stScope) =>
                Column(
                  stScope,
                  { width: props.contentWidth, shrink: 0 },
                  statusTabsBar(stScope),
                  Divider(stScope, { palette: props.palette }),
                ),
            }),
          ),
      }),
      Show({
        when: refreshFailure,
        children: (refreshScope) =>
          Column(
            refreshScope,
            { width: props.contentWidth, padding: { top: 12 }, shrink: 0 },
            RetryState(refreshScope, {
              failure: refreshFailure,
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
    );
  }

  function renderPgcFooter(footerScope: Scope): LimChild {
    return Column(
      footerScope,
      {
        width: props.contentWidth,
        align: 'center',
        shrink: 0,
      },
      Show({
        when: initialFailure,
        children: (retryScope) =>
          RetryState(retryScope, {
            failure: initialFailure,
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
        when: () => initialFailure() === null && showNotice(),
        children: (noticeScope) =>
          Card(
            noticeScope,
            {
              palette: props.palette,
              width: () => Math.min(props.contentWidth(), NOTICE_CARD_MAX_WIDTH),
              radius: fixed(16),
              background: () => props.palette().surface,
              style: fixed({
                margin: { top: t.LengthPercentageAuto.length(24) },
              }),
            },
            EmptyState(noticeScope, {
              icon: fixed('film'),
              title: () => pgcData()?.notice?.title ?? '',
              description: () => pgcData()?.notice?.hint ?? '',
              actionLabel: () => pgcData()?.notice?.buttonLabel ?? '',
              onAction: () => props.store.triggerPgcNoticeAction(),
              palette: props.palette,
              interactions: props.interactions,
              reduced: props.reduced,
            }),
          ),
      }),
      Show({
        when: appendFailure,
        children: (appendScope) =>
          Column(
            appendScope,
            { width: props.contentWidth, padding: { top: 16, bottom: 12 }, shrink: 0 },
            RetryState(appendScope, {
              failure: appendFailure,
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
      Show({
        when: () => {
          const p = pgcData();
          return (
            initialFailure() === null &&
            appendFailure() === null &&
            p !== null &&
            p.notice === null &&
            p.hasMore &&
            p.loading &&
            p.items.length > 0
          );
        },
        children: (moreScope) =>
          Column(
            moreScope,
            { width: '100%', align: 'center', padding: { top: 16, bottom: 12 } },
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
          const p = pgcData();
          return (
            initialFailure() === null &&
            appendFailure() === null &&
            p !== null &&
            p.notice === null &&
            !showSkeleton() &&
            !p.hasMore &&
            p.items.length > 0 &&
            p.footerText.length > 0
          );
        },
        children: (endScope) =>
          Column(
            endScope,
            { width: '100%', align: 'center', padding: { top: 18, bottom: 12 } },
            Text(endScope, {
              text: () => pgcData()?.footerText ?? '',
              fontSize: fixed(TYPOGRAPHY.micro),
              color: () => color4f(props.palette().muted),
              align: fixed('center'),
            }),
          ),
      }),
    );
  }

  return VirtualList(scope, {
    items: rowSlices,
    keyOf: (row) => row.key,
    fixedItemHeight: () => metrics().cardHeight,
    primary: true,
    viewportHeight: props.viewportHeight,
    width: props.width,
    gap: rowGap,
    overscan: 3,
    padding: props.pagePadding,
    initialOffset: untrack(() => props.store.initialScrollY()),
    onEndReached: () => props.store.loadMore(),
    onController: props.onListController,
    style: fixed({
      position: t.Position.Absolute,
      inset: {
        left: t.LengthPercentageAuto.length(0),
        top: t.LengthPercentageAuto.length(0),
      },
    }),
    header: renderPgcHeader,
    renderItem: (rowScope, row) =>
      Grid(
        rowScope,
        {
          columns,
          columnGap: 16,
          width: props.contentWidth,
          visual: () => ({
            hit: HitMode.PassThroughSelf,
            ...(contentFadeSlot.active() ? { layer: { opacity: contentFadeSlot.handle } } : {}),
          }),
        },
        Show({
          when: () => row().skeleton,
          fallback: () =>
            For({
              each: () => row().items,
              key: (item) => item.seasonId || item.index,
              children: (cardScope, item) => renderSeasonCard(cardScope, item),
            }),
          children: () =>
            For({
              each: () => row().skeletonSlots,
              key: (slot) => slot,
              children: (cardScope) => renderSeasonCardSkeleton(cardScope),
            }),
        }),
      ),
    footer: renderPgcFooter,
  });
}
