import { batch, computed, flushAll, Show, signal, type Scope } from '@lim/signals-runtime';
import type { NodeHandle, SlotHandle } from '@lim/ui-core';
import { NativePart, VirtualList } from '../components/VirtualList';
import { RetryCard } from '../components/RetryCard';
import { colors } from '../theme/layout';
import { IconButton } from '../components/IconButton';
import { LimNode, fixed } from '@lim/signals-runtime';
import { HitMode, taffy } from '@lim/ui-core';
import { screen } from '../theme/layout';
import { template, type WidgetTree } from '../contracts/sections';
import { compose, isNativePage, mountNativePage } from '../router/pages';
import type { InteractionRegistry } from '@lim/signals-widgets';
import type { ShellState } from './Shell';

type Motion = { matrix: SlotHandle<'matrix'>; alpha: SlotHandle<'scalar'> };
type Address = ShellState & { viewportHeight: number; failed: boolean; generation: string };

// A committed section owns exactly one empty attachment. Never cache a VM
// handle beyond its scope or reuse another screen's native binding.
export function MainLayout(
  scope: Scope,
  dark: () => boolean,
  reduced: () => boolean,
  binding: () => import('../contracts/sections').BoundPage | undefined,
  interactions: InteractionRegistry,
) {
  let entrance: Motion | null | undefined;
  let activeNativeSync: ((input: Address) => void) | undefined;
  const address = signal<Address | null>(null);
  // Navigation can switch owners before the outgoing tree has been captured.
  // Observe only the binding committed with this address under the engine lease.
  const committed = signal<ReturnType<typeof binding>>(undefined);
  const nativeRoute = computed(() => {
    const r = address()?.route;
    return r !== undefined && isNativePage(r) ? r : null;
  });
  const plan = computed(() => {
    const value = address();
    return value ? compose({ ...value, ...committed()?.project() }) : null;
  });
  const scrolling = computed(() => plan()?.surface === 'scroll');
  const legacyScrolling = computed(() => nativeRoute() === null && scrolling());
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
            : row.kind === 'packageSection'
              ? 'plugin.' + row.part.kind
              : row.kind === 'search' || row.kind === 'shelf'
                ? row.widget.kind
                : row.kind;
      const ordinal = seen.get(type) ?? 0;
      seen.set(type, ordinal + 1);
      return { key: current?.route + '/' + type + '/' + ordinal, kind: type, row };
    });
  });
  const mounts = new Map<string, NodeHandle>();
  const positions = new Map<string, unknown>();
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
        position: (owner, key, handle) => {
          positions.set(key, handle);
          owner.onCleanup(() => {
            if (positions.get(key) === handle) positions.delete(key);
          });
        },
        scope,
        state: () => address()!,
        plan: () => plan()!,
        items: rows,
        widget: part,
        named: (kind) => part(address()!.route + '/' + kind + '/0'),
        transition: (...children) =>
          LimNode(
            {
              style: fixed(screen),
              visual: fixed({
                hit: HitMode.PassThroughSelf,
                ...(entrance && { transform: entrance.matrix, layer: { opacity: entrance.alpha } }),
              }),
            },
            ...children,
          ),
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
      const mountedPage = mountNativePage(owner, route(), {
        address: () => address()!,
        dark,
        reduced,
        interactions,
      });
      if (!mountedPage) return null;
      const sync = mountedPage.sync;
      activeNativeSync = sync;
      owner.onCleanup(() => {
        if (activeNativeSync === sync) activeNativeSync = undefined;
      });
      return mountedPage.node;
    },
  });
  const body = VirtualList(scope, {
    children: page,
    height: () => address()?.viewportHeight ?? 1,
    scrolling: legacyScrolling,
    capture: (node) => {
      viewport = node;
    },
    footer: failure,
  });
  const back = Show({
    when: () => scrolling() && address()?.snapshot?.bar,
    children: () =>
      IconButton({
        rect: () => {
          const p = address()!,
            frame = p.snapshot?.frame;
          const x = Math.max((frame?.x ?? 0) - 10, p.safeLeft ?? 0);
          const width = Math.max(0, Math.min(44, (p.w - (p.safeRight ?? 0) - x - 16) / 2));
          return { x, y: (frame?.top ?? 0) + 4, width, height: 44 };
        },
        bind: bind('back'),
      }),
  });
  const nodes = [
    part('backdrop'),
    body.node,
    nativePage,
    Show({ when: scrolling, children: () => part('header') }),
    back,
    Show({ when: () => plan()?.pinned, keyed: true, children: (_, kind) => part('@' + kind()) }),
    part('foreground'),
  ];
  function present(input: Address, motion?: Motion | null) {
    entrance = motion;
    batch(() => {
      const incoming = binding();
      incoming?.receive?.(input.snapshot);
      committed(incoming);
      address(input);
      if (isNativePage(input.route)) {
        activeNativeSync?.(input);
      }
    });
    flushAll();
    const view = plan();
    if (!view) throw new Error('Missing current page');
    const outlets = Object.fromEntries(
      Array.from(mounts)
        .filter(([key]) => key.startsWith('@'))
        .map(([key, node]) => [key.slice(1), node]),
    );
    return {
      view,
      outlets,
      positions: Object.fromEntries(positions),
      backdrop: mounted('backdrop'),
      foreground: mounted('foreground'),
      header: mounts.get('header'),
      back: mounts.get('back'),
      failure: retry && {
        button: mounted('retry'),
        message: mounted('message'),
        offset: retry.offset,
      },
      viewport,
      offset: body.offset,
      children: rows().map((item) => mounted(item.key)),
    };
  }
  return { nodes, present, foreground: () => mounted('foreground') };
}
