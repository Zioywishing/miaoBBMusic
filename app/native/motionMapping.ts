/** Configure a retained numeric mapping on layout changes. Only native slots move between frames. */
import { engine, type SlotHandle } from '@lim/ui-core';
import { effect, NativeResourcePhase, type Scope } from '@lim/signals-runtime';
import { coverCurve, easeCurve, smoothCurve } from '../theme/motion';

type Input = SlotHandle<'scalar' | 'vec2' | 'vec4'>;
type Output = SlotHandle<'scalar' | 'vec2' | 'vec4' | 'matrix'>;
type Curve = 'linear' | 'smooth' | 'ease' | 'cover';
type Op =
  | 'read'
  | 'constant'
  | 'abs'
  | 'floor'
  | 'round'
  | 'trunc'
  | 'add'
  | 'sub'
  | 'mul'
  | 'div'
  | 'max'
  | 'min'
  | 'select'
  | 'clamp'
  | 'lerp'
  | Curve
  | 'stops';

interface MappingSpec {
  inputs: [Input, number][];
  ops: [Op, ...number[]][];
  outputs: [Output, ...number[]][];
}

interface MappingApi {
  bindMapping(spec: MappingSpec): number;
  replaceMapping(id: number, spec: MappingSpec): void;
  unbindMapping(id: number): void;
}

export type MotionValue = number | { readonly index: number; readonly owner: MotionMappingBuilder };

export class MotionMappingBuilder {
  readonly spec: MappingSpec = { inputs: [], ops: [], outputs: [] };
  private push(op: Op, ...args: number[]): MotionValue {
    return { owner: this, index: this.spec.ops.push([op, ...args]) - 1 };
  }
  private ref(v: MotionValue): number {
    if (typeof v === 'number') return this.spec.ops.push(['constant', v]) - 1;
    if (v.owner !== this) throw new Error('Expression belongs to a different mapping');
    return v.index;
  }
  read(slot: Input, channel = 0): MotionValue {
    return this.push('read', this.spec.inputs.push([slot, channel]) - 1);
  }
  abs(a: MotionValue) {
    return this.push('abs', this.ref(a));
  }
  round(a: MotionValue) {
    return this.push('round', this.ref(a));
  }
  floor(a: MotionValue) {
    return this.push('floor', this.ref(a));
  }
  trunc(a: MotionValue) {
    return this.push('trunc', this.ref(a));
  }
  add(a: MotionValue, b: MotionValue) {
    return this.push('add', this.ref(a), this.ref(b));
  }
  sub(a: MotionValue, b: MotionValue) {
    return this.push('sub', this.ref(a), this.ref(b));
  }
  mul(a: MotionValue, b: MotionValue) {
    return this.push('mul', this.ref(a), this.ref(b));
  }
  div(a: MotionValue, b: MotionValue) {
    return this.push('div', this.ref(a), this.ref(b));
  }
  min(a: MotionValue, b: MotionValue) {
    return this.push('min', this.ref(a), this.ref(b));
  }
  max(a: MotionValue, b: MotionValue) {
    return this.push('max', this.ref(a), this.ref(b));
  }
  clamp(a: MotionValue, lo: MotionValue, hi: MotionValue) {
    return this.push('clamp', this.ref(a), this.ref(lo), this.ref(hi));
  }
  lerp(from: MotionValue, to: MotionValue, t: MotionValue) {
    return this.push('lerp', this.ref(from), this.ref(to), this.ref(t));
  }
  select(test: MotionValue, positive: MotionValue, otherwise: MotionValue) {
    return this.push('select', this.ref(test), this.ref(positive), this.ref(otherwise));
  }
  curve(t: MotionValue, curve: Curve) {
    return this.push(curve, this.ref(t));
  }
  stops(t: MotionValue, points: readonly (readonly [number, number])[]) {
    return this.push('stops', this.ref(t), ...points.flat());
  }
  write(slot: Output, ...values: MotionValue[]): void {
    this.spec.outputs.push([slot, ...values.map((value) => this.ref(value))]);
  }
}

