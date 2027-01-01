/**
 * Shared responsive detail view (`DynamicDetailView`) for both `Dynamic` and `Article` pages.
 *
 * - Wide (`width >= 960`): Taffy CSS Grid dual-column layout with an independent primary-scroll
 *   reading column on the left and an independent comment/thread rail on the right.
 * - Narrow (`width < 960`): fixed top action bar (>= 44dp hit targets), continuous body + embedded
 *   `CommentListPanel` scroll flow (or `CommentThreadPanel` when a reply thread is active), and a
 *   sticky bottom composer bar opening `openCommentComposer`.
 */

import { HitMode, taffy, type DrawOp, type VisualSpec } from '@lim/ui-core';
import {
  For,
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
  Avatar,
  Button,
  Column,
  Divider,
  Icon,
  IconActionButton,
  PillButton,
  RetryState,
  Row,
  ScrollView,
  Skeleton,
  Text,
} from '../../components';
import type { DynamicDetailProjection } from '../../contracts/dynamic';
import { normalizeLoadFailure, type LoadFailure } from '../../contracts/loadFailure';
import type { LoadIssue, PageFrame } from '../../contracts/page';
import type { PageInput } from '../../contracts/sections';
import type { ScrollControllerHandle } from '../../native/scroll';
import { canonicalCommentDraftKey, type DiscussionStore } from '../../stores/discussion';
import type { DomainStores } from '../../stores/domains';
import type { DynamicDetailStore } from '../../stores/dynamic';
import type { TsOverlayStore } from '../../stores/overlay';
import {
  HIT_TARGET_MIN,
  RADIUS,
  SPACING,
  color4f,
  edgeMargin,
  resolvePalette,
  type ThemePalette,
} from '../../theme/tokens';
import { formatCount } from '../../utils/format';
import { openCommentComposer } from '../discussion/CommentComposer';
import { CommentListPanel } from '../discussion/CommentListPanel';
import { CommentThreadPanel } from '../discussion/CommentThreadPanel';
import { ArticleBlocks } from './ArticleBlocks';
import { DynamicAttachmentCard, DynamicOrigCard, resolveAccentInk } from './DynamicPostCard';

export const DYNAMIC_WIDE_BREAKPOINT = 960;
export const DYNAMIC_BODY_MAX_WIDTH = 720;
export const DYNAMIC_TOP_BAR_HEIGHT = 52;
export const DYNAMIC_COMPOSER_BAR_HEIGHT = 60;

export type DynamicDetailPageAddress = PageInput & {
  readonly viewportHeight: number;
  readonly failed: boolean;
  readonly generation: string;
};

export interface DynamicDetailPageContext {
  readonly address: Accessor<DynamicDetailPageAddress>;
  readonly dark: Accessor<boolean>;
  readonly reduced: Accessor<boolean>;
  readonly interactions: InteractionRegistry;
  readonly stores: Pick<DomainStores, 'dynamic' | 'discussion' | 'overlay'>;
}

export interface MountedDynamicDetailPage {
  readonly node: LimChild;
  readonly sync: (address: DynamicDetailPageAddress) => void;
}

export interface DynamicDetailViewProps {
  readonly width: Accessor<number>;
  readonly viewportHeight: Accessor<number>;
  readonly frame: Accessor<PageFrame>;
  readonly coarse: Accessor<boolean>;
  readonly dark: Accessor<boolean>;
  readonly reduced: Accessor<boolean>;
  readonly defaultTitle: string;
  readonly store: DynamicDetailStore;
  readonly discussionStore: DiscussionStore;
  readonly overlay: TsOverlayStore;
  readonly interactions: InteractionRegistry;
  readonly onBodyScrollController?: ((ctrl: ScrollControllerHandle) => void) | undefined;
}

export function readDynamicDetailFrame(address: DynamicDetailPageAddress): PageFrame {
  const f = address.snapshot?.frame;
  if (f !== undefined) {
    return {
      x: f.x,
      y: f.y,
      width: f.width,
      height: f.height,
      top: f.top,
      bottom: f.bottom,
    };
  }
  return {
    x: 0,
    y: address.top,
    width: Math.max(1, address.w),
    height: Math.max(1, address.h - address.top),
    top: address.top,
    bottom: address.bottom + address.mini,
  };
}

