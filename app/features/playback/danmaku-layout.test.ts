import { expect, test } from 'bun:test';
import { SlotKind, type SlotHandle } from '@lim/ui-core';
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
import { stepMockTweens, resetMockTweens } from '../../native/motion';
import type { CommentRecord, DanmakuStyle } from '../../contracts/danmaku';
import type { PlayerStageProjection } from '../../contracts/player';
import type { GlyphRun } from '../../native/stageSurface';
import { layoutComments, trajectory, type Bullet } from './danmakuLayout';
import { createCommentLayer } from './DanmakuLayer';

const style: DanmakuStyle = {
  fontSize: 20,
  area: 1,
  opacity: 0.85,
  speed: 1,
  scroll: true,
  top: true,
  bottom: true,
  preventOverlap: true,
};
const record = (
  id: number,
  time: number,
  mode: CommentRecord['mode'],
  text = '弹幕',
): CommentRecord => ({ id, time, mode, text, rgb: 0xffffff });
const measureRuns = (runs: GlyphRun[]) =>
  runs.flatMap((r) => [r.text === 'long' ? 240 : r.text === 'reverse' ? 120 : 20, r.size]);
function harness() {
  const g = globalThis as Record<string, unknown>;
  const saved = [g['__lim_core'], g['__lim_stage_surface']];
  const mock = createStrictMockLimCore();
  g['__lim_core'] = mock.core;
  const samples = new Map<number, SlotHandle<'vec4'>>();
  let next = 0,
    shapes = 0;
  g['__lim_stage_surface'] = {
    measureRuns,
    attachRun: () => shapes++,
    bindSample(slot: SlotHandle<'vec4'>) {
      samples.set(++next, slot);
      return next;
    },
    unbindSample: (id: number) => samples.delete(id),
  };
  const scope = createScope();
  const clock = createSlot(scope, SlotKind.Scalar, 0);
  const sample = (rows: Bullet[]) => {
    const positions = rows.map((b) => {
      const point = createSlot(scope, SlotKind.Vec2, [0, 0]);
      bindMotionMapping(scope, (m) => {
        const { x, alpha } = trajectory(m, b, m.read(clock.handle));
        m.write(point.handle, x, alpha);
      });
      return point;
    });
    return (t: number) => {
      clock.set(t);
      flushMockMappings();
      return rows.flatMap((row, i) => {
        if (t < row.from || t >= row.to) return [];
        const [x, a] = positions[i]!.get();
        return [
          {
            x: x / 400,
            y: row.y / 225,
            color: Math.round(255 * a) * 0x1000000 + row.record.rgb,
            alpha: Math.round(a * 255),
          },
        ];
      });
    };
  };
  return {
    sample,
    mock,
    samples,
    shapes: () => shapes,
    dispose() {
      scope.dispose();
      flushDeferredDisposals();
      resetMockTweens();
      [g['__lim_core'], g['__lim_stage_surface']] = saved;
      expect(samples.size).toBe(0);
      expect(mock.core.engine.slotCount()).toBe(0);
    },
  };
}

test('both directions start and finish fully offscreen; fixed comments fade for 120 ms on both edges', () => {
  const h = harness();
  try {
    const rows = layoutComments(
      [
        record(1, 1000, 'scroll', 'long'),
        record(2, 1000, 'reverse', 'reverse'),
        record(3, 2000, 'top'),
      ],
      style,
      400,
      225,
      false,
      false,
      false,
      0,
    );
    const frame = h.sample(rows);
    expect(frame(999)).toEqual([]);
    expect(frame(1000)[0]!.x).toBeGreaterThan(1.3);
    expect(frame(1000)[1]!.x).toBeLessThan(-0.15);
    expect(frame(8499)[0]!.x).toBeLessThan(-0.3);
    expect(frame(8499)[1]!.x).toBeGreaterThan(1.15);
    expect(frame(2000)[2]!.alpha).toBe(0);
    for (const time of [2060, 5940]) {
      expect(frame(time)[2]!.alpha).toBeGreaterThan(0);
      expect(frame(time)[2]!.alpha).toBeLessThan(0xd9);
    }
    expect(frame(2120)[2]!.alpha).toBe(0xd9);
    expect(frame(6000)).toHaveLength(2);
    expect(frame(8500)).toHaveLength(0);
  } finally {
    h.dispose();
  }
});

