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
import type { DomainStores } from '../../stores/domains';
import {
  RANKING_DEFAULT_EMPTY_MESSAGE,
  buildFallbackRankingBoards,
  type RankingProjection,
} from '../../stores/feed';

export type RankingPageAddress = FeedPageAddress;
export interface RankingPageContext extends FeedPageContext {
  readonly stores: Pick<DomainStores, 'ranking'>;
}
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
    chartLabel: '',
    isWeekly,
    weeklyLoading: isWeekly && loading,
    weeklyIssues: [],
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
  const store = ctx.stores.ranking;
  const initial = untrack(ctx.address);
  batch(() => {
    store.sync(toRankingProjection(initial), normalizeLoadFailure(initial.loadFailure));
  });
  const node = FeedGridView(scope, {
    width: () => ctx.address().w,
    dpr: () => ctx.address().dpr,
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
