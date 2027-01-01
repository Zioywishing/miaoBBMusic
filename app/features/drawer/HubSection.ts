/**
 * Playback settings hub overview (`HubSection`) displaying current value summaries
 * and section navigation rows (`>= 44 dp` hit targets) inside `PlayerDrawerHost`.
 */

import {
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
  Card,
  Column,
  Divider,
  Icon,
  IconActionButton,
  Row,
  Slider,
  Switch,
  Text,
  type IconName,
} from '../../components';
import type { PlayerDrawerProjection } from '../../contracts/drawer';
import type { DrawerStore } from '../../stores/drawer';
import { HIT_TARGET_MIN, TYPOGRAPHY, color4f, type ThemePalette } from '../../theme/tokens';
import { formatDurationMs } from '../../utils/format';
import { audio as audioLabel, quality as qualityLabel } from '../playback/quality';

export interface HubSectionProps {
  readonly drawer: DrawerStore;
  readonly projection: Accessor<PlayerDrawerProjection>;
  readonly contentWidth: Accessor<number>;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly reduced: Accessor<boolean>;
}

const ASPECT_LABELS: Readonly<Record<string, string>> = {
  fit: '适应',
  fill: '填充',
  '16:9': '16:9',
  '4:3': '4:3',
};

function resolveQualitySummary(p: PlayerDrawerProjection): string {
  const custom = p.qualityLabel.trim();
  if (custom.length > 0) return custom;
  return qualityLabel(p.quality, p.live);
}

function resolveAudioSummary(p: PlayerDrawerProjection): string {
  if (p.audioQuality === 0 || (p.audioQuality === 30251 && !p.mediaInfo.hires)) {
    return p.mediaInfo.audioCodec || '默认';
  }
  return audioLabel(p.audioQuality);
}

function resolveQueueEntry(p: PlayerDrawerProjection): readonly [string, string] {
  const q = p.queue;
  const episodes = q.episodes.length;
  const chapters = q.chapters.length;
  const parts = q.parts.length;
  if (!q.enabled) {
    if (episodes > 0) return ['合集', `${episodes} 集`];
    if (chapters > 0) return ['章节', `${chapters} 章`];
    if (parts > 1) return ['分 P', `${parts} P`];
    return [
      '播放模式',
      q.playMode === 'single' ? '单曲循环' : q.autoNext ? '自动连播' : '顺序播放',
    ];
  }
  const label = episodes > 0 ? '合集与队列' : chapters > 0 ? '章节与队列' : '播放队列与分 P';
  const summary =
    q.items.length > 0
      ? `${q.items.length} 首`
      : episodes > 0
        ? `合集 · ${episodes} 集`
        : chapters > 0
          ? `章节 · ${chapters} 章`
          : `${parts} P`;
  return [label, summary];
}

function resolveSubtitleSummary(p: PlayerDrawerProjection): string {
  const t = p.tracks;
  if (t.catalogStatus === 'loading') return '加载中';
  if (t.choices.length === 0) return t.needLoginForSubtitles ? '需登录' : '暂无';
  if (!t.subtitlesEnabled) return '已关';
  const active = t.choices.find((c) => c.activePrimary);
  return active ? active.label || '本地歌词' : '已开启';
}

function resolveLoopSummary(p: PlayerDrawerProjection): string {
  if (p.loopA !== null && p.loopB !== null) {
    return `${formatDurationMs(p.loopA)}–${formatDurationMs(p.loopB)}`;
  }
  return p.bookmarks.length > 0 ? `${p.bookmarks.length} 个书签` : '未设置';
}

interface HubLinkRowProps {
  readonly icon: IconName;
  readonly label: string | Accessor<string>;
  readonly summary: Accessor<string>;
  readonly disabled?: Accessor<boolean> | undefined;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly onClick: () => void;
}

