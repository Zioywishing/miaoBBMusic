import { expect, test } from 'bun:test';
import { Settings } from '../settings';
import { createSession } from './index';

const alice = { uid: '18446744073709551615', status: 'authenticated' };
const bob = { ...alice, uid: '18446744073709551614' };
const original = {
  themeMode: 'light',
  showComments: true,
  autoPlayNext: false,
  enablePlayQueue: true,
};
function setup() {
  const settings = new Settings();
  const run = createSession(settings);
  type Input = Parameters<typeof run>[0];
  // Decode the same JSON projections as the native owner.
  const send = (event: Input) => JSON.parse(JSON.stringify(run(event)));
  send({ op: 'boot', auth: alice, settings: original });
  return { settings, send };
}
test('account switch and return reject the entire earlier page and snapshot, including ABA', () => {
  const { send, settings } = setup();
  const first = send({ op: 'begin' });
  const newer = send({ op: 'begin' });
  expect(send({ op: 'page', stamp: first, auth: alice, settings: {} }).stale).toBe(true);
  expect(send({ op: 'page', stamp: newer, auth: bob, settings: original }).changed).toBe(true);
  expect(send({ op: 'snapshot', stamp: newer, auth: alice, settings: {} }).stale).toBe(true);
  const back = send({ op: 'begin' });
  expect(send({ op: 'login', stamp: back, auth: alice, settings: original }).redirect).toBe(
    'search',
  );
  expect(send({ op: 'snapshot', stamp: first, auth: bob, settings: {} }).stale).toBe(true);
  expect(settings.values).toEqual(original);
});
test('page, queue and track intents serialize, failing one retains later edits and invalidates stale reads', () => {
  const { send, settings } = setup();
  const read = send({ op: 'begin' });
  const stage = (kind: string, patch: Record<string, unknown>) =>
    send({
      op: 'stage',
      origin:
        kind === 'page'
          ? { kind, generation: 4, ticket: 17 }
          : { kind: kind === 'tracks' ? 'tracks' : 'queue' },
      patch,
    });
  stage('page', { themeMode: 'dark', showComments: false });
  const a = send({ op: 'next' });
  stage('queue', { autoPlayNext: true });
  stage('tracks', { subtitlePreferredLan: 'en' });
  stage('page', { showComments: true });
  expect(send({ op: 'next' })).toBeNull();
  expect(send({ op: 'finish', id: a.id + 1, settings: null }).stale).toBe(true);
  expect(send({ op: 'finish', id: a.id, settings: null }).settings).toEqual({
    ...original,
    autoNext: true,
    autoPlayNext: true,
    subtitlePreferredLan: 'en',
  });
  const b = send({ op: 'next' });
  const confirmed = { ...original, autoPlayNext: true };
  send({ op: 'finish', id: b.id, settings: confirmed });
  const c = send({ op: 'next' });
  expect(send({ op: 'finish', id: c.id, settings: null }).settings).toEqual(confirmed);
  const d = send({ op: 'next' });
  send({ op: 'finish', id: d.id, settings: confirmed });
  expect(send({ op: 'snapshot', stamp: read, auth: alice, settings: original }).settings).toEqual(
    confirmed,
  );
  expect(settings.saving).toBe(false);
});
test('outstanding account receipts cannot apply after logout or release another write', () => {
  const { send } = setup();
  send({ op: 'stage', origin: { kind: 'queue' }, patch: { autoPlayNext: true } });
  const old = send({ op: 'next' });
  send({ op: 'logout', auth: { status: '', uid: '' } });
  send({ op: 'stage', origin: { kind: 'tracks' }, patch: { subtitlePreferredLan: 'fr' } });
  expect(send({ op: 'next' })).toBeNull();
  expect(send({ op: 'finish', id: old.id, settings: {} }).stale).toBe(true);
  expect(send({ op: 'next' }).patch).toEqual({ subtitlePreferredLan: 'fr' });
});
test('session warnings never enter persistent preferences or leak into a new account', () => {
  const { settings, send } = setup();
  expect(send({ op: 'rejected', revision: '123' }).settings.sessionExpired).toBe(true);
  expect(settings.values).toEqual(original);
  expect(send({ op: 'dismiss', revision: '123' }).settings.sessionExpired).toBeUndefined();
  expect(send({ op: 'rejected', revision: '123' }).settings.sessionExpired).toBeUndefined();
  expect(send({ op: 'rejected', revision: '124' }).settings.sessionExpired).toBe(true);
  expect(send({ op: 'page', auth: bob, settings: original }).settings).toEqual(original);
});

test('overlapping nested preferences project independently and failed changes never affect durable playback', () => {
  const { send } = setup();
  const original = { enableMiniPlayer: true, danmaku: { enabled: true, opacity: 0.5, size: 20 } };
  send({ op: 'snapshot', auth: alice, settings: original });
  const submit = (patch: Record<string, unknown>) =>
    send({ op: 'stage', origin: { kind: 'tracks' }, patch });
  const first = submit({ enableMiniPlayer: false, danmaku: { opacity: 0.2 } });
  expect(first.policy.mini).toBe(true);
  const { id } = send({ op: 'next' });
  const second = submit({ danmaku: { enabled: false } });
  expect(second.settings.danmaku).toEqual({ enabled: false, opacity: 0.2, size: 20 });
  const failed = send({ op: 'finish', id, settings: null });
  expect(failed.policy.mini).toBe(true);
  expect(failed.settings.danmaku).toEqual({ enabled: false, opacity: 0.5, size: 20 });
  expect(original.danmaku.enabled).toBe(true);
});

