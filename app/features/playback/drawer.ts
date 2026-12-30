import { queuePanel, practice, type QueuePanelFacts, type PracticeFacts } from './queuePanel';
import { presets } from '../../stores/player/danmaku';
import type { DanmakuStyle } from '../../contracts/danmaku';
import { packageSections } from '../plugins/Detail';
import type { PackageFacts } from '../../contracts/package';
import { catalogSections } from '../plugins/Catalog';
import type { CatalogFacts } from '../../contracts/sections';
import { selection } from '../episodes/selection';
// Only discrete state belongs here. Native resolves opaque labels, scene nodes,
// track actions and queue rows, and samples playback/drag progress itself.
type QueueFacts = {
  enabled: boolean;
  count: number;
  episodes: number;
  parts: number;
  chapters: number;
  trackChapters: number;
  playMode: string;
  autoNext: boolean;
};
type Hub = {
  type: 'hub';
  live: boolean;
  pending: boolean;
  quality: number;
  customQuality: boolean;
  audio: number;
  codec: boolean;
  hires: boolean;
  offline: boolean;
  audioOnly: boolean;
  videoChoices: boolean;
  audioChoices: boolean;
  lines: boolean;
  speed: number;
  showDanmaku: boolean;
  danmaku: boolean;
  comments: string;
  queue: QueueFacts;
  aspect: string;
  mirror: boolean;
  downloading: boolean;
  focus: boolean;
  subtitles: boolean;
  loading: boolean;
  login: boolean;
  primary: boolean;
  selected: boolean;
  range: string;
  bookmarks: number;
  timer: boolean;
  plugins: number;
  external: boolean;
};
type Scenes = {
  type: 'plugins';
  count: number;
  nodes: number;
  active: boolean;
  saved: number;
  capacity: number;
  loaded: boolean;
  manage: boolean;
  bypassed: boolean;
  order: boolean;
  names: number;
};
type Queue = QueueFacts &
  QueuePanelFacts & {
    type: 'queue';
    tab: string;
    current: boolean;
    reorder: boolean;
    sections: number;
    playingSection: number;
    chosenSection: number | null;
  };
type DrawerEvent =
  | { type: 'open'; key: 'player.more' | 'player.queue' | 'player.sleep'; target: string }
  | ({ type: 'catalog' } & CatalogFacts)
  | ({ type: 'packageDetail' } & PackageFacts)
  | { type: 'route'; section: string; fromHub: boolean; live: boolean; full: boolean }
  | Hub
  | Queue
  | PracticeFacts
  | Scenes
  | { type: 'quality'; values: number[]; current: number; live: boolean }
  | { type: 'line'; count: number; current: number | null }
  | { type: 'audio'; values: number[]; current: number }
  | { type: 'speed' | 'loop'; speed: number }
  | {
      type: 'sleep';
      live: boolean;
      mode: string;
      label: string;
      fading: boolean;
      preset: number | null;
      queue: number;
    }
  | { type: 'display'; aspect: string; mirror: boolean }
  | {
      type: 'danmaku';
      guest: boolean;
      mode: number;
      color: string;
      style: DanmakuStyle;
      count: number;
    }
  | {
      type: 'subtitles';
      cues: number;
      primary: boolean;
      secondary: boolean;
      offsets: number;
      toggle: boolean;
      rows: number;
    }
  | {
      type: 'info';
      quality: number;
      live: boolean;
      customQuality: boolean;
      dimensions: boolean;
      line: boolean;
      offline: boolean;
      audioOnly: boolean;
      focus: boolean;
      fallback: boolean;
    }
  | { type: 'download'; values: number[]; current: number; editable: boolean };

