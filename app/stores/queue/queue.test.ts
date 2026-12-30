import { expect, test } from 'bun:test';
import { QueueController, createQueueEvent } from './index';
import { Settings } from '../settings';
const queueEvent = createQueueEvent(new Settings());
import { List, item, type Fields, type Item } from './list';

type Input = Parameters<typeof queueEvent>[0];
const row = (i: number, partId = '1000'): Item => ({
  videoId: 'BV' + i,
  partId,
  title: '曲目 ' + i,
  authorName: '音乐现场',
  authorId: '10001',
  coverId: 'q' + i,
  durationMs: 60000,
});
const ending = { type: 'end', position: 60000, live: false, pending: false } as const;
const detail = {
  parts: [
    { id: '1000', durationMs: 21000 },
    { id: '1001', durationMs: 24000 },
  ],
  episodes: [
    row(1),
    { epId: '99', isPgc: true, videoId: 'BV200', partId: '2500', title: '下一集' },
  ],
};
const context = {
  type: 'context' as const,
  videoId: 'BV1',
  partId: '1000',
  detail,
  related: [{ bvid: 'BV1' }, { bvid: 'BV3' }],
  showRelated: true,
  chapters: [],
};
function fixture(settings: Fields = {}) {
  const preferences = new Settings();
  const q = new QueueController(preferences);
  const run = (e: Input) => {
    const result = q.event(e);
    if ('invalid' in result) throw new Error(result.invalid);
    // Serialize the production DTO before the next event can mutate its source.
    return JSON.parse(JSON.stringify(result)) as typeof result;
  };
  const action = (name: string, payload: Fields = {}, position = 0) =>
    run({ type: 'action', method: 'queue.' + name, payload, position });
  const begin = (entry: Item | null, position = 0) => run({ type: 'begin', entry, position });
  const enqueue = (items: Fields[], play = false) => run({ type: 'enqueue', items, play });
  const settingsReply = (
    value: Fields | null,
    source: 'load' | 'refresh' | 'update' = 'refresh',
  ) => {
    if (source !== 'update') return run({ type: 'settings', value, source });
    const work = preferences.next();
    if (!work) throw new Error('unexpected write completion');
    const completed = preferences.finish(work.id, value);
    if (!completed) throw new Error('lost write completion');
    return run({ type: 'projectSettings', patch: completed.patch, failed: !value });
  };
  expect(run({ type: 'init' }).effects.store).toEqual([{ op: 'load' }]);
  const loaded = settingsReply({ enablePlayQueue: true, ...settings }, 'load');
  return { run, action, begin, enqueue, settingsReply, loaded };
}

test('VM entry returns a serializable initial projection', () => {
  expect(queueEvent({ type: 'init' })).toMatchObject({
    controller: { items: [], queue: { currentIndex: -1 } },
    effects: { store: [{ op: 'load' }] },
  });
});

test('list modes and insert-next follow the cursor through edits', () => {
  const list = new List();
  expect(list.step('order', true)).toBeNull();
  list.insertNext(row(1));
  list.insertNext(row(2));
  expect(list.current).toBeNull();
  expect(list.step('order', true)).toBe(0);
  expect(list.step('order', false)).toBeNull();
  list.current = 0;
  list.upsert(row(3));
  list.upsert(row(4));
  list.move(0, 2);
  expect(list.current).toBe(2);
  list.insertNext(item({ videoId: 'BV1', title: '重新录制' })!);
  expect(list.current).toBe(1);
  expect(list.items[1]?.videoId).toBe('BV2');
  expect(list.items[2]).toMatchObject({ partId: '1000', title: '重新录制', authorId: '10001' });
  list.move(3, 0);
  expect(list.current).toBe(2);
  list.remove(0);
  expect(list.current).toBe(1);
  for (let i = 0; i < 32; i++) {
    expect([0, 2]).toContain(list.step('shuffle', true)!);
    expect([0, 2]).toContain(list.step('shuffle', false)!);
  }
  list.remove(2);
  expect(list.step('order', true)).toBeNull();
  expect(list.step('loop', true)).toBe(0);
  list.current = 0;
  expect(list.step('single', false)).toBe(1);
  list.remove(0);
  expect(list.step('shuffle', true)).toBe(0);
  list.remove(0);
  expect(list.current).toBeNull();
});

