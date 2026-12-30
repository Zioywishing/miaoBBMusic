import { expect, test } from 'bun:test';
import { createWrites, type WriteInput } from './index';
import { updateEvent } from '../../features/update';

const view = {
  current: true,
  route: 'detail',
  tab: '',
  detail: true,
  picking: false,
  posting: false,
} as const;
const base: WriteInput = {
  op: 'begin',
  method: 'video.interact',
  route: 'detail',
  tab: '',
  posting: false,
  detail: true,
  action: 'like',
  mid: '9876543210987654321',
  rpid: '12',
  dynamicId: '24',
  videoId: 'BV1',
  seasonId: '3',
  liked: true,
  like: true,
  follow: true,
  status: 2,
  wasLiked: false,
  wasFollowing: false,
  wasStatus: 1,
};
test('receipts cannot roll back a new session or a later interaction', () => {
  const write = createWrites();
  expect(write(base)).toMatchObject({
    kind: 'submit',
    id: 1,
    patch: { field: 'video', id: 'BV1', value: true },
  });
  expect(write(base)).toEqual({ kind: 'duplicate' });
  expect(write({ ...base, method: 'comments.post' })).toEqual({ kind: 'busy' });
  write({ op: 'reset' });
  expect(write({ ...base, action: 'follow' })).toMatchObject({
    id: 2,
    patch: { field: 'following', id: base.mid, value: true },
  });
  expect(write({ op: 'finish', view, id: 1, success: false })).toEqual({ accepted: false });
  expect(write({ op: 'finish', view, id: 2, success: false })).toMatchObject({
    accepted: true,
    rollback: { field: 'following', id: base.mid, value: false },
  });
  expect(write({ op: 'finish', view, id: 2, success: true })).toEqual({ accepted: false });
});
test('season rollback restores both prior status and follow flag, unpatched writes never roll back', () => {
  const write = createWrites();
  write({ ...base, method: 'pgc.updateFollowStatus' });
  expect(write({ op: 'finish', view, id: 1, success: false })).toMatchObject({
    rollback: { field: 'status', id: '3', value: 1, previousFollow: false },
  });
  write({ ...base, method: 'comments.like' });
  write({ op: 'unchanged', id: 2 });
  expect(write({ op: 'finish', view, id: 2, success: false })).toEqual({
    accepted: true,
    optimistic: false,
    rollback: null,
    failure: 'retry',
    expire: false,
  });
});
test('installer launch is provisional and cancellation consumes its receipt', () => {
  const result = { type: 'result', verified: true, message: null } as const;
  expect(updateEvent({ ...result, status: 'Launched' })).toMatchObject({
    action: 'ready',
    keep: true,
  });
  expect(updateEvent({ ...result, status: 'Cancelled' })).toMatchObject({
    action: 'ready',
    keep: false,
  });
  expect(updateEvent({ ...result, verified: false, status: 'NeedsPermission' })).toMatchObject({
    action: 'failed',
    keep: false,
  });
  expect(updateEvent({ type: 'check', busy: false, fixture: true }).action).toBe('notice');
  expect(updateEvent({ type: 'start', stage: 'installing', canInstall: true }).action).toBe(
    'ignore',
  );
});
test('write effects distinguish page replacement, login reset, player and live sends', () => {
  function outcome(method: string, current = true, success = true, action = '') {
    const write = createWrites();
    write({ ...base, method, action });
    write({ op: 'unchanged', id: 1 });
    return write({ op: 'finish', view: { ...view, current, posting: true }, id: 1, success });
  }
  for (const method of ['downloads.start', 'player.downloadBatch', 'danmaku.send']) {
    expect(outcome(method)).toMatchObject({ update: 'close' });
    expect(outcome(method, false)).toMatchObject({ update: 'retain' });
    expect(outcome(method, true, false)).toMatchObject({ failure: 'retry' });
  }
  expect(outcome('live.sendDanmaku')).toMatchObject({ update: 'chat' });
  expect(outcome('comments.post', true, false)).toMatchObject({ failure: 'draft' });
  expect(outcome('comments.post', false, false)).toMatchObject({ failure: 'notify' });
  expect(outcome('auth.logout')).toMatchObject({ update: 'logout' });
  expect(outcome('video.interact', true, true, 'unfollow')).toMatchObject({
    follow: false,
    clearFollowing: true,
    update: 'retain',
  });
  expect(outcome('video.interact', false, true, 'follow')).toMatchObject({
    follow: null,
    clearFollowing: true,
    update: 'retain',
  });
  expect(outcome('favorite.applySelection', false, false)).toMatchObject({
    expire: true,
    failure: 'notify',
  });
});

