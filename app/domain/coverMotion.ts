import type { MotionMappingBuilder as Builder, MotionValue as V } from '../native/motionMapping';
import { COVER_STOPS, DURATION } from '../theme/motion';
import type { CoverTransitionOverlaySlots } from '../layouts/CoverTransitionOverlay';
type Kind = 'none' | 'page' | 'cover-in' | 'cover-out' | 'fullscreen-in' | 'fullscreen-out';
export interface Transition {
  kind: Kind | 'cover-fallback';
  elapsedMs: number;
  /** Optional forced page layering for older callers. Stack pops omit this. */
  back?: boolean;
  key?: string;
  from?: Rect | null;
  to?: Rect | null;
  image?: readonly [number, number] | null;
  /** Same media is docked and actually playing at the corresponding end. */
  fromLive?: boolean;
  toLive?: boolean;
  fromRadius?: number;
  toRadius?: number;
  /** Only the moving thumbnail carries active press/hover feedback. */
  fromScale?: number;
  resume?: CoverResume | null;
  startImageSize?: readonly [number, number] | null;
  coverImageSize?: readonly [number, number] | null;
  cardSize?: readonly [number, number] | null;
  rasterDpr?: number;
  stageAspect?: string;
  stageMirror?: boolean;
  stagePoster?: boolean;
}

export type Rect = readonly [number, number, number, number];
type Size = readonly [number, number];
export type Box = readonly [V, V, V, V];
export const EMPTY_RECT: Rect = [0, 0, 0, 0];

export interface CoverResume {
  readonly rect: Rect | null;
  readonly image: Rect | null;
  readonly clip?: Rect | null;
  readonly radius: number;
  readonly alpha: number;
  readonly decorAlpha: number;
  readonly decorScale: number;
  readonly back: boolean;
  readonly incomingAlpha: number;
  readonly outgoingAlpha: number;
  readonly incomingFrameAlpha: number;
  readonly outgoingFrameAlpha: number;
  readonly startAlpha?: number;
  readonly coverAlpha?: number;
  readonly liveHandedOff?: boolean;
}

export function lerpBox(m: Builder, a: Rect, b: Rect, p: V): Box {
  return [
    m.lerp(a[0], b[0], p),
    m.lerp(a[1], b[1], p),
    m.lerp(a[2], b[2], p),
    m.lerp(a[3], b[3], p),
  ];
}

function fit([x, y, w, h]: Rect, [iw, ih]: Size, cover: boolean): Rect {
  const s = (cover ? Math.max : Math.min)(w / iw, h / ih);
  return [x + (w - iw * s) / 2, y + (h - ih * s) / 2, iw * s, ih * s];
}

function stageBox(m: Builder, [x, y, w, h]: Box, size: Size, aspect: string, mirror: boolean): Box {
  const [iw, ih] = aspect === '16:9' ? [16, 9] : aspect === '4:3' ? [4, 3] : size;
  const sx = m.div(w, iw),
    sy = m.div(h, ih);
  const scale = aspect === 'fill' ? m.max(sx, sy) : m.min(sx, sy);
  const width = m.mul(iw, scale),
    height = m.mul(ih, scale);
  const left = m.add(x, m.mul(0.5, m.sub(w, width)));
  return [
    mirror ? m.add(left, width) : left,
    m.add(y, m.mul(0.5, m.sub(h, height))),
    mirror ? m.mul(-1, width) : width,
    height,
  ];
}

// Evaluate both ends with the same native curve. Mixing a JS double with a
// native float here can move a decreasing 1/64dp coordinate by a whole step.
export function remaining(m: Builder, p: V, start: V): V {
  if (typeof start === 'number')
    return start >= 1 ? 1 : start <= 0 ? p : m.clamp(m.div(m.sub(p, start), 1 - start), 0, 1);
  const span = m.sub(1, start);
  return m.select(span, m.clamp(m.div(m.sub(p, start), m.select(span, span, 1)), 0, 1), 1);
}

function validSize(size: Transition['startImageSize']): size is Size {
  return !!size && size.length === 2 && size.every((v) => Number.isFinite(v) && v > 0);
}

export function hasCoverTexture(request: Transition): boolean {
  return validSize(request.startImageSize) || validSize(request.coverImageSize);
}

export interface CoverRebase {
  readonly u: number;
  readonly geometry: CoverResume;
}

