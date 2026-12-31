type Boost = {
  stage: boolean;
  live: boolean;
  paused: boolean;
  ended: boolean;
  error: boolean;
  audio: boolean;
  pip: boolean;
  editing: boolean;
  modal: boolean;
  pointer: boolean;
};
type Press = {
  op: 'press';
  binding: Shortcut;
  repeat: boolean;
  palette: boolean;
  menuCount: number;
  focus: number | null;
  queueRow: number | null;
  overlay: 'drawer' | 'queue' | 'menu' | 'other' | null;
  split: boolean;
  locked?: boolean;
  held: boolean;
  boosting: boolean;
  canBack: boolean;
  canNext: boolean;
  canPrev: boolean;
  showDanmaku: boolean;
  showSubtitles: boolean;
  volume: number;
  speed: number;
  duration: string;
  route: string;
  room: boolean;
  busy: boolean;
} & Boost;
type Palette = {
  op: 'palette';
  draft: boolean;
  jump: boolean;
  playing: boolean;
  stage: boolean;
  live: boolean;
  paused: boolean;
  canNext: boolean;
  audioStream: boolean;
  audio: boolean;
  showDanmaku: boolean;
  showSubtitles: boolean;
  chat: boolean;
  danmaku: boolean;
  subtitles: boolean;
  timer: boolean;
  stopAt: string | null;
  queueCount: number;
  plugins: boolean;
};
type Input =
  | Press
  | Palette
  | { op: 'help' }
  | { op: 'volume'; volume: number }
  | {
      op: 'imeConfig';
      route: string;
      modal: boolean;
      composer: boolean;
      field: string;
      operation: string;
    }
  | { op: 'ime'; action: string | null; command: string | null }
  | {
      op: 'key';
      name: string;
      ch: string;
      command: boolean;
      alt: boolean;
      shift: boolean;
      editing: boolean;
      shortcuts: boolean;
    }
  | { op: 'rate'; speed: number; step: number }
  | { op: 'jump'; ms: string; tenth: number }
  | { op: 'refresh'; route: string; room: boolean; busy: boolean }
  | ({ op: 'boost' } & Boost);

const player: Record<string, string> = {
  k: 'player.toggle',
  m: 'player.volume',
  d: 'player.danmaku',
  c: 'player.subtitles',
  s: 'player.screenshot',
  a: 'queue.loopA',
  b: 'queue.loopB',
  x: 'queue.loopClear',
  n: 'player.next',
  p: 'player.prev',
};
const rates = [0.5, 0.6, 0.75, 0.8, 0.9, 1, 1.25, 1.5, 2];
const lists = [
  'home',
  'ranking',
  'following',
  'space',
  'favorites',
  'history',
  'later',
  'messages',
  'search',
  'downloads',
];
const named = [
  'Back',
  'Escape',
  'Enter',
  'Delete',
  'Left',
  'Right',
  'Up',
  'Down',
  'Home',
  'End',
  'PageUp',
  'PageDown',
  'Search',
  'Refresh',
  'Fullscreen',
];
type Shortcut =
  | 'Palette'
  | 'Pip'
  | 'Help'
  | 'RefreshList'
  | 'Copy'
  | 'Paste'
  | { Key: string }
  | { MoveQueue: number }
  | { Seek: number }
  | { Jump: number }
  | { StepRate: number }
  | { Player: string };
