/**
 * Single source-of-truth pure-TS cover decoration overlay (`CoverOverlayDecor`).
 *
 * Renders ALL cover visual decorations identically on both static cards
 * (`VideoCard`, `CoverCard`, `History`, `Favorites`, `WatchLater`, `Collection`,
 * `Me`, `VideoDetail/relatedTab`) and flying cover transitions
 * (`CoverTransitionOverlay`), eliminating Rust `CoverDecor` duplication:
 * - Optional translucent cover tint (`tintColor`, e.g. watched state);
 * - Bottom watch progress bar (`progress`, `progressColor`, `progressTrackColor`,
 *   `progressHeight`, `progressInsetX`, `progressBottom`, `progressRadius`);
 * - Top-left badge (`topLeftText`, `topLeftTone`);
 * - Bottom-left play count badge (unified Lucide `play` icon + auto-hides on
 *   narrow cards to preserve bottom-right duration without collision);
 * - Bottom-right duration badge (`durationText` / `rightText`);
 * - 1px hairline rounded inner cover stroke (`borderColor`, `radius`).
 *
 * Strictly zero store/feature/layout/page/router imports.
 */

import {
  ClipScope,
  HitMode,
  taffy,
  type Color4f,
  type DrawOp,
  type NodeShape,
  type SlotHandle,
  type TaffyStyle,
  type TaffyStyleFull,
  type VisualSpec,
} from '@lim/ui-core';
import {
  LimNode,
  Show,
  computed,
  fixed,
  readProp,
  readPropOr,
  type LimChild,
  type Prop,
  type Scope,
} from '@lim/signals-runtime';
import type { CoverOverlayBadgeTone, CoverOverlayDecorSpec } from '../native/mediaImage';
import { color4f, type ThemePalette } from '../theme/tokens';
import { clamp01, sanitizeNonNegative } from '../utils/collections';
import { COVER_BADGE_DARK_BG, CoverOverlayBadge } from './CoverOverlayBadge';
import { mergeTaffyStyle } from './Flex';

export type { CoverOverlayBadgeTone, CoverOverlayDecorSpec };

export interface CoverOverlayDecorProps {
  readonly width: Prop<number>;
  readonly height: Prop<number>;
  readonly radius?: Prop<number | undefined> | undefined;
  readonly spec: Prop<CoverOverlayDecorSpec | null | undefined>;
  readonly palette?: Prop<ThemePalette | undefined> | undefined;
  /** Optional native opacity slot (e.g. 120Hz `decorAlphaSlot` in `CoverTransitionOverlay`). */
  readonly opacitySlot?: SlotHandle<'scalar'> | undefined;
  readonly style?: Prop<TaffyStyle | undefined> | undefined;
}

export const COVER_DECOR_DEFAULT_BADGE_SHADE: Color4f = COVER_BADGE_DARK_BG;
export const COVER_DECOR_DEFAULT_PROGRESS_TRACK: Color4f = color4f('#0e0f1294');
export const COVER_DECOR_ME_PROGRESS_TRACK: Color4f = color4f('#ffffff', 110 / 255);

const DEFAULT_BADGE_INSET = 6;
const DEFAULT_BADGE_RADIUS = 6;
const DEFAULT_BADGE_FONT_SIZE = 11;
const PLAY_ICON_SIZE = 12;
const PLAY_ICON_GAP = 3;
const MIN_BOTTOM_BADGE_GAP = 6;
const DEFAULT_PROGRESS_HEIGHT = 3;
const DEFAULT_PROGRESS_FILL = color4f('#181a1f');

export function resolveCoverHairlineBorder(palette: ThemePalette): Color4f {
  return palette.dark ? color4f('#ffffff', 20 / 255) : color4f('#0f172a', 20 / 255);
}

/**
 * Estimates rendered width (dp) of a single cover corner badge so narrow cards
 * can deterministically prioritize bottom-right duration over bottom-left play count.
 */