test('no queue still permits context, single repeat and lazy play-all', () => {
  const { run, begin, enqueue, action } = fixture({
    enablePlayQueue: false,
    restoreQueueOnLaunch: true,
    autoNext: true,
  });
  expect(begin(row(1)).changes).toEqual([]);
  expect(enqueue([row(2)]).view.current).toBeNull();
  expect(() => action('insertNext', row(2))).toThrow('已关闭');
  expect(action('mode').view.mode).toBe('single');
  expect(run(ending).effects.play?.entry).toEqual(row(1));
  expect(action('mode').view.mode).toBe('order');
  begin(row(1));
  run(context);
  const next = run(ending);
  expect(next.effects.play?.entry.partId).toBe('1001');
  expect(next.changes).toEqual([]);
  begin(next.effects.play!.entry);
  expect(run(ending).countdown?.target.videoId).toBe('ep99');
  expect(action('confirmAutoNext').effects.play?.entry.videoId).toBe('ep99');
  const batch = enqueue([{ videoId: 'BV4' }, row(5)], true);
  expect(batch.lookup?.videoId).toBe('BV4');
  expect(batch.changes).toEqual([]);
  expect(begin(null).view.canNext).toBe(false);
  expect(run({ ...ending, live: true }).effects.play).toBeUndefined();
});

test('manual next advances in single mode and suppresses duplicate completion', () => {
  const { run, begin, enqueue, action } = fixture();
  enqueue([row(1), row(2)]);
  begin(row(1));
  expect(run(ending).countdown).toBeNull();
  expect(action('mode').view.mode).toBe('loop');
  expect(action('prev').effects.play?.entry).toEqual(row(2));
  begin(row(2));
  expect(action('mode').view.mode).toBe('single');
  expect(run(ending).effects.play).toEqual({ entry: row(2), start: 0 });
  expect(run(ending).effects.play).toBeUndefined();
  run({ type: 'replay' });
  expect(action('next').effects.play?.entry).toEqual(row(1));
  expect(action('mode').view.mode).toBe('shuffle');
  expect(action('mode').view.mode).toBe('order');
});

test('explicit rows precede parts, episodes and filtered related entries', () => {
  const { run, begin, action, enqueue } = fixture({ autoPlayNext: true });
  enqueue([row(1), row(2)]);
  begin(row(1));
  run(context);
  expect(action('next').effects.play?.entry.videoId).toBe('BV2');
  begin(row(2));
  expect(run(context).view.canNext).toBe(false);
  action('clear');
  begin(row(1, '1001'));
  const last = { ...context, partId: '1001', detail: { ...detail, episodes: [] } };
  expect(run({ ...last, showRelated: false }).view.canNext).toBe(false);
  expect(action('prev').effects.play?.entry.partId).toBe('1000');
  begin(row(1));
  expect(action('next').effects.play?.entry.partId).toBe('1001');
  begin(row(1, '1001'));
  run(last);
  expect(run(ending).countdown?.target.videoId).toBe('BV3');
});

test('stale countdown cannot trigger a play after edits, seek, settings or switch', () => {
  for (const op of [
    'cancelAutoNext',
    'rewind',
    'mode',
    'autoNext',
    'remove',
    'switch',
    'clear',
    'refresh',
  ]) {
    const { run, begin, enqueue, action, settingsReply } = fixture({ autoNext: true });
    enqueue([row(1), row(2)]);
    begin(row(1));
    const countdown = run(ending).countdown!;
    expect(countdown.seconds).toBe(3);
    if (op === 'rewind') run({ type: 'rewind' });
    else if (op === 'switch') begin(row(3));
    else if (op === 'refresh') settingsReply({ enablePlayQueue: true, autoNext: false });
    else action(op, { index: 1 });
    expect(run({ type: 'elapsed', id: countdown.id }).effects.play).toBeUndefined();
  }
  const { run, begin, enqueue } = fixture({ autoNext: true });
  enqueue([row(1), row(2)]);
  begin(row(1));
  const id = run(ending).countdown!.id;
  expect(run({ type: 'elapsed', id }).effects.play?.entry).toEqual(row(2));
  expect(run({ type: 'elapsed', id }).effects.play).toBeUndefined();
});

