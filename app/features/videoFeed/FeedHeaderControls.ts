/**
 * Header controls shared by M3 `Home` and `Ranking` feed pages:
 * - `FeedPillStrip`: horizontal capsule strip sharing the native Tabs indicator.
 * - `RankingPlayControl`: play-chart CTA button / loading skeleton.
 * - `WeeklyPickerTrigger`: auto-width `SelfRRect` capsule trigger opening the pure-TS weekly menu.
 * - `IssueBannerRow`: compact load-issue banner with inline retry CTA.
 * - `HomeFeedHeader` & `RankingFeedHeader`: top header assemblies.
 */

import {
  LimNode,
  Show,
  computed,
  signal,
  fixed,
  shallowArrayEqual,
  untrack,
  watch,
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import {
  HitMode,
  taffy,
  type DrawOp,
  type TaffyStyle,
  type TaffyStyleFull,
  type VisualSpec,
} from '@lim/ui-core';
import { A11yRole, useInteractive, type InteractionRegistry } from '@lim/signals-widgets';
import { Button, Column, Flex, Icon, ScrollView, Skeleton, Tabs, Text } from '../../components';
import type { LoadIssue } from '../../contracts/page';
import { measureAnchorBox } from '../../native/measureAnchor';
import { observeNodeLayout } from '../../native/layoutMeasure';
import type { ScrollControllerHandle } from '../../native/scroll';
import type { AnchorBoxTuple } from '../../native/uiIntents';
import type {
  FeedGridMetrics,
  FeedTabProjection,
  HomeStore,
  RankingStore,
} from '../../stores/feed';
import { SPRING_PRESETS } from '../../theme/motion';
import { TYPOGRAPHY, color4f, type ThemePalette } from '../../theme/tokens';
import { extractWeeklySpan } from '../../utils/format';

export const RANKING_STACK_BREAKPOINT = 640;
export const HOME_STRIP_TOUCH_HEIGHT = 44;
export const HOME_STRIP_DESKTOP_HEIGHT = 34;
export const RANKING_BAR_TOUCH_HEIGHT = 44;
export const RANKING_BAR_DESKTOP_HEIGHT = 36;
export const WEEKLY_PICKER_HEIGHT = 40;

const ISSUE_CARD_RADIUS = 12;
const SUMMARY_INSET_X = 3;

interface FeedPillStripProps {
  readonly tabs: Accessor<readonly FeedTabProjection[]>;
  readonly activeId: Accessor<string>;
  readonly onSelect: (id: string) => void;
  readonly stacked?: Accessor<boolean> | undefined;
  readonly height: Accessor<number>;
  readonly fontSize: Accessor<number>;
  readonly coarse: Accessor<boolean>;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly reduced: Accessor<boolean>;
}

function FeedPillStrip(scope: Scope, props: FeedPillStripProps): LimChild {
  const t = taffy();
  const viewport = signal(0);
  const active = signal<readonly [number, number] | null>(null);
  let scroll: ScrollControllerHandle | null = null;
  watch(
    scope,
    () => [viewport(), active()] as const,
    ([width, box]) => {
      if (!scroll || !box || width <= 0) return;
      const x = scroll.offset()[0];
      const [left, w] = box;
      const right = left + w;
      if (left >= x && right <= x + width) return;
      const target = left < x || w >= width ? left : right - width;
      if (untrack(props.reduced)) scroll.scrollTo([target, 0]);
      else
        scroll.animateTo(
          [target, 0],
          SPRING_PRESETS.standard.stiffness,
          SPRING_PRESETS.standard.damping,
        );
    },
    { equals: shallowArrayEqual },
  );
  const hitHeight = () => Math.max(44, props.height());
  return Column(
    scope,
    {
      minWidth: 0,
      shrink: 1,
      grow: () => (props.stacked?.() === false ? 1 : 0),
      width: () => (props.stacked?.() === false ? 'auto' : '100%'),
      // Keep the scrollable hit area centered without enlarging the header row.
      height: props.height,
      justify: 'center',
      style: () => ({
        flexBasis: props.stacked?.() === false ? t.Dimension.length(0) : t.Dimension.auto(),
      }),
      attach: (node) => observeNodeLayout(node, (box) => viewport(box.width)),
    },
    ScrollView(
      scope,
      {
        axes: 'horizontal',
        height: hitHeight,
        style: fixed({ flexShrink: 0 }),
        contentStyle: fixed({ alignItems: t.AlignItems.Center }),
        onScrollController: (controller) => {
          scroll = controller;
        },
      },
      Tabs(scope, {
        items: props.tabs,
        activeId: props.activeId,
        onSelect: props.onSelect,
        palette: props.palette,
        reduced: props.reduced,
        interactions: props.interactions,
        layout: 'compact',
        variant: 'soft-pill',
        fontSize: props.fontSize,
        height: props.height,
        inScroll: true,
        onActiveBounds: (left, width) => active([left, width]),
      }),
    ),
  );
}

interface RankingPlayControlProps {
  readonly label: Accessor<string>;
  readonly enabled: Accessor<boolean>;
  readonly fullWidth: Accessor<boolean>;
  readonly height: Accessor<number>;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly reduced: Accessor<boolean>;
  readonly onPlay: () => void;
}

function RankingPlayControl(scope: Scope, props: RankingPlayControlProps): LimChild {
  const t = taffy();

  return Show({
    when: props.enabled,
    fallback: (skelScope) =>
      Skeleton(skelScope, {
        width: () => (props.fullWidth() ? '100%' : 96),
        height: props.height,
        radius: () => props.height() * 0.5,
        color: () => color4f(props.palette().soft),
      }),
    children: (btnScope) => {
      const interactive = useInteractive(btnScope, props.interactions, {
        onClick: () => props.onPlay(),
        trackPress: true,
        trackHover: true,
        pressInScroll: true,
        a11y: () => ({
          role: A11yRole.Button,
          label: props.label(),
        }),
      });

      const style = computed<TaffyStyle>(() => {
        const h = props.height();
        return {
          display: t.Display.Flex,
          flexDirection: t.FlexDirection.Row,
          alignItems: t.AlignItems.Center,
          justifyContent: t.JustifyContent.Center,
          flexShrink: 0,
          minSize: { width: t.Dimension.length(96) },
          gap: { width: t.LengthPercentage.length(7) },
          padding: {
            left: t.LengthPercentage.length(18),
            right: t.LengthPercentage.length(18),
          },
          size: {
            width: props.fullWidth() ? t.Dimension.percent(1) : t.Dimension.auto(),
            height: t.Dimension.length(h),
          },
        };
      });

      const visual = (): VisualSpec => {
        const p = props.palette();
        const spec: VisualSpec = {
          shape: { kind: 'SelfRRect', radius: 9999 },
          hit: HitMode.Auto,
          underlay: [{ op: 'shape', paint: { color: color4f(p.cta), antiAlias: true } }],
        };
        if (interactive.pressed()) {
          spec.layer = { opacity: 0.84 };
        }
        return spec;
      };

      return LimNode(
        {
          style,
          visual,
          attach: interactive.attach,
        },
        Icon(btnScope, {
          name: fixed('play'),
          size: fixed(17),
          color: () => color4f(props.palette().onCta),
        }),
        Text(btnScope, {
          text: props.label,
          fontSize: fixed(13.12),
          fontWeight: fixed(550),
          color: () => color4f(props.palette().onCta),
          maxLines: fixed(1),
        }),
      );
    },
  });
}

interface WeeklyPickerTriggerProps {
  readonly label: Accessor<string>;
  readonly mobile: Accessor<boolean>;
  readonly maxWidth: Accessor<number>;
  readonly coarse: Accessor<boolean>;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly reduced: Accessor<boolean>;
  readonly onOpenMenu: (anchor: AnchorBoxTuple) => void;
}

function WeeklyPickerTrigger(scope: Scope, props: WeeklyPickerTriggerProps): LimChild {
  const t = taffy();

  const interactive = useInteractive(scope, props.interactions, {
    onClick: (handle, pointer) => {
      props.onOpenMenu(measureAnchorBox(handle, pointer));
    },
    trackPress: true,
    trackHover: true,
    pressInScroll: true,
    a11y: () => ({
      role: A11yRole.Button,
      label: props.label() || '每周必看',
    }),
  });

  const style = computed<TaffyStyleFull>(() => {
    const st = t.Style.default();
    const isMobile = props.mobile();
    const avail = Math.max(1, props.maxWidth());
    st.display = t.Display.Flex;
    st.flexDirection = t.FlexDirection.Row;
    st.alignItems = t.AlignItems.Center;
    st.justifyContent = t.JustifyContent.SpaceBetween;
    st.flexShrink = 0;
    st.gap.width = t.LengthPercentage.length(10);
    st.padding.left = t.LengthPercentage.length(14);
    st.padding.right = t.LengthPercentage.length(14);
    st.size.height = t.Dimension.length(WEEKLY_PICKER_HEIGHT);
    if (isMobile) {
      st.size.width = t.Dimension.length(avail);
    } else {
      st.size.width = t.Dimension.auto();
      st.minSize.width = t.Dimension.length(Math.min(184, avail));
      st.maxSize.width = t.Dimension.length(Math.min(352, avail));
    }
    return st;
  });

  const visual = (): VisualSpec => {
    const p = props.palette();
    const hovered = !props.coarse() && !props.reduced() && interactive.hovered();
    const bgHex = hovered ? p.hover : p.dark ? p.surfaceElevated : p.surface;
    const underlay: DrawOp[] = [
      ...(!p.dark
        ? [
            {
              op: 'shape' as const,
              geometry: { kind: 'SelfRRect' as const, radius: 9999, inset: 0 },
              paint: {
                style: 'Stroke' as const,
                strokeWidth: 1,
                color: color4f('#0f172a', 0.045),
                antiAlias: true,
              },
            },
          ]
        : []),
      { op: 'shape', paint: { color: color4f(bgHex), antiAlias: true } },
      {
        op: 'shape',
        geometry: { kind: 'SelfRRect', radius: 9999, inset: 0.5 },
        paint: {
          style: 'Stroke',
          strokeWidth: 1,
          color: color4f(p.line),
          antiAlias: true,
        },
      },
    ];
    const spec: VisualSpec = {
      shape: { kind: 'SelfRRect', radius: 9999 },
      hit: HitMode.Auto,
      underlay,
    };
    if (interactive.pressed()) {
      spec.layer = { opacity: 0.82 };
    }
    return spec;
  };

  return LimNode(
    {
      style,
      visual,
      attach: interactive.attach,
    },
    Text(scope, {
      text: props.label,
      fontSize: fixed(13),
      fontWeight: fixed(500),
      lineHeight: fixed(13 * 1.5),
      color: () => color4f(props.palette().ink),
      maxLines: fixed(1),
      ellipsis: fixed(true),
      maxWidth: () => {
        const cap = props.mobile() ? props.maxWidth() : Math.min(352, props.maxWidth());
        return Math.max(1, cap - 52);
      },
      style: fixed({
        flexGrow: 1,
        flexShrink: 1,
        minSize: { width: t.Dimension.length(0) },
      }),
    }),
    Icon(scope, {
      name: fixed('down'),
      size: fixed(14),
      color: () => color4f(props.palette().muted),
    }),
  );
}

// ---------------------------------------------------------------------------
// Compact Load Issue Banner
// ---------------------------------------------------------------------------

export interface IssueBannerRowProps {
  readonly issue: Accessor<LoadIssue>;
  readonly width: Accessor<number>;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly reduced: Accessor<boolean>;
  readonly onRetry: () => void;
}

export function IssueBannerRow(scope: Scope, props: IssueBannerRowProps): LimChild {
  const t = taffy();

  const style = computed<TaffyStyle>(() => ({
    display: t.Display.Flex,
    flexDirection: t.FlexDirection.Row,
    alignItems: t.AlignItems.Center,
    gap: { width: t.LengthPercentage.length(10) },
    padding: {
      left: t.LengthPercentage.length(12),
      right: t.LengthPercentage.length(10),
      top: t.LengthPercentage.length(8),
      bottom: t.LengthPercentage.length(8),
    },
    flexShrink: 0,
    size: { width: t.Dimension.length(props.width()) },
  }));

  const visual = (): VisualSpec => {
    const p = props.palette();
    const underlay: DrawOp[] = [
      { op: 'shape', paint: { color: color4f(p.surface), antiAlias: true } },
      {
        op: 'shape',
        geometry: { kind: 'SelfRRect', radius: ISSUE_CARD_RADIUS, inset: 0.5 },
        paint: {
          style: 'Stroke',
          strokeWidth: 1,
          color: color4f(p.line),
          antiAlias: true,
        },
      },
    ];
    return {
      shape: { kind: 'SelfRRect', radius: ISSUE_CARD_RADIUS },
      hit: HitMode.PassThroughSelf,
      underlay,
    };
  };

  return LimNode(
    {
      style,
      visual,
    },
    Icon(scope, {
      name: fixed('alert-circle'),
      size: fixed(16),
      color: () => color4f(props.palette().danger),
    }),
    Column(
      scope,
      {
        grow: 1,
        shrink: 1,
        minWidth: 0,
        gap: 2,
      },
      Text(scope, {
        text: () => `${props.issue().label}加载失败`,
        fontSize: fixed(13),
        fontWeight: fixed(500),
        color: () => color4f(props.palette().ink),
        maxLines: fixed(1),
        ellipsis: fixed(true),
      }),
      Show({
        when: () => {
          const detail = props.issue().detail.trim();
          return detail.length > 0 ? detail : null;
        },
        children: (detailScope, detailText) =>
          Text(detailScope, {
            text: detailText,
            fontSize: fixed(TYPOGRAPHY.micro),
            fontWeight: fixed(400),
            color: () => color4f(props.palette().muted),
            maxLines: fixed(2),
            ellipsis: fixed(true),
          }),
      }),
    ),
    Button(scope, {
      variant: 'secondary',
      label: fixed('重试'),
      minHitHeight: 32,
      fontSize: fixed(12.5),
      pressInScroll: true,
      palette: props.palette,
      interactions: props.interactions,
      reduced: props.reduced,
      onClick: props.onRetry,
      style: fixed({
        padding: {
          left: t.LengthPercentage.length(12),
          right: t.LengthPercentage.length(12),
          top: t.LengthPercentage.length(4),
          bottom: t.LengthPercentage.length(4),
        },
      }),
    }),
  );
}

// ---------------------------------------------------------------------------
// Home & Ranking Header Assemblies
// ---------------------------------------------------------------------------

export interface HomeFeedHeaderProps {
  readonly store: HomeStore;
  readonly contentWidth: Accessor<number>;
  readonly largeControls: Accessor<boolean>;
  readonly metrics: Accessor<FeedGridMetrics>;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly reduced: Accessor<boolean>;
}

export function HomeFeedHeader(_scope: Scope, props: HomeFeedHeaderProps): LimChild {
  const stripHeight = computed(() =>
    props.largeControls() ? HOME_STRIP_TOUCH_HEIGHT : HOME_STRIP_DESKTOP_HEIGHT,
  );
  return Show({
    when: () => props.store.showCategories() && props.store.categories().length > 0,
    children: (barScope) =>
      Column(
        barScope,
        {
          width: props.contentWidth,
          padding: () => ({ top: 2, bottom: props.metrics().sectionGap + 2 }),
          shrink: 0,
        },
        FeedPillStrip(barScope, {
          tabs: props.store.categories,
          activeId: props.store.activeCategory,
          onSelect: (id) => props.store.selectCategory(id),
          height: stripHeight,
          fontSize: () => 13,
          coarse: props.store.coarse,
          palette: props.palette,
          interactions: props.interactions,
          reduced: props.reduced,
        }),
      ),
  });
}

export interface RankingFeedHeaderProps {
  readonly store: RankingStore;
  readonly width: Accessor<number>;
  readonly contentWidth: Accessor<number>;
  readonly isMobile: Accessor<boolean>;
  readonly metrics: Accessor<FeedGridMetrics>;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly reduced: Accessor<boolean>;
}

export function RankingFeedHeader(scope: Scope, props: RankingFeedHeaderProps): LimChild {
  const { store: rankingStore, contentWidth, isMobile, palette } = props;
  const stacked = computed(() => props.width() <= RANKING_STACK_BREAKPOINT);
  const barHeight = computed(() =>
    stacked() || rankingStore.coarse() ? RANKING_BAR_TOUCH_HEIGHT : RANKING_BAR_DESKTOP_HEIGHT,
  );
  const boardFontSize = computed(() => (stacked() ? 13.12 : 13.44));
  const hasPlayCta = computed(() => rankingStore.playLabel() !== null);
  const playLabelText = computed(() => rankingStore.playLabel() ?? '');
  const summaryInnerWidth = computed(() => Math.max(1, contentWidth() - SUMMARY_INSET_X * 2));
  const summaryMode = computed<'picker' | 'weeklySkeleton' | 'text'>(() => {
    if (rankingStore.isWeekly()) {
      if (rankingStore.weeklyIssues().length > 0) return 'picker';
      if (rankingStore.weeklyLoading()) return 'weeklySkeleton';
    }
    return 'text';
  });

  // Restore 0.4.0 weekly picker trigger vs date-span summary split (`src/tiles.rs:990,1061`):
  // keep the date span in the adjacent summary line without duplicating it inside the trigger.
  const weeklyPickerLabel = computed<string>(() => {
    const issues = rankingStore.weeklyIssues();
    const selected = issues.find((item) => item.active) ?? issues[0] ?? null;
    const rawLabel = rankingStore.weeklySelectedLabel();
    if (selected === null) return rawLabel;
    const meta = rankingStore.weeklySummaryMeta().trim();
    const span = extractWeeklySpan(selected.name);
    if (span.length > 0 && meta.startsWith(span)) {
      const suffix = ` · ${span}`;
      if (rawLabel.endsWith(suffix)) {
        return rawLabel.slice(0, rawLabel.length - suffix.length);
      }
    }
    return rawLabel;
  });

  const softColor = computed(() => color4f(palette().soft));

  return Column(
    scope,
    {
      width: contentWidth,
      gap: () => props.metrics().sectionGap,
      padding: () => ({ bottom: props.metrics().sectionGap }),
      shrink: 0,
    },
    Flex(
      scope,
      {
        direction: () => (stacked() ? 'column' : 'row'),
        align: () => (stacked() ? 'stretch' : 'center'),
        gap: () => (stacked() ? 8 : 12),
        width: contentWidth,
        shrink: 0,
      },
      FeedPillStrip(scope, {
        tabs: rankingStore.boards,
        activeId: rankingStore.activeBoard,
        onSelect: (id) => rankingStore.selectBoard(id),
        stacked,
        height: barHeight,
        fontSize: boardFontSize,
        coarse: rankingStore.coarse,
        palette,
        interactions: props.interactions,
        reduced: props.reduced,
      }),
      Show({
        when: hasPlayCta,
        children: (playScope) =>
          RankingPlayControl(playScope, {
            label: playLabelText,
            enabled: rankingStore.canPlayChart,
            fullWidth: stacked,
            height: barHeight,
            palette,
            interactions: props.interactions,
            reduced: props.reduced,
            onPlay: () => rankingStore.playChart(),
          }),
      }),
    ),
    Column(
      scope,
      {
        width: contentWidth,
        padding: { left: SUMMARY_INSET_X, right: SUMMARY_INSET_X },
        shrink: 0,
      },
      Show({
        when: summaryMode,
        keyed: true,
        children: (sumScope, modeVal) => {
          const currentMode = untrack(modeVal);
          if (currentMode === 'picker') {
            return Flex(
              sumScope,
              {
                direction: () => (isMobile() ? 'column' : 'row'),
                align: () => (isMobile() ? 'start' : 'center'),
                gap: () => (isMobile() ? 5.6 : 10.4),
                width: summaryInnerWidth,
                shrink: 0,
              },
              WeeklyPickerTrigger(sumScope, {
                label: weeklyPickerLabel,
                mobile: isMobile,
                maxWidth: summaryInnerWidth,
                coarse: rankingStore.coarse,
                palette,
                interactions: props.interactions,
                reduced: props.reduced,
                onOpenMenu: (anchor) => rankingStore.openWeeklyMenu(anchor),
              }),
              Show({
                when: () => {
                  const meta = rankingStore.weeklySummaryMeta().trim();
                  return meta.length > 0 ? meta : null;
                },
                children: (metaScope, metaText) =>
                  Text(metaScope, {
                    text: metaText,
                    fontSize: fixed(12.48),
                    fontWeight: fixed(400),
                    lineHeight: fixed(12.48 * 1.5),
                    color: () => color4f(palette().muted),
                    maxLines: fixed(1),
                    ellipsis: fixed(true),
                    maxWidth: () =>
                      isMobile() ? summaryInnerWidth() : Math.max(1, summaryInnerWidth() - 194),
                  }),
              }),
            );
          }

          if (currentMode === 'weeklySkeleton') {
            return Flex(
              sumScope,
              {
                direction: () => (isMobile() ? 'column' : 'row'),
                align: () => (isMobile() ? 'start' : 'center'),
                gap: () => (isMobile() ? 6 : 10),
                width: summaryInnerWidth,
                shrink: 0,
                visual: fixed({ hit: HitMode.IgnoreSubtree }),
              },
              Skeleton(sumScope, {
                width: () =>
                  isMobile() ? summaryInnerWidth() : Math.min(summaryInnerWidth(), 260),
                height: fixed(WEEKLY_PICKER_HEIGHT),
                radius: fixed(WEEKLY_PICKER_HEIGHT * 0.5),
                color: softColor,
              }),
              Skeleton(sumScope, {
                width: () => {
                  const iw = summaryInnerWidth();
                  if (isMobile()) return Math.min(iw, 180);
                  return Math.max(0, Math.min(160, iw - Math.min(iw, 260) - 10));
                },
                height: fixed(14),
                radius: fixed(6),
                color: softColor,
              }),
            );
          }

          return Show({
            when: () => {
              const text = rankingStore.summaryText().trim();
              return text.length > 0 ? text : null;
            },
            children: (textScope, text) =>
              Text(textScope, {
                text,
                fontSize: fixed(12.8),
                fontWeight: fixed(400),
                lineHeight: fixed(12.8 * 1.5),
                color: () => color4f(palette().muted),
                maxLines: fixed(1),
                ellipsis: fixed(true),
                maxWidth: summaryInnerWidth,
              }),
          });
        },
      }),
    ),
  );
}