function HubLinkRow(scope: Scope, props: HubLinkRowProps): LimChild {
  const t = taffy();
  const labelText = typeof props.label === 'function' ? props.label : () => props.label as string;
  const isDisabled = computed(() => props.disabled?.() ?? false);
  const interactive = useInteractive(scope, props.interactions, {
    onClick: () => {
      if (!isDisabled()) props.onClick();
    },
    trackPress: true,
    trackHover: true,
    pressInScroll: true,
    a11y: () => ({
      role: A11yRole.Button,
      label: `${labelText()} ${props.summary()}`.trim(),
      disabled: isDisabled(),
    }),
  });

  const visual = (): VisualSpec => {
    const p = props.palette();
    const disabled = isDisabled();
    const hovered = !disabled && interactive.hovered();
    const pressed = !disabled && interactive.pressed();
    return {
      hit: disabled ? HitMode.IgnoreSubtree : HitMode.Auto,
      ...(hovered ? { underlay: [{ op: 'shape', paint: { color: color4f(p.hover) } }] } : {}),
      ...(disabled ? { layer: { opacity: 0.45 } } : pressed ? { layer: { opacity: 0.78 } } : {}),
    };
  };

  return LimNode(
    {
      style: fixed({
        display: t.Display.Flex,
        flexDirection: t.FlexDirection.Row,
        alignItems: t.AlignItems.Center,
        gap: { width: t.LengthPercentage.length(10) },
        minSize: { height: t.Dimension.length(HIT_TARGET_MIN) },
        size: { width: t.Dimension.percent(1) },
        padding: {
          left: t.LengthPercentage.length(14),
          right: t.LengthPercentage.length(12),
          top: t.LengthPercentage.length(8),
          bottom: t.LengthPercentage.length(8),
        },
      }),
      visual,
      attach: interactive.attach,
    },
    Icon(scope, {
      name: fixed(props.icon),
      size: fixed(16),
      color: () => color4f(props.palette().secondary),
    }),
    Text(scope, {
      text: labelText,
      fontSize: fixed(TYPOGRAPHY.caption),
      fontWeight: fixed(500),
      color: () => color4f(props.palette().ink),
      maxLines: fixed(1),
      ellipsis: fixed(true),
      style: fixed({ flexGrow: 1, flexShrink: 1, minSize: { width: t.Dimension.length(0) } }),
    }),
    Text(scope, {
      text: props.summary,
      fontSize: fixed(TYPOGRAPHY.micro),
      fontWeight: fixed(400),
      color: () => color4f(props.palette().muted),
      maxLines: fixed(1),
      ellipsis: fixed(true),
      style: fixed({ flexShrink: 1, maxSize: { width: t.Dimension.length(140) } }),
    }),
    Icon(scope, {
      name: fixed('chevron'),
      size: fixed(15),
      color: () => color4f(props.palette().muted),
    }),
  );
}

function GroupLabel(scope: Scope, title: string, palette: Accessor<ThemePalette>): LimChild {
  const t = taffy();
  return Text(scope, {
    text: fixed(title),
    fontSize: fixed(TYPOGRAPHY.micro),
    fontWeight: fixed(600),
    color: () => color4f(palette().muted),
    maxLines: fixed(1),
    style: fixed({ padding: { left: t.LengthPercentage.length(4) } }),
  });
}

