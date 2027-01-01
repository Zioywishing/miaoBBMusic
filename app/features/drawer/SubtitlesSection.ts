/**
 * Reusable subtitles & local lyrics panel (`SubtitlesSection`), shared by
 * `PlayerDrawerHost` and `VideoDetail` subtitles tab. Replaces `src/tracks/panel.rs`.
 *
 * Strictly preserves the frozen `SubtitlesSectionProps` interface and `SubtitlesSection` signature.
 */

import {
  For,
  LimNode,
  Show,
  computed,
  fixed,
  shallowArrayEqual,
  signal,
  untrack,
  watch,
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
  Divider,
  Row,
  Switch,
  Text,
  TextInput,
  VirtualList,
  type VirtualListController,
} from '../../components';
import type { TrackCueLineItem, TracksPanelProjection } from '../../contracts/drawer';
import { UI_INTENT_LIMITS, emitUiIntent } from '../../native/uiIntents';
import type { DrawerLyricOpKind, DrawerTrackRetryTarget } from '../../stores/drawer';
import type { TsOverlayStore } from '../../stores/overlay';
import { HIT_TARGET_MIN, TYPOGRAPHY, color4f, type ThemePalette } from '../../theme/tokens';
import { formatDurationMs } from '../../utils/format';

export interface SubtitlesSectionProps {
  readonly tracks: Accessor<TracksPanelProjection | null>;
  readonly currentPositionMs: Accessor<number>;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly reduced: Accessor<boolean>;
  readonly overlay: TsOverlayStore;
  readonly width?: Accessor<number> | undefined;
  readonly embedded?: boolean | undefined;
  readonly onSeek?: ((ms: number) => void) | undefined;
  readonly onLoginRequest?: (() => void) | undefined;
}

const OFFSET_DELTAS = Object.freeze([
  { label: '-500ms', delta: -500 },
  { label: '-100ms', delta: -100 },
  { label: '重置', delta: 0 },
  { label: '+100ms', delta: 100 },
  { label: '+500ms', delta: 500 },
] as const);

function formatOffsetLabel(ms: number): string {
  if (ms === 0) return '已同步 (0.0s)';
  return `${ms > 0 ? '+' : '-'}${(Math.abs(ms) / 1000).toFixed(1)}s`;
}

function formatSrtStamp(ms: number): string {
  const safe = Math.max(0, Math.floor(ms));
  const h = String(Math.floor(safe / 3_600_000)).padStart(2, '0');
  const m = String(Math.floor((safe % 3_600_000) / 60_000)).padStart(2, '0');
  const s = String(Math.floor((safe % 60_000) / 1000)).padStart(2, '0');
  return `${h}:${m}:${s},${String(safe % 1000).padStart(3, '0')}`;
}

function emitLyricOp(
  lyricOp: DrawerLyricOpKind,
  opts?: {
    readonly line?: number | undefined;
    readonly input?: string | undefined;
    readonly version?: number | undefined;
  },
): void {
  emitUiIntent({
    kind: 'drawerAction',
    op: 'tracksLyricOp',
    lyricOp,
    ...(opts?.line !== undefined ? { line: opts.line } : {}),
    ...(opts?.input !== undefined ? { input: opts.input } : {}),
    ...(opts?.version !== undefined ? { version: opts.version } : {}),
  });
}

interface RetryRowSpec {
  readonly target: DrawerTrackRetryTarget;
  readonly label: string;
  readonly detail: string;
  readonly allowManual?: boolean | undefined;
}

function collectFailures(t: TracksPanelProjection): readonly RetryRowSpec[] {
  const rows: RetryRowSpec[] = [];
  if (t.settingsStatus === 'error')
    rows.push({
      target: 'settings',
      label: '播放设置加载失败',
      detail: t.settingsError,
      allowManual: true,
    });
  if (t.catalogStatus === 'error')
    rows.push({ target: 'catalog', label: '在线字幕加载失败', detail: t.catalogError });
  if (t.lyricsStatus === 'error')
    rows.push({ target: 'lyrics', label: '本地歌词加载失败', detail: t.lyricsError });
  if (t.chaptersStatus === 'error')
    rows.push({ target: 'chapters', label: '章节列表加载失败', detail: t.chaptersError });
  if (t.primaryCueStatus === 'error')
    rows.push({ target: 'primary', label: '主字幕内容加载失败', detail: t.primaryCueError });
  if (t.secondaryCueStatus === 'error')
    rows.push({ target: 'secondary', label: '副字幕内容加载失败', detail: t.secondaryCueError });
  return rows;
}

