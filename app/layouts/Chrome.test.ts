import { expect, test } from 'bun:test';
import { chrome, placePrompt, destinations } from './Chrome';
import { routes, type Dest } from '../router/routes';

test('the same presentation owns the active and outgoing editor, including at the compact boundary', () => {
  const dialog = { left: 0, top: 10, right: 620, bottom: 260, edit: true, closing: false };
  const base = { ...dialog, composer: false, hasInput: false, method: 'watch.send' };
  expect(placePrompt(null, 750, false, 0)).toEqual({});
  expect(placePrompt(base, 750, false, 7)).toEqual({ dialog: { ...dialog, presentation: 7 } });
  expect(placePrompt({ ...base, composer: true }, 750, false, 7)).toEqual({
    editor: { kind: 'comment', sheet: true },
  });
  expect(placePrompt({ ...base, composer: true, closing: true }, 751, true, 7)).toEqual({
    editor: { kind: 'comment', sheet: false },
  });
  for (const method of ['live.sendDanmaku', 'danmaku.send']) {
    const prompt = { ...base, method };
    const placeholder = method === 'live.sendDanmaku' ? '发条直播弹幕…' : '发个弹幕见证当下…';
    expect(placePrompt(prompt, 750, false, 8)).toEqual({
      editor: { kind: 'inline', label: '发送', enabled: false, placeholder },
    });
    expect(placePrompt({ ...prompt, closing: true }, 1000, true, 8)).toEqual({
      editor: { kind: 'inline', label: '发送', enabled: false, placeholder },
    });
    expect(placePrompt({ ...prompt, hasInput: true }, 751, true, 8).editor).toMatchObject({
      kind: 'inline',
      enabled: true,
    });
    expect(placePrompt(prompt, 751, false, 8)).toEqual({ dialog: { ...dialog, presentation: 8 } });
    expect(placePrompt({ ...prompt, edit: false }, 320, true, 9)).toEqual({
      dialog: { ...dialog, edit: false, presentation: 9 },
    });
  }
});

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
