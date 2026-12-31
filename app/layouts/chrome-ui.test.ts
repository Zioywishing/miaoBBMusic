import { afterEach, describe, expect, test } from 'bun:test';
import { DrawOpKind, HitMode, NodeShapeKind, SlotKind } from '@lim/ui-core';
import type {
  LimCoreGlobal,
  Matrix3,
  NodeHandle,
  ReactiveImageFilterHandle,
  ReactivePictureHandle,
  SlotHandle,
  SlotKindValue,
  TaffyStyleFull,
} from '@lim/ui-core';
import {
  createSlot,
  flushAll,
  flushDeferredDisposals,
  mountLimApp,
  signal,
} from '@lim/signals-runtime';
import { DragPhase } from '@lim/signals-widgets';
import type { LimTextGlobal, ParagraphSpec, StandardInteractionBridge } from '@lim/signals-widgets';
import { createStrictMockLimCore } from '../../lim/bindings/js/signals-runtime/tests/mockLimCore';
import type { GlassBackdropSlots, GlassBackdropSpec, LimLiquidGlassGlobal } from '../native/glass';
import { createAppInteractions } from '../native/interactions';
import type { LimMediaImageGlobal } from '../native/mediaImage';
import { setTestUiIntentSink, type LimUiIntentsGlobal, type UiIntent } from '../native/uiIntents';
import {
  computeDockGeometry,
  createChromeStore,
  resolveGlassMode,
  type ChromeSyncInput,
  type MiniPlayerProjection,
} from '../stores/chrome';
import { MiniPlayer } from './MiniPlayer';
import { NavigationBar, lensGeometry } from './NavigationBar';
import { TopBar } from './TopBar';

interface TestGlobals {
  __lim_core?: LimCoreGlobal | undefined;
  __lim_liquid_glass?: LimLiquidGlassGlobal | undefined;
  __lim_media_image?: LimMediaImageGlobal | undefined;
  __lim_ui_intents?: LimUiIntentsGlobal | undefined;
  __lim_interactions?: StandardInteractionBridge | undefined;
  __lim_text?: LimTextGlobal | undefined;
}

const g = globalThis as unknown as TestGlobals;

function setupMockCore(width = 390, height = 844, dpr = 2) {
  const mock = createStrictMockLimCore();
  g.__lim_core = mock.core;
  const root = mock.core.engine.createViewport(0, { width, height }, dpr);
  return { mock, root };
}

function assertZeroLeaks(mock: ReturnType<typeof createStrictMockLimCore>) {
  expect(mock.core.engine.slotCount()).toBe(0);
  expect(mock.liveEffectCount()).toBe(0);
  expect(mock.liveReactiveCount()).toBe(0);
  expect(mock.livePictureCount()).toBe(0);
}

function baseSyncInput(overrides: Partial<ChromeSyncInput> = {}): ChromeSyncInput {
  return {
    width: 390,
    height: 844,
    dpr: 2,
    safeTop: 44,
    safeRight: 0,
    safeBottom: 16,
    safeLeft: 0,
    dark: false,
    reduced: false,
    gpu: true,
    glassMode: null,
    route: 'home',
    fromRoute: null,
    fullscreen: false,
    unread: 0,
    pageScrollable: true,
    mini: null,
    nowMs: 0,
    ...overrides,
  };
}

function baseMini(overrides: Partial<MiniPlayerProjection> = {}): MiniPlayerProjection {
  return {
    visible: true,
    dormant: false,
    title: '海阔天空',
    author: 'Beyond',
    coverAsset: 'cover:bv1',
    paused: false,
    ended: false,
    loading: false,
    error: false,
    canNext: true,
    canPrev: true,
    queue: true,
    sleepMode: false,
    sleepLabel: '',
    sleepFading: false,
    positionMs: 30_000,
    durationMs: 120_000,
    coarse: true,
    ...overrides,
  };
}

function installMockLiquidGlass(mock: ReturnType<typeof createStrictMockLimCore>) {
  const boundModes: string[] = [];
  const disposalOrder: string[] = [];
  let liveEffects = 0;
  let nextEffId = 1;

  mock.setOnDestroyReactiveHook(() => {
    disposalOrder.push('destroyReactive');
  });

  const originalDestroySlot = mock.core.engine.destroySlot.bind(mock.core.engine);
  mock.core.engine.destroySlot = <K extends SlotKindValue>(slot: SlotHandle<K>) => {
    disposalOrder.push('destroySlot');
    originalDestroySlot(slot);
  };

  const effByFilter = new Map<object, ReturnType<typeof mock.core.skia.compileRuntimeShader>>();
  const prevDestroyReactive = mock.core.skia.destroyReactive.bind(mock.core.skia);
  mock.core.skia.destroyReactive = (h) => {
    prevDestroyReactive(h);
    const paired = effByFilter.get(h);
    if (paired) {
      effByFilter.delete(h);
      mock.core.skia.destroyRuntimeEffect(paired);
    }
  };

  const bindTracked = (
    kind: 'device' | 'logical',
    spec: GlassBackdropSpec,
    slots: GlassBackdropSlots,
  ): ReactiveImageFilterHandle => {
    boundModes.push(`${kind}:${spec.tier}:${spec.material}:${spec.dpr ?? 1}`);
    const eff = mock.core.skia.compileRuntimeShader('half4 main(float2 p) { return half4(1); }');
    const filter = mock.core.skia.bindBackdropFilter({
      kind: 'runtimeShader',
      effect: eff,
      sampleRadius: 4,
      childShaderName: 'u_bg',
      uniforms: {
        u_viewport: slots.viewportMeta,
        u_track: slots.trackGeom,
        u_lens: slots.lensGeom,
        u_lift: slots.lensLift,
        u_optics_a: slots.opticsA,
        u_optics_b: slots.opticsB,
      },
    });
    effByFilter.set(filter, eff);
    return filter;
  };

  g.__lim_liquid_glass = {
    GLASS_SHADOW_PAD: 24,
    compileEffects() {
      liveEffects++;
      return nextEffId++;
    },
    destroyEffects() {
      liveEffects--;
      disposalOrder.push('destroyEffects');
    },
    bindBackdrop(_id, spec, slots) {
      return bindTracked('logical', spec, slots);
    },
    bindDeviceBackdrop(_id, spec, slots) {
      return bindTracked('device', spec, slots);
    },
    bindShadow() {
      throw new Error('not used');
    },
  };

  return {
    boundModes,
    disposalOrder,
    liveEffects: () => liveEffects,
  };
}