const titles = {
  hub: '播放器设置',
  quality: '画质',
  line: '线路',
  audio: '音轨质量',
  speed: '播放速度',
  sleep: '定时关闭',
  plugins: '音效与插件',
  display: '画面设置',
  info: '媒体信息',
  queue: '播放队列',
  loop: '区间循环与书签',
  subtitles: '字幕',
  danmaku: '弹幕设置',
  download: '缓存到本地',
  extension: '播放器插件',
};
type Section = keyof typeof titles;
const aliases = new Map<string, Section>([
  ['audioQuality', 'audio'],
  ['timer', 'sleep'],
  ['scenes', 'plugins'],
  ['audioScenes', 'plugins'],
  ['settings', 'display'],
  ['tracks', 'subtitles'],
]);
export function drawerSection(value: string): Section {
  return (
    aliases.get(value) ??
    (Object.prototype.hasOwnProperty.call(titles, value) ? (value as Section) : 'hub')
  );
}
function route(e: Extract<DrawerEvent, { type: 'route' }>) {
  const section = drawerSection(e.section);
  const popup = e.live && e.full && (section === 'quality' || section === 'line');
  return {
    section,
    title: (popup ? '直播' : '') + titles[section],
    back: section === 'hub' || !e.fromHub ? null : section === 'extension' ? 'plugins' : '',
    popup,
  };
}
const videoLabels: Record<number, string> = {
  0: '默认',
  6: '240P',
  16: '360P',
  32: '480P',
  64: '720P',
  74: '720P 60帧',
  80: '1080P',
  112: '1080P 高码率',
  116: '1080P 60帧',
  120: '4K',
  125: 'HDR',
  126: '杜比视界',
  127: '8K',
};
const liveLabels: Record<number, string> = {
  0: '原画',
  10000: '原画',
  400: '蓝光',
  250: '超清',
  150: '高清',
  80: '流畅',
};
const audioLabels: Record<number, string> = {
  0: '默认',
  30216: '标准 · 64K AAC',
  30232: '清晰 · 132K AAC',
  30280: '高品质 · 192K AAC',
  30251: 'Hi-Res 无损 · FLAC',
};
function quality(q: number, live: boolean) {
  return live ? (liveLabels[q] ?? '默认') : (videoLabels[q] ?? `画质 ${q}`);
}
function audio(q: number) {
  return audioLabels[q] ?? `音轨 ${q}`;
}
const rates = [0.5, 0.6, 0.75, 0.8, 0.9, 1, 1.25, 1.5, 2];
const ratios = [
  ['fit', '适应'],
  ['fill', '填充'],
  ['16:9', '16:9'],
  ['4:3', '4:3'],
] as const;
function aspect(key: string) {
  return ratios.find(([k]) => k === key) ?? ratios[0];
}
function queueLabel(e: QueueFacts) {
  const { episodes, parts, count, enabled } = e;
  const chapters = e.chapters || e.trackChapters;
  if (!enabled) {
    if (episodes) return ['合集', `${episodes} 集`] as const;
    if (chapters) return ['章节', `${chapters} 章`] as const;
    if (parts > 1) return ['分 P', `${parts} P`] as const;
    return [
      '播放模式',
      e.playMode === 'single' ? '单曲循环' : e.autoNext ? '自动连播' : '顺序播放',
    ] as const;
  }
  return [
    episodes ? '合集与队列' : chapters ? '章节与队列' : '播放队列与分 P',
    count
      ? `${count} 首`
      : episodes
        ? `合集 · ${episodes} 集`
        : chapters
          ? `章节 · ${chapters} 章`
          : `${parts} P`,
  ] as const;
}
type Meta = string | { native: 'quality' | 'codec' | 'line' | 'subtitle' | 'timer' };
type Row =
  | { kind: 'link'; label: string; meta: Meta; target: string | null }
  | { kind: 'volume' }
  | { kind: 'focus'; on: boolean; next: boolean };
