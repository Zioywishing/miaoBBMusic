import {
  For,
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
  type NodeHandle,
  type NodeShape,
  type TaffyStyle,
  type VisualSpec,
} from '@lim/ui-core';
import { A11yRole, useInteractive, type InteractionRegistry } from '@lim/signals-widgets';
import {
  Badge,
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
import type {
  HistoryGroupHeaderRow,
  HistoryStore,
  HistoryVideoItem,
  HistoryVideoRow,
} from '../../stores/history';
import { SCALE } from '../../theme/motion';
import { HIT_TARGET_MIN, TYPOGRAPHY, color4f, type ThemePalette } from '../../theme/tokens';
import {
  HISTORY_COVER_ASPECT_RATIO,
  HISTORY_DESKTOP_COVER_RADIUS,
  HISTORY_DESKTOP_ROW_GAP,
  HISTORY_GRID_COLUMN_GAP,
  HISTORY_GROUP_HEADER_HEIGHT,
  HISTORY_GROUP_TOP_GAP,
  HISTORY_MOBILE_COVER_RADIUS,
  HISTORY_MOBILE_COVER_WIDTH,
  HISTORY_MOBILE_ROW_GAP,
  HISTORY_SMALL_MOBILE_BREAKPOINT,
  HISTORY_SMALL_MOBILE_COVER_WIDTH,
} from './layout';

export const HISTORY_ARTICLE_TAG_LABEL = '专栏文章';
export const HISTORY_UNAVAILABLE_BADGE_LABEL = '已失效';
export const HISTORY_LIVE_ONLINE_LIGHT = '#dc3545';
export const HISTORY_LIVE_ONLINE_DARK = '#fb5a7a';

const DESKTOP_CARD_ACTION_SIZE = 30;
const TOUCH_CARD_ACTION_SIZE = HIT_TARGET_MIN;
const PROGRESS_BAR_HEIGHT = 3;
const LIVE_DOT_SIZE = 6;
const SKELETON_SIX = [0, 1, 2, 3, 4, 5] as const;
const SKELETON_EIGHT = [0, 1, 2, 3, 4, 5, 6, 7] as const;

function resolveLiveDotColor(online: boolean, palette: ThemePalette): string {
  if (!online) return palette.strong;
  return palette.dark ? HISTORY_LIVE_ONLINE_DARK : HISTORY_LIVE_ONLINE_LIGHT;
}

export interface HistoryRowRenderContext {
  readonly width: Accessor<number>;
  readonly contentWidth: Accessor<number>;
  readonly isMobile: Accessor<boolean>;
  readonly isTouch: Accessor<boolean>;
  readonly columns: Accessor<number>;
  readonly desktopCardWidth: Accessor<number>;
  readonly palette: Accessor<ThemePalette>;
  readonly reduced: Accessor<boolean>;
  readonly interactions: InteractionRegistry;
  readonly store: HistoryStore;
}

export function HistoryGroupHeaderRowView(
  scope: Scope,
  row: Accessor<HistoryGroupHeaderRow>,
  palette: Accessor<ThemePalette>,
): LimChild {
  return Row(
    scope,
    {
      width: '100%',
      align: 'center',
      gap: 8,
      padding: computed(() => ({
        top: row().isFirst ? 0 : HISTORY_GROUP_TOP_GAP,
        bottom: 12,
      })),
      shrink: 0,
      visual: fixed({ hit: HitMode.IgnoreSubtree }),
    },
    Text(scope, {
      text: () => row().label,
      fontSize: fixed(TYPOGRAPHY.caption),
      fontWeight: fixed(700),
      color: () => color4f(palette().muted),
      maxLines: fixed(1),
      a11yRole: fixed(A11yRole.Heading),
      a11yLevel: fixed(3),
    }),
    Text(scope, {
      text: () => String(row().count),
      fontSize: fixed(TYPOGRAPHY.micro),
      fontWeight: fixed(400),
      color: () => color4f(palette().tertiary),
      maxLines: fixed(1),
    }),
  );
}

export function HistoryVideoRowView(
  scope: Scope,
  row: Accessor<HistoryVideoRow>,
  ctx: HistoryRowRenderContext,
): LimChild {
  const t = taffy();

  const buildCardCover = (
    cardScope: Scope,
    item: Accessor<HistoryVideoItem>,
    coverWidth: Accessor<number>,
    coverHeight: Accessor<number>,
    radius: number,
    pressed: Accessor<boolean>,
    hovered: Accessor<boolean>,
  ): LimChild => {
    const tactileScale = createTactileScale(cardScope, {
      width: coverWidth,
      height: coverHeight,
      pressed: () => !ctx.reduced() && !item().unavailable && pressed(),
      hovered: () => !ctx.reduced() && !ctx.isTouch() && !item().unavailable && hovered(),
      reduced: ctx.reduced,
      pressScale: SCALE.press,
      hoverScale: SCALE.hover,
    });

    const progressRatio = computed(() => item().progress);
    const durationText = computed(() => {
      const cur = item();
      if (cur.unavailable || cur.isArticle || cur.isLive) return '';
      return cur.durationText.trim();
    });
    const badgeBottomInset = computed(() => (progressRatio() !== null ? 9 : 6));
    const coverDecor = computed<MediaCoverDecorSpec>(() => {
      const cur = item();
      const p = ctx.palette();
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
              progressHeight: PROGRESS_BAR_HEIGHT,
              progressInsetX: 0,
              progressBottom: 0,
              progressRadius: 0,
            }
          : {}),
        borderColor,
        ...(cur.watched ? { tintColor: color4f(p.bg, 71 / 255) } : {}),
      };
    });

    return LimNode(
      {
        style: computed<TaffyStyle>(() => ({
          display: t.Display.Flex,
          position: t.Position.Relative,
          alignItems: t.AlignItems.Center,
          justifyContent: t.JustifyContent.Center,
          flexShrink: 0,
          size: {
            width: t.Dimension.length(coverWidth()),
            height: t.Dimension.length(coverHeight()),
          },
        })),
        visual: computed<VisualSpec>(() => {
          const w = coverWidth();
          const h = coverHeight();
          const r = Math.min(radius, w * 0.5, h * 0.5);
          const p = ctx.palette();
          const borderColor = p.dark ? color4f('#ffffff', 20 / 255) : color4f('#0f172a', 20 / 255);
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
            hit: HitMode.PassThroughSelf,
            transform: tactileScale.handle,
            underlay: [
              {
                op: 'shape',
                paint: { color: color4f(p.soft), antiAlias: true },
              },
            ],
            ...(overlay.length > 0 ? { overlay } : {}),
          };
        }),
      },
      Show({
        when: () => item().unavailable,
        fallback: (validScope) =>
          LimNode(
            {
              style: computed<TaffyStyle>(() => ({
                display: t.Display.Flex,
                position: t.Position.Relative,
                size: {
                  width: t.Dimension.length(coverWidth()),
                  height: t.Dimension.length(coverHeight()),
                },
              })),
              visual: fixed({ hit: HitMode.IgnoreSubtree }),
            },
            Image(validScope, {
              assetKey: () => item().coverAsset,
              role: fixed('cover'),
              width: coverWidth,
              height: coverHeight,
              radius: fixed(radius),
              fit: fixed('cover'),
              backdrop: () => color4f(ctx.palette().soft),
              mediaKey: () => item().mediaKey,
              mediaTitle: () => item().title,
              mediaInstanceKey: () => {
                const cur = item();
                return `history:${cur.index}:${cur.mediaKey}`;
              },
              coverDecor,
            }),
            Show({
              when: progressRatio,
              children: (progressScope, ratio) =>
                ProgressBar(progressScope, {
                  progress: ratio,
                  height: fixed(PROGRESS_BAR_HEIGHT),
                  radius: fixed(0),
                  tone: fixed('overlay'),
                  palette: ctx.palette,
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
                const text = durationText();
                return text.length > 0 ? text : null;
              },
              children: (badgeScope, text) =>
                CoverOverlayBadge(badgeScope, {
                  text,
                  tone: fixed('dark'),
                  palette: ctx.palette,
                  style: () => ({
                    position: t.Position.Absolute,
                    inset: {
                      right: t.LengthPercentageAuto.length(6),
                      bottom: t.LengthPercentageAuto.length(badgeBottomInset()),
                    },
                  }),
                }),
            }),
          ),
        children: (invalidScope) =>
          LimNode(
            {
              style: fixed<TaffyStyle>({
                display: t.Display.Flex,
                alignItems: t.AlignItems.Center,
                justifyContent: t.JustifyContent.Center,
                size: {
                  width: t.Dimension.length(58),
                  height: t.Dimension.length(26),
                },
              }),
              visual: () => {
                const p = ctx.palette();
                return {
                  shape: {
                    kind: 'RRect',
                    rect: { x: 0, y: 0, width: 58, height: 26 },
                    radius: 13,
                  },
                  hit: HitMode.IgnoreSubtree,
                  underlay: [
                    { op: 'shape', paint: { color: color4f(p.surface), antiAlias: true } },
                    {
                      op: 'shape',
                      geometry: {
                        kind: 'RRect',
                        rect: { x: 0.5, y: 0.5, width: 57, height: 25 },
                        radius: 12.5,
                      },
                      paint: {
                        style: 'Stroke',
                        strokeWidth: 1,
                        color: color4f(p.strong),
                        antiAlias: true,
                      },
                    },
                  ],
                };
              },
            },
            Text(invalidScope, {
              text: fixed(HISTORY_UNAVAILABLE_BADGE_LABEL),
              fontSize: fixed(TYPOGRAPHY.micro),
              fontWeight: fixed(400),
              color: () => color4f(ctx.palette().secondary),
              maxLines: fixed(1),
            }),
          ),
      }),
    );
  };

  const buildAuthorLiveRow = (
    rowScope: Scope,
    item: Accessor<HistoryVideoItem>,
    fontSize: number,
  ): LimChild => {
    const showRow = computed(() => {
      const cur = item();
      return cur.isLive || cur.displayAuthor.length > 0;
    });

    return Show({
      when: showRow,
      children: (metaScope) => {
        const canClickAuthor = computed(() => {
          const cur = item();
          return (
            !cur.unavailable &&
            cur.canOpenAuthor &&
            cur.authorId.trim().length > 0 &&
            cur.displayAuthor.length > 0
          );
        });

        const authorInteractive = useInteractive(metaScope, ctx.interactions, {
          onClick: () => {
            const cur = item();
            if (cur.canOpenAuthor && cur.authorId.trim().length > 0 && !cur.unavailable) {
              ctx.store.openAuthor(cur.authorId);
            }
          },
          trackHover: true,
          trackPress: false,
          pressInScroll: true,
          a11y: () => ({
            role: A11yRole.Button,
            label: item().displayAuthor,
          }),
        });

        return Row(
          metaScope,
          {
            width: '100%',
            align: 'center',
            gap: 5,
            shrink: 0,
            visual: fixed({ hit: HitMode.PassThroughSelf }),
          },
          Show({
            when: () => item().isLive,
            children: (liveScope) =>
              Row(
                liveScope,
                {
                  align: 'center',
                  gap: 5,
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
                    shape: {
                      kind: 'RRect',
                      rect: { x: 0, y: 0, width: LIVE_DOT_SIZE, height: LIVE_DOT_SIZE },
                      radius: LIVE_DOT_SIZE * 0.5,
                    },
                    hit: HitMode.IgnoreSubtree,
                    content: [
                      {
                        op: 'shape',
                        paint: {
                          color: color4f(resolveLiveDotColor(item().liveOnline, ctx.palette())),
                          antiAlias: true,
                        },
                      },
                    ],
                  }),
                }),
                Text(liveScope, {
                  text: () => (item().liveOnline ? '直播中' : '未开播'),
                  fontSize: fixed(fontSize),
                  fontWeight: fixed(400),
                  color: () => color4f(item().liveOnline ? ctx.palette().ink : ctx.palette().muted),
                  maxLines: fixed(1),
                }),
                Show({
                  when: () => item().displayAuthor.length > 0,
                  children: (sepScope) =>
                    Text(sepScope, {
                      text: fixed('·'),
                      fontSize: fixed(fontSize),
                      fontWeight: fixed(400),
                      color: () => color4f(ctx.palette().tertiary),
                      maxLines: fixed(1),
                    }),
                }),
              ),
          }),
          Show({
            when: () => item().displayAuthor.length > 0,
            children: () =>
              Show({
                when: canClickAuthor,
                fallback: (plainScope) =>
                  Text(plainScope, {
                    text: () => item().displayAuthor,
                    fontSize: fixed(fontSize),
                    fontWeight: fixed(400),
                    color: () => color4f(ctx.palette().muted),
                    maxLines: fixed(1),
                    ellipsis: fixed(true),
                    style: fixed({
                      flexGrow: 1,
                      flexShrink: 1,
                      minSize: { width: t.Dimension.length(0) },
                    }),
                  }),
                children: (linkScope) =>
                  LimNode(
                    {
                      style: fixed<TaffyStyle>({
                        display: t.Display.Flex,
                        flexShrink: 1,
                        minSize: { width: t.Dimension.length(0) },
                      }),
                      visual: fixed({ hit: HitMode.Auto }),
                      attach: authorInteractive.attach,
                    },
                    Text(linkScope, {
                      text: () => item().displayAuthor,
                      fontSize: fixed(fontSize),
                      fontWeight: fixed(400),
                      color: () =>
                        color4f(
                          !ctx.isTouch() && authorInteractive.hovered()
                            ? ctx.palette().ink
                            : ctx.palette().muted,
                        ),
                      maxLines: fixed(1),
                      ellipsis: fixed(true),
                      style: fixed({
                        flexShrink: 1,
                        minSize: { width: t.Dimension.length(0) },
                      }),
                    }),
                  ),
              }),
          }),
        );
      },
    });
  };

  const buildProgressTimeRow = (rowScope: Scope, item: Accessor<HistoryVideoItem>): LimChild => {
    const statusLabel = computed(() => {
      const cur = item();
      if (cur.isArticle || cur.isLive) return '';
      return cur.statusText.trim();
    });
    const showRow = computed(() => {
      const cur = item();
      return cur.isArticle || statusLabel().length > 0 || cur.timeText.trim().length > 0;
    });

    return Show({
      when: showRow,
      children: (metaScope) =>
        Row(
          metaScope,
          {
            width: '100%',
            align: 'center',
            gap: 5,
            shrink: 0,
            visual: fixed({ hit: HitMode.IgnoreSubtree }),
          },
          Show({
            when: () => item().isArticle,
            children: (tagScope) =>
              Badge(tagScope, {
                text: fixed(HISTORY_ARTICLE_TAG_LABEL),
                tone: fixed('neutral'),
                palette: ctx.palette,
              }),
          }),
          Show({
            when: () => {
              const s = statusLabel();
              return s.length > 0 ? s : null;
            },
            children: (statusScope, statusText) =>
              Text(statusScope, {
                text: statusText,
                fontSize: fixed(TYPOGRAPHY.micro),
                fontWeight: fixed(400),
                color: () => color4f(ctx.palette().muted),
                maxLines: fixed(1),
              }),
          }),
          Show({
            when: () => {
              const cur = item();
              const hasLeft = cur.isArticle || statusLabel().length > 0;
              return hasLeft && cur.timeText.trim().length > 0;
            },
            children: (sepScope) =>
              Text(sepScope, {
                text: fixed('·'),
                fontSize: fixed(TYPOGRAPHY.micro),
                fontWeight: fixed(400),
                color: () => color4f(ctx.palette().tertiary),
                maxLines: fixed(1),
              }),
          }),
          Show({
            when: () => {
              const time = item().timeText.trim();
              return time.length > 0 ? time : null;
            },
            children: (timeScope, timeText) =>
              Text(timeScope, {
                text: timeText,
                fontSize: fixed(TYPOGRAPHY.micro),
                fontWeight: fixed(400),
                color: () => color4f(ctx.palette().muted),
                maxLines: fixed(1),
                ellipsis: fixed(true),
                style: fixed({
                  flexShrink: 1,
                  minSize: { width: t.Dimension.length(0) },
                }),
              }),
          }),
        ),
    });
  };

  const hasCardAction = (item: Accessor<HistoryVideoItem>): boolean => {
    const cur = item();
    return cur.unavailable ? cur.canRemove : cur.hasMenu;
  };

  const buildCardActionButton = (cardScope: Scope, item: Accessor<HistoryVideoItem>): LimChild => {
    const showAction = computed(() => hasCardAction(item));
    const actionVisualSize = computed(() =>
      ctx.isTouch() ? TOUCH_CARD_ACTION_SIZE : DESKTOP_CARD_ACTION_SIZE,
    );

    return Show({
      when: showAction,
      children: (btnScope) =>
        IconActionButton(btnScope, {
          icon: () => (item().unavailable ? 'close' : 'more'),
          iconSize: fixed(16),
          size: fixed(HIT_TARGET_MIN),
          visualSize: actionVisualSize,
          tone: fixed('ghost'),
          label: () => (item().unavailable ? '移除失效记录' : '更多操作'),
          palette: ctx.palette,
          interactions: ctx.interactions,
          reduced: ctx.reduced,
          pressInScroll: true,
          style: computed<TaffyStyle>(() => ({
            position: t.Position.Absolute,
            inset: {
              top: t.LengthPercentageAuto.length(ctx.isTouch() ? -10 : -4),
              right: t.LengthPercentageAuto.length(ctx.isTouch() ? -8 : -4),
            },
          })),
          onTrigger: (anchor) => {
            const cur = item();
            if (cur.unavailable) {
              ctx.store.removeItem(cur.id);
            } else {
              ctx.store.openItemMenu(cur.id, anchor);
            }
          },
        }),
    });
  };

  const renderDesktopHistoryCard = (
    cardScope: Scope,
    item: Accessor<HistoryVideoItem>,
  ): LimChild => {
    const coverH = computed(() => ctx.desktopCardWidth() * HISTORY_COVER_ASPECT_RATIO);
    let cardHandle: NodeHandle | null = null;
    let cancelledByScroll = false;

    const interactive = useInteractive(cardScope, ctx.interactions, {
      onClick: () => {
        const cur = item();
        if (!cur.unavailable && cur.canOpen) {
          ctx.store.openItem(cur.id);
        }
      },
      onContextMenu: (handle, pointer) => {
        const cur = item();
        if (!cur.unavailable && cur.hasMenu) {
          ctx.store.openItemMenu(
            cur.id,
            measureAnchorBox(handle, pointer, {
              fallbackWidth: ctx.desktopCardWidth(),
              fallbackHeight: coverH() + 95,
            }),
          );
        }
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
      onLongPress: (pointer) => {
        if (cancelledByScroll) return;
        const cur = item();
        if (!cur.unavailable && cur.hasMenu) {
          ctx.store.openItemMenu(
            cur.id,
            measureAnchorBox(cardHandle, pointer, {
              fallbackWidth: ctx.desktopCardWidth(),
              fallbackHeight: coverH() + 95,
            }),
          );
        }
      },
      trackPress: true,
      trackHover: true,
      pressInScroll: true,
      a11y: () => {
        const cur = item();
        return {
          role: A11yRole.Button,
          label: cur.title || (cur.unavailable ? '已失效视频' : '历史记录'),
          description: cur.displayAuthor,
          disabled: cur.unavailable || !cur.canOpen,
        };
      },
    });

    const captureHandle = (handle: NodeHandle): (() => void) => {
      cardHandle = handle;
      return () => {
        if (cardHandle === handle) {
          cardHandle = null;
        }
      };
    };

    return Column(
      cardScope,
      {
        width: '100%',
        gap: 10,
        shrink: 0,
        visual: () => ({
          hit: item().unavailable ? HitMode.PassThroughSelf : HitMode.Auto,
        }),
        attach: [captureHandle, interactive.attach],
      },
      buildCardCover(
        cardScope,
        item,
        ctx.desktopCardWidth,
        coverH,
        HISTORY_DESKTOP_COVER_RADIUS,
        interactive.pressed,
        interactive.hovered,
      ),
      Column(
        cardScope,
        {
          width: '100%',
          gap: 4,
          shrink: 0,
          style: fixed({ position: t.Position.Relative }),
          visual: fixed({ hit: HitMode.PassThroughSelf }),
        },
        Row(
          cardScope,
          {
            width: '100%',
            align: 'start',
            padding: () => ({ right: hasCardAction(item) ? 34 : 0 }),
            shrink: 0,
            visual: fixed({ hit: HitMode.PassThroughSelf }),
          },
          Text(cardScope, {
            text: () => item().title || (item().unavailable ? '已失效视频' : ''),
            fontSize: fixed(TYPOGRAPHY.label),
            fontWeight: fixed(500),
            lineHeight: fixed(TYPOGRAPHY.label * 1.45),
            color: () => color4f(item().unavailable ? ctx.palette().secondary : ctx.palette().ink),
            maxLines: fixed(2),
            ellipsis: fixed(true),
            style: fixed({
              flexGrow: 1,
              flexShrink: 1,
              minSize: { width: t.Dimension.length(0) },
            }),
          }),
        ),
        buildCardActionButton(cardScope, item),
        buildAuthorLiveRow(cardScope, item, TYPOGRAPHY.caption),
        buildProgressTimeRow(cardScope, item),
      ),
    );
  };

  const renderMobileHistoryCard = (
    cardScope: Scope,
    item: Accessor<HistoryVideoItem>,
  ): LimChild => {
    const small = computed(() => ctx.width() <= HISTORY_SMALL_MOBILE_BREAKPOINT);
    const coverW = computed(() =>
      small() ? HISTORY_SMALL_MOBILE_COVER_WIDTH : HISTORY_MOBILE_COVER_WIDTH,
    );
    const coverH = computed(() => coverW() * HISTORY_COVER_ASPECT_RATIO);
    let cardHandle: NodeHandle | null = null;
    let cancelledByScroll = false;

    const interactive = useInteractive(cardScope, ctx.interactions, {
      onClick: () => {
        const cur = item();
        if (!cur.unavailable && cur.canOpen) {
          ctx.store.openItem(cur.id);
        }
      },
      onContextMenu: (handle, pointer) => {
        const cur = item();
        if (!cur.unavailable && cur.hasMenu) {
          ctx.store.openItemMenu(
            cur.id,
            measureAnchorBox(handle, pointer, {
              fallbackWidth: ctx.contentWidth(),
              fallbackHeight: 88,
            }),
          );
        }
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
      onLongPress: (pointer) => {
        if (cancelledByScroll) return;
        const cur = item();
        if (!cur.unavailable && cur.hasMenu) {
          ctx.store.openItemMenu(
            cur.id,
            measureAnchorBox(cardHandle, pointer, {
              fallbackWidth: ctx.contentWidth(),
              fallbackHeight: 88,
            }),
          );
        }
      },
      trackPress: true,
      trackHover: false,
      pressInScroll: true,
      a11y: () => {
        const cur = item();
        return {
          role: A11yRole.Button,
          label: cur.title || (cur.unavailable ? '已失效视频' : '历史记录'),
          description: cur.displayAuthor,
          disabled: cur.unavailable || !cur.canOpen,
        };
      },
    });

    const captureHandle = (handle: NodeHandle): (() => void) => {
      cardHandle = handle;
      return () => {
        if (cardHandle === handle) {
          cardHandle = null;
        }
      };
    };

    return Row(
      cardScope,
      {
        width: '100%',
        align: 'start',
        gap: () => (small() ? 10 : 12),
        padding: { bottom: HISTORY_MOBILE_ROW_GAP },
        shrink: 0,
        visual: () => ({
          hit: item().unavailable ? HitMode.PassThroughSelf : HitMode.Auto,
        }),
        attach: [captureHandle, interactive.attach],
      },
      buildCardCover(
        cardScope,
        item,
        coverW,
        coverH,
        HISTORY_MOBILE_COVER_RADIUS,
        interactive.pressed,
        () => false,
      ),
      Column(
        cardScope,
        {
          grow: 1,
          shrink: 1,
          minWidth: 0,
          gap: 4,
          style: fixed({ position: t.Position.Relative }),
          visual: fixed({ hit: HitMode.PassThroughSelf }),
        },
        Row(
          cardScope,
          {
            width: '100%',
            align: 'start',
            padding: () => ({ right: hasCardAction(item) ? 34 : 0 }),
            visual: fixed({ hit: HitMode.PassThroughSelf }),
          },
          Text(cardScope, {
            text: () => item().title || (item().unavailable ? '已失效视频' : ''),
            fontSize: () => (item().unavailable ? TYPOGRAPHY.label : 13.5),
            fontWeight: fixed(500),
            lineHeight: () => (item().unavailable ? TYPOGRAPHY.label * 1.45 : 13.5 * 1.42),
            color: () => color4f(item().unavailable ? ctx.palette().secondary : ctx.palette().ink),
            maxLines: fixed(2),
            ellipsis: fixed(true),
            style: fixed({
              flexGrow: 1,
              flexShrink: 1,
              minSize: { width: t.Dimension.length(0) },
            }),
          }),
        ),
        buildCardActionButton(cardScope, item),
        buildAuthorLiveRow(cardScope, item, TYPOGRAPHY.micro),
        buildProgressTimeRow(cardScope, item),
      ),
    );
  };

  return Show({
    when: ctx.isMobile,
    fallback: (desktopScope) =>
      Grid(
        desktopScope,
        {
          columns: ctx.columns,
          columnGap: HISTORY_GRID_COLUMN_GAP,
          width: '100%',
          align: 'start',
          padding: { bottom: HISTORY_DESKTOP_ROW_GAP },
          visual: fixed({ hit: HitMode.PassThroughSelf }),
        },
        For({
          each: () => row().items,
          key: (it) => `${it.id}:${it.index}`,
          children: renderDesktopHistoryCard,
        }),
      ),
    children: (mobileScope) =>
      Column(
        mobileScope,
        {
          width: '100%',
          shrink: 0,
          visual: fixed({ hit: HitMode.PassThroughSelf }),
        },
        For({
          each: () => row().items,
          key: (it) => `${it.id}:${it.index}`,
          children: renderMobileHistoryCard,
        }),
      ),
  });
}

export function HistorySkeletonView(
  scope: Scope,
  ctx: Pick<
    HistoryRowRenderContext,
    'width' | 'contentWidth' | 'isMobile' | 'columns' | 'desktopCardWidth' | 'palette' | 'store'
  >,
): LimChild {
  const skelColor = computed(() => color4f(ctx.palette().soft));
  const skelItems = computed(() =>
    ctx.store.cloud() && !ctx.store.searching() ? SKELETON_EIGHT : SKELETON_SIX,
  );

  const buildDesktopSkeletonCard = (cardScope: Scope): LimChild => {
    const coverH = computed(() => ctx.desktopCardWidth() * HISTORY_COVER_ASPECT_RATIO);
    return Column(
      cardScope,
      {
        width: '100%',
        gap: 10,
        shrink: 0,
        visual: fixed({ hit: HitMode.IgnoreSubtree }),
      },
      Skeleton(cardScope, {
        width: ctx.desktopCardWidth,
        height: coverH,
        radius: fixed(HISTORY_DESKTOP_COVER_RADIUS),
        color: skelColor,
      }),
      Column(
        cardScope,
        {
          width: '100%',
          gap: 6,
          visual: fixed({ hit: HitMode.IgnoreSubtree }),
        },
        Skeleton(cardScope, {
          width: () => Math.max(24, ctx.desktopCardWidth() * 0.92),
          height: fixed(14),
          radius: fixed(6),
          color: skelColor,
        }),
        Skeleton(cardScope, {
          width: () => Math.max(24, ctx.desktopCardWidth() * 0.65),
          height: fixed(14),
          radius: fixed(6),
          color: skelColor,
        }),
        Skeleton(cardScope, {
          width: () => Math.max(24, ctx.desktopCardWidth() * 0.48),
          height: fixed(13),
          radius: fixed(6),
          color: skelColor,
        }),
        Skeleton(cardScope, {
          width: () => Math.max(24, ctx.desktopCardWidth() * 0.42),
          height: fixed(12),
          radius: fixed(6),
          color: skelColor,
        }),
      ),
    );
  };

  const buildMobileSkeletonCard = (cardScope: Scope): LimChild => {
    const small = computed(() => ctx.width() <= HISTORY_SMALL_MOBILE_BREAKPOINT);
    const coverW = computed(() =>
      small() ? HISTORY_SMALL_MOBILE_COVER_WIDTH : HISTORY_MOBILE_COVER_WIDTH,
    );
    const coverH = computed(() => coverW() * HISTORY_COVER_ASPECT_RATIO);
    const textW = computed(() => Math.max(60, ctx.contentWidth() - coverW() - (small() ? 10 : 12)));

    return Row(
      cardScope,
      {
        width: '100%',
        align: 'start',
        gap: () => (small() ? 10 : 12),
        visual: fixed({ hit: HitMode.IgnoreSubtree }),
      },
      Skeleton(cardScope, {
        width: coverW,
        height: coverH,
        radius: fixed(HISTORY_MOBILE_COVER_RADIUS),
        color: skelColor,
      }),
      Column(
        cardScope,
        {
          grow: 1,
          shrink: 1,
          gap: 8,
          visual: fixed({ hit: HitMode.IgnoreSubtree }),
        },
        Skeleton(cardScope, {
          width: () => textW() * 0.92,
          height: fixed(14),
          radius: fixed(6),
          color: skelColor,
        }),
        Skeleton(cardScope, {
          width: () => textW() * 0.62,
          height: fixed(12),
          radius: fixed(6),
          color: skelColor,
        }),
        Skeleton(cardScope, {
          width: () => textW() * 0.45,
          height: fixed(12),
          radius: fixed(6),
          color: skelColor,
        }),
      ),
    );
  };

  return Column(
    scope,
    {
      width: '100%',
      shrink: 0,
      visual: fixed({ hit: HitMode.IgnoreSubtree }),
    },
    Show({
      when: () => !ctx.store.searching(),
      children: (headerSkelScope) =>
        Row(
          headerSkelScope,
          {
            width: '100%',
            height: HISTORY_GROUP_HEADER_HEIGHT,
            align: 'center',
            padding: { bottom: 12 },
            shrink: 0,
            visual: fixed({ hit: HitMode.IgnoreSubtree }),
          },
          Skeleton(headerSkelScope, {
            width: fixed(48),
            height: fixed(15),
            radius: fixed(6),
            color: skelColor,
          }),
        ),
    }),
    Show({
      when: ctx.isMobile,
      fallback: (gridSkelScope) =>
        Grid(
          gridSkelScope,
          {
            columns: ctx.columns,
            columnGap: HISTORY_GRID_COLUMN_GAP,
            rowGap: HISTORY_DESKTOP_ROW_GAP,
            width: '100%',
            align: 'start',
            visual: fixed({ hit: HitMode.IgnoreSubtree }),
          },
          For({
            each: skelItems,
            key: (idx) => idx,
            children: (itemScope) => buildDesktopSkeletonCard(itemScope),
          }),
        ),
      children: (listSkelScope) =>
        Column(
          listSkelScope,
          {
            width: '100%',
            gap: HISTORY_MOBILE_ROW_GAP,
            shrink: 0,
            visual: fixed({ hit: HitMode.IgnoreSubtree }),
          },
          For({
            each: skelItems,
            key: (idx) => idx,
            children: (itemScope) => buildMobileSkeletonCard(itemScope),
          }),
        ),
    }),
  );
}
