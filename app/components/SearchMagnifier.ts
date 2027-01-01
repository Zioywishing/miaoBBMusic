/**
 * Unified vector search magnifier (`SearchMagnifier`) shared 1:1 across `NavigationBar`,
 * `SearchBarSection`, and `SearchTransitionOverlay`.
 *
 * Renders the exact 24-unit `0.4.0` magnifier SVG geometry (`circle(10.55, 10.55, 7.52)` +
 * handle `(15.89, 15.89) -> (21.52, 21.52)`, stroke `2.12`) with zero `SkPicture` recordings:
 * - Fixed-tone mode: direct `NodeShapeKind.Path` stroke ops (0 shaders, 0 SaveLayers).
 * - Dual-tone 120Hz slot crossfade mode (`toneAlphaSlot`): single-pass SkSL `mix(u_from, u_to, u_tone)`
 *   paint keeping stroke coverage strictly constant across `0..1` (zero mid-transition alpha drop or
 *   anti-aliasing fringe) while optionally fading dark-glass drop shadow linearly.
 * - Optional `scaleSlot` (`SlotHandle<'matrix'>`) smoothly scales `25dp <-> 20dp` around icon center
 *   at 120Hz with zero JS re-entry.
 */

import {
  HitMode,
  NodeShapeKind,
  PaintStyle,
  SlotKind,
  StrokeCap,
  StrokeJoin,
  skia,
  taffy,
  type Color4f,
  type DrawOp,
  type Matrix3,
  type ReactivePaintHandle,
  type SlotHandle,
  type TaffyStyle,
  type TaffyStyleFull,
  type Vec4,
  type VisualSpec,
} from '@lim/ui-core';
import {
  LimNode,
  NativeResourcePhase,
  computed,
  createDerivedSlot,
  createRuntimeShader,
  deferDisposeReactive,
  readProp,
  readPropOr,
  signal,
  watch,
  type LimChild,
  type Prop,
  type Scope,
} from '@lim/signals-runtime';
import { envelopeBounds, shapeOp } from '@lim/signals-widgets';
import { color4f } from '../theme/tokens';
import { sanitizeNonNegative } from '../utils/collections';
import { mergeTaffyStyle } from './Flex';

/**
 * Exact 24-unit SVG path matching `src/chrome.rs::glyph(4)`:
 * circle `(10.55, 10.55, r=7.52)` + handle `M15.89 15.89 L21.52 21.52`.
 */
export const SEARCH_MAGNIFIER_SVG =
  'M18.07 10.55 A7.52 7.52 0 1 0 3.03 10.55 A7.52 7.52 0 1 0 18.07 10.55 Z M15.89 15.89 L21.52 21.52';

export const SEARCH_MAGNIFIER_NAV_SIZE = 25;
export const SEARCH_MAGNIFIER_BAR_SIZE = 20;
export const SEARCH_MAGNIFIER_STROKE_WIDTH_24 = 2.12;
export const SEARCH_MAGNIFIER_SHADOW_DY = 0.42;
export const SEARCH_MAGNIFIER_LIGHT_INK: Color4f = color4f('#17191f');
export const SEARCH_MAGNIFIER_DARK_INK: Color4f = color4f('#ffffff');
export const SEARCH_MAGNIFIER_SHADOW_COLOR: Color4f = [
  0x12 / 255,
  0x17 / 255,
  0x21 / 255,
  0x61 / 255,
];

const ZERO_COLOR: Vec4 = [0, 0, 0, 0];

export const SEARCH_MAGNIFIER_TONE_SKSL = `
uniform float u_tone;
uniform float4 u_from;
uniform float4 u_to;

half4 main(float2 coord) {
    float t = clamp(u_tone, 0.0, 1.0);
    float4 c = mix(u_from, u_to, t);
    float a = clamp(c.a, 0.0, 1.0);
    return half4(half3(c.rgb * a), half(a));
}
`;