test('lookup is lazy, exact CID supersedes it and delayed responses are isolated', () => {
  const { enqueue, action, run } = fixture();
  const tiles = Array.from({ length: 110 }, (_, i) => ({ videoId: 'BV' + i }));
  expect(enqueue(tiles).lookup).toBeNull();
  const lookup = action('current').lookup!;
  expect(lookup).toMatchObject({ videoId: 'BV0', timeoutMs: 15000 });
  const cid = '18446744073709551615';
  const update = enqueue([row(0, cid), row(0, '2')]);
  expect(update.controller.items?.slice(0, 2).map((v) => v.partId)).toEqual([cid, '']);
  expect(update.effects.play?.entry.partId).toBe(cid);
  expect(update.lookup).toBeNull();
  expect(
    run({ type: 'detail', id: lookup.id, detail, timeout: false }).effects.play,
  ).toBeUndefined();
  const second = action('next').lookup!;
  expect(run({ type: 'detail', id: second.id, detail: null, timeout: true }).effects.error).toEqual(
    { message: '获取视频详情超时', index: 1 },
  );
  expect(action('play', { index: 1 }).lookup).not.toBeNull();
  expect(action('insertNext', row(1)).effects.play?.entry.partId).toBe('1000');
  const missing = enqueue([{ videoId: 'ss1' }], true).lookup!;
  const resolved = run({
    type: 'detail',
    id: missing.id,
    detail: { ...detail, epId: '216794' },
    timeout: false,
  });
  expect(resolved.effects.play?.entry.videoId).toBe('ep216794');
});

test('M01 queue revision survives JSON and invalidates ABA selections at the mutation', () => {
  const { action, enqueue, run, loaded } = fixture();
  const partId = '18446744073709551615';
  const initial = enqueue([row(1, partId), row(2)]);
  const { revision } = initial.controller.queue;
  expect(revision).toMatch(/^[1-9][0-9]*$/);
  expect(BigInt(revision)).toBeGreaterThan(BigInt(loaded.controller.queue.revision));
  const selection = { index: 0, videoId: 'BV1', partId, revision };
  const unchanged = run({ type: 'progress', items: [] }).controller;
  expect(unchanged.queue.revision).toBe(revision);
  expect(unchanged.items).toBeUndefined();
  expect(action('save').controller.queue.revision).toBe(revision);
  const moved = action('down', selection).controller;
  const restored = action('up', { index: 1 }).controller;
  expect(restored.items).toEqual(initial.controller.items);
  expect(restored.queue.currentIndex).toBe(initial.controller.queue.currentIndex);
  expect(BigInt(restored.queue.revision)).toBeGreaterThan(BigInt(moved.queue.revision));
  expect(() => action('play', selection)).toThrow('已更新');
  const fresh = { ...selection, revision: restored.queue.revision };
  for (const patch of [
    { videoId: 'BV2' },
    { partId: '18446744073709551614' },
    { revision: Number(fresh.revision) },
    { revision: null },
  ])
    expect(() => action('play', { ...fresh, ...patch })).toThrow('已更新');
  const valid = action('play', fresh);
  expect(valid.effects.play?.entry.partId).toBe(partId);
  expect(() => action('play', fresh)).toThrow('已更新');
});

test('M01 cursor, mode, hidden rows, clear and restore advance the queue revision', () => {
  const { action, enqueue, settingsReply } = fixture();
  const items = Array.from({ length: 102 }, (_, i) => row(i));
  const initial = enqueue(items).controller;
  const moved = action('move', { index: 101, to: 100 }).controller;
  expect(moved.items).toEqual(initial.items);
  expect(() =>
    action('play', { ...items[101], index: 100, revision: moved.queue.revision }),
  ).toThrow('已更新');
  const selected = action('play', { index: 1 }).controller;
  const mode = action('mode', { mode: 'shuffle' }).controller;
  const cleared = action('clear').controller;
  const disabled = settingsReply({ enablePlayQueue: false }).controller;
  const changes = [initial, moved, selected, mode, cleared, disabled];
  expect(new Set(changes.map((c) => c.queue.revision)).size).toBe(changes.length);
  const restore = fixture({ restoreQueueOnLaunch: true });
  const restored = restore.run({ type: 'restored', items, currentIndex: -1, playMode: 'loop' });
  expect(restored.controller.queue.revision).not.toBe(restore.loaded.controller.queue.revision);
  expect(restored.effects.play).toBeUndefined();
});