function binding({
  ch,
  name,
  shift,
  command,
  alt,
  editing,
  shortcuts,
}: Extract<Input, { op: 'key' }>): Shortcut | null {
  const letter = ch.toLowerCase();
  if (shortcuts && alt) {
    if (command || shift) return null;
    if (name === 'Left') return { Key: 'Back' };
    if (!editing && (name === 'Up' || name === 'Down'))
      return { MoveQueue: name === 'Up' ? -1 : 1 };
    return null;
  }
  if (editing && !alt) {
    if (name === 'Copy' || (command && (letter === 'c' || name === 'Insert'))) return 'Copy';
    if (name === 'Paste' || (command && letter === 'v') || (!command && shift && name === 'Insert'))
      return 'Paste';
  }
  if (command) {
    if (shortcuts && letter === 'k' && !shift) return 'Palette';
    if (shortcuts && letter === 'm' && shift && !editing) return 'Pip';
    if (letter === 'a' && editing) return { Key: 'SelectAll' };
    if (letter === 'f' || (letter === 'k' && editing)) return { Key: 'Search' };
    return letter === 'r' ? { Key: 'Refresh' } : null;
  }
  if (!editing && shortcuts) {
    if (Object.prototype.hasOwnProperty.call(player, letter)) return { Player: player[letter]! };
    if (letter === 'j' || letter === 'l') return { Seek: letter === 'j' ? -10000 : 10000 };
    if (!shift && /^[0-9]$/.test(ch)) return { Jump: Number(ch) };
    if (ch === '[' || ch === '<') return { StepRate: -1 };
    if (ch === ']' || ch === '>') return { StepRate: 1 };
    if (letter === 'r' && !shift) return 'RefreshList';
    if (ch === '?') return 'Help';
  }
  if (name === 'Tab') return { Key: shift ? 'ShiftTab' : 'Tab' };
  if (name === 'Backspace') return { Key: editing ? 'Backspace' : 'Back' };
  if (name === 'Space' && !editing) return { Key: 'Space' };
  if (named.includes(name)) return { Key: name };
  if (!editing && ch === '/') return { Key: 'Search' };
  if (!editing && letter === 'f') return { Key: 'Fullscreen' };
  return null;
}
function canBoost(e: Boost) {
  return (
    e.stage &&
    !e.live &&
    !e.paused &&
    !e.ended &&
    !e.error &&
    !e.audio &&
    !e.pip &&
    !e.editing &&
    !e.modal &&
    !e.pointer
  );
}
function rate(speed: number, step: number) {
  const i = rates.findIndex((r) => Math.abs(r - speed) < 0.01);
  return rates[Math.max(0, Math.min((i === -1 ? 5 : i) + step, rates.length - 1))]!;
}
function jump(ms: string, tenth: number) {
  // Decimal long multiplication avoids losing milliseconds with u64 media clocks.
  let carry = 5,
    out = '';
  for (let i = ms.length - 1; i >= 0; i--) {
    const v = Number(ms[i]) * tenth + carry;
    carry = Math.floor(v / 10);
    out = String(v % 10) + out;
  }
  return (String(carry) + out.slice(0, -1)).replace(/^0+(?=\d)/, '');
}
function refresh(e: { busy: boolean; route: string; room: boolean }) {
  return !e.busy && (e.route === 'live' ? !e.room : lists.includes(e.route));
}
const repeatKeys = ['Left', 'Right', 'Up', 'Down', 'PageUp', 'PageDown', 'Delete', 'Backspace'];
function press(e: Press) {
  const b = e.binding;
  const chord = typeof b === 'string' ? null : b;
  const key = chord && 'Key' in chord ? chord.Key : '';
  if (
    e.repeat &&
    !repeatKeys.includes(key) &&
    !(chord && ('Seek' in chord || 'StepRate' in chord || 'MoveQueue' in chord))
  )
    return null;
  if (e.editing && (b === 'Copy' || b === 'Paste')) return { effect: b };
  if (e.palette) {
    if (b === 'Palette' || key === 'Back' || key === 'Escape') return { effect: 'ClosePalette' };
    if (key === 'Enter') return { effect: { Execute: e.focus ?? 1 } };
    if (['Up', 'Down', 'Tab', 'ShiftTab'].includes(key)) {
      // Entry zero is the read-only heading.
      const n = e.menuCount - 1;
      if (n <= 0) return null;
      const delta = key === 'Down' || key === 'Tab' ? 1 : n - 1;
      return { effect: { Focus: 1 + ((Math.max(0, (e.focus ?? 1) - 1) + delta) % n) } };
    }
  }
  if (e.editing || e.palette) return key ? { effect: b } : null;
  if (e.locked && e.stage) return null;
  if (chord && 'MoveQueue' in chord) {
    if ((e.overlay && e.overlay !== 'queue') || e.queueRow === null) return null;
    const to = e.queueRow + chord.MoveQueue;
    if (to < 0 || to > 0xffffffff) return null;
    return { effect: { Move: { to, lane: e.overlay ? 'drawer' : 'page' } } };
  }
  if (e.modal && !e.split) {
    const lane =
      e.overlay === 'menu'
        ? 'action.menu'
        : e.overlay === 'drawer' || e.overlay === 'queue'
          ? 'drawer'
          : '';
    if (
      ['Escape', 'Back', 'Enter'].includes(key) ||
      (key === 'Space' && e.focus !== null) ||
      (e.overlay === 'menu' && ['Down', 'Up', 'Home', 'End'].includes(key))
    )
      return { effect: b };
    if (key === 'Tab' || key === 'ShiftTab') return { effect: b, reveal: lane };
    if (!lane) return null;
    const scroll = (pixels: number, pages: number, edge: number | null = null) => ({
      effect: { Scroll: { lane, pixels, pages, edge } },
    });
    switch (key) {
      case 'Home':
        return scroll(0, 0, 0);
      case 'End':
        return scroll(0, 0, 1);
      case 'Up':
        return scroll(-48, 0);
      case 'Down':
        return scroll(48, 0);
      case 'PageUp':
        return scroll(0, -0.8);
      case 'PageDown':
        return scroll(0, 0.8);
      default:
        return null;
    }
  }
  if (e.overlay === 'drawer' || e.overlay === 'queue') {
    const scroll = (pixels: number, pages: number, edge: number | null = null) => ({
      effect: { Scroll: { lane: 'drawer', pixels, pages, edge } },
    });
    switch (key) {
      case 'Home':
        return scroll(0, 0, 0);
      case 'End':
        return scroll(0, 0, 1);
      case 'PageUp':
        return scroll(0, -0.8);
      case 'PageDown':
        return scroll(0, 0.8);
      default:
        break;
    }
  }
  if (b === 'Palette') return { effect: 'Palette', release: true };
  if (b === 'RefreshList') return refresh(e) ? { effect: { Key: 'Refresh' } } : null;
  if (key === 'Right' && e.stage && !e.live) {
    if (!e.repeat) return { effect: b, arm: canBoost(e), notice: '快进 5s' };
    return e.held && !e.boosting && canBoost(e) ? { effect: { Boost: 2 } } : null;
  }
  if (key === 'Left' && e.stage && !e.live) return { effect: b, notice: '快退 5s' };
  if ((key === 'Up' || key === 'Down') && e.stage) {
    const percent = Math.round(e.volume * 100 + (key === 'Up' ? 5 : -5));
    return { effect: { Volume: Math.max(0, Math.min(100, percent)) / 100 }, volumeNotice: true };
  }
  if (key) return key === 'Back' && !e.canBack ? null : { effect: b };
  if (!e.stage) return null;
  if (chord && 'Player' in chord) {
    const name = chord.Player;
    if (name === 'player.volume') return { effect: b, volumeNotice: true };
    if (name === 'player.toggle') return { effect: b };
    if (e.live) return null;
    switch (name) {
      case 'player.next':
        return e.canNext ? { effect: b, release: true } : null;
      case 'player.prev':
        return e.canPrev ? { effect: b, release: true } : null;
      case 'player.screenshot':
        return e.pip ? null : { effect: b };
      case 'player.danmaku':
        return e.showDanmaku ? { effect: b } : null;
      case 'player.subtitles':
        return e.showSubtitles ? { effect: b } : null;
      case 'queue.loopA':
      case 'queue.loopB':
      case 'queue.loopClear':
        return { effect: b };
      default:
        return null;
    }
  }
  if (e.live) return null;
  if (b === 'Pip') return { effect: { Player: 'player.pip' } };
  if (b === 'Help') return { effect: 'Help', release: true };
  if (!chord) return null;
  if ('Seek' in chord) return { effect: b, notice: chord.Seek < 0 ? '快退 10s' : '快进 10s' };
  if ('Jump' in chord && e.duration !== '0')
    return {
      effect: { Jump: jump(e.duration, chord.Jump) },
      notice: `跳转 ${chord.Jump * 10}%`,
    };
  if ('StepRate' in chord) {
    const speed = rate(e.speed, chord.StepRate);
    return { effect: { Speed: speed }, release: true, notice: `倍速 ${speed}×` };
  }
  return null;
}
const help = [
  'Space / K　　播放 / 暂停',
  '← / →　　快退 / 快进 5 秒',
  'J / L　　快退 / 快进 10 秒',
  '0–9　　跳转至 0%–90% 进度',
  '[ / ]　　降低 / 提高播放速度',
  '长按 →　　2.0× 倍速快进（松手恢复）',
  '↑ / ↓　　增大 / 减小音量',
  'M　　静音 / 取消静音',
  'F　　切换全屏',
  'D　　开关弹幕（开启弹幕后可用）',
  'C　　开关字幕（开启字幕后可用）',
  'S　　截取当前画面（PNG）',
  'Esc　　关闭面板 / 退出全屏',
  'A　　设定 A-B 循环起点',
  'B　　设定 A-B 循环终点',
  'X　　清除 A-B 循环',
  'N / P　　下一个 / 上一个',
  'Alt + ↑ / ↓　　调整队列顺序（聚焦队列时）',
  'Ctrl / Cmd + K　　打开快捷命令',
  'Ctrl / Cmd + Shift + M　　桌面端小窗置顶',
  'R　　刷新当前列表',
  '?　　快捷键说明（播放页）',
];
const pages = [
  ['前往首页', 'home shouye discover 发现 推荐', 'home', null],
  ['前往我的', 'me wode 个人中心', 'me', null],
  ['前往关注动态', 'following dynamic dongtai 更新', 'following', null],
  ['前往搜索', 'search sousuo find 查找', 'search', null],
  ['前往观看历史', 'history lishi 观看记录', 'history', null],
  ['前往 B 站云端历史', 'cloud history 跨设备', 'history', { tab: 'cloud' }],
  ['前往我的收藏', 'favorites shoucang cloud 收藏夹 云端', 'favorites', null],
  ['前往稍后再看', 'watch later toview 待看', 'later', null],
  ['前往追番追剧', 'pgc bangumi anime cinema follow 番剧 影视', 'favorites', { tab: 'pgc' }],
  [
    '每日新番时间表',
    'timeline schedule bangumi anime guochuang 国创 排期 放送',
    'favorites',
    { tab: 'timeline' },
  ],
  ['打开消息中心', 'messages inbox xiaoxi notify 通知 回复 点赞', 'messages', null],
  ['打开离线缓存', 'downloads offline cache huancun 下载', 'downloads', null],
  ['打开插件管理', 'plugins chajian extension 扩展', 'plugins', null],
  ['前往设置', 'settings shezhi preferences 偏好', 'settings', null],
  [
    '关于与诊断',
    'about diagnostics version info 版本 信息',
    'settings',
    { section: 'diagnostics' },
  ],
] as const;
type Command = {
  label: string;
  terms?: string;
  run?: string;
  route?: string;
  params?: unknown;
  special?: 'Jump' | 'Help' | 'Literal';
};
// Only the native editor sees the query. Bind labels and search payloads there,
// including the validated direct destination from the discovery controller.
function palette(e: Palette) {
  const items: Command[] = [];
  if (e.jump) items.push({ label: '直达　', special: 'Jump' });
  for (const [label, keywords, route, params] of pages)
    items.push({ label, terms: '页面 ' + keywords, route, params });
  items.push({
    label: '查看快捷键说明',
    terms: '页面 shortcuts hotkey keyboard help 热键 键盘 ?',
    special: 'Help',
  });
  function add(label: string, terms: string, run: string, params: unknown = null) {
    items.push({ label, terms, run, params });
  }
  if (e.playing) {
    if (!e.live) {
      add(e.paused ? '继续播放' : '暂停播放', 'play pause toggle', 'player.toggle');
      if (e.canNext) add('播放下一个', 'next skip 下一条', 'player.next');
    }
    if (!e.audioStream)
      add(
        e.audio ? '退出纯听模式' : '切换纯听模式',
        'audio focus 纯音频 省电',
        'player.audioFocus',
        !e.audio,
      );
    if (e.showDanmaku)
      add((e.live ? e.chat : e.danmaku) ? '关闭弹幕' : '开启弹幕', 'danmaku dm', 'player.danmaku');
    if (e.showSubtitles && !e.live)
      add(
        e.subtitles ? '关闭视频字幕' : '开启视频字幕',
        'subtitle captions cc',
        'player.subtitles',
      );
    items.push({
      label: '打开音效插件',
      terms: 'plugin audio effect 声效',
      ...(e.stage ? { run: 'player.more', params: 'plugins' } : { route: 'plugins' }),
    });
    for (const minutes of [15, 30, 60])
      add(`定时关闭　${minutes} 分钟`, 'sleep timer 睡眠', 'player.timer', minutes);
    add('定时关闭　播完当前视频停止', 'sleep timer end', 'player.timerEnd', 'end-of-track');
    if (e.stopAt === 'end-of-queue' || e.queueCount > 1)
      add('定时关闭　播完当前队列停止', 'sleep timer queue end', 'player.timerEnd', 'end-of-queue');
    if (e.timer || e.stopAt !== null)
      add('取消定时关闭', 'sleep timer cancel off', 'player.timer', 0);
    if (e.plugins)
      add('全部停用（直通音频输出）', 'audio plugins bypass 音效', 'player.pluginBypass', true);
  }
  for (const [label, themeMode] of [
    ['跟随系统', 'system'],
    ['浅色（纯白）', 'light'],
    ['深色', 'dark'],
  ] as const)
    add('外观　' + label, 'theme appearance 主题 ' + themeMode, 'settings.update', { themeMode });
  if (e.draft)
    for (const [title, tab] of [
      ['视频', 'video'],
      ['UP 主', 'user'],
      ['直播', 'live'],
    ] as const)
      items.push({
        label: '搜索' + title,
        special: 'Literal',
        route: 'search',
        params: { tab, literal: true },
      });
  return items;
}

