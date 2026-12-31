/**
 * Centered empty/error/guest placeholder state primitive (`EmptyState`).
 *
 * Displays an optional soft circular icon medallion, title heading, description text,
 * and optional primary + secondary action buttons.
 */

import {
  LimNode,
  Show,
  fixed,
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import { HitMode, taffy, type TaffyStyle, type VisualSpec } from '@lim/ui-core';
import { A11yRole, type InteractionRegistry } from '@lim/signals-widgets';
import { TYPOGRAPHY, color4f, type ThemePalette } from '../theme/tokens';
import { Button } from './Button';
import { Column, Row, resolveMaybeProp, type MaybeProp } from './Flex';
import { Icon } from './Icon';
import type { IconName } from './icons/lucide';
import { Text } from './Text';

export interface EmptyStateProps {
  readonly icon?: MaybeProp<IconName | undefined> | undefined;
  readonly title: MaybeProp<string>;
  readonly description?: MaybeProp<string | undefined> | undefined;
  readonly actionLabel?: MaybeProp<string | undefined> | undefined;
  readonly onAction?: (() => void) | undefined;
  readonly secondaryActionLabel?: MaybeProp<string | undefined> | undefined;
  readonly onSecondaryAction?: (() => void) | undefined;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly reduced: Accessor<boolean>;
  readonly style?: MaybeProp<TaffyStyle | undefined> | undefined;
}

const MEDALLION_SIZE = 56;
const MEDALLION_RADIUS = 28;
const MEDALLION_ICON_SIZE = 26;
const DESCRIPTION_MAX_WIDTH = 320;

export function EmptyState(scope: Scope, props: EmptyStateProps): LimChild {
  const t = taffy();

  const hasPrimaryAction = (): boolean => {
    if (props.onAction === undefined) return false;
    const label = resolveMaybeProp(props.actionLabel);
    return label !== undefined && label.length > 0;
  };

  const hasSecondaryAction = (): boolean => {
    if (props.onSecondaryAction === undefined) return false;
    const label = resolveMaybeProp(props.secondaryActionLabel);
    return label !== undefined && label.length > 0;
  };

  const medallionStyle = fixed<TaffyStyle>({
    display: t.Display.Flex,
    alignItems: t.AlignItems.Center,
    justifyContent: t.JustifyContent.Center,
    flexShrink: 0,
    size: {
      width: t.Dimension.length(MEDALLION_SIZE),
      height: t.Dimension.length(MEDALLION_SIZE),
    },
    margin: {
      bottom: t.LengthPercentageAuto.length(4),
    },
  });

  const medallionVisual = (): VisualSpec => ({
    shape: {
      kind: 'RRect',
      rect: { x: 0, y: 0, width: MEDALLION_SIZE, height: MEDALLION_SIZE },
      radius: MEDALLION_RADIUS,
    },
    hit: HitMode.IgnoreSubtree,
    underlay: [
      {
        op: 'shape',
        paint: { color: color4f(props.palette().soft), antiAlias: true },
      },
    ],
  });

  return Column(
    scope,
    {
      width: '100%',
      align: 'center',
      justify: 'center',
      gap: 10,
      padding: { top: 40, right: 24, bottom: 40, left: 24 },
      ...(props.style !== undefined ? { style: props.style } : {}),
      visual: fixed({ hit: HitMode.PassThroughSelf }),
    },
    Show({
      when: () => resolveMaybeProp(props.icon) ?? null,
      children: (iconScope, iconName) =>
        LimNode(
          {
            style: medallionStyle,
            visual: medallionVisual,
          },
          Icon(iconScope, {
            name: iconName,
            size: fixed(MEDALLION_ICON_SIZE),
            color: () => color4f(props.palette().muted),
          }),
        ),
    }),
    Text(scope, {
      text: props.title,
      fontSize: fixed(TYPOGRAPHY.h2),
      fontWeight: fixed(600),
      color: () => color4f(props.palette().ink),
      align: fixed('center'),
      maxLines: fixed(2),
      a11yRole: fixed(A11yRole.Heading),
      a11yLevel: fixed(2),
    }),
    Show({
      when: () => {
        const desc = resolveMaybeProp(props.description);
        return desc !== undefined && desc.length > 0 ? desc : null;
      },
      children: (descScope, descText) =>
        Text(descScope, {
          text: descText,
          fontSize: fixed(TYPOGRAPHY.label),
          fontWeight: fixed(400),
          color: () => color4f(props.palette().muted),
          align: fixed('center'),
          maxWidth: fixed(DESCRIPTION_MAX_WIDTH),
          maxLines: fixed(4),
        }),
    }),
    Show({
      when: () => (hasPrimaryAction() || hasSecondaryAction() ? true : false),
      children: (actionsScope) =>
        Row(
          actionsScope,
          {
            align: 'center',
            justify: 'center',
            gap: 10,
            wrap: true,
            style: fixed({
              margin: { top: t.LengthPercentageAuto.length(8) },
            }),
            visual: fixed({ hit: HitMode.PassThroughSelf }),
          },
          Show({
            when: () => {
              if (!hasPrimaryAction()) return null;
              return resolveMaybeProp(props.actionLabel) ?? null;
            },
            children: (btnScope, label) =>
              Button(btnScope, {
                variant: 'primary',
                label,
                palette: props.palette,
                interactions: props.interactions,
                reduced: props.reduced,
                onClick: () => props.onAction?.(),
              }),
          }),
          Show({
            when: () => {
              if (!hasSecondaryAction()) return null;
              return resolveMaybeProp(props.secondaryActionLabel) ?? null;
            },
            children: (btnScope, label) =>
              Button(btnScope, {
                variant: 'secondary',
                label,
                palette: props.palette,
                interactions: props.interactions,
                reduced: props.reduced,
                onClick: () => props.onSecondaryAction?.(),
              }),
          }),
        ),
    }),
  );
}
