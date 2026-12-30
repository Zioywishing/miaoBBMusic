import { areaStrip } from './live';
import { expect, test } from 'bun:test';
import { socialEvent as decide } from './index';

const big = '9876543210123456789';
const feed = { mode: 'draw', host: big, cursor: false };
const post = {
  kind: 'av',
  video: true,
  blocked: false,
  origin: false,
  deleted: false,
  typed: false,
  aid: true,
  article: false,
  liked: false,
  hasId: false,
  dynamic: false,
  videoId: false,
  videoComments: false,
};
const page = {
  type: 'posts',
  mode: 'draw',
  attempt: 1,
  rows: [post],
  more: true,
  fresh: true,
  rich: true,
};
const query = {
  type: 'query',
  route: 'detail',
  detail: true,
  video: 'BV1FIXTURE001',
  aid: '100001',
  oid: '',
  replyType: 0,
  canonical: '',
  canonicalType: 0,
  articleId: '',
  articleOid: '',
  articleType: 0,
  commentId: '',
  commentType: 0,
  dynamicId: '',
  focus: '900003',
  focusRoot: '900002',
  sort: '',
  previous: '',
  standalone: false,
  thread: '',
  first: true,
  routeSort: '',
  loaded: false,
  cursor: false,
  show: false,
  interact: true,
};

test('draw loads raw all pages and stops after five pages or at a repeated offset', () => {
  expect(decide({ type: 'feed', mode: 'draw' })).toMatchObject({ source: 'all', mode: 'draw' });
  for (let attempt = 1; attempt <= 5; attempt++) {
    expect(decide({ ...page, attempt })).toEqual({ selected: [], refill: attempt < 5, next: true });
  }
  for (const stop of [{ more: false }, { fresh: false }]) {
    expect(decide({ ...page, ...stop })).toEqual({ selected: [], refill: false, next: false });
  }
  expect(decide({ ...page, rows: [{ ...post, kind: 'draw', blocked: true }] })).toMatchObject({
    refill: false,
  });
});

test('feed categories preserve rich cards, origin visibility and comment targets', () => {
  const rows = [
    post,
    { ...post, kind: 'draw', article: true, typed: true },
    { ...post, kind: 'word' },
    { ...post, kind: 'forward', deleted: true },
    { ...post, kind: 'live', origin: true },
    { ...post, kind: 'pgc', aid: false },
  ];
  const selected = rows.map((r, i) => ({
    index: i,
    binding: {
      card: i === 0 ? 'video' : 'none',
      discussion: r.typed ? 'typedComments' : r.aid ? 'aidComments' : 'none',
    },
    visible: true,
    comments: r.typed ? 'typed' : r.aid ? 'video' : 'none',
    origin: r.deleted ? 'deleted' : r.origin ? 'show' : 'hide',
    article: r.article,
    like: true,
  }));
  expect(decide({ ...page, mode: 'all', rows })).toEqual({ selected, next: true, refill: false });
  expect(decide({ ...page, rows })).toEqual({
    selected: selected.slice(1, 3),
    next: true,
    refill: false,
  });
  expect(decide({ ...page, mode: 'video', rows })).toEqual({
    selected: selected.slice(0, 1),
    next: true,
    refill: false,
  });
  expect(
    decide({
      type: 'article',
      typed: true,
      aid: true,
      blocks: ['code', 'list', 'heading', 'image', 'divider', 'quote', 'paragraph'],
    }),
  ).toEqual({
    comments: 'typed',
    blocks: ['code', 'list', 'heading', 'image', 'divider', 'quote', 'text'],
  });
});

test('following keeps hosts, tabs and page-one buckets separate', () => {
  const from = { ...feed, loaded: true, stale: false };
  const to = { ...feed, mode: 'all' };
  expect(decide({ type: 'switch', from, to })).toEqual({
    save: big + ':draw',
    restore: big + ':all',
    animate: true,
    from: 'draw',
    to: 'all',
  });
  expect(decide({ type: 'switch', from: { ...from, cursor: true }, to })).toMatchObject({
    save: null,
  });
  expect(decide({ type: 'bucket', from, loading: true, failed: false })).toBeNull();
  expect(decide({ type: 'restore', to: { ...to, cursor: true } })).toBeNull();
  expect(decide({ type: 'restore', to: { ...to, host: '123' } })).toBe('123:all');
  expect(decide({ type: 'switch', from, to: { ...to, mode: 'other' } })).toBeNull();
});

