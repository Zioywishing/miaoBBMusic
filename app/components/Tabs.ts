/**
 * Native animated tab bar (`Tabs`), capsule segmented switcher (`SegmentedControl`),
 * and synchronized 160 ms content fade helper (`createTabContentFade`).
 *
 * Aligns with `docs/ui-guidelines.md`, `docs/motion-guidelines.md`, and `src/tabs.rs`:
 * - Relative containing block (`Position.Relative`) with absolute sliding indicator driven
 *   purely by `Slot<Vec4>` + `NodeShapeKind.SlotRRect` + `createVec4TweenController`
 *   (`DURATION.standard = 160 ms`, `curve: 'smooth'`) with zero per-frame Taffy layout reflow
 *   and smooth simultaneous translation + width interpolation in lockstep with `createTabContentFade`.
 * - Retarget an active slide when the selected label's measured width changes.
 * - Real `>= 44x44 dp` interactive hit targets while keeping visual container height & pill geometry exact.
 * - Immediate snap under `reducedMotion`.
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
  type LimSlotRef,
  type Scope,
} from '@lim/signals-runtime';
import {
  HitMode,
  engine,
  NodeShapeKind,
  SlotKind,
  taffy,
  type DrawOp,
  type NodeHandle,
  type NodeShape,
  type TaffyStyle,
  type TaffyStyleFull,
  type Vec4,
  type VisualSpec,
} from '@lim/ui-core';
import { A11yRole, useA11y, useInteractive, type InteractionRegistry } from '@lim/signals-widgets';
import { observeNodeLayout } from '../native/layoutMeasure';
import { createScalarTweenController, createVec4TweenController } from '../native/motion';
import { DURATION } from '../theme/motion';
import { HIT_TARGET_MIN, TYPOGRAPHY, color4f, type ThemePalette } from '../theme/tokens';
import { Badge } from './Badge';
import { mergeTaffyStyle, resolveMaybeProp, type MaybeProp } from './Flex';
import { Icon } from './Icon';
import type { IconName } from './icons/lucide';
import { Text } from './Text';

export interface TabItem<T extends string = string> {
  readonly id: T;
  readonly label: string;
  /** Optional inline muted count text rendered next to label (e.g. `评论 2`), matching 0.4.0 watch rail. */
  readonly countText?: string | undefined;
  /** Optional explicit underline indicator width in dp for this tab item. */
  readonly underlineWidth?: number | undefined;
  readonly icon?: IconName | undefined;
  readonly badge?: string | number | undefined;
  readonly dot?: boolean | undefined;
  readonly disabled?: boolean | undefined;
}

export type TabsVariant = 'underline' | 'capsule' | 'soft-pill';
export type TabsLayout = 'compact' | 'fill';

export interface TabsProps<T extends string = string> {
  readonly items: Accessor<readonly TabItem<T>[]>;
  readonly activeId: Accessor<T>;
  readonly onSelect: (id: T) => void;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly reduced: Accessor<boolean>;
  readonly width?: MaybeProp<number | '100%' | undefined> | undefined;
  readonly height?: MaybeProp<number | undefined> | undefined;
  readonly onActiveBounds?: ((left: number, width: number) => void) | undefined;
  readonly inScroll?: boolean | undefined;
  readonly itemWidth?: Accessor<number> | undefined;
  readonly variant?: TabsVariant | undefined;
  /** `'compact'` left-aligns natural-width tabs with measured per-tab sliding indicator; `'fill'` stretches tabs evenly (default). */
  readonly layout?: TabsLayout | undefined;
  /** Optional horizontal gap between tabs in `'compact'` layout (defaults to 20dp for underline, 6dp for pill/capsule). */
  readonly gap?: number | undefined;
  /** Optional label font size override. */
  readonly fontSize?: MaybeProp<number | undefined> | undefined;
  readonly style?: MaybeProp<TaffyStyle | undefined> | undefined;
}

export interface FilterPillsProps<T extends string = string> {
  readonly items: Accessor<readonly TabItem<T>[]>;
  readonly activeId: Accessor<T>;
  readonly onSelect: (id: T) => void;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly reduced: Accessor<boolean>;
  readonly width?: MaybeProp<number | '100%' | undefined> | undefined;
  readonly height?: number | undefined;
  readonly gap?: number | undefined;
  readonly fontSize?: number | undefined;
  readonly style?: MaybeProp<TaffyStyle | undefined> | undefined;
}

export type FilterPillBarProps<T extends string = string> = FilterPillsProps<T>;

