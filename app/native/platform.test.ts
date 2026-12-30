import { expect, test } from 'bun:test';
import { platformEvent, type Presentation } from './platform';

const video: Presentation = {
  op: 'presentation',
  route: 'detail',
  narrow: true,
  dark: false,
  hero: false,
  room: false,
  pending: false,
  fullscreen: false,
  stage: true,
  attached: true,
  portrait: false,
  autoRotate: null,
  locked: false,
  modal: false,
  editing: false,
  audioOnly: false,
  paused: false,
  ended: false,
  failed: false,
  loading: false,
  transition: false,
  published: false,
  force: false,
};
const view = (patch: Partial<Presentation> = {}) => platformEvent({ ...video, ...patch });

test('rotation rechecks every blocker, including an editor or lock opened after presentation', () => {
  expect(view()).toMatchObject({ allowRotation: true, keepScreenOn: true });
  expect(view({ fullscreen: true, paused: true, autoRotate: true })).toMatchObject({
    allowRotation: true,
    keepScreenOn: false,
  });
  for (const blocker of [
    { locked: true },
    { portrait: true },
    { autoRotate: false },
    { modal: true },
    { editing: true },
  ])
    expect(view(blocker)).toMatchObject({ allowRotation: false, keepScreenOn: true });
  for (const blocker of [{ stage: false }, { attached: false }, { audioOnly: true }]) {
    expect(view(blocker)).toMatchObject({ allowRotation: false, keepScreenOn: false });
  }
});

test('status bar follows inline media while navigation follows the underlying theme', () => {
  const bare = { attached: false, stage: false };
  const inline = { lightStatusBar: false, lightNavBar: true };
  const regular = { lightStatusBar: true, lightNavBar: true };
  expect(view()).toMatchObject(inline);
  expect(view(bare)).toMatchObject(regular);
  expect(view({ ...bare, pending: true })).toMatchObject(inline);
  expect(view({ ...bare, route: 'player', hero: true })).toMatchObject(inline);
  expect(view({ route: 'live', room: true })).toMatchObject(inline);
  for (const patch of [
    { route: 'live' },
    { fullscreen: true },
    { narrow: false },
    { route: 'home' },
  ]) {
    expect(view(patch)).toMatchObject(regular);
  }
  for (const patch of [{ route: 'image' }, { dark: true, narrow: false }]) {
    expect(view(patch)).toMatchObject({ lightStatusBar: false, lightNavBar: false });
  }
});

test('session defers only initial transition, never a command refresh or an existing session', () => {
  expect(view()).toMatchObject({ session: 'publish', playing: true, backgroundMs: 500 });
  expect(view({ transition: true })).toMatchObject({ session: 'wait' });
  expect(view({ transition: true, published: true })).toMatchObject({ session: 'publish' });
  expect(view({ transition: true, force: true })).toMatchObject({ session: 'publish' });
  expect(view({ attached: false, published: true, force: true })).toMatchObject({
    session: 'stop',
  });
  expect(view({ paused: true })).toMatchObject({ playing: false, backgroundMs: 1000 });
  expect(view({ paused: true, loading: true })).toMatchObject({ backgroundMs: 250 });
  for (const patch of [{ ended: true, paused: true }, { failed: true }]) {
    expect(view(patch)).toMatchObject({ backgroundMs: 500, playing: false, keepScreenOn: false });
  }
});

test('search overlay closes immediately on route change or modal', () => {
  expect(view({ route: 'search' })).toMatchObject({ keepSearch: true });
  expect(view({ route: 'search', modal: true })).toMatchObject({ keepSearch: false });
  expect(view()).toMatchObject({ keepSearch: false });
});

test('losing focus preserves an open grid or pending send, otherwise saves the draft', () => {
  const e = {
    op: 'focus',
    composer: true,
    grid: false,
    sending: false,
    focused: false,
    wantsText: true,
  } as const;
  expect(platformEvent(e)).toBe('saveDraft');
  expect(platformEvent({ ...e, sending: true })).toBe('keep');
  expect(platformEvent({ ...e, grid: true })).toBe('keep');
  expect(platformEvent({ ...e, focused: true })).toBe('keep');
  expect(platformEvent({ ...e, focused: true, grid: true })).toBe('hideGrid');
  expect(platformEvent({ ...e, composer: false })).toBe('blur');
  expect(platformEvent({ ...e, composer: false, wantsText: false })).toBe('keep');
  expect(platformEvent({ ...e, composer: false, focused: true })).toBe('focus');
});
