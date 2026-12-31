/**
 * Pure circular / rounded-square icon action button (`IconActionButton`).
 *
 * Uses LIM native `NodeShape::SelfRRect` exclusively (zero `observeNodeLayout`),
 * supports distinct hit-target (`size`, default 44dp) vs visual surface (`visualSize`),
 * 5 visual tones (`ghost`, `soft`, `surface`, `overlay`, `danger`), a11y semantics,
 * `reducedMotion`, and viewport anchor measurement (`onTrigger`) via `measureAnchorBox`.
 *
 * Strictly zero store/feature/layout/page/router imports.
 */

import { HitMode, taffy } from '@lim/ui-core';
import type {
  Color4f,
  Dim,
  DrawOp,
  NodeHandle,
  NodeShape,
  TaffyStyle,
  TaffyStyleFull,
  VisualSpec,
} from '@lim/ui-core';
import {
  LimNode,
  computed,
  readProp,
  readPropOr,
  type Accessor,
  type LimChild,
  type Prop,
  type Scope,
} from '@lim/signals-runtime';
import { A11yRole, useInteractive, type InteractionRegistry } from '@lim/signals-widgets';
import { measureAnchorBox } from '../native/measureAnchor';
import { HIT_TARGET_MIN, color4f, type ThemePalette } from '../theme/tokens';
import { sanitizeNonNegative } from '../utils/collections';
import { mergeTaffyStyle } from './Flex';
import { Icon } from './Icon';
import type { IconName } from './icons/lucide';

export type IconActionButtonTone = 'ghost' | 'soft' | 'surface' | 'overlay' | 'danger';

export interface IconActionButtonProps {
  readonly icon: Prop<IconName>;
  readonly size?: Prop<number | undefined> | undefined;
  readonly visualSize?: Prop<number | undefined> | undefined;
  readonly iconSize?: Prop<number | undefined> | undefined;
  readonly radius?: Prop<number | undefined> | undefined;
  readonly tone?: Prop<IconActionButtonTone | undefined> | undefined;
  readonly active?: Prop<boolean | undefined> | undefined;
  readonly disabled?: Prop<boolean | undefined> | undefined;
  readonly label: Prop<string>;
  readonly palette: Prop<ThemePalette>;
  readonly reduced: Accessor<boolean>;
  readonly interactions: InteractionRegistry;
  readonly pressInScroll?: boolean | undefined;
  readonly style?: Prop<TaffyStyle | undefined> | undefined;
  readonly onClick?: (() => void) | undefined;
  readonly onTrigger?: ((anchor: readonly [number, number, number, number]) => void) | undefined;
}

const DEFAULT_ICON_SIZE = 18;
const OVERLAY_HEX = '#0e0f12';
const OVERLAY_FG = color4f('#ffffff');

function clampMinDimLength(dim: Dim | undefined, min: number, fallback: number): Dim {
  const t = taffy();
  if (dim === undefined) return t.Dimension.length(fallback);
  const raw = dim as unknown as {
    readonly kind?: unknown;
    readonly tag?: unknown;
    readonly value?: unknown;
  };
  const kind = raw.kind ?? raw.tag;
  if (kind === 'length' && typeof raw.value === 'number' && Number.isFinite(raw.value)) {
    return raw.value < min ? t.Dimension.length(min) : dim;
  }
  return dim;
}

