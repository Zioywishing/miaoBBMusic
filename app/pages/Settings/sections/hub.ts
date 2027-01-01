import {
  For,
  Match,
  Show,
  Switch as ControlSwitch,
  computed,
  fixed,
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import { HitMode, taffy, type VisualSpec } from '@lim/ui-core';
import { A11yRole, useInteractive } from '@lim/signals-widgets';
import {
  Avatar,
  Button,
  Card,
  Column,
  Divider,
  Icon,
  Row,
  Skeleton,
  Text,
} from '../../../components';
import type { SettingsHubLinkItem } from '../../../stores/settings';
import { RADIUS, TYPOGRAPHY, WIDE_BREAKPOINT, color4f } from '../../../theme/tokens';
import {
  SETTINGS_ACCOUNT_CARD_HEIGHT,
  SETTINGS_HUB_ROW_HEIGHT,
  isCompactWidth,
  type SettingsSectionRenderCtx,
} from './shared';

const HUB_GROUP_INDICES = [0, 1, 2, 3] as const;

function SettingsHubRow(
  scope: Scope,
  item: Accessor<SettingsHubLinkItem>,
  showTopDivider: Accessor<boolean>,
  ctx: SettingsSectionRenderCtx,
): LimChild {
  const t = taffy();

  const interactive = useInteractive(scope, ctx.interactions, {
    onClick: () => ctx.store.openHubLink(item().target),
    trackPress: true,
    trackHover: true,
    pressInScroll: true,
    a11y: () => {
      const cur = item();
      return {
        role: A11yRole.Button,
        label: cur.label,
        ...(cur.value.length > 0 ? { value: cur.value } : {}),
      };
    },
  });

  const rowVisual = (): VisualSpec => {
    const spec: VisualSpec = { hit: HitMode.Auto };
    if (interactive.pressed()) {
      spec.layer = { opacity: 0.72 };
    }
    return spec;
  };

  return Row(
    scope,
    {
      width: '100%',
      height: SETTINGS_HUB_ROW_HEIGHT,
      align: 'center',
      padding: { left: 16, right: 16 },
      shrink: 0,
      style: fixed({ position: t.Position.Relative }),
      visual: rowVisual,
      attach: interactive.attach,
    },
    Show({
      when: showTopDivider,
      children: (divScope) =>
        Divider(divScope, { palette: ctx.palette, position: 'absoluteTop', inset: fixed(16) }),
    }),
    Text(scope, {
      text: () => item().label,
      fontSize: fixed(15),
      fontWeight: fixed(400),
      color: () => color4f(ctx.palette().ink),
      maxLines: fixed(1),
      style: fixed({
        flexGrow: 1,
        flexShrink: 1,
        minSize: { width: t.Dimension.length(0) },
      }),
    }),
    ControlSwitch({
      children: [
        Match({
          when: () => {
            const val = item().value;
            return val.length > 0 ? val : null;
          },
          children: (valScope, val) =>
            Text(valScope, {
              text: val,
              fontSize: fixed(TYPOGRAPHY.caption),
              fontWeight: fixed(400),
              color: () => color4f(ctx.palette().muted),
              maxLines: fixed(1),
              style: fixed({
                flexShrink: 0,
                margin: { left: t.LengthPercentageAuto.length(8) },
              }),
            }),
        }),
        Match({
          when: () => (item().pending ? true : false),
          children: (skelScope) =>
            Skeleton(skelScope, {
              width: fixed(56),
              height: fixed(13),
              radius: fixed(6),
              color: () => color4f(ctx.palette().soft),
              style: fixed({
                margin: { left: t.LengthPercentageAuto.length(8) },
              }),
            }),
        }),
      ],
    }),
    Icon(scope, {
      name: fixed('chevron'),
      size: fixed(18),
      color: () => color4f(ctx.palette().muted),
      style: fixed({
        margin: { left: t.LengthPercentageAuto.length(6) },
      }),
    }),
  );
}

export function SettingsHubSection(scope: Scope, ctx: SettingsSectionRenderCtx): LimChild {
  const t = taffy();
  const sectionGap = computed(() => (ctx.width() >= WIDE_BREAKPOINT ? 32 : 24));
  const isCompact = computed(() => isCompactWidth(ctx.width()));

  const accountCard = Card(
    scope,
    {
      palette: ctx.palette,
      width: ctx.contentWidth,
      height: SETTINGS_ACCOUNT_CARD_HEIGHT,
      radius: RADIUS.card,
      style: fixed({ flexShrink: 0 }),
    },
    Show({
      when: ctx.store.signed,
      fallback: (guestScope) => {
        const guestInteractive = useInteractive(guestScope, ctx.interactions, {
          onClick: () => ctx.store.openAccount(),
          trackPress: true,
          trackHover: true,
          pressInScroll: true,
          a11y: () => ({
            role: A11yRole.Button,
            label: '登录',
            description: '登录后同步账号数据',
          }),
        });
        return Row(
          guestScope,
          {
            width: '100%',
            height: SETTINGS_ACCOUNT_CARD_HEIGHT,
            align: 'center',
            padding: { left: 16, right: 16 },
            gap: 16,
            visual: (): VisualSpec => ({
              hit: HitMode.Auto,
              ...(guestInteractive.pressed() ? { layer: { opacity: 0.72 } } : {}),
            }),
            attach: guestInteractive.attach,
          },
          Avatar(guestScope, {
            size: fixed(52),
            variant: fixed('profile'),
            background: () => ctx.palette().soft,
            assetKey: fixed(''),
            palette: ctx.palette,
          }),
          Column(
            guestScope,
            {
              grow: 1,
              shrink: 1,
              minWidth: 0,
              justify: 'center',
              gap: 4,
            },
            Text(guestScope, {
              text: fixed('登录'),
              fontSize: fixed(17),
              fontWeight: fixed(700),
              color: () => color4f(ctx.palette().ink),
              maxLines: fixed(1),
            }),
            Text(guestScope, {
              text: fixed('登录后同步账号数据'),
              fontSize: fixed(TYPOGRAPHY.caption),
              fontWeight: fixed(400),
              color: () => color4f(ctx.palette().muted),
              maxLines: fixed(1),
            }),
          ),
          Icon(guestScope, {
            name: fixed('chevron'),
            size: fixed(18),
            color: () => color4f(ctx.palette().muted),
          }),
        );
      },
      children: (signedScope) => {
        const leftInteractive = useInteractive(signedScope, ctx.interactions, {
          onClick: () => ctx.store.openAccount(),
          trackPress: true,
          trackHover: true,
          pressInScroll: true,
          a11y: () => {
            const acc = ctx.store.account();
            return {
              role: A11yRole.Button,
              label: acc.name,
              description: acc.subtitle,
            };
          },
        });

        return Row(
          signedScope,
          {
            width: '100%',
            height: SETTINGS_ACCOUNT_CARD_HEIGHT,
            align: 'center',
            padding: { left: 16, right: 16 },
            gap: 8,
          },
          Row(
            signedScope,
            {
              grow: 1,
              shrink: 1,
              minWidth: 0,
              height: SETTINGS_ACCOUNT_CARD_HEIGHT,
              align: 'center',
              gap: 16,
              visual: (): VisualSpec => ({
                hit: HitMode.Auto,
                ...(leftInteractive.pressed() ? { layer: { opacity: 0.72 } } : {}),
              }),
              attach: leftInteractive.attach,
            },
            Avatar(signedScope, {
              size: fixed(52),
              variant: fixed('profile'),
              background: () => ctx.palette().soft,
              assetKey: () => ctx.store.account().avatarAsset,
              palette: ctx.palette,
            }),
            Column(
              signedScope,
              {
                grow: 1,
                shrink: 1,
                minWidth: 0,
                justify: 'center',
                gap: 4,
              },
              Text(signedScope, {
                text: () => ctx.store.account().name,
                fontSize: fixed(17),
                fontWeight: fixed(700),
                color: () => color4f(ctx.palette().ink),
                maxLines: fixed(1),
              }),
              Text(signedScope, {
                text: () => ctx.store.account().subtitle,
                fontSize: fixed(TYPOGRAPHY.caption),
                fontWeight: fixed(400),
                color: () => color4f(ctx.palette().muted),
                maxLines: fixed(1),
              }),
            ),
          ),
          Button(signedScope, {
            variant: 'secondary',
            label: fixed('退出'),
            fontSize: fixed(TYPOGRAPHY.caption),
            fontWeight: fixed(500),
            minHitHeight: 40,
            disabled: ctx.store.pending,
            palette: ctx.palette,
            interactions: ctx.interactions,
            reduced: ctx.reduced,
            pressInScroll: true,
            style: () => ({
              minSize: {
                width: t.Dimension.length(64),
                height: t.Dimension.length(isCompact() ? 40 : 36),
              },
              padding: {
                left: t.LengthPercentage.length(14),
                right: t.LengthPercentage.length(14),
                top: t.LengthPercentage.length(6),
                bottom: t.LengthPercentage.length(6),
              },
            }),
            onClick: () => ctx.store.logout(),
          }),
        );
      },
    }),
  );

  const linkGroupCards = HUB_GROUP_INDICES.map((groupIdx) => {
    const groupItems = computed(() => ctx.store.hubGroups()[groupIdx] ?? []);
    const cardHeight = computed(() => groupItems().length * SETTINGS_HUB_ROW_HEIGHT);

    return Card(
      scope,
      {
        palette: ctx.palette,
        width: ctx.contentWidth,
        height: cardHeight,
        radius: RADIUS.card,
        style: fixed({ flexShrink: 0 }),
      },
      Column(
        scope,
        { width: '100%' },
        For({
          each: groupItems,
          key: (item) => item.id,
          children: (rowScope, item, idx) => SettingsHubRow(rowScope, item, () => idx() > 0, ctx),
        }),
      ),
    );
  });

  return Column(
    scope,
    {
      width: ctx.contentWidth,
      gap: sectionGap,
      shrink: 0,
    },
    accountCard,
    ...linkGroupCards,
  );
}
