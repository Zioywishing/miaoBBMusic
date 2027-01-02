import { afterEach, expect, test } from 'bun:test';
import { createScope, flushAll } from '@lim/signals-runtime';
import { createStrictMockLimCore } from '../../../lim/bindings/js/signals-runtime/tests/mockLimCore';
import {
  createGallerySlots,
  textureRequests,
  type GallerySurfaceBindSpec,
} from '../../native/gallerySurface';
import { hasActiveMockTweens, stepMockTweens } from '../../native/motion';
import { flushMockMappings } from '../../native/motionMapping';
import { createTsOverlayStore } from '../overlay';
import { createImageViewerStore } from './index';
import { FIT, type Rect } from './geometry';
import type { UiIntent } from '../../native/uiIntents';

const globals = globalThis as Record<string, unknown>;
let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  dispose = undefined;
});
const anchor: Rect = [45, 77, 56, 84];
function setup(origin: Rect | null = null, stage: Rect = [0, 0, 400, 700], reduced = false) {
  const mock = createStrictMockLimCore();
  const e = mock.core.engine;
  const saved = [globals['__lim_core'], globals['__lim_motion']];
  globals['__lim_core'] = mock.core;
  globals['__lim_motion'] = undefined;
  const intents: UiIntent[] = [];
  const store = createImageViewerStore({
    overlay: createTsOverlayStore(() => {}),
    emitIntent: (i) => intents.push(i),
  });
  let scope = createScope();
  dispose = () => {
    try {
      scope.dispose();
      flushMockMappings();
      expect(e.slotCount()).toBe(0);
      expect(mock.livePictureCount()).toBe(0);
    } finally {
      [globals['__lim_core'], globals['__lim_motion']] = saved;
    }
  };
  const slides = [0, 1, 2].map((i) => ({
    assetKey: 'm:' + i,
    width: 1600,
    height: 800,
    caption: '',
    canCopyOriginal: false,
  }));
  const spec: GallerySurfaceBindSpec = { slides, index: 0, stageRect: stage, reduced };
  store.sync({
    index: 0,
    slides,
    count: 3,
    canCopyPost: false,
    originalFailed: false,
    viewerAnchored: !!origin,
    coarse: true,
  });
  store.transition(true, origin, true);
  const mount = (next: GallerySurfaceBindSpec) => {
    const { slots } = createGallerySlots(scope);
    const motion = store.attach(scope, slots);
    motion.layout(next);
    flushAll();
    return { slots, motion };
  };
  let view = mount({ ...spec });
  function sample(ms: number) {
    stepMockTweens(ms / 1000);
    flushMockMappings();
  }
  function input(
    kind: 'down' | 'up' | 'drag' | 'cancel',
    x: number,
    y = 350,
    span = 0,
    contacts = kind === 'up' ? 0 : 1,
    time = 0,
  ) {
    store.gesture(kind, x, y, span, contacts, time, false);
    flushAll();
    flushMockMappings();
  }
  function move(x: number, y = 350, span = 0) {
    e.setSlot(view.slots.inputSlot, [x, y, span, 0]);
    flushMockMappings();
  }
  function update(next: Partial<GallerySurfaceBindSpec>, remount = false) {
    Object.assign(spec, next);
    if (remount) {
      scope.dispose();
      scope = createScope();
      view = mount({ ...spec });
    } else {
      view.motion.layout({ ...spec });
      flushAll();
    }
    flushMockMappings();
  }
  return {
    e,
    intents,
    store,
    spec,
    sample,
    input,
    move,
    update,
    get slots() {
      return view.slots;
    },
    pose: () => e.getSlot(view.slots.poseSlot),
    alpha: () => e.getSlot(view.slots.alphaSlot),
    matrix: (i: 0 | 1 | 2 = 1) => e.getSlot(view.slots.transformSlots[i]),
  };
}

