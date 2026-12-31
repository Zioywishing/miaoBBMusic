import { batch, computed, signal, untrack, type Accessor } from '@lim/signals-runtime';
import {
  normalizeLoadFailure,
  sameLoadFailure,
  type LoadFailure,
  type LoadFailurePhase,
} from '../../contracts/loadFailure';
import type {
  LibraryGateProjection,
  LibraryTopTabProjection,
  LibraryVideoItemProjection,
  WatchLaterProjection,
} from '../../contracts/m4';
import {
  emitUiIntent,
  type AnchorBoxTuple,
  type UiIntentEmitter,
  type WatchLaterActionIntent,
} from '../../native/uiIntents';

export type {
  LibraryGateProjection,
  LibraryTopTabProjection,
  LibraryVideoItemProjection,
  LoadFailure,
  LoadFailurePhase,
  WatchLaterProjection,
};

export type WatchLaterTopTabId = LibraryTopTabProjection['id'];
export type WatchLaterFilterId = 'all' | 'unfinished';
export type WatchLaterContentMode = 'skeleton' | 'empty' | 'items';

export interface WatchLaterFilterTab {
  readonly id: WatchLaterFilterId;
  readonly label: string;
}

export interface WatchLaterVirtualRow {
  readonly rowIndex: number;
  readonly key: string;
  readonly items: readonly LibraryVideoItemProjection[];
}

export const WATCH_LATER_MOBILE_BREAKPOINT = 600;
export const WATCH_LATER_GRID_MIN_COL_WIDTH = 216;
export const WATCH_LATER_GRID_COL_GAP = 16;

export const DEFAULT_WATCH_LATER_TOP_TABS: readonly LibraryTopTabProjection[] = Object.freeze([
  { id: 'local', label: '本地收藏', active: false },
  { id: 'cloud', label: 'B 站收藏', active: false },
  { id: 'later', label: '稍后再看', active: true },
  { id: 'pgc', label: '追番追剧', active: false },
]);

const EMPTY_ITEMS: readonly LibraryVideoItemProjection[] = Object.freeze([]);
const EMPTY_ROWS: readonly WatchLaterVirtualRow[] = Object.freeze([]);

export const DEFAULT_WATCH_LATER_PROJECTION: WatchLaterProjection = Object.freeze({
  gate: null,
  topTabs: DEFAULT_WATCH_LATER_TOP_TABS,
  loading: false,
  pending: false,
  filterPending: false,
  allLabel: '全部',
  unfinishedLabel: '未看完',
  totalCount: 0,
  watchedCount: 0,
  queueVisible: false,
  showQueue: false,
  hasCleanMenu: false,
  emptyText: '稍后再看列表为空',
  hintText: '可在任意视频卡片「⋯」或播放页一键加入',
  resetLabel: null,
  items: EMPTY_ITEMS,
  coarse: false,
  initialScrollY: 0,
});

