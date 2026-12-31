import { destinationIndex, isPrimary, type Prompt } from './Chrome';
import type { PageInput, SheetResource } from '../contracts/sections';
import { batch, computed, signal } from '@lim/signals-runtime';

export interface ChromeShellPayload {
  readonly gpu: boolean;
  readonly glassMode?: string | null;
  readonly fromRoute?: string | null;
  readonly unread: number;
  readonly pageScrollable: boolean;
  readonly safeTop: number;
  readonly safeBottom: number;
  readonly mini: import('../stores/chrome').MiniPlayerProjection | null;
}

export interface LegacyOverlayPayload {
  readonly key: string;
  readonly variant: 'dialog' | 'bottom-sheet' | 'side-sheet' | 'popover';
  readonly sheetX: number;
  readonly sheetY: number;
  readonly sheetWidth: number;
  readonly sheetHeight: number;
  readonly showScrim: boolean;
  readonly embedded: boolean;
  readonly keepSheet?: boolean;
  readonly anchorX?: number;
  readonly anchorY?: number;
}

export interface ShellState extends PageInput {
  toast?: string;
  sheets?: SheetResource[];
  sheetElapsedMs?: number;
  viewerAnchored?: boolean;
  prompt?: Prompt | null;
  dialog?: import('../components/Dialog').DialogBounds;
  chrome?: ChromeShellPayload | null;
  menu?: import('./GlobalMenu').GlobalMenuState | null;
  updateModal?: import('./UpdateModal').UpdateModalState | null;
  legacyOverlay?: LegacyOverlayPayload | null;

  /** The host can composite the two static pages at device resolution. */
  compositeCover?: boolean;
  transition?: Transition | null;
}

type View = 'home' | 'ranking' | 'search' | 'watch' | 'library' | 'settings' | 'social' | 'generic';

interface Page {
  view: View;
  key: string;
  // PageFrame.vue defaults absent motionDepth and motionOrder to zero.
  depth?: 1 | 2 | 3 | 4;
  order?: number;
  wide: boolean;
  sticky?: boolean;
}

// Only four primary destinations have a horizontal order. The editor,
// result list and settings sections are distinct from their parent screens.
function resolvePage({ route, params }: ShellState): Page {
  const tab = params?.tab;
  switch (route) {
    case 'home':
      return { view: route, key: route, order: destinationIndex('home'), wide: true };
    case 'search':
      return {
        view: route,
        key: params?.searchResults ? 'search/results' : route,
        depth: 1,
        wide: true,
      };
    case 'ranking':
      return {
        view: route,
        key: route,
        depth: 1,
        wide: true,
      };
    case 'detail':
    case 'player':
      return {
        view: 'watch',
        key: route === 'player' ? 'player' : 'video/' + (params?.videoId ?? ''),
        depth: route === 'detail' ? 3 : 4,
        wide: true,
      };
    case 'favorites':
    case 'later':
      return {
        view: 'library',
        key: params?.folder ? 'favorites/items' : 'favorites',
        depth: params?.folder ? 2 : 1,
        wide:
          route === 'later' ||
          tab == null ||
          tab === 'local' ||
          ['cloud', 'later', 'watch-later', 'pgc', 'pgc-follow', 'bangumi', 'timeline'].includes(
            String(tab),
          ),
      };
    case 'history':
      return { view: 'library', key: route, depth: 1, wide: true };
    case 'me':
    case 'messages':
      return { view: 'library', key: route, order: destinationIndex(route), wide: false };
    case 'downloads':
      return { view: 'library', key: route, depth: 1, wide: false };
    case 'settings':
      return {
        view: 'settings',
        key: route + '/' + (params?.section ?? ''),
        depth: params?.section ? 2 : 1,
        wide: false,
      };
    case 'login':
      return { view: 'settings', key: route, depth: 1, wide: false };
    case 'plugins':
    case 'plugin':
      return {
        view: 'settings',
        key: route === 'plugin' ? 'plugin/' + (params?.id ?? params?.pluginId ?? '') : route,
        depth: route === 'plugin' ? 3 : 2,
        wide: false,
      };
    case 'following':
      return { view: 'social', key: route, order: 0.5, wide: true };
    case 'article':
    case 'dynamic':
      return {
        view: 'social',
        key: 'article/' + (params?.dynamicId ?? params?.id ?? ''),
        depth: 2,
        wide: true,
        sticky: true,
      };
    case 'live':
      return Number(params?.roomId) > 0
        ? { view: 'social', key: 'live/' + params?.roomId, depth: 2, wide: true, sticky: true }
        : { view: 'social', key: 'live', order: 0.75, wide: true };
    case 'collection':
      return {
        view: 'social',
        key: `collection/${params?.mid ?? ''}/${params?.id ?? ''}`,
        depth: 3,
        wide: true,
      };
    case 'comments':
      return {
        view: 'social',
        key: 'comments/' + (params?.oidStr ?? params?.videoId ?? ''),
        depth: 3,
        wide: true,
        sticky: true,
      };
    case 'space':
    case 'groups':
      return {
        view: 'social',
        key: route + '/' + (params?.mid ?? ''),
        depth: route === 'space' ? 2 : 3,
        wide: true,
      };
    default:
      return { view: 'generic', key: route, order: 0, wide: false };
  }
}