test('creator rail is deduplicated live-first and joins pending requests', () => {
  const portal = { type: 'portal', signedIn: true, loading: false, loaded: true, refresh: false };
  expect(decide(portal)).toBe(false);
  expect(decide({ ...portal, refresh: true })).toBe(true);
  expect(decide({ ...portal, refresh: true, loading: true })).toBe(false);
  expect(decide({ ...portal, refresh: true, signedIn: false })).toBe(false);
  const live = { mid: big, live: true, blocked: false };
  expect(
    decide({
      type: 'creators',
      live: [live, { ...live, mid: '3', live: false }],
      items: [live, { ...live, mid: '3' }, { ...live, mid: '2', blocked: true }],
    }),
  ).toEqual({ live: [0], items: [1] });
});

test('profile reuse requires same MID, privacy and assignment controls are scoped', () => {
  const input = {
    type: 'space',
    mid: big,
    profile: big,
    tab: 'followings',
    skip: false,
    collection: false,
  };
  expect(decide(input)).toMatchObject({ profile: 'reuse', search: '搜索关注' });
  expect(decide({ ...input, profile: '9876543210123456790' })).toMatchObject({ profile: 'fetch' });
  expect(decide({ ...input, profile: '', skip: true })).toMatchObject({ profile: 'skip' });
  expect(decide({ ...input, tab: 'videos' })).toMatchObject({
    orders: [
      ['pubdate', '最新发布'],
      ['click', '最多播放'],
      ['stow', '最多收藏'],
    ],
  });
  const result = {
    type: 'spaceResult',
    tab: 'followings',
    self: false,
    account: true,
    hidden: false,
    limited: true,
    blocked: false,
    following: true,
    empty: false,
  };
  expect(decide(result)).toMatchObject({
    actions: true,
    assign: true,
    manage: false,
    content: 'users',
    limited: true,
  });
  expect(decide({ ...result, self: true })).toMatchObject({
    actions: false,
    assign: false,
    manage: true,
  });
  expect(decide({ ...result, hidden: true })).toMatchObject({
    content: 'hidden',
    limited: false,
    pager: false,
    next: false,
  });
  for (const tab of ['collections', 'favorites', 'coins', 'likes', 'followers', 'dynamics']) {
    expect(decide({ ...input, tab })).toMatchObject({ tab, search: null });
  }
});

test('signed group IDs survive ordering and exclusivity without floating point conversion', () => {
  const group = {
    type: 'groupRows',
    tags: ['-10', '0', '101', '9223372036854775807'],
    stored: ['101', '-10', '0'],
    selected: null,
    tag: '-10',
  };
  expect(decide(group)).toEqual({
    memberGroup: 0,
    save: null,
    rows: [
      { id: '-10', editable: false, active: true, toggle: ['101'] },
      { id: '0', editable: false, active: false, toggle: [] },
      { id: '101', editable: true, active: true, toggle: ['-10'] },
      {
        id: '9223372036854775807',
        editable: true,
        active: false,
        toggle: ['-10', '101', '9223372036854775807'],
      },
    ],
  });
  expect(decide({ ...group, selected: [] })).toMatchObject({ save: ['0'] });
  expect(decide({ ...group, selected: ['0', '-10', '-10'] })).toMatchObject({ save: ['-10'] });
  expect(decide({ type: 'groups', mid: '', tag: '0' })).toBe('members');
  expect(decide({ type: 'groups', mid: big, tag: '0' })).toBe('assignment');
});

test('comment plan preserves album oid, focus and independent dynamic ID', () => {
  const album = {
    ...query,
    detail: false,
    video: '',
    route: 'dynamic',
    dynamicId: '1111',
    articleId: '1111',
    oid: big,
    replyType: 11,
  };
  expect(decide(album)).toMatchObject({
    enabled: true,
    target: { oidStr: big, replyType: 11 },
    seek: '900002',
    read: { timeoutMs: 10000, retryMs: 300 },
  });
  expect(decide({ ...album, oid: '', replyType: 0 })).toMatchObject({
    target: { oidStr: '1111', replyType: 17 },
  });
  expect(decide({ ...album, articleId: '', dynamicId: '', oid: '' })).toMatchObject({
    enabled: false,
    target: null,
  });
  expect(decide({ ...query, standalone: true, thread: big })).toMatchObject({
    thread: true,
    seek: '',
  });
  expect(decide({ ...query, standalone: true, first: false })).toMatchObject({ seek: '' });
});