test('category commits share the page and track write barrier, with failure and account cancellation', () => {
  const { send, settings } = setup();
  const old = send({ op: 'begin' });
  send({
    op: 'stage',
    origin: { kind: 'page', generation: 3, ticket: 7 },
    patch: { themeMode: 'dark' },
  });
  const page = send({ op: 'next' });
  const music = send({ op: 'category', category: 'music' });
  send({ op: 'stage', origin: { kind: 'tracks' }, patch: { subtitlePreferredLan: 'en' } });
  expect(send({ op: 'next' })).toBeNull();
  expect(settings.values.lastFeedCategory).toBeUndefined();
  const dark = { ...original, themeMode: 'dark' };
  send({ op: 'finish', id: page.id, settings: dark });
  expect(send({ op: 'next' })).toEqual({ id: music, patch: { lastFeedCategory: 'music' } });
  expect(send({ op: 'finish', id: music, settings: null }).origin.kind).toBe('feed');
  expect(settings.values).toEqual({ ...dark, subtitlePreferredLan: 'en' });
  expect(
    send({ op: 'snapshot', auth: alice, stamp: old, settings: original }).settings.themeMode,
  ).toBe('dark');
  const track = send({ op: 'next' });
  send({ op: 'finish', id: track.id, settings: { ...dark, subtitlePreferredLan: 'en' } });
  const late = send({ op: 'category', category: 'rank_game' });
  expect(send({ op: 'next' }).id).toEqual(late);
  send({ op: 'login', auth: bob, settings: original });
  expect(
    send({ op: 'finish', id: late, settings: { ...original, lastFeedCategory: 'rank_game' } }),
  ).toEqual({ stale: true });
  expect(settings.values).toEqual(original);
});

test('a banner revision is stable on duplicate rejection and cannot return with account ABA', () => {
  const controller = createSession(new Settings());
  const boot = (auth: typeof alice) => controller({ op: 'snapshot', auth, settings: original });
  boot(alice);
  controller({ op: 'rejected', revision: '1' });
  const notice = controller.expiration();
  expect(notice.expired).toBe(true);
  controller({ op: 'rejected', revision: '1' });
  expect(controller.expiration()).toEqual(notice);
  controller({ op: 'dismiss', revision: '1' });
  expect(controller.expiration().expired).toBe(false);
  boot(bob);
  boot(alice);
  expect(controller.expiration().expired).toBe(false);
  controller({ op: 'rejected', revision: '1' });
  expect(controller.expiration().revision).toBeGreaterThan(notice.revision);
  expect(controller.expiration().epoch).toBeGreaterThan(notice.epoch);
});

test('a close press racing a fresh host revision cannot acknowledge the unseen rejection', () => {
  const { send } = setup();
  expect(send({ op: 'rejected', revision: '18' }).rebindBanner).toBe(true);
  const late = send({ op: 'dismiss', revision: '19' });
  expect(late.rebindBanner).toBe(true);
  expect(late.settings.sessionExpired).toBe(true);
  expect(send({ op: 'dismiss', revision: '19' }).settings.sessionExpired).toBeUndefined();
});
test('新分 P、队列和抽屉读取同一份预览，失败后回到旧键并保留下一笔编辑', () => {
  const { send } = setup();
  send({
    op: 'snapshot',
    auth: alice,
    settings: {
      subtitleEnabled: true,
      autoNext: true,
      showDanmaku: true,
      danmaku: { enabled: true, fontSize: 17 },
      subtitlePreferredLan: ' ai-zh ',
      privateFlag: 'hidden',
    },
  });
  const read = () => send({ op: 'display' });
  expect(read()).toMatchObject({
    language: 'ai-zh',
    auto: true,
    subtitles: true,
    comments: true,
    danmaku: true,
    history: true,
    style: { fontSize: 17 },
    keepChapters: true,
    chapters: false,
  });
  expect(read()).not.toHaveProperty('privateFlag');
  const staged = send({
    op: 'stage',
    origin: { kind: 'tracks' },
    patch: { enableMiniPlayer: false, showSubtitles: false, danmaku: { enabled: false } },
  });
  expect(staged.policy.mini).toBe(true);
  expect(staged.display).toEqual(read());
  expect(read()).toMatchObject({
    mini: false,
    subtitles: false,
    danmaku: false,
    style: { fontSize: 17 },
  });
  const first = send({ op: 'next' });
  send({
    op: 'stage',
    origin: { kind: 'page', ticket: 2, generation: 1 },
    patch: { showSearchHistory: false, danmaku: { opacity: 0.35 } },
  });
  const result = send({ op: 'finish', id: first.id, settings: null });
  expect(result.display).toEqual(read());
  expect(read()).toMatchObject({
    history: false,
    mini: true,
    subtitles: true,
    danmaku: true,
    style: { fontSize: 17, opacity: 0.35 },
  });
  send({ op: 'login', auth: bob, settings: { showVideoChapters: true } });
  expect(read()).toMatchObject({
    history: true,
    language: 'zh-CN',
    subtitles: false,
    chapters: true,
    style: {},
  });
});
