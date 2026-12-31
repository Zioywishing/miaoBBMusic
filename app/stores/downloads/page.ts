import { batch, computed, signal, untrack, type Accessor } from '@lim/signals-runtime';
import {
  normalizeLoadFailure,
  sameLoadFailure,
  type LoadFailure,
  type LoadFailurePhase,
} from '../../contracts/loadFailure';
import type {
  DownloadItemProjection,
  DownloadsProjection,
  DownloadTabId,
} from '../../contracts/m2';
import { emitUiIntent, type UiIntent } from '../../native/uiIntents';

export type { DownloadItemProjection, DownloadsProjection, DownloadTabId };

export type DownloadsPageStoreInput = DownloadsProjection & {
  readonly loadFailure?: LoadFailure | null | undefined;
};

export const DOWNLOAD_QUOTA_PRESETS = [1, 2, 5, 10, 20] as const;
export type DownloadQuotaGb = (typeof DOWNLOAD_QUOTA_PRESETS)[number];

export const DOWNLOADS_EMPTY_HINT = '可在视频播放页「···」菜单中选择「缓存到本地」';
export const DOWNLOADS_WARNING_TEXT = '缓存空间接近上限';

const BYTES_PER_GB = 1024 * 1024 * 1024;
const DEFAULT_QUOTA_BYTES = 2 * BYTES_PER_GB;

const EMPTY_ITEMS: readonly DownloadItemProjection[] = Object.freeze([]);
const EMPTY_IDS: readonly string[] = Object.freeze([]);

export interface DownloadTabEntry {
  readonly id: DownloadTabId;
  readonly label: string;
}

export interface DownloadsPageStore {
  readonly known: Accessor<boolean>;
  readonly loading: Accessor<boolean>;
  readonly showSkeleton: Accessor<boolean>;
  readonly tab: Accessor<DownloadTabId>;
  readonly totalBytes: Accessor<number>;
  readonly quotaBytes: Accessor<number>;
  readonly usedLabel: Accessor<string>;
  readonly quotaLabel: Accessor<string>;
  readonly usageSummary: Accessor<string>;
  readonly usageRatio: Accessor<number>;
  readonly warning: Accessor<boolean>;
  readonly totalCount: Accessor<number>;
  readonly doneCount: Accessor<number>;
  readonly activeCount: Accessor<number>;
  readonly queueVisible: Accessor<boolean>;
  readonly coarse: Accessor<boolean>;
  readonly loadFailure: Accessor<LoadFailure | null>;
  readonly items: Accessor<readonly DownloadItemProjection[]>;
  readonly visibleItems: Accessor<readonly DownloadItemProjection[]>;
  readonly tabs: Accessor<readonly DownloadTabEntry[]>;
  readonly emptyTitle: Accessor<string>;
  readonly emptyHint: Accessor<string>;
  readonly canClearAll: Accessor<boolean>;
  readonly canPlayAll: Accessor<boolean>;
  readonly canBatchManage: Accessor<boolean>;
  readonly activeQuotaGb: Accessor<DownloadQuotaGb | null>;
  readonly quotaExpanded: Accessor<boolean>;
  readonly batchMode: Accessor<boolean>;
  readonly selectedIds: Accessor<readonly string[]>;
  readonly selectedCount: Accessor<number>;
  readonly allSelected: Accessor<boolean>;
  isSelected(id: string): boolean;
  sync(input: DownloadsPageStoreInput, loadFailure?: LoadFailure | null): void;
  retry(phase?: LoadFailurePhase): void;
  toggleQuotaExpanded(): void;
  setQuotaExpanded(open: boolean): void;
  selectQuota(quotaGb: DownloadQuotaGb): void;
  clearAll(): void;
  selectTab(id: DownloadTabId): void;
  playAll(): void;
  enterBatchMode(): void;
  exitBatchMode(): void;
  toggleBatchMode(): void;
  toggleSelect(id: string): void;
  toggleSelectAll(): void;
  removeSelected(): void;
  openItem(item: DownloadItemProjection): void;
  pauseItem(id: string): void;
  resumeItem(id: string): void;
  cancelItem(id: string): void;
  removeItem(id: string): void;
  removeOrCancelItem(item: DownloadItemProjection): void;
}

export const DEFAULT_DOWNLOADS_PROJECTION: DownloadsProjection = Object.freeze({
  known: false,
  loading: false,
  tab: 'all',
  totalBytes: 0,
  quotaBytes: DEFAULT_QUOTA_BYTES,
  usedLabel: '0 B',
  quotaLabel: '2 GB',
  usageRatio: 0,
  warning: false,
  totalCount: 0,
  doneCount: 0,
  activeCount: 0,
  queueVisible: false,
  coarse: false,
  items: EMPTY_ITEMS,
});

