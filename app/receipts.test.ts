import { expect, test } from 'bun:test';
import { createEvents } from './receipts';
import { Capabilities } from './services/reads';
import type { Port } from './native/tasks';
import { Suggestions } from './pages/Search/composables/useSuggestions';

function setup() {
  const sent: unknown[][] = [];
  const log = (...args: unknown[]) => {
    sent.push(args);
    return true;
  };
  const port: Port = {
    suggest: (id, term) => log('suggest', id, term),
    unread: (id) => log('unread', id),
    readSystem: (id, cursor, user) => log('readSystem', id, cursor, user),
    cancel: (id) => log('cancel', id),
  };
  const api = new Capabilities(port);
  const { dispatch_batch: send, take_effects: take } = createEvents(api, Suggestions);
  const complete = async (id: number, Ok: unknown) => {
    send({ type: 'complete', results: [{ id, Ok }] });
    await Promise.resolve();
    return take();
  };
  return { api, sent, send, take, complete };
}
const unread = { system: 1, total: 7, at: 1, like: 3, reply: 2 };
const loaded = {
  type: 'loaded',
  page: 4,
  epoch: 0,
  owner: true,
  channel: 'system',
  continued: false,
  cached: false,
  unread,
} as const;
const visible = {
  type: 'visible',
  page: 4,
  owner: true,
  cursor: '18446744073709551615',
  user: '12',
  hasItems: true,
} as const;

test('IME composing, direct links, A→B→A and late suggestions', async () => {
  const { sent, send, take, complete } = setup();
  const edit = { type: 'edit', page: 3, text: '橙', direct: false, composing: false } as const;
  const due = { type: 'due', page: 3, text: edit.text, focused: true } as const;
  for (const input of [
    { ...edit, composing: true },
    { ...edit, direct: true },
    { ...edit, text: '  ' },
  ]) {
    send(input);
    expect(take().delayMs).toBeNull();
    send(due);
  }
  expect(sent).toEqual([]);
  send(edit);
  expect(take().delayMs).toBe(200);
  send(due);
  send({ ...edit, text: '梨' });
  send(edit);
  send(due);
  expect(sent).toEqual([
    ['suggest', 1, '橙'],
    ['cancel', 1],
    ['suggest', 2, '橙'],
  ]);
  expect((await complete(1, { term: '橙', items: ['stale'] })).suggestions).toBeUndefined();
  expect((await complete(2, { term: '橙', items: ['橙子'] })).suggestions).toEqual({
    page: 3,
    term: '橙',
    items: ['橙子'],
  });
  send(edit);
  send(due);
  send({ type: 'blur' });
  expect((await complete(3, { term: '橙', items: ['late'] })).suggestions).toBeUndefined();
});

test('only a visible first system page acknowledges, then polls once and rejects old counts', async () => {
  const { send, sent, take, complete } = setup();
  send({ type: 'poll' });
  send(loaded);
  expect(take().inbox).toEqual({ epoch: 1, pending: false, counts: unread, watch: 4 });
  send({ ...visible, page: 3 });
  expect(take()).toEqual({});
  send(visible);
  send(visible);
  send({ type: 'poll' });
  expect(sent).toEqual([
    ['unread', 1],
    ['cancel', 1],
    ['readSystem', 2, visible.cursor, '12'],
  ]);
  expect(take().inbox?.pending).toBe(true);
  expect(await complete(1, unread)).toEqual({});
  await complete(2, {});
  expect(sent[sent.length - 1]).toEqual(['unread', 3]);
  const updated = { ...unread, system: 0, total: 6 };
  expect((await complete(3, updated)).inbox).toEqual({
    epoch: 3,
    pending: false,
    counts: updated,
    watch: null,
  });
  send(loaded);
  expect(take().inbox?.counts).toEqual(updated);
});

test('missing and invalid cursor offer retry without sending a receipt', () => {
  for (const cursor of [null, 1, '0', '-1', '18446744073709551616', '3.1']) {
    const { send, sent, take } = setup();
    send(loaded);
    send({ ...visible, cursor });
    expect(take().retry).toBe('系统通知未完整加载');
    expect(sent).toEqual([]);
  }
});

test('account replacement detaches an accepted write without cancelling it', async () => {
  const { send, sent, take, complete, api } = setup();
  send(loaded);
  send(visible);
  send({ type: 'reset' });
  expect(take().inbox?.counts).toBeNull();
  expect(await complete(1, {})).toEqual({});
  expect(sent).toEqual([['readSystem', 1, visible.cursor, '12']]);
  expect(api.active).toBe(0);
});

test('bounded admission, invalid DTO, shutdown and duplicate result', async () => {
  const { send, sent, api } = setup();
  const tasks = Array.from({ length: 33 }, () => api.unread().result.catch((e: unknown) => e));
  expect(api.active).toBe(32);
  expect(await tasks[32]).toMatchObject({ code: 'busy' });
  api.complete({ id: 1, Ok: { ...unread, system: -1 } });
  api.complete({ id: 1, Ok: unread });
  expect(await tasks[0]).toMatchObject({ code: 'shape' });
  send({ type: 'close' });
  expect(sent.filter((v) => v[0] === 'cancel')).toHaveLength(31);
  expect(await tasks[1]).toMatchObject({ code: 'cancelled' });
  expect(api.active).toBe(0);
});

test('缓存通知页复用当前账号的未读数，只有可见的系统通知首页触发回执', () => {
  const { send, take, sent } = setup();
  send(loaded);
  expect(take().inbox?.watch).toBe(4);
  const back = { ...loaded, cached: true, epoch: 1, page: 5, unread: { ...unread, system: 0 } };
  for (const event of [
    { ...back, channel: 'reply' },
    { ...back, continued: true },
  ]) {
    send(event);
    expect(take().inbox).toEqual({ counts: unread, epoch: 1, pending: false, watch: null });
    send({ ...visible, page: 5 });
  }
  expect(sent).toEqual([]);
  send(back);
  expect(take().inbox?.watch).toBe(5);
  send(visible);
  expect(sent).toEqual([]);
  send({ ...visible, page: 5 });
  expect(sent).toEqual([['readSystem', 1, visible.cursor, '12']]);
  send({ type: 'reset' });
  send({ ...back, owner: false });
  expect(take().inbox?.counts).toBeNull();
  send(back);
  expect(take().inbox?.watch).toBeNull();
});
