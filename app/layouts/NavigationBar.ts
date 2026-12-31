/**
 * Persistent floating NavigationBar + independent Search button aligned 1:1 with
 * `src/chrome.rs` and `src/chrome/navigation.rs`.
 *
 * Architectural invariants:
 * - Mounted once in the persistent chrome layer; route/scroll/load changes never rebuild
 *   nodes or drop in-flight drag gestures.
 * - Zero Taffy layout style mutations during lens drag or tab switching; all motion drives
 *   native `Slot`s (`navShiftSlot`, `miniShiftSlot`, `searchShiftSlot`, `lensGeom`, `lensLift`).
 * - Supports `lim-liquid-glass-rquickjs` (`bindDeviceBackdrop` in physical pixels for quality,
 *   `bindBackdrop` for performance), Gaussian blur fallback, and translucent tint tier, with
 *   strict `removeNode -> destroyReactive/destroyPicture -> destroyEffects -> destroySlot` cleanup.
 */

import {
  ClipScope,
  FilterNodeKind,
  HitMode,
  NodeShapeKind,
  PathFillType,
  SlotKind,
  TileMode,
  skia,
  taffy,
  type Color4f,
  type DrawOp,
  type Matrix3,
  type NativePictureCmd,
  type PaintSpec,
  type PathCommand,
  type ReactiveImageFilterHandle,
  type SlotHandle,
  type TaffyStyle,
  type VisualSpec,
} from '@lim/ui-core';
import {
  LimNode,
  NativeResourcePhase,
  computed,
  createBackdropFilter,
  createPicture,
  createSlot,
  deferDisposeReactive,
  fixed,
  shallowArrayEqual,
  signal,
  untrack,
  watch,
  type LimChild,
  type LimSlotRef,
  type PictureCommandInput,
  type Scope,
} from '@lim/signals-runtime';
import {
  A11yRole,
  DragPhase,
  backdropOp,
  envelopeBounds,
  makeVisual,
  pictureOp,
  rrectShape,
  useInteractive,
  type DragEvent,
  type InteractionRegistry,
} from '@lim/signals-widgets';
import type { GlassSurfaceMode } from '../components/GlassSurface';
import { parseSvgPath } from '../components/icons/svgPath';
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
  createSpringController,
  type LiquidLensControllerHandle,
  type SpringControllerHandle,
} from '../native/motion';
import { emitUiIntent } from '../native/uiIntents';
import type { ChromeStore, DockGeometry, DockRect, NavInspectSnapshot } from '../stores/chrome';
import { DURATION, SPRING_PRESETS, easeCurve, smoothCurve } from '../theme/motion';
import { NARROW_BREAKPOINT, color4f, edgeMargin } from '../theme/tokens';
import { destinations } from './Chrome';

export interface NavigationBarProps {
  readonly store: ChromeStore;
  readonly interactions: InteractionRegistry;
}

export interface NavigationBarHandle {
  readonly node: LimChild;
  readonly inspect: () => NavInspectSnapshot;
  readonly sample: (nowMs: number) => boolean;
  readonly active: () => boolean;
  readonly navShiftSlot: SlotHandle<'matrix'>;
  readonly miniShiftSlot: SlotHandle<'matrix'>;
}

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

const POSITION_DURATION_MS = DURATION.standard * 1.5; // 240 ms
const PRESS_DURATION_MS = DURATION.standard * 0.8; // 128 ms
const CONTRAST_DURATION_MS = DURATION.standard; // 160 ms
const VISIBILITY_DURATION_MS = DURATION.nav; // 240 ms
const BACKDROP_OUTSET_DP = 4;
const BLUR_SIGMA_DP = 9;
const HIDDEN_OFFSET_X = -32768;

const TAB_LABELS = ['首页', '关注', '消息', '我的'] as const;

const DARK_GLASS_RGB: readonly [number, number, number] = [0x17 / 255, 0x19 / 255, 0x1f / 255];
const LIGHT_GLASS_RGB: readonly [number, number, number] = [1, 1, 1];
const LIGHT_INK: Color4f = color4f('#17191f');
const DARK_INK: Color4f = color4f('#ffffff');
const GLYPH_SHADOW_RGB: readonly [number, number, number] = [0x12 / 255, 0x17 / 255, 0x21 / 255];
const GLYPH_SHADOW_ALPHA = 0x61 / 255;
const UNREAD_DOT_COLOR: Color4f = color4f('#f45460');

