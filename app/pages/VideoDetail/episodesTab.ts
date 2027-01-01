/**
 * Episodes / Parts / Queue / Chapters tab (`EpisodesTab`).
 *
 * Supports `queue` / `parts` / `season` / `chapters` switching, play mode &
 * auto-next controls, PGC season and section pickers, and virtualized lists
 * with >= 44 dp touch targets and active playback highlight.
 */

import { HitMode, taffy, type NodeHandle, type TaffyStyle, type VisualSpec } from '@lim/ui-core';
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
import { A11yRole, useInteractive, type InteractionRegistry } from '@lim/signals-widgets';
import {
  Badge,
  Chip,
  Column,
  Divider,
  EmptyState,
  IconActionButton,
  PillButton,
  Row,
  ScrollView,
  SegmentedControl,
  Switch,
  Text,
  VirtualList,
  type MenuItemSpec,
  type TabItem,
  type VirtualListController,
} from '../../components';
import type { VirtualListExternalScroll } from '../../components/VirtualList';
import { observeNodeLayout } from '../../native/layoutMeasure';
import type {
  EpisodeListTabId,
  WatchChapterItem,
  WatchEpisodeItem,
  WatchPartItem,
  WatchQueueItem,
  WatchSeasonOption,
} from '../../contracts/watch';
import type { AnchorBoxTuple } from '../../native/uiIntents';
import type { TsOverlayStore } from '../../stores/overlay';
import type { WatchStore } from '../../stores/watch';
import {
  HIT_TARGET_MIN,
  RADIUS,
  SPACING,
  TYPOGRAPHY,
  color4f,
  type ThemePalette,
} from '../../theme/tokens';
import { formatDurationMs } from '../../utils/format';

/** Sticky tab bar height matching golden `6d8dfca` (`52dp`). */
export const WATCH_TAB_BAR_HEIGHT = 52;

export interface EpisodesTabProps {
  readonly store: WatchStore;
  readonly overlay: TsOverlayStore;
  readonly width: Accessor<number>;
  readonly height: Accessor<number>;
  readonly paddingX: Accessor<number>;
  readonly primary: boolean;
  readonly externalScroll?: VirtualListExternalScroll | undefined;
  readonly stickyBarHeight?: number | undefined;
  readonly headerHeight?: Accessor<number> | undefined;
  readonly palette: Accessor<ThemePalette>;
  readonly reduced: Accessor<boolean>;
  readonly interactions: InteractionRegistry;
  readonly onScrollOffsetChange?: ((offsetY: number) => void) | undefined;
}

const NEVER_DISABLED: Accessor<boolean> = () => false;
const LIST_LABELS: Readonly<Record<EpisodeListTabId, string>> = {
  chapters: '章节',
  season: '选集',
  parts: '分P',
  queue: '队列',
};
const PLAY_MODE_LABELS: Readonly<Record<'order' | 'single' | 'shuffle', string>> = {
  order: '顺序播放',
  single: '单曲循环',
  shuffle: '随机播放',
};

interface EpisodesAutoRevealOptions {
  readonly listKey: Accessor<string>;
  readonly itemCount: Accessor<number>;
  readonly activeIndex: Accessor<number>;
  readonly itemHeight: number;
  readonly gap: number;
  readonly paddingTop: number;
  readonly contentTopOffset?: Accessor<number> | undefined;
  readonly stickyBarHeight?: number | undefined;
  readonly headerHeight?: Accessor<number> | undefined;
  readonly controlsHeight?: Accessor<number> | undefined;
  readonly suppressed: Accessor<boolean>;
  readonly reduced: Accessor<boolean>;
}

/**
 * Waits for real laid-out scroll bounds (`viewport[1] > 0 && content[1] > 0`) before revealing
 * the active episode/part/chapter/queue row, and never hijacks user scroll/drag or filtering.
 * When embedded inside VideoDetail's single ScrollView, deducts `stickyBarHeight` (52 dp) so the
 * revealed row is never occluded by the pinned sticky tab bar.
 */
