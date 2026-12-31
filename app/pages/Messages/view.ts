import {
  For,
  LimNode,
  Show,
  computed,
  fixed,
  untrack,
  watch,
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import { HitMode, taffy, type NodeShape, type TaffyStyle, type VisualSpec } from '@lim/ui-core';
import { A11yRole, useInteractive, type InteractionRegistry } from '@lim/signals-widgets';
import {
  Avatar,
  Button,
  Card,
  Column,
  EmptyState,
  Icon,
  Image,
  RetryState,
  Row,
  Skeleton,
  Tabs,
  Text,
  VirtualList,
  createTabContentFade,
  type VirtualListController,
} from '../../components';
import { normalizeLoadFailure, type LoadFailure } from '../../contracts/loadFailure';
import type {
  M2PageFrame,
  MessageControlProjection,
  MessageItemProjection,
  MessagesProjection,
  MessageUnreadCounts,
} from '../../contracts/m2';
import type { PageInput } from '../../contracts/sections';
import { emitUiIntent } from '../../native/uiIntents';
import { channel } from '../../stores/inbox';
import {
  EMPTY_UNREAD_COUNTS,
  createMessagesStore,
  type MessagesStore,
} from '../../stores/messages';
import {
  HIT_TARGET_MIN,
  NARROW_BREAKPOINT,
  TYPOGRAPHY,
  WIDE_BREAKPOINT,
  color4f,
  edgeMargin,
  resolvePalette,
  type ThemePalette,
} from '../../theme/tokens';

export type MessagesPageAddress = PageInput & {
  readonly viewportHeight: number;
  readonly failed: boolean;
  readonly generation: string;
};

export interface MessagesPageContext {
  readonly address: Accessor<MessagesPageAddress>;
  readonly dark: Accessor<boolean>;
  readonly reduced: Accessor<boolean>;
  readonly interactions: InteractionRegistry;
}

export interface MountedMessagesPage {
  readonly node: LimChild;
  readonly sync: (address: MessagesPageAddress) => void;
}

export interface MessagesViewProps {
  readonly width: Accessor<number>;
  readonly height: Accessor<number>;
  readonly viewportHeight: Accessor<number>;
  readonly frame: Accessor<M2PageFrame>;
  readonly dark: Accessor<boolean>;
  readonly reduced: Accessor<boolean>;
  readonly store: MessagesStore;
  readonly interactions: InteractionRegistry;
  readonly onListController?: ((ctrl: VirtualListController) => void) | undefined;
}

export const MESSAGES_MAX_WIDTH = 976;
export const MESSAGES_TABS_HEIGHT = 44;
export const MESSAGES_MOBILE_BREAKPOINT = 600;
export const MESSAGES_THUMB_MIN_WIDTH = 360;
export const MESSAGES_THUMB_WIDTH = 72;
export const MESSAGES_THUMB_HEIGHT = 42;
export const MESSAGES_THUMB_RADIUS = 10;
export const MESSAGES_QUOTE_RADIUS = 10;
export const MESSAGES_NOTICE_RADIUS = 10;
export const MESSAGES_SKELETON_COUNT = 5;
export const MESSAGES_LIGHT_LIKE_ACTIVE = '#bd335d';
export const MESSAGES_NOTICE_TEXT = '暂不支持站内查看该类型内容的原评论，可点击头像查看对方空间';
export const MESSAGES_GUEST_TITLE = '消息中心';
export const MESSAGES_GUEST_DESCRIPTION = '登录后查看 B 站回复、@ 与点赞通知';
export const MESSAGES_GUEST_ACTION = '去登录';

const SKELETON_ROWS = [0, 1, 2, 3, 4] as const;
const LIST_TOP_SPACING = 8;
const FOOTER_HEIGHT = 48;

function resolveRowPadY(viewportWidth: number): number {
  if (viewportWidth <= 400) return 13.6;
  if (viewportWidth <= MESSAGES_MOBILE_BREAKPOINT) return 14.4;
  return 16;
}

function resolveAvatarSize(viewportWidth: number): number {
  return viewportWidth <= MESSAGES_MOBILE_BREAKPOINT ? 40 : 44;
}

function resolveAvatarGap(viewportWidth: number): number {
  return viewportWidth <= MESSAGES_MOBILE_BREAKPOINT ? 11.2 : 12.8;
}

function hasVisibleThumb(item: MessageItemProjection, viewportWidth: number): boolean {
  return (
    !item.system && viewportWidth >= MESSAGES_THUMB_MIN_WIDTH && item.thumbAsset.trim().length > 0
  );
}

function estimateTextLines(
  text: string,
  maxWidth: number,
  fontSize: number,
  maxLines?: number,
): number {
  if (text.length === 0 || maxWidth <= 0 || fontSize <= 0) return 0;
  let total = 0;
  const paragraphs = text.split('\n');
  for (let i = 0; i < paragraphs.length; i++) {
    const para = paragraphs[i]!;
    if (para.length === 0) {
      total += 1;
      continue;
    }
    let width = 0;
    for (const ch of Array.from(para)) {
      const cp = ch.codePointAt(0) ?? 0;
      width += cp > 0xff ? fontSize : fontSize * 0.56;
    }
    total += Math.max(1, Math.ceil(width / maxWidth));
  }
  return maxLines !== undefined ? Math.min(total, maxLines) : total;
}

export function estimateMessageRowHeight(
  item: MessageItemProjection,
  index: number,
  contentWidth: number,
  viewportWidth: number,
  coarse: boolean,
): number {
  const padY = resolveRowPadY(viewportWidth);
  const avatar = resolveAvatarSize(viewportWidth);
  const gap = resolveAvatarGap(viewportWidth);
  const thumb = hasVisibleThumb(item, viewportWidth);
  const left = item.system ? 0 : avatar + gap;
  const right = thumb ? MESSAGES_THUMB_WIDTH + gap : 0;
  const bodyWidth = Math.max(80, contentWidth - left - right);

  const titleFont = item.system ? 14.08 : 13.125;
  const titleLineH = titleFont * 1.45;
  const timeW = item.timeText.length > 0 ? item.timeText.length * 11.8 * 0.65 + 8 : 0;
  const headW = Math.max(40, bodyWidth - timeW);

  let innerH: number;
  if (item.system) {
    const titleLines = Math.max(1, estimateTextLines(item.title, headW, titleFont));
    innerH = titleLines * titleLineH;
  } else {
    const headText = item.summary.length > 0 ? `${item.title} ${item.summary}` : item.title;
    const headLines = Math.max(1, estimateTextLines(headText, headW, 13.125));
    innerH = headLines * (13.125 * 1.45);
  }

  if (item.content.length > 0) {
    const contentLines = estimateTextLines(item.content, bodyWidth, 14);
    innerH += 6.4 + contentLines * (14 * 1.55);
  }

  if (!item.system && item.quote.length > 0) {
    const quoteLines = estimateTextLines(item.quote, Math.max(40, bodyWidth - 24.4), 12.48, 2);
    innerH += 6.4 + 14.4 + quoteLines * (12.48 * 1.45);
  }

  if (!item.system && item.controls.length > 0) {
    const touch = viewportWidth <= MESSAGES_MOBILE_BREAKPOINT || coarse;
    innerH += 6.4 + 2.4 + (touch ? HIT_TARGET_MIN : 28);
  }

  if (!item.system) {
    innerH = Math.max(innerH, thumb ? MESSAGES_THUMB_HEIGHT + 24 : avatar);
  }

  const dividerH = index > 0 ? 1 : 0;
  return Math.ceil(innerH + padY * 2 + dividerH);
}

function buildDividerNode(palette: Accessor<ThemePalette>): LimChild {
  const t = taffy();
  return LimNode({
    style: fixed({
      flexShrink: 0,
      size: {
        width: t.Dimension.percent(1),
        height: t.Dimension.length(1),
      },
    }),
    visual: () => ({
      hit: HitMode.IgnoreSubtree,
      content: [
        {
          op: 'shape',
          paint: { color: color4f(palette().line) },
        },
      ],
    }),
  });
}

function resolveLikeColor(control: MessageControlProjection, palette: ThemePalette): string {
  if (!control.active) return palette.muted;
  return palette.dark ? palette.accent : MESSAGES_LIGHT_LIKE_ACTIVE;
}

export function MessagesView(scope: Scope, props: MessagesViewProps): LimChild {
  const t = taffy();
  const palette = computed(() => resolvePalette(props.dark()));

  const layoutMetrics = computed(() => {
    const f = props.frame();
    const w = props.width();
    const contentWidth = Math.max(1, Math.min(MESSAGES_MAX_WIDTH, f.width));
    const leftPad = f.x + Math.max(0, f.width - contentWidth) * 0.5;
    const rightPad = Math.max(0, w - leftPad - contentWidth);
    const bottomPad = f.bottom + edgeMargin(w);
    const listViewportHeight = Math.max(1, props.viewportHeight() - f.y - MESSAGES_TABS_HEIGHT);
    return {
      frameY: f.y,
      frameBottom: f.bottom,
      contentWidth,
      leftPad,
      rightPad,
      bottomPad,
      listViewportHeight,
    };
  });

  const contentWidth = computed(() => layoutMetrics().contentWidth);
  const leftPad = computed(() => layoutMetrics().leftPad);
  const rightPad = computed(() => layoutMetrics().rightPad);
  const bottomPad = computed(() => layoutMetrics().bottomPad);
  const listViewportHeight = computed(() => layoutMetrics().listViewportHeight);

  const rowPadY = computed(() => resolveRowPadY(props.width()));
  const avatarSize = computed(() => resolveAvatarSize(props.width()));
  const avatarGap = computed(() => resolveAvatarGap(props.width()));
  const isTouchControls = computed(
    () => props.width() <= MESSAGES_MOBILE_BREAKPOINT || props.store.coarse(),
  );

  const initialFailure = computed<LoadFailure | null>(() => {
    const f = props.store.loadFailure();
    return f !== null && f.phase === 'initial' ? f : null;
  });
  const refreshFailure = computed<LoadFailure | null>(() => {
    const f = props.store.loadFailure();
    return f !== null && f.phase === 'refresh' ? f : null;
  });
  const appendFailure = computed<LoadFailure | null>(() => {
    const f = props.store.loadFailure();
    return f !== null && f.phase === 'append' ? f : null;
  });

  const renderRefreshBanner = (bannerScope: Scope): LimChild =>
    RetryState(bannerScope, {
      failure: refreshFailure,
      onRetry: () => props.store.retry('refresh'),
      busy: () => props.store.loading() || props.store.pending(),
      width: contentWidth,
      palette,
      interactions: props.interactions,
      reduced: props.reduced,
      pressInScroll: true,
      style: fixed({
        margin: { bottom: t.LengthPercentageAuto.length(12) },
      }),
    });

  const renderUnsupportedNotice = (noticeScope: Scope): LimChild =>
    Card(
      noticeScope,
      {
        palette,
        width: contentWidth,
        radius: MESSAGES_NOTICE_RADIUS,
        background: () => palette().soft,
        outlined: true,
        padding: { top: 6, bottom: 6, left: 14, right: 6 },
        style: fixed({
          flexDirection: t.FlexDirection.Row,
          alignItems: t.AlignItems.Center,
          flexShrink: 0,
          gap: { width: t.LengthPercentage.length(8) },
          margin: { bottom: t.LengthPercentageAuto.length(12) },
        }),
      },
      Icon(noticeScope, {
        name: fixed('info'),
        size: fixed(15),
        color: () => color4f(palette().tertiary),
      }),
      Text(noticeScope, {
        text: fixed(MESSAGES_NOTICE_TEXT),
        fontSize: fixed(TYPOGRAPHY.caption),
        fontWeight: fixed(400),
        lineHeight: fixed(TYPOGRAPHY.caption * TYPOGRAPHY.lineHeightRatio),
        color: () => color4f(palette().muted),
        style: fixed({
          flexGrow: 1,
          flexShrink: 1,
          minSize: { width: t.Dimension.length(0) },
        }),
      }),
      Button(noticeScope, {
        variant: 'ghost',
        icon: fixed('close'),
        iconSize: fixed(15),
        minHitHeight: HIT_TARGET_MIN,
        color: () => palette().muted,
        a11yLabel: fixed('关闭提示'),
        palette,
        interactions: props.interactions,
        reduced: props.reduced,
        pressInScroll: true,
        style: fixed({
          minSize: {
            width: t.Dimension.length(HIT_TARGET_MIN),
            height: t.Dimension.length(HIT_TARGET_MIN),
          },
        }),
        onClick: () => props.store.dismissNotice(),
      }),
    );

  const renderMessageRow = (
    itemScope: Scope,
    item: Accessor<MessageItemProjection>,
    index: Accessor<number>,
  ): LimChild => {
    const showThumb = computed(() => hasVisibleThumb(item(), props.width()));
    const bodyColumnWidth = computed(() => {
      const cur = item();
      const leftOffset = cur.system ? 0 : avatarSize() + avatarGap();
      const rightOffset = showThumb() ? MESSAGES_THUMB_WIDTH + avatarGap() : 0;
      return Math.max(1, contentWidth() - leftOffset - rightOffset);
    });
    const quoteTextMaxWidth = computed(() => Math.max(1, bodyColumnWidth() - 24.4));

    const bodyInteractive = useInteractive(itemScope, props.interactions, {
      onClick: () => {
        const cur = item();
        if (cur.canOpenBody) {
          props.store.openBody(cur.index);
        }
      },
      trackPress: true,
      trackHover: false,
      pressInScroll: true,
      a11y: () => {
        const cur = item();
        if (!cur.canOpenBody) return null;
        const label = cur.title || (cur.system ? '系统通知' : '消息');
        const desc = cur.content || cur.summary;
        return {
          role: A11yRole.Button,
          label,
          ...(desc.length > 0 ? { description: desc } : {}),
        };
      },
    });

    const rowVisual = (): VisualSpec => {
      const canOpen = item().canOpenBody;
      const spec: VisualSpec = {
        hit: canOpen ? HitMode.Auto : HitMode.PassThroughSelf,
      };
      if (canOpen && bodyInteractive.pressed()) {
        spec.layer = { opacity: 0.72 };
      }
      return spec;
    };

    return Column(
      itemScope,
      {
        width: '100%',
        shrink: 0,
        visual: fixed({ hit: HitMode.PassThroughSelf }),
      },
      Show({
        when: () => index() > 0,
        children: () => buildDividerNode(palette),
      }),
      Row(
        itemScope,
        {
          width: '100%',
          align: 'start',
          gap: avatarGap,
          padding: computed(() => ({
            top: rowPadY(),
            bottom: rowPadY(),
          })),
          shrink: 0,
          visual: rowVisual,
          attach: bodyInteractive.attach,
        },
        Show({
          when: () => !item().system,
          children: (avatarScope) => {
            const actorInteractive = useInteractive(avatarScope, props.interactions, {
              onClick: () => {
                const cur = item();
                if (cur.canOpenActor) {
                  props.store.openActor(cur.index);
                }
              },
              trackPress: true,
              trackHover: false,
              pressInScroll: true,
              a11y: () => {
                const cur = item();
                if (cur.system || !cur.canOpenActor) return null;
                return {
                  role: A11yRole.Button,
                  label: `${cur.title || cur.avatarFallback || '用户'} 个人空间`,
                };
              },
            });

            return LimNode(
              {
                style: computed<TaffyStyle>(() => {
                  const side = avatarSize();
                  return {
                    flexShrink: 0,
                    size: {
                      width: t.Dimension.length(side),
                      height: t.Dimension.length(side),
                    },
                  };
                }),
                visual: (): VisualSpec => {
                  const clickable = item().canOpenActor;
                  const spec: VisualSpec = {
                    hit: clickable ? HitMode.Auto : HitMode.IgnoreSubtree,
                  };
                  if (clickable && actorInteractive.pressed()) {
                    spec.layer = { opacity: 0.72 };
                  }
                  return spec;
                },
                attach: actorInteractive.attach,
              },
              Avatar(avatarScope, {
                size: avatarSize,
                variant: fixed('creator'),
                name: () => item().avatarFallback,
                assetKey: () => item().avatarAsset,
                palette,
              }),
            );
          },
        }),
        Column(
          itemScope,
          {
            grow: 1,
            shrink: 1,
            minWidth: 0,
            gap: 6.4,
            visual: fixed({ hit: HitMode.PassThroughSelf }),
          },
          Row(
            itemScope,
            {
              width: '100%',
              align: 'start',
              justify: 'between',
              gap: 8,
              visual: fixed({ hit: HitMode.PassThroughSelf }),
            },
            Row(
              itemScope,
              {
                grow: 1,
                shrink: 1,
                minWidth: 0,
                wrap: true,
                align: 'center',
                columnGap: 5.6,
                rowGap: 2.4,
                visual: fixed({ hit: HitMode.PassThroughSelf }),
              },
              Text(itemScope, {
                text: () => item().title,
                fontSize: () => (item().system ? 14.08 : 13.125),
                fontWeight: fixed(600),
                lineHeight: () => (item().system ? 14.08 : 13.125) * 1.45,
                color: () => color4f(palette().ink),
              }),
              Show({
                when: () => !item().system && item().summary.length > 0,
                children: (summaryScope) =>
                  Text(summaryScope, {
                    text: () => item().summary,
                    fontSize: fixed(13.125),
                    fontWeight: fixed(400),
                    lineHeight: fixed(13.125 * 1.45),
                    color: () => color4f(palette().muted),
                  }),
              }),
            ),
            Show({
              when: () => item().timeText.length > 0,
              children: (timeScope) =>
                Text(timeScope, {
                  text: () => item().timeText,
                  fontSize: fixed(11.8),
                  fontWeight: fixed(400),
                  lineHeight: fixed(19.04),
                  color: () => color4f(palette().muted),
                  align: fixed('right'),
                  maxLines: fixed(1),
                  style: fixed({ flexShrink: 0 }),
                }),
            }),
          ),
          Show({
            when: () => item().content.length > 0,
            children: (contentScope) =>
              Text(contentScope, {
                text: () => item().content,
                fontSize: fixed(TYPOGRAPHY.label),
                fontWeight: fixed(400),
                lineHeight: fixed(TYPOGRAPHY.label * 1.55),
                color: () => color4f(palette().ink),
              }),
          }),
          Show({
            when: () => !item().system && item().quote.length > 0,
            children: (quoteScope) =>
              Card(
                quoteScope,
                {
                  palette,
                  radius: MESSAGES_QUOTE_RADIUS,
                  background: () => palette().soft,
                  padding: { top: 7.2, bottom: 7.2, left: 13.2, right: 11.2 },
                  style: fixed({
                    position: t.Position.Relative,
                    size: { width: t.Dimension.percent(1) },
                    flexShrink: 0,
                  }),
                },
                LimNode({
                  style: fixed({
                    position: t.Position.Absolute,
                    inset: {
                      left: t.LengthPercentageAuto.length(0),
                      top: t.LengthPercentageAuto.length(5),
                      bottom: t.LengthPercentageAuto.length(5),
                    },
                    size: { width: t.Dimension.length(2) },
                  }),
                  visual: () => ({
                    hit: HitMode.IgnoreSubtree,
                    content: [
                      {
                        op: 'shape',
                        paint: { color: color4f(palette().strong), antiAlias: true },
                      },
                    ],
                  }),
                }),
                Text(quoteScope, {
                  text: () => item().quote,
                  fontSize: fixed(12.48),
                  fontWeight: fixed(400),
                  lineHeight: fixed(12.48 * 1.45),
                  color: () => color4f(palette().muted),
                  maxLines: fixed(2),
                  maxWidth: quoteTextMaxWidth,
                  ellipsis: fixed(true),
                  style: fixed({
                    flexGrow: 1,
                    flexShrink: 1,
                    minSize: { width: t.Dimension.length(0) },
                  }),
                }),
              ),
          }),
          Show({
            when: () => !item().system && item().controls.length > 0,
            children: (controlsScope) =>
              Row(
                controlsScope,
                {
                  align: 'center',
                  wrap: true,
                  gap: () => (isTouchControls() ? 8 : 12),
                  style: fixed({
                    margin: { top: t.LengthPercentageAuto.length(2.4) },
                  }),
                  visual: fixed({ hit: HitMode.PassThroughSelf }),
                },
                For({
                  each: () => item().controls,
                  key: (ctrl) => ctrl.controlIndex,
                  children: (ctrlScope, ctrl) =>
                    Button(ctrlScope, {
                      variant: 'ghost',
                      icon: () => ctrl().icon,
                      label: () => ctrl().label,
                      iconSize: fixed(13.6),
                      fontSize: fixed(TYPOGRAPHY.micro),
                      fontWeight: fixed(500),
                      minHitHeight: 0,
                      color: () => resolveLikeColor(ctrl(), palette()),
                      disabled: props.store.pending,
                      palette,
                      interactions: props.interactions,
                      reduced: props.reduced,
                      pressInScroll: true,
                      style: computed<TaffyStyle>(() => {
                        const touch = isTouchControls();
                        const padX = touch ? 8.8 : 5.6;
                        const minH = touch ? HIT_TARGET_MIN : 28;
                        return {
                          minSize: { height: t.Dimension.length(minH) },
                          padding: {
                            left: t.LengthPercentage.length(padX),
                            right: t.LengthPercentage.length(padX),
                          },
                          gap: { width: t.LengthPercentage.length(4.8) },
                        };
                      }),
                      onClick: () => props.store.triggerControl(item().index, ctrl().controlIndex),
                    }),
                }),
              ),
          }),
        ),
        Show({
          when: showThumb,
          children: (thumbScope) => {
            const coverInteractive = useInteractive(thumbScope, props.interactions, {
              onClick: () => {
                const cur = item();
                if (cur.canOpenCover) {
                  props.store.openCover(cur.index);
                }
              },
              trackPress: true,
              trackHover: false,
              pressInScroll: true,
              a11y: () => {
                const cur = item();
                if (cur.system || !cur.canOpenCover) return null;
                return {
                  role: A11yRole.Button,
                  label: `${cur.title || '消息'} 封面`,
                };
              },
            });

            const thumbShape: NodeShape = {
              kind: 'RRect',
              rect: {
                x: 0,
                y: 0,
                width: MESSAGES_THUMB_WIDTH,
                height: MESSAGES_THUMB_HEIGHT,
              },
              radius: MESSAGES_THUMB_RADIUS,
            };

            return LimNode(
              {
                style: fixed({
                  flexShrink: 0,
                  size: {
                    width: t.Dimension.length(MESSAGES_THUMB_WIDTH),
                    height: t.Dimension.length(MESSAGES_THUMB_HEIGHT),
                  },
                  margin: {
                    top: t.LengthPercentageAuto.length(24),
                  },
                }),
                visual: (): VisualSpec => {
                  const clickable = item().canOpenCover;
                  const spec: VisualSpec = {
                    shape: thumbShape,
                    hit: clickable ? HitMode.Auto : HitMode.IgnoreSubtree,
                    overlay: [
                      {
                        op: 'shape',
                        geometry: {
                          kind: 'RRect',
                          rect: {
                            x: 0.5,
                            y: 0.5,
                            width: MESSAGES_THUMB_WIDTH - 1,
                            height: MESSAGES_THUMB_HEIGHT - 1,
                          },
                          radius: MESSAGES_THUMB_RADIUS - 0.5,
                        },
                        paint: {
                          style: 'Stroke',
                          strokeWidth: 1,
                          color: color4f(palette().line),
                          antiAlias: true,
                        },
                      },
                    ],
                  };
                  if (clickable && coverInteractive.pressed()) {
                    spec.layer = { opacity: 0.78 };
                  }
                  return spec;
                },
                attach: coverInteractive.attach,
              },
              Image(thumbScope, {
                assetKey: () => item().thumbAsset,
                role: fixed('thumbnail'),
                width: fixed(MESSAGES_THUMB_WIDTH),
                height: fixed(MESSAGES_THUMB_HEIGHT),
                radius: fixed(MESSAGES_THUMB_RADIUS),
                fit: fixed('cover'),
                backdrop: () => color4f(palette().soft),
              }),
            );
          },
        }),
      ),
    );
  };

  const renderSkeletonState = (skelScope: Scope): LimChild => {
    const skeletonLinesWidth = computed(() =>
      Math.max(20, contentWidth() - (props.store.isSystemTab() ? 0 : avatarSize() + avatarGap())),
    );

    return Column(
      skelScope,
      {
        width: props.width,
        height: listViewportHeight,
        padding: computed(() => ({
          top: LIST_TOP_SPACING,
          left: leftPad(),
          right: rightPad(),
          bottom: bottomPad(),
        })),
        visual: fixed({ hit: HitMode.PassThroughSelf }),
      },
      Show({
        when: props.store.unsupportedNotice,
        children: renderUnsupportedNotice,
      }),
      ...SKELETON_ROWS.map((rowIdx) =>
        Column(
          skelScope,
          {
            width: '100%',
            shrink: 0,
            visual: fixed({ hit: HitMode.IgnoreSubtree }),
          },
          rowIdx > 0 ? buildDividerNode(palette) : null,
          Row(
            skelScope,
            {
              width: '100%',
              align: 'start',
              gap: avatarGap,
              padding: computed(() => ({
                top: rowPadY(),
                bottom: rowPadY(),
              })),
              shrink: 0,
              visual: fixed({ hit: HitMode.IgnoreSubtree }),
            },
            Show({
              when: () => !props.store.isSystemTab(),
              children: (avatarSkelScope) =>
                Skeleton(avatarSkelScope, {
                  width: avatarSize,
                  height: avatarSize,
                  radius: () => avatarSize() * 0.5,
                  color: () => color4f(palette().soft),
                }),
            }),
            Column(
              skelScope,
              {
                grow: 1,
                shrink: 1,
                minWidth: 0,
                gap: 9,
                visual: fixed({ hit: HitMode.IgnoreSubtree }),
              },
              Skeleton(skelScope, {
                width: () => Math.min(156, skeletonLinesWidth()),
                height: fixed(14),
                radius: fixed(6),
                color: () => color4f(palette().soft),
              }),
              Skeleton(skelScope, {
                width: () => skeletonLinesWidth() * 0.88,
                height: fixed(14),
                radius: fixed(6),
                color: () => color4f(palette().soft),
              }),
              Skeleton(skelScope, {
                width: () => skeletonLinesWidth() * 0.58,
                height: fixed(13),
                radius: fixed(6),
                color: () => color4f(palette().soft),
              }),
            ),
          ),
        ),
      ),
    );
  };

  const renderErrorState = (errorScope: Scope): LimChild =>
    Column(
      errorScope,
      {
        width: props.width,
        height: listViewportHeight,
        padding: computed(() => ({
          top: LIST_TOP_SPACING,
          left: leftPad(),
          right: rightPad(),
          bottom: bottomPad(),
        })),
        visual: fixed({ hit: HitMode.PassThroughSelf }),
      },
      Show({
        when: props.store.unsupportedNotice,
        children: renderUnsupportedNotice,
      }),
      Column(
        errorScope,
        {
          width: '100%',
          grow: 1,
          align: 'center',
          justify: 'center',
          visual: fixed({ hit: HitMode.PassThroughSelf }),
        },
        RetryState(errorScope, {
          failure: initialFailure,
          onRetry: () => props.store.retry('initial'),
          busy: () => props.store.loading() || props.store.pending(),
          width: contentWidth,
          palette,
          interactions: props.interactions,
          reduced: props.reduced,
          pressInScroll: false,
        }),
      ),
    );

  const renderEmptyState = (emptyScope: Scope): LimChild =>
    Column(
      emptyScope,
      {
        width: props.width,
        height: listViewportHeight,
        padding: computed(() => ({
          top: LIST_TOP_SPACING,
          left: leftPad(),
          right: rightPad(),
          bottom: bottomPad(),
        })),
        visual: fixed({ hit: HitMode.PassThroughSelf }),
      },
      Show({
        when: refreshFailure,
        children: renderRefreshBanner,
      }),
      Show({
        when: props.store.unsupportedNotice,
        children: renderUnsupportedNotice,
      }),
      Column(
        emptyScope,
        {
          width: '100%',
          grow: 1,
          align: 'center',
          justify: 'center',
          visual: fixed({ hit: HitMode.PassThroughSelf }),
        },
        EmptyState(emptyScope, {
          icon: fixed('messages'),
          title: props.store.emptyText,
          palette,
          interactions: props.interactions,
          reduced: props.reduced,
        }),
      ),
    );

  const renderItemsState = (itemsScope: Scope): LimChild => {
    let listController: VirtualListController | null = null;

    watch(itemsScope, props.store.activeTab, () => {
      listController?.scrollToOffset(0, false);
    });

    itemsScope.onCleanup(() => {
      listController = null;
    });

    return VirtualList<MessageItemProjection>(itemsScope, {
      items: props.store.items,
      keyOf: (item, idx) => (item.id.length > 0 ? item.id : `msg-${item.index}-${idx}`),
      itemHeight: (item, idx) =>
        estimateMessageRowHeight(item, idx, contentWidth(), props.width(), props.store.coarse()),
      viewportHeight: listViewportHeight,
      primary: true,
      width: props.width,
      overscan: 3,
      padding: computed(() => ({
        top: LIST_TOP_SPACING,
        left: leftPad(),
        right: rightPad(),
        bottom: bottomPad(),
      })),
      onEndReached: () => props.store.loadMore(),
      onController: (ctrl) => {
        listController = ctrl;
        props.onListController?.(ctrl);
      },
      header: (headerScope) =>
        Column(
          headerScope,
          {
            width: '100%',
            shrink: 0,
            visual: fixed({ hit: HitMode.PassThroughSelf }),
          },
          Show({
            when: refreshFailure,
            children: renderRefreshBanner,
          }),
          Show({
            when: props.store.unsupportedNotice,
            children: renderUnsupportedNotice,
          }),
        ),
      footer: (_footerScope) =>
        Show({
          when: appendFailure,
          children: (appendScope) =>
            RetryState(appendScope, {
              failure: appendFailure,
              onRetry: () => props.store.retry('append'),
              busy: () => props.store.appending() || props.store.pending(),
              width: contentWidth,
              palette,
              interactions: props.interactions,
              reduced: props.reduced,
              pressInScroll: true,
              style: fixed({
                margin: { top: t.LengthPercentageAuto.length(12) },
              }),
            }),
          fallback: () =>
            Show({
              when: () => props.store.footerText().length > 0,
              children: (textScope) =>
                Row(
                  textScope,
                  {
                    width: '100%',
                    height: FOOTER_HEIGHT,
                    align: 'center',
                    justify: 'center',
                    padding: { top: 16, bottom: 12 },
                    shrink: 0,
                    visual: fixed({ hit: HitMode.IgnoreSubtree }),
                  },
                  Text(textScope, {
                    text: props.store.footerText,
                    fontSize: fixed(TYPOGRAPHY.micro),
                    fontWeight: fixed(400),
                    color: () => color4f(palette().muted),
                    align: fixed('center'),
                    maxLines: fixed(1),
                  }),
                ),
            }),
        }),
      renderItem: renderMessageRow,
    });
  };

  const guestGate = (guestScope: Scope): LimChild =>
    Column(
      guestScope,
      {
        width: '100%',
        grow: 1,
        align: 'center',
        justify: 'center',
        padding: computed(() => ({
          top: layoutMetrics().frameY,
          bottom: layoutMetrics().frameBottom,
          left: leftPad(),
          right: rightPad(),
        })),
        visual: fixed({ hit: HitMode.PassThroughSelf }),
      },
      EmptyState(guestScope, {
        icon: fixed('messages'),
        title: () => (props.width() <= MESSAGES_MOBILE_BREAKPOINT ? '' : MESSAGES_GUEST_TITLE),
        description: fixed(MESSAGES_GUEST_DESCRIPTION),
        actionLabel: fixed(MESSAGES_GUEST_ACTION),
        onAction: () => props.store.openLogin(),
        palette,
        interactions: props.interactions,
        reduced: props.reduced,
        style: fixed({
          maxSize: { width: t.Dimension.length(MESSAGES_MAX_WIDTH) },
        }),
      }),
    );

  const authenticatedBody = (authScope: Scope): LimChild => {
    const contentFadeSlot = createTabContentFade(authScope, props.store.activeTab, props.reduced);

    return Column(
      authScope,
      {
        width: '100%',
        grow: 1,
        visual: fixed({ hit: HitMode.PassThroughSelf }),
      },
      Column(
        authScope,
        {
          width: props.width,
          shrink: 0,
          padding: computed(() => ({
            top: layoutMetrics().frameY,
            left: leftPad(),
            right: rightPad(),
          })),
          visual: () => ({
            hit: HitMode.PassThroughSelf,
            underlay: [
              {
                op: 'shape',
                paint: { color: color4f(palette().bg) },
              },
            ],
          }),
        },
        Tabs(authScope, {
          items: props.store.tabs,
          activeId: props.store.activeTab,
          onSelect: (id) => props.store.selectTab(id),
          variant: 'underline',
          height: MESSAGES_TABS_HEIGHT,
          width: contentWidth,
          itemWidth: () => (props.width() <= MESSAGES_MOBILE_BREAKPOINT ? contentWidth() / 4 : 92),
          palette,
          interactions: props.interactions,
          reduced: props.reduced,
        }),
      ),
      Column(
        authScope,
        {
          width: props.width,
          height: listViewportHeight,
          shrink: 0,
          visual: () => ({
            hit: HitMode.PassThroughSelf,
            ...(contentFadeSlot.active() ? { layer: { opacity: contentFadeSlot.handle } } : {}),
          }),
        },
        Show({
          when: props.store.mode,
          keyed: true,
          children: (modeScope, modeAccessor) => {
            const current = untrack(modeAccessor);
            if (current === 'skeleton') return renderSkeletonState(modeScope);
            if (current === 'error') return renderErrorState(modeScope);
            if (current === 'empty') return renderEmptyState(modeScope);
            return renderItemsState(modeScope);
          },
        }),
      ),
    );
  };

  return Column(
    scope,
    {
      width: props.width,
      height: props.viewportHeight,
      style: fixed({
        position: t.Position.Absolute,
        inset: {
          left: t.LengthPercentageAuto.length(0),
          top: t.LengthPercentageAuto.length(0),
        },
      }),
      visual: fixed({ hit: HitMode.PassThroughSelf }),
    },
    Show({
      when: props.store.authenticated,
      fallback: guestGate,
      children: authenticatedBody,
    }),
  );
}

function normalizeFallbackCounts(
  raw:
    | Readonly<{
        readonly reply?: number;
        readonly at?: number;
        readonly like?: number;
        readonly system?: number;
      }>
    | null
    | undefined,
): MessageUnreadCounts {
  if (raw === null || raw === undefined) return EMPTY_UNREAD_COUNTS;
  return {
    reply: raw.reply ?? 0,
    at: raw.at ?? 0,
    like: raw.like ?? 0,
    system: raw.system ?? 0,
  };
}

function toMessagesStoreInput(address: MessagesPageAddress): MessagesProjection {
  const projected = address.snapshot?.messagesData;
  if (projected !== null && projected !== undefined) {
    return projected;
  }
  const snap = address.snapshot;
  const active = channel(address.params?.tab);
  return {
    authenticated: snap?.authenticated === true,
    tab: active.id,
    counts: normalizeFallbackCounts(address.inbox?.counts),
    unsupportedNotice: address.inbox?.unsupported === true,
    loading: snap?.pending ?? address.loading,
    pending: false,
    appending: false,
    hasMore: snap?.next === true,
    coarse: address.coarse === true,
    items: [],
  };
}

function readMessagesFrame(address: MessagesPageAddress): M2PageFrame {
  const f = address.snapshot?.frame;
  if (f !== undefined) {
    return {
      x: f.x,
      y: f.y,
      width: f.width,
      height: f.height,
      top: f.top,
      bottom: f.bottom,
    };
  }
  const margin = edgeMargin(address.w);
  const rail = address.w > NARROW_BREAKPOINT ? 60 + margin : 0;
  const left = margin + rail + (address.safeLeft ?? 0);
  const right = margin + (address.safeRight ?? 0);
  const available = Math.max(1, address.w - left - right);
  const limit = address.w < WIDE_BREAKPOINT ? 780 : 828;
  const width = Math.min(available, limit);
  const x = left + (available - width) * 0.5;
  const y = address.top + margin;
  return {
    x,
    y,
    width,
    height: Math.max(1, address.h - y),
    top: address.top,
    bottom: address.bottom + address.mini,
  };
}

export function mountMessagesPage(scope: Scope, ctx: MessagesPageContext): MountedMessagesPage {
  const initial = untrack(ctx.address);
  const store = createMessagesStore(
    emitUiIntent,
    toMessagesStoreInput(initial),
    normalizeLoadFailure(initial.loadFailure),
  );
  const node = MessagesView(scope, {
    width: () => ctx.address().w,
    height: () => ctx.address().h,
    viewportHeight: () => ctx.address().viewportHeight,
    frame: () => readMessagesFrame(ctx.address()),
    dark: ctx.dark,
    reduced: ctx.reduced,
    store,
    interactions: ctx.interactions,
  });
  return {
    node,
    sync(address: MessagesPageAddress) {
      store.sync(toMessagesStoreInput(address), normalizeLoadFailure(address.loadFailure));
    },
  };
}