function renderTopBar(
  scope: Scope,
  props: DynamicDetailViewProps,
  palette: Accessor<ThemePalette>,
  title: Accessor<string>,
): LimChild {
  const t = taffy();

  return LimNode(
    {
      style: () => {
        const top = Math.max(0, props.frame().top);
        return {
          display: t.Display.Flex,
          flexDirection: t.FlexDirection.Row,
          alignItems: t.AlignItems.Center,
          flexShrink: 0,
          gap: { width: t.LengthPercentage.length(8), height: t.LengthPercentage.length(0) },
          padding: {
            top: t.LengthPercentage.length(top + 4),
            bottom: t.LengthPercentage.length(4),
            left: t.LengthPercentage.length(12),
            right: t.LengthPercentage.length(12),
          },
          size: {
            width: t.Dimension.percent(1),
            height: t.Dimension.length(top + DYNAMIC_TOP_BAR_HEIGHT),
          },
        };
      },
      visual: () => {
        const p = palette();
        return {
          hit: HitMode.Auto,
          underlay: [
            {
              op: 'shape',
              paint: { color: color4f(p.bg), antiAlias: false },
            },
          ],
        };
      },
    },
    IconActionButton(scope, {
      icon: fixed('back'),
      size: fixed(HIT_TARGET_MIN),
      visualSize: fixed(38),
      tone: fixed('ghost'),
      label: fixed('返回'),
      palette,
      reduced: props.reduced,
      interactions: props.interactions,
      pressInScroll: false,
      onClick: () => props.store.back(),
    }),
    Text(scope, {
      text: title,
      fontSize: fixed(16),
      fontWeight: fixed(600),
      color: () => color4f(palette().ink),
      maxLines: fixed(1),
      ellipsis: fixed(true),
      a11yRole: fixed(A11yRole.Heading),
      a11yLevel: fixed(1),
      style: fixed({ flexGrow: 1, flexShrink: 1, minSize: { width: t.Dimension.length(0) } }),
    }),
    IconActionButton(scope, {
      icon: fixed('more'),
      size: fixed(HIT_TARGET_MIN),
      visualSize: fixed(38),
      tone: fixed('ghost'),
      label: fixed('更多操作'),
      palette,
      reduced: props.reduced,
      interactions: props.interactions,
      pressInScroll: false,
      onTrigger: (anchor) => props.store.openMoreMenu(anchor),
    }),
  );
}

function renderIssueRow(
  scope: Scope,
  issue: Accessor<LoadIssue>,
  props: DynamicDetailViewProps,
  palette: Accessor<ThemePalette>,
): LimChild {
  const t = taffy();
  return LimNode(
    {
      style: fixed({
        display: t.Display.Flex,
        flexDirection: t.FlexDirection.Row,
        alignItems: t.AlignItems.Center,
        justifyContent: t.JustifyContent.SpaceBetween,
        gap: { width: t.LengthPercentage.length(12), height: t.LengthPercentage.length(8) },
        padding: {
          top: t.LengthPercentage.length(10),
          bottom: t.LengthPercentage.length(10),
          left: t.LengthPercentage.length(12),
          right: t.LengthPercentage.length(12),
        },
        size: { width: t.Dimension.percent(1), height: t.Dimension.auto() },
      }),
      visual: () => {
        const p = palette();
        return {
          shape: { kind: 'SelfRRect', radius: RADIUS.thumb },
          hit: HitMode.PassThroughSelf,
          underlay: [
            {
              op: 'shape',
              paint: { color: color4f(p.danger, p.dark ? 0.14 : 0.08), antiAlias: true },
            },
            {
              op: 'shape',
              geometry: { kind: 'SelfRRect', radius: RADIUS.thumb, inset: 0.5 },
              paint: {
                style: 'Stroke',
                strokeWidth: 1,
                color: color4f(p.danger, p.dark ? 0.34 : 0.24),
                antiAlias: true,
              },
            },
          ],
        };
      },
    },
    Row(
      scope,
      {
        align: 'center',
        gap: 10,
        grow: 1,
        shrink: 1,
        minWidth: 0,
        visual: fixed({ hit: HitMode.PassThroughSelf }),
      },
      Icon(scope, {
        name: fixed('alert-circle'),
        size: fixed(18),
        color: () => color4f(palette().danger),
      }),
      Column(
        scope,
        {
          gap: 2,
          grow: 1,
          shrink: 1,
          minWidth: 0,
          visual: fixed({ hit: HitMode.PassThroughSelf }),
        },
        Text(scope, {
          text: () => issue().label || '内容加载异常',
          fontSize: fixed(13.5),
          fontWeight: fixed(600),
          color: () => color4f(palette().ink),
          maxLines: fixed(1),
          ellipsis: fixed(true),
        }),
        Show({
          when: () => {
            const detail = issue().detail.trim();
            return detail.length > 0 ? detail : null;
          },
          children: (detailScope, detailText) =>
            Text(detailScope, {
              text: detailText,
              fontSize: fixed(12),
              color: () => color4f(palette().secondary),
              maxLines: fixed(2),
              ellipsis: fixed(true),
            }),
        }),
      ),
    ),
    Button(scope, {
      variant: 'secondary',
      label: fixed('重试'),
      minHitHeight: HIT_TARGET_MIN,
      disabled: () => props.store.data()?.pending === true,
      palette,
      interactions: props.interactions,
      reduced: props.reduced,
      pressInScroll: true,
      onClick: () => props.store.refresh(),
    }),
  );
}