function CueRow(
  scope: Scope,
  opts: {
    readonly cue: Accessor<TrackCueLineItem>;
    readonly active: Accessor<boolean>;
    readonly editable: Accessor<boolean>;
    readonly palette: Accessor<ThemePalette>;
    readonly interactions: InteractionRegistry;
    readonly reduced: Accessor<boolean>;
    readonly onSeek: (ms: number) => void;
    readonly onEditLine: (cue: TrackCueLineItem) => void;
    readonly onEditTranslation: (cue: TrackCueLineItem) => void;
    readonly onEditTime: (cue: TrackCueLineItem) => void;
  },
): LimChild {
  const t = taffy();
  const interactive = useInteractive(scope, opts.interactions, {
    onClick: () => opts.onSeek(opts.cue().fromMs),
    trackPress: true,
    trackHover: true,
    pressInScroll: true,
    a11y: () => ({
      role: A11yRole.Button,
      label: `${formatDurationMs(opts.cue().fromMs)} ${opts.cue().text}`,
      selected: opts.active(),
    }),
  });

  const rowVisual = (): VisualSpec => {
    const p = opts.palette();
    const on = opts.active();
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
                        color: color4f(p.line),
                        antiAlias: true,
                      },
                    },
                  ]
                : []),
            ],
          }
        : {}),
      ...(interactive.pressed() ? { layer: { opacity: 0.82 } } : {}),
    };
  };

  return Column(
    scope,
    { width: '100%', gap: 4, shrink: 0, visual: fixed({ hit: HitMode.PassThroughSelf }) },
    LimNode(
      {
        style: fixed({
          display: t.Display.Flex,
          flexDirection: t.FlexDirection.Row,
          alignItems: t.AlignItems.FlexStart,
          gap: { width: t.LengthPercentage.length(10) },
          size: { width: t.Dimension.percent(1) },
          minSize: { height: t.Dimension.length(HIT_TARGET_MIN) },
          padding: {
            left: t.LengthPercentage.length(10),
            right: t.LengthPercentage.length(10),
            top: t.LengthPercentage.length(9),
            bottom: t.LengthPercentage.length(9),
          },
        }),
        visual: rowVisual,
        attach: interactive.attach,
      },
      Text(scope, {
        text: () => formatDurationMs(opts.cue().fromMs),
        fontSize: fixed(TYPOGRAPHY.micro),
        fontWeight: fixed(400),
        color: () => color4f(opts.active() ? opts.palette().accent : opts.palette().muted),
        maxLines: fixed(1),
        style: fixed({ flexShrink: 0, minSize: { width: t.Dimension.length(42) } }),
      }),
      Column(
        scope,
        { grow: 1, shrink: 1, minWidth: 0, gap: 2 },
        Text(scope, {
          text: () => opts.cue().text,
          fontSize: fixed(TYPOGRAPHY.caption),
          fontWeight: fixed(400),
          color: () => color4f(opts.active() ? opts.palette().ink : opts.palette().secondary),
          maxLines: fixed(4),
          ellipsis: fixed(true),
        }),
        Show({
          when: () => opts.cue().secondaryText || opts.cue().localTranslation || null,
          children: (s, sub) =>
            Text(s, {
              text: sub,
              fontSize: fixed(TYPOGRAPHY.micro),
              fontWeight: fixed(400),
              color: () => color4f(opts.palette().muted),
              maxLines: fixed(3),
              ellipsis: fixed(true),
            }),
        }),
      ),
    ),
    Show({
      when: opts.editable,
      children: (es) =>
        Row(
          es,
          { width: '100%', gap: 6, wrap: true, padding: { left: 52 } },
          Chip(es, {
            label: fixed('改词'),
            palette: opts.palette,
            interactions: opts.interactions,
            reduced: opts.reduced,
            pressInScroll: true,
            onClick: () => opts.onEditLine(opts.cue()),
          }),
          Chip(es, {
            label: fixed('译文'),
            palette: opts.palette,
            interactions: opts.interactions,
            reduced: opts.reduced,
            pressInScroll: true,
            onClick: () => opts.onEditTranslation(opts.cue()),
          }),
          Chip(es, {
            label: fixed('校时'),
            palette: opts.palette,
            interactions: opts.interactions,
            reduced: opts.reduced,
            pressInScroll: true,
            onClick: () => opts.onEditTime(opts.cue()),
          }),
        ),
    }),
  );
}