interface Origin {
  top: number;
  player: boolean;
  back: boolean;
  direction: number;
}

function pageOrigin(before: ShellState, from: Page, to: Page): Origin {
  // Only descending depth puts the outgoing page in front. A tab to the
  // left still enters in front, including when reached via history.back().
  const depth = (to.depth ?? 0) - (from.depth ?? 0);
  const order = (to.order ?? 0) - (from.order ?? 0);
  return {
    top: before.top,
    player: before.route === 'player',
    back: depth < 0,
    direction: Math.sign(depth || order) || 1,
  };
}

// Floating controls never shorten the scroll viewport. The end padding
// belongs to the content, so covers can pass underneath the glass.
function pageFrame(s: ShellState, page: Page) {
  const { w, h, fullscreen, route } = s;
  const primary = isPrimary(route);
  const flush = fullscreen || page.view === 'watch' || page.sticky;
  const edge = flush ? 0 : w <= 750 ? 16 : w < 1280 ? 24 : 32;
  const rail = primary && w > 750 && !fullscreen ? 60 + edge : 0;
  const left = Math.min(w / 2, edge + rail + (flush ? 0 : (s.safeLeft ?? 0)));
  const side = Math.min(w / 2, edge + (flush ? 0 : (s.safeRight ?? 0)));
  const top = Math.min(h, s.top + edge);
  const limit = flush
    ? w
    : page.wide
      ? w < 1280
        ? 1032
        : 1248
      : route === 'messages'
        ? w < 1280
          ? 780
          : 828
        : w < 1280
          ? 768
          : 832;
  return { width: w, height: h, left, side, top, bottom: Math.min(h - top, s.bottom), limit };
}

// Samples are in logical viewport coordinates, including the page's top offset.
type Rect = readonly [number, number, number, number];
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
  resume?: Pick<
    Motion,
    | 'rect'
    | 'image'
    | 'radius'
    | 'alpha'
    | 'decorAlpha'
    | 'decorScale'
    | 'back'
    | 'incomingAlpha'
    | 'outgoingAlpha'
    | 'incomingFrameAlpha'
    | 'outgoingFrameAlpha'
  > | null;
}

export interface Motion {
  kind: Kind;
  back: boolean;
  fromLive: boolean;
  toLive: boolean;
  incomingDx: number;
  outgoingDx: number;
  incomingAlpha: number;
  outgoingAlpha: number;
  incomingFrameAlpha: number;
  outgoingFrameAlpha: number;
  rect: Rect | null;
  fullscreenProgress?: number;
  image: Rect | null;
  clip: Rect | null;
  radius: number;
  alpha: number;
  decorAlpha: number;
  decorScale: number;
}