function renderAuthorBar(
  scope: Scope,
  data: Accessor<DynamicDetailProjection>,
  props: DynamicDetailViewProps,
  palette: Accessor<ThemePalette>,
): LimChild {
  const t = taffy();

  const authorHit = useInteractive(scope, props.interactions, {
    onClick: () => {
      const mid = untrack(data).authorMid.trim();
      if (mid.length > 0 && mid !== '0') {
        props.store.openAuthor(mid);
      }
    },
    trackPress: true,
    trackHover: false,
    pressInScroll: true,
    a11y: () => ({
      role: A11yRole.Button,
      label: data().authorName ? `前往 ${data().authorName} 的空间` : '前往 UP 主空间',
    }),
  });

  const canFollow = computed(() => {
    const d = data();
    return (
      !d.isAuthorSelf &&
      d.authorMid.trim().length > 0 &&
      d.authorMid.trim() !== '0' &&
      d.authorFollowing !== null
    );
  });

  return Row(
    scope,
    {
      width: '100%',
      align: 'center',
      justify: 'between',
      gap: 12,
      visual: fixed({ hit: HitMode.PassThroughSelf }),
    },
    LimNode(
      {
        style: fixed({
          display: t.Display.Flex,
          flexDirection: t.FlexDirection.Row,
          alignItems: t.AlignItems.Center,
          flexGrow: 1,
          flexShrink: 1,
          gap: { width: t.LengthPercentage.length(10), height: t.LengthPercentage.length(0) },
          minSize: {
            width: t.Dimension.length(HIT_TARGET_MIN),
            height: t.Dimension.length(HIT_TARGET_MIN),
          },
        }),
        visual: () => ({
          hit: HitMode.Auto,
          ...(authorHit.pressed() ? { layer: { opacity: 0.78 } } : {}),
        }),
        attach: authorHit.attach,
      },
      Avatar(scope, {
        size: fixed(38),
        variant: fixed('creator'),
        assetKey: () => data().authorAvatarAsset,
        name: () => data().authorName,
        palette,
      }),
      Column(
        scope,
        {
          gap: 2,
          grow: 1,
          shrink: 1,
          minWidth: 0,
          visual: fixed({ hit: HitMode.IgnoreSubtree }),
        },
        Text(scope, {
          text: () => data().authorName || '未知 UP 主',
          fontSize: fixed(14.5),
          fontWeight: fixed(600),
          color: () => color4f(palette().ink),
          maxLines: fixed(1),
          ellipsis: fixed(true),
        }),
        Show({
          when: () => {
            const label = data().pubTimeLabel.trim();
            return label.length > 0 ? label : null;
          },
          children: (timeScope, label) =>
            Text(timeScope, {
              text: label,
              fontSize: fixed(12),
              color: () => color4f(palette().muted),
              maxLines: fixed(1),
              ellipsis: fixed(true),
            }),
        }),
      ),
    ),
    Show({
      when: canFollow,
      children: (followScope) =>
        PillButton(followScope, {
          label: () => (data().authorFollowing === true ? '已关注' : '关注'),
          variant: () => (data().authorFollowing === true ? 'soft' : 'filled'),
          height: fixed(34),
          hitHeight: fixed(HIT_TARGET_MIN),
          minWidth: () => (data().authorFollowing === true ? 82 : 72),
          fontSize: fixed(13),
          disabled: () => data().pending,
          palette,
          reduced: props.reduced,
          interactions: props.interactions,
          pressInScroll: true,
          onClick: () => {
            const d = untrack(data);
            props.store.toggleFollowAuthor(d.authorFollowing === true, d.authorName);
          },
        }),
    }),
  );
}

function renderDetailActionsBar(
  scope: Scope,
  data: Accessor<DynamicDetailProjection>,
  props: DynamicDetailViewProps,
  palette: Accessor<ThemePalette>,
): LimChild {
  const t = taffy();

  const likeHit = useInteractive(scope, props.interactions, {
    onClick: () => {
      const d = untrack(data);
      if (d.id.length > 0 && !d.pending) {
        props.store.toggleLike(!d.liked);
      }
    },
    trackPress: true,
    trackHover: true,
    pressInScroll: true,
    a11y: () => ({
      role: A11yRole.Button,
      label: data().liked ? '取消点赞' : '点赞',
      selected: data().liked,
      toggled: data().liked,
      disabled: data().pending || data().id.length === 0,
    }),
  });

  const likeLabel = computed(() => {
    const count = data().likeCount;
    return count > 0 ? formatCount(count) : '赞';
  });

  const commentLabel = computed(() => {
    const total = props.discussionStore.data()?.total ?? data().commentCount;
    const count = total > 0 ? total : data().commentCount;
    return count > 0 ? formatCount(count) : '评论';
  });

  const forwardLabel = computed(() => {
    const count = data().forwardCount;
    return count > 0 ? formatCount(count) : '0';
  });

  return Row(
    scope,
    {
      width: '100%',
      align: 'center',
      gap: 10,
      padding: { top: 4 },
      visual: fixed({ hit: HitMode.PassThroughSelf }),
    },
    LimNode(
      {
        style: fixed({
          display: t.Display.Flex,
          flexDirection: t.FlexDirection.Row,
          alignItems: t.AlignItems.Center,
          justifyContent: t.JustifyContent.Center,
          minSize: {
            width: t.Dimension.length(HIT_TARGET_MIN),
            height: t.Dimension.length(HIT_TARGET_MIN),
          },
        }),
        visual: () => ({
          hit: data().id.length > 0 ? HitMode.Auto : HitMode.IgnoreSubtree,
          ...(likeHit.pressed() ? { layer: { opacity: 0.72 } } : {}),
        }),
        attach: likeHit.attach,
      },
      LimNode(
        {
          style: fixed({
            display: t.Display.Flex,
            flexDirection: t.FlexDirection.Row,
            alignItems: t.AlignItems.Center,
            gap: { width: t.LengthPercentage.length(6), height: t.LengthPercentage.length(0) },
            size: { height: t.Dimension.length(36) },
            padding: {
              left: t.LengthPercentage.length(12),
              right: t.LengthPercentage.length(12),
            },
          }),
          visual: () => {
            const p = palette();
            const liked = data().liked;
            const underlay: DrawOp[] = [];
            if (liked) {
              underlay.push({
                op: 'shape',
                paint: { color: color4f(p.accent, p.dark ? 0.14 : 0.1), antiAlias: true },
              });
            } else if (likeHit.hovered()) {
              underlay.push({
                op: 'shape',
                paint: { color: color4f(p.hover), antiAlias: true },
              });
            }
            return {
              shape: { kind: 'SelfRRect', radius: RADIUS.pill },
              hit: HitMode.IgnoreSubtree,
              ...(underlay.length > 0 ? { underlay } : {}),
            };
          },
        },
        Icon(scope, {
          name: fixed('thumb-up'),
          size: fixed(17),
          color: () => (data().liked ? resolveAccentInk(palette()) : color4f(palette().secondary)),
        }),
        Text(scope, {
          text: likeLabel,
          fontSize: fixed(13),
          fontWeight: () => (data().liked ? 600 : 400),
          color: () => color4f(data().liked ? palette().ink : palette().secondary),
          maxLines: fixed(1),
        }),
      ),
    ),
    Row(
      scope,
      {
        align: 'center',
        gap: 6,
        minHeight: HIT_TARGET_MIN,
        padding: { left: 8, right: 8 },
        visual: fixed({ hit: HitMode.IgnoreSubtree }),
      },
      Icon(scope, {
        name: fixed('comment'),
        size: fixed(17),
        color: () => color4f(palette().muted),
      }),
      Text(scope, {
        text: commentLabel,
        fontSize: fixed(13),
        color: () => color4f(palette().muted),
        maxLines: fixed(1),
      }),
    ),
    Row(
      scope,
      {
        align: 'center',
        gap: 6,
        minHeight: HIT_TARGET_MIN,
        padding: { left: 8, right: 8 },
        visual: fixed({ hit: HitMode.IgnoreSubtree }),
      },
      Icon(scope, {
        name: fixed('repeat'),
        size: fixed(17),
        color: () => color4f(palette().tertiary),
      }),
      Text(scope, {
        text: forwardLabel,
        fontSize: fixed(13),
        color: () => color4f(palette().tertiary),
        maxLines: fixed(1),
      }),
    ),
  );
}