export function HubSection(scope: Scope, props: HubSectionProps): LimChild {
  const t = taffy();
  const { drawer, projection, contentWidth, palette, interactions, reduced } = props;
  const sliderWidth = computed(() => Math.max(80, contentWidth() - 80));

  const sectionCard = (cardScope: Scope, ...children: LimChild[]): LimChild =>
    Card(
      cardScope,
      {
        palette,
        width: contentWidth,
        radius: 12,
        background: () => palette().soft,
        outlined: true,
        style: fixed({ flexShrink: 0 }),
      },
      ...children,
    );

  return Column(
    scope,
    { width: contentWidth, gap: 14, shrink: 0, visual: fixed({ hit: HitMode.PassThroughSelf }) },
    Column(
      scope,
      { width: contentWidth, gap: 6, shrink: 0 },
      GroupLabel(scope, '播放', palette),
      sectionCard(
        scope,
        HubLinkRow(scope, {
          icon: 'film',
          label: '画质',
          summary: () => resolveQualitySummary(projection()),
          disabled: () => projection().pending || projection().videoQualities.length === 0,
          palette,
          interactions,
          onClick: () => drawer.selectSection('quality'),
        }),
        Show({
          when: () => projection().live,
          children: (s) =>
            Column(
              s,
              { width: '100%' },
              Divider(s, { palette, inset: fixed(14) }),
              HubLinkRow(s, {
                icon: 'live',
                label: '线路',
                summary: () => {
                  const p = projection();
                  return p.liveLines[p.liveLineIndex] ?? `线路 ${p.liveLineIndex + 1}`;
                },
                disabled: () => projection().pending || projection().liveLines.length === 0,
                palette,
                interactions,
                onClick: () => drawer.selectSection('line'),
              }),
            ),
        }),
        Show({
          when: () => !projection().live,
          children: (s) =>
            Column(
              s,
              { width: '100%' },
              Divider(s, { palette, inset: fixed(14) }),
              HubLinkRow(s, {
                icon: 'headphones',
                label: '音质',
                summary: () => resolveAudioSummary(projection()),
                disabled: () => projection().pending || projection().audioQualities.length === 0,
                palette,
                interactions,
                onClick: () => drawer.selectSection('audio'),
              }),
              Divider(s, { palette, inset: fixed(14) }),
              HubLinkRow(s, {
                icon: 'gauge',
                label: '倍速',
                summary: () => `${projection().speed}×`,
                palette,
                interactions,
                onClick: () => drawer.selectSection('speed'),
              }),
            ),
        }),
        Divider(scope, { palette, inset: fixed(14) }),
        Column(
          scope,
          {
            width: '100%',
            padding: { left: 14, right: 12, top: 8, bottom: 4 },
            gap: 2,
          },
          Row(
            scope,
            { width: '100%', align: 'center', justify: 'between' },
            Text(scope, {
              text: fixed('音量'),
              fontSize: fixed(TYPOGRAPHY.caption),
              fontWeight: fixed(500),
              color: () => color4f(palette().ink),
              maxLines: fixed(1),
            }),
            Text(scope, {
              text: () => `${Math.round(projection().volume * 100)}%`,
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
              iconSize: fixed(17),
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
              a11yLabel: fixed('播放音量'),
              onChange: (val) => drawer.setVolume(Math.round(val * 20) / 20),
            }),
          ),
        ),
        Show({
          when: () => !projection().live && projection().showDanmaku,
          children: (s) =>
            Column(
              s,
              { width: '100%' },
              Divider(s, { palette, inset: fixed(14) }),
              HubLinkRow(s, {
                icon: 'comment',
                label: '弹幕设置与发送',
                summary: () => {
                  const tInfo = projection().tracks;
                  return tInfo.danmakuEnabled ? `已开 · ${tInfo.danmakuCount}` : '已关';
                },
                palette,
                interactions,
                onClick: () => drawer.selectSection('danmaku'),
              }),
            ),
        }),
        Show({
          when: () => !projection().live,
          children: (s) =>
            Column(
              s,
              { width: '100%' },
              Divider(s, { palette, inset: fixed(14) }),
              HubLinkRow(s, {
                icon: 'queue',
                label: () => resolveQueueEntry(projection())[0],
                summary: () => resolveQueueEntry(projection())[1],
                palette,
                interactions,
                onClick: () => drawer.selectSection('queue'),
              }),
            ),
        }),
        Divider(scope, { palette, inset: fixed(14) }),
        HubLinkRow(scope, {
          icon: 'camera',
          label: '截取当前画面',
          summary: () => '',
          palette,
          interactions,
          onClick: () => drawer.screenshot(),
        }),
        Divider(scope, { palette, inset: fixed(14) }),
        HubLinkRow(scope, {
          icon: 'flip-horizontal',
          label: '画面设置',
          summary: () => {
            const p = projection();
            const base = ASPECT_LABELS[p.aspectRatio] ?? '适应';
            return p.mirrorHorizontal ? `${base} · 镜像` : base;
          },
          palette,
          interactions,
          onClick: () => drawer.selectSection('display'),
        }),
        Show({
          when: () => !projection().live,
          children: (s) =>
            Column(
              s,
              { width: '100%' },
              Divider(s, { palette, inset: fixed(14) }),
              HubLinkRow(s, {
                icon: 'downloads',
                label: '缓存到本地',
                summary: () => (projection().download.pending ? '添加中' : '视频 / 音频'),
                disabled: () => projection().download.pending,
                palette,
                interactions,
                onClick: () => drawer.selectSection('download'),
              }),
            ),
        }),
        Divider(scope, { palette, inset: fixed(14) }),
        HubLinkRow(scope, {
          icon: 'info',
          label: '媒体信息',
          summary: () => {
            const p = projection();
            if (p.mediaInfo.offline) return '本地缓存';
            if (p.mediaInfo.hires) return 'Hi-Res FLAC';
            return p.audioOnly ? resolveAudioSummary(p) : resolveQualitySummary(p);
          },
          palette,
          interactions,
          onClick: () => drawer.selectSection('info'),
        }),
      ),
    ),
    Column(
      scope,
      { width: contentWidth, gap: 6, shrink: 0 },
      GroupLabel(scope, '扩展与工具', palette),
      sectionCard(
        scope,
        Row(
          scope,
          {
            width: '100%',
            minHeight: HIT_TARGET_MIN,
            align: 'center',
            justify: 'between',
            padding: { left: 14, right: 8, top: 6, bottom: 6 },
            gap: 10,
          },
          Row(
            scope,
            { align: 'center', gap: 10, grow: 1, shrink: 1, minWidth: 0 },
            Icon(scope, {
              name: fixed('headphones'),
              size: fixed(16),
              color: () => color4f(palette().secondary),
            }),
            Text(scope, {
              text: fixed('纯听省电模式'),
              fontSize: fixed(TYPOGRAPHY.caption),
              fontWeight: fixed(500),
              color: () => color4f(palette().ink),
              maxLines: fixed(1),
              ellipsis: fixed(true),
              style: fixed({ flexShrink: 1, minSize: { width: t.Dimension.length(0) } }),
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
        Show({
          when: () => !projection().live && projection().showSubtitles,
          children: (s) =>
            Column(
              s,
              { width: '100%' },
              Divider(s, { palette, inset: fixed(14) }),
              HubLinkRow(s, {
                icon: 'captions',
                label: '字幕',
                summary: () => resolveSubtitleSummary(projection()),
                palette,
                interactions,
                onClick: () => drawer.selectSection('subtitles'),
              }),
            ),
        }),
        Show({
          when: () => !projection().live,
          children: (s) =>
            Column(
              s,
              { width: '100%' },
              Divider(s, { palette, inset: fixed(14) }),
              HubLinkRow(s, {
                icon: 'repeat',
                label: '区间循环与书签',
                summary: () => resolveLoopSummary(projection()),
                palette,
                interactions,
                onClick: () => drawer.selectSection('loop'),
              }),
            ),
        }),
        Divider(scope, { palette, inset: fixed(14) }),
        HubLinkRow(scope, {
          icon: 'clock',
          label: '定时关闭',
          summary: () => {
            const p = projection();
            if (p.sleepFading) return '音量渐弱中';
            if (p.sleepMode === 'end-of-track') return '播完当前停止';
            if (p.sleepMode === 'end-of-queue') return '播完队列停止';
            if (p.sleepRemainingMinutes != null && p.sleepRemainingMinutes > 0) {
              return `${Math.ceil(p.sleepRemainingMinutes)} 分钟`;
            }
            return p.sleepLabel || '关闭';
          },
          palette,
          interactions,
          onClick: () => drawer.selectSection('sleep'),
        }),
      ),
    ),
    Column(
      scope,
      { width: contentWidth, gap: 6, shrink: 0 },
      GroupLabel(scope, '插件', palette),
      sectionCard(
        scope,
        HubLinkRow(scope, {
          icon: 'plugins',
          label: '管理插件',
          summary: () => {
            const pl = projection().plugins;
            const total = pl.activeCount + (pl.externalEffect ? 1 : 0);
            if (pl.bypassed) return '已全部直通';
            return total > 0 ? `已启用 ${total} 项` : '未启用';
          },
          palette,
          interactions,
          onClick: () => drawer.selectSection('plugins'),
        }),
      ),
    ),
  );
}
