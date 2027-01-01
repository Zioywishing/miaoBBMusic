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
  readProp,
  type Accessor,
  type LimChild,
  type Prop,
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
  /** Optional minimum height (e.g. `() => Math.max(220, viewportHeight() * 0.45)`) matching 0.4.0 library empty cards. */
  readonly minHeight?: Prop<number | undefined> | undefined;
  /** Compact 0.4.0 library styling (14dp regular title, 12dp hint, tighter vertical rhythm). */
  readonly compact?: boolean | undefined;
  /** `'subtle'` renders a lightweight unboxed icon instead of the circular soft medallion. */
  readonly iconTone?: 'subtle' | 'default' | undefined;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly reduced: Accessor<boolean>;
  readonly style?: MaybeProp<TaffyStyle | undefined> | undefined;
}

const MEDALLION_SIZE = 56;
const MEDALLION_RADIUS = 28;
const MEDALLION_ICON_SIZE = 26;
const SUBTLE_ICON_SIZE = 24;
const DESCRIPTION_MAX_WIDTH = 380;

export function EmptyState(scope: Scope, props: EmptyStateProps): LimChild {
  const t = taffy();
  const isCompact = props.compact === true;
  const iconTone = props.iconTone ?? (isCompact ? 'subtle' : 'default');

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

  const containerStyle = (): TaffyStyle | undefined => {
    const extra = resolveMaybeProp(props.style);
    const rawMinH = props.minHeight !== undefined ? readProp(props.minHeight) : undefined;
    const minH =
      typeof rawMinH === 'number' && Number.isFinite(rawMinH) && rawMinH > 0 ? rawMinH : null;
    if (minH === null) {
      return extra;
    }
    return {
      ...extra,
      minSize: {
        ...extra?.minSize,
        height: extra?.minSize?.height ?? t.Dimension.length(minH),
      },
    };
  };

  return Column(
    scope,
    {
      width: '100%',
      align: 'center',
      justify: 'center',
      gap: isCompact ? 8 : 10,
      padding: isCompact
        ? { top: 24, right: 21, bottom: 24, left: 21 }
        : { top: 40, right: 24, bottom: 40, left: 24 },
      ...(props.style !== undefined || props.minHeight !== undefined
        ? { style: containerStyle }
        : {}),
      visual: fixed({ hit: HitMode.PassThroughSelf }),
    },
    Show({
      when: () => resolveMaybeProp(props.icon) ?? null,
      children: (iconScope, iconName) =>
        iconTone === 'subtle'
          ? Icon(iconScope, {
              name: iconName,
              size: fixed(SUBTLE_ICON_SIZE),
              color: () => color4f(props.palette().tertiary),
            })
          : LimNode(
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
      fontSize: fixed(isCompact ? TYPOGRAPHY.label : TYPOGRAPHY.h2),
      fontWeight: fixed(isCompact ? 400 : 600),
      color: () => color4f(isCompact ? props.palette().secondary : props.palette().ink),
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
          fontSize: fixed(isCompact ? TYPOGRAPHY.micro : TYPOGRAPHY.label),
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
