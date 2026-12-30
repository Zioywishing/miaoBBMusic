import { describe, expect, test } from 'bun:test';
import { createLibrary } from './index';
import { FavoriteDrafts } from '../favorites/selection';
const event = createLibrary(new FavoriteDrafts());
import { activity, download, listSummary } from './activity';
import { confirmed, importPlan, selection, summary, validate } from '../favorites/selection';
import { daySelection, folderPolicy, local, request, resources } from './policy';

const huge = '18446744073709551615';
const own = { ownership: 'created', id: huge };
const sub = { ownership: 'collected', id: '2' };
const cloud = { tab: 'cloud' };
const publicFolder = { ...cloud, folderId: huge, readOnly: true };
describe('请求及权限', () => {
  test('允许匿名打开公开夹和日历，订阅夹要登录', () => {
    expect(request('favorites', publicFolder, 'anonymous')).toMatchObject({
      kind: 'folders',
      show: true,
      list: false,
    });
    expect(request('favorites', { ...publicFolder, subscribed: true }, 'anonymous').kind).toBe(
      'gate',
    );
    expect(request('favorites', { tab: 'timeline' }, null).kind).toBe('timeline');
    for (const name of ['later', 'history', 'messages', 'favorites']) {
      expect(request(name, cloud, null).kind).toBe('snapshot');
      expect(request(name, cloud, 'anonymous').kind).toBe('gate');
    }
    expect(
      request('favorites', { ...cloud, _keepFolders: true, folderId: huge }, 'authenticated'),
    ).toMatchObject({ list: false, show: true });
    expect(request('favorites', { ...cloud, pick: 'BV' }, 'authenticated')).toMatchObject({
      list: true,
      show: false,
      picker: true,
    });
  });
  test('自建、默认、订阅、整理', () => {
    expect(folderPolicy({}, own)).toMatchObject({ mode: 'edit', rename: true });
    expect(folderPolicy({}, { ...own, isDefault: true })).toMatchObject({
      mode: 'edit',
      rename: false,
    });
    expect(folderPolicy({}, sub)).toMatchObject({ mode: 'unsubscribe', readOnly: true });
    expect(folderPolicy({ pick: 'BV' }, sub).mode).toBe('skip');
    expect(folderPolicy({ pick: 'BV' }, { ...own, favState: false }).mode).toBe('pick');
    expect(folderPolicy({ srcFolderId: huge }, own).mode).toBe('skip');
    expect(folderPolicy({ srcFolderId: '3' }, own).mode).toBe('transfer');
    expect(resources(publicFolder, true, false, 2)).toMatchObject({
      writable: false,
      subscription: 'subscribe',
      importable: true,
    });
    expect(resources(publicFolder, true, true, 2).subscription).toBe('unsubscribe');
    expect(resources(publicFolder, false, false, 0).subscription).toBe('none');
    expect(
      event({
        op: 'resourceItems',
        writable: true,
        items: [{ aid: true, invalid: true, hasBvid: true, hasVideo: true, shortTitle: null }],
      }),
    ).toEqual([{ open: false, organize: false, remove: true }]);
  });
  test('本地与时间表选择受缓存范围约束', () => {
    expect(event({ op: 'folder', requested: null, first: 1, root: 0 })).toBe(1);
    expect(event({ op: 'folder', requested: 0, first: 1, root: null })).toBe(0);
    expect(local('favorites', {}, {}, false, false, true)).toMatchObject({
      apply: true,
      reset: true,
    });
    expect(local('favorites', { pick: 'BV' }, {}, false, false, true).apply).toBe(false);
    expect(
      local('favorites', { timelineType: '4' }, { tab: 'timeline' }, false, true, false).apply,
    ).toBe(false);
    expect(local('history', cloud, {}, true, false, false).apply).toBe(false);
    expect(local('later', {}, {}, true, false, false).apply).toBe(true);
    expect(local('downloads', {}, {}, true, false, false).apply).toBe(true);
  });
  test('云历史与搜索页保留业务类型，重复游标结束', () => {
    expect(request('history', cloud, 'authenticated').kind).toBe('cursor');
    expect(
      request('history', { ...cloud, query: ' 猫 ', business: 'pgc' }, 'authenticated'),
    ).toMatchObject({ kind: 'search', keyword: '猫', business: 'pgc' });
    const base = { op: 'next', kind: 'cursor', p: {}, changed: false, more: true } as const;
    expect(event(base)).toBeNull();
    expect(event({ ...base, changed: true })).toBe('cursor');
    expect(event({ ...base, kind: 'search', p: { page: '9007199254740993' } })).toBe(
      '9007199254740994',
    );
    expect(event({ ...base, kind: 'followed', p: { page: huge } })).toBeNull();
    expect(event({ ...base, kind: 'folders', more: false })).toBeNull();
    expect(
      request('favorites', { tab: 'pgc', followType: '2', followStatus: '3' }, 'authenticated'),
    ).toMatchObject({ kind: 'followed', followType: '2', followStatus: '3' });
  });
});
describe('收藏选择和导入', () => {
  test('草稿切换、撤销和提交', () => {
    const draft = new FavoriteDrafts();
    draft.enter('BV');
    const rows = [
      { scope: 'local', id: 'root', active: false },
      { scope: 'cloud', id: huge, active: true },
    ];
    const edit = draft.view('BV', rows, false, false).choices.map((c) => c.patch!.favoriteEdit);
    for (const e of edit) expect(draft.edit('BV', e)).toBe(true);
    expect(draft.edit('BV', edit[0]!)).toBe(false);
    const result = draft.view('BV', rows, false, false);
    expect(result.choices[0]).toMatchObject({
      checked: true,
      patch: { favoriteEdit: { scope: 'local', id: 'root', next: null } },
    });
    expect(result.submit).toMatchObject({ addNodeIds: ['root'], delFolderIds: [huge] });
    expect(draft.view('BV', rows, true, false)).toMatchObject({ cancel: false, submit: null });
    expect(draft.view('BV', [], false, true)).toMatchObject({ cancel: true, submit: null });
    expect(draft.view('BV', [], false, false, false).submit).toBeNull();
    expect(draft.view('old', rows, false, false).choices[0]!.patch).toBeNull();
    expect(draft.view('BV', [], false, false).submit).toEqual(result.submit);
    expect(draft.edit('BV', result.choices[0]!.patch!.favoriteEdit)).toBe(true);
    expect(draft.view('BV', rows, false, false).choices[0]!.checked).toBe(false);
  });
  test('提交前合并同义 ID 和校验两端冲突', () => {
    const base = { videoId: 'BV', addNodeIds: ['x', 'x'], removeNodeIds: ['a'] };
    expect(validate({ ...base, addFolderIds: ['009', '9', huge, '10'] })).toEqual({
      video: 'BV',
      local: [
        { id: 'x', checked: true },
        { id: 'a', checked: false },
      ],
      cloud: ['9', '10', huge].map((id) => ({ id, checked: true })),
    });
    for (const invalid of [
      { addFolderIds: ['9'], delFolderIds: ['09'] },
      { removeNodeIds: ['x'] },
      { addFolderIds: ['18446744073709551616'] },
      { addFolderIds: null },
      { addNodeIds: [' '] },
    ])
      expect(validate({ ...base, ...invalid }).error).toBeTruthy();
  });
  test('重试仅更改未完成项，不误认另一方向的回执', () => {
    const targets = [
      { id: '1', checked: true },
      { id: huge, checked: false },
      { id: '3', checked: true },
    ];
    const result = selection('cloud', targets, [
      { ...own, current: true },
      { ...own, current: true },
      { ...sub, current: false },
    ]);
    expect(result).toMatchObject({ writes: [targets[1]], unchanged: 1, failed: 1 });
    expect(confirmed(result.writes, [huge], [])).toBe(0);
    expect(confirmed(result.writes, [], [huge, huge])).toBe(1);
    expect(summary([])).toEqual({ message: '收藏未更改', failed: false });
    expect(
      summary([{ scope: 'local', receipt: { saved: 1, unchanged: 2, failed: 1, error: '失败' } }]),
    ).toEqual({
      message: '本地收藏已保存 1 项，已有 2 项符合选择，保存失败 1 项（失败）',
      failed: true,
    });
  });
  test('导入读取未筛选的20项分页，遇空页停止，50页截断', () => {
    const items = [
      { id: 'x', invalid: true },
      { id: 'x' },
      { id: 'x' },
      { id: 'y', duplicate: true },
      { id: '' },
    ];
    expect(importPlan(0, true, [], '', '').error).toBeTruthy();
    expect(importPlan(1, true, items, '', '本地')).toEqual({
      create: true,
      keep: [1],
      truncated: false,
      next: { page: 2, pageSize: 20, order: 'mtime' },
    });
    expect(importPlan(50, true, items, 'root', '')).toMatchObject({
      truncated: true,
      next: null,
      create: false,
    });
    expect(importPlan(4, true, [], 'root', '').next).toBeNull();
  });
});
describe('观看与离线', () => {
  test('媒体身份与续播阈值使用精确数值', () => {
    const rows = activity('cursor', {}, [
      { kid: 'live_' + huge },
      { kid: 'article_9' },
      { epId: huge },
      { business: 'pgc', seasonId: '123' },
      { invalid: true },
      { videoId: 'BV', positionMs: '5000' },
      { videoId: 'BV', positionMs: '5001' },
      { videoId: 'BV', durationMs: '30000', progressMs: '20000' },
      { videoId: 'BV', positionMs: huge },
    ]);
    expect(rows.map((i) => i.target)).toMatchObject([
      { type: 'live', room: huge },
      { type: 'article' },
      { video: 'ep' + huge },
      { video: 'ss123' },
      { type: 'none' },
      { start: '0' },
      { start: '5001' },
      { start: '0' },
      { start: huge },
    ]);
    expect(rows.every((i) => i.remove === 'cloud')).toBe(true);
  });
  test('本地搜索不改云端搜索顺序，时间戳统一量纲', () => {
    const items = [
      { authorName: 'abc', watchedAt: '1700000000' },
      { title: '猫', watchedAt: '1700000000000' },
    ];
    const rows = activity('history', { query: 'ABC' }, items);
    expect(rows.map((i) => i.visible)).toEqual([true, false]);
    expect(rows[0]?.order).toBe(rows[1]?.order);
    expect(activity('search', { query: 'abc' }, items).map((i) => [i.visible, i.order])).toEqual([
      [true, '0'],
      [true, '0'],
    ]);
  });
  test('稍后再看未看筛选只看原始 watched 字段', () => {
    expect(
      activity('later', { filter: 'unwatched' }, [{ watched: true }, { finished: true }]).map(
        (i) => i.visible,
      ),
    ).toEqual([false, true]);
    expect(listSummary('later', {}, 2, 1, false)).toMatchObject({
      clearViewed: true,
      clearAll: true,
    });
    expect(listSummary('later', {}, 0, 0, false)).toMatchObject({
      clearViewed: false,
      clearAll: false,
    });
  });
  test('七日范围两端及延播回到季度', () => {
    for (const [today, start] of [
      [0, 0],
      [6, 3],
      [12, 6],
    ] as const) {
      const days = Array.from({ length: 13 }, (_, i) => ({
        date: String(i),
        isToday: i === today,
      }));
      expect(daySelection(days, null)).toEqual({ index: today, start, end: start + 7 });
      expect(daySelection(days, '2').index).toBe(2);
    }
    const ep = { epId: huge, seasonId: '9', published: true, pubTs: huge };
    expect(event({ op: 'episodes', items: [ep, { ...ep, delayed: true }] })).toEqual([
      { id: 'ep' + huge, order: huge, published: true, state: '已更新' },
      { id: 'ss9', order: huge, published: false, state: '本周停更' },
    ]);
  });
  test('下载操作和轮询独立于当前标签', () => {
    expect(download('completed', 'downloading')).toMatchObject({
      visible: false,
      running: true,
      operation: 'pause',
    });
    expect(download('active', 'completed')).toMatchObject({
      visible: false,
      operation: 'play',
      remove: 'delete',
    });
    expect(download('all', 'failed')).toMatchObject({ operation: 'retry', remove: 'cancel' });
    expect(download('all', 'paused').operation).toBe('resume');
    expect(listSummary('downloads', {}, 1, 0, true).refresh).toBe(1500);
    expect(listSummary('downloads', {}, 1, 1, false).refresh).toBeNull();
  });
});

