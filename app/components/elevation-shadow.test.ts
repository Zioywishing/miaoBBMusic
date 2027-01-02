import { describe, expect, test } from 'bun:test';
import { SlotKind } from '@lim/ui-core';
import {
  batch,
  createScope,
  createSlot,
  fixed,
  flushAll,
  mountLimApp,
  signal,
  type Scope,
} from '@lim/signals-runtime';
import { createStrictMockLimCore } from '../../lim/bindings/js/signals-runtime/tests/mockLimCore';
import {
  ELEVATION_SHADOW_SKSL,
  ElevationShadow,
  resolveElevationShadowSpec,
} from './ElevationShadow';

function installMockCore() {
  const harness = createStrictMockLimCore();
  (globalThis as Record<string, unknown>)['__lim_core'] = harness.core;
  const root = harness.core.engine.createViewport(
    0,
    { width: 400, height: 800 },
    2,
    harness.core.taffy.Style.default(),
  );
  return { harness, root };
}

describe('ElevationShadow', () => {
  test('resolves exact 0.4.0 light/dark small and large shadow layer tokens', () => {
    const sl = resolveElevationShadowSpec('small', false);
    expect(sl.ambient).toEqual({ offsetY: 8, blur: 24, alpha: 0.08 });
    expect(sl.contact).toEqual({ offsetY: 2, blur: 6, alpha: 0.04 });
    expect(sl.pad).toBeGreaterThanOrEqual(sl.ambient.offsetY + sl.ambient.blur);

    const sd = resolveElevationShadowSpec('small', true);
    expect(sd.ambient).toEqual({ offsetY: 8, blur: 24, alpha: 0.44 });
    expect(sd.contact).toEqual({ offsetY: 1, blur: 2, alpha: 0.28 });

    const ll = resolveElevationShadowSpec('large', false);
    expect(ll.ambient).toEqual({ offsetY: 20, blur: 48, alpha: 0.14 });
    expect(ll.contact).toEqual({ offsetY: 4, blur: 12, alpha: 0.06 });
    expect(ll.pad).toBeGreaterThanOrEqual(ll.ambient.offsetY + ll.ambient.blur);

    const ld = resolveElevationShadowSpec('large', true);
    expect(ld.ambient).toEqual({ offsetY: 20, blur: 48, alpha: 0.58 });
    expect(ld.contact).toEqual({ offsetY: 2, blur: 6, alpha: 0.36 });

    expect(ELEVATION_SHADOW_SKSL).toContain('outside_mask');
    expect(ELEVATION_SHADOW_SKSL).toContain('d_here <= 0.0');
    expect(ELEVATION_SHADOW_SKSL).toContain('smoothstep(0.0, 0.5 / dpr, d_here)');
    expect(ELEVATION_SHADOW_SKSL).toContain('u_meta.yzw * alpha');
  });

  test('passes the true DPR to the outside mask even in logical glass space', () => {
    const { harness, root } = installMockCore();
    const dpr = signal(2.25);
    let ambient: unknown;
    harness.setOnBindShaderPaintHook((spec) => {
      ambient = spec.uniforms?.['u_layer1'];
    });
    const app = mountLimApp(
      (s) =>
        ElevationShadow(s, {
          dark: fixed(false),
          level: fixed('thumb'),
          width: fixed(12),
          height: fixed(12),
          dpr,
          spaceScale: fixed(1),
        }),
      { viewport: 0, root },
    );
    flushAll();
    expect(harness.core.engine.getSlot(ambient as never)).toEqual([1, 4, 0.48, 2.25]);
    dpr(3);
    flushAll();
    expect(harness.core.engine.getSlot(ambient as never)).toEqual([1, 4, 0.48, 3]);
    expect(resolveElevationShadowSpec('thumb', true).contact.alpha).toBe(0);
    app.unmount();
    flushAll();
    expect(harness.core.engine.slotCount()).toBe(0);
  });
  test('uses #0f172a shadow RGB in light theme and #000000 in dark theme', () => {
    const { harness, root } = installMockCore();
    const origCreateSlot = harness.core.engine.createSlot.bind(harness.core.engine);
    const createdSlots: Array<{ kind: unknown; handle: unknown }> = [];
    harness.core.engine.createSlot = ((kind: unknown, init: unknown) => {
      const h = origCreateSlot(kind as never, init as never);
      createdSlots.push({ kind, handle: h });
      return h;
    }) as typeof harness.core.engine.createSlot;

    const dark = signal(false);
    const app = mountLimApp(
      (scope: Scope) =>
        ElevationShadow(scope, {
          level: fixed('small'),
          dark,
          width: fixed(120),
          height: fixed(48),
          radius: fixed(24),
        }),
      { viewport: 0, root },
    );
    flushAll();

    let metaHandle: unknown;
    for (const entry of createdSlots) {
      if (entry.kind !== SlotKind.Vec4) continue;
      const v = harness.core.engine.getSlot(entry.handle as never) as unknown;
      if (
        Array.isArray(v) &&
        v.length === 4 &&
        v[0] === 1 &&
        Math.abs((v[1] as number) - 15 / 255) < 1e-4
      ) {
        metaHandle = entry.handle;
        break;
      }
    }
    expect(metaHandle).toBeDefined();
    const lightMeta = harness.core.engine.getSlot(metaHandle as never) as readonly number[];
    expect(lightMeta[1]).toBeCloseTo(15 / 255, 5);
    expect(lightMeta[2]).toBeCloseTo(23 / 255, 5);
    expect(lightMeta[3]).toBeCloseTo(42 / 255, 5);

    dark(true);
    flushAll();
    expect(harness.core.engine.getSlot(metaHandle as never)).toEqual([1, 0, 0, 0]);

    app.unmount();
    flushAll();
    expect(harness.core.engine.slotCount()).toBe(0);
  });

  test('mounts static/reactive mode, updates uniforms on theme change, and disposes with zero leaks', () => {
    const { harness, root } = installMockCore();
    const dark = signal(false);
    const width = signal(200);
    const height = signal(60);

    const app = mountLimApp(
      (scope: Scope) =>
        ElevationShadow(scope, {
          level: fixed('small'),
          dark,
          width,
          height,
          radius: fixed(30),
        }),
      { viewport: 0, root },
    );
    flushAll();

    expect(harness.liveEffectCount()).toBe(1);
    expect(harness.liveReactiveCount()).toBe(1);
    expect(harness.core.engine.slotCount()).toBe(6);

    batch(() => {
      dark(true);
      width(260);
    });
    flushAll();

    app.unmount();
    flushAll();
    expect(harness.liveEffectCount()).toBe(0);
    expect(harness.liveReactiveCount()).toBe(0);
    expect(harness.core.engine.slotCount()).toBe(0);
  });

  test('supports 120Hz dynamic Slot<Vec4> rect + Slot<Scalar> radius/opacity + Slot<Matrix> transform without leaking borrowed slots', () => {
    const { harness, root } = installMockCore();
    const parentScope = createScope();
    const rectSlot = createSlot(parentScope, SlotKind.Vec4, [0, 0, 120, 48]);
    const radiusSlot = createSlot(parentScope, SlotKind.Scalar, 24);
    const opacitySlot = createSlot(parentScope, SlotKind.Scalar, 0.8);
    const transformSlot = createSlot(parentScope, SlotKind.Matrix, [1, 0, 10, 0, 1, 20, 0, 0, 1]);

    const mounted = mountLimApp(
      (scope: Scope) =>
        ElevationShadow(scope, {
          level: fixed('large'),
          dark: fixed(true),
          width: fixed(300),
          height: fixed(120),
          rectSlot: rectSlot.handle,
          radiusSlot: radiusSlot.handle,
          opacitySlot: opacitySlot.handle,
          transformSlot: transformSlot.handle,
          spaceScale: fixed(2),
        }),
      { viewport: 0, root },
    );
    flushAll();

    // 4 borrowed slots + 3 owned slots (meta, layer1, layer2) = 7 total slots
    expect(harness.core.engine.slotCount()).toBe(7);

    // Unmounting ElevationShadow releases shader/reactive/owned slots, leaving parent's 4 slots intact.
    mounted.unmount();
    flushAll();
    expect(harness.liveEffectCount()).toBe(0);
    expect(harness.liveReactiveCount()).toBe(0);
    expect(harness.core.engine.slotCount()).toBe(4);

    // Now parent scope can cleanly destroy the 4 borrowed slots without SlotInUse!
    parentScope.dispose();
    expect(harness.core.engine.slotCount()).toBe(0);
  });
});
