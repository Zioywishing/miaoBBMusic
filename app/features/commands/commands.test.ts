import { expect, test } from 'bun:test';
import { commandEvent } from './index';
import { keyboardEvent } from './keyboard';
import { compose } from '../../router/pages';
import { routes } from '../../router/routes';
import type { ShellState } from '../../layouts/Shell';

test('menu replacement preserves the underlying sheet and closing aborts an active updater', () => {
  expect(commandEvent({ op: 'menu', kind: 'input', dismiss: false })).toBe('replace');
  expect(commandEvent({ op: 'menu', kind: 'command', dismiss: false })).toBe('close');
  expect(commandEvent({ op: 'dismiss', composer: true, sending: true })).toBe('keep');
  const event = {
    op: 'close',
    open: true,
    update: true,
    parent: true,
    playing: true,
    animate: true,
    reduced: false,
  } as const;
  expect(commandEvent(event)).toEqual({ mode: 'restore', abort: true });
  expect(commandEvent({ ...event, playing: false })).toEqual({ mode: 'animate', abort: true });
  expect(commandEvent({ ...event, reduced: true, parent: false })).toEqual({
    mode: 'cancel',
    abort: true,
  });
});

test('only a matching cursor can page comments. Sorting and inline queue changes reset the right lane', () => {
  const params = { drawer: false, comments: true, cursor: true, matches: false };
  const input = { op: 'run', system: false, key: 'ui.control', params } as const;
  expect(commandEvent(input)).toEqual({ effect: 'ignore' });
  expect(commandEvent({ ...input, params: { ...params, matches: true } })).toEqual({
    effect: 'comments',
  });
  expect(commandEvent({ ...input, params: { ...params, sort: 'hot' } })).toEqual({
    effect: 'ignore',
  });
  expect(commandEvent({ ...input, params: { ...params, sort: 'time', queue: 'season' } })).toEqual({
    effect: 'patch',
    reset: true,
    inline: true,
    section: true,
    drawer: false,
    supplement: true,
  });
  for (const key of [
    'messages.readSystem',
    'auth.getCookies',
    'constructor',
    'toString',
    'ui.notRegistered',
  ]) {
    expect(commandEvent({ ...input, key })).toEqual({ effect: 'invalid' });
  }
});
test('keyboard isolation and large playback clocks', () => {
  const key = {
    op: 'key',
    editing: true,
    command: false,
    alt: false,
    shift: false,
    name: '',
    ch: 'k',
    shortcuts: true,
  } as const;
  expect(keyboardEvent(key)).toBeNull();
  expect(keyboardEvent({ ...key, command: true })).toBe('Palette');
  expect(keyboardEvent({ ...key, alt: true, name: 'Left' })).toEqual({ Key: 'Back' });
  expect(keyboardEvent({ ...key, editing: false })).toEqual({ Player: 'player.toggle' });
  expect(keyboardEvent({ op: 'jump', ms: '18446744073709551615', tenth: 9 })).toBe(
    '16602069666338596454',
  );
  expect(keyboardEvent({ op: 'rate', speed: 1.35, step: 1 })).toBe(1.25);
});
const shell: ShellState = {
  route: 'home',
  params: null,
  w: 750,
  h: 844,
  top: 0,
  bottom: 0,
  mini: 0,
  dpr: 1,
  settings: null,
  systemDark: false,
  fullscreen: false,
  reduced: true,
  loading: false,
};
test('all CLI destinations compose, including the dynamic alias and panels', () => {
  for (const route of Object.keys(routes)) {
    const result = compose({ ...shell, route });
    expect(typeof result.title).toBe('string');
    expect(['scroll', 'discussion', 'stream', 'stage']).toContain(result.surface);
  }
  expect(compose({ ...shell, route: 'article' }).surface).toBe('discussion');
  expect(compose({ ...shell, route: 'live', params: { roomId: 1 } }).surface).toBe('stream');
  expect(compose({ ...shell, route: 'plugin', params: { extension: true } }).rows).toEqual([
    { kind: 'gap', height: 8 },
    { kind: 'extensions', width: 640 },
    { kind: 'gap', height: 28 },
  ]);
  expect(compose({ ...shell, route: 'following', w: 751 }).spacing).toBe(18.390625);
  expect(compose({ ...shell, route: 'settings', params: { section: 'backup' } })).toMatchObject({
    title: '备份与迁移',
  });
});
test('tile states, footer and recent shelf never serialize the card array', () => {
  const snapshot = {
    empty: false,
    hasGrid: true,
    next: false,
    pending: false,
    userId: '999999999999999999',
    authenticated: true,
  };
  expect(compose({ ...shell, snapshot }).rows[0]).toMatchObject({
    content: 'grid',
    end: true,
    sentinel: false,
    gap: 16,
  });
  expect(compose({ ...shell, snapshot, route: 'ranking', w: 751 }).rows[0]).toMatchObject({
    sentinel: true,
    gap: 18,
  });
  expect(
    compose({ ...shell, snapshot: { ...snapshot, hasGrid: false, next: true } }).rows[0],
  ).toMatchObject({ content: 'next' });
  const rows = compose({ ...shell, snapshot, route: 'me', w: 1280 }).rows;
  expect(rows[1]).toMatchObject({ kind: 'profile', mid: snapshot.userId });
  expect(rows).toContainEqual({ kind: 'recent', columns: 5, pending: false });
});
test('system transport is idempotent and cannot bypass queue or live guards', () => {
  const e = {
    op: 'transport',
    command: 'pause',
    playing: true,
    paused: true,
    next: false,
    prev: false,
    seekable: false,
  } as const;
  for (const command of ['pause', 'next', 'prev', 'seek', 'bad'])
    expect(commandEvent({ ...e, command })).toBeNull();
  for (const command of ['next', 'prev', 'seek'])
    expect(commandEvent({ ...e, command, next: true, prev: true, seekable: true })).toBe(command);
  expect(commandEvent({ ...e, command: 'play' })).toBe('toggle');
  expect(commandEvent({ ...e, command: 'stop' })).toBe('close');
  expect(commandEvent({ ...e, command: 'stop', playing: false })).toBeNull();
});
