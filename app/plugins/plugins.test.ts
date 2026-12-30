import { expect, test } from 'bun:test';
import { pluginsEvent } from './index';
import { action, catalog, surface, type Action, type Catalog } from './management';
import { command, type Command } from './controller';
import { scene } from './scenes';

const target = { id: 'example.mbx', revision: '9007199254740993' };
const item = { ...target, name: '试音', controller: true, enabled: true, ready: true };
const catalogInput: Catalog = {
  type: 'catalog',
  items: [item],
  scanned: true,
  complete: true,
  loading: false,
  failed: false,
};
const act = (method: string, overrides: Partial<Action> = {}) =>
  action({
    type: 'action',
    method,
    target,
    item,
    page: 'plugin',
    shown: true,
    ...overrides,
  });
const controller = (key: string, data: Partial<Command> = {}) =>
  command({ type: 'command', command: key, ...data });

test('M02 install, signer change, defer and activation each require the current target', () => {
  const preview = { ...target, revision: '9007199254740992', signerChanged: true };
  const view = catalog({ ...catalogInput, preview });
  const install = { page: 'plugins', target: preview, preview };
  expect(view.preview?.replace).toBe(true);
  expect(view.preview?.warning).toContain('签名');
  expect(act('install', install).op).toBe('reject');
  const confirmed = view.preview!.confirm;
  expect(act('install', { ...install, confirmed })).toEqual({ op: 'send' });
  expect(act('defer', { ...install, confirmed, playing: true })).toEqual({ op: 'defer' });
  expect(act('defer', { ...install, confirmed, playing: false })).toEqual({ op: 'install' });
  expect(act('defer', { ...install, confirmed, item: null }).op).toBe('reject');
  expect(act('install', { ...install, confirmed, target }).op).toBe('reject');
  expect(act('install', { ...install, confirmed, pending: true }).op).toBe('reject');
  expect(act('discard', install).op).toBe('send');
  expect(act('import', { page: 'plugins', preview }).op).toBe('reject');
  const disabled = { ...item, enabled: false, native: true };
  const permission = catalog({ ...catalogInput, items: [disabled] }).items[item.id]!.enable;
  expect(permission).toContain('私有数据');
  expect(act('enable', { item: disabled, confirmed }).op).toBe('reject');
  expect(act('enable', { item: disabled, confirmed: permission }).op).toBe('enable');
  expect(act('enable', { item: disabled, confirmed: permission, shown: false }).op).toBe('reject');
  expect(act('disable').op).toBe('send');
});

test('M02 pending remove/rollback waits for complete scan and the same live page', () => {
  const removal = { target, currentPage: true };
  const v = { ...catalogInput, removal, items: [] };
  expect(pluginsEvent({ ...v, loading: true })).toMatchObject({ back: false, wait: true });
  expect(pluginsEvent({ ...v, complete: false })).toMatchObject({ complete: false, back: false });
  expect(pluginsEvent({ ...v, scanned: false })).toMatchObject({ complete: false, back: false });
  expect(pluginsEvent({ ...v, failed: true })).toMatchObject({ back: false, wait: false });
  expect(pluginsEvent({ ...v, removal: { target, currentPage: false } })).toMatchObject({
    back: false,
  });
  expect(pluginsEvent({ ...v, items: [item] })).toMatchObject({ back: false });
  expect(pluginsEvent({ ...v, items: [{ ...item, revision: 'old' }] })).toMatchObject({
    back: true,
  });
  expect(pluginsEvent(v)).toMatchObject({ back: true });
  const installed = { ...item, rollback: true };
  const view = catalog({ ...catalogInput, items: [installed] }).items[item.id]!;
  for (const method of ['remove', 'rollback'] as const) {
    expect(act(method, { item: installed, confirmed: view[method] }).op).toBe('change');
    expect(act(method, { item: installed, confirmed: view[method], shown: false }).op).toBe(
      'reject',
    );
  }
  expect(act('remove', { item: { ...installed, bundled: true }, confirmed: view.remove }).op).toBe(
    'reject',
  );
});

