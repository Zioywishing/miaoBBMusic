/**
 * Native glass motion binding wrapper over `globalThis.__lim_glass_motion`.
 *
 * Binds pure-Rust per-frame glass lens and search-pill flight drivers directly to `Slot<T>`
 * handles with Scope-managed `NativeResourcePhase.Reactive` disposal and retry-safe handle
 * retention (never nulls `bindingId` if `unbind*` throws).
 */

import type { NodeHandle, SlotHandle } from '@lim/ui-core';
import { NativeResourcePhase } from '@lim/signals-runtime';
import type { Scope } from '@lim/signals-runtime';
import type { GlassBackdropSlots } from './glass';

export interface GlassLensMotionSlots {
  readonly translationSlot: SlotHandle<'matrix'>;
  readonly shapeRectSlot: SlotHandle<'vec4'>;
  readonly opacitySlot: SlotHandle<'scalar'>;
  readonly iconMatrixSlot: SlotHandle<'matrix'>;
  readonly hitMatrixSlot: SlotHandle<'matrix'>;
  readonly glassSlots?: GlassBackdropSlots | null | undefined;
}

export interface GlassLensMotionSpec {
  readonly anchorNode?: NodeHandle | undefined;
  readonly stageWidth: number;
  readonly stageHeight: number;
  readonly diameter: number;
  readonly mountedDiameter?: number | undefined;
  readonly dpr: number;
  readonly spaceScale: number;
  readonly performance: boolean;
  readonly shown: boolean;
  readonly reduced: boolean;
  readonly followStageFlight?: boolean | undefined;
}

export interface SearchGlassFlightSlots {
  readonly searchShift: SlotHandle<'matrix'>;
  readonly searchIconShift: SlotHandle<'matrix'>;
  readonly searchTextShift: SlotHandle<'matrix'>;
  readonly searchBodyShift: SlotHandle<'matrix'>;
  readonly searchBodyAlpha: SlotHandle<'scalar'>;
  /** Optional 120Hz scalar slot driving Search exit backdrop opacity (`1 -> 0` in flight, `1` idle). */
  readonly searchBgAlpha?: SlotHandle<'scalar'> | null | undefined;
  readonly searchChromeShift: SlotHandle<'matrix'>;
  readonly searchChromeAlpha: SlotHandle<'scalar'>;
  readonly pillTranslation: SlotHandle<'matrix'>;
  readonly pillShapeRect: SlotHandle<'vec4'>;
  /** Optional 120Hz matrix slot smoothly scaling `<SearchMagnifier>` between `25dp <-> 20dp` around icon center. */
  readonly iconScale?: SlotHandle<'matrix'> | null | undefined;
  /** Optional 120Hz scalar slot (`0` = nav search button tone, `1` = search bar tone; open `0->1`, close `1->0`). */
  readonly toneAlpha?: SlotHandle<'scalar'> | null | undefined;
  readonly overlayHide?: SlotHandle<'matrix'> | null | undefined;
  readonly navSearchHide?: SlotHandle<'matrix'> | null | undefined;
  readonly glassSlots?: GlassBackdropSlots | null | undefined;
}

export interface SearchGlassFlightSpec {
  readonly role: 'active' | 'returning';
  readonly destRect: readonly [number, number, number, number];
  readonly dpr: number;
  readonly spaceScale: number;
  readonly light: boolean;
  /** Light glass flag of the NavigationBar search button (`toneAlpha = 0`, defaults to `light`). */
  readonly navLight?: boolean | undefined;
  /** Light glass flag of the Search bar (`toneAlpha = 1`, defaults to `light`). */
  readonly searchLight?: boolean | undefined;
  /** Base layout size of `<SearchMagnifier>` in dp (defaults to `20` for `'active'`, `25` for `'returning'`). */
  readonly iconBaseSize?: number | undefined;
  readonly performance: boolean;
}

export type GlassMotionBindResult = number | { readonly id: number };

export interface LimGlassMotionGlobal {
  bindLens(slots: GlassLensMotionSlots, spec: GlassLensMotionSpec): GlassMotionBindResult;
  updateLens(
    bindingId: number,
    spec: GlassLensMotionSpec,
    glassSlots?: GlassBackdropSlots | null,
  ): boolean | void;
  unbindLens(bindingId: number): boolean | void;
  bindSearchFlight(
    slots: SearchGlassFlightSlots,
    spec: SearchGlassFlightSpec,
  ): GlassMotionBindResult;
  updateSearchFlight(
    bindingId: number,
    spec: SearchGlassFlightSpec,
    glassSlots?: GlassBackdropSlots | null,
  ): boolean | void;
  unbindSearchFlight(bindingId: number): boolean | void;
}

