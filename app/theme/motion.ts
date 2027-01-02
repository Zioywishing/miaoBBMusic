// Unified motion durations (milliseconds), interaction scales, springs, and easing curves.
// Mirrors `src/motion.rs` and `docs/motion-guidelines.md`.

export const DURATION = {
  micro: 120,
  standard: 160,
  nav: 240,
  search: 280,
  spatial: 320,
} as const;

export const SCALE = {
  press: 0.984,
  hover: 1.009,
  rest: 1.0,
} as const;

export const SPRING_PRESETS = {
  tactile: { stiffness: 620, damping: 38, mass: 1 },
  micro: { stiffness: 520, damping: 36, mass: 1 },
  standard: { stiffness: 360, damping: 32, mass: 1 },
  lens: { stiffness: 320, damping: 28, stretchFactor: 0.42 },
} as const;

function clampUnit(t: number): number {
  if (t <= 0 || Number.isNaN(t)) return 0;
  if (t >= 1) return 1;
  return t;
}

function cubicSample(u: number, a: number, b: number): number {
  const v = 1 - u;
  return 3 * u * v * (v * a + u * b) + u * u * u;
}

function solveCubicX(t: number, x1: number, x2: number, iterations: number): number {
  let low = 0;
  let high = 1;
  for (let i = 0; i < iterations; i++) {
    const mid = (low + high) * 0.5;
    if (cubicSample(mid, x1, x2) < t) {
      low = mid;
    } else {
      high = mid;
    }
  }
  return (low + high) * 0.5;
}

/** Standard deceleration `cubic-bezier(0.2, 0.8, 0.2, 1)` on normalized `t ∈ [0, 1]`. */
export function easeCurve(t: number): number {
  const clamped = clampUnit(t);
  if (clamped === 0 || clamped === 1) return clamped;
  const u = solveCubicX(clamped, 0.2, 0.2, 22);
  return cubicSample(u, 0.8, 1.0);
}

/** Symmetric `smoothstep` on normalized `t ∈ [0, 1]`. */
export function smoothCurve(t: number): number {
  const clamped = clampUnit(t);
  return clamped * clamped * (3 - 2 * clamped);
}

/** Spatial trajectory `cubic-bezier(0.22, 1, 0.36, 1)` on normalized `t ∈ [0, 1]`. */
export function coverCurve(t: number): number {
  const clamped = clampUnit(t);
  if (clamped === 0 || clamped === 1) return clamped;
  const u = solveCubicX(clamped, 0.22, 0.36, 22);
  return cubicSample(u, 1.0, 1.0);
}

// The recorded cover path is linear between 32 equal-distance samples
// and five time samples in the tail. Only the latter use 16 bisections.
export const COVER_STOPS: readonly (readonly [number, number])[] = [
  ...Array.from({ length: 32 }, (_, i) => {
    const p = i / 32;
    return [cubicSample(1 - Math.cbrt(1 - p), 0.22, 0.36), p] as const;
  }),
  ...[0.65, 0.78, 0.88, 0.95].map(
    (t) => [t, cubicSample(solveCubicX(t, 0.22, 0.36, 16), 1, 1)] as const,
  ),
  [1, 1],
];

export const PAGE_MOTION = {
  duration: DURATION.standard,
  micro: DURATION.micro,
  distance: 18,
  exitDistance: 12,
  loadingCycles: 6,
} as const;