export interface SegmentedControlProps<T extends string = string> {
  readonly items: Accessor<readonly TabItem<T>[]>;
  readonly activeId: Accessor<T>;
  readonly onSelect: (id: T) => void;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly reduced: Accessor<boolean>;
  readonly width?: MaybeProp<number | '100%' | undefined> | undefined;
  readonly height?: number | undefined;
  readonly pill?: boolean | undefined;
  readonly style?: MaybeProp<TaffyStyle | undefined> | undefined;
}

const DEFAULT_TABS_HEIGHT = HIT_TARGET_MIN;
const DEFAULT_COMPACT_UNDERLINE_HEIGHT = 36;
const DEFAULT_FILTER_PILLS_HEIGHT = 34;
const DEFAULT_SEGMENTED_HEIGHT = HIT_TARGET_MIN;
const UNDERLINE_HEIGHT = 2.5;
const UNDERLINE_RADIUS = 1.25;
const COMPACT_UNDERLINE_HEIGHT = 3;
const COMPACT_UNDERLINE_RADIUS = 1.5;
const UNDERLINE_MAX_WIDTH = 28;
const COMPACT_UNDERLINE_MAX_WIDTH = 24;
const UNDERLINE_MIN_WIDTH = 16;
const CAPSULE_INSET_X = 2;
const CAPSULE_INSET_Y = 4;
const COMPACT_UNDERLINE_GAP = 16;
const COMPACT_PILL_GAP = 6;
const SOFT_PILL_PAD_X = 14;
const SOFT_PILL_MIN_WIDTH = 44;
const SEGMENTED_PADDING = 3;
const SEGMENTED_OUTER_RADIUS = 12;
const SEGMENTED_INNER_RADIUS = 9;
const CONTENT_FADE_START_ALPHA = 0.45;
const TAB_SWITCH_DURATION_SECS = DURATION.standard / 1000;
const TAB_SWITCH_CURVE = 'smooth' as const;

function vec4Equal(a: Vec4, b: Vec4): boolean {
  return a[0] === b[0] && a[1] === b[1] && a[2] === b[2] && a[3] === b[3];
}

interface TabBounds {
  readonly left: number;
  readonly width: number;
  readonly labelLeft: number;
  readonly labelWidth: number;
}

function bindIndicator(
  scope: Scope,
  activeIndex: Accessor<number>,
  indicatorRect: Accessor<Vec4>,
  reducedMotion: Accessor<boolean>,
) {
  const initialRect = untrack(indicatorRect);
  const indicatorRectSlot = createSlot(scope, SlotKind.Vec4, initialRect);
  const indicatorTween = createVec4TweenController(scope, indicatorRectSlot.handle, {
    initial: initialRect,
    durationSecs: TAB_SWITCH_DURATION_SECS,
    curve: TAB_SWITCH_CURVE,
  });

  watch(
    scope,
    () => [activeIndex(), indicatorRect(), reducedMotion()] as const,
    ([idx, rect, reduced], prev) => {
      if (idx < 0 || rect[2] <= 0) {
        indicatorTween.snap([0, 0, 0, 0]);
        return;
      }
      const prevIdx = prev?.[0] ?? -1;
      if (reduced || prevIdx < 0 || (prevIdx === idx && !indicatorTween.isActive())) {
        indicatorTween.snap(rect);
      } else {
        indicatorTween.start(rect, {
          durationSecs: TAB_SWITCH_DURATION_SECS,
          curve: TAB_SWITCH_CURVE,
        });
      }
    },
    {
      equals: (a, b) => a[0] === b[0] && a[2] === b[2] && vec4Equal(a[1], b[1]),
    },
  );
  return indicatorRectSlot;
}

export interface TabContentFadeHandle extends LimSlotRef<SlotKind.Scalar> {
  /** True only while a non-reduced tab switch fade is active; omit `layer` when false to avoid offscreen SaveLayers at rest. */
  readonly active: Accessor<boolean>;
}

/**
 * Shared 160 ms fade-in `Slot<Scalar>` synchronized with tab/segment indicator changes
 * (`DURATION.standard = 160 ms`, `curve: 'smooth'`).
 * Starts settled at `1.0` with `active() === false` (zero offscreen `SaveLayer` at rest);
 * on each `activeKey` transition, activates the layer, dips to `0.45`, and tweens back
 * to `1.0` unless `reducedMotion` is enabled.
 */
