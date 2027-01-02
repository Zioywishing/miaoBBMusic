import { afterEach, expect, test } from 'bun:test';
import { createScope, createSlot, flushAll, type Scope } from '@lim/signals-runtime';
import { SlotKind } from '@lim/ui-core';
import { createStrictMockLimCore } from '../../../lim/bindings/js/signals-runtime/tests/mockLimCore';
import { clearMotionSettledListeners, resetMockTweens, stepMockTweens } from '../../native/motion';
import { flushMockMappings } from '../../native/motionMapping';
import { createSearchStore } from '../../stores/search';
import { coverCurve } from '../../theme/motion';
import { bindSearchGlassFlight } from './searchFlight';

const nav = [300, 756, 60, 60] as const,
  bar = [16, 186, 300, 52] as const;
let scope: Scope;
let mock: ReturnType<typeof createStrictMockLimCore>;
function setup() {
  scope = createScope();
  mock = createStrictMockLimCore();
  globalThis.__lim_core = mock.core;
  const eng = mock.core.engine;
  const store = createSearchStore();
  const { flight } = store;
  const slots = flight.mount(scope);
  const sync = (route: string, reduced = false, results = false) =>
    store.syncRoute(route, reduced, results);
  sync('home');
  flight.measure('nav', nav);
  const read = () => {
    flushAll();
    flushMockMappings();
    const [tone, size, active, returning] = eng.getSlot(slots.visual);
    return {
      tone,
      size,
      active,
      returning,
      rect: eng.getSlot(slots.rect),
      alpha: eng.getSlot(slots.alpha),
      text: eng.getSlot(slots.textAlpha),
      offsets: eng.getSlot(slots.offsets),
      background: eng.getSlot(slots.background),
    };
  };
  const step = (ms: number) => {
    stepMockTweens(ms / 1000);
    return read();
  };
  return { store, flight, slots, sync, read, step, eng };
}
afterEach(() => {
  scope.dispose();
  flushMockMappings();
  expect(mock.core.engine.slotCount()).toBe(0);
  resetMockTweens();
  clearMotionSettledListeners();
  Reflect.deleteProperty(globalThis, '__lim_core');
});

test('continuous inset remeasurements keep the original deadline and never reverse the path', () => {
  const { sync, flight, read, step, eng, slots } = setup();
  sync('search');
  let prev: readonly [number, number, number, number] = nav;
  for (let i = 0; i <= 35; i++) {
    const dest = [16, 186 - i * 2, 300, 52] as const;
    flight.measure('idle', dest);
    expect(read().rect).toEqual(prev);
    expect(eng.getSlot(slots.initial)).toEqual(nav);
    const progress = eng.getSlot(slots.progress);
    if (!i) expect(progress).toBe(0);
    if (!i) continue;
    const current = step(8);
    expect(eng.getSlot(slots.progress)).toBeGreaterThan(progress);
    expect(eng.getSlot(slots.progress)).toBeCloseTo(coverCurve(i / 35), 6);
    expect(current.rect[1]).toBeLessThan(prev[1]!);
    expect(current.rect[2]).toBeGreaterThan(prev[2]!);
    prev = current.rect;
  }
  expect(read().rect).toEqual([16, 116, 300, 52]);
  expect(flight.active()).toBeTrue();
  expect(flight.settleCommitted()).toBeTrue();
  expect(flight.active()).toBeFalse();
  expect(flight.settleCommitted()).toBeFalse();
});

test('Android text never blinks when IME pushes the destination up by 138dp', () => {
  const { sync, flight, step } = setup();
  flight.measure('nav', [24, 440, 60, 60]);
  sync('search');
  flight.measure('idle', [248, 170, 576, 52]);
  let alpha = 0;
  for (let i = 0; i <= 16; i++) {
    if (i === 9) {
      expect(alpha).toBeGreaterThan(0);
      flight.measure('idle', [248, 32, 576, 52]);
    }
    const current = step(i ? 24 : 0);
    expect(current.text).toBeGreaterThanOrEqual(alpha);
    alpha = current.text;
  }
  expect(alpha).toBe(1);
});

test('nav → idle → nav → idle interrupts both directions using displayed geometry, tone, icon and alpha', () => {
  const { sync, flight, step, read } = setup();
  sync('search');
  flight.measure('idle', bar);
  expect(read()).toMatchObject({ rect: nav, tone: 0, size: 25, active: 1, returning: 0 });
  const frame = step(64);
  expect(frame.tone).toBeCloseTo(coverCurve(64 / 280), 6);
  expect(frame.size).toBeCloseTo(25 - 5 * frame.tone, 6);
  sync('home');
  expect(read()).toEqual({ ...frame, returning: 1 });
  expect(flight.leaving()?.mode).toBe('idle');
  const returning = step(40);
  expect(returning.tone).toBeLessThan(frame.tone);
  expect(returning.size).toBeGreaterThan(frame.size);
  sync('search');
  flight.measure('idle', bar);
  expect(read()).toEqual({ ...returning, returning: 0 });
  expect(flight.leaving()).toBeNull();
  expect(step(240).active).toBe(1);
  expect(flight.settleCommitted()).toBeFalse();
  expect(step(41)).toMatchObject({ rect: bar, tone: 1, size: 20, active: 1, background: 1 });
  expect(flight.settleCommitted()).toBeTrue();
  expect(read()).toMatchObject({ rect: bar, tone: 1, size: 20, active: 0, background: 1 });
  sync('home');
  expect(step(281)).toMatchObject({
    rect: nav,
    tone: 0,
    size: 25,
    active: 1,
    returning: 1,
    background: 0,
    text: 0,
  });
  expect(flight.leaving()?.mode).toBe('idle');
  expect(flight.settleCommitted()).toBeTrue();
  expect(read()).toMatchObject({
    rect: nav,
    tone: 0,
    size: 25,
    active: 0,
    returning: 0,
    background: 0,
  });
  expect(flight.leaving()).toBeNull();
});

