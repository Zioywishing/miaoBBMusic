/**
 * Pure UI video card component (`VideoCard`) aligned with `docs/ui-guidelines.md`,
 * `docs/motion-guidelines.md`, and `src/tiles.rs`.
 *
 * Enforces an explicit `Position.Relative` containing block around the 16:9 cover so
 * `<CoverOverlayDecor>` (bottom-left play count with narrow-card auto-hide, bottom-right
 * duration, optional top-left badge, bottom progress bar, 1px hairline stroke) and the
 * desktop 120 ms alpha-tweened hover action button anchor deterministically inside the
 * unified 120 ms press (`98.4%`) / hover (`100.9%`) scale wrapper.
 */

import {
  LimNode,
  Show,
  computed,
  createSlot,
  fixed,
  shallowArrayEqual,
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
  skia,
  taffy,
  type NodeHandle,
  type NodeShape,
  type TaffyStyle,
  type VisualSpec,
} from '@lim/ui-core';
import {
  A11yRole,
  useInteractive,
  type InteractionRegistry,
  type PointerDetail,
} from '@lim/signals-widgets';
import { registerTransientCaptureMask } from '../native/interactions';
import { measureAnchorRect } from '../native/measureAnchor';
import { bindCoverDecorSpec, type CoverOverlayDecorSpec } from '../native/mediaImage';
import { createMatrixTweenController, createScalarTweenController } from '../native/motion';
import { DURATION, SCALE } from '../theme/motion';
import { RADIUS, color4f, type ThemePalette } from '../theme/tokens';
import {
  formatDurationSeconds,
  formatPlayCount as formatPlayCountUtil,
  formatPublishDate as formatPublishDateUtil,
} from '../utils/format';
import {
  COVER_DECOR_DEFAULT_BADGE_SHADE,
  COVER_DECOR_DEFAULT_PROGRESS_TRACK,
  CoverOverlayDecor,
  resolveCoverHairlineBorder,
} from './CoverOverlayDecor';
import { Column, Row, type MaybeProp } from './Flex';
import { Icon } from './Icon';
import { Image } from './Image';
import { Text } from './Text';

export interface VideoCardAnchorRect {
  readonly x: number;
  readonly y: number;
  readonly width: number;
  readonly height: number;
}

export interface VideoCardProps {
  readonly width: Accessor<number>;
  readonly coverAsset: Accessor<string>;
  readonly title: Accessor<string>;
  readonly author: Accessor<string>;
  /** Optional opaque media ID (`BV...`, `ep...`, `ss...`) exposing the cover node as a shared transition anchor. */
  readonly mediaKey?: Accessor<string | undefined> | undefined;
  /** Optional instance key disambiguating multiple visible cards sharing the same `mediaKey`. */
  readonly mediaInstanceKey?: Accessor<string | undefined> | undefined;
  /** Optional 1-based rank badge shown inline before the title on Ranking charts. */
  readonly rank?: Accessor<number | null | undefined> | undefined;
  /** Optional 2-line editorial note rendered below the author row on Ranking charts. */
  readonly editorialNote?: Accessor<string | null | undefined> | undefined;
  readonly playCount?: Accessor<number | string | null | undefined> | undefined;
  readonly duration?: Accessor<number | string | null | undefined> | undefined;
  readonly publishDate?: Accessor<number | string | null | undefined> | undefined;
  readonly progress?: Accessor<number | null | undefined> | undefined;
  readonly badgeText?: Accessor<string | null | undefined> | undefined;
  readonly coarse?: Accessor<boolean> | undefined;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly reduced: Accessor<boolean>;
  readonly onClick: () => void;
  readonly onAuthorClick?: (() => void) | undefined;
  readonly onContextMenu?: ((anchor: VideoCardAnchorRect) => void) | undefined;
  readonly style?: MaybeProp<TaffyStyle | undefined> | undefined;
}

export interface VideoCardHeightOptions {
  readonly hasEditorialNote?: boolean | undefined;
  readonly mobile?: boolean | undefined;
}

