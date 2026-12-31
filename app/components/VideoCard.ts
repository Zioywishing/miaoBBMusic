/**
 * Pure UI video card component (`VideoCard`) aligned with `docs/ui-guidelines.md`,
 * `docs/motion-guidelines.md`, and `src/tiles.rs`.
 *
 * Enforces an explicit `Position.Relative` containing block around the 16:9 cover so bottom-left
 * play count, bottom-right duration, optional top-left badge, bottom progress bar, and desktop
 * hover action button anchor deterministically with `Position.Absolute` inside the tactile scale
 * transform wrapper.
 */

import {
  LimNode,
  Show,
  computed,
  fixed,
  signal,
  watch,
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import {
  ClipScope,
  HitMode,
  engine,
  taffy,
  type DrawOp,
  type NodeHandle,
  type NodeShape,
  type TaffyStyle,
  type TaffyStyleFull,
  type VisualSpec,
} from '@lim/ui-core';
import {
  A11yRole,
  useInteractive,
  type InteractionRegistry,
  type PointerDetail,
} from '@lim/signals-widgets';
import { observeNodeLayout } from '../native/layoutMeasure';
import { createTactileScale } from '../native/motion';
import { SCALE } from '../theme/motion';
import { RADIUS, TYPOGRAPHY, color4f, type ThemePalette } from '../theme/tokens';
import { Column, Row, applyPadding, type MaybeProp, type SpacingInput } from './Flex';
import { Icon } from './Icon';
import type { IconName } from './icons/lucide';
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
/** Fixed caption block height: 8dp top gap + 2-line 14dp title (~42dp) + 4dp gap + 12dp meta row (18dp). */
const VIDEO_CARD_CAPTION_HEIGHT = 72;
const VIDEO_CARD_EDITORIAL_NOTE_EXTRA_HEIGHT = 38;

const BADGE_SHADE = color4f('#0e0f12b8');
const BADGE_TEXT_COLOR = color4f('#ffffff');
const BADGE_RADIUS = 6;
const BADGE_FONT_SIZE = 11;
const BADGE_LINE_HEIGHT_RATIO = 1.35;
const BADGE_ICON_SIZE = 12;

const PROGRESS_TRACK_COLOR = color4f('#0e0f1294');
const PROGRESS_HEIGHT = 3;

const MORE_BUTTON_SIZE = 28;
const MORE_BUTTON_RADIUS = 14;
const MORE_ICON_SIZE = 16;

function pad2(n: number): string {
  return n < 10 ? `0${n}` : `${n}`;
}

export function formatPlayCount(count: number | null | undefined): string {
  if (count === null || count === undefined || !Number.isFinite(count) || count < 0) {
    return '';
  }
  const n = Math.floor(count);
  if (n < 10_000) {
    return `${n}`;
  }
  if (n >= 100_000_000) {
    const roundedTenths = Math.floor((n + 5_000_000) / 10_000_000);
    return `${Math.floor(roundedTenths / 10)}.${roundedTenths % 10}亿`;
  }
  const roundedTenths = Math.floor((n + 500) / 1_000);
  return `${Math.floor(roundedTenths / 10)}.${roundedTenths % 10}万`;
}

export function formatDuration(seconds: number | null | undefined): string {
  if (seconds === null || seconds === undefined || !Number.isFinite(seconds) || seconds < 0) {
    return '';
  }
  const total = Math.floor(seconds);
  const hours = Math.floor(total / 3600);
  const minutes = Math.floor((total % 3600) / 60);
  const secs = total % 60;
  if (hours > 0) {
    return `${hours}:${pad2(minutes)}:${pad2(secs)}`;
  }
  return `${pad2(minutes)}:${pad2(secs)}`;
}

export function formatPublishDate(
  timestampSec: number | null | undefined,
  referenceYear?: number,
): string {
  if (
    timestampSec === null ||
    timestampSec === undefined ||
    !Number.isFinite(timestampSec) ||
    timestampSec <= 0
  ) {
    return '';
  }
  const ms = timestampSec >= 1_000_000_000_000 ? timestampSec : timestampSec * 1000;
  const date = new Date(ms);
  const year = date.getFullYear();
  if (!Number.isFinite(year)) {
    return '';
  }
  const refYear =
    referenceYear !== undefined && Number.isFinite(referenceYear)
      ? Math.floor(referenceYear)
      : new Date().getFullYear();
  const mm = pad2(date.getMonth() + 1);
  const dd = pad2(date.getDate());
  if (year === refYear) {
    return `${mm}-${dd}`;
  }
  const yy = pad2(Math.abs(year) % 100);
  return `${yy}-${mm}-${dd}`;
}

export function computeVideoCardHeight(
  cardWidth: number,
  options?: VideoCardHeightOptions,
): number {
  const safeWidth = Number.isFinite(cardWidth) ? Math.max(0, cardWidth) : 0;
  const extra = options?.hasEditorialNote === true ? VIDEO_CARD_EDITORIAL_NOTE_EXTRA_HEIGHT : 0;
  return safeWidth * COVER_ASPECT_RATIO + VIDEO_CARD_CAPTION_HEIGHT + extra;
}

function resolveAnchorRect(
  handle: NodeHandle | null,
  pointer: PointerDetail | null | undefined,
  fallbackWidth: number,
  fallbackHeight: number,
): VideoCardAnchorRect {
  if (handle !== null) {
    const eng = engine();
    try {
      const vp = eng.nodeViewport(handle);
      const world = eng.withSpatial(vp, (snap) =>
        snap.contains(handle) ? snap.worldRect(handle) : null,
      );
      if (world !== null && (world.width > 0 || world.height > 0)) {
        return {
          x: world.x,
          y: world.y,
          width: world.width,
          height: world.height,
        };
      }
    } catch {
      // Fallback below when spatial snapshot is unavailable.
    }
    try {
      const rect = eng.layout(handle);
      if (rect.width > 0 || rect.height > 0) {
        return {
          x: rect.x,
          y: rect.y,
          width: rect.width,
          height: rect.height,
        };
      }
    } catch {
      // Fallback to pointer coordinates below.
    }
  }
  if (pointer?.viewportPos !== undefined) {
    return {
      x: pointer.viewportPos[0],
      y: pointer.viewportPos[1],
      width: 1,
      height: 1,
    };
  }
  return {
    x: 0,
    y: 0,
    width: fallbackWidth,
    height: fallbackHeight,
  };
}

interface CoverBadgeOptions {
  readonly inset: Accessor<TaffyStyle['inset']>;
  readonly padding: SpacingInput;
  readonly icon?: IconName | undefined;
  readonly text: Accessor<string>;
  readonly fontWeight?: number | undefined;
}

function CoverBadge(scope: Scope, opts: CoverBadgeOptions): LimChild {
  const t = taffy();
  const measured = signal<{ readonly width: number; readonly height: number } | null>(null);
  let mountedHandle: NodeHandle | null = null;

  let unobserveBadge: (() => void) | undefined;
  const measureNode = (handle: NodeHandle): void => {
    unobserveBadge?.();
    unobserveBadge = observeNodeLayout(handle, (box) => {
      const prev = measured();
      if (
        prev === null ||
        Math.abs(prev.width - box.width) > 0.25 ||
        Math.abs(prev.height - box.height) > 0.25
      ) {
        measured(box);
      }
    });
  };

  watch(scope, opts.text, () => {
    if (mountedHandle !== null) {
      measureNode(mountedHandle);
    }
  });

  const badgeStyle = computed<TaffyStyleFull>(() => {
    const st = t.Style.default();
    st.display = t.Display.Flex;
    st.position = t.Position.Absolute;
    st.flexDirection = t.FlexDirection.Row;
    st.alignItems = t.AlignItems.Center;
    st.flexShrink = 0;
    if (opts.icon !== undefined) {
      st.gap.width = t.LengthPercentage.length(3);
    }
    applyPadding(st, opts.padding);
    const ins = opts.inset();
    if (ins !== undefined) {
      if (ins.left !== undefined) st.inset.left = ins.left;
      if (ins.right !== undefined) st.inset.right = ins.right;
      if (ins.top !== undefined) st.inset.top = ins.top;
      if (ins.bottom !== undefined) st.inset.bottom = ins.bottom;
    }
    return st;
  });

  const badgeVisual = computed<VisualSpec>(() => {
    const box = measured();
    const shape: NodeShape =
      box !== null && box.width > 0 && box.height > 0
        ? {
            kind: 'RRect',
            rect: { x: 0, y: 0, width: box.width, height: box.height },
            radius: BADGE_RADIUS,
          }
        : { kind: 'SelfBox' };
    return {
      shape,
      hit: HitMode.IgnoreSubtree,
      underlay: [
        {
          op: 'shape',
          paint: {
            color: BADGE_SHADE,
            antiAlias: true,
          },
        },
      ],
    };
  });

  return LimNode(
    {
      style: badgeStyle,
      visual: badgeVisual,
      onMountNode: (handle) => {
        mountedHandle = handle;
        measureNode(handle);
      },
      onUnmountNode: () => {
        unobserveBadge?.();
        unobserveBadge = undefined;
        mountedHandle = null;
        measured(null);
      },
    },
    ...(opts.icon !== undefined
      ? [
          Icon(scope, {
            name: fixed(opts.icon),
            size: fixed(BADGE_ICON_SIZE),
            color: fixed(BADGE_TEXT_COLOR),
          }),
        ]
      : []),
    Text(scope, {
      text: opts.text,
      fontSize: fixed(BADGE_FONT_SIZE),
      fontWeight: fixed(opts.fontWeight ?? 550),
      lineHeight: fixed(BADGE_FONT_SIZE * BADGE_LINE_HEIGHT_RATIO),
      color: fixed(BADGE_TEXT_COLOR),
      maxLines: fixed(1),
    }),
  );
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

  const badgeBottomInset = computed(() => (progressRatio() !== null ? 9 : 6));

  let cardHandle: NodeHandle | null = null;
  let cancelledByScroll = false;

  const interactive = useInteractive(scope, props.interactions, {
    onClick: (handle, pointer) => {
      if (pointer?.secondary === true) {
        if (props.onContextMenu !== undefined) {
          props.onContextMenu(resolveAnchorRect(handle, pointer, cardWidth(), totalHeight()));
        }
        return;
      }
      props.onClick();
    },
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
    ...(props.onContextMenu !== undefined
      ? {
          onLongPress: (pointer: PointerDetail) => {
            if (cancelledByScroll) return;
            props.onContextMenu?.(
              resolveAnchorRect(cardHandle, pointer, cardWidth(), totalHeight()),
            );
          },
        }
      : {}),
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

  const tactileScale = createTactileScale(scope, {
    width: cardWidth,
    height: coverHeight,
    pressed: () => !props.reduced() && interactive.pressed(),
    hovered: () => !props.reduced() && !isCoarse() && interactive.hovered(),
    reduced: props.reduced,
    pressScale: SCALE.press,
    hoverScale: SCALE.hover,
  });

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
    const borderColor = props.palette().dark
      ? color4f('#ffffff', 20 / 255)
      : color4f('#0f172a', 20 / 255);

    const shape: NodeShape =
      r > 0
        ? { kind: 'RRect', rect: { x: 0, y: 0, width: w, height: h }, radius: r }
        : { kind: 'SelfBox' };

    const overlay: DrawOp[] =
      w > 1 && h > 1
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
                style: 'stroke',
                strokeWidth: 1,
                color: borderColor,
                antiAlias: true,
              },
            },
          ]
        : [];

    return {
      shape,
      clip: ClipScope.Children,
      hit: HitMode.PassThroughSelf,
      transform: tactileScale.handle,
      ...(overlay.length > 0 ? { overlay } : {}),
    };
  });

  const showHoverMore = computed(
    () => props.onContextMenu !== undefined && !isCoarse() && interactive.hovered(),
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
      }),
      Show({
        when: progressRatio,
        children: (_progressScope, ratio) =>
          LimNode({
            style: () => ({
              position: t.Position.Absolute,
              inset: {
                left: t.LengthPercentageAuto.length(0),
                right: t.LengthPercentageAuto.length(0),
                bottom: t.LengthPercentageAuto.length(0),
              },
              size: {
                width: t.Dimension.length(cardWidth()),
                height: t.Dimension.length(PROGRESS_HEIGHT),
              },
            }),
            visual: (): VisualSpec => {
              const w = cardWidth();
              const fillW = w * Math.max(0, Math.min(1, ratio()));
              const content: DrawOp[] = [];
              if (w > 0) {
                content.push({
                  op: 'shape',
                  geometry: {
                    kind: 'Rect',
                    rect: { x: 0, y: 0, width: w, height: PROGRESS_HEIGHT },
                  },
                  paint: {
                    color: PROGRESS_TRACK_COLOR,
                    antiAlias: true,
                  },
                });
                if (fillW > 0) {
                  content.push({
                    op: 'shape',
                    geometry: {
                      kind: 'Rect',
                      rect: { x: 0, y: 0, width: fillW, height: PROGRESS_HEIGHT },
                    },
                    paint: {
                      color: color4f(props.palette().accent),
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
          }),
      }),
      Show({
        when: () => {
          const badge = topBadgeText();
          return badge.length > 0 ? badge : null;
        },
        children: (badgeScope, text) =>
          CoverBadge(badgeScope, {
            inset: () => ({
              left: t.LengthPercentageAuto.length(6),
              top: t.LengthPercentageAuto.length(6),
            }),
            padding: { left: 6, right: 6, top: 2, bottom: 2 },
            text,
            fontWeight: 600,
          }),
      }),
      Show({
        when: () => {
          const text = playCountText();
          return text.length > 0 ? text : null;
        },
        children: (badgeScope, text) =>
          CoverBadge(badgeScope, {
            inset: () => ({
              left: t.LengthPercentageAuto.length(6),
              bottom: t.LengthPercentageAuto.length(badgeBottomInset()),
            }),
            padding: { left: 5, right: 6, top: 2, bottom: 2 },
            icon: 'play',
            text,
          }),
      }),
      Show({
        when: () => {
          const text = durationText();
          return text.length > 0 ? text : null;
        },
        children: (badgeScope, text) =>
          CoverBadge(badgeScope, {
            inset: () => ({
              right: t.LengthPercentageAuto.length(6),
              bottom: t.LengthPercentageAuto.length(badgeBottomInset()),
            }),
            padding: { left: 6, right: 6, top: 2, bottom: 2 },
            text,
          }),
      }),
      Show({
        when: showHoverMore,
        children: (moreScope) => {
          const moreInteractive = useInteractive(moreScope, props.interactions, {
            onClick: (btnHandle, pointer) => {
              props.onContextMenu?.(
                resolveAnchorRect(btnHandle, pointer, MORE_BUTTON_SIZE, MORE_BUTTON_SIZE),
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
                hit: HitMode.Auto,
                underlay: [
                  {
                    op: 'shape',
                    paint: {
                      color: BADGE_SHADE,
                      antiAlias: true,
                    },
                  },
                ],
                ...(moreInteractive.pressed() ? { layer: { opacity: 0.78 } } : {}),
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
                  fontSize: fixed(15),
                  fontWeight: () => (rankVal() <= 3 ? 650 : 500),
                  lineHeight: fixed(15 * TYPOGRAPHY.lineHeightRatio),
                  color: () =>
                    color4f(rankVal() <= 3 ? props.palette().ink : props.palette().muted),
                  maxLines: fixed(1),
                  style: fixed({ flexShrink: 0 }),
                }),
            }),
            Text(scope, {
              text: props.title,
              fontSize: fixed(TYPOGRAPHY.label),
              fontWeight: fixed(500),
              lineHeight: fixed(TYPOGRAPHY.label * TYPOGRAPHY.lineHeightRatio),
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
            fontSize: fixed(TYPOGRAPHY.label),
            fontWeight: fixed(500),
            lineHeight: fixed(TYPOGRAPHY.label * TYPOGRAPHY.lineHeightRatio),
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
              fontSize: fixed(TYPOGRAPHY.micro),
              fontWeight: fixed(400),
              lineHeight: fixed(TYPOGRAPHY.micro * TYPOGRAPHY.lineHeightRatio),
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
              fontSize: fixed(TYPOGRAPHY.micro),
              fontWeight: fixed(400),
              lineHeight: fixed(TYPOGRAPHY.micro * TYPOGRAPHY.lineHeightRatio),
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
              fontSize: fixed(TYPOGRAPHY.micro),
              fontWeight: fixed(400),
              lineHeight: fixed(TYPOGRAPHY.micro * TYPOGRAPHY.lineHeightRatio),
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
            lineHeight: fixed(12 * TYPOGRAPHY.lineHeightRatio),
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
