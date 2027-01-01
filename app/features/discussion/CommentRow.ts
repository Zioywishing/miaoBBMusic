/**
 * Shared comment item row (`CommentRow`) used by `CommentListPanel` and `CommentThreadPanel`.
 */

import { HitMode, taffy, type TaffyStyle, type VisualSpec } from '@lim/ui-core';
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
import { A11yRole, useInteractive, type InteractionRegistry } from '@lim/signals-widgets';
import {
  Avatar,
  Badge,
  Column,
  Icon,
  IconActionButton,
  RichText,
  Row,
  Text,
  ThumbnailStrip,
  type RichLinkTarget,
} from '../../components';
import { layoutCommentThumbnails } from '../../components/ThumbnailStrip';
import type { CommentItemProjection } from '../../contracts/discussion';
import type { AnchorBoxTuple } from '../../native/uiIntents';
import { HIT_TARGET_MIN, RADIUS, TYPOGRAPHY, color4f, type ThemePalette } from '../../theme/tokens';
import { formatCount, formatRelativeTime } from '../../utils/format';

export interface CommentRowProps {
  readonly item: Accessor<CommentItemProjection>;
  readonly width: Accessor<number>;
  readonly showBadges: Accessor<boolean>;
  readonly pending: Accessor<boolean>;
  readonly isThreadReply?: boolean | undefined;
  readonly highlighted?: Accessor<boolean> | undefined;
  readonly palette: Accessor<ThemePalette>;
  readonly reduced: Accessor<boolean>;
  readonly interactions: InteractionRegistry;
  readonly onOpenAuthor: (mid: string) => void;
  readonly onToggleLike: (rpid: string, nextLiked: boolean) => void;
  readonly onReply: (item: CommentItemProjection) => void;
  readonly onOpenMenu: (item: CommentItemProjection, anchor: AnchorBoxTuple) => void;
  readonly onOpenPicture: (rpid: string, index: number) => void;
  readonly onOpenRichLink: (rpid: string, urlIndex: number) => void;
  readonly onOpenVideoLink: (videoId: string) => void;
  readonly onOpenThread?: ((rootRpid: string) => void) | undefined;
}

// Exact 0.4.0 @ 6d8dfca:src/watch.rs:4554 comment column geometry (`diameter=32, gap=12 -> 44dp`).
export const COMMENT_AVATAR_SIZE = 32;
export const COMMENT_AVATAR_GAP = 12;
export const COMMENT_AVATAR_COL_WIDTH = COMMENT_AVATAR_SIZE + COMMENT_AVATAR_GAP;
const COMMENT_AVATAR_HIT_OUTSET = Math.max(0, (HIT_TARGET_MIN - COMMENT_AVATAR_SIZE) * 0.5);
const LIGHT_LINK_HEX = '#43657d';
const DARK_LINK_HEX = '#a5c5db';
const LIGHT_HIGHLIGHT_ACCENT = '#bd335d';

function cleanLocation(raw: string): string {
  return raw.replace(/^IP属地[：:\s]*/u, '').trim();
}

export function quoteForComment(item: CommentItemProjection): string {
  const flat = item.message.replace(/[\r\n]+/g, ' ').trim();
  if (flat.length === 0 && item.pictures.length > 0) {
    return '[图片]';
  }
  return flat;
}

