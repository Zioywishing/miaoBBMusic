import { expect, test } from 'bun:test';
import { commandEvent } from './index';
import { keyboardEvent } from './keyboard';
import {
  compose,
  isNativePage,
  nativePageComposition,
  nativePageMeta,
  resolveNativeRoute,
} from '../../router/pages';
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
  const input = { op: 'run', system: false, key: 'ui.comments' } as const;
  expect(commandEvent({ ...input, cursor: { present: true, matches: false } })).toEqual({
    effect: 'ignore',
  });
  expect(commandEvent({ ...input, cursor: { present: false, matches: true } })).toEqual({
    effect: 'ignore',
  });
  expect(commandEvent({ ...input, cursor: { present: true, matches: true } })).toEqual({
    effect: 'comments',
  });
  const run = (
    control: NonNullable<Extract<Parameters<typeof commandEvent>[0], { op: 'run' }>['control']>,
  ) => commandEvent({ ...input, key: 'ui.control', control });
  expect(run({ kind: 'sortComments', order: 'hot' })).toEqual({ effect: 'ignore' });
  expect(run({ kind: 'sortComments', order: 'newer' })).toEqual({ effect: 'invalid' });
  expect(run({ kind: 'sortComments', order: 'time', tab: 'season' })).toEqual({
    effect: 'patch',
    reset: true,
    inline: false,
    drawer: false,
    supplement: true,
  });
  expect(run({ kind: 'episodeTab', tab: 'season', order: 'time' })).toEqual({
    effect: 'patch',
    reset: false,
    inline: true,
    drawer: false,
    supplement: false,
  });
  expect(run({ kind: 'chooseList', tab: 'season' })).toEqual({
    effect: 'patch',
    reset: false,
    inline: false,
    drawer: true,
    supplement: false,
  });
  expect(run({ kind: 'retryPanel' })).toEqual({
    effect: 'patch',
    reset: false,
    inline: false,
    drawer: false,
    supplement: true,
  });
  for (const mounted of [false, true])
    for (const busy of [false, true]) {
      expect(commandEvent({ ...input, key: 'ui.favorite', picker: { mounted, busy } })).toEqual({
        effect: mounted && !busy ? 'editFavorite' : 'ignore',
      });
    }
  expect(commandEvent({ ...input, key: 'ui.dismissSuggestions' })).toEqual({
    effect: 'dismissSuggestions',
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
test('all CLI destinations resolve via nativePageMeta or legacy compose, including aliases and panels', () => {
  for (const route of Object.keys(routes)) {
    const native = resolveNativeRoute({ route });
    const result =
      native !== null
        ? nativePageComposition(native, { ...shell, route })
        : compose({ ...shell, route });
    expect(typeof result.title).toBe('string');
    expect(['scroll', 'discussion', 'stream', 'stage']).toContain(result.surface);
  }
  expect(resolveNativeRoute({ route: 'article' })).toBe('article');
  expect(nativePageMeta('article', { ...shell, route: 'article' }).surface).toBe('scroll');
  expect(compose({ ...shell, route: 'live', params: { roomId: 1 } }).surface).toBe('stream');
  expect(isNativePage('plugin')).toBe(true);
  expect(resolveNativeRoute({ route: 'plugin' })).toBe('plugins');
  expect(
    resolveNativeRoute({
      route: 'plugin',
      snapshot: {
        empty: false,
        hasGrid: false,
        next: false,
        pending: false,
        authenticated: false,
        userId: '0',
        pluginId: true,
      },
    }),
  ).toBe('plugin');
  expect(isNativePage('following')).toBe(true);
  expect(nativePageMeta('following', { ...shell, route: 'following', w: 751 }).surface).toBe(
    'scroll',
  );
  expect(
    nativePageMeta('settings', { ...shell, route: 'settings', params: { section: 'backup' } }),
  ).toMatchObject({
    title: '备份与迁移',
  });
});
test('pure TS native discovery and profile pages bypass legacy compose and emit zero Plan.rows', () => {
  const snapshot = {
    empty: false,
    hasGrid: true,
    next: false,
    pending: false,
    userId: '999999999999999999',
    authenticated: true,
  };
  for (const route of ['home', 'ranking', 'search', 'me'] as const) {
    expect(() => compose({ ...shell, snapshot, route, w: 1280 })).toThrow('Unknown view');
    const plan = nativePageComposition(route, { ...shell, snapshot, route, w: 1280 });
    expect(plan.surface).toBe('scroll');
    expect(plan.rows).toEqual([]);
    expect(plan.fade).toBe(route !== 'search');
  }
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
