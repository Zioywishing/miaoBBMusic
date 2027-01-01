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
import { HitMode, taffy, type DrawOp, type TaffyStyle, type VisualSpec } from '@lim/ui-core';
import { A11yRole, useInteractive, type InteractionRegistry } from '@lim/signals-widgets';
import {
  Card,
  Column,
  Divider,
  Grid,
  Icon,
  RetryState,
  Row,
  ScrollView,
  SegmentedControl,
  Skeleton,
  Spacer,
  Tabs,
  Text,
  VirtualList,
  createTabContentFade,
} from '../../components';
import type { LoadFailure } from '../../contracts/loadFailure';
import type { FavoritesTimelineEpisodeItem } from '../../contracts/favorites';
import { createTactileScale } from '../../native/motion';
import type { FavoritesPgcTabOption } from '../../stores/favorites';
import { SCALE } from '../../theme/motion';
import { RADIUS, TYPOGRAPHY, color4f, type ThemePalette } from '../../theme/tokens';
import { chunkIntoRows, quantizeDp } from '../../utils/collections';
import { PGC_COMPACT_BREAKPOINT, PGC_SMALL_BREAKPOINT, type PgcCardMetrics } from './pgcFollowView';
import {
  PosterFrame,
  activePgcOptionId,
  findPgcOptionById,
  pgcOptionId,
  pgcOptionsToTabItems,
  type PgcViewProps,
} from './shared';

export const PGC_TIMELINE_DAY_SKELETON_COUNT = 7;
export const PGC_TIMELINE_EPISODE_SKELETON_COUNT = 4;

const POSTER_ASPECT_RATIO = 4 / 3;
const NOTICE_CARD_MAX_WIDTH = 448;
const TIMELINE_EMPTY_CARD_HEIGHT = 136;
const TIMELINE_DAY_STRIP_HEIGHT = 50;
const DAY_SKELETON_INDICES = [0, 1, 2, 3, 4, 5, 6] as const;

export function computePgcTimelineColumns(viewportWidth: number): number {
  return viewportWidth <= PGC_COMPACT_BREAKPOINT ? 1 : 2;
}

export function computePgcTimelineCardMetrics(viewportWidth: number): PgcCardMetrics {
  const small = viewportWidth <= PGC_SMALL_BREAKPOINT;
  const pad = quantizeDp(small ? 12.2 : 13.8);
  const gap = quantizeDp(small ? 10.4 : 13.6);
  const posterWidth = small ? 64 : 72;
  const posterHeight = quantizeDp(posterWidth * POSTER_ASPECT_RATIO);
  return {
    pad,
    gap,
    posterWidth,
    posterHeight,
    cardHeight: Math.ceil(Math.max(posterHeight, 88) + pad * 2),
  };
}

interface DayPillProps {
  readonly option: Accessor<FavoritesPgcTabOption>;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly reduced: Accessor<boolean>;
  readonly onSelect: () => void;
}

function DayPillButton(scope: Scope, props: DayPillProps): LimChild {
  const t = taffy();
  const isActive = computed(() => props.option().active);
  const isToday = computed(() => props.option().label.startsWith('今天'));

  const interactive = useInteractive(scope, props.interactions, {
    onClick: () => props.onSelect(),
    trackPress: true,
    trackHover: true,
    pressInScroll: true,
    a11y: () => ({
      role: A11yRole.Tab,
      label: props.option().label,
      selected: isActive(),
    }),
  });

  const style = fixed<TaffyStyle>({
    display: t.Display.Flex,
    flexDirection: t.FlexDirection.Row,
    alignItems: t.AlignItems.Center,
    justifyContent: t.JustifyContent.Center,
    flexShrink: 0,
    gap: { width: t.LengthPercentage.length(5) },
    minSize: { width: t.Dimension.length(84) },
    size: { height: t.Dimension.length(TIMELINE_DAY_STRIP_HEIGHT) },
    padding: {
      left: t.LengthPercentage.length(16),
      right: t.LengthPercentage.length(16),
    },
  });

  const visual = (): VisualSpec => {
    const p = props.palette();
    const active = isActive();
    const today = isToday();
    const hovered = !props.reduced() && interactive.hovered();
    const pressed = interactive.pressed();
    const bgHex = active ? p.cta : hovered ? p.hover : p.surface;
    const underlay: DrawOp[] = [{ op: 'shape', paint: { color: color4f(bgHex), antiAlias: true } }];
    if (!active) {
      underlay.push({
        op: 'shape',
        geometry: { kind: 'SelfRRect', radius: RADIUS.pill, inset: 0.5 },
        paint: {
          style: 'Stroke',
          strokeWidth: 1,
          color: color4f(today ? p.strong : p.line),
          antiAlias: true,
        },
      });
    }
    const spec: VisualSpec = {
      shape: { kind: 'SelfRRect', radius: RADIUS.pill },
      hit: HitMode.Auto,
      underlay,
    };
    if (pressed) {
      spec.layer = { opacity: 0.82 };
    }
    return spec;
  };

  return LimNode(
    {
      style,
      visual,
      attach: interactive.attach,
    },
    Show({
      when: () => isToday() && !isActive(),
      children: () =>
        LimNode({
          style: fixed({
            flexShrink: 0,
            size: { width: t.Dimension.length(6), height: t.Dimension.length(6) },
          }),
          visual: () => ({
            shape: { kind: 'RRect', rect: { x: 0, y: 0, width: 6, height: 6 }, radius: 3 },
            hit: HitMode.IgnoreSubtree,
            content: [
              { op: 'shape', paint: { color: color4f(props.palette().accent), antiAlias: true } },
            ],
          }),
        }),
    }),
    Text(scope, {
      text: () => props.option().label,
      fontSize: fixed(13),
      fontWeight: () => (isActive() || isToday() ? 600 : 500),
      color: () => color4f(isActive() ? props.palette().onCta : props.palette().ink),
      maxLines: fixed(1),
    }),
  );
}

