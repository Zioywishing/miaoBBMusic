/**
 * Shared dynamic feed card (`DynamicPostCard`) used across `Following` and `Space`,
 * plus shared attachment and forwarded-origin cards reused by `DynamicDetailView`.
 */

import { HitMode, taffy, type Color4f, type DrawOp, type VisualSpec } from '@lim/ui-core';
import {
  For,
  LimNode,
  Show,
  computed,
  fixed,
  readProp,
  signal,
  untrack,
  watch,
  type Accessor,
  type LimChild,
  type Prop,
  type Scope,
} from '@lim/signals-runtime';
import { A11yRole, useInteractive, type InteractionRegistry } from '@lim/signals-widgets';
import {
  Avatar,
  Column,
  CoverOverlayBadge,
  Icon,
  Image,
  RichText,
  Row,
  Text,
  ThumbnailStrip,
  type IconName,
  type RichLinkTarget,
} from '../../components';
import type {
  DynamicAttachmentProjection,
  DynamicOrigProjection,
  DynamicPostProjection,
  EmoteItemProjection,
} from '../../contracts/community';
import { observeNodeLayout } from '../../native/layoutMeasure';
import { bindCoverDecorSpec, type MediaCoverDecorSpec } from '../../native/mediaImage';
import type { AnchorBoxTuple } from '../../native/uiIntents';
import { HIT_TARGET_MIN, RADIUS, SPACING, color4f, type ThemePalette } from '../../theme/tokens';
import {
  formatCount,
  formatDurationMs,
  formatPlayCount,
  formatRelativeTime,
} from '../../utils/format';

export interface DynamicPostCardCallbacks {
  readonly onOpenAuthor: (mid: string) => void;
  readonly onOpenCard: (dynamicId: string) => void;
  readonly onOpenVideo: (dynamicId: string, orig?: boolean) => void;
  readonly onOpenImage: (dynamicId: string, index: number, orig?: boolean) => void;
  readonly onOpenRichLink: (dynamicId: string, urlIndex: number, orig?: boolean) => void;
  readonly onOpenVideoLink: (videoId: string) => void;
  readonly onOpenAttachment: (dynamicId: string, attachmentIndex: number, orig?: boolean) => void;
  readonly onOpenComments: (dynamicId: string) => void;
  readonly onToggleLike: (dynamicId: string, liked: boolean) => void;
  readonly onOpenMenu?:
    | ((post: DynamicPostProjection, anchor?: AnchorBoxTuple) => void)
    | undefined;
}

export interface DynamicPostCardProps {
  readonly post: Accessor<DynamicPostProjection>;
  readonly narrow: Accessor<boolean>;
  readonly coarse: Accessor<boolean>;
  readonly cardWidth?: Accessor<number> | undefined;
  readonly palette: Accessor<ThemePalette>;
  readonly reduced: Accessor<boolean>;
  readonly interactions: InteractionRegistry;
  readonly callbacks: DynamicPostCardCallbacks;
}

export interface DynamicAttachmentCardProps {
  readonly attachment: Accessor<DynamicAttachmentProjection>;
  readonly narrow: Accessor<boolean>;
  readonly nested?: boolean | undefined;
  readonly availableWidth?: Accessor<number> | undefined;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly onSelect: () => void;
}

export interface DynamicOrigCardProps {
  readonly orig: Accessor<DynamicOrigProjection>;
  readonly narrow: Accessor<boolean>;
  readonly availableWidth?: Accessor<number> | undefined;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly onOpenOrig?: (() => void) | undefined;
  readonly onOpenAuthor: (mid: string) => void;
  readonly onOpenImage: (index: number) => void;
  readonly onOpenAttachment: (attachmentIndex: number) => void;
  readonly onOpenRichLink: (urlIndex: number) => void;
  readonly onOpenVideoLink: (videoId: string) => void;
}

const COLLAPSED_MAX_LINES = 6;
const VIDEO_RATIO = 9 / 16;

export function resolveAccentInk(palette: ThemePalette): Color4f {
  return color4f(palette.dark ? palette.accent : '#bd335d');
}

/**
 * Shared height estimator for `DynamicPostCard` items inside `<VirtualList>`.
 */
export function estimateDynamicPostCardHeight(
  post: DynamicPostProjection,
  narrow: boolean,
): number {
  let height = narrow ? 116 : 122;
  if (post.title.trim().length > 0) height += 28;
  const textLen = post.text.trim().length;
  if (textLen > 0) {
    const lineCount = Math.min(6, Math.max(1, Math.ceil(textLen / (narrow ? 24 : 38))));
    height += lineCount * 22;
  }
  if (post.images.length > 0) {
    const rows = post.images.length === 1 ? 1 : Math.ceil(Math.min(post.images.length, 9) / 3);
    height += rows * (narrow ? 112 : 148) + 12;
  }
  for (let i = 0; i < post.attachments.length; i++) {
    const att = post.attachments[i]!;
    if (att.kind === 'video') {
      height += narrow ? 256 : 156;
    } else {
      height += narrow ? 92 : 118;
    }
  }
  if (post.orig !== null) {
    height += post.orig.deleted ? 64 : 144;
  }
  return height;
}

function resolveLiveColor(palette: ThemePalette): string {
  return palette.dark ? '#fb5a7a' : '#dc3545';
}