export function createTabContentFade(
  scope: Scope,
  activeKey: Accessor<string>,
  reduced: Accessor<boolean>,
): TabContentFadeHandle {
  const opacitySlot = createSlot(scope, SlotKind.Scalar, 1.0);
  const active = signal(false);

  const tween = createScalarTweenController(scope, opacitySlot.handle, {
    initial: 1.0,
    durationSecs: TAB_SWITCH_DURATION_SECS,
    curve: TAB_SWITCH_CURVE,
  });

  watch(scope, activeKey, () => {
    if (untrack(reduced)) {
      active(false);
      tween.snap(1.0);
    } else {
      active(true);
      tween.start(
        1.0,
        {
          from: CONTENT_FADE_START_ALPHA,
          durationSecs: TAB_SWITCH_DURATION_SECS,
          curve: TAB_SWITCH_CURVE,
        },
        () => {
          active(false);
        },
      );
    }
  });

  watch(scope, reduced, (isReduced) => {
    if (isReduced) {
      active(false);
      tween.snap(1.0);
    }
  });

  return Object.assign(opacitySlot, { active });
}

export function Tabs<T extends string = string>(scope: Scope, props: TabsProps<T>): LimChild {
  const t = taffy();
  const variant: TabsVariant = props.variant ?? 'underline';
  const isSoftPill = variant === 'soft-pill';
  const activeWeight = isSoftPill ? 550 : 700;
  const layout: TabsLayout = props.layout ?? (isSoftPill ? 'compact' : 'fill');
  const isCompact = layout === 'compact';
  const compactGap = Math.max(
    0,
    props.gap ?? (variant === 'underline' ? COMPACT_UNDERLINE_GAP : COMPACT_PILL_GAP),
  );
  const labelFontSize = () =>
    resolveMaybeProp(props.fontSize) ?? (isSoftPill ? TYPOGRAPHY.caption : TYPOGRAPHY.label);
  const height = computed(() =>
    Math.max(
      1,
      resolveMaybeProp(props.height) ??
        (isSoftPill
          ? DEFAULT_FILTER_PILLS_HEIGHT
          : isCompact && variant === 'underline'
            ? DEFAULT_COMPACT_UNDERLINE_HEIGHT
            : DEFAULT_TABS_HEIGHT),
    ),
  );
  const hitHeight = () => Math.max(height(), HIT_TARGET_MIN);
  const measuredWidth = signal<number | null>(null);
  const bounds = signal<ReadonlyMap<T, TabBounds>>(new Map());

  const tabListA11y = useA11y(scope, () => ({ role: A11yRole.TabList }));

  const activeIndex = computed<number>(() => {
    const id = props.activeId();
    return props.items().findIndex((item) => item.id === id);
  });
  const hasActive = computed<boolean>(() => activeIndex() >= 0);

  const activeBounds = computed(() => bounds().get(props.activeId()));
  if (props.onActiveBounds) {
    watch(
      scope,
      () => [props.activeId(), activeBounds()] as const,
      ([, box]) => {
        if (box) props.onActiveBounds?.(box.left, box.width);
      },
      { equals: shallowArrayEqual },
    );
  }

  const cellWidth = computed<number>(() => {
    const count = props.items().length;
    if (count === 0) return 0;
    if (isCompact) {
      return activeBounds()?.width ?? 0;
    }
    if (props.itemWidth !== undefined) {
      return Math.max(1, props.itemWidth());
    }
    const explicitW = resolveMaybeProp(props.width);
    if (typeof explicitW === 'number' && explicitW > 0) {
      return explicitW / count;
    }
    const m = measuredWidth();
    if (m !== null && m > 0) {
      return m / count;
    }
    return 0;
  });

  const underlineBarWidth = computed<number>(() => {
    const cw = cellWidth();
    if (cw <= 0) return 0;
    const idx = activeIndex();
    const activeItem = idx >= 0 ? props.items()[idx] : undefined;
    const explicitW = activeItem?.underlineWidth;
    if (explicitW !== undefined && Number.isFinite(explicitW) && explicitW > 0) {
      return explicitW;
    }
    if (isCompact) {
      const labelSpan = activeBounds()?.labelWidth ?? cw;
      return Math.min(
        labelSpan,
        Math.min(COMPACT_UNDERLINE_MAX_WIDTH, Math.max(UNDERLINE_MIN_WIDTH, labelSpan - 4)),
      );
    }
    return Math.min(cw, Math.min(UNDERLINE_MAX_WIDTH, Math.max(UNDERLINE_MIN_WIDTH, cw * 0.45)));
  });

  const capsuleIndicatorWidth = computed<number>(() => {
    if (isSoftPill) {
      return Math.max(0, cellWidth());
    }
    return Math.max(0, cellWidth() - CAPSULE_INSET_X * 2);
  });
  const capsuleIndicatorHeight = () =>
    isSoftPill ? height() : Math.max(1, height() - CAPSULE_INSET_Y * 2);

  const indicatorTx = computed<number>(() => {
    const idx = activeIndex();
    const cw = cellWidth();
    if (idx < 0 || cw <= 0) return 0;
    if (isCompact) {
      const box = activeBounds();
      if (!box) return 0;
      return variant === 'underline'
        ? box.left + box.labelLeft + (box.labelWidth - underlineBarWidth()) / 2
        : box.left;
    }
    if (variant === 'underline') {
      return idx * cw + (cw - underlineBarWidth()) * 0.5;
    }
    return idx * cw;
  });

  const underlineBarHeight = isCompact ? COMPACT_UNDERLINE_HEIGHT : UNDERLINE_HEIGHT;
  const underlineBarRadius = isCompact ? COMPACT_UNDERLINE_RADIUS : UNDERLINE_RADIUS;

  const indicatorRect = computed<Vec4>(() => {
    if (!hasActive()) return [0, 0, 0, 0];
    if (variant === 'underline') {
      const bw = underlineBarWidth();
      if (bw <= 0) return [0, 0, 0, 0];
      return [indicatorTx(), Math.max(0, height() - underlineBarHeight), bw, underlineBarHeight];
    }
    const cw = capsuleIndicatorWidth();
    if (cw <= 0) return [0, 0, 0, 0];
    const x = isSoftPill ? indicatorTx() : indicatorTx() + CAPSULE_INSET_X;
    const y = isSoftPill ? 0 : CAPSULE_INSET_Y;
    return [x, y, cw, capsuleIndicatorHeight()];
  });

  const indicatorRectSlot = bindIndicator(scope, activeIndex, indicatorRect, props.reduced);

  const containerStyle = (): TaffyStyleFull => {
    const st = t.Style.default();
    const extra = resolveMaybeProp(props.style);
    mergeTaffyStyle(st, extra);

    st.display = t.Display.Flex;
    st.position = t.Position.Relative;
    st.flexDirection = t.FlexDirection.Row;
    st.alignItems = t.AlignItems.Center;
    if (isCompact) {
      st.justifyContent = t.JustifyContent.FlexStart;
      st.gap.width = t.LengthPercentage.length(compactGap);
    }
    if (extra?.flexShrink === undefined) {
      st.flexShrink = 0;
    }
    if (extra?.size?.height === undefined) {
      st.size.height = t.Dimension.length(height());
    }
    if (extra?.size?.width === undefined) {
      const w = resolveMaybeProp(props.width);
      if (typeof w === 'number') {
        st.size.width = t.Dimension.length(Math.max(0, w));
      } else if (w === '100%') {
        st.size.width = t.Dimension.percent(1);
      } else if (!isCompact && props.itemWidth === undefined) {
        st.size.width = t.Dimension.percent(1);
      }
    }
    return st;
  };

  const indicatorStyle = fixed<TaffyStyle>({
    position: t.Position.Absolute,
    inset: {
      left: t.LengthPercentageAuto.length(0),
      top: t.LengthPercentageAuto.length(0),
      right: t.LengthPercentageAuto.length(0),
      bottom: t.LengthPercentageAuto.length(0),
    },
  });

  const indicatorVisual = (): VisualSpec => {
    const p = props.palette();
    const isVisible = hasActive();
    if (variant === 'underline') {
      const shape: NodeShape = {
        kind: NodeShapeKind.SlotRRect,
        rect: indicatorRectSlot.handle,
        radius: underlineBarRadius,
      };
      return {
        shape,
        hit: HitMode.IgnoreSubtree,
        content: isVisible
          ? [{ op: 'shape', paint: { color: color4f(p.ink), antiAlias: true } }]
          : [],
      };
    }

    const shape: NodeShape = {
      kind: NodeShapeKind.SlotRRect,
      rect: indicatorRectSlot.handle,
    };
    const fillHex = p.dark ? p.surfaceElevated : p.surface;
    const content: DrawOp[] = isVisible
      ? [
          ...(!p.dark && isSoftPill
            ? [
                {
                  op: 'shape' as const,
                  geometry: {
                    kind: NodeShapeKind.SlotRRect as const,
                    rect: indicatorRectSlot.handle,
                  },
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
          {
            op: 'shape',
            geometry: {
              kind: NodeShapeKind.SlotRRect,
              rect: indicatorRectSlot.handle,
              inset: 0.5,
            },
            paint: {
              style: 'Stroke',
              strokeWidth: 1,
              color: color4f(p.line),
              antiAlias: true,
            },
          },
        ]
      : [];
    return {
      shape,
      hit: HitMode.IgnoreSubtree,
      content,
    };
  };

  const indicatorNode = LimNode({
    style: indicatorStyle,
    visual: indicatorVisual,
  });

  const tabItemsList = For({
    each: props.items,
    key: (item) => item.id,
    children: (itemScope, item) => {
      const isActive = computed(() => item().id === props.activeId());
      const isDisabled = computed(() => item().disabled === true);
      const fgColor = computed(() => {
        const p = props.palette();
        return color4f(isActive() ? p.ink : p.muted);
      });

      const interactive = useInteractive(itemScope, props.interactions, {
        onClick: () => {
          const cur = item();
          if (cur.disabled !== true) {
            props.onSelect(cur.id);
          }
        },
        trackPress: true,
        trackHover: true,
        pressInScroll: props.inScroll ?? false,
        a11y: () => {
          const cur = item();
          return {
            role: A11yRole.Tab,
            label: cur.label,
            selected: isActive(),
            disabled: cur.disabled === true,
          };
        },
      });

      const itemStyle = (): TaffyStyleFull => {
        const st = t.Style.default();
        st.display = t.Display.Flex;
        st.flexDirection = t.FlexDirection.Row;
        st.alignItems = t.AlignItems.Center;
        st.justifyContent = t.JustifyContent.Center;
        if (!isSoftPill) {
          st.gap.width = t.LengthPercentage.length(5);
        }
        st.size.height = t.Dimension.length(hitHeight());
        st.minSize.width = t.Dimension.length(HIT_TARGET_MIN);
        st.minSize.height = t.Dimension.length(HIT_TARGET_MIN);
        if (isCompact) {
          st.flexGrow = 0;
          st.flexShrink = 0;
          if (variant !== 'underline' && !isSoftPill) {
            st.minSize.width = t.Dimension.length(Math.max(HIT_TARGET_MIN, SOFT_PILL_MIN_WIDTH));
            st.padding.left = t.LengthPercentage.length(SOFT_PILL_PAD_X);
            st.padding.right = t.LengthPercentage.length(SOFT_PILL_PAD_X);
          }
        } else if (props.itemWidth !== undefined) {
          st.flexShrink = 0;
          st.padding.left = t.LengthPercentage.length(8);
          st.padding.right = t.LengthPercentage.length(8);
          st.size.width = t.Dimension.length(Math.max(1, props.itemWidth()));
        } else {
          st.flexGrow = 1;
          st.flexShrink = 1;
          st.flexBasis = t.Dimension.length(0);
          st.padding.left = t.LengthPercentage.length(8);
          st.padding.right = t.LengthPercentage.length(8);
        }
        return st;
      };

      const itemVisual = (): VisualSpec => {
        const disabled = isDisabled();
        const pressed = !disabled && interactive.pressed();
        const spec: VisualSpec = {
          hit: HitMode.Auto,
        };
        if (disabled) {
          spec.layer = { opacity: 0.45 };
        } else if (pressed) {
          spec.layer = { opacity: 0.72 };
        }
        return spec;
      };

      let unobserveItem: (() => void) | undefined;
      const cleanupItemObserver = (): void => {
        unobserveItem?.();
        unobserveItem = undefined;
      };
      const itemId = untrack(item).id;
      itemScope.onCleanup(() => {
        cleanupItemObserver();
        if (!isCompact || scope.closing || scope.disposed) return;
        const current = untrack(bounds);
        if (!current.has(itemId) || untrack(props.items).some((tab) => tab.id === itemId)) return;
        const next = new Map(current);
        next.delete(itemId);
        bounds(next);
      });

      let labelNode: NodeHandle | null = null;
      const label = Text(itemScope, {
        text: () => item().label,
        fontSize: labelFontSize,
        fontWeight: () => (isActive() ? activeWeight : 500),
        color: fgColor,
        maxLines: 1,
      });
      const tabContentChildren: LimChild[] = [
        Show({
          when: () => item().icon ?? null,
          children: (iconScope, iconName) =>
            Icon(iconScope, {
              name: iconName,
              size: fixed(16),
              color: fgColor,
            }),
        }),
        isCompact && variant === 'underline'
          ? LimNode(
              {
                style: fixed<TaffyStyle>({ flexShrink: 0 }),
                onMountNode: (node) => {
                  labelNode = node;
                },
                onUnmountNode: () => {
                  labelNode = null;
                },
              },
              label,
            )
          : label,
        Show({
          when: () => {
            const c = item().countText;
            return c !== undefined && c.length > 0 ? c : null;
          },
          children: (countScope, countVal) =>
            Text(countScope, {
              text: countVal,
              fontSize: fixed(TYPOGRAPHY.micro),
              fontWeight: fixed(400),
              color: () => color4f(props.palette().tertiary),
              maxLines: fixed(1),
            }),
        }),
        Show({
          when: () => {
            const b = item().badge;
            return b !== undefined && b !== '' ? b : null;
          },
          children: (badgeScope, badgeVal) =>
            Badge(badgeScope, {
              text: badgeVal,
              tone: 'neutral',
              palette: props.palette,
            }),
        }),
        Show({
          when: () => item().dot === true,
          children: (dotScope) =>
            LimNode(
              {
                style: fixed<TaffyStyle>({
                  alignSelf: t.AlignItems.FlexStart,
                  margin: {
                    top: t.LengthPercentageAuto.length(4),
                    left: t.LengthPercentageAuto.length(-3),
                  },
                }),
                visual: fixed({ hit: HitMode.IgnoreSubtree }),
              },
              Badge(dotScope, {
                dot: true,
                tone: 'danger',
                palette: props.palette,
              }),
            ),
        }),
      ];

      const renderedItemChildren: LimChild[] = isSoftPill
        ? [
            LimNode(
              {
                style: computed<TaffyStyle>(() => ({
                  display: t.Display.Flex,
                  flexDirection: t.FlexDirection.Row,
                  alignItems: t.AlignItems.Center,
                  justifyContent: t.JustifyContent.Center,
                  gap: { width: t.LengthPercentage.length(5) },
                  size: { height: t.Dimension.length(height()) },
                  minSize: { width: t.Dimension.length(SOFT_PILL_MIN_WIDTH) },
                  padding: {
                    left: t.LengthPercentage.length(SOFT_PILL_PAD_X),
                    right: t.LengthPercentage.length(SOFT_PILL_PAD_X),
                  },
                })),
                visual: (): VisualSpec => {
                  const hoveredInactive = !isDisabled() && !isActive() && interactive.hovered();
                  return {
                    hit: HitMode.IgnoreSubtree,
                    shape: { kind: 'SelfRRect', radius: 9999 },
                    ...(hoveredInactive
                      ? {
                          underlay: [
                            {
                              op: 'shape',
                              paint: { color: color4f(props.palette().hover), antiAlias: true },
                            },
                          ],
                        }
                      : {}),
                  };
                },
              },
              ...tabContentChildren,
            ),
          ]
        : tabContentChildren;

      return LimNode(
        {
          style: itemStyle,
          visual: itemVisual,
          attach: interactive.attach,
          ...(isCompact
            ? {
                onMountNode: (handle: NodeHandle) => {
                  cleanupItemObserver();
                  unobserveItem = observeNodeLayout(handle, (box) => {
                    const id = untrack(item).id;
                    const cur = untrack(bounds);
                    const left = engine().layout(handle).x;
                    const labelBox = labelNode !== null ? engine().layout(labelNode) : null;
                    const labelLeft = labelBox?.x ?? 0;
                    const labelWidth = labelBox?.width || box.width;
                    const old = cur.get(id);
                    if (
                      old &&
                      old.width === box.width &&
                      old.left === left &&
                      old.labelLeft === labelLeft &&
                      old.labelWidth === labelWidth
                    )
                      return;
                    bounds(new Map(cur).set(id, { left, width: box.width, labelLeft, labelWidth }));
                  });
                },
                onUnmountNode: cleanupItemObserver,
              }
            : {}),
        },
        ...renderedItemChildren,
      );
    },
  });

  let unobserveTabs: (() => void) | undefined;
  const onMountNode = (handle: NodeHandle): void => {
    if (isCompact) return;
    const explicitW = resolveMaybeProp(props.width);
    if (props.itemWidth !== undefined || typeof explicitW === 'number') return;
    unobserveTabs?.();
    unobserveTabs = observeNodeLayout(handle, (box) => {
      const prev = measuredWidth();
      if (prev === null || Math.abs(prev - box.width) > 0.25) {
        measuredWidth(box.width);
      }
    });
  };

  return LimNode(
    {
      style: containerStyle,
      visual: fixed({ hit: HitMode.PassThroughSelf }),
      attach: tabListA11y.attach,
      onMountNode,
      onUnmountNode: () => {
        unobserveTabs?.();
        unobserveTabs = undefined;
        measuredWidth(null);
      },
    },
    ...(variant === 'capsule' || variant === 'soft-pill'
      ? [indicatorNode, tabItemsList]
      : [tabItemsList, indicatorNode]),
  );
}

/**
 * 0.4.0 filter capsule strip (`src/tabs.rs::pill_strip`):
 * White elevated active pill (`surface` / `surfaceElevated` + hairline border, `ink` text,
 * `fontWeight: 550`, `radius: 9999`) over transparent borderless inactive labels (`muted`).
 */
export function FilterPills<T extends string = string>(
  scope: Scope,
  props: FilterPillsProps<T>,
): LimChild {
  return Tabs(scope, {
    ...props,
    variant: 'soft-pill',
    layout: 'compact',
    height: props.height ?? DEFAULT_FILTER_PILLS_HEIGHT,
    gap: props.gap ?? COMPACT_PILL_GAP,
    fontSize: props.fontSize ?? TYPOGRAPHY.caption,
  });
}

export const FilterPillBar = FilterPills;

export function SegmentedControl<T extends string = string>(
  scope: Scope,
  props: SegmentedControlProps<T>,
): LimChild {
  const t = taffy();
  const height = Math.max(24, props.height ?? DEFAULT_SEGMENTED_HEIGHT);
  const innerHeight = Math.max(1, height - SEGMENTED_PADDING * 2);
  const measuredWidth = signal<number | null>(null);

  const tabListA11y = useA11y(scope, () => ({ role: A11yRole.TabList }));

  const activeIndex = computed<number>(() => {
    const id = props.activeId();
    return props.items().findIndex((item) => item.id === id);
  });
  const hasActive = computed<boolean>(() => activeIndex() >= 0);

  const resolvedOuterWidth = computed<number>(() => {
    const explicitW = resolveMaybeProp(props.width);
    if (typeof explicitW === 'number' && explicitW > 0) {
      return explicitW;
    }
    const m = measuredWidth();
    if (m !== null && m > 0) {
      return m;
    }
    return 0;
  });

  const cellWidth = computed<number>(() => {
    const count = props.items().length;
    if (count === 0) return 0;
    const trackW = Math.max(0, resolvedOuterWidth() - SEGMENTED_PADDING * 2);
    return trackW / count;
  });

  const indicatorRect = computed<Vec4>(() => {
    const idx = activeIndex();
    const cw = cellWidth();
    if (idx < 0 || cw <= 0) return [0, 0, 0, 0];
    return [idx * cw, 0, cw, innerHeight];
  });

  const indicatorRectSlot = bindIndicator(scope, activeIndex, indicatorRect, props.reduced);

  const containerStyle = (): TaffyStyleFull => {
    const st = t.Style.default();
    const extra = resolveMaybeProp(props.style);
    mergeTaffyStyle(st, extra);

    st.display = t.Display.Flex;
    st.position = t.Position.Relative;
    st.flexDirection = t.FlexDirection.Row;
    st.alignItems = t.AlignItems.Center;
    st.padding.top = t.LengthPercentage.length(SEGMENTED_PADDING);
    st.padding.right = t.LengthPercentage.length(SEGMENTED_PADDING);
    st.padding.bottom = t.LengthPercentage.length(SEGMENTED_PADDING);
    st.padding.left = t.LengthPercentage.length(SEGMENTED_PADDING);
    if (extra?.flexShrink === undefined) {
      st.flexShrink = 0;
    }
    if (extra?.size?.height === undefined) {
      st.size.height = t.Dimension.length(height);
    }
    if (extra?.size?.width === undefined) {
      const w = resolveMaybeProp(props.width);
      if (typeof w === 'number') {
        st.size.width = t.Dimension.length(Math.max(0, w));
      } else {
        st.size.width = t.Dimension.percent(1);
      }
    }
    return st;
  };

  const containerVisual = (): VisualSpec => {
    const p = props.palette();
    const outerRadius = props.pill ? 9999 : SEGMENTED_OUTER_RADIUS;
    const shape: NodeShape = { kind: 'SelfRRect', radius: outerRadius };
    const underlay: DrawOp[] = [
      { op: 'shape', paint: { color: color4f(p.soft), antiAlias: true } },
      {
        op: 'shape',
        geometry: { kind: 'SelfRRect', radius: outerRadius, inset: 0.5 },
        paint: {
          style: 'Stroke',
          strokeWidth: 1,
          color: color4f(p.line),
          antiAlias: true,
        },
      },
    ];
    return {
      shape,
      hit: HitMode.PassThroughSelf,
      underlay,
    };
  };

  const indicatorStyle = fixed<TaffyStyle>({
    position: t.Position.Absolute,
    inset: {
      left: t.LengthPercentageAuto.length(SEGMENTED_PADDING),
      top: t.LengthPercentageAuto.length(SEGMENTED_PADDING),
      right: t.LengthPercentageAuto.length(SEGMENTED_PADDING),
      bottom: t.LengthPercentageAuto.length(SEGMENTED_PADDING),
    },
  });

  const indicatorVisual = (): VisualSpec => {
    const p = props.palette();
    const isVisible = hasActive();
    const radius = props.pill ? undefined : SEGMENTED_INNER_RADIUS;
    const shape: NodeShape = {
      kind: NodeShapeKind.SlotRRect,
      rect: indicatorRectSlot.handle,
      ...(radius !== undefined ? { radius } : {}),
    };
    const content: DrawOp[] = isVisible
      ? [
          { op: 'shape', paint: { color: color4f(p.surface), antiAlias: true } },
          {
            op: 'shape',
            geometry: {
              kind: NodeShapeKind.SlotRRect,
              rect: indicatorRectSlot.handle,
              ...(radius !== undefined ? { radius } : {}),
              inset: 0.5,
            },
            paint: {
              style: 'Stroke',
              strokeWidth: 1,
              color: color4f(p.line),
              antiAlias: true,
            },
          },
        ]
      : [];
    return {
      shape,
      hit: HitMode.IgnoreSubtree,
      content,
    };
  };

  let unobserveSeg: (() => void) | undefined;
  const onMountNode = (handle: NodeHandle): void => {
    const explicitW = resolveMaybeProp(props.width);
    if (typeof explicitW === 'number') return;
    unobserveSeg?.();
    unobserveSeg = observeNodeLayout(handle, (box) => {
      const prev = measuredWidth();
      if (prev === null || Math.abs(prev - box.width) > 0.25) {
        measuredWidth(box.width);
      }
    });
  };

  return LimNode(
    {
      style: containerStyle,
      visual: containerVisual,
      attach: tabListA11y.attach,
      onMountNode,
      onUnmountNode: () => {
        unobserveSeg?.();
        unobserveSeg = undefined;
        measuredWidth(null);
      },
    },
    LimNode({
      style: indicatorStyle,
      visual: indicatorVisual,
    }),
    For({
      each: props.items,
      key: (item) => item.id,
      children: (itemScope, item) => {
        const isActive = computed(() => item().id === props.activeId());
        const isDisabled = computed(() => item().disabled === true);
        const fgColor = computed(() => {
          const p = props.palette();
          return color4f(isActive() ? p.ink : p.muted);
        });

        const interactive = useInteractive(itemScope, props.interactions, {
          onClick: () => {
            const cur = item();
            if (cur.disabled !== true) {
              props.onSelect(cur.id);
            }
          },
          trackPress: true,
          trackHover: true,
          a11y: () => {
            const cur = item();
            return {
              role: A11yRole.Tab,
              label: cur.label,
              selected: isActive(),
              disabled: cur.disabled === true,
            };
          },
        });

        const segHitH = Math.max(innerHeight, HIT_TARGET_MIN);
        const segStyle = fixed<TaffyStyle>({
          display: t.Display.Flex,
          flexDirection: t.FlexDirection.Row,
          alignItems: t.AlignItems.Center,
          justifyContent: t.JustifyContent.Center,
          flexGrow: 1,
          flexShrink: 1,
          flexBasis: t.Dimension.length(0),
          gap: { width: t.LengthPercentage.length(5) },
          size: { height: t.Dimension.length(segHitH) },
          minSize: {
            width: t.Dimension.length(HIT_TARGET_MIN),
            height: t.Dimension.length(HIT_TARGET_MIN),
          },
          padding: {
            left: t.LengthPercentage.length(8),
            right: t.LengthPercentage.length(8),
          },
        });

        const segVisual = (): VisualSpec => {
          const disabled = isDisabled();
          const pressed = !disabled && interactive.pressed();
          const spec: VisualSpec = {
            hit: HitMode.Auto,
          };
          if (disabled) {
            spec.layer = { opacity: 0.45 };
          } else if (pressed) {
            spec.layer = { opacity: 0.72 };
          }
          return spec;
        };

        return LimNode(
          {
            style: segStyle,
            visual: segVisual,
            attach: interactive.attach,
          },
          Show({
            when: () => item().icon ?? null,
            children: (iconScope, iconName) =>
              Icon(iconScope, {
                name: iconName,
                size: fixed(15),
                color: fgColor,
              }),
          }),
          Text(itemScope, {
            text: () => item().label,
            fontSize: fixed(TYPOGRAPHY.label),
            fontWeight: fixed(500),
            color: fgColor,
            maxLines: fixed(1),
          }),
          Show({
            when: () => {
              const b = item().badge;
              return b !== undefined && b !== '' ? b : null;
            },
            children: (badgeScope, badgeVal) =>
              Badge(badgeScope, {
                text: badgeVal,
                tone: 'neutral',
                palette: props.palette,
              }),
          }),
        );
      },
    }),
  );
}
