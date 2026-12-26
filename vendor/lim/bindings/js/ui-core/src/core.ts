import type { Color4f, LimCoreEngine, LimCoreGlobal, LimCoreSkia, LimCoreTaffy } from './types';

interface LimGlobalScope {
  __lim_core?: LimCoreGlobal;
}

/**
 * Returns the native `globalThis.__lim_core` bridge installed by `lim-rquickjs`.
 * Explicitly throws if the native runtime binding has not been installed.
 */
export function getLimCore(): LimCoreGlobal {
  const core = (globalThis as LimGlobalScope).__lim_core;
  if (!core) {
    throw new Error(
      '[@lim/ui-core] globalThis.__lim_core is not installed. Ensure lim_rquickjs::install_core() has been called before executing JS code.',
    );
  }
  return core;
}

/** Direct accessor for `globalThis.__lim_core.engine`. */
export function engine(): LimCoreEngine {
  return getLimCore().engine;
}

/** Direct accessor for `globalThis.__lim_core.taffy`. */
export function taffy(): LimCoreTaffy {
  return getLimCore().taffy;
}

/** Direct accessor for `globalThis.__lim_core.skia`. */
export function skia(): LimCoreSkia {
  return getLimCore().skia;
}

function parseHexByte(hex: string, offset: number): number {
  const value = Number.parseInt(hex.slice(offset, offset + 2), 16);
  if (Number.isNaN(value)) {
    throw new Error(`[@lim/ui-core] Invalid hex color "${hex}"`);
  }
  return value / 255;
}

function parseHexNibble(hex: string, offset: number): number {
  const ch = hex.charAt(offset);
  const value = Number.parseInt(ch + ch, 16);
  if (Number.isNaN(value)) {
    throw new Error(`[@lim/ui-core] Invalid hex color "${hex}"`);
  }
  return value / 255;
}

/**
 * Pure helper converting `#RGB`, `#RGBA`, `#RRGGBB`, or `#RRGGBBAA` (with or without `#`)
 * into a native Skia `Color4f` tuple `[r, g, b, a]` in `0..1`.
 *
 * Explicitly throws on malformed input (zero silent fallbacks).
 */
export function hexColor4f(hex: string, alpha?: number): Color4f {
  if (typeof hex !== 'string') {
    throw new Error('[@lim/ui-core] hexColor4f expects a hex string.');
  }
  const raw = hex.startsWith('#') ? hex.slice(1) : hex;
  if (!/^[0-9a-fA-F]+$/.test(raw)) {
    throw new Error(`[@lim/ui-core] Invalid hex color "${hex}"`);
  }

  let r: number;
  let g: number;
  let b: number;
  let a = 1;

  if (raw.length === 3) {
    r = parseHexNibble(raw, 0);
    g = parseHexNibble(raw, 1);
    b = parseHexNibble(raw, 2);
  } else if (raw.length === 4) {
    r = parseHexNibble(raw, 0);
    g = parseHexNibble(raw, 1);
    b = parseHexNibble(raw, 2);
    a = parseHexNibble(raw, 3);
  } else if (raw.length === 6) {
    r = parseHexByte(raw, 0);
    g = parseHexByte(raw, 2);
    b = parseHexByte(raw, 4);
  } else if (raw.length === 8) {
    r = parseHexByte(raw, 0);
    g = parseHexByte(raw, 2);
    b = parseHexByte(raw, 4);
    a = parseHexByte(raw, 6);
  } else {
    throw new Error(
      `[@lim/ui-core] Invalid hex color length in "${hex}". Expected 3, 4, 6, or 8 hex digits.`,
    );
  }

  if (alpha !== undefined) {
    if (typeof alpha !== 'number' || !Number.isFinite(alpha) || alpha < 0 || alpha > 1) {
      throw new Error(
        `[@lim/ui-core] Invalid alpha ${String(alpha)} in hexColor4f. Expected a finite number in [0, 1].`,
      );
    }
    a = alpha;
  }

  return [r, g, b, a];
}
