/**
 * Glass surface primitive (`GlassSurface`) aligned with `src/glass.rs` and `docs/ui-guidelines.md`.
 *
 * Modes:
 * - `'liquid'` / `'performance'`: compiles `__lim_liquid_glass` effects, allocates Scope-managed
 *   uniform slots, and binds `bindDeviceBackdrop` (quality/Ultra in physical pixels) or
 *   `bindBackdrop` (performance/Balanced). Teardown executes strictly in
 *   `removeNode -> destroyReactive -> destroyEffects -> destroySlot` order.
 * - `'blur'`: Gaussian backdrop blur via `createBackdropFilter` + 32% dark / 58% light tint.
 * - `'tint'`: Solid translucent fill (67% `#17191F` dark / 83% white light) with optional slot-faded blur during material transitions.
 *
 * Optical & elevation invariants:
 * - Sample the backdrop before drawing the outside-only shadow and foreground controls.
 * - Clip tint and stroke together. Dynamic callers declare stroke placement independently of width.
 * - When `chrome` is provided without explicit `mode`, glass mode is resolved per-plate from the
 *   surface's true physical pixel area `width * height * dpr * dpr` (`<= 180,000 px²` blur,
 *   `> 180,000 px²` tint under software rendering).
 * - Filter capability fallback (`liquid`/`performance` -> `blur` or `blur` -> `tint`) triggers a
 *   session-deduplicated notice once per session for `ToastLayer` presentation.
 */

import {
  ClipScope,
  FilterNodeKind,
  HitMode,
  NodeShapeKind,
  PaintStyle,
  SlotKind,
  TileMode,
  skia,
  taffy,
} from '@lim/ui-core';
import type {
  Color4f,
  DrawOp,
  NodeHandle,
  NodeShape,
  ReactiveImageFilterHandle,
  ReactivePaintHandle,
  SaveLayerSpec,
  SlotHandle,
  TaffyStyle,
  TaffyStyleFull,
  Vec4,
  VisualSpec,
} from '@lim/ui-core';
import {
  LimNode,
  NativeResourcePhase,
  Show,
  computed,
  createBackdropFilter,
  createDerivedSlot,
  createRuntimeShader,
  createShaderPaint,
  createSlot,
  deferDisposeReactive,
  effect,
  readProp,
  readPropOr,
  shallowArrayEqual,
  signal,
  untrack,
  watch,
} from '@lim/signals-runtime';
import type { Accessor, LimChild, LimSlotRef, Prop, Scope } from '@lim/signals-runtime';
import { autoBounds, backdropOp, envelopeBounds, rrectShape, shapeOp } from '@lim/signals-widgets';
import { resolveGlassModeForArea, type WindowChromeConfig } from '../contracts/window';
import {
  clampGlassDpr,
  computeGlassOptics,
  glassRimShape,
  computeGlassSpaceMatrix,
  computeGlassSpaceScale,
  createGlassEffects,
  hostLiquidGlass,
} from '../native/glass';
import type {
  GlassBackdropSlots,
  GlassEffectsHandle,
  GlassMaterial,
  GlassTier,
} from '../native/glass';
import { color4f } from '../theme/tokens';
import { ElevationShadow, type ElevationLevel } from './ElevationShadow';
import { mergeTaffyStyle } from './Flex';

import {
  glassFallbackReporter,
  resolveGlassFallbackKind,
  type GlassFallbackKind,
  type GlassSurfaceMode,
} from '../domain/glass';
export {
  GLASS_FALLBACK_BLUR_NOTICE,
  GLASS_FALLBACK_TINT_NOTICE,
  GLASS_FALLBACK_AUTO_DISMISS_MS,
  resolveGlassFallbackKind,
  type GlassFallbackKind,
  type GlassFallbackNoticeListener,
  type GlassSurfaceMode,
} from '../domain/glass';

export interface GlassSurfaceDynamicInfo {
  readonly spaceScale: number;
  readonly effectiveMode: GlassSurfaceMode;
  readonly dpr: number;
}

