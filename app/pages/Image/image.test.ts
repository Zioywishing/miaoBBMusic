import { afterEach, describe, expect, test } from 'bun:test';
import { flushAll, mountLimApp, signal, type MountedLimApp } from '@lim/signals-runtime';
import { HitMode, type SlotHandle, type LimCoreGlobal, type NodeHandle } from '@lim/ui-core';
import {
  A11yRole,
  InteractionRegistry,
  resetA11yRegistry,
  type LimA11yGlobal,
  type LimA11yNodeSpec,
  type LimHostIoGlobal,
} from '@lim/signals-widgets';
import { createStrictMockLimCore } from '../../../lim/bindings/js/signals-runtime/tests/mockLimCore';
import type { ImageViewerProjection } from '../../contracts/imageViewer';
import type {
  GallerySurfaceBindSpec,
  GallerySurfaceSlots,
  LimGallerySurfaceGlobal,
} from '../../native/gallerySurface';
import type { GlassBackdropSpec, LimLiquidGlassGlobal } from '../../native/glass';
import { stepMockTweens, type LimMotionGlobal } from '../../native/motion';
import { flushMockMappings } from '../../native/motionMapping';
import type { UiIntent } from '../../native/uiIntents';
import { syncObservedLayouts } from '../../native/layoutMeasure';
import { createChromeStore } from '../../stores/chrome';
import { createImageViewerStore } from '../../stores/imageViewer';
import { createTsOverlayStore } from '../../stores/overlay';
import { createSpaceStore } from '../../stores/space';
import { mountImagePage, type ImagePageAddress } from './view';

interface TestGlobals {
  __lim_core?: LimCoreGlobal | undefined;
  __lim_host_io?: LimHostIoGlobal | undefined;
  __lim_a11y?: LimA11yGlobal | undefined;
  __lim_motion?: LimMotionGlobal | undefined;
  __lim_gallery_surface?: LimGallerySurfaceGlobal | undefined;
  __lim_liquid_glass?: LimLiquidGlassGlobal | undefined;
}

const g = globalThis as unknown as TestGlobals;

interface GalleryBindingRecord {
  readonly id: number;
  readonly node: NodeHandle;
  readonly slideNodes: readonly [NodeHandle, NodeHandle, NodeHandle];
  readonly clipNode: NodeHandle;
  readonly slots: GallerySurfaceSlots;
  spec: GallerySurfaceBindSpec;
}

interface TestHarness {
  readonly mock: ReturnType<typeof createStrictMockLimCore>;
  readonly root: NodeHandle;
  readonly interactions: InteractionRegistry;
  readonly a11yNodes: Map<NodeHandle, LimA11yNodeSpec>;
  readonly activeGalleryBindings: Map<number, GalleryBindingRecord>;
  readonly galleryUpdates: Array<{ readonly id: number; readonly spec: GallerySurfaceBindSpec }>;
  readonly activeClocks: Map<number, boolean>;
  readonly clockCreates: number;
  readonly disposalLog: string[];
  findA11yNodes(predicate: (spec: LimA11yNodeSpec) => boolean): NodeHandle[];
  cleanup(): void;
}