const COVER_ASPECT_RATIO = 9 / 16;
/** Compact 0.4.0 caption block estimate (8dp top gap + 13.44*1.42 title + 4dp gap + 16.8dp meta row). */
const VIDEO_CARD_CAPTION_HEIGHT = 50;
const VIDEO_CARD_EDITORIAL_NOTE_EXTRA_HEIGHT = 32;
const VIDEO_CARD_TITLE_FONT_SIZE = 13.44;
const VIDEO_CARD_TITLE_LINE_HEIGHT_RATIO = 1.42;
const VIDEO_CARD_META_FONT_SIZE = 11.5;
const VIDEO_CARD_META_LINE_HEIGHT_RATIO = 1.4;

const BADGE_TEXT_COLOR = color4f('#ffffff');
const BADGE_RADIUS = 6;
const BADGE_FONT_SIZE = 11;
const PROGRESS_HEIGHT = 3;

const MORE_BUTTON_SIZE = 28;
const MORE_BUTTON_RADIUS = 14;
const MORE_ICON_SIZE = 16;
const MICRO_DURATION_SECS = DURATION.micro / 1000;

function pad2(n: number): string {
  return n < 10 ? `0${n}` : `${n}`;
}

export function formatPlayCount(count: number | null | undefined): string {
  return formatPlayCountUtil(count);
}

export function formatDuration(seconds: number | null | undefined): string {
  return formatDurationSeconds(seconds);
}

export function formatPublishDate(
  timestampSec: number | null | undefined,
  referenceYear?: number,
): string {
  if (referenceYear !== undefined && Number.isFinite(referenceYear)) {
    const refDate = new Date(0);
    refDate.setFullYear(Math.floor(referenceYear), 0, 1);
    return formatPublishDateUtil(timestampSec, refDate);
  }
  return formatPublishDateUtil(timestampSec);
}

export function computeVideoCardHeight(
  cardWidth: number,
  options?: VideoCardHeightOptions,
): number {
  const safeWidth = Number.isFinite(cardWidth) ? Math.max(0, cardWidth) : 0;
  const extra = options?.hasEditorialNote === true ? VIDEO_CARD_EDITORIAL_NOTE_EXTRA_HEIGHT : 0;
  return safeWidth * COVER_ASPECT_RATIO + VIDEO_CARD_CAPTION_HEIGHT + extra;
}

