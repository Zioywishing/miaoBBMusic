/**
 * Display settings controls (`DisplaySection`):
 * aligns 1:1 with `0.4.0 @ 6d8dfca` (`画面设置`):
 * aspect ratio segmented selector and horizontal mirror toggle
 * (audio-focus and volume live in `HubSection`).
 */

import { fixed, type Accessor, type LimChild, type Scope } from '@lim/signals-runtime';
import { HitMode, taffy } from '@lim/ui-core';
import type { InteractionRegistry } from '@lim/signals-widgets';
import { Card, Column, Row, SegmentedControl, Switch, Text, type TabItem } from '../../components';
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

  return Column(
    scope,
    {
      width: contentWidth,
      gap: 16,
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
          minHeight: 68,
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
    ),
  );
}
