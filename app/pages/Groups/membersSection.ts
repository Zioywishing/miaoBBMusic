/**
 * Group member list section (`GroupsMembersSection`) for `Groups` in `'members'` mode.
 *
 * Renders a virtualized member list via `VirtualList` (with `primary: true`) +
 * `UserListRow`, supports pagination (`onEndReached` + explicit load-more CTA),
 * and integrates `RetryState` across initial, refresh, and append phases.
 */

import {
  For,
  Show,
  computed,
  fixed,
  untrack,
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import { HitMode } from '@lim/ui-core';
import type { InteractionRegistry } from '@lim/signals-widgets';
import {
  Badge,
  Button,
  Card,
  Column,
  EmptyState,
  PillButton,
  RetryState,
  Row,
  Skeleton,
  Text,
  UserListRow,
  VirtualList,
  type VirtualListController,
} from '../../components';
import type { LoadFailure } from '../../contracts/loadFailure';
import type { PageFrame } from '../../contracts/page';
import type { SpaceRelationUser } from '../../contracts/space';
import type { GroupsStore } from '../../stores/groups';
import { HIT_TARGET_MIN, RADIUS, TYPOGRAPHY, color4f, type ThemePalette } from '../../theme/tokens';
import { formatCount } from '../../utils/format';

const EMPTY_MEMBERS: readonly SpaceRelationUser[] = Object.freeze([]);
const SKELETON_ROWS: readonly number[] = Object.freeze([0, 1, 2, 3, 4]);
const MEMBER_ROW_ESTIMATED_HEIGHT = 72;

export interface GroupsMembersSectionProps {
  readonly store: GroupsStore;
  readonly width: Accessor<number>;
  readonly viewportHeight: Accessor<number>;
  readonly frame: Accessor<PageFrame>;
  readonly contentWidth: Accessor<number>;
  readonly leftPad: Accessor<number>;
  readonly rightPad: Accessor<number>;
  readonly narrow: Accessor<boolean>;
  readonly palette: Accessor<ThemePalette>;
  readonly reduced: Accessor<boolean>;
  readonly interactions: InteractionRegistry;
  readonly initialFailure: Accessor<LoadFailure | null>;
  readonly appendFailure: Accessor<LoadFailure | null>;
  readonly renderStatusHeader: (scope: Scope) => LimChild;
  readonly onListController?: ((ctrl: VirtualListController) => void) | undefined;
}

function buildMembersSkeleton(
  scope: Scope,
  contentWidth: Accessor<number>,
  palette: Accessor<ThemePalette>,
): LimChild {
  const softColor = computed(() => color4f(palette().soft));
  return Card(
    scope,
    {
      palette,
      width: contentWidth,
      radius: fixed(RADIUS.card),
      outlined: fixed(true),
      style: fixed({ flexShrink: 0 }),
    },
    For({
      each: () => SKELETON_ROWS,
      key: (idx) => idx,
      children: (rowScope) =>
        Row(
          rowScope,
          {
            width: '100%',
            align: 'center',
            gap: 12,
            padding: { left: 16, right: 16, top: 12, bottom: 12 },
            shrink: 0,
            visual: fixed({ hit: HitMode.IgnoreSubtree }),
          },
          Skeleton(rowScope, {
            width: fixed(40),
            height: fixed(40),
            radius: fixed(20),
            color: softColor,
          }),
          Column(
            rowScope,
            { gap: 6, grow: 1 },
            Skeleton(rowScope, {
              width: fixed(120),
              height: fixed(14),
              radius: fixed(6),
              color: softColor,
            }),
            Skeleton(rowScope, {
              width: fixed(180),
              height: fixed(11),
              radius: fixed(5),
              color: softColor,
            }),
          ),
          Skeleton(rowScope, {
            width: fixed(76),
            height: fixed(34),
            radius: fixed(17),
            color: softColor,
          }),
        ),
    }),
  );
}

export function GroupsMembersSection(scope: Scope, props: GroupsMembersSectionProps): LimChild {
  const visibleMembers = computed<readonly SpaceRelationUser[]>(() =>
    props.initialFailure() === null ? props.store.members() : EMPTY_MEMBERS,
  );

  const headingText = computed<string>(() => {
    const name = props.store.groupName().trim() || '分组成员';
    const count = Math.max(props.store.total(), props.store.members().length);
    return `${name} · ${formatCount(count, { trimZero: true })} 人`;
  });

  const initialOffset = untrack(props.store.initialScrollY);

  return VirtualList<SpaceRelationUser>(scope, {
    items: visibleMembers,
    keyOf: (user) => user.mid,
    fixedItemHeight: MEMBER_ROW_ESTIMATED_HEIGHT,
    primary: true,
    width: props.width,
    viewportHeight: props.viewportHeight,
    gap: 10,
    overscan: 3,
    ...(initialOffset > 0 ? { initialOffset } : {}),
    padding: computed(() => ({
      top: props.frame().y + 12,
      left: props.leftPad(),
      right: props.rightPad(),
      bottom: props.frame().bottom + 24,
    })),
    onEndReached: () => props.store.loadMore(),
    onController: props.onListController,
    header: (headerScope) =>
      Column(
        headerScope,
        {
          width: props.contentWidth,
          gap: 12,
          padding: { bottom: 14 },
          shrink: 0,
          visual: fixed({ hit: HitMode.PassThroughSelf }),
        },
        props.renderStatusHeader(headerScope),
        Text(headerScope, {
          text: headingText,
          fontSize: fixed(17),
          fontWeight: fixed(600),
          lineHeight: fixed(24),
          color: () => color4f(props.palette().ink),
          maxLines: fixed(1),
          ellipsis: fixed(true),
        }),
      ),
    renderItem: (itemScope, user) =>
      Card(
        itemScope,
        {
          palette: props.palette,
          width: props.contentWidth,
          radius: fixed(RADIUS.cover),
          outlined: fixed(true),
          style: fixed({ flexShrink: 0 }),
        },
        UserListRow(itemScope, {
          name: () => user().name,
          subtitle: () => user().sign,
          avatarAsset: () => user().avatarAsset,
          avatarSize: () => (props.narrow() ? 36 : 40),
          paddingX: fixed(14),
          paddingY: fixed(10),
          palette: props.palette,
          interactions: props.interactions,
          onPress: () => props.store.openUser(untrack(user).mid),
          trailing: (trailScope) =>
            Row(
              trailScope,
              {
                align: 'center',
                gap: 8,
                shrink: 0,
                visual: fixed({ hit: HitMode.PassThroughSelf }),
              },
              Show({
                when: () => {
                  const cur = user();
                  if (cur.isSelf) return null;
                  if (cur.mutual) return '互相关注';
                  if (cur.following) return '已关注';
                  return null;
                },
                children: (badgeScope, label) =>
                  Badge(badgeScope, {
                    text: label,
                    tone: 'neutral',
                    palette: props.palette,
                  }),
              }),
              Show({
                when: () => !user().isSelf,
                children: (btnScope) =>
                  PillButton(btnScope, {
                    label: fixed('设置分组'),
                    variant: fixed('soft'),
                    height: fixed(34),
                    hitHeight: fixed(HIT_TARGET_MIN),
                    fontSize: fixed(12),
                    paddingX: fixed(12),
                    disabled: props.store.pending,
                    palette: props.palette,
                    reduced: props.reduced,
                    interactions: props.interactions,
                    onClick: () => props.store.openAssign(untrack(user).mid),
                  }),
              }),
            ),
        }),
      ),
    footer: (footerScope) =>
      Column(
        footerScope,
        {
          width: props.contentWidth,
          align: 'center',
          gap: 12,
          padding: { top: 12 },
          shrink: 0,
          visual: fixed({ hit: HitMode.PassThroughSelf }),
        },
        Show({
          when: props.initialFailure,
          children: (retryScope) =>
            RetryState(retryScope, {
              failure: props.initialFailure,
              onRetry: () => props.store.retry('initial'),
              busy: props.store.loading,
              width: props.contentWidth,
              palette: props.palette,
              interactions: props.interactions,
              reduced: props.reduced,
              pressInScroll: true,
            }),
        }),
        Show({
          when: () =>
            props.initialFailure() === null &&
            props.store.members().length === 0 &&
            props.store.loading(),
          children: (skelScope) =>
            buildMembersSkeleton(skelScope, props.contentWidth, props.palette),
        }),
        Show({
          when: () =>
            props.initialFailure() === null &&
            props.store.members().length === 0 &&
            !props.store.loading(),
          children: (emptyScope) =>
            Card(
              emptyScope,
              {
                palette: props.palette,
                width: props.contentWidth,
                radius: fixed(RADIUS.card),
                outlined: fixed(true),
                style: fixed({ flexShrink: 0 }),
              },
              EmptyState(emptyScope, {
                icon: fixed('users'),
                title: fixed('这个分组还没有成员'),
                actionLabel: fixed('刷新'),
                onAction: () => props.store.refresh(),
                palette: props.palette,
                interactions: props.interactions,
                reduced: props.reduced,
              }),
            ),
        }),
        Show({
          when: props.appendFailure,
          children: (appendScope) =>
            RetryState(appendScope, {
              failure: props.appendFailure,
              onRetry: () => props.store.retry('append'),
              busy: props.store.appending,
              width: props.contentWidth,
              palette: props.palette,
              interactions: props.interactions,
              reduced: props.reduced,
              pressInScroll: true,
            }),
        }),
        Show({
          when: () =>
            props.initialFailure() === null &&
            props.appendFailure() === null &&
            props.store.members().length > 0 &&
            props.store.hasMore(),
          children: (_moreScope) =>
            Show({
              when: props.store.appending,
              fallback: (btnScope) =>
                Button(btnScope, {
                  variant: 'secondary',
                  label: fixed('加载更多'),
                  minHitHeight: HIT_TARGET_MIN,
                  pressInScroll: true,
                  palette: props.palette,
                  interactions: props.interactions,
                  reduced: props.reduced,
                  onClick: () => props.store.loadMore(),
                }),
              children: (loadingScope) =>
                Text(loadingScope, {
                  text: fixed('加载更多…'),
                  fontSize: fixed(TYPOGRAPHY.micro),
                  fontWeight: fixed(400),
                  color: () => color4f(props.palette().muted),
                  align: fixed('center'),
                  maxLines: fixed(1),
                }),
            }),
        }),
        Show({
          when: () =>
            props.initialFailure() === null &&
            props.appendFailure() === null &&
            props.store.members().length > 0 &&
            !props.store.hasMore(),
          children: (endScope) =>
            Text(endScope, {
              text: fixed('已经到底了'),
              fontSize: fixed(TYPOGRAPHY.micro),
              fontWeight: fixed(400),
              color: () => color4f(props.palette().muted),
              align: fixed('center'),
              maxLines: fixed(1),
            }),
        }),
      ),
  });
}
