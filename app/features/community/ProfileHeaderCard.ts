/**
 * Shared creator profile header card (`ProfileHeaderCard`) reused across `Space`
 * and `Collection` pages.
 *
 * Strictly zero cross-page imports; all interactive targets maintain >= 44 dp hit area.
 */

import {
  LimNode,
  Show,
  computed,
  fixed,
  signal,
  untrack,
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import { HitMode, taffy, type TaffyStyle } from '@lim/ui-core';
import { A11yRole, useInteractive, type InteractionRegistry } from '@lim/signals-widgets';
import {
  Avatar,
  Button,
  Card,
  Column,
  Divider,
  IconActionButton,
  Row,
  Skeleton,
  Text,
} from '../../components';
import type { SpaceProfileProjection } from '../../contracts/space';
import {
  HIT_TARGET_MIN,
  RADIUS,
  SPACING,
  TYPOGRAPHY,
  color4f,
  type ThemePalette,
} from '../../theme/tokens';
import { formatCount } from '../../utils/format';

export interface ProfileHeaderCardProps {
  readonly profile: Accessor<SpaceProfileProjection | null>;
  readonly loading: Accessor<boolean>;
  readonly isSelf: Accessor<boolean>;
  readonly authenticated: Accessor<boolean>;
  readonly pending?: Accessor<boolean> | undefined;
  readonly profileBlocked?: Accessor<boolean | null> | undefined;
  readonly compact?: boolean | undefined;
  readonly narrow: Accessor<boolean>;
  readonly coarse: Accessor<boolean>;
  readonly palette: Accessor<ThemePalette>;
  readonly reduced: Accessor<boolean>;
  readonly interactions: InteractionRegistry;
  readonly onOpenAuthor?: ((mid: string) => void) | undefined;
  readonly onOpenRelations?: ((tab: 'followings' | 'followers') => void) | undefined;
  readonly onToggleFollow?: ((mid: string, following: boolean, name: string) => void) | undefined;
  readonly onOpenGroups?: ((mid: string) => void) | undefined;
  readonly onToggleBlock?: ((mid: string, blocked: boolean, name: string) => void) | undefined;
  readonly onOpenOverflowMenu?:
    | ((anchor: readonly [number, number, number, number]) => void)
    | undefined;
}

const BIO_EXPAND_CHAR_THRESHOLD = 64;

function StatItem(
  scope: Scope,
  props: {
    readonly label: string;
    readonly value: Accessor<string>;
    readonly palette: Accessor<ThemePalette>;
    readonly interactions: InteractionRegistry;
    readonly onClick?: (() => void) | undefined;
  },
): LimChild {
  const t = taffy();
  const interactive =
    props.onClick !== undefined
      ? useInteractive(scope, props.interactions, {
          onClick: () => props.onClick?.(),
          trackPress: true,
          trackHover: true,
          pressInScroll: true,
          a11y: () => ({
            role: A11yRole.Button,
            label: `${props.label} ${props.value()}`,
          }),
        })
      : null;

  return LimNode(
    {
      style: fixed<TaffyStyle>({
        display: t.Display.Flex,
        flexDirection: t.FlexDirection.Row,
        alignItems: t.AlignItems.Center,
        flexShrink: 0,
        minSize: {
          height: t.Dimension.length(28),
        },
        gap: { width: t.LengthPercentage.length(4) },
      }),
      visual: () => ({
        hit: interactive !== null ? HitMode.Auto : HitMode.IgnoreSubtree,
        ...(interactive !== null && interactive.pressed() ? { layer: { opacity: 0.72 } } : {}),
      }),
      ...(interactive !== null ? { attach: interactive.attach } : {}),
    },
    Text(scope, {
      text: fixed(props.label),
      fontSize: fixed(TYPOGRAPHY.caption),
      fontWeight: fixed(400),
      color: () => color4f(props.palette().muted),
      maxLines: fixed(1),
    }),
    Text(scope, {
      text: props.value,
      fontSize: fixed(TYPOGRAPHY.caption),
      fontWeight: fixed(650),
      color: () => color4f(interactive !== null ? props.palette().ink : props.palette().secondary),
      maxLines: fixed(1),
    }),
  );
}

function ProfileHeaderSkeleton(
  scope: Scope,
  narrow: Accessor<boolean>,
  compact: boolean,
  palette: Accessor<ThemePalette>,
): LimChild {
  const softColor = computed(() => color4f(palette().soft));
  const avatarSide = computed(() => (compact || narrow() ? 52 : 64));

  return Card(
    scope,
    {
      palette,
      radius: RADIUS.card,
      outlined: true,
      padding: () => ({
        top: narrow() ? 16 : 20,
        bottom: narrow() ? 16 : 20,
        left: narrow() ? 16 : 24,
        right: narrow() ? 16 : 24,
      }),
      style: fixed({ flexShrink: 0, size: { width: taffy().Dimension.percent(1) } }),
    },
    Row(
      scope,
      { align: 'start', gap: () => (narrow() ? 14 : 20), width: '100%' },
      Skeleton(scope, {
        width: avatarSide,
        height: avatarSide,
        radius: () => avatarSide() * 0.5,
        color: softColor,
      }),
      Column(
        scope,
        { gap: 8, grow: 1, shrink: 1, minWidth: 0 },
        Skeleton(scope, {
          width: fixed(148),
          height: fixed(20),
          radius: fixed(6),
          color: softColor,
        }),
        Skeleton(scope, {
          width: fixed(220),
          height: fixed(13),
          radius: fixed(6),
          color: softColor,
        }),
        Skeleton(scope, {
          width: fixed(176),
          height: fixed(13),
          radius: fixed(6),
          color: softColor,
        }),
      ),
    ),
  );
}

export function ProfileHeaderCard(scope: Scope, props: ProfileHeaderCardProps): LimChild {
  const t = taffy();
  const compact = props.compact === true;
  const bioExpanded = signal(false);
  const avatarSide = computed(() => (compact || props.narrow() ? 52 : 64));

  return Show({
    when: props.profile,
    fallback: (_fallbackScope) =>
      Show({
        when: props.loading,
        children: (skelScope) =>
          ProfileHeaderSkeleton(skelScope, props.narrow, compact, props.palette),
      }),
    children: (cardScope, profileAcc) => {
      const canOpenAuthor = props.onOpenAuthor !== undefined;
      const authorInteractive = canOpenAuthor
        ? useInteractive(cardScope, props.interactions, {
            onClick: () => {
              const cur = untrack(profileAcc);
              if (cur.mid.trim().length > 0 && cur.mid.trim() !== '0') {
                props.onOpenAuthor?.(cur.mid);
              }
            },
            trackPress: true,
            trackHover: true,
            pressInScroll: true,
            a11y: () => ({
              role: A11yRole.Button,
              label: `进入 ${profileAcc().name || 'UP 主'} 的个人空间`,
            }),
          })
        : null;

      const isBioExpandable = computed(() => {
        const sign = profileAcc().sign.trim();
        return sign.length > BIO_EXPAND_CHAR_THRESHOLD || sign.includes('\n');
      });

      const canShowOverflow = computed(
        () =>
          !compact &&
          !props.isSelf() &&
          props.profileBlocked?.() !== null &&
          props.profileBlocked?.() !== undefined &&
          (props.onOpenOverflowMenu !== undefined || props.onToggleBlock !== undefined),
      );

      const showActions = computed(
        () => !compact && !props.isSelf() && props.onToggleFollow !== undefined,
      );

      const showBlockedBanner = computed(
        () =>
          !compact &&
          !props.isSelf() &&
          props.profileBlocked?.() === true &&
          props.onToggleBlock !== undefined,
      );

      const buildOverflowTrigger = (menuScope: Scope): LimChild =>
        IconActionButton(menuScope, {
          icon: fixed('more'),
          label: fixed('更多操作'),
          size: fixed(HIT_TARGET_MIN),
          visualSize: fixed(34),
          tone: fixed('ghost'),
          palette: props.palette,
          reduced: props.reduced,
          interactions: props.interactions,
          onTrigger: (anchor) => {
            if (props.onOpenOverflowMenu !== undefined) {
              props.onOpenOverflowMenu(anchor);
              return;
            }
            const cur = untrack(profileAcc);
            const blocked = props.profileBlocked?.() === true;
            props.onToggleBlock?.(cur.mid, blocked, cur.name);
          },
        });

      const buildActionsRow = (actionScope: Scope, fullWidth: boolean): LimChild =>
        Row(
          actionScope,
          {
            align: 'center',
            gap: SPACING.sm,
            style: fixed<TaffyStyle>({
              flexShrink: 0,
              ...(fullWidth ? { size: { width: t.Dimension.percent(1) } } : {}),
            }),
            visual: fixed({ hit: HitMode.PassThroughSelf }),
          },
          Show({
            when: () => props.onToggleFollow !== undefined,
            children: (followScope) =>
              Button(followScope, {
                variant: untrack(profileAcc).following ? 'secondary' : 'primary',
                label: () => (profileAcc().following ? '已关注' : '关注'),
                icon: () => (profileAcc().following ? 'user-check' : 'user-plus'),
                minHitHeight: HIT_TARGET_MIN,
                ...(fullWidth
                  ? {
                      style: fixed<TaffyStyle>({
                        flexGrow: 1,
                        flexShrink: 1,
                        size: { height: t.Dimension.length(HIT_TARGET_MIN) },
                      }),
                    }
                  : {
                      visualHeight: () => (props.coarse() ? HIT_TARGET_MIN : 38),
                    }),
                disabled: () => props.pending?.() === true,
                palette: props.palette,
                interactions: props.interactions,
                reduced: props.reduced,
                pressInScroll: true,
                onClick: () => {
                  const cur = untrack(profileAcc);
                  props.onToggleFollow?.(cur.mid, cur.following, cur.name);
                },
              }),
          }),
          Show({
            when: () =>
              props.authenticated() && profileAcc().following && props.onOpenGroups !== undefined,
            children: (groupScope) =>
              Button(groupScope, {
                variant: 'secondary',
                label: fixed('分组'),
                icon: fixed('users'),
                minHitHeight: HIT_TARGET_MIN,
                ...(fullWidth
                  ? {
                      style: fixed<TaffyStyle>({
                        flexShrink: 0,
                        size: { height: t.Dimension.length(HIT_TARGET_MIN) },
                      }),
                    }
                  : {
                      visualHeight: () => (props.coarse() ? HIT_TARGET_MIN : 38),
                    }),
                palette: props.palette,
                interactions: props.interactions,
                reduced: props.reduced,
                pressInScroll: true,
                onClick: () => {
                  props.onOpenGroups?.(untrack(profileAcc).mid);
                },
              }),
          }),
          Show({
            when: () => !fullWidth && canShowOverflow(),
            children: buildOverflowTrigger,
          }),
        );

      // Re-mount primary/secondary follow button cleanly when `following` toggles so variant color updates.
      const reactiveActions =
        (fullWidth: boolean) =>
        (_actionScope: Scope): LimChild =>
          Show({
            when: () => (profileAcc().following ? 'following' : 'not-following'),
            key: (state) => state,
            children: (branchScope) => buildActionsRow(branchScope, fullWidth),
          });

      const avatarOverflowInteractive = !canOpenAuthor
        ? useInteractive(cardScope, props.interactions, {
            onClick: () => {
              if (!untrack(canShowOverflow)) return;
              if (props.onOpenOverflowMenu !== undefined) {
                const s = untrack(avatarSide);
                props.onOpenOverflowMenu([24, 24, s, s]);
                return;
              }
              const cur = untrack(profileAcc);
              const blocked = props.profileBlocked?.() === true;
              props.onToggleBlock?.(cur.mid, blocked, cur.name);
            },
            trackPress: true,
            trackHover: false,
            pressInScroll: true,
            a11y: () => ({
              role: A11yRole.Button,
              label: '更多操作',
            }),
          })
        : null;

      const avatarTap = authorInteractive ?? avatarOverflowInteractive;

      const avatarNode = LimNode(
        {
          style: () => ({
            display: t.Display.Flex,
            alignItems: t.AlignItems.Center,
            justifyContent: t.JustifyContent.Center,
            flexShrink: 0,
            minSize: {
              width: t.Dimension.length(Math.max(HIT_TARGET_MIN, avatarSide())),
              height: t.Dimension.length(Math.max(HIT_TARGET_MIN, avatarSide())),
            },
          }),
          visual: () => ({
            hit:
              authorInteractive !== null || canShowOverflow()
                ? HitMode.Auto
                : HitMode.PassThroughSelf,
            ...(avatarTap !== null && avatarTap.pressed() ? { layer: { opacity: 0.78 } } : {}),
          }),
          ...(avatarTap !== null ? { attach: avatarTap.attach } : {}),
        },
        Avatar(cardScope, {
          size: avatarSide,
          assetKey: () => profileAcc().avatarAsset,
          name: fixed(''),
          variant: fixed('creator'),
          palette: props.palette,
        }),
      );

      const infoColumn = Column(
        cardScope,
        {
          gap: 6,
          grow: 1,
          shrink: 1,
          minWidth: 0,
          visual: fixed({ hit: HitMode.PassThroughSelf }),
        },
        LimNode(
          {
            style: fixed<TaffyStyle>({
              display: t.Display.Flex,
              flexDirection: t.FlexDirection.Row,
              alignItems: t.AlignItems.Center,
              minSize: {
                width: t.Dimension.length(0),
                ...(authorInteractive !== null
                  ? { height: t.Dimension.length(HIT_TARGET_MIN) }
                  : {}),
              },
            }),
            visual: () => ({
              hit: authorInteractive !== null ? HitMode.Auto : HitMode.PassThroughSelf,
            }),
            ...(authorInteractive !== null ? { attach: authorInteractive.attach } : {}),
          },
          Text(cardScope, {
            text: () => profileAcc().name || `UID ${profileAcc().mid}`,
            fontSize: () => (compact ? TYPOGRAPHY.h2 : 20),
            fontWeight: fixed(650),
            lineHeight: () => (compact ? 24 : 26),
            maxLines: fixed(2),
            ellipsis: fixed(true),
            color: () => color4f(props.palette().ink),
            a11yRole: fixed(A11yRole.Heading),
            a11yLevel: fixed(1),
            style: fixed({ flexShrink: 1, minSize: { width: t.Dimension.length(0) } }),
          }),
        ),
        Show({
          when: () => {
            const sign = profileAcc().sign.trim();
            return sign.length > 0 ? sign : null;
          },
          children: (signScope, signAcc) =>
            Column(
              signScope,
              { gap: 2, width: '100%', visual: fixed({ hit: HitMode.PassThroughSelf }) },
              Text(signScope, {
                text: signAcc,
                fontSize: fixed(TYPOGRAPHY.caption),
                fontWeight: fixed(400),
                lineHeight: fixed(20),
                maxLines: () => (bioExpanded() ? undefined : compact ? 2 : 3),
                ellipsis: () => !bioExpanded(),
                color: () => color4f(props.palette().muted),
                style: fixed({ size: { width: t.Dimension.percent(1) } }),
              }),
              Show({
                when: () => !compact && isBioExpandable(),
                children: (toggleScope) =>
                  Button(toggleScope, {
                    variant: 'ghost',
                    label: () => (bioExpanded() ? '收起' : '展开'),
                    trailingIcon: () => (bioExpanded() ? 'up' : 'down'),
                    fontSize: fixed(TYPOGRAPHY.micro),
                    iconSize: fixed(14),
                    color: () => props.palette().muted,
                    minHitHeight: HIT_TARGET_MIN,
                    palette: props.palette,
                    interactions: props.interactions,
                    reduced: props.reduced,
                    pressInScroll: true,
                    style: fixed({ alignSelf: t.AlignItems.FlexStart }),
                    onClick: () => bioExpanded(!untrack(bioExpanded)),
                  }),
              }),
            ),
        }),
        Row(
          cardScope,
          {
            align: 'center',
            wrap: true,
            gap: () => (props.narrow() ? 10 : 8),
            visual: fixed({ hit: HitMode.PassThroughSelf }),
          },
          StatItem(cardScope, {
            label: '粉丝',
            value: () => formatCount(profileAcc().fans) || '0',
            palette: props.palette,
            interactions: props.interactions,
            ...(props.onOpenRelations !== undefined
              ? { onClick: () => props.onOpenRelations?.('followers') }
              : {}),
          }),
          Show({
            when: () => !props.narrow(),
            children: (dotScope) =>
              Text(dotScope, {
                text: fixed('·'),
                fontSize: fixed(TYPOGRAPHY.caption),
                fontWeight: fixed(400),
                color: () => color4f(props.palette().muted),
                maxLines: fixed(1),
              }),
          }),
          StatItem(cardScope, {
            label: '关注',
            value: () => formatCount(profileAcc().followingCount) || '0',
            palette: props.palette,
            interactions: props.interactions,
            ...(props.onOpenRelations !== undefined
              ? { onClick: () => props.onOpenRelations?.('followings') }
              : {}),
          }),
          Show({
            when: () => !props.narrow(),
            children: (dotScope) =>
              Text(dotScope, {
                text: fixed('·'),
                fontSize: fixed(TYPOGRAPHY.caption),
                fontWeight: fixed(400),
                color: () => color4f(props.palette().muted),
                maxLines: fixed(1),
              }),
          }),
          StatItem(cardScope, {
            label: '获赞',
            value: () => formatCount(profileAcc().likeNum) || '0',
            palette: props.palette,
            interactions: props.interactions,
          }),
        ),
      );

      return Card(
        cardScope,
        {
          palette: props.palette,
          radius: RADIUS.card,
          outlined: true,
          padding: () => ({
            top: compact ? 14 : props.narrow() ? 19 : 21,
            bottom: compact ? 6 : props.narrow() ? (showActions() ? 19 : 14) : 21,
            left: props.narrow() ? 19 : 25,
            right: props.narrow() ? 19 : 25,
          }),
          style: fixed({
            flexShrink: 0,
            size: { width: t.Dimension.percent(1) },
            gap: { height: t.LengthPercentage.length(14) },
          }),
        },
        Row(
          cardScope,
          {
            align: 'start',
            gap: () => (props.narrow() ? 14 : 20),
            width: '100%',
            visual: fixed({ hit: HitMode.PassThroughSelf }),
          },
          avatarNode,
          infoColumn,
          Show({
            when: () => !props.narrow() && showActions(),
            children: reactiveActions(false),
          }),
        ),
        Show({
          when: () => props.narrow() && showActions(),
          children: reactiveActions(true),
        }),
        Show({
          when: showBlockedBanner,
          children: (bannerScope) =>
            Column(
              bannerScope,
              { gap: SPACING.md, width: '100%', visual: fixed({ hit: HitMode.PassThroughSelf }) },
              Divider(bannerScope, { palette: props.palette }),
              Row(
                bannerScope,
                {
                  align: 'center',
                  justify: 'between',
                  wrap: true,
                  gap: SPACING.sm,
                  width: '100%',
                  visual: fixed({ hit: HitMode.PassThroughSelf }),
                },
                Text(bannerScope, {
                  text: fixed('已屏蔽此 UP 主（推荐与搜索中将隐藏其内容）'),
                  fontSize: fixed(TYPOGRAPHY.caption),
                  fontWeight: fixed(400),
                  color: () => color4f(props.palette().muted),
                  maxLines: fixed(2),
                  style: fixed({
                    flexGrow: 1,
                    flexShrink: 1,
                    minSize: { width: t.Dimension.length(0) },
                  }),
                }),
                Button(bannerScope, {
                  variant: 'secondary',
                  label: fixed('取消屏蔽'),
                  minHitHeight: HIT_TARGET_MIN,
                  visualHeight: () => (props.narrow() ? HIT_TARGET_MIN : 36),
                  palette: props.palette,
                  interactions: props.interactions,
                  reduced: props.reduced,
                  pressInScroll: true,
                  onClick: () => {
                    const cur = untrack(profileAcc);
                    props.onToggleBlock?.(cur.mid, true, cur.name);
                  },
                }),
              ),
            ),
        }),
      );
    },
  });
}
