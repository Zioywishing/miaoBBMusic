import { createDrawerStore } from '../../stores/drawer';
import type { DrawerFacts } from '../../contracts/drawer';
import { drawerLayout } from './stageSafeArea';
import { expect, test } from 'bun:test';
import { danmakuControls, drawerEvent } from './drawer';
test('弹幕发送、选项、样式和显示值取自同一个媒体快照', () => {
  const e = {
    type: 'danmaku',
    mode: 5,
    color: '#00CD00',
    guest: true,
    count: 811,
    style: {
      opacity: 0.65,
      area: 0.75,
      fontSize: 17,
      speed: 1.25,
      scroll: true,
      top: false,
      bottom: true,
      preventOverlap: true,
    },
  } as const;
  const plan = danmakuControls(e);
  expect(drawerEvent(e)).toEqual(plan);
  expect(plan.hint).toBe('登录后发送弹幕');
  expect(plan.modes.filter((c) => c.active).map((c) => c.label)).toEqual(['顶部']);
  expect(plan.areas.filter((c) => c.active).map((c) => c.label)).toEqual(['3/4']);
  expect(plan.colors.filter((c) => c.active).map((c) => c.rgb)).toEqual([0x00cd00]);
  expect(plan.sliders.map((s) => s.label)).toEqual(['65%', '17px', '1.2×']);
  expect(plan.sliders.map((s) => [s.min, s.max])).toEqual([
    [0.2, 1],
    [14, 28],
    [0.6, 1.6],
  ]);
  expect(plan.switches.map((s) => s.on)).toEqual([true, false, false, true]);
  expect(danmakuControls({ ...e, guest: false }).hint).toBe('发一条友善的弹幕…');
});

test('直接命令和别名在挂载同一分区时加载相同的资源', () => {
  const open = (target: string) => drawerEvent({ type: 'open', key: 'player.more', target });
  for (const name of ['plugins', 'scenes', 'audioScenes'])
    expect(open(name)).toMatchObject({ target: name, scenes: true, inventory: true, queue: false });
  expect(open('extension')).toMatchObject({ inventory: true, scenes: false });
  for (const name of ['tracks', 'subtitles'])
    expect(open(name)).toMatchObject({ captions: true, comments: false });
  expect(open('danmaku')).toMatchObject({ comments: true, captions: false });
  expect(open('download')).toMatchObject({ downloads: true });
  expect(drawerEvent({ type: 'open', key: 'player.queue', target: 'download' })).toEqual(
    open('queue'),
  );
  expect(drawerEvent({ type: 'open', key: 'player.sleep', target: 'queue' })).toEqual(
    open('sleep'),
  );
});

const listFacts = {
  type: 'queue' as const,
  tab: 'queue',
  enabled: true,
  count: 3,
  episodes: 0,
  parts: 2,
  chapters: 0,
  trackChapters: 0,
  playMode: 'order',
  autoNext: true,
  current: true,
  currentIndex: 1,
  ready: true,
  failed: false,
  saving: false,
  live: false,
  resolving: false,
  countdown: null,
  reorder: false,
  sections: 0,
  playingSection: 0,
  chosenSection: null,
};
test('分 P 和队列共存时沿用折叠展示，组合列表才选择当前行或手动页签', () => {
  expect(drawerEvent(listFacts)).toMatchObject({
    tab: 'parts',
    options: [],
    parts: true,
    list: false,
  });
  const edition = { ...listFacts, episodes: 6, trackChapters: 4, sections: 2, playingSection: 1 };
  const view = drawerEvent({ ...edition, tab: 'unknown' });
  expect(view).toMatchObject({
    tab: 'queue',
    chosen: 1,
    list: true,
    options: [
      { key: 'chapters', label: '章节 (4)' },
      { key: 'season', label: '合集 (6)' },
      { key: 'parts', label: '分 P (2)' },
      { key: 'queue', label: '队列 (3)' },
    ],
  });
  expect(drawerEvent({ ...edition, tab: 'season', chosenSection: 0 })).toMatchObject({
    tab: 'season',
    chosen: 0,
    parts: false,
    list: false,
  });
  expect(drawerEvent({ ...edition, tab: 'season', chosenSection: 9 })).toMatchObject({ chosen: 0 });
  expect(
    drawerEvent({ ...edition, enabled: false, playMode: 'shuffle', tab: 'queue' }),
  ).toMatchObject({ tab: 'season', enqueue: false, mode: '顺序播放' });
});
test('队列加载、倒计时和排序互斥操作由同一份投影确定', () => {
  expect(drawerEvent({ ...listFacts, parts: 1, count: 0, ready: false })).toMatchObject({
    panel: { loading: true, empty: null, toggle: null, clear: null },
  });
  expect(
    drawerEvent({
      ...listFacts,
      parts: 1,
      failed: true,
      saving: true,
      resolving: true,
      reorder: true,
      countdown: 3,
    }),
  ).toMatchObject({
    tab: 'queue',
    list: true,
    panel: {
      blocked: 1,
      clear: null,
      toggle: '完成',
      moves: true,
      remove: false,
      retry: '重试',
      updating: '正在保存播放设置…',
      countdown: { prefix: '3 秒后播放 ' },
    },
  });
  expect(drawerEvent({ ...listFacts, count: 1, reorder: true })).toMatchObject({
    panel: { toggle: null, remove: true, moves: false },
  });
});
test('区间书签在写入中禁用删除和保存，离开媒体后不再展示旧失败', () => {
  const marks = {
    type: 'practice' as const,
    playing: true,
    a: true,
    b: true,
    active: true,
    saving: false,
    loading: false,
    failed: false,
    count: '9007199254740993',
  };
  expect(drawerEvent(marks)).toMatchObject({
    clear: '清除循环 (X)',
    save: '书签名称',
    summary: '已循环 9007199254740993 次',
  });
  expect(drawerEvent({ ...marks, saving: true })).toMatchObject({
    save: null,
    remove: null,
    progress: '正在更新书签…',
  });
  expect(drawerEvent({ ...marks, failed: true })).toMatchObject({ retry: { label: '重试' } });
  expect(drawerEvent({ ...marks, failed: true, playing: false })).toMatchObject({
    retry: null,
    clear: null,
    save: null,
    visible: false,
  });
});

