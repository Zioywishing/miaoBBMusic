/**
 * Zero-Layout, Zero-Recompile Keyboard Focus Ring Portal (`@lim/signals-widgets`).
 *
 * Driven strictly by a `Slot<[f32; 4]>` updated directly from Rust on `Tab`/`Shift+Tab`, scroll,
 * and pointer-down events:
 * - Zero `SaveLayer` nodes at rest (`liveLayerNodes == 0`)
 * - Zero `set_visual` calls on target controls (`Δtotal_plan_compiles == 0`)
 * - Zero Taffy layout passes (`Δtotal_layout_passes == 0`)
 */

import { HitMode, RuntimeEffectKind, SlotKind } from '@lim/ui-core';
import type { Color4f, NodeHandle, RuntimeEffectHandle } from '@lim/ui-core';
import {
  LimPortal,
  createDerivedSlot,
  createRuntimeEffect,
  createShaderPaint,
  fixed,
  readPropOr,
} from '@lim/signals-runtime';
import type { Accessor, LimChild, LimSlotRef, Prop, Scope } from '@lim/signals-runtime';
import { LimColorScheme, resolveWidgetPalette, useLimWidgetsContext } from './context';
import { envelopeBounds, makeVisual, shapeOp, widgetAbsFill } from './host';

export const FOCUS_RING_SKSL = `
uniform float4 u_rect;  // (x, y, w, h) in logical viewport dp; w <= 0 hides ring
uniform float4 u_color; // (r, g, b, a) focus ring color
uniform float4 u_meta;  // (radius, stroke_width, outset, 0)

float sdRRect(float2 p, float2 b, float r) {
    float rr = min(r, min(b.x, b.y));
    float2 q = abs(p) - b + float2(rr);
    return min(max(q.x, q.y), 0.0) + length(max(q, float2(0.0))) - rr;
}

half4 main(float2 coord) {
    if (u_rect.z <= 0.5 || u_rect.w <= 0.5 || u_color.a <= 0.001) {
        return half4(0.0);
    }
    float outset = max(u_meta.z, 0.0);
    float2 half_sz = u_rect.zw * 0.5 + float2(outset);
    float2 center = u_rect.xy + u_rect.zw * 0.5;
    float2 p = coord - center;
    float radius = clamp(u_meta.x, 2.0, min(half_sz.x, half_sz.y));
    float sw = max(u_meta.y, 1.5);

    float d = sdRRect(p, half_sz, radius);
    float outer_m = 1.0 - smoothstep(-0.6, 0.6, d);
    float inner_m = 1.0 - smoothstep(-0.6, 0.6, d + sw);
    float ring_a = clamp(outer_m - inner_m, 0.0, 1.0) * clamp(u_color.a, 0.0, 1.0);

    float halo_outer = 1.0 - smoothstep(-0.6, 0.8, d - 1.25);
    float halo_a = clamp(halo_outer - outer_m, 0.0, 1.0) * 0.38 * clamp(u_color.a, 0.0, 1.0);

    float3 rgb = u_color.rgb * ring_a;
    float a = ring_a + halo_a * (1.0 - ring_a);
    return half4(half3(rgb), half(a));
}
`;

export interface LimFocusRingProps {
  readonly target?: NodeHandle | undefined;
  readonly zIndex?: Prop<number | undefined> | undefined;
  readonly focusRingRectSlot?: LimSlotRef<SlotKind.Vec4> | undefined;
  readonly effect?: RuntimeEffectHandle | undefined;
  readonly color?: Accessor<Color4f> | undefined;
  readonly highContrast?: Accessor<boolean> | undefined;
  readonly cornerRadius?: Prop<number | undefined> | undefined;
  readonly outset?: Prop<number | undefined> | undefined;
}

export function LimFocusRing(s: Scope, props?: LimFocusRingProps): LimChild {
  const ctx = useLimWidgetsContext();
  const rectSlot = props?.focusRingRectSlot ?? ctx.focusRingRectSlot;
  if (!rectSlot) {
    throw new Error(
      '[@lim/signals-widgets] LimFocusRing requires focusRingRectSlot via props or LimWidgetsContext.',
    );
  }

  const effectHandle =
    props?.effect ??
    ctx.focusRingEffect ??
    createRuntimeEffect(s, RuntimeEffectKind.Shader, FOCUS_RING_SKSL).handle;

  const targetNode = props?.target ?? ctx.rootNode;
  const zIndexVal = () => readPropOr(props?.zIndex, ctx.focusRingZIndex ?? 900);
  const hcVal = () => props?.highContrast?.() ?? ctx.highContrast?.() ?? false;
  const radiusVal = () => readPropOr(props?.cornerRadius, 10.0);
  const outsetVal = () => readPropOr(props?.outset, 2.5);

  const colorSlot = createDerivedSlot(s, SlotKind.Vec4, () => {
    const custom = props?.color?.();
    const hc = hcVal();
    if (custom) {
      return [custom[0], custom[1], custom[2], hc ? 1.0 : custom[3]] as const;
    }
    const scheme = ctx.colorScheme?.() ?? LimColorScheme.Dark;
    const accent = resolveWidgetPalette(ctx, scheme, hc).accent;
    return [accent[0], accent[1], accent[2], hc ? 1.0 : 0.95] as const;
  });

  const metaSlot = createDerivedSlot(
    s,
    SlotKind.Vec4,
    () => [radiusVal(), hcVal() ? 3.2 : 2.4, outsetVal(), 0.0] as const,
  );

  const focusRingPaint = createShaderPaint(s, {
    effect: effectHandle,
    uniforms: {
      u_rect: rectSlot.handle,
      u_color: colorSlot.handle,
      u_meta: metaSlot.handle,
    },
  });

  return LimPortal({
    target: fixed(targetNode),
    zIndex: () => zIndexVal(),
    style: fixed(widgetAbsFill()),
    visual: () =>
      makeVisual({
        hit: HitMode.IgnoreSubtree,
        content: [
          shapeOp(focusRingPaint.handle, {
            bounds: envelopeBounds([
              0,
              0,
              Math.max(1, ctx.viewport.width()),
              Math.max(1, ctx.viewport.height()),
            ]),
          }),
        ],
      }),
  });
}
