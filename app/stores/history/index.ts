import { batch, computed, signal, untrack, type Accessor } from '@lim/signals-runtime';
import type { IconName } from '../../components/icons/lucide';
import type { MenuItemSpec } from '../../components/Menu';
import {
  normalizeLoadFailure,
  sameLoadFailure,
  type LoadFailure,
  type LoadFailurePhase,
} from '../../contracts/loadFailure';
import type { HistoryBusinessId, HistoryProjection } from '../../contracts/history';
import type { LibraryVideoItemProjection } from '../../contracts/library';
import {
  UI_INTENT_LIMITS,
  clampUnicodeChars,
  emitUiIntent,
  type AnchorBoxTuple,
  type UiIntentEmitter,
} from '../../native/uiIntents';
import {
  canOpenLibraryAuthor,
  hasLibraryCardMenu,
  openLibraryCardMenu,
} from '../../features/videoCard/libraryMenu';
import {
  chunkIntoRows,
  clamp01,
  sanitizeCount,
  sanitizeNonNegative,
} from '../../utils/collections';
import { computeHistoryDateBucket, formatDurationMs, formatHistoryTime } from '../../utils/format';
import type { TsOverlayStore } from '../overlay';

export type {
  HistoryBusinessId,
  HistoryProjection,
  LibraryVideoItemProjection,
  LoadFailure,
  LoadFailurePhase,
};

export type HistoryTabId = 'local' | 'cloud';
export type HistoryDateBucket = 0 | 1 | 2 | 3;
export type HistoryListMode = 'skeleton' | 'empty' | 'items';

export interface HistoryGateView {
  readonly icon: IconName;
  readonly title: string;
  readonly hint: string;
  readonly buttonLabel: string;
}

export interface HistoryTopTabItem {
  readonly id: HistoryTabId;
  readonly label: string;
  readonly active: boolean;
}

export interface HistoryBusinessFilterItem {
  readonly id: HistoryBusinessId;
  readonly label: string;
  readonly active: boolean;
}

export interface HistoryVideoItem extends LibraryVideoItemProjection {
  readonly canOpenAuthor: boolean;
  readonly hasMenu: boolean;
  readonly isLive: boolean;
  readonly isArticle: boolean;
  readonly durationText: string;
  readonly statusText: string;
  readonly timeText: string;
  readonly progress: number | null;
  readonly dateBucket: HistoryDateBucket;
  readonly displayAuthor: string;
}

export interface HistoryGroupHeaderRow {
  readonly kind: 'groupHeader';
  readonly key: string;
  readonly bucket: HistoryDateBucket;
  readonly label: string;
  readonly count: number;
  readonly isFirst: boolean;
}

export interface HistoryVideoRow {
  readonly kind: 'videoRow';
  readonly key: string;
  readonly bucket: HistoryDateBucket | null;
  readonly rowIndex: number;
  readonly isFirstInGroup: boolean;
  readonly items: readonly HistoryVideoItem[];
}

export type HistoryVirtualRow = HistoryGroupHeaderRow | HistoryVideoRow;

export interface HistoryStoreDeps {
  readonly emitIntent?: UiIntentEmitter | undefined;
  readonly queueVisible?: (() => boolean) | undefined;
  readonly overlay?: TsOverlayStore | undefined;
}

export const HISTORY_LOCAL_MAX_WIDTH = 976;
export const HISTORY_CLOUD_MAX_WIDTH = 1248;
export const HISTORY_MOBILE_BREAKPOINT = 600;
export const HISTORY_GRID_MIN_CARD_WIDTH = 216;
export const HISTORY_GRID_COLUMN_GAP = 20;

export const DEFAULT_HISTORY_GROUP_LABELS: readonly [string, string, string, string] =
  Object.freeze(['今天', '昨天', '本周', '更早'] as const);

export const HISTORY_AUTH_GATE: HistoryGateView = Object.freeze({
  icon: 'history',
  title: '未登录 B 站账号',
  hint: '登录后同步查看 B 站云端观看历史，支持跨设备断点续播。',
  buttonLabel: '去登录',
});

const DEFAULT_LOCAL_TOP_TABS: readonly HistoryTopTabItem[] = Object.freeze([
  { id: 'local', label: '本地', active: true },
  { id: 'cloud', label: 'B 站云端', active: false },
]);

