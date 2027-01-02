/**
 * GPU finite-support dual-layer analytical SDF outer elevation shadow (`ElevationShadow`).
 *
 * Uses `@lim/signals-runtime` `createRuntimeShader` + `createShaderPaint` + `Slot<Vec4>` with
 * zero `PictureRecorder` overhead and zero per-frame JS re-entry on 120Hz dynamic slots.
 *
 * Optical invariants:
 * - `outside_mask = smoothstep(0.0, 0.5 / dpr, d_here)` keeps the interior 100% transparent so glass
 *   refraction behind `GlassSurface` / `NavigationBar` / `SearchTransitionOverlay` is never tinted.
 * - Dual-layer presets match exact `0.4.0` light/dark elevation tokens:
 *   - `'small'`: light `(8, 24, 0.08) + (2, 6, 0.04)`, dark `(8, 24, 0.44) + (1, 2, 0.28)`
 *   - `'large'`: light `(20, 48, 0.14) + (4, 12, 0.06)`, dark `(20, 48, 0.58) + (2, 6, 0.36)`
 * - C2 quintic finite support hits exact `0.000` alpha strictly inside the padded draw quad
 *   (`pad = 36dp` for `'small'`, `72dp` for `'large'`), preventing any hard clip boundary.
 */

import { ClipScope, HitMode, NodeShapeKind, SlotKind, taffy } from '@lim/ui-core';
import type {
  Matrix3,
  SlotHandle,
  TaffyStyle,
  TaffyStyleFull,
  Vec4,
  VisualSpec,
} from '@lim/ui-core';
import {
  LimNode,
  computed,
  createDerivedSlot,
  createRuntimeShader,
  createShaderPaint,
  createSlot,
  readProp,
  readPropOr,
  type LimChild,
  type Prop,
  type Scope,
} from '@lim/signals-runtime';
import { envelopeBounds, shapeOp } from '@lim/signals-widgets';
import { sanitizeNonNegative } from '../utils/collections';
import { mergeTaffyStyle } from './Flex';

export type ElevationLevel = 'small' | 'large' | 'thumb';

export interface ElevationShadowLayer {
  readonly offsetY: number;
  readonly blur: number;
  readonly alpha: number;
}

export interface ElevationShadowSpec {
  readonly ambient: ElevationShadowLayer;
  readonly contact: ElevationShadowLayer;
  readonly pad: number;
}

export interface ElevationShadowProps {
  /** Elevation preset: `'small'` (floating pills/buttons/popovers) or `'large'` (modals/sheets). */
  readonly level?: Prop<ElevationLevel | undefined> | undefined;
  /** Dark theme flag (`true` = dark alphas, `false` = light alphas). */
  readonly dark: Prop<boolean>;
  /** Caster width (and envelope width when `rectSlot` is used) in logical dp. */
  readonly width: Prop<number>;
  /** Caster height (and envelope height when `rectSlot` is used) in logical dp. */
  readonly height: Prop<number>;
  /** Static/reactive corner radius in logical dp (`< 0` = capsule `min(w, h) * 0.5`). */
  readonly radius?: Prop<number | undefined> | undefined;
  /** Optional 120Hz dynamic caster rect `[x, y, w, h]` slot (scaled by `spaceScale`). */
  readonly rectSlot?: SlotHandle<'vec4'> | undefined;
  /** Optional 120Hz dynamic corner radius scalar slot (scaled by `spaceScale`; `< 0` = capsule). */
  readonly radiusSlot?: SlotHandle<'scalar'> | undefined;
  /** Optional static/reactive opacity multiplier in `0..1` (ignored when `opacitySlot` is set). */
  readonly opacity?: Prop<number | undefined> | undefined;
  /** Optional 120Hz dynamic opacity scalar slot in `0..1` (sampled inside SkSL, zero SaveLayer). */
  readonly opacitySlot?: SlotHandle<'scalar'> | undefined;
  readonly dpr?: Prop<number | undefined> | undefined;
  /** Optional coordinate scale factor for `rectSlot`/`radiusSlot` and node `transform` (default `1`). */
  readonly spaceScale?: Prop<number | undefined> | undefined;
  /** Optional static/reactive local transform matrix (ignored when `transformSlot` is set). */
  readonly transform?: Prop<Matrix3 | undefined> | undefined;
  /** Optional 120Hz dynamic local transform matrix slot (e.g. `GlassSurface` `translationSlot`). */
  readonly transformSlot?: SlotHandle<'matrix'> | undefined;
  /** Optional extra Taffy style overrides (defaults to absolute `left: 0, top: 0`). */
  readonly style?: Prop<TaffyStyle | undefined> | undefined;
}