// Exact 5 custom 24-unit SVG paths ported 1:1 from `src/chrome.rs::glyph`.
const HOME_UNIT_PATH = parseSvgPath(
  'M2.3 10.4 Q2.3 8.92 3.55 7.87 L10.19 2.48 Q12 1.04 13.81 2.48 L20.45 7.87 ' +
    'Q21.7 8.92 21.7 10.4 V18.79 Q21.7 21.7 18.79 21.7 H15.45 Q14.28 21.7 14.28 20.54 ' +
    'V15.24 C14.28 12.43 9.72 12.43 9.72 15.24 V20.54 Q9.72 21.7 8.55 21.7 H5.21 ' +
    'Q2.3 21.7 2.3 18.79Z',
);

const FOLLOWING_UNIT_PATH = parseSvgPath(
  'M12 2.45 V12 C9.363 12 7.225 9.862 7.225 7.225 C7.225 4.588 9.363 2.45 12 2.45 Z ' +
    'M21.55 12 H12 C12 9.363 14.138 7.225 16.775 7.225 C19.412 7.225 21.55 9.363 21.55 12 Z ' +
    'M12 21.55 V12 C14.637 12 16.775 14.138 16.775 16.775 C16.775 19.412 14.637 21.55 12 21.55 Z ' +
    'M2.45 12 H12 C12 14.637 9.862 16.775 7.225 16.775 C4.588 16.775 2.45 14.637 2.45 12 Z',
);

const MSG_SELECTED_UNIT_PATH = parseSvgPath(
  'M12 1.95 C18.3 1.95 22.96 6.19 22.96 11.81 C22.96 17.4 18.3 21.66 12 21.66 ' +
    'Q9.8 21.66 7.8 20.97 L3.95 22.12 Q1.35 23 1.97 20.34 L3.14 17.4 ' +
    'Q1.04 14.96 1.04 11.81 C1.04 6.19 5.7 1.95 12 1.95 Z ' +
    'M6.1 11.95 a1.35 1.35 0 1 0 2.7 0 a1.35 1.35 0 1 0 -2.7 0 Z ' +
    'M10.65 11.95 a1.35 1.35 0 1 0 2.7 0 a1.35 1.35 0 1 0 -2.7 0 Z ' +
    'M15.2 11.95 a1.35 1.35 0 1 0 2.7 0 a1.35 1.35 0 1 0 -2.7 0 Z',
);

const MSG_OUTLINE_UNIT_PATH = parseSvgPath(
  'M12 2.88 C17.9 2.88 22.02 6.76 22.02 11.81 C22.02 16.8 17.92 20.74 12 20.74 ' +
    'Q9.79 20.74 7.83 20.01 L3.66 21.27 Q2.66 21.55 2.95 20.52 L4.11 17.22 ' +
    'Q1.98 14.83 1.98 11.81 C1.98 6.76 6.36 2.88 12 2.88 Z',
);

const ME_SELECTED_UNIT_PATH = parseSvgPath(
  'M2.92 19.94 C3.09 15.67 7.34 13.14 12 13.14 C16.68 13.14 20.93 15.67 21.08 19.94 ' +
    'Q21.2 22.1 18.6 22.1 H5.4 Q2.8 22.1 2.92 19.94Z',
);

const ME_OUTLINE_UNIT_PATH = parseSvgPath(
  'M3.93 19.57 C4.22 16.16 7.44 14.03 12 14.03 C16.61 14.03 19.78 16.16 20.07 19.57 ' +
    'Q20.19 21.15 18.21 21.15 L5.79 21.15 Q3.79 21.15 3.93 19.57Z',
);

function springCurve(t: number): number {
  const clamped = Math.max(0, Math.min(1, t));
  const u = 1 - clamped;
  return 1 - u * u * (1.78 * u - 0.78);
}

class ScalarMotion {
  value: number;
  from: number;
  target: number;
  private startMs: number | null = null;
  private running = false;

  constructor(initial: number) {
    this.value = initial;
    this.from = initial;
    this.target = initial;
  }

  snap(next: number): void {
    this.value = next;
    this.from = next;
    this.target = next;
    this.startMs = null;
    this.running = false;
  }

  to(next: number, reduced: boolean): void {
    if (reduced) {
      this.snap(next);
      return;
    }
    if (Math.abs(this.target - next) > 1e-5) {
      this.from = this.value;
      this.target = next;
      this.startMs = null;
      this.running = Math.abs(this.value - next) > 1e-4;
    }
  }