function installMockTextAndMedia(mock: ReturnType<typeof createStrictMockLimCore>) {
  const texts: ParagraphSpec[] = [];
  const boundImages: string[] = [];
  const unboundImages: number[] = [];
  let nextParaId = 1;
  let nextImgId = 1;

  g.__lim_text = {
    bindParagraph(_node, spec) {
      texts.push(spec);
      const picture = mock.core.skia.recordPicture([]) as unknown as ReactivePictureHandle;
      return { id: nextParaId++, picture, width: 120, height: 20 };
    },
    updateParagraph(_id, _node, spec) {
      texts.push(spec);
      const picture = mock.core.skia.recordPicture([]) as unknown as ReactivePictureHandle;
      return { picture, width: 120, height: 20 };
    },
    destroyParagraph() {},
  };

  g.__lim_media_image = {
    bind(_node, key) {
      boundImages.push(key);
      const picture = mock.core.skia.recordPicture([]) as unknown as ReactivePictureHandle;
      return { id: nextImgId++, picture };
    },
    update(_id, key) {
      boundImages.push(key);
      return true;
    },
    unbind(id) {
      unboundImages.push(id);
      return true;
    },
  };

  return { texts, boundImages, unboundImages };
}

function collectAllNodes(
  mock: ReturnType<typeof createStrictMockLimCore>,
  start: NodeHandle,
): NodeHandle[] {
  const out: NodeHandle[] = [start];
  for (const child of mock.core.engine.children(start)) {
    out.push(...collectAllNodes(mock, child));
  }
  return out;
}

afterEach(() => {
  setTestUiIntentSink(null);
  g.__lim_liquid_glass = undefined;
  g.__lim_media_image = undefined;
  g.__lim_ui_intents = undefined;
  g.__lim_interactions = undefined;
  g.__lim_text = undefined;
  g.__lim_core = undefined;
});

describe('computeDockGeometry and resolveGlassMode', () => {
  test('matches src/chrome.rs::Dock::at across phone 390/320/288 + safe areas and keeps >= 44dp hit targets', () => {
    for (const [viewport, expectedWidth] of [
      [390, 308],
      [320, 304],
      [288, 272],
    ] as const) {
      const d = computeDockGeometry(viewport, 844, [44, 0, 16, 0], true);
      expect(d.phone).toBe(true);
      expect(d.track.x).toBeCloseTo(d.mini.x, 4);
      expect(d.search.x + d.search.width).toBeCloseTo(d.mini.x + expectedWidth, 4);
      expect(d.mini.width).toBeCloseTo(expectedWidth, 4);
      expect(d.mini.height).toBe(72);
      expect(d.track.y - d.mini.y - 72).toBeCloseTo(12, 4);
      expect(d.track.y + d.track.height).toBeCloseTo(808, 4);
      for (const btn of d.buttons) {
        expect(btn.width).toBeGreaterThanOrEqual(44);
        expect(btn.height).toBeGreaterThanOrEqual(44);
      }

      // Secondary route shifts phone mini down by track.height + 12 to sit at bottom - 72.
      const secondary = computeDockGeometry(viewport, 844, [44, 0, 16, 0], false);
      expect(secondary.mini.y - d.mini.y).toBeCloseTo(d.track.height + 12, 4);
      expect(secondary.mini.width).toBeCloseTo(d.mini.width, 4);
    }

    // Safe left/right insets shift phone dock inside available horizontal span.
    const withSideSafe = computeDockGeometry(390, 844, [0, 20, 16, 10], true);
    expect(withSideSafe.track.x).toBeCloseTo(10 + (360 - 308) / 2, 4);
  });

  test('matches tablet 1138 and desktop 1280 rail + mini player geometry', () => {
    const tablet = computeDockGeometry(1138, 711, [0, 0, 0, 0], true);
    expect(tablet.phone).toBe(false);
    expect(tablet.track.x).toBe(24);
    expect(tablet.track.width).toBe(60);
    expect(tablet.search.y).toBeCloseTo(tablet.track.y + tablet.track.height + 12, 4);
    expect(tablet.mini.width).toBe(688);
    expect(tablet.mini.height).toBe(64);
    expect(tablet.mini.y).toBe(711 - 20 - 64);
    for (const btn of tablet.buttons) {
      expect(btn.width).toBeGreaterThanOrEqual(44);
      expect(btn.height).toBeGreaterThanOrEqual(44);
    }

    const desktop = computeDockGeometry(1280, 800, [0, 0, 0, 0], true);
    expect(desktop.phone).toBe(false);
    expect(desktop.track.x).toBe(32);
    expect(desktop.mini.width).toBe(688);
    expect(desktop.mini.height).toBe(64);
    expect(desktop.mini.x).toBeCloseTo((1280 - 688) / 2, 4);

    // Narrow wide window (800dp) shrinks mini width by 2*(24+76) on primary vs 2*24 on secondary.
    const narrowWidePrimary = computeDockGeometry(800, 700, [0, 0, 0, 0], true);
    const narrowWideSecondary = computeDockGeometry(800, 700, [0, 0, 0, 0], false);
    expect(narrowWidePrimary.mini.width).toBe(600);
    expect(narrowWideSecondary.mini.width).toBe(688);
  });

  test('resolveGlassMode mirrors src/glass.rs::mode', () => {
    expect(resolveGlassMode(null, true, 250_000)).toBe('liquid');
    expect(resolveGlassMode('auto', false, 100_000)).toBe('blur');
    expect(resolveGlassMode('auto', false, 180_000)).toBe('blur');
    expect(resolveGlassMode('auto', false, 180_001)).toBe('tint');
    expect(resolveGlassMode('liquid', false, 250_000)).toBe('liquid');
    expect(resolveGlassMode('liquidPerformance', true, 90_000)).toBe('performance');
    expect(resolveGlassMode('blur', true, 90_000)).toBe('blur');
    expect(resolveGlassMode('tint', true, 200)).toBe('tint');
  });

  test('lensGeometry stays strictly inside track along both phone and wide axes', () => {
    for (const [w, h] of [
      [390, 844],
      [1138, 711],
    ] as const) {
      const dock = computeDockGeometry(w, h, [0, 0, 0, 0], true);
      for (let n = 0; n <= 60; n++) {
        const pos = n / 20;
        const [x, y, rx, ry] = lensGeometry(dock, pos, 1);
        expect(x).toBeGreaterThanOrEqual(rx);
        expect(x + rx).toBeLessThanOrEqual(dock.track.width + 1e-4);
        expect(y).toBeGreaterThanOrEqual(ry);
        expect(y + ry).toBeLessThanOrEqual(dock.track.height + 1e-4);
        const expected = 34 + pos * 56;
        const along = dock.phone ? x : y;
        const across = dock.phone ? y : x;
        expect(along).toBeCloseTo(expected, 3);
        expect(across).toBeCloseTo(30, 3);
      }
    }
  });
});