test('queue changes are deltas, MBX validates scoped select after a reorder', () => {
  const { action, enqueue, begin, run } = fixture();
  const first = enqueue([row(1), row(2), row(1, '1001'), row(1)], true);
  expect(first.changes).toHaveLength(1);
  expect(first.controller.items).toHaveLength(3);
  expect(JSON.stringify(first.controller)).not.toContain('cover');
  begin(row(1));
  const move = action('move', { index: 0, to: 1 });
  expect(move.changes).toEqual([{ op: 'move', from: 0, to: 1 }]);
  expect(move.controller.queue.currentIndex).toBe(1);
  expect(() => action('play', { index: 0, videoId: 'BV1', partId: '1000' })).toThrow('已更新');
  expect(() => action('play', { index: 2, videoId: 'BV1', partId: '1000' })).toThrow('已更新');
  const chapters = Array.from({ length: 70 }, () => ({
    title: '🎧'.repeat(200),
    fromMs: 0,
    toMs: 1000,
  }));
  expect(run({ ...context, partId: '1001', chapters }).controller.chapters).toHaveLength(0);
  const controller = run({ ...context, chapters }).controller;
  expect(controller.chapters).toHaveLength(64);
  expect(Array.from(controller.chapters[0]!.title)).toHaveLength(160);
  expect(controller.items?.[1]?.durationMs).toBe(21000);
  expect(run({ ...context, chapters: chapters.slice(0, 2) }).controller.items).toBeUndefined();
  expect(action('remove', { index: 1 }).view.playing?.videoId).toBe('BV1');
  expect(action('clear').view.playing?.videoId).toBe('BV1');
});

test('restore is dormant, capped and cannot replace an early edit', () => {
  const { run, loaded, action, begin, settingsReply } = fixture({ restoreQueueOnLaunch: true });
  expect(loaded.effects.store).toEqual([{ op: 'restore' }, { op: 'progress' }]);
  const saved = {
    type: 'restored' as const,
    items: Array.from({ length: 111 }, (_, i) => row(i)),
    currentIndex: -1,
    playMode: 'loop',
  };
  const restored = run(saved);
  expect(restored.controller.items).toHaveLength(100);
  expect(restored.view).toMatchObject({ mode: 'loop', current: null, dormant: 0 });
  expect(restored.effects.play).toBeUndefined();
  expect(restored.save).toBeNull();
  expect(settingsReply({ enablePlayQueue: true, restoreQueueOnLaunch: true }).view.mode).toBe(
    'loop',
  );
  expect(action('current').effects.play?.entry).toEqual(row(0));
  expect(begin(row(0)).view.dormant).toBeNull();
  expect(action('close').view.dormant).toBe(0);
  expect(begin(null).view.dormant).toBeNull();
  action('clear');
  expect(run(saved).changes).toEqual([]);
});

test('only current 500ms save may write and a clear cannot be undone by a delayed save', () => {
  const { enqueue, run, action, settingsReply } = fixture({ restoreQueueOnLaunch: true });
  const rows = Array.from({ length: 111 }, (_, i) => row(i));
  const batch = enqueue(rows);
  expect(batch.changes).toHaveLength(111);
  expect(batch.controller.items).toHaveLength(100);
  const first = batch.save!;
  expect(first.delayMs).toBe(500);
  const second = action('play', { index: 110 }).save!;
  expect(run({ type: 'save', id: first.id }).effects.store).toEqual([]);
  const save = run({ type: 'save', id: second.id }).effects.store[0]!;
  if (save.op !== 'save') throw Error('missing save');
  expect(save.state.items).toHaveLength(100);
  expect(save.state.currentIndex).toBe(99);
  const clear = action('clear').save!;
  expect(run({ type: 'save', id: clear.id }).effects.store).toEqual([{ op: 'clear' }]);
  expect(run({ type: 'save', id: second.id }).effects.store).toEqual([]);
  enqueue(rows);
  expect(action('restore', { enabled: false }).effects.store).toEqual([
    { op: 'update', patch: { restoreQueueOnLaunch: false } },
  ]);
  settingsReply({ enablePlayQueue: true, restoreQueueOnLaunch: false }, 'update');
  expect(run({ type: 'flush', position: 0 }).effects.store).toEqual([]);
  expect(settingsReply({ enablePlayQueue: false }).controller.items).toEqual([]);
});

test('failed settings roll back the acknowledged patch while preserving later intent', () => {
  const { action, settingsReply } = fixture();
  action('mode', { mode: 'loop' });
  expect(action('autoNext').effects.store).toEqual([
    { op: 'update', patch: { autoPlayNext: true, autoNext: true } },
  ]);
  const failed = settingsReply(null, 'update');
  expect(failed.view).toMatchObject({ auto: true, mode: 'order', updating: true });
  expect(failed.effects.error?.patch).toEqual({ playMode: 'loop' });
  expect(settingsReply({ autoNext: true, enablePlayQueue: true }, 'update').view.updating).toBe(
    false,
  );
});

