/**
 * Native liquid-glass wrapper over `globalThis.__lim_liquid_glass` (`lim-liquid-glass-rquickjs`).
 *
 * Manages compiled `GlassEffects` lifetime on `NativeResourcePhase.Effect` so teardown always
 * executes strictly in `destroyReactive` -> `destroyEffects` -> `destroySlot` order.
 */

import type {
  ReactiveImageFilterHandle,
  ReactivePaintHandle,
  RectTuple,
  SlotHandle,
  Vec4,
} from '@lim/ui-core';
import { NativeResourcePhase } from '@lim/signals-runtime';
import type { Scope } from '@lim/signals-runtime';

export type GlassTier = 'ultra' | 'balanced' | 'feather';
export type GlassMaterial = 'clear' | 'regular';

export interface GlassBackdropSpec {
  readonly tier: GlassTier;
  readonly material: GlassMaterial;
  readonly envelope: RectTuple;
  readonly sigmaOverride?: number | null | undefined;
  readonly dpr?: number | undefined;
}

export interface GlassBackdropSlots {
  readonly viewportMeta: SlotHandle<'vec4'>;
  readonly trackGeom: SlotHandle<'vec4'>;
  readonly lensGeom: SlotHandle<'vec4'>;
  readonly lensState: SlotHandle<'vec4'>;
  readonly lensLift: SlotHandle<'scalar'>;
  readonly orbGeom: SlotHandle<'vec4'>;
  readonly opticsA: SlotHandle<'vec4'>;
  readonly opticsB: SlotHandle<'vec4'>;
  readonly pointerLight: SlotHandle<'vec4'>;
  readonly rimColor: SlotHandle<'vec4'>;
}

export interface GlassShadowSlots {
  readonly trackGeom: SlotHandle<'vec4'>;
  readonly orbGeom: SlotHandle<'vec4'>;
  readonly meta: SlotHandle<'vec4'>;
}

export interface GlassOpticsVectors {
  readonly opticsA: Vec4;
  readonly opticsB: Vec4;
}

export interface LimLiquidGlassGlobal {
  readonly GLASS_SHADOW_PAD: number;
  compileEffects(): number;
  destroyEffects(effectsId: number): void;
  bindBackdrop(
    effectsId: number,
    spec: GlassBackdropSpec,
    slots: GlassBackdropSlots,
  ): ReactiveImageFilterHandle;
  bindDeviceBackdrop(
    effectsId: number,
    spec: GlassBackdropSpec,
    slots: GlassBackdropSlots,
  ): ReactiveImageFilterHandle;
  bindShadow(effectsId: number, slots: GlassShadowSlots): ReactivePaintHandle;
  opticsVectors?(
    material: GlassMaterial,
    cornerRadius: number,
    tier: GlassTier,
    extraVeil?: number | null,
  ): GlassOpticsVectors;
}

export interface GlassEffectsHandle {
  readonly id: number | null;
  dispose(): void;
}

interface LiquidGlassGlobalScope {
  __lim_liquid_glass?: LimLiquidGlassGlobal | undefined;
}

const g = globalThis as unknown as LiquidGlassGlobalScope;

export function hostLiquidGlass(): LimLiquidGlassGlobal | null {
  return g.__lim_liquid_glass ?? null;
}

export function clampGlassDpr(dpr: number): number {
  if (!Number.isFinite(dpr)) return 1.0;
  return Math.max(1.0, Math.min(4.0, dpr));
}

export function computeGlassOptics(
  material: GlassMaterial,
  cornerRadius: number,
  tier: GlassTier,
  extraVeil: number | null = 0,
): GlassOpticsVectors {
  const api = hostLiquidGlass();
  if (api?.opticsVectors) {
    return api.opticsVectors(material, cornerRadius, tier, extraVeil);
  }
  const params =
    material === 'clear'
      ? {
          bevelW: 22.0,
          thickness: 25.0,
          dispersionPx: 3.2,
          scatterEdge: 0.05,
          scatterCenter: 0.1,
          vibrancy: 1.26,
          extraVeil: 0.0,
        }
      : {
          bevelW: 20.0,
          thickness: 22.0,
          dispersionPx: 2.1,
          scatterEdge: 0.28,
          scatterCenter: 0.58,
          vibrancy: 1.28,
          extraVeil: 0.0,
        };
  const disp =
    tier === 'ultra' ? params.dispersionPx : tier === 'balanced' ? params.dispersionPx * 0.7 : 0.0;
  return {
    opticsA: [params.bevelW, params.thickness, disp, cornerRadius],
    opticsB: [
      params.scatterEdge,
      params.scatterCenter,
      params.vibrancy,
      extraVeil ?? params.extraVeil,
    ],
  };
}

export function createGlassEffects(scope: Scope): GlassEffectsHandle {
  const api = hostLiquidGlass();
  if (api === null) {
    return {
      id: null,
      dispose() {},
    };
  }

  let rawId: number | null = null;
  try {
    rawId = api.compileEffects();
  } catch {
    return {
      id: null,
      dispose() {},
    };
  }

  let disposed = false;
  const handle: GlassEffectsHandle = {
    get id(): number | null {
      return disposed ? null : rawId;
    },
    dispose() {
      if (disposed || rawId === null) return;
      // Preserve handle on failure so subsequent disposal retries succeed cleanly.
      api.destroyEffects(rawId);
      disposed = true;
      rawId = null;
    },
  };

  scope.onResourceDispose(NativeResourcePhase.Effect, () => {
    handle.dispose();
  });

  return handle;
}
