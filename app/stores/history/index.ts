import { batch, computed, signal, untrack, type Accessor } from '@lim/signals-runtime';
import {
  normalizeLoadFailure,
  sameLoadFailure,
  type LoadFailure,
  type LoadFailurePhase,
} from '../../contracts/loadFailure';
import type {
  HistoryBusinessId,
  HistoryProjection,
  LibraryGateProjection,
  LibraryVideoItemProjection,
} from '../../contracts/m4';
import {
  UI_INTENT_LIMITS,
  clampUnicodeChars,
  emitUiIntent,
  type AnchorBoxTuple,
  type UiIntentEmitter,
} from '../../native/uiIntents';

export type {
  HistoryBusinessId,
  HistoryProjection,
  LibraryGateProjection,
  LibraryVideoItemProjection,
  LoadFailure,
  LoadFailurePhase,
};

export type HistoryTabId = 'local' | 'cloud';
export type HistoryDateBucket = 0 | 1 | 2 | 3;
export type HistoryListMode = 'skeleton' | 'empty' | 'items';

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
  readonly items: readonly LibraryVideoItemProjection[];
}

export type HistoryVirtualRow = HistoryGroupHeaderRow | HistoryVideoRow;

export const HISTORY_LOCAL_MAX_WIDTH = 976;
export const HISTORY_CLOUD_MAX_WIDTH = 1248;
export const HISTORY_MOBILE_BREAKPOINT = 600;
export const HISTORY_GRID_MIN_CARD_WIDTH = 216;
export const HISTORY_GRID_COLUMN_GAP = 20;

export const DEFAULT_HISTORY_GROUP_LABELS: readonly [string, string, string, string] =
  Object.freeze(['今天', '昨天', '本周', '更早'] as const);

const DEFAULT_LOCAL_TOP_TABS: readonly HistoryTopTabItem[] = Object.freeze([
  { id: 'local', label: '本地', active: true },
  { id: 'cloud', label: 'B 站云端', active: false },
]);

const DEFAULT_CLOUD_TOP_TABS: readonly HistoryTopTabItem[] = Object.freeze([
  { id: 'local', label: '本地', active: false },
  { id: 'cloud', label: 'B 站云端', active: true },
]);

const DEFAULT_BUSINESS_SPECS: readonly {
  readonly id: HistoryBusinessId;
  readonly label: string;
}[] = Object.freeze([
  { id: 'all', label: '全部' },
  { id: 'archive', label: '视频' },
  { id: 'pgc', label: '番剧' },
  { id: 'live', label: '直播' },
]);

const EMPTY_ITEMS: readonly LibraryVideoItemProjection[] = Object.freeze([]);
const EMPTY_BUSINESS_FILTERS: readonly HistoryBusinessFilterItem[] = Object.freeze([]);

export const DEFAULT_HISTORY_PROJECTION: HistoryProjection = Object.freeze({
  cloud: false,
  gate: null,
  topTabs: DEFAULT_LOCAL_TOP_TABS,
  loading: false,
  pending: false,
  hasMore: false,
  query: '',
  searching: false,
  showSearch: false,
  placeholder: '搜索历史记录',
  countText: '',
  canClearLocal: false,
  activeBusiness: 'all',
  businessFilters: EMPTY_BUSINESS_FILTERS,
  hasCloudMenu: false,
  paused: false,
  pausedLabel: '已暂停记录 B 站云端观看历史',
  resumeLabel: '恢复记录',
  searchBannerText: '',
  resetLabel: null,
  emptyText: '还没有观看历史',
  footerText: '',
  groupLabels: DEFAULT_HISTORY_GROUP_LABELS,
  items: EMPTY_ITEMS,
  coarse: false,
  initialScrollY: 0,
});

