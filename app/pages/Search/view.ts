/**
 * Pure TS Signals Search page shell (`SearchView` + `mountSearchPage`) for MiaoBili 0.4.1.
 *
 * Orchestrates the centered liquid-glass search bar, idle discovery stream, animated filter
 * disclosure header (`createDisclosureMotion`), and virtualized 5-tab results (`VirtualGrid`
 * for videos + `VirtualList` for UP/PGC/Live). Receives the singleton `SearchStore` strictly
 * via `ctx.stores.search` (zero local store instantiation).
 */

import {
  For,
  LimNode,
  Show,
  computed,
  createSlot,
  effect,
  fixed,
  signal,
  untrack,
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import { HitMode, SlotKind, skia, taffy, type VisualSpec } from '@lim/ui-core';
import type { InteractionRegistry } from '@lim/signals-widgets';
import {
  Column,
  Grid,
  PillButton,
  RetryState,
  ScrollView,
  Text,
  VideoCard,
  VirtualGrid,
  VirtualList,
  createDisclosureMotion,
  createTabContentFade,
  type GlassSurfaceMode,
  type TextInputInstance,
  type VirtualGridController,
  type VirtualListController,
} from '../../components';
import type { GlassSurfaceDynamicInfo } from '../../components/GlassSurface';
import {
  SEARCH_MAGNIFIER_BAR_SIZE,
  SEARCH_MAGNIFIER_NAV_SIZE,
} from '../../components/SearchMagnifier';
import {
  normalizeLoadFailure,
  type LoadFailure,
  type LoadFailurePhase,
} from '../../contracts/loadFailure';
import type { PageFrame } from '../../contracts/page';
import type { SearchProjection } from '../../contracts/search';
import type { PageInput } from '../../contracts/sections';
import {
  resolveGlassModeForArea,
  resolveWindowSafeInsets,
  type WindowChromeConfig,
} from '../../contracts/window';
import { clampGlassDpr, type GlassBackdropSlots } from '../../native/glass';
import { observeWorldRect, type WorldRectSample } from '../../native/layoutMeasure';
import { bindSearchGlassFlight, type SearchGlassFlightSpec } from '../../domain/searchFlight';
import type { DomainStores } from '../../stores/domains';
import {
  DEFAULT_SEARCH_PROJECTION,
  DEFAULT_SEARCH_TABS,
  computeSearchIdlePadding,
  normalizeSearchTab,
  type SearchLiveItemView,
  type SearchPgcItemView,
  type SearchStore,
  type SearchUserItemView,
} from '../../stores/search';
import {
  NARROW_BREAKPOINT,
  color4f,
  edgeMargin,
  resolvePalette,
  type ThemePalette,
} from '../../theme/tokens';
import { chunkIntoRows, readPageFrame, sanitizeNonNegative } from '../../utils/collections';
import { formatDurationMs } from '../../utils/format';
import {
  IdleDiscoveryBody,
  SEARCH_HISTORY_CLEAR,
  SEARCH_HISTORY_HEADING,
  SEARCH_HOT_HEADING,
} from './discoveryView';
import {
  SEARCH_STATUS_ROW_HEIGHT,
  SEARCH_TABS_HEIGHT,
  SearchResultsHeader,
  estimateFilterPanelHeight,
} from './filterPanel';
import {
  SearchLiveCard,
  SearchPgcCard,
  SearchUserCard,
  computeSearchResultGridMetrics,
  computeSearchVideoGridMetrics,
  estimateSearchLiveRowHeight,
  estimateSearchPgcRowHeight,
  estimateSearchUserRowHeight,
  type SearchGridMetrics,
} from './resultCards';
import {
  SEARCH_BAR_BACK_OFFSET_X,
  SEARCH_BAR_BACK_WIDTH,
  SEARCH_BAR_FONT_SIZE,
  SEARCH_BAR_IDLE_GAP,
  SEARCH_BAR_IDLE_HEIGHT,
  SEARCH_BAR_MAX_WIDTH,
  SEARCH_BAR_RESULTS_HEIGHT,
  SEARCH_PLACEHOLDER,
  SEARCH_SUGGESTIONS_MAX_HEIGHT,
  SEARCH_SUGGESTIONS_MIN_HEIGHT,
  SearchBarChromeLayer,
  SearchBarSection,
  computeSearchBarPillWidth,
} from './searchBar';
import { SEARCH_END_TEXT, SearchResultsFooter, SearchSkeletonGrid } from './skeletons';

export {
  SEARCH_BAR_BACK_OFFSET_X,
  SEARCH_BAR_BACK_WIDTH,
  SEARCH_BAR_FONT_SIZE,
  SEARCH_BAR_IDLE_GAP,
  SEARCH_BAR_IDLE_HEIGHT,
  SEARCH_BAR_MAX_WIDTH,
  SEARCH_BAR_RESULTS_HEIGHT,
  SEARCH_END_TEXT,
  SEARCH_HISTORY_CLEAR,
  SEARCH_HISTORY_HEADING,
  SEARCH_HOT_HEADING,
  SEARCH_PLACEHOLDER,
  SEARCH_STATUS_ROW_HEIGHT,
  SEARCH_SUGGESTIONS_MAX_HEIGHT,
  SEARCH_SUGGESTIONS_MIN_HEIGHT,
  SEARCH_TABS_HEIGHT,
  computeSearchBarPillWidth,
};

export type SearchPageAddress = PageInput & {
  readonly viewportHeight: number;
  readonly failed: boolean;
  readonly generation: string;
};

export interface SearchPageContext {
  readonly address: Accessor<SearchPageAddress>;
  readonly dark: Accessor<boolean>;
  readonly reduced: Accessor<boolean>;
  readonly interactions: InteractionRegistry;
  readonly stores: Pick<DomainStores, 'search'> & Partial<Pick<DomainStores, 'chrome'>>;
}

export interface MountedSearchPage {
  readonly node: LimChild;
  readonly sync: (address: SearchPageAddress) => void;
}

export interface SearchViewProps {
  readonly width: Accessor<number>;
  readonly height: Accessor<number>;
  readonly viewportHeight: Accessor<number>;
  readonly dpr?: Accessor<number> | undefined;
  readonly glassMode?: Accessor<GlassSurfaceMode> | undefined;
  readonly chrome?: Accessor<WindowChromeConfig | null | undefined> | undefined;
  readonly navLight?: Accessor<boolean> | undefined;
  readonly frame: Accessor<PageFrame>;
  readonly dark: Accessor<boolean>;
  readonly reduced: Accessor<boolean>;
  readonly store: SearchStore;
  readonly interactions: InteractionRegistry;
  readonly loadFailure?: Accessor<LoadFailure | null> | undefined;
  readonly onRetry?: ((phase: LoadFailurePhase) => void) | undefined;
  readonly onTextInputController?: ((handle: TextInputInstance) => void) | undefined;
  readonly onVideoGridController?: ((ctrl: VirtualGridController) => void) | undefined;
  readonly onResultsListController?: ((ctrl: VirtualListController) => void) | undefined;
}

interface RowSlice<T> {
  readonly rowIndex: number;
  readonly key: string;
  readonly items: readonly T[];
}

type ResultsViewMode =
  | 'retry'
  | 'empty'
  | 'skeleton'
  | 'video'
  | 'bangumi'
  | 'ft'
  | 'live'
  | 'user';

function toRowSlices<T>(
  items: readonly T[],
  columns: number,
  prefix: string,
): readonly RowSlice<T>[] {
  return chunkIntoRows(items, columns).map((rowItems, rowIndex) => ({
    rowIndex,
    key: `${prefix}:row:${rowIndex}`,
    items: rowItems,
  }));
}

export function SearchView(scope: Scope, props: SearchViewProps): LimChild {
  const t = taffy();
  const palette = computed<ThemePalette>(() => resolvePalette(props.dark()));
  const dpr: Accessor<number> = props.dpr ?? (() => 1);
  const navLight: Accessor<boolean> = props.navLight ?? (() => !props.dark());
  const activeLoadFailure = computed<LoadFailure | null>(() =>
    props.loadFailure !== undefined ? props.loadFailure() : props.store.loadFailure(),
  );
  const initialFailure = computed<LoadFailure | null>(() => {
    const f = activeLoadFailure();
    return f !== null && f.phase === 'initial' ? f : null;
  });
  const refreshFailure = computed<LoadFailure | null>(() => {
    const f = activeLoadFailure();
    return f !== null && f.phase === 'refresh' ? f : null;
  });
  const appendFailure = computed<LoadFailure | null>(() => {
    const f = activeLoadFailure();
    return f !== null && f.phase === 'append' ? f : null;
  });
  const triggerRetry = (phase: LoadFailurePhase): void => {
    if (props.onRetry !== undefined) props.onRetry(phase);
    else props.store.retry(phase);
  };

  const effectiveViewportHeight = computed<number>(() => {
    const vpH = Math.max(1, props.viewportHeight());
    const ime = props.store.imeHeight();
    if (ime <= 0) return vpH;
    const fullH = props.height();
    return Number.isFinite(fullH) && fullH > 0
      ? Math.max(1, Math.min(vpH, Math.max(1, fullH - ime)))
      : vpH;
  });

  const leftPad = computed<number>(() => Math.max(0, props.frame().x));
  const contentWidth = computed<number>(() => Math.max(1, props.frame().width));
  const rightPad = computed<number>(() => Math.max(0, props.width() - leftPad() - contentWidth()));
  const bottomPad = computed<number>(() => Math.max(16, props.frame().bottom));
  const barWidth = computed<number>(() => Math.min(contentWidth(), SEARCH_BAR_MAX_WIDTH));
  const idleTopPadding = computed<number>(() => {
    const frameY = Math.max(0, props.frame().y);
    if (!props.store.idle()) return frameY;
    // A binary subpixel grid keeps the row origin and the inverse translation
    // exactly composable at fractional device scales.
    const top = frameY + computeSearchIdlePadding(effectiveViewportHeight(), frameY);
    return Math.round(top * 256) / 256;
  });

  // Seed the first frame from the same constraints as the row. Invalidate samples
  // on layout changes so a mode switch cannot reuse the previous pill's location.
  const constraints = computed(() => ({
    width: barWidth(),
    left: leftPad(),
    right: rightPad(),
    top: idleTopPadding(),
    idle: props.store.idle(),
  }));
  const measured = signal<{
    constraints: ReturnType<typeof constraints>;
    rect: WorldRectSample;
  } | null>(null);
  const destRect = computed<readonly [number, number, number, number]>((prev) => {
    const c = constraints();
    const sample = measured();
    const rect = sample?.constraints === c ? sample.rect : null;
    const next = rect
      ? ([rect.x, rect.y, rect.width, rect.height] as const)
      : ([
          c.left + (contentWidth() - c.width) / 2 + (c.idle ? 0 : SEARCH_BAR_BACK_WIDTH),
          c.top,
          computeSearchBarPillWidth(c.width, c.idle),
          c.idle ? SEARCH_BAR_IDLE_HEIGHT : SEARCH_BAR_RESULTS_HEIGHT,
        ] as const);
    return prev && prev.every((v, i) => v === next[i]) ? prev : next;
  });
  const pillWidth = () => destRect()[2];
  const barHeight = () => destRect()[3];

  const requestedPillGlassMode = computed<GlassSurfaceMode>(() => {
    if (props.glassMode !== undefined) return props.glassMode();
    if (props.chrome !== undefined) {
      return resolveGlassModeForArea(
        props.chrome(),
        pillWidth(),
        barHeight(),
        clampGlassDpr(dpr()),
      );
    }
    return 'liquid';
  });

  // Scope-managed active search glass flight slots derived from the retained world-space flight.
  const initDest = untrack(destRect);
  const world = untrack(props.store.flight.outputs);
  const searchShift = createSlot(scope, SlotKind.Matrix, skia().Matrix.identity());
  const searchIconShift = createSlot(scope, SlotKind.Matrix, skia().Matrix.identity());
  const searchTextShift =
    world?.textShift ?? createSlot(scope, SlotKind.Matrix, skia().Matrix.identity()).handle;
  const searchBodyShift =
    world?.bodyShift ?? createSlot(scope, SlotKind.Matrix, skia().Matrix.identity()).handle;
  const searchBodyAlpha = world?.bodyAlpha ?? createSlot(scope, SlotKind.Scalar, 1).handle;
  const searchChromeShift =
    world?.chromeShift ?? createSlot(scope, SlotKind.Matrix, skia().Matrix.identity()).handle;
  const searchChromeAlpha = createSlot(scope, SlotKind.Scalar, 1);
  const pillTranslation = createSlot(scope, SlotKind.Matrix, skia().Matrix.identity());
  const pillShapeRect = createSlot(scope, SlotKind.Vec4, [0, 0, initDest[2], initDest[3]]);
  const iconScale = createSlot(scope, SlotKind.Matrix, skia().Matrix.identity());
  const toneAlpha = createSlot(scope, SlotKind.Scalar, 1);

  const pillGlassSlotsSig = signal<GlassBackdropSlots | null>(null);
  const pillSpaceScaleSig = signal<number>(1);
  const pillEffectiveModeSig = signal<GlassSurfaceDynamicInfo['effectiveMode']>(
    untrack(requestedPillGlassMode),
  );

  const flightSpec = computed<SearchGlassFlightSpec>(() => ({
    role: 'active',
    mode: props.store.idle() ? 'idle' : 'results',
    destRect: destRect(),
    dpr: clampGlassDpr(dpr()),
    spaceScale: pillSpaceScaleSig(),
    light: !props.dark(),
    navLight: navLight(),
    searchLight: !props.dark(),
    iconBaseSize: SEARCH_MAGNIFIER_BAR_SIZE,
    glyphSize: SEARCH_MAGNIFIER_NAV_SIZE,
    performance:
      pillEffectiveModeSig() === 'performance' || requestedPillGlassMode() === 'performance',
  }));

  bindSearchGlassFlight(
    scope,
    props.store.flight,
    {
      searchShift: searchShift.handle,
      searchIconShift: searchIconShift.handle,
      searchTextShift: searchTextShift,
      searchBodyShift: searchBodyShift,
      searchBodyAlpha: searchBodyAlpha,
      searchChromeShift: searchChromeShift,
      searchChromeAlpha: searchChromeAlpha.handle,
      pillTranslation: pillTranslation.handle,
      pillShapeRect: pillShapeRect.handle,
      iconScale: iconScale.handle,
      toneAlpha: toneAlpha.handle,
      glassSlots: untrack(pillGlassSlotsSig),
    },
    flightSpec,
    pillGlassSlotsSig,
  );

  const handlePillSlotsChange = (
    slots: GlassBackdropSlots | null,
    info: GlassSurfaceDynamicInfo,
  ): void => {
    if (scope.disposed || scope.closing) {
      return;
    }
    pillGlassSlotsSig(slots);
    pillSpaceScaleSig(info.spaceScale);
    pillEffectiveModeSig(info.effectiveMode);
  };

  const iconSize = signal<number>(SEARCH_MAGNIFIER_BAR_SIZE);
  effect(scope, () => {
    const sample = measured();
    const c = constraints();
    const size = iconSize();
    if (sample?.constraints === c)
      untrack(() => props.store.flight.measure(c.idle ? 'idle' : 'results', destRect(), size));
  });

  const filterDisclosure = createDisclosureMotion(scope, {
    open: props.store.filtersOpen,
    reduced: props.reduced,
  });
  const tabContentFadeSlot = createTabContentFade(scope, props.store.activeTab, props.reduced);

  const resultsViewportHeight = computed<number>(() => {
    const filtersH = estimateFilterPanelHeight(
      filterDisclosure.mounted(),
      props.store.filterRows().length,
      props.store.hasActiveFilters(),
      props.width(),
      props.store.coarse(),
    );
    const used =
      Math.max(0, props.frame().y) +
      SEARCH_BAR_RESULTS_HEIGHT +
      (props.store.directJump() !== null ? 56 : 0) +
      (SEARCH_TABS_HEIGHT + 16) +
      filtersH +
      (refreshFailure() !== null ? 76 : 0) +
      (props.store.showStatusRow() ? SEARCH_STATUS_ROW_HEIGHT + 8 : 0);
    return Math.max(120, effectiveViewportHeight() - used);
  });

  const idleBodyHeight = computed<number>(() =>
    Math.max(120, effectiveViewportHeight() - (idleTopPadding() + SEARCH_BAR_IDLE_HEIGHT)),
  );
  const suggestionsMaxHeight = computed<number>(() =>
    Math.max(
      SEARCH_SUGGESTIONS_MIN_HEIGHT,
      Math.min(
        SEARCH_SUGGESTIONS_MAX_HEIGHT,
        effectiveViewportHeight() - (idleTopPadding() + SEARCH_BAR_IDLE_HEIGHT + 12) - 20,
      ),
    ),
  );

  const videoMetrics = computed(() => computeSearchVideoGridMetrics(props.width(), contentWidth()));
  const userMetrics = computed(() =>
    computeSearchResultGridMetrics('user', props.width(), contentWidth()),
  );
  const pgcMetrics = computed(() =>
    computeSearchResultGridMetrics(
      props.store.activeTab() === 'ft' ? 'ft' : 'bangumi',
      props.width(),
      contentWidth(),
    ),
  );
  const liveMetrics = computed(() =>
    computeSearchResultGridMetrics('live', props.width(), contentWidth()),
  );

  const userRows = computed<readonly RowSlice<SearchUserItemView>[]>(() =>
    toRowSlices(props.store.users(), userMetrics().columns, 'user'),
  );
  const pgcRows = computed<readonly RowSlice<SearchPgcItemView>[]>(() =>
    toRowSlices(props.store.pgc(), pgcMetrics().columns, props.store.activeTab()),
  );
  const liveRows = computed<readonly RowSlice<SearchLiveItemView>[]>(() =>
    toRowSlices(props.store.live(), liveMetrics().columns, 'live'),
  );

  const resultsMode = computed<ResultsViewMode>(() => {
    if (initialFailure() !== null) return 'retry';
    if (props.store.isEmpty()) return 'empty';
    if (!props.store.hasResults() && props.store.loading()) return 'skeleton';
    return props.store.activeTab();
  });

  const resultsPadding = computed(() => ({
    left: leftPad(),
    right: rightPad(),
    bottom: bottomPad(),
  }));

  const resultsBody = (resScope: Scope): LimChild => {
    const handleResultsEndReached = (): void => {
      if (untrack(activeLoadFailure)?.phase === 'append') return;
      props.store.loadMore();
    };

    const renderFooter = (footerScope: Scope): LimChild =>
      SearchResultsFooter(footerScope, {
        store: props.store,
        appendFailure,
        onRetryAppend: () => triggerRetry('append'),
        palette,
        interactions: props.interactions,
        reduced: props.reduced,
      });

    const renderGridRowsList = <T>(
      modeScope: Scope,
      opts: {
        readonly rows: Accessor<readonly RowSlice<T>[]>;
        readonly metrics: Accessor<SearchGridMetrics>;
        readonly itemHeight: (row: RowSlice<T>) => number;
        readonly itemKey: (item: T) => string;
        readonly renderCard: (itemScope: Scope, item: Accessor<T>) => LimChild;
      },
    ): LimChild =>
      VirtualList(modeScope, {
        items: opts.rows,
        keyOf: (row) => row.key,
        itemHeight: opts.itemHeight,
        gap: () => opts.metrics().rowGap,
        primary: true,
        width: props.width,
        viewportHeight: resultsViewportHeight,
        padding: resultsPadding,
        initialOffset: untrack(props.store.initialScrollY),
        onEndReached: handleResultsEndReached,
        onController: props.onResultsListController,
        footer: renderFooter,
        renderItem: (rowScope, row) =>
          Grid(
            rowScope,
            {
              columns: () => opts.metrics().columns,
              columnGap: () => opts.metrics().columnGap,
              width: '100%',
              style: fixed({ flexShrink: 0 }),
              visual: fixed({ hit: HitMode.PassThroughSelf }),
            },
            For({ each: () => row().items, key: opts.itemKey, children: opts.renderCard }),
          ),
      });

    const renderResultsList = (modeScope: Scope, mode: ResultsViewMode): LimChild => {
      if (mode === 'retry') {
        return Column(
          modeScope,
          {
            width: props.width,
            height: resultsViewportHeight,
            align: 'center',
            justify: 'center',
            padding: resultsPadding,
            visual: fixed({ hit: HitMode.PassThroughSelf }),
          },
          RetryState(modeScope, {
            failure: initialFailure,
            onRetry: () => triggerRetry('initial'),
            busy: props.store.loading,
            width: contentWidth,
            palette,
            interactions: props.interactions,
            reduced: props.reduced,
            pressInScroll: false,
          }),
        );
      }

      if (mode === 'empty') {
        const emptyBtnHeight = computed(() =>
          props.store.coarse() || props.width() <= NARROW_BREAKPOINT ? 44 : 36,
        );
        return Column(
          modeScope,
          {
            width: props.width,
            height: resultsViewportHeight,
            align: 'center',
            justify: 'start',
            padding: resultsPadding,
            visual: fixed({ hit: HitMode.PassThroughSelf }),
          },
          Column(
            modeScope,
            {
              width: contentWidth,
              height: 224,
              align: 'center',
              justify: 'center',
              gap: 16,
              shrink: 0,
              visual: fixed({ hit: HitMode.PassThroughSelf }),
            },
            Text(modeScope, {
              text: props.store.emptyText,
              fontSize: fixed(13.76),
              fontWeight: fixed(400),
              lineHeight: fixed(13.76 * 1.5),
              color: () => color4f(palette().muted),
              align: fixed('center'),
              maxWidth: () => Math.max(1, contentWidth() - 32),
              maxLines: fixed(2),
            }),
            Show({
              when: props.store.hasActiveFilters,
              children: (btnScope) =>
                PillButton(btnScope, {
                  label: props.store.resetEmptyLabel,
                  variant: fixed('soft'),
                  height: emptyBtnHeight,
                  hitHeight: fixed(44),
                  paddingX: fixed(17),
                  fontSize: fixed(14),
                  fontWeight: fixed(500),
                  palette,
                  interactions: props.interactions,
                  reduced: props.reduced,
                  pressInScroll: false,
                  onClick: () => props.store.resetFilters(),
                }),
            }),
          ),
        );
      }

      if (mode === 'skeleton') {
        return ScrollView(
          modeScope,
          {
            axes: 'vertical',
            primary: true,
            width: props.width,
            height: resultsViewportHeight,
            contentStyle: computed(() => ({
              padding: {
                left: t.LengthPercentage.length(leftPad()),
                right: t.LengthPercentage.length(rightPad()),
                bottom: t.LengthPercentage.length(bottomPad()),
              },
            })),
          },
          SearchSkeletonGrid(modeScope, {
            tab: props.store.activeTab,
            viewportWidth: props.width,
            contentWidth,
            palette,
          }),
        );
      }

      if (mode === 'video') {
        return VirtualGrid(modeScope, {
          items: props.store.videos,
          keyOf: (card, idx) =>
            card.mediaKey.length > 0 ? card.mediaKey : `vid:${card.index}:${idx}`,
          columns: () => videoMetrics().columns,
          rowHeight: () => videoMetrics().rowHeight,
          columnGap: () => videoMetrics().columnGap,
          rowGap: () => videoMetrics().rowGap,
          primary: true,
          width: props.width,
          viewportHeight: resultsViewportHeight,
          padding: resultsPadding,
          initialOffset: untrack(props.store.initialScrollY),
          onEndReached: handleResultsEndReached,
          onController: props.onVideoGridController,
          footer: renderFooter,
          renderItem: (itemScope, card) => {
            const cardData = untrack(card);
            return VideoCard(itemScope, {
              width: () => videoMetrics().cardWidth,
              coverAsset: () => card().coverAsset,
              title: () => card().title,
              author: () => card().author,
              mediaKey: () => card().mediaKey,
              playCount: () => card().playCount,
              duration: () => {
                const ms = card().durationMs;
                return ms > 0 ? formatDurationMs(ms, { compactHour: true }) : null;
              },
              publishDate: () => card().publishTs,
              progress: () => card().progress,
              coarse: props.store.coarse,
              palette,
              interactions: props.interactions,
              reduced: props.reduced,
              onClick: () => props.store.openResult(card().index),
              onAuthorClick: () => {
                const mid = card().authorId.trim();
                if (mid.length > 0 && mid !== '0') props.store.openResultAuthor(mid);
              },
              ...(cardData.canOpenMenu
                ? {
                    onContextMenu: (anchor) => {
                      const c = untrack(card);
                      if (c.canOpenMenu) {
                        props.store.openResultMenu(c.index, [
                          anchor.x,
                          anchor.y,
                          anchor.width,
                          anchor.height,
                        ]);
                      }
                    },
                  }
                : {}),
            });
          },
        });
      }

      if (mode === 'user') {
        return renderGridRowsList(modeScope, {
          rows: userRows,
          metrics: userMetrics,
          itemHeight: () => estimateSearchUserRowHeight(props.width()),
          itemKey: (user) => user.mid || `u:${user.index}`,
          renderCard: (itemScope, user) =>
            SearchUserCard(itemScope, {
              user,
              viewportWidth: props.width,
              coarse: props.store.coarse,
              palette,
              interactions: props.interactions,
              reduced: props.reduced,
              onOpen: () => props.store.openResult(user().index),
              onToggleFollow: () => {
                const u = user();
                props.store.toggleFollowUser(u.index, u.mid);
              },
            }),
        });
      }

      if (mode === 'live') {
        return renderGridRowsList(modeScope, {
          rows: liveRows,
          metrics: liveMetrics,
          itemHeight: () => estimateSearchLiveRowHeight(liveMetrics().cardWidth, props.width()),
          itemKey: (liveItem) => liveItem.roomId || `l:${liveItem.index}`,
          renderCard: (itemScope, liveItem) =>
            SearchLiveCard(itemScope, {
              item: liveItem,
              cardWidth: () => liveMetrics().cardWidth,
              viewportWidth: props.width,
              palette,
              interactions: props.interactions,
              reduced: props.reduced,
              onOpen: () => props.store.openResult(liveItem().index),
              onOpenAuthor: (mid) => props.store.openResultAuthor(mid),
            }),
        });
      }

      return renderGridRowsList(modeScope, {
        rows: pgcRows,
        metrics: pgcMetrics,
        itemHeight: (row) =>
          estimateSearchPgcRowHeight(row.items, pgcMetrics().cardWidth, props.width()),
        itemKey: (pgcItem) => pgcItem.seasonId || pgcItem.mediaKey || `p:${pgcItem.index}`,
        renderCard: (itemScope, pgcItem) =>
          SearchPgcCard(itemScope, {
            item: pgcItem,
            viewportWidth: props.width,
            palette,
            interactions: props.interactions,
            reduced: props.reduced,
            onOpen: () => props.store.openResult(pgcItem().index),
          }),
      });
    };

    return Column(
      resScope,
      {
        width: props.width,
        grow: 1,
        shrink: 1,
        minHeight: 0,
        visual: fixed({ hit: HitMode.PassThroughSelf }),
      },
      SearchResultsHeader(resScope, {
        store: props.store,
        width: props.width,
        contentWidth,
        barWidth,
        leftPad,
        rightPad,
        disclosure: filterDisclosure,
        initialFailure,
        refreshFailure,
        onRetryRefresh: () => triggerRetry('refresh'),
        palette,
        interactions: props.interactions,
        reduced: props.reduced,
      }),
      Column(
        resScope,
        {
          width: props.width,
          height: resultsViewportHeight,
          shrink: 0,
          visual: () => ({
            hit: HitMode.PassThroughSelf,
            ...(tabContentFadeSlot.active()
              ? { layer: { opacity: tabContentFadeSlot.handle } }
              : {}),
          }),
        },
        Show({
          when: resultsMode,
          keyed: true,
          children: (modeScope, modeAccessor) =>
            renderResultsList(modeScope, untrack(modeAccessor)),
        }),
      ),
    );
  };

  return Column(
    scope,
    {
      width: props.width,
      height: effectiveViewportHeight,
      style: fixed({
        position: t.Position.Absolute,
        inset: { left: t.LengthPercentageAuto.length(0), top: t.LengthPercentageAuto.length(0) },
      }),
      visual: fixed({ hit: HitMode.PassThroughSelf }),
    },
    // Results canvas backdrop: stays transparent at t=0 of Idle -> Results (`searchBodyAlpha = 0`)
    // so host `backdrop_layer`'s `leaving_search_bg` fades out smoothly behind the rising glass
    // pill, then settles to opaque `palette().bg` (`searchBodyAlpha = 1`).
    Show({
      when: () => !props.store.idle(),
      children: () =>
        LimNode({
          style: fixed({
            position: t.Position.Absolute,
            inset: {
              left: t.LengthPercentageAuto.length(0),
              top: t.LengthPercentageAuto.length(0),
            },
            size: {
              width: t.Dimension.percent(1),
              height: t.Dimension.percent(1),
            },
          }),
          visual: (): VisualSpec => ({
            hit: HitMode.IgnoreSubtree,
            layer: { opacity: searchBodyAlpha },
            underlay: [{ op: 'shape', paint: { color: color4f(palette().bg) } }],
          }),
        }),
    }),
    Column(
      scope,
      {
        width: props.width,
        align: 'center',
        shrink: 0,
        padding: computed(() => ({ top: idleTopPadding(), left: leftPad(), right: rightPad() })),
        visual: () => {
          const transform = props.store.headerHideSlot();
          return {
            hit: HitMode.PassThroughSelf,
            zIndex: props.store.idle() ? 0 : 1,
            ...(transform ? { transform } : {}),
          };
        },
      },
      SearchBarSection(scope, {
        store: props.store,
        barWidth,
        dark: props.dark,
        dpr,
        glassMode: requestedPillGlassMode,
        ...(props.chrome !== undefined ? { chrome: props.chrome } : {}),
        navLight,
        palette,
        interactions: props.interactions,
        reduced: props.reduced,
        flightSlots: {
          searchShift: searchShift.handle,
          searchIconShift: searchIconShift.handle,
          searchTextShift: searchTextShift,
          searchChromeShift: searchChromeShift,
          searchTextAlpha: world?.textAlpha ?? searchChromeAlpha.handle,
          pillTranslation: pillTranslation.handle,
          pillShapeRect: pillShapeRect.handle,
          iconScale: iconScale.handle,
          toneAlpha: toneAlpha.handle,
        },
        pillWidth,
        onIconSize: iconSize,
        onMountPill: (node) =>
          scope.onCleanup(
            observeWorldRect(node, (rect) => measured({ constraints: untrack(constraints), rect })),
          ),
        pillOrigin: () => [destRect()[0], destRect()[1]] as const,
        onPillSlotsChange: handlePillSlotsChange,
        onTextInputController: props.onTextInputController,
      }),
      SearchBarChromeLayer(scope, {
        store: props.store,
        width: props.width,
        leftPad,
        rightPad,
        barWidth,
        barY: idleTopPadding,
        closeOrigin: () => [destRect()[0] + pillWidth() + SEARCH_BAR_IDLE_GAP, destRect()[1]],
        dark: props.dark,
        dpr,
        ...(props.glassMode !== undefined ? { glassMode: props.glassMode } : {}),
        ...(props.chrome !== undefined ? { chrome: props.chrome } : {}),
        palette,
        interactions: props.interactions,
        reduced: props.reduced,
        searchChromeShift: searchChromeShift,
        searchChromeAlpha: searchChromeAlpha.handle,
      }),
    ),
    Column(
      scope,
      {
        width: props.width,
        grow: 1,
        shrink: 1,
        minHeight: 0,
        visual: fixed({
          hit: HitMode.PassThroughSelf,
          transform: searchBodyShift,
          // Compose text into a transparent group even at full opacity, just
          // like the isolated body used during the return flight.
          layer: { opacity: searchBodyAlpha, paint: {} },
        }),
      },
      Show({
        when: props.store.idle,
        fallback: resultsBody,
        children: (idleScope) =>
          IdleDiscoveryBody(idleScope, {
            store: props.store,
            width: props.width,
            height: idleBodyHeight,
            barWidth,
            leftPad,
            rightPad,
            bottomPad,
            suggestionsMaxHeight,
            initialFailure,
            refreshFailure,
            onRetry: triggerRetry,
            palette,
            interactions: props.interactions,
            reduced: props.reduced,
          }),
      }),
    ),
  );
}

function toSearchStoreInput(address: SearchPageAddress): SearchProjection {
  const projected = address.snapshot?.searchData;
  if (projected !== null && projected !== undefined) return projected;
  const params = address.params ?? {};
  const query = typeof params.query === 'string' ? params.query : '';
  const activeTab = normalizeSearchTab(params.tab);
  return {
    ...DEFAULT_SEARCH_PROJECTION,
    literal: params.literal === true,
    query,
    draft: query,
    activeTab,
    tabs: DEFAULT_SEARCH_TABS.map((tab) => ({ ...tab, active: tab.id === activeTab })),
    loading: address.snapshot?.pending ?? address.loading,
    hasMore: address.snapshot?.next === true,
    coarse: address.coarse === true,
  };
}

function readSearchFrame(address: SearchPageAddress): PageFrame {
  if (address.snapshot?.frame !== undefined) return readPageFrame(address);
  const safe = resolveWindowSafeInsets(address);
  const margin = edgeMargin(address.w);
  const rail = address.w > NARROW_BREAKPOINT ? 60 + margin : 0;
  const left = margin + rail + safe.left;
  const right = margin + safe.right;
  const width = Math.max(1, sanitizeNonNegative(address.w) - left - right);
  const top = Math.max(sanitizeNonNegative(address.top), safe.top);
  const y = top + margin;
  return {
    x: left,
    y,
    width,
    height: Math.max(1, sanitizeNonNegative(address.h) - y),
    top,
    bottom: sanitizeNonNegative(address.bottom) + sanitizeNonNegative(address.mini),
  };
}

export function mountSearchPage(scope: Scope, ctx: SearchPageContext): MountedSearchPage {
  const store = ctx.stores.search;
  const initial = untrack(ctx.address);
  store.sync(
    toSearchStoreInput(initial),
    normalizeLoadFailure(initial.loadFailure),
    initial.generation,
  );
  const node = SearchView(scope, {
    width: () => ctx.address().w,
    height: () => ctx.address().h,
    viewportHeight: () => ctx.address().viewportHeight,
    dpr: () => ctx.address().dpr,
    chrome: () => ctx.address().chrome,
    ...(ctx.stores.chrome !== undefined ? { navLight: ctx.stores.chrome.navLight } : {}),
    frame: () => readSearchFrame(ctx.address()),
    dark: ctx.dark,
    reduced: ctx.reduced,
    store,
    loadFailure: store.loadFailure,
    onRetry: (phase) => store.retry(phase),
    interactions: ctx.interactions,
  });
  return {
    node,
    sync(address: SearchPageAddress) {
      store.sync(
        toSearchStoreInput(address),
        normalizeLoadFailure(address.loadFailure),
        address.generation,
      );
    },
  };
}
