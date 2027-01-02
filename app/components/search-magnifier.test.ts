import { bindGlassFallback } from '../domain/glass';
import { afterEach, describe, expect, test } from 'bun:test';
import {
  ClipScope,
  DrawOpKind,
  HitMode,
  NodeShapeKind,
  SlotKind,
  type LimCoreGlobal,
  type ReactiveImageFilterHandle,
  type RuntimeEffectHandle,
} from '@lim/ui-core';
import {
  createScope,
  createSlot,
  fixed,
  flushAll,
  flushDeferredDisposals,
  mountLimApp,
  signal,
} from '@lim/signals-runtime';
import { createStrictMockLimCore } from '../../lim/bindings/js/signals-runtime/tests/mockLimCore';
import {
  GLASS_BLUR_SOFTWARE_AREA_MAX_PX,
  computeGlassAreaPx,
  resolveGlassModeForArea,
  type WindowChromeConfig,
} from '../contracts/window';
import type { GlassBackdropSlots, GlassBackdropSpec, LimLiquidGlassGlobal } from '../native/glass';
import { createChromeStore } from '../stores/chrome';
import { color4f } from '../theme/tokens';
import {
  GLASS_FALLBACK_BLUR_NOTICE,
  GLASS_FALLBACK_TINT_NOTICE,
  GlassSurface,
  type GlassFallbackKind,
} from './GlassSurface';
import {
  SEARCH_MAGNIFIER_BAR_SIZE,
  SEARCH_MAGNIFIER_DARK_INK,
  SEARCH_MAGNIFIER_LIGHT_INK,
  SEARCH_MAGNIFIER_NAV_SIZE,
  SEARCH_MAGNIFIER_SVG,
  SEARCH_MAGNIFIER_TONE_SKSL,
  SearchMagnifier,
} from './SearchMagnifier';

