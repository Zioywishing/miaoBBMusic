import {
  Show,
  computed,
  fixed,
  signal,
  untrack,
  watch,
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import { HitMode, taffy, type TaffyStyle } from '@lim/ui-core';
import type { InteractionRegistry } from '@lim/signals-widgets';
import {
  Card,
  Column,
  Divider,
  EmptyState,
  RetryState,
  Text,
  VirtualList,
  createTabContentFade,
  type TabItem,
  type TextInputInstance,
  type VirtualListController,
} from '../../components';
import { normalizeLoadFailure, type LoadFailure } from '../../contracts/loadFailure';
import type { HistoryProjection } from '../../contracts/history';
import type { PageFrame } from '../../contracts/page';
import type { PageInput } from '../../contracts/sections';
import type { DomainStores } from '../../stores/domains';
import {
  HISTORY_AUTH_GATE,
  HISTORY_GRID_COLUMN_GAP,
  HISTORY_MOBILE_BREAKPOINT,
  buildHistoryVirtualRows,
  computeHistoryColumns,
  normalizeHistoryBusiness,
  type HistoryGateView,
  type HistoryGroupHeaderRow,
  type HistoryStore,
  type HistoryTabId,
  type HistoryVideoRow,
  type HistoryVirtualRow,
} from '../../stores/history';
import { RADIUS, TYPOGRAPHY, color4f, resolvePalette } from '../../theme/tokens';
import { HistoryCloudToolbar, HistoryLocalToolbar, HistoryTopTabsBar } from './headerSection';
import {
  HISTORY_ARTICLE_TAG_LABEL,
  HISTORY_LIVE_ONLINE_DARK,
  HISTORY_LIVE_ONLINE_LIGHT,
  HISTORY_UNAVAILABLE_BADGE_LABEL,
  HistoryGroupHeaderRowView,
  HistorySkeletonView,
  HistoryVideoRowView,
} from './historyRow';
import {
  HISTORY_CLOUD_STACK_BREAKPOINT,
  HISTORY_DESKTOP_ROW_GAP,
  HISTORY_DISCLOSURE_SLIDE_Y,
  HISTORY_GROUP_HEADER_HEIGHT,
  HISTORY_GROUP_TOP_GAP,
  HISTORY_LOCAL_STACK_BREAKPOINT,
  HISTORY_MOBILE_ROW_GAP,
  HISTORY_SMALL_MOBILE_BREAKPOINT,
  HISTORY_TABS_HEIGHT,
  computeHistoryLayoutMetrics,
  estimateHistoryVirtualRowHeight,
  readHistoryFrame,
} from './layout';

export {
  HISTORY_ARTICLE_TAG_LABEL,
  HISTORY_CLOUD_STACK_BREAKPOINT,
  HISTORY_DESKTOP_ROW_GAP,
  HISTORY_DISCLOSURE_SLIDE_Y,
  HISTORY_GROUP_HEADER_HEIGHT,
  HISTORY_GROUP_TOP_GAP,
  HISTORY_LIVE_ONLINE_DARK,
  HISTORY_LIVE_ONLINE_LIGHT,
  HISTORY_LOCAL_STACK_BREAKPOINT,
  HISTORY_MOBILE_ROW_GAP,
  HISTORY_SMALL_MOBILE_BREAKPOINT,
  HISTORY_TABS_HEIGHT,
  HISTORY_UNAVAILABLE_BADGE_LABEL,
  estimateHistoryVirtualRowHeight,
};

export const HISTORY_GATE_DEFAULT_HINT = HISTORY_AUTH_GATE.hint;
export const HISTORY_GATE_DEFAULT_ACTION = HISTORY_AUTH_GATE.buttonLabel;

export type HistoryPageAddress = PageInput & {
  readonly viewportHeight: number;
  readonly failed: boolean;
  readonly generation: string;
};

export interface HistoryPageContext {
  readonly address: Accessor<HistoryPageAddress>;
  readonly dark: Accessor<boolean>;
  readonly reduced: Accessor<boolean>;
  readonly interactions: InteractionRegistry;
  readonly stores: Pick<DomainStores, 'history'>;
}

export interface MountedHistoryPage {
  readonly node: LimChild;
  readonly sync: (address: HistoryPageAddress) => void;
}

export interface HistoryViewProps {
  readonly width: Accessor<number>;
  readonly height: Accessor<number>;
  readonly viewportHeight: Accessor<number>;
  readonly frame: Accessor<PageFrame>;
  readonly dark: Accessor<boolean>;
  readonly reduced: Accessor<boolean>;
  readonly store: HistoryStore;
  readonly interactions: InteractionRegistry;
  readonly onListController?: ((ctrl: VirtualListController) => void) | undefined;
  readonly onSearchInputController?: ((ctrl: TextInputInstance) => void) | undefined;
}

const GATE_MAX_WIDTH = 448;
const EMPTY_VIRTUAL_ROWS: readonly HistoryVirtualRow[] = Object.freeze([]);

export function HistoryView(scope: Scope, props: HistoryViewProps): LimChild {
  const t = taffy();
  const palette = computed(() => resolvePalette(props.dark()));
  const isMobile = computed(() => props.width() <= HISTORY_MOBILE_BREAKPOINT);
  const isTouch = computed(() => isMobile() || props.store.coarse());

  const layoutMetrics = computed(() =>
    computeHistoryLayoutMetrics(
      props.frame(),
      props.width(),
      props.viewportHeight(),
      props.store.maxContentWidth(),
    ),
  );

  const frameY = computed(() => layoutMetrics().frameY);
  const contentWidth = computed(() => layoutMetrics().contentWidth);
  const leftPad = computed(() => layoutMetrics().leftPad);
  const rightPad = computed(() => layoutMetrics().rightPad);
  const bottomPad = computed(() => layoutMetrics().bottomPad);
  const bodyViewportHeight = computed(() => layoutMetrics().bodyViewportHeight);

  const columns = computed(() => computeHistoryColumns(props.width(), contentWidth()));
  const desktopCardWidth = computed(() => {
    const cols = columns();
    return Math.max(1, (contentWidth() - HISTORY_GRID_COLUMN_GAP * (cols - 1)) / cols);
  });

  const draftQuery = signal<string>(untrack(props.store.query));
  let clearedByOnChange = false;

  watch(scope, props.store.query, (nextQuery) => {
    clearedByOnChange = false;
    if (nextQuery !== untrack(draftQuery)) {
      draftQuery(nextQuery);
    }
  });

  const handleLocalSearchChange = (next: string): void => {
    draftQuery(next);
    if (next.length > 0) {
      clearedByOnChange = false;
      props.store.setQuery(next);
    } else {
      clearedByOnChange = true;
      props.store.clearSearch();
    }
  };

  const handleLocalSearchSubmit = (value: string): void => {
    draftQuery(value);
    const trimmed = value.trim();
    if (trimmed.length > 0) {
      clearedByOnChange = false;
      props.store.setQuery(trimmed);
    } else {
      clearedByOnChange = true;
      props.store.clearSearch();
    }
  };

  const handleCloudSearchChange = (next: string): void => {
    draftQuery(next);
    if (next.length > 0) {
      clearedByOnChange = false;
    } else if (untrack(props.store.searching) || untrack(props.store.query).length > 0) {
      clearedByOnChange = true;
      props.store.clearSearch();
    }
  };

  const handleCloudSearchSubmit = (value: string): void => {
    draftQuery(value);
    const trimmed = value.trim();
    if (trimmed.length > 0) {
      clearedByOnChange = false;
      props.store.setQuery(trimmed);
    } else {
      clearedByOnChange = true;
      props.store.clearSearch();
    }
  };

  const handleSearchClear = (): void => {
    draftQuery('');
    if (clearedByOnChange) {
      clearedByOnChange = false;
      return;
    }
    props.store.clearSearch();
  };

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

  const virtualRows = computed<readonly HistoryVirtualRow[]>(() => {
    if (initialFailure() !== null || props.store.mode() !== 'items') {
      return EMPTY_VIRTUAL_ROWS;
    }
    return buildHistoryVirtualRows(
      props.store.items(),
      props.store.groupLabels(),
      props.store.searching(),
      columns(),
    );
  });

  let listController: VirtualListController | null = null;
  watch(scope, props.store.activeTab, () => {
    listController?.scrollToOffset(0, false);
  });

  const topTabItems = computed<readonly TabItem<HistoryTabId>[]>(() =>
    props.store.topTabs().map((tab) => ({
      id: tab.id,
      label: tab.label,
    })),
  );

  const tabContentFade = createTabContentFade(scope, props.store.activeTab, props.reduced);

  const rowRenderCtx = {
    width: props.width,
    contentWidth,
    isMobile,
    isTouch,
    columns,
    desktopCardWidth,
    palette,
    reduced: props.reduced,
    interactions: props.interactions,
    store: props.store,
  };

  const renderVirtualRow = (
    rowScope: Scope,
    row: Accessor<HistoryVirtualRow>,
    _index: Accessor<number>,
  ): LimChild => {
    if (untrack(row).kind === 'groupHeader') {
      return HistoryGroupHeaderRowView(rowScope, row as Accessor<HistoryGroupHeaderRow>, palette);
    }
    return HistoryVideoRowView(rowScope, row as Accessor<HistoryVideoRow>, rowRenderCtx);
  };

  const buildEmptyView = (emptyScope: Scope): LimChild =>
    Card(
      emptyScope,
      {
        palette,
        radius: fixed(16),
        style: computed<TaffyStyle>(() => ({
          flexShrink: 0,
          size: { width: t.Dimension.percent(1) },
          justifyContent: t.JustifyContent.Center,
        })),
      },
      EmptyState(emptyScope, {
        icon: fixed('history'),
        iconTone: 'subtle',
        compact: true,
        minHeight: () => Math.max(220, Math.round(props.viewportHeight() * 0.45)),
        title: props.store.emptyText,
        secondaryActionLabel: () => props.store.resetLabel() ?? undefined,
        onSecondaryAction: () => props.store.clearSearch(),
        palette,
        interactions: props.interactions,
        reduced: props.reduced,
      }),
    );

  const buildCloudListFooter = (): LimChild =>
    Show({
      when: () =>
        initialFailure() === null &&
        appendFailure() === null &&
        props.store.mode() === 'items' &&
        props.store.cloud(),
      children: (cloudFooterScope) =>
        Column(
          cloudFooterScope,
          {
            width: '100%',
            align: 'center',
            gap: 16,
            padding: { top: 8, bottom: 8 },
            shrink: 0,
            visual: fixed({ hit: HitMode.IgnoreSubtree }),
          },
          Show({
            when: () => props.store.hasMore() && props.store.loading(),
            fallback: () =>
              Show({
                when: () => !props.store.hasMore() && props.store.footerText().length > 0,
                children: (textScope) =>
                  Column(
                    textScope,
                    {
                      width: '100%',
                      align: 'center',
                      gap: 16,
                      visual: fixed({ hit: HitMode.IgnoreSubtree }),
                    },
                    Divider(textScope, { palette }),
                    Text(textScope, {
                      text: props.store.footerText,
                      fontSize: fixed(TYPOGRAPHY.micro),
                      fontWeight: fixed(400),
                      color: () => color4f(palette().muted),
                      align: fixed('center'),
                      maxLines: fixed(1),
                    }),
                  ),
              }),
            children: (loadingScope) =>
              Text(loadingScope, {
                text: fixed('加载更多…'),
                fontSize: fixed(TYPOGRAPHY.micro),
                fontWeight: fixed(400),
                color: () => color4f(palette().muted),
                align: fixed('center'),
                maxLines: fixed(1),
              }),
          }),
        ),
    });

  const buildGateView = (gateScope: Scope, gateAcc: Accessor<HistoryGateView>): LimChild =>
    Column(
      gateScope,
      {
        width: '100%',
        height: bodyViewportHeight,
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
        gateScope,
        {
          palette,
          radius: fixed(RADIUS.card),
          style: fixed({
            flexShrink: 0,
            size: { width: t.Dimension.percent(1) },
            maxSize: { width: t.Dimension.length(GATE_MAX_WIDTH) },
          }),
        },
        EmptyState(gateScope, {
          icon: () => gateAcc().icon || 'history',
          title: () => gateAcc().title,
          description: () => gateAcc().hint || HISTORY_GATE_DEFAULT_HINT,
          actionLabel: () => gateAcc().buttonLabel || HISTORY_GATE_DEFAULT_ACTION,
          onAction: () => props.store.goLogin(),
          palette,
          interactions: props.interactions,
          reduced: props.reduced,
        }),
      ),
    );

  const buildHistoryListBody = (listScope: Scope): LimChild =>
    VirtualList<HistoryVirtualRow>(listScope, {
      items: virtualRows,
      keyOf: (row) => row.key,
      itemHeightOf: (row) => estimateHistoryVirtualRowHeight(row, contentWidth(), props.width()),
      primary: true,
      viewportHeight: bodyViewportHeight,
      width: props.width,
      gap: 0,
      overscan: 3,
      initialOffset: untrack(props.store.initialScrollY),
      padding: computed(() => ({
        top: 16,
        left: leftPad(),
        right: rightPad(),
        bottom: bottomPad(),
      })),
      onEndReached: () => props.store.loadMore(),
      onController: (ctrl) => {
        listController = ctrl;
        props.onListController?.(ctrl);
      },
      header: (headerScope) =>
        Column(
          headerScope,
          {
            width: '100%',
            shrink: 0,
            visual: fixed({ hit: HitMode.PassThroughSelf }),
          },
          Show({
            when: props.store.cloud,
            fallback: (localScope) =>
              HistoryLocalToolbar(localScope, {
                width: props.width,
                contentWidth,
                isMobile,
                isTouch,
                draftQuery,
                onSearchChange: handleLocalSearchChange,
                onSearchSubmit: handleLocalSearchSubmit,
                onSearchClear: handleSearchClear,
                onSearchInputController: props.onSearchInputController,
                palette,
                reduced: props.reduced,
                interactions: props.interactions,
                store: props.store,
              }),
            children: (cloudScope) =>
              HistoryCloudToolbar(cloudScope, {
                width: props.width,
                isMobile,
                draftQuery,
                onSearchChange: handleCloudSearchChange,
                onSearchSubmit: handleCloudSearchSubmit,
                onSearchClear: handleSearchClear,
                onSearchInputController: props.onSearchInputController,
                palette,
                reduced: props.reduced,
                interactions: props.interactions,
                store: props.store,
              }),
          }),
          Show({
            when: refreshFailure,
            children: (refreshScope) =>
              Column(
                refreshScope,
                {
                  width: '100%',
                  padding: () => ({ bottom: isMobile() ? 14 : 16 }),
                  shrink: 0,
                  visual: fixed({ hit: HitMode.PassThroughSelf }),
                },
                RetryState(refreshScope, {
                  failure: refreshFailure,
                  onRetry: () => props.store.retry('refresh'),
                  busy: props.store.pending,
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
            width: '100%',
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
                palette,
                interactions: props.interactions,
                reduced: props.reduced,
                pressInScroll: true,
              }),
          }),
          Show({
            when: () => initialFailure() === null && props.store.mode() === 'skeleton',
            children: (skelScope) => HistorySkeletonView(skelScope, rowRenderCtx),
          }),
          Show({
            when: () => initialFailure() === null && props.store.mode() === 'empty',
            children: buildEmptyView,
          }),
          Show({
            when: appendFailure,
            children: (appendScope) =>
              Column(
                appendScope,
                {
                  width: '100%',
                  padding: { top: 8, bottom: 8 },
                  shrink: 0,
                  visual: fixed({ hit: HitMode.PassThroughSelf }),
                },
                RetryState(appendScope, {
                  failure: appendFailure,
                  onRetry: () => props.store.retry('append'),
                  busy: props.store.pending,
                  palette,
                  interactions: props.interactions,
                  reduced: props.reduced,
                  pressInScroll: true,
                }),
              ),
          }),
          buildCloudListFooter(),
        ),
    });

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
    HistoryTopTabsBar(scope, {
      width: props.width,
      frameY,
      contentWidth,
      leftPad,
      rightPad,
      isMobile,
      topTabItems,
      palette,
      reduced: props.reduced,
      interactions: props.interactions,
      store: props.store,
    }),
    Column(
      scope,
      {
        width: props.width,
        height: bodyViewportHeight,
        shrink: 0,
        visual: () => ({
          hit: HitMode.PassThroughSelf,
          ...(tabContentFade.active() ? { layer: { opacity: tabContentFade.handle } } : {}),
        }),
      },
      Show({
        when: props.store.gate,
        fallback: buildHistoryListBody,
        children: buildGateView,
      }),
    ),
  );
}

export function toHistoryProjection(address: HistoryPageAddress): HistoryProjection {
  const projected = address.snapshot?.historyData;
  if (projected !== undefined && projected !== null) {
    return projected;
  }

  const snap = address.snapshot;
  const cloud = address.params?.tab === 'cloud';
  const rawKeyword = address.params?.keyword;
  const query = typeof rawKeyword === 'string' ? rawKeyword : '';
  const activeBusiness = normalizeHistoryBusiness(address.params?.business);
  const authRequired = cloud && snap?.authenticated === false;

  return {
    cloud,
    authRequired,
    loading: snap?.pending ?? address.loading,
    pending: false,
    hasMore: snap?.next === true,
    query,
    activeBusiness,
    totalRecords: 0,
    paused: false,
    shadowError: false,
    hasPausedState: false,
    items: [],
    coarse: address.coarse === true,
    initialScrollY: 0,
  };
}

export function mountHistoryPage(scope: Scope, ctx: HistoryPageContext): MountedHistoryPage {
  const store = ctx.stores.history;
  const initial = untrack(ctx.address);
  store.sync(toHistoryProjection(initial), normalizeLoadFailure(initial.loadFailure));
  const node = HistoryView(scope, {
    width: () => ctx.address().w,
    height: () => ctx.address().h,
    viewportHeight: () => ctx.address().viewportHeight,
    frame: () => readHistoryFrame(ctx.address()),
    dark: ctx.dark,
    reduced: ctx.reduced,
    store,
    interactions: ctx.interactions,
  });
  return {
    node,
    sync(address: HistoryPageAddress) {
      store.sync(toHistoryProjection(address), normalizeLoadFailure(address.loadFailure));
    },
  };
}
