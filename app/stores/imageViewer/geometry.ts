import type { Vec2 } from '@lim/ui-core';
import type { GallerySlideSpec, GallerySurfaceSlots } from '../../native/gallerySurface';
import type { MotionMappingBuilder, MotionValue } from '../../native/motionMapping';

export type Rect = readonly [x: number, y: number, width: number, height: number];
export type Pose = readonly [zoom: number, panX: number, panY: number, slide: number];
export const FIT: Pose = [1, 0, 0, 0];
export const center = ([x, y, w, h]: Rect): Vec2 => [x + w / 2, y + h / 2];
const maxWidth = (stage: Rect) => Math.min(stage[2] * 0.94, 1088);

function intrinsic(slide: GallerySlideSpec | undefined): Vec2 {
  return slide && slide.width > 0 && slide.height > 0 ? [slide.width, slide.height] : [1, 1];
}

/** Discrete hit tests and layout changes use the same decoded size as the retained graph. */
export function fit(stage: Rect, slide: GallerySlideSpec | undefined, decoded: Vec2): Vec2 {
  const [w, h] = decoded[0] > 0 && decoded[1] > 0 ? decoded : intrinsic(slide);
  const scale = Math.min(maxWidth(stage) / w, stage[3] / h);
  return [w * scale, h * scale];
}

export function contains(stage: Rect, size: Vec2, pose: Pose, x: number, y: number): boolean {
  const [cx, cy] = center(stage);
  return (
    Math.abs(x - cx - pose[1] - pose[3]) <= (size[0] * pose[0]) / 2 &&
    Math.abs(y - cy - pose[2]) <= (size[1] * pose[0]) / 2
  );
}

function bounded(pan: number, size: number, zoom: number, available: number): number {
  const limit = Math.max(0, (size * zoom - available) / 2);
  if (limit === 0) return 0;
  return Math.max(-limit, Math.min(limit, pan));
}

export function resize(pose: Pose, before: Vec2, after: Vec2, stage: Rect): Pose {
  const [z, x, y] = pose;
  return [
    z,
    bounded((x * after[0]) / before[0], after[0], z, stage[2]),
    bounded((y * after[1]) / before[1], after[1], z, stage[3]),
    0,
  ];
}

export function zoomAt(pose: Pose, stage: Rect, size: Vec2, x: number, y: number): Pose {
  const [cx, cy] = center(stage);
  const zoom = pose[0] > 1.001 ? 1 : 2;
  const ratio = zoom / pose[0];
  return [
    zoom,
    bounded((pose[1] - x + cx) * ratio + x - cx, size[0], zoom, stage[2]),
    bounded((pose[2] - y + cy) * ratio + y - cy, size[1], zoom, stage[3]),
    0,
  ];
}

type Pair = readonly [MotionValue, MotionValue];
export type MappedPose = readonly [MotionValue, MotionValue, MotionValue, MotionValue];

export function mapSize(
  m: MotionMappingBuilder,
  slots: GallerySurfaceSlots,
  i: 0 | 1 | 2,
  stage: Rect,
  slide: GallerySlideSpec | undefined,
): Pair {
  const [iw, ih] = intrinsic(slide);
  const w = m.read(slots.sizeSlots[i]),
    h = m.read(slots.sizeSlots[i], 1);
  const valid = m.min(w, h);
  const width = m.select(valid, w, iw),
    height = m.select(valid, h, ih);
  const scale = m.min(m.div(maxWidth(stage), width), m.div(stage[3], height));
  return [m.mul(width, scale), m.mul(height, scale)];
}

export interface Crop {
  anchor: Rect;
  interrupted: { clip: Rect; alpha: number; open: boolean } | null;
}

/** Expand the crop independently of uniform pixel scale. Matrices map a unit texture. */
export function mapSlide(
  m: MotionMappingBuilder,
  slots: GallerySurfaceSlots,
  i: 0 | 1 | 2,
  stage: Rect,
  size: Pair,
  pose: MappedPose,
  crop: Crop | null,
): void {
  const [cx, cy] = center(stage);
  const [zoom, x, y, slide] = pose;
  const [bw, bh] = size;
  const shifted = m.add(cx + (i - 1) * stage[2], slide);
  const transform = slots.transformSlots[i];
  if (i !== 1) {
    m.write(transform, bw, 0, m.sub(shifted, m.mul(bw, 0.5)), 0, bh, m.sub(cy, m.mul(bh, 0.5)));
    return;
  }
  const w = m.mul(bw, zoom),
    h = m.mul(bh, zoom);
  const left = m.sub(m.add(shifted, x), m.mul(w, 0.5));
  const top = m.sub(m.add(cy, y), m.mul(h, 0.5));
  if (!crop) {
    m.write(slots.clipSlot, left, top, w, h);
    m.write(slots.radiusSlot, 0);
    m.write(transform, w, 0, left, 0, h, top);
    return;
  }
  const t = m.read(slots.alphaSlot);
  // A reverse flight may target a different thumbnail. Rebase the remaining
  // alpha interval on the crop that was actually shown, using the same clock.
  const { anchor, interrupted } = crop;
  const fraction = !interrupted
    ? t
    : interrupted.open
      ? m.div(m.sub(t, interrupted.alpha), 1 - interrupted.alpha)
      : m.div(t, interrupted.alpha);
  const edge = (i: 0 | 1 | 2 | 3, end: MotionValue) => {
    if (!interrupted) return m.lerp(anchor[i], end, t);
    return interrupted.open
      ? m.lerp(interrupted.clip[i], end, fraction)
      : m.lerp(anchor[i], interrupted.clip[i], fraction);
  };
  const l = edge(0, left),
    u = edge(1, top),
    cw = edge(2, w),
    ch = edge(3, h);
  m.write(slots.clipSlot, l, u, cw, ch);
  m.write(slots.radiusSlot, m.lerp(12, 0, t));
  const cover = m.max(m.div(cw, w), m.div(ch, h));
  const width = m.mul(w, cover),
    height = m.mul(h, cover);
  m.write(
    transform,
    width,
    0,
    m.add(l, m.mul(m.sub(cw, width), 0.5)),
    0,
    height,
    m.add(u, m.mul(m.sub(ch, height), 0.5)),
  );
}
