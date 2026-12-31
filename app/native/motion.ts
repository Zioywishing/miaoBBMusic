/**
 * Native motion controller wrapper over `globalThis.__lim_motion` (`lim-motion-rquickjs`).
 *
 * Drives 120Hz pure-Rust springs and 2-axis elastic pivot transforms directly into `Slot<T>`
 * with zero per-frame JS re-entry, gracefully degrading to synchronous slot writes in mock
 * test environments and guaranteeing deterministic `Scope` cleanup.
 */

import { SlotKind, engine, skia } from '@lim/ui-core';
import type { Matrix3, SlotHandle } from '@lim/ui-core';
import { createSlot, shallowArrayEqual, untrack, watch } from '@lim/signals-runtime';
import type { Accessor, LimSlotRef, Scope } from '@lim/signals-runtime';
import { SCALE, SPRING_PRESETS } from '../theme/motion';

export interface SpringCreateParams {
  readonly stiffness: number;
  readonly damping: number;
  readonly mass?: number | undefined;
  readonly initial?: number | undefined;
}

export interface LiquidLensCreateParams {
  readonly stiffness: number;
  readonly damping: number;
  readonly stretchFactor?: number | undefined;
  readonly x: number;
  readonly y: number;
  readonly width: number;
  readonly height: number;
  readonly deformSlot?: SlotHandle<'vec4'> | null | undefined;
}

export interface HeroCreateParams {
  readonly stiffness: number;
  readonly damping: number;
  readonly mass?: number | undefined;
}

export interface ElasticCreateParams {
  readonly pivotX?: number | undefined;
  readonly pivotY?: number | undefined;
  readonly stiffnessX: number;
  readonly dampingX: number;
  readonly stiffnessY?: number | undefined;
  readonly dampingY?: number | undefined;
  readonly stiffnessPos?: number | undefined;
  readonly dampingPos?: number | undefined;
  readonly mass?: number | undefined;
}

export interface LimMotionGlobal {
  createSpring(slot: SlotHandle<'scalar'>, params: SpringCreateParams): number;
  setSpringTarget(id: number, target: number): void;
  snapSpring(id: number, value: number): void;
  impulseSpring(id: number, dv: number): void;
  destroySpring(id: number): void;

  createLiquidLens(geomSlot: SlotHandle<'vec4'>, params: LiquidLensCreateParams): number;
  setLensTarget(id: number, x: number, y: number, width: number, height: number): void;
  snapLens(id: number, x: number, y: number, width: number, height: number): void;
  impulseLens(id: number, dvx: number, dvy: number, dvw: number, dvh: number): void;
  destroyLiquidLens(id: number): void;

  createHero(
    matrixSlot: SlotHandle<'matrix'>,
    alphaSlot: SlotHandle<'scalar'> | null,
    params: HeroCreateParams,
  ): number;
  setHeroState(
    id: number,
    src: readonly [number, number, number, number],
    dst: readonly [number, number, number, number],
    targetProgress: number,
    initialProgress?: number,
  ): void;
  impulseHero(id: number, dv: number): void;
  destroyHero(id: number): void;

  createElastic(
    matrixSlot: SlotHandle<'matrix'>,
    energySlot: SlotHandle<'scalar'> | null,
    params: ElasticCreateParams,
  ): number;
  setElasticTarget(id: number, sx: number, sy: number, tx: number, ty: number): void;
  impulseElastic(id: number, dsx: number, dsy: number, dtx: number, dty: number): void;
  snapElastic(id: number, sx: number, sy: number, tx: number, ty: number): void;
  destroyElastic(id: number): void;

  createClock(slot: SlotHandle<'scalar'>, speed?: number): number;
  setClockRunning(id: number, running: boolean): void;
  destroyClock(id: number): void;

  isActive(id: number): boolean;
  hasActiveAnimations(): boolean;
}

export interface SpringControllerHandle {
  readonly id: number | null;
  setTarget(target: number): void;
  snap(value: number): void;
  impulse(dv: number): void;
  isActive(): boolean;
  destroy(): void;
}

export interface ElasticControllerHandle {
  readonly id: number | null;
  setTarget(sx: number, sy: number, tx?: number, ty?: number): void;
  snap(sx: number, sy: number, tx?: number, ty?: number): void;
  impulse(dsx: number, dsy: number, dtx?: number, dty?: number): void;
  isActive(): boolean;
  destroy(): void;
}

