import type { Status, Choice, Selection, TrackPanel } from '../../contracts/tracks';
import { trackPanel, retryLyric } from '../../features/playback/trackPanel';
import { signal, batch } from '@lim/signals-runtime';
import { presets } from './danmaku';
import type { DanmakuStyle as Style } from '../../contracts/danmaku';
import { canCommit } from '../settings';
// Owner-thread decisions only. Native keeps the media clock, cue buffers,
// storage revisions, file paths and signed subtitle URLs.
type Remote = { language: string; ai: boolean; state: Status };
type Preferences = {
  subtitles: boolean;
  chapters: boolean;
  language: string;
  showDanmaku: boolean;
  danmaku: boolean;
};
type Resources = {
  catalog: Status;
  lyrics: Status;
  chapters: Status;
  comments: Status;
  tracks: Remote[];
  local: boolean;
  bilingual: boolean;
};
type Settings = {
  type: 'settings';
  selection: Selection;
  previous: Preferences | null;
  next: Preferences;
  tracks: Remote[];
};
type Sync = {
  type: 'sync';
  selection: Selection;
  resources: Resources;
  preferences: Preferences;
  chapterResult: 'ready' | 'error' | null;
};
type Command = {
  type: 'command';
  method: string;
  args: Record<string, unknown>;
  empty: boolean;
  selection: Selection;
  preferences: Preferences | null;
  settings: Status;
  resources: Resources;
  busy: boolean;
  needLogin: boolean;
  showStyle: boolean;
  style: Style | null;
  lines: number;
  defaultSubtitles: boolean;
};
type Lyric = {
  type: 'lyric';
  selection: Selection;
  op: string | null;
  enabled: boolean;
  busy: boolean;
  samePart: boolean;
  sameRevision: boolean;
  hasInput: boolean;
  blank: boolean;
  canExport: boolean;
  ready: boolean;
  local: boolean;
  bilingual: boolean;
};
type ResultEvent = {
  type: 'lyricResult';
  selection: Selection;
  outcome: 'changed' | 'saved' | 'imported' | 'removed' | 'exported';
  hadTranslation: boolean | null;
  bilingual: boolean;
  lines: number;
};
type TrackEvent =
  | Settings
  | Sync
  | Command
  | Lyric
  | ResultEvent
  | { type: 'flush'; saving: boolean; pending: boolean };

function online(c: Choice) {
  return c && typeof c === 'object' ? c.online : null;
}
function same(a: Choice, b: Choice) {
  return a === b || (online(a) !== null && online(a) === online(b));
}
function preferred(tracks: Remote[], language: string): Choice {
  let best: Choice = null;
  let score = 4;
  const wanted = language.toLowerCase();
  for (const [online, t] of tracks.entries()) {
    const tag = t.language.toLowerCase();
    const rank =
      wanted && tag === wanted
        ? 0
        : !t.ai && tag.startsWith('zh')
          ? 1
          : t.ai && tag.includes('zh')
            ? 2
            : 3;
    if (rank < score) {
      score = rank;
      best = { online };
    }
  }
  return best;
}
function primary(s: Selection, choice: Choice, bilingual: boolean): Selection {
  if (same(choice, s.primary)) return s;
  let secondary = s.secondary;
  if (choice === 'lyrics') secondary = bilingual ? 'translation' : null;
  else if (secondary === 'translation' || same(secondary, choice)) secondary = null;
  return { ...s, primary: choice, secondary, page: s.page === null ? null : 0 };
}

function settings({ previous, next, selection, tracks }: Settings) {
  const resetSubtitles = !!previous && previous.subtitles !== next.subtitles;
  const resetChapters = !!previous && previous.chapters !== next.chapters;
  if (resetSubtitles) {
    selection = {
      primary: null,
      secondary: null,
      page: selection.page === null ? null : 0,
      offset: 0,
    };
  } else if (
    previous &&
    previous.language !== next.language &&
    online(selection.primary) !== null
  ) {
    const choice = preferred(tracks, next.language);
    if (choice) selection = primary(selection, choice, false);
  }
  return { selection, resetSubtitles, resetChapters, resetComments: !next.showDanmaku };
}