const SMALL_LIGHT: ElevationShadowSpec = Object.freeze({
  ambient: Object.freeze({ offsetY: 8, blur: 24, alpha: 0.08 }),
  contact: Object.freeze({ offsetY: 2, blur: 6, alpha: 0.04 }),
  pad: 36,
});

const SMALL_DARK: ElevationShadowSpec = Object.freeze({
  ambient: Object.freeze({ offsetY: 8, blur: 24, alpha: 0.44 }),
  contact: Object.freeze({ offsetY: 1, blur: 2, alpha: 0.28 }),
  pad: 36,
});

const LARGE_LIGHT: ElevationShadowSpec = Object.freeze({
  ambient: Object.freeze({ offsetY: 20, blur: 48, alpha: 0.14 }),
  contact: Object.freeze({ offsetY: 4, blur: 12, alpha: 0.06 }),
  pad: 72,
});

const LARGE_DARK: ElevationShadowSpec = Object.freeze({
  ambient: Object.freeze({ offsetY: 20, blur: 48, alpha: 0.58 }),
  contact: Object.freeze({ offsetY: 2, blur: 6, alpha: 0.36 }),
  pad: 72,
});

const THUMB: ElevationShadowSpec = Object.freeze({
  ambient: Object.freeze({ offsetY: 1, blur: 4, alpha: 0.48 }),
  contact: Object.freeze({ offsetY: 0, blur: 0, alpha: 0 }),
  pad: 6,
});

export function resolveElevationShadowSpec(
  level: ElevationLevel,
  dark: boolean,
): ElevationShadowSpec {
  if (level === 'thumb') return THUMB;
  if (level === 'large') {
    return dark ? LARGE_DARK : LARGE_LIGHT;
  }
  return dark ? SMALL_DARK : SMALL_LIGHT;
}

const LIGHT_SHADOW_RGB: readonly [number, number, number] = Object.freeze([
  15 / 255,
  23 / 255,
  42 / 255,
]); // #0f172a matching 6d8dfca:src/controls.rs / src/components.rs
const DARK_SHADOW_RGB: readonly [number, number, number] = Object.freeze([0, 0, 0]);

export const ELEVATION_SHADOW_SKSL = `
uniform float4 u_rect;    // (x, y, w, h) in node local coordinates (scaled by u_meta.x)
uniform float  u_radius;  // corner radius in same coordinate space (< 0.0 => capsule min(w, h) * 0.5)
uniform float  u_opacity; // overall opacity multiplier in [0, 1]
uniform float4 u_meta;    // (space_scale, shadow_r, shadow_g, shadow_b)
uniform float4 u_layer1;  // ambient: (offset_y_dp, blur_dp, alpha, device_pixel_ratio)
uniform float4 u_layer2;  // contact: (offset_y_dp, blur_dp, alpha, 0)

float quintic(float t) {
    float c = clamp(t, 0.0, 1.0);
    return c * c * c * (c * (c * 6.0 - 15.0) + 10.0);
}

float sdRoundRect(float2 p, float2 half_size, float r) {
    float rr = clamp(r, 0.0, min(half_size.x, half_size.y));
    float2 q = abs(p) - (half_size - float2(rr));
    return length(max(q, float2(0.0))) + min(max(q.x, q.y), 0.0) - rr;
}

float shadowLayerCov(float2 p_dp, float2 center_dp, float2 half_dp, float r_dp, float dy, float blur) {
    float R = max(blur, 0.5);
    float d = sdRoundRect(p_dp - (center_dp + float2(0.0, dy)), half_dp, r_dp);
    float u = clamp((d + 0.9 * R) / (1.9 * R), 0.0, 1.0);
    return 1.0 - quintic(u);
}

half4 main(float2 coord) {
    float s = max(u_meta.x, 1.0);
    float4 rect_dp = u_rect / s;
    if (rect_dp.z <= 0.5 || rect_dp.w <= 0.5 || u_opacity <= 0.001) {
        return half4(0.0);
    }
    float2 coord_dp = coord / s;
    float2 half_dp = rect_dp.zw * 0.5;
    float2 center_dp = rect_dp.xy + half_dp;
    float r_dp = u_radius < 0.0
        ? min(half_dp.x, half_dp.y)
        : clamp(u_radius / s, 0.0, min(half_dp.x, half_dp.y));

    float d_here = sdRoundRect(coord_dp - center_dp, half_dp, r_dp);
    if (d_here <= 0.0) return half4(0.0);
    float dpr = u_layer1.w;
    float outside_mask = smoothstep(0.0, 0.5 / dpr, d_here);

    float a1 = clamp(u_layer1.z * shadowLayerCov(coord_dp, center_dp, half_dp, r_dp, u_layer1.x, u_layer1.y), 0.0, 1.0);
    float a2 = u_layer2.z <= 0.0 ? 0.0 : clamp(u_layer2.z * shadowLayerCov(coord_dp, center_dp, half_dp, r_dp, u_layer2.x, u_layer2.y), 0.0, 1.0);
    float combined = 1.0 - (1.0 - a1) * (1.0 - a2);
    float alpha = clamp(combined * outside_mask * clamp(u_opacity, 0.0, 1.0), 0.0, 1.0);
    return half4(half3(u_meta.yzw * alpha), half(alpha));
}
`;