export interface SearchMagnifierProps {
  /** Base icon layout size in dp (`25` in NavigationBar / SearchTransitionOverlay, `20` in SearchBarSection). */
  readonly size: Prop<number>;
  /** Fixed ink color when `toneAlphaSlot` is omitted. */
  readonly color?: Prop<Color4f> | undefined;
  /** Ink color at `toneAlpha === 0` when `toneAlphaSlot` is provided. */
  readonly fromColor?: Prop<Color4f> | undefined;
  /** Ink color at `toneAlpha === 1` when `toneAlphaSlot` is provided. */
  readonly toColor?: Prop<Color4f> | undefined;
  /** Subtle dark-glass drop shadow flag (fixed mode, or default for `fromShadow` in crossfade mode). */
  readonly shadow?: Prop<boolean | undefined> | undefined;
  /** Dark-glass drop shadow flag at `toneAlpha === 0` (defaults to `shadow`, or `false`). */
  readonly fromShadow?: Prop<boolean | undefined> | undefined;
  /** Dark-glass drop shadow flag at `toneAlpha === 1` (defaults to `false`). */
  readonly toShadow?: Prop<boolean | undefined> | undefined;
  /** Optional 120Hz scalar slot (`0..1`) blending `fromColor -> toColor` with constant coverage. */
  readonly toneAlphaSlot?: SlotHandle<'scalar'> | undefined;
  /** Optional 120Hz matrix slot scaling around icon center (`25dp <-> 20dp`). */
  readonly scaleSlot?: SlotHandle<'matrix'> | undefined;
  /** Optional extra Taffy style overrides. */
  readonly style?: Prop<TaffyStyle | undefined> | undefined;
}

