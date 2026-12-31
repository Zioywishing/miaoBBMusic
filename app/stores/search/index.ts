import { batch, computed, signal, untrack, type Accessor } from '@lim/signals-runtime';
import {
  normalizeLoadFailure,
  sameLoadFailure,
  type LoadFailure,
  type LoadFailurePhase,
} from '../../contracts/loadFailure';
import type {
  FeedCardProjection,
  M3LoadIssue,
  M3PageFrame,
  SearchDirectJumpProjection,
  SearchFilterKey,
  SearchFilterOptionProjection,
  SearchFilterRowProjection,
  SearchHotItemProjection,
  SearchLinkFallbackProjection,
  SearchLiveItemProjection,
  SearchPgcItemProjection,
  SearchProjection,
  SearchTabId,
  SearchTabProjection,
  SearchUserItemProjection,
} from '../../contracts/m3';
import {
  UI_INTENT_LIMITS,
  clampUnicodeChars,
  emitUiIntent,
  isUiIntentEmitResult,
  type AnchorBoxTuple,
  type UiIntentEmitter,
} from '../../native/uiIntents';
import { DURATION } from '../../theme/motion';

export type {
  FeedCardProjection,
  LoadFailure,
  LoadFailurePhase,
  M3LoadIssue,
  M3PageFrame,
  SearchDirectJumpProjection,
  SearchFilterKey,
  SearchFilterOptionProjection,
  SearchFilterRowProjection,
  SearchHotItemProjection,
  SearchLinkFallbackProjection,
  SearchLiveItemProjection,
  SearchPgcItemProjection,
  SearchProjection,
  SearchTabId,
  SearchTabProjection,
  SearchUserItemProjection,
};

export const SEARCH_FILTER_DISCLOSURE_DURATION_MS = DURATION.standard;
export const SEARCH_FILTER_DISCLOSURE_OFFSET_Y = -6;
export const SEARCH_IDLE_MIN_REMAINING_HEIGHT = 344;
export const SEARCH_IDLE_TOP_RATIO = 0.24;

export interface SearchFilterDisclosureState {
  readonly open: boolean;
  readonly durationMs: number;
  readonly fromOffsetY: number;
  readonly toOffsetY: number;
  readonly fromOpacity: number;
  readonly toOpacity: number;
}

export const DEFAULT_SEARCH_TABS: readonly SearchTabProjection[] = Object.freeze([
  Object.freeze({ id: 'video', label: '视频', active: true }),
  Object.freeze({ id: 'bangumi', label: '番剧', active: false }),
  Object.freeze({ id: 'ft', label: '影视', active: false }),
  Object.freeze({ id: 'live', label: '直播', active: false }),
  Object.freeze({ id: 'user', label: 'UP 主', active: false }),
]);

const EMPTY_FILTER_ROWS: readonly SearchFilterRowProjection[] = Object.freeze([]);
const EMPTY_STRINGS: readonly string[] = Object.freeze([]);
const EMPTY_HOT: readonly SearchHotItemProjection[] = Object.freeze([]);
const EMPTY_ISSUES: readonly M3LoadIssue[] = Object.freeze([]);
const EMPTY_VIDEOS: readonly FeedCardProjection[] = Object.freeze([]);
const EMPTY_USERS: readonly SearchUserItemProjection[] = Object.freeze([]);
const EMPTY_PGC: readonly SearchPgcItemProjection[] = Object.freeze([]);
const EMPTY_LIVE: readonly SearchLiveItemProjection[] = Object.freeze([]);
const EMPTY_OPTIMISTIC_FOLLOW: ReadonlyMap<string, boolean> = new Map();

export const DEFAULT_SEARCH_PROJECTION: SearchProjection = Object.freeze({
  idle: true,
  linkPage: false,
  fallback: false,
  discovery: true,
  query: '',
  draft: '',
  editing: false,
  composing: false,
  activeTab: 'video',
  tabs: DEFAULT_SEARCH_TABS,
  filtersOpen: false,
  hasActiveFilters: false,
  filterRows: EMPTY_FILTER_ROWS,
  resetLabel: '重置筛选',
  resetEmptyLabel: '重置筛选条件',
  statusText: '',
  emptyText: '没有找到相关视频',
  loading: false,
  pending: false,
  hasMore: false,
  historyEnabled: true,
  showDiscovery: true,
  history: EMPTY_STRINGS,
  hot: EMPTY_HOT,
  suggestions: EMPTY_STRINGS,
  activeSuggestion: null,
  showSuggestions: false,
  directJump: null,
  linkFallback: null,
  issues: EMPTY_ISSUES,
  videos: EMPTY_VIDEOS,
  users: EMPTY_USERS,
  pgc: EMPTY_PGC,
  live: EMPTY_LIVE,
  imeHeight: 0,
  coarse: false,
  initialScrollY: 0,
});

