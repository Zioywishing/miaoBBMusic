/**
 * Danmaku controls and sender bar (`DanmakuSection`):
 * aligns 1:1 with `0.4.0 @ 6d8dfca`:
 * master toggle, 100-char `<TextInput>` composer with mode & `#RRGGBB` swatch picker,
 * 3 continuous `Slider` parameters (`透明度`, `字号`, `速度`) + segmented option-pill selector
 * for `显示区域` (`1/4` / `1/2` / `3/4` / `全屏`), and 4 filter/layout `Switch` controls
 * (`屏蔽顶部`, `屏蔽底部`, `屏蔽滚动`, `防重叠`).
 */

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
import { HitMode, taffy, type VisualSpec } from '@lim/ui-core';
import { A11yRole, useInteractive, type InteractionRegistry } from '@lim/signals-widgets';
import {
  Button,
  Card,
  Column,
  Divider,
  Row,
  SegmentedControl,
  Slider,
  Switch,
  Text,
  TextInput,
  type TabItem,
} from '../../components';
import type { PlayerDrawerProjection } from '../../contracts/drawer';
import { UI_INTENT_LIMITS } from '../../native/uiIntents';
import { DRAWER_DANMAKU_COLORS, type DrawerStore } from '../../stores/drawer';
import { HIT_TARGET_MIN, TYPOGRAPHY, color4f, type ThemePalette } from '../../theme/tokens';

export interface DanmakuSectionProps {
  readonly drawer: DrawerStore;
  readonly projection: Accessor<PlayerDrawerProjection>;
  readonly contentWidth: Accessor<number>;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly reduced: Accessor<boolean>;
}

type DanmakuModeStr = '1' | '5' | '4';
type DanmakuAreaId = '0.25' | '0.5' | '0.75' | '1';

const MODE_ITEMS: readonly TabItem<DanmakuModeStr>[] = Object.freeze([
  { id: '1', label: '滚动' },
  { id: '5', label: '顶部' },
  { id: '4', label: '底部' },
]);

const AREA_ITEMS: readonly TabItem<DanmakuAreaId>[] = Object.freeze([
  { id: '0.25', label: '1/4' },
  { id: '0.5', label: '1/2' },
  { id: '0.75', label: '3/4' },
  { id: '1', label: '全屏' },
]);

function resolveAreaId(area: number): DanmakuAreaId {
  if (area <= 0.375) return '0.25';
  if (area <= 0.625) return '0.5';
  if (area <= 0.875) return '0.75';
  return '1';
}

function ColorSwatchButton(
  scope: Scope,
  hex: string,
  active: Accessor<boolean>,
  palette: Accessor<ThemePalette>,
  interactions: InteractionRegistry,
  onSelect: () => void,
): LimChild {
  const t = taffy();
  const interactive = useInteractive(scope, interactions, {
    onClick: onSelect,
    trackPress: true,
    trackHover: true,
    pressInScroll: true,
    a11y: () => ({
      role: A11yRole.Button,
      label: `弹幕颜色 ${hex}`,
      selected: active(),
    }),
  });

  const ringVisual = (): VisualSpec => {
    const p = palette();
    const on = active();
    return {
      shape: { kind: 'SelfRRect', radius: 14 },
      hit: HitMode.IgnoreSubtree,
      ...(on
        ? {
            underlay: [
              {
                op: 'shape',
                geometry: { kind: 'SelfRRect', radius: 14, inset: 1 },
                paint: {
                  style: 'Stroke',
                  strokeWidth: 2,
                  color: color4f(p.ink),
                  antiAlias: true,
                },
              },
            ],
          }
        : {}),
    };
  };

  const dotVisual = (): VisualSpec => ({
    shape: { kind: 'SelfRRect', radius: 10 },
    hit: HitMode.IgnoreSubtree,
    underlay: [
      { op: 'shape', paint: { color: color4f(hex), antiAlias: true } },
      {
        op: 'shape',
        geometry: { kind: 'SelfRRect', radius: 10, inset: 0.5 },
        paint: {
          style: 'Stroke',
          strokeWidth: 1,
          color: color4f('#ffffff', 0.36),
          antiAlias: true,
        },
      },
    ],
  });

  return LimNode(
    {
      style: fixed({
        display: t.Display.Flex,
        alignItems: t.AlignItems.Center,
        justifyContent: t.JustifyContent.Center,
        size: {
          width: t.Dimension.length(HIT_TARGET_MIN),
          height: t.Dimension.length(HIT_TARGET_MIN),
        },
        flexShrink: 0,
      }),
      visual: () => ({
        hit: HitMode.Auto,
        ...(interactive.pressed() ? { layer: { opacity: 0.78 } } : {}),
      }),
      attach: interactive.attach,
    },
    LimNode(
      {
        style: fixed({
          display: t.Display.Flex,
          alignItems: t.AlignItems.Center,
          justifyContent: t.JustifyContent.Center,
          size: { width: t.Dimension.length(28), height: t.Dimension.length(28) },
        }),
        visual: ringVisual,
      },
      LimNode({
        style: fixed({
          size: { width: t.Dimension.length(20), height: t.Dimension.length(20) },
        }),
        visual: dotVisual,
      }),
    ),
  );
}

