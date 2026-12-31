/**
 * Native animated tab bar (`Tabs`), capsule segmented switcher (`SegmentedControl`),
 * and synchronized 160 ms content fade helper (`createTabContentFade`).
 *
 * Aligns with `docs/ui-guidelines.md`, `docs/motion-guidelines.md`, and `src/tabs.rs`:
 * - Relative containing block (`Position.Relative`) with absolute sliding indicator driven
 *   purely by `Slot<Matrix>` + `createElasticController` (`SPRING_PRESETS.standard`) with
 *   zero Taffy layout reflow on tab switch.
 * - Constant typography across active/inactive states to eliminate horizontal width jitter.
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
  SlotKind,
  skia,
  taffy,
  type DrawOp,
  type NodeHandle,
  type NodeShape,
  type TaffyStyle,
  type TaffyStyleFull,
  type VisualSpec,
} from '@lim/ui-core';
import { A11yRole, useA11y, useInteractive, type InteractionRegistry } from '@lim/signals-widgets';
import { observeNodeLayout } from '../native/layoutMeasure';
import { createElasticController, createSpringController } from '../native/motion';
import { SPRING_PRESETS } from '../theme/motion';
import { HIT_TARGET_MIN, TYPOGRAPHY, color4f, type ThemePalette } from '../theme/tokens';
import { Badge } from './Badge';
import { mergeTaffyStyle, resolveMaybeProp, type MaybeProp } from './Flex';
import { Icon } from './Icon';
import type { IconName } from './icons/lucide';
import { Text } from './Text';

export interface TabItem<T extends string = string> {
  readonly id: T;
  readonly label: string;
  readonly icon?: IconName | undefined;
  readonly badge?: string | number | undefined;
  readonly dot?: boolean | undefined;
  readonly disabled?: boolean | undefined;
}

export interface TabsProps<T extends string = string> {
  readonly items: Accessor<readonly TabItem<T>[]>;
  readonly activeId: Accessor<T>;
  readonly onSelect: (id: T) => void;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly reduced: Accessor<boolean>;
  readonly width?: MaybeProp<number | '100%' | undefined> | undefined;
  readonly height?: number | undefined;
  readonly itemWidth?: Accessor<number> | undefined;
  readonly variant?: 'underline' | 'capsule' | undefined;
  readonly style?: MaybeProp<TaffyStyle | undefined> | undefined;
}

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
const DEFAULT_SEGMENTED_HEIGHT = HIT_TARGET_MIN;
const DEFAULT_TAB_CELL_WIDTH = 80;
const UNDERLINE_HEIGHT = 2.5;
const UNDERLINE_RADIUS = 1.25;
const UNDERLINE_MAX_WIDTH = 28;
const UNDERLINE_MIN_WIDTH = 16;
const CAPSULE_INSET_X = 2;
const CAPSULE_INSET_Y = 4;
const SEGMENTED_PADDING = 3;
const SEGMENTED_OUTER_RADIUS = 12;
const SEGMENTED_INNER_RADIUS = 9;
const CONTENT_FADE_START_ALPHA = 0.45;

export interface TabContentFadeHandle extends LimSlotRef<SlotKind.Scalar> {
  /** True only after a non-reduced tab switch triggers a fade; omit `layer` when false to avoid offscreen SaveLayers at rest. */
  readonly active: Accessor<boolean>;
}

/**
 * Shared 160 ms fade-in `Slot<Scalar>` synchronized with tab/segment indicator changes.
 * Starts settled at `1.0` with `active() === false` (zero offscreen `SaveLayer` at rest);
 * on each `activeKey` transition, activates the layer, dips to `0.45`, and springs back
 * to `1.0` unless `reducedMotion` is enabled.
 */
