import { destinationIndex } from './Chrome';
import { pageFrame } from '../stores/chrome';
import { createTransitions } from '../stores/chrome/transitions';
export type { Transition } from './coverMotion';
import { hasCoverTexture, type Transition, type Rect } from './coverMotion';
import { DURATION } from '../theme/motion';
export { PAGE_MOTION as motion } from '../theme/motion';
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

export interface ShellState extends PageInput {
  measuringDestination?: boolean;
  toast?: string;
  sheets?: SheetResource[];
  sheetElapsedMs?: number;
  viewerAnchored?: boolean;
  chrome?: ChromeShellPayload | null;
  updateModal?: import('./UpdateModal').UpdateModalState | null;
  drawerData?: import('../contracts/drawer').PlayerDrawerProjection | null;
  drawerDownloadsData?: import('../contracts/downloads').DownloadsProjection | null;
  actionBanner?: import('../contracts/player').ActionBannerProjection | null;
  retryConfirm?: import('../contracts/player').RetryConfirmProjection | null;
  pendingInput?: import('../contracts/player').PendingHostInputProjection | null;
  commandPalette?: import('../contracts/player').CommandPaletteHostFacts | null;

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
  const transitions = createTransitions();
  const { animation } = transitions;
  // The poster and live frame share one rounded overlay. Both page copies
  // must stay hidden, including during the video crossfade.
  function hiddenAnchor(leaving: boolean) {
    return computed<{ rect: Rect; radius: number } | null>((last) => {
      const request = state().transition;
      if (!animation().kind.startsWith('cover-') || !request) return null;
      // With no texture, the real target alone owns the last active frame.
      if (!leaving && request.elapsedMs >= DURATION.spatial && !hasCoverTexture(request))
        return null;
      const rect = leaving ? request.from : request.to;
      if (!rect) return null;
      const radius = (leaving ? request.fromRadius : request.toRadius) ?? 0;
      return last && last.radius === radius && rect.every((value, i) => last.rect[i] === value)
        ? last
        : { rect, radius };
    });
  }
  const loading = computed(
    () => state().loading && !state().fullscreen && !animation().kind.startsWith('cover-'),
  );
  const reduced = computed(() => state().reduced);
  function viewportChanged(next: ShellState) {
    const before = state();
    return before.w !== next.w || before.h !== next.h || before.dpr !== next.dpr;
  }

  let automaticStart: number | undefined;
  function clearTransition(): void {
    automaticStart = undefined;
    batch(() => {
      transitions.clear();
      const cur = state();
      if (cur.transition || cur.compositeCover) {
        state({ ...cur, transition: null, compositeCover: false });
      }
    });
  }

  // Return the effective request for the shared native clock. Read displayed
  // geometry before publishing the new elapsed time, including on resize.
  function update(next: ShellState, now: number): ShellState {
    const before = state();
    const previous = page();
    const resized = viewportChanged(next);
    const target = resolvePage(next);
    const changed = previous.key !== target.key;
    if (
      next.transition !== undefined ||
      next.reduced ||
      next.fullscreen ||
      before.fullscreen ||
      resized
    ) {
      automaticStart = undefined;
    } else {
      const expired = automaticStart !== undefined && now - automaticStart >= DURATION.standard;
      if (expired) automaticStart = undefined;
      if (changed) automaticStart = expired || !transitions.animating() ? now : undefined;
      if (automaticStart !== undefined)
        next = {
          ...next,
          transition: { kind: 'page', elapsedMs: Math.max(0, now - automaticStart) },
        };
    }
    // The first resize pass measures the destination. Keep the outgoing
    // presentation and its actual clock until the second pass supplies 'to'.
    if (
      (resized || next.measuringDestination) &&
      !changed &&
      !next.reduced &&
      next.transition?.kind === 'none' &&
      before.transition &&
      before.transition.kind === animation().kind &&
      (before.transition.kind.startsWith('fullscreen-') ||
        before.transition.kind.startsWith('cover-'))
    ) {
      const held = {
        ...next,
        transition: {
          ...before.transition,
          elapsedMs: transitions.elapsed() ?? before.transition.elapsedMs,
        },
      };
      state(held);
      return held;
    }
    batch(() => {
      state(next);
      transitions.update(next, changed ? pageOrigin(before, previous, target) : undefined);
    });
    // Invisible anchors and missing artwork run on the ordinary page deadline.
    if (animation().kind === 'page' && next.transition?.kind.startsWith('cover-'))
      return { ...next, transition: { ...next.transition, kind: 'page' } };
    return next;
  }

  return {
    state: () => state(),
    update,
    clearTransition,
    transitionDirection: transitions.direction,
    transitionClipTop: () => transitions.clipTop() ?? state().top,
    bindTransitions: transitions.bindTransitions,
    viewportChanged,
    frame,
    view,
    dark,
    animation,
    compositeCover: transitions.compositeCover,
    pixelSize: computed(() => 1 / state().dpr),
    hiddenSource: hiddenAnchor(true),
    hiddenTarget: hiddenAnchor(false),
    reduced,
    animating: transitions.animating,
    loading,
    width: computed(() => state().w),
    height: computed(() => state().h),
    coarse: computed(() => state().coarse === true),
    imeHeight: computed(() => Math.max(0, Number(state().settings?.imeHeight) || 0)),
    lastImeHeight: computed(() => Math.max(0, Number(state().settings?.lastImeHeight) || 0)),
    top: computed(() => state().top),
    bottom: computed(() => state().bottom + state().mini),
    toast: computed(() => state().toast?.trim() || false),
  };
}

export type Shell = ReturnType<typeof createShell>;
