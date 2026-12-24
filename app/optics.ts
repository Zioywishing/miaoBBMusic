import {
  engine,
  skia,
  SlotKind,
  type NodeHandle,
  type NodeShape,
  type PaintSpec,
  type ReactiveImageFilterHandle,
  type ReactivePaintHandle,
  type SlotHandle,
  type Vec2,
  type Vec4,
  type VisualSpec,
} from '@lim/ui-core';
import {
  createRuntimeShader,
  createShaderPaint,
  createSlot,
  deferDisposeReactive,
  NativeResourcePhase,
  signal,
  type Scope,
} from '@lim/signals-runtime';
import type { InteractionRegistry, PointerDetail, PressDetail } from '@lim/signals-widgets';
import { waves } from './waves';

type Scalar = SlotHandle<SlotKind.Scalar>;
type Vector = SlotHandle<SlotKind.Vec4>;
type Matrix = SlotHandle<SlotKind.Matrix>;

interface Motion {
  createClock(time: Scalar, speed: number): number;
  setClockRunning(id: number, running: boolean): void;
  destroyClock(id: number): void;
  createSpring(
    slot: Scalar,
    params: { stiffness: number; damping: number; initial?: number },
  ): number;
  setSpringTarget(id: number, target: number): void;
  snapSpring(id: number, value: number): void;
  impulseSpring(id: number, dv: number): void;
  destroySpring(id: number): void;
  createLiquidLens(
    geomSlot: Vector,
    params: {
      stiffness: number;
      damping: number;
      stretchFactor?: number;
      x: number;
      y: number;
      width: number;
      height: number;
    },
  ): number;
  setLensTarget(id: number, x: number, y: number, width: number, height: number): void;
  snapLens(id: number, x: number, y: number, width: number, height: number): void;
  impulseLens(id: number, dvx: number, dvy: number, dvw: number, dvh: number): void;
  destroyLiquidLens(id: number): void;
  createElastic(
    matrixSlot: Matrix,
    energySlot: Scalar | null,
    params: {
      pivotX: number;
      pivotY: number;
      stiffnessX: number;
      dampingX: number;
      stiffnessY: number;
      dampingY: number;
      stiffnessPos: number;
      dampingPos: number;
    },
  ): number;
  setElasticTarget(id: number, sx: number, sy: number, tx: number, ty: number): void;
  impulseElastic(id: number, dsx: number, dsy: number, dtx: number, dty: number): void;
  snapElastic(id: number, sx: number, sy: number, tx: number, ty: number): void;
  destroyElastic(id: number): void;
}

interface Glass {
  GLASS_SHADOW_PAD: number;
  compileEffects(): number;
  destroyEffects(id: number): void;
  opticsVectors(
    material: string,
    radius: number,
    tier: string,
    veil?: number,
  ): { opticsA: Vec4; opticsB: Vec4 };
  bindBackdrop(
    id: number,
    spec: { tier: string; material: string; envelope: Vec4; dpr: number },
    slots: Record<string, Vector | Scalar>,
  ): ReactiveImageFilterHandle;
  bindShadow(id: number, slots: Record<string, Vector>): ReactivePaintHandle;
}

const { __lim_motion: motion, __lim_liquid_glass: glass } = globalThis as typeof globalThis & {
  __lim_motion?: Motion;
  __lim_liquid_glass?: Glass;
};

export const BTN_W = 184;
export const BTN_H = 76;
export const SHADOW_PAD = glass?.GLASS_SHADOW_PAD ?? 24;