test('mode selection, media duration, density, repeat seeks and style changes use measured advances', () => {
  const h = harness();
  try {
    const list = [
      { ...record(0, 1000, 'scroll'), rgb: 0 },
      { ...record(1, 1000, 'top'), rgb: 0xabcdef },
      record(2, 1000, 'reverse'),
      record(3, 1500, 'bottom'),
    ];
    const make = (records: CommentRecord[], patch: Partial<DanmakuStyle> = {}) =>
      h.sample(layoutComments(records, { ...style, ...patch }, 400, 225, true, false, false, 0));
    const frame = make(list, { opacity: 0.5 });
    const start = frame(2000);
    expect(start).toHaveLength(4);
    expect(start[0]!.color).toBe(0x80000000);
    expect(start[1]!.color).toBe(0x80abcdef);
    expect(start[1]!.x).toBe(0.5);
    expect(start[0]!.x).toBeGreaterThan(start[2]!.x);
    expect(start[1]!.y).toBeLessThan(start[3]!.y);
    for (const { x, y } of start) {
      expect(x >= 0 && x <= 1 && y >= 0 && y <= 1).toBe(true);
    }
    expect(frame(4999)).toHaveLength(4);
    expect(frame(5000)).toHaveLength(3);
    expect(frame(5500)).toHaveLength(2);
    expect(frame(8500)).toHaveLength(0);
    expect(frame(2000)).toEqual(start);
    const fast = make(list, { top: false, speed: 1.5 });
    expect(fast(2000)).toHaveLength(3);
    expect(fast(6000)).toHaveLength(0);
    const burst = Array.from({ length: 100 }, (_, i) => record(i, 0, 'scroll'));
    const dense = make(burst, { area: 0.25 })(1);
    expect(dense).toHaveLength(2);
    expect(dense[0]!.y).not.toBe(dense[1]!.y);
    expect(make(burst, { preventOverlap: false })(1)).toHaveLength(40);
    const vod = [record(0, 1500, 'scroll'), { ...record(1, 8200, 'top'), rgb: 0xfb7299 }];
    const before = make(vod),
      after = make(vod, { opacity: 0.65, speed: 1.3, fontSize: 26, area: 0.75 });
    expect(before(1499)).toEqual([]);
    expect(before(1500)[0]!.color).toBe(0xd9ffffff);
    expect(before(1500)[0]!.x).toBeGreaterThan(before(3000)[0]!.x);
    expect(after(5250)[0]!.color).toBe(0xa6ffffff);
    expect(after(5250)[0]!.x).toBeLessThan(before(5250)[0]!.x);
    expect(after(5250)[0]!.y).toBeGreaterThan(before(5250)[0]!.y);
    expect(make(vod, { scroll: false })(5250)).toEqual([]);
    expect(before(8200)[1]!.color).toBe(0xfb7299);
    expect(before(8320)[1]!.color).toBe(0xd9fb7299);
    expect(make(vod, { opacity: 0.4 })(1500)[0]!.color).toBe(0x66ffffff);
  } finally {
    h.dispose();
  }
});