export function SubtitlesSection(scope: Scope, props: SubtitlesSectionProps): LimChild {
  const { tracks, currentPositionMs, palette, interactions, reduced, overlay } = props;
  const searchQuery = signal('');
  const containerWidth = computed<number | '100%'>(() => props.width?.() ?? '100%');
  const fullWidthCard = fixed({ size: { width: taffy().Dimension.percent(1) }, flexShrink: 0 });
  const gapCard = fixed({
    size: { width: taffy().Dimension.percent(1) },
    flexShrink: 0,
    gap: { height: taffy().LengthPercentage.length(8) },
  });

  const seekTo = (ms: number): void => {
    const safe = Math.max(0, Math.floor(ms));
    if (props.onSeek !== undefined) props.onSeek(safe);
    else emitUiIntent({ kind: 'playerAction', op: 'seek', ms: safe });
  };
  const requestLogin = (): void => {
    if (props.onLoginRequest !== undefined) props.onLoginRequest();
    else emitUiIntent({ kind: 'go', route: 'login' });
  };
  const currentVersion = (): number | undefined => untrack(tracks)?.localLyrics?.version;

  const openImportPrompt = (op: 'paste' | 'file'): void => {
    const baseVersion = currentVersion();
    const run = (): void => {
      if (op === 'file') {
        // B17: dispatch directly to host so Android triggers SAF pick_document and desktop opens pendingInput.
        emitLyricOp('file', { version: baseVersion });
        return;
      }
      overlay.openInput({
        title: '粘贴导入歌词',
        label: '粘贴 LRC 或 SRT 文本（支持 \\n 换行）',
        placeholder: '[00:01.00] 歌词内容',
        maxLength: UI_INTENT_LIMITS.lyricInput,
        onSubmit: (value) => emitLyricOp('paste', { input: value, version: baseVersion }),
      });
    };
    if (untrack(tracks)?.localLyrics !== null) {
      overlay.openConfirm({
        title: '替换本地歌词',
        message: '导入成功后将替换当前分 P 已保存的本地歌词和译文，继续吗？',
        onConfirm: run,
      });
    } else run();
  };

  const openExportPrompt = (): void => {
    const baseVersion = currentVersion();
    // B17: route export directly through host pick_document / SAF (desktop falls back to pendingInput).
    emitLyricOp('export', { version: baseVersion });
  };

  const openRenamePrompt = (): void => {
    const baseVersion = currentVersion();
    overlay.openInput({
      title: '重命名本地歌词',
      label: '输入新的本地歌词名称',
      initialValue: untrack(tracks)?.localLyrics?.label ?? '',
      maxLength: 64,
      onSubmit: (value) => emitLyricOp('rename', { input: value, version: baseVersion }),
    });
  };

  const openRemoveConfirm = (): void => {
    const baseVersion = currentVersion();
    overlay.openConfirm({
      title: '移除本地歌词',
      message: '移除当前分 P 保存的本地歌词和译文？原文件会保留。',
      danger: true,
      onConfirm: () => emitLyricOp('remove', { version: baseVersion }),
    });
  };

  return Show({
    when: tracks,
    fallback: (es) =>
      Row(
        es,
        { width: containerWidth, minHeight: 72, align: 'center', justify: 'center' },
        Text(es, {
          text: fixed('暂无字幕轨道信息'),
          fontSize: fixed(TYPOGRAPHY.caption),
          color: () => color4f(palette().muted),
          maxLines: fixed(1),
        }),
      ),
    children: (s, tData) => {
      const failures = computed(() => collectFailures(tData()));
      const primaryChoices = computed(() =>
        tData().choices.filter((c) => c.kind !== 'translation'),
      );
      const secondaryChoices = computed(() => {
        const cur = tData();
        return cur.choices.filter(
          (c) =>
            c.id !== cur.primaryChoice &&
            (c.kind !== 'translation' || cur.primaryChoice === 'lyrics'),
        );
      });
      const filteredCues = computed(() => {
        const q = searchQuery().trim().toLowerCase();
        const list = tData().cues;
        return q.length === 0
          ? list
          : list.filter(
              (c) =>
                c.text.toLowerCase().includes(q) ||
                c.secondaryText.toLowerCase().includes(q) ||
                c.localTranslation.toLowerCase().includes(q),
            );
      });
      const activeCueIndex = computed(() => {
        const pos = currentPositionMs();
        const cues = tData().cues;
        for (let i = cues.length - 1; i >= 0; i--) {
          const c = cues[i]!;
          if (c.fromMs <= pos && (c.toMs <= c.fromMs || pos < c.toMs)) return c.index;
        }
        return -1;
      });
      const canEditLines = computed(
        () =>
          tData().primaryChoice === 'lyrics' && tData().localLyrics !== null && !tData().editorBusy,
      );

      return Column(
        s,
        {
          width: containerWidth,
          gap: 12,
          shrink: 0,
          visual: fixed({ hit: HitMode.PassThroughSelf }),
        },
        Card(
          s,
          {
            palette,
            radius: 12,
            background: () => palette().soft,
            outlined: true,
            style: fullWidthCard,
          },
          Row(
            s,
            {
              width: '100%',
              minHeight: HIT_TARGET_MIN,
              align: 'center',
              justify: 'between',
              padding: { left: 14, right: 8, top: 6, bottom: 6 },
            },
            Text(s, {
              text: fixed('字幕与歌词'),
              fontSize: fixed(TYPOGRAPHY.caption),
              fontWeight: fixed(500),
              color: () => color4f(palette().ink),
              maxLines: fixed(1),
            }),
            Switch(s, {
              checked: () => tData().subtitlesEnabled,
              palette,
              interactions,
              reduced,
              pressInScroll: true,
              a11yLabel: fixed('字幕与歌词开关'),
              onChange: (enabled) =>
                emitUiIntent({ kind: 'drawerAction', op: 'tracksSubtitles', enabled }),
            }),
          ),
          Divider(s, { palette, inset: fixed(14) }),
          Row(
            s,
            {
              width: '100%',
              minHeight: HIT_TARGET_MIN,
              align: 'center',
              justify: 'between',
              padding: { left: 14, right: 8, top: 6, bottom: 6 },
            },
            Text(s, {
              text: fixed('视频章节'),
              fontSize: fixed(TYPOGRAPHY.caption),
              fontWeight: fixed(500),
              color: () => color4f(palette().ink),
              maxLines: fixed(1),
            }),
            Switch(s, {
              checked: () => tData().chaptersEnabled,
              palette,
              interactions,
              reduced,
              pressInScroll: true,
              a11yLabel: fixed('视频章节开关'),
              onChange: (enabled) =>
                emitUiIntent({ kind: 'drawerAction', op: 'tracksChapters', enabled }),
            }),
          ),
        ),
        Show({
          when: () => tData().needLoginForSubtitles,
          children: (ls) =>
            Card(
              ls,
              {
                palette,
                radius: 12,
                background: () => palette().soft,
                outlined: true,
                padding: 12,
                style: gapCard,
              },
              Text(ls, {
                text: fixed('请登录 B 站账号后获取在线字幕'),
                fontSize: fixed(TYPOGRAPHY.caption),
                color: () => color4f(palette().secondary),
                maxLines: fixed(2),
              }),
              Row(
                ls,
                { width: '100%', gap: 8, wrap: true },
                Button(ls, {
                  variant: 'primary',
                  label: fixed('去登录'),
                  minHitHeight: HIT_TARGET_MIN,
                  palette,
                  interactions,
                  reduced,
                  onClick: requestLogin,
                }),
                Button(ls, {
                  variant: 'secondary',
                  label: fixed('重新获取字幕'),
                  minHitHeight: HIT_TARGET_MIN,
                  palette,
                  interactions,
                  reduced,
                  onClick: () =>
                    emitUiIntent({ kind: 'drawerAction', op: 'tracksRetry', target: 'catalog' }),
                }),
              ),
            ),
        }),
        Show({
          when: () => failures().length > 0,
          children: (fs) =>
            Column(
              fs,
              { width: '100%', gap: 6 },
              For({
                each: failures,
                key: (item) => item.target,
                children: (is, item) =>
                  Card(
                    is,
                    {
                      palette,
                      radius: 10,
                      background: () => palette().soft,
                      outlined: true,
                      padding: { left: 12, right: 10, top: 8, bottom: 8 },
                      style: fullWidthCard,
                    },
                    Row(
                      is,
                      { width: '100%', align: 'center', justify: 'between', gap: 8 },
                      Column(
                        is,
                        { grow: 1, shrink: 1, minWidth: 0, gap: 2 },
                        Text(is, {
                          text: () => item().label,
                          fontSize: fixed(TYPOGRAPHY.caption),
                          color: () => color4f(palette().danger),
                          maxLines: fixed(1),
                          ellipsis: fixed(true),
                        }),
                        Show({
                          when: () => item().detail.length > 0,
                          children: (ds) =>
                            Text(ds, {
                              text: () => item().detail,
                              fontSize: fixed(TYPOGRAPHY.micro),
                              color: () => color4f(palette().muted),
                              maxLines: fixed(2),
                              ellipsis: fixed(true),
                            }),
                        }),
                      ),
                      Row(
                        is,
                        { gap: 6, shrink: 0 },
                        Show({
                          when: () => item().allowManual === true,
                          children: (ms) =>
                            Button(ms, {
                              variant: 'secondary',
                              label: fixed('手动选择'),
                              minHitHeight: HIT_TARGET_MIN,
                              palette,
                              interactions,
                              reduced,
                              onClick: () =>
                                emitUiIntent({ kind: 'drawerAction', op: 'tracksManual' }),
                            }),
                        }),
                        Button(is, {
                          variant: 'secondary',
                          label: fixed('重试'),
                          minHitHeight: HIT_TARGET_MIN,
                          palette,
                          interactions,
                          reduced,
                          onClick: () =>
                            emitUiIntent({
                              kind: 'drawerAction',
                              op: 'tracksRetry',
                              target: item().target,
                            }),
                        }),
                      ),
                    ),
                  ),
              }),
            ),
        }),
        Show({
          when: () => tData().subtitlesEnabled,
          children: (ss) =>
            Column(
              ss,
              { width: '100%', gap: 12, shrink: 0 },
              Show({
                when: () => primaryChoices().length > 0,
                children: (ps) =>
                  Column(
                    ps,
                    { width: '100%', gap: 6 },
                    Text(ps, {
                      text: fixed('主字幕轨道'),
                      fontSize: fixed(TYPOGRAPHY.micro),
                      fontWeight: fixed(600),
                      color: () => color4f(palette().muted),
                      maxLines: fixed(1),
                    }),
                    Row(
                      ps,
                      { width: '100%', gap: 6, wrap: true },
                      Chip(ps, {
                        label: fixed('关闭'),
                        selected: () => tData().primaryChoice === null,
                        palette,
                        interactions,
                        reduced,
                        pressInScroll: true,
                        onClick: () =>
                          emitUiIntent({
                            kind: 'drawerAction',
                            op: 'tracksSubtitles',
                            enabled: false,
                          }),
                      }),
                      For({
                        each: primaryChoices,
                        key: (ch) => ch.id,
                        children: (cs, ch) =>
                          Chip(cs, {
                            label: () =>
                              ch().kind === 'lyrics'
                                ? ch().label || '本地歌词'
                                : ch().label || ch().id,
                            selected: () => ch().activePrimary,
                            palette,
                            interactions,
                            reduced,
                            pressInScroll: true,
                            onClick: () =>
                              emitUiIntent({
                                kind: 'drawerAction',
                                op: 'tracksPrimary',
                                track: ch().id,
                              }),
                          }),
                      }),
                    ),
                  ),
              }),
              Show({
                when: () => tData().primaryChoice !== null && secondaryChoices().length > 0,
                children: (bs) =>
                  Column(
                    bs,
                    { width: '100%', gap: 6 },
                    Text(bs, {
                      text: fixed('副字幕轨道（双语）'),
                      fontSize: fixed(TYPOGRAPHY.micro),
                      fontWeight: fixed(600),
                      color: () => color4f(palette().muted),
                      maxLines: fixed(1),
                    }),
                    Row(
                      bs,
                      { width: '100%', gap: 6, wrap: true },
                      Chip(bs, {
                        label: fixed('关闭双语'),
                        selected: () => tData().secondaryChoice === null,
                        palette,
                        interactions,
                        reduced,
                        pressInScroll: true,
                        onClick: () =>
                          emitUiIntent({
                            kind: 'drawerAction',
                            op: 'tracksSecondary',
                            track: null,
                          }),
                      }),
                      For({
                        each: secondaryChoices,
                        key: (ch) => ch.id,
                        children: (cs, ch) =>
                          Chip(cs, {
                            label: () =>
                              ch().kind === 'translation'
                                ? '本地译文'
                                : ch().kind === 'lyrics'
                                  ? ch().label || '本地歌词'
                                  : ch().label || ch().id,
                            selected: () => ch().activeSecondary,
                            palette,
                            interactions,
                            reduced,
                            pressInScroll: true,
                            onClick: () =>
                              emitUiIntent({
                                kind: 'drawerAction',
                                op: 'tracksSecondary',
                                track: ch().id,
                              }),
                          }),
                      }),
                    ),
                  ),
              }),
              Show({
                when: () => tData().primaryChoice !== null,
                children: (os) =>
                  Card(
                    os,
                    {
                      palette,
                      radius: 12,
                      background: () => palette().soft,
                      outlined: true,
                      padding: 12,
                      style: gapCard,
                    },
                    Row(
                      os,
                      { width: '100%', align: 'center', justify: 'between' },
                      Text(os, {
                        text: fixed('时间轴偏移'),
                        fontSize: fixed(TYPOGRAPHY.caption),
                        fontWeight: fixed(500),
                        color: () => color4f(palette().ink),
                        maxLines: fixed(1),
                      }),
                      Text(os, {
                        text: () => formatOffsetLabel(tData().offsetMs),
                        fontSize: fixed(TYPOGRAPHY.micro),
                        color: () => color4f(palette().muted),
                        maxLines: fixed(1),
                      }),
                    ),
                    Row(
                      os,
                      { width: '100%', gap: 6, wrap: true },
                      ...OFFSET_DELTAS.map((spec) =>
                        Chip(os, {
                          label: fixed(spec.label),
                          selected: () => spec.delta === 0 && tData().offsetMs === 0,
                          palette,
                          interactions,
                          reduced,
                          pressInScroll: true,
                          onClick: () => {
                            const next =
                              spec.delta === 0
                                ? 0
                                : Math.max(
                                    -5000,
                                    Math.min(5000, untrack(tData).offsetMs + spec.delta),
                                  );
                            emitUiIntent({ kind: 'drawerAction', op: 'tracksOffset', ms: next });
                          },
                        }),
                      ),
                    ),
                  ),
              }),
              Card(
                ss,
                {
                  palette,
                  radius: 12,
                  background: () => palette().soft,
                  outlined: true,
                  padding: 12,
                  style: gapCard,
                },
                Text(ss, {
                  text: fixed('本地歌词管理'),
                  fontSize: fixed(TYPOGRAPHY.micro),
                  fontWeight: fixed(600),
                  color: () => color4f(palette().muted),
                  maxLines: fixed(1),
                }),
                Show({
                  when: () => tData().localLyrics,
                  children: (ls, loc) =>
                    Row(
                      ls,
                      { width: '100%', align: 'center', justify: 'between', gap: 8 },
                      Column(
                        ls,
                        { grow: 1, shrink: 1, minWidth: 0, gap: 2 },
                        Text(ls, {
                          text: () => loc().label || '本地歌词',
                          fontSize: fixed(TYPOGRAPHY.caption),
                          fontWeight: fixed(500),
                          color: () => color4f(palette().ink),
                          maxLines: fixed(1),
                          ellipsis: fixed(true),
                        }),
                        Text(ls, {
                          text: () =>
                            `${loc().format.toUpperCase()} · ${loc().lineCount} 句${loc().bilingual ? ' · 双语' : ''}`,
                          fontSize: fixed(TYPOGRAPHY.micro),
                          color: () => color4f(palette().muted),
                          maxLines: fixed(1),
                        }),
                      ),
                      Row(
                        ls,
                        { gap: 6, shrink: 0 },
                        Chip(ls, {
                          label: fixed('改名'),
                          disabled: () => tData().editorBusy,
                          palette,
                          interactions,
                          reduced,
                          onClick: openRenamePrompt,
                        }),
                        Chip(ls, {
                          label: fixed('移除'),
                          disabled: () => tData().editorBusy,
                          palette,
                          interactions,
                          reduced,
                          onClick: openRemoveConfirm,
                        }),
                      ),
                    ),
                }),
                Row(
                  ss,
                  { width: '100%', gap: 6, wrap: true },
                  Chip(ss, {
                    label: fixed('粘贴导入'),
                    disabled: () => tData().editorBusy,
                    palette,
                    interactions,
                    reduced,
                    onClick: () => openImportPrompt('paste'),
                  }),
                  Chip(ss, {
                    label: fixed('文件导入'),
                    disabled: () => tData().editorBusy,
                    palette,
                    interactions,
                    reduced,
                    onClick: () => openImportPrompt('file'),
                  }),
                  Show({
                    when: () => tData().cues.length > 0,
                    children: (es) =>
                      Chip(es, {
                        label: fixed('导出 LRC'),
                        disabled: () => tData().editorBusy,
                        palette,
                        interactions,
                        reduced,
                        onClick: openExportPrompt,
                      }),
                  }),
                ),
                Show({
                  when: () => tData().editorNotice.length > 0,
                  children: (ns) =>
                    Text(ns, {
                      text: () => tData().editorNotice,
                      fontSize: fixed(TYPOGRAPHY.micro),
                      color: () => color4f(palette().muted),
                      maxLines: fixed(2),
                    }),
                }),
                Show({
                  when: () => tData().editorError.length > 0,
                  children: (es) =>
                    Row(
                      es,
                      { width: '100%', align: 'center', justify: 'between', gap: 8 },
                      Text(es, {
                        text: () => tData().editorError,
                        fontSize: fixed(TYPOGRAPHY.micro),
                        color: () => color4f(palette().danger),
                        maxLines: fixed(2),
                        ellipsis: fixed(true),
                        style: fixed({ flexGrow: 1, flexShrink: 1 }),
                      }),
                      Show({
                        when: () => tData().editorRetryOp !== null,
                        children: (rs) =>
                          Button(rs, {
                            variant: 'secondary',
                            label: fixed('重试'),
                            minHitHeight: HIT_TARGET_MIN,
                            palette,
                            interactions,
                            reduced,
                            onClick: () => {
                              const op = untrack(tData).editorRetryOp;
                              if (op === 'paste' || op === 'file') openImportPrompt(op);
                              else if (op === 'export') openExportPrompt();
                              else if (op === 'rename') openRenamePrompt();
                              else if (op === 'remove') openRemoveConfirm();
                            },
                          }),
                      }),
                    ),
                }),
              ),
              Show({
                when: () => tData().cues.length >= 15,
                children: (qs) =>
                  TextInput(qs, {
                    value: searchQuery,
                    onChange: (val) => searchQuery(val),
                    placeholder: fixed('搜索字幕或歌词…'),
                    leadingIcon: fixed('search'),
                    clearable: fixed(true),
                    height: HIT_TARGET_MIN,
                    palette,
                    interactions,
                    reduced,
                    a11yLabel: fixed('搜索字幕或歌词'),
                  }),
              }),
              Show({
                when: () => filteredCues().length > 0,
                children: (cs) => {
                  const CUE_GAP = 4;
                  const cueHeight = (cue: TrackCueLineItem, editable: boolean): number =>
                    editable
                      ? 88
                      : cue.secondaryText.length > 0 || cue.localTranslation.length > 0
                        ? 68
                        : 48;
                  const cueListHeight = computed(() =>
                    Math.min(
                      360,
                      Math.max(120, filteredCues().length * (canEditLines() ? 92 : 60)),
                    ),
                  );

                  let cueListCtrl: VirtualListController | null = null;
                  let unsubscribeCueScroll: (() => void) | null = null;
                  let lastRevealedKey = '';
                  let userInteracted = false;

                  const cleanupCueSub = (): void => {
                    unsubscribeCueScroll?.();
                    unsubscribeCueScroll = null;
                  };

                  const revealActiveCue = (): void => {
                    if (cueListCtrl === null) return;
                    // Never disturb reading position during active search or user drag/scroll.
                    if (untrack(searchQuery).trim().length > 0) return;
                    const native = cueListCtrl.nativeController();
                    const snap = native?.state();
                    if (snap?.dragging === true || userInteracted) return;

                    // Wait for real laid-out scroll bounds before firing reveal or marking `lastRevealedKey`.
                    const vpH = snap?.viewport[1] ?? 0;
                    const contentH = snap?.content[1] ?? 0;
                    if (vpH <= 0 || contentH <= 0) return;

                    const list = untrack(filteredCues);
                    const targetCueIdx = untrack(activeCueIndex);
                    if (targetCueIdx < 0 || list.length === 0) return;
                    const pos = list.findIndex((c) => c.index === targetCueIdx);
                    if (pos < 0) return;

                    const data = untrack(tData);
                    const revealKey = `${data.primaryChoice ?? ''}|${data.secondaryChoice ?? ''}|${list.length}|${targetCueIdx}`;
                    if (revealKey === lastRevealedKey) return;

                    const editable = untrack(canEditLines);
                    let rowTop = 0;
                    let rowHeight = 48;
                    let totalHeight = 0;
                    for (let i = 0; i < list.length; i++) {
                      const h = cueHeight(list[i]!, editable);
                      if (i === pos) {
                        rowTop = totalHeight;
                        rowHeight = h;
                      }
                      totalHeight += h + (i + 1 < list.length ? CUE_GAP : 0);
                    }

                    const effectiveTotal = Math.max(contentH, totalHeight);
                    const maxScroll =
                      snap && snap.maxOffset[1] > 0
                        ? snap.maxOffset[1]
                        : Math.max(0, effectiveTotal - vpH);
                    lastRevealedKey = revealKey;
                    if (maxScroll <= 0) return;

                    const scrollY = snap ? snap.offset[1] : untrack(cueListCtrl.offsetY);
                    const rowBottom = rowTop + rowHeight;
                    if (rowTop >= scrollY && rowBottom <= scrollY + vpH) return;

                    const targetY = Math.max(
                      0,
                      Math.min(maxScroll, rowTop - (vpH - rowHeight) * 0.42),
                    );
                    cueListCtrl.scrollToOffset(targetY, !untrack(reduced));
                  };

                  cs.onCleanup(() => {
                    cleanupCueSub();
                    cueListCtrl = null;
                    lastRevealedKey = '';
                    userInteracted = false;
                  });

                  watch(
                    cs,
                    () =>
                      [
                        tData().primaryChoice,
                        tData().secondaryChoice,
                        tData().cues.length,
                        activeCueIndex(),
                      ] as const,
                    () => {
                      userInteracted = false;
                      revealActiveCue();
                    },
                    { equals: shallowArrayEqual },
                  );

                  return VirtualList(cs, {
                    items: filteredCues,
                    keyOf: (cue) => cue.index,
                    itemHeightOf: (cue) => cueHeight(cue, untrack(canEditLines)),
                    gap: CUE_GAP,
                    overscan: 4,
                    viewportHeight: cueListHeight,
                    drawer: props.embedded !== true,
                    onController: (ctrl) => {
                      cleanupCueSub();
                      cueListCtrl = ctrl;
                      lastRevealedKey = '';
                      userInteracted = false;
                      const native = ctrl.nativeController();
                      if (native !== null) {
                        unsubscribeCueScroll = native.subscribe((ev) => {
                          if (ev.reason === 'drag' || ev.reason === 'wheel') {
                            userInteracted = true;
                            return;
                          }
                          if (
                            (ev.reason === 'bounds' || ev.reason === 'restore') &&
                            ev.viewport[1] > 0
                          ) {
                            revealActiveCue();
                          }
                        }, 0);
                      }
                      revealActiveCue();
                    },
                    renderItem: (rs, cue) =>
                      CueRow(rs, {
                        cue,
                        active: () => activeCueIndex() === cue().index,
                        editable: canEditLines,
                        palette,
                        interactions,
                        reduced,
                        onSeek: seekTo,
                        onEditLine: (c) => {
                          const baseVersion = currentVersion();
                          overlay.openInput({
                            title: '编辑本句歌词',
                            label: `第 ${c.index + 1} 句`,
                            initialValue: c.text,
                            maxLength: 512,
                            onSubmit: (val) =>
                              emitLyricOp('line', {
                                line: c.index,
                                input: val,
                                version: baseVersion,
                              }),
                          });
                        },
                        onEditTranslation: (c) => {
                          const baseVersion = currentVersion();
                          overlay.openInput({
                            title: '编辑本句译文',
                            label: '留空提交将清除本句译文',
                            initialValue: c.localTranslation || c.secondaryText,
                            maxLength: 512,
                            onSubmit: (val) => {
                              const trimmed = val.trim();
                              emitLyricOp(
                                trimmed.length === 0 ? 'clearTranslation' : 'translation',
                                { line: c.index, input: trimmed, version: baseVersion },
                              );
                            },
                          });
                        },
                        onEditTime: (c) => {
                          const baseVersion = currentVersion();
                          overlay.openInput({
                            title: '校准时间码',
                            label: '格式：HH:MM:SS,mmm --> HH:MM:SS,mmm',
                            initialValue: `${formatSrtStamp(c.fromMs)} --> ${formatSrtStamp(c.toMs)}`,
                            maxLength: 64,
                            onSubmit: (val) =>
                              emitLyricOp('time', {
                                line: c.index,
                                input: val,
                                version: baseVersion,
                              }),
                          });
                        },
                      }),
                  });
                },
                fallback: (_ns) =>
                  Show({
                    when: () => searchQuery().trim().length > 0,
                    children: (ms) =>
                      Row(
                        ms,
                        { width: '100%', minHeight: 56, align: 'center', justify: 'center' },
                        Text(ms, {
                          text: fixed('未找到匹配的字幕'),
                          fontSize: fixed(TYPOGRAPHY.caption),
                          color: () => color4f(palette().muted),
                          maxLines: fixed(1),
                        }),
                      ),
                  }),
              }),
            ),
        }),
      );
    },
  });
}
