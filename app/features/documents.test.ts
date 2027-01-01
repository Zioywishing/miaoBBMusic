import { describe, expect, test } from 'bun:test';
import { documentsEvent } from './documents';

const pick = (method: string, op: string | null = null, busy = false, native = true) =>
  documentsEvent({ type: 'pick', method, op, busy, native });

function result(
  phase: 'choosing' | 'import' | 'export' | 'saving',
  changes: Partial<{
    status: 'ok' | 'failed' | 'cancelled';
    busy: boolean;
    current: boolean;
    target: 'lyrics' | 'library';
    ready: boolean;
  }> = {},
) {
  const { status = 'ok', current = true, busy = false, ready = true, target = 'library' } = changes;
  if (phase === 'choosing')
    return documentsEvent({ type: 'result', phase, status, current, busy, target });
  if (phase === 'export') return documentsEvent({ type: 'result', phase, status, current, ready });
  return documentsEvent({ type: 'result', phase, status });
}

describe('document selection', () => {
  test('matches backup, playlist and timed-text operations without payloads', () => {
    expect(pick('library.importJson')).toEqual({ action: 'open', kind: 'json', target: 'library' });
    expect(pick('library.exportJson')).toEqual({
      action: 'export',
      extension: 'json',
      target: 'library',
    });
    expect(pick('library.exportM3u8')).toEqual({
      action: 'export',
      extension: 'm3u8',
      target: 'library',
    });
    expect(pick('tracks.lyrics', 'file')).toEqual({
      action: 'open',
      kind: 'lyrics',
      target: 'lyrics',
    });
    expect(pick('tracks.lyrics', 'export')).toEqual({
      action: 'export',
      extension: 'lrc',
      target: 'lyrics',
    });
  });

  test('ordinary edits stay usable while a file is pending', () => {
    for (const op of ['paste', 'rename', 'translation', 'time', 'unknown', null]) {
      expect(pick('tracks.lyrics', op, true)).toEqual({ action: 'input' });
    }
    expect(pick('favorite.renameNode', 'file', true)).toEqual({ action: 'input' });
    expect(pick('library.exportJson', null, false, false)).toEqual({
      action: 'input',
      prompt: '保存到新的 .json 文件，输入完整路径',
    });
    expect(pick('tracks.lyrics', 'file', false, false)).toEqual({ action: 'input' });
    for (const plan of [
      pick('library.importJson', null, true),
      pick('tracks.lyrics', 'export', true),
    ]) {
      expect(plan).toEqual({ action: 'notice', message: '请先完成当前操作' });
    }
  });

  test('controller and screenshot use the proper picker and serialize native requests', () => {
    const controller = (native: boolean, save: boolean, busy = false) =>
      documentsEvent({ type: 'controller', native, save, busy });
    expect(controller(true, false)).toEqual({ action: 'controllerOpen' });
    expect(controller(true, true)).toEqual({ action: 'controllerSave' });
    expect(controller(false, false)).toEqual({ action: 'desktopOpen' });
    expect(controller(false, true)).toEqual({ action: 'desktopSave' });
    expect(documentsEvent({ type: 'save', busy: false })).toEqual({ action: 'save' });
    for (const plan of [
      controller(true, false, true),
      controller(true, true, true),
      documentsEvent({ type: 'save', busy: true }),
    ]) {
      expect(plan).toEqual({ action: 'notice', message: '请先完成当前文件操作' });
    }
  });
});

describe('document completion', () => {
  test('rechecks ownership and write contention after choosing', () => {
    expect(result('choosing')).toEqual({ action: 'process' });
    expect(result('choosing', { busy: true })).toEqual({
      action: 'notice',
      message: '已有操作正在进行，请重试',
    });
    expect(result('choosing', { busy: true, target: 'lyrics' })).toEqual({ action: 'process' });
    expect(result('choosing', { current: false, status: 'failed' })).toEqual({ action: 'discard' });
    expect(result('choosing', { current: false, busy: true })).toEqual({ action: 'discard' });
  });

  test('imports return to write receipts, only a current staged export opens save', () => {
    expect(result('import')).toEqual({ action: 'resume' });
    expect(result('export', { current: false, status: 'failed' })).toEqual({ action: 'discard' });
    expect(result('export', { current: false })).toEqual({ action: 'discard' });
    expect(result('export', { ready: false })).toEqual({
      action: 'notice',
      message: '导出文件不可用，请重试',
    });
    expect(result('export')).toEqual({ action: 'save' });
    expect(result('saving')).toEqual({ action: 'notice', message: '文件已保存' });
  });

  test('cancellation is silent and failures return to the host without passing error text', () => {
    for (const phase of ['choosing', 'import', 'export', 'saving'] as const) {
      expect(result(phase, { status: 'failed' })).toEqual({ action: 'report' });
      expect(result(phase, { status: 'cancelled' })).toEqual({ action: 'discard' });
    }
  });
});
