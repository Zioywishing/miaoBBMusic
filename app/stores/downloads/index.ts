import type { TrayIntent } from '../../contracts/controls';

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
function allSelected(n: number, available: number) {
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
      items: allSelected(items.length, available) ? [] : first.slice(0, limit),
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
  const full = allSelected(n, e.available);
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

// A list read follows the current player and page. A confirmed batch follows
// the write, independently of drawer visibility. The executor holds the host
// lock and performs the last preflight atomically with each native start.
type DownloadEvent =
  | Exclude<Input, Step>
  | { op: 'options'; video: string; part: string; page: number }
  | { op: 'received'; id: number; page: number; ok: boolean }
  | { op: 'reset' | 'invalidate' }
  | (Omit<Step, 'state'> & { id: number | null });
export function createDownloads() {
  let serial = 0;
  let list: { id: number; video: string; part: string; page: number; ready: boolean } | undefined;
  let batch: { id: number; state: Summary } | undefined;
  return (e: DownloadEvent) => {
    switch (e.op) {
      case 'reset':
        batch = undefined;
        list = undefined;
        return null;
      case 'invalidate':
        list = undefined;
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
      case 'step': {
        if (e.id !== null && batch?.id !== e.id) return invalid('缓存操作已取消');
        const id = e.id ?? ++serial;
        const plan = step({ ...e, state: e.id === null ? null : (batch?.state ?? null) });
        if ('state' in plan && plan.state) {
          batch = { id, state: plan.state };
          return { id, delay: plan.delay };
        }
        batch = undefined;
        return plan;
      }
      default:
        return downloadsEvent(e);
    }
  };
}
