/**
 * Lightweight selection and media diagnostics views (`MediaSelectSection`):
 * covers `quality`, `line`, `audio`, `speed`, and `info` drawer sections.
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
import { Card, Column, Divider, Icon, Row, Text } from '../../components';
import type { DrawerMediaInfo, PlayerDrawerProjection } from '../../contracts/drawer';
import type { DrawerStore } from '../../stores/drawer';
import { HIT_TARGET_MIN, TYPOGRAPHY, color4f, type ThemePalette } from '../../theme/tokens';
import { formatLiveLineLabel } from '../playback/LiveOptions';
import { audio as formatAudioQuality, quality as formatVideoQuality } from '../playback/quality';

export interface MediaSelectSectionProps {
  readonly drawer: DrawerStore;
  readonly projection: Accessor<PlayerDrawerProjection>;
  readonly contentWidth: Accessor<number>;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly reduced: Accessor<boolean>;
  readonly liveRowHeight?: Accessor<number | undefined> | undefined;
}

const SPEED_OPTIONS = Object.freeze([0.5, 0.6, 0.75, 0.8, 0.9, 1, 1.25, 1.5, 2] as const);

interface SelectOption {
  readonly key: string;
  readonly label: string;
  readonly active: boolean;
  readonly onSelect: () => void;
}

function OptionRow(
  scope: Scope,
  item: Accessor<SelectOption>,
  palette: Accessor<ThemePalette>,
  interactions: InteractionRegistry,
  liveRowHeight?: Accessor<number | undefined>,
): LimChild {
  const t = taffy();
  const interactive = useInteractive(scope, interactions, {
    onClick: () => item().onSelect(),
    trackPress: true,
    trackHover: true,
    pressInScroll: true,
    a11y: () => ({
      role: A11yRole.Button,
      label: item().label,
      selected: item().active,
    }),
  });

  const visual = (): VisualSpec => {
    const p = palette();
    const active = item().active;
    const hovered = interactive.hovered();
    const pressed = interactive.pressed();
    const bg = active ? p.soft : hovered ? p.hover : '';
    return {
      shape: { kind: 'SelfRRect', radius: 10 },
      hit: HitMode.Auto,
      ...(bg.length > 0
        ? {
            underlay: [
              { op: 'shape', paint: { color: color4f(bg), antiAlias: true } },
              ...(active
                ? [
                    {
                      op: 'shape' as const,
                      geometry: { kind: 'SelfRRect' as const, radius: 10, inset: 0.5 },
                      paint: {
                        style: 'Stroke' as const,
                        strokeWidth: 1,
                        color: color4f(p.strong),
                        antiAlias: true,
                      },
                    },
                  ]
                : []),
            ],
          }
        : {}),
      ...(pressed ? { layer: { opacity: 0.8 } } : {}),
    };
  };

  return LimNode(
    {
      style: () => ({
        display: t.Display.Flex,
        flexDirection: t.FlexDirection.Row,
        alignItems: t.AlignItems.Center,
        justifyContent: t.JustifyContent.SpaceBetween,
        gap: { width: t.LengthPercentage.length(8) },
        size: { width: t.Dimension.percent(1) },
        flexShrink: 0,
        minSize: { height: t.Dimension.length(liveRowHeight?.() ?? HIT_TARGET_MIN) },
        padding: {
          left: t.LengthPercentage.length(liveRowHeight?.() ? 10.4 : 14),
          right: t.LengthPercentage.length(liveRowHeight?.() ? 10.4 : 14),
          top: t.LengthPercentage.length(8),
          bottom: t.LengthPercentage.length(8),
        },
      }),
      visual,
      attach: interactive.attach,
    },
    Text(scope, {
      text: () => item().label,
      fontSize: () => (liveRowHeight?.() ? 13 : TYPOGRAPHY.label),
      fontWeight: () => (item().active ? 600 : 400),
      color: () => color4f(item().active ? palette().ink : palette().secondary),
      maxLines: fixed(1),
      ellipsis: fixed(true),
      style: fixed({ flexGrow: 1, flexShrink: 1, minSize: { width: t.Dimension.length(0) } }),
    }),
    Show({
      when: () => item().active,
      children: (s) =>
        Icon(s, {
          name: fixed('check'),
          size: fixed(16),
          color: () => color4f(palette().ink),
        }),
    }),
  );
}

interface InfoRow {
  readonly key: string;
  readonly label: string;
  readonly value: string;
  readonly muted?: boolean | undefined;
}

function buildInfoRows(info: DrawerMediaInfo): readonly InfoRow[] {
  const rows: InfoRow[] = [];
  const qText =
    info.qualityLabel.trim() ||
    (info.quality > 0 ? formatVideoQuality(info.quality, info.live) : '—');
  const hasQuality = info.qualityLabel.trim().length > 0 || info.quality > 0;
  const hasDimensions = info.width > 0 && info.height > 0;

  if (info.offline) {
    rows.push({ key: 'source', label: '播放来源', value: '本地离线缓存' });
  }
  if (info.live && hasQuality && hasDimensions) {
    rows.push({ key: 'quality', label: '画质', value: qText });
  }
  if (info.live && info.lineLabel.trim().length > 0) {
    rows.push({ key: 'line', label: '线路', value: info.lineLabel.trim() });
  }
  const dimText = info.audioOnly
    ? '仅音频'
    : hasDimensions
      ? `${info.width} × ${info.height}${info.fps > 0 ? ` · ${Math.round(info.fps * 100) / 100}fps` : ''}`
      : hasQuality
        ? qText
        : '—';
  rows.push({ key: 'dimensions', label: '视频规格', value: dimText });
  if (!info.audioOnly) {
    rows.push({ key: 'vcodec', label: '视频编码', value: info.videoCodec || '—' });
  }
  const audioBase =
    info.audioCodec || (info.audioQuality > 0 ? formatAudioQuality(info.audioQuality) : '—');
  rows.push({
    key: 'acodec',
    label: '音频规格',
    value: info.hires && !audioBase.includes('FLAC') ? `${audioBase} · Hi-Res` : audioBase,
  });
  rows.push({
    key: 'decode',
    label: '解码路径',
    value: info.audioOnly ? '仅音频' : info.audioFocus ? '纯听模式 · 视频解码已暂停' : '视频运行中',
  });
  rows.push({
    key: 'chain',
    label: '活跃插件链',
    value:
      info.activeChainNames.length > 0 ? info.activeChainNames.join(' → ') : '直通（未启用插件）',
  });
  if (info.flacFallback) {
    rows.push({
      key: 'fallback',
      label: '音轨状态',
      value: '设备不支持无损 FLAC，已自动回落高品质 AAC',
      muted: true,
    });
  }
  return rows;
}

export function MediaSelectSection(scope: Scope, props: MediaSelectSectionProps): LimChild {
  const t = taffy();
  const { drawer, projection, contentWidth, palette, interactions } = props;

  const options = computed<readonly SelectOption[]>(() => {
    const p = projection();
    switch (p.section) {
      case 'quality':
        return p.videoQualities.map((q) => ({
          key: `q:${q.id}`,
          label: q.label.trim() || formatVideoQuality(q.id, p.live),
          active: p.quality === q.id,
          onSelect: () => {
            drawer.setQuality(q.id);
          },
        }));
      case 'line':
        return p.liveLines.map((_, index) => ({
          key: `line:${index}`,
          label: formatLiveLineLabel(p.liveLines, index),
          active: p.liveLineIndex === index,
          onSelect: () => {
            drawer.setLine(index);
          },
        }));
      case 'audio':
        return p.audioQualities.map((q) => ({
          key: `a:${q.id}`,
          label: formatAudioQuality(q.id) || q.label,
          active: p.audioQuality === q.id,
          onSelect: () => drawer.setAudioQuality(q.id),
        }));
      case 'speed':
        return SPEED_OPTIONS.map((rate) => ({
          key: `s:${rate}`,
          label: `${rate}×`,
          active: Math.abs(p.speed - rate) < 0.005,
          onSelect: () => drawer.setSpeed(rate),
        }));
      default:
        return [];
    }
  });

  const infoRows = computed<readonly InfoRow[]>(() => buildInfoRows(projection().mediaInfo));

  return Show({
    when: () => projection().section === 'info',
    children: (infoScope) =>
      Card(
        infoScope,
        {
          palette,
          width: contentWidth,
          radius: 12,
          background: () => palette().soft,
          outlined: true,
          style: fixed({ flexShrink: 0 }),
        },
        For({
          each: infoRows,
          key: (row) => row.key,
          children: (rowScope, row, index) =>
            Column(
              rowScope,
              { width: '100%' },
              Show({
                when: () => index() > 0,
                children: (divScope) => Divider(divScope, { palette, inset: fixed(14) }),
              }),
              Row(
                rowScope,
                {
                  width: '100%',
                  minHeight: HIT_TARGET_MIN,
                  align: 'center',
                  justify: 'between',
                  gap: 12,
                  padding: { left: 14, right: 14, top: 10, bottom: 10 },
                },
                Text(rowScope, {
                  text: () => row().label,
                  fontSize: fixed(TYPOGRAPHY.caption),
                  fontWeight: fixed(400),
                  color: () => color4f(palette().muted),
                  maxLines: fixed(1),
                  style: fixed({ flexShrink: 0 }),
                }),
                Text(rowScope, {
                  text: () => row().value,
                  fontSize: () => (row().muted ? TYPOGRAPHY.micro : TYPOGRAPHY.caption),
                  fontWeight: fixed(500),
                  align: fixed('right'),
                  color: () => color4f(row().muted ? palette().muted : palette().ink),
                  maxLines: fixed(3),
                  ellipsis: fixed(true),
                  style: fixed({
                    flexGrow: 1,
                    flexShrink: 1,
                    minSize: { width: t.Dimension.length(0) },
                  }),
                }),
              ),
            ),
        }),
      ),
    fallback: (listScope) =>
      Column(
        listScope,
        {
          width: contentWidth,
          gap: () => (props.liveRowHeight?.() ? 2 : 4),
          shrink: 0,
          visual: fixed({ hit: HitMode.PassThroughSelf }),
        },
        Show({
          when: () => options().length > 0,
          children: (_itemsScope) =>
            For({
              each: options,
              key: (opt) => opt.key,
              children: (optScope, opt) =>
                OptionRow(optScope, opt, palette, interactions, props.liveRowHeight),
            }),
          fallback: (emptyScope) =>
            Row(
              emptyScope,
              {
                width: contentWidth,
                minHeight: 68,
                align: 'center',
                justify: 'center',
              },
              Text(emptyScope, {
                text: fixed('暂无可选项'),
                fontSize: fixed(TYPOGRAPHY.caption),
                color: () => color4f(palette().muted),
                maxLines: fixed(1),
              }),
            ),
        }),
      ),
  });
}