export interface SearchStore {
  readonly idle: Accessor<boolean>;
  readonly linkPage: Accessor<boolean>;
  readonly fallback: Accessor<boolean>;
  readonly discovery: Accessor<boolean>;
  readonly query: Accessor<string>;
  readonly draft: Accessor<string>;
  readonly editing: Accessor<boolean>;
  readonly composing: Accessor<boolean>;
  readonly activeTab: Accessor<SearchTabId>;
  readonly tabs: Accessor<readonly SearchTabProjection[]>;
  readonly filtersOpen: Accessor<boolean>;
  readonly filterDisclosure: Accessor<SearchFilterDisclosureState>;
  readonly hasFilters: Accessor<boolean>;
  readonly hasActiveFilters: Accessor<boolean>;
  readonly filterRows: Accessor<readonly SearchFilterRowProjection[]>;
  readonly resetLabel: Accessor<string>;
  readonly resetEmptyLabel: Accessor<string>;
  readonly statusText: Accessor<string>;
  readonly emptyText: Accessor<string>;
  readonly loading: Accessor<boolean>;
  readonly pending: Accessor<boolean>;
  readonly hasMore: Accessor<boolean>;
  readonly historyEnabled: Accessor<boolean>;
  readonly showDiscovery: Accessor<boolean>;
  readonly history: Accessor<readonly string[]>;
  readonly hot: Accessor<readonly SearchHotItemProjection[]>;
  readonly suggestions: Accessor<readonly string[]>;
  readonly activeSuggestion: Accessor<number | null>;
  readonly showSuggestions: Accessor<boolean>;
  readonly showHistory: Accessor<boolean>;
  readonly showHot: Accessor<boolean>;
  readonly showSubmitButton: Accessor<boolean>;
  readonly directJump: Accessor<SearchDirectJumpProjection | null>;
  readonly linkFallback: Accessor<SearchLinkFallbackProjection | null>;
  readonly issues: Accessor<readonly M3LoadIssue[]>;
  readonly loadFailure: Accessor<LoadFailure | null>;
  readonly videos: Accessor<readonly FeedCardProjection[]>;
  readonly users: Accessor<readonly SearchUserItemProjection[]>;
  readonly pgc: Accessor<readonly SearchPgcItemProjection[]>;
  readonly live: Accessor<readonly SearchLiveItemProjection[]>;
  readonly imeHeight: Accessor<number>;
  readonly coarse: Accessor<boolean>;
  readonly initialScrollY: Accessor<number>;
  readonly currentResultCount: Accessor<number>;
  readonly hasResults: Accessor<boolean>;
  readonly showStatusRow: Accessor<boolean>;
  readonly isEmpty: Accessor<boolean>;
  readonly showEndFooter: Accessor<boolean>;
  readonly optimisticFollowCount: Accessor<number>;

  sync(input: SearchProjection | null | undefined, loadFailure?: LoadFailure | null): void;
  editDraft(text: string): void;
  focus(): void;
  blur(): void;
  cancel(): void;
  submit(): void;
  clearInput(): void;
  selectTab(tab: SearchTabId): void;
  toggleFilters(open?: boolean): void;
  applyFilter(key: SearchFilterKey, value: string | number): void;
  resetFilters(): void;
  selectKeyword(keyword: string): void;
  removeHistory(keyword: string): void;
  clearHistory(): void;
  dismissSuggestions(): void;
  openDirectJump(): void;
  editLinkQuery(): void;
  searchAsKeyword(): void;
  openResult(index: number): void;
  openResultAuthor(mid: string): void;
  openResultMenu(index: number, anchor: AnchorBoxTuple): void;
  toggleFollowUser(index: number, mid: string, follow?: boolean): void;
  loadMore(): void;
  retry(phase?: LoadFailurePhase): void;
}

/**
 * Computes the idle vertical offset above the centered search bar.
 * Matches `src/search_ui.rs::idle_padding`:
 * `clamp(viewportHeight * 0.24 - topInset, 0, max(0, viewportHeight - topInset - 344))`.
 *
 * When a soft keyboard is shown (`imeHeight > 0`), the host shrinks `viewportHeight` by the IME
 * inset so this formula smoothly raises the search bar clear of the keyboard.
 */
export function computeSearchIdlePadding(viewportHeight: number, topInset: number): number {
  const height = Number.isFinite(viewportHeight) ? Math.max(0, viewportHeight) : 0;
  const top = Number.isFinite(topInset) ? Math.max(0, topInset) : 0;
  const maxPadding = Math.max(0, height - top - SEARCH_IDLE_MIN_REMAINING_HEIGHT);
  const desired = height * SEARCH_IDLE_TOP_RATIO - top;
  if (desired <= 0) return 0;
  if (desired >= maxPadding) return maxPadding;
  return desired;
}

export function normalizeSearchTab(raw: unknown): SearchTabId {
  switch (raw) {
    case 'video':
    case 'bangumi':
    case 'ft':
    case 'live':
    case 'user':
      return raw;
    case 'users':
      return 'user';
    default:
      return 'video';
  }
}

function sanitizeNonNegative(value: number | undefined): number {
  if (typeof value !== 'number' || !Number.isFinite(value) || value <= 0) {
    return 0;
  }
  return value;
}

function normalizeTabs(
  raw: readonly SearchTabProjection[] | undefined,
  activeTab: SearchTabId,
): readonly SearchTabProjection[] {
  if (!raw || raw.length === 0) {
    return DEFAULT_SEARCH_TABS.map((tab) => ({
      ...tab,
      active: tab.id === activeTab,
    }));
  }
  return raw.map((tab) => {
    const id = normalizeSearchTab(tab.id);
    return {
      id,
      label: tab.label,
      active: id === activeTab,
    };
  });
}

