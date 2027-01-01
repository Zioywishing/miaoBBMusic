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
  createSlot,
  fixed,
  untrack,
  watch,
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import {
  HitMode,
  SlotKind,
  taffy,
  type DrawOp,
  type NodeShape,
  type TaffyStyle,
  type VisualSpec,
} from '@lim/ui-core';
import { A11yRole, useInteractive, type InteractionRegistry } from '@lim/signals-widgets';
import { Avatar, Column, Row, ScrollView, Skeleton, Text } from '../../components';
import type { PortalCreatorProjection } from '../../contracts/following';
import type { DerivedRampBindingHandle, ScrollControllerHandle } from '../../native/scroll';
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
  readonly onSelectCreator?: ((hostMid: string) => void) | undefined;
  readonly onOpenRelations: () => void;
  readonly onOpenAuthor: (mid: string) => void;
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
      label: '全部',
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
    const cx = side * 0.5;
    const cy = side * 0.5;
    const shape: NodeShape = { kind: 'SelfRRect', radius };
    const inkColor = color4f(p.ink);
    const underlay: DrawOp[] = [
      {
        op: 'shape',
        paint: { color: color4f(p.soft), antiAlias: true },
      },
      {
        op: 'shape',
        geometry: {
          kind: 'RRect',
          rect: { x: cx - 10, y: cy - 10, width: 8, height: 8 },
          radius: 2,
        },
        paint: { color: inkColor, antiAlias: true },
      },
      {
        op: 'shape',
        geometry: {
          kind: 'RRect',
          rect: { x: cx + 2, y: cy - 10, width: 8, height: 8 },
          radius: 2,
        },
        paint: { color: inkColor, antiAlias: true },
      },
      {
        op: 'shape',
        geometry: {
          kind: 'RRect',
          rect: { x: cx - 10, y: cy + 2, width: 8, height: 8 },
          radius: 2,
        },
        paint: { color: inkColor, antiAlias: true },
      },
      {
        op: 'shape',
        geometry: {
          kind: 'RRect',
          rect: { x: cx + 2, y: cy + 2, width: 8, height: 8 },
          radius: 2,
        },
        paint: { color: inkColor, antiAlias: true },
      },
    ];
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
    LimNode({
      style: circleStyle,
      visual: circleVisual,
    }),
    Text(scope, {
      text: fixed('全部'),
      fontSize: fixed(12),
      fontWeight: fixed(400),
      lineHeight: fixed(16),
      color: () => color4f(props.palette().secondary),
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

  const ringFrameSize = computed(() => props.avatarSize() + 6);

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
    if (cur.isLive || isActive) {
      overlay.push({
        op: 'shape',
        geometry: {
          kind: 'RRect',
          rect: { x: 0.75, y: 0.75, width: outer - 1.5, height: outer - 1.5 },
          radius: outer * 0.5 - 0.75,
        },
        paint: {
          style: 'Stroke',
          strokeWidth: 1.5,
          color: color4f(p.accent),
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
        visual: fixed({ hit: HitMode.IgnoreSubtree }),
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
      ),
      Show({
        when: () => props.creator().isLive,
        children: () =>
          LimNode({
            style: fixed<TaffyStyle>({
              position: t.Position.Absolute,
              inset: {
                right: t.LengthPercentageAuto.length(3),
                bottom: t.LengthPercentageAuto.length(3),
              },
              size: {
                width: t.Dimension.length(10),
                height: t.Dimension.length(10),
              },
            }),
            visual: () => {
              const p = props.palette();
              return {
                shape: {
                  kind: 'RRect',
                  rect: { x: 0, y: 0, width: 10, height: 10 },
                  radius: 5,
                },
                hit: HitMode.IgnoreSubtree,
                underlay: [
                  {
                    op: 'shape',
                    geometry: {
                      kind: 'RRect',
                      rect: { x: 0, y: 0, width: 10, height: 10 },
                      radius: 5,
                    },
                    paint: { color: color4f(p.bg), antiAlias: true },
                  },
                  {
                    op: 'shape',
                    geometry: {
                      kind: 'RRect',
                      rect: { x: 2, y: 2, width: 6, height: 6 },
                      radius: 3,
                    },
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
                right: t.LengthPercentageAuto.length(3),
                top: t.LengthPercentageAuto.length(3),
              },
              size: {
                width: t.Dimension.length(8),
                height: t.Dimension.length(8),
              },
            }),
            visual: () => {
              const p = props.palette();
              return {
                shape: {
                  kind: 'RRect',
                  rect: { x: 0, y: 0, width: 8, height: 8 },
                  radius: 4,
                },
                hit: HitMode.IgnoreSubtree,
                underlay: [
                  {
                    op: 'shape',
                    geometry: {
                      kind: 'RRect',
                      rect: { x: 0, y: 0, width: 8, height: 8 },
                      radius: 4,
                    },
                    paint: { color: color4f(p.bg), antiAlias: true },
                  },
                  {
                    op: 'shape',
                    geometry: {
                      kind: 'RRect',
                      rect: { x: 2, y: 2, width: 4, height: 4 },
                      radius: 2,
                    },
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

export const UP_STRIP_MOBILE_EDGE_FADE_WIDTH = 20;
export const UP_STRIP_DESKTOP_EDGE_FADE_WIDTH = 24;

export function FollowingUpStrip(scope: Scope, props: FollowingUpStripProps): LimChild {
  const t = taffy();
  const height = computed(() => upStripHeight(props.narrow()));
  const itemWidth = computed(() =>
    props.narrow() ? UP_STRIP_MOBILE_ITEM_WIDTH : UP_STRIP_DESKTOP_ITEM_WIDTH,
  );
  const avatarSize = computed(() =>
    props.narrow() ? UP_STRIP_MOBILE_AVATAR_SIZE : UP_STRIP_DESKTOP_AVATAR_SIZE,
  );
  const itemGap = computed(() => (props.narrow() ? 10 : 14));
  const edgeFadeWidth = computed(() =>
    props.narrow() ? UP_STRIP_MOBILE_EDGE_FADE_WIDTH : UP_STRIP_DESKTOP_EDGE_FADE_WIDTH,
  );
  const softColor = computed(() => color4f(props.palette().soft));

  const leftFadeSlot = createSlot(scope, SlotKind.Scalar, 0);
  const rightFadeSlot = createSlot(scope, SlotKind.Scalar, 0);
  let leftFadeBinding: DerivedRampBindingHandle | null = null;
  let rightFadeBinding: DerivedRampBindingHandle | null = null;
  scope.onCleanup(() => {
    leftFadeBinding?.dispose();
    leftFadeBinding = null;
    rightFadeBinding?.dispose();
    rightFadeBinding = null;
  });

  watch(scope, edgeFadeWidth, (nextFadeW) => {
    leftFadeBinding?.update(0, 1, 0, nextFadeW);
  });

  return LimNode(
    {
      style: computed<TaffyStyle>(() => ({
        display: t.Display.Flex,
        position: t.Position.Relative,
        flexShrink: 0,
        size: {
          width: t.Dimension.length(props.width()),
          height: t.Dimension.length(height()),
        },
      })),
      visual: fixed({ hit: HitMode.PassThroughSelf }),
    },
    ScrollView(
      scope,
      {
        axes: 'horizontal',
        width: props.width,
        height,
        onScrollController: (ctrl) => {
          leftFadeBinding?.dispose();
          leftFadeBinding = ctrl.bindScrollRamp(
            leftFadeSlot.handle,
            'x',
            0,
            1,
            0,
            untrack(edgeFadeWidth),
          );
          rightFadeBinding?.dispose();
          rightFadeBinding = ctrl.bindScrollRamp(rightFadeSlot.handle, 'remainingX', 0, 1, 0, 16);
          props.onScrollController?.(ctrl);
        },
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
          onPress: () => props.onOpenRelations(),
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
                props.onOpenAuthor(untrack(creator).mid);
              },
              onOpenAuthor: () => props.onOpenAuthor(untrack(creator).mid),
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
    ),
    // Left 20dp/24dp edge fade mask (`palette.bg` alpha 1 -> 0, 120Hz ramp on horizontal scroll)
    LimNode({
      style: computed<TaffyStyle>(() => ({
        position: t.Position.Absolute,
        inset: {
          left: t.LengthPercentageAuto.length(0),
          top: t.LengthPercentageAuto.length(0),
        },
        size: {
          width: t.Dimension.length(edgeFadeWidth()),
          height: t.Dimension.length(height()),
        },
      })),
      visual: (): VisualSpec => {
        const bgHex = props.palette().bg;
        const w = edgeFadeWidth();
        return {
          hit: HitMode.IgnoreSubtree,
          layer: { opacity: leftFadeSlot.handle },
          underlay: [
            {
              op: 'shape',
              paint: {
                gradient: {
                  kind: 'linear',
                  start: [0, 0],
                  end: [w, 0],
                  colors: [color4f(bgHex, 1), color4f(bgHex, 0)],
                  positions: [0, 1],
                },
              },
            },
          ],
        };
      },
    }),
    // Right 20dp/24dp edge fade mask (`palette.bg` alpha 0 -> 1, 120Hz `remainingX` ramp 0..16)
    LimNode({
      style: computed<TaffyStyle>(() => ({
        position: t.Position.Absolute,
        inset: {
          right: t.LengthPercentageAuto.length(0),
          top: t.LengthPercentageAuto.length(0),
        },
        size: {
          width: t.Dimension.length(edgeFadeWidth()),
          height: t.Dimension.length(height()),
        },
      })),
      visual: (): VisualSpec => {
        const bgHex = props.palette().bg;
        const w = edgeFadeWidth();
        return {
          hit: HitMode.IgnoreSubtree,
          layer: { opacity: rightFadeSlot.handle },
          underlay: [
            {
              op: 'shape',
              paint: {
                gradient: {
                  kind: 'linear',
                  start: [0, 0],
                  end: [w, 0],
                  colors: [color4f(bgHex, 0), color4f(bgHex, 1)],
                  positions: [0, 1],
                },
              },
            },
          ],
        };
      },
    }),
  );
}
