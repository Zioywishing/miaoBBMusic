/**
 * Header controls shared by M3 `Home` and `Ranking` feed pages:
 * - `FeedPillStrip`: horizontal capsule tab strip with native elastic sliding indicator.
 * - `RankingPlayControl`: play-chart CTA button / loading skeleton.
 * - `WeeklyPickerTrigger`: auto-width `SelfRRect` capsule trigger opening the pure-TS weekly menu.
 * - `IssueBannerRow`: compact load-issue banner with inline retry CTA.
 * - `HomeFeedHeader` & `RankingFeedHeader`: top header assemblies.
 */

import {
  For,
  LimNode,
  Show,
  computed,
  createSlot,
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
  SlotKind,
  skia,
  taffy,
  type DrawOp,
  type NodeShape,
  type TaffyStyle,
  type TaffyStyleFull,
  type VisualSpec,
} from '@lim/ui-core';
import { A11yRole, useA11y, useInteractive, type InteractionRegistry } from '@lim/signals-widgets';
import { Button, Column, Flex, Icon, ScrollView, Skeleton, Text } from '../../components';
import type { LoadIssue } from '../../contracts/page';
import { measureAnchorBox } from '../../native/measureAnchor';
import { createElasticController } from '../../native/motion';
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
import { clamp } from '../../utils/collections';
import { extractWeeklySpan } from '../../utils/format';

export const RANKING_STACK_BREAKPOINT = 640;
export const HOME_STRIP_TOUCH_HEIGHT = 44;
export const HOME_STRIP_DESKTOP_HEIGHT = 34;
export const RANKING_BAR_TOUCH_HEIGHT = 44;
export const RANKING_BAR_DESKTOP_HEIGHT = 36;
export const WEEKLY_PICKER_HEIGHT = 40;

const PILL_GAP = 6;
const PILL_PAD_X = 14;
const PILL_MIN_WIDTH = 44;
const ISSUE_CARD_RADIUS = 12;
const SUMMARY_INSET_X = 3;

function isWideCodePoint(cp: number): boolean {
  return (
    cp >= 0x1100 &&
    (cp <= 0x115f ||
      (cp >= 0x2e80 && cp <= 0xa4cf) ||
      (cp >= 0xac00 && cp <= 0xd7a3) ||
      (cp >= 0xf900 && cp <= 0xfaff) ||
      (cp >= 0xfe10 && cp <= 0xfe6f) ||
      (cp >= 0xff00 && cp <= 0xff60) ||
      (cp >= 0xffe0 && cp <= 0xffe6) ||
      cp >= 0x1f000)
  );
}

function estimateLabelWidth(text: string, fontSize: number): number {
  let width = 0;
  for (const ch of Array.from(text)) {
    const cp = ch.codePointAt(0) ?? 0;
    width += isWideCodePoint(cp) ? fontSize : fontSize * 0.58;
  }
  return width;
}

// ---------------------------------------------------------------------------
// Horizontal Capsule Pill Strip (Home categories & Ranking 14 boards)
// ---------------------------------------------------------------------------

interface MeasuredPillEntry {
  readonly tab: FeedTabProjection;
  readonly left: number;
  readonly width: number;
}

interface FeedPillStripProps {
  readonly tabs: Accessor<readonly FeedTabProjection[]>;
  readonly activeId: Accessor<string>;
  readonly onSelect: (id: string) => void;
  readonly width: Accessor<number>;
  readonly height: Accessor<number>;
  readonly fontSize: Accessor<number>;
  readonly coarse: Accessor<boolean>;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly reduced: Accessor<boolean>;
}

