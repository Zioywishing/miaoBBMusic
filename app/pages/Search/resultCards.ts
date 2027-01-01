/**
 * Search result cards (UP creator, Bangumi/Film-TV PGC, Live room) and responsive grid metrics.
 *
 * Strictly uses Taffy Flex/Grid + `NodeShape::SelfRRect`, reuses shared primitives
 * (`CoverOverlayBadge`, `PillButton`, `Avatar`, `Image`, `VideoCard` height math), and forwards
 * `mediaKey` for shared cover hero transitions.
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
  type Color4f,
  type DrawOp,
  type NodeShape,
  type TaffyStyle,
  type VisualSpec,
} from '@lim/ui-core';
import { A11yRole, useInteractive, type InteractionRegistry } from '@lim/signals-widgets';
import {
  Avatar,
  Column,
  Flex,
  Icon,
  Image,
  PillButton,
  Row,
  Text,
  computeVideoCardHeight,
} from '../../components';
import type { SearchTabId } from '../../contracts/search';
import { createTactileScale } from '../../native/motion';
import type {
  SearchLiveItemView,
  SearchPgcItemView,
  SearchUserItemView,
} from '../../stores/search';
import { SCALE } from '../../theme/motion';
import {
  NARROW_BREAKPOINT,
  TYPOGRAPHY,
  WIDE_BREAKPOINT,
  color4f,
  type ThemePalette,
} from '../../theme/tokens';

export const SEARCH_LIVE_RED_DARK = '#fb5a7a';
export const SEARCH_LIVE_RED_LIGHT = '#dc3545';
export const SEARCH_USER_TWO_COL_BREAKPOINT = 719;
export const SEARCH_LIVE_MOBILE_BREAKPOINT = 600;
export const SEARCH_PGC_SINGLE_COL_BREAKPOINT = 680;
export const SEARCH_PGC_AUTO_FILL_MAX = 1023;

export interface SearchGridMetrics {
  readonly columns: number;
  readonly cardWidth: number;
  readonly columnGap: number;
  readonly rowGap: number;
}

export interface SearchVideoGridMetrics extends SearchGridMetrics {
  readonly rowHeight: number;
}

export interface SearchPgcPosterDims {
  readonly pad: number;
  readonly posterWidth: number;
  readonly posterHeight: number;
  readonly gap: number;
}

/** Responsive video grid metrics aligned 1:1 with `src/tiles.rs::Grid::new` (2/4/5 columns). */
export function computeSearchVideoGridMetrics(
  viewportWidth: number,
  contentWidth: number,
): SearchVideoGridMetrics {
  const safeVp = Number.isFinite(viewportWidth) ? Math.max(1, viewportWidth) : 390;
  const safeW = Number.isFinite(contentWidth) ? Math.max(1, contentWidth) : 358;
  const mobile = safeVp <= NARROW_BREAKPOINT;
  const columnGap = mobile ? 12 : 16;
  const rowGap = mobile ? 20 : 24;
  const maxCols = mobile ? 2 : safeVp < WIDE_BREAKPOINT ? 4 : 5;
  const columns =
    mobile && safeW >= 268
      ? 2
      : Math.max(1, Math.min(maxCols, Math.floor((safeW + columnGap) / (196 + columnGap))));
  const cardWidth = Math.max(1, (safeW - columnGap * (columns - 1)) / columns);
  return { columns, cardWidth, columnGap, rowGap, rowHeight: computeVideoCardHeight(cardWidth) };
}