interface TestGlobals {
  __lim_core?: LimCoreGlobal | undefined;
  __lim_liquid_glass?: LimLiquidGlassGlobal | undefined;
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

function installMockLiquidGlass(mock: ReturnType<typeof createStrictMockLimCore>) {
  let liveEffects = 0;
  let nextEffId = 1;
  const boundSpecs: Array<{ kind: 'device' | 'logical'; spec: GlassBackdropSpec }> = [];
  const effByFilter = new Map<ReactiveImageFilterHandle, RuntimeEffectHandle>();
  const origDestroy = mock.core.skia.destroyReactive.bind(mock.core.skia);
  mock.core.skia.destroyReactive = (h) => {
    origDestroy(h);
    const eff = effByFilter.get(h as ReactiveImageFilterHandle);
    if (eff) {
      effByFilter.delete(h as ReactiveImageFilterHandle);
      mock.core.skia.destroyRuntimeEffect(eff);
    }
  };

  const bind = (
    kind: 'device' | 'logical',
    spec: GlassBackdropSpec,
    slots: GlassBackdropSlots,
  ): ReactiveImageFilterHandle => {
    boundSpecs.push({ kind, spec });
    const eff = mock.core.skia.compileRuntimeShader('half4 main(float2 p) { return half4(1); }');
    const filter = mock.core.skia.bindBackdropFilter({
      kind: 'runtimeShader',
      effect: eff,
      sampleRadius: 4,
      childShaderName: 'u_bg',
      uniforms: {
        u_viewport: slots.viewportMeta,
        u_track: slots.trackGeom,
        u_optics_a: slots.opticsA,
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
    },
    bindBackdrop(_id, spec, slots) {
      return bind('logical', spec, slots);
    },
    bindDeviceBackdrop(_id, spec, slots) {
      return bind('device', spec, slots);
    },
    bindShadow() {
      throw new Error('unused');
    },
  };

  return { boundSpecs, liveEffects: () => liveEffects };
}

afterEach(() => {
  g.__lim_liquid_glass = undefined;
  g.__lim_core = undefined;
});

describe('SearchMagnifier (P1-02)', () => {
  test('renders exact 0.4.0 SVG path in fixed-tone mode with zero Picture recordings and zero leaks', () => {
    const { mock, root } = setupMockCore();
    let recordPictureCount = 0;
    mock.setOnRecordPictureHook(() => {
      recordPictureCount++;
    });

    expect(SEARCH_MAGNIFIER_NAV_SIZE).toBe(25);
    expect(SEARCH_MAGNIFIER_BAR_SIZE).toBe(20);
    expect(SEARCH_MAGNIFIER_SVG).toContain('M15.89 15.89 L21.52 21.52');

    const shadowSig = signal(true);
    const app = mountLimApp(
      (s) =>
        SearchMagnifier(s, {
          size: fixed(SEARCH_MAGNIFIER_NAV_SIZE),
          color: fixed(SEARCH_MAGNIFIER_DARK_INK),
          shadow: shadowSig,
        }),
      { viewport: 0, root },
    );
    flushAll();

    expect(recordPictureCount).toBe(0);
    expect(mock.liveEffectCount()).toBe(0);
    expect(mock.livePictureCount()).toBe(0);

    const iconNode = mock.core.engine.children(root)[0]!;
    const vis = mock.getNodeVisual(iconNode)!;
    expect(vis.hit).toBe(HitMode.IgnoreSubtree);
    expect(vis.content).toHaveLength(2); // shadow + main path
    const mainOp = vis.content![1]!;
    expect(mainOp.op).toBe(DrawOpKind.Shape);
    if (mainOp.op === DrawOpKind.Shape) {
      expect(mainOp.geometry).toMatchObject({
        kind: NodeShapeKind.Path,
        svg: SEARCH_MAGNIFIER_SVG,
      });
    }

    shadowSig(false);
    flushAll();
    expect(mock.getNodeVisual(iconNode)?.content).toHaveLength(1);
    expect(recordPictureCount).toBe(0);

    app.unmount();
    flushDeferredDisposals();
    assertZeroLeaks(mock);
  });

  test('renders dual-tone 120Hz slot crossfade with scaleSlot, zero SaveLayers, zero Picture recordings, and zero leaks', () => {
    const { mock, root } = setupMockCore();
    let recordPictureCount = 0;
    mock.setOnRecordPictureHook(() => {
      recordPictureCount++;
    });

    expect(SEARCH_MAGNIFIER_TONE_SKSL).toContain('mix(u_from, u_to, t)');

    const parentScope = createScope();
    const toneSlot = createSlot(parentScope, SlotKind.Scalar, 0.5);
    const scaleSlot = createSlot(
      parentScope,
      SlotKind.Matrix,
      [1.25, 0, -2.5, 0, 1.25, -2.5, 0, 0, 1],
    );
    const sizeSig = signal<number>(SEARCH_MAGNIFIER_BAR_SIZE);

    const app = mountLimApp(
      (s) =>
        SearchMagnifier(s, {
          size: sizeSig,
          fromColor: fixed(SEARCH_MAGNIFIER_DARK_INK),
          toColor: fixed(SEARCH_MAGNIFIER_LIGHT_INK),
          fromShadow: fixed(true),
          toShadow: fixed(false),
          toneAlphaSlot: toneSlot.handle,
          scaleSlot: scaleSlot.handle,
        }),
      { viewport: 0, root },
    );
    flushAll();

    const iconNode = mock.core.engine.children(root)[0]!;
    const vis = mock.getNodeVisual(iconNode)!;
    expect(vis.layer).toBeUndefined(); // single-pass shader paint, zero SaveLayer alpha drop!
    expect(vis.transform).toBe(scaleSlot.handle);
    expect(vis.content).toHaveLength(2); // shadow + main shader paint
    expect(recordPictureCount).toBe(0);
    expect(mock.liveEffectCount()).toBe(1);
    expect(mock.liveReactiveCount()).toBe(2);

    // Updating slot values at 120Hz triggers zero Picture recordings & zero shader recompiles.
    toneSlot.set(0.0);
    toneSlot.set(1.0);
    scaleSlot.set([1, 0, 0, 0, 1, 0, 0, 0, 1]);
    expect(recordPictureCount).toBe(0);
    expect(mock.liveEffectCount()).toBe(1);

    // Reactive size change retires old paints via deferDisposeReactive with zero leaks.
    sizeSig(SEARCH_MAGNIFIER_NAV_SIZE);
    flushAll();
    flushDeferredDisposals();
    expect(mock.liveReactiveCount()).toBe(2);

    app.unmount();
    flushDeferredDisposals();
    expect(mock.liveEffectCount()).toBe(0);
    expect(mock.liveReactiveCount()).toBe(0);
    parentScope.dispose();
    assertZeroLeaks(mock);
  });
});

describe('GlassSurface P1-01 / P1-09 alignment', () => {
  test('a 2dp inset rim and tone shader stay on one plate above a slot-faded blur', () => {
    const { mock, root } = setupMockCore();
    const owner = createScope();
    const translate = createSlot(owner, SlotKind.Matrix, mock.core.skia.Matrix.identity());
    const rect = createSlot(owner, SlotKind.Vec4, [0, 0, 200, 48]);
    const blur = createSlot(owner, SlotKind.Scalar, 1);
    const tone = createSlot(owner, SlotKind.Scalar, 0);
    const enabled = signal(true);
    const app = mountLimApp(
      (scope) =>
        GlassSurface(scope, {
          mode: fixed('tint'),
          width: fixed(200),
          height: fixed(48),
          radius: fixed(24),
          light: fixed(false),
          shadow: fixed(false),
          dynamic: {
            rimPlacement: 'inset',
            rimWidthDp: 2,
            uniformOwner: 'self',
            groupOpacitySlot: null,
            translationSlot: translate.handle,
            shapeRectSlot: rect.handle,
            envelopeWidth: fixed(200),
            envelopeHeight: fixed(48),
            toneAlphaSlot: tone.handle,
            blurToTint: { enabled, blurOpacity: blur.handle },
          },
        }),
      { viewport: 0, root },
    );
    flushAll();
    const children = mock.core.engine.children(mock.core.engine.children(root)[0]!);
    expect(children).toHaveLength(2);
    const [clip, plate] = children;
    const sample = mock.core.engine.children(clip!)[0]!;
    expect(mock.getNodeVisual(clip!)?.shape).toEqual(mock.getNodeVisual(plate!)?.shape);
    expect(mock.getNodeVisual(clip!)?.transform).toBe(translate.handle);
    expect(mock.getNodeVisual(sample)?.layer?.opacity).toBe(blur.handle);
    expect(mock.getNodeVisual(sample)?.layer?.backdrop).toBeDefined();
    expect(mock.getNodeVisual(sample)?.content).toBeUndefined();
    expect(mock.getNodeVisual(plate!)?.content).toHaveLength(2);
    expect(mock.getNodeVisual(plate!)?.content?.[1]).toMatchObject({
      geometry: { kind: NodeShapeKind.SlotRRect, rect: rect.handle, inset: 0.5 },
      paint: { __limBrand: 'ReactivePaintHandle' },
    });
    mock.setVisualCalls.clear();
    tone.set(0.4);
    blur.set(0.6);
    flushAll();
    expect(mock.setVisualCalls.size).toBe(0);
    enabled(false);
    flushAll();
    expect(mock.getNodeVisual(sample)?.layer).toBeUndefined();
    enabled(true);
    flushAll();
    expect(mock.getNodeVisual(sample)?.layer?.backdrop).toBeDefined();
    app.unmount();
    flushDeferredDisposals();
    owner.dispose();
    assertZeroLeaks(mock);
  });

  test('external uniform ownership survives reactive origin changes without a tone slot', () => {
    const { mock, root } = setupMockCore();
    const glass = installMockLiquidGlass(mock);
    let viewport: GlassBackdropSlots['viewportMeta'];
    const origin = signal<readonly [number, number]>([12, 34]);
    const app = mountLimApp(
      (scope) =>
        GlassSurface(scope, {
          mode: fixed('liquid'),
          width: fixed(80),
          height: fixed(60),
          radius: fixed(30),
          light: fixed(true),
          shadow: fixed(false),
          viewportOrigin: origin,
          dynamic: {
            rimPlacement: 'centered',
            rimWidthDp: 1,
            uniformOwner: 'external',
            groupOpacitySlot: null,
            translationSlot: createSlot(scope, SlotKind.Matrix, mock.core.skia.Matrix.identity())
              .handle,
            shapeRectSlot: createSlot(scope, SlotKind.Vec4, [0, 0, 80, 60]).handle,
            envelopeWidth: fixed(80),
            envelopeHeight: fixed(60),
            onSlotsChange(slots) {
              if (!slots) return;
              expect(mock.core.engine.getSlot(slots.viewportMeta)).toEqual([0, 0, 0, 0]);
              mock.core.engine.setSlot(slots.viewportMeta, [3, 7, 0, 1]);
              viewport = slots.viewportMeta;
            },
          },
        }),
      { viewport: 0, root },
    );
    flushAll();
    origin([22, 66]);
    flushAll();
    expect(mock.core.engine.getSlot(viewport!)).toEqual([3, 7, 0, 1]);
    const plate = mock.core.engine.children(mock.core.engine.children(root)[0]!)[0]!;
    const rim = mock.getNodeVisual(plate)?.content?.[1];
    expect(rim?.op).toBe(DrawOpKind.Shape);
    if (rim?.op === DrawOpKind.Shape) expect(rim.geometry).toBeUndefined();
    app.unmount();
    flushDeferredDisposals();
    expect(glass.liveEffects()).toBe(0);
    assertZeroLeaks(mock);
  });

  test('pause circle uses one clipped backdrop opacity layer and a 2dp white edge at fractional DPR', () => {
    const { mock, root } = setupMockCore(390, 844, 2.25);
    const glass = installMockLiquidGlass(mock);
    const owner = createScope();
    const translate = createSlot(owner, SlotKind.Matrix, mock.core.skia.Matrix.identity());
    const rect = createSlot(owner, SlotKind.Vec4, [9, 9, 108, 108]);
    const opacity = createSlot(owner, SlotKind.Scalar, 0.5);
    const radius = createSlot(owner, SlotKind.Scalar, 54);
    const app = mountLimApp(
      (s) =>
        GlassSurface(s, {
          mode: fixed('liquid'),
          width: fixed(56),
          height: fixed(56),
          radius: fixed(24),
          light: fixed(false),
          dpr: fixed(2.25),
          shadow: fixed(false),
          dynamic: {
            rimPlacement: 'centered',
            uniformOwner: 'self',
            shapeRectSlot: rect.handle,
            radiusSlot: radius.handle,
            groupOpacitySlot: opacity.handle,
            translationSlot: translate.handle,
            envelopeWidth: fixed(56),
            envelopeHeight: fixed(56),
            rimWidthDp: 2,
          },
        }),
      { viewport: 0, root },
    );
    flushAll();
    const children = mock.core.engine.children(mock.core.engine.children(root)[0]!);
    expect(children).toHaveLength(1);
    const outer = mock.getNodeVisual(children[0]!)!;
    expect(outer.clip).toBe(ClipScope.Children);
    expect(outer.transform).toBe(translate.handle);
    expect(outer.shape).toEqual({
      kind: NodeShapeKind.SlotRRect,
      rect: rect.handle,
      radius: radius.handle,
    });
    const inner = mock.getNodeVisual(mock.core.engine.children(children[0]!)[0]!)!;
    expect(inner.clip).toBe(ClipScope.Content);
    expect(inner.shape).toEqual(outer.shape);
    expect(inner.layer?.opacity).toBe(opacity.handle);
    expect(inner.layer?.backdrop).toBeDefined();
    expect(inner.content).toHaveLength(2);
    expect(inner.content?.[1]).toMatchObject({
      op: 'shape',
      paint: { style: 'stroke', strokeWidth: 4.5, color: [1, 1, 1, 110 / 255] },
    });
    expect(inner.content?.[1]).not.toHaveProperty('geometry');
    app.unmount();
    flushDeferredDisposals();
    owner.dispose();
    expect(glass.liveEffects()).toBe(0);
    assertZeroLeaks(mock);
  });

  test('samples before shadows and clips static, dynamic and fading close-button strokes', () => {
    const { mock, root } = setupMockCore(390, 844, 2);
    const glass = installMockLiquidGlass(mock);

    const parentScope = createScope();
    const translationSlot = createSlot(
      parentScope,
      SlotKind.Matrix,
      mock.core.skia.Matrix.identity(),
    );
    const shapeRectSlot = createSlot(parentScope, SlotKind.Vec4, [0, 0, 480, 104]);
    const opacitySlot = createSlot(parentScope, SlotKind.Scalar, 0.75);
    const toneSlot = createSlot(parentScope, SlotKind.Scalar, 0.5);
    const shadowToggle = signal<boolean | 'small' | 'large'>('small');

    // 1. Static branch: inset 0.5 dp
    const staticApp = mountLimApp(
      (s) =>
        GlassSurface(s, {
          mode: fixed('liquid'),
          width: fixed(240),
          height: fixed(60),
          radius: fixed(30),
          light: fixed(false),
          dark: fixed(false),
          dpr: fixed(2),
          shadow: shadowToggle,
        }),
      { viewport: 0, root },
    );
    flushAll();

    const staticContainer = mock.core.engine.children(root)[0]!;
    const staticChildren = mock.core.engine.children(staticContainer);
    expect(staticChildren).toHaveLength(2);
    const [staticPlate, staticShadow] = staticChildren;
    expect(mock.getNodeVisual(staticShadow!)?.clip).toBe(ClipScope.None);
    expect(mock.getNodeVisual(staticShadow!)?.underlay?.[0]?.op).toBe(DrawOpKind.Shape);

    const staticPlateVis = mock.getNodeVisual(staticPlate!)!;
    expect(staticPlateVis.underlay?.[0]?.op).toBe(DrawOpKind.Backdrop);
    expect(staticPlateVis.content).toHaveLength(2);
    expect(staticPlateVis.clip).toBe(ClipScope.Content);
    const staticRim = staticPlateVis.content?.[1];
    expect(staticRim?.op).toBe(DrawOpKind.Shape);
    if (staticRim?.op === DrawOpKind.Shape) {
      expect(staticRim.geometry).toEqual({
        kind: NodeShapeKind.RRect,
        rect: [1, 1, 479, 119],
        rx: 59,
        ry: 59,
      });
    }

    // Disabling shadow cleanly unmounts ElevationShadow node.
    shadowToggle(false);
    flushAll();
    expect(mock.core.engine.children(staticContainer)).toHaveLength(1);
    staticApp.unmount();
    flushDeferredDisposals();

    // 2. Dynamic normal branch (pill with toneAlphaSlot): inset SlotRRect
    const dynNormalApp = mountLimApp(
      (s) =>
        GlassSurface(s, {
          mode: fixed('liquid'),
          width: fixed(240),
          height: fixed(52),
          radius: fixed(26),
          light: fixed(true),
          dark: fixed(false),
          dpr: fixed(2),
          dynamic: {
            rimPlacement: 'inset',
            uniformOwner: 'self',
            groupOpacitySlot: null,
            translationSlot: translationSlot.handle,
            shapeRectSlot: shapeRectSlot.handle,
            toneAlphaSlot: toneSlot.handle,
            fromLight: fixed(false),
            toLight: fixed(true),
            envelopeWidth: fixed(300),
            envelopeHeight: fixed(60),
          },
        }),
      { viewport: 0, root },
    );
    flushAll();

    const dynNormalContainer = mock.core.engine.children(root)[0]!;
    const [dynNormalPlate, dynNormalShadow] = mock.core.engine.children(dynNormalContainer);
    expect(mock.getNodeVisual(dynNormalShadow!)?.clip).toBe(ClipScope.None);
    expect(mock.getNodeVisual(dynNormalShadow!)?.transform).toBe(translationSlot.handle);
    const dynNormalVis = mock.getNodeVisual(dynNormalPlate!)!;
    expect(dynNormalVis.clip).toBe(ClipScope.Content);
    expect(dynNormalVis.content).toHaveLength(2);
    const dynNormalRim = dynNormalVis.content?.[1];
    expect(dynNormalRim?.op).toBe(DrawOpKind.Shape);
    if (dynNormalRim?.op === DrawOpKind.Shape) {
      expect(dynNormalRim.geometry).toEqual({
        kind: NodeShapeKind.SlotRRect,
        rect: shapeRectSlot.handle,
        inset: 1,
      });
    }
    dynNormalApp.unmount();
    flushDeferredDisposals();

    // 3. Dynamic opacity branch: shadow shares opacitySlot & translationSlot after outerPlate, inset SlotRRect
    const dynOpacityApp = mountLimApp(
      (s) =>
        GlassSurface(s, {
          mode: fixed('liquid'),
          width: fixed(52),
          height: fixed(52),
          radius: fixed(26),
          light: fixed(true),
          dark: fixed(true),
          dpr: fixed(2),
          dynamic: {
            rimPlacement: 'inset',
            uniformOwner: 'self',
            translationSlot: translationSlot.handle,
            shapeRectSlot: shapeRectSlot.handle,
            groupOpacitySlot: opacitySlot.handle,
            envelopeWidth: fixed(52),
            envelopeHeight: fixed(52),
          },
        }),
      { viewport: 0, root },
    );
    flushAll();

    const dynOpacityContainer = mock.core.engine.children(root)[0]!;
    const [dynOpacityOuter, dynOpacityShadow] = mock.core.engine.children(dynOpacityContainer);
    expect(mock.getNodeVisual(dynOpacityShadow!)?.clip).toBe(ClipScope.None);
    expect(mock.getNodeVisual(dynOpacityShadow!)?.transform).toBe(translationSlot.handle);
    const dynOpacityInner = mock.core.engine.children(dynOpacityOuter!)[0]!;
    const dynOpacityVis = mock.getNodeVisual(dynOpacityInner!)!;
    expect(dynOpacityVis.clip).toBe(ClipScope.Content);
    expect(dynOpacityVis.content).toHaveLength(2);
    const dynOpacityRim = dynOpacityVis.content?.[1];
    expect(dynOpacityRim?.op).toBe(DrawOpKind.Shape);
    if (dynOpacityRim?.op === DrawOpKind.Shape) {
      expect(dynOpacityRim.geometry).toEqual({
        kind: NodeShapeKind.SlotRRect,
        rect: shapeRectSlot.handle,
        inset: 1,
      });
    }
    dynOpacityApp.unmount();
    flushDeferredDisposals();

    expect(glass.liveEffects()).toBe(0);
    parentScope.dispose();
    assertZeroLeaks(mock);
  });

  test('resolves per-plate physical pixel area mode via chrome prop and emits session-deduplicated fallback notices once', () => {
    const { mock, root } = setupMockCore(390, 844, 2);

    // Pure area math helpers align with src/glass.rs (<= 180,000px² blur, > 180,000px² tint on SW).
    expect(GLASS_BLUR_SOFTWARE_AREA_MAX_PX).toBe(180_000);
    expect(computeGlassAreaPx(60, 60, 2)).toBe(14_400);
    expect(computeGlassAreaPx(300, 200, 2)).toBe(240_000);
    const swChrome: WindowChromeConfig = { glassMode: 'auto', gpu: false };
    expect(resolveGlassModeForArea(swChrome, 60, 60, 2)).toBe('blur');
    expect(resolveGlassModeForArea(swChrome, 300, 200, 2)).toBe('tint');
    expect(resolveGlassModeForArea({ glassMode: 'auto', gpu: true }, 300, 200, 2)).toBe('liquid');

    // Software mode on GlassSurface: small plate gets Backdrop blur, large plate gets solid tint (no Backdrop).
    const chromeStore = createChromeStore();
    const areaApp = mountLimApp(
      (s) => {
        bindGlassFallback(s, chromeStore);
        return [
          GlassSurface(s, {
            chrome: fixed(swChrome),
            width: fixed(60),
            height: fixed(60),
            radius: fixed(30),
            light: fixed(false),
            dpr: fixed(2),
            shadow: fixed(false),
          }),
          GlassSurface(s, {
            chrome: fixed(swChrome),
            width: fixed(300),
            height: fixed(200),
            radius: fixed(20),
            light: fixed(false),
            dpr: fixed(2),
            shadow: fixed(false),
          }),
        ];
      },
      { viewport: 0, root },
    );
    flushAll();

    const [smallContainer, largeContainer] = mock.core.engine.children(root);
    const smallPlate = mock.core.engine.children(smallContainer!)[0]!;
    const largePlate = mock.core.engine.children(largeContainer!)[0]!;
    expect(mock.getNodeVisual(smallPlate)?.underlay?.[0]?.op).toBe(DrawOpKind.Backdrop);
    expect(mock.getNodeVisual(largePlate)?.underlay).toBeUndefined();
    // Software auto choosing blur/tint is NOT a filter failure fallback!
    expect(chromeStore.glassFallbackNotice()).toBeNull();
    areaApp.unmount();
    flushDeferredDisposals();

    // Session-deduplicated liquid -> blur fallback notice when __lim_liquid_glass is unavailable.
    const received: Array<{ notice: string; kind: GlassFallbackKind }> = [];
    const unsubscribe = chromeStore.onGlassFallbackNotice((notice, kind) => {
      received.push({ notice, kind });
    });

    expect(chromeStore.glassFallbackNotice()).toBeNull();

    const fallbackCallbacks: string[] = [];
    const fbApp = mountLimApp(
      (s) => {
        bindGlassFallback(s, chromeStore);
        return [
          GlassSurface(createScope(s), {
            mode: fixed('liquid'),
            width: fixed(120),
            height: fixed(52),
            radius: fixed(26),
            light: fixed(true),
            shadow: fixed(false),
            onGlassFallbackNotice: (msg) => fallbackCallbacks.push(msg),
          }),
          GlassSurface(createScope(s), {
            mode: fixed('performance'),
            width: fixed(120),
            height: fixed(52),
            radius: fixed(26),
            light: fixed(true),
            shadow: fixed(false),
            onGlassFallbackNotice: (msg) => fallbackCallbacks.push(msg),
          }),
        ];
      },
      { viewport: 0, root },
    );
    flushAll();

    // Fires strictly ONCE per session across multiple GlassSurface instances.
    expect(received).toEqual([{ notice: GLASS_FALLBACK_BLUR_NOTICE, kind: 'liquid-to-blur' }]);
    expect(fallbackCallbacks).toEqual([GLASS_FALLBACK_BLUR_NOTICE]);
    expect(chromeStore.glassFallbackNotice()).toBe(GLASS_FALLBACK_BLUR_NOTICE);

    // Dismissing clears the banner while keeping session dedupe active.
    chromeStore.dismissGlassFallbackNotice();
    expect(chromeStore.glassFallbackNotice()).toBeNull();
    expect(chromeStore.reportGlassFallback('blur', 'tint')).toBeNull();

    fbApp.unmount();
    flushDeferredDisposals();

    // In a fresh session, blur -> tint fallback emits GLASS_FALLBACK_TINT_NOTICE once.
    const freshStore = createChromeStore();
    const freshReceived: typeof received = [];
    const unsubscribeFresh = freshStore.onGlassFallbackNotice((notice, kind) =>
      freshReceived.push({ notice, kind }),
    );
    expect(freshStore.reportGlassFallback('blur', 'tint')).toBe(GLASS_FALLBACK_TINT_NOTICE);
    expect(freshReceived).toEqual([{ notice: GLASS_FALLBACK_TINT_NOTICE, kind: 'blur-to-tint' }]);
    expect(received).toEqual([{ notice: GLASS_FALLBACK_BLUR_NOTICE, kind: 'liquid-to-blur' }]);
    expect(chromeStore.glassFallbackNotice()).toBeNull();
    expect(freshStore.glassFallbackNotice()).toBe(GLASS_FALLBACK_TINT_NOTICE);
    freshStore.dismissGlassFallbackNotice();
    expect(freshStore.glassFallbackNotice()).toBeNull();
    unsubscribeFresh();
    unsubscribe();
    expect(color4f('#17191f')).toEqual(SEARCH_MAGNIFIER_LIGHT_INK);
    assertZeroLeaks(mock);
  });
});