test('reaction receipts restore only the projected fields from this account and operation', () => {
  const write = createWrites();
  const row = {
    key: '31/preview/0',
    liked: false,
    hasLiked: true,
    count: '18446744073709551615',
    hasCount: true,
    counter: true,
  };
  const event = {
    op: 'reaction',
    phase: 'begin',
    id: 1,
    field: 'comment',
    entity: base.rpid,
    value: true,
    rows: [
      row,
      { ...row, key: '31/root/0', liked: true },
      { ...row, key: '32/root/0', count: '3' },
    ],
  } as const;
  const apply = { ...event, rows: [...event.rows] };
  write({ ...base, method: 'comments.like' });
  expect(write({ ...apply, entity: '99' })).toEqual([null, null, null]);
  expect(write(apply)).toEqual([
    { ...row, liked: true },
    null,
    { ...row, key: '32/root/0', liked: true, count: '4' },
  ]);
  write({ op: 'finish', id: 1, success: false, view });
  const rollback = {
    ...apply,
    phase: 'rollback' as const,
    rows: [
      { ...row, liked: true },
      { ...row, key: '31/root/0', liked: true },
      { ...row, key: '32/root/0', liked: true, count: '8' },
    ],
  };
  expect(write(rollback)).toEqual([row, null, { ...row, key: '32/root/0', count: '8' }]);
  expect(write({ ...rollback, rows: [{ ...row, liked: false, count: '74' }] })).toEqual([null]);
  write({ op: 'reset' });
  expect(write(rollback)).toEqual([null, null, null]);
});

test('reaction batches are bounded, a failed unlike at zero restores zero', () => {
  const write = createWrites();
  write({ ...base, method: 'dynamic.like', like: false });
  const row = {
    key: '105/article/0',
    liked: true,
    count: '0',
    hasLiked: true,
    hasCount: true,
    counter: true,
  };
  const apply = {
    op: 'reaction' as const,
    phase: 'begin' as const,
    id: 1,
    field: 'dynamic' as const,
    entity: base.dynamicId,
    value: false,
    rows: [row],
  };
  expect(() => write({ ...apply, rows: Array(65).fill(row) })).toThrow();
  expect(write(apply)).toEqual([{ ...row, liked: false }]);
  write({ op: 'finish', id: 1, success: false, view });
  expect(write({ ...apply, phase: 'rollback', rows: [{ ...row, liked: false }] })).toEqual([row]);
});

test('relation rollback restores each matching projection, keeps refreshed counts and rejects a different owner', () => {
  const write = createWrites();
  write(base);
  const req = {
    op: 'relation',
    phase: 'begin',
    field: 'video',
    id: 1,
    entity: base.videoId,
    value: true,
    selectLike: false,
  } as const;
  const rows = [
    {
      key: 'first',
      scope: 'detail' as const,
      cells: { liked: false, likes: '18446744073709551615' },
    },
    { key: 'cache', scope: 'detail' as const, cells: { liked: true, likes: '99', dirty: true } },
  ];
  expect(write({ ...req, entity: 'BVother', rows })).toEqual([null, null]);
  expect(write({ ...req, rows })).toEqual([
    { key: 'first', set: { liked: true, dirty: true }, unset: [] },
    null,
  ]);
  write({ op: 'finish', view, id: 1, success: false });
  const applied = [
    { key: 'first', scope: 'detail' as const, cells: { liked: true, likes: '71', dirty: true } },
    rows[1]!,
    { key: 'new', scope: 'detail' as const, cells: { liked: true, likes: '5' } },
  ];
  expect(write({ ...req, phase: 'rollback', rows: applied })).toEqual([
    { key: 'first', set: { liked: false }, unset: ['dirty'] },
    null,
    null,
  ]);
  write({ op: 'reset' });
  expect(write({ ...req, phase: 'rollback', rows: applied })).toEqual([null, null, null]);
});
test('coin and triple settle on the current confirmed counters without double credit', () => {
  const write = createWrites();
  const req = {
    op: 'relation',
    phase: 'confirmed',
    field: 'coin',
    id: 0,
    entity: 'BV1',
    value: '2',
    selectLike: true,
  } as const;
  const row = {
    key: 'm',
    scope: 'detail' as const,
    cells: { liked: true, likes: '77', coined: '1', coins: '9007199254740993', favorites: '9' },
  };
  expect(write({ ...req, rows: [row] })).toEqual([
    { key: 'm', set: { coined: '3', coins: '9007199254740995', dirty: true }, unset: [] },
  ]);
  expect(write({ ...req, field: 'triple', rows: [row] })).toEqual([
    {
      key: 'm',
      set: {
        coined: '2',
        coins: '9007199254740994',
        dirty: true,
        favorites: '10',
        favorite: true,
        favorited: true,
      },
      unset: [],
    },
  ]);
  expect(
    write({
      ...req,
      field: 'triple',
      rows: [
        {
          ...row,
          cells: { ...row.cells, coined: '2', favorite: true, favorited: true, dirty: true },
        },
      ],
    }),
  ).toEqual([null]);
});
