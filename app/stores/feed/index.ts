/**
 * Pure TS Signals state stores, pull-to-refresh state machine, and responsive grid metrics
 * for M3 `Home` and `Ranking` feed pages.
 *
 * Strictly enforces unidirectional data flow:
 * - All internal state is held in private Signals.
 * - Exposed state consists exclusively of read-only Accessor / computed views.
 * - Mutations occur only via `sync()` (batched with structural equality guards), `reset()`,
 *   and semantic action methods that emit typed `FeedActionIntent` events or open pure-TS
 *   `TsOverlayStore` menus.
 */

import { batch, computed, signal, untrack, type Accessor } from '@lim/signals-runtime';
import type { MenuItemSpec } from '../../components/Menu';
import { computeVideoCardHeight } from '../../components/VideoCard';
import {
  normalizeLoadFailure,
  sameLoadFailure,
  type LoadFailure,
  type LoadFailurePhase,
} from '../../contracts/loadFailure';
import type {
  FeedCardProjection,
  FeedTabProjection,
  HomeProjection,
  RankingProjection,
  WeeklyIssueOption,
} from '../../contracts/feed';
import type { LoadIssue, PageFrame } from '../../contracts/page';
import {
  emitUiIntent,
  type AnchorBoxTuple,
  type FeedActionIntent,
  type UiIntentEmitter,
} from '../../native/uiIntents';
import { openFeedCardMenu } from '../../features/videoCard/feedMenu';
import { NARROW_BREAKPOINT, WIDE_BREAKPOINT } from '../../theme/tokens';
import { clamp, sameArrayBy, sanitizeCount, sanitizeNonNegative } from '../../utils/collections';
import { extractWeeklySpan, formatDurationSeconds } from '../../utils/format';
import type { TsOverlayStore } from '../overlay';

export type {
  AnchorBoxTuple,
  FeedActionIntent,
  FeedCardProjection,
  FeedTabProjection,
  HomeProjection,
  LoadFailure,
  LoadFailurePhase,
  LoadIssue,
  PageFrame,
  RankingProjection,
  WeeklyIssueOption,
};

// ---------------------------------------------------------------------------
// Constants aligned 1:1 with `src/tiles.rs`, `src/app/input.rs`, `src/scene.rs`
// ---------------------------------------------------------------------------

export const FEED_MOBILE_BREAKPOINT = NARROW_BREAKPOINT;
export const FEED_WIDE_BREAKPOINT = WIDE_BREAKPOINT;
export const FEED_MIN_CARD_WIDTH = 196;
export const FEED_MOBILE_TWO_COL_MIN_WIDTH = 268;
export const FEED_END_FOOTER_TEXT = '已浏览全部内容';
export const FEED_LOADING_MORE_TEXT = '正在加载…';
export const HOME_DEFAULT_EMPTY_MESSAGE = '当前暂无内容，下拉可刷新';
export const RANKING_DEFAULT_EMPTY_MESSAGE = '该榜单暂无数据';
export const RANKING_PLAY_CHART_LABEL = '播放榜单';

export const DEFAULT_HOME_CATEGORIES: readonly (readonly [string, string])[] = Object.freeze([
  ['rcmd', '推荐'],
  ['popular', '热门'],
  ['rank_anime', '动画'],
  ['rank_game', '游戏'],
  ['rank_knowledge', '知识'],
  ['rank_tech', '科技'],
  ['music', '音乐'],
  ['rank_life', '生活'],
]);

export const DEFAULT_RANKING_BOARDS: readonly (readonly [string, string])[] = Object.freeze([
  ['popular', '全站热门'],
  ['weekly', '每周必看'],
  ['precious', '入站必刷'],
  ['rank_all', '全站榜'],
  ['rank_anime', '动画'],
  ['rank_music', '音乐'],
  ['rank_game', '游戏'],
  ['rank_knowledge', '知识'],
  ['rank_tech', '科技'],
  ['rank_life', '生活'],
  ['rank_food', '美食'],
  ['rank_kichiku', '鬼畜'],
  ['rank_cinephile', '影视'],
  ['rank_doc', '纪录片'],
]);

const EMPTY_TABS: readonly FeedTabProjection[] = Object.freeze([]);
const EMPTY_CARDS: readonly FeedCardProjection[] = Object.freeze([]);
const EMPTY_ISSUES: readonly LoadIssue[] = Object.freeze([]);
const EMPTY_WEEKLY_ISSUES: readonly WeeklyIssueOption[] = Object.freeze([]);
const DEFAULT_MENU_ANCHOR: AnchorBoxTuple = Object.freeze([0, 0, 0, 0]);

export const DEFAULT_HOME_PROJECTION: HomeProjection = Object.freeze({
  showCategories: false,
  activeCategory: 'rcmd',
  categories: EMPTY_TABS,
  cards: EMPTY_CARDS,
  loading: true,
  empty: false,
  hasMore: false,
  emptyMessage: HOME_DEFAULT_EMPTY_MESSAGE,
  issues: EMPTY_ISSUES,
  coarse: false,
  initialScrollY: 0,
  scrollResetToken: 0,
});

export const DEFAULT_RANKING_PROJECTION: RankingProjection = Object.freeze({
  activeBoard: 'popular',
  boards: EMPTY_TABS,
  chartLabel: '',
  isWeekly: false,
  weeklyLoading: false,
  weeklyIssues: EMPTY_WEEKLY_ISSUES,
  cards: EMPTY_CARDS,
  loading: true,
  empty: false,
  hasMore: false,
  emptyMessage: RANKING_DEFAULT_EMPTY_MESSAGE,
  issues: EMPTY_ISSUES,
  coarse: false,
  initialScrollY: 0,
  scrollResetToken: 0,
});