function sameStringList(a: readonly string[], b: readonly string[]): boolean {
  if (a === b) return true;
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i++) {
    if (a[i] !== b[i]) return false;
  }
  return true;
}

function sameTabs(a: readonly SearchTabProjection[], b: readonly SearchTabProjection[]): boolean {
  if (a === b) return true;
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i++) {
    const left = a[i];
    const right = b[i];
    if (
      left === undefined ||
      right === undefined ||
      left.id !== right.id ||
      left.label !== right.label ||
      left.active !== right.active
    ) {
      return false;
    }
  }
  return true;
}

function sameFilterOption(
  a: SearchFilterOptionProjection,
  b: SearchFilterOptionProjection,
): boolean {
  return (
    a.value === b.value && a.label === b.label && a.active === b.active && a.visible === b.visible
  );
}

function sameFilterRows(
  a: readonly SearchFilterRowProjection[],
  b: readonly SearchFilterRowProjection[],
): boolean {
  if (a === b) return true;
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i++) {
    const left = a[i];
    const right = b[i];
    if (
      left === undefined ||
      right === undefined ||
      left.rail !== right.rail ||
      left.key !== right.key ||
      left.label !== right.label ||
      left.options.length !== right.options.length
    ) {
      return false;
    }
    for (let j = 0; j < left.options.length; j++) {
      const lo = left.options[j];
      const ro = right.options[j];
      if (lo === undefined || ro === undefined || !sameFilterOption(lo, ro)) {
        return false;
      }
    }
  }
  return true;
}

function sameHotList(
  a: readonly SearchHotItemProjection[],
  b: readonly SearchHotItemProjection[],
): boolean {
  if (a === b) return true;
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i++) {
    const left = a[i];
    const right = b[i];
    if (
      left === undefined ||
      right === undefined ||
      left.rank !== right.rank ||
      left.keyword !== right.keyword ||
      left.showName !== right.showName
    ) {
      return false;
    }
  }
  return true;
}

function sameDirectJump(
  a: SearchDirectJumpProjection | null,
  b: SearchDirectJumpProjection | null,
): boolean {
  if (a === b) return true;
  if (a === null || b === null) return false;
  return (
    a.kind === b.kind &&
    a.label === b.label &&
    a.hint === b.hint &&
    a.busy === b.busy &&
    a.error === b.error &&
    a.direct === b.direct
  );
}

function sameLinkFallback(
  a: SearchLinkFallbackProjection | null,
  b: SearchLinkFallbackProjection | null,
): boolean {
  if (a === b) return true;
  if (a === null || b === null) return false;
  return (
    a.query === b.query &&
    a.resolvedTitle === b.resolvedTitle &&
    a.canOpenTarget === b.canOpenTarget &&
    a.editLabel === b.editLabel &&
    a.keywordLabel === b.keywordLabel
  );
}

function sameIssues(a: readonly M3LoadIssue[], b: readonly M3LoadIssue[]): boolean {
  if (a === b) return true;
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i++) {
    const left = a[i];
    const right = b[i];
    if (
      left === undefined ||
      right === undefined ||
      left.label !== right.label ||
      left.detail !== right.detail
    ) {
      return false;
    }
  }
  return true;
}

function sameVideos(a: readonly FeedCardProjection[], b: readonly FeedCardProjection[]): boolean {
  if (a === b) return true;
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i++) {
    const left = a[i];
    const right = b[i];
    if (
      left === undefined ||
      right === undefined ||
      left.index !== right.index ||
      left.mediaKey !== right.mediaKey ||
      left.coverAsset !== right.coverAsset ||
      left.title !== right.title ||
      left.author !== right.author ||
      left.authorId !== right.authorId ||
      left.playCount !== right.playCount ||
      left.durationText !== right.durationText ||
      left.durationMs !== right.durationMs ||
      left.publishTs !== right.publishTs ||
      left.progress !== right.progress ||
      left.editorialNote !== right.editorialNote ||
      left.rank !== right.rank ||
      left.canOpenMenu !== right.canOpenMenu
    ) {
      return false;
    }
  }
  return true;
}

function sameUsers(
  a: readonly SearchUserItemProjection[],
  b: readonly SearchUserItemProjection[],
): boolean {
  if (a === b) return true;
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i++) {
    const left = a[i];
    const right = b[i];
    if (
      left === undefined ||
      right === undefined ||
      left.index !== right.index ||
      left.mid !== right.mid ||
      left.name !== right.name ||
      left.avatarAsset !== right.avatarAsset ||
      left.bio !== right.bio ||
      left.fansText !== right.fansText ||
      left.videosText !== right.videosText ||
      left.isLive !== right.isLive ||
      left.following !== right.following ||
      left.followPending !== right.followPending ||
      left.followLabel !== right.followLabel
    ) {
      return false;
    }
  }
  return true;
}

function samePgc(
  a: readonly SearchPgcItemProjection[],
  b: readonly SearchPgcItemProjection[],
): boolean {
  if (a === b) return true;
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i++) {
    const left = a[i];
    const right = b[i];
    if (
      left === undefined ||
      right === undefined ||
      left.index !== right.index ||
      left.seasonId !== right.seasonId ||
      left.mediaKey !== right.mediaKey ||
      left.title !== right.title ||
      left.coverAsset !== right.coverAsset ||
      left.score !== right.score ||
      left.meta !== right.meta ||
      left.indexShow !== right.indexShow ||
      left.badge !== right.badge ||
      left.desc !== right.desc
    ) {
      return false;
    }
  }
  return true;
}