/** Responsive non-video grid metrics aligned 1:1 with `src/search_ui.rs::Grid::new`. */
export function computeSearchResultGridMetrics(
  tab: Exclude<SearchTabId, 'video'>,
  viewportWidth: number,
  contentWidth: number,
): SearchGridMetrics {
  const safeVp = Number.isFinite(viewportWidth) ? Math.max(1, viewportWidth) : 390;
  const safeW = Number.isFinite(contentWidth) ? Math.max(1, contentWidth) : 358;
  const fill = (min: number, gap: number): number =>
    Math.max(1, Math.floor((safeW + gap) / (min + gap)));

  let columns: number;
  let columnGap: number;
  let rowGap: number;

  if (tab === 'user') {
    columns = safeVp <= SEARCH_USER_TWO_COL_BREAKPOINT ? 1 : 2;
    columnGap = 12;
    rowGap = 12;
  } else if (tab === 'live') {
    if (safeVp <= SEARCH_LIVE_MOBILE_BREAKPOINT) {
      columns = 1;
      columnGap = 16;
      rowGap = 16;
    } else {
      columns = fill(248, 18);
      columnGap = 18;
      rowGap = 24;
    }
  } else if (safeVp <= SEARCH_PGC_SINGLE_COL_BREAKPOINT) {
    columns = 1;
    columnGap = 12;
    rowGap = 12;
  } else if (safeVp <= SEARCH_PGC_AUTO_FILL_MAX) {
    columns = fill(336, 13.6);
    columnGap = 13.6;
    rowGap = 13.6;
  } else {
    columns = 2;
    columnGap = 15.2;
    rowGap = 15.2;
  }

  const cardWidth = Math.max(1, (safeW - columnGap * (columns - 1)) / columns);
  return { columns, cardWidth, columnGap, rowGap };
}

export function searchPgcPosterDims(viewportWidth: number): SearchPgcPosterDims {
  if (viewportWidth <= 420) {
    return { pad: 12.2, posterWidth: 72, posterHeight: 96, gap: 12 };
  }
  return { pad: 14.6, posterWidth: 88, posterHeight: 117, gap: 15.2 };
}

export function estimateSearchUserRowHeight(viewportWidth: number): number {
  const padY = viewportWidth <= 420 ? 14.6 : 16.2;
  return Math.ceil(padY * 2 + 14.72 * 1.5 + 12.48 * 1.45 + 11.84 * 1.5 + 6.4);
}

export function estimateSearchPgcRowHeight(
  items: readonly SearchPgcItemView[],
  cardWidth: number,
  viewportWidth: number,
): number {
  const compact = viewportWidth <= 420;
  const { pad, posterWidth, posterHeight, gap } = searchPgcPosterDims(viewportWidth);
  const bodyW = Math.max(80, cardWidth - pad * 2 - posterWidth - gap);
  let maxH = pad * 2 + posterHeight;

  for (let i = 0; i < items.length; i++) {
    const item = items[i]!;
    const titleFont = compact ? 14 : 15;
    const scoreReserve = item.scoreValue.length > 0 ? 54 : 0;
    const titleLines =
      item.title.length * titleFont * 0.82 > Math.max(40, bodyW - scoreReserve) ? 2 : 1;
    let body = Math.max(titleLines * titleFont * 1.4, scoreReserve > 0 ? 22 : 0);
    if (item.meta.length > 0) body += 5.6 + 17.4;
    if (item.indexShowText.length > 0 || item.badgeLabel.length > 0) {
      body += 5.6 + (item.badgeLabel.length > 0 ? 19.4 : 18);
    }
    if (item.desc.trim().length > 0) {
      const descLines = compact ? 1 : item.desc.length * 12.48 * 0.8 > bodyW ? 2 : 1;
      body += 5.6 + descLines * 12.48 * 1.5;
    }
    maxH = Math.max(maxH, Math.ceil(pad * 2 + Math.max(posterHeight, body)));
  }
  return maxH;
}

export function estimateSearchLiveRowHeight(cardWidth: number, viewportWidth: number): number {
  const mobile = viewportWidth <= SEARCH_LIVE_MOBILE_BREAKPOINT;
  const coverW = viewportWidth <= 360 ? 104 : mobile ? 120 : cardWidth;
  const coverH = Math.round((coverW * 9) / 16);
  const gap = viewportWidth <= 360 ? 10 : mobile ? 12 : 10;
  const textH = 14 * 1.45 * 2 + 4 + 13 * 1.5 + 4 + 12 * 1.4;
  return Math.ceil(mobile ? Math.max(coverH, textH) : coverH + gap + textH);
}

function liveIndicatorHex(dark: boolean): string {
  return dark ? SEARCH_LIVE_RED_DARK : SEARCH_LIVE_RED_LIGHT;
}

