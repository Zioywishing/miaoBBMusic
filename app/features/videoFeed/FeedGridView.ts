/**
 * Shared pure TS Signals video feed view (`FeedGridView`) powering M3 `Home` and `Ranking`.
 *
 * Aligns 1:1 with `docs/ui-guidelines.md`, `docs/motion-guidelines.md`, `src/tiles.rs`,
 * `src/tabs.rs`, `src/app/input.rs`, and `src/scene.rs`:
 * - `VirtualGrid` (Taffy `Display.Grid`) + `<VideoCard mediaKey={...}>` for shared cover
 *   transition anchors (`cover-in` / `cover-out`).
 * - Delegates category/ranking header chrome to `FeedHeaderControls.ts` and zero-reflow
 *   pull-to-refresh feedback to `PullRefreshIndicator.ts` (reusing `Spinner`).
 * - Repeat Home tap scroll-to-top via `scrollResetToken` without refreshing when already at top.
 */

import {
  For,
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
import { HitMode, taffy, type TaffyStyle } from '@lim/ui-core';
import type { InteractionRegistry } from '@lim/signals-widgets';
import {
  Column,
  EmptyState,
  Grid,
  RetryState,
  Row,
  Skeleton,
  Text,
  VideoCard,
  VirtualGrid,
  createTabContentFade,
  type VideoCardAnchorRect,
  type VirtualGridController,
} from '../../components';
import type { LoadFailure, LoadFailurePhase } from '../../contracts/loadFailure';
import type { PageFrame } from '../../contracts/page';
import type { PageInput } from '../../contracts/sections';
import {
  computeFeedGridMetrics,
  computeFeedPlaceholderCount,
  createPullToRefresh,
  formatFeedCardDuration,
  type FeedCardProjection,
  type FeedGridMetrics,
  type FeedStore,
  type PullToRefreshController,
} from '../../stores/feed';
import {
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
import {
  HOME_STRIP_DESKTOP_HEIGHT,
  HOME_STRIP_TOUCH_HEIGHT,
  HomeFeedHeader,
  IssueBannerRow,
  RANKING_BAR_DESKTOP_HEIGHT,
  RANKING_BAR_TOUCH_HEIGHT,
  RANKING_STACK_BREAKPOINT,
  RankingFeedHeader,
  WEEKLY_PICKER_HEIGHT,
} from './FeedHeaderControls';
import { PullRefreshIndicator } from './PullRefreshIndicator';

export {
  HOME_STRIP_DESKTOP_HEIGHT,
  HOME_STRIP_TOUCH_HEIGHT,
  RANKING_BAR_DESKTOP_HEIGHT,
  RANKING_BAR_TOUCH_HEIGHT,
  RANKING_STACK_BREAKPOINT,
  WEEKLY_PICKER_HEIGHT,
};

export type FeedPageAddress = PageInput & {
  readonly viewportHeight: number;
  readonly failed: boolean;
  readonly generation: string;
};

export interface FeedPageContext {
  readonly address: Accessor<FeedPageAddress>;
  readonly dark: Accessor<boolean>;
  readonly reduced: Accessor<boolean>;
  readonly interactions: InteractionRegistry;
}

export interface MountedFeedPage {
  readonly node: LimChild;
  readonly sync: (address: FeedPageAddress) => void;
}

export interface FeedGridViewProps {
  readonly width: Accessor<number>;
  readonly height: Accessor<number>;
  readonly viewportHeight: Accessor<number>;
  readonly frame: Accessor<PageFrame>;
  readonly dark: Accessor<boolean>;
  readonly reduced: Accessor<boolean>;
  readonly store: FeedStore;
  readonly interactions: InteractionRegistry;
  readonly loadFailure?: Accessor<LoadFailure | null> | undefined;
  readonly onRetry?: ((phase: LoadFailurePhase) => void) | undefined;
  readonly enablePullToRefresh?: boolean | undefined;
  readonly pullToRefresh?: PullToRefreshController | undefined;
  readonly onGridController?: ((ctrl: VirtualGridController) => void) | undefined;
  readonly onPullController?: ((ctrl: PullToRefreshController) => void) | undefined;
  readonly nowMs?: (() => number) | undefined;
}

const EMPTY_CARDS: readonly FeedCardProjection[] = Object.freeze([]);

export function readFeedFrame(address: FeedPageAddress, ranked: boolean): PageFrame {
  const f = address.snapshot?.frame;
  if (f !== undefined) {
    return {
      x: f.x,
      y: f.y,
      width: f.width,
      height: f.height,
      top: f.top,
      bottom: f.bottom,
    };
  }
  const w = Math.max(1, sanitizeNonNegative(address.w, 1));
  const h = Math.max(1, sanitizeNonNegative(address.h, 1));
  const edge = edgeMargin(w);
  const rail = !ranked && w > NARROW_BREAKPOINT && !address.fullscreen ? 60 + edge : 0;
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

// ---------------------------------------------------------------------------
// Skeleton Card Grid (`src/tiles.rs::draw_placeholders` 1:1 parity)
// ---------------------------------------------------------------------------

function buildSkeletonGrid(
  scope: Scope,
  metrics: Accessor<FeedGridMetrics>,
  contentWidth: Accessor<number>,
  palette: Accessor<ThemePalette>,
  ranked: boolean,
): LimChild {
  const t = taffy();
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
      rowGap: () => (metrics().mobile ? Math.max(0, metrics().rowGap - 2.3125) : metrics().rowGap),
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
            {
              width: cardW,
              gap: 6,
              padding: { top: 10 },
              shrink: 0,
            },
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
            ...(ranked
              ? [
                  Skeleton(cardScope, {
                    width: () => Math.max(1, cardW() * 0.9),
                    height: fixed(11),
                    radius: fixed(5.5),
                    color: softColor,
                    style: fixed({
                      margin: { top: t.LengthPercentageAuto.length(4) },
                    }),
                  }),
                  Skeleton(cardScope, {
                    width: () => Math.max(1, cardW() * 0.58),
                    height: fixed(11),
                    radius: fixed(5.5),
                    color: softColor,
                  }),
                ]
              : []),
          ),
        );
      },
    }),
  );
}