describe('NavigationBar', () => {
  test('supports continuous horizontal/vertical drag, guards return-to-origin/out-of-bounds/search/cancel, and avoids Taffy relayout', () => {
    const { mock, root } = setupMockCore(390, 844, 2);
    const interactions = createAppInteractions();
    const intents: UiIntent[] = [];
    setTestUiIntentSink((i) => intents.push(i));

    const store = createChromeStore(baseSyncInput());
    let handle!: ReturnType<typeof NavigationBar>;

    const app = mountLimApp(
      (s) => {
        handle = NavigationBar(s, { store, interactions: interactions.registry });
        return handle.node;
      },
      { viewport: 0, root },
    );
    flushAll();

    const navRoot = mock.core.engine.children(root)[0]!;
    const [trackWrapper, searchWrapper] = mock.core.engine.children(navRoot);
    const [, trackFace] = mock.core.engine.children(trackWrapper!);
    const [, searchFace] = mock.core.engine.children(searchWrapper!);
    const tabNodes = mock.core.engine.children(trackFace!);
    expect(tabNodes).toHaveLength(4);

    // Clear style call tracking after initial mount to assert zero Taffy relayout on drag & tab switch.
    mock.setStyleCalls.clear();

    // 1. Horizontal continuous drag on phone: press tab 0 -> drag to tab 2 -> release navigates to 'messages'.
    const d = store.dock();
    const btn0X = d.buttons[0].x - d.track.x + d.buttons[0].width * 0.5; // 34
    const btn2X = d.buttons[2].x - d.track.x + d.buttons[2].width * 0.5; // 146
    const cy = d.track.height * 0.5; // 30

    expect(interactions.bridge.resolveDragTarget([tabNodes[0]!, trackFace!])).toBe(trackFace!);
    interactions.bridge.dispatchNodeDrag(trackFace!, btn0X, cy, DragPhase.Down);
    expect(handle.inspect().tracking).toBe(true);

    interactions.bridge.dispatchNodeDrag(trackFace!, btn2X, cy, DragPhase.Move);
    expect(handle.inspect().position).toBeCloseTo(2, 3);
    expect(intents).toHaveLength(0); // Never switches until release!

    interactions.bridge.dispatchNodeDrag(trackFace!, btn2X, cy, DragPhase.Up);
    expect(intents).toEqual([{ kind: 'go', route: 'messages' }]);
    expect(handle.inspect().tracking).toBe(false);

    // Sync route to messages and assert ZERO setStyle calls during drag + tab switch.
    store.sync(baseSyncInput({ route: 'messages', unread: 3 }));
    flushAll();
    expect(mock.setStyleCalls.size).toBe(0);

    // 2. Drag away then drag BACK to original item (messages=2) -> keeps original page (zero intent).
    intents.length = 0;
    interactions.bridge.dispatchNodeDrag(trackFace!, btn2X, cy, DragPhase.Down);
    interactions.bridge.dispatchNodeDrag(trackFace!, btn0X, cy, DragPhase.Move);
    expect(handle.inspect().position).toBeCloseTo(0, 3);
    interactions.bridge.dispatchNodeDrag(trackFace!, btn2X, cy, DragPhase.Move);
    interactions.bridge.dispatchNodeDrag(trackFace!, btn2X, cy, DragPhase.Up);
    expect(intents).toHaveLength(0);

    // 3. Drag outside track onto the independent search button -> lens springs back, lift -> 0, release emits NOTHING.
    const searchLocalX = d.search.x - d.track.x + d.search.width * 0.5;
    interactions.bridge.dispatchNodeDrag(trackFace!, btn2X, cy, DragPhase.Down);
    interactions.bridge.dispatchNodeDrag(trackFace!, searchLocalX, cy, DragPhase.Move);
    handle.sample(100);
    handle.sample(240);
    expect(handle.inspect().lift).toBeCloseTo(0, 3);
    expect(handle.inspect().position).toBeLessThan(2.5);
    interactions.bridge.dispatchNodeDrag(trackFace!, searchLocalX, cy, DragPhase.Up);
    expect(intents).toHaveLength(0);

    // 4. Drag then system Cancel -> keeps original page, tracking false.
    interactions.bridge.dispatchNodeDrag(trackFace!, btn2X, cy, DragPhase.Down);
    interactions.bridge.dispatchNodeDrag(trackFace!, btn0X, cy, DragPhase.Move);
    interactions.bridge.dispatchNodeDrag(trackFace!, btn0X, cy, DragPhase.Cancel);
    expect(handle.inspect().tracking).toBe(false);
    expect(intents).toHaveLength(0);

    // 5. Independent click on search button emits `{ kind: 'go', route: 'search' }`.
    interactions.bridge.dispatchNodeClick(searchFace!);
    expect(intents).toEqual([{ kind: 'go', route: 'search' }]);

    // 6. `separateSearch` hides independent search button and blocks clicks.
    intents.length = 0;
    store.sync(baseSyncInput({ route: 'home', fromRoute: 'search' }));
    flushAll();
    expect(store.separateSearch()).toBe(true);
    expect(mock.getNodeVisual(searchFace!)?.hit).toBe(HitMode.IgnoreSubtree);
    interactions.bridge.dispatchNodeClick(searchFace!);
    expect(intents).toHaveLength(0);

    // 7. Wide vertical drag along side rail (tablet 1138).
    store.sync(
      baseSyncInput({ width: 1138, height: 711, safeTop: 0, safeBottom: 0, route: 'home' }),
    );
    flushAll();
    const wd = store.dock();
    expect(wd.phone).toBe(false);
    const wCx = wd.track.width * 0.5;
    const wBtn0Y = wd.buttons[0].y - wd.track.y + wd.buttons[0].height * 0.5;
    const wBtn3Y = wd.buttons[3].y - wd.track.y + wd.buttons[3].height * 0.5;
    interactions.bridge.dispatchNodeDrag(trackFace!, wCx, wBtn0Y, DragPhase.Down);
    interactions.bridge.dispatchNodeDrag(trackFace!, wCx, wBtn3Y, DragPhase.Move);
    expect(handle.inspect().position).toBeCloseTo(3, 3);
    interactions.bridge.dispatchNodeDrag(trackFace!, wCx, wBtn3Y, DragPhase.Up);
    expect(intents).toEqual([{ kind: 'go', route: 'me' }]);

    app.unmount();
    flushDeferredDisposals();
    assertZeroLeaks(mock);
  });

  test('supports liquid/performance/blur/tint glass tiers, light/dark contrast, and strict disposal order', () => {
    const { mock, root } = setupMockCore(390, 844, 2.25);
    const glass = installMockLiquidGlass(mock);
    const interactions = createAppInteractions();

    const store = createChromeStore(
      baseSyncInput({ width: 390, height: 844, dpr: 2.25, dark: false, pageScrollable: true }),
    );
    // Phone scrollable video tab ('home') in light theme uses dark glass for contrast!
    expect(store.navLight()).toBe(false);

    let handle!: ReturnType<typeof NavigationBar>;
    const app = mountLimApp(
      (s) => {
        handle = NavigationBar(s, { store, interactions: interactions.registry });
        return handle.node;
      },
      { viewport: 0, root },
    );
    flushAll();

    const navRoot = mock.core.engine.children(root)[0]!;
    const [trackWrapper] = mock.core.engine.children(navRoot);
    const [trackBackdrop] = mock.core.engine.children(trackWrapper!);

    // Quality liquid tier uses bindDeviceBackdrop for both track and search + 1/dpr physical pixel scale.
    expect(glass.boundModes).toEqual(['device:ultra:clear:2.25', 'device:ultra:clear:2.25']);
    const liquidTransform = mock.getNodeVisual(trackBackdrop!)?.transform as Matrix3;
    expect(liquidTransform[0]).toBeCloseTo(1 / 2.25, 4);
    expect(glass.liveEffects()).toBe(1);

    // Light plain tab ('messages') switches navLight to true.
    store.sync(baseSyncInput({ width: 390, height: 844, dpr: 2.25, route: 'messages' }));
    expect(store.navLight()).toBe(true);

    // Dark theme forces navLight to false even on wide rail.
    store.sync(baseSyncInput({ width: 1138, height: 711, dpr: 2, dark: true, route: 'me' }));
    expect(store.navLight()).toBe(false);

    // Performance tier switches to bindBackdrop + balanced + logical 1x transform.
    store.sync(
      baseSyncInput({
        width: 390,
        height: 844,
        dpr: 2,
        glassMode: 'liquidPerformance',
      }),
    );
    flushAll();
    expect(glass.boundModes).toContain('logical:balanced:clear:2');
    expect(mock.getNodeVisual(trackBackdrop!)?.transform).toBeUndefined();

    // Blur tier uses Gaussian backdrop filter.
    store.sync(baseSyncInput({ width: 390, height: 844, dpr: 2, glassMode: 'blur' }));
    flushAll();
    expect(mock.getNodeVisual(trackBackdrop!)?.underlay?.[0]?.op).toBe(DrawOpKind.Backdrop);

    // Tint tier removes backdrop filter completely.
    store.sync(baseSyncInput({ width: 390, height: 844, dpr: 2, glassMode: 'tint' }));
    flushAll();
    expect(mock.getNodeVisual(trackBackdrop!)?.underlay).toBeUndefined();

    // Return to liquid mode to verify strict destroyReactive -> destroyEffects -> destroySlot on unmount.
    store.sync(baseSyncInput({ width: 390, height: 844, dpr: 2, glassMode: 'liquid' }));
    flushAll();
    glass.disposalOrder.length = 0;

    app.unmount();
    flushDeferredDisposals();

    expect(glass.liveEffects()).toBe(0);
    assertZeroLeaks(mock);

    const firstReactive = glass.disposalOrder.indexOf('destroyReactive');
    const firstEffects = glass.disposalOrder.indexOf('destroyEffects');
    const firstSlot = glass.disposalOrder.indexOf('destroySlot');
    expect(firstReactive).toBeGreaterThanOrEqual(0);
    expect(firstEffects).toBeGreaterThan(firstReactive);
    expect(firstSlot).toBeGreaterThan(firstEffects);
  });

  test('synchronizes phone miniShiftSlot 1:1 with nav show/hide animation and honors reducedMotion', () => {
    const { mock, root } = setupMockCore(390, 844, 2);
    const interactions = createAppInteractions();
    const store = createChromeStore(baseSyncInput({ route: 'home', safeBottom: 16 }));

    let handle!: ReturnType<typeof NavigationBar>;
    const app = mountLimApp(
      (s) => {
        handle = NavigationBar(s, { store, interactions: interactions.registry });
        return handle.node;
      },
      { viewport: 0, root },
    );
    flushAll();

    // At rest on primary route: shown = 1, navShift = identity, miniShift = identity.
    expect(handle.inspect().shown).toBe(1);
    expect(mock.core.engine.getSlot(handle.navShiftSlot)).toEqual([1, 0, 0, 0, 1, 0, 0, 0, 1]);
    expect(mock.core.engine.getSlot(handle.miniShiftSlot)).toEqual([1, 0, 0, 0, 1, 0, 0, 0, 1]);

    // Navigate to secondary route ('detail'): nav hides over 240ms and miniShift immediately compensates -72dp!
    const lift = store.dock().track.height + 12; // 72
    store.sync(baseSyncInput({ route: 'detail', safeBottom: 16 }));
    expect(handle.active()).toBe(true);
    const immediateMiniShift = mock.core.engine.getSlot(handle.miniShiftSlot) as Matrix3;
    expect(immediateMiniShift[5]).toBeCloseTo(-lift, 3);

    // Anchor at t=1000, step halfway at t=1120 -> nav shifts down +(104+16)*(1-shown), miniShift = -lift*shown.
    expect(handle.sample(1000)).toBe(true);
    expect(handle.sample(1120)).toBe(true);
    const midShown = handle.inspect().shown;
    expect(midShown).toBeGreaterThan(0);
    expect(midShown).toBeLessThan(1);
    const midNav = mock.core.engine.getSlot(handle.navShiftSlot) as Matrix3;
    const midMini = mock.core.engine.getSlot(handle.miniShiftSlot) as Matrix3;
    expect(midNav[5]).toBeCloseTo((104 + 16) * (1 - midShown), 3);
    expect(midMini[5]).toBeCloseTo(-lift * midShown, 3);

    // Finish at t=1240 -> shown = 0, nav hidden offscreen, miniShift settled to 0.
    expect(handle.sample(1240)).toBe(false);
    expect(handle.inspect().shown).toBe(0);
    expect((mock.core.engine.getSlot(handle.navShiftSlot) as Matrix3)[2]).toBe(-32768);
    expect((mock.core.engine.getSlot(handle.miniShiftSlot) as Matrix3)[5]).toBeCloseTo(0, 4);

    // Return to primary route ('home') -> miniShift starts at +lift and glides to 0 as shown goes 0 -> 1.
    store.sync(baseSyncInput({ route: 'home', safeBottom: 16 }));
    expect((mock.core.engine.getSlot(handle.miniShiftSlot) as Matrix3)[5]).toBeCloseTo(lift, 3);
    handle.sample(2000);
    handle.sample(2120);
    const backShown = handle.inspect().shown;
    expect((mock.core.engine.getSlot(handle.miniShiftSlot) as Matrix3)[5]).toBeCloseTo(
      lift * (1 - backShown),
      3,
    );

    // Wide rail slides left on hide, leaving miniShiftSlot identity.
    store.sync(
      baseSyncInput({ width: 1138, height: 711, safeLeft: 10, safeBottom: 0, route: 'home' }),
    );
    handle.sample(3000);
    handle.sample(3240);
    store.sync(
      baseSyncInput({ width: 1138, height: 711, safeLeft: 10, safeBottom: 0, route: 'detail' }),
    );
    handle.sample(4000);
    handle.sample(4120);
    const wideShown = handle.inspect().shown;
    const wideNav = mock.core.engine.getSlot(handle.navShiftSlot) as Matrix3;
    expect(wideNav[2]).toBeCloseTo(-(24 + 84 + 10) * (1 - wideShown), 3);
    expect(mock.core.engine.getSlot(handle.miniShiftSlot)).toEqual([1, 0, 0, 0, 1, 0, 0, 0, 1]);

    // reducedMotion jumps immediately to final state with zero active animations.
    store.sync(baseSyncInput({ route: 'home', reduced: true }));
    expect(handle.active()).toBe(false);
    expect(handle.inspect().shown).toBe(1);
    store.sync(baseSyncInput({ route: 'detail', reduced: true }));
    expect(handle.active()).toBe(false);
    expect(handle.inspect().shown).toBe(0);

    app.unmount();
    flushDeferredDisposals();
    assertZeroLeaks(mock);
  });
});