function roundedPanelVisual(opts: {
  readonly radius: number;
  readonly fillColor: Color4f;
  readonly borderColor?: Color4f | undefined;
  readonly hit: NonNullable<VisualSpec['hit']>;
  readonly pressed?: boolean | undefined;
  readonly transform?: VisualSpec['transform'];
  readonly clip?: VisualSpec['clip'];
}): VisualSpec {
  const shape: NodeShape =
    opts.radius > 0 ? { kind: 'SelfRRect', radius: opts.radius } : { kind: 'SelfBox' };
  const underlay: DrawOp[] = [{ op: 'shape', paint: { color: opts.fillColor, antiAlias: true } }];
  if (opts.borderColor !== undefined) {
    underlay.push({
      op: 'shape',
      geometry: { kind: 'SelfRRect', radius: Math.max(0, opts.radius), inset: 0.5 },
      paint: { style: 'Stroke', strokeWidth: 1, color: opts.borderColor, antiAlias: true },
    });
  }
  return {
    shape,
    hit: opts.hit,
    ...(opts.clip !== undefined ? { clip: opts.clip } : {}),
    ...(opts.transform !== undefined ? { transform: opts.transform } : {}),
    underlay,
    ...(opts.pressed ? { layer: { opacity: 0.88 } } : {}),
  };
}

// ---------------------------------------------------------------------------
// 1. SearchUserCard
// ---------------------------------------------------------------------------

export interface SearchUserCardProps {
  readonly user: Accessor<SearchUserItemView>;
  readonly viewportWidth: Accessor<number>;
  readonly coarse?: Accessor<boolean> | undefined;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly reduced: Accessor<boolean>;
  readonly onOpen: () => void;
  readonly onToggleFollow: () => void;
}

function formatUserStats(user: SearchUserItemView): string {
  const fans = user.fansLabel.trim();
  const videos = user.videosLabel.trim();
  return fans.length > 0 && videos.length > 0 ? `${fans} · ${videos}` : fans || videos;
}

