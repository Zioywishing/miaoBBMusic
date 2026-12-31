/**
 * Display & audio output controls (`DisplaySection`):
 * aspect ratio segmented selector, horizontal mirror toggle, audio-only/focus toggles,
 * and volume slider with mute toggle.
 */

import { computed, fixed, type Accessor, type LimChild, type Scope } from '@lim/signals-runtime';
import { HitMode, taffy } from '@lim/ui-core';
import type { InteractionRegistry } from '@lim/signals-widgets';
import {
  Card,
  Column,
  Divider,
  IconActionButton,
  Row,
  SegmentedControl,
  Slider,
  Switch,
  Text,
  type TabItem,
} from '../../components';
import type { PlayerDrawerProjection } from '../../contracts/drawer';
import type { DrawerStore } from '../../stores/drawer';
import { HIT_TARGET_MIN, TYPOGRAPHY, color4f, type ThemePalette } from '../../theme/tokens';

export interface DisplaySectionProps {
  readonly drawer: DrawerStore;
  readonly projection: Accessor<PlayerDrawerProjection>;
  readonly contentWidth: Accessor<number>;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly reduced: Accessor<boolean>;
}

type AspectId = 'fit' | 'fill' | '16:9' | '4:3';

const ASPECT_ITEMS: readonly TabItem<AspectId>[] = Object.freeze([
  { id: 'fit', label: '适应' },
  { id: 'fill', label: '填充' },
  { id: '16:9', label: '16:9' },
  { id: '4:3', label: '4:3' },
]);

export function DisplaySection(scope: Scope, props: DisplaySectionProps): LimChild {
  const t = taffy();
  const { drawer, projection, contentWidth, palette, interactions, reduced } = props;
  const sliderWidth = computed(() => Math.max(80, contentWidth() - 80));

  return Column(
    scope,
    {
      width: contentWidth,
      gap: 14,
      shrink: 0,
      visual: fixed({ hit: HitMode.PassThroughSelf }),
    },
    Column(
      scope,
      { width: contentWidth, gap: 8, shrink: 0 },
      Text(scope, {
        text: fixed('画面比例'),
        fontSize: fixed(TYPOGRAPHY.micro),
        fontWeight: fixed(600),
        color: () => color4f(palette().muted),
        maxLines: fixed(1),
        style: fixed({ padding: { left: t.LengthPercentage.length(4) } }),
      }),
      SegmentedControl<AspectId>(scope, {
        items: () => ASPECT_ITEMS,
        activeId: () => projection().aspectRatio,
        onSelect: (ratio) => drawer.setAspect(ratio),
        palette,
        interactions,
        reduced,
        width: contentWidth,
        height: HIT_TARGET_MIN,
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
        style: fixed({ flexShrink: 0 }),
      },
      Row(
        scope,
        {
          width: '100%',
          minHeight: 60,
          align: 'center',
          justify: 'between',
          gap: 12,
          padding: { left: 14, right: 8, top: 10, bottom: 10 },
        },
        Column(
          scope,
          { grow: 1, shrink: 1, minWidth: 0, gap: 2 },
          Text(scope, {
            text: fixed('水平镜像'),
            fontSize: fixed(TYPOGRAPHY.caption),
            fontWeight: fixed(500),
            color: () => color4f(palette().ink),
            maxLines: fixed(1),
          }),
          Text(scope, {
            text: fixed('仅翻转视频画面，不倒置弹幕与字幕'),
            fontSize: fixed(TYPOGRAPHY.micro),
            color: () => color4f(palette().muted),
            maxLines: fixed(2),
            ellipsis: fixed(true),
          }),
        ),
        Switch(scope, {
          checked: () => projection().mirrorHorizontal,
          palette,
          interactions,
          reduced,
          pressInScroll: true,
          a11yLabel: fixed('水平镜像'),
          onChange: (next) => drawer.setMirror(next),
        }),
      ),
      Divider(scope, { palette, inset: fixed(14) }),
      Row(
        scope,
        {
          width: '100%',
          minHeight: 60,
          align: 'center',
          justify: 'between',
          gap: 12,
          padding: { left: 14, right: 8, top: 10, bottom: 10 },
        },
        Column(
          scope,
          { grow: 1, shrink: 1, minWidth: 0, gap: 2 },
          Text(scope, {
            text: fixed('纯听省电模式'),
            fontSize: fixed(TYPOGRAPHY.caption),
            fontWeight: fixed(500),
            color: () => color4f(palette().ink),
            maxLines: fixed(1),
          }),
          Text(scope, {
            text: () =>
              projection().audioOnly
                ? '当前为纯音频输出，视频画面已停用'
                : '关闭视频解码仅保留音频，显著降低耗电',
            fontSize: fixed(TYPOGRAPHY.micro),
            color: () => color4f(palette().muted),
            maxLines: fixed(2),
            ellipsis: fixed(true),
          }),
        ),
        Switch(scope, {
          checked: () => projection().audioFocus,
          palette,
          interactions,
          reduced,
          pressInScroll: true,
          a11yLabel: fixed('纯听省电模式'),
          onChange: (next) => drawer.setAudioFocus(next),
        }),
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
        padding: { left: 14, right: 12, top: 10, bottom: 8 },
        style: fixed({ flexShrink: 0 }),
      },
      Row(
        scope,
        { width: '100%', align: 'center', justify: 'between' },
        Text(scope, {
          text: fixed('播放音量'),
          fontSize: fixed(TYPOGRAPHY.caption),
          fontWeight: fixed(500),
          color: () => color4f(palette().ink),
          maxLines: fixed(1),
        }),
        Text(scope, {
          text: () => (projection().muted ? '已静音' : `${Math.round(projection().volume * 100)}%`),
          fontSize: fixed(TYPOGRAPHY.micro),
          color: () => color4f(palette().muted),
          maxLines: fixed(1),
        }),
      ),
      Row(
        scope,
        { width: '100%', align: 'center', gap: 6 },
        IconActionButton(scope, {
          icon: () => (projection().muted || projection().volume <= 0 ? 'muted' : 'volume'),
          size: fixed(HIT_TARGET_MIN),
          iconSize: fixed(18),
          tone: fixed('ghost'),
          label: () => (projection().muted ? '取消静音' : '静音'),
          palette,
          reduced,
          interactions,
          onClick: () => drawer.toggleMute(),
        }),
        Slider(scope, {
          value: () => projection().volume,
          min: fixed(0),
          max: fixed(1),
          step: fixed(0.05),
          width: sliderWidth,
          palette,
          interactions,
          a11yLabel: fixed('音量滑块'),
          onChange: (val) => drawer.setVolume(Math.round(val * 20) / 20),
        }),
      ),
    ),
  );
}
