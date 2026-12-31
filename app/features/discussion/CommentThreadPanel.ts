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
import type { CommentItemProjection } from '../../contracts/discussion';
import type { DiscussionStore } from '../../stores/discussion';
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
import { CommentRow, estimateCommentRowHeight, quoteForComment } from './CommentRow';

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
}

const HEADER_HEIGHT = 56;
const COMPOSER_BAR_HEIGHT = 60;

export function CommentThreadPanel(scope: Scope, props: CommentThreadPanelProps): LimChild {
  const t = taffy();

  const data = props.store.data;
  const thread = computed(() => data()?.thread ?? null);
  const authenticated = computed(() => data()?.authenticated === true);
  const showBadges = computed(() => data()?.showCommentBadges === true);
  const pending = computed(() => data()?.pending === true);

  const horizontalPad = computed(() =>
    props.width() <= NARROW_BREAKPOINT ? SPACING.lg : SPACING.xxl,
  );
  const innerWidth = computed(() => Math.max(180, props.width() - horizontalPad() * 2));

  const replyItems = computed<readonly CommentItemProjection[]>(() => {
    const cur = thread();
    if (cur === null) return [];
    return cur.items.filter((item) => item.rpid !== cur.rootRpid);
  });

  const baseTargetKey = computed(() => {
    const key = data()?.targetKey ?? '';
    return key.length > 0 ? key : 'discussion';
  });

  const threadDraftKey = computed(() => {
    const rootRpid = thread()?.rootRpid ?? '';
    return `${baseTargetKey()}:thread:${rootRpid}`;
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
    const key =
      parentItem !== null
        ? `${untrack(baseTargetKey)}:thread:${rootRpid}:${parentRpid}`
        : untrack(threadDraftKey);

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

  const listViewportHeight = computed(() => {
    const explicit = props.height?.();
    const f = data()?.frame;
    const base =
      explicit !== undefined && explicit > 0
        ? explicit
        : f !== undefined && f.height > 0
          ? f.height
          : 560;
    return Math.max(120, base - HEADER_HEIGHT - COMPOSER_BAR_HEIGHT);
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

  return Column(
    scope,
    {
      width: '100%',
      visual: () => ({
        hit: HitMode.PassThroughSelf,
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
          Divider(rowScope, { palette: props.palette, inset: fixed(52) }),
        ),
    }),
    // Bottom reply trigger bar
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
            gap: SPACING.sm,
            padding: () => ({ left: horizontalPad(), right: horizontalPad() }),
          },
          LimNode(
            {
              style: fixed<TaffyStyle>({
                display: t.Display.Flex,
                flexDirection: t.FlexDirection.Row,
                alignItems: t.AlignItems.Center,
                flexGrow: 1,
                flexShrink: 1,
                minSize: {
                  width: t.Dimension.length(0),
                  height: t.Dimension.length(HIT_TARGET_MIN),
                },
                gap: { width: t.LengthPercentage.length(8) },
                padding: {
                  left: t.LengthPercentage.length(14),
                  right: t.LengthPercentage.length(14),
                },
              }),
              visual: () => {
                const p = props.palette();
                const bg = triggerInteractive.hovered() && !props.reduced() ? p.hover : p.soft;
                return {
                  shape: { kind: 'SelfRRect', radius: RADIUS.pill },
                  hit: HitMode.Auto,
                  underlay: [{ op: 'shape', paint: { color: color4f(bg), antiAlias: true } }],
                  ...(triggerInteractive.pressed() ? { layer: { opacity: 0.78 } } : {}),
                };
              },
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
              style: fixed({ flexShrink: 1, minSize: { width: t.Dimension.length(0) } }),
            }),
          ),
          IconActionButton(authScope, {
            icon: fixed('smile'),
            size: fixed(HIT_TARGET_MIN),
            visualSize: fixed(38),
            iconSize: fixed(20),
            label: fixed('打开表情发表回复'),
            palette: props.palette,
            reduced: props.reduced,
            interactions: props.interactions,
            onClick: () => openThreadComposer(null, true),
          }),
        ),
    }),
  );
}