const editKeys: Record<string, string> = {
  DeleteBackward: 'Backspace',
  DeleteForward: 'Delete',
  MoveLeft: 'Left',
  MoveRight: 'Right',
  MoveUp: 'Up',
  MoveDown: 'Down',
  MoveLineStart: 'Home',
  MoveDocStart: 'Home',
  MoveLineEnd: 'End',
  MoveDocEnd: 'End',
  InsertTab: 'Tab',
  InsertBacktab: 'ShiftTab',
  SelectAll: 'SelectAll',
  Cancel: 'Escape',
};
function ime(action: string | null, command: string | null) {
  if (action === 'Newline') return 'Newline';
  // Responder EditCommand::Action historically submits for every other action.
  if (command === 'Action') return 'Submit';
  if (action === 'Next') return 'Blur';
  if (action && ['Search', 'Done', 'Go', 'Send'].includes(action)) return 'Submit';
  if (!command) return null;
  if (command === 'Copy' || command === 'Cut' || command === 'Paste') return command;
  return Object.prototype.hasOwnProperty.call(editKeys, command)
    ? { Key: editKeys[command] }
    : null;
}
export function keyboardEvent(e: Input) {
  switch (e.op) {
    case 'key':
      return binding(e);
    case 'press':
      return press(e);
    case 'refresh':
      return refresh(e);
    case 'boost':
      return canBoost(e);
    case 'rate':
      return rate(e.speed, e.step);
    case 'jump':
      return jump(e.ms, e.tenth);
    case 'volume': {
      const level = Math.round(e.volume * 100);
      return level === 0 ? '已静音' : `音量 ${level}%`;
    }
    case 'palette':
      return palette(e);
    case 'help':
      return ['快捷键说明', ...help, '关闭'];
    case 'imeConfig': {
      const search = !e.modal && e.route === 'search';
      const multiline = e.composer || (e.field === 'tracks.lyrics' && e.operation === 'paste');
      return { action: search ? 'Search' : multiline ? 'Newline' : 'Done', multiline };
    }
    case 'ime':
      return ime(e.action, e.command);
  }
}
