import { batch, computed, flushAll, Show, signal, type Scope } from '@lim/signals-runtime';
import type { NodeHandle } from '@lim/ui-core';
import { LegacyScrollPlane, NativePart } from './NativePart';
import { TopBar } from './TopBar';
import { RetryCard } from '../components/RetryCard';
import { colors } from '../theme/layout';
import { LimNode, fixed } from '@lim/signals-runtime';
import { HitMode, taffy } from '@lim/ui-core';
import { screen } from '../theme/layout';
import { template, type WidgetTree } from '../contracts/sections';
import {
  compose,
  mountNativePage,
  nativePageComposition,
  nativePageMeta,
  resolveNativeRoute,
} from '../router/pages';
import type { InteractionRegistry } from '@lim/signals-widgets';
import type { DomainStores } from '../stores/domains';
import type { ShellState } from './Shell';

type Address = ShellState & {
  viewportHeight: number;
  failed: boolean;
  loadFailure?: import('../contracts/loadFailure').LoadFailure | null | undefined;
  generation: string;
};

// A committed section owns exactly one empty attachment. Never cache a VM
// handle beyond its scope or reuse another screen's native binding.
export function MainLayout(
  scope: Scope,
  dark: () => boolean,
  reduced: () => boolean,
  binding: () => import('../contracts/sections').BoundPage | undefined,
  interactions: InteractionRegistry,
  stores: DomainStores,
) {
  let activeNativeRoute: string | null = null;
  let activeNativeSync: ((input: Address) => void) | undefined;
  const address = signal<Address | null>(null);
  // Navigation can switch owners before the outgoing tree has been captured.
  // Observe only the binding committed with this address under the engine lease.
  const committed = signal<ReturnType<typeof binding>>(undefined);
  const nativeRoute = computed(() => {
    const current = address();
    return current ? resolveNativeRoute(current) : null;
  });
  const nativeMeta = computed(() => {
    const current = address();
    const route = nativeRoute();
    return current && route !== null ? nativePageMeta(route, current) : null;
  });
  // Legacy `compose()` runs strictly for unmigrated M5/M6 pages (0 calls on M0–M4).
  const plan = computed(() => {
    const value = address();
    if (!value || nativeRoute() !== null) return null;
    return compose({ ...value, ...committed()?.project() });
  });
  const scrolling = computed(() => nativeRoute() !== null || plan()?.surface === 'scroll');
  const legacyScrolling = computed(() => nativeRoute() === null && plan()?.surface === 'scroll');
  const rows = computed(() => {
    const current = address();
    if (nativeRoute() !== null) return [];
    const seen = new Map<string, number>();
    return (plan()?.rows ?? []).map((row) => {
      const type =
        row.kind === 'profileNotice'
          ? 'notice.' + row.field
          : row.kind === 'groupList'
            ? 'groups.' + row.widget.part
            : row.kind;
      const ordinal = seen.get(type) ?? 0;
      seen.set(type, ordinal + 1);
      return { key: current?.route + '/' + type + '/' + ordinal, kind: type, row };
    });
  });
  const mounts = new Map<string, NodeHandle>();
  function bind(key: string) {
    return (node: NodeHandle) => {
      if (mounts.has(key)) throw new Error('Duplicate widget ' + key);
      mounts.set(key, node);
      return () => {
        if (mounts.get(key) === node) mounts.delete(key);
      };
    };
  }
  function part(key: string) {
    return NativePart(bind(key));
  }
  function mounted(key: string) {
    const node = mounts.get(key);
    if (!node) throw new Error('Unbound widget ' + key);
    return node;
  }
  let viewport: NodeHandle;
  let retry: ReturnType<typeof RetryCard> | undefined;
  const failure = Show({
    when: () => legacyScrolling() && address()?.failed,
    children: (s) => {
      const card = RetryCard(s, {
        width: () => address()?.snapshot?.frame?.width ?? 1,
        palette: () => (dark() ? colors.dark : colors.light),
        title: '加载失败',
        retry: '重试',
        bindRetry: bind('retry'),
        bindMessage: bind('message'),
      });
      retry = card;
      s.onCleanup(() => {
        if (card === retry) retry = undefined;
      });
      return card.node;
    },
  });
  const page = Show({
    when: () => (nativeRoute() === null ? address()?.route : false),
    keyed: true,
    children: (scope) => {
      const tree: WidgetTree = {
        dark,
        handle: (key) => {
          let detach: (() => void) | undefined;
          return {
            onMountNode: (node) => {
              detach = bind(key)(node);
            },
            onUnmountNode: () => detach?.(),
          };
        },
        scope,
        state: () => address()!,
        plan: () => plan()!,
        items: rows,
        widget: part,
        named: (kind) => part(address()!.route + '/' + kind + '/0'),
        group: (...children) =>
          LimNode(
            { style: fixed(screen), visual: fixed({ hit: HitMode.PassThroughSelf }) },
            ...children,
          ),
        outlet: (key) => part('@' + key),
        lane: (key, geometry, children) => {
          const t = taffy();
          let detach: (() => void) | undefined;
          return LimNode(
            {
              style: () => {
                const [x, y, width, height] = geometry();
                return {
                  ...screen,
                  inset: {
                    left: t.LengthPercentageAuto.length(x),
                    top: t.LengthPercentageAuto.length(y),
                  },
                  size: { width: t.Dimension.length(width), height: t.Dimension.length(height) },
                };
              },
              visual: fixed({ scroll: body.offset, clip: 'Children', hit: HitMode.Auto }),
              onMountNode: (node) => {
                detach = bind('@' + key)(node);
              },
              onUnmountNode: () => {
                detach?.();
              },
            },
            children,
          );
        },
      };
      return Show({
        when: () => plan()?.[template],
        keyed: true,
        children: (owner, render) => render()({ ...tree, scope: owner }),
      });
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
  const body = LegacyScrollPlane(scope, {
    children: page,
    height: () => address()?.viewportHeight ?? 1,
    scrolling: legacyScrolling,
    capture: (node) => {
      viewport = node;
    },
    footer: failure,
  });
  const topBar = TopBar(scope, {
    width: () => address()?.w ?? 0,
    safeTop: () => address()?.snapshot?.frame?.top ?? 0,
    safeLeft: () => address()?.safeLeft ?? 0,
    safeRight: () => address()?.safeRight ?? 0,
    contentX: () => address()?.snapshot?.frame?.x ?? 0,
    title: () => nativeMeta()?.title ?? plan()?.title ?? '',
    showBar: () => Boolean(scrolling() && address()?.snapshot?.bar),
    showStatusFade: () =>
      Boolean(scrolling() && !address()?.snapshot?.bar && (nativeMeta()?.fade ?? plan()?.fade)),
    dark,
    reduced,
    interactions,
  });
  const nodes = [
    part('backdrop'),
    body.node,
    nativePage,
    topBar,
    Show({ when: () => plan()?.pinned, keyed: true, children: (_, kind) => part('@' + kind()) }),
    part('foreground'),
  ];
  function present(input: Address) {
    const nextNative = resolveNativeRoute(input);
    batch(() => {
      if (nextNative === null) {
        const incoming = binding();
        incoming?.receive?.(input.snapshot);
        committed(incoming);
      } else {
        committed(undefined);
      }
      address(input);
      if (nextNative !== null && activeNativeRoute === nextNative) {
        activeNativeSync?.(input);
      }
    });
    flushAll();
    const view = nextNative !== null ? nativePageComposition(nextNative, input) : plan();
    if (!view) throw new Error('Missing current page');
    const outlets = Object.fromEntries(
      Array.from(mounts)
        .filter(([key]) => key.startsWith('@'))
        .map(([key, node]) => [key.slice(1), node]),
    );
    return {
      view,
      outlets,
      backdrop: mounted('backdrop'),
      foreground: mounted('foreground'),
      failure: retry && {
        button: mounted('retry'),
        message: mounted('message'),
        offset: retry.offset,
      },
      viewport,
      offset: body.offset,
      children: nextNative !== null ? [] : rows().map((item) => mounted(item.key)),
    };
  }
  return { nodes, present, foreground: () => mounted('foreground') };
}
