import { expect, test } from 'bun:test';
import { tracksEvent } from './tracks';

const selection = { primary: null, secondary: null, offset: 0, page: null };
const preferences = {
  language: 'zh-CN',
  subtitles: true,
  chapters: true,
  danmaku: true,
  showDanmaku: true,
};
const tracks = [
  { language: 'en', ai: false, state: 'loading' },
  { language: 'ai-zh', ai: true, state: 'idle' },
  { language: 'zh-Hans', ai: false, state: 'idle' },
];
const resources = {
  catalog: 'ready',
  chapters: 'idle',
  lyrics: 'ready',
  comments: 'idle',
  local: false,
  bilingual: false,
  tracks,
};
const style = {
  opacity: 0.85,
  speed: 1,
  area: 0.5,
  fontSize: 20,
  scroll: true,
  top: true,
  bottom: true,
  preventOverlap: true,
};
const sync = (overrides = {}) =>
  tracksEvent({
    type: 'sync',
    selection,
    resources,
    preferences,
    chapterResult: null,
    ...overrides,
  });
const command = (method: string, args = {}, overrides = {}) =>
  tracksEvent({
    type: 'command',
    method,
    args,
    empty: Object.keys(args).length === 0,
    selection,
    resources,
    preferences,
    style,
    showStyle: false,
    settings: 'ready',
    defaultSubtitles: true,
    lines: 21,
    busy: false,
    needLogin: false,
    ...overrides,
  });

test('local lookup precedes remote cue loads and independent chapter requests', () => {
  expect(
    sync({ resources: { ...resources, lyrics: 'idle', catalog: 'idle', tracks: [] } }),
  ).toMatchObject({
    catalog: 'start',
    lyrics: 'start',
    chapters: 'keep',
    comments: 'start',
    selection,
  });
  expect(
    sync({ resources: { ...resources, lyrics: 'loading' }, chapterResult: 'ready' }),
  ).toMatchObject({
    reuse: true,
    selection,
    chapters: 'keep',
    cues: ['cancel', 'keep', 'keep'],
  });
  expect(
    sync({
      resources: { ...resources, local: true, bilingual: true, catalog: 'error', tracks: [] },
    }),
  ).toMatchObject({
    selection: { ...selection, primary: 'lyrics', secondary: 'translation' },
    chapters: 'start',
  });
  expect(
    sync({
      preferences: { ...preferences, subtitles: false },
      resources: { ...resources, catalog: 'idle', tracks: [] },
    }),
  ).toMatchObject({
    catalog: 'keep',
    chapters: 'start',
    lyrics: 'keep',
  });
});

test('language changes cancel stale cues without persisting automatic matches', () => {
  expect(sync()).toMatchObject({
    selection: { primary: { online: 2 } },
    cues: ['cancel', 'keep', 'start'],
  });
  const next = { ...preferences, language: 'AI-ZH' };
  const event = {
    type: 'settings',
    tracks,
    previous: preferences,
    next,
    selection: { primary: { online: 0 }, secondary: { online: 1 }, page: 3, offset: 500 },
  };
  expect(tracksEvent(event)).toEqual({
    selection: { primary: { online: 1 }, secondary: null, page: 0, offset: 500 },
    resetSubtitles: false,
    resetChapters: false,
    resetComments: false,
  });
  const local = { ...selection, primary: 'lyrics', secondary: 'translation' };
  expect(tracksEvent({ ...event, selection: local })).toMatchObject({ selection: local });
  expect(command('primary', { track: 1 })).toMatchObject({
    patch: { subtitlePreferredLan: 'ai-zh' },
  });
  expect(command('primary', { track: 1 }, { defaultSubtitles: false })).not.toHaveProperty('patch');
  expect(
    command('secondary', { track: 1 }, { selection: { ...selection, primary: { online: 1 } } }),
  ).toHaveProperty('error');
  expect(command('secondary', { track: null })).toEqual({ selection });
});

