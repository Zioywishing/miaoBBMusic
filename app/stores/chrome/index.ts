import { batch, computed, signal, untrack, type Accessor } from '@lim/signals-runtime';
import {
  GLASS_FALLBACK_AUTO_DISMISS_MS,
  consumeGlassFallbackNotice,
  dismissGlassFallbackNotice,
  getGlassFallbackNotice,
  registerGlassFallbackNoticeListener,
  reportGlassFallback,
  type GlassFallbackNoticeListener,
  type GlassSurfaceMode,
} from '../../components/GlassSurface';
export { GLASS_FALLBACK_AUTO_DISMISS_MS };
import {
  GLASS_BLUR_SOFTWARE_AREA_MAX_PX,
  computeGlassAreaPx,
  resolveWindowGlassMode,
  type WindowChromeConfig,
} from '../../contracts/window';
import { destinations, isPrimary } from '../../layouts/Chrome';
import type { Dest } from '../../router/routes';
import { NARROW_BREAKPOINT, edgeMargin } from '../../theme/tokens';

export function chromeLayout(
  width: number,
  height: number,
  safeInsets: readonly [number, number, number, number],
  primary: boolean,
  mini: boolean,
  fullscreen: boolean,
  selector = false,
) {
  const [top, right, bottom, left] = safeInsets;
  const narrow = width <= NARROW_BREAKPOINT;
  const reserve = primary && narrow && !fullscreen ? 92 : 0;
  const bar = mini && !fullscreen ? 84 : 0;
  return {
    narrow,
    split: fullscreen && !selector && width >= 960,
    bottom: bottom + reserve,
    mini: bar,
    availableWidth: Math.max(0, width - left - right),
    availableHeight: Math.max(0, height - top - bottom - reserve - bar),
  };
}

