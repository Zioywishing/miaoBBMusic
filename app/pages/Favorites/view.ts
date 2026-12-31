import {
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
  Column,
  type SpacingInput,
  type TabItem,
  type VirtualListController,
} from '../../components';
import { normalizeLoadFailure, type LoadFailure } from '../../contracts/loadFailure';
import type { FavoritesMode, FavoritesProjection } from '../../contracts/favorites';
import type { PageFrame } from '../../contracts/page';
import type { PageInput } from '../../contracts/sections';
import type { DomainStores } from '../../stores/domains';
import {
  DEFAULT_FAVORITES_PROJECTION,
  type FavoritesStore,
  type FavoritesTopTabId,
} from '../../stores/favorites';
import { NARROW_BREAKPOINT, resolvePalette } from '../../theme/tokens';
import { CloudDetailPane, CloudMobileFoldersBranch, CloudWideSplitBranch } from './cloudView';
import { LocalDetailPane, LocalMobileFoldersBranch, LocalWideBranch } from './localView';
import {
  PGC_COMPACT_BREAKPOINT,
  PGC_SEASON_SKELETON_COUNT,
  PGC_SMALL_BREAKPOINT,
  PgcFollowView,
  computePgcSeasonCardMetrics,
  computePgcSeasonColumns,
} from './pgcFollowView';
import {
  PGC_TIMELINE_DAY_SKELETON_COUNT,
  PGC_TIMELINE_EPISODE_SKELETON_COUNT,
  PgcTimelineView,
  computePgcTimelineCardMetrics,
  computePgcTimelineColumns,
} from './pgcTimelineView';
import { PickerBranch } from './pickerView';
import {
  FAVORITES_CLOUD_RAIL_WIDTH,
  FAVORITES_FOLDER_SKELETON_COUNT,
  FAVORITES_MAX_WIDTH,
  FAVORITES_MOBILE_BREAKPOINT,
  FAVORITES_PICKER_MAX_WIDTH,
  FAVORITES_SMALL_BREAKPOINT,
  FAVORITES_TOP_TABS_HEIGHT,
  FAVORITES_TOP_TABS_TOTAL_HEIGHT,
  FAVORITES_VIDEO_SKELETON_COUNT,
  FavoritesGateBranch,
  FavoritesTopTabs,
  computeFavoritesContentGeometry,
  computeFavoritesControlHeight,
  computeLocalRailWidth,
  computeVideoGridColumns,
  computeVideoRowHeight,
  readFavoritesFrame,
  type FavoritesBranchSharedProps,
  type FavoritesContentGeometry,
} from './shared';

export {
  FAVORITES_CLOUD_RAIL_WIDTH,
  FAVORITES_FOLDER_SKELETON_COUNT,
  FAVORITES_MAX_WIDTH,
  FAVORITES_MOBILE_BREAKPOINT,
  FAVORITES_PICKER_MAX_WIDTH,
  FAVORITES_SMALL_BREAKPOINT,
  FAVORITES_TOP_TABS_HEIGHT,
  FAVORITES_VIDEO_SKELETON_COUNT,
  PGC_COMPACT_BREAKPOINT,
  PGC_SEASON_SKELETON_COUNT,
  PGC_SMALL_BREAKPOINT,
  PGC_TIMELINE_DAY_SKELETON_COUNT,
  PGC_TIMELINE_EPISODE_SKELETON_COUNT,
  computeFavoritesContentGeometry,
  computeFavoritesControlHeight,
  computeLocalRailWidth,
  computePgcSeasonCardMetrics,
  computePgcSeasonColumns,
  computePgcTimelineCardMetrics,
  computePgcTimelineColumns,
  computeVideoGridColumns,
  computeVideoRowHeight,
  type FavoritesContentGeometry,
};

export type FavoritesPageAddress = PageInput & {
  readonly viewportHeight: number;
  readonly failed: boolean;
  readonly generation: string;
};

export interface FavoritesPageContext {
  readonly address: Accessor<FavoritesPageAddress>;
  readonly dark: Accessor<boolean>;
  readonly reduced: Accessor<boolean>;
  readonly interactions: InteractionRegistry;
  readonly stores: Pick<DomainStores, 'favorites'>;
}

