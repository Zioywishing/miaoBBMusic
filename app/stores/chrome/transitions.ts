import { engine, skia, SlotKind, type SlotHandle } from '@lim/ui-core';
import { computed, createSlot, signal, untrack, type Scope } from '@lim/signals-runtime';
import type { PageInput } from '../../contracts/sections';
import type { Transition } from '../../domain/coverMotion';
type ShellState = PageInput & { transition?: Transition | null; compositeCover?: boolean };
import {
  coverMotion,
  EMPTY_RECT,
  lerpBox,
  remaining,
  resetCover,
  type Box,
  type CoverRebase,
  type Rect,
} from '../../domain/coverMotion';
import type { CoverTransitionOverlaySlots } from '../../layouts/CoverTransitionOverlay';
import { bindMotionMapping, type MotionValue } from '../../native/motionMapping';
import { DURATION, PAGE_MOTION } from '../../theme/motion';

export interface TransitionInputs {
  readonly page: SlotHandle<'scalar'>;
  readonly fullscreenRect: SlotHandle<'vec4'>;
  readonly fullscreenState: SlotHandle<'vec4'>;
}

interface Origin {
  top: number;
  back: boolean;
  player: boolean;
  direction: number;
}
interface Declaration {
  kind: Exclude<Transition['kind'], 'cover-fallback'>;
  back: boolean;
  fromLive: boolean;
  toLive: boolean;
}
const still: Declaration = { kind: 'none', back: false, fromLive: false, toLive: false };
interface Run {
  declaration: Declaration;
  direction: number;
  clip: Rect;
  request: Transition;
  composite: boolean;
  rebase?: CoverRebase;
  fullscreenStart?: number;
}

function visible(box: Rect | null | undefined, w: number, h: number, top: number) {
  return (
    !!box &&
    box.length === 4 &&
    box.every(Number.isFinite) &&
    box[2] > 0 &&
    box[3] > 0 &&
    box[0] < w &&
    box[1] < h &&
    box[0] + box[2] > 0 &&
    box[1] + box[3] > top
  );
}
function sameBox(a: readonly number[] | null | undefined, b: readonly number[] | null | undefined) {
  return a === b || (!!a && !!b && a.every((v, i) => v === b[i]));
}

function resolve(state: ShellState, origin: Origin | undefined): Run | null {
  const { w, h, top, transition: r } = state;
  if (!r || r.kind === 'none' || state.reduced) return null;
  const full = r.kind === 'fullscreen-in' || r.kind === 'fullscreen-out';
  if (!full && (state.fullscreen || (r.kind === 'page' && !origin))) return null;
  const sourceTop = origin?.top ?? top;
  const geometry =
    visible(r.from, w, h, full ? 0 : sourceTop) && visible(r.to, w, h, full ? 0 : top);
  if (full && !geometry) return null;
  const cover =
    (r.kind === 'cover-in' || r.kind === 'cover-out') &&
    geometry &&
    r.image?.length === 2 &&
    r.image.every((v) => Number.isFinite(v) && v > 0);
  if (!full && !cover && r.elapsedMs >= DURATION.standard) return null;
  const back = full
    ? r.kind === 'fullscreen-out'
    : cover && r.resume
      ? !r.resume.back
      : r.kind === 'page' && r.back !== undefined
        ? r.back
        : (origin?.back ?? r.back ?? r.kind === 'cover-out');
  const clipTop = full ? 0 : Math.max(0, Math.min(sourceTop, top));
  return {
    declaration: {
      kind: full || cover ? (r.kind as Declaration['kind']) : 'page',
      back,
      fromLive:
        !!cover &&
        !!(
          r.fromLive ||
          origin?.player ||
          (!origin && r.kind === 'cover-out' && state.route === 'player')
        ),
      toLive: !!cover && !!(r.toLive || (state.route === 'player' && r.kind === 'cover-in')),
    },
    request: r,
    direction: back ? -1 : (origin?.direction ?? 1),
    clip: [0, clipTop, w, h - clipTop],
    composite: Boolean(cover && state.compositeCover),
  };
}