test('retry only a failed selected cue or eligible resource', () => {
  const chosen = { ...selection, primary: 'lyrics', secondary: { online: 0 } } as const;
  const state = {
    selection: chosen,
    resources: { ...resources, local: true, tracks: [{ ...tracks[0], state: 'error' }] },
  };
  expect(command('retry', { target: 'secondary' }, state)).toEqual({ cue: 0 });
  for (const target of ['primary', 'catalog', 'lyrics', 'settings', 'danmaku', 'chapters'])
    expect(command('retry', { target }, state)).toHaveProperty('error');
  expect(command('retry', { target: 'catalog' }, { ...state, needLogin: true })).toEqual({
    retry: 'catalog',
    selection: { ...chosen, secondary: null },
  });
  expect(command('retry', { target: 'lyrics' }, { busy: true })).toHaveProperty('error');
});

test('absolute toggles, native f32 cycles and serialized patches remain idempotent', () => {
  expect(command('subtitles')).toEqual({ subtitles: false });
  expect(command('subtitles', { enabled: true })).toEqual({ subtitles: true });
  expect(command('danmaku', { enabled: true })).toEqual({ danmaku: true });
  expect(command('danmaku', { enabled: null })).toHaveProperty('error');
  expect(command('style', { key: 'top', value: false })).toMatchObject({
    patch: { danmaku: { blockTop: true } },
  });
  expect(command('style', { key: 'opacity', value: 0.85 })).not.toHaveProperty('patch');
  expect(
    command('style', { key: 'speed' }, { style: { ...style, speed: Math.fround(1.6) } }),
  ).toMatchObject({ patch: { danmaku: { speed: 0.6 } } });
  expect(command('style', { key: 'fontSize', value: '16' })).toHaveProperty('error');
  expect(command('offset', { ms: -6000 })).toEqual({ selection: { ...selection, offset: -5000 } });
  expect(command('lines', { page: 1 })).toEqual({ selection: { ...selection, page: 1 } });
  expect(command('lines', { page: 2 })).toHaveProperty('error');
  for (const saving of [true, false])
    for (const pending of [true, false])
      expect(tracksEvent({ type: 'flush', saving, pending })).toBe(!saving && pending);
});

test('lyric intent requires the same part and revision, deletion preserves other choices', () => {
  const event = {
    type: 'lyric',
    selection,
    op: 'translation',
    hasInput: true,
    blank: true,
    enabled: true,
    samePart: true,
    sameRevision: true,
    busy: false,
    ready: true,
    local: true,
    bilingual: true,
  };
  expect(tracksEvent(event)).toMatchObject({ op: 'clearTranslation' });
  for (const op of [
    'line',
    'translation',
    'rename',
    'time',
    'file',
    'paste',
    'remove',
    'export',
    'edit',
  ]) {
    for (const stale of [{ samePart: false }, { sameRevision: false }, { busy: true }])
      expect(tracksEvent({ ...event, op, ...stale })).toHaveProperty('error');
  }
  expect(tracksEvent({ ...event, op: 'edit' })).toEqual({
    selection: { primary: 'lyrics', secondary: 'translation', offset: 0, page: 0 },
  });
  const result = {
    type: 'lyricResult',
    selection: { primary: 'lyrics', secondary: 'translation', offset: 500, page: 1 },
    outcome: 'saved',
    lines: 3,
    bilingual: false,
    hadTranslation: true,
  };
  expect(tracksEvent(result)).toMatchObject({
    selection: { secondary: null, offset: 500, page: 1 },
  });
  expect(tracksEvent({ ...result, outcome: 'imported', bilingual: true })).toMatchObject({
    selection: { primary: 'lyrics', secondary: 'translation', offset: 0, page: null },
  });
  expect(tracksEvent({ ...result, outcome: 'removed', lines: 0 })).toMatchObject({ selection });
  expect(tracksEvent({ ...result, outcome: 'changed', lines: 0 })).toMatchObject({
    selection: { ...selection, offset: 500 },
  });
});

test('media windows include two slowest traversals and bound the input burst per second', () => {
  expect(sync()).toMatchObject({ window: [6000, 25000, 40] });
});