test('dynamic comments never pair a rejected article subject with an unrelated list ID', () => {
  const item = {
    ...query,
    route: 'dynamic',
    detail: false,
    video: '',
    oid: '',
    replyType: 0,
    articleOid: null,
    articleType: 17,
    commentId: '300011',
    commentType: 11,
  };
  expect(decide(item)).toMatchObject({ enabled: false, target: null });
  expect(decide({ ...item, articleOid: '', articleType: 0 })).toMatchObject({
    enabled: true,
    target: { oidStr: '300011', replyType: 11 },
  });
  expect(decide({ ...item, articleOid: big })).toMatchObject({
    target: { oidStr: big, replyType: 17 },
  });
  expect(decide({ ...item, oid: big, replyType: 11 })).toMatchObject({
    target: { oidStr: big, replyType: 11 },
  });
});

test('sort, pagination and hidden video comments obey focus and access gates', () => {
  expect(decide(query)).toMatchObject({ enabled: true, seek: '900002', sort: 'hot' });
  expect(decide({ ...query, interact: false })).toMatchObject({ enabled: false });
  expect(decide({ ...query, focusRoot: '', focus: '' })).toMatchObject({ enabled: false });
  expect(decide({ ...query, loaded: true, previous: 'hot', cursor: true })).toMatchObject({
    append: true,
    seek: '',
  });
  expect(
    decide({ ...query, sort: 'time', previous: 'hot', loaded: true, cursor: true }),
  ).toMatchObject({ append: false, cursor: false, changed: true, seek: '' });
  const lane = {
    type: 'page',
    route: 'dynamic',
    more: true,
    cursor: true,
    sorted: true,
    host: true,
    thread: false,
    pending: false,
    failed: false,
  };
  expect(decide(lane)).toBe('panel');
  for (const stop of [
    { sorted: false },
    { cursor: false },
    { pending: true },
    { failed: true },
    { more: false },
  ]) {
    expect(decide({ ...lane, ...stop })).toBe('none');
  }
  expect(decide({ ...lane, thread: true })).toBe('replies');
  expect(decide({ ...lane, route: 'comments' })).toBe('append');
});

test('supplement canonicalization never reopens a dismissed direct reply', () => {
  const focus = { ...query, type: 'focus', auto: true, dismissed: false, current: '' };
  const key = 'detail:BV1FIXTURE001:1:900002:900003';
  expect(decide(focus)).toMatchObject({
    key,
    auto: true,
    root: '900002',
    focus: '900003',
    page: 1,
    pageSize: 20,
  });
  expect(decide({ ...focus, current: key, canonical: '100001', canonicalType: 1 })).toBeNull();
  expect(decide({ ...focus, dismissed: true })).toBeNull();
  const result = {
    type: 'focused',
    root: '900002',
    target: '900003',
    replies: [big, '900003'],
    hasRoot: true,
    missing: false,
    failed: false,
    auto: true,
    fired: false,
    signedIn: true,
    editing: false,
  };
  expect(decide(result)).toEqual({ compose: true, thread: true, parent: '900003', index: 1 });
  for (const stop of [{ fired: true }, { signedIn: false }, { editing: true }]) {
    expect(decide({ ...result, ...stop })).toMatchObject({ compose: false, thread: true });
  }
  expect(decide({ ...result, hasRoot: false, replies: [] })).toEqual({
    error: '原评论已被删除或不可见',
    thread: false,
    compose: false,
  });
  expect(decide({ ...result, target: big })).toMatchObject({ parent: big, index: 0 });
});