function attachmentKey(att: DynamicAttachmentProjection, index: number): string {
  switch (att.kind) {
    case 'video':
      return `v:${index}:${att.videoId}`;
    case 'live':
      return `l:${index}:${att.roomId}`;
    case 'pgc':
      return `p:${index}:${att.epId || att.seasonId}`;
  }
}

function attachmentTitle(att: DynamicAttachmentProjection): string {
  return (
    att.title.trim() || (att.kind === 'live' ? '直播间' : att.kind === 'pgc' ? '番剧' : '视频')
  );
}

function filterImageEmotes(emotes: readonly EmoteItemProjection[]): readonly EmoteItemProjection[] {
  return emotes.filter((e) => e.isText !== true && e.assetKey.trim().length > 0);
}

function attachmentMeta(att: DynamicAttachmentProjection): string {
  switch (att.kind) {
    case 'video': {
      const parts: string[] = [];
      if (att.durationMs > 0) {
        parts.push(formatDurationMs(att.durationMs));
      }
      const plays = formatPlayCount(att.playCount, {
        withUnit: true,
        trimZero: true,
        emptyOnZero: true,
      });
      if (plays.length > 0) parts.push(plays);
      const danmaku = att.danmakuCount ?? 0;
      if (Number.isFinite(danmaku) && danmaku > 0) {
        parts.push(`${formatCount(danmaku, { trimZero: true })}弹幕`);
      }
      return parts.join(' · ');
    }
    case 'live': {
      const parts: string[] = [att.liveStatus === 1 ? '直播中' : '已下播'];
      if (att.uname.trim().length > 0) parts.push(att.uname.trim());
      if (att.areaName.trim().length > 0) parts.push(att.areaName.trim());
      if (att.liveStatus === 1 && att.online > 0) {
        parts.push(`${formatCount(att.online, { trimZero: true })}人气`);
      }
      return parts.join(' · ');
    }
    case 'pgc': {
      const parts: string[] = [att.badge.trim() || '番剧'];
      if (att.subTitle.trim().length > 0) parts.push(att.subTitle.trim());
      return parts.join(' · ');
    }
  }
}

