/**
 * Glass surface primitive (`GlassSurface`) aligned with `src/glass.rs` and `docs/ui-guidelines.md`.
 *
 * Modes:
 * - `'liquid'` / `'performance'`: compiles `__lim_liquid_glass` effects, allocates Scope-managed
 *   uniform slots, and binds `bindDeviceBackdrop` (quality/Ultra in physical pixels) or
 *   `bindBackdrop` (performance/Balanced). Teardown executes strictly in
 *   `removeNode -> destroyReactive -> destroyEffects -> destroySlot` order.
 * - `'blur'`: Gaussian backdrop blur via `createBackdropFilter` + 32% dark / 58% light tint.
 * - `'tint'`: Solid translucent fill (67% `#17191F` dark / 83% white light) with zero backdrop filters.
 *
 * Optical & elevation invariants:
 * - Optional GPU finite-support `<ElevationShadow>` (defaults to `'small'`, pass `shadow: false`
 *   to disable) mounts strictly BEFORE `backdropPlate` with `ClipScope.None` and `outside_mask`,
 *   ensuring outer shadows are never clipped and never contaminate internal glass refraction.
 * - Rim stroke traces the outer rounded rect center (`sw, sh, sr` / `SlotRRect` without inward
 *   `0.5 * spaceScale` inset), matching `0.4.0` stroke alignment.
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
import type { LimChild, LimSlotRef, Prop, Scope } from '@lim/signals-runtime';
import {
  autoBounds,
  backdropOp,
  envelopeBounds,
  makeVisual,
  rrectShape,
  shapeOp,
} from '@lim/signals-widgets';
import { resolveGlassModeForArea, type WindowChromeConfig } from '../contracts/window';
import {
  clampGlassDpr,
  computeGlassOptics,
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

export type GlassSurfaceMode = 'liquid' | 'performance' | 'blur' | 'tint';
export type GlassFallbackKind = 'liquid-to-blur' | 'blur-to-tint';
export type GlassFallbackNoticeListener = (notice: string, kind: GlassFallbackKind) => void;

export const GLASS_FALLBACK_BLUR_NOTICE = '当前设备暂不支持液态玻璃，已自动切换为高斯模糊';
export const GLASS_FALLBACK_TINT_NOTICE = '当前设备暂不支持背景滤镜，已自动切换为半透明材质';
export const GLASS_FALLBACK_AUTO_DISMISS_MS = 3200;

const glassFallbackNoticeSig = signal<string | null>(null);
const fallbackNoticeListeners = new Set<GlassFallbackNoticeListener>();
let sessionGlassFallbackWarned = false;

export function getGlassFallbackNotice(): string | null {
  return glassFallbackNoticeSig();
}

export function dismissGlassFallbackNotice(): void {
  if (untrack(glassFallbackNoticeSig) !== null) {
    glassFallbackNoticeSig(null);
  }
}

export function consumeGlassFallbackNotice(): string | null {
  const current = untrack(glassFallbackNoticeSig);
  if (current === null) return null;
  glassFallbackNoticeSig(null);
  return current;
}

export function registerGlassFallbackNoticeListener(
  listener: GlassFallbackNoticeListener,
): () => void {
  fallbackNoticeListeners.add(listener);
  return () => {
    fallbackNoticeListeners.delete(listener);
  };
}

export function resolveGlassFallbackKind(
  requested: GlassSurfaceMode,
  effective: GlassSurfaceMode,
): GlassFallbackKind | null {
  if ((requested === 'liquid' || requested === 'performance') && effective === 'blur') {
    return 'liquid-to-blur';
  }
  if (
    (requested === 'liquid' || requested === 'performance' || requested === 'blur') &&
    effective === 'tint'
  ) {
    return 'blur-to-tint';
  }
  return null;
}

export function reportGlassFallback(
  requested: GlassSurfaceMode,
  effective: GlassSurfaceMode,
  onNotice?: ((notice: string, kind: GlassFallbackKind) => void) | undefined,
): string | null {
  const kind = resolveGlassFallbackKind(requested, effective);
  if (kind === null || sessionGlassFallbackWarned) {
    return null;
  }
  sessionGlassFallbackWarned = true;
  const notice =
    kind === 'liquid-to-blur' ? GLASS_FALLBACK_BLUR_NOTICE : GLASS_FALLBACK_TINT_NOTICE;
  glassFallbackNoticeSig(notice);
  onNotice?.(notice, kind);
  for (const listener of fallbackNoticeListeners) {
    listener(notice, kind);
  }
  return notice;
}

export function resetGlassFallbackNoticeForTest(): void {
  sessionGlassFallbackWarned = false;
  glassFallbackNoticeSig(null);
}

export interface GlassSurfaceDynamicInfo {
  readonly spaceScale: number;
  readonly effectiveMode: GlassSurfaceMode;
  readonly dpr: number;
}

export interface GlassSurfaceDynamicProps {
  readonly translationSlot: SlotHandle<'matrix'>;
  readonly shapeRectSlot: SlotHandle<'vec4'>;
  readonly radiusSlot?: SlotHandle<'scalar'> | undefined;
  readonly opacitySlot?: SlotHandle<'scalar'> | undefined;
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
  readonly mode?: Prop<GlassSurfaceMode | undefined> | undefined;
  /** Optional window chrome config used for per-plate physical-area glass mode decision when `mode` is omitted. */
  readonly chrome?: Prop<WindowChromeConfig | null | undefined> | undefined;
  readonly material?: Prop<GlassMaterial | undefined> | undefined;
  readonly width: Prop<number>;
  readonly height: Prop<number>;
  readonly radius: Prop<number>;
  readonly light: Prop<boolean>;
  /** Optional theme dark flag for `<ElevationShadow>` opacity tokens (defaults to `!light`). */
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
  if (raw === 'large') return 'large';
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
  const materialVal = (): GlassMaterial => readPropOr(props.material, 'clear');
  const widthVal = () => Math.max(0, readProp(props.width));
  const heightVal = () => Math.max(0, readProp(props.height));
  const envWidthVal = () =>
    dynamic !== undefined ? Math.max(0, readProp(dynamic.envelopeWidth)) : widthVal();
  const envHeightVal = () =>
    dynamic !== undefined ? Math.max(0, readProp(dynamic.envelopeHeight)) : heightVal();
  const radiusVal = () => Math.max(0, readProp(props.radius));
  const lightVal = () => readProp(props.light);
  const shadowDarkVal = (): boolean => {
    const explicit = readProp(props.dark);
    return explicit !== undefined ? explicit : !lightVal();
  };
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
  const blurFilter = createBackdropFilter(
    scope,
    () => tierAfterLiquid() === 'blur',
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
        reportGlassFallback(req, eff, props.onGlassFallbackNotice);
      });
    }
  });

  // Sync uniform slots for liquid/performance modes without rebuilding the filter DAG.
  effect(scope, () => {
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
      syncUniformSlots(res.slots, mode, mat, envW, envH, r, light, origin);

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
  let activeToneRimPaint: ReactivePaintHandle | null = null;
  const toneRimPaintSig = signal<ReactivePaintHandle | null>(null);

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
      glassTintColor(effectiveMode(), fromLightVal()),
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

    if (rimWidthDp > 0) {
      const fromRimSlot = createDerivedSlot(scope, SlotKind.Vec4, (): Vec4 =>
        glassRimColor(fromLightVal()),
      );
      const toRimSlot = createDerivedSlot(scope, SlotKind.Vec4, (): Vec4 =>
        glassRimColor(toLightVal()),
      );

      scope.onResourceDispose(NativeResourcePhase.Reactive, () => {
        if (activeToneRimPaint !== null) {
          const prev = activeToneRimPaint;
          skia().destroyReactive(prev);
          activeToneRimPaint = null;
          toneRimPaintSig(null);
        }
      });

      watch(
        scope,
        () => rimWidthDp * plateSpaceScale(),
        (strokeWidth) => {
          const nextPaint = skia().bindShaderPaint({
            effect: toneEffect.handle,
            uniforms: {
              u_tone: toneSlot,
              u_from: fromRimSlot.handle,
              u_to: toRimSlot.handle,
            },
            paint: {
              style: PaintStyle.Stroke,
              strokeWidth,
              antiAlias: true,
            },
          });
          const prev = activeToneRimPaint;
          activeToneRimPaint = nextPaint;
          toneRimPaintSig(nextPaint);
          if (prev !== null) {
            deferDisposeReactive(prev);
          }
        },
        { immediate: true },
      );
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

  // Optional outer GPU finite-support elevation shadow mounted strictly BEFORE `backdropPlate`.
  const shadowNode = Show({
    when: () => shadowLevelVal() !== null,
    children: (shadowScope) => {
      const level = () => shadowLevelVal() ?? 'small';
      if (dynamic !== undefined) {
        return ElevationShadow(shadowScope, {
          level,
          dark: shadowDarkVal,
          width: envWidthVal,
          height: envHeightVal,
          rectSlot: dynamic.shapeRectSlot,
          ...(dynamic.radiusSlot !== undefined ? { radiusSlot: dynamic.radiusSlot } : {}),
          ...(dynamic.opacitySlot !== undefined ? { opacitySlot: dynamic.opacitySlot } : {}),
          spaceScale: plateSpaceScale,
          transformSlot: dynamic.translationSlot,
        });
      }
      return ElevationShadow(shadowScope, {
        level,
        dark: shadowDarkVal,
        width: widthVal,
        height: heightVal,
        radius: () => Math.min(radiusVal(), widthVal() * 0.5, heightVal() * 0.5),
      });
    },
  });

  let backdropPlate: LimChild;
  let rimPlate: LimChild = null;

  if (dynamic !== undefined) {
    const rimWidthDp = dynamic.rimWidthDp ?? 1;

    if (dynamic.opacitySlot !== undefined) {
      const opacitySlot = dynamic.opacitySlot;
      const outerVisual = computed<VisualSpec>(() => ({
        shape: buildSlotRRectShape(dynamic),
        clip: ClipScope.Children,
        hit: HitMode.IgnoreSubtree,
        transform: dynamic.translationSlot,
      }));

      const innerVisual = computed<VisualSpec>(() => {
        const envW = envWidthVal();
        const envH = envHeightVal();
        const light = lightVal();
        const mode = effectiveMode();
        const spaceScale = plateSpaceScale();

        const liquidFilter = liquidFilterSig();
        const activeFilter =
          mode === 'liquid' || mode === 'performance'
            ? liquidFilter
            : mode === 'blur'
              ? blurFilter()
              : null;

        const tint = glassTintColor(mode, light);

        const content: DrawOp[] = [
          shapeOp(toneTintPaint ?? { color: tint, antiAlias: true }, { bounds: autoBounds() }),
        ];

        const layer: SaveLayerSpec = {
          opacity: opacitySlot,
          ...(activeFilter !== null
            ? {
                backdrop: activeFilter,
                backdropTileMode: TileMode.Clamp,
                bounds: envelopeBounds([
                  -BACKDROP_OUTSET_DP * spaceScale,
                  -BACKDROP_OUTSET_DP * spaceScale,
                  (envW + BACKDROP_OUTSET_DP) * spaceScale,
                  (envH + BACKDROP_OUTSET_DP) * spaceScale,
                ]),
              }
            : {}),
        };

        return {
          shape: buildSlotRRectShape(dynamic),
          clip: ClipScope.Content,
          hit: HitMode.IgnoreSubtree,
          layer,
          content,
        };
      });

      const innerPlate = LimNode({
        style: plateStyle,
        visual: innerVisual,
      });

      backdropPlate = LimNode(
        {
          style: plateStyle,
          visual: outerVisual,
        },
        innerPlate,
      );

      if (rimWidthDp > 0) {
        const dynamicOpacityRimVisual = computed<VisualSpec>(() => {
          const light = lightVal();
          const spaceScale = plateSpaceScale();
          const rim = glassRimColor(light);
          const rimPaint = toneRimPaintSig();

          return {
            shape: buildSlotRRectShape(dynamic),
            clip: ClipScope.None,
            hit: HitMode.IgnoreSubtree,
            transform: dynamic.translationSlot,
            layer: { opacity: opacitySlot },
            content: [
              shapeOp(
                rimPaint ?? {
                  color: rim,
                  style: PaintStyle.Stroke,
                  strokeWidth: rimWidthDp * spaceScale,
                  antiAlias: true,
                },
                {
                  geometry: buildSlotRRectShape(dynamic),
                  bounds: autoBounds(),
                },
              ),
            ],
          };
        });

        rimPlate = LimNode({
          style: plateStyle,
          visual: dynamicOpacityRimVisual,
        });
      }
    } else {
      const dynamicPlateVisual = computed<VisualSpec>(() => {
        const envW = envWidthVal();
        const envH = envHeightVal();
        const light = lightVal();
        const mode = effectiveMode();
        const spaceScale = plateSpaceScale();

        const liquidFilter = liquidFilterSig();
        const activeFilter =
          mode === 'liquid' || mode === 'performance'
            ? liquidFilter
            : mode === 'blur'
              ? blurFilter()
              : null;

        const tint = glassTintColor(mode, light);

        const content: DrawOp[] = [
          shapeOp(toneTintPaint ?? { color: tint, antiAlias: true }, { bounds: autoBounds() }),
        ];

        const underlay: DrawOp[] | undefined =
          activeFilter !== null
            ? [
                backdropOp(
                  activeFilter,
                  envelopeBounds([
                    -BACKDROP_OUTSET_DP * spaceScale,
                    -BACKDROP_OUTSET_DP * spaceScale,
                    (envW + BACKDROP_OUTSET_DP) * spaceScale,
                    (envH + BACKDROP_OUTSET_DP) * spaceScale,
                  ]),
                  TileMode.Clamp,
                ),
              ]
            : undefined;

        return {
          shape: buildSlotRRectShape(dynamic),
          clip: ClipScope.Content,
          hit: HitMode.IgnoreSubtree,
          transform: dynamic.translationSlot,
          ...(underlay !== undefined ? { underlay } : {}),
          content,
        };
      });

      backdropPlate = LimNode({
        style: plateStyle,
        visual: dynamicPlateVisual,
      });

      if (rimWidthDp > 0) {
        const dynamicRimVisual = computed<VisualSpec>(() => {
          const light = lightVal();
          const spaceScale = plateSpaceScale();
          const rim = glassRimColor(light);
          const rimPaint = toneRimPaintSig();

          return {
            shape: buildSlotRRectShape(dynamic),
            clip: ClipScope.None,
            hit: HitMode.IgnoreSubtree,
            transform: dynamic.translationSlot,
            content: [
              shapeOp(
                rimPaint ?? {
                  color: rim,
                  style: PaintStyle.Stroke,
                  strokeWidth: rimWidthDp * spaceScale,
                  antiAlias: true,
                },
                {
                  geometry: buildSlotRRectShape(dynamic),
                  bounds: autoBounds(),
                },
              ),
            ],
          };
        });

        rimPlate = LimNode({
          style: plateStyle,
          visual: dynamicRimVisual,
        });
      }
    }
  } else {
    const plateVisual = computed<VisualSpec>(() => {
      const w = widthVal();
      const h = heightVal();
      const r = Math.min(radiusVal(), w * 0.5, h * 0.5);
      const light = lightVal();
      const mode = effectiveMode();
      const origin = originVal();
      const ox = origin !== undefined && Number.isFinite(origin[0]) ? origin[0] : 0;
      const oy = origin !== undefined && Number.isFinite(origin[1]) ? origin[1] : 0;

      const liquidFilter = liquidFilterSig();
      const activeFilter =
        mode === 'liquid' || mode === 'performance'
          ? liquidFilter
          : mode === 'blur'
            ? blurFilter()
            : null;

      // Quality mode samples in physical pixel coordinates (`GlassSpace`), keeping layout and
      // child coordinates in logical dp without downscaling and upscaling the backdrop.
      const spaceScale = plateSpaceScale();
      const sw = w * spaceScale;
      const sh = h * spaceScale;
      const sr = r * spaceScale;

      const tint = glassTintColor(mode, light);
      const outerShape: NodeShape =
        sr > 0 ? rrectShape(sw, sh, sr) : { kind: NodeShapeKind.SelfBox };

      const content: DrawOp[] = [
        shapeOp({ color: tint, antiAlias: true }, { bounds: autoBounds() }),
      ];

      const underlay: DrawOp[] | undefined =
        activeFilter !== null
          ? [
              backdropOp(
                activeFilter,
                envelopeBounds([
                  -BACKDROP_OUTSET_DP * spaceScale,
                  -BACKDROP_OUTSET_DP * spaceScale,
                  (w + BACKDROP_OUTSET_DP) * spaceScale,
                  (h + BACKDROP_OUTSET_DP) * spaceScale,
                ]),
                TileMode.Clamp,
              ),
            ]
          : undefined;

      return makeVisual({
        shape: outerShape,
        clip: ClipScope.Content,
        hit: HitMode.IgnoreSubtree,
        ...(spaceScale !== 1 ? { transform: computeGlassSpaceMatrix(ox, oy, spaceScale) } : {}),
        ...(underlay !== undefined ? { underlay } : {}),
        content,
      });
    });

    const staticRimVisual = computed<VisualSpec>(() => {
      const w = widthVal();
      const h = heightVal();
      const r = Math.min(radiusVal(), w * 0.5, h * 0.5);
      const light = lightVal();
      const origin = originVal();
      const ox = origin !== undefined && Number.isFinite(origin[0]) ? origin[0] : 0;
      const oy = origin !== undefined && Number.isFinite(origin[1]) ? origin[1] : 0;

      const spaceScale = plateSpaceScale();
      const sw = w * spaceScale;
      const sh = h * spaceScale;
      const sr = r * spaceScale;

      const rim = glassRimColor(light);
      const outerShape: NodeShape =
        sr > 0 ? rrectShape(sw, sh, sr) : { kind: NodeShapeKind.SelfBox };

      const content: DrawOp[] =
        w > 1 && h > 1
          ? [
              shapeOp(
                {
                  color: rim,
                  style: PaintStyle.Stroke,
                  strokeWidth: spaceScale,
                  antiAlias: true,
                },
                {
                  geometry: outerShape,
                  bounds: autoBounds(),
                },
              ),
            ]
          : [];

      return makeVisual({
        shape: outerShape,
        clip: ClipScope.None,
        hit: HitMode.IgnoreSubtree,
        ...(spaceScale !== 1 ? { transform: computeGlassSpaceMatrix(ox, oy, spaceScale) } : {}),
        ...(content.length > 0 ? { content } : {}),
      });
    });

    backdropPlate = LimNode({
      style: plateStyle,
      visual: plateVisual,
    });

    rimPlate = LimNode({
      style: plateStyle,
      visual: staticRimVisual,
    });
  }

  return LimNode(
    {
      style: containerStyle,
    },
    shadowNode,
    backdropPlate,
    rimPlate,
    ...children,
  );
}
