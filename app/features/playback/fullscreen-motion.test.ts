import { expect, test } from 'bun:test';
import { SlotKind } from '@lim/ui-core';
import { createScope, createSlot, flushAll, signal } from '@lim/signals-runtime';
import { createStrictMockLimCore } from '../../../lim/bindings/js/signals-runtime/tests/mockLimCore';
import { flushMockMappings } from '../../native/motionMapping';
import { initializeTransitionInputs, transitionInputs } from '../../native/transition';
import { bindFullscreenMotion } from './fullscreenMotion';
import { easeCurve } from '../../theme/motion';
import { bindPauseMotion } from './pauseMotion';

test('world flight maps clip, safe-area deltas, corners, scrims, spinner and glass to one local stage', () => {
  const g = globalThis as Record<string, unknown>,
    prev = g['__lim_core'];
  const mock = createStrictMockLimCore();
  g['__lim_core'] = mock.core;
  const scope = createScope();
  try {
    const sync = initializeTransitionInputs(scope);
    function runAt(progress: number, entering: boolean) {
      let low = 0,
        high = 1;
      for (let i = 0; i < 28; i++) {
        const t = (low + high) / 2;
        if (easeCurve(t) < progress) low = t;
        else high = t;
      }
      sync({
        reduced: false,
        transition: {
          kind: entering ? 'fullscreen-in' : 'fullscreen-out',
          elapsedMs: 320 * (progress === 0 || progress === 1 ? progress : high),
        },
      });
      flushMockMappings();
    }
    const { fullscreenRect, fullscreenState } = transitionInputs();
    const matrix = () =>
      createSlot(scope, SlotKind.Matrix, mock.core.skia.Matrix.identity()).handle;
    const vec = () => createSlot(scope, SlotKind.Vec4, [0, 0, 0, 0]).handle;
    const scalar = () => createSlot(scope, SlotKind.Scalar, 0).handle;
    const origin = vec(),
      rect = vec(),
      radius = scalar(),
      spinner = matrix();
    const contentWidthDeltaSlot = scalar();
    const topScrimMatrixSlot = matrix(),
      bottomScrimMatrixSlot = matrix(),
      topStartShiftSlot = matrix(),
      bottomStartShiftSlot = matrix(),
      topEndShiftSlot = matrix(),
      bottomEndShiftSlot = matrix(),
      leftCenterShiftSlot = matrix();
    const eng = mock.core.engine;
    eng.setSlot(origin, [30, 40, 0, 0]);
    bindFullscreenMotion(scope, {
      origin,
      rect,
      radius,
      spinner,
      contentWidthDeltaSlot,
      topScrimMatrixSlot,
      bottomScrimMatrixSlot,
      topStartShiftSlot,
      bottomStartShiftSlot,
      topEndShiftSlot,
      bottomEndShiftSlot,
      leftCenterShiftSlot,
      width: () => 600,
      height: () => 400,
      restingRadius: () => 12,
      from: () => [40, 20, 32, 16],
      to: () => [0, 0, 0, 0],
      bottomBase: () => 8,
      topHeight: () => 80,
      bottomHeight: () => 100,
    });
    const phase = scalar(),
      opacity = scalar(),
      hit = matrix(),
      icon = matrix(),
      translation = matrix(),
      lens = vec(),
      size = signal(60);
    eng.setSlot(phase, 1);
    bindPauseMotion(scope, {
      phase,
      diameter: size,
      mounted: () => 72,
      stageSize: () => [80, 80],
      iconSide: 72,
      side: () => 80,
      glass: () => null,
      performance: () => false,
      spaceScale: () => 2.625,
      anchor: () => [290, 200],
      translation,
      icon,
      hit,
      rect: lens,
      opacity,
    });
    eng.setSlot(fullscreenRect, [10, 24, 480, 300]);
    runAt(0.5, true);
    eng.setSlot(fullscreenState, [0.5, 6, 1, 1]);
    size(72);
    flushAll();
    flushMockMappings();
    expect(eng.getSlot(rect)).toEqual([-20, -16, 480, 300]);
    expect(eng.getSlot(radius)).toBe(6);
    const shift = (slot: typeof spinner) => [eng.getSlot(slot)[2], eng.getSlot(slot)[5]];
    expect(shift(topStartShiftSlot)).toEqual([-12, 4]);
    expect(shift(topEndShiftSlot)).toEqual([-150, 4]);
    expect(shift(bottomStartShiftSlot)).toEqual([-12, -128]);
    expect(shift(bottomEndShiftSlot)).toEqual([-150, -128]);
    expect(shift(leftCenterShiftSlot)).toEqual([-12, -66]);
    expect(shift(spinner)).toEqual([-80, -26]);
    expect(eng.getSlot(contentWidthDeltaSlot)).toBe(-138);
    expect(eng.getSlot(topScrimMatrixSlot).slice(0, 5)).toEqual([0.8, 0, -20, 0, 1.25]);
    expect(eng.getSlot(bottomScrimMatrixSlot)[5]).toBeCloseTo(-128);
    expect(eng.getSlot(lens)[2]).toBeCloseTo(66 * 2.625);
    expect(eng.getSlot(icon)).toEqual(eng.getSlot(hit));
    expect(eng.getSlot(icon)[2]).toBeCloseTo(-77);
    expect(eng.getSlot(icon)[5]).toBeCloseTo(-63);
    expect(((eng.getSlot(translation)[2] + 290) * 2.625) % 1).toBeCloseTo(0);
    size(70);
    flushAll();
    flushMockMappings();
    expect(eng.getSlot(lens)[2]).toBeCloseTo(66 * 2.625);
    runAt(0.75, true);
    eng.setSlot(fullscreenState, [0.75, 3, 1, 1]);
    flushMockMappings();
    expect(eng.getSlot(lens)[2]).toBeCloseTo(68 * 2.625);
    size(72);
    runAt(0, false);
    eng.setSlot(fullscreenState, [0, 3, 1, 0]);
    flushAll();
    flushMockMappings();
    expect(eng.getSlot(lens)[2]).toBeCloseTo(68 * 2.625);
    runAt(0.5, false);
    eng.setSlot(fullscreenState, [0.5, 6, 1, 0]);
    flushMockMappings();
    expect(shift(spinner)).toEqual([-80, -26]);
    expect(eng.getSlot(lens)[2]).toBeCloseTo(70 * 2.625);
    eng.setSlot(fullscreenState, [0, 0, 0, 0]);
    flushMockMappings();
    expect(eng.getSlot(rect)).toEqual([0, 0, 600, 400]);
    expect(eng.getSlot(radius)).toBe(12);
    expect(eng.getSlot(contentWidthDeltaSlot)).toBe(0);
    expect(eng.getSlot(lens)[2]).toBeCloseTo(72 * 2.625);
    for (const slot of [topScrimMatrixSlot, bottomScrimMatrixSlot, spinner, topEndShiftSlot, hit])
      expect(eng.getSlot(slot)).toEqual(mock.core.skia.Matrix.identity());

    sync({ reduced: false, transition: { kind: 'fullscreen-out', elapsedMs: 0 } });
    size(60);
    eng.setSlot(fullscreenState, [0, 0, 1, 0]);
    flushAll();
    runAt(0.5, false);
    eng.setSlot(fullscreenState, [0.5, 0, 1, 0]);
    flushMockMappings();
    const before = eng.getSlot(lens)[2];
    expect(before / 2.625).toBeGreaterThan(60);
    expect(before / 2.625).toBeLessThan(72);
    sync({ reduced: false, transition: { kind: 'fullscreen-in', elapsedMs: 0 } });
    size(72);
    eng.setSlot(fullscreenState, [0.5, 0, 1, 1]);
    flushAll();
    flushMockMappings();
    expect(eng.getSlot(lens)[2] / 2.625).toBeCloseTo(before / 2.625);
    runAt(0.5, true);
    eng.setSlot(fullscreenState, [0.75, 0, 1, 1]);
    flushMockMappings();
    expect(eng.getSlot(lens)[2] / 2.625).toBeCloseTo(69);
    // Reverse again. The absolute outgoing mix is already 25%, but its
    // diameter must begin at the same 69 dp, then travel the remaining 9 dp.
    sync({ reduced: false, transition: { kind: 'fullscreen-out', elapsedMs: 0 } });
    size(60);
    eng.setSlot(fullscreenState, [0.25, 0, 1, 0]);
    flushAll();
    flushMockMappings();
    expect(eng.getSlot(lens)[2] / 2.625).toBeCloseTo(69);
    runAt(0.5, false);
    eng.setSlot(fullscreenState, [0.625, 0, 1, 0]);
    flushMockMappings();
    expect(eng.getSlot(lens)[2] / 2.625).toBeCloseTo(64.5);
    sync({ reduced: false, transition: { kind: 'fullscreen-in', elapsedMs: 0 } });
    size(72);
    eng.setSlot(fullscreenState, [0.375, 0, 1, 1]);
    flushAll();
    flushMockMappings();
    expect(eng.getSlot(lens)[2] / 2.625).toBeCloseTo(64.5);
    runAt(1, true);
    eng.setSlot(fullscreenState, [1, 0, 1, 1]);
    flushMockMappings();
    expect(eng.getSlot(lens)[2]).toBeCloseTo(72 * 2.625);
  } finally {
    scope.dispose();
    expect(mock.core.engine.slotCount()).toBe(0);
    g['__lim_core'] = prev;
  }
});
