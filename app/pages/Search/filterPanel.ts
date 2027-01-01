/**
 * Search result fixed header: tab bar, 160 ms animated filter disclosure panel
 * (`createDisclosureMotion`), direct-jump bar, refresh retry banner, issues, and status row.
 *
 * Pure TS filter disclosure state (`store.toggleFilters()` emits zero intents).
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
import { HitMode, taffy, type TaffyStyle, type VisualSpec } from '@lim/ui-core';
import { A11yRole, useInteractive, type InteractionRegistry } from '@lim/signals-widgets';
import {
  Badge,
  Button,
  Card,
  Chip,
  Column,
  Divider,
  Icon,
  RetryState,
  Row,
  ScrollView,
  Tabs,
  Text,
  createDisclosureMotion,
  type DisclosureMotionHandle,
  type TabItem,
} from '../../components';
import type { LoadFailure } from '../../contracts/loadFailure';
import type { SearchTabId } from '../../contracts/search';
import type { SearchStore } from '../../stores/search';
import { HIT_TARGET_MIN, color4f, type ThemePalette } from '../../theme/tokens';
import { IssueCard } from './discoveryView';
import { SEARCH_LIVE_MOBILE_BREAKPOINT } from './resultCards';
import { DirectJumpCard } from './searchBar';

export const SEARCH_TABS_HEIGHT = 44;
export const SEARCH_STATUS_ROW_HEIGHT = 24;

export interface SearchTabBarProps {
  readonly store: SearchStore;
  readonly contentWidth: Accessor<number>;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly reduced: Accessor<boolean>;
}

export interface FilterPanelSectionProps {
  readonly store: SearchStore;
  readonly viewportWidth: Accessor<number>;
  readonly disclosure?: DisclosureMotionHandle | undefined;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly reduced: Accessor<boolean>;
}

export interface SearchResultsHeaderProps {
  readonly store: SearchStore;
  readonly width: Accessor<number>;
  readonly contentWidth: Accessor<number>;
  readonly barWidth: Accessor<number>;
  readonly leftPad: Accessor<number>;
  readonly rightPad: Accessor<number>;
  readonly disclosure: DisclosureMotionHandle;
  readonly initialFailure: Accessor<LoadFailure | null>;
  readonly refreshFailure: Accessor<LoadFailure | null>;
  readonly onRetryRefresh: () => void;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly reduced: Accessor<boolean>;
}

export function estimateFilterPanelHeight(
  open: boolean,
  rowCount: number,
  hasActiveFilters: boolean,
  viewportWidth: number,
  coarse: boolean,
): number {
  if (!open || rowCount <= 0) return 0;
  const touch = viewportWidth <= SEARCH_LIVE_MOBILE_BREAKPOINT || coarse;
  const rowH = touch ? HIT_TARGET_MIN : 36;
  const resetH = hasActiveFilters ? rowH + 12 : 0;
  return 24 + rowCount * rowH + Math.max(0, rowCount - 1) * 7 + resetH + 12;
}

export function SearchTabBar(scope: Scope, props: SearchTabBarProps): LimChild {
  const t = taffy();

  const tabItems = computed<readonly TabItem<SearchTabId>[]>(() =>
    props.store.tabs().map((tab) => ({ id: tab.id, label: tab.label })),
  );
  const filterButtonWidth = computed<number>(() => {
    if (!props.store.hasFilters()) return 0;
    return props.contentWidth() < 320 ? 48 : 66;
  });
  const tabsWidth = computed<number>(() =>
    Math.max(0, Math.min(props.contentWidth() - filterButtonWidth(), 5 * 80)),
  );

  const filterToggleInteractive = useInteractive(scope, props.interactions, {
    onClick: () => props.store.toggleFilters(),
    trackPress: true,
    trackHover: true,
    a11y: () => ({
      role: A11yRole.Button,
      label: props.store.filtersOpen() ? '收起筛选' : '展开筛选',
      toggled: props.store.filtersOpen(),
    }),
  });

  return Row(
    scope,
    {
      width: props.contentWidth,
      height: SEARCH_TABS_HEIGHT,
      align: 'center',
      justify: 'between',
      shrink: 0,
      style: fixed({
        margin: {
          top: t.LengthPercentageAuto.length(12),
          bottom: t.LengthPercentageAuto.length(13),
        },
      }),
      visual: fixed({ hit: HitMode.PassThroughSelf }),
    },
    Tabs(scope, {
      items: tabItems,
      activeId: props.store.activeTab,
      onSelect: (id) => props.store.selectTab(id),
      variant: 'underline',
      height: SEARCH_TABS_HEIGHT,
      width: tabsWidth,
      palette: props.palette,
      interactions: props.interactions,
      reduced: props.reduced,
    }),
    Show({
      when: props.store.hasFilters,
      children: (btnScope) =>
        LimNode(
          {
            style: () => ({
              display: t.Display.Flex,
              flexDirection: t.FlexDirection.Row,
              alignItems: t.AlignItems.Center,
              justifyContent: t.JustifyContent.Center,
              flexShrink: 0,
              gap: { width: t.LengthPercentage.length(5) },
              size: { height: t.Dimension.length(HIT_TARGET_MIN) },
              minSize: { width: t.Dimension.length(filterButtonWidth()) },
              padding: { left: t.LengthPercentage.length(6), right: t.LengthPercentage.length(6) },
            }),
            visual: (): VisualSpec => {
              const hovered = !props.reduced() && filterToggleInteractive.hovered();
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
                ...(filterToggleInteractive.pressed() ? { layer: { opacity: 0.72 } } : {}),
              };
            },
            attach: filterToggleInteractive.attach,
          },
          Show({
            when: () => props.contentWidth() >= 320,
            children: (iconScope) =>
              Icon(iconScope, {
                name: fixed('sliders'),
                size: fixed(16),
                color: () => color4f(props.palette().ink),
              }),
          }),
          Text(btnScope, {
            text: () => (props.store.filtersOpen() ? '收起' : '筛选'),
            fontSize: fixed(14),
            fontWeight: () => (props.store.filtersOpen() ? 600 : 400),
            color: () => color4f(props.palette().ink),
            maxLines: fixed(1),
          }),
          Show({
            when: () => props.store.hasActiveFilters() && !props.store.filtersOpen(),
            children: (dotScope) =>
              Badge(dotScope, { dot: true, tone: 'accent', palette: props.palette }),
          }),
        ),
    }),
  );
}

export function FilterPanelSection(scope: Scope, props: FilterPanelSectionProps): LimChild {
  const t = taffy();
  const disclosure =
    props.disclosure ??
    createDisclosureMotion(scope, { open: props.store.filtersOpen, reduced: props.reduced });

  const isMobile = computed(() => props.viewportWidth() <= SEARCH_LIVE_MOBILE_BREAKPOINT);
  const isTouch = computed(() => isMobile() || props.store.coarse());
  const chipMinHitHeight = computed(() => (isTouch() ? HIT_TARGET_MIN : 32));
  const railHeight = computed(() => (isTouch() ? HIT_TARGET_MIN : 36));

  return Show({
    when: disclosure.mounted,
    children: (panelScope) =>
      LimNode(
        {
          style: fixed<TaffyStyle>({
            display: t.Display.Flex,
            flexDirection: t.FlexDirection.Column,
            flexShrink: 0,
            size: { width: t.Dimension.percent(1) },
            margin: { bottom: t.LengthPercentageAuto.length(12) },
          }),
          visual: fixed<VisualSpec>({
            hit: HitMode.PassThroughSelf,
            transform: disclosure.transformSlot,
            layer: { opacity: disclosure.opacitySlot },
          }),
        },
        Card(
          panelScope,
          {
            palette: props.palette,
            radius: fixed(12),
            outlined: fixed(true),
            padding: () =>
              isMobile()
                ? { left: 11, right: 11, top: 10, bottom: 10 }
                : { left: 14, right: 14, top: 11, bottom: 11 },
            style: fixed({
              size: { width: t.Dimension.percent(1) },
              gap: { height: t.LengthPercentage.length(7) },
              flexShrink: 0,
            }),
          },
          For({
            each: props.store.filterRows,
            key: (row) => row.rail || row.key,
            children: (rowScope, row) => {
              const visibleOptions = computed(() => row().options.filter((o) => o.visible));
              return Row(
                rowScope,
                {
                  width: '100%',
                  align: 'center',
                  gap: 10,
                  shrink: 0,
                  visual: fixed({ hit: HitMode.PassThroughSelf }),
                },
                Text(rowScope, {
                  text: () => row().label,
                  fontSize: fixed(12.2),
                  fontWeight: fixed(500),
                  color: () => color4f(props.palette().muted),
                  maxLines: fixed(1),
                  style: fixed({ flexShrink: 0, size: { width: t.Dimension.length(36) } }),
                }),
                ScrollView(
                  rowScope,
                  {
                    axes: 'horizontal',
                    height: railHeight,
                    style: fixed({
                      flexGrow: 1,
                      flexShrink: 1,
                      minSize: { width: t.Dimension.length(0) },
                    }),
                    contentStyle: fixed({ alignItems: t.AlignItems.Center }),
                  },
                  Row(
                    rowScope,
                    {
                      align: 'center',
                      gap: 6,
                      shrink: 0,
                      visual: fixed({ hit: HitMode.PassThroughSelf }),
                    },
                    For({
                      each: visibleOptions,
                      key: (opt) => `${row().key}:${String(opt.value)}`,
                      children: (optScope, opt) =>
                        Chip(optScope, {
                          label: () => opt().label,
                          selected: () => opt().active,
                          minHitHeight: untrack(chipMinHitHeight),
                          pressInScroll: true,
                          palette: props.palette,
                          interactions: props.interactions,
                          reduced: props.reduced,
                          onClick: () => props.store.applyFilter(row().key, opt().value),
                        }),
                    }),
                  ),
                ),
              );
            },
          }),
          Show({
            when: props.store.hasActiveFilters,
            children: (resetScope) =>
              Column(
                resetScope,
                {
                  width: '100%',
                  gap: 4,
                  padding: { top: 2 },
                  shrink: 0,
                  visual: fixed({ hit: HitMode.PassThroughSelf }),
                },
                Divider(resetScope, { palette: props.palette }),
                Row(
                  resetScope,
                  {
                    width: '100%',
                    align: 'center',
                    justify: 'end',
                    shrink: 0,
                    visual: fixed({ hit: HitMode.PassThroughSelf }),
                  },
                  Button(resetScope, {
                    variant: 'ghost',
                    icon: fixed('retry'),
                    label: props.store.resetLabel,
                    fontSize: fixed(12.2),
                    iconSize: fixed(13),
                    color: () => props.palette().muted,
                    minHitHeight: untrack(chipMinHitHeight),
                    palette: props.palette,
                    interactions: props.interactions,
                    reduced: props.reduced,
                    onClick: () => props.store.resetFilters(),
                    style: fixed({
                      padding: {
                        left: t.LengthPercentage.length(10),
                        right: t.LengthPercentage.length(10),
                      },
                    }),
                  }),
                ),
              ),
          }),
        ),
      ),
  });
}

export function SearchResultsHeader(scope: Scope, props: SearchResultsHeaderProps): LimChild {
  const t = taffy();
  const indexedIssues = computed(() => props.store.issues().map((issue, idx) => ({ idx, issue })));

  return Column(
    scope,
    {
      width: props.width,
      shrink: 0,
      padding: computed(() => ({ left: props.leftPad(), right: props.rightPad() })),
      visual: fixed({ hit: HitMode.PassThroughSelf }),
    },
    Show({
      when: props.store.directJump,
      children: (jumpScope, jump) =>
        Column(
          jumpScope,
          {
            width: '100%',
            align: 'center',
            padding: { top: 10 },
            shrink: 0,
            visual: fixed({ hit: HitMode.PassThroughSelf }),
          },
          Column(
            jumpScope,
            { width: props.barWidth, shrink: 0, visual: fixed({ hit: HitMode.PassThroughSelf }) },
            DirectJumpCard(jumpScope, {
              jump,
              palette: props.palette,
              interactions: props.interactions,
              reduced: props.reduced,
              onOpen: () => props.store.openDirectJump(),
              onRetry: () => props.store.openDirectJump(),
            }),
          ),
        ),
    }),
    SearchTabBar(scope, {
      store: props.store,
      contentWidth: props.contentWidth,
      palette: props.palette,
      interactions: props.interactions,
      reduced: props.reduced,
    }),
    FilterPanelSection(scope, {
      store: props.store,
      viewportWidth: props.width,
      disclosure: props.disclosure,
      palette: props.palette,
      interactions: props.interactions,
      reduced: props.reduced,
    }),
    Show({
      when: props.refreshFailure,
      children: (refreshScope) =>
        Column(
          refreshScope,
          {
            width: props.contentWidth,
            padding: { bottom: 8 },
            shrink: 0,
            visual: fixed({ hit: HitMode.PassThroughSelf }),
          },
          RetryState(refreshScope, {
            failure: props.refreshFailure,
            onRetry: props.onRetryRefresh,
            busy: props.store.loading,
            width: props.contentWidth,
            palette: props.palette,
            interactions: props.interactions,
            reduced: props.reduced,
            pressInScroll: false,
          }),
        ),
    }),
    Show({
      when: () => props.initialFailure() === null && props.store.issues().length > 0,
      children: (issuesScope) =>
        Column(
          issuesScope,
          {
            width: '100%',
            gap: 8,
            padding: { bottom: 8 },
            shrink: 0,
            visual: fixed({ hit: HitMode.IgnoreSubtree }),
          },
          For({
            each: indexedIssues,
            key: (entry) => `res-issue:${entry.idx}:${entry.issue.label}`,
            children: (itemScope, entry) =>
              IssueCard(itemScope, () => entry().issue, props.palette),
          }),
        ),
    }),
    Show({
      when: props.store.showStatusRow,
      children: (statusScope) =>
        Row(
          statusScope,
          {
            width: props.contentWidth,
            height: SEARCH_STATUS_ROW_HEIGHT,
            align: 'center',
            padding: { left: 3, right: 3 },
            shrink: 0,
            style: fixed({ margin: { bottom: t.LengthPercentageAuto.length(8) } }),
            visual: fixed({ hit: HitMode.IgnoreSubtree }),
          },
          Show({
            when: () => props.store.statusText().trim() || null,
            children: (textScope, statusStr) =>
              Text(textScope, {
                text: statusStr,
                fontSize: fixed(12.5),
                color: () => color4f(props.palette().muted),
                maxLines: fixed(1),
                ellipsis: fixed(true),
              }),
          }),
        ),
    }),
  );
}