test('M01 drawer, parent and outgoing frame retain the panel with distinct authority', () => {
  const base = {
    type: 'surface' as const,
    page: 'player',
    detail: '',
    drawer: 'extension',
    parent: false,
    closing: false,
    blocked: true,
  };
  expect(surface(base)).toMatchObject({ panel: 'drawer', interactive: true });
  for (const rest of [{ parent: true }, { closing: true }]) {
    expect(surface({ ...base, ...rest, drawer: '' })).toMatchObject({
      panel: 'drawer',
      interactive: false,
    });
  }
  expect(surface({ ...base, drawer: '' }).panel).toBeNull();
  expect(surface({ ...base, page: 'plugins', drawer: '' }).load).toBe('refresh');
  expect(
    surface({ ...base, page: 'plugin', drawer: '', blocked: false, detail: item.id }),
  ).toMatchObject({ load: 'state', panel: 'detail', interactive: true });
  expect(act('controller', { message: true, shown: false }).op).toBe('reject');
  expect(act('controller', { message: false, shown: false }).op).toBe('invoke');
  expect(act('controller', { item: { ...item, enabled: false } }).op).toBe('reject');
  expect(act('controller', { target: { ...target, revision: 'other' } }).op).toBe('reject');
});

test('model changes invalidate consent and block conflicting actions while transferring', () => {
  const model = { name: '模型', id: 'm1', mb: '4.0', local: false };
  const disabled = { ...item, window: true, enabled: false, models: [model], selectedModel: 'm1' };
  const view = catalog({
    ...catalogInput,
    items: [disabled, { ...item, id: 'other', window: true }],
  }).items[item.id]!;
  expect(view.enable).toContain('4.0 MB');
  expect(view.enable).toContain('替换当前分轨');
  expect(act('modelImport', { item: disabled, model: 'm1' }).op).toBe('send');
  expect(act('modelSelect', { item: disabled, model: 'm2' }).op).toBe('reject');
  const local = { ...disabled, models: [{ ...model, local: true }] };
  expect(act('enable', { item: local, confirmed: view.enable, replacingWindow: true }).op).toBe(
    'reject',
  );
  const confirmed = catalog({ ...catalogInput, items: [local] }).items[item.id]!.modelRemove;
  expect(act('modelRemove', { item: local, model: 'm1', confirmed }).op).toBe('send');
  expect(act('modelRemove', { item: local, model: 'm2', confirmed }).op).toBe('reject');
  const transfer = { ...disabled, transferring: true };
  expect(act('modelCancel', { item: transfer }).op).toBe('send');
  expect(act('modelSelect', { item: transfer, model: 'm1' }).op).toBe('reject');
});

test('panel parameters, declared tasks and stem graph intent use current capability state', () => {
  expect(act('set', { value: 1.5 })).toEqual({ op: 'set', value: 1 });
  expect(act('set', { value: NaN }).op).toBe('reject');
  expect(act('setMany', { shown: false }).op).toBe('reject');
  expect(act('run', { item: { ...item, ready: false } }).op).toBe('reject');
  expect(act('run', { item: { ...item, running: true } }).op).toBe('reject');
  expect(act('cancel', { item: { ...item, running: true } }).op).toBe('send');
  const stem = { ...item, window: true, saved: ['stage'], presets: ['room'], routed: true };
  for (const [op, preset] of [
    ['preset', 'dry'],
    ['preset', 'room'],
    ['restore', 'stage'],
    ['save', 'new'],
    ['remove', 'stage'],
    ['import', 'present'],
  ] as const)
    expect(act('graph', { item: stem, op, preset }).op).toBe('send');
  expect(act('graph', { item: stem, op: 'restore', preset: 'missing' }).op).toBe('reject');
  expect(act('move', { item: { ...item, pcm: true }, delta: 2 }).op).toBe('reject');
});

test('M01 select rejects same-epoch reorder and part changes without rounding identifiers', () => {
  const selection = {
    revision: '18446744073709551615',
    index: 2,
    videoId: 'BV1',
    partId: '9007199254740993',
  };
  const choose = (row: typeof selection | null) =>
    controller('select', { player: { active: true, selection, row } });
  expect(choose(selection)).toEqual({ status: 'accepted', intent: 'select' });
  for (const row of [
    null,
    { ...selection, revision: '18446744073709551614' },
    { ...selection, index: 1 },
    { ...selection, videoId: 'BV2' },
    { ...selection, partId: '9007199254740992' },
  ])
    expect(choose(row)).toEqual({ status: 'stale' });
  for (const revision of [undefined, null, 1, '', '01', '-1', '1.2', '1e3', ' 1']) {
    const invalid = { ...selection, revision } as typeof selection;
    expect(
      pluginsEvent({
        type: 'command',
        command: 'select',
        player: { active: true, selection: invalid, row: invalid },
      }),
    ).toEqual({ status: 'invalid' });
  }
});

