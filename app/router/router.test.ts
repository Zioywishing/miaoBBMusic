import { expect, test } from 'bun:test';
import { createRouter } from '.';
import { tabKey, TabCache } from './cache';
import { canonical, changesPage, numberKey, replace, routes, type Route } from './routes';

const back = {
  op: 'back',
  extension: false,
  modal: false,
  editing: false,
  pip: false,
  fullscreen: false,
  locked: false,
  thread: false,
  image: false,
} as const;
const route = (name: Route['name'], params: Route['params'] = {}): Route => ({ name, params });

test('route table, aliases and component scopes', () => {
  expect(Object.keys(routes)).toHaveLength(24);
  expect(canonical('article')).toBe('dynamic');
  expect(changesPage(route('favorites'), route('later'))).toBe(false);
  expect(
    changesPage(route('space', { mid: 3 }), route('space', { mid: 3, tab: 'followers' })),
  ).toBe(true);
  const detail = route('detail', { videoId: 'v', partId: 4 });
  expect(replace(detail, route('detail', { videoId: 'v', partId: 6 }), true, true)).toEqual({
    mode: 'retain',
    local: null,
    part: true,
  });
  expect(replace(detail, route('detail', { videoId: 'b' }), true, true).mode).toBe('navigate');
});
test('modal, stage, discussion and history have independent back priority', () => {
  const run = createRouter();
  for (let id = 1; id <= 33; id++) {
    expect(run({ op: 'push', from: route('detail', { videoId: String(id) }) })).toEqual({
      id,
      evict: id === 33 ? 1 : null,
    });
  }
  const all = {
    ...back,
    extension: true,
    modal: true,
    editing: true,
    pip: true,
    fullscreen: true,
    locked: true,
    thread: true,
  };
  for (const [key, action] of [
    ['extension', 'plugins'],
    ['modal', 'dismiss'],
    ['editing', 'blur'],
    ['pip', 'dock'],
    ['locked', 'lock'],
    ['fullscreen', 'window'],
    ['thread', 'thread'],
  ] as const) {
    expect(run(all)).toEqual({ action });
    all[key] = false;
  }
  expect(run({ ...back, thread: true, image: true })).toEqual({ action: 'pop', id: 33 });
  expect(run({ op: 'invalidate', method: 'video.interact', video: '9', following: false })).toEqual(
    { expire: [], stale: [9] },
  );
  run({ op: 'clear' });
  expect(run(back)).toEqual({ action: 'host' });
});
test('cache reuses only the least recently used handle and expires exact domains', () => {
  const cache = new TabCache();
  for (let i = 1; i <= 24; i++) expect(cache.put('space:' + i)).toBe(i);
  expect(cache.get('space:1')).toBe(1);
  expect(cache.put('spaces')).toBe(2);
  expect(cache.get('space:2')).toBeNull();
  expect(cache.expire(['space'])).toHaveLength(23);
  expect(cache.get('spaces')).toBe(2);
});
test('opaque keys, numeric boundaries and uncacheable cursors', () => {
  expect(numberKey('18446744073709551615')).toBe('18446744073709551615');
  expect(numberKey(2 ** 53)).toBe('0');
  expect(numberKey('18446744073709551616')).toBe('0');
  expect(tabKey(route('space', { keyword: 'a:b' }))).not.toBe(
    tabKey(route('space', { keyword: 'a%3Ab' })),
  );
  expect(tabKey(route('search', { query: 'abc', cursor: '1' }))).toBeNull();
  expect(tabKey(route('messages', { cursorId: 1 }))).toBeNull();
  expect(tabKey(route('favorites', { pick: 'abc' }))).toBeNull();
});
