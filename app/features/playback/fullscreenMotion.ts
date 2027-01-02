import type { SlotHandle } from '@lim/ui-core';
import type { Scope } from '@lim/signals-runtime';
import { bindMotionMapping } from '../../native/motionMapping';
import type { StageSafeInsetsTuple } from '../../native/stageSurface';
import { tryTransitionInputs } from '../../native/transition';
import type { PlayerControlsFlightSlots } from './PlayerControls';

interface Flight extends PlayerControlsFlightSlots {
  origin: SlotHandle<'vec4'>;
  rect: SlotHandle<'vec4'>;
  radius: SlotHandle<'scalar'>;
  spinner: SlotHandle<'matrix'>;
  width: () => number;
  height: () => number;
  restingRadius: () => number;
  from: () => StageSafeInsetsTuple;
  to: () => StageSafeInsetsTuple;
  bottomBase: () => number;
  topHeight: () => number;
  bottomHeight: () => number;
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
    const dw = m.sub(w, p.width()),
      dh = m.sub(h, p.height());
    const from = p.from(),
      to = p.to();
    function delta(i: 0 | 1 | 2 | 3) {
      const base = i === 2 ? p.bottomBase() : 0;
      const end = Math.max(to[i], base);
      return m.sub(m.lerp(Math.max(from[i], base), end, progress), end);
    }
    const left = delta(3),
      right = delta(1),
      top = delta(0),
      bottom = delta(2);
    const start = m.add(x, left),
      end = m.sub(m.add(x, dw), right);
    const header = m.add(y, top),
      footer = m.sub(m.add(y, dh), bottom);
    m.write(p.rect, x, y, w, h);
    m.write(p.radius, m.select(active, m.read(fullscreenState, 1), p.restingRadius()));
    m.write(p.topStartShiftSlot, 1, 0, start, 0, 1, header);
    m.write(p.topEndShiftSlot, 1, 0, end, 0, 1, header);
    m.write(p.bottomStartShiftSlot, 1, 0, start, 0, 1, footer);
    m.write(p.bottomEndShiftSlot, 1, 0, end, 0, 1, footer);
    m.write(p.leftCenterShiftSlot, 1, 0, start, 0, 1, m.add(y, m.mul(0.5, dh)));
    const sx = m.max(0.0001, m.div(w, Math.max(1, p.width())));
    const gradient = (size: number, d: typeof top) =>
      size > 0
        ? m.select(
            active,
            m.clamp(m.div(m.clamp(m.add(size, d), 1, m.max(1, h)), size), 0.0001, 4),
            1,
          )
        : 1;
    const sy = gradient(p.bottomHeight(), bottom);
    m.write(p.topScrimMatrixSlot, sx, 0, x, 0, gradient(p.topHeight(), top), y);
    m.write(
      p.bottomScrimMatrixSlot,
      sx,
      0,
      x,
      0,
      sy,
      m.add(m.add(y, dh), m.mul(p.bottomHeight(), m.sub(1, sy))),
    );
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
    if (p.contentWidthDeltaSlot) m.write(p.contentWidthDeltaSlot, m.sub(end, start));
  });
}
