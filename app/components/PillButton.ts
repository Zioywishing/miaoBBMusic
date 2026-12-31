/**
 * Pure capsule pill button / selector trigger primitive (`PillButton`).
 *
 * Uses LIM native `NodeShape::SelfRRect` (`radius: 9999`) exclusively (zero
 * `observeNodeLayout`), supports 5 variants (`outlined`, `soft`, `filled`, `danger`, `ghost`),
 * optional leading/trailing icons, separate hit height vs visual pill height, a11y semantics,
 * `reducedMotion`, and viewport anchor measurement (`onTrigger`) via `measureAnchorBox`.
 *
 * Strictly zero store/feature/layout/page/router imports.
 */

import { HitMode, taffy } from '@lim/ui-core';
import type {
  Color4f,
  DrawOp,
  NodeHandle,
  TaffyStyle,
  TaffyStyleFull,
  VisualSpec,
} from '@lim/ui-core';
import {
  LimNode,
  Show,
  computed,
  fixed,
  readProp,
  readPropOr,
  type Accessor,
  type LimChild,
  type Prop,
  type Scope,
} from '@lim/signals-runtime';
import { A11yRole, useInteractive, type InteractionRegistry } from '@lim/signals-widgets';
import { measureAnchorBox } from '../native/measureAnchor';
import { RADIUS, TYPOGRAPHY, color4f, type ThemePalette } from '../theme/tokens';
import { sanitizeNonNegative } from '../utils/collections';
import { mergeTaffyStyle } from './Flex';
import { Icon } from './Icon';
import type { IconName } from './icons/lucide';
import { Text } from './Text';

export type PillButtonVariant = 'outlined' | 'soft' | 'filled' | 'danger' | 'ghost';

export interface PillButtonProps {
  readonly label: Prop<string>;
  readonly leadingIcon?: Prop<IconName | null | undefined> | undefined;
  readonly trailingIcon?: Prop<IconName | null | undefined> | undefined;
  readonly variant?: Prop<PillButtonVariant | undefined> | undefined;
  readonly active?: Prop<boolean | undefined> | undefined;
  readonly disabled?: Prop<boolean | undefined> | undefined;
  readonly height?: Prop<number | undefined> | undefined;
  readonly hitHeight?: Prop<number | undefined> | undefined;
  readonly minWidth?: Prop<number | undefined> | undefined;
  readonly maxWidth?: Prop<number | undefined> | undefined;
  readonly paddingX?: Prop<number | undefined> | undefined;
  readonly fontSize?: Prop<number | undefined> | undefined;
  readonly fontWeight?: Prop<number | undefined> | undefined;
  readonly palette: Prop<ThemePalette>;
  readonly reduced: Accessor<boolean>;
  readonly interactions: InteractionRegistry;
  readonly a11yLabel?: Prop<string | undefined> | undefined;
  readonly pressInScroll?: boolean | undefined;
  readonly style?: Prop<TaffyStyle | undefined> | undefined;
  readonly onClick?: (() => void) | undefined;
  readonly onTrigger?: ((anchor: readonly [number, number, number, number]) => void) | undefined;
}

const DEFAULT_HEIGHT = 36;
const DEFAULT_PADDING_X = 14;
const DEFAULT_GAP = 6;
const DANGER_BG_ALPHA_LIGHT = 23 / 255;
const DANGER_BG_ALPHA_DARK = 33 / 255;
const DANGER_HOVER_ALPHA_LIGHT = 36 / 255;
const DANGER_HOVER_ALPHA_DARK = 48 / 255;

