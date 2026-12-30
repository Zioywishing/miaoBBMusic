import { expect, test } from 'bun:test';
import { createRouter } from '../router';
import { type Load } from '../router/loading';
import { createComposer } from './discussion/composer';
import { socialControls } from './community/controls';
import { controlsEvent } from './playback/controls';
import { drawerEvent } from './playback/drawer';
import { keyboardEvent } from './commands/keyboard';
import { watchEvent, type WatchInput } from './playback/watch';

const load: Load = {
  op: 'load',
  to: { name: 'home', params: {} },
  media: null,
  reuse: true,
  stale: true,
  categories: true,
  counts: true,
  snapshot: false,
  shared: {
    profile: true,
    areas: true,
    issues: true,
    folders: true,
    collected: true,
    unread: true,
    supplemented: true,
  },
};
test('共享请求依据实际播放页和游标选择引用，搜索输入不重复写入', () => {
  const plan = createRouter();
  const request = (to: Load['to']) => plan({ ...load, to });
  expect(request({ name: 'player', params: {} })).toMatchObject({
    target: 'home',
    source: 'catalog',
  });
  expect(
    plan({ ...load, to: { name: 'player', params: {} }, media: { name: 'detail', params: {} } }),
  ).toMatchObject({ target: 'media', source: 'detail', patch: { _keepSupplement: true } });
  expect(request({ name: 'messages', params: {} })).toMatchObject({
    reuse: ['unread'],
    inbox: 'restore',
  });
  expect(request({ name: 'messages', params: { cursorId: '18446744073709551615' } })).toMatchObject(
    { reuse: [] },
  );
  expect(request({ name: 'live', params: { tab: 'followed' } })).toMatchObject({ reuse: [] });
  expect(request({ name: 'ranking', params: { board: 'weekly' } })).toMatchObject({
    reuse: ['issues'],
  });
  expect(request({ name: 'search', params: {} })).toMatchObject({ patch: { _skipHistory: true } });
  expect(request({ name: 'search', params: { _skipHistory: false } })).toMatchObject({ patch: {} });
  expect(
    request({
      name: 'favorites',
      params: { folderId: '18446744073709551615', tab: 'cloud', readOnly: false },
    }),
  ).toMatchObject({ patch: { _keepFolders: true, subscribed: true } });
  expect(request({ name: 'plugin', params: {} })).toMatchObject({ source: 'extension' });
});
test('联网恢复顺序和主页手动刷新保留原生计数精度', () => {
  const plan = createRouter();
  const e = {
    op: 'reconnect',
    name: 'following',
    fetching: true,
    loading: false,
    appending: true,
    retry: 'append',
    stale: false,
    extra: true,
    portalPending: true,
    portalMissing: true,
  } as const;
  expect(plan(e)).toEqual({ request: 'retain', supplement: false, portal: 'refresh' });
  expect(plan({ ...e, fetching: false })).toMatchObject({ request: 'append', supplement: true });
  expect(plan({ ...e, fetching: false, appending: false, portalPending: false })).toMatchObject({
    request: 'retry',
    portal: 'ensure',
  });
  expect(
    plan({ op: 'refresh', name: 'home', stale: true, index: '9007199254740992' }),
  ).toMatchObject({ index: '9007199254740993', retain: false, scroll: true });
});
test('命令面板不接收草稿正文，IME 的 Next、确认和换行分别执行', () => {
  const commands = keyboardEvent({
    op: 'palette',
    draft: true,
    jump: false,
    playing: true,
    stage: true,
    live: false,
    paused: true,
    canNext: true,
    audioStream: false,
    audio: false,
    showDanmaku: true,
    showSubtitles: true,
    chat: false,
    danmaku: true,
    subtitles: false,
    timer: false,
    stopAt: null,
    queueCount: 2,
    plugins: true,
  });
  expect(commands).toContainEqual(
    expect.objectContaining({ run: 'player.timerEnd', params: 'end-of-queue' }),
  );
  expect(commands).toContainEqual(expect.objectContaining({ route: 'settings' }));
  expect(keyboardEvent({ op: 'ime', command: null, action: 'Next' })).toBe('Blur');
  expect(keyboardEvent({ op: 'ime', command: 'Action', action: 'Next' })).toBe('Submit');
  expect(keyboardEvent({ op: 'ime', command: 'Action', action: 'Newline' })).toBe('Newline');
  expect(
    keyboardEvent({
      op: 'imeConfig',
      field: 'tracks.lyrics',
      operation: 'paste',
      composer: false,
      modal: true,
      route: 'detail',
    }),
  ).toEqual({ action: 'Newline', multiline: true });
});
test('未登录、待写入和作者本人不复用上一行的关注动作', () => {
  const a = {
    signedIn: true,
    authKnown: true,
    owner: false,
    pending: false,
    collection: false,
    tab: '',
    order: '',
    mode: 'video',
  };
  const plan = socialControls(a);
  expect(plan.author.target).toBe('authorMid');
  expect(plan.room.target).toBe('uid');
  expect(plan.profile.target).toBe('mid');
  expect(plan.author.active.intent).toBe('unfollow');
  expect(plan.author.active.confirm).toBeTruthy();
  expect(plan.author.self).toBeNull();
  expect(socialControls({ ...a, signedIn: false }).profile.inactive.intent).toBe('login');
  expect(socialControls({ ...a, pending: true }).profile.active.intent).toBe('disabled');
});
test('草稿重入、删除原评论和离页清理使用同一份会话状态', () => {
  const run = createComposer();
  const address = {
    oid: '18446744073709551615',
    kind: 1,
    video: '',
    aid: '',
    root: '97',
    parent: '101',
  };
  const begin = { type: 'begin', address, grid: false } as const;
  const close = { type: 'close', save: true, text: true } as const;
  expect(run(begin)).toMatchObject({ restore: false });
  expect(run(begin)).toBeNull();
  expect(run({ type: 'send', pending: false, busy: false, text: true })).toMatchObject({
    submit: true,
    prefix: true,
  });
  expect(run(close)).toMatchObject({ keep: true });
  expect(run(begin)).toMatchObject({ restore: true });
  run(close);
  const changed = run({
    type: 'changed',
    remove: true,
    id: '97',
    focus: '',
    focusChild: false,
    threadChild: false,
    main: true,
    standalone: false,
  });
  expect(changed).toMatchObject({ drop: ['18446744073709551615:1:97:101'] });
  expect(run(begin)).toMatchObject({ restore: false });
  run(close);
  run({ type: 'leave' });
  expect(run(begin)).toMatchObject({ restore: false });
});
test('线路保留外部索引，锁定播放器不因暂停显示按钮', () => {
  const v = {
    type: 'visibility',
    visible: false,
    locked: true,
    paused: true,
    ended: false,
    drawer: false,
    live: false,
    error: false,
  } as const;
  expect(controlsEvent(v)).toBe(false);
  expect(controlsEvent({ ...v, locked: false })).toBe(true);
  expect(drawerEvent({ type: 'line', count: 3, current: 0 })).toHaveLength(3);
  expect(drawerEvent({ type: 'line', count: 0, current: null })).toEqual([]);
});
const watch: WatchInput = {
  now: '10000',
  discussion: false,
  query: {
    type: 'query',
    route: 'detail',
    oid: '',
    replyType: 1,
    commentId: '',
    commentType: 0,
    articleId: '',
    articleOid: '',
    articleType: 0,
    dynamicId: '',
    canonical: '',
    canonicalType: 1,
    video: 'BV1FIXTURE001',
    aid: '',
    detail: true,
    focus: '',
    focusRoot: '',
    standalone: false,
    thread: '',
    first: true,
    sort: '',
    routeSort: '',
    previous: '',
    loaded: false,
    cursor: false,
    show: true,
    interact: true,
  },
  signed: true,
  offline: false,
  hero: 'play',
  loading: false,
  hasContent: true,
  playing: true,
  positioned: true,
  started: false,
  pending: false,
  selected: '',
  tab: '',
  expanded: false,
  description: false,
  summaryClosed: false,
  summary: false,
  summaryFailed: false,
  unsupported: false,
  tagsFailed: false,
  staff: 0,
  preview: false,
  author: true,
  creator: true,
  own: false,
  pgc: false,
  season: false,
  seasonType: 0,
  followStatus: 0,
  following: false,
  optedIn: false,
  liked: false,
  coined: '0',
  saved: false,
  episode: '',
  part: null,
  hasPart: false,
  resume: null,
  queue: {
    parts: 0,
    chapters: 0,
    showChapters: true,
    episodes: 0,
    declared: '0',
    seasons: 0,
    sections: 0,
    preferred: null,
    current: null,
    items: 0,
    index: '-1',
    selected: '',
    mode: '',
    enabled: true,
    editing: false,
    auto: null,
    defaultAuto: false,
  },
  badges: false,
  related: true,
  subtitles: true,
  supplemented: false,
  relatedEmpty: true,
  relatedFailed: false,
  closed: false,
  commentFailed: false,
  moreFailed: false,
  cursor: false,
  end: true,
  dismissed: false,
  thread: false,
  error: { classroom: false, region: false, vip: false },
};
test('空队列没有负索引，选集、投币和追番菜单按当前快照生成', () => {
  const first = watchEvent(watch);
  expect(first.queue.downUntil).toBe(0);
  expect(first.controls.actions).toHaveLength(3);
  expect(first.controls.actions[1]?.click).toMatchObject({ kind: 'menu' });
  expect(first.controls.follow?.click).toMatchObject({ kind: 'follow', follow: true });
  const second = watchEvent({
    ...watch,
    coined: '2',
    pgc: true,
    season: true,
    seasonType: 1,
    optedIn: true,
    followStatus: 2,
    queue: { ...watch.queue, items: 3, episodes: 2 },
  });
  expect(second.controls.follow?.label).toBe('在看');
  expect(second.queue.active).toBe('season');
  expect(second.queue.downUntil).toBe(2);
  expect(second.controls.actions[1]?.click.kind).toBe('none');
  expect(second.controls.more.some((x) => x.label === '一键三连')).toBe(false);
});

