/**
 * Drawer playback queue, multi-part, season/episode, and chapter selector (`QueueSection`).
 */

import {
  For,
  LimNode,
  Show,
  computed,
  fixed,
  shallowArrayEqual,
  untrack,
  watch,
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import { HitMode, taffy, type VisualSpec } from '@lim/ui-core';
import { A11yRole, useInteractive, type InteractionRegistry } from '@lim/signals-widgets';
import {
  Badge,
  Button,
  Card,
  Chip,
  Column,
  IconActionButton,
  Row,
  SegmentedControl,
  Switch,
  Text,
  TextInput,
  VirtualList,
  type IconName,
  type TabItem,
  type VirtualListController,
} from '../../components';
import type { PlayerDrawerProjection } from '../../contracts/drawer';
import type { EpisodeListTabId, WatchQueueItem } from '../../contracts/watch';
import type { DrawerStore } from '../../stores/drawer';
import type { TsOverlayStore } from '../../stores/overlay';
import { HIT_TARGET_MIN, TYPOGRAPHY, color4f, type ThemePalette } from '../../theme/tokens';
import { formatDurationMs } from '../../utils/format';

export interface QueueSectionProps {
  readonly drawer: DrawerStore;
  readonly projection: Accessor<PlayerDrawerProjection>;
  readonly overlay: TsOverlayStore;
  readonly contentWidth: Accessor<number>;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly reduced: Accessor<boolean>;
}

function playModeMeta(mode: 'order' | 'single' | 'shuffle'): { label: string; icon: IconName } {
  if (mode === 'single') return { label: '单曲循环', icon: 'repeat-1' };
  if (mode === 'shuffle') return { label: '随机播放', icon: 'shuffle' };
  return { label: '顺序播放', icon: 'repeat' };
}

interface AutoRevealOptions {
  readonly listKey: Accessor<string>;
  readonly itemCount: Accessor<number>;
  readonly activeIndex: Accessor<number>;
  readonly itemHeight: number;
  readonly gap: number;
  readonly viewportHeight: Accessor<number>;
  readonly suppressed: Accessor<boolean>;
  readonly reduced: Accessor<boolean>;
}

/**
 * Reveals the active queue/episode/part/chapter row on mount, list switch, or active index
 * change ONLY after the native scroll controller reports real laid-out bounds (`viewport[1] > 0`
 * and `content[1] > 0`) and ONLY when the row is partially or fully outside the visible viewport,
 * while never hijacking user scroll/drag, search filtering, or reorder mode.
 */
function createAutoRevealController(
  listScope: Scope,
  opts: AutoRevealOptions,
): (ctrl: VirtualListController) => void {
  let ctrl: VirtualListController | null = null;
  let unsubscribeScroll: (() => void) | null = null;
  let lastRevealedKey = '';
  let userInteracted = false;

  const currentRevealKey = (): string =>
    `${untrack(opts.listKey)}|${untrack(opts.itemCount)}|${untrack(opts.activeIndex)}`;

  const tryReveal = (): void => {
    if (ctrl === null) return;
    if (untrack(opts.suppressed)) return;
    const native = ctrl.nativeController();
    const snap = native?.state();
    if (snap?.dragging === true || userInteracted) return;

    // Wait for real laid-out scroll bounds before firing reveal or marking `lastRevealedKey`.
    const vpH = snap?.viewport[1] ?? 0;
    const contentH = snap?.content[1] ?? 0;
    if (vpH <= 0 || contentH <= 0) return;

    const count = untrack(opts.itemCount);
    const idx = untrack(opts.activeIndex);
    if (count <= 0 || idx < 0 || idx >= count) return;

    const key = currentRevealKey();
    if (key === lastRevealedKey) return;

    const stride = opts.itemHeight + opts.gap;
    const rowTop = idx * stride;
    const rowBottom = rowTop + opts.itemHeight;
    const totalHeight = Math.max(
      contentH,
      count * opts.itemHeight + Math.max(0, count - 1) * opts.gap,
    );
    const maxScroll =
      snap && snap.maxOffset[1] > 0 ? snap.maxOffset[1] : Math.max(0, totalHeight - vpH);
    lastRevealedKey = key;
    if (maxScroll <= 0) return;

    const scrollY = snap ? snap.offset[1] : untrack(ctrl.offsetY);
    if (rowTop >= scrollY && rowBottom <= scrollY + vpH) return;

    const targetY = Math.max(0, Math.min(maxScroll, rowTop - (vpH - opts.itemHeight) * 0.38));
    ctrl.scrollToOffset(targetY, !untrack(opts.reduced));
  };

  const cleanupSub = (): void => {
    unsubscribeScroll?.();
    unsubscribeScroll = null;
  };

  listScope.onCleanup(() => {
    cleanupSub();
    ctrl = null;
    lastRevealedKey = '';
    userInteracted = false;
  });

  watch(
    listScope,
    () => [opts.listKey(), opts.itemCount(), opts.activeIndex()] as const,
    () => {
      userInteracted = false;
      tryReveal();
    },
    { equals: shallowArrayEqual },
  );

  return (nextCtrl) => {
    cleanupSub();
    ctrl = nextCtrl;
    lastRevealedKey = '';
    userInteracted = false;
    const native = nextCtrl.nativeController();
    if (native !== null) {
      unsubscribeScroll = native.subscribe((ev) => {
        if (ev.reason === 'drag' || ev.reason === 'wheel') {
          userInteracted = true;
          return;
        }
        if ((ev.reason === 'bounds' || ev.reason === 'restore') && ev.viewport[1] > 0) {
          tryReveal();
        }
      }, 0);
    }
    tryReveal();
  };
}

function SelectableRow(
  scope: Scope,
  opts: {
    readonly title: Accessor<string>;
    readonly subtitle?: Accessor<string> | undefined;
    readonly prefix?: Accessor<string> | undefined;
    readonly badge?: Accessor<string> | undefined;
    readonly trailing?: Accessor<string> | undefined;
    readonly active: Accessor<boolean>;
    readonly disabled?: Accessor<boolean> | undefined;
    readonly palette: Accessor<ThemePalette>;
    readonly interactions: InteractionRegistry;
    readonly onClick: () => void;
    readonly trailingSlot?: LimChild | undefined;
  },
): LimChild {
  const t = taffy();
  const interactive = useInteractive(scope, opts.interactions, {
    onClick: () => {
      if (opts.disabled?.() !== true) opts.onClick();
    },
    trackPress: true,
    trackHover: true,
    pressInScroll: true,
    a11y: () => ({
      role: A11yRole.Button,
      label: opts.title(),
      selected: opts.active(),
      disabled: opts.disabled?.() === true,
    }),
  });

  const visual = (): VisualSpec => {
    const p = opts.palette();
    const active = opts.active();
    const disabled = opts.disabled?.() === true;
    const bg = active ? p.soft : !disabled && interactive.hovered() ? p.hover : '';
    return {
      shape: { kind: 'SelfRRect', radius: 10 },
      hit: disabled ? HitMode.IgnoreSubtree : HitMode.Auto,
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
      ...(disabled
        ? { layer: { opacity: 0.45 } }
        : interactive.pressed()
          ? { layer: { opacity: 0.8 } }
          : {}),
    };
  };

  return Row(
    scope,
    {
      width: '100%',
      minHeight: HIT_TARGET_MIN,
      align: 'center',
      gap: 4,
      shrink: 0,
      visual: fixed({ hit: HitMode.PassThroughSelf }),
    },
    LimNode(
      {
        style: fixed({
          display: t.Display.Flex,
          flexDirection: t.FlexDirection.Row,
          alignItems: t.AlignItems.Center,
          gap: { width: t.LengthPercentage.length(8) },
          flexGrow: 1,
          flexShrink: 1,
          minSize: { width: t.Dimension.length(0), height: t.Dimension.length(HIT_TARGET_MIN) },
          padding: {
            left: t.LengthPercentage.length(12),
            right: t.LengthPercentage.length(10),
            top: t.LengthPercentage.length(8),
            bottom: t.LengthPercentage.length(8),
          },
        }),
        visual,
        attach: interactive.attach,
      },
      Show({
        when: () => (opts.prefix?.() ?? '') || null,
        children: (s, txt) =>
          Text(s, {
            text: txt,
            fontSize: fixed(TYPOGRAPHY.micro),
            fontWeight: fixed(500),
            color: () => color4f(opts.active() ? opts.palette().ink : opts.palette().muted),
            maxLines: fixed(1),
            style: fixed({ flexShrink: 0 }),
          }),
      }),
      Column(
        scope,
        { grow: 1, shrink: 1, minWidth: 0, gap: 2 },
        Text(scope, {
          text: opts.title,
          fontSize: fixed(TYPOGRAPHY.caption),
          fontWeight: fixed(400),
          color: () => color4f(opts.palette().ink),
          maxLines: fixed(1),
          ellipsis: fixed(true),
        }),
        Show({
          when: () => (opts.subtitle?.() ?? '') || null,
          children: (s, txt) =>
            Text(s, {
              text: txt,
              fontSize: fixed(TYPOGRAPHY.micro),
              color: () => color4f(opts.palette().muted),
              maxLines: fixed(1),
              ellipsis: fixed(true),
            }),
        }),
      ),
      Show({
        when: () => (opts.badge?.() ?? '') || null,
        children: (s, txt) => Badge(s, { text: txt, tone: 'neutral', palette: opts.palette }),
      }),
      Show({
        when: () => (opts.trailing?.() ?? '') || null,
        children: (s, txt) =>
          Text(s, {
            text: txt,
            fontSize: fixed(TYPOGRAPHY.micro),
            color: () => color4f(opts.palette().muted),
            maxLines: fixed(1),
            style: fixed({ flexShrink: 0 }),
          }),
      }),
    ),
    ...(opts.trailingSlot !== undefined ? [opts.trailingSlot] : []),
  );
}

export function QueueSection(scope: Scope, props: QueueSectionProps): LimChild {
  const { drawer, projection, overlay, contentWidth, palette, interactions, reduced } = props;
  const q = computed(() => projection().queue);
  const queryLower = computed(() => drawer.queueSearchQuery().trim().toLowerCase());

  const tabItems = computed<readonly TabItem<EpisodeListTabId>[]>(() => {
    const data = q();
    const out: TabItem<EpisodeListTabId>[] = [];
    for (const tab of drawer.availableQueueTabs()) {
      if (tab === 'chapters') out.push({ id: 'chapters', label: `章节 (${data.chapters.length})` });
      else if (tab === 'season')
        out.push({ id: 'season', label: `选集 (${data.episodes.length})` });
      else if (tab === 'parts') out.push({ id: 'parts', label: `分P (${data.parts.length})` });
      else if (tab === 'queue') out.push({ id: 'queue', label: `队列 (${data.items.length})` });
    }
    return out;
  });

  const filteredParts = computed(() => {
    const kw = queryLower();
    return kw.length === 0
      ? q().parts
      : q().parts.filter(
          (p) => p.title.toLowerCase().includes(kw) || `p${p.pageNumber}`.includes(kw),
        );
  });
  const filteredEpisodes = computed(() => {
    const kw = queryLower();
    return kw.length === 0
      ? q().episodes
      : q().episodes.filter(
          (e) => e.title.toLowerCase().includes(kw) || e.longTitle.toLowerCase().includes(kw),
        );
  });
  const filteredChapters = computed(() => {
    const kw = queryLower();
    return kw.length === 0
      ? q().chapters
      : q().chapters.filter((c) => c.title.toLowerCase().includes(kw));
  });
  const showSearch = computed(() => {
    const tab = drawer.queueTab();
    return (
      (tab === 'parts' && q().parts.length >= 15) ||
      (tab === 'season' && q().episodes.length >= 15) ||
      (tab === 'chapters' && q().chapters.length >= 15)
    );
  });
  const searchPlaceholder = computed(() => {
    const tab = drawer.queueTab();
    if (tab === 'chapters') return '筛章节…';
    if (tab === 'parts') return '筛分 P…';
    return '筛合集…';
  });
  const autoRevealSuppressed = computed(() => queryLower().length > 0 || drawer.queueReorderMode());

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
        padding: { left: 10, right: 8, top: 6, bottom: 6 },
        style: fixed({ flexShrink: 0 }),
      },
      Row(
        scope,
        { width: '100%', minHeight: HIT_TARGET_MIN, align: 'center', justify: 'between', gap: 8 },
        Button(scope, {
          variant: 'secondary',
          icon: () => playModeMeta(q().playMode).icon,
          label: () => playModeMeta(q().playMode).label,
          minHitHeight: HIT_TARGET_MIN,
          palette,
          interactions,
          reduced,
          onClick: () => drawer.queueCycleMode(),
        }),
        Row(
          scope,
          { align: 'center', gap: 6, shrink: 0 },
          Text(scope, {
            text: fixed('自动连播'),
            fontSize: fixed(TYPOGRAPHY.caption),
            color: () => color4f(palette().secondary),
            maxLines: fixed(1),
          }),
          Switch(scope, {
            checked: () => q().autoNext,
            palette,
            interactions,
            reduced,
            pressInScroll: true,
            a11yLabel: fixed('自动连播'),
            onChange: (next) => drawer.queueToggleAutoNext(next),
          }),
        ),
      ),
    ),
    Show({
      when: () => tabItems().length > 1,
      children: (s) =>
        SegmentedControl<EpisodeListTabId>(s, {
          items: tabItems,
          activeId: drawer.queueTab,
          onSelect: (tab) => drawer.setQueueTab(tab),
          palette,
          interactions,
          reduced,
          width: contentWidth,
          height: HIT_TARGET_MIN,
        }),
    }),
    Show({
      when: showSearch,
      children: (s) =>
        TextInput(s, {
          value: drawer.queueSearchQuery,
          onChange: (val) => drawer.setQueueSearchQuery(val),
          placeholder: searchPlaceholder,
          leadingIcon: fixed('search'),
          clearable: fixed(true),
          height: HIT_TARGET_MIN,
          palette,
          interactions,
          reduced,
          a11yLabel: fixed('筛选分集或章节'),
        }),
    }),
    Show({
      when: () => drawer.queueTab() === 'season',
      children: (s) => {
        const epViewportH = computed(() =>
          Math.min(380, Math.max(96, filteredEpisodes().length * 52)),
        );
        const onSeasonController = createAutoRevealController(s, {
          listKey: () =>
            `season:${q().selectedSectionIndex}:${q().seasons.find((x) => x.active)?.seasonId ?? ''}`,
          itemCount: () => filteredEpisodes().length,
          activeIndex: () => filteredEpisodes().findIndex((ep) => ep.active),
          itemHeight: 48,
          gap: 4,
          viewportHeight: epViewportH,
          suppressed: autoRevealSuppressed,
          reduced,
        });
        return Column(
          s,
          { width: contentWidth, gap: 8, shrink: 0 },
          Show({
            when: () => q().seasons.length > 1,
            children: (ss) =>
              Row(
                ss,
                { width: contentWidth, gap: 6, wrap: true },
                For({
                  each: () => q().seasons,
                  key: (it) => it.seasonId,
                  children: (cs, opt) =>
                    Chip(cs, {
                      label: () => opt().title,
                      selected: () => opt().active,
                      palette,
                      interactions,
                      reduced,
                      onClick: () => drawer.selectSeason(opt().seasonId),
                    }),
                }),
              ),
          }),
          Row(
            s,
            { width: contentWidth, align: 'center', justify: 'between', gap: 8, wrap: true },
            Row(
              s,
              { gap: 6, wrap: true, grow: 1, shrink: 1 },
              For({
                each: () => q().sections,
                key: (sec) => sec.index,
                children: (cs, sec) =>
                  Chip(cs, {
                    label: () => `${sec().title} (${sec().count})`,
                    selected: () => sec().active,
                    palette,
                    interactions,
                    reduced,
                    onClick: () => drawer.selectSectionIndex(sec().index),
                  }),
              }),
            ),
            Show({
              when: () => q().enabled && q().episodes.length > 0,
              children: (es) =>
                Button(es, {
                  variant: 'secondary',
                  icon: fixed('list-plus'),
                  label: fixed('全部入队'),
                  minHitHeight: HIT_TARGET_MIN,
                  palette,
                  interactions,
                  reduced,
                  onClick: () => drawer.enqueueAllEpisodes(),
                }),
            }),
          ),
          VirtualList(s, {
            items: filteredEpisodes,
            keyOf: (ep) => ep.id,
            fixedItemHeight: 48,
            gap: 4,
            overscan: 4,
            drawer: true,
            viewportHeight: epViewportH,
            onController: onSeasonController,
            renderItem: (rs, ep, idx) =>
              SelectableRow(rs, {
                prefix: () => String(idx() + 1).padStart(2, '0'),
                title: () => ep().longTitle || ep().title,
                badge: () => ep().badge,
                trailing: () => (ep().durationMs > 0 ? formatDurationMs(ep().durationMs) : ''),
                active: () => ep().active,
                disabled: () => ep().disabled,
                palette,
                interactions,
                onClick: () => drawer.selectEpisode(ep().id),
              }),
          }),
        );
      },
    }),
    Show({
      when: () => drawer.queueTab() === 'parts',
      children: (s) => {
        const partsViewportH = computed(() =>
          Math.min(380, Math.max(96, filteredParts().length * 52)),
        );
        const onPartsController = createAutoRevealController(s, {
          listKey: () => 'parts',
          itemCount: () => filteredParts().length,
          activeIndex: () => filteredParts().findIndex((part) => part.active),
          itemHeight: 48,
          gap: 4,
          viewportHeight: partsViewportH,
          suppressed: autoRevealSuppressed,
          reduced,
        });
        return Column(
          s,
          { width: contentWidth, gap: 4, shrink: 0 },
          Show({
            when: () => q().enabled && q().parts.length > 1,
            children: (es) =>
              Row(
                es,
                { width: contentWidth, justify: 'end' },
                Button(es, {
                  variant: 'secondary',
                  icon: fixed('list-plus'),
                  label: fixed('全部入队'),
                  minHitHeight: HIT_TARGET_MIN,
                  palette,
                  interactions,
                  reduced,
                  onClick: () => drawer.enqueueAllEpisodes(),
                }),
              ),
          }),
          VirtualList(s, {
            items: filteredParts,
            keyOf: (part) => part.id,
            fixedItemHeight: 48,
            gap: 4,
            overscan: 4,
            drawer: true,
            viewportHeight: partsViewportH,
            onController: onPartsController,
            renderItem: (rs, part) =>
              SelectableRow(rs, {
                prefix: () => `P${part().pageNumber}`,
                title: () => part().title || `分 P ${part().pageNumber}`,
                trailing: () => formatDurationMs(part().durationMs),
                active: () => part().active,
                palette,
                interactions,
                onClick: () => drawer.selectPart(part().id),
              }),
          }),
        );
      },
    }),
    Show({
      when: () => drawer.queueTab() === 'chapters',
      children: (s) => {
        const chaptersViewportH = computed(() =>
          Math.min(380, Math.max(96, filteredChapters().length * 52)),
        );
        const onChaptersController = createAutoRevealController(s, {
          listKey: () => 'chapters',
          itemCount: () => filteredChapters().length,
          activeIndex: () => {
            const pos = projection().positionMs;
            const list = filteredChapters();
            for (let i = list.length - 1; i >= 0; i--) {
              const ch = list[i]!;
              if (ch.fromMs <= pos && (ch.toMs <= ch.fromMs || pos < ch.toMs)) return i;
            }
            return -1;
          },
          itemHeight: 48,
          gap: 4,
          viewportHeight: chaptersViewportH,
          suppressed: autoRevealSuppressed,
          reduced,
        });
        return Column(
          s,
          { width: contentWidth, gap: 4, shrink: 0 },
          VirtualList(s, {
            items: filteredChapters,
            keyOf: (ch) => ch.id,
            fixedItemHeight: 48,
            gap: 4,
            overscan: 4,
            drawer: true,
            viewportHeight: chaptersViewportH,
            onController: onChaptersController,
            renderItem: (rs, ch) =>
              SelectableRow(rs, {
                prefix: () => formatDurationMs(ch().fromMs),
                title: () => ch().title,
                active: () => {
                  const pos = projection().positionMs;
                  return ch().fromMs <= pos && (ch().toMs <= ch().fromMs || pos < ch().toMs);
                },
                palette,
                interactions,
                onClick: () => drawer.seekChapter(ch().fromMs),
              }),
          }),
        );
      },
    }),
    Show({
      when: () => drawer.queueTab() === 'queue',
      children: (qs) =>
        Column(
          qs,
          { width: contentWidth, gap: 8, shrink: 0 },
          Row(
            qs,
            { width: contentWidth, align: 'center', justify: 'between', gap: 8 },
            Text(qs, {
              text: () => `播放队列 (${q().items.length})`,
              fontSize: fixed(TYPOGRAPHY.micro),
              fontWeight: fixed(600),
              color: () => color4f(palette().muted),
              maxLines: fixed(1),
            }),
            Show({
              when: () => q().items.length > 0,
              children: (os) =>
                Row(
                  os,
                  { gap: 6, shrink: 0 },
                  Show({
                    when: () => q().items.length > 1,
                    children: (ts) =>
                      Chip(ts, {
                        label: () => (drawer.queueReorderMode() ? '完成' : '排序'),
                        selected: drawer.queueReorderMode,
                        palette,
                        interactions,
                        reduced,
                        onClick: () => drawer.toggleQueueReorderMode(),
                      }),
                  }),
                  Show({
                    when: () => !drawer.queueReorderMode(),
                    children: (cs) =>
                      Chip(cs, {
                        label: fixed('清空'),
                        palette,
                        interactions,
                        reduced,
                        onClick: () =>
                          overlay.openConfirm({
                            title: '清空播放队列',
                            message: '清空播放队列？',
                            danger: true,
                            onConfirm: () => drawer.queueClear(),
                          }),
                      }),
                  }),
                ),
            }),
          ),
          Show({
            when: () => q().error.length > 0,
            children: (es) =>
              Text(es, {
                text: () => q().error,
                fontSize: fixed(TYPOGRAPHY.micro),
                color: () => color4f(palette().danger),
                maxLines: fixed(2),
              }),
          }),
          Show({
            when: () => q().items.length > 0,
            children: (ls) => {
              const queueViewportH = computed(() =>
                Math.min(380, Math.max(112, q().items.length * 60)),
              );
              const onQueueController = createAutoRevealController(ls, {
                listKey: () => 'queue',
                itemCount: () => q().items.length,
                activeIndex: () => {
                  const items = q().items;
                  const idx = q().currentIndex;
                  if (idx >= 0 && idx < items.length) return idx;
                  return items.findIndex((it) => it.current);
                },
                itemHeight: 56,
                gap: 4,
                viewportHeight: queueViewportH,
                suppressed: autoRevealSuppressed,
                reduced,
              });
              return VirtualList<WatchQueueItem>(ls, {
                items: () => q().items,
                keyOf: (item) => `${item.videoId}::${item.partId}::${item.index}`,
                fixedItemHeight: 56,
                gap: 4,
                overscan: 4,
                drawer: true,
                viewportHeight: queueViewportH,
                onController: onQueueController,
                renderItem: (rs, item: Accessor<WatchQueueItem>) =>
                  SelectableRow(rs, {
                    title: () => item().title || item().videoId,
                    subtitle: () =>
                      `${item().authorName || '未知 UP'} · ${formatDurationMs(item().durationMs)}`,
                    active: () => item().current,
                    palette,
                    interactions,
                    onClick: () => {
                      const it = item();
                      drawer.selectQueueRow(it.index);
                      drawer.queuePlay(it.index, it.videoId, it.partId);
                    },
                    trailingSlot: Show({
                      when: drawer.queueReorderMode,
                      children: (ms) =>
                        Row(
                          ms,
                          { shrink: 0 },
                          IconActionButton(ms, {
                            icon: fixed('up'),
                            size: fixed(HIT_TARGET_MIN),
                            iconSize: fixed(16),
                            tone: fixed('ghost'),
                            label: fixed('上移'),
                            disabled: () => item().index <= 0,
                            palette,
                            reduced,
                            interactions,
                            onClick: () => {
                              const it = item();
                              if (it.index > 0)
                                drawer.queueMove(it.index, it.index - 1, it.videoId, it.partId);
                            },
                          }),
                          IconActionButton(ms, {
                            icon: fixed('down'),
                            size: fixed(HIT_TARGET_MIN),
                            iconSize: fixed(16),
                            tone: fixed('ghost'),
                            label: fixed('下移'),
                            disabled: () => item().index + 1 >= q().items.length,
                            palette,
                            reduced,
                            interactions,
                            onClick: () => {
                              const it = item();
                              if (it.index + 1 < q().items.length)
                                drawer.queueMove(it.index, it.index + 1, it.videoId, it.partId);
                            },
                          }),
                        ),
                      fallback: (rms) =>
                        IconActionButton(rms, {
                          icon: fixed('trash'),
                          size: fixed(HIT_TARGET_MIN),
                          iconSize: fixed(16),
                          tone: fixed('ghost'),
                          label: fixed('从队列移除'),
                          palette,
                          reduced,
                          interactions,
                          onClick: () => {
                            const it = item();
                            drawer.queueRemove(it.index, it.videoId, it.partId);
                          },
                        }),
                    }),
                  }),
              });
            },
            fallback: (ems) =>
              Card(
                ems,
                {
                  palette,
                  width: contentWidth,
                  radius: 12,
                  background: () => palette().soft,
                  outlined: true,
                  padding: 18,
                },
                Text(ems, {
                  text: () =>
                    q().ready ? '队列为空，可从视频详情或收藏添加。' : '正在加载播放队列…',
                  fontSize: fixed(TYPOGRAPHY.caption),
                  align: fixed('center'),
                  color: () => color4f(palette().muted),
                  maxLines: fixed(2),
                }),
              ),
          }),
        ),
    }),
  );
}
