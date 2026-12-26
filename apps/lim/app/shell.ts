import { batch, computed, signal } from '@lim/signals-runtime';

export interface ShellState {
  w: number;
  h: number;
  dpr: number;
  top: number;
  bottom: number;
  mini: number;
  route: string;
  params: Record<string, unknown> | null;
  settings: { themeMode?: string; followSystem?: boolean } | null;
  systemDark: boolean;
  fullscreen: boolean;
  reduced: boolean;
  loading: boolean;
  toast?: string;
  coarse?: boolean;
  /** The host can composite the two static pages at device resolution. */
  compositeCover?: boolean;
  transition?: Transition | null;
}

type View = 'home' | 'ranking' | 'search' | 'watch' | 'library' | 'settings' | 'social' | 'generic';

interface Page {
  view: View;
  key: string;
  order: number;
  wide: boolean;
  sticky?: boolean;
}

// Tabs share one navigation depth. Nested screens sort after every tab.
// Changing a filter, cursor or playback position is not a page transition.
function resolvePage({ route, params }: ShellState): Page {
  const tab = params?.tab;
  switch (route) {
    case 'home':
    case 'ranking':
    case 'search':
      return {
        view: route,
        key: route,
        order: route === 'home' ? 0 : route === 'ranking' ? 0.25 : 1,
        wide: true,
      };
    case 'detail':
    case 'player':
      return {
        view: 'watch',
        key: 'watch/' + (params?.videoId ?? ''),
        order: route === 'detail' ? 10 : 20,
        wide: true,
      };
    case 'favorites':
    case 'later':
      return {
        view: 'library',
        key: 'favorites',
        order: 3,
        wide:
          route === 'later' ||
          ['cloud', 'later', 'watch-later', 'pgc', 'pgc-follow', 'bangumi', 'timeline'].includes(
            String(tab),
          ),
      };
    case 'history':
      return { view: 'library', key: route, order: 2, wide: tab === 'cloud' };
    case 'messages':
    case 'downloads':
      return { view: 'library', key: route, order: route === 'messages' ? 3.5 : 3.75, wide: false };
    case 'settings':
    case 'login':
    case 'plugins':
    case 'plugin':
      return {
        view: 'settings',
        key: route === 'plugin' ? 'plugin/' + (params?.id ?? params?.pluginId ?? '') : route,
        order: route === 'plugin' ? 20 : route === 'settings' ? 4 : 10,
        wide: false,
      };
    case 'following':
      return { view: 'social', key: route, order: 0.5, wide: true };
    case 'article':
    case 'dynamic':
      return {
        view: 'social',
        key: 'article/' + (params?.dynamicId ?? params?.id ?? ''),
        order: 10,
        wide: true,
      };
    case 'live':
      return Number(params?.roomId) > 0
        ? { view: 'social', key: 'live/' + params?.roomId, order: 10, wide: true, sticky: true }
        : { view: 'social', key: 'live', order: 0.75, wide: true };
    case 'space':
    case 'groups':
    case 'collection':
    case 'comments':
      return {
        view: 'social',
        key: route + '/' + (params?.mid ?? ''),
        order: route === 'space' ? 10 : 20,
        wide: true,
      };
    default:
      return { view: 'generic', key: route, order: 0, wide: false };
  }
}

// PageFrame.vue in logical pixels. The host supplies the complete chrome
// heights including borders and safe areas. Only the mini player is extra.
function pageFrame(s: ShellState, page: Page, touch: boolean) {
  const { w, h, fullscreen } = s;
  const watch = page.view === 'watch';
  const mobile = w <= 750;
  const narrow = w <= 480;
  // Stable gutters on both edges in the fine-pointer desktop reference.
  const gutter = watch || mobile || (s.coarse ?? touch) ? 0 : 15;
  const side = fullscreen ? 0 : (narrow ? 14 : mobile ? 20 : 32) + gutter;
  let above = narrow ? 12 : mobile || h <= 760 ? 16 : 20;
  if (watch) {
    // .35rem at the reference's 1/64px layout precision.
    above = narrow ? 4 : w <= 999 ? Math.floor(0.35 * 16 * 64) / 64 : 12;
  }
  if (fullscreen || (page.sticky && w <= 999)) above = 0;
  const below = fullscreen ? 0 : watch ? (mobile ? 0 : 12) : mobile ? 32 : 56;
  const top = Math.min(h, s.top + above);
  return {
    width: w,
    height: h,
    side: Math.min(w / 2, side),
    top,
    bottom: Math.min(h - top, s.bottom + s.mini + below),
    limit: fullscreen ? w : page.wide ? 1248 : 976,
  };
}

