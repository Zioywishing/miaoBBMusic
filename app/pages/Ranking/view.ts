/**
 * Pure TS Signals native page entrypoint for M3 `Ranking` (`mountRankingPage`).
 *
 * Strictly imports only from shared `FeedGridView` and `stores/feed` to uphold
 * page ownership boundaries enforced by `tests/test_vm_contract.py`.
 */

import { batch, untrack, type Scope } from '@lim/signals-runtime';
import { normalizeLoadFailure } from '../../contracts/loadFailure';
import {
  FeedGridView,
  readFeedFrame,
  type FeedPageAddress,
  type FeedPageContext,
  type MountedFeedPage,
} from '../../features/videoFeed/FeedGridView';
import {
  RANKING_DEFAULT_EMPTY_MESSAGE,
  buildFallbackRankingBoards,
  createRankingStore,
  type RankingProjection,
} from '../../stores/feed';

export type RankingPageAddress = FeedPageAddress;
export type RankingPageContext = FeedPageContext;
export type MountedRankingPage = MountedFeedPage;

function toRankingProjection(address: RankingPageAddress): RankingProjection {
  const projected = address.snapshot?.rankingData;
  if (projected !== undefined && projected !== null) {
    return projected;
  }
  const snap = address.snapshot;
  const activeBoard =
    typeof address.params?.board === 'string' && address.params.board.trim().length > 0
      ? address.params.board.trim()
      : 'popular';
  const isWeekly = activeBoard === 'weekly';
  const loading = snap?.pending ?? address.loading;
  return {
    activeBoard,
    boards: buildFallbackRankingBoards(activeBoard),
    playLabel: null,
    canPlayChart: false,
    isWeekly,
    weeklyLoading: isWeekly && loading,
    weeklySelectedLabel: '',
    weeklySummaryMeta: '',
    weeklyIssues: [],
    summaryText: '',
    cards: [],
    loading,
    empty: snap?.empty ?? false,
    hasMore: snap?.next ?? false,
    emptyMessage: RANKING_DEFAULT_EMPTY_MESSAGE,
    issues: [],
    coarse: address.coarse === true,
    initialScrollY: 0,
    scrollResetToken: 0,
  };
}

export function mountRankingPage(scope: Scope, ctx: RankingPageContext): MountedRankingPage {
  const initial = untrack(ctx.address);
  const store = createRankingStore(
    toRankingProjection(initial),
    undefined,
    normalizeLoadFailure(initial.loadFailure),
  );
  const node = FeedGridView(scope, {
    width: () => ctx.address().w,
    height: () => ctx.address().h,
    viewportHeight: () => ctx.address().viewportHeight,
    frame: () => readFeedFrame(ctx.address(), true),
    dark: ctx.dark,
    reduced: ctx.reduced,
    store,
    loadFailure: store.loadFailure,
    onRetry: (phase) => store.retry(phase),
    interactions: ctx.interactions,
    enablePullToRefresh: false,
  });

  return {
    node,
    sync(address: RankingPageAddress): void {
      batch(() => {
        store.sync(toRankingProjection(address), normalizeLoadFailure(address.loadFailure));
      });
    },
  };
}