function demand(enabled: boolean, status: Status) {
  if (!enabled && status === 'loading') return 'cancel';
  if (enabled && status === 'idle') return 'start';
  return 'keep';
}
function sync({ preferences: p, resources: r, selection, chapterResult }: Sync) {
  const catalog = demand(p.subtitles || (p.chapters && r.catalog === 'loading'), r.catalog);
  const lyrics = demand(p.subtitles, r.lyrics);
  // Wait for the local lookup before fetching online cues. Local lyrics
  // remain usable even when the online catalog fails or requires login.
  if (p.subtitles && selection.primary === null) {
    if (r.local) selection = primary(selection, 'lyrics', r.bilingual);
    else if (r.lyrics === 'ready' || r.lyrics === 'error') {
      const choice = preferred(r.tracks, p.language);
      if (choice) selection = primary(selection, choice, false);
    }
  }
  const cues = r.tracks.map((t, i) =>
    demand(
      p.subtitles && (online(selection.primary) === i || online(selection.secondary) === i),
      t.state,
    ),
  );
  // subtitles.list includes chapters. Do not issue a second player-v2
  // request while the list can still supply this result.
  const reuse =
    p.chapters &&
    (chapterResult === 'ready' || (chapterResult === 'error' && r.chapters === 'idle'));
  const waiting = catalog === 'start' || r.catalog === 'loading';
  const chapters = reuse || (p.chapters && waiting) ? 'keep' : demand(p.chapters, r.chapters);
  return {
    selection,
    catalog,
    lyrics,
    cues,
    chapters,
    reuse,
    comments: demand(p.danmaku, r.comments),
    filter: { keepSelf: true, ignoreCase: true },
    // Refresh at coarse media boundaries, including enough history to allocate
    // overlapping lanes deterministically even at the slowest playback preset.
    window: [6000, Math.ceil((2 * 7500) / presets.speed[0]!), 40],
  };
}

function styleChange(style: Style, { key, value }: Record<string, unknown>) {
  switch (key) {
    case 'scroll':
    case 'top':
    case 'bottom':
    case 'overlap': {
      const flag = key === 'overlap' ? 'preventOverlap' : key;
      if (value !== undefined && typeof value !== 'boolean') return { error: '无效的弹幕开关' };
      const next = value === undefined ? !style[flag] : value;
      return { style: { ...style, [flag]: next }, changed: style[flag] !== next };
    }
    case 'opacity':
    case 'speed':
    case 'area':
    case 'fontSize': {
      if (value !== undefined && (typeof value !== 'number' || !Number.isFinite(value)))
        return { error: '无效的弹幕数值' };
      const list: readonly number[] = presets[key];
      const low = presets[key][0];
      const high = list[list.length - 1]!;
      const current = Math.fround(style[key]);
      const next = Math.fround(
        value === undefined
          ? (list.find((v) => Math.fround(v) > current) ?? low)
          : Math.min(high, Math.max(low, value)),
      );
      return { style: { ...style, [key]: next }, changed: current !== next };
    }
    default:
      return { error: '无效的弹幕设置' };
  }
}
function storedStyle(s: Style, enabled: boolean) {
  const round = (n: number, scale = 100) => Math.round(n * scale) / scale;
  return {
    enabled,
    opacity: round(s.opacity),
    speed: round(s.speed),
    area: round(s.area),
    fontSize: round(s.fontSize, 10),
    blockTop: !s.top,
    blockBottom: !s.bottom,
    blockScroll: !s.scroll,
    preventOverlap: s.preventOverlap,
  };
}

function retry({
  args: { target },
  settings,
  selection: s,
  resources: r,
  needLogin,
  busy,
}: Command) {
  switch (target) {
    case 'settings':
      if (settings === 'error') return { retry: target };
      break;
    case 'danmaku':
      if (r.comments === 'error') return { retry: target };
      break;
    case 'chapters':
      if (r.chapters === 'error') return { retry: target };
      break;
    case 'lyrics':
      if ((r.lyrics === 'error' || r.lyrics === 'ready') && !busy && !r.local)
        return { retry: target };
      break;
    case 'catalog':
      if (r.catalog === 'error' || (r.catalog === 'ready' && (needLogin || !r.tracks.length))) {
        const selection = { ...s };
        if (online(s.primary) !== null) {
          selection.primary = null;
          selection.page = null;
        }
        if (online(s.secondary) !== null) selection.secondary = null;
        return { retry: target, selection };
      }
      break;
    case 'primary':
    case 'secondary': {
      const index = online(s[target]);
      return index !== null && r.tracks[index]?.state === 'error'
        ? { cue: index }
        : { error: '当前字幕无需重试' };
    }
  }
  return { error: '当前无法重试该请求' };
}