// Samples are in logical viewport coordinates, including the page's top offset.
type Rect = readonly [number, number, number, number];
type Kind = 'none' | 'page' | 'cover-in' | 'cover-out' | 'fullscreen-in' | 'fullscreen-out';
export interface Transition {
  kind: Kind | 'cover-fallback';
  elapsedMs: number;
  back?: boolean;
  key?: string;
  from?: Rect | null;
  to?: Rect | null;
  image?: readonly [number, number] | null;
  fromLive?: boolean;
  toLive?: boolean;
  radius?: number;
}

export interface Motion {
  kind: Kind;
  back: boolean;
  incomingDx: number;
  outgoingDx: number;
  incomingAlpha: number;
  outgoingAlpha: number;
  incomingFrameAlpha: number;
  outgoingFrameAlpha: number;
  rect: Rect | null;
  image: Rect | null;
  clip: Rect | null;
  radius: number;
  alpha: number;
}

const still: Motion = {
  kind: 'none',
  back: false,
  incomingDx: 0,
  outgoingDx: 0,
  incomingAlpha: 1,
  outgoingAlpha: 0,
  incomingFrameAlpha: 1,
  outgoingFrameAlpha: 0,
  rect: null,
  image: null,
  clip: null,
  radius: 0,
  alpha: 0,
};

// Durations and translations from the reference home-to-search and media traces.
export const motion = { duration: 160, distance: 18, exitDistance: 12, loadingCycles: 6 } as const;
const mediaDuration = motion.duration * 2;

function cubic(t: number, a: number, b: number) {
  const u = 1 - t;
  return 3 * t * u * (u * a + t * b) + t * t * t;
}

function ease(time: number, cover = false) {
  if (time <= 0 || time >= 1) return Math.max(0, Math.min(time, 1));
  let lo = 0;
  let hi = 1;
  for (let i = 0; i < 22; i++) {
    const t = (lo + hi) / 2;
    if (cubic(t, cover ? 0.22 : 0.2, cover ? 0.36 : 0.2) < time) lo = t;
    else hi = t;
  }
  return cubic((lo + hi) / 2, cover ? 1 : 0.8, 1);
}

// mediaTransition.ts records 32 equal progress steps and four extra time
// samples near the end. The compositor blends the resulting 37 transforms
// linearly. Re-evaluating the cubic every frame changes the measured path.
const coverStops = Array.from({ length: 32 }, (_, i) => {
  const p = i / 32;
  return { time: cubic(1 - Math.cbrt(1 - p), 0.22, 0.36), p };
});
for (const time of [0.65, 0.78, 0.88, 0.95, 1]) coverStops.push({ time, p: ease(time, true) });

const mix = (a: number, b: number, t: number) => a + (b - a) * t;

function interpolate(a: Rect, b: Rect, t: number): Rect {
  return [mix(a[0], b[0], t), mix(a[1], b[1], t), mix(a[2], b[2], t), mix(a[3], b[3], t)];
}

function visible(box: Rect | null | undefined, w: number, h: number, top: number): box is Rect {
  if (!box || box.length !== 4 || !box.every(Number.isFinite)) return false;
  const [x, y, width, height] = box;
  return width > 0 && height > 0 && x < w && y < h && x + width > 0 && y + height > top;
}