import { Settings } from '../stores/settings';
import { watchFromFacts } from './playback/watch';

test('评论和播放共享设置投影，失败重放不跨入新的账号', () => {
  const prefs = new Settings();
  prefs.invalidate({
    showComments: true,
    showRelated: false,
    showCommentBadges: true,
    showVideoChapters: true,
    autoNext: false,
    autoPlayNext: true,
  });
  const facts = { ...watch, queue: { ...watch.queue, chapters: 3 } };
  const view = () => watchFromFacts(facts, prefs.reading());
  expect(view().tabs.map((t) => t.id)).toEqual(['comments', 'queue']);
  expect(view().discussion.badges).toBeTrue();
  expect(view().queue.auto).toBeFalse();
  expect(prefs.display().auto).toBeTrue();
  const id = prefs.stage(
    { kind: 'page', generation: 1, ticket: 2 },
    { showComments: false, showRelated: true, showVideoChapters: false, showCommentBadges: false },
  );
  prefs.next();
  expect(view().tabs.map((t) => t.id)).toEqual(['related']);
  expect(view().discussion.badges).toBeFalse();
  prefs.finish(id, null);
  expect(view().tabs.map((t) => t.id)).toEqual(['comments', 'queue']);
  expect(view().discussion.badges).toBeTrue();
  prefs.invalidate({ showComments: false, showRelated: false });
  expect(prefs.finish(id, { showComments: true })).toBeNull();
  expect(view().tabs).toEqual([]);
});