function select(e: Command, secondary: boolean, p: Preferences) {
  const {
    args: { track },
    selection: s,
    resources: r,
  } = e;
  if (track === undefined) return { error: '缺少字幕轨道' };
  if (track === null && secondary) return { selection: { ...s, secondary: null } };
  let choice: Choice;
  let language = '';
  if (track === 'lyrics' && r.local) choice = 'lyrics';
  else if (track === 'translation' && secondary && s.primary === 'lyrics' && r.bilingual)
    choice = 'translation';
  else if (typeof track === 'number' && Number.isSafeInteger(track) && r.tracks[track]) {
    choice = { online: track };
    language = r.tracks[track].language;
  } else return { error: '找不到该字幕轨道' };
  if (secondary) {
    if (!s.primary || same(s.primary, choice)) return { error: '请选择不同的第二字幕' };
    return { selection: { ...s, secondary: choice } };
  }
  const selection = primary(s, choice, r.bilingual);
  return e.defaultSubtitles && language && language !== p.language
    ? { selection, patch: { subtitlePreferredLan: language } }
    : { selection };
}

function command(e: Command) {
  const { method, args, selection: s, preferences: p } = e;
  const enabled = (current: boolean) =>
    typeof args.enabled === 'boolean'
      ? args.enabled
      : args.enabled !== undefined
        ? '无效的开关状态'
        : e.empty
          ? !current
          : '缺少开关状态';
  if (method === 'retry') return retry(e);
  if (method === 'manual' && e.settings === 'error') return { manual: true };
  if (method === 'showStyle') {
    const showStyle = enabled(e.showStyle);
    return typeof showStyle === 'string' ? { error: showStyle } : { showStyle };
  }
  if (method === 'lines') {
    const { page } = args;
    if (page === undefined) {
      const open = enabled(s.page !== null);
      return typeof open === 'string'
        ? { error: open }
        : { selection: { ...s, page: open ? 0 : null } };
    }
    if (
      page === null ||
      (typeof page === 'number' &&
        Number.isSafeInteger(page) &&
        (page === 0 || (page > 0 && page < Math.ceil(e.lines / 20))))
    )
      return { selection: { ...s, page } };
    return { error: '无效的页码' };
  }
  if (!p || !e.style) return { error: '请先读取播放设置' };
  switch (method) {
    case 'danmaku': {
      const danmaku = enabled(p.danmaku);
      if (typeof danmaku === 'string') return { error: danmaku };
      return p.showDanmaku && danmaku !== p.danmaku
        ? { danmaku, patch: { danmaku: storedStyle(e.style, danmaku) } }
        : { danmaku };
    }
    case 'style': {
      const result = styleChange(e.style, args);
      if (!result.style) return { error: result.error };
      const style = { showStyle: true, style: result.style };
      return p.showDanmaku && result.changed
        ? { ...style, patch: { danmaku: storedStyle(result.style, p.danmaku) } }
        : style;
    }
    case 'subtitles':
    case 'chapters': {
      const active = enabled(p[method]);
      return typeof active === 'string' ? { error: active } : { [method]: active };
    }
    case 'offset': {
      const { ms } = args;
      if (typeof ms !== 'number' || !Number.isSafeInteger(ms)) return { error: '无效的时间偏移' };
      return { selection: { ...s, offset: Math.max(-5000, Math.min(5000, ms)) } };
    }
    case 'primary':
    case 'secondary':
      return select(e, method === 'secondary', p);
    default:
      return { error: '未知的播放轨道操作' };
  }
}

