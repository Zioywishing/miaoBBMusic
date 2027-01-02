/**
 * Live room anchor header & real-time chat panel (`LiveChatPanel`).
 *
 * Anchor header (avatar, title, online/area, author space link, follow/unfollow with
 * `TsOverlayStore.openConfirm`), `VirtualList` real-time chat stream (danmaku + SuperChat
 * cards with price badge & colored bottom border, smart auto-scroll + floating unread pill),
 * and bottom danmaku composer (guest login prompt vs `<TextInput>` with 40-char counter).
 */

import {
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
import {
  Avatar,
  Badge,
  Button,
  Column,
  Divider,
  Row,
  Text,
  TextInput,
  VirtualList,
  type TextInputInstance,
  type VirtualListController,
} from '../../components';
import type {
  LiveChatConnectionStatus,
  LiveChatMessageItem,
  LiveRoomDetailProjection,
} from '../../contracts/live';
import { UI_INTENT_LIMITS, countUnicodeChars } from '../../native/uiIntents';
import type { LiveStore } from '../../stores/live';
import type { TsOverlayStore } from '../../stores/overlay';
import { HIT_TARGET_MIN, RADIUS, TYPOGRAPHY, color4f, type ThemePalette } from '../../theme/tokens';
import { formatLiveOnline } from './liveRoomCard';

export interface LiveChatPanelProps {
  readonly room: Accessor<LiveRoomDetailProjection>;
  readonly width: Accessor<number>;
  readonly height: Accessor<number>;
  readonly safeBottom: Accessor<number>;
  readonly primaryScroll?: boolean | undefined;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly reduced: Accessor<boolean>;
  readonly store: LiveStore;
  readonly overlay: TsOverlayStore;
  readonly onListController?: ((ctrl: VirtualListController) => void) | undefined;
  readonly onInputController?: ((ctrl: TextInputInstance) => void) | undefined;
}

export const CHAT_BOTTOM_THRESHOLD = 40;
const ANCHOR_HEADER_HEIGHT = 76;
const DESC_COLLAPSED_HEIGHT = 46;
const DESC_EXPANDED_HEIGHT = 96;
const STATUS_BAR_HEIGHT = 40;
const INPUT_BAR_BASE_HEIGHT = 78;
const LIST_VERTICAL_PADDING = 20;
const HEX_COLOR_RE = /^#[0-9a-f]{6}$/i;

export function chatAuthor(msg: Pick<LiveChatMessageItem, 'uname' | 'isSelf'>): string {
  return msg.uname || (msg.isSelf ? '我' : '观众');
}

export function resolveSuperChatAccent(msg: Pick<LiveChatMessageItem, 'color' | 'price'>): string {
  const raw = msg.color.trim();
  if (HEX_COLOR_RE.test(raw) && raw.toLowerCase() !== '#ffffff') return raw;
  if (msg.price >= 1000) return '#e53935';
  if (msg.price >= 500) return '#f57c00';
  if (msg.price >= 100) return '#d99216';
  return '#2a9df4';
}

export function estimateChatMessageHeight(msg: LiveChatMessageItem, _contentWidth: number): number {
  return msg.kind === 'superchat' ? 76 : 48;
}

function formatChatStatusMeta(
  isLive: boolean,
  status: LiveChatConnectionStatus,
  palette: ThemePalette,
): { readonly label: string; readonly dotColor: string } {
  if (!isLive) return { label: '未开播', dotColor: palette.tertiary };
  switch (status) {
    case 'connected':
      return { label: '已连接', dotColor: '#38b27a' };
    case 'connecting':
      return { label: '连接中…', dotColor: palette.muted };
    case 'disconnected':
      return { label: '已断开', dotColor: palette.tertiary };
    case 'error':
      return { label: '连接异常', dotColor: palette.danger };
    default:
      return { label: '等待连接', dotColor: palette.tertiary };
  }
}

function renderSuperChatCard(
  scope: Scope,
  msg: Accessor<LiveChatMessageItem>,
  itemWidth: Accessor<number>,
  palette: Accessor<ThemePalette>,
): LimChild {
  const t = taffy();
  const accentHex = computed(() => resolveSuperChatAccent(msg()));

  const cardStyle = computed<TaffyStyleFull>(() => {
    const st = t.Style.default();
    st.display = t.Display.Flex;
    st.flexDirection = t.FlexDirection.Column;
    st.flexShrink = 0;
    st.size.width = t.Dimension.length(itemWidth());
    return st;
  });

  const cardVisual = (): VisualSpec => {
    const p = palette();
    const underlay: DrawOp[] = [
      { op: 'shape', paint: { color: color4f(p.soft), antiAlias: true } },
      {
        op: 'shape',
        geometry: { kind: 'SelfRRect', radius: RADIUS.thumb, inset: 0.5 },
        paint: { style: 'Stroke', strokeWidth: 1, color: color4f(p.line), antiAlias: true },
      },
    ];
    return {
      shape: { kind: 'SelfRRect', radius: RADIUS.thumb },
      clip: ClipScope.Children,
      hit: HitMode.IgnoreSubtree,
      underlay,
    };
  };

  return LimNode(
    { style: cardStyle, visual: cardVisual },
    Column(
      scope,
      {
        width: itemWidth,
        gap: 6,
        padding: { top: 10, right: 12, bottom: 10, left: 12 },
        shrink: 0,
      },
      Row(
        scope,
        {
          width: () => Math.max(1, itemWidth() - 24),
          align: 'center',
          justify: 'between',
          gap: 8,
          shrink: 0,
        },
        Text(scope, {
          text: () => chatAuthor(msg()),
          fontSize: fixed(TYPOGRAPHY.caption),
          fontWeight: fixed(600),
          color: () => color4f(palette().ink),
          maxLines: fixed(1),
          ellipsis: fixed(true),
          style: fixed({ flexShrink: 1 }),
        }),
        LimNode(
          {
            style: fixed<TaffyStyle>({
              display: t.Display.Flex,
              flexDirection: t.FlexDirection.Row,
              alignItems: t.AlignItems.Center,
              flexShrink: 0,
              padding: {
                left: t.LengthPercentage.length(8),
                right: t.LengthPercentage.length(8),
                top: t.LengthPercentage.length(2),
                bottom: t.LengthPercentage.length(2),
              },
            }),
            visual: () => ({
              shape: { kind: 'SelfRRect', radius: RADIUS.pill },
              hit: HitMode.IgnoreSubtree,
              underlay: [{ op: 'shape', paint: { color: color4f(accentHex()), antiAlias: true } }],
            }),
          },
          Text(scope, {
            text: () => `¥${msg().price}`,
            fontSize: fixed(TYPOGRAPHY.micro),
            fontWeight: fixed(700),
            color: fixed(color4f('#ffffff')),
            maxLines: fixed(1),
          }),
        ),
      ),
      Text(scope, {
        text: () => msg().text,
        fontSize: fixed(TYPOGRAPHY.caption),
        fontWeight: fixed(400),
        lineHeight: fixed(19),
        color: () => color4f(palette().secondary),
      }),
    ),
    LimNode({
      style: computed<TaffyStyle>(() => ({
        flexShrink: 0,
        size: { width: t.Dimension.length(itemWidth()), height: t.Dimension.length(3) },
      })),
      visual: () => ({
        hit: HitMode.IgnoreSubtree,
        content: [{ op: 'shape', paint: { color: color4f(accentHex()), antiAlias: true } }],
      }),
    }),
  );
}

function renderDanmakuRow(
  scope: Scope,
  msg: Accessor<LiveChatMessageItem>,
  itemWidth: Accessor<number>,
  palette: Accessor<ThemePalette>,
): LimChild {
  return Column(
    scope,
    {
      width: itemWidth,
      gap: 2,
      padding: { top: 4, bottom: 4, left: 4, right: 4 },
      shrink: 0,
      visual: fixed({ hit: HitMode.IgnoreSubtree }),
    },
    Row(
      scope,
      { width: () => Math.max(1, itemWidth() - 8), align: 'center', gap: 6, shrink: 0 },
      Text(scope, {
        text: () => chatAuthor(msg()),
        fontSize: fixed(TYPOGRAPHY.micro),
        fontWeight: fixed(600),
        lineHeight: fixed(17),
        color: () => color4f(msg().isSelf ? palette().danger : palette().muted),
        maxLines: fixed(1),
        ellipsis: fixed(true),
        style: fixed({ flexShrink: 1 }),
      }),
      Show({
        when: () => msg().isSelf,
        children: (s) => Badge(s, { text: fixed('我'), tone: fixed('accent'), palette }),
      }),
    ),
    Text(scope, {
      text: () => msg().text,
      fontSize: fixed(TYPOGRAPHY.label),
      fontWeight: fixed(400),
      lineHeight: fixed(20),
      color: () => color4f(palette().ink),
    }),
  );
}

export function LiveChatPanel(scope: Scope, props: LiveChatPanelProps): LimChild {
  const t = taffy();
  const panelWidth = computed(() => Math.max(1, props.width()));
  const panelHeight = computed(() => Math.max(1, props.height()));
  const listInnerWidth = computed(() => Math.max(1, panelWidth() - 24));
  const hasDescription = computed(() => props.room().description.trim().length > 0);
  const descHeight = computed(() =>
    !hasDescription()
      ? 0
      : props.store.descriptionExpanded()
        ? DESC_EXPANDED_HEIGHT
        : DESC_COLLAPSED_HEIGHT,
  );
  const inputBarHeight = computed(() => INPUT_BAR_BASE_HEIGHT + Math.max(0, props.safeBottom()));
  const listViewportHeight = computed(() =>
    Math.max(
      80,
      panelHeight() -
        ANCHOR_HEADER_HEIGHT -
        descHeight() -
        STATUS_BAR_HEIGHT -
        inputBarHeight() -
        2,
    ),
  );

  const messages = computed(() => props.room().messages);
  const statusMeta = computed(() =>
    formatChatStatusMeta(props.room().isLive, props.room().chatStatus, props.palette()),
  );
  const anchorSubMeta = computed(() => {
    const cur = props.room();
    const area = cur.areaName.trim();
    return area.length > 0
      ? `${formatLiveOnline(cur.online)} · ${area}`
      : formatLiveOnline(cur.online);
  });

  const draftCharCount = computed(() => countUnicodeChars(props.store.chatDraft().trim()));
  const draftOverLimit = computed(() => draftCharCount() > UI_INTENT_LIMITS.liveDanmaku);
  const sendDisabled = computed(() => {
    const cur = props.room();
    return (
      !cur.authenticated || !cur.isLive || cur.sending || draftCharCount() === 0 || draftOverLimit()
    );
  });
  const jumpPillLabel = computed(() => {
    const unread = props.store.unreadCount();
    return unread > 0 ? `回到底部（${unread} 条新消息）` : '回到底部';
  });

  let listCtrl: VirtualListController | null = null;
  let programmaticScrolling = false;
  const measuredHeights = new Map<string, number>();
  watch(scope, listInnerWidth, () => measuredHeights.clear());
  let prevMsgIds: string[] = untrack(messages).map((m) => m.id);
  let prevMsgHeights: number[] = untrack(messages).map(
    (m) => estimateChatMessageHeight(m, untrack(listInnerWidth)) + 6,
  );

  const computeMaxScrollY = (): number => {
    if (listCtrl === null) return 0;
    return Math.max(
      0,
      untrack(listCtrl.window).totalHeight + LIST_VERTICAL_PADDING - untrack(listViewportHeight),
    );
  };

  const scrollListToBottom = (animated: boolean): void => {
    if (listCtrl === null) return;
    programmaticScrolling = true;
    try {
      listCtrl.scrollToOffset(computeMaxScrollY(), animated);
    } finally {
      programmaticScrolling = false;
    }
  };

  const handleScrollOffsetChange = (offsetY: number): void => {
    if (programmaticScrolling) return;
    const maxScroll = computeMaxScrollY();
    props.store.setAutoScroll(maxScroll <= 0 || maxScroll - offsetY <= CHAT_BOTTOM_THRESHOLD);
  };

  watch(
    scope,
    () => {
      const list = messages();
      const firstId = list.length > 0 ? (list[0]?.id ?? '') : '';
      const lastId = list.length > 0 ? (list[list.length - 1]?.id ?? '') : '';
      return `${list.length}:${firstId}:${lastId}`;
    },
    () => {
      const list = untrack(messages);
      const nextIds = list.map((m) => m.id);
      const innerW = untrack(listInnerWidth);
      const nextHeights = list.map((m) => estimateChatMessageHeight(m, innerW) + 6);

      if (untrack(props.store.autoScroll)) {
        scrollListToBottom(false);
      } else if (listCtrl !== null && prevMsgIds.length > 0 && nextIds.length > 0) {
        // B19: when head items are trimmed at the 200-message ring cap while reading history,
        // shift scroll offset upward by the exact evicted head height so the reading anchor stays pinned.
        const newHeadId = nextIds[0]!;
        if (newHeadId.length > 0 && newHeadId !== prevMsgIds[0]) {
          const evictedCount = prevMsgIds.indexOf(newHeadId);
          if (evictedCount > 0) {
            let evictedHeight = 0;
            for (let i = 0; i < evictedCount; i++) {
              evictedHeight += measuredHeights.get(prevMsgIds[i]!) ?? prevMsgHeights[i] ?? 0;
            }
            if (evictedHeight > 0) {
              const curY = untrack(listCtrl.offsetY);
              const nextY = Math.max(0, curY - evictedHeight);
              programmaticScrolling = true;
              try {
                listCtrl.scrollToOffset(nextY, false);
              } finally {
                programmaticScrolling = false;
              }
            }
          }
        }
      }

      const kept = new Set(nextIds);
      for (const id of measuredHeights.keys()) if (!kept.has(id)) measuredHeights.delete(id);
      prevMsgIds = nextIds;
      prevMsgHeights = nextHeights;
    },
  );

  let lastJumpToken = untrack(props.store.jumpToBottomToken);
  watch(scope, props.store.jumpToBottomToken, (token) => {
    if (token > lastJumpToken) scrollListToBottom(!untrack(props.reduced));
    lastJumpToken = token;
  });

  const authorInteractive = useInteractive(scope, props.interactions, {
    onClick: () => {
      const uid = untrack(props.room).uid;
      if (uid.trim().length > 0) props.store.openAuthor(uid);
    },
    trackPress: true,
    trackHover: true,
    a11y: () => ({
      role: A11yRole.Button,
      label: `前往主播 ${props.room().uname || '未知'} 的空间`,
    }),
  });

  const handleFollowClick = (): void => {
    const cur = untrack(props.room);
    if (!cur.authenticated) {
      props.store.goLogin();
      return;
    }
    if (cur.uid.trim().length === 0 || cur.followPending) return;
    if (!cur.isFollowed) {
      props.store.followAnchor(cur.uid, true);
      return;
    }
    props.overlay.openConfirm({
      title: '取消关注',
      message: `确定取消关注「${cur.uname || '该主播'}」吗？`,
      confirmLabel: '取消关注',
      cancelLabel: '保留关注',
      danger: true,
      onConfirm: () => props.store.followAnchor(cur.uid, false),
    });
  };

  const handleSend = (): void => {
    props.store.sendDanmaku();
  };

  return Column(
    scope,
    {
      width: panelWidth,
      height: panelHeight,
      shrink: 0,
      visual: () => ({
        hit: HitMode.PassThroughSelf,
        underlay: [
          { op: 'shape', paint: { color: color4f(props.palette().surface), antiAlias: true } },
        ],
      }),
    },
    Row(
      scope,
      {
        width: panelWidth,
        height: ANCHOR_HEADER_HEIGHT,
        align: 'center',
        justify: 'between',
        gap: 10,
        padding: { left: 12, right: 12, top: 10, bottom: 10 },
        shrink: 0,
      },
      LimNode(
        {
          style: fixed<TaffyStyle>({
            display: t.Display.Flex,
            flexDirection: t.FlexDirection.Row,
            alignItems: t.AlignItems.Center,
            flexGrow: 1,
            flexShrink: 1,
            minSize: {
              width: t.Dimension.length(HIT_TARGET_MIN),
              height: t.Dimension.length(HIT_TARGET_MIN),
            },
            gap: { width: t.LengthPercentage.length(10) },
          }),
          visual: () => ({
            hit: HitMode.Auto,
            ...(authorInteractive.pressed() ? { layer: { opacity: 0.74 } } : {}),
          }),
          attach: authorInteractive.attach,
        },
        Avatar(scope, {
          size: fixed(40),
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
            gap: 2,
            visual: fixed({ hit: HitMode.IgnoreSubtree }),
          },
          Text(scope, {
            text: () => props.room().title || props.room().uname || '直播间',
            fontSize: fixed(TYPOGRAPHY.label),
            fontWeight: fixed(600),
            color: () => color4f(props.palette().ink),
            maxLines: fixed(1),
            ellipsis: fixed(true),
          }),
          Text(scope, {
            text: () => `${props.room().uname || '未知主播'} · ${anchorSubMeta()}`,
            fontSize: fixed(TYPOGRAPHY.micro),
            color: () => color4f(props.palette().muted),
            maxLines: fixed(1),
            ellipsis: fixed(true),
          }),
        ),
      ),
      Button(scope, {
        variant: 'secondary',
        icon: () => (props.room().isFollowed ? 'user-check' : 'user-plus'),
        label: () => (props.room().isFollowed ? '已关注' : '关注'),
        minHitHeight: HIT_TARGET_MIN,
        fontSize: fixed(TYPOGRAPHY.caption),
        disabled: () => props.room().followPending,
        palette: props.palette,
        interactions: props.interactions,
        reduced: props.reduced,
        onClick: handleFollowClick,
      }),
    ),
    Show({
      when: hasDescription,
      children: (descScope) =>
        Row(
          descScope,
          {
            width: panelWidth,
            height: descHeight,
            align: 'center',
            justify: 'between',
            gap: 8,
            padding: { left: 12, right: 8 },
            shrink: 0,
          },
          Text(descScope, {
            text: () => props.room().description,
            fontSize: fixed(TYPOGRAPHY.micro),
            color: () => color4f(props.palette().muted),
            maxLines: () => (props.store.descriptionExpanded() ? 4 : 1),
            ellipsis: fixed(true),
            style: fixed({ flexGrow: 1, flexShrink: 1 }),
          }),
          Button(descScope, {
            variant: 'ghost',
            label: () => (props.store.descriptionExpanded() ? '收起' : '简介'),
            trailingIcon: () => (props.store.descriptionExpanded() ? 'up' : 'down'),
            minHitHeight: HIT_TARGET_MIN,
            fontSize: fixed(TYPOGRAPHY.micro),
            palette: props.palette,
            interactions: props.interactions,
            reduced: props.reduced,
            onClick: () => props.store.toggleDescriptionExpanded(),
          }),
        ),
    }),
    Divider(scope, { palette: props.palette }),
    Row(
      scope,
      {
        width: panelWidth,
        height: STATUS_BAR_HEIGHT,
        align: 'center',
        justify: 'between',
        padding: { left: 12, right: 12 },
        shrink: 0,
      },
      Text(scope, {
        text: fixed('实时聊天'),
        fontSize: fixed(TYPOGRAPHY.label),
        fontWeight: fixed(600),
        color: () => color4f(props.palette().ink),
        maxLines: fixed(1),
      }),
      Row(
        scope,
        {
          align: 'center',
          gap: 6,
          padding: { left: 10, right: 10, top: 4, bottom: 4 },
          visual: () => ({
            shape: { kind: 'SelfRRect', radius: RADIUS.pill },
            hit: HitMode.IgnoreSubtree,
            underlay: [
              { op: 'shape', paint: { color: color4f(props.palette().soft), antiAlias: true } },
            ],
          }),
        },
        LimNode({
          style: fixed<TaffyStyle>({
            flexShrink: 0,
            size: { width: t.Dimension.length(6), height: t.Dimension.length(6) },
          }),
          visual: () => ({
            shape: { kind: 'SelfRRect', radius: 3 },
            hit: HitMode.IgnoreSubtree,
            content: [
              { op: 'shape', paint: { color: color4f(statusMeta().dotColor), antiAlias: true } },
            ],
          }),
        }),
        Text(scope, {
          text: () => statusMeta().label,
          fontSize: fixed(TYPOGRAPHY.micro),
          color: () => color4f(props.palette().muted),
          maxLines: fixed(1),
        }),
      ),
    ),
    LimNode(
      {
        style: computed<TaffyStyle>(() => ({
          display: t.Display.Flex,
          position: t.Position.Relative,
          flexDirection: t.FlexDirection.Column,
          flexShrink: 0,
          size: {
            width: t.Dimension.length(panelWidth()),
            height: t.Dimension.length(listViewportHeight()),
          },
        })),
        visual: fixed({ hit: HitMode.PassThroughSelf }),
      },
      VirtualList<LiveChatMessageItem>(scope, {
        items: messages,
        keyOf: (item, idx) => (item.id.length > 0 ? item.id : `chat:${idx}`),
        itemHeightOf: (item) => estimateChatMessageHeight(item, listInnerWidth()),
        onItemMeasured: (item, height) => measuredHeights.set(item.id, height + 6),
        width: panelWidth,
        viewportHeight: listViewportHeight,
        ...(props.primaryScroll !== undefined ? { primary: props.primaryScroll } : {}),
        gap: 6,
        padding: { top: 8, bottom: 12, left: 12, right: 12 },
        onScrollOffsetChange: handleScrollOffsetChange,
        onController: (ctrl) => {
          listCtrl = ctrl;
          watch(
            scope,
            () => ctrl.window().totalHeight,
            () => {
              if (untrack(props.store.autoScroll)) scrollListToBottom(false);
            },
          );
          props.onListController?.(ctrl);
          if (untrack(props.store.autoScroll) && untrack(messages).length > 0)
            scrollListToBottom(false);
        },
        renderItem: (itemScope, msg) =>
          Show({
            when: () => msg().kind === 'superchat',
            children: (scScope) => renderSuperChatCard(scScope, msg, listInnerWidth, props.palette),
            fallback: (dmScope) => renderDanmakuRow(dmScope, msg, listInnerWidth, props.palette),
          }),
        footer: (_footerScope) =>
          Show({
            when: () => messages().length === 0,
            children: (emptyScope) =>
              Row(
                emptyScope,
                {
                  width: listInnerWidth,
                  align: 'center',
                  justify: 'center',
                  padding: { top: 48, bottom: 48 },
                  shrink: 0,
                },
                Text(emptyScope, {
                  text: () =>
                    props.room().isLive ? '等待新的弹幕消息…' : '开播后实时弹幕将在此显示',
                  fontSize: fixed(TYPOGRAPHY.caption),
                  color: () => color4f(props.palette().muted),
                  align: fixed('center'),
                  maxLines: fixed(2),
                }),
              ),
          }),
      }),
      Show({
        when: () => !props.store.autoScroll(),
        children: (pillScope) =>
          LimNode(
            {
              style: fixed<TaffyStyle>({
                display: t.Display.Flex,
                position: t.Position.Absolute,
                flexDirection: t.FlexDirection.Row,
                justifyContent: t.JustifyContent.Center,
                inset: {
                  left: t.LengthPercentageAuto.length(0),
                  right: t.LengthPercentageAuto.length(0),
                  bottom: t.LengthPercentageAuto.length(12),
                },
              }),
              visual: fixed({ hit: HitMode.PassThroughSelf }),
            },
            Button(pillScope, {
              variant: 'primary',
              icon: fixed('down'),
              label: jumpPillLabel,
              minHitHeight: HIT_TARGET_MIN,
              fontSize: fixed(TYPOGRAPHY.micro),
              radius: RADIUS.pill,
              palette: props.palette,
              interactions: props.interactions,
              reduced: props.reduced,
              onClick: () => props.store.jumpToBottom(),
            }),
          ),
      }),
    ),
    Divider(scope, { palette: props.palette }),
    Column(
      scope,
      {
        width: panelWidth,
        height: inputBarHeight,
        justify: 'center',
        gap: 4,
        padding: computed(() => ({
          top: 8,
          left: 12,
          right: 12,
          bottom: 8 + Math.max(0, props.safeBottom()),
        })),
        shrink: 0,
      },
      Show({
        when: () => props.room().authenticated,
        fallback: (guestScope) =>
          Row(
            guestScope,
            { width: listInnerWidth, align: 'center', justify: 'between', gap: 10, shrink: 0 },
            Text(guestScope, {
              text: fixed('登录后参与直播聊天'),
              fontSize: fixed(TYPOGRAPHY.caption),
              color: () => color4f(props.palette().muted),
              maxLines: fixed(1),
              ellipsis: fixed(true),
              style: fixed({ flexShrink: 1 }),
            }),
            Button(guestScope, {
              variant: 'primary',
              label: fixed('去登录'),
              minHitHeight: HIT_TARGET_MIN,
              fontSize: fixed(TYPOGRAPHY.caption),
              palette: props.palette,
              interactions: props.interactions,
              reduced: props.reduced,
              onClick: () => props.store.goLogin(),
            }),
          ),
        children: (authScope) =>
          Column(
            authScope,
            { width: listInnerWidth, gap: 4, shrink: 0 },
            Row(
              authScope,
              { width: listInnerWidth, align: 'center', gap: 8, shrink: 0 },
              TextInput(authScope, {
                value: props.store.chatDraft,
                onChange: (val) => props.store.setChatDraft(val),
                onSubmit: handleSend,
                placeholder: () =>
                  props.room().isLive ? '发一条弹幕…' : '主播未开播，开播后可发送弹幕',
                disabled: () => !props.room().isLive || props.room().sending,
                maxUtf16Len: UI_INTENT_LIMITS.liveDanmaku * 2,
                imeAction: 'done',
                height: HIT_TARGET_MIN,
                radius: RADIUS.pill,
                palette: props.palette,
                interactions: props.interactions,
                reduced: props.reduced,
                a11yLabel: fixed('发送直播弹幕'),
                style: fixed({
                  flexGrow: 1,
                  flexShrink: 1,
                  minSize: { width: t.Dimension.length(0) },
                }),
                ...(props.onInputController !== undefined
                  ? { onController: props.onInputController }
                  : {}),
              }),
              Button(authScope, {
                variant: 'primary',
                icon: fixed('send'),
                label: () => (props.room().sending ? '发送中' : '发送'),
                minHitHeight: HIT_TARGET_MIN,
                fontSize: fixed(TYPOGRAPHY.caption),
                disabled: sendDisabled,
                palette: props.palette,
                interactions: props.interactions,
                reduced: props.reduced,
                onClick: handleSend,
              }),
            ),
            Row(
              authScope,
              { width: listInnerWidth, align: 'center', justify: 'between', shrink: 0 },
              Text(authScope, {
                text: () => props.store.chatDraftError() ?? '',
                fontSize: fixed(11),
                color: () => color4f(props.palette().danger),
                maxLines: fixed(1),
                ellipsis: fixed(true),
                style: fixed({ flexShrink: 1 }),
              }),
              Text(authScope, {
                text: () => `${draftCharCount()}/${UI_INTENT_LIMITS.liveDanmaku}`,
                fontSize: fixed(11),
                color: () =>
                  color4f(draftOverLimit() ? props.palette().danger : props.palette().muted),
                maxLines: fixed(1),
              }),
            ),
          ),
      }),
    ),
  );
}
