/**
 * Persistent floating NavigationBar + independent Search button aligned 1:1 with
 * `src/chrome.rs` and `src/chrome/navigation.rs`.
 *
 * Architectural invariants:
 * - Mounted once in the persistent chrome layer; route/scroll/load changes never rebuild
 *   nodes or drop in-flight drag gestures.
 * - Zero `SkPicture` recordings/re-recordings during mount, animation, or drag: all 4 tabs
 *   and the unified `<SearchMagnifier>` render directly via native SVG `NodeShapeKind.Path`
 *   with a single shared SkSL tone-mix shader paint driven by `toneAlphaRef`, eliminating
 *   mid-transition dual-layer alpha dips while keeping 120Hz zero JS re-entry.
 * - Track pill and independent search button mount GPU finite-support `<ElevationShadow level="small">`
 *   strictly before their backdrop plates so shadows move 1:1 with `navShift`/`searchShift`
 *   and never contaminate internal glass refraction.
 * - Zero Taffy layout style mutations during lens drag or tab switching; the 4 tab hit
 *   targets inside the track are laid out by Taffy Flexbox (zero hand-calculated offsets).
 * - Zero mid-animation `setVisual` calls (踩坑备忘 #12): offscreen hiding snaps `navShift`
 *   to `HIDDEN_OFFSET_X` inside `onSettled` without toggling reactive visual flags, and
 *   0-frame immediate hides snap directly to `0` (`P1-08`).
 * - Supports `lim-liquid-glass-rquickjs` (`bindDeviceBackdrop` in physical pixels for quality,
 *   `bindBackdrop` for performance), per-plate area-aware Gaussian blur fallback, and translucent
 *   tint tier, with independent retry-safe `Reactive` disposers for track & search filters (P1-07)
 *   and session-deduplicated fallback notice reporting.
 */

import {
  ClipScope,
  FilterNodeKind,
  HitMode,
  NodeShapeKind,
  PaintStyle,
  PathFillType,
  SlotKind,
  StrokeCap,
  StrokeJoin,
  TileMode,
  skia,
  taffy,
  type Color4f,
  type DrawOp,
  type Matrix3,
  type ReactiveImageFilterHandle,
  type SlotHandle,
  type TaffyStyle,
  type Vec2,
  type Vec4,
  type VisualSpec,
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
  fixed,
  shallowArrayEqual,
  signal,
  untrack,
  watch,
  type LimChild,
  type LimSlotRef,
  type Scope,
} from '@lim/signals-runtime';
import {
  A11yRole,
  DragPhase,
  autoBounds,
  backdropOp,
  envelopeBounds,
  makeVisual,
  rrectShape,
  shapeOp,
  useInteractive,
  type DragEvent,
  type InteractionRegistry,
} from '@lim/signals-widgets';
import { ElevationShadow } from '../components/ElevationShadow';
import { reportGlassFallback, type GlassSurfaceMode } from '../components/GlassSurface';
import { SEARCH_MAGNIFIER_NAV_SIZE, SearchMagnifier } from '../components/SearchMagnifier';
import {
  clampGlassDpr,
  computeGlassOptics,
  createGlassEffects,
  hostLiquidGlass,
  type GlassBackdropSlots,
  type GlassEffectsHandle,
  type GlassTier,
} from '../native/glass';
import {
  createLiquidLensController,
  createMatrixTweenController,
  createScalarTweenController,
  createSpringController,
  createVec4TweenController,
  type LiquidLensControllerHandle,
  type MatrixTweenControllerHandle,
  type ScalarTweenControllerHandle,
  type SpringControllerHandle,
  type Vec4TweenControllerHandle,
} from '../native/motion';
import { emitUiIntent } from '../native/uiIntents';
import type { ChromeStore, DockGeometry, DockRect, NavInspectSnapshot } from '../stores/chrome';
import { DURATION, SPRING_PRESETS, smoothCurve } from '../theme/motion';
import { NARROW_BREAKPOINT, color4f, edgeMargin } from '../theme/tokens';
import { destinations } from './Chrome';

export interface NavigationBarProps {
  readonly store: ChromeStore;
  readonly interactions: InteractionRegistry;
}

export interface NavigationBarHandle {
  readonly node: LimChild;
  readonly inspect: () => NavInspectSnapshot;
  readonly active: () => boolean;
  readonly navShiftSlot: SlotHandle<'matrix'>;
  readonly miniShiftSlot: SlotHandle<'matrix'>;
  readonly searchShiftSlot: SlotHandle<'matrix'>;
}

type VisibilityPhase = 'hidden' | 'showing' | 'shown' | 'hiding';

interface NavDockLayout {
  readonly track: DockRect;
  readonly search: DockRect;
  readonly buttons: readonly [DockRect, DockRect, DockRect, DockRect];
  readonly phone: boolean;
}

