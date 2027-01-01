/**
 * Group list section (`GroupsTagListSection`) for `Groups` in `'list'` mode.
 *
 * Renders the create-group CTA, system & custom follow groups card with
 * rename/delete controls (custom `editable` tags only), skeleton placeholders,
 * and empty state. All interactive hit targets are `>= 44 dp`.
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
import { HitMode, taffy, type TaffyStyle } from '@lim/ui-core';
import { A11yRole, useInteractive, type InteractionRegistry } from '@lim/signals-widgets';
import {
  Button,
  Card,
  Column,
  Divider,
  EmptyState,
  Icon,
  PillButton,
  Row,
  Skeleton,
  Text,
} from '../../components';
import type { FollowGroupItem } from '../../contracts/groups';
import type { GroupsStore } from '../../stores/groups';
import { HIT_TARGET_MIN, RADIUS, color4f, type ThemePalette } from '../../theme/tokens';
import { formatCount } from '../../utils/format';

const SKELETON_ROWS: readonly number[] = Object.freeze([0, 1, 2, 3]);

export interface GroupsTagListSectionProps {
  readonly store: GroupsStore;
  readonly contentWidth: Accessor<number>;
  readonly coarse?: Accessor<boolean> | undefined;
  readonly palette: Accessor<ThemePalette>;
  readonly reduced: Accessor<boolean>;
  readonly interactions: InteractionRegistry;
}

function isEditableGroupTag(tagId: string): boolean {
  const n = Number(tagId);
  return Number.isFinite(n) && n > 0;
}

function formatGroupMeta(tag: FollowGroupItem): string {
  const countLabel = `${formatCount(tag.count, { trimZero: true })} 人`;
  const tip = tag.tip.trim();
  return tip.length > 0 ? `${countLabel} · ${tip}` : countLabel;
}

function buildTagsSkeleton(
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
      radius: fixed(RADIUS.cover),
      outlined: fixed(true),
      style: fixed({ flexShrink: 0 }),
    },
    For({
      each: () => SKELETON_ROWS,
      key: (idx) => idx,
      children: (rowScope, idx) =>
        Column(
          rowScope,
          { width: '100%', shrink: 0, visual: fixed({ hit: HitMode.IgnoreSubtree }) },
          Show({
            when: () => idx() > 0,
            children: (divScope) => Divider(divScope, { palette }),
          }),
          Row(
            rowScope,
            {
              width: '100%',
              align: 'center',
              gap: 12,
              padding: { left: 16, right: 16, top: 14, bottom: 14 },
              shrink: 0,
            },
            Skeleton(rowScope, {
              width: fixed(36),
              height: fixed(36),
              radius: fixed(18),
              color: softColor,
            }),
            Column(
              rowScope,
              { gap: 6, grow: 1 },
              Skeleton(rowScope, {
                width: fixed(116),
                height: fixed(14),
                radius: fixed(6),
                color: softColor,
              }),
              Skeleton(rowScope, {
                width: fixed(72),
                height: fixed(11),
                radius: fixed(5),
                color: softColor,
              }),
            ),
          ),
        ),
    }),
  );
}

function GroupTagRow(
  scope: Scope,
  props: {
    readonly tag: Accessor<FollowGroupItem>;
    readonly showDivider: Accessor<boolean>;
    readonly coarse: Accessor<boolean>;
    readonly store: GroupsStore;
    readonly palette: Accessor<ThemePalette>;
    readonly reduced: Accessor<boolean>;
    readonly interactions: InteractionRegistry;
  },
): LimChild {
  const t = taffy();

  const bodyInteractive = useInteractive(scope, props.interactions, {
    onClick: () => props.store.openGroup(untrack(props.tag).tagId),
    trackPress: true,
    trackHover: true,
    pressInScroll: true,
    a11y: () => ({
      role: A11yRole.Button,
      label: props.tag().name || '关注分组',
    }),
  });

  const badgeStyle = fixed<TaffyStyle>({
    display: t.Display.Flex,
    alignItems: t.AlignItems.Center,
    justifyContent: t.JustifyContent.Center,
    flexShrink: 0,
    size: {
      width: t.Dimension.length(36),
      height: t.Dimension.length(36),
    },
  });

  return Column(
    scope,
    { width: '100%', shrink: 0, visual: fixed({ hit: HitMode.PassThroughSelf }) },
    Show({
      when: props.showDivider,
      children: (divScope) => Divider(divScope, { palette: props.palette }),
    }),
    Row(
      scope,
      {
        width: '100%',
        align: 'center',
        gap: 8,
        padding: { left: 16, right: 16, top: 10, bottom: 10 },
        shrink: 0,
        style: () => ({ minSize: { height: t.Dimension.length(props.coarse() ? 68 : 62) } }),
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
            gap: { width: t.LengthPercentage.length(12) },
          }),
          visual: () => ({
            hit: HitMode.Auto,
            ...(bodyInteractive.pressed() ? { layer: { opacity: 0.72 } } : {}),
          }),
          attach: bodyInteractive.attach,
        },
        LimNode(
          {
            style: badgeStyle,
            visual: () => ({
              shape: { kind: 'SelfRRect', radius: 18 },
              hit: HitMode.IgnoreSubtree,
              underlay: [
                { op: 'shape', paint: { color: color4f(props.palette().soft), antiAlias: true } },
              ],
            }),
          },
          Icon(scope, {
            name: fixed('folder-plus'),
            size: fixed(16),
            color: () => color4f(props.palette().secondary),
          }),
        ),
        Column(
          scope,
          { gap: 3, grow: 1, shrink: 1, minWidth: 0 },
          Text(scope, {
            text: () => props.tag().name,
            fontSize: fixed(14.5),
            fontWeight: fixed(600),
            lineHeight: fixed(20),
            color: () => color4f(props.palette().ink),
            maxLines: fixed(1),
            ellipsis: fixed(true),
          }),
          Text(scope, {
            text: () => formatGroupMeta(props.tag()),
            fontSize: fixed(12),
            fontWeight: fixed(400),
            lineHeight: fixed(17),
            color: () => color4f(props.palette().muted),
            maxLines: fixed(1),
            ellipsis: fixed(true),
          }),
        ),
      ),
      Show({
        when: () => isEditableGroupTag(props.tag().tagId),
        fallback: (chevScope) =>
          Icon(chevScope, {
            name: fixed('chevron'),
            size: fixed(16),
            color: () => color4f(props.palette().muted),
          }),
        children: (actionsScope) =>
          Row(
            actionsScope,
            {
              align: 'center',
              gap: 8,
              shrink: 0,
              visual: fixed({ hit: HitMode.PassThroughSelf }),
            },
            PillButton(actionsScope, {
              label: fixed('重命名'),
              variant: fixed('soft'),
              height: () => (props.coarse() ? HIT_TARGET_MIN : 32),
              hitHeight: fixed(HIT_TARGET_MIN),
              fontSize: fixed(12),
              paddingX: fixed(11),
              disabled: props.store.pending,
              palette: props.palette,
              reduced: props.reduced,
              interactions: props.interactions,
              onClick: () => {
                const cur = untrack(props.tag);
                props.store.promptRenameGroup(cur.tagId, cur.name);
              },
            }),
            PillButton(actionsScope, {
              label: fixed('删除'),
              variant: fixed('danger'),
              height: () => (props.coarse() ? HIT_TARGET_MIN : 32),
              hitHeight: fixed(HIT_TARGET_MIN),
              fontSize: fixed(12),
              paddingX: fixed(11),
              disabled: props.store.pending,
              palette: props.palette,
              reduced: props.reduced,
              interactions: props.interactions,
              onClick: () => {
                const cur = untrack(props.tag);
                props.store.confirmDeleteGroup(cur.tagId, cur.name);
              },
            }),
          ),
      }),
    ),
  );
}

export function GroupsTagListSection(scope: Scope, props: GroupsTagListSectionProps): LimChild {
  const coarse = computed(() => props.coarse?.() === true);

  return Column(
    scope,
    {
      width: props.contentWidth,
      gap: 16,
      shrink: 0,
      visual: fixed({ hit: HitMode.PassThroughSelf }),
    },
    Row(
      scope,
      {
        width: props.contentWidth,
        align: 'center',
        justify: 'start',
        shrink: 0,
        visual: fixed({ hit: HitMode.PassThroughSelf }),
      },
      Button(scope, {
        variant: 'primary',
        label: fixed('新建分组'),
        minHitHeight: HIT_TARGET_MIN,
        visualHeight: () => (coarse() ? HIT_TARGET_MIN : 38),
        disabled: props.store.pending,
        pressInScroll: true,
        palette: props.palette,
        interactions: props.interactions,
        reduced: props.reduced,
        onClick: () => props.store.promptCreateGroup(),
      }),
    ),
    Show({
      when: () => props.store.tags().length > 0,
      fallback: () =>
        Show({
          when: props.store.loading,
          fallback: (emptyScope) =>
            Card(
              emptyScope,
              {
                palette: props.palette,
                width: props.contentWidth,
                radius: fixed(RADIUS.cover),
                outlined: fixed(true),
                style: fixed({ flexShrink: 0 }),
              },
              EmptyState(emptyScope, {
                icon: fixed('folder'),
                title: fixed('暂无关注分组'),
                actionLabel: fixed('新建分组'),
                onAction: () => props.store.promptCreateGroup(),
                palette: props.palette,
                interactions: props.interactions,
                reduced: props.reduced,
              }),
            ),
          children: (skelScope) => buildTagsSkeleton(skelScope, props.contentWidth, props.palette),
        }),
      children: (listScope) =>
        Card(
          listScope,
          {
            palette: props.palette,
            width: props.contentWidth,
            radius: fixed(RADIUS.cover),
            outlined: fixed(true),
            style: fixed({ flexShrink: 0 }),
          },
          For({
            each: props.store.tags,
            key: (tag) => tag.tagId,
            children: (rowScope, tag, index) =>
              GroupTagRow(rowScope, {
                tag,
                showDivider: () => index() > 0,
                coarse,
                store: props.store,
                palette: props.palette,
                reduced: props.reduced,
                interactions: props.interactions,
              }),
          }),
        ),
    }),
  );
}
