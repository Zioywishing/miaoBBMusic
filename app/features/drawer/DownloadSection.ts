/**
 * Batch offline download drawer panel (`DownloadSection`).
 *
 * Reads live offline storage/queue state one-way from injected `DownloadsPageStore`
 * and dispatches batch downloads via `DrawerStore.submitBatchDownload`
 * (`drawerAction:downloadStartBatch`). Never instantiates local stores.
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
  Chip,
  Column,
  Icon,
  ProgressBar,
  Row,
  SegmentedControl,
  Text,
  VirtualList,
  type TabItem,
} from '../../components';
import type { DownloadCandidateItem, PlayerDrawerProjection } from '../../contracts/drawer';
import {
  DRAWER_BATCH_DOWNLOAD_LIMIT,
  isDownloadCandidateSelectable,
  type DrawerStore,
} from '../../stores/drawer';
import type { DownloadsPageStore } from '../../stores/downloads';
import { HIT_TARGET_MIN, TYPOGRAPHY, color4f, type ThemePalette } from '../../theme/tokens';
import { formatDurationMs } from '../../utils/format';
import { quality as formatVideoQuality } from '../playback/quality';

export interface DownloadSectionProps {
  readonly drawer: DrawerStore;
  readonly downloads: DownloadsPageStore;
  readonly projection: Accessor<PlayerDrawerProjection>;
  readonly contentWidth: Accessor<number>;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly reduced: Accessor<boolean>;
}

type DownloadModeTab = 'video' | 'audio';

const MODE_TABS: readonly TabItem<DownloadModeTab>[] = Object.freeze([
  { id: 'video', label: '视频' },
  { id: 'audio', label: '仅音频' },
]);

function statusBadgeLabel(rawStatus: string, fallbackDurationMs: number): string {
  switch (rawStatus) {
    case 'completed':
      return '已缓存';
    case 'downloading':
      return '下载中';
    case 'queued':
      return '排队中';
    case 'paused':
      return '已暂停';
    case 'active':
      return '进行中';
    case 'failed':
      return '失败，可重试';
    default:
      return fallbackDurationMs > 0 ? formatDurationMs(fallbackDurationMs) : '';
  }
}

interface CandidateRowProps {
  readonly item: Accessor<DownloadCandidateItem>;
  readonly liveStatus: Accessor<string>;
  readonly selected: Accessor<boolean>;
  readonly selectable: Accessor<boolean>;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly onToggle: () => void;
}

function CandidateRow(scope: Scope, props: CandidateRowProps): LimChild {
  const t = taffy();
  const interactive = useInteractive(scope, props.interactions, {
    onClick: () => {
      if (props.selectable()) props.onToggle();
    },
    trackPress: true,
    trackHover: true,
    pressInScroll: true,
    a11y: () => ({
      role: A11yRole.Button,
      label: props.item().title || `分 P ${props.item().partId}`,
      selected: props.selected(),
      disabled: !props.selectable(),
    }),
  });

  const rowVisual = (): VisualSpec => {
    const p = props.palette();
    const sel = props.selected();
    const enabled = props.selectable();
    const bg = sel ? p.surface : enabled && interactive.hovered() ? p.hover : '';
    return {
      shape: { kind: 'SelfRRect', radius: 8 },
      hit: enabled ? HitMode.Auto : HitMode.IgnoreSubtree,
      ...(bg.length > 0
        ? {
            underlay: [
              { op: 'shape', paint: { color: color4f(bg), antiAlias: true } },
              ...(sel
                ? [
                    {
                      op: 'shape' as const,
                      geometry: { kind: 'SelfRRect' as const, radius: 8, inset: 0.5 },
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
      ...(!enabled
        ? { layer: { opacity: 0.52 } }
        : interactive.pressed()
          ? { layer: { opacity: 0.82 } }
          : {}),
    };
  };

  const checkboxVisual = (): VisualSpec => {
    const p = props.palette();
    const sel = props.selected();
    return {
      shape: { kind: 'SelfRRect', radius: 5 },
      hit: HitMode.IgnoreSubtree,
      underlay: sel
        ? [{ op: 'shape', paint: { color: color4f(p.cta), antiAlias: true } }]
        : [
            {
              op: 'shape',
              geometry: { kind: 'SelfRRect', radius: 5, inset: 0.5 },
              paint: {
                style: 'Stroke',
                strokeWidth: 1.5,
                color: color4f(p.strong),
                antiAlias: true,
              },
            },
          ],
    };
  };

  return LimNode(
    {
      style: fixed({
        display: t.Display.Flex,
        flexDirection: t.FlexDirection.Row,
        alignItems: t.AlignItems.Center,
        gap: { width: t.LengthPercentage.length(10) },
        size: { width: t.Dimension.percent(1) },
        minSize: { height: t.Dimension.length(HIT_TARGET_MIN) },
        padding: {
          left: t.LengthPercentage.length(10),
          right: t.LengthPercentage.length(10),
          top: t.LengthPercentage.length(8),
          bottom: t.LengthPercentage.length(8),
        },
      }),
      visual: rowVisual,
      attach: interactive.attach,
    },
    LimNode(
      {
        style: fixed({
          display: t.Display.Flex,
          alignItems: t.AlignItems.Center,
          justifyContent: t.JustifyContent.Center,
          size: { width: t.Dimension.length(18), height: t.Dimension.length(18) },
          flexShrink: 0,
        }),
        visual: checkboxVisual,
      },
      Show({
        when: props.selected,
        children: (cScope) =>
          Icon(cScope, {
            name: fixed('check'),
            size: fixed(12),
            color: () => color4f(props.palette().onCta),
          }),
      }),
    ),
    Text(scope, {
      text: () => props.item().title || `分 P ${props.item().partId}`,
      fontSize: fixed(TYPOGRAPHY.caption),
      color: () => color4f(props.palette().ink),
      maxLines: fixed(1),
      ellipsis: fixed(true),
      style: fixed({ flexGrow: 1, flexShrink: 1, minSize: { width: t.Dimension.length(0) } }),
    }),
    Text(scope, {
      text: () => statusBadgeLabel(props.liveStatus(), props.item().durationMs),
      fontSize: fixed(TYPOGRAPHY.micro),
      color: () => color4f(props.palette().muted),
      maxLines: fixed(1),
      style: fixed({ flexShrink: 0 }),
    }),
  );
}

export function DownloadSection(scope: Scope, props: DownloadSectionProps): LimChild {
  const { drawer, downloads, projection, contentWidth, palette, interactions, reduced } = props;
  const dl = computed(() => projection().download);
  const progressWidth = computed(() => Math.max(80, contentWidth() - 28));

  const liveStatusByKey = computed<ReadonlyMap<string, string>>(() => {
    const out = new Map<string, string>();
    for (const task of downloads.items()) {
      out.set(`${task.videoId}::${task.partId}`, task.status);
    }
    return out;
  });

  const resolveEffectiveStatus = (cand: DownloadCandidateItem): string => {
    const audioOnly = drawer.downloadAudioOnly();
    const projStatus = (audioOnly ? cand.audioStatus : cand.videoStatus).trim();
    if (projStatus.length > 0 && projStatus !== 'none') return projStatus;
    return liveStatusByKey().get(`${cand.videoId}::${cand.partId}`) ?? projStatus;
  };

  return Column(
    scope,
    { width: contentWidth, gap: 12, shrink: 0, visual: fixed({ hit: HitMode.PassThroughSelf }) },
    Card(
      scope,
      {
        palette,
        width: contentWidth,
        radius: 12,
        background: () => palette().soft,
        outlined: true,
        padding: 12,
        style: fixed({ flexShrink: 0, gap: { height: taffy().LengthPercentage.length(8) } }),
      },
      Row(
        scope,
        { width: '100%', align: 'center', justify: 'between', gap: 8 },
        Text(scope, {
          text: downloads.usageSummary,
          fontSize: fixed(TYPOGRAPHY.caption),
          fontWeight: fixed(500),
          color: () => color4f(downloads.warning() ? palette().danger : palette().ink),
          maxLines: fixed(1),
          ellipsis: fixed(true),
          style: fixed({ flexGrow: 1, flexShrink: 1 }),
        }),
        Text(scope, {
          text: () => `进行中 ${downloads.activeCount()} · 已完成 ${downloads.doneCount()}`,
          fontSize: fixed(TYPOGRAPHY.micro),
          color: () => color4f(palette().muted),
          maxLines: fixed(1),
        }),
      ),
      ProgressBar(scope, {
        progress: downloads.usageRatio,
        width: progressWidth,
        height: fixed(4),
        tone: () => (downloads.warning() ? 'warning' : 'accent'),
        palette,
      }),
    ),
    SegmentedControl<DownloadModeTab>(scope, {
      items: () => MODE_TABS,
      activeId: () => (drawer.downloadAudioOnly() ? 'audio' : 'video'),
      onSelect: (mode) => drawer.setDownloadAudioOnly(mode === 'audio'),
      palette,
      interactions,
      reduced,
      width: contentWidth,
      height: HIT_TARGET_MIN,
    }),
    Show({
      when: () => !drawer.downloadAudioOnly() && dl().qualities.length > 0,
      children: (qScope) =>
        Column(
          qScope,
          { width: contentWidth, gap: 6, shrink: 0 },
          Text(qScope, {
            text: fixed('选择清晰度'),
            fontSize: fixed(TYPOGRAPHY.micro),
            fontWeight: fixed(600),
            color: () => color4f(palette().muted),
            maxLines: fixed(1),
          }),
          Row(
            qScope,
            { width: contentWidth, gap: 6, wrap: true },
            For({
              each: () => dl().qualities,
              key: (qId) => qId,
              children: (cScope, qId) =>
                Chip(cScope, {
                  label: () => formatVideoQuality(qId(), false),
                  selected: () => drawer.downloadQuality() === qId(),
                  disabled: () => dl().pending,
                  palette,
                  interactions,
                  reduced,
                  pressInScroll: true,
                  onClick: () => drawer.setDownloadQuality(qId()),
                }),
            }),
          ),
        ),
    }),
    Show({
      when: () => dl().error.length > 0,
      children: (errScope) =>
        Text(errScope, {
          text: () => dl().error,
          fontSize: fixed(TYPOGRAPHY.caption),
          color: () => color4f(palette().danger),
          maxLines: fixed(3),
        }),
    }),
    Show({
      when: () => dl().loading && dl().candidates.length === 0,
      children: (loadScope) =>
        Card(
          loadScope,
          {
            palette,
            width: contentWidth,
            radius: 12,
            background: () => palette().soft,
            outlined: true,
            padding: 16,
          },
          Text(loadScope, {
            text: fixed('正在读取可缓存分集…'),
            fontSize: fixed(TYPOGRAPHY.caption),
            align: fixed('center'),
            color: () => color4f(palette().muted),
            maxLines: fixed(1),
          }),
        ),
      fallback: (bodyScope) =>
        Column(
          bodyScope,
          { width: contentWidth, gap: 8, shrink: 0 },
          Row(
            bodyScope,
            { width: contentWidth, align: 'center', justify: 'between', gap: 8 },
            Chip(bodyScope, {
              label: () => (drawer.allDownloadsSelected() ? '取消全选' : '全选未缓存'),
              disabled: () => dl().pending || drawer.eligibleDownloadPartIds().length === 0,
              palette,
              interactions,
              reduced,
              onClick: () => drawer.toggleSelectAllDownloads(),
            }),
            Text(bodyScope, {
              text: () =>
                `已选 ${drawer.selectedPartIds().length} / ${DRAWER_BATCH_DOWNLOAD_LIMIT}`,
              fontSize: fixed(TYPOGRAPHY.micro),
              color: () => color4f(palette().muted),
              maxLines: fixed(1),
            }),
          ),
          Card(
            bodyScope,
            {
              palette,
              width: contentWidth,
              radius: 12,
              background: () => palette().soft,
              outlined: true,
              padding: 6,
              style: fixed({ flexShrink: 0, gap: { height: taffy().LengthPercentage.length(4) } }),
            },
            Show({
              when: () => dl().candidates.length > 0,
              children: (rowsScope) =>
                VirtualList<DownloadCandidateItem>(rowsScope, {
                  items: () => dl().candidates,
                  keyOf: (c) => c.id,
                  fixedItemHeight: 54,
                  gap: 4,
                  overscan: 4,
                  drawer: true,
                  viewportHeight: computed(() =>
                    Math.min(340, Math.max(108, dl().candidates.length * 58)),
                  ),
                  renderItem: (rowScope, cand) =>
                    CandidateRow(rowScope, {
                      item: cand,
                      liveStatus: () => resolveEffectiveStatus(cand()),
                      selected: () => drawer.isPartSelected(cand().partId),
                      selectable: () =>
                        !dl().pending &&
                        isDownloadCandidateSelectable(cand(), drawer.downloadAudioOnly()),
                      palette,
                      interactions,
                      onToggle: () => drawer.toggleDownloadPart(cand().partId),
                    }),
                }),
              fallback: (emptyScope) =>
                Row(
                  emptyScope,
                  { width: '100%', minHeight: 56, align: 'center', justify: 'center' },
                  Text(emptyScope, {
                    text: fixed('暂无可下载的分集'),
                    fontSize: fixed(TYPOGRAPHY.caption),
                    color: () => color4f(palette().muted),
                    maxLines: fixed(1),
                  }),
                ),
            }),
          ),
          Button(bodyScope, {
            variant: 'primary',
            label: () =>
              dl().pending ? '正在加入队列…' : `开始缓存 (${drawer.selectedPartIds().length})`,
            disabled: () => dl().pending || drawer.selectedPartIds().length === 0,
            minHitHeight: HIT_TARGET_MIN,
            palette,
            interactions,
            reduced,
            style: fixed({ size: { width: taffy().Dimension.percent(1) } }),
            onClick: () => {
              drawer.submitBatchDownload();
            },
          }),
          Show({
            when: () => drawer.eligibleDownloadPartIds().length > DRAWER_BATCH_DOWNLOAD_LIMIT,
            children: (noticeScope) =>
              Text(noticeScope, {
                text: fixed(`单批最多同时缓存 ${DRAWER_BATCH_DOWNLOAD_LIMIT} 集`),
                fontSize: fixed(TYPOGRAPHY.micro),
                align: fixed('center'),
                color: () => color4f(palette().muted),
                maxLines: fixed(1),
              }),
          }),
        ),
    }),
  );
}
