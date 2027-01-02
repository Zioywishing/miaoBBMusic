/**
 * Multi-tab reading sheet (`WatchReadingTabs`) embedded inside `VideoDetail`'s single
 * primary `ScrollView` (`0.4.1` single-scroll architecture).
 *
 * - Continuous white (`palette.surface`) sheet whose top corners dynamically ramp `20dp -> 0dp`
 *   on the 120Hz native path via `SelfRRect { radii: [cornerSlot, ..., 0, 0, 0, 0] }`.
 * - Sticky `52dp` tab header (`zIndex: 2`, solid `palette.surface` underlay) pinned at 120Hz
 *   via `bindStickyTransform(stickyTransformSlot, 'y', H)` with zero JS scroll re-entry.
 * - Tab body (`minHeight = max(0, viewportHeight - 52)`) renders embedded virtualized content
 *   directly in the single outer scroll flow (`CommentListPanel`, `EpisodesTab`, embedded
 *   related list, `SubtitlesSection`) with zero nested vertical `ScrollView`.
 */

import {
  ClipScope,
  HitMode,
  taffy,
  type NodeHandle,
  type SlotHandle,
  type TaffyStyle,
  type VisualSpec,
} from '@lim/ui-core';
import {
  LimNode,
  Show,
  computed,
  fixed,
  untrack,
  watch,
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import { A11yRole, useInteractive, type InteractionRegistry } from '@lim/signals-widgets';
import {
  Column,
  Icon,
  Row,
  Switch,
  Tabs,
  Text,
  createTabContentFade,
  type TabItem,
  type VirtualListExternalScroll,
} from '../../components';
import type { WatchTabId } from '../../contracts/watch';
import { openCommentComposer } from '../../features/discussion/CommentComposer';
import { CommentListPanel, isDiscussionClosed } from '../../features/discussion/CommentListPanel';
import { SubtitlesSection } from '../../features/drawer/SubtitlesSection';
import { measureAnchorBox } from '../../native/measureAnchor';
import { canonicalCommentDraftKey, type DiscussionStore } from '../../stores/discussion';
import type { TsOverlayStore } from '../../stores/overlay';
import type { WatchStore } from '../../stores/watch';
import {
  HIT_TARGET_MIN,
  SPACING,
  TYPOGRAPHY,
  color4f,
  type ThemePalette,
} from '../../theme/tokens';
import { formatCount } from '../../utils/format';
import { EpisodesTab, WATCH_TAB_BAR_HEIGHT } from './episodesTab';
import { RelatedTab } from './relatedTab';

export { WATCH_TAB_BAR_HEIGHT };

export interface WatchReadingTabsProps {
  readonly store: WatchStore;
  readonly discussionStore: DiscussionStore;
  readonly overlay: TsOverlayStore;
  readonly width: Accessor<number>;
  readonly viewportHeight: Accessor<number>;
  readonly headerHeight: Accessor<number>;
  readonly paddingX: Accessor<number>;
  readonly safeBottom?: Accessor<number> | undefined;
  readonly narrow: Accessor<boolean>;
  readonly coarse: Accessor<boolean>;
  readonly palette: Accessor<ThemePalette>;
  readonly reduced: Accessor<boolean>;
  readonly interactions: InteractionRegistry;
  readonly externalScroll: VirtualListExternalScroll;
  readonly stickyTransformSlot: SlotHandle<'matrix'>;
  readonly cornerRadiusSlot: SlotHandle<'scalar'>;
}

const TAB_LABELS: Readonly<Record<WatchTabId, string>> = {
  comments: '评论',
  queue: '选集',
  related: '推荐',
  subtitles: '字幕',
};

export function WatchReadingTabs(scope: Scope, props: WatchReadingTabsProps): LimChild {
  const t = taffy();
  const proj = props.store.projection;
  const activeTab = props.store.activeTab;
  const commentsClosed = computed(() => isDiscussionClosed(props.discussionStore.data()));
  const commentSort = computed<'hot' | 'time'>(() => props.discussionStore.data()?.sort ?? 'hot');

  const tryOpenAutoReply = (): void => {
    const ar = props.discussionStore.consumeAutoReply();
    if (ar === null) return;
    const base = untrack(props.discussionStore.data)?.targetKey ?? '';
    openCommentComposer({
      overlay: props.overlay,
      store: props.discussionStore,
      target: {
        targetKey: canonicalCommentDraftKey(base, ar.rootRpid, ar.parentRpid),
        ...(ar.rootRpid.length > 0 ? { rootRpid: ar.rootRpid } : {}),
        ...(ar.parentRpid.length > 0 ? { parentRpid: ar.parentRpid } : {}),
        ...(ar.replyToName.length > 0 ? { replyToName: ar.replyToName } : {}),
        ...(ar.quote.length > 0 ? { quote: ar.quote } : {}),
      },
      palette: props.palette,
      reduced: props.reduced,
      coarse: props.coarse,
      interactions: props.interactions,
    });
  };

  watch(scope, () => props.discussionStore.data()?.autoReply?.seq ?? 0, tryOpenAutoReply);
  tryOpenAutoReply();

  const tabItems = computed<readonly TabItem<WatchTabId>[]>(() => {
    const p = proj();
    const list = props.store.availableTabs();
    const totalComments = props.discussionStore.data()?.total ?? p?.discussion?.total ?? 0;
    return list.map((id) => ({
      id,
      label: TAB_LABELS[id],
      ...(id === 'comments' && totalComments > 0 ? { countText: formatCount(totalComments) } : {}),
    }));
  });

  const bodyMinHeight = computed(() => Math.max(0, props.viewportHeight() - WATCH_TAB_BAR_HEIGHT));
  const contentFade = createTabContentFade(scope, activeTab, props.reduced);

  return LimNode(
    {
      style: fixed<TaffyStyle>({
        position: t.Position.Relative,
        display: t.Display.Flex,
        flexDirection: t.FlexDirection.Column,
        flexShrink: 0,
        size: { width: t.Dimension.percent(1), height: t.Dimension.auto() },
      }),
      visual: (): VisualSpec => {
        const r = props.cornerRadiusSlot;
        return {
          hit: HitMode.PassThroughSelf,
          shape: {
            kind: 'SelfRRect',
            radii: [r, r, r, r, 0, 0, 0, 0],
          },
          clip: ClipScope.Children,
          underlay: [
            {
              op: 'shape',
              paint: { color: color4f(props.palette().surface), antiAlias: true },
            },
          ],
        };
      },
    },
    // Sticky 52dp Tab Bar (`zIndex: 2`, 120Hz `bindStickyTransform`, solid surface underlay, Opaque hit)
    LimNode(
      {
        style: computed<TaffyStyle>(() => ({
          display: t.Display.Flex,
          flexDirection: t.FlexDirection.Row,
          alignItems: t.AlignItems.Center,
          justifyContent: t.JustifyContent.SpaceBetween,
          gap: { width: t.LengthPercentage.length(SPACING.sm) },
          padding: {
            left: t.LengthPercentage.length(props.paddingX()),
            right: t.LengthPercentage.length(props.paddingX()),
          },
          flexShrink: 0,
          size: {
            width: t.Dimension.percent(1),
            height: t.Dimension.length(WATCH_TAB_BAR_HEIGHT),
          },
        })),
        visual: (): VisualSpec => ({
          hit: HitMode.Opaque,
          zIndex: 2,
          transform: props.stickyTransformSlot,
          underlay: [
            {
              op: 'shape',
              paint: { color: color4f(props.palette().surface), antiAlias: true },
            },
          ],
        }),
      },
      Tabs<WatchTabId>(scope, {
        items: tabItems,
        activeId: activeTab,
        height: WATCH_TAB_BAR_HEIGHT,
        variant: 'underline',
        layout: 'compact',
        gap: 20,
        fontSize: 15,
        palette: props.palette,
        interactions: props.interactions,
        reduced: props.reduced,
        onSelect: (tab) => props.store.selectTab(tab),
      }),
      // Right-aligned contextual control for active tab
      Show({
        when: () => activeTab() === 'comments' && !commentsClosed(),
        children: (sortScope) => {
          let sortBtnRef: NodeHandle | null = null;
          const sortTap = useInteractive(sortScope, props.interactions, {
            onClick: (h, ptr) => {
              const current = untrack(commentSort);
              const anchor = measureAnchorBox(h ?? sortBtnRef, ptr, {
                fallbackWidth: 64,
                fallbackHeight: HIT_TARGET_MIN,
              });
              props.overlay.openMenu({
                kind: 'select',
                anchor,
                items: [
                  { key: 'hot', label: '最热', selected: current === 'hot' },
                  { key: 'time', label: '最新', selected: current === 'time' },
                ],
                onSelect: (idx) => props.discussionStore.setSort(idx === 1 ? 'time' : 'hot'),
              });
            },
            trackPress: true,
            trackHover: true,
            a11y: () => ({
              role: A11yRole.Button,
              label: commentSort() === 'time' ? '评论排序：最新' : '评论排序：最热',
            }),
          });
          return LimNode(
            {
              style: fixed<TaffyStyle>({
                display: t.Display.Flex,
                flexDirection: t.FlexDirection.Row,
                alignItems: t.AlignItems.Center,
                justifyContent: t.JustifyContent.FlexEnd,
                flexShrink: 0,
                gap: { width: t.LengthPercentage.length(3) },
                minSize: {
                  width: t.Dimension.length(HIT_TARGET_MIN),
                  height: t.Dimension.length(HIT_TARGET_MIN),
                },
                padding: {
                  left: t.LengthPercentage.length(8),
                  right: t.LengthPercentage.length(2),
                },
              }),
              visual: () => ({
                hit: HitMode.Auto,
                ...(sortTap.pressed() ? { layer: { opacity: 0.72 } } : {}),
              }),
              attach: sortTap.attach,
              onMountNode: (h) => {
                sortBtnRef = h;
              },
              onUnmountNode: () => {
                sortBtnRef = null;
              },
            },
            Text(sortScope, {
              text: () => (commentSort() === 'time' ? '最新' : '最热'),
              fontSize: fixed(TYPOGRAPHY.caption),
              color: () =>
                color4f(
                  !props.reduced() && sortTap.hovered()
                    ? props.palette().ink
                    : props.palette().secondary,
                ),
              maxLines: fixed(1),
            }),
            Icon(sortScope, {
              name: fixed('down'),
              size: fixed(14),
              color: () =>
                color4f(
                  !props.reduced() && sortTap.hovered()
                    ? props.palette().ink
                    : props.palette().secondary,
                ),
            }),
          );
        },
      }),
      Show({
        when: () => activeTab() === 'related',
        children: (relCtrlScope) =>
          Row(
            relCtrlScope,
            {
              align: 'center',
              gap: 6,
              shrink: 0,
              visual: fixed({ hit: HitMode.PassThroughSelf }),
            },
            Text(relCtrlScope, {
              text: fixed('连播'),
              fontSize: fixed(TYPOGRAPHY.micro),
              color: () => color4f(props.palette().muted),
              maxLines: fixed(1),
            }),
            Switch(relCtrlScope, {
              checked: () => proj()?.episodes.autoNext === true,
              palette: props.palette,
              interactions: props.interactions,
              reduced: props.reduced,
              a11yLabel: fixed('自动连播'),
              onChange: (next) => props.store.toggleAutoNext(next),
            }),
          ),
      }),
    ),
    // Embedded tab body container (`minHeight = max(0, readingViewportH - 52)` so short/empty tabs fold `H`)
    LimNode(
      {
        style: computed<TaffyStyle>(() => ({
          display: t.Display.Flex,
          flexDirection: t.FlexDirection.Column,
          flexShrink: 0,
          size: {
            width: t.Dimension.percent(1),
            height: t.Dimension.auto(),
          },
          minSize: {
            height: t.Dimension.length(bodyMinHeight()),
          },
          ...(props.safeBottom !== undefined
            ? { padding: { bottom: t.LengthPercentage.length(Math.max(0, props.safeBottom())) } }
            : {}),
        })),
        visual: () => ({
          hit: HitMode.PassThroughSelf,
          ...(contentFade.active() ? { layer: { opacity: contentFade.handle } } : {}),
        }),
      },
      // 1. Comments tab (embedded in single ScrollView; composer bar sits OUTSIDE ScrollView)
      Show({
        when: () => activeTab() === 'comments',
        children: (listScope) =>
          CommentListPanel(listScope, {
            store: props.discussionStore,
            overlay: props.overlay,
            width: props.width,
            height: props.viewportHeight,
            narrow: props.narrow,
            coarse: props.coarse,
            palette: props.palette,
            reduced: props.reduced,
            interactions: props.interactions,
            embedded: false,
            externalScroll: props.externalScroll,
            hideHeader: true,
            showComposerBar: false,
          }),
      }),
      // 2. Episodes / Parts / Queue / Chapters tab (embedded in single ScrollView)
      Show({
        when: () => activeTab() === 'queue',
        children: (qScope) =>
          EpisodesTab(qScope, {
            store: props.store,
            overlay: props.overlay,
            width: props.width,
            height: props.viewportHeight,
            paddingX: props.paddingX,
            primary: false,
            externalScroll: props.externalScroll,
            stickyBarHeight: WATCH_TAB_BAR_HEIGHT,
            headerHeight: props.headerHeight,
            palette: props.palette,
            reduced: props.reduced,
            interactions: props.interactions,
          }),
      }),
      // 3. Related recommendations tab (embedded in single ScrollView, unified <CoverOverlayDecor>)
      Show({
        when: () => activeTab() === 'related',
        children: (rScope) =>
          RelatedTab(rScope, {
            store: props.store,
            overlay: props.overlay,
            width: props.width,
            height: props.viewportHeight,
            paddingX: props.paddingX,
            coarse: props.coarse,
            primary: false,
            externalScroll: props.externalScroll,
            palette: props.palette,
            reduced: props.reduced,
            interactions: props.interactions,
          }),
      }),
      // 4. Subtitles tab (embedded directly in single ScrollView)
      Show({
        when: () => activeTab() === 'subtitles',
        children: (subScope) =>
          Column(
            subScope,
            {
              width: '100%',
              shrink: 0,
              padding: () => ({
                left: props.paddingX(),
                right: props.paddingX(),
                top: SPACING.sm,
                bottom: SPACING.xl,
              }),
              visual: fixed({ hit: HitMode.PassThroughSelf }),
            },
            SubtitlesSection(subScope, {
              actions: props.store.subtitleActions,
              tracks: () => proj()?.tracks ?? null,
              currentPositionMs: () => proj()?.currentPositionMs ?? 0,
              palette: props.palette,
              interactions: props.interactions,
              reduced: props.reduced,
              overlay: props.overlay,
              width: () => Math.max(180, props.width() - props.paddingX() * 2),
              embedded: true,
              onSeek: (ms) => props.store.seekChapter(ms),
              onLoginRequest: () => props.store.goLogin(),
            }),
          ),
      }),
    ),
  );
}