export function PillButton(scope: Scope, props: PillButtonProps): LimChild {
  const t = taffy();

  const resolvedVariant = computed<PillButtonVariant>(() => readPropOr(props.variant, 'soft'));
  const isActive = computed<boolean>(() => readPropOr(props.active, false));
  const isDisabled = computed<boolean>(() => readPropOr(props.disabled, false));
  const resolvedHeight = computed<number>(() =>
    Math.max(1, sanitizeNonNegative(readPropOr(props.height, DEFAULT_HEIGHT), DEFAULT_HEIGHT)),
  );
  const resolvedHitHeight = computed<number>(() => {
    const explicit = readProp(props.hitHeight);
    const h = resolvedHeight();
    if (explicit !== undefined && Number.isFinite(explicit) && explicit > 0) {
      return Math.max(h, explicit);
    }
    return h;
  });
  const resolvedPaddingX = computed<number>(() =>
    sanitizeNonNegative(readPropOr(props.paddingX, DEFAULT_PADDING_X), DEFAULT_PADDING_X),
  );
  const resolvedFontSize = computed<number>(() =>
    Math.max(
      1,
      sanitizeNonNegative(readPropOr(props.fontSize, TYPOGRAPHY.caption), TYPOGRAPHY.caption),
    ),
  );
  const resolvedFontWeight = computed<number>(() => {
    const explicit = readProp(props.fontWeight);
    if (explicit !== undefined && Number.isFinite(explicit)) {
      return explicit;
    }
    return resolvedVariant() === 'filled' || isActive() ? 550 : 500;
  });
  const resolvedIconSize = computed<number>(() => Math.max(12, Math.round(resolvedFontSize() + 1)));
  const resolvedMinWidth = computed<number | undefined>(() => {
    const raw = readProp(props.minWidth);
    return raw !== undefined && Number.isFinite(raw) && raw > 0 ? raw : undefined;
  });
  const resolvedMaxWidth = computed<number | undefined>(() => {
    const raw = readProp(props.maxWidth);
    return raw !== undefined && Number.isFinite(raw) && raw > 0 ? raw : undefined;
  });

  let outerHandle: NodeHandle | null = null;

  const interactive = useInteractive(scope, props.interactions, {
    onClick: (handle, pointer) => {
      if (isDisabled()) return;
      props.onClick?.();
      if (props.onTrigger !== undefined) {
        props.onTrigger(
          measureAnchorBox(handle ?? outerHandle, pointer, {
            fallbackWidth: resolvedMinWidth() ?? 120,
            fallbackHeight: resolvedHeight(),
          }),
        );
      }
    },
    trackPress: true,
    trackHover: true,
    pressInScroll: props.pressInScroll ?? true,
    a11y: () => {
      const a11yLabel = readProp(props.a11yLabel) ?? readProp(props.label);
      return {
        role: A11yRole.Button,
        label: a11yLabel,
        disabled: isDisabled(),
        ...(props.active !== undefined ? { selected: isActive(), toggled: isActive() } : {}),
      };
    },
  });

  const fgColor = computed<Color4f>(() => {
    const p = readProp(props.palette);
    const variant = resolvedVariant();
    const active = isActive();

    switch (variant) {
      case 'filled':
        return color4f(p.onCta);
      case 'danger':
        return color4f(p.danger);
      case 'outlined':
      case 'soft':
        return color4f(active ? p.onCta : p.ink);
      case 'ghost':
      default:
        return color4f(active ? p.ink : p.secondary);
    }
  });

  const outerStyle = (): TaffyStyleFull => {
    const st = t.Style.default();
    const extra = readProp(props.style);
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
    if (extra?.minSize?.height === undefined) {
      st.minSize.height = t.Dimension.length(resolvedHitHeight());
    }
    const minW = resolvedMinWidth();
    if (minW !== undefined && extra?.minSize?.width === undefined) {
      st.minSize.width = t.Dimension.length(minW);
    }
    const maxW = resolvedMaxWidth();
    if (maxW !== undefined && extra?.maxSize?.width === undefined) {
      st.maxSize.width = t.Dimension.length(maxW);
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
      spec.layer = { opacity: 0.78 };
    }
    return spec;
  };

  const pillStyle = computed<TaffyStyle>(() => {
    const h = resolvedHeight();
    const padX = resolvedPaddingX();
    const minW = resolvedMinWidth();
    const maxW = resolvedMaxWidth();
    return {
      display: t.Display.Flex,
      flexDirection: t.FlexDirection.Row,
      alignItems: t.AlignItems.Center,
      justifyContent: t.JustifyContent.Center,
      flexShrink: 1,
      gap: { width: t.LengthPercentage.length(DEFAULT_GAP) },
      size: { height: t.Dimension.length(h) },
      ...(minW !== undefined ? { minSize: { width: t.Dimension.length(minW) } } : {}),
      ...(maxW !== undefined ? { maxSize: { width: t.Dimension.length(maxW) } } : {}),
      padding: {
        left: t.LengthPercentage.length(padX),
        right: t.LengthPercentage.length(padX),
      },
    };
  });

  const pillVisual = (): VisualSpec => {
    const p = readProp(props.palette);
    const variant = resolvedVariant();
    const active = isActive();
    const disabled = isDisabled();
    const hovered = !disabled && !props.reduced() && interactive.hovered();
    const underlay: DrawOp[] = [];

    switch (variant) {
      case 'filled': {
        const bgHex = hovered ? (p.dark ? '#dcdfe4' : '#2a2d35') : p.cta;
        underlay.push({ op: 'shape', paint: { color: color4f(bgHex), antiAlias: true } });
        break;
      }
      case 'outlined': {
        if (active) {
          underlay.push({ op: 'shape', paint: { color: color4f(p.cta), antiAlias: true } });
        } else {
          if (hovered) {
            underlay.push({ op: 'shape', paint: { color: color4f(p.soft), antiAlias: true } });
          }
          underlay.push({
            op: 'shape',
            geometry: { kind: 'SelfRRect', radius: RADIUS.pill, inset: 0.5 },
            paint: {
              style: 'Stroke',
              strokeWidth: 1,
              color: color4f(p.strong),
              antiAlias: true,
            },
          });
        }
        break;
      }
      case 'danger': {
        const alpha =
          hovered || active
            ? p.dark
              ? DANGER_HOVER_ALPHA_DARK
              : DANGER_HOVER_ALPHA_LIGHT
            : p.dark
              ? DANGER_BG_ALPHA_DARK
              : DANGER_BG_ALPHA_LIGHT;
        underlay.push({
          op: 'shape',
          paint: { color: color4f(p.danger, alpha), antiAlias: true },
        });
        if (active) {
          underlay.push({
            op: 'shape',
            geometry: { kind: 'SelfRRect', radius: RADIUS.pill, inset: 0.5 },
            paint: {
              style: 'Stroke',
              strokeWidth: 1,
              color: color4f(p.danger, 96 / 255),
              antiAlias: true,
            },
          });
        }
        break;
      }
      case 'ghost': {
        if (hovered) {
          underlay.push({ op: 'shape', paint: { color: color4f(p.hover), antiAlias: true } });
        } else if (active) {
          underlay.push({ op: 'shape', paint: { color: color4f(p.soft), antiAlias: true } });
        }
        break;
      }
      case 'soft':
      default: {
        if (active) {
          underlay.push({ op: 'shape', paint: { color: color4f(p.cta), antiAlias: true } });
        } else {
          underlay.push({
            op: 'shape',
            paint: { color: color4f(hovered ? p.hover : p.soft), antiAlias: true },
          });
          underlay.push({
            op: 'shape',
            geometry: { kind: 'SelfRRect', radius: RADIUS.pill, inset: 0.5 },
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
    }

    return {
      shape: { kind: 'SelfRRect', radius: RADIUS.pill },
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
        style: pillStyle,
        visual: pillVisual,
      },
      Show({
        when: () => readProp(props.leadingIcon) ?? null,
        children: (iconScope, name) =>
          Icon(iconScope, {
            name,
            size: resolvedIconSize,
            color: fgColor,
          }),
      }),
      Text(scope, {
        text: props.label,
        fontSize: resolvedFontSize,
        fontWeight: resolvedFontWeight,
        color: fgColor,
        maxLines: fixed(1),
        ...(props.maxWidth !== undefined
          ? {
              ellipsis: () => resolvedMaxWidth() !== undefined,
              style: fixed({ flexShrink: 1, minSize: { width: t.Dimension.length(0) } }),
            }
          : {}),
      }),
      Show({
        when: () => readProp(props.trailingIcon) ?? null,
        children: (iconScope, name) =>
          Icon(iconScope, {
            name,
            size: resolvedIconSize,
            color: fgColor,
          }),
      }),
    ),
  );
}