test('history chooses the correct part and finished rows never resume', () => {
  const { run, begin, enqueue, action } = fixture();
  const history = {
    type: 'progress' as const,
    items: [{ videoId: 'BV1', partId: '1001', durationMs: 24000, positionMs: 12400 }],
  };
  run(history);
  const lookup = enqueue([{ videoId: 'BV1' }], true).lookup!;
  const resolved = run({ type: 'detail', id: lookup.id, detail, timeout: false }).effects.play!;
  expect(resolved).toMatchObject({ entry: { partId: '1001' }, start: 12400 });
  begin(resolved.entry);
  expect(begin(row(2), 18000).effects.store[0]).toMatchObject({ op: 'history', position: 18000 });
  begin(resolved.entry);
  run(ending);
  run(history);
  expect(begin(row(2), 24000).effects.store.some((v) => v.op === 'history')).toBe(false);
  expect(action('prev').effects.play?.start).toBe(0);
});

test('AB range ordering, step, jump and imported bookmarks are scoped by session and CID', () => {
  const { run, action, begin } = fixture();
  const session = begin(row(1)).view.session;
  action('loopB', { session }, 2000);
  expect(action('loopA', { session }, 5000).effects.range).toEqual({
    a: 2000,
    b: 5000,
    jump: false,
  });
  expect(action('nudgeA', { deltaMs: 500 }).effects.range?.a).toBe(2500);
  expect(run(ending).effects.loop).toBe(true);
  expect(action('bookmarkSave', { label: ' 练习 ' }).effects.store[0]).toMatchObject({
    method: 'save',
    payload: { label: '练习', videoId: 'BV1', partId: '1000' },
  });
  expect(() => action('bookmarkSave')).toThrow('正在更新');
  const items = Array.from({ length: 52 }, (_, i) => ({
    id: String(i),
    videoId: 'BV1',
    partId: '1000',
    label: '段落',
    startMs: 200,
    endMs: 300,
    createdAt: 1,
  }));
  items.unshift({ ...items[0]!, partId: '1001', id: 'other' });
  expect(run({ type: 'bookmarks', method: 'save', session, items }).effects.bookmarks).toHaveLength(
    50,
  );
  expect(() => action('bookmarkApply', { id: 'other' })).toThrow('不存在');
  expect(action('bookmarkApply', { id: '0' }).effects.range).toEqual({
    a: 200,
    b: 300,
    jump: true,
  });
  expect(() => action('loopRange', { startMs: 300, endMs: 399 })).toThrow('无效');
  begin(row(1, '1001'));
  expect(
    run({ type: 'bookmarks', method: 'list', session, items }).effects.bookmarks,
  ).toBeUndefined();
  expect(() => action('loopB', { session })).toThrow('已切换');
});

test('end of track and end of queue precede repeat, expiration pauses only a playing decoder', () => {
  const { begin, run, enqueue } = fixture({ playMode: 'single' });
  enqueue([row(1), row(2)]);
  begin(row(1));
  run({ type: 'timer', minutes: 0, stopAt: 'end-of-queue' });
  expect(run(ending).effects.play?.entry).toEqual(row(1));
  begin(row(2));
  expect(run(ending).effects.stopped).toBe(true);
  begin(row(1));
  run({ type: 'timer', minutes: 0, stopAt: 'end-of-track' });
  expect(run(ending).effects.stopped).toBe(true);
  expect(run({ type: 'timer', minutes: 5, stopAt: null }).effects.timer?.seconds).toBe(300);
  const expired = {
    type: 'expired' as const,
    playing: true,
    paused: false,
    failed: false,
    ended: false,
    loading: false,
  };
  expect(run(expired).effects.pause).toBe(true);
  for (const flags of [
    { playing: false },
    { paused: true },
    { ended: true },
    { failed: true },
    { loading: true },
  ])
    expect(run({ ...expired, ...flags }).effects.pause).toBe(false);
});