export function SearchUserCard(scope: Scope, props: SearchUserCardProps): LimChild {
  const t = taffy();
  const isSmall = computed(() => props.viewportWidth() <= 420);
  const isMobile = computed(() => props.viewportWidth() <= SEARCH_LIVE_MOBILE_BREAKPOINT);
  const avatarSize = computed(() => (isSmall() ? 42.4 : 48));
  const followButtonHeight = computed(() => (isMobile() || props.coarse?.() === true ? 40 : 36));

  const cardInteractive = useInteractive(scope, props.interactions, {
    onClick: () => props.onOpen(),
    trackPress: true,
    trackHover: true,
    pressInScroll: true,
    a11y: () => {
      const u = props.user();
      return { role: A11yRole.Button, label: u.name, description: formatUserStats(u) };
    },
  });

  return Row(
    scope,
    {
      width: '100%',
      align: 'center',
      shrink: 0,
      gap: () => (isSmall() ? 11.2 : 14.4),
      padding: () => {
        const small = isSmall();
        const h = small ? 14.6 : 17.8;
        const v = small ? 14.6 : 16.2;
        return { top: v, right: h, bottom: v, left: h };
      },
      visual: (): VisualSpec => {
        const p = props.palette();
        const hovered = !props.reduced() && cardInteractive.hovered();
        return roundedPanelVisual({
          radius: 12,
          fillColor: color4f(hovered ? p.hover : p.surface),
          borderColor: color4f(hovered ? p.strong : p.line),
          hit: HitMode.Auto,
          pressed: cardInteractive.pressed(),
        });
      },
      attach: cardInteractive.attach,
    },
    Avatar(scope, {
      size: avatarSize,
      assetKey: () => props.user().avatarAsset,
      variant: fixed('creator'),
      name: () => props.user().name,
      palette: props.palette,
    }),
    Column(
      scope,
      { grow: 1, shrink: 1, minWidth: 0, gap: 3.2, visual: fixed({ hit: HitMode.IgnoreSubtree }) },
      Row(
        scope,
        { width: '100%', align: 'center', gap: 7.2, visual: fixed({ hit: HitMode.IgnoreSubtree }) },
        Text(scope, {
          text: () => props.user().name,
          fontSize: fixed(14.72),
          fontWeight: fixed(600),
          lineHeight: fixed(14.72 * 1.5),
          color: () => color4f(props.palette().ink),
          maxLines: fixed(1),
          ellipsis: fixed(true),
          style: fixed({ flexShrink: 1, minSize: { width: t.Dimension.length(0) } }),
        }),
        Show({
          when: () => props.user().isLive,
          children: (liveScope) =>
            Row(
              liveScope,
              {
                align: 'center',
                gap: 4.8,
                shrink: 0,
                padding: { top: 1.6, right: 7.2, bottom: 1.6, left: 7.2 },
                visual: (): VisualSpec =>
                  roundedPanelVisual({
                    radius: 9999,
                    fillColor: color4f(props.palette().soft),
                    hit: HitMode.IgnoreSubtree,
                  }),
              },
              LimNode({
                style: fixed<TaffyStyle>({
                  flexShrink: 0,
                  size: { width: t.Dimension.length(6), height: t.Dimension.length(6) },
                }),
                visual: (): VisualSpec => ({
                  shape: { kind: 'SelfRRect', radius: 3 },
                  hit: HitMode.IgnoreSubtree,
                  content: [
                    {
                      op: 'shape',
                      paint: {
                        color: color4f(liveIndicatorHex(props.palette().dark)),
                        antiAlias: true,
                      },
                    },
                  ],
                }),
              }),
              Text(liveScope, {
                text: fixed('直播中'),
                fontSize: fixed(11.2),
                fontWeight: fixed(500),
                lineHeight: fixed(11.2 * 1.5),
                color: () => color4f(props.palette().ink),
                maxLines: fixed(1),
              }),
            ),
        }),
      ),
      Text(scope, {
        text: () => props.user().bioText,
        fontSize: fixed(12.48),
        lineHeight: fixed(12.48 * 1.45),
        color: () => color4f(props.palette().muted),
        maxLines: fixed(1),
        ellipsis: fixed(true),
      }),
      Text(scope, {
        text: () => formatUserStats(props.user()),
        fontSize: fixed(11.84),
        lineHeight: fixed(11.84 * 1.5),
        color: () => color4f(props.palette().muted),
        maxLines: fixed(1),
        ellipsis: fixed(true),
      }),
    ),
    PillButton(scope, {
      label: () => {
        const u = props.user();
        return u.followPending ? u.busyText : u.followLabel;
      },
      leadingIcon: () => {
        const u = props.user();
        return u.followPending ? null : u.following ? 'user-check' : 'user-plus';
      },
      variant: () => (props.user().following ? 'soft' : 'filled'),
      disabled: () => props.user().followPending,
      height: followButtonHeight,
      minWidth: () => (isSmall() ? 70 : 76),
      paddingX: () => (isSmall() ? 10.5 : 13.5),
      fontSize: () => (isSmall() ? 12.16 : 12.48),
      fontWeight: () => (props.user().following ? 500 : 550),
      a11yLabel: () => `${props.user().followLabel} ${props.user().name}`,
      palette: props.palette,
      reduced: props.reduced,
      interactions: props.interactions,
      pressInScroll: true,
      onClick: () => {
        if (!props.user().followPending) props.onToggleFollow();
      },
    }),
  );
}

// ---------------------------------------------------------------------------
// 2. SearchPgcCard (Bangumi & Film/TV)
// ---------------------------------------------------------------------------

export interface SearchPgcCardProps {
  readonly item: Accessor<SearchPgcItemView>;
  readonly viewportWidth: Accessor<number>;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly reduced: Accessor<boolean>;
  readonly onOpen: () => void;
}