function coverGeometry(
  from: Rect,
  to: Rect,
  image: readonly [number, number],
  time: number,
  transition: Transition,
) {
  let i = 1;
  while (coverStops[i]!.time < time) i++;
  const a = coverStops[i - 1]!;
  const b = coverStops[i]!;
  const fraction = (time - a.time) / (b.time - a.time);
  const rect = interpolate(from, to, mix(a.p, b.p, fraction));

  // The poster has its own transform inside the card. Blend its local
  // scales on exactly the same timeline, then map once into the viewport.
  const [iw, ih] = image;
  const start = (transition.fromLive ? Math.min : Math.max)(from[2] / iw, from[3] / ih);
  const end = (transition.toLive ? Math.min : Math.max)(to[2] / iw, to[3] / ih);
  function extent(axis: 2 | 3, pixels: number) {
    const relative = (p: number) => mix(start, end, p) / mix(from[axis], to[axis], p);
    return rect[axis] * pixels * mix(relative(a.p), relative(b.p), fraction);
  }
  const w = extent(2, iw);
  const h = extent(3, ih);
  const poster: Rect = [rect[0] + (rect[2] - w) / 2, rect[1] + (rect[3] - h) / 2, w, h];
  const fade = transition.fromLive || transition.toLive ? ease(time, true) : 0;
  const alpha = Math.min(
    1,
    transition.fromLive ? fade / 0.3 : 1,
    transition.toLive ? (1 - fade) / 0.3 : 1,
  );
  return { rect, image: poster, alpha };
}

function sampleMotion(
  state: ShellState,
  request: Transition,
  origin: { top: number; back: boolean; direction: number },
): Motion {
  const { w, h, top } = state;
  const { kind, from, to, image } = request;
  if (state.reduced || kind === 'none' || !Number.isFinite(request.elapsedMs)) return still;
  const elapsed = Math.max(0, request.elapsedMs);
  if (elapsed >= mediaDuration) return still;

  if (kind === 'fullscreen-in' || kind === 'fullscreen-out') {
    if (!visible(from, w, h, 0) || !visible(to, w, h, 0)) return still;
    const back = kind === 'fullscreen-out';
    const p = ease(elapsed / mediaDuration);
    const rect = interpolate(from, to, p);
    // The reference stage animates layout lengths at 1/64 px precision.
    const unit = (v: number) => Math.trunc(v * 64) / 64;
    return {
      ...still,
      kind,
      back,
      alpha: 1,
      radius: 4 * (back ? p : 1 - p),
      rect: [unit(rect[0]), unit(rect[1]), unit(rect[2]), unit(rect[3])],
      clip: [0, 0, w, h],
    };
  }
  if (state.fullscreen) return still;

  if (
    (kind === 'cover-in' || kind === 'cover-out') &&
    visible(from, w, h, origin.top) &&
    visible(to, w, h, top) &&
    image &&
    image.length === 2 &&
    image.every((n) => Number.isFinite(n) && n > 0)
  ) {
    const back = kind === 'cover-out';
    const time = elapsed / mediaDuration;
    const p = ease(time);
    const clipTop = Math.max(0, Math.min(top, origin.top));
    const radius = back ? (w <= 600 ? 8 : 12) : w <= 750 ? 0 : 12;
    return {
      ...still,
      kind,
      back,
      incomingAlpha: back ? 1 : p,
      outgoingAlpha: 1 - p,
      incomingFrameAlpha: back ? 1 : Math.min(1, p / 0.65),
      outgoingFrameAlpha: back ? 1 - p : 1,
      ...coverGeometry(from, to, image, time, request),
      clip: [0, clipTop, w, h - clipTop],
      radius: request.toLive ? 0 : (request.radius ?? radius),
    };
  }

  // Unavailable artwork or an anchor outside its page follows the same
  // 160 ms path as ordinary navigation. Never leave an invisible endpoint.
  if (elapsed >= motion.duration) return still;
  const p = ease(elapsed / motion.duration);
  const back = request.back ?? (kind === 'cover-out' || origin.back);
  const direction = back ? -1 : origin.direction;
  return {
    ...still,
    kind: 'page',
    back,
    incomingDx: direction * motion.distance * (1 - p),
    outgoingDx: -direction * motion.exitDistance * p,
    incomingAlpha: p,
    outgoingAlpha: 1 - p,
    incomingFrameAlpha: back ? 1 : p,
    outgoingFrameAlpha: back ? 1 - p : 1,
  };
}

