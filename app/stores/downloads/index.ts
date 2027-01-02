import { batch, computed, signal, untrack, type Accessor } from '@lim/signals-runtime';
import type { TrayIntent } from '../../contracts/controls';
import {
  normalizeLoadFailure,
  sameLoadFailure,
  type LoadFailure,
  type LoadFailurePhase,
} from '../../contracts/loadFailure';
import type {
  DownloadErrorKind,
  DownloadItemProjection,
  DownloadMode,
  DownloadStatus,
  DownloadsProjection,
  DownloadTabId,
} from '../../contracts/downloads';
import { clampUnicodeChars, emitUiIntent, type UiIntentEmitter } from '../../native/uiIntents';
import {
  clamp01,
  sameStringList,
  sanitizeCount,
  sanitizeNonNegative,
} from '../../utils/collections';
import {
  classifyDownloadError,
  formatBinaryBytes,
  formatDownloadMeta,
  formatQuotaBytes,
} from '../../utils/format';
import type { TsOverlayStore } from '../overlay';

export type {
  DownloadErrorKind,
  DownloadItemProjection,
  DownloadMode,
  DownloadStatus,
  DownloadsProjection,
  DownloadTabId,
};

// ---------------------------------------------------------------------------
// 1. Download Drawer & Batch Execution Engine (M6 Player Drawer RPC)
// ---------------------------------------------------------------------------

const limit = 30;
const unknown = '无法确认缓存状态，请重试';
const missing = '无法确认视频或分 P，请刷新详情后重试';
const empty = '请选择要缓存的分集';
type Mode = 'audio' | 'video';
type Source = {
  op: 'source';
  video: string;
  part: string;
  ep: string;
  bvid: string;
  videoId: string;
  id: string;
  first: string;
  parts: number;
};
type Episode = { video: string; ep: string; pgc: boolean; section: number; count: number };
type Candidate = {
  video: string;
  part: string;
  label: string;
  index: number;
  raw: string;
  mode: string;
};
type Rows = { op: 'rows'; episodes: boolean; video: string; part: string; rows: Candidate[] };
type Drawer = {
  op: 'drawer';
  available: number;
  current: number | null;
  selected: number[] | null;
  same: boolean;
  limitHit: boolean;
  pending: boolean;
  quality: number | null;
  playingQuality: number;
  qualities: number[];
  audio: boolean;
  singleStatus: string;
};
type Summary = {
  added: number;
  retried: number;
  skipped: number;
  failed: number;
  attempts: number;
  failure: string;
};
type Receipt =
  | { kind: 'preflight'; error: string }
  | { kind: 'failed'; error: string }
  | {
      kind: 'saved';
      matching: boolean;
      mode: boolean;
      raw: string;
      retry: boolean;
      fresh: boolean | null;
    }
  | { kind: 'exhausted' };
type Step = {
  op: 'step';
  state: Summary | null;
  remaining: number;
  skipped: number;
  receipt: Receipt | null;
};
type Input =
  | Source
  | Rows
  | Drawer
  | Step
  | { op: 'episodes'; video: string; rows: Episode[] }
  | { op: 'select'; rows: { video: string; part: string; mode: string }[] }
  | { op: 'resolve'; episodes: boolean; count: number; current: number }
  | { op: 'guard'; loading: boolean; valid: boolean; matches: boolean; error: boolean }
  | { op: 'open'; same: boolean; ready: boolean; inFlight: boolean }
  | { op: 'action'; mode: string; ready: boolean; pending: boolean; count: number; quality: number }
  | { op: 'busy' };

export type DownloadEvent =
  | Exclude<Input, Step>
  | { op: 'options'; video: string; part: string; page: number }
  | { op: 'received'; id: number; page: number; ok: boolean }
  | { op: 'reset' | 'invalidate' }
  | (Omit<Step, 'state'> & { id: number | null });

const invalid = (error: string) => ({ error });
const valid = (id: string) => !!id && id !== '0' && !id.includes(':');

function source(e: Source) {
  const canonical = e.ep ? 'ep' + e.ep : e.bvid || e.videoId || e.id;
  if (e.video && canonical && e.video !== canonical) return invalid(missing);
  return { video: e.video || canonical, part: e.part || e.first, episodes: e.parts <= 1 };
}

function episodes(video: string, rows: Episode[]) {
  // The first matching multi-episode PGC section takes precedence. Keep
  // original indices, including across batches. UGC flattens all sections.
  const ids = rows.map((r) => (r.pgc && r.ep ? 'ep' + r.ep : r.video));
  const active = rows.find(
    (r, i) => r.count > 1 && (r.pgc || video.startsWith('ep')) && ids[i] === video,
  );
  return { ids, section: active?.section ?? null };
}

