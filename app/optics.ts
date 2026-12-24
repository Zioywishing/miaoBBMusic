import {
  skia,
  SlotKind,
  type SlotHandle,
  type ReactiveImageFilterHandle,
  type Vec4,
  type VisualSpec,
  type PaintSpec,
  type NodeShape,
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
import { waves } from './waves';

type Scalar = SlotHandle<SlotKind.Scalar>;
type Vector = SlotHandle<SlotKind.Vec4>;
interface Motion {
  createClock(time: Scalar, speed: number): number;
  setClockRunning(id: number, running: boolean): void;
  destroyClock(id: number): void;
  createHero(
    matrix: SlotHandle<SlotKind.Matrix>,
    progress: Scalar,
    params: { stiffness: number; damping: number },
  ): number;
  setHeroState(id: number, src: Vec4, dst: Vec4, target: number, initial?: number): void;
  destroyHero(id: number): void;
}
interface Glass {
  compileEffects(): number;
  destroyEffects(id: number): void;
  opticsVectors(
    material: string,
    radius: number,
    tier: string,
    veil: number,
  ): { opticsA: Vec4; opticsB: Vec4 };
  bindBackdrop(
    id: number,
    spec: { tier: string; material: string; envelope: Vec4; dpr: number },
    slots: Record<string, Vector | Scalar>,
  ): ReactiveImageFilterHandle;
}
const { __lim_motion: motion, __lim_liquid_glass: glass } = globalThis as typeof globalThis & {
  __lim_motion?: Motion;
  __lim_liquid_glass?: Glass;
};

const rest: Vec4 = [0, 0, 176, 80];
const compressed: Vec4 = [8, 8, 160, 66];
const envelope: Vec4 = [-4, -4, 180, 84];
const shape: NodeShape = { kind: 'RRect', rect: rest, radius: 40 };
const plus: NodeShape = {
  kind: 'Path',
  commands: [
    { op: 'moveTo', x: 124, y: 40 },
    { op: 'lineTo', x: 146, y: 40 },
    { op: 'moveTo', x: 135, y: 29 },
    { op: 'lineTo', x: 135, y: 51 },
  ],
};
const stroke: PaintSpec = {
  style: 'stroke',
  strokeWidth: 2.6,
  strokeCap: 'round',
  color: [1, 1, 1, 1],
  antiAlias: true,
};

export function optics(scope: Scope, dpr: number, reduced: boolean) {
  const time = createSlot(scope, SlotKind.Scalar, 0);
  const pulse = createSlot(scope, SlotKind.Scalar, -10);
  const transform = createSlot(scope, SlotKind.Matrix, skia().Matrix.identity());
  const progress = createSlot(scope, SlotKind.Scalar, 0);
  const sky = createShaderPaint(scope, {
    effect: createRuntimeShader(scope, waves).handle,
    uniforms: { size: { builtin: 'selfSize' }, time: time.handle, pulse: pulse.handle },
  });
  const background: VisualSpec = { content: [{ op: 'shape', paint: sky.handle }] };
  const filter = signal<ReactiveImageFilterHandle | null>(null);
  let density = (_ratio: number) => {};
  if (glass) {
    const id = glass.compileEffects();
    scope.onResourceDispose(NativeResourcePhase.Effect, () => glass.destroyEffects(id));
    const v = (value: Vec4) => createSlot(scope, SlotKind.Vec4, value).handle;
    const { opticsA, opticsB } = glass.opticsVectors('clear', 39, 'balanced', 0.15);
    const meta = createSlot(scope, SlotKind.Vec4, [0, 0, dpr, 0]);
    const slots = {
      viewportMeta: meta.handle,
      trackGeom: v([88, 40, 87, 39]),
      lensGeom: v([135, 40, 28, 28]),
      lensState: v([0, 0, 6, 0]),
      lensLift: progress.handle,
      orbGeom: v([0, 0, 0, 1]),
      opticsA: v(opticsA),
      opticsB: v(opticsB),
      pointerLight: v([124, 2, 0.6, 0]),
      rimColor: v([0.92, 0.98, 1, 1]),
    };
    density = (ratio: number) => {
      const prev = filter();
      const next = glass.bindBackdrop(
        id,
        { tier: 'balanced', material: 'clear', envelope, dpr: ratio },
        slots,
      );
      meta.set([0, 0, ratio, 0]);
      filter(next);
      if (prev) deferDisposeReactive(prev);
    };
    density(dpr);
    scope.onResourceDispose(NativeResourcePhase.Reactive, () => {
      const f = filter();
      if (f) skia().destroyReactive(f);
    });
  }
  const button = (): VisualSpec => {
    const f = filter();
    return {
      shape,
      hit: 'Opaque',
      transform: transform.handle,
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
              paint: { color: [0.09, 0.11, 0.26, 0.95], antiAlias: true },
            },
            {
              op: 'shape',
              geometry: { kind: 'RRect', rect: [107, 12, 163, 68], radius: 28 },
              paint: { color: [1, 1, 1, 0.15], antiAlias: true },
            },
          ],
      content: [
        {
          op: 'shape',
          geometry: { kind: 'RRect', rect: [1, 1, 175, 79], radius: 39 },
          paint: { style: 'stroke', strokeWidth: 1, color: [0.89, 0.94, 1, 0.33], antiAlias: true },
        },
        { op: 'shape', geometry: plus, paint: stroke },
      ],
    };
  };
  let onPressChange = (_down: boolean) => {};
  let click = () => {};
  let reduceMotion = (_reduce: boolean) => {};
  if (motion) {
    const clock = motion.createClock(time.handle, 1);
    scope.onCleanup(() => motion.destroyClock(clock));
    const spring = motion.createHero(transform.handle, progress.handle, {
      stiffness: 465,
      damping: 17,
    });
    scope.onCleanup(() => motion.destroyHero(spring));
    reduceMotion = (reduce: boolean) => {
      reduced = reduce;
      motion.setClockRunning(clock, !reduce);
      if (reduce) {
        motion.setHeroState(spring, rest, compressed, 0, 0);
        pulse.set(-10);
      }
    };
    reduceMotion(reduced);
    onPressChange = (down: boolean) => {
      if (!reduced) motion.setHeroState(spring, rest, compressed, down ? 1 : 0);
    };
    click = () => {
      if (reduced) return;
      // A fast tap can finish between two frames. Give it a visible release.
      if (progress.get() < 0.6) motion.setHeroState(spring, rest, compressed, 0, 0.6);
      pulse.set(time.get());
    };
  }
  return { background, button, density, reduceMotion, onPressChange, click };
}