test('首次绘制和实际请求使用一致的登录门槛', () => {
  for (const [name, p] of [
    ['favorites', publicFolder],
    ['history', publicFolder],
    ['later', {}],
    ['favorites', { tab: 'timeline' }],
    ['messages', {}],
  ] as const) {
    const access = event({ op: 'access', name, p, status: 'anonymous' });
    expect(access).toMatchObject({ gate: request(name, p, 'anonymous').kind === 'gate' });
  }
  expect(
    event({ op: 'access', name: 'history', p: publicFolder, status: 'anonymous' }),
  ).toMatchObject({ gate: true });
});

test('本地选择通过列条件执行，稳定排序保留第二关键字', () => {
  expect(local('history', {}, { query: ' MiXeD ' }, true, false, false)).toMatchObject({
    predicate: { op: 'contains', keys: ['title', 'authorName', 'videoId'], term: 'mixed' },
  });
  expect(local('downloads', {}, { tab: 'completed' }, true, false, false)).toMatchObject({
    predicate: { op: 'include', key: 'status', value: 'completed' },
  });
  expect(local('later', {}, { pending: true }, true, false, false)).toMatchObject({
    predicate: { op: 'exclude', key: 'watched', value: true },
  });
  expect(event({ op: 'folderOrder', query: ' Test ', sort: 'author' })).toEqual({
    term: 'test',
    columns: ['author', 'title'],
    descending: false,
  });
  expect(event({ op: 'folderOrder', query: '', sort: 'duration' })).toMatchObject({
    columns: ['duration'],
    descending: true,
  });
});
