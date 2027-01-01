import {
  LimNode,
  Show,
  computed,
  fixed,
  untrack,
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import {
  ClipScope,
  HitMode,
  taffy,
  type DrawOp,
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
import {
  Column,
  CoverOverlayBadge,
  Grid,
  IconActionButton,
  Image,
  ProgressBar,
  Row,
  Skeleton,
  Text,
} from '../../components';
import { measureAnchorBox } from '../../native/measureAnchor';
import type { MediaCoverDecorSpec } from '../../native/mediaImage';
import { createTactileScale } from '../../native/motion';
import {
  WATCH_LATER_GRID_COL_GAP,
  WATCH_LATER_MOBILE_BREAKPOINT,
  computeWatchLaterColumns,
  type WatchLaterStore,
  type WatchLaterVideoItem,
} from '../../stores/watchLater';
import { SCALE } from '../../theme/motion';
import { HIT_TARGET_MIN, RADIUS, TYPOGRAPHY, color4f, type ThemePalette } from '../../theme/tokens';

export const WATCH_LATER_SMALL_BREAKPOINT = 360;
export const WATCH_LATER_MOBILE_COVER_WIDTH = 120;
export const WATCH_LATER_SMALL_COVER_WIDTH = 104;
export const WATCH_LATER_SKELETON_COUNT = 8;
export const WATCH_LATER_DESKTOP_ROW_GAP = 22;
export const WATCH_LATER_MOBILE_ROW_GAP = 18;
export const WATCH_LATER_UNAVAILABLE_BADGE = '已失效';
export const WATCH_LATER_UNAVAILABLE_TITLE_FALLBACK = '已失效视频';
export const WATCH_LATER_UNAVAILABLE_SUBTITLE = '视频已失效';

export const WATCH_LATER_VIDEO_ASPECT_RATIO = 9 / 16;

const SKELETON_INDICES = [0, 1, 2, 3, 4, 5, 6, 7] as const;
const PROGRESS_HEIGHT = 3;
const DESKTOP_CARD_CAPTION_HEIGHT = 78;
const MOBILE_ROW_MIN_HEIGHT = 72;

export function resolveWatchLaterCoverWidth(
  viewportWidth: number,
  contentWidth: number,
  columns: number,
): number {
  const safeContent = Math.max(1, contentWidth);
  if (viewportWidth <= WATCH_LATER_MOBILE_BREAKPOINT) {
    const preferred =
      viewportWidth <= WATCH_LATER_SMALL_BREAKPOINT
        ? WATCH_LATER_SMALL_COVER_WIDTH
        : WATCH_LATER_MOBILE_COVER_WIDTH;
    return Math.min(safeContent, preferred);
  }
  const cols = Math.max(1, Math.floor(columns));
  return Math.max(1, (safeContent - WATCH_LATER_GRID_COL_GAP * (cols - 1)) / cols);
}

export function estimateWatchLaterRowHeight(viewportWidth: number, contentWidth: number): number {
  const cols = computeWatchLaterColumns(viewportWidth, contentWidth);
  const coverW = resolveWatchLaterCoverWidth(viewportWidth, contentWidth, cols);
  const coverH = coverW * WATCH_LATER_VIDEO_ASPECT_RATIO;
  if (viewportWidth <= WATCH_LATER_MOBILE_BREAKPOINT) {
    return Math.max(MOBILE_ROW_MIN_HEIGHT, Math.ceil(coverH));
  }
  return Math.ceil(coverH + DESKTOP_CARD_CAPTION_HEIGHT);
}

function resolveNormalStatText(item: WatchLaterVideoItem): string {
  const status = item.statusText.trim();
  if (status.length > 0) return status;
  if (item.effectiveWatched) return '已看完';
  return item.playCountText.trim();
}

function UnavailableCoverBadge(scope: Scope, palette: Accessor<ThemePalette>): LimChild {
  const t = taffy();

  return LimNode(
    {
      style: fixed<TaffyStyle>({
        display: t.Display.Flex,
        alignItems: t.AlignItems.Center,
        justifyContent: t.JustifyContent.Center,
        flexShrink: 0,
        minSize: { height: t.Dimension.length(24) },
        padding: {
          left: t.LengthPercentage.length(10),
          right: t.LengthPercentage.length(10),
          top: t.LengthPercentage.length(3),
          bottom: t.LengthPercentage.length(3),
        },
      }),
      visual: (): VisualSpec => {
        const p = palette();
        const underlay: DrawOp[] = [
          {
            op: 'shape',
            paint: { color: color4f(p.surface), antiAlias: true },
          },
          {
            op: 'shape',
            geometry: { kind: 'SelfRRect', radius: RADIUS.pill, inset: 0.5 },
            paint: {
              style: 'Stroke',
              strokeWidth: 1,
              color: color4f(p.line),
              antiAlias: true,
            },
          },
        ];
        return {
          shape: { kind: 'SelfRRect', radius: RADIUS.pill },
          hit: HitMode.IgnoreSubtree,
          underlay,
        };
      },
    },
    Text(scope, {
      text: fixed(WATCH_LATER_UNAVAILABLE_BADGE),
      fontSize: fixed(TYPOGRAPHY.micro),
      fontWeight: fixed(500),
      lineHeight: fixed(16),
      color: () => color4f(palette().muted),
      maxLines: fixed(1),
    }),
  );
}

export interface WatchLaterCardProps {
  readonly item: Accessor<WatchLaterVideoItem>;
  readonly mobile: Accessor<boolean>;
  readonly small: Accessor<boolean>;
  readonly coarse: Accessor<boolean>;
  readonly cardWidth: Accessor<number>;
  readonly coverWidth: Accessor<number>;
  readonly coverHeight: Accessor<number>;
  readonly rowHeight: Accessor<number>;
  readonly palette: Accessor<ThemePalette>;
  readonly reduced: Accessor<boolean>;
  readonly interactions: InteractionRegistry;
  readonly store: WatchLaterStore;
}

export function WatchLaterCard(scope: Scope, props: WatchLaterCardProps): LimChild {
  const t = taffy();

  const isUnavailable = computed(() => props.item().unavailable);
  const isOpenable = computed(() => !props.item().unavailable && props.item().canOpen);
  const coverRadius = computed(() => (props.mobile() ? 8 : RADIUS.thumb));
  const progressRatio = computed(() => props.item().progress);
  const durationText = computed(() =>
    props.item().unavailable ? '' : props.item().durationText.trim(),
  );
  const badgeBottomInset = computed(() => (progressRatio() !== null ? 9 : 6));
  const coverDecor = computed<MediaCoverDecorSpec>(() => {
    const cur = props.item();
    const p = props.palette();
    const dur = durationText();
    const prog = progressRatio();
    const borderColor = p.dark ? color4f('#ffffff', 20 / 255) : color4f('#0f172a', 20 / 255);
    return {
      ...(dur.length > 0 ? { rightText: dur } : {}),
      badgeInset: 6,
      badgeRadius: 6,
      badgeFontSize: 11,
      ...(prog !== null
        ? {
            progress: prog,
            progressColor: color4f(p.accent),
            progressHeight: PROGRESS_HEIGHT,
            progressInsetX: 0,
            progressBottom: 0,
            progressRadius: 0,
          }
        : {}),
      borderColor,
      ...(cur.effectiveWatched ? { tintColor: color4f(p.bg, 71 / 255) } : {}),
    };
  });
  const titleText = computed(() => {
    const raw = props.item().title.trim();
    if (raw.length > 0) return raw;
    return props.item().unavailable ? WATCH_LATER_UNAVAILABLE_TITLE_FALLBACK : '';
  });

  const actionKind = computed<'remove' | 'menu' | null>(() => {
    const cur = props.item();
    if (cur.unavailable) {
      return cur.canRemove ? 'remove' : null;
    }
    return cur.hasMenu ? 'menu' : null;
  });

  const actionButtonSize = computed(() => (actionKind() !== null ? HIT_TARGET_MIN : 0));

  const mobileGap = computed(() => (props.small() ? 10 : 12));
  const captionWidth = computed(() => {
    if (!props.mobile()) return props.cardWidth();
    return Math.max(60, props.cardWidth() - props.coverWidth() - mobileGap());
  });
  const titleMaxWidth = computed(() => {
    const btnW = actionButtonSize();
    return Math.max(40, captionWidth() - (btnW > 0 ? btnW + 4 : 0));
  });

  let cardHandle: NodeHandle | null = null;
  let cancelledByScroll = false;

  const cardInteractive = useInteractive(scope, props.interactions, {
    onClick: () => {
      const cur = props.item();
      if (!cur.unavailable && cur.canOpen) {
        props.store.openItem(cur.id);
      }
    },
    onContextMenu: (handle, pointer) => {
      const cur = props.item();
      if (cur.unavailable || !cur.hasMenu) {
        return;
      }
      props.store.openItemMenu(
        cur.id,
        measureAnchorBox(handle, pointer, {
          fallbackWidth: props.cardWidth(),
          fallbackHeight: props.rowHeight(),
        }),
      );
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
    onLongPress: (pointer: PointerDetail) => {
      if (cancelledByScroll) return;
      const cur = props.item();
      if (cur.unavailable || !cur.hasMenu) return;
      props.store.openItemMenu(
        cur.id,
        measureAnchorBox(cardHandle, pointer, {
          fallbackWidth: props.cardWidth(),
          fallbackHeight: props.rowHeight(),
        }),
      );
    },
    trackPress: true,
    trackHover: true,
    pressInScroll: true,
    a11y: () => {
      const cur = props.item();
      return {
        role: A11yRole.Button,
        label: titleText(),
        description: cur.unavailable
          ? WATCH_LATER_UNAVAILABLE_SUBTITLE
          : [cur.displayAuthor, resolveNormalStatText(cur)].filter((s) => s.length > 0).join(' · '),
        disabled: cur.unavailable || !cur.canOpen,
      };
    },
  });

  const captureCardHandle = (handle: NodeHandle): (() => void) => {
    cardHandle = handle;
    return () => {
      if (cardHandle === handle) {
        cardHandle = null;
      }
    };
  };

  const tactileScale = createTactileScale(scope, {
    width: props.coverWidth,
    height: props.coverHeight,
    pressed: () => !props.reduced() && isOpenable() && cardInteractive.pressed(),
    hovered: () => !props.reduced() && !props.coarse() && isOpenable() && cardInteractive.hovered(),
    reduced: props.reduced,
    pressScale: SCALE.press,
    hoverScale: SCALE.hover,
  });

  const coverContainerStyle = computed<TaffyStyle>(() => ({
    display: t.Display.Flex,
    position: t.Position.Relative,
    alignItems: t.AlignItems.Center,
    justifyContent: t.JustifyContent.Center,
    flexShrink: 0,
    size: {
      width: t.Dimension.length(props.coverWidth()),
      height: t.Dimension.length(props.coverHeight()),
    },
  }));

  const coverContainerVisual = computed<VisualSpec>(() => {
    const p = props.palette();
    const w = props.coverWidth();
    const h = props.coverHeight();
    const r = Math.min(coverRadius(), w * 0.5, h * 0.5);
    const unavailable = isUnavailable();
    const borderColor = p.dark ? color4f('#ffffff', 20 / 255) : color4f('#0f172a', 20 / 255);
    const shape: NodeShape =
      r > 0
        ? { kind: 'RRect', rect: { x: 0, y: 0, width: w, height: h }, radius: r }
        : { kind: 'SelfBox' };

    const underlay: DrawOp[] = [
      {
        op: 'shape',
        paint: { color: color4f(p.soft), antiAlias: true },
      },
    ];
    if (unavailable) {
      underlay.push({
        op: 'shape',
        paint: {
          color: p.dark ? color4f('#000000', 46 / 255) : color4f('#0f172a', 18 / 255),
          antiAlias: true,
        },
      });
    }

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
                style: 'Stroke',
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
      hit: HitMode.IgnoreSubtree,
      ...(unavailable ? {} : { transform: tactileScale.handle }),
      underlay,
      ...(overlay.length > 0 ? { overlay } : {}),
    };
  });

  const coverNode = LimNode(
    {
      style: coverContainerStyle,
      visual: coverContainerVisual,
    },
    Show({
      when: isUnavailable,
      fallback: (normalScope) => [
        Image(normalScope, {
          assetKey: () => props.item().coverAsset,
          role: fixed('cover'),
          width: props.coverWidth,
          height: props.coverHeight,
          radius: coverRadius,
          fit: fixed('cover'),
          backdrop: () => color4f(props.palette().soft),
          mediaKey: () => props.item().mediaKey,
          mediaTitle: titleText,
          mediaInstanceKey: () => {
            const cur = props.item();
            return `watchLater:${cur.index}:${cur.mediaKey}`;
          },
          coverDecor,
        }),
        Show({
          when: () => props.item().effectiveWatched,
          children: () =>
            LimNode({
              style: fixed<TaffyStyle>({
                position: t.Position.Absolute,
                inset: {
                  left: t.LengthPercentageAuto.length(0),
                  right: t.LengthPercentageAuto.length(0),
                  top: t.LengthPercentageAuto.length(0),
                  bottom: t.LengthPercentageAuto.length(0),
                },
              }),
              visual: () => ({
                hit: HitMode.IgnoreSubtree,
                content: [
                  {
                    op: 'shape',
                    paint: { color: color4f(props.palette().bg, 71 / 255) },
                  },
                ],
              }),
            }),
        }),
        Show({
          when: progressRatio,
          children: (progScope, ratio) =>
            ProgressBar(progScope, {
              progress: ratio,
              height: fixed(PROGRESS_HEIGHT),
              radius: fixed(0),
              tone: fixed('overlay'),
              palette: props.palette,
              style: fixed<TaffyStyle>({
                position: t.Position.Absolute,
                inset: {
                  left: t.LengthPercentageAuto.length(0),
                  right: t.LengthPercentageAuto.length(0),
                  bottom: t.LengthPercentageAuto.length(0),
                },
              }),
            }),
        }),
        Show({
          when: () => {
            const dur = durationText();
            return dur.length > 0 ? dur : null;
          },
          children: (durScope, dur) =>
            CoverOverlayBadge(durScope, {
              text: dur,
              tone: fixed('dark'),
              palette: props.palette,
              style: () => ({
                position: t.Position.Absolute,
                inset: {
                  right: t.LengthPercentageAuto.length(6),
                  bottom: t.LengthPercentageAuto.length(badgeBottomInset()),
                },
              }),
            }),
        }),
      ],
      children: (unavailScope) => UnavailableCoverBadge(unavailScope, props.palette),
    }),
  );

  const actionButtonNode = Show({
    when: actionKind,
    keyed: true,
    children: (btnScope, kindAcc) => {
      if (untrack(kindAcc) === 'remove') {
        return IconActionButton(btnScope, {
          icon: fixed('close'),
          size: fixed(HIT_TARGET_MIN),
          visualSize: fixed(32),
          iconSize: fixed(16),
          tone: fixed('ghost'),
          disabled: props.store.pending,
          label: () => `移除 ${titleText()}`,
          palette: props.palette,
          reduced: props.reduced,
          interactions: props.interactions,
          pressInScroll: true,
          onClick: () => props.store.removeItem(props.item().id),
        });
      }

      return IconActionButton(btnScope, {
        icon: fixed('more'),
        size: fixed(HIT_TARGET_MIN),
        visualSize: fixed(30),
        iconSize: fixed(16),
        tone: fixed('ghost'),
        label: () => `更多操作 ${titleText()}`,
        palette: props.palette,
        reduced: props.reduced,
        interactions: props.interactions,
        pressInScroll: true,
        onTrigger: (anchor) => props.store.openItemMenu(props.item().id, anchor),
      });
    },
  });

  const metaNode = Show({
    when: isUnavailable,
    fallback: (metaScope) => {
      const authorText = computed(() => props.item().displayAuthor);
      const statText = computed(() => resolveNormalStatText(props.item()));
      const canClickAuthor = computed(
        () =>
          !props.item().unavailable &&
          props.item().canOpenAuthor &&
          props.item().authorId.trim().length > 0 &&
          authorText().length > 0,
      );
      const hasBoth = computed(() => authorText().length > 0 && statText().length > 0);
      const metaFontSize = computed(() => (props.mobile() ? TYPOGRAPHY.micro : TYPOGRAPHY.caption));
      const authorMaxWidth = computed(() =>
        hasBoth() ? Math.max(40, Math.floor(captionWidth() * 0.62)) : captionWidth(),
      );

      return Row(
        metaScope,
        {
          width: captionWidth,
          align: 'center',
          gap: 5,
          shrink: 0,
          visual: fixed({ hit: HitMode.PassThroughSelf }),
        },
        Show({
          when: () => (authorText().length > 0 ? (canClickAuthor() ? 'link' : 'text') : null),
          keyed: true,
          children: (authorScope, modeAcc) => {
            if (untrack(modeAcc) === 'link') {
              const authorInteractive = useInteractive(authorScope, props.interactions, {
                onClick: () => {
                  props.store.openAuthor(props.item().authorId);
                },
                trackPress: true,
                trackHover: true,
                pressInScroll: true,
                a11y: () => ({
                  role: A11yRole.Button,
                  label: authorText(),
                }),
              });

              return LimNode(
                {
                  style: fixed<TaffyStyle>({
                    display: t.Display.Flex,
                    alignItems: t.AlignItems.Center,
                    flexShrink: 1,
                    minSize: { width: t.Dimension.length(0) },
                  }),
                  visual: () => ({
                    hit: HitMode.Auto,
                    ...(authorInteractive.pressed() ? { layer: { opacity: 0.68 } } : {}),
                  }),
                  attach: authorInteractive.attach,
                },
                Text(authorScope, {
                  text: authorText,
                  fontSize: metaFontSize,
                  fontWeight: fixed(400),
                  lineHeight: () => metaFontSize() * 1.4,
                  color: () =>
                    color4f(
                      authorInteractive.hovered() ? props.palette().ink : props.palette().muted,
                    ),
                  maxLines: fixed(1),
                  maxWidth: authorMaxWidth,
                  ellipsis: fixed(true),
                }),
              );
            }
            return Text(authorScope, {
              text: authorText,
              fontSize: metaFontSize,
              fontWeight: fixed(400),
              lineHeight: () => metaFontSize() * 1.4,
              color: () => color4f(props.palette().muted),
              maxLines: fixed(1),
              maxWidth: authorMaxWidth,
              ellipsis: fixed(true),
            });
          },
        }),
        Show({
          when: hasBoth,
          children: (sepScope) =>
            Text(sepScope, {
              text: fixed('·'),
              fontSize: metaFontSize,
              fontWeight: fixed(400),
              lineHeight: () => metaFontSize() * 1.4,
              color: () => color4f(props.palette().tertiary),
              maxLines: fixed(1),
              style: fixed({ flexShrink: 0 }),
            }),
        }),
        Show({
          when: () => {
            const s = statText();
            return s.length > 0 ? s : null;
          },
          children: (statScope, stat) =>
            Text(statScope, {
              text: stat,
              fontSize: metaFontSize,
              fontWeight: fixed(400),
              lineHeight: () => metaFontSize() * 1.4,
              color: () => color4f(props.palette().muted),
              maxLines: fixed(1),
              style: fixed({ flexShrink: 0 }),
            }),
        }),
      );
    },
    children: (unavailMetaScope) =>
      Text(unavailMetaScope, {
        text: fixed(WATCH_LATER_UNAVAILABLE_SUBTITLE),
        fontSize: fixed(TYPOGRAPHY.micro),
        fontWeight: fixed(400),
        lineHeight: fixed(18),
        color: () => color4f(props.palette().muted),
        maxLines: fixed(1),
      }),
  });

  const captionBlock = Column(
    scope,
    {
      width: captionWidth,
      gap: 4,
      grow: () => (props.mobile() ? 1 : 0),
      shrink: 1,
      minWidth: 0,
      padding: () => (props.mobile() ? { top: 0 } : { top: 10 }),
      visual: fixed({ hit: HitMode.PassThroughSelf }),
    },
    Row(
      scope,
      {
        width: captionWidth,
        align: 'start',
        gap: 4,
        shrink: 0,
        visual: fixed({ hit: HitMode.PassThroughSelf }),
      },
      Text(scope, {
        text: titleText,
        fontSize: () => (props.mobile() && !isUnavailable() ? 13.5 : TYPOGRAPHY.label),
        fontWeight: fixed(500),
        lineHeight: () =>
          (props.mobile() && !isUnavailable() ? 13.5 : TYPOGRAPHY.label) *
          TYPOGRAPHY.lineHeightRatio,
        color: () => color4f(isUnavailable() ? props.palette().muted : props.palette().ink),
        maxWidth: titleMaxWidth,
        maxLines: fixed(2),
        ellipsis: fixed(true),
        style: fixed({
          flexGrow: 1,
          flexShrink: 1,
          minSize: { width: t.Dimension.length(0) },
        }),
      }),
      actionButtonNode,
    ),
    metaNode,
  );

  if (untrack(props.mobile)) {
    return Row(
      scope,
      {
        width: props.cardWidth,
        minHeight: props.rowHeight,
        align: 'start',
        gap: mobileGap,
        shrink: 0,
        visual: () => ({ hit: HitMode.Auto }),
        attach: [captureCardHandle, cardInteractive.attach],
      },
      coverNode,
      captionBlock,
    );
  }

  return Column(
    scope,
    {
      width: props.cardWidth,
      height: props.rowHeight,
      shrink: 0,
      visual: () => ({ hit: HitMode.Auto }),
      attach: [captureCardHandle, cardInteractive.attach],
    },
    coverNode,
    captionBlock,
  );
}

export interface WatchLaterSkeletonGridProps {
  readonly isMobile: Accessor<boolean>;
  readonly isSmall: Accessor<boolean>;
  readonly contentWidth: Accessor<number>;
  readonly columns: Accessor<number>;
  readonly cardWidth: Accessor<number>;
  readonly coverWidth: Accessor<number>;
  readonly coverHeight: Accessor<number>;
  readonly rowHeight: Accessor<number>;
  readonly palette: Accessor<ThemePalette>;
}

export function WatchLaterSkeletonCards(
  _scope: Scope,
  props: WatchLaterSkeletonGridProps,
): LimChild {
  const t = taffy();

  return Show({
    when: props.isMobile,
    fallback: (desktopScope) =>
      Grid(
        desktopScope,
        {
          width: props.contentWidth,
          columns: props.columns,
          columnGap: WATCH_LATER_GRID_COL_GAP,
          rowGap: WATCH_LATER_DESKTOP_ROW_GAP,
          visual: fixed({ hit: HitMode.IgnoreSubtree }),
        },
        ...SKELETON_INDICES.map(() =>
          Column(
            desktopScope,
            {
              width: props.cardWidth,
              height: props.rowHeight,
              shrink: 0,
              visual: fixed({ hit: HitMode.IgnoreSubtree }),
            },
            Skeleton(desktopScope, {
              width: props.coverWidth,
              height: props.coverHeight,
              radius: fixed(RADIUS.thumb),
              color: () => color4f(props.palette().soft),
            }),
            Column(
              desktopScope,
              {
                width: props.cardWidth,
                gap: 6,
                padding: { top: 10 },
                shrink: 0,
                visual: fixed({ hit: HitMode.IgnoreSubtree }),
              },
              Skeleton(desktopScope, {
                width: () => Math.max(24, Math.floor(props.cardWidth() * 0.92)),
                height: fixed(14),
                radius: fixed(6),
                color: () => color4f(props.palette().soft),
              }),
              Skeleton(desktopScope, {
                width: () => Math.max(24, Math.floor(props.cardWidth() * 0.65)),
                height: fixed(14),
                radius: fixed(6),
                color: () => color4f(props.palette().soft),
              }),
              Skeleton(desktopScope, {
                width: () => Math.max(24, Math.floor(props.cardWidth() * 0.48)),
                height: fixed(13),
                radius: fixed(6),
                color: () => color4f(props.palette().soft),
                style: fixed({ margin: { top: t.LengthPercentageAuto.length(4) } }),
              }),
            ),
          ),
        ),
      ),
    children: (mobileScope) => {
      const mobileCaptionW = computed(() =>
        Math.max(40, props.contentWidth() - props.coverWidth() - (props.isSmall() ? 10 : 12)),
      );
      return Column(
        mobileScope,
        {
          width: props.contentWidth,
          gap: WATCH_LATER_MOBILE_ROW_GAP,
          shrink: 0,
          visual: fixed({ hit: HitMode.IgnoreSubtree }),
        },
        ...SKELETON_INDICES.map(() =>
          Row(
            mobileScope,
            {
              width: props.contentWidth,
              minHeight: props.rowHeight,
              align: 'start',
              gap: () => (props.isSmall() ? 10 : 12),
              shrink: 0,
              visual: fixed({ hit: HitMode.IgnoreSubtree }),
            },
            Skeleton(mobileScope, {
              width: props.coverWidth,
              height: props.coverHeight,
              radius: fixed(8),
              color: () => color4f(props.palette().soft),
            }),
            Column(
              mobileScope,
              {
                width: mobileCaptionW,
                gap: 7,
                grow: 1,
                shrink: 1,
                minWidth: 0,
                visual: fixed({ hit: HitMode.IgnoreSubtree }),
              },
              Skeleton(mobileScope, {
                width: () => Math.max(24, Math.floor(mobileCaptionW() * 0.92)),
                height: fixed(13.5),
                radius: fixed(6),
                color: () => color4f(props.palette().soft),
              }),
              Skeleton(mobileScope, {
                width: () => Math.max(24, Math.floor(mobileCaptionW() * 0.62)),
                height: fixed(12),
                radius: fixed(6),
                color: () => color4f(props.palette().soft),
              }),
              Skeleton(mobileScope, {
                width: () => Math.max(24, Math.floor(mobileCaptionW() * 0.45)),
                height: fixed(12),
                radius: fixed(6),
                color: () => color4f(props.palette().soft),
                style: fixed({ margin: { top: t.LengthPercentageAuto.length(4) } }),
              }),
            ),
          ),
        ),
      );
    },
  });
}
