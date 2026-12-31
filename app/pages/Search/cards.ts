/**
 * Pure TS Signals result cards, direct-jump preview, and jump-free skeletons for the Search page.
 *
 * All layouts strictly use Taffy Flex/Grid + `observeNodeLayout` auto-radius (zero manual
 * document-flow coordinate math) and forward `mediaKey` to `<Image>` / `<VideoCard>` for
 * shared cover hero transitions.
 */

import {
  For,
  LimNode,
  Show,
  computed,
  createDerivedSlot,
  createRuntimeShader,
  createShaderPaint,
  createSlot,
  fixed,
  signal,
  untrack,
  watch,
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import {
  ClipScope,
  HitMode,
  SlotKind,
  taffy,
  type Color4f,
  type DrawOp,
  type NodeHandle,
  type NodeShape,
  type TaffyStyle,
  type VisualSpec,
} from '@lim/ui-core';
import {
  A11yRole,
  envelopeBounds,
  shapeOp,
  useInteractive,
  type InteractionRegistry,
} from '@lim/signals-widgets';
import {
  Avatar,
  Column,
  Flex,
  Grid,
  Icon,
  Image,
  Row,
  Skeleton,
  Text,
  computeVideoCardHeight,
} from '../../components';
import type {
  SearchDirectJumpProjection,
  SearchLiveItemProjection,
  SearchPgcItemProjection,
  SearchTabId,
  SearchUserItemProjection,
} from '../../contracts/m3';
import { observeNodeLayout } from '../../native/layoutMeasure';
import { createClockController, createTactileScale } from '../../native/motion';
import { SCALE } from '../../theme/motion';
import {
  NARROW_BREAKPOINT,
  RADIUS,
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

const SPINNER_STATIC_PHASE = 0.375;
const SPINNER_TURNS_PER_SEC = 1 / 0.96;

// 270-degree circular arc spinner driven by Rust `FrameClock` (`u_phase`) at arbitrary `u_size`.
const SEARCH_SPINNER_SKSL = `
uniform float4 u_color;
uniform float u_phase;
uniform float u_size;

half4 main(float2 coord) {
    float halfSize = u_size * 0.5;
    float radius = max(1.0, halfSize - 1.5);
    float2 p = coord - float2(halfSize, halfSize);
    float dist = length(p);
    float ring = 1.0 - smoothstep(0.55, 1.45, abs(dist - radius));
    if (ring <= 0.001) {
        return half4(0.0);
    }
    float angle = atan(p.y, p.x);
    float norm = fract(angle / 6.28318530718 - u_phase);
    float arc = 1.0 - smoothstep(0.73, 0.77, norm);
    float a0 = u_phase * 6.28318530718;
    float a1 = a0 + 4.71238898038;
    float2 c0 = float2(cos(a0), sin(a0)) * radius;
    float2 c1 = float2(cos(a1), sin(a1)) * radius;
    float cap0 = 1.0 - smoothstep(0.55, 1.45, length(p - c0));
    float cap1 = 1.0 - smoothstep(0.55, 1.45, length(p - c1));
    float mask = max(ring * arc, max(cap0, cap1));
    float out_a = clamp(u_color.a * mask, 0.0, 1.0);
    return half4(half3(u_color.rgb * out_a), half(out_a));
}
`;

export interface SearchGridMetrics {
  readonly columns: number;
  readonly cardWidth: number;
  readonly columnGap: number;
  readonly rowGap: number;
}

export interface SearchVideoGridMetrics extends SearchGridMetrics {
  readonly rowHeight: number;
}

/**
 * Responsive video result grid metrics aligned 1:1 with `src/tiles.rs::Grid::new` (2/4/5 columns).
 */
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

  let columns: number;
  if (mobile && safeW >= 268) {
    columns = 2;
  } else {
    const fitted = Math.floor((safeW + columnGap) / (196 + columnGap));
    columns = Math.max(1, Math.min(maxCols, fitted));
  }

  const cardWidth = Math.max(1, (safeW - columnGap * (columns - 1)) / columns);
  const rowHeight = computeVideoCardHeight(cardWidth);
  return {
    columns,
    cardWidth,
    columnGap,
    rowGap,
    rowHeight,
  };
}

/**
 * Responsive non-video result grid metrics aligned 1:1 with `src/search_ui.rs::Grid::new`.
 */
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
  } else {
    // 'bangumi' | 'ft'
    if (safeVp <= SEARCH_PGC_SINGLE_COL_BREAKPOINT) {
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
  }

  const cardWidth = Math.max(1, (safeW - columnGap * (columns - 1)) / columns);
  return {
    columns,
    cardWidth,
    columnGap,
    rowGap,
  };
}

function posterDims(viewportWidth: number): {
  readonly pad: number;
  readonly posterWidth: number;
  readonly posterHeight: number;
  readonly gap: number;
} {
  if (viewportWidth <= 420) {
    const posterWidth = 72;
    return { pad: 12, posterWidth, posterHeight: Math.round((posterWidth * 4) / 3), gap: 12 };
  }
  const posterWidth = 88;
  return { pad: 14.5, posterWidth, posterHeight: Math.round((posterWidth * 4) / 3), gap: 15 };
}

export function estimateSearchUserRowHeight(viewportWidth: number): number {
  const small = viewportWidth <= 420;
  const padY = small ? 14.5 : 16;
  const nameH = 14.7 * 1.5;
  const bioH = 12.5 * 1.45;
  const statsH = 11.8 * 1.5;
  return Math.ceil(padY * 2 + nameH + bioH + statsH + 6.4);
}