test('danmaku_preserves_aspect and visible VOD snapshot uses the same mapped positions, live clock survives resize, pauses and fades without recording', () => {
  const h = harness(),
    eng = h.mock.core.engine;
  const root = eng.createViewport(0, { width: 800, height: 450 }, 1);
  const stage = signal({
    active: true,
    live: false,
    subtitlesEnabled: false,
    danmakuEnabled: true,
    showDanmaku: false,
    paused: true,
    reduced: false,
    tracksWindow: {
      from: 0,
      to: 6000,
      comments: [record(0, 1500, 'scroll')],
      style,
      primary: [],
      secondary: [],
    },
  } as unknown as PlayerStageProjection);
  const width = signal(640);
  let live!: SlotHandle<'vec4'>, rect!: SlotHandle<'vec4'>;
  const app = mountLimApp(
    (scope) => {
      live = createSlot(scope, SlotKind.Vec4, [0, 0, 0, 0]).handle;
      rect = createSlot(scope, SlotKind.Vec4, [0, 0, 640, 360]).handle;
      return createCommentLayer(scope, {
        stage,
        width,
        height: () => (width() * 9) / 16,
        rect,
        playback: createSlot(scope, SlotKind.Vec4, [5250, 120000, 0, -1]).handle,
        origin: live,
        bars: createSlot(scope, SlotKind.Scalar, 0).handle,
      }).comments;
    },
    { viewport: 0, root },
  );
  try {
    flushAll();
    flushMockMappings();
    expect(h.samples.size).toBe(1);
    const [id, x, y, alpha] = eng.getSlot([...h.samples.values()][0]!);
    expect([id, x, y, alpha]).toEqual([0, 0.5, 0.0625, 217 / 255]);
    const original = eng.children(root)[0]!;
    const transformVOD = h.mock.getNodeVisual(original)!.transform as SlotHandle<'matrix'>;
    const recorded = h.shapes();
    for (const [w, h] of [
      [960, 360],
      [640, 720],
      [320, 360],
      [960, 540],
    ] as const) {
      eng.setSlot(rect, [25, 10, w, h]);
      flushMockMappings();
      const m = eng.getSlot(transformVOD),
        scale = Math.min(w / 640, h / 360);
      expect(m[0]).toBeCloseTo(scale);
      expect(m[4]).toBeCloseTo(scale);
      expect(m[2] + scale * 10).toBeCloseTo(25 + w * x);
      expect(m[5] + scale * 10).toBeCloseTo(10 + h * y);
    }
    expect(h.shapes()).toBe(recorded);
    eng.setSlot(rect, [0, 0, 640, 360]);
    flushMockMappings();
    stage({
      ...stage(),
      paused: false,
      live: true,
      showDanmaku: true,
      liveWindow: {
        style,
        room: '99',
        comments: [{ id: 1, text: '消息', color: '#ffffff', isSelf: true }],
      },
    });
    flushAll();
    flushDeferredDisposals();
    flushMockMappings();
    expect(h.samples.size).toBe(0);
    const bullet = eng.children(root)[0]!;
    const visual = h.mock.getNodeVisual(bullet)!;
    const transform = visual.transform as SlotHandle<'matrix'>,
      fade = visual.layer!.opacity as SlotHandle<'scalar'>;
    const x0 = eng.getSlot(transform)[2];
    width(800);
    eng.setSlot(rect, [0, 0, 800, 450]);
    flushAll();
    const shapes = h.shapes();
    for (let frame = 1; frame <= 120; frame++) {
      eng.setSlot(live, [0, 0, (frame * 50) / 120, 0]);
      flushMockMappings();
    }
    const x1 = eng.getSlot(transform)[2];
    expect(x1).toBeLessThan((x0 * 800) / 640);
    expect(h.shapes()).toBe(shapes);
    stage({ ...stage(), paused: true });
    flushAll();
    flushMockMappings();
    expect(eng.getSlot(transform)[2]).toBe(x1);
    stage({ ...stage(), danmakuEnabled: false });
    flushAll();
    stepMockTweens(0.06);
    flushMockMappings();
    expect(eng.getSlot(fade)).toBeGreaterThan(0);
    expect(eng.getSlot(fade)).toBeLessThan(0.85);
    expect(eng.containsNode(bullet)).toBe(true);
    stepMockTweens(0.07);
    flushAll();
    flushDeferredDisposals();
    expect(eng.containsNode(bullet)).toBe(false);
  } finally {
    app.unmount();
    h.dispose();
  }
});

test('one lane rejects collisions and preserves measured clearance through overtaking in both directions', () => {
  const h = harness();
  try {
    for (const mode of ['scroll', 'reverse'] as const) {
      for (const [first, next] of [
        ['long', 'short'],
        ['short', 'long'],
      ] as const) {
        const rows = layoutComments(
          [
            record(1, 0, mode, first),
            record(2, 2000, mode, next),
            record(3, 3200, mode, next),
            record(4, 4500, mode === 'scroll' ? 'reverse' : 'scroll'),
            record(5, 6000, 'top'),
          ],
          { ...style, fontSize: 28, area: 0.25 },
          400,
          225,
          false,
          false,
          false,
          0,
        );
        expect(rows.map((r) => r.record.id)).toEqual([1, 3]);
        const sample = h.sample(rows);
        let closest = Infinity;
        for (let frame = 0; frame < 516; frame++) {
          const [a, b] = sample(3200 + (frame * 1000) / 120);
          expect(a!.y).toBe(b!.y);
          const separation = (b!.x - a!.x) * (mode === 'scroll' ? 400 : -400);
          closest = Math.min(closest, separation - (rows[0]!.width + rows[1]!.width) / 2);
        }
        expect(closest).toBeGreaterThanOrEqual(32);
      }
    }
  } finally {
    h.dispose();
  }
});