export interface LiquidLensControllerHandle {
  readonly id: number | null;
  setTarget(x: number, y: number, width: number, height: number): void;
  snap(x: number, y: number, width: number, height: number): void;
  impulse(dvx: number, dvy: number, dvw: number, dvh: number): void;
  isActive(): boolean;
  destroy(): void;
}

export interface ClockControllerHandle {
  readonly id: number | null;
  setRunning(running: boolean): void;
  isActive(): boolean;
  destroy(): void;
}

export interface TactileScaleOptions {
  readonly width: Accessor<number>;
  readonly height: Accessor<number>;
  readonly pressed: Accessor<boolean>;
  readonly hovered: Accessor<boolean>;
  readonly reduced: Accessor<boolean>;
  readonly pressScale?: number | undefined;
  readonly hoverScale?: number | undefined;
}

interface MotionGlobalScope {
  __lim_motion?: LimMotionGlobal | undefined;
}

const g = globalThis as unknown as MotionGlobalScope;

const DEFAULT_PRESS_SCALE = SCALE.press;
const DEFAULT_HOVER_SCALE = SCALE.hover;
const TACTILE_STIFFNESS = SPRING_PRESETS.tactile.stiffness;
const TACTILE_DAMPING = SPRING_PRESETS.tactile.damping;
const TACTILE_MASS = SPRING_PRESETS.tactile.mass;

export function hostMotion(): LimMotionGlobal | null {
  return g.__lim_motion ?? null;
}

function buildPivotScaleMatrix(
  sx: number,
  sy: number,
  tx: number,
  ty: number,
  pivotX: number,
  pivotY: number,
): Matrix3 {
  const clampedSx = Math.max(0.05, sx);
  const clampedSy = Math.max(0.05, sy);
  if (clampedSx === 1 && clampedSy === 1 && tx === 0 && ty === 0) {
    return skia().Matrix.identity();
  }
  const dx = pivotX * (1 - clampedSx) + tx;
  const dy = pivotY * (1 - clampedSy) + ty;
  if (dx === 0 && dy === 0) {
    return skia().Matrix.scale(clampedSx, clampedSy);
  }
  if (clampedSx === 1 && clampedSy === 1) {
    return skia().Matrix.translate(dx, dy);
  }
  return [clampedSx, 0, dx, 0, clampedSy, dy, 0, 0, 1];
}

function trySetScalarSlot(slot: SlotHandle<'scalar'>, value: number): void {
  try {
    engine().setSlot(slot, value);
  } catch {
    // Engine or slot may already be torn down during shutdown.
  }
}

function trySetMatrixSlot(slot: SlotHandle<'matrix'>, value: Matrix3): void {
  try {
    engine().setSlot(slot, value);
  } catch {
    // Engine or slot may already be torn down during shutdown.
  }
}

function trySetVec4Slot(
  slot: SlotHandle<'vec4'>,
  value: readonly [number, number, number, number],
): void {
  try {
    engine().setSlot(slot, value);
  } catch {
    // Engine or slot may already be torn down during shutdown.
  }
}

export function createSpringController(
  scope: Scope,
  slot: SlotHandle<'scalar'>,
  params: SpringCreateParams,
): SpringControllerHandle {
  const api = hostMotion();
  if (api !== null) {
    const rawId = api.createSpring(slot, params);
    let destroyed = false;

    const handle: SpringControllerHandle = {
      get id(): number | null {
        return destroyed ? null : rawId;
      },
      setTarget(target) {
        if (destroyed) return;
        api.setSpringTarget(rawId, target);
      },
      snap(value) {
        if (destroyed) return;
        api.snapSpring(rawId, value);
      },
      impulse(dv) {
        if (destroyed) return;
        api.impulseSpring(rawId, dv);
      },
      isActive() {
        if (destroyed) return false;
        return api.isActive(rawId);
      },
      destroy() {
        if (destroyed) return;
        destroyed = true;
        api.destroySpring(rawId);
      },
    };

    scope.onCleanup(() => {
      handle.destroy();
    });
    return handle;
  }

  let destroyed = false;
  trySetScalarSlot(slot, params.initial ?? 0);

  const handle: SpringControllerHandle = {
    get id(): number | null {
      return null;
    },
    setTarget(target) {
      if (destroyed) return;
      trySetScalarSlot(slot, target);
    },
    snap(value) {
      if (destroyed) return;
      trySetScalarSlot(slot, value);
    },
    impulse(_dv) {
      // Static mock fallback settles immediately with zero velocity.
    },
    isActive() {
      return false;
    },
    destroy() {
      destroyed = true;
    },
  };

  scope.onCleanup(() => {
    handle.destroy();
  });
  return handle;
}