export function normalizeDownloadTab(raw: unknown): DownloadTabId {
  if (raw === 'completed' || raw === 'active') return raw;
  return 'all';
}

export function resolveActiveQuotaGb(
  quotaBytes: number,
  quotaLabel: string,
): DownloadQuotaGb | null {
  for (let i = 0; i < DOWNLOAD_QUOTA_PRESETS.length; i++) {
    const gb = DOWNLOAD_QUOTA_PRESETS[i]!;
    if (quotaBytes === gb * BYTES_PER_GB) {
      return gb;
    }
  }
  const trimmed = quotaLabel.trim();
  for (let i = 0; i < DOWNLOAD_QUOTA_PRESETS.length; i++) {
    const gb = DOWNLOAD_QUOTA_PRESETS[i]!;
    if (trimmed === `${gb} GB`) {
      return gb;
    }
  }
  return null;
}

export function isDownloadItemCompleted(item: DownloadItemProjection): boolean {
  return item.status === 'completed' || item.operation === 'play';
}

export function isDownloadItemFailed(item: DownloadItemProjection): boolean {
  return item.status === 'failed' || item.operation === 'retry';
}

export function isDownloadItemPaused(item: DownloadItemProjection): boolean {
  return !isDownloadItemFailed(item) && (item.status === 'paused' || item.operation === 'resume');
}

export function isDownloadItemTrackable(item: DownloadItemProjection): boolean {
  return !isDownloadItemCompleted(item) && !isDownloadItemFailed(item);
}

function sanitizeCount(value: number): number {
  if (!Number.isFinite(value)) return 0;
  return Math.max(0, Math.floor(value));
}

function sanitizeBytes(value: number): number {
  if (!Number.isFinite(value)) return 0;
  return Math.max(0, value);
}

function clampRatio(value: number): number {
  if (!Number.isFinite(value)) return 0;
  return Math.max(0, Math.min(1, value));
}

function sameDownloadItem(a: DownloadItemProjection, b: DownloadItemProjection): boolean {
  return (
    a.id === b.id &&
    a.title === b.title &&
    a.coverAsset === b.coverAsset &&
    a.status === b.status &&
    a.operation === b.operation &&
    a.removeKind === b.removeKind &&
    a.metaText === b.metaText &&
    a.progress === b.progress &&
    a.visible === b.visible
  );
}

function sameDownloadList(
  a: readonly DownloadItemProjection[],
  b: readonly DownloadItemProjection[],
): boolean {
  if (a === b) return true;
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i++) {
    const left = a[i];
    const right = b[i];
    if (left === undefined || right === undefined || !sameDownloadItem(left, right)) {
      return false;
    }
  }
  return true;
}

function sameStringList(a: readonly string[], b: readonly string[]): boolean {
  if (a === b) return true;
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i++) {
    if (a[i] !== b[i]) return false;
  }
  return true;
}

