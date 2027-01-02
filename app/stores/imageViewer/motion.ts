import { engine, SlotKind, type Vec2 } from '@lim/ui-core';
import { batch, createSlot, signal, untrack, type Scope } from '@lim/signals-runtime';
import type { GallerySurfaceBindSpec, GallerySurfaceSlots } from '../../native/gallerySurface';
import { createScalarTweenController, createVec4TweenController } from '../../native/motion';
import { bindMotionMapping } from '../../native/motionMapping';
import { DURATION } from '../../theme/motion';
import {
  FIT,
  fit,
  mapSize,
  mapSlide,
  resize,
  zoomAt,
  type Crop,
  type Pose,
  type Rect,
} from './geometry';
import {
  beginContact,
  lockAxis,
  mapGesture,
  release,
  type Contact,
  type GalleryGesture,
} from './gestures';

export interface Flight {
  open: boolean;
  anchor: Rect | null;
  animate: boolean;
}
export interface Display {
  spec: GallerySurfaceBindSpec | null;
  pose: Pose;
  alpha: number;
  clip: Rect;
}

export interface ViewerMotion {
  transition(flight: Flight): void;
  gesture: GalleryGesture;
  display(): Display;
  layout(spec: GallerySurfaceBindSpec): void;
}

export function createViewerMotion(
  scope: Scope,
  slots: GallerySurfaceSlots,
  initial: Flight,
  previous: Display | null,
  step: (delta: -1 | 1) => void,
  close: () => void,
): ViewerMotion {
  const rest = createSlot(scope, SlotKind.Vec4, previous?.pose ?? FIT);
  const settle = createVec4TweenController(scope, rest.handle, {
    initial: previous?.pose ?? FIT,
    curve: 'ease',
    durationSecs: DURATION.standard / 1000,
  });
  const phase = createScalarTweenController(scope, slots.alphaSlot, {
    initial: previous?.alpha ?? (initial.open && initial.anchor && initial.animate ? 0 : 1),
    curve: 'cover',
    durationSecs: DURATION.spatial / 1000,
  });
  const layout = signal<GallerySurfaceBindSpec | null>(null);
  const crop = signal<Crop | null>(null);
  const contact = signal<Contact | null>(null);
  let tap: { x: number; y: number; time: number } | null = null;
  let flight = initial;
  let targetPose: Pose = previous?.pose ?? FIT;
  function setPose(next: Pose, from?: Pose, reduced = false) {
    targetPose = next;
    if (!from || reduced) settle.snap(next);
    else settle.start(next, { from });
  }
  const pose = (): Pose => engine().getSlot(slots.poseSlot);
  const alpha = () => engine().getSlot(slots.alphaSlot);
  const clip = (): Rect => engine().getSlot(slots.clipSlot);
  const decoded = (): Vec2 => engine().getSlot(slots.sizeSlots[1]);
  const size = (spec: GallerySurfaceBindSpec) =>
    fit(spec.stageRect, spec.slides[spec.index], decoded());

  bindMotionMapping(scope, (m) => {
    const spec = layout();
    if (!spec) {
      m.write(slots.poseSlot, ...(previous?.pose ?? FIT));
      return;
    }
    const { stageRect: stage, slides, index } = spec;
    const base = mapSize(m, slots, 1, stage, slides[index]);
    const drag = contact();
    const offset = m.read(rest.handle, 3);
    const current = drag
      ? mapGesture(m, slots, spec, drag, base, offset)
      : ([m.read(rest.handle), m.read(rest.handle, 1), m.read(rest.handle, 2), offset] as const);
    m.write(slots.poseSlot, ...current);
    mapSlide(m, slots, 1, stage, base, current, crop());
    for (const i of [0, 2] as const) {
      mapSlide(
        m,
        slots,
        i,
        stage,
        mapSize(m, slots, i, stage, slides[index + i - 1]),
        current,
        null,
      );
    }
  });

  function transition(next: Flight, initialDisplay?: Display | null) {
    flight = next;
    tap = null;
    const target = next.open || !next.anchor ? 1 : 0;
    const from = alpha();
    const snap = !next.animate || !next.anchor || untrack(layout)?.reduced || target === from;
    if (untrack(contact)) {
      const current = pose();
      setPose([current[0], current[1], current[2], 0], current, snap);
      contact(null);
    }
    const interrupted =
      !snap && from > 0 && from < 1
        ? {
            clip: initialDisplay?.clip ?? clip(),
            alpha: from,
            open: next.open,
          }
        : null;
    crop(next.anchor ? { anchor: next.anchor, interrupted } : null);
    if (snap) phase.snap(target);
    else phase.start(target, { from });
  }

  function setLayout(spec: GallerySurfaceBindSpec) {
    const last = untrack(layout);
    const prior = last ?? previous?.spec;
    const current = last ? pose() : (previous?.pose ?? FIT);
    const changed =
      prior && prior.stageRect.some((value, i) => Math.abs(spec.stageRect[i]! - value) > 0.001);
    batch(() => {
      if (prior && (prior.index !== spec.index || changed)) {
        tap = null;
        contact(null);
        if (prior.index !== spec.index) {
          const delta = spec.index - prior.index;
          const offset =
            !changed && Math.abs(delta) === 1 ? current[3] + delta * spec.stageRect[2] : 0;
          setPose(FIT, [1, 0, 0, offset], spec.reduced || offset === 0);
        } else {
          setPose(resize(current, size(prior), size(spec), spec.stageRect));
        }
      } else if (!last && previous && current[3] !== 0) {
        setPose([current[0], current[1], current[2], 0], current, spec.reduced);
      }
      layout(spec);
      if (!last) transition(flight, previous);
      else if (spec.reduced && !last.reduced) {
        phase.snap(flight.open || !flight.anchor ? 1 : 0);
        if (!untrack(contact)) settle.snap(targetPose);
      }
    });
  }

  const gesture: GalleryGesture = (kind, x, y, span, contacts, time, edge) => {
    const spec = untrack(layout);
    if (!spec || !flight.open) return;
    const drag = untrack(contact);
    const current = pose();
    if (kind === 'down' || (kind === 'up' && contacts > 0)) {
      const multi = contacts > 1 || kind === 'up';
      if (multi && current[3] !== 0)
        setPose([current[0], current[1], current[2], 0], current, spec.reduced);
      else setPose(current);
      engine().setSlot(slots.inputSlot, [x, y, span, 0]);
      contact(beginContact(spec, size(spec), current, x, y, span, multi, time, edge, tap));
      tap = null;
      return;
    }
    if (kind === 'drag') {
      if (drag) {
        engine().setSlot(slots.inputSlot, [x, y, span, 0]);
        contact(lockAxis(drag, x, y));
      }
      return;
    }
    if (kind === 'up' && !drag) return;
    const result =
      kind === 'up' && drag ? release(drag, x, y, spec.index, spec.slides.length) : 'settle';
    tap = result === 'tap' && drag ? { x: drag.x, y: drag.y, time } : null;
    const destination: Pose =
      result === 'double'
        ? zoomAt(current, spec.stageRect, size(spec), x, y)
        : [current[0], current[1], current[2], 0];
    if (typeof result === 'number') {
      // Keep this exact offset until the host authorizes the replacement route.
      setPose(current);
      contact(null);
      step(result);
      return;
    }
    setPose(destination, current, spec.reduced);
    contact(null);
    if (result === 'dismiss') close();
  };
  return {
    transition,
    gesture,
    layout: setLayout,
    display: () => ({ spec: untrack(layout), pose: pose(), alpha: alpha(), clip: clip() }),
  };
}
