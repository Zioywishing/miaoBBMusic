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
import { HIT_TARGET_MIN, TYPOGRAPHY, color4f, type ThemePalette } from '../theme/tokens';
import { mergeTaffyStyle, resolveMaybeProp, type MaybeProp } from './Flex';
import { Icon } from './Icon';
import type { IconName } from './icons/lucide';
import { Text } from './Text';

export type ButtonVariant = 'primary' | 'secondary' | 'ghost';

export interface ButtonProps {
  readonly variant: ButtonVariant;
  readonly label?: MaybeProp<string | undefined> | undefined;
  readonly icon?: MaybeProp<IconName | undefined> | undefined;
  readonly trailingIcon?: MaybeProp<IconName | undefined> | undefined;
  readonly minHitHeight?: number | undefined;
  readonly disabled?: MaybeProp<boolean | undefined> | undefined;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly reduced: Accessor<boolean>;
  readonly onClick: () => void;
  readonly pressInScroll?: boolean | undefined;
  readonly style?: MaybeProp<TaffyStyle | undefined> | undefined;
  readonly fontSize?: MaybeProp<number | undefined> | undefined;
  readonly fontWeight?: MaybeProp<number | undefined> | undefined;
  readonly iconSize?: MaybeProp<number | undefined> | undefined;
  readonly color?: MaybeProp<string | undefined> | undefined;
  readonly radius?: number | undefined;
  readonly a11yLabel?: MaybeProp<string | undefined> | undefined;
}

export function Button(scope: Scope, props: ButtonProps): LimChild {
  const t = taffy();
  const minHitHeight = Math.max(0, props.minHitHeight ?? HIT_TARGET_MIN);
  const measured = signal<{ readonly width: number; readonly height: number } | null>(null);

  const isDisabled = (): boolean => resolveMaybeProp(props.disabled) ?? false;

  const interactive = useInteractive(scope, props.interactions, {
    onClick: () => {
      if (!isDisabled()) {
        props.onClick();
      }
    },
    trackPress: true,
    trackHover: true,
    pressInScroll: props.pressInScroll,
    a11y: () => {
      const a11yLabel = resolveMaybeProp(props.a11yLabel) ?? resolveMaybeProp(props.label);
      return {
        role: A11yRole.Button,
        ...(a11yLabel !== undefined && a11yLabel.length > 0 ? { label: a11yLabel } : {}),
        disabled: isDisabled(),
      };
    },
  });

  const resolvedFontSize = computed<number>(
    () => resolveMaybeProp(props.fontSize) ?? TYPOGRAPHY.label,
  );
  const resolvedFontWeight = computed<number>(() => {
    const explicit = resolveMaybeProp(props.fontWeight);
    if (explicit !== undefined) return explicit;
    if (props.variant === 'primary') return 700;
    if (props.variant === 'secondary') return 500;
    return 400;
  });
  const resolvedIconSize = computed<number>(() => {
    const explicit = resolveMaybeProp(props.iconSize);
    if (explicit !== undefined) return explicit;
    return props.variant === 'ghost' ? 16 : 18;
  });

  const foregroundColor = computed<Color4f>(() => {
    const customHex = resolveMaybeProp(props.color);
    if (customHex !== undefined) return color4f(customHex);
    const palette = props.palette();
    if (props.variant === 'primary') return color4f(palette.onCta);
    return color4f(palette.ink);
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
    if (extra?.minSize?.height === undefined && minHitHeight > 0) {
      st.minSize.height = t.Dimension.length(minHitHeight);
    }
    if (extra?.gap?.width === undefined) {
      st.gap.width = t.LengthPercentage.length(props.variant === 'ghost' ? 2 : 6);
    }
    if (extra?.padding === undefined && props.variant !== 'ghost') {
      st.padding.left = t.LengthPercentage.length(16);
      st.padding.right = t.LengthPercentage.length(16);
      st.padding.top = t.LengthPercentage.length(8);
      st.padding.bottom = t.LengthPercentage.length(8);
    }
    return st;
  };

  const visual = (): VisualSpec => {
    const palette = props.palette();
    const disabled = isDisabled();
    const pressed = !disabled && interactive.pressed();
    const hovered = !disabled && !props.reduced() && interactive.hovered();

    const box = measured();
    const hasBounds = box !== null && box.width > 0 && box.height > 0;
    const radius =
      props.radius ?? (hasBounds ? Math.min(box.width, box.height) * 0.5 : minHitHeight * 0.5);

    const shape: NodeShape =
      props.variant !== 'ghost' && hasBounds && radius > 0
        ? {
            kind: 'RRect',
            rect: { x: 0, y: 0, width: box.width, height: box.height },
            radius,
          }
        : { kind: 'SelfBox' };

    const underlay: DrawOp[] = [];
    if (props.variant === 'primary') {
      underlay.push({
        op: 'shape',
        paint: { color: color4f(palette.cta), antiAlias: true },
      });
    } else if (props.variant === 'secondary') {
      underlay.push({
        op: 'shape',
        paint: { color: color4f(hovered ? palette.hover : palette.soft), antiAlias: true },
      });
    }

    const spec: VisualSpec = {
      shape,
      hit: HitMode.Auto,
      ...(underlay.length > 0 ? { underlay } : {}),
    };

    if (disabled) {
      spec.layer = { opacity: 0.45 };
    } else if (pressed) {
      spec.layer = { opacity: props.variant === 'ghost' ? 0.68 : 0.86 };
    }

    return spec;
  };

  let unobserveLayout: (() => void) | undefined;
  const onMountNode = (handle: NodeHandle): void => {
    if (props.variant === 'ghost') return;
    unobserveLayout?.();
    unobserveLayout = observeNodeLayout(handle, (box) => {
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
      attach: interactive.attach,
      onMountNode,
      onUnmountNode: () => {
        unobserveLayout?.();
        unobserveLayout = undefined;
        measured(null);
      },
    },
    Show({
      when: () => resolveMaybeProp(props.icon) ?? null,
      children: (childScope, name) =>
        Icon(childScope, {
          name,
          size: resolvedIconSize,
          color: foregroundColor,
        }),
    }),
    Show({
      when: () => {
        const text = resolveMaybeProp(props.label);
        return text !== undefined && text.length > 0 ? text : null;
      },
      children: (childScope, text) =>
        Text(childScope, {
          text,
          fontSize: resolvedFontSize,
          fontWeight: resolvedFontWeight,
          color: foregroundColor,
          maxLines: fixed(1),
        }),
    }),
    Show({
      when: () => resolveMaybeProp(props.trailingIcon) ?? null,
      children: (childScope, name) =>
        Icon(childScope, {
          name,
          size: resolvedIconSize,
          color: foregroundColor,
        }),
    }),
  );
}
