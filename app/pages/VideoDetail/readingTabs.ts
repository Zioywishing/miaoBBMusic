/**
 * Multi-tab reading panel (`WatchReadingTabs`) shared by both wide right rail
 * and narrow bottom reading region (`0.4.0` parity: `6d8dfca:src/watch/rail.rs`).
 *
 * - Single header `Row` with left-aligned compact `Tabs` (`layout: 'compact'`,
 *   inline muted `countText` instead of pill badge, ZERO full-width grey Divider)
 *   and right-aligned contextual control (`最热 ∨`/`最新 ∨` sort menu on `comments`,
 *   compact `连播` switch on `related`).
 * - Strictly reuses:
 *   - `CommentListPanel` (`hideHeader: true`), `CommentThreadPanel`, `openCommentComposer`
 *   - `EpisodesTab` for `queue`
 *   - `RelatedTab` for `related`
 *   - `SubtitlesSection` for `subtitles`
 */

import {
  HitMode,
  SlotKind,
  taffy,
  type NodeHandle,
  type SlotHandle,
  type TaffyStyle,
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
  ScrollView,
  Switch,
  Tabs,
  Text,
  createTabContentFade,
  type TabItem,
} from '../../components';
import type { WatchTabId } from '../../contracts/watch';
import { openCommentComposer } from '../../features/discussion/CommentComposer';
import { CommentListPanel, isDiscussionClosed } from '../../features/discussion/CommentListPanel';
import { CommentThreadPanel } from '../../features/discussion/CommentThreadPanel';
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
import { EpisodesTab } from './episodesTab';
import { RelatedTab } from './relatedTab';

export interface WatchReadingTabsProps {
  readonly store: WatchStore;
  readonly discussionStore: DiscussionStore;
  readonly overlay: TsOverlayStore;
  readonly width: Accessor<number>;
  readonly height: Accessor<number>;
  readonly paddingX: Accessor<number>;
  readonly narrow: Accessor<boolean>;
  readonly coarse: Accessor<boolean>;
  readonly primary: boolean;
  readonly palette: Accessor<ThemePalette>;
  readonly reduced: Accessor<boolean>;
  readonly interactions: InteractionRegistry;
  readonly composerShiftSlot?: SlotHandle<SlotKind.Matrix> | undefined;
  readonly onScrollOffsetChange?: ((offsetY: number) => void) | undefined;
}

const TAB_BAR_HEIGHT = 48;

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
  const inThread = computed(() => props.discussionStore.data()?.thread !== null);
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

  const showTabBar = computed(() => !(activeTab() === 'comments' && inThread()));
  const contentHeight = computed(() => {
    const barH = showTabBar() ? TAB_BAR_HEIGHT : 0;
    return Math.max(120, props.height() - barH);
  });

  const contentFade = createTabContentFade(scope, activeTab, props.reduced);

  return Column(
    scope,
    {
      width: props.width,
      height: props.height,
      shrink: 0,
      visual: () => ({
        hit: HitMode.PassThroughSelf,
        underlay: [
          { op: 'shape', paint: { color: color4f(props.palette().surface), antiAlias: true } },
        ],
      }),
    },
    Show({
      when: showTabBar,
      children: (barScope) =>
        Row(
          barScope,
          {
            width: '100%',
            height: TAB_BAR_HEIGHT,
            align: 'center',
            justify: 'between',
            gap: SPACING.sm,
            padding: () => ({ left: props.paddingX(), right: props.paddingX() }),
            shrink: 0,
            visual: fixed({ hit: HitMode.PassThroughSelf }),
          },
          Tabs<WatchTabId>(barScope, {
            items: tabItems,
            activeId: activeTab,
            height: TAB_BAR_HEIGHT,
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
            when: () => activeTab() === 'comments' && !inThread() && !commentsClosed(),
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
    }),
    LimNode(
      {
        style: computed<TaffyStyle>(() => ({
          display: t.Display.Flex,
          flexDirection: t.FlexDirection.Column,
          size: {
            width: t.Dimension.percent(1),
            height: t.Dimension.length(contentHeight()),
          },
        })),
        visual: () => ({
          hit: HitMode.PassThroughSelf,
          ...(contentFade.active() ? { layer: { opacity: contentFade.handle } } : {}),
        }),
      },
      // 1. Comments tab: 100% reuses CommentListPanel (`hideHeader: true`) + CommentThreadPanel
      Show({
        when: () => activeTab() === 'comments',
        children: (_cScope) =>
          Show({
            when: inThread,
            fallback: (listScope) =>
              CommentListPanel(listScope, {
                store: props.discussionStore,
                overlay: props.overlay,
                width: props.width,
                height: contentHeight,
                narrow: props.narrow,
                coarse: props.coarse,
                palette: props.palette,
                reduced: props.reduced,
                interactions: props.interactions,
                embedded: false,
                primary: props.primary,
                hideHeader: true,
                showComposerBar: true,
                ...(props.composerShiftSlot !== undefined
                  ? { composerShiftSlot: props.composerShiftSlot }
                  : {}),
                onScrollOffsetChange: (y) => {
                  props.store.setTabScrollOffset('comments', y);
                  props.onScrollOffsetChange?.(y);
                },
              }),
            children: (threadScope) =>
              CommentThreadPanel(threadScope, {
                store: props.discussionStore,
                overlay: props.overlay,
                width: props.width,
                height: contentHeight,
                coarse: props.coarse,
                palette: props.palette,
                reduced: props.reduced,
                interactions: props.interactions,
                primary: props.primary,
              }),
          }),
      }),
      // 2. Episodes / Parts / Queue / Chapters tab
      Show({
        when: () => activeTab() === 'queue',
        children: (qScope) =>
          EpisodesTab(qScope, {
            store: props.store,
            overlay: props.overlay,
            width: props.width,
            height: contentHeight,
            paddingX: props.paddingX,
            primary: props.primary,
            palette: props.palette,
            reduced: props.reduced,
            interactions: props.interactions,
            onScrollOffsetChange: props.onScrollOffsetChange,
          }),
      }),
      // 3. Related recommendations tab
      Show({
        when: () => activeTab() === 'related',
        children: (rScope) =>
          RelatedTab(rScope, {
            store: props.store,
            overlay: props.overlay,
            width: props.width,
            height: contentHeight,
            paddingX: props.paddingX,
            coarse: props.coarse,
            primary: props.primary,
            palette: props.palette,
            reduced: props.reduced,
            interactions: props.interactions,
            onScrollOffsetChange: props.onScrollOffsetChange,
          }),
      }),
      // 4. Subtitles tab: 100% reuses SubtitlesSection
      Show({
        when: () => activeTab() === 'subtitles',
        children: (subScope) =>
          ScrollView(
            subScope,
            {
              axes: 'vertical',
              primary: props.primary,
              width: fixed('100%'),
              height: contentHeight,
              initialOffset: [0, props.store.getTabScrollOffset('subtitles')],
              onScrollStateChange: (ev) => {
                props.store.setTabScrollOffset('subtitles', ev.offset[1]);
                props.onScrollOffsetChange?.(ev.offset[1]);
              },
            },
            SubtitlesSection(subScope, {
              tracks: () => proj()?.tracks ?? null,
              currentPositionMs: () => proj()?.currentPositionMs ?? 0,
              palette: props.palette,
              interactions: props.interactions,
              reduced: props.reduced,
              overlay: props.overlay,
              width: props.width,
              embedded: true,
              onSeek: (ms) => props.store.seekChapter(ms),
              onLoginRequest: () => props.store.goLogin(),
            }),
          ),
      }),
    ),
  );
}