export function SearchPgcCard(scope: Scope, props: SearchPgcCardProps): LimChild {
  const t = taffy();
  const isCompact = computed(() => props.viewportWidth() <= 420);
  const dims = computed(() => searchPgcPosterDims(props.viewportWidth()));
  const posterW = computed(() => dims().posterWidth);
  const posterH = computed(() => dims().posterHeight);

  const interactive = useInteractive(scope, props.interactions, {
    onClick: () => props.onOpen(),
    trackPress: true,
    trackHover: true,
    pressInScroll: true,
    a11y: () => {
      const cur = props.item();
      return {
        role: A11yRole.Button,
        label: cur.title,
        description: cur.meta || cur.indexShowText,
      };
    },
  });

  return Row(
    scope,
    {
      width: '100%',
      align: 'start',
      shrink: 0,
      gap: () => dims().gap,
      padding: () => dims().pad,
      visual: (): VisualSpec => {
        const p = props.palette();
        const hovered = !props.reduced() && interactive.hovered();
        return roundedPanelVisual({
          radius: 12,
          fillColor: color4f(hovered ? p.hover : p.surface),
          borderColor: color4f(hovered ? p.strong : p.line),
          hit: HitMode.Auto,
          pressed: interactive.pressed(),
        });
      },
      attach: interactive.attach,
    },
    LimNode(
      {
        style: () => ({
          display: t.Display.Flex,
          position: t.Position.Relative,
          alignItems: t.AlignItems.Center,
          justifyContent: t.JustifyContent.Center,
          flexShrink: 0,
          size: { width: t.Dimension.length(posterW()), height: t.Dimension.length(posterH()) },
        }),
        visual: (): VisualSpec => {
          const p = props.palette();
          return roundedPanelVisual({
            radius: 10,
            fillColor: color4f(p.soft),
            borderColor: color4f(p.line, 20 / 255),
            hit: HitMode.IgnoreSubtree,
            clip: ClipScope.Children,
          });
        },
      },
      Show({
        when: () => props.item().coverAsset.trim() || null,
        fallback: (fbScope) =>
          Icon(fbScope, {
            name: fixed('film'),
            size: fixed(24),
            color: () => color4f(props.palette().muted),
          }),
        children: (imgScope, coverKey) =>
          Image(imgScope, {
            assetKey: coverKey,
            role: fixed('cover'),
            width: posterW,
            height: posterH,
            radius: fixed(10),
            fit: fixed('cover'),
            backdrop: () => color4f(props.palette().soft),
            mediaKey: () => props.item().mediaKey,
            mediaTitle: () => props.item().title,
          }),
      }),
    ),
    Column(
      scope,
      { grow: 1, shrink: 1, minWidth: 0, gap: 5.6, visual: fixed({ hit: HitMode.IgnoreSubtree }) },
      Row(
        scope,
        { width: '100%', align: 'start', gap: 8, visual: fixed({ hit: HitMode.IgnoreSubtree }) },
        Text(scope, {
          text: () => props.item().title,
          fontSize: () => (isCompact() ? 14 : 15),
          fontWeight: fixed(600),
          lineHeight: () => (isCompact() ? 14 : 15) * 1.4,
          color: () => color4f(props.palette().ink),
          maxLines: fixed(2),
          ellipsis: fixed(true),
          style: fixed({ flexGrow: 1, flexShrink: 1, minSize: { width: t.Dimension.length(0) } }),
        }),
        Show({
          when: () => props.item().scoreValue || null,
          children: (scoreScope, scoreStr) =>
            Row(
              scoreScope,
              {
                align: 'center',
                gap: 2,
                shrink: 0,
                minHeight: 22,
                padding: { top: 2, right: 8, bottom: 2, left: 8 },
                visual: (): VisualSpec => {
                  const p = props.palette();
                  return roundedPanelVisual({
                    radius: 6,
                    fillColor: color4f(p.soft),
                    borderColor: color4f(p.line),
                    hit: HitMode.IgnoreSubtree,
                  });
                },
              },
              Text(scoreScope, {
                text: scoreStr,
                fontSize: fixed(12),
                fontWeight: fixed(600),
                color: () => color4f(props.palette().ink),
                maxLines: fixed(1),
              }),
              Text(scoreScope, {
                text: fixed('分'),
                fontSize: fixed(11),
                fontWeight: fixed(450),
                color: () => color4f(props.palette().muted),
                maxLines: fixed(1),
              }),
            ),
        }),
      ),
      Show({
        when: () => props.item().meta || null,
        children: (metaScope, metaText) =>
          Text(metaScope, {
            text: metaText,
            fontSize: fixed(12),
            lineHeight: fixed(17.4),
            color: () => color4f(props.palette().muted),
            maxLines: fixed(1),
            ellipsis: fixed(true),
          }),
      }),
      Show({
        when: () => props.item().indexShowText.length > 0 || props.item().badgeLabel.length > 0,
        children: (statusScope) =>
          Row(
            statusScope,
            {
              width: '100%',
              align: 'center',
              gap: 6.4,
              wrap: true,
              visual: fixed({ hit: HitMode.IgnoreSubtree }),
            },
            Show({
              when: () => props.item().indexShowText || null,
              children: (idxScope, idxText) =>
                Text(idxScope, {
                  text: idxText,
                  fontSize: fixed(12),
                  fontWeight: fixed(500),
                  lineHeight: fixed(18),
                  color: () => color4f(props.palette().secondary),
                  maxLines: fixed(1),
                  ellipsis: fixed(true),
                }),
            }),
            Show({
              when: () => props.item().badgeLabel || null,
              children: (badgeScope, badgeText) =>
                Row(
                  badgeScope,
                  {
                    align: 'center',
                    shrink: 0,
                    minHeight: 19.4,
                    padding: { top: 1.5, right: 7.4, bottom: 1.5, left: 7.4 },
                    visual: (): VisualSpec => {
                      const p = props.palette();
                      return roundedPanelVisual({
                        radius: 6,
                        fillColor: color4f(p.soft),
                        borderColor: color4f(p.line),
                        hit: HitMode.IgnoreSubtree,
                      });
                    },
                  },
                  Text(badgeScope, {
                    text: badgeText,
                    fontSize: fixed(11),
                    fontWeight: fixed(500),
                    lineHeight: fixed(11 * 1.35),
                    color: () => color4f(props.palette().muted),
                    maxLines: fixed(1),
                  }),
                ),
            }),
          ),
      }),
      Show({
        when: () => props.item().desc.trim() || null,
        children: (descScope, descText) =>
          Text(descScope, {
            text: descText,
            fontSize: fixed(12.48),
            lineHeight: fixed(12.48 * 1.5),
            color: () => color4f(props.palette().muted),
            maxLines: () => (isCompact() ? 1 : 2),
            ellipsis: fixed(true),
          }),
      }),
    ),
  );
}

