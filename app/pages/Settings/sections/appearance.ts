import { LimNode, computed, fixed, type LimChild, type Scope } from '@lim/signals-runtime';
import {
  ClipScope,
  HitMode,
  taffy,
  type DrawOp,
  type TaffyStyle,
  type VisualSpec,
} from '@lim/ui-core';
import { A11yRole, useInteractive } from '@lim/signals-widgets';
import { Column, Grid, Text } from '../../../components';
import { THEME_OPTIONS, type ThemeModeValue } from '../../../stores/settings';
import { TYPOGRAPHY, color4f, resolvePalette, type ThemePalette } from '../../../theme/tokens';
import type { Fields } from '../../../utils/scalars';
import { appearance } from '../controls';
import {
  SettingsSectionCard,
  SettingsSelectRow,
  isTouchMode,
  type SettingsSectionRenderCtx,
} from './shared';

const THEME_PREVIEW_TEAL = '#81a4a0';
const THEME_PREVIEW_WARM = '#d1a374';

function buildThemePreviewVisual(
  cw: number,
  ch: number,
  sidesDark: readonly [boolean, boolean],
  active: boolean,
  p: ThemePalette,
): VisualSpec {
  const halfW = cw * 0.5;
  const leftPalette = resolvePalette(sidesDark[0]);
  const rightPalette = resolvePalette(sidesDark[1]);
  const thumbH = ch * 0.31;
  const leftBx = 8;
  const rightBx = halfW + 3;
  const sideBw = Math.max(4, halfW - 11);

  const underlay: DrawOp[] = [
    {
      op: 'shape',
      geometry: { kind: 'Rect', rect: { x: 0, y: 0, width: halfW, height: ch } },
      paint: { color: color4f(leftPalette.surface), antiAlias: true },
    },
    {
      op: 'shape',
      geometry: { kind: 'Rect', rect: { x: halfW, y: 0, width: cw - halfW, height: ch } },
      paint: { color: color4f(rightPalette.surface), antiAlias: true },
    },
  ];

  const contentOps: DrawOp[] = [
    {
      op: 'shape',
      geometry: {
        kind: 'RRect',
        rect: { x: leftBx, y: 14, width: sideBw, height: thumbH },
        radius: 6,
      },
      paint: { color: color4f(THEME_PREVIEW_TEAL), antiAlias: true },
    },
    {
      op: 'shape',
      geometry: {
        kind: 'RRect',
        rect: { x: leftBx, y: thumbH + 21, width: sideBw * 0.9, height: 4 },
        radius: 2,
      },
      paint: { color: color4f(leftPalette.ink), antiAlias: true },
    },
    {
      op: 'shape',
      geometry: {
        kind: 'RRect',
        rect: { x: leftBx, y: thumbH + 30, width: sideBw * 0.56, height: 3 },
        radius: 1.5,
      },
      paint: { color: color4f(leftPalette.muted), antiAlias: true },
    },
    {
      op: 'shape',
      geometry: {
        kind: 'RRect',
        rect: { x: rightBx, y: 14, width: sideBw, height: thumbH },
        radius: 6,
      },
      paint: { color: color4f(THEME_PREVIEW_WARM), antiAlias: true },
    },
    {
      op: 'shape',
      geometry: {
        kind: 'RRect',
        rect: { x: rightBx, y: thumbH + 21, width: sideBw * 0.9, height: 4 },
        radius: 2,
      },
      paint: { color: color4f(rightPalette.ink), antiAlias: true },
    },
    {
      op: 'shape',
      geometry: {
        kind: 'RRect',
        rect: { x: rightBx, y: thumbH + 30, width: sideBw * 0.56, height: 3 },
        radius: 1.5,
      },
      paint: { color: color4f(rightPalette.muted), antiAlias: true },
    },
    {
      op: 'shape',
      geometry: {
        kind: 'RRect',
        rect: { x: cw * 0.24, y: ch - 30, width: cw * 0.52, height: 20 },
        radius: 10,
      },
      paint: { color: color4f(p.soft), antiAlias: true },
    },
    ...[0, 1, 2].map((n): DrawOp => ({
      op: 'shape',
      geometry: {
        kind: 'RRect',
        rect: { x: cw * (0.37 + 0.13 * n) - 2, y: ch - 22, width: 4, height: 4 },
        radius: 2,
      },
      paint: { color: color4f(p.secondary), antiAlias: true },
    })),
  ];

  const strokeWidth = active ? 2 : 1;
  const strokeInset = strokeWidth * 0.5;
  const overlay: DrawOp[] = [
    {
      op: 'shape',
      geometry: {
        kind: 'RRect',
        rect: {
          x: strokeInset,
          y: strokeInset,
          width: Math.max(0, cw - strokeWidth),
          height: Math.max(0, ch - strokeWidth),
        },
        radius: Math.max(0, 15 - strokeInset),
      },
      paint: {
        style: 'Stroke',
        strokeWidth,
        color: color4f(active ? p.ink : p.line),
        antiAlias: true,
      },
    },
  ];

  return {
    shape: {
      kind: 'RRect',
      rect: { x: 0, y: 0, width: cw, height: ch },
      radius: 15,
    },
    clip: ClipScope.All,
    hit: HitMode.IgnoreSubtree,
    underlay,
    content: contentOps,
    overlay,
  };
}

