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
 *   after their backdrop plates so shadows move 1:1 with `navShift`/`searchShift`
 *   and never contaminate internal glass refraction.
 * - Zero Taffy layout style mutations during lens drag or tab switching; the 4 tab hit
 *   targets inside the track are laid out by Taffy Flexbox (zero hand-calculated offsets).
 * - One visibility slot moves both the navigation and the mini player, including
 *   immediate reversals and offscreen hiding, without changing the visual tree.
 * - Supports `lim-liquid-glass-rquickjs` (`bindDeviceBackdrop` in physical pixels for quality,
 *   `bindBackdrop` for performance), per-plate area-aware Gaussian blur fallback, and translucent
 *   tint tier, with independent retry-safe `Reactive` disposers for track & search filters (P1-07)
 *   and session-deduplicated fallback notice reporting.
 */

import {
  engine,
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
  type NodeHandle,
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
import type { GlassSurfaceMode } from '../components/GlassSurface';
import { SEARCH_MAGNIFIER_NAV_SIZE, SearchMagnifier } from '../components/SearchMagnifier';
import {
  clampGlassDpr,
  computeGlassOptics,
  computeGlassSpaceMatrix,
  glassRimShape,
  createGlassEffects,
  hostLiquidGlass,
  type GlassBackdropSlots,
  type GlassEffectsHandle,
  type GlassTier,
} from '../native/glass';
import { createScalarTweenController } from '../native/motion';
import { bindMotionMapping } from '../native/motionMapping';
import { observeWorldRect, type WorldRectSample } from '../native/layoutMeasure';
import { emitUiIntent } from '../native/uiIntents';
import {
  navPosition,
  type ChromeStore,
  type DockGeometry,
  type DockRect,
  type NavInspectSnapshot,
} from '../stores/chrome';
import { DURATION } from '../theme/motion';
import { NARROW_BREAKPOINT, color4f, edgeMargin } from '../theme/tokens';
import { destinations } from './Chrome';

export interface NavigationBarProps {
  readonly searchStore?: import('../stores/search').SearchStore;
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
// The oval is drawn in a fixed 48dp circle and transformed once. Project in final
// ellipse coordinates so the highlight follows the actual stretched radii.
export const LENS_SHINE_SKSL = `
uniform float u_lift;
uniform float4 u_lens;
uniform float u_edge;
uniform float u_dpr;

// Both AA boundaries use the same signed distance in dp. Two Newton steps
// find the nearest point starting at the radial intersection.
float rimCoverage(float2 p, float2 radii) {
  float2 uv = p / max(radii, float2(0.0001));
  float rho = length(uv);
  float bound = (1.0 - rho) * min(radii.x, radii.y);
  float aa = 0.5 / u_dpr;
  if (bound > u_edge + aa || bound < -aa) return 0.0;
  if (rho < 0.0001) return clamp(0.5 + (u_edge - bound) * u_dpr, 0.0, 1.0);
  float2 q = uv / rho;
  for (int i = 0; i < 2; ++i) {
    float2 normalStep = float2(-q.y, q.x);
    float2 tangent = radii * normalStep;
    float2 point = radii * q;
    float2 delta = point - p;
    float slope = dot(tangent, tangent) - dot(delta, point);
    q = normalize(q - normalStep * (dot(delta, tangent) / max(slope, 0.0001)));
  }
  float depth = sign(1.0 - rho) * length(radii * q - p);
  return clamp(0.5 + min(depth, u_edge - depth) * u_dpr, 0.0, 1.0);
}

half4 main(float2 coord) {
  float2 axis = u_lens.zw * float2(0.48, 0.87);
  float2 p = (coord / 24.0 - 1.0) * u_lens.zw;
  float t = clamp(0.5 + 0.5 * dot(p,axis) / max(dot(axis,axis),0.0001), 0.0, 1.0);
  float4 stops = u_edge > 0.0 ? float4(255.0,110.0,54.0,224.0) : float4(100.0,8.0,0.0,32.0);
  float shine = t < 0.32 ? mix(stops.x,stops.y,t/0.32)
    : t < 0.72 ? mix(stops.y,stops.z,(t-0.32)/0.40) : mix(stops.z,stops.w,(t-0.72)/0.28);
  float alpha = u_edge > 0.0 ? floor(70.0+172.0*u_lift) * (u_lift > 0.0 ? shine/255.0 : 1.0) : shine*u_lift;
  if (u_edge > 0.0) alpha *= rimCoverage(p, u_lens.zw);
  return half4(half(alpha/255.0));
}
`;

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
  const searchSeparated = computed(() =>
    props.searchStore
      ? store.route() === 'search' || props.searchStore.flight.leaving() !== null
      : store.separateSearch(),
  );
  const iconSize = signal<number>(SEARCH_MAGNIFIER_NAV_SIZE);
  const searchRect = signal<readonly [number, number, number, number] | null>(null);
  effect(scope, () => {
    const rect = searchRect();
    const size = iconSize();
    if (rect) untrack(() => props.searchStore?.flight.measure('nav', rect, size));
  });
  const measureSearch = (node: NodeHandle) => {
    if (!props.searchStore) return;
    scope.onCleanup(
      observeWorldRect(node, (box) => {
        // Both ancestor transforms are translations. Remove them before publishing
        // the resting endpoint, including while the button is parked offscreen.
        const a = engine().getSlot(navShiftRef.handle);
        const b = engine().getSlot(searchShiftRef.handle);
        searchRect([box.x - a[2] - b[2], box.y - a[5] - b[5], box.width, box.height]);
      }),
    );
  };

  // Lens uniform slots bound to native 120Hz controllers and liquid-glass backdrop.
  const lensShape = createSlot(scope, SlotKind.Vec4, [0, 0, 0, 0]);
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
  const liftRef = createSlot(scope, SlotKind.Scalar, 0);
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

  // Subtract samples from the same layout pass to cancel the common animated nav shift.
  const measurements = Array.from({ length: 5 }, () => signal<WorldRectSample | null>(null));
  const measure = (index: number) => (node: NodeHandle) => {
    const write = measurements[index]!;
    scope.onCleanup(observeWorldRect(node, write));
  };
  const measuredDock = computed<NavDockLayout>((prev) => {
    const dock = navDock();
    const [track, ...tabs] = measurements.map((read) => read());
    if (
      !track ||
      tabs.some((b) => !b || b.epoch !== track.epoch) ||
      Math.abs(track.width - dock.track.width) > 1 ||
      Math.abs(track.height - dock.track.height) > 1
    )
      return dock;
    const button = (i: number): DockRect => {
      const b = tabs[i]!;
      return {
        x: dock.track.x + b.x - track.x,
        y: dock.track.y + b.y - track.y,
        width: b.width,
        height: b.height,
      };
    };
    const buttons: NavDockLayout['buttons'] = [button(0), button(1), button(2), button(3)];
    if (prev && prev.track === dock.track && buttons.every((b, i) => sameRect(b, prev.buttons[i]!)))
      return prev;
    return { ...dock, buttons };
  });
  const positionRef = createSlot(scope, SlotKind.Scalar, initialSelected);
  const shownRef = createSlot(scope, SlotKind.Scalar, initialEnabled ? 1 : 0);
  let navVisibilityPhase: VisibilityPhase = initialEnabled ? 'shown' : 'hidden';
  let lastTargetPos = initialSelected;
  let lastTargetLift = 0;
  let lastToneTarget = initialTone;

  // Native lim-motion tween controllers (zero per-frame JS re-entry).
  const visibilityTween = createScalarTweenController(scope, shownRef.handle, {
    initial: initialEnabled ? 1 : 0,
    curve: 'ease',
    durationSecs: VISIBILITY_DURATION_SECS,
  });
  const positionTween = createScalarTweenController(scope, positionRef.handle, {
    initial: initialSelected,
    curve: 'springCurve',
    durationSecs: POSITION_DURATION_SECS,
  });
  const liftTween = createScalarTweenController(scope, liftRef.handle, {
    initial: 0,
    curve: 'ease',
    durationSecs: PRESS_DURATION_SECS,
  });
  const toneTween = createScalarTweenController(scope, toneAlphaRef.handle, {
    initial: initialTone,
    curve: 'ease',
    durationSecs: CONTRAST_DURATION_SECS,
  });

  const tabMotions: TabMotionState[] = destinations.map(() => ({
    outlineAlphaSlot: createSlot(scope, SlotKind.Scalar, 0),
    solidAlphaSlot: createSlot(scope, SlotKind.Scalar, 0),
    iconScaleSlot: createSlot(scope, SlotKind.Matrix, skia().Matrix.identity()),
  }));

  bindMotionMapping(scope, (m) => {
    const shown = m.read(shownRef.handle);
    const travel = hiddenTravelVec(store.width(), store.safeInsets());
    const hidden = m.sub(1, shown);
    const dock = navDock();
    m.write(
      navShiftRef.handle,
      1,
      0,
      m.select(shown, m.mul(travel[2], hidden), HIDDEN_OFFSET_X),
      0,
      1,
      m.select(shown, m.mul(travel[3], hidden), 0),
    );
    const dy = dock.phone
      ? m.mul(dock.track.height + 12, m.sub(store.navEnabled() ? 1 : 0, shown))
      : 0;
    m.write(miniShiftRef.handle, 1, 0, 0, 0, 1, dy);
  });

  // Liquid-glass effects & per-plate backdrop filters with P1-07 independent retryable disposal.
  let effectsHandle: GlassEffectsHandle | null = null;
  let trackGlassSlots: PlateGlassSlots | null = null;
  let searchGlassSlots: PlateGlassSlots | null = null;
  const opticalSlots = signal<{ track: PlateGlassSlots; search: PlateGlassSlots } | null>(null);
  bindMotionMapping(scope, (m) => {
    const d = measuredDock();
    const pos = m.read(positionRef.handle);
    const lift = m.read(liftRef.handle);
    const t = m.clamp(pos, -0.055, 3.055);
    const [first, second] = d.buttons;
    const x = m.lerp(
      first.x + first.width / 2 - d.track.x,
      second.x + second.width / 2 - d.track.x,
      t,
    );
    const y = m.lerp(
      first.y + first.height / 2 - d.track.y,
      second.y + second.height / 2 - d.track.y,
      t,
    );
    const stretch = m.mul(2, m.abs(m.sub(t, m.round(t))));
    const base = m.add(1, m.mul(0.1, lift));
    const r = lensBaseRadius(d);
    const along = m.mul(r, m.add(base, m.mul(0.15, stretch)));
    const across = m.mul(r, m.sub(base, m.mul(0.04, stretch)));
    const [rx, ry] = d.phone ? ([along, across] as const) : ([across, along] as const);
    m.write(lensShape.handle, x, y, rx, ry);
  });
  bindMotionMapping(scope, (m) => {
    const x = m.read(lensShape.handle, 0),
      y = m.read(lensShape.handle, 1);
    const rx = m.read(lensShape.handle, 2),
      ry = m.read(lensShape.handle, 3);
    const lift = m.read(liftRef.handle);
    const d = measuredDock();
    const pos = m.read(positionRef.handle);
    // The glass shader expands its input by 14% at full optical lift.
    m.write(lensMatrixRef.handle, m.div(rx, 24), 0, m.sub(x, rx), 0, m.div(ry, 24), m.sub(y, ry));
    const opticalLift = m.lerp(0.28, 1, lift);
    const factor = m.add(1, m.mul(0.14, opticalLift));
    m.write(lensGeomRef.handle, x, y, m.div(rx, factor), m.div(ry, factor));
    m.write(lensLiftRef.handle, opticalLift);
    const slots = opticalSlots();
    if (slots) {
      const tone = m.read(toneAlphaRef.handle);
      m.write(slots.track.viewportMeta.handle, d.track.x, d.track.y, 0, tone);
      m.write(slots.search.viewportMeta.handle, d.search.x, d.search.y, 0, tone);
      m.write(slots.track.lensState.handle, 0.28, m.mul(lift, 0.65), 8, 0);
      m.write(
        slots.track.pointerLight.handle,
        m.add(d.track.x, m.lerp(24, x, lift)),
        m.add(d.track.y + 4, m.mul(m.sub(y, 12), lift)),
        m.lerp(0.36, 0.84, lift),
        0,
      );
    }
    tabMotions.forEach((tab, i) => {
      const weight = m.clamp(m.sub(1, m.abs(m.sub(pos, i))), 0, 1);
      const selected = m.curve(m.clamp(m.div(m.sub(weight, 0.18), 0.64), 0, 1), 'smooth');
      const scale = m.div(
        m.mul(m.lerp(23, 21.5, weight), m.add(1, m.mul(0.1, m.mul(lift, weight)))),
        ICON_BOX_SIZE,
      );
      const offset = m.mul(ICON_BOX_SIZE / 2, m.sub(1, scale));
      m.write(tab.outlineAlphaSlot.handle, m.sub(1, selected));
      m.write(tab.solidAlphaSlot.handle, selected);
      m.write(tab.iconScaleSlot.handle, scale, 0, offset, 0, scale, offset);
    });
  });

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
      searchGlassSlots = allocatePlateGlassSlots(scope);
      opticalSlots({ track: trackGlassSlots, search: searchGlassSlots });
    }
    if (!searchGlassSlots) return null;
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
        store.reportGlassFallback(reqTrack, effTrack);
      });
    }
    const reqSearch = requestedSearchGlassMode();
    const effSearch = effectiveSearchGlassMode();
    if (reqSearch !== effSearch) {
      untrack(() => {
        store.reportGlassFallback(reqSearch, effSearch);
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
  const shineEffect = createRuntimeShader(scope, LENS_SHINE_SKSL);
  const lensDpr = createDerivedSlot(scope, SlotKind.Scalar, store.dpr);
  const shinePaint = (edge: boolean) =>
    createShaderPaint(scope, {
      effect: shineEffect.handle,
      uniforms: {
        u_lift: liftRef.handle,
        u_lens: lensShape.handle,
        u_dpr: lensDpr.handle,
        u_edge: edge ? 1 : 0,
      },
      paint: { antiAlias: true },
    });
  const lensShine = shinePaint(false);
  const lensEdge = shinePaint(true);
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

  function syncPlateOptics(slots: PlateGlassSlots, rect: DockRect, mode: GlassSurfaceMode): void {
    const halfW = rect.width * 0.5;
    const halfH = rect.height * 0.5;
    const innerR = Math.max(0.5, Math.min(halfW, halfH) - 0.45);
    const tier: GlassTier = mode === 'performance' ? 'balanced' : 'ultra';
    const { opticsA, opticsB } = computeGlassOptics('clear', innerR, tier, 0);
    const clampedDispersion = Math.min(opticsA[2], 0.62);

    slots.trackGeom.set([halfW, halfH, Math.max(0.5, halfW - 0.45), Math.max(0.5, halfH - 0.45)]);
    slots.opticsA.set([opticsA[0], opticsA[1], clampedDispersion, opticsA[3]]);
    slots.opticsB.set(opticsB);
    if (slots === searchGlassSlots) slots.pointerLight.set([rect.x + 24, rect.y + 4, 0.36, 0]);
  }

  function syncContrast(nextTone: number, snap: boolean): void {
    if (snap) toneTween.snap(nextTone);
    else if (lastToneTarget !== nextTone)
      toneTween.start(nextTone, { durationSecs: CONTRAST_DURATION_SECS, curve: 'ease' });
    lastToneTarget = nextTone;
  }

  function syncLens(pos: number, lift: number, live: boolean, snap: boolean): void {
    if (snap || live) positionTween.snap(pos);
    else if (pos !== lastTargetPos)
      positionTween.start(pos, { durationSecs: POSITION_DURATION_SECS, curve: 'springCurve' });
    if (snap) liftTween.snap(lift);
    else if (lift !== lastTargetLift)
      liftTween.start(lift, { durationSecs: PRESS_DURATION_SECS, curve: 'ease' });
    lastTargetPos = pos;
    lastTargetLift = lift;
  }

  function syncSearchShift(sepSearch: boolean): void {
    if (props.searchStore) return;
    searchShiftRef.set(
      sepSearch ? skia().Matrix.translate(HIDDEN_OFFSET_X, 0) : skia().Matrix.identity(),
    );
  }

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

      const trackRect: DockRect = { x: tx, y: ty, width: tw, height: th };
      const searchRect: DockRect = { x: sx, y: sy, width: sw, height: sh };
      syncPlateOptics(res.trackSlots, trackRect, trackMode);
      syncPlateOptics(res.searchSlots, searchRect, searchMode);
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
        searchSeparated(),
        store.reduced(),
      ] as const,
    ([synced, enabled, full, selected, light, sepSearch, reduced]) => {
      if (!synced) return;
      syncSearchShift(sepSearch);
      const snap = !initialized || full || reduced;
      initialized = true;
      const target = enabled ? 1 : 0;
      const end = enabled ? 'shown' : 'hidden';
      if (!visibilityTween.isActive())
        navVisibilityPhase = visibilityTween.current() > 0 ? 'shown' : 'hidden';
      const pending = enabled ? 'showing' : 'hiding';
      if (
        snap ||
        (!enabled && navVisibilityPhase === 'showing' && visibilityTween.current() <= 1e-4)
      ) {
        visibilityTween.snap(target);
        navVisibilityPhase = end;
      } else if (navVisibilityPhase !== end && navVisibilityPhase !== pending) {
        navVisibilityPhase = pending;
        visibilityTween.start(target, {
          durationSecs: VISIBILITY_DURATION_SECS,
          curve: 'ease',
        });
      }
      syncContrast(light ? 1 : 0, snap || navVisibilityPhase === 'hidden');
      if (!untrack(store.navTracking)) syncLens(selected, 0, false, snap);
      else if (reduced) {
        const g = untrack(store.navGesture);
        syncLens(g.livePosition ?? g.targetPosition, g.targetLift, g.livePosition !== null, true);
      }
    },
    { equals: shallowArrayEqual },
  );

  // Sync continuous drag / press gestures from ChromeStore.
  watch(
    scope,
    () => store.navGesture(),
    (g) => {
      syncLens(
        g.livePosition ?? g.targetPosition,
        g.targetLift,
        g.livePosition !== null,
        untrack(store.reduced),
      );
    },
  );

  // Sync initial search visibility & liquid-glass uniform snapshot.
  syncSearchShift(untrack(searchSeparated));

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
        store.beginNavDrag(null, vx, vy, untrack(measuredDock));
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
      const d = untrack(measuredDock);
      const local = pointer?.localPos;
      if (local !== null && local !== undefined) {
        const idx = Math.round(navPosition(d, d.track.x + local[0], d.track.y + local[1]));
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
        onMountNode: measure(idx + 1),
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
      if (!untrack(store.navEnabled) || untrack(searchSeparated)) return;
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
  const rootStyle = computed<TaffyStyle>(() => {
    const { phone, track, search } = navDock();
    return {
      position: t.Position.Absolute,
      inset: {
        left: t.LengthPercentageAuto.length(track.x),
        top: t.LengthPercentageAuto.length(track.y),
      },
      display: t.Display.Flex,
      flexDirection: phone ? t.FlexDirection.Row : t.FlexDirection.Column,
      justifyContent: t.JustifyContent.SpaceBetween,
      size: {
        width: t.Dimension.length(search.x + search.width - track.x),
        height: t.Dimension.length(search.y + search.height - track.y),
      },
    };
  });

  const rootVisual = fixed<VisualSpec>({
    hit: HitMode.PassThroughSelf,
    transform: navShiftRef.handle,
  });

  const wrapperStyle = (rect: DockRect): TaffyStyle => ({
    display: t.Display.Flex,
    position: t.Position.Relative,
    flexShrink: 0,
    size: { width: t.Dimension.length(rect.width), height: t.Dimension.length(rect.height) },
  });
  const trackWrapperStyle = computed(() => wrapperStyle(navDock().track));
  const searchWrapperStyle = computed(() => wrapperStyle(navDock().search));

  const trackFaceStyle = computed<TaffyStyle>(() => {
    const d = navDock();
    return {
      display: t.Display.Flex,
      flexDirection: d.phone ? t.FlexDirection.Row : t.FlexDirection.Column,
      alignItems: t.AlignItems.Stretch,
      position: t.Position.Relative,
      padding: {
        left: t.LengthPercentage.length(d.phone ? 6 : 0),
        right: t.LengthPercentage.length(d.phone ? 6 : 0),
        top: t.LengthPercentage.length(d.phone ? 0 : 6),
        bottom: t.LengthPercentage.length(d.phone ? 0 : 6),
      },
      size: {
        width: t.Dimension.length(d.track.width),
        height: t.Dimension.length(d.track.height),
      },
    };
  });

  function plate(button: boolean) {
    const mode = button ? effectiveSearchGlassMode : effectiveTrackGlassMode;
    const liquid = button ? searchLiquidFilterSig : trackLiquidFilterSig;
    const tint = button ? searchTintPaint : trackTintPaint;
    const filter = computed(() =>
      mode() === 'blur' ? blurFilter() : mode() === 'tint' ? null : liquid(),
    );
    const scale = computed(() =>
      mode() === 'liquid' && filter() ? clampGlassDpr(store.dpr()) : 1,
    );
    const rim = createShaderPaint(scope, scale, (strokeWidth) => ({
      effect: toneMixEffect.handle,
      uniforms: { u_tone: toneAlphaRef.handle, u_from: DARK_RIM_COLOR, u_to: LIGHT_RIM_COLOR },
      paint: { style: PaintStyle.Stroke, strokeWidth, antiAlias: true },
    }));
    const box = () => (button ? navDock().search : navDock().track);
    const matrix = computed(() =>
      scale() === 1 ? undefined : computeGlassSpaceMatrix(box().x, box().y, scale()),
    );
    const shadow = ElevationShadow(scope, {
      transform: matrix,
      spaceScale: scale,
      level: fixed('small'),
      dark: store.dark,
      dpr: store.dpr,
      width: () => box().width,
      height: () => box().height,
      radius: () => Math.min(box().width, box().height) / 2,
    });
    const visual = computed<VisualSpec>(() => {
      const rect = box();
      const s = scale();
      const w = rect.width * s,
        h = rect.height * s,
        r = Math.min(w, h) / 2;
      const pad = BACKDROP_OUTSET_DP * s;
      const transform = matrix();
      const backdrop = filter();
      const stroke = rim();
      const inset = s / 2;
      const content: DrawOp[] = [shapeOp(tint.handle)];
      if (stroke && r > inset)
        content.push(shapeOp(stroke, { geometry: glassRimShape(w, h, r, s) }));
      return makeVisual({
        shape: rrectShape(w, h, r),
        clip: ClipScope.Content,
        hit: HitMode.IgnoreSubtree,
        ...(transform ? { transform } : {}),
        ...(backdrop
          ? {
              underlay: [
                backdropOp(
                  backdrop,
                  envelopeBounds([-pad, -pad, w + pad, h + pad]),
                  TileMode.Clamp,
                ),
              ],
            }
          : {}),
        content,
      });
    });
    return { visual, shadow };
  }
  const { visual: trackBackdropVisual, shadow: trackShadow } = plate(false);
  const { visual: searchBackdropVisual, shadow: searchShadow } = plate(true);
  const lensLayerNode = LimNode({
    style: fixed({
      position: t.Position.Absolute,
      inset: { left: t.LengthPercentageAuto.length(0), top: t.LengthPercentageAuto.length(0) },
      size: { width: t.Dimension.length(48), height: t.Dimension.length(48) },
    }),
    visual: fixed<VisualSpec>({
      hit: HitMode.IgnoreSubtree,
      transform: lensMatrixRef.handle,
      shape: { kind: NodeShapeKind.SelfRRect, radius: PILL_RADIUS },
      content: [
        shapeOp(lensFillPaint.handle),
        shapeOp(lensShine.handle),
        // Extend past the oval so path AA cannot clip the shader's outer half-pixel.
        shapeOp(lensEdge.handle, { geometry: { kind: 'Rect', rect: [-1, -1, 49, 49] } }),
      ],
    }),
  });

  const trackFaceVisual = computed<VisualSpec>(() =>
    makeVisual({
      hit: store.navEnabled() ? HitMode.Auto : HitMode.IgnoreSubtree,
    }),
  );

  const searchWrapperVisual = fixed<VisualSpec>({
    hit: HitMode.PassThroughSelf,
    transform: searchShiftRef.handle,
  });

  const searchFaceStyle = fixed<TaffyStyle>({
    display: t.Display.Flex,
    alignItems: t.AlignItems.Center,
    justifyContent: t.JustifyContent.Center,
    size: { width: t.Dimension.percent(1), height: t.Dimension.percent(1) },
  });

  const searchFaceVisual = computed<VisualSpec>(() =>
    makeVisual({
      hit: store.navEnabled() && !searchSeparated() ? HitMode.Auto : HitMode.IgnoreSubtree,
    }),
  );

  const node = LimNode(
    {
      style: rootStyle,
      visual: rootVisual,
    },
    LimNode(
      {
        style: trackWrapperStyle,
        // Taffy keeps the track first. Paint it over the search subtree as during handoff.
        visual: fixed({ hit: HitMode.PassThroughSelf, zIndex: 1 }),
      },
      LimNode({
        style: fillAbsStyle,
        visual: trackBackdropVisual,
      }),
      trackShadow,
      lensLayerNode,
      LimNode(
        {
          style: trackFaceStyle,
          visual: trackFaceVisual,
          attach: trackInteractive.attach,
          onMountNode: measure(0),
        },
        ...tabHitChildren,
      ),
    ),
    LimNode(
      {
        style: searchWrapperStyle,
        visual: searchWrapperVisual,
      },
      LimNode({
        style: fillAbsStyle,
        visual: searchBackdropVisual,
      }),
      searchShadow,
      LimNode(
        {
          style: searchFaceStyle,
          visual: searchFaceVisual,
          attach: searchInteractive.attach,
          onMountNode: measureSearch,
        },
        SearchMagnifier(scope, {
          size: fixed(SEARCH_MAGNIFIER_NAV_SIZE),
          ...(props.searchStore
            ? {
                onSize: iconSize,
              }
            : {}),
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
    return (
      visibilityTween.isActive() ||
      positionTween.isActive() ||
      liftTween.isActive() ||
      toneTween.isActive()
    );
  }

  function inspect(): NavInspectSnapshot {
    return {
      tracking: untrack(store.navTracking),
      selection: untrack(store.selectedIndex),
      position: positionTween.current(),
      lift: liftTween.current(),
      shown: visibilityTween.current(),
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
