/**
 * Pure TS Signals native page entrypoint for M3 `Home` (`mountHomePage`).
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
  HOME_DEFAULT_EMPTY_MESSAGE,
  buildFallbackHomeTabs,
  type HomeProjection,
} from '../../stores/feed';

export type HomePageAddress = FeedPageAddress;
export interface HomePageContext extends FeedPageContext {
  readonly stores: Pick<DomainStores, 'home'>;
}
export type MountedHomePage = MountedFeedPage;

function toHomeProjection(address: HomePageAddress): HomeProjection {
  const projected = address.snapshot?.homeData;
  if (projected !== undefined && projected !== null) {
    return projected;
  }
  const snap = address.snapshot;
  const showCategories = false;
  const rawCategory =
    typeof address.params?.category === 'string' && address.params.category.trim().length > 0
      ? address.params.category.trim()
      : 'rcmd';
  const activeCategory = showCategories ? rawCategory : 'rcmd';
  return {
    showCategories,
    activeCategory,
    categories: showCategories ? buildFallbackHomeTabs(activeCategory) : [],
    cards: [],
    loading: snap?.pending ?? address.loading,
    empty: snap?.empty ?? false,
    hasMore: snap?.next ?? false,
    emptyMessage: HOME_DEFAULT_EMPTY_MESSAGE,
    issues: [],
    coarse: address.coarse === true,
    initialScrollY: 0,
    scrollResetToken: 0,
  };
}

export function mountHomePage(scope: Scope, ctx: HomePageContext): MountedHomePage {
  const store = ctx.stores.home;
  const initial = untrack(ctx.address);
  batch(() => {
    store.sync(toHomeProjection(initial), normalizeLoadFailure(initial.loadFailure));
  });
  const node = FeedGridView(scope, {
    width: () => ctx.address().w,
    dpr: () => ctx.address().dpr,
    height: () => ctx.address().h,
    viewportHeight: () => ctx.address().viewportHeight,
    frame: () => readFeedFrame(ctx.address(), false),
    dark: ctx.dark,
    reduced: ctx.reduced,
    store,
    loadFailure: store.loadFailure,
    onRetry: (phase) => store.retry(phase),
    interactions: ctx.interactions,
    enablePullToRefresh: true,
  });

  return {
    node,
    sync(address: HomePageAddress): void {
      batch(() => {
        store.sync(toHomeProjection(address), normalizeLoadFailure(address.loadFailure));
      });
    },
  };
}
