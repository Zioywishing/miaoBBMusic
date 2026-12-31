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
import { DURATION, easeCurve } from '../../theme/motion';
import { NARROW_BREAKPOINT, WIDE_BREAKPOINT } from '../../theme/tokens';
import {
  clamp,
  clamp01,
  sameArrayBy,
  sanitizeCount,
  sanitizeNonNegative,
} from '../../utils/collections';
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

export const PULL_SLOP_DP = 12;
export const PULL_TRIGGER_DP = 120;
export const PULL_CANCEL_DP = 90;
export const PULL_OFFSET_SCALE = 0.45;
export const PULL_MAX_OFFSET_DP = 84;
export const PULL_PROGRESS_DENOM_DP = 54;
export const PULL_RETRACT_DURATION_MS = DURATION.micro;
export const PULL_RETRACT_SHIFT_Y = -18;
export const PULL_INDICATOR_SIZE = 40;
export const PULL_VISIBILITY_EPSILON = 0.001;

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
// Pull-to-Refresh State Machine (`docs/ui-guidelines.md` & `src/app/input.rs`)
// ---------------------------------------------------------------------------

export type PullToRefreshPhase = 'idle' | 'pulling' | 'retracting';

export interface PullToRefreshOptions {
  readonly enabled?: Accessor<boolean> | (() => boolean) | undefined;
  readonly reduced?: Accessor<boolean> | (() => boolean) | undefined;
  readonly getScrollOffsetY?: (() => number) | undefined;
  readonly isScrolling?: (() => boolean) | undefined;
  readonly isFetching?: (() => boolean) | undefined;
  readonly onRefresh?: (() => void) | undefined;
  readonly nowMs?: (() => number) | undefined;
}

export interface PullPointerDownContext {
  readonly scrollOffsetY?: number | undefined;
  readonly isScrolling?: boolean | undefined;
  readonly isFetching?: boolean | undefined;
  readonly edgeBlocked?: boolean | undefined;
  readonly nowMs?: number | undefined;
}

export interface PullPointerMoveContext {
  readonly scrollOffsetY?: number | undefined;
  readonly nowMs?: number | undefined;
}

export interface PullPointerMoveResult {
  readonly consumed: boolean;
  readonly listScrollDeltaY: number;
  readonly armed: boolean;
  readonly visible: boolean;
}

export interface PullPointerUpContext {
  readonly scrollOffsetY?: number | undefined;
  readonly isFetching?: boolean | undefined;
  readonly nowMs?: number | undefined;
}

export interface PullToRefreshSnapshot {
  readonly phase: PullToRefreshPhase;
  readonly active: boolean;
  readonly retracting: boolean;
  readonly visible: boolean;
  readonly armed: boolean;
  readonly dy: number;
  readonly offset: number;
  readonly progress: number;
  readonly visibility: number;
  readonly retractDy: number;
  readonly scale: number;
  readonly angleDeg: number;
}

export interface PullToRefreshController {
  readonly phase: Accessor<PullToRefreshPhase>;
  readonly active: Accessor<boolean>;
  readonly retracting: Accessor<boolean>;
  readonly visible: Accessor<boolean>;
  readonly armed: Accessor<boolean>;
  readonly dy: Accessor<number>;
  readonly offset: Accessor<number>;
  readonly progress: Accessor<number>;
  readonly visibility: Accessor<number>;
  readonly retractDy: Accessor<number>;
  readonly scale: Accessor<number>;
  readonly angleDeg: Accessor<number>;
  readonly snapshot: Accessor<PullToRefreshSnapshot>;
  setScrollState(offsetY: number, scrolling?: boolean): void;
  onPointerDown(y: number, ctx?: PullPointerDownContext): boolean;
  onPointerMove(y: number, ctx?: PullPointerMoveContext): PullPointerMoveResult;
  onPointerUp(y?: number, ctx?: PullPointerUpContext): boolean;
  onPointerCancel(nowMs?: number): void;
  step(nowMs: number): boolean;
  reset(): void;
}

function clampUnit(value: number): number {
  if (!Number.isFinite(value)) return 0;
  return clamp01(value);
}

function defaultNowMs(): number {
  return typeof performance !== 'undefined' && typeof performance.now === 'function'
    ? performance.now()
    : Date.now();
}

