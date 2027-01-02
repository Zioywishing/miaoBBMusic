/**
 * Native motion controller wrapper over `globalThis.__lim_motion` (`lim-motion-rquickjs`).
 *
 * Drives 120Hz pure-Rust springs, elastic pivot transforms, liquid lenses, fixed-duration
 * curve tweens (`Scalar` / `Vec4` / `Matrix`), and clocks directly into `Slot<T>` with zero
 * per-frame JS re-entry. Delivers versioned `(controllerId, runId)` settled completions once
 * via `dispatchMotionSettledEvents`, guarantees retry-safe teardown on disposal failure, and
 * gracefully degrades to a deterministic in-memory mock driver when `__lim_motion` is absent.
 */

import { SlotKind, engine, skia } from '@lim/ui-core';
import type { Matrix3, SlotHandle, Vec2, Vec4 } from '@lim/ui-core';
import { createSlot, shallowArrayEqual, untrack, watch } from '@lim/signals-runtime';
import type { Accessor, LimSlotRef, Scope } from '@lim/signals-runtime';
import { SCALE, SPRING_PRESETS, coverCurve, easeCurve, smoothCurve } from '../theme/motion';

export type MotionCurveSpec =
  | 'linear'
  | 'ease'
  | 'smooth'
  | 'cover'
  | 'springCurve'
  | readonly [number, number, number, number]
  | {
      readonly kind: 'cubicBezier';
      readonly x1: number;
      readonly y1: number;
      readonly x2: number;
      readonly y2: number;
    };

export interface MotionSettledEvent {
  readonly controllerId: number;
  readonly runId: number;
}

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

export interface ScalarTweenCreateParams {
  readonly initial?: number | undefined;
  readonly curve?: MotionCurveSpec | undefined;
  readonly durationSecs?: number | undefined;
}

export interface Vec4TweenCreateParams {
  readonly initial?: Vec4 | undefined;
  readonly curve?: MotionCurveSpec | undefined;
  readonly durationSecs?: number | undefined;
}

export interface MatrixTweenCreateParams {
  readonly pivot?: Vec2 | undefined;
  /** `[sx, sy, tx, ty]` */
  readonly initial?: Vec4 | undefined;
  readonly curve?: MotionCurveSpec | undefined;
  readonly durationSecs?: number | undefined;
}

export interface ScalarTweenStartOptions {
  readonly durationSecs?: number | undefined;
  readonly curve?: MotionCurveSpec | undefined;
  readonly delaySecs?: number | undefined;
  readonly repeat?: 'none' | 'loop' | undefined;
  readonly from?: number | undefined;
  readonly reducedMotion?: boolean | undefined;
}

export interface Vec4TweenStartOptions {
  readonly durationSecs?: number | undefined;
  readonly curve?: MotionCurveSpec | undefined;
  readonly delaySecs?: number | undefined;
  readonly repeat?: 'none' | 'loop' | undefined;
  readonly from?: Vec4 | undefined;
  readonly reducedMotion?: boolean | undefined;
}

export interface MatrixTweenStartOptions {
  readonly durationSecs?: number | undefined;
  readonly curve?: MotionCurveSpec | undefined;
  readonly delaySecs?: number | undefined;
  readonly repeat?: 'none' | 'loop' | undefined;
  readonly pivot?: Vec2 | undefined;
  /** `[sx, sy, tx, ty]` */
  readonly from?: Vec4 | undefined;
  readonly reducedMotion?: boolean | undefined;
}

export interface LimMotionGlobal {
  setCompletion?(id: number, run: number): void;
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

  createScalarTween?(slot: SlotHandle<'scalar'>, params?: ScalarTweenCreateParams): number;
  createVec4Tween?(slot: SlotHandle<'vec4'>, params?: Vec4TweenCreateParams): number;
  createMatrixTween?(slot: SlotHandle<'matrix'>, params?: MatrixTweenCreateParams): number;
  startScalarTween?(id: number, target: number, opts?: ScalarTweenStartOptions): number;
  startVec4Tween?(id: number, target: Vec4, opts?: Vec4TweenStartOptions): number;
  startMatrixTween?(id: number, target: Vec4, opts?: MatrixTweenStartOptions): number;
  snapScalarTween?(id: number, value: number): void;
  snapVec4Tween?(id: number, value: Vec4): void;
  snapMatrixTween?(id: number, value: Vec4, pivot?: Vec2): void;
  setMatrixTweenPivot?(id: number, pivot: Vec2): void;
  cancelTween?(id: number): void;
  destroyTween?(id: number): void;
  getScalarTween?(id: number): number;
  getVec4Tween?(id: number): Vec4;
  getMatrixTween?(id: number): Vec4;

