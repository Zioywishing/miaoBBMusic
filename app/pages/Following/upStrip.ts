/**
 * Horizontal followed-creators filter rail (`FollowingUpStrip`) for the `Following` page.
 *
 * Keeps equal-height layout slots while portal data loads, preserves horizontal scroll
 * offset across feed tab switches, highlights active selection, live rings/dots, and
 * unread update dots, and enforces `>= 44 dp` hit targets on every item.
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
  HitMode,
  taffy,
  type DrawOp,
  type NodeShape,
  type TaffyStyle,
  type VisualSpec,
} from '@lim/ui-core';
import { A11yRole, useInteractive, type InteractionRegistry } from '@lim/signals-widgets';
import { Avatar, Column, Icon, Row, ScrollView, Skeleton, Text } from '../../components';
import type { PortalCreatorProjection } from '../../contracts/following';
import type { ScrollControllerHandle } from '../../native/scroll';
import { HIT_TARGET_MIN, color4f, type ThemePalette } from '../../theme/tokens';

export const UP_STRIP_MOBILE_HEIGHT = 84;
export const UP_STRIP_DESKTOP_HEIGHT = 88;
export const UP_STRIP_MOBILE_ITEM_WIDTH = 64;
export const UP_STRIP_DESKTOP_ITEM_WIDTH = 72;
export const UP_STRIP_MOBILE_AVATAR_SIZE = 44;
export const UP_STRIP_DESKTOP_AVATAR_SIZE = 48;

const LIVE_DOT_LIGHT = '#dc3545';
const LIVE_DOT_DARK = '#fb5a7a';
const SKELETON_COUNT = 6;
const SKELETON_KEYS: readonly number[] = Object.freeze(
  Array.from({ length: SKELETON_COUNT }, (_, i) => i),
);

export interface FollowingUpStripProps {
  readonly creators: Accessor<readonly PortalCreatorProjection[]>;
  readonly activeHostMid: Accessor<string>;
  readonly portalLoading: Accessor<boolean>;
  readonly width: Accessor<number>;
  readonly narrow: Accessor<boolean>;
  readonly palette: Accessor<ThemePalette>;
  readonly reduced: Accessor<boolean>;
  readonly interactions: InteractionRegistry;
  readonly onSelectCreator: (hostMid: string) => void;
  readonly onOpenAuthor?: ((mid: string) => void) | undefined;
  readonly onScrollController?: ((ctrl: ScrollControllerHandle) => void) | undefined;
}

export function upStripHeight(narrow: boolean): number {
  return narrow ? UP_STRIP_MOBILE_HEIGHT : UP_STRIP_DESKTOP_HEIGHT;
}

function liveIndicatorHex(palette: ThemePalette): string {
  return palette.dark ? LIVE_DOT_DARK : LIVE_DOT_LIGHT;
}

interface AllCreatorsItemProps {
  readonly active: Accessor<boolean>;
  readonly itemWidth: Accessor<number>;
  readonly avatarSize: Accessor<number>;
  readonly height: Accessor<number>;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly onPress: () => void;
}

function AllCreatorsItem(scope: Scope, props: AllCreatorsItemProps): LimChild {
  const t = taffy();

  const interactive = useInteractive(scope, props.interactions, {
    onClick: () => props.onPress(),
    trackPress: true,
    trackHover: true,
    pressInScroll: true,
    a11y: () => ({
      role: A11yRole.Button,
      label: '全部关注',
      selected: props.active(),
    }),
  });

  const itemStyle = computed<TaffyStyle>(() => ({
    display: t.Display.Flex,
    flexDirection: t.FlexDirection.Column,
    alignItems: t.AlignItems.Center,
    justifyContent: t.JustifyContent.Center,
    flexShrink: 0,
    gap: { height: t.LengthPercentage.length(6) },
    size: {
      width: t.Dimension.length(Math.max(HIT_TARGET_MIN, props.itemWidth())),
      height: t.Dimension.length(Math.max(HIT_TARGET_MIN, props.height())),
    },
  }));

  const circleStyle = computed<TaffyStyle>(() => {
    const side = props.avatarSize();
    return {
      display: t.Display.Flex,
      alignItems: t.AlignItems.Center,
      justifyContent: t.JustifyContent.Center,
      flexShrink: 0,
      size: {
        width: t.Dimension.length(side),
        height: t.Dimension.length(side),
      },
    };
  });

  const circleVisual = (): VisualSpec => {
    const p = props.palette();
    const side = props.avatarSize();
    const radius = side * 0.5;
    const isActive = props.active();
    const shape: NodeShape = { kind: 'SelfRRect', radius };
    const underlay: DrawOp[] = [
      {
        op: 'shape',
        paint: { color: color4f(isActive ? p.cta : p.soft), antiAlias: true },
      },
    ];
    if (!isActive) {
      underlay.push({
        op: 'shape',
        geometry: { kind: 'SelfRRect', radius, inset: 0.5 },
        paint: {
          style: 'Stroke',
          strokeWidth: 1,
          color: color4f(p.line),
          antiAlias: true,
        },
      });
    }
    return {
      shape,
      hit: HitMode.IgnoreSubtree,
      underlay,
    };
  };

  return LimNode(
    {
      style: itemStyle,
      visual: () => ({
        hit: HitMode.Auto,
        ...(interactive.pressed() ? { layer: { opacity: 0.76 } } : {}),
      }),
      attach: interactive.attach,
    },
    LimNode(
      {
        style: circleStyle,
        visual: circleVisual,
      },
      Icon(scope, {
        name: fixed('layout-grid'),
        size: fixed(20),
        color: () => color4f(props.active() ? props.palette().onCta : props.palette().ink),
      }),
    ),
    Text(scope, {
      text: fixed('全部关注'),
      fontSize: fixed(12),
      fontWeight: () => (props.active() ? 600 : 400),
      lineHeight: fixed(16),
      color: () => color4f(props.active() ? props.palette().ink : props.palette().muted),
      align: fixed('center'),
      maxLines: fixed(1),
      ellipsis: fixed(true),
      maxWidth: props.itemWidth,
    }),
  );
}

interface CreatorItemProps {
  readonly creator: Accessor<PortalCreatorProjection>;
  readonly active: Accessor<boolean>;
  readonly itemWidth: Accessor<number>;
  readonly avatarSize: Accessor<number>;
  readonly height: Accessor<number>;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly onSelect: () => void;
  readonly onOpenAuthor?: (() => void) | undefined;
}

function CreatorStripItem(scope: Scope, props: CreatorItemProps): LimChild {
  const t = taffy();

  const interactive = useInteractive(scope, props.interactions, {
    onClick: () => props.onSelect(),
    ...(props.onOpenAuthor !== undefined
      ? {
          onContextMenu: () => props.onOpenAuthor?.(),
          onLongPress: () => props.onOpenAuthor?.(),
        }
      : {}),
    trackPress: true,
    trackHover: true,
    pressInScroll: true,
    a11y: () => {
      const cur = props.creator();
      return {
        role: A11yRole.Button,
        label: cur.isLive ? `${cur.name} 直播中` : cur.name || '关注 UP 主',
        selected: props.active(),
      };
    },
  });

  const itemStyle = computed<TaffyStyle>(() => ({
    display: t.Display.Flex,
    flexDirection: t.FlexDirection.Column,
    alignItems: t.AlignItems.Center,
    justifyContent: t.JustifyContent.Center,
    flexShrink: 0,
    gap: { height: t.LengthPercentage.length(6) },
    size: {
      width: t.Dimension.length(Math.max(HIT_TARGET_MIN, props.itemWidth())),
      height: t.Dimension.length(Math.max(HIT_TARGET_MIN, props.height())),
    },
  }));

  const ringFrameSize = computed(() => props.avatarSize() + 4);

  const ringWrapperStyle = computed<TaffyStyle>(() => {
    const outer = ringFrameSize();
    return {
      display: t.Display.Flex,
      position: t.Position.Relative,
      alignItems: t.AlignItems.Center,
      justifyContent: t.JustifyContent.Center,
      flexShrink: 0,
      size: {
        width: t.Dimension.length(outer),
        height: t.Dimension.length(outer),
      },
    };
  });

  const ringVisual = (): VisualSpec => {
    const p = props.palette();
    const outer = ringFrameSize();
    const radius = outer * 0.5;
    const cur = props.creator();
    const isActive = props.active();
    const overlay: DrawOp[] = [];
    if (isActive) {
      overlay.push({
        op: 'shape',
        geometry: { kind: 'SelfRRect', radius, inset: 1 },
        paint: {
          style: 'Stroke',
          strokeWidth: 2,
          color: color4f(p.accent),
          antiAlias: true,
        },
      });
    } else if (cur.isLive) {
      overlay.push({
        op: 'shape',
        geometry: { kind: 'SelfRRect', radius, inset: 1 },
        paint: {
          style: 'Stroke',
          strokeWidth: 2,
          color: color4f(liveIndicatorHex(p)),
          antiAlias: true,
        },
      });
    }
    return {
      shape: { kind: 'SelfRRect', radius },
      hit: HitMode.IgnoreSubtree,
      ...(overlay.length > 0 ? { overlay } : {}),
    };
  };

  return LimNode(
    {
      style: itemStyle,
      visual: () => ({
        hit: HitMode.Auto,
        ...(interactive.pressed() ? { layer: { opacity: 0.76 } } : {}),
      }),
      attach: interactive.attach,
    },
    LimNode(
      {
        style: ringWrapperStyle,
        visual: ringVisual,
      },
      Avatar(scope, {
        size: props.avatarSize,
        assetKey: () => props.creator().avatarAsset,
        name: () => props.creator().name,
        variant: fixed('creator'),
        palette: props.palette,
      }),
      Show({
        when: () => props.creator().isLive,
        children: () =>
          LimNode({
            style: fixed<TaffyStyle>({
              position: t.Position.Absolute,
              inset: {
                right: t.LengthPercentageAuto.length(0),
                bottom: t.LengthPercentageAuto.length(0),
              },
              size: {
                width: t.Dimension.length(12),
                height: t.Dimension.length(12),
              },
            }),
            visual: () => {
              const p = props.palette();
              return {
                shape: { kind: 'SelfRRect', radius: 6 },
                hit: HitMode.IgnoreSubtree,
                underlay: [
                  { op: 'shape', paint: { color: color4f(p.bg), antiAlias: true } },
                  {
                    op: 'shape',
                    geometry: { kind: 'SelfRRect', radius: 4, inset: 2 },
                    paint: { color: color4f(liveIndicatorHex(p)), antiAlias: true },
                  },
                ],
              };
            },
          }),
      }),
      Show({
        when: () => !props.creator().isLive && props.creator().hasUpdate,
        children: () =>
          LimNode({
            style: fixed<TaffyStyle>({
              position: t.Position.Absolute,
              inset: {
                right: t.LengthPercentageAuto.length(1),
                top: t.LengthPercentageAuto.length(1),
              },
              size: {
                width: t.Dimension.length(10),
                height: t.Dimension.length(10),
              },
            }),
            visual: () => {
              const p = props.palette();
              return {
                shape: { kind: 'SelfRRect', radius: 5 },
                hit: HitMode.IgnoreSubtree,
                underlay: [
                  { op: 'shape', paint: { color: color4f(p.bg), antiAlias: true } },
                  {
                    op: 'shape',
                    geometry: { kind: 'SelfRRect', radius: 3, inset: 2 },
                    paint: { color: color4f(p.accent), antiAlias: true },
                  },
                ],
              };
            },
          }),
      }),
    ),
    Text(scope, {
      text: () => props.creator().name,
      fontSize: fixed(12),
      fontWeight: () => (props.active() ? 600 : 400),
      lineHeight: fixed(16),
      color: () =>
        color4f(
          props.active() || props.creator().isLive ? props.palette().ink : props.palette().muted,
        ),
      align: fixed('center'),
      maxLines: fixed(1),
      ellipsis: fixed(true),
      maxWidth: props.itemWidth,
    }),
  );
}

export function FollowingUpStrip(scope: Scope, props: FollowingUpStripProps): LimChild {
  const height = computed(() => upStripHeight(props.narrow()));
  const itemWidth = computed(() =>
    props.narrow() ? UP_STRIP_MOBILE_ITEM_WIDTH : UP_STRIP_DESKTOP_ITEM_WIDTH,
  );
  const avatarSize = computed(() =>
    props.narrow() ? UP_STRIP_MOBILE_AVATAR_SIZE : UP_STRIP_DESKTOP_AVATAR_SIZE,
  );
  const itemGap = computed(() => (props.narrow() ? 10 : 14));
  const softColor = computed(() => color4f(props.palette().soft));

  return ScrollView(
    scope,
    {
      axes: 'horizontal',
      width: props.width,
      height,
      ...(props.onScrollController !== undefined
        ? { onScrollController: props.onScrollController }
        : {}),
    },
    Row(
      scope,
      {
        align: 'center',
        gap: itemGap,
        height,
        shrink: 0,
        visual: fixed({ hit: HitMode.PassThroughSelf }),
      },
      AllCreatorsItem(scope, {
        active: () => props.activeHostMid().length === 0,
        itemWidth,
        avatarSize,
        height,
        palette: props.palette,
        interactions: props.interactions,
        onPress: () => props.onSelectCreator(''),
      }),
      For({
        each: props.creators,
        key: (creator) => creator.mid,
        children: (itemScope, creator) =>
          CreatorStripItem(itemScope, {
            creator,
            active: () => props.activeHostMid() === creator().mid,
            itemWidth,
            avatarSize,
            height,
            palette: props.palette,
            interactions: props.interactions,
            onSelect: () => {
              const mid = untrack(creator).mid;
              const nextMid = untrack(props.activeHostMid) === mid ? '' : mid;
              props.onSelectCreator(nextMid);
            },
            ...(props.onOpenAuthor !== undefined
              ? {
                  onOpenAuthor: () => props.onOpenAuthor?.(untrack(creator).mid),
                }
              : {}),
          }),
      }),
      Show({
        when: () => props.portalLoading() && props.creators().length === 0,
        children: () =>
          For({
            each: () => SKELETON_KEYS,
            key: (idx) => idx,
            children: (skelScope) =>
              Column(
                skelScope,
                {
                  width: itemWidth,
                  height,
                  align: 'center',
                  justify: 'center',
                  gap: 8,
                  shrink: 0,
                  visual: fixed({ hit: HitMode.IgnoreSubtree }),
                },
                Skeleton(skelScope, {
                  width: avatarSize,
                  height: avatarSize,
                  radius: () => avatarSize() * 0.5,
                  color: softColor,
                }),
                Skeleton(skelScope, {
                  width: fixed(36),
                  height: fixed(10),
                  radius: fixed(5),
                  color: softColor,
                }),
              ),
          }),
      }),
    ),
  );
}