export interface HistoryStore {
  readonly cloud: Accessor<boolean>;
  readonly activeTab: Accessor<HistoryTabId>;
  readonly gate: Accessor<LibraryGateProjection | null>;
  readonly isGated: Accessor<boolean>;
  readonly topTabs: Accessor<readonly HistoryTopTabItem[]>;
  readonly loading: Accessor<boolean>;
  readonly pending: Accessor<boolean>;
  readonly hasMore: Accessor<boolean>;
  readonly query: Accessor<string>;
  readonly searching: Accessor<boolean>;
  readonly showSearch: Accessor<boolean>;
  readonly placeholder: Accessor<string>;
  readonly countText: Accessor<string>;
  readonly canClearLocal: Accessor<boolean>;
  readonly activeBusiness: Accessor<HistoryBusinessId>;
  readonly businessFilters: Accessor<readonly HistoryBusinessFilterItem[]>;
  readonly hasCloudMenu: Accessor<boolean>;
  readonly paused: Accessor<boolean>;
  readonly pausedLabel: Accessor<string>;
  readonly resumeLabel: Accessor<string>;
  readonly searchBannerText: Accessor<string>;
  readonly resetLabel: Accessor<string | null>;
  readonly emptyText: Accessor<string>;
  readonly footerText: Accessor<string>;
  readonly groupLabels: Accessor<readonly [string, string, string, string]>;
  readonly items: Accessor<readonly LibraryVideoItemProjection[]>;
  readonly coarse: Accessor<boolean>;
  readonly initialScrollY: Accessor<number>;
  readonly mode: Accessor<HistoryListMode>;
  readonly maxContentWidth: Accessor<number>;
  readonly loadFailure: Accessor<LoadFailure | null>;
  sync(input: HistoryProjection | null | undefined, loadFailure?: LoadFailure | null): void;
  retry(phase?: LoadFailurePhase): void;
  switchTab(tab: HistoryTabId): void;
  selectBusiness(business: HistoryBusinessId): void;
  setQuery(query: string): void;
  promptSearch(): void;
  clearSearch(): void;
  clearLocalHistory(): void;
  openCloudMenu(anchor?: AnchorBoxTuple): void;
  resumeCloudHistory(): void;
  retryCloudShadow(): void;
  openItem(index: number): void;
  openAuthor(mid: string): void;
  removeItem(index: number, id?: string): void;
  openItemMenu(index: number, anchor?: AnchorBoxTuple): void;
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
  items: readonly LibraryVideoItemProjection[],
  groupLabels: readonly [string, string, string, string],
  searching: boolean,
  columns: number,
): readonly HistoryVirtualRow[] {
  if (items.length === 0) {
    return [];
  }
  const cols = Number.isFinite(columns) ? Math.max(1, Math.floor(columns)) : 1;
  const rows: HistoryVirtualRow[] = [];

  if (searching) {
    let rowIndex = 0;
    for (let offset = 0; offset < items.length; offset += cols) {
      const chunk = items.slice(offset, offset + cols);
      rows.push({
        kind: 'videoRow',
        key: `search:${rowIndex}`,
        bucket: null,
        rowIndex,
        isFirstInGroup: rowIndex === 0,
        items: chunk,
      });
      rowIndex++;
    }
    return rows;
  }

  const buckets: [
    LibraryVideoItemProjection[],
    LibraryVideoItemProjection[],
    LibraryVideoItemProjection[],
    LibraryVideoItemProjection[],
  ] = [[], [], [], []];

  for (let i = 0; i < items.length; i++) {
    const item = items[i]!;
    const bucket = normalizeHistoryDateBucket(item.dateBucket);
    buckets[bucket].push(item);
  }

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

    let rowIndex = 0;
    for (let offset = 0; offset < list.length; offset += cols) {
      const chunk = list.slice(offset, offset + cols);
      rows.push({
        kind: 'videoRow',
        key: `row:${bucket}:${rowIndex}`,
        bucket,
        rowIndex,
        isFirstInGroup: rowIndex === 0,
        items: chunk,
      });
      rowIndex++;
    }
  }

  return rows;
}

function sanitizeScrollY(value: number | undefined): number {
  if (typeof value !== 'number' || !Number.isFinite(value) || value < 0) {
    return 0;
  }
  return value;
}

function normalizeTopTabs(
  raw: readonly HistoryTopTabItem[] | undefined,
  cloud: boolean,
): readonly HistoryTopTabItem[] {
  if (raw === undefined || raw.length === 0) {
    return cloud ? DEFAULT_CLOUD_TOP_TABS : DEFAULT_LOCAL_TOP_TABS;
  }
  return raw.map((tab) => ({
    id: tab.id === 'cloud' ? 'cloud' : 'local',
    label: tab.label,
    active: Boolean(tab.active),
  }));
}