export interface MountedFavoritesPage {
  readonly node: LimChild;
  readonly sync: (address: FavoritesPageAddress) => void;
}

export interface FavoritesViewProps {
  readonly width: Accessor<number>;
  readonly height: Accessor<number>;
  readonly viewportHeight: Accessor<number>;
  readonly frame: Accessor<PageFrame>;
  readonly dark: Accessor<boolean>;
  readonly reduced: Accessor<boolean>;
  readonly store: FavoritesStore;
  readonly interactions: InteractionRegistry;
  readonly onListController?: ((ctrl: VirtualListController) => void) | undefined;
}

type FavoritesBranchKey =
  | 'gate'
  | 'pgc'
  | 'timeline'
  | 'picker'
  | 'local-mobile-folders'
  | 'local-mobile-detail'
  | 'local-wide'
  | 'cloud-mobile-folders'
  | 'cloud-mobile-detail'
  | 'cloud-wide-split'
  | 'cloud-wide-external';

export function FavoritesView(scope: Scope, props: FavoritesViewProps): LimChild {
  const t = taffy();

  const palette = computed(() => resolvePalette(props.dark()));
  const isWide = computed(() => props.width() > NARROW_BREAKPOINT);
  const isMobile = computed(() => props.width() <= FAVORITES_MOBILE_BREAKPOINT);
  const ctlHeight = computed(() =>
    computeFavoritesControlHeight(props.width(), props.store.coarse()),
  );

  const geometry = computed(() => computeFavoritesContentGeometry(props.width(), props.frame()));
  const contentWidth = computed(() => geometry().contentWidth);
  const pagePadding = computed<SpacingInput>(() => {
    const g = geometry();
    return {
      left: g.paddingLeft,
      right: g.paddingRight,
      top: g.paddingTop,
      bottom: g.paddingBottom,
    };
  });

  const topTabItems = computed<readonly TabItem<FavoritesTopTabId>[]>(() =>
    props.store.topTabs().map((tab) => ({ id: tab.id, label: tab.label })),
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

  const branchKey = computed<FavoritesBranchKey>(() => {
    if (props.store.gate() !== null) return 'gate';
    const mode = props.store.mode();
    if (mode === 'pgc') return 'pgc';
    if (mode === 'timeline') return 'timeline';
    if (mode === 'picker') return 'picker';
    if (mode === 'cloud') {
      const c = props.store.cloud();
      if (isWide()) {
        return c?.external === true ? 'cloud-wide-external' : 'cloud-wide-split';
      }
      if (c !== null && !c.external && !c.hasFolderParam) {
        return 'cloud-mobile-folders';
      }
      return 'cloud-mobile-detail';
    }
    if (isWide()) return 'local-wide';
    const l = props.store.local();
    if (
      l !== null &&
      !l.hasFolderParam &&
      (l.folders.length > 0 || l.loading || props.store.loading())
    ) {
      return 'local-mobile-folders';
    }
    return 'local-mobile-detail';
  });

  const splitBodyHeight = computed(() => {
    const g = geometry();
    const tabsH = props.store.organize() ? 0 : FAVORITES_TOP_TABS_TOTAL_HEIGHT;
    return Math.max(160, props.viewportHeight() - g.paddingTop - tabsH);
  });

  const renderTopTabs = (): LimChild =>
    FavoritesTopTabs({
      contentWidth,
      isMobile,
      topTabItems,
      palette,
      reduced: props.reduced,
      interactions: props.interactions,
      store: props.store,
    });

  const sharedBranchProps: FavoritesBranchSharedProps = {
    width: props.width,
    viewportHeight: props.viewportHeight,
    geometry,
    contentWidth,
    pagePadding,
    splitBodyHeight,
    isWide,
    isMobile,
    ctlHeight,
    palette,
    reduced: props.reduced,
    store: props.store,
    interactions: props.interactions,
    initialFailure,
    refreshFailure,
    appendFailure,
    renderTopTabs,
    onListController: props.onListController,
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
    Show({
      when: branchKey,
      keyed: true,
      children: (branchScope, activeBranch) => {
        const current = untrack(activeBranch);
        switch (current) {
          case 'gate':
            return FavoritesGateBranch(branchScope, sharedBranchProps);
          case 'pgc':
            return PgcFollowView(branchScope, {
              width: props.width,
              viewportHeight: props.viewportHeight,
              contentWidth,
              pagePadding,
              palette,
              reduced: props.reduced,
              store: props.store,
              interactions: props.interactions,
              topHeader: renderTopTabs,
              onListController: props.onListController,
            });
          case 'timeline':
            return PgcTimelineView(branchScope, {
              width: props.width,
              viewportHeight: props.viewportHeight,
              contentWidth,
              pagePadding,
              palette,
              reduced: props.reduced,
              store: props.store,
              interactions: props.interactions,
              topHeader: renderTopTabs,
              onListController: props.onListController,
            });
          case 'picker':
            return PickerBranch(branchScope, sharedBranchProps);
          case 'local-mobile-folders':
            return LocalMobileFoldersBranch(branchScope, sharedBranchProps);
          case 'local-mobile-detail':
            return LocalDetailPane(branchScope, sharedBranchProps, {
              paneWidth: contentWidth,
              listWidth: props.width,
              listHeight: props.viewportHeight,
              listPadding: pagePadding,
              includeTopTabs: true,
            });
          case 'local-wide':
            return LocalWideBranch(branchScope, sharedBranchProps);
          case 'cloud-mobile-folders':
            return CloudMobileFoldersBranch(branchScope, sharedBranchProps);
          case 'cloud-mobile-detail':
            return CloudDetailPane(branchScope, sharedBranchProps, {
              paneWidth: contentWidth,
              listWidth: props.width,
              listHeight: props.viewportHeight,
              listPadding: pagePadding,
              includeTopTabs: true,
              showBackButton: () =>
                props.store.cloud()?.external !== true &&
                (props.store.cloud()?.folders.length ?? 0) > 0,
            });
          case 'cloud-wide-external':
            return CloudDetailPane(branchScope, sharedBranchProps, {
              paneWidth: contentWidth,
              listWidth: props.width,
              listHeight: props.viewportHeight,
              listPadding: pagePadding,
              includeTopTabs: true,
              showBackButton: () => false,
            });
          case 'cloud-wide-split':
            return CloudWideSplitBranch(branchScope, sharedBranchProps);
        }
      },
    }),
  );
}

function resolveFallbackMode(address: FavoritesPageAddress): FavoritesMode {
  const params = address.params;
  if (params?.pick) return 'picker';
  const tab = params?.tab;
  if (tab === 'cloud') return 'cloud';
  if (tab === 'timeline') return 'timeline';
  if (tab === 'pgc') return 'pgc';
  return 'local';
}

export function toFavoritesProjection(address: FavoritesPageAddress): FavoritesProjection {
  const projected = address.snapshot?.favoritesData;
  if (projected !== undefined && projected !== null) {
    return projected;
  }
  const mode = resolveFallbackMode(address);
  return {
    ...DEFAULT_FAVORITES_PROJECTION,
    mode,
    organize: false,
    authRequired: mode === 'cloud' && address.snapshot?.authenticated === false,
    loading: address.loading,
    pending: address.snapshot?.pending === true,
    coarse: address.coarse === true,
  };
}

export function mountFavoritesPage(scope: Scope, ctx: FavoritesPageContext): MountedFavoritesPage {
  const store = ctx.stores.favorites;
  const initial = untrack(ctx.address);
  store.sync(toFavoritesProjection(initial), normalizeLoadFailure(initial.loadFailure));
  const node = FavoritesView(scope, {
    width: () => ctx.address().w,
    height: () => ctx.address().h,
    viewportHeight: () => ctx.address().viewportHeight,
    frame: () => readFavoritesFrame(ctx.address()),
    dark: ctx.dark,
    reduced: ctx.reduced,
    store,
    interactions: ctx.interactions,
  });
  return {
    node,
    sync(address: FavoritesPageAddress) {
      store.sync(toFavoritesProjection(address), normalizeLoadFailure(address.loadFailure));
    },
  };
}