export interface GlassLensMotionHandle {
  readonly id: number | null;
  update(spec: GlassLensMotionSpec, glassSlots?: GlassBackdropSlots | null): boolean;
  dispose(): void;
}

export interface SearchGlassFlightHandle {
  readonly id: number | null;
  update(spec: SearchGlassFlightSpec, glassSlots?: GlassBackdropSlots | null): boolean;
  dispose(): void;
}

interface GlassMotionGlobalScope {
  __lim_glass_motion?: LimGlassMotionGlobal | undefined;
}

const g = globalThis as unknown as GlassMotionGlobalScope;

export function hostGlassMotion(): LimGlassMotionGlobal | null {
  return g.__lim_glass_motion ?? null;
}

function extractBindingId(raw: GlassMotionBindResult): number | null {
  if (typeof raw === 'number') {
    return Number.isFinite(raw) ? raw : null;
  }
  if (raw !== null && typeof raw === 'object' && typeof raw.id === 'number') {
    return Number.isFinite(raw.id) ? raw.id : null;
  }
  return null;
}

export function bindGlassLensMotion(
  scope: Scope,
  slots: GlassLensMotionSlots,
  spec: GlassLensMotionSpec,
): GlassLensMotionHandle {
  const api = hostGlassMotion();
  if (api === null) {
    return {
      id: null,
      update() {
        return false;
      },
      dispose() {},
    };
  }

  let bindingId: number | null = null;
  try {
    bindingId = extractBindingId(api.bindLens(slots, spec));
  } catch {
    return {
      id: null,
      update() {
        return false;
      },
      dispose() {},
    };
  }
  if (bindingId === null) {
    return {
      id: null,
      update() {
        return false;
      },
      dispose() {},
    };
  }

  let disposed = false;
  const handle: GlassLensMotionHandle = {
    get id(): number | null {
      return disposed ? null : bindingId;
    },
    update(nextSpec: GlassLensMotionSpec, glassSlots?: GlassBackdropSlots | null): boolean {
      if (disposed || bindingId === null) return false;
      const result =
        glassSlots === undefined
          ? api.updateLens(bindingId, nextSpec)
          : api.updateLens(bindingId, nextSpec, glassSlots);
      return result !== false;
    },
    dispose(): void {
      if (disposed || bindingId === null) return;
      // Preserve bindingId on failure so subsequent disposal retries succeed cleanly.
      api.unbindLens(bindingId);
      disposed = true;
      bindingId = null;
    },
  };

  scope.onResourceDispose(NativeResourcePhase.Reactive, () => {
    handle.dispose();
  });

  return handle;
}

export function bindSearchGlassFlight(
  scope: Scope,
  slots: SearchGlassFlightSlots,
  spec: SearchGlassFlightSpec,
): SearchGlassFlightHandle {
  const api = hostGlassMotion();
  if (api === null) {
    return {
      id: null,
      update() {
        return false;
      },
      dispose() {},
    };
  }

  let bindingId: number | null = null;
  try {
    bindingId = extractBindingId(api.bindSearchFlight(slots, spec));
  } catch {
    return {
      id: null,
      update() {
        return false;
      },
      dispose() {},
    };
  }
  if (bindingId === null) {
    return {
      id: null,
      update() {
        return false;
      },
      dispose() {},
    };
  }

  let disposed = false;
  const handle: SearchGlassFlightHandle = {
    get id(): number | null {
      return disposed ? null : bindingId;
    },
    update(nextSpec: SearchGlassFlightSpec, glassSlots?: GlassBackdropSlots | null): boolean {
      if (disposed || bindingId === null) return false;
      const result =
        glassSlots === undefined
          ? api.updateSearchFlight(bindingId, nextSpec)
          : api.updateSearchFlight(bindingId, nextSpec, glassSlots);
      return result !== false;
    },
    dispose(): void {
      if (disposed || bindingId === null) return;
      // Preserve bindingId on failure so subsequent disposal retries succeed cleanly.
      api.unbindSearchFlight(bindingId);
      disposed = true;
      bindingId = null;
    },
  };

  scope.onResourceDispose(NativeResourcePhase.Reactive, () => {
    handle.dispose();
  });

  return handle;
}