function normalizeBusinessFilters(
  raw: readonly HistoryBusinessFilterItem[] | undefined,
  cloud: boolean,
  activeBusiness: HistoryBusinessId,
): readonly HistoryBusinessFilterItem[] {
  if (!cloud) {
    return EMPTY_BUSINESS_FILTERS;
  }
  if (raw === undefined || raw.length === 0) {
    return DEFAULT_BUSINESS_SPECS.map((spec) => ({
      id: spec.id,
      label: spec.label,
      active: spec.id === activeBusiness,
    }));
  }
  return raw.map((entry) => {
    const id = normalizeHistoryBusiness(entry.id);
    return {
      id,
      label: entry.label,
      active: Boolean(entry.active),
    };
  });
}

function normalizeGroupLabels(
  raw: readonly [string, string, string, string] | undefined,
): readonly [string, string, string, string] {
  if (raw === undefined) {
    return DEFAULT_HISTORY_GROUP_LABELS;
  }
  return [
    raw[0] || DEFAULT_HISTORY_GROUP_LABELS[0],
    raw[1] || DEFAULT_HISTORY_GROUP_LABELS[1],
    raw[2] || DEFAULT_HISTORY_GROUP_LABELS[2],
    raw[3] || DEFAULT_HISTORY_GROUP_LABELS[3],
  ];
}

function sameGate(a: LibraryGateProjection | null, b: LibraryGateProjection | null): boolean {
  if (a === b) return true;
  if (a === null || b === null) return false;
  return (
    a.icon === b.icon && a.title === b.title && a.hint === b.hint && a.buttonLabel === b.buttonLabel
  );
}

function sameTopTabs(a: readonly HistoryTopTabItem[], b: readonly HistoryTopTabItem[]): boolean {
  if (a === b) return true;
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i++) {
    const left = a[i]!;
    const right = b[i]!;
    if (left.id !== right.id || left.label !== right.label || left.active !== right.active) {
      return false;
    }
  }
  return true;
}

function sameBusinessFilters(
  a: readonly HistoryBusinessFilterItem[],
  b: readonly HistoryBusinessFilterItem[],
): boolean {
  if (a === b) return true;
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i++) {
    const left = a[i]!;
    const right = b[i]!;
    if (left.id !== right.id || left.label !== right.label || left.active !== right.active) {
      return false;
    }
  }
  return true;
}