export function DynamicAttachmentCard(scope: Scope, props: DynamicAttachmentCardProps): LimChild {
  const t = taffy();
  const nested = props.nested === true;
  const measuredCardWidth = signal<number | null>(null);

  const interactive = useInteractive(scope, props.interactions, {
    onClick: () => props.onSelect(),
    trackPress: true,
    trackHover: true,
    pressInScroll: true,
    a11y: () => ({
      role: A11yRole.Button,
      label: attachmentTitle(props.attachment()),
    }),
  });

  const isStacked = computed(() => props.attachment().kind === 'video' && props.narrow());

  const coverMetrics = computed(() => {
    const att = props.attachment();
    const isNarrow = props.narrow();
    const stacked = isStacked();
    const pad = att.kind === 'video' ? 11 : isNarrow ? (nested ? 8 : 9) : 11;
    const gap = stacked ? 9 : att.kind === 'video' ? 14 : isNarrow ? (nested ? 9 : 10) : 14;
    let width: number;
    if (stacked) {
      const explicitAvail = props.availableWidth?.();
      const measured = measuredCardWidth();
      const cardW =
        explicitAvail !== undefined && Number.isFinite(explicitAvail) && explicitAvail > 0
          ? explicitAvail
          : measured !== null && Number.isFinite(measured) && measured >= 180
            ? measured
            : nested
              ? 298
              : 326;
      width = Math.max(120, Math.round(cardW - pad * 2));
    } else if (att.kind === 'video') {
      width = nested ? 176 : 216;
    } else {
      width = isNarrow ? (nested ? 96 : 108) : nested ? 136 : 160;
    }
    const height = Math.round(width * VIDEO_RATIO);
    return {
      width,
      height,
      pad,
      gap,
      radius: att.kind === 'video' ? 10 : 6,
      cardRadius: att.kind === 'video' ? RADIUS.thumb : 10,
    };
  });

  const mediaKey = computed(() => {
    const att = props.attachment();
    return att.kind === 'video' ? att.videoId.trim() : '';
  });

  const mediaTitle = computed(() => {
    const att = props.attachment();
    return att.kind === 'video' ? attachmentTitle(att) : '';
  });

  const coverBorderColor = computed(() =>
    props.palette().dark ? color4f('#ffffff', 20 / 255) : color4f('#0f172a', 20 / 255),
  );

  const coverDecor = computed<MediaCoverDecorSpec | null>(() => {
    const att = props.attachment();
    if (att.kind !== 'video') return null;
    return {
      borderColor: coverBorderColor(),
    };
  });

  bindCoverDecorSpec(
    scope,
    () => [mediaKey(), props.attachment().coverAsset.trim()],
    coverDecor,
    () => ({
      width: coverMetrics().width,
      height: coverMetrics().height,
      radius: coverMetrics().radius,
    }),
  );

  const cardVisual = (): VisualSpec => {
    const p = props.palette();
    const bg = nested ? p.surface : p.soft;
    const hovered = interactive.hovered();
    const radius = coverMetrics().cardRadius;
    const underlay: DrawOp[] = [
      {
        op: 'shape',
        paint: { color: color4f(hovered ? p.hover : bg), antiAlias: true },
      },
      {
        op: 'shape',
        geometry: { kind: 'SelfRRect', radius, inset: 0.5 },
        paint: {
          style: 'Stroke',
          strokeWidth: 1,
          color: color4f(p.line),
          antiAlias: true,
        },
      },
    ];
    return {
      shape: { kind: 'SelfRRect', radius },
      hit: HitMode.Auto,
      underlay,
      ...(interactive.pressed() ? { layer: { opacity: 0.88 } } : {}),
    };
  };

  const attachLayout =
    props.availableWidth === undefined
      ? (handle: Parameters<typeof observeNodeLayout>[0]) =>
          observeNodeLayout(handle, (box) => {
            if (box.width > 0 && Math.abs((measuredCardWidth() ?? 0) - box.width) > 0.5) {
              measuredCardWidth(box.width);
            }
          })
      : undefined;

  return LimNode(
    {
      style: () => {
        const m = coverMetrics();
        const stacked = isStacked();
        return {
          display: t.Display.Flex,
          flexDirection: stacked ? t.FlexDirection.Column : t.FlexDirection.Row,
          alignItems: stacked ? t.AlignItems.Stretch : t.AlignItems.Center,
          gap: {
            width: t.LengthPercentage.length(stacked ? 0 : m.gap),
            height: t.LengthPercentage.length(stacked ? m.gap : 0),
          },
          padding: {
            top: t.LengthPercentage.length(m.pad),
            bottom: t.LengthPercentage.length(m.pad),
            left: t.LengthPercentage.length(m.pad),
            right: t.LengthPercentage.length(m.pad),
          },
          size: { width: t.Dimension.percent(1), height: t.Dimension.auto() },
          minSize: { width: t.Dimension.length(0), height: t.Dimension.length(HIT_TARGET_MIN) },
        };
      },
      visual: cardVisual,
      attach: attachLayout !== undefined ? [interactive.attach, attachLayout] : interactive.attach,
    },
    LimNode(
      {
        style: () => {
          const m = coverMetrics();
          return {
            position: t.Position.Relative,
            display: t.Display.Flex,
            alignItems: t.AlignItems.Center,
            justifyContent: t.JustifyContent.Center,
            flexShrink: 0,
            size: {
              width: t.Dimension.length(m.width),
              height: t.Dimension.length(m.height),
            },
          };
        },
        visual: () => {
          const p = props.palette();
          const m = coverMetrics();
          return {
            shape: { kind: 'SelfRRect', radius: m.radius },
            hit: HitMode.IgnoreSubtree,
            underlay: [
              {
                op: 'shape',
                paint: { color: color4f(p.surfaceElevated), antiAlias: true },
              },
            ],
            overlay: [
              {
                op: 'shape',
                geometry: { kind: 'SelfRRect', radius: m.radius, inset: 0.5 },
                paint: {
                  style: 'Stroke',
                  strokeWidth: 1,
                  color: coverBorderColor(),
                  antiAlias: true,
                },
              },
            ],
          };
        },
      },
      Show({
        when: () => {
          const att = props.attachment();
          return att.kind === 'video' || att.coverAsset.trim().length > 0;
        },
        fallback: (fallbackScope) =>
          Icon(fallbackScope, {
            name: () => {
              const kind = props.attachment().kind;
              return kind === 'live' ? 'live' : kind === 'pgc' ? 'film' : 'play';
            },
            size: fixed(22),
            color: () => color4f(props.palette().tertiary),
          }),
        children: (imgScope) =>
          Image(imgScope, {
            assetKey: () => props.attachment().coverAsset.trim(),
            role: fixed('cover'),
            width: () => coverMetrics().width,
            height: () => coverMetrics().height,
            radius: () => coverMetrics().radius,
            fit: fixed('cover'),
            backdrop: () => color4f(props.palette().surfaceElevated),
            mediaKey,
            mediaTitle,
          }),
      }),
      Show({
        when: () => {
          const att = props.attachment();
          return att.kind === 'live' ? (att.liveStatus === 1 ? '直播中' : '已下播') : null;
        },
        children: (liveScope, label) =>
          CoverOverlayBadge(liveScope, {
            text: label,
            tone: () => {
              const att = props.attachment();
              return att.kind === 'live' && att.liveStatus === 1 ? 'danger' : 'dark';
            },
            dotColor: () => {
              const att = props.attachment();
              return att.kind === 'live' && att.liveStatus === 1
                ? '#ffffff'
                : props.palette().tertiary;
            },
            fontSize: fixed(10.5),
            position: { left: 5, top: 5 },
          }),
      }),
      Show({
        when: () => {
          const att = props.attachment();
          return att.kind === 'pgc' ? att.badge.trim() || '番剧' : null;
        },
        children: (pgcScope, label) =>
          CoverOverlayBadge(pgcScope, {
            text: label,
            tone: fixed('accent'),
            palette: props.palette,
            fontSize: fixed(10.5),
            position: { right: 5, top: 5 },
          }),
      }),
    ),
    Column(
      scope,
      {
        grow: 1,
        shrink: 1,
        minWidth: 0,
        gap: 6,
        justify: 'center',
        style: () =>
          isStacked() ? { flexGrow: 0, size: { width: t.Dimension.percent(1) } } : undefined,
        visual: fixed({ hit: HitMode.IgnoreSubtree }),
      },
      Text(scope, {
        text: () => attachmentTitle(props.attachment()),
        fontSize: fixed(14),
        fontWeight: fixed(550),
        lineHeight: fixed(14 * 1.42),
        color: () => color4f(props.palette().ink),
        maxLines: fixed(2),
        ellipsis: fixed(true),
      }),
      Show({
        when: () => {
          const m = attachmentMeta(props.attachment());
          return m.length > 0 ? m : null;
        },
        children: (metaScope, metaText) =>
          Row(
            metaScope,
            {
              align: 'center',
              gap: 6,
              minWidth: 0,
              visual: fixed({ hit: HitMode.IgnoreSubtree }),
            },
            Show({
              when: () => props.attachment().kind === 'live',
              children: () =>
                LimNode({
                  style: fixed({
                    flexShrink: 0,
                    size: { width: t.Dimension.length(6), height: t.Dimension.length(6) },
                  }),
                  visual: () => {
                    const att = props.attachment();
                    const on = att.kind === 'live' && att.liveStatus === 1;
                    return {
                      shape: { kind: 'SelfRRect', radius: 3 },
                      hit: HitMode.IgnoreSubtree,
                      content: [
                        {
                          op: 'shape',
                          paint: {
                            color: color4f(
                              on ? resolveLiveColor(props.palette()) : props.palette().tertiary,
                            ),
                            antiAlias: true,
                          },
                        },
                      ],
                    };
                  },
                }),
            }),
            Text(metaScope, {
              text: metaText,
              fontSize: fixed(12),
              lineHeight: fixed(12 * 1.4),
              color: () => color4f(props.palette().muted),
              maxLines: fixed(1),
              ellipsis: fixed(true),
              style: fixed({ flexShrink: 1, minSize: { width: t.Dimension.length(0) } }),
            }),
          ),
      }),
    ),
  );
}