// ---------------------------------------------------------------------------
// Pure Feed Formatting & Derivation Helpers
// ---------------------------------------------------------------------------

/** Formats card duration from milliseconds via shared `formatDurationSeconds`. */
export function formatFeedCardDuration(durationMs: number): string {
  if (!Number.isFinite(durationMs) || durationMs <= 0) {
    return '';
  }
  return formatDurationSeconds(Math.floor(durationMs / 1000));
}

/** Formats a weekly chart issue option label from its issue number and raw name. */
export function formatWeeklyIssueLabel(issue: Pick<WeeklyIssueOption, 'number' | 'name'>): string {
  const num = sanitizeCount(issue.number);
  const trimmed = issue.name.trim();
  const span = extractWeeklySpan(trimmed);
  if (span.length > 0) {
    return `第 ${num} 期 · ${span}`;
  }
  if (trimmed.length > 0) {
    return `第 ${num} 期 · ${trimmed}`;
  }
  return `第 ${num} 期`;
}

/** Formats ranking summary line (`"{label} · 共 N 个视频"` / `"共 N 个视频"` / `label`). */
export function formatRankingSummaryText(label: string, count: number): string {
  const trimmed = label.trim();
  const safeCount = sanitizeCount(count);
  if (safeCount === 0) return trimmed;
  if (trimmed.length === 0) return `共 ${safeCount} 个视频`;
  return `${trimmed} · 共 ${safeCount} 个视频`;
}

function resolveRankingEmptyMessage(activeBoard: string, explicit: string): string {
  const trimmed = explicit.trim();
  if (trimmed.length > 0) return trimmed;
  if (activeBoard === 'weekly') return '该期每周必看暂无数据';
  return RANKING_DEFAULT_EMPTY_MESSAGE;
}

// ---------------------------------------------------------------------------
// Grid Metrics (`src/tiles.rs::Grid::new` 1:1 parity)
// ---------------------------------------------------------------------------

export interface FeedGridMetrics {
  readonly mobile: boolean;
  readonly columns: number;
  readonly columnGap: number;
  readonly rowGap: number;
  readonly cardWidth: number;
  readonly coverHeight: number;
  readonly rowHeight: number;
  readonly sectionGap: number;
  readonly hasEditorialNote: boolean;
}

export function computeFeedGridMetrics(
  viewportWidth: number,
  contentWidth: number,
  ranked = false,
  hasEditorialNotes = false,
): FeedGridMetrics {
  const safeViewport = Number.isFinite(viewportWidth) ? Math.max(1, viewportWidth) : 1;
  const safeContent = Number.isFinite(contentWidth) ? Math.max(1, contentWidth) : 1;
  const mobile = safeViewport <= FEED_MOBILE_BREAKPOINT;
  const columnGap = mobile ? 12 : 16;
  const rowGap = mobile ? 20 : 24;
  const maxCols = mobile ? 2 : safeViewport < FEED_WIDE_BREAKPOINT ? 4 : 5;

  const rawCols = Math.floor((safeContent + columnGap) / (FEED_MIN_CARD_WIDTH + columnGap));
  const columns =
    mobile && safeContent >= FEED_MOBILE_TWO_COL_MIN_WIDTH ? 2 : clamp(rawCols, 1, maxCols);

  const cardWidth = Math.max(1, (safeContent - columnGap * (columns - 1)) / columns);
  const coverHeight = (cardWidth * 9) / 16;
  const hasEditorialNote = Boolean(ranked && hasEditorialNotes);
  const rowHeight = computeVideoCardHeight(cardWidth, { hasEditorialNote, mobile });
  const sectionGap = mobile ? 16 : ranked ? 18 : 20;

  return {
    mobile,
    columns,
    columnGap,
    rowGap,
    cardWidth,
    coverHeight,
    rowHeight,
    sectionGap,
    hasEditorialNote,
  };
}

export function computeFeedPlaceholderCount(columns: number, minCount = 8): number {
  const cols = Number.isFinite(columns) ? Math.max(1, Math.floor(columns)) : 1;
  const target = Number.isFinite(minCount) ? Math.max(cols, Math.floor(minCount)) : cols;
  return Math.ceil(target / cols) * cols;
}

// ---------------------------------------------------------------------------
// Structural equality helpers for zero-redundant-render store syncs
// ---------------------------------------------------------------------------

function sameTab(a: FeedTabProjection, b: FeedTabProjection): boolean {
  return a.id === b.id && a.label === b.label && a.active === b.active;
}

function sameIssue(a: LoadIssue, b: LoadIssue): boolean {
  return a.label === b.label && a.detail === b.detail;
}

function sameWeeklyOption(a: WeeklyIssueOption, b: WeeklyIssueOption): boolean {
  return a.number === b.number && a.name === b.name && a.active === b.active;
}

function sameCard(a: FeedCardProjection, b: FeedCardProjection): boolean {
  return (
    a.index === b.index &&
    a.mediaKey === b.mediaKey &&
    a.coverAsset === b.coverAsset &&
    a.title === b.title &&
    a.author === b.author &&
    a.authorId === b.authorId &&
    a.playCount === b.playCount &&
    a.durationMs === b.durationMs &&
    a.publishTs === b.publishTs &&
    a.progress === b.progress &&
    a.editorialNote === b.editorialNote &&
    a.rank === b.rank &&
    a.aid === b.aid &&
    a.canOpenMenu === b.canOpenMenu
  );
}