function renderLoadingSkeleton(
  scope: Scope,
  data: Accessor<DynamicDetailProjection | null>,
  props: DynamicDetailViewProps,
  palette: Accessor<ThemePalette>,
): LimChild {
  const softColor = () => color4f(palette().soft);
  return Column(
    scope,
    {
      width: '100%',
      minWidth: 0,
      gap: 14,
      visual: fixed({ hit: HitMode.PassThroughSelf }),
    },
    Show({
      when: () => {
        const d = data();
        return d !== null && d.authorName.trim().length > 0 ? d : null;
      },
      fallback: (fallbackScope) =>
        Row(
          fallbackScope,
          { align: 'center', gap: 10 },
          Skeleton(fallbackScope, {
            width: fixed(38),
            height: fixed(38),
            radius: fixed(19),
            color: softColor,
          }),
          Column(
            fallbackScope,
            { gap: 6 },
            Skeleton(fallbackScope, {
              width: fixed(128),
              height: fixed(14),
              radius: fixed(6),
              color: softColor,
            }),
            Skeleton(fallbackScope, {
              width: fixed(84),
              height: fixed(11),
              radius: fixed(5),
              color: softColor,
            }),
          ),
        ),
      children: (seedAuthorScope, seedData) =>
        renderAuthorBar(seedAuthorScope, seedData, props, palette),
    }),
    Show({
      when: () => {
        const t = data()?.title.trim() ?? '';
        return t.length > 0 ? t : null;
      },
      children: (titleScope, title) =>
        Text(titleScope, {
          text: title,
          fontSize: fixed(19),
          fontWeight: fixed(600),
          lineHeight: fixed(19 * 1.4),
          color: () => color4f(palette().ink),
        }),
    }),
    Show({
      when: () => {
        const preview = data()?.previewText.trim() ?? '';
        return preview.length > 0 ? preview : null;
      },
      children: (previewScope, preview) =>
        Text(previewScope, {
          text: preview,
          fontSize: fixed(15),
          lineHeight: fixed(15 * 1.65),
          color: () => color4f(palette().secondary),
          maxLines: fixed(5),
          ellipsis: fixed(true),
        }),
    }),
    Column(
      scope,
      { width: '100%', gap: 10 },
      Skeleton(scope, {
        width: fixed('100%'),
        height: fixed(14),
        radius: fixed(6),
        color: softColor,
      }),
      Skeleton(scope, {
        width: fixed('100%'),
        height: fixed(14),
        radius: fixed(6),
        color: softColor,
      }),
      Skeleton(scope, { width: fixed(220), height: fixed(14), radius: fixed(6), color: softColor }),
      Skeleton(scope, {
        width: fixed('100%'),
        height: fixed(180),
        radius: fixed(RADIUS.thumb),
        color: softColor,
      }),
    ),
  );
}

