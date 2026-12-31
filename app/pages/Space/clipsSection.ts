/**
 * Video clips sub-section for `Space` (`videos`, `coins`, `likes` tabs):
 * sort capsules, keyword filter input, responsive video grid metrics,
 * video card adapter, and loading skeleton placeholders.
 */

import {
  For,
  LimNode,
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
  Column,
  Grid,
  PillButton,
  Row,
  Skeleton,
  TextInput,
  VideoCard,
  computeVideoCardHeight,
  type VideoCardAnchorRect,
} from '../../components';
import type { FeedCardProjection } from '../../contracts/feed';
import type { SpaceOrder, SpaceTab } from '../../contracts/space';
import type { AnchorBoxTuple } from '../../native/uiIntents';
import {
  HIT_TARGET_MIN,
  NARROW_BREAKPOINT,
  RADIUS,
  SPACING,
  WIDE_BREAKPOINT,
  color4f,
  type ThemePalette,
} from '../../theme/tokens';
import { clamp } from '../../utils/collections';
import { formatDurationSeconds } from '../../utils/format';

export const SPACE_ORDER_OPTIONS: readonly { readonly id: SpaceOrder; readonly label: string }[] =
  Object.freeze([
    { id: 'pubdate', label: '最新发布' },
    { id: 'click', label: '最多播放' },
    { id: 'stow', label: '最多收藏' },
  ]);

const MIN_CARD_WIDTH = 196;
const MOBILE_TWO_COL_MIN_WIDTH = 268;

export interface SpaceClipMetrics {
  readonly mobile: boolean;
  readonly columns: number;
  readonly columnGap: number;
  readonly rowGap: number;
  readonly cardWidth: number;
  readonly coverHeight: number;
  readonly rowHeight: number;
}

export function computeSpaceClipMetrics(
  viewportWidth: number,
  contentWidth: number,
): SpaceClipMetrics {
  const safeVp = Number.isFinite(viewportWidth) ? Math.max(1, viewportWidth) : 1;
  const safeContent = Number.isFinite(contentWidth) ? Math.max(1, contentWidth) : 1;
  const mobile = safeVp <= NARROW_BREAKPOINT;
  const columnGap = mobile ? 12 : 16;
  const rowGap = mobile ? 20 : 24;
  const maxCols = mobile ? 2 : safeVp < WIDE_BREAKPOINT ? 4 : 5;
  const rawCols = Math.floor((safeContent + columnGap) / (MIN_CARD_WIDTH + columnGap));
  const columns =
    mobile && safeContent >= MOBILE_TWO_COL_MIN_WIDTH ? 2 : clamp(rawCols, 1, maxCols);
  const cardWidth = Math.max(1, (safeContent - columnGap * (columns - 1)) / columns);
  const coverHeight = (cardWidth * 9) / 16;
  const rowHeight = computeVideoCardHeight(cardWidth, { mobile });
  return {
    mobile,
    columns,
    columnGap,
    rowGap,
    cardWidth,
    coverHeight,
    rowHeight,
  };
}

export function formatClipDuration(durationMs: number): string {
  if (!Number.isFinite(durationMs) || durationMs <= 0) return '';
  return formatDurationSeconds(Math.floor(durationMs / 1000));
}

export function spaceClipEmptyText(tab: SpaceTab, isSelf: boolean, keyword: string): string {
  if (tab === 'coins') {
    return isSelf ? '你近期还没有投币记录' : '暂无公开的最近投币视频';
  }
  if (tab === 'likes') {
    return isSelf ? '你近期还没有点赞记录' : '暂无公开的最近点赞视频';
  }
  if (keyword.trim().length > 0) {
    return '没有找到匹配的投稿';
  }
  return isSelf ? '暂无公开投稿' : '该 UP 主暂无公开投稿';
}

export function spaceClipFooterText(
  tab: SpaceTab,
  total: number,
  loadedCount: number,
  hasMore: boolean,
  appending: boolean,
): string {
  if (loadedCount === 0) return '';
  if (appending) return '正在加载…';
  if (hasMore) return '';
  const count = Math.max(total, loadedCount);
  if (tab === 'coins') return `共 ${count} 个最近投币视频`;
  if (tab === 'likes') return `共 ${count} 个最近点赞视频`;
  return `共 ${count} 条投稿`;
}

export interface SpaceVideosFilterBarProps {
  readonly order: Accessor<SpaceOrder>;
  readonly keyword: Accessor<string>;
  readonly isSelf: Accessor<boolean>;
  readonly mobile: Accessor<boolean>;
  readonly coarse: Accessor<boolean>;
  readonly palette: Accessor<ThemePalette>;
  readonly reduced: Accessor<boolean>;
  readonly interactions: InteractionRegistry;
  readonly onSelectOrder: (order: SpaceOrder) => void;
  readonly onSubmitKeyword: (keyword: string) => void;
}