function sameGroupLabels(
  a: readonly [string, string, string, string],
  b: readonly [string, string, string, string],
): boolean {
  return a[0] === b[0] && a[1] === b[1] && a[2] === b[2] && a[3] === b[3];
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
    a.canOpenAuthor === b.canOpenAuthor &&
    a.durationText === b.durationText &&
    a.playCountText === b.playCountText &&
    a.statusText === b.statusText &&
    a.timeText === b.timeText &&
    a.progress === b.progress &&
    a.watched === b.watched &&
    a.unavailable === b.unavailable &&
    a.isLive === b.isLive &&
    a.liveOnline === b.liveOnline &&
    a.isArticle === b.isArticle &&
    a.canOpen === b.canOpen &&
    a.hasMenu === b.hasMenu &&
    a.canRemove === b.canRemove &&
    a.dateBucket === b.dateBucket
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
  initial?: HistoryProjection | null,
  emitIntent: UiIntentEmitter = emitUiIntent,
  initialLoadFailure?: LoadFailure | null,
): HistoryStore {
  const cloudSig = signal<boolean>(DEFAULT_HISTORY_PROJECTION.cloud);
  const gateSig = signal<LibraryGateProjection | null>(DEFAULT_HISTORY_PROJECTION.gate);
  const topTabsSig = signal<readonly HistoryTopTabItem[]>(DEFAULT_HISTORY_PROJECTION.topTabs);
  const loadingSig = signal<boolean>(DEFAULT_HISTORY_PROJECTION.loading);
  const pendingSig = signal<boolean>(DEFAULT_HISTORY_PROJECTION.pending);
  const hasMoreSig = signal<boolean>(DEFAULT_HISTORY_PROJECTION.hasMore);
  const querySig = signal<string>(DEFAULT_HISTORY_PROJECTION.query);
  const searchingSig = signal<boolean>(DEFAULT_HISTORY_PROJECTION.searching);
  const showSearchSig = signal<boolean>(DEFAULT_HISTORY_PROJECTION.showSearch);
  const placeholderSig = signal<string>(DEFAULT_HISTORY_PROJECTION.placeholder);
  const countTextSig = signal<string>(DEFAULT_HISTORY_PROJECTION.countText);
  const canClearLocalSig = signal<boolean>(DEFAULT_HISTORY_PROJECTION.canClearLocal);
  const activeBusinessSig = signal<HistoryBusinessId>(DEFAULT_HISTORY_PROJECTION.activeBusiness);
  const businessFiltersSig = signal<readonly HistoryBusinessFilterItem[]>(
    DEFAULT_HISTORY_PROJECTION.businessFilters,
  );
  const hasCloudMenuSig = signal<boolean>(DEFAULT_HISTORY_PROJECTION.hasCloudMenu);
  const pausedSig = signal<boolean>(DEFAULT_HISTORY_PROJECTION.paused);
  const pausedLabelSig = signal<string>(DEFAULT_HISTORY_PROJECTION.pausedLabel);
  const resumeLabelSig = signal<string>(DEFAULT_HISTORY_PROJECTION.resumeLabel);
  const searchBannerTextSig = signal<string>(DEFAULT_HISTORY_PROJECTION.searchBannerText);
  const resetLabelSig = signal<string | null>(DEFAULT_HISTORY_PROJECTION.resetLabel);
  const emptyTextSig = signal<string>(DEFAULT_HISTORY_PROJECTION.emptyText);
  const footerTextSig = signal<string>(DEFAULT_HISTORY_PROJECTION.footerText);
  const groupLabelsSig = signal<readonly [string, string, string, string]>(
    DEFAULT_HISTORY_PROJECTION.groupLabels,
  );
  const itemsSig = signal<readonly LibraryVideoItemProjection[]>(DEFAULT_HISTORY_PROJECTION.items);
  const coarseSig = signal<boolean>(DEFAULT_HISTORY_PROJECTION.coarse);
  const initialScrollYSig = signal<number>(DEFAULT_HISTORY_PROJECTION.initialScrollY);
  const loadFailureSig = signal<LoadFailure | null>(normalizeLoadFailure(initialLoadFailure));

  let loadMoreInFlight = false;

  // Read-only computed projections enforcing strict unidirectional data flow.
  const cloud = computed<boolean>(() => cloudSig());
  const activeTab = computed<HistoryTabId>(() => (cloudSig() ? 'cloud' : 'local'));
  const gate = computed<LibraryGateProjection | null>(() => gateSig());
  const isGated = computed<boolean>(() => gateSig() !== null);
  const topTabs = computed<readonly HistoryTopTabItem[]>(() => topTabsSig());
  const loading = computed<boolean>(() => loadingSig());
  const pending = computed<boolean>(() => pendingSig());
  const hasMore = computed<boolean>(() => hasMoreSig());
  const query = computed<string>(() => querySig());
  const searching = computed<boolean>(() => searchingSig());
  const showSearch = computed<boolean>(() => showSearchSig());
  const placeholder = computed<string>(() => placeholderSig());
  const countText = computed<string>(() => countTextSig());
  const canClearLocal = computed<boolean>(() => canClearLocalSig());
  const activeBusiness = computed<HistoryBusinessId>(() => activeBusinessSig());
  const businessFilters = computed<readonly HistoryBusinessFilterItem[]>(() =>
    businessFiltersSig(),
  );
  const hasCloudMenu = computed<boolean>(() => hasCloudMenuSig());
  const paused = computed<boolean>(() => pausedSig());
  const pausedLabel = computed<string>(() => pausedLabelSig());
  const resumeLabel = computed<string>(() => resumeLabelSig());
  const searchBannerText = computed<string>(() => searchBannerTextSig());
  const resetLabel = computed<string | null>(() => resetLabelSig());
  const emptyText = computed<string>(() => emptyTextSig());
  const footerText = computed<string>(() => footerTextSig());
  const groupLabels = computed<readonly [string, string, string, string]>(() => groupLabelsSig());
  const items = computed<readonly LibraryVideoItemProjection[]>(() => itemsSig());
  const coarse = computed<boolean>(() => coarseSig());
  const initialScrollY = computed<number>(() => initialScrollYSig());

  const mode = computed<HistoryListMode>(() => {
    if (itemsSig().length > 0) return 'items';
    return loadingSig() ? 'skeleton' : 'empty';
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
    const nextGate: LibraryGateProjection | null =
      src.gate !== null && src.gate !== undefined
        ? {
            icon: src.gate.icon,
            title: src.gate.title,
            hint: src.gate.hint,
            buttonLabel: src.gate.buttonLabel,
          }
        : null;
    const nextTopTabs = normalizeTopTabs(src.topTabs, nextCloud);
    const nextLoading = Boolean(src.loading);
    const nextPending = Boolean(src.pending);
    const nextHasMore = Boolean(src.hasMore);
    const nextQuery = src.query ?? '';
    const nextSearching = Boolean(src.searching);
    const nextShowSearch = Boolean(src.showSearch);
    const nextPlaceholder = src.placeholder || (nextCloud ? '搜索 B 站云端历史…' : '搜索历史记录');
    const nextCountText = src.countText ?? '';
    const nextCanClearLocal = Boolean(src.canClearLocal);
    const nextActiveBusiness = normalizeHistoryBusiness(src.activeBusiness);
    const nextBusinessFilters = normalizeBusinessFilters(
      src.businessFilters,
      nextCloud,
      nextActiveBusiness,
    );
    const nextHasCloudMenu = Boolean(src.hasCloudMenu);
    const nextPaused = nextCloud && Boolean(src.paused);
    const nextPausedLabel = src.pausedLabel || DEFAULT_HISTORY_PROJECTION.pausedLabel;
    const nextResumeLabel = src.resumeLabel || DEFAULT_HISTORY_PROJECTION.resumeLabel;
    const nextSearchBannerText = src.searchBannerText ?? '';
    const nextResetLabel = src.resetLabel ?? null;
    const nextEmptyText = src.emptyText ?? '';
    const nextFooterText = src.footerText ?? '';
    const nextGroupLabels = normalizeGroupLabels(src.groupLabels);
    const nextItems = src.items.length === 0 ? EMPTY_ITEMS : src.items.slice();
    const nextCoarse = Boolean(src.coarse);
    const nextInitialScrollY = sanitizeScrollY(src.initialScrollY);
    const nextLoadFailure = normalizeLoadFailure(rawLoadFailure);

    loadMoreInFlight = false;

    batch(() => {
      if (untrack(cloudSig) !== nextCloud) cloudSig(nextCloud);
      if (!sameGate(untrack(gateSig), nextGate)) gateSig(nextGate);
      if (!sameTopTabs(untrack(topTabsSig), nextTopTabs)) topTabsSig(nextTopTabs);
      if (untrack(loadingSig) !== nextLoading) loadingSig(nextLoading);
      if (untrack(pendingSig) !== nextPending) pendingSig(nextPending);
      if (untrack(hasMoreSig) !== nextHasMore) hasMoreSig(nextHasMore);
      if (untrack(querySig) !== nextQuery) querySig(nextQuery);
      if (untrack(searchingSig) !== nextSearching) searchingSig(nextSearching);
      if (untrack(showSearchSig) !== nextShowSearch) showSearchSig(nextShowSearch);
      if (untrack(placeholderSig) !== nextPlaceholder) placeholderSig(nextPlaceholder);
      if (untrack(countTextSig) !== nextCountText) countTextSig(nextCountText);
      if (untrack(canClearLocalSig) !== nextCanClearLocal) canClearLocalSig(nextCanClearLocal);
      if (untrack(activeBusinessSig) !== nextActiveBusiness) activeBusinessSig(nextActiveBusiness);
      if (!sameBusinessFilters(untrack(businessFiltersSig), nextBusinessFilters)) {
        businessFiltersSig(nextBusinessFilters);
      }
      if (untrack(hasCloudMenuSig) !== nextHasCloudMenu) hasCloudMenuSig(nextHasCloudMenu);
      if (untrack(pausedSig) !== nextPaused) pausedSig(nextPaused);
      if (untrack(pausedLabelSig) !== nextPausedLabel) pausedLabelSig(nextPausedLabel);
      if (untrack(resumeLabelSig) !== nextResumeLabel) resumeLabelSig(nextResumeLabel);
      if (untrack(searchBannerTextSig) !== nextSearchBannerText) {
        searchBannerTextSig(nextSearchBannerText);
      }
      if (untrack(resetLabelSig) !== nextResetLabel) resetLabelSig(nextResetLabel);
      if (untrack(emptyTextSig) !== nextEmptyText) emptyTextSig(nextEmptyText);
      if (untrack(footerTextSig) !== nextFooterText) footerTextSig(nextFooterText);
      if (!sameGroupLabels(untrack(groupLabelsSig), nextGroupLabels)) {
        groupLabelsSig(nextGroupLabels);
      }
      if (!sameVideoItems(untrack(itemsSig), nextItems)) itemsSig(nextItems);
      if (untrack(coarseSig) !== nextCoarse) coarseSig(nextCoarse);
      if (untrack(initialScrollYSig) !== nextInitialScrollY) {
        initialScrollYSig(nextInitialScrollY);
      }
      if (!sameLoadFailure(untrack(loadFailureSig), nextLoadFailure)) {
        loadFailureSig(nextLoadFailure);
      }
    });
  }

  function retry(phase?: LoadFailurePhase): void {
    emitIntent({ kind: 'retry', ...(phase ? { phase } : {}) });
  }

  function findItem(index: number): LibraryVideoItemProjection | undefined {
    const list = untrack(itemsSig);
    return list.find((entry) => entry.index === index);
  }

  function switchTab(tab: HistoryTabId): void {
    const target: HistoryTabId = tab === 'cloud' ? 'cloud' : 'local';
    if ((target === 'cloud') === untrack(cloudSig)) {
      return;
    }
    emitIntent({ kind: 'historyAction', op: 'switchTab', tab: target });
  }

  function selectBusiness(business: HistoryBusinessId): void {
    if (!untrack(cloudSig)) {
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
    emitIntent({ kind: 'historyAction', op: 'promptSearch' });
  }

  function clearSearch(): void {
    emitIntent({ kind: 'historyAction', op: 'clearSearch' });
  }

  function clearLocalHistory(): void {
    if (untrack(cloudSig) || !untrack(canClearLocalSig) || untrack(pendingSig)) {
      return;
    }
    emitIntent({ kind: 'historyAction', op: 'clearLocalHistory' });
  }

  function openCloudMenu(anchor?: AnchorBoxTuple): void {
    if (!untrack(cloudSig) || !untrack(hasCloudMenuSig)) {
      return;
    }
    emitIntent({
      kind: 'historyAction',
      op: 'openCloudMenu',
      ...(anchor !== undefined ? { anchor } : {}),
    });
  }

  function resumeCloudHistory(): void {
    if (!untrack(cloudSig) || !untrack(pausedSig) || untrack(pendingSig)) {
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

  function openItem(index: number): void {
    const item = findItem(index);
    if (item === undefined || item.unavailable || !item.canOpen) {
      return;
    }
    emitIntent({ kind: 'historyAction', op: 'openItem', index: item.index });
  }

  function openAuthor(mid: string): void {
    const normalized = mid.trim();
    if (normalized.length === 0) {
      return;
    }
    emitIntent({ kind: 'historyAction', op: 'openAuthor', mid: normalized });
  }

  function removeItem(index: number, id?: string): void {
    if (untrack(pendingSig)) {
      return;
    }
    const item =
      id !== undefined && id.length > 0
        ? untrack(itemsSig).find((entry) => entry.id === id)
        : findItem(index);
    if (item === undefined || !item.canRemove) {
      return;
    }
    const stableId = id !== undefined && id.length > 0 ? id : item.id;
    emitIntent({
      kind: 'historyAction',
      op: 'removeItem',
      index: item.index,
      ...(stableId.length > 0 ? { id: stableId } : {}),
    });
  }

  function openItemMenu(index: number, anchor?: AnchorBoxTuple): void {
    const item = findItem(index);
    if (item === undefined || !item.hasMenu) {
      return;
    }
    emitIntent({
      kind: 'historyAction',
      op: 'openItemMenu',
      index: item.index,
      ...(anchor !== undefined ? { anchor } : {}),
    });
  }

  function loadMore(): void {
    if (
      loadMoreInFlight ||
      !untrack(cloudSig) ||
      untrack(gateSig) !== null ||
      !untrack(hasMoreSig) ||
      untrack(loadingSig) ||
      untrack(pendingSig) ||
      untrack(loadFailureSig)?.phase === 'append' ||
      untrack(itemsSig).length === 0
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
    sync(initial, initialLoadFailure);
  }

  return {
    cloud,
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
    countText,
    canClearLocal,
    activeBusiness,
    businessFilters,
    hasCloudMenu,
    paused,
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
    retry,
    switchTab,
    selectBusiness,
    setQuery,
    promptSearch,
    clearSearch,
    clearLocalHistory,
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