function sameLive(
  a: readonly SearchLiveItemProjection[],
  b: readonly SearchLiveItemProjection[],
): boolean {
  if (a === b) return true;
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i++) {
    const left = a[i];
    const right = b[i];
    if (
      left === undefined ||
      right === undefined ||
      left.index !== right.index ||
      left.roomId !== right.roomId ||
      left.uid !== right.uid ||
      left.title !== right.title ||
      left.coverAsset !== right.coverAsset ||
      left.avatarAsset !== right.avatarAsset ||
      left.uname !== right.uname ||
      left.isLive !== right.isLive ||
      left.onlineText !== right.onlineText ||
      left.cateName !== right.cateName
    ) {
      return false;
    }
  }
  return true;
}

function reconcileOptimisticFollow(
  overrides: ReadonlyMap<string, boolean>,
  incomingUsers: readonly SearchUserItemProjection[],
): ReadonlyMap<string, boolean> {
  if (overrides.size === 0) return EMPTY_OPTIMISTIC_FOLLOW;
  if (incomingUsers.length === 0) return EMPTY_OPTIMISTIC_FOLLOW;

  const byMid = new Map<string, SearchUserItemProjection>();
  for (let i = 0; i < incomingUsers.length; i++) {
    const u = incomingUsers[i]!;
    byMid.set(u.mid, u);
  }

  let kept: Map<string, boolean> | null = null;
  for (const [mid, desired] of overrides.entries()) {
    const serverUser = byMid.get(mid);
    // Keep optimistic override only while the server still marks the follow write as in-flight;
    // once `followPending` clears (success or rollback), reconcile to the authoritative server state.
    if (serverUser !== undefined && serverUser.followPending) {
      if (kept === null) kept = new Map();
      kept.set(mid, desired);
    }
  }
  return kept ?? EMPTY_OPTIMISTIC_FOLLOW;
}

function applyOptimisticFollow(
  raw: readonly SearchUserItemProjection[],
  overrides: ReadonlyMap<string, boolean>,
): readonly SearchUserItemProjection[] {
  if (overrides.size === 0 || raw.length === 0) return raw;
  let changed = false;
  const next = raw.map((user) => {
    const override = overrides.get(user.mid);
    if (override === undefined || override === user.following) {
      return user;
    }
    changed = true;
    return {
      ...user,
      following: override,
      followLabel: override ? '已关注' : '关注',
    };
  });
  return changed ? next : raw;
}