function option(raw: string, existing: string, mode: Mode | '') {
  switch (raw) {
    case '':
      return { status: 'none', label: '', enabled: !!mode };
    case 'completed':
      return {
        status: 'completed',
        label: existing === 'audio' ? '已缓存音频' : '已缓存',
        enabled: false,
      };
    case 'paused':
    case 'queued':
    case 'downloading':
      return {
        status: 'active',
        label: raw === 'paused' ? '已暂停' : raw === 'queued' ? '排队中' : '下载中',
        enabled: false,
      };
    case 'failed':
      if (existing === 'audio' || existing === 'video') {
        const enabled = mode === existing;
        return {
          status: 'failed',
          enabled,
          label: enabled ? '失败，可重试' : existing === 'audio' ? '仅可重试音频' : '仅可重试视频',
        };
      }
  }
  return null;
}

function candidates(e: Rows) {
  const items = [];
  for (const r of e.rows) {
    if (!valid(r.video) || !valid(r.part)) return invalid(missing);
    const video = option(r.raw, r.mode, 'video'),
      audio = option(r.raw, r.mode, 'audio'),
      any = option(r.raw, r.mode, '');
    if (!video || !audio || !any) return invalid(unknown);
    const prefix = 'P' + (r.index + 1);
    const title = r.label.trim() || (e.episodes ? `第 ${r.index + 1} 集` : prefix);
    const displayTitle =
      e.episodes || title.toUpperCase().startsWith(prefix) ? title : prefix + ' · ' + title;
    items.push({
      key: r.video + '::' + r.part,
      videoId: r.video,
      partId: r.part,
      isCurrent: r.video === e.video && (r.part === e.part || (e.episodes && !e.part)),
      partTitle: title,
      displayTitle,
      status: video.status,
      recordStatus: r.raw,
      existingMode: r.mode,
      options: { video, audio, any },
    });
  }
  return { items };
}

function selection<T>(explicit: readonly T[] | null, current: T | null) {
  return (explicit ?? (current === null ? [] : [current])).slice(0, limit);
}

function allSelectedCount(n: number, available: number) {
  return n > 0 && n === Math.min(available, limit);
}

export type DownloadDraft = { source: string; items: readonly string[]; limit: boolean };

// The hit brings only eligible IDs in display order. The draft is scoped to
// the media tray, independently of the longer-lived host write and receipts.
export function pickDownload(
  draft: DownloadDraft | undefined,
  event: Extract<TrayIntent, { kind: 'pickDownload' }>,
): DownloadDraft {
  const { source, key, selected, first, currentEligible, available } = event;
  const items = selection(
    draft?.source === source ? selected.filter((k) => draft.items.includes(k)) : null,
    currentEligible ? source : null,
  );
  if (key === null)
    return {
      source,
      items: allSelectedCount(items.length, available) ? [] : first.slice(0, limit),
      limit: false,
    };
  const at = items.indexOf(key);
  if (at >= 0) items.splice(at, 1);
  else if (items.length < limit) items.push(key);
  else return { source, items, limit: true };
  return { source, items, limit: false };
}

const modes = [
  { mode: 'video', label: '视频', title: '缓存完整视频', primary: true },
  { mode: 'audio', label: '仅音频', title: '仅缓存音频', primary: false },
] as const;

function drawer(e: Drawer) {
  const explicit = e.same && e.selected !== null;
  const chosen = selection(explicit ? e.selected : null, e.current);
  const n = chosen.length;
  const full = allSelectedCount(n, e.available);
  const limitHit = explicit && n === limit && e.limitHit;
  return {
    chosen,
    limitHit,
    all: full ? 0 : Math.min(e.available, limit),
    toggle: full ? '取消全选' : '全选未缓存',
    count: `已选 ${n} / ${limit}`,
    notice: limitHit ? '单批最多选择 30 集' : e.available > limit ? '单批最多同时缓存 30 集' : '',
    submit: e.pending ? '正在加入队列…' : `开始缓存 (${n})`,
    singleLabel: e.pending ? '正在加入队列…' : e.singleStatus || '选择清晰度',
    modes: modes.map((m) => ({
      ...m,
      active: (m.mode === 'audio') === e.audio,
      intent: e.pending ? null : { kind: 'downloadAudio', enabled: m.mode === 'audio' },
    })),
    showQualities: !e.audio,
    canEdit: !e.pending,
    canAdd: n < limit,
    canSelect: !e.pending && e.available > 0,
    quality: e.quality ?? (e.playingQuality || 80),
    qualities: e.qualities.length ? e.qualities : [80, 64, 32],
    mode: e.audio ? 'audio' : 'video',
  };
}

