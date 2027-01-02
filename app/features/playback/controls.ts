import { quality } from './quality';

// Only discrete playback state belongs here. Time and gesture previews use retained mappings.
export type Visibility = {
  type: 'visibility';
  visible: boolean;
  locked: boolean;
  paused: boolean;
  ended: boolean;
  drawer: boolean;
  live: boolean;
  error: boolean;
};

export type Stage = {
  type: 'stage';
  full: boolean;
  landscape: boolean;
  desktopMini: boolean;
  pipSupported: boolean;
  locked: boolean;
  drawer: boolean;
  live: boolean;
  paused: boolean;
  ended: boolean;
  loading: boolean;
  error: boolean;
  hasError: boolean;
  audioOnly: boolean;
  audioFocus: boolean;
  boost: boolean;
  toast: boolean;
  notice: boolean;
  gesture: boolean;
  duration: boolean;
  muted: boolean;
  canNext: boolean;
  autoTitle: boolean;
  countdown: boolean;
  sleepLabel: boolean;
  endOfTrack: boolean;
  loopA: boolean;
  chapters: boolean;
  subtitles: boolean;
  subtitleActive: boolean;
  comments: boolean;
  enabled: boolean | null;
  defaultEnabled: boolean;
  lines: number;
  line: number;
  qualities: boolean;
  currentQuality: number;
};

export type Mini = {
  type: 'mini';
  mobile: boolean;
  dormant: boolean;
  paused: boolean;
  ended: boolean;
  loading: boolean;
  error: boolean;
  reduced: boolean;
  canNext: boolean;
  queue: boolean;
  sleepMode: boolean;
  sleepLabel: boolean;
  fading: boolean;
};

function transport(s: { paused: boolean; ended: boolean }) {
  return { icon: s.paused || s.ended ? 'play' : 'pause', intent: 'toggle' };
}

function stage(s: Stage) {
  const pip = s.desktopMini && !s.live;
  const lockable = s.full && !pip && s.landscape;
  const locked = lockable && s.locked;
  const boost = !locked && s.boost && !s.live;
  const standard = !pip && !s.live;
  const line = s.live && s.lines > 1;
  const enabled = s.enabled ?? s.defaultEnabled;
  const auto = standard && s.autoTitle && s.countdown;
  return {
    pip,
    locked,
    boost,
    surface: 'controls',
    lock: locked || (lockable && !boost && !s.drawer) ? 'lock' : null,
    dim: (!s.live || s.full) && !s.audioOnly && !s.audioFocus,
    header: s.full || !s.drawer,
    back: 'back',
    settings: 'settings',
    expand: pip || (!s.live && s.pipSupported) ? 'pip' : null,
    sleep: s.sleepLabel ? 'sleep' : null,
    compactSleep: s.endOfTrack && s.sleepLabel ? '终' : null,
    loop: s.loopA ? 'loop' : null,
    clearLoop: s.loopA ? 'clearLoop' : null,
    errorOnly: s.live && s.error,
    exit: s.live && s.full ? 'fullscreen' : null,
    retry: 'retry',
    retryLabel: s.live ? '刷新流' : '重试',
    alternate: line ? (s.line + 1) % s.lines : null,
    alternatePrefix: '切换至',
    exitLabel: '退出全屏',
    boostLabel: '2.0× 快进中',
    speedLabel: '倍速',
    spinner: !s.error && s.loading,
    notice: s.live && s.notice,
    toast: !s.live && !boost && s.toast,
    gesture: !boost && s.gesture,
    autoNext: standard,
    countdown: auto,
    upcoming: '即将播放：',
    countdownButtons: [
      { label: '立即播放', intent: 'confirmAutoNext', primary: true },
      { label: '取消', intent: 'cancelAutoNext', primary: false },
    ],
    play: transport(s),
    next: pip && s.canNext ? 'next' : null,
    volume: { icon: s.muted ? 'muted' : 'volume', intent: 'volume' },
    fullscreen: {
      icon: s.live ? (s.full ? 'exit-fullscreen' : 'fullscreen') : s.full ? 'shrink' : 'expand',
      intent: 'fullscreen',
    },
    scrub: !s.live && s.duration && !s.hasError ? 'scrub' : null,
    preview: standard && s.duration,
    chapters: standard && s.duration && s.chapters,
    speed: standard ? 'speed' : null,
    subtitles: standard && s.subtitles ? 'subtitles' : null,
    subtitleActive: s.subtitleActive,
    comments: !pip && s.comments ? 'danmaku' : null,
    commentIcon: enabled || s.live ? 'comment' : 'comment-off',
    commentAlpha: enabled ? 1 : s.live ? 0.52 : 0.58,
    liveLabel: '直播中',
    qualityLabel: quality(s.currentQuality, true),
    liveMenus: [...(line ? ['line'] : []), ...(s.live && s.qualities ? ['quality'] : [])],
  };
}