function setupHarness(width = 1024, height = 768): TestHarness {
  const mock = createStrictMockLimCore();
  const disposalLog: string[] = [];

  const origDestroyPicture = mock.core.skia.destroyPicture.bind(mock.core.skia);
  (mock.core.skia as { destroyPicture: typeof mock.core.skia.destroyPicture }).destroyPicture = (
    handle,
  ) => {
    disposalLog.push('destroyPicture');
    origDestroyPicture(handle);
  };
  const origDestroySlot = mock.core.engine.destroySlot.bind(mock.core.engine);
  (mock.core.engine as { destroySlot: typeof mock.core.engine.destroySlot }).destroySlot = (
    handle,
  ) => {
    disposalLog.push('destroySlot');
    origDestroySlot(handle);
  };

  g.__lim_core = mock.core;
  const root = mock.core.engine.createViewport(1, { width, height }, 2);

  const a11yNodes = new Map<NodeHandle, LimA11yNodeSpec>();
  const activeGalleryBindings = new Map<number, GalleryBindingRecord>();
  const galleryUpdates: Array<{ readonly id: number; readonly spec: GallerySurfaceBindSpec }> = [];
  const activeClocks = new Map<number, boolean>();

  let nextGalleryId = 1;
  let nextSpringId = 1;
  let nextElasticId = 1;
  let nextClockId = 1;
  let clockCreates = 0;

  g.__lim_host_io = {
    setNodeCapabilities() {},
    clearNodeCapabilities() {},
  };

  g.__lim_a11y = {
    setNode(node, spec) {
      a11yNodes.set(node, spec);
    },
    removeNode(node) {
      a11yNodes.delete(node);
    },
    setFocus() {},
    setTitle() {},
    announce() {},
    isActive: () => true,
    nodeCount: () => a11yNodes.size,
    setActionHandler() {},
  };

  g.__lim_motion = {
    createSpring(slot, params) {
      const id = nextSpringId++;
      mock.core.engine.setSlot(slot, params.initial ?? 0);
      return id;
    },
    setSpringTarget() {},
    snapSpring() {},
    impulseSpring() {},
    destroySpring() {},
    createLiquidLens: () => 0,
    setLensTarget() {},
    snapLens() {},
    impulseLens() {},
    destroyLiquidLens() {},
    createHero: () => 0,
    setHeroState() {},
    impulseHero() {},
    destroyHero() {},
    createElastic() {
      return nextElasticId++;
    },
    setElasticTarget() {},
    impulseElastic() {},
    snapElastic() {},
    destroyElastic() {},
    createClock() {
      const id = nextClockId++;
      clockCreates++;
      activeClocks.set(id, false);
      return id;
    },
    setClockRunning(id, running) {
      if (activeClocks.has(id)) {
        activeClocks.set(id, running);
      }
    },
    destroyClock(id) {
      activeClocks.delete(id);
    },
    isActive: () => false,
    hasActiveAnimations: () => false,
  };

  g.__lim_gallery_surface = {
    bind(node, slideNodes, clipNode, slots, spec) {
      const id = nextGalleryId++;
      activeGalleryBindings.set(id, { id, node, slideNodes, clipNode, slots, spec });
      return { id };
    },
    update(id, spec) {
      const rec = activeGalleryBindings.get(id);
      if (rec !== undefined) {
        rec.spec = spec;
      }
      galleryUpdates.push({ id, spec });
    },
    unbind(id) {
      disposalLog.push('unbind');
      return activeGalleryBindings.delete(id);
    },
  };

  const interactions = new InteractionRegistry();

  function findA11yNodes(predicate: (spec: LimA11yNodeSpec) => boolean): NodeHandle[] {
    const matches: NodeHandle[] = [];
    for (const [node, spec] of a11yNodes) {
      if (!mock.core.engine.containsNode(node)) continue;
      if (predicate(spec)) matches.push(node);
    }
    return matches;
  }

  function cleanup(): void {
    interactions.clearAll();
    resetA11yRegistry();
    g.__lim_liquid_glass = undefined;
    g.__lim_gallery_surface = undefined;
    g.__lim_motion = undefined;
    g.__lim_a11y = undefined;
    g.__lim_host_io = undefined;
    g.__lim_core = undefined;
  }

  return {
    mock,
    root,
    interactions,
    a11yNodes,
    activeGalleryBindings,
    galleryUpdates,
    activeClocks,
    get clockCreates() {
      return clockCreates;
    },
    disposalLog,
    findA11yNodes,
    cleanup,
  };
}

function makeProjection(overrides: Partial<ImageViewerProjection> = {}): ImageViewerProjection {
  return {
    index: 0,
    count: 3,
    slides: [
      {
        assetKey: 'm:img-0',
        width: 1920,
        height: 1080,
        caption: '第一张图',
        canCopyOriginal: true,
      },
      {
        assetKey: 'm:img-1',
        width: 1200,
        height: 1600,
        caption: '第二张图',
        canCopyOriginal: false,
      },
      { assetKey: 'm:img-2', width: 800, height: 800, caption: '', canCopyOriginal: true },
    ],
    canCopyPost: true,
    originalFailed: false,
    viewerAnchored: true,
    coarse: false,
    ...overrides,
  };
}

function makeAddress(
  proj: ImageViewerProjection,
  overrides: Partial<ImagePageAddress> = {},
): ImagePageAddress {
  return {
    w: 1024,
    h: 768,
    viewportHeight: 768,
    dpr: 2,
    top: 24,
    bottom: 16,
    mini: 0,
    route: 'image',
    params: { index: proj.index },
    settings: null,
    systemDark: true,
    fullscreen: false,
    reduced: true,
    loading: false,
    coarse: proj.coarse,
    failed: false,
    generation: '1',
    snapshot: {
      empty: proj.count === 0,
      hasGrid: false,
      next: false,
      pending: false,
      authenticated: true,
      userId: '1',
      frame: { x: 0, y: 0, width: 1024, height: 768, top: 24, bottom: 16 },
      imageViewerData: proj,
    },
    ...overrides,
  };
}

let activeApp: MountedLimApp | null = null;
let activeHarness: TestHarness | null = null;

afterEach(() => {
  if (activeApp !== null) {
    activeApp.unmount();
    activeApp = null;
  }
  if (activeHarness !== null) {
    activeHarness.cleanup();
    activeHarness = null;
  }
});

// The strict core has no Taffy pass. Supply independent layout samples at the native boundary.
function presentGallery(
  h: TestHarness,
  stage: readonly [number, number, number, number],
  origins: Record<string, readonly [number, number]> = {},
) {
  const e = h.mock.core.engine;
  const spatial = e.withSpatial.bind(e);
  e.withSpatial = (vp, cb) =>
    spatial(vp, (snap) =>
      cb({
        ...snap,
        worldRect(node) {
          const point = origins[h.a11yNodes.get(node)?.label ?? ''];
          if (point) return { x: point[0], y: point[1], width: 44, height: 44 };
          return { x: stage[0], y: stage[1], width: stage[2], height: stage[3] };
        },
      }),
    );
  syncObservedLayouts(1, true);
}