function link(label: string, meta: Meta, target: string | null): Row {
  return { kind: 'link', label, meta, target };
}
function hub(e: Hub) {
  const video: Meta = e.customQuality ? { native: 'quality' } : quality(e.quality, e.live);
  const sound: Meta =
    !e.audio || (e.audio === 30251 && !e.hires)
      ? e.codec
        ? { native: 'codec' }
        : '默认'
      : audio(e.audio);
  const available = (ok: boolean, key: string) => (ok && !e.pending ? key : null);
  const play: Row[] = [link('画质', video, available(e.videoChoices, 'quality'))];
  if (e.live) play.push(link('线路', { native: 'line' }, available(e.lines, 'line')));
  else
    play.push(
      link('音质', sound, available(e.audioChoices, 'audio')),
      link('倍速', `${e.speed}×`, 'speed'),
    );
  play.push({ kind: 'volume' });
  if (!e.live) {
    if (e.showDanmaku)
      play.push(link('弹幕设置与发送', e.danmaku ? `已开 · ${e.comments}` : '已关', 'danmaku'));
    const [label, meta] = queueLabel(e.queue);
    play.push(link(label, meta, 'queue'));
  }
  play.push(
    link('截取当前画面', '', 'screenshot'),
    link('画面设置', aspect(e.aspect)[1] + (e.mirror ? ' · 镜像' : ''), 'settings'),
  );
  if (!e.live)
    play.push(
      link(
        '缓存到本地',
        e.downloading ? '添加中' : '视频 / 音频',
        e.downloading ? null : 'download',
      ),
    );
  play.push(
    link(
      '媒体信息',
      e.offline ? '本地缓存' : e.hires ? 'Hi-Res FLAC' : e.audioOnly ? sound : video,
      'info',
    ),
  );
  const tools: Row[] = [{ kind: 'focus', on: e.focus, next: !e.focus }];
  if (!e.live) {
    if (e.subtitles)
      tools.push(
        link(
          '字幕',
          e.loading
            ? '加载中'
            : !e.primary
              ? e.login
                ? '需登录'
                : '暂无'
              : e.selected
                ? { native: 'subtitle' }
                : '已关',
          'tracks',
        ),
      );
    tools.push(
      link('区间循环与书签', e.range || (e.bookmarks ? `${e.bookmarks} 个书签` : '未设置'), 'loop'),
    );
  }
  tools.push(link('定时关闭', e.timer ? { native: 'timer' } : '关闭', 'sleep'));
  const n = e.plugins + Number(e.external);
  return [
    { title: '播放', rows: play },
    { title: '扩展与工具', rows: tools },
    { title: '插件', rows: [link('管理插件', n ? `已启用 ${n} 项` : '未启用', 'plugins')] },
  ];
}
function queue(e: Queue) {
  const { enabled, count, episodes, parts } = e;
  const chapters = e.chapters || e.trackChapters;
  const {
    active: tab,
    tabs,
    label: mode,
    playMode,
    section: chosen,
  } = selection({
    ...e,
    surface: 'drawer',
    chapters: e.chapters || e.trackChapters,
    items: count,
    selected: e.tab,
    currentItem: e.current,
    preferred: e.chosenSection,
    playing: e.playingSection,
  });
  const options = tabs.map(({ id, title, count }) => ({
    key: id,
    label: title + ' (' + count + ')',
  }));
  const title = enabled
    ? episodes
      ? '合集与队列'
      : '播放队列'
    : queueLabel({ ...e, trackChapters: 0 })[0];
  return {
    title,
    tab,
    options,
    mode,
    autoNext: e.autoNext,
    next: !e.autoNext,
    chosen,
    enqueue: enabled,
    panel: queuePanel(e),
    icon:
      playMode === 'single' ? 'single' : enabled && playMode === 'shuffle' ? 'shuffle' : 'repeat',
    modeCaption: '自动连播',
    chapterTitle: '视频章节 (' + chapters + ')',
    partTitle: '分 P (' + parts + ')',
    parts: parts > 1 && (!options.length || tab === 'parts'),
    list: enabled && tab === 'queue',
    filter: { threshold: 15, chapters: '筛章节…', parts: '筛分 P…', season: '筛合集…' },
  };
}
function plugins(e: Scenes) {
  const scenes = !!(e.nodes || e.saved);
  const manage = !!e.saved && e.manage;
  const temporary = e.count ? (!scenes ? true : null) : e.bypassed ? false : null;
  const room = e.saved < e.capacity;
  const menu = [
    { label: '恢复场景', action: 'restore' },
    { label: '重命名', action: 'rename' },
  ];
  if (room) menu.push({ label: '另存为', action: 'copy' });
  if (e.active) menu.push({ label: '用当前设置覆盖', action: 'overwrite' });
  return {
    scenes,
    loading: !e.loaded && !e.nodes,
    manage,
    heading: '声效场景',
    edit: e.saved ? (manage ? '完成' : '管理') : null,
    countLabel: '$count 个插件',
    renameTitle: '重命名场景',
    copyTitle: '另存为新场景（同名会覆盖）',
    saveTitle: '保存场景（同名会覆盖）',
    add: '+ 保存场景',
    dry: '全部直通',
    rearrange: '调整顺序',
    chain: e.names ? '当前处理链：' : null,
    menu,
    remove: '删除场景「$name」？',
    overwrite: '用当前音效设置覆盖场景「$name」？',
    save: room && e.active,
    bypass: !!e.nodes,
    temporary:
      temporary === null
        ? null
        : {
            enableBypass: temporary,
            label: temporary ? '全部直通' : '恢复插件',
            description: temporary ? '已启用 ' + e.count + ' 个插件节点' : '已全部直通',
          },
    sortable: e.count > 1,
    expanded: e.count > 1 && e.order,
    moves: Array.from({ length: e.names }, (_, i) => [
      i ? i - 1 : null,
      i + 1 < e.names ? i + 1 : null,
    ]),
  };
}
function sleep(e: Extract<DrawerEvent, { type: 'sleep' }>) {
  const active = e.fading || !!e.label || (!!e.mode && e.mode !== 'off');
  const preset = e.preset ?? (/^\d+ 分钟$/.test(e.label) ? parseInt(e.label, 10) : null);
  const summary = !active
    ? null
    : e.fading
      ? '音量渐弱中，即将暂停…'
      : e.mode === 'end-of-track'
        ? '当前视频播完后自动停止'
        : e.mode === 'end-of-queue'
          ? '当前队列播完后自动停止'
          : `将在 ${e.label} 后渐弱暂停`;
  const options: Choice[] = [0, 15, 30, 45, 60].map((n) =>
    choice(n ? `${n} 分钟` : '关闭', (active ? preset : 0) === n, 'timer', n),
  );
  if (!e.live) {
    options.push(choice('播完当前视频停止', e.mode === 'end-of-track', 'timerEnd', 'end-of-track'));
    if (e.queue >= 2 || e.mode === 'end-of-queue')
      options.push(
        choice('播完当前队列停止', e.mode === 'end-of-queue', 'timerEnd', 'end-of-queue'),
      );
  }
  return { summary, cancel: choice(e.fading ? '取消定时' : '取消', false, 'timer', 0), options };
}
type Choice = {
  label: string;
  active: boolean;
  action:
    | 'quality'
    | 'line'
    | 'audio'
    | 'speed'
    | 'timer'
    | 'timerEnd'
    | 'aspect'
    | 'download'
    | 'mode'
    | 'area'
    | 'none';
  value: number | string;
};
function choice(
  label: string,
  active: boolean,
  action: Choice['action'],
  value: number | string,
): Choice {
  return { label, active, action, value };
}