function summary(s: Summary) {
  return [
    ['新增', s.added],
    ['重试', s.retried],
    ['跳过', s.skipped],
    ['失败', s.failed],
  ]
    .filter(([, n]) => !!n)
    .map(([label, n]) => `${label} ${n} 项`)
    .join('，');
}

function step(e: Step) {
  const state: Summary = e.state
    ? { ...e.state }
    : { added: 0, retried: 0, skipped: 0, failed: 0, attempts: 0, failure: '' };
  state.skipped += e.skipped;
  const stop = (reason: string) => invalid([summary(state), reason].filter(Boolean).join('。'));
  const receipt = e.receipt;
  if (receipt)
    switch (receipt.kind) {
      case 'preflight':
        return stop(receipt.error ? unknown + '（' + receipt.error + '）' : unknown);
      case 'failed':
        if (/quota|配额|空间不足/i.test(receipt.error))
          return stop('存储空间不足，已停止加入缓存队列');
        state.failed++;
        state.failure = receipt.error;
        break;
      case 'saved':
        if (!receipt.matching) return stop(unknown);
        if (receipt.raw === 'queued' && receipt.mode && receipt.fresh !== null) {
          if (receipt.retry) state.retried++;
          else if (receipt.fresh) state.added++;
          else state.skipped++;
        } else if (['completed', 'downloading', 'paused'].includes(receipt.raw)) state.skipped++;
        else return stop(unknown);
        break;
      case 'exhausted':
        break;
    }
  if (e.remaining && state.attempts < limit && receipt?.kind !== 'exhausted') {
    const delay = state.attempts ? 120 : 0;
    state.attempts++;
    return { state, delay };
  }
  state.skipped += e.remaining;
  if (!state.added && !state.retried)
    return stop(state.failure || '已有缓存或下载任务，未覆盖原记录');
  return { message: summary(state) };
}

export function downloadsEvent(e: Input) {
  switch (e.op) {
    case 'source':
      return source(e);
    case 'episodes':
      return episodes(e.video, e.rows);
    case 'rows':
      return candidates(e);
    case 'resolve':
      if (e.episodes && e.count <= 1) return { fallback: true };
      return e.current === 1 ? { fallback: false } : invalid(missing);
    case 'guard':
      if (e.loading) return invalid('正在读取缓存状态…');
      if (e.error) return { showError: true };
      if (!e.valid) return invalid(unknown);
      return e.matches ? {} : invalid('当前播放分集已变更，请重试');
    case 'drawer':
      return drawer(e);
    case 'select': {
      if (!e.rows.length) return invalid(empty);
      const keys = [];
      for (const row of e.rows) {
        if (!valid(row.video) || !valid(row.part)) return invalid(missing);
        if (row.mode !== 'audio' && row.mode !== 'video')
          return invalid('无法确认缓存模式，请重新选择');
        keys.push(row.video + '::' + row.part);
      }
      return { keys };
    }
    case 'step':
      return step(e);
    case 'open':
      return { load: !(e.same && (e.ready || e.inFlight)) };
    case 'action':
      if (
        !e.ready ||
        e.pending ||
        !e.count ||
        e.count > limit ||
        !['audio', 'video'].includes(e.mode)
      )
        return { send: false };
      return e.mode === 'video'
        ? { send: true, mode: e.mode, quality: e.quality }
        : { send: true, mode: e.mode };
    case 'busy':
      return invalid('正在加入缓存队列，请稍候');
    default:
      throw new Error('未知缓存操作');
  }
}

// ---------------------------------------------------------------------------
// 2. Unified Downloads Domain Store (Shared Core State + Page Store + RPC)
// ---------------------------------------------------------------------------

export const DOWNLOAD_QUOTA_PRESETS = [1, 2, 5, 10, 20] as const;
export type DownloadQuotaGb = (typeof DOWNLOAD_QUOTA_PRESETS)[number];

export const DOWNLOADS_EMPTY_HINT = '可在视频播放页「···」菜单中选择「缓存到本地」';
export const DOWNLOADS_WARNING_TEXT = '缓存空间接近上限';

const BYTES_PER_GB = 1024 * 1024 * 1024;
const DEFAULT_QUOTA_BYTES = 2 * BYTES_PER_GB;

const EMPTY_RAW_ITEMS: readonly DownloadItemProjection[] = Object.freeze([]);
const EMPTY_VIEW_ITEMS: readonly DownloadItemView[] = Object.freeze([]);
const EMPTY_IDS: readonly string[] = Object.freeze([]);
const EMPTY_TASK_MAP: ReadonlyMap<string, DownloadItemProjection> = new Map();
const EMPTY_STATUS_MAP: ReadonlyMap<string, DownloadKeyStatus> = new Map();