export function DynamicOrigCard(scope: Scope, props: DynamicOrigCardProps): LimChild {
  const t = taffy();

  const cardInteractive =
    props.onOpenOrig !== undefined
      ? useInteractive(scope, props.interactions, {
          onClick: () => {
            if (!props.orig().deleted) {
              props.onOpenOrig?.();
            }
          },
          trackPress: true,
          trackHover: false,
          pressInScroll: true,
          a11y: () => ({
            role: A11yRole.Button,
            label: props.orig().authorName
              ? `查看 ${props.orig().authorName} 的原动态`
              : '查看原动态',
          }),
        })
      : null;

  const authorInteractive = useInteractive(scope, props.interactions, {
    onClick: () => {
      const mid = props.orig().authorMid.trim();
      if (mid.length > 0 && mid !== '0') {
        props.onOpenAuthor(mid);
      }
    },
    trackPress: true,
    trackHover: false,
    pressInScroll: true,
    a11y: () => ({
      role: A11yRole.Button,
      label: props.orig().authorName ? `@${props.orig().authorName}` : '原作者',
    }),
  });

  const handleLink = (target: RichLinkTarget): void => {
    switch (target.kind) {
      case 'mention':
        props.onOpenAuthor(target.mid);
        break;
      case 'video':
        props.onOpenVideoLink(target.videoId);
        break;
      case 'url':
        props.onOpenRichLink(target.urlIndex);
        break;
    }
  };

  const indexedAttachments = computed(() =>
    props.orig().attachments.map((att, index) => ({
      key: attachmentKey(att, index),
      index,
      att,
    })),
  );

  return LimNode(
    {
      style: fixed({
        display: t.Display.Flex,
        flexDirection: t.FlexDirection.Column,
        gap: { width: t.LengthPercentage.length(8), height: t.LengthPercentage.length(8) },
        padding: {
          top: t.LengthPercentage.length(12),
          bottom: t.LengthPercentage.length(12),
          left: t.LengthPercentage.length(14),
          right: t.LengthPercentage.length(14),
        },
        size: { width: t.Dimension.percent(1), height: t.Dimension.auto() },
        minSize: { width: t.Dimension.length(0) },
      }),
      visual: () => {
        const p = props.palette();
        const radius = RADIUS.thumb;
        return {
          shape: { kind: 'SelfRRect', radius },
          hit:
            cardInteractive !== null && !props.orig().deleted
              ? HitMode.Auto
              : HitMode.PassThroughSelf,
          underlay: [
            {
              op: 'shape',
              paint: { color: color4f(p.soft), antiAlias: true },
            },
            {
              op: 'shape',
              geometry: { kind: 'SelfRRect', radius, inset: 0.5 },
              paint: {
                style: 'Stroke',
                strokeWidth: 1,
                color: color4f(p.line),
                antiAlias: true,
              },
            },
          ],
          ...(cardInteractive !== null && cardInteractive.pressed()
            ? { layer: { opacity: 0.9 } }
            : {}),
        };
      },
      ...(cardInteractive !== null ? { attach: cardInteractive.attach } : {}),
    },
    Show({
      when: () => props.orig().deleted,
      children: (delScope) =>
        Text(delScope, {
          text: () => props.orig().deletedReason.trim() || '原动态已失效',
          fontSize: fixed(13.5),
          lineHeight: fixed(13.5 * 1.5),
          color: () => color4f(props.palette().muted),
        }),
      fallback: (bodyScope) =>
        Column(
          bodyScope,
          {
            width: '100%',
            minWidth: 0,
            gap: 8,
            visual: fixed({ hit: HitMode.PassThroughSelf }),
          },
          Show({
            when: () => {
              const name = props.orig().authorName.trim();
              return name.length > 0 ? name : null;
            },
            children: (authorScope, authorName) =>
              LimNode(
                {
                  style: fixed({
                    display: t.Display.Flex,
                    flexDirection: t.FlexDirection.Row,
                    alignItems: t.AlignItems.Center,
                    alignSelf: t.AlignItems.FlexStart,
                    minSize: {
                      width: t.Dimension.length(HIT_TARGET_MIN),
                      height: t.Dimension.length(HIT_TARGET_MIN),
                    },
                  }),
                  visual: fixed({ hit: HitMode.Auto }),
                  attach: authorInteractive.attach,
                },
                Text(authorScope, {
                  text: () => `@${authorName()}`,
                  fontSize: fixed(13.2),
                  fontWeight: fixed(600),
                  color: () => color4f(props.palette().ink),
                  maxLines: fixed(1),
                  ellipsis: fixed(true),
                }),
              ),
          }),
          Show({
            when: () => props.orig().text.trim().length > 0,
            children: (txtScope) =>
              RichText(txtScope, {
                text: () => props.orig().text,
                emotes: () => filterImageEmotes(props.orig().emotes),
                mentions: () => props.orig().mentions,
                fontSize: fixed(13.8),
                lineHeight: fixed(13.8 * 1.6),
                color: () => color4f(props.palette().secondary),
                linkColor: () => resolveAccentInk(props.palette()),
                videoColor: () => resolveAccentInk(props.palette()),
                interactions: props.interactions,
                onLinkClick: handleLink,
              }),
          }),
          Show({
            when: () => props.orig().images.length > 0,
            children: (imgScope) =>
              ThumbnailStrip(imgScope, {
                items: () => props.orig().images,
                mode: 'gallery',
                maxWidth: () => (props.narrow() ? 296 : 464),
                palette: props.palette,
                interactions: props.interactions,
                onSelect: (index) => props.onOpenImage(index),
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
                    narrow: props.narrow,
                    nested: true,
                    ...(props.availableWidth !== undefined
                      ? {
                          availableWidth: () => Math.max(120, props.availableWidth!() - 28),
                        }
                      : {}),
                    palette: props.palette,
                    interactions: props.interactions,
                    onSelect: () => props.onOpenAttachment(entry().index),
                  }),
              }),
          }),
        ),
    }),
  );
}

