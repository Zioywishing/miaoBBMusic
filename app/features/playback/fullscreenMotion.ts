import type { SlotHandle } from '@lim/ui-core';
import type { Scope } from '@lim/signals-runtime';
import { bindMotionMapping } from '../../native/motionMapping';
import type { StageSafeInsetsTuple } from '../../native/stageSurface';
import { tryTransitionInputs } from '../../native/transition';
import type { controlSpacing, PlayerControlsFlightSlots } from './PlayerControls';

interface Endpoint extends PlayerControlsFlightSlots {
  width: () => number;
  height: () => number;
  topHeight: () => number;
  bottomHeight: () => number;
  spacing?: () => ReturnType<typeof controlSpacing>;
  alpha?: SlotHandle<'scalar'>;
}

interface Flight extends Endpoint {
  origin: SlotHandle<'vec4'>;
  rect: SlotHandle<'vec4'>;
  radius: SlotHandle<'scalar'>;
  spinner: SlotHandle<'matrix'>;
  restingRadius: () => number;
  from: () => StageSafeInsetsTuple;
  to: () => StageSafeInsetsTuple;
  bottomBase: () => number;
  outgoing?: Endpoint;
  bars?: SlotHandle<'scalar'>;
}

// The source rectangle is in window coordinates. Every child consumes the same
// local rectangle, including the video clip, whose origin can change on rotation.
export function bindFullscreenMotion(scope: Scope, p: Flight) {
  const transition = tryTransitionInputs();
  if (!transition) return;
  const { fullscreenRect, fullscreenState } = transition;
  bindMotionMapping(scope, (m) => {
    const active = m.read(fullscreenState, 2);
    const progress = m.select(active, m.read(fullscreenState), 1);
    const x = m.select(active, m.sub(m.read(fullscreenRect), m.read(p.origin)), 0);
    const y = m.select(active, m.sub(m.read(fullscreenRect, 1), m.read(p.origin, 1)), 0);
    const w = m.select(active, m.read(fullscreenRect, 2), p.width());
    const h = m.select(active, m.read(fullscreenRect, 3), p.height());
    m.write(p.rect, x, y, w, h);
    m.write(p.radius, m.select(active, m.read(fullscreenState, 1), p.restingRadius()));
    const from = p.from(),
      to = p.to();
    const a = p.outgoing?.spacing?.(),
      b = p.spacing?.();
    // Both endpoint layouts keep their measured text, gaps and tool sets.
    // Move their anchors to the same interpolated insets without scaling glyphs.
    function position(layer: Endpoint, source: boolean) {
      const dw = m.sub(w, layer.width()),
        dh = m.sub(h, layer.height());
      const delta = (first: number, last: number) =>
        m.sub(m.lerp(first, last, progress), source ? first : last);
      const top = delta(from[0], to[0]);
      const bottom = delta(
        Math.max(from[2], a?.baseBottom ?? p.bottomBase()),
        Math.max(to[2], b?.baseBottom ?? p.bottomBase()),
      );
      const start = m.add(x, delta(from[3], to[3]));
      const end = m.sub(m.add(x, dw), delta(from[1], to[1]));
      const header = m.add(y, top),
        footer = m.sub(m.add(y, dh), bottom);
      const pad = delta(a?.header ?? 0, b?.header ?? 0);
      const inset = delta(a?.padX ?? 0, b?.padX ?? 0);
      const left = m.add(start, inset),
        right = m.sub(end, inset);
      m.write(layer.topStartShiftSlot, 1, 0, m.add(start, pad), 0, 1, header);
      m.write(layer.topEndShiftSlot, 1, 0, m.sub(end, pad), 0, 1, header);
      m.write(layer.bottomStartShiftSlot, 1, 0, left, 0, 1, footer);
      m.write(layer.bottomEndShiftSlot, 1, 0, right, 0, 1, footer);
      m.write(layer.leftCenterShiftSlot, 1, 0, start, 0, 1, m.add(y, m.mul(0.5, dh)));
      if (layer.headerWidthCorrection)
        m.write(layer.headerWidthCorrection, m.mul(2, m.sub(inset, pad)));
      if (layer.contentWidthDeltaSlot) m.write(layer.contentWidthDeltaSlot, m.sub(right, left));
      if (layer.alpha && p.bars)
        m.write(layer.alpha, m.mul(m.read(p.bars), source ? m.sub(1, progress) : progress));
      const sx = m.max(0.0001, m.div(w, Math.max(1, layer.width())));
      const gradient = (size: number, d: typeof top) =>
        size > 0
          ? m.select(
              active,
              m.clamp(m.div(m.clamp(m.add(size, d), 1, m.max(1, h)), size), 0.0001, 4),
              1,
            )
          : 1;
      const sy = gradient(layer.bottomHeight(), bottom);
      m.write(layer.topScrimMatrixSlot, sx, 0, x, 0, gradient(layer.topHeight(), top), y);
      m.write(
        layer.bottomScrimMatrixSlot,
        sx,
        0,
        x,
        0,
        sy,
        m.add(m.add(y, dh), m.mul(layer.bottomHeight(), m.sub(1, sy))),
      );
    }
    position(p, false);
    if (p.outgoing) position(p.outgoing, true);
    const dw = m.sub(w, p.width());
    const restY = Math.max(12, Math.min(40, p.height() * 0.1));
    m.write(
      p.spinner,
      1,
      0,
      m.add(x, m.mul(dw, 0.5)),
      0,
      1,
      m.add(y, m.sub(m.clamp(m.mul(h, 0.1), 12, 40), restY)),
    );
  });
}