function FeedPillStrip(scope: Scope, props: FeedPillStripProps): LimChild {
  const t = taffy();
  const tabListA11y = useA11y(scope, () => ({ role: A11yRole.TabList }));
  let hScrollCtrl: ScrollControllerHandle | null = null;

  const layout = computed<{
    readonly entries: readonly MeasuredPillEntry[];
    readonly totalWidth: number;
    readonly activeEntry: MeasuredPillEntry | null;
  }>(() => {
    const list = props.tabs();
    const active = props.activeId();
    const font = props.fontSize();
    const entries: MeasuredPillEntry[] = [];
    let cursor = 0;
    let activeEntry: MeasuredPillEntry | null = null;

    for (let i = 0; i < list.length; i++) {
      const tab = list[i]!;
      const pillW = Math.max(
        PILL_MIN_WIDTH,
        Math.ceil(estimateLabelWidth(tab.label, font) + PILL_PAD_X * 2),
      );
      const entry: MeasuredPillEntry = { tab, left: cursor, width: pillW };
      entries.push(entry);
      if (tab.id === active || (activeEntry === null && tab.active)) {
        activeEntry = entry;
      }
      cursor += pillW + PILL_GAP;
    }

    const totalWidth = Math.max(0, cursor - (list.length > 0 ? PILL_GAP : 0));
    return { entries, totalWidth, activeEntry };
  });

  const initialLeft = untrack(() => layout().activeEntry?.left ?? 0);
  const indicatorMatrixSlot = createSlot(
    scope,
    SlotKind.Matrix,
    initialLeft !== 0 ? skia().Matrix.translate(initialLeft, 0) : skia().Matrix.identity(),
  );
  const indicatorCtrl = createElasticController(scope, indicatorMatrixSlot.handle, {
    pivotX: 0,
    pivotY: 0,
    stiffnessX: SPRING_PRESETS.standard.stiffness,
    dampingX: SPRING_PRESETS.standard.damping,
    stiffnessY: SPRING_PRESETS.standard.stiffness,
    dampingY: SPRING_PRESETS.standard.damping,
    stiffnessPos: SPRING_PRESETS.standard.stiffness,
    dampingPos: SPRING_PRESETS.standard.damping,
    mass: SPRING_PRESETS.standard.mass,
  });
  if (initialLeft !== 0) {
    indicatorCtrl.snap(1, 1, initialLeft, 0);
  }

  watch(
    scope,
    () => {
      const cur = layout();
      return [
        cur.activeEntry?.tab.id ?? '',
        cur.activeEntry?.left ?? -1,
        cur.activeEntry?.width ?? 0,
        cur.totalWidth,
        props.width(),
        props.reduced(),
      ] as const;
    },
    ([activeTabId, left, activeW, totalW, stripW, reduced], prev) => {
      if (left < 0 || activeW <= 0) return;
      const prevTabId = prev?.[0] ?? '';
      const prevTotal = prev?.[3] ?? 0;
      const shouldSnap = reduced || prevTabId === '' || Math.abs(totalW - prevTotal) > 0.5;
      if (shouldSnap) {
        indicatorCtrl.snap(1, 1, left, 0);
      } else {
        indicatorCtrl.setTarget(1, 1, left, 0);
      }

      if (hScrollCtrl !== null && totalW > stripW && activeTabId !== prevTabId) {
        const desired = clamp(Math.round(left - (stripW - activeW) * 0.5), 0, totalW - stripW);
        if (reduced) {
          hScrollCtrl.scrollTo([desired, 0]);
        } else {
          hScrollCtrl.animateTo(
            [desired, 0],
            SPRING_PRESETS.standard.stiffness,
            SPRING_PRESETS.standard.damping,
          );
        }
      }
    },
    { equals: shallowArrayEqual },
  );

  const trackStyle = computed<TaffyStyleFull>(() => {
    const st = t.Style.default();
    const cur = layout();
    st.display = t.Display.Flex;
    st.position = t.Position.Relative;
    st.flexDirection = t.FlexDirection.Row;
    st.alignItems = t.AlignItems.Center;
    st.flexShrink = 0;
    st.gap.width = t.LengthPercentage.length(PILL_GAP);
    st.size.width = t.Dimension.length(Math.max(props.width(), cur.totalWidth));
    st.size.height = t.Dimension.length(props.height());
    return st;
  });

  const indicatorStyle = computed<TaffyStyle>(() => {
    const active = layout().activeEntry;
    const h = props.height();
    return {
      position: t.Position.Absolute,
      inset: {
        left: t.LengthPercentageAuto.length(0),
        top: t.LengthPercentageAuto.length(0),
      },
      size: {
        width: t.Dimension.length(active?.width ?? 0),
        height: t.Dimension.length(h),
      },
    };
  });

  const indicatorVisual = (): VisualSpec => {
    const active = layout().activeEntry;
    const h = props.height();
    const w = active?.width ?? 0;
    const p = props.palette();
    const radius = Math.min(w, h) * 0.5;
    const shape: NodeShape = w > 0 && h > 0 ? { kind: 'SelfRRect', radius } : { kind: 'SelfBox' };
    const fillHex = p.dark ? p.surfaceElevated : p.surface;
    const content: DrawOp[] =
      active !== null && w > 0 && h > 0
        ? [
            ...(!p.dark
              ? [
                  {
                    op: 'shape' as const,
                    geometry: { kind: 'SelfRRect' as const, radius, inset: 0 },
                    paint: {
                      style: 'Stroke' as const,
                      strokeWidth: 1,
                      color: color4f('#0f172a', 0.045),
                      antiAlias: true,
                    },
                  },
                ]
              : []),
            { op: 'shape', paint: { color: color4f(fillHex), antiAlias: true } },
            ...(w > 1 && h > 1
              ? [
                  {
                    op: 'shape' as const,
                    geometry: { kind: 'SelfRRect' as const, radius, inset: 0.5 },
                    paint: {
                      style: 'Stroke' as const,
                      strokeWidth: 1,
                      color: color4f(p.line),
                      antiAlias: true,
                    },
                  },
                ]
              : []),
          ]
        : [];
    return {
      shape,
      hit: HitMode.IgnoreSubtree,
      transform: indicatorMatrixSlot.handle,
      content,
    };
  };

  return ScrollView(
    scope,
    {
      axes: 'horizontal',
      width: props.width,
      height: props.height,
      onScrollController: (ctrl) => {
        hScrollCtrl = ctrl;
      },
    },
    LimNode(
      {
        style: trackStyle,
        visual: fixed({ hit: HitMode.PassThroughSelf }),
        attach: tabListA11y.attach,
      },
      LimNode({
        style: indicatorStyle,
        visual: indicatorVisual,
      }),
      For({
        each: () => layout().entries,
        key: (entry) => entry.tab.id,
        children: (itemScope, entry) => {
          const isActive = computed(() => entry().tab.id === props.activeId());

          const interactive = useInteractive(itemScope, props.interactions, {
            onClick: () => {
              props.onSelect(untrack(entry).tab.id);
            },
            trackPress: true,
            trackHover: true,
            pressInScroll: true,
            a11y: () => {
              const cur = entry().tab;
              return {
                role: A11yRole.Tab,
                label: cur.label,
                selected: isActive(),
              };
            },
          });

          const itemStyle = computed<TaffyStyle>(() => ({
            display: t.Display.Flex,
            flexDirection: t.FlexDirection.Row,
            alignItems: t.AlignItems.Center,
            justifyContent: t.JustifyContent.Center,
            flexShrink: 0,
            size: {
              width: t.Dimension.length(entry().width),
              height: t.Dimension.length(props.height()),
            },
          }));

          const itemVisual = (): VisualSpec => {
            const p = props.palette();
            const w = entry().width;
            const h = props.height();
            const active = isActive();
            const hovered = !active && !props.coarse() && !props.reduced() && interactive.hovered();
            const pressed = interactive.pressed();
            const radius = Math.min(w, h) * 0.5;
            const shape: NodeShape =
              w > 0 && h > 0 ? { kind: 'SelfRRect', radius } : { kind: 'SelfBox' };
            const spec: VisualSpec = {
              shape,
              hit: HitMode.Auto,
              ...(hovered
                ? {
                    underlay: [
                      { op: 'shape', paint: { color: color4f(p.hover), antiAlias: true } },
                    ],
                  }
                : {}),
            };
            if (pressed) {
              spec.layer = { opacity: 0.72 };
            }
            return spec;
          };

          return LimNode(
            {
              style: itemStyle,
              visual: itemVisual,
              attach: interactive.attach,
            },
            Text(itemScope, {
              text: () => entry().tab.label,
              fontSize: props.fontSize,
              fontWeight: () => (isActive() ? 550 : 500),
              color: () => color4f(isActive() ? props.palette().ink : props.palette().muted),
              maxLines: fixed(1),
            }),
          );
        },
      }),
    ),
  );
}