test('thread overlap, repeated pages and pending requests', () => {
  const reply = { type: 'replies', append: true, loading: false, more: true, page: 1 };
  expect(decide(reply)).toMatchObject({
    page: 2,
    pageSize: 20,
    read: { timeoutMs: 10000, retryMs: 300 },
  });
  expect(decide({ ...reply, loading: true })).toBeNull();
  expect(decide({ ...reply, more: false })).toBeNull();
  const result = {
    type: 'replyPage',
    append: true,
    page: 2,
    previous: 1,
    existing: [big],
    incoming: [big, '9876543210123456790', '2', '2'],
  };
  expect(decide(result)).toEqual({ indices: [1, 2] });
  expect(decide({ ...result, page: 1 })).toMatchObject({ error: '未取得下一页回复' });
});

test('drafts, recents and publishing remain scoped to the addressed reply', () => {
  const draft = {
    type: 'draft',
    oid: big,
    kind: 11,
    root: '900002',
    parent: '900003',
    save: true,
    text: true,
  };
  expect(decide(draft)).toEqual({ keep: true, key: big + ':11:900002:900003' });
  expect(decide({ ...draft, save: false })).toMatchObject({ keep: false });
  expect(decide({ ...draft, type: 'send', pending: false, busy: false })).toEqual({
    submit: true,
    prefix: true,
  });
  expect(decide({ ...draft, type: 'send', pending: true })).toMatchObject({ submit: false });
  expect(decide({ type: 'recent', match: 2, size: 10 })).toEqual([0, 1, 3, 4, 5, 6, 7, 8, 9]);
  expect(decide({ type: 'emotes', pending: true, loaded: false })).toBe(false);
  expect(decide({ type: 'emotes', pending: false, loaded: false })).toBe(true);
  const posted = {
    type: 'posted',
    id: big,
    main: true,
    exists: false,
    root: '900002',
    focus: '900002',
    thread: '900002',
    loaded: true,
    inThread: false,
    inFocus: false,
    preview: false,
    standalone: false,
  };
  expect(decide(posted)).toEqual({
    main: false,
    focus: true,
    parent: true,
    thread: true,
    retry: false,
    reload: false,
    refresh: false,
    previewLimit: 2,
  });
  expect(decide({ ...posted, inThread: true, inFocus: true, preview: true })).toMatchObject({
    parent: false,
    thread: false,
    focus: false,
    retry: false,
  });
  expect(decide({ ...posted, loaded: false })).toMatchObject({ retry: true, thread: false });
  expect(decide({ ...posted, root: '' })).toMatchObject({
    main: true,
    parent: false,
    thread: false,
    focus: false,
  });
  expect(decide({ ...posted, id: '', standalone: true })).toMatchObject({
    reload: true,
    retry: false,
    main: false,
    thread: false,
  });
  expect(decide({ ...posted, id: '' })).toMatchObject({ refresh: true, retry: true });
});

test('unknown events fail closed', () => {
  expect(() => decide({ type: 'unregistered' })).toThrow();
  expect(() => decide(null)).toThrow();
});

test('live sources reuse categories and clear stale subarea filters', () => {
  const list = { type: 'liveList', room: false, cached: true, tab: 'popular', skip: false };
  expect(decide(list)).toMatchObject({ source: 'popular', areas: 'reuse' });
  expect(decide({ ...list, cached: false })).toMatchObject({ areas: 'fetch' });
  expect(decide({ ...list, room: true })).toEqual({ source: 'room', areas: 'skip', tabs: [] });
  expect(decide({ ...list, tab: 'followed' })).toEqual({
    source: 'followed',
    areas: 'skip',
    tabs: [
      { label: '热门直播', active: false, params: { tab: 'popular' } },
      {
        label: '我的关注',
        active: true,
        params: { tab: 'followed', parentAreaId: null, areaId: null },
      },
    ],
  });
  expect(
    decide({
      type: 'liveRows',
      blocked: [true, false, true, false],
    }),
  ).toEqual({ visible: [1, 3] });
  const input = { parent: big, area: '86', parents: [big], children: ['85', '86'] };
  expect(areaStrip(input)).toEqual({
    label: '全部',
    parent: 0,
    allParents: false,
    children: true,
    allChildren: false,
    child: 1,
  });
  expect(areaStrip({ ...input, parent: '', area: '' })).toEqual({
    label: '全部',
    parent: -1,
    allParents: true,
    children: false,
    allChildren: true,
    child: -1,
  });
  expect(areaStrip({ ...input, parent: '9007199254740992' })).toMatchObject({
    parent: -1,
    children: false,
    child: -1,
    allParents: false,
  });
  expect(decide({ type: 'liveRoom', live: false, follow: true })).toEqual({
    play: false,
    follow: true,
  });
});

