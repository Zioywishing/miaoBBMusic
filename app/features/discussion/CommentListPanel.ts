/**
 * Shared comment list panel (`CommentListPanel`) used by `Comments`, `Dynamic`, and `Article`.
 */

import { HitMode, taffy, type TaffyStyle, type VisualSpec } from '@lim/ui-core';
import {
  For,
  LimNode,
  Show,
  computed,
  fixed,
  untrack,
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import { A11yRole, useInteractive, type InteractionRegistry } from '@lim/signals-widgets';
import {
  Button,
  Column,
  Divider,
  EmptyState,
  Icon,
  Row,
  SegmentedControl,
  Skeleton,
  Spinner,
  Text,
  VirtualList,
  type TabItem,
  type VirtualListController,
} from '../../components';
import type { VirtualListExternalScroll } from '../../components/VirtualList';
import type {
  CommentItemProjection,
  CommentSort,
  DiscussionProjection,
} from '../../contracts/discussion';
import { canonicalCommentDraftKey, type DiscussionStore } from '../../stores/discussion';
import type { TsOverlayStore } from '../../stores/overlay';
import {
  HIT_TARGET_MIN,
  RADIUS,
  SPACING,
  TYPOGRAPHY,
  color4f,
  type ThemePalette,
} from '../../theme/tokens';
import { formatCount } from '../../utils/format';
import { openCommentComposer } from './CommentComposer';
import {
  COMMENT_AVATAR_COL_WIDTH,
  CommentRow,
  estimateCommentRowHeight,
  quoteForComment,
} from './CommentRow';

export interface CommentListPanelProps {
  readonly store: DiscussionStore;
  readonly overlay: TsOverlayStore;
  readonly width: Accessor<number>;
  readonly narrow: Accessor<boolean>;
  readonly coarse: Accessor<boolean>;
  readonly palette: Accessor<ThemePalette>;
  readonly reduced: Accessor<boolean>;
  readonly interactions: InteractionRegistry;
  readonly embedded?: boolean | undefined;
  readonly externalScroll?: VirtualListExternalScroll | undefined;
  readonly primary?: boolean | undefined;
  readonly height?: Accessor<number> | undefined;
  readonly paddingX?: Accessor<number> | undefined;
  readonly hideHeader?: boolean | undefined;
  readonly showComposerBar?: boolean | undefined;
  readonly pageHeader?: ((scope: Scope) => LimChild) | undefined;
  readonly onListController?: ((ctrl: VirtualListController) => void) | undefined;
  readonly onScrollOffsetChange?: ((offsetY: number) => void) | undefined;
}

export interface CommentComposerTriggerBarProps {
  readonly store: DiscussionStore;
  readonly overlay: TsOverlayStore;
  readonly horizontalPad: Accessor<number>;
  readonly safeBottom?: Accessor<number> | undefined;
  readonly coarse: Accessor<boolean>;
  readonly palette: Accessor<ThemePalette>;
  readonly reduced: Accessor<boolean>;
  readonly interactions: InteractionRegistry;
}

const EMPTY_COMMENTS: readonly CommentItemProjection[] = Object.freeze([]);
const HEADER_HEIGHT = 48;
export const COMMENT_COMPOSER_BAR_HEIGHT = 56;
const COMPOSER_BAR_HEIGHT = COMMENT_COMPOSER_BAR_HEIGHT;
const COMPOSER_PILL_HEIGHT = 42;
const COMPOSER_PILL_LIGHT_HEX = '#f4f4f1';
const COMPOSER_PILL_DARK_HEX = '#292a2e';
const SORT_ITEMS: readonly TabItem<CommentSort>[] = Object.freeze([
  { id: 'hot', label: '最热' },
  { id: 'time', label: '最新' },
]);

export function isDiscussionClosed(data: DiscussionProjection | null): boolean {
  if (data === null) return false;
  if (data.closed) return true;
  const err = data.commentsError ?? '';
  return err.includes('关闭评论区') || err.includes('评论区已不存在');
}

/**
 * Comment list row height estimate (`CommentListPanel`).
 * Omits the phantom 1-line text height (22dp / 30dp) for pure-image comments whose
 * trimmed message body is empty (`message.trim().length === 0`).
 */
export function estimateCommentListItemHeight(item: CommentItemProjection, width: number): number {
  if (item.message.trim().length === 0) {
    const lineH = item.emotes.some((e) => e.size > 1 && !e.isText) ? 30 : 22;
    const base =
      item.message.length === 0
        ? estimateCommentRowHeight(item, width)
        : estimateCommentRowHeight({ ...item, message: '' }, width);
    return Math.max(0, base - lineH);
  }
  return estimateCommentRowHeight(item, width);
}

/**
 * Reusable bottom comment composer trigger bar (`CommentComposerTriggerBar`).
 * Mounted outside `ScrollView` as a dedicated Flex sibling (`flexShrink: 0`) in single-scroll pages
 * such as `VideoDetail` so it stays anchored to the bottom edge without floating or clipping.
 */
export function CommentComposerTriggerBar(
  scope: Scope,
  props: CommentComposerTriggerBarProps,
): LimChild {
  const t = taffy();
  const data = props.store.data;
  const authenticated = computed(() => data()?.authenticated === true);
  const mainDraftKey = computed(() => canonicalCommentDraftKey(data()?.targetKey ?? ''));
  const draftPreview = computed(() => props.store.getDraft(mainDraftKey()).trim());

  const openMainComposer = (initialGrid: boolean): void => {
    if (!untrack(authenticated)) {
      props.store.goLogin();
      return;
    }
    openCommentComposer({
      overlay: props.overlay,
      store: props.store,
      target: {
        targetKey: untrack(mainDraftKey),
        initialGrid,
      },
      palette: props.palette,
      reduced: props.reduced,
      coarse: props.coarse,
      interactions: props.interactions,
    });
  };

  const triggerInteractive = useInteractive(scope, props.interactions, {
    onClick: () => openMainComposer(false),
    trackPress: true,
    trackHover: true,
    a11y: () => ({
      role: A11yRole.Button,
      label: draftPreview().length > 0 ? `继续编辑草稿 ${draftPreview()}` : '发表评论',
    }),
  });

  const emojiInteractive = useInteractive(scope, props.interactions, {
    onClick: () => openMainComposer(true),
    trackPress: true,
    trackHover: true,
    a11y: {
      role: A11yRole.Button,
      label: '打开表情发表评论',
    },
  });

  return Column(
    scope,
    {
      width: '100%',
      shrink: 0,
      ...(props.safeBottom !== undefined
        ? { padding: () => ({ bottom: Math.max(0, props.safeBottom!()) }) }
        : {}),
      visual: () => ({
        hit: HitMode.SelfOnly,
        underlay: [
          {
            op: 'shape',
            paint: { color: color4f(props.palette().surface), antiAlias: true },
          },
        ],
      }),
    },
    Divider(scope, { palette: props.palette }),
    Show({
      when: authenticated,
      fallback: (guestScope) =>
        Row(
          guestScope,
          {
            width: '100%',
            height: COMPOSER_BAR_HEIGHT,
            align: 'center',
            justify: 'between',
            padding: () => ({ left: props.horizontalPad(), right: props.horizontalPad() }),
          },
          Text(guestScope, {
            text: fixed('登录后即可发表评论'),
            fontSize: fixed(TYPOGRAPHY.label),
            color: () => color4f(props.palette().muted),
          }),
          Button(guestScope, {
            variant: 'primary',
            label: fixed('去登录'),
            minHitHeight: HIT_TARGET_MIN,
            palette: props.palette,
            reduced: props.reduced,
            interactions: props.interactions,
            onClick: () => props.store.goLogin(),
          }),
        ),
      children: (authScope) =>
        Row(
          authScope,
          {
            width: '100%',
            height: COMPOSER_BAR_HEIGHT,
            align: 'center',
            padding: () => ({ left: props.horizontalPad(), right: props.horizontalPad() }),
          },
          // 0.4.0 @ 6d8dfca:src/watch/comments.rs:88-122: single 42dp rounded pill with edit + hint + inner right smile button
          LimNode(
            {
              style: fixed<TaffyStyle>({
                display: t.Display.Flex,
                flexDirection: t.FlexDirection.Row,
                alignItems: t.AlignItems.Center,
                flexGrow: 1,
                flexShrink: 1,
                size: {
                  width: t.Dimension.percent(1),
                  height: t.Dimension.length(COMPOSER_PILL_HEIGHT),
                },
                minSize: {
                  width: t.Dimension.length(0),
                  height: t.Dimension.length(COMPOSER_PILL_HEIGHT),
                },
              }),
              visual: () => {
                const p = props.palette();
                const baseFill = p.dark ? COMPOSER_PILL_DARK_HEX : COMPOSER_PILL_LIGHT_HEX;
                const hovered =
                  !props.reduced() && (triggerInteractive.hovered() || emojiInteractive.hovered());
                const bg = hovered ? p.hover : baseFill;
                return {
                  shape: { kind: 'SelfRRect', radius: RADIUS.pill },
                  hit: HitMode.PassThroughSelf,
                  underlay: [{ op: 'shape', paint: { color: color4f(bg), antiAlias: true } }],
                };
              },
            },
            LimNode(
              {
                style: fixed<TaffyStyle>({
                  display: t.Display.Flex,
                  flexDirection: t.FlexDirection.Row,
                  alignItems: t.AlignItems.Center,
                  flexGrow: 1,
                  flexShrink: 1,
                  size: {
                    width: t.Dimension.auto(),
                    height: t.Dimension.length(COMPOSER_PILL_HEIGHT),
                  },
                  minSize: {
                    width: t.Dimension.length(0),
                    height: t.Dimension.length(COMPOSER_PILL_HEIGHT),
                  },
                  gap: { width: t.LengthPercentage.length(8) },
                  padding: {
                    left: t.LengthPercentage.length(14),
                    right: t.LengthPercentage.length(8),
                  },
                }),
                visual: () => ({
                  hit: HitMode.Auto,
                  ...(triggerInteractive.pressed() ? { layer: { opacity: 0.78 } } : {}),
                }),
                attach: triggerInteractive.attach,
              },
              Icon(authScope, {
                name: fixed('edit'),
                size: fixed(16),
                color: () => color4f(props.palette().muted),
              }),
              Text(authScope, {
                text: () => {
                  const d = draftPreview();
                  return d.length > 0 ? `草稿 · ${d.replace(/[\r\n]+/g, ' ')}` : '说点什么…';
                },
                fontSize: fixed(TYPOGRAPHY.label),
                maxLines: fixed(1),
                color: () =>
                  color4f(
                    draftPreview().length > 0 ? props.palette().secondary : props.palette().muted,
                  ),
                style: fixed({
                  flexGrow: 1,
                  flexShrink: 1,
                  minSize: { width: t.Dimension.length(0) },
                }),
              }),
            ),
            LimNode(
              {
                style: fixed<TaffyStyle>({
                  display: t.Display.Flex,
                  alignItems: t.AlignItems.Center,
                  justifyContent: t.JustifyContent.Center,
                  flexShrink: 0,
                  size: {
                    width: t.Dimension.length(HIT_TARGET_MIN),
                    height: t.Dimension.length(COMPOSER_PILL_HEIGHT),
                  },
                }),
                visual: () => ({
                  hit: HitMode.Auto,
                  ...(emojiInteractive.pressed() ? { layer: { opacity: 0.72 } } : {}),
                }),
                attach: emojiInteractive.attach,
              },
              Icon(authScope, {
                name: fixed('smile'),
                size: fixed(22),
                color: () => color4f(props.palette().secondary),
              }),
            ),
          ),
        ),
    }),
  );
}

function CommentSkeletonList(
  scope: Scope,
  palette: Accessor<ThemePalette>,
  count: number,
): LimChild {
  const rows = Array.from({ length: count }, (_, i) => i);
  return Column(
    scope,
    {
      width: '100%',
      gap: 16,
      padding: { top: 12, bottom: 12 },
      visual: fixed({ hit: HitMode.IgnoreSubtree }),
    },
    ...rows.map(() =>
      Row(
        scope,
        {
          width: '100%',
          align: 'start',
          gap: 12,
          visual: fixed({ hit: HitMode.IgnoreSubtree }),
        },
        Skeleton(scope, {
          width: fixed(34),
          height: fixed(34),
          radius: fixed(17),
          color: () => color4f(palette().soft),
        }),
        Column(
          scope,
          {
            grow: 1,
            shrink: 1,
            gap: 8,
            visual: fixed({ hit: HitMode.IgnoreSubtree }),
          },
          Skeleton(scope, {
            width: fixed(108),
            height: fixed(12),
            radius: fixed(6),
            color: () => color4f(palette().soft),
          }),
          Skeleton(scope, {
            width: fixed('100%'),
            height: fixed(14),
            radius: fixed(6),
            color: () => color4f(palette().soft),
          }),
          Skeleton(scope, {
            width: fixed(180),
            height: fixed(14),
            radius: fixed(6),
            color: () => color4f(palette().soft),
          }),
        ),
      ),
    ),
  );
}

export function CommentListPanel(scope: Scope, props: CommentListPanelProps): LimChild {
  const t = taffy();
  const embedded = props.embedded === true;
  const hideHeader = props.hideHeader === true;

  const data = props.store.data;
  const closed = computed(() => isDiscussionClosed(data()));
  const authenticated = computed(() => data()?.authenticated === true);
  const showBadges = computed(() => data()?.showCommentBadges === true);
  const pending = computed(() => data()?.pending === true);
  const loading = computed(() => data()?.loading === true);
  const appending = computed(() => data()?.appending === true);
  const hasMore = computed(() => data()?.hasMore === true);
  const activeSort = computed<CommentSort>(() => data()?.sort ?? 'hot');
  const totalCount = computed(() => data()?.total ?? 0);
  const focused = computed(() => data()?.focused ?? null);
  const showComposer = computed(() => props.showComposerBar !== false && !closed());

  const mainDraftKey = computed(() => canonicalCommentDraftKey(data()?.targetKey ?? ''));

  // Single horizontal padding deduction: mobile 16 dp, tablet rail (< 400 dp) 20 dp, desktop >= 400 dp 24 dp.
  const horizontalPad = computed(() => {
    if (props.paddingX !== undefined) return props.paddingX();
    if (props.narrow()) return SPACING.lg;
    return props.width() < 400 ? 20 : SPACING.xxl;
  });
  const innerWidth = computed(() => Math.max(180, props.width() - horizontalPad() * 2));

  const pinnedComment = computed<CommentItemProjection | null>(() => {
    const d = data();
    if (d === null || d.pinned === null) return null;
    if (d.focused?.root?.rpid === d.pinned.rpid) return null;
    return d.pinned;
  });

  const regularItems = computed<readonly CommentItemProjection[]>(() => {
    const d = data();
    if (d === null) return [];
    const excludeFocused = d.focused?.root?.rpid ?? '';
    const excludePinned = d.pinned?.rpid ?? '';
    return d.items.filter((item) => item.rpid !== excludeFocused && item.rpid !== excludePinned);
  });

  const openReplyComposer = (item: CommentItemProjection): void => {
    if (!untrack(authenticated)) {
      props.store.goLogin();
      return;
    }
    const base = untrack(mainDraftKey);
    openCommentComposer({
      overlay: props.overlay,
      store: props.store,
      target: {
        targetKey: canonicalCommentDraftKey(base, item.rpid, item.rpid),
        rootRpid: item.rpid,
        parentRpid: item.rpid,
        replyToName: item.memberName,
        quote: quoteForComment(item),
      },
      palette: props.palette,
      reduced: props.reduced,
      coarse: props.coarse,
      interactions: props.interactions,
    });
  };

  const renderRow = (rowScope: Scope, itemAcc: Accessor<CommentItemProjection>): LimChild =>
    Column(
      rowScope,
      {
        width: '100%',
        visual: fixed({ hit: HitMode.PassThroughSelf }),
      },
      CommentRow(rowScope, {
        item: itemAcc,
        width: innerWidth,
        showBadges,
        pending,
        palette: props.palette,
        reduced: props.reduced,
        interactions: props.interactions,
        onOpenAuthor: (mid) => props.store.openAuthor(mid),
        onToggleLike: (rpid, nextLiked) => props.store.toggleLike(rpid, nextLiked),
        onReply: openReplyComposer,
        onOpenMenu: (item, anchor) => props.store.openCommentMenu(item, anchor),
        onOpenPicture: (rpid, idx) => props.store.openPicture(rpid, idx),
        onOpenRichLink: (rpid, urlIdx) => props.store.openRichLink(rpid, urlIdx),
        onOpenVideoLink: (vid) => props.store.openVideoLink(vid),
        onOpenThread: (rootRpid) => props.store.openThread(rootRpid),
      }),
      Divider(rowScope, { palette: props.palette, inset: fixed(COMMENT_AVATAR_COL_WIDTH) }),
    );

  const renderFocusedCard = (_focusScope: Scope): LimChild =>
    Show({
      when: focused,
      children: (cardScope, focusAcc) =>
        LimNode(
          {
            style: fixed<TaffyStyle>({
              display: t.Display.Flex,
              flexDirection: t.FlexDirection.Column,
              size: { width: t.Dimension.percent(1), height: t.Dimension.auto() },
              margin: {
                top: t.LengthPercentageAuto.length(SPACING.md),
                bottom: t.LengthPercentageAuto.length(SPACING.md),
              },
            }),
            visual: (): VisualSpec => {
              const p = props.palette();
              return {
                shape: { kind: 'SelfRRect', radius: RADIUS.thumb },
                hit: HitMode.PassThroughSelf,
                underlay: [
                  { op: 'shape', paint: { color: color4f(p.surface), antiAlias: true } },
                  {
                    op: 'shape',
                    geometry: { kind: 'SelfRRect', radius: RADIUS.thumb, inset: 0.5 },
                    paint: {
                      style: 'Stroke',
                      strokeWidth: 1,
                      color: color4f(p.strong),
                      antiAlias: true,
                    },
                  },
                ],
              };
            },
          },
          LimNode(
            {
              style: fixed<TaffyStyle>({
                display: t.Display.Flex,
                flexDirection: t.FlexDirection.Row,
                alignItems: t.AlignItems.Center,
                gap: { width: t.LengthPercentage.length(6) },
                padding: {
                  top: t.LengthPercentage.length(8),
                  bottom: t.LengthPercentage.length(8),
                  left: t.LengthPercentage.length(12),
                  right: t.LengthPercentage.length(12),
                },
              }),
              visual: () => ({
                hit: HitMode.IgnoreSubtree,
                underlay: [
                  { op: 'shape', paint: { color: color4f(props.palette().soft), antiAlias: true } },
                ],
              }),
            },
            Text(cardScope, {
              text: fixed('定位评论 · 来自消息通知'),
              fontSize: fixed(TYPOGRAPHY.micro),
              fontWeight: fixed(600),
              color: () => color4f(props.palette().ink),
            }),
          ),
          Divider(cardScope, { palette: props.palette }),
          Column(
            cardScope,
            {
              width: '100%',
              padding: { left: 12, right: 12, top: 4, bottom: 8 },
              visual: fixed({ hit: HitMode.PassThroughSelf }),
            },
            Show({
              when: () => focusAcc().root,
              fallback: (_altScope) =>
                Show({
                  when: () => focusAcc().loading,
                  fallback: (_errOrBtnScope) =>
                    Show({
                      when: () => focusAcc().error,
                      fallback: (openScope) =>
                        Button(openScope, {
                          variant: 'secondary',
                          label: fixed('查看全部回复'),
                          minHitHeight: HIT_TARGET_MIN,
                          palette: props.palette,
                          reduced: props.reduced,
                          interactions: props.interactions,
                          onClick: () => {
                            const f = focusAcc();
                            props.store.openThread(
                              f.rootRpid,
                              f.targetRpid.length > 0 ? f.targetRpid : undefined,
                            );
                          },
                        }),
                      children: (errScope, errText) =>
                        Row(
                          errScope,
                          {
                            width: '100%',
                            align: 'center',
                            justify: 'between',
                            gap: SPACING.sm,
                            padding: { top: 8, bottom: 8 },
                          },
                          Text(errScope, {
                            text: errText,
                            fontSize: fixed(TYPOGRAPHY.caption),
                            color: () => color4f(props.palette().muted),
                            style: fixed({
                              flexShrink: 1,
                              minSize: { width: t.Dimension.length(0) },
                            }),
                          }),
                          Button(errScope, {
                            variant: 'secondary',
                            label: fixed('重试'),
                            minHitHeight: HIT_TARGET_MIN,
                            palette: props.palette,
                            reduced: props.reduced,
                            interactions: props.interactions,
                            onClick: () => props.store.retryFocused(),
                          }),
                        ),
                    }),
                  children: (skScope) => CommentSkeletonList(skScope, props.palette, 1),
                }),
              children: (rootScope, rootItem) =>
                CommentRow(rootScope, {
                  item: rootItem,
                  width: () => Math.max(120, innerWidth() - 24),
                  showBadges,
                  pending,
                  palette: props.palette,
                  reduced: props.reduced,
                  interactions: props.interactions,
                  onOpenAuthor: (mid) => props.store.openAuthor(mid),
                  onToggleLike: (rpid, nextLiked) => props.store.toggleLike(rpid, nextLiked),
                  onReply: openReplyComposer,
                  onOpenMenu: (item, anchor) => props.store.openCommentMenu(item, anchor),
                  onOpenPicture: (rpid, idx) => props.store.openPicture(rpid, idx),
                  onOpenRichLink: (rpid, urlIdx) => props.store.openRichLink(rpid, urlIdx),
                  onOpenVideoLink: (vid) => props.store.openVideoLink(vid),
                  onOpenThread: (rootRpid) => props.store.openThread(rootRpid),
                }),
            }),
          ),
        ),
    });

  const renderListHeaderContent = (_hdrScope: Scope): LimChild =>
    Show({
      when: () => focused() !== null || pinnedComment() !== null,
      children: (boxScope) =>
        Column(
          boxScope,
          {
            width: '100%',
            visual: fixed({ hit: HitMode.PassThroughSelf }),
          },
          renderFocusedCard(boxScope),
          Show({
            when: pinnedComment,
            children: (pinScope, pinItem) => renderRow(pinScope, pinItem),
          }),
        ),
    });

  const renderListFooterContent = (ftrScope: Scope): LimChild =>
    Column(
      ftrScope,
      {
        width: '100%',
        align: 'center',
        padding: { top: SPACING.md, bottom: SPACING.xxl },
        gap: SPACING.sm,
        visual: fixed({ hit: HitMode.PassThroughSelf }),
      },
      Show({
        when: () => data()?.commentsMoreError ?? null,
        fallback: (_restScope) =>
          Show({
            when: () => appending() || (hasMore() && loading()),
            fallback: (_endScope) =>
              Show({
                when: () => embedded && hasMore(),
                fallback: (_doneScope) =>
                  Show({
                    when: () =>
                      regularItems().length === 0 &&
                      pinnedComment() === null &&
                      focused() === null &&
                      !loading(),
                    fallback: (_tailScope) =>
                      Show({
                        when: () =>
                          !hasMore() && (regularItems().length > 0 || pinnedComment() !== null),
                        children: (txtScope) =>
                          Text(txtScope, {
                            text: fixed('没有更多评论了'),
                            fontSize: fixed(TYPOGRAPHY.micro),
                            color: () => color4f(props.palette().tertiary),
                          }),
                      }),
                    children: (emptyScope) =>
                      EmptyState(emptyScope, {
                        icon: fixed('message-circle'),
                        title: fixed('暂无评论'),
                        description: fixed('来抢个沙发吧'),
                        palette: props.palette,
                        reduced: props.reduced,
                        interactions: props.interactions,
                      }),
                  }),
                children: (moreBtnScope) =>
                  Button(moreBtnScope, {
                    variant: 'secondary',
                    label: fixed('加载更多评论'),
                    minHitHeight: HIT_TARGET_MIN,
                    palette: props.palette,
                    reduced: props.reduced,
                    interactions: props.interactions,
                    onClick: () => props.store.loadMore(),
                  }),
              }),
            children: (spinScope) =>
              Row(
                spinScope,
                {
                  align: 'center',
                  justify: 'center',
                  gap: SPACING.sm,
                },
                Spinner(spinScope, {
                  size: fixed(18),
                  palette: props.palette,
                  reduced: props.reduced,
                }),
                Text(spinScope, {
                  text: fixed('正在加载更多评论…'),
                  fontSize: fixed(TYPOGRAPHY.caption),
                  color: () => color4f(props.palette().muted),
                }),
              ),
          }),
        children: (errScope) =>
          Row(
            errScope,
            {
              width: '100%',
              align: 'center',
              justify: 'between',
              gap: SPACING.sm,
            },
            Text(errScope, {
              text: fixed('评论加载失败，请稍后重试'),
              fontSize: fixed(TYPOGRAPHY.caption),
              color: () => color4f(props.palette().danger),
              style: fixed({ flexShrink: 1, minSize: { width: t.Dimension.length(0) } }),
            }),
            Button(errScope, {
              variant: 'secondary',
              label: fixed('重试加载'),
              minHitHeight: HIT_TARGET_MIN,
              palette: props.palette,
              reduced: props.reduced,
              interactions: props.interactions,
              onClick: () => props.store.retryComments(),
            }),
          ),
      }),
    );

  const renderHeaderBar = (barScope: Scope): LimChild =>
    Column(
      barScope,
      {
        width: '100%',
        shrink: 0,
        visual: () => ({
          hit: HitMode.PassThroughSelf,
          underlay: [
            { op: 'shape', paint: { color: color4f(props.palette().surface), antiAlias: true } },
          ],
        }),
      },
      Row(
        barScope,
        {
          width: '100%',
          height: HEADER_HEIGHT,
          align: 'center',
          justify: 'between',
          padding: () => ({ left: horizontalPad(), right: horizontalPad() }),
          visual: fixed({ hit: HitMode.PassThroughSelf }),
        },
        Text(barScope, {
          text: () => (totalCount() > 0 ? `评论  ${formatCount(totalCount())}` : '评论'),
          fontSize: fixed(TYPOGRAPHY.body),
          fontWeight: fixed(700),
          maxLines: fixed(1),
          color: () => color4f(props.palette().ink),
        }),
        Show({
          when: () => !closed(),
          children: (sortScope) =>
            SegmentedControl<CommentSort>(sortScope, {
              items: () => SORT_ITEMS,
              activeId: activeSort,
              width: fixed(104),
              height: 34,
              pill: true,
              palette: props.palette,
              reduced: props.reduced,
              interactions: props.interactions,
              onSelect: (sort) => props.store.setSort(sort),
            }),
        }),
      ),
      Divider(barScope, { palette: props.palette }),
    );

  const renderBody = (_bodyScope: Scope): LimChild => {
    const standaloneHeight = computed(() => {
      const explicit = props.height?.();
      const f = data()?.frame;
      const base =
        explicit !== undefined && explicit > 0
          ? explicit
          : f !== undefined && f.height > 0
            ? f.height
            : 560;
      const footH = showComposer() ? COMPOSER_BAR_HEIGHT : 0;
      const headerH = props.pageHeader !== undefined || hideHeader ? 0 : HEADER_HEIGHT;
      return Math.max(120, base - headerH - footH);
    });

    const isInitialLoading = computed(
      () =>
        loading() && regularItems().length === 0 && pinnedComment() === null && focused() === null,
    );
    const hasInitialError = computed(() => {
      const err = data()?.commentsError ?? '';
      return err.length > 0 && regularItems().length === 0 && pinnedComment() === null;
    });
    const virtualItems = computed<readonly CommentItemProjection[]>(() =>
      closed() || isInitialLoading() || hasInitialError() ? EMPTY_COMMENTS : regularItems(),
    );

    const renderStateBlock = (_stateScope: Scope): LimChild =>
      Show({
        when: closed,
        fallback: () =>
          Show({
            when: isInitialLoading,
            fallback: () =>
              Show({
                when: hasInitialError,
                children: (errScope) =>
                  EmptyState(errScope, {
                    icon: fixed('alert-circle'),
                    title: fixed('评论加载失败'),
                    description: () => data()?.commentsError ?? '请稍后重试',
                    actionLabel: fixed('重试'),
                    onAction: () => props.store.retryComments(),
                    palette: props.palette,
                    reduced: props.reduced,
                    interactions: props.interactions,
                  }),
              }),
            children: (skScope) => CommentSkeletonList(skScope, props.palette, 4),
          }),
        children: (closedScope) =>
          Column(
            closedScope,
            {
              width: '100%',
              padding: { top: SPACING.xl, bottom: SPACING.xl },
            },
            LimNode(
              {
                style: fixed<TaffyStyle>({
                  display: t.Display.Flex,
                  flexDirection: t.FlexDirection.Column,
                  alignItems: t.AlignItems.Center,
                  justifyContent: t.JustifyContent.Center,
                  gap: { height: t.LengthPercentage.length(SPACING.sm) },
                  padding: {
                    top: t.LengthPercentage.length(SPACING.xxl),
                    bottom: t.LengthPercentage.length(SPACING.xxl),
                    left: t.LengthPercentage.length(SPACING.lg),
                    right: t.LengthPercentage.length(SPACING.lg),
                  },
                  size: { width: t.Dimension.percent(1), height: t.Dimension.auto() },
                }),
                visual: () => {
                  const p = props.palette();
                  return {
                    shape: { kind: 'SelfRRect', radius: RADIUS.thumb },
                    hit: HitMode.IgnoreSubtree,
                    underlay: [
                      { op: 'shape', paint: { color: color4f(p.soft), antiAlias: true } },
                      {
                        op: 'shape',
                        geometry: { kind: 'SelfRRect', radius: RADIUS.thumb, inset: 0.5 },
                        paint: {
                          style: 'Stroke',
                          strokeWidth: 1,
                          color: color4f(p.line),
                          antiAlias: true,
                        },
                      },
                    ],
                  };
                },
              },
              Icon(closedScope, {
                name: fixed('comment-off'),
                size: fixed(22),
                color: () => color4f(props.palette().tertiary),
              }),
              Text(closedScope, {
                text: () => data()?.commentsError || '评论区已关闭',
                fontSize: fixed(TYPOGRAPHY.label),
                color: () => color4f(props.palette().muted),
                align: fixed('center'),
              }),
            ),
          ),
      });

    if (embedded) {
      return Column(
        _bodyScope,
        {
          width: '100%',
          padding: () => ({ left: horizontalPad(), right: horizontalPad() }),
          visual: fixed({ hit: HitMode.PassThroughSelf }),
        },
        renderStateBlock(_bodyScope),
        Show({
          when: () => !closed() && !isInitialLoading() && !hasInitialError(),
          children: (listScope) =>
            Column(
              listScope,
              { width: '100%', visual: fixed({ hit: HitMode.PassThroughSelf }) },
              renderListHeaderContent(listScope),
              For({
                each: regularItems,
                key: (item) => item.rpid,
                children: (rowScope, itemAcc) => renderRow(rowScope, itemAcc),
              }),
              renderListFooterContent(listScope),
            ),
        }),
      );
    }

    const savedScrollY =
      props.externalScroll === undefined ? untrack(props.store.mainListScrollY) : 0;
    const hasPageHeader = props.pageHeader !== undefined;
    return VirtualList(_bodyScope, {
      ...(props.externalScroll !== undefined
        ? { externalScroll: props.externalScroll }
        : { primary: props.primary ?? true }),
      items: virtualItems,
      keyOf: (item) => item.rpid,
      itemHeightOf: (item) => estimateCommentListItemHeight(item, innerWidth()),
      viewportHeight: props.externalScroll?.viewportHeight ?? standaloneHeight,
      overscan: 5,
      ...(savedScrollY > 0 ? { initialOffset: savedScrollY } : {}),
      ...(hasPageHeader
        ? {}
        : { padding: () => ({ left: horizontalPad(), right: horizontalPad() }) }),
      onController: props.onListController,
      onScrollOffsetChange: (y) => {
        if (props.externalScroll === undefined) {
          props.store.setMainListScrollY(y);
        }
        props.onScrollOffsetChange?.(y);
      },
      onEndReached: () => props.store.loadMore(),
      header: (hdrScope) =>
        hasPageHeader
          ? Column(
              hdrScope,
              { width: '100%', visual: fixed({ hit: HitMode.PassThroughSelf }) },
              props.pageHeader!(hdrScope),
              ...(hideHeader ? [] : [renderHeaderBar(hdrScope)]),
              Column(
                hdrScope,
                {
                  width: '100%',
                  padding: () => ({ left: horizontalPad(), right: horizontalPad() }),
                  visual: fixed({ hit: HitMode.PassThroughSelf }),
                },
                renderStateBlock(hdrScope),
                Show({
                  when: () => !closed() && !isInitialLoading() && !hasInitialError(),
                  children: renderListHeaderContent,
                }),
              ),
            )
          : Column(
              hdrScope,
              { width: '100%', visual: fixed({ hit: HitMode.PassThroughSelf }) },
              renderStateBlock(hdrScope),
              Show({
                when: () => !closed() && !isInitialLoading() && !hasInitialError(),
                children: renderListHeaderContent,
              }),
            ),
      footer: (_ftrScope) =>
        Show({
          when: () => !closed() && !isInitialLoading() && !hasInitialError(),
          children: (innerScope) =>
            hasPageHeader
              ? Column(
                  innerScope,
                  {
                    width: '100%',
                    padding: () => ({
                      left: horizontalPad(),
                      right: horizontalPad(),
                      bottom: SPACING.lg,
                    }),
                    visual: fixed({ hit: HitMode.PassThroughSelf }),
                  },
                  renderListFooterContent(innerScope),
                )
              : renderListFooterContent(innerScope),
        }),
      renderItem: (rowScope, itemAcc) =>
        hasPageHeader
          ? Column(
              rowScope,
              {
                width: '100%',
                padding: () => ({ left: horizontalPad(), right: horizontalPad() }),
                visual: fixed({ hit: HitMode.PassThroughSelf }),
              },
              renderRow(rowScope, itemAcc),
            )
          : renderRow(rowScope, itemAcc),
    });
  };

  const renderComposerBar = (_barScope: Scope): LimChild =>
    Show({
      when: showComposer,
      children: (cScope) =>
        CommentComposerTriggerBar(cScope, {
          store: props.store,
          overlay: props.overlay,
          horizontalPad,
          coarse: props.coarse,
          palette: props.palette,
          reduced: props.reduced,
          interactions: props.interactions,
        }),
    });

  return Column(
    scope,
    {
      width: '100%',
      ...(props.externalScroll !== undefined ? { shrink: 0 } : {}),
      ...(props.pageHeader !== undefined ? { grow: 1, minHeight: 0 } : {}),
      visual: () => ({
        hit: HitMode.PassThroughSelf,
        underlay: [
          { op: 'shape', paint: { color: color4f(props.palette().surface), antiAlias: true } },
        ],
      }),
    },
    ...(props.pageHeader !== undefined || hideHeader ? [] : [renderHeaderBar(scope)]),
    renderBody(scope),
    renderComposerBar(scope),
  );
}