test('场景管理对容量、活动链和临时直通采用同一次决策', () => {
  const event = {
    type: 'plugins',
    count: 0,
    nodes: 0,
    active: false,
    saved: 1,
    capacity: 20,
    loaded: true,
    manage: true,
    bypassed: true,
    order: true,
    names: 0,
  } as const;
  expect(drawerEvent(event)).toMatchObject({
    manage: true,
    edit: '完成',
    menu: [{ action: 'restore' }, { action: 'rename' }, { action: 'copy' }],
    save: false,
    expanded: false,
    temporary: { enableBypass: false, label: '恢复插件' },
  });
  expect(
    drawerEvent({ ...event, saved: 20, nodes: 3, count: 3, names: 3, active: true }),
  ).toMatchObject({
    menu: [{ action: 'restore' }, { action: 'rename' }, { action: 'overwrite' }],
    save: false,
    temporary: null,
    expanded: true,
    moves: [
      [null, 1],
      [0, 2],
      [1, null],
    ],
  });
  expect(drawerEvent({ ...event, saved: 0, loaded: false, bypassed: false })).toMatchObject({
    loading: true,
    edit: null,
    manage: false,
    scenes: false,
    temporary: null,
  });
  expect(drawerEvent({ ...event, saved: 0, count: 1, names: 1 })).toMatchObject({
    temporary: { enableBypass: true, label: '全部直通' },
    expanded: false,
    moves: [[null, null]],
  });
});
test('字幕抽屉在十五句开启搜索，切换字幕后按新面板复位', () => {
  const event = {
    type: 'subtitles',
    rows: 3,
    cues: 15,
    toggle: true,
    primary: true,
    secondary: false,
    offsets: 3,
  } as const;
  expect(drawerEvent(event)).toMatchObject({
    search: true,
    toggle: false,
    offsets: true,
    total: '共 15 句',
  });
  expect(drawerEvent({ ...event, cues: 14, offsets: 2, primary: false })).toMatchObject({
    search: false,
    toggle: true,
    offsets: false,
  });
  expect(
    drawerEvent({ ...event, rows: 0, cues: 0, toggle: false, primary: false, offsets: 0 }),
  ).toMatchObject({
    empty: '暂无字幕',
    search: false,
    toggle: false,
    total: '',
  });
});

test('drawer layout derives dock, panel and selectors at exact window boundaries', () => {
  for (const width of [750, 751, 959, 960, 1280]) {
    expect(drawerLayout(false, 'quality', false, width)).toEqual({
      embedded: width > 750,
      dockedRight: width > 750,
      split: false,
      livePopup: false,
    });
    expect(drawerLayout(false, 'quality', true, width)).toEqual({
      embedded: false,
      dockedRight: true,
      split: width >= 960,
      livePopup: false,
    });
    expect(drawerLayout(true, 'danmaku', true, width).split).toBe(width >= 960);
    for (const section of ['quality', 'line']) {
      expect(drawerLayout(true, section, true, width, [0, 1, 22, 32])).toEqual({
        embedded: false,
        dockedRight: false,
        split: false,
        livePopup: true,
      });
      for (const anchor of [null, [0, 1, 0, 32], [0, NaN, 22, 32]])
        expect(drawerLayout(true, section, false, width, anchor).livePopup).toBe(false);
    }
  }
});

test('drawer store derives layout and stream labels when created or synchronized from native facts', () => {
  const facts = {
    open: true,
    section: 'quality',
    fullscreen: true,
    viewportWidth: 1080,
    live: true,
    liveLineIndex: 1,
    liveLines: ['A', ' B '],
    anchorRect: [100, 200, 44, 44],
    mediaInfo: { audioCodec: 'FLAC', audioQuality: 30251, flacFallback: false },
    download: { candidates: [] },
    queue: { items: [] },
  } as unknown as DrawerFacts;
  const store = createDrawerStore({}, facts);
  expect(store.projection()).toMatchObject({
    split: false,
    livePopup: true,
    mediaInfo: { lineLabel: 'B', hires: true },
  });
  store.sync({
    ...facts,
    section: 'audio',
    live: false,
    mediaInfo: { ...facts.mediaInfo, flacFallback: true },
  });
  expect(store.projection()).toMatchObject({
    split: true,
    livePopup: false,
    dockedRight: true,
    mediaInfo: { hires: false },
  });
  store.reset();
});