export function createPullToRefresh(options: PullToRefreshOptions = {}): PullToRefreshController {
  const phaseSig = signal<PullToRefreshPhase>('idle');
  const armedSig = signal(false);
  const dySig = signal(0);
  const offsetSig = signal(0);
  const progressSig = signal(0);
  const visibilitySig = signal(0);
  const retractDySig = signal(0);

  let startY = 0;
  let lastY = 0;
  let retractStartMs: number | null = null;
  let retractFromVisibility = 0;
  let fallbackScrollOffsetY = 0;
  let fallbackIsScrolling = false;

  const readNow = (explicit?: number): number => {
    if (explicit !== undefined && Number.isFinite(explicit)) return explicit;
    const supplied = options.nowMs?.();
    if (supplied !== undefined && Number.isFinite(supplied)) return supplied;
    return defaultNowMs();
  };

  const readEnabled = (): boolean =>
    options.enabled !== undefined ? Boolean(options.enabled()) : true;
  const readReduced = (): boolean =>
    options.reduced !== undefined ? Boolean(options.reduced()) : false;
  const readScrollOffsetY = (explicit?: number): number => {
    if (explicit !== undefined && Number.isFinite(explicit)) return explicit;
    const supplied = options.getScrollOffsetY?.();
    if (supplied !== undefined && Number.isFinite(supplied)) return supplied;
    return fallbackScrollOffsetY;
  };
  const readIsScrolling = (explicit?: boolean): boolean => {
    if (explicit !== undefined) return explicit;
    const supplied = options.isScrolling?.();
    if (supplied !== undefined) return Boolean(supplied);
    return fallbackIsScrolling;
  };
  const readIsFetching = (explicit?: boolean): boolean => {
    if (explicit !== undefined) return explicit;
    const supplied = options.isFetching?.();
    if (supplied !== undefined) return Boolean(supplied);
    return false;
  };

  const phase: Accessor<PullToRefreshPhase> = () => phaseSig();
  const active = computed<boolean>(() => phaseSig() === 'pulling');
  const retracting = computed<boolean>(() => phaseSig() === 'retracting');
  const armed: Accessor<boolean> = () => armedSig();
  const dy: Accessor<number> = () => dySig();
  const offset: Accessor<number> = () => offsetSig();
  const progress: Accessor<number> = () => progressSig();
  const visibility: Accessor<number> = () => visibilitySig();
  const visible = computed<boolean>(() => visibilitySig() > PULL_VISIBILITY_EPSILON);
  const retractDy: Accessor<number> = () => retractDySig();
  const scale = computed<number>(() => {
    const v = visibilitySig();
    return 0.72 + 0.28 * clampUnit(v);
  });
  const angleDeg = computed<number>(() => clampUnit(progressSig()) * 300);

  const snapshot = computed<PullToRefreshSnapshot>(() => ({
    phase: phaseSig(),
    active: active(),
    retracting: retracting(),
    visible: visible(),
    armed: armedSig(),
    dy: dySig(),
    offset: offsetSig(),
    progress: progressSig(),
    visibility: visibilitySig(),
    retractDy: retractDySig(),
    scale: scale(),
    angleDeg: angleDeg(),
  }));

  function settleIdle(): void {
    retractStartMs = null;
    retractFromVisibility = 0;
    batch(() => {
      if (untrack(phaseSig) !== 'idle') phaseSig('idle');
      if (untrack(armedSig)) armedSig(false);
      if (untrack(dySig) !== 0) dySig(0);
      if (untrack(offsetSig) !== 0) offsetSig(0);
      if (untrack(progressSig) !== 0) progressSig(0);
      if (untrack(visibilitySig) !== 0) visibilitySig(0);
      if (untrack(retractDySig) !== 0) retractDySig(0);
    });
  }

  function beginRetract(nowMs?: number): void {
    const currentVis = untrack(visibilitySig);
    if (readReduced() || currentVis <= PULL_VISIBILITY_EPSILON) {
      settleIdle();
      return;
    }
    retractStartMs = readNow(nowMs);
    retractFromVisibility = currentVis;
    batch(() => {
      phaseSig('retracting');
      armedSig(false);
      dySig(0);
      retractDySig(PULL_RETRACT_SHIFT_Y * (1 - currentVis));
    });
  }

  function setScrollState(offsetY: number, scrolling?: boolean): void {
    fallbackScrollOffsetY = sanitizeNonNegative(offsetY);
    if (scrolling !== undefined) {
      fallbackIsScrolling = scrolling;
    }
    if (fallbackScrollOffsetY > 0 && untrack(phaseSig) === 'pulling') {
      beginRetract();
    }
  }

  function onPointerDown(y: number, ctx?: PullPointerDownContext): boolean {
    if (!Number.isFinite(y)) return false;
    lastY = y;
    const scrollOffsetY = readScrollOffsetY(ctx?.scrollOffsetY);
    const scrolling = readIsScrolling(ctx?.isScrolling);
    const fetching = readIsFetching(ctx?.isFetching);
    const edgeBlocked = ctx?.edgeBlocked === true;

    if (!readEnabled() || fetching || edgeBlocked || scrollOffsetY > 0 || scrolling) {
      return false;
    }

    startY = y;
    retractStartMs = null;
    retractFromVisibility = 0;
    batch(() => {
      phaseSig('pulling');
      armedSig(false);
      dySig(0);
      offsetSig(0);
      progressSig(0);
      visibilitySig(0);
      retractDySig(0);
    });
    return true;
  }

  function onPointerMove(y: number, ctx?: PullPointerMoveContext): PullPointerMoveResult {
    const safeY = Number.isFinite(y) ? y : lastY;
    const prevY = lastY;
    lastY = safeY;
    const delta = prevY - safeY;

    if (untrack(phaseSig) !== 'pulling') {
      return {
        consumed: false,
        listScrollDeltaY: delta,
        armed: false,
        visible: untrack(visible),
      };
    }

    const scrollOffsetY = readScrollOffsetY(ctx?.scrollOffsetY);
    const atTop = scrollOffsetY <= 0;
    const currentDy = safeY - startY;

    if (atTop && currentDy > 0) {
      const prevArmed = untrack(armedSig);
      const nextArmed = currentDy >= PULL_TRIGGER_DP || (prevArmed && currentDy > PULL_CANCEL_DP);
      const rawOffset = clamp(
        (currentDy - PULL_SLOP_DP) * PULL_OFFSET_SCALE,
        0,
        PULL_MAX_OFFSET_DP,
      );
      const nextProgress = clampUnit(rawOffset / PULL_PROGRESS_DENOM_DP);
      const nextVisibility = rawOffset > 0 ? clampUnit(nextProgress * 3) : 0;

      batch(() => {
        dySig(currentDy);
        armedSig(nextArmed);
        offsetSig(rawOffset);
        progressSig(nextProgress);
        visibilitySig(nextVisibility);
        retractDySig(0);
      });

      return {
        consumed: true,
        listScrollDeltaY: 0,
        armed: nextArmed,
        visible: nextVisibility > PULL_VISIBILITY_EPSILON,
      };
    }

    // Pushed back past touch start (`dy <= 0`) or list moved off top: release pull and
    // hand remaining motion directly back to list scroll physics.
    beginRetract(ctx?.nowMs);
    return {
      consumed: false,
      listScrollDeltaY: atTop ? Math.min(delta, -currentDy) : delta,
      armed: false,
      visible: untrack(visible),
    };
  }

  function onPointerUp(y?: number, ctx?: PullPointerUpContext): boolean {
    if (untrack(phaseSig) !== 'pulling') {
      return false;
    }

    const finalY = y !== undefined && Number.isFinite(y) ? y : lastY;
    lastY = finalY;
    const finalDy = finalY - startY;
    const scrollOffsetY = readScrollOffsetY(ctx?.scrollOffsetY);
    const fetching = readIsFetching(ctx?.isFetching);
    const wasArmed = untrack(armedSig);

    const shouldRefresh = wasArmed && scrollOffsetY <= 0 && finalDy > PULL_CANCEL_DP && !fetching;

    beginRetract(ctx?.nowMs);

    if (shouldRefresh) {
      options.onRefresh?.();
    }
    return shouldRefresh;
  }

  function onPointerCancel(nowMs?: number): void {
    if (untrack(phaseSig) !== 'pulling') {
      return;
    }
    beginRetract(nowMs);
  }

  function step(nowMs: number): boolean {
    if (untrack(phaseSig) !== 'retracting') {
      return false;
    }
    if (readReduced() || retractStartMs === null) {
      settleIdle();
      return false;
    }
    const elapsed = Math.max(0, nowMs - retractStartMs);
    if (elapsed >= PULL_RETRACT_DURATION_MS) {
      settleIdle();
      return false;
    }
    const t = easeCurve(elapsed / PULL_RETRACT_DURATION_MS);
    const nextVis = retractFromVisibility * (1 - t);
    if (nextVis <= PULL_VISIBILITY_EPSILON) {
      settleIdle();
      return false;
    }
    const nextRetractDy = PULL_RETRACT_SHIFT_Y * (1 - nextVis);
    batch(() => {
      visibilitySig(nextVis);
      retractDySig(nextRetractDy);
    });
    return true;
  }

  function reset(): void {
    settleIdle();
  }

  return {
    phase,
    active,
    retracting,
    visible,
    armed,
    dy,
    offset,
    progress,
    visibility,
    retractDy,
    scale,
    angleDeg,
    snapshot,
    setScrollState,
    onPointerDown,
    onPointerMove,
    onPointerUp,
    onPointerCancel,
    step,
    reset,
  };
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