const still: Motion = {
  kind: 'none',
  back: false,
  fromLive: false,
  toLive: false,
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
  decorAlpha: 0,
  decorScale: 1,
};

// Durations and translations from the reference home-to-search and media traces.
export const motion = {
  duration: 160,
  micro: 120,
  distance: 18,
  exitDistance: 12,
  loadingCycles: 6,
} as const;
const mediaDuration = motion.duration * 2;

function cubic(t: number, a: number, b: number) {
  const u = 1 - t;
  return 3 * t * u * (u * a + t * b) + t * t * t;
}

function ease(time: number, cover = false, iterations = 22) {
  if (time <= 0 || time >= 1) return Math.max(0, Math.min(time, 1));
  let lo = 0;
  let hi = 1;
  for (let i = 0; i < iterations; i++) {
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
// Match the original 16 bisections for the precomputed tail offsets.
for (const time of [0.65, 0.78, 0.88, 0.95, 1]) coverStops.push({ time, p: ease(time, true, 16) });

// Same smoothstep as Curve::Smooth in motion.rs.
function smooth(t: number) {
  const p = Math.min(1, Math.max(0, t));
  return p * p * (3 - 2 * p);
}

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
  request: Transition,
) {
  let i = 1;
  while (coverStops[i]!.time < time) i++;
  const a = coverStops[i - 1]!;
  const b = coverStops[i]!;
  const fraction = (time - a.time) / (b.time - a.time);
  const progress = mix(a.p, b.p, fraction);
  const { resume, fromScale = 1, fromRadius = 0, toRadius = 0 } = request;
  const entering = request.kind === 'cover-in';
  const [x, y, w, h] = from;
  const start: Rect = resume?.rect ?? [
    x + (w * (1 - fromScale)) / 2,
    y + (h * (1 - fromScale)) / 2,
    w * fromScale,
    h * fromScale,
  ];

  // Fit only at the endpoints. A reversal can start partway between cover
  // and contain, so preserve its displayed crop along with the outer shape.
  const [iw, ih] = image;
  function fit([x, y, w, h]: Rect, cover: boolean): Rect {
    const scale = (cover ? Math.max : Math.min)(w / iw, h / ih);
    return [x + (w - iw * scale) / 2, y + (h - ih * scale) / 2, iw * scale, ih * scale];
  }
  return {
    rect: interpolate(start, to, progress),
    image: interpolate(resume?.image ?? fit(start, entering), fit(to, !entering), progress),
    radius: mix(resume?.radius ?? fromRadius * fromScale, toRadius, progress),
  };
}

function sampleMotion(state: ShellState, request: Transition, origin: Origin | undefined): Motion {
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
      fullscreenProgress: p,
      radius: 4 * (back ? p : 1 - p),
      rect: [unit(rect[0]), unit(rect[1]), unit(rect[2]), unit(rect[3])],
      clip: [0, 0, w, h],
    };
  }
  if (state.fullscreen || (kind === 'page' && !origin)) return still;

  // A related video can return to another watch page at the same depth.
  // Its cover still shrinks, while its page enters in the foreground.
  const back =
    kind === 'page' && request.back !== undefined
      ? request.back
      : (origin?.back ?? request.back ?? kind === 'cover-out');
  const sourceTop = origin?.top ?? top;

  if (
    (kind === 'cover-in' || kind === 'cover-out') &&
    visible(from, w, h, sourceTop) &&
    visible(to, w, h, top) &&
    image &&
    image.length === 2 &&
    image.every((n) => Number.isFinite(n) && n > 0)
  ) {
    const time = elapsed / mediaDuration;
    const p = ease(time);
    const clipTop = Math.max(0, Math.min(top, sourceTop));
    const fromPlayer = origin?.player ?? (kind === 'cover-out' && state.route === 'player');
    const toPlayer = state.route === 'player' && kind === 'cover-in';
    const fromLive = fromPlayer || !!request.fromLive;
    const toLive = toPlayer || !!request.toLive;
    const fade = fromLive || toLive ? ease(time, true) : 0;
    const resume = request.resume;
    const receding = resume ? !resume.back : back;
    // Only the card owns badges. They must match it at both handoffs,
    // regardless of the page's stacking direction or video readiness.
    const entering = kind === 'cover-in';
    const release = smooth(elapsed / motion.micro);
    const restore = smooth((elapsed - (mediaDuration - motion.micro)) / motion.micro);
    return {
      ...still,
      kind,
      back: receding,
      fromLive,
      toLive,
      incomingAlpha: mix(resume?.outgoingAlpha ?? (receding ? 1 : 0), 1, p),
      outgoingAlpha: (resume?.incomingAlpha ?? 1) * (1 - p),
      incomingFrameAlpha: mix(
        resume?.outgoingFrameAlpha ?? (receding ? 1 : 0),
        1,
        Math.min(1, p / 0.65),
      ),
      outgoingFrameAlpha: receding ? (resume?.incomingFrameAlpha ?? 1) * (1 - p) : 1,
      ...coverGeometry(from, to, image, time, request),
      decorAlpha: entering ? 1 - release : mix(resume?.decorAlpha ?? 0, 1, restore),
      decorScale: mix(resume?.decorScale ?? request.fromScale ?? 1, 1, release),
      alpha: Math.min(
        fromLive ? mix(resume?.alpha ?? 0, 1, Math.min(1, fade / 0.3)) : 1,
        toLive ? (1 - fade) / 0.3 : 1,
      ),
      clip: [0, clipTop, w, h - clipTop],
    };
  }

  // Unavailable artwork or an anchor outside its page follows the same
  // 160 ms path as ordinary navigation. Never leave an invisible endpoint.
  if (elapsed >= motion.duration) return still;
  const p = ease(elapsed / motion.duration);
  const direction = back ? -1 : (origin?.direction ?? 1);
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