const mockBindings = new Set<() => void>();

/** Deterministic sampling for the Bun test engine only. */
export function flushMockMappings(): void {
  for (const sample of mockBindings) sample();
}

function sampleMock(spec: MappingSpec): void {
  const values: number[] = [];
  for (const [op, ...args] of spec.ops) {
    const x = args[0]!;
    const a = values[x]!;
    const b = values[args[1]!]!;
    const c = values[args[2]!]!;
    let value: number;
    switch (op) {
      case 'constant':
        value = x;
        break;
      case 'read': {
        const [slot, channel] = spec.inputs[x]!;
        const input = engine().getSlot(slot);
        value = typeof input === 'number' ? input : input[channel]!;
        break;
      }
      case 'abs':
        value = Math.abs(a);
        break;
      case 'round':
        value = Math.sign(a) * Math.round(Math.abs(a));
        break;
      case 'floor':
        value = Math.floor(a);
        break;
      case 'trunc':
        value = Math.trunc(a);
        break;
      case 'add':
        value = a + b;
        break;
      case 'sub':
        value = a - b;
        break;
      case 'mul':
        value = a * b;
        break;
      case 'div':
        value = a / b;
        break;
      case 'min':
        value = Math.min(a, b);
        break;
      case 'max':
        value = Math.max(a, b);
        break;
      case 'select':
        value = a > 0 ? b : c;
        break;
      case 'clamp':
        value = Math.max(b, Math.min(c, a));
        break;
      case 'lerp':
        value = c === 1 ? b : a + (b - a) * c;
        break;
      case 'linear':
        value = Math.max(0, Math.min(1, a));
        break;
      case 'smooth':
        value = smoothCurve(a);
        break;
      case 'ease':
        value = easeCurve(a);
        break;
      case 'cover':
        value = coverCurve(a);
        break;
      case 'stops': {
        value = args[2]!;
        for (let i = 3; i < args.length && a > args[i - 2]!; i += 2) {
          const t = Math.min(1, (a - args[i - 2]!) / (args[i]! - args[i - 2]!));
          value = args[i - 1]! + (args[i + 1]! - args[i - 1]!) * t;
        }
        break;
      }
    }
    if (!Number.isFinite(value)) throw new Error('Non-finite mapping result');
    values.push(value);
  }
  for (const [slot, ...refs] of spec.outputs) {
    const [a, b, c, d, e, f] = refs.map((i) => values[i]!);
    switch (slot.kind) {
      case 'scalar':
        engine().setSlot(slot, a!);
        break;
      case 'vec2':
        engine().setSlot(slot, [a!, b!]);
        break;
      case 'vec4':
        engine().setSlot(slot, [a!, b!, c!, d!]);
        break;
      case 'matrix':
        engine().setSlot(slot, [a!, b!, c!, d!, e!, f!, 0, 0, 1]);
        break;
    }
  }
}

export function bindMotionMapping(scope: Scope, describe: (m: MotionMappingBuilder) => void): void {
  const api = (globalThis as unknown as { __lim_motion?: MappingApi }).__lim_motion;
  const native = typeof api?.bindMapping === 'function';
  if (!native && typeof Bun === 'undefined')
    throw new Error('LIM motion mapping adapter is missing');
  let id: number | undefined;
  let current: MappingSpec;
  const sample = () => sampleMock(current);
  scope.onResourceDispose(NativeResourcePhase.Reactive, () => {
    if (id !== undefined) {
      api!.unbindMapping(id);
      id = undefined;
    }
    mockBindings.delete(sample);
  });
  effect(scope, () => {
    const builder = new MotionMappingBuilder();
    describe(builder);
    current = builder.spec;
    if (native) {
      if (id === undefined) id = api!.bindMapping(current);
      else api!.replaceMapping(id, current);
    } else {
      mockBindings.add(sample);
      sample();
    }
  });
}
