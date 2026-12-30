import { expect, test } from 'bun:test';
import { packageSections } from './Detail';
import type { PackageFacts } from '../../contracts/package';
import { drawerEvent } from '../playback/drawer';
const installed = {
  present: true,
  enabled: true,
  mbx: true,
  error: false,
  signed: false,
  bundled: false,
  remove: true,
  rollback: true,
  model: false,
  progress: false,
  importing: false,
  connected: true,
  ready: true,
  running: false,
  phase: false,
  modelState: false,
  video: false,
  service: false,
  effect: true,
  script: false,
  task: false,
  frames: false,
  interpolate: false,
  playing: false,
  panel: true,
  window: false,
  pcm: true,
  order: 0,
  count: 2,
  controller: null,
} satisfies PackageFacts;
const kinds = (f: PackageFacts, drawer = false) => packageSections(f, drawer).map((x) => x.kind);
test('management shows versions only on the package page and discards missing entries', () => {
  expect(kinds(installed)).toEqual([
    'heading',
    'signature',
    'versions',
    'status',
    'panel',
    'order',
    'space',
  ]);
  expect(kinds(installed, true)).toEqual(['heading', 'status', 'panel', 'order', 'space']);
  expect(drawerEvent({ ...installed, type: 'packageDetail' })).toEqual(
    packageSections(installed, true),
  );
  for (const loading of [true, false])
    expect(kinds({ present: false, loading })).toEqual([loading ? 'loading' : 'missing']);
});
test('retiring a processor removes its panel, audio order, controller and cancellation target', () => {
  const f = {
    ...installed,
    model: true,
    running: true,
    window: true,
    controller: {
      commands: true,
      error: true,
      job: { running: true, cancelled: false, failed: false, message: true, artifact: false },
    },
  };
  expect(kinds(f, true)).toEqual([
    'heading',
    'lockedModel',
    'status',
    'retry',
    'job',
    'commands',
    'panel',
    'routing',
    'order',
    'cancel',
    'space',
  ]);
  expect(kinds({ ...f, enabled: false }, true)).toEqual(['heading', 'models', 'disabled']);
  expect(kinds({ ...f, enabled: false, progress: true }, true)).toEqual([
    'heading',
    'progress',
    'disabled',
  ]);
  expect(kinds({ ...installed, connected: false, panel: false }, true)).toEqual([
    'heading',
    'status',
    'controls',
    'space',
  ]);
});
test('task result replaces cancel with export only while an artifact is available', () => {
  const controller = {
    commands: false,
    error: false,
    job: { running: false, cancelled: false, failed: false, message: false, artifact: true },
  };
  const job = () =>
    packageSections({ ...installed, controller }, false).find((p) => p.kind === 'job');
  expect(job()).toMatchObject({ button: '导出结果', cancel: false });
  controller.job.artifact = false;
  controller.job.cancelled = true;
  expect(job()).toMatchObject({ button: null, cancel: false, fallback: '任务已取消' });
  expect(
    packageSections({ ...installed, order: 1 }, true).find((p) => p.kind === 'order'),
  ).toMatchObject({ up: '上移', down: null });
});