export type DownloadItemOperation = 'play' | 'retry' | 'resume' | 'pause';
export type DownloadRemoveKind = 'remove' | 'cancel';

export interface DownloadKeyStatus {
  readonly status: DownloadStatus;
  readonly mode: DownloadMode;
}

export interface DownloadItemView extends DownloadItemProjection {
  readonly rawTitle: string;
  readonly metaText: string;
  readonly progress: number;
  readonly operation: DownloadItemOperation;
  readonly removeKind: DownloadRemoveKind;
}

export interface DownloadTabEntry {
  readonly id: DownloadTabId;
  readonly label: string;
}

export type DownloadsPageStoreInput = DownloadsProjection & {
  readonly loadFailure?: LoadFailure | null | undefined;
};

export interface DownloadsDomainDeps {
  readonly emitIntent?: UiIntentEmitter | undefined;
  readonly queueVisible?: (() => boolean) | undefined;
  readonly overlay?: TsOverlayStore | undefined;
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
  readonly items: Accessor<readonly DownloadItemView[]>;
  readonly visibleItems: Accessor<readonly DownloadItemView[]>;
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
  reset(): void;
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
  openItem(item: Pick<DownloadItemView, 'id' | 'status'>): void;
  pauseItem(id: string): void;
  resumeItem(id: string): void;
  cancelItem(id: string): void;
  removeItem(id: string): void;
  removeOrCancelItem(item: Pick<DownloadItemView, 'id' | 'removeKind'>): void;
}

export type DownloadsRpc = (e: DownloadEvent) => unknown;

export interface DownloadsDomain {
  readonly rpc: DownloadsRpc;
  readonly page: DownloadsPageStore;
  readonly tasksById: Accessor<ReadonlyMap<string, DownloadItemProjection>>;
  readonly statusByKey: Accessor<ReadonlyMap<string, DownloadKeyStatus>>;
  reset(): void;
}

