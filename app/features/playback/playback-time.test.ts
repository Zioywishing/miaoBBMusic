import { expect, test } from 'bun:test';
import { SlotKind } from '@lim/ui-core';
import { createScope, createSlot } from '@lim/signals-runtime';
import { createStrictMockLimCore } from '../../../lim/bindings/js/signals-runtime/tests/mockLimCore';
import { bindMotionMapping, flushMockMappings } from '../../native/motionMapping';
import { digit, displayedMs } from './PlaybackTime';

test('seconds, minute carry, hours and scrub read a single clock without rebuilding the mapping', () => {
  const g = globalThis as Record<string, unknown>,
    prev = g['__lim_core'];
  const mock = createStrictMockLimCore();
  g['__lim_core'] = mock.core;
  const scope = createScope();
  try {
    const media = createSlot(scope, SlotKind.Vec4, [0, 86400000, 0, -1]);
    const local = createSlot(scope, SlotKind.Scalar, -1);
    const out = createSlot(scope, SlotKind.Vec4, [0, 0, 0, 0]);
    let mapped = 0;
    bindMotionMapping(scope, (m) => {
      mapped++;
      const seconds = m.floor(m.div(displayedMs(m, media.handle, local.handle), 1000));
      m.write(
        out.handle,
        digit(m, seconds, 3600),
        digit(m, seconds, 60, 60),
        digit(m, seconds, 10, 6),
        digit(m, seconds, 1),
      );
    });
    for (const [ms, expected] of [
      [59999, [0, 0, 5, 9]],
      [60000, [0, 1, 0, 0]],
      [3599999, [0, 59, 5, 9]],
      [3600000, [1, 0, 0, 0]],
      [3723000, [1, 2, 0, 3]],
    ] as const) {
      media.set([ms, 86400000, 0, -1]);
      flushMockMappings();
      expect(out.get()).toEqual(expected);
    }
    media.set([3723000, 86400000, 0, 0]);
    flushMockMappings();
    expect(out.get()).toEqual([0, 0, 0, 0]);
    local.set(125000);
    flushMockMappings();
    expect(out.get()).toEqual([0, 2, 0, 5]);
    for (let i = 0; i < 120; i++) {
      local.set(i * 1000);
      flushMockMappings();
      expect(out.get()[3]).toBe(i % 10);
    }
    expect(mapped).toBe(1);
  } finally {
    scope.dispose();
    expect(mock.core.engine.slotCount()).toBe(0);
    g['__lim_core'] = prev;
  }
});
