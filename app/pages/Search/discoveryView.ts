/**
 * Search home discovery stream: search history card, trending hot-search board,
 * load-issue warning cards, and the idle discovery body container.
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
import { HitMode, taffy, type DrawOp, type TaffyStyle, type VisualSpec } from '@lim/ui-core';
import { A11yRole, useInteractive, type InteractionRegistry } from '@lim/signals-widgets';
import {
  Button,
  Card,
  Column,
  Divider,
  Grid,
  Icon,
  IconActionButton,
  RetryState,
  Row,
  ScrollView,
  Text,
} from '../../components';
import type { LoadFailure, LoadFailurePhase } from '../../contracts/loadFailure';
import type { LoadIssue } from '../../contracts/page';
import {
  LeavingDiscoverySnapshotView,
  SEARCH_HISTORY_CLEAR,
  SEARCH_HISTORY_HEADING,
  SEARCH_HOT_HEADING,
  type LeavingDiscoverySnapshotViewProps,
} from '../../features/search/leavingSnapshot';
import type { SearchStore } from '../../stores/search';
import { HIT_TARGET_MIN, color4f, type ThemePalette } from '../../theme/tokens';
import { SEARCH_LIVE_MOBILE_BREAKPOINT } from './resultCards';
import { DirectJumpCard, SuggestionsCard } from './searchBar';
import { LinkFallbackSection } from './skeletons';

export {
  LeavingDiscoverySnapshotView,
  SEARCH_HISTORY_CLEAR,
  SEARCH_HISTORY_HEADING,
  SEARCH_HOT_HEADING,
  type LeavingDiscoverySnapshotViewProps,
};

export interface SearchHistoryCardProps {
  readonly store: SearchStore;
  readonly viewportWidth: Accessor<number>;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly reduced: Accessor<boolean>;
}

export interface TrendingHotCardProps {
  readonly store: SearchStore;
  readonly viewportWidth: Accessor<number>;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly reduced: Accessor<boolean>;
}

export interface IdleDiscoveryBodyProps {
  readonly store: SearchStore;
  readonly width: Accessor<number>;
  readonly height: Accessor<number>;
  readonly barWidth: Accessor<number>;
  readonly leftPad: Accessor<number>;
  readonly rightPad: Accessor<number>;
  readonly bottomPad: Accessor<number>;
  readonly suggestionsMaxHeight: Accessor<number>;
  readonly initialFailure: Accessor<LoadFailure | null>;
  readonly refreshFailure: Accessor<LoadFailure | null>;
  readonly onRetry: (phase: LoadFailurePhase) => void;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly reduced: Accessor<boolean>;
}

export function IssueCard(
  scope: Scope,
  issue: Accessor<LoadIssue>,
  palette: Accessor<ThemePalette>,
): LimChild {
  const t = taffy();
  return LimNode(
    {
      style: fixed<TaffyStyle>({
        display: t.Display.Flex,
        flexDirection: t.FlexDirection.Column,
        flexShrink: 0,
        gap: { height: t.LengthPercentage.length(4) },
        size: { width: t.Dimension.percent(1) },
        padding: {
          left: t.LengthPercentage.length(14),
          right: t.LengthPercentage.length(14),
          top: t.LengthPercentage.length(10),
          bottom: t.LengthPercentage.length(10),
        },
      }),
      visual: (): VisualSpec => {
        const p = palette();
        const underlay: DrawOp[] = [
          {
            op: 'shape',
            paint: { color: color4f(p.danger, p.dark ? 33 / 255 : 23 / 255), antiAlias: true },
          },
          {
            op: 'shape',
            geometry: { kind: 'SelfRRect', radius: 10, inset: 0.5 },
            paint: {
              style: 'Stroke',
              strokeWidth: 1,
              color: color4f(p.danger, 61 / 255),
              antiAlias: true,
            },
          },
        ];
        return { shape: { kind: 'SelfRRect', radius: 10 }, hit: HitMode.IgnoreSubtree, underlay };
      },
    },
    Show({
      when: () => {
        const label = issue().label.trim();
        return label.length > 0 ? label : null;
      },
      children: (labelScope, labelText) =>
        Text(labelScope, {
          text: labelText,
          fontSize: fixed(13),
          fontWeight: fixed(600),
          color: () => color4f(palette().danger),
          maxLines: fixed(1),
        }),
    }),
    Text(scope, {
      text: () => issue().detail,
      fontSize: fixed(12.5),
      color: () => color4f(palette().danger),
      maxLines: fixed(3),
    }),
  );
}

export function SearchHistoryCard(scope: Scope, props: SearchHistoryCardProps): LimChild {
  const t = taffy();
  const visibleLimit = computed(() =>
    props.viewportWidth() <= SEARCH_LIVE_MOBILE_BREAKPOINT ? 4 : 6,
  );
  const listHeight = computed(() => Math.min(props.store.history().length, visibleLimit()) * 48);

  return Card(
    scope,
    {
      palette: props.palette,
      radius: fixed(20),
      outlined: fixed(true),
      style: fixed({
        size: { width: t.Dimension.percent(1) },
        flexShrink: 0,
        padding: { bottom: t.LengthPercentage.length(6) },
      }),
    },
    Row(
      scope,
      {
        width: '100%',
        align: 'center',
        justify: 'between',
        padding: { left: 18, right: 8, top: 2, bottom: 0 },
        minHeight: HIT_TARGET_MIN,
        shrink: 0,
        visual: fixed({ hit: HitMode.PassThroughSelf }),
      },
      Text(scope, {
        text: fixed(SEARCH_HISTORY_HEADING),
        fontSize: fixed(14),
        fontWeight: fixed(600),
        color: () => color4f(props.palette().ink),
        maxLines: fixed(1),
      }),
      Button(scope, {
        variant: 'ghost',
        label: fixed(SEARCH_HISTORY_CLEAR),
        fontSize: fixed(13),
        color: () => props.palette().muted,
        minHitHeight: HIT_TARGET_MIN,
        disabled: props.store.pending,
        palette: props.palette,
        interactions: props.interactions,
        reduced: props.reduced,
        onClick: () => props.store.clearHistory(),
        style: fixed({
          padding: { left: t.LengthPercentage.length(10), right: t.LengthPercentage.length(10) },
        }),
      }),
    ),
    Divider(scope, { palette: props.palette, inset: fixed(14) }),
    ScrollView(
      scope,
      { axes: 'vertical', width: fixed('100%'), height: listHeight },
      Column(
        scope,
        { width: '100%', shrink: 0, visual: fixed({ hit: HitMode.PassThroughSelf }) },
        For({
          each: props.store.history,
          key: (term) => `hist:${term}`,
          children: (rowScope, term) => {
            const selectInteractive = useInteractive(rowScope, props.interactions, {
              onClick: () => props.store.selectKeyword(term()),
              trackPress: true,
              trackHover: true,
              pressInScroll: true,
              a11y: () => ({ role: A11yRole.Button, label: term() }),
            });

            return Row(
              rowScope,
              {
                width: '100%',
                height: 48,
                align: 'center',
                shrink: 0,
                visual: fixed({ hit: HitMode.PassThroughSelf }),
              },
              LimNode(
                {
                  style: fixed<TaffyStyle>({
                    display: t.Display.Flex,
                    flexDirection: t.FlexDirection.Row,
                    alignItems: t.AlignItems.Center,
                    flexGrow: 1,
                    flexShrink: 1,
                    minSize: { width: t.Dimension.length(0) },
                    size: { height: t.Dimension.length(48) },
                    gap: { width: t.LengthPercentage.length(14) },
                    padding: {
                      left: t.LengthPercentage.length(18),
                      right: t.LengthPercentage.length(8),
                    },
                  }),
                  visual: (): VisualSpec => {
                    const hovered = !props.reduced() && selectInteractive.hovered();
                    return {
                      hit: HitMode.Auto,
                      ...(hovered
                        ? {
                            underlay: [
                              {
                                op: 'shape',
                                paint: { color: color4f(props.palette().hover), antiAlias: true },
                              },
                            ],
                          }
                        : {}),
                      ...(selectInteractive.pressed() ? { layer: { opacity: 0.78 } } : {}),
                    };
                  },
                  attach: selectInteractive.attach,
                },
                Icon(rowScope, {
                  name: fixed('history'),
                  size: fixed(16),
                  color: () => color4f(props.palette().muted),
                }),
                Text(rowScope, {
                  text: term,
                  fontSize: fixed(15),
                  color: () => color4f(props.palette().ink),
                  maxLines: fixed(1),
                  ellipsis: fixed(true),
                  style: fixed({
                    flexGrow: 1,
                    flexShrink: 1,
                    minSize: { width: t.Dimension.length(0) },
                  }),
                }),
              ),
              IconActionButton(rowScope, {
                icon: fixed('close'),
                size: fixed(48),
                visualSize: fixed(32),
                iconSize: fixed(14),
                tone: fixed('ghost'),
                disabled: props.store.pending,
                label: () => `删除搜索历史 ${term()}`,
                palette: props.palette,
                reduced: props.reduced,
                interactions: props.interactions,
                pressInScroll: true,
                onClick: () => props.store.removeHistory(term()),
              }),
            );
          },
        }),
      ),
    ),
  );
}

export function TrendingHotCard(scope: Scope, props: TrendingHotCardProps): LimChild {
  const t = taffy();
  const isMobile = computed(() => props.viewportWidth() <= SEARCH_LIVE_MOBILE_BREAKPOINT);
  const columns = computed(() => (isMobile() ? 1 : 2));

  return Column(
    scope,
    {
      width: '100%',
      gap: 10,
      shrink: 0,
      padding: { top: 8 },
      visual: fixed({ hit: HitMode.PassThroughSelf }),
    },
    Row(
      scope,
      {
        width: '100%',
        align: 'center',
        gap: 6,
        padding: { left: 2 },
        visual: fixed({ hit: HitMode.IgnoreSubtree }),
      },
      Icon(scope, {
        name: fixed('ranking'),
        size: fixed(14.4),
        color: () => color4f(props.palette().muted),
      }),
      Text(scope, {
        text: fixed(SEARCH_HOT_HEADING),
        fontSize: fixed(13.1),
        fontWeight: fixed(600),
        color: () => color4f(props.palette().muted),
        maxLines: fixed(1),
      }),
    ),
    Card(
      scope,
      {
        palette: props.palette,
        radius: fixed(16),
        outlined: fixed(true),
        padding: () => (isMobile() ? 6 : 9),
        style: fixed({ size: { width: t.Dimension.percent(1) }, flexShrink: 0 }),
      },
      Grid(
        scope,
        {
          columns,
          columnGap: 8,
          rowGap: 2.5,
          width: '100%',
          visual: fixed({ hit: HitMode.PassThroughSelf }),
        },
        For({
          each: props.store.hot,
          key: (item) => `hot:${item.rank}:${item.keyword}`,
          children: (itemScope, item) => {
            const topThree = computed(() => item().rank > 0 && item().rank <= 3);
            const interactive = useInteractive(itemScope, props.interactions, {
              onClick: () => props.store.selectKeyword(item().keyword),
              trackPress: true,
              trackHover: true,
              pressInScroll: true,
              a11y: () => {
                const cur = item();
                return {
                  role: A11yRole.Button,
                  label: `${cur.rank}. ${cur.showName || cur.keyword}`,
                };
              },
            });

            return LimNode(
              {
                style: fixed<TaffyStyle>({
                  display: t.Display.Flex,
                  flexDirection: t.FlexDirection.Row,
                  alignItems: t.AlignItems.Center,
                  gap: { width: t.LengthPercentage.length(10) },
                  size: { width: t.Dimension.percent(1), height: t.Dimension.length(42) },
                  padding: {
                    left: t.LengthPercentage.length(10),
                    right: t.LengthPercentage.length(10),
                  },
                }),
                visual: (): VisualSpec => {
                  const hovered = !props.reduced() && interactive.hovered();
                  return {
                    shape: { kind: 'SelfRRect', radius: 10 },
                    hit: HitMode.Auto,
                    ...(hovered
                      ? {
                          underlay: [
                            {
                              op: 'shape',
                              paint: { color: color4f(props.palette().hover), antiAlias: true },
                            },
                          ],
                        }
                      : {}),
                    ...(interactive.pressed() ? { layer: { opacity: 0.78 } } : {}),
                  };
                },
                attach: interactive.attach,
              },
              Text(itemScope, {
                text: () => String(item().rank),
                fontSize: fixed(12.5),
                fontWeight: () => (topThree() ? 600 : 400),
                color: () => color4f(topThree() ? props.palette().accent : props.palette().muted),
                align: fixed('center'),
                maxLines: fixed(1),
                style: fixed({ flexShrink: 0, size: { width: t.Dimension.length(20) } }),
              }),
              Text(itemScope, {
                text: () => item().showName || item().keyword,
                fontSize: fixed(13.5),
                color: () => color4f(props.palette().ink),
                maxLines: fixed(1),
                ellipsis: fixed(true),
                style: fixed({
                  flexGrow: 1,
                  flexShrink: 1,
                  minSize: { width: t.Dimension.length(0) },
                }),
              }),
            );
          },
        }),
      ),
    ),
  );
}

export function IdleDiscoveryBody(scope: Scope, props: IdleDiscoveryBodyProps): LimChild {
  const t = taffy();
  const indexedIssues = computed(() => props.store.issues().map((issue, idx) => ({ idx, issue })));
  const dismissBackdrop = useInteractive(scope, props.interactions, {
    onClick: () => {
      if (props.store.showSuggestions()) {
        props.store.dismissSuggestions();
      }
    },
    trackPress: false,
    trackHover: false,
  });

  return ScrollView(
    scope,
    {
      axes: 'vertical',
      primary: true,
      width: props.width,
      height: props.height,
      contentStyle: computed(() => ({
        alignItems: t.AlignItems.Center,
        padding: {
          top: t.LengthPercentage.length(12),
          left: t.LengthPercentage.length(props.leftPad()),
          right: t.LengthPercentage.length(props.rightPad()),
          bottom: t.LengthPercentage.length(props.bottomPad()),
        },
      })),
    },
    Column(
      scope,
      {
        width: props.barWidth,
        gap: 12,
        shrink: 0,
        visual: () => ({
          hit: props.store.showSuggestions() ? HitMode.Auto : HitMode.PassThroughSelf,
        }),
        attach: dismissBackdrop.attach,
      },
      Show({
        when: props.store.directJump,
        children: (jumpScope, jump) =>
          DirectJumpCard(jumpScope, {
            jump,
            palette: props.palette,
            interactions: props.interactions,
            reduced: props.reduced,
            onOpen: () => props.store.openDirectJump(),
            onRetry: () => props.store.openDirectJump(),
          }),
      }),
      Show({
        when: () => (props.store.fallback() ? props.store.linkFallback() : null),
        children: (fbScope, fb) =>
          LinkFallbackSection(fbScope, {
            fallback: fb,
            store: props.store,
            palette: props.palette,
            interactions: props.interactions,
            reduced: props.reduced,
          }),
      }),
      Show({
        when: props.store.showSuggestions,
        children: (sugScope) =>
          SuggestionsCard(sugScope, {
            store: props.store,
            maxHeight: props.suggestionsMaxHeight,
            palette: props.palette,
            interactions: props.interactions,
            reduced: props.reduced,
          }),
      }),
      Show({
        when: () => props.initialFailure() ?? props.refreshFailure(),
        children: (failScope, failureAcc) =>
          RetryState(failScope, {
            failure: failureAcc,
            onRetry: () => props.onRetry(untrack(failureAcc).phase),
            busy: props.store.loading,
            width: props.barWidth,
            palette: props.palette,
            interactions: props.interactions,
            reduced: props.reduced,
            pressInScroll: true,
          }),
      }),
      Show({
        when: () => props.initialFailure() === null && props.store.issues().length > 0,
        children: (issuesScope) =>
          Column(
            issuesScope,
            { width: '100%', gap: 8, shrink: 0, visual: fixed({ hit: HitMode.IgnoreSubtree }) },
            For({
              each: indexedIssues,
              key: (entry) => `idle-issue:${entry.idx}:${entry.issue.label}`,
              children: (itemScope, entry) =>
                IssueCard(itemScope, () => entry().issue, props.palette),
            }),
          ),
      }),
      Show({
        when: props.store.showHistory,
        children: (histScope) =>
          SearchHistoryCard(histScope, {
            store: props.store,
            viewportWidth: props.width,
            palette: props.palette,
            interactions: props.interactions,
            reduced: props.reduced,
          }),
      }),
      Show({
        when: props.store.showHot,
        children: (hotScope) =>
          TrendingHotCard(hotScope, {
            store: props.store,
            viewportWidth: props.width,
            palette: props.palette,
            interactions: props.interactions,
            reduced: props.reduced,
          }),
      }),
    ),
  );
}
