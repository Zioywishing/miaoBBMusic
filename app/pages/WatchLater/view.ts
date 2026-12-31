import {
  For,
  Show,
  computed,
  fixed,
  untrack,
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import { HitMode, taffy } from '@lim/ui-core';
import type { InteractionRegistry } from '@lim/signals-widgets';
import {
  Card,
  Column,
  EmptyState,
  Grid,
  RetryState,
  VirtualList,
  createTabContentFade,
  type VirtualListController,
} from '../../components';
import { normalizeLoadFailure, type LoadFailure } from '../../contracts/loadFailure';
import type { PageFrame } from '../../contracts/page';
import type { WatchLaterProjection } from '../../contracts/watchLater';
import type { PageInput } from '../../contracts/sections';
import type { DomainStores } from '../../stores/domains';
import {
  WATCH_LATER_AUTH_GATE,
  WATCH_LATER_GRID_COL_GAP,
  WATCH_LATER_MOBILE_BREAKPOINT,
  buildWatchLaterRows,
  computeWatchLaterColumns,
  type WatchLaterGateView,
  type WatchLaterStore,
  type WatchLaterVirtualRow,
} from '../../stores/watchLater';
import { RADIUS, edgeMargin, resolvePalette } from '../../theme/tokens';
import {
  WATCH_LATER_FILTER_TABS_HEIGHT,
  WATCH_LATER_FILTER_TOP_GAP,
  WATCH_LATER_TOOLBAR_HEIGHT,
  WATCH_LATER_TOP_TABS_HEIGHT,
  WatchLaterFilterTabsBar,
  WatchLaterQueueToolbar,
  WatchLaterTopTabsBar,
} from './headerSection';
import {
  WATCH_LATER_DESKTOP_ROW_GAP,
  WATCH_LATER_MOBILE_COVER_WIDTH,
  WATCH_LATER_MOBILE_ROW_GAP,
  WATCH_LATER_SKELETON_COUNT,
  WATCH_LATER_SMALL_BREAKPOINT,
  WATCH_LATER_SMALL_COVER_WIDTH,
  WATCH_LATER_UNAVAILABLE_BADGE,
  WATCH_LATER_UNAVAILABLE_SUBTITLE,
  WATCH_LATER_UNAVAILABLE_TITLE_FALLBACK,
  WATCH_LATER_VIDEO_ASPECT_RATIO,
  WatchLaterCard,
  WatchLaterSkeletonCards,
  estimateWatchLaterRowHeight,
  resolveWatchLaterCoverWidth,
} from './itemCard';

export {
  WATCH_LATER_DESKTOP_ROW_GAP,
  WATCH_LATER_FILTER_TABS_HEIGHT,
  WATCH_LATER_FILTER_TOP_GAP,
  WATCH_LATER_MOBILE_COVER_WIDTH,
  WATCH_LATER_MOBILE_ROW_GAP,
  WATCH_LATER_SKELETON_COUNT,
  WATCH_LATER_SMALL_BREAKPOINT,
  WATCH_LATER_SMALL_COVER_WIDTH,
  WATCH_LATER_TOOLBAR_HEIGHT,
  WATCH_LATER_TOP_TABS_HEIGHT,
  WATCH_LATER_UNAVAILABLE_BADGE,
  WATCH_LATER_UNAVAILABLE_SUBTITLE,
  WATCH_LATER_UNAVAILABLE_TITLE_FALLBACK,
  estimateWatchLaterRowHeight,
  resolveWatchLaterCoverWidth,
};

export const WATCH_LATER_MAX_WIDTH = 1248;
export const WATCH_LATER_GATE_DEFAULT_HINT = WATCH_LATER_AUTH_GATE.hint;
export const WATCH_LATER_GATE_DEFAULT_ACTION = WATCH_LATER_AUTH_GATE.buttonLabel;

export type WatchLaterPageAddress = PageInput & {
  readonly viewportHeight: number;
  readonly failed: boolean;
  readonly generation: string;
};

export interface WatchLaterPageContext {
  readonly address: Accessor<WatchLaterPageAddress>;
  readonly dark: Accessor<boolean>;
  readonly reduced: Accessor<boolean>;
  readonly interactions: InteractionRegistry;
  readonly stores: Pick<DomainStores, 'watchLater'>;
}

export interface MountedWatchLaterPage {
  readonly node: LimChild;
  readonly sync: (address: WatchLaterPageAddress) => void;
}

export interface WatchLaterViewProps {
  readonly width: Accessor<number>;
  readonly height: Accessor<number>;
  readonly viewportHeight: Accessor<number>;
  readonly frame: Accessor<PageFrame>;
  readonly dark: Accessor<boolean>;
  readonly reduced: Accessor<boolean>;
  readonly store: WatchLaterStore;
  readonly interactions: InteractionRegistry;
  readonly onListController?: ((ctrl: VirtualListController) => void) | undefined;
}

const EMPTY_ROWS: readonly WatchLaterVirtualRow[] = Object.freeze([]);

export function WatchLaterView(scope: Scope, props: WatchLaterViewProps): LimChild {
  const t = taffy();
  const palette = computed(() => resolvePalette(props.dark()));

  const layoutMetrics = computed(() => {
    const f = props.frame();
    const w = props.width();
    const vpH = props.viewportHeight();
    const mobile = w <= WATCH_LATER_MOBILE_BREAKPOINT;
    const small = w <= WATCH_LATER_SMALL_BREAKPOINT;
    const contentWidth = Math.max(1, Math.min(WATCH_LATER_MAX_WIDTH, f.width));
    const leftPad = f.x + Math.max(0, f.width - contentWidth) * 0.5;
    const rightPad = Math.max(0, w - leftPad - contentWidth);
    const bottomPad = f.bottom + edgeMargin(w);
    const columns = computeWatchLaterColumns(w, contentWidth);
    const coverWidth = resolveWatchLaterCoverWidth(w, contentWidth, columns);
    const coverHeight = coverWidth * WATCH_LATER_VIDEO_ASPECT_RATIO;
    const cardWidth = mobile ? contentWidth : coverWidth;
    const rowHeight = estimateWatchLaterRowHeight(w, contentWidth);
    const filterSectionHeight = WATCH_LATER_FILTER_TOP_GAP + WATCH_LATER_FILTER_TABS_HEIGHT + 1;
    const guestViewportHeight = Math.max(1, vpH - f.y - WATCH_LATER_TOP_TABS_HEIGHT - 1);
    const listViewportHeight = Math.max(
      1,
      vpH - f.y - WATCH_LATER_TOP_TABS_HEIGHT - 1 - filterSectionHeight,
    );
    return {
      frameY: f.y,
      mobile,
      small,
      contentWidth,
      leftPad,
      rightPad,
      bottomPad,
      columns,
      cardWidth,
      coverWidth,
      coverHeight,
      rowHeight,
      guestViewportHeight,
      listViewportHeight,
    };
  });

  const frameY = computed(() => layoutMetrics().frameY);
  const isMobile = computed(() => layoutMetrics().mobile);
  const isSmall = computed(() => layoutMetrics().small);
  const contentWidth = computed(() => layoutMetrics().contentWidth);
  const leftPad = computed(() => layoutMetrics().leftPad);
  const rightPad = computed(() => layoutMetrics().rightPad);
  const bottomPad = computed(() => layoutMetrics().bottomPad);
  const columns = computed(() => layoutMetrics().columns);
  const cardWidth = computed(() => layoutMetrics().cardWidth);
  const coverWidth = computed(() => layoutMetrics().coverWidth);
  const coverHeight = computed(() => layoutMetrics().coverHeight);
  const rowHeight = computed(() => layoutMetrics().rowHeight);
  const guestViewportHeight = computed(() => layoutMetrics().guestViewportHeight);
  const listViewportHeight = computed(() => layoutMetrics().listViewportHeight);
  const rowGap = computed(() =>
    isMobile() ? WATCH_LATER_MOBILE_ROW_GAP : WATCH_LATER_DESKTOP_ROW_GAP,
  );
  const toolbarButtonHeight = computed(() =>
    isSmall() ? 38 : isMobile() || props.store.coarse() ? 42 : 36,
  );

  const initialFailure = computed<LoadFailure | null>(() => {
    const f = props.store.loadFailure();
    return f?.phase === 'initial' ? f : null;
  });
  const refreshFailure = computed<LoadFailure | null>(() => {
    const f = props.store.loadFailure();
    return f?.phase === 'refresh' ? f : null;
  });
  const appendFailure = computed<LoadFailure | null>(() => {
    const f = props.store.loadFailure();
    return f?.phase === 'append' ? f : null;
  });

  const virtualRows = computed<readonly WatchLaterVirtualRow[]>(() => {
    if (initialFailure() !== null || props.store.mode() !== 'items') {
      return EMPTY_ROWS;
    }
    return buildWatchLaterRows(props.store.items(), columns());
  });

  const topTabsBar = WatchLaterTopTabsBar(scope, {
    width: props.width,
    frameY,
    contentWidth,
    leftPad,
    rightPad,
    isMobile,
    palette,
    reduced: props.reduced,
    interactions: props.interactions,
    store: props.store,
  });

  const renderGuestGate = (guestScope: Scope): LimChild => {
    const gateData = computed<WatchLaterGateView>(
      () => props.store.gate() ?? WATCH_LATER_AUTH_GATE,
    );
    const gateTitle = computed(() => {
      const g = gateData();
      const title = g.title.trim();
      if (title.length > 0) return title;
      return g.hint.trim().length > 0 ? g.hint : WATCH_LATER_GATE_DEFAULT_HINT;
    });
    const gateDescription = computed(() => {
      const g = gateData();
      return g.title.trim().length > 0 ? g.hint : undefined;
    });
    const gateAction = computed(() => {
      const label = gateData().buttonLabel.trim();
      return label.length > 0 ? label : WATCH_LATER_GATE_DEFAULT_ACTION;
    });

    return Column(
      guestScope,
      {
        width: props.width,
        height: guestViewportHeight,
        align: 'center',
        justify: 'center',
        padding: computed(() => ({
          left: leftPad(),
          right: rightPad(),
          bottom: bottomPad(),
        })),
        visual: fixed({ hit: HitMode.PassThroughSelf }),
      },
      Card(
        guestScope,
        {
          palette,
          width: () => Math.min(contentWidth(), 448),
          radius: RADIUS.card,
          outlined: true,
          style: fixed({ flexShrink: 0 }),
        },
        EmptyState(guestScope, {
          icon: () => gateData().icon,
          title: gateTitle,
          description: gateDescription,
          actionLabel: gateAction,
          onAction: () => props.store.goLogin(),
          palette,
          interactions: props.interactions,
          reduced: props.reduced,
        }),
      ),
    );
  };

  function buildEmptyCard(emptyScope: Scope): LimChild {
    return Card(
      emptyScope,
      {
        palette,
        width: contentWidth,
        radius: RADIUS.card,
        outlined: true,
        style: () => ({
          flexShrink: 0,
          justifyContent: t.JustifyContent.Center,
          minSize: {
            height: t.Dimension.length(Math.max(220, Math.floor(props.viewportHeight() * 0.42))),
          },
        }),
      },
      EmptyState(emptyScope, {
        icon: fixed('later'),
        title: props.store.emptyText,
        description: () => {
          const hint = props.store.hintText().trim();
          return hint.length > 0 ? hint : undefined;
        },
        actionLabel: () => {
          const reset = props.store.resetLabel();
          return reset !== null && reset.trim().length > 0 ? reset : undefined;
        },
        onAction: () => props.store.setFilter(false),
        palette,
        interactions: props.interactions,
        reduced: props.reduced,
      }),
    );
  }

  function renderVirtualRow(rowScope: Scope, row: Accessor<WatchLaterVirtualRow>): LimChild {
    if (untrack(isMobile)) {
      const initialItem = untrack(row).items[0]!;
      const singleItem = computed(() => row().items[0] ?? initialItem);
      return WatchLaterCard(rowScope, {
        item: singleItem,
        mobile: isMobile,
        small: isSmall,
        coarse: props.store.coarse,
        cardWidth,
        coverWidth,
        coverHeight,
        rowHeight,
        palette,
        reduced: props.reduced,
        interactions: props.interactions,
        store: props.store,
      });
    }

    return Grid(
      rowScope,
      {
        width: contentWidth,
        columns,
        columnGap: WATCH_LATER_GRID_COL_GAP,
        visual: fixed({ hit: HitMode.PassThroughSelf }),
      },
      For({
        each: () => row().items,
        key: (entry) => `${entry.index}:${entry.id}`,
        children: (cardScope, itemAcc) =>
          WatchLaterCard(cardScope, {
            item: itemAcc,
            mobile: isMobile,
            small: isSmall,
            coarse: props.store.coarse,
            cardWidth,
            coverWidth,
            coverHeight,
            rowHeight,
            palette,
            reduced: props.reduced,
            interactions: props.interactions,
            store: props.store,
          }),
      }),
    );
  }

  const renderAuthenticatedBody = (authScope: Scope): LimChild => {
    const contentFadeSlot = createTabContentFade(
      authScope,
      props.store.activeFilter,
      props.reduced,
    );

    const listPadding = computed(() => ({
      top: 14,
      left: leftPad(),
      right: rightPad(),
      bottom: bottomPad(),
    }));

    return Column(
      authScope,
      {
        width: props.width,
        grow: 1,
        visual: fixed({ hit: HitMode.PassThroughSelf }),
      },
      WatchLaterFilterTabsBar(authScope, {
        width: props.width,
        contentWidth,
        leftPad,
        rightPad,
        isMobile,
        palette,
        reduced: props.reduced,
        interactions: props.interactions,
        store: props.store,
      }),
      Column(
        authScope,
        {
          width: props.width,
          height: listViewportHeight,
          shrink: 0,
          visual: () => ({
            hit: HitMode.PassThroughSelf,
            ...(contentFadeSlot.active() ? { layer: { opacity: contentFadeSlot.handle } } : {}),
          }),
        },
        VirtualList(authScope, {
          items: virtualRows,
          keyOf: (row) => `${isMobile() ? 'm' : 'd'}:${row.key}`,
          fixedItemHeight: () => rowHeight(),
          primary: true,
          gap: rowGap,
          viewportHeight: listViewportHeight,
          width: props.width,
          overscan: 3,
          initialOffset: untrack(props.store.initialScrollY),
          padding: listPadding,
          onController: props.onListController,
          header: (headerScope) =>
            Column(
              headerScope,
              {
                width: contentWidth,
                shrink: 0,
                visual: fixed({ hit: HitMode.PassThroughSelf }),
              },
              WatchLaterQueueToolbar(headerScope, {
                contentWidth,
                isMobile,
                isSmall,
                toolbarButtonHeight,
                initialFailure,
                palette,
                reduced: props.reduced,
                interactions: props.interactions,
                store: props.store,
              }),
              Show({
                when: refreshFailure,
                children: (refreshScope) =>
                  Column(
                    refreshScope,
                    {
                      width: contentWidth,
                      padding: () => ({ bottom: isMobile() ? 14 : 16 }),
                      shrink: 0,
                      visual: fixed({ hit: HitMode.PassThroughSelf }),
                    },
                    RetryState(refreshScope, {
                      failure: refreshFailure,
                      onRetry: () => props.store.retry('refresh'),
                      busy: props.store.pending,
                      width: contentWidth,
                      palette,
                      interactions: props.interactions,
                      reduced: props.reduced,
                      pressInScroll: true,
                    }),
                  ),
              }),
            ),
          renderItem: renderVirtualRow,
          footer: (footerScope) =>
            Column(
              footerScope,
              {
                width: contentWidth,
                shrink: 0,
                visual: fixed({ hit: HitMode.PassThroughSelf }),
              },
              Show({
                when: initialFailure,
                children: (retryScope) =>
                  RetryState(retryScope, {
                    failure: initialFailure,
                    onRetry: () => props.store.retry('initial'),
                    busy: props.store.pending,
                    width: contentWidth,
                    palette,
                    interactions: props.interactions,
                    reduced: props.reduced,
                    pressInScroll: true,
                  }),
              }),
              Show({
                when: () => initialFailure() === null && props.store.showSkeleton(),
                children: (skelScope) =>
                  WatchLaterSkeletonCards(skelScope, {
                    isMobile,
                    isSmall,
                    contentWidth,
                    columns,
                    cardWidth,
                    coverWidth,
                    coverHeight,
                    rowHeight,
                    palette,
                  }),
              }),
              Show({
                when: () => initialFailure() === null && props.store.mode() === 'empty',
                children: buildEmptyCard,
              }),
              Show({
                when: appendFailure,
                children: (appendScope) =>
                  Column(
                    appendScope,
                    {
                      width: contentWidth,
                      padding: { top: 16, bottom: 8 },
                      shrink: 0,
                      visual: fixed({ hit: HitMode.PassThroughSelf }),
                    },
                    RetryState(appendScope, {
                      failure: appendFailure,
                      onRetry: () => props.store.retry('append'),
                      busy: props.store.pending,
                      width: contentWidth,
                      palette,
                      interactions: props.interactions,
                      reduced: props.reduced,
                      pressInScroll: true,
                    }),
                  ),
              }),
            ),
        }),
      ),
    );
  };

  return Column(
    scope,
    {
      width: props.width,
      height: props.viewportHeight,
      style: fixed({
        position: t.Position.Absolute,
        inset: {
          left: t.LengthPercentageAuto.length(0),
          top: t.LengthPercentageAuto.length(0),
        },
      }),
      visual: fixed({ hit: HitMode.PassThroughSelf }),
    },
    topTabsBar,
    Show({
      when: props.store.requiresLogin,
      fallback: renderAuthenticatedBody,
      children: renderGuestGate,
    }),
  );
}

export function toWatchLaterProjection(address: WatchLaterPageAddress): WatchLaterProjection {
  const projected = address.snapshot?.watchLaterData;
  if (projected !== null && projected !== undefined) {
    return projected;
  }

  const snap = address.snapshot;
  const filterPending = address.params?.pending === true || address.params?.filter === 'unwatched';
  const authRequired = !address.loading && snap?.authenticated === false;

  return {
    authRequired,
    loading: address.loading,
    pending: snap?.pending === true,
    filterPending,
    totalCount: 0,
    items: [],
    coarse: address.coarse === true,
    initialScrollY: 0,
  };
}

export function readWatchLaterFrame(address: WatchLaterPageAddress): PageFrame {
  const f = address.snapshot?.frame;
  if (f !== undefined) {
    return {
      x: f.x,
      y: f.y,
      width: f.width,
      height: f.height,
      top: f.top,
      bottom: f.bottom,
    };
  }
  const margin = edgeMargin(address.w);
  const left = margin + (address.safeLeft ?? 0);
  const right = margin + (address.safeRight ?? 0);
  const available = Math.max(1, address.w - left - right);
  const width = Math.min(available, WATCH_LATER_MAX_WIDTH);
  const x = left + (available - width) * 0.5;
  const y = address.top + margin;
  return {
    x,
    y,
    width,
    height: Math.max(1, address.h - y),
    top: address.top,
    bottom: address.bottom + address.mini,
  };
}

export function mountWatchLaterPage(
  scope: Scope,
  ctx: WatchLaterPageContext,
): MountedWatchLaterPage {
  const store = ctx.stores.watchLater;
  const initial = untrack(ctx.address);
  store.sync(toWatchLaterProjection(initial), normalizeLoadFailure(initial.loadFailure));
  const node = WatchLaterView(scope, {
    width: () => ctx.address().w,
    height: () => ctx.address().h,
    viewportHeight: () => ctx.address().viewportHeight,
    frame: () => readWatchLaterFrame(ctx.address()),
    dark: ctx.dark,
    reduced: ctx.reduced,
    store,
    interactions: ctx.interactions,
  });
  return {
    node,
    sync(address: WatchLaterPageAddress) {
      store.sync(toWatchLaterProjection(address), normalizeLoadFailure(address.loadFailure));
    },
  };
}