function mini(s: Mini) {
  const sleeping = !s.dormant && (s.sleepMode || s.sleepLabel);
  const buttons = [
    { ...transport(s), tone: 'filled' },
    ...(!s.mobile
      ? [
          { icon: 'next', intent: s.canNext ? 'next' : null, tone: 'normal' },
          {
            icon: 'history',
            intent: s.dormant ? null : 'sleep',
            tone: sleeping ? 'filled' : 'muted',
          },
        ]
      : []),
    ...(s.queue ? [{ icon: 'queue', intent: 'queue', tone: 'normal' }] : []),
    { icon: 'close', intent: 'close', tone: 'normal' },
  ];
  return {
    buttons,
    restore: 'restore',
    error: !s.dormant && s.error,
    animate: s.loading && !s.reduced,
    extra: s.dormant ? '上次队列' : sleeping ? (s.fading ? '即将暂停' : null) : '',
  };
}

// Native interns only these captions. Unknown labels (folder names, plugin
// text, etc.) never enter the VM. A prefix is a token, never a replacement.
const icons = new Map<string, string>([
  ['下一个播放', 'next'],
  ['加入播放队列', 'list-plus'],
  ['加入稍后再看', 'history'],
  ['前往 UP 主空间', 'login'],
  ['屏蔽此 UP 主', 'ban'],
  ['取消屏蔽此 UP 主', 'ban'],
  ['移至其他收藏夹', 'move'],
  ['移到此处', 'move'],
  ['复制到收藏夹', 'copy'],
  ['复制到此', 'copy'],
  ['收藏', 'favorites'],
  ['复制链接', 'link'],
  ['复制视频链接', 'link'],
  ['复制当前进度链接', 'history'],
  ['一键三连', 'sparkles'],
  ['导入到本地', 'downloads'],
  ['下载', 'downloads'],
  ['刷新收藏夹', 'refresh'],
  ['编辑收藏夹', 'edit'],
  ['清理失效视频', 'eraser'],
  ['取消订阅', 'unsubscribe'],
  ['清除已看完', 'checks'],
  ...['取消追番', '取消追剧', '取消追看'].map((x): [string, string] => [x, 'unfollow']),
  ...[
    '删除云端历史',
    '删除历史记录',
    '移出此收藏夹',
    '从收藏夹移除',
    '移出稍后再看',
    '删除收藏夹',
    '清空稍后再看',
    '清空云端历史',
    '移除',
  ].map((x): [string, string] => [x, 'trash']),
]);
const pending = ['正在查询稍后再看…', '稍后再看状态暂不可用', '登录后查看稍后再看'];
const aliases = [
  ['下一首播放', 'queue.insertNext', '下一个播放'],
  ['加入队列', 'ui.enqueueAll', '加入播放队列'],
  ['稍后再看', 'watchLater.add', '加入稍后再看'],
  ['稍后再看', 'watchLater.remove', '移出稍后再看'],
  ['查看 UP 主', 'go:space', '前往 UP 主空间'],
] as const;
const vocabulary = {
  exact: [
    ...icons.keys(),
    ...pending,
    ...aliases.map(([name]) => name),
    '暂停记录云端历史',
    '标记为想看',
    '标记为在看',
  ],
  prefixes: ['复制当前进度链接', '复制'],
};

export type Option = {
  action: string;
  active: boolean;
  label: string;
  folder: boolean;
  weekly: boolean;
  localSort: boolean;
  watchSection: boolean;
};
type Menu = { type: 'menu'; options: Option[]; multiple: boolean };

function selectable(o: Option) {
  switch (o.action) {
    case 'go:favorites':
    case 'replace:favorites':
      return o.folder;
    case 'go:ranking':
    case 'replace:ranking':
      return o.weekly;
    case 'settings.update':
    case 'downloads.setQuota':
      return true;
    case 'ui.control':
    case 'ui.watch':
      return o.localSort || o.watchSection;
    default:
      return false;
  }
}