describe('ImageViewerStore bounded stepping & overlay menu assembly', () => {
  test('enforces index bounds on step and populates menu items from slide/post capabilities', () => {
    const intents: UiIntent[] = [];
    const overlay = createTsOverlayStore((i) => intents.push(i));
    const store = createImageViewerStore({
      emitIntent: (i) => intents.push(i),
      overlay,
    });

    store.step(1);
    expect(intents).toEqual([]);
    store.sync(makeProjection({ index: 0, count: 3, canCopyPost: true }));

    // Out-of-bounds step(-1) at index 0 is ignored
    store.step(-1);
    expect(intents).toEqual([]);

    // Valid step(1) emits intent
    store.step(1);
    expect(intents).toEqual([{ kind: 'imageViewerAction', op: 'step', delta: 1 }]);

    // Menu at index 0: copy original + copy post + next (no prev)
    store.openMoreMenu([960, 24, 44, 44]);
    const active0 = overlay.active();
    expect(active0?.kind).toBe('menu');
    if (active0?.kind === 'menu') {
      expect(active0.items.map((x) => x.label)).toEqual([
        '复制原图链接',
        '复制动态链接',
        '下一张图片',
      ]);
    }
    overlay.selectMenu(0);
    expect(intents[intents.length - 1]).toEqual({ kind: 'imageViewerAction', op: 'copyLink' });

    // Menu at index 1 (canCopyOriginal: false): copy post + prev + next
    store.sync(makeProjection({ index: 1, count: 3, canCopyPost: true }));
    store.openMoreMenu([960, 24, 44, 44]);
    const active1 = overlay.active();
    expect(active1?.kind).toBe('menu');
    if (active1?.kind === 'menu') {
      expect(active1.items.map((x) => x.label)).toEqual([
        '复制动态链接',
        '上一张图片',
        '下一张图片',
      ]);
    }
    overlay.selectMenu(0);
    expect(intents[intents.length - 1]).toEqual({ kind: 'imageViewerAction', op: 'copyPostLink' });
  });
});