test('fit_zoom_and_origin_crop_keep_pixel_aspect across a 120Hz flight', () => {
  const h = setup(anchor, [0, 64, 1280, 712]);
  expect(h.alpha()).toBe(0);
  expect(h.e.getSlot(h.slots.clipSlot)).toEqual(anchor);
  expect(h.e.getSlot(h.slots.radiusSlot)).toBe(12);
  const count = h.e.slotCount();
  for (let i = 0; i < 39; i++) {
    h.sample(1000 / 120);
    expect(h.matrix()[0] / h.matrix()[4]).toBeCloseTo(2, 5);
    expect(h.e.getSlot(h.slots.radiusSlot)).toBeCloseTo(12 * (1 - h.alpha()));
    expect(h.e.slotCount()).toBe(count);
  }
  expect(h.e.getSlot(h.slots.clipSlot)).toEqual([96, 148, 1088, 544]);
  expect(h.matrix()).toEqual([1088, 0, 96, 0, 544, 148, 0, 0, 1]);
  h.input('down', 640, 420);
  h.input('up', 640, 420);
  h.input('down', 640, 420);
  h.input('up', 640, 420);
  h.sample(160);
  expect(h.matrix()[0]).toBe(2176);
  expect(h.matrix()[2] + h.matrix()[0] / 2).toBe(640);
  expect(h.matrix()[5] + h.matrix()[4] / 2).toBe(420);
  h.e.setSlot(h.slots.sizeSlots[1], [480, 960]);
  flushMockMappings();
  expect(h.matrix()[0] / h.matrix()[4]).toBeCloseTo(0.5);
});

test('spatial_reversal_retargets_visible_frame_and_reduced_motion_snaps', () => {
  const h = setup(anchor);
  h.sample(32);
  const shown = h.alpha(),
    matrix = h.matrix();
  expect(shown).toBeGreaterThan(0);
  expect(shown).toBeLessThan(1);
  h.store.transition(false, anchor, true);
  flushAll();
  expect(h.alpha()).toBe(shown);
  expect(h.matrix()).toEqual(matrix);
  h.sample(32);
  expect(h.alpha()).toBeLessThan(shown);
  const mid = h.alpha();
  h.store.transition(true, anchor, true);
  flushAll();
  expect(h.alpha()).toBe(mid);
  h.sample(32);
  expect(h.alpha()).toBeGreaterThan(mid);
  h.store.transition(false, anchor, true);
  h.update({ reduced: true });
  expect(h.alpha()).toBe(0);
  h.store.transition(true, anchor, false);
  expect(h.alpha()).toBe(1);
  expect(hasActiveMockTweens()).toBeFalse();
});

test('gallery_swipe_resists_edges_and_rebases_without_a_jump', () => {
  const h = setup();
  expect(textureRequests(h.spec).textures).toEqual([
    { slot: 1, assetKey: 'm:0', original: true },
    { slot: 0, assetKey: '', original: false },
    { slot: 2, assetKey: 'm:1', original: false },
  ]);
  h.input('down', 120);
  h.input('drag', 130);
  h.move(220);
  expect(h.pose()[3]).toBe(18);
  h.input('up', 220);
  expect(h.intents).toHaveLength(0);
  h.sample(80);
  expect(h.pose()[3]).toBeGreaterThan(0);
  expect(h.pose()[3]).toBeLessThan(18);
  h.sample(80);
  expect(h.pose()).toEqual(FIT);
  h.input('down', 280);
  h.input('drag', 270);
  h.move(90);
  expect(h.pose()[3]).toBe(-190);
  const neighbor = h.matrix(2);
  h.input('up', 90);
  expect(h.intents).toEqual([{ kind: 'imageViewerAction', op: 'step', delta: 1 }]);
  h.update({ index: 1 });
  expect(h.matrix()).toEqual(neighbor);
  expect(h.pose()[3]).toBe(210);
  h.sample(160);
  expect(h.pose()).toEqual(FIT);
  h.input('down', 100);
  h.input('drag', 115);
  h.move(150);
  h.update({ reduced: true });
  h.input('cancel', 150);
  expect(h.pose()).toEqual(FIT);
  expect(hasActiveMockTweens()).toBeFalse();
});