const DEFAULT_CLOUD_TOP_TABS: readonly HistoryTopTabItem[] = Object.freeze([
  { id: 'local', label: '本地', active: false },
  { id: 'cloud', label: 'B 站云端', active: true },
]);

const BUSINESS_SPECS: readonly {
  readonly id: HistoryBusinessId;
  readonly label: string;
  readonly emptyLabel: string;
}[] = Object.freeze([
  { id: 'all', label: '全部', emptyLabel: '云端' },
  { id: 'archive', label: '视频', emptyLabel: '视频' },
  { id: 'pgc', label: '番剧', emptyLabel: '番剧与影视' },
  { id: 'live', label: '直播', emptyLabel: '直播' },
]);

const EMPTY_RAW_ITEMS: readonly LibraryVideoItemProjection[] = Object.freeze([]);
const EMPTY_BUSINESS_FILTERS: readonly HistoryBusinessFilterItem[] = Object.freeze([]);

export const DEFAULT_HISTORY_PROJECTION: HistoryProjection = Object.freeze({
  cloud: false,
  authRequired: false,
  loading: false,
  pending: false,
  hasMore: false,
  query: '',
  activeBusiness: 'all',
  totalRecords: 0,
  paused: false,
  shadowError: false,
  hasPausedState: false,
  items: EMPTY_RAW_ITEMS,
  coarse: false,
  initialScrollY: 0,
});

export interface HistoryStore {
  readonly cloud: Accessor<boolean>;
  readonly authRequired: Accessor<boolean>;
  readonly activeTab: Accessor<HistoryTabId>;
  readonly gate: Accessor<HistoryGateView | null>;
  readonly isGated: Accessor<boolean>;
  readonly topTabs: Accessor<readonly HistoryTopTabItem[]>;
  readonly loading: Accessor<boolean>;
  readonly pending: Accessor<boolean>;
  readonly hasMore: Accessor<boolean>;
  readonly query: Accessor<string>;
  readonly searching: Accessor<boolean>;
  readonly showSearch: Accessor<boolean>;
  readonly placeholder: Accessor<string>;
  readonly totalRecords: Accessor<number>;
  readonly countText: Accessor<string>;
  readonly canClearLocal: Accessor<boolean>;
  readonly activeBusiness: Accessor<HistoryBusinessId>;
  readonly businessFilters: Accessor<readonly HistoryBusinessFilterItem[]>;
  readonly hasCloudMenu: Accessor<boolean>;
  readonly paused: Accessor<boolean>;
  readonly shadowError: Accessor<boolean>;
  readonly hasPausedState: Accessor<boolean>;
  readonly pausedLabel: Accessor<string>;
  readonly resumeLabel: Accessor<string>;
  readonly searchBannerText: Accessor<string>;
  readonly resetLabel: Accessor<string | null>;
  readonly emptyText: Accessor<string>;
  readonly footerText: Accessor<string>;
  readonly groupLabels: Accessor<readonly [string, string, string, string]>;
  readonly items: Accessor<readonly HistoryVideoItem[]>;
  readonly coarse: Accessor<boolean>;
  readonly initialScrollY: Accessor<number>;
  readonly mode: Accessor<HistoryListMode>;
  readonly maxContentWidth: Accessor<number>;
  readonly loadFailure: Accessor<LoadFailure | null>;
  sync(input: HistoryProjection | null | undefined, loadFailure?: LoadFailure | null): void;
  reset(): void;
  retry(phase?: LoadFailurePhase): void;
  switchTab(tab: HistoryTabId): void;
  selectBusiness(business: HistoryBusinessId): void;
  setQuery(query: string): void;
  promptSearch(): void;
  clearSearch(): void;
  clearLocal(): void;
  clearLocalHistory(): void;
  openCloudMenu(anchor?: AnchorBoxTuple): void;
  resumeCloudHistory(): void;
  retryCloudShadow(): void;
  openItem(id: string): void;
  openAuthor(mid: string): void;
  removeItem(id: string): void;
  openItemMenu(id: string, anchor?: AnchorBoxTuple): void;
  loadMore(): void;
  goLogin(): void;
}

export function normalizeHistoryBusiness(raw: unknown): HistoryBusinessId {
  switch (raw) {
    case 'archive':
    case 'pgc':
    case 'live':
      return raw;
    default:
      return 'all';
  }
}

