import { expect, test } from 'bun:test';
import { createScope, createSlot, flushAll } from '@lim/signals-runtime';
import { SlotKind } from '@lim/ui-core';
import { createStrictMockLimCore } from '../../lim/bindings/js/signals-runtime/tests/mockLimCore';
import { flushMockMappings } from '../native/motionMapping';
import { easeCurve } from '../theme/motion';
import { sheetMotion, sheetSize } from './sheetMotion';

test('sheet travel follows measured panel dimensions, both axes and independent gallery/parent layers', () => {
  const mock = createStrictMockLimCore();
  globalThis.__lim_core = mock.core;
  const scope = createScope();
  try {
    const progress = createSlot(scope, SlotKind.Scalar, 0);
    const motion = sheetMotion(scope, progress.handle);
    const { engine } = mock.core;
    const step = (p: number) => {
      progress.set(p);
      flushAll();
      flushMockMappings();
      return {
        enter: engine.getSlot(motion.enterMatrix.handle),
        leave: engine.getSlot(motion.leaveMatrix.handle),
        a: engine.getSlot(motion.enterOpacity.handle),
        b: engine.getSlot(motion.leaveOpacity.handle),
      };
    };
    const meta = {
      hasEnter: true,
      hasLeave: true,
      enterGallery: false,
      leaveGallery: false,
      viewerAnchored: false,
      width: 390,
      height: 844,
    };
    motion.update(meta, false);
    expect(sheetSize(600, 800)).toEqual({ mobile: true, width: 600, height: 656 });
    expect(sheetSize(601, 800)).toEqual({ mobile: false, width: 416, height: 800 });
    expect(step(0).enter[5]).toBeCloseTo(844 * 0.82, 6);
    motion.measure({ width: 390, height: 676.75 });
    for (const u of [0, 0.125, 0.5, 1]) {
      const { enter, leave, a, b } = step(u);
      const p = easeCurve(u);
      expect(a).toBeCloseTo(p, 6);
      expect(b).toBeCloseTo(1 - p, 6);
      expect(enter[5]).toBeCloseTo(676.75 * (1 - p), 6);
      expect(leave[5]).toBeCloseTo(676.75 * p, 6);
      expect(enter[2]).toBe(0);
      expect(leave[2]).toBe(0);
    }
    motion.update({ ...meta, width: 1138, height: 711, leaveGallery: true }, false);
    expect(step(0).enter[2]).toBe(416);
    motion.measure({ width: 403.25, height: 711 });
    const { enter, leave, a, b } = step(0.125);
    expect(enter[2]).toBeCloseTo(403.25 * (1 - a), 6);
    expect(enter[5]).toBe(0);
    expect(leave[0]).toBeCloseTo(1 - 0.04 * (1 - b), 6);
    expect(leave[4]).toBe(leave[0]);
    expect(leave[2]).toBeCloseTo(569 * (1 - leave[0]), 6);
    expect(leave[5]).toBeCloseTo(355.5 * (1 - leave[0]), 6);
    motion.update({ ...meta, enterGallery: true, viewerAnchored: true, hasLeave: false }, false);
    const identity = mock.core.skia.Matrix.identity();
    expect(step(0.1)).toEqual({ enter: identity, leave: identity, a: 1, b: 1 });
    motion.update(meta, true);
    expect(step(0)).toMatchObject({ enter: identity, a: 1, b: 0 });
    motion.update({ ...meta, hasEnter: false, hasLeave: false }, false);
    expect(step(0)).toEqual({ enter: identity, leave: identity, a: 1, b: 1 });
  } finally {
    scope.dispose();
    flushMockMappings();
    expect(mock.core.engine.slotCount()).toBe(0);
    Reflect.deleteProperty(globalThis, '__lim_core');
  }
});

test('a reversing sheet starts at the displayed pose and can change axis without a jump', () => {
  const mock = createStrictMockLimCore();
  globalThis.__lim_core = mock.core;
  const scope = createScope();
  try {
    const progress = createSlot(scope, SlotKind.Scalar, 0);
    const motion = sheetMotion(scope, progress.handle);
    const step = (u: number, enter: boolean) => {
      progress.set(u);
      flushAll();
      flushMockMappings();
      const eng = mock.core.engine;
      return {
        matrix: eng.getSlot(enter ? motion.enterMatrix.handle : motion.leaveMatrix.handle),
        alpha: eng.getSlot(enter ? motion.enterOpacity.handle : motion.leaveOpacity.handle),
      };
    };
    const meta = {
      hasEnter: true,
      hasLeave: false,
      enterGallery: false,
      leaveGallery: false,
      viewerAnchored: false,
      width: 390,
      height: 844,
    };
    motion.update(meta, false, { enter: 'relations/42' });
    const open = step(0.15, true);
    const leave = { ...meta, hasEnter: false, hasLeave: true };
    motion.update(leave, false, { leave: 'relations/42' });
    expect(step(0, false)).toEqual(open);
    const mid = step(0.25, false);
    expect(mid.alpha).toBeLessThan(open.alpha);
    expect(mid.matrix[5]).toBeGreaterThan(open.matrix[5]);
    motion.update({ ...leave, width: 1280, height: 800 }, false, { leave: 'relations/42' });
    expect(step(0.25, false)).toEqual(mid);
    motion.measure({ width: 404, height: 800 });
    expect(step(0.25, false)).toEqual(mid);
    const end = step(1, false);
    expect(end.alpha).toBe(0);
    expect(end.matrix[2]).toBe(404);
    expect(end.matrix[5]).toBe(0);
  } finally {
    scope.dispose();
    flushMockMappings();
    expect(mock.core.engine.slotCount()).toBe(0);
    Reflect.deleteProperty(globalThis, '__lim_core');
  }
});
