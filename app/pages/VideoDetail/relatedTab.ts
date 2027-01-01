/**
 * Related videos recommendation tab (`RelatedTab`).
 *
 * Reuses `VideoCard` + `feedMenu` context menu with loading skeletons,
 * `<RetryState>` failure recovery, and `<EmptyState>`.
 */

import { HitMode } from '@lim/ui-core';
import {
  Show,
  computed,
  fixed,
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import type { InteractionRegistry } from '@lim/signals-widgets';
import {
  Column,
  Divider,
  EmptyState,
  RetryState,
  Row,
  Skeleton,
  Switch,
  Text,
  VideoCard,
  VirtualList,
  computeVideoCardHeight,
} from '../../components';
import type { LoadFailure } from '../../contracts/loadFailure';
import type { WatchRelatedItem } from '../../contracts/watch';
import type { TsOverlayStore } from '../../stores/overlay';
import type { WatchStore } from '../../stores/watch';
import {
  HIT_TARGET_MIN,
  RADIUS,
  SPACING,
  TYPOGRAPHY,
  color4f,
  type ThemePalette,
} from '../../theme/tokens';

export interface RelatedTabProps {
  readonly store: WatchStore;
  readonly overlay: TsOverlayStore;
  readonly width: Accessor<number>;
  readonly height: Accessor<number>;
  readonly paddingX: Accessor<number>;
  readonly coarse: Accessor<boolean>;
  readonly primary: boolean;
  readonly palette: Accessor<ThemePalette>;
  readonly reduced: Accessor<boolean>;
  readonly interactions: InteractionRegistry;
  readonly onScrollOffsetChange?: ((offsetY: number) => void) | undefined;
}

const RELATED_HEADER_HEIGHT = HIT_TARGET_MIN + 8;
const SKELETON_ROWS = [0, 1, 2, 3] as const;

const RELATED_FAILURE: LoadFailure = Object.freeze({
  phase: 'initial',
  message: '相关推荐加载失败，请稍后重试',
  retryable: true,
});

function RelatedSkeletonList(scope: Scope, palette: Accessor<ThemePalette>): LimChild {
  return Column(
    scope,
    {
      width: '100%',
      gap: SPACING.md,
      padding: { top: SPACING.md, bottom: SPACING.md },
      visual: fixed({ hit: HitMode.IgnoreSubtree }),
    },
    ...SKELETON_ROWS.map(() =>
      Column(
        scope,
        { width: '100%', gap: SPACING.xs },
        Skeleton(scope, {
          width: fixed('100%'),
          height: fixed(168),
          radius: fixed(RADIUS.cover),
          color: () => color4f(palette().soft),
        }),
        Skeleton(scope, {
          width: fixed('100%'),
          height: fixed(14),
          radius: fixed(6),
          color: () => color4f(palette().soft),
        }),
        Skeleton(scope, {
          width: fixed(160),
          height: fixed(12),
          radius: fixed(6),
          color: () => color4f(palette().soft),
        }),
      ),
    ),
  );
}

export function RelatedTab(scope: Scope, props: RelatedTabProps): LimChild {
  const proj = props.store.projection;
  const related = computed(() => proj()?.related ?? null);
  const items = computed<readonly WatchRelatedItem[]>(() => related()?.items ?? []);
  const isLoading = computed(() => related()?.loading === true && items().length === 0);
  const isFailed = computed(() => related()?.failed === true && items().length === 0);
  const failure = computed<LoadFailure | null>(() => (isFailed() ? RELATED_FAILURE : null));

  const cardWidth = computed(() => Math.max(160, props.width() - props.paddingX() * 2));
  const cardHeight = computed(() => Math.ceil(computeVideoCardHeight(cardWidth())));
  const listHeight = computed(() => Math.max(120, props.height() - RELATED_HEADER_HEIGHT - 1));

  return Column(
    scope,
    {
      width: '100%',
      height: props.height,
      visual: fixed({ hit: HitMode.PassThroughSelf }),
    },
    // Top bar with auto-next switch
    Row(
      scope,
      {
        width: '100%',
        height: RELATED_HEADER_HEIGHT,
        align: 'center',
        justify: 'between',
        padding: () => ({ left: props.paddingX(), right: props.paddingX() }),
        shrink: 0,
      },
      Text(scope, {
        text: fixed('相关推荐'),
        fontSize: fixed(TYPOGRAPHY.label),
        fontWeight: fixed(600),
        color: () => color4f(props.palette().ink),
      }),
      Row(
        scope,
        { align: 'center', gap: SPACING.xs },
        Text(scope, {
          text: fixed('自动连播'),
          fontSize: fixed(TYPOGRAPHY.micro),
          color: () => color4f(props.palette().muted),
        }),
        Switch(scope, {
          checked: () => proj()?.episodes.autoNext === true,
          palette: props.palette,
          interactions: props.interactions,
          reduced: props.reduced,
          a11yLabel: fixed('自动连播'),
          onChange: (next) => props.store.toggleAutoNext(next),
        }),
      ),
    ),
    Divider(scope, { palette: props.palette }),
    Show({
      when: isLoading,
      fallback: () =>
        Show({
          when: isFailed,
          fallback: () =>
            Show({
              when: () => items().length > 0,
              fallback: (emptyScope) =>
                EmptyState(emptyScope, {
                  icon: fixed('film'),
                  title: fixed('暂无相关推荐'),
                  palette: props.palette,
                  interactions: props.interactions,
                  reduced: props.reduced,
                }),
              children: (listScope) =>
                VirtualList<WatchRelatedItem>(listScope, {
                  primary: props.primary,
                  items,
                  keyOf: (item) => `rel:${item.index}:${item.videoId}`,
                  fixedItemHeight: cardHeight,
                  gap: SPACING.md,
                  overscan: 3,
                  viewportHeight: listHeight,
                  initialOffset: props.store.getTabScrollOffset('related'),
                  onScrollOffsetChange: (y) => {
                    props.store.setTabScrollOffset('related', y);
                    props.onScrollOffsetChange?.(y);
                  },
                  padding: () => ({
                    left: props.paddingX(),
                    right: props.paddingX(),
                    top: SPACING.md,
                    bottom: SPACING.xxl,
                  }),
                  renderItem: (rowScope, itemAcc) =>
                    VideoCard(rowScope, {
                      width: cardWidth,
                      coverAsset: () => itemAcc().coverAsset,
                      title: () => itemAcc().title,
                      author: () => itemAcc().authorName,
                      mediaKey: () => itemAcc().videoId,
                      playCount: () => itemAcc().viewCount,
                      duration: () => Math.floor(itemAcc().durationMs / 1000),
                      publishDate: () =>
                        itemAcc().pubdateMs > 0 ? Math.floor(itemAcc().pubdateMs / 1000) : null,
                      coarse: props.coarse,
                      palette: props.palette,
                      interactions: props.interactions,
                      reduced: props.reduced,
                      onClick: () => props.store.openRelated(itemAcc().index),
                      onAuthorClick: () => {
                        const mid = itemAcc().authorMid;
                        if (mid.length > 0) props.store.openRelatedAuthor(mid);
                      },
                      onContextMenu: (anchor) => {
                        props.store.openRelatedCardMenu(
                          itemAcc(),
                          [anchor.x, anchor.y, anchor.width, anchor.height],
                          props.overlay,
                        );
                      },
                    }),
                }),
            }),
          children: (failScope) =>
            Column(
              failScope,
              {
                width: '100%',
                padding: () => ({
                  left: props.paddingX(),
                  right: props.paddingX(),
                  top: SPACING.lg,
                }),
              },
              RetryState(failScope, {
                failure,
                onRetry: () => props.store.retryRelated(),
                palette: props.palette,
                interactions: props.interactions,
                reduced: props.reduced,
              }),
            ),
        }),
      children: (skScope) =>
        Column(
          skScope,
          { width: '100%', padding: () => ({ left: props.paddingX(), right: props.paddingX() }) },
          RelatedSkeletonList(skScope, props.palette),
        ),
    }),
  );
}
