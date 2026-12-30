import { expect, test } from 'bun:test';
import { retryLyric, trackPanel } from './trackPanel';
import type { TrackPanel, Selection } from '../../contracts/tracks';

const local: Selection = { primary: 'lyrics', secondary: 'translation', page: 0, offset: -500 };
const input: TrackPanel = {
  type: 'panel',
  settings: 'ready',
  danmaku: true,
  subtitles: true,
  chapters: true,
  catalog: 'ready',
  comments: 'loading',
  chapterList: 'idle',
  lyrics: 'ready',
  editor: 'idle',
  notice: false,
  style: {
    opacity: 0.85,
    speed: 1.25,
    area: 0.5,
    fontSize: 20,
    scroll: true,
    top: true,
    bottom: false,
    preventOverlap: true,
  },
  local: true,
  bilingual: true,
  login: false,
  remoteCount: 3,
  lines: 123456,
  emptyComments: false,
  emptyChapters: false,
  cues: [],
};

test('轨道面板只接收有界事实，逐句控件与字幕数量无关', () => {
  const view = trackPanel(input, local, true);
  expect(view.general.map((row) => row.kind)).toEqual(['switches', 'loading', 'style', 'style']);
  expect(view.general[3]).toMatchObject({
    items: [
      { label: '不透明度 85%' },
      { label: '范围 50%' },
      { label: '字号 20' },
      { label: '速度 1.25×' },
    ],
  });
  expect(view.caption?.choices).toEqual(['local', 'translation', 'remote']);
  expect(view.caption?.rows.map((r) => r.kind)).toEqual(['files', 'local', 'lines']);
  expect(view.caption?.edit.map((b) => b.op)).toEqual(['line', 'translation', 'time']);
  expect(view.caption?.offsets.map((v) => v.label)).toEqual([
    '提前 0.5 秒',
    '复位（-0.5 秒）',
    '延后 0.5 秒',
    '收起逐句列表',
  ]);
  expect(view).toEqual(trackPanel({ ...input, lines: 1, remoteCount: 9000 }, local, true));
  expect(view.caption?.files[0]?.input).toContain('\\n');
  expect(view.caption?.files[0]?.confirm).toBeTruthy();
  expect(view.caption?.files[2]?.confirm).toBeUndefined();
});

test('切换轨道会撤下本地行编辑，写入中禁止导入和重复改写', () => {
  const s = { ...local, primary: { online: 0 }, secondary: null, page: null };
  const view = trackPanel({ ...input, cues: [{ state: 'error', empty: false }] }, s, false);
  expect(view.caption?.edit).toEqual([]);
  expect(view.caption?.choices).toEqual(['local', 'remote']);
  expect(view.caption?.rows[2]).toMatchObject({
    kind: 'failure',
    source: 'primary',
    label: '加载失败',
  });
  expect(view.caption?.offsets[3]).toMatchObject({ page: 0, label: '逐句查看 · 123456' });
  const pending = trackPanel({ ...input, editor: 'loading' }, local, false).caption;
  expect(pending?.rows.map((r) => r.kind)).toEqual(['note', 'lines']);
  expect(pending).toMatchObject({ files: [], edit: [], local: [] });
  expect(retryLyric('remove', true).confirm).toBeTruthy();
  expect(retryLyric('file', true)).toMatchObject({
    input: '请修改后重试',
    confirm: '导入成功后将替换此分 P 的本地歌词和译文，继续吗？',
  });
  expect(retryLyric('file', false).confirm).toBeUndefined();
  expect(() => retryLyric('__proto__', true)).toThrow();
});

test('加载、失败、无权和部分可用状态使用独立重试目标', () => {
  const selection = { primary: null, secondary: null, offset: 0, page: null };
  const view = trackPanel({ ...input, settings: 'error' }, selection, false);
  expect(view.general).toEqual([
    { kind: 'failure', source: 'settings', label: '播放设置加载失败', detail: '重试' },
    { kind: 'manual', label: '手动选择' },
  ]);
  expect(view.caption).toBeNull();
  const guest = trackPanel(
    { ...input, login: true, remoteCount: 0, local: false, lines: 0, chapterList: 'error' },
    selection,
    false,
  );
  expect(guest.caption?.rows.map((r) => r.kind)).toEqual(['text', 'files', 'refresh', 'retry']);
  expect(guest.caption?.login).toBeTrue();
  expect(guest.chapters[0]).toMatchObject({ kind: 'failure', source: 'chapters' });
  expect(guest.caption?.offsets).toEqual([]);
  expect(trackPanel({ ...input, subtitles: false, chapters: false }, local, false)).toMatchObject({
    caption: null,
    chapters: [],
  });
});

test('样式数字保留单精度可回读的最短表示', () => {
  for (const n of [1, 1.3, 1.25, 0.6, 1.1234567]) {
    const view = trackPanel(
      { ...input, style: { ...input.style!, speed: Math.fround(n) } },
      local,
      true,
    );
    const row = view.general[3]!;
    expect(row.kind === 'style' && row.items[3]?.label).toBe('速度 ' + n + '×');
  }
});

test('抽屉偏移显示和复位按钮分别从轨道数值派生', () => {
  for (const [offset, text, label] of [
    [-500, '-0.5s', '复位（-0.5 秒）'],
    [0, '0.0s', '已同步'],
    [1500, '+1.5s', '复位（+1.5 秒）'],
  ] as const) {
    const panel = trackPanel(input, { ...local, offset }, true).caption!;
    expect(panel.shift).toEqual({ text, synced: offset === 0 });
    expect(panel.offsets[1]?.label).toEqual(label);
  }
});
