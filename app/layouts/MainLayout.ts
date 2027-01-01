import {
  batch,
  computed,
  fixed,
  flushAll,
  LimNode,
  Show,
  signal,
  type Scope,
} from '@lim/signals-runtime';
import { HitMode, type NodeHandle, type SlotHandle } from '@lim/ui-core';
import { TopBar } from './TopBar';
import { screen } from '../theme/layout';
import {
  mountNativePage,
  nativePageComposition,
  nativePageMeta,
  resolveNativeRoute,
} from '../router/pages';
import type { InteractionRegistry } from '@lim/signals-widgets';
import { resolveWindowSafeInsets } from '../contracts/window';
import type { DomainStores } from '../stores/domains';
import type { ShellState } from './Shell';

type Address = ShellState & {
  viewportHeight: number;
  failed: boolean;
  loadFailure?: import('../contracts/loadFailure').LoadFailure | null | undefined;
  generation: string;
};

/**
 * Pure TS Signals main page viewport (`MainLayout`).
 *
 * All 24/24 application routes mount declaratively through `mountNativePage`,
 * with zero `WidgetTree`, `Plan.rows`, `NativePart`, `LegacyScrollPlane`, or `compose()`.
 */
export function MainLayout(
  scope: Scope,
  dark: () => boolean,
  reduced: () => boolean,
  interactions: InteractionRegistry,
  stores: DomainStores,
  readingAlphaSlot?: SlotHandle<'scalar'> | undefined,
) {
  let activeNativeRoute: string | null = null;
  let activeNativeSync: ((input: Address) => void) | undefined;
  const address = signal<Address | null>(null);

  const nativeRoute = computed(() => {
    const current = address();
    return current ? resolveNativeRoute(current) : null;
  });
  const nativeMeta = computed(() => {
    const current = address();
    const route = nativeRoute();
    return current && route !== null ? nativePageMeta(route, current) : null;
  });

  let backdropNode: NodeHandle | undefined;
  let foregroundNode: NodeHandle | undefined;

  const backdrop = LimNode({
    style: fixed(screen),
    visual: fixed({ hit: HitMode.PassThroughSelf }),
    onMountNode: (node) => {
      backdropNode = node;
    },
    onUnmountNode: () => {
      backdropNode = undefined;
    },
  });

  const foreground = LimNode({
    style: fixed(screen),
    visual: fixed({ hit: HitMode.PassThroughSelf }),
    onMountNode: (node) => {
      foregroundNode = node;
    },
    onUnmountNode: () => {
      foregroundNode = undefined;
    },
  });

  const nativePage = Show({
    when: nativeRoute,
    keyed: true,
    children: (owner, route) => {
      const targetRoute = route();
      const mountedPage = mountNativePage(owner, targetRoute, {
        address: () => address()!,
        dark,
        reduced,
        interactions,
        stores,
        readingAlphaSlot,
      });
      if (!mountedPage) return null;
      const sync = mountedPage.sync;
      activeNativeRoute = targetRoute;
      activeNativeSync = sync;
      owner.onCleanup(() => {
        if (activeNativeSync === sync) {
          activeNativeRoute = null;
          activeNativeSync = undefined;
        }
      });
      return mountedPage.node;
    },
  });

  const topBar = TopBar(scope, {
    width: () => address()?.w ?? 0,
    safeTop: () => {
      const cur = address();
      return cur?.snapshot?.frame?.top ?? resolveWindowSafeInsets(cur).top;
    },
    safeLeft: () => resolveWindowSafeInsets(address()).left,
    safeRight: () => resolveWindowSafeInsets(address()).right,
    contentX: () => address()?.snapshot?.frame?.x ?? 0,
    title: () => nativeMeta()?.title ?? '',
    showBar: () => Boolean(nativeMeta()?.surface === 'scroll' && address()?.snapshot?.bar),
    showStatusFade: () =>
      Boolean(
        nativeMeta()?.surface === 'scroll' &&
        !address()?.snapshot?.bar &&
        nativeMeta()?.fade === true,
      ),
    dark,
    reduced,
    interactions,
  });

  const nodes = [backdrop, nativePage, topBar, foreground];

  function present(input: Address) {
    const nextNative = resolveNativeRoute(input);
    if (nextNative === null) {
      throw new Error(`Unknown route: ${input.route}`);
    }
    batch(() => {
      address(input);
      if (activeNativeRoute === nextNative) {
        activeNativeSync?.(input);
      }
    });
    flushAll();
    const view = nativePageComposition(nextNative, input);
    if (!backdropNode || !foregroundNode) {
      throw new Error('MainLayout backdrop/foreground not mounted');
    }
    return {
      view,
      backdrop: backdropNode,
      foreground: foregroundNode,
    };
  }

  return {
    nodes,
    present,
    foreground: () => {
      if (!foregroundNode) throw new Error('Unbound foreground');
      return foregroundNode;
    },
  };
}