function renderBodySection(
  scope: Scope,
  props: DynamicDetailViewProps,
  palette: Accessor<ThemePalette>,
  contentWidth: Accessor<number>,
  narrow: Accessor<boolean>,
): LimChild {
  const initialFailure = computed<LoadFailure | null>(() => {
    const f = props.store.loadFailure();
    return f?.phase === 'initial' ? f : null;
  });

  const refreshFailure = computed<LoadFailure | null>(() => {
    const f = props.store.loadFailure();
    return f?.phase === 'refresh' ? f : null;
  });

  const indexedIssues = computed(() =>
    (props.store.data()?.issues ?? []).map((issue, index) => ({
      key: `${index}:${issue.label}`,
      issue,
    })),
  );

  const showSkeleton = computed(() => {
    if (initialFailure() !== null) return false;
    const d = props.store.data();
    return d === null ? true : !d.loaded && d.loading;
  });

  const loadedData = computed<DynamicDetailProjection | null>(() => {
    if (initialFailure() !== null) return null;
    const d = props.store.data();
    if (d === null) return null;
    if (!d.loaded && d.loading) return null;
    return d;
  });

  return Column(
    scope,
    {
      width: '100%',
      minWidth: 0,
      gap: 14,
      visual: fixed({ hit: HitMode.PassThroughSelf }),
    },
    Show({
      when: refreshFailure,
      children: (refreshScope) =>
        RetryState(refreshScope, {
          failure: refreshFailure,
          onRetry: () => props.store.retry('refresh'),
          busy: () => props.store.data()?.pending === true,
          palette,
          interactions: props.interactions,
          reduced: props.reduced,
          pressInScroll: true,
        }),
    }),
    Show({
      when: () => indexedIssues().length > 0,
      children: () =>
        For({
          each: indexedIssues,
          key: (entry) => entry.key,
          children: (issueScope, entry) =>
            renderIssueRow(issueScope, () => entry().issue, props, palette),
        }),
    }),
    Show({
      when: initialFailure,
      children: (retryScope) =>
        RetryState(retryScope, {
          failure: initialFailure,
          onRetry: () => props.store.retry('initial'),
          busy: () => props.store.data()?.pending === true,
          palette,
          interactions: props.interactions,
          reduced: props.reduced,
          pressInScroll: true,
        }),
    }),
    Show({
      when: showSkeleton,
      children: (skelScope) => renderLoadingSkeleton(skelScope, props.store.data, props, palette),
    }),
    Show({
      when: loadedData,
      children: (contentScope, dataAcc) => {
        const indexedAttachments = computed(() =>
          dataAcc().attachments.map((att, index) => ({
            key: `${index}:${att.kind}`,
            index,
            att,
          })),
        );

        return Column(
          contentScope,
          {
            width: '100%',
            minWidth: 0,
            gap: 14,
            visual: fixed({ hit: HitMode.PassThroughSelf }),
          },
          Show({
            when: () =>
              dataAcc().authorName.trim().length > 0 || dataAcc().pubTimeLabel.trim().length > 0,
            children: (authorScope) => renderAuthorBar(authorScope, dataAcc, props, palette),
          }),
          Show({
            when: () => {
              const title = dataAcc().title.trim();
              return title.length > 0 ? title : null;
            },
            children: (titleScope, title) =>
              Text(titleScope, {
                text: title,
                fontSize: fixed(19),
                fontWeight: fixed(600),
                lineHeight: fixed(19 * 1.4),
                color: () => color4f(palette().ink),
                a11yRole: fixed(A11yRole.Heading),
                a11yLevel: fixed(1),
              }),
          }),
          Show({
            when: () => dataAcc().blocks.length > 0,
            children: (blocksScope) =>
              ArticleBlocks(blocksScope, {
                blocks: () => dataAcc().blocks,
                contentWidth,
                palette,
                interactions: props.interactions,
                onOpenImage: (galleryIndex) => props.store.openImage(galleryIndex, false),
                onOpenRichLink: (blockIndex, urlIndex) =>
                  props.store.openRichLink(blockIndex, urlIndex, false),
                onOpenAuthor: (mid) => props.store.openAuthor(mid),
                onOpenVideoLink: (videoId) => props.store.openVideoLink(videoId),
              }),
          }),
          Show({
            when: () => indexedAttachments().length > 0,
            children: () =>
              For({
                each: indexedAttachments,
                key: (entry) => entry.key,
                children: (attScope, entry) =>
                  DynamicAttachmentCard(attScope, {
                    attachment: () => entry().att,
                    narrow,
                    nested: false,
                    availableWidth: contentWidth,
                    palette,
                    interactions: props.interactions,
                    onSelect: () => props.store.openAttachment(entry().index, false),
                  }),
              }),
          }),
          Show({
            when: () => dataAcc().orig,
            children: (origScope, origAcc) =>
              DynamicOrigCard(origScope, {
                orig: origAcc,
                narrow,
                availableWidth: contentWidth,
                palette,
                interactions: props.interactions,
                onOpenOrig: () => props.store.openOrig(),
                onOpenAuthor: (mid) => props.store.openAuthor(mid),
                onOpenImage: (index) => props.store.openImage(index, true),
                onOpenAttachment: (index) => props.store.openAttachment(index, true),
                onOpenRichLink: (urlIndex) => props.store.openRichLink(0, urlIndex, true),
                onOpenVideoLink: (videoId) => props.store.openVideoLink(videoId),
              }),
          }),
          renderDetailActionsBar(contentScope, dataAcc, props, palette),
        );
      },
    }),
  );
}

