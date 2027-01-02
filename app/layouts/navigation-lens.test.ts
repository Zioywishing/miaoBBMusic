import { expect, test } from 'bun:test';
import { flushAll, flushDeferredDisposals, mountLimApp } from '@lim/signals-runtime';
import { type SlotHandle, type ShaderPaintBindingSpec } from '@lim/ui-core';
import { createStrictMockLimCore } from '../../lim/bindings/js/signals-runtime/tests/mockLimCore';
import { createAppInteractions } from '../native/interactions';
import { syncObservedLayouts, observedLayoutCount } from '../native/layoutMeasure';
import { flushMockMappings } from '../native/motionMapping';
import { DragPhase } from '@lim/signals-widgets';
import { createChromeStore } from '../stores/chrome';
import { NavigationBar } from './NavigationBar';

test('one navigation lens draws shade, directional shine and a single stroke sharing lift', () => {
  const mock = createStrictMockLimCore();
  const globals = globalThis as Record<string, unknown>;
  const previous = globals['__lim_core'];
  globals['__lim_core'] = mock.core;
  const root = mock.core.engine.createViewport(0, { width: 390, height: 844 }, 2);
  const interactions = createAppInteractions();
  const store = createChromeStore({
    width: 390,
    height: 844,
    dpr: 2,
    safeTop: 0,
    safeBottom: 0,
    safeLeft: 0,
    safeRight: 0,
    dark: false,
    reduced: true,
    gpu: false,
    glassMode: 'tint',
    route: 'home',
    fromRoute: null,
    fullscreen: false,
    unread: 0,
    pageScrollable: true,
    mini: null,
    nowMs: 0,
  });
  const lensPaints: ShaderPaintBindingSpec[] = [];
  mock.setOnBindShaderPaintHook((spec) => {
    if (spec.uniforms?.['u_lift']) lensPaints.push(spec);
  });
  let bar!: ReturnType<typeof NavigationBar>;
  const app = mountLimApp(
    (s) => {
      bar = NavigationBar(s, { store, interactions: interactions.registry });
      return bar.node;
    },
    { viewport: 0, root },
  );
  try {
    flushAll();
    const children = mock.core.engine.children;
    const track = children(children(root)[0]!)[0]!;
    const lens = children(track)[children(track).length - 2]!;
    expect(lensPaints).toHaveLength(2);
    expect(lensPaints.filter((p) => p.paint?.style === 'stroke')).toHaveLength(1);
    expect(lensPaints[1]?.uniforms?.['u_lift']).toBe(lensPaints[0]?.uniforms?.['u_lift']);
    const shape = lensPaints[0]?.uniforms?.['u_lens'] as SlotHandle<'vec4'>;
    expect(shape.kind).toBe('vec4');
    expect(lensPaints[1]?.uniforms?.['u_lens']).toBe(shape);
    expect(mock.getNodeVisual(lens)?.layer).toBeUndefined();
    expect(mock.getNodeVisual(lens)?.content).toHaveLength(3);
    // A spatial translation shared by the track and its children must cancel,
    // including Taffy's subpixel spacing, during the drag.
    const face = children(track)[children(track).length - 1]!;
    const buttons = children(face);
    const eng = mock.core.engine;
    const spatial = eng.withSpatial.bind(eng);
    eng.withSpatial = (vp, cb) =>
      spatial(vp, (snap) =>
        cb({
          ...snap,
          worldRect: (n) => {
            if (n === face) return { x: 31.25, y: 724, width: 236, height: 60 };
            const index = buttons.indexOf(n);
            if (index >= 0)
              return { x: 31.25 + 6.5 + 55.75 * index, y: 724, width: 55.75, height: 60 };
            return snap.worldRect(n);
          },
        }),
      );
    syncObservedLayouts(0, true);
    const transform = mock.getNodeVisual(lens)!.transform as SlotHandle<'matrix'>;
    const getCenter = () => {
      const m = eng.getSlot(transform);
      const [x, y, rx, ry] = eng.getSlot(shape);
      expect(rx).toBeCloseTo(m[0] * 24, 5);
      expect(ry).toBeCloseTo(m[4] * 24, 5);
      expect(x).toBeCloseTo(m[2] + rx, 5);
      expect(y).toBeCloseTo(m[5] + ry, 5);
      return m[2] + m[0] * 24;
    };
    expect(getCenter()).toBeCloseTo(34.375, 5);
    mock.setStyleCalls.clear();
    mock.setVisualCalls.clear();
    interactions.bridge.dispatchNodeDrag(face, 34.375, 30, DragPhase.Down);
    interactions.bridge.dispatchNodeDrag(face, 34.375 + 55.75 * 1.25, 30, DragPhase.Move);
    flushMockMappings();
    expect(bar.inspect().position).toBeCloseTo(1.25, 5);
    expect(getCenter()).toBeCloseTo(34.375 + 55.75 * 1.25, 5);
    expect(bar.inspect().lift).toBe(1);
    interactions.bridge.dispatchNodeDrag(face, 118, 30, DragPhase.Cancel);
    flushMockMappings();
    expect(bar.inspect().lift).toBe(0);
    expect(getCenter()).toBeCloseTo(34.375, 5);
    expect(mock.setStyleCalls.size).toBe(0);
    expect(mock.setVisualCalls.size).toBe(0);
    expect(mock.livePictureCount()).toBe(0);
  } finally {
    app.unmount();
    flushDeferredDisposals();
    globals['__lim_core'] = previous;
  }
  expect(observedLayoutCount()).toBe(0);
  expect(mock.core.engine.slotCount()).toBe(0);
  expect(mock.liveEffectCount()).toBe(0);
  expect(mock.liveReactiveCount()).toBe(0);
});