const LENS_CX = 144;
const LENS_CY = 38;
const LENS_DIAM = 54;
// 20 concurrent slots + token-bucket pacing (4-tap instant burst, 5 waves/s steady) over a 3.2s
// natural lifetime guarantees max 4 + 3.2 * 5 = 20 live waves in any window, so no wave is ever cut off.
const WAVE_COUNT = 20;
const WAVE_LIFE = 3.2;
const WAVE_BURST = 4;
const WAVE_REFILL_RATE = (WAVE_COUNT - WAVE_BURST) / WAVE_LIFE;
const WAVE_MIN_GAP = 0.06;
const envelope: Vec4 = [-4, -4, BTN_W + 4, BTN_H + 4];
const transformEnvelope: Vec4 = [-28, -24, BTN_W + 28, BTN_H + 24];
const shadowRect: Vec4 = [-SHADOW_PAD, -SHADOW_PAD, BTN_W + SHADOW_PAD, BTN_H + SHADOW_PAD];
const shadowEnvelope: Vec4 = [
  -SHADOW_PAD - 28,
  -SHADOW_PAD - 24,
  BTN_W + SHADOW_PAD + 28,
  BTN_H + SHADOW_PAD + 24,
];
const shape: NodeShape = { kind: 'RRect', rect: [0, 0, BTN_W, BTN_H], radius: BTN_H * 0.5 };
const plus: NodeShape = {
  kind: 'Path',
  commands: [
    { op: 'moveTo', x: LENS_CX - 10, y: LENS_CY },
    { op: 'lineTo', x: LENS_CX + 10, y: LENS_CY },
    { op: 'moveTo', x: LENS_CX, y: LENS_CY - 10 },
    { op: 'lineTo', x: LENS_CX, y: LENS_CY + 10 },
  ],
};
const stroke: PaintSpec = {
  style: 'stroke',
  strokeWidth: 2.4,
  strokeCap: 'round',
  color: [1, 1, 1, 0.96],
  antiAlias: true,
};

function tiltForLocal(local?: Vec2 | null): [number, number] {
  if (!local) return [0, 0];
  const dx = Math.max(-1, Math.min(1, (local[0] - BTN_W * 0.5) / (BTN_W * 0.5)));
  const dy = Math.max(-1, Math.min(1, (local[1] - BTN_H * 0.5) / (BTN_H * 0.5)));
  return [dx * 4.5, dy * 3.5];
}