// Floating controls never shorten the scroll viewport. The end padding
// belongs to the content, so covers can pass underneath the glass.
export function pageFrame(
  s: import('../../contracts/sections').PageInput,
  page: { view: string; wide: boolean; sticky?: boolean },
) {
  const { w, h, fullscreen, route } = s;
  const primary = isPrimary(route);
  const flush = fullscreen || page.view === 'watch' || page.sticky;
  const edge = flush ? 0 : edgeMargin(w);
  const rail = primary && w > NARROW_BREAKPOINT && !fullscreen ? 60 + edge : 0;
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

export interface DockRect {
  readonly x: number;
  readonly y: number;
  readonly width: number;
  readonly height: number;
}

export interface DockGeometry {
  readonly track: DockRect;
  readonly search: DockRect;
  readonly mini: DockRect;
  readonly phone: boolean;
  readonly buttons: readonly [DockRect, DockRect, DockRect, DockRect];
}

export interface MiniPlayerProjection {
  readonly visible: boolean;
  readonly dormant: boolean;
  readonly title: string;
  readonly author: string;
  readonly coverAsset: string;
  readonly paused: boolean;
  readonly ended: boolean;
  readonly loading: boolean;
  readonly error: boolean;
  readonly canNext: boolean;
  readonly canPrev: boolean;
  readonly queue: boolean;
  readonly sleepMode: boolean;
  readonly sleepLabel?: string | undefined;
  readonly sleepRemainingMinutes?: number | null | undefined;
  readonly sleepFading: boolean;
  readonly bufferedMs?: number | undefined;
  readonly positionMs: number;
  readonly durationMs: number;
  readonly coarse: boolean;
}

export interface ChromeSyncInput {
  readonly width: number;
  readonly height: number;
  readonly dpr: number;
  readonly safeTop: number;
  readonly safeRight: number;
  readonly safeBottom: number;
  readonly safeLeft: number;
  readonly dark: boolean;
  readonly reduced: boolean;
  readonly gpu: boolean;
  readonly glassMode: string | null | undefined;
  readonly route: string;
  readonly fromRoute: string | null;
  readonly fullscreen: boolean;
  readonly unread: number;
  readonly pageScrollable: boolean;
  readonly mini: MiniPlayerProjection | null;
  readonly nowMs: number;
}

export interface NavInspectSnapshot {
  readonly tracking: boolean;
  readonly selection: number;
  readonly position: number;
  readonly lift: number;
  readonly shown: number;
}

export interface NavGestureState {
  readonly tracking: boolean;
  readonly dragging: boolean;
  readonly inside: boolean;
  readonly livePosition: number | null;
  readonly targetPosition: number;
  readonly targetLift: number;
  readonly revision: number;
}

export interface ChromeStore {
  readonly layout: Accessor<ReturnType<typeof chromeLayout>>;
  readonly width: Accessor<number>;
  readonly height: Accessor<number>;
  readonly dpr: Accessor<number>;
  readonly safeTop: Accessor<number>;
  readonly safeRight: Accessor<number>;
  readonly safeBottom: Accessor<number>;
  readonly safeLeft: Accessor<number>;
  readonly safeInsets: Accessor<readonly [number, number, number, number]>;
  readonly dark: Accessor<boolean>;
  readonly reduced: Accessor<boolean>;
  readonly gpu: Accessor<boolean>;
  readonly route: Accessor<string>;
  readonly fromRoute: Accessor<string | null>;
  readonly fullscreen: Accessor<boolean>;
  readonly unread: Accessor<number>;
  readonly pageScrollable: Accessor<boolean>;
  readonly mini: Accessor<MiniPlayerProjection | null>;
  readonly nowMs: Accessor<number>;
  readonly synced: Accessor<boolean>;
  readonly dock: Accessor<DockGeometry>;
  readonly chromeConfig: Accessor<WindowChromeConfig>;
  readonly glassMode: Accessor<GlassSurfaceMode>;
  readonly glassFallbackNotice: Accessor<string | null>;
  readonly navLight: Accessor<boolean>;
  readonly separateSearch: Accessor<boolean>;
  readonly navEnabled: Accessor<boolean>;
  readonly selectedIndex: Accessor<number>;
  readonly navGesture: Accessor<NavGestureState>;
  readonly navTracking: Accessor<boolean>;
  readonly navDragging: Accessor<boolean>;
  readonly gestureCancelEpoch: Accessor<number>;
  sync(input: ChromeSyncInput): void;
  resolveGlassModeForArea(width: number, height: number): GlassSurfaceMode;
  reportGlassFallback(requested: GlassSurfaceMode, effective: GlassSurfaceMode): string | null;
  dismissGlassFallbackNotice(): void;
  consumeGlassFallbackNotice(): string | null;
  onGlassFallbackNotice(listener: GlassFallbackNoticeListener): () => void;
  setPageScrollable(scrollable: boolean): void;
  cancelAllGestures(): void;
  beginNavDrag(
    tabIndex: number | null,
    x: number,
    y: number,
    dock: Pick<DockGeometry, 'track' | 'phone' | 'buttons'>,
  ): void;
  moveNavDrag(x: number, y: number): void;
  endNavDrag(x: number, y: number, isTap: boolean): Dest | null;
  cancelNavDrag(): void;
}

const TRACK_PAD_DP = 6;
const DRAG_THRESHOLD_DP = 6;
const BLUR_SOFTWARE_AREA_MAX_PX = GLASS_BLUR_SOFTWARE_AREA_MAX_PX;

function clamp(v: number, lo: number, hi: number): number {
  return Math.max(lo, Math.min(hi, v));
}

function nonNegative(v: number): number {
  return Number.isFinite(v) && v > 0 ? v : 0;
}

/**
 * Pure safe-area-aware geometry shared by the floating navigation rail, independent
 * search button, and mini player. 1:1 aligned with `src/chrome.rs::Dock::at`.
 */
export function computeDockGeometry(
  w: number,
  h: number,
  safe: readonly [number, number, number, number],
  primary: boolean,
): DockGeometry {
  const safeTop = nonNegative(safe[0]);
  const safeRight = nonNegative(safe[1]);
  const safeBottom = nonNegative(safe[2]);
  const safeLeft = nonNegative(safe[3]);

  const phone = w <= NARROW_BREAKPOINT;
  const bottom = h - safeBottom - 20;
  const available = Math.max(1, w - safeLeft - safeRight);
  const length = Math.max(1, Math.min(308, phone ? available - 16 : bottom - safeTop));
  const d = Math.min(60, length / 5);
  const gap = Math.min(12, length * 0.04);
  const len = length - d - gap;

  let track: DockRect;
  let search: DockRect;
  let mini: DockRect;

  if (phone) {
    const x = safeLeft + (available - length) / 2;
    const y = bottom - d;
    track = { x, y, width: len, height: d };
    search = { x: x + len + gap, y, width: d, height: d };
    mini = { x, y: (primary ? y - 12 : bottom) - 72, width: length, height: 72 };
  } else {
    const edge = edgeMargin(w);
    const x = safeLeft + edge;
    const y = safeTop + Math.max(0, (h - safeBottom - safeTop - length) / 2);
    track = { x, y, width: d, height: len };
    search = { x, y: y + len + gap, width: d, height: d };
    const miniWidth = clamp(available - 2 * (edge + (primary ? 76 : 0)), 1, 688);
    mini = {
      x: safeLeft + (available - miniWidth) / 2,
      y: bottom - 64,
      width: miniWidth,
      height: 64,
    };
  }

  const span = phone ? track.width : track.height;
  const step = (span - TRACK_PAD_DP * 2) / 4;
  const makeButton = (index: number): DockRect => {
    const start = TRACK_PAD_DP + index * step;
    return phone
      ? { x: track.x + start, y: track.y, width: step, height: track.height }
      : { x: track.x, y: track.y + start, width: track.width, height: step };
  };

  return {
    track,
    search,
    mini,
    phone,
    buttons: [makeButton(0), makeButton(1), makeButton(2), makeButton(3)],
  };
}

/**
 * Resolves the effective glass material tier from user preference, GPU availability,
 * and backdrop pixel area. 1:1 aligned with `src/glass.rs::mode`.
 */
export function resolveGlassMode(
  pref: string | null | undefined,
  gpu: boolean,
  areaPx: number,
): GlassSurfaceMode {
  switch (pref) {
    case 'liquid':
      return 'liquid';
    case 'liquidPerformance':
      return 'performance';
    case 'blur':
      return 'blur';
    case 'tint':
      return 'tint';
    default:
      if (gpu) return 'liquid';
      if (areaPx <= BLUR_SOFTWARE_AREA_MAX_PX) return 'blur';
      return 'tint';
  }
}

interface NavGrab extends Pick<DockGeometry, 'track' | 'phone' | 'buttons'> {
  readonly originX: number;
  readonly originY: number;
  readonly index: number;
  dragging: boolean;
}

function grabAxis(track: DockRect, phone: boolean, x: number, y: number): number {
  return phone ? x - track.x : y - track.y;
}

export function navPosition(
  dock: Pick<DockGeometry, 'phone' | 'buttons'>,
  x: number,
  y: number,
): number {
  const [first, second] = dock.buttons;
  const center = (b: DockRect) => (dock.phone ? b.x + b.width / 2 : b.y + b.height / 2);
  return clamp(
    ((dock.phone ? x : y) - center(first)) / Math.max(1, center(second) - center(first)),
    0,
    3,
  );
}

function grabContains(track: DockRect, phone: boolean, x: number, y: number): boolean {
  // Slight cross-axis forgiveness, strictly excluding the independent search button.
  const dx = phone ? 4 : 16;
  const dy = phone ? 16 : 4;
  return (
    x >= track.x - dx &&
    x <= track.x + track.width + dx &&
    y >= track.y - dy &&
    y <= track.y + track.height + dy
  );
}

function sameRect(a: DockRect, b: DockRect): boolean {
  return a.x === b.x && a.y === b.y && a.width === b.width && a.height === b.height;
}

function sameDock(a: DockGeometry, b: DockGeometry): boolean {
  return (
    a.phone === b.phone &&
    sameRect(a.track, b.track) &&
    sameRect(a.search, b.search) &&
    sameRect(a.mini, b.mini)
  );
}

function sameMini(a: MiniPlayerProjection | null, b: MiniPlayerProjection | null): boolean {
  if (a === b) return true;
  if (a === null || b === null) return false;
  return (
    a.visible === b.visible &&
    a.dormant === b.dormant &&
    a.title === b.title &&
    a.author === b.author &&
    a.coverAsset === b.coverAsset &&
    a.paused === b.paused &&
    a.ended === b.ended &&
    a.loading === b.loading &&
    a.error === b.error &&
    a.canNext === b.canNext &&
    a.canPrev === b.canPrev &&
    a.queue === b.queue &&
    a.sleepMode === b.sleepMode &&
    a.sleepLabel === b.sleepLabel &&
    a.sleepRemainingMinutes === b.sleepRemainingMinutes &&
    a.sleepFading === b.sleepFading &&
    a.positionMs === b.positionMs &&
    a.durationMs === b.durationMs &&
    a.coarse === b.coarse
  );
}

function primaryTabIndex(route: string): number {
  for (let i = 0; i < destinations.length; i++) {
    if (destinations[i] === route) return i;
  }
  return -1;
}

export interface ChromeStoreOptions {
  readonly glassFallbackAutoDismissMs?: number | undefined;
}

export function createChromeStore(
  initial?: ChromeSyncInput,
  options?: ChromeStoreOptions,
): ChromeStore {
  const autoDismissMs = Math.max(
    0,
    options?.glassFallbackAutoDismissMs ?? GLASS_FALLBACK_AUTO_DISMISS_MS,
  );
  let fallbackShownAtMs: number | null = null;
  let fallbackShownNotice: string | null = null;
  const widthSig = signal(390);
  const heightSig = signal(844);
  const dprSig = signal(1);
  const safeTopSig = signal(0);
  const safeRightSig = signal(0);
  const safeBottomSig = signal(0);
  const safeLeftSig = signal(0);
  const darkSig = signal(false);
  const reducedSig = signal(false);
  const gpuSig = signal(true);
  const glassPrefSig = signal<string | null | undefined>(null);
  const routeSig = signal<string>('home');
  const fromRouteSig = signal<string | null>(null);
  const fullscreenSig = signal(false);
  const unreadSig = signal(0);
  const pageScrollableSig = signal(true);
  const miniSig = signal<MiniPlayerProjection | null>(null);
  const nowMsSig = signal(0);
  const syncedSig = signal(false);

  const selectedSig = signal(0);
  const plainBackdropSig = signal(false);
  const gestureCancelEpochSig = signal(0);

  let grab: NavGrab | null = null;
  let gestureRev = 0;
  let hasSyncedPrimary = false;

  const gestureSig = signal<NavGestureState>({
    tracking: false,
    dragging: false,
    inside: false,
    livePosition: null,
    targetPosition: 0,
    targetLift: 0,
    revision: 0,
  });

  const width: Accessor<number> = () => widthSig();
  const height: Accessor<number> = () => heightSig();
  const dpr: Accessor<number> = () => dprSig();
  const safeTop: Accessor<number> = () => safeTopSig();
  const safeRight: Accessor<number> = () => safeRightSig();
  const safeBottom: Accessor<number> = () => safeBottomSig();
  const safeLeft: Accessor<number> = () => safeLeftSig();
  const dark: Accessor<boolean> = () => darkSig();
  const reduced: Accessor<boolean> = () => reducedSig();
  const gpu: Accessor<boolean> = () => gpuSig();
  const route: Accessor<string> = () => routeSig();
  const fromRoute: Accessor<string | null> = () => fromRouteSig();
  const fullscreen: Accessor<boolean> = () => fullscreenSig();
  const unread: Accessor<number> = () => unreadSig();
  const pageScrollable: Accessor<boolean> = () => pageScrollableSig();
  const mini: Accessor<MiniPlayerProjection | null> = () => miniSig();
  const nowMs: Accessor<number> = () => nowMsSig();
  const synced: Accessor<boolean> = () => syncedSig();
  const selectedIndex: Accessor<number> = () => selectedSig();
  const navGesture: Accessor<NavGestureState> = () => gestureSig();
  const gestureCancelEpoch: Accessor<number> = () => gestureCancelEpochSig();

  const safeInsets = computed<readonly [number, number, number, number]>((prev) => {
    const t = safeTopSig();
    const r = safeRightSig();
    const b = safeBottomSig();
    const l = safeLeftSig();
    if (prev !== undefined && prev[0] === t && prev[1] === r && prev[2] === b && prev[3] === l) {
      return prev;
    }
    return [t, r, b, l] as const;
  });

  const navEnabled = computed<boolean>(() => isPrimary(routeSig()) && !fullscreenSig());

  const layout = computed(() =>
    chromeLayout(
      widthSig(),
      heightSig(),
      safeInsets(),
      navEnabled(),
      miniSig()?.visible === true,
      fullscreenSig(),
    ),
  );
  const dock = computed<DockGeometry>((prev) => {
    const next = computeDockGeometry(widthSig(), heightSig(), safeInsets(), navEnabled());
    if (prev !== undefined && sameDock(prev, next)) {
      return prev;
    }
    return next;
  });

  const chromeConfig = computed<WindowChromeConfig>((prev) => {
    const nextPref = glassPrefSig();
    const nextGpu = gpuSig();
    if (prev !== undefined && prev.glassMode === nextPref && prev.gpu === nextGpu) {
      return prev;
    }
    return { glassMode: nextPref, gpu: nextGpu };
  });

  const resolveGlassModeForArea = (plateWidth: number, plateHeight: number): GlassSurfaceMode =>
    resolveWindowGlassMode(chromeConfig(), computeGlassAreaPx(plateWidth, plateHeight, dprSig()));

  const glassMode = computed<GlassSurfaceMode>(() => {
    const d = dock();
    return resolveGlassModeForArea(d.track.width, d.track.height);
  });

  const glassFallbackNotice = computed<string | null>(() => {
    const raw = getGlassFallbackNotice();
    if (raw === null) {
      fallbackShownAtMs = null;
      fallbackShownNotice = null;
      return null;
    }
    const now = nowMsSig();
    if (untrack(syncedSig)) {
      if (fallbackShownNotice !== raw || fallbackShownAtMs === null) {
        fallbackShownNotice = raw;
        fallbackShownAtMs = now;
      } else if (now < fallbackShownAtMs) {
        fallbackShownAtMs = now;
      } else if (now - fallbackShownAtMs >= autoDismissMs) {
        return null;
      }
    }
    return raw;
  });

  const navLight = computed<boolean>(() => {
    if (darkSig()) return false;
    const phone = widthSig() <= NARROW_BREAKPOINT;
    if (!phone) return true;
    return plainBackdropSig();
  });

  const separateSearch = computed<boolean>(() => {
    const current = routeSig();
    return current === 'search' || (isPrimary(current) && fromRouteSig() === 'search');
  });

  const navTracking = computed<boolean>(() => gestureSig().tracking);
  const navDragging = computed<boolean>(() => gestureSig().dragging);

  function publishGesture(next: Omit<NavGestureState, 'revision'>): void {
    gestureRev += 1;
    gestureSig({ ...next, revision: gestureRev });
  }

  function cancelNavDrag(): void {
    if (grab === null) return;
    grab = null;
    publishGesture({
      tracking: false,
      dragging: false,
      inside: false,
      livePosition: null,
      targetPosition: untrack(selectedSig),
      targetLift: 0,
    });
  }

  function cancelAllGestures(): void {
    batch(() => {
      cancelNavDrag();
      gestureCancelEpochSig(untrack(gestureCancelEpochSig) + 1);
    });
  }

  function beginNavDrag(
    tabIndex: number | null,
    x: number,
    y: number,
    dock: Pick<DockGeometry, 'track' | 'phone' | 'buttons'>,
  ): void {
    if (!untrack(navEnabled)) return;
    const computedIdx = clamp(Math.round(navPosition(dock, x, y)), 0, 3);
    const resolvedIdx =
      tabIndex !== null && Number.isInteger(tabIndex) && tabIndex >= 0 && tabIndex <= 3
        ? tabIndex
        : computedIdx;
    grab = {
      track: dock.track,
      phone: dock.phone,
      buttons: dock.buttons,
      originX: x,
      originY: y,
      index: resolvedIdx,
      dragging: false,
    };
    publishGesture({
      tracking: true,
      dragging: false,
      inside: true,
      livePosition: null,
      targetPosition: resolvedIdx,
      targetLift: 1,
    });
  }

  function moveNavDrag(x: number, y: number): void {
    if (grab === null) return;
    const selected = untrack(selectedSig);
    if (!grabContains(grab.track, grab.phone, x, y)) {
      publishGesture({
        tracking: true,
        dragging: grab.dragging,
        inside: false,
        livePosition: null,
        targetPosition: selected,
        targetLift: 0,
      });
      return;
    }
    const delta = Math.abs(
      grabAxis(grab.track, grab.phone, x, y) -
        grabAxis(grab.track, grab.phone, grab.originX, grab.originY),
    );
    if (delta > DRAG_THRESHOLD_DP) {
      grab.dragging = true;
    }
    if (grab.dragging) {
      const pos = navPosition(grab, x, y);
      publishGesture({
        tracking: true,
        dragging: true,
        inside: true,
        livePosition: pos,
        targetPosition: pos,
        targetLift: 1,
      });
    } else {
      publishGesture({
        tracking: true,
        dragging: false,
        inside: true,
        livePosition: null,
        targetPosition: grab.index,
        targetLift: 1,
      });
    }
  }

  function endNavDrag(x: number, y: number, isTap: boolean): Dest | null {
    const g = grab;
    if (g === null) return null;
    grab = null;

    const selected = untrack(selectedSig);
    const enabled = untrack(navEnabled);
    const targetIdx = isTap ? g.index : clamp(Math.round(navPosition(g, x, y)), 0, 3);
    const inside = grabContains(g.track, g.phone, x, y);
    const valid = enabled && inside && (isTap || (g.dragging && targetIdx !== selected));

    if (!valid) {
      publishGesture({
        tracking: false,
        dragging: false,
        inside: false,
        livePosition: null,
        targetPosition: selected,
        targetLift: 0,
      });
      return null;
    }

    publishGesture({
      tracking: false,
      dragging: false,
      inside: false,
      livePosition: null,
      targetPosition: targetIdx,
      targetLift: 0,
    });
    return destinations[targetIdx] ?? null;
  }

  function sync(input: ChromeSyncInput): void {
    const nextWidth = Math.max(1, Number.isFinite(input.width) ? input.width : 390);
    const nextHeight = Math.max(1, Number.isFinite(input.height) ? input.height : 844);
    const nextDpr = Number.isFinite(input.dpr) && input.dpr > 0 ? input.dpr : 1;
    const nextSafeTop = nonNegative(input.safeTop);
    const nextSafeRight = nonNegative(input.safeRight);
    const nextSafeBottom = nonNegative(input.safeBottom);
    const nextSafeLeft = nonNegative(input.safeLeft);
    const nextDark = Boolean(input.dark);
    const nextReduced = Boolean(input.reduced);
    const nextGpu = Boolean(input.gpu);
    const nextGlassMode = input.glassMode;
    const nextRoute = input.route;
    const nextFromRoute = input.fromRoute;
    const nextFullscreen = Boolean(input.fullscreen);
    const nextUnread = Math.max(0, Number.isFinite(input.unread) ? Math.trunc(input.unread) : 0);
    const nextScrollable = Boolean(input.pageScrollable);
    const nextMini = input.mini;
    const nextNowMs = Number.isFinite(input.nowMs) ? input.nowMs : 0;

    const nextEnabled = isPrimary(nextRoute) && !nextFullscreen;
    const nextIdx = nextEnabled ? primaryTabIndex(nextRoute) : -1;

    batch(() => {
      if (untrack(widthSig) !== nextWidth) widthSig(nextWidth);
      if (untrack(heightSig) !== nextHeight) heightSig(nextHeight);
      if (untrack(dprSig) !== nextDpr) dprSig(nextDpr);
      if (untrack(safeTopSig) !== nextSafeTop) safeTopSig(nextSafeTop);
      if (untrack(safeRightSig) !== nextSafeRight) safeRightSig(nextSafeRight);
      if (untrack(safeBottomSig) !== nextSafeBottom) safeBottomSig(nextSafeBottom);
      if (untrack(safeLeftSig) !== nextSafeLeft) safeLeftSig(nextSafeLeft);
      if (untrack(darkSig) !== nextDark) darkSig(nextDark);
      if (untrack(reducedSig) !== nextReduced) reducedSig(nextReduced);
      if (untrack(gpuSig) !== nextGpu) gpuSig(nextGpu);
      if (untrack(glassPrefSig) !== nextGlassMode) glassPrefSig(nextGlassMode);
      if (untrack(routeSig) !== nextRoute) routeSig(nextRoute);
      if (untrack(fromRouteSig) !== nextFromRoute) fromRouteSig(nextFromRoute);
      if (untrack(fullscreenSig) !== nextFullscreen) fullscreenSig(nextFullscreen);
      if (untrack(unreadSig) !== nextUnread) unreadSig(nextUnread);
      if (untrack(pageScrollableSig) !== nextScrollable) pageScrollableSig(nextScrollable);
      if (!sameMini(untrack(miniSig), nextMini)) miniSig(nextMini);
      const rawFallback = untrack(getGlassFallbackNotice);
      if (rawFallback === null) {
        fallbackShownAtMs = null;
        fallbackShownNotice = null;
      } else {
        const wasSynced = untrack(syncedSig);
        if (fallbackShownNotice !== rawFallback || fallbackShownAtMs === null) {
          fallbackShownNotice = rawFallback;
          fallbackShownAtMs = wasSynced ? untrack(nowMsSig) : nextNowMs;
        } else if (nextNowMs < fallbackShownAtMs) {
          fallbackShownAtMs = nextNowMs;
        }
        if (nextNowMs - fallbackShownAtMs >= autoDismissMs) {
          dismissGlassFallbackNotice();
          fallbackShownAtMs = null;
          fallbackShownNotice = null;
        }
      }
      if (untrack(nowMsSig) !== nextNowMs) nowMsSig(nextNowMs);

      if (!nextEnabled) {
        cancelNavDrag();
        if (!hasSyncedPrimary) {
          const fallbackPlain = untrack(selectedSig) >= 2 || !nextScrollable;
          if (untrack(plainBackdropSig) !== fallbackPlain) plainBackdropSig(fallbackPlain);
        }
      } else if (nextIdx >= 0) {
        hasSyncedPrimary = true;
        const prevSelected = untrack(selectedSig);
        if (prevSelected !== nextIdx) {
          cancelNavDrag();
          selectedSig(nextIdx);
        }
        if (grab === null && untrack(gestureSig).targetPosition !== nextIdx) {
          publishGesture({
            tracking: false,
            dragging: false,
            inside: false,
            livePosition: null,
            targetPosition: nextIdx,
            targetLift: 0,
          });
        }
        const nextPlain = nextIdx >= 2 || !nextScrollable;
        if (untrack(plainBackdropSig) !== nextPlain) {
          plainBackdropSig(nextPlain);
        }
      }

      if (!untrack(syncedSig)) {
        syncedSig(true);
      }
    });
  }

  function setPageScrollable(scrollable: boolean): void {
    const nextScrollable = Boolean(scrollable);
    batch(() => {
      if (untrack(pageScrollableSig) !== nextScrollable) {
        pageScrollableSig(nextScrollable);
      }
      if (untrack(navEnabled) || !hasSyncedPrimary) {
        const nextPlain = untrack(selectedSig) >= 2 || !nextScrollable;
        if (untrack(plainBackdropSig) !== nextPlain) {
          plainBackdropSig(nextPlain);
        }
      }
    });
  }

  if (initial !== undefined) {
    sync(initial);
  }

  return {
    layout,
    width,
    height,
    dpr,
    safeTop,
    safeRight,
    safeBottom,
    safeLeft,
    safeInsets,
    dark,
    reduced,
    gpu,
    route,
    fromRoute,
    fullscreen,
    unread,
    pageScrollable,
    mini,
    nowMs,
    synced,
    dock,
    chromeConfig,
    glassMode,
    glassFallbackNotice,
    navLight,
    separateSearch,
    navEnabled,
    selectedIndex,
    navGesture,
    navTracking,
    navDragging,
    gestureCancelEpoch,
    sync,
    resolveGlassModeForArea,
    reportGlassFallback(requested, effective) {
      const notice = reportGlassFallback(requested, effective);
      if (notice !== null) {
        fallbackShownNotice = notice;
        fallbackShownAtMs = untrack(syncedSig) ? untrack(nowMsSig) : null;
      }
      return notice;
    },
    dismissGlassFallbackNotice() {
      fallbackShownAtMs = null;
      fallbackShownNotice = null;
      dismissGlassFallbackNotice();
    },
    consumeGlassFallbackNotice() {
      fallbackShownAtMs = null;
      fallbackShownNotice = null;
      return consumeGlassFallbackNotice();
    },
    onGlassFallbackNotice(listener) {
      return registerGlassFallbackNoticeListener(listener);
    },
    setPageScrollable,
    cancelAllGestures,
    beginNavDrag,
    moveNavDrag,
    endNavDrag,
    cancelNavDrag,
  };
}