export function createSearchStore(
  initial?: SearchProjection | null,
  emitIntent: UiIntentEmitter = emitUiIntent,
  initialLoadFailure?: LoadFailure | null,
): SearchStore {
  const rawIdle = signal<boolean>(DEFAULT_SEARCH_PROJECTION.idle);
  const rawLinkPage = signal<boolean>(DEFAULT_SEARCH_PROJECTION.linkPage);
  const rawFallback = signal<boolean>(DEFAULT_SEARCH_PROJECTION.fallback);
  const rawDiscovery = signal<boolean>(DEFAULT_SEARCH_PROJECTION.discovery);
  const rawQuery = signal<string>(DEFAULT_SEARCH_PROJECTION.query);
  const rawDraft = signal<string>(DEFAULT_SEARCH_PROJECTION.draft);
  const draftOverride = signal<string | null>(null);
  const rawEditing = signal<boolean>(DEFAULT_SEARCH_PROJECTION.editing);
  const editingOverride = signal<boolean | null>(null);
  const rawComposing = signal<boolean>(DEFAULT_SEARCH_PROJECTION.composing);
  const rawActiveTab = signal<SearchTabId>(DEFAULT_SEARCH_PROJECTION.activeTab);
  const rawTabs = signal<readonly SearchTabProjection[]>(DEFAULT_SEARCH_TABS);
  const rawFiltersOpen = signal<boolean>(DEFAULT_SEARCH_PROJECTION.filtersOpen);
  const filtersOpenOverride = signal<boolean | null>(null);
  const rawHasActiveFilters = signal<boolean>(DEFAULT_SEARCH_PROJECTION.hasActiveFilters);
  const rawFilterRows = signal<readonly SearchFilterRowProjection[]>(EMPTY_FILTER_ROWS);
  const rawResetLabel = signal<string>(DEFAULT_SEARCH_PROJECTION.resetLabel);
  const rawResetEmptyLabel = signal<string>(DEFAULT_SEARCH_PROJECTION.resetEmptyLabel);
  const rawStatusText = signal<string>(DEFAULT_SEARCH_PROJECTION.statusText);
  const rawEmptyText = signal<string>(DEFAULT_SEARCH_PROJECTION.emptyText);
  const rawLoading = signal<boolean>(DEFAULT_SEARCH_PROJECTION.loading);
  const rawPending = signal<boolean>(DEFAULT_SEARCH_PROJECTION.pending);
  const rawHasMore = signal<boolean>(DEFAULT_SEARCH_PROJECTION.hasMore);
  const rawHistoryEnabled = signal<boolean>(DEFAULT_SEARCH_PROJECTION.historyEnabled);
  const rawShowDiscovery = signal<boolean>(DEFAULT_SEARCH_PROJECTION.showDiscovery);
  const rawHistory = signal<readonly string[]>(EMPTY_STRINGS);
  const rawHot = signal<readonly SearchHotItemProjection[]>(EMPTY_HOT);
  const rawSuggestions = signal<readonly string[]>(EMPTY_STRINGS);
  const rawActiveSuggestion = signal<number | null>(null);
  const rawShowSuggestions = signal<boolean>(DEFAULT_SEARCH_PROJECTION.showSuggestions);
  const suggestionsDismissed = signal<boolean>(false);
  const rawDirectJump = signal<SearchDirectJumpProjection | null>(null);
  const rawLinkFallback = signal<SearchLinkFallbackProjection | null>(null);
  const rawIssues = signal<readonly M3LoadIssue[]>(EMPTY_ISSUES);
  const rawLoadFailure = signal<LoadFailure | null>(null);
  const rawVideos = signal<readonly FeedCardProjection[]>(EMPTY_VIDEOS);
  const rawUsers = signal<readonly SearchUserItemProjection[]>(EMPTY_USERS);
  const rawPgc = signal<readonly SearchPgcItemProjection[]>(EMPTY_PGC);
  const rawLive = signal<readonly SearchLiveItemProjection[]>(EMPTY_LIVE);
  const rawImeHeight = signal<number>(0);
  const rawCoarse = signal<boolean>(false);
  const rawInitialScrollY = signal<number>(0);
  const optimisticFollow = signal<ReadonlyMap<string, boolean>>(EMPTY_OPTIMISTIC_FOLLOW);

  let loadMoreInFlight = false;

  const idle = computed<boolean>(() => rawIdle());
  const linkPage = computed<boolean>(() => rawLinkPage());
  const fallback = computed<boolean>(() => rawFallback());
  const discovery = computed<boolean>(() => rawDiscovery());
  const query = computed<string>(() => rawQuery());
  const draft = computed<string>(() => draftOverride() ?? rawDraft());
  const editing = computed<boolean>(() => editingOverride() ?? rawEditing());
  const composing = computed<boolean>(() => rawComposing());
  const activeTab = computed<SearchTabId>(() => rawActiveTab());
  const tabs = computed<readonly SearchTabProjection[]>(() => rawTabs());
  const filterRows = computed<readonly SearchFilterRowProjection[]>(() => rawFilterRows());
  const hasFilters = computed<boolean>(() => filterRows().length > 0);
  const filtersOpen = computed<boolean>(() => {
    if (!hasFilters()) return false;
    return filtersOpenOverride() ?? rawFiltersOpen();
  });
  const filterDisclosure = computed<SearchFilterDisclosureState>(() => {
    const open = filtersOpen();
    return {
      open,
      durationMs: SEARCH_FILTER_DISCLOSURE_DURATION_MS,
      fromOffsetY: open ? SEARCH_FILTER_DISCLOSURE_OFFSET_Y : 0,
      toOffsetY: open ? 0 : SEARCH_FILTER_DISCLOSURE_OFFSET_Y,
      fromOpacity: open ? 0 : 1,
      toOpacity: open ? 1 : 0,
    };
  });
  const hasActiveFilters = computed<boolean>(() => rawHasActiveFilters());
  const resetLabel = computed<string>(() => rawResetLabel() || '重置筛选');
  const resetEmptyLabel = computed<string>(() => rawResetEmptyLabel() || '重置筛选条件');
  const statusText = computed<string>(() => rawStatusText());
  const emptyText = computed<string>(() => rawEmptyText());
  const loading = computed<boolean>(() => rawLoading());
  const pending = computed<boolean>(() => rawPending());
  const hasMore = computed<boolean>(() => rawHasMore());
  const historyEnabled = computed<boolean>(() => rawHistoryEnabled());
  const showDiscovery = computed<boolean>(() => rawShowDiscovery());
  const history = computed<readonly string[]>(() => rawHistory());
  const hot = computed<readonly SearchHotItemProjection[]>(() => rawHot());
  const suggestions = computed<readonly string[]>(() => rawSuggestions());
  const activeSuggestion = computed<number | null>(() => rawActiveSuggestion());
  const directJump = computed<SearchDirectJumpProjection | null>(() => rawDirectJump());
  const linkFallback = computed<SearchLinkFallbackProjection | null>(() => rawLinkFallback());
  const issues = computed<readonly M3LoadIssue[]>(() => rawIssues());
  const loadFailure = computed<LoadFailure | null>(() => rawLoadFailure());
  const videos = computed<readonly FeedCardProjection[]>(() => rawVideos());
  const users = computed<readonly SearchUserItemProjection[]>(() =>
    applyOptimisticFollow(rawUsers(), optimisticFollow()),
  );
  const pgc = computed<readonly SearchPgcItemProjection[]>(() => rawPgc());
  const live = computed<readonly SearchLiveItemProjection[]>(() => rawLive());
  const imeHeight = computed<number>(() => rawImeHeight());
  const coarse = computed<boolean>(() => rawCoarse());
  const initialScrollY = computed<number>(() => rawInitialScrollY());

  const showSuggestions = computed<boolean>(
    () =>
      !suggestionsDismissed() &&
      rawShowSuggestions() &&
      suggestions().length > 0 &&
      directJump() === null,
  );
  const showHistory = computed<boolean>(
    () => discovery() && historyEnabled() && history().length > 0,
  );
  const showHot = computed<boolean>(() => discovery() && showDiscovery() && hot().length > 0);
  const showSubmitButton = computed<boolean>(() => editing() && draft().trim().length > 0);

  const currentResultCount = computed<number>(() => {
    switch (activeTab()) {
      case 'video':
        return videos().length;
      case 'user':
        return users().length;
      case 'bangumi':
      case 'ft':
        return pgc().length;
      case 'live':
        return live().length;
    }
  });
  const hasResults = computed<boolean>(() => currentResultCount() > 0);
  const showStatusRow = computed<boolean>(
    () => !idle() && rawLoadFailure()?.phase !== 'initial' && (loading() || hasResults()),
  );
  const isEmpty = computed<boolean>(
    () =>
      !idle() && !loading() && !hasResults() && !hasMore() && rawLoadFailure()?.phase !== 'initial',
  );
  const showEndFooter = computed<boolean>(
    () =>
      !idle() && !loading() && hasResults() && !hasMore() && rawLoadFailure()?.phase !== 'append',
  );
  const optimisticFollowCount = computed<number>(() => optimisticFollow().size);

  function sync(
    input: SearchProjection | null | undefined,
    nextFailure?: LoadFailure | null,
  ): void {
    const next = input ?? DEFAULT_SEARCH_PROJECTION;
    const normalizedFailure = normalizeLoadFailure(nextFailure);
    const nextTab = normalizeSearchTab(next.activeTab);
    const nextTabs = normalizeTabs(next.tabs, nextTab);
    const nextActiveSuggestion =
      typeof next.activeSuggestion === 'number' &&
      Number.isInteger(next.activeSuggestion) &&
      next.activeSuggestion >= 0 &&
      next.activeSuggestion < next.suggestions.length
        ? next.activeSuggestion
        : null;
    const nextIme = sanitizeNonNegative(next.imeHeight);
    const nextScrollY = sanitizeNonNegative(next.initialScrollY);

    loadMoreInFlight = false;

    batch(() => {
      if (untrack(draftOverride) !== null) draftOverride(null);
      if (untrack(editingOverride) !== null) editingOverride(null);
      if (untrack(filtersOpenOverride) !== null) filtersOpenOverride(null);
      if (untrack(suggestionsDismissed)) suggestionsDismissed(false);

      const nextFollow = reconcileOptimisticFollow(untrack(optimisticFollow), next.users);
      if (nextFollow !== untrack(optimisticFollow)) {
        optimisticFollow(nextFollow);
      }

      if (untrack(rawIdle) !== Boolean(next.idle)) rawIdle(Boolean(next.idle));
      if (untrack(rawLinkPage) !== Boolean(next.linkPage)) rawLinkPage(Boolean(next.linkPage));
      if (untrack(rawFallback) !== Boolean(next.fallback)) rawFallback(Boolean(next.fallback));
      if (untrack(rawDiscovery) !== Boolean(next.discovery)) rawDiscovery(Boolean(next.discovery));
      if (untrack(rawQuery) !== next.query) rawQuery(next.query);
      if (untrack(rawDraft) !== next.draft) rawDraft(next.draft);
      if (untrack(rawEditing) !== Boolean(next.editing)) rawEditing(Boolean(next.editing));
      if (untrack(rawComposing) !== Boolean(next.composing)) rawComposing(Boolean(next.composing));
      if (untrack(rawActiveTab) !== nextTab) rawActiveTab(nextTab);
      if (!sameTabs(untrack(rawTabs), nextTabs)) rawTabs(nextTabs);
      if (untrack(rawFiltersOpen) !== Boolean(next.filtersOpen)) {
        rawFiltersOpen(Boolean(next.filtersOpen));
      }
      if (untrack(rawHasActiveFilters) !== Boolean(next.hasActiveFilters)) {
        rawHasActiveFilters(Boolean(next.hasActiveFilters));
      }
      if (!sameFilterRows(untrack(rawFilterRows), next.filterRows)) {
        rawFilterRows(next.filterRows.length === 0 ? EMPTY_FILTER_ROWS : next.filterRows.slice());
      }
      if (untrack(rawResetLabel) !== next.resetLabel) rawResetLabel(next.resetLabel);
      if (untrack(rawResetEmptyLabel) !== next.resetEmptyLabel) {
        rawResetEmptyLabel(next.resetEmptyLabel);
      }
      if (untrack(rawStatusText) !== next.statusText) rawStatusText(next.statusText);
      if (untrack(rawEmptyText) !== next.emptyText) rawEmptyText(next.emptyText);
      if (untrack(rawLoading) !== Boolean(next.loading)) rawLoading(Boolean(next.loading));
      if (untrack(rawPending) !== Boolean(next.pending)) rawPending(Boolean(next.pending));
      if (untrack(rawHasMore) !== Boolean(next.hasMore)) rawHasMore(Boolean(next.hasMore));
      if (untrack(rawHistoryEnabled) !== Boolean(next.historyEnabled)) {
        rawHistoryEnabled(Boolean(next.historyEnabled));
      }
      if (untrack(rawShowDiscovery) !== Boolean(next.showDiscovery)) {
        rawShowDiscovery(Boolean(next.showDiscovery));
      }
      if (!sameStringList(untrack(rawHistory), next.history)) {
        rawHistory(next.history.length === 0 ? EMPTY_STRINGS : next.history.slice());
      }
      if (!sameHotList(untrack(rawHot), next.hot)) {
        rawHot(next.hot.length === 0 ? EMPTY_HOT : next.hot.slice());
      }
      if (!sameStringList(untrack(rawSuggestions), next.suggestions)) {
        rawSuggestions(next.suggestions.length === 0 ? EMPTY_STRINGS : next.suggestions.slice());
      }
      if (untrack(rawActiveSuggestion) !== nextActiveSuggestion) {
        rawActiveSuggestion(nextActiveSuggestion);
      }
      if (untrack(rawShowSuggestions) !== Boolean(next.showSuggestions)) {
        rawShowSuggestions(Boolean(next.showSuggestions));
      }
      if (!sameDirectJump(untrack(rawDirectJump), next.directJump)) {
        rawDirectJump(next.directJump);
      }
      if (!sameLinkFallback(untrack(rawLinkFallback), next.linkFallback)) {
        rawLinkFallback(next.linkFallback);
      }
      if (!sameIssues(untrack(rawIssues), next.issues)) {
        rawIssues(next.issues.length === 0 ? EMPTY_ISSUES : next.issues.slice());
      }
      if (!sameLoadFailure(untrack(rawLoadFailure), normalizedFailure)) {
        rawLoadFailure(normalizedFailure);
      }
      if (!sameVideos(untrack(rawVideos), next.videos)) {
        rawVideos(next.videos.length === 0 ? EMPTY_VIDEOS : next.videos.slice());
      }
      if (!sameUsers(untrack(rawUsers), next.users)) {
        rawUsers(next.users.length === 0 ? EMPTY_USERS : next.users.slice());
      }
      if (!samePgc(untrack(rawPgc), next.pgc)) {
        rawPgc(next.pgc.length === 0 ? EMPTY_PGC : next.pgc.slice());
      }
      if (!sameLive(untrack(rawLive), next.live)) {
        rawLive(next.live.length === 0 ? EMPTY_LIVE : next.live.slice());
      }
      if (untrack(rawImeHeight) !== nextIme) rawImeHeight(nextIme);
      if (untrack(rawCoarse) !== Boolean(next.coarse)) rawCoarse(Boolean(next.coarse));
      if (untrack(rawInitialScrollY) !== nextScrollY) rawInitialScrollY(nextScrollY);
    });
  }

  function editDraft(text: string): void {
    const bounded = clampUnicodeChars(text, UI_INTENT_LIMITS.editDraft);
    const prevDraft = untrack(draftOverride);
    const prevDismissed = untrack(suggestionsDismissed);
    batch(() => {
      draftOverride(bounded);
      if (prevDismissed) {
        suggestionsDismissed(false);
      }
    });
    const res = emitIntent({ kind: 'searchAction', op: 'editDraft', text: bounded });
    if (isUiIntentEmitResult(res) && !res.ok) {
      const retryText = clampUnicodeChars(bounded, res.maxChars);
      if (retryText !== bounded) {
        draftOverride(retryText);
        const retryRes = emitIntent({ kind: 'searchAction', op: 'editDraft', text: retryText });
        if (isUiIntentEmitResult(retryRes) && !retryRes.ok) {
          draftOverride(prevDraft);
        }
      } else {
        draftOverride(prevDraft);
      }
    }
  }

  function focus(): void {
    editingOverride(true);
    emitIntent({ kind: 'searchAction', op: 'focus' });
  }

  function blur(): void {
    editingOverride(false);
    emitIntent({ kind: 'searchAction', op: 'blur' });
  }

  function cancel(): void {
    emitIntent({ kind: 'searchAction', op: 'cancel' });
  }

  function submit(): void {
    emitIntent({ kind: 'searchAction', op: 'submit' });
  }

  function clearInput(): void {
    batch(() => {
      draftOverride('');
      suggestionsDismissed(true);
    });
    emitIntent({ kind: 'searchAction', op: 'clearInput' });
  }

  function selectTab(tab: SearchTabId): void {
    const normalized = normalizeSearchTab(tab);
    if (normalized === untrack(activeTab)) {
      return;
    }
    emitIntent({ kind: 'searchAction', op: 'selectTab', tab: normalized });
  }

  function toggleFilters(open?: boolean): void {
    if (!untrack(hasFilters)) {
      return;
    }
    const nextOpen = open !== undefined ? Boolean(open) : !untrack(filtersOpen);
    filtersOpenOverride(nextOpen);
    emitIntent({ kind: 'searchAction', op: 'toggleFilters', open: nextOpen });
  }

  function applyFilter(key: SearchFilterKey, value: string | number): void {
    emitIntent({ kind: 'searchAction', op: 'applyFilter', key, value });
  }

  function resetFilters(): void {
    emitIntent({ kind: 'searchAction', op: 'resetFilters' });
  }

  function selectKeyword(keyword: string): void {
    const trimmed = clampUnicodeChars(keyword.trim(), UI_INTENT_LIMITS.searchKeyword);
    if (trimmed.length === 0) return;
    const prevDismissed = untrack(suggestionsDismissed);
    suggestionsDismissed(true);
    const res = emitIntent({ kind: 'searchAction', op: 'selectKeyword', keyword: trimmed });
    if (isUiIntentEmitResult(res) && !res.ok) {
      suggestionsDismissed(prevDismissed);
    }
  }

  function removeHistory(keyword: string): void {
    if (untrack(pending)) return;
    const trimmed = clampUnicodeChars(keyword.trim(), UI_INTENT_LIMITS.searchKeyword);
    if (trimmed.length === 0) return;
    emitIntent({ kind: 'searchAction', op: 'removeHistory', keyword: trimmed });
  }

  function clearHistory(): void {
    if (untrack(pending) || untrack(history).length === 0) return;
    emitIntent({ kind: 'searchAction', op: 'clearHistory' });
  }

  function dismissSuggestions(): void {
    suggestionsDismissed(true);
    emitIntent({ kind: 'searchAction', op: 'dismissSuggestions' });
  }

  function openDirectJump(): void {
    const jump = untrack(directJump);
    if (jump !== null && jump.busy) return;
    emitIntent({ kind: 'searchAction', op: 'openDirectJump' });
  }

  function editLinkQuery(): void {
    emitIntent({ kind: 'searchAction', op: 'editLinkQuery' });
  }

  function searchAsKeyword(): void {
    emitIntent({ kind: 'searchAction', op: 'searchAsKeyword' });
  }

  function openResult(index: number): void {
    if (!Number.isFinite(index) || index < 0) return;
    emitIntent({ kind: 'searchAction', op: 'openResult', index: Math.floor(index) });
  }

  function openResultAuthor(mid: string): void {
    const trimmed = mid.trim();
    if (trimmed.length === 0 || trimmed === '0') return;
    emitIntent({ kind: 'searchAction', op: 'openResultAuthor', mid: trimmed });
  }

  function openResultMenu(index: number, anchor: AnchorBoxTuple): void {
    if (!Number.isFinite(index) || index < 0) return;
    emitIntent({
      kind: 'searchAction',
      op: 'openResultMenu',
      index: Math.floor(index),
      anchor,
    });
  }

  function toggleFollowUser(index: number, mid: string, follow?: boolean): void {
    const trimmed = mid.trim();
    if (trimmed.length === 0) return;
    const currentList = untrack(users);
    const matched =
      currentList.find((u) => u.mid === trimmed) ?? currentList.find((u) => u.index === index);
    if (matched?.followPending === true) return;
    const nextFollow = follow !== undefined ? Boolean(follow) : !(matched?.following ?? false);
    const nextMap = new Map(untrack(optimisticFollow));
    nextMap.set(trimmed, nextFollow);
    optimisticFollow(nextMap);
    emitIntent({
      kind: 'searchAction',
      op: 'toggleFollowUser',
      index: Math.max(0, Math.floor(index)),
      mid: trimmed,
      follow: nextFollow,
    });
  }

  function loadMore(): void {
    if (
      loadMoreInFlight ||
      untrack(idle) ||
      !untrack(hasMore) ||
      untrack(loading) ||
      untrack(pending) ||
      untrack(rawLoadFailure)?.phase === 'append' ||
      untrack(currentResultCount) === 0
    ) {
      return;
    }
    loadMoreInFlight = true;
    emitIntent({ kind: 'searchAction', op: 'loadMore' });
  }

  function retry(phase?: LoadFailurePhase): void {
    emitIntent({ kind: 'retry', ...(phase !== undefined ? { phase } : {}) });
  }

  if (initial !== undefined && initial !== null) {
    sync(initial, initialLoadFailure);
  } else if (initialLoadFailure !== undefined) {
    const normalized = normalizeLoadFailure(initialLoadFailure);
    if (!sameLoadFailure(untrack(rawLoadFailure), normalized)) {
      rawLoadFailure(normalized);
    }
  }

  return {
    idle,
    linkPage,
    fallback,
    discovery,
    query,
    draft,
    editing,
    composing,
    activeTab,
    tabs,
    filtersOpen,
    filterDisclosure,
    hasFilters,
    hasActiveFilters,
    filterRows,
    resetLabel,
    resetEmptyLabel,
    statusText,
    emptyText,
    loading,
    pending,
    hasMore,
    historyEnabled,
    showDiscovery,
    history,
    hot,
    suggestions,
    activeSuggestion,
    showSuggestions,
    showHistory,
    showHot,
    showSubmitButton,
    directJump,
    linkFallback,
    issues,
    loadFailure,
    videos,
    users,
    pgc,
    live,
    imeHeight,
    coarse,
    initialScrollY,
    currentResultCount,
    hasResults,
    showStatusRow,
    isEmpty,
    showEndFooter,
    optimisticFollowCount,
    sync,
    editDraft,
    focus,
    blur,
    cancel,
    submit,
    clearInput,
    selectTab,
    toggleFilters,
    applyFilter,
    resetFilters,
    selectKeyword,
    removeHistory,
    clearHistory,
    dismissSuggestions,
    openDirectJump,
    editLinkQuery,
    searchAsKeyword,
    openResult,
    openResultAuthor,
    openResultMenu,
    toggleFollowUser,
    loadMore,
    retry,
  };
}