function createEpisodesAutoReveal(
  listScope: Scope,
  opts: EpisodesAutoRevealOptions,
): (ctrl: VirtualListController) => void {
  let ctrl: VirtualListController | null = null;
  let unsubscribeScroll: (() => void) | null = null;
  let lastRevealedKey = '';
  let userInteracted = false;

  const tryReveal = (): void => {
    if (ctrl === null) return;
    if (untrack(opts.suppressed)) return;
    const native = ctrl.nativeController();
    const snap = native?.state();
    if (snap?.dragging === true || snap?.animating === true || userInteracted) return;

    const vpH = snap?.viewport[1] ?? 0;
    const contentH = snap?.content[1] ?? 0;
    if (vpH <= 0 || contentH <= 0) return;

    const count = untrack(opts.itemCount);
    const idx = untrack(opts.activeIndex);
    if (count <= 0 || idx < 0 || idx >= count) return;

    const contentTop =
      opts.contentTopOffset !== undefined ? Math.max(0, untrack(opts.contentTopOffset)) : 0;
    const stickyH = Math.max(0, opts.stickyBarHeight ?? 0);
    const headerH = opts.headerHeight !== undefined ? Math.max(0, untrack(opts.headerHeight)) : 0;
    const controlsH =
      opts.controlsHeight !== undefined ? Math.max(0, untrack(opts.controlsHeight)) : 0;
    const key = `${untrack(opts.listKey)}|${count}|${idx}|${Math.round(vpH)}|${Math.round(contentTop)}|${Math.round(stickyH)}|${Math.round(headerH)}|${Math.round(controlsH)}`;
    if (key === lastRevealedKey) return;

    const stride = opts.itemHeight + opts.gap;
    const rowTop = contentTop + opts.paddingTop + idx * stride;
    const rowBottom = rowTop + opts.itemHeight;
    const expectedListBottom =
      contentTop + opts.paddingTop + count * opts.itemHeight + Math.max(0, count - 1) * opts.gap;
    if (contentH < rowBottom) return;
    const maxScroll = snap ? snap.maxOffset[1] : 0;
    if (maxScroll <= 0) {
      if (expectedListBottom <= vpH) {
        lastRevealedKey = key;
      }
      return;
    }
    lastRevealedKey = key;

    const scrollY = snap ? snap.offset[1] : untrack(ctrl.offsetY);
    const visibleTop = stickyH > 0 ? Math.max(headerH, scrollY) + stickyH : scrollY;
    const visibleBottom = scrollY + vpH;
    if (rowTop >= visibleTop && rowBottom <= visibleBottom) return;

    const usableVpH = Math.max(opts.itemHeight, vpH - stickyH);
    const targetY = Math.max(
      0,
      Math.min(maxScroll, rowTop - stickyH - (usableVpH - opts.itemHeight) * 0.38),
    );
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

  watch(
    listScope,
    () =>
      [
        opts.contentTopOffset !== undefined ? Math.round(opts.contentTopOffset()) : 0,
        opts.headerHeight !== undefined ? Math.round(opts.headerHeight()) : 0,
        opts.controlsHeight !== undefined ? Math.round(opts.controlsHeight()) : 0,
      ] as const,
    () => {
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
        if (
          (ev.reason === 'bounds' ||
            ev.reason === 'restore' ||
            (ev.reason === 'animation' && ev.settled)) &&
          ev.viewport[1] > 0
        ) {
          tryReveal();
        }
      }, Number.POSITIVE_INFINITY);
    }
    tryReveal();
  };
}

