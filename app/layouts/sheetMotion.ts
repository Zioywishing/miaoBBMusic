import { engine, SlotKind, skia, type SlotHandle } from '@lim/ui-core';
import { createSlot, signal, type Scope } from '@lim/signals-runtime';
import { bindMotionMapping, type MotionValue } from '../native/motionMapping';
import { remaining } from './coverMotion';
import type { MeasuredBox } from '../native/layoutMeasure';

export function sheetSize(width: number, height: number) {
  const mobile = width <= 600;
  return {
    mobile,
    width: mobile ? width : Math.min(width * 0.9, 416),
    height: mobile ? height * 0.82 : height,
  };
}

export interface SheetMotionMeta {
  readonly hasEnter: boolean;
  readonly enterGallery: boolean;
  readonly hasLeave: boolean;
  readonly leaveGallery: boolean;
  readonly viewerAnchored: boolean;
  readonly width: number;
  readonly height: number;
}

interface Pose {
  start: number;
  scale: number;
  x: number;
  y: number;
  alpha: number;
}
interface SheetKeys {
  enter?: string | undefined;
  leave?: string | undefined;
}

export function sheetMotion(scope: Scope, input: SlotHandle<'scalar'>) {
  const enterMatrix = createSlot(scope, SlotKind.Matrix, skia().Matrix.identity());
  const leaveMatrix = createSlot(scope, SlotKind.Matrix, skia().Matrix.identity());
  const enterOpacity = createSlot(scope, SlotKind.Scalar, 1);
  const leaveOpacity = createSlot(scope, SlotKind.Scalar, 1);
  const meta = signal<SheetMotionMeta>({
    hasEnter: false,
    hasLeave: false,
    enterGallery: false,
    leaveGallery: false,
    viewerAnchored: false,
    width: 0,
    height: 0,
  });
  const reduced = signal(false);
  const measured = signal<MeasuredBox | null>(null);
  let keys: SheetKeys = {};
  const origins = signal<{ enter?: Pose | undefined; leave?: Pose | undefined }>({});
  function capture(enter: boolean, start: number): Pose {
    const eng = engine();
    const [scale, , x, , , y] = eng.getSlot(enter ? enterMatrix.handle : leaveMatrix.handle);
    return {
      start,
      scale,
      x,
      y,
      alpha: eng.getSlot(enter ? enterOpacity.handle : leaveOpacity.handle),
    };
  }
  // A layout invalidation can change both the length and axis of travel.
  // Only read presentation slots on that boundary, before publishing the new layout.
  function relocate() {
    const t = engine().getSlot(input);
    if (t <= 0 || t >= 1 || reduced()) return;
    const { hasEnter, hasLeave } = meta();
    const start = t;
    origins({
      enter: hasEnter ? capture(true, start) : undefined,
      leave: hasLeave ? capture(false, start) : undefined,
    });
  }
  bindMotionMapping(scope, (m) => {
    const { width, height, hasEnter, hasLeave, enterGallery, leaveGallery, viewerAnchored } =
      meta();
    const panel = sheetSize(width, height);
    const size = measured() ?? panel;
    const p = reduced() ? 1 : m.curve(m.read(input), 'ease');
    function layer(enter: boolean, active: boolean, gallery: boolean) {
      const run = active && !(gallery && viewerAnchored);
      const origin = run && !reduced() ? (enter ? origins().enter : origins().leave) : undefined;
      const q = origin ? remaining(m, p, m.curve(origin.start, 'ease')) : p;
      const target = run && !enter ? 0 : 1;
      const interpolate = (from: number | undefined, on: number, off: number): MotionValue =>
        m.lerp(from ?? (run && enter ? off : on), target ? on : off, q);
      const a = interpolate(origin?.alpha, 1, 0);
      const scale = interpolate(origin?.scale, 1, gallery ? 0.96 : 1);
      const tx = interpolate(origin?.x, 0, gallery ? width * 0.02 : panel.mobile ? 0 : size.width);
      const ty = interpolate(
        origin?.y,
        0,
        gallery ? height * 0.02 : panel.mobile ? size.height : 0,
      );
      m.write(enter ? enterMatrix.handle : leaveMatrix.handle, scale, 0, tx, 0, scale, ty);
      m.write(enter ? enterOpacity.handle : leaveOpacity.handle, a);
    }
    layer(true, hasEnter, enterGallery);
    layer(false, hasLeave, leaveGallery);
  });
  return {
    enterMatrix,
    leaveMatrix,
    enterOpacity,
    leaveOpacity,
    meta,
    measure({ width, height }: MeasuredBox) {
      const prev = measured();
      if (prev?.width !== width || prev.height !== height) {
        relocate();
        measured({ width, height });
      }
    },
    update(next: SheetMotionMeta, snap: boolean, nextKeys: SheetKeys = {}) {
      const prev = meta();
      const old = origins();
      if (snap || (!next.hasEnter && !next.hasLeave)) {
        if (old.enter || old.leave) origins({});
      } else if (nextKeys.enter !== keys.enter || nextKeys.leave !== keys.leave) {
        // A nested pop can reverse the same panel while another row remains static.
        origins({
          enter:
            nextKeys.enter && nextKeys.enter === keys.leave
              ? capture(false, 0)
              : nextKeys.enter === keys.enter
                ? old.enter
                : undefined,
          leave:
            nextKeys.leave && nextKeys.leave === keys.enter
              ? capture(true, 0)
              : nextKeys.leave === keys.leave
                ? old.leave
                : undefined,
        });
      } else if (next.width !== prev.width || next.height !== prev.height) relocate();
      keys = nextKeys;
      if (
        next.width !== prev.width ||
        next.height !== prev.height ||
        (!next.hasEnter && !next.hasLeave)
      )
        measured(null);
      if ((Object.keys(prev) as (keyof SheetMotionMeta)[]).some((k) => prev[k] !== next[k]))
        meta(next);
      reduced(snap);
    },
  };
}
