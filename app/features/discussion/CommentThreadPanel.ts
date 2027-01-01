/**
 * Shared nested reply thread panel (`CommentThreadPanel`) used by `Comments`, `Dynamic`, and `Article`.
 */

import { HitMode, taffy, type TaffyStyle } from '@lim/ui-core';
import {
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
  Icon,
  IconActionButton,
  Row,
  Spinner,
  Text,
  VirtualList,
} from '../../components';
import type { CommentItemProjection, CommentThreadProjection } from '../../contracts/discussion';
import { canonicalCommentDraftKey, type DiscussionStore } from '../../stores/discussion';
import type { TsOverlayStore } from '../../stores/overlay';
import {
  HIT_TARGET_MIN,
  NARROW_BREAKPOINT,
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

export interface CommentThreadPanelProps {
  readonly store: DiscussionStore;
  readonly overlay: TsOverlayStore;
  readonly width: Accessor<number>;
  readonly coarse: Accessor<boolean>;
  readonly palette: Accessor<ThemePalette>;
  readonly reduced: Accessor<boolean>;
  readonly interactions: InteractionRegistry;
  readonly primary?: boolean | undefined;
  readonly height?: Accessor<number> | undefined;
  readonly paddingX?: Accessor<number> | undefined;
  readonly safeBottom?: Accessor<number> | undefined;
}

const HEADER_HEIGHT = 52;
const COMPOSER_BAR_HEIGHT = 56;
const COMPOSER_PILL_HEIGHT = 42;
const COMPOSER_PILL_LIGHT_HEX = '#f4f4f1';
const COMPOSER_PILL_DARK_HEX = '#292a2e';

export function CommentThreadPanel(scope: Scope, props: CommentThreadPanelProps): LimChild {
  const t = taffy();

  const data = props.store.data;
  let lastThreadSnapshot: CommentThreadProjection | null = null;
  const thread = computed<CommentThreadProjection | null>(() => {
    const cur = data()?.thread ?? null;
    if (cur !== null) {
      lastThreadSnapshot = cur;
    }
    return cur ?? lastThreadSnapshot;
  });
  const authenticated = computed(() => data()?.authenticated === true);
  const showBadges = computed(() => data()?.showCommentBadges === true);
  const pending = computed(() => data()?.pending === true);

  const horizontalPad = computed(() => {
    if (props.paddingX !== undefined) return props.paddingX();
    return props.width() <= NARROW_BREAKPOINT ? SPACING.lg : SPACING.xxl;
  });
  const innerWidth = computed(() => Math.max(180, props.width() - horizontalPad() * 2));

  const replyItems = computed<readonly CommentItemProjection[]>(() => {
    const cur = thread();
    if (cur === null) return [];
    return cur.items.filter((item) => item.rpid !== cur.rootRpid);
  });

  const baseTargetKey = computed(() => canonicalCommentDraftKey(data()?.targetKey ?? ''));

  const threadDraftKey = computed(() => {
    const rootRpid = thread()?.rootRpid ?? '';
    return canonicalCommentDraftKey(baseTargetKey(), rootRpid, rootRpid);
  });

  const openThreadComposer = (
    parentItem: CommentItemProjection | null,
    initialGrid = false,
  ): void => {
    if (!untrack(authenticated)) {
      props.store.goLogin();
      return;
    }
    const curThread = untrack(thread);
    if (curThread === null) return;
    const rootRpid = curThread.rootRpid;
    const parentRpid = parentItem !== null ? parentItem.rpid : rootRpid;
    const replyToName = parentItem?.memberName ?? curThread.root?.memberName;
    const quote =
      parentItem !== null
        ? quoteForComment(parentItem)
        : curThread.root !== null
          ? quoteForComment(curThread.root)
          : undefined;
    const key = canonicalCommentDraftKey(untrack(baseTargetKey), rootRpid, parentRpid);

    openCommentComposer({
      overlay: props.overlay,
      store: props.store,
      target: {
        targetKey: key,
        rootRpid,
        parentRpid,
        replyToName,
        quote,
        initialGrid,
      },
      palette: props.palette,
      reduced: props.reduced,
      coarse: props.coarse,
      interactions: props.interactions,
    });
  };

  const safeBottomPx = computed(() => Math.max(0, props.safeBottom?.() ?? 0));

  const listViewportHeight = computed(() => {
    const explicit = props.height?.();
    const f = data()?.frame;
    const base =
      explicit !== undefined && explicit > 0
        ? explicit
        : f !== undefined && f.height > 0
          ? f.height
          : 560;
    return Math.max(120, base - HEADER_HEIGHT - COMPOSER_BAR_HEIGHT - 2 - safeBottomPx());
  });

  const draftPreview = computed(() => props.store.getDraft(threadDraftKey()).trim());

  const triggerInteractive = useInteractive(scope, props.interactions, {
    onClick: () => openThreadComposer(null, false),
    trackPress: true,
    trackHover: true,
    a11y: () => ({
      role: A11yRole.Button,
      label: draftPreview().length > 0 ? `继续编辑回复草稿 ${draftPreview()}` : '回复楼主',
    }),
  });

  const emojiInteractive = useInteractive(scope, props.interactions, {
    onClick: () => openThreadComposer(null, true),
    trackPress: true,
    trackHover: true,
    a11y: {
      role: A11yRole.Button,
      label: '打开表情发表回复',
    },
  });

  return Column(
    scope,
    {
      width: '100%',
      ...(props.height !== undefined ? { height: props.height } : {}),
      visual: () => ({
        hit: HitMode.SelfOnly,
        underlay: [
          { op: 'shape', paint: { color: color4f(props.palette().surface), antiAlias: true } },
        ],
      }),
    },
    // Top thread header with >= 44dp back button
    Row(
      scope,
      {
        width: '100%',
        height: HEADER_HEIGHT,
        shrink: 0,
        align: 'center',
        gap: SPACING.xs,
        padding: () => ({ left: Math.max(4, horizontalPad() - 10), right: horizontalPad() }),
        visual: fixed({ hit: HitMode.PassThroughSelf }),
      },
      IconActionButton(scope, {
        icon: fixed('back'),
        size: fixed(HIT_TARGET_MIN),
        visualSize: fixed(36),
        iconSize: fixed(20),
        label: fixed('返回评论列表'),
        palette: props.palette,
        reduced: props.reduced,
        interactions: props.interactions,
        onClick: () => props.store.closeThread(),
      }),
      Text(scope, {
        text: () => {
          const total = thread()?.total ?? 0;
          return total > 0 ? `${formatCount(total)} 条回复` : '回复详情';
        },
        fontSize: fixed(TYPOGRAPHY.body),
        fontWeight: fixed(700),
        maxLines: fixed(1),
        color: () => color4f(props.palette().ink),
      }),
    ),
    Divider(scope, { palette: props.palette }),
    // Scrollable thread list
    VirtualList(scope, {
      primary: props.primary ?? true,
      items: replyItems,
      keyOf: (item) => item.rpid,
      itemHeightOf: (item) => estimateCommentRowHeight(item, untrack(innerWidth), true),
      viewportHeight: listViewportHeight,
      style: fixed({ flexGrow: 1, flexShrink: 1, minSize: { height: t.Dimension.length(0) } }),
      overscan: 5,
      padding: () => ({ left: horizontalPad(), right: horizontalPad() }),
      onEndReached: () => props.store.loadThreadMore(),
      header: (_hdrScope) =>
        Show({
          when: () => thread()?.root ?? null,
          children: (rootScope, rootItem) =>
            Column(
              rootScope,
              {
                width: '100%',
                visual: fixed({ hit: HitMode.PassThroughSelf }),
              },
              CommentRow(rootScope, {
                item: rootItem,
                width: innerWidth,
                showBadges,
                pending,
                isThreadReply: true,
                palette: props.palette,
                reduced: props.reduced,
                interactions: props.interactions,
                onOpenAuthor: (mid) => props.store.openAuthor(mid),
                onToggleLike: (rpid, nextLiked) => props.store.toggleLike(rpid, nextLiked),
                onReply: (item) => openThreadComposer(item, false),
                onOpenMenu: (item, anchor) => props.store.openCommentMenu(item, anchor),
                onOpenPicture: (rpid, idx) => props.store.openPicture(rpid, idx),
                onOpenRichLink: (rpid, urlIdx) => props.store.openRichLink(rpid, urlIdx),
                onOpenVideoLink: (vid) => props.store.openVideoLink(vid),
              }),
              Divider(rootScope, { palette: props.palette, thickness: 4 }),
              Row(
                rootScope,
                {
                  width: '100%',
                  padding: { top: SPACING.md, bottom: SPACING.xs },
                  visual: fixed({ hit: HitMode.PassThroughSelf }),
                },
                Text(rootScope, {
                  text: () => {
                    const total = thread()?.total ?? replyItems().length;
                    return `全部回复 (${formatCount(total)})`;
                  },
                  fontSize: fixed(TYPOGRAPHY.caption),
                  fontWeight: fixed(600),
                  color: () => color4f(props.palette().secondary),
                }),
              ),
            ),
        }),
      footer: (ftrScope) =>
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
            when: () => {
              const cur = thread();
              return cur !== null && !cur.loading && cur.error !== null ? cur.error : null;
            },
            fallback: (_restScope) =>
              Show({
                when: () => {
                  const cur = thread();
                  return cur !== null && (cur.loading || cur.hasMore);
                },
                fallback: (endScope) =>
                  Text(endScope, {
                    text: () => (replyItems().length === 0 ? '暂无回复' : '没有更多回复了'),
                    fontSize: fixed(TYPOGRAPHY.micro),
                    color: () => color4f(props.palette().tertiary),
                  }),
                children: (spinScope) =>
                  Row(
                    spinScope,
                    { align: 'center', justify: 'center', gap: SPACING.sm },
                    Spinner(spinScope, {
                      size: fixed(18),
                      palette: props.palette,
                      reduced: props.reduced,
                    }),
                    Text(spinScope, {
                      text: fixed('正在加载回复…'),
                      fontSize: fixed(TYPOGRAPHY.caption),
                      color: () => color4f(props.palette().muted),
                    }),
                  ),
              }),
            children: (errScope, errText) =>
              Row(
                errScope,
                {
                  width: '100%',
                  align: 'center',
                  justify: 'between',
                  gap: SPACING.sm,
                },
                Text(errScope, {
                  text: errText,
                  fontSize: fixed(TYPOGRAPHY.caption),
                  color: () => color4f(props.palette().danger),
                  style: fixed({ flexShrink: 1, minSize: { width: t.Dimension.length(0) } }),
                }),
                Button(errScope, {
                  variant: 'secondary',
                  label: fixed('重试'),
                  minHitHeight: HIT_TARGET_MIN,
                  palette: props.palette,
                  reduced: props.reduced,
                  interactions: props.interactions,
                  onClick: () => props.store.retryThread(),
                }),
              ),
          }),
        ),
      renderItem: (rowScope, itemAcc) =>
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
            isThreadReply: true,
            highlighted: () => {
              const hi = thread()?.highlightRpid ?? '';
              return hi.length > 0 && itemAcc().rpid === hi;
            },
            palette: props.palette,
            reduced: props.reduced,
            interactions: props.interactions,
            onOpenAuthor: (mid) => props.store.openAuthor(mid),
            onToggleLike: (rpid, nextLiked) => props.store.toggleLike(rpid, nextLiked),
            onReply: (item) => openThreadComposer(item, false),
            onOpenMenu: (item, anchor) => props.store.openCommentMenu(item, anchor),
            onOpenPicture: (rpid, idx) => props.store.openPicture(rpid, idx),
            onOpenRichLink: (rpid, urlIdx) => props.store.openRichLink(rpid, urlIdx),
            onOpenVideoLink: (vid) => props.store.openVideoLink(vid),
          }),
          Divider(rowScope, { palette: props.palette, inset: fixed(COMMENT_AVATAR_COL_WIDTH) }),
        ),
    }),
    // Bottom reply trigger bar (independent Flex sibling outside ScrollView)
    Column(
      scope,
      {
        width: '100%',
        shrink: 0,
        ...(props.safeBottom !== undefined ? { padding: () => ({ bottom: safeBottomPx() }) } : {}),
        visual: () => ({
          hit: HitMode.SelfOnly,
          underlay: [
            { op: 'shape', paint: { color: color4f(props.palette().surface), antiAlias: true } },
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
              padding: () => ({ left: horizontalPad(), right: horizontalPad() }),
            },
            Text(guestScope, {
              text: fixed('登录后即可发表回复'),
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
              padding: () => ({ left: horizontalPad(), right: horizontalPad() }),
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
                    !props.reduced() &&
                    (triggerInteractive.hovered() || emojiInteractive.hovered());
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
                    if (d.length > 0) return `草稿 · ${d.replace(/[\r\n]+/g, ' ')}`;
                    const rootName = thread()?.root?.memberName ?? '';
                    return rootName.length > 0 ? `回复 @${rootName}…` : '回复楼主…';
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
    ),
  );
}