// ---------------------------------------------------------------------------
// 3. SearchLiveCard
// ---------------------------------------------------------------------------

export interface SearchLiveCardProps {
  readonly item: Accessor<SearchLiveItemView>;
  readonly cardWidth: Accessor<number>;
  readonly viewportWidth: Accessor<number>;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly reduced: Accessor<boolean>;
  readonly onOpen: () => void;
  readonly onOpenAuthor?: ((mid: string) => void) | undefined;
}

export function SearchLiveCard(scope: Scope, props: SearchLiveCardProps): LimChild {
  const t = taffy();
  const isMobile = computed(() => props.viewportWidth() <= SEARCH_LIVE_MOBILE_BREAKPOINT);
  const coverW = computed(() => {
    const vp = props.viewportWidth();
    if (vp <= 360) return 104;
    if (vp <= SEARCH_LIVE_MOBILE_BREAKPOINT) return 120;
    return Math.max(1, props.cardWidth());
  });
  const coverH = computed(() => Math.round((coverW() * 9) / 16));
  const coverRadius = computed(() => (isMobile() ? 10 : 12));
  const cardGap = computed(() => (props.viewportWidth() <= 360 ? 10 : isMobile() ? 12 : 10));

  const cardInteractive = useInteractive(scope, props.interactions, {
    onClick: () => props.onOpen(),
    trackPress: true,
    trackHover: true,
    pressInScroll: true,
    a11y: () => {
      const cur = props.item();
      return {
        role: A11yRole.Button,
        label: cur.title,
        description: `${cur.uname} ${cur.statusLabel}`,
      };
    },
  });

  const tactileScale = createTactileScale(scope, {
    width: coverW,
    height: coverH,
    pressed: () => !props.reduced() && cardInteractive.pressed(),
    hovered: () => !props.reduced() && !isMobile() && cardInteractive.hovered(),
    reduced: props.reduced,
    pressScale: SCALE.press,
    hoverScale: SCALE.hover,
  });

  const canOpenAuthor = computed<boolean>(() => {
    const uid = props.item().uid.trim();
    return props.onOpenAuthor !== undefined && uid.length > 0 && uid !== '0';
  });

  const authorNode = Show({
    when: canOpenAuthor,
    fallback: (plainScope) =>
      Text(plainScope, {
        text: () => props.item().uname,
        fontSize: fixed(13),
        color: () => color4f(props.palette().secondary),
        maxLines: fixed(1),
        ellipsis: fixed(true),
        style: fixed({ flexShrink: 1, minSize: { width: t.Dimension.length(0) } }),
      }),
    children: (linkScope) => {
      const authorInteractive = useInteractive(linkScope, props.interactions, {
        onClick: () => {
          const uid = props.item().uid.trim();
          if (uid.length > 0 && uid !== '0') props.onOpenAuthor?.(uid);
        },
        trackPress: true,
        trackHover: true,
        pressInScroll: true,
        a11y: () => ({ role: A11yRole.Button, label: props.item().uname }),
      });
      return Row(
        linkScope,
        {
          align: 'center',
          shrink: 1,
          minWidth: 0,
          visual: (): VisualSpec => ({
            hit: HitMode.Auto,
            ...(authorInteractive.pressed() ? { layer: { opacity: 0.72 } } : {}),
          }),
          attach: authorInteractive.attach,
        },
        Text(linkScope, {
          text: () => props.item().uname,
          fontSize: fixed(13),
          color: () =>
            color4f(
              !props.reduced() && authorInteractive.hovered()
                ? props.palette().ink
                : props.palette().secondary,
            ),
          maxLines: fixed(1),
          ellipsis: fixed(true),
          style: fixed({ flexShrink: 1, minSize: { width: t.Dimension.length(0) } }),
        }),
      );
    },
  });

  return Flex(
    scope,
    {
      direction: () => (isMobile() ? 'row' : 'column'),
      align: 'start',
      gap: cardGap,
      width: '100%',
      shrink: 0,
      visual: fixed({ hit: HitMode.Auto }),
      attach: cardInteractive.attach,
    },
    LimNode(
      {
        style: () => ({
          display: t.Display.Flex,
          position: t.Position.Relative,
          flexShrink: 0,
          size: { width: t.Dimension.length(coverW()), height: t.Dimension.length(coverH()) },
        }),
        visual: (): VisualSpec => {
          const p = props.palette();
          return roundedPanelVisual({
            radius: coverRadius(),
            fillColor: color4f(p.soft),
            borderColor: color4f(p.line, 20 / 255),
            hit: HitMode.IgnoreSubtree,
            transform: tactileScale.handle,
            clip: ClipScope.Children,
          });
        },
      },
      Show({
        when: () => props.item().coverAsset.trim() || null,
        children: (imgScope, coverKey) =>
          Image(imgScope, {
            assetKey: coverKey,
            role: fixed('cover'),
            width: coverW,
            height: coverH,
            radius: coverRadius,
            fit: fixed('cover'),
            backdrop: () => color4f(props.palette().soft),
          }),
      }),
    ),
    Column(
      scope,
      {
        grow: 1,
        shrink: 1,
        minWidth: 0,
        width: () => (isMobile() ? 'auto' : '100%'),
        gap: 4,
        visual: fixed({ hit: HitMode.PassThroughSelf }),
      },
      Text(scope, {
        text: () => props.item().title,
        fontSize: fixed(14),
        fontWeight: fixed(500),
        lineHeight: fixed(14 * 1.45),
        color: () => color4f(props.palette().ink),
        maxLines: fixed(2),
        ellipsis: fixed(true),
      }),
      Row(
        scope,
        { width: '100%', align: 'center', gap: 6, visual: fixed({ hit: HitMode.PassThroughSelf }) },
        Show({
          when: () => props.item().avatarAsset.trim() || null,
          children: (avScope, avatarKey) =>
            Avatar(avScope, {
              size: fixed(18),
              assetKey: avatarKey,
              variant: fixed('creator'),
              name: () => props.item().uname,
              palette: props.palette,
            }),
        }),
        authorNode,
      ),
      Row(
        scope,
        {
          width: '100%',
          align: 'center',
          gap: 5,
          wrap: true,
          visual: fixed({ hit: HitMode.IgnoreSubtree }),
        },
        Row(
          scope,
          { align: 'center', gap: 5, visual: fixed({ hit: HitMode.IgnoreSubtree }) },
          LimNode(
            {
              style: fixed<TaffyStyle>({
                display: t.Display.Flex,
                alignItems: t.AlignItems.Center,
                justifyContent: t.JustifyContent.Center,
                flexShrink: 0,
                size: { width: t.Dimension.length(10), height: t.Dimension.length(10) },
              }),
              visual: (): VisualSpec => {
                const live = props.item().isLive;
                const dark = props.palette().dark;
                return {
                  shape: { kind: 'SelfRRect', radius: 5 },
                  hit: HitMode.IgnoreSubtree,
                  ...(live
                    ? {
                        content: [
                          {
                            op: 'shape',
                            paint: {
                              color: color4f(liveIndicatorHex(dark), (dark ? 36 : 26) / 255),
                              antiAlias: true,
                            },
                          },
                        ],
                      }
                    : {}),
                };
              },
            },
            LimNode({
              style: fixed<TaffyStyle>({
                flexShrink: 0,
                size: { width: t.Dimension.length(6), height: t.Dimension.length(6) },
              }),
              visual: (): VisualSpec => ({
                shape: { kind: 'SelfRRect', radius: 3 },
                hit: HitMode.IgnoreSubtree,
                content: [
                  {
                    op: 'shape',
                    paint: {
                      color: props.item().isLive
                        ? color4f(liveIndicatorHex(props.palette().dark))
                        : color4f(props.palette().tertiary, 140 / 255),
                      antiAlias: true,
                    },
                  },
                ],
              }),
            }),
          ),
          Text(scope, {
            text: () => props.item().statusLabel,
            fontSize: fixed(TYPOGRAPHY.micro),
            color: () =>
              color4f(props.item().isLive ? props.palette().secondary : props.palette().muted),
            maxLines: fixed(1),
          }),
        ),
        Show({
          when: () =>
            props.item().isLive && props.item().onlineLabel.length > 0
              ? props.item().onlineLabel
              : null,
          children: (onlineScope, onlineText) =>
            Row(
              onlineScope,
              { align: 'center', gap: 5, visual: fixed({ hit: HitMode.IgnoreSubtree }) },
              Text(onlineScope, {
                text: fixed('·'),
                fontSize: fixed(TYPOGRAPHY.micro),
                color: () => color4f(props.palette().muted, 153 / 255),
                maxLines: fixed(1),
              }),
              Text(onlineScope, {
                text: onlineText,
                fontSize: fixed(TYPOGRAPHY.micro),
                color: () => color4f(props.palette().muted),
                maxLines: fixed(1),
              }),
            ),
        }),
        Show({
          when: () => props.item().cateName.trim() || null,
          children: (cateScope, cateText) =>
            Row(
              cateScope,
              { align: 'center', gap: 5, visual: fixed({ hit: HitMode.IgnoreSubtree }) },
              Text(cateScope, {
                text: fixed('·'),
                fontSize: fixed(TYPOGRAPHY.micro),
                color: () => color4f(props.palette().muted, 153 / 255),
                maxLines: fixed(1),
              }),
              Text(cateScope, {
                text: cateText,
                fontSize: fixed(TYPOGRAPHY.micro),
                color: () => color4f(props.palette().muted),
                maxLines: fixed(1),
                ellipsis: fixed(true),
              }),
            ),
        }),
      ),
    ),
  );
}