export interface WatchLaterStore {
  readonly gate: Accessor<LibraryGateProjection | null>;
  readonly requiresLogin: Accessor<boolean>;
  readonly topTabs: Accessor<readonly LibraryTopTabProjection[]>;
  readonly activeTopTab: Accessor<WatchLaterTopTabId>;
  readonly loading: Accessor<boolean>;
  readonly pending: Accessor<boolean>;
  readonly filterPending: Accessor<boolean>;
  readonly activeFilter: Accessor<WatchLaterFilterId>;
  readonly filterTabs: Accessor<readonly WatchLaterFilterTab[]>;
  readonly allLabel: Accessor<string>;
  readonly unfinishedLabel: Accessor<string>;
  readonly totalCount: Accessor<number>;
  readonly watchedCount: Accessor<number>;
  readonly unfinishedCount: Accessor<number>;
  readonly queueVisible: Accessor<boolean>;
  readonly showQueue: Accessor<boolean>;
  readonly hasCleanMenu: Accessor<boolean>;
  readonly showToolbar: Accessor<boolean>;
  readonly emptyText: Accessor<string>;
  readonly hintText: Accessor<string>;
  readonly resetLabel: Accessor<string | null>;
  readonly items: Accessor<readonly LibraryVideoItemProjection[]>;
  readonly playableCount: Accessor<number>;
  readonly canPlayQueue: Accessor<boolean>;
  readonly mode: Accessor<WatchLaterContentMode>;
  readonly showSkeleton: Accessor<boolean>;
  readonly coarse: Accessor<boolean>;
  readonly initialScrollY: Accessor<number>;
  readonly loadFailure: Accessor<LoadFailure | null>;
  sync(input?: WatchLaterProjection | null, loadFailure?: LoadFailure | null): void;
  retry(phase?: LoadFailurePhase): void;
  switchTopTab(tab: WatchLaterTopTabId): void;
  setFilter(filterPending: boolean): void;
  playAll(): void;
  enqueueAll(): void;
  openCleanMenu(anchor?: AnchorBoxTuple): void;
  openItem(index: number): void;
  openAuthor(mid: string): void;
  removeItem(index: number, id?: string): void;
  openItemMenu(index: number, anchor?: AnchorBoxTuple): void;
  goLogin(): void;
}

function sanitizeCount(value: number | undefined): number {
  if (typeof value !== 'number' || !Number.isFinite(value) || value <= 0) {
    return 0;
  }
  return Math.floor(value);
}

function sanitizeScrollY(value: number | undefined): number {
  if (typeof value !== 'number' || !Number.isFinite(value) || value <= 0) {
    return 0;
  }
  return value;
}

function sameGate(a: LibraryGateProjection | null, b: LibraryGateProjection | null): boolean {
  if (a === b) return true;
  if (a === null || b === null) return false;
  return (
    a.icon === b.icon && a.title === b.title && a.hint === b.hint && a.buttonLabel === b.buttonLabel
  );
}

function sameTopTabs(
  a: readonly LibraryTopTabProjection[],
  b: readonly LibraryTopTabProjection[],
): boolean {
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

function sameVideoList(
  a: readonly LibraryVideoItemProjection[],
  b: readonly LibraryVideoItemProjection[],
): boolean {
  if (a === b) return true;
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i++) {
    const left = a[i];
    const right = b[i];
    if (left === undefined || right === undefined || !sameVideoItem(left, right)) {
      return false;
    }
  }
  return true;
}

/**
 * Responsive WatchLater grid column count matching `src/library_ui.rs::videos`:
 * - Mobile (`viewportWidth <= 600`): 1 column
 * - Wide (`viewportWidth > 600`): `max(1, floor((contentWidth + 16) / (216 + 16)))`
 */
export function computeWatchLaterColumns(viewportWidth: number, contentWidth: number): number {
  if (!Number.isFinite(viewportWidth) || viewportWidth <= WATCH_LATER_MOBILE_BREAKPOINT) {
    return 1;
  }
  const safeContent = Number.isFinite(contentWidth) ? Math.max(0, contentWidth) : 0;
  return Math.max(
    1,
    Math.floor(
      (safeContent + WATCH_LATER_GRID_COL_GAP) /
        (WATCH_LATER_GRID_MIN_COL_WIDTH + WATCH_LATER_GRID_COL_GAP),
    ),
  );
}

/**
 * Pure row packer turning a flat `LibraryVideoItemProjection[]` list into responsive
 * `VirtualList` rows of `columns` items each.
 */
export function buildWatchLaterRows(
  items: readonly LibraryVideoItemProjection[],
  columns: number,
): readonly WatchLaterVirtualRow[] {
  if (items.length === 0) {
    return EMPTY_ROWS;
  }
  const cols = Number.isFinite(columns) ? Math.max(1, Math.floor(columns)) : 1;
  const rows: WatchLaterVirtualRow[] = [];
  for (let i = 0; i < items.length; i += cols) {
    const rowIndex = rows.length;
    rows.push({
      rowIndex,
      key: `row:${cols}:${rowIndex}`,
      items: items.slice(i, i + cols),
    });
  }
  return rows;
}