export function drawerEvent(e: DrawerEvent) {
  switch (e.type) {
    case 'packageDetail':
      return packageSections(e, true);
    case 'catalog':
      return catalogSections(e, true);
    case 'open': {
      const target = e.key === 'player.more' ? e.target : e.key.slice('player.'.length);
      const section = drawerSection(target);
      return {
        target,
        captions: section === 'subtitles',
        comments: section === 'danmaku',
        downloads: section === 'download',
        queue: section === 'queue',
        scenes: section === 'plugins',
        inventory: section === 'plugins' || section === 'extension',
      };
    }
    case 'route':
      return route(e);
    case 'hub':
      return hub(e);
    case 'queue':
      return queue(e);
    case 'practice':
      return practice(e);
    case 'plugins':
      return plugins(e);
    case 'sleep':
      return sleep(e);
    case 'quality':
      return e.values.map((q) => choice(quality(q, e.live), e.current === q, 'quality', q));
    case 'line':
      return Array.from({ length: e.count }, (_, i) => choice('', i === e.current, 'line', i));
    case 'audio':
      return e.values.map((q) => choice(audio(q), e.current === q, 'audio', q));
    case 'speed':
      return rates.map((r) => choice(`${r}×`, Math.abs(e.speed - r) < 0.005, 'speed', r));
    case 'loop': {
      const rate = Math.round(Math.max(0.5, Math.min(2, e.speed)) * 100);
      return {
        rate: rate / 100,
        steps: [rate - 5, rate + 5].map((n) => (n >= 50 && n <= 200 ? n / 100 : null)),
        reset: rate === 100 ? null : 1,
        options: rates
          .slice(0, 8)
          .map((r) => choice(r === 1 ? '1.0×' : `${r}×`, rate / 100 === r, 'speed', r)),
      };
    }
    case 'display':
      return {
        options: ratios.map(([k, label]) => choice(label, aspect(e.aspect)[0] === k, 'aspect', k)),
        on: e.mirror,
        next: !e.mirror,
      };
    case 'download':
      return e.values.map((q) =>
        choice(quality(q, false), q === e.current, e.editable ? 'download' : 'none', q),
      );
    case 'danmaku':
      return danmakuControls(e);

    case 'subtitles':
      return {
        search: e.cues >= 15,
        primary: e.primary,
        toggle: !e.primary && e.toggle,
        secondary: e.secondary,
        offsets: e.offsets >= 3,
        off: '关闭',
        dual: '双语',
        title: '字幕与歌词',
        offset: '偏移',
        query: '搜索字幕或歌词…',
        noMatches: '未找到匹配的字幕',
        empty: !e.rows && !e.toggle ? '暂无字幕' : null,
        total: e.cues ? '共 ' + e.cues + ' 句' : '',
      };
    case 'info': {
      const rows: {
        label: string;
        value: Meta | { native: 'dimensions' | 'videoSpec' | 'audioSpec' | 'chain' };
      }[] = [];
      const video: Meta = e.customQuality ? { native: 'quality' } : quality(e.quality, e.live);
      const has = e.customQuality || e.quality > 0;
      if (e.offline) rows.push({ label: '播放来源', value: '本地离线缓存' });
      if (e.live && has && e.dimensions) rows.push({ label: '画质', value: video });
      if (e.live && e.line) rows.push({ label: '线路', value: { native: 'line' } });
      rows.push({
        label: '视频规格',
        value: e.audioOnly ? '仅音频' : e.dimensions ? { native: 'dimensions' } : has ? video : '—',
      });
      if (!e.audioOnly) rows.push({ label: '视频编码', value: { native: 'videoSpec' } });
      rows.push(
        { label: '音频规格', value: { native: 'audioSpec' } },
        {
          label: '解码路径',
          value: e.audioOnly ? '仅音频' : e.focus ? '纯听模式 · 视频解码已暂停' : '视频运行中',
        },
        { label: '活跃插件链', value: { native: 'chain' } },
      );
      if (e.fallback)
        rows.push({ label: '音轨状态', value: '设备不支持无损 FLAC，已自动回落高品质 AAC' });
      return rows;
    }
  }
}