// ---------------------------------------------------------------------------
// Ranking Play CTA & Weekly Picker Controls
// ---------------------------------------------------------------------------

interface RankingPlayControlProps {
  readonly label: Accessor<string>;
  readonly enabled: Accessor<boolean>;
  readonly fullWidth: Accessor<boolean>;
  readonly width: Accessor<number>;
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
        width: () => (props.fullWidth() ? '100%' : props.width()),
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
          gap: { width: t.LengthPercentage.length(7) },
          padding: {
            left: t.LengthPercentage.length(18),
            right: t.LengthPercentage.length(18),
          },
          size: {
            width: props.fullWidth() ? t.Dimension.percent(1) : t.Dimension.length(props.width()),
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
        maxWidth: () => Math.max(1, props.width() - 120),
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
            maxWidth: () => Math.max(1, props.width() - 120),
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
          width: props.contentWidth,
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
  const desktopPlayWidth = computed(() => {
    const label = playLabelText();
    if (label.length === 0) return 0;
    const estimated = Math.ceil(estimateLabelWidth(label, 13.12) + 17.6 + 7.2 + 35.6);
    return Math.min(contentWidth(), Math.max(96, estimated));
  });
  const boardStripWidth = computed(() => {
    const cw = contentWidth();
    if (stacked() || !hasPlayCta()) return cw;
    return Math.max(1, cw - desktopPlayWidth() - 12);
  });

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
        width: boardStripWidth,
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
            width: desktopPlayWidth,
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