export interface GlassSurfaceDynamicProps {
  readonly translationSlot: SlotHandle<'matrix'>;
  readonly shapeRectSlot: SlotHandle<'vec4'>;
  readonly radiusSlot?: SlotHandle<'scalar'> | undefined;
  readonly rimPlacement: 'inset' | 'centered';
  readonly uniformOwner: 'self' | 'external';
  /** null keeps the backdrop in the underlay. A slot fades the complete clipped plate. */
  readonly groupOpacitySlot: SlotHandle<'scalar'> | null;
  /** Fade the blur beneath a toneAlphaSlot-driven tint without duplicating the rim. */
  readonly blurToTint?:
    | {
        readonly enabled: Accessor<boolean>;
        readonly blurOpacity: SlotHandle<'scalar'>;
      }
    | undefined;
  /** Optional 120Hz scalar slot (`0..1`) blending tint & rim between `fromLight` (`0`) and `toLight`/`light` (`1`). */
  readonly toneAlphaSlot?: SlotHandle<'scalar'> | undefined;
  /** Light glass flag at `toneAlpha === 0` (defaults to `props.light`). */
  readonly fromLight?: Prop<boolean | undefined> | undefined;
  /** Light glass flag at `toneAlpha === 1` (defaults to `props.light`). */
  readonly toLight?: Prop<boolean | undefined> | undefined;
  readonly envelopeWidth: Prop<number>;
  readonly envelopeHeight: Prop<number>;
  readonly rimWidthDp?: number | undefined;
  readonly onSlotsChange?:
    | ((slots: GlassBackdropSlots | null, info: GlassSurfaceDynamicInfo) => void)
    | undefined;
}

export interface GlassSurfaceProps {
  readonly onMountNode?: ((node: NodeHandle) => void) | undefined;
  readonly mode?: Prop<GlassSurfaceMode | undefined> | undefined;
  /** Optional window chrome config used for per-plate physical-area glass mode decision when `mode` is omitted. */
  readonly chrome?: Prop<WindowChromeConfig | null | undefined> | undefined;
  readonly material?: Prop<GlassMaterial | undefined> | undefined;
  readonly width: Prop<number>;
  readonly height: Prop<number>;
  readonly radius: Prop<number>;
  readonly light: Prop<boolean>;
  /** Theme for elevation, independent of the glass material tone. */
  readonly dark?: Prop<boolean | undefined> | undefined;
  /** Outer GPU SDF elevation shadow preset (default `'small'`; pass `false` to disable). */
  readonly shadow?: Prop<boolean | ElevationLevel | undefined> | undefined;
  readonly dpr?: Prop<number | undefined> | undefined;
  readonly viewportOrigin?: Prop<readonly [number, number] | undefined> | undefined;
  readonly dynamic?: GlassSurfaceDynamicProps | undefined;
  readonly onGlassFallbackNotice?: ((notice: string, kind: GlassFallbackKind) => void) | undefined;
  readonly style?: Prop<TaffyStyle | undefined> | undefined;
}

interface OwnedGlassSlots {
  readonly viewportMeta: LimSlotRef<SlotKind.Vec4>;
  readonly trackGeom: LimSlotRef<SlotKind.Vec4>;
  readonly lensGeom: LimSlotRef<SlotKind.Vec4>;
  readonly lensState: LimSlotRef<SlotKind.Vec4>;
  readonly lensLift: LimSlotRef<SlotKind.Scalar>;
  readonly orbGeom: LimSlotRef<SlotKind.Vec4>;
  readonly opticsA: LimSlotRef<SlotKind.Vec4>;
  readonly opticsB: LimSlotRef<SlotKind.Vec4>;
  readonly pointerLight: LimSlotRef<SlotKind.Vec4>;
  readonly rimColor: LimSlotRef<SlotKind.Vec4>;
  readonly handles: GlassBackdropSlots;
}

const DARK_GLASS_HEX = '#17191f';
const LIGHT_GLASS_HEX = '#ffffff';
const BLUR_SIGMA_DP = 9;
const BACKDROP_OUTSET_DP = 4;

