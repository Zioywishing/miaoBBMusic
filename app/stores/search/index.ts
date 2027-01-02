import { createSearchFlight } from '../../features/search/searchFlight';
import type { SlotHandle } from '@lim/ui-core';
import { batch, computed, signal, untrack, type Accessor } from '@lim/signals-runtime';
import {
  normalizeLoadFailure,
  sameLoadFailure,
  type LoadFailure,
  type LoadFailurePhase,
} from '../../contracts/loadFailure';
import type { FeedCardProjection } from '../../contracts/feed';
import type { LoadIssue, PageFrame } from '../../contracts/page';
import type {
  SearchDirectJumpKind,
  SearchDirectJumpProjection,
  SearchFilterKey,
  SearchFilterOptionProjection,
  SearchFilterRowProjection,
  SearchHotItemProjection,
  SearchLinkFallbackProjection,
  SearchLinkTargetProjection,
  SearchLiveItemProjection,
  SearchPgcItemProjection,
  SearchProjection,
  SearchTabId,
  SearchTabProjection,
  SearchUserItemProjection,
} from '../../contracts/search';
import {
  UI_INTENT_LIMITS,
  clampUnicodeChars,
  emitUiIntent,
  isUiIntentEmitResult,
  type AnchorBoxTuple,
  type UiIntentEmitter,
} from '../../native/uiIntents';
import { openFeedCardMenu } from '../../features/videoCard/feedMenu';
import { DURATION } from '../../theme/motion';
import type { TsOverlayStore } from '../overlay';
import {
  sameArrayBy,
  sameStringList,
  sanitizeCount,
  sanitizeNonNegative,
} from '../../utils/collections';
import { formatCount, formatDurationSeconds } from '../../utils/format';

