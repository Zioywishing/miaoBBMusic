import type { Vec2 } from '@lim/ui-core';
import type { GallerySurfaceBindSpec, GallerySurfaceSlots } from '../../native/gallerySurface';
import type { MotionMappingBuilder, MotionValue } from '../../native/motionMapping';
import { center, contains, type MappedPose, type Pose } from './geometry';

export type GestureKind = 'down' | 'drag' | 'up' | 'cancel';
export type GalleryGesture = (
  kind: GestureKind,
  x: number,
  y: number,
  span: number,
  contacts: number,
  timeMs: number,
  edge: boolean,
) => void;
interface Point {
  x: number;
  y: number;
}
interface Tap extends Point {
  time: number;
}
export interface Contact extends Point {
  span: number;
  pose: Pose;
  mode: 'waiting' | 'page' | 'ignore' | 'transform';
  canPage: boolean;
  backdrop: boolean;
  double: boolean;
}

const horizontal = (dx: number, dy: number) => Math.abs(dx) > 1.3 * Math.abs(dy);

export function beginContact(
  spec: GallerySurfaceBindSpec,
  size: Vec2,
  pose: Pose,
  x: number,
  y: number,
  span: number,
  multi: boolean,
  time: number,
  edge: boolean,
  previous: Tap | null,
): Contact {
  const width = spec.viewportWidth ?? spec.stageRect[2];
  const double =
    !!previous &&
    time >= previous.time &&
    time - previous.time < 300 &&
    Math.hypot(x - previous.x, y - previous.y) <= 100;
  return {
    x,
    y,
    span,
    pose,
    mode: multi ? 'transform' : 'waiting',
    canPage: !multi && !edge && x >= 28 && x <= width - 28 && pose[0] <= 1.001,
    backdrop: !contains(spec.stageRect, size, pose, x, y),
    double,
  };
}

export function lockAxis(contact: Contact, x: number, y: number): Contact {
  if (contact.mode !== 'waiting') return contact;
  return {
    ...contact,
    mode:
      contact.pose[0] > 1.001
        ? 'transform'
        : contact.canPage && horizontal(x - contact.x, y - contact.y)
          ? 'page'
          : 'ignore',
  };
}

export type Release = 'dismiss' | 'double' | 'tap' | 'settle' | 1 | -1;
export function release(
  contact: Contact,
  x: number,
  y: number,
  index: number,
  count: number,
): Release {
  const dx = x - contact.x,
    dy = y - contact.y;
  if (contact.mode === 'waiting' && Math.hypot(dx, dy) <= 6) {
    return contact.backdrop ? 'dismiss' : contact.double ? 'double' : 'tap';
  }
  if (contact.mode === 'page' && Math.abs(dx) >= 48 && horizontal(dx, dy)) {
    const delta = dx < 0 ? 1 : -1;
    if (index + delta >= 0 && index + delta < count) return delta;
  }
  return 'settle';
}

/** Contacts are rebased only when the pointer set changes. Moves update the input slot. */
export function mapGesture(
  m: MotionMappingBuilder,
  slots: GallerySurfaceSlots,
  spec: GallerySurfaceBindSpec,
  contact: Contact,
  size: readonly [MotionValue, MotionValue],
  settlingOffset: MotionValue,
): MappedPose {
  const [z, px, py, slide] = contact.pose;
  const x = m.read(slots.inputSlot),
    y = m.read(slots.inputSlot, 1);
  const stage = spec.stageRect;
  if (contact.mode === 'page') {
    const dx = m.sub(x, contact.x);
    const damp = m.select(
      dx,
      spec.index === 0 ? 0.18 : 1,
      spec.index + 1 >= spec.slides.length ? 0.18 : 1,
    );
    return [z, px, py, m.clamp(m.add(slide, m.mul(dx, damp)), -stage[2], stage[2])];
  }
  if (contact.mode !== 'transform') return contact.pose;
  const zoom =
    contact.span > 0 ? m.clamp(m.mul(z, m.div(m.read(slots.inputSlot, 2), contact.span)), 1, 4) : z;
  const ratio = m.div(zoom, z);
  const [cx, cy] = center(stage);
  function pan(origin: number, focal: MotionValue, length: MotionValue, available: number) {
    const limit = m.max(0, m.mul(m.sub(m.mul(length, zoom), available), 0.5));
    return m.clamp(m.add(m.mul(origin, ratio), focal), m.mul(-1, limit), limit);
  }
  return [
    zoom,
    pan(px + cx - contact.x, m.sub(x, cx), size[0], stage[2]),
    pan(py + cy - contact.y, m.sub(y, cy), size[1], stage[3]),
    settlingOffset,
  ];
}