test('zoom_and_paging_continuity through contact changes and route remount', () => {
  const h = setup();
  h.input('down', 120);
  h.input('down', 180, 350, 120, 2);
  h.move(200, 350, 240);
  expect(h.pose()).toEqual([2, 40, 0, 0]);
  h.move(200, 350, 600);
  expect(h.pose()).toEqual([4, 80, 0, 0]);
  h.move(1200, 850, 600);
  expect(h.pose()).toEqual([4, 552, 26, 0]);
  h.move(180, 350, 50);
  expect(h.pose()).toEqual(FIT);
  h.input('up', 260, 350, 0, 1);
  h.move(40);
  h.input('up', 40);
  expect(h.intents).toHaveLength(0);
  h.input('down', 160);
  h.input('up', 160);
  h.input('down', 160);
  h.input('up', 160);
  h.sample(160);
  expect(h.pose()).toEqual([2, 40, 0, 0]);
  h.input('down', 160);
  h.input('drag', 151);
  h.move(80);
  h.input('up', 80);
  expect(h.pose()).toEqual([2, -40, 0, 0]);
  h.update({ stageRect: [16, 83, 362, 723] });
  expect(h.pose()[0]).toBe(2);
  expect(h.pose()[1]).toBeCloseTo(-36.2);
  h.input('down', 180);
  h.input('up', 180);
  h.input('down', 180);
  h.input('up', 180);
  h.sample(160);
  expect(h.pose()).toEqual(FIT);
  h.input('down', 280);
  h.input('drag', 260);
  h.move(90);
  const next = h.matrix(2);
  h.input('up', 90);
  h.update({ index: 1 }, true);
  expect(h.matrix()).toEqual(next);
  h.sample(160);
  expect(h.pose()).toEqual(FIT);
  h.input('down', 190, 100);
  h.input('up', 190, 100);
  expect(h.intents).toEqual([
    { kind: 'imageViewerAction', op: 'step', delta: 1 },
    { kind: 'imageViewerAction', op: 'close' },
  ]);
});

test('pinch interrupts the visible swipe without snapping and reduced motion targets the new slide', () => {
  const h = setup();
  h.input('down', 240);
  h.input('drag', 200);
  h.move(180);
  h.input('down', 200, 350, 80, 2);
  expect(h.pose()[3]).toBe(-60);
  h.sample(160);
  expect(h.pose()[3]).toBe(0);
  h.move(210, 350, 160);
  h.input('up', 200, 350, 0, 1);
  h.input('up', 200);
  expect(h.pose()[0]).toBe(2);
  h.update({ index: 1 });
  h.update({ reduced: true });
  expect(h.pose()).toEqual(FIT);
});

test('system edge and early cancellation keep the same image and clear the gesture', () => {
  const h = setup();
  h.input('down', 380);
  h.input('drag', 320);
  h.move(160);
  h.input('up', 160);
  expect(h.intents).toHaveLength(0);
  h.input('down', 190);
  h.input('drag', 170);
  h.move(125);
  h.input('cancel', 125);
  expect(h.pose()[3]).toBe(-65);
  h.sample(160);
  expect(h.pose()).toEqual(FIT);
});

test('a relocated thumbnail becomes the return target without changing the interrupted crop', () => {
  const h = setup(anchor);
  h.sample(32);
  const shown = h.e.getSlot(h.slots.clipSlot);
  const destination: Rect = [240, 210, 120, 84];
  h.store.transition(false, destination, true);
  flushAll();
  expect(h.e.getSlot(h.slots.clipSlot)).toEqual(shown);
  h.sample(56);
  const leaving = h.e.getSlot(h.slots.clipSlot);
  h.update({}, true);
  expect(h.e.getSlot(h.slots.clipSlot)).toEqual(leaving);
  h.store.transition(true, anchor, true);
  flushAll();
  expect(h.e.getSlot(h.slots.clipSlot)).toEqual(leaving);
  h.sample(32);
  h.store.transition(false, destination, true);
  flushAll();
  h.sample(320);
  expect(h.e.getSlot(h.slots.clipSlot)).toEqual(destination);
});