function menuKind(options: Option[]) {
  if (options.some(selectable) && options.every((o) => o.action === 'none' || selectable(o)))
    return 'select';
  const has = (...names: string[]) => options.some((o) => names.includes(o.label));
  const queue = options.some((o) => o.action === 'ui.enqueueAll');
  const video = options.some((o) =>
    [
      'queue.insertNext',
      'watchLater.add',
      'watchLater.remove',
      'blocklist.addUp',
      'blocklist.removeUp',
      'ui.loginHint',
      'go:space',
    ].includes(o.action),
  );
  if (
    options.some((o) => o.action === 'ui.detailLater') ||
    has('复制视频链接', '一键三连') ||
    (queue && !video)
  )
    return 'detail';
  if (has('刷新收藏夹', '导入到本地')) return 'cloud';
  if (has('清除已看完', '清空稍后再看')) return 'later';
  if (has('暂停记录云端历史')) return 'history';
  if (has('标记为想看', '标记为在看')) return 'follow';
  return video || queue ? 'video' : 'popover';
}

function style(kind: ReturnType<typeof menuKind>, o: Option) {
  const alias =
    kind === 'video'
      ? aliases.find(([label, action]) => o.label === label && o.action === action)?.[2]
      : undefined;
  const label = alias ?? o.label;
  let icon = icons.get(label) ?? '';
  if (kind === 'select') icon = '';
  else if (label === '移出稍后再看' && (o.active || kind === 'detail')) icon = 'check';
  else if (kind === 'detail' && pending.includes(label)) icon = 'space';
  else if (!icon && (kind === 'follow' || kind === 'later')) icon = o.active ? 'check' : 'space';
  else if (!icon && kind === 'detail' && o.action === 'play') icon = 'play';
  const danger =
    ['trash', 'unsubscribe', 'unfollow'].includes(icon) ||
    (kind !== 'select' && label === '屏蔽此 UP 主');
  let group = 0;
  let order = 0;
  switch (kind) {
    case 'video':
      order = ['next', 'list-plus', 'history', 'login', 'ban', '', 'trash'].indexOf(
        icon === 'check' ? 'history' : icon,
      );
      if (order < 0) order = 5;
      group = order <= 2 ? 0 : order <= 4 ? 1 : order === 5 ? 2 : 3;
      break;
    case 'cloud':
      group = Number(!['downloads', 'refresh'].includes(icon));
      break;
    case 'later':
      group = icon === 'checks' ? 0 : icon === 'trash' ? 1 : 2;
      break;
    case 'detail':
      group = Number(label.startsWith('复制') || icon === 'downloads' || icon === 'play');
      break;
    case 'history':
    case 'follow':
      group = Number(danger);
      break;
  }
  return {
    alias,
    icon,
    group,
    order,
    danger,
    toggle: o.action === 'history.cloudShadowSet',
    selected: o.active,
    enabled: o.action !== 'none',
    highlight: o.active && ['select', 'popover', 'later'].includes(kind),
  };
}

function menu({ options, multiple }: Menu) {
  const kind = menuKind(options);
  const first = options[0];
  const heading =
    multiple &&
    !!first &&
    first.action === 'none' &&
    !first.active &&
    ['popover', 'video', 'detail'].includes(kind);
  const rows = options.map((o) => style(kind, o));
  const focus = kind === 'select' ? rows.findIndex((r) => r.enabled && r.selected) : -1;
  return {
    kind,
    heading,
    rows,
    focus: kind !== 'select' ? null : focus >= 0 ? focus : rows.findIndex((r) => r.enabled),
  };
}

type Event = Visibility | Stage | Mini | Menu | { type: 'vocabulary' };
export function controlsEvent(event: Visibility): boolean;
export function controlsEvent(event: Stage): ReturnType<typeof stage>;
export function controlsEvent(event: Mini): ReturnType<typeof mini>;
export function controlsEvent(event: Menu): ReturnType<typeof menu>;
export function controlsEvent(event: { type: 'vocabulary' }): typeof vocabulary;
export function controlsEvent(event: Event) {
  switch (event.type) {
    case 'visibility':
      return (
        event.visible ||
        (!event.locked &&
          (event.paused || event.ended || event.drawer || (!event.live && event.error)))
      );
    case 'stage':
      return stage(event);
    case 'mini':
      return mini(event);
    case 'menu':
      return menu(event);
    case 'vocabulary':
      return vocabulary;
  }
}