export function normalizeHistoryDateBucket(raw: unknown): HistoryDateBucket {
  if (raw === 0 || raw === 1 || raw === 2 || raw === 3) {
    return raw;
  }
  return 3;
}

/**
 * Stable descending sort by `order` over projected history entries.
 */
export function sortHistoryItems(
  items: readonly LibraryVideoItemProjection[],
): readonly LibraryVideoItemProjection[] {
  if (items.length <= 1) return items;
  return items
    .map((item, position) => ({ item, position }))
    .sort((a, b) => {
      const diff = b.item.order - a.item.order;
      return diff !== 0 ? diff : a.position - b.position;
    })
    .map((entry) => entry.item);
}

/**
 * Formats a raw `LibraryVideoItemProjection` into display fields for History cards.
 */
export function formatHistoryVideoItem(
  item: LibraryVideoItemProjection,
  searching: boolean,
  now?: Date,
): HistoryVideoItem {
  const invalid = item.unavailable;
  const isLive = item.business === 'live';
  const isArticle = item.business === 'article';

  let progress: number | null = null;
  if (!invalid && !isLive && !isArticle && item.durationMs > 0) {
    if (item.watched || item.positionMs + 1500 >= item.durationMs) {
      progress = 1;
    } else if (item.positionMs > 0) {
      progress = clamp01(item.positionMs / item.durationMs);
    }
  }

  const durationText =
    !invalid && !isLive && !isArticle && item.durationMs > 0
      ? formatDurationMs(item.durationMs)
      : '';

  let displayAuthor = item.author.trim();
  if (item.business === 'pgc') {
    const subtitle = [item.badge.trim(), item.showTitle.trim()].filter(Boolean).join(' · ');
    if (subtitle.length > 0) {
      displayAuthor = subtitle;
    }
  }

  let statusText = '';
  if (!invalid) {
    if (isLive) {
      statusText = '';
    } else if (isArticle) {
      statusText = '专栏文章';
    } else if (item.watched || (item.durationMs > 0 && item.positionMs + 1500 >= item.durationMs)) {
      statusText = '已看完';
    } else if (item.positionMs <= 0) {
      statusText = '刚刚开始';
    } else {
      statusText = `看到 ${formatDurationMs(item.positionMs)}`;
    }
  }

  const timeText = formatHistoryTime(item.watchedAtMs, searching, now);
  const dateBucket = computeHistoryDateBucket(item.watchedAtMs, now);

  return {
    ...item,
    canOpenAuthor: canOpenLibraryAuthor(item, 'history'),
    hasMenu: hasLibraryCardMenu(item),
    isLive,
    isArticle,
    durationText,
    statusText,
    timeText,
    progress,
    dateBucket,
    displayAuthor,
  };
}

export function computeHistoryColumns(viewportWidth: number, contentWidth: number): number {
  if (!Number.isFinite(viewportWidth) || viewportWidth <= HISTORY_MOBILE_BREAKPOINT) {
    return 1;
  }
  if (!Number.isFinite(contentWidth) || contentWidth <= 0) {
    return 1;
  }
  return Math.max(
    1,
    Math.floor(
      (contentWidth + HISTORY_GRID_COLUMN_GAP) /
        (HISTORY_GRID_MIN_CARD_WIDTH + HISTORY_GRID_COLUMN_GAP),
    ),
  );
}

/**
 * Pure virtual-row slicer mapping flat history items into `VirtualList` rows.
 *
 * - Non-search mode (`!searching`): partitions items into the 4 date buckets
 *   (`0: 今天` / `1: 昨天` / `2: 本周` / `3: 更早`), omitting empty buckets,
 *   emitting a `groupHeader` followed by `columns`-wide `videoRow` chunks per bucket.
 * - Search mode (`searching`): emits `columns`-wide `videoRow` chunks directly.
 */
