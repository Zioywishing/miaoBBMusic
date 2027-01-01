/**
 * User tag assignment section (`GroupsAssignmentSection`) for `Groups` in `'assignment'` mode.
 *
 * Only mounts switches and submit controls when `store.matchingGroup()` holds for the
 * addressed target user, enforces mutual exclusivity with default group (`"0"`) via
 * `GroupsStore`, and keeps every interactive hit target `>= 44 dp`.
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
  Card,
  Column,
  Divider,
  EmptyState,
  PillButton,
  Row,
  Skeleton,
  Switch,
  Text,
} from '../../components';
import type { FollowGroupItem } from '../../contracts/groups';
import type { GroupsStore } from '../../stores/groups';
import { HIT_TARGET_MIN, RADIUS, color4f, type ThemePalette } from '../../theme/tokens';
import { formatCount } from '../../utils/format';

const SKELETON_ROWS: readonly number[] = Object.freeze([0, 1, 2, 3]);

export interface GroupsAssignmentSectionProps {
  readonly store: GroupsStore;
  readonly contentWidth: Accessor<number>;
  readonly coarse?: Accessor<boolean> | undefined;
  readonly palette: Accessor<ThemePalette>;
  readonly reduced: Accessor<boolean>;
  readonly interactions: InteractionRegistry;
}

function buildAssignmentSkeleton(
  scope: Scope,
  contentWidth: Accessor<number>,
  palette: Accessor<ThemePalette>,
): LimChild {
  const softColor = computed(() => color4f(palette().soft));
  return Column(
    scope,
    { width: contentWidth, gap: 16, shrink: 0, visual: fixed({ hit: HitMode.IgnoreSubtree }) },
    Card(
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
            { width: '100%', shrink: 0 },
            Show({
              when: () => idx() > 0,
              children: (divScope) => Divider(divScope, { palette }),
            }),
            Row(
              rowScope,
              {
                width: '100%',
                align: 'center',
                justify: 'between',
                padding: { left: 18, right: 18, top: 16, bottom: 16 },
                shrink: 0,
              },
              Skeleton(rowScope, {
                width: fixed(116),
                height: fixed(14),
                radius: fixed(6),
                color: softColor,
              }),
              Skeleton(rowScope, {
                width: fixed(40),
                height: fixed(22),
                radius: fixed(11),
                color: softColor,
              }),
            ),
          ),
      }),
    ),
    Row(
      scope,
      { align: 'center', gap: 10, shrink: 0 },
      Skeleton(scope, {
        width: fixed(96),
        height: fixed(HIT_TARGET_MIN),
        radius: fixed(HIT_TARGET_MIN * 0.5),
        color: softColor,
      }),
      Skeleton(scope, {
        width: fixed(84),
        height: fixed(HIT_TARGET_MIN),
        radius: fixed(HIT_TARGET_MIN * 0.5),
        color: softColor,
      }),
    ),
  );
}

function AssignmentTagRow(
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
  const checked = computed<boolean>(() => props.store.selectedTagIds().includes(props.tag().tagId));

  const labelInteractive = useInteractive(scope, props.interactions, {
    onClick: () => {
      if (!untrack(props.store.pending)) {
        props.store.toggleAssignTag(untrack(props.tag).tagId);
      }
    },
    trackPress: true,
    trackHover: true,
    pressInScroll: true,
    a11y: () => ({
      role: A11yRole.Switch,
      label: props.tag().name || '分组',
      toggled: checked(),
      disabled: props.store.pending(),
    }),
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
        gap: 12,
        padding: { left: 18, right: 12, top: 6, bottom: 6 },
        shrink: 0,
        style: () => ({ minSize: { height: t.Dimension.length(props.coarse() ? 56 : 52) } }),
        visual: fixed({ hit: HitMode.PassThroughSelf }),
      },
      LimNode(
        {
          style: fixed<TaffyStyle>({
            display: t.Display.Flex,
            flexDirection: t.FlexDirection.Column,
            justifyContent: t.JustifyContent.Center,
            flexGrow: 1,
            flexShrink: 1,
            minSize: {
              width: t.Dimension.length(0),
              height: t.Dimension.length(HIT_TARGET_MIN),
            },
            gap: { height: t.LengthPercentage.length(2) },
          }),
          visual: () => ({
            hit: HitMode.Auto,
            ...(labelInteractive.pressed() ? { layer: { opacity: 0.72 } } : {}),
          }),
          attach: labelInteractive.attach,
        },
        Text(scope, {
          text: () => props.tag().name,
          fontSize: fixed(14),
          fontWeight: fixed(600),
          lineHeight: fixed(20),
          color: () => color4f(props.palette().ink),
          maxLines: fixed(1),
          ellipsis: fixed(true),
        }),
        Text(scope, {
          text: () => `${formatCount(props.tag().count, { trimZero: true })} 人`,
          fontSize: fixed(12),
          fontWeight: fixed(400),
          lineHeight: fixed(16),
          color: () => color4f(props.palette().muted),
          maxLines: fixed(1),
          ellipsis: fixed(true),
        }),
      ),
      Switch(scope, {
        checked,
        disabled: props.store.pending,
        palette: props.palette,
        interactions: props.interactions,
        reduced: props.reduced,
        pressInScroll: true,
        a11yLabel: () => props.tag().name,
        onChange: () => props.store.toggleAssignTag(untrack(props.tag).tagId),
      }),
    ),
  );
}

export function GroupsAssignmentSection(
  scope: Scope,
  props: GroupsAssignmentSectionProps,
): LimChild {
  const coarse = computed(() => props.coarse?.() === true);
  const actionHeight = computed(() => (coarse() ? HIT_TARGET_MIN : 38));
  const headingText = computed<string>(() => {
    const name = props.store.targetName().trim();
    return name.length > 0 ? `设置分组 · ${name}` : '设置分组';
  });

  return Column(
    scope,
    {
      width: props.contentWidth,
      gap: 16,
      shrink: 0,
      visual: fixed({ hit: HitMode.PassThroughSelf }),
    },
    Column(
      scope,
      { width: props.contentWidth, gap: 4, shrink: 0 },
      Text(scope, {
        text: headingText,
        fontSize: fixed(17),
        fontWeight: fixed(600),
        lineHeight: fixed(24),
        color: () => color4f(props.palette().ink),
        maxLines: fixed(1),
        ellipsis: fixed(true),
      }),
      Text(scope, {
        text: fixed('选择要加入的分组，默认分组与其他分组互斥'),
        fontSize: fixed(12.5),
        fontWeight: fixed(400),
        lineHeight: fixed(18),
        color: () => color4f(props.palette().muted),
        maxLines: fixed(2),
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
                title: fixed('暂无可用分组'),
                actionLabel: fixed('新建分组'),
                onAction: () => props.store.promptCreateGroup(),
                palette: props.palette,
                interactions: props.interactions,
                reduced: props.reduced,
              }),
            ),
          children: (skelScope) =>
            buildAssignmentSkeleton(skelScope, props.contentWidth, props.palette),
        }),
      children: () =>
        Show({
          when: props.store.matchingGroup,
          fallback: (_waitScope) =>
            Show({
              when: props.store.loading,
              children: (skelScope) =>
                buildAssignmentSkeleton(skelScope, props.contentWidth, props.palette),
            }),
          children: (matchScope) =>
            Column(
              matchScope,
              {
                width: props.contentWidth,
                gap: 16,
                shrink: 0,
                visual: fixed({ hit: HitMode.PassThroughSelf }),
              },
              Card(
                matchScope,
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
                    AssignmentTagRow(rowScope, {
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
              Row(
                matchScope,
                {
                  width: props.contentWidth,
                  align: 'center',
                  gap: 10,
                  wrap: true,
                  shrink: 0,
                  visual: fixed({ hit: HitMode.PassThroughSelf }),
                },
                PillButton(matchScope, {
                  variant: fixed('soft'),
                  label: fixed('新建分组'),
                  height: actionHeight,
                  hitHeight: fixed(HIT_TARGET_MIN),
                  minWidth: fixed(92),
                  paddingX: fixed(16),
                  fontSize: fixed(13),
                  disabled: props.store.pending,
                  pressInScroll: true,
                  palette: props.palette,
                  interactions: props.interactions,
                  reduced: props.reduced,
                  onClick: () => props.store.promptCreateGroup(),
                }),
                Show({
                  when: props.store.dirty,
                  fallback: (doneScope) =>
                    PillButton(doneScope, {
                      variant: fixed('soft'),
                      label: fixed('完成'),
                      height: actionHeight,
                      hitHeight: fixed(HIT_TARGET_MIN),
                      minWidth: fixed(84),
                      paddingX: fixed(16),
                      fontSize: fixed(13),
                      pressInScroll: true,
                      palette: props.palette,
                      interactions: props.interactions,
                      reduced: props.reduced,
                      onClick: () => props.store.back(),
                    }),
                  children: (dirtyScope) =>
                    Row(
                      dirtyScope,
                      {
                        align: 'center',
                        gap: 10,
                        shrink: 0,
                        visual: fixed({ hit: HitMode.PassThroughSelf }),
                      },
                      PillButton(dirtyScope, {
                        variant: fixed('filled'),
                        label: fixed('保存'),
                        height: actionHeight,
                        hitHeight: fixed(HIT_TARGET_MIN),
                        minWidth: fixed(88),
                        paddingX: fixed(16),
                        fontSize: fixed(13),
                        disabled: props.store.pending,
                        pressInScroll: true,
                        palette: props.palette,
                        interactions: props.interactions,
                        reduced: props.reduced,
                        onClick: () => props.store.submitAssignTags(),
                      }),
                      PillButton(dirtyScope, {
                        variant: fixed('soft'),
                        label: fixed('取消'),
                        height: actionHeight,
                        hitHeight: fixed(HIT_TARGET_MIN),
                        minWidth: fixed(80),
                        paddingX: fixed(16),
                        fontSize: fixed(13),
                        disabled: props.store.pending,
                        pressInScroll: true,
                        palette: props.palette,
                        interactions: props.interactions,
                        reduced: props.reduced,
                        onClick: () => props.store.resetAssignDraft(),
                      }),
                    ),
                }),
              ),
            ),
        }),
    }),
  );
}