function makeElasticController(
  matrixSlot: SlotHandle<'matrix'>,
  params: ElasticCreateParams,
  energySlot?: SlotHandle<'scalar'> | null,
): ElasticControllerHandle {
  const api = hostMotion();
  if (api !== null) {
    const rawId = api.createElastic(matrixSlot, energySlot ?? null, params);
    let destroyed = false;

    return {
      get id(): number | null {
        return destroyed ? null : rawId;
      },
      setTarget(sx, sy, tx = 0, ty = 0) {
        if (destroyed) return;
        api.setElasticTarget(rawId, sx, sy, tx, ty);
      },
      snap(sx, sy, tx = 0, ty = 0) {
        if (destroyed) return;
        api.snapElastic(rawId, sx, sy, tx, ty);
      },
      impulse(dsx, dsy, dtx = 0, dty = 0) {
        if (destroyed) return;
        api.impulseElastic(rawId, dsx, dsy, dtx, dty);
      },
      isActive() {
        if (destroyed) return false;
        return api.isActive(rawId);
      },
      destroy() {
        if (destroyed) return;
        destroyed = true;
        api.destroyElastic(rawId);
      },
    };
  }

  let destroyed = false;
  const pivotX = params.pivotX ?? 0;
  const pivotY = params.pivotY ?? 0;

  const syncMock = (sx: number, sy: number, tx: number, ty: number): void => {
    if (destroyed) return;
    trySetMatrixSlot(matrixSlot, buildPivotScaleMatrix(sx, sy, tx, ty, pivotX, pivotY));
    if (energySlot !== undefined && energySlot !== null) {
      const energy = Math.min(1, Math.max(0, (Math.abs(sx - 1) + Math.abs(sy - 1)) * 4.2));
      trySetScalarSlot(energySlot, energy);
    }
  };

  syncMock(1, 1, 0, 0);

  return {
    get id(): number | null {
      return null;
    },
    setTarget(sx, sy, tx = 0, ty = 0) {
      syncMock(sx, sy, tx, ty);
    },
    snap(sx, sy, tx = 0, ty = 0) {
      syncMock(sx, sy, tx, ty);
    },
    impulse(_dsx, _dsy, _dtx = 0, _dty = 0) {
      // Static mock fallback settles immediately with zero velocity.
    },
    isActive() {
      return false;
    },
    destroy() {
      destroyed = true;
    },
  };
}

export function createElasticController(
  scope: Scope,
  matrixSlot: SlotHandle<'matrix'>,
  params: ElasticCreateParams,
  energySlot?: SlotHandle<'scalar'> | null,
): ElasticControllerHandle {
  const handle = makeElasticController(matrixSlot, params, energySlot);
  scope.onCleanup(() => {
    handle.destroy();
  });
  return handle;
}

export function createLiquidLensController(
  scope: Scope,
  geomSlot: SlotHandle<'vec4'>,
  params: LiquidLensCreateParams,
): LiquidLensControllerHandle {
  const api = hostMotion();
  if (api !== null) {
    const rawId = api.createLiquidLens(geomSlot, params);
    let destroyed = false;

    const handle: LiquidLensControllerHandle = {
      get id(): number | null {
        return destroyed ? null : rawId;
      },
      setTarget(x, y, width, height) {
        if (destroyed) return;
        api.setLensTarget(rawId, x, y, width, height);
      },
      snap(x, y, width, height) {
        if (destroyed) return;
        api.snapLens(rawId, x, y, width, height);
      },
      impulse(dvx, dvy, dvw, dvh) {
        if (destroyed) return;
        api.impulseLens(rawId, dvx, dvy, dvw, dvh);
      },
      isActive() {
        if (destroyed) return false;
        return api.isActive(rawId);
      },
      destroy() {
        if (destroyed) return;
        destroyed = true;
        api.destroyLiquidLens(rawId);
      },
    };

    scope.onCleanup(() => {
      handle.destroy();
    });
    return handle;
  }

  let destroyed = false;
  trySetVec4Slot(geomSlot, [params.x, params.y, params.width, params.height]);

  const handle: LiquidLensControllerHandle = {
    get id(): number | null {
      return null;
    },
    setTarget(x, y, width, height) {
      if (destroyed) return;
      trySetVec4Slot(geomSlot, [x, y, width, height]);
    },
    snap(x, y, width, height) {
      if (destroyed) return;
      trySetVec4Slot(geomSlot, [x, y, width, height]);
    },
    impulse(_dvx, _dvy, _dvw, _dvh) {
      // Static mock fallback settles immediately with zero velocity.
    },
    isActive() {
      return false;
    },
    destroy() {
      destroyed = true;
    },
  };

  scope.onCleanup(() => {
    handle.destroy();
  });
  return handle;
}