export const DEFAULT_DOWNLOADS_PROJECTION: DownloadsProjection = Object.freeze({
  known: false,
  loading: false,
  tab: 'all',
  totalBytes: 0,
  quotaBytes: DEFAULT_QUOTA_BYTES,
  coarse: false,
  items: EMPTY_RAW_ITEMS,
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

export function isDownloadItemCompleted(item: Pick<DownloadItemView, 'status'>): boolean {
  return item.status === 'completed';
}

export function isDownloadItemFailed(item: Pick<DownloadItemView, 'status'>): boolean {
  return item.status === 'failed';
}

export function isDownloadItemPaused(item: Pick<DownloadItemView, 'status'>): boolean {
  return item.status === 'paused';
}

export function isDownloadItemTrackable(item: Pick<DownloadItemView, 'status'>): boolean {
  return item.status !== 'completed' && item.status !== 'failed';
}

// Only label metadata crosses this boundary. The host selects every queue entry itself.
function playbackTitle(title: string): string {
  return clampUnicodeChars(title.split('\0').join(''), 512);
}

function formatTaskDisplayTitle(title: string, partTitle: string): string {
  if (partTitle.length === 0 || title.includes(partTitle)) {
    return title;
  }
  if (title.length === 0) {
    return partTitle;
  }
  return `${title} · ${partTitle}`;
}

function deriveOperation(status: DownloadStatus): DownloadItemOperation {
  switch (status) {
    case 'completed':
      return 'play';
    case 'failed':
      return 'retry';
    case 'paused':
      return 'resume';
    default:
      return 'pause';
  }
}

function deriveRemoveKind(status: DownloadStatus): DownloadRemoveKind {
  return status === 'completed' || status === 'failed' ? 'remove' : 'cancel';
}

function statusPriority(status: DownloadStatus): number {
  switch (status) {
    case 'completed':
      return 5;
    case 'downloading':
      return 4;
    case 'queued':
      return 3;
    case 'paused':
      return 2;
    case 'failed':
      return 1;
  }
}

function sameRawDownloadItem(a: DownloadItemProjection, b: DownloadItemProjection): boolean {
  return (
    a.id === b.id &&
    a.videoId === b.videoId &&
    a.partId === b.partId &&
    a.title === b.title &&
    a.partTitle === b.partTitle &&
    a.coverAsset === b.coverAsset &&
    a.status === b.status &&
    a.mode === b.mode &&
    a.quality === b.quality &&
    a.qualityLabel === b.qualityLabel &&
    a.totalBytes === b.totalBytes &&
    a.downloadedBytes === b.downloadedBytes &&
    a.speedBytesPerSec === b.speedBytesPerSec &&
    (a.errorCode ?? null) === (b.errorCode ?? null) &&
    (a.httpStatus ?? null) === (b.httpStatus ?? null) &&
    (a.errorMessage ?? null) === (b.errorMessage ?? null)
  );
}

function sameTaskMap(
  idsA: readonly string[],
  mapA: ReadonlyMap<string, DownloadItemProjection>,
  nextItems: readonly DownloadItemProjection[],
): boolean {
  if (idsA.length !== nextItems.length) return false;
  for (let i = 0; i < nextItems.length; i++) {
    const nextItem = nextItems[i]!;
    if (idsA[i] !== nextItem.id) return false;
    const prevItem = mapA.get(nextItem.id);
    if (prevItem === undefined || !sameRawDownloadItem(prevItem, nextItem)) {
      return false;
    }
  }
  return true;
}

function deriveItemView(raw: DownloadItemProjection): DownloadItemView {
  const classified =
    raw.status === 'failed'
      ? classifyDownloadError(raw.errorCode, raw.httpStatus, raw.errorMessage)
      : null;
  const meta = formatDownloadMeta({
    ...raw,
    errorKind: classified?.kind,
    safeErrorMessage: classified?.message ?? null,
  });
  return {
    ...raw,
    rawTitle: raw.title,
    title: formatTaskDisplayTitle(raw.title, raw.partTitle),
    metaText: meta.text,
    progress: raw.status === 'completed' ? 1 : clamp01(meta.progress),
    operation: deriveOperation(raw.status),
    removeKind: deriveRemoveKind(raw.status),
  };
}

function matchesDownloadTab(status: DownloadStatus, tab: DownloadTabId): boolean {
  if (tab === 'completed') return status === 'completed';
  if (tab === 'active') return status !== 'completed';
  return true;
}

function isQuotaWarning(totalBytes: number, quotaBytes: number): boolean {
  if (quotaBytes <= 0 || !Number.isFinite(quotaBytes) || !Number.isFinite(totalBytes)) {
    return false;
  }
  return BigInt(Math.floor(Math.max(0, totalBytes))) * 10n >= BigInt(Math.floor(quotaBytes)) * 9n;
}

export function createDownloadsDomain(deps?: DownloadsDomainDeps): DownloadsDomain {
  const emitIntent: UiIntentEmitter = deps?.emitIntent ?? emitUiIntent;
  const queueVisibleReader = deps?.queueVisible;
  const overlay = deps?.overlay;

  // Shared core state across the Downloads page and M6 player download drawer RPC.
  const orderedIdsSig = signal<readonly string[]>(EMPTY_IDS);
  const tasksByIdSig = signal<ReadonlyMap<string, DownloadItemProjection>>(EMPTY_TASK_MAP);

  const statusByKey = computed<ReadonlyMap<string, DownloadKeyStatus>>(() => {
    const map = tasksByIdSig();
    if (map.size === 0) return EMPTY_STATUS_MAP;
    const out = new Map<string, DownloadKeyStatus>();
    for (const item of map.values()) {
      if (!valid(item.videoId) || !valid(item.partId)) continue;
      const key = `${item.videoId}::${item.partId}`;
      const existing = out.get(key);
      if (existing === undefined || statusPriority(item.status) > statusPriority(existing.status)) {
        out.set(key, { status: item.status, mode: item.mode });
      }
    }
    return out.size === 0 ? EMPTY_STATUS_MAP : out;
  });

  // Drawer RPC runtime state.
  let serial = 0;
  let list: { id: number; video: string; part: string; page: number; ready: boolean } | undefined;
  let batchState: { id: number; state: Summary } | undefined;

  function invalidateDrawer(): void {
    list = undefined;
  }

  function resetDrawer(): void {
    batchState = undefined;
    list = undefined;
  }

  // Page projection & local UI signals.
  const knownSig = signal(DEFAULT_DOWNLOADS_PROJECTION.known);
  const loadingSig = signal(DEFAULT_DOWNLOADS_PROJECTION.loading);
  const tabSig = signal<DownloadTabId>(DEFAULT_DOWNLOADS_PROJECTION.tab);
  const totalBytesSig = signal(DEFAULT_DOWNLOADS_PROJECTION.totalBytes);
  const quotaBytesSig = signal(DEFAULT_DOWNLOADS_PROJECTION.quotaBytes);
  const coarseSig = signal(DEFAULT_DOWNLOADS_PROJECTION.coarse);
  const loadFailureSig = signal<LoadFailure | null>(null);

  const quotaExpandedSig = signal(false);
  const batchModeSig = signal(false);
  const selectedIdsSig = signal<readonly string[]>(EMPTY_IDS);

  const showSkeleton = computed<boolean>(
    () => loadingSig() && !knownSig() && loadFailureSig()?.phase !== 'initial',
  );

  const usedLabel = computed<string>(() => formatBinaryBytes(totalBytesSig()));
  const quotaLabel = computed<string>(() => formatQuotaBytes(quotaBytesSig()));
  const usageSummary = computed<string>(() => `已用 ${usedLabel()} / ${quotaLabel()}`);

  const usageRatio = computed<number>(() => {
    const quota = quotaBytesSig();
    if (quota <= 0) return 0;
    return clamp01(totalBytesSig() / quota);
  });

  const warning = computed<boolean>(() => isQuotaWarning(totalBytesSig(), quotaBytesSig()));

  const items = computed<readonly DownloadItemView[]>(() => {
    const ids = orderedIdsSig();
    const map = tasksByIdSig();
    if (ids.length === 0 || map.size === 0) return EMPTY_VIEW_ITEMS;
    const out: DownloadItemView[] = [];
    for (let i = 0; i < ids.length; i++) {
      const rec = map.get(ids[i]!);
      if (rec !== undefined) {
        out.push(deriveItemView(rec));
      }
    }
    return out.length === 0 ? EMPTY_VIEW_ITEMS : out;
  });

  const totalCount = computed<number>(() => items().length);

  const doneCount = computed<number>(() => {
    const all = items();
    let count = 0;
    for (let i = 0; i < all.length; i++) {
      if (all[i]!.status === 'completed') count += 1;
    }
    return count;
  });

  const activeCount = computed<number>(() => Math.max(0, totalCount() - doneCount()));

  const queueVisible = computed<boolean>(() => queueVisibleReader?.() ?? false);

  const visibleItems = computed<readonly DownloadItemView[]>(() => {
    const all = items();
    const activeTab = tabSig();
    if (activeTab === 'all') return all;
    const filtered = all.filter((item) => matchesDownloadTab(item.status, activeTab));
    return filtered.length === 0 ? EMPTY_VIEW_ITEMS : filtered;
  });

  const tabs = computed<readonly DownloadTabEntry[]>((prev) => {
    const next: readonly DownloadTabEntry[] = [
      { id: 'all', label: `全部 ${totalCount()}` },
      { id: 'completed', label: `已完成 ${doneCount()}` },
      { id: 'active', label: `下载中 ${activeCount()}` },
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

  const canClearAll = computed<boolean>(() => !showSkeleton() && totalCount() > 0);

  const canPlayAll = computed<boolean>(
    () => !showSkeleton() && queueVisible() && tabSig() !== 'active' && doneCount() >= 2,
  );

  const canBatchManage = computed<boolean>(() => !showSkeleton() && visibleItems().length > 0);

  const activeQuotaGb = computed<DownloadQuotaGb | null>(() =>
    resolveActiveQuotaGb(quotaBytesSig(), quotaLabel()),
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
    if (cur.includes(id)) {
      const next = cur.filter((entry) => entry !== id);
      selectedIdsSig(next.length === 0 ? EMPTY_IDS : next);
      return;
    }
    const nextSet = new Set(cur);
    nextSet.add(id);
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

  function confirmOrRun(
    title: string,
    message: string,
    confirmLabel: string,
    action: () => void,
    cancelLabel = '取消',
  ): void {
    if (overlay !== undefined) {
      overlay.openConfirm({
        title,
        message,
        confirmLabel,
        cancelLabel,
        danger: true,
        onConfirm: action,
      });
      return;
    }
    action();
  }

  function removeSelected(): void {
    const ids = untrack(selectedIdsSig);
    if (ids.length === 0) return;
    const payload = ids.slice();
    confirmOrRun(
      '删除所选缓存',
      `确定删除或取消选中的 ${payload.length} 项离线缓存吗？`,
      '删除',
      () => {
        exitBatchMode();
        invalidateDrawer();
        emitIntent({ kind: 'downloadAction', op: 'removeBatch', ids: payload });
      },
    );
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
    confirmOrRun(
      '清空全部缓存',
      '确定清空全部离线缓存与下载任务吗？此操作无法撤销。',
      '清空',
      () => {
        if (!untrack(canClearAll)) return;
        invalidateDrawer();
        emitIntent({ kind: 'downloadAction', op: 'clearAll' });
      },
    );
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
    const titles = untrack(items)
      .filter((item) => item.status === 'completed')
      .slice(0, 1024)
      .map((item) => [item.id, playbackTitle(item.title)] as const);
    emitIntent({ kind: 'downloadAction', op: 'playAll', titles });
  }

  function openItem(item: Pick<DownloadItemView, 'id' | 'status'>): void {
    if (untrack(batchModeSig)) {
      toggleSelect(item.id);
      return;
    }
    const task = untrack(tasksByIdSig).get(item.id);
    if (!task) return;
    if (task.status === 'completed') {
      const title = playbackTitle(formatTaskDisplayTitle(task.title, task.partTitle));
      emitIntent({ kind: 'downloadAction', op: 'play', id: task.id, title });
    } else {
      emitIntent({ kind: 'downloadAction', op: 'detail', id: item.id });
    }
  }

  function pauseItem(id: string): void {
    if (!id) return;
    invalidateDrawer();
    emitIntent({ kind: 'downloadAction', op: 'pause', id });
  }

  function resumeItem(id: string): void {
    if (!id) return;
    invalidateDrawer();
    emitIntent({ kind: 'downloadAction', op: 'resume', id });
  }

  function cancelItem(id: string): void {
    if (!id) return;
    confirmOrRun(
      '取消下载',
      '确定取消该下载任务吗？',
      '取消任务',
      () => {
        invalidateDrawer();
        emitIntent({ kind: 'downloadAction', op: 'cancel', id });
      },
      '返回',
    );
  }

  function removeItem(id: string): void {
    if (!id) return;
    confirmOrRun('删除缓存', '确定删除该离线缓存文件吗？', '删除', () => {
      invalidateDrawer();
      emitIntent({ kind: 'downloadAction', op: 'remove', id });
    });
  }

  function removeOrCancelItem(item: Pick<DownloadItemView, 'id' | 'removeKind'>): void {
    if (!item.id) return;
    if (item.removeKind === 'remove') {
      removeItem(item.id);
    } else {
      cancelItem(item.id);
    }
  }

  function sync(input: DownloadsPageStoreInput, explicitFailure?: LoadFailure | null): void {
    const nextKnown = Boolean(input.known);
    const nextLoading = Boolean(input.loading);
    const nextTab = normalizeDownloadTab(input.tab);
    const nextTotalBytes = sanitizeNonNegative(input.totalBytes, 0);
    const rawQuota = sanitizeNonNegative(input.quotaBytes, 0);
    const nextQuotaBytes = rawQuota > 0 ? rawQuota : DEFAULT_QUOTA_BYTES;
    const nextCoarse = Boolean(input.coarse);
    const nextLoadFailure = normalizeLoadFailure(
      explicitFailure !== undefined ? explicitFailure : input.loadFailure,
    );
    const nextRawItems = input.items;
    const prevTab = untrack(tabSig);

    batch(() => {
      if (untrack(knownSig) !== nextKnown) knownSig(nextKnown);
      if (untrack(loadingSig) !== nextLoading) loadingSig(nextLoading);
      if (prevTab !== nextTab) tabSig(nextTab);
      if (untrack(totalBytesSig) !== nextTotalBytes) totalBytesSig(nextTotalBytes);
      if (untrack(quotaBytesSig) !== nextQuotaBytes) quotaBytesSig(nextQuotaBytes);
      if (untrack(coarseSig) !== nextCoarse) coarseSig(nextCoarse);
      if (!sameLoadFailure(untrack(loadFailureSig), nextLoadFailure)) {
        loadFailureSig(nextLoadFailure);
      }

      if (!sameTaskMap(untrack(orderedIdsSig), untrack(tasksByIdSig), nextRawItems)) {
        if (nextRawItems.length === 0) {
          orderedIdsSig(EMPTY_IDS);
          tasksByIdSig(EMPTY_TASK_MAP);
        } else {
          const nextIds: string[] = [];
          const nextMap = new Map<string, DownloadItemProjection>();
          for (let i = 0; i < nextRawItems.length; i++) {
            const item = nextRawItems[i]!;
            if (!nextMap.has(item.id)) {
              nextIds.push(item.id);
            }
            nextMap.set(item.id, item);
          }
          orderedIdsSig(nextIds);
          tasksByIdSig(nextMap);
        }
      }

      const nextSkeleton = nextLoading && !nextKnown && nextLoadFailure?.phase !== 'initial';
      const nextVisibleIds = nextRawItems
        .filter((item) => matchesDownloadTab(item.status, nextTab))
        .map((item) => item.id);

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

  function resetPage(): void {
    batch(() => {
      if (untrack(knownSig)) knownSig(false);
      if (untrack(loadingSig)) loadingSig(false);
      if (untrack(tabSig) !== 'all') tabSig('all');
      if (untrack(totalBytesSig) !== 0) totalBytesSig(0);
      if (untrack(quotaBytesSig) !== DEFAULT_QUOTA_BYTES) quotaBytesSig(DEFAULT_QUOTA_BYTES);
      if (untrack(coarseSig)) coarseSig(false);
      if (untrack(loadFailureSig) !== null) loadFailureSig(null);
      if (untrack(orderedIdsSig).length > 0) orderedIdsSig(EMPTY_IDS);
      if (untrack(tasksByIdSig).size > 0) tasksByIdSig(EMPTY_TASK_MAP);
      if (untrack(quotaExpandedSig)) quotaExpandedSig(false);
      if (untrack(batchModeSig)) batchModeSig(false);
      clearSelection();
    });
  }

  function reset(): void {
    resetDrawer();
    resetPage();
  }

  function retry(phase?: LoadFailurePhase): void {
    const resolvedPhase = phase ?? untrack(loadFailureSig)?.phase;
    if (resolvedPhase !== undefined) {
      emitIntent({ kind: 'retry', phase: resolvedPhase });
    } else {
      emitIntent({ kind: 'retry' });
    }
  }

  const rpc: DownloadsRpc = (e: DownloadEvent) => {
    switch (e.op) {
      case 'reset':
        resetDrawer();
        return null;
      case 'invalidate':
        invalidateDrawer();
        return null;
      case 'options': {
        const same = !!e.video && list?.video === e.video && list.part === e.part;
        if (list && same && (list.ready || list.page === e.page)) return { load: false };
        list = { id: ++serial, video: e.video, part: e.part, page: e.page, ready: false };
        return { load: true, id: list.id };
      }
      case 'received':
        if (!list || list.id !== e.id || list.ready) return false;
        if (list.page !== e.page) {
          list = undefined;
          return false;
        }
        if (e.ok) list.ready = true;
        else list = undefined;
        return true;
      case 'rows': {
        const knownStatuses = untrack(statusByKey);
        if (knownStatuses.size === 0) {
          return candidates(e);
        }
        const mergedRows = e.rows.map((r) => {
          if (r.raw.length > 0) return r;
          const authoritative = knownStatuses.get(`${r.video}::${r.part}`);
          if (authoritative === undefined) return r;
          return {
            ...r,
            raw: authoritative.status,
            mode: r.mode || authoritative.mode,
          };
        });
        return candidates({ ...e, rows: mergedRows });
      }
      case 'step': {
        if (e.id !== null && batchState?.id !== e.id) return invalid('缓存操作已取消');
        const id = e.id ?? ++serial;
        const plan = step({ ...e, state: e.id === null ? null : (batchState?.state ?? null) });
        if (e.receipt?.kind === 'saved') {
          invalidateDrawer();
        }
        if ('state' in plan && plan.state) {
          batchState = { id, state: plan.state };
          return { id, delay: plan.delay };
        }
        batchState = undefined;
        invalidateDrawer();
        return plan;
      }
      default:
        return downloadsEvent(e);
    }
  };

  const page: DownloadsPageStore = {
    known: knownSig,
    loading: loadingSig,
    showSkeleton,
    tab: tabSig,
    totalBytes: totalBytesSig,
    quotaBytes: quotaBytesSig,
    usedLabel,
    quotaLabel,
    usageSummary,
    usageRatio,
    warning,
    totalCount,
    doneCount,
    activeCount,
    queueVisible,
    coarse: coarseSig,
    loadFailure: loadFailureSig,
    items,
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
    reset: resetPage,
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

  return {
    rpc,
    page,
    tasksById: tasksByIdSig,
    statusByKey,
    reset,
  };
}

/**
 * Legacy RPC-only constructor delegating to `createDownloadsDomain().rpc`.
 */
export function createDownloads(): DownloadsRpc {
  return createDownloadsDomain().rpc;
}

/**
 * Test convenience factory delegating to `createDownloadsDomain(deps).page`.
 */
export function createDownloadsPageStore(
  deps?: DownloadsDomainDeps | UiIntentEmitter,
  initial?: DownloadsPageStoreInput,
  initialLoadFailure?: LoadFailure | null,
): DownloadsPageStore {
  const resolvedDeps: DownloadsDomainDeps =
    typeof deps === 'function' ? { emitIntent: deps } : (deps ?? {});
  const domain = createDownloadsDomain(resolvedDeps);
  if (initial !== undefined) {
    domain.page.sync(initial, initialLoadFailure);
  } else if (initialLoadFailure !== undefined) {
    domain.page.sync(DEFAULT_DOWNLOADS_PROJECTION, initialLoadFailure);
  }
  return domain.page;
}

export { sanitizeCount };