export function estimateCommentRowHeight(
  item: CommentItemProjection,
  width: number,
  isThreadReply = false,
): number {
  const bodyW = Math.max(120, width - COMMENT_AVATAR_COL_WIDTH);
  const charsPerLine = Math.max(12, Math.floor(bodyW / 14.5));
  const raw = item.message;
  const paragraphs = raw.length > 0 ? raw.split(/\r?\n/u) : [''];
  let msgLines = 0;
  for (let i = 0; i < paragraphs.length; i++) {
    const segLen = paragraphs[i]!.length;
    msgLines += Math.max(1, Math.ceil(Math.max(1, segLen) / charsPerLine));
  }
  const hasLargeEmote = item.emotes.some((e) => e.size > 1 && !e.isText);
  const lineH = hasLargeEmote ? 30 : 22;
  // Padding (16) + author header (24) + message body + vertical gaps (12) + footer (44) + divider (2)
  let h = 98 + Math.max(1, msgLines) * lineH;
  if (item.pictures.length > 0) {
    const thumbLayout = layoutCommentThumbnails(item.pictures, bodyW);
    if (thumbLayout.height > 0) {
      h += 8 + thumbLayout.height;
    }
  }
  if (item.upLiked) h += 28;
  if (!isThreadReply && (item.replyCount > 0 || item.repliesPreview.length > 0)) {
    const previewItems = item.repliesPreview.slice(0, 2);
    const previewW = Math.max(100, bodyW - 12);
    const previewCharsPerLine = Math.max(10, Math.floor(previewW / 13.5));
    let previewH = 6;
    for (let i = 0; i < previewItems.length; i++) {
      const r = previewItems[i]!;
      const body = r.message.replace(/[\r\n]+/g, ' ').trim() || (r.hasPictures ? '[图片]' : '');
      const textLen = r.memberName.length + 2 + body.length;
      const lines = Math.min(2, Math.max(1, Math.ceil(textLen / previewCharsPerLine)));
      previewH += lines * 20 + 4;
    }
    const totalReplies = Math.max(item.replyCount, item.repliesPreview.length);
    if (totalReplies > previewItems.length) {
      previewH += 26;
    }
    h += Math.max(HIT_TARGET_MIN, previewH) + 4;
  }
  return h;
}

/**
 * Exact `0.4.0 @ 6d8dfca:src/watch.rs:4589-4625` inline author tag badge (`UP`, plain-text `置顶`, `LV{n}`).
 */
