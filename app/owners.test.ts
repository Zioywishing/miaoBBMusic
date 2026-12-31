import { expect, test } from 'bun:test';
import { Capabilities } from './services/reads';
import { createOwners } from './createOwners';
import { selection } from './features/episodes/selection';
import { compose, isNativePage, nativePageMeta, plans } from './router/pages';

// Exercise the assembled graph with the JSON boundary used by Program. No
// controller state can be observed by reading a mutable test-only property.
function mount() {
  const owner = createOwners(
    new Capabilities({
      suggest: () => true,
      unread: () => true,
      readSystem: () => true,
      cancel: () => true,
    }),
  );
  return (key: keyof typeof owner, data: unknown) => {
    const invoke = owner[key] as (v: unknown) => unknown;
    return JSON.parse(JSON.stringify(invoke(data) ?? null));
  };
}
const alice = { uid: '18446744073709551615', status: 'authenticated' };
const bob = { ...alice, uid: '18446744073709551614' };
const a = { name: 'favorites', params: { pick: 'BV1AAA' } };
const b = { name: 'favorites', params: { pick: 'BV1BBB' } };
const choice = (video: string) => ({
  op: 'draft',
  p: { pick: video },
  rows: [{ scope: 'cloud', id: alice.uid, active: false }],
  pending: false,
  loading: false,
});
test('favorite membership survives tab changes but cannot leak to a new video, account or VM', () => {
  const call = mount();
  call('session', { op: 'boot', auth: alice, settings: {} });
  const enter = (route: typeof a) => call('navigation', { op: 'lifecycle', step: 'select', route });
  enter(a);
  const q = choice(a.params.pick);
  const patch = call('library', q).choices[0].patch;
  const edit = { op: 'editFavorite', video: a.params.pick, edit: patch.favoriteEdit };
  expect(call('library', edit)).toBe(true);
  enter({ ...a, params: { ...a.params, tab: 'cloud' } } as typeof a);
  expect(call('library', q).submit.addFolderIds).toEqual([alice.uid]);
  expect(call('library', q).tabs).toEqual({ pick: a.params.pick });
  expect(mount()('library', q).choices[0].checked).toBe(false);
  enter(b);
  enter(a);
  expect(call('library', edit)).toBe(false);
  const fresh = { ...edit, edit: call('library', q).choices[0].patch.favoriteEdit };
  expect(call('library', fresh)).toBe(true);
  call('session', { op: 'page', auth: bob, settings: {} });
  expect(call('library', q).choices[0].checked).toBe(false);
  expect(call('library', fresh)).toBe(false);
});
test('navigation cancels old work across A B back A and never settles a later append', () => {
  const call = mount();
  const step = (step: string, generation: number, route?: typeof a) =>
    call('navigation', { op: 'lifecycle', step, generation, route });
  expect(step('start', 0, a).loading).toBe(true);
  const token = call('navigation', { op: 'push', from: a });
  expect(step('cancel', 0).generation).toBe(1);
  step('start', 1, b);
  expect(call('navigation', { op: 'back' })).toEqual({ action: 'pop', id: token.id });
  step('cancel', 1);
  step('start', 2, a);
  expect(step('resolved', 0)).toMatchObject({ current: false, fetching: true });
  step('resolved', 2);
  expect(step('append', 2).appending).toBe(true);
  expect(step('resolved', 1)).toMatchObject({ current: false, appending: true });
  expect(step('finishAppend', 2).appending).toBe(false);
});
test('composer retains a failed transmission and rejects a second send until settled', () => {
  const call = mount();
  const address = { video: 'BV1', oid: alice.uid, kind: 1, aid: '', root: '', parent: '' };
  const open = { type: 'begin', address, grid: false };
  const send = { type: 'send', pending: false, busy: false, text: true };
  expect(call('composer', open).restore).toBe(false);
  expect(call('composer', send).submit).toBe(true);
  expect(call('composer', send).submit).toBe(false);
  expect(call('composer', { type: 'sendFailed' })).toEqual({ failed: true, sending: false });
  expect(call('composer', { type: 'close', save: true, text: true }).keep).toBe(true);
  expect(call('composer', { ...open, address: { ...address, oid: bob.uid } }).restore).toBe(false);
  call('composer', { type: 'close', save: false, text: false });
  expect(call('composer', open).restore).toBe(true);
  call('composer', { type: 'leave' });
  expect(call('composer', open).restore).toBe(false);
});
test('an obsolete notice cannot activate or dismiss a newer action, nesting restores once', () => {
  const call = mount();
  const offer = () => call('overlays', { op: 'offer', lifetime: 1500 }).ticket;
  const first = offer(),
    last = offer();
  expect(call('overlays', { op: 'expire', ticket: first })).toBe(false);
  expect(call('overlays', { op: 'activate', ticket: last })).toBe(true);
  expect(call('overlays', { op: 'activate', ticket: last })).toBe(false);
  expect(call('overlays', { op: 'activate', ticket: offer(), elapsed: true })).toBe(false);
  call('overlays', { op: 'show', kind: 'drawer', capture: false });
  expect(call('overlays', { op: 'show', kind: 'menu', capture: true }).capture).toBe(true);
  call('overlays', { op: 'show', kind: 'input', capture: true });
  const close = { op: 'close', animate: true, reduced: false, playing: true };
  expect(call('overlays', close).mode).toBe('restore');
  expect(call('overlays', close).mode).toBe('keep');
});
test('updates cannot install after close, cancellation or a newer request', () => {
  const call = mount();
  const update = (e: unknown) => call('updater', e);
  const check = update({ type: 'check', fixture: false });
  expect(update({ type: 'check', fixture: false }).action).toBe('ignore');
  expect(update({ type: 'checked', id: check.id + 1, available: true })).toBe(false);
  expect(update({ type: 'checked', id: check.id, available: true })).toBe(true);
  const open = () => call('overlays', { op: 'show', kind: 'update', capture: true });
  const begin = { type: 'begin', canInstall: true };
  open();
  const old = update(begin);
  call('overlays', { op: 'close', animate: false, playing: false, reduced: true });
  open();
  const current = update(begin);
  expect(update({ type: 'downloaded', id: old.id, verified: true })).toBe(false);
  expect(update({ type: 'downloaded', id: current.id, verified: true })).toBe(true);
  expect(update({ type: 'installation', id: 17 })).toBe(true);
  const result = { type: 'result', id: 17, status: 'Launched', verified: true, message: null };
  expect(update(result).action).toBe('ready');
  expect(update({ ...result, status: 'Cancelled' }).action).toBe('ready');
  expect(update(result).action).toBe('ignore');
  expect(update(begin).action).toBe('install');
});
test('file replies are one shot, never consume another generation or a new account', () => {
  const call = mount();
  call('session', { op: 'boot', auth: alice, settings: {} });
  const action = { id: alice.uid, phase: 'choosing', page: 4 };
  expect(call('documents', { type: 'bind', ...action })).toBe(true);
  expect(call('documents', { ...action, id: bob.uid, type: 'settle' })).toBe(false);
  expect(call('documents', { ...action, type: 'settle', page: 5 })).toBe(false);
  expect(call('documents', { ...action, type: 'settle' })).toBe(false);
  expect(call('documents', { type: 'bind', ...action })).toBe(true);
  call('session', { op: 'logout', auth: { status: '', uid: '' } });
  expect(call('documents', { ...action, type: 'settle' })).toBe(false);
});
test('download decisions isolate candidate reads, write batches and account epochs', () => {
  const call = mount(),
    send = (event: unknown) => call('downloads', event);
  const read = { op: 'options', video: 'BV1', part: alice.uid, page: 4 };
  const first = send(read);
  expect(send(read).load).toBe(false);
  const next = send({ ...read, page: 5 });
  expect(send({ op: 'received', id: first.id, page: 5, ok: true })).toBe(false);
  expect(send({ op: 'received', id: next.id, page: 5, ok: true })).toBe(true);
  expect(send({ op: 'received', id: next.id, page: 5, ok: false })).toBe(false);
  const step = { op: 'step', remaining: 2, id: null, skipped: 0, receipt: null };
  const batch = send(step);
  expect(batch.delay).toBe(0);
  expect(
    send({ ...step, id: batch.id, remaining: 1, receipt: { kind: 'failed', error: '暂不可用' } })
      .delay,
  ).toBe(120);
  send({ op: 'reset' });
  expect(send({ ...step, id: batch.id }).error).toContain('取消');
});
test('portal retries supersede old results, live reconnect retains only the same room toggle', () => {
  const call = mount(),
    send = (e: unknown) => call('social', e);
  const begin = { type: 'requestPortal', signedIn: true, refresh: true, force: false };
  const a = send(begin);
  expect(send(begin)).toBeNull();
  const b = send({ ...begin, force: true });
  expect(send({ type: 'receivePortal', epoch: a, success: true })).toBe(false);
  expect(send({ type: 'receivePortal', epoch: b, success: true })).toBe(true);
  expect(send({ type: 'receivePortal', epoch: b, success: false })).toBe(false);
  const chat = {
    type: 'liveChat',
    live: true,
    requested: true,
    room: alice.uid,
    active: '',
    fresh: true,
  };
  expect(send(chat).enabled).toBe(true);
  expect(send({ type: 'liveToggle', room: alice.uid })).toBe(false);
  expect(send({ ...chat, active: alice.uid, refresh: true }).enabled).toBe(false);
  expect(send({ ...chat, active: alice.uid, room: bob.uid }).enabled).toBe(true);
  expect(() => send({ type: 'liveToggle', room: alice.uid })).toThrow();
});
test('plugin consent is revoked on ABA, scene confirmation and platform callbacks are single use', () => {
  const call = mount(),
    send = (e: unknown) => call('plugins', e);
  const preview = { id: 'effect', revision: '2' };
  const consent = {
    type: 'consent',
    base: { ...preview, revision: '1' },
    target: preview,
    preview,
  };
  expect(send(consent)).toBe(true);
  expect(send({ ...consent, type: 'observePreview', preview: { ...preview, revision: '3' } })).toBe(
    false,
  );
  expect(send({ ...consent, type: 'consume' })).toBeNull();
  const scene = { type: 'acceptScene', job: send({ type: 'requestScene' }), epoch: 8, current: 8 };
  expect(send(scene)).toBe(true);
  expect(send(scene)).toBe(false);
  expect(send({ ...scene, type: 'applyScene' })).toBe(true);
  expect(send({ ...scene, type: 'applyScene' })).toBe(false);
  for (const [seq, expected] of [
    [bob.uid, true],
    [alice.uid, true],
    ['0', true],
    ['0', false],
    [alice.uid, false],
  ])
    expect(send({ type: 'sequence', seq })).toBe(expected);
});
test('on-demand, cloud part replacement, replay, live aliases and stop share one playback epoch', () => {
  const call = mount(),
    send = (e: unknown) => call('player', e);
  const play = { op: 'play', target: { video: 'BV1', part: alice.uid }, resume: true };
  const first = send(play);
  expect(first.action).toBe('start');
  expect(send(play)).toMatchObject({ action: 'replay', epoch: first.epoch, resume: false });
  const resolved = { op: 'resolved', video: 'BV1', epoch: first.epoch, part: bob.uid };
  expect(send(resolved).epoch).toBeGreaterThan(first.epoch);
  expect(send(resolved)).toBeNull();
  expect(send({ op: 'match', target: play.target })).toBe(false);
  send({ op: 'play', target: { room: '18' }, resume: false });
  expect(send({ op: 'room', room: alice.uid, short: '18', available: true })).toBe('update');
  expect(send({ op: 'match', target: { room: alice.uid } })).toBe(true);
  send({ op: 'stop' });
  expect(send({ op: 'match', target: { room: alice.uid } })).toBe(false);
});
test('drawer and detail share tab order while preserving their different defaults and counts', () => {
  const q = {
    parts: 2,
    episodes: 4,
    chapters: 2,
    items: 6,
    enabled: true,
    selected: '',
    playMode: 'loop',
    preferred: null,
    playing: 1,
    sections: 3,
  };
  const detail = selection({ ...q, surface: 'detail', pgc: true, declared: alice.uid });
  const drawer = selection({ ...q, surface: 'drawer', currentItem: true });
  expect(drawer.tabs.map((t) => t.id)).toEqual(detail.tabs.map((t) => t.id));
  expect(detail.tabs[1]).toMatchObject({ title: '选集', count: alice.uid });
  expect(drawer.tabs[1]).toMatchObject({ title: '合集', count: '4' });
  expect(detail.active).toBe('season');
  expect(drawer.active).toBe('queue');
  expect(detail.label).toBe(drawer.label);
  expect(detail.section).toBe(drawer.section);
});