function sanitizeAnchorTuple(anchor: AnchorBoxTuple): AnchorBoxTuple {
  return [
    Number.isFinite(anchor[0]) ? anchor[0] : 0,
    Number.isFinite(anchor[1]) ? anchor[1] : 0,
    Number.isFinite(anchor[2]) ? Math.max(0, anchor[2]) : 0,
    Number.isFinite(anchor[3]) ? Math.max(0, anchor[3]) : 0,
  ];
}

// ---------------------------------------------------------------------------
// Store Contracts
// ---------------------------------------------------------------------------

export type FeedContentMode = 'skeleton' | 'empty' | 'grid' | 'error';

export interface HomeStoreDeps {
  readonly emitIntent?: UiIntentEmitter | undefined;
  readonly overlay?: TsOverlayStore | undefined;
  readonly queueVisible?: Accessor<boolean> | (() => boolean) | undefined;
}

export interface RankingStoreDeps {
  readonly emitIntent?: UiIntentEmitter | undefined;
  readonly overlay?: TsOverlayStore | undefined;
  readonly queueVisible?: Accessor<boolean> | (() => boolean) | undefined;
}

export interface BaseFeedStore {
  readonly cards: Accessor<readonly FeedCardProjection[]>;
  readonly loading: Accessor<boolean>;
  readonly empty: Accessor<boolean>;
  readonly hasMore: Accessor<boolean>;
  readonly emptyMessage: Accessor<string>;
  readonly issues: Accessor<readonly LoadIssue[]>;
  readonly loadFailure: Accessor<LoadFailure | null>;
  readonly coarse: Accessor<boolean>;
  readonly initialScrollY: Accessor<number>;
  readonly scrollResetToken: Accessor<number>;
  readonly mode: Accessor<FeedContentMode>;
  readonly showEndFooter: Accessor<boolean>;
  readonly footerText: Accessor<string>;
  readonly hasEditorialNotes: Accessor<boolean>;
  readonly contentTransitionKey: Accessor<string>;
  reset(): void;
  openVideo(index: number): void;
  openAuthor(mid: string): void;
  openTileMenu(index: number, anchor: AnchorBoxTuple): void;
  loadMore(): void;
  refresh(): void;
  retry(phase?: LoadFailurePhase): void;
}

export interface HomeStore extends BaseFeedStore {
  readonly kind: 'home';
  readonly showCategories: Accessor<boolean>;
  readonly activeCategory: Accessor<string>;
  readonly categories: Accessor<readonly FeedTabProjection[]>;
  sync(input: HomeProjection | null | undefined, loadFailure?: LoadFailure | null): void;
  selectCategory(category: string): void;
}

export interface RankingStore extends BaseFeedStore {
  readonly kind: 'ranking';
  readonly activeBoard: Accessor<string>;
  readonly boards: Accessor<readonly FeedTabProjection[]>;
  readonly chartLabel: Accessor<string>;
  readonly queueVisible: Accessor<boolean>;
  readonly playLabel: Accessor<string | null>;
  readonly canPlayChart: Accessor<boolean>;
  readonly isWeekly: Accessor<boolean>;
  readonly weeklyLoading: Accessor<boolean>;
  readonly weeklySelectedLabel: Accessor<string>;
  readonly weeklySummaryMeta: Accessor<string>;
  readonly weeklyIssues: Accessor<readonly WeeklyIssueOption[]>;
  readonly summaryText: Accessor<string>;
  sync(input: RankingProjection | null | undefined, loadFailure?: LoadFailure | null): void;
  selectBoard(board: string): void;
  playChart(): void;
  openWeeklyMenu(anchor?: AnchorBoxTuple): void;
  selectWeeklyIssue(weeklyNumber: number, weeklyName: string): void;
}

export type FeedStore = HomeStore | RankingStore;

function isHomeProjection(value: unknown): value is HomeProjection {
  return (
    typeof value === 'object' &&
    value !== null &&
    ('cards' in value || 'activeCategory' in value || 'showCategories' in value)
  );
}

function isRankingProjection(value: unknown): value is RankingProjection {
  return (
    typeof value === 'object' &&
    value !== null &&
    ('cards' in value || 'activeBoard' in value || 'boards' in value)
  );
}

// ---------------------------------------------------------------------------
// Home Store
// ---------------------------------------------------------------------------

