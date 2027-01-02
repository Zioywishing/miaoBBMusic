import { expect, test } from 'bun:test';
import { createUpdater } from './update';
function open() {
  const update = createUpdater();
  const send = (input: Parameters<typeof update>[0]) => JSON.parse(JSON.stringify(update(input)));
  send({ type: 'show' });
  const display = (canInstall = true) =>
    send({
      type: 'view',
      commit: '4fc6d56',
      sizeBytes: 28 * 1024 * 1024,
      version: '0.4.0-beta',
      canInstall,
    });
  const begin = () => send({ type: 'begin', canInstall: true });
  return { send, display, begin };
}
test('only current, verified downloads offer installation and installation follow-up receipts expire on close', () => {
  const { display, send, begin } = open();
  expect(display()).toMatchObject({
    title: '发现新版本 v0.4.0-beta (4fc6d56)',
    primary: '立即更新',
    status: null,
  });
  const task = begin();
  expect(display()).toMatchObject({ primary: null, blockDismiss: true, status: { kind: 'meter' } });
  expect(begin().action).toBe('ignore');
  expect(send({ type: 'downloaded', id: task.id, verified: false })).toBe(true);
  expect(display()).toMatchObject({
    primary: '重试',
    blockDismiss: false,
    status: { kind: 'error' },
  });
  const next = begin();
  expect(send({ type: 'downloaded', id: task.id, verified: true })).toBe(false);
  expect(send({ type: 'downloaded', id: next.id, verified: true })).toBe(true);
  expect(display()).toMatchObject({ primary: null, blockDismiss: true, status: { kind: 'hint' } });
  expect(send({ type: 'installation', id: 12 })).toBe(true);
  const result = {
    type: 'result',
    id: 12,
    verified: true,
    status: 'Launched',
    message: null,
  } as const;
  expect(send(result).action).toBe('ready');
  expect(display().primary).toBe('继续安装');
  send({ type: 'close' });
  expect(display()).toBeNull();
  send({ type: 'show' });
  expect(send({ ...result, status: 'Cancelled' }).action).toBe('ignore');
  expect(display().primary).toBe('立即更新');
});
test('direct browser and local installer actions get distinct controls', () => {
  const { display, send } = open();
  expect(display(false)).toMatchObject({
    primary: '前往下载',
    secondary: '关闭',
    browser: null,
    meta: '安装包 28.0 MB · 前往浏览器下载',
  });
  expect(send({ type: 'begin', canInstall: false }).action).toBe('browser');
  expect(display(true)).toMatchObject({ browser: '浏览器打开', secondary: '取消' });
});
