/**
 * Live room card primitive (`LiveRoomCard`) for the Live directory.
 *
 * Restores exact `0.4.0` (`6d8dfca:src/social_ui.rs:3658-3703`) presentation:
 * - Mobile (`viewportWidth <= 600`): compact 1-column horizontal left-cover (`104`/`120` dp
 *   16:9, radius 8) / right-info card with 2-line title, anchor name, and live dot + online · area.
 * - Tablet / desktop (`viewportWidth > 600`): clean 16:9 cover (radius 12) above title,
 *   anchor name, and live dot + online · area (zero extra corner badges or avatars).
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
import { Column, Image, Row, Text } from '../../components';
import type { LiveRoomCardItem } from '../../contracts/live';
import { createTactileScale } from '../../native/motion';
import { SCALE } from '../../theme/motion';
import { HIT_TARGET_MIN, TYPOGRAPHY, color4f, type ThemePalette } from '../../theme/tokens';
import { formatCount } from '../../utils/format';

export const LIVE_ROOM_MOBILE_BREAKPOINT = 600;

export interface LiveRoomCardProps {
  readonly room: Accessor<LiveRoomCardItem>;
  readonly width: Accessor<number>;
  readonly viewportWidth?: Accessor<number> | undefined;
  readonly horizontal?: Accessor<boolean> | undefined;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly reduced: Accessor<boolean>;
  readonly onClick: () => void;
  readonly onAuthorClick?: (() => void) | undefined;
}

const COVER_RATIO = 9 / 16;
const HORIZONTAL_TEXT_BUDGET = 80;
const VERTICAL_GAP = 10;
const VERTICAL_TEXT_BUDGET = 82;
const LIVE_DOT_SIZE = 6;
const LIVE_DOT_LIGHT = '#dc3545';
const LIVE_DOT_DARK = '#fb5a7a';

/** Formats raw online count into Chinese compact display (e.g. `1.2万`, `520`). */
export function formatLiveOnlineCompact(online: number): string {
  if (!Number.isFinite(online) || online <= 0) return '0';
  return formatCount(Math.floor(online));
}

/** Formats raw online count with Chinese unit (`1.2万人气`). */
export function formatLiveOnline(online: number): string {
  return `${formatLiveOnlineCompact(online)}人气`;
}

/** Resolves 0.4.0 cover width (`104` for `<= 360`, `120` for `<= 600`, full `cardWidth` on wide). */
export function computeLiveRoomCoverWidth(cardWidth: number, viewportWidth?: number): number {
  const safeW = Number.isFinite(cardWidth) ? Math.max(1, cardWidth) : 1;
  if (viewportWidth !== undefined && Number.isFinite(viewportWidth)) {
    if (viewportWidth <= LIVE_ROOM_MOBILE_BREAKPOINT) {
      return Math.min(safeW, viewportWidth <= 360 ? 104 : 120);
    }
  }
  return safeW;
}

/** Deterministic total height for `VirtualGrid` row layout (`0.4.0` horizontal mobile / vertical wide). */
export function computeLiveRoomCardHeight(cardWidth: number, viewportWidth?: number): number {
  const safeW = Number.isFinite(cardWidth) ? Math.max(1, cardWidth) : 1;
  const isMobile =
    viewportWidth !== undefined &&
    Number.isFinite(viewportWidth) &&
    viewportWidth <= LIVE_ROOM_MOBILE_BREAKPOINT;
  if (isMobile) {
    const coverH = computeLiveRoomCoverWidth(safeW, viewportWidth) * COVER_RATIO;
    return Math.max(HIT_TARGET_MIN, Math.ceil(Math.max(coverH, HORIZONTAL_TEXT_BUDGET)));
  }
  return Math.max(
    HIT_TARGET_MIN,
    Math.ceil(safeW * COVER_RATIO + VERTICAL_GAP + VERTICAL_TEXT_BUDGET),
  );
}