export function createShell(initial: ShellState, _touch: boolean) {
  const state = signal(initial);
  const page = computed(() => resolvePage(state()));
  const view = computed(() => page().view);
  const dark = computed(() => {
    const { settings, systemDark } = state();
    const mode = settings?.themeMode ?? (settings?.followSystem ? 'system' : 'light');
    return mode === 'dark' || (mode === 'system' && systemDark);
  });
  const frame = computed<ReturnType<typeof pageFrame>>((last) => {
    const f = pageFrame(state(), page());
    // Keep styles and the Taffy measurement stable on playback/animation ticks.
    return last &&
      last.width === f.width &&
      last.height === f.height &&
      last.side === f.side &&
      last.left === f.left &&
      last.top === f.top &&
      last.bottom === f.bottom &&
      last.limit === f.limit
      ? last
      : f;
  });
  const animation = signal<Motion>(still);
  // The poster and live frame share one rounded overlay. Both page copies
  // must stay hidden, including during the video crossfade.
  function hiddenAnchor(leaving: boolean) {
    return computed<{ rect: Rect; radius: number } | null>((last) => {
      const request = state().transition;
      if (!animation().image || !request) return null;
      const rect = leaving ? request.from : request.to;
      if (!rect) return null;
      const radius = (leaving ? request.fromRadius : request.toRadius) ?? 0;
      return last && last.radius === radius && rect.every((value, i) => last.rect[i] === value)
        ? last
        : { rect, radius };
    });
  }
  const shift = computed(() => animation().incomingDx);
  const loading = computed(() => state().loading && !state().fullscreen);
  const reduced = computed(() => state().reduced);
  const initialLoading = Boolean(initial.loading && !initial.fullscreen && initial.reduced);
  const loadingVisible = signal(initialLoading);
  const loadingAlpha = signal(initialLoading ? 1 : 0);
  const loadingPhase = signal(0);
  const loadMoving = signal(false);
  let loadStartedAt: number | undefined;
  let loadBarOrigin: number | undefined;
  let loadFadeStart: number | undefined;
  let loadFadeFrom = initialLoading ? 1 : 0;
  let loadFadeTarget = initialLoading ? 1 : 0;

  const initialToast = initial.toast?.trim() || false;
  const toastDisplay = signal<string | false>(initialToast);
  const toastAlpha = signal(initialToast ? 1 : 0);
  const toastDy = signal(0);
  const toastMoving = signal(false);
  let toastStart: number | undefined;
  let toastFrom = initialToast ? 1 : 0;
  let toastTarget = initialToast ? 1 : 0;

  const animating = computed(
    () => animation() !== still || (!reduced() && (loading() || loadMoving() || toastMoving())),
  );
  let origin: Origin | undefined;
  let automaticStart: number | undefined;
  let cancelled = false;

  function viewportChanged(next: ShellState) {
    const before = state();
    return before.w !== next.w || before.h !== next.h || before.dpr !== next.dpr;
  }

  function update(next: ShellState, now: number) {
    const before = state();
    const previous = page();
    const resized = viewportChanged(next);
    batch(() => {
      state(next);
      const current = page();
      const changed = previous.key !== current.key;
      const request = next.transition;
      if (changed) {
        origin = pageOrigin(before, previous, current);
        const interrupted = automaticStart !== undefined && now - automaticStart < motion.duration;
        automaticStart = request || interrupted ? undefined : now;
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
          if (!changed && !old && automaticStart === undefined) origin = undefined;
        }
        const fullTransition =
          request.kind === 'fullscreen-in' || request.kind === 'fullscreen-out';
        if (next.reduced || (resized && !fullTransition)) cancelled = true;
        automaticStart = undefined;
        const sample = cancelled ? still : sampleMotion(next, request, origin);
        animation(sample);
        // The first layout and any remeasurement during a cover use 'none'
        // until the target anchor is known. Preserve the source for pass two.
        const measuring =
          request.kind === 'none' &&
          (changed || old?.kind === 'cover-in' || old?.kind === 'cover-out');
        if (cancelled || (!measuring && sample === still)) origin = undefined;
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
        if (automaticStart === undefined) origin = undefined;
      }

      // Top loading bar: 120 ms debounce delay, zero-anchored phase, 120 ms fade-in/out.
      const wantLoad = next.loading && !next.fullscreen;
      const period = motion.duration * motion.loadingCycles;
      if (next.reduced) {
        loadStartedAt = undefined;
        loadBarOrigin = undefined;
        loadFadeStart = undefined;
        loadFadeFrom = wantLoad ? 1 : 0;
        loadFadeTarget = loadFadeFrom;
        loadingVisible(wantLoad);
        loadingAlpha(loadFadeTarget);
        loadingPhase(0);
        loadMoving(false);
      } else if (wantLoad) {
        if (loadStartedAt === undefined) {
          loadStartedAt = now;
          if (loadingAlpha() > 0) {
            loadFadeStart = now;
            loadFadeFrom = loadingAlpha();
            loadFadeTarget = 1;
            loadBarOrigin ??= now;
          }
        }
        if (loadBarOrigin !== undefined || now - loadStartedAt >= motion.micro) {
          if (loadBarOrigin === undefined) {
            loadBarOrigin = loadStartedAt + motion.micro;
            loadFadeStart = loadBarOrigin;
            loadFadeFrom = 0;
            loadFadeTarget = 1;
          }
          const fadeElapsed = Math.max(0, now - (loadFadeStart ?? loadBarOrigin));
          const a =
            loadFadeStart === undefined || fadeElapsed >= motion.micro
              ? 1
              : mix(loadFadeFrom, 1, ease(fadeElapsed / motion.micro));
          if (fadeElapsed >= motion.micro) loadFadeStart = undefined;
          loadingVisible(true);
          loadingAlpha(a);
          loadingPhase(Math.max(0, (now - loadBarOrigin) % period) / period);
          loadMoving(true);
        } else {
          loadingVisible(false);
          loadingAlpha(0);
          loadingPhase(0);
          loadMoving(true);
        }
      } else {
        loadStartedAt = undefined;
        if (loadingVisible() && loadFadeTarget !== 0) {
          loadFadeStart = now;
          loadFadeFrom = loadingAlpha();
          loadFadeTarget = 0;
        }
        if (loadFadeStart !== undefined && loadFadeTarget === 0) {
          const fadeElapsed = Math.max(0, now - loadFadeStart);
          if (fadeElapsed >= motion.micro) {
            loadFadeStart = undefined;
            loadBarOrigin = undefined;
            loadingVisible(false);
            loadingAlpha(0);
            loadingPhase(0);
            loadMoving(false);
          } else {
            const a = mix(loadFadeFrom, 0, ease(fadeElapsed / motion.micro));
            loadingVisible(true);
            loadingAlpha(a);
            loadingPhase(
              loadBarOrigin !== undefined
                ? Math.max(0, (now - loadBarOrigin) % period) / period
                : 0,
            );
            loadMoving(true);
          }
        } else {
          loadBarOrigin = undefined;
          loadingVisible(false);
          loadingAlpha(0);
          loadingPhase(0);
          loadMoving(false);
        }
      }

      // Toast: 120 ms fade + +8 -> 0 dp vertical enter/exit animation.
      const rawToast = next.toast?.trim() || false;
      if (next.reduced) {
        toastStart = undefined;
        toastTarget = rawToast ? 1 : 0;
        toastFrom = toastTarget;
        toastDisplay(rawToast);
        toastAlpha(toastTarget);
        toastDy(0);
        toastMoving(false);
      } else {
        if (rawToast) {
          const wasHidden = !toastDisplay();
          toastDisplay(rawToast);
          if (toastTarget !== 1 || wasHidden) {
            toastFrom = toastAlpha();
            toastTarget = 1;
            toastStart = now;
          }
        } else if (toastDisplay() && toastTarget !== 0) {
          toastFrom = toastAlpha();
          toastTarget = 0;
          toastStart = now;
        }
        if (toastStart !== undefined) {
          const elapsed = Math.max(0, now - toastStart);
          if (elapsed >= motion.micro) {
            toastStart = undefined;
            toastAlpha(toastTarget);
            toastDy(8 * (1 - toastTarget));
            if (toastTarget === 0) toastDisplay(false);
            toastMoving(false);
          } else {
            const a = mix(toastFrom, toastTarget, ease(elapsed / motion.micro));
            toastAlpha(a);
            toastDy(8 * (1 - a));
            toastMoving(true);
          }
        } else {
          if (!rawToast) {
            toastDisplay(false);
            toastAlpha(0);
            toastDy(8);
          }
          toastMoving(false);
        }
      }
    });
  }

  return {
    update,
    viewportChanged,
    dialog: computed(() => state().dialog),
    frame,
    view,
    dark,
    animation,
    compositeCover: computed(() => Boolean(state().compositeCover && animation().image)),
    pixelSize: computed(() => 1 / state().dpr),
    hiddenSource: hiddenAnchor(true),
    hiddenTarget: hiddenAnchor(false),
    shift,
    reduced,
    animating,
    loading,
    loadingVisible,
    loadingAlpha,
    loadingPhase,
    width: computed(() => state().w),
    height: computed(() => state().h),
    coarse: computed(() => state().coarse === true),
    top: computed(() => state().top),
    bottom: computed(() => state().bottom + state().mini),
    toast: computed(() => state().toast?.trim() || false),
    toastDisplay,
    toastAlpha,
    toastDy,
  };
}

export type Shell = ReturnType<typeof createShell>;
