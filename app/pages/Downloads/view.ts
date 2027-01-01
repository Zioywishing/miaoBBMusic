import {
  LimNode,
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
  RetryState,
  VirtualList,
  createTabContentFade,
  type SpacingInput,
  type VirtualListController,
} from '../../components';
import { normalizeLoadFailure, type LoadFailure } from '../../contracts/loadFailure';
import type { DownloadsProjection } from '../../contracts/downloads';
import type { PageFrame } from '../../contracts/page';
import type { PageInput } from '../../contracts/sections';
import type { DomainStores } from '../../stores/domains';
import {
  DEFAULT_DOWNLOADS_PROJECTION,
  normalizeDownloadTab,
  type DownloadItemView,
  type DownloadsPageStore,
} from '../../stores/downloads';
import { resolvePalette } from '../../theme/tokens';
import { readPageFrame } from '../../utils/collections';
import { buildStorageSummaryCard, computeStorageCardHeight } from './storageCard';
import {
  DOWNLOADS_CARD_RADIUS,
  buildSkeletonCard,
  computeDownloadControlHeight,
  computeDownloadItemHeight,
  renderDownloadRow,
  type TaskRowContext,
} from './taskRow';
import { buildFilterToolbar } from './toolbar';

export {
  DOWNLOADS_CARD_RADIUS,
  computeDownloadControlHeight,
  computeDownloadItemHeight,
  computeStorageCardHeight,
};

export const DOWNLOADS_MAX_WIDTH = 768;
export const DOWNLOADS_EMPTY_CARD_HEIGHT = 280;

const EMPTY_LIST: readonly DownloadItemView[] = Object.freeze([]);

export type DownloadsPageAddress = PageInput & {
  readonly viewportHeight: number;
  readonly failed: boolean;
  readonly generation: string;
};

export interface DownloadsPageContext {
  readonly address: Accessor<DownloadsPageAddress>;
  readonly dark: Accessor<boolean>;
  readonly reduced: Accessor<boolean>;
  readonly interactions: InteractionRegistry;
  readonly stores: Pick<DomainStores, 'downloads'>;
}

export interface MountedDownloadsPage {
  readonly node: LimChild;
  readonly sync: (address: DownloadsPageAddress) => void;
}

export interface DownloadsViewProps {
  readonly width: Accessor<number>;
  readonly height: Accessor<number>;
  readonly viewportHeight: Accessor<number>;
  readonly frame: Accessor<PageFrame>;
  readonly dark: Accessor<boolean>;
  readonly reduced: Accessor<boolean>;
  readonly store: DownloadsPageStore;
  readonly interactions: InteractionRegistry;
  readonly onListController?: ((ctrl: VirtualListController) => void) | undefined;
}

export interface DownloadsContentGeometry {
  readonly contentWidth: number;
  readonly paddingLeft: number;
  readonly paddingRight: number;
  readonly paddingTop: number;
  readonly paddingBottom: number;
}

export function computeDownloadsContentGeometry(
  width: number,
  frame: PageFrame,
): DownloadsContentGeometry {
  const contentWidth = Math.max(1, Math.min(frame.width, DOWNLOADS_MAX_WIDTH));
  const paddingLeft = Math.max(0, frame.x + (frame.width - contentWidth) * 0.5);
  const paddingRight = Math.max(0, width - paddingLeft - contentWidth);
  return {
    contentWidth,
    paddingLeft,
    paddingRight,
    paddingTop: frame.y + 8,
    paddingBottom: frame.bottom + 24,
  };
}