describe('TopBar', () => {
  test('renders fixed header with back button, 6dp fade shader, status-only fade mode, theme switching, and zero leaks', () => {
    const { mock, root } = setupMockCore(390, 844, 2);
    const { texts } = installMockTextAndMedia(mock);
    const interactions = createAppInteractions();
    const intents: UiIntent[] = [];
    setTestUiIntentSink((i) => intents.push(i));

    const width = signal(390);
    const safeTop = signal(44);
    const safeLeft = signal(0);
    const safeRight = signal(0);
    const contentX = signal(16);
    const title = signal('设置');
    const showBar = signal(true);
    const showStatusFade = signal(true);
    const dark = signal(false);
    const reduced = signal(false);

    let customBackClicks = 0;
    const useCustomBack = signal(false);

    const app = mountLimApp(
      (s) =>
        TopBar(s, {
          width,
          safeTop,
          safeLeft,
          safeRight,
          contentX,
          title,
          showBar,
          showStatusFade,
          dark,
          reduced,
          interactions: interactions.registry,
          onBack: () => {
            if (useCustomBack()) {
              customBackClicks++;
            } else {
              // Exercise fallback path in a second mount below.
              intents.push({ kind: 'back' });
            }
          },
        }),
      { viewport: 0, root },
    );
    flushAll();

    const topRoot = mock.core.engine.children(root)[0]!;
    const [fadeNode, hitShieldNode] = mock.core.engine.children(topRoot);

    // Height is safeTop (44) + bar (52) + fade (6) = 102; hit shield is 96 (44 + 52).
    const rootStyle = mock.getNodeStyle(topRoot) as TaffyStyleFull;
    expect(rootStyle.size.height).toMatchObject({ value: 102 });
    const shieldStyle = mock.getNodeStyle(hitShieldNode!) as TaffyStyleFull;
    expect(shieldStyle.size.height).toMatchObject({ value: 96 });
    expect(mock.getNodeVisual(hitShieldNode!)?.hit).toBe(HitMode.Auto);

    // Fade node uses DrawOp::Shape with ReactivePaintHandle (zero SaveLayer).
    const fadeVisual = mock.getNodeVisual(fadeNode!)!;
    expect(fadeVisual.layer).toBeUndefined();
    expect(fadeVisual.content?.[0]?.op).toBe(DrawOpKind.Shape);

    // Title renders at 20dp bold single line.
    expect(texts.some((p) => p.text === '设置' && p.fontSize === 20 && p.weight === 700)).toBe(
      true,
    );

    // Back button click dispatches custom callback.
    const rowNode = mock.core.engine.children(hitShieldNode!)[0]!;
    const backBtnNode = mock.core.engine.children(rowNode)[0]!;
    expect((mock.getNodeStyle(backBtnNode) as TaffyStyleFull).size.width).toMatchObject({
      value: 44,
    });
    useCustomBack(true);
    interactions.bridge.dispatchNodeClick(backBtnNode);
    expect(customBackClicks).toBe(1);

    // Theme switch updates shader uniform slot without recompiling RuntimeEffect.
    const effectsBefore = mock.liveEffectCount();
    dark(true);
    flushAll();
    expect(mock.liveEffectCount()).toBe(effectsBefore);

    // Status-only fade mode (`!showBar && showStatusFade && safeTop > 0`): unmounts bar content, height = safeTop (44).
    showBar(false);
    flushAll();
    expect((mock.getNodeStyle(topRoot) as TaffyStyleFull).size.height).toMatchObject({ value: 44 });
    expect(mock.core.engine.children(hitShieldNode!)).toHaveLength(0);

    // Fully hidden when both flags are off.
    showStatusFade(false);
    flushAll();
    expect((mock.getNodeStyle(topRoot) as TaffyStyleFull).size.height).toMatchObject({ value: 0 });
    expect(mock.getNodeVisual(topRoot)?.hit).toBe(HitMode.IgnoreSubtree);

    app.unmount();
    flushDeferredDisposals();
    assertZeroLeaks(mock);

    // Verify default `emitUiIntent({ kind: 'back' })` when `onBack` is omitted.
    intents.length = 0;
    showBar(true);
    const appDefaultBack = mountLimApp(
      (s) =>
        TopBar(s, {
          width,
          safeTop,
          safeLeft,
          safeRight,
          contentX,
          title,
          showBar,
          showStatusFade,
          dark,
          reduced,
          interactions: interactions.registry,
        }),
      { viewport: 0, root },
    );
    flushAll();
    const defaultRoot = mock.core.engine.children(root)[0]!;
    const defaultShield = mock.core.engine.children(defaultRoot)[1]!;
    const defaultRow = mock.core.engine.children(defaultShield)[0]!;
    const defaultBackBtn = mock.core.engine.children(defaultRow)[0]!;
    interactions.bridge.dispatchNodeClick(defaultBackBtn);
    expect(intents).toEqual([{ kind: 'back' }]);

    appDefaultBack.unmount();
    flushDeferredDisposals();
    assertZeroLeaks(mock);
  });
});