function renderNarrowComposerBar(
  scope: Scope,
  props: DynamicDetailViewProps,
  palette: Accessor<ThemePalette>,
): LimChild {
  const t = taffy();

  const isAuthenticated = computed(
    () => props.store.data()?.authenticated ?? props.discussionStore.data()?.authenticated ?? false,
  );

  const openComposer = (initialGrid = false): void => {
    if (!untrack(isAuthenticated)) {
      props.store.goLogin();
      return;
    }
    const base =
      untrack(props.discussionStore.data)?.targetKey || untrack(props.store.data)?.id || 'dynamic';
    openCommentComposer({
      overlay: props.overlay,
      store: props.discussionStore,
      target: {
        targetKey: canonicalCommentDraftKey(base),
        ...(initialGrid ? { initialGrid: true } : {}),
      },
      palette,
      reduced: props.reduced,
      coarse: props.coarse,
      interactions: props.interactions,
    });
  };

  const triggerHit = useInteractive(scope, props.interactions, {
    onClick: () => openComposer(false),
    trackPress: true,
    trackHover: true,
    pressInScroll: false,
    a11y: () => ({
      role: A11yRole.Button,
      label: isAuthenticated() ? '说点什么…' : '登录后发表评论',
    }),
  });

  return LimNode(
    {
      style: () => {
        const bottomInset = Math.max(0, props.frame().bottom);
        return {
          display: t.Display.Flex,
          flexDirection: t.FlexDirection.Row,
          alignItems: t.AlignItems.Center,
          flexShrink: 0,
          gap: { width: t.LengthPercentage.length(8), height: t.LengthPercentage.length(0) },
          padding: {
            top: t.LengthPercentage.length(8),
            bottom: t.LengthPercentage.length(8 + bottomInset),
            left: t.LengthPercentage.length(16),
            right: t.LengthPercentage.length(12),
          },
          size: { width: t.Dimension.percent(1), height: t.Dimension.auto() },
          minSize: { height: t.Dimension.length(DYNAMIC_COMPOSER_BAR_HEIGHT + bottomInset) },
        };
      },
      visual: (): VisualSpec => {
        const p = palette();
        return {
          hit: HitMode.Auto,
          underlay: [
            {
              op: 'shape',
              paint: { color: color4f(p.surface), antiAlias: false },
            },
          ],
        };
      },
    },
    Divider(scope, {
      palette,
      position: 'absoluteTop',
    }),
    LimNode(
      {
        style: fixed({
          display: t.Display.Flex,
          flexDirection: t.FlexDirection.Row,
          alignItems: t.AlignItems.Center,
          flexGrow: 1,
          flexShrink: 1,
          gap: { width: t.LengthPercentage.length(8), height: t.LengthPercentage.length(0) },
          padding: {
            left: t.LengthPercentage.length(14),
            right: t.LengthPercentage.length(14),
          },
          minSize: {
            width: t.Dimension.length(HIT_TARGET_MIN),
            height: t.Dimension.length(HIT_TARGET_MIN),
          },
        }),
        visual: () => {
          const p = palette();
          return {
            shape: { kind: 'SelfRRect', radius: RADIUS.pill },
            hit: HitMode.Auto,
            underlay: [
              {
                op: 'shape',
                paint: {
                  color: color4f(triggerHit.hovered() ? p.hover : p.soft),
                  antiAlias: true,
                },
              },
            ],
            ...(triggerHit.pressed() ? { layer: { opacity: 0.8 } } : {}),
          };
        },
        attach: triggerHit.attach,
      },
      Icon(scope, {
        name: fixed('edit'),
        size: fixed(15),
        color: () => color4f(palette().muted),
      }),
      Text(scope, {
        text: () => (isAuthenticated() ? '说点什么…' : '登录后发表评论'),
        fontSize: fixed(13.5),
        color: () => color4f(palette().muted),
        maxLines: fixed(1),
        ellipsis: fixed(true),
        style: fixed({ flexShrink: 1, minSize: { width: t.Dimension.length(0) } }),
      }),
    ),
    IconActionButton(scope, {
      icon: fixed('smile'),
      size: fixed(HIT_TARGET_MIN),
      visualSize: fixed(36),
      tone: fixed('ghost'),
      label: fixed('打开表情面板'),
      palette,
      reduced: props.reduced,
      interactions: props.interactions,
      pressInScroll: false,
      onClick: () => openComposer(true),
    }),
  );
}