function rowVisual(
  active: Accessor<boolean>,
  hovered: Accessor<boolean>,
  pressed: Accessor<boolean>,
  disabled: Accessor<boolean>,
  palette: Accessor<ThemePalette>,
  reduced: Accessor<boolean>,
): () => VisualSpec {
  return () => {
    const p = palette();
    const isAct = active();
    const showBg = isAct || (!disabled() && !reduced() && hovered());
    return {
      shape: { kind: 'SelfRRect', radius: RADIUS.thumb },
      hit: HitMode.Auto,
      ...(showBg
        ? {
            underlay: [
              { op: 'shape' as const, paint: { color: color4f(p.soft), antiAlias: true } },
              ...(isAct
                ? [
                    {
                      op: 'shape' as const,
                      geometry: { kind: 'SelfRRect' as const, radius: RADIUS.thumb, inset: 0.5 },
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
      ...(disabled()
        ? { layer: { opacity: 0.48 } }
        : pressed()
          ? { layer: { opacity: 0.78 } }
          : {}),
    };
  };
}

function SimpleTrackRow(
  scope: Scope,
  props: {
    readonly height: number;
    readonly leadWidth: number;
    readonly lead: Accessor<string>;
    readonly title: Accessor<string>;
    readonly badge?: Accessor<string | null> | undefined;
    readonly trailing?: Accessor<string | null> | undefined;
    readonly active: Accessor<boolean>;
    readonly disabled?: Accessor<boolean> | undefined;
    readonly a11yLabel: Accessor<string>;
    readonly palette: Accessor<ThemePalette>;
    readonly reduced: Accessor<boolean>;
    readonly interactions: InteractionRegistry;
    readonly onClick: () => void;
  },
): LimChild {
  const t = taffy();
  const disabled = props.disabled ?? NEVER_DISABLED;
  const interactive = useInteractive(scope, props.interactions, {
    onClick: () => {
      if (!untrack(disabled)) props.onClick();
    },
    trackPress: true,
    trackHover: true,
    pressInScroll: true,
    a11y: () => ({
      role: A11yRole.Button,
      label: props.a11yLabel(),
      selected: props.active(),
      disabled: disabled(),
    }),
  });

  return LimNode(
    {
      style: fixed<TaffyStyle>({
        display: t.Display.Flex,
        flexDirection: t.FlexDirection.Row,
        alignItems: t.AlignItems.Center,
        gap: { width: t.LengthPercentage.length(SPACING.sm) },
        padding: { left: t.LengthPercentage.length(12), right: t.LengthPercentage.length(12) },
        size: { width: t.Dimension.percent(1), height: t.Dimension.length(props.height) },
      }),
      visual: rowVisual(
        props.active,
        interactive.hovered,
        interactive.pressed,
        disabled,
        props.palette,
        props.reduced,
      ),
      attach: interactive.attach,
    },
    Text(scope, {
      text: props.lead,
      fontSize: fixed(TYPOGRAPHY.micro),
      fontWeight: fixed(600),
      color: () => color4f(props.active() ? props.palette().accent : props.palette().muted),
      style: fixed({ flexShrink: 0, minSize: { width: t.Dimension.length(props.leadWidth) } }),
    }),
    Text(scope, {
      text: props.title,
      fontSize: fixed(TYPOGRAPHY.caption),
      maxLines: fixed(1),
      ellipsis: fixed(true),
      color: () => color4f(props.active() ? props.palette().ink : props.palette().secondary),
      style: fixed({ flexGrow: 1, flexShrink: 1, minSize: { width: t.Dimension.length(0) } }),
    }),
    Show({
      when: () => props.badge?.() ?? null,
      children: (bScope, bText) =>
        Badge(bScope, { text: bText, tone: fixed('neutral'), palette: props.palette }),
    }),
    Show({
      when: () => props.trailing?.() ?? null,
      children: (tScope, tText) =>
        Text(tScope, {
          text: tText,
          fontSize: fixed(TYPOGRAPHY.micro),
          color: () => color4f(props.palette().muted),
          style: fixed({ flexShrink: 0 }),
        }),
    }),
  );
}

function QueueRow(
  scope: Scope,
  props: {
    readonly item: Accessor<WatchQueueItem>;
    readonly totalCount: Accessor<number>;
    readonly reordering: Accessor<boolean>;
    readonly palette: Accessor<ThemePalette>;
    readonly reduced: Accessor<boolean>;
    readonly interactions: InteractionRegistry;
    readonly onPlay: (item: WatchQueueItem) => void;
    readonly onRemove: (item: WatchQueueItem) => void;
    readonly onMove: (item: WatchQueueItem, to: number) => void;
  },
): LimChild {
  const t = taffy();
  const active = computed(() => props.item().current);
  const interactive = useInteractive(scope, props.interactions, {
    onClick: () => props.onPlay(props.item()),
    trackPress: true,
    trackHover: true,
    pressInScroll: true,
    a11y: () => ({
      role: A11yRole.Button,
      label: `播放队列第 ${props.item().index + 1} 项 ${props.item().title}`,
      selected: active(),
    }),
  });

  return Row(
    scope,
    {
      width: '100%',
      height: 56,
      align: 'center',
      gap: SPACING.xs,
      padding: { left: 10, right: 4 },
      visual: rowVisual(
        active,
        interactive.hovered,
        interactive.pressed,
        NEVER_DISABLED,
        props.palette,
        props.reduced,
      ),
    },
    LimNode(
      {
        style: fixed<TaffyStyle>({
          display: t.Display.Flex,
          flexDirection: t.FlexDirection.Row,
          alignItems: t.AlignItems.Center,
          flexGrow: 1,
          flexShrink: 1,
          gap: { width: t.LengthPercentage.length(SPACING.sm) },
          minSize: { width: t.Dimension.length(0), height: t.Dimension.length(HIT_TARGET_MIN) },
        }),
        visual: fixed({ hit: HitMode.Auto }),
        attach: interactive.attach,
      },
      Text(scope, {
        text: () => String(props.item().index + 1),
        fontSize: fixed(TYPOGRAPHY.micro),
        fontWeight: fixed(600),
        color: () => color4f(active() ? props.palette().accent : props.palette().muted),
        style: fixed({ flexShrink: 0, minSize: { width: t.Dimension.length(22) } }),
      }),
      Column(
        scope,
        { grow: 1, shrink: 1, minWidth: 0, gap: 2 },
        Text(scope, {
          text: () => props.item().title,
          fontSize: fixed(TYPOGRAPHY.caption),
          maxLines: fixed(1),
          ellipsis: fixed(true),
          color: () => color4f(props.palette().ink),
        }),
        Row(
          scope,
          { align: 'center', gap: SPACING.xs },
          Show({
            when: () => (props.item().authorName.length > 0 ? props.item().authorName : null),
            children: (aScope, aText) =>
              Text(aScope, {
                text: aText,
                fontSize: fixed(11),
                maxLines: fixed(1),
                ellipsis: fixed(true),
                color: () => color4f(props.palette().muted),
                style: fixed({ flexShrink: 1, minSize: { width: t.Dimension.length(0) } }),
              }),
          }),
          Show({
            when: () =>
              props.item().durationMs > 0 ? formatDurationMs(props.item().durationMs) : null,
            children: (dScope, dText) =>
              Text(dScope, {
                text: dText,
                fontSize: fixed(11),
                color: () => color4f(props.palette().tertiary),
                style: fixed({ flexShrink: 0 }),
              }),
          }),
        ),
      ),
    ),
    Show({
      when: props.reordering,
      fallback: (rmScope) =>
        IconActionButton(rmScope, {
          icon: fixed('close'),
          size: fixed(HIT_TARGET_MIN),
          visualSize: fixed(34),
          iconSize: fixed(16),
          label: fixed('从播放队列移除'),
          palette: props.palette,
          reduced: props.reduced,
          interactions: props.interactions,
          onClick: () => props.onRemove(props.item()),
        }),
      children: (mvScope) =>
        Row(
          mvScope,
          { align: 'center', gap: 2 },
          IconActionButton(mvScope, {
            icon: fixed('up'),
            size: fixed(HIT_TARGET_MIN),
            visualSize: fixed(34),
            iconSize: fixed(16),
            disabled: () => props.item().index <= 0,
            label: fixed('上移队列项'),
            palette: props.palette,
            reduced: props.reduced,
            interactions: props.interactions,
            onClick: () => props.onMove(props.item(), props.item().index - 1),
          }),
          IconActionButton(mvScope, {
            icon: fixed('down'),
            size: fixed(HIT_TARGET_MIN),
            visualSize: fixed(34),
            iconSize: fixed(16),
            disabled: () => props.item().index + 1 >= props.totalCount(),
            label: fixed('下移队列项'),
            palette: props.palette,
            reduced: props.reduced,
            interactions: props.interactions,
            onClick: () => props.onMove(props.item(), props.item().index + 1),
          }),
        ),
    }),
  );
}

export function EpisodesTab(scope: Scope, props: EpisodesTabProps): LimChild {
  const proj = props.store.projection;
  const episodesState = computed(() => proj()?.episodes ?? null);
  const activeList = props.store.activeEpisodeList;
  const isPgc = computed(() => proj()?.detail?.isPgc === true);

  const segmentItems = computed<readonly TabItem<EpisodeListTabId>[]>(() =>
    props.store.availableEpisodeLists().map((id) => ({
      id,
      label: id === 'season' ? (isPgc() ? '选集' : '合集') : LIST_LABELS[id],
    })),
  );

  const openSectionPicker = (anchor: AnchorBoxTuple): void => {
    const eps = untrack(episodesState);
    if (eps === null || eps.sections.length <= 1) return;
    const items: MenuItemSpec[] = eps.sections.map((sec) => ({
      key: sec.index,
      label: `${sec.title}（${sec.count}）`,
      selected: sec.active,
    }));
    props.overlay.openMenu({
      kind: 'select',
      items,
      anchor,
      onSelect: (idx) => {
        const target = eps.sections[idx];
        if (target !== undefined) props.store.selectSection(target.index);
      },
    });
  };

  const controlsHeight = computed(() => {
    const eps = episodesState();
    if (eps === null) return 56;
    let h = HIT_TARGET_MIN + SPACING.sm + 8;
    if (props.store.availableEpisodeLists().length > 1) h += HIT_TARGET_MIN + SPACING.sm;
    if (activeList() === 'season' && eps.seasons.length > 1) h += HIT_TARGET_MIN + SPACING.xs;
    return h;
  });

  const measuredControlsHeight = signal<number | null>(null);
  let unobserveControls: (() => void) | null = null;
  const cleanupControlsObserver = (): void => {
    unobserveControls?.();
    unobserveControls = null;
  };
  scope.onCleanup(cleanupControlsObserver);

  const effectiveControlsHeight = computed(() => {
    const m = measuredControlsHeight();
    return m !== null && m > 0 ? m : controlsHeight();
  });

  const isSingleScroll = props.externalScroll !== undefined;
  const stickyBarHeight = props.stickyBarHeight ?? (isSingleScroll ? WATCH_TAB_BAR_HEIGHT : 0);
  const listContentTopOffset = computed(() =>
    props.externalScroll !== undefined
      ? Math.max(0, props.externalScroll.contentTopOffset()) + effectiveControlsHeight()
      : 0,
  );
  const listExternalScroll: VirtualListExternalScroll | undefined =
    props.externalScroll !== undefined
      ? {
          controller: props.externalScroll.controller,
          scrollSlot: props.externalScroll.scrollSlot,
          contentTopOffset: listContentTopOffset,
          viewportHeight: props.externalScroll.viewportHeight,
          ...(props.externalScroll.onScrollOffsetChange !== undefined
            ? { onScrollOffsetChange: props.externalScroll.onScrollOffsetChange }
            : {}),
        }
      : undefined;

  const listViewportHeight = computed(() =>
    isSingleScroll
      ? props.externalScroll!.viewportHeight()
      : Math.max(120, props.height() - controlsHeight()),
  );
  const currentPosMs = computed(() => proj()?.currentPositionMs ?? 0);
  const autoRevealSuppressed = computed(
    () => props.store.queueReordering() || props.store.episodeFilterQuery().trim().length > 0,
  );
  const listPadding = () => ({
    left: props.paddingX(),
    right: props.paddingX(),
    top: SPACING.sm,
    bottom: SPACING.lg,
  });

  const t = taffy();

  return Column(
    scope,
    {
      width: '100%',
      ...(isSingleScroll ? { shrink: 0 } : { height: props.height }),
      visual: fixed({ hit: HitMode.PassThroughSelf }),
    },
    LimNode(
      {
        style: fixed<TaffyStyle>({
          display: t.Display.Flex,
          flexDirection: t.FlexDirection.Column,
          flexShrink: 0,
          size: { width: t.Dimension.percent(1), height: t.Dimension.auto() },
        }),
        visual: fixed({ hit: HitMode.PassThroughSelf }),
        onMountNode: (h: NodeHandle) => {
          cleanupControlsObserver();
          unobserveControls = observeNodeLayout(h, (box) => {
            if (box.height > 0) {
              const prev = untrack(measuredControlsHeight);
              if (prev === null || Math.abs(prev - box.height) > 0.5) {
                measuredControlsHeight(box.height);
              }
            }
          });
        },
        onUnmountNode: cleanupControlsObserver,
      },
      Column(
        scope,
        {
          width: '100%',
          gap: SPACING.xs,
          padding: () => ({
            left: props.paddingX(),
            right: props.paddingX(),
            top: SPACING.sm,
            bottom: SPACING.xs,
          }),
          shrink: 0,
        },
        Show({
          when: () => segmentItems().length > 1,
          children: (segScope) =>
            SegmentedControl<EpisodeListTabId>(segScope, {
              items: segmentItems,
              activeId: activeList,
              width: '100%',
              height: HIT_TARGET_MIN,
              pill: true,
              palette: props.palette,
              reduced: props.reduced,
              interactions: props.interactions,
              onSelect: (tab) => props.store.selectEpisodeListTab(tab),
            }),
        }),
        Show({
          when: () => activeList() === 'season' && (episodesState()?.seasons.length ?? 0) > 1,
          children: (seasonScope) =>
            ScrollView(
              seasonScope,
              { axes: 'horizontal', height: fixed(HIT_TARGET_MIN) },
              Row(
                seasonScope,
                { align: 'center', gap: SPACING.xs },
                For({
                  each: () => episodesState()?.seasons ?? [],
                  key: (s: WatchSeasonOption) => `season:${s.seasonId}`,
                  children: (sScope, sAcc) =>
                    Chip(sScope, {
                      label: () => sAcc().title,
                      selected: () => sAcc().active,
                      minHitHeight: HIT_TARGET_MIN,
                      palette: props.palette,
                      interactions: props.interactions,
                      reduced: props.reduced,
                      onClick: () => props.store.selectSeason(sAcc().seasonId),
                    }),
                }),
              ),
            ),
        }),
        Row(
          scope,
          { width: '100%', align: 'center', justify: 'between', gap: SPACING.xs },
          Show({
            when: () => activeList() === 'queue',
            fallback: () =>
              Row(
                scope,
                { align: 'center', gap: SPACING.xs },
                Show({
                  when: () =>
                    activeList() === 'season' && (episodesState()?.sections.length ?? 0) > 1,
                  fallback: (cntScope) =>
                    Text(cntScope, {
                      text: () => {
                        const eps = episodesState();
                        if (eps === null) return '';
                        if (activeList() === 'parts') return `共 ${eps.parts.length} P`;
                        if (activeList() === 'chapters') return `共 ${eps.chapters.length} 章`;
                        return `共 ${eps.episodes.length} 集`;
                      },
                      fontSize: fixed(TYPOGRAPHY.caption),
                      color: () => color4f(props.palette().muted),
                    }),
                  children: (secScope) =>
                    PillButton(secScope, {
                      label: () => {
                        const eps = episodesState();
                        const cur = eps?.sections[eps.selectedSectionIndex] ?? eps?.sections[0];
                        return cur !== undefined ? `${cur.title}（${cur.count}）` : '分栏';
                      },
                      trailingIcon: fixed('down'),
                      variant: fixed('soft'),
                      height: fixed(34),
                      hitHeight: fixed(HIT_TARGET_MIN),
                      palette: props.palette,
                      reduced: props.reduced,
                      interactions: props.interactions,
                      onTrigger: openSectionPicker,
                    }),
                }),
                Show({
                  when: () =>
                    activeList() === 'season' &&
                    episodesState()?.queueEnabled === true &&
                    (episodesState()?.episodes.length ?? 0) > 0,
                  children: (enqScope) =>
                    PillButton(enqScope, {
                      label: fixed('加入队列'),
                      leadingIcon: fixed('list-plus'),
                      variant: fixed('ghost'),
                      height: fixed(34),
                      hitHeight: fixed(HIT_TARGET_MIN),
                      palette: props.palette,
                      reduced: props.reduced,
                      interactions: props.interactions,
                      onClick: () => props.store.enqueueAllEpisodes(),
                    }),
                }),
              ),
            children: (qBarScope) =>
              Row(
                qBarScope,
                { align: 'center', gap: SPACING.xs },
                PillButton(qBarScope, {
                  label: () => PLAY_MODE_LABELS[episodesState()?.playMode ?? 'order'],
                  leadingIcon: () => {
                    const m = episodesState()?.playMode ?? 'order';
                    return m === 'single' ? 'repeat-1' : m === 'shuffle' ? 'shuffle' : 'repeat';
                  },
                  variant: fixed('soft'),
                  height: fixed(34),
                  hitHeight: fixed(HIT_TARGET_MIN),
                  paddingX: fixed(10),
                  palette: props.palette,
                  reduced: props.reduced,
                  interactions: props.interactions,
                  onClick: () => props.store.queueCycleMode(),
                }),
                Show({
                  when: () => (episodesState()?.queueItems.length ?? 0) > 1,
                  children: (ordScope) =>
                    PillButton(ordScope, {
                      label: () => (props.store.queueReordering() ? '完成' : '排序'),
                      variant: () => (props.store.queueReordering() ? 'filled' : 'ghost'),
                      height: fixed(34),
                      hitHeight: fixed(HIT_TARGET_MIN),
                      paddingX: fixed(10),
                      palette: props.palette,
                      reduced: props.reduced,
                      interactions: props.interactions,
                      onClick: () => props.store.toggleQueueReordering(),
                    }),
                }),
                Show({
                  when: () =>
                    (episodesState()?.queueItems.length ?? 0) > 0 && !props.store.queueReordering(),
                  children: (clrScope) =>
                    PillButton(clrScope, {
                      label: fixed('清空'),
                      variant: fixed('ghost'),
                      height: fixed(34),
                      hitHeight: fixed(HIT_TARGET_MIN),
                      paddingX: fixed(10),
                      palette: props.palette,
                      reduced: props.reduced,
                      interactions: props.interactions,
                      onClick: () =>
                        props.overlay.openConfirm({
                          title: '清空播放队列',
                          message: '确定清空当前播放队列中的所有项目？',
                          confirmLabel: '清空',
                          danger: true,
                          onConfirm: () => props.store.queueClear(),
                        }),
                    }),
                }),
              ),
          }),
          Row(
            scope,
            { align: 'center', gap: SPACING.xs },
            Text(scope, {
              text: fixed('连播'),
              fontSize: fixed(TYPOGRAPHY.micro),
              color: () => color4f(props.palette().muted),
            }),
            Switch(scope, {
              checked: () => episodesState()?.autoNext === true,
              palette: props.palette,
              interactions: props.interactions,
              reduced: props.reduced,
              a11yLabel: fixed('自动连播'),
              onChange: (next) => props.store.toggleAutoNext(next),
            }),
          ),
        ),
      ),
      Divider(scope, { palette: props.palette }),
    ),
    Show({
      when: () => activeList() === 'parts',
      children: (pScope) => {
        const onPartsController = createEpisodesAutoReveal(pScope, {
          listKey: () => `parts:${proj()?.detail?.videoId ?? ''}`,
          itemCount: () => episodesState()?.parts.length ?? 0,
          activeIndex: () => (episodesState()?.parts ?? []).findIndex((p) => p.active),
          itemHeight: 48,
          gap: 4,
          paddingTop: SPACING.sm,
          ...(isSingleScroll
            ? {
                contentTopOffset: listContentTopOffset,
                stickyBarHeight,
                ...(props.headerHeight !== undefined ? { headerHeight: props.headerHeight } : {}),
              }
            : {}),
          controlsHeight: effectiveControlsHeight,
          suppressed: autoRevealSuppressed,
          reduced: props.reduced,
        });
        return VirtualList<WatchPartItem>(pScope, {
          ...(listExternalScroll !== undefined
            ? { externalScroll: listExternalScroll }
            : { primary: props.primary }),
          items: () => episodesState()?.parts ?? [],
          keyOf: (item) => `part:${item.id}`,
          fixedItemHeight: 48,
          gap: 4,
          viewportHeight: listViewportHeight,
          padding: listPadding,
          ...(isSingleScroll
            ? {}
            : { initialOffset: props.store.getTabScrollOffset('queue:parts') }),
          onController: onPartsController,
          onScrollOffsetChange: (y) => {
            if (!isSingleScroll) {
              props.store.setTabScrollOffset('queue:parts', y);
            }
            props.onScrollOffsetChange?.(y);
          },
          renderItem: (rowScope, itemAcc) =>
            SimpleTrackRow(rowScope, {
              height: 48,
              leadWidth: 28,
              lead: () => `P${itemAcc().pageNumber}`,
              title: () => itemAcc().title,
              trailing: () => formatDurationMs(itemAcc().durationMs),
              active: () => itemAcc().active,
              a11yLabel: () => `P${itemAcc().pageNumber} ${itemAcc().title}`,
              palette: props.palette,
              reduced: props.reduced,
              interactions: props.interactions,
              onClick: () => props.store.selectPart(itemAcc().id),
            }),
        });
      },
    }),
    Show({
      when: () => activeList() === 'season',
      children: (_epScope) =>
        Show({
          when: () => (episodesState()?.episodes.length ?? 0) > 0,
          fallback: (eScope) =>
            EmptyState(eScope, {
              icon: fixed('film'),
              title: fixed('暂无选集'),
              palette: props.palette,
              interactions: props.interactions,
              reduced: props.reduced,
            }),
          children: (listScope) => {
            const onSeasonController = createEpisodesAutoReveal(listScope, {
              listKey: () =>
                `season:${episodesState()?.selectedSectionIndex ?? 0}:${episodesState()?.seasons.find((x) => x.active)?.seasonId ?? ''}`,
              itemCount: () => episodesState()?.episodes.length ?? 0,
              activeIndex: () => (episodesState()?.episodes ?? []).findIndex((e) => e.active),
              itemHeight: 52,
              gap: 4,
              paddingTop: SPACING.sm,
              ...(isSingleScroll
                ? {
                    contentTopOffset: listContentTopOffset,
                    stickyBarHeight,
                    ...(props.headerHeight !== undefined
                      ? { headerHeight: props.headerHeight }
                      : {}),
                  }
                : {}),
              suppressed: autoRevealSuppressed,
              reduced: props.reduced,
            });
            return VirtualList<WatchEpisodeItem>(listScope, {
              ...(listExternalScroll !== undefined
                ? { externalScroll: listExternalScroll }
                : { primary: props.primary }),
              items: () => episodesState()?.episodes ?? [],
              keyOf: (item, idx) => `ep:${item.id}:${idx}`,
              fixedItemHeight: 52,
              gap: 4,
              viewportHeight: listViewportHeight,
              padding: listPadding,
              ...(isSingleScroll
                ? {}
                : { initialOffset: props.store.getTabScrollOffset('queue:season') }),
              onController: onSeasonController,
              onScrollOffsetChange: (y) => {
                if (!isSingleScroll) {
                  props.store.setTabScrollOffset('queue:season', y);
                }
                props.onScrollOffsetChange?.(y);
              },
              renderItem: (rowScope, itemAcc, idxAcc) =>
                SimpleTrackRow(rowScope, {
                  height: 52,
                  leadWidth: 24,
                  lead: () => String(idxAcc() + 1).padStart(2, '0'),
                  title: () => itemAcc().title || itemAcc().longTitle,
                  badge: () => (itemAcc().badge.length > 0 ? itemAcc().badge : null),
                  trailing: () =>
                    itemAcc().durationMs > 0 ? formatDurationMs(itemAcc().durationMs) : null,
                  active: () => itemAcc().active,
                  disabled: () => itemAcc().disabled,
                  a11yLabel: () => itemAcc().title || `第 ${idxAcc() + 1} 集`,
                  palette: props.palette,
                  reduced: props.reduced,
                  interactions: props.interactions,
                  onClick: () => props.store.selectEpisode(itemAcc().id),
                }),
            });
          },
        }),
    }),
    Show({
      when: () => activeList() === 'chapters',
      children: (chScope) => {
        const onChaptersController = createEpisodesAutoReveal(chScope, {
          listKey: () => `chapters:${proj()?.detail?.videoId ?? ''}`,
          itemCount: () => episodesState()?.chapters.length ?? 0,
          activeIndex: () => {
            const pos = currentPosMs();
            const list = episodesState()?.chapters ?? [];
            for (let i = list.length - 1; i >= 0; i--) {
              const ch = list[i]!;
              if (pos >= ch.fromMs && (ch.toMs <= ch.fromMs || pos < ch.toMs)) return i;
            }
            return -1;
          },
          itemHeight: 48,
          gap: 4,
          paddingTop: SPACING.sm,
          ...(isSingleScroll
            ? {
                contentTopOffset: listContentTopOffset,
                stickyBarHeight,
                ...(props.headerHeight !== undefined ? { headerHeight: props.headerHeight } : {}),
              }
            : {}),
          controlsHeight: effectiveControlsHeight,
          suppressed: autoRevealSuppressed,
          reduced: props.reduced,
        });
        return VirtualList<WatchChapterItem>(chScope, {
          ...(listExternalScroll !== undefined
            ? { externalScroll: listExternalScroll }
            : { primary: props.primary }),
          items: () => episodesState()?.chapters ?? [],
          keyOf: (item) => `ch:${item.id}:${item.fromMs}`,
          fixedItemHeight: 48,
          gap: 4,
          viewportHeight: listViewportHeight,
          padding: listPadding,
          ...(isSingleScroll
            ? {}
            : { initialOffset: props.store.getTabScrollOffset('queue:chapters') }),
          onController: onChaptersController,
          onScrollOffsetChange: (y) => {
            if (!isSingleScroll) {
              props.store.setTabScrollOffset('queue:chapters', y);
            }
            props.onScrollOffsetChange?.(y);
          },
          renderItem: (rowScope, itemAcc) =>
            SimpleTrackRow(rowScope, {
              height: 48,
              leadWidth: 46,
              lead: () => formatDurationMs(itemAcc().fromMs),
              title: () => itemAcc().title,
              active: () => {
                const pos = currentPosMs();
                const ch = itemAcc();
                return pos >= ch.fromMs && (ch.toMs <= ch.fromMs || pos < ch.toMs);
              },
              a11yLabel: () => `${formatDurationMs(itemAcc().fromMs)} ${itemAcc().title}`,
              palette: props.palette,
              reduced: props.reduced,
              interactions: props.interactions,
              onClick: () => props.store.seekChapter(itemAcc().fromMs),
            }),
        });
      },
    }),
    Show({
      when: () => activeList() === 'queue',
      children: (_qScope) =>
        Show({
          when: () => (episodesState()?.queueItems.length ?? 0) > 0,
          fallback: (eScope) =>
            EmptyState(eScope, {
              icon: fixed('queue'),
              title: fixed('播放队列为空'),
              palette: props.palette,
              interactions: props.interactions,
              reduced: props.reduced,
            }),
          children: (listScope) => {
            const onQueueController = createEpisodesAutoReveal(listScope, {
              listKey: () => 'queue',
              itemCount: () => episodesState()?.queueItems.length ?? 0,
              activeIndex: () => {
                const eps = episodesState();
                if (eps === null) return -1;
                if (eps.currentQueueIndex >= 0 && eps.currentQueueIndex < eps.queueItems.length) {
                  return eps.currentQueueIndex;
                }
                return eps.queueItems.findIndex((it) => it.current);
              },
              itemHeight: 56,
              gap: 4,
              paddingTop: SPACING.sm,
              ...(isSingleScroll
                ? {
                    contentTopOffset: listContentTopOffset,
                    stickyBarHeight,
                    ...(props.headerHeight !== undefined
                      ? { headerHeight: props.headerHeight }
                      : {}),
                  }
                : {}),
              suppressed: autoRevealSuppressed,
              reduced: props.reduced,
            });
            return VirtualList<WatchQueueItem>(listScope, {
              ...(listExternalScroll !== undefined
                ? { externalScroll: listExternalScroll }
                : { primary: props.primary }),
              items: () => episodesState()?.queueItems ?? [],
              keyOf: (item) => `q:${item.index}:${item.videoId}:${item.partId}`,
              fixedItemHeight: 56,
              gap: 4,
              viewportHeight: listViewportHeight,
              padding: listPadding,
              ...(isSingleScroll
                ? {}
                : { initialOffset: props.store.getTabScrollOffset('queue:queue') }),
              onController: onQueueController,
              onScrollOffsetChange: (y) => {
                if (!isSingleScroll) {
                  props.store.setTabScrollOffset('queue:queue', y);
                }
                props.onScrollOffsetChange?.(y);
              },
              renderItem: (rowScope, itemAcc) =>
                QueueRow(rowScope, {
                  item: itemAcc,
                  totalCount: () => episodesState()?.queueItems.length ?? 0,
                  reordering: props.store.queueReordering,
                  palette: props.palette,
                  reduced: props.reduced,
                  interactions: props.interactions,
                  onPlay: (item) => props.store.queuePlay(item),
                  onRemove: (item) => props.store.queueRemove(item),
                  onMove: (item, to) => props.store.queueMove(item, to),
                }),
            });
          },
        }),
    }),
  );
}