test('routes restore screen fields on back, and reset handles, inputs and notice tickets on account changes', () => {
  const detailRoute = { name: 'detail', params: { videoId: 'BV1AAA' } };
  const otherRoute = { name: 'space', params: { mid: '12345' } };
  const call = mount();
  const nav = (e: unknown) => call('navigation', e);
  call('session', { op: 'boot', auth: alice, settings: {} });
  const { generation } = nav({ op: 'lifecycle', step: 'start', route: detailRoute });
  const action = { op: 'intent', generation, intent: { kind: 'descriptionOpen', value: true } };
  expect(nav(action)).toEqual({ page: { descriptionOpen: true } });
  expect(nav({ op: 'control', generation, control: { unknown: 'leak' } })).toBeNull();
  const section = { $u64: alice.uid };
  expect(nav({ op: 'intent', generation, intent: { kind: 'section', id: section } })).toEqual({
    page: { descriptionOpen: true, watchSection: section, seasonFilter: '' },
  });
  expect(nav({ op: 'readView' }).descriptionOpen).toBe(true);
  const { id } = nav({ op: 'push', from: detailRoute });
  nav({ op: 'lifecycle', step: 'cancel', generation });
  expect(nav(action)).toBeNull();
  expect(nav({ op: 'readView' })).toEqual({});
  nav({ op: 'lifecycle', step: 'start', route: otherRoute });
  expect(nav({ op: 'back' })).toEqual({ action: 'pop', id });
  expect(nav({ op: 'readView' }).descriptionOpen).toBe(true);
  nav({ op: 'put', key: 'favorites:cloud' });
  nav({ op: 'push', from: detailRoute });
  const { ticket } = call('overlays', { op: 'offer', lifetime: 1000 });
  const stamp = call('session', { op: 'begin' });
  expect(call('session', { op: 'snapshot', auth: bob, settings: {}, stamp }).reload).toBe(true);
  expect(nav({ op: 'back' })).toEqual({ action: 'host' });
  expect(nav({ op: 'get', key: 'favorites:cloud' })).toBeNull();
  expect(call('overlays', { op: 'activate', ticket })).toBe(false);
});