test('command acceptance distinguishes no-op, unavailable, invalid, busy and gesture scope', () => {
  const player = { active: true };
  expect(controller('play', { player })).toEqual({ status: 'accepted' });
  expect(controller('play', { player: { active: false, dormant: true } }).intent).toBe('toggle');
  expect(controller('pause', { player: { ...player, ended: true } })).toEqual({
    status: 'accepted',
  });
  expect(controller('seek', { player, value: 2 ** 53 }).status).toBe('invalid');
  expect(controller('seek', { player: { ...player, live: true }, value: 0 }).status).toBe(
    'unavailable',
  );
  expect(controller('volume', { player, value: 0 }).intent).toBe('volume');
  expect(controller('speed', { player, value: 4.001 }).status).toBe('invalid');
  const options = { ...player, current: 16, options: [16, 80] };
  expect(controller('quality', { player: options, value: 16 })).toEqual({ status: 'accepted' });
  expect(controller('quality', { player: options, value: 80 }).intent).toBe('quality');
  expect(controller('audioQuality', { player: { ...options, live: true }, value: 80 }).status).toBe(
    'unavailable',
  );
  expect(controller('previous', { player: { ...player, available: true } }).intent).toBe(
    'previous',
  );
  expect(controller('next', { player }).status).toBe('unavailable');
  expect(controller('overlay', { player }).intent).toBe('overlay');
  expect(controller('run', { running: true }).status).toBe('busy');
  expect(controller('cancel', { running: false }).status).toBe('unavailable');
  expect(controller('setMany').intent).toBe('parameter');
  expect(controller('open').status).toBe('invalid');
  expect(controller('save', { gesture: true }).intent).toBe('document');
  expect(controller('get').intent).toBe('network');
  expect(controller('close').intent).toBe('socket');
});

test('D01 restore preserves indices, skips invalid and duplicate effects, asks before rebinding', () => {
  const effect = { id: 'effect', enabled: true, bound: true, compatible: true, available: true };
  const restore = (nodes: (typeof effect)[]) =>
    scene({ type: 'sceneResult', method: 'audioScenes.restore', playing: true, nodes });
  expect(restore([effect])).toMatchObject({ op: 'apply', order: [0] });
  expect(restore([effect, effect, { ...effect, available: false }])).toMatchObject({
    op: 'confirm',
    order: [0],
    skippedCount: 2,
  });
  expect(restore([{ ...effect, compatible: false }])).toMatchObject({ op: 'reject' });
  expect(restore([]).op).toBe('reject');
  for (const node of [
    { ...effect, enabled: false },
    { ...effect, bound: false },
  ])
    expect(restore([node])).toMatchObject({ op: 'confirm', order: [0] });
});

test('main chain limits, save, rename, bypass, move and verified completion', () => {
  const save = {
    type: 'scene' as const,
    method: 'audioScenes.save',
    name: '  a\u0001 b  ',
    count: 16,
  };
  expect(scene(save)).toMatchObject({ op: 'save', name: 'a b' });
  expect(scene({ ...save, count: 17 }).op).toBe('reject');
  expect(scene({ ...save, edges: true }).op).toBe('reject');
  expect(scene({ ...save, name: '界'.repeat(33) }).op).toBe('reject');
  expect(scene({ ...save, method: 'audioScenes.rename', id: ' S ' })).toMatchObject({
    op: 'rename',
    id: 'S',
  });
  expect(scene({ ...save, method: 'audioScenes.apply', playing: true, count: 0 }).op).toBe(
    'reject',
  );
  const fx = { type: 'effects' as const, count: 3, saved: 0 };
  expect(scene({ ...fx, from: 0, to: 2 })).toEqual({ op: 'move', order: [1, 2, 0] });
  expect(scene({ ...fx, bypass: true }).op).toBe('bypassOn');
  expect(scene({ ...fx, bypass: false }).op).toBe('reject');
  const done = { type: 'applied' as const, verified: false, intent: 'bypassOn', reordered: false };
  expect(scene(done).op).toBe('reject');
  expect(scene({ ...done, verified: true }).op).toBe('remember');
});

test('activation and playback boundary never authorize a stale or conflicting install', () => {
  expect(pluginsEvent({ type: 'activation', pending: true, ok: false })).toMatchObject({
    op: 'recover',
  });
  expect(pluginsEvent({ type: 'activation', pending: true, ok: true })).toMatchObject({
    op: 'commit',
  });
  expect(pluginsEvent({ type: 'activation', pending: false, ok: false })).toMatchObject({
    op: 'ignore',
  });
  const edge = {
    type: 'playbackBoundary' as const,
    pending: false,
    loading: false,
    complete: true,
  };
  expect(pluginsEvent(edge)).toEqual({ op: 'install' });
  expect(pluginsEvent({ ...edge, loading: true })).toMatchObject({ op: 'reject' });
  expect(pluginsEvent({ ...edge, pending: true })).toEqual({ op: 'ignore' });
  expect(pluginsEvent({ ...edge, complete: false })).toMatchObject({ op: 'reject' });
});
