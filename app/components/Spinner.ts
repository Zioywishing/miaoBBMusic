/**
 * Unified SkSL circular arc loading spinner (`Spinner`).
 *
 * Driven directly by native `createClockController` (`FrameClock` -> `u_phase` slot)
 * with zero per-frame JS re-entry. Stops the clock whenever `active() === false` or
 * `reduced() === true` so zero idle wakeups occur.
 *
 * Strictly zero store/feature/layout/page/router imports.
 */

import { HitMode, SlotKind, taffy } from '@lim/ui-core';
import type { Color4f, TaffyStyle, TaffyStyleFull, VisualSpec } from '@lim/ui-core';
import {
  LimNode,
  computed,
  createDerivedSlot,
  createRuntimeShader,
  createShaderPaint,
  createSlot,
  fixed,
  readProp,
  readPropOr,
  untrack,
  watch,
  type Accessor,
  type LimChild,
  type Prop,
  type Scope,
} from '@lim/signals-runtime';
import { envelopeBounds, shapeOp } from '@lim/signals-widgets';
import { createClockController } from '../native/motion';
import { color4f, type ThemePalette } from '../theme/tokens';
import { sanitizeNonNegative } from '../utils/collections';
import { isReactiveAccessor, mergeTaffyStyle } from './Flex';

export interface SpinnerProps {
  readonly size?: Prop<number | undefined> | undefined;
  readonly strokeWidth?: Prop<number | undefined> | undefined;
  readonly color?: Prop<Color4f | undefined> | undefined;
  readonly palette: Prop<ThemePalette>;
  readonly active?: Accessor<boolean> | undefined;
  readonly reduced: Accessor<boolean>;
  readonly style?: Prop<TaffyStyle | undefined> | undefined;
}

const DEFAULT_SIZE = 24;
const MIN_SIZE = 8;
const SPINNER_STATIC_PHASE = 0.375;
const SPINNER_TURNS_PER_SEC = 1 / 0.96;

// 270-degree circular arc spinner driven by Rust `FrameClock` (`u_phase`) at arbitrary `u_size`/`u_stroke`.
const SPINNER_SKSL = `
uniform float4 u_color;
uniform float u_phase;
uniform float u_size;
uniform float u_stroke;

half4 main(float2 coord) {
    float halfSize = u_size * 0.5;
    float halfStroke = max(0.5, u_stroke * 0.5);
    float edge0 = max(0.05, halfStroke - 0.45);
    float edge1 = halfStroke + 0.45;
    float radius = max(1.0, halfSize - halfStroke - 0.5);
    float2 p = coord - float2(halfSize, halfSize);
    float dist = length(p);
    float ring = 1.0 - smoothstep(edge0, edge1, abs(dist - radius));
    if (ring <= 0.001) {
        return half4(0.0);
    }
    float angle = atan(p.y, p.x);
    float norm = fract(angle / 6.28318530718 - u_phase);
    float arc = 1.0 - smoothstep(0.73, 0.77, norm);
    float a0 = u_phase * 6.28318530718;
    float a1 = a0 + 4.71238898038;
    float2 c0 = float2(cos(a0), sin(a0)) * radius;
    float2 c1 = float2(cos(a1), sin(a1)) * radius;
    float cap0 = 1.0 - smoothstep(edge0, edge1, length(p - c0));
    float cap1 = 1.0 - smoothstep(edge0, edge1, length(p - c1));
    float mask = max(ring * arc, max(cap0, cap1));
    float out_a = clamp(u_color.a * mask, 0.0, 1.0);
    return half4(half3(u_color.rgb * out_a), half(out_a));
}
`;

export function Spinner(scope: Scope, props: SpinnerProps): LimChild {
  const resolvedSize = computed<number>(() =>
    Math.max(MIN_SIZE, sanitizeNonNegative(readPropOr(props.size, DEFAULT_SIZE), DEFAULT_SIZE)),
  );
  const resolvedStroke = computed<number>(() => {
    const explicit = readProp(props.strokeWidth);
    if (explicit !== undefined && Number.isFinite(explicit) && explicit > 0) {
      return explicit;
    }
    const sz = resolvedSize();
    return Math.max(2, Math.min(3.5, sz * 0.1));
  });
  const resolvedColor = computed<Color4f>(() => {
    const explicit = readProp(props.color);
    if (explicit !== undefined) return explicit;
    return color4f(readProp(props.palette).muted);
  });

  const phaseSlot = createSlot(scope, SlotKind.Scalar, SPINNER_STATIC_PHASE);
  const sizeSlot = createDerivedSlot(scope, SlotKind.Scalar, () => resolvedSize());
  const strokeSlot = createDerivedSlot(scope, SlotKind.Scalar, () => resolvedStroke());
  const colorSlot = createDerivedSlot(scope, SlotKind.Vec4, () => {
    const c = resolvedColor();
    return [c[0], c[1], c[2], c[3]] as const;
  });

  const clock = createClockController(scope, phaseSlot.handle, SPINNER_TURNS_PER_SEC);
  const effect = createRuntimeShader(scope, SPINNER_SKSL);
  const paint = createShaderPaint(scope, {
    effect: effect.handle,
    uniforms: {
      u_color: colorSlot.handle,
      u_phase: phaseSlot.handle,
      u_size: sizeSlot.handle,
      u_stroke: strokeSlot.handle,
    },
  });

  const shouldRun = computed<boolean>(() => (props.active?.() ?? true) && !props.reduced());

  const syncClock = (running: boolean): void => {
    clock.setRunning(running);
    if (!running && !phaseSlot.disposed) {
      phaseSlot.set(SPINNER_STATIC_PHASE);
    }
  };

  syncClock(untrack(shouldRun));
  watch(scope, shouldRun, syncClock);

  const buildStyle = (): TaffyStyleFull => {
    const t = taffy();
    const st = t.Style.default();
    const extra = readProp(props.style);
    mergeTaffyStyle(st, extra);

    const sz = resolvedSize();
    if (extra?.flexShrink === undefined) {
      st.flexShrink = 0;
    }
    if (extra?.size?.width === undefined) {
      st.size.width = t.Dimension.length(sz);
    }
    if (extra?.size?.height === undefined) {
      st.size.height = t.Dimension.length(sz);
    }
    return st;
  };

  const buildVisual = (): VisualSpec => {
    const sz = resolvedSize();
    return {
      hit: HitMode.IgnoreSubtree,
      content: [
        shapeOp(paint.handle, {
          bounds: envelopeBounds([0, 0, sz, sz]),
        }),
      ],
    };
  };

  const reactiveSize = isReactiveAccessor(props.size);
  const reactiveStyle = reactiveSize || isReactiveAccessor(props.style);

  return LimNode({
    style: reactiveStyle ? computed(buildStyle) : fixed(buildStyle()),
    visual: reactiveSize ? computed(buildVisual) : fixed(buildVisual()),
  });
}