test('host receipts distinguish a missing flag from a task that changed on another screen', () => {
  const send = mount();
  const complete = (method: string, flags = {}) =>
    send('library', { op: 'completion', method, ...flags });
  expect(complete('downloads.pause')).toBe('已暂停下载');
  expect(complete('downloads.pause', { paused: false })).toBe('任务状态已变化');
  expect(complete('downloads.remove', { removed: false })).toBe('下载任务已移除');
  expect(complete('history.cloudShadowSet', { paused: true })).toBe('已暂停云端记录');
  expect(complete('comments.like', { liked: true })).toBe('已点赞');
  expect(complete('cache.clear', { cleared: '1.6 GiB' })).toBe('已清理 1.6 GiB');
  expect(complete('constructor')).toBe('已更新');
});

test('page actions belong to a mounted instance and expire with their account', () => {
  const call = mount();
  const nav = (e: unknown) => call('navigation', e);
  const start = (name: string, params = {}) =>
    nav({ op: 'lifecycle', step: 'start', route: { name, params } }).generation;
  const dispatch = (generation: number, intent: unknown, stamp?: number) =>
    nav({ op: 'intent', generation, intent, stamp });
  call('session', { op: 'boot', auth: alice, settings: {} });
  const first = start('home');
  for (const control of [
    { watchSection: '99' },
    { draftPattern: 'test' },
    { drawerQuery: 'xyz' },
    { filterOpen: true },
  ]) {
    expect(nav({ op: 'control', generation: first, control })).toBeNull();
  }
  const search = { kind: 'searchFilters', value: true };
  const query = { kind: 'findEpisode', text: 'xyz' };
  const section = { kind: 'section', id: { $u64: alice.uid } };
  for (const action of [section, { kind: 'pattern', text: 'test' }, query, search])
    expect(dispatch(first, action)).toBeNull();
  expect(nav({ op: 'readView' })).toEqual({});
  const open = (section = 'queue') =>
    call('overlays', { op: 'show', kind: 'drawer', section, capture: false }).stamp;
  const play = (part: string) =>
    call('player', { op: 'play', target: { video: 'a', part }, resume: false });
  play('42');
  const settings = open('settings');
  expect(dispatch(first, query, settings)).toBeNull();
  const ticket = open();
  expect(dispatch(first, query, settings)).toBeNull();
  expect(dispatch(first, { kind: 'findSubtitle', text: 'boom' }, ticket)).toBeNull();
  expect(dispatch(first, query, ticket)).toEqual({ tray: { drawerQuery: 'xyz' } });
  expect(nav({ op: 'readView' })).toEqual({});
  call('overlays', { op: 'close', animate: true, reduced: false, playing: true });
  expect(dispatch(first, query, ticket)).toBeNull();
  const next = open();
  expect(dispatch(first, query, ticket)).toBeNull();
  expect(dispatch(first, query, next)).toEqual({ tray: { drawerQuery: 'xyz' } });
  play('43');
  expect(dispatch(first, query, next)).toBeNull();
  expect(nav({ op: 'readView' })).toEqual({});
  nav({ op: 'lifecycle', step: 'cancel', generation: first });
  const detail = start('detail', { videoId: 'BV1' });
  expect(dispatch(detail, section)).toEqual({
    page: { watchSection: section.id, seasonFilter: '' },
  });
  nav({
    op: 'change',
    from: { name: 'detail', params: {} },
    to: { name: 'live', params: { roomId: '1' } },
  });
  expect(dispatch(detail, section)).toBeNull();
  nav({ op: 'push', from: { name: 'detail', params: {} } });
  nav({ op: 'lifecycle', step: 'cancel', generation: detail });
  const liveGen = start('live', { roomId: '1' });
  const liveDesc = { kind: 'description', open: true };
  expect(dispatch(liveGen, liveDesc)).toEqual({ page: {} });
  expect(dispatch(detail, section)).toBeNull();
  for (const auth of [bob, alice]) {
    call('session', {
      op: 'snapshot',
      stamp: call('session', { op: 'begin' }),
      auth,
      settings: {},
    });
    const current = start('live', { roomId: '1' });
    expect(nav({ op: 'readView' })).toEqual({});
    expect(dispatch(liveGen, liveDesc)).toBeNull();
    expect(dispatch(current, liveDesc)).toEqual({ page: {} });
  }
});

