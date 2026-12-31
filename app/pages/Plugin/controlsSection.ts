import {
  For,
  LimNode,
  Show,
  computed,
  fixed,
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import {
  HitMode,
  taffy,
  type TaffyStyle,
  type TaffyStyleFull,
  type VisualSpec,
} from '@lim/ui-core';
import {
  A11yRole,
  DragPhase,
  useInteractive,
  type InteractionRegistry,
} from '@lim/signals-widgets';
import { Button, Chip, Column, PillButton, Row, Skeleton, Switch, Text } from '../../components';
import type { PluginParamProjection } from '../../contracts/plugins';
import { clampUnit } from '../../stores/plugins';
import { HIT_TARGET_MIN, color4f, type ThemePalette } from '../../theme/tokens';
import { ExtensionPanelSurface } from '../../features/plugins/ExtensionPanelSurface';
import { panelSkeletonCard, type PluginItemSectionProps } from './headerAndStatus';

const ROUTING_SKELETON_CHIPS = [0, 1, 2] as const;
const SLIDER_INSET = 10;
const SLIDER_TRACK_HEIGHT = 4;
const SLIDER_THUMB_SIZE = 16;
const SLIDER_THUMB_RADIUS = SLIDER_THUMB_SIZE * 0.5;
const SLIDER_HIT_HEIGHT = HIT_TARGET_MIN;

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
  const railWidth = computed(() => Math.max(1, props.contentWidth() - SLIDER_INSET * 2));
  const unitValue = computed(() => clampUnit(props.param().value));

  const emitFromLocalX = (localX: number | undefined): void => {
    if (!props.ready() || localX === undefined || !Number.isFinite(localX)) return;
    const w = railWidth();
    if (w <= 0) return;
    props.onChange(clampUnit(localX / w));
  };

  const interactive = useInteractive(scope, props.interactions, {
    onClick: (_handle, pointer) => {
      emitFromLocalX(pointer?.localPos?.[0]);
    },
    onDragEvent: (ev) => {
      if (ev.phase === DragPhase.Cancel) return;
      emitFromLocalX(ev.pointer.localPos?.[0]);
    },
    dragAxis: 'horizontal',
    trackPress: true,
    trackHover: false,
    a11y: () => {
      const p = props.param();
      const hasStep = p.step > 0 && p.max > p.min;
      return {
        role: A11yRole.Slider,
        label: p.label,
        value: p.displayText,
        numericValue: clampUnit(p.value),
        minNumericValue: 0,
        maxNumericValue: 1,
        ...(hasStep ? { numericValueStep: p.step / (p.max - p.min) } : {}),
        disabled: !props.ready(),
      };
    },
  });

  const sliderOuterStyle = computed<TaffyStyleFull>(() => {
    const st = t.Style.default();
    st.display = t.Display.Flex;
    st.position = t.Position.Relative;
    st.flexShrink = 0;
    st.size.width = t.Dimension.length(railWidth());
    st.size.height = t.Dimension.length(SLIDER_HIT_HEIGHT);
    st.margin.left = t.LengthPercentageAuto.length(SLIDER_INSET);
    st.margin.right = t.LengthPercentageAuto.length(SLIDER_INSET);
    return st;
  });

  const sliderOuterVisual = (): VisualSpec => {
    const disabled = !props.ready();
    return {
      hit: HitMode.Auto,
      ...(disabled ? { layer: { opacity: 0.45 } } : {}),
    };
  };

  const trackTop = (SLIDER_HIT_HEIGHT - SLIDER_TRACK_HEIGHT) * 0.5;
  const trackBgStyle = computed<TaffyStyleFull>(() => {
    const st = t.Style.default();
    st.position = t.Position.Absolute;
    st.inset.left = t.LengthPercentageAuto.length(0);
    st.inset.top = t.LengthPercentageAuto.length(trackTop);
    st.size.width = t.Dimension.length(railWidth());
    st.size.height = t.Dimension.length(SLIDER_TRACK_HEIGHT);
    return st;
  });

  const trackBgVisual = (): VisualSpec => ({
    shape: { kind: 'SelfRRect', radius: SLIDER_TRACK_HEIGHT * 0.5 },
    hit: HitMode.IgnoreSubtree,
    content: [
      {
        op: 'shape',
        paint: { color: color4f(props.palette().soft), antiAlias: true },
      },
    ],
  });

  const fillWidth = computed(() => {
    const v = unitValue();
    if (v <= 0) return 0;
    return Math.min(railWidth(), Math.max(SLIDER_TRACK_HEIGHT, railWidth() * v));
  });

  const trackFillStyle = computed<TaffyStyleFull>(() => {
    const st = t.Style.default();
    st.position = t.Position.Absolute;
    st.inset.left = t.LengthPercentageAuto.length(0);
    st.inset.top = t.LengthPercentageAuto.length(trackTop);
    st.size.width = t.Dimension.length(fillWidth());
    st.size.height = t.Dimension.length(SLIDER_TRACK_HEIGHT);
    return st;
  });

  const trackFillVisual = (): VisualSpec => {
    if (fillWidth() <= 0) {
      return { hit: HitMode.IgnoreSubtree };
    }
    return {
      shape: { kind: 'SelfRRect', radius: SLIDER_TRACK_HEIGHT * 0.5 },
      hit: HitMode.IgnoreSubtree,
      content: [
        {
          op: 'shape',
          paint: { color: color4f(props.palette().cta), antiAlias: true },
        },
      ],
    };
  };

  const thumbTop = (SLIDER_HIT_HEIGHT - SLIDER_THUMB_SIZE) * 0.5;
  const thumbLeft = computed(() => {
    const w = railWidth();
    const maxCenter = Math.max(SLIDER_THUMB_RADIUS, w - SLIDER_THUMB_RADIUS);
    const cx = Math.max(SLIDER_THUMB_RADIUS, Math.min(maxCenter, w * unitValue()));
    return cx - SLIDER_THUMB_RADIUS;
  });

  const thumbStyle = computed<TaffyStyleFull>(() => {
    const st = t.Style.default();
    st.position = t.Position.Absolute;
    st.inset.left = t.LengthPercentageAuto.length(thumbLeft());
    st.inset.top = t.LengthPercentageAuto.length(thumbTop);
    st.size.width = t.Dimension.length(SLIDER_THUMB_SIZE);
    st.size.height = t.Dimension.length(SLIDER_THUMB_SIZE);
    return st;
  });

  const thumbVisual = (): VisualSpec => {
    const p = props.palette();
    return {
      shape: { kind: 'SelfRRect', radius: SLIDER_THUMB_RADIUS },
      hit: HitMode.IgnoreSubtree,
      underlay: [
        {
          op: 'shape',
          paint: { color: color4f('#ffffff'), antiAlias: true },
        },
        {
          op: 'shape',
          geometry: {
            kind: 'SelfRRect',
            radius: SLIDER_THUMB_RADIUS,
            inset: 0.5,
          },
          paint: {
            style: 'Stroke',
            strokeWidth: 1,
            color: color4f(p.strong),
            antiAlias: true,
          },
        },
      ],
    };
  };

  return Column(
    scope,
    {
      width: props.contentWidth,
      gap: 4,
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
        text: () => props.param().displayText,
        fontSize: fixed(13),
        fontWeight: fixed(500),
        color: () => color4f(props.palette().secondary, props.ready() ? 1 : 0.45),
        maxLines: fixed(1),
        style: fixed({ flexShrink: 0 }),
      }),
    ),
    LimNode(
      {
        style: sliderOuterStyle,
        visual: sliderOuterVisual,
        attach: interactive.attach,
      },
      LimNode({ style: trackBgStyle, visual: trackBgVisual }),
      LimNode({ style: trackFillStyle, visual: trackFillVisual }),
      LimNode({ style: thumbStyle, visual: thumbVisual }),
    ),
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