export function buildHistoryVirtualRows(
  items: readonly HistoryVideoItem[],
  groupLabels: readonly [string, string, string, string],
  searching: boolean,
  columns: number,
): readonly HistoryVirtualRow[] {
  if (items.length === 0) {
    return [];
  }
  const cols = Number.isFinite(columns) ? Math.max(1, Math.floor(columns)) : 1;

  if (searching) {
    return chunkIntoRows(items, cols).map((chunk, rowIndex) => ({
      kind: 'videoRow' as const,
      key: `search:${rowIndex}`,
      bucket: null,
      rowIndex,
      isFirstInGroup: rowIndex === 0,
      items: chunk,
    }));
  }

  const buckets: [HistoryVideoItem[], HistoryVideoItem[], HistoryVideoItem[], HistoryVideoItem[]] =
    [[], [], [], []];

  for (let i = 0; i < items.length; i++) {
    const item = items[i]!;
    const bucket = normalizeHistoryDateBucket(item.dateBucket);
    buckets[bucket].push(item);
  }

  const rows: HistoryVirtualRow[] = [];
  let isFirst = true;
  for (let b = 0; b < 4; b++) {
    const bucket = b as HistoryDateBucket;
    const list = buckets[bucket];
    if (list.length === 0) continue;

    const label = groupLabels[bucket] ?? DEFAULT_HISTORY_GROUP_LABELS[bucket];
    rows.push({
      kind: 'groupHeader',
      key: `group:${bucket}`,
      bucket,
      label,
      count: list.length,
      isFirst,
    });
    isFirst = false;

    const chunks = chunkIntoRows(list, cols);
    for (let rowIndex = 0; rowIndex < chunks.length; rowIndex++) {
      rows.push({
        kind: 'videoRow',
        key: `row:${bucket}:${rowIndex}`,
        bucket,
        rowIndex,
        isFirstInGroup: rowIndex === 0,
        items: chunks[rowIndex]!,
      });
    }
  }

  return rows;
}

function sameVideoItem(a: LibraryVideoItemProjection, b: LibraryVideoItemProjection): boolean {
  return (
    a.index === b.index &&
    a.id === b.id &&
    a.mediaKey === b.mediaKey &&
    a.coverAsset === b.coverAsset &&
    a.title === b.title &&
    a.author === b.author &&
    a.authorId === b.authorId &&
    a.durationMs === b.durationMs &&
    a.positionMs === b.positionMs &&
    a.playCount === b.playCount &&
    a.watchedAtMs === b.watchedAtMs &&
    a.order === b.order &&
    a.business === b.business &&
    a.badge === b.badge &&
    a.showTitle === b.showTitle &&
    a.watched === b.watched &&
    a.unavailable === b.unavailable &&
    a.liveOnline === b.liveOnline &&
    a.canOpen === b.canOpen &&
    a.canPlay === b.canPlay &&
    a.canOrganize === b.canOrganize &&
    a.canRemove === b.canRemove
  );
}

function sameVideoItems(
  a: readonly LibraryVideoItemProjection[],
  b: readonly LibraryVideoItemProjection[],
): boolean {
  if (a === b) return true;
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i++) {
    if (!sameVideoItem(a[i]!, b[i]!)) {
      return false;
    }
  }
  return true;
}

