import { expect, test } from 'bun:test';
import { SlotKind, type LimCoreGlobal, type NodeHandle, type SlotHandle } from '@lim/ui-core';
import {
  createSlot,
  flushAll,
  flushDeferredDisposals,
  mountLimApp,
  signal,
} from '@lim/signals-runtime';
import { createStrictMockLimCore } from '../../../lim/bindings/js/signals-runtime/tests/mockLimCore';
import { flushMockMappings } from '../../native/motionMapping';
import { resetMockTweens } from '../../native/motion';
import { observedLayoutCount } from '../../native/layoutMeasure';
import { resolveElevationShadowSpec } from '../../components/ElevationShadow';
import { TimelineTrack } from './TimelineTrack';

test('rail, chapter, loop, thumb and hit area follow one physical width without rerecording the scene', () => {
  const g = globalThis as unknown as { __lim_core?: LimCoreGlobal | undefined };
  const mock = createStrictMockLimCore();
  g.__lim_core = mock.core;
  const eng = mock.core.engine,
    root = eng.createViewport(0, { width: 400, height: 44 }, 1);
  const expanded = signal(false);
  const width = signal(400);
  const stage = signal({
    pip: false,
    coarse: true,
    durationMs: 100000,
    chapters: [0, 10, 25000, 99999, 100000].map((fromMs) => ({ fromMs, title: '' })),
    loopA: 30000,
    loopB: 30100,
  });
  let hit!: SlotHandle<'vec4'>,
    playback!: SlotHandle<SlotKind.Vec4>,
    delta!: SlotHandle<SlotKind.Scalar>,
    scrub!: SlotHandle<'scalar'>;
  let played!: NodeHandle, thumb!: NodeHandle, buffered!: NodeHandle;
  const app = mountLimApp(
    (scope) => {
      hit = createSlot(scope, SlotKind.Vec4, [0, 0, 0, -1]).handle;
      playback = createSlot(scope, SlotKind.Vec4, [50000, 100000, 80000, -1]).handle;
      delta = createSlot(scope, SlotKind.Scalar, 0).handle;
      scrub = createSlot(scope, SlotKind.Scalar, -1).handle;
      return TimelineTrack(scope, {
        stage,
        expanded,
        width,
        reduced: () => true,
        hitRect: hit,
        playbackSlot: playback,
        widthDeltaSlot: delta,
        scrubSlot: scrub,
        played: (h) => {
          if (h) played = h;
        },
        thumb: (h) => {
          if (h) thumb = h;
        },
        buffered: (h) => {
          if (h) buffered = h;
        },
      });
    },
    { viewport: 0, root },
  );
  try {
    const rect = (node: NodeHandle) => {
      const shape = mock.getNodeVisual(node)?.shape;
      if (shape?.kind !== 'SlotRRect') throw new Error('Expected a slot-driven rectangle');
      return eng.getSlot(shape.rect);
    };
    const rails = eng
      .children(root)
      .filter((n) => mock.getNodeVisual(n)?.shape?.kind === 'SlotRRect');
    const matrix = mock.getNodeVisual(thumb)?.transform as SlotHandle<'matrix'>;
    expect(rails).toHaveLength(7);
    expect(rails.map(rect)).toEqual([
      [0, 20.5, 400, 3],
      [0, 20.5, 320, 3],
      [0, 20.5, 200, 3],
      [1.25, 19.5, 1.5, 5],
      [99.25, 19.5, 1.5, 5],
      [397.25, 19.5, 1.5, 5],
      [120, 19.5, 2, 5],
    ]);
    expect(eng.getSlot(matrix)[2]).toBe(194);
    expect(resolveElevationShadowSpec('thumb', false).ambient).toEqual({
      offsetY: 1,
      blur: 4,
      alpha: 0.48,
    });
    expect(eng.children(thumb)).toHaveLength(1);
    expect(mock.getNodeVisual(eng.children(thumb)[0]!)?.underlay).toHaveLength(1);
    expanded(true);
    flushAll();
    flushMockMappings();
    expect(rect(rails[4]!)).toEqual([99.25, 18.4, 1.5, 7.2]);
    expect(rect(rails[6]!)).toEqual([120, 18.5, 2, 7]);
    let records = 0;
    mock.setOnRecordPictureHook(() => {
      records++;
    });
    const before = mock.trace.length;
    for (const travel of [80, 180, 240.5, 345]) {
      eng.setSlot(delta, travel);
      flushMockMappings();
      const w = 400 + travel;
      expect(eng.getSlot(hit)).toEqual([0, 0, w, 44]);
      expect(rect(played)[2]).toBe(w * 0.5);
      expect(rect(buffered)[2]).toBe(w * 0.8);
      expect(eng.getSlot(matrix)[2]).toBe((w - 12) * 0.5);
      expect(eng.getSlot(matrix)[0]).toBe(1);
      expect(rect(rails[4]!)[0]).toBe(w * 0.25 - 0.75);
      expect(rect(rails[4]!)[2]).toBe(1.5);
      expect(rect(rails[6]!)[2]).toBe(w * 0.005);
    }
    expect(records).toBe(0);
    expect(
      mock.trace.slice(before).filter((x) => /setVisual|setStyle|recordPicture/.test(x)),
    ).toEqual([]);
    eng.setSlot(scrub, 0);
    flushMockMappings();
    expect(rect(played)[2]).toBe(0);
    eng.setSlot(playback, [200000, 100000, 300000, -1]);
    flushMockMappings();
    expect(rect(played)[2]).toBe(0);
    expect(rect(buffered)[2]).toBe(745);
    eng.setSlot(scrub, -1);
    flushMockMappings();
    expect(eng.getSlot(matrix)[2]).toBe(733);
    eng.setSlot(playback, [100, 0, 300, -1]);
    eng.setSlot(delta, -500);
    flushMockMappings();
    expect(eng.getSlot(hit)[2]).toBe(1);
    expect(rect(played)[2]).toBe(0);
    expect(eng.getSlot(matrix)[2]).toBe(0);
    stage({ ...stage(), pip: true });
    flushAll();
    expect(
      eng.children(root).filter((n) => mock.getNodeVisual(n)?.shape?.kind === 'SlotRRect'),
    ).toHaveLength(3);
  } finally {
    app.unmount();
    flushDeferredDisposals();
    resetMockTweens();
    flushMockMappings();
    expect(eng.slotCount()).toBe(0);
    expect(observedLayoutCount()).toBe(0);
    g.__lim_core = undefined;
  }
});