export function DynamicDetailView(scope: Scope, props: DynamicDetailViewProps): LimChild {
  const t = taffy();
  const palette = computed(() => resolvePalette(props.dark()));
  const isWide = computed(() => props.width() >= DYNAMIC_WIDE_BREAKPOINT);
  const narrow = computed(() => !isWide());
  const railWidth = computed(() => (props.width() >= 1280 ? 416 : 368));

  const titleText = computed(() => {
    const d = props.store.data();
    if (d !== null) {
      return d.isArticle ? '专栏图文' : '动态详情';
    }
    return props.defaultTitle;
  });

  const bodyContentWidth = computed(() => {
    const w = props.width();
    const mainW = isWide() ? Math.max(1, w - railWidth()) : w;
    const pad = edgeMargin(w);
    return Math.max(1, Math.min(DYNAMIC_BODY_MAX_WIDTH, mainW - pad * 2));
  });

  const hasThread = computed(() => {
    const thread = props.discussionStore.data()?.thread;
    return thread !== null && thread !== undefined;
  });

  const discussionClosed = computed(() => props.discussionStore.data()?.closed === true);

  const tryOpenAutoReply = (): void => {
    const ar = props.discussionStore.consumeAutoReply();
    if (ar === null) return;
    const base =
      untrack(props.discussionStore.data)?.targetKey || untrack(props.store.data)?.id || 'dynamic';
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
      palette,
      reduced: props.reduced,
      coarse: props.coarse,
      interactions: props.interactions,
    });
  };

  watch(scope, () => props.discussionStore.data()?.autoReply?.seq ?? 0, tryOpenAutoReply);
  tryOpenAutoReply();

  let activeBodyScroll: ScrollControllerHandle | null = null;
  const registerBodyScroll = (ctrl: ScrollControllerHandle): void => {
    activeBodyScroll = ctrl;
    props.onBodyScrollController?.(ctrl);
  };

  watch(
    scope,
    () => props.store.data()?.id ?? '',
    (nextId, prevId) => {
      if (prevId !== undefined && nextId !== prevId) {
        activeBodyScroll?.scrollTo([0, 0]);
      }
    },
  );

  const renderWideLayout = (wideScope: Scope): LimChild => {
    wideScope.onCleanup(() => {
      activeBodyScroll = null;
    });

    const leftWidth = computed(() => Math.max(1, props.width() - railWidth()));

    return LimNode(
      {
        style: () => ({
          display: t.Display.Grid,
          gridTemplateColumns: [t.TrackSizing.fr(1), t.TrackSizing.length(railWidth())],
          size: {
            width: t.Dimension.length(props.width()),
            height: t.Dimension.length(props.viewportHeight()),
          },
        }),
        visual: () => ({
          hit: HitMode.PassThroughSelf,
          underlay: [
            {
              op: 'shape',
              paint: { color: color4f(palette().bg), antiAlias: false },
            },
          ],
        }),
      },
      // Left reading column with top bar + independent primary ScrollView
      Column(
        wideScope,
        {
          width: leftWidth,
          height: props.viewportHeight,
          minWidth: 0,
          minHeight: 0,
          visual: fixed({ hit: HitMode.PassThroughSelf }),
        },
        renderTopBar(wideScope, props, palette, titleText),
        ScrollView(
          wideScope,
          {
            axes: 'vertical',
            primary: true,
            width: leftWidth,
            style: fixed({
              flexGrow: 1,
              minSize: { height: t.Dimension.length(0) },
            }),
            contentStyle: () => {
              const pad = edgeMargin(props.width());
              const bottomPad = Math.max(0, props.frame().bottom) + SPACING.xxxl;
              return {
                alignItems: t.AlignItems.Center,
                padding: {
                  top: t.LengthPercentage.length(12),
                  bottom: t.LengthPercentage.length(bottomPad),
                  left: t.LengthPercentage.length(pad),
                  right: t.LengthPercentage.length(pad),
                },
              };
            },
            onScrollController: registerBodyScroll,
          },
          Column(
            wideScope,
            {
              width: '100%',
              maxWidth: DYNAMIC_BODY_MAX_WIDTH,
              minWidth: 0,
              visual: fixed({ hit: HitMode.PassThroughSelf }),
            },
            renderBodySection(wideScope, props, palette, bodyContentWidth, narrow),
          ),
        ),
      ),
      // Right comment / thread rail with independent ScrollView
      LimNode(
        {
          style: () => ({
            display: t.Display.Flex,
            flexDirection: t.FlexDirection.Column,
            padding: { top: t.LengthPercentage.length(Math.max(0, props.frame().top)) },
            size: {
              width: t.Dimension.length(railWidth()),
              height: t.Dimension.length(props.viewportHeight()),
            },
            minSize: { height: t.Dimension.length(0) },
          }),
          visual: () => {
            const p = palette();
            return {
              hit: HitMode.PassThroughSelf,
              underlay: [
                {
                  op: 'shape',
                  paint: { color: color4f(p.surface), antiAlias: false },
                },
              ],
            };
          },
        },
        LimNode({
          style: fixed({
            position: t.Position.Absolute,
            inset: {
              left: t.LengthPercentageAuto.length(0),
              top: t.LengthPercentageAuto.length(0),
              bottom: t.LengthPercentageAuto.length(0),
            },
            size: { width: t.Dimension.length(1), height: t.Dimension.percent(1) },
          }),
          visual: () => ({
            hit: HitMode.IgnoreSubtree,
            content: [{ op: 'shape', paint: { color: color4f(palette().line) } }],
          }),
        }),
        Show({
          when: hasThread,
          children: (threadScope) =>
            CommentThreadPanel(threadScope, {
              store: props.discussionStore,
              overlay: props.overlay,
              width: railWidth,
              height: () =>
                Math.max(
                  120,
                  props.viewportHeight() -
                    Math.max(0, props.frame().top) -
                    Math.max(0, props.frame().bottom),
                ),
              primary: false,
              coarse: props.coarse,
              palette,
              reduced: props.reduced,
              interactions: props.interactions,
            }),
          fallback: (listScope) =>
            CommentListPanel(listScope, {
              store: props.discussionStore,
              overlay: props.overlay,
              width: railWidth,
              height: () =>
                Math.max(
                  120,
                  props.viewportHeight() -
                    Math.max(0, props.frame().top) -
                    Math.max(0, props.frame().bottom),
                ),
              primary: false,
              narrow: () => false,
              coarse: props.coarse,
              palette,
              reduced: props.reduced,
              interactions: props.interactions,
              embedded: false,
              showComposerBar: true,
            }),
        }),
      ),
    );
  };

  const renderNarrowLayout = (narrowScope: Scope): LimChild => {
    narrowScope.onCleanup(() => {
      activeBodyScroll = null;
    });

    return Column(
      narrowScope,
      {
        width: props.width,
        height: props.viewportHeight,
        visual: () => ({
          hit: HitMode.PassThroughSelf,
          underlay: [
            {
              op: 'shape',
              paint: { color: color4f(palette().bg), antiAlias: false },
            },
          ],
        }),
      },
      renderTopBar(narrowScope, props, palette, titleText),
      Show({
        when: hasThread,
        children: (threadScope) =>
          LimNode(
            {
              style: fixed({
                display: t.Display.Flex,
                flexDirection: t.FlexDirection.Column,
                flexGrow: 1,
                minSize: { height: t.Dimension.length(0) },
                size: { width: t.Dimension.percent(1), height: t.Dimension.auto() },
              }),
              visual: () => ({
                hit: HitMode.PassThroughSelf,
                underlay: [
                  { op: 'shape', paint: { color: color4f(palette().surface), antiAlias: false } },
                ],
              }),
            },
            CommentThreadPanel(threadScope, {
              store: props.discussionStore,
              overlay: props.overlay,
              width: props.width,
              height: () =>
                Math.max(
                  120,
                  props.viewportHeight() -
                    Math.max(0, props.frame().top) -
                    DYNAMIC_TOP_BAR_HEIGHT -
                    Math.max(0, props.frame().bottom),
                ),
              primary: true,
              coarse: props.coarse,
              palette,
              reduced: props.reduced,
              interactions: props.interactions,
            }),
          ),
        fallback: (flowScope) =>
          Column(
            flowScope,
            {
              width: '100%',
              grow: 1,
              minHeight: 0,
              visual: fixed({ hit: HitMode.PassThroughSelf }),
            },
            CommentListPanel(flowScope, {
              store: props.discussionStore,
              overlay: props.overlay,
              width: props.width,
              height: () => {
                const topBar = Math.max(0, props.frame().top) + DYNAMIC_TOP_BAR_HEIGHT;
                const composerBar = discussionClosed()
                  ? Math.max(0, props.frame().bottom)
                  : DYNAMIC_COMPOSER_BAR_HEIGHT + Math.max(0, props.frame().bottom);
                return Math.max(120, props.viewportHeight() - topBar - composerBar);
              },
              narrow: () => true,
              coarse: props.coarse,
              palette,
              reduced: props.reduced,
              interactions: props.interactions,
              embedded: false,
              primary: true,
              showComposerBar: false,
              onListController: (ctrl) => {
                const native = ctrl.nativeController();
                if (native !== null) {
                  registerBodyScroll(native);
                }
              },
              pageHeader: (hdrScope) =>
                Column(
                  hdrScope,
                  { width: '100%', visual: fixed({ hit: HitMode.PassThroughSelf }) },
                  LimNode(
                    {
                      style: () => {
                        const pad = edgeMargin(props.width());
                        return {
                          display: t.Display.Flex,
                          flexDirection: t.FlexDirection.Column,
                          padding: {
                            top: t.LengthPercentage.length(12),
                            bottom: t.LengthPercentage.length(16),
                            left: t.LengthPercentage.length(pad),
                            right: t.LengthPercentage.length(pad),
                          },
                          size: { width: t.Dimension.percent(1), height: t.Dimension.auto() },
                        };
                      },
                      visual: () => ({
                        hit: HitMode.PassThroughSelf,
                        underlay: [
                          {
                            op: 'shape',
                            paint: { color: color4f(palette().bg), antiAlias: false },
                          },
                        ],
                      }),
                    },
                    renderBodySection(hdrScope, props, palette, bodyContentWidth, narrow),
                  ),
                  Divider(hdrScope, { palette }),
                ),
            }),
            Show({
              when: () => !discussionClosed(),
              children: (barScope) => renderNarrowComposerBar(barScope, props, palette),
            }),
          ),
      }),
    );
  };

  return LimNode(
    {
      style: () => ({
        position: t.Position.Absolute,
        inset: {
          left: t.LengthPercentageAuto.length(0),
          top: t.LengthPercentageAuto.length(0),
        },
        size: {
          width: t.Dimension.length(props.width()),
          height: t.Dimension.length(props.viewportHeight()),
        },
      }),
      visual: fixed({ hit: HitMode.PassThroughSelf }),
    },
    Show({
      when: isWide,
      children: renderWideLayout,
      fallback: renderNarrowLayout,
    }),
  );
}

export function mountDynamicDetailPage(
  scope: Scope,
  ctx: DynamicDetailPageContext,
  defaultTitle: string,
): MountedDynamicDetailPage {
  const dynamicStore = ctx.stores.dynamic;
  const discussionStore = ctx.stores.discussion;
  const overlay = ctx.stores.overlay;

  const syncAddress = (address: DynamicDetailPageAddress): void => {
    const snap = address.snapshot;
    const dynamicData = snap?.dynamicData ?? null;
    dynamicStore.sync(dynamicData, normalizeLoadFailure(address.loadFailure));
    discussionStore.sync(dynamicData?.discussion ?? snap?.commentsData ?? null);
  };

  syncAddress(untrack(ctx.address));

  const node = DynamicDetailView(scope, {
    width: () => ctx.address().w,
    viewportHeight: () => ctx.address().viewportHeight,
    frame: () => readDynamicDetailFrame(ctx.address()),
    coarse: () => ctx.address().coarse === true,
    dark: ctx.dark,
    reduced: ctx.reduced,
    defaultTitle,
    store: dynamicStore,
    discussionStore,
    overlay,
    interactions: ctx.interactions,
  });

  return {
    node,
    sync: syncAddress,
  };
}