export function createDownloadsPageStore(
  emitIntent: (intent: UiIntent) => void = emitUiIntent,
  initial?: DownloadsPageStoreInput,
  initialLoadFailure?: LoadFailure | null,
): DownloadsPageStore {
  const knownSig = signal(DEFAULT_DOWNLOADS_PROJECTION.known);
  const loadingSig = signal(DEFAULT_DOWNLOADS_PROJECTION.loading);
  const tabSig = signal<DownloadTabId>(DEFAULT_DOWNLOADS_PROJECTION.tab);
  const totalBytesSig = signal(DEFAULT_DOWNLOADS_PROJECTION.totalBytes);
  const quotaBytesSig = signal(DEFAULT_DOWNLOADS_PROJECTION.quotaBytes);
  const usedLabelSig = signal(DEFAULT_DOWNLOADS_PROJECTION.usedLabel);
  const quotaLabelSig = signal(DEFAULT_DOWNLOADS_PROJECTION.quotaLabel);
  const rawUsageRatioSig = signal(DEFAULT_DOWNLOADS_PROJECTION.usageRatio);
  const rawWarningSig = signal(DEFAULT_DOWNLOADS_PROJECTION.warning);
  const totalCountSig = signal(DEFAULT_DOWNLOADS_PROJECTION.totalCount);
  const doneCountSig = signal(DEFAULT_DOWNLOADS_PROJECTION.doneCount);
  const activeCountSig = signal(DEFAULT_DOWNLOADS_PROJECTION.activeCount);
  const queueVisibleSig = signal(DEFAULT_DOWNLOADS_PROJECTION.queueVisible);
  const coarseSig = signal(DEFAULT_DOWNLOADS_PROJECTION.coarse);
  const loadFailureSig = signal<LoadFailure | null>(null);
  const itemsSig = signal<readonly DownloadItemProjection[]>(EMPTY_ITEMS);

  // Page-local interactive state.
  const quotaExpandedSig = signal(false);
  const batchModeSig = signal(false);
  const selectedIdsSig = signal<readonly string[]>(EMPTY_IDS);

  const showSkeleton = computed<boolean>(
    () => loadingSig() && !knownSig() && loadFailureSig()?.phase !== 'initial',
  );

  const usageRatio = computed<number>(() => clampRatio(rawUsageRatioSig()));

  const warning = computed<boolean>(() => rawWarningSig() || rawUsageRatioSig() >= 0.9);

  const usageSummary = computed<string>(() => `已用 ${usedLabelSig()} / ${quotaLabelSig()}`);

  const visibleItems = computed<readonly DownloadItemProjection[]>((prev) => {
    const all = itemsSig();
    const next = all.filter((item) => item.visible);
    if (next.length === 0) return EMPTY_ITEMS;
    if (prev !== undefined && sameDownloadList(prev, next)) return prev;
    return next;
  });

  const tabs = computed<readonly DownloadTabEntry[]>((prev) => {
    const next: readonly DownloadTabEntry[] = [
      { id: 'all', label: `全部 ${totalCountSig()}` },
      { id: 'completed', label: `已完成 ${doneCountSig()}` },
      { id: 'active', label: `下载中 ${activeCountSig()}` },
    ];
    if (
      prev !== undefined &&
      prev.length === 3 &&
      prev[0]!.label === next[0]!.label &&
      prev[1]!.label === next[1]!.label &&
      prev[2]!.label === next[2]!.label
    ) {
      return prev;
    }
    return next;
  });

  const emptyTitle = computed<string>(() => {
    const current = tabSig();
    if (current === 'completed') return '暂无已完成的离线缓存';
    if (current === 'active') return '当前没有进行中的下载任务';
    return '暂无离线缓存';
  });

  const emptyHint: Accessor<string> = () => DOWNLOADS_EMPTY_HINT;

  const canClearAll = computed<boolean>(() => !showSkeleton() && totalCountSig() > 0);

  const canPlayAll = computed<boolean>(
    () => !showSkeleton() && queueVisibleSig() && tabSig() !== 'active' && doneCountSig() >= 2,
  );

  const canBatchManage = computed<boolean>(() => !showSkeleton() && visibleItems().length > 0);

  const activeQuotaGb = computed<DownloadQuotaGb | null>(() =>
    resolveActiveQuotaGb(quotaBytesSig(), quotaLabelSig()),
  );

  const selectedSet = computed<ReadonlySet<string>>(() => new Set(selectedIdsSig()));

  const selectedCount = computed<number>(() => selectedIdsSig().length);

  const allSelected = computed<boolean>(() => {
    const visible = visibleItems();
    return visible.length > 0 && selectedIdsSig().length === visible.length;
  });

  function isSelected(id: string): boolean {
    return selectedSet().has(id);
  }

  function clearSelection(): void {
    if (untrack(selectedIdsSig).length > 0) {
      selectedIdsSig(EMPTY_IDS);
    }
  }

  function exitBatchMode(): void {
    batch(() => {
      if (untrack(batchModeSig)) batchModeSig(false);
      clearSelection();
    });
  }

  function enterBatchMode(): void {
    if (untrack(showSkeleton) || untrack(visibleItems).length === 0) return;
    if (!untrack(batchModeSig)) {
      batchModeSig(true);
    }
  }

  function toggleBatchMode(): void {
    if (untrack(batchModeSig)) {
      exitBatchMode();
    } else {
      enterBatchMode();
    }
  }

  function toggleSelect(id: string): void {
    if (!id) return;
    const visible = untrack(visibleItems);
    if (!visible.some((item) => item.id === id)) return;
    const cur = untrack(selectedIdsSig);
    const exists = cur.includes(id);
    if (exists) {
      const next = cur.filter((entry) => entry !== id);
      selectedIdsSig(next.length === 0 ? EMPTY_IDS : next);
      return;
    }
    const nextSet = new Set(cur);
    nextSet.add(id);
    // Keep selection order aligned with visible item order for deterministic batch ops.
    const ordered = visible.filter((item) => nextSet.has(item.id)).map((item) => item.id);
    selectedIdsSig(ordered.length === 0 ? EMPTY_IDS : ordered);
  }

  function toggleSelectAll(): void {
    const visible = untrack(visibleItems);
    if (visible.length === 0) {
      clearSelection();
      return;
    }
    if (untrack(allSelected)) {
      clearSelection();
    } else {
      selectedIdsSig(visible.map((item) => item.id));
    }
  }

  function removeSelected(): void {
    const ids = untrack(selectedIdsSig);
    if (ids.length === 0) return;
    const payload = ids.slice();
    exitBatchMode();
    emitIntent({ kind: 'downloadAction', op: 'removeBatch', ids: payload });
  }

  function toggleQuotaExpanded(): void {
    if (untrack(showSkeleton)) return;
    quotaExpandedSig(!untrack(quotaExpandedSig));
  }

  function setQuotaExpanded(open: boolean): void {
    const next = open && !untrack(showSkeleton);
    if (untrack(quotaExpandedSig) !== next) {
      quotaExpandedSig(next);
    }
  }

  function selectQuota(quotaGb: DownloadQuotaGb): void {
    if (untrack(quotaExpandedSig)) {
      quotaExpandedSig(false);
    }
    emitIntent({ kind: 'downloadAction', op: 'setQuota', quotaGb });
  }

  function clearAll(): void {
    if (!untrack(canClearAll)) return;
    emitIntent({ kind: 'downloadAction', op: 'clearAll' });
  }

  function selectTab(id: DownloadTabId): void {
    const normalized = normalizeDownloadTab(id);
    exitBatchMode();
    if (normalized === 'all') {
      emitIntent({ kind: 'replace', route: 'downloads' });
    } else {
      emitIntent({ kind: 'replace', route: 'downloads', params: { tab: normalized } });
    }
  }

  function playAll(): void {
    if (!untrack(canPlayAll)) return;
    emitIntent({ kind: 'downloadAction', op: 'playAll' });
  }

  function openItem(item: DownloadItemProjection): void {
    if (untrack(batchModeSig)) {
      toggleSelect(item.id);
      return;
    }
    if (isDownloadItemCompleted(item)) {
      emitIntent({ kind: 'downloadAction', op: 'play', id: item.id });
    } else {
      emitIntent({ kind: 'downloadAction', op: 'detail', id: item.id });
    }
  }

  function pauseItem(id: string): void {
    if (!id) return;
    emitIntent({ kind: 'downloadAction', op: 'pause', id });
  }

  function resumeItem(id: string): void {
    if (!id) return;
    emitIntent({ kind: 'downloadAction', op: 'resume', id });
  }

  function cancelItem(id: string): void {
    if (!id) return;
    emitIntent({ kind: 'downloadAction', op: 'cancel', id });
  }

  function removeItem(id: string): void {
    if (!id) return;
    emitIntent({ kind: 'downloadAction', op: 'remove', id });
  }

  function removeOrCancelItem(item: DownloadItemProjection): void {
    if (!item.id) return;
    if (item.removeKind === 'delete') {
      emitIntent({ kind: 'downloadAction', op: 'remove', id: item.id });
    } else if (item.removeKind === 'cancel') {
      emitIntent({ kind: 'downloadAction', op: 'cancel', id: item.id });
    }
  }

  function sync(input: DownloadsPageStoreInput, explicitFailure?: LoadFailure | null): void {
    const nextKnown = Boolean(input.known);
    const nextLoading = Boolean(input.loading);
    const nextTab = normalizeDownloadTab(input.tab);
    const nextTotalBytes = sanitizeBytes(input.totalBytes);
    const nextQuotaBytes = sanitizeBytes(input.quotaBytes);
    const nextUsedLabel = input.usedLabel || '0 B';
    const nextQuotaLabel = input.quotaLabel || '2 GB';
    const nextRatio = Number.isFinite(input.usageRatio) ? Math.max(0, input.usageRatio) : 0;
    const nextWarning = Boolean(input.warning);
    const nextTotalCount = sanitizeCount(input.totalCount);
    const nextDoneCount = sanitizeCount(input.doneCount);
    const nextActiveCount = sanitizeCount(input.activeCount);
    const nextQueueVisible = Boolean(input.queueVisible);
    const nextCoarse = Boolean(input.coarse);
    const nextLoadFailure = normalizeLoadFailure(
      explicitFailure !== undefined ? explicitFailure : input.loadFailure,
    );
    const nextItems = input.items.length === 0 ? EMPTY_ITEMS : input.items.slice();
    const prevTab = untrack(tabSig);

    batch(() => {
      if (untrack(knownSig) !== nextKnown) knownSig(nextKnown);
      if (untrack(loadingSig) !== nextLoading) loadingSig(nextLoading);
      if (prevTab !== nextTab) tabSig(nextTab);
      if (untrack(totalBytesSig) !== nextTotalBytes) totalBytesSig(nextTotalBytes);
      if (untrack(quotaBytesSig) !== nextQuotaBytes) quotaBytesSig(nextQuotaBytes);
      if (untrack(usedLabelSig) !== nextUsedLabel) usedLabelSig(nextUsedLabel);
      if (untrack(quotaLabelSig) !== nextQuotaLabel) quotaLabelSig(nextQuotaLabel);
      if (untrack(rawUsageRatioSig) !== nextRatio) rawUsageRatioSig(nextRatio);
      if (untrack(rawWarningSig) !== nextWarning) rawWarningSig(nextWarning);
      if (untrack(totalCountSig) !== nextTotalCount) totalCountSig(nextTotalCount);
      if (untrack(doneCountSig) !== nextDoneCount) doneCountSig(nextDoneCount);
      if (untrack(activeCountSig) !== nextActiveCount) activeCountSig(nextActiveCount);
      if (untrack(queueVisibleSig) !== nextQueueVisible) queueVisibleSig(nextQueueVisible);
      if (untrack(coarseSig) !== nextCoarse) coarseSig(nextCoarse);
      if (!sameLoadFailure(untrack(loadFailureSig), nextLoadFailure)) {
        loadFailureSig(nextLoadFailure);
      }
      if (!sameDownloadList(untrack(itemsSig), nextItems)) {
        itemsSig(nextItems);
      }

      const nextSkeleton = nextLoading && !nextKnown && nextLoadFailure?.phase !== 'initial';
      const nextVisibleIds = nextItems.filter((item) => item.visible).map((item) => item.id);

      if (nextSkeleton) {
        if (untrack(quotaExpandedSig)) quotaExpandedSig(false);
        if (untrack(batchModeSig)) batchModeSig(false);
        clearSelection();
      } else if (prevTab !== nextTab || nextVisibleIds.length === 0) {
        if (untrack(batchModeSig)) batchModeSig(false);
        clearSelection();
      } else {
        const curSelected = untrack(selectedIdsSig);
        if (curSelected.length > 0) {
          const curSet = new Set(curSelected);
          const pruned = nextVisibleIds.filter((id) => curSet.has(id));
          if (!sameStringList(curSelected, pruned)) {
            selectedIdsSig(pruned.length === 0 ? EMPTY_IDS : pruned);
          }
        }
      }
    });
  }

  function retry(phase?: LoadFailurePhase): void {
    const resolvedPhase = phase ?? untrack(loadFailureSig)?.phase;
    if (resolvedPhase !== undefined) {
      emitIntent({ kind: 'retry', phase: resolvedPhase });
    } else {
      emitIntent({ kind: 'retry' });
    }
  }

  if (initial !== undefined) {
    sync(initial, initialLoadFailure);
  } else if (initialLoadFailure !== undefined) {
    const normalized = normalizeLoadFailure(initialLoadFailure);
    if (normalized !== null) {
      loadFailureSig(normalized);
    }
  }

  return {
    known: knownSig,
    loading: loadingSig,
    showSkeleton,
    tab: tabSig,
    totalBytes: totalBytesSig,
    quotaBytes: quotaBytesSig,
    usedLabel: usedLabelSig,
    quotaLabel: quotaLabelSig,
    usageSummary,
    usageRatio,
    warning,
    totalCount: totalCountSig,
    doneCount: doneCountSig,
    activeCount: activeCountSig,
    queueVisible: queueVisibleSig,
    coarse: coarseSig,
    loadFailure: loadFailureSig,
    items: itemsSig,
    visibleItems,
    tabs,
    emptyTitle,
    emptyHint,
    canClearAll,
    canPlayAll,
    canBatchManage,
    activeQuotaGb,
    quotaExpanded: quotaExpandedSig,
    batchMode: batchModeSig,
    selectedIds: selectedIdsSig,
    selectedCount,
    allSelected,
    isSelected,
    sync,
    retry,
    toggleQuotaExpanded,
    setQuotaExpanded,
    selectQuota,
    clearAll,
    selectTab,
    playAll,
    enterBatchMode,
    exitBatchMode,
    toggleBatchMode,
    toggleSelect,
    toggleSelectAll,
    removeSelected,
    openItem,
    pauseItem,
    resumeItem,
    cancelItem,
    removeItem,
    removeOrCancelItem,
  };
}