export function optics(
  scope: Scope,
  events: InteractionRegistry,
  viewport: number,
  w: number,
  h: number,
  dpr: number,
  reduced: boolean,
) {
  let buttonNode: NodeHandle | null = null;
  let anchorPos: [number, number] = [w * 0.5, h * 0.5 + 89];

  const time = createSlot(scope, SlotKind.Scalar, 0);
  const anchor = createSlot(scope, SlotKind.Vec4, [anchorPos[0], anchorPos[1], 0, 0]);
  const pointer = createSlot(scope, SlotKind.Vec4, [anchorPos[0], anchorPos[1], 0.25, 0]);
  const touchGlow = createSlot(scope, SlotKind.Scalar, 0);
  const elasticEnergy = createSlot(scope, SlotKind.Scalar, 0);
  const waveSlots = Array.from({ length: WAVE_COUNT }, () =>
    createSlot(scope, SlotKind.Vec4, [0, 0, -10, 0]),
  );
  const waveBirths = Array<number>(WAVE_COUNT).fill(-10);
  let waveTokens = WAVE_BURST;
  let waveTokenTime = 0;
  let lastWaveTime = -10;
  let nextWave = 0;

  // Channel 1 (Native Slot Output): stream viewport pointer [x, y, velGain, contact] at 120Hz in Rust.
  scope.onCleanup(events.bindPointerSlot(pointer.handle));

  const transform = createSlot(scope, SlotKind.Matrix, skia().Matrix.identity());
  const lensGeom = createSlot(scope, SlotKind.Vec4, [
    LENS_CX,
    LENS_CY,
    LENS_DIAM * 0.5,
    LENS_DIAM * 0.5,
  ]);
  const lensLift = createSlot(scope, SlotKind.Scalar, 0);
  // Per-node local pointer light: Rust projects viewport pointer into buttonNode's real local space
  // automatically (viewportMeta.xy = [0, 0]), even during resize or elastic scale!
  const pointerLight = createSlot(scope, SlotKind.Vec4, [52, 8, 0.55, 0]);
  const viewportMeta = createSlot(scope, SlotKind.Vec4, [0, 0, dpr, 0]);

  const skyUniforms: Record<string, { builtin: 'selfSize' } | Scalar | Vector> = {
    size: { builtin: 'selfSize' },
    time: time.handle,
    anchor: anchor.handle,
    pointer: pointer.handle,
    touchGlow: touchGlow.handle,
    elasticEnergy: elasticEnergy.handle,
  };
  for (let i = 0; i < WAVE_COUNT; i++) {
    const slot = waveSlots[i];
    if (slot) {
      skyUniforms[`wave${i}`] = slot.handle;
    }
  }
  const sky = createShaderPaint(scope, {
    effect: createRuntimeShader(scope, waves).handle,
    uniforms: skyUniforms,
  });
  const background: VisualSpec = { content: [{ op: 'shape', paint: sky.handle }] };

  const filter = signal<ReactiveImageFilterHandle | null>(null);
  let shadowPaint: ReactivePaintHandle | null = null;
  let currentDpr = dpr;
  let rebuildBackdrop = (_ratio: number) => {};

  if (glass) {
    const id = glass.compileEffects();
    scope.onResourceDispose(NativeResourcePhase.Effect, () => glass.destroyEffects(id));
    const v = (value: Vec4) => createSlot(scope, SlotKind.Vec4, value).handle;
    const { opticsA, opticsB } = glass.opticsVectors('clear', BTN_H * 0.5 - 1, 'ultra', 0);
    const slots = {
      viewportMeta: viewportMeta.handle,
      trackGeom: v([BTN_W * 0.5, BTN_H * 0.5, BTN_W * 0.5 - 1, BTN_H * 0.5 - 1]),
      lensGeom: lensGeom.handle,
      lensState: v([0.36, 0, 8, 0]),
      lensLift: lensLift.handle,
      orbGeom: v([0, 0, 0, 1]),
      opticsA: v(opticsA),
      opticsB: v(opticsB),
      pointerLight: pointerLight.handle,
      rimColor: v([0.98, 0.99, 1, 1]),
    };

    shadowPaint = glass.bindShadow(id, {
      trackGeom: v([BTN_W * 0.5, BTN_H * 0.5, BTN_W * 0.5 - 1, BTN_H * 0.5 - 1]),
      orbGeom: v([0, 0, 0, 0]),
      meta: v([BTN_H * 0.5 - 1, 0, 0.95, 0]),
    });
    const sp = shadowPaint;
    scope.onResourceDispose(NativeResourcePhase.Reactive, () => skia().destroyReactive(sp));

    rebuildBackdrop = (ratio: number) => {
      const prev = filter();
      const next = glass.bindBackdrop(
        id,
        { tier: 'ultra', material: 'clear', envelope, dpr: ratio },
        slots,
      );
      filter(next);
      if (prev) deferDisposeReactive(prev);
    };
    rebuildBackdrop(dpr);
    scope.onResourceDispose(NativeResourcePhase.Reactive, () => {
      const f = filter();
      if (f) skia().destroyReactive(f);
    });
  }

  const shadowVisual: VisualSpec = {
    hit: 'PassThroughSelf',
    transform: transform.handle,
    transformBounds: { kind: 'Envelope', rect: shadowEnvelope },
    content: shadowPaint
      ? [
          {
            op: 'shape',
            geometry: { kind: 'Rect', rect: shadowRect },
            paint: shadowPaint,
            bounds: { kind: 'Envelope', rect: shadowRect },
          },
        ]
      : [],
  };

  const button = (): VisualSpec => {
    const f = filter();
    return {
      shape,
      hit: 'Opaque',
      transform: transform.handle,
      transformBounds: { kind: 'Envelope', rect: transformEnvelope },
      underlay: f
        ? [
            {
              op: 'backdrop',
              filter: f,
              bounds: { kind: 'Envelope', rect: envelope },
              tileMode: 'Clamp',
            },
          ]
        : [
            {
              op: 'shape',
              geometry: shape,
              paint: { color: [0.1, 0.11, 0.14, 0.94], antiAlias: true },
            },
            {
              op: 'shape',
              geometry: {
                kind: 'RRect',
                rect: [LENS_CX - 27, LENS_CY - 27, LENS_CX + 27, LENS_CY + 27],
                radius: 27,
              },
              paint: { color: [1, 1, 1, 0.14], antiAlias: true },
            },
          ],
      content: [{ op: 'shape', geometry: plus, paint: stroke }],
    };
  };

  const syncAnchorFromSpatial = (): [number, number] => {
    const node = buttonNode;
    if (node) {
      try {
        const rect = engine().withSpatial(viewport, (snap) => snap.worldRect(node));
        if (rect.width > 0 && rect.height > 0) {
          anchorPos = [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5];
          anchor.set([anchorPos[0], anchorPos[1], 0, 0]);
        }
      } catch {
        // Before first layout pass, retain the initial estimate.
      }
    }
    return anchorPos;
  };

  let onPressChange = (_down: boolean, _detail?: PressDetail | null) => {};
  let onPressMove = (_ptr: PointerDetail) => {};
  let click = (_ptr?: PointerDetail | null) => {};
  let reduceMotion = (_reduce: boolean) => {};

  if (motion) {
    const clock = motion.createClock(time.handle, 1);
    scope.onCleanup(() => motion.destroyClock(clock));

    const elastic = motion.createElastic(transform.handle, elasticEnergy.handle, {
      pivotX: BTN_W * 0.5,
      pivotY: BTN_H * 0.5,
      stiffnessX: 460,
      dampingX: 15,
      stiffnessY: 380,
      dampingY: 13.5,
      stiffnessPos: 320,
      dampingPos: 18,
    });
    scope.onCleanup(() => motion.destroyElastic(elastic));

    const droplet = motion.createLiquidLens(lensGeom.handle, {
      stiffness: 410,
      damping: 16,
      stretchFactor: 0.55,
      x: LENS_CX,
      y: LENS_CY,
      width: LENS_DIAM,
      height: LENS_DIAM,
    });
    scope.onCleanup(() => motion.destroyLiquidLens(droplet));

    const liftSpring = motion.createSpring(lensLift.handle, {
      stiffness: 360,
      damping: 18,
      initial: 0,
    });
    scope.onCleanup(() => motion.destroySpring(liftSpring));

    const touchSpring = motion.createSpring(touchGlow.handle, {
      stiffness: 240,
      damping: 24,
      initial: 0,
    });
    scope.onCleanup(() => motion.destroySpring(touchSpring));

    const clearWaves = () => {
      for (let i = 0; i < WAVE_COUNT; i++) {
        waveSlots[i]?.set([0, 0, -10, 0]);
        waveBirths[i] = -10;
      }
      waveTokens = WAVE_BURST;
      waveTokenTime = time.get();
      lastWaveTime = -10;
      nextWave = 0;
    };

    reduceMotion = (reduce: boolean) => {
      reduced = reduce;
      motion.setClockRunning(clock, !reduce);
      if (reduce) {
        motion.snapElastic(elastic, 1, 1, 0, 0);
        motion.snapLens(droplet, LENS_CX, LENS_CY, LENS_DIAM, LENS_DIAM);
        motion.snapSpring(liftSpring, 0);
        motion.snapSpring(touchSpring, 0);
        clearWaves();
      }
    };
    reduceMotion(reduced);

    // Channel 2 (Passive Observation): subscribe ONLY to physical contact transitions (Down/Up/Cancel),
    // incurring ZERO script callbacks on pointer Move or Hover!
    scope.onCleanup(
      events.observePointer(
        (_ev, _dt, pressed) => {
          if (reduced) return;
          motion.setSpringTarget(touchSpring, pressed ? 1 : 0);
        },
        { contact: true },
      ),
    );

    // Channel 3 (Semantic Interaction): exact Down-captured localPos for press & pressMove,
    // exact viewportPos for dispersive tap wave packets.
    onPressChange = (down: boolean, detail?: PressDetail | null) => {
      if (reduced) return;
      if (down) {
        const [tx, ty] = tiltForLocal(detail?.pointer?.localPos);
        motion.setElasticTarget(elastic, 1.055, 0.9, tx, ty);
        motion.setLensTarget(droplet, LENS_CX + tx * 0.8, LENS_CY + ty * 0.8, 59, 49);
        motion.setSpringTarget(liftSpring, 1);
      } else {
        motion.setElasticTarget(elastic, 1, 1, 0, 0);
        motion.setLensTarget(droplet, LENS_CX, LENS_CY, LENS_DIAM, LENS_DIAM);
        motion.setSpringTarget(liftSpring, 0);
      }
    };

    onPressMove = (ptr: PointerDetail) => {
      if (reduced) return;
      const [tx, ty] = tiltForLocal(ptr.localPos);
      motion.setElasticTarget(elastic, 1.055, 0.9, tx, ty);
      motion.setLensTarget(droplet, LENS_CX + tx * 0.8, LENS_CY + ty * 0.8, 59, 49);
    };

    click = (ptr?: PointerDetail | null) => {
      if (reduced) return;
      const [tx, ty] = tiltForLocal(ptr?.localPos);
      const origin = ptr?.viewportPos ?? syncAnchorFromSpatial();
      // Inject physical velocity impulses conserving live position & momentum (zero teleporting).
      motion.impulseElastic(elastic, 0.72, -2.15, tx * 4, 14 + ty * 3);
      motion.impulseLens(droplet, tx * 8, ty * 6, 70, -82);
      motion.impulseSpring(liftSpring, 2.8);
      // Spawn a new wave packet using burst-capable token-bucket pacing; only claim slots whose
      // previous wave has naturally dissipated to zero (never overwrite a live wave).
      const now = time.get();
      if (now < waveTokenTime) {
        waveTokenTime = now;
      }
      waveTokens = Math.min(WAVE_BURST, waveTokens + (now - waveTokenTime) * WAVE_REFILL_RATE);
      waveTokenTime = now;
      if (now - lastWaveTime >= WAVE_MIN_GAP && waveTokens >= 1) {
        for (let offset = 0; offset < WAVE_COUNT; offset++) {
          const idx = (nextWave + offset) % WAVE_COUNT;
          if (now - (waveBirths[idx] ?? -10) >= WAVE_LIFE) {
            waveSlots[idx]?.set([origin[0], origin[1], now, 1]);
            waveBirths[idx] = now;
            waveTokens -= 1;
            lastWaveTime = now;
            nextWave = (idx + 1) % WAVE_COUNT;
            break;
          }
        }
      }
    };
  }

  const attachButton = (node: NodeHandle): (() => void) => {
    buttonNode = node;
    const unbindLocal = events.bindLocalPointerSlot(node, pointerLight.handle);
    return () => {
      unbindLocal();
      if (buttonNode === node) {
        buttonNode = null;
      }
    };
  };

  const resize = (nextW: number, nextH: number, ratio: number) => {
    anchorPos = [nextW * 0.5, nextH * 0.5 + 89];
    anchor.set([anchorPos[0], anchorPos[1], 0, 0]);
    viewportMeta.set([0, 0, ratio, 0]);
    if (ratio !== currentDpr) {
      currentDpr = ratio;
      rebuildBackdrop(ratio);
    }
  };

  return {
    background,
    shadowVisual,
    button,
    attachButton,
    resize,
    reduceMotion,
    onPressChange,
    onPressMove,
    click,
  };
}
