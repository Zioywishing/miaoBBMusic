import { describe, expect, test } from 'bun:test';
import {
  HitMode,
  hexColor4f,
  type Color4f,
  type NativePictureCmd,
  type PathCommand,
} from '@lim/ui-core';
import { fixed, mountLimApp, signal } from '@lim/signals-runtime';
import { createStrictMockLimCore } from '../../../lim/bindings/js/signals-runtime/tests/mockLimCore';
import { Icon } from '../Icon';
import { buildIconCommands, ICON_NAMES, type IconName } from './lucide';
import { parseSvgPath } from './svgPath';
import {
  color4f,
  DARK_PALETTE,
  edgeMargin,
  HIT_TARGET_MIN,
  LIGHT_PALETTE,
  NARROW_BREAKPOINT,
  RADIUS,
  resolvePalette,
  SPACING,
  TYPOGRAPHY,
  WIDE_BREAKPOINT,
} from '../../theme/tokens';
import {
  coverCurve,
  DURATION,
  easeCurve,
  SCALE,
  smoothCurve,
  SPRING_PRESETS,
} from '../../theme/motion';

function collectCoords(cmd: NativePictureCmd): number[] {
  const nums: number[] = [];
  switch (cmd.op) {
    case 'drawPath':
      for (const p of cmd.path.commands) {
        switch (p.op) {
          case 'moveTo':
          case 'lineTo':
            nums.push(p.x, p.y);
            break;
          case 'quadTo':
            nums.push(p.cx, p.cy, p.x, p.y);
            break;
          case 'cubicTo':
            nums.push(p.c1x, p.c1y, p.c2x, p.c2y, p.x, p.y);
            break;
          case 'close':
            break;
          default:
            break;
        }
      }
      break;
    case 'drawCircle':
      nums.push(cmd.cx - cmd.radius, cmd.cy - cmd.radius, cmd.cx + cmd.radius, cmd.cy + cmd.radius);
      break;
    case 'drawRRect': {
      const rect = cmd.rect;
      if (Array.isArray(rect)) {
        nums.push(rect[0], rect[1], rect[2], rect[3]);
      }
      if ('rx' in cmd && cmd.rx !== undefined) nums.push(cmd.rx);
      if ('ry' in cmd && cmd.ry !== undefined) nums.push(cmd.ry);
      break;
    }
    case 'drawRect':
    case 'drawLine':
    case 'drawText':
      break;
  }
  return nums;
}

describe('theme tokens & motion tokens', () => {
  test('LIGHT_PALETTE and DARK_PALETTE match src/ui.rs hex & alpha byte order', () => {
    expect(LIGHT_PALETTE.dark).toBe(false);
    expect(DARK_PALETTE.dark).toBe(true);
    expect(resolvePalette(false)).toBe(LIGHT_PALETTE);
    expect(resolvePalette(true)).toBe(DARK_PALETTE);

    // Verify 8-digit RGBA conversions from Skia 0xAARRGGBB -> #RRGGBBAA
    expect(LIGHT_PALETTE.line).toBe('#0f172a12');
    expect(LIGHT_PALETTE.strong).toBe('#0f172a24');
    expect(LIGHT_PALETTE.scrim).toBe('#0f172a6b');
    expect(DARK_PALETTE.line).toBe('#ffffff12');
    expect(DARK_PALETTE.strong).toBe('#ffffff21');
    expect(DARK_PALETTE.scrim).toBe('#07080aad');

    const lightLine = color4f(LIGHT_PALETTE.line);
    expect(lightLine[0]).toBeCloseTo(0x0f / 255, 6);
    expect(lightLine[1]).toBeCloseTo(0x17 / 255, 6);
    expect(lightLine[2]).toBeCloseTo(0x2a / 255, 6);
    expect(lightLine[3]).toBeCloseTo(0x12 / 255, 6);

    const darkScrim = color4f(DARK_PALETTE.scrim);
    expect(darkScrim[0]).toBeCloseTo(0x07 / 255, 6);
    expect(darkScrim[1]).toBeCloseTo(0x08 / 255, 6);
    expect(darkScrim[2]).toBeCloseTo(0x0a / 255, 6);
    expect(darkScrim[3]).toBeCloseTo(0xad / 255, 6);

    // Every string color token in both palettes parses cleanly via hexColor4f.
    for (const palette of [LIGHT_PALETTE, DARK_PALETTE]) {
      for (const [key, val] of Object.entries(palette)) {
        if (key === 'dark') continue;
        const parsed = hexColor4f(val as string);
        expect(parsed).toHaveLength(4);
        for (const ch of parsed) {
          expect(Number.isFinite(ch)).toBe(true);
          expect(ch).toBeGreaterThanOrEqual(0);
          expect(ch).toBeLessThanOrEqual(1);
        }
        expect(color4f(val as string)).toEqual(parsed);
      }
    }

    // Explicit alpha override
    expect(color4f(LIGHT_PALETTE.ink, 0.5)[3]).toBeCloseTo(0.5, 6);
  });

  test('layout constants, typography, and motion curves match guidelines & src/motion.rs', () => {
    expect(NARROW_BREAKPOINT).toBe(750);
    expect(WIDE_BREAKPOINT).toBe(1280);
    expect(HIT_TARGET_MIN).toBe(44);
    expect(SPACING).toEqual({ xs: 4, sm: 8, md: 12, lg: 16, xl: 20, xxl: 24, xxxl: 32 });
    expect(RADIUS).toEqual({ thumb: 12, cover: 16, card: 20, dialog: 28, pill: 9999 });
    expect(TYPOGRAPHY.lineHeightRatio).toBe(1.45);
    expect(edgeMargin(390)).toBe(16);
    expect(edgeMargin(750)).toBe(16);
    expect(edgeMargin(751)).toBe(24);
    expect(edgeMargin(1279)).toBe(24);
    expect(edgeMargin(1280)).toBe(32);

    expect(DURATION).toEqual({ micro: 120, standard: 160, nav: 240, search: 280, spatial: 320 });
    expect(SCALE).toEqual({ press: 0.984, hover: 1.009, rest: 1.0 });
    expect(SPRING_PRESETS.lens.stretchFactor).toBe(0.42);

    expect(easeCurve(-0.1)).toBe(0);
    expect(easeCurve(0)).toBe(0);
    expect(easeCurve(1)).toBe(1);
    expect(easeCurve(1.5)).toBe(1);
    expect(easeCurve(0.125)).toBeCloseTo(0.483573, 5);
    expect(easeCurve(0.25)).toBeCloseTo(0.767284, 5);

    expect(smoothCurve(0)).toBe(0);
    expect(smoothCurve(0.5)).toBeCloseTo(0.5, 6);
    expect(smoothCurve(1)).toBe(1);

    expect(coverCurve(0)).toBe(0);
    expect(coverCurve(1)).toBe(1);
    expect(coverCurve(0.5)).toBeGreaterThan(easeCurve(0.5));
  });
});