function lyric(e: Lyric) {
  if (!e.enabled) return { error: '请先开启字幕与歌词' };
  if (e.busy) return { error: '正在处理歌词，请稍候' };
  if (!e.samePart || !e.sameRevision) return { error: '视频或歌词已更改，请重新打开编辑框' };
  const op = e.op;
  if (op === null) return { error: '缺少歌词操作' };
  if (op === 'edit') {
    if (!e.local) return { error: '未找到本地歌词' };
    return { selection: { ...primary(e.selection, 'lyrics', e.bilingual), page: 0 } };
  }
  if (op !== 'remove' && !e.hasInput) return { error: '缺少歌词输入' };
  switch (op) {
    case 'export':
      return e.canExport ? { op, notice: '正在导出歌词…' } : { error: '没有可导出的字幕' };
    case 'file':
    case 'paste':
      if (e.ready) return { op, notice: '正在导入歌词…' };
      break;
    case 'remove':
      if (e.local) return { op, notice: '正在移除本地歌词…' };
      break;
    case 'line':
    case 'translation':
    case 'time':
    case 'rename':
      if (e.local)
        return {
          op: op === 'translation' && e.blank ? 'clearTranslation' : op,
          notice: '正在保存歌词…',
        };
      break;
  }
  return { error: '无效的本地歌词操作' };
}

function lyricResult({ selection: s, outcome, hadTranslation, bilingual, lines }: ResultEvent) {
  const selection = { ...s };
  switch (outcome) {
    case 'removed':
    case 'changed':
      if (s.primary === 'lyrics') {
        selection.primary = null;
        selection.secondary = null;
        selection.page = null;
        if (outcome === 'removed') selection.offset = 0;
      } else if (s.secondary === 'lyrics' && !lines) selection.secondary = null;
      return {
        selection,
        notice:
          outcome === 'removed' ? '已移除本地歌词' : '本地歌词已被更改，已重新读取，请重新编辑',
      };
    case 'imported':
      return {
        selection: {
          primary: 'lyrics',
          secondary: bilingual ? 'translation' : null,
          page: null,
          offset: 0,
        } satisfies Selection,
        notice: '已导入 ' + lines + ' 句歌词',
      };
    case 'saved':
      if (s.primary === 'lyrics') {
        if (!bilingual && s.secondary === 'translation') selection.secondary = null;
        else if (bilingual && !s.secondary && hadTranslation === false)
          selection.secondary = 'translation';
      }
      return { selection, notice: '已保存本地歌词' };
    case 'exported':
      return { selection, notice: '已导出 .lrc 文件' };
    default:
      throw new Error('未知歌词结果');
  }
}

export function tracksEvent(input: unknown) {
  if (!input || typeof input !== 'object') throw new Error('轨道事件无效');
  const e = input as TrackEvent;
  switch (e.type) {
    case 'settings':
      return settings(e);
    case 'sync':
      return sync(e);
    case 'command':
      return command(e);
    case 'lyric':
      return lyric(e);
    case 'lyricResult':
      return lyricResult(e);
    case 'flush':
      return canCommit(e.saving, e.pending);
    default:
      throw new Error('未知轨道事件');
  }
}

// The renderer receives selections, never supplies one on the next event.
// Resource owners cancel their loads and send reset on part replacement.
export function createTracks() {
  const empty = (): Selection => ({ primary: null, secondary: null, page: null, offset: 0 });
  const selected = signal(empty());
  const styling = signal(false);
  return (event: TrackEvent | TrackPanel | { type: 'reset' }) => {
    if (event.type === 'reset') {
      batch(() => {
        selected(empty());
        styling(false);
      });
      return null;
    }
    if (event.type === 'panel') return trackPanel(event, selected(), styling());
    const result = tracksEvent({ ...event, selection: selected(), showStyle: styling() });
    if (typeof result === 'object') {
      if ('selection' in result && result.selection && typeof result.selection === 'object')
        selected(result.selection);
      if ('showStyle' in result && typeof result.showStyle === 'boolean') styling(result.showStyle);
    }
    if (
      event.type === 'lyric' &&
      event.op &&
      typeof result === 'object' &&
      'op' in result &&
      result.op
    )
      return { ...result, retry: retryLyric(event.op, event.local) };
    return result;
  };
}
