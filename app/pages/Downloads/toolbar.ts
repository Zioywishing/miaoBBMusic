import {
  LimNode,
  Show,
  computed,
  fixed,
  untrack,
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import { HitMode, taffy, type VisualSpec } from '@lim/ui-core';
import type { InteractionRegistry } from '@lim/signals-widgets';
import {
  Button,
  Card,
  Column,
  PillButton,
  Row,
  SegmentedControl,
  Skeleton,
  Text,
  createDisclosureMotion,
} from '../../components';
import type { DownloadsPageStore } from '../../stores/downloads';
import { TYPOGRAPHY, color4f, type ThemePalette } from '../../theme/tokens';
import {
  DOWNLOADS_MOBILE_BREAKPOINT,
  DOWNLOADS_TINY_BREAKPOINT,
  computeDownloadControlHeight,
} from './taskRow';

const SEGMENTED_MAX_WIDTH = 312;

export interface FilterToolbarProps {
  readonly width: Accessor<number>;
  readonly contentWidth: Accessor<number>;
  readonly palette: Accessor<ThemePalette>;
  readonly reduced: Accessor<boolean>;
  readonly store: DownloadsPageStore;
  readonly interactions: InteractionRegistry;
}

export function buildFilterToolbar(scope: Scope, props: FilterToolbarProps): LimChild {
  const t = taffy();
  const isMobile = computed(() => props.width() <= DOWNLOADS_MOBILE_BREAKPOINT);
  const isTiny = computed(() => props.width() <= DOWNLOADS_TINY_BREAKPOINT);
  const ctlHeight = computed(() =>
    computeDownloadControlHeight(props.width(), props.store.coarse()),
  );
  const segmentedWidth = computed(() => Math.min(props.contentWidth(), SEGMENTED_MAX_WIDTH));
  const initialSegmentedHeight = untrack(() =>
    props.store.coarse() ||
    (props.width() <= DOWNLOADS_MOBILE_BREAKPOINT && props.width() > DOWNLOADS_TINY_BREAKPOINT)
      ? 44
      : 40,
  );

  const batchBarDisclosure = createDisclosureMotion(scope, {
    open: computed(() => !props.store.showSkeleton() && props.store.batchMode()),
    reduced: props.reduced,
  });

  const filterSkeleton = (skelScope: Scope): LimChild => {
    const sw = computed(() => Math.min(props.contentWidth(), 288));
    const sh = computed(() => (isMobile() && !isTiny() ? 44 : 40));
    return LimNode(
      {
        style: () => ({
          display: t.Display.Flex,
          flexDirection: t.FlexDirection.Row,
          alignItems: t.AlignItems.Center,
          flexShrink: 0,
          padding: {
            top: t.LengthPercentage.length(3),
            right: t.LengthPercentage.length(3),
            bottom: t.LengthPercentage.length(3),
            left: t.LengthPercentage.length(3),
          },
          size: {
            width: t.Dimension.length(sw()),
            height: t.Dimension.length(sh()),
          },
        }),
        visual: (): VisualSpec => {
          const p = props.palette();
          return {
            shape: { kind: 'SelfRRect', radius: 12 },
            hit: HitMode.IgnoreSubtree,
            underlay: [
              { op: 'shape', paint: { color: color4f(p.soft), antiAlias: true } },
              {
                op: 'shape',
                geometry: { kind: 'SelfRRect', radius: 12, inset: 0.5 },
                paint: {
                  style: 'Stroke',
                  strokeWidth: 1,
                  color: color4f(p.line),
                  antiAlias: true,
                },
              },
            ],
          };
        },
      },
      ...[0, 1, 2].map((idx) =>
        LimNode(
          {
            style: fixed({
              display: t.Display.Flex,
              alignItems: t.AlignItems.Center,
              justifyContent: t.JustifyContent.Center,
              flexGrow: 1,
              flexBasis: t.Dimension.length(0),
              size: { height: t.Dimension.percent(1) },
            }),
            visual: (): VisualSpec => {
              const p = props.palette();
              return {
                hit: HitMode.IgnoreSubtree,
                ...(idx === 0
                  ? {
                      shape: { kind: 'SelfRRect', radius: 9 },
                      underlay: [
                        {
                          op: 'shape',
                          paint: { color: color4f(p.surfaceElevated), antiAlias: true },
                        },
                      ],
                    }
                  : {}),
              };
            },
          },
          Skeleton(skelScope, {
            width: fixed(36),
            height: fixed(12),
            radius: fixed(6),
            color: () => color4f(props.palette().soft),
          }),
        ),
      ),
    );
  };

  const filterReady = (readyScope: Scope): LimChild => {
    const btnMinHit = untrack(ctlHeight);
    return Column(
      readyScope,
      {
        width: props.contentWidth,
        gap: 10,
        shrink: 0,
      },
      Row(
        readyScope,
        {
          width: props.contentWidth,
          wrap: true,
          align: 'center',
          justify: 'between',
          rowGap: 10,
          columnGap: 10,
          shrink: 0,
        },
        SegmentedControl(readyScope, {
          items: props.store.tabs,
          activeId: props.store.tab,
          onSelect: (id) => props.store.selectTab(id),
          palette: props.palette,
          interactions: props.interactions,
          reduced: props.reduced,
          width: segmentedWidth,
          height: initialSegmentedHeight,
          pill: true,
        }),
        Row(
          readyScope,
          {
            align: 'center',
            gap: 8,
            wrap: true,
            shrink: 0,
          },
          Show({
            when: props.store.canPlayAll,
            children: (playScope) =>
              Button(playScope, {
                variant: 'secondary',
                icon: fixed('play'),
                label: fixed('全部连播'),
                fontSize: () => (isTiny() ? TYPOGRAPHY.micro : TYPOGRAPHY.caption),
                fontWeight: fixed(500),
                iconSize: fixed(14),
                minHitHeight: btnMinHit,
                palette: props.palette,
                interactions: props.interactions,
                reduced: props.reduced,
                pressInScroll: true,
                style: () => ({
                  size: { height: t.Dimension.length(ctlHeight()) },
                  padding: {
                    left: t.LengthPercentage.length(14),
                    right: t.LengthPercentage.length(14),
                    top: t.LengthPercentage.length(0),
                    bottom: t.LengthPercentage.length(0),
                  },
                }),
                onClick: () => props.store.playAll(),
              }),
          }),
          Show({
            when: props.store.canBatchManage,
            children: (batchBtnScope) =>
              Button(batchBtnScope, {
                variant: 'ghost',
                label: () => (props.store.batchMode() ? '完成' : '批量管理'),
                fontSize: fixed(TYPOGRAPHY.caption),
                fontWeight: () => (props.store.batchMode() ? 600 : 500),
                color: () =>
                  props.store.batchMode() ? props.palette().ink : props.palette().secondary,
                minHitHeight: btnMinHit,
                palette: props.palette,
                interactions: props.interactions,
                reduced: props.reduced,
                pressInScroll: true,
                style: () => ({
                  size: { height: t.Dimension.length(ctlHeight()) },
                  padding: {
                    left: t.LengthPercentage.length(10),
                    right: t.LengthPercentage.length(10),
                  },
                }),
                onClick: () => props.store.toggleBatchMode(),
              }),
          }),
        ),
      ),
      Show({
        when: batchBarDisclosure.mounted,
        children: (barScope) => {
          const barHeight = computed(() => ctlHeight() + 16);
          return Card(
            barScope,
            {
              palette: props.palette,
              width: props.contentWidth,
              height: barHeight,
              radius: 12,
              outlined: true,
              padding: { top: 8, bottom: 8, left: 14, right: 14 },
              style: fixed({ flexShrink: 0 }),
            },
            Row(
              barScope,
              {
                width: '100%',
                height: ctlHeight,
                align: 'center',
                justify: 'between',
                gap: 10,
                visual: fixed({
                  hit: HitMode.PassThroughSelf,
                  transform: batchBarDisclosure.transformSlot,
                  layer: { opacity: batchBarDisclosure.opacitySlot },
                }),
              },
              Row(
                barScope,
                {
                  align: 'center',
                  gap: 10,
                  shrink: 1,
                  minWidth: 0,
                },
                Button(barScope, {
                  variant: 'ghost',
                  icon: () => (props.store.allSelected() ? 'check-circle' : 'checks'),
                  label: () => (props.store.allSelected() ? '取消全选' : '全选'),
                  fontSize: fixed(TYPOGRAPHY.caption),
                  fontWeight: fixed(500),
                  iconSize: fixed(15),
                  color: () => props.palette().ink,
                  minHitHeight: btnMinHit,
                  palette: props.palette,
                  interactions: props.interactions,
                  reduced: props.reduced,
                  pressInScroll: true,
                  style: () => ({
                    size: { height: t.Dimension.length(ctlHeight()) },
                    gap: { width: t.LengthPercentage.length(6) },
                    padding: {
                      left: t.LengthPercentage.length(4),
                      right: t.LengthPercentage.length(6),
                    },
                  }),
                  onClick: () => props.store.toggleSelectAll(),
                }),
                Text(barScope, {
                  text: () =>
                    `已选 ${props.store.selectedCount()} / ${props.store.visibleItems().length}`,
                  fontSize: fixed(TYPOGRAPHY.micro),
                  fontWeight: fixed(400),
                  color: () => color4f(props.palette().muted),
                  maxLines: fixed(1),
                }),
              ),
              PillButton(barScope, {
                label: () => `删除所选 (${props.store.selectedCount()})`,
                variant: fixed('danger'),
                height: ctlHeight,
                paddingX: fixed(13),
                fontSize: fixed(TYPOGRAPHY.caption),
                fontWeight: fixed(500),
                disabled: () => props.store.selectedCount() === 0,
                palette: props.palette,
                interactions: props.interactions,
                reduced: props.reduced,
                pressInScroll: true,
                onClick: () => props.store.removeSelected(),
              }),
            ),
          );
        },
      }),
    );
  };

  return Show({
    when: props.store.showSkeleton,
    fallback: filterReady,
    children: filterSkeleton,
  });
}
