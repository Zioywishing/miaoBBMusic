import type { Selection, Status, TrackPanel } from '../../contracts/tracks';

type Source = 'settings' | 'catalog' | 'danmaku' | 'lyrics' | 'chapters' | 'primary' | 'secondary';
type Row =
  | { kind: 'text'; label: string }
  | { kind: 'loading' | 'failure'; source: Source; label: string; detail: string }
  | { kind: 'manual' | 'refresh' | 'retry'; label: string; title?: string; detail?: string }
  | { kind: 'switches' | 'style'; items: { label: string; key: string; active: boolean }[] }
  | { kind: 'note' | 'job' | 'local' | 'files' | 'lines' | 'chapters' }
  | { kind: 'emptyTrack'; source: Source; label: string };
type LyricKey =
  | 'edit'
  | 'rename'
  | 'remove'
  | 'paste'
  | 'file'
  | 'export'
  | 'line'
  | 'translation'
  | 'time';
type LyricAction = { op: LyricKey; label: string; input?: string; confirm?: string };
const lyricActions: Record<LyricKey, Omit<LyricAction, 'op'>> = {
  paste: { label: '粘贴歌词', input: '粘贴 LRC 或 SRT 文本（可用 \\n 换行）' },
  file: { label: '导入文件', input: '输入 UTF-8 .lrc 或 .srt 文件的完整路径' },
  export: { label: '导出 .lrc', input: '输入新 .lrc 文件的完整路径（包含当前偏移和第二字幕）' },
  edit: { label: '逐句编辑' },
  rename: { label: '改名', input: '本地歌词名称' },
  remove: { label: '移除', confirm: '移除此分 P 保存的本地歌词和译文？原文件会保留。' },
  line: { label: '改词', input: '编辑本句歌词' },
  translation: { label: '译文', input: '本句译文（留空移除）' },
  time: { label: '校时', input: '修改原始起止时间（不含播放偏移）' },
};
function action(op: LyricKey, local = false): LyricAction {
  const spec = lyricActions[op];
  return local && (op === 'paste' || op === 'file')
    ? { op, ...spec, confirm: '导入成功后将替换此分 P 的本地歌词和译文，继续吗？' }
    : { op, ...spec };
}
export function retryLyric(op: string, local: boolean) {
  if (!Object.prototype.hasOwnProperty.call(lyricActions, op)) throw new Error('未知歌词操作');
  const item = action(op as LyricKey, local);
  return item.input === undefined ? item : { ...item, input: '请修改后重试' };
}
function status(rows: Row[], source: Source, label: string, state: Status) {
  if (state === 'loading') rows.push({ kind: 'loading', label, source, detail: '正在加载…' });
  if (state === 'error')
    rows.push({ kind: 'failure', label: label + '加载失败', source, detail: '重试' });
}
// Host f32 style measurements become doubles at the JS boundary. Keep
// the shortest decimal identifying the same positive native setting.
function styleNumber(input: number) {
  const value = Math.fround(input);
  for (let digits = 1; digits <= 9; digits++) {
    const candidate = Number(value.toPrecision(digits));
    if (Math.fround(candidate) === value) return String(candidate);
  }
  return String(value);
}
function offsetText(ms: number) {
  if (ms === 0) return '0.0';
  const value = Math.fround(Math.fround(ms) / 1000);
  return (ms > 0 ? '+' : '-') + Math.abs(value).toFixed(1);
}
function offsetButtons(e: TrackPanel, s: Selection) {
  const items: { label: string; ms?: number; page?: number | null; active?: boolean }[] = [];
  if (!s.primary || !e.subtitles) return items;
  items.push(
    { label: '提前 0.5 秒', ms: s.offset - 500 },
    { label: s.offset ? '复位（' + offsetText(s.offset) + ' 秒）' : '已同步', ms: 0 },
    { label: '延后 0.5 秒', ms: s.offset + 500 },
  );
  if (e.lines)
    items.push(
      s.page === null
        ? { label: '逐句查看 · ' + e.lines, page: 0 }
        : { label: '收起逐句列表', page: null, active: true },
    );
  return items;
}
function captions(e: TrackPanel, s: Selection) {
  const rows: Row[] = [];
  const files: LyricAction[] = [];
  const local: LyricAction[] = [];
  const edit: LyricAction[] = [];
  const choices: ('local' | 'translation' | 'remote')[] = [];
  const login = e.subtitles && e.login;
  if (e.subtitles) {
    status(rows, 'catalog', '在线字幕', e.catalog);
    status(rows, 'lyrics', '本地歌词', e.lyrics);
    if (e.local) {
      choices.push('local');
      if (s.primary === 'lyrics' && e.bilingual) choices.push('translation');
    }
    if (e.remoteCount) choices.push('remote');
    if (login) rows.push({ kind: 'text', label: '请登录后重新获取在线字幕' });
    else if (e.catalog === 'ready' && !e.remoteCount)
      rows.push({ kind: 'text', label: '此分 P 暂无在线字幕' });
    if (e.editor === 'error') rows.push({ kind: 'job' });
    else if (e.notice || e.editor === 'loading') rows.push({ kind: 'note' });
    if (e.editor !== 'loading') {
      if (e.lyrics === 'ready') files.push(action('paste', e.local), action('file', e.local));
      if (e.lines) files.push(action('export'));
      if (files.length) rows.push({ kind: 'files' });
      if (e.local) {
        local.push(action('edit'), action('rename'), action('remove'));
        rows.push({ kind: 'local' });
        if (s.primary === 'lyrics')
          edit.push(action('line'), action('translation'), action('time'));
      } else if (e.lyrics === 'ready')
        rows.push({
          kind: 'refresh',
          title: '本地歌词',
          detail: '此分 P 暂未保存本地歌词',
          label: '重新读取',
        });
    }
    if (e.catalog === 'ready' && (login || !e.remoteCount))
      rows.push({ kind: 'retry', label: '重新获取字幕' });
    for (const [i, target] of (['primary', 'secondary'] as const).entries()) {
      const cue = e.cues[i];
      if (!cue) continue;
      status(rows, target, '', cue.state);
      if (cue.empty) rows.push({ kind: 'emptyTrack', source: target, label: ' 没有字幕内容' });
    }
    if (s.primary && e.lines && s.page !== null) rows.push({ kind: 'lines' });
  }
  return {
    rows,
    login,
    files,
    local,
    edit,
    choices,
    offsets: offsetButtons(e, s),
    shift: { text: offsetText(s.offset) + 's', synced: s.offset === 0 },
    fetching: e.subtitles && e.catalog === 'loading',
    dual: !!s.primary,
    localLabel: '本地歌词',
    translation: '本地译文',
    off: '关闭双语',
    error: '本地歌词操作失败',
    retry: '重试',
  };
}
export function trackPanel(e: TrackPanel, s: Selection, showStyle: boolean) {
  const general: Row[] = [];
  const chapters: Row[] = [];
  if (e.settings !== 'ready' || !e.style) {
    status(general, 'settings', '播放设置', e.settings);
    if (e.settings === 'error') general.push({ kind: 'manual', label: '手动选择' });
    return { general, chapters, caption: null };
  }
  const switches = [
    { key: 'danmaku', label: '弹幕', active: e.danmaku },
    { key: 'subtitles', label: '字幕与歌词', active: e.subtitles },
    { key: 'chapters', label: '章节', active: e.chapters },
  ];
  if (e.danmaku || showStyle)
    switches.push({ key: 'showStyle', label: '弹幕设置', active: showStyle });
  general.push({ kind: 'switches', items: switches });
  if (e.danmaku) {
    status(general, 'danmaku', '弹幕', e.comments);
    if (e.emptyComments) general.push({ kind: 'text', label: '暂无可显示的弹幕' });
  }
  if (showStyle) {
    const style = e.style;
    general.push({
      kind: 'style',
      items: [
        { key: 'scroll', label: '滚动', active: style.scroll },
        { key: 'top', label: '顶部', active: style.top },
        { key: 'bottom', label: '底部', active: style.bottom },
        { key: 'overlap', label: '防重叠', active: style.preventOverlap },
      ],
    });
    const percent = (n: number) => {
      const x = Math.fround(n * 100);
      const a = Math.floor(x);
      return x - a === 0.5 && a % 2 === 0 ? a : Math.round(x);
    };
    general.push({
      kind: 'style',
      items: [
        { key: 'opacity', label: '不透明度 ' + percent(style.opacity) + '%', active: false },
        { key: 'area', label: '范围 ' + percent(style.area) + '%', active: false },
        { key: 'fontSize', label: '字号 ' + styleNumber(style.fontSize), active: false },
        { key: 'speed', label: '速度 ' + styleNumber(style.speed) + '×', active: false },
      ],
    });
  }
  if (e.chapters) {
    if (e.chapterList === 'idle') status(chapters, 'catalog', '章节', e.catalog);
    else status(chapters, 'chapters', '章节', e.chapterList);
    if (e.emptyChapters) chapters.push({ kind: 'text', label: '此分 P 暂无章节' });
    else if (e.chapterList === 'ready') chapters.push({ kind: 'chapters' });
  }
  return { general, chapters, caption: e.subtitles ? captions(e, s) : null };
}