interface SliderSpec {
  readonly key: 'opacity' | 'fontSize' | 'speed';
  readonly title: string;
  readonly min: number;
  readonly max: number;
  readonly step: number;
  readonly value: Accessor<number>;
  readonly display: Accessor<string>;
}

interface FilterSwitchSpec {
  readonly key: 'top' | 'bottom' | 'scroll' | 'overlap';
  readonly label: string;
  readonly checked: Accessor<boolean>;
  readonly onChange: (next: boolean) => void;
}

function StyleSliderRow(
  scope: Scope,
  spec: SliderSpec,
  sliderWidth: Accessor<number>,
  palette: Accessor<ThemePalette>,
  interactions: InteractionRegistry,
  onChange: (value: number) => void,
): LimChild {
  return Column(
    scope,
    { width: '100%', gap: 2 },
    Row(
      scope,
      { width: '100%', align: 'center', justify: 'between' },
      Text(scope, {
        text: fixed(spec.title),
        fontSize: fixed(TYPOGRAPHY.caption),
        color: () => color4f(palette().secondary),
        maxLines: fixed(1),
      }),
      Text(scope, {
        text: spec.display,
        fontSize: fixed(TYPOGRAPHY.micro),
        color: () => color4f(palette().muted),
        maxLines: fixed(1),
      }),
    ),
    Slider(scope, {
      value: spec.value,
      min: fixed(spec.min),
      max: fixed(spec.max),
      step: fixed(spec.step),
      width: sliderWidth,
      palette,
      interactions,
      a11yLabel: fixed(spec.title),
      onChange: (val) => {
        const rounded = Math.round(val * 100) / 100;
        onChange(rounded);
      },
    }),
  );
}