export function LiveRoomCard(scope: Scope, props: LiveRoomCardProps): LimChild {
  const t = taffy();

  const cardWidth = computed(() => {
    const w = props.width();
    return Number.isFinite(w) ? Math.max(1, w) : 1;
  });
  const viewportWidth = computed(() => {
    if (props.viewportWidth !== undefined) {
      const vp = props.viewportWidth();
      return Number.isFinite(vp) && vp > 0 ? vp : cardWidth();
    }
    return undefined;
  });
  const isHorizontal = computed(() => {
    if (props.horizontal !== undefined) return props.horizontal();
    const vp = viewportWidth();
    return vp !== undefined && vp <= LIVE_ROOM_MOBILE_BREAKPOINT;
  });
  const coverWidth = computed(() => {
    if (!isHorizontal()) return cardWidth();
    const vp = viewportWidth() ?? cardWidth();
    return Math.min(cardWidth(), vp <= 360 ? 104 : 120);
  });
  const coverHeight = computed(() => coverWidth() * COVER_RATIO);
  const coverGap = computed(() => {
    if (!isHorizontal()) return VERTICAL_GAP;
    const vp = viewportWidth() ?? cardWidth();
    return vp <= 360 ? 10 : 12;
  });
  const coverRadius = computed(() => (isHorizontal() ? 8 : 12));
  const totalHeight = computed(() =>
    isHorizontal()
      ? Math.max(HIT_TARGET_MIN, Math.ceil(Math.max(coverHeight(), HORIZONTAL_TEXT_BUDGET)))
      : Math.max(HIT_TARGET_MIN, Math.ceil(coverHeight() + VERTICAL_GAP + VERTICAL_TEXT_BUDGET)),
  );

  const onlineText = computed(() => formatLiveOnline(props.room().online));
  const areaLabel = computed(() => {
    const area = props.room().areaName.trim();
    return area.length > 0 ? area : null;
  });
  const metaLine = computed(() => {
    const area = areaLabel();
    return area !== null ? `${onlineText()} · ${area}` : onlineText();
  });
  const liveDotHex = computed(() => {
    const p = props.palette();
    if (!props.room().isLive) return p.tertiary;
    return p.dark ? LIVE_DOT_DARK : LIVE_DOT_LIGHT;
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
    const horiz = isHorizontal();
    const gap = coverGap();
    st.display = t.Display.Flex;
    st.flexDirection = horiz ? t.FlexDirection.Row : t.FlexDirection.Column;
    st.alignItems = t.AlignItems.FlexStart;
    if (horiz) {
      st.gap.width = t.LengthPercentage.length(gap);
    } else {
      st.gap.height = t.LengthPercentage.length(gap);
    }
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
    st.size.width = t.Dimension.length(coverWidth());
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

  const infoWidth = computed(() =>
    isHorizontal() ? Math.max(1, cardWidth() - coverWidth() - coverGap()) : cardWidth(),
  );

  const authorHitStyle = computed<TaffyStyleFull>(() => {
    const st = t.Style.default();
    st.display = t.Display.Flex;
    st.flexDirection = t.FlexDirection.Row;
    st.alignItems = t.AlignItems.Center;
    st.flexShrink = 0;
    st.size.width = t.Dimension.length(infoWidth());
    return st;
  });

  const authorHitVisual = (): VisualSpec => ({
    hit: authorInteractive !== null ? HitMode.Auto : HitMode.IgnoreSubtree,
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
          width: coverWidth,
          height: coverHeight,
          radius: coverRadius,
          fit: fixed('cover'),
          backdrop: () => color4f(props.palette().soft),
        }),
      ),
      Column(
        scope,
        {
          width: infoWidth,
          gap: 4,
          shrink: 1,
          minWidth: 0,
          visual: fixed({ hit: HitMode.PassThroughSelf }),
        },
        Text(scope, {
          text: () => props.room().title || '未命名直播间',
          fontSize: fixed(TYPOGRAPHY.label),
          fontWeight: fixed(500),
          lineHeight: fixed(19.6),
          color: () => color4f(props.palette().ink),
          maxLines: fixed(2),
          ellipsis: fixed(true),
        }),
        LimNode(
          {
            style: authorHitStyle,
            visual: authorHitVisual,
            ...(authorInteractive !== null ? { attach: authorInteractive.attach } : {}),
          },
          Text(scope, {
            text: () => props.room().uname || '未知主播',
            fontSize: () => (isHorizontal() ? TYPOGRAPHY.micro : TYPOGRAPHY.caption),
            fontWeight: fixed(400),
            lineHeight: () => (isHorizontal() ? 16.2 : 17.55),
            color: () => color4f(props.palette().muted),
            maxLines: fixed(1),
            ellipsis: fixed(true),
          }),
        ),
        Row(
          scope,
          {
            width: infoWidth,
            height: 16.2,
            align: 'center',
            gap: 6,
            shrink: 0,
            visual: fixed({ hit: HitMode.IgnoreSubtree }),
          },
          LimNode({
            style: fixed<TaffyStyle>({
              flexShrink: 0,
              size: {
                width: t.Dimension.length(LIVE_DOT_SIZE),
                height: t.Dimension.length(LIVE_DOT_SIZE),
              },
            }),
            visual: () => ({
              shape: { kind: 'SelfRRect', radius: LIVE_DOT_SIZE * 0.5 },
              hit: HitMode.IgnoreSubtree,
              content: [{ op: 'shape', paint: { color: color4f(liveDotHex()), antiAlias: true } }],
            }),
          }),
          Text(scope, {
            text: onlineText,
            fontSize: fixed(TYPOGRAPHY.micro),
            fontWeight: fixed(400),
            lineHeight: fixed(16.2),
            color: () => color4f(props.palette().muted),
            maxLines: fixed(1),
            style: fixed({ flexShrink: 0 }),
          }),
          Show({
            when: areaLabel,
            children: (areaScope, areaText) =>
              Row(
                areaScope,
                {
                  align: 'center',
                  gap: 6,
                  shrink: 1,
                  minWidth: 0,
                  visual: fixed({ hit: HitMode.IgnoreSubtree }),
                },
                Text(areaScope, {
                  text: fixed('·'),
                  fontSize: fixed(TYPOGRAPHY.micro),
                  fontWeight: fixed(400),
                  lineHeight: fixed(16.2),
                  color: () => color4f(props.palette().tertiary),
                  maxLines: fixed(1),
                  style: fixed({ flexShrink: 0 }),
                }),
                Text(areaScope, {
                  text: areaText,
                  fontSize: fixed(TYPOGRAPHY.micro),
                  fontWeight: fixed(400),
                  lineHeight: fixed(16.2),
                  color: () => color4f(props.palette().muted),
                  maxLines: fixed(1),
                  ellipsis: fixed(true),
                  style: fixed({ flexShrink: 1 }),
                }),
              ),
          }),
        ),
      ),
    ),
  );
}
