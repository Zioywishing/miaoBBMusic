import { expect, test } from 'bun:test';
import { SlotKind } from '@lim/ui-core';
import {
  createScope,
  createSlot,
  mountLimApp,
  flushAll,
  flushDeferredDisposals,
  signal,
} from '@lim/signals-runtime';
import { createStrictMockLimCore } from '../../../lim/bindings/js/signals-runtime/tests/mockLimCore';
import { bindMotionMapping, flushMockMappings } from '../../native/motionMapping';
import type { GlyphRun } from '../../native/stageSurface';
import type { PlayerStageProjection } from '../../contracts/player';
import { SubtitleLayer, subtitleRuns, subtitleTransform } from './SubtitleLayer';

test('nested and bilingual cues restore the outer line, coalesce duplicates and invalidate width and font', () => {
  const window = {
    from: 0,
    to: 6000,
    comments: [],
    style: {
      opacity: 1,
      speed: 1,
      fontSize: 20,
      area: 1,
      top: true,
      bottom: true,
      scroll: true,
      preventOverlap: true,
    },
    primary: [
      { text: '外层', from: 0, to: 5000 },
      { text: '内层', from: 1500, to: 2500 },
    ],
    secondary: [
      { text: '外层', from: 200, to: 1000 },
      { text: 'second', from: 2000, to: 3500 },
    ],
  };
  const rows = subtitleRuns(window, 400);
  expect(rows.map((c) => [c.from, c.to, c.text])).toEqual([
    [0, 1500, '外层'],
    [1500, 2000, '内层'],
    [2000, 2500, '内层\nsecond'],
    [2500, 3500, '外层\nsecond'],
    [3500, 5000, '外层'],
  ]);
  expect(rows[0]!.run).toMatchObject({
    width: 364,
    size: 15,
    font: 'Noto Sans CJK SC',
    weight: 700,
    center: true,
    lines: 0,
  });
  expect(subtitleRuns(window, 1290)[0]!.run).toMatchObject({ size: 26, width: 1174 });
});

test('subtitle lift follows the exact control slot and scales uniformly during flight', () => {
  const g = globalThis as Record<string, unknown>,
    prev = g['__lim_core'];
  const mock = createStrictMockLimCore();
  g['__lim_core'] = mock.core;
  const scope = createScope();
  try {
    const rect = createSlot(scope, SlotKind.Vec4, [20, 10, 600, 400]);
    const alpha = createSlot(scope, SlotKind.Scalar, 0);
    const matrix = createSlot(scope, SlotKind.Matrix, mock.core.skia.Matrix.identity());
    bindMotionMapping(scope, (m) =>
      subtitleTransform(m, rect.handle, alpha.handle, matrix.handle, 600, 100, 24),
    );
    for (const a of [0, 0.5, 1, 0.25, 0]) {
      alpha.set(a);
      flushMockMappings();
      expect(matrix.get()[5]).toBeCloseTo(360 - 64 * a);
    }
    rect.set([10, 5, 900, 480]);
    flushMockMappings();
    expect(matrix.get()[0]).toBe(1.5);
    expect(matrix.get()[4]).toBe(1.5);
    expect(matrix.get()[2]).toBe(385);
  } finally {
    scope.dispose();
    expect(mock.core.engine.slotCount()).toBe(0);
    g['__lim_core'] = prev;
  }
});

test('subtitle_cache_respects_width even at the same minimum font size and reuses runs throughout flight', () => {
  const g = globalThis as Record<string, unknown>,
    prev = [g['__lim_core'], g['__lim_stage_surface']];
  const mock = createStrictMockLimCore(),
    eng = mock.core.engine;
  g['__lim_core'] = mock.core;
  const attached: GlyphRun[] = [];
  g['__lim_stage_surface'] = {
    measureRuns: (runs: GlyphRun[]) =>
      runs.flatMap((run) => [Math.min(run.width, 400), run.width >= 400 ? 20 : 40]),
    attachRun: (_: unknown, run: GlyphRun) => attached.push(run),
  };
  const stage = signal({
    active: true,
    live: false,
    subtitlesEnabled: true,
    tracksWindow: {
      from: 0,
      to: 6000,
      primary: [{ from: 0, to: 6000, text: '同步字幕'.repeat(8) }],
      secondary: [],
    },
  } as unknown as PlayerStageProjection);
  const width = signal(400),
    root = eng.createViewport(0, { width: 600, height: 360 }, 1);
  let move!: (w: number) => void;
  const app = mountLimApp(
    (scope) => {
      const rect = createSlot(scope, SlotKind.Vec4, [0, 0, 400, 240]);
      move = (w) => rect.set([0, 0, w, 240]);
      return SubtitleLayer({
        stage,
        width,
        height: () => 240,
        rect: rect.handle,
        bars: createSlot(scope, SlotKind.Scalar, 1).handle,
        origin: createSlot(scope, SlotKind.Vec4, [0, 0, 0, 0]).handle,
        playback: createSlot(scope, SlotKind.Vec4, [1500, 120000, 0, -1]).handle,
      });
    },
    { viewport: 0, root },
  );
  try {
    const box = () => eng.children(root)[0]!;
    flushAll();
    flushMockMappings();
    const initial = box();
    expect(mock.getNodeStyle(initial)?.size?.height).toEqual(mock.core.taffy.Dimension.length(44));
    expect(attached[0]).toMatchObject({
      width: 364,
      size: 15,
      weight: 700,
      font: 'Noto Sans CJK SC',
      center: true,
      color: 0xffffffff,
      lines: 0,
      outline: 0,
      stroke: 0,
    });
    for (let w = 401; w <= 520; w++) {
      move(w);
      flushMockMappings();
    }
    stage({ ...stage(), paused: true });
    flushAll();
    expect(box()).toBe(initial);
    expect(attached).toHaveLength(1);
    width(520);
    flushAll();
    flushMockMappings();
    flushDeferredDisposals();
    expect(box()).not.toBe(initial);
    expect(mock.getNodeStyle(box())?.size?.height).toEqual(mock.core.taffy.Dimension.length(24));
    expect(attached[1]).toEqual({ ...attached[0]!, width: 474 });
    width(400);
    flushAll();
    expect(attached[2]).toEqual(attached[0]!);
    stage({ ...stage(), subtitlesEnabled: false });
    flushAll();
    expect(eng.children(root)).toHaveLength(0);
  } finally {
    app.unmount();
    flushDeferredDisposals();
    [g['__lim_core'], g['__lim_stage_surface']] = prev;
    expect(eng.slotCount()).toBe(0);
  }
});
