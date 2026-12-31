import { describe, expect, test } from 'bun:test';
import {
  HitMode,
  hexColor4f,
  type Color4f,
  type Matrix3,
  type NativePictureCmd,
  type SvgPathSpec,
} from '@lim/ui-core';
import { fixed, mountLimApp, signal } from '@lim/signals-runtime';
import { createStrictMockLimCore } from '../../../lim/bindings/js/signals-runtime/tests/mockLimCore';
import { Icon } from '../Icon';
import { buildIconCommands, ICON_NAMES, type IconName } from './lucide';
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

function applyMatrix2D(m: Matrix3, x: number, y: number): readonly [number, number] {
  return [m[0] * x + m[1] * y + m[2], m[3] * x + m[4] * y + m[5]];
}

function collectNonPathCoords(cmd: NativePictureCmd): number[] {
  const nums: number[] = [];
  switch (cmd.op) {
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
    case 'drawPath':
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

describe('native SVG PathSpec & icon transforms', () => {
  test('emits native { svg, matrix } drawPath specs with exact scale matrices', () => {
    const color: Color4f = [1, 1, 1, 1];
    for (const size of [16, 24, 36]) {
      const scale = size / 24;
      const home = buildIconCommands('home', size, color);
      expect(home).toHaveLength(1);
      const drawPath = home[0] as Extract<NativePictureCmd, { op: 'drawPath' }>;
      expect(drawPath.op).toBe('drawPath');
      expect('svg' in drawPath.path).toBe(true);
      expect('commands' in drawPath.path).toBe(false);
      const svgPath = drawPath.path as SvgPathSpec;
      expect(svgPath.svg.trim().startsWith('M')).toBe(true);
      expect(svgPath.matrix).toEqual([scale, 0, 0, 0, scale, 0, 0, 0, 1]);
      expect(applyMatrix2D(svgPath.matrix!, 12, 6)).toEqual([12 * scale, 6 * scale]);
    }
  });

  test('horizontal flipX emits [-scale, 0, size, 0, scale, 0, 0, 0, 1] mirroring x across 24x24 viewBox', () => {
    const color: Color4f = [1, 1, 1, 1];
    for (const [normalName, flippedName] of [
      ['forward', 'rewind'],
      ['next', 'prev'],
    ] as const) {
      for (const size of [16, 24, 36]) {
        const scale = size / 24;
        const normal = buildIconCommands(normalName, size, color);
        const flipped = buildIconCommands(flippedName, size, color);
        expect(normal).toHaveLength(1);
        expect(flipped).toHaveLength(1);

        const normalPath = (normal[0] as Extract<NativePictureCmd, { op: 'drawPath' }>)
          .path as SvgPathSpec;
        const flippedPath = (flipped[0] as Extract<NativePictureCmd, { op: 'drawPath' }>)
          .path as SvgPathSpec;

        expect(flippedPath.svg).toBe(normalPath.svg);
        expect(normalPath.matrix).toEqual([scale, 0, 0, 0, scale, 0, 0, 0, 1]);
        expect(flippedPath.matrix).toEqual([-scale, 0, size, 0, scale, 0, 0, 0, 1]);

        // Verify exact coordinate mirror: x' = (24 - x) * scale, y' = y * scale
        const [x0, y0] = applyMatrix2D(flippedPath.matrix!, 0, 6);
        expect(x0).toBeCloseTo(size, 5);
        expect(y0).toBeCloseTo(6 * scale, 5);

        const [xMid, yMid] = applyMatrix2D(flippedPath.matrix!, 12, 12);
        expect(xMid).toBeCloseTo(size * 0.5, 5);
        expect(yMid).toBeCloseTo(12 * scale, 5);

        const [x24, y24] = applyMatrix2D(flippedPath.matrix!, 24, 18);
        expect(x24).toBeCloseTo(0, 5);
        expect(y24).toBeCloseTo(18 * scale, 5);
      }
    }
  });
});

describe('lucide icon catalog & Icon component', () => {
  test('every icon in ICON_NAMES (all 92 icons including community/editor/cloud/calendar/arrow-up-right, qr-code, down/up/chevron and menu/player glyphs) compiles cleanly', () => {
    expect(ICON_NAMES).toHaveLength(92);
    expect(new Set(ICON_NAMES).size).toBe(92);
    expect(ICON_NAMES).toContain('down');
    expect(ICON_NAMES).toContain('up');
    expect(ICON_NAMES).toContain('chevron');

    const color = color4f(LIGHT_PALETTE.ink);
    for (const size of [16, 24, 36]) {
      const scale = size / 24;
      for (const name of ICON_NAMES) {
        const cmds = buildIconCommands(name, size, color);
        expect(cmds.length).toBeGreaterThan(0);

        for (const cmd of cmds) {
          if (cmd.op === 'drawPath') {
            expect('svg' in cmd.path).toBe(true);
            const svgSpec = cmd.path as SvgPathSpec;
            expect(svgSpec.svg.trim().length).toBeGreaterThan(0);
            expect(/^[Mm]/.test(svgSpec.svg.trim())).toBe(true);
            expect(svgSpec.matrix).toBeDefined();
            expect(svgSpec.matrix).toHaveLength(9);
            for (const entry of svgSpec.matrix!) {
              expect(Number.isFinite(entry)).toBe(true);
            }
            const isNormal =
              Math.abs(svgSpec.matrix![0] - scale) < 1e-6 && Math.abs(svgSpec.matrix![2]) < 1e-6;
            const isFlipped =
              Math.abs(svgSpec.matrix![0] + scale) < 1e-6 &&
              Math.abs(svgSpec.matrix![2] - size) < 1e-6;
            expect(isNormal || isFlipped).toBe(true);
            expect(svgSpec.matrix![4]).toBeCloseTo(scale, 6);
            expect(svgSpec.matrix![8]).toBe(1);
          } else {
            const coords = collectNonPathCoords(cmd);
            expect(coords.length).toBeGreaterThan(0);
            for (const val of coords) {
              expect(Number.isFinite(val)).toBe(true);
              expect(val).toBeGreaterThanOrEqual(-0.01);
              expect(val).toBeLessThanOrEqual(size + 0.01);
            }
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