export function createHomeStore(
  deps?: HomeStoreDeps | undefined,
  initial?: HomeProjection | null | undefined,
  initialLoadFailure?: LoadFailure | null | undefined,
): HomeStore;
export function createHomeStore(
  initial: HomeProjection | null | undefined,
  emitIntent?: UiIntentEmitter | undefined,
  initialLoadFailure?: LoadFailure | null | undefined,
): HomeStore;
export function createHomeStore(
  first?: HomeStoreDeps | HomeProjection | null | undefined,
  second?: HomeProjection | UiIntentEmitter | null | undefined,
  third?: LoadFailure | null | undefined,
): HomeStore {
  let emitIntent: UiIntentEmitter = emitUiIntent;
  let overlay: TsOverlayStore | undefined;
  let readQueueVisible: Accessor<boolean> | (() => boolean) | undefined;
  let initial: HomeProjection | null | undefined;
  const initialLoadFailure: LoadFailure | null | undefined = third;

  if (isHomeProjection(first) || typeof second === 'function') {
    initial = first as HomeProjection | null | undefined;
    if (typeof second === 'function') {
      emitIntent = second;
    }
  } else {
    const deps = first as HomeStoreDeps | undefined;
    emitIntent = deps?.emitIntent ?? emitUiIntent;
    overlay = deps?.overlay;
    readQueueVisible = deps?.queueVisible;
    initial = second as HomeProjection | null | undefined;
  }

  const showCategoriesSig = signal(false);
  const activeCategorySig = signal('rcmd');
  const categoriesSig = signal<readonly FeedTabProjection[]>(EMPTY_TABS);
  const cardsSig = signal<readonly FeedCardProjection[]>(EMPTY_CARDS);
  const loadingSig = signal(true);
  const emptySig = signal(false);
  const hasMoreSig = signal(false);
  const emptyMessageSig = signal(HOME_DEFAULT_EMPTY_MESSAGE);
  const issuesSig = signal<readonly LoadIssue[]>(EMPTY_ISSUES);
  const loadFailureSig = signal<LoadFailure | null>(null);
  const coarseSig = signal(false);
  const initialScrollYSig = signal(0);
  const scrollResetTokenSig = signal(0);
  let loadMoreInFlight = false;

  const showCategories: Accessor<boolean> = () => showCategoriesSig();
  const activeCategory: Accessor<string> = () => activeCategorySig();
  const categories: Accessor<readonly FeedTabProjection[]> = () => categoriesSig();
  const cards: Accessor<readonly FeedCardProjection[]> = () => cardsSig();
  const loading: Accessor<boolean> = () => loadingSig();
  const empty: Accessor<boolean> = () => emptySig();
  const hasMore: Accessor<boolean> = () => hasMoreSig();
  const emptyMessage: Accessor<string> = () => emptyMessageSig();
  const issues: Accessor<readonly LoadIssue[]> = () => issuesSig();
  const loadFailure: Accessor<LoadFailure | null> = () => loadFailureSig();
  const coarse: Accessor<boolean> = () => coarseSig();
  const initialScrollY: Accessor<number> = () => initialScrollYSig();
  const scrollResetToken: Accessor<number> = () => scrollResetTokenSig();

  const mode = computed<FeedContentMode>(() => {
    if (loadFailureSig()?.phase === 'initial') return 'error';
    if (cardsSig().length > 0) return 'grid';
    return loadingSig() ? 'skeleton' : 'empty';
  });

  const showEndFooter = computed<boolean>(
    () =>
      cardsSig().length > 0 &&
      !hasMoreSig() &&
      !loadingSig() &&
      loadFailureSig()?.phase !== 'append',
  );

  const footerText = computed<string>(() => {
    if (cardsSig().length === 0) return '';
    if (loadFailureSig()?.phase === 'append') return '';
    if (loadingSig() && hasMoreSig()) return FEED_LOADING_MORE_TEXT;
    if (!hasMoreSig()) return FEED_END_FOOTER_TEXT;
    return '';
  });

  const hasEditorialNotes = computed<boolean>(() => false);
  const contentTransitionKey = computed<string>(() => activeCategorySig());

  function sync(input: HomeProjection | null | undefined, nextFailure?: LoadFailure | null): void {
    const next = input ?? DEFAULT_HOME_PROJECTION;
    const nextShowCategories = Boolean(next.showCategories);
    const nextActiveCategory =
      typeof next.activeCategory === 'string' && next.activeCategory.trim().length > 0
        ? next.activeCategory.trim()
        : 'rcmd';
    const nextCategories = next.categories;
    const nextCards = next.cards;
    const nextLoading = Boolean(next.loading);
    const nextEmpty = Boolean(next.empty);
    const nextHasMore = Boolean(next.hasMore);
    const nextEmptyMessage =
      typeof next.emptyMessage === 'string' && next.emptyMessage.trim().length > 0
        ? next.emptyMessage
        : HOME_DEFAULT_EMPTY_MESSAGE;
    const nextIssues = next.issues;
    const normalizedFailure = normalizeLoadFailure(nextFailure);
    const nextCoarse = Boolean(next.coarse);
    const nextInitialScrollY = sanitizeNonNegative(next.initialScrollY);
    const nextScrollResetToken = sanitizeCount(next.scrollResetToken);

    loadMoreInFlight = false;

    batch(() => {
      if (untrack(showCategoriesSig) !== nextShowCategories) {
        showCategoriesSig(nextShowCategories);
      }
      if (untrack(activeCategorySig) !== nextActiveCategory) {
        activeCategorySig(nextActiveCategory);
      }
      if (!sameArrayBy(untrack(categoriesSig), nextCategories, sameTab)) {
        categoriesSig(nextCategories.length === 0 ? EMPTY_TABS : nextCategories.slice());
      }
      if (!sameArrayBy(untrack(cardsSig), nextCards, sameCard)) {
        cardsSig(nextCards.length === 0 ? EMPTY_CARDS : nextCards.slice());
      }
      if (untrack(loadingSig) !== nextLoading) loadingSig(nextLoading);
      if (untrack(emptySig) !== nextEmpty) emptySig(nextEmpty);
      if (untrack(hasMoreSig) !== nextHasMore) hasMoreSig(nextHasMore);
      if (untrack(emptyMessageSig) !== nextEmptyMessage) emptyMessageSig(nextEmptyMessage);
      if (!sameArrayBy(untrack(issuesSig), nextIssues, sameIssue)) {
        issuesSig(nextIssues.length === 0 ? EMPTY_ISSUES : nextIssues.slice());
      }
      if (!sameLoadFailure(untrack(loadFailureSig), normalizedFailure)) {
        loadFailureSig(normalizedFailure);
      }
      if (untrack(coarseSig) !== nextCoarse) coarseSig(nextCoarse);
      if (untrack(initialScrollYSig) !== nextInitialScrollY) {
        initialScrollYSig(nextInitialScrollY);
      }
      if (untrack(scrollResetTokenSig) !== nextScrollResetToken) {
        scrollResetTokenSig(nextScrollResetToken);
      }
    });
  }

  function reset(): void {
    sync(DEFAULT_HOME_PROJECTION, null);
  }

  function findCard(index: number): FeedCardProjection | undefined {
    const list = untrack(cardsSig);
    return list.find((card) => card.index === index);
  }

  function selectCategory(category: string): void {
    const target = category.trim();
    if (target.length === 0 || target === untrack(activeCategorySig)) {
      return;
    }
    const intent: FeedActionIntent = { kind: 'feedAction', op: 'selectCategory', category: target };
    emitIntent(intent);
  }

  function openVideo(index: number): void {
    const card = findCard(index);
    if (card === undefined) return;
    const intent: FeedActionIntent = { kind: 'feedAction', op: 'openVideo', index: card.index };
    emitIntent(intent);
  }

  function openAuthor(mid: string): void {
    const trimmed = mid.trim();
    if (trimmed.length === 0 || trimmed === '0') return;
    const intent: FeedActionIntent = { kind: 'feedAction', op: 'openAuthor', mid: trimmed };
    emitIntent(intent);
  }

  function openTileMenu(index: number, anchor: AnchorBoxTuple): void {
    const card = findCard(index);
    if (card === undefined || !card.canOpenMenu) return;
    openFeedCardMenu({
      overlay,
      target: {
        videoId: card.mediaKey,
        aid: card.aid,
        author: card.author,
        authorId: card.authorId,
      },
      queueVisible: readQueueVisible !== undefined ? Boolean(untrack(readQueueVisible)) : true,
      anchor: sanitizeAnchorTuple(anchor),
      emitIntent,
      onQueryFacts: (videoId) => emitIntent({ kind: 'feedAction', op: 'queryCardFacts', videoId }),
      onQueueNext: (videoId) => emitIntent({ kind: 'feedAction', op: 'queueNext', videoId }),
      onEnqueue: (videoId) => emitIntent({ kind: 'feedAction', op: 'enqueue', videoId }),
      onAddWatchLater: (videoId, aid) =>
        emitIntent({
          kind: 'feedAction',
          op: 'addWatchLater',
          videoId,
          ...(aid != null ? { aid } : {}),
        }),
      onRemoveWatchLater: (videoId, aid) =>
        emitIntent({
          kind: 'feedAction',
          op: 'removeWatchLater',
          videoId,
          ...(aid != null ? { aid } : {}),
        }),
      onOpenAuthor: openAuthor,
      onBlockAuthor: (videoId) => emitIntent({ kind: 'feedAction', op: 'blockAuthor', videoId }),
      onUnblockAuthor: (videoId) =>
        emitIntent({ kind: 'feedAction', op: 'unblockAuthor', videoId }),
    });
  }

  function loadMore(): void {
    if (
      loadMoreInFlight ||
      !untrack(hasMoreSig) ||
      untrack(loadingSig) ||
      untrack(loadFailureSig)?.phase === 'append' ||
      untrack(cardsSig).length === 0
    ) {
      return;
    }
    loadMoreInFlight = true;
    const intent: FeedActionIntent = { kind: 'feedAction', op: 'loadMore' };
    emitIntent(intent);
  }

  function refresh(): void {
    if (untrack(loadingSig)) return;
    const intent: FeedActionIntent = { kind: 'feedAction', op: 'refresh' };
    emitIntent(intent);
  }

  function retry(phase?: LoadFailurePhase): void {
    emitIntent({ kind: 'retry', ...(phase !== undefined ? { phase } : {}) });
  }

  if (initial !== undefined && initial !== null) {
    sync(initial, initialLoadFailure);
  } else if (initialLoadFailure !== undefined) {
    const normalized = normalizeLoadFailure(initialLoadFailure);
    if (!sameLoadFailure(untrack(loadFailureSig), normalized)) {
      loadFailureSig(normalized);
    }
  }

  return {
    kind: 'home',
    showCategories,
    activeCategory,
    categories,
    cards,
    loading,
    empty,
    hasMore,
    emptyMessage,
    issues,
    loadFailure,
    coarse,
    initialScrollY,
    scrollResetToken,
    mode,
    showEndFooter,
    footerText,
    hasEditorialNotes,
    contentTransitionKey,
    sync,
    reset,
    selectCategory,
    openVideo,
    openAuthor,
    openTileMenu,
    loadMore,
    refresh,
    retry,
  };
}