export function estimateCoverBadgeWidth(
  text: string,
  fontSize = DEFAULT_BADGE_FONT_SIZE,
  withPlayIcon = false,
): number {
  const trimmed = text.trim();
  if (trimmed.length === 0) return 0;
  let units = 0;
  for (let i = 0; i < trimmed.length; i++) {
    const code = trimmed.charCodeAt(i);
    if (code > 0x7f) {
      units += 1.0;
    } else if (code === 0x3a /* : */ || code === 0x2e /* . */ || code === 0x20 /* space */) {
      units += 0.38;
    } else {
      units += 0.62;
    }
  }
  const padLeft = withPlayIcon ? 5 : 6;
  const padRight = 6;
  const iconExtra = withPlayIcon ? PLAY_ICON_SIZE + PLAY_ICON_GAP : 0;
  return Math.ceil(units * fontSize) + padLeft + padRight + iconExtra;
}

export interface CoverBadgeFitOptions {
  readonly badgeInset?: number | undefined;
  readonly badgeFontSize?: number | undefined;
  readonly hasLeftIcon?: boolean | undefined;
}

/**
 * Returns `true` when bottom-left play count badge fits alongside bottom-right
 * duration badge without colliding. When cover width is too narrow, bottom-right
 * duration is preserved and bottom-left play count is hidden.
 */
export function shouldShowCoverLeftBadge(
  coverWidth: number,
  leftText: string,
  rightText: string,
  opts?: CoverBadgeFitOptions,
): boolean {
  const left = leftText.trim();
  if (left.length === 0) return false;
  if (!Number.isFinite(coverWidth) || coverWidth <= 0) return false;

  const inset = sanitizeNonNegative(opts?.badgeInset ?? DEFAULT_BADGE_INSET, DEFAULT_BADGE_INSET);
  const fontSize = Math.max(
    8,
    sanitizeNonNegative(opts?.badgeFontSize ?? DEFAULT_BADGE_FONT_SIZE, DEFAULT_BADGE_FONT_SIZE),
  );
  const withIcon = opts?.hasLeftIcon ?? true;
  const leftW = estimateCoverBadgeWidth(left, fontSize, withIcon);
  const right = rightText.trim();
  if (right.length === 0) {
    return coverWidth >= inset * 2 + leftW;
  }
  const rightW = estimateCoverBadgeWidth(right, fontSize, false);
  return coverWidth >= inset * 2 + leftW + rightW + MIN_BOTTOM_BADGE_GAP;
}

function asColor4f(
  tuple: readonly [number, number, number, number] | undefined,
): Color4f | undefined {
  if (tuple === undefined) return undefined;
  return [tuple[0], tuple[1], tuple[2], tuple[3]];
}