export function createClockController(
  scope: Scope,
  slot: SlotHandle<'scalar'>,
  speed = 1,
): ClockControllerHandle {
  const api = hostMotion();
  if (api !== null) {
    const rawId = api.createClock(slot, speed);
    let destroyed = false;

    const handle: ClockControllerHandle = {
      get id(): number | null {
        return destroyed ? null : rawId;
      },
      setRunning(running) {
        if (destroyed) return;
        api.setClockRunning(rawId, running);
      },
      isActive() {
        if (destroyed) return false;
        return api.isActive(rawId);
      },
      destroy() {
        if (destroyed) return;
        destroyed = true;
        api.destroyClock(rawId);
      },
    };

    scope.onCleanup(() => {
      handle.destroy();
    });
    return handle;
  }

  let destroyed = false;
  let running = false;

  const handle: ClockControllerHandle = {
    get id(): number | null {
      return null;
    },
    setRunning(next) {
      if (destroyed) return;
      running = next;
    },
    isActive() {
      return !destroyed && running;
    },
    destroy() {
      destroyed = true;
      running = false;
    },
  };

  scope.onCleanup(() => {
    handle.destroy();
  });
  return handle;
}

export function createTactileScale(
  scope: Scope,
  opts: TactileScaleOptions,
): LimSlotRef<SlotKind.Matrix> {
  const pressScale = opts.pressScale ?? DEFAULT_PRESS_SCALE;
  const hoverScale = opts.hoverScale ?? DEFAULT_HOVER_SCALE;
  const matrixSlot = createSlot(scope, SlotKind.Matrix, skia().Matrix.identity());

  const targetScaleFor = (pressed: boolean, hovered: boolean): number => {
    if (pressed) return pressScale;
    if (hovered) return hoverScale;
    return 1.0;
  };

  const spawnElastic = (w: number, h: number): ElasticControllerHandle =>
    makeElasticController(matrixSlot.handle, {
      pivotX: w * 0.5,
      pivotY: h * 0.5,
      stiffnessX: TACTILE_STIFFNESS,
      dampingX: TACTILE_DAMPING,
      stiffnessY: TACTILE_STIFFNESS,
      dampingY: TACTILE_DAMPING,
      mass: TACTILE_MASS,
    });

  let activeCtrl: ElasticControllerHandle | null = untrack(() => {
    const ctrl = spawnElastic(opts.width(), opts.height());
    const initialTarget = targetScaleFor(opts.pressed(), opts.hovered());
    if (initialTarget !== 1.0) {
      ctrl.snap(initialTarget, initialTarget, 0, 0);
    }
    return ctrl;
  });

  scope.onCleanup(() => {
    if (activeCtrl !== null) {
      const prev = activeCtrl;
      activeCtrl = null;
      prev.destroy();
    }
  });

  watch(
    scope,
    () => [opts.width(), opts.height()] as const,
    ([w, h]) => {
      if (activeCtrl !== null) {
        activeCtrl.destroy();
      }
      const next = spawnElastic(w, h);
      const scale = targetScaleFor(opts.pressed(), opts.hovered());
      if (scale !== 1.0) {
        next.snap(scale, scale, 0, 0);
      }
      activeCtrl = next;
    },
    { equals: shallowArrayEqual },
  );

  watch(
    scope,
    () => [opts.pressed(), opts.hovered(), opts.reduced()] as const,
    ([pressed, hovered, reduced]) => {
      if (activeCtrl === null) return;
      const scale = targetScaleFor(pressed, hovered);
      if (reduced) {
        activeCtrl.snap(scale, scale, 0, 0);
      } else {
        activeCtrl.setTarget(scale, scale, 0, 0);
      }
    },
    { equals: shallowArrayEqual },
  );

  return matrixSlot;
}