export function SettingsAppearanceSection(scope: Scope, ctx: SettingsSectionRenderCtx): LimChild {
  const t = taffy();
  const cardWidth = computed(() => Math.max(40, (ctx.contentWidth() - 24) / 3));
  const cardHeight = computed(() => Math.min(172, Math.max(108, cardWidth() * 1.26)));
  const controlH = computed(() => (isTouchMode(ctx.width(), ctx.store.coarse()) ? 44 : 36));
  const appearancePlan = computed(() => appearance(ctx.store.values() as Fields));
  const glassRow = computed(() => appearancePlan().rows[0]);

  const themeCards = THEME_OPTIONS.map(([modeValue, label]) => {
    const sidesDark: readonly [boolean, boolean] = [modeValue === 'dark', modeValue !== 'light'];
    const isActive = computed(() => ctx.store.themeMode() === modeValue);

    const interactive = useInteractive(scope, ctx.interactions, {
      onClick: () => ctx.store.selectTheme(modeValue as ThemeModeValue),
      trackPress: true,
      trackHover: true,
      pressInScroll: true,
      a11y: () => ({
        role: A11yRole.Button,
        label,
        selected: isActive(),
        disabled: ctx.store.pending(),
      }),
    });

    const previewStyle = computed<TaffyStyle>(() => ({
      flexShrink: 0,
      size: {
        width: t.Dimension.length(cardWidth()),
        height: t.Dimension.length(cardHeight()),
      },
    }));

    const previewVisual = computed<VisualSpec>(() =>
      buildThemePreviewVisual(cardWidth(), cardHeight(), sidesDark, isActive(), ctx.palette()),
    );

    return Column(
      scope,
      {
        align: 'center',
        gap: 8,
        visual: (): VisualSpec => {
          const spec: VisualSpec = { hit: HitMode.Auto };
          if (ctx.store.pending()) {
            spec.layer = { opacity: 0.55 };
          } else if (interactive.pressed()) {
            spec.layer = { opacity: 0.82 };
          }
          return spec;
        },
        attach: interactive.attach,
      },
      LimNode({
        style: previewStyle,
        visual: previewVisual,
      }),
      Text(scope, {
        text: fixed(label),
        fontSize: fixed(TYPOGRAPHY.label),
        fontWeight: () => (isActive() ? 700 : 400),
        color: () => color4f(ctx.palette().ink),
        align: fixed('center'),
        maxLines: fixed(1),
      }),
    );
  });

  const glassTitle = computed(() => glassRow()?.title ?? '材质');
  const glassHint = computed(
    () => glassRow()?.hint ?? '质量版以全分辨率渲染，性能版降低模糊层采样精度',
  );
  const glassSelectLabel = computed(() => glassRow()?.control.label ?? ctx.store.glassModeLabel());

  return Column(
    scope,
    {
      width: ctx.contentWidth,
      gap: 24,
      shrink: 0,
    },
    Grid(
      scope,
      {
        columns: 3,
        gap: 12,
        width: ctx.contentWidth,
      },
      ...themeCards,
    ),
    Column(
      scope,
      {
        width: ctx.contentWidth,
        gap: 12,
        shrink: 0,
      },
      Text(scope, {
        text: () => appearancePlan().title,
        fontSize: fixed(TYPOGRAPHY.body),
        fontWeight: fixed(700),
        color: () => color4f(ctx.palette().ink),
        maxLines: fixed(1),
        a11yRole: fixed(A11yRole.Heading),
        a11yLevel: fixed(2),
      }),
      SettingsSectionCard(
        scope,
        ctx,
        SettingsSelectRow(scope, ctx, {
          title: glassTitle,
          hint: glassHint,
          selectLabel: glassSelectLabel,
          a11yLabel: '材质',
          showTopDivider: false,
          controlHeight: controlH,
          onSelect: (anchor) => ctx.store.openSelectMenu('glassMode', anchor),
        }),
      ),
    ),
  );
}