describe('svgPath parser', () => {
  test('parses H/h/V/v, Q/q/T/t, and S/s reflection accurately', () => {
    const hv = parseSvgPath('M2 3H10h4V15v-5');
    expect(hv).toEqual([
      { op: 'moveTo', x: 2, y: 3 },
      { op: 'lineTo', x: 10, y: 3 },
      { op: 'lineTo', x: 14, y: 3 },
      { op: 'lineTo', x: 14, y: 15 },
      { op: 'lineTo', x: 14, y: 10 },
    ]);

    // Quadratic smooth chain Q -> T -> t
    const qt = parseSvgPath('M0 10Q5 0 10 10T20 10t10 0');
    expect(qt).toEqual([
      { op: 'moveTo', x: 0, y: 10 },
      { op: 'quadTo', cx: 5, cy: 0, x: 10, y: 10 },
      { op: 'quadTo', cx: 15, cy: 20, x: 20, y: 10 },
      { op: 'quadTo', cx: 25, cy: 0, x: 30, y: 10 },
    ]);

    // Smooth cubic after non-cubic M (like lucide smile): first s uses current point as c1,
    // second s reflects previous c2 across midpoint (12, 16) -> (14.5, 16).
    const smoothCubic = parseSvgPath('M8 14s1.5 2 4 2 4-2 4-2');
    expect(smoothCubic).toEqual([
      { op: 'moveTo', x: 8, y: 14 },
      { op: 'cubicTo', c1x: 8, c1y: 14, c2x: 9.5, c2y: 16, x: 12, y: 16 },
      { op: 'cubicTo', c1x: 14.5, c1y: 16, c2x: 16, c2y: 14, x: 16, y: 14 },
    ]);
  });

  test('converts W3C elliptical arcs A/a (including compressed flags) to accurate cubics', () => {
    // 180-degree semicircle of radius 5 from (7, 12) to (17, 12) sweeping clockwise (top half: y <= 12)
    const semi = parseSvgPath('M7 12A5 5 0 0 1 17 12');
    expect(semi[0]).toEqual({ op: 'moveTo', x: 7, y: 12 });
    const cubics = semi.slice(1) as Extract<PathCommand, { op: 'cubicTo' }>[];
    expect(cubics).toHaveLength(2);
    // Midpoint between the two 90-degree segments must sit at the top apex (12, 7)
    expect(cubics[0]!.x).toBeCloseTo(12, 5);
    expect(cubics[0]!.y).toBeCloseTo(7, 5);
    expect(cubics[1]!.x).toBeCloseTo(17, 5);
    expect(cubics[1]!.y).toBeCloseTo(12, 5);

    // Compressed arc flags (`01` with no whitespace) must match separated flags (`0 1`)
    const compressed = parseSvgPath('M7 12a5 5 0 0110 0');
    expect(compressed).toHaveLength(semi.length);
    for (let i = 0; i < semi.length; i++) {
      expect(compressed[i]).toEqual(semi[i]);
    }

    // Scale applies cleanly to arc geometry and endpoints
    const scaled = parseSvgPath('M7 12A5 5 0 0 1 17 12', 2);
    const scaledFirst = scaled[1] as Extract<PathCommand, { op: 'cubicTo' }>;
    expect(scaledFirst.x).toBeCloseTo(24, 5);
    expect(scaledFirst.y).toBeCloseTo(14, 5);

    // Large arc (270 degrees) splits into 3 cubic segments and ends at target
    const largeArc = parseSvgPath('M12 2A10 10 0 1 1 2 12');
    expect(largeArc.slice(1)).toHaveLength(3);
    const largeEnd = largeArc[3] as Extract<PathCommand, { op: 'cubicTo' }>;
    expect(largeEnd.x).toBeCloseTo(2, 5);
    expect(largeEnd.y).toBeCloseTo(12, 5);

    // F.6.6.3 out-of-range radii auto-scaling + rotated ellipse + degenerate rx=0 -> lineTo
    const upscaled = parseSvgPath('M0 0A1 1 45 0 1 10 0');
    expect(upscaled.length).toBeGreaterThan(1);
    const upscaledLast = upscaled[upscaled.length - 1] as Extract<PathCommand, { op: 'cubicTo' }>;
    expect(upscaledLast.x).toBeCloseTo(10, 5);
    expect(upscaledLast.y).toBeCloseTo(0, 5);

    expect(parseSvgPath('M1 2A0 5 0 0 1 8 9')).toEqual([
      { op: 'moveTo', x: 1, y: 2 },
      { op: 'lineTo', x: 8, y: 9 },
    ]);

    // Consecutive leading-dot decimals without spaces (as in Lucide `moon`)
    const moonCubic = parseSvgPath('M10 10c.405-.022.617.46.402.803');
    expect(moonCubic).toEqual([
      { op: 'moveTo', x: 10, y: 10 },
      {
        op: 'cubicTo',
        c1x: 10.405,
        c1y: 9.978,
        c2x: 10.617,
        c2y: 10.46,
        x: 10.402,
        y: 10.803,
      },
    ]);
  });

  test('horizontal flipX mirrors rewind coordinates exactly across x = 12', () => {
    const color: Color4f = [1, 1, 1, 1];
    const forward = buildIconCommands('forward', 24, color);
    const rewind = buildIconCommands('rewind', 24, color);
    expect(forward).toHaveLength(1);
    expect(rewind).toHaveLength(1);
    const fCmds = (forward[0] as Extract<NativePictureCmd, { op: 'drawPath' }>).path.commands;
    const rCmds = (rewind[0] as Extract<NativePictureCmd, { op: 'drawPath' }>).path.commands;
    expect(rCmds).toHaveLength(fCmds.length);

    for (let i = 0; i < fCmds.length; i++) {
      const f = fCmds[i]!;
      const r = rCmds[i]!;
      expect(r.op).toBe(f.op);
      if (f.op === 'moveTo' && r.op === 'moveTo') {
        expect(r.x).toBeCloseTo(24 - f.x, 5);
        expect(r.y).toBeCloseTo(f.y, 5);
      } else if (f.op === 'lineTo' && r.op === 'lineTo') {
        expect(r.x).toBeCloseTo(24 - f.x, 5);
        expect(r.y).toBeCloseTo(f.y, 5);
      } else if (f.op === 'cubicTo' && r.op === 'cubicTo') {
        expect(r.c1x).toBeCloseTo(24 - f.c1x, 5);
        expect(r.c1y).toBeCloseTo(f.c1y, 5);
        expect(r.c2x).toBeCloseTo(24 - f.c2x, 5);
        expect(r.c2y).toBeCloseTo(f.c2y, 5);
        expect(r.x).toBeCloseTo(24 - f.x, 5);
        expect(r.y).toBeCloseTo(f.y, 5);
      }
    }
  });
});