test('cloud part completion replaces a provisional CID without writing provisional progress', () => {
  const { begin, run, action } = fixture();
  const session = begin(row(1)).view.session;
  const changed = run({ type: 'resolvedPart', videoId: 'BV1', partId: '1001' });
  expect(changed.controller.items?.map((v) => v.partId)).toEqual(['1001']);
  expect(changed.view.session).toBeGreaterThan(session);
  expect(changed.effects.store.map((v) => v.op)).toEqual(['bookmarks']);
  expect(changed.effects.play).toBeUndefined();
  expect(() => action('loopA', { session })).toThrow('已切换');
  expect(run({ type: 'resolvedPart', videoId: 'BV2', partId: '1002' }).view.playing?.partId).toBe(
    '1001',
  );

  const explicit = fixture();
  explicit.enqueue([row(1), row(1, '1001')]);
  explicit.begin(row(1));
  const selected = explicit.run({ type: 'resolvedPart', videoId: 'BV1', partId: '1001' });
  expect(selected.controller.items?.map((v) => v.partId)).toEqual(['1000', '1001']);
  expect(selected.view.current).toBe(1);
});

test('rewind before an auto lookup finishes invalidates its callback', () => {
  const { run, begin, enqueue } = fixture({ autoNext: true });
  enqueue([row(1), { videoId: 'BV2' }]);
  begin(row(1));
  const id = run(ending).countdown!.id;
  const pending = run({ type: 'elapsed', id }).lookup!;
  const rewind = run({ type: 'rewind' });
  expect(rewind.lookup).toBeNull();
  expect(rewind.view.current).toBe(0);
  expect(
    run({ type: 'detail', id: pending.id, detail, timeout: false }).effects.play,
  ).toBeUndefined();
});

test('pending preference acknowledgements cannot change the active mode or postpone its save', () => {
  const { run, begin, enqueue, action, settingsReply } = fixture({
    restoreQueueOnLaunch: true,
    autoNext: true,
  });
  enqueue([row(1), row(2)]);
  begin(row(1));
  action('mode', { mode: 'loop' });
  const latest = action('mode', { mode: 'order' });
  expect(latest.view.saveReady).toBe(false);
  const id = run(ending).countdown!.id;
  const prefs = { enablePlayQueue: true, restoreQueueOnLaunch: true, autoNext: true };
  const first = settingsReply({ ...prefs, playMode: 'loop' }, 'update');
  expect(first.view.mode).toBe('order');
  expect(first.countdown?.id).toBe(id);
  expect(first.save).toEqual(latest.save);
  const second = settingsReply({ ...prefs, playMode: 'order' }, 'update');
  expect(second.view.saveReady).toBe(true);
  expect(second.save).toEqual(latest.save);
  expect(second.countdown?.id).toBe(id);
});

test('clear before the first storage completion suppresses restore', () => {
  const preferences = new Settings();
  const q = new QueueController(preferences);
  q.event({ type: 'init' });
  q.event({ type: 'action', method: 'queue.clear', payload: {}, position: 0 });
  const loaded = q.event({
    type: 'settings',
    source: 'load',
    value: { enablePlayQueue: true, restoreQueueOnLaunch: true },
  });
  expect(loaded.effects?.store).toEqual([{ op: 'progress' }]);
  expect(
    q.event({ type: 'restored', items: [row(1)], currentIndex: 0, playMode: 'loop' }).changes,
  ).toEqual([]);
  expect(q.event({ type: 'save', id: loaded.save!.id }).effects?.store).toEqual([{ op: 'clear' }]);
});

test('pending restoration changes cannot publish a launch card or persist a queue on shutdown', () => {
  const q = fixture();
  q.enqueue([row(1)]);
  expect(q.action('restore', { enabled: true }).view).toMatchObject({
    restore: true,
    dormant: null,
  });
  expect(q.run({ type: 'flush', position: 0 }).effects.store).toEqual([]);
  expect(q.settingsReply(null, 'update').view).toMatchObject({ restore: false, dormant: null });
  q.action('restore', { enabled: true });
  expect(
    q.settingsReply({ enablePlayQueue: true, restoreQueueOnLaunch: true }, 'update').view.dormant,
  ).toBe(0);
  expect(q.action('restore', { enabled: false }).view).toMatchObject({
    restore: false,
    dormant: 0,
  });
  expect(q.settingsReply(null, 'update').view).toMatchObject({ restore: true, dormant: 0 });
  q.action('restore', { enabled: false });
  expect(
    q.settingsReply({ enablePlayQueue: true, restoreQueueOnLaunch: false }, 'update').view.dormant,
  ).toBeNull();
});