  isActive(id: number): boolean;
  hasActiveAnimations(): boolean;
  hasActiveClocks?(): boolean;
  hasPendingSettled?(): boolean;
  currentRunId?(id: number): number;
  drainSettled?(): readonly MotionSettledEvent[];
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

export interface ScalarTweenControllerHandle {
  readonly id: number | null;
  start(target: number, opts?: ScalarTweenStartOptions, onSettled?: () => void): number;
  snap(value: number): void;
  cancel(): void;
  current(): number;
  currentRunId(): number;
  isActive(): boolean;
  destroy(): void;
}

export interface Vec4TweenControllerHandle {
  readonly id: number | null;
  start(target: Vec4, opts?: Vec4TweenStartOptions, onSettled?: () => void): number;
  snap(value: Vec4): void;
  cancel(): void;
  current(): Vec4;
  currentRunId(): number;
  isActive(): boolean;
  destroy(): void;
}

export interface MatrixTweenControllerHandle {
  readonly id: number | null;
  /** Target is `[sx, sy, tx, ty]` around `pivot`. */
  start(target: Vec4, opts?: MatrixTweenStartOptions, onSettled?: () => void): number;
  snap(value: Vec4, pivot?: Vec2): void;
  setPivot(pivot: Vec2): void;
  cancel(): void;
  current(): Vec4;
  currentRunId(): number;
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
const DEFAULT_TWEEN_DURATION_SECS = 0.16;
const TWEEN_CLOSE_EPS = 1e-5;

type SettledListener = (runId: number) => void;

const settledListeners = new Map<number, SettledListener>();

export function registerMotionSettledListener(
  controllerId: number,
  listener: SettledListener,
): () => void {
  settledListeners.set(controllerId, listener);
  return () => {
    if (settledListeners.get(controllerId) === listener) {
      settledListeners.delete(controllerId);
    }
  };
}

export function dispatchMotionSettledEvents(events: readonly MotionSettledEvent[]): number {
  let delivered = 0;
  for (let i = 0; i < events.length; i++) {
    const ev = events[i];
    if (!ev) continue;
    const listener = settledListeners.get(ev.controllerId);
    if (listener !== undefined) {
      delivered++;
      listener(ev.runId);
    }
  }
  return delivered;
}

export function clearMotionSettledListeners(): void {
  settledListeners.clear();
}

export function hostMotion(): LimMotionGlobal | null {
  return g.__lim_motion ?? null;
}

function springOvershootCurve(t: number): number {
  const c = Math.max(0, Math.min(1, t));
  const u = 1 - c;
  return 1 - u * u * (1.78 * u - 0.78);
}

function evaluateCubicBezier(x1: number, y1: number, x2: number, y2: number, t: number): number {
  if (t <= 0) return 0;
  if (t >= 1) return 1;
  const cx = 3 * x1;
  const bx = 3 * (x2 - x1) - cx;
  const ax = 1 - cx - bx;
  const cy = 3 * y1;
  const by = 3 * (y2 - y1) - cy;
  const ay = 1 - cy - by;
  let lo = 0;
  let hi = 1;
  let u = t;
  for (let i = 0; i < 8; i++) {
    const x = ((ax * u + bx) * u + cx) * u - t;
    if (Math.abs(x) < 1e-6) break;
    if (x < 0) lo = u;
    else hi = u;
    const dx = (3 * ax * u + 2 * bx) * u + cx;
    if (Math.abs(dx) > 1e-6) {
      const cand = u - x / dx;
      u = cand > lo && cand < hi ? cand : (lo + hi) * 0.5;
    } else {
      u = (lo + hi) * 0.5;
    }
  }
  return ((ay * u + by) * u + cy) * u;
}

function evaluateMockCurve(curve: MotionCurveSpec, t: number): number {
  if (!Number.isFinite(t) || t <= 0) return 0;
  if (t >= 1) return 1;
  if (curve === 'linear') return t;
  if (curve === 'ease') return easeCurve(t);
  if (curve === 'smooth') return smoothCurve(t);
  if (curve === 'cover') return coverCurve(t);
  if (curve === 'springCurve') return springOvershootCurve(t);
  if (typeof curve === 'object' && 'kind' in curve) {
    return evaluateCubicBezier(curve.x1, curve.y1, curve.x2, curve.y2, t);
  }
  return evaluateCubicBezier(curve[0], curve[1], curve[2], curve[3], t);
}

// In-memory mock tween registry used strictly in Bun unit tests when `__lim_motion` is absent.
interface MockTweenDriver {
  readonly id: number;
  step(dtSecs: number, outSettled: MotionSettledEvent[]): boolean;
  isActive(): boolean;
}

let nextMockTweenId = -1;
let nextMockRunId = 1;
const mockTweens = new Map<number, MockTweenDriver>();
const pendingMockSettled: MotionSettledEvent[] = [];

function clearMockSettledFor(id: number): void {
  for (let i = pendingMockSettled.length - 1; i >= 0; i--) {
    if (pendingMockSettled[i]!.controllerId === id) {
      pendingMockSettled.splice(i, 1);
    }
  }
}

/**
 * Advances all in-memory mock tweens (only active when `globalThis.__lim_motion` is absent)
 * by `dtSecs` and dispatches any settled events through `dispatchMotionSettledEvents`.
 * Returns `true` if any mock tween remains active.
 */
export function stepMockTweens(dtSecs: number): boolean {
  const dt = Number.isFinite(dtSecs) && dtSecs > 0 ? dtSecs : 0;
  let anyActive = false;
  for (const drv of mockTweens.values()) {
    if (drv.step(dt, pendingMockSettled)) {
      anyActive = true;
    }
  }
  if (pendingMockSettled.length > 0) {
    const batch = pendingMockSettled.splice(0, pendingMockSettled.length);
    dispatchMotionSettledEvents(batch);
  }
  return anyActive;
}

export function hasActiveMockTweens(): boolean {
  for (const drv of mockTweens.values()) {
    if (drv.isActive()) return true;
  }
  return false;
}

export function resetMockTweens(): void {
  mockTweens.clear();
  pendingMockSettled.length = 0;
}

function buildPivotScaleMatrix(
  sx: number,
  sy: number,
  tx: number,
  ty: number,
  pivotX: number,
  pivotY: number,
): Matrix3 {
  const clampedSx = Math.max(0.001, sx);
  const clampedSy = Math.max(0.001, sy);
  if (
    Math.abs(clampedSx - 1) <= 1e-6 &&
    Math.abs(clampedSy - 1) <= 1e-6 &&
    Math.abs(tx) <= 1e-6 &&
    Math.abs(ty) <= 1e-6
  ) {
    return skia().Matrix.identity();
  }
  if (Math.abs(clampedSx - 1) <= 1e-6 && Math.abs(clampedSy - 1) <= 1e-6) {
    return skia().Matrix.translate(tx, ty);
  }
  const dx = pivotX * (1 - clampedSx) + tx;
  const dy = pivotY * (1 - clampedSy) + ty;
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

function trySetVec4Slot(slot: SlotHandle<'vec4'>, value: Vec4): void {
  try {
    engine().setSlot(slot, value);
  } catch {
    // Engine or slot may already be torn down during shutdown.
  }
}

function vec4Close(a: Vec4, b: Vec4): boolean {
  return (
    Math.abs(a[0] - b[0]) <= TWEEN_CLOSE_EPS &&
    Math.abs(a[1] - b[1]) <= TWEEN_CLOSE_EPS &&
    Math.abs(a[2] - b[2]) <= TWEEN_CLOSE_EPS &&
    Math.abs(a[3] - b[3]) <= TWEEN_CLOSE_EPS
  );
}

function normalizeDelaySecs(raw: number | undefined): number {
  return raw !== undefined && Number.isFinite(raw) && raw > 0 ? raw : 0;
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
        // Mark destroyed strictly AFTER native destroy succeeds so retries recover cleanly.
        api.destroySpring(rawId);
        destroyed = true;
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
        api.destroyElastic(rawId);
        destroyed = true;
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
        api.destroyLiquidLens(rawId);
        destroyed = true;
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
        api.destroyClock(rawId);
        destroyed = true;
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

export function createScalarTweenController(
  scope: Scope,
  slot: SlotHandle<'scalar'>,
  params?: ScalarTweenCreateParams,
): ScalarTweenControllerHandle {
  const api = hostMotion();
  if (
    api !== null &&
    typeof api.createScalarTween === 'function' &&
    typeof api.startScalarTween === 'function' &&
    typeof api.snapScalarTween === 'function' &&
    typeof api.cancelTween === 'function' &&
    typeof api.destroyTween === 'function'
  ) {
    const rawId = api.createScalarTween(slot, params);
    let destroyed = false;
    let activeRunId = 0;
    let pendingCallback: (() => void) | null = null;
    let pendingCallbackRunId = 0;

    const unregListener = registerMotionSettledListener(rawId, (settledRunId) => {
      if (destroyed || pendingCallback === null || settledRunId !== pendingCallbackRunId) {
        return;
      }
      const cb = pendingCallback;
      pendingCallback = null;
      pendingCallbackRunId = 0;
      cb();
    });

    const handle: ScalarTweenControllerHandle = {
      get id(): number | null {
        return destroyed ? null : rawId;
      },
      start(target, opts, onSettled) {
        if (destroyed) return activeRunId;
        pendingCallback = null;
        pendingCallbackRunId = 0;
        const runId = api.startScalarTween!(rawId, target, opts);
        activeRunId = runId;
        api.setCompletion?.(rawId, onSettled !== undefined && api.isActive(rawId) ? runId : 0);
        if (onSettled !== undefined) {
          if (api.isActive(rawId)) {
            pendingCallback = onSettled;
            pendingCallbackRunId = runId;
          } else {
            onSettled();
          }
        }
        return runId;
      },
      snap(value) {
        if (destroyed) return;
        pendingCallback = null;
        pendingCallbackRunId = 0;
        api.snapScalarTween!(rawId, value);
        api.setCompletion?.(rawId, 0);
        activeRunId = api.currentRunId?.(rawId) ?? activeRunId + 1;
      },
      cancel() {
        if (destroyed) return;
        pendingCallback = null;
        pendingCallbackRunId = 0;
        api.cancelTween!(rawId);
        api.setCompletion?.(rawId, 0);
        activeRunId = api.currentRunId?.(rawId) ?? activeRunId + 1;
      },
      current() {
        if (destroyed) return 0;
        return api.getScalarTween?.(rawId) ?? 0;
      },
      currentRunId() {
        if (destroyed) return activeRunId;
        return api.currentRunId?.(rawId) ?? activeRunId;
      },
      isActive() {
        if (destroyed) return false;
        return api.isActive(rawId);
      },
      destroy() {
        if (destroyed) return;
        api.destroyTween!(rawId);
        api.setCompletion?.(rawId, 0);
        destroyed = true;
        pendingCallback = null;
        pendingCallbackRunId = 0;
        unregListener();
      },
    };

    scope.onCleanup(() => {
      handle.destroy();
    });
    return handle;
  }

  // Deterministic in-memory fallback for Bun unit tests without native `__lim_motion`.
  const mockId = nextMockTweenId--;
  let destroyed = false;
  let fromVal = params?.initial ?? 0;
  let toVal = fromVal;
  let curVal = fromVal;
  let curve: MotionCurveSpec = params?.curve ?? 'ease';
  let durationSecs = params?.durationSecs ?? DEFAULT_TWEEN_DURATION_SECS;
  let elapsedSecs = 0;
  let delayRemainingSecs = 0;
  let repeat: 'none' | 'loop' = 'none';
  let active = false;
  let activeRunId = 0;
  let pendingCallback: (() => void) | null = null;
  let pendingCallbackRunId = 0;

  trySetScalarSlot(slot, curVal);

  const unregListener = registerMotionSettledListener(mockId, (settledRunId) => {
    if (destroyed || pendingCallback === null || settledRunId !== pendingCallbackRunId) {
      return;
    }
    const cb = pendingCallback;
    pendingCallback = null;
    pendingCallbackRunId = 0;
    cb();
  });

  mockTweens.set(mockId, {
    id: mockId,
    isActive: () => !destroyed && active,
    step(dtSecs, outSettled) {
      if (destroyed || !active) return false;
      let stepDt = dtSecs;
      if (delayRemainingSecs > 0) {
        if (stepDt < delayRemainingSecs) {
          delayRemainingSecs -= stepDt;
          return true;
        }
        stepDt -= delayRemainingSecs;
        delayRemainingSecs = 0;
      }
      if (repeat === 'loop' && durationSecs > 0) {
        const wrapped = (elapsedSecs + stepDt) % durationSecs;
        elapsedSecs = wrapped;
        const p = evaluateMockCurve(curve, wrapped / durationSecs);
        curVal = fromVal + (toVal - fromVal) * p;
        trySetScalarSlot(slot, curVal);
        return true;
      }
      const nextElapsed = elapsedSecs + stepDt;
      if (durationSecs <= 0 || nextElapsed >= durationSecs) {
        curVal = toVal;
        fromVal = toVal;
        active = false;
        repeat = 'none';
        delayRemainingSecs = 0;
        elapsedSecs = Math.max(0, durationSecs);
        trySetScalarSlot(slot, curVal);
        outSettled.push({ controllerId: mockId, runId: activeRunId });
        return false;
      }
      elapsedSecs = nextElapsed;
      const p = evaluateMockCurve(curve, nextElapsed / durationSecs);
      curVal = fromVal + (toVal - fromVal) * p;
      trySetScalarSlot(slot, curVal);
      return true;
    },
  });

  const handle: ScalarTweenControllerHandle = {
    get id(): number | null {
      return null;
    },
    start(target, opts, onSettled) {
      if (destroyed) return activeRunId;
      pendingCallback = null;
      pendingCallbackRunId = 0;
      clearMockSettledFor(mockId);
      const nextDuration = opts?.durationSecs ?? durationSecs;
      const nextRepeat: 'none' | 'loop' = opts?.repeat === 'loop' ? 'loop' : 'none';
      if (nextRepeat === 'loop' && nextDuration <= 0) {
        throw new Error("InvalidSpec: 'durationSecs' must be > 0 when repeat is 'loop'");
      }
      activeRunId = nextMockRunId++;
      durationSecs = nextDuration;
      if (opts?.curve !== undefined) curve = opts.curve;
      const startVal = opts?.from ?? curVal;
      const delay = normalizeDelaySecs(opts?.delaySecs);
      elapsedSecs = 0;
      const syncImmediate =
        opts?.reducedMotion === true ||
        (durationSecs <= 0 && delay <= 0) ||
        Math.abs(startVal - target) <= TWEEN_CLOSE_EPS;
      if (syncImmediate) {
        fromVal = target;
        toVal = target;
        curVal = target;
        delayRemainingSecs = 0;
        repeat = 'none';
        active = false;
        trySetScalarSlot(slot, target);
        onSettled?.();
      } else {
        fromVal = startVal;
        toVal = target;
        curVal = startVal;
        delayRemainingSecs = delay;
        repeat = nextRepeat;
        active = true;
        if (opts?.from !== undefined) {
          trySetScalarSlot(slot, startVal);
        }
        if (onSettled !== undefined) {
          pendingCallback = onSettled;
          pendingCallbackRunId = activeRunId;
        }
      }
      return activeRunId;
    },
    snap(value) {
      if (destroyed) return;
      pendingCallback = null;
      pendingCallbackRunId = 0;
      clearMockSettledFor(mockId);
      activeRunId = nextMockRunId++;
      fromVal = value;
      toVal = value;
      curVal = value;
      elapsedSecs = 0;
      delayRemainingSecs = 0;
      repeat = 'none';
      active = false;
      trySetScalarSlot(slot, value);
    },
    cancel() {
      if (destroyed) return;
      pendingCallback = null;
      pendingCallbackRunId = 0;
      clearMockSettledFor(mockId);
      activeRunId = nextMockRunId++;
      fromVal = curVal;
      toVal = curVal;
      elapsedSecs = 0;
      delayRemainingSecs = 0;
      repeat = 'none';
      active = false;
    },
    current() {
      return curVal;
    },
    currentRunId() {
      return activeRunId;
    },
    isActive() {
      return !destroyed && active;
    },
    destroy() {
      if (destroyed) return;
      destroyed = true;
      active = false;
      delayRemainingSecs = 0;
      repeat = 'none';
      pendingCallback = null;
      pendingCallbackRunId = 0;
      clearMockSettledFor(mockId);
      mockTweens.delete(mockId);
      unregListener();
    },
  };

  scope.onCleanup(() => {
    handle.destroy();
  });
  return handle;
}

export function createVec4TweenController(
  scope: Scope,
  slot: SlotHandle<'vec4'>,
  params?: Vec4TweenCreateParams,
): Vec4TweenControllerHandle {
  const api = hostMotion();
  if (
    api !== null &&
    typeof api.createVec4Tween === 'function' &&
    typeof api.startVec4Tween === 'function' &&
    typeof api.snapVec4Tween === 'function' &&
    typeof api.cancelTween === 'function' &&
    typeof api.destroyTween === 'function'
  ) {
    const rawId = api.createVec4Tween(slot, params);
    let destroyed = false;
    let activeRunId = 0;
    let pendingCallback: (() => void) | null = null;
    let pendingCallbackRunId = 0;

    const unregListener = registerMotionSettledListener(rawId, (settledRunId) => {
      if (destroyed || pendingCallback === null || settledRunId !== pendingCallbackRunId) {
        return;
      }
      const cb = pendingCallback;
      pendingCallback = null;
      pendingCallbackRunId = 0;
      cb();
    });

    const handle: Vec4TweenControllerHandle = {
      get id(): number | null {
        return destroyed ? null : rawId;
      },
      start(target, opts, onSettled) {
        if (destroyed) return activeRunId;
        pendingCallback = null;
        pendingCallbackRunId = 0;
        const runId = api.startVec4Tween!(rawId, target, opts);
        activeRunId = runId;
        api.setCompletion?.(rawId, onSettled !== undefined && api.isActive(rawId) ? runId : 0);
        if (onSettled !== undefined) {
          if (api.isActive(rawId)) {
            pendingCallback = onSettled;
            pendingCallbackRunId = runId;
          } else {
            onSettled();
          }
        }
        return runId;
      },
      snap(value) {
        if (destroyed) return;
        pendingCallback = null;
        pendingCallbackRunId = 0;
        api.snapVec4Tween!(rawId, value);
        api.setCompletion?.(rawId, 0);
        activeRunId = api.currentRunId?.(rawId) ?? activeRunId + 1;
      },
      cancel() {
        if (destroyed) return;
        pendingCallback = null;
        pendingCallbackRunId = 0;
        api.cancelTween!(rawId);
        api.setCompletion?.(rawId, 0);
        activeRunId = api.currentRunId?.(rawId) ?? activeRunId + 1;
      },
      current() {
        if (destroyed) return [0, 0, 0, 0];
        return api.getVec4Tween?.(rawId) ?? [0, 0, 0, 0];
      },
      currentRunId() {
        if (destroyed) return activeRunId;
        return api.currentRunId?.(rawId) ?? activeRunId;
      },
      isActive() {
        if (destroyed) return false;
        return api.isActive(rawId);
      },
      destroy() {
        if (destroyed) return;
        api.destroyTween!(rawId);
        api.setCompletion?.(rawId, 0);
        destroyed = true;
        pendingCallback = null;
        pendingCallbackRunId = 0;
        unregListener();
      },
    };

    scope.onCleanup(() => {
      handle.destroy();
    });
    return handle;
  }

  const mockId = nextMockTweenId--;
  let destroyed = false;
  let fromVal: Vec4 = params?.initial ? [...params.initial] : [0, 0, 0, 0];
  let toVal: Vec4 = [...fromVal];
  let curVal: Vec4 = [...fromVal];
  let curve: MotionCurveSpec = params?.curve ?? 'ease';
  let durationSecs = params?.durationSecs ?? DEFAULT_TWEEN_DURATION_SECS;
  let elapsedSecs = 0;
  let delayRemainingSecs = 0;
  let repeat: 'none' | 'loop' = 'none';
  let active = false;
  let activeRunId = 0;
  let pendingCallback: (() => void) | null = null;
  let pendingCallbackRunId = 0;

  trySetVec4Slot(slot, curVal);

  const unregListener = registerMotionSettledListener(mockId, (settledRunId) => {
    if (destroyed || pendingCallback === null || settledRunId !== pendingCallbackRunId) {
      return;
    }
    const cb = pendingCallback;
    pendingCallback = null;
    pendingCallbackRunId = 0;
    cb();
  });

  mockTweens.set(mockId, {
    id: mockId,
    isActive: () => !destroyed && active,
    step(dtSecs, outSettled) {
      if (destroyed || !active) return false;
      let stepDt = dtSecs;
      if (delayRemainingSecs > 0) {
        if (stepDt < delayRemainingSecs) {
          delayRemainingSecs -= stepDt;
          return true;
        }
        stepDt -= delayRemainingSecs;
        delayRemainingSecs = 0;
      }
      if (repeat === 'loop' && durationSecs > 0) {
        const wrapped = (elapsedSecs + stepDt) % durationSecs;
        elapsedSecs = wrapped;
        const p = evaluateMockCurve(curve, wrapped / durationSecs);
        curVal = [
          fromVal[0] + (toVal[0] - fromVal[0]) * p,
          fromVal[1] + (toVal[1] - fromVal[1]) * p,
          fromVal[2] + (toVal[2] - fromVal[2]) * p,
          fromVal[3] + (toVal[3] - fromVal[3]) * p,
        ];
        trySetVec4Slot(slot, curVal);
        return true;
      }
      const nextElapsed = elapsedSecs + stepDt;
      if (durationSecs <= 0 || nextElapsed >= durationSecs) {
        curVal = [...toVal];
        fromVal = [...toVal];
        active = false;
        repeat = 'none';
        delayRemainingSecs = 0;
        elapsedSecs = Math.max(0, durationSecs);
        trySetVec4Slot(slot, curVal);
        outSettled.push({ controllerId: mockId, runId: activeRunId });
        return false;
      }
      elapsedSecs = nextElapsed;
      const p = evaluateMockCurve(curve, nextElapsed / durationSecs);
      curVal = [
        fromVal[0] + (toVal[0] - fromVal[0]) * p,
        fromVal[1] + (toVal[1] - fromVal[1]) * p,
        fromVal[2] + (toVal[2] - fromVal[2]) * p,
        fromVal[3] + (toVal[3] - fromVal[3]) * p,
      ];
      trySetVec4Slot(slot, curVal);
      return true;
    },
  });

  const handle: Vec4TweenControllerHandle = {
    get id(): number | null {
      return null;
    },
    start(target, opts, onSettled) {
      if (destroyed) return activeRunId;
      pendingCallback = null;
      pendingCallbackRunId = 0;
      clearMockSettledFor(mockId);
      const nextDuration = opts?.durationSecs ?? durationSecs;
      const nextRepeat: 'none' | 'loop' = opts?.repeat === 'loop' ? 'loop' : 'none';
      if (nextRepeat === 'loop' && nextDuration <= 0) {
        throw new Error("InvalidSpec: 'durationSecs' must be > 0 when repeat is 'loop'");
      }
      activeRunId = nextMockRunId++;
      durationSecs = nextDuration;
      if (opts?.curve !== undefined) curve = opts.curve;
      const startVal: Vec4 = opts?.from ? [...opts.from] : [...curVal];
      const delay = normalizeDelaySecs(opts?.delaySecs);
      elapsedSecs = 0;
      const syncImmediate =
        opts?.reducedMotion === true ||
        (durationSecs <= 0 && delay <= 0) ||
        vec4Close(startVal, target);
      if (syncImmediate) {
        fromVal = [...target];
        toVal = [...target];
        curVal = [...target];
        delayRemainingSecs = 0;
        repeat = 'none';
        active = false;
        trySetVec4Slot(slot, curVal);
        onSettled?.();
      } else {
        fromVal = [...startVal];
        toVal = [...target];
        curVal = [...startVal];
        delayRemainingSecs = delay;
        repeat = nextRepeat;
        active = true;
        if (opts?.from !== undefined) {
          trySetVec4Slot(slot, curVal);
        }
        if (onSettled !== undefined) {
          pendingCallback = onSettled;
          pendingCallbackRunId = activeRunId;
        }
      }
      return activeRunId;
    },
    snap(value) {
      if (destroyed) return;
      pendingCallback = null;
      pendingCallbackRunId = 0;
      clearMockSettledFor(mockId);
      activeRunId = nextMockRunId++;
      fromVal = [...value];
      toVal = [...value];
      curVal = [...value];
      elapsedSecs = 0;
      delayRemainingSecs = 0;
      repeat = 'none';
      active = false;
      trySetVec4Slot(slot, curVal);
    },
    cancel() {
      if (destroyed) return;
      pendingCallback = null;
      pendingCallbackRunId = 0;
      clearMockSettledFor(mockId);
      activeRunId = nextMockRunId++;
      fromVal = [...curVal];
      toVal = [...curVal];
      elapsedSecs = 0;
      delayRemainingSecs = 0;
      repeat = 'none';
      active = false;
    },
    current() {
      return curVal;
    },
    currentRunId() {
      return activeRunId;
    },
    isActive() {
      return !destroyed && active;
    },
    destroy() {
      if (destroyed) return;
      destroyed = true;
      active = false;
      delayRemainingSecs = 0;
      repeat = 'none';
      pendingCallback = null;
      pendingCallbackRunId = 0;
      clearMockSettledFor(mockId);
      mockTweens.delete(mockId);
      unregListener();
    },
  };

  scope.onCleanup(() => {
    handle.destroy();
  });
  return handle;
}

export function createMatrixTweenController(
  scope: Scope,
  slot: SlotHandle<'matrix'>,
  params?: MatrixTweenCreateParams,
): MatrixTweenControllerHandle {
  const api = hostMotion();
  if (
    api !== null &&
    typeof api.createMatrixTween === 'function' &&
    typeof api.startMatrixTween === 'function' &&
    typeof api.snapMatrixTween === 'function' &&
    typeof api.setMatrixTweenPivot === 'function' &&
    typeof api.cancelTween === 'function' &&
    typeof api.destroyTween === 'function'
  ) {
    const rawId = api.createMatrixTween(slot, params);
    let destroyed = false;
    let activeRunId = 0;
    let pendingCallback: (() => void) | null = null;
    let pendingCallbackRunId = 0;

    const unregListener = registerMotionSettledListener(rawId, (settledRunId) => {
      if (destroyed || pendingCallback === null || settledRunId !== pendingCallbackRunId) {
        return;
      }
      const cb = pendingCallback;
      pendingCallback = null;
      pendingCallbackRunId = 0;
      cb();
    });

    const handle: MatrixTweenControllerHandle = {
      get id(): number | null {
        return destroyed ? null : rawId;
      },
      start(target, opts, onSettled) {
        if (destroyed) return activeRunId;
        pendingCallback = null;
        pendingCallbackRunId = 0;
        const runId = api.startMatrixTween!(rawId, target, opts);
        activeRunId = runId;
        api.setCompletion?.(rawId, onSettled !== undefined && api.isActive(rawId) ? runId : 0);
        if (onSettled !== undefined) {
          if (api.isActive(rawId)) {
            pendingCallback = onSettled;
            pendingCallbackRunId = runId;
          } else {
            onSettled();
          }
        }
        return runId;
      },
      snap(value, pivot) {
        if (destroyed) return;
        pendingCallback = null;
        pendingCallbackRunId = 0;
        api.snapMatrixTween!(rawId, value, pivot);
        api.setCompletion?.(rawId, 0);
        activeRunId = api.currentRunId?.(rawId) ?? activeRunId + 1;
      },
      setPivot(pivot) {
        if (destroyed) return;
        api.setMatrixTweenPivot!(rawId, pivot);
      },
      cancel() {
        if (destroyed) return;
        pendingCallback = null;
        pendingCallbackRunId = 0;
        api.cancelTween!(rawId);
        api.setCompletion?.(rawId, 0);
        activeRunId = api.currentRunId?.(rawId) ?? activeRunId + 1;
      },
      current() {
        if (destroyed) return [1, 1, 0, 0];
        return api.getMatrixTween?.(rawId) ?? [1, 1, 0, 0];
      },
      currentRunId() {
        if (destroyed) return activeRunId;
        return api.currentRunId?.(rawId) ?? activeRunId;
      },
      isActive() {
        if (destroyed) return false;
        return api.isActive(rawId);
      },
      destroy() {
        if (destroyed) return;
        api.destroyTween!(rawId);
        api.setCompletion?.(rawId, 0);
        destroyed = true;
        pendingCallback = null;
        pendingCallbackRunId = 0;
        unregListener();
      },
    };

    scope.onCleanup(() => {
      handle.destroy();
    });
    return handle;
  }

  const mockId = nextMockTweenId--;
  let destroyed = false;
  let pivot: Vec2 = params?.pivot ? [params.pivot[0], params.pivot[1]] : [0, 0];
  let fromVal: Vec4 = params?.initial ? [...params.initial] : [1, 1, 0, 0];
  let toVal: Vec4 = [...fromVal];
  let curVal: Vec4 = [...fromVal];
  let curve: MotionCurveSpec = params?.curve ?? 'ease';
  let durationSecs = params?.durationSecs ?? DEFAULT_TWEEN_DURATION_SECS;
  let elapsedSecs = 0;
  let delayRemainingSecs = 0;
  let repeat: 'none' | 'loop' = 'none';
  let active = false;
  let activeRunId = 0;
  let pendingCallback: (() => void) | null = null;
  let pendingCallbackRunId = 0;

  const syncSlot = (): void => {
    trySetMatrixSlot(
      slot,
      buildPivotScaleMatrix(curVal[0], curVal[1], curVal[2], curVal[3], pivot[0], pivot[1]),
    );
  };
  syncSlot();

  const unregListener = registerMotionSettledListener(mockId, (settledRunId) => {
    if (destroyed || pendingCallback === null || settledRunId !== pendingCallbackRunId) {
      return;
    }
    const cb = pendingCallback;
    pendingCallback = null;
    pendingCallbackRunId = 0;
    cb();
  });

  mockTweens.set(mockId, {
    id: mockId,
    isActive: () => !destroyed && active,
    step(dtSecs, outSettled) {
      if (destroyed || !active) return false;
      let stepDt = dtSecs;
      if (delayRemainingSecs > 0) {
        if (stepDt < delayRemainingSecs) {
          delayRemainingSecs -= stepDt;
          return true;
        }
        stepDt -= delayRemainingSecs;
        delayRemainingSecs = 0;
      }
      if (repeat === 'loop' && durationSecs > 0) {
        const wrapped = (elapsedSecs + stepDt) % durationSecs;
        elapsedSecs = wrapped;
        const p = evaluateMockCurve(curve, wrapped / durationSecs);
        curVal = [
          fromVal[0] + (toVal[0] - fromVal[0]) * p,
          fromVal[1] + (toVal[1] - fromVal[1]) * p,
          fromVal[2] + (toVal[2] - fromVal[2]) * p,
          fromVal[3] + (toVal[3] - fromVal[3]) * p,
        ];
        syncSlot();
        return true;
      }
      const nextElapsed = elapsedSecs + stepDt;
      if (durationSecs <= 0 || nextElapsed >= durationSecs) {
        curVal = [...toVal];
        fromVal = [...toVal];
        active = false;
        repeat = 'none';
        delayRemainingSecs = 0;
        elapsedSecs = Math.max(0, durationSecs);
        syncSlot();
        outSettled.push({ controllerId: mockId, runId: activeRunId });
        return false;
      }
      elapsedSecs = nextElapsed;
      const p = evaluateMockCurve(curve, nextElapsed / durationSecs);
      curVal = [
        fromVal[0] + (toVal[0] - fromVal[0]) * p,
        fromVal[1] + (toVal[1] - fromVal[1]) * p,
        fromVal[2] + (toVal[2] - fromVal[2]) * p,
        fromVal[3] + (toVal[3] - fromVal[3]) * p,
      ];
      syncSlot();
      return true;
    },
  });

  const handle: MatrixTweenControllerHandle = {
    get id(): number | null {
      return null;
    },
    start(target, opts, onSettled) {
      if (destroyed) return activeRunId;
      pendingCallback = null;
      pendingCallbackRunId = 0;
      clearMockSettledFor(mockId);
      const nextDuration = opts?.durationSecs ?? durationSecs;
      const nextRepeat: 'none' | 'loop' = opts?.repeat === 'loop' ? 'loop' : 'none';
      if (nextRepeat === 'loop' && nextDuration <= 0) {
        throw new Error("InvalidSpec: 'durationSecs' must be > 0 when repeat is 'loop'");
      }
      activeRunId = nextMockRunId++;
      durationSecs = nextDuration;
      if (opts?.curve !== undefined) curve = opts.curve;
      if (opts?.pivot !== undefined) pivot = [opts.pivot[0], opts.pivot[1]];
      const startVal: Vec4 = opts?.from ? [...opts.from] : [...curVal];
      const delay = normalizeDelaySecs(opts?.delaySecs);
      elapsedSecs = 0;
      const syncImmediate =
        opts?.reducedMotion === true ||
        (durationSecs <= 0 && delay <= 0) ||
        vec4Close(startVal, target);
      if (syncImmediate) {
        fromVal = [...target];
        toVal = [...target];
        curVal = [...target];
        delayRemainingSecs = 0;
        repeat = 'none';
        active = false;
        syncSlot();
        onSettled?.();
      } else {
        fromVal = [...startVal];
        toVal = [...target];
        curVal = [...startVal];
        delayRemainingSecs = delay;
        repeat = nextRepeat;
        active = true;
        if (opts?.from !== undefined || opts?.pivot !== undefined) {
          syncSlot();
        }
        if (onSettled !== undefined) {
          pendingCallback = onSettled;
          pendingCallbackRunId = activeRunId;
        }
      }
      return activeRunId;
    },
    snap(value, nextPivot) {
      if (destroyed) return;
      pendingCallback = null;
      pendingCallbackRunId = 0;
      clearMockSettledFor(mockId);
      activeRunId = nextMockRunId++;
      if (nextPivot !== undefined) pivot = [nextPivot[0], nextPivot[1]];
      fromVal = [...value];
      toVal = [...value];
      curVal = [...value];
      elapsedSecs = 0;
      delayRemainingSecs = 0;
      repeat = 'none';
      active = false;
      syncSlot();
    },
    setPivot(nextPivot) {
      if (destroyed) return;
      pivot = [nextPivot[0], nextPivot[1]];
      syncSlot();
    },
    cancel() {
      if (destroyed) return;
      pendingCallback = null;
      pendingCallbackRunId = 0;
      clearMockSettledFor(mockId);
      activeRunId = nextMockRunId++;
      fromVal = [...curVal];
      toVal = [...curVal];
      elapsedSecs = 0;
      delayRemainingSecs = 0;
      repeat = 'none';
      active = false;
    },
    current() {
      return curVal;
    },
    currentRunId() {
      return activeRunId;
    },
    isActive() {
      return !destroyed && active;
    },
    destroy() {
      if (destroyed) return;
      destroyed = true;
      active = false;
      delayRemainingSecs = 0;
      repeat = 'none';
      pendingCallback = null;
      pendingCallbackRunId = 0;
      clearMockSettledFor(mockId);
      mockTweens.delete(mockId);
      unregListener();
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
      activeCtrl.destroy();
      activeCtrl = null;
    }
  });

  watch(
    scope,
    () => [opts.width(), opts.height()] as const,
    ([w, h]) => {
      if (activeCtrl !== null) {
        activeCtrl.destroy();
        activeCtrl = null;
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
