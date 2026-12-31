import {
  Show,
  computed,
  fixed,
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import { HitMode, taffy } from '@lim/ui-core';
import type { InteractionRegistry } from '@lim/signals-widgets';
import {
  Button,
  Column,
  Divider,
  IconActionButton,
  Row,
  Skeleton,
  Spacer,
  Tabs,
} from '../../components';
import type { LoadFailure } from '../../contracts/loadFailure';
import type { WatchLaterStore } from '../../stores/watchLater';
import { HIT_TARGET_MIN, TYPOGRAPHY, color4f, type ThemePalette } from '../../theme/tokens';

export const WATCH_LATER_TOP_TABS_HEIGHT = 44;
export const WATCH_LATER_FILTER_TABS_HEIGHT = 44;
export const WATCH_LATER_FILTER_TOP_GAP = 8;
export const WATCH_LATER_TOOLBAR_HEIGHT = HIT_TARGET_MIN;

export interface WatchLaterTopTabsProps {
  readonly width: Accessor<number>;
  readonly frameY: Accessor<number>;
  readonly contentWidth: Accessor<number>;
  readonly leftPad: Accessor<number>;
  readonly rightPad: Accessor<number>;
  readonly isMobile: Accessor<boolean>;
  readonly palette: Accessor<ThemePalette>;
  readonly reduced: Accessor<boolean>;
  readonly interactions: InteractionRegistry;
  readonly store: WatchLaterStore;
}

export function WatchLaterTopTabsBar(scope: Scope, props: WatchLaterTopTabsProps): LimChild {
  return Column(
    scope,
    {
      width: props.width,
      shrink: 0,
      padding: computed(() => ({
        top: props.frameY(),
        left: props.leftPad(),
        right: props.rightPad(),
      })),
      visual: () => ({
        hit: HitMode.PassThroughSelf,
        underlay: [{ op: 'shape', paint: { color: color4f(props.palette().bg) } }],
      }),
    },
    Tabs(scope, {
      items: props.store.topTabs,
      activeId: props.store.activeTopTab,
      onSelect: (id) => props.store.switchTopTab(id),
      variant: 'underline',
      height: WATCH_LATER_TOP_TABS_HEIGHT,
      width: props.contentWidth,
      itemWidth: () =>
        props.isMobile() ? props.contentWidth() / 4 : Math.min(104, props.contentWidth() / 4),
      palette: props.palette,
      interactions: props.interactions,
      reduced: props.reduced,
    }),
    Divider(scope, { palette: props.palette }),
  );
}

export interface WatchLaterFilterBarProps {
  readonly width: Accessor<number>;
  readonly contentWidth: Accessor<number>;
  readonly leftPad: Accessor<number>;
  readonly rightPad: Accessor<number>;
  readonly isMobile: Accessor<boolean>;
  readonly palette: Accessor<ThemePalette>;
  readonly reduced: Accessor<boolean>;
  readonly interactions: InteractionRegistry;
  readonly store: WatchLaterStore;
}

export function WatchLaterFilterTabsBar(scope: Scope, props: WatchLaterFilterBarProps): LimChild {
  return Column(
    scope,
    {
      width: props.width,
      shrink: 0,
      padding: computed(() => ({
        top: WATCH_LATER_FILTER_TOP_GAP,
        left: props.leftPad(),
        right: props.rightPad(),
      })),
      visual: () => ({
        hit: HitMode.PassThroughSelf,
        underlay: [{ op: 'shape', paint: { color: color4f(props.palette().bg) } }],
      }),
    },
    Tabs(scope, {
      items: props.store.filterTabs,
      activeId: props.store.activeFilter,
      onSelect: (id) => props.store.setFilter(id === 'unfinished'),
      variant: 'underline',
      height: WATCH_LATER_FILTER_TABS_HEIGHT,
      width: props.contentWidth,
      itemWidth: () =>
        props.isMobile()
          ? Math.min(116, Math.max(92, Math.floor(props.contentWidth() * 0.34)))
          : 108,
      palette: props.palette,
      interactions: props.interactions,
      reduced: props.reduced,
    }),
    Divider(scope, { palette: props.palette }),
  );
}

export interface WatchLaterQueueToolbarProps {
  readonly contentWidth: Accessor<number>;
  readonly isMobile: Accessor<boolean>;
  readonly isSmall: Accessor<boolean>;
  readonly toolbarButtonHeight: Accessor<number>;
  readonly initialFailure: Accessor<LoadFailure | null>;
  readonly palette: Accessor<ThemePalette>;
  readonly reduced: Accessor<boolean>;
  readonly interactions: InteractionRegistry;
  readonly store: WatchLaterStore;
}

export function WatchLaterQueueToolbar(
  _scope: Scope,
  props: WatchLaterQueueToolbarProps,
): LimChild {
  const t = taffy();

  return Show({
    when: () => props.initialFailure() === null && props.store.showToolbar(),
    children: (barScope) =>
      Column(
        barScope,
        {
          width: props.contentWidth,
          padding: computed(() => ({
            bottom: props.isMobile() ? 16 : 20,
          })),
          shrink: 0,
          visual: fixed({ hit: HitMode.PassThroughSelf }),
        },
        Show({
          when: props.store.showSkeleton,
          fallback: (readyScope) =>
            Row(
              readyScope,
              {
                width: props.contentWidth,
                minHeight: WATCH_LATER_TOOLBAR_HEIGHT,
                align: 'center',
                gap: 8,
                shrink: 0,
                visual: fixed({ hit: HitMode.PassThroughSelf }),
              },
              Show({
                when: props.store.queueVisible,
                children: (queueScope) =>
                  Row(
                    queueScope,
                    {
                      align: 'center',
                      gap: () => (props.isSmall() ? 6 : 8),
                      shrink: 0,
                      visual: fixed({ hit: HitMode.PassThroughSelf }),
                    },
                    Button(queueScope, {
                      variant: 'primary',
                      icon: fixed('play'),
                      label: fixed('播放全部'),
                      iconSize: fixed(14),
                      fontSize: () => (props.isSmall() ? TYPOGRAPHY.micro : TYPOGRAPHY.caption),
                      fontWeight: fixed(600),
                      minHitHeight: 36,
                      disabled: () => !props.store.canPlayQueue(),
                      palette: props.palette,
                      interactions: props.interactions,
                      reduced: props.reduced,
                      pressInScroll: true,
                      style: () => ({
                        size: { height: t.Dimension.length(props.toolbarButtonHeight()) },
                        padding: {
                          left: t.LengthPercentage.length(props.isSmall() ? 10 : 15),
                          right: t.LengthPercentage.length(props.isSmall() ? 10 : 15),
                          top: t.LengthPercentage.length(0),
                          bottom: t.LengthPercentage.length(0),
                        },
                      }),
                      onClick: () => props.store.playAll(),
                    }),
                    Button(queueScope, {
                      variant: 'secondary',
                      icon: fixed('queue'),
                      label: fixed('加入队列'),
                      iconSize: fixed(14),
                      fontSize: () => (props.isSmall() ? TYPOGRAPHY.micro : TYPOGRAPHY.caption),
                      fontWeight: fixed(500),
                      color: () => props.palette().secondary,
                      minHitHeight: 36,
                      disabled: () => !props.store.canPlayQueue(),
                      palette: props.palette,
                      interactions: props.interactions,
                      reduced: props.reduced,
                      pressInScroll: true,
                      style: () => ({
                        size: { height: t.Dimension.length(props.toolbarButtonHeight()) },
                        padding: {
                          left: t.LengthPercentage.length(props.isSmall() ? 8 : 12),
                          right: t.LengthPercentage.length(props.isSmall() ? 8 : 12),
                          top: t.LengthPercentage.length(0),
                          bottom: t.LengthPercentage.length(0),
                        },
                      }),
                      onClick: () => props.store.enqueueAll(),
                    }),
                  ),
              }),
              Spacer({ grow: 1 }),
              Show({
                when: props.store.hasCleanMenu,
                children: (btnScope) =>
                  IconActionButton(btnScope, {
                    icon: fixed('more'),
                    size: fixed(HIT_TARGET_MIN),
                    visualSize: props.toolbarButtonHeight,
                    iconSize: fixed(18),
                    tone: fixed('soft'),
                    disabled: props.store.pending,
                    label: fixed('清理菜单'),
                    palette: props.palette,
                    reduced: props.reduced,
                    interactions: props.interactions,
                    pressInScroll: true,
                    onTrigger: (anchor) => props.store.openCleanMenu(anchor),
                  }),
              }),
            ),
          children: (skelScope) =>
            Row(
              skelScope,
              {
                width: props.contentWidth,
                height: WATCH_LATER_TOOLBAR_HEIGHT,
                align: 'center',
                gap: 8,
                shrink: 0,
                visual: fixed({ hit: HitMode.IgnoreSubtree }),
              },
              Show({
                when: props.store.queueVisible,
                children: (qSkelScope) =>
                  Row(
                    qSkelScope,
                    {
                      align: 'center',
                      gap: () => (props.isSmall() ? 6 : 8),
                      shrink: 0,
                      visual: fixed({ hit: HitMode.IgnoreSubtree }),
                    },
                    Skeleton(qSkelScope, {
                      width: () => (props.isSmall() ? 88 : 104),
                      height: props.toolbarButtonHeight,
                      radius: () => props.toolbarButtonHeight() * 0.5,
                      color: () => color4f(props.palette().soft),
                    }),
                    Skeleton(qSkelScope, {
                      width: () => (props.isSmall() ? 88 : 104),
                      height: props.toolbarButtonHeight,
                      radius: () => props.toolbarButtonHeight() * 0.5,
                      color: () => color4f(props.palette().soft),
                    }),
                  ),
              }),
              Spacer({ grow: 1 }),
              Row(
                skelScope,
                {
                  width: HIT_TARGET_MIN,
                  height: HIT_TARGET_MIN,
                  align: 'center',
                  justify: 'center',
                  shrink: 0,
                  visual: fixed({ hit: HitMode.IgnoreSubtree }),
                },
                Skeleton(skelScope, {
                  width: props.toolbarButtonHeight,
                  height: props.toolbarButtonHeight,
                  radius: () => props.toolbarButtonHeight() * 0.5,
                  color: () => color4f(props.palette().soft),
                }),
              ),
            ),
        }),
      ),
  });
}