  active(): boolean {
    return this.running || Math.abs(this.value - this.target) > 1e-4;
  }

  step(
    nowMs: number,
    durationMs: number,
    evalCurve: (t: number) => number,
    reduced: boolean,
  ): number {
    if (!this.active()) {
      return this.value;
    }
    if (reduced || durationMs <= 0) {
      this.snap(this.target);
      return this.value;
    }
    if (this.startMs === null) {
      this.startMs = nowMs;
      this.running = true;
      return this.value;
    }
    const elapsed = Math.max(0, nowMs - this.startMs);
    const t = Math.min(1, elapsed / durationMs);
    if (t >= 1) {
      this.snap(this.target);
    } else {
      const p = evalCurve(t);
      this.value = this.from + (this.target - this.from) * p;
    }
    return this.value;
  }
}

function sameRect(a: DockRect, b: DockRect): boolean {
  return a.x === b.x && a.y === b.y && a.width === b.width && a.height === b.height;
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
  const radius = Math.max(1, Math.min(24, Math.min(first.width, first.height) * 0.5 - 4));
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

function mixColor4f(a: Color4f, b: Color4f, t: number): Color4f {
  const k = Math.max(0, Math.min(1, t));
  return [
    a[0] + (b[0] - a[0]) * k,
    a[1] + (b[1] - a[1]) * k,
    a[2] + (b[2] - a[2]) * k,
    a[3] + (b[3] - a[3]) * k,
  ];
}

function transformUnitPath(
  commands: readonly PathCommand[],
  ox: number,
  oy: number,
  scale: number,
): PathCommand[] {
  const out: PathCommand[] = [];
  for (let i = 0; i < commands.length; i++) {
    const cmd = commands[i]!;
    switch (cmd.op) {
      case 'moveTo':
        out.push({ op: 'moveTo', x: ox + cmd.x * scale, y: oy + cmd.y * scale });
        break;
      case 'lineTo':
        out.push({ op: 'lineTo', x: ox + cmd.x * scale, y: oy + cmd.y * scale });
        break;
      case 'quadTo':
        out.push({
          op: 'quadTo',
          cx: ox + cmd.cx * scale,
          cy: oy + cmd.cy * scale,
          x: ox + cmd.x * scale,
          y: oy + cmd.y * scale,
        });
        break;
      case 'cubicTo':
        out.push({
          op: 'cubicTo',
          c1x: ox + cmd.c1x * scale,
          c1y: oy + cmd.c1y * scale,
          c2x: ox + cmd.c2x * scale,
          c2y: oy + cmd.c2y * scale,
          x: ox + cmd.x * scale,
          y: oy + cmd.y * scale,
        });
        break;
      case 'close':
        out.push({ op: 'close' });
        break;
      default:
        out.push(cmd);
        break;
    }
  }
  return out;
}

function appendGlyphCommands(
  out: NativePictureCmd[],
  glyphIndex: number,
  cx: number,
  cy: number,
  size: number,
  ink: Color4f,
  shadow: boolean,
  selection: number,
): void {
  const scale = size / 24;

  const drawPass = (
    x: number,
    y: number,
    shade: boolean,
    selected: boolean,
    amount: number,
  ): void => {
    if (amount <= 0.001) return;
    const ox = x - size * 0.5;
    const oy = y - size * 0.5;
    const color: Color4f = shade
      ? [GLYPH_SHADOW_RGB[0], GLYPH_SHADOW_RGB[1], GLYPH_SHADOW_RGB[2], GLYPH_SHADOW_ALPHA * amount]
      : [ink[0], ink[1], ink[2], ink[3] * amount];

    const strokeW = (glyphIndex === 4 ? 2.12 : 1.86) * scale;
    const strokePaint: PaintSpec = {
      color,
      style: 'stroke',
      strokeWidth: strokeW,
      strokeCap: 'round',
      strokeJoin: 'round',
      antiAlias: true,
    };
    const fillPaint: PaintSpec = {
      color,
      style: 'fill',
      antiAlias: true,
    };

    switch (glyphIndex) {
      case 0:
        out.push({
          op: 'drawPath',
          path: { commands: transformUnitPath(HOME_UNIT_PATH, ox, oy, scale) },
          paint: selected ? fillPaint : strokePaint,
        });
        break;

      case 1:
        out.push({
          op: 'drawPath',
          path: { commands: transformUnitPath(FOLLOWING_UNIT_PATH, ox, oy, scale) },
          paint: {
            ...strokePaint,
            strokeWidth: (selected ? 2.18 : 1.86) * scale,
          },
        });
        break;

      case 2:
        if (selected) {
          out.push({
            op: 'drawPath',
            path: {
              fillType: PathFillType.EvenOdd,
              commands: transformUnitPath(MSG_SELECTED_UNIT_PATH, ox, oy, scale),
            },
            paint: fillPaint,
          });
        } else {
          out.push({
            op: 'drawPath',
            path: { commands: transformUnitPath(MSG_OUTLINE_UNIT_PATH, ox, oy, scale) },
            paint: strokePaint,
          });
          for (const dotX of [7.65, 12, 16.35]) {
            out.push({
              op: 'drawCircle',
              cx: ox + dotX * scale,
              cy: oy + 11.95 * scale,
              radius: 1.12 * scale,
              paint: fillPaint,
            });
          }
        }
        break;

      case 3:
        if (selected) {
          out.push({
            op: 'drawCircle',
            cx: ox + 12 * scale,
            cy: oy + 6.65 * scale,
            radius: 4.98 * scale,
            paint: fillPaint,
          });
          out.push({
            op: 'drawPath',
            path: { commands: transformUnitPath(ME_SELECTED_UNIT_PATH, ox, oy, scale) },
            paint: fillPaint,
          });
        } else {
          out.push({
            op: 'drawCircle',
            cx: ox + 12 * scale,
            cy: oy + 7.3 * scale,
            radius: 4.22 * scale,
            paint: strokePaint,
          });
          out.push({
            op: 'drawPath',
            path: { commands: transformUnitPath(ME_OUTLINE_UNIT_PATH, ox, oy, scale) },
            paint: strokePaint,
          });
        }
        break;

      case 4:
        out.push({
          op: 'drawCircle',
          cx: ox + 10.55 * scale,
          cy: oy + 10.55 * scale,
          radius: 7.52 * scale,
          paint: strokePaint,
        });
        out.push({
          op: 'drawLine',
          x0: ox + 15.89 * scale,
          y0: oy + 15.89 * scale,
          x1: ox + 21.52 * scale,
          y1: oy + 21.52 * scale,
          paint: strokePaint,
        });
        break;
    }
  };

  for (const [isSel, amount] of [
    [false, 1 - selection],
    [true, selection],
  ] as const) {
    if (shadow) {
      drawPass(cx, cy + 0.42, true, isSel, amount);
    }
    drawPass(cx, cy, false, isSel, amount);
  }
}

function buildTrackFaceCommands(
  dock: NavDockLayout,
  mode: GlassSurfaceMode,
  tone: number,
  pos: number,
  lift: number,
  unread: boolean,
): PictureCommandInput | null {
  const w = dock.track.width;
  const h = dock.track.height;
  if (w <= 0 || h <= 0) return null;

  const r = Math.min(w, h) * 0.5;
  const tint = mixColor4f(glassTintColor(mode, false), glassTintColor(mode, true), tone);
  const rimAlpha = (110 + 92 * tone) / 255;

  const cmds: NativePictureCmd[] = [
    {
      op: 'drawRRect',
      rect: [0, 0, w, h],
      rx: r,
      ry: r,
      paint: { color: tint, style: 'fill', antiAlias: true },
    },
    {
      op: 'drawRRect',
      rect: [0.5, 0.5, Math.max(0.5, w - 0.5), Math.max(0.5, h - 0.5)],
      rx: Math.max(0, r - 0.5),
      ry: Math.max(0, r - 0.5),
      paint: {
        color: [1, 1, 1, rimAlpha],
        style: 'stroke',
        strokeWidth: 1,
        antiAlias: true,
      },
    },
  ];

  // Translucent lens oval + rim (visible across liquid, performance, blur, and tint tiers).
  const [lx, ly, rx, ry] = lensGeometry(dock, pos, lift);
  const lensShade = mixColor4f(
    [1, 1, 1, 0x2b / 255],
    [0x10 / 255, 0x13 / 255, 0x19 / 255, 0x12 / 255],
    tone,
  );
  cmds.push({
    op: 'drawRRect',
    rect: [lx - rx, ly - ry, lx + rx, ly + ry],
    rx,
    ry,
    paint: { color: lensShade, style: 'fill', antiAlias: true },
  });
  if (lift > 0.001) {
    cmds.push({
      op: 'drawRRect',
      rect: [lx - rx, ly - ry, lx + rx, ly + ry],
      rx,
      ry,
      paint: { color: [1, 1, 1, (56 / 255) * lift], style: 'fill', antiAlias: true },
    });
  }
  cmds.push({
    op: 'drawRRect',
    rect: [lx - rx, ly - ry, lx + rx, ly + ry],
    rx,
    ry,
    paint: {
      color: [1, 1, 1, (70 + 172 * lift) / 255],
      style: 'stroke',
      strokeWidth: 1,
      antiAlias: true,
    },
  });

  const light = tone >= 0.5;
  const ink = light ? LIGHT_INK : DARK_INK;

  for (let i = 0; i < 4; i++) {
    const b = dock.buttons[i]!;
    const cx = b.x + b.width * 0.5 - dock.track.x;
    const cy = b.y + b.height * 0.5 - dock.track.y;
    const weight = Math.max(0, Math.min(1, 1 - Math.abs(pos - i)));
    const selected = smoothCurve(Math.max(0, Math.min(1, (weight - 0.18) / 0.64)));
    const size = (23 - weight * 1.5) * (1 + 0.1 * lift * weight);
    appendGlyphCommands(cmds, i, cx, cy, size, ink, !light, selected);
    if (i === 2 && unread) {
      cmds.push({
        op: 'drawCircle',
        cx: cx + 10.5,
        cy: cy - 9.5,
        radius: 3.5,
        paint: { color: UNREAD_DOT_COLOR, style: 'fill', antiAlias: true },
      });
    }
  }

  return { commands: cmds, cullRect: [0, 0, w, h] };
}

function buildSearchFaceCommands(
  rect: DockRect,
  mode: GlassSurfaceMode,
  tone: number,
): PictureCommandInput | null {
  const w = rect.width;
  const h = rect.height;
  if (w <= 0 || h <= 0) return null;

  const r = Math.min(w, h) * 0.5;
  const tint = mixColor4f(glassTintColor(mode, false), glassTintColor(mode, true), tone);
  const rimAlpha = (110 + 92 * tone) / 255;
  const light = tone >= 0.5;
  const ink = light ? LIGHT_INK : DARK_INK;

  const cmds: NativePictureCmd[] = [
    {
      op: 'drawRRect',
      rect: [0, 0, w, h],
      rx: r,
      ry: r,
      paint: { color: tint, style: 'fill', antiAlias: true },
    },
    {
      op: 'drawRRect',
      rect: [0.5, 0.5, Math.max(0.5, w - 0.5), Math.max(0.5, h - 0.5)],
      rx: Math.max(0, r - 0.5),
      ry: Math.max(0, r - 0.5),
      paint: {
        color: [1, 1, 1, rimAlpha],
        style: 'stroke',
        strokeWidth: 1,
        antiAlias: true,
      },
    },
  ];

  appendGlyphCommands(cmds, 4, w * 0.5, h * 0.5, 25, ink, !light, 0);
  return { commands: cmds, cullRect: [0, 0, w, h] };
}

function computeNavShiftMatrix(
  width: number,
  safe: readonly [number, number, number, number],
  shown: number,
): Matrix3 {
  if (shown <= 0) {
    return skia().Matrix.translate(HIDDEN_OFFSET_X, 0);
  }
  const off = 1 - shown;
  if (Math.abs(off) <= 1e-5) {
    return skia().Matrix.identity();
  }
  if (width <= NARROW_BREAKPOINT) {
    return skia().Matrix.translate(0, (104 + safe[2]) * off);
  }
  return skia().Matrix.translate(-(edgeMargin(width) + 84 + safe[3]) * off, 0);
}

function computeMiniShiftMatrix(dock: NavDockLayout, enabled: boolean, shown: number): Matrix3 {
  if (!dock.phone) {
    return skia().Matrix.identity();
  }
  const lift = dock.track.height + 12;
  const dy = enabled ? lift * (1 - shown) : -lift * shown;
  return Math.abs(dy) > 1e-4 ? skia().Matrix.translate(0, dy) : skia().Matrix.identity();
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

  // Initialize motions from current store state.
  let initialized = untrack(store.synced);
  const initialEnabled = initialized && untrack(store.navEnabled);
  const initialSelected = untrack(store.selectedIndex);
  const initialLight = untrack(store.navLight);

  const positionMotion = new ScalarMotion(initialSelected);
  const pressMotion = new ScalarMotion(0);
  const contrastMotion = new ScalarMotion(initialLight ? 1 : 0);
  const visibilityMotion = new ScalarMotion(initialEnabled ? 1 : 0);

  // Visual presentation signals for track/search face pictures (only change when animated values move).
  const faceStateSig = signal<readonly [number, number, number]>([
    positionMotion.value,
    pressMotion.value,
    contrastMotion.value,
  ]);
  const shownPositiveSig = signal<boolean>(visibilityMotion.value > 0);

  // Native 120Hz spring/lens controllers (`lim-motion-rquickjs` when installed, safe no-op fallback otherwise).
  const initialDock = untrack(navDock);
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

  // Liquid-glass effects & per-plate backdrop filters with strict phase disposal order.
  let effectsHandle: GlassEffectsHandle | null = null;
  let trackGlassSlots: PlateGlassSlots | null = null;
  let searchGlassSlots: PlateGlassSlots | null = null;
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
    }
    if (searchGlassSlots === null) {
      searchGlassSlots = allocatePlateGlassSlots(scope);
    }
    return {
      effectsId: effectsHandle.id,
      trackSlots: trackGlassSlots,
      searchSlots: searchGlassSlots,
    };
  };

  // Phase 2 (`Reactive`): strictly runs AFTER `removeNode` and BEFORE `destroyEffects` & `destroySlot`.
  scope.onResourceDispose(NativeResourcePhase.Reactive, () => {
    if (activeTrackFilter !== null) {
      const f = activeTrackFilter;
      activeTrackFilter = null;
      skia().destroyReactive(f);
    }
    if (activeSearchFilter !== null) {
      const f = activeSearchFilter;
      activeSearchFilter = null;
      skia().destroyReactive(f);
    }
  });

  const effectiveGlassMode = computed<GlassSurfaceMode>(() => {
    if (!store.synced()) {
      return 'tint';
    }
    const req = store.glassMode();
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
    () => effectiveGlassMode() === 'blur',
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

  function applySlots(): void {
    const dock = untrack(navDock);
    const width = untrack(store.width);
    const safe = untrack(store.safeInsets);
    const enabled = untrack(store.navEnabled);
    const sepSearch = untrack(store.separateSearch);

    const pos = positionMotion.value;
    const lift = pressMotion.value;
    const tone = contrastMotion.value;
    const shown = visibilityMotion.value;

    miniShiftRef.set(computeMiniShiftMatrix(dock, enabled, shown));
    navShiftRef.set(computeNavShiftMatrix(width, safe, shown));
    searchShiftRef.set(
      sepSearch || shown <= 0
        ? skia().Matrix.translate(HIDDEN_OFFSET_X, 0)
        : skia().Matrix.identity(),
    );

    const nextPositive = shown > 0;
    if (untrack(shownPositiveSig) !== nextPositive) {
      shownPositiveSig(nextPositive);
    }

    const [lx, ly, rx, ry] = lensGeometry(dock, pos, lift);
    const effectiveLift = 0.28 + 0.72 * lift;
    const factor = 1 + 0.14 * effectiveLift;
    if (lensCtrl.id === null) {
      lensGeomRef.set([lx, ly, rx / factor, ry / factor]);
    }
    if (liftCtrl.id === null) {
      lensLiftRef.set(effectiveLift);
    }

    if (trackGlassSlots !== null) {
      trackGlassSlots.lensState.set([0.28, lift * 0.65, 8, 0]);
      trackGlassSlots.viewportMeta.set([dock.track.x, dock.track.y, 0, tone]);
      trackGlassSlots.pointerLight.set([
        dock.track.x + 24 + (lx - 24) * lift,
        dock.track.y + 4 + (ly - 12) * lift,
        0.36 + lift * 0.48,
        0,
      ]);
    }
    if (searchGlassSlots !== null) {
      searchGlassSlots.viewportMeta.set([dock.search.x, dock.search.y, 0, tone]);
    }

    const prevFace = untrack(faceStateSig);
    if (
      Math.abs(prevFace[0] - pos) > 1e-4 ||
      Math.abs(prevFace[1] - lift) > 1e-4 ||
      Math.abs(prevFace[2] - tone) > 1e-4
    ) {
      faceStateSig([pos, lift, tone]);
    }
  }

  function syncNativeLensTargets(snap: boolean, pos: number, lift: number): void {
    const dock = untrack(navDock);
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
    }
    if (liftCtrl.id !== null) {
      if (snap) {
        liftCtrl.snap(effectiveLift);
      } else {
        liftCtrl.setTarget(effectiveLift);
      }
    }
  }

  // Rebuild liquid-glass ReactiveImageFilters strictly on structural changes (mode, dock geometry, dpr).
  watch(
    scope,
    () => {
      const d = navDock();
      return [
        store.synced(),
        store.glassMode(),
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
    ([synced, mode, tx, ty, tw, th, sx, sy, sw, sh, dpr]) => {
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

      if (!synced || (mode !== 'liquid' && mode !== 'performance')) {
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

      const tone = contrastMotion.value;
      syncPlateOptics(res.trackSlots, { x: tx, y: ty, width: tw, height: th }, mode, tone);
      syncPlateOptics(res.searchSlots, { x: sx, y: sy, width: sw, height: sh }, mode, tone);
      res.searchSlots.lensGeom.set([0, 0, 0, 0]);
      res.searchSlots.lensLift.set(0);

      const tier: GlassTier = mode === 'performance' ? 'balanced' : 'ultra';
      const trackSpec = {
        tier,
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
        tier,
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
        if (mode === 'liquid') {
          nextTrack = lg.bindDeviceBackdrop(res.effectsId, trackSpec, res.trackSlots.handles);
          nextSearch = lg.bindDeviceBackdrop(res.effectsId, searchSpec, res.searchSlots.handles);
        } else {
          nextTrack = lg.bindBackdrop(res.effectsId, trackSpec, res.trackSlots.handles);
          nextSearch = lg.bindBackdrop(res.effectsId, searchSpec, res.searchSlots.handles);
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
      applySlots();
    },
    { immediate: true, equals: shallowArrayEqual },
  );

  // Sync chrome route / visibility / contrast / fullscreen / reduced-motion transitions.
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
      ] as const,
    ([synced, enabled, full, selected, light, _sepSearch, reduced]) => {
      if (!initialized) {
        if (synced) {
          initialized = true;
          visibilityMotion.snap(enabled ? 1 : 0);
          positionMotion.snap(selected);
          contrastMotion.snap(light ? 1 : 0);
          pressMotion.snap(0);
          syncNativeLensTargets(true, selected, 0);
          applySlots();
        }
        return;
      }

      if (full || reduced) {
        visibilityMotion.snap(enabled ? 1 : 0);
      } else {
        visibilityMotion.to(enabled ? 1 : 0, false);
      }

      const hiddenAndSettled = !enabled && !untrack(shownPositiveSig);
      if (reduced || hiddenAndSettled) {
        contrastMotion.snap(light ? 1 : 0);
      } else {
        contrastMotion.to(light ? 1 : 0, false);
      }

      if (!untrack(store.navTracking)) {
        if (reduced) {
          positionMotion.snap(selected);
          pressMotion.snap(0);
          syncNativeLensTargets(true, selected, 0);
        } else {
          positionMotion.to(selected, false);
          pressMotion.to(0, false);
          syncNativeLensTargets(false, selected, 0);
        }
      }

      applySlots();
    },
    { equals: shallowArrayEqual },
  );

  // Sync continuous drag / press gestures from ChromeStore.
  watch(
    scope,
    () => store.navGesture(),
    (g) => {
      const reduced = untrack(store.reduced);
      if (g.livePosition !== null) {
        positionMotion.snap(g.livePosition);
        pressMotion.to(g.targetLift, reduced);
        syncNativeLensTargets(true, g.livePosition, g.targetLift);
      } else {
        positionMotion.to(g.targetPosition, reduced);
        pressMotion.to(g.targetLift, reduced);
        syncNativeLensTargets(reduced, g.targetPosition, g.targetLift);
      }
      applySlots();
    },
  );

  // Apply initial slot values so the very first presented frame is accurate.
  applySlots();

  // Track & search face pictures (drawn from cached SVG unit commands).
  const trackFacePicture = createPicture(
    scope,
    () => {
      const d = navDock();
      const [pos, lift, tone] = faceStateSig();
      return [
        d.track.width,
        d.track.height,
        d.phone,
        effectiveGlassMode(),
        tone,
        pos,
        lift,
        store.unread() > 0,
      ] as const;
    },
    ([, , , mode, tone, pos, lift, hasUnread]) =>
      buildTrackFaceCommands(untrack(navDock), mode, tone, pos, lift, hasUnread),
  );

  const searchFacePicture = createPicture(
    scope,
    () => {
      const d = navDock();
      const [, , tone] = faceStateSig();
      return [d.search.width, d.search.height, effectiveGlassMode(), tone] as const;
    },
    ([, , mode, tone]) => buildSearchFaceCommands(untrack(navDock).search, mode, tone),
  );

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

    const tabStyle = computed<TaffyStyle>(() => {
      const d = navDock();
      const b = d.buttons[idx]!;
      return {
        position: t.Position.Absolute,
        inset: {
          left: t.LengthPercentageAuto.length(b.x - d.track.x),
          top: t.LengthPercentageAuto.length(b.y - d.track.y),
        },
        size: {
          width: t.Dimension.length(b.width),
          height: t.Dimension.length(b.height),
        },
      };
    });

    const tabVisual = computed<VisualSpec>(() => ({
      hit: store.navEnabled() && shownPositiveSig() ? HitMode.Auto : HitMode.IgnoreSubtree,
    }));

    return LimNode({
      style: tabStyle,
      visual: tabVisual,
      attach: tabInteractive.attach,
    });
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

  const trackBackdropVisual = computed<VisualSpec>(() => {
    const rect = navDock().track;
    const mode = effectiveGlassMode();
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

  const trackFaceVisual = computed<VisualSpec>(() => {
    const rect = navDock().track;
    const pic = trackFacePicture();
    const interactive = store.navEnabled() && shownPositiveSig();
    return makeVisual({
      hit: interactive ? HitMode.Auto : HitMode.IgnoreSubtree,
      ...(pic !== null
        ? {
            content: [pictureOp(pic, { bounds: envelopeBounds([0, 0, rect.width, rect.height]) })],
          }
        : {}),
    });
  });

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

  const searchBackdropVisual = computed<VisualSpec>(() => {
    const rect = navDock().search;
    const mode = effectiveGlassMode();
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

  const searchFaceVisual = computed<VisualSpec>(() => {
    const rect = navDock().search;
    const pic = searchFacePicture();
    const clickable = store.navEnabled() && !store.separateSearch() && shownPositiveSig();
    return makeVisual({
      hit: clickable ? HitMode.Auto : HitMode.IgnoreSubtree,
      ...(pic !== null
        ? {
            content: [pictureOp(pic, { bounds: envelopeBounds([0, 0, rect.width, rect.height]) })],
          }
        : {}),
    });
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
      LimNode({
        style: trackLocalFillStyle,
        visual: trackBackdropVisual,
      }),
      LimNode(
        {
          style: trackLocalFillStyle,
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
      LimNode({
        style: searchLocalFillStyle,
        visual: searchBackdropVisual,
      }),
      LimNode({
        style: searchLocalFillStyle,
        visual: searchFaceVisual,
        attach: searchInteractive.attach,
      }),
    ),
  );

  function active(): boolean {
    if (untrack(store.reduced)) {
      return false;
    }
    return (
      positionMotion.active() ||
      pressMotion.active() ||
      contrastMotion.active() ||
      visibilityMotion.active() ||
      lensCtrl.isActive() ||
      liftCtrl.isActive()
    );
  }

  function sample(nowMs: number): boolean {
    const reduced = untrack(store.reduced);
    const wasActive =
      positionMotion.active() ||
      pressMotion.active() ||
      contrastMotion.active() ||
      visibilityMotion.active();
    if (!wasActive) {
      return active();
    }
    positionMotion.step(nowMs, POSITION_DURATION_MS, springCurve, reduced);
    pressMotion.step(nowMs, PRESS_DURATION_MS, easeCurve, reduced);
    contrastMotion.step(nowMs, CONTRAST_DURATION_MS, easeCurve, reduced);
    visibilityMotion.step(nowMs, VISIBILITY_DURATION_MS, easeCurve, reduced);
    applySlots();
    return active();
  }

  function inspect(): NavInspectSnapshot {
    return {
      tracking: untrack(store.navTracking),
      selection: untrack(store.selectedIndex),
      position: positionMotion.value,
      lift: pressMotion.value,
      shown: visibilityMotion.value,
    };
  }

  return {
    node,
    inspect,
    sample,
    active,
    navShiftSlot: navShiftRef.handle,
    miniShiftSlot: miniShiftRef.handle,
  };
}
