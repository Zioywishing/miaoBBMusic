/**
 * Live room card primitive (`LiveRoomCard`) for the Live directory grid.
 *
 * Features a 16:9 `SelfRRect` cover with live status badge, area label, and TS-formatted
 * online count, paired with anchor avatar, title, and metadata below. Uses native
 * `createTactileScale` micro-motion and enforces >= 44 dp (`HIT_TARGET_MIN`) interactive areas.
 */

import {
  LimNode,
  Show,
  computed,
  fixed,
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import {
  ClipScope,
  HitMode,
  taffy,
  type DrawOp,
  type TaffyStyle,
  type TaffyStyleFull,
  type VisualSpec,
} from '@lim/ui-core';
import { A11yRole, useInteractive, type InteractionRegistry } from '@lim/signals-widgets';
import { Avatar, Column, CoverOverlayBadge, Image, Row, Text } from '../../components';
import type { LiveRoomCardItem } from '../../contracts/live';
import { createTactileScale } from '../../native/motion';
import { SCALE } from '../../theme/motion';
import { HIT_TARGET_MIN, RADIUS, TYPOGRAPHY, color4f, type ThemePalette } from '../../theme/tokens';
import { formatCount } from '../../utils/format';

export interface LiveRoomCardProps {
  readonly room: Accessor<LiveRoomCardItem>;
  readonly width: Accessor<number>;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly reduced: Accessor<boolean>;
  readonly onClick: () => void;
  readonly onAuthorClick?: (() => void) | undefined;
}

const COVER_RATIO = 9 / 16;
const TITLE_BLOCK_HEIGHT = 42;
const AUTHOR_ROW_HEIGHT = HIT_TARGET_MIN;
const CAPTION_GAP = 8;
const CAPTION_TOTAL_HEIGHT = CAPTION_GAP + TITLE_BLOCK_HEIGHT + AUTHOR_ROW_HEIGHT;
const AVATAR_SIZE = 28;
const LIVE_DOT_COLOR = '#ffffff';

/** Formats raw online count into Chinese compact display (e.g. `1.2万`, `520`). */
export function formatLiveOnlineCompact(online: number): string {
  if (!Number.isFinite(online) || online <= 0) return '0';
  return formatCount(Math.floor(online));
}

/** Formats raw online count with Chinese unit (`1.2万人气`). */
export function formatLiveOnline(online: number): string {
  return `${formatLiveOnlineCompact(online)}人气`;
}

/** Deterministic total height for `VirtualGrid` row layout (`16:9` cover + caption). */
export function computeLiveRoomCardHeight(cardWidth: number): number {
  const safeW = Number.isFinite(cardWidth) ? Math.max(1, cardWidth) : 1;
  return Math.max(HIT_TARGET_MIN, Math.ceil(safeW * COVER_RATIO + CAPTION_TOTAL_HEIGHT));
}

export function LiveRoomCard(scope: Scope, props: LiveRoomCardProps): LimChild {
  const t = taffy();

  const cardWidth = computed(() => {
    const w = props.width();
    return Number.isFinite(w) ? Math.max(1, w) : 1;
  });
  const coverHeight = computed(() => cardWidth() * COVER_RATIO);
  const coverRadius = computed(() => (cardWidth() >= 220 ? RADIUS.cover : RADIUS.thumb));
  const totalHeight = computed(() => computeLiveRoomCardHeight(cardWidth()));

  const onlineCompact = computed(() => formatLiveOnlineCompact(props.room().online));
  const metaLine = computed(() => {
    const cur = props.room();
    const onlineText = formatLiveOnline(cur.online);
    const area = cur.areaName.trim();
    return area.length > 0 ? `${onlineText} · ${area}` : onlineText;
  });

  const interactive = useInteractive(scope, props.interactions, {
    onClick: () => props.onClick(),
    trackPress: true,
    trackHover: true,
    pressInScroll: true,
    a11y: () => {
      const cur = props.room();
      return {
        role: A11yRole.Button,
        label: `${cur.title || '直播间'}，主播 ${cur.uname || '未知'}，${metaLine()}`,
      };
    },
  });

  const authorInteractive =
    props.onAuthorClick !== undefined
      ? useInteractive(scope, props.interactions, {
          onClick: () => props.onAuthorClick?.(),
          trackPress: true,
          trackHover: true,
          pressInScroll: true,
          a11y: () => ({
            role: A11yRole.Button,
            label: `前往主播 ${props.room().uname || '未知'} 的空间`,
          }),
        })
      : null;

  const tactileScale = createTactileScale(scope, {
    width: cardWidth,
    height: totalHeight,
    pressed: () => interactive.pressed(),
    hovered: () => interactive.hovered(),
    reduced: props.reduced,
    pressScale: SCALE.press,
    hoverScale: SCALE.hover,
  });

  const outerStyle = computed<TaffyStyleFull>(() => {
    const st = t.Style.default();
    st.display = t.Display.Flex;
    st.flexDirection = t.FlexDirection.Column;
    st.flexShrink = 0;
    st.size.width = t.Dimension.length(cardWidth());
    st.size.height = t.Dimension.length(totalHeight());
    st.minSize.height = t.Dimension.length(HIT_TARGET_MIN);
    return st;
  });

  const scaledBodyStyle = computed<TaffyStyleFull>(() => {
    const st = t.Style.default();
    st.display = t.Display.Flex;
    st.flexDirection = t.FlexDirection.Column;
    st.flexShrink = 0;
    st.size.width = t.Dimension.length(cardWidth());
    st.size.height = t.Dimension.length(totalHeight());
    return st;
  });

  const coverStyle = computed<TaffyStyleFull>(() => {
    const st = t.Style.default();
    st.display = t.Display.Flex;
    st.position = t.Position.Relative;
    st.flexShrink = 0;
    st.size.width = t.Dimension.length(cardWidth());
    st.size.height = t.Dimension.length(coverHeight());
    return st;
  });

  const coverVisual = (): VisualSpec => {
    const p = props.palette();
    const r = coverRadius();
    const underlay: DrawOp[] = [
      { op: 'shape', paint: { color: color4f(p.soft), antiAlias: true } },
    ];
    const overlay: DrawOp[] = [
      {
        op: 'shape',
        geometry: { kind: 'SelfRRect', radius: r, inset: 0.5 },
        paint: { style: 'Stroke', strokeWidth: 1, color: color4f(p.line), antiAlias: true },
      },
    ];
    return {
      shape: { kind: 'SelfRRect', radius: r },
      clip: ClipScope.Children,
      hit: HitMode.IgnoreSubtree,
      underlay,
      overlay,
    };
  };

  const authorRowStyle = computed<TaffyStyleFull>(() => {
    const st = t.Style.default();
    st.display = t.Display.Flex;
    st.flexDirection = t.FlexDirection.Row;
    st.alignItems = t.AlignItems.Center;
    st.gap.width = t.LengthPercentage.length(8);
    st.flexShrink = 0;
    st.size.width = t.Dimension.length(cardWidth());
    st.size.height = t.Dimension.length(AUTHOR_ROW_HEIGHT);
    st.minSize.height = t.Dimension.length(HIT_TARGET_MIN);
    return st;
  });

  const authorRowVisual = (): VisualSpec => ({
    hit: authorInteractive !== null ? HitMode.Auto : HitMode.PassThroughSelf,
    ...(authorInteractive !== null && authorInteractive.pressed()
      ? { layer: { opacity: 0.72 } }
      : {}),
  });

  return LimNode(
    {
      style: outerStyle,
      visual: fixed({ hit: HitMode.Auto }),
      attach: interactive.attach,
    },
    LimNode(
      {
        style: scaledBodyStyle,
        visual: () => ({
          hit: HitMode.PassThroughSelf,
          transform: tactileScale.handle,
        }),
      },
      LimNode(
        {
          style: coverStyle,
          visual: coverVisual,
        },
        Image(scope, {
          assetKey: () => props.room().coverAsset,
          role: fixed('cover'),
          width: cardWidth,
          height: coverHeight,
          radius: coverRadius,
          fit: fixed('cover'),
          backdrop: () => color4f(props.palette().soft),
        }),
        CoverOverlayBadge(scope, {
          text: () => (props.room().isLive ? '直播中' : '未开播'),
          tone: () => (props.room().isLive ? 'danger' : 'dark'),
          dotColor: () => (props.room().isLive ? LIVE_DOT_COLOR : null),
          position: { top: 8, left: 8 },
          palette: props.palette,
        }),
        Show({
          when: () => {
            const area = props.room().areaName.trim();
            return area.length > 0 ? area : null;
          },
          children: (areaScope, areaLabel) =>
            CoverOverlayBadge(areaScope, {
              text: areaLabel,
              tone: fixed('dark'),
              position: { bottom: 8, left: 8 },
            }),
        }),
        CoverOverlayBadge(scope, {
          text: onlineCompact,
          tone: fixed('dark'),
          position: { bottom: 8, right: 8 },
        }),
      ),
      Column(
        scope,
        {
          width: cardWidth,
          padding: { top: CAPTION_GAP },
          shrink: 0,
          visual: fixed({ hit: HitMode.PassThroughSelf }),
        },
        LimNode(
          {
            style: computed<TaffyStyle>(() => ({
              display: t.Display.Flex,
              flexDirection: t.FlexDirection.Column,
              justifyContent: t.JustifyContent.FlexStart,
              flexShrink: 0,
              size: {
                width: t.Dimension.length(cardWidth()),
                height: t.Dimension.length(TITLE_BLOCK_HEIGHT),
              },
            })),
            visual: fixed({ hit: HitMode.IgnoreSubtree }),
          },
          Text(scope, {
            text: () => props.room().title || '未命名直播间',
            fontSize: fixed(TYPOGRAPHY.label),
            fontWeight: fixed(500),
            lineHeight: fixed(20),
            color: () => color4f(props.palette().ink),
            maxLines: fixed(2),
            ellipsis: fixed(true),
          }),
        ),
        LimNode(
          {
            style: authorRowStyle,
            visual: authorRowVisual,
            ...(authorInteractive !== null ? { attach: authorInteractive.attach } : {}),
          },
          Avatar(scope, {
            size: fixed(AVATAR_SIZE),
            assetKey: () => props.room().faceAsset,
            name: () => props.room().uname,
            variant: fixed('creator'),
            palette: props.palette,
          }),
          Column(
            scope,
            {
              grow: 1,
              shrink: 1,
              minWidth: 0,
              gap: 1,
              visual: fixed({ hit: HitMode.IgnoreSubtree }),
            },
            Text(scope, {
              text: () => props.room().uname || '未知主播',
              fontSize: fixed(TYPOGRAPHY.micro),
              fontWeight: fixed(500),
              lineHeight: fixed(16),
              color: () => color4f(props.palette().secondary),
              maxLines: fixed(1),
              ellipsis: fixed(true),
            }),
            Row(
              scope,
              {
                align: 'center',
                gap: 4,
                visual: fixed({ hit: HitMode.IgnoreSubtree }),
              },
              Text(scope, {
                text: metaLine,
                fontSize: fixed(11),
                fontWeight: fixed(400),
                lineHeight: fixed(15),
                color: () => color4f(props.palette().muted),
                maxLines: fixed(1),
                ellipsis: fixed(true),
              }),
            ),
          ),
        ),
      ),
    ),
  );
}