interface TimelineRowSlice {
  readonly key: string;
  readonly skeleton: boolean;
  readonly items: readonly FavoritesTimelineEpisodeItem[];
  readonly skeletonSlots: readonly number[];
}

export function PgcTimelineView(scope: Scope, props: PgcViewProps): LimChild {
  const t = taffy();

  const timelineData = computed(() => props.store.timeline());
  const isCompact = computed(() => props.width() <= PGC_COMPACT_BREAKPOINT);
  const isSmall = computed(() => props.width() <= PGC_SMALL_BREAKPOINT);

  const columns = computed(() => computePgcTimelineColumns(props.width()));
  const metrics = computed(() => computePgcTimelineCardMetrics(props.width()));
  const rowGap = computed(() => (isCompact() ? 11.2 : 13.6));

  const kindOptions = computed<readonly FavoritesPgcTabOption[]>(
    () => timelineData()?.kindTabs ?? [],
  );
  const typeOptions = computed<readonly FavoritesPgcTabOption[]>(
    () => timelineData()?.typeTabs ?? [],
  );
  const dayOptions = computed<readonly FavoritesPgcTabOption[]>(
    () => timelineData()?.dayTabs ?? [],
  );

  const kindItems = computed(() => pgcOptionsToTabItems(kindOptions()));
  const typeItems = computed(() => pgcOptionsToTabItems(typeOptions()));
  const activeKindId = computed(() => activePgcOptionId(kindOptions()));
  const activeTypeId = computed(() => activePgcOptionId(typeOptions()));
  const activeDayId = computed(() => activePgcOptionId(dayOptions()));

  const segWidth = computed(() => Math.min(isCompact() ? 216 : 228, props.contentWidth()));
  const initialSegHeight = untrack(() => (props.width() <= PGC_COMPACT_BREAKPOINT ? 40 : 36));

  const fadeKey = computed(() => `${activeTypeId()}|${activeDayId()}`);
  const contentFadeSlot = createTabContentFade(scope, fadeKey, props.reduced);

  const showSkeleton = computed(() => {
    const tl = timelineData();
    return tl !== null && tl.loading && tl.items.length === 0;
  });

  const showEmpty = computed(() => {
    const tl = timelineData();
    return tl !== null && !tl.loading && tl.items.length === 0;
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

  const rowSlices = computed<readonly TimelineRowSlice[]>(() => {
    const tl = timelineData();
    if (tl === null || initialFailure() !== null) return [];
    const cols = columns();
    if (tl.loading && tl.items.length === 0) {
      const rows: TimelineRowSlice[] = [];
      for (let i = 0; i < PGC_TIMELINE_EPISODE_SKELETON_COUNT; i += cols) {
        const count = Math.min(cols, PGC_TIMELINE_EPISODE_SKELETON_COUNT - i);
        rows.push({
          key: `tl-skel-row-${i}-${cols}`,
          skeleton: true,
          items: [],
          skeletonSlots: Array.from({ length: count }, (_, offset) => i + offset),
        });
      }
      return rows;
    }
    if (tl.items.length === 0) return [];
    return chunkIntoRows(tl.items, cols).map((slice) => ({
      key: `tl-row-${slice.map((item) => item.mediaKey || item.index).join(',')}`,
      skeleton: false,
      items: slice,
      skeletonSlots: [],
    }));
  });

  function renderEpisodeSkeleton(cardScope: Scope): LimChild {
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
        { width: '100%', height: ph, gap, align: 'center' },
        Skeleton(cardScope, {
          width: pw,
          height: ph,
          radius: fixed(8),
          color: () => color4f(props.palette().soft),
        }),
        Column(
          cardScope,
          { grow: 1, shrink: 1, minWidth: 0, height: ph, justify: 'between' },
          Column(
            cardScope,
            { width: '100%', gap: 7 },
            Skeleton(cardScope, {
              width: fixed(108),
              height: fixed(12.8),
              radius: fixed(6),
              color: () => color4f(props.palette().soft),
            }),
            Skeleton(cardScope, {
              width: fixed('100%'),
              height: fixed(13),
              radius: fixed(6),
              color: () => color4f(props.palette().soft),
            }),
            Skeleton(cardScope, {
              width: fixed(130),
              height: fixed(13),
              radius: fixed(6),
              color: () => color4f(props.palette().soft),
            }),
          ),
          Skeleton(cardScope, {
            width: fixed(86),
            height: fixed(12),
            radius: fixed(6),
            color: () => color4f(props.palette().soft),
          }),
        ),
      ),
    );
  }

  function renderEpisodeCard(
    cardScope: Scope,
    item: Accessor<FavoritesTimelineEpisodeItem>,
  ): LimChild {
    const pad = computed(() => metrics().pad);
    const gap = computed(() => metrics().gap);
    const pw = computed(() => metrics().posterWidth);
    const ph = computed(() => metrics().posterHeight);
    const cardH = computed(() => metrics().cardHeight);
    const cardW = computed(() => {
      const cols = columns();
      return Math.max(1, (props.contentWidth() - 13.6 * (cols - 1)) / cols);
    });

    const interactive = useInteractive(cardScope, props.interactions, {
      onClick: () => props.store.openEpisode(item().index),
      trackPress: true,
      trackHover: true,
      pressInScroll: true,
      a11y: () => ({
        role: A11yRole.Button,
        label: item().title || '未命名番剧',
        description: `${item().pubTime || '--:--'} · ${item().stateText}`,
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
        alignItems: t.AlignItems.Center,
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

    return LimNode(
      {
        style: cardStyle,
        visual: cardVisual,
        attach: interactive.attach,
      },
      PosterFrame(cardScope, {
        assetKey: () => item().coverAsset,
        mediaKey: () => item().mediaKey,
        mediaTitle: () => item().title || '未命名番剧',
        width: pw,
        height: ph,
        radius: 8,
        palette: props.palette,
      }),
      Column(
        cardScope,
        { grow: 1, shrink: 1, minWidth: 0, justify: 'center', gap: 4.8 },
        Row(
          cardScope,
          { width: '100%', align: 'center', gap: 4.8 },
          Text(cardScope, {
            text: () => (item().pubTime.length > 0 ? item().pubTime : '--:--'),
            fontSize: fixed(12.5),
            fontWeight: fixed(600),
            color: () => color4f(item().published ? props.palette().ink : props.palette().muted),
            maxLines: fixed(1),
          }),
          Text(cardScope, {
            text: fixed('·'),
            fontSize: fixed(12.5),
            color: () => color4f(props.palette().muted),
            maxLines: fixed(1),
          }),
          Text(cardScope, {
            text: () => item().stateText,
            fontSize: fixed(12.5),
            color: () =>
              color4f(item().published ? props.palette().secondary : props.palette().muted),
            maxLines: fixed(1),
            ellipsis: fixed(true),
            style: fixed({
              flexGrow: 1,
              flexShrink: 1,
              minSize: { width: t.Dimension.length(0) },
            }),
          }),
        ),
        Text(cardScope, {
          text: () => (item().title.length > 0 ? item().title : '未命名番剧'),
          fontSize: () => (isSmall() ? 14 : 14.72),
          fontWeight: fixed(600),
          lineHeight: () => (isSmall() ? 14 : 14.72) * 1.4,
          color: () => color4f(props.palette().ink),
          maxLines: fixed(2),
          ellipsis: fixed(true),
        }),
        Show({
          when: () => item().followsText.length > 0,
          children: (followScope) =>
            Text(followScope, {
              text: () => item().followsText,
              fontSize: fixed(TYPOGRAPHY.micro),
              color: () => color4f(props.palette().muted),
              maxLines: fixed(1),
              ellipsis: fixed(true),
            }),
        }),
      ),
    );
  }

  function renderTimelineHeader(headerScope: Scope): LimChild {
    return Column(
      headerScope,
      {
        width: props.contentWidth,
        shrink: 0,
        padding: { bottom: 17.6 },
      },
      props.topHeader !== undefined ? props.topHeader(headerScope) : null,
      Row(
        headerScope,
        {
          width: props.contentWidth,
          align: 'center',
          padding: { bottom: 16 },
          shrink: 0,
        },
        SegmentedControl(headerScope, {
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
        }),
      ),
      Row(
        headerScope,
        {
          width: props.contentWidth,
          align: 'center',
          justify: 'between',
          gap: 12,
          shrink: 0,
        },
        Tabs(headerScope, {
          items: typeItems,
          activeId: activeTypeId,
          onSelect: (id) => {
            const opt = findPgcOptionById(typeOptions(), id);
            if (opt !== undefined) props.store.selectPgcTarget(opt);
          },
          variant: 'underline',
          height: 44,
          itemWidth: () => 72,
          palette: props.palette,
          interactions: props.interactions,
          reduced: props.reduced,
        }),
        Show({
          when: () => {
            const count = timelineData()?.countText ?? '';
            return count.length > 0 ? count : null;
          },
          children: (cntScope, countText) =>
            Text(cntScope, {
              text: countText,
              fontSize: fixed(12.48),
              color: () => color4f(props.palette().muted),
              maxLines: fixed(1),
            }),
        }),
      ),
      Divider(headerScope, { palette: props.palette }),
      Spacer({ height: 14.4 }),
      Show({
        when: () => dayOptions().length > 0 || timelineData()?.loading === true,
        children: (daysScope) =>
          ScrollView(
            daysScope,
            {
              axes: 'horizontal',
              width: props.contentWidth,
              height: fixed(TIMELINE_DAY_STRIP_HEIGHT),
            },
            Show({
              when: () => dayOptions().length > 0,
              fallback: (skelRowScope) =>
                Row(
                  skelRowScope,
                  { gap: 6, align: 'center', height: TIMELINE_DAY_STRIP_HEIGHT, shrink: 0 },
                  For({
                    each: () => DAY_SKELETON_INDICES,
                    key: (idx) => idx,
                    children: (skelScope) =>
                      Skeleton(skelScope, {
                        width: fixed(84),
                        height: fixed(TIMELINE_DAY_STRIP_HEIGHT),
                        radius: fixed(TIMELINE_DAY_STRIP_HEIGHT * 0.5),
                        color: () => color4f(props.palette().soft),
                      }),
                  }),
                ),
              children: (daysRowScope) =>
                Row(
                  daysRowScope,
                  { gap: 6, align: 'center', height: TIMELINE_DAY_STRIP_HEIGHT, shrink: 0 },
                  For({
                    each: dayOptions,
                    key: (opt) => pgcOptionId(opt),
                    children: (dayScope, dayOpt) =>
                      DayPillButton(dayScope, {
                        option: dayOpt,
                        palette: props.palette,
                        interactions: props.interactions,
                        reduced: props.reduced,
                        onSelect: () => props.store.selectPgcTarget(dayOpt()),
                      }),
                  }),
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

  function renderTimelineFooter(footerScope: Scope): LimChild {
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
        when: () => initialFailure() === null && !showSkeleton() && showEmpty(),
        children: (emptyScope) =>
          Column(
            emptyScope,
            { width: props.contentWidth, align: 'center', padding: { top: 24, bottom: 16 } },
            Card(
              emptyScope,
              {
                palette: props.palette,
                width: () => Math.min(props.contentWidth(), NOTICE_CARD_MAX_WIDTH),
                height: fixed(TIMELINE_EMPTY_CARD_HEIGHT),
                radius: fixed(16),
                background: () => props.palette().surface,
                style: fixed({
                  alignItems: t.AlignItems.Center,
                  justifyContent: t.JustifyContent.Center,
                }),
              },
              Column(
                emptyScope,
                { align: 'center', justify: 'center', gap: 12 },
                Icon(emptyScope, {
                  name: fixed('calendar'),
                  size: fixed(30),
                  color: () => color4f(props.palette().muted),
                }),
                Text(emptyScope, {
                  text: () => timelineData()?.emptyText || '当天暂无排期更新',
                  fontSize: fixed(TYPOGRAPHY.caption),
                  color: () => color4f(props.palette().muted),
                  align: fixed('center'),
                }),
              ),
            ),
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
    onController: props.onListController,
    style: fixed({
      position: t.Position.Absolute,
      inset: {
        left: t.LengthPercentageAuto.length(0),
        top: t.LengthPercentageAuto.length(0),
      },
    }),
    header: renderTimelineHeader,
    renderItem: (rowScope, row) =>
      Grid(
        rowScope,
        {
          columns,
          columnGap: 13.6,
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
              key: (item) => item.mediaKey || item.index,
              children: (cardScope, item) => renderEpisodeCard(cardScope, item),
            }),
          children: () =>
            For({
              each: () => row().skeletonSlots,
              key: (slot) => slot,
              children: (cardScope) => renderEpisodeSkeleton(cardScope),
            }),
        }),
      ),
    footer: renderTimelineFooter,
  });
}
