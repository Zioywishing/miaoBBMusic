import { formatParameter } from '../../domain/presentation';
import {
  For,
  Show,
  computed,
  fixed,
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import { HitMode, taffy, type TaffyStyle } from '@lim/ui-core';
import { type InteractionRegistry } from '@lim/signals-widgets';
import { Slider } from '../../components/Slider';
import { Button, Chip, Column, PillButton, Row, Skeleton, Switch, Text } from '../../components';
import type { PluginParamProjection } from '../../contracts/plugins';
import { clampUnit } from '../../stores/plugins';
import { HIT_TARGET_MIN, color4f, type ThemePalette } from '../../theme/tokens';
import { ExtensionPanelSurface } from '../../features/plugins/ExtensionPanelSurface';
import { panelSkeletonCard, type PluginItemSectionProps } from './headerAndStatus';

const ROUTING_SKELETON_CHIPS = [0, 1, 2] as const;
function routingSkeletonBlock(
  scope: Scope,
  contentWidth: Accessor<number>,
  palette: Accessor<ThemePalette>,
): LimChild {
  return Column(
    scope,
    {
      width: contentWidth,
      gap: 12,
      padding: { top: 6 },
      shrink: 0,
      visual: fixed({ hit: HitMode.IgnoreSubtree }),
    },
    Skeleton(scope, {
      width: () => Math.min(contentWidth() * 0.42, 160),
      height: fixed(16),
      radius: fixed(6),
      color: () => color4f(palette().soft),
    }),
    Row(
      scope,
      { width: contentWidth, gap: 8, wrap: true },
      ...ROUTING_SKELETON_CHIPS.map(() =>
        Skeleton(scope, {
          width: fixed(88),
          height: fixed(40),
          radius: fixed(20),
          color: () => color4f(palette().soft),
        }),
      ),
    ),
    Skeleton(scope, {
      width: contentWidth,
      height: fixed(40),
      radius: fixed(20),
      color: () => color4f(palette().soft),
    }),
  );
}

interface ParamSliderRowProps {
  readonly param: Accessor<PluginParamProjection>;
  readonly contentWidth: Accessor<number>;
  readonly ready: Accessor<boolean>;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly onChange: (normalized: number) => void;
}

function ParamSliderRow(scope: Scope, props: ParamSliderRowProps): LimChild {
  const t = taffy();
  return Column(
    scope,
    {
      width: props.contentWidth,
      gap: 4,
      align: 'center',
      shrink: 0,
      visual: fixed({ hit: HitMode.PassThroughSelf }),
    },
    Row(
      scope,
      {
        width: props.contentWidth,
        align: 'center',
        justify: 'between',
        gap: 8,
        padding: { left: 3, right: 3 },
        visual: fixed({ hit: HitMode.IgnoreSubtree }),
      },
      Text(scope, {
        text: () => props.param().label,
        fontSize: fixed(14),
        fontWeight: fixed(700),
        color: () => color4f(props.palette().ink, props.ready() ? 1 : 0.45),
        maxLines: fixed(1),
        style: fixed({ flexShrink: 1, minSize: { width: t.Dimension.length(0) } }),
      }),
      Text(scope, {
        text: () => formatParameter(props.param()),
        fontSize: fixed(13),
        fontWeight: fixed(500),
        color: () => color4f(props.palette().secondary, props.ready() ? 1 : 0.45),
        maxLines: fixed(1),
        style: fixed({ flexShrink: 0 }),
      }),
    ),
    Slider(scope, {
      width: () => Math.max(16, props.contentWidth() - 20),
      value: () => clampUnit(props.param().value),
      step: () => {
        const { min, max, step } = props.param();
        return max > min && step > 0 ? step / (max - min) : 0;
      },
      disabled: () => !props.ready(),
      palette: props.palette,
      interactions: props.interactions,
      a11yLabel: () => props.param().label,
      a11yValue: () => formatParameter(props.param()),
      trackColor: () => color4f(props.palette().soft),
      fillColor: () => color4f(props.palette().cta),
      thumbColor: fixed(color4f('#ffffff')),
      onChange: props.onChange,
      // Live values have already reached the plugin. Cancel only clears local tracking.
      revertOnCancel: false,
    }),
  );
}

export interface PluginControlsSectionProps extends PluginItemSectionProps {
  readonly controlsReady: Accessor<boolean>;
}

export function PluginControlsSection(scope: Scope, props: PluginControlsSectionProps): LimChild {
  const t = taffy();
  const { item, contentWidth, controlsReady, palette } = props;

  return Column(
    scope,
    {
      width: contentWidth,
      gap: 12,
      shrink: 0,
      visual: fixed({ hit: HitMode.PassThroughSelf }),
    },
    Show({
      when: () => item().hasPanel,
      children: () =>
        Show({
          when: () => item().panel?.state === 'ready',
          children: (readyPanelScope) =>
            ExtensionPanelSurface(readyPanelScope, {
              pluginId: () => item().id,
              mount: () => item().panel?.mount ?? '',
              width: contentWidth,
              height: () => item().panel?.height ?? 0,
              revision: () => item().panel?.revision ?? 0,
              hits: props.store.panelHits,
              interactive: controlsReady,
              interactions: props.interactions,
              onHit: (hitIndex, mount, revision) => props.store.panelHit(hitIndex, mount, revision),
              onSlider: (hitIndex, value, mount, paramIndex, revision, dragContinue) =>
                props.store.panelSlider(hitIndex, value, mount, paramIndex, revision, dragContinue),
            }),
          fallback: () =>
            Show({
              when: () => item().panel?.state === 'error',
              children: (panelErrScope) =>
                Column(
                  panelErrScope,
                  { width: contentWidth, align: 'start', gap: 8, shrink: 0 },
                  Text(panelErrScope, {
                    text: props.store.panelErrorText,
                    fontSize: fixed(13),
                    fontWeight: fixed(400),
                    color: () => color4f(palette().danger),
                    maxLines: fixed(4),
                    style: fixed({
                      padding: {
                        left: t.LengthPercentage.length(3),
                        right: t.LengthPercentage.length(3),
                      },
                    }),
                  }),
                  Button(panelErrScope, {
                    variant: 'secondary',
                    label: fixed('重载面板'),
                    minHitHeight: HIT_TARGET_MIN,
                    palette,
                    interactions: props.interactions,
                    reduced: props.reduced,
                    pressInScroll: true,
                    style: fixed({ minSize: { width: t.Dimension.length(96) } }),
                    onClick: () => props.store.reloadPlugin(),
                  }),
                ),
              fallback: (panelLoadScope) =>
                panelSkeletonCard(panelLoadScope, contentWidth, palette),
            }),
        }),
      fallback: (controlsScope) =>
        Column(
          controlsScope,
          {
            width: contentWidth,
            gap: 12,
            shrink: 0,
            visual: fixed({ hit: HitMode.PassThroughSelf }),
          },
          Show({
            when: () => item().presets.length > 0,
            children: (presetsScope) =>
              Row(
                presetsScope,
                {
                  width: contentWidth,
                  gap: 6,
                  wrap: true,
                  align: 'center',
                  shrink: 0,
                  visual: fixed({ hit: HitMode.PassThroughSelf }),
                },
                For({
                  each: () => item().presets,
                  key: (p) => p.index,
                  children: (chipScope, preset) =>
                    Chip(chipScope, {
                      label: () => preset().label,
                      selected: () => preset().active,
                      disabled: () => !controlsReady(),
                      palette,
                      interactions: props.interactions,
                      reduced: props.reduced,
                      pressInScroll: true,
                      onClick: () => {
                        const cur = preset();
                        props.store.setPreset(cur.index, cur.label);
                      },
                    }),
                }),
              ),
          }),
          Show({
            when: () => item().parameters.length > 0,
            children: (paramsScope) =>
              Column(
                paramsScope,
                {
                  width: contentWidth,
                  gap: 12,
                  shrink: 0,
                  visual: fixed({ hit: HitMode.PassThroughSelf }),
                },
                For({
                  each: () => item().parameters,
                  key: (p) => (p.id.length > 0 ? `${p.id}:${p.index}` : String(p.index)),
                  children: (paramScope, param) =>
                    Show({
                      when: () => param().isBoolean,
                      children: (boolScope) =>
                        Row(
                          boolScope,
                          {
                            width: contentWidth,
                            minHeight: 48,
                            align: 'center',
                            justify: 'between',
                            gap: 12,
                            padding: { left: 3, right: 3 },
                            shrink: 0,
                            visual: fixed({ hit: HitMode.PassThroughSelf }),
                          },
                          Text(boolScope, {
                            text: () => param().label,
                            fontSize: fixed(14),
                            fontWeight: fixed(700),
                            color: () => color4f(palette().ink, controlsReady() ? 1 : 0.45),
                            maxLines: fixed(1),
                            style: fixed({
                              flexGrow: 1,
                              flexShrink: 1,
                              minSize: { width: t.Dimension.length(0) },
                            }),
                          }),
                          Switch(boolScope, {
                            checked: () => param().value >= 0.5,
                            disabled: () => !controlsReady(),
                            palette,
                            interactions: props.interactions,
                            reduced: props.reduced,
                            pressInScroll: true,
                            a11yLabel: () => param().label,
                            onChange: (next) => {
                              const cur = param();
                              props.store.setParam(cur.index, next ? 1 : 0, cur.id);
                            },
                          }),
                        ),
                      fallback: (sliderScope) =>
                        ParamSliderRow(sliderScope, {
                          param,
                          contentWidth,
                          ready: controlsReady,
                          palette,
                          interactions: props.interactions,
                          onChange: (normalized) => {
                            const cur = param();
                            props.store.setParam(cur.index, normalized, cur.id);
                          },
                        }),
                    }),
                }),
              ),
          }),
          Show({
            when: () => item().tasks.length > 0,
            children: (tasksScope) =>
              Column(
                tasksScope,
                { width: contentWidth, gap: 10, shrink: 0 },
                For({
                  each: () => item().tasks,
                  key: (task) => task.id,
                  children: (taskScope, task) =>
                    Button(taskScope, {
                      variant: 'secondary',
                      label: () => task().label,
                      disabled: () => !controlsReady() || item().running,
                      minHitHeight: HIT_TARGET_MIN,
                      palette,
                      interactions: props.interactions,
                      reduced: props.reduced,
                      pressInScroll: true,
                      style: computed<TaffyStyle>(() => ({
                        size: { width: t.Dimension.length(contentWidth()) },
                      })),
                      onClick: () => props.store.runTask(task().id),
                    }),
                }),
              ),
          }),
          Show({
            when: () => {
              const res = item().taskResultText;
              return res.length > 0 ? res : null;
            },
            children: (resScope, resultText) =>
              Text(resScope, {
                text: resultText,
                fontSize: fixed(13),
                fontWeight: fixed(400),
                color: () => color4f(palette().secondary),
                maxLines: fixed(6),
                style: fixed({
                  padding: {
                    left: t.LengthPercentage.length(3),
                    right: t.LengthPercentage.length(3),
                  },
                }),
              }),
          }),
        ),
    }),
    Show({
      when: props.store.routingView,
      children: (_routingScope, routing) =>
        Show({
          when: () => controlsReady() && routing().ready,
          children: (readyRouteScope) =>
            Column(
              readyRouteScope,
              {
                width: contentWidth,
                gap: 10,
                padding: { top: 6 },
                shrink: 0,
                visual: fixed({ hit: HitMode.PassThroughSelf }),
              },
              Text(readyRouteScope, {
                text: () => `分轨效果  ·  ${routing().activeLabel}`,
                fontSize: fixed(14),
                fontWeight: fixed(700),
                color: () => color4f(palette().ink),
                maxLines: fixed(2),
                style: fixed({
                  padding: {
                    left: t.LengthPercentage.length(3),
                    right: t.LengthPercentage.length(3),
                  },
                }),
              }),
              Show({
                when: () => routing().presets.length > 0,
                children: (rPresetsScope) =>
                  Row(
                    rPresetsScope,
                    {
                      width: contentWidth,
                      gap: 6,
                      wrap: true,
                      align: 'center',
                      shrink: 0,
                      visual: fixed({ hit: HitMode.PassThroughSelf }),
                    },
                    For({
                      each: () => routing().presets,
                      key: (p) => p.id,
                      children: (rpScope, rp) =>
                        Chip(rpScope, {
                          label: () => rp().label,
                          selected: () => rp().active,
                          palette,
                          interactions: props.interactions,
                          reduced: props.reduced,
                          pressInScroll: true,
                          onClick: () => props.store.selectGraphPreset(rp().id),
                        }),
                    }),
                  ),
              }),
              PillButton(readyRouteScope, {
                variant: fixed('soft'),
                label: fixed('管理分轨场景'),
                height: fixed(40),
                hitHeight: fixed(HIT_TARGET_MIN),
                minWidth: contentWidth,
                maxWidth: contentWidth,
                palette,
                interactions: props.interactions,
                reduced: props.reduced,
                pressInScroll: true,
                onTrigger: (anchor) => props.store.openGraphMenu(anchor),
              }),
            ),
          fallback: (skelRouteScope) => routingSkeletonBlock(skelRouteScope, contentWidth, palette),
        }),
    }),
    Show({
      when: () => item().order,
      children: (orderScope, order) =>
        Column(
          orderScope,
          {
            width: contentWidth,
            gap: 8,
            shrink: 0,
            visual: fixed({ hit: HitMode.PassThroughSelf }),
          },
          Text(orderScope, {
            text: () => {
              const o = order();
              return `实时音效顺序  ${o.index + 1} / ${o.count}`;
            },
            fontSize: fixed(13),
            fontWeight: fixed(700),
            color: () => color4f(palette().ink),
            maxLines: fixed(1),
            style: fixed({ padding: { left: t.LengthPercentage.length(3) } }),
          }),
          Row(
            orderScope,
            {
              width: contentWidth,
              gap: 8,
              align: 'center',
              shrink: 0,
              visual: fixed({ hit: HitMode.PassThroughSelf }),
            },
            Show({
              when: () => order().canUp,
              children: (upScope) =>
                Button(upScope, {
                  variant: 'secondary',
                  label: fixed('上移'),
                  minHitHeight: HIT_TARGET_MIN,
                  palette,
                  interactions: props.interactions,
                  reduced: props.reduced,
                  pressInScroll: true,
                  style: fixed({ minSize: { width: t.Dimension.length(94) } }),
                  onClick: () => props.store.moveOrder(-1),
                }),
            }),
            Show({
              when: () => order().canDown,
              children: (downScope) =>
                Button(downScope, {
                  variant: 'secondary',
                  label: fixed('下移'),
                  minHitHeight: HIT_TARGET_MIN,
                  palette,
                  interactions: props.interactions,
                  reduced: props.reduced,
                  pressInScroll: true,
                  style: fixed({ minSize: { width: t.Dimension.length(94) } }),
                  onClick: () => props.store.moveOrder(1),
                }),
            }),
          ),
        ),
    }),
    Show({
      when: () => item().running,
      children: (cancelScope) =>
        Row(
          cancelScope,
          { width: contentWidth, align: 'start', shrink: 0 },
          Button(cancelScope, {
            variant: 'secondary',
            label: fixed('取消任务'),
            minHitHeight: HIT_TARGET_MIN,
            palette,
            interactions: props.interactions,
            reduced: props.reduced,
            pressInScroll: true,
            style: fixed({ minSize: { width: t.Dimension.length(96) } }),
            onClick: () => props.store.cancelTask(),
          }),
        ),
    }),
  );
}
