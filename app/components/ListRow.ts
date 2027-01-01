import {
  LimNode,
  Show,
  fixed,
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import { HitMode, taffy, type TaffyStyle, type VisualSpec } from '@lim/ui-core';
import { A11yRole, useInteractive, type InteractionRegistry } from '@lim/signals-widgets';
import { TYPOGRAPHY, color4f, type ThemePalette } from '../theme/tokens';
import { Row, resolveMaybeProp, type MaybeProp } from './Flex';
import { Icon } from './Icon';
import type { IconName } from './icons/lucide';
import { Text } from './Text';

export interface ListRowProps {
  readonly icon?: MaybeProp<IconName | undefined> | undefined;
  readonly label: MaybeProp<string>;
  readonly value?: MaybeProp<string | undefined> | undefined;
  readonly trailingIcon?: MaybeProp<IconName | null | undefined> | undefined;
  readonly height?: number | undefined;
  readonly showDivider?: MaybeProp<boolean | undefined> | undefined;
  readonly dividerInset?: number | undefined;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly reduced?: Accessor<boolean> | undefined;
  readonly onClick: () => void;
  readonly pressInScroll?: boolean | undefined;
  readonly style?: MaybeProp<TaffyStyle | undefined> | undefined;
}

const DEFAULT_ROW_HEIGHT = 60;
const DEFAULT_DIVIDER_INSET = 54;

export function ListRow(scope: Scope, props: ListRowProps): LimChild {
  const t = taffy();
  const rowHeight = props.height ?? DEFAULT_ROW_HEIGHT;
  const dividerInset = props.dividerInset ?? DEFAULT_DIVIDER_INSET;

  const interactive = useInteractive(scope, props.interactions, {
    onClick: () => props.onClick(),
    trackPress: true,
    trackHover: true,
    pressInScroll: props.pressInScroll ?? true,
    a11y: () => {
      const label = resolveMaybeProp(props.label) ?? '';
      const value = resolveMaybeProp(props.value);
      return {
        role: A11yRole.Button,
        label,
        ...(value !== undefined && value.length > 0 ? { value } : {}),
      };
    },
  });

  const rowVisual = (): VisualSpec => {
    const pressed = interactive.pressed();
    const spec: VisualSpec = {
      hit: HitMode.Auto,
    };
    if (pressed) {
      spec.layer = { opacity: 0.72 };
    }
    return spec;
  };

  return Row(
    scope,
    {
      width: '100%',
      height: rowHeight,
      align: 'center',
      padding: { left: 18, right: 18 },
      shrink: 0,
      ...(props.style !== undefined ? { style: props.style } : {}),
      visual: rowVisual,
      attach: interactive.attach,
    },
    Show({
      when: () => resolveMaybeProp(props.icon) ?? null,
      children: (childScope, name) =>
        Icon(childScope, {
          name,
          size: fixed(22),
          color: () => color4f(props.palette().ink),
          style: fixed({
            margin: { right: t.LengthPercentageAuto.length(14) },
          }),
        }),
    }),
    Text(scope, {
      text: props.label,
      fontSize: fixed(TYPOGRAPHY.body),
      fontWeight: fixed(400),
      color: () => color4f(props.palette().ink),
      maxLines: fixed(1),
      style: fixed({
        flexGrow: 1,
        flexShrink: 1,
        minSize: { width: t.Dimension.length(0) },
      }),
    }),
    Show({
      when: () => {
        const val = resolveMaybeProp(props.value);
        return val !== undefined && val.length > 0 ? val : null;
      },
      children: (childScope, val) =>
        Text(childScope, {
          text: val,
          fontSize: fixed(TYPOGRAPHY.label),
          fontWeight: fixed(400),
          color: () => color4f(props.palette().muted),
          maxLines: fixed(1),
          style: fixed({
            flexShrink: 0,
            margin: { left: t.LengthPercentageAuto.length(8) },
          }),
        }),
    }),
    Show({
      when: () => {
        const trailing = resolveMaybeProp(props.trailingIcon);
        if (trailing === null) return null;
        return trailing ?? 'chevron';
      },
      children: (childScope, name) =>
        Icon(childScope, {
          name,
          size: fixed(18),
          color: () => color4f(props.palette().muted),
          style: fixed({
            margin: { left: t.LengthPercentageAuto.length(8) },
          }),
        }),
    }),
    Show({
      when: () => (resolveMaybeProp(props.showDivider) === true ? true : false),
      children: () =>
        LimNode({
          style: fixed({
            position: t.Position.Absolute,
            inset: {
              left: t.LengthPercentageAuto.length(dividerInset),
              right: t.LengthPercentageAuto.length(16),
              bottom: t.LengthPercentageAuto.length(0),
            },
            size: { height: t.Dimension.length(1) },
          }),
          visual: () => ({
            hit: HitMode.IgnoreSubtree,
            content: [
              {
                op: 'shape',
                paint: { color: color4f(props.palette().line) },
              },
            ],
          }),
        }),
    }),
  );
}