function CommentTagBadge(
  scope: Scope,
  props: {
    readonly text: Accessor<string>;
    readonly kind: 'up' | 'pin' | 'level';
    readonly palette: Accessor<ThemePalette>;
  },
): LimChild {
  const t = taffy();
  const isLevel = props.kind === 'level';
  const isPin = props.kind === 'pin';
  const padX = isLevel ? 5 : isPin ? 7 : 6;
  const height = isPin ? 19 : 17;

  return LimNode(
    {
      style: fixed<TaffyStyle>({
        display: t.Display.Flex,
        flexDirection: t.FlexDirection.Row,
        alignItems: t.AlignItems.Center,
        justifyContent: t.JustifyContent.Center,
        flexShrink: 0,
        size: { width: t.Dimension.auto(), height: t.Dimension.length(height) },
        padding: {
          left: t.LengthPercentage.length(padX),
          right: t.LengthPercentage.length(padX),
        },
      }),
      visual: (): VisualSpec => {
        const p = props.palette();
        return {
          shape: { kind: 'SelfRRect', radius: 6 },
          hit: HitMode.IgnoreSubtree,
          underlay: [
            { op: 'shape', paint: { color: color4f(p.soft), antiAlias: true } },
            ...(isPin
              ? [
                  {
                    op: 'shape' as const,
                    geometry: { kind: 'SelfRRect' as const, radius: 6, inset: 0.5 },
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
        };
      },
    },
    Text(scope, {
      text: props.text,
      fontSize: fixed(11),
      fontWeight: fixed(isLevel ? 400 : 600),
      lineHeight: fixed(height),
      maxLines: fixed(1),
      color: () => color4f(isLevel ? props.palette().muted : props.palette().secondary),
    }),
  );
}

export function CommentRow(scope: Scope, props: CommentRowProps): LimChild {
  const t = taffy();
  const isThreadReply = props.isThreadReply === true;

  const isHighlighted = computed<boolean>(() => props.highlighted?.() === true);
  const linkColor = computed(() => color4f(props.palette().dark ? DARK_LINK_HEX : LIGHT_LINK_HEX));
  const bodyWidth = computed(() =>
    Math.max(120, props.width() - (isHighlighted() ? 18 : 0) - COMMENT_AVATAR_COL_WIDTH),
  );

  const handleLinkClick = (target: RichLinkTarget): void => {
    const cur = props.item();
    if (target.kind === 'mention') {
      props.onOpenAuthor(target.mid);
    } else if (target.kind === 'video') {
      props.onOpenVideoLink(target.videoId);
    } else {
      props.onOpenRichLink(cur.rpid, target.urlIndex);
    }
  };

  const authorInteractive = useInteractive(scope, props.interactions, {
    onClick: () => props.onOpenAuthor(props.item().memberMid),
    trackPress: true,
    trackHover: true,
    pressInScroll: true,
    a11y: () => ({
      role: A11yRole.Button,
      label: `查看 ${props.item().memberName || '用户'} 的主页`,
    }),
  });

  const nameInteractive = useInteractive(scope, props.interactions, {
    onClick: () => props.onOpenAuthor(props.item().memberMid),
    trackPress: true,
    trackHover: true,
    pressInScroll: true,
    a11y: () => ({
      role: A11yRole.Button,
      label: props.item().memberName || '用户',
    }),
  });

  const likeInteractive = useInteractive(scope, props.interactions, {
    onClick: () => {
      if (props.pending()) return;
      const cur = props.item();
      props.onToggleLike(cur.rpid, !cur.liked);
    },
    trackPress: true,
    trackHover: true,
    pressInScroll: true,
    a11y: () => {
      const cur = props.item();
      return {
        role: A11yRole.Button,
        label: cur.liked ? '取消点赞' : '点赞',
        toggled: cur.liked,
        disabled: props.pending(),
      };
    },
  });

  const metaStamp = computed<string>(() => {
    const cur = props.item();
    const time = formatRelativeTime(cur.ctime);
    const loc = props.showBadges() ? cleanLocation(cur.location) : '';
    if (time.length > 0 && loc.length > 0) return `${time} · ${loc}`;
    return time || loc;
  });

  const likeCountLabel = computed<string>(() => {
    const count = props.item().likeCount;
    return count > 0 ? formatCount(count) : '';
  });

  const likeFg = computed(() => {
    const p = props.palette();
    const liked = props.item().liked;
    const base = liked ? (p.dark ? p.accent : LIGHT_HIGHLIGHT_ACCENT) : p.muted;
    return color4f(base, props.pending() ? 0.55 : 1);
  });

  const showPreviewCard = computed<boolean>(() => {
    if (isThreadReply) return false;
    const cur = props.item();
    return cur.replyCount > 0 || cur.repliesPreview.length > 0;
  });

  const visiblePreviews = computed(() => props.item().repliesPreview.slice(0, 2));
  const totalReplies = computed(() => {
    const cur = props.item();
    return Math.max(cur.replyCount, cur.repliesPreview.length);
  });

  const containerStyle = computed<TaffyStyle>(() => ({
    display: t.Display.Flex,
    flexDirection: t.FlexDirection.Row,
    alignItems: t.AlignItems.FlexStart,
    position: t.Position.Relative,
    size: { width: t.Dimension.percent(1), height: t.Dimension.auto() },
    padding: {
      top: t.LengthPercentage.length(12),
      bottom: t.LengthPercentage.length(6),
      left: t.LengthPercentage.length(isHighlighted() ? 10 : 0),
      right: t.LengthPercentage.length(isHighlighted() ? 8 : 0),
    },
    gap: {
      width: t.LengthPercentage.length(COMMENT_AVATAR_GAP),
      height: t.LengthPercentage.length(0),
    },
  }));

  const containerVisual = (): VisualSpec => {
    const p = props.palette();
    if (!isHighlighted()) {
      return { hit: HitMode.PassThroughSelf };
    }
    const accentHex = p.dark ? p.accent : LIGHT_HIGHLIGHT_ACCENT;
    return {
      shape: { kind: 'SelfRRect', radius: RADIUS.thumb },
      hit: HitMode.PassThroughSelf,
      underlay: [
        {
          op: 'shape',
          paint: { color: color4f(accentHex, p.dark ? 0.14 : 0.08), antiAlias: true },
        },
      ],
    };
  };

  return LimNode(
    {
      style: containerStyle,
      visual: containerVisual,
    },
    Show({
      when: isHighlighted,
      children: () =>
        LimNode({
          style: fixed<TaffyStyle>({
            position: t.Position.Absolute,
            inset: {
              left: t.LengthPercentageAuto.length(0),
              top: t.LengthPercentageAuto.length(12),
              bottom: t.LengthPercentageAuto.length(12),
            },
            size: { width: t.Dimension.length(3), height: t.Dimension.auto() },
          }),
          visual: () => {
            const p = props.palette();
            return {
              shape: { kind: 'SelfRRect', radius: 1.5 },
              hit: HitMode.IgnoreSubtree,
              content: [
                {
                  op: 'shape',
                  paint: {
                    color: color4f(p.dark ? p.accent : LIGHT_HIGHLIGHT_ACCENT),
                    antiAlias: true,
                  },
                },
              ],
            };
          },
        }),
    }),
    // Left clickable avatar (32 dp visual diameter centered inside 44x44 dp hit box with -6 dp margin -> 32 dp layout slot + 12 dp gap = 44 dp column)
    LimNode(
      {
        style: fixed<TaffyStyle>({
          display: t.Display.Flex,
          alignItems: t.AlignItems.Center,
          justifyContent: t.JustifyContent.Center,
          flexShrink: 0,
          size: {
            width: t.Dimension.length(HIT_TARGET_MIN),
            height: t.Dimension.length(HIT_TARGET_MIN),
          },
          minSize: {
            width: t.Dimension.length(HIT_TARGET_MIN),
            height: t.Dimension.length(HIT_TARGET_MIN),
          },
          margin: {
            top: t.LengthPercentageAuto.length(-COMMENT_AVATAR_HIT_OUTSET),
            right: t.LengthPercentageAuto.length(-COMMENT_AVATAR_HIT_OUTSET),
            bottom: t.LengthPercentageAuto.length(-COMMENT_AVATAR_HIT_OUTSET),
            left: t.LengthPercentageAuto.length(-COMMENT_AVATAR_HIT_OUTSET),
          },
        }),
        visual: () => ({
          hit: HitMode.Auto,
          ...(authorInteractive.pressed() ? { layer: { opacity: 0.72 } } : {}),
        }),
        attach: authorInteractive.attach,
      },
      Avatar(scope, {
        size: fixed(COMMENT_AVATAR_SIZE),
        variant: fixed('initial'),
        assetKey: () => props.item().memberAvatarAsset,
        name: () => props.item().memberName,
        palette: props.palette,
      }),
    ),
    // Right comment body column
    Column(
      scope,
      {
        grow: 1,
        shrink: 1,
        minWidth: 0,
        gap: 4,
        visual: fixed({ hit: HitMode.PassThroughSelf }),
      },
      // Header row: member name + UP + plain-text 置顶 + LV{n} badges (0.4.0 @ 6d8dfca:src/watch.rs:4589-4625)
      Row(
        scope,
        {
          width: '100%',
          align: 'center',
          gap: 6,
          wrap: true,
          visual: fixed({ hit: HitMode.PassThroughSelf }),
        },
        LimNode(
          {
            style: fixed<TaffyStyle>({
              display: t.Display.Flex,
              flexDirection: t.FlexDirection.Row,
              alignItems: t.AlignItems.Center,
              flexShrink: 1,
              minSize: {
                width: t.Dimension.length(0),
                height: t.Dimension.length(22),
              },
            }),
            visual: () => ({
              hit: HitMode.Auto,
              ...(nameInteractive.pressed() ? { layer: { opacity: 0.72 } } : {}),
            }),
            attach: nameInteractive.attach,
          },
          Text(scope, {
            text: () => props.item().memberName || '用户',
            fontSize: fixed(TYPOGRAPHY.caption),
            fontWeight: fixed(600),
            maxLines: fixed(1),
            color: () => color4f(props.palette().muted),
          }),
        ),
        Show({
          when: () => props.item().isUp === true,
          children: (upScope) =>
            CommentTagBadge(upScope, {
              text: () => 'UP',
              kind: 'up',
              palette: props.palette,
            }),
        }),
        Show({
          when: () => props.item().pinned,
          children: (pinScope) =>
            CommentTagBadge(pinScope, {
              text: () => '置顶',
              kind: 'pin',
              palette: props.palette,
            }),
        }),
        Show({
          when: () => {
            if (!props.showBadges()) return null;
            const lv = props.item().memberLevel ?? 0;
            return lv > 0 ? `LV${lv}` : null;
          },
          children: (lvScope, lvText) =>
            CommentTagBadge(lvScope, {
              text: lvText,
              kind: 'level',
              palette: props.palette,
            }),
        }),
      ),
      // Rich text message body
      Show({
        when: () => props.item().message.length > 0,
        children: (textScope) =>
          RichText(textScope, {
            text: () => props.item().message,
            emotes: () => props.item().emotes,
            mentions: () => props.item().mentions,
            fontSize: fixed(TYPOGRAPHY.label),
            lineHeight: fixed(22),
            color: () => color4f(props.palette().ink),
            linkColor,
            interactions: props.interactions,
            onLinkClick: handleLinkClick,
          }),
      }),
      // Attached comment pictures
      Show({
        when: () => props.item().pictures.length > 0,
        children: (picScope) =>
          Column(
            picScope,
            {
              width: '100%',
              padding: { top: 4 },
              visual: fixed({ hit: HitMode.PassThroughSelf }),
            },
            ThumbnailStrip(picScope, {
              items: () => props.item().pictures,
              mode: 'comment',
              maxWidth: bodyWidth,
              palette: props.palette,
              interactions: props.interactions,
              onSelect: (index) => props.onOpenPicture(props.item().rpid, index),
            }),
          ),
      }),
      // UP liked badge
      Show({
        when: () => props.item().upLiked,
        children: (upScope) =>
          Row(
            upScope,
            {
              padding: { top: 4 },
              visual: fixed({ hit: HitMode.PassThroughSelf }),
            },
            Badge(upScope, {
              text: fixed('UP 觉得很赞'),
              icon: fixed('heart'),
              tone: fixed('neutral'),
              palette: props.palette,
            }),
          ),
      }),
      // Footer row: time/location + like / reply / more (>= 44dp hit targets)
      Row(
        scope,
        {
          width: '100%',
          align: 'center',
          justify: 'between',
          gap: 4,
          visual: fixed({ hit: HitMode.PassThroughSelf }),
        },
        Text(scope, {
          text: metaStamp,
          fontSize: fixed(TYPOGRAPHY.micro),
          maxLines: fixed(1),
          color: () => color4f(props.palette().tertiary),
          style: fixed({ flexShrink: 1, minSize: { width: t.Dimension.length(0) } }),
        }),
        Row(
          scope,
          {
            align: 'center',
            gap: 2,
            shrink: 0,
            visual: fixed({ hit: HitMode.PassThroughSelf }),
          },
          LimNode(
            {
              style: fixed<TaffyStyle>({
                display: t.Display.Flex,
                flexDirection: t.FlexDirection.Row,
                alignItems: t.AlignItems.Center,
                justifyContent: t.JustifyContent.Center,
                flexShrink: 0,
                gap: { width: t.LengthPercentage.length(4) },
                minSize: {
                  width: t.Dimension.length(HIT_TARGET_MIN),
                  height: t.Dimension.length(HIT_TARGET_MIN),
                },
                padding: {
                  left: t.LengthPercentage.length(8),
                  right: t.LengthPercentage.length(8),
                },
              }),
              visual: () => ({
                shape: { kind: 'SelfRRect', radius: 9999 },
                hit: HitMode.Auto,
                ...(likeInteractive.hovered() && !props.reduced()
                  ? {
                      underlay: [
                        {
                          op: 'shape',
                          paint: { color: color4f(props.palette().hover), antiAlias: true },
                        },
                      ],
                    }
                  : {}),
                ...(likeInteractive.pressed() ? { layer: { opacity: 0.72 } } : {}),
              }),
              attach: likeInteractive.attach,
            },
            Icon(scope, {
              name: fixed('thumb-up'),
              size: fixed(17),
              color: likeFg,
            }),
            Show({
              when: () => likeCountLabel().length > 0,
              children: (countScope) =>
                Text(countScope, {
                  text: likeCountLabel,
                  fontSize: fixed(TYPOGRAPHY.micro),
                  maxLines: fixed(1),
                  color: likeFg,
                }),
            }),
          ),
          IconActionButton(scope, {
            icon: fixed('message-circle'),
            size: fixed(HIT_TARGET_MIN),
            visualSize: fixed(34),
            iconSize: fixed(17),
            label: fixed('回复'),
            disabled: props.pending,
            palette: props.palette,
            reduced: props.reduced,
            interactions: props.interactions,
            onClick: () => props.onReply(props.item()),
          }),
          IconActionButton(scope, {
            icon: fixed('more'),
            size: fixed(HIT_TARGET_MIN),
            visualSize: fixed(34),
            iconSize: fixed(17),
            label: fixed('更多操作'),
            palette: props.palette,
            reduced: props.reduced,
            interactions: props.interactions,
            onTrigger: (anchor) => props.onOpenMenu(props.item(), anchor),
          }),
        ),
      ),
      // Replies preview (0.4.0 @ 6d8dfca:src/watch/comments.rs:253-318: 2dp vertical left bar + 12dp left pad, no box)
      Show({
        when: showPreviewCard,
        children: (previewScope) => {
          const previewInteractive = useInteractive(previewScope, props.interactions, {
            onClick: () => props.onOpenThread?.(props.item().rpid),
            trackPress: true,
            trackHover: true,
            pressInScroll: true,
            a11y: () => ({
              role: A11yRole.Button,
              label: `查看全部 ${totalReplies()} 条回复`,
            }),
          });
          return LimNode(
            {
              style: fixed<TaffyStyle>({
                display: t.Display.Flex,
                flexDirection: t.FlexDirection.Column,
                position: t.Position.Relative,
                size: { width: t.Dimension.percent(1), height: t.Dimension.auto() },
                minSize: { height: t.Dimension.length(HIT_TARGET_MIN) },
                justifyContent: t.JustifyContent.Center,
                padding: {
                  top: t.LengthPercentage.length(2),
                  bottom: t.LengthPercentage.length(4),
                  left: t.LengthPercentage.length(12),
                  right: t.LengthPercentage.length(0),
                },
                gap: { height: t.LengthPercentage.length(4) },
              }),
              visual: () => ({
                hit: HitMode.Auto,
                ...(previewInteractive.pressed() ? { layer: { opacity: 0.78 } } : {}),
              }),
              attach: previewInteractive.attach,
            },
            // 2 dp left vertical bar (`radius: 1`, `inset top: 2, bottom: 3`, `color: palette.strong`)
            LimNode({
              style: fixed<TaffyStyle>({
                position: t.Position.Absolute,
                inset: {
                  left: t.LengthPercentageAuto.length(0),
                  top: t.LengthPercentageAuto.length(2),
                  bottom: t.LengthPercentageAuto.length(3),
                },
                size: { width: t.Dimension.length(2), height: t.Dimension.auto() },
              }),
              visual: () => ({
                shape: { kind: 'SelfRRect', radius: 1 },
                hit: HitMode.IgnoreSubtree,
                content: [
                  {
                    op: 'shape',
                    paint: { color: color4f(props.palette().strong), antiAlias: true },
                  },
                ],
              }),
            }),
            For({
              each: visiblePreviews,
              key: (reply) => reply.rpid,
              children: (replyScope, reply) =>
                Text(replyScope, {
                  text: () => {
                    const r = reply();
                    const msg = r.message.replace(/[\r\n]+/g, ' ').trim();
                    const body = msg.length > 0 ? msg : r.hasPictures ? '[图片]' : '';
                    return `${r.memberName}  ${body}`;
                  },
                  fontSize: fixed(TYPOGRAPHY.caption),
                  lineHeight: fixed(20),
                  maxLines: fixed(2),
                  color: () => color4f(props.palette().secondary),
                }),
            }),
            Show({
              when: () => totalReplies() > visiblePreviews().length,
              children: (moreScope) =>
                Text(moreScope, {
                  text: () => `查看全部 ${formatCount(totalReplies())} 条回复 ›`,
                  fontSize: fixed(TYPOGRAPHY.caption),
                  lineHeight: fixed(24),
                  maxLines: fixed(1),
                  color: linkColor,
                }),
            }),
          );
        },
      }),
    ),
  );
}