export function coverMotion(
  m: Builder,
  slots: CoverTransitionOverlaySlots,
  request: Transition,
  u: V,
  clip: Rect,
  back: boolean,
  fromLive: boolean,
  toLive: boolean,
  rebase?: CoverRebase,
) {
  const entering = request.kind === 'cover-in';
  const { fromScale = 1, fromRadius = 0, toRadius = 0, resume } = request;
  const [x, y, w, h] = request.from!;
  const start: Rect = [
    x + (w * (1 - fromScale)) / 2,
    y + (h * (1 - fromScale)) / 2,
    w * fromScale,
    h * fromScale,
  ];
  const end = request.to!;
  const previous = rebase?.geometry ?? resume;
  const q = remaining(m, u, rebase?.u ?? 0);
  const path = m.select(m.sub(1, q), m.stops(q, COVER_STOPS), 1);
  const rect = lerpBox(m, previous?.rect ?? start, end, path);
  const image = lerpBox(
    m,
    previous?.image ?? fit(start, request.image!, entering),
    fit(end, request.image!, !entering),
    path,
  );
  const crop = previous?.clip ? lerpBox(m, previous.clip, clip, path) : clip;
  const radius = m.lerp(previous?.radius ?? fromRadius * fromScale, toRadius, path);
  const ease = m.curve(u, 'ease');
  const weights: Box = [
    m.lerp(resume?.outgoingAlpha ?? Number(back), 1, ease),
    m.lerp(resume?.incomingAlpha ?? 1, 0, ease),
    m.lerp(resume?.outgoingFrameAlpha ?? Number(back), 1, m.min(1, m.div(ease, 0.65))),
    back ? m.lerp(resume?.incomingFrameAlpha ?? 1, 0, ease) : 1,
  ];
  const micro = DURATION.micro / DURATION.spatial;
  const release = m.curve(m.div(u, micro), 'smooth');
  const restore = m.curve(m.div(m.sub(u, 1 - micro), micro), 'smooth');
  const decorAlpha = entering
    ? m.lerp(resume?.decorAlpha ?? 1, 0, release)
    : m.lerp(resume?.decorAlpha ?? 0, 1, restore);
  const decorScale = m.lerp(resume?.decorScale ?? fromScale, 1, release);
  // A decoder frame can arrive mid-flight. Only geometry rebases on layout
  // changes. Texture availability never restarts the original alpha clock.
  const fade = m.curve(u, 'cover');
  const initialAlpha = resume?.alpha ?? (fromLive ? 0 : 1);
  const arrive = m.lerp(initialAlpha, 1, m.min(1, m.div(fade, 0.3)));
  // Keep artwork opaque while only a poster is available. Hand it over
  // during the final micro transition, or follow the decoder's original clock.
  const alpha =
    request.stagePoster && entering
      ? m.mul(arrive, m.sub(1, restore))
      : toLive
        ? m.min(arrive, m.div(m.sub(1, fade), 0.3))
        : arrive;
  m.write(slots.clipRectSlot, ...crop);
  m.write(slots.frameRectSlot, ...rect);
  m.write(slots.frameRadiusSlot, radius);
  m.write(slots.decorAlphaSlot, decorAlpha);
  const [fx, fy, fw, fh] = rect;
  const [cw, ch] = request.cardSize ?? (entering ? [w, h] : [end[2], end[3]]);
  if (cw > 0 && ch > 0) {
    const scale = m.min(m.div(fw, cw), m.div(fh, ch));
    m.write(
      slots.decorMatrixSlot,
      scale,
      0,
      m.add(fx, m.mul(0.5, m.sub(fw, m.mul(cw, scale)))),
      0,
      scale,
      m.add(fy, m.mul(0.5, m.sub(fh, m.mul(ch, scale)))),
    );
  } else m.write(slots.decorMatrixSlot, decorScale, 0, fx, 0, decorScale, fy);

  // The lower layer remains opaque through a crossfade. A reversal retains
  // the physical texture order, including the mirrored live stage beneath artwork.
  const size = request.startImageSize;
  const hasStart = validSize(size);
  const live = hasStart && (resume?.liveHandedOff || (entering && toLive));
  const stage = hasStart
    ? stageBox(
        m,
        rect,
        size,
        live ? (request.stageAspect ?? 'fit') : 'fill',
        Boolean(live && request.stageMirror),
      )
    : EMPTY_RECT;
  // A cropped framebuffer has an integral physical extent. Preserve its
  // one-to-one texel grid at takeoff, including fractional layout heights.
  const raster = request.rasterDpr;
  const top: Box = live
    ? image
    : !entering && hasStart && raster && w && h
      ? [fx, fy, m.mul(fw, size[0] / raster / w), m.mul(fh, size[1] / raster / h)]
      : stage;
  const bottom = live ? stage : image;
  const topAlpha = live
    ? entering
      ? alpha
      : m.lerp(resume?.startAlpha ?? initialAlpha, 1, release)
    : hasStart
      ? m.lerp(resume?.startAlpha ?? Number(!entering), 0, release)
      : 0;
  // Bring the stage in behind the opaque artwork before it starts to fade.
  // This prevents its antialiased contain edge from double-painting the card rim.
  const bottomAlpha = live
    ? entering
      ? m.lerp(resume?.coverAlpha ?? 0, 1, m.min(1, m.div(fade, 0.3)))
      : m.select(m.sub(1, release), resume?.coverAlpha ?? 1, 0)
    : m.lerp(resume?.coverAlpha ?? 1, 1, release);
  m.write(slots.startMatrixSlot, top[2], 0, top[0], 0, top[3], top[1]);
  m.write(slots.coverMatrixSlot, bottom[2], 0, bottom[0], 0, bottom[3], bottom[1]);
  m.write(slots.startAlphaSlot, topAlpha);
  m.write(slots.coverAlphaSlot, bottomAlpha);
  const textured = hasCoverTexture(request);
  m.write(slots.frameAlphaSlot, textured ? (live || !entering ? 1 : alpha) : 0);
  m.write(slots.placeholderAlphaSlot, textured ? 0 : m.curve(m.mul(4, m.sub(1, u)), 'smooth'));
  return {
    rect,
    image,
    clip: crop,
    weights,
    detail: [radius, alpha, decorAlpha, decorScale] as Box,
  };
}

export function resetCover(m: Builder, slots: CoverTransitionOverlaySlots) {
  m.write(slots.clipRectSlot, ...EMPTY_RECT);
  m.write(slots.frameRectSlot, ...EMPTY_RECT);
  for (const slot of [
    slots.frameAlphaSlot,
    slots.placeholderAlphaSlot,
    slots.frameRadiusSlot,
    slots.startAlphaSlot,
    slots.coverAlphaSlot,
    slots.decorAlphaSlot,
  ])
    m.write(slot, 0);
  for (const slot of [slots.startMatrixSlot, slots.coverMatrixSlot, slots.decorMatrixSlot])
    m.write(slot, 1, 0, 0, 0, 1, 0);
}
