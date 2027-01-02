import type { MotionMappingBuilder, MotionValue } from './motionMapping';
/**
 * Native liquid-glass wrapper over `globalThis.__lim_liquid_glass` (`lim-liquid-glass-rquickjs`).
 *
 * Manages compiled `GlassEffects` lifetime on `NativeResourcePhase.Effect` so teardown always
 * executes strictly in `destroyReactive` -> `destroyEffects` -> `destroySlot` order.
 */

import type {
  Matrix3,
  NodeShape,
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

function roundHalfAwayFromZero(v: number): number {
  return v < 0 ? -Math.round(-v) : Math.round(v);
}

/**
 * Resolves the `GlassSpace` coordinate scale factor (`dpr` for `'liquid'` with an active filter,
 * otherwise `1`).
 */
export function computeGlassSpaceScale(
  mode: 'liquid' | 'performance' | 'blur' | 'tint',
  dpr: number,
  hasFilter: boolean,
): number {
  return mode === 'liquid' && hasFilter ? clampGlassDpr(dpr) : 1;
}

/**
 * Computes the pixel-aligned `GlassSpace(spaceScale)` local transform matching
 * `6d8dfca:src/glass.rs::GlassSpace::transform` (scale `1 / spaceScale` with translation snapping
 * `(originX, originY)` onto the physical pixel grid).
 */
export function computeGlassSpaceMatrix(
  originX: number,
  originY: number,
  spaceScale: number,
): Matrix3 {
  if (!Number.isFinite(spaceScale) || spaceScale <= 1) {
    return [1, 0, 0, 0, 1, 0, 0, 0, 1];
  }
  const ox = Number.isFinite(originX) ? originX : 0;
  const oy = Number.isFinite(originY) ? originY : 0;
  const inv = 1 / spaceScale;
  const rawTx = roundHalfAwayFromZero(ox * spaceScale) / spaceScale - ox;
  const rawTy = roundHalfAwayFromZero(oy * spaceScale) / spaceScale - oy;
  const tx = rawTx === 0 ? 0 : rawTx;
  const ty = rawTy === 0 ? 0 : rawTy;
  return [inv, 0, tx, 0, inv, ty, 0, 0, 1];
}

// All arguments except scale are already in the local sampling space.
export function glassRimShape(
  width: number,
  height: number,
  radius: number,
  scale: number,
): NodeShape {
  const inset = scale / 2;
  const r = Math.max(0, radius - inset);
  return { kind: 'RRect', rect: [inset, inset, width - inset, height - inset], rx: r, ry: r };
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

/** The plate geometry remains in dp, even when its retained filter samples device pixels. */
export function mapGlassPlate(
  m: MotionMappingBuilder,
  slots: GlassBackdropSlots,
  [x, y, w, h]: readonly [MotionValue, MotionValue, MotionValue, MotionValue],
  tone: MotionValue,
  performance: boolean,
) {
  const hw = m.max(0.5, m.mul(w, 0.5)),
    hh = m.max(0.5, m.mul(h, 0.5));
  const rx = m.max(0.5, m.sub(hw, 0.45)),
    ry = m.max(0.5, m.sub(hh, 0.45));
  const { opticsA: a, opticsB: b } = computeGlassOptics(
    'clear',
    1,
    performance ? 'balanced' : 'ultra',
  );
  m.write(slots.viewportMeta, x, y, 0, tone);
  m.write(slots.trackGeom, hw, hh, rx, ry);
  m.write(slots.pointerLight, m.add(x, 24), m.add(y, 4), 0.36, 0);
  m.write(slots.opticsA, a[0], a[1], Math.min(a[2], 0.62), m.min(rx, ry));
  m.write(slots.opticsB, ...b);
}
