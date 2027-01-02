import { expect, test } from 'bun:test';
import { chromeLayout } from '../stores/chrome';
import { chrome, destinations } from './Chrome';
import { routes, type Dest } from '../router/routes';

test('primary dock, page insets and mini player locations retain distinct rules', () => {
  expect(destinations).toEqual(['home', 'following', 'messages', 'me']);
  for (const name of Object.keys(routes) as Dest[]) {
    const normal = chrome(name, false),
      room = chrome(name, true);
    expect(normal.mini).toBe(!['detail', 'player', 'login'].includes(name));
    expect(normal.resume).toBe(normal.mini);
    expect(room.mini).toBe(false);
    expect(normal.bar).toBe(
      ![
        'home',
        'following',
        'messages',
        'me',
        'player',
        'detail',
        'dynamic',
        'article',
        'comments',
        'image',
        'search',
      ].includes(name),
    );
    expect(normal.inset).toBe(name !== 'detail' && name !== 'player');
    expect(room.inset).toBe(normal.inset && name !== 'live');
    expect(room.bar).toBe(normal.bar && name !== 'live');
  }
});

test('one chrome decision owns the phone clearance, usable safe viewport and split drawer mode', () => {
  const safe = [44, 10, 16, 8] as const;
  expect(chromeLayout(750, 844, safe, true, true, false)).toEqual({
    narrow: true,
    split: false,
    bottom: 108,
    mini: 84,
    availableWidth: 732,
    availableHeight: 608,
  });
  expect(chromeLayout(751, 844, safe, true, false, false)).toMatchObject({
    narrow: false,
    bottom: 16,
    mini: 0,
  });
  expect(chromeLayout(959, 844, safe, false, true, true)).toMatchObject({ split: false, mini: 0 });
  expect(chromeLayout(960, 844, safe, false, true, true).split).toBeTrue();
  expect(chromeLayout(960, 844, safe, false, true, true, true).split).toBeFalse();
  expect(chromeLayout(1280, 844, safe, false, true, false).split).toBeFalse();
});