export function createTabContentFade(
  scope: Scope,
  activeKey: Accessor<string>,
  reduced: Accessor<boolean>,
): TabContentFadeHandle {
  const opacitySlot = createSlot(scope, SlotKind.Scalar, 1.0);
  const active = signal(false);
  const spring = createSpringController(scope, opacitySlot.handle, {
    stiffness: SPRING_PRESETS.standard.stiffness,
    damping: SPRING_PRESETS.standard.damping,
    mass: SPRING_PRESETS.standard.mass,
    initial: 1.0,
  });

  watch(scope, activeKey, () => {
    if (untrack(reduced)) {
      active(false);
      spring.snap(1.0);
    } else {
      active(true);
      spring.snap(CONTENT_FADE_START_ALPHA);
      spring.setTarget(1.0);
    }
  });

  watch(scope, reduced, (isReduced) => {
    if (isReduced) {
      active(false);
      spring.snap(1.0);
    }
  });

  return Object.assign(opacitySlot, { active });
}

export function Tabs<T extends string = string>(scope: Scope, props: TabsProps<T>): LimChild {
  const t = taffy();
  const variant = props.variant ?? 'underline';
  const height = Math.max(1, props.height ?? DEFAULT_TABS_HEIGHT);
  const measuredWidth = signal<number | null>(null);

  const tabListA11y = useA11y(scope, () => ({ role: A11yRole.TabList }));

  const activeIndex = computed<number>(() => {
    const id = props.activeId();
    return props.items().findIndex((item) => item.id === id);
  });
  const hasActive = computed<boolean>(() => activeIndex() >= 0);

  const cellWidth = computed<number>(() => {
    const count = props.items().length;
    if (count === 0) return 0;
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
    return DEFAULT_TAB_CELL_WIDTH;
  });

  const underlineBarWidth = computed<number>(() => {
    const cw = cellWidth();
    if (cw <= 0) return 0;
    return Math.min(cw, Math.min(UNDERLINE_MAX_WIDTH, Math.max(UNDERLINE_MIN_WIDTH, cw * 0.45)));
  });

  const capsuleIndicatorWidth = computed<number>(() =>
    Math.max(0, cellWidth() - CAPSULE_INSET_X * 2),
  );
  const capsuleIndicatorHeight = Math.max(1, height - CAPSULE_INSET_Y * 2);

  const indicatorTx = computed<number>(() => {
    const idx = activeIndex();
    const cw = cellWidth();
    if (idx < 0 || cw <= 0) return 0;
    if (variant === 'underline') {
      return idx * cw + (cw - underlineBarWidth()) * 0.5;
    }
    return idx * cw;
  });

  const initialTx = untrack(indicatorTx);
  const indicatorMatrixSlot = createSlot(
    scope,
    SlotKind.Matrix,
    initialTx !== 0 ? skia().Matrix.translate(initialTx, 0) : skia().Matrix.identity(),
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
  if (initialTx !== 0) {
    indicatorCtrl.snap(1, 1, initialTx, 0);
  }

  watch(
    scope,
    () => [activeIndex(), cellWidth(), indicatorTx(), props.reduced()] as const,
    ([idx, cw, tx, reduced], prev) => {
      if (idx < 0 || cw <= 0) return;
      const prevIdx = prev?.[0] ?? -1;
      const prevCw = prev?.[1] ?? 0;
      if (reduced || prevIdx < 0 || Math.abs(cw - prevCw) > 0.5) {
        indicatorCtrl.snap(1, 1, tx, 0);
      } else {
        indicatorCtrl.setTarget(1, 1, tx, 0);
      }
    },
    { equals: shallowArrayEqual },
  );

  const containerStyle = (): TaffyStyleFull => {
    const st = t.Style.default();
    const extra = resolveMaybeProp(props.style);
    mergeTaffyStyle(st, extra);

    st.display = t.Display.Flex;
    st.position = t.Position.Relative;
    st.flexDirection = t.FlexDirection.Row;
    st.alignItems = t.AlignItems.Center;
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
      } else if (w === '100%') {
        st.size.width = t.Dimension.percent(1);
      } else if (props.itemWidth === undefined) {
        st.size.width = t.Dimension.percent(1);
      }
    }
    return st;
  };

  const indicatorStyle = computed<TaffyStyle>(() => {
    if (variant === 'underline') {
      return {
        position: t.Position.Absolute,
        inset: {
          left: t.LengthPercentageAuto.length(0),
          bottom: t.LengthPercentageAuto.length(0),
        },
        size: {
          width: t.Dimension.length(underlineBarWidth()),
          height: t.Dimension.length(UNDERLINE_HEIGHT),
        },
      };
    }
    return {
      position: t.Position.Absolute,
      inset: {
        left: t.LengthPercentageAuto.length(CAPSULE_INSET_X),
        top: t.LengthPercentageAuto.length(CAPSULE_INSET_Y),
      },
      size: {
        width: t.Dimension.length(capsuleIndicatorWidth()),
        height: t.Dimension.length(capsuleIndicatorHeight),
      },
    };
  });

  const indicatorVisual = (): VisualSpec => {
    const p = props.palette();
    const isVisible = hasActive();

    if (variant === 'underline') {
      const bw = underlineBarWidth();
      const shape: NodeShape =
        bw > 0
          ? {
              kind: 'RRect',
              rect: { x: 0, y: 0, width: bw, height: UNDERLINE_HEIGHT },
              radius: UNDERLINE_RADIUS,
            }
          : { kind: 'SelfBox' };
      return {
        shape,
        hit: HitMode.IgnoreSubtree,
        transform: indicatorMatrixSlot.handle,
        content:
          isVisible && bw > 0
            ? [{ op: 'shape', paint: { color: color4f(p.ink), antiAlias: true } }]
            : [],
      };
    }

    const cw = capsuleIndicatorWidth();
    const ch = capsuleIndicatorHeight;
    const radius = Math.min(cw, ch) * 0.5;
    const shape: NodeShape =
      cw > 0 && ch > 0
        ? {
            kind: 'RRect',
            rect: { x: 0, y: 0, width: cw, height: ch },
            radius,
          }
        : { kind: 'SelfBox' };
    const fillHex = p.dark ? p.surfaceElevated : p.surface;
    const content: DrawOp[] =
      isVisible && cw > 0
        ? [
            { op: 'shape', paint: { color: color4f(fillHex), antiAlias: true } },
            {
              op: 'shape',
              geometry:
                cw > 1 && ch > 1
                  ? {
                      kind: 'RRect',
                      rect: { x: 0.5, y: 0.5, width: cw - 1, height: ch - 1 },
                      radius: Math.max(0, radius - 0.5),
                    }
                  : shape,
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
      transform: indicatorMatrixSlot.handle,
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
        st.gap.width = t.LengthPercentage.length(5);
        st.size.height = t.Dimension.percent(1);
        st.padding.left = t.LengthPercentage.length(8);
        st.padding.right = t.LengthPercentage.length(8);
        if (props.itemWidth !== undefined) {
          st.flexShrink = 0;
          st.size.width = t.Dimension.length(Math.max(1, props.itemWidth()));
        } else {
          st.flexGrow = 1;
          st.flexShrink = 1;
          st.flexBasis = t.Dimension.length(0);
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

      return LimNode(
        {
          style: itemStyle,
          visual: itemVisual,
          attach: interactive.attach,
        },
        Show({
          when: () => item().icon ?? null,
          children: (iconScope, iconName) =>
            Icon(iconScope, {
              name: iconName,
              size: fixed(16),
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
        Show({
          when: () => item().dot === true,
          children: (dotScope) =>
            Badge(dotScope, {
              dot: true,
              tone: 'danger',
              palette: props.palette,
            }),
        }),
      );
    },
  });

  let unobserveTabs: (() => void) | undefined;
  const onMountNode = (handle: NodeHandle): void => {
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
    ...(variant === 'capsule' ? [indicatorNode, tabItemsList] : [tabItemsList, indicatorNode]),
  );
}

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
    const count = props.items().length;
    return count > 0 ? count * DEFAULT_TAB_CELL_WIDTH + SEGMENTED_PADDING * 2 : 0;
  });

  const cellWidth = computed<number>(() => {
    const count = props.items().length;
    if (count === 0) return 0;
    const trackW = Math.max(0, resolvedOuterWidth() - SEGMENTED_PADDING * 2);
    return trackW / count;
  });

  const indicatorTx = computed<number>(() => {
    const idx = activeIndex();
    const cw = cellWidth();
    if (idx < 0 || cw <= 0) return 0;
    return idx * cw;
  });

  const initialTx = untrack(indicatorTx);
  const indicatorMatrixSlot = createSlot(
    scope,
    SlotKind.Matrix,
    initialTx !== 0 ? skia().Matrix.translate(initialTx, 0) : skia().Matrix.identity(),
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
  if (initialTx !== 0) {
    indicatorCtrl.snap(1, 1, initialTx, 0);
  }

  watch(
    scope,
    () => [activeIndex(), cellWidth(), indicatorTx(), props.reduced()] as const,
    ([idx, cw, tx, reduced], prev) => {
      if (idx < 0 || cw <= 0) return;
      const prevIdx = prev?.[0] ?? -1;
      const prevCw = prev?.[1] ?? 0;
      if (reduced || prevIdx < 0 || Math.abs(cw - prevCw) > 0.5) {
        indicatorCtrl.snap(1, 1, tx, 0);
      } else {
        indicatorCtrl.setTarget(1, 1, tx, 0);
      }
    },
    { equals: shallowArrayEqual },
  );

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
    const outerW = resolvedOuterWidth();
    const hasBounds = outerW > 0 && height > 0;
    const outerRadius = props.pill ? height * 0.5 : SEGMENTED_OUTER_RADIUS;
    const shape: NodeShape = hasBounds
      ? {
          kind: 'RRect',
          rect: { x: 0, y: 0, width: outerW, height },
          radius: outerRadius,
        }
      : { kind: 'SelfBox' };
    const underlay: DrawOp[] = [
      { op: 'shape', paint: { color: color4f(p.soft), antiAlias: true } },
    ];
    if (hasBounds && outerW > 1 && height > 1) {
      underlay.push({
        op: 'shape',
        geometry: {
          kind: 'RRect',
          rect: { x: 0.5, y: 0.5, width: outerW - 1, height: height - 1 },
          radius: Math.max(0, outerRadius - 0.5),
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

  const indicatorStyle = computed<TaffyStyle>(() => ({
    position: t.Position.Absolute,
    inset: {
      left: t.LengthPercentageAuto.length(SEGMENTED_PADDING),
      top: t.LengthPercentageAuto.length(SEGMENTED_PADDING),
    },
    size: {
      width: t.Dimension.length(cellWidth()),
      height: t.Dimension.length(innerHeight),
    },
  }));

  const indicatorVisual = (): VisualSpec => {
    const p = props.palette();
    const cw = cellWidth();
    const isVisible = hasActive() && cw > 0;
    const radius = props.pill
      ? Math.min(innerHeight * 0.5, cw * 0.5)
      : Math.min(SEGMENTED_INNER_RADIUS, innerHeight * 0.5, cw * 0.5);
    const shape: NodeShape = isVisible
      ? {
          kind: 'RRect',
          rect: { x: 0, y: 0, width: cw, height: innerHeight },
          radius,
        }
      : { kind: 'SelfBox' };
    const content: DrawOp[] = isVisible
      ? [
          { op: 'shape', paint: { color: color4f(p.surface), antiAlias: true } },
          ...(cw > 1 && innerHeight > 1
            ? [
                {
                  op: 'shape' as const,
                  geometry: {
                    kind: 'RRect' as const,
                    rect: { x: 0.5, y: 0.5, width: cw - 1, height: innerHeight - 1 },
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

        const segStyle = fixed<TaffyStyle>({
          display: t.Display.Flex,
          flexDirection: t.FlexDirection.Row,
          alignItems: t.AlignItems.Center,
          justifyContent: t.JustifyContent.Center,
          flexGrow: 1,
          flexShrink: 1,
          flexBasis: t.Dimension.length(0),
          gap: { width: t.LengthPercentage.length(5) },
          size: { height: t.Dimension.percent(1) },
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