export function danmakuControls(e: Extract<DrawerEvent, { type: 'danmaku' }>) {
  const { style: s } = e;
  const bounds = (key: keyof typeof presets) => {
    const choices = presets[key];
    return { min: choices[0], max: choices[choices.length - 1]! };
  };
  // The native labels round f32 halfway cases to the even digit (1.25 -> 1.2).
  const rounded = (x: number) => {
    const floor = Math.floor(x);
    return x - floor === 0.5 && floor % 2 === 0 ? floor : Math.round(x);
  };
  return {
    display: '弹幕显示',
    countLabel: '共 ' + e.count + ' 条弹幕',
    sendLabel: '发送',
    areaLabel: '显示区域',
    sliders: [
      {
        key: 'opacity',
        title: '透明度',
        label: rounded(Math.fround(s.opacity * 100)) + '%',
        value: s.opacity,
        ...bounds('opacity'),
        step: 0.05,
      },
      {
        key: 'fontSize',
        title: '字号',
        label: rounded(Math.fround(s.fontSize)) + 'px',
        value: s.fontSize,
        ...bounds('fontSize'),
        step: 1,
      },
      {
        key: 'speed',
        title: '速度',
        label: (rounded(Math.fround(s.speed) * 10) / 10).toFixed(1) + '×',
        value: s.speed,
        ...bounds('speed'),
        step: 0.1,
      },
    ],
    switches: [
      { key: 'top', label: '屏蔽顶部', on: !s.top },
      { key: 'bottom', label: '屏蔽底部', on: !s.bottom },
      { key: 'scroll', label: '屏蔽滚动', on: !s.scroll },
      { key: 'overlap', label: '防重叠', on: s.preventOverlap },
    ],
    guest: e.guest,
    hint: e.guest ? '登录后发送弹幕' : '发一条友善的弹幕…',
    mode: e.mode,
    color: e.color,
    fontSize: 25,
    modes: [
      choice('滚动', e.mode === 1, 'mode', 1),
      choice('顶部', e.mode === 5, 'mode', 5),
      choice('底部', e.mode === 4, 'mode', 4),
    ],
    colors: [0xffffff, 0xfe0302, 0xff7204, 0xffff00, 0x00cd00, 0x66ccff, 0xcc0273, 0x89d5ff].map(
      (rgb) => {
        const value = '#' + rgb.toString(16).padStart(6, '0').toUpperCase();
        return { rgb, value, active: e.color === value };
      },
    ),
    areas: presets.area.map((value, i) =>
      choice(
        ['1/4', '1/2', '3/4', '全屏'][i]!,
        Math.abs(e.style.area - value) < 0.01,
        'area',
        value,
      ),
    ),
  };
}
