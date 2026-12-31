/**
 * Shared pure TS Signals video feed view (`FeedGridView`) powering M3 `Home` and `Ranking`.
 *
 * Aligns 1:1 with `docs/ui-guidelines.md`, `docs/motion-guidelines.md`, `src/tiles.rs`,
 * `src/tabs.rs`, `src/app/input.rs`, and `src/scene.rs`:
 * - `VirtualGrid` (Taffy `Display.Grid`) + `<VideoCard mediaKey={...}>` for shared cover
 *   transition anchors (`cover-in` / `cover-out`).
 * - Horizontal capsule category strip (Home) and 14-board ranking bar + `播放榜单` CTA +
 *   weekly issue picker (`observeNodeLayout` auto-width pill) + single-line summary.
 * - Zero-reflow 40×40 floating pull-to-refresh indicator driven exclusively by `Slot<Matrix>`
 *   and `Slot<Scalar>` with 120 ms ease-out retract and `reducedMotion` support.
 * - Repeat Home tap scroll-to-top via `scrollResetToken` without refreshing when already at top.
 */

import {
  For,
  LimNode,
  Show,
  computed,
  createSlot,
  fixed,
  shallowArrayEqual,
  signal,
  untrack,
  watch,
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import {
  HitMode,
  SlotKind,
  engine,
  skia,
  taffy,
  type DrawOp,
  type Matrix3,
  type NodeHandle,
  type NodeShape,
  type TaffyStyle,
  type TaffyStyleFull,
  type VisualSpec,
} from '@lim/ui-core';
import {
  A11yRole,
  useA11y,
  useInteractive,
  type InteractionRegistry,
  type PointerDetail,
} from '@lim/signals-widgets';
import {
  Button,
  Column,
  EmptyState,
  Flex,
  Grid,
  Icon,
  RetryState,
  Row,
  ScrollView,
  Skeleton,
  Text,
  VideoCard,
  VirtualGrid,
  createTabContentFade,
  type VideoCardAnchorRect,
  type VirtualGridController,
} from '../../components';
import type { LoadFailure, LoadFailurePhase } from '../../contracts/loadFailure';
import type { M3LoadIssue, M3PageFrame } from '../../contracts/m3';
import type { PageInput } from '../../contracts/sections';
import { markObservedLayoutsDirty, observeNodeLayout } from '../../native/layoutMeasure';
import { createElasticController } from '../../native/motion';
import type { ScrollControllerHandle } from '../../native/scroll';
import type { AnchorBoxTuple } from '../../native/uiIntents';
import {
  PULL_INDICATOR_SIZE,
  computeFeedGridMetrics,
  computeFeedPlaceholderCount,
  createPullToRefresh,
  type FeedCardProjection,
  type FeedGridMetrics,
  type FeedStore,
  type FeedTabProjection,
  type HomeStore,
  type PullToRefreshController,
  type RankingStore,
} from '../../stores/feed';
import { SPRING_PRESETS } from '../../theme/motion';
import {
  NARROW_BREAKPOINT,
  RADIUS,
  TYPOGRAPHY,
  WIDE_BREAKPOINT,
  color4f,
  edgeMargin,
  resolvePalette,
  type ThemePalette,
} from '../../theme/tokens';

export type FeedPageAddress = PageInput & {
  readonly viewportHeight: number;
  readonly failed: boolean;
  readonly generation: string;
};

export interface FeedPageContext {
  readonly address: Accessor<FeedPageAddress>;
  readonly dark: Accessor<boolean>;
  readonly reduced: Accessor<boolean>;
  readonly interactions: InteractionRegistry;
}

export interface MountedFeedPage {
  readonly node: LimChild;
  readonly sync: (address: FeedPageAddress) => void;
}

export interface FeedGridViewProps {
  readonly width: Accessor<number>;
  readonly height: Accessor<number>;
  readonly viewportHeight: Accessor<number>;
  readonly frame: Accessor<M3PageFrame>;
  readonly dark: Accessor<boolean>;
  readonly reduced: Accessor<boolean>;
  readonly store: FeedStore;
  readonly interactions: InteractionRegistry;
  readonly loadFailure?: Accessor<LoadFailure | null> | undefined;
  readonly onRetry?: ((phase: LoadFailurePhase) => void) | undefined;
  readonly enablePullToRefresh?: boolean | undefined;
  readonly pullToRefresh?: PullToRefreshController | undefined;
  readonly onGridController?: ((ctrl: VirtualGridController) => void) | undefined;
  readonly onPullController?: ((ctrl: PullToRefreshController) => void) | undefined;
  readonly nowMs?: (() => number) | undefined;
}

export const RANKING_STACK_BREAKPOINT = 640;
export const HOME_STRIP_TOUCH_HEIGHT = 44;
export const HOME_STRIP_DESKTOP_HEIGHT = 34;
export const RANKING_BAR_TOUCH_HEIGHT = 44;
export const RANKING_BAR_DESKTOP_HEIGHT = 36;
export const WEEKLY_PICKER_HEIGHT = 40;

const EMPTY_CARDS: readonly FeedCardProjection[] = Object.freeze([]);
const PILL_GAP = 6;
const PILL_PAD_X = 14;
const PILL_MIN_WIDTH = 44;
const ISSUE_CARD_RADIUS = 12;
const PULL_ICON_SIZE = 18;
const PULL_CIRCLE_RADIUS = PULL_INDICATOR_SIZE * 0.5;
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

function resolveAnchorBoxTuple(
  handle: NodeHandle | null,
  pointer: PointerDetail | null | undefined,
  measured: { readonly width: number; readonly height: number } | null,
): AnchorBoxTuple {
  if (handle !== null) {
    const eng = engine();
    try {
      const vp = eng.nodeViewport(handle);
      const world = eng.withSpatial(vp, (snap) =>
        snap.contains(handle) ? snap.worldRect(handle) : null,
      );
      if (world !== null && (world.width > 0 || world.height > 0)) {
        return [world.x, world.y, world.width, world.height];
      }
    } catch {
      // Fallback below when spatial snapshot is unavailable.
    }
    try {
      const rect = eng.layout(handle);
      if (rect.width > 0 || rect.height > 0) {
        return [rect.x, rect.y, rect.width, rect.height];
      }
    } catch {
      // Fallback below when layout rect is unavailable.
    }
  }
  if (pointer?.viewportPos !== undefined) {
    return [
      pointer.viewportPos[0],
      pointer.viewportPos[1],
      measured?.width ?? 1,
      measured?.height ?? 1,
    ];
  }
  return [0, 0, measured?.width ?? 0, measured?.height ?? 0];
}

export function readFeedFrame(address: FeedPageAddress, ranked: boolean): M3PageFrame {
  const f = address.snapshot?.frame;
  if (f !== undefined) {
    return {
      x: f.x,
      y: f.y,
      width: f.width,
      height: f.height,
      top: f.top,
      bottom: f.bottom,
    };
  }
  const w = Math.max(1, address.w);
  const h = Math.max(1, address.h);
  const edge = edgeMargin(w);
  const rail = !ranked && w > NARROW_BREAKPOINT && !address.fullscreen ? 60 + edge : 0;
  const left = Math.min(w * 0.5, edge + rail + (address.safeLeft ?? 0));
  const right = Math.min(w * 0.5, edge + (address.safeRight ?? 0));
  const available = Math.max(1, w - left - right);
  const limit = w < WIDE_BREAKPOINT ? 1032 : 1248;
  const contentWidth = Math.min(available, limit);
  const x = left + (available - contentWidth) * 0.5;
  const y = Math.min(h, address.top + edge);
  return {
    x,
    y,
    width: contentWidth,
    height: Math.max(1, h - y),
    top: address.top,
    bottom: Math.min(Math.max(0, h - y), address.bottom + address.mini),
  };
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
        const desired = Math.max(
          0,
          Math.min(totalW - stripW, Math.round(left - (stripW - activeW) * 0.5)),
        );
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
    const shape: NodeShape =
      w > 0 && h > 0
        ? {
            kind: 'RRect',
            rect: { x: 0, y: 0, width: w, height: h },
            radius,
          }
        : { kind: 'SelfBox' };
    const fillHex = p.dark ? p.surfaceElevated : p.surface;
    const content: DrawOp[] =
      active !== null && w > 0 && h > 0
        ? [
            { op: 'shape', paint: { color: color4f(fillHex), antiAlias: true } },
            ...(w > 1 && h > 1
              ? [
                  {
                    op: 'shape' as const,
                    geometry: {
                      kind: 'RRect' as const,
                      rect: { x: 0.5, y: 0.5, width: w - 1, height: h - 1 },
                      radius: Math.max(0, radius - 0.5),
                    },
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
          const isActive = computed(() => {
            const cur = entry().tab;
            return cur.id === props.activeId();
          });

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
              w > 0 && h > 0
                ? { kind: 'RRect', rect: { x: 0, y: 0, width: w, height: h }, radius }
                : { kind: 'SelfBox' };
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
              fontWeight: fixed(500),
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
      const measured = signal<{ readonly width: number; readonly height: number } | null>(null);
      let unobserve: (() => void) | undefined;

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
        const box = measured();
        const w = box !== null && box.width > 0 ? box.width : props.width();
        const h = box !== null && box.height > 0 ? box.height : props.height();
        const radius = Math.min(w, h) * 0.5;
        const spec: VisualSpec = {
          shape:
            w > 0 && h > 0
              ? { kind: 'RRect', rect: { x: 0, y: 0, width: w, height: h }, radius }
              : { kind: 'SelfBox' },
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
          onMountNode: (handle) => {
            unobserve?.();
            unobserve = observeNodeLayout(handle, (box) => {
              const prev = measured();
              if (
                prev === null ||
                Math.abs(prev.width - box.width) > 0.25 ||
                Math.abs(prev.height - box.height) > 0.25
              ) {
                measured(box);
              }
            });
          },
          onUnmountNode: () => {
            unobserve?.();
            unobserve = undefined;
            measured(null);
          },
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
  const measured = signal<{ readonly width: number; readonly height: number } | null>(null);
  let mountedHandle: NodeHandle | null = null;
  let unobserve: (() => void) | undefined;

  watch(scope, props.label, () => {
    if (mountedHandle !== null) {
      markObservedLayoutsDirty();
    }
  });

  const interactive = useInteractive(scope, props.interactions, {
    onClick: (handle, pointer) => {
      props.onOpenMenu(resolveAnchorBoxTuple(handle, pointer, untrack(measured)));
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
    const box = measured();
    const hasBounds = box !== null && box.width > 0 && box.height > 0;
    const radius = hasBounds ? Math.min(box.width, box.height) * 0.5 : WEEKLY_PICKER_HEIGHT * 0.5;
    const shape: NodeShape = hasBounds
      ? { kind: 'RRect', rect: { x: 0, y: 0, width: box.width, height: box.height }, radius }
      : { kind: 'SelfBox' };
    const hovered = !props.coarse() && !props.reduced() && interactive.hovered();
    const bgHex = hovered ? p.hover : p.dark ? p.surfaceElevated : p.surface;
    const underlay: DrawOp[] = [{ op: 'shape', paint: { color: color4f(bgHex), antiAlias: true } }];
    if (hasBounds && box.width > 1 && box.height > 1) {
      underlay.push({
        op: 'shape',
        geometry: {
          kind: 'RRect',
          rect: { x: 0.5, y: 0.5, width: box.width - 1, height: box.height - 1 },
          radius: Math.max(0, radius - 0.5),
        },
        paint: {
          style: 'Stroke',
          strokeWidth: 1,
          color: color4f(p.line),
          antiAlias: true,
        },
      });
    }
    const spec: VisualSpec = {
      shape,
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
      onMountNode: (handle) => {
        mountedHandle = handle;
        unobserve?.();
        unobserve = observeNodeLayout(handle, (box) => {
          const prev = measured();
          if (
            prev === null ||
            Math.abs(prev.width - box.width) > 0.25 ||
            Math.abs(prev.height - box.height) > 0.25
          ) {
            measured(box);
          }
        });
      },
      onUnmountNode: () => {
        unobserve?.();
        unobserve = undefined;
        mountedHandle = null;
        measured(null);
      },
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

interface IssueBannerRowProps {
  readonly issue: Accessor<M3LoadIssue>;
  readonly width: Accessor<number>;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly reduced: Accessor<boolean>;
  readonly onRetry: () => void;
}

function IssueBannerRow(scope: Scope, props: IssueBannerRowProps): LimChild {
  const t = taffy();
  const measured = signal<{ readonly width: number; readonly height: number } | null>(null);
  let unobserve: (() => void) | undefined;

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
    const box = measured();
    const hasBounds = box !== null && box.width > 0 && box.height > 0;
    const shape: NodeShape = hasBounds
      ? {
          kind: 'RRect',
          rect: { x: 0, y: 0, width: box.width, height: box.height },
          radius: ISSUE_CARD_RADIUS,
        }
      : { kind: 'SelfBox' };
    const underlay: DrawOp[] = [
      { op: 'shape', paint: { color: color4f(p.surface), antiAlias: true } },
    ];
    if (hasBounds && box.width > 1 && box.height > 1) {
      underlay.push({
        op: 'shape',
        geometry: {
          kind: 'RRect',
          rect: { x: 0.5, y: 0.5, width: box.width - 1, height: box.height - 1 },
          radius: ISSUE_CARD_RADIUS - 0.5,
        },
        paint: {
          style: 'Stroke',
          strokeWidth: 1,
          color: color4f(p.line),
          antiAlias: true,
        },
      });
    }
    return {
      shape,
      hit: HitMode.PassThroughSelf,
      underlay,
    };
  };

  return LimNode(
    {
      style,
      visual,
      onMountNode: (handle) => {
        unobserve?.();
        unobserve = observeNodeLayout(handle, (box) => {
          const prev = measured();
          if (
            prev === null ||
            Math.abs(prev.width - box.width) > 0.25 ||
            Math.abs(prev.height - box.height) > 0.25
          ) {
            measured(box);
          }
        });
      },
      onUnmountNode: () => {
        unobserve?.();
        unobserve = undefined;
        measured(null);
      },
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
// Zero-Reflow Floating 40×40 Pull-to-Refresh Indicator
// ---------------------------------------------------------------------------

function buildContainerMatrix(
  viewportWidth: number,
  safeTop: number,
  offset: number,
  retractDy: number,
  scale: number,
  reduced: boolean,
): Matrix3 {
  const s = reduced ? 1 : Math.max(0.05, scale);
  const cx = viewportWidth * 0.5;
  const cy = safeTop + offset - 22 + retractDy;
  const tx = cx - PULL_CIRCLE_RADIUS + PULL_CIRCLE_RADIUS * (1 - s);
  const ty = cy - PULL_CIRCLE_RADIUS + PULL_CIRCLE_RADIUS * (1 - s);
  return [s, 0, tx, 0, s, ty, 0, 0, 1];
}

function buildIconRotationMatrix(angleDeg: number, reduced: boolean): Matrix3 {
  if (reduced || Math.abs(angleDeg) < 0.01) {
    return skia().Matrix.identity();
  }
  const rad = (angleDeg * Math.PI) / 180;
  const c = Math.cos(rad);
  const s = Math.sin(rad);
  const pivot = PULL_ICON_SIZE * 0.5;
  const tx = pivot * (1 - c) + pivot * s;
  const ty = pivot * (1 - c) - pivot * s;
  return [c, -s, tx, s, c, ty, 0, 0, 1];
}

interface PullIndicatorProps {
  readonly pull: PullToRefreshController;
  readonly width: Accessor<number>;
  readonly safeTop: Accessor<number>;
  readonly palette: Accessor<ThemePalette>;
  readonly reduced: Accessor<boolean>;
}

function PullRefreshIndicator(scope: Scope, props: PullIndicatorProps): LimChild {
  const t = taffy();

  return Show({
    when: props.pull.visible,
    children: (indicatorScope) => {
      const containerMatrixSlot = createSlot(
        indicatorScope,
        SlotKind.Matrix,
        untrack(() =>
          buildContainerMatrix(
            props.width(),
            props.safeTop(),
            props.pull.offset(),
            props.pull.retractDy(),
            props.pull.scale(),
            props.reduced(),
          ),
        ),
      );
      const opacitySlot = createSlot(
        indicatorScope,
        SlotKind.Scalar,
        untrack(() => (props.reduced() ? 1 : props.pull.visibility())),
      );
      const iconMatrixSlot = createSlot(
        indicatorScope,
        SlotKind.Matrix,
        untrack(() => buildIconRotationMatrix(props.pull.angleDeg(), props.reduced())),
      );

      watch(
        indicatorScope,
        () =>
          [
            props.width(),
            props.safeTop(),
            props.pull.offset(),
            props.pull.retractDy(),
            props.pull.scale(),
            props.pull.visibility(),
            props.pull.angleDeg(),
            props.reduced(),
          ] as const,
        ([w, top, offset, retractDy, scale, vis, angleDeg, reduced]) => {
          containerMatrixSlot.set(buildContainerMatrix(w, top, offset, retractDy, scale, reduced));
          opacitySlot.set(reduced ? 1 : vis);
          iconMatrixSlot.set(buildIconRotationMatrix(angleDeg, reduced));
        },
        { equals: shallowArrayEqual },
      );

      const indicatorStyle = fixed<TaffyStyle>({
        display: t.Display.Flex,
        position: t.Position.Absolute,
        alignItems: t.AlignItems.Center,
        justifyContent: t.JustifyContent.Center,
        inset: {
          left: t.LengthPercentageAuto.length(0),
          top: t.LengthPercentageAuto.length(0),
        },
        size: {
          width: t.Dimension.length(PULL_INDICATOR_SIZE),
          height: t.Dimension.length(PULL_INDICATOR_SIZE),
        },
      });

      const indicatorVisual = (): VisualSpec => {
        const p = props.palette();
        return {
          shape: {
            kind: 'RRect',
            rect: { x: 0, y: 0, width: PULL_INDICATOR_SIZE, height: PULL_INDICATOR_SIZE },
            radius: PULL_CIRCLE_RADIUS,
          },
          hit: HitMode.IgnoreSubtree,
          transform: containerMatrixSlot.handle,
          layer: { opacity: opacitySlot.handle },
          underlay: [
            { op: 'shape', paint: { color: color4f(p.surface), antiAlias: true } },
            {
              op: 'shape',
              geometry: {
                kind: 'RRect',
                rect: {
                  x: 0.5,
                  y: 0.5,
                  width: PULL_INDICATOR_SIZE - 1,
                  height: PULL_INDICATOR_SIZE - 1,
                },
                radius: PULL_CIRCLE_RADIUS - 0.5,
              },
              paint: {
                style: 'Stroke',
                strokeWidth: 1,
                color: color4f(p.line),
                antiAlias: true,
              },
            },
          ],
        };
      };

      return LimNode(
        {
          style: indicatorStyle,
          visual: indicatorVisual,
        },
        LimNode(
          {
            style: fixed<TaffyStyle>({
              display: t.Display.Flex,
              alignItems: t.AlignItems.Center,
              justifyContent: t.JustifyContent.Center,
              size: {
                width: t.Dimension.length(PULL_ICON_SIZE),
                height: t.Dimension.length(PULL_ICON_SIZE),
              },
            }),
            visual: fixed<VisualSpec>({
              hit: HitMode.IgnoreSubtree,
              transform: iconMatrixSlot.handle,
            }),
          },
          Icon(indicatorScope, {
            name: fixed('refresh'),
            size: fixed(PULL_ICON_SIZE),
            color: () =>
              color4f(props.pull.armed() ? props.palette().accent : props.palette().muted),
          }),
        ),
      );
    },
  });
}

// ---------------------------------------------------------------------------
// Skeleton Card Grid (`src/tiles.rs::draw_placeholders` 1:1 parity)
// ---------------------------------------------------------------------------

function buildSkeletonGrid(
  scope: Scope,
  metrics: Accessor<FeedGridMetrics>,
  contentWidth: Accessor<number>,
  palette: Accessor<ThemePalette>,
  ranked: boolean,
): LimChild {
  const t = taffy();
  const softColor = computed(() => color4f(palette().soft));
  const placeholderKeys = computed<readonly number[]>(() => {
    const count = computeFeedPlaceholderCount(metrics().columns, 8);
    return Array.from({ length: count }, (_, i) => i);
  });

  return Grid(
    scope,
    {
      columns: () => metrics().columns,
      columnGap: () => metrics().columnGap,
      rowGap: () => metrics().rowGap,
      width: contentWidth,
      style: fixed({ flexShrink: 0 }),
    },
    For({
      each: placeholderKeys,
      key: (idx) => idx,
      children: (cardScope) => {
        const cardW = computed(() => metrics().cardWidth);
        const coverH = computed(() => metrics().coverHeight);
        return Column(
          cardScope,
          {
            width: cardW,
            shrink: 0,
            visual: fixed({ hit: HitMode.IgnoreSubtree }),
          },
          Skeleton(cardScope, {
            width: cardW,
            height: coverH,
            radius: fixed(RADIUS.cover),
            color: softColor,
          }),
          Column(
            cardScope,
            {
              width: cardW,
              gap: 6,
              padding: { top: 10 },
              shrink: 0,
            },
            Skeleton(cardScope, {
              width: cardW,
              height: fixed(13),
              radius: fixed(6),
              color: softColor,
            }),
            Skeleton(cardScope, {
              width: () => Math.max(1, cardW() * 0.72),
              height: fixed(13),
              radius: fixed(6),
              color: softColor,
            }),
            Skeleton(cardScope, {
              width: () => Math.max(1, cardW() * 0.48),
              height: fixed(11),
              radius: fixed(5.5),
              color: softColor,
            }),
            ...(ranked
              ? [
                  Skeleton(cardScope, {
                    width: () => Math.max(1, cardW() * 0.9),
                    height: fixed(11),
                    radius: fixed(5.5),
                    color: softColor,
                    style: fixed({
                      margin: { top: t.LengthPercentageAuto.length(4) },
                    }),
                  }),
                  Skeleton(cardScope, {
                    width: () => Math.max(1, cardW() * 0.58),
                    height: fixed(11),
                    radius: fixed(5.5),
                    color: softColor,
                  }),
                ]
              : []),
          ),
        );
      },
    }),
  );
}

// ---------------------------------------------------------------------------
// Main Shared View: `FeedGridView`
// ---------------------------------------------------------------------------

export function FeedGridView(scope: Scope, props: FeedGridViewProps): LimChild {
  const t = taffy();
  const isRanking = props.store.kind === 'ranking';
  const pullEnabled = props.enablePullToRefresh ?? !isRanking;

  const palette = computed(() => resolvePalette(props.dark()));
  const contentWidth = computed(() => Math.max(1, props.frame().width));
  const isMobile = computed(() => props.width() <= NARROW_BREAKPOINT);
  const largeControls = computed(() => props.width() <= NARROW_BREAKPOINT || props.store.coarse());

  const metrics = computed<FeedGridMetrics>(() =>
    computeFeedGridMetrics(
      props.width(),
      contentWidth(),
      isRanking,
      props.store.hasEditorialNotes(),
    ),
  );

  const scrollOffsetSig = signal(untrack(props.store.initialScrollY));
  let gridCtrl: VirtualGridController | null = null;

  const pull: PullToRefreshController =
    props.pullToRefresh ??
    createPullToRefresh({
      enabled: () => pullEnabled,
      reduced: props.reduced,
      isFetching: () => props.store.loading(),
      onRefresh: () => props.store.refresh(),
      ...(props.nowMs !== undefined ? { nowMs: props.nowMs } : {}),
    });
  pull.setScrollState(untrack(scrollOffsetSig), false);

  props.onPullController?.(pull);

  // Passive pointer observer hooks host pointer events into the pure TS pull-to-refresh machine.
  if (pullEnabled) {
    let activePointerId: number | null = null;
    const disposeObserver = props.interactions.observePointer(
      (detail) => {
        if (detail.secondary) return;
        const tsMs =
          props.nowMs !== undefined
            ? props.nowMs()
            : Number.isFinite(detail.timestampSecs)
              ? detail.timestampSecs * 1000
              : undefined;
        if (detail.phase === 'down') {
          if (activePointerId === null) {
            const started = pull.onPointerDown(detail.viewportPos[1], {
              isFetching: untrack(props.store.loading),
              ...(tsMs !== undefined ? { nowMs: tsMs } : {}),
            });
            if (started) {
              activePointerId = detail.pointerId;
            }
          }
          return;
        }
        if (activePointerId !== detail.pointerId) return;
        if (detail.phase === 'move') {
          const res = pull.onPointerMove(
            detail.viewportPos[1],
            tsMs !== undefined ? { nowMs: tsMs } : undefined,
          );
          if (!res.consumed) {
            activePointerId = null;
          }
        } else if (detail.phase === 'up') {
          activePointerId = null;
          pull.onPointerUp(detail.viewportPos[1], {
            isFetching: untrack(props.store.loading),
            ...(tsMs !== undefined ? { nowMs: tsMs } : {}),
          });
        } else if (detail.phase === 'cancel') {
          activePointerId = null;
          pull.onPointerCancel(tsMs);
        }
      },
      { contact: true, move: true },
    );
    scope.onCleanup(() => {
      activePointerId = null;
      disposeObserver();
      pull.reset();
    });
  }

  // Repeat Home tap -> scroll back to top (`scrollResetToken` increment).
  // Already at top: preserve current recommendations and never trigger refresh.
  let lastResetToken = untrack(props.store.scrollResetToken);
  watch(scope, props.store.scrollResetToken, (nextToken) => {
    if (nextToken <= lastResetToken) {
      lastResetToken = nextToken;
      return;
    }
    lastResetToken = nextToken;
    const ctrl = gridCtrl;
    if (ctrl === null) return;
    const trackedY = Math.max(untrack(ctrl.offsetY), untrack(scrollOffsetSig));
    const currentY = trackedY > 0 ? trackedY : (ctrl.nativeController()?.offset()[1] ?? 0);
    if (currentY <= 0) {
      return;
    }
    ctrl.scrollToOffset(0, !untrack(props.reduced));
  });

  const contentFadeSlot = createTabContentFade(
    scope,
    props.store.contentTransitionKey,
    props.reduced,
  );

  // Home category header
  const buildHomeHeader = (headerScope: Scope, homeStore: HomeStore): LimChild => {
    const stripHeight = computed(() =>
      largeControls() ? HOME_STRIP_TOUCH_HEIGHT : HOME_STRIP_DESKTOP_HEIGHT,
    );
    return Show({
      when: () => homeStore.showCategories() && homeStore.categories().length > 0,
      children: (barScope) =>
        Column(
          barScope,
          {
            width: contentWidth,
            padding: () => ({ top: 2, bottom: metrics().sectionGap + 2 }),
            shrink: 0,
          },
          FeedPillStrip(barScope, {
            tabs: homeStore.categories,
            activeId: homeStore.activeCategory,
            onSelect: (id) => homeStore.selectCategory(id),
            width: contentWidth,
            height: stripHeight,
            fontSize: () => 13,
            coarse: homeStore.coarse,
            palette,
            interactions: props.interactions,
            reduced: props.reduced,
          }),
        ),
    });
  };

  // Ranking top bar + weekly picker / single-line summary row
  const buildRankingHeader = (headerScope: Scope, rankingStore: RankingStore): LimChild => {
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

    const softColor = computed(() => color4f(palette().soft));

    return Column(
      headerScope,
      {
        width: contentWidth,
        gap: () => metrics().sectionGap,
        padding: () => ({ bottom: metrics().sectionGap }),
        shrink: 0,
      },
      Flex(
        headerScope,
        {
          direction: () => (stacked() ? 'column' : 'row'),
          align: () => (stacked() ? 'stretch' : 'center'),
          gap: () => (stacked() ? 8 : 12),
          width: contentWidth,
          shrink: 0,
        },
        FeedPillStrip(headerScope, {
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
        headerScope,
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
                  gap: () => (isMobile() ? 6 : 10),
                  width: summaryInnerWidth,
                  shrink: 0,
                },
                WeeklyPickerTrigger(sumScope, {
                  label: rankingStore.weeklySelectedLabel,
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
  };

  const gridPadding = computed(() => {
    const f = props.frame();
    const rightPad = Math.max(0, props.width() - f.x - f.width);
    return {
      left: Math.max(0, f.x),
      right: rightPad,
      top: Math.max(0, f.y),
      bottom: Math.max(0, f.bottom) + 20,
    };
  });

  const activeLoadFailure = computed<LoadFailure | null>(() =>
    props.loadFailure !== undefined ? props.loadFailure() : props.store.loadFailure(),
  );
  const initialFailure = computed<LoadFailure | null>(() => {
    const failure = activeLoadFailure();
    return failure !== null && failure.phase === 'initial' ? failure : null;
  });
  const refreshFailure = computed<LoadFailure | null>(() => {
    const failure = activeLoadFailure();
    return failure !== null && failure.phase === 'refresh' ? failure : null;
  });
  const appendFailure = computed<LoadFailure | null>(() => {
    const failure = activeLoadFailure();
    return failure !== null && failure.phase === 'append' ? failure : null;
  });
  const triggerRetry = (phase: LoadFailurePhase): void => {
    if (props.onRetry !== undefined) {
      props.onRetry(phase);
    } else {
      props.store.retry(phase);
    }
  };

  const gridItems = computed<readonly FeedCardProjection[]>(() =>
    initialFailure() === null && props.store.mode() === 'grid' ? props.store.cards() : EMPTY_CARDS,
  );

  const rootStyle = computed<TaffyStyle>(() => ({
    display: t.Display.Flex,
    position: t.Position.Absolute,
    flexDirection: t.FlexDirection.Column,
    inset: {
      left: t.LengthPercentageAuto.length(0),
      top: t.LengthPercentageAuto.length(0),
    },
    size: {
      width: t.Dimension.length(props.width()),
      height: t.Dimension.length(props.viewportHeight()),
    },
  }));

  const initialOffsetY = untrack(props.store.initialScrollY);

  return LimNode(
    {
      style: rootStyle,
      visual: fixed({ hit: HitMode.PassThroughSelf }),
    },
    VirtualGrid(scope, {
      items: gridItems,
      keyOf: (card) =>
        card.mediaKey.length > 0 ? `${card.mediaKey}:${card.index}` : `idx:${card.index}`,
      columns: () => metrics().columns,
      columnGap: () => metrics().columnGap,
      rowGap: () => metrics().rowGap,
      rowHeight: () => metrics().rowHeight,
      overscanRows: 1,
      primary: true,
      width: props.width,
      viewportHeight: props.viewportHeight,
      padding: gridPadding,
      ...(initialOffsetY > 0 ? { initialOffset: initialOffsetY } : {}),
      onEndReached: () => {
        if (untrack(activeLoadFailure)?.phase === 'append') return;
        props.store.loadMore();
      },
      onScrollOffsetChange: (y) => {
        scrollOffsetSig(y);
        pull.setScrollState(y);
      },
      onController: (ctrl) => {
        gridCtrl = ctrl;
        props.onGridController?.(ctrl);
      },
      header: (headerScope) =>
        Column(
          headerScope,
          {
            width: contentWidth,
            shrink: 0,
            visual: fixed({ hit: HitMode.PassThroughSelf }),
          },
          props.store.kind === 'ranking'
            ? buildRankingHeader(headerScope, props.store)
            : buildHomeHeader(headerScope, props.store),
          Show({
            when: refreshFailure,
            children: (refreshScope) =>
              Column(
                refreshScope,
                {
                  width: contentWidth,
                  padding: () => ({ bottom: metrics().sectionGap }),
                  shrink: 0,
                  visual: fixed({ hit: HitMode.PassThroughSelf }),
                },
                RetryState(refreshScope, {
                  failure: refreshFailure,
                  onRetry: () => triggerRetry('refresh'),
                  busy: props.store.loading,
                  width: contentWidth,
                  palette,
                  interactions: props.interactions,
                  reduced: props.reduced,
                  pressInScroll: true,
                }),
              ),
          }),
          Show({
            when: () => initialFailure() === null && props.store.issues().length > 0,
            children: () =>
              LimNode(
                {
                  style: computed<TaffyStyle>(() => ({
                    display: t.Display.Flex,
                    flexDirection: t.FlexDirection.Column,
                    gap: { height: t.LengthPercentage.length(8) },
                    padding: { bottom: t.LengthPercentage.length(metrics().sectionGap) },
                    flexShrink: 0,
                    size: { width: t.Dimension.length(contentWidth()) },
                  })),
                  visual: () => ({
                    hit: HitMode.PassThroughSelf,
                    ...(contentFadeSlot.active()
                      ? { layer: { opacity: contentFadeSlot.handle } }
                      : {}),
                  }),
                },
                For({
                  each: () =>
                    props.store.issues().map((issue, idx) => ({
                      key: `${idx}:${issue.label}`,
                      issue,
                    })),
                  key: (entry) => entry.key,
                  children: (rowScope, entry) =>
                    IssueBannerRow(rowScope, {
                      issue: () => entry().issue,
                      width: contentWidth,
                      palette,
                      interactions: props.interactions,
                      reduced: props.reduced,
                      onRetry: () => props.store.refresh(),
                    }),
                }),
              ),
          }),
        ),
      renderItem: (itemScope, card) => {
        const cardData = untrack(card);
        const hasAuthorLink =
          cardData.authorId.trim().length > 0 && cardData.authorId.trim() !== '0';

        return LimNode(
          {
            style: computed<TaffyStyle>(() => ({
              display: t.Display.Flex,
              flexShrink: 0,
              size: {
                width: t.Dimension.length(metrics().cardWidth),
                height: t.Dimension.length(metrics().rowHeight),
              },
            })),
            visual: () => ({
              hit: HitMode.PassThroughSelf,
              ...(contentFadeSlot.active() ? { layer: { opacity: contentFadeSlot.handle } } : {}),
            }),
          },
          VideoCard(itemScope, {
            width: () => metrics().cardWidth,
            coverAsset: () => card().coverAsset,
            title: () => card().title,
            author: () => card().author,
            mediaKey: () => card().mediaKey,
            ...(isRanking
              ? {
                  rank: () => card().rank,
                  editorialNote: () => card().editorialNote,
                }
              : {}),
            playCount: () => card().playCount,
            duration: () => {
              const cur = card();
              if (cur.durationText.length > 0) return cur.durationText;
              return cur.durationMs > 0 ? Math.floor(cur.durationMs / 1000) : '';
            },
            publishDate: () => card().publishTs,
            progress: () => card().progress,
            coarse: props.store.coarse,
            palette,
            interactions: props.interactions,
            reduced: props.reduced,
            onClick: () => props.store.openVideo(untrack(card).index),
            ...(hasAuthorLink
              ? {
                  onAuthorClick: () => props.store.openAuthor(untrack(card).authorId),
                }
              : {}),
            ...(cardData.canOpenMenu
              ? {
                  onContextMenu: (anchor: VideoCardAnchorRect) => {
                    const cur = untrack(card);
                    if (!cur.canOpenMenu) return;
                    props.store.openTileMenu(cur.index, [
                      anchor.x,
                      anchor.y,
                      anchor.width,
                      anchor.height,
                    ]);
                  },
                }
              : {}),
          }),
        );
      },
      footer: () =>
        LimNode(
          {
            style: computed<TaffyStyle>(() => ({
              display: t.Display.Flex,
              flexDirection: t.FlexDirection.Column,
              flexShrink: 0,
              size: { width: t.Dimension.length(contentWidth()) },
            })),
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
                onRetry: () => triggerRetry('initial'),
                busy: props.store.loading,
                width: contentWidth,
                palette,
                interactions: props.interactions,
                reduced: props.reduced,
                pressInScroll: true,
              }),
          }),
          Show({
            when: () => initialFailure() === null && props.store.mode() === 'skeleton',
            children: (skelScope) =>
              buildSkeletonGrid(skelScope, metrics, contentWidth, palette, isRanking),
          }),
          Show({
            when: () => initialFailure() === null && props.store.mode() === 'empty',
            children: (emptyScope) =>
              EmptyState(emptyScope, {
                icon: fixed(isRanking ? 'ranking' : 'home'),
                title: props.store.emptyMessage,
                actionLabel: fixed('刷新'),
                onAction: () => props.store.refresh(),
                palette,
                interactions: props.interactions,
                reduced: props.reduced,
              }),
          }),
          Show({
            when: appendFailure,
            children: (appendScope) =>
              Column(
                appendScope,
                {
                  width: contentWidth,
                  padding: { top: 20, bottom: 8 },
                  shrink: 0,
                  visual: fixed({ hit: HitMode.PassThroughSelf }),
                },
                RetryState(appendScope, {
                  failure: appendFailure,
                  onRetry: () => triggerRetry('append'),
                  busy: props.store.loading,
                  width: contentWidth,
                  palette,
                  interactions: props.interactions,
                  reduced: props.reduced,
                  pressInScroll: true,
                }),
              ),
          }),
          Show({
            when: () => {
              if (initialFailure() !== null || appendFailure() !== null) return null;
              const text = props.store.footerText();
              return text.length > 0 ? text : null;
            },
            children: (endScope, text) =>
              Row(
                endScope,
                {
                  width: contentWidth,
                  align: 'center',
                  justify: 'center',
                  padding: { top: 24, bottom: 8 },
                  shrink: 0,
                  visual: fixed({ hit: HitMode.IgnoreSubtree }),
                },
                Text(endScope, {
                  text,
                  fontSize: fixed(TYPOGRAPHY.micro),
                  fontWeight: fixed(400),
                  lineHeight: fixed(18),
                  color: () => color4f(palette().muted),
                  align: fixed('center'),
                  maxLines: fixed(1),
                }),
              ),
          }),
        ),
    }),
    ...(pullEnabled
      ? [
          PullRefreshIndicator(scope, {
            pull,
            width: props.width,
            safeTop: () => props.frame().top,
            palette,
            reduced: props.reduced,
          }),
        ]
      : []),
  );
}