describe('Image page & ImageViewerPanel native GallerySurface binding and chrome', () => {
  test('binds GallerySurface with HitMode.SelfOnly, updates on slide change, handles controls & disposes cleanly', async () => {
    const harness = setupHarness(1024, 768);
    activeHarness = harness;
    const { TsOverlayHost } = await import('../../layouts/TsOverlayHost');

    const intents: UiIntent[] = [];
    const overlay = createTsOverlayStore((i) => intents.push(i));
    const store = createImageViewerStore({
      emitIntent: (i) => intents.push(i),
      overlay,
    });

    const proj0 = makeProjection({ index: 0, count: 3, coarse: false, originalFailed: false });
    const addr = signal<ImagePageAddress>(makeAddress(proj0));
    const dark = signal(true);
    const reduced = signal(true);

    let mountedSync: ((a: ImagePageAddress) => void) | null = null;
    activeApp = mountLimApp(
      (scope) => {
        const page = mountImagePage(scope, {
          address: addr,
          dark,
          reduced,
          interactions: harness.interactions,
          stores: { imageViewer: store },
        });
        mountedSync = page.sync;
        const overlayHost = TsOverlayHost(scope, {
          store: overlay,
          width: () => addr().w,
          height: () => addr().h,
          safeArea: () => ({ top: 24, right: 0, bottom: 16, left: 0 }),
          coarse: () => addr().coarse === true,
          dark,
          reduced,
          interactions: harness.interactions,
        });
        return [page.node, overlayHost.node];
      },
      { viewport: 1, root: harness.root },
    );
    flushAll();

    expect(harness.activeGalleryBindings.size).toBe(0);
    presentGallery(harness, [0, 76, 1024, 676]);
    // 1. Native GallerySurface bound with 3 image/fade slots + pose/alpha/loaded slots
    expect(harness.activeGalleryBindings.size).toBe(1);
    const binding = Array.from(harness.activeGalleryBindings.values())[0]!;
    expect(binding.spec.index).toBe(0);
    expect(binding.spec.slides.map((s) => s.assetKey)).toEqual(['m:img-0', 'm:img-1', 'm:img-2']);
    expect(binding.slots.imageSlots).toHaveLength(3);
    expect(binding.slots.fadeSlots).toHaveLength(3);

    // Canvas node explicitly uses HitMode.SelfOnly to prevent underlying page click/wheel penetration
    const canvasVisual = harness.mock.getNodeVisual(binding.node);
    expect(canvasVisual?.hit).toBe(HitMode.SelfOnly);

    // 2. Desktop index 0 shows Next arrow (not Prev), clicking emits step(1)
    expect(harness.findA11yNodes((s) => s.label === '上一张')).toHaveLength(0);
    const nextBtns = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '下一张',
    );
    expect(nextBtns).toHaveLength(1);
    expect(harness.interactions.dispatchClick(nextBtns[0]!)).toBeTrue();
    expect(intents).toContainEqual({ kind: 'imageViewerAction', op: 'step', delta: 1 });

    // 3. Advancing to index 1 calls __lim_gallery_surface.update and reveals Prev arrow
    const proj1 = makeProjection({ index: 1, count: 3, coarse: false, originalFailed: true });
    const addr1 = makeAddress(proj1);
    addr(addr1);
    mountedSync!(addr1);
    flushAll();

    expect(harness.galleryUpdates.length).toBeGreaterThanOrEqual(1);
    expect(harness.galleryUpdates[harness.galleryUpdates.length - 1]!.spec.index).toBe(1);
    const prevBtns = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '上一张',
    );
    expect(prevBtns).toHaveLength(1);
    expect(harness.interactions.dispatchClick(prevBtns[0]!)).toBeTrue();
    expect(intents).toContainEqual({ kind: 'imageViewerAction', op: 'step', delta: -1 });

    // 4. originalFailed === true shows retry capsule and clicking emits retryOriginal
    const retryBtns = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '原图加载失败 · 重试',
    );
    expect(retryBtns).toHaveLength(1);
    expect(harness.interactions.dispatchClick(retryBtns[0]!)).toBeTrue();
    expect(intents).toContainEqual({ kind: 'imageViewerAction', op: 'retryOriginal' });

    // 5. More button opens TsOverlayHost menu; Close button emits close
    const moreBtns = harness.findA11yNodes((s) => s.role === A11yRole.Button && s.label === '更多');
    expect(moreBtns).toHaveLength(1);
    expect(harness.interactions.dispatchClick(moreBtns[0]!)).toBeTrue();
    flushAll();
    expect(overlay.activeKind()).toBe('menu');
    overlay.dismiss(true);
    flushAll();

    const closeBtns = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '关闭',
    );
    expect(closeBtns).toHaveLength(1);
    expect(harness.interactions.dispatchClick(closeBtns[0]!)).toBeTrue();
    expect(intents).toContainEqual({ kind: 'imageViewerAction', op: 'close' });

    // 6. Coarse touch pointer hides desktop prev/next arrows
    const coarseProj = makeProjection({ index: 1, count: 3, coarse: true });
    const coarseAddr = makeAddress(coarseProj);
    addr(coarseAddr);
    mountedSync!(coarseAddr);
    flushAll();
    expect(harness.findA11yNodes((s) => s.label === '上一张')).toHaveLength(0);
    expect(harness.findA11yNodes((s) => s.label === '下一张')).toHaveLength(0);

    // 7. Unmount verifies deterministic disposal ordering: unbind -> destroySlot (0 PictureRecorder)
    harness.disposalLog.length = 0;
    activeApp.unmount();
    activeApp = null;

    expect(harness.activeGalleryBindings.size).toBe(0);
    const unbindIdx = harness.disposalLog.indexOf('unbind');
    const firstDestroySlotIdx = harness.disposalLog.indexOf('destroySlot');
    expect(unbindIdx).toBeGreaterThanOrEqual(0);
    expect(firstDestroySlotIdx).toBeGreaterThan(unbindIdx);
    expect(harness.mock.liveNodeCount()).toBe(1);
    expect(harness.mock.livePictureCount()).toBe(0);
    expect(harness.mock.liveReactiveCount()).toBe(0);
    expect(harness.mock.liveEffectCount()).toBe(0);
    expect(harness.mock.core.engine.slotCount()).toBe(0);
  });

  test('transition before mount retains the same surface through reverse exit and input', () => {
    const h = setupHarness(400, 780);
    activeHarness = h;
    const e = h.mock.core.engine;
    const intents: UiIntent[] = [];
    const store = createImageViewerStore({
      emitIntent: (i) => intents.push(i),
      overlay: createTsOverlayStore(() => {}),
    });
    const origin = [60, 80, 56, 84] as const;
    store.transition(true, origin, true);
    activeApp = mountLimApp(
      (scope) =>
        mountImagePage(scope, {
          address: signal(makeAddress(makeProjection(), { w: 400, h: 780, reduced: false })),
          dark: () => true,
          reduced: () => false,
          interactions: h.interactions,
          stores: { imageViewer: store },
        }).node,
      { viewport: 1, root: h.root },
    );
    flushAll();
    presentGallery(h, [0, 64, 400, 700]);
    const { slots } = Array.from(h.activeGalleryBindings.values())[0]!;
    expect(e.getSlot(slots.alphaSlot)).toBe(0);
    expect(e.getSlot(slots.clipSlot)).toEqual(origin);
    const sample = (seconds: number) => {
      stepMockTweens(seconds);
      flushMockMappings();
    };
    sample(0.05);
    const shown = e.getSlot(slots.alphaSlot);
    expect(shown).toBeGreaterThan(0);
    expect(shown).toBeLessThan(1);
    store.transition(false, origin, true);
    flushAll();
    expect(e.getSlot(slots.alphaSlot)).toBe(shown);
    sample(0.02);
    expect(e.getSlot(slots.alphaSlot)).toBeLessThan(shown);
    store.transition(true, origin, true);
    flushAll();
    sample(0.32);
    const updates = h.galleryUpdates.length;
    store.gesture('down', 280, 400, 0, 1, 500, false);
    flushAll();
    store.gesture('drag', 260, 400, 0, 1, 520, false);
    flushAll();
    e.setSlot(slots.inputSlot, [90, 400, 0, 0]);
    flushMockMappings();
    expect(e.getSlot(slots.poseSlot)).toEqual([1, 0, 0, -190]);
    store.gesture('up', 90, 400, 0, 0, 600, false);
    flushAll();
    expect(intents).toEqual([{ kind: 'imageViewerAction', op: 'step', delta: 1 }]);
    store.transition(false, origin, true);
    flushAll();
    sample(0.32);
    expect(h.galleryUpdates.length).toBe(updates);
    expect(e.getSlot(slots.alphaSlot)).toBe(0);
    expect(e.getSlot(slots.clipSlot)).toEqual(origin);
    expect(h.activeGalleryBindings.size).toBe(1);
    activeApp.unmount();
    activeApp = null;
    expect(h.activeGalleryBindings.size).toBe(0);
    expect(e.slotCount()).toBe(0);
  });

  test('w4fix_a04: surfaces LoadFailure banner with RetryState and emits retry intent', () => {
    const harness = setupHarness(1024, 768);
    activeHarness = harness;

    const intents: UiIntent[] = [];
    const overlay = createTsOverlayStore((i) => intents.push(i));
    const store = createImageViewerStore({
      emitIntent: (i) => intents.push(i),
      overlay,
    });

    const addr = signal<ImagePageAddress>({
      ...makeAddress(makeProjection()),
      loadFailure: { phase: 'initial', message: '图片路由加载失败', retryable: true },
    });

    activeApp = mountLimApp(
      (scope) =>
        mountImagePage(scope, {
          address: addr,
          dark: signal(true),
          reduced: signal(true),
          interactions: harness.interactions,
          stores: { imageViewer: store },
        }).node,
      { viewport: 1, root: harness.root },
    );
    flushAll();

    const retryBtns = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '重试',
    );
    expect(retryBtns).toHaveLength(1);
    intents.length = 0;
    expect(harness.interactions.dispatchClick(retryBtns[0]!)).toBeTrue();
    expect(intents).toContainEqual({ kind: 'retry', phase: 'initial' });

    activeApp.unmount();
    activeApp = null;
    expect(harness.activeGalleryBindings.size).toBe(0);
    expect(harness.mock.core.engine.slotCount()).toBe(0);
  });

  test('renders missing-image fallback when count is 0 while keeping close control usable', () => {
    const harness = setupHarness(412, 860);
    activeHarness = harness;

    const intents: UiIntent[] = [];
    const overlay = createTsOverlayStore((i) => intents.push(i));
    const store = createImageViewerStore({
      emitIntent: (i) => intents.push(i),
      overlay,
    });

    const emptyProj = makeProjection({ count: 0, slides: [], canCopyPost: false, coarse: true });
    const addr = signal<ImagePageAddress>(makeAddress(emptyProj));

    activeApp = mountLimApp(
      (scope) =>
        mountImagePage(scope, {
          address: addr,
          dark: signal(true),
          reduced: signal(true),
          interactions: harness.interactions,
          stores: { imageViewer: store },
        }).node,
      { viewport: 1, root: harness.root },
    );
    flushAll();

    expect(harness.findA11yNodes((s) => s.label === '图片不可用')).toHaveLength(1);
    expect(harness.findA11yNodes((s) => s.label === '更多')).toHaveLength(0);
    const closeBtns = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '关闭',
    );
    expect(closeBtns).toHaveLength(1);
    expect(harness.interactions.dispatchClick(closeBtns[0]!)).toBeTrue();
    expect(intents).toContainEqual({ kind: 'imageViewerAction', op: 'close' });

    activeApp.unmount();
    activeApp = null;
    expect(harness.activeGalleryBindings.size).toBe(0);
    expect(harness.mock.liveNodeCount()).toBe(1);
    expect(harness.mock.core.engine.slotCount()).toBe(0);
  });

  test('gallery follows measured stage changes without replaying equal geometry', () => {
    const harness = setupHarness(900, 600);
    activeHarness = harness;
    const engine = harness.mock.core.engine;
    const spatial = engine.withSpatial.bind(engine);
    let rect = { x: 23.5, y: 90, width: 815, height: 461 };
    let scale = 0.96;
    engine.withSpatial = (vp, cb) =>
      spatial(vp, (snap) =>
        cb({
          ...snap,
          worldRect: () => ({
            x: 18 + rect.x * scale,
            y: 12 + rect.y * scale,
            width: rect.width * scale,
            height: rect.height * scale,
          }),
          mapRect(from, to, box) {
            const world = snap.mapRect(from, to, box);
            expect(from).toBeNull();
            expect(to).toBe(harness.findA11yNodes((s) => s.label === '图片查看器')[0]!);
            return {
              x: (world.x - 18) / scale,
              y: (world.y - 12) / scale,
              width: world.width / scale,
              height: world.height / scale,
            };
          },
        }),
      );
    const store = createImageViewerStore({
      emitIntent: () => {},
      overlay: createTsOverlayStore(() => {}),
    });
    activeApp = mountLimApp(
      (scope) =>
        mountImagePage(scope, {
          address: signal(makeAddress(makeProjection(), { w: 900, h: 600 })),
          dark: signal(false),
          reduced: signal(true),
          interactions: harness.interactions,
          stores: { imageViewer: store },
        }).node,
      { viewport: 1, root: harness.root },
    );
    flushAll();
    syncObservedLayouts(1, true);
    const binding = [...harness.activeGalleryBindings.values()][0]!;
    [23.5, 90, 815, 461].forEach((v, i) => expect(binding.spec.stageRect[i]).toBeCloseTo(v, 5));
    const updates = harness.galleryUpdates.length;
    scale = 1;
    syncObservedLayouts(1, true);
    expect(harness.galleryUpdates.length).toBe(updates);
    rect = { ...rect, y: 104, height: 447 };
    syncObservedLayouts(1, true);
    syncObservedLayouts(1, true);
    expect(binding.spec.stageRect).toEqual([23.5, 104, 815, 447]);
    expect(harness.galleryUpdates).toHaveLength(updates + 1);
    expect(harness.activeGalleryBindings.size).toBe(1);
  });

  test('stage2d: ImageViewerPanel uses unified liquid GlassSurface with dpr, keeps alphaSlot on backdrop-only underlay (never parent of slides), and applies 4-side safe area', () => {
    const harness = setupHarness(1024, 768);
    activeHarness = harness;

    const deviceBinds: GlassBackdropSpec[] = [];
    const balancedBinds: GlassBackdropSpec[] = [];
    let nextEffectsId = 1;
    g.__lim_liquid_glass = {
      GLASS_SHADOW_PAD: 24,
      compileEffects() {
        return nextEffectsId++;
      },
      destroyEffects() {},
      bindDeviceBackdrop(_effectsId, spec) {
        deviceBinds.push(spec);
        return harness.mock.core.skia.bindBackdropFilter({
          kind: 'blur',
          sigmaX: 4,
          sigmaY: 4,
          tileMode: 'Clamp',
        });
      },
      bindBackdrop(_effectsId, spec) {
        balancedBinds.push(spec);
        return harness.mock.core.skia.bindBackdropFilter({
          kind: 'blur',
          sigmaX: 4,
          sigmaY: 4,
          tileMode: 'Clamp',
        });
      },
      bindShadow() {
        return {} as never;
      },
    };

    const intents: UiIntent[] = [];
    const overlay = createTsOverlayStore((i) => intents.push(i));
    const store = createImageViewerStore({
      emitIntent: (i) => intents.push(i),
      overlay,
    });

    const proj = makeProjection({ index: 1, count: 3, coarse: false });
    const addr = signal<ImagePageAddress>(
      makeAddress(proj, {
        w: 1024,
        h: 768,
        dpr: 2.5,
        safeInsets: { top: 28, right: 44, bottom: 24, left: 48 },
        chrome: { glassMode: 'liquid', gpu: true },
      }),
    );

    let mountedSync: ((a: ImagePageAddress) => void) | null = null;
    activeApp = mountLimApp(
      (scope) => {
        const page = mountImagePage(scope, {
          address: addr,
          dark: signal(true),
          reduced: signal(true),
          interactions: harness.interactions,
          stores: { imageViewer: store },
        });
        mountedSync = page.sync;
        return page.node;
      },
      { viewport: 1, root: harness.root },
    );
    flushAll();

    presentGallery(harness, [48, 80, 932, 664]);
    // Only the four icon controls use glass. The counter retains a plain-text hit area.
    expect(deviceBinds.length).toBe(4);
    for (const spec of deviceBinds) {
      expect(spec.tier).toBe('ultra');
      expect(spec.dpr).toBe(2.5);
    }

    // 2. alphaSlot opacity is ONLY on the dedicated dark backdrop underlay node, NEVER on canvasNode wrapping slides
    const binding = Array.from(harness.activeGalleryBindings.values())[0]!;
    const canvasVisual = harness.mock.getNodeVisual(binding.node);
    expect(canvasVisual?.hit).toBe(HitMode.SelfOnly);
    expect(canvasVisual?.layer?.opacity).toBeUndefined();

    const canvasChildren = harness.mock.core.engine.children(binding.node);
    expect(canvasChildren.length).toBeGreaterThanOrEqual(4);
    const backdropNode = canvasChildren[0]!;
    expect(binding.slideNodes).not.toContain(backdropNode);
    expect(backdropNode).not.toBe(binding.clipNode);
    const backdropVisual = harness.mock.getNodeVisual(backdropNode);
    expect(backdropVisual?.hit).toBe(HitMode.IgnoreSubtree);
    expect(backdropVisual?.layer?.opacity).toBe(binding.slots.alphaSlot);
    expect(backdropVisual?.content?.length).toBe(1);
    for (const slideNode of binding.slideNodes) {
      expect(harness.mock.getNodeVisual(slideNode)?.layer?.opacity).toBeUndefined();
    }

    // 3. 4-side safe area applied to stageRect and exact 0.4.0 chrome positions:
    // toolbarBottom = max(14, 28) + 44 + 8 = 80; stageRect = [48, 80, 1024 - 48 - 44 = 932, 768 - 80 - 24 = 664]
    expect(binding.spec.stageRect).toEqual([48, 80, 932, 664]);

    const findParent = (target: NodeHandle): NodeHandle | null => {
      const visit = (node: NodeHandle): NodeHandle | null => {
        for (const child of harness.mock.core.engine.children(node)) {
          if (child === target) return node;
          const found = visit(child);
          if (found !== null) return found;
        }
        return null;
      };
      return visit(harness.root);
    };

    const t = harness.mock.core.taffy;
    const control = (label: string) =>
      harness.findA11yNodes((s) => s.role === A11yRole.Button && s.label === label)[0]!;
    const counter = harness.findA11yNodes(
      (s) => s.role === A11yRole.Label && s.label === '2 / 3',
    )[0]!;
    const close = control('关闭'),
      more = control('更多'),
      prev = control('上一张'),
      next = control('下一张');
    const top = findParent(counter)!;
    expect(findParent(close)).toBe(top);
    expect(findParent(more)).toBe(top);
    const topChildren = harness.mock.core.engine.children(top);
    expect(topChildren.indexOf(counter)).toBeLessThan(topChildren.indexOf(more));
    expect(topChildren.indexOf(more)).toBeLessThan(topChildren.indexOf(close));
    expect(harness.mock.getNodeStyle(counter)?.minSize?.width).toEqual(t.Dimension.length(44));
    expect(harness.mock.getNodeVisual(counter)?.underlay).toBeUndefined();
    const stage = findParent(findParent(prev)!)!;
    expect(findParent(findParent(next)!)).toBe(stage);
    const sides = harness.mock.core.engine.children(stage);
    expect(sides[0]).toBe(findParent(prev)!);
    expect(sides[2]).toBe(findParent(next)!);
    for (const row of [stage, top]) {
      expect(harness.mock.getNodeStyle(row)).toMatchObject({
        flexDirection: t.FlexDirection.Row,
        alignItems: t.AlignItems.Center,
        padding: { left: t.LengthPercentage.length(16), right: t.LengthPercentage.length(16) },
      });
    }
    for (const button of [close, more, prev, next]) {
      expect(harness.mock.getNodeStyle(button)?.position).not.toBe(t.Position.Absolute);
      expect(harness.mock.getNodeStyle(button)?.size).toEqual({
        width: t.Dimension.length(44),
        height: t.Dimension.length(44),
      });
    }
    const chrome = findParent(stage)!;
    expect(findParent(top)).toBe(chrome);
    expect(harness.mock.getNodeStyle(chrome)).toMatchObject({
      padding: {
        left: t.LengthPercentage.length(48),
        right: t.LengthPercentage.length(44),
        top: t.LengthPercentage.length(28),
        bottom: t.LengthPercentage.length(24),
      },
      gap: { height: t.LengthPercentage.length(8) },
    });
    expect(harness.mock.getNodeVisual(chrome)?.layer?.opacity).toBe(binding.slots.alphaSlot);

    // 4. Switching chrome.glassMode to liquidPerformance rebinds via balanced bindBackdrop
    const perfAddr = makeAddress(proj, {
      w: 1024,
      h: 768,
      dpr: 2.5,
      safeInsets: { top: 28, right: 44, bottom: 24, left: 48 },
      chrome: { glassMode: 'liquidPerformance', gpu: true },
    });
    addr(perfAddr);
    mountedSync!(perfAddr);
    flushAll();
    expect(balancedBinds.length).toBe(4);
    for (const spec of balancedBinds) {
      expect(spec.tier).toBe('balanced');
      expect(spec.dpr).toBe(2.5);
    }

    activeApp.unmount();
    activeApp = null;
    expect(harness.activeGalleryBindings.size).toBe(0);
    expect(harness.mock.liveNodeCount()).toBe(1);
    expect(harness.mock.core.engine.slotCount()).toBe(0);
  });

  test('stage2d: RouteSheets threads chromeStore dpr, glassMode, and 4-side safeArea into ImageViewerPanel', async () => {
    const harness = setupHarness(1000, 600);
    activeHarness = harness;
    const { RouteSheets } = await import('../../layouts/RouteSheets');

    const deviceBinds: GlassBackdropSpec[] = [];
    let nextEffectsId = 1;
    g.__lim_liquid_glass = {
      GLASS_SHADOW_PAD: 24,
      compileEffects() {
        return nextEffectsId++;
      },
      destroyEffects() {},
      bindDeviceBackdrop(_effectsId, spec) {
        deviceBinds.push(spec);
        return harness.mock.core.skia.bindBackdropFilter({
          kind: 'blur',
          sigmaX: 4,
          sigmaY: 4,
          tileMode: 'Clamp',
        });
      },
      bindBackdrop() {
        return harness.mock.core.skia.bindBackdropFilter({
          kind: 'blur',
          sigmaX: 4,
          sigmaY: 4,
          tileMode: 'Clamp',
        });
      },
      bindShadow() {
        return {} as never;
      },
    };

    const overlay = createTsOverlayStore(() => {});
    const chrome = createChromeStore();
    chrome.sync({
      width: 1000,
      height: 600,
      dpr: 3,
      safeTop: 20,
      safeRight: 36,
      safeBottom: 22,
      safeLeft: 40,
      dark: true,
      reduced: true,
      gpu: true,
      glassMode: 'liquid',
      route: 'home',
      fromRoute: null,
      fullscreen: false,
      unread: 0,
      pageScrollable: false,
      mini: null,
      nowMs: 0,
    });
    const imageViewer = createImageViewerStore({ emitIntent: () => {}, overlay });
    const space = createSpaceStore({
      emitIntent: () => {},
      overlay,
      queueVisible: () => false,
    });

    let sheets!: ReturnType<typeof RouteSheets>;
    activeApp = mountLimApp(
      (scope) => {
        sheets = RouteSheets(scope, {
          dark: signal(true),
          reduced: signal(true),
          safeArea: chrome.safeInsets,
          interactions: harness.interactions,
          stores: { chrome, space, imageViewer },
        });
        return sheets.node;
      },
      { viewport: 1, root: harness.root },
    );

    const proj = makeProjection({ index: 1, count: 3, coarse: false });
    sheets.present(
      1000,
      600,
      false,
      [
        {
          id: 'lb-1',
          widget: 'lightbox',
          own: true,
          phase: 'current',
          imageViewerData: proj,
        },
      ],
      0,
      true,
      true,
    );
    flushAll();

    expect(deviceBinds.length).toBe(4);
    presentGallery(harness, [40, 72, 924, 506]);
    expect(deviceBinds[0]!.dpr).toBe(3);
    const binding = Array.from(harness.activeGalleryBindings.values())[0]!;
    // toolbarBottom = max(14, 20) + 44 + 8 = 72; stageRect = [40, 72, 1000 - 40 - 36 = 924, 600 - 72 - 22 = 506]
    expect(binding.spec.stageRect).toEqual([40, 72, 924, 506]);

    activeApp.unmount();
    activeApp = null;
    expect(harness.activeGalleryBindings.size).toBe(0);
    expect(harness.mock.liveNodeCount()).toBe(1);
    expect(harness.mock.core.engine.slotCount()).toBe(0);
  });

  test('w6_c1_04_c1_10: passes exact viewportOrigin at dpr=2.25, drives native loader clock, renders plain-text retry, and opens menu on coarse counter tap', () => {
    const harness = setupHarness(1000, 700);
    activeHarness = harness;

    const originSlots: SlotHandle<'vec4'>[] = [];
    let nextEffectsId = 1;
    g.__lim_liquid_glass = {
      GLASS_SHADOW_PAD: 24,
      compileEffects() {
        return nextEffectsId++;
      },
      destroyEffects() {},
      bindDeviceBackdrop(_effectsId, _spec, slots) {
        originSlots.push(slots.viewportMeta);
        return harness.mock.core.skia.bindBackdropFilter({
          kind: 'blur',
          sigmaX: 4,
          sigmaY: 4,
          tileMode: 'Clamp',
        });
      },
      bindBackdrop() {
        return harness.mock.core.skia.bindBackdropFilter({
          kind: 'blur',
          sigmaX: 4,
          sigmaY: 4,
          tileMode: 'Clamp',
        });
      },
      bindShadow() {
        return {} as never;
      },
    };

    const intents: UiIntent[] = [];
    const overlay = createTsOverlayStore((i) => intents.push(i));
    const store = createImageViewerStore({
      emitIntent: (i) => intents.push(i),
      overlay,
    });

    const reduced = signal(false);
    const proj = makeProjection({ index: 1, count: 3, coarse: false, originalFailed: false });
    const addr = signal<ImagePageAddress>(
      makeAddress(proj, {
        w: 1000,
        h: 700,
        dpr: 2.25,
        reduced: false,
        safeInsets: { top: 20, right: 12, bottom: 18, left: 10 },
        chrome: { glassMode: 'liquid', gpu: true },
      }),
    );

    let mountedSync: ((a: ImagePageAddress) => void) | null = null;
    activeApp = mountLimApp(
      (scope) => {
        const page = mountImagePage(scope, {
          address: addr,
          dark: signal(true),
          reduced,
          interactions: harness.interactions,
          stores: { imageViewer: store },
        });
        mountedSync = page.sync;
        return page.node;
      },
      { viewport: 1, root: harness.root },
    );
    flushAll();

    const points = {
      关闭: [928, 20],
      更多: [876, 20],
      上一张: [26, 355],
      下一张: [928, 355],
    } as const;
    presentGallery(harness, [10, 72, 978, 610], points);
    const boundOrigins = originSlots.map((slot) =>
      harness.mock.core.engine.getSlot(slot).slice(0, 2),
    );
    expect(boundOrigins).toHaveLength(4);
    for (const point of Object.values(points)) expect(boundOrigins).toContainEqual([...point]);

    // 2. Native loading spinner clock is running when !reduced && !originalFailed
    expect(harness.clockCreates).toBe(1);
    expect(Array.from(harness.activeClocks.values())).toEqual([true]);

    // Enabling reducedMotion stops the clock immediately
    reduced(true);
    flushAll();
    expect(Array.from(harness.activeClocks.values())).toEqual([false]);
    reduced(false);
    flushAll();
    expect(Array.from(harness.activeClocks.values())).toEqual([true]);

    // 3. Coarse touch mode makes top-left `2 / 3` counter tappable to open slide/action menu,
    // and originalFailed renders a clean plain-text retry button (no heavy underlay box/icon) + stops clock
    const coarseFailedAddr = makeAddress(
      makeProjection({ index: 1, count: 3, coarse: true, originalFailed: true }),
      {
        w: 1000,
        h: 700,
        dpr: 2.25,
        reduced: false,
        safeInsets: { top: 20, right: 12, bottom: 18, left: 10 },
        chrome: { glassMode: 'liquid', gpu: true },
      },
    );
    addr(coarseFailedAddr);
    mountedSync!(coarseFailedAddr);
    flushAll();

    expect(Array.from(harness.activeClocks.values())).toEqual([false]);

    const coarseCounterBtn = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '2 / 3',
    )[0]!;
    expect(coarseCounterBtn).toBeDefined();
    expect(harness.interactions.dispatchClick(coarseCounterBtn)).toBeTrue();
    flushAll();
    expect(overlay.activeKind()).toBe('menu');
    overlay.dismiss(true);

    const retryBtn = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '原图加载失败 · 重试',
    )[0]!;
    expect(retryBtn).toBeDefined();
    // Clean plain-text retry button: zero heavy card/pill underlay and single Text child (no Icon)
    expect(harness.mock.getNodeVisual(retryBtn)?.underlay).toBeUndefined();
    expect(harness.mock.core.engine.children(retryBtn)).toHaveLength(1);

    activeApp.unmount();
    activeApp = null;
    expect(harness.activeClocks.size).toBe(0);
    expect(harness.activeGalleryBindings.size).toBe(0);
    expect(harness.mock.liveNodeCount()).toBe(1);
    expect(harness.mock.core.engine.slotCount()).toBe(0);
  });
});