test('same route name cannot transfer video or live controls to a new identity', () => {
  const call = mount();
  const mountPage = (name: string, params: object) =>
    call('navigation', { op: 'lifecycle', step: 'select', route: { name, params } }).generation;
  const action = (generation: number, intent: object) =>
    call('navigation', { op: 'intent', generation, intent });
  const view = () => call('navigation', { op: 'readView' });
  const liveA = mountPage('live', { roomId: '100' });
  const liveDesc = { kind: 'description', open: true };
  expect(action(liveA, liveDesc)).toEqual({ page: {} });
  mountPage('live', { roomId: '200' });
  expect(view()).toEqual({});
  mountPage('image', {});
  expect(action(liveA, liveDesc)).toBeNull();
  mountPage('live', { roomId: '100' });
  expect(view()).toEqual({});
  const video = mountPage('detail', { videoId: 'BV1' });
  expect(action(video, { kind: 'descriptionOpen', value: true }).page.descriptionOpen).toBe(true);
  mountPage('detail', { videoId: 'BV1', partId: '22' });
  expect(view().descriptionOpen).toBe(true);
  mountPage('detail', { videoId: 'BV2' });
  expect(view()).toEqual({});
});

test('migrated M0-M5 pure-TS routes are absent from legacy plans/compose and expose nativePageMeta', () => {
  const migrated = [
    'home',
    'ranking',
    'search',
    'favorites',
    'history',
    'later',
    'me',
    'settings',
    'login',
    'messages',
    'downloads',
    'plugins',
    'plugin',
    'following',
    'space',
    'collection',
    'groups',
    'dynamic',
    'article',
    'comments',
    'image',
  ] as const;
  expect(Object.keys(plans).sort()).toEqual(['detail', 'live', 'player']);
  for (const route of migrated) {
    expect(isNativePage(route)).toBe(true);
    expect(plans[route]).toBeUndefined();
    expect(() =>
      compose({
        route,
        w: 1280,
        h: 800,
        dpr: 1,
        top: 0,
        bottom: 0,
        mini: 0,
        params: {},
        settings: null,
        systemDark: false,
        fullscreen: false,
        reduced: true,
        loading: false,
      }),
    ).toThrow('Unknown view');
    const meta = nativePageMeta(route, {
      route,
      w: 1280,
      h: 800,
      dpr: 1,
      top: 0,
      bottom: 0,
      mini: 0,
      params: {},
      settings: null,
      systemDark: false,
      fullscreen: false,
      reduced: true,
      loading: false,
    });
    expect(meta.surface).toBe('scroll');
  }
});