export function CoverOverlayDecor(scope: Scope, props: CoverOverlayDecorProps): LimChild {
  const t = taffy();

  const width = computed<number>(() => Math.max(0, sanitizeNonNegative(readProp(props.width), 0)));
  const height = computed<number>(() =>
    Math.max(0, sanitizeNonNegative(readProp(props.height), 0)),
  );
  const radius = computed<number>(() =>
    Math.max(0, sanitizeNonNegative(readPropOr(props.radius, 0), 0)),
  );
  const resolvedSpec = computed<CoverOverlayDecorSpec | null>(() => readProp(props.spec) ?? null);

  const badgeInset = computed<number>(() =>
    sanitizeNonNegative(resolvedSpec()?.badgeInset ?? DEFAULT_BADGE_INSET, DEFAULT_BADGE_INSET),
  );
  const badgeRadius = computed<number>(() =>
    sanitizeNonNegative(resolvedSpec()?.badgeRadius ?? DEFAULT_BADGE_RADIUS, DEFAULT_BADGE_RADIUS),
  );
  const badgeFontSize = computed<number>(() =>
    Math.max(
      8,
      sanitizeNonNegative(
        resolvedSpec()?.badgeFontSize ?? DEFAULT_BADGE_FONT_SIZE,
        DEFAULT_BADGE_FONT_SIZE,
      ),
    ),
  );
  const badgeShade = computed<Color4f | undefined>(() => asColor4f(resolvedSpec()?.badgeShade));

  const topLeftText = computed<string>(() => resolvedSpec()?.topLeftText?.trim() ?? '');
  const topLeftTone = computed<CoverOverlayBadgeTone>(() => resolvedSpec()?.topLeftTone ?? 'dark');

  const rightText = computed<string>(() => {
    const s = resolvedSpec();
    if (s === null) return '';
    const dur = s.durationText?.trim();
    if (dur !== undefined && dur.length > 0) return dur;
    return s.rightText?.trim() ?? '';
  });

  const rawLeftText = computed<string>(() => resolvedSpec()?.leftText?.trim() ?? '');

  const visibleLeftText = computed<string | null>(() => {
    const text = rawLeftText();
    if (text.length === 0) return null;
    const fits = shouldShowCoverLeftBadge(width(), text, rightText(), {
      badgeInset: badgeInset(),
      badgeFontSize: badgeFontSize(),
      hasLeftIcon: true,
    });
    return fits ? text : null;
  });

  const progressRatio = computed<number | null>(() => {
    const raw = resolvedSpec()?.progress;
    if (raw === undefined || !Number.isFinite(raw) || raw <= 0) return null;
    return clamp01(raw);
  });

  const progressHeight = computed<number>(() =>
    Math.max(
      1,
      sanitizeNonNegative(
        resolvedSpec()?.progressHeight ?? DEFAULT_PROGRESS_HEIGHT,
        DEFAULT_PROGRESS_HEIGHT,
      ),
    ),
  );
  const progressInsetX = computed<number>(() =>
    sanitizeNonNegative(resolvedSpec()?.progressInsetX ?? 0, 0),
  );
  const progressBottom = computed<number>(() =>
    sanitizeNonNegative(resolvedSpec()?.progressBottom ?? 0, 0),
  );
  const progressRadius = computed<number>(() =>
    sanitizeNonNegative(resolvedSpec()?.progressRadius ?? 0, 0),
  );
  const progressTrackColor = computed<Color4f>(
    () => asColor4f(resolvedSpec()?.progressTrackColor) ?? COVER_DECOR_DEFAULT_PROGRESS_TRACK,
  );
  const progressFillColor = computed<Color4f>(() => {
    const explicit = asColor4f(resolvedSpec()?.progressColor);
    if (explicit !== undefined) return explicit;
    const pal = readProp(props.palette);
    return pal !== undefined ? color4f(pal.accent) : DEFAULT_PROGRESS_FILL;
  });

  const badgeBottomInset = computed<number>(() => {
    if (progressRatio() !== null) {
      return Math.max(9, progressBottom() + progressHeight() + 6);
    }
    return badgeInset();
  });

  const rootStyle = (): TaffyStyleFull => {
    const st = t.Style.default();
    const extra = readProp(props.style);
    mergeTaffyStyle(st, extra);
    st.display = t.Display.Flex;
    st.position = t.Position.Absolute;
    st.inset.left = t.LengthPercentageAuto.length(0);
    st.inset.top = t.LengthPercentageAuto.length(0);
    st.size.width = t.Dimension.length(width());
    st.size.height = t.Dimension.length(height());
    return st;
  };

  const rootVisual = (): VisualSpec => {
    const w = width();
    const h = height();
    const r = Math.min(radius(), w * 0.5, h * 0.5);
    const s = resolvedSpec();
    const shape: NodeShape =
      r > 0
        ? { kind: 'RRect', rect: { x: 0, y: 0, width: w, height: h }, radius: r }
        : { kind: 'SelfBox' };

    const tint = asColor4f(s?.tintColor);
    const underlay: DrawOp[] =
      tint !== undefined && tint[3] > 0 && w > 0 && h > 0
        ? [{ op: 'shape', paint: { color: tint, antiAlias: true } }]
        : [];

    const border = asColor4f(s?.borderColor);
    const overlay: DrawOp[] =
      border !== undefined && border[3] > 0 && w > 1 && h > 1
        ? [
            {
              op: 'shape',
              geometry:
                r > 0
                  ? {
                      kind: 'RRect',
                      rect: { x: 0.5, y: 0.5, width: w - 1, height: h - 1 },
                      radius: Math.max(0, r - 0.5),
                    }
                  : {
                      kind: 'Rect',
                      rect: { x: 0.5, y: 0.5, width: w - 1, height: h - 1 },
                    },
              paint: {
                style: 'Stroke',
                strokeWidth: 1,
                color: border,
                antiAlias: true,
              },
            },
          ]
        : [];

    return {
      shape,
      clip: ClipScope.Children,
      hit: HitMode.IgnoreSubtree,
      ...(props.opacitySlot !== undefined ? { layer: { opacity: props.opacitySlot } } : {}),
      ...(underlay.length > 0 ? { underlay } : {}),
      ...(overlay.length > 0 ? { overlay } : {}),
    };
  };

  return LimNode(
    {
      style: rootStyle,
      visual: rootVisual,
    },
    // 1. Bottom progress track + accent/white fill
    Show({
      when: progressRatio,
      children: (_progScope, ratioAcc) => {
        const barWidth = computed(() => Math.max(0, width() - progressInsetX() * 2));
        return LimNode({
          style: () => ({
            position: t.Position.Absolute,
            inset: {
              left: t.LengthPercentageAuto.length(progressInsetX()),
              bottom: t.LengthPercentageAuto.length(progressBottom()),
            },
            size: {
              width: t.Dimension.length(barWidth()),
              height: t.Dimension.length(progressHeight()),
            },
          }),
          visual: (): VisualSpec => {
            const bw = barWidth();
            const bh = progressHeight();
            const br = Math.min(progressRadius(), bw * 0.5, bh * 0.5);
            const fillW = bw * clamp01(ratioAcc());
            const content: DrawOp[] = [];
            if (bw > 0 && bh > 0) {
              content.push({
                op: 'shape',
                geometry:
                  br > 0
                    ? { kind: 'RRect', rect: { x: 0, y: 0, width: bw, height: bh }, radius: br }
                    : { kind: 'Rect', rect: { x: 0, y: 0, width: bw, height: bh } },
                paint: {
                  color: progressTrackColor(),
                  antiAlias: true,
                },
              });
              if (fillW > 0) {
                content.push({
                  op: 'shape',
                  geometry:
                    br > 0
                      ? {
                          kind: 'RRect',
                          rect: { x: 0, y: 0, width: fillW, height: bh },
                          radius: Math.min(br, fillW * 0.5),
                        }
                      : { kind: 'Rect', rect: { x: 0, y: 0, width: fillW, height: bh } },
                  paint: {
                    color: progressFillColor(),
                    antiAlias: true,
                  },
                });
              }
            }
            return {
              hit: HitMode.IgnoreSubtree,
              content,
            };
          },
        });
      },
    }),
    // 2. Top-left badge
    Show({
      when: () => {
        const text = topLeftText();
        return text.length > 0 ? text : null;
      },
      children: (badgeScope, textAcc) =>
        CoverOverlayBadge(badgeScope, {
          text: textAcc,
          tone: topLeftTone,
          shade: badgeShade,
          fontSize: badgeFontSize,
          fontWeight: fixed(600),
          radius: badgeRadius,
          palette: props.palette,
          style: () => ({
            position: t.Position.Absolute,
            inset: {
              left: t.LengthPercentageAuto.length(badgeInset()),
              top: t.LengthPercentageAuto.length(badgeInset()),
            },
          }),
        }),
    }),
    // 3. Bottom-left play count (Lucide `play` icon; auto-hidden when narrow card collides with duration)
    Show({
      when: visibleLeftText,
      children: (badgeScope, textAcc) =>
        CoverOverlayBadge(badgeScope, {
          text: textAcc,
          tone: fixed('dark'),
          shade: badgeShade,
          icon: fixed('play'),
          iconSize: fixed(PLAY_ICON_SIZE),
          fontSize: badgeFontSize,
          fontWeight: fixed(550),
          radius: badgeRadius,
          paddingLeft: fixed(5),
          paddingX: fixed(6),
          style: () => ({
            position: t.Position.Absolute,
            inset: {
              left: t.LengthPercentageAuto.length(badgeInset()),
              bottom: t.LengthPercentageAuto.length(badgeBottomInset()),
            },
          }),
        }),
    }),
    // 4. Bottom-right duration badge (prioritized over play count on narrow cards)
    Show({
      when: () => {
        const text = rightText();
        return text.length > 0 ? text : null;
      },
      children: (badgeScope, textAcc) =>
        CoverOverlayBadge(badgeScope, {
          text: textAcc,
          tone: fixed('dark'),
          shade: badgeShade,
          fontSize: badgeFontSize,
          fontWeight: fixed(550),
          radius: badgeRadius,
          style: () => ({
            position: t.Position.Absolute,
            inset: {
              right: t.LengthPercentageAuto.length(badgeInset()),
              bottom: t.LengthPercentageAuto.length(badgeBottomInset()),
            },
          }),
        }),
    }),
  );
}
