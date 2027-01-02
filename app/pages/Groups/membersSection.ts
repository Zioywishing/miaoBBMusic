/**
 * Group member list section (`GroupsMembersSection`) for `Groups` in `'members'` mode.
 *
 * Renders a virtualized member list via `VirtualList` (with `primary: true`) +
 * `UserListRow`, supports pagination (`onEndReached` + explicit load-more CTA),
 * and integrates `RetryState` across initial, refresh, and append phases.
 */

import {
  For,
  LimNode,
  Show,
  computed,
  fixed,
  untrack,
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import {
  ClipScope,
  HitMode,
  taffy,
  type DrawOp,
  type TaffyStyle,
  type VisualSpec,
} from '@lim/ui-core';
import { A11yRole, useInteractive, type InteractionRegistry } from '@lim/signals-widgets';
import {
  Avatar,
  Button,
  Card,
  Column,
  EmptyState,
  PillButton,
  RetryState,
  Row,
  Skeleton,
  Text,
  VirtualList,
  type VirtualListController,
} from '../../components';
import type { LoadFailure } from '../../contracts/loadFailure';
import type { PageFrame } from '../../contracts/page';
import type { SpaceRelationUser } from '../../contracts/space';
import type { WindowSafeInsets } from '../../contracts/window';
import type { GroupsStore } from '../../stores/groups';
import { HIT_TARGET_MIN, RADIUS, TYPOGRAPHY, color4f, type ThemePalette } from '../../theme/tokens';
import { formatCount } from '../../utils/format';

const EMPTY_MEMBERS: readonly SpaceRelationUser[] = Object.freeze([]);
const SKELETON_ROWS: readonly number[] = Object.freeze([0, 1, 2, 3, 4]);
const MEMBER_ROW_HEIGHT = 65;
const MEMBER_GROUP_RADIUS = RADIUS.cover;

export interface GroupsMembersSectionProps {
  readonly store: GroupsStore;
  readonly width: Accessor<number>;
  readonly viewportHeight: Accessor<number>;
  readonly frame: Accessor<PageFrame>;
  readonly safeInsets?: Accessor<WindowSafeInsets> | undefined;
  readonly coarse?: Accessor<boolean> | undefined;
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

function buildGroupedMemberSliceVisual(
  palette: ThemePalette,
  width: number,
  height: number,
  radius: number,
  isFirst: boolean,
  isLast: boolean,
): VisualSpec {
  const w = Math.max(1, width);
  const h = Math.max(1, height);
  const r = Math.min(radius, w * 0.5, h * 0.5);
  const fillColor = color4f(palette.surface);
  const strokeColor = color4f(palette.line);

  if (isFirst && isLast) {
    return {
      shape: { kind: 'SelfRRect', radius: r },
      hit: HitMode.PassThroughSelf,
      underlay: [
        { op: 'shape', paint: { color: fillColor, antiAlias: true } },
        {
          op: 'shape',
          geometry: { kind: 'SelfRRect', radius: r, inset: 0.5 },
          paint: { style: 'Stroke', strokeWidth: 1, color: strokeColor, antiAlias: true },
        },
      ],
    };
  }

  if (isFirst) {
    const content: DrawOp[] = [
      {
        op: 'shape',
        geometry: { kind: 'RRect', rect: { x: 0, y: 0, width: w, height: h + r }, radius: r },
        paint: { color: fillColor, antiAlias: true },
      },
      {
        op: 'shape',
        geometry: {
          kind: 'RRect',
          rect: { x: 0.5, y: 0.5, width: Math.max(0, w - 1), height: h + r },
          radius: Math.max(0, r - 0.5),
        },
        paint: { style: 'Stroke', strokeWidth: 1, color: strokeColor, antiAlias: true },
      },
      {
        op: 'shape',
        geometry: { kind: 'Rect', rect: { x: 1, y: h - 1, width: Math.max(0, w - 2), height: 1 } },
        paint: { color: strokeColor, antiAlias: false },
      },
    ];
    return {
      shape: { kind: 'SelfBox' },
      clip: ClipScope.Content,
      hit: HitMode.PassThroughSelf,
      content,
    };
  }

  if (isLast) {
    const content: DrawOp[] = [
      {
        op: 'shape',
        geometry: { kind: 'RRect', rect: { x: 0, y: -r, width: w, height: h + r }, radius: r },
        paint: { color: fillColor, antiAlias: true },
      },
      {
        op: 'shape',
        geometry: {
          kind: 'RRect',
          rect: { x: 0.5, y: -r, width: Math.max(0, w - 1), height: h + r - 0.5 },
          radius: Math.max(0, r - 0.5),
        },
        paint: { style: 'Stroke', strokeWidth: 1, color: strokeColor, antiAlias: true },
      },
    ];
    return {
      shape: { kind: 'SelfBox' },
      clip: ClipScope.Content,
      hit: HitMode.PassThroughSelf,
      content,
    };
  }

  return {
    shape: { kind: 'SelfBox' },
    hit: HitMode.PassThroughSelf,
    underlay: [
      {
        op: 'shape',
        geometry: { kind: 'Rect', rect: { x: 0, y: 0, width: w, height: h } },
        paint: { color: fillColor, antiAlias: false },
      },
      {
        op: 'shape',
        geometry: { kind: 'Rect', rect: { x: 0, y: 0, width: 1, height: h } },
        paint: { color: strokeColor, antiAlias: false },
      },
      {
        op: 'shape',
        geometry: { kind: 'Rect', rect: { x: Math.max(0, w - 1), y: 0, width: 1, height: h } },
        paint: { color: strokeColor, antiAlias: false },
      },
      {
        op: 'shape',
        geometry: { kind: 'Rect', rect: { x: 1, y: h - 1, width: Math.max(0, w - 2), height: 1 } },
        paint: { color: strokeColor, antiAlias: false },
      },
    ],
  };
}

function MemberStatusPill(
  scope: Scope,
  props: {
    readonly label: Accessor<string>;
    readonly height: Accessor<number>;
    readonly palette: Accessor<ThemePalette>;
  },
): LimChild {
  const t = taffy();
  return LimNode(
    {
      style: computed<TaffyStyle>(() => ({
        display: t.Display.Flex,
        flexDirection: t.FlexDirection.Row,
        alignItems: t.AlignItems.Center,
        justifyContent: t.JustifyContent.Center,
        flexShrink: 0,
        size: { height: t.Dimension.length(props.height()) },
        padding: {
          left: t.LengthPercentage.length(11),
          right: t.LengthPercentage.length(11),
        },
      })),
      visual: (): VisualSpec => {
        const p = props.palette();
        return {
          shape: { kind: 'SelfRRect', radius: RADIUS.pill },
          hit: HitMode.IgnoreSubtree,
          underlay: [
            { op: 'shape', paint: { color: color4f(p.soft), antiAlias: true } },
            {
              op: 'shape',
              geometry: { kind: 'SelfRRect', radius: RADIUS.pill, inset: 0.5 },
              paint: { style: 'Stroke', strokeWidth: 1, color: color4f(p.line), antiAlias: true },
            },
          ],
        };
      },
    },
    Text(scope, {
      text: props.label,
      fontSize: fixed(12),
      fontWeight: fixed(600),
      color: () => color4f(props.palette().secondary),
      maxLines: fixed(1),
    }),
  );
}

function MemberGroupRow(
  scope: Scope,
  props: {
    readonly user: Accessor<SpaceRelationUser>;
    readonly isFirst: Accessor<boolean>;
    readonly isLast: Accessor<boolean>;
    readonly rowWidth: Accessor<number>;
    readonly narrow: Accessor<boolean>;
    readonly coarse: Accessor<boolean>;
    readonly store: GroupsStore;
    readonly palette: Accessor<ThemePalette>;
    readonly reduced: Accessor<boolean>;
    readonly interactions: InteractionRegistry;
  },
): LimChild {
  const t = taffy();
  const avatarSide = computed(() => (props.narrow() ? 36 : 40));
  const pillHeight = computed(() => (props.coarse() ? HIT_TARGET_MIN : 34));

  const identityInteractive = useInteractive(scope, props.interactions, {
    onClick: () => props.store.openUser(untrack(props.user).mid),
    trackPress: true,
    trackHover: true,
    pressInScroll: true,
    a11y: () => ({
      role: A11yRole.Button,
      label: props.user().name || '用户',
    }),
  });

  return LimNode(
    {
      style: computed<TaffyStyle>(() => ({
        display: t.Display.Flex,
        flexDirection: t.FlexDirection.Row,
        alignItems: t.AlignItems.Center,
        flexShrink: 0,
        size: {
          width: t.Dimension.length(props.rowWidth()),
          height: t.Dimension.length(MEMBER_ROW_HEIGHT),
        },
        padding: {
          left: t.LengthPercentage.length(16),
          right: t.LengthPercentage.length(16),
          top: t.LengthPercentage.length(10),
          bottom: t.LengthPercentage.length(10),
        },
        gap: { width: t.LengthPercentage.length(10) },
      })),
      visual: () =>
        buildGroupedMemberSliceVisual(
          props.palette(),
          props.rowWidth(),
          MEMBER_ROW_HEIGHT,
          MEMBER_GROUP_RADIUS,
          props.isFirst(),
          props.isLast(),
        ),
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
          gap: { width: t.LengthPercentage.length(12) },
        }),
        visual: () => ({
          hit: HitMode.Auto,
          ...(identityInteractive.pressed() ? { layer: { opacity: 0.72 } } : {}),
        }),
        attach: identityInteractive.attach,
      },
      Avatar(scope, {
        assetKey: () => props.user().avatarAsset,
        name: () => props.user().name,
        variant: fixed('initial'),
        size: avatarSide,
        palette: props.palette,
      }),
      Column(
        scope,
        { gap: 2, grow: 1, shrink: 1, minWidth: 0 },
        Text(scope, {
          text: () => props.user().name,
          fontSize: fixed(14),
          fontWeight: fixed(600),
          lineHeight: fixed(19),
          maxLines: fixed(1),
          ellipsis: fixed(true),
          color: () => color4f(props.palette().ink),
        }),
        Show({
          when: () => {
            const sign = props.user().sign.trim();
            return sign.length > 0 ? sign : null;
          },
          children: (subScope, subAcc) =>
            Text(subScope, {
              text: subAcc,
              fontSize: fixed(12),
              fontWeight: fixed(400),
              lineHeight: fixed(17),
              maxLines: fixed(1),
              ellipsis: fixed(true),
              color: () => color4f(props.palette().muted),
            }),
        }),
      ),
    ),
    Row(
      scope,
      {
        align: 'center',
        gap: 8,
        shrink: 0,
        visual: fixed({ hit: HitMode.PassThroughSelf }),
      },
      Show({
        when: () => {
          const cur = props.user();
          if (cur.isSelf) return null;
          if (cur.mutual) return '互相关注';
          if (cur.following) return '已关注';
          return null;
        },
        children: (statusScope, label) =>
          MemberStatusPill(statusScope, {
            label,
            height: pillHeight,
            palette: props.palette,
          }),
      }),
      Show({
        when: () => !props.user().isSelf,
        children: (btnScope) =>
          PillButton(btnScope, {
            label: fixed('设置分组'),
            variant: fixed('soft'),
            height: pillHeight,
            hitHeight: fixed(HIT_TARGET_MIN),
            fontSize: fixed(12),
            paddingX: fixed(11),
            disabled: props.store.pending,
            palette: props.palette,
            reduced: props.reduced,
            interactions: props.interactions,
            onClick: () => props.store.openAssign(untrack(props.user).mid),
          }),
      }),
    ),
  );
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
      radius: fixed(MEMBER_GROUP_RADIUS),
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
  const coarse = computed(() => props.coarse?.() === true);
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
    contentWidth: props.contentWidth,
    items: visibleMembers,
    keyOf: (user) => user.mid,
    fixedItemHeight: MEMBER_ROW_HEIGHT,
    primary: true,
    width: props.width,
    viewportHeight: props.viewportHeight,
    gap: 0,
    overscan: 3,
    ...(initialOffset > 0 ? { initialOffset } : {}),
    padding: computed(() => {
      const safe = props.safeInsets?.();
      return {
        top: Math.max(props.frame().y, safe?.top ?? 0) + 12,
        left: props.leftPad(),
        right: props.rightPad(),
        bottom: Math.max(props.frame().bottom, safe?.bottom ?? 0) + 24,
      };
    }),
    onEndReached: () => props.store.loadMore(),
    onController: props.onListController,
    header: (headerScope) =>
      Column(
        headerScope,
        {
          width: props.contentWidth,
          gap: 12,
          padding: { bottom: 10 },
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
    renderItem: (itemScope, user, idxAcc) =>
      MemberGroupRow(itemScope, {
        user,
        isFirst: () => idxAcc() === 0,
        isLast: () => idxAcc() + 1 >= visibleMembers().length,
        rowWidth: props.contentWidth,
        narrow: props.narrow,
        coarse,
        store: props.store,
        palette: props.palette,
        reduced: props.reduced,
        interactions: props.interactions,
      }),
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
