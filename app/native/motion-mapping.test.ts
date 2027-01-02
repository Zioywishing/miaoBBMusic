import { expect, test } from 'bun:test';
import { SlotKind } from '@lim/ui-core';
import { createScope, createSlot, flushAll, signal } from '@lim/signals-runtime';
import { createStrictMockLimCore } from '../../lim/bindings/js/signals-runtime/tests/mockLimCore';
import { bindMotionMapping, flushMockMappings, MotionMappingBuilder } from './motionMapping';

test('one native mapping survives reconfiguration and retries failed disposal without losing its handle', () => {
  const g = globalThis as Record<string, unknown>;
  const saved = [g['__lim_core'], g['__lim_motion']];
  const mock = createStrictMockLimCore();
  g['__lim_core'] = mock.core;
  const calls: string[] = [];
  let fail = true;
  g['__lim_motion'] = {
    bindMapping: () => {
      calls.push('bind');
      return 41;
    },
    replaceMapping: (id: number) => calls.push('replace ' + id),
    unbindMapping: (id: number) => {
      calls.push('release ' + id);
      if (fail) expect(mock.core.engine.slotCount()).toBe(2);
      if (fail) throw new Error('transient release');
    },
  };
  const scope = createScope();
  try {
    const input = createSlot(scope, SlotKind.Scalar, 0);
    const output = createSlot(scope, SlotKind.Vec2, [0, 0]);
    const width = signal(20);
    bindMotionMapping(scope, (m) => {
      const x = m.mul(width(), m.read(input.handle));
      m.write(output.handle, x, m.sub(width(), x));
    });
    input.set(0.5);
    flushAll();
    expect(calls).toEqual(['bind']);
    width(36);
    flushAll();
    expect(calls).toEqual(['bind', 'replace 41']);
    expect(() => scope.dispose()).toThrow(/transient release/);
    fail = false;
    scope.dispose();
    scope.dispose();
    expect(calls).toEqual(['bind', 'replace 41', 'release 41', 'release 41']);
    expect(mock.core.engine.slotCount()).toBe(0);
  } finally {
    fail = false;
    scope.dispose();
    [g['__lim_core'], g['__lim_motion']] = saved;
  }
});

test('sample multi-channel motion deterministically with one shared source', () => {
  const g = globalThis as Record<string, unknown>;
  const saved = [g['__lim_core'], g['__lim_motion']];
  const mock = createStrictMockLimCore();
  g['__lim_core'] = mock.core;
  g['__lim_motion'] = undefined;
  const scope = createScope();
  try {
    const source = createSlot(scope, SlotKind.Vec2, [10, 0]);
    const rect = createSlot(scope, SlotKind.Vec4, [0, 0, 0, 0]);
    const transform = createSlot(scope, SlotKind.Matrix, mock.core.skia.Matrix.identity());
    bindMotionMapping(scope, (m) => {
      const x = m.lerp(m.read(source.handle), 42, m.read(source.handle, 1));
      m.write(rect.handle, x, 2, 16, 16);
      m.write(transform.handle, 1, 0, x, 0, 1, 2);
      expect(() => new MotionMappingBuilder().abs(x)).toThrow(/different mapping/);
    });
    for (let i = 0; i <= 120; i++) {
      source.set([10, i / 120]);
      flushMockMappings();
      const x = 10 + (32 * i) / 120;
      expect(mock.core.engine.getSlot(rect.handle)[0]).toBeCloseTo(x, 5);
      expect(mock.core.engine.getSlot(transform.handle)[2]).toBeCloseTo(x, 5);
    }
    scope.dispose();
    flushMockMappings();
    expect(mock.core.engine.slotCount()).toBe(0);
  } finally {
    scope.dispose();
    [g['__lim_core'], g['__lim_motion']] = saved;
  }
});