const GLASS_TONE_MIX_SKSL = `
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

// Exact parity with `src/glass.rs::tint` and `docs/ui-guidelines.md` (~3% / 32% / 67% on dark).
function glassTintColor(mode: GlassSurfaceMode, light: boolean): Color4f {
  if (light) {
    const alpha = mode === 'tint' ? 212 / 255 : mode === 'blur' ? 148 / 255 : 120 / 255;
    return color4f(LIGHT_GLASS_HEX, alpha);
  }
  const alpha = mode === 'tint' ? 171 / 255 : mode === 'blur' ? 81 / 255 : 8 / 255;
  return color4f(DARK_GLASS_HEX, alpha);
}

function glassRimColor(light: boolean): Color4f {
  return color4f(LIGHT_GLASS_HEX, light ? 202 / 255 : 110 / 255);
}

function resolveShadowLevel(raw: boolean | ElevationLevel | undefined): ElevationLevel | null {
  if (raw === false) return null;
  if (raw === 'large' || raw === 'thumb') return raw;
  return 'small';
}

function allocateGlassSlots(scope: Scope): OwnedGlassSlots {
  const viewportMeta = createSlot(scope, SlotKind.Vec4, [0, 0, 0, 0]);
  const trackGeom = createSlot(scope, SlotKind.Vec4, [0, 0, 0, 0]);
  const lensGeom = createSlot(scope, SlotKind.Vec4, [0, 0, 0, 0]);
  const lensState = createSlot(scope, SlotKind.Vec4, [0.28, 0, 8, 0]);
  const lensLift = createSlot(scope, SlotKind.Scalar, 0);
  const orbGeom = createSlot(scope, SlotKind.Vec4, [0, 0, 0, 1]);
  const opticsA = createSlot(scope, SlotKind.Vec4, [22, 25, 0.62, 16]);
  const opticsB = createSlot(scope, SlotKind.Vec4, [0.05, 0.1, 1.26, 0]);
  const pointerLight = createSlot(scope, SlotKind.Vec4, [24, 4, 0.36, 0]);
  const rimColor = createSlot(scope, SlotKind.Vec4, [0.98, 0.99, 1, 1]);

  return {
    viewportMeta,
    trackGeom,
    lensGeom,
    lensState,
    lensLift,
    orbGeom,
    opticsA,
    opticsB,
    pointerLight,
    rimColor,
    handles: {
      viewportMeta: viewportMeta.handle,
      trackGeom: trackGeom.handle,
      lensGeom: lensGeom.handle,
      lensState: lensState.handle,
      lensLift: lensLift.handle,
      orbGeom: orbGeom.handle,
      opticsA: opticsA.handle,
      opticsB: opticsB.handle,
      pointerLight: pointerLight.handle,
      rimColor: rimColor.handle,
    },
  };
}

function buildSlotRRectShape(dynamic: GlassSurfaceDynamicProps): NodeShape {
  return {
    kind: NodeShapeKind.SlotRRect,
    rect: dynamic.shapeRectSlot,
    ...(dynamic.radiusSlot !== undefined ? { radius: dynamic.radiusSlot } : {}),
  };
}

export function GlassSurface(
  scope: Scope,
  props: GlassSurfaceProps,
  ...children: LimChild[]
): LimChild {
  const dynamic = props.dynamic;
  const reporter = glassFallbackReporter(scope);
  const selfOwned = (dynamic?.uniformOwner ?? 'self') === 'self';
  const centered = dynamic?.rimPlacement === 'centered';
  const opacity = dynamic?.groupOpacitySlot ?? null;
  const materialVal = (): GlassMaterial => readPropOr(props.material, 'clear');
  const widthVal = () => Math.max(0, readProp(props.width));
  const heightVal = () => Math.max(0, readProp(props.height));
  const envWidthVal = () =>
    dynamic !== undefined ? Math.max(0, readProp(dynamic.envelopeWidth)) : widthVal();
  const envHeightVal = () =>
    dynamic !== undefined ? Math.max(0, readProp(dynamic.envelopeHeight)) : heightVal();
  const radiusVal = () => Math.max(0, readProp(props.radius));
  const lightVal = () => readProp(props.light);
  const shadowDarkVal = () => readPropOr(props.dark, false);
  const shadowLevelVal = (): ElevationLevel | null => resolveShadowLevel(readProp(props.shadow));
  const dprVal = () => clampGlassDpr(readPropOr(props.dpr, 1));
  const originVal = (): readonly [number, number] | undefined => readProp(props.viewportOrigin);

  const requestedMode = computed<GlassSurfaceMode>(() => {
    const explicit = readProp(props.mode);
    if (explicit !== undefined) return explicit;
    const chrome = readProp(props.chrome);
    if (chrome !== undefined) {
      const areaW = widthVal() > 0 ? widthVal() : envWidthVal();
      const areaH = heightVal() > 0 ? heightVal() : envHeightVal();
      return resolveGlassModeForArea(chrome, areaW, areaH, dprVal());
    }
    return 'liquid';
  });

  let effectsHandle: GlassEffectsHandle | null = null;
  let ownedSlots: OwnedGlassSlots | null = null;
  let activeLiquidFilter: ReactiveImageFilterHandle | null = null;
  const liquidFilterSig = signal<ReactiveImageFilterHandle | null>(null);
  const liquidFailedSig = signal(false);

  const ensureLiquidResources = (): {
    readonly effectsId: number;
    readonly slots: OwnedGlassSlots;
  } | null => {
    const lg = hostLiquidGlass();
    if (lg === null) return null;
    if (effectsHandle === null) {
      effectsHandle = createGlassEffects(scope);
    }
    if (effectsHandle.id === null) return null;
    if (ownedSlots === null) {
      ownedSlots = allocateGlassSlots(scope);
    }
    return { effectsId: effectsHandle.id, slots: ownedSlots };
  };

  const syncUniformSlots = (
    slots: OwnedGlassSlots,
    mode: GlassSurfaceMode,
    mat: GlassMaterial,
    w: number,
    h: number,
    r: number,
    light: boolean,
    origin: readonly [number, number] | undefined,
  ): void => {
    const ox = origin !== undefined && Number.isFinite(origin[0]) ? origin[0] : 0;
    const oy = origin !== undefined && Number.isFinite(origin[1]) ? origin[1] : 0;
    const halfW = w * 0.5;
    const halfH = h * 0.5;
    const innerR = Math.max(0.5, Math.min(r, halfW, halfH) - 0.45);
    const tier: GlassTier = mode === 'performance' ? 'balanced' : 'ultra';
    const { opticsA, opticsB } = computeGlassOptics(mat, innerR, tier, 0);
    const clampedDispersion = mat === 'clear' ? Math.min(opticsA[2], 0.62) : opticsA[2];

    slots.viewportMeta.set([ox, oy, 0, light ? 1 : 0]);
    slots.pointerLight.set([ox + 24, oy + 4, 0.36, 0]);
    slots.trackGeom.set([halfW, halfH, Math.max(0.5, halfW - 0.45), Math.max(0.5, halfH - 0.45)]);
    slots.opticsA.set([opticsA[0], opticsA[1], clampedDispersion, opticsA[3]]);
    slots.opticsB.set(opticsB);
  };

  // Phase 2 (`Reactive`): strictly runs AFTER `removeNode` (Phase 1b) and strictly BEFORE
  // `destroyEffects` (`Effect`) and `destroySlot` (`Slot`). Preserve `activeLiquidFilter` on
  // failure so subsequent retries via `scope.dispose()` / `flushDeferredDisposals()` succeed.
  scope.onResourceDispose(NativeResourcePhase.Reactive, () => {
    if (activeLiquidFilter !== null) {
      const prev = activeLiquidFilter;
      skia().destroyReactive(prev);
      activeLiquidFilter = null;
      liquidFilterSig(null);
    }
  });

  const tierAfterLiquid = computed<GlassSurfaceMode>(() => {
    const req = requestedMode();
    if (req === 'liquid' || req === 'performance') {
      if (hostLiquidGlass() === null || liquidFailedSig()) {
        return 'blur';
      }
    }
    return req;
  });

  // Managed Gaussian blur fallback when `tierAfterLiquid() === 'blur'`.
  const transition = dynamic?.blurToTint;
  const blendBlur = () => requestedMode() === 'tint' && transition?.enabled() === true;
  const blurFilter = createBackdropFilter(
    scope,
    () => tierAfterLiquid() === 'blur' || blendBlur(),
    (isBlur) =>
      isBlur
        ? {
            kind: FilterNodeKind.Blur,
            sigmaX: BLUR_SIGMA_DP,
            sigmaY: BLUR_SIGMA_DP,
            tileMode: TileMode.Clamp,
          }
        : null,
  );

  const effectiveMode = computed<GlassSurfaceMode>(() => {
    const tier = tierAfterLiquid();
    if (tier === 'blur' && blurFilter() === null) {
      return 'tint';
    }
    return tier;
  });

  const plateSpaceScale = computed<number>(() => {
    const mode = effectiveMode();
    const dpr = dprVal();
    const activeFilter =
      mode === 'liquid' || mode === 'performance'
        ? liquidFilterSig()
        : mode === 'blur'
          ? blurFilter()
          : null;
    return computeGlassSpaceScale(mode, dpr, activeFilter !== null);
  });

  // Session-deduplicated fallback notification when requested glass filter degrades.
  effect(scope, () => {
    const envW = envWidthVal();
    const envH = envHeightVal();
    if (envW <= 0 || envH <= 0) return;
    const req = requestedMode();
    const eff = effectiveMode();
    if (req !== eff) {
      untrack(() => {
        const notice = reporter?.reportGlassFallback(req, eff);
        const kind = resolveGlassFallbackKind(req, eff);
        if (notice && kind) props.onGlassFallbackNotice?.(notice, kind);
      });
    }
  });

  // Sync uniform slots for liquid/performance modes without rebuilding the filter DAG.
  effect(scope, () => {
    if (!selfOwned) return;
    const mode = requestedMode();
    if (mode !== 'liquid' && mode !== 'performance') return;
    const w = envWidthVal();
    const h = envHeightVal();
    const r = radiusVal();
    const light = lightVal();
    const mat = materialVal();
    const origin = originVal();

    if (ownedSlots === null) return;
    syncUniformSlots(ownedSlots, mode, mat, w, h, r, light, origin);
  });

  // Rebuild liquid glass ReactiveImageFilter strictly on structural changes.
  watch(
    scope,
    () => [requestedMode(), materialVal(), envWidthVal(), envHeightVal(), dprVal()] as const,
    ([mode, mat, envW, envH, dpr]) => {
      const retireActive = (): void => {
        if (activeLiquidFilter !== null) {
          const prev = activeLiquidFilter;
          liquidFilterSig(null);
          deferDisposeReactive(prev);
          activeLiquidFilter = null;
        }
      };

      if (mode !== 'liquid' && mode !== 'performance') {
        retireActive();
        return;
      }

      const lg = hostLiquidGlass();
      if (lg === null || envW <= 0 || envH <= 0) {
        retireActive();
        return;
      }

      const res = ensureLiquidResources();
      if (res === null) {
        liquidFailedSig(true);
        retireActive();
        return;
      }

      // Populate initial uniform values before binding so the first resolved frame is accurate.
      const r = untrack(radiusVal);
      const light = untrack(lightVal);
      const origin = untrack(originVal);
      const tier: GlassTier = mode === 'performance' ? 'balanced' : 'ultra';
      if (selfOwned) syncUniformSlots(res.slots, mode, mat, envW, envH, r, light, origin);

      const spec = {
        tier,
        material: mat,
        envelope: [
          -BACKDROP_OUTSET_DP,
          -BACKDROP_OUTSET_DP,
          envW + BACKDROP_OUTSET_DP,
          envH + BACKDROP_OUTSET_DP,
        ] as const,
        dpr,
      };

      let nextFilter: ReactiveImageFilterHandle | null = null;
      try {
        nextFilter =
          mode === 'liquid'
            ? lg.bindDeviceBackdrop(res.effectsId, spec, res.slots.handles)
            : lg.bindBackdrop(res.effectsId, spec, res.slots.handles);
      } catch {
        liquidFailedSig(true);
        retireActive();
        return;
      }

      liquidFailedSig(false);
      const prev = activeLiquidFilter;
      activeLiquidFilter = nextFilter;
      liquidFilterSig(nextFilter);
      if (prev !== null) {
        deferDisposeReactive(prev);
      }
    },
    { immediate: true, equals: shallowArrayEqual },
  );

  // Notify dynamic motion callers whenever liquid filter / slots / mode / dpr change, and clear
  // cleanly in Phase 1a (`onCleanup`) before Phase 2/3 resource disposal.
  if (dynamic?.onSlotsChange !== undefined) {
    const onSlotsChange = dynamic.onSlotsChange;
    effect(scope, () => {
      const mode = effectiveMode();
      const dpr = dprVal();
      const liquidFilter = liquidFilterSig();
      const spaceScale = plateSpaceScale();
      const handles =
        (mode === 'liquid' || mode === 'performance') &&
        liquidFilter !== null &&
        ownedSlots !== null
          ? ownedSlots.handles
          : null;
      untrack(() => {
        onSlotsChange(handles, { spaceScale, effectiveMode: mode, dpr });
      });
    });

    scope.onCleanup(() => {
      onSlotsChange(null, {
        spaceScale: 1,
        effectiveMode: untrack(effectiveMode),
        dpr: untrack(dprVal),
      });
    });
  }

  // Optional 120Hz single-pass SkSL tint & rim interpolation when `dynamic.toneAlphaSlot` is supplied.
  let toneTintPaint: ReactivePaintHandle | null = null;
  let toneRimPaintSig: () => ReactivePaintHandle | null = () => null;

  if (dynamic?.toneAlphaSlot !== undefined) {
    const toneSlot = dynamic.toneAlphaSlot;
    const rimWidthDp = dynamic.rimWidthDp ?? 1;
    const fromLightVal = (): boolean => {
      const explicit = readProp(dynamic.fromLight);
      return explicit !== undefined ? explicit : lightVal();
    };
    const toLightVal = (): boolean => {
      const explicit = readProp(dynamic.toLight);
      return explicit !== undefined ? explicit : lightVal();
    };

    const toneEffect = createRuntimeShader(scope, GLASS_TONE_MIX_SKSL);
    const fromTintSlot = createDerivedSlot(scope, SlotKind.Vec4, (): Vec4 =>
      glassTintColor(
        blendBlur() && blurFilter() !== null ? 'blur' : effectiveMode(),
        fromLightVal(),
      ),
    );
    const toTintSlot = createDerivedSlot(scope, SlotKind.Vec4, (): Vec4 =>
      glassTintColor(effectiveMode(), toLightVal()),
    );
    toneTintPaint = createShaderPaint(scope, {
      effect: toneEffect.handle,
      uniforms: {
        u_tone: toneSlot,
        u_from: fromTintSlot.handle,
        u_to: toTintSlot.handle,
      },
      paint: { antiAlias: true },
    }).handle;

    if (rimWidthDp > 0 && !centered) {
      const fromRimSlot = createDerivedSlot(scope, SlotKind.Vec4, (): Vec4 =>
        glassRimColor(fromLightVal()),
      );
      const toRimSlot = createDerivedSlot(scope, SlotKind.Vec4, (): Vec4 =>
        glassRimColor(toLightVal()),
      );

      toneRimPaintSig = createShaderPaint(scope, plateSpaceScale, (scale) => ({
        effect: toneEffect.handle,
        uniforms: { u_tone: toneSlot, u_from: fromRimSlot.handle, u_to: toRimSlot.handle },
        paint: { style: PaintStyle.Stroke, strokeWidth: rimWidthDp * scale, antiAlias: true },
      }));
    }
  }

  const containerStyle = computed<TaffyStyleFull>(() => {
    const t = taffy();
    const st = t.Style.default();
    mergeTaffyStyle(st, readProp(props.style));
    st.display = t.Display.Flex;
    st.size.width = t.Dimension.length(widthVal());
    st.size.height = t.Dimension.length(heightVal());
    return st;
  });

  const plateStyle = computed<TaffyStyleFull>(() => {
    const t = taffy();
    const st = t.Style.default();
    st.position = t.Position.Absolute;
    st.inset.left = t.LengthPercentageAuto.length(0);
    st.inset.top = t.LengthPercentageAuto.length(0);
    st.size.width = t.Dimension.length(envWidthVal());
    st.size.height = t.Dimension.length(envHeightVal());
    return st;
  });

  // The shadow is drawn after the sampling pass, outside its clip.
  const shadowNode = Show({
    when: () => shadowLevelVal() !== null,
    children: (shadowScope) => {
      const level = () => shadowLevelVal() ?? 'small';
      if (dynamic !== undefined) {
        return ElevationShadow(shadowScope, {
          level,
          dark: shadowDarkVal,
          dpr: props.dpr,
          width: envWidthVal,
          height: envHeightVal,
          rectSlot: dynamic.shapeRectSlot,
          ...(dynamic.radiusSlot !== undefined ? { radiusSlot: dynamic.radiusSlot } : {}),
          ...(opacity !== null ? { opacitySlot: opacity } : {}),
          spaceScale: plateSpaceScale,
          transformSlot: dynamic.translationSlot,
        });
      }
      return ElevationShadow(shadowScope, {
        level,
        dark: shadowDarkVal,
        dpr: props.dpr,
        spaceScale: plateSpaceScale,
        transform: () => {
          const [x, y] = originVal() ?? [0, 0];
          return plateSpaceScale() === 1
            ? undefined
            : computeGlassSpaceMatrix(x, y, plateSpaceScale());
        },
        width: widthVal,
        height: heightVal,
        radius: () => Math.min(radiusVal(), widthVal() * 0.5, heightVal() * 0.5),
      });
    },
  });

  const wrapped = dynamic !== undefined && opacity !== null;
  const plateVisual = computed<VisualSpec>(() => {
    const mode = effectiveMode();
    const filter = mode === 'blur' ? blurFilter() : mode === 'tint' ? null : liquidFilterSig();
    const scale = plateSpaceScale();
    const sw = envWidthVal() * scale;
    const sh = envHeightVal() * scale;
    const sr = Math.min(radiusVal() * scale, sw / 2, sh / 2);
    const shape = dynamic ? buildSlotRRectShape(dynamic) : rrectShape(sw, sh, sr);
    const content: DrawOp[] = [
      shapeOp(toneTintPaint ?? { color: glassTintColor(mode, lightVal()), antiAlias: true }, {
        bounds: autoBounds(),
      }),
    ];
    const rimWidth = dynamic?.rimWidthDp ?? 1;
    if (rimWidth > 0 && sw > scale && sh > scale) {
      const inset = 0.5 * scale;
      const geometry: NodeShape | undefined = centered
        ? undefined
        : dynamic
          ? {
              kind: NodeShapeKind.SlotRRect,
              rect: dynamic.shapeRectSlot,
              ...(dynamic.radiusSlot !== undefined ? { radius: dynamic.radiusSlot } : {}),
              inset,
            }
          : glassRimShape(sw, sh, sr, scale);
      const paint = centered ? null : toneRimPaintSig();
      content.push(
        shapeOp(
          paint ?? {
            color: glassRimColor(!centered && lightVal()),
            style: PaintStyle.Stroke,
            strokeWidth: rimWidth * scale,
            antiAlias: true,
          },
          { geometry, bounds: autoBounds() },
        ),
      );
    }
    const pad = BACKDROP_OUTSET_DP * scale;
    const bounds = envelopeBounds([-pad, -pad, sw + pad, sh + pad]);
    const base = { shape, clip: ClipScope.Content, hit: HitMode.IgnoreSubtree, content };
    if (opacity !== null) {
      const layer: SaveLayerSpec = {
        opacity,
        bounds,
        ...(filter ? { backdrop: filter, backdropTileMode: TileMode.Clamp } : {}),
      };
      return { ...base, layer };
    }
    const [x, y] = originVal() ?? [0, 0];
    const transform =
      dynamic?.translationSlot ?? (scale !== 1 ? computeGlassSpaceMatrix(x, y, scale) : undefined);
    return {
      ...base,
      ...(transform ? { transform } : {}),
      ...(filter ? { underlay: [backdropOp(filter, bounds, TileMode.Clamp)] } : {}),
    };
  });
  // Clip before applying the backdrop, so only the pill samples the scene. The
  // foreground owns the single tint, rim and shadow throughout the transition.
  const blurPlate =
    dynamic && transition
      ? LimNode(
          {
            style: plateStyle,
            visual: () => ({
              shape: buildSlotRRectShape(dynamic),
              clip: ClipScope.Children,
              hit: HitMode.IgnoreSubtree,
              transform: dynamic.translationSlot,
            }),
          },
          LimNode({
            style: plateStyle,
            visual: () => {
              const filter = blendBlur() ? blurFilter() : null;
              if (!filter) return { hit: HitMode.IgnoreSubtree };
              const pad = BACKDROP_OUTSET_DP;
              return {
                hit: HitMode.IgnoreSubtree,
                layer: {
                  opacity: transition.blurOpacity,
                  backdrop: filter,
                  backdropTileMode: TileMode.Clamp,
                  bounds: envelopeBounds([-pad, -pad, envWidthVal() + pad, envHeightVal() + pad]),
                },
              };
            },
          }),
        )
      : null;
  const plate = LimNode({ style: plateStyle, visual: plateVisual });
  const backdropPlate = wrapped
    ? LimNode(
        {
          style: plateStyle,
          visual: () => ({
            shape: buildSlotRRectShape(dynamic),
            clip: ClipScope.Children,
            hit: HitMode.IgnoreSubtree,
            transform: dynamic.translationSlot,
          }),
        },
        plate,
      )
    : plate;
  return LimNode(
    { style: containerStyle, onMountNode: props.onMountNode },
    blurPlate,
    backdropPlate,
    shadowNode,
    ...children,
  );
}
