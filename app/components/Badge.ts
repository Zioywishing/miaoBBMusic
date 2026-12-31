/**
 * Native status indicator badge (`Badge`) and interactive filter/tag pill (`Chip`).
 *
 * - `Badge`: supports notification dot (`dot: true`), numeric/short-text pill, and dark
 *   translucent cover corner badge (`tone: 'overlay'`, `#0e0f12b8` + `#ffffff`).
 * - `Chip`: tactile capsule filter/tag button with selected (`cta`/`onCta`) vs unselected
 *   (`soft`/`ink`) states, touch-friendly hit target, hover/press feedback, and `reducedMotion`.
 */

import {
  LimNode,
  Show,
  computed,
  fixed,
  signal,
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import {
  HitMode,
  taffy,
  type Color4f,
  type DrawOp,
  type NodeHandle,
  type NodeShape,
  type TaffyStyle,
  type TaffyStyleFull,
  type VisualSpec,
} from '@lim/ui-core';
import { A11yRole, useInteractive, type InteractionRegistry } from '@lim/signals-widgets';
import { observeNodeLayout } from '../native/layoutMeasure';
import { createTactileScale } from '../native/motion';
import { SCALE } from '../theme/motion';
import { HIT_TARGET_MIN, TYPOGRAPHY, color4f, type ThemePalette } from '../theme/tokens';
import { mergeTaffyStyle, resolveMaybeProp, type MaybeProp } from './Flex';
import { Icon } from './Icon';
import type { IconName } from './icons/lucide';
import { Text } from './Text';

export type BadgeTone = 'neutral' | 'accent' | 'danger' | 'overlay';

export interface BadgeProps {
  readonly text?: MaybeProp<string | number | undefined> | undefined;
  readonly dot?: MaybeProp<boolean | undefined> | undefined;
  readonly tone?: MaybeProp<BadgeTone | undefined> | undefined;
  readonly icon?: MaybeProp<IconName | undefined> | undefined;
  readonly palette: Accessor<ThemePalette>;
  readonly style?: MaybeProp<TaffyStyle | undefined> | undefined;
}

export interface ChipProps {
  readonly label: MaybeProp<string>;
  readonly selected?: MaybeProp<boolean | undefined> | undefined;
  readonly disabled?: MaybeProp<boolean | undefined> | undefined;
  readonly icon?: MaybeProp<IconName | undefined> | undefined;
  readonly trailingIcon?: MaybeProp<IconName | undefined> | undefined;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly reduced: Accessor<boolean>;
  readonly onClick?: (() => void) | undefined;
  readonly pressInScroll?: boolean | undefined;
  readonly minHitHeight?: number | undefined;
  readonly style?: MaybeProp<TaffyStyle | undefined> | undefined;
}

const DOT_SIZE = 8;
const BADGE_MIN_HEIGHT = 20;
const OVERLAY_BG_HEX = '#0e0f12b8';
const OVERLAY_FG_HEX = '#ffffff';
const OVERLAY_RADIUS = 6;
const CHIP_VISUAL_HEIGHT = 32;
const CHIP_DEFAULT_MEASURED_WIDTH = 80;

function resolveBadgeColors(
  tone: BadgeTone,
  palette: ThemePalette,
): { readonly bg: Color4f; readonly fg: Color4f } {
  switch (tone) {
    case 'accent':
      return { bg: color4f(palette.cta), fg: color4f(palette.onCta) };
    case 'danger':
      return { bg: color4f(palette.danger), fg: color4f('#ffffff') };
    case 'overlay':
      return { bg: color4f(OVERLAY_BG_HEX), fg: color4f(OVERLAY_FG_HEX) };
    case 'neutral':
    default:
      return { bg: color4f(palette.soft), fg: color4f(palette.secondary) };
  }
}

export function Badge(scope: Scope, props: BadgeProps): LimChild {
  const t = taffy();
  const measured = signal<{ readonly width: number; readonly height: number } | null>(null);

  const isDot = computed<boolean>(() => resolveMaybeProp(props.dot) === true);
  const resolvedTone = computed<BadgeTone>(() => {
    const explicit = resolveMaybeProp(props.tone);
    if (explicit !== undefined) return explicit;
    return isDot() ? 'danger' : 'neutral';
  });

  const resolvedColors = computed(() => resolveBadgeColors(resolvedTone(), props.palette()));
  const fgColor = computed<Color4f>(() => resolvedColors().fg);

  const textStr = computed<string | null>(() => {
    if (isDot()) return null;
    const raw = resolveMaybeProp(props.text);
    if (raw === undefined) return null;
    const s = String(raw);
    return s.length > 0 ? s : null;
  });

  const style = (): TaffyStyleFull => {
    const st = t.Style.default();
    const extra = resolveMaybeProp(props.style);
    mergeTaffyStyle(st, extra);

    st.display = t.Display.Flex;
    if (extra?.flexDirection === undefined) {
      st.flexDirection = t.FlexDirection.Row;
    }
    if (extra?.alignItems === undefined) {
      st.alignItems = t.AlignItems.Center;
    }
    if (extra?.justifyContent === undefined) {
      st.justifyContent = t.JustifyContent.Center;
    }
    if (extra?.flexShrink === undefined) {
      st.flexShrink = 0;
    }

    if (isDot()) {
      if (extra?.size?.width === undefined) {
        st.size.width = t.Dimension.length(DOT_SIZE);
      }
      if (extra?.size?.height === undefined) {
        st.size.height = t.Dimension.length(DOT_SIZE);
      }
      return st;
    }

    if (extra?.minSize?.height === undefined) {
      st.minSize.height = t.Dimension.length(BADGE_MIN_HEIGHT);
    }
    if (extra?.minSize?.width === undefined) {
      st.minSize.width = t.Dimension.length(BADGE_MIN_HEIGHT);
    }
    if (extra?.gap?.width === undefined) {
      st.gap.width = t.LengthPercentage.length(3);
    }
    if (extra?.padding === undefined) {
      st.padding.left = t.LengthPercentage.length(6);
      st.padding.right = t.LengthPercentage.length(6);
      st.padding.top = t.LengthPercentage.length(2);
      st.padding.bottom = t.LengthPercentage.length(2);
    }
    return st;
  };

  const visual = (): VisualSpec => {
    const colors = resolvedColors();
    const dot = isDot();
    const tone = resolvedTone();

    let shape: NodeShape;
    if (dot) {
      shape = {
        kind: 'RRect',
        rect: { x: 0, y: 0, width: DOT_SIZE, height: DOT_SIZE },
        radius: DOT_SIZE * 0.5,
      };
    } else {
      const box = measured();
      const hasBounds = box !== null && box.width > 0 && box.height > 0;
      if (hasBounds) {
        const radius =
          tone === 'overlay'
            ? Math.min(OVERLAY_RADIUS, box.height * 0.5)
            : Math.min(box.width, box.height) * 0.5;
        shape = {
          kind: 'RRect',
          rect: { x: 0, y: 0, width: box.width, height: box.height },
          radius,
        };
      } else {
        shape = { kind: 'SelfBox' };
      }
    }

    return {
      shape,
      hit: HitMode.IgnoreSubtree,
      underlay: [
        {
          op: 'shape',
          paint: { color: colors.bg, antiAlias: true },
        },
      ],
    };
  };

  let unobserveBadge: (() => void) | undefined;
  const onMountNode = (handle: NodeHandle): void => {
    if (isDot()) return;
    unobserveBadge?.();
    unobserveBadge = observeNodeLayout(handle, (box) => {
      const prev = measured();
      if (
        prev === null ||
        Math.abs(prev.width - box.width) > 0.25 ||
        Math.abs(prev.height - box.height) > 0.25
      ) {
        measured(box);
      }
    });
  };

  return LimNode(
    {
      style,
      visual,
      onMountNode,
      onUnmountNode: () => {
        unobserveBadge?.();
        unobserveBadge = undefined;
        measured(null);
      },
    },
    Show({
      when: () => (isDot() ? null : (resolveMaybeProp(props.icon) ?? null)),
      children: (iconScope, name) =>
        Icon(iconScope, {
          name,
          size: fixed(12),
          color: fgColor,
        }),
    }),
    Show({
      when: textStr,
      children: (textScope, value) =>
        Text(textScope, {
          text: value,
          fontSize: fixed(TYPOGRAPHY.micro),
          fontWeight: fixed(600),
          lineHeight: fixed(14),
          color: fgColor,
          maxLines: fixed(1),
        }),
    }),
  );
}

export function Chip(scope: Scope, props: ChipProps): LimChild {
  const t = taffy();
  const minHitHeight = Math.max(0, props.minHitHeight ?? HIT_TARGET_MIN);
  const pillHeight =
    minHitHeight > 0 ? Math.min(CHIP_VISUAL_HEIGHT, minHitHeight) : CHIP_VISUAL_HEIGHT;
  const measuredPill = signal<{ readonly width: number; readonly height: number } | null>(null);

  const isSelected = computed<boolean>(() => resolveMaybeProp(props.selected) === true);
  const isDisabled = computed<boolean>(() => resolveMaybeProp(props.disabled) === true);

  const interactive = useInteractive(scope, props.interactions, {
    onClick: () => {
      if (!isDisabled()) {
        props.onClick?.();
      }
    },
    trackPress: true,
    trackHover: true,
    pressInScroll: props.pressInScroll,
    a11y: () => ({
      role: A11yRole.Button,
      label: resolveMaybeProp(props.label) ?? '',
      selected: isSelected(),
      toggled: isSelected(),
      disabled: isDisabled(),
    }),
  });

  const tactileWidth = computed<number>(() => measuredPill()?.width ?? CHIP_DEFAULT_MEASURED_WIDTH);
  const tactileHeight = computed<number>(() => measuredPill()?.height ?? pillHeight);

  const tactileScale = createTactileScale(scope, {
    width: tactileWidth,
    height: tactileHeight,
    pressed: () => !isDisabled() && interactive.pressed(),
    hovered: () => !isDisabled() && interactive.hovered(),
    reduced: props.reduced,
    pressScale: SCALE.press,
    hoverScale: SCALE.hover,
  });

  const fgColor = computed<Color4f>(() => {
    const p = props.palette();
    return color4f(isSelected() ? p.onCta : p.ink);
  });

  const outerStyle = (): TaffyStyleFull => {
    const st = t.Style.default();
    const extra = resolveMaybeProp(props.style);
    mergeTaffyStyle(st, extra);

    st.display = t.Display.Flex;
    if (extra?.alignItems === undefined) {
      st.alignItems = t.AlignItems.Center;
    }
    if (extra?.justifyContent === undefined) {
      st.justifyContent = t.JustifyContent.Center;
    }
    if (extra?.flexShrink === undefined) {
      st.flexShrink = 0;
    }
    if (extra?.minSize?.height === undefined && minHitHeight > 0) {
      st.minSize.height = t.Dimension.length(minHitHeight);
    }
    return st;
  };

  const outerVisual = (): VisualSpec => {
    const disabled = isDisabled();
    const pressed = !disabled && interactive.pressed();
    const spec: VisualSpec = {
      hit: HitMode.Auto,
    };
    if (disabled) {
      spec.layer = { opacity: 0.45 };
    } else if (pressed) {
      spec.layer = { opacity: 0.84 };
    }
    return spec;
  };

  const pillStyle = fixed<TaffyStyle>({
    display: t.Display.Flex,
    flexDirection: t.FlexDirection.Row,
    alignItems: t.AlignItems.Center,
    justifyContent: t.JustifyContent.Center,
    flexShrink: 0,
    gap: { width: t.LengthPercentage.length(5) },
    size: { height: t.Dimension.length(pillHeight) },
    padding: {
      left: t.LengthPercentage.length(12),
      right: t.LengthPercentage.length(12),
    },
  });

  const pillVisual = (): VisualSpec => {
    const p = props.palette();
    const selected = isSelected();
    const disabled = isDisabled();
    const hovered = !disabled && !props.reduced() && interactive.hovered();
    const box = measuredPill();
    const hasBounds = box !== null && box.width > 0 && box.height > 0;
    const radius = hasBounds ? Math.min(box.width, box.height) * 0.5 : pillHeight * 0.5;

    const shape: NodeShape = hasBounds
      ? {
          kind: 'RRect',
          rect: { x: 0, y: 0, width: box.width, height: box.height },
          radius,
        }
      : { kind: 'SelfBox' };

    const bgHex = selected ? p.cta : hovered ? p.hover : p.soft;
    const underlay: DrawOp[] = [
      {
        op: 'shape',
        paint: { color: color4f(bgHex), antiAlias: true },
      },
    ];

    if (!selected && hasBounds && box.width > 1 && box.height > 1) {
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

    return {
      shape,
      hit: HitMode.IgnoreSubtree,
      transform: tactileScale.handle,
      underlay,
    };
  };

  let unobservePill: (() => void) | undefined;
  const onMountPill = (handle: NodeHandle): void => {
    unobservePill?.();
    unobservePill = observeNodeLayout(handle, (box) => {
      const prev = measuredPill();
      if (
        prev === null ||
        Math.abs(prev.width - box.width) > 0.25 ||
        Math.abs(prev.height - box.height) > 0.25
      ) {
        measuredPill(box);
      }
    });
  };

  return LimNode(
    {
      style: outerStyle,
      visual: outerVisual,
      attach: interactive.attach,
    },
    LimNode(
      {
        style: pillStyle,
        visual: pillVisual,
        onMountNode: onMountPill,
        onUnmountNode: () => {
          unobservePill?.();
          unobservePill = undefined;
          measuredPill(null);
        },
      },
      Show({
        when: () => resolveMaybeProp(props.icon) ?? null,
        children: (iconScope, name) =>
          Icon(iconScope, {
            name,
            size: fixed(15),
            color: fgColor,
          }),
      }),
      Text(scope, {
        text: props.label,
        fontSize: fixed(TYPOGRAPHY.caption),
        fontWeight: fixed(500),
        color: fgColor,
        maxLines: fixed(1),
      }),
      Show({
        when: () => resolveMaybeProp(props.trailingIcon) ?? null,
        children: (iconScope, name) =>
          Icon(iconScope, {
            name,
            size: fixed(14),
            color: fgColor,
          }),
      }),
    ),
  );
}