describe('lucide icon catalog & Icon component', () => {
  test('every icon in ICON_NAMES (all 87 icons including cloud/calendar/arrow-up-right, qr-code, down/up/chevron and menu/player glyphs) compiles in bounds', () => {
    expect(ICON_NAMES).toHaveLength(87);
    expect(new Set(ICON_NAMES).size).toBe(87);
    expect(ICON_NAMES).toContain('down');
    expect(ICON_NAMES).toContain('up');
    expect(ICON_NAMES).toContain('chevron');

    const color = color4f(LIGHT_PALETTE.ink);
    for (const size of [16, 24, 36]) {
      for (const name of ICON_NAMES) {
        const cmds = buildIconCommands(name, size, color);
        expect(cmds.length).toBeGreaterThan(0);

        for (const cmd of cmds) {
          const coords = collectCoords(cmd);
          expect(coords.length).toBeGreaterThan(0);
          for (const val of coords) {
            expect(Number.isFinite(val)).toBe(true);
            expect(val).toBeGreaterThanOrEqual(-0.01);
            expect(val).toBeLessThanOrEqual(size + 0.01);
          }
        }
      }
    }

    // Verify brand special paint styling (1.75 stroke + solid fill triangle) and more (3 fill dots)
    const brand = buildIconCommands('brand', 24, color);
    expect(brand).toHaveLength(3);
    expect(brand[0]!.op === 'drawPath' && brand[0]!.paint.strokeWidth).toBeCloseTo(1.75, 5);
    expect(brand[1]!.op === 'drawRRect' && brand[1]!.paint.strokeWidth).toBeCloseTo(1.75, 5);
    expect(brand[2]!.op === 'drawPath' && brand[2]!.paint.style).toBe('fill');

    const more = buildIconCommands('more', 24, color);
    expect(more).toHaveLength(3);
    for (const dot of more) {
      expect(dot.op).toBe('drawCircle');
      if (dot.op === 'drawCircle') {
        expect(dot.paint.style).toBe('fill');
      }
    }

    // Zero / transparent guards
    expect(buildIconCommands('home', 0, color)).toEqual([]);
    expect(buildIconCommands('home', 24, [1, 1, 1, 0])).toEqual([]);
  });

  test('Icon mounts, updates reactively without leaks, and cleans up all resources on Scope dispose', () => {
    const mock = createStrictMockLimCore();
    const original = globalThis.__lim_core;
    globalThis.__lim_core = mock.core;
    try {
      const { engine } = mock.core;
      engine.createViewport(1, { width: 400, height: 300 }, 1);

      const iconName = signal<IconName>('home');
      const iconSize = signal<number>(20);
      const iconColor = signal<Color4f>(color4f(LIGHT_PALETTE.ink));

      const app = mountLimApp(
        (scope) =>
          Icon(scope, {
            name: iconName,
            size: iconSize,
            color: iconColor,
            style: fixed({ flexShrink: 0 }),
          }),
        1,
      );

      expect(mock.liveNodeCount()).toBe(2); // viewport root + Icon node
      expect(mock.livePictureCount()).toBe(1);
      expect(engine.resourceStats().pictures).toBe(1);
      expect(engine.slotCount()).toBe(0);

      const children = engine.children(app.root);
      expect(children).toHaveLength(1);
      const iconNode = children[0]!;
      expect(mock.getNodeStyle(iconNode)).toMatchObject({
        flexShrink: 0,
        size: {
          width: { tag: 'length', value: 20 },
          height: { tag: 'length', value: 20 },
        },
      });
      const initialVisual = mock.getNodeVisual(iconNode);
      expect(initialVisual?.hit).toBe(HitMode.IgnoreSubtree);
      expect(initialVisual?.content).toHaveLength(1);
      expect(initialVisual?.content?.[0]).toMatchObject({
        op: 'picture',
        bounds: { kind: 'Envelope', rect: [0, 0, 20, 20] },
      });

      // Update reactive props and ensure replaced pictures are properly destroyed after rebind.
      iconName('settings');
      expect(mock.livePictureCount()).toBe(1);
      iconSize(32);
      expect(mock.livePictureCount()).toBe(1);
      expect(mock.getNodeVisual(iconNode)?.content?.[0]).toMatchObject({
        op: 'picture',
        bounds: { kind: 'Envelope', rect: [0, 0, 32, 32] },
      });
      iconColor(color4f(DARK_PALETTE.ink));
      expect(mock.livePictureCount()).toBe(1);

      // Transparent color releases the picture cleanly without leaving stale handles.
      iconColor([1, 1, 1, 0]);
      expect(mock.livePictureCount()).toBe(0);
      iconColor(color4f(DARK_PALETTE.ink));
      expect(mock.livePictureCount()).toBe(1);

      // Unmount / dispose scope: all pictures and slots must drop to zero.
      app.unmount();
      expect(engine.slotCount()).toBe(0);
      expect(engine.resourceStats().pictures).toBe(0);
      expect(mock.livePictureCount()).toBe(0);
      expect(mock.liveNodeCount()).toBe(1); // viewport root only
    } finally {
      globalThis.__lim_core = original;
    }
  });
});