export function ElevationShadow(scope: Scope, props: ElevationShadowProps): LimChild {
  const levelVal = (): ElevationLevel => readPropOr(props.level, 'small');
  const darkVal = (): boolean => readProp(props.dark);
  const widthVal = (): number => sanitizeNonNegative(readProp(props.width));
  const heightVal = (): number => sanitizeNonNegative(readProp(props.height));
  const spaceScaleVal = (): number => {
    const raw = readProp(props.spaceScale);
    return raw !== undefined && Number.isFinite(raw) && raw >= 1 ? raw : 1;
  };
  const specVal = computed<ElevationShadowSpec>(() =>
    resolveElevationShadowSpec(levelVal(), darkVal()),
  );

  const rectHandle: SlotHandle<'vec4'> =
    props.rectSlot ??
    createDerivedSlot(scope, SlotKind.Vec4, (): Vec4 => {
      const s = spaceScaleVal();
      return [0, 0, widthVal() * s, heightVal() * s];
    }).handle;

  const radiusHandle: SlotHandle<'scalar'> =
    props.radiusSlot ??
    (props.rectSlot !== undefined && props.radius === undefined
      ? createSlot(scope, SlotKind.Scalar, -1).handle
      : createDerivedSlot(scope, SlotKind.Scalar, (): number => {
          const raw = readProp(props.radius);
          if (raw === undefined || !Number.isFinite(raw) || raw < 0) {
            return -1;
          }
          return raw * spaceScaleVal();
        }).handle);

  const opacityHandle: SlotHandle<'scalar'> =
    props.opacitySlot ??
    createDerivedSlot(scope, SlotKind.Scalar, (): number => {
      const raw = readProp(props.opacity);
      if (raw === undefined || !Number.isFinite(raw)) return 1;
      return Math.max(0, Math.min(1, raw));
    }).handle;

  const metaSlot = createDerivedSlot(scope, SlotKind.Vec4, (): Vec4 => {
    const [r, g, b] = levelVal() === 'thumb' || darkVal() ? DARK_SHADOW_RGB : LIGHT_SHADOW_RGB;
    return [spaceScaleVal(), r, g, b];
  });
  const layer1Slot = createDerivedSlot(scope, SlotKind.Vec4, (): Vec4 => {
    const l = specVal().ambient;
    const dpr = readPropOr(props.dpr, 1);
    return [l.offsetY, l.blur, l.alpha, Number.isFinite(dpr) && dpr > 0 ? dpr : 1];
  });
  const layer2Slot = createDerivedSlot(scope, SlotKind.Vec4, (): Vec4 => {
    const l = specVal().contact;
    return [l.offsetY, l.blur, l.alpha, 0];
  });

  const effect = createRuntimeShader(scope, ELEVATION_SHADOW_SKSL);
  const paint = createShaderPaint(scope, {
    effect: effect.handle,
    uniforms: {
      u_rect: rectHandle,
      u_radius: radiusHandle,
      u_opacity: opacityHandle,
      u_meta: metaSlot.handle,
      u_layer1: layer1Slot.handle,
      u_layer2: layer2Slot.handle,
    },
  });

  const nodeStyle = computed<TaffyStyleFull>(() => {
    const t = taffy();
    const st = t.Style.default();
    st.position = t.Position.Absolute;
    st.inset.left = t.LengthPercentageAuto.length(0);
    st.inset.top = t.LengthPercentageAuto.length(0);
    st.size.width = t.Dimension.length(widthVal());
    st.size.height = t.Dimension.length(heightVal());
    mergeTaffyStyle(st, readProp(props.style));
    return st;
  });

  const nodeVisual = computed<VisualSpec>(() => {
    const w = widthVal();
    const h = heightVal();
    const s = spaceScaleVal();
    const pad = specVal().pad;
    const quad: readonly [number, number, number, number] = [
      -pad * s,
      -pad * s,
      (w + pad) * s,
      (h + pad) * s,
    ];
    const transform = props.transformSlot ?? readProp(props.transform);

    return {
      clip: ClipScope.None,
      hit: HitMode.IgnoreSubtree,
      ...(transform !== undefined ? { transform } : {}),
      underlay: [
        shapeOp(paint.handle, {
          geometry: { kind: NodeShapeKind.Rect, rect: quad },
          bounds: envelopeBounds(quad),
        }),
      ],
    };
  });

  return LimNode({
    style: nodeStyle,
    visual: nodeVisual,
  });
}