export function estimateSearchPgcRowHeight(
  items: readonly SearchPgcItemProjection[],
  cardWidth: number,
  viewportWidth: number,
): number {
  const compact = viewportWidth <= 420;
  const { pad, posterWidth, posterHeight, gap } = posterDims(viewportWidth);
  const bodyW = Math.max(80, cardWidth - pad * 2 - posterWidth - gap);
  let maxH = pad * 2 + posterHeight;

  for (let i = 0; i < items.length; i++) {
    const item = items[i]!;
    const titleFont = compact ? 14 : 15;
    const scoreReserve = item.score.trim().length > 0 ? 54 : 0;
    const titleW = Math.max(40, bodyW - scoreReserve);
    const titleLines = item.title.length * titleFont * 0.82 > titleW ? 2 : 1;
    let body = Math.max(titleLines * titleFont * 1.4, scoreReserve > 0 ? 22 : 0);
    if (item.meta.trim().length > 0) body += 5.5 + 17.5;
    if (item.indexShow.trim().length > 0 || item.badge.trim().length > 0) body += 5.5 + 20;
    if (item.desc.trim().length > 0) {
      const descLines = compact ? 1 : item.desc.length * 12.5 * 0.8 > bodyW ? 2 : 1;
      body += 5.5 + descLines * 12.5 * 1.5;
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

function buildRoundedPanelVisual(opts: {
  readonly box: { readonly width: number; readonly height: number } | null;
  readonly radius: number;
  readonly fillColor: Color4f;
  readonly borderColor?: Color4f | undefined;
  readonly hit: NonNullable<VisualSpec['hit']>;
  readonly pressed?: boolean | undefined;
  readonly transform?: VisualSpec['transform'];
  readonly clip?: VisualSpec['clip'];
}): VisualSpec {
  const hasBounds = opts.box !== null && opts.box.width > 0 && opts.box.height > 0;
  const r = hasBounds ? Math.min(opts.radius, opts.box!.width * 0.5, opts.box!.height * 0.5) : 0;
  const shape: NodeShape =
    hasBounds && r > 0
      ? {
          kind: 'RRect',
          rect: { x: 0, y: 0, width: opts.box!.width, height: opts.box!.height },
          radius: r,
        }
      : { kind: 'SelfBox' };

  const underlay: DrawOp[] = [
    {
      op: 'shape',
      paint: { color: opts.fillColor, antiAlias: true },
    },
  ];

  if (opts.borderColor !== undefined) {
    const strokePaint = {
      style: 'Stroke' as const,
      strokeWidth: 1,
      color: opts.borderColor,
      antiAlias: true,
    };
    if (hasBounds && opts.box!.width > 1 && opts.box!.height > 1) {
      const strokeGeom: NodeShape =
        r > 0
          ? {
              kind: 'RRect',
              rect: {
                x: 0.5,
                y: 0.5,
                width: opts.box!.width - 1,
                height: opts.box!.height - 1,
              },
              radius: Math.max(0, r - 0.5),
            }
          : {
              kind: 'Rect',
              rect: {
                x: 0.5,
                y: 0.5,
                width: opts.box!.width - 1,
                height: opts.box!.height - 1,
              },
            };
      underlay.push({ op: 'shape', geometry: strokeGeom, paint: strokePaint });
    } else {
      underlay.push({ op: 'shape', paint: strokePaint });
    }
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

function useMeasuredBox() {
  const box = signal<{ readonly width: number; readonly height: number } | null>(null);
  let unobserve: (() => void) | undefined;

  return {
    box,
    onMountNode(handle: NodeHandle): void {
      unobserve?.();
      unobserve = observeNodeLayout(handle, (next) => {
        const prev = box();
        if (
          prev === null ||
          Math.abs(prev.width - next.width) > 0.25 ||
          Math.abs(prev.height - next.height) > 0.25
        ) {
          box(next);
        }
      });
    },
    onUnmountNode(): void {
      unobserve?.();
      unobserve = undefined;
      box(null);
    },
  };
}

export interface SearchSpinnerProps {
  readonly size?: number | undefined;
  readonly color: Accessor<Color4f>;
  readonly reduced: Accessor<boolean>;
}

/**
 * 270-degree circular arc spinner driven by `createClockController` (`FrameClock`),
 * freezing at a clean static arc under `reducedMotion`.
 */
export function SearchSpinner(scope: Scope, props: SearchSpinnerProps): LimChild {
  const t = taffy();
  const size = Math.max(8, props.size ?? 14);
  const phaseSlot = createSlot(scope, SlotKind.Scalar, SPINNER_STATIC_PHASE);
  const sizeSlot = createSlot(scope, SlotKind.Scalar, size);
  const clock = createClockController(scope, phaseSlot.handle, SPINNER_TURNS_PER_SEC);
  const colorSlot = createDerivedSlot(scope, SlotKind.Vec4, () => {
    const c = props.color();
    return [c[0], c[1], c[2], c[3]] as const;
  });
  const effect = createRuntimeShader(scope, SEARCH_SPINNER_SKSL);
  const paint = createShaderPaint(scope, {
    effect: effect.handle,
    uniforms: {
      u_color: colorSlot.handle,
      u_phase: phaseSlot.handle,
      u_size: sizeSlot.handle,
    },
  });

  const syncClock = (isReduced: boolean): void => {
    clock.setRunning(!isReduced);
    if (isReduced && !phaseSlot.disposed) {
      phaseSlot.set(SPINNER_STATIC_PHASE);
    }
  };

  syncClock(untrack(props.reduced));
  watch(scope, props.reduced, syncClock);

  return LimNode({
    style: fixed<TaffyStyle>({
      flexShrink: 0,
      size: {
        width: t.Dimension.length(size),
        height: t.Dimension.length(size),
      },
    }),
    visual: fixed<VisualSpec>({
      hit: HitMode.IgnoreSubtree,
      content: [
        shapeOp(paint.handle, {
          bounds: envelopeBounds([0, 0, size, size]),
        }),
      ],
    }),
  });
}

// ---------------------------------------------------------------------------
// 1. DirectJumpCard
// ---------------------------------------------------------------------------

export interface DirectJumpCardProps {
  readonly jump: Accessor<SearchDirectJumpProjection>;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly reduced: Accessor<boolean>;
  readonly onOpen: () => void;
  readonly onRetry?: (() => void) | undefined;
}

export function DirectJumpCard(scope: Scope, props: DirectJumpCardProps): LimChild {
  const t = taffy();
  const barMeasure = useMeasuredBox();
  const hintMeasure = useMeasuredBox();

  const resolvedLabel = computed<string>(() => {
    const cur = props.jump();
    if (cur.busy && cur.label.trim().length === 0) return '正在解析 B 站短链…';
    return cur.label;
  });

  const resolvedHint = computed<string>(() => {
    const cur = props.jump();
    if (cur.hint.trim().length > 0) return cur.hint;
    if (cur.busy) return '解析中';
    return cur.direct ? 'Enter 直达' : '点击直达';
  });

  const barInteractive = useInteractive(scope, props.interactions, {
    onClick: () => {
      if (!props.jump().busy) {
        props.onOpen();
      }
    },
    trackPress: true,
    trackHover: true,
    a11y: () => {
      const cur = props.jump();
      return {
        role: A11yRole.Button,
        label: resolvedLabel(),
        description: resolvedHint(),
        disabled: cur.busy,
      };
    },
  });

  const leadingKind = computed<'video' | 'live' | 'short-busy' | 'short-ready'>(() => {
    const cur = props.jump();
    if (cur.kind === 'video') return 'video';
    if (cur.kind === 'live') return 'live';
    return cur.busy ? 'short-busy' : 'short-ready';
  });

  const errorText = computed<string | null>(() => {
    const raw = props.jump().error;
    if (raw === null || raw.trim().length === 0) return null;
    return raw.trim();
  });

  const barNode = LimNode(
    {
      style: fixed<TaffyStyle>({
        display: t.Display.Flex,
        flexDirection: t.FlexDirection.Row,
        alignItems: t.AlignItems.Center,
        flexShrink: 0,
        gap: { width: t.LengthPercentage.length(10) },
        size: { width: t.Dimension.percent(1) },
        minSize: { height: t.Dimension.length(44) },
        padding: {
          left: t.LengthPercentage.length(15),
          right: t.LengthPercentage.length(15),
          top: t.LengthPercentage.length(6),
          bottom: t.LengthPercentage.length(6),
        },
      }),
      visual: (): VisualSpec => {
        const p = props.palette();
        const busy = props.jump().busy;
        const hovered = !busy && !props.reduced() && barInteractive.hovered();
        const pressed = !busy && barInteractive.pressed();
        return buildRoundedPanelVisual({
          box: barMeasure.box(),
          radius: 12,
          fillColor: color4f(hovered ? p.hover : p.surface),
          borderColor: color4f(hovered ? p.strong : p.line),
          hit: HitMode.Auto,
          pressed,
        });
      },
      attach: barInteractive.attach,
      onMountNode: barMeasure.onMountNode,
      onUnmountNode: barMeasure.onUnmountNode,
    },
    Show({
      when: leadingKind,
      keyed: true,
      children: (glyphScope, kind) => {
        const current = untrack(kind);
        if (current === 'short-busy') {
          return SearchSpinner(glyphScope, {
            size: 14,
            color: () => color4f(props.palette().muted),
            reduced: props.reduced,
          });
        }
        if (current === 'video') {
          return Icon(glyphScope, {
            name: fixed('arrow-up-right'),
            size: fixed(15.2),
            color: () => color4f(props.palette().accent),
          });
        }
        if (current === 'live') {
          return Icon(glyphScope, {
            name: fixed('live'),
            size: fixed(15.2),
            color: () => color4f(props.palette().secondary),
          });
        }
        return Icon(glyphScope, {
          name: fixed('link'),
          size: fixed(15.2),
          color: () => color4f(props.palette().secondary),
        });
      },
    }),
    Text(scope, {
      text: resolvedLabel,
      fontSize: fixed(13.5),
      fontWeight: fixed(550),
      color: () => color4f(props.palette().ink),
      maxLines: fixed(1),
      ellipsis: fixed(true),
      style: fixed({
        flexGrow: 1,
        flexShrink: 1,
        minSize: { width: t.Dimension.length(0) },
      }),
    }),
    LimNode(
      {
        style: fixed<TaffyStyle>({
          display: t.Display.Flex,
          alignItems: t.AlignItems.Center,
          justifyContent: t.JustifyContent.Center,
          flexShrink: 0,
          minSize: { height: t.Dimension.length(22) },
          padding: {
            left: t.LengthPercentage.length(9),
            right: t.LengthPercentage.length(9),
            top: t.LengthPercentage.length(2),
            bottom: t.LengthPercentage.length(2),
          },
        }),
        visual: (): VisualSpec => {
          const p = props.palette();
          const box = hintMeasure.box();
          const r = box !== null && box.height > 0 ? box.height * 0.5 : 11;
          return buildRoundedPanelVisual({
            box,
            radius: r,
            fillColor: color4f(p.soft),
            hit: HitMode.IgnoreSubtree,
          });
        },
        onMountNode: hintMeasure.onMountNode,
        onUnmountNode: hintMeasure.onUnmountNode,
      },
      Text(scope, {
        text: resolvedHint,
        fontSize: fixed(11.5),
        fontWeight: fixed(500),
        color: () => color4f(props.palette().muted),
        maxLines: fixed(1),
      }),
    ),
  );

  const errorBanner = Show({
    when: errorText,
    children: (errScope, message) => {
      const errMeasure = useMeasuredBox();
      const retryMeasure = useMeasuredBox();

      const retryInteractive = useInteractive(errScope, props.interactions, {
        onClick: () => {
          if (props.onRetry !== undefined) {
            props.onRetry();
          } else {
            props.onOpen();
          }
        },
        trackPress: true,
        trackHover: true,
        a11y: { role: A11yRole.Button, label: '重试' },
      });

      return LimNode(
        {
          style: fixed<TaffyStyle>({
            display: t.Display.Flex,
            flexDirection: t.FlexDirection.Row,
            alignItems: t.AlignItems.Center,
            flexShrink: 0,
            gap: { width: t.LengthPercentage.length(10) },
            size: { width: t.Dimension.percent(1) },
            padding: {
              left: t.LengthPercentage.length(14),
              right: t.LengthPercentage.length(14),
              top: t.LengthPercentage.length(10),
              bottom: t.LengthPercentage.length(10),
            },
          }),
          visual: (): VisualSpec => {
            const p = props.palette();
            return buildRoundedPanelVisual({
              box: errMeasure.box(),
              radius: 10,
              fillColor: color4f(p.danger, p.dark ? 33 / 255 : 23 / 255),
              borderColor: color4f(p.danger, 61 / 255),
              hit: HitMode.PassThroughSelf,
            });
          },
          onMountNode: errMeasure.onMountNode,
          onUnmountNode: errMeasure.onUnmountNode,
        },
        Text(errScope, {
          text: message,
          fontSize: fixed(13),
          color: () => color4f(props.palette().danger),
          maxLines: fixed(4),
          style: fixed({
            flexGrow: 1,
            flexShrink: 1,
            minSize: { width: t.Dimension.length(0) },
          }),
        }),
        LimNode(
          {
            style: fixed<TaffyStyle>({
              display: t.Display.Flex,
              alignItems: t.AlignItems.Center,
              justifyContent: t.JustifyContent.Center,
              flexShrink: 0,
              minSize: { height: t.Dimension.length(32) },
              padding: {
                left: t.LengthPercentage.length(12),
                right: t.LengthPercentage.length(12),
                top: t.LengthPercentage.length(4),
                bottom: t.LengthPercentage.length(4),
              },
            }),
            visual: (): VisualSpec => {
              const p = props.palette();
              const box = retryMeasure.box();
              const r = box !== null && box.height > 0 ? box.height * 0.5 : 16;
              const hovered = !props.reduced() && retryInteractive.hovered();
              return buildRoundedPanelVisual({
                box,
                radius: r,
                fillColor: color4f(p.danger, hovered ? 36 / 255 : 0),
                borderColor: color4f(p.danger, 71 / 255),
                hit: HitMode.Auto,
                pressed: retryInteractive.pressed(),
              });
            },
            attach: retryInteractive.attach,
            onMountNode: retryMeasure.onMountNode,
            onUnmountNode: retryMeasure.onUnmountNode,
          },
          Text(errScope, {
            text: fixed('重试'),
            fontSize: fixed(12),
            fontWeight: fixed(500),
            color: () => color4f(props.palette().danger),
            maxLines: fixed(1),
          }),
        ),
      );
    },
  });

  return Column(
    scope,
    {
      width: '100%',
      gap: 7.2,
      shrink: 0,
      visual: fixed({ hit: HitMode.PassThroughSelf }),
    },
    barNode,
    errorBanner,
  );
}

// ---------------------------------------------------------------------------
// 2. SearchUserCard
// ---------------------------------------------------------------------------

export interface SearchUserCardProps {
  readonly user: Accessor<SearchUserItemProjection>;
  readonly viewportWidth: Accessor<number>;
  readonly coarse?: Accessor<boolean> | undefined;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly reduced: Accessor<boolean>;
  readonly onOpen: () => void;
  readonly onToggleFollow: () => void;
}

function formatUserStats(user: SearchUserItemProjection): string {
  const fans = user.fansText.trim();
  const videos = user.videosText.trim();
  if (fans.length > 0 && videos.length > 0) return `${fans} · ${videos}`;
  return fans || videos;
}

export function SearchUserCard(scope: Scope, props: SearchUserCardProps): LimChild {
  const t = taffy();
  const cardMeasure = useMeasuredBox();
  const followMeasure = useMeasuredBox();
  const liveBadgeMeasure = useMeasuredBox();

  const isSmall = computed(() => props.viewportWidth() <= 420);
  const isMobile = computed(() => props.viewportWidth() <= SEARCH_LIVE_MOBILE_BREAKPOINT);
  const avatarSize = computed(() => (isSmall() ? 42 : 48));
  const followButtonHeight = computed(() => (isMobile() || props.coarse?.() === true ? 40 : 36));
  const followLabel = computed<string>(() => {
    const u = props.user();
    const label = u.followLabel.trim();
    if (label.length > 0) return label;
    return u.following ? '已关注' : '关注';
  });

  const cardInteractive = useInteractive(scope, props.interactions, {
    onClick: () => props.onOpen(),
    trackPress: true,
    trackHover: true,
    pressInScroll: true,
    a11y: () => {
      const u = props.user();
      return {
        role: A11yRole.Button,
        label: u.name,
        description: formatUserStats(u),
      };
    },
  });

  // Separate HitMode.Auto interactive target inside the card: `InteractionRegistry.dispatchClick`
  // walks `[deepest, ..., root]` and stops at the first handler, preventing bubble to `onOpen`.
  const followInteractive = useInteractive(scope, props.interactions, {
    onClick: () => {
      if (!props.user().followPending) {
        props.onToggleFollow();
      }
    },
    trackPress: true,
    trackHover: true,
    pressInScroll: true,
    a11y: () => {
      const u = props.user();
      return {
        role: A11yRole.Button,
        label: `${followLabel()} ${u.name}`,
        toggled: u.following,
        disabled: u.followPending,
      };
    },
  });

  const followFgColor = computed<Color4f>(() => {
    const p = props.palette();
    return color4f(props.user().following ? p.ink : p.onCta);
  });

  return LimNode(
    {
      style: () => {
        const small = isSmall();
        const padX = small ? 14.5 : 17.8;
        const padY = small ? 14.5 : 16.2;
        const gap = small ? 11.2 : 14.4;
        return {
          display: t.Display.Flex,
          flexDirection: t.FlexDirection.Row,
          alignItems: t.AlignItems.Center,
          flexShrink: 0,
          gap: { width: t.LengthPercentage.length(gap) },
          size: { width: t.Dimension.percent(1) },
          padding: {
            left: t.LengthPercentage.length(padX),
            right: t.LengthPercentage.length(padX),
            top: t.LengthPercentage.length(padY),
            bottom: t.LengthPercentage.length(padY),
          },
        };
      },
      visual: (): VisualSpec => {
        const p = props.palette();
        const hovered = !props.reduced() && cardInteractive.hovered();
        return buildRoundedPanelVisual({
          box: cardMeasure.box(),
          radius: 12,
          fillColor: color4f(hovered ? p.hover : p.surface),
          borderColor: color4f(hovered ? p.strong : p.line),
          hit: HitMode.Auto,
          pressed: cardInteractive.pressed(),
        });
      },
      attach: cardInteractive.attach,
      onMountNode: cardMeasure.onMountNode,
      onUnmountNode: cardMeasure.onUnmountNode,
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
      {
        grow: 1,
        shrink: 1,
        minWidth: 0,
        gap: 3.2,
        visual: fixed({ hit: HitMode.IgnoreSubtree }),
      },
      Row(
        scope,
        {
          width: '100%',
          align: 'center',
          gap: 7,
          visual: fixed({ hit: HitMode.IgnoreSubtree }),
        },
        Text(scope, {
          text: () => props.user().name,
          fontSize: fixed(14.7),
          fontWeight: fixed(600),
          lineHeight: fixed(14.7 * 1.5),
          color: () => color4f(props.palette().ink),
          maxLines: fixed(1),
          ellipsis: fixed(true),
          style: fixed({
            flexShrink: 1,
            minSize: { width: t.Dimension.length(0) },
          }),
        }),
        Show({
          when: () => props.user().isLive,
          children: (liveScope) =>
            LimNode(
              {
                style: fixed<TaffyStyle>({
                  display: t.Display.Flex,
                  flexDirection: t.FlexDirection.Row,
                  alignItems: t.AlignItems.Center,
                  flexShrink: 0,
                  gap: { width: t.LengthPercentage.length(4.8) },
                  padding: {
                    left: t.LengthPercentage.length(7),
                    right: t.LengthPercentage.length(7),
                    top: t.LengthPercentage.length(1.5),
                    bottom: t.LengthPercentage.length(1.5),
                  },
                }),
                visual: (): VisualSpec => {
                  const box = liveBadgeMeasure.box();
                  const r = box !== null && box.height > 0 ? box.height * 0.5 : 10;
                  return buildRoundedPanelVisual({
                    box,
                    radius: r,
                    fillColor: color4f(props.palette().soft),
                    hit: HitMode.IgnoreSubtree,
                  });
                },
                onMountNode: liveBadgeMeasure.onMountNode,
                onUnmountNode: liveBadgeMeasure.onUnmountNode,
              },
              LimNode({
                style: fixed<TaffyStyle>({
                  flexShrink: 0,
                  size: { width: t.Dimension.length(6), height: t.Dimension.length(6) },
                }),
                visual: (): VisualSpec => ({
                  shape: {
                    kind: 'RRect',
                    rect: { x: 0, y: 0, width: 6, height: 6 },
                    radius: 3,
                  },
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
                color: () => color4f(props.palette().ink),
                maxLines: fixed(1),
              }),
            ),
        }),
      ),
      Text(scope, {
        text: () => {
          const bio = props.user().bio.trim();
          return bio.length > 0 ? bio : '暂无简介';
        },
        fontSize: fixed(12.5),
        lineHeight: fixed(12.5 * 1.45),
        color: () => color4f(props.palette().muted),
        maxLines: fixed(1),
        ellipsis: fixed(true),
      }),
      Text(scope, {
        text: () => formatUserStats(props.user()),
        fontSize: fixed(11.8),
        lineHeight: fixed(11.8 * 1.5),
        color: () => color4f(props.palette().muted),
        maxLines: fixed(1),
        ellipsis: fixed(true),
      }),
    ),
    LimNode(
      {
        style: () => {
          const small = isSmall();
          const h = followButtonHeight();
          const padH = small ? 10.5 : 13.5;
          const minW = small ? 70 : 76;
          return {
            display: t.Display.Flex,
            flexDirection: t.FlexDirection.Row,
            alignItems: t.AlignItems.Center,
            justifyContent: t.JustifyContent.Center,
            flexShrink: 0,
            gap: { width: t.LengthPercentage.length(6) },
            size: { height: t.Dimension.length(h) },
            minSize: { width: t.Dimension.length(minW) },
            padding: {
              left: t.LengthPercentage.length(padH),
              right: t.LengthPercentage.length(padH),
            },
          };
        },
        visual: (): VisualSpec => {
          const p = props.palette();
          const u = props.user();
          const box = followMeasure.box();
          const h = followButtonHeight();
          const r = box !== null && box.height > 0 ? box.height * 0.5 : h * 0.5;
          const hovered = !u.followPending && !props.reduced() && followInteractive.hovered();
          const bgHex = u.following
            ? hovered
              ? p.hover
              : p.soft
            : hovered
              ? p.dark
                ? '#dcdfe4'
                : '#2a2d35'
              : p.cta;
          return buildRoundedPanelVisual({
            box,
            radius: r,
            fillColor: color4f(bgHex),
            borderColor: u.following ? color4f(hovered ? p.strong : p.line) : undefined,
            hit: HitMode.Auto,
            pressed: !u.followPending && followInteractive.pressed(),
          });
        },
        attach: followInteractive.attach,
        onMountNode: followMeasure.onMountNode,
        onUnmountNode: followMeasure.onUnmountNode,
      },
      Show({
        when: () => props.user().followPending,
        fallback: (iconScope) =>
          Icon(iconScope, {
            name: () => (props.user().following ? 'user-check' : 'user-plus'),
            size: fixed(14),
            color: followFgColor,
          }),
        children: (spinScope) =>
          SearchSpinner(spinScope, {
            size: 14,
            color: followFgColor,
            reduced: props.reduced,
          }),
      }),
      Text(scope, {
        text: followLabel,
        fontSize: () => (isSmall() ? 12.16 : 12.48),
        fontWeight: () => (props.user().following ? 500 : 550),
        color: followFgColor,
        maxLines: fixed(1),
      }),
    ),
  );
}

// ---------------------------------------------------------------------------
// 3. SearchPgcCard (Bangumi & Film/TV)
// ---------------------------------------------------------------------------

export interface SearchPgcCardProps {
  readonly item: Accessor<SearchPgcItemProjection>;
  readonly viewportWidth: Accessor<number>;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly reduced: Accessor<boolean>;
  readonly onOpen: () => void;
}

export function SearchPgcCard(scope: Scope, props: SearchPgcCardProps): LimChild {
  const t = taffy();
  const cardMeasure = useMeasuredBox();
  const scoreMeasure = useMeasuredBox();
  const badgeMeasure = useMeasuredBox();

  const isCompact = computed(() => props.viewportWidth() <= 420);
  const dims = computed(() => posterDims(props.viewportWidth()));
  const posterW = computed(() => dims().posterWidth);
  const posterH = computed(() => dims().posterHeight);

  const scoreValue = computed<string | null>(() => {
    const raw = props.item().score.trim();
    if (raw.length === 0) return null;
    return raw.endsWith('分') ? raw.slice(0, -1).trim() : raw;
  });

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
        description: cur.meta || cur.indexShow,
      };
    },
  });

  return LimNode(
    {
      style: () => {
        const d = dims();
        return {
          display: t.Display.Flex,
          flexDirection: t.FlexDirection.Row,
          alignItems: t.AlignItems.FlexStart,
          flexShrink: 0,
          gap: { width: t.LengthPercentage.length(d.gap) },
          size: { width: t.Dimension.percent(1) },
          padding: {
            left: t.LengthPercentage.length(d.pad),
            right: t.LengthPercentage.length(d.pad),
            top: t.LengthPercentage.length(d.pad),
            bottom: t.LengthPercentage.length(d.pad),
          },
        };
      },
      visual: (): VisualSpec => {
        const p = props.palette();
        const hovered = !props.reduced() && interactive.hovered();
        return buildRoundedPanelVisual({
          box: cardMeasure.box(),
          radius: 12,
          fillColor: color4f(hovered ? p.hover : p.surface),
          borderColor: color4f(hovered ? p.strong : p.line),
          hit: HitMode.Auto,
          pressed: interactive.pressed(),
        });
      },
      attach: interactive.attach,
      onMountNode: cardMeasure.onMountNode,
      onUnmountNode: cardMeasure.onUnmountNode,
    },
    // 3:4 Vertical Poster with `film` fallback and `mediaKey` forwarded to `<Image>`
    LimNode(
      {
        style: () => ({
          display: t.Display.Flex,
          alignItems: t.AlignItems.Center,
          justifyContent: t.JustifyContent.Center,
          flexShrink: 0,
          size: {
            width: t.Dimension.length(posterW()),
            height: t.Dimension.length(posterH()),
          },
        }),
        visual: (): VisualSpec => {
          const w = posterW();
          const h = posterH();
          const p = props.palette();
          return buildRoundedPanelVisual({
            box: { width: w, height: h },
            radius: 10,
            fillColor: color4f(p.soft),
            borderColor: color4f(p.line, 20 / 255),
            hit: HitMode.IgnoreSubtree,
            clip: ClipScope.Children,
          });
        },
      },
      Show({
        when: () => {
          const key = props.item().coverAsset.trim();
          return key.length > 0 ? key : null;
        },
        fallback: (fallbackScope) =>
          Icon(fallbackScope, {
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
      {
        grow: 1,
        shrink: 1,
        minWidth: 0,
        gap: 5.5,
        visual: fixed({ hit: HitMode.IgnoreSubtree }),
      },
      Row(
        scope,
        {
          width: '100%',
          align: 'start',
          gap: 8,
          visual: fixed({ hit: HitMode.IgnoreSubtree }),
        },
        Text(scope, {
          text: () => props.item().title,
          fontSize: () => (isCompact() ? 14 : 15),
          fontWeight: fixed(600),
          lineHeight: () => (isCompact() ? 14 : 15) * 1.4,
          color: () => color4f(props.palette().ink),
          maxLines: fixed(2),
          ellipsis: fixed(true),
          style: fixed({
            flexGrow: 1,
            flexShrink: 1,
            minSize: { width: t.Dimension.length(0) },
          }),
        }),
        Show({
          when: scoreValue,
          children: (scoreScope, scoreStr) =>
            LimNode(
              {
                style: fixed<TaffyStyle>({
                  display: t.Display.Flex,
                  flexDirection: t.FlexDirection.Row,
                  alignItems: t.AlignItems.Center,
                  flexShrink: 0,
                  gap: { width: t.LengthPercentage.length(2) },
                  minSize: { height: t.Dimension.length(22) },
                  padding: {
                    left: t.LengthPercentage.length(8),
                    right: t.LengthPercentage.length(8),
                    top: t.LengthPercentage.length(2),
                    bottom: t.LengthPercentage.length(2),
                  },
                }),
                visual: (): VisualSpec => {
                  const p = props.palette();
                  return buildRoundedPanelVisual({
                    box: scoreMeasure.box(),
                    radius: 6,
                    fillColor: color4f(p.soft),
                    borderColor: color4f(p.line),
                    hit: HitMode.IgnoreSubtree,
                  });
                },
                onMountNode: scoreMeasure.onMountNode,
                onUnmountNode: scoreMeasure.onUnmountNode,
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
        when: () => {
          const meta = props.item().meta.trim();
          return meta.length > 0 ? meta : null;
        },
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
        when: () =>
          props.item().indexShow.trim().length > 0 || props.item().badge.trim().length > 0,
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
              when: () => {
                const idx = props.item().indexShow.trim();
                return idx.length > 0 ? idx : null;
              },
              children: (idxScope, idxText) =>
                Text(idxScope, {
                  text: idxText,
                  fontSize: fixed(12),
                  fontWeight: fixed(500),
                  color: () => color4f(props.palette().secondary),
                  maxLines: fixed(1),
                  ellipsis: fixed(true),
                }),
            }),
            Show({
              when: () => {
                const badge = props.item().badge.trim();
                return badge.length > 0 ? badge : null;
              },
              children: (badgeScope, badgeText) =>
                LimNode(
                  {
                    style: fixed<TaffyStyle>({
                      display: t.Display.Flex,
                      alignItems: t.AlignItems.Center,
                      justifyContent: t.JustifyContent.Center,
                      flexShrink: 0,
                      minSize: { height: t.Dimension.length(19.5) },
                      padding: {
                        left: t.LengthPercentage.length(7),
                        right: t.LengthPercentage.length(7),
                        top: t.LengthPercentage.length(1.5),
                        bottom: t.LengthPercentage.length(1.5),
                      },
                    }),
                    visual: (): VisualSpec => {
                      const p = props.palette();
                      return buildRoundedPanelVisual({
                        box: badgeMeasure.box(),
                        radius: 6,
                        fillColor: color4f(p.soft),
                        borderColor: color4f(p.line),
                        hit: HitMode.IgnoreSubtree,
                      });
                    },
                    onMountNode: badgeMeasure.onMountNode,
                    onUnmountNode: badgeMeasure.onUnmountNode,
                  },
                  Text(badgeScope, {
                    text: badgeText,
                    fontSize: fixed(11),
                    fontWeight: fixed(500),
                    color: () => color4f(props.palette().muted),
                    maxLines: fixed(1),
                  }),
                ),
            }),
          ),
      }),
      Show({
        when: () => {
          const desc = props.item().desc.trim();
          return desc.length > 0 ? desc : null;
        },
        children: (descScope, descText) =>
          Text(descScope, {
            text: descText,
            fontSize: fixed(12.5),
            lineHeight: fixed(12.5 * 1.5),
            color: () => color4f(props.palette().muted),
            maxLines: () => (isCompact() ? 1 : 2),
            ellipsis: fixed(true),
          }),
      }),
    ),
  );
}

// ---------------------------------------------------------------------------
// 4. SearchLiveCard
// ---------------------------------------------------------------------------

export interface SearchLiveCardProps {
  readonly item: Accessor<SearchLiveItemProjection>;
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
        description: `${cur.uname} ${cur.isLive ? '直播中' : '未开播'}`,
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
          if (uid.length > 0 && uid !== '0') {
            props.onOpenAuthor?.(uid);
          }
        },
        trackPress: true,
        trackHover: true,
        pressInScroll: true,
        a11y: () => ({
          role: A11yRole.Button,
          label: props.item().uname,
        }),
      });
      return LimNode(
        {
          style: fixed<TaffyStyle>({
            display: t.Display.Flex,
            flexDirection: t.FlexDirection.Row,
            alignItems: t.AlignItems.Center,
            flexShrink: 1,
            minSize: { width: t.Dimension.length(0) },
          }),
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
          flexShrink: 0,
          size: {
            width: t.Dimension.length(coverW()),
            height: t.Dimension.length(coverH()),
          },
        }),
        visual: (): VisualSpec => {
          const w = coverW();
          const h = coverH();
          const r = coverRadius();
          const p = props.palette();
          return buildRoundedPanelVisual({
            box: { width: w, height: h },
            radius: r,
            fillColor: color4f(p.soft),
            borderColor: color4f(p.line, 20 / 255),
            hit: HitMode.IgnoreSubtree,
            transform: tactileScale.handle,
            clip: ClipScope.Children,
          });
        },
      },
      Show({
        when: () => {
          const key = props.item().coverAsset.trim();
          return key.length > 0 ? key : null;
        },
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
        {
          width: '100%',
          align: 'center',
          gap: 6,
          visual: fixed({ hit: HitMode.PassThroughSelf }),
        },
        Show({
          when: () => {
            const key = props.item().avatarAsset.trim();
            return key.length > 0 ? key : null;
          },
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
        // Status dot (red with soft halo when live, gray dot when offline)
        LimNode({
          style: fixed<TaffyStyle>({
            display: t.Display.Flex,
            alignItems: t.AlignItems.Center,
            justifyContent: t.JustifyContent.Center,
            flexShrink: 0,
            size: { width: t.Dimension.length(10), height: t.Dimension.length(10) },
          }),
          visual: (): VisualSpec => {
            const p = props.palette();
            const live = props.item().isLive;
            const dotHex = live ? liveIndicatorHex(p.dark) : p.tertiary;
            const content: DrawOp[] = [];
            if (live) {
              content.push({
                op: 'shape',
                geometry: {
                  kind: 'RRect',
                  rect: { x: 0, y: 0, width: 10, height: 10 },
                  radius: 5,
                },
                paint: {
                  color: color4f(dotHex, p.dark ? 36 / 255 : 26 / 255),
                  antiAlias: true,
                },
              });
            }
            content.push({
              op: 'shape',
              geometry: {
                kind: 'RRect',
                rect: { x: 2, y: 2, width: 6, height: 6 },
                radius: 3,
              },
              paint: {
                color: live ? color4f(dotHex) : color4f(dotHex, 140 / 255),
                antiAlias: true,
              },
            });
            return {
              hit: HitMode.IgnoreSubtree,
              content,
            };
          },
        }),
        Text(scope, {
          text: () => (props.item().isLive ? '直播中' : '未开播'),
          fontSize: fixed(TYPOGRAPHY.micro),
          color: () =>
            color4f(props.item().isLive ? props.palette().secondary : props.palette().muted),
          maxLines: fixed(1),
        }),
        Show({
          when: () => {
            const cur = props.item();
            if (!cur.isLive) return null;
            const online = cur.onlineText.trim();
            return online.length > 0 ? online : null;
          },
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
          when: () => {
            const cate = props.item().cateName.trim();
            return cate.length > 0 ? cate : null;
          },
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

// ---------------------------------------------------------------------------
// 5. SearchSkeletonGrid
// ---------------------------------------------------------------------------

export interface SearchSkeletonGridProps {
  readonly tab: Accessor<SearchTabId>;
  readonly viewportWidth: Accessor<number>;
  readonly contentWidth: Accessor<number>;
  readonly palette: Accessor<ThemePalette>;
  readonly count?: number | undefined;
}

function defaultSkeletonCount(tab: SearchTabId, columns: number): number {
  switch (tab) {
    case 'video':
      return Math.max(4, columns * 2);
    case 'user':
      return 6;
    case 'live':
      return 8;
    case 'bangumi':
    case 'ft':
      return 4;
  }
}

function VideoSkeletonCard(
  scope: Scope,
  cardWidth: Accessor<number>,
  palette: Accessor<ThemePalette>,
): LimChild {
  const fill = () => color4f(palette().soft);
  const coverH = computed(() => Math.round((cardWidth() * 9) / 16));
  return Column(
    scope,
    {
      width: cardWidth,
      height: () => computeVideoCardHeight(cardWidth()),
      shrink: 0,
      visual: fixed({ hit: HitMode.IgnoreSubtree }),
    },
    Skeleton(scope, {
      width: cardWidth,
      height: coverH,
      radius: fixed(RADIUS.cover),
      color: fill,
    }),
    Column(
      scope,
      {
        width: cardWidth,
        gap: 6,
        padding: { top: 8 },
        shrink: 0,
        visual: fixed({ hit: HitMode.IgnoreSubtree }),
      },
      Skeleton(scope, {
        width: cardWidth,
        height: fixed(14),
        radius: fixed(6),
        color: fill,
      }),
      Skeleton(scope, {
        width: () => Math.max(40, Math.round(cardWidth() * 0.72)),
        height: fixed(14),
        radius: fixed(6),
        color: fill,
      }),
      Skeleton(scope, {
        width: () => Math.max(36, Math.round(cardWidth() * 0.45)),
        height: fixed(12),
        radius: fixed(5),
        color: fill,
      }),
    ),
  );
}

function UserSkeletonCard(
  scope: Scope,
  viewportWidth: Accessor<number>,
  palette: Accessor<ThemePalette>,
): LimChild {
  const t = taffy();
  const cardMeasure = useMeasuredBox();
  const fill = () => color4f(palette().soft);
  const isSmall = computed(() => viewportWidth() <= 420);
  const avatar = computed(() => (isSmall() ? 42 : 48));
  const btnW = computed(() => (isSmall() ? 70 : 76));
  const btnH = computed(() => (viewportWidth() <= SEARCH_LIVE_MOBILE_BREAKPOINT ? 40 : 36));

  return LimNode(
    {
      style: () => {
        const small = isSmall();
        const padX = small ? 14.5 : 17.8;
        const padY = small ? 14.5 : 16.2;
        const gap = small ? 11.2 : 14.4;
        return {
          display: t.Display.Flex,
          flexDirection: t.FlexDirection.Row,
          alignItems: t.AlignItems.Center,
          flexShrink: 0,
          gap: { width: t.LengthPercentage.length(gap) },
          size: { width: t.Dimension.percent(1) },
          padding: {
            left: t.LengthPercentage.length(padX),
            right: t.LengthPercentage.length(padX),
            top: t.LengthPercentage.length(padY),
            bottom: t.LengthPercentage.length(padY),
          },
        };
      },
      visual: (): VisualSpec => {
        const p = propsPalette(palette);
        return buildRoundedPanelVisual({
          box: cardMeasure.box(),
          radius: 12,
          fillColor: color4f(p.surface),
          borderColor: color4f(p.line),
          hit: HitMode.IgnoreSubtree,
        });
      },
      onMountNode: cardMeasure.onMountNode,
      onUnmountNode: cardMeasure.onUnmountNode,
    },
    Skeleton(scope, {
      width: avatar,
      height: avatar,
      radius: () => avatar() * 0.5,
      color: fill,
    }),
    Column(
      scope,
      {
        grow: 1,
        shrink: 1,
        minWidth: 0,
        gap: 6,
        visual: fixed({ hit: HitMode.IgnoreSubtree }),
      },
      Skeleton(scope, { width: fixed(104), height: fixed(14), radius: fixed(6), color: fill }),
      Skeleton(scope, { width: fixed('100%'), height: fixed(12), radius: fixed(6), color: fill }),
      Skeleton(scope, { width: fixed(88), height: fixed(11), radius: fixed(5.5), color: fill }),
    ),
    Skeleton(scope, {
      width: btnW,
      height: btnH,
      radius: () => btnH() * 0.5,
      color: fill,
    }),
  );
}

function propsPalette(palette: Accessor<ThemePalette>): ThemePalette {
  return palette();
}

function PgcSkeletonCard(
  scope: Scope,
  viewportWidth: Accessor<number>,
  palette: Accessor<ThemePalette>,
): LimChild {
  const t = taffy();
  const cardMeasure = useMeasuredBox();
  const fill = () => color4f(palette().soft);
  const dims = computed(() => posterDims(viewportWidth()));

  return LimNode(
    {
      style: () => {
        const d = dims();
        return {
          display: t.Display.Flex,
          flexDirection: t.FlexDirection.Row,
          alignItems: t.AlignItems.FlexStart,
          flexShrink: 0,
          gap: { width: t.LengthPercentage.length(d.gap) },
          size: { width: t.Dimension.percent(1) },
          padding: {
            left: t.LengthPercentage.length(d.pad),
            right: t.LengthPercentage.length(d.pad),
            top: t.LengthPercentage.length(d.pad),
            bottom: t.LengthPercentage.length(d.pad),
          },
        };
      },
      visual: (): VisualSpec => {
        const p = palette();
        return buildRoundedPanelVisual({
          box: cardMeasure.box(),
          radius: 12,
          fillColor: color4f(p.surface),
          borderColor: color4f(p.line),
          hit: HitMode.IgnoreSubtree,
        });
      },
      onMountNode: cardMeasure.onMountNode,
      onUnmountNode: cardMeasure.onUnmountNode,
    },
    Skeleton(scope, {
      width: () => dims().posterWidth,
      height: () => dims().posterHeight,
      radius: fixed(10),
      color: fill,
    }),
    Column(
      scope,
      {
        grow: 1,
        shrink: 1,
        minWidth: 0,
        gap: 10,
        padding: { top: 2 },
        visual: fixed({ hit: HitMode.IgnoreSubtree }),
      },
      Skeleton(scope, { width: fixed('100%'), height: fixed(14), radius: fixed(6), color: fill }),
      Skeleton(scope, { width: fixed('100%'), height: fixed(13), radius: fixed(6), color: fill }),
      Skeleton(scope, { width: fixed(110), height: fixed(12), radius: fixed(6), color: fill }),
    ),
  );
}

function LiveSkeletonCard(
  scope: Scope,
  cardWidth: Accessor<number>,
  viewportWidth: Accessor<number>,
  palette: Accessor<ThemePalette>,
): LimChild {
  const fill = () => color4f(palette().soft);
  const isMobile = computed(() => viewportWidth() <= SEARCH_LIVE_MOBILE_BREAKPOINT);
  const coverW = computed(() => {
    const vp = viewportWidth();
    if (vp <= 360) return 104;
    if (vp <= SEARCH_LIVE_MOBILE_BREAKPOINT) return 120;
    return Math.max(1, cardWidth());
  });
  const coverH = computed(() => Math.round((coverW() * 9) / 16));
  const gap = computed(() => (viewportWidth() <= 360 ? 10 : isMobile() ? 12 : 10));

  return Flex(
    scope,
    {
      direction: () => (isMobile() ? 'row' : 'column'),
      align: 'start',
      gap,
      width: '100%',
      shrink: 0,
      visual: fixed({ hit: HitMode.IgnoreSubtree }),
    },
    Skeleton(scope, {
      width: coverW,
      height: coverH,
      radius: () => (isMobile() ? 10 : 12),
      color: fill,
    }),
    Column(
      scope,
      {
        grow: 1,
        shrink: 1,
        minWidth: 0,
        width: () => (isMobile() ? 'auto' : '100%'),
        gap: 6,
        visual: fixed({ hit: HitMode.IgnoreSubtree }),
      },
      Skeleton(scope, { width: fixed('100%'), height: fixed(13), radius: fixed(6), color: fill }),
      Skeleton(scope, { width: fixed(120), height: fixed(13), radius: fixed(6), color: fill }),
      Row(
        scope,
        { align: 'center', gap: 6, visual: fixed({ hit: HitMode.IgnoreSubtree }) },
        Skeleton(scope, { width: fixed(18), height: fixed(18), radius: fixed(9), color: fill }),
        Skeleton(scope, { width: fixed(84), height: fixed(12), radius: fixed(6), color: fill }),
      ),
      Skeleton(scope, { width: fixed(72), height: fixed(11.5), radius: fixed(5.5), color: fill }),
    ),
  );
}

export function SearchSkeletonGrid(scope: Scope, props: SearchSkeletonGridProps): LimChild {
  const metrics = computed<SearchGridMetrics>(() => {
    const tab = props.tab();
    const vp = props.viewportWidth();
    const cw = props.contentWidth();
    if (tab === 'video') {
      return computeSearchVideoGridMetrics(vp, cw);
    }
    return computeSearchResultGridMetrics(tab, vp, cw);
  });

  const placeholders = computed<readonly number[]>(() => {
    const total = props.count ?? defaultSkeletonCount(props.tab(), metrics().columns);
    return Array.from({ length: Math.max(1, total) }, (_, i) => i);
  });

  const cardWidth = computed(() => metrics().cardWidth);

  return Grid(
    scope,
    {
      columns: () => metrics().columns,
      columnGap: () => metrics().columnGap,
      rowGap: () => metrics().rowGap,
      width: '100%',
      style: fixed({ flexShrink: 0 }),
      visual: fixed({ hit: HitMode.IgnoreSubtree }),
    },
    For({
      each: placeholders,
      key: (idx) => `${props.tab()}-sk-${idx}`,
      children: (itemScope) => {
        const currentTab = untrack(props.tab);
        if (currentTab === 'video') {
          return VideoSkeletonCard(itemScope, cardWidth, props.palette);
        }
        if (currentTab === 'user') {
          return UserSkeletonCard(itemScope, props.viewportWidth, props.palette);
        }
        if (currentTab === 'live') {
          return LiveSkeletonCard(itemScope, cardWidth, props.viewportWidth, props.palette);
        }
        return PgcSkeletonCard(itemScope, props.viewportWidth, props.palette);
      },
    }),
  );
}