test('singleton DomainStores share DownloadsDomain state and reset atomically on account switch', () => {
  const owner = createOwners(
    new Capabilities({
      suggest: () => true,
      unread: () => true,
      readSystem: () => true,
      cancel: () => true,
    }),
  );
  const { stores } = owner.selectors;
  owner.session({ op: 'boot', auth: alice, settings: { enablePlayQueue: true } });

  // Single-source settings -> downloads.queueVisible & favorites.queueVisible
  expect(stores.downloads.queueVisible()).toBe(true);
  expect(stores.favorites.queueVisible()).toBe(true);
  expect(stores.watchLater.queueVisible()).toBe(true);
  expect(stores.ranking.queueVisible()).toBe(true);

  // DownloadsDomain cross-surface coherence: page sync populates drawer candidate lookup & invalidates cache on mutation
  const read = { op: 'options', video: 'BV1COH', part: '100', page: 1 } as const;
  const first = owner.downloads(read) as { load: boolean; id: number };
  expect(first.load).toBe(true);
  expect(owner.downloads({ op: 'received', id: first.id, page: 1, ok: true })).toBe(true);
  expect((owner.downloads(read) as { load: boolean }).load).toBe(false);

  stores.downloads.sync({
    known: true,
    loading: false,
    tab: 'all',
    totalBytes: 1024,
    quotaBytes: 2 * 1024 ** 3,
    coarse: false,
    items: [
      {
        id: 'dl-1',
        videoId: 'BV1COH',
        partId: '100',
        title: '测试视频',
        partTitle: 'P1',
        coverAsset: '',
        mode: 'video',
        quality: 80,
        qualityLabel: '1080P',
        status: 'completed',
        downloadedBytes: 1024,
        totalBytes: 1024,
        speedBytesPerSec: 0,
        errorCode: null,
        httpStatus: null,
        errorMessage: null,
      },
    ],
  });
  const rows = owner.downloads({
    op: 'rows',
    episodes: false,
    video: 'BV1COH',
    part: '100',
    rows: [{ video: 'BV1COH', part: '100', label: 'P1', index: 0, raw: '', mode: '' }],
  }) as { items: Array<{ status: string; recordStatus: string }> };
  expect(rows.items[0]?.status).toBe('completed');
  expect(rows.items[0]?.recordStatus).toBe('completed');

  // Mutate transient states across multiple singleton domain stores & open TS overlay
  stores.search.setDraft('音乐测试');
  stores.search.toggleFilters();
  stores.favorites.setLocalQuery('本地筛选');
  stores.settings.setDraftPattern('屏蔽词');
  stores.overlay.openConfirm({ message: '测试弹窗', onConfirm: () => {} });
  expect(stores.overlay.isOpen()).toBe(true);
  expect(stores.search.draft()).toBe('音乐测试');
  expect(stores.favorites.localQuery()).toBe('本地筛选');
  expect(stores.settings.draftPattern()).toBe('屏蔽词');

  // Account switch resets ALL singleton domain stores & overlays atomically
  const stamp = owner.session({ op: 'begin' }) as unknown as {
    epoch: number;
    revision: number;
    read: number;
  };
  owner.session({ op: 'snapshot', auth: bob, settings: { enablePlayQueue: false }, stamp });
  expect(stores.overlay.isOpen()).toBe(false);
  expect(stores.search.draft()).toBe('');
  expect(stores.search.filtersOpen()).toBe(false);
  expect(stores.favorites.localQuery()).toBe('');
  expect(stores.settings.draftPattern()).toBe('');
  expect(stores.downloads.items()).toEqual([]);
  expect(stores.downloads.queueVisible()).toBe(false);
  expect((owner.downloads(read) as { load: boolean }).load).toBe(true);
});