export function createHistoryStore(
  deps?: HistoryStoreDeps | UiIntentEmitter,
  initial?: HistoryProjection | null,
  initialFailure?: LoadFailure | null,
): HistoryStore {
  const resolvedDeps: HistoryStoreDeps =
    typeof deps === 'function' ? { emitIntent: deps } : (deps ?? {});
  const emitIntent = resolvedDeps.emitIntent ?? emitUiIntent;
  const readQueueVisible = resolvedDeps.queueVisible;
  const overlay = resolvedDeps.overlay;
  const queueVisible = computed<boolean>(() => Boolean(readQueueVisible?.() ?? false));

  const cloudSig = signal<boolean>(DEFAULT_HISTORY_PROJECTION.cloud);
  const authRequiredSig = signal<boolean>(DEFAULT_HISTORY_PROJECTION.authRequired);
  const loadingSig = signal<boolean>(DEFAULT_HISTORY_PROJECTION.loading);
  const pendingSig = signal<boolean>(DEFAULT_HISTORY_PROJECTION.pending);
  const hasMoreSig = signal<boolean>(DEFAULT_HISTORY_PROJECTION.hasMore);
  const querySig = signal<string>(DEFAULT_HISTORY_PROJECTION.query);
  const activeBusinessSig = signal<HistoryBusinessId>(DEFAULT_HISTORY_PROJECTION.activeBusiness);
  const rawTotalRecordsSig = signal<number>(DEFAULT_HISTORY_PROJECTION.totalRecords);
  const pausedSig = signal<boolean>(DEFAULT_HISTORY_PROJECTION.paused);
  const shadowErrorSig = signal<boolean>(DEFAULT_HISTORY_PROJECTION.shadowError);
  const hasPausedStateSig = signal<boolean>(DEFAULT_HISTORY_PROJECTION.hasPausedState);
  const rawItemsSig = signal<readonly LibraryVideoItemProjection[]>(EMPTY_RAW_ITEMS);
  const coarseSig = signal<boolean>(DEFAULT_HISTORY_PROJECTION.coarse);
  const initialScrollYSig = signal<number>(DEFAULT_HISTORY_PROJECTION.initialScrollY);
  const loadFailureSig = signal<LoadFailure | null>(normalizeLoadFailure(initialFailure));

  let loadMoreInFlight = false;

  const cloud = computed<boolean>(() => cloudSig());
  const authRequired = computed<boolean>(() => authRequiredSig());
  const activeTab = computed<HistoryTabId>(() => (cloudSig() ? 'cloud' : 'local'));
  const gate = computed<HistoryGateView | null>(() =>
    authRequiredSig() ? HISTORY_AUTH_GATE : null,
  );
  const isGated = computed<boolean>(() => authRequiredSig());
  const topTabs = computed<readonly HistoryTopTabItem[]>(() =>
    cloudSig() ? DEFAULT_CLOUD_TOP_TABS : DEFAULT_LOCAL_TOP_TABS,
  );
  const loading = computed<boolean>(() => !authRequiredSig() && loadingSig());
  const pending = computed<boolean>(() => pendingSig());
  const hasMore = computed<boolean>(() => !authRequiredSig() && hasMoreSig());
  const query = computed<string>(() => (authRequiredSig() ? '' : querySig()));
  const trimmedQuery = computed<string>(() => query().trim());
  const filtered = computed<boolean>(() => trimmedQuery().length > 0);
  const searching = computed<boolean>(() => cloudSig() && !authRequiredSig() && filtered());
  const totalRecords = computed<number>(() => {
    if (authRequiredSig()) return 0;
    return Math.max(rawTotalRecordsSig(), rawItemsSig().length);
  });
  const countText = computed<string>(() => {
    const count = totalRecords();
    return count > 0 ? `${count} 条记录` : '';
  });
  const showSearch = computed<boolean>(
    () => !authRequiredSig() && (cloudSig() || totalRecords() >= 10 || filtered()),
  );
  const placeholder = computed<string>(() => (cloudSig() ? '搜索 B 站云端历史…' : '搜索历史记录'));
  const canClearLocal = computed<boolean>(
    () => !authRequiredSig() && !cloudSig() && totalRecords() > 0,
  );
  const activeBusiness = computed<HistoryBusinessId>(() => activeBusinessSig());
  const businessFilters = computed<readonly HistoryBusinessFilterItem[]>(() => {
    if (!cloudSig() || authRequiredSig()) {
      return EMPTY_BUSINESS_FILTERS;
    }
    const active = activeBusinessSig();
    return BUSINESS_SPECS.map((spec) => ({
      id: spec.id,
      label: spec.label,
      active: spec.id === active,
    }));
  });
  const hasCloudMenu = computed<boolean>(() => !authRequiredSig() && cloudSig());
  const paused = computed<boolean>(() => !authRequiredSig() && cloudSig() && pausedSig());
  const shadowError = computed<boolean>(() => !authRequiredSig() && cloudSig() && shadowErrorSig());
  const hasPausedState = computed<boolean>(
    () => !authRequiredSig() && cloudSig() && hasPausedStateSig(),
  );
  const pausedLabel = computed<string>(() => '已暂停记录 B 站云端观看历史');
  const resumeLabel = computed<string>(() => '恢复记录');
  const searchBannerText = computed<string>(() =>
    searching() ? `关键词“${trimmedQuery()}”的云端历史结果` : '',
  );
  const resetLabel = computed<string | null>(() => {
    if (authRequiredSig() || !filtered()) return null;
    return cloudSig() ? '清除搜索' : '清除筛选';
  });
  const emptyText = computed<string>(() => {
    if (authRequiredSig()) return '';
    if (searching()) {
      return `未找到与“${trimmedQuery()}”匹配的云端历史记录。`;
    }
    if (cloudSig()) {
      const biz =
        BUSINESS_SPECS.find((spec) => spec.id === activeBusinessSig()) ?? BUSINESS_SPECS[0]!;
      return `暂无${biz.emptyLabel}观看历史`;
    }
    if (filtered()) {
      return '没有找到匹配的观看记录';
    }
    return '还没有观看历史';
  });
  const footerText = computed<string>(() => {
    if (authRequiredSig() || !cloudSig()) return '';
    return searching() ? '已显示全部搜索结果' : '已显示全部云端历史';
  });
  const groupLabels = computed<readonly [string, string, string, string]>(
    () => DEFAULT_HISTORY_GROUP_LABELS,
  );

  const items = computed<readonly HistoryVideoItem[]>(() => {
    if (authRequiredSig()) return [];
    const sorted = sortHistoryItems(rawItemsSig());
    const isSearching = searching();
    return sorted.map((entry) => formatHistoryVideoItem(entry, isSearching));
  });

  const coarse = computed<boolean>(() => coarseSig());
  const initialScrollY = computed<number>(() => initialScrollYSig());

  const mode = computed<HistoryListMode>(() => {
    if (items().length > 0) return 'items';
    return loading() ? 'skeleton' : 'empty';
  });

  const maxContentWidth = computed<number>(() =>
    cloudSig() ? HISTORY_CLOUD_MAX_WIDTH : HISTORY_LOCAL_MAX_WIDTH,
  );
  const loadFailure = computed<LoadFailure | null>(() => loadFailureSig());

  function sync(
    input: HistoryProjection | null | undefined,
    rawLoadFailure?: LoadFailure | null,
  ): void {
    const src = input ?? DEFAULT_HISTORY_PROJECTION;
    const nextCloud = Boolean(src.cloud);
    const nextAuthRequired = Boolean(src.authRequired);
    const nextLoading = !nextAuthRequired && Boolean(src.loading);
    const nextPending = Boolean(src.pending);
    const nextHasMore = !nextAuthRequired && Boolean(src.hasMore);
    const nextQuery = nextAuthRequired ? '' : (src.query ?? '');
    const nextActiveBusiness = normalizeHistoryBusiness(src.activeBusiness);
    const nextTotalRecords = nextAuthRequired ? 0 : sanitizeCount(src.totalRecords);
    const nextPaused = !nextAuthRequired && nextCloud && Boolean(src.paused);
    const nextShadowError = !nextAuthRequired && nextCloud && Boolean(src.shadowError);
    const nextHasPausedState = !nextAuthRequired && nextCloud && Boolean(src.hasPausedState);
    const nextItems =
      nextAuthRequired || src.items.length === 0 ? EMPTY_RAW_ITEMS : src.items.slice();
    const nextCoarse = Boolean(src.coarse);
    const nextInitialScrollY = sanitizeNonNegative(src.initialScrollY);
    const nextLoadFailure = normalizeLoadFailure(rawLoadFailure);

    loadMoreInFlight = false;

    batch(() => {
      if (untrack(cloudSig) !== nextCloud) cloudSig(nextCloud);
      if (untrack(authRequiredSig) !== nextAuthRequired) authRequiredSig(nextAuthRequired);
      if (untrack(loadingSig) !== nextLoading) loadingSig(nextLoading);
      if (untrack(pendingSig) !== nextPending) pendingSig(nextPending);
      if (untrack(hasMoreSig) !== nextHasMore) hasMoreSig(nextHasMore);
      if (untrack(querySig) !== nextQuery) querySig(nextQuery);
      if (untrack(activeBusinessSig) !== nextActiveBusiness) activeBusinessSig(nextActiveBusiness);
      if (untrack(rawTotalRecordsSig) !== nextTotalRecords) rawTotalRecordsSig(nextTotalRecords);
      if (untrack(pausedSig) !== nextPaused) pausedSig(nextPaused);
      if (untrack(shadowErrorSig) !== nextShadowError) shadowErrorSig(nextShadowError);
      if (untrack(hasPausedStateSig) !== nextHasPausedState) hasPausedStateSig(nextHasPausedState);
      if (!sameVideoItems(untrack(rawItemsSig), nextItems)) rawItemsSig(nextItems);
      if (untrack(coarseSig) !== nextCoarse) coarseSig(nextCoarse);
      if (untrack(initialScrollYSig) !== nextInitialScrollY) {
        initialScrollYSig(nextInitialScrollY);
      }
      if (!sameLoadFailure(untrack(loadFailureSig), nextLoadFailure)) {
        loadFailureSig(nextLoadFailure);
      }
    });
  }

  function reset(): void {
    sync(DEFAULT_HISTORY_PROJECTION, null);
  }

  function retry(phase?: LoadFailurePhase): void {
    emitIntent({ kind: 'retry', ...(phase ? { phase } : {}) });
  }

  function findItemById(id: string): HistoryVideoItem | undefined {
    const trimmed = id.trim();
    if (trimmed.length === 0) return undefined;
    return untrack(items).find((entry) => entry.id === trimmed);
  }

  function switchTab(tab: HistoryTabId): void {
    const target: HistoryTabId = tab === 'cloud' ? 'cloud' : 'local';
    if ((target === 'cloud') === untrack(cloudSig)) {
      return;
    }
    emitIntent({ kind: 'historyAction', op: 'switchTab', tab: target });
  }

  function selectBusiness(business: HistoryBusinessId): void {
    if (!untrack(cloudSig) || untrack(authRequiredSig)) {
      return;
    }
    const target = normalizeHistoryBusiness(business);
    if (target === untrack(activeBusinessSig)) {
      return;
    }
    emitIntent({ kind: 'historyAction', op: 'selectBusiness', business: target });
  }

  function setQuery(nextQuery: string): void {
    const bounded = clampUnicodeChars(nextQuery, UI_INTENT_LIMITS.historyQuery);
    emitIntent({ kind: 'historyAction', op: 'setQuery', query: bounded });
  }

  function promptSearch(): void {
    if (overlay === undefined || untrack(authRequiredSig)) {
      return;
    }
    overlay.openInput({
      title: '搜索历史记录',
      label: '输入标题或 UP 主名称',
      placeholder: untrack(placeholder),
      initialValue: untrack(querySig),
      confirmLabel: '搜索',
      maxLength: UI_INTENT_LIMITS.historyQuery,
      onSubmit: (value) => {
        const trimmed = value.trim();
        if (trimmed.length === 0) {
          clearSearch();
        } else {
          setQuery(trimmed);
        }
      },
    });
  }

  function clearSearch(): void {
    emitIntent({ kind: 'historyAction', op: 'clearSearch' });
  }

  function clearLocal(): void {
    if (untrack(cloudSig) || !untrack(canClearLocal) || untrack(pendingSig)) {
      return;
    }
    if (overlay === undefined) {
      return;
    }
    overlay.openConfirm({
      title: '清空本地历史',
      message: '清空这台设备上的全部观看记录？',
      confirmLabel: '清空',
      danger: true,
      onConfirm: () => {
        emitIntent({ kind: 'historyAction', op: 'clearLocalHistory' });
      },
    });
  }

  function openCloudMenu(anchor?: AnchorBoxTuple): void {
    if (!untrack(cloudSig) || !untrack(hasCloudMenu) || overlay === undefined) {
      return;
    }
    const actions: Array<{ readonly spec: MenuItemSpec; readonly run: () => void }> = [];

    if (untrack(shadowErrorSig)) {
      actions.push({
        spec: {
          key: 'retryShadow',
          label: '无法读取云端记录状态，重试',
          icon: 'refresh',
        },
        run: () => {
          retryCloudShadow();
        },
      });
    }

    if (untrack(hasPausedStateSig)) {
      const isPaused = untrack(pausedSig);
      actions.push({
        spec: {
          key: 'togglePaused',
          label: isPaused ? '恢复云端历史记录' : '暂停云端历史记录',
          icon: isPaused ? 'play' : 'pause',
          toggle: true,
          selected: isPaused,
          subtitle: '开启后不再同步新播放',
        },
        run: () => {
          emitIntent({ kind: 'historyAction', op: 'setCloudPaused', paused: !isPaused });
        },
      });
    }

    actions.push({
      spec: {
        key: 'clearCloud',
        label: '清空 B 站云端历史',
        icon: 'trash',
        danger: true,
        ...(actions.length > 0 ? { group: 1 } : {}),
      },
      run: () => {
        overlay.openConfirm({
          title: '清空 B 站云端历史',
          message: '清空 B 站账号下的全部观看历史？其他设备上的云端记录也会删除。',
          confirmLabel: '清空',
          danger: true,
          onConfirm: () => {
            emitIntent({ kind: 'historyAction', op: 'clearCloudHistory' });
          },
        });
      },
    });

    overlay.openMenu({
      kind: 'history',
      items: actions.map((entry) => entry.spec),
      anchor: anchor ?? [0, 0, 44, 44],
      onSelect: (index) => {
        actions[index]?.run();
      },
    });
  }

  function resumeCloudHistory(): void {
    if (!untrack(cloudSig) || !untrack(paused) || untrack(pendingSig)) {
      return;
    }
    emitIntent({ kind: 'historyAction', op: 'resumeCloudHistory' });
  }

  function retryCloudShadow(): void {
    if (!untrack(cloudSig) || untrack(pendingSig)) {
      return;
    }
    emitIntent({ kind: 'historyAction', op: 'retryCloudShadow' });
  }

  function openItem(id: string): void {
    const item = findItemById(id);
    if (item === undefined || item.unavailable || !item.canOpen) {
      return;
    }
    emitIntent({ kind: 'historyAction', op: 'openItem', id: item.id });
  }

  function openAuthor(mid: string): void {
    const normalized = mid.trim();
    if (normalized.length === 0) {
      return;
    }
    emitIntent({ kind: 'historyAction', op: 'openAuthor', mid: normalized });
  }

  function removeItem(id: string): void {
    if (untrack(pendingSig)) {
      return;
    }
    const item = findItemById(id);
    if (item === undefined || !item.canRemove) {
      return;
    }
    emitIntent({ kind: 'historyAction', op: 'removeItem', id: item.id });
  }

  function openItemMenu(id: string, anchor?: AnchorBoxTuple): void {
    const item = findItemById(id);
    if (item === undefined || !item.hasMenu) {
      return;
    }
    const isCloud = untrack(cloudSig);
    openLibraryCardMenu({
      overlay,
      item,
      source: 'history',
      remove: isCloud ? 'cloudHistory' : 'localHistory',
      queueVisible: untrack(queueVisible),
      anchor,
      onQueueNext: () => {
        emitIntent({ kind: 'historyAction', op: 'queueNext', id: item.id });
      },
      onEnqueue: () => {
        emitIntent({ kind: 'historyAction', op: 'enqueue', id: item.id });
      },
      onAddWatchLater: () => {
        emitIntent({ kind: 'historyAction', op: 'addWatchLater', id: item.id });
      },
      onOpenAuthor: () => {
        openAuthor(item.authorId);
      },
      onBlockAuthor: () => {
        emitIntent({ kind: 'historyAction', op: 'blockAuthor', id: item.id });
      },
      onRemove: () => {
        removeItem(item.id);
      },
    });
  }

  function loadMore(): void {
    if (
      loadMoreInFlight ||
      !untrack(cloudSig) ||
      untrack(authRequiredSig) ||
      !untrack(hasMoreSig) ||
      untrack(loadingSig) ||
      untrack(pendingSig) ||
      untrack(loadFailureSig)?.phase === 'append' ||
      untrack(rawItemsSig).length === 0
    ) {
      return;
    }
    loadMoreInFlight = true;
    emitIntent({ kind: 'historyAction', op: 'loadMore' });
  }

  function goLogin(): void {
    emitIntent({ kind: 'historyAction', op: 'goLogin' });
  }

  if (initial !== undefined && initial !== null) {
    sync(initial, initialFailure);
  }

  return {
    cloud,
    authRequired,
    activeTab,
    gate,
    isGated,
    topTabs,
    loading,
    pending,
    hasMore,
    query,
    searching,
    showSearch,
    placeholder,
    totalRecords,
    countText,
    canClearLocal,
    activeBusiness,
    businessFilters,
    hasCloudMenu,
    paused,
    shadowError,
    hasPausedState,
    pausedLabel,
    resumeLabel,
    searchBannerText,
    resetLabel,
    emptyText,
    footerText,
    groupLabels,
    items,
    coarse,
    initialScrollY,
    mode,
    maxContentWidth,
    loadFailure,
    sync,
    reset,
    retry,
    switchTab,
    selectBusiness,
    setQuery,
    promptSearch,
    clearSearch,
    clearLocal,
    clearLocalHistory: clearLocal,
    openCloudMenu,
    resumeCloudHistory,
    retryCloudShadow,
    openItem,
    openAuthor,
    removeItem,
    openItemMenu,
    loadMore,
    goLogin,
  };
}
