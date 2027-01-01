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
  SaveLayerSpec,
  SlotHandle,
  TaffyStyle,
  TaffyStyleFull,
  VisualSpec,
} from '@lim/ui-core';
import {
  LimNode,
  NativeResourcePhase,
  computed,
  createBackdropFilter,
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
import { mergeTaffyStyle } from './Flex';

export type GlassSurfaceMode = 'liquid' | 'performance' | 'blur' | 'tint';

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
  readonly envelopeWidth: Prop<number>;
  readonly envelopeHeight: Prop<number>;
  readonly rimWidthDp?: number | undefined;
  readonly onSlotsChange?:
    | ((slots: GlassBackdropSlots | null, info: GlassSurfaceDynamicInfo) => void)
    | undefined;
}

export interface GlassSurfaceProps {
  readonly mode?: Prop<GlassSurfaceMode | undefined> | undefined;
  readonly material?: Prop<GlassMaterial | undefined> | undefined;
  readonly width: Prop<number>;
  readonly height: Prop<number>;
  readonly radius: Prop<number>;
  readonly light: Prop<boolean>;
  readonly dpr?: Prop<number | undefined> | undefined;
  readonly viewportOrigin?: Prop<readonly [number, number] | undefined> | undefined;
  readonly dynamic?: GlassSurfaceDynamicProps | undefined;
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

function buildSlotRRectShape(dynamic: GlassSurfaceDynamicProps, inset?: number): NodeShape {
  return {
    kind: NodeShapeKind.SlotRRect,
    rect: dynamic.shapeRectSlot,
    ...(dynamic.radiusSlot !== undefined ? { radius: dynamic.radiusSlot } : {}),
    ...(inset !== undefined && inset > 0 ? { inset } : {}),
  };
}

export function GlassSurface(
  scope: Scope,
  props: GlassSurfaceProps,
  ...children: LimChild[]
): LimChild {
  const dynamic = props.dynamic;
  const requestedMode = (): GlassSurfaceMode => readPropOr(props.mode, 'liquid');
  const materialVal = (): GlassMaterial => readPropOr(props.material, 'clear');
  const widthVal = () => Math.max(0, readProp(props.width));
  const heightVal = () => Math.max(0, readProp(props.height));
  const envWidthVal = () =>
    dynamic !== undefined ? Math.max(0, readProp(dynamic.envelopeWidth)) : widthVal();
  const envHeightVal = () =>
    dynamic !== undefined ? Math.max(0, readProp(dynamic.envelopeHeight)) : heightVal();
  const radiusVal = () => Math.max(0, readProp(props.radius));
  const lightVal = () => readProp(props.light);
  const dprVal = () => clampGlassDpr(readPropOr(props.dpr, 1));
  const originVal = (): readonly [number, number] | undefined => readProp(props.viewportOrigin);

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

  const effectiveMode = computed<GlassSurfaceMode>(() => {
    const req = requestedMode();
    if (req === 'liquid' || req === 'performance') {
      if (hostLiquidGlass() === null || liquidFailedSig()) {
        return 'blur';
      }
    }
    return req;
  });

  // Managed Gaussian blur fallback when `effectiveMode() === 'blur'`.
  const blurFilter = createBackdropFilter(
    scope,
    () => effectiveMode() === 'blur',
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
      const activeFilter =
        mode === 'liquid' || mode === 'performance'
          ? liquidFilter
          : mode === 'blur'
            ? blurFilter()
            : null;
      const spaceScale = computeGlassSpaceScale(mode, dpr, activeFilter !== null);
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

  let backdropPlate: LimChild;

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
        const dpr = dprVal();

        const liquidFilter = liquidFilterSig();
        const activeFilter =
          mode === 'liquid' || mode === 'performance'
            ? liquidFilter
            : mode === 'blur'
              ? blurFilter()
              : null;

        const spaceScale = computeGlassSpaceScale(mode, dpr, activeFilter !== null);
        const tint = glassTintColor(mode, light);
        const rim = glassRimColor(light);

        const content: DrawOp[] = [
          shapeOp({ color: tint, antiAlias: true }, { bounds: autoBounds() }),
        ];

        if (rimWidthDp > 0) {
          content.push(
            shapeOp(
              {
                color: rim,
                style: PaintStyle.Stroke,
                strokeWidth: rimWidthDp * spaceScale,
                antiAlias: true,
              },
              {
                geometry: buildSlotRRectShape(dynamic, 0.5 * spaceScale),
                bounds: autoBounds(),
              },
            ),
          );
        }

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
    } else {
      const dynamicPlateVisual = computed<VisualSpec>(() => {
        const envW = envWidthVal();
        const envH = envHeightVal();
        const light = lightVal();
        const mode = effectiveMode();
        const dpr = dprVal();

        const liquidFilter = liquidFilterSig();
        const activeFilter =
          mode === 'liquid' || mode === 'performance'
            ? liquidFilter
            : mode === 'blur'
              ? blurFilter()
              : null;

        const spaceScale = computeGlassSpaceScale(mode, dpr, activeFilter !== null);
        const tint = glassTintColor(mode, light);
        const rim = glassRimColor(light);

        const content: DrawOp[] = [
          shapeOp({ color: tint, antiAlias: true }, { bounds: autoBounds() }),
        ];

        if (rimWidthDp > 0) {
          content.push(
            shapeOp(
              {
                color: rim,
                style: PaintStyle.Stroke,
                strokeWidth: rimWidthDp * spaceScale,
                antiAlias: true,
              },
              {
                geometry: buildSlotRRectShape(dynamic, 0.5 * spaceScale),
                bounds: autoBounds(),
              },
            ),
          );
        }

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
    }
  } else {
    const plateVisual = computed<VisualSpec>(() => {
      const w = widthVal();
      const h = heightVal();
      const r = Math.min(radiusVal(), w * 0.5, h * 0.5);
      const light = lightVal();
      const mode = effectiveMode();
      const dpr = dprVal();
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
      const spaceScale = computeGlassSpaceScale(mode, dpr, activeFilter !== null);
      const sw = w * spaceScale;
      const sh = h * spaceScale;
      const sr = r * spaceScale;

      const tint = glassTintColor(mode, light);
      const rim = glassRimColor(light);

      const content: DrawOp[] = [
        shapeOp({ color: tint, antiAlias: true }, { bounds: autoBounds() }),
      ];

      if (w > 1 && h > 1) {
        const halfStroke = 0.5 * spaceScale;
        const rimRadius = Math.max(0, (r - 0.5) * spaceScale);
        content.push(
          shapeOp(
            {
              color: rim,
              style: PaintStyle.Stroke,
              strokeWidth: spaceScale,
              antiAlias: true,
            },
            {
              geometry: {
                kind: NodeShapeKind.RRect,
                rect: [halfStroke, halfStroke, sw - halfStroke, sh - halfStroke],
                rx: rimRadius,
                ry: rimRadius,
              },
              bounds: autoBounds(),
            },
          ),
        );
      }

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
        shape: sr > 0 ? rrectShape(sw, sh, sr) : { kind: NodeShapeKind.SelfBox },
        clip: ClipScope.Content,
        hit: HitMode.IgnoreSubtree,
        ...(spaceScale !== 1 ? { transform: computeGlassSpaceMatrix(ox, oy, spaceScale) } : {}),
        ...(underlay !== undefined ? { underlay } : {}),
        content,
      });
    });

    backdropPlate = LimNode({
      style: plateStyle,
      visual: plateVisual,
    });
  }

  return LimNode(
    {
      style: containerStyle,
    },
    backdropPlate,
    ...children,
  );
}
