import { batch, computed, signal, untrack, type Accessor } from '@lim/signals-runtime';
import type { IconName } from '../../components/icons/lucide';
import type { MenuItemSpec } from '../../components/Menu';
import {
  normalizeLoadFailure,
  sameLoadFailure,
  type LoadFailure,
  type LoadFailurePhase,
} from '../../contracts/loadFailure';
import type { LibraryVideoItemProjection } from '../../contracts/library';
import type { WatchLaterProjection } from '../../contracts/watchLater';
import {
  emitUiIntent,
  type AnchorBoxTuple,
  type UiIntentEmitter,
  type WatchLaterActionIntent,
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
import { formatDurationMs, formatPlayCount } from '../../utils/format';
import type { TsOverlayStore } from '../overlay';

export type { LibraryVideoItemProjection, LoadFailure, LoadFailurePhase, WatchLaterProjection };

export type WatchLaterTopTabId = 'local' | 'cloud' | 'later' | 'pgc';
export type WatchLaterFilterId = 'all' | 'unfinished';
export type WatchLaterContentMode = 'skeleton' | 'empty' | 'items';

export interface WatchLaterTopTabItem {
  readonly id: WatchLaterTopTabId;
  readonly label: string;
  readonly active: boolean;
}

export interface WatchLaterGateView {
  readonly icon: IconName;
  readonly title: string;
  readonly hint: string;
  readonly buttonLabel: string;
}

export interface WatchLaterFilterTab {
  readonly id: WatchLaterFilterId;
  readonly label: string;
}

export interface WatchLaterVideoItem extends LibraryVideoItemProjection {
  readonly canOpenAuthor: boolean;
  readonly hasMenu: boolean;
  readonly durationText: string;
  readonly playCountText: string;
  readonly statusText: string;
  readonly progress: number | null;
  readonly effectiveWatched: boolean;
  readonly displayAuthor: string;
}

export interface WatchLaterVirtualRow {
  readonly rowIndex: number;
  readonly key: string;
  readonly items: readonly WatchLaterVideoItem[];
}

export interface WatchLaterStoreDeps {
  readonly emitIntent?: UiIntentEmitter | undefined;
  readonly queueVisible?: (() => boolean) | undefined;
  readonly overlay?: TsOverlayStore | undefined;
}

export const WATCH_LATER_MOBILE_BREAKPOINT = 600;
export const WATCH_LATER_GRID_MIN_COL_WIDTH = 216;
export const WATCH_LATER_GRID_COL_GAP = 16;
export const WATCH_LATER_WATCHED_RATIO = 0.95;

export const DEFAULT_WATCH_LATER_TOP_TABS: readonly WatchLaterTopTabItem[] = Object.freeze([
  { id: 'local', label: '本地收藏', active: false },
  { id: 'cloud', label: 'B 站收藏', active: false },
  { id: 'later', label: '稍后再看', active: true },
  { id: 'pgc', label: '追番追剧', active: false },
]);

export const WATCH_LATER_AUTH_GATE: WatchLaterGateView = Object.freeze({
  icon: 'later',
  title: '未登录 B 站账号',
  hint: '登录后管理 B 站稍后再看',
  buttonLabel: '去登录',
});

const EMPTY_RAW_ITEMS: readonly LibraryVideoItemProjection[] = Object.freeze([]);
const EMPTY_ROWS: readonly WatchLaterVirtualRow[] = Object.freeze([]);

export const DEFAULT_WATCH_LATER_PROJECTION: WatchLaterProjection = Object.freeze({
  authRequired: false,
  loading: false,
  pending: false,
  filterPending: false,
  totalCount: 0,
  items: EMPTY_RAW_ITEMS,
  coarse: false,
  initialScrollY: 0,
});

export interface WatchLaterStore {
  readonly authRequired: Accessor<boolean>;
  readonly gate: Accessor<WatchLaterGateView | null>;
  readonly requiresLogin: Accessor<boolean>;
  readonly topTabs: Accessor<readonly WatchLaterTopTabItem[]>;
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
  readonly items: Accessor<readonly WatchLaterVideoItem[]>;
  readonly playableCount: Accessor<number>;
  readonly canPlayQueue: Accessor<boolean>;
  readonly mode: Accessor<WatchLaterContentMode>;
  readonly showSkeleton: Accessor<boolean>;
  readonly coarse: Accessor<boolean>;
  readonly initialScrollY: Accessor<number>;
  readonly loadFailure: Accessor<LoadFailure | null>;
  sync(input?: WatchLaterProjection | null, loadFailure?: LoadFailure | null): void;
  reset(): void;
  retry(phase?: LoadFailurePhase): void;
  switchTopTab(tab: WatchLaterTopTabId): void;
  setFilter(filterPending: boolean): void;
  playAll(): void;
  enqueueAll(): void;
  openCleanMenu(anchor?: AnchorBoxTuple): void;
  openItem(id: string): void;
  openAuthor(mid: string): void;
  removeItem(id: string): void;
  openItemMenu(id: string, anchor?: AnchorBoxTuple): void;
  goLogin(): void;
}

export function isWatchLaterItemWatched(item: LibraryVideoItemProjection): boolean {
  if (item.unavailable) return false;
  if (item.watched) return true;
  if (item.durationMs > 0 && item.positionMs >= item.durationMs * WATCH_LATER_WATCHED_RATIO) {
    return true;
  }
  return false;
}

export function formatWatchLaterVideoItem(item: LibraryVideoItemProjection): WatchLaterVideoItem {
  const invalid = item.unavailable;
  const isLive = item.business === 'live';
  const isArticle = item.business === 'article';
  const effectiveWatched = isWatchLaterItemWatched(item);

  let progress: number | null = null;
  if (!invalid && !isLive && !isArticle && item.durationMs > 0) {
    if (effectiveWatched || item.positionMs + 1500 >= item.durationMs) {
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
  if (invalid && displayAuthor.length === 0) {
    displayAuthor = '视频已失效';
  }

  let playCountText = '';
  let statusText = '';
  if (!invalid) {
    if (effectiveWatched) {
      statusText = '已看完';
    } else if (item.positionMs > 0) {
      statusText = `看到 ${formatDurationMs(item.positionMs)}`;
    } else {
      playCountText = formatPlayCount(item.playCount, {
        withUnit: true,
        trimZero: true,
        emptyOnZero: true,
      });
    }
  }

  return {
    ...item,
    canOpenAuthor: canOpenLibraryAuthor(item, 'later'),
    hasMenu: hasLibraryCardMenu(item),
    watched: effectiveWatched,
    effectiveWatched,
    durationText,
    playCountText,
    statusText,
    progress,
    displayAuthor,
  };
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
 * Pure row packer turning a flat `WatchLaterVideoItem[]` list into responsive
 * `VirtualList` rows of `columns` items each.
 */
export function buildWatchLaterRows(
  items: readonly WatchLaterVideoItem[],
  columns: number,
): readonly WatchLaterVirtualRow[] {
  if (items.length === 0) {
    return EMPTY_ROWS;
  }
  const cols = Number.isFinite(columns) ? Math.max(1, Math.floor(columns)) : 1;
  return chunkIntoRows(items, cols).map((rowItems, rowIndex) => ({
    rowIndex,
    key: `row:${cols}:${rowIndex}`,
    items: rowItems,
  }));
}

export function createWatchLaterStore(
  deps?: WatchLaterStoreDeps | UiIntentEmitter,
  initial?: WatchLaterProjection | null,
  initialFailure?: LoadFailure | null,
): WatchLaterStore {
  const resolvedDeps: WatchLaterStoreDeps =
    typeof deps === 'function' ? { emitIntent: deps } : (deps ?? {});
  const emitIntent = resolvedDeps.emitIntent ?? emitUiIntent;
  const readQueueVisible = resolvedDeps.queueVisible;
  const overlay = resolvedDeps.overlay;

  const authRequiredSig = signal<boolean>(DEFAULT_WATCH_LATER_PROJECTION.authRequired);
  const loadingSig = signal<boolean>(DEFAULT_WATCH_LATER_PROJECTION.loading);
  const pendingSig = signal<boolean>(DEFAULT_WATCH_LATER_PROJECTION.pending);
  const filterPendingSig = signal<boolean>(DEFAULT_WATCH_LATER_PROJECTION.filterPending);
  const rawTotalCountSig = signal<number>(DEFAULT_WATCH_LATER_PROJECTION.totalCount);
  const rawItemsSig = signal<readonly LibraryVideoItemProjection[]>(EMPTY_RAW_ITEMS);
  const coarseSig = signal<boolean>(DEFAULT_WATCH_LATER_PROJECTION.coarse);
  const initialScrollYSig = signal<number>(DEFAULT_WATCH_LATER_PROJECTION.initialScrollY);
  const loadFailureSig = signal<LoadFailure | null>(normalizeLoadFailure(initialFailure));

  const authRequired = computed<boolean>(() => authRequiredSig());
  const gate = computed<WatchLaterGateView | null>(() =>
    authRequiredSig() ? WATCH_LATER_AUTH_GATE : null,
  );
  const requiresLogin = computed<boolean>(() => authRequiredSig());
  const topTabs = computed<readonly WatchLaterTopTabItem[]>(() => DEFAULT_WATCH_LATER_TOP_TABS);
  const activeTopTab = computed<WatchLaterTopTabId>(() => 'later');
  const pending = computed<boolean>(() => pendingSig());
  const filterPending = computed<boolean>(() => filterPendingSig());
  const activeFilter = computed<WatchLaterFilterId>(() =>
    filterPendingSig() ? 'unfinished' : 'all',
  );

  const formattedAllItems = computed<readonly WatchLaterVideoItem[]>(() =>
    rawItemsSig().map(formatWatchLaterVideoItem),
  );

  const totalCount = computed<number>(() => {
    if (authRequiredSig()) return 0;
    return Math.max(rawTotalCountSig(), rawItemsSig().length);
  });

  const watchedCount = computed<number>(() => {
    if (authRequiredSig()) return 0;
    let derivedWatched = 0;
    const all = formattedAllItems();
    for (let i = 0; i < all.length; i++) {
      if (all[i]!.effectiveWatched) {
        derivedWatched += 1;
      }
    }
    return derivedWatched;
  });

  const unfinishedCount = computed<number>(() => Math.max(0, totalCount() - watchedCount()));

  const items = computed<readonly WatchLaterVideoItem[]>(() => {
    if (authRequiredSig()) return [];
    const all = formattedAllItems();
    if (!filterPendingSig()) return all;
    return all.filter((entry) => !entry.effectiveWatched);
  });

  const loading = computed<boolean>(() => !authRequiredSig() && loadingSig() && totalCount() === 0);

  const mode = computed<WatchLaterContentMode>(() => {
    if (items().length > 0) return 'items';
    return loading() ? 'skeleton' : 'empty';
  });

  const showSkeleton = computed<boolean>(() => mode() === 'skeleton');

  const allLabel = computed<string>(() => (showSkeleton() ? '全部' : `全部 ${totalCount()}`));
  const unfinishedLabel = computed<string>(() =>
    showSkeleton() ? '未看完' : `未看完 ${unfinishedCount()}`,
  );
  const filterTabs = computed<readonly WatchLaterFilterTab[]>(() => [
    { id: 'all', label: allLabel() },
    { id: 'unfinished', label: unfinishedLabel() },
  ]);

  const queueVisible = computed<boolean>(() => Boolean(readQueueVisible?.() ?? false));
  const showQueue = computed<boolean>(() => !authRequiredSig() && totalCount() > 0);
  const hasCleanMenu = computed<boolean>(() => !authRequiredSig() && totalCount() > 0);
  const showToolbar = computed<boolean>(
    () => showSkeleton() || (showQueue() && (queueVisible() || hasCleanMenu())),
  );

  const emptyText = computed<string>(() => {
    if (authRequiredSig()) return '';
    return filterPendingSig() ? '列表里的视频都看完了' : '稍后再看列表为空';
  });
  const hintText = computed<string>(() => {
    if (authRequiredSig() || filterPendingSig()) return '';
    return '可在任意视频卡片「⋯」或播放页一键加入';
  });
  const resetLabel = computed<string | null>(() => {
    if (authRequiredSig() || !filterPendingSig()) return null;
    return allLabel();
  });

  const playableCount = computed<number>(() => {
    const list = items();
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
  const coarse = computed<boolean>(() => coarseSig());
  const initialScrollY = computed<number>(() => initialScrollYSig());
  const loadFailure = computed<LoadFailure | null>(() => loadFailureSig());

  function emit(intent: WatchLaterActionIntent): void {
    emitIntent(intent);
  }

  function sync(input?: WatchLaterProjection | null, rawLoadFailure?: LoadFailure | null): void {
    const src = input ?? DEFAULT_WATCH_LATER_PROJECTION;
    const nextAuthRequired = Boolean(src.authRequired);
    const nextLoading = Boolean(src.loading);
    const nextPending = Boolean(src.pending);
    const nextFilterPending = !nextAuthRequired && Boolean(src.filterPending);
    const nextTotalCount = nextAuthRequired ? 0 : sanitizeCount(src.totalCount);
    const nextItems =
      nextAuthRequired || src.items.length === 0 ? EMPTY_RAW_ITEMS : src.items.slice();
    const nextCoarse = Boolean(src.coarse);
    const nextInitialScrollY = sanitizeNonNegative(src.initialScrollY);
    const nextLoadFailure = normalizeLoadFailure(rawLoadFailure);

    batch(() => {
      if (untrack(authRequiredSig) !== nextAuthRequired) authRequiredSig(nextAuthRequired);
      if (untrack(loadingSig) !== nextLoading) loadingSig(nextLoading);
      if (untrack(pendingSig) !== nextPending) pendingSig(nextPending);
      if (untrack(filterPendingSig) !== nextFilterPending) filterPendingSig(nextFilterPending);
      if (untrack(rawTotalCountSig) !== nextTotalCount) rawTotalCountSig(nextTotalCount);
      if (!sameVideoList(untrack(rawItemsSig), nextItems)) rawItemsSig(nextItems);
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
    sync(DEFAULT_WATCH_LATER_PROJECTION, null);
  }

  function retry(phase?: LoadFailurePhase): void {
    emitIntent({ kind: 'retry', ...(phase ? { phase } : {}) });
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
    if (untrack(pendingSig) || !untrack(hasCleanMenu) || overlay === undefined) {
      return;
    }
    const total = untrack(totalCount);
    const watched = untrack(watchedCount);
    const actions: Array<{ readonly spec: MenuItemSpec; readonly run: () => void }> = [];

    if (watched > 0) {
      actions.push({
        spec: { key: 'clearViewed', label: '清除已看完视频', icon: 'eraser' },
        run: () => {
          overlay.openConfirm({
            title: '清除已看完视频',
            message: '从稍后再看移除所有已看完的视频？',
            confirmLabel: '清除',
            danger: true,
            onConfirm: () => {
              emit({ kind: 'watchLaterAction', op: 'clearViewed' });
            },
          });
        },
      });
    }

    if (total > 0) {
      actions.push({
        spec: {
          key: 'clearAll',
          label: '清空稍后再看',
          icon: 'trash',
          danger: true,
          ...(actions.length > 0 ? { group: 1 } : {}),
        },
        run: () => {
          overlay.openConfirm({
            title: '清空稍后再看',
            message: '清空 B 站稍后再看的全部视频？',
            confirmLabel: '清空',
            danger: true,
            onConfirm: () => {
              emit({ kind: 'watchLaterAction', op: 'clearAll' });
            },
          });
        },
      });
    }

    if (actions.length === 0) return;

    overlay.openMenu({
      kind: 'later',
      items: actions.map((entry) => entry.spec),
      anchor: anchor ?? [0, 0, 44, 44],
      onSelect: (index) => {
        actions[index]?.run();
      },
    });
  }

  function findItemById(id: string): WatchLaterVideoItem | undefined {
    const trimmed = id.trim();
    if (trimmed.length === 0) return undefined;
    return untrack(items).find((entry) => entry.id === trimmed);
  }

  function openItem(id: string): void {
    const item = findItemById(id);
    if (item === undefined || item.unavailable || !item.canOpen) {
      return;
    }
    emit({ kind: 'watchLaterAction', op: 'openItem', id: item.id });
  }

  function openAuthor(mid: string): void {
    const trimmed = mid.trim();
    if (trimmed.length === 0) {
      return;
    }
    emit({ kind: 'watchLaterAction', op: 'openAuthor', mid: trimmed });
  }

  function removeItem(id: string): void {
    if (untrack(pendingSig)) {
      return;
    }
    const item = findItemById(id);
    if (item === undefined || !item.canRemove) {
      return;
    }
    emit({ kind: 'watchLaterAction', op: 'removeItem', id: item.id });
  }

  function openItemMenu(id: string, anchor?: AnchorBoxTuple): void {
    const item = findItemById(id);
    if (item === undefined || item.unavailable || !item.hasMenu) {
      return;
    }
    openLibraryCardMenu({
      overlay,
      item,
      source: 'later',
      remove: 'later',
      queueVisible: untrack(queueVisible),
      anchor,
      onQueueNext: () => {
        emit({ kind: 'watchLaterAction', op: 'queueNext', id: item.id });
      },
      onEnqueue: () => {
        emit({ kind: 'watchLaterAction', op: 'enqueue', id: item.id });
      },
      onOpenAuthor: () => {
        openAuthor(item.authorId);
      },
      onBlockAuthor: () => {
        emit({ kind: 'watchLaterAction', op: 'blockAuthor', id: item.id });
      },
      onRemove: () => {
        removeItem(item.id);
      },
    });
  }

  function goLogin(): void {
    emit({ kind: 'watchLaterAction', op: 'goLogin' });
  }

  if (initial !== undefined && initial !== null) {
    sync(initial, initialFailure);
  }

  return {
    authRequired,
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
    reset,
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