// ---------------------------------------------------------------------------
// Ranking Store
// ---------------------------------------------------------------------------

export function createRankingStore(
  deps?: RankingStoreDeps | undefined,
  initial?: RankingProjection | null | undefined,
  initialLoadFailure?: LoadFailure | null | undefined,
): RankingStore;
export function createRankingStore(
  initial: RankingProjection | null | undefined,
  emitIntent?: UiIntentEmitter | undefined,
  initialLoadFailure?: LoadFailure | null | undefined,
): RankingStore;
export function createRankingStore(
  first?: RankingStoreDeps | RankingProjection | null | undefined,
  second?: RankingProjection | UiIntentEmitter | null | undefined,
  third?: LoadFailure | null | undefined,
): RankingStore {
  let emitIntent: UiIntentEmitter = emitUiIntent;
  let overlay: TsOverlayStore | undefined;
  let readQueueVisible: Accessor<boolean> | (() => boolean) | undefined;
  let initial: RankingProjection | null | undefined;
  const initialLoadFailure: LoadFailure | null | undefined = third;

  if (isRankingProjection(first) || typeof second === 'function') {
    initial = first as RankingProjection | null | undefined;
    if (typeof second === 'function') {
      emitIntent = second;
    }
  } else {
    const deps = first as RankingStoreDeps | undefined;
    emitIntent = deps?.emitIntent ?? emitUiIntent;
    overlay = deps?.overlay;
    readQueueVisible = deps?.queueVisible;
    initial = second as RankingProjection | null | undefined;
  }

  const activeBoardSig = signal('popular');
  const boardsSig = signal<readonly FeedTabProjection[]>(EMPTY_TABS);
  const chartLabelSig = signal('');
  const isWeeklySig = signal(false);
  const weeklyLoadingSig = signal(false);
  const weeklyIssuesSig = signal<readonly WeeklyIssueOption[]>(EMPTY_WEEKLY_ISSUES);
  const cardsSig = signal<readonly FeedCardProjection[]>(EMPTY_CARDS);
  const loadingSig = signal(true);
  const emptySig = signal(false);
  const hasMoreSig = signal(false);
  const emptyMessageSig = signal(RANKING_DEFAULT_EMPTY_MESSAGE);
  const issuesSig = signal<readonly LoadIssue[]>(EMPTY_ISSUES);
  const loadFailureSig = signal<LoadFailure | null>(null);
  const coarseSig = signal(false);
  const initialScrollYSig = signal(0);
  const scrollResetTokenSig = signal(0);
  let loadMoreInFlight = false;

  const activeBoard: Accessor<string> = () => activeBoardSig();
  const boards: Accessor<readonly FeedTabProjection[]> = () => boardsSig();
  const chartLabel: Accessor<string> = () => chartLabelSig();
  const isWeekly: Accessor<boolean> = () => isWeeklySig();
  const weeklyLoading: Accessor<boolean> = () => weeklyLoadingSig();
  const weeklyIssues: Accessor<readonly WeeklyIssueOption[]> = () => weeklyIssuesSig();
  const cards: Accessor<readonly FeedCardProjection[]> = () => cardsSig();
  const loading: Accessor<boolean> = () => loadingSig();
  const empty: Accessor<boolean> = () => emptySig();
  const hasMore: Accessor<boolean> = () => hasMoreSig();
  const emptyMessage: Accessor<string> = () => emptyMessageSig();
  const issues: Accessor<readonly LoadIssue[]> = () => issuesSig();
  const loadFailure: Accessor<LoadFailure | null> = () => loadFailureSig();
  const coarse: Accessor<boolean> = () => coarseSig();
  const initialScrollY: Accessor<number> = () => initialScrollYSig();
  const scrollResetToken: Accessor<number> = () => scrollResetTokenSig();

  const queueVisible = computed<boolean>(() => Boolean(readQueueVisible?.() ?? false));

  const canPlayChart = computed<boolean>(() => queueVisible() && cardsSig().length > 0);

  const playLabel = computed<string | null>(() =>
    queueVisible() && (cardsSig().length > 0 || loadingSig()) ? RANKING_PLAY_CHART_LABEL : null,
  );

  const selectedWeeklyIssue = computed<WeeklyIssueOption | null>(() => {
    const list = weeklyIssuesSig();
    if (list.length === 0) return null;
    return list.find((item) => item.active) ?? list[0] ?? null;
  });

  const weeklySelectedLabel = computed<string>(() => {
    if (!isWeeklySig()) return '';
    const selected = selectedWeeklyIssue();
    return selected !== null ? formatWeeklyIssueLabel(selected) : '';
  });

  const weeklySummaryMeta = computed<string>(() => {
    if (!isWeeklySig()) return '';
    const selected = selectedWeeklyIssue();
    if (selected === null) return '';
    const span = extractWeeklySpan(selected.name);
    return formatRankingSummaryText(span, cardsSig().length);
  });

  const summaryText = computed<string>(() => {
    const count = cardsSig().length;
    if (isWeeklySig()) {
      if (weeklyIssuesSig().length > 0) {
        return weeklySummaryMeta();
      }
      if (weeklyLoadingSig()) {
        return '';
      }
      const fallbackLabel = chartLabelSig().trim() || '每周必看';
      return formatRankingSummaryText(fallbackLabel, count);
    }
    const activeId = activeBoardSig();
    const explicitChart = chartLabelSig().trim();
    const activeBoardLabel =
      boardsSig().find((tab) => tab.active || tab.id === activeId)?.label ??
      DEFAULT_RANKING_BOARDS.find(([id]) => id === activeId)?.[1] ??
      '全站热门';
    return formatRankingSummaryText(
      explicitChart.length > 0 ? explicitChart : activeBoardLabel,
      count,
    );
  });

  const mode = computed<FeedContentMode>(() => {
    if (loadFailureSig()?.phase === 'initial') return 'error';
    if (cardsSig().length > 0) return 'grid';
    return loadingSig() ? 'skeleton' : 'empty';
  });

  const showEndFooter = computed<boolean>(
    () =>
      cardsSig().length > 0 &&
      !hasMoreSig() &&
      !loadingSig() &&
      loadFailureSig()?.phase !== 'append',
  );

  const footerText = computed<string>(() => {
    if (cardsSig().length === 0) return '';
    if (loadFailureSig()?.phase === 'append') return '';
    if (loadingSig() && hasMoreSig()) return FEED_LOADING_MORE_TEXT;
    if (!hasMoreSig()) return FEED_END_FOOTER_TEXT;
    return '';
  });

  const hasEditorialNotes = computed<boolean>(() =>
    cardsSig().some((card) => card.editorialNote.trim().length > 0),
  );

  const contentTransitionKey = computed<string>(() => activeBoardSig());

  function sync(
    input: RankingProjection | null | undefined,
    nextFailure?: LoadFailure | null,
  ): void {
    const next = input ?? DEFAULT_RANKING_PROJECTION;
    const nextActiveBoard =
      typeof next.activeBoard === 'string' && next.activeBoard.trim().length > 0
        ? next.activeBoard.trim()
        : 'popular';
    const nextBoards = next.boards;
    const nextChartLabel = typeof next.chartLabel === 'string' ? next.chartLabel.trim() : '';
    const nextIsWeekly = Boolean(next.isWeekly) || nextActiveBoard === 'weekly';
    const nextWeeklyLoading = Boolean(next.weeklyLoading);
    const nextWeeklyIssues = next.weeklyIssues;
    const nextCards = next.cards;
    const nextLoading = Boolean(next.loading);
    const nextEmpty = Boolean(next.empty);
    const nextHasMore = Boolean(next.hasMore);
    const nextEmptyMessage = resolveRankingEmptyMessage(
      nextActiveBoard,
      typeof next.emptyMessage === 'string' ? next.emptyMessage : '',
    );
    const nextIssues = next.issues;
    const normalizedFailure = normalizeLoadFailure(nextFailure);
    const nextCoarse = Boolean(next.coarse);
    const nextInitialScrollY = sanitizeNonNegative(next.initialScrollY);
    const nextScrollResetToken = sanitizeCount(next.scrollResetToken);

    loadMoreInFlight = false;

    batch(() => {
      if (untrack(activeBoardSig) !== nextActiveBoard) activeBoardSig(nextActiveBoard);
      if (!sameArrayBy(untrack(boardsSig), nextBoards, sameTab)) {
        boardsSig(nextBoards.length === 0 ? EMPTY_TABS : nextBoards.slice());
      }
      if (untrack(chartLabelSig) !== nextChartLabel) chartLabelSig(nextChartLabel);
      if (untrack(isWeeklySig) !== nextIsWeekly) isWeeklySig(nextIsWeekly);
      if (untrack(weeklyLoadingSig) !== nextWeeklyLoading) weeklyLoadingSig(nextWeeklyLoading);
      if (!sameArrayBy(untrack(weeklyIssuesSig), nextWeeklyIssues, sameWeeklyOption)) {
        weeklyIssuesSig(
          nextWeeklyIssues.length === 0 ? EMPTY_WEEKLY_ISSUES : nextWeeklyIssues.slice(),
        );
      }
      if (!sameArrayBy(untrack(cardsSig), nextCards, sameCard)) {
        cardsSig(nextCards.length === 0 ? EMPTY_CARDS : nextCards.slice());
      }
      if (untrack(loadingSig) !== nextLoading) loadingSig(nextLoading);
      if (untrack(emptySig) !== nextEmpty) emptySig(nextEmpty);
      if (untrack(hasMoreSig) !== nextHasMore) hasMoreSig(nextHasMore);
      if (untrack(emptyMessageSig) !== nextEmptyMessage) emptyMessageSig(nextEmptyMessage);
      if (!sameArrayBy(untrack(issuesSig), nextIssues, sameIssue)) {
        issuesSig(nextIssues.length === 0 ? EMPTY_ISSUES : nextIssues.slice());
      }
      if (!sameLoadFailure(untrack(loadFailureSig), normalizedFailure)) {
        loadFailureSig(normalizedFailure);
      }
      if (untrack(coarseSig) !== nextCoarse) coarseSig(nextCoarse);
      if (untrack(initialScrollYSig) !== nextInitialScrollY) {
        initialScrollYSig(nextInitialScrollY);
      }
      if (untrack(scrollResetTokenSig) !== nextScrollResetToken) {
        scrollResetTokenSig(nextScrollResetToken);
      }
    });
  }

  function reset(): void {
    sync(DEFAULT_RANKING_PROJECTION, null);
  }

  function findCard(index: number): FeedCardProjection | undefined {
    const list = untrack(cardsSig);
    return list.find((card) => card.index === index);
  }

  function selectBoard(board: string): void {
    const target = board.trim();
    if (target.length === 0 || target === untrack(activeBoardSig)) {
      return;
    }
    const intent: FeedActionIntent = { kind: 'feedAction', op: 'selectBoard', board: target };
    emitIntent(intent);
  }

  function playChart(): void {
    if (untrack(playLabel) === null || !untrack(canPlayChart)) {
      return;
    }
    const intent: FeedActionIntent = { kind: 'feedAction', op: 'playChart' };
    emitIntent(intent);
  }

  function openWeeklyMenu(anchor?: AnchorBoxTuple): void {
    if (overlay === undefined || !untrack(isWeeklySig)) {
      return;
    }
    const issues = untrack(weeklyIssuesSig);
    if (issues.length === 0) {
      return;
    }
    const activeIndex = issues.findIndex((item) => item.active);
    const menuItems: MenuItemSpec[] = issues.map((issue) => ({
      key: issue.number,
      label: formatWeeklyIssueLabel(issue),
      selected: issue.active,
    }));
    overlay.openMenu({
      kind: 'select',
      items: menuItems,
      anchor: anchor !== undefined ? sanitizeAnchorTuple(anchor) : DEFAULT_MENU_ANCHOR,
      initialFocusIndex: activeIndex >= 0 ? activeIndex : 0,
      onSelect: (index) => {
        const picked = issues[index];
        if (picked !== undefined) {
          selectWeeklyIssue(picked.number, picked.name);
        }
      },
    });
  }

  function selectWeeklyIssue(weeklyNumber: number, weeklyName: string): void {
    if (!Number.isFinite(weeklyNumber) || weeklyNumber <= 0) {
      return;
    }
    const intent: FeedActionIntent = {
      kind: 'feedAction',
      op: 'selectWeeklyIssue',
      weeklyNumber: Math.floor(weeklyNumber),
      weeklyName,
    };
    emitIntent(intent);
  }

  function openVideo(index: number): void {
    const card = findCard(index);
    if (card === undefined) return;
    const intent: FeedActionIntent = { kind: 'feedAction', op: 'openVideo', index: card.index };
    emitIntent(intent);
  }

  function openAuthor(mid: string): void {
    const trimmed = mid.trim();
    if (trimmed.length === 0 || trimmed === '0') return;
    const intent: FeedActionIntent = { kind: 'feedAction', op: 'openAuthor', mid: trimmed };
    emitIntent(intent);
  }

  function openTileMenu(index: number, anchor: AnchorBoxTuple): void {
    const card = findCard(index);
    if (card === undefined || !card.canOpenMenu) return;
    openFeedCardMenu({
      overlay,
      target: {
        videoId: card.mediaKey,
        aid: card.aid,
        author: card.author,
        authorId: card.authorId,
      },
      queueVisible: readQueueVisible !== undefined ? Boolean(untrack(readQueueVisible)) : true,
      anchor: sanitizeAnchorTuple(anchor),
      emitIntent,
      onQueryFacts: (videoId) => emitIntent({ kind: 'feedAction', op: 'queryCardFacts', videoId }),
      onQueueNext: (videoId) => emitIntent({ kind: 'feedAction', op: 'queueNext', videoId }),
      onEnqueue: (videoId) => emitIntent({ kind: 'feedAction', op: 'enqueue', videoId }),
      onAddWatchLater: (videoId, aid) =>
        emitIntent({
          kind: 'feedAction',
          op: 'addWatchLater',
          videoId,
          ...(aid != null ? { aid } : {}),
        }),
      onRemoveWatchLater: (videoId, aid) =>
        emitIntent({
          kind: 'feedAction',
          op: 'removeWatchLater',
          videoId,
          ...(aid != null ? { aid } : {}),
        }),
      onOpenAuthor: openAuthor,
      onBlockAuthor: (videoId) => emitIntent({ kind: 'feedAction', op: 'blockAuthor', videoId }),
      onUnblockAuthor: (videoId) =>
        emitIntent({ kind: 'feedAction', op: 'unblockAuthor', videoId }),
    });
  }

  function loadMore(): void {
    if (
      loadMoreInFlight ||
      !untrack(hasMoreSig) ||
      untrack(loadingSig) ||
      untrack(loadFailureSig)?.phase === 'append' ||
      untrack(cardsSig).length === 0
    ) {
      return;
    }
    loadMoreInFlight = true;
    const intent: FeedActionIntent = { kind: 'feedAction', op: 'loadMore' };
    emitIntent(intent);
  }

  function refresh(): void {
    if (untrack(loadingSig)) return;
    const intent: FeedActionIntent = { kind: 'feedAction', op: 'refresh' };
    emitIntent(intent);
  }

  function retry(phase?: LoadFailurePhase): void {
    emitIntent({ kind: 'retry', ...(phase !== undefined ? { phase } : {}) });
  }

  if (initial !== undefined && initial !== null) {
    sync(initial, initialLoadFailure);
  } else if (initialLoadFailure !== undefined) {
    const normalized = normalizeLoadFailure(initialLoadFailure);
    if (!sameLoadFailure(untrack(loadFailureSig), normalized)) {
      loadFailureSig(normalized);
    }
  }

  return {
    kind: 'ranking',
    activeBoard,
    boards,
    chartLabel,
    queueVisible,
    playLabel,
    canPlayChart,
    isWeekly,
    weeklyLoading,
    weeklySelectedLabel,
    weeklySummaryMeta,
    weeklyIssues,
    summaryText,
    cards,
    loading,
    empty,
    hasMore,
    emptyMessage,
    issues,
    loadFailure,
    coarse,
    initialScrollY,
    scrollResetToken,
    mode,
    showEndFooter,
    footerText,
    hasEditorialNotes,
    contentTransitionKey,
    sync,
    reset,
    selectBoard,
    playChart,
    openWeeklyMenu,
    selectWeeklyIssue,
    openVideo,
    openAuthor,
    openTileMenu,
    loadMore,
    refresh,
    retry,
  };
}

// ---------------------------------------------------------------------------
// Fallback Projection Builders (used before host snapshot populates M3 fields)
// ---------------------------------------------------------------------------

export function buildFallbackHomeTabs(activeCategory: string): readonly FeedTabProjection[] {
  return DEFAULT_HOME_CATEGORIES.map(([id, label]) => ({
    id,
    label,
    active: id === activeCategory,
  }));
}

export function buildFallbackRankingBoards(activeBoard: string): readonly FeedTabProjection[] {
  return DEFAULT_RANKING_BOARDS.map(([id, label]) => ({
    id,
    label,
    active: id === activeBoard,
  }));
}