export function VideoCard(scope: Scope, props: VideoCardProps): LimChild {
  const t = taffy();

  const cardWidth = computed(() => {
    const w = props.width();
    return Number.isFinite(w) ? Math.max(1, w) : 1;
  });
  const coverHeight = computed(() => cardWidth() * COVER_ASPECT_RATIO);
  const rankNumber = computed<number | null>(() => {
    const raw = props.rank?.();
    return raw !== null && raw !== undefined && Number.isFinite(raw) && raw > 0
      ? Math.floor(raw)
      : null;
  });
  const editorialNoteText = computed(() => {
    const raw = props.editorialNote?.();
    return raw !== null && raw !== undefined ? raw.trim() : '';
  });
  const mediaKeyText = computed(() => {
    const raw = props.mediaKey?.();
    return raw !== null && raw !== undefined ? raw.trim() : '';
  });
  const mediaInstanceKeyText = computed(() => {
    const raw = props.mediaInstanceKey?.();
    return raw !== null && raw !== undefined ? raw.trim() : '';
  });
  const totalHeight = computed(() =>
    computeVideoCardHeight(cardWidth(), {
      hasEditorialNote: editorialNoteText().length > 0,
    }),
  );
  const isCoarse = computed(() => props.coarse?.() ?? false);

  const playCountText = computed(() => {
    const raw = props.playCount?.();
    if (raw === null || raw === undefined) return '';
    return typeof raw === 'number' ? formatPlayCount(raw) : raw.trim();
  });

  const durationText = computed(() => {
    const raw = props.duration?.();
    if (raw === null || raw === undefined) return '';
    return typeof raw === 'number' ? formatDuration(raw) : raw.trim();
  });

  const publishDateText = computed(() => {
    const raw = props.publishDate?.();
    if (raw === null || raw === undefined) return '';
    return typeof raw === 'number' ? formatPublishDate(raw) : raw.trim();
  });

  const topBadgeText = computed(() => {
    const raw = props.badgeText?.();
    return raw !== null && raw !== undefined ? raw.trim() : '';
  });

  const progressRatio = computed<number | null>(() => {
    const raw = props.progress?.();
    if (raw === null || raw === undefined || !Number.isFinite(raw) || raw <= 0) {
      return null;
    }
    return Math.min(1, raw);
  });

  const coverBorderColor = computed(() => resolveCoverHairlineBorder(props.palette()));
  const coverDecorSpec = computed<CoverOverlayDecorSpec>(() => {
    const leftText = playCountText();
    const rightText = durationText();
    const topLeftText = topBadgeText();
    const prog = progressRatio();
    return {
      ...(leftText.length > 0 ? { leftText, leftIcon: 'play' as const } : {}),
      ...(rightText.length > 0 ? { durationText: rightText, rightText } : {}),
      ...(topLeftText.length > 0 ? { topLeftText } : {}),
      badgeInset: 6,
      badgeRadius: BADGE_RADIUS,
      badgeFontSize: BADGE_FONT_SIZE,
      ...(prog !== null
        ? {
            progress: prog,
            progressColor: color4f(props.palette().accent),
            progressTrackColor: COVER_DECOR_DEFAULT_PROGRESS_TRACK,
            progressHeight: PROGRESS_HEIGHT,
            progressInsetX: 0,
            progressBottom: 0,
            progressRadius: 0,
          }
        : {}),
      borderColor: coverBorderColor(),
    };
  });

  bindCoverDecorSpec(
    scope,
    () => [mediaInstanceKeyText(), mediaKeyText(), props.coverAsset()],
    coverDecorSpec,
    () => ({ width: cardWidth(), height: coverHeight(), radius: RADIUS.cover }),
  );

  let cardHandle: NodeHandle | null = null;
  let cancelledByScroll = false;

  const interactive = useInteractive(scope, props.interactions, {
    onClick: () => {
      props.onClick();
    },
    ...(props.onContextMenu !== undefined
      ? {
          onContextMenu: (handle: NodeHandle, pointer: PointerDetail) => {
            props.onContextMenu?.(
              measureAnchorRect(handle, pointer, {
                fallbackWidth: cardWidth(),
                fallbackHeight: totalHeight(),
              }),
            );
          },
          onLongPress: (pointer: PointerDetail) => {
            if (cancelledByScroll) return;
            props.onContextMenu?.(
              measureAnchorRect(cardHandle, pointer, {
                fallbackWidth: cardWidth(),
                fallbackHeight: totalHeight(),
              }),
            );
          },
        }
      : {}),
    onPressChange: (pressed, detail) => {
      if (pressed) {
        cancelledByScroll = false;
      } else if (
        detail?.reason === 'scroll' ||
        detail?.reason === 'cancel' ||
        detail?.reason === 'slop'
      ) {
        cancelledByScroll = true;
      }
    },
    trackPress: true,
    trackHover: true,
    pressInScroll: true,
    a11y: () => ({
      role: A11yRole.Button,
      label: props.title(),
      description: props.author(),
    }),
  });

  const captureHandle = (handle: NodeHandle): (() => void) => {
    cardHandle = handle;
    return () => {
      if (cardHandle === handle) {
        cardHandle = null;
      }
    };
  };

  // Unified 120 ms ease press (98.4%) / hover (100.9%) scale wrapping the full visual cover body
  // (image + <CoverOverlayDecor> border/badges/progress + hover overflow button).
  const coverScaleSlot = createSlot(scope, SlotKind.Matrix, skia().Matrix.identity());
  const coverScaleTween = createMatrixTweenController(scope, coverScaleSlot.handle, {
    pivot: [untrack(cardWidth) * 0.5, untrack(coverHeight) * 0.5],
    initial: [SCALE.rest, SCALE.rest, 0, 0],
    curve: 'ease',
    durationSecs: MICRO_DURATION_SECS,
  });

  watch(
    scope,
    () => [cardWidth(), coverHeight()] as const,
    ([w, h]) => {
      coverScaleTween.setPivot([w * 0.5, h * 0.5]);
    },
    { equals: shallowArrayEqual },
  );

  watch(
    scope,
    () => [interactive.pressed(), !isCoarse() && interactive.hovered(), props.reduced()] as const,
    ([pressed, hovered, isReduced]) => {
      const target = isReduced
        ? SCALE.rest
        : pressed
          ? SCALE.press
          : hovered
            ? SCALE.hover
            : SCALE.rest;
      const pivot: readonly [number, number] = [
        untrack(cardWidth) * 0.5,
        untrack(coverHeight) * 0.5,
      ];
      if (isReduced) {
        coverScaleTween.snap([target, target, 0, 0], pivot);
      } else {
        coverScaleTween.start([target, target, 0, 0], {
          durationSecs: MICRO_DURATION_SECS,
          curve: 'ease',
          pivot,
          reducedMotion: false,
        });
      }
    },
    { equals: shallowArrayEqual },
  );

  const coverContainerStyle = computed<TaffyStyle>(() => ({
    display: t.Display.Flex,
    position: t.Position.Relative,
    flexShrink: 0,
    size: {
      width: t.Dimension.length(cardWidth()),
      height: t.Dimension.length(coverHeight()),
    },
  }));

  const coverContainerVisual = computed<VisualSpec>(() => {
    const w = cardWidth();
    const h = coverHeight();
    const r = Math.min(RADIUS.cover, w * 0.5, h * 0.5);
    const shape: NodeShape =
      r > 0
        ? { kind: 'RRect', rect: { x: 0, y: 0, width: w, height: h }, radius: r }
        : { kind: 'SelfBox' };

    return {
      shape,
      clip: ClipScope.Children,
      hit: HitMode.PassThroughSelf,
      transform: coverScaleSlot.handle,
    };
  });

  // Desktop HoverMore button with 120 ms lim-motion alpha Tween (respects reducedMotion).
  const showHoverMore = computed(
    () => props.onContextMenu !== undefined && !isCoarse() && interactive.hovered(),
  );
  const hoverMoreMounted = signal<boolean>(untrack(showHoverMore));
  const hoverMoreAlphaSlot = createSlot(scope, SlotKind.Scalar, untrack(showHoverMore) ? 1 : 0);
  const hoverMoreAlphaTween = createScalarTweenController(scope, hoverMoreAlphaSlot.handle, {
    initial: untrack(showHoverMore) ? 1 : 0,
    curve: 'ease',
    durationSecs: MICRO_DURATION_SECS,
  });

  registerTransientCaptureMask(scope, () => {
    const savedScale = coverScaleSlot.disposed ? null : coverScaleSlot.get();
    const savedMore = hoverMoreAlphaSlot.disposed ? null : hoverMoreAlphaSlot.get();
    if (!coverScaleSlot.disposed) {
      coverScaleSlot.set(skia().Matrix.identity());
    }
    if (!hoverMoreAlphaSlot.disposed) {
      hoverMoreAlphaSlot.set(0);
    }
    return () => {
      if (savedScale !== null && !coverScaleSlot.disposed) {
        coverScaleSlot.set(savedScale);
      }
      if (savedMore !== null && !hoverMoreAlphaSlot.disposed) {
        hoverMoreAlphaSlot.set(savedMore);
      }
    };
  });

  watch(
    scope,
    () => [showHoverMore(), props.reduced()] as const,
    ([visible, isReduced]) => {
      if (visible) {
        hoverMoreMounted(true);
        if (isReduced) {
          hoverMoreAlphaTween.snap(1);
        } else {
          hoverMoreAlphaTween.start(1, {
            durationSecs: MICRO_DURATION_SECS,
            curve: 'ease',
            reducedMotion: false,
          });
        }
      } else if (isReduced) {
        hoverMoreAlphaTween.snap(0);
        hoverMoreMounted(false);
      } else if (untrack(hoverMoreMounted)) {
        hoverMoreAlphaTween.start(
          0,
          {
            durationSecs: MICRO_DURATION_SECS,
            curve: 'ease',
            reducedMotion: false,
          },
          () => {
            if (!untrack(showHoverMore)) {
              hoverMoreMounted(false);
            }
          },
        );
      }
    },
    { equals: shallowArrayEqual },
  );

  return Column(
    scope,
    {
      width: cardWidth,
      height: totalHeight,
      shrink: 0,
      ...(props.style !== undefined ? { style: props.style } : {}),
      visual: fixed({ hit: HitMode.Auto }),
      attach: [captureHandle, interactive.attach],
    },
    LimNode(
      {
        style: coverContainerStyle,
        visual: coverContainerVisual,
      },
      Image(scope, {
        assetKey: props.coverAsset,
        role: fixed('cover'),
        width: cardWidth,
        height: coverHeight,
        radius: fixed(RADIUS.cover),
        fit: fixed('cover'),
        backdrop: () => color4f(props.palette().soft),
        mediaKey: mediaKeyText,
        mediaTitle: props.title,
        ...(props.mediaInstanceKey !== undefined ? { mediaInstanceKey: mediaInstanceKeyText } : {}),
      }),
      CoverOverlayDecor(scope, {
        width: cardWidth,
        height: coverHeight,
        radius: fixed(RADIUS.cover),
        spec: coverDecorSpec,
        palette: props.palette,
      }),
      Show({
        when: hoverMoreMounted,
        children: (moreScope) => {
          const moreInteractive = useInteractive(moreScope, props.interactions, {
            onClick: (btnHandle, pointer) => {
              props.onContextMenu?.(
                measureAnchorRect(btnHandle, pointer, {
                  fallbackWidth: MORE_BUTTON_SIZE,
                  fallbackHeight: MORE_BUTTON_SIZE,
                }),
              );
            },
            trackPress: true,
            trackHover: false,
            pressInScroll: true,
            a11y: () => ({
              role: A11yRole.Button,
              label: '更多操作',
            }),
          });

          return LimNode(
            {
              style: fixed<TaffyStyle>({
                display: t.Display.Flex,
                position: t.Position.Absolute,
                alignItems: t.AlignItems.Center,
                justifyContent: t.JustifyContent.Center,
                inset: {
                  top: t.LengthPercentageAuto.length(6),
                  right: t.LengthPercentageAuto.length(6),
                },
                size: {
                  width: t.Dimension.length(MORE_BUTTON_SIZE),
                  height: t.Dimension.length(MORE_BUTTON_SIZE),
                },
              }),
              visual: (): VisualSpec => ({
                shape: {
                  kind: 'RRect',
                  rect: { x: 0, y: 0, width: MORE_BUTTON_SIZE, height: MORE_BUTTON_SIZE },
                  radius: MORE_BUTTON_RADIUS,
                },
                hit: showHoverMore() ? HitMode.Auto : HitMode.IgnoreSubtree,
                layer: { opacity: hoverMoreAlphaSlot.handle },
                underlay: [
                  {
                    op: 'shape',
                    paint: {
                      color: moreInteractive.pressed()
                        ? color4f('#0e0f12', 0x90 / 255)
                        : COVER_DECOR_DEFAULT_BADGE_SHADE,
                      antiAlias: true,
                    },
                  },
                ],
              }),
              attach: moreInteractive.attach,
            },
            Icon(moreScope, {
              name: fixed('more'),
              size: fixed(MORE_ICON_SIZE),
              color: fixed(BADGE_TEXT_COLOR),
            }),
          );
        },
      }),
    ),
    Column(
      scope,
      {
        width: cardWidth,
        gap: 4,
        padding: { top: 8 },
        shrink: 0,
      },
      props.rank !== undefined
        ? Row(
            scope,
            {
              width: cardWidth,
              align: 'start',
              gap: 6,
              shrink: 0,
            },
            Show({
              when: rankNumber,
              children: (rankScope, rankVal) =>
                Text(rankScope, {
                  text: () => pad2(rankVal()),
                  fontSize: fixed(14.5),
                  fontWeight: () => (rankVal() <= 3 ? 650 : 500),
                  lineHeight: fixed(14.5 * VIDEO_CARD_TITLE_LINE_HEIGHT_RATIO),
                  color: () =>
                    color4f(rankVal() <= 3 ? props.palette().ink : props.palette().muted),
                  maxLines: fixed(1),
                  style: fixed({ flexShrink: 0 }),
                }),
            }),
            Text(scope, {
              text: props.title,
              fontSize: fixed(VIDEO_CARD_TITLE_FONT_SIZE),
              fontWeight: fixed(500),
              lineHeight: fixed(VIDEO_CARD_TITLE_FONT_SIZE * VIDEO_CARD_TITLE_LINE_HEIGHT_RATIO),
              color: () => color4f(props.palette().ink),
              maxWidth: () => (rankNumber() !== null ? Math.max(1, cardWidth() - 26) : cardWidth()),
              maxLines: fixed(2),
              style: fixed({
                flexGrow: 1,
                flexShrink: 1,
                minSize: { width: t.Dimension.length(0) },
              }),
            }),
          )
        : Text(scope, {
            text: props.title,
            fontSize: fixed(VIDEO_CARD_TITLE_FONT_SIZE),
            fontWeight: fixed(500),
            lineHeight: fixed(VIDEO_CARD_TITLE_FONT_SIZE * VIDEO_CARD_TITLE_LINE_HEIGHT_RATIO),
            color: () => color4f(props.palette().ink),
            maxWidth: cardWidth,
            maxLines: fixed(2),
            style: () => ({
              flexShrink: 0,
              size: { width: t.Dimension.length(cardWidth()) },
            }),
          }),
      Row(
        scope,
        {
          width: cardWidth,
          align: 'center',
          gap: 6,
          shrink: 0,
        },
        (() => {
          if (props.onAuthorClick === undefined) {
            return Text(scope, {
              text: props.author,
              fontSize: fixed(VIDEO_CARD_META_FONT_SIZE),
              fontWeight: fixed(400),
              lineHeight: fixed(12 * VIDEO_CARD_META_LINE_HEIGHT_RATIO),
              color: () => color4f(props.palette().muted),
              maxLines: fixed(1),
              maxWidth: () => (publishDateText().length === 0 ? cardWidth() : undefined),
              style: fixed({
                flexGrow: 1,
                flexShrink: 1,
                minSize: { width: t.Dimension.length(0) },
              }),
            });
          }
          const authorClick = props.onAuthorClick;
          const authorInteractive = useInteractive(scope, props.interactions, {
            onClick: () => authorClick(),
            trackHover: true,
            trackPress: false,
            pressInScroll: true,
            a11y: () => ({
              role: A11yRole.Button,
              label: props.author(),
            }),
          });
          return LimNode(
            {
              style: fixed<TaffyStyle>({
                display: t.Display.Flex,
                flexGrow: 1,
                flexShrink: 1,
                minSize: { width: t.Dimension.length(0) },
              }),
              visual: fixed({ hit: HitMode.Auto }),
              attach: authorInteractive.attach,
            },
            Text(scope, {
              text: props.author,
              fontSize: fixed(VIDEO_CARD_META_FONT_SIZE),
              fontWeight: fixed(400),
              lineHeight: fixed(12 * VIDEO_CARD_META_LINE_HEIGHT_RATIO),
              color: () =>
                color4f(
                  !isCoarse() && authorInteractive.hovered()
                    ? props.palette().ink
                    : props.palette().muted,
                ),
              maxLines: fixed(1),
              maxWidth: () => (publishDateText().length === 0 ? cardWidth() : undefined),
              style: fixed({
                flexGrow: 1,
                flexShrink: 1,
                minSize: { width: t.Dimension.length(0) },
              }),
            }),
          );
        })(),
        Show({
          when: () => {
            const d = publishDateText();
            return d.length > 0 ? d : null;
          },
          children: (dateScope, dateText) =>
            Text(dateScope, {
              text: dateText,
              fontSize: fixed(VIDEO_CARD_META_FONT_SIZE),
              fontWeight: fixed(400),
              lineHeight: fixed(12 * VIDEO_CARD_META_LINE_HEIGHT_RATIO),
              color: () => color4f(props.palette().muted),
              maxLines: fixed(1),
              style: fixed({
                flexShrink: 0,
              }),
            }),
        }),
      ),
      Show({
        when: () => {
          const note = editorialNoteText();
          return note.length > 0 ? note : null;
        },
        children: (noteScope, noteText) =>
          Text(noteScope, {
            text: noteText,
            fontSize: fixed(12),
            fontWeight: fixed(400),
            lineHeight: fixed(12 * VIDEO_CARD_META_LINE_HEIGHT_RATIO),
            color: () => color4f(props.palette().muted),
            maxWidth: cardWidth,
            maxLines: fixed(2),
            style: fixed({
              flexShrink: 0,
            }),
          }),
      }),
    ),
  );
}
