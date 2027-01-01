import {
  Show,
  computed,
  fixed,
  untrack,
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import { HitMode, taffy, type TaffyStyle } from '@lim/ui-core';
import type { InteractionRegistry } from '@lim/signals-widgets';
import { Column, RetryState, ScrollView } from '../../components';
import {
  normalizeLoadFailure,
  sameLoadFailure,
  type LoadFailure,
} from '../../contracts/loadFailure';
import type { PageFrame } from '../../contracts/page';
import type { PluginDetailProjection } from '../../contracts/plugins';
import type { PageInput } from '../../contracts/sections';
import type { DomainStores } from '../../stores/domains';
import { EMPTY_PLUGIN_DETAIL, type PluginDetailStore } from '../../stores/plugins';
import { edgeMargin, resolvePalette } from '../../theme/tokens';
import { readPageFrame } from '../../utils/collections';
import { PluginControlsSection } from './controlsSection';
import {
  PLUGIN_PANEL_SKELETON_HEIGHT,
  PluginDisabledSection,
  PluginErrorSection,
  PluginHeaderSection,
  PluginLoadingView,
  PluginMbxVersionSection,
  PluginMissingView,
  PluginModelsSection,
  PluginStatusAndControllerSection,
} from './headerAndStatus';

export { PLUGIN_PANEL_SKELETON_HEIGHT };
export const PLUGIN_DETAIL_MAX_CONTENT_WIDTH = 640;

export type PluginDetailPageAddress = PageInput & {
  readonly viewportHeight: number;
  readonly failed: boolean;
  readonly generation: string;
};

export interface PluginDetailPageContext {
  readonly address: Accessor<PluginDetailPageAddress>;
  readonly dark: Accessor<boolean>;
  readonly reduced: Accessor<boolean>;
  readonly interactions: InteractionRegistry;
  readonly stores: Pick<DomainStores, 'pluginDetail'>;
}

export interface MountedPluginDetailPage {
  readonly node: LimChild;
  readonly sync: (address: PluginDetailPageAddress) => void;
}

export interface PluginDetailViewProps {
  readonly width: Accessor<number>;
  readonly height: Accessor<number>;
  readonly viewportHeight: Accessor<number>;
  readonly frame: Accessor<PageFrame>;
  readonly dark: Accessor<boolean>;
  readonly reduced: Accessor<boolean>;
  readonly store: PluginDetailStore;
  readonly interactions: InteractionRegistry;
}

function toDetailProjection(address: PluginDetailPageAddress): PluginDetailProjection {
  const data = address.snapshot?.pluginDetailData;
  if (data !== undefined && data !== null) {
    return data;
  }
  return {
    ...EMPTY_PLUGIN_DETAIL,
    pluginId: typeof address.params?.id === 'string' ? address.params.id : '',
    loading: address.snapshot?.pending ?? address.loading,
  };
}

export function PluginDetailView(scope: Scope, props: PluginDetailViewProps): LimChild {
  const t = taffy();

  const palette = computed(() => resolvePalette(props.dark()));
  const contentWidth = computed(() =>
    Math.min(Math.max(1, props.frame().width), PLUGIN_DETAIL_MAX_CONTENT_WIDTH),
  );

  const fullFailure = computed<LoadFailure | null>(() => {
    const f = props.store.loadFailure();
    return f !== null && f.phase === 'initial' && props.store.activeItem() === null ? f : null;
  });

  const bannerFailure = computed<LoadFailure | null>((prev) => {
    const f = props.store.loadFailure();
    if (f === null || fullFailure() !== null) return null;
    const next: LoadFailure = f.phase === 'refresh' ? f : { ...f, phase: 'refresh' };
    return prev !== undefined && sameLoadFailure(prev, next) ? prev : next;
  });

  const pageContentStyle = computed<TaffyStyle>(() => {
    const f = props.frame();
    const w = props.width();
    const available = Math.max(1, f.width);
    const colW = Math.min(available, PLUGIN_DETAIL_MAX_CONTENT_WIDTH);
    const leftPad = f.x + Math.max(0, (available - colW) * 0.5);
    const rightPad = Math.max(0, w - leftPad - colW);
    const topPad = f.y + 8;
    const bottomPad = f.bottom + edgeMargin(w);
    return {
      padding: {
        left: t.LengthPercentage.length(leftPad),
        right: t.LengthPercentage.length(rightPad),
        top: t.LengthPercentage.length(topPad),
        bottom: t.LengthPercentage.length(bottomPad),
      },
      gap: {
        height: t.LengthPercentage.length(12),
      },
    };
  });

  const baseSectionProps = {
    contentWidth,
    palette,
    reduced: props.reduced,
    store: props.store,
    interactions: props.interactions,
  } as const;

  const body = Show({
    when: props.store.activeItem,
    fallback: () =>
      Show({
        when: props.store.loading,
        children: (loadingScope) => PluginLoadingView(loadingScope, baseSectionProps),
        fallback: (missingScope) => PluginMissingView(missingScope, baseSectionProps),
      }),
    children: (detailScope, item) => {
      const controlsReady = computed<boolean>(() => {
        const cur = item();
        return cur.connected && cur.ready;
      });
      const itemSectionProps = {
        ...baseSectionProps,
        item,
      } as const;

      return Column(
        detailScope,
        {
          width: contentWidth,
          gap: 12,
          shrink: 0,
          visual: fixed({ hit: HitMode.PassThroughSelf }),
        },
        PluginHeaderSection(detailScope, itemSectionProps),
        PluginErrorSection(detailScope, itemSectionProps),
        PluginMbxVersionSection(detailScope, itemSectionProps),
        PluginModelsSection(detailScope, itemSectionProps),
        Show({
          when: () => item().enabled,
          fallback: (disabledScope) => PluginDisabledSection(disabledScope, itemSectionProps),
          children: (enabledScope) =>
            Column(
              enabledScope,
              {
                width: contentWidth,
                gap: 12,
                shrink: 0,
                visual: fixed({ hit: HitMode.PassThroughSelf }),
              },
              PluginStatusAndControllerSection(enabledScope, itemSectionProps),
              PluginControlsSection(enabledScope, {
                ...itemSectionProps,
                controlsReady,
              }),
            ),
        }),
      );
    },
  });

  return ScrollView(
    scope,
    {
      axes: 'vertical',
      primary: true,
      width: props.width,
      height: props.viewportHeight,
      style: fixed({
        position: t.Position.Absolute,
        inset: {
          left: t.LengthPercentageAuto.length(0),
          top: t.LengthPercentageAuto.length(0),
        },
      }),
      contentStyle: pageContentStyle,
    },
    Show({
      when: bannerFailure,
      children: (bannerScope) =>
        RetryState(bannerScope, {
          failure: bannerFailure,
          title: () => (props.store.loadFailure()?.phase === 'initial' ? '加载失败' : undefined),
          onRetry: () => props.store.retryLoad(),
          busy: props.store.loading,
          width: contentWidth,
          palette,
          interactions: props.interactions,
          reduced: props.reduced,
          pressInScroll: true,
        }),
    }),
    Show({
      when: fullFailure,
      children: (retryScope) =>
        RetryState(retryScope, {
          failure: fullFailure,
          onRetry: () => props.store.retryLoad('initial'),
          busy: props.store.loading,
          width: contentWidth,
          palette,
          interactions: props.interactions,
          reduced: props.reduced,
          pressInScroll: true,
        }),
      fallback: () => body,
    }),
  );
}

export function mountPluginDetailPage(
  scope: Scope,
  ctx: PluginDetailPageContext,
): MountedPluginDetailPage {
  const store = ctx.stores.pluginDetail;
  const initial = untrack(ctx.address);
  store.sync(toDetailProjection(initial), normalizeLoadFailure(initial.loadFailure));
  const node = PluginDetailView(scope, {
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
    sync(address: PluginDetailPageAddress) {
      store.sync(toDetailProjection(address), normalizeLoadFailure(address.loadFailure));
    },
  };
}