test('identity is explicit for equal-width navigation and pill, idle and results; reduced motion cancels queued completion', () => {
  const { sync, flight, step, read } = setup();
  flight.measure('nav', [20, 100, 90, 60], 28);
  sync('search');
  flight.measure('idle', [20, 100, 90, 60], 21);
  expect(flight.source()).toBe('nav');
  const a = step(100);
  expect(a.tone).toBeCloseTo(coverCurve(100 / 280), 6);
  expect(a.size).toBeCloseTo(28 - 7 * a.tone, 6);
  step(200);
  expect(flight.settleCommitted()).toBeTrue();
  sync('search', false, true);
  flight.measure('results', [20, 100, 42, 48], 21);
  expect(flight.source()).toBe('idle');
  expect(step(100)).toMatchObject({ tone: 1, size: 21, active: 1 });
  step(200);
  expect(flight.settleCommitted()).toBeTrue();
  sync('search');
  flight.measure('idle', [20, 100, 38, 52], 21);
  expect(flight.source()).toBe('results');
  expect(step(64).tone).toBe(1);
  sync('home', true);
  expect(flight.leaving()).toBeNull();
  expect(read()).toMatchObject({ active: 0, size: 28, tone: 0 });
  step(400);
  expect(flight.active()).toBeFalse();
});

test('glass and hit transforms share one field, the magnifier scales about its own center, only slots change', () => {
  const { sync, flight, step, eng, slots: world } = setup();
  const matrix = () => createSlot(scope, SlotKind.Matrix, mock.core.skia.Matrix.identity()).handle;
  const scalar = () => createSlot(scope, SlotKind.Scalar, 0).handle;
  const vec = () => createSlot(scope, SlotKind.Vec4, [0, 0, 0, 0]).handle;
  const slots = {
    searchShift: matrix(),
    searchIconShift: matrix(),
    searchTextShift: world.textShift,
    searchBodyShift: world.bodyShift,
    searchBodyAlpha: world.bodyAlpha,
    searchChromeShift: world.chromeShift,
    searchChromeAlpha: scalar(),
    pillTranslation: matrix(),
    pillShapeRect: vec(),
    iconScale: matrix(),
    toneAlpha: scalar(),
  };
  const glass = {
    viewportMeta: vec(),
    trackGeom: vec(),
    lensGeom: vec(),
    lensState: vec(),
    lensLift: scalar(),
    orbGeom: vec(),
    opticsA: vec(),
    opticsB: vec(),
    pointerLight: vec(),
    rimColor: vec(),
  };
  bindSearchGlassFlight(
    scope,
    flight,
    slots,
    () => ({
      role: 'active',
      mode: 'idle',
      destRect: bar,
      dpr: 2.25,
      spaceScale: 2.25,
      light: true,
      navLight: false,
      searchLight: true,
      iconBaseSize: 20,
      performance: false,
    }),
    () => glass,
  );
  sync('search');
  flight.measure('idle', bar);
  mock.setStyleCalls.clear();
  mock.setVisualCalls.clear();
  for (const dt of [0, 8, 32, 64, 64, 80, 32]) {
    const {
      rect: [x, y, w, h],
      tone,
      size,
    } = step(dt);
    const hit = eng.getSlot(slots.searchShift);
    expect(hit[0] * bar[2]).toBeCloseTo(w, 5);
    expect(hit[4] * bar[3]).toBeCloseTo(h, 5);
    const offset = eng.getSlot(slots.pillTranslation);
    expect((bar[0] + offset[2]) * 2.25).toBeCloseTo(Math.round(x * 2.25), 5);
    expect((bar[1] + offset[5]) * 2.25).toBeCloseTo(Math.round(y * 2.25), 5);
    expect(eng.getSlot(slots.pillShapeRect)).toEqual([0, 0, w * 2.25, h * 2.25]);
    expect(eng.getSlot(glass.viewportMeta)).toEqual([x, y, 0, tone]);
    expect(eng.getSlot(glass.opticsA)[3]).toBeCloseTo(h / 2 - 0.45, 5);
    const icon = eng.getSlot(slots.iconScale);
    expect(icon[0] * 20).toBeCloseTo(size, 5);
    expect(icon[2] + icon[0] * 10).toBeCloseTo(10, 5);
  }
  expect(mock.setStyleCalls.size).toBe(0);
  expect(mock.setVisualCalls.size).toBe(0);
});

test('a reversal before presentation invalidates the previous completion', () => {
  const { sync, flight, step, read } = setup();
  sync('search');
  flight.measure('idle', bar);
  const last = step(280);
  expect(last.active).toBe(1);
  sync('home');
  expect(flight.settleCommitted()).toBeFalse();
  expect(read()).toEqual({ ...last, returning: 1 });
  expect(step(280).returning).toBe(1);
  sync('search', true);
  expect(flight.settleCommitted()).toBeFalse();
  expect(read()).toMatchObject({ rect: bar, active: 0, returning: 0 });
});
