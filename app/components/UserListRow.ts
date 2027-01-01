/**
 * Pure UI creator/user list row primitive (`UserListRow`) shared by
 * `SpaceRelationsPanel` and `Groups` member lists.
 *
 * Strictly zero business/store/feature imports.
 */

import { HitMode, taffy, type TaffyStyle } from '@lim/ui-core';
import {
  LimNode,
  Show,
  fixed,
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import { A11yRole, useInteractive, type InteractionRegistry } from '@lim/signals-widgets';
import { HIT_TARGET_MIN, color4f, type ThemePalette } from '../theme/tokens';
import { Avatar } from './Avatar';
import { Column, resolveMaybeProp, type MaybeProp } from './Flex';
import { Text } from './Text';

export interface UserListRowProps {
  readonly name: MaybeProp<string>;
  readonly subtitle?: MaybeProp<string | undefined> | undefined;
  readonly avatarAsset: MaybeProp<string>;
  readonly avatarSize?: MaybeProp<number | undefined> | undefined;
  readonly paddingX?: MaybeProp<number | undefined> | undefined;
  readonly paddingY?: MaybeProp<number | undefined> | undefined;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly onPress?: (() => void) | undefined;
  readonly trailing?: ((scope: Scope) => LimChild) | undefined;
}

export function UserListRow(scope: Scope, props: UserListRowProps): LimChild {
  const t = taffy();
  const avatarSide = () => resolveMaybeProp(props.avatarSize) ?? 40;
  const padX = () => resolveMaybeProp(props.paddingX) ?? 12;
  const padY = () => resolveMaybeProp(props.paddingY) ?? 10;

  const identityInteractive =
    props.onPress !== undefined
      ? useInteractive(scope, props.interactions, {
          onClick: () => {
            props.onPress?.();
          },
          trackPress: false,
          trackHover: true,
          a11y: () => ({
            role: A11yRole.Button,
            label: resolveMaybeProp(props.name) || '用户',
          }),
        })
      : null;

  return LimNode(
    {
      style: (): TaffyStyle => ({
        display: t.Display.Flex,
        flexDirection: t.FlexDirection.Row,
        alignItems: t.AlignItems.Center,
        size: {
          width: t.Dimension.percent(1),
          height: t.Dimension.auto(),
        },
        minSize: {
          width: t.Dimension.length(0),
          height: t.Dimension.length(Math.max(HIT_TARGET_MIN, avatarSide() + padY() * 2)),
        },
        padding: {
          left: t.LengthPercentage.length(padX()),
          right: t.LengthPercentage.length(padX()),
          top: t.LengthPercentage.length(padY()),
          bottom: t.LengthPercentage.length(padY()),
        },
        gap: {
          width: t.LengthPercentage.length(10),
          height: t.LengthPercentage.length(0),
        },
      }),
      visual: fixed({ hit: HitMode.PassThroughSelf }),
    },
    LimNode(
      {
        style: fixed<TaffyStyle>({
          display: t.Display.Flex,
          flexDirection: t.FlexDirection.Row,
          alignItems: t.AlignItems.Center,
          flexGrow: 1,
          flexShrink: 1,
          minSize: {
            width: t.Dimension.length(0),
            height: t.Dimension.length(HIT_TARGET_MIN),
          },
          gap: {
            width: t.LengthPercentage.length(10),
            height: t.LengthPercentage.length(0),
          },
        }),
        visual: () => ({
          hit: identityInteractive !== null ? HitMode.Auto : HitMode.PassThroughSelf,
        }),
        ...(identityInteractive !== null ? { attach: identityInteractive.attach } : {}),
      },
      Avatar(scope, {
        assetKey: () => resolveMaybeProp(props.avatarAsset) ?? '',
        name: () => resolveMaybeProp(props.name) ?? '',
        size: avatarSide,
        palette: props.palette,
      }),
      Column(
        scope,
        { gap: 2, grow: 1, shrink: 1, minWidth: 0 },
        Text(scope, {
          text: () => resolveMaybeProp(props.name) ?? '',
          fontSize: fixed(14),
          fontWeight: fixed(600),
          lineHeight: fixed(19),
          maxLines: fixed(1),
          ellipsis: fixed(true),
          color: () => color4f(props.palette().ink),
        }),
        Show({
          when: () => {
            const sub = resolveMaybeProp(props.subtitle);
            return sub !== undefined && sub.length > 0 ? sub : null;
          },
          children: (subScope, subAcc) =>
            Text(subScope, {
              text: subAcc,
              fontSize: fixed(12),
              fontWeight: fixed(400),
              lineHeight: fixed(16),
              maxLines: fixed(1),
              ellipsis: fixed(true),
              color: () => color4f(props.palette().muted),
            }),
        }),
      ),
    ),
    ...(props.trailing !== undefined ? [props.trailing(scope)] : []),
  );
}