export function DownloadsView(scope: Scope, props: DownloadsViewProps): LimChild {
  const t = taffy();

  const palette = computed(() => resolvePalette(props.dark()));
  const geometry = computed(() => computeDownloadsContentGeometry(props.width(), props.frame()));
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

  // Shared 160 ms fade-in slot synchronized with 3-tab SegmentedControl switches.
  const contentFadeSlot = createTabContentFade(scope, props.store.tab, props.reduced);

  const initialFailure = computed<LoadFailure | null>(() => {
    const f = props.store.loadFailure();
    return f !== null && f.phase === 'initial' && props.store.visibleItems().length === 0
      ? f
      : null;
  });
  const refreshFailure = computed<LoadFailure | null>(() => {
    const f = props.store.loadFailure();
    return f !== null && f.phase === 'refresh' ? f : null;
  });
  const appendFailure = computed<LoadFailure | null>(() => {
    const f = props.store.loadFailure();
    return f !== null && f.phase === 'append' ? f : null;
  });

  const listItems = computed<readonly DownloadItemView[]>(() =>
    props.store.showSkeleton() ? EMPTY_LIST : props.store.visibleItems(),
  );

  const rowCtx: TaskRowContext = {
    width: props.width,
    contentWidth,
    palette,
    reduced: props.reduced,
    store: props.store,
    interactions: props.interactions,
    contentFadeActive: contentFadeSlot.active,
    contentFadeHandle: contentFadeSlot.handle,
  };

  function buildEmptyCard(footerScope: Scope): LimChild {
    return Card(
      footerScope,
      {
        palette,
        width: contentWidth,
        radius: DOWNLOADS_CARD_RADIUS,
        outlined: true,
        style: fixed({
          flexShrink: 0,
          justifyContent: t.JustifyContent.Center,
        }),
      },
      EmptyState(footerScope, {
        icon: fixed('downloads'),
        iconTone: 'subtle',
        compact: true,
        minHeight: () => Math.max(280, Math.round(props.viewportHeight() * 0.45)),
        title: props.store.emptyTitle,
        description: props.store.emptyHint,
        palette,
        interactions: props.interactions,
        reduced: props.reduced,
      }),
    );
  }

  return VirtualList(scope, {
    items: listItems,
    keyOf: (item) => item.id,
    itemHeight: (item) => computeDownloadItemHeight(props.width(), props.store.coarse(), item),
    viewportHeight: props.viewportHeight,
    primary: true,
    width: props.width,
    overscan: 3,
    padding: pagePadding,
    onController: props.onListController,
    style: fixed({
      position: t.Position.Absolute,
      inset: {
        left: t.LengthPercentageAuto.length(0),
        top: t.LengthPercentageAuto.length(0),
      },
    }),
    header: (headerScope) =>
      Column(
        headerScope,
        {
          width: contentWidth,
          gap: 18,
          padding: { bottom: 18 },
          shrink: 0,
        },
        Show({
          when: refreshFailure,
          children: (bannerScope) =>
            RetryState(bannerScope, {
              failure: refreshFailure,
              onRetry: () => props.store.retry('refresh'),
              busy: props.store.loading,
              width: contentWidth,
              palette,
              interactions: props.interactions,
              reduced: props.reduced,
              pressInScroll: true,
            }),
        }),
        buildStorageSummaryCard(headerScope, {
          width: props.width,
          contentWidth,
          palette,
          reduced: props.reduced,
          store: props.store,
          interactions: props.interactions,
        }),
        buildFilterToolbar(headerScope, {
          width: props.width,
          contentWidth,
          palette,
          reduced: props.reduced,
          store: props.store,
          interactions: props.interactions,
        }),
      ),
    renderItem: (itemScope, item, index) => renderDownloadRow(itemScope, item, index, rowCtx),
    footer: () =>
      LimNode(
        {
          style: () => ({
            display: t.Display.Flex,
            flexDirection: t.FlexDirection.Column,
            flexShrink: 0,
            size: { width: t.Dimension.length(contentWidth()) },
          }),
          visual: () => ({
            hit: HitMode.PassThroughSelf,
            ...(contentFadeSlot.active() ? { layer: { opacity: contentFadeSlot.handle } } : {}),
          }),
        },
        Show({
          when: initialFailure,
          children: (retryScope) =>
            RetryState(retryScope, {
              failure: initialFailure,
              onRetry: () => props.store.retry('initial'),
              busy: props.store.loading,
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
            buildSkeletonCard(skelScope, {
              width: props.width,
              contentWidth,
              palette,
              coarse: props.store.coarse,
            }),
        }),
        Show({
          when: () =>
            initialFailure() === null &&
            !props.store.showSkeleton() &&
            props.store.visibleItems().length === 0,
          children: buildEmptyCard,
        }),
        Show({
          when: appendFailure,
          children: (appendScope) =>
            RetryState(appendScope, {
              failure: appendFailure,
              onRetry: () => props.store.retry('append'),
              busy: props.store.loading,
              width: contentWidth,
              palette,
              interactions: props.interactions,
              reduced: props.reduced,
              pressInScroll: true,
              style: fixed({
                margin: { top: t.LengthPercentageAuto.length(12) },
              }),
            }),
        }),
      ),
  });
}

function toDownloadsProjection(address: DownloadsPageAddress): DownloadsProjection {
  const data = address.snapshot?.downloadsData;
  if (data !== undefined && data !== null) {
    return data;
  }
  return {
    ...DEFAULT_DOWNLOADS_PROJECTION,
    known: false,
    loading: address.loading,
    tab: normalizeDownloadTab(address.params?.tab),
    coarse: address.coarse === true,
  };
}

export function mountDownloadsPage(scope: Scope, ctx: DownloadsPageContext): MountedDownloadsPage {
  const initial = untrack(ctx.address);
  const store = ctx.stores.downloads;
  store.sync(toDownloadsProjection(initial), normalizeLoadFailure(initial.loadFailure));
  const node = DownloadsView(scope, {
    width: () => ctx.address().w,
    height: () => ctx.address().h,
    viewportHeight: () => ctx.address().viewportHeight,
    frame: () => readPageFrame(ctx.address()),
    dark: ctx.dark,
    reduced: ctx.reduced,
    store,
    interactions: ctx.interactions,
  });
  return {
    node,
    sync(address: DownloadsPageAddress) {
      store.sync(toDownloadsProjection(address), normalizeLoadFailure(address.loadFailure));
    },
  };
}