function allocate(scope: Scope) {
  const scalar = (x: number) => createSlot(scope, SlotKind.Scalar, x).handle;
  const matrix = () => createSlot(scope, SlotKind.Matrix, skia().Matrix.identity()).handle;
  const box = () => createSlot(scope, SlotKind.Vec4, EMPTY_RECT).handle;
  return {
    pageTransitionSlots: {
      incomingFrameOpacity: scalar(1),
      incomingOpacity: scalar(1),
      incomingTranslation: matrix(),
      outgoingFrameOpacity: scalar(1),
      outgoingOpacity: scalar(0),
      outgoingTranslation: matrix(),
    },
    motionSlots: {
      rect: box(),
      image: box(),
      clip: box(),
      weights: box(),
      detail: box(),
      composite: createSlot(scope, SlotKind.Vec2, [0, 0]).handle,
    },
  };
}

export function createTransitions() {
  const current = signal<Run | null>(null);
  const animation = computed(() => current()?.declaration ?? still);
  let snapshot: (() => CoverRebase) | undefined;
  let origin: Origin | undefined;
  let elapsed: (() => number) | undefined;
  let displayedProgress: (() => number) | undefined;

  function update(state: ShellState, changed?: Origin) {
    const old = untrack(current);
    if (changed) origin = changed;
    const next = resolve(state, origin);
    if (!next) {
      // A destination measurement can temporarily omit both anchors.
      if (!(
        state.transition?.kind === 'none' &&
        (changed || old?.declaration.kind.startsWith('cover-'))
      ))
        origin = undefined;
      current(null);
      return;
    }
    const reverseFullscreen =
      old &&
      !changed &&
      old.declaration.kind.startsWith('fullscreen-') &&
      next.declaration.kind.startsWith('fullscreen-') &&
      old.declaration.back !== next.declaration.back;
    if (reverseFullscreen && snapshot && displayedProgress) {
      const pose = snapshot();
      if (next.request.elapsedMs === 0 || sameBox(next.request.from, pose.geometry.rect)) {
        next.rebase = { u: 0, geometry: pose.geometry };
        next.fullscreenStart = 1 - displayedProgress();
      }
    }
    if (
      old &&
      !changed &&
      old.declaration.kind === next.declaration.kind &&
      old.request.key === next.request.key
    ) {
      if (old.fullscreenStart !== undefined) next.fullscreenStart = old.fullscreenStart;
      const a = old.request,
        b = next.request;
      const moved =
        !sameBox(a.to, b.to) ||
        !sameBox(a.from, b.from) ||
        !sameBox(old.clip, next.clip) ||
        a.toRadius !== b.toRadius ||
        !sameBox(a.image, b.image);
      const liveChanged =
        old.declaration.toLive !== next.declaration.toLive ||
        old.declaration.fromLive !== next.declaration.fromLive;
      if (
        !moved &&
        !liveChanged &&
        old.composite === next.composite &&
        old.declaration.back === next.declaration.back &&
        sameBox(a.startImageSize, b.startImageSize) &&
        sameBox(a.coverImageSize, b.coverImageSize) &&
        sameBox(a.cardSize, b.cardSize) &&
        a.stagePoster === b.stagePoster &&
        a.stageMirror === b.stageMirror &&
        a.stageAspect === b.stageAspect &&
        a.fromScale === b.fromScale &&
        a.fromRadius === b.fromRadius &&
        !!a.resume === !!b.resume
      )
        return;
      if (moved && snapshot && next.declaration.kind !== 'page') next.rebase = snapshot();
      else if (old.rebase) next.rebase = old.rebase;
    }
    current(next);
  }

  function bindTransitions(
    scope: Scope,
    inputs: TransitionInputs,
    overlay: CoverTransitionOverlaySlots,
  ) {
    const slots = allocate(scope);
    const { motionSlots: out, pageTransitionSlots: page } = slots;
    displayedProgress = () => engine().getSlot(inputs.fullscreenState)[0];
    elapsed = () => engine().getSlot(inputs.page) * DURATION.spatial;
    snapshot = () => {
      const eng = engine();
      const [radius, alpha, decorAlpha, decorScale] = eng.getSlot(out.detail);
      const [incomingAlpha, outgoingAlpha, incomingFrameAlpha, outgoingFrameAlpha] = eng.getSlot(
        out.weights,
      );
      return {
        u: eng.getSlot(inputs.page),
        geometry: {
          back: untrack(animation).back,
          rect: eng.getSlot(out.rect),
          image: eng.getSlot(out.image),
          clip: eng.getSlot(out.clip),
          radius,
          alpha,
          decorAlpha,
          decorScale,
          incomingAlpha,
          outgoingAlpha,
          incomingFrameAlpha,
          outgoingFrameAlpha,
          startAlpha: eng.getSlot(overlay.startAlphaSlot),
          coverAlpha: eng.getSlot(overlay.coverAlphaSlot),
        },
      };
    };
    scope.onCleanup(() => {
      snapshot = undefined;
      elapsed = undefined;
      displayedProgress = undefined;
    });
    bindMotionMapping(scope, (m) => {
      const run = current();
      const { kind, back, fromLive, toLive } = run?.declaration ?? still;
      const u = m.clamp(m.read(inputs.page), 0, 1);
      const p = m.curve(u, 'ease');
      let rect: Box = EMPTY_RECT,
        image: Box = EMPTY_RECT,
        clip: Box = EMPTY_RECT;
      let detail: Box = [0, 0, 0, 1],
        weights: Box = [1, 0, 1, 0];
      let incomingDx: MotionValue = 0,
        outgoingDx: MotionValue = 0;
      let fullState: Box = EMPTY_RECT;
      let reading: MotionValue = 1;
      if (run && (kind === 'cover-in' || kind === 'cover-out')) {
        ({ rect, image, clip, weights, detail } = coverMotion(
          m,
          overlay,
          run.request,
          u,
          run.clip,
          back,
          fromLive,
          toLive,
          run.rebase,
        ));
      } else {
        resetCover(m, overlay);
        if (run && (kind === 'fullscreen-in' || kind === 'fullscreen-out')) {
          const { request: r, rebase } = run;
          const q = rebase ? remaining(m, p, m.curve(rebase.u, 'ease')) : p;
          const progress = m.lerp(run.fullscreenStart ?? 0, 1, p);
          const from = rebase?.geometry.rect ?? r.from!;
          const target = r.to!;
          const unit = (v: MotionValue) =>
            m.select(q, m.select(m.sub(1, q), m.div(m.trunc(m.mul(v, 64)), 64), v), v);
          const [x, y, w, h] = lerpBox(m, from, target, q);
          rect = [unit(x), unit(y), unit(w), unit(h)];
          const radius = m.lerp(rebase?.geometry.radius ?? r.fromRadius ?? 0, r.toRadius ?? 0, q);
          fullState = [progress, radius, 1, Number(!back)];
          reading = back ? progress : m.sub(1, progress);
          detail = [radius, 1, 0, 1];
          clip = rebase?.geometry.clip ? lerpBox(m, rebase.geometry.clip, run.clip, q) : run.clip;
        } else if (run && kind === 'page') {
          const exit = m.sub(1, p);
          incomingDx = m.mul(run.direction * PAGE_MOTION.distance, exit);
          outgoingDx = m.mul(-run.direction * PAGE_MOTION.exitDistance, p);
          weights = [p, exit, back ? 1 : p, back ? exit : 1];
        }
      }
      m.write(inputs.fullscreenState, ...fullState);
      m.write(inputs.fullscreenRect, ...(kind.startsWith('fullscreen-') ? rect : EMPTY_RECT));
      m.write(overlay.readingAlphaSlot, reading);
      m.write(out.rect, ...rect);
      m.write(out.image, ...image);
      m.write(out.clip, ...clip);
      m.write(out.detail, ...detail);
      m.write(out.weights, ...weights);
      const [a, b, frameA, frameB] = weights;
      // Flatten the nested foreground/background groups for cached opaque pages.
      const old = m.mul(b, back ? frameB : m.sub(1, frameA));
      const target = m.mul(a, back ? m.sub(1, frameB) : frameA);
      const rest = m.sub(1, old);
      const bg = m.select(rest, m.clamp(m.sub(1, m.div(target, m.select(rest, rest, 1))), 0, 1), 0);
      m.write(out.composite, old, bg);
      m.write(page.incomingFrameOpacity, run?.composite ? 1 : frameA);
      m.write(page.outgoingFrameOpacity, run?.composite ? 1 : back ? frameB : 1);
      m.write(page.incomingOpacity, run?.composite ? 1 : a);
      m.write(page.outgoingOpacity, run?.composite ? 0 : b);
      m.write(page.incomingTranslation, 1, 0, incomingDx, 0, 1, 0);
      m.write(page.outgoingTranslation, 1, 0, outgoingDx, 0, 1, 0);
    });
    return slots;
  }
  return {
    animation,
    elapsed: () => elapsed?.(),
    bindTransitions,
    update,
    clear() {
      current(null);
      origin = undefined;
    },
    compositeCover: computed(() => current()?.composite ?? false),
    animating: computed(() => current() !== null),
    direction: () => current()?.direction ?? 1,
    clipTop: () => current()?.clip[1],
  };
}