export function createShell(initial: ShellState, touch: boolean) {
  const state = signal(initial);
  const page = computed(() => resolvePage(state()));
  const view = computed(() => page().view);
  const dark = computed(() => {
    const { settings, systemDark } = state();
    const mode = settings?.themeMode ?? (settings?.followSystem ? 'system' : 'light');
    return mode === 'dark' || (mode === 'system' && systemDark);
  });
  const frame = computed<ReturnType<typeof pageFrame>>((last) => {
    const f = pageFrame(state(), page(), touch);
    // Keep styles and the Taffy measurement stable on playback/animation ticks.
    return last &&
      last.width === f.width &&
      last.height === f.height &&
      last.side === f.side &&
      last.top === f.top &&
      last.bottom === f.bottom &&
      last.limit === f.limit
      ? last
      : f;
  });
  const animation = signal<Motion>(still);
  // While the shared poster is in flight, only the composite should show
  // this artwork. Keep live surfaces visible for the poster crossfade.
  function hiddenAnchor(leaving: boolean) {
    return computed<Rect | null>((last) => {
      const request = state().transition;
      if (!animation().image || !request || (leaving ? request.fromLive : request.toLive))
        return null;
      const anchor = leaving ? request.from : request.to;
      if (!anchor) return null;
      return last && anchor.every((value, i) => last[i] === value) ? last : anchor;
    });
  }
  const shift = computed(() => animation().incomingDx);
  const loadingPhase = signal(0);
  const loading = computed(() => state().loading && !state().fullscreen);
  const reduced = computed(() => state().reduced);
  const animating = computed(() => animation() !== still || (loading() && !reduced()));
  let origin = { top: initial.top, back: false, direction: 1 };
  let automaticStart: number | undefined;
  let cancelled = false;

  function update(next: ShellState, now: number) {
    const before = state();
    const previous = page();
    batch(() => {
      state(next);
      const current = page();
      const changed = previous.key !== current.key;
      const resized = before.w !== next.w || before.h !== next.h || before.dpr !== next.dpr;
      const request = next.transition;
      if (changed) {
        origin = {
          top: before.top,
          back: Math.floor(current.order / 10) < Math.floor(previous.order / 10),
          direction: Math.sign(current.order - previous.order) || 1,
        };
        const interrupted = automaticStart !== undefined && now - automaticStart < motion.duration;
        automaticStart = interrupted ? undefined : now;
      }
      // Rust can supply a clock and both anchors once the destination has
      // been laid out. Repeating the same sample must not restart a transition.
      if (request) {
        const old = before.transition;
        if (
          changed ||
          !old ||
          old.kind !== request.kind ||
          old.key !== request.key ||
          request.elapsedMs < old.elapsedMs
        ) {
          cancelled = false;
          if (!changed && !old && automaticStart === undefined)
            origin = { top: before.top, back: false, direction: 1 };
        }
        if (next.reduced || resized) cancelled = true;
        automaticStart = undefined;
        animation(cancelled ? still : sampleMotion(next, request, origin));
      } else {
        if (
          next.reduced ||
          next.fullscreen ||
          before.fullscreen ||
          resized ||
          (automaticStart !== undefined && now - automaticStart >= motion.duration)
        )
          automaticStart = undefined;
        animation(
          automaticStart === undefined
            ? still
            : sampleMotion(next, { kind: 'page', elapsedMs: now - automaticStart }, origin),
        );
      }
      const period = motion.duration * motion.loadingCycles;
      loadingPhase(loading() && !next.reduced ? (now % period) / period : 0);
    });
  }

  return {
    update,
    frame,
    view,
    dark,
    animation,
    compositeCover: computed(() => Boolean(state().compositeCover && animation().image)),
    hiddenSource: hiddenAnchor(true),
    hiddenTarget: hiddenAnchor(false),
    shift,
    reduced,
    animating,
    loading,
    loadingPhase,
    width: computed(() => state().w),
    height: computed(() => state().h),
    top: computed(() => state().top),
    bottom: computed(() => state().bottom + state().mini),
    toast: computed(() => state().toast?.trim() || false),
  };
}

export type Shell = ReturnType<typeof createShell>;
