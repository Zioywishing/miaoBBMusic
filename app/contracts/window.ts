/**
 * Unified window surface geometry, raw safe-area insets, and chrome material config.
 *
 * Leaf contract module with zero internal dependencies.
 * Distinct from `PageFrame.bottom`, `WindowSafeInsets.bottom` always represents the raw
 * system safe-area inset (navigation gesture bar / home indicator), never folded with
 * floating chrome height or mini-player reserve.
 */

export interface WindowSafeInsets {
  readonly top: number;
  readonly right: number;
  readonly bottom: number;
  readonly left: number;
}

export interface WindowChromeConfig {
  readonly glassMode?: string | null | undefined;
  readonly gpu?: boolean | undefined;
}

export type ResolvedWindowGlassMode = 'liquid' | 'performance' | 'blur' | 'tint';

export interface WindowSurfaceFacts {
  readonly width: number;
  readonly height: number;
  readonly viewportHeight: number;
  readonly dpr: number;
  readonly safeInsets: WindowSafeInsets;
  readonly coarse: boolean;
  readonly fullscreen: boolean;
  readonly pip: boolean;
  readonly reduced: boolean;
  readonly chrome: WindowChromeConfig;
}

export interface WindowSafeInsetsInput {
  readonly safeInsets?: Partial<WindowSafeInsets> | null | undefined;
  readonly top?: number | null | undefined;
  readonly right?: number | null | undefined;
  readonly bottom?: number | null | undefined;
  readonly left?: number | null | undefined;
  readonly safeTop?: number | null | undefined;
  readonly safeRight?: number | null | undefined;
  readonly safeBottom?: number | null | undefined;
  readonly safeLeft?: number | null | undefined;
}

export const GLASS_BLUR_SOFTWARE_AREA_MAX_PX = 180_000;

function sanitizeInset(value: number | null | undefined): number {
  return typeof value === 'number' && Number.isFinite(value) && value > 0 ? value : 0;
}

export function computeGlassAreaPx(width: number, height: number, dpr = 1): number {
  const safeW = Number.isFinite(width) && width > 0 ? width : 0;
  const safeH = Number.isFinite(height) && height > 0 ? height : 0;
  const safeDpr = Number.isFinite(dpr) && dpr > 0 ? dpr : 1;
  return safeW * safeH * safeDpr * safeDpr;
}

export function resolveWindowSafeInsets(input?: WindowSafeInsetsInput | null): WindowSafeInsets {
  if (!input) {
    return { top: 0, right: 0, bottom: 0, left: 0 };
  }
  const nested = input.safeInsets;
  return {
    top: sanitizeInset(nested?.top ?? input.safeTop ?? input.top),
    right: sanitizeInset(nested?.right ?? input.safeRight ?? input.right),
    bottom: sanitizeInset(nested?.bottom ?? input.safeBottom ?? input.bottom),
    left: sanitizeInset(nested?.left ?? input.safeLeft ?? input.left),
  };
}

export function resolveWindowGlassMode(
  chrome?: WindowChromeConfig | null,
  areaPx = 0,
): ResolvedWindowGlassMode {
  switch (chrome?.glassMode) {
    case 'liquid':
      return 'liquid';
    case 'liquidPerformance':
    case 'performance':
      return 'performance';
    case 'blur':
      return 'blur';
    case 'tint':
      return 'tint';
    default: {
      if (chrome?.gpu === true) {
        return 'liquid';
      }
      const safeArea = Number.isFinite(areaPx) && areaPx > 0 ? areaPx : 0;
      return safeArea <= GLASS_BLUR_SOFTWARE_AREA_MAX_PX ? 'blur' : 'tint';
    }
  }
}

export function resolveGlassModeForArea(
  chrome: WindowChromeConfig | null | undefined,
  width: number,
  height: number,
  dpr = 1,
): ResolvedWindowGlassMode {
  return resolveWindowGlassMode(chrome, computeGlassAreaPx(width, height, dpr));
}
