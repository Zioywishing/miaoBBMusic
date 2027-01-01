import { expect, test } from 'bun:test';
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