test('chat reconnects only for the current online room, with bounded retries', () => {
  const chat = {
    type: 'liveChat',
    requested: true,
    room: big,
    active: big,
    live: true,
    refresh: false,
    fresh: false,
    finished: false,
    status: 'connected',
    offline: false,
  };
  const retrySeconds = [1, 2, 4, 8, 15];
  expect(decide(chat)).toEqual({ action: 'keep' });
  expect(decide({ ...chat, fresh: true })).toEqual({ action: 'keep' });
  expect(decide({ ...chat, room: '9876543210123456790' })).toEqual({
    action: 'start',
    retrySeconds,
  });
  expect(decide({ ...chat, offline: true })).toEqual({ action: 'suspend' });
  expect(decide({ ...chat, offline: true, active: '7' })).toEqual({ action: 'stop' });
  expect(decide({ ...chat, refresh: true })).toEqual({ action: 'reconnect', retrySeconds });
  expect(decide({ ...chat, finished: true, status: 'suspended' })).toEqual({
    action: 'reconnect',
    retrySeconds,
  });
  expect(decide({ ...chat, finished: true, status: 'disconnected' })).toEqual({ action: 'keep' });
  expect(decide({ ...chat, finished: true, status: 'error' })).toEqual({ action: 'keep' });
  expect(decide({ ...chat, finished: true })).toEqual({ action: 'error' });
  for (const leave of [{ live: false }, { room: '' }, { requested: false }])
    expect(decide({ ...chat, ...leave })).toEqual({ action: 'stop' });
});

test('live echo and posting are scoped, line selection is limited to offered choices', () => {
  for (const length of [1, 40])
    expect(decide({ type: 'livePost', room: big, length })).toMatchObject({ timeoutMs: 20000 });
  for (const length of [0, 41])
    expect(decide({ type: 'livePost', room: big, length })).toMatchObject({
      error: '请输入 1 至 40 个字的弹幕',
    });
  expect(decide({ type: 'liveEcho', room: big, active: big })).toBe(true);
  expect(decide({ type: 'liveEcho', room: big, active: '9876543210123456790' })).toBe(false);
  const line = {
    type: 'liveSelect',
    quality: false,
    value: 1,
    lines: 2,
    qualities: [150, 250, 10000],
  };
  expect(decide(line)).toBe(true);
  expect(decide({ ...line, value: 2 })).toBe(false);
  expect(decide({ ...line, quality: true, value: 250 })).toBe(true);
  expect(decide({ ...line, quality: true, value: 999 })).toBe(false);
});

test('a card and its comments share a subject but can open different surfaces', () => {
  const rows = [
    { ...post, hasId: true, dynamic: true, videoId: true, videoComments: true },
    { ...post, hasId: true, dynamic: true, videoId: true, videoComments: false },
    { ...post, kind: 'word', hasId: true, dynamic: true, typed: true },
    { ...post, kind: 'draw', typed: true, aid: false },
    { ...post, kind: 'draw', aid: false },
  ];
  expect(decide({ ...page, mode: 'all', rows })).toMatchObject({
    selected: [
      { binding: { card: 'video', discussion: 'videoComments' } },
      { binding: { card: 'video', discussion: 'dynamic' } },
      { binding: { card: 'dynamic', discussion: 'dynamic' } },
      { binding: { card: 'none', discussion: 'typedComments' } },
      { binding: { card: 'none', discussion: 'none' } },
    ],
  });
});

test('整张图文卡片接收非数字标识，评论入口仍按独立的评论对象绑定', () => {
  const rows = [
    { ...post, kind: 'draw', hasId: true, aid: false, typed: true },
    { ...post, kind: 'word', hasId: true, aid: false },
  ];
  expect(decide({ ...page, rows, mode: 'all' })).toMatchObject({
    selected: [
      { binding: { card: 'dynamic', discussion: 'typedComments' } },
      { binding: { card: 'dynamic', discussion: 'none' } },
    ],
  });
});