describe('MiniPlayer', () => {
  test('renders phone/wide geometry & controlsEvent button sets, handles restore & control intents', () => {
    const { mock, root } = setupMockCore(390, 844, 2);
    const { texts, boundImages } = installMockTextAndMedia(mock);
    const interactions = createAppInteractions();
    const intents: UiIntent[] = [];
    setTestUiIntentSink((i) => intents.push(i));

    const store = createChromeStore(baseSyncInput({ mini: baseMini() }));
    let miniHandle!: ReturnType<typeof MiniPlayer>;

    const app = mountLimApp(
      (s) => {
        const navShift = createSlot(s, SlotKind.Matrix, mock.core.skia.Matrix.identity());
        miniHandle = MiniPlayer(s, {
          store,
          interactions: interactions.registry,
          navMiniShiftSlot: navShift.handle,
        });
        return miniHandle.node;
      },
      { viewport: 0, root },
    );
    flushAll();

    const outer = mock.core.engine.children(root)[0]!;
    const inner = mock.core.engine.children(outer)[0]!;
    const card = mock.core.engine.children(inner)[0]!;

    // Phone: 308 x 72, radius 36, no outer border overlay, 3 buttons (pause, queue, close) at 44dp.
    const cardStyle = mock.getNodeStyle(card) as TaffyStyleFull;
    expect(cardStyle.size.width).toMatchObject({ value: 308 });
    expect(cardStyle.size.height).toMatchObject({ value: 72 });
    const cardVis = mock.getNodeVisual(card)!;
    expect(cardVis.shape).toMatchObject({ kind: NodeShapeKind.RRect, rx: 36, ry: 36 });
    expect(cardVis.overlay).toBeUndefined();
    expect(boundImages).toContain('cover:bv1');
    expect(texts.some((p) => p.text === '海阔天空')).toBe(true);
    expect(texts.some((p) => p.text === 'Beyond')).toBe(true);

    // Card children: [railBase, railFill, mainClip, mainHit, controlsRow].
    const cardChildren = mock.core.engine.children(card);
    const mainHit = cardChildren[3]!;
    const controlsRow = cardChildren[4]!;
    const phoneButtons = mock.core.engine.children(controlsRow);
    expect(phoneButtons).toHaveLength(3);
    expect((mock.getNodeStyle(phoneButtons[0]!) as TaffyStyleFull).size.width).toMatchObject({
      value: 44,
    });

    // Click main area -> restore player.
    interactions.bridge.dispatchNodeClick(mainHit);
    expect(intents).toEqual([{ kind: 'go', route: 'player' }]);

    // Click pause, queue, close buttons.
    intents.length = 0;
    interactions.bridge.dispatchNodeClick(phoneButtons[0]!);
    interactions.bridge.dispatchNodeClick(phoneButtons[1]!);
    interactions.bridge.dispatchNodeClick(phoneButtons[2]!);
    expect(intents).toEqual([
      { kind: 'run', command: 'player.toggle' },
      { kind: 'run', command: 'player.queue' },
      { kind: 'run', command: 'player.close' },
    ]);

    // Switch to desktop 1280 (fine pointer): 688 x 64, radius 24, 1dp border overlay, 5 buttons at 36dp.
    intents.length = 0;
    store.sync(
      baseSyncInput({
        width: 1280,
        height: 800,
        safeTop: 0,
        safeBottom: 0,
        mini: baseMini({ coarse: false, canNext: false, sleepMode: true, sleepLabel: '15分钟' }),
      }),
    );
    flushAll();

    const wideCardStyle = mock.getNodeStyle(card) as TaffyStyleFull;
    expect(wideCardStyle.size.width).toMatchObject({ value: 688 });
    expect(wideCardStyle.size.height).toMatchObject({ value: 64 });
    expect(mock.getNodeVisual(card)?.shape).toMatchObject({
      kind: NodeShapeKind.RRect,
      rx: 24,
      ry: 24,
    });
    expect(mock.getNodeVisual(card)?.overlay).toHaveLength(1);
    expect(texts.some((p) => p.text === '· 15分钟')).toBe(true);

    const desktopButtons = mock.core.engine.children(controlsRow);
    expect(desktopButtons).toHaveLength(5); // pause, next, history(sleep), queue, close
    expect((mock.getNodeStyle(desktopButtons[0]!) as TaffyStyleFull).size.width).toMatchObject({
      value: 36,
    });

    // Disabled Next button (canNext: false) emits nothing; Sleep button emits player.sleep.
    interactions.bridge.dispatchNodeClick(desktopButtons[1]!);
    interactions.bridge.dispatchNodeClick(desktopButtons[2]!);
    expect(intents).toEqual([{ kind: 'run', command: 'player.sleep' }]);

    app.unmount();
    flushDeferredDisposals();
    assertZeroLeaks(mock);
  });

  test('supports horizontal swipe-to-skip, 160ms rebound, frozen exit snapshot, nav linkage, and reducedMotion', () => {
    const { mock, root } = setupMockCore(390, 844, 2);
    const { texts } = installMockTextAndMedia(mock);
    const interactions = createAppInteractions();
    const intents: UiIntent[] = [];
    setTestUiIntentSink((i) => intents.push(i));

    const store = createChromeStore(baseSyncInput({ mini: baseMini({ coverAsset: '' }) }));
    let navHandle!: ReturnType<typeof NavigationBar>;
    let miniHandle!: ReturnType<typeof MiniPlayer>;

    const app = mountLimApp(
      (s) => {
        navHandle = NavigationBar(s, { store, interactions: interactions.registry });
        miniHandle = MiniPlayer(s, {
          store,
          interactions: interactions.registry,
          navMiniShiftSlot: navHandle.miniShiftSlot,
        });
        return [navHandle.node, miniHandle.node];
      },
      { viewport: 0, root },
    );
    flushAll();

    const miniOuter = mock.core.engine.children(root)[1]!;
    const miniInner = mock.core.engine.children(miniOuter)[0]!;
    const card = mock.core.engine.children(miniInner)[0]!;
    const [, , mainClip, mainHit] = mock.core.engine.children(card);
    const mainSlide = mock.core.engine.children(mainClip!)[0]!;
    const dragSlot = mock.getNodeVisual(mainSlide!)?.transform as SlotHandle<'matrix'>;

    // Inner layer binds navMiniShiftSlot directly.
    expect(mock.getNodeVisual(miniInner)?.transform).toBe(navHandle.miniShiftSlot);

    // 1. Horizontal swipe left >= 48dp clamps visual offset to [-36, 36], emits player.next, and rebounds in 160ms.
    interactions.bridge.dispatchNodeDrag(mainHit!, 120, 30, DragPhase.Down);
    interactions.bridge.dispatchNodeDrag(mainHit!, 10, 30, DragPhase.Move); // dx = -110 -> -110*0.4 = -44 -> clamped -36
    expect((mock.core.engine.getSlot(dragSlot) as Matrix3)[2]).toBeCloseTo(-36, 3);

    interactions.bridge.dispatchNodeDrag(mainHit!, 10, 30, DragPhase.Up);
    expect(intents).toEqual([{ kind: 'run', command: 'player.next' }]);
    expect(miniHandle.active()).toBe(true);
    miniHandle.sample(1000);
    miniHandle.sample(1080);
    const midDragX = (mock.core.engine.getSlot(dragSlot) as Matrix3)[2];
    expect(midDragX).toBeGreaterThan(-36);
    expect(midDragX).toBeLessThan(0);
    expect(miniHandle.sample(1160)).toBe(false);
    expect((mock.core.engine.getSlot(dragSlot) as Matrix3)[2]).toBeCloseTo(0, 4);

    // 2. Horizontal swipe right >= 48dp emits player.prev; short swipe < 48dp emits nothing.
    intents.length = 0;
    interactions.bridge.dispatchNodeDrag(mainHit!, 40, 30, DragPhase.Down);
    interactions.bridge.dispatchNodeDrag(mainHit!, 100, 30, DragPhase.Move); // dx = +60 -> +24
    expect((mock.core.engine.getSlot(dragSlot) as Matrix3)[2]).toBeCloseTo(24, 3);
    interactions.bridge.dispatchNodeDrag(mainHit!, 100, 30, DragPhase.Up);
    expect(intents).toEqual([{ kind: 'run', command: 'player.prev' }]);
    miniHandle.sample(2000);
    miniHandle.sample(2160);

    intents.length = 0;
    interactions.bridge.dispatchNodeDrag(mainHit!, 80, 30, DragPhase.Down);
    interactions.bridge.dispatchNodeDrag(mainHit!, 50, 30, DragPhase.Move); // dx = -30 < 48
    interactions.bridge.dispatchNodeDrag(mainHit!, 50, 30, DragPhase.Up);
    expect(intents).toHaveLength(0);
    miniHandle.sample(3000);
    miniHandle.sample(3160);

    // 3. Dormant mode shows '· 上次队列' and disables swipe offset/skip.
    store.sync(baseSyncInput({ mini: baseMini({ dormant: true }) }));
    flushAll();
    expect(texts.some((p) => p.text === '· 上次队列')).toBe(true);
    interactions.bridge.dispatchNodeDrag(mainHit!, 120, 30, DragPhase.Down);
    interactions.bridge.dispatchNodeDrag(mainHit!, 20, 30, DragPhase.Move);
    expect((mock.core.engine.getSlot(dragSlot) as Matrix3)[2]).toBe(0);
    interactions.bridge.dispatchNodeDrag(mainHit!, 20, 30, DragPhase.Up);
    expect(intents).toHaveLength(0);

    // 4. Exit transition freezes the last snapshot during 160ms fade + 16dp travel and ignores hits.
    store.sync(baseSyncInput({ mini: baseMini({ title: '冻结标题' }) }));
    flushAll();
    store.sync(baseSyncInput({ mini: null }));
    flushAll();

    expect(miniHandle.active()).toBe(true);
    // Card remains mounted with frozen snapshot and ignores clicks during exit!
    expect(mock.core.engine.children(miniInner)).toHaveLength(1);
    expect(mock.getNodeVisual(miniOuter)?.hit).toBe(HitMode.IgnoreSubtree);
    expect(mock.getNodeVisual(miniOuter)?.layer?.opacity).toBeDefined();

    const outerMatrixSlot = mock.getNodeVisual(miniOuter)?.transform as SlotHandle<'matrix'>;
    const outerAlphaSlot = mock.getNodeVisual(miniOuter)?.layer?.opacity as SlotHandle<'scalar'>;
    miniHandle.sample(4000);
    expect(mock.core.engine.getSlot(outerAlphaSlot)).toBeCloseTo(1, 3);
    expect((mock.core.engine.getSlot(outerMatrixSlot) as Matrix3)[5]).toBeCloseTo(0, 3);

    miniHandle.sample(4044); // 44ms of 160ms -> ease ≈ 0.8 -> alpha ≈ 0.2, dy ≈ 12.8
    const midAlpha = mock.core.engine.getSlot(outerAlphaSlot) as number;
    expect(midAlpha).toBeGreaterThan(0.1);
    expect(midAlpha).toBeLessThan(0.35);
    expect((mock.core.engine.getSlot(outerMatrixSlot) as Matrix3)[5]).toBeCloseTo(
      16 * (1 - midAlpha),
      2,
    );

    // Finish exit at 4160ms -> snapshot unmounts cleanly.
    expect(miniHandle.sample(4160)).toBe(false);
    flushAll();
    expect(mock.core.engine.children(miniInner)).toHaveLength(0);

    // 5. reducedMotion enters and exits immediately with zero active animations.
    store.sync(baseSyncInput({ reduced: true, mini: baseMini({ loading: true }) }));
    flushAll();
    expect(miniHandle.active()).toBe(false);
    expect(mock.core.engine.children(miniInner)).toHaveLength(1);

    store.sync(baseSyncInput({ reduced: true, mini: null }));
    flushAll();
    expect(miniHandle.active()).toBe(false);
    expect(mock.core.engine.children(miniInner)).toHaveLength(0);

    // Assert every mounted node was cleaned up cleanly.
    expect(collectAllNodes(mock, root).length).toBeGreaterThan(1);
    app.unmount();
    flushDeferredDisposals();
    assertZeroLeaks(mock);
  });
});