export type {
  FeedCardProjection,
  LoadFailure,
  LoadFailurePhase,
  LoadIssue,
  PageFrame,
  SearchDirectJumpKind,
  SearchDirectJumpProjection,
  SearchFilterKey,
  SearchFilterOptionProjection,
  SearchFilterRowProjection,
  SearchHotItemProjection,
  SearchLinkFallbackProjection,
  SearchLinkTargetProjection,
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

export const SEARCH_USER_FOLLOW_BUSY_TEXT = '处理中…';
export const SEARCH_LINK_EDIT_LABEL = '修改关键词';
export const SEARCH_LINK_KEYWORD_LABEL = '按关键词搜索';

export interface SearchFilterDisclosureState {
  readonly open: boolean;
  readonly durationMs: number;
  readonly fromOffsetY: number;
  readonly toOffsetY: number;
  readonly fromOpacity: number;
  readonly toOpacity: number;
}

export interface SearchDirectJumpView extends SearchDirectJumpProjection {
  readonly busy: boolean;
  readonly error: string | null;
  readonly title: string;
  readonly meta: string;
  readonly badge: string;
  readonly buttonLabel: string;
}

export interface SearchLinkFallbackView extends SearchLinkFallbackProjection {
  readonly editLabel: string;
  readonly keywordLabel: string;
}

export interface SearchUserItemView extends SearchUserItemProjection {
  readonly bioText: string;
  readonly fansLabel: string;
  readonly videosLabel: string;
  readonly followOffLabel: string;
  readonly followOnLabel: string;
  readonly followLabel: string;
  readonly busyText: string;
}

export interface SearchPgcItemView extends SearchPgcItemProjection {
  readonly meta: string;
  readonly indexShowText: string;
  readonly scoreValue: string;
  readonly scoreLabel: string;
  readonly badgeLabel: string;
}

export interface SearchLiveItemView extends SearchLiveItemProjection {
  readonly statusLabel: string;
  readonly onlineLabel: string;
}

export interface SearchStoreDeps {
  readonly emitIntent?: UiIntentEmitter | undefined;
  readonly suggestVisible?: ((generation: number) => boolean) | undefined;
  readonly overlay?: TsOverlayStore | undefined;
  readonly queueVisible?: Accessor<boolean> | (() => boolean) | undefined;
}

interface TabCopyDefaults {
  readonly unit: string;
  readonly busy: string;
  readonly empty: string;
}

const TAB_COPY_DEFAULTS: Readonly<Record<SearchTabId, TabCopyDefaults>> = Object.freeze({
  video: Object.freeze({ unit: '个结果', busy: '搜索中…', empty: '没有找到相关视频' }),
  bangumi: Object.freeze({ unit: '部番剧', busy: '搜索番剧中…', empty: '没有找到相关番剧' }),
  ft: Object.freeze({ unit: '部影视', busy: '搜索影视中…', empty: '没有找到相关影视' }),
  live: Object.freeze({ unit: '个直播间', busy: '搜索直播间中…', empty: '没有找到相关直播间' }),
  user: Object.freeze({ unit: '位 UP 主', busy: '搜索 UP 主中…', empty: '没有找到相关 UP 主' }),
});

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
const EMPTY_ISSUES: readonly LoadIssue[] = Object.freeze([]);
const EMPTY_VIDEOS: readonly FeedCardProjection[] = Object.freeze([]);
const EMPTY_USERS: readonly SearchUserItemProjection[] = Object.freeze([]);
const EMPTY_USER_VIEWS: readonly SearchUserItemView[] = Object.freeze([]);
const EMPTY_PGC: readonly SearchPgcItemProjection[] = Object.freeze([]);
const EMPTY_PGC_VIEWS: readonly SearchPgcItemView[] = Object.freeze([]);
const EMPTY_LIVE: readonly SearchLiveItemProjection[] = Object.freeze([]);
const EMPTY_LIVE_VIEWS: readonly SearchLiveItemView[] = Object.freeze([]);
const EMPTY_OPTIMISTIC_FOLLOW: ReadonlyMap<string, boolean> = new Map();

export const DEFAULT_SEARCH_PROJECTION: SearchProjection = Object.freeze({
  literal: false,
  linkFlag: false,
  resultTab: '',
  query: '',
  draft: '',
  editing: false,
  composing: false,
  activeTab: 'video',
  tabs: DEFAULT_SEARCH_TABS,
  routeFilterOpen: false,
  hasActiveFilters: false,
  filterRows: EMPTY_FILTER_ROWS,
  resetLabel: '',
  resetEmptyLabel: '',
  total: 0,
  unit: '',
  busyText: '',
  emptyText: '',
  followOffLabel: '',
  followOnLabel: '',
  loading: false,
  pending: false,
  hasMore: false,
  historyEnabled: true,
  showDiscovery: true,
  history: EMPTY_STRINGS,
  hot: EMPTY_HOT,
  suggestions: EMPTY_STRINGS,
  activeSuggestion: null,
  directJump: null,
  linkTarget: null,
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
  readonly flight: ReturnType<typeof createSearchFlight>;
  syncRoute(route: string, reduced: boolean, results: boolean): void;
  readonly headerHideSlot: Accessor<SlotHandle<'matrix'> | null>;
  bindHeaderHideSlot(slot: SlotHandle<'matrix'>): () => void;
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
  readonly routeFilterOpen: Accessor<boolean>;
  readonly filtersOpen: Accessor<boolean>;
  readonly filterDisclosure: Accessor<SearchFilterDisclosureState>;
  readonly hasFilters: Accessor<boolean>;
  readonly hasActiveFilters: Accessor<boolean>;
  readonly filterRows: Accessor<readonly SearchFilterRowProjection[]>;
  readonly resetLabel: Accessor<string>;
  readonly resetEmptyLabel: Accessor<string>;
  readonly total: Accessor<number>;
  readonly unit: Accessor<string>;
  readonly busyText: Accessor<string>;
  readonly statusText: Accessor<string>;
  readonly emptyText: Accessor<string>;
  readonly followOffLabel: Accessor<string>;
  readonly followOnLabel: Accessor<string>;
  readonly loading: Accessor<boolean>;
  readonly pending: Accessor<boolean>;
  readonly hasMore: Accessor<boolean>;
  readonly historyEnabled: Accessor<boolean>;
  readonly showDiscovery: Accessor<boolean>;
  readonly history: Accessor<readonly string[]>;
  readonly hot: Accessor<readonly SearchHotItemProjection[]>;
  readonly suggestions: Accessor<readonly string[]>;
  readonly activeSuggestion: Accessor<number | null>;
  readonly suggestionsDismissed: Accessor<boolean>;
  readonly showSuggestions: Accessor<boolean>;
  readonly showHistory: Accessor<boolean>;
  readonly showHot: Accessor<boolean>;
  readonly showSubmitButton: Accessor<boolean>;
  readonly directJump: Accessor<SearchDirectJumpView | null>;
  readonly linkFallback: Accessor<SearchLinkFallbackView | null>;
  readonly issues: Accessor<readonly LoadIssue[]>;
  readonly loadFailure: Accessor<LoadFailure | null>;
  readonly videos: Accessor<readonly FeedCardProjection[]>;
  readonly users: Accessor<readonly SearchUserItemView[]>;
  readonly pgc: Accessor<readonly SearchPgcItemView[]>;
  readonly live: Accessor<readonly SearchLiveItemView[]>;
  readonly imeHeight: Accessor<number>;
  readonly coarse: Accessor<boolean>;
  readonly initialScrollY: Accessor<number>;
  readonly currentResultCount: Accessor<number>;
  readonly hasResults: Accessor<boolean>;
  readonly showStatusRow: Accessor<boolean>;
  readonly isEmpty: Accessor<boolean>;
  readonly showEndFooter: Accessor<boolean>;
  readonly optimisticFollowCount: Accessor<number>;

  sync(
    input: SearchProjection | null | undefined,
    loadFailure?: LoadFailure | null,
    generation?: number | string | null,
  ): void;
  reset(): void;
  setDraft(text: string): void;
  syncDraftFromHost(text: string): void;
  focus(): void;
  blur(): void;
  cancel(): void;
  submit(overrideQuery?: string, fromInput?: boolean): void;
  clearInput(): void;
  selectTab(tab: SearchTabId): void;
  toggleFilters(open?: boolean): void;
  applyFilter(key: SearchFilterKey, value: string | number): void;
  resetFilters(): void;
  selectKeyword(keyword: string): void;
  removeHistory(keyword: string): void;
  clearHistory(): void;
  dismissSuggestions(): void;
  openDirectJump(overrideQuery?: string): void;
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
 * Computes the idle vertical offset above the centered search bar:
 * `clamp(viewportHeight * 0.24 - topInset, 0, max(0, viewportHeight - topInset - 344))`.
 */
export function computeSearchIdlePadding(viewportHeight: number, topInset: number): number {
  const height = sanitizeNonNegative(viewportHeight);
  const top = sanitizeNonNegative(topInset);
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

function normalizeResultTab(raw: unknown): SearchTabId | '' {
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
      return '';
  }
}

function formatPgcYear(pubtime: number): string {
  if (!Number.isFinite(pubtime) || pubtime <= 0) return '';
  const ms = pubtime < 1_000_000_000_000 ? pubtime * 1000 : pubtime;
  const year = new Date(ms).getUTCFullYear();
  if (!Number.isFinite(year) || year <= 0 || year > 2100) return '';
  return String(year);
}

/** Formats structured direct-jump metadata into Chinese display copy for search direct-jump cards. */
export function formatSearchDirectJump(
  jump: SearchDirectJumpProjection,
  state?: { readonly busy?: boolean | undefined; readonly error?: string | null | undefined },
): SearchDirectJumpView {
  const busy = state?.busy === true;
  const error = state?.error ?? null;
  const hostPath = `${jump.displayHost}${jump.displayPath}`;
  const defaultBadge = jump.direct ? 'Enter 直达' : '点击直达';

  if (jump.kind === 'short') {
    if (busy) {
      return {
        ...jump,
        busy,
        error,
        title: '正在解析 B 站短链…',
        meta: hostPath,
        badge: '解析中',
        buttonLabel: '解析中',
      };
    }
    return {
      ...jump,
      busy,
      error,
      title: hostPath.length > 0 ? `解析并打开 B 站短链 ${hostPath}` : '解析并打开 B 站短链',
      meta: hostPath,
      badge: defaultBadge,
      buttonLabel: error !== null && error.trim().length > 0 ? '重试' : '打开短链',
    };
  }

  if (jump.kind === 'live') {
    const id = jump.targetId.trim();
    return {
      ...jump,
      busy,
      error,
      title: id.length > 0 ? `进入直播间 ${id}` : '进入直播间',
      meta: id,
      badge: defaultBadge,
      buttonLabel: '进入直播间',
    };
  }

  const verb = jump.kind === 'pgc' ? '打开剧集' : '打开视频';
  const id = jump.targetId.trim();
  const details: string[] = [];
  if (jump.part !== null && Number.isFinite(jump.part) && jump.part > 1) {
    details.push(`P${Math.floor(jump.part)}`);
  }
  if (jump.startSecs !== null && Number.isFinite(jump.startSecs) && jump.startSecs > 0) {
    const clock = formatDurationSeconds(jump.startSecs);
    if (clock.length > 0) {
      details.push(`跳至 ${clock}`);
    }
  }
  const meta = details.join(' · ');
  const baseTitle = id.length > 0 ? `${verb} ${id}` : verb;
  return {
    ...jump,
    busy,
    error,
    title: meta.length > 0 ? `${baseTitle}（${meta}）` : baseTitle,
    meta,
    badge: defaultBadge,
    buttonLabel: verb,
  };
}

/** Formats a raw `SearchUserItemProjection` into display labels using `formatCount`. */
export function formatSearchUser(
  user: SearchUserItemProjection,
  followOffLabel = '关注',
  followOnLabel = '已关注',
): SearchUserItemView {
  const off = followOffLabel.trim() || '关注';
  const on = followOnLabel.trim() || '已关注';
  const bio = user.bio.trim();
  return {
    ...user,
    bioText: bio.length > 0 ? bio : '暂无简介',
    fansLabel: `${formatCount(sanitizeCount(user.fans))} 粉丝`,
    videosLabel: `${formatCount(sanitizeCount(user.videos))} 视频`,
    followOffLabel: off,
    followOnLabel: on,
    followLabel: user.following ? on : off,
    busyText: SEARCH_USER_FOLLOW_BUSY_TEXT,
  };
}

/** Formats a raw `SearchPgcItemProjection` into metadata, episode count, and score labels. */
export function formatSearchPgc(item: SearchPgcItemProjection): SearchPgcItemView {
  const year = formatPgcYear(item.pubtime);
  const styles = item.styles
    .map((s) => s.trim())
    .filter((s) => s.length > 0)
    .slice(0, 2)
    .join('/');
  const meta = [item.seasonTypeName.trim(), year, item.areas.trim(), styles]
    .filter((part) => part.length > 0)
    .join(' · ');

  const rawIndexShow = item.indexShow.trim();
  const safeEps = sanitizeCount(item.epCount);
  const indexShowText =
    rawIndexShow.length > 0 ? rawIndexShow : safeEps > 0 ? `共 ${formatCount(safeEps)} 集` : '';

  const rawScore = item.score.trim();
  const scoreValue = rawScore.endsWith('分') ? rawScore.slice(0, -1).trim() : rawScore;
  const scoreLabel = scoreValue.length > 0 ? `${scoreValue}分` : '';

  return {
    ...item,
    meta,
    indexShowText,
    scoreValue,
    scoreLabel,
    badgeLabel: item.badge.trim(),
  };
}

/** Formats a raw `SearchLiveItemProjection` into live status and online popularity labels. */
export function formatSearchLive(item: SearchLiveItemProjection): SearchLiveItemView {
  return {
    ...item,
    statusLabel: item.isLive ? '直播中' : '未开播',
    onlineLabel: item.isLive ? `${formatCount(sanitizeCount(item.online))}人气` : '',
  };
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

function sameTab(a: SearchTabProjection, b: SearchTabProjection): boolean {
  return a.id === b.id && a.label === b.label && a.active === b.active;
}

function sameFilterOption(
  a: SearchFilterOptionProjection,
  b: SearchFilterOptionProjection,
): boolean {
  return (
    a.value === b.value && a.label === b.label && a.active === b.active && a.visible === b.visible
  );
}

function sameFilterRow(a: SearchFilterRowProjection, b: SearchFilterRowProjection): boolean {
  return (
    a.rail === b.rail &&
    a.key === b.key &&
    a.label === b.label &&
    sameArrayBy(a.options, b.options, sameFilterOption)
  );
}

function sameHotItem(a: SearchHotItemProjection, b: SearchHotItemProjection): boolean {
  return a.rank === b.rank && a.keyword === b.keyword && a.showName === b.showName;
}

function sameDirectJump(
  a: SearchDirectJumpProjection | null,
  b: SearchDirectJumpProjection | null,
): boolean {
  if (a === b) return true;
  if (a === null || b === null) return false;
  return (
    a.kind === b.kind &&
    a.targetId === b.targetId &&
    a.displayHost === b.displayHost &&
    a.displayPath === b.displayPath &&
    a.part === b.part &&
    a.startSecs === b.startSecs &&
    a.direct === b.direct
  );
}

function sameLinkTarget(
  a: SearchLinkTargetProjection | null,
  b: SearchLinkTargetProjection | null,
): boolean {
  if (a === b) return true;
  if (a === null || b === null) return false;
  return a.title === b.title && a.canOpenTarget === b.canOpenTarget;
}

function sameIssue(a: LoadIssue, b: LoadIssue): boolean {
  return a.label === b.label && a.detail === b.detail;
}

function sameVideo(a: FeedCardProjection, b: FeedCardProjection): boolean {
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
    a.canOpenMenu === b.canOpenMenu
  );
}

function sameUser(a: SearchUserItemProjection, b: SearchUserItemProjection): boolean {
  return (
    a.index === b.index &&
    a.mid === b.mid &&
    a.name === b.name &&
    a.avatarAsset === b.avatarAsset &&
    a.bio === b.bio &&
    a.fans === b.fans &&
    a.videos === b.videos &&
    a.isLive === b.isLive &&
    a.following === b.following &&
    a.followPending === b.followPending
  );
}

function samePgcItem(a: SearchPgcItemProjection, b: SearchPgcItemProjection): boolean {
  return (
    a.index === b.index &&
    a.seasonId === b.seasonId &&
    a.mediaKey === b.mediaKey &&
    a.title === b.title &&
    a.coverAsset === b.coverAsset &&
    a.score === b.score &&
    a.seasonTypeName === b.seasonTypeName &&
    a.pubtime === b.pubtime &&
    a.areas === b.areas &&
    sameStringList(a.styles, b.styles) &&
    a.indexShow === b.indexShow &&
    a.epCount === b.epCount &&
    a.badge === b.badge &&
    a.desc === b.desc
  );
}

function sameLiveItem(a: SearchLiveItemProjection, b: SearchLiveItemProjection): boolean {
  return (
    a.index === b.index &&
    a.roomId === b.roomId &&
    a.uid === b.uid &&
    a.title === b.title &&
    a.coverAsset === b.coverAsset &&
    a.avatarAsset === b.avatarAsset &&
    a.uname === b.uname &&
    a.isLive === b.isLive &&
    a.online === b.online &&
    a.cateName === b.cateName
  );
}

function reconcileOptimisticFollow(
  overrides: ReadonlyMap<string, boolean>,
  incomingUsers: readonly SearchUserItemProjection[],
): ReadonlyMap<string, boolean> {
  if (overrides.size === 0 || incomingUsers.length === 0) return EMPTY_OPTIMISTIC_FOLLOW;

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

function parseGeneration(generation: number | string | null | undefined): number | null {
  if (typeof generation === 'number') {
    return Number.isFinite(generation) && generation >= 0 ? Math.floor(generation) : null;
  }
  if (typeof generation === 'string' && generation.trim().length > 0) {
    const parsed = Number(generation.trim());
    return Number.isFinite(parsed) && parsed >= 0 ? Math.floor(parsed) : null;
  }
  return null;
}

function isSearchProjectionCandidate(value: unknown): value is SearchProjection {
  if (value === null || typeof value !== 'object') return false;
  return (
    'activeTab' in value ||
    'literal' in value ||
    'resultTab' in value ||
    'query' in value ||
    'filterRows' in value
  );
}

interface ResolvedCreateArgs {
  readonly emitIntent: UiIntentEmitter;
  readonly suggestVisible?: ((generation: number) => boolean) | undefined;
  readonly overlay?: TsOverlayStore | undefined;
  readonly queueVisible?: Accessor<boolean> | (() => boolean) | undefined;
  readonly initial?: SearchProjection | null | undefined;
  readonly initialLoadFailure?: LoadFailure | null | undefined;
}

function resolveCreateArgs(
  first?: SearchStoreDeps | UiIntentEmitter | SearchProjection | null,
  second?: SearchProjection | UiIntentEmitter | null,
  third?: LoadFailure | null,
): ResolvedCreateArgs {
  if (typeof first === 'function') {
    return {
      emitIntent: first,
      initial: second as SearchProjection | null | undefined,
      initialLoadFailure: third,
    };
  }
  if (first !== null && first !== undefined && typeof first === 'object') {
    if (!isSearchProjectionCandidate(first)) {
      const deps = first as SearchStoreDeps;
      return {
        emitIntent: deps.emitIntent ?? emitUiIntent,
        suggestVisible: deps.suggestVisible,
        overlay: deps.overlay,
        queueVisible: deps.queueVisible,
        initial: second as SearchProjection | null | undefined,
        initialLoadFailure: third,
      };
    }
    return {
      emitIntent: typeof second === 'function' ? second : emitUiIntent,
      initial: first,
      initialLoadFailure: third,
    };
  }
  return {
    emitIntent: typeof second === 'function' ? second : emitUiIntent,
    initial: first ?? undefined,
    initialLoadFailure: third,
  };
}

export function createSearchStore(
  deps?: SearchStoreDeps | UiIntentEmitter,
  initial?: SearchProjection | null,
  initialLoadFailure?: LoadFailure | null,
): SearchStore;
export function createSearchStore(
  initial?: SearchProjection | null,
  emitIntent?: UiIntentEmitter,
  initialLoadFailure?: LoadFailure | null,
): SearchStore;
export function createSearchStore(
  first?: SearchStoreDeps | UiIntentEmitter | SearchProjection | null,
  second?: SearchProjection | UiIntentEmitter | null,
  third?: LoadFailure | null,
): SearchStore {
  const resolved = resolveCreateArgs(first, second, third);
  const emitIntent = resolved.emitIntent;
  const suggestVisibleFn = resolved.suggestVisible;
  const overlay = resolved.overlay;
  const readQueueVisible = resolved.queueVisible;

  const flight = createSearchFlight();
  const headerHideSlot = signal<SlotHandle<'matrix'> | null>(null);
  const rawLiteral = signal<boolean>(DEFAULT_SEARCH_PROJECTION.literal);
  const rawLinkFlag = signal<boolean>(DEFAULT_SEARCH_PROJECTION.linkFlag);
  const rawResultTab = signal<SearchTabId | ''>(
    normalizeResultTab(DEFAULT_SEARCH_PROJECTION.resultTab),
  );
  const rawQuery = signal<string>(DEFAULT_SEARCH_PROJECTION.query);
  const draftSig = signal<string>(DEFAULT_SEARCH_PROJECTION.draft);
  const editingSig = signal<boolean>(DEFAULT_SEARCH_PROJECTION.editing);
  const rawComposing = signal<boolean>(DEFAULT_SEARCH_PROJECTION.composing);
  const rawActiveTab = signal<SearchTabId>(DEFAULT_SEARCH_PROJECTION.activeTab);
  const rawTabs = signal<readonly SearchTabProjection[]>(DEFAULT_SEARCH_TABS);
  const rawRouteFilterOpen = signal<boolean>(DEFAULT_SEARCH_PROJECTION.routeFilterOpen);
  const userFiltersOpen = signal<boolean | null>(null);
  const rawHasActiveFilters = signal<boolean>(DEFAULT_SEARCH_PROJECTION.hasActiveFilters);
  const rawFilterRows = signal<readonly SearchFilterRowProjection[]>(EMPTY_FILTER_ROWS);
  const rawResetLabel = signal<string>(DEFAULT_SEARCH_PROJECTION.resetLabel);
  const rawResetEmptyLabel = signal<string>(DEFAULT_SEARCH_PROJECTION.resetEmptyLabel);
  const rawTotal = signal<number>(DEFAULT_SEARCH_PROJECTION.total);
  const rawUnit = signal<string>(DEFAULT_SEARCH_PROJECTION.unit);
  const rawBusyText = signal<string>(DEFAULT_SEARCH_PROJECTION.busyText);
  const rawEmptyText = signal<string>(DEFAULT_SEARCH_PROJECTION.emptyText);
  const rawFollowOffLabel = signal<string>(DEFAULT_SEARCH_PROJECTION.followOffLabel);
  const rawFollowOnLabel = signal<string>(DEFAULT_SEARCH_PROJECTION.followOnLabel);
  const rawLoading = signal<boolean>(DEFAULT_SEARCH_PROJECTION.loading);
  const rawPending = signal<boolean>(DEFAULT_SEARCH_PROJECTION.pending);
  const rawHasMore = signal<boolean>(DEFAULT_SEARCH_PROJECTION.hasMore);
  const rawHistoryEnabled = signal<boolean>(DEFAULT_SEARCH_PROJECTION.historyEnabled);
  const rawShowDiscovery = signal<boolean>(DEFAULT_SEARCH_PROJECTION.showDiscovery);
  const rawHistory = signal<readonly string[]>(EMPTY_STRINGS);
  const rawHot = signal<readonly SearchHotItemProjection[]>(EMPTY_HOT);
  const rawSuggestions = signal<readonly string[]>(EMPTY_STRINGS);
  const rawActiveSuggestion = signal<number | null>(null);
  const suggestionsDismissedSig = signal<boolean>(false);
  const rawDirectJump = signal<SearchDirectJumpProjection | null>(null);
  const rawLinkTarget = signal<SearchLinkTargetProjection | null>(null);
  const rawIssues = signal<readonly LoadIssue[]>(EMPTY_ISSUES);
  const rawLoadFailure = signal<LoadFailure | null>(null);
  const rawVideos = signal<readonly FeedCardProjection[]>(EMPTY_VIDEOS);
  const rawUsers = signal<readonly SearchUserItemProjection[]>(EMPTY_USERS);
  const rawPgc = signal<readonly SearchPgcItemProjection[]>(EMPTY_PGC);
  const rawLive = signal<readonly SearchLiveItemProjection[]>(EMPTY_LIVE);
  const rawImeHeight = signal<number>(0);
  const rawCoarse = signal<boolean>(false);
  const rawInitialScrollY = signal<number>(0);
  const rawGeneration = signal<number>(0);
  const optimisticFollow = signal<ReadonlyMap<string, boolean>>(EMPTY_OPTIMISTIC_FOLLOW);

  let hasSynced = false;
  let lastSyncedQuery = '';
  let lastSyncedIdle = true;
  let lastSyncedProjectionDraft = '';
  let lastSyncedProjectionEditing = false;
  let localDraftDirty = false;
  let lastSuggestSyncedQuery: string | null = null;
  let loadMoreInFlight = false;

  const linkPage = computed<boolean>(() => {
    const q = rawQuery();
    if (rawLiteral() || q.length === 0) return false;
    if (rawLinkFlag()) return true;
    return rawLoading() && rawDirectJump()?.kind === 'short' && draftSig().trim() === q;
  });
  const idle = computed<boolean>(() => rawQuery().length === 0 || linkPage());
  const fallback = computed<boolean>(
    () => idle() && linkPage() && rawDirectJump() === null && draftSig().trim() === rawQuery(),
  );
  const discovery = computed<boolean>(
    () => idle() && !fallback() && draftSig().trim().length === 0 && rawDirectJump() === null,
  );
  const query = computed<string>(() => rawQuery());
  const draft = computed<string>(() => draftSig());
  const editing = computed<boolean>(() => editingSig());
  const composing = computed<boolean>(() => rawComposing());
  const activeTab = computed<SearchTabId>(() => rawActiveTab());
  const tabs = computed<readonly SearchTabProjection[]>(() => rawTabs());
  const routeFilterOpen = computed<boolean>(() => rawRouteFilterOpen());
  const filterRows = computed<readonly SearchFilterRowProjection[]>(() => rawFilterRows());
  const hasFilters = computed<boolean>(() => filterRows().length > 0);
  const hasActiveFilters = computed<boolean>(() => rawHasActiveFilters());

  // Pure TS disclosure state: expands strictly from `routeFilterOpen` (`view.open`) unless user
  // manually toggled; active filters alone keep the panel collapsed (matching 0.4.0 `src/search_ui.rs`).
  const filtersOpen = computed<boolean>(() => {
    if (!hasFilters()) return false;
    const manual = userFiltersOpen();
    if (manual !== null) return manual;
    return rawRouteFilterOpen();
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

  const resetLabel = computed<string>(() => rawResetLabel().trim() || '重置筛选');
  const resetEmptyLabel = computed<string>(() => rawResetEmptyLabel().trim() || '重置筛选条件');
  const total = computed<number>(() => rawTotal());
  const unit = computed<string>(() => rawUnit().trim() || TAB_COPY_DEFAULTS[activeTab()].unit);
  const busyText = computed<string>(
    () => rawBusyText().trim() || TAB_COPY_DEFAULTS[activeTab()].busy,
  );
  const statusText = computed<string>(() => {
    if (rawLoading()) {
      return busyText();
    }
    const count = rawTotal();
    if (count > 0) {
      return `${count} ${unit()}`;
    }
    return '';
  });
  const emptyText = computed<string>(() => {
    const explicit = rawEmptyText().trim();
    if (explicit.length > 0) return explicit;
    const tab = activeTab();
    if (tab === 'user' && hasActiveFilters()) {
      return '当前筛选条件下没有找到相关 UP 主';
    }
    return TAB_COPY_DEFAULTS[tab].empty;
  });
  const followOffLabel = computed<string>(() => rawFollowOffLabel().trim() || '关注');
  const followOnLabel = computed<string>(() => rawFollowOnLabel().trim() || '已关注');
  const loading = computed<boolean>(() => rawLoading());
  const pending = computed<boolean>(() => rawPending());
  const hasMore = computed<boolean>(() => rawHasMore());
  const historyEnabled = computed<boolean>(() => rawHistoryEnabled());
  const showDiscovery = computed<boolean>(() => rawShowDiscovery());
  const history = computed<readonly string[]>(() => rawHistory());
  const hot = computed<readonly SearchHotItemProjection[]>(() => rawHot());
  const suggestions = computed<readonly string[]>(() => rawSuggestions());
  const activeSuggestion = computed<number | null>(() =>
    suggestionsDismissedSig() ? null : rawActiveSuggestion(),
  );
  const suggestionsDismissed = computed<boolean>(() => suggestionsDismissedSig());

  const directJump = computed<SearchDirectJumpView | null>(() => {
    const raw = rawDirectJump();
    if (raw === null) return null;
    const isLinkPage = linkPage();
    const busy = raw.kind === 'short' && isLinkPage && rawLoading();
    const error = isLinkPage ? (rawIssues()[0]?.detail ?? null) : null;
    return formatSearchDirectJump(raw, { busy, error });
  });
  const linkFallback = computed<SearchLinkFallbackView | null>(() => {
    if (!fallback()) return null;
    const target = rawLinkTarget();
    if (target === null) return null;
    return {
      query: rawQuery(),
      resolvedTitle: target.title,
      canOpenTarget: target.canOpenTarget,
      editLabel: SEARCH_LINK_EDIT_LABEL,
      keywordLabel: SEARCH_LINK_KEYWORD_LABEL,
    };
  });

  const issues = computed<readonly LoadIssue[]>(() => rawIssues());
  const loadFailure = computed<LoadFailure | null>(() => rawLoadFailure());
  const tabMatches = computed<boolean>(() => !idle() && activeTab() === rawResultTab());
  const videos = computed<readonly FeedCardProjection[]>(() =>
    tabMatches() && activeTab() === 'video' ? rawVideos() : EMPTY_VIDEOS,
  );
  const users = computed<readonly SearchUserItemView[]>(() => {
    if (!tabMatches() || activeTab() !== 'user') return EMPTY_USER_VIEWS;
    const list = rawUsers();
    const overrides = optimisticFollow();
    const off = followOffLabel();
    const on = followOnLabel();
    return list.map((user) => {
      const override = overrides.get(user.mid);
      const effective =
        override !== undefined && override !== user.following
          ? { ...user, following: override }
          : user;
      return formatSearchUser(effective, off, on);
    });
  });
  const pgc = computed<readonly SearchPgcItemView[]>(() => {
    if (!tabMatches()) return EMPTY_PGC_VIEWS;
    const tab = activeTab();
    if (tab !== 'bangumi' && tab !== 'ft') return EMPTY_PGC_VIEWS;
    return rawPgc().map(formatSearchPgc);
  });
  const live = computed<readonly SearchLiveItemView[]>(() =>
    tabMatches() && activeTab() === 'live' ? rawLive().map(formatSearchLive) : EMPTY_LIVE_VIEWS,
  );
  const imeHeight = computed<number>(() => rawImeHeight());
  const coarse = computed<boolean>(() => rawCoarse());
  const initialScrollY = computed<number>(() => rawInitialScrollY());

  const showSuggestions = computed<boolean>(() => {
    if (suggestionsDismissedSig()) return false;
    if (rawDirectJump() !== null) return false;
    if (!editingSig()) return false;
    if (draftSig().trim().length === 0) return false;
    if (rawSuggestions().length === 0) return false;
    if (suggestVisibleFn !== undefined && !suggestVisibleFn(rawGeneration())) {
      return false;
    }
    return true;
  });

  const showHistory = computed<boolean>(
    () => discovery() && historyEnabled() && history().length > 0,
  );
  const showHot = computed<boolean>(() => discovery() && showDiscovery() && hot().length > 0);
  const showSubmitButton = computed<boolean>(() => editing() && draft().trim().length > 0);

  const currentResultCount = computed<number>(() => {
    if (!tabMatches()) return 0;
    switch (activeTab()) {
      case 'video':
        return rawVideos().length;
      case 'user':
        return rawUsers().length;
      case 'bangumi':
      case 'ft':
        return rawPgc().length;
      case 'live':
        return rawLive().length;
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
    generation?: number | string | null,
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
    const nextTotal = sanitizeCount(next.total);
    const nextGen = parseGeneration(generation);

    const prevTab = untrack(rawActiveTab);
    const nextLiteral = Boolean(next.literal);
    const nextLinkFlag = Boolean(next.linkFlag);
    const nextResultTab = normalizeResultTab(next.resultTab);
    const nextLoading = Boolean(next.loading);
    const nextDirectJump = next.directJump ?? null;
    const nextLinkTarget = next.linkTarget ?? null;
    const nextProjectionEditing = Boolean(next.editing);
    const routeQueryChanged = !hasSynced || next.query !== lastSyncedQuery;
    const tabChanged = hasSynced && nextTab !== prevTab;
    const effectiveDraft = !hasSynced
      ? next.draft.length > 0
        ? next.draft
        : next.query
      : routeQueryChanged
        ? next.query
        : !untrack(editingSig) && !localDraftDirty && next.draft !== lastSyncedProjectionDraft
          ? next.draft
          : untrack(draftSig);
    const nextLinkPage =
      !nextLiteral &&
      next.query.length > 0 &&
      (nextLinkFlag ||
        (nextLoading && nextDirectJump?.kind === 'short' && effectiveDraft.trim() === next.query));
    const nextIdle = next.query.length === 0 || nextLinkPage;
    const idleChanged = !hasSynced || nextIdle !== lastSyncedIdle;
    const projectionEditingChanged =
      !hasSynced || nextProjectionEditing !== lastSyncedProjectionEditing;

    loadMoreInFlight = false;

    batch(() => {
      if (nextGen !== null && untrack(rawGeneration) !== nextGen) {
        rawGeneration(nextGen);
      }

      // Reset manual filter disclosure when tab or route query changes.
      if ((tabChanged || routeQueryChanged) && untrack(userFiltersOpen) !== null) {
        userFiltersOpen(null);
      }

      // Single-source draft authority:
      // - Initial sync adopts projection draft (or query).
      // - Route query change (history/hot click, submit, navigation) adopts the new route query.
      // - During normal redraws with unchanged query, never clobber an active/dirty TS draft.
      if (!hasSynced) {
        if (untrack(draftSig) !== effectiveDraft) draftSig(effectiveDraft);
        localDraftDirty = false;
      } else if (routeQueryChanged) {
        if (untrack(draftSig) !== effectiveDraft) draftSig(effectiveDraft);
        localDraftDirty = false;
        lastSuggestSyncedQuery = null;
        if (untrack(suggestionsDismissedSig)) suggestionsDismissedSig(false);
      } else if (
        !untrack(editingSig) &&
        !localDraftDirty &&
        next.draft !== lastSyncedProjectionDraft &&
        untrack(draftSig) !== next.draft
      ) {
        draftSig(next.draft);
      }

      // Editing focus state: adopt on initial sync, navigation transition, or explicit host toggle;
      // never fight local TS focus/blur during redundant redraws.
      if (routeQueryChanged || idleChanged || projectionEditingChanged) {
        if (untrack(editingSig) !== nextProjectionEditing) {
          editingSig(nextProjectionEditing);
        }
        if (nextProjectionEditing && untrack(suggestionsDismissedSig)) {
          suggestionsDismissedSig(false);
        }
      }

      const nextFollow = reconcileOptimisticFollow(untrack(optimisticFollow), next.users);
      if (nextFollow !== untrack(optimisticFollow)) {
        optimisticFollow(nextFollow);
      }

      if (untrack(rawLiteral) !== nextLiteral) rawLiteral(nextLiteral);
      if (untrack(rawLinkFlag) !== nextLinkFlag) rawLinkFlag(nextLinkFlag);
      if (untrack(rawResultTab) !== nextResultTab) rawResultTab(nextResultTab);
      if (untrack(rawQuery) !== next.query) rawQuery(next.query);
      if (untrack(rawComposing) !== Boolean(next.composing)) rawComposing(Boolean(next.composing));
      if (untrack(rawActiveTab) !== nextTab) rawActiveTab(nextTab);
      if (!sameArrayBy(untrack(rawTabs), nextTabs, sameTab)) rawTabs(nextTabs);
      if (untrack(rawRouteFilterOpen) !== Boolean(next.routeFilterOpen)) {
        rawRouteFilterOpen(Boolean(next.routeFilterOpen));
      }
      if (untrack(rawHasActiveFilters) !== Boolean(next.hasActiveFilters)) {
        rawHasActiveFilters(Boolean(next.hasActiveFilters));
      }
      if (!sameArrayBy(untrack(rawFilterRows), next.filterRows, sameFilterRow)) {
        rawFilterRows(next.filterRows.length === 0 ? EMPTY_FILTER_ROWS : next.filterRows.slice());
      }
      if (untrack(rawResetLabel) !== next.resetLabel) rawResetLabel(next.resetLabel);
      if (untrack(rawResetEmptyLabel) !== next.resetEmptyLabel) {
        rawResetEmptyLabel(next.resetEmptyLabel);
      }
      if (untrack(rawTotal) !== nextTotal) rawTotal(nextTotal);
      if (untrack(rawUnit) !== next.unit) rawUnit(next.unit);
      if (untrack(rawBusyText) !== next.busyText) rawBusyText(next.busyText);
      if (untrack(rawEmptyText) !== next.emptyText) rawEmptyText(next.emptyText);
      if (untrack(rawFollowOffLabel) !== next.followOffLabel) {
        rawFollowOffLabel(next.followOffLabel);
      }
      if (untrack(rawFollowOnLabel) !== next.followOnLabel) {
        rawFollowOnLabel(next.followOnLabel);
      }
      if (untrack(rawLoading) !== nextLoading) rawLoading(nextLoading);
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
      if (!sameArrayBy(untrack(rawHot), next.hot, sameHotItem)) {
        rawHot(next.hot.length === 0 ? EMPTY_HOT : next.hot.slice());
      }
      if (!sameStringList(untrack(rawSuggestions), next.suggestions)) {
        rawSuggestions(next.suggestions.length === 0 ? EMPTY_STRINGS : next.suggestions.slice());
      }
      if (untrack(rawActiveSuggestion) !== nextActiveSuggestion) {
        rawActiveSuggestion(nextActiveSuggestion);
      }
      if (!sameDirectJump(untrack(rawDirectJump), nextDirectJump)) {
        rawDirectJump(nextDirectJump);
      }
      if (!sameLinkTarget(untrack(rawLinkTarget), nextLinkTarget)) {
        rawLinkTarget(nextLinkTarget);
      }
      if (!sameArrayBy(untrack(rawIssues), next.issues, sameIssue)) {
        rawIssues(next.issues.length === 0 ? EMPTY_ISSUES : next.issues.slice());
      }
      if (!sameLoadFailure(untrack(rawLoadFailure), normalizedFailure)) {
        rawLoadFailure(normalizedFailure);
      }
      if (!sameArrayBy(untrack(rawVideos), next.videos, sameVideo)) {
        rawVideos(next.videos.length === 0 ? EMPTY_VIDEOS : next.videos.slice());
      }
      if (!sameArrayBy(untrack(rawUsers), next.users, sameUser)) {
        rawUsers(next.users.length === 0 ? EMPTY_USERS : next.users.slice());
      }
      if (!sameArrayBy(untrack(rawPgc), next.pgc, samePgcItem)) {
        rawPgc(next.pgc.length === 0 ? EMPTY_PGC : next.pgc.slice());
      }
      if (!sameArrayBy(untrack(rawLive), next.live, sameLiveItem)) {
        rawLive(next.live.length === 0 ? EMPTY_LIVE : next.live.slice());
      }
      if (untrack(rawImeHeight) !== nextIme) rawImeHeight(nextIme);
      if (untrack(rawCoarse) !== Boolean(next.coarse)) rawCoarse(Boolean(next.coarse));
      if (untrack(rawInitialScrollY) !== nextScrollY) rawInitialScrollY(nextScrollY);
    });

    hasSynced = true;
    lastSyncedQuery = next.query;
    lastSyncedIdle = nextIdle;
    lastSyncedProjectionDraft = next.draft;
    lastSyncedProjectionEditing = nextProjectionEditing;
  }

  function reset(): void {
    hasSynced = false;
    lastSyncedQuery = '';
    lastSyncedIdle = true;
    lastSyncedProjectionDraft = '';
    lastSyncedProjectionEditing = false;
    localDraftDirty = false;
    lastSuggestSyncedQuery = null;
    loadMoreInFlight = false;

    batch(() => {
      rawLiteral(DEFAULT_SEARCH_PROJECTION.literal);
      rawLinkFlag(DEFAULT_SEARCH_PROJECTION.linkFlag);
      rawResultTab('');
      rawQuery(DEFAULT_SEARCH_PROJECTION.query);
      draftSig(DEFAULT_SEARCH_PROJECTION.draft);
      editingSig(DEFAULT_SEARCH_PROJECTION.editing);
      rawComposing(DEFAULT_SEARCH_PROJECTION.composing);
      rawActiveTab(DEFAULT_SEARCH_PROJECTION.activeTab);
      rawTabs(DEFAULT_SEARCH_TABS);
      rawRouteFilterOpen(DEFAULT_SEARCH_PROJECTION.routeFilterOpen);
      userFiltersOpen(null);
      rawHasActiveFilters(DEFAULT_SEARCH_PROJECTION.hasActiveFilters);
      rawFilterRows(EMPTY_FILTER_ROWS);
      rawResetLabel(DEFAULT_SEARCH_PROJECTION.resetLabel);
      rawResetEmptyLabel(DEFAULT_SEARCH_PROJECTION.resetEmptyLabel);
      rawTotal(DEFAULT_SEARCH_PROJECTION.total);
      rawUnit(DEFAULT_SEARCH_PROJECTION.unit);
      rawBusyText(DEFAULT_SEARCH_PROJECTION.busyText);
      rawEmptyText(DEFAULT_SEARCH_PROJECTION.emptyText);
      rawFollowOffLabel(DEFAULT_SEARCH_PROJECTION.followOffLabel);
      rawFollowOnLabel(DEFAULT_SEARCH_PROJECTION.followOnLabel);
      rawLoading(DEFAULT_SEARCH_PROJECTION.loading);
      rawPending(DEFAULT_SEARCH_PROJECTION.pending);
      rawHasMore(DEFAULT_SEARCH_PROJECTION.hasMore);
      rawHistoryEnabled(DEFAULT_SEARCH_PROJECTION.historyEnabled);
      rawShowDiscovery(DEFAULT_SEARCH_PROJECTION.showDiscovery);
      rawHistory(EMPTY_STRINGS);
      rawHot(EMPTY_HOT);
      rawSuggestions(EMPTY_STRINGS);
      rawActiveSuggestion(null);
      suggestionsDismissedSig(false);
      rawDirectJump(null);
      rawLinkTarget(null);
      rawIssues(EMPTY_ISSUES);
      rawLoadFailure(null);
      rawVideos(EMPTY_VIDEOS);
      rawUsers(EMPTY_USERS);
      rawPgc(EMPTY_PGC);
      rawLive(EMPTY_LIVE);
      rawImeHeight(0);
      rawCoarse(false);
      rawInitialScrollY(0);
      rawGeneration(0);
      optimisticFollow(EMPTY_OPTIMISTIC_FOLLOW);
    });
  }

  function setDraft(text: string): void {
    const bounded = clampUnicodeChars(text, UI_INTENT_LIMITS.editDraft);
    const prevDraft = untrack(draftSig);
    const prevDismissed = untrack(suggestionsDismissedSig);
    localDraftDirty = true;
    batch(() => {
      draftSig(bounded);
      if (prevDismissed) {
        suggestionsDismissedSig(false);
      }
    });
    lastSuggestSyncedQuery = bounded;
    const res = emitIntent({ kind: 'searchAction', op: 'syncQueryForSuggest', query: bounded });
    if (isUiIntentEmitResult(res) && !res.ok) {
      const retryText = clampUnicodeChars(bounded, res.maxChars);
      if (retryText !== bounded) {
        draftSig(retryText);
        lastSuggestSyncedQuery = retryText;
        const retryRes = emitIntent({
          kind: 'searchAction',
          op: 'syncQueryForSuggest',
          query: retryText,
        });
        if (isUiIntentEmitResult(retryRes) && !retryRes.ok) {
          draftSig(prevDraft);
          lastSuggestSyncedQuery = prevDraft;
        }
      } else {
        draftSig(prevDraft);
        lastSuggestSyncedQuery = prevDraft;
      }
    }
  }

  function syncDraftFromHost(text: string): void {
    const bounded = clampUnicodeChars(text, UI_INTENT_LIMITS.editDraft);
    localDraftDirty = true;
    batch(() => {
      if (untrack(draftSig) !== bounded) {
        draftSig(bounded);
      }
      if (untrack(suggestionsDismissedSig)) {
        suggestionsDismissedSig(false);
      }
    });
  }

  function focus(): void {
    batch(() => {
      if (!untrack(editingSig)) editingSig(true);
      if (untrack(suggestionsDismissedSig)) suggestionsDismissedSig(false);
    });
  }

  function blur(): void {
    if (untrack(editingSig)) {
      editingSig(false);
    }
  }

  function cancel(): void {
    emitIntent({ kind: 'searchAction', op: 'cancel' });
  }

  function submit(overrideQuery?: string, fromInput = false): void {
    const raw = overrideQuery !== undefined ? overrideQuery : untrack(draftSig);
    const bounded = clampUnicodeChars(raw, UI_INTENT_LIMITS.editDraft);
    const acceptSuggestion =
      (overrideQuery === undefined || fromInput) &&
      untrack(showSuggestions) &&
      untrack(activeSuggestion) !== null;
    if (overrideQuery !== undefined && untrack(draftSig) !== bounded) {
      draftSig(bounded);
    }
    localDraftDirty = false;
    emitIntent({ kind: 'searchAction', op: 'submit', query: bounded, acceptSuggestion });
  }

  function clearInput(): void {
    const isIdle = untrack(idle);
    const hadDraft = untrack(draftSig) !== '';
    const hadSuggestions =
      untrack(rawSuggestions).length > 0 || untrack(rawActiveSuggestion) !== null;
    const needsHostClear = hadDraft || lastSuggestSyncedQuery !== '' || hadSuggestions;
    localDraftDirty = true;
    batch(() => {
      if (hadDraft) draftSig('');
      if (untrack(rawSuggestions).length > 0) rawSuggestions(EMPTY_STRINGS);
      if (untrack(rawActiveSuggestion) !== null) rawActiveSuggestion(null);
      if (untrack(suggestionsDismissedSig)) suggestionsDismissedSig(false);
      if (!untrack(editingSig)) editingSig(true);
    });
    if (!isIdle) {
      lastSuggestSyncedQuery = '';
      emitIntent({ kind: 'replace', route: 'search' });
    } else if (needsHostClear) {
      lastSuggestSyncedQuery = '';
      emitIntent({ kind: 'searchAction', op: 'syncQueryForSuggest', query: '' });
    }
  }

  function selectTab(tab: SearchTabId): void {
    const normalized = normalizeSearchTab(tab);
    if (normalized === untrack(activeTab)) {
      return;
    }
    if (untrack(userFiltersOpen) !== null) {
      userFiltersOpen(null);
    }
    emitIntent({ kind: 'searchAction', op: 'selectTab', tab: normalized });
  }

  function toggleFilters(open?: boolean): void {
    if (!untrack(hasFilters)) {
      return;
    }
    const nextOpen = open !== undefined ? Boolean(open) : !untrack(filtersOpen);
    userFiltersOpen(nextOpen);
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
    const prevDismissed = untrack(suggestionsDismissedSig);
    suggestionsDismissedSig(true);
    localDraftDirty = false;
    const res = emitIntent({ kind: 'searchAction', op: 'selectKeyword', keyword: trimmed });
    if (isUiIntentEmitResult(res) && !res.ok) {
      suggestionsDismissedSig(prevDismissed);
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
    batch(() => {
      if (!untrack(suggestionsDismissedSig)) {
        suggestionsDismissedSig(true);
      }
      if (untrack(rawActiveSuggestion) !== null) {
        rawActiveSuggestion(null);
      }
    });
  }

  function openDirectJump(overrideQuery?: string): void {
    const jump = untrack(directJump);
    if (jump !== null && jump.busy) return;
    const raw =
      overrideQuery !== undefined
        ? overrideQuery
        : untrack(draftSig).trim().length > 0
          ? untrack(draftSig)
          : (untrack(linkFallback)?.query ?? untrack(rawQuery));
    const bounded = clampUnicodeChars(raw, UI_INTENT_LIMITS.editDraft);
    emitIntent({ kind: 'searchAction', op: 'openDirectJump', query: bounded });
  }

  function editLinkQuery(): void {
    const target = untrack(linkFallback)?.query || untrack(rawQuery);
    const bounded = clampUnicodeChars(target, UI_INTENT_LIMITS.editDraft);
    localDraftDirty = true;
    batch(() => {
      draftSig(bounded);
      editingSig(true);
      suggestionsDismissedSig(false);
    });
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
    const targetIdx = Math.floor(index);
    const card = untrack(videos).find((c) => c.index === targetIdx);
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
      anchor,
      emitIntent,
      onQueryFacts: (videoId) =>
        emitIntent({ kind: 'searchAction', op: 'queryCardFacts', videoId }),
      onQueueNext: (videoId) => emitIntent({ kind: 'searchAction', op: 'queueNext', videoId }),
      onEnqueue: (videoId) => emitIntent({ kind: 'searchAction', op: 'enqueue', videoId }),
      onAddWatchLater: (videoId, aid) =>
        emitIntent({
          kind: 'searchAction',
          op: 'addWatchLater',
          videoId,
          ...(aid != null ? { aid } : {}),
        }),
      onRemoveWatchLater: (videoId, aid) =>
        emitIntent({
          kind: 'searchAction',
          op: 'removeWatchLater',
          videoId,
          ...(aid != null ? { aid } : {}),
        }),
      onOpenAuthor: openResultAuthor,
      onBlockAuthor: (videoId) => emitIntent({ kind: 'searchAction', op: 'blockAuthor', videoId }),
      onUnblockAuthor: (videoId) =>
        emitIntent({ kind: 'searchAction', op: 'unblockAuthor', videoId }),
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

  if (resolved.initial !== undefined && resolved.initial !== null) {
    sync(resolved.initial, resolved.initialLoadFailure);
  } else if (resolved.initialLoadFailure !== undefined) {
    const normalized = normalizeLoadFailure(resolved.initialLoadFailure);
    if (!sameLoadFailure(untrack(rawLoadFailure), normalized)) {
      rawLoadFailure(normalized);
    }
  }

  return {
    flight,
    syncRoute(route, reduced, results) {
      flight.syncRoute(
        route,
        reduced,
        results,
        untrack(query),
        untrack(draft),
        untrack(showSubmitButton),
      );
    },
    headerHideSlot: () => headerHideSlot(),
    bindHeaderHideSlot(slot) {
      headerHideSlot(slot);
      return () => {
        if (untrack(headerHideSlot) === slot) headerHideSlot(null);
      };
    },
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
    routeFilterOpen,
    filtersOpen,
    filterDisclosure,
    hasFilters,
    hasActiveFilters,
    filterRows,
    resetLabel,
    resetEmptyLabel,
    total,
    unit,
    busyText,
    statusText,
    emptyText,
    followOffLabel,
    followOnLabel,
    loading,
    pending,
    hasMore,
    historyEnabled,
    showDiscovery,
    history,
    hot,
    suggestions,
    activeSuggestion,
    suggestionsDismissed,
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
    reset,
    setDraft,
    syncDraftFromHost,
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
