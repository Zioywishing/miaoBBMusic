/**
 * Single-row section heading header (`SectionHeader`).
 *
 * Left: 18 dp bold heading (`A11yRole.Heading`) + optional count `Badge` + optional subtitle.
 * Right: optional ghost action button (e.g. "全部 >") with >= 44 dp hit target.
 */

import { Show, fixed, type Accessor, type LimChild, type Scope } from '@lim/signals-runtime';
import { HitMode, taffy, type TaffyStyle } from '@lim/ui-core';
import { A11yRole, type InteractionRegistry } from '@lim/signals-widgets';
import { HIT_TARGET_MIN, TYPOGRAPHY, color4f, type ThemePalette } from '../theme/tokens';
import { Badge } from './Badge';
import { Button } from './Button';
import { Row, resolveMaybeProp, type MaybeProp } from './Flex';
import { Icon } from './Icon';
import type { IconName } from './icons/lucide';
import { Text } from './Text';

export interface SectionHeaderProps {
  readonly title: MaybeProp<string>;
  readonly subtitle?: MaybeProp<string | undefined> | undefined;
  readonly count?: MaybeProp<string | number | undefined> | undefined;
  readonly actionLabel?: MaybeProp<string | undefined> | undefined;
  readonly actionIcon?: MaybeProp<IconName | undefined> | undefined;
  readonly onAction?: (() => void) | undefined;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions?: InteractionRegistry | undefined;
  readonly reduced?: Accessor<boolean> | undefined;
  readonly style?: MaybeProp<TaffyStyle | undefined> | undefined;
}

const DEFAULT_REDUCED: Accessor<boolean> = () => false;

export function SectionHeader(scope: Scope, props: SectionHeaderProps): LimChild {
  const t = taffy();
  const reducedAccessor = props.reduced ?? DEFAULT_REDUCED;

  const hasActionContent = (): boolean => {
    const label = resolveMaybeProp(props.actionLabel);
    const icon = resolveMaybeProp(props.actionIcon);
    return (label !== undefined && label.length > 0) || icon !== undefined;
  };

  return Row(
    scope,
    {
      width: '100%',
      align: 'center',
      justify: 'between',
      gap: 8,
      shrink: 0,
      ...(props.style !== undefined ? { style: props.style } : {}),
      visual: fixed({ hit: HitMode.PassThroughSelf }),
    },
    Row(
      scope,
      {
        align: 'center',
        gap: 8,
        grow: 1,
        shrink: 1,
        minWidth: 0,
        visual: fixed({ hit: HitMode.PassThroughSelf }),
      },
      Text(scope, {
        text: props.title,
        fontSize: fixed(TYPOGRAPHY.h2),
        fontWeight: fixed(700),
        color: () => color4f(props.palette().ink),
        maxLines: fixed(1),
        a11yRole: fixed(A11yRole.Heading),
        a11yLevel: fixed(2),
        style: fixed({ flexShrink: 1, minSize: { width: t.Dimension.length(0) } }),
      }),
      Show({
        when: () => {
          const val = resolveMaybeProp(props.count);
          return val !== undefined && val !== '' ? val : null;
        },
        children: (countScope, countVal) =>
          Badge(countScope, {
            text: countVal,
            tone: 'neutral',
            palette: props.palette,
          }),
      }),
      Show({
        when: () => {
          const sub = resolveMaybeProp(props.subtitle);
          return sub !== undefined && sub.length > 0 ? sub : null;
        },
        children: (subScope, subVal) =>
          Text(subScope, {
            text: subVal,
            fontSize: fixed(TYPOGRAPHY.caption),
            fontWeight: fixed(400),
            color: () => color4f(props.palette().muted),
            maxLines: fixed(1),
            style: fixed({ flexShrink: 1, minSize: { width: t.Dimension.length(0) } }),
          }),
      }),
    ),
    Show({
      when: () => (hasActionContent() ? true : false),
      children: (actionScope) => {
        if (props.interactions !== undefined && props.onAction !== undefined) {
          const labelVal = () => {
            const l = resolveMaybeProp(props.actionLabel);
            return l !== undefined && l.length > 0 ? l : undefined;
          };
          const leadingIconVal = () =>
            labelVal() === undefined ? resolveMaybeProp(props.actionIcon) : undefined;
          const trailingIconVal = () =>
            labelVal() !== undefined ? resolveMaybeProp(props.actionIcon) : undefined;

          return Button(actionScope, {
            variant: 'ghost',
            label: labelVal,
            icon: leadingIconVal,
            trailingIcon: trailingIconVal,
            minHitHeight: HIT_TARGET_MIN,
            fontSize: fixed(TYPOGRAPHY.label),
            fontWeight: fixed(500),
            iconSize: fixed(16),
            color: () => props.palette().muted,
            palette: props.palette,
            interactions: props.interactions,
            reduced: reducedAccessor,
            onClick: () => props.onAction?.(),
          });
        }

        // Non-interactive static display fallback when `interactions` or `onAction` is omitted.
        return Row(
          actionScope,
          {
            align: 'center',
            gap: 2,
            shrink: 0,
            visual: fixed({ hit: HitMode.IgnoreSubtree }),
          },
          Show({
            when: () => {
              const l = resolveMaybeProp(props.actionLabel);
              return l !== undefined && l.length > 0 ? l : null;
            },
            children: (lblScope, lbl) =>
              Text(lblScope, {
                text: lbl,
                fontSize: fixed(TYPOGRAPHY.label),
                fontWeight: fixed(500),
                color: () => color4f(props.palette().muted),
                maxLines: fixed(1),
              }),
          }),
          Show({
            when: () => resolveMaybeProp(props.actionIcon) ?? null,
            children: (iconScope, iconName) =>
              Icon(iconScope, {
                name: iconName,
                size: fixed(16),
                color: () => color4f(props.palette().muted),
              }),
          }),
        );
      },
    }),
  );
}