export function createWatchLaterStore(
  initial?: WatchLaterProjection | null,
  emitIntent: UiIntentEmitter = emitUiIntent,
  initialLoadFailure?: LoadFailure | null,
): WatchLaterStore {
  const gateSig = signal<LibraryGateProjection | null>(DEFAULT_WATCH_LATER_PROJECTION.gate);
  const topTabsSig = signal<readonly LibraryTopTabProjection[]>(
    DEFAULT_WATCH_LATER_PROJECTION.topTabs,
  );
  const loadingSig = signal<boolean>(DEFAULT_WATCH_LATER_PROJECTION.loading);
  const pendingSig = signal<boolean>(DEFAULT_WATCH_LATER_PROJECTION.pending);
  const filterPendingSig = signal<boolean>(DEFAULT_WATCH_LATER_PROJECTION.filterPending);
  const allLabelSig = signal<string>(DEFAULT_WATCH_LATER_PROJECTION.allLabel);
  const unfinishedLabelSig = signal<string>(DEFAULT_WATCH_LATER_PROJECTION.unfinishedLabel);
  const totalCountSig = signal<number>(DEFAULT_WATCH_LATER_PROJECTION.totalCount);
  const watchedCountSig = signal<number>(DEFAULT_WATCH_LATER_PROJECTION.watchedCount);
  const queueVisibleSig = signal<boolean>(DEFAULT_WATCH_LATER_PROJECTION.queueVisible);
  const showQueueSig = signal<boolean>(DEFAULT_WATCH_LATER_PROJECTION.showQueue);
  const hasCleanMenuSig = signal<boolean>(DEFAULT_WATCH_LATER_PROJECTION.hasCleanMenu);
  const emptyTextSig = signal<string>(DEFAULT_WATCH_LATER_PROJECTION.emptyText);
  const hintTextSig = signal<string>(DEFAULT_WATCH_LATER_PROJECTION.hintText);
  const resetLabelSig = signal<string | null>(DEFAULT_WATCH_LATER_PROJECTION.resetLabel);
  const itemsSig = signal<readonly LibraryVideoItemProjection[]>(EMPTY_ITEMS);
  const coarseSig = signal<boolean>(DEFAULT_WATCH_LATER_PROJECTION.coarse);
  const initialScrollYSig = signal<number>(DEFAULT_WATCH_LATER_PROJECTION.initialScrollY);
  const loadFailureSig = signal<LoadFailure | null>(normalizeLoadFailure(initialLoadFailure));

  const gate = computed<LibraryGateProjection | null>(() => gateSig());
  const requiresLogin = computed<boolean>(() => gateSig() !== null);
  const topTabs = computed<readonly LibraryTopTabProjection[]>(() => topTabsSig());
  const activeTopTab = computed<WatchLaterTopTabId>(() => {
    const active = topTabsSig().find((tab) => tab.active);
    return active !== undefined ? active.id : 'later';
  });
  const loading = computed<boolean>(() => loadingSig());
  const pending = computed<boolean>(() => pendingSig());
  const filterPending = computed<boolean>(() => filterPendingSig());
  const activeFilter = computed<WatchLaterFilterId>(() =>
    filterPendingSig() ? 'unfinished' : 'all',
  );
  const allLabel = computed<string>(() => allLabelSig());
  const unfinishedLabel = computed<string>(() => unfinishedLabelSig());
  const filterTabs = computed<readonly WatchLaterFilterTab[]>(() => [
    { id: 'all', label: allLabelSig() },
    { id: 'unfinished', label: unfinishedLabelSig() },
  ]);
  const totalCount = computed<number>(() => totalCountSig());
  const watchedCount = computed<number>(() => watchedCountSig());
  const unfinishedCount = computed<number>(() => Math.max(0, totalCountSig() - watchedCountSig()));
  const queueVisible = computed<boolean>(() => queueVisibleSig());
  const showQueue = computed<boolean>(() => showQueueSig());
  const hasCleanMenu = computed<boolean>(() => hasCleanMenuSig());
  const emptyText = computed<string>(() => emptyTextSig());
  const hintText = computed<string>(() => hintTextSig());
  const resetLabel = computed<string | null>(() => resetLabelSig());
  const items = computed<readonly LibraryVideoItemProjection[]>(() => itemsSig());
  const coarse = computed<boolean>(() => coarseSig());
  const initialScrollY = computed<number>(() => initialScrollYSig());
  const loadFailure = computed<LoadFailure | null>(() => loadFailureSig());

  const playableCount = computed<number>(() => {
    const list = itemsSig();
    let count = 0;
    for (let i = 0; i < list.length; i++) {
      const entry = list[i]!;
      if (!entry.unavailable && entry.canOpen) {
        count += 1;
      }
    }
    return count;
  });

  const canPlayQueue = computed<boolean>(() => !pendingSig() && playableCount() > 0);

  const mode = computed<WatchLaterContentMode>(() => {
    if (itemsSig().length > 0) return 'items';
    return loadingSig() ? 'skeleton' : 'empty';
  });

  const showSkeleton = computed<boolean>(() => mode() === 'skeleton');

  const showToolbar = computed<boolean>(
    () => showSkeleton() || (showQueueSig() && (queueVisibleSig() || hasCleanMenuSig())),
  );

  function emit(intent: WatchLaterActionIntent): void {
    emitIntent(intent);
  }

  function sync(input?: WatchLaterProjection | null, rawLoadFailure?: LoadFailure | null): void {
    const src = input ?? DEFAULT_WATCH_LATER_PROJECTION;
    const nextGate: LibraryGateProjection | null =
      src.gate !== null
        ? {
            icon: src.gate.icon,
            title: src.gate.title,
            hint: src.gate.hint,
            buttonLabel: src.gate.buttonLabel,
          }
        : null;
    const nextTopTabs = src.topTabs.length > 0 ? src.topTabs.slice() : DEFAULT_WATCH_LATER_TOP_TABS;
    const nextLoading = Boolean(src.loading);
    const nextPending = Boolean(src.pending);
    const nextFilterPending = Boolean(src.filterPending);
    const nextAllLabel = src.allLabel;
    const nextUnfinishedLabel = src.unfinishedLabel;
    const nextTotalCount = sanitizeCount(src.totalCount);
    const nextWatchedCount = Math.min(nextTotalCount, sanitizeCount(src.watchedCount));
    const nextQueueVisible = Boolean(src.queueVisible);
    const nextShowQueue = Boolean(src.showQueue);
    const nextHasCleanMenu = Boolean(src.hasCleanMenu);
    const nextEmptyText = src.emptyText;
    const nextHintText = src.hintText;
    const nextResetLabel = src.resetLabel;
    const nextItems = src.items.length === 0 ? EMPTY_ITEMS : src.items.slice();
    const nextCoarse = Boolean(src.coarse);
    const nextInitialScrollY = sanitizeScrollY(src.initialScrollY);
    const nextLoadFailure = normalizeLoadFailure(rawLoadFailure);

    batch(() => {
      if (!sameGate(untrack(gateSig), nextGate)) gateSig(nextGate);
      if (!sameTopTabs(untrack(topTabsSig), nextTopTabs)) topTabsSig(nextTopTabs);
      if (untrack(loadingSig) !== nextLoading) loadingSig(nextLoading);
      if (untrack(pendingSig) !== nextPending) pendingSig(nextPending);
      if (untrack(filterPendingSig) !== nextFilterPending) filterPendingSig(nextFilterPending);
      if (untrack(allLabelSig) !== nextAllLabel) allLabelSig(nextAllLabel);
      if (untrack(unfinishedLabelSig) !== nextUnfinishedLabel) {
        unfinishedLabelSig(nextUnfinishedLabel);
      }
      if (untrack(totalCountSig) !== nextTotalCount) totalCountSig(nextTotalCount);
      if (untrack(watchedCountSig) !== nextWatchedCount) watchedCountSig(nextWatchedCount);
      if (untrack(queueVisibleSig) !== nextQueueVisible) queueVisibleSig(nextQueueVisible);
      if (untrack(showQueueSig) !== nextShowQueue) showQueueSig(nextShowQueue);
      if (untrack(hasCleanMenuSig) !== nextHasCleanMenu) hasCleanMenuSig(nextHasCleanMenu);
      if (untrack(emptyTextSig) !== nextEmptyText) emptyTextSig(nextEmptyText);
      if (untrack(hintTextSig) !== nextHintText) hintTextSig(nextHintText);
      if (untrack(resetLabelSig) !== nextResetLabel) resetLabelSig(nextResetLabel);
      if (!sameVideoList(untrack(itemsSig), nextItems)) itemsSig(nextItems);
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

  function switchTopTab(tab: WatchLaterTopTabId): void {
    if (tab === untrack(activeTopTab)) {
      return;
    }
    emit({ kind: 'watchLaterAction', op: 'switchTopTab', tab });
  }

  function setFilter(nextPending: boolean): void {
    const normalized = Boolean(nextPending);
    if (normalized === untrack(filterPendingSig)) {
      return;
    }
    emit({ kind: 'watchLaterAction', op: 'setFilter', pending: normalized });
  }

  function playAll(): void {
    if (untrack(pendingSig) || untrack(playableCount) <= 0) {
      return;
    }
    emit({ kind: 'watchLaterAction', op: 'playAll' });
  }

  function enqueueAll(): void {
    if (untrack(pendingSig) || untrack(playableCount) <= 0) {
      return;
    }
    emit({ kind: 'watchLaterAction', op: 'enqueueAll' });
  }

  function openCleanMenu(anchor?: AnchorBoxTuple): void {
    if (untrack(pendingSig) || !untrack(hasCleanMenuSig)) {
      return;
    }
    emit({
      kind: 'watchLaterAction',
      op: 'openCleanMenu',
      ...(anchor !== undefined ? { anchor } : {}),
    });
  }

  function openItem(index: number): void {
    const item = findItem(index);
    if (item === undefined || item.unavailable || !item.canOpen) {
      return;
    }
    emit({ kind: 'watchLaterAction', op: 'openItem', index: item.index });
  }

  function openAuthor(mid: string): void {
    const trimmed = mid.trim();
    if (trimmed.length === 0) {
      return;
    }
    emit({ kind: 'watchLaterAction', op: 'openAuthor', mid: trimmed });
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
    emit({
      kind: 'watchLaterAction',
      op: 'removeItem',
      index: item.index,
      ...(stableId.length > 0 ? { id: stableId } : {}),
    });
  }

  function openItemMenu(index: number, anchor?: AnchorBoxTuple): void {
    const item = findItem(index);
    if (item === undefined || item.unavailable || !item.hasMenu) {
      return;
    }
    emit({
      kind: 'watchLaterAction',
      op: 'openItemMenu',
      index: item.index,
      ...(anchor !== undefined ? { anchor } : {}),
    });
  }

  function goLogin(): void {
    emit({ kind: 'watchLaterAction', op: 'goLogin' });
  }

  if (initial !== undefined && initial !== null) {
    sync(initial, initialLoadFailure);
  }

  return {
    gate,
    requiresLogin,
    topTabs,
    activeTopTab,
    loading,
    pending,
    filterPending,
    activeFilter,
    filterTabs,
    allLabel,
    unfinishedLabel,
    totalCount,
    watchedCount,
    unfinishedCount,
    queueVisible,
    showQueue,
    hasCleanMenu,
    showToolbar,
    emptyText,
    hintText,
    resetLabel,
    items,
    playableCount,
    canPlayQueue,
    mode,
    showSkeleton,
    coarse,
    initialScrollY,
    loadFailure,
    sync,
    retry,
    switchTopTab,
    setFilter,
    playAll,
    enqueueAll,
    openCleanMenu,
    openItem,
    openAuthor,
    removeItem,
    openItemMenu,
    goLogin,
  };
}