interface ActionStatButtonProps {
  readonly icon: Prop<IconName>;
  readonly label: Accessor<string>;
  readonly active?: Accessor<boolean> | undefined;
  readonly interactive: Prop<boolean>;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly a11yLabel: Prop<string>;
  readonly onClick?: (() => void) | undefined;
}

function ActionStatButton(scope: Scope, props: ActionStatButtonProps): LimChild {
  const t = taffy();
  const isInteractive = () => readProp(props.interactive);

  const hit = useInteractive(scope, props.interactions, {
    onClick: () => {
      if (isInteractive()) {
        props.onClick?.();
      }
    },
    trackPress: true,
    trackHover: true,
    pressInScroll: true,
    a11y: () => ({
      role: A11yRole.Button,
      label: readProp(props.a11yLabel),
      disabled: !isInteractive(),
      ...(props.active !== undefined ? { toggled: props.active(), selected: props.active() } : {}),
    }),
  });

  const fgColor = computed<Color4f>(() => {
    const p = props.palette();
    if (props.active?.() === true) return resolveAccentInk(p);
    return color4f(isInteractive() ? p.muted : p.tertiary);
  });

  return LimNode(
    {
      style: fixed({
        display: t.Display.Flex,
        flexDirection: t.FlexDirection.Row,
        alignItems: t.AlignItems.Center,
        justifyContent: t.JustifyContent.Center,
        flexShrink: 0,
        minSize: {
          width: t.Dimension.length(HIT_TARGET_MIN),
          height: t.Dimension.length(HIT_TARGET_MIN),
        },
      }),
      visual: () => ({
        hit: isInteractive() ? HitMode.Auto : HitMode.IgnoreSubtree,
        ...(isInteractive() && hit.pressed() ? { layer: { opacity: 0.72 } } : {}),
      }),
      attach: hit.attach,
    },
    LimNode(
      {
        style: fixed({
          display: t.Display.Flex,
          flexDirection: t.FlexDirection.Row,
          alignItems: t.AlignItems.Center,
          justifyContent: t.JustifyContent.Center,
          gap: { width: t.LengthPercentage.length(5), height: t.LengthPercentage.length(0) },
          size: { height: t.Dimension.length(34) },
          padding: {
            left: t.LengthPercentage.length(10),
            right: t.LengthPercentage.length(10),
          },
        }),
        visual: () => {
          const p = props.palette();
          const isActive = props.active?.() === true;
          const isHovered = isInteractive() && hit.hovered();
          const underlay: DrawOp[] = [];
          if (isActive) {
            underlay.push({
              op: 'shape',
              paint: { color: color4f(p.accent, p.dark ? 0.14 : 0.1), antiAlias: true },
            });
          } else if (isHovered) {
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
        name: props.icon,
        size: fixed(15.5),
        color: fgColor,
      }),
      Text(scope, {
        text: props.label,
        fontSize: fixed(12.8),
        fontWeight: () => (props.active?.() === true ? 600 : 400),
        color: () => {
          const p = props.palette();
          if (props.active?.() === true) return color4f(p.ink);
          return color4f(isInteractive() ? p.muted : p.tertiary);
        },
        maxLines: fixed(1),
      }),
    ),
  );
}

export function DynamicPostCard(scope: Scope, props: DynamicPostCardProps): LimChild {
  const t = taffy();

  const expanded = signal(false);
  const textExceeded = signal(false);
  const textLineCount = signal(0);

  watch(
    scope,
    () => props.post().id,
    () => {
      expanded(false);
      textExceeded(false);
      textLineCount(0);
    },
  );

  const cardInteractive = useInteractive(scope, props.interactions, {
    onClick: () => {
      const p = untrack(props.post);
      if (p.canOpenCard && p.id.length > 0) {
        props.callbacks.onOpenCard(p.id);
      }
    },
    trackPress: true,
    trackHover: true,
    pressInScroll: true,
    a11y: () => {
      const p = props.post();
      return {
        role: A11yRole.Button,
        label: p.title || p.authorName || '动态卡片',
      };
    },
  });

  const authorInteractive = useInteractive(scope, props.interactions, {
    onClick: () => {
      const mid = untrack(props.post).authorMid.trim();
      if (mid.length > 0 && mid !== '0') {
        props.callbacks.onOpenAuthor(mid);
      }
    },
    trackPress: true,
    trackHover: false,
    pressInScroll: true,
    a11y: () => ({
      role: A11yRole.Button,
      label: props.post().authorName ? `前往 ${props.post().authorName} 的空间` : '前往 UP 主空间',
    }),
  });

  const expandInteractive = useInteractive(scope, props.interactions, {
    onClick: () => {
      expanded(!untrack(expanded));
    },
    trackPress: true,
    trackHover: false,
    pressInScroll: true,
    a11y: () => ({
      role: A11yRole.Button,
      label: expanded() ? '收起正文' : '展开全文',
    }),
  });

  const readFullInteractive = useInteractive(scope, props.interactions, {
    onClick: () => {
      const p = untrack(props.post);
      if (p.id.length > 0) {
        props.callbacks.onOpenCard(p.id);
      }
    },
    trackPress: true,
    trackHover: false,
    pressInScroll: true,
    a11y: {
      role: A11yRole.Button,
      label: '阅读全文',
    },
  });

  const timeLabel = computed(() => {
    const p = props.post();
    const explicit = p.pubTimeLabel.trim();
    if (explicit.length > 0) return explicit;
    return formatRelativeTime(p.pubTs);
  });

  const displayTitle = computed(() => {
    const p = props.post();
    const title = p.title.trim();
    if (title.length === 0) return '';
    const firstVideo = p.attachments.find((att) => att.kind === 'video');
    if (firstVideo !== undefined && firstVideo.title.trim() === title) {
      return '';
    }
    return title;
  });

  const canToggleExpand = computed(() => {
    const p = props.post();
    if (p.hasFullArticle || p.text.trim().length === 0) return false;
    return (
      textExceeded() ||
      expanded() ||
      textLineCount() > COLLAPSED_MAX_LINES ||
      p.text.split('\n').length > COLLAPSED_MAX_LINES
    );
  });

  const indexedAttachments = computed(() =>
    props.post().attachments.map((att, index) => ({
      key: attachmentKey(att, index),
      index,
      att,
    })),
  );

  const indentLeft = computed(() => (props.narrow() ? 0 : 48));
  const contentInnerWidth =
    props.cardWidth !== undefined
      ? computed(() => {
          const padX = props.narrow() ? SPACING.lg : SPACING.xl;
          return Math.max(120, props.cardWidth!() - padX * 2 - indentLeft());
        })
      : undefined;

  const handleMainRichLink = (target: RichLinkTarget): void => {
    const id = untrack(props.post).id;
    switch (target.kind) {
      case 'mention':
        props.callbacks.onOpenAuthor(target.mid);
        break;
      case 'video':
        props.callbacks.onOpenVideoLink(target.videoId);
        break;
      case 'url':
        props.callbacks.onOpenRichLink(id, target.urlIndex, false);
        break;
    }
  };

  return LimNode(
    {
      style: () => {
        const padX = props.narrow() ? SPACING.lg : SPACING.xl;
        return {
          display: t.Display.Flex,
          flexDirection: t.FlexDirection.Column,
          gap: { width: t.LengthPercentage.length(0), height: t.LengthPercentage.length(10) },
          padding: {
            top: t.LengthPercentage.length(16),
            bottom: t.LengthPercentage.length(10),
            left: t.LengthPercentage.length(padX),
            right: t.LengthPercentage.length(padX),
          },
          size: { width: t.Dimension.percent(1), height: t.Dimension.auto() },
          minSize: { width: t.Dimension.length(0) },
        };
      },
      visual: () => {
        const p = props.palette();
        const canOpen = props.post().canOpenCard;
        return {
          shape: { kind: 'SelfRRect', radius: RADIUS.card },
          hit: canOpen ? HitMode.Auto : HitMode.PassThroughSelf,
          underlay: [
            {
              op: 'shape',
              paint: { color: color4f(p.surface), antiAlias: true },
            },
            {
              op: 'shape',
              geometry: { kind: 'SelfRRect', radius: RADIUS.card, inset: 0.5 },
              paint: {
                style: 'Stroke',
                strokeWidth: 1,
                color: color4f(p.line),
                antiAlias: true,
              },
            },
          ],
          ...(canOpen && cardInteractive.pressed() ? { layer: { opacity: 0.94 } } : {}),
        };
      },
      attach: cardInteractive.attach,
    },
    // Author row (0.4.0 single horizontal row: Avatar + Author · Time)
    Row(
      scope,
      {
        width: '100%',
        minWidth: 0,
        align: 'center',
        gap: 7,
        visual: fixed({ hit: HitMode.PassThroughSelf }),
      },
      LimNode(
        {
          style: fixed({
            display: t.Display.Flex,
            flexDirection: t.FlexDirection.Row,
            alignItems: t.AlignItems.Center,
            flexShrink: 1,
            gap: { width: t.LengthPercentage.length(11), height: t.LengthPercentage.length(0) },
            minSize: {
              width: t.Dimension.length(HIT_TARGET_MIN),
              height: t.Dimension.length(HIT_TARGET_MIN),
            },
          }),
          visual: () => ({
            hit: HitMode.Auto,
            ...(authorInteractive.pressed() ? { layer: { opacity: 0.78 } } : {}),
          }),
          attach: authorInteractive.attach,
        },
        Avatar(scope, {
          size: () => (props.narrow() ? 34 : 38),
          variant: fixed('creator'),
          assetKey: () => props.post().authorAvatarAsset,
          name: () => props.post().authorName,
          palette: props.palette,
        }),
        Text(scope, {
          text: () => props.post().authorName || '未知 UP 主',
          fontSize: fixed(14.4),
          fontWeight: fixed(600),
          color: () => color4f(props.palette().ink),
          maxLines: fixed(1),
          ellipsis: fixed(true),
          style: fixed({ flexShrink: 1, minSize: { width: t.Dimension.length(0) } }),
        }),
      ),
      Show({
        when: () => {
          const label = timeLabel();
          return label.length > 0 ? label : null;
        },
        children: (timeScope, label) =>
          Text(timeScope, {
            text: () => `· ${label()}`,
            fontSize: fixed(12.2),
            fontWeight: fixed(400),
            color: () => color4f(props.palette().muted),
            maxLines: fixed(1),
            style: fixed({ flexShrink: 0 }),
          }),
      }),
    ),
    // Content stack
    Column(
      scope,
      {
        width: '100%',
        minWidth: 0,
        gap: 10,
        padding: () => ({ left: indentLeft() }),
        visual: fixed({ hit: HitMode.PassThroughSelf }),
      },
      Show({
        when: () => {
          const title = displayTitle();
          return title.length > 0 ? title : null;
        },
        children: (titleScope, title) =>
          Text(titleScope, {
            text: title,
            fontSize: fixed(15.2),
            fontWeight: fixed(600),
            lineHeight: fixed(15.2 * 1.45),
            color: () => color4f(props.palette().ink),
            maxLines: fixed(2),
            ellipsis: fixed(true),
          }),
      }),
      Show({
        when: () => props.post().text.trim().length > 0,
        children: (richScope) =>
          Column(
            richScope,
            {
              width: '100%',
              minWidth: 0,
              gap: 4,
              visual: fixed({ hit: HitMode.PassThroughSelf }),
            },
            RichText(richScope, {
              text: () => props.post().text,
              emotes: () => filterImageEmotes(props.post().emotes),
              mentions: () => props.post().mentions,
              fontSize: fixed(14.4),
              lineHeight: fixed(14.4 * 1.62),
              maxLines: () => (expanded() ? undefined : COLLAPSED_MAX_LINES),
              ellipsis: () => !expanded(),
              color: () => color4f(props.palette().ink),
              linkColor: () => resolveAccentInk(props.palette()),
              videoColor: () => resolveAccentInk(props.palette()),
              interactions: props.interactions,
              onLinkClick: handleMainRichLink,
              onOverflowChange: (exceeded, lines) => {
                textExceeded(exceeded);
                textLineCount(lines);
              },
            }),
            Show({
              when: canToggleExpand,
              children: (toggleScope) =>
                LimNode(
                  {
                    style: fixed({
                      display: t.Display.Flex,
                      flexDirection: t.FlexDirection.Row,
                      alignItems: t.AlignItems.Center,
                      alignSelf: t.AlignItems.FlexStart,
                      gap: {
                        width: t.LengthPercentage.length(4),
                        height: t.LengthPercentage.length(0),
                      },
                      minSize: {
                        width: t.Dimension.length(HIT_TARGET_MIN),
                        height: t.Dimension.length(HIT_TARGET_MIN),
                      },
                    }),
                    visual: () => ({
                      hit: HitMode.Auto,
                      ...(expandInteractive.pressed() ? { layer: { opacity: 0.7 } } : {}),
                    }),
                    attach: expandInteractive.attach,
                  },
                  Text(toggleScope, {
                    text: () => (expanded() ? '收起' : '展开全文'),
                    fontSize: fixed(13),
                    fontWeight: fixed(500),
                    color: () => resolveAccentInk(props.palette()),
                    maxLines: fixed(1),
                  }),
                  Icon(toggleScope, {
                    name: () => (expanded() ? 'up' : 'down'),
                    size: fixed(14),
                    color: () => resolveAccentInk(props.palette()),
                  }),
                ),
            }),
          ),
      }),
      Show({
        when: () => props.post().hasFullArticle,
        children: (fullScope) =>
          LimNode(
            {
              style: fixed({
                display: t.Display.Flex,
                flexDirection: t.FlexDirection.Row,
                alignItems: t.AlignItems.Center,
                alignSelf: t.AlignItems.FlexStart,
                gap: {
                  width: t.LengthPercentage.length(5),
                  height: t.LengthPercentage.length(0),
                },
                minSize: {
                  width: t.Dimension.length(HIT_TARGET_MIN),
                  height: t.Dimension.length(HIT_TARGET_MIN),
                },
              }),
              visual: () => ({
                hit: HitMode.Auto,
                ...(readFullInteractive.pressed() ? { layer: { opacity: 0.7 } } : {}),
              }),
              attach: readFullInteractive.attach,
            },
            Icon(fullScope, {
              name: fixed('file-text'),
              size: fixed(14.5),
              color: () => color4f(props.palette().secondary),
            }),
            Text(fullScope, {
              text: fixed('阅读全文'),
              fontSize: fixed(13),
              fontWeight: fixed(500),
              color: () => color4f(props.palette().secondary),
              maxLines: fixed(1),
            }),
          ),
      }),
      Show({
        when: () => props.post().images.length > 0,
        children: (galleryScope) =>
          ThumbnailStrip(galleryScope, {
            items: () => props.post().images,
            mode: 'gallery',
            maxWidth: () => (props.narrow() ? 336 : 520),
            palette: props.palette,
            interactions: props.interactions,
            onSelect: (index) => props.callbacks.onOpenImage(props.post().id, index, false),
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
                narrow: props.narrow,
                nested: false,
                ...(contentInnerWidth !== undefined ? { availableWidth: contentInnerWidth } : {}),
                palette: props.palette,
                interactions: props.interactions,
                onSelect: () =>
                  props.callbacks.onOpenAttachment(props.post().id, entry().index, false),
              }),
          }),
      }),
      Show({
        when: () => props.post().orig,
        children: (origScope, origAcc) =>
          DynamicOrigCard(origScope, {
            orig: origAcc,
            narrow: props.narrow,
            ...(contentInnerWidth !== undefined ? { availableWidth: contentInnerWidth } : {}),
            palette: props.palette,
            interactions: props.interactions,
            onOpenAuthor: (mid) => props.callbacks.onOpenAuthor(mid),
            onOpenImage: (index) => props.callbacks.onOpenImage(props.post().id, index, true),
            onOpenAttachment: (index) =>
              props.callbacks.onOpenAttachment(props.post().id, index, true),
            onOpenRichLink: (urlIndex) =>
              props.callbacks.onOpenRichLink(props.post().id, urlIndex, true),
            onOpenVideoLink: (videoId) => props.callbacks.onOpenVideoLink(videoId),
          }),
      }),
    ),
    // Bottom 3-item action bar (like, comments, forward count; all >= 44dp hit targets)
    Row(
      scope,
      {
        width: '100%',
        align: 'center',
        gap: 6,
        padding: () => ({ left: indentLeft() }),
        visual: fixed({ hit: HitMode.PassThroughSelf }),
      },
      ActionStatButton(scope, {
        icon: fixed('thumb-up'),
        label: () => {
          const count = props.post().likeCount;
          return count > 0 ? formatCount(count, { trimZero: true }) : '赞';
        },
        active: () => props.post().liked,
        interactive: () => props.post().canLike,
        palette: props.palette,
        interactions: props.interactions,
        a11yLabel: () => (props.post().liked ? '取消点赞' : '点赞'),
        onClick: () => {
          const p = untrack(props.post);
          props.callbacks.onToggleLike(p.id, !p.liked);
        },
      }),
      ActionStatButton(scope, {
        icon: fixed('comment'),
        label: () => {
          const count = props.post().commentCount;
          return count > 0 ? formatCount(count, { trimZero: true }) : '评论';
        },
        interactive: () => props.post().canOpenComments,
        palette: props.palette,
        interactions: props.interactions,
        a11yLabel: fixed('查看评论'),
        onClick: () => {
          const p = untrack(props.post);
          props.callbacks.onOpenComments(p.id);
        },
      }),
      ActionStatButton(scope, {
        icon: fixed('repeat'),
        label: () => {
          const count = props.post().forwardCount;
          return count > 0 ? formatCount(count, { trimZero: true }) : '0';
        },
        interactive: fixed(false),
        palette: props.palette,
        interactions: props.interactions,
        a11yLabel: () => `转发 ${props.post().forwardCount}`,
      }),
    ),
  );
}
