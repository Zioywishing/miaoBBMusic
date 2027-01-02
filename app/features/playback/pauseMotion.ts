import { SlotKind, type SlotHandle } from '@lim/ui-core';
import { createSlot, signal, watch, untrack, type Scope } from '@lim/signals-runtime';
import { bindMotionMapping } from '../../native/motionMapping';
import { computeGlassOptics, type GlassBackdropSlots } from '../../native/glass';
import { tryTransitionInputs } from '../../native/transition';

interface PauseMotion {
  phase: SlotHandle<'scalar'>;
  diameter: () => number;
  mounted: () => number;
  side: () => number;
  glass: () => GlassBackdropSlots | null;
  performance: () => boolean;
  spaceScale: () => number;
  anchor: () => readonly [number, number];
  stageSize: () => readonly [number, number];
  translation: SlotHandle<'matrix'>;
  icon: SlotHandle<'matrix'>;
  iconSide: number;
  hit: SlotHandle<'matrix'>;
  rect: SlotHandle<'vec4'>;
  opacity: SlotHandle<'scalar'>;
}

export function bindPauseMotion(scope: Scope, p: PauseMotion) {
  const flight = tryTransitionInputs();
  // Retarget from the last presented sample. An interrupted flight restarts
  // progress at zero, while a resize within a flight uses its remaining time.
  const current = createSlot(scope, SlotKind.Vec4, [untrack(p.diameter), 0, 0, 0]);
  const source = signal(current.get());
  watch(scope, p.diameter, () => source(current.get()));
  bindMotionMapping(scope, (m) => {
    const [left, top] = p.anchor();
    const half = p.side() / 2,
      d = p.mounted();
    const restX = left + half,
      restY = top + half;
    const active = flight ? m.read(flight.fullscreenState, 2) : 0;
    // fullscreenState[0] keeps the absolute mix across reversals. A new
    // diameter segment starts at the last sample with its own zero-based clock.
    const progress = flight ? m.select(active, m.curve(m.read(flight.page), 'ease'), 1) : 1;
    const center = (i: number, rest: number) =>
      flight
        ? m.select(
            active,
            m.add(
              m.read(flight.fullscreenRect, i),
              m.mul(0.5, m.read(flight.fullscreenRect, i + 2)),
            ),
            rest,
          )
        : rest;
    const stage = p.stageSize();
    const cx = center(0, left + stage[0] / 2),
      cy = center(1, top + stage[1] / 2);
    const [previous, at, wasActive, lastDirection] = source();
    const direction = flight ? m.read(flight.fullscreenState, 3) : 0;
    const offset =
      wasActive && at < 1 ? m.select(m.abs(m.sub(direction, lastDirection)), 0, at) : 0;
    const fraction = m.clamp(m.div(m.sub(progress, offset), m.sub(1, offset)), 0, 1);
    const diameter = m.lerp(previous, p.diameter(), fraction);
    m.write(current.handle, diameter, progress, active, direction);
    const ratio = m.div(diameter, Math.max(1, d));
    const a = m.read(p.phase);
    const u = m.sub(a, 1);
    const back = m.add(1, m.mul(0.74, m.mul(m.mul(u, u), m.add(m.mul(2.65, u), 1.65))));
    const shown = m.mul(diameter, back);
    // Ease into the linear reveal with zero initial velocity. The remainder
    // keeps the original 3x opacity ramp and the independent elastic radius.
    const opacity = m.clamp(m.mul(a, 3), 0, 1);
    m.write(p.opacity, m.mul(opacity, m.curve(m.mul(opacity, 4), 'smooth')));
    const s = Math.max(1, p.spaceScale());
    function align(v: typeof cx) {
      const raw = m.sub(v, half);
      return s > 1 ? m.div(m.round(m.mul(raw, s)), s) : raw;
    }
    const fx = align(cx),
      fy = align(cy),
      lx = m.sub(cx, fx),
      ly = m.sub(cy, fy);
    const rad = m.mul(0.5, shown);
    m.write(p.translation, 1 / s, 0, m.sub(fx, left), 0, 1 / s, m.sub(fy, top));
    const size = m.mul(2 * s, rad);
    m.write(p.rect, m.mul(s, m.sub(lx, rad)), m.mul(s, m.sub(ly, rad)), size, size);
    const iconSide = p.iconSide;
    for (const [slot, k, side] of [
      [p.icon, m.div(shown, iconSide), iconSide],
      [p.hit, ratio, d],
    ] as const) {
      const inset = m.mul(side / 2, m.sub(1, k));
      m.write(slot, k, 0, m.add(inset, m.sub(cx, restX)), 0, k, m.add(inset, m.sub(cy, restY)));
    }
    const glass = p.glass();
    if (!glass) return;
    const r = m.max(0.5, m.sub(rad, 0.45));
    const { opticsA, opticsB } = computeGlassOptics(
      'clear',
      d / 2,
      p.performance() ? 'balanced' : 'ultra',
    );
    m.write(glass.viewportMeta, fx, fy, 0, 0);
    m.write(glass.pointerLight, m.add(fx, 24), m.add(fy, 4), 0.36, 0);
    m.write(glass.trackGeom, lx, ly, r, r);
    m.write(glass.opticsA, opticsA[0], opticsA[1], Math.min(0.62, opticsA[2]), r);
    m.write(glass.opticsB, ...opticsB);
  });
}