interface PlateGlassSlots {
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

interface TabMotionState {
  readonly outlineAlphaSlot: LimSlotRef<SlotKind.Scalar>;
  readonly solidAlphaSlot: LimSlotRef<SlotKind.Scalar>;
  readonly iconScaleSlot: LimSlotRef<SlotKind.Matrix>;
  readonly outlineAlphaTween: ScalarTweenControllerHandle;
  readonly solidAlphaTween: ScalarTweenControllerHandle;
  readonly iconScaleTween: MatrixTweenControllerHandle;
}

const POSITION_DURATION_SECS = (DURATION.standard * 1.5) / 1000; // 0.24 s
const PRESS_DURATION_SECS = (DURATION.standard * 0.8) / 1000; // 0.128 s
const CONTRAST_DURATION_SECS = DURATION.standard / 1000; // 0.16 s
const VISIBILITY_DURATION_SECS = DURATION.nav / 1000; // 0.24 s
const BACKDROP_OUTSET_DP = 4;
const BLUR_SIGMA_DP = 9;
const HIDDEN_OFFSET_X = -32768;
const PILL_RADIUS = 9999;
const ICON_BOX_SIZE = 24;
const ICON_PIVOT: Vec2 = [12, 12];
const IDENTITY_VEC4: Vec4 = [1, 1, 0, 0];
const OFFSCREEN_VEC4: Vec4 = [1, 1, HIDDEN_OFFSET_X, 0];
const SHADOW_MATRIX: Matrix3 = [1, 0, 0, 0, 1, 0.42, 0, 0, 1];
const ZERO_COLOR: Vec4 = [0, 0, 0, 0];

const TAB_LABELS = ['首页', '关注', '消息', '我的'] as const;

const DARK_GLASS_RGB: readonly [number, number, number] = [0x17 / 255, 0x19 / 255, 0x1f / 255];
const LIGHT_GLASS_RGB: readonly [number, number, number] = [1, 1, 1];
const LIGHT_INK: Color4f = color4f('#17191f');
const DARK_INK: Color4f = color4f('#ffffff');
const GLYPH_SHADOW_COLOR: Color4f = [0x12 / 255, 0x17 / 255, 0x21 / 255, 0x61 / 255];
const UNREAD_DOT_COLOR: Color4f = color4f('#f45460');

const DARK_RIM_COLOR: Color4f = [1, 1, 1, 110 / 255];
const LIGHT_RIM_COLOR: Color4f = [1, 1, 1, 202 / 255];
const DARK_LENS_FILL: Color4f = [1, 1, 1, 0x2b / 255];
const LIGHT_LENS_FILL: Color4f = [0x10 / 255, 0x13 / 255, 0x19 / 255, 0x12 / 255];
const LENS_BASE_RIM_COLOR: Color4f = [1, 1, 1, 70 / 255];
const LENS_LIFT_FILL_COLOR: Color4f = [1, 1, 1, 56 / 255];
const LENS_LIFT_RIM_COLOR: Color4f = [1, 1, 1, 172 / 255];

/**
 * Single-pass premultiplied RGBA linear tone mixer matching `0.4.0`'s `mix(dark, light, tone)`.
 * Eliminates mid-transition coverage loss and double-layer alpha error with zero SaveLayers.
 */
const NAV_TONE_MIX_SKSL = `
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

// Exact custom 24-unit SVG paths ported 1:1 from `src/chrome.rs::glyph` (native Skia SVG PathSpec).
const HOME_SVG =
  'M2.3 10.4 Q2.3 8.92 3.55 7.87 L10.19 2.48 Q12 1.04 13.81 2.48 L20.45 7.87 ' +
  'Q21.7 8.92 21.7 10.4 V18.79 Q21.7 21.7 18.79 21.7 H15.45 Q14.28 21.7 14.28 20.54 ' +
  'V15.24 C14.28 12.43 9.72 12.43 9.72 15.24 V20.54 Q9.72 21.7 8.55 21.7 H5.21 ' +
  'Q2.3 21.7 2.3 18.79Z';

const FOLLOWING_SVG =
  'M12 2.45 V12 C9.363 12 7.225 9.862 7.225 7.225 C7.225 4.588 9.363 2.45 12 2.45 Z ' +
  'M21.55 12 H12 C12 9.363 14.138 7.225 16.775 7.225 C19.412 7.225 21.55 9.363 21.55 12 Z ' +
  'M12 21.55 V12 C14.637 12 16.775 14.138 16.775 16.775 C16.775 19.412 14.637 21.55 12 21.55 Z ' +
  'M2.45 12 H12 C12 14.637 9.862 16.775 7.225 16.775 C4.588 16.775 2.45 14.637 2.45 12 Z';

const MSG_SELECTED_SVG =
  'M12 1.95 C18.3 1.95 22.96 6.19 22.96 11.81 C22.96 17.4 18.3 21.66 12 21.66 ' +
  'Q9.8 21.66 7.8 20.97 L3.95 22.12 Q1.35 23 1.97 20.34 L3.14 17.4 ' +
  'Q1.04 14.96 1.04 11.81 C1.04 6.19 5.7 1.95 12 1.95 Z ' +
  'M6.1 11.95 a1.35 1.35 0 1 0 2.7 0 a1.35 1.35 0 1 0 -2.7 0 Z ' +
  'M10.65 11.95 a1.35 1.35 0 1 0 2.7 0 a1.35 1.35 0 1 0 -2.7 0 Z ' +
  'M15.2 11.95 a1.35 1.35 0 1 0 2.7 0 a1.35 1.35 0 1 0 -2.7 0 Z';

const MSG_OUTLINE_SVG =
  'M12 2.88 C17.9 2.88 22.02 6.76 22.02 11.81 C22.02 16.8 17.92 20.74 12 20.74 ' +
  'Q9.79 20.74 7.83 20.01 L3.66 21.27 Q2.66 21.55 2.95 20.52 L4.11 17.22 ' +
  'Q1.98 14.83 1.98 11.81 C1.98 6.76 6.36 2.88 12 2.88 Z';

const MSG_OUTLINE_DOTS_SVG =
  'M8.77 11.95 A1.12 1.12 0 1 0 6.53 11.95 A1.12 1.12 0 1 0 8.77 11.95 Z ' +
  'M13.12 11.95 A1.12 1.12 0 1 0 10.88 11.95 A1.12 1.12 0 1 0 13.12 11.95 Z ' +
  'M17.47 11.95 A1.12 1.12 0 1 0 15.23 11.95 A1.12 1.12 0 1 0 17.47 11.95 Z';

const ME_SELECTED_SVG =
  'M16.98 6.65 A4.98 4.98 0 1 0 7.02 6.65 A4.98 4.98 0 1 0 16.98 6.65 Z ' +
  'M2.92 19.94 C3.09 15.67 7.34 13.14 12 13.14 C16.68 13.14 20.93 15.67 21.08 19.94 ' +
  'Q21.2 22.1 18.6 22.1 H5.4 Q2.8 22.1 2.92 19.94Z';

const ME_OUTLINE_SVG =
  'M16.22 7.3 A4.22 4.22 0 1 0 7.78 7.3 A4.22 4.22 0 1 0 16.22 7.3 Z ' +
  'M3.93 19.57 C4.22 16.16 7.44 14.03 12 14.03 C16.61 14.03 19.78 16.16 20.07 19.57 ' +
  'Q20.19 21.15 18.21 21.15 L5.79 21.15 Q3.79 21.15 3.93 19.57Z';

function clampUnit(v: number): number {
  if (v <= 0) return 0;
  if (v >= 1) return 1;
  return v;
}

function sameRect(a: DockRect, b: DockRect): boolean {
  return a.x === b.x && a.y === b.y && a.width === b.width && a.height === b.height;
}

function lensBaseRadius(dock: Pick<DockGeometry, 'buttons'>): number {
  const first = dock.buttons[0];
  return Math.max(1, Math.min(24, Math.min(first.width, first.height) * 0.5 - 4));
}

/**
 * Computes the liquid lens center `(x, y)` and stretched radii `(rx, ry)` in track-local dp.
 * 1:1 aligned with `src/chrome/navigation.rs::lens_geometry`.
 */
export function lensGeometry(
  dock: Pick<DockGeometry, 'track' | 'buttons' | 'phone'>,
  pos: number,
  lift: number,
): readonly [number, number, number, number] {
  const first = dock.buttons[0];
  const other = dock.buttons[1];
  const firstCx = first.x + first.width * 0.5;
  const firstCy = first.y + first.height * 0.5;
  const otherCx = other.x + other.width * 0.5;
  const otherCy = other.y + other.height * 0.5;
  const t = Math.max(-0.055, Math.min(3.055, pos));
  const x = firstCx - dock.track.x + (otherCx - firstCx) * t;
  const y = firstCy - dock.track.y + (otherCy - firstCy) * t;
  const radius = lensBaseRadius(dock);
  const stretch = Math.abs(t - Math.round(t)) * 2;
  const along = radius * (1 + 0.1 * lift + 0.15 * stretch);
  const across = radius * (1 + 0.1 * lift - 0.04 * stretch);
  return dock.phone ? [x, y, along, across] : [x, y, across, along];
}

function lensTransformVec(
  dock: Pick<DockGeometry, 'track' | 'buttons' | 'phone'>,
  pos: number,
  lift: number,
): { readonly vec: Vec4; readonly pivot: Vec2 } {
  const [lx, ly, rx, ry] = lensGeometry(dock, pos, lift);
  const baseR = lensBaseRadius(dock);
  return {
    vec: [rx / baseR, ry / baseR, lx - baseR, ly - baseR],
    pivot: [baseR, baseR],
  };
}

function positionFromLensVec(
  dock: Pick<DockGeometry, 'track' | 'buttons' | 'phone'>,
  vec: Vec4,
): number {
  const baseR = lensBaseRadius(dock);
  const first = dock.buttons[0];
  const other = dock.buttons[1];
  if (dock.phone) {
    const firstCx = first.x + first.width * 0.5;
    const otherCx = other.x + other.width * 0.5;
    const step = otherCx - firstCx;
    if (Math.abs(step) <= 1e-6) return 0;
    const lx = vec[2] + baseR;
    return (lx - (firstCx - dock.track.x)) / step;
  }
  const firstCy = first.y + first.height * 0.5;
  const otherCy = other.y + other.height * 0.5;
  const step = otherCy - firstCy;
  if (Math.abs(step) <= 1e-6) return 0;
  const ly = vec[3] + baseR;
  return (ly - (firstCy - dock.track.y)) / step;
}

function tabIconTargets(
  tabIndex: number,
  pos: number,
  lift: number,
): readonly [number, number, number] {
  const weight = clampUnit(1 - Math.abs(pos - tabIndex));
  const solid = smoothCurve(clampUnit((weight - 0.18) / 0.64));
  const outline = 1 - solid;
  const size = (23 - weight * 1.5) * (1 + 0.1 * lift * weight);
  return [outline, solid, size / ICON_BOX_SIZE];
}

function glassTintColor(mode: GlassSurfaceMode, light: boolean): Color4f {
  if (light) {
    const a = mode === 'tint' ? 212 / 255 : mode === 'blur' ? 148 / 255 : 120 / 255;
    return [LIGHT_GLASS_RGB[0], LIGHT_GLASS_RGB[1], LIGHT_GLASS_RGB[2], a];
  }
  const a = mode === 'tint' ? 171 / 255 : mode === 'blur' ? 81 / 255 : 8 / 255;
  return [DARK_GLASS_RGB[0], DARK_GLASS_RGB[1], DARK_GLASS_RGB[2], a];
}

function hiddenTravelVec(width: number, safe: readonly [number, number, number, number]): Vec4 {
  if (width <= NARROW_BREAKPOINT) {
    return [1, 1, 0, 104 + safe[2]];
  }
  return [1, 1, -(edgeMargin(width) + 84 + safe[3]), 0];
}

function computeGlassSpaceMatrix(rect: DockRect, spaceScale: number): Matrix3 | undefined {
  if (spaceScale === 1) return undefined;
  const inv = 1 / spaceScale;
  const tx = Math.round(rect.x * spaceScale) / spaceScale - rect.x;
  const ty = Math.round(rect.y * spaceScale) / spaceScale - rect.y;
  return [inv, 0, tx, 0, inv, ty, 0, 0, 1];
}

function allocatePlateGlassSlots(
  scope: Scope,
  existingLensGeom?: LimSlotRef<SlotKind.Vec4>,
  existingLensLift?: LimSlotRef<SlotKind.Scalar>,
): PlateGlassSlots {
  const viewportMeta = createSlot(scope, SlotKind.Vec4, [0, 0, 0, 0]);
  const trackGeom = createSlot(scope, SlotKind.Vec4, [0, 0, 0, 0]);
  const lensGeom = existingLensGeom ?? createSlot(scope, SlotKind.Vec4, [0, 0, 0, 0]);
  const lensState = createSlot(scope, SlotKind.Vec4, [0.28, 0, 8, 0]);
  const lensLift = existingLensLift ?? createSlot(scope, SlotKind.Scalar, 0.28);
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

export function NavigationBar(scope: Scope, props: NavigationBarProps): NavigationBarHandle {
  const { store, interactions } = props;
  const t = taffy();

  // Persistent transform slots owned by NavigationBar's scope (never recreated across routes).
  const navShiftRef = createSlot(scope, SlotKind.Matrix, skia().Matrix.identity());
  const miniShiftRef = createSlot(scope, SlotKind.Matrix, skia().Matrix.identity());
  const searchShiftRef = createSlot(scope, SlotKind.Matrix, skia().Matrix.identity());

  // Lens uniform slots bound to native 120Hz controllers and liquid-glass backdrop.
  const lensGeomRef = createSlot(scope, SlotKind.Vec4, [0, 0, 0, 0]);
  const lensLiftRef = createSlot(scope, SlotKind.Scalar, 0.28);

  // Initial state (resolved before tone slot so frame 0 matches `initialLight` with zero flash).
  let initialized = untrack(store.synced);
  const initialEnabled = initialized && untrack(store.navEnabled);
  const initialSelected = untrack(store.selectedIndex);
  const initialLight = untrack(store.navLight);
  const initialTone = initialLight ? 1 : 0;

  // Native visual slots for lens oval, press lift overlay, and single-source tone mix (`0=dark, 1=light`).
  const lensMatrixRef = createSlot(scope, SlotKind.Matrix, skia().Matrix.identity());
  const lensLiftAlphaRef = createSlot(scope, SlotKind.Scalar, 0);
  const toneAlphaRef = createSlot(scope, SlotKind.Scalar, initialTone);

  // Structural nav dock layout: ignores `mini` changes on primary <-> secondary transitions and
  // preserves pre-IME coordinates while sliding out into search. Zero `setStyle` on drag/tab switch.
  const navDock = computed<NavDockLayout>((prev) => {
    if (prev !== undefined && !store.navEnabled() && store.route() === 'search') {
      return prev;
    }
    const d = store.dock();
    if (
      prev !== undefined &&
      prev.phone === d.phone &&
      sameRect(prev.track, d.track) &&
      sameRect(prev.search, d.search)
    ) {
      return prev;
    }
    return {
      track: d.track,
      search: d.search,
      buttons: d.buttons,
      phone: d.phone,
    };
  });

  const initialDock = untrack(navDock);
  const initialLens = lensTransformVec(initialDock, initialSelected, 0);

  let navVisibilityPhase: VisibilityPhase = initialEnabled ? 'shown' : 'hidden';
  let navTravel: Vec4 = hiddenTravelVec(untrack(store.width), untrack(store.safeInsets));
  let lastDock: NavDockLayout = initialDock;
  let lastTargetPos = initialSelected;
  let lastTargetLift = 0;
  let lastToneTarget = initialTone;

  // Native lim-motion tween controllers (zero per-frame JS re-entry).
  const navShiftTween = createMatrixTweenController(scope, navShiftRef.handle, {
    pivot: [0, 0],
    initial: initialEnabled ? IDENTITY_VEC4 : OFFSCREEN_VEC4,
    curve: 'ease',
    durationSecs: VISIBILITY_DURATION_SECS,
  });
  const miniShiftTween = createMatrixTweenController(scope, miniShiftRef.handle, {
    pivot: [0, 0],
    initial: IDENTITY_VEC4,
    curve: 'ease',
    durationSecs: VISIBILITY_DURATION_SECS,
  });
  const lensMatrixTween = createMatrixTweenController(scope, lensMatrixRef.handle, {
    pivot: initialLens.pivot,
    initial: initialLens.vec,
    curve: 'springCurve',
    durationSecs: POSITION_DURATION_SECS,
  });
  const lensLiftAlphaTween = createScalarTweenController(scope, lensLiftAlphaRef.handle, {
    initial: 0,
    curve: 'ease',
    durationSecs: PRESS_DURATION_SECS,
  });
  const toneTween = createScalarTweenController(scope, toneAlphaRef.handle, {
    initial: initialTone,
    curve: 'ease',
    durationSecs: CONTRAST_DURATION_SECS,
  });

  // Per-tab icon dual-state (outline/solid) tweens.
  const tabMotions: TabMotionState[] = [];
  for (let i = 0; i < 4; i++) {
    const [initOutline, initSolid, initScale] = tabIconTargets(i, initialSelected, 0);
    const outlineAlphaSlot = createSlot(scope, SlotKind.Scalar, initOutline);
    const solidAlphaSlot = createSlot(scope, SlotKind.Scalar, initSolid);
    const iconScaleSlot = createSlot(scope, SlotKind.Matrix, skia().Matrix.identity());

    const outlineAlphaTween = createScalarTweenController(scope, outlineAlphaSlot.handle, {
      initial: initOutline,
      curve: 'ease',
      durationSecs: POSITION_DURATION_SECS,
    });
    const solidAlphaTween = createScalarTweenController(scope, solidAlphaSlot.handle, {
      initial: initSolid,
      curve: 'ease',
      durationSecs: POSITION_DURATION_SECS,
    });
    const iconScaleTween = createMatrixTweenController(scope, iconScaleSlot.handle, {
      pivot: ICON_PIVOT,
      initial: [initScale, initScale, 0, 0],
      curve: 'ease',
      durationSecs: POSITION_DURATION_SECS,
    });

    tabMotions.push({
      outlineAlphaSlot,
      solidAlphaSlot,
      iconScaleSlot,
      outlineAlphaTween,
      solidAlphaTween,
      iconScaleTween,
    });
  }

  // Native 120Hz liquid-glass lens/lift spring controllers.
  const [initLx, initLy, initRx, initRy] = lensGeometry(initialDock, initialSelected, 0);
  const initFactor = 1 + 0.14 * 0.28;
  const lensCtrl: LiquidLensControllerHandle = createLiquidLensController(
    scope,
    lensGeomRef.handle,
    {
      stiffness: SPRING_PRESETS.lens.stiffness,
      damping: SPRING_PRESETS.lens.damping,
      stretchFactor: SPRING_PRESETS.lens.stretchFactor,
      x: initLx,
      y: initLy,
      width: (2 * initRx) / initFactor,
      height: (2 * initRy) / initFactor,
    },
  );
  const liftCtrl: SpringControllerHandle = createSpringController(scope, lensLiftRef.handle, {
    stiffness: SPRING_PRESETS.tactile.stiffness,
    damping: SPRING_PRESETS.tactile.damping,
    mass: SPRING_PRESETS.tactile.mass,
    initial: 0.28,
  });

  // Liquid-glass effects & per-plate backdrop filters with P1-07 independent retryable disposal.
  let effectsHandle: GlassEffectsHandle | null = null;
  let trackGlassSlots: PlateGlassSlots | null = null;
  let searchGlassSlots: PlateGlassSlots | null = null;
  let trackViewportTween: Vec4TweenControllerHandle | null = null;
  let searchViewportTween: Vec4TweenControllerHandle | null = null;
  let trackLensStateTween: Vec4TweenControllerHandle | null = null;
  let trackPointerLightTween: Vec4TweenControllerHandle | null = null;

  let activeTrackFilter: ReactiveImageFilterHandle | null = null;
  let activeSearchFilter: ReactiveImageFilterHandle | null = null;
  const trackLiquidFilterSig = signal<ReactiveImageFilterHandle | null>(null);
  const searchLiquidFilterSig = signal<ReactiveImageFilterHandle | null>(null);
  const liquidFailedSig = signal(false);

  const ensureLiquidResources = (): {
    readonly effectsId: number;
    readonly trackSlots: PlateGlassSlots;
    readonly searchSlots: PlateGlassSlots;
  } | null => {
    const lg = hostLiquidGlass();
    if (lg === null) return null;
    if (effectsHandle === null) {
      effectsHandle = createGlassEffects(scope);
    }
    if (effectsHandle.id === null) return null;
    if (trackGlassSlots === null) {
      trackGlassSlots = allocatePlateGlassSlots(scope, lensGeomRef, lensLiftRef);
      trackViewportTween = createVec4TweenController(scope, trackGlassSlots.viewportMeta.handle, {
        curve: 'ease',
        durationSecs: CONTRAST_DURATION_SECS,
      });
      trackLensStateTween = createVec4TweenController(scope, trackGlassSlots.lensState.handle, {
        initial: [0.28, 0, 8, 0],
        curve: 'ease',
        durationSecs: PRESS_DURATION_SECS,
      });
      trackPointerLightTween = createVec4TweenController(
        scope,
        trackGlassSlots.pointerLight.handle,
        {
          curve: 'ease',
          durationSecs: PRESS_DURATION_SECS,
        },
      );
    }
    if (searchGlassSlots === null) {
      searchGlassSlots = allocatePlateGlassSlots(scope);
      searchViewportTween = createVec4TweenController(scope, searchGlassSlots.viewportMeta.handle, {
        curve: 'ease',
        durationSecs: CONTRAST_DURATION_SECS,
      });
    }
    return {
      effectsId: effectsHandle.id,
      trackSlots: trackGlassSlots,
      searchSlots: searchGlassSlots,
    };
  };

  // P1-07: Register two independent Phase-2 (`Reactive`) disposers so a failure destroying one
  // filter never skips the other, and clear the handle strictly AFTER `destroyReactive` succeeds.
  scope.onResourceDispose(NativeResourcePhase.Reactive, () => {
    if (activeTrackFilter !== null) {
      skia().destroyReactive(activeTrackFilter);
      activeTrackFilter = null;
    }
  });
  scope.onResourceDispose(NativeResourcePhase.Reactive, () => {
    if (activeSearchFilter !== null) {
      skia().destroyReactive(activeSearchFilter);
      activeSearchFilter = null;
    }
  });

  // Per-plate physical-area glass mode decision (P1-09).
  const requestedTrackGlassMode = computed<GlassSurfaceMode>(() => {
    if (!store.synced()) return 'tint';
    const r = navDock().track;
    return store.resolveGlassModeForArea(r.width, r.height);
  });

  const requestedSearchGlassMode = computed<GlassSurfaceMode>(() => {
    if (!store.synced()) return 'tint';
    const r = navDock().search;
    return store.resolveGlassModeForArea(r.width, r.height);
  });

  const trackTierAfterLiquid = computed<GlassSurfaceMode>(() => {
    const req = requestedTrackGlassMode();
    if (
      (req === 'liquid' || req === 'performance') &&
      (hostLiquidGlass() === null || liquidFailedSig())
    ) {
      return 'blur';
    }
    return req;
  });

  const searchTierAfterLiquid = computed<GlassSurfaceMode>(() => {
    const req = requestedSearchGlassMode();
    if (
      (req === 'liquid' || req === 'performance') &&
      (hostLiquidGlass() === null || liquidFailedSig())
    ) {
      return 'blur';
    }
    return req;
  });

  const blurFilter = createBackdropFilter(
    scope,
    () => trackTierAfterLiquid() === 'blur' || searchTierAfterLiquid() === 'blur',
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

  const effectiveTrackGlassMode = computed<GlassSurfaceMode>(() => {
    const tier = trackTierAfterLiquid();
    if (tier === 'blur' && blurFilter() === null) return 'tint';
    return tier;
  });

  const effectiveSearchGlassMode = computed<GlassSurfaceMode>(() => {
    const tier = searchTierAfterLiquid();
    if (tier === 'blur' && blurFilter() === null) return 'tint';
    return tier;
  });

  // Report session-deduplicated fallback notice if NavigationBar's glass degrades.
  effect(scope, () => {
    if (!store.synced()) return;
    const reqTrack = requestedTrackGlassMode();
    const effTrack = effectiveTrackGlassMode();
    if (reqTrack !== effTrack) {
      untrack(() => {
        reportGlassFallback(reqTrack, effTrack);
      });
    }
    const reqSearch = requestedSearchGlassMode();
    const effSearch = effectiveSearchGlassMode();
    if (reqSearch !== effSearch) {
      untrack(() => {
        reportGlassFallback(reqSearch, effSearch);
      });
    }
  });

  // Shared single-pass SkSL tone-mix shader paints (0 SaveLayers, exact constant coverage).
  const toneMixEffect = createRuntimeShader(scope, NAV_TONE_MIX_SKSL);
  const trackDarkTintSlot = createDerivedSlot(scope, SlotKind.Vec4, (): Vec4 =>
    glassTintColor(effectiveTrackGlassMode(), false),
  );
  const trackLightTintSlot = createDerivedSlot(scope, SlotKind.Vec4, (): Vec4 =>
    glassTintColor(effectiveTrackGlassMode(), true),
  );
  const searchDarkTintSlot = createDerivedSlot(scope, SlotKind.Vec4, (): Vec4 =>
    glassTintColor(effectiveSearchGlassMode(), false),
  );
  const searchLightTintSlot = createDerivedSlot(scope, SlotKind.Vec4, (): Vec4 =>
    glassTintColor(effectiveSearchGlassMode(), true),
  );

  const trackTintPaint = createShaderPaint(scope, {
    effect: toneMixEffect.handle,
    uniforms: {
      u_tone: toneAlphaRef.handle,
      u_from: trackDarkTintSlot.handle,
      u_to: trackLightTintSlot.handle,
    },
    paint: { antiAlias: true },
  });
  const searchTintPaint = createShaderPaint(scope, {
    effect: toneMixEffect.handle,
    uniforms: {
      u_tone: toneAlphaRef.handle,
      u_from: searchDarkTintSlot.handle,
      u_to: searchLightTintSlot.handle,
    },
    paint: { antiAlias: true },
  });
  const plateRimPaint = createShaderPaint(scope, {
    effect: toneMixEffect.handle,
    uniforms: {
      u_tone: toneAlphaRef.handle,
      u_from: DARK_RIM_COLOR,
      u_to: LIGHT_RIM_COLOR,
    },
    paint: { style: PaintStyle.Stroke, strokeWidth: 1, antiAlias: true },
  });
  const lensFillPaint = createShaderPaint(scope, {
    effect: toneMixEffect.handle,
    uniforms: {
      u_tone: toneAlphaRef.handle,
      u_from: DARK_LENS_FILL,
      u_to: LIGHT_LENS_FILL,
    },
    paint: { antiAlias: true },
  });
  const tabFillPaint = createShaderPaint(scope, {
    effect: toneMixEffect.handle,
    uniforms: {
      u_tone: toneAlphaRef.handle,
      u_from: DARK_INK,
      u_to: LIGHT_INK,
    },
    paint: { style: PaintStyle.Fill, antiAlias: true },
  });
  const tabStrokePaint = createShaderPaint(scope, {
    effect: toneMixEffect.handle,
    uniforms: {
      u_tone: toneAlphaRef.handle,
      u_from: DARK_INK,
      u_to: LIGHT_INK,
    },
    paint: {
      style: PaintStyle.Stroke,
      strokeWidth: 1.86,
      strokeCap: StrokeCap.Round,
      strokeJoin: StrokeJoin.Round,
      antiAlias: true,
    },
  });
  const tabBoldStrokePaint = createShaderPaint(scope, {
    effect: toneMixEffect.handle,
    uniforms: {
      u_tone: toneAlphaRef.handle,
      u_from: DARK_INK,
      u_to: LIGHT_INK,
    },
    paint: {
      style: PaintStyle.Stroke,
      strokeWidth: 2.18,
      strokeCap: StrokeCap.Round,
      strokeJoin: StrokeJoin.Round,
      antiAlias: true,
    },
  });
  const tabShadowFillPaint = createShaderPaint(scope, {
    effect: toneMixEffect.handle,
    uniforms: {
      u_tone: toneAlphaRef.handle,
      u_from: GLYPH_SHADOW_COLOR,
      u_to: ZERO_COLOR,
    },
    paint: { style: PaintStyle.Fill, antiAlias: true },
  });
  const tabShadowStrokePaint = createShaderPaint(scope, {
    effect: toneMixEffect.handle,
    uniforms: {
      u_tone: toneAlphaRef.handle,
      u_from: GLYPH_SHADOW_COLOR,
      u_to: ZERO_COLOR,
    },
    paint: {
      style: PaintStyle.Stroke,
      strokeWidth: 1.86,
      strokeCap: StrokeCap.Round,
      strokeJoin: StrokeJoin.Round,
      antiAlias: true,
    },
  });
  const tabShadowBoldStrokePaint = createShaderPaint(scope, {
    effect: toneMixEffect.handle,
    uniforms: {
      u_tone: toneAlphaRef.handle,
      u_from: GLYPH_SHADOW_COLOR,
      u_to: ZERO_COLOR,
    },
    paint: {
      style: PaintStyle.Stroke,
      strokeWidth: 2.18,
      strokeCap: StrokeCap.Round,
      strokeJoin: StrokeJoin.Round,
      antiAlias: true,
    },
  });

  function currentShownFraction(): number {
    if (navVisibilityPhase === 'hidden') return 0;
    if (navVisibilityPhase === 'shown') return 1;
    const cur = navShiftTween.current();
    if (navTravel[3] > 1e-4) {
      return clampUnit(1 - cur[3] / navTravel[3]);
    }
    if (navTravel[2] < -1e-4) {
      return clampUnit(1 - cur[2] / navTravel[2]);
    }
    return navVisibilityPhase === 'showing' ? 1 : 0;
  }

  function syncPlateOptics(
    slots: PlateGlassSlots,
    rect: DockRect,
    mode: GlassSurfaceMode,
    tone: number,
  ): void {
    const halfW = rect.width * 0.5;
    const halfH = rect.height * 0.5;
    const innerR = Math.max(0.5, Math.min(halfW, halfH) - 0.45);
    const tier: GlassTier = mode === 'performance' ? 'balanced' : 'ultra';
    const { opticsA, opticsB } = computeGlassOptics('clear', innerR, tier, 0);
    const clampedDispersion = Math.min(opticsA[2], 0.62);

    slots.viewportMeta.set([rect.x, rect.y, 0, tone]);
    slots.trackGeom.set([halfW, halfH, Math.max(0.5, halfW - 0.45), Math.max(0.5, halfH - 0.45)]);
    slots.opticsA.set([opticsA[0], opticsA[1], clampedDispersion, opticsA[3]]);
    slots.opticsB.set(opticsB);
    slots.pointerLight.set([rect.x + 24, rect.y + 4, 0.36, 0]);
  }

  function syncNativeLensTargets(
    dock: NavDockLayout,
    snap: boolean,
    pos: number,
    lift: number,
  ): void {
    const [lx, ly, rx, ry] = lensGeometry(dock, pos, lift);
    const effectiveLift = 0.28 + 0.72 * lift;
    const factor = 1 + 0.14 * effectiveLift;
    if (lensCtrl.id !== null) {
      const w = (2 * rx) / factor;
      const h = (2 * ry) / factor;
      if (snap) {
        lensCtrl.snap(lx, ly, w, h);
      } else {
        lensCtrl.setTarget(lx, ly, w, h);
      }
    } else {
      lensGeomRef.set([lx, ly, rx / factor, ry / factor]);
    }
    if (liftCtrl.id !== null) {
      if (snap) {
        liftCtrl.snap(effectiveLift);
      } else {
        liftCtrl.setTarget(effectiveLift);
      }
    } else {
      lensLiftRef.set(effectiveLift);
    }

    const lensStateTarget: Vec4 = [0.28, lift * 0.65, 8, 0];
    const pointerLightTarget: Vec4 = [
      dock.track.x + 24 + (lx - 24) * lift,
      dock.track.y + 4 + (ly - 12) * lift,
      0.36 + lift * 0.48,
      0,
    ];
    if (trackLensStateTween !== null) {
      if (snap) trackLensStateTween.snap(lensStateTarget);
      else
        trackLensStateTween.start(lensStateTarget, {
          durationSecs: PRESS_DURATION_SECS,
          curve: 'ease',
          reducedMotion: false,
        });
    }
    if (trackPointerLightTween !== null) {
      if (snap) trackPointerLightTween.snap(pointerLightTarget);
      else
        trackPointerLightTween.start(pointerLightTarget, {
          durationSecs: PRESS_DURATION_SECS,
          curve: 'ease',
          reducedMotion: false,
        });
    }
  }

  function syncContrast(dock: NavDockLayout, nextTone: number, snap: boolean): void {
    const toneChanged = Math.abs(nextTone - lastToneTarget) > 1e-5;
    lastToneTarget = nextTone;
    if (snap) {
      toneTween.snap(nextTone);
      trackViewportTween?.snap([dock.track.x, dock.track.y, 0, nextTone]);
      searchViewportTween?.snap([dock.search.x, dock.search.y, 0, nextTone]);
      return;
    }
    if (!toneChanged) {
      return;
    }
    toneTween.start(nextTone, {
      durationSecs: CONTRAST_DURATION_SECS,
      curve: 'ease',
      reducedMotion: false,
    });
    trackViewportTween?.start([dock.track.x, dock.track.y, 0, nextTone], {
      durationSecs: CONTRAST_DURATION_SECS,
      curve: 'ease',
      reducedMotion: false,
    });
    searchViewportTween?.start([dock.search.x, dock.search.y, 0, nextTone], {
      durationSecs: CONTRAST_DURATION_SECS,
      curve: 'ease',
      reducedMotion: false,
    });
  }

  function syncLensAndIcons(
    dock: NavDockLayout,
    pos: number,
    lift: number,
    live: boolean,
    reduced: boolean,
    forceSnap: boolean,
  ): void {
    const dockChanged = dock !== lastDock;
    const { vec, pivot } = lensTransformVec(dock, pos, lift);

    if (forceSnap || reduced || dockChanged || live) {
      lensMatrixTween.snap(vec, pivot);
      if (live && !reduced && !forceSnap) {
        if (Math.abs(lift - lastTargetLift) > 1e-5) {
          lensLiftAlphaTween.start(lift, {
            durationSecs: PRESS_DURATION_SECS,
            curve: 'ease',
            reducedMotion: false,
          });
        }
      } else {
        lensLiftAlphaTween.snap(lift);
      }
      for (let i = 0; i < 4; i++) {
        const [outline, solid, scale] = tabIconTargets(i, pos, lift);
        const tm = tabMotions[i]!;
        tm.outlineAlphaTween.snap(outline);
        tm.solidAlphaTween.snap(solid);
        tm.iconScaleTween.snap([scale, scale, 0, 0], ICON_PIVOT);
      }
      syncNativeLensTargets(dock, true, pos, lift);
      lastTargetPos = pos;
      lastTargetLift = lift;
      lastDock = dock;
      return;
    }

    const posChanged = Math.abs(pos - lastTargetPos) > 1e-5;
    const liftChanged = Math.abs(lift - lastTargetLift) > 1e-5;
    if (!posChanged && !liftChanged) {
      return;
    }

    const dur = posChanged ? POSITION_DURATION_SECS : PRESS_DURATION_SECS;
    const curve = posChanged ? 'springCurve' : 'ease';
    lensMatrixTween.start(vec, {
      durationSecs: dur,
      curve,
      pivot,
      reducedMotion: false,
    });
    if (liftChanged) {
      lensLiftAlphaTween.start(lift, {
        durationSecs: PRESS_DURATION_SECS,
        curve: 'ease',
        reducedMotion: false,
      });
    }
    for (let i = 0; i < 4; i++) {
      const [outline, solid, scale] = tabIconTargets(i, pos, lift);
      const tm = tabMotions[i]!;
      tm.outlineAlphaTween.start(outline, {
        durationSecs: dur,
        curve: 'ease',
        reducedMotion: false,
      });
      tm.solidAlphaTween.start(solid, {
        durationSecs: dur,
        curve: 'ease',
        reducedMotion: false,
      });
      tm.iconScaleTween.start([scale, scale, 0, 0], {
        durationSecs: dur,
        curve: 'ease',
        pivot: ICON_PIVOT,
        reducedMotion: false,
      });
    }
    syncNativeLensTargets(dock, false, pos, lift);
    lastTargetPos = pos;
    lastTargetLift = lift;
    lastDock = dock;
  }

  function syncSearchShift(sepSearch: boolean): void {
    searchShiftRef.set(
      sepSearch ? skia().Matrix.translate(HIDDEN_OFFSET_X, 0) : skia().Matrix.identity(),
    );
  }

  const handleShowSettled = (): void => {
    if (scope.disposed || scope.closing) return;
    if (navVisibilityPhase === 'showing') {
      navVisibilityPhase = 'shown';
    }
  };

  const handleHideSettled = (): void => {
    if (scope.disposed || scope.closing) return;
    if (navVisibilityPhase !== 'hiding') return;
    navVisibilityPhase = 'hidden';
    // Zero-recompile offscreen hiding (踩坑备忘 #12): snap slot offscreen without touching visuals.
    navShiftTween.snap(OFFSCREEN_VEC4);
  };

  // Rebuild liquid-glass ReactiveImageFilters strictly on structural changes (mode, dock geometry, dpr).
  watch(
    scope,
    () => {
      const d = navDock();
      return [
        store.synced(),
        requestedTrackGlassMode(),
        requestedSearchGlassMode(),
        d.track.x,
        d.track.y,
        d.track.width,
        d.track.height,
        d.search.x,
        d.search.y,
        d.search.width,
        d.search.height,
        clampGlassDpr(store.dpr()),
      ] as const;
    },
    ([synced, trackMode, searchMode, tx, ty, tw, th, sx, sy, sw, sh, dpr]) => {
      const retireActive = (): void => {
        if (activeTrackFilter !== null) {
          const prev = activeTrackFilter;
          activeTrackFilter = null;
          trackLiquidFilterSig(null);
          deferDisposeReactive(prev);
        }
        if (activeSearchFilter !== null) {
          const prev = activeSearchFilter;
          activeSearchFilter = null;
          searchLiquidFilterSig(null);
          deferDisposeReactive(prev);
        }
      };

      const wantTrackLiquid = trackMode === 'liquid' || trackMode === 'performance';
      const wantSearchLiquid = searchMode === 'liquid' || searchMode === 'performance';

      if (!synced || (!wantTrackLiquid && !wantSearchLiquid)) {
        retireActive();
        return;
      }

      const lg = hostLiquidGlass();
      if (lg === null || tw <= 0 || th <= 0 || sw <= 0 || sh <= 0) {
        retireActive();
        return;
      }

      const res = ensureLiquidResources();
      if (res === null) {
        liquidFailedSig(true);
        retireActive();
        return;
      }

      const tone = toneTween.current();
      const trackRect: DockRect = { x: tx, y: ty, width: tw, height: th };
      const searchRect: DockRect = { x: sx, y: sy, width: sw, height: sh };
      syncPlateOptics(res.trackSlots, trackRect, trackMode, tone);
      syncPlateOptics(res.searchSlots, searchRect, searchMode, tone);
      trackViewportTween?.snap([tx, ty, 0, tone]);
      searchViewportTween?.snap([sx, sy, 0, tone]);
      res.searchSlots.lensGeom.set([0, 0, 0, 0]);
      res.searchSlots.lensLift.set(0);

      const trackSpec = {
        tier: (trackMode === 'performance' ? 'balanced' : 'ultra') as GlassTier,
        material: 'clear' as const,
        envelope: [
          -BACKDROP_OUTSET_DP,
          -BACKDROP_OUTSET_DP,
          tw + BACKDROP_OUTSET_DP,
          th + BACKDROP_OUTSET_DP,
        ] as const,
        dpr,
      };
      const searchSpec = {
        tier: (searchMode === 'performance' ? 'balanced' : 'ultra') as GlassTier,
        material: 'clear' as const,
        envelope: [
          -BACKDROP_OUTSET_DP,
          -BACKDROP_OUTSET_DP,
          sw + BACKDROP_OUTSET_DP,
          sh + BACKDROP_OUTSET_DP,
        ] as const,
        dpr,
      };

      let nextTrack: ReactiveImageFilterHandle | null = null;
      let nextSearch: ReactiveImageFilterHandle | null = null;
      try {
        if (wantTrackLiquid) {
          nextTrack =
            trackMode === 'liquid'
              ? lg.bindDeviceBackdrop(res.effectsId, trackSpec, res.trackSlots.handles)
              : lg.bindBackdrop(res.effectsId, trackSpec, res.trackSlots.handles);
        }
        if (wantSearchLiquid) {
          nextSearch =
            searchMode === 'liquid'
              ? lg.bindDeviceBackdrop(res.effectsId, searchSpec, res.searchSlots.handles)
              : lg.bindBackdrop(res.effectsId, searchSpec, res.searchSlots.handles);
        }
      } catch {
        if (nextTrack !== null) {
          skia().destroyReactive(nextTrack);
        }
        liquidFailedSig(true);
        retireActive();
        return;
      }

      liquidFailedSig(false);
      const prevTrack = activeTrackFilter;
      const prevSearch = activeSearchFilter;
      activeTrackFilter = nextTrack;
      activeSearchFilter = nextSearch;
      trackLiquidFilterSig(nextTrack);
      searchLiquidFilterSig(nextSearch);
      if (prevTrack !== null) deferDisposeReactive(prevTrack);
      if (prevSearch !== null) deferDisposeReactive(prevSearch);
      syncNativeLensTargets(untrack(navDock), true, lastTargetPos, lastTargetLift);
    },
    { immediate: true, equals: shallowArrayEqual },
  );

  // Sync chrome route / visibility / contrast / fullscreen / reduced-motion / layout transitions.
  watch(
    scope,
    () =>
      [
        store.synced(),
        store.navEnabled(),
        store.fullscreen(),
        store.selectedIndex(),
        store.navLight(),
        store.separateSearch(),
        store.reduced(),
        store.width(),
        store.safeBottom(),
        store.safeLeft(),
        navDock(),
      ] as const,
    ([synced, enabled, full, selected, light, sepSearch, reduced, width, _sb, _sl, dock]) => {
      const safe = untrack(store.safeInsets);
      const tone = light ? 1 : 0;

      if (!initialized) {
        if (synced) {
          initialized = true;
          navVisibilityPhase = enabled ? 'shown' : 'hidden';
          navTravel = hiddenTravelVec(width, safe);
          navShiftTween.snap(enabled ? IDENTITY_VEC4 : OFFSCREEN_VEC4);
          miniShiftTween.snap(IDENTITY_VEC4);
          syncSearchShift(sepSearch);
          syncContrast(dock, tone, true);
          syncLensAndIcons(dock, selected, 0, false, true, true);
        }
        return;
      }

      syncSearchShift(sepSearch);

      // Visibility & synchronized phone MiniPlayer vertical offset.
      if (full || reduced) {
        navVisibilityPhase = enabled ? 'shown' : 'hidden';
        navTravel = hiddenTravelVec(width, safe);
        navShiftTween.snap(enabled ? IDENTITY_VEC4 : OFFSCREEN_VEC4);
        miniShiftTween.snap(IDENTITY_VEC4);
      } else {
        const travel = hiddenTravelVec(width, safe);
        if (enabled) {
          if (navVisibilityPhase === 'hidden') {
            navVisibilityPhase = 'showing';
            navTravel = travel;
            navShiftTween.start(
              IDENTITY_VEC4,
              {
                durationSecs: VISIBILITY_DURATION_SECS,
                curve: 'ease',
                from: travel,
                reducedMotion: false,
              },
              handleShowSettled,
            );
            if (dock.phone) {
              const lift = dock.track.height + 12;
              miniShiftTween.start(IDENTITY_VEC4, {
                durationSecs: VISIBILITY_DURATION_SECS,
                curve: 'ease',
                from: [1, 1, 0, lift],
                reducedMotion: false,
              });
            } else {
              miniShiftTween.snap(IDENTITY_VEC4);
            }
          } else if (navVisibilityPhase === 'hiding') {
            const curShown = currentShownFraction();
            navVisibilityPhase = 'showing';
            navTravel = travel;
            const fromNav: Vec4 = [1, 1, travel[2] * (1 - curShown), travel[3] * (1 - curShown)];
            navShiftTween.start(
              IDENTITY_VEC4,
              {
                durationSecs: VISIBILITY_DURATION_SECS,
                curve: 'ease',
                from: fromNav,
                reducedMotion: false,
              },
              handleShowSettled,
            );
            if (dock.phone) {
              const lift = dock.track.height + 12;
              miniShiftTween.start(IDENTITY_VEC4, {
                durationSecs: VISIBILITY_DURATION_SECS,
                curve: 'ease',
                from: [1, 1, 0, lift * (1 - curShown)],
                reducedMotion: false,
              });
            } else {
              miniShiftTween.snap(IDENTITY_VEC4);
            }
          } else if (!dock.phone) {
            miniShiftTween.snap(IDENTITY_VEC4);
          }
        } else {
          if (navVisibilityPhase === 'shown') {
            navVisibilityPhase = 'hiding';
            navTravel = travel;
            navShiftTween.start(
              travel,
              {
                durationSecs: VISIBILITY_DURATION_SECS,
                curve: 'ease',
                from: IDENTITY_VEC4,
                reducedMotion: false,
              },
              handleHideSettled,
            );
            if (dock.phone) {
              const lift = dock.track.height + 12;
              miniShiftTween.start(IDENTITY_VEC4, {
                durationSecs: VISIBILITY_DURATION_SECS,
                curve: 'ease',
                from: [1, 1, 0, -lift],
                reducedMotion: false,
              });
            } else {
              miniShiftTween.snap(IDENTITY_VEC4);
            }
          } else if (navVisibilityPhase === 'showing') {
            const curShown = currentShownFraction();
            if (curShown <= 1e-4) {
              // P1-08: 0-frame immediate hide snaps directly to 0 / hidden without a synthetic jump.
              navVisibilityPhase = 'hidden';
              navTravel = travel;
              navShiftTween.snap(OFFSCREEN_VEC4);
              miniShiftTween.snap(IDENTITY_VEC4);
            } else {
              navVisibilityPhase = 'hiding';
              navTravel = travel;
              const fromNav: Vec4 = [1, 1, travel[2] * (1 - curShown), travel[3] * (1 - curShown)];
              navShiftTween.start(
                travel,
                {
                  durationSecs: VISIBILITY_DURATION_SECS,
                  curve: 'ease',
                  from: fromNav,
                  reducedMotion: false,
                },
                handleHideSettled,
              );
              if (dock.phone) {
                const lift = dock.track.height + 12;
                miniShiftTween.start(IDENTITY_VEC4, {
                  durationSecs: VISIBILITY_DURATION_SECS,
                  curve: 'ease',
                  from: [1, 1, 0, -lift * curShown],
                  reducedMotion: false,
                });
              } else {
                miniShiftTween.snap(IDENTITY_VEC4);
              }
            }
          } else if (!dock.phone) {
            miniShiftTween.snap(IDENTITY_VEC4);
          }
        }
      }

      // Snap contrast immediately when already settled hidden to avoid invisible animations.
      const hiddenAndSettled = !enabled && navVisibilityPhase === 'hidden';
      syncContrast(dock, tone, reduced || hiddenAndSettled);

      if (!untrack(store.navTracking)) {
        syncLensAndIcons(dock, selected, 0, false, reduced, false);
      }
    },
    { equals: shallowArrayEqual },
  );

  // Sync continuous drag / press gestures from ChromeStore.
  watch(
    scope,
    () => store.navGesture(),
    (g) => {
      const reduced = untrack(store.reduced);
      const dock = untrack(navDock);
      if (g.livePosition !== null) {
        syncLensAndIcons(dock, g.livePosition, g.targetLift, true, reduced, false);
      } else {
        syncLensAndIcons(dock, g.targetPosition, g.targetLift, false, reduced, false);
      }
    },
  );

  // Sync initial search visibility & liquid-glass uniform snapshot.
  syncSearchShift(untrack(store.separateSearch));
  syncNativeLensTargets(initialDock, true, initialSelected, 0);

  // Guard against double navigation when a host emits both DragPhase.Up and Click on tap.
  let suppressNextTrackClick = false;

  const resolveEventTrackPos = (ev: DragEvent): readonly [number, number] | null => {
    const d = untrack(navDock);
    if (ev.pointer.localPos !== null) {
      return [d.track.x + ev.pointer.localPos[0], d.track.y + ev.pointer.localPos[1]];
    }
    return [ev.pointer.viewportPos[0], ev.pointer.viewportPos[1]];
  };

  const trackInteractive = useInteractive(scope, interactions, {
    onDragEvent: (ev) => {
      if (!untrack(store.navEnabled)) return;
      const d = untrack(navDock);
      if (ev.phase === DragPhase.Cancel) {
        suppressNextTrackClick = false;
        store.cancelNavDrag();
        return;
      }
      const pos = resolveEventTrackPos(ev);
      if (pos === null) {
        if (ev.phase === DragPhase.Up) {
          store.cancelNavDrag();
        }
        return;
      }
      const [vx, vy] = pos;
      if (ev.phase === DragPhase.Down) {
        suppressNextTrackClick = false;
        store.beginNavDrag(null, vx, vy, d.track, d.phone);
      } else if (ev.phase === DragPhase.Move) {
        store.moveNavDrag(vx, vy);
      } else if (ev.phase === DragPhase.Up) {
        const wasDragging = untrack(store.navDragging);
        const dest = store.endNavDrag(vx, vy, !wasDragging);
        suppressNextTrackClick = true;
        if (dest !== null) {
          emitUiIntent({ kind: 'go', route: dest });
        }
      }
    },
    onClick: (_handle, pointer) => {
      if (suppressNextTrackClick) {
        suppressNextTrackClick = false;
        return;
      }
      if (!untrack(store.navEnabled)) return;
      const d = untrack(navDock);
      const local = pointer?.localPos;
      if (local !== null && local !== undefined) {
        const span = d.phone ? d.track.width : d.track.height;
        const axis = d.phone ? local[0] : local[1];
        const step = Math.max(1, (span - 12) / 4);
        const idx = Math.max(0, Math.min(3, Math.round((axis - 6) / step - 0.5)));
        const dest = destinations[idx];
        if (dest !== undefined) {
          emitUiIntent({ kind: 'go', route: dest });
        }
      }
    },
    trackPress: false,
    trackHover: false,
    a11y: {
      role: A11yRole.TabList,
      label: '主导航',
    },
  });

  const fillAbsStyle = fixed<TaffyStyle>({
    position: t.Position.Absolute,
    inset: {
      left: t.LengthPercentageAuto.length(0),
      top: t.LengthPercentageAuto.length(0),
    },
    size: {
      width: t.Dimension.percent(1),
      height: t.Dimension.percent(1),
    },
  });

  const iconBounds = envelopeBounds([-1, -1, 25, 25]);

  const iconBoxStyle = fixed<TaffyStyle>({
    position: t.Position.Relative,
    size: {
      width: t.Dimension.length(ICON_BOX_SIZE),
      height: t.Dimension.length(ICON_BOX_SIZE),
    },
  });

  const tabItemStyle = fixed<TaffyStyle>({
    display: t.Display.Flex,
    alignItems: t.AlignItems.Center,
    justifyContent: t.JustifyContent.Center,
    flexGrow: 1,
    flexBasis: t.Dimension.length(0),
    position: t.Position.Relative,
  });

  const buildTabGlyphOps = (glyphIndex: number, selected: boolean): readonly DrawOp[] => {
    const ops: DrawOp[] = [];
    const pushPath = (
      svg: string,
      shadowPaint: typeof tabShadowFillPaint,
      mainPaint: typeof tabFillPaint,
      fillType?: PathFillType,
    ): void => {
      ops.push(
        shapeOp(shadowPaint.handle, {
          geometry: {
            kind: NodeShapeKind.Path,
            svg,
            ...(fillType !== undefined ? { fillType } : {}),
            matrix: SHADOW_MATRIX,
          },
          bounds: iconBounds,
        }),
        shapeOp(mainPaint.handle, {
          geometry: {
            kind: NodeShapeKind.Path,
            svg,
            ...(fillType !== undefined ? { fillType } : {}),
          },
          bounds: iconBounds,
        }),
      );
    };

    switch (glyphIndex) {
      case 0:
        if (selected) {
          pushPath(HOME_SVG, tabShadowFillPaint, tabFillPaint);
        } else {
          pushPath(HOME_SVG, tabShadowStrokePaint, tabStrokePaint);
        }
        break;
      case 1:
        if (selected) {
          pushPath(FOLLOWING_SVG, tabShadowBoldStrokePaint, tabBoldStrokePaint);
        } else {
          pushPath(FOLLOWING_SVG, tabShadowStrokePaint, tabStrokePaint);
        }
        break;
      case 2:
        if (selected) {
          pushPath(MSG_SELECTED_SVG, tabShadowFillPaint, tabFillPaint, PathFillType.EvenOdd);
        } else {
          pushPath(MSG_OUTLINE_SVG, tabShadowStrokePaint, tabStrokePaint);
          pushPath(MSG_OUTLINE_DOTS_SVG, tabShadowFillPaint, tabFillPaint);
        }
        break;
      case 3:
        if (selected) {
          pushPath(ME_SELECTED_SVG, tabShadowFillPaint, tabFillPaint);
        } else {
          pushPath(ME_OUTLINE_SVG, tabShadowStrokePaint, tabStrokePaint);
        }
        break;
    }
    return ops;
  };

  // 4 Taffy Flex Tab nodes with single-pass tone-mixed vector paths (0 SkPicture recordings).
  const tabHitChildren = destinations.map((dest, idx) => {
    const tabInteractive = useInteractive(scope, interactions, {
      onClick: () => {
        if (suppressNextTrackClick) {
          suppressNextTrackClick = false;
          return;
        }
        if (!untrack(store.navEnabled)) return;
        emitUiIntent({ kind: 'go', route: dest });
      },
      trackPress: false,
      trackHover: false,
      a11y: () => ({
        role: A11yRole.Tab,
        label: TAB_LABELS[idx]!,
        selected: store.selectedIndex() === idx,
      }),
    });

    const tabVisual = computed<VisualSpec>(() => ({
      hit: store.navEnabled() ? HitMode.Auto : HitMode.IgnoreSubtree,
    }));

    const tm = tabMotions[idx]!;
    const outlineOps = buildTabGlyphOps(idx, false);
    const solidOps = buildTabGlyphOps(idx, true);

    const scaledIconNode = LimNode(
      {
        style: fillAbsStyle,
        visual: fixed<VisualSpec>({
          hit: HitMode.IgnoreSubtree,
          transform: tm.iconScaleSlot.handle,
        }),
      },
      LimNode({
        style: fillAbsStyle,
        visual: fixed<VisualSpec>({
          hit: HitMode.IgnoreSubtree,
          layer: { opacity: tm.outlineAlphaSlot.handle },
          content: outlineOps,
        }),
      }),
      LimNode({
        style: fillAbsStyle,
        visual: fixed<VisualSpec>({
          hit: HitMode.IgnoreSubtree,
          layer: { opacity: tm.solidAlphaSlot.handle },
          content: solidOps,
        }),
      }),
    );

    return LimNode(
      {
        style: tabItemStyle,
        visual: tabVisual,
        attach: tabInteractive.attach,
      },
      LimNode(
        {
          style: iconBoxStyle,
          visual: fixed<VisualSpec>({ hit: HitMode.IgnoreSubtree }),
        },
        scaledIconNode,
        ...(idx === 2
          ? [
              Show({
                when: () => store.unread() > 0,
                children: () =>
                  LimNode({
                    style: fixed<TaffyStyle>({
                      position: t.Position.Absolute,
                      inset: {
                        left: t.LengthPercentageAuto.length(19), // 12 + 10.5 - 3.5
                        top: t.LengthPercentageAuto.length(-1), // 12 - 9.5 - 3.5
                      },
                      size: {
                        width: t.Dimension.length(7),
                        height: t.Dimension.length(7),
                      },
                    }),
                    visual: fixed<VisualSpec>({
                      hit: HitMode.IgnoreSubtree,
                      shape: { kind: NodeShapeKind.SelfRRect, radius: 3.5 },
                      content: [
                        {
                          op: 'shape',
                          paint: { color: UNREAD_DOT_COLOR, style: 'fill', antiAlias: true },
                          bounds: autoBounds(),
                        },
                      ],
                    }),
                  }),
              }),
            ]
          : []),
      ),
    );
  });

  const searchInteractive = useInteractive(scope, interactions, {
    onClick: () => {
      if (!untrack(store.navEnabled) || untrack(store.separateSearch)) return;
      emitUiIntent({ kind: 'go', route: 'search' });
    },
    trackPress: false,
    trackHover: false,
    a11y: {
      role: A11yRole.Button,
      label: '搜索',
    },
  });

  // Styles & visuals for persistent tree.
  const rootStyle = computed<TaffyStyle>(() => ({
    position: t.Position.Absolute,
    inset: {
      left: t.LengthPercentageAuto.length(0),
      top: t.LengthPercentageAuto.length(0),
    },
    size: {
      width: t.Dimension.length(store.width()),
      height: t.Dimension.length(store.height()),
    },
  }));

  const rootVisual = fixed<VisualSpec>({
    hit: HitMode.PassThroughSelf,
    transform: navShiftRef.handle,
  });

  const trackWrapperStyle = computed<TaffyStyle>(() => {
    const r = navDock().track;
    return {
      position: t.Position.Absolute,
      inset: {
        left: t.LengthPercentageAuto.length(r.x),
        top: t.LengthPercentageAuto.length(r.y),
      },
      size: {
        width: t.Dimension.length(r.width),
        height: t.Dimension.length(r.height),
      },
    };
  });

  const trackLocalFillStyle = computed<TaffyStyle>(() => {
    const r = navDock().track;
    return {
      position: t.Position.Absolute,
      inset: {
        left: t.LengthPercentageAuto.length(0),
        top: t.LengthPercentageAuto.length(0),
      },
      size: {
        width: t.Dimension.length(r.width),
        height: t.Dimension.length(r.height),
      },
    };
  });

  const trackFaceStyle = computed<TaffyStyle>(() => {
    const d = navDock();
    return {
      display: t.Display.Flex,
      flexDirection: d.phone ? t.FlexDirection.Row : t.FlexDirection.Column,
      alignItems: t.AlignItems.Stretch,
      position: t.Position.Absolute,
      inset: {
        left: t.LengthPercentageAuto.length(0),
        top: t.LengthPercentageAuto.length(0),
      },
      padding: {
        left: t.LengthPercentage.length(6),
        right: t.LengthPercentage.length(6),
        top: t.LengthPercentage.length(6),
        bottom: t.LengthPercentage.length(6),
      },
      size: {
        width: t.Dimension.length(d.track.width),
        height: t.Dimension.length(d.track.height),
      },
    };
  });

  const trackBackdropVisual = computed<VisualSpec>(() => {
    const rect = navDock().track;
    const mode = effectiveTrackGlassMode();
    const dpr = clampGlassDpr(store.dpr());
    const activeFilter =
      mode === 'liquid' || mode === 'performance'
        ? trackLiquidFilterSig()
        : mode === 'blur'
          ? blurFilter()
          : null;

    const spaceScale = mode === 'liquid' && activeFilter !== null ? dpr : 1;
    const sw = rect.width * spaceScale;
    const sh = rect.height * spaceScale;
    const sr = Math.min(sw, sh) * 0.5;
    const transform = computeGlassSpaceMatrix(rect, spaceScale);

    const underlay: DrawOp[] | undefined =
      activeFilter !== null
        ? [
            backdropOp(
              activeFilter,
              envelopeBounds([
                -BACKDROP_OUTSET_DP * spaceScale,
                -BACKDROP_OUTSET_DP * spaceScale,
                (rect.width + BACKDROP_OUTSET_DP) * spaceScale,
                (rect.height + BACKDROP_OUTSET_DP) * spaceScale,
              ]),
              TileMode.Clamp,
            ),
          ]
        : undefined;

    return makeVisual({
      shape: sr > 0 ? rrectShape(sw, sh, sr) : { kind: NodeShapeKind.SelfBox },
      clip: ClipScope.Content,
      hit: HitMode.IgnoreSubtree,
      ...(transform !== undefined ? { transform } : {}),
      ...(underlay !== undefined ? { underlay } : {}),
    });
  });

  // Single-pass tone-mixed plate tint & rim (0 SaveLayers, constant mid-transition coverage).
  const trackPlateVisual = fixed<VisualSpec>(
    makeVisual({
      hit: HitMode.IgnoreSubtree,
      shape: { kind: NodeShapeKind.SelfRRect, radius: PILL_RADIUS },
      underlay: [shapeOp(trackTintPaint.handle, { bounds: autoBounds() })],
      overlay: [
        shapeOp(plateRimPaint.handle, {
          geometry: { kind: NodeShapeKind.SelfRRect, radius: PILL_RADIUS, inset: 0.5 },
          bounds: autoBounds(),
        }),
      ],
    }),
  );

  const searchPlateVisual = fixed<VisualSpec>(
    makeVisual({
      hit: HitMode.IgnoreSubtree,
      shape: { kind: NodeShapeKind.SelfRRect, radius: PILL_RADIUS },
      underlay: [shapeOp(searchTintPaint.handle, { bounds: autoBounds() })],
      overlay: [
        shapeOp(plateRimPaint.handle, {
          geometry: { kind: NodeShapeKind.SelfRRect, radius: PILL_RADIUS, inset: 0.5 },
          bounds: autoBounds(),
        }),
      ],
    }),
  );

  const lensBaseBoxStyle = computed<TaffyStyle>(() => {
    const diameter = lensBaseRadius(navDock()) * 2;
    return {
      position: t.Position.Absolute,
      inset: {
        left: t.LengthPercentageAuto.length(0),
        top: t.LengthPercentageAuto.length(0),
      },
      size: {
        width: t.Dimension.length(diameter),
        height: t.Dimension.length(diameter),
      },
    };
  });

  const lensLayerNode = LimNode(
    {
      style: lensBaseBoxStyle,
      visual: fixed<VisualSpec>({
        hit: HitMode.IgnoreSubtree,
        transform: lensMatrixRef.handle,
      }),
    },
    // Single-pass tone-mixed translucent lens fill (0 SaveLayers, exact linear mix).
    LimNode({
      style: fillAbsStyle,
      visual: fixed<VisualSpec>({
        hit: HitMode.IgnoreSubtree,
        shape: { kind: NodeShapeKind.SelfRRect, radius: PILL_RADIUS },
        content: [shapeOp(lensFillPaint.handle, { bounds: autoBounds() })],
      }),
    }),
    // Base lens rim stroke (rest alpha)
    LimNode({
      style: fillAbsStyle,
      visual: fixed<VisualSpec>({
        hit: HitMode.IgnoreSubtree,
        content: [
          {
            op: 'shape',
            geometry: { kind: NodeShapeKind.SelfRRect, radius: PILL_RADIUS, inset: 0.5 },
            paint: { color: LENS_BASE_RIM_COLOR, style: 'stroke', strokeWidth: 1, antiAlias: true },
            bounds: autoBounds(),
          },
        ],
      }),
    }),
    // Pressed/dragged lift specular highlight + intensified rim (0-draw skip when lift === 0)
    LimNode({
      style: fillAbsStyle,
      visual: fixed<VisualSpec>({
        hit: HitMode.IgnoreSubtree,
        shape: { kind: NodeShapeKind.SelfRRect, radius: PILL_RADIUS },
        layer: { opacity: lensLiftAlphaRef.handle },
        content: [
          {
            op: 'shape',
            paint: { color: LENS_LIFT_FILL_COLOR, style: 'fill', antiAlias: true },
            bounds: autoBounds(),
          },
          {
            op: 'shape',
            geometry: { kind: NodeShapeKind.SelfRRect, radius: PILL_RADIUS, inset: 0.5 },
            paint: { color: LENS_LIFT_RIM_COLOR, style: 'stroke', strokeWidth: 1, antiAlias: true },
            bounds: autoBounds(),
          },
        ],
      }),
    }),
  );

  const trackFaceVisual = computed<VisualSpec>(() =>
    makeVisual({
      hit: store.navEnabled() ? HitMode.Auto : HitMode.IgnoreSubtree,
    }),
  );

  const searchWrapperStyle = computed<TaffyStyle>(() => {
    const r = navDock().search;
    return {
      position: t.Position.Absolute,
      inset: {
        left: t.LengthPercentageAuto.length(r.x),
        top: t.LengthPercentageAuto.length(r.y),
      },
      size: {
        width: t.Dimension.length(r.width),
        height: t.Dimension.length(r.height),
      },
    };
  });

  const searchWrapperVisual = fixed<VisualSpec>({
    hit: HitMode.PassThroughSelf,
    transform: searchShiftRef.handle,
  });

  const searchLocalFillStyle = computed<TaffyStyle>(() => {
    const r = navDock().search;
    return {
      position: t.Position.Absolute,
      inset: {
        left: t.LengthPercentageAuto.length(0),
        top: t.LengthPercentageAuto.length(0),
      },
      size: {
        width: t.Dimension.length(r.width),
        height: t.Dimension.length(r.height),
      },
    };
  });

  const searchFaceStyle = computed<TaffyStyle>(() => {
    const r = navDock().search;
    return {
      display: t.Display.Flex,
      alignItems: t.AlignItems.Center,
      justifyContent: t.JustifyContent.Center,
      position: t.Position.Absolute,
      inset: {
        left: t.LengthPercentageAuto.length(0),
        top: t.LengthPercentageAuto.length(0),
      },
      size: {
        width: t.Dimension.length(r.width),
        height: t.Dimension.length(r.height),
      },
    };
  });

  const searchBackdropVisual = computed<VisualSpec>(() => {
    const rect = navDock().search;
    const mode = effectiveSearchGlassMode();
    const dpr = clampGlassDpr(store.dpr());
    const activeFilter =
      mode === 'liquid' || mode === 'performance'
        ? searchLiquidFilterSig()
        : mode === 'blur'
          ? blurFilter()
          : null;

    const spaceScale = mode === 'liquid' && activeFilter !== null ? dpr : 1;
    const sw = rect.width * spaceScale;
    const sh = rect.height * spaceScale;
    const sr = Math.min(sw, sh) * 0.5;
    const transform = computeGlassSpaceMatrix(rect, spaceScale);

    const underlay: DrawOp[] | undefined =
      activeFilter !== null
        ? [
            backdropOp(
              activeFilter,
              envelopeBounds([
                -BACKDROP_OUTSET_DP * spaceScale,
                -BACKDROP_OUTSET_DP * spaceScale,
                (rect.width + BACKDROP_OUTSET_DP) * spaceScale,
                (rect.height + BACKDROP_OUTSET_DP) * spaceScale,
              ]),
              TileMode.Clamp,
            ),
          ]
        : undefined;

    return makeVisual({
      shape: sr > 0 ? rrectShape(sw, sh, sr) : { kind: NodeShapeKind.SelfBox },
      clip: ClipScope.Content,
      hit: HitMode.IgnoreSubtree,
      ...(transform !== undefined ? { transform } : {}),
      ...(underlay !== undefined ? { underlay } : {}),
    });
  });

  const searchFaceVisual = computed<VisualSpec>(() =>
    makeVisual({
      hit: store.navEnabled() && !store.separateSearch() ? HitMode.Auto : HitMode.IgnoreSubtree,
    }),
  );

  const trackShadow = ElevationShadow(scope, {
    level: fixed('small'),
    dark: store.dark,
    width: () => navDock().track.width,
    height: () => navDock().track.height,
    radius: () => Math.min(navDock().track.width, navDock().track.height) * 0.5,
  });

  const searchShadow = ElevationShadow(scope, {
    level: fixed('small'),
    dark: store.dark,
    width: () => navDock().search.width,
    height: () => navDock().search.height,
    radius: () => Math.min(navDock().search.width, navDock().search.height) * 0.5,
  });

  const node = LimNode(
    {
      style: rootStyle,
      visual: rootVisual,
    },
    LimNode(
      {
        style: trackWrapperStyle,
        visual: fixed({ hit: HitMode.PassThroughSelf }),
      },
      trackShadow,
      LimNode({
        style: trackLocalFillStyle,
        visual: trackBackdropVisual,
      }),
      LimNode({
        style: trackLocalFillStyle,
        visual: trackPlateVisual,
      }),
      lensLayerNode,
      LimNode(
        {
          style: trackFaceStyle,
          visual: trackFaceVisual,
          attach: trackInteractive.attach,
        },
        ...tabHitChildren,
      ),
    ),
    LimNode(
      {
        style: searchWrapperStyle,
        visual: searchWrapperVisual,
      },
      searchShadow,
      LimNode({
        style: searchLocalFillStyle,
        visual: searchBackdropVisual,
      }),
      LimNode({
        style: searchLocalFillStyle,
        visual: searchPlateVisual,
      }),
      LimNode(
        {
          style: searchFaceStyle,
          visual: searchFaceVisual,
          attach: searchInteractive.attach,
        },
        SearchMagnifier(scope, {
          size: fixed(SEARCH_MAGNIFIER_NAV_SIZE),
          fromColor: fixed(DARK_INK),
          toColor: fixed(LIGHT_INK),
          fromShadow: fixed(true),
          toShadow: fixed(false),
          toneAlphaSlot: toneAlphaRef.handle,
        }),
      ),
    ),
  );

  function active(): boolean {
    if (untrack(store.reduced)) {
      return false;
    }
    if (
      navVisibilityPhase === 'showing' ||
      navVisibilityPhase === 'hiding' ||
      navShiftTween.isActive() ||
      miniShiftTween.isActive() ||
      lensMatrixTween.isActive() ||
      lensLiftAlphaTween.isActive() ||
      toneTween.isActive() ||
      lensCtrl.isActive() ||
      liftCtrl.isActive()
    ) {
      return true;
    }
    for (let i = 0; i < tabMotions.length; i++) {
      const tm = tabMotions[i]!;
      if (
        tm.outlineAlphaTween.isActive() ||
        tm.solidAlphaTween.isActive() ||
        tm.iconScaleTween.isActive()
      ) {
        return true;
      }
    }
    return false;
  }

  function inspect(): NavInspectSnapshot {
    return {
      tracking: untrack(store.navTracking),
      selection: untrack(store.selectedIndex),
      position: positionFromLensVec(untrack(navDock), lensMatrixTween.current()),
      lift: lensLiftAlphaTween.current(),
      shown: currentShownFraction(),
    };
  }

  return {
    node,
    inspect,
    active,
    navShiftSlot: navShiftRef.handle,
    miniShiftSlot: miniShiftRef.handle,
    searchShiftSlot: searchShiftRef.handle,
  };
}