export function DanmakuSection(scope: Scope, props: DanmakuSectionProps): LimChild {
  const { drawer, projection, contentWidth, palette, interactions, reduced } = props;
  const styleSig = computed(() => projection().tracks.danmakuStyle);
  const sliderWidth = computed(() => Math.max(80, contentWidth() - 28));

  const opacitySlider: SliderSpec = {
    key: 'opacity',
    title: '透明度',
    min: 0.2,
    max: 1.0,
    step: 0.05,
    value: () => styleSig().opacity,
    display: () => `${Math.round(styleSig().opacity * 100)}%`,
  };

  const fontSizeSlider: SliderSpec = {
    key: 'fontSize',
    title: '字号',
    min: 14,
    max: 28,
    step: 1,
    value: () => styleSig().fontSize,
    display: () => `${Math.round(styleSig().fontSize)}px`,
  };

  const speedSlider: SliderSpec = {
    key: 'speed',
    title: '速度',
    min: 0.6,
    max: 1.6,
    step: 0.1,
    value: () => styleSig().speed,
    display: () => `${styleSig().speed.toFixed(1)}×`,
  };

  const switches: readonly FilterSwitchSpec[] = [
    {
      key: 'top',
      label: '屏蔽顶部',
      checked: () => !styleSig().top,
      onChange: (blocked) => drawer.setDanmakuStyleToggle('top', !blocked),
    },
    {
      key: 'bottom',
      label: '屏蔽底部',
      checked: () => !styleSig().bottom,
      onChange: (blocked) => drawer.setDanmakuStyleToggle('bottom', !blocked),
    },
    {
      key: 'scroll',
      label: '屏蔽滚动',
      checked: () => !styleSig().scroll,
      onChange: (blocked) => drawer.setDanmakuStyleToggle('scroll', !blocked),
    },
    {
      key: 'overlap',
      label: '防重叠',
      checked: () => styleSig().preventOverlap,
      onChange: (on) => drawer.setDanmakuStyleToggle('overlap', on),
    },
  ];

  return Column(
    scope,
    {
      width: contentWidth,
      gap: 14,
      shrink: 0,
      visual: fixed({ hit: HitMode.PassThroughSelf }),
    },
    Card(
      scope,
      {
        palette,
        width: contentWidth,
        radius: 12,
        background: () => palette().soft,
        outlined: true,
        padding: { left: 14, right: 8, top: 8, bottom: 8 },
        style: fixed({ flexShrink: 0 }),
      },
      Row(
        scope,
        { width: '100%', minHeight: HIT_TARGET_MIN, align: 'center', justify: 'between', gap: 10 },
        Column(
          scope,
          { grow: 1, shrink: 1, minWidth: 0, gap: 2 },
          Text(scope, {
            text: fixed('弹幕显示'),
            fontSize: fixed(TYPOGRAPHY.label),
            fontWeight: fixed(600),
            color: () => color4f(palette().ink),
            maxLines: fixed(1),
          }),
          Text(scope, {
            text: () => `共 ${projection().tracks.danmakuCount} 条弹幕`,
            fontSize: fixed(TYPOGRAPHY.micro),
            color: () => color4f(palette().muted),
            maxLines: fixed(1),
          }),
        ),
        Switch(scope, {
          checked: () => projection().tracks.danmakuEnabled,
          palette,
          interactions,
          reduced,
          pressInScroll: true,
          a11yLabel: fixed('弹幕总开关'),
          onChange: (next) => drawer.setDanmakuEnabled(next),
        }),
      ),
    ),
    Show({
      when: () => projection().tracks.danmakuStatus === 'error',
      children: (errScope) =>
        Card(
          errScope,
          {
            palette,
            width: contentWidth,
            radius: 12,
            background: () => palette().soft,
            outlined: true,
            padding: { left: 14, right: 12, top: 10, bottom: 10 },
          },
          Row(
            errScope,
            { width: '100%', align: 'center', justify: 'between', gap: 8 },
            Text(errScope, {
              text: () => projection().tracks.danmakuError || '弹幕加载失败',
              fontSize: fixed(TYPOGRAPHY.micro),
              color: () => color4f(palette().danger),
              maxLines: fixed(2),
              ellipsis: fixed(true),
              style: fixed({ flexGrow: 1, flexShrink: 1 }),
            }),
            Button(errScope, {
              variant: 'secondary',
              label: fixed('重试'),
              minHitHeight: HIT_TARGET_MIN,
              palette,
              interactions,
              reduced,
              onClick: () => drawer.retryTrack('danmaku'),
            }),
          ),
        ),
    }),
    Card(
      scope,
      {
        palette,
        width: contentWidth,
        radius: 12,
        background: () => palette().soft,
        outlined: true,
        padding: 12,
        style: fixed({ flexShrink: 0, gap: { height: taffy().LengthPercentage.length(10) } }),
      },
      Show({
        when: () => projection().authenticated,
        children: (sendScope) =>
          Column(
            sendScope,
            { width: '100%', gap: 10 },
            Row(
              sendScope,
              { width: '100%', align: 'center', gap: 8 },
              TextInput(sendScope, {
                value: drawer.danmakuDraft,
                onChange: (val) => drawer.setDanmakuDraft(val),
                onSubmit: () => {
                  drawer.sendDanmaku();
                },
                placeholder: fixed('发一条友善的弹幕…'),
                maxUtf16Len: UI_INTENT_LIMITS.danmakuText,
                height: HIT_TARGET_MIN,
                palette,
                interactions,
                reduced,
                a11yLabel: fixed('发送弹幕输入框'),
                style: fixed({ flexGrow: 1, flexShrink: 1 }),
              }),
              Button(sendScope, {
                variant: 'primary',
                label: fixed('发送'),
                minHitHeight: HIT_TARGET_MIN,
                disabled: () => drawer.danmakuDraft().trim().length === 0,
                palette,
                interactions,
                reduced,
                onClick: () => {
                  drawer.sendDanmaku();
                },
              }),
            ),
            SegmentedControl<DanmakuModeStr>(sendScope, {
              items: () => MODE_ITEMS,
              activeId: () => String(drawer.danmakuMode()) as DanmakuModeStr,
              onSelect: (id) => drawer.setDanmakuMode(Number(id) as 1 | 4 | 5),
              palette,
              interactions,
              reduced,
              width: () => Math.max(120, contentWidth() - 24),
              height: HIT_TARGET_MIN,
            }),
            Row(
              sendScope,
              { width: '100%', wrap: true, align: 'center', justify: 'between', gap: 2 },
              ...DRAWER_DANMAKU_COLORS.map((hex) =>
                ColorSwatchButton(
                  sendScope,
                  hex,
                  () => drawer.danmakuColor() === hex,
                  palette,
                  interactions,
                  () => drawer.setDanmakuColor(hex),
                ),
              ),
            ),
          ),
        fallback: (guestScope) =>
          Button(guestScope, {
            variant: 'secondary',
            label: fixed('登录后发送弹幕'),
            minHitHeight: HIT_TARGET_MIN,
            palette,
            interactions,
            reduced,
            style: fixed({ size: { width: taffy().Dimension.percent(1) } }),
            onClick: () => drawer.goLogin(),
          }),
      }),
    ),
    Card(
      scope,
      {
        palette,
        width: contentWidth,
        radius: 12,
        background: () => palette().soft,
        outlined: true,
        padding: { left: 14, right: 14, top: 12, bottom: 10 },
        style: fixed({ flexShrink: 0, gap: { height: taffy().LengthPercentage.length(10) } }),
      },
      StyleSliderRow(scope, opacitySlider, sliderWidth, palette, interactions, (val) =>
        drawer.setDanmakuStyleNumber('opacity', val),
      ),
      Column(
        scope,
        { width: '100%', gap: 6 },
        Text(scope, {
          text: fixed('显示区域'),
          fontSize: fixed(TYPOGRAPHY.caption),
          color: () => color4f(palette().secondary),
          maxLines: fixed(1),
        }),
        SegmentedControl<DanmakuAreaId>(scope, {
          items: () => AREA_ITEMS,
          activeId: () => resolveAreaId(styleSig().area),
          onSelect: (id) => drawer.setDanmakuStyleNumber('area', Number(id)),
          palette,
          interactions,
          reduced,
          width: sliderWidth,
          height: HIT_TARGET_MIN,
        }),
      ),
      StyleSliderRow(scope, fontSizeSlider, sliderWidth, palette, interactions, (val) =>
        drawer.setDanmakuStyleNumber('fontSize', val),
      ),
      StyleSliderRow(scope, speedSlider, sliderWidth, palette, interactions, (val) =>
        drawer.setDanmakuStyleNumber('speed', val),
      ),
    ),
    Card(
      scope,
      {
        palette,
        width: contentWidth,
        radius: 12,
        background: () => palette().soft,
        outlined: true,
        style: fixed({ flexShrink: 0 }),
      },
      For({
        each: () => switches,
        key: (sw) => sw.key,
        children: (swScope, item, index) =>
          Column(
            swScope,
            { width: '100%' },
            Show({
              when: () => index() > 0,
              children: (dScope) => Divider(dScope, { palette, inset: fixed(14) }),
            }),
            Row(
              swScope,
              {
                width: '100%',
                minHeight: 52,
                align: 'center',
                justify: 'between',
                padding: { left: 14, right: 8, top: 6, bottom: 6 },
              },
              Text(swScope, {
                text: () => item().label,
                fontSize: fixed(TYPOGRAPHY.caption),
                color: () => color4f(palette().ink),
                maxLines: fixed(1),
              }),
              Switch(swScope, {
                checked: () => item().checked(),
                palette,
                interactions,
                reduced,
                pressInScroll: true,
                a11yLabel: () => item().label,
                onChange: (next) => item().onChange(next),
              }),
            ),
          ),
      }),
    ),
  );
}
