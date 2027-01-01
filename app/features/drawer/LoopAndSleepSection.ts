/**
 * AB Loop / Bookmarks (`loop`) and Sleep Timer (`sleep`) controls (`LoopAndSleepSection`).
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
  Icon,
  IconActionButton,
  Row,
  Text,
  TextInput,
} from '../../components';
import type { BookmarkItem, PlayerDrawerProjection } from '../../contracts/drawer';
import { UI_INTENT_LIMITS } from '../../native/uiIntents';
import type { DrawerStore } from '../../stores/drawer';
import type { TsOverlayStore } from '../../stores/overlay';
import { HIT_TARGET_MIN, TYPOGRAPHY, color4f, type ThemePalette } from '../../theme/tokens';

export interface LoopAndSleepSectionProps {
  readonly drawer: DrawerStore;
  readonly projection: Accessor<PlayerDrawerProjection>;
  readonly overlay: TsOverlayStore;
  readonly contentWidth: Accessor<number>;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly reduced: Accessor<boolean>;
}

const SLEEP_PRESETS = Object.freeze([0, 15, 30, 45, 60] as const);

function formatPointStamp(ms: number | null): string {
  if (ms === null || !Number.isFinite(ms) || ms < 0) return '--:--.-';
  const totalSec = Math.floor(ms / 1000);
  const mins = Math.floor(totalSec / 60);
  const secs = totalSec % 60;
  const tenths = Math.floor((ms % 1000) / 100);
  return `${String(mins).padStart(2, '0')}:${String(secs).padStart(2, '0')}.${tenths}`;
}

function SleepOptionRow(
  scope: Scope,
  label: string,
  active: Accessor<boolean>,
  palette: Accessor<ThemePalette>,
  interactions: InteractionRegistry,
  onClick: () => void,
): LimChild {
  const t = taffy();
  const interactive = useInteractive(scope, interactions, {
    onClick,
    trackPress: true,
    trackHover: true,
    pressInScroll: true,
    a11y: () => ({ role: A11yRole.Button, label, selected: active() }),
  });

  const visual = (): VisualSpec => {
    const p = palette();
    const on = active();
    const bg = on ? p.soft : interactive.hovered() ? p.hover : '';
    return {
      shape: { kind: 'SelfRRect', radius: 10 },
      hit: HitMode.Auto,
      ...(bg.length > 0
        ? {
            underlay: [
              { op: 'shape', paint: { color: color4f(bg), antiAlias: true } },
              ...(on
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
      ...(interactive.pressed() ? { layer: { opacity: 0.8 } } : {}),
    };
  };

  return LimNode(
    {
      style: fixed({
        display: t.Display.Flex,
        flexDirection: t.FlexDirection.Row,
        alignItems: t.AlignItems.Center,
        justifyContent: t.JustifyContent.SpaceBetween,
        size: { width: t.Dimension.percent(1) },
        minSize: { height: t.Dimension.length(HIT_TARGET_MIN) },
        padding: {
          left: t.LengthPercentage.length(14),
          right: t.LengthPercentage.length(14),
          top: t.LengthPercentage.length(8),
          bottom: t.LengthPercentage.length(8),
        },
      }),
      visual,
      attach: interactive.attach,
    },
    Text(scope, {
      text: fixed(label),
      fontSize: fixed(TYPOGRAPHY.label),
      fontWeight: () => (active() ? 600 : 400),
      color: () => color4f(active() ? palette().ink : palette().secondary),
      maxLines: fixed(1),
    }),
    Show({
      when: active,
      children: (cScope) =>
        Icon(cScope, {
          name: fixed('check'),
          size: fixed(16),
          color: () => color4f(palette().ink),
        }),
    }),
  );
}

function PointRow(
  scope: Scope,
  label: string,
  stamp: Accessor<string>,
  palette: Accessor<ThemePalette>,
  interactions: InteractionRegistry,
  reduced: Accessor<boolean>,
  onSet: () => void,
): LimChild {
  return Row(
    scope,
    {
      width: '100%',
      minHeight: 56,
      align: 'center',
      justify: 'between',
      padding: { left: 14, right: 10, top: 6, bottom: 6 },
    },
    Column(
      scope,
      { gap: 2 },
      Text(scope, {
        text: fixed(label),
        fontSize: fixed(TYPOGRAPHY.micro),
        color: () => color4f(palette().muted),
        maxLines: fixed(1),
      }),
      Text(scope, {
        text: stamp,
        fontSize: fixed(TYPOGRAPHY.label),
        fontWeight: fixed(600),
        color: () => color4f(palette().ink),
        maxLines: fixed(1),
      }),
    ),
    Button(scope, {
      variant: 'secondary',
      label: fixed('设当前'),
      minHitHeight: HIT_TARGET_MIN,
      palette,
      interactions,
      reduced,
      onClick: onSet,
    }),
  );
}

function BookmarkRow(
  scope: Scope,
  item: Accessor<BookmarkItem>,
  palette: Accessor<ThemePalette>,
  interactions: InteractionRegistry,
  reduced: Accessor<boolean>,
  onSeek: (ms: number) => void,
  onDelete: (item: BookmarkItem) => void,
): LimChild {
  const t = taffy();
  const interactive = useInteractive(scope, interactions, {
    onClick: () => onSeek(item().positionMs),
    trackPress: true,
    trackHover: true,
    pressInScroll: true,
    a11y: () => ({
      role: A11yRole.Button,
      label: `书签 ${item().label || formatPointStamp(item().positionMs)}`,
    }),
  });

  return Row(
    scope,
    {
      width: '100%',
      minHeight: 50,
      align: 'center',
      gap: 4,
      shrink: 0,
      visual: () => ({
        shape: { kind: 'SelfRRect', radius: 10 },
        hit: HitMode.PassThroughSelf,
        underlay: [
          {
            op: 'shape',
            paint: {
              color: color4f(interactive.hovered() ? palette().hover : palette().soft),
              antiAlias: true,
            },
          },
          {
            op: 'shape',
            geometry: { kind: 'SelfRRect', radius: 10, inset: 0.5 },
            paint: {
              style: 'Stroke',
              strokeWidth: 1,
              color: color4f(palette().line),
              antiAlias: true,
            },
          },
        ],
      }),
    },
    LimNode(
      {
        style: fixed({
          display: t.Display.Flex,
          flexDirection: t.FlexDirection.Column,
          justifyContent: t.JustifyContent.Center,
          flexGrow: 1,
          flexShrink: 1,
          minSize: { width: t.Dimension.length(0), height: t.Dimension.length(HIT_TARGET_MIN) },
          padding: {
            left: t.LengthPercentage.length(12),
            right: t.LengthPercentage.length(8),
            top: t.LengthPercentage.length(6),
            bottom: t.LengthPercentage.length(6),
          },
          gap: { height: t.LengthPercentage.length(2) },
        }),
        visual: () => ({
          hit: HitMode.Auto,
          ...(interactive.pressed() ? { layer: { opacity: 0.8 } } : {}),
        }),
        attach: interactive.attach,
      },
      Text(scope, {
        text: () => item().label || `书签 ${formatPointStamp(item().positionMs)}`,
        fontSize: fixed(TYPOGRAPHY.caption),
        fontWeight: fixed(500),
        color: () => color4f(palette().ink),
        maxLines: fixed(1),
        ellipsis: fixed(true),
      }),
      Text(scope, {
        text: () => formatPointStamp(item().positionMs),
        fontSize: fixed(TYPOGRAPHY.micro),
        color: () => color4f(palette().muted),
        maxLines: fixed(1),
      }),
    ),
    IconActionButton(scope, {
      icon: fixed('trash'),
      size: fixed(HIT_TARGET_MIN),
      iconSize: fixed(16),
      tone: fixed('ghost'),
      label: fixed('删除书签'),
      palette,
      reduced,
      interactions,
      onClick: () => onDelete(item()),
    }),
  );
}

export function LoopAndSleepSection(scope: Scope, props: LoopAndSleepSectionProps): LimChild {
  const { drawer, projection, overlay, contentWidth, palette, interactions, reduced } = props;

  const loopActive = computed(() => {
    const p = projection();
    return p.loopA !== null && p.loopB !== null && p.loopB > p.loopA;
  });
  const resolvedSleepText = computed(() => {
    const p = projection();
    if (p.sleepRemainingMinutes != null && p.sleepRemainingMinutes > 0) {
      return `${Math.ceil(p.sleepRemainingMinutes)} 分钟`;
    }
    return p.sleepLabel?.trim() ?? '';
  });
  const sleepActive = computed(() => {
    const p = projection();
    return (
      p.sleepFading ||
      resolvedSleepText().length > 0 ||
      (p.sleepMode.length > 0 && p.sleepMode !== 'off')
    );
  });
  const sleepSummary = computed(() => {
    const p = projection();
    if (p.sleepFading) return '音量渐弱中，即将暂停…';
    if (p.sleepMode === 'end-of-track') return '当前视频播完后自动停止';
    if (p.sleepMode === 'end-of-queue') return '当前队列播完后自动停止';
    const txt = resolvedSleepText();
    return txt.length > 0 ? `将在 ${txt} 后渐弱暂停` : '';
  });
  const activePresetMinutes = computed<number | null>(() => {
    if (!sleepActive()) return 0;
    const p = projection();
    if (p.sleepRemainingMinutes != null && p.sleepRemainingMinutes > 0) {
      return Math.ceil(p.sleepRemainingMinutes);
    }
    const match = /^(\d+)/.exec(resolvedSleepText());
    return match ? Number(match[1]) : null;
  });

  return Show({
    when: () => projection().section === 'sleep',
    children: (sleepScope) =>
      Column(
        sleepScope,
        {
          width: contentWidth,
          gap: 10,
          shrink: 0,
          visual: fixed({ hit: HitMode.PassThroughSelf }),
        },
        Show({
          when: sleepActive,
          children: (bScope) =>
            Card(
              bScope,
              {
                palette,
                width: contentWidth,
                radius: 12,
                background: () => palette().soft,
                outlined: true,
                padding: { left: 14, right: 10, top: 8, bottom: 8 },
              },
              Row(
                bScope,
                {
                  width: '100%',
                  minHeight: HIT_TARGET_MIN,
                  align: 'center',
                  justify: 'between',
                  gap: 8,
                },
                Text(bScope, {
                  text: sleepSummary,
                  fontSize: fixed(TYPOGRAPHY.caption),
                  fontWeight: fixed(500),
                  color: () => color4f(palette().ink),
                  maxLines: fixed(2),
                  ellipsis: fixed(true),
                  style: fixed({ flexGrow: 1, flexShrink: 1 }),
                }),
                Button(bScope, {
                  variant: 'secondary',
                  label: () => (projection().sleepFading ? '取消定时' : '取消'),
                  minHitHeight: HIT_TARGET_MIN,
                  palette,
                  interactions,
                  reduced,
                  onClick: () => drawer.setSleepMinutes(0),
                }),
              ),
            ),
        }),
        Column(
          sleepScope,
          { width: contentWidth, gap: 4, shrink: 0 },
          ...SLEEP_PRESETS.map((minutes) =>
            SleepOptionRow(
              sleepScope,
              minutes === 0 ? '关闭' : `${minutes} 分钟`,
              () =>
                minutes === 0
                  ? !sleepActive()
                  : activePresetMinutes() === minutes &&
                    projection().sleepMode !== 'end-of-track' &&
                    projection().sleepMode !== 'end-of-queue',
              palette,
              interactions,
              () => drawer.setSleepMinutes(minutes),
            ),
          ),
          Show({
            when: () => !projection().live,
            children: (vodScope) =>
              Column(
                vodScope,
                { width: contentWidth, gap: 4, shrink: 0 },
                Divider(vodScope, { palette, verticalMargin: fixed(4) }),
                SleepOptionRow(
                  vodScope,
                  '播完当前视频停止',
                  () => projection().sleepMode === 'end-of-track',
                  palette,
                  interactions,
                  () => drawer.setSleepStopAt('end-of-track'),
                ),
                Show({
                  when: () =>
                    projection().queue.items.length >= 2 ||
                    projection().sleepMode === 'end-of-queue',
                  children: (queueStopScope) =>
                    SleepOptionRow(
                      queueStopScope,
                      '播完当前队列停止',
                      () => projection().sleepMode === 'end-of-queue',
                      palette,
                      interactions,
                      () => drawer.setSleepStopAt('end-of-queue'),
                    ),
                }),
              ),
          }),
        ),
      ),
    fallback: (loopScope) =>
      Column(
        loopScope,
        {
          width: contentWidth,
          gap: 12,
          shrink: 0,
          visual: fixed({ hit: HitMode.PassThroughSelf }),
        },
        Row(
          loopScope,
          {
            width: contentWidth,
            minHeight: HIT_TARGET_MIN,
            align: 'center',
            justify: 'between',
            gap: 8,
          },
          Text(loopScope, {
            text: () => {
              const p = projection();
              if (loopActive()) return `循环中 · 已循环 ${p.loopCount} 次`;
              if (p.loopCount > 0) return `已循环 ${p.loopCount} 次`;
              return p.loopA !== null ? '已设 A 点，请设定 B 点' : '按 A / B 键快速标记区间';
            },
            fontSize: fixed(TYPOGRAPHY.caption),
            color: () => color4f(palette().muted),
            maxLines: fixed(1),
            ellipsis: fixed(true),
            style: fixed({ flexGrow: 1, flexShrink: 1 }),
          }),
          Show({
            when: () => projection().loopA !== null || projection().loopB !== null,
            children: (cScope) =>
              Button(cScope, {
                variant: 'secondary',
                label: fixed('清除循环'),
                minHitHeight: HIT_TARGET_MIN,
                palette,
                interactions,
                reduced,
                onClick: () => drawer.clearLoop(),
              }),
          }),
        ),
        Card(
          loopScope,
          {
            palette,
            width: contentWidth,
            radius: 12,
            background: () => palette().soft,
            outlined: true,
            style: fixed({ flexShrink: 0 }),
          },
          PointRow(
            loopScope,
            'A 点',
            () => formatPointStamp(projection().loopA),
            palette,
            interactions,
            reduced,
            () => drawer.setLoopA(),
          ),
          Divider(loopScope, { palette, inset: fixed(14) }),
          PointRow(
            loopScope,
            'B 点',
            () => formatPointStamp(projection().loopB),
            palette,
            interactions,
            reduced,
            () => drawer.setLoopB(),
          ),
        ),
        Column(
          loopScope,
          { width: contentWidth, gap: 8, shrink: 0 },
          Row(
            loopScope,
            { width: contentWidth, align: 'center', justify: 'between' },
            Text(loopScope, {
              text: fixed('片段书签'),
              fontSize: fixed(TYPOGRAPHY.micro),
              fontWeight: fixed(600),
              color: () => color4f(palette().muted),
              maxLines: fixed(1),
            }),
            Text(loopScope, {
              text: () => `${projection().bookmarks.length} / 50`,
              fontSize: fixed(TYPOGRAPHY.micro),
              color: () => color4f(palette().muted),
              maxLines: fixed(1),
            }),
          ),
          Row(
            loopScope,
            { width: contentWidth, align: 'center', gap: 8 },
            TextInput(loopScope, {
              value: drawer.bookmarkDraft,
              onChange: (val) => drawer.setBookmarkDraft(val),
              onSubmit: () => drawer.addBookmark(),
              placeholder: fixed('书签名称'),
              maxUtf16Len: UI_INTENT_LIMITS.bookmarkLabel,
              height: HIT_TARGET_MIN,
              palette,
              interactions,
              reduced,
              a11yLabel: fixed('书签名称输入框'),
              style: fixed({ flexGrow: 1, flexShrink: 1 }),
            }),
            Button(loopScope, {
              variant: 'primary',
              label: () => (projection().bookmarksSaving ? '保存中' : '保存'),
              disabled: () => projection().bookmarksSaving,
              minHitHeight: HIT_TARGET_MIN,
              palette,
              interactions,
              reduced,
              onClick: () => drawer.addBookmark(),
            }),
          ),
          Show({
            when: () => projection().bookmarkError.length > 0,
            children: (eScope) =>
              Text(eScope, {
                text: () => projection().bookmarkError,
                fontSize: fixed(TYPOGRAPHY.micro),
                color: () => color4f(palette().danger),
                maxLines: fixed(2),
              }),
          }),
          Show({
            when: () => projection().bookmarks.length > 0,
            children: (bScope) =>
              Column(
                bScope,
                { width: contentWidth, gap: 6, shrink: 0 },
                For({
                  each: () => projection().bookmarks,
                  key: (bm) => bm.id,
                  children: (rowScope, bm) =>
                    BookmarkRow(
                      rowScope,
                      bm,
                      palette,
                      interactions,
                      reduced,
                      (ms) => drawer.seekBookmark(ms),
                      (target) =>
                        overlay.openConfirm({
                          title: '删除书签',
                          message: `确认删除书签「${target.label || formatPointStamp(target.positionMs)}」？`,
                          danger: true,
                          onConfirm: () => drawer.removeBookmark(target.id),
                        }),
                    ),
                }),
              ),
          }),
        ),
      ),
  });
}