export function SearchMagnifier(scope: Scope, props: SearchMagnifierProps): LimChild {
  const sizeVal = (): number => sanitizeNonNegative(readProp(props.size));
  const fixedColorVal = (): Color4f =>
    readProp(props.color) ?? readProp(props.fromColor) ?? SEARCH_MAGNIFIER_LIGHT_INK;
  const fromColorVal = (): Color4f =>
    readProp(props.fromColor) ?? readProp(props.color) ?? SEARCH_MAGNIFIER_DARK_INK;
  const toColorVal = (): Color4f =>
    readProp(props.toColor) ?? readProp(props.color) ?? SEARCH_MAGNIFIER_LIGHT_INK;
  const fixedShadowVal = (): boolean => readPropOr(props.shadow, false);
  const fromShadowVal = (): boolean => {
    const explicit = readProp(props.fromShadow);
    return explicit !== undefined ? explicit : fixedShadowVal();
  };
  const toShadowVal = (): boolean => readPropOr(props.toShadow, false);

  const toneAlphaSlot = props.toneAlphaSlot;
  const scaleSlot = props.scaleSlot;

  let activeMainPaint: ReactivePaintHandle | null = null;
  let activeShadowPaint: ReactivePaintHandle | null = null;
  const mainPaintSig = signal<ReactivePaintHandle | null>(null);
  const shadowPaintSig = signal<ReactivePaintHandle | null>(null);

  if (toneAlphaSlot !== undefined) {
    const toneEffect = createRuntimeShader(scope, SEARCH_MAGNIFIER_TONE_SKSL);
    const fromColorSlot = createDerivedSlot(scope, SlotKind.Vec4, (): Vec4 => fromColorVal());
    const toColorSlot = createDerivedSlot(scope, SlotKind.Vec4, (): Vec4 => toColorVal());
    const fromShadowSlot = createDerivedSlot(scope, SlotKind.Vec4, (): Vec4 =>
      fromShadowVal() ? SEARCH_MAGNIFIER_SHADOW_COLOR : ZERO_COLOR,
    );
    const toShadowSlot = createDerivedSlot(scope, SlotKind.Vec4, (): Vec4 =>
      toShadowVal() ? SEARCH_MAGNIFIER_SHADOW_COLOR : ZERO_COLOR,
    );

    scope.onResourceDispose(NativeResourcePhase.Reactive, () => {
      if (activeMainPaint !== null) {
        const prev = activeMainPaint;
        skia().destroyReactive(prev);
        activeMainPaint = null;
        mainPaintSig(null);
      }
    });
    scope.onResourceDispose(NativeResourcePhase.Reactive, () => {
      if (activeShadowPaint !== null) {
        const prev = activeShadowPaint;
        skia().destroyReactive(prev);
        activeShadowPaint = null;
        shadowPaintSig(null);
      }
    });

    watch(
      scope,
      () => sizeVal(),
      (size) => {
        const retireAll = (): void => {
          if (activeMainPaint !== null) {
            const prev = activeMainPaint;
            activeMainPaint = null;
            mainPaintSig(null);
            deferDisposeReactive(prev);
          }
          if (activeShadowPaint !== null) {
            const prev = activeShadowPaint;
            activeShadowPaint = null;
            shadowPaintSig(null);
            deferDisposeReactive(prev);
          }
        };

        if (size <= 0) {
          retireAll();
          return;
        }

        const strokeWidth = SEARCH_MAGNIFIER_STROKE_WIDTH_24 * (size / 24);
        const strokeSpec = {
          style: PaintStyle.Stroke,
          strokeWidth,
          strokeCap: StrokeCap.Round,
          strokeJoin: StrokeJoin.Round,
          antiAlias: true,
        };

        const nextMain = skia().bindShaderPaint({
          effect: toneEffect.handle,
          uniforms: {
            u_tone: toneAlphaSlot,
            u_from: fromColorSlot.handle,
            u_to: toColorSlot.handle,
          },
          paint: strokeSpec,
        });
        const prevMain = activeMainPaint;
        activeMainPaint = nextMain;
        mainPaintSig(nextMain);
        if (prevMain !== null) {
          deferDisposeReactive(prevMain);
        }

        const nextShadow = skia().bindShaderPaint({
          effect: toneEffect.handle,
          uniforms: {
            u_tone: toneAlphaSlot,
            u_from: fromShadowSlot.handle,
            u_to: toShadowSlot.handle,
          },
          paint: strokeSpec,
        });
        const prevShadow = activeShadowPaint;
        activeShadowPaint = nextShadow;
        shadowPaintSig(nextShadow);
        if (prevShadow !== null) {
          deferDisposeReactive(prevShadow);
        }
      },
      { immediate: true },
    );
  }

  const nodeStyle = computed<TaffyStyleFull>(() => {
    const t = taffy();
    const st = t.Style.default();
    const sz = sizeVal();
    st.flexShrink = 0;
    st.size.width = t.Dimension.length(sz);
    st.size.height = t.Dimension.length(sz);
    mergeTaffyStyle(st, readProp(props.style));
    return st;
  });

  const nodeVisual = computed<VisualSpec>(() => {
    const size = sizeVal();
    if (size <= 0) {
      return {
        hit: HitMode.IgnoreSubtree,
        ...(scaleSlot !== undefined ? { transform: scaleSlot } : {}),
      };
    }

    const scale = size / 24;
    const strokeWidth = SEARCH_MAGNIFIER_STROKE_WIDTH_24 * scale;
    const pathMatrix: Matrix3 = [scale, 0, 0, 0, scale, 0, 0, 0, 1];
    const shadowMatrix: Matrix3 = [scale, 0, 0, 0, scale, SEARCH_MAGNIFIER_SHADOW_DY, 0, 0, 1];
    const bounds = envelopeBounds([-2, -2, size + 2, size + 2]);
    const content: DrawOp[] = [];

    if (toneAlphaSlot !== undefined) {
      const mainPaint = mainPaintSig();
      const shadowPaint = shadowPaintSig();
      if (shadowPaint !== null && (fromShadowVal() || toShadowVal())) {
        content.push(
          shapeOp(shadowPaint, {
            geometry: {
              kind: NodeShapeKind.Path,
              svg: SEARCH_MAGNIFIER_SVG,
              matrix: shadowMatrix,
            },
            bounds,
          }),
        );
      }
      if (mainPaint !== null) {
        content.push(
          shapeOp(mainPaint, {
            geometry: {
              kind: NodeShapeKind.Path,
              svg: SEARCH_MAGNIFIER_SVG,
              matrix: pathMatrix,
            },
            bounds,
          }),
        );
      }
    } else {
      if (fixedShadowVal()) {
        content.push(
          shapeOp(
            {
              color: SEARCH_MAGNIFIER_SHADOW_COLOR,
              style: PaintStyle.Stroke,
              strokeWidth,
              strokeCap: StrokeCap.Round,
              strokeJoin: StrokeJoin.Round,
              antiAlias: true,
            },
            {
              geometry: {
                kind: NodeShapeKind.Path,
                svg: SEARCH_MAGNIFIER_SVG,
                matrix: shadowMatrix,
              },
              bounds,
            },
          ),
        );
      }
      const ink = fixedColorVal();
      if (ink[3] > 0) {
        content.push(
          shapeOp(
            {
              color: ink,
              style: PaintStyle.Stroke,
              strokeWidth,
              strokeCap: StrokeCap.Round,
              strokeJoin: StrokeJoin.Round,
              antiAlias: true,
            },
            {
              geometry: {
                kind: NodeShapeKind.Path,
                svg: SEARCH_MAGNIFIER_SVG,
                matrix: pathMatrix,
              },
              bounds,
            },
          ),
        );
      }
    }

    return {
      hit: HitMode.IgnoreSubtree,
      ...(scaleSlot !== undefined ? { transform: scaleSlot } : {}),
      ...(content.length > 0 ? { content } : {}),
    };
  });

  return LimNode({
    style: nodeStyle,
    visual: nodeVisual,
  });
}
