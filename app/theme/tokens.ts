import { hexColor4f, type Color4f } from '@lim/ui-core';

export interface ThemePalette {
  readonly dark: boolean;
  readonly bg: string;
  readonly surface: string;
  readonly surfaceElevated: string;
  readonly soft: string;
  readonly hover: string;
  readonly line: string;
  readonly strong: string;
  readonly ink: string;
  readonly secondary: string;
  readonly muted: string;
  readonly tertiary: string;
  readonly cta: string;
  readonly onCta: string;
  readonly accent: string;
  readonly danger: string;
  readonly scrim: string;
}

// Exact color parity with `src/ui.rs::Palette::new` (`0xAARRGGBB` -> `#RRGGBB` / `#RRGGBBAA`).
export const LIGHT_PALETTE: ThemePalette = Object.freeze({
  dark: false,
  bg: '#f0f0e7',
  surface: '#ffffff',
  surfaceElevated: '#ffffff',
  soft: '#e9e9e2',
  hover: '#e3e6ec',
  line: '#0f172a12',
  strong: '#0f172a24',
  ink: '#14161a',
  secondary: '#424752',
  muted: '#5b606b',
  tertiary: '#676d79',
  cta: '#181a1f',
  onCta: '#ffffff',
  accent: '#181a1f',
  danger: '#c53932',
  scrim: '#0f172a6b',
});

export const DARK_PALETTE: ThemePalette = Object.freeze({
  dark: true,
  bg: '#0e0f12',
  surface: '#16171c',
  surfaceElevated: '#272932',
  soft: '#1f2128',
  hover: '#242630',
  line: '#ffffff12',
  strong: '#ffffff21',
  ink: '#eeeeee',
  secondary: '#b4b8c2',
  muted: '#9a9a9a',
  tertiary: '#878c99',
  cta: '#edeef0',
  onCta: '#0e0f12',
  accent: '#edeef0',
  danger: '#f07a74',
  scrim: '#07080aad',
});

export function resolvePalette(dark: boolean): ThemePalette {
  return dark ? DARK_PALETTE : LIGHT_PALETTE;
}

export function color4f(hex: string, alpha?: number): Color4f {
  return alpha === undefined ? hexColor4f(hex) : hexColor4f(hex, alpha);
}

export const NARROW_BREAKPOINT = 750;
export const WIDE_BREAKPOINT = 1280;
export const HIT_TARGET_MIN = 44;

export const SPACING = {
  xs: 4,
  sm: 8,
  md: 12,
  lg: 16,
  xl: 20,
  xxl: 24,
  xxxl: 32,
} as const;

export const RADIUS = {
  thumb: 12,
  cover: 16,
  card: 20,
  dialog: 28,
  pill: 9999,
} as const;

export const TYPOGRAPHY = {
  h1: 22,
  h2: 18,
  body: 16,
  label: 14,
  caption: 13,
  micro: 12,
  lineHeightRatio: 1.45,
} as const;

export function edgeMargin(width: number): number {
  if (width <= NARROW_BREAKPOINT) return SPACING.lg;
  if (width < WIDE_BREAKPOINT) return SPACING.xxl;
  return SPACING.xxxl;
}