export function SpaceVideosFilterBar(scope: Scope, props: SpaceVideosFilterBarProps): LimChild {
  const t = taffy();
  const draft = signal(untrack(props.keyword));

  watch(scope, props.keyword, (nextKw) => {
    if (untrack(draft) !== nextKw) {
      draft(nextKw);
    }
  });

  const orderPills = Row(
    scope,
    {
      align: 'center',
      gap: SPACING.sm,
      wrap: true,
      visual: fixed({ hit: HitMode.PassThroughSelf }),
    },
    ...SPACE_ORDER_OPTIONS.map((opt) =>
      PillButton(scope, {
        label: fixed(opt.label),
        variant: fixed('soft'),
        active: () => props.order() === opt.id,
        height: () => (props.coarse() || props.mobile() ? 38 : 34),
        hitHeight: fixed(HIT_TARGET_MIN),
        palette: props.palette,
        reduced: props.reduced,
        interactions: props.interactions,
        onClick: () => props.onSelectOrder(opt.id),
      }),
    ),
  );

  const searchInput = TextInput(scope, {
    value: draft,
    onChange: (val) => draft(val),
    onSubmit: (val) => props.onSubmitKeyword(val),
    onClear: () => {
      draft('');
      props.onSubmitKeyword('');
    },
    placeholder: () => (props.isSelf() ? '搜索我的投稿' : '搜索 TA 的投稿'),
    leadingIcon: fixed('search'),
    clearable: fixed(true),
    imeAction: 'search',
    height: fixed(HIT_TARGET_MIN),
    width: () => (props.mobile() ? '100%' : 280),
    a11yLabel: fixed('搜索投稿'),
    palette: props.palette,
    interactions: props.interactions,
    reduced: props.reduced,
  });

  return LimNode(
    {
      style: computed<TaffyStyle>(() => ({
        display: t.Display.Flex,
        flexDirection: props.mobile() ? t.FlexDirection.Column : t.FlexDirection.Row,
        alignItems: props.mobile() ? t.AlignItems.Stretch : t.AlignItems.Center,
        justifyContent: t.JustifyContent.SpaceBetween,
        flexShrink: 0,
        gap: {
          width: t.LengthPercentage.length(SPACING.md),
          height: t.LengthPercentage.length(SPACING.sm),
        },
        size: { width: t.Dimension.percent(1) },
      })),
      visual: fixed({ hit: HitMode.PassThroughSelf }),
    },
    orderPills,
    searchInput,
  );
}

export interface SpaceClipCardItemProps {
  readonly card: Accessor<FeedCardProjection>;
  readonly tab: Accessor<SpaceTab>;
  readonly metrics: Accessor<SpaceClipMetrics>;
  readonly coarse: Accessor<boolean>;
  readonly palette: Accessor<ThemePalette>;
  readonly reduced: Accessor<boolean>;
  readonly interactions: InteractionRegistry;
  readonly onOpenVideo: (index: number) => void;
  readonly onOpenAuthor: (mid: string) => void;
  readonly onOpenCardMenu: (card: FeedCardProjection, anchor: AnchorBoxTuple) => void;
}

export function SpaceClipCardItem(scope: Scope, props: SpaceClipCardItemProps): LimChild {
  const curCard = untrack(props.card);
  const showAuthor = () => props.tab() !== 'videos';
  const hasAuthorLink =
    untrack(showAuthor) && curCard.authorId.trim().length > 0 && curCard.authorId.trim() !== '0';

  return VideoCard(scope, {
    width: () => props.metrics().cardWidth,
    coverAsset: () => props.card().coverAsset,
    title: () => props.card().title,
    author: () => (showAuthor() ? props.card().author : ''),
    mediaKey: () => props.card().mediaKey,
    playCount: () => props.card().playCount,
    duration: () => formatClipDuration(props.card().durationMs),
    publishDate: () => props.card().publishTs,
    progress: () => props.card().progress,
    coarse: props.coarse,
    palette: props.palette,
    interactions: props.interactions,
    reduced: props.reduced,
    onClick: () => props.onOpenVideo(untrack(props.card).index),
    ...(hasAuthorLink
      ? {
          onAuthorClick: () => {
            const mid = untrack(props.card).authorId.trim();
            if (mid.length > 0 && mid !== '0') {
              props.onOpenAuthor(mid);
            }
          },
        }
      : {}),
    ...(curCard.canOpenMenu
      ? {
          onContextMenu: (anchor: VideoCardAnchorRect) => {
            const latest = untrack(props.card);
            if (!latest.canOpenMenu) return;
            props.onOpenCardMenu(latest, [anchor.x, anchor.y, anchor.width, anchor.height]);
          },
        }
      : {}),
  });
}

export function SpaceClipSkeletonGrid(
  scope: Scope,
  props: {
    readonly metrics: Accessor<SpaceClipMetrics>;
    readonly contentWidth: Accessor<number>;
    readonly palette: Accessor<ThemePalette>;
    readonly count?: number | undefined;
  },
): LimChild {
  const softColor = computed(() => color4f(props.palette().soft));
  const placeholderKeys = computed<readonly number[]>(() => {
    const cols = Math.max(1, props.metrics().columns);
    const minCount = props.count ?? 8;
    const total = Math.ceil(Math.max(cols, minCount) / cols) * cols;
    return Array.from({ length: total }, (_, i) => i);
  });

  return Grid(
    scope,
    {
      columns: () => props.metrics().columns,
      columnGap: () => props.metrics().columnGap,
      rowGap: () => props.metrics().rowGap,
      width: props.contentWidth,
      style: fixed({ flexShrink: 0 }),
    },
    For({
      each: placeholderKeys,
      key: (idx) => idx,
      children: (cardScope) => {
        const cardW = computed(() => props.metrics().cardWidth);
        const coverH = computed(() => props.metrics().coverHeight);
        return Column(
          cardScope,
          { width: cardW, shrink: 0, visual: fixed({ hit: HitMode.IgnoreSubtree }) },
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