// ---------------------------------------------------------------------------
// Main Shared View: `FeedGridView`
// ---------------------------------------------------------------------------

export function FeedGridView(scope: Scope, props: FeedGridViewProps): LimChild {
  const t = taffy();
  const isRanking = props.store.kind === 'ranking';
  const pullEnabled = props.enablePullToRefresh ?? !isRanking;

  const palette = computed(() => resolvePalette(props.dark()));
  const contentWidth = computed(() => Math.max(1, props.frame().width));
  const isMobile = computed(() => props.width() <= NARROW_BREAKPOINT);
  const largeControls = computed(() => props.width() <= NARROW_BREAKPOINT || props.store.coarse());

  const metrics = computed<FeedGridMetrics>(() =>
    computeFeedGridMetrics(
      props.width(),
      contentWidth(),
      isRanking,
      props.store.hasEditorialNotes(),
    ),
  );
  // Align mobile pitch to 0.4.0 tiles.rs (row 1 y=16, row 2 y=181 -> 165dp pitch on 390x844
  // with VideoCard CAPTION_HEIGHT = 50 vs 0.4.0 single-line mobile caption ~47.6875dp).
  const effectiveRowGap = computed(() =>
    metrics().mobile ? Math.max(0, metrics().rowGap - 2.3125) : metrics().rowGap,
  );

  const scrollOffsetSig = signal(untrack(props.store.initialScrollY));
  let gridCtrl: VirtualGridController | null = null;

  const pull: PullToRefreshController =
    props.pullToRefresh ??
    createPullToRefresh({
      enabled: () => pullEnabled,
      reduced: props.reduced,
      isFetching: () => props.store.loading(),
      onRefresh: () => props.store.refresh(),
      ...(props.nowMs !== undefined ? { nowMs: props.nowMs } : {}),
    });
  pull.setScrollState(untrack(scrollOffsetSig), false);

  props.onPullController?.(pull);

  // Passive pointer observer hooks host pointer events into the pure TS pull-to-refresh machine.
  if (pullEnabled) {
    let activePointerId: number | null = null;
    const disposeObserver = props.interactions.observePointer(
      (detail) => {
        if (detail.secondary) return;
        const tsMs =
          props.nowMs !== undefined
            ? props.nowMs()
            : Number.isFinite(detail.timestampSecs)
              ? detail.timestampSecs * 1000
              : undefined;
        if (detail.phase === 'down') {
          if (activePointerId === null) {
            const started = pull.onPointerDown(detail.viewportPos[1], {
              isFetching: untrack(props.store.loading),
              ...(tsMs !== undefined ? { nowMs: tsMs } : {}),
            });
            if (started) {
              activePointerId = detail.pointerId;
            }
          }
          return;
        }
        if (activePointerId !== detail.pointerId) return;
        if (detail.phase === 'move') {
          const res = pull.onPointerMove(
            detail.viewportPos[1],
            tsMs !== undefined ? { nowMs: tsMs } : undefined,
          );
          if (!res.consumed) {
            activePointerId = null;
          }
        } else if (detail.phase === 'up') {
          activePointerId = null;
          pull.onPointerUp(detail.viewportPos[1], {
            isFetching: untrack(props.store.loading),
            ...(tsMs !== undefined ? { nowMs: tsMs } : {}),
          });
        } else if (detail.phase === 'cancel') {
          activePointerId = null;
          pull.onPointerCancel(tsMs);
        }
      },
      { contact: true, move: true },
    );
    scope.onCleanup(() => {
      activePointerId = null;
      disposeObserver();
      pull.reset();
    });
  }

  // Repeat Home tap -> scroll back to top (`scrollResetToken` increment).
  // Already at top: preserve current recommendations and never trigger refresh.
  let lastResetToken = untrack(props.store.scrollResetToken);
  watch(scope, props.store.scrollResetToken, (nextToken) => {
    if (nextToken <= lastResetToken) {
      lastResetToken = nextToken;
      return;
    }
    lastResetToken = nextToken;
    const ctrl = gridCtrl;
    if (ctrl === null) return;
    const trackedY = Math.max(untrack(ctrl.offsetY), untrack(scrollOffsetSig));
    const currentY = trackedY > 0 ? trackedY : (ctrl.nativeController()?.offset()[1] ?? 0);
    if (currentY <= 0) {
      return;
    }
    ctrl.scrollToOffset(0, !untrack(props.reduced));
  });

  const contentFadeSlot = createTabContentFade(
    scope,
    props.store.contentTransitionKey,
    props.reduced,
  );

  const gridPadding = computed(() => {
    const f = props.frame();
    const rightPad = Math.max(0, props.width() - f.x - f.width);
    return {
      left: Math.max(0, f.x),
      right: rightPad,
      top: Math.max(0, f.y),
      bottom: Math.max(0, f.bottom) + 20,
    };
  });

  const activeLoadFailure = computed<LoadFailure | null>(() =>
    props.loadFailure !== undefined ? props.loadFailure() : props.store.loadFailure(),
  );
  const initialFailure = computed<LoadFailure | null>(() => {
    const failure = activeLoadFailure();
    return failure !== null && failure.phase === 'initial' ? failure : null;
  });
  const refreshFailure = computed<LoadFailure | null>(() => {
    const failure = activeLoadFailure();
    return failure !== null && failure.phase === 'refresh' ? failure : null;
  });
  const appendFailure = computed<LoadFailure | null>(() => {
    const failure = activeLoadFailure();
    return failure !== null && failure.phase === 'append' ? failure : null;
  });
  const triggerRetry = (phase: LoadFailurePhase): void => {
    if (props.onRetry !== undefined) {
      props.onRetry(phase);
    } else {
      props.store.retry(phase);
    }
  };

  const gridItems = computed<readonly FeedCardProjection[]>(() =>
    initialFailure() === null && props.store.mode() === 'grid' ? props.store.cards() : EMPTY_CARDS,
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
      width: t.Dimension.length(props.width()),
      height: t.Dimension.length(props.viewportHeight()),
    },
  }));

  const initialOffsetY = untrack(props.store.initialScrollY);

  return LimNode(
    {
      style: rootStyle,
      visual: fixed({ hit: HitMode.PassThroughSelf }),
    },
    VirtualGrid(scope, {
      items: gridItems,
      keyOf: (card) =>
        card.mediaKey.length > 0 ? `${card.mediaKey}:${card.index}` : `idx:${card.index}`,
      columns: () => metrics().columns,
      columnGap: () => metrics().columnGap,
      rowGap: effectiveRowGap,
      rowHeight: () => metrics().rowHeight,
      overscanRows: 1,
      primary: true,
      width: props.width,
      viewportHeight: props.viewportHeight,
      padding: gridPadding,
      ...(initialOffsetY > 0 ? { initialOffset: initialOffsetY } : {}),
      onEndReached: () => {
        if (untrack(activeLoadFailure)?.phase === 'append') return;
        props.store.loadMore();
      },
      onScrollOffsetChange: (y) => {
        scrollOffsetSig(y);
        pull.setScrollState(y);
      },
      onController: (ctrl) => {
        gridCtrl = ctrl;
        props.onGridController?.(ctrl);
      },
      header: (headerScope) =>
        Column(
          headerScope,
          {
            width: contentWidth,
            shrink: 0,
            visual: fixed({ hit: HitMode.PassThroughSelf }),
          },
          props.store.kind === 'ranking'
            ? RankingFeedHeader(headerScope, {
                store: props.store,
                width: props.width,
                contentWidth,
                isMobile,
                metrics,
                palette,
                interactions: props.interactions,
                reduced: props.reduced,
              })
            : HomeFeedHeader(headerScope, {
                store: props.store,
                contentWidth,
                largeControls,
                metrics,
                palette,
                interactions: props.interactions,
                reduced: props.reduced,
              }),
          Show({
            when: refreshFailure,
            children: (refreshScope) =>
              Column(
                refreshScope,
                {
                  width: contentWidth,
                  padding: () => ({ bottom: metrics().sectionGap }),
                  shrink: 0,
                  visual: fixed({ hit: HitMode.PassThroughSelf }),
                },
                RetryState(refreshScope, {
                  failure: refreshFailure,
                  onRetry: () => triggerRetry('refresh'),
                  busy: props.store.loading,
                  width: contentWidth,
                  palette,
                  interactions: props.interactions,
                  reduced: props.reduced,
                  pressInScroll: true,
                }),
              ),
          }),
          Show({
            when: () => initialFailure() === null && props.store.issues().length > 0,
            children: () =>
              LimNode(
                {
                  style: computed<TaffyStyle>(() => ({
                    display: t.Display.Flex,
                    flexDirection: t.FlexDirection.Column,
                    gap: { height: t.LengthPercentage.length(8) },
                    padding: { bottom: t.LengthPercentage.length(metrics().sectionGap) },
                    flexShrink: 0,
                    size: { width: t.Dimension.length(contentWidth()) },
                  })),
                  visual: () => ({
                    hit: HitMode.PassThroughSelf,
                    ...(contentFadeSlot.active()
                      ? { layer: { opacity: contentFadeSlot.handle } }
                      : {}),
                  }),
                },
                For({
                  each: () =>
                    props.store.issues().map((issue, idx) => ({
                      key: `${idx}:${issue.label}`,
                      issue,
                    })),
                  key: (entry) => entry.key,
                  children: (rowScope, entry) =>
                    IssueBannerRow(rowScope, {
                      issue: () => entry().issue,
                      width: contentWidth,
                      palette,
                      interactions: props.interactions,
                      reduced: props.reduced,
                      onRetry: () => props.store.refresh(),
                    }),
                }),
              ),
          }),
        ),
      renderItem: (itemScope, card) => {
        const cardData = untrack(card);
        const hasAuthorLink =
          cardData.authorId.trim().length > 0 && cardData.authorId.trim() !== '0';

        return LimNode(
          {
            style: computed<TaffyStyle>(() => ({
              display: t.Display.Flex,
              flexShrink: 0,
              size: {
                width: t.Dimension.length(metrics().cardWidth),
                height: t.Dimension.length(metrics().rowHeight),
              },
            })),
            visual: () => ({
              hit: HitMode.PassThroughSelf,
              ...(contentFadeSlot.active() ? { layer: { opacity: contentFadeSlot.handle } } : {}),
            }),
          },
          VideoCard(itemScope, {
            width: () => metrics().cardWidth,
            coverAsset: () => card().coverAsset,
            title: () => card().title,
            author: () => card().author,
            mediaKey: () => card().mediaKey,
            mediaInstanceKey: () => {
              const cur = card();
              return `feed:${cur.index}:${cur.mediaKey}`;
            },
            ...(isRanking
              ? {
                  rank: () => card().rank,
                  editorialNote: () => card().editorialNote,
                }
              : {}),
            playCount: () => card().playCount,
            duration: () => formatFeedCardDuration(card().durationMs),
            publishDate: () => card().publishTs,
            progress: () => card().progress,
            coarse: props.store.coarse,
            palette,
            interactions: props.interactions,
            reduced: props.reduced,
            onClick: () => props.store.openVideo(untrack(card).index),
            ...(hasAuthorLink
              ? {
                  onAuthorClick: () => props.store.openAuthor(untrack(card).authorId),
                }
              : {}),
            ...(cardData.canOpenMenu
              ? {
                  onContextMenu: (anchor: VideoCardAnchorRect) => {
                    const cur = untrack(card);
                    if (!cur.canOpenMenu) return;
                    props.store.openTileMenu(cur.index, [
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
      footer: () =>
        LimNode(
          {
            style: computed<TaffyStyle>(() => ({
              display: t.Display.Flex,
              flexDirection: t.FlexDirection.Column,
              flexShrink: 0,
              size: { width: t.Dimension.length(contentWidth()) },
            })),
            visual: () => ({
              hit: HitMode.PassThroughSelf,
              ...(contentFadeSlot.active() ? { layer: { opacity: contentFadeSlot.handle } } : {}),
            }),
          },
          Show({
            when: initialFailure,
            children: (retryScope) =>
              RetryState(retryScope, {
                failure: initialFailure,
                onRetry: () => triggerRetry('initial'),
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
              buildSkeletonGrid(skelScope, metrics, contentWidth, palette, isRanking),
          }),
          Show({
            when: () => initialFailure() === null && props.store.mode() === 'empty',
            children: (emptyScope) =>
              EmptyState(emptyScope, {
                icon: fixed(isRanking ? 'ranking' : 'home'),
                title: props.store.emptyMessage,
                actionLabel: fixed('刷新'),
                onAction: () => props.store.refresh(),
                palette,
                interactions: props.interactions,
                reduced: props.reduced,
              }),
          }),
          Show({
            when: appendFailure,
            children: (appendScope) =>
              Column(
                appendScope,
                {
                  width: contentWidth,
                  padding: { top: 20, bottom: 8 },
                  shrink: 0,
                  visual: fixed({ hit: HitMode.PassThroughSelf }),
                },
                RetryState(appendScope, {
                  failure: appendFailure,
                  onRetry: () => triggerRetry('append'),
                  busy: props.store.loading,
                  width: contentWidth,
                  palette,
                  interactions: props.interactions,
                  reduced: props.reduced,
                  pressInScroll: true,
                }),
              ),
          }),
          Show({
            when: () => {
              if (initialFailure() !== null || appendFailure() !== null) return null;
              const text = props.store.footerText();
              return text.length > 0 ? text : null;
            },
            children: (endScope, text) =>
              Row(
                endScope,
                {
                  width: contentWidth,
                  align: 'center',
                  justify: 'center',
                  padding: { top: 24, bottom: 8 },
                  shrink: 0,
                  visual: fixed({ hit: HitMode.IgnoreSubtree }),
                },
                Text(endScope, {
                  text,
                  fontSize: fixed(TYPOGRAPHY.micro),
                  fontWeight: fixed(400),
                  lineHeight: fixed(18),
                  color: () => color4f(palette().muted),
                  align: fixed('center'),
                  maxLines: fixed(1),
                }),
              ),
          }),
        ),
    }),
    ...(pullEnabled
      ? [
          PullRefreshIndicator(scope, {
            pull,
            width: props.width,
            safeTop: () => props.frame().top,
            palette,
            reduced: props.reduced,
          }),
        ]
      : []),
  );
}