export function IconActionButton(scope: Scope, props: IconActionButtonProps): LimChild {
  const t = taffy();

  const rawRequestedSize = computed<number>(() => {
    const raw = readProp(props.size);
    return raw !== undefined && Number.isFinite(raw) && raw > 0 ? raw : HIT_TARGET_MIN;
  });
  const resolvedSize = computed<number>(() =>
    Math.max(
      HIT_TARGET_MIN,
      sanitizeNonNegative(readPropOr(props.size, HIT_TARGET_MIN), HIT_TARGET_MIN),
    ),
  );
  const resolvedVisualSize = computed<number>(() => {
    const explicit = readProp(props.visualSize);
    if (explicit !== undefined && Number.isFinite(explicit) && explicit > 0) {
      return explicit;
    }
    return rawRequestedSize();
  });
  const resolvedIconSize = computed<number>(() =>
    Math.max(
      1,
      sanitizeNonNegative(readPropOr(props.iconSize, DEFAULT_ICON_SIZE), DEFAULT_ICON_SIZE),
    ),
  );
  const resolvedRadius = computed<number>(() => {
    const explicit = readProp(props.radius);
    if (explicit !== undefined && Number.isFinite(explicit) && explicit >= 0) {
      return explicit;
    }
    return resolvedVisualSize() * 0.5;
  });
  const resolvedTone = computed<IconActionButtonTone>(() => readPropOr(props.tone, 'ghost'));
  const isActive = computed<boolean>(() => readPropOr(props.active, false));
  const isDisabled = computed<boolean>(() => readPropOr(props.disabled, false));

  let outerHandle: NodeHandle | null = null;

  const interactive = useInteractive(scope, props.interactions, {
    onClick: (handle, pointer) => {
      if (isDisabled()) return;
      props.onClick?.();
      if (props.onTrigger !== undefined) {
        const sz = resolvedSize();
        props.onTrigger(
          measureAnchorBox(handle ?? outerHandle, pointer, {
            fallbackWidth: sz,
            fallbackHeight: sz,
          }),
        );
      }
    },
    trackPress: true,
    trackHover: true,
    pressInScroll: props.pressInScroll ?? true,
    a11y: () => ({
      role: A11yRole.Button,
      label: readProp(props.label),
      disabled: isDisabled(),
      ...(props.active !== undefined ? { selected: isActive(), toggled: isActive() } : {}),
    }),
  });

  const iconColor = computed<Color4f>(() => {
    const p = readProp(props.palette);
    const tone = resolvedTone();
    const active = isActive();
    const hovered = !isDisabled() && !props.reduced() && interactive.hovered();

    switch (tone) {
      case 'overlay':
        return OVERLAY_FG;
      case 'danger':
        return color4f(p.danger);
      case 'soft':
      case 'surface':
        return color4f(active ? p.onCta : p.ink);
      case 'ghost':
      default:
        return color4f(active || hovered ? p.ink : p.secondary);
    }
  });

  const outerStyle = (): TaffyStyleFull => {
    const st = t.Style.default();
    const extra = readProp(props.style);
    mergeTaffyStyle(st, extra);

    const sz = resolvedSize();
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
    st.size.width = clampMinDimLength(extra?.size?.width, HIT_TARGET_MIN, sz);
    st.size.height = clampMinDimLength(extra?.size?.height, HIT_TARGET_MIN, sz);
    st.minSize.width = clampMinDimLength(extra?.minSize?.width, HIT_TARGET_MIN, HIT_TARGET_MIN);
    st.minSize.height = clampMinDimLength(extra?.minSize?.height, HIT_TARGET_MIN, HIT_TARGET_MIN);
    return st;
  };

  const outerVisual = (): VisualSpec => {
    const disabled = isDisabled();
    const pressed = !disabled && interactive.pressed();
    const spec: VisualSpec = {
      hit: HitMode.Auto,
    };
    if (disabled) {
      spec.layer = { opacity: 0.42 };
    } else if (pressed) {
      spec.layer = { opacity: 0.72 };
    }
    return spec;
  };

  const surfaceStyle = computed<TaffyStyle>(() => {
    const vs = resolvedVisualSize();
    return {
      display: t.Display.Flex,
      flexDirection: t.FlexDirection.Row,
      alignItems: t.AlignItems.Center,
      justifyContent: t.JustifyContent.Center,
      flexShrink: 0,
      size: {
        width: t.Dimension.length(vs),
        height: t.Dimension.length(vs),
      },
    };
  });

  const surfaceVisual = (): VisualSpec => {
    const p = readProp(props.palette);
    const tone = resolvedTone();
    const active = isActive();
    const disabled = isDisabled();
    const hovered = !disabled && !props.reduced() && interactive.hovered();
    const radius = resolvedRadius();

    const shape: NodeShape = radius > 0 ? { kind: 'SelfRRect', radius } : { kind: 'SelfBox' };
    const underlay: DrawOp[] = [];

    switch (tone) {
      case 'soft': {
        const bgHex = active ? p.cta : hovered ? p.hover : p.soft;
        underlay.push({ op: 'shape', paint: { color: color4f(bgHex), antiAlias: true } });
        if (!active) {
          underlay.push({
            op: 'shape',
            geometry: { kind: 'SelfRRect', radius, inset: 0.5 },
            paint: {
              style: 'Stroke',
              strokeWidth: 1,
              color: color4f(p.line),
              antiAlias: true,
            },
          });
        }
        break;
      }
      case 'surface': {
        const bgHex = active ? p.cta : hovered ? p.hover : p.surface;
        underlay.push({ op: 'shape', paint: { color: color4f(bgHex), antiAlias: true } });
        if (!active) {
          underlay.push({
            op: 'shape',
            geometry: { kind: 'SelfRRect', radius, inset: 0.5 },
            paint: {
              style: 'Stroke',
              strokeWidth: 1,
              color: color4f(hovered ? p.strong : p.line),
              antiAlias: true,
            },
          });
        }
        break;
      }
      case 'overlay': {
        const alpha = active ? 216 / 255 : hovered ? 184 / 255 : 156 / 255;
        underlay.push({
          op: 'shape',
          paint: { color: color4f(OVERLAY_HEX, alpha), antiAlias: true },
        });
        break;
      }
      case 'danger': {
        const alpha = active
          ? p.dark
            ? 48 / 255
            : 36 / 255
          : hovered
            ? p.dark
              ? 38 / 255
              : 28 / 255
            : p.dark
              ? 28 / 255
              : 20 / 255;
        underlay.push({
          op: 'shape',
          paint: { color: color4f(p.danger, alpha), antiAlias: true },
        });
        break;
      }
      case 'ghost':
      default: {
        if (hovered) {
          underlay.push({ op: 'shape', paint: { color: color4f(p.hover), antiAlias: true } });
        } else if (active) {
          underlay.push({ op: 'shape', paint: { color: color4f(p.soft), antiAlias: true } });
        }
        break;
      }
    }

    return {
      shape,
      hit: HitMode.IgnoreSubtree,
      ...(underlay.length > 0 ? { underlay } : {}),
    };
  };

  return LimNode(
    {
      style: outerStyle,
      visual: outerVisual,
      attach: interactive.attach,
      onMountNode: (h) => {
        outerHandle = h;
      },
      onUnmountNode: () => {
        outerHandle = null;
      },
    },
    LimNode(
      {
        style: surfaceStyle,
        visual: surfaceVisual,
      },
      Icon(scope, {
        name: props.icon,
        size: resolvedIconSize,
        color: iconColor,
      }),
    ),
  );
}
