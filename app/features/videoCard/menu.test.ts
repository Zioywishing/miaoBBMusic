import { expect, test } from 'bun:test';
import { tileMenuEvent } from './menu';

type Input = Parameters<typeof tileMenuEvent>[0];
type Menu = Extract<Input, { op: 'menu' }>;

function menu(overrides: Partial<Menu> = {}) {
  const plan = tileMenuEvent({
    op: 'menu',
    queue: false,
    author: true,
    authenticated: true,
    present: null,
    blocked: null,
    cachedPresent: null,
    cachedBlocked: null,
    laterFailed: false,
    blockFailed: false,
    ...overrides,
  });
  if (!('buttons' in plan)) throw new Error('Expected a menu');
  return plan;
}

test('cold menu order and queue actions match the video menu', () => {
  expect(menu().buttons.map((b) => b.label)).toEqual([
    '加入稍后再看',
    '前往 UP 主空间',
    '屏蔽此 UP 主',
  ]);
  expect(menu({ queue: true }).buttons).toEqual([
    { label: '下一个播放', action: 'next', active: false },
    { label: '加入播放队列', action: 'enqueue', active: false },
    { label: '加入稍后再看', action: 'add', active: false },
    { label: '前往 UP 主空间', action: 'space', active: false },
    {
      label: '屏蔽此 UP 主',
      action: 'block',
      active: false,
      confirmPrefix: '屏蔽「',
      confirmSuffix: '」？',
    },
  ]);
});

test('guests keep local actions and never inherit signed-in membership', () => {
  const guest = { authenticated: false, present: true, queue: true, blocked: true };
  expect(menu(guest).buttons.map((b) => b.action)).toEqual([
    'next',
    'enqueue',
    'loginHint',
    'space',
    'unblock',
  ]);
  expect(menu({ ...guest, author: false }).buttons.map((b) => b.action)).toEqual([
    'next',
    'enqueue',
    'loginHint',
  ]);
  expect(menu(guest).buttons[2]?.active).toBe(false);
});

test('warm first frame respects explicit false and a new response cannot retarget a press', () => {
  const warm = { cachedPresent: true, cachedBlocked: true };
  const first = menu(warm);
  const pressed = first.buttons[0];
  expect(first.buttons.map((b) => b.label)).toEqual([
    '移出稍后再看',
    '前往 UP 主空间',
    '取消屏蔽此 UP 主',
  ]);
  expect(menu({ ...warm, present: false, blocked: false }).buttons.map((b) => b.action)).toEqual([
    'add',
    'space',
    'block',
  ]);
  expect(pressed).toEqual({ label: '移出稍后再看', action: 'remove', active: true });
  expect(
    menu({ present: true, blocked: true, cachedPresent: false, cachedBlocked: false }),
  ).toEqual(first);
});

test('detail membership requires a result and resolves expired sessions to login', () => {
  expect(tileMenuEvent({ op: 'pending' })).toEqual({
    label: '正在查询稍后再看…',
    action: 'disabled',
    active: false,
  });
  expect(tileMenuEvent({ op: 'later', authenticated: true, present: null })).toEqual({
    label: '稍后再看状态暂不可用',
    action: 'disabled',
    active: false,
  });
  for (const present of [true, false, null]) {
    expect(tileMenuEvent({ op: 'later', authenticated: false, present })).toEqual({
      label: '登录后查看稍后再看',
      action: 'login',
      active: false,
    });
  }
  for (const present of [true, false]) {
    expect(tileMenuEvent({ op: 'later', authenticated: true, present })).toEqual(
      menu({ present }).buttons[0]!,
    );
  }
});

test('a failed lookup surfaces the affected fields and keeps available actions', () => {
  expect(menu().notice).toBeNull();
  expect(menu({ blockFailed: true }).notice).toBe('屏蔽状态暂不可用');
  expect(menu({ laterFailed: true }).notice).toBe('稍后再看状态暂不可用');
  const plan = menu({ queue: true, laterFailed: true, blockFailed: true });
  expect(plan.notice).toBe('稍后再看和屏蔽状态暂不可用');
  expect(plan.buttons.map((b) => b.action)).toEqual(['next', 'enqueue', 'add', 'space', 'block']);
});

test('library cards share the video menu order and distinguish deletion targets', () => {
  const facts = {
    op: 'library',
    source: 'cloud',
    playable: true,
    author: true,
    queue: true,
    organize: true,
    remove: 'folder',
  } as const;
  function items(e: Extract<Input, { op: 'library' }>) {
    const plan = tileMenuEvent(e);
    if (!('items' in plan)) throw new Error('Missing library items');
    return plan.items;
  }
  expect(items(facts).map((m) => m.action)).toEqual([
    'next',
    'enqueue',
    'add',
    'space',
    'block',
    'move',
    'copy',
    'delete',
  ]);
  expect(
    items({
      ...facts,
      source: 'later',
      organize: false,
      remove: 'later',
      author: false,
      queue: false,
    }),
  ).toEqual([{ label: '移出稍后再看', action: 'delete', active: false }]);
  for (const [remove, label] of [
    ['cloudHistory', '删除云端历史'],
    ['localHistory', '删除历史记录'],
  ] as const) {
    expect(
      items({ ...facts, source: 'history', playable: false, organize: false, remove })[0]!.label,
    ).toBe(label);
  }
});
