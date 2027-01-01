/**
 * Jump-free Search result skeletons across all 5 tabs, link-fallback resolution card,
 * and shared results stream footer (append retry / loading spinner / end marker).
 */

import {
  For,
  LimNode,
  Show,
  computed,
  fixed,
  untrack,
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import { HitMode, taffy, type DrawOp, type NodeShape, type VisualSpec } from '@lim/ui-core';
import { A11yRole, type InteractionRegistry } from '@lim/signals-widgets';
import {
  Button,
  Card,
  Column,
  Divider,
  Flex,
  Grid,
  Icon,
  RetryState,
  Row,
  Skeleton,
  Spinner,
  Text,
  computeVideoCardHeight,
} from '../../components';
import type { LoadFailure } from '../../contracts/loadFailure';
import type { SearchTabId } from '../../contracts/search';
import type { SearchLinkFallbackView, SearchStore } from '../../stores/search';
import { RADIUS, TYPOGRAPHY, color4f, type ThemePalette } from '../../theme/tokens';
import {
  SEARCH_LIVE_MOBILE_BREAKPOINT,
  computeSearchResultGridMetrics,
  computeSearchVideoGridMetrics,
  searchPgcPosterDims,
  type SearchGridMetrics,
} from './resultCards';

export const SEARCH_END_TEXT = '已浏览全部内容';

export interface SearchSkeletonGridProps {
  readonly tab: Accessor<SearchTabId>;
  readonly viewportWidth: Accessor<number>;
  readonly contentWidth: Accessor<number>;
  readonly palette: Accessor<ThemePalette>;
  readonly count?: number | undefined;
}

export interface LinkFallbackSectionProps {
  readonly fallback: Accessor<SearchLinkFallbackView>;
  readonly store: SearchStore;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly reduced: Accessor<boolean>;
}

export interface SearchResultsFooterProps {
  readonly store: SearchStore;
  readonly appendFailure: Accessor<LoadFailure | null>;
  readonly onRetryAppend: () => void;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly reduced: Accessor<boolean>;
}

function buildSkeletonSurfaceVisual(palette: ThemePalette, radius = 12): VisualSpec {
  const shape: NodeShape = radius > 0 ? { kind: 'SelfRRect', radius } : { kind: 'SelfBox' };
  const underlay: DrawOp[] = [
    { op: 'shape', paint: { color: color4f(palette.surface), antiAlias: true } },
    {
      op: 'shape',
      geometry: { kind: 'SelfRRect', radius, inset: 0.5 },
      paint: { style: 'Stroke', strokeWidth: 1, color: color4f(palette.line), antiAlias: true },
    },
  ];
  return { shape, hit: HitMode.IgnoreSubtree, underlay };
}

function defaultSkeletonCount(tab: SearchTabId, columns: number): number {
  switch (tab) {
    case 'video':
      return Math.max(4, columns * 2);
    case 'user':
      return 6;
    case 'live':
      return 8;
    case 'bangumi':
    case 'ft':
      return 4;
  }
}

function VideoSkeletonCard(
  scope: Scope,
  cardWidth: Accessor<number>,
  palette: Accessor<ThemePalette>,
): LimChild {
  const fill = () => color4f(palette().soft);
  const coverH = computed(() => Math.round((cardWidth() * 9) / 16));
  return Column(
    scope,
    {
      width: cardWidth,
      height: () => computeVideoCardHeight(cardWidth()),
      shrink: 0,
      visual: fixed({ hit: HitMode.IgnoreSubtree }),
    },
    Skeleton(scope, { width: cardWidth, height: coverH, radius: fixed(RADIUS.cover), color: fill }),
    Column(
      scope,
      {
        width: cardWidth,
        gap: 6,
        padding: { top: 8 },
        shrink: 0,
        visual: fixed({ hit: HitMode.IgnoreSubtree }),
      },
      Skeleton(scope, { width: cardWidth, height: fixed(14), radius: fixed(6), color: fill }),
      Skeleton(scope, {
        width: () => Math.max(40, Math.round(cardWidth() * 0.72)),
        height: fixed(14),
        radius: fixed(6),
        color: fill,
      }),
      Skeleton(scope, {
        width: () => Math.max(36, Math.round(cardWidth() * 0.45)),
        height: fixed(12),
        radius: fixed(5),
        color: fill,
      }),
    ),
  );
}

function UserSkeletonCard(
  scope: Scope,
  viewportWidth: Accessor<number>,
  palette: Accessor<ThemePalette>,
): LimChild {
  const t = taffy();
  const fill = () => color4f(palette().soft);
  const isSmall = computed(() => viewportWidth() <= 420);
  const avatar = computed(() => (isSmall() ? 42 : 48));
  const btnW = computed(() => (isSmall() ? 70 : 76));
  const btnH = computed(() => (viewportWidth() <= SEARCH_LIVE_MOBILE_BREAKPOINT ? 40 : 36));

  return LimNode(
    {
      style: () => {
        const small = isSmall();
        const padX = small ? 14.5 : 17.8;
        const padY = small ? 14.5 : 16.2;
        const gap = small ? 11.2 : 14.4;
        return {
          display: t.Display.Flex,
          flexDirection: t.FlexDirection.Row,
          alignItems: t.AlignItems.Center,
          flexShrink: 0,
          gap: { width: t.LengthPercentage.length(gap) },
          size: { width: t.Dimension.percent(1) },
          padding: {
            left: t.LengthPercentage.length(padX),
            right: t.LengthPercentage.length(padX),
            top: t.LengthPercentage.length(padY),
            bottom: t.LengthPercentage.length(padY),
          },
        };
      },
      visual: () => buildSkeletonSurfaceVisual(palette()),
    },
    Skeleton(scope, { width: avatar, height: avatar, radius: () => avatar() * 0.5, color: fill }),
    Column(
      scope,
      { grow: 1, shrink: 1, minWidth: 0, gap: 6, visual: fixed({ hit: HitMode.IgnoreSubtree }) },
      Skeleton(scope, { width: fixed(104), height: fixed(14), radius: fixed(6), color: fill }),
      Skeleton(scope, { width: fixed('100%'), height: fixed(12), radius: fixed(6), color: fill }),
      Skeleton(scope, { width: fixed(88), height: fixed(11), radius: fixed(5.5), color: fill }),
    ),
    Skeleton(scope, { width: btnW, height: btnH, radius: () => btnH() * 0.5, color: fill }),
  );
}

function PgcSkeletonCard(
  scope: Scope,
  viewportWidth: Accessor<number>,
  palette: Accessor<ThemePalette>,
): LimChild {
  const t = taffy();
  const fill = () => color4f(palette().soft);
  const dims = computed(() => searchPgcPosterDims(viewportWidth()));

  return LimNode(
    {
      style: () => {
        const d = dims();
        return {
          display: t.Display.Flex,
          flexDirection: t.FlexDirection.Row,
          alignItems: t.AlignItems.FlexStart,
          flexShrink: 0,
          gap: { width: t.LengthPercentage.length(d.gap) },
          size: { width: t.Dimension.percent(1) },
          padding: {
            left: t.LengthPercentage.length(d.pad),
            right: t.LengthPercentage.length(d.pad),
            top: t.LengthPercentage.length(d.pad),
            bottom: t.LengthPercentage.length(d.pad),
          },
        };
      },
      visual: () => buildSkeletonSurfaceVisual(palette()),
    },
    Skeleton(scope, {
      width: () => dims().posterWidth,
      height: () => dims().posterHeight,
      radius: fixed(10),
      color: fill,
    }),
    Column(
      scope,
      {
        grow: 1,
        shrink: 1,
        minWidth: 0,
        gap: 10,
        padding: { top: 2 },
        visual: fixed({ hit: HitMode.IgnoreSubtree }),
      },
      Skeleton(scope, { width: fixed('100%'), height: fixed(14), radius: fixed(6), color: fill }),
      Skeleton(scope, { width: fixed('100%'), height: fixed(13), radius: fixed(6), color: fill }),
      Skeleton(scope, { width: fixed(110), height: fixed(12), radius: fixed(6), color: fill }),
    ),
  );
}

function LiveSkeletonCard(
  scope: Scope,
  cardWidth: Accessor<number>,
  viewportWidth: Accessor<number>,
  palette: Accessor<ThemePalette>,
): LimChild {
  const fill = () => color4f(palette().soft);
  const isMobile = computed(() => viewportWidth() <= SEARCH_LIVE_MOBILE_BREAKPOINT);
  const coverW = computed(() => {
    const vp = viewportWidth();
    if (vp <= 360) return 104;
    if (vp <= SEARCH_LIVE_MOBILE_BREAKPOINT) return 120;
    return Math.max(1, cardWidth());
  });
  const coverH = computed(() => Math.round((coverW() * 9) / 16));
  const gap = computed(() => (viewportWidth() <= 360 ? 10 : isMobile() ? 12 : 10));

  return Flex(
    scope,
    {
      direction: () => (isMobile() ? 'row' : 'column'),
      align: 'start',
      gap,
      width: '100%',
      shrink: 0,
      visual: fixed({ hit: HitMode.IgnoreSubtree }),
    },
    Skeleton(scope, {
      width: coverW,
      height: coverH,
      radius: () => (isMobile() ? 10 : 12),
      color: fill,
    }),
    Column(
      scope,
      {
        grow: 1,
        shrink: 1,
        minWidth: 0,
        width: () => (isMobile() ? 'auto' : '100%'),
        gap: 6,
        visual: fixed({ hit: HitMode.IgnoreSubtree }),
      },
      Skeleton(scope, { width: fixed('100%'), height: fixed(13), radius: fixed(6), color: fill }),
      Skeleton(scope, { width: fixed(120), height: fixed(13), radius: fixed(6), color: fill }),
      Row(
        scope,
        { align: 'center', gap: 6, visual: fixed({ hit: HitMode.IgnoreSubtree }) },
        Skeleton(scope, { width: fixed(18), height: fixed(18), radius: fixed(9), color: fill }),
        Skeleton(scope, { width: fixed(84), height: fixed(12), radius: fixed(6), color: fill }),
      ),
      Skeleton(scope, { width: fixed(72), height: fixed(11.5), radius: fixed(5.5), color: fill }),
    ),
  );
}

export function SearchSkeletonGrid(scope: Scope, props: SearchSkeletonGridProps): LimChild {
  const metrics = computed<SearchGridMetrics>(() => {
    const tab = props.tab();
    const vp = props.viewportWidth();
    const cw = props.contentWidth();
    return tab === 'video'
      ? computeSearchVideoGridMetrics(vp, cw)
      : computeSearchResultGridMetrics(tab, vp, cw);
  });

  const placeholders = computed<readonly number[]>(() => {
    const total = props.count ?? defaultSkeletonCount(props.tab(), metrics().columns);
    return Array.from({ length: Math.max(1, total) }, (_, i) => i);
  });
  const cardWidth = computed(() => metrics().cardWidth);

  return Grid(
    scope,
    {
      columns: () => metrics().columns,
      columnGap: () => metrics().columnGap,
      rowGap: () => metrics().rowGap,
      width: '100%',
      style: fixed({ flexShrink: 0 }),
      visual: fixed({ hit: HitMode.IgnoreSubtree }),
    },
    For({
      each: placeholders,
      key: (idx) => `${props.tab()}-sk-${idx}`,
      children: (itemScope) => {
        const currentTab = untrack(props.tab);
        if (currentTab === 'video') return VideoSkeletonCard(itemScope, cardWidth, props.palette);
        if (currentTab === 'user')
          return UserSkeletonCard(itemScope, props.viewportWidth, props.palette);
        if (currentTab === 'live') {
          return LiveSkeletonCard(itemScope, cardWidth, props.viewportWidth, props.palette);
        }
        return PgcSkeletonCard(itemScope, props.viewportWidth, props.palette);
      },
    }),
  );
}

export function LinkFallbackSection(scope: Scope, props: LinkFallbackSectionProps): LimChild {
  const t = taffy();
  return Column(
    scope,
    { width: '100%', gap: 12, shrink: 0, visual: fixed({ hit: HitMode.PassThroughSelf }) },
    Row(
      scope,
      {
        width: '100%',
        align: 'center',
        gap: 10,
        wrap: true,
        visual: fixed({ hit: HitMode.PassThroughSelf }),
      },
      Button(scope, {
        variant: 'secondary',
        label: () => props.fallback().editLabel,
        palette: props.palette,
        interactions: props.interactions,
        reduced: props.reduced,
        onClick: () => props.store.editLinkQuery(),
      }),
      Button(scope, {
        variant: 'primary',
        label: () => props.fallback().keywordLabel,
        palette: props.palette,
        interactions: props.interactions,
        reduced: props.reduced,
        onClick: () => props.store.searchAsKeyword(),
      }),
    ),
    Show({
      when: () => {
        const title = props.fallback().resolvedTitle;
        return title !== null && title.trim().length > 0 ? title.trim() : null;
      },
      children: (resScope, titleText) =>
        Column(
          resScope,
          { width: '100%', gap: 12, shrink: 0, visual: fixed({ hit: HitMode.PassThroughSelf }) },
          Divider(resScope, { palette: props.palette }),
          Card(
            resScope,
            {
              palette: props.palette,
              radius: fixed(12),
              outlined: fixed(true),
              padding: fixed({ left: 16, right: 16, top: 12, bottom: 12 }),
              interactions: props.interactions,
              onClick: () => {
                if (props.fallback().canOpenTarget) {
                  props.store.openDirectJump(props.fallback().query);
                }
              },
              a11y: () => ({
                role: A11yRole.Button,
                label: titleText(),
                description: props.fallback().query,
                disabled: !props.fallback().canOpenTarget,
              }),
              style: fixed({
                flexDirection: t.FlexDirection.Row,
                alignItems: t.AlignItems.Center,
                gap: { width: t.LengthPercentage.length(12) },
                size: { width: t.Dimension.percent(1) },
              }),
            },
            Column(
              resScope,
              {
                grow: 1,
                shrink: 1,
                minWidth: 0,
                gap: 3,
                visual: fixed({ hit: HitMode.IgnoreSubtree }),
              },
              Text(resScope, {
                text: titleText,
                fontSize: fixed(14),
                fontWeight: fixed(600),
                color: () => color4f(props.palette().ink),
                maxLines: fixed(1),
                ellipsis: fixed(true),
              }),
              Text(resScope, {
                text: () => props.fallback().query,
                fontSize: fixed(12),
                color: () => color4f(props.palette().muted),
                maxLines: fixed(1),
                ellipsis: fixed(true),
              }),
            ),
            Icon(resScope, {
              name: fixed('chevron'),
              size: fixed(16),
              color: () => color4f(props.palette().muted),
            }),
          ),
        ),
    }),
  );
}

export function SearchResultsFooter(scope: Scope, props: SearchResultsFooterProps): LimChild {
  return Column(
    scope,
    {
      width: '100%',
      align: 'center',
      justify: 'center',
      padding: { top: 16, bottom: 16 },
      shrink: 0,
      visual: fixed({ hit: HitMode.PassThroughSelf }),
    },
    Show({
      when: props.appendFailure,
      children: (failScope) =>
        RetryState(failScope, {
          failure: props.appendFailure,
          onRetry: props.onRetryAppend,
          busy: props.store.loading,
          width: fixed('100%'),
          palette: props.palette,
          interactions: props.interactions,
          reduced: props.reduced,
          pressInScroll: true,
        }),
    }),
    Show({
      when: () => props.appendFailure() === null && props.store.loading() && props.store.hasMore(),
      children: (loadScope) =>
        Row(
          loadScope,
          {
            align: 'center',
            justify: 'center',
            gap: 8,
            height: 32,
            visual: fixed({ hit: HitMode.IgnoreSubtree }),
          },
          Spinner(loadScope, {
            size: fixed(14),
            strokeWidth: fixed(2),
            color: () => color4f(props.palette().muted, 191 / 255),
            palette: props.palette,
            reduced: props.reduced,
          }),
          Text(loadScope, {
            text: fixed('正在加载更多…'),
            fontSize: fixed(TYPOGRAPHY.micro),
            color: () => color4f(props.palette().muted),
            maxLines: fixed(1),
          }),
        ),
    }),
    Show({
      when: () => props.appendFailure() === null && props.store.showEndFooter(),
      children: (endScope) =>
        Text(endScope, {
          text: fixed(SEARCH_END_TEXT),
          fontSize: fixed(TYPOGRAPHY.micro),
          color: () => color4f(props.palette().muted),
          align: fixed('center'),
          maxLines: fixed(1),
        }),
    }),
  );
}
