/**
 * Video detail metadata header (`WatchInfoHeader`):
 * title disclosure, stats, UP/PGC follow bar, staff strip, triple/like/coin/
 * favorite/watch-later/more actions, resume banner, collapsible description +
 * tag chips, AI summary outline jump, and inline download.
 */

import { HitMode, taffy, type NodeHandle, type TaffyStyle, type VisualSpec } from '@lim/ui-core';
import {
  For,
  LimNode,
  Show,
  computed,
  fixed,
  untrack,
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import { A11yRole, useInteractive, type InteractionRegistry } from '@lim/signals-widgets';
import {
  Avatar,
  Badge,
  Button,
  Chip,
  Column,
  Divider,
  Icon,
  IconActionButton,
  PillButton,
  Row,
  ScrollView,
  Skeleton,
  Switch,
  Text,
  type MenuItemSpec,
} from '../../components';
import type { WatchDetailInfo, WatchStaffItem, WatchTagItem } from '../../contracts/watch';
import { measureAnchorBox } from '../../native/measureAnchor';
import type { AnchorBoxTuple } from '../../native/uiIntents';
import type { TsOverlayStore } from '../../stores/overlay';
import { INLINE_DOWNLOAD_QUALITIES, type WatchStore } from '../../stores/watch';
import {
  HIT_TARGET_MIN,
  RADIUS,
  SPACING,
  TYPOGRAPHY,
  color4f,
  type ThemePalette,
} from '../../theme/tokens';
import { formatCount, formatDurationMs, formatPlayCount } from '../../utils/format';

export interface WatchInfoHeaderProps {
  readonly store: WatchStore;
  readonly overlay: TsOverlayStore;
  readonly width: Accessor<number>;
  readonly paddingX: Accessor<number>;
  readonly coarse?: Accessor<boolean> | undefined;
  readonly palette: Accessor<ThemePalette>;
  readonly reduced: Accessor<boolean>;
  readonly interactions: InteractionRegistry;
}

/** Exact `6d8dfca:src/watch.rs:1578` full `YYYY-MM-DD` publish date. */
export function formatFullPublishDate(timestampMsOrSec: number | null | undefined): string {
  if (
    timestampMsOrSec === null ||
    timestampMsOrSec === undefined ||
    !Number.isFinite(timestampMsOrSec) ||
    timestampMsOrSec <= 0
  ) {
    return '';
  }
  const ms = timestampMsOrSec < 1_000_000_000_000 ? timestampMsOrSec * 1000 : timestampMsOrSec;
  const date = new Date(ms);
  const year = date.getFullYear();
  if (!Number.isFinite(year)) return '';
  const mm = String(date.getMonth() + 1).padStart(2, '0');
  const dd = String(date.getDate()).padStart(2, '0');
  return `${String(year).padStart(4, '0')}-${mm}-${dd}`;
}

const PGC_SEASON_LABELS: Readonly<Record<number, string>> = {
  1: '番剧',
  2: '电影',
  3: '纪录片',
  4: '国创',
  5: '电视剧',
  7: '综艺',
};
const PGC_STATUS_LABELS: Readonly<Record<number, string>> = { 1: '想看', 2: '在看', 3: '看过' };
const pgcFollowVerb = (type: number): string => (type === 1 || type === 4 ? '追番' : '追剧');

function cardVisual(palette: Accessor<ThemePalette>, radius = RADIUS.thumb): () => VisualSpec {
  return () => {
    const p = palette();
    return {
      shape: { kind: 'SelfRRect', radius },
      hit: HitMode.PassThroughSelf,
      underlay: [
        { op: 'shape', paint: { color: color4f(p.surface), antiAlias: true } },
        {
          op: 'shape',
          geometry: { kind: 'SelfRRect', radius, inset: 0.5 },
          paint: { style: 'Stroke', strokeWidth: 1, color: color4f(p.line), antiAlias: true },
        },
      ],
    };
  };
}

function cardStyle(padY = 12, padX = 14, gap: number = SPACING.sm): TaffyStyle {
  const t = taffy();
  return {
    display: t.Display.Flex,
    flexDirection: t.FlexDirection.Column,
    gap: { height: t.LengthPercentage.length(gap) },
    padding: {
      top: t.LengthPercentage.length(padY),
      bottom: t.LengthPercentage.length(padY),
      left: t.LengthPercentage.length(padX),
      right: t.LengthPercentage.length(padX),
    },
    size: { width: t.Dimension.percent(1), height: t.Dimension.auto() },
  };
}

function StaffPill(
  scope: Scope,
  props: {
    readonly member: Accessor<WatchStaffItem>;
    readonly palette: Accessor<ThemePalette>;
    readonly reduced: Accessor<boolean>;
    readonly interactions: InteractionRegistry;
    readonly onOpen: (mid: string) => void;
  },
): LimChild {
  const t = taffy();
  const interactive = useInteractive(scope, props.interactions, {
    onClick: () => props.onOpen(props.member().mid),
    trackPress: true,
    trackHover: true,
    pressInScroll: true,
    a11y: () => ({
      role: A11yRole.Button,
      label: `${props.member().name} ${props.member().role}`.trim(),
    }),
  });
  return LimNode(
    {
      style: fixed<TaffyStyle>({
        display: t.Display.Flex,
        flexDirection: t.FlexDirection.Row,
        alignItems: t.AlignItems.Center,
        flexShrink: 0,
        minSize: { height: t.Dimension.length(HIT_TARGET_MIN) },
        gap: { width: t.LengthPercentage.length(8) },
        padding: {
          left: t.LengthPercentage.length(8),
          right: t.LengthPercentage.length(12),
          top: t.LengthPercentage.length(4),
          bottom: t.LengthPercentage.length(4),
        },
      }),
      visual: () => {
        const p = props.palette();
        const bg = !props.reduced() && interactive.hovered() ? p.hover : p.surface;
        return {
          shape: { kind: 'SelfRRect', radius: RADIUS.pill },
          hit: HitMode.Auto,
          underlay: [
            { op: 'shape', paint: { color: color4f(bg), antiAlias: true } },
            {
              op: 'shape',
              geometry: { kind: 'SelfRRect', radius: RADIUS.pill, inset: 0.5 },
              paint: { style: 'Stroke', strokeWidth: 1, color: color4f(p.line), antiAlias: true },
            },
          ],
          ...(interactive.pressed() ? { layer: { opacity: 0.78 } } : {}),
        };
      },
      attach: interactive.attach,
    },
    Avatar(scope, {
      size: fixed(28),
      variant: fixed('creator'),
      assetKey: () => props.member().avatarAsset,
      name: () => props.member().name,
      palette: props.palette,
    }),
    Column(
      scope,
      { gap: 1, visual: fixed({ hit: HitMode.IgnoreSubtree }) },
      Text(scope, {
        text: () => props.member().name,
        fontSize: fixed(TYPOGRAPHY.micro),
        fontWeight: fixed(600),
        maxLines: fixed(1),
        ellipsis: fixed(true),
        maxWidth: fixed(104),
        color: () => color4f(props.palette().ink),
      }),
      Show({
        when: () => (props.member().role.length > 0 ? props.member().role : null),
        children: (rScope, roleText) =>
          Text(rScope, {
            text: roleText,
            fontSize: fixed(11),
            maxLines: fixed(1),
            ellipsis: fixed(true),
            maxWidth: fixed(104),
            color: () => color4f(props.palette().muted),
          }),
      }),
    ),
  );
}

function AiSummaryCard(scope: Scope, props: WatchInfoHeaderProps): LimChild {
  const t = taffy();
  const ai = computed(() => props.store.projection()?.aiSummary ?? null);
  const expanded = props.store.aiSummaryExpanded;
  const toggle = useInteractive(scope, props.interactions, {
    onClick: () => props.store.toggleAiSummaryExpanded(),
    trackPress: true,
    trackHover: true,
    pressInScroll: true,
    a11y: () => ({
      role: A11yRole.Button,
      label: expanded() ? '收起 AI 视频总结' : '展开 AI 视频总结',
    }),
  });

  const renderTimestampRow = (
    rowScope: Scope,
    tsSec: Accessor<number>,
    label: Accessor<string>,
    bold: boolean,
    indent: number,
  ): LimChild =>
    Row(
      rowScope,
      {
        width: '100%',
        align: 'center',
        gap: SPACING.sm,
        ...(indent > 0 ? { padding: { left: indent } } : {}),
      },
      Chip(rowScope, {
        label: () => formatDurationMs(tsSec() * 1000),
        minHitHeight: HIT_TARGET_MIN,
        palette: props.palette,
        interactions: props.interactions,
        reduced: props.reduced,
        onClick: () => props.store.seekChapter(tsSec() * 1000),
      }),
      Text(rowScope, {
        text: label,
        fontSize: fixed(bold ? TYPOGRAPHY.caption : TYPOGRAPHY.micro),
        fontWeight: fixed(bold ? 600 : 400),
        color: () => color4f(bold ? props.palette().ink : props.palette().secondary),
        style: fixed({ flexGrow: 1, flexShrink: 1, minSize: { width: t.Dimension.length(0) } }),
      }),
    );

  return LimNode(
    { style: fixed(cardStyle(4, 14, 0)), visual: cardVisual(props.palette) },
    LimNode(
      {
        style: fixed<TaffyStyle>({
          display: t.Display.Flex,
          flexDirection: t.FlexDirection.Row,
          alignItems: t.AlignItems.Center,
          justifyContent: t.JustifyContent.SpaceBetween,
          minSize: { height: t.Dimension.length(HIT_TARGET_MIN) },
          size: { width: t.Dimension.percent(1), height: t.Dimension.auto() },
        }),
        visual: fixed({ hit: HitMode.Auto }),
        attach: toggle.attach,
      },
      Row(
        scope,
        { align: 'center', gap: SPACING.sm },
        Icon(scope, {
          name: fixed('sparkles'),
          size: fixed(16),
          color: () => color4f(props.palette().ink),
        }),
        Text(scope, {
          text: fixed('AI 视频总结'),
          fontSize: fixed(TYPOGRAPHY.caption),
          fontWeight: fixed(600),
          color: () => color4f(props.palette().ink),
        }),
      ),
      Text(scope, {
        text: () => (expanded() ? '收起' : '展开'),
        fontSize: fixed(TYPOGRAPHY.micro),
        color: () => color4f(props.palette().muted),
      }),
    ),
    Show({
      when: expanded,
      children: (bodyScope) =>
        Column(
          bodyScope,
          { width: '100%', gap: SPACING.sm, padding: { bottom: SPACING.md } },
          Divider(bodyScope, { palette: props.palette }),
          Show({
            when: () => ai()?.loading === true,
            children: (lScope) =>
              Column(
                lScope,
                { width: '100%', gap: 8 },
                Skeleton(lScope, {
                  width: fixed('100%'),
                  height: fixed(12),
                  radius: fixed(6),
                  color: () => color4f(props.palette().soft),
                }),
                Skeleton(lScope, {
                  width: fixed(200),
                  height: fixed(12),
                  radius: fixed(6),
                  color: () => color4f(props.palette().soft),
                }),
              ),
            fallback: () =>
              Show({
                when: () => ai()?.failed === true,
                children: (fScope) =>
                  Row(
                    fScope,
                    { width: '100%', align: 'center', justify: 'between', gap: SPACING.sm },
                    Text(fScope, {
                      text: fixed('AI 视频总结加载失败'),
                      fontSize: fixed(TYPOGRAPHY.caption),
                      color: () => color4f(props.palette().muted),
                    }),
                    Button(fScope, {
                      variant: 'secondary',
                      label: fixed('重试'),
                      minHitHeight: HIT_TARGET_MIN,
                      palette: props.palette,
                      interactions: props.interactions,
                      reduced: props.reduced,
                      onClick: () => props.store.fetchAiSummary(),
                    }),
                  ),
                fallback: () =>
                  Show({
                    when: () => ai()?.unsupported === true,
                    children: (uScope) =>
                      Text(uScope, {
                        text: fixed('当前视频暂不支持 AI 总结'),
                        fontSize: fixed(TYPOGRAPHY.caption),
                        color: () => color4f(props.palette().muted),
                      }),
                    fallback: (okScope) =>
                      Column(
                        okScope,
                        { width: '100%', gap: SPACING.sm },
                        Show({
                          when: () => ((ai()?.summary.length ?? 0) > 0 ? ai()!.summary : null),
                          children: (sScope, txt) =>
                            Text(sScope, {
                              text: txt,
                              fontSize: fixed(TYPOGRAPHY.caption),
                              color: () => color4f(props.palette().secondary),
                            }),
                        }),
                        For({
                          each: () => ai()?.outlines ?? [],
                          key: (o) => `outline:${o.timestampSec}:${o.title}`,
                          children: (oScope, oAcc) =>
                            Column(
                              oScope,
                              { width: '100%', gap: 6, padding: { top: 4 } },
                              renderTimestampRow(
                                oScope,
                                () => oAcc().timestampSec,
                                () => oAcc().title,
                                true,
                                0,
                              ),
                              For({
                                each: () => oAcc().points,
                                key: (pt) => `pt:${pt.timestampSec}:${pt.content}`,
                                children: (ptScope, ptAcc) =>
                                  renderTimestampRow(
                                    ptScope,
                                    () => ptAcc().timestampSec,
                                    () => ptAcc().content,
                                    false,
                                    8,
                                  ),
                              }),
                            ),
                        }),
                        Show({
                          when: () =>
                            (ai()?.summary.length ?? 0) === 0 && (ai()?.outlines.length ?? 0) === 0,
                          children: (eScope) =>
                            Text(eScope, {
                              text: fixed('该视频暂未生成 AI 总结'),
                              fontSize: fixed(TYPOGRAPHY.caption),
                              color: () => color4f(props.palette().muted),
                            }),
                        }),
                      ),
                  }),
              }),
          }),
        ),
    }),
  );
}

export function WatchInfoHeader(scope: Scope, props: WatchInfoHeaderProps): LimChild {
  const t = taffy();
  const proj = props.store.projection;
  const detail = computed<WatchDetailInfo | null>(() => proj()?.detail ?? null);
  const loading = computed(() => proj()?.loading === true && detail() === null);
  const pending = computed(() => proj()?.pending === true);

  const metaLine = computed(() => {
    const d = detail();
    if (d === null) return '';
    return [
      d.viewCount > 0 ? formatPlayCount(d.viewCount, { withUnit: true }) : '',
      d.danmakuCount > 0 ? `${formatCount(d.danmakuCount)}弹幕` : '',
      formatFullPublishDate(d.pubdateMs),
    ]
      .filter((v) => v.length > 0)
      .join(' · ');
  });

  const authorSubtitle = computed(() => {
    const d = detail();
    if (d === null) return '';
    return d.isPgc
      ? (PGC_SEASON_LABELS[d.seasonType] ?? '剧集')
      : d.authorFans > 0
        ? `${formatCount(d.authorFans)}粉丝`
        : '';
  });

  const showResume = computed(
    () => proj()?.resumePrompt != null && !props.store.resumeDismissedLocal(),
  );

  const titleInteractive = useInteractive(scope, props.interactions, {
    onClick: () => props.store.toggleInfoExpanded(),
    trackPress: true,
    trackHover: true,
    pressInScroll: true,
    a11y: () => ({
      role: A11yRole.Button,
      label: props.store.infoExpanded() ? '收起视频详情' : '展开视频详情',
    }),
  });

  const authorInteractive = useInteractive(scope, props.interactions, {
    onClick: () => {
      const d = untrack(detail);
      if (d !== null && !d.isPgc && d.authorMid.length > 0) props.store.openAuthor(d.authorMid);
    },
    trackPress: true,
    trackHover: true,
    pressInScroll: true,
    a11y: () => ({
      role: A11yRole.Button,
      label: detail()?.authorName ? `打开作者 ${detail()!.authorName}` : '作者主页',
    }),
  });

  const openCoinMenu = (anchor: AnchorBoxTuple): void => {
    const p = untrack(proj);
    const d = p?.detail ?? null;
    if (p === null || d === null || !d.canInteract) return;
    if (!p.authenticated) {
      props.store.goLogin();
      return;
    }
    const remaining = Math.max(0, 2 - d.coined);
    const items: MenuItemSpec[] = [];
    const actions: Array<() => void> = [];
    for (const amount of [1, 2] as const) {
      if (amount > remaining) continue;
      for (const selectLike of d.liked ? [false] : [false, true]) {
        const label = `${amount} 枚硬币${selectLike ? '，同时点赞' : ''}`;
        items.push({ key: `coin:${amount}:${selectLike}`, label, icon: 'coins' });
        actions.push(() =>
          props.overlay.openConfirm({
            title: '投币确认',
            message: `确认投 ${label}？`,
            confirmLabel: '确认投币',
            onConfirm: () => props.store.coin(amount, selectLike),
          }),
        );
      }
    }
    if (items.length > 0)
      props.overlay.openMenu({
        kind: 'detail',
        title: '选择投币数量',
        items,
        anchor,
        onSelect: (i) => actions[i]?.(),
      });
  };

  const openFollowMenu = (anchor: AnchorBoxTuple): void => {
    const p = untrack(proj);
    const d = p?.detail ?? null;
    if (p === null || d === null || d.isOffline) return;
    if (!p.authenticated) {
      props.store.goLogin();
      return;
    }
    if (d.isPgc && d.seasonId.length > 0) {
      if (!d.pgcOptedIn) {
        props.store.followSeries(true);
        return;
      }
      const verb = pgcFollowVerb(d.seasonType);
      props.overlay.openMenu({
        kind: 'follow',
        anchor,
        items: [
          { key: 1, label: '想看', selected: d.pgcFollowStatus === 1, group: 0 },
          { key: 2, label: '在看', selected: d.pgcFollowStatus === 2, group: 0 },
          { key: 3, label: '看过', selected: d.pgcFollowStatus === 3, group: 0 },
          { key: 'unfollow', label: `取消${verb}`, danger: true, group: 1 },
        ],
        onSelect: (idx) => {
          if (idx >= 0 && idx < 3) props.store.setPgcFollowStatus((idx + 1) as 1 | 2 | 3);
          else if (idx === 3)
            props.overlay.openConfirm({
              message: '取消追看本季？',
              danger: true,
              onConfirm: () => props.store.followSeries(false),
            });
        },
      });
      return;
    }
    if (!d.isOwnVideo && d.authorMid.length > 0) {
      if (d.isFollowingAuthor) {
        props.overlay.openConfirm({
          message: '确定取消关注这位 UP 主？',
          danger: true,
          onConfirm: () => props.store.followAuthor(false),
        });
      } else {
        props.store.followAuthor(true);
      }
    }
  };

  const openMoreMenu = (anchor: AnchorBoxTuple): void => {
    const p = untrack(proj);
    const d = p?.detail ?? null;
    if (p === null || d === null) return;
    const items: MenuItemSpec[] = [];
    const actions: Array<() => void> = [];
    if (d.canInteract && d.coined < 2) {
      items.push({ key: 'triple', label: '一键三连', icon: 'sparkles', group: 0 });
      actions.push(() => {
        if (!p.authenticated) {
          props.store.goLogin();
          return;
        }
        props.overlay.openConfirm({
          title: '一键三连',
          message: '点赞、收藏并投币，最多将使用 2 枚硬币。确认三连？',
          confirmLabel: '确认三连',
          onConfirm: () => props.store.triple(),
        });
      });
    }
    if (d.canInteract) {
      items.push({
        key: 'watchLater',
        label: d.inWatchLater === true ? '移出稍后再看' : '加入稍后再看',
        icon: 'later',
        group: 0,
      });
      actions.push(() => props.store.toggleWatchLater());
    }
    if (p.episodes.queueEnabled) {
      items.push({ key: 'enqueue', label: '加入播放队列', icon: 'list-plus', group: 0 });
      actions.push(() => props.store.enqueueCurrent());
    }
    items.push({ key: 'copyLink', label: '复制视频链接', icon: 'copy', group: 1 });
    actions.push(() => props.store.copyVideoLink());
    if (p.attached && p.currentPositionMs >= 1000) {
      items.push({
        key: 'copyProgress',
        label: `复制进度链接（${formatDurationMs(p.currentPositionMs)}）`,
        icon: 'link',
        group: 1,
      });
      actions.push(() => props.store.copyProgressLink());
    }
    items.push({ key: 'restart', label: '从头播放', icon: 'refresh', group: 1 });
    actions.push(() => props.store.restartFromZero());
    if (!d.isOffline) {
      items.push({ key: 'download', label: '离线下载', icon: 'downloads', group: 2 });
      actions.push(() =>
        p.attached
          ? props.store.openDrawer('download')
          : props.store.setInlineDownloadOpen(!untrack(props.store.inlineDownloadOpen)),
      );
    }
    props.overlay.openMenu({ kind: 'detail', items, anchor, onSelect: (i) => actions[i]?.() });
  };

  const actionRowHeight = computed(() => (props.coarse?.() === true ? HIT_TARGET_MIN : 38));

  const renderBorderlessAction = (
    actScope: Scope,
    opts: {
      readonly icon: 'thumb-up' | 'coins' | 'star' | 'more';
      readonly label?: Accessor<string> | undefined;
      readonly a11yLabel: Accessor<string>;
      readonly active?: Accessor<boolean> | undefined;
      readonly disabled?: Accessor<boolean> | undefined;
      readonly grow?: boolean | undefined;
      readonly onTrigger: (anchor: AnchorBoxTuple) => void;
    },
  ): LimChild => {
    let btnNode: NodeHandle | null = null;
    const tap = useInteractive(actScope, props.interactions, {
      onClick: (h, ptr) => {
        if (opts.disabled?.() === true) return;
        const fallbackW = opts.grow ? 84 : actionRowHeight();
        const fallbackH = actionRowHeight();
        opts.onTrigger(
          measureAnchorBox(h ?? btnNode, ptr, {
            fallbackWidth: fallbackW,
            fallbackHeight: fallbackH,
          }),
        );
      },
      trackPress: true,
      trackHover: true,
      pressInScroll: true,
      a11y: () => ({
        role: A11yRole.Button,
        label: opts.a11yLabel(),
        disabled: opts.disabled?.() === true,
      }),
    });

    return LimNode(
      {
        style: computed<TaffyStyle>(() => {
          const h = actionRowHeight();
          return {
            display: t.Display.Flex,
            flexDirection: t.FlexDirection.Row,
            alignItems: t.AlignItems.Center,
            justifyContent: t.JustifyContent.Center,
            gap: { width: t.LengthPercentage.length(5) },
            ...(opts.grow
              ? {
                  flexGrow: 1,
                  flexShrink: 1,
                  minSize: { width: t.Dimension.length(0), height: t.Dimension.length(h) },
                  padding: {
                    left: t.LengthPercentage.length(6),
                    right: t.LengthPercentage.length(6),
                  },
                }
              : {
                  flexShrink: 0,
                  size: { width: t.Dimension.length(h), height: t.Dimension.length(h) },
                  minSize: { width: t.Dimension.length(h), height: t.Dimension.length(h) },
                }),
          };
        }),
        visual: (): VisualSpec => {
          const disabled = opts.disabled?.() === true;
          const pressed = !disabled && tap.pressed();
          return {
            hit: HitMode.Auto,
            ...(disabled
              ? { layer: { opacity: 0.42 } }
              : pressed
                ? { layer: { opacity: 0.72 } }
                : {}),
          };
        },
        attach: tap.attach,
        onMountNode: (h) => {
          btnNode = h;
        },
        onUnmountNode: () => {
          btnNode = null;
        },
      },
      Icon(actScope, {
        name: fixed(opts.icon),
        size: fixed(19),
        color: () => {
          const p = props.palette();
          const on = opts.active?.() === true;
          if (on) return color4f(p.accent);
          const hovered = !props.reduced() && tap.hovered() && opts.disabled?.() !== true;
          return color4f(hovered ? p.ink : p.secondary);
        },
      }),
      ...(opts.label !== undefined
        ? [
            Text(actScope, {
              text: opts.label,
              fontSize: fixed(TYPOGRAPHY.caption),
              fontWeight: () => (opts.active?.() === true ? 600 : 400),
              maxLines: fixed(1),
              ellipsis: fixed(true),
              color: () => {
                const p = props.palette();
                const on = opts.active?.() === true;
                const hovered = !props.reduced() && tap.hovered() && opts.disabled?.() !== true;
                return color4f(on || hovered ? p.ink : p.secondary);
              },
            }),
          ]
        : []),
    );
  };

  return Column(
    scope,
    {
      width: '100%',
      gap: 8,
      padding: () => ({
        left: props.paddingX(),
        right: props.paddingX(),
        top: 14,
        bottom: 12,
      }),
      visual: () => ({
        hit: HitMode.PassThroughSelf,
        underlay: [{ op: 'shape', paint: { color: color4f(props.palette().bg), antiAlias: true } }],
      }),
    },
    Show({
      when: loading,
      children: (skScope) =>
        Column(
          skScope,
          { width: '100%', gap: SPACING.md, padding: { top: SPACING.sm, bottom: SPACING.sm } },
          Skeleton(skScope, {
            width: fixed('100%'),
            height: fixed(20),
            radius: fixed(6),
            color: () => color4f(props.palette().soft),
          }),
          Skeleton(skScope, {
            width: fixed(180),
            height: fixed(14),
            radius: fixed(6),
            color: () => color4f(props.palette().soft),
          }),
          Row(
            skScope,
            { width: '100%', align: 'center', justify: 'between' },
            Skeleton(skScope, {
              width: fixed(140),
              height: fixed(36),
              radius: fixed(18),
              color: () => color4f(props.palette().soft),
            }),
            Skeleton(skScope, {
              width: fixed(72),
              height: fixed(34),
              radius: fixed(17),
              color: () => color4f(props.palette().soft),
            }),
          ),
        ),
      fallback: () =>
        Show({
          when: detail,
          children: (dScope, dAcc) =>
            Column(
              dScope,
              { width: '100%', gap: 8, visual: fixed({ hit: HitMode.PassThroughSelf }) },
              LimNode(
                {
                  style: fixed<TaffyStyle>({
                    display: t.Display.Flex,
                    flexDirection: t.FlexDirection.Row,
                    alignItems: t.AlignItems.FlexStart,
                    justifyContent: t.JustifyContent.SpaceBetween,
                    gap: { width: t.LengthPercentage.length(SPACING.sm) },
                    size: { width: t.Dimension.percent(1), height: t.Dimension.auto() },
                  }),
                  visual: fixed({ hit: HitMode.Auto }),
                  attach: titleInteractive.attach,
                },
                Text(dScope, {
                  text: () => dAcc().title,
                  fontSize: fixed(17),
                  fontWeight: fixed(700),
                  lineHeight: fixed(23.5),
                  maxLines: () => (props.store.infoExpanded() ? 8 : 2),
                  ellipsis: fixed(true),
                  color: () => color4f(props.palette().ink),
                  style: fixed({
                    flexGrow: 1,
                    flexShrink: 1,
                    minSize: { width: t.Dimension.length(0) },
                  }),
                }),
                Icon(dScope, {
                  name: () => (props.store.infoExpanded() ? 'up' : 'down'),
                  size: fixed(18),
                  color: () => color4f(props.palette().muted),
                  style: fixed({
                    flexShrink: 0,
                    margin: { top: t.LengthPercentageAuto.length(3) },
                  }),
                }),
              ),
              Row(
                dScope,
                { width: '100%', align: 'center', wrap: true, gap: SPACING.sm },
                Show({
                  when: () => (metaLine().length > 0 ? metaLine() : null),
                  children: (mScope, mText) =>
                    Text(mScope, {
                      text: mText,
                      fontSize: fixed(TYPOGRAPHY.caption),
                      color: () => color4f(props.palette().muted),
                    }),
                }),
                Show({
                  when: () => dAcc().isPreview,
                  children: (pvScope) =>
                    Badge(pvScope, {
                      text: fixed('试看'),
                      tone: fixed('accent'),
                      palette: props.palette,
                    }),
                }),
                Show({
                  when: () => dAcc().isOffline,
                  children: (offScope) =>
                    Badge(offScope, {
                      text: fixed('离线缓存'),
                      tone: fixed('neutral'),
                      palette: props.palette,
                    }),
                }),
              ),
              Row(
                dScope,
                { width: '100%', align: 'center', justify: 'between', gap: SPACING.sm },
                LimNode(
                  {
                    style: fixed<TaffyStyle>({
                      display: t.Display.Flex,
                      flexDirection: t.FlexDirection.Row,
                      alignItems: t.AlignItems.Center,
                      flexGrow: 1,
                      flexShrink: 1,
                      minSize: {
                        width: t.Dimension.length(0),
                        height: t.Dimension.length(40),
                      },
                      gap: { width: t.LengthPercentage.length(10) },
                    }),
                    visual: fixed({ hit: HitMode.Auto }),
                    attach: authorInteractive.attach,
                  },
                  Avatar(dScope, {
                    size: fixed(36),
                    variant: fixed('creator'),
                    assetKey: () => dAcc().authorAvatarAsset,
                    name: () => dAcc().authorName,
                    palette: props.palette,
                  }),
                  Column(
                    dScope,
                    { grow: 1, shrink: 1, minWidth: 0, gap: 2 },
                    Text(dScope, {
                      text: () => dAcc().authorName,
                      fontSize: fixed(TYPOGRAPHY.label),
                      fontWeight: fixed(600),
                      maxLines: fixed(1),
                      ellipsis: fixed(true),
                      color: () => color4f(props.palette().ink),
                    }),
                    Show({
                      when: () => (authorSubtitle().length > 0 ? authorSubtitle() : null),
                      children: (sScope, subText) =>
                        Text(sScope, {
                          text: subText,
                          fontSize: fixed(TYPOGRAPHY.micro),
                          maxLines: fixed(1),
                          ellipsis: fixed(true),
                          color: () => color4f(props.palette().muted),
                        }),
                    }),
                  ),
                ),
                Show({
                  when: () => {
                    const d = dAcc();
                    return (
                      !d.isOffline &&
                      ((d.isPgc && d.seasonId.length > 0) ||
                        (!d.isPgc && !d.isOwnVideo && d.authorMid.length > 0))
                    );
                  },
                  children: (fScope) =>
                    PillButton(fScope, {
                      label: () => {
                        const d = dAcc();
                        if (d.isPgc)
                          return d.pgcOptedIn
                            ? (PGC_STATUS_LABELS[d.pgcFollowStatus] ??
                                `已${pgcFollowVerb(d.seasonType)}`)
                            : pgcFollowVerb(d.seasonType);
                        return d.isFollowingAuthor ? '已关注' : '关注';
                      },
                      leadingIcon: () => {
                        const d = dAcc();
                        return d.isPgc
                          ? d.pgcOptedIn
                            ? 'check'
                            : 'heart'
                          : d.isFollowingAuthor
                            ? 'user-check'
                            : 'user-plus';
                      },
                      trailingIcon: () => (dAcc().isPgc && dAcc().pgcOptedIn ? 'down' : null),
                      variant: () =>
                        (dAcc().isPgc ? dAcc().pgcOptedIn : dAcc().isFollowingAuthor)
                          ? 'soft'
                          : 'filled',
                      height: fixed(34),
                      hitHeight: fixed(HIT_TARGET_MIN),
                      disabled: pending,
                      palette: props.palette,
                      reduced: props.reduced,
                      interactions: props.interactions,
                      onTrigger: openFollowMenu,
                    }),
                }),
              ),
              Show({
                when: () => !dAcc().isPgc && dAcc().staff.length > 1,
                children: (staffScope) =>
                  ScrollView(
                    staffScope,
                    { axes: 'horizontal', height: fixed(HIT_TARGET_MIN + 4) },
                    Row(
                      staffScope,
                      { align: 'center', gap: SPACING.sm },
                      For({
                        each: () => dAcc().staff,
                        key: (m) => `staff:${m.mid}`,
                        children: (mScope, mAcc) =>
                          StaffPill(mScope, {
                            member: mAcc,
                            palette: props.palette,
                            reduced: props.reduced,
                            interactions: props.interactions,
                            onOpen: (mid) => props.store.openAuthor(mid),
                          }),
                      }),
                    ),
                  ),
              }),
              // Exact 4 borderless action items (`点赞` / `投币` / `收藏` / `...`; watch-later lives in `...`)
              Row(
                dScope,
                { width: '100%', align: 'center', justify: 'between', gap: 6 },
                renderBorderlessAction(dScope, {
                  icon: 'thumb-up',
                  label: () => (dAcc().likeCount > 0 ? formatCount(dAcc().likeCount) : '赞'),
                  a11yLabel: () => (dAcc().liked ? '取消点赞' : '点赞'),
                  active: () => dAcc().liked,
                  disabled: () => pending() || !dAcc().canInteract,
                  grow: true,
                  onTrigger: () => props.store.toggleLike(),
                }),
                renderBorderlessAction(dScope, {
                  icon: 'coins',
                  label: () => (dAcc().coinCount > 0 ? formatCount(dAcc().coinCount) : '投币'),
                  a11yLabel: () => '投币',
                  active: () => dAcc().coined > 0,
                  disabled: () => pending() || !dAcc().canInteract || dAcc().coined >= 2,
                  grow: true,
                  onTrigger: openCoinMenu,
                }),
                renderBorderlessAction(dScope, {
                  icon: 'star',
                  label: () =>
                    dAcc().favoriteCount > 0 ? formatCount(dAcc().favoriteCount) : '收藏',
                  a11yLabel: () => (dAcc().saved ? '已收藏' : '收藏'),
                  active: () => dAcc().saved,
                  disabled: () => pending() || !dAcc().canInteract,
                  grow: true,
                  onTrigger: () => props.store.openFavoritesPicker(),
                }),
                renderBorderlessAction(dScope, {
                  icon: 'more',
                  a11yLabel: () => '更多视频操作',
                  onTrigger: openMoreMenu,
                }),
              ),
              Show({
                when: showResume,
                children: (resScope) => {
                  const rp = computed(() => proj()!.resumePrompt!);
                  return Row(
                    resScope,
                    {
                      width: '100%',
                      align: 'center',
                      gap: SPACING.sm,
                      padding: { left: 12, right: 4, top: 4, bottom: 4 },
                      visual: cardVisual(props.palette),
                    },
                    Icon(resScope, {
                      name: fixed('history'),
                      size: fixed(16),
                      color: () => color4f(props.palette().muted),
                    }),
                    Text(resScope, {
                      text: () => {
                        const r = rp();
                        return `上次看到 ${!r.samePart && r.partCount > 1 ? `P${r.partNumber} ` : ''}${formatDurationMs(r.positionMs)}`;
                      },
                      fontSize: fixed(TYPOGRAPHY.caption),
                      maxLines: fixed(1),
                      ellipsis: fixed(true),
                      color: () => color4f(props.palette().secondary),
                      style: fixed({
                        flexGrow: 1,
                        flexShrink: 1,
                        minSize: { width: t.Dimension.length(0) },
                      }),
                    }),
                    Button(resScope, {
                      variant: 'secondary',
                      label: fixed('继续播放'),
                      minHitHeight: HIT_TARGET_MIN,
                      palette: props.palette,
                      reduced: props.reduced,
                      interactions: props.interactions,
                      onClick: () => {
                        const r = untrack(rp);
                        props.store.resumePlay(r.partIndex, r.positionMs);
                      },
                    }),
                    IconActionButton(resScope, {
                      icon: fixed('close'),
                      size: fixed(HIT_TARGET_MIN),
                      visualSize: fixed(34),
                      iconSize: fixed(16),
                      label: fixed('关闭断点续播提示'),
                      palette: props.palette,
                      reduced: props.reduced,
                      interactions: props.interactions,
                      onClick: () => props.store.dismissResume(),
                    }),
                  );
                },
              }),
              Show({
                when: props.store.infoExpanded,
                children: (expScope) =>
                  Column(
                    expScope,
                    { width: '100%', gap: SPACING.sm },
                    Show({
                      when: () =>
                        dAcc().description.trim().length > 0 ||
                        dAcc().tags.length > 0 ||
                        dAcc().tagsFailed,
                      children: (_descScope) =>
                        LimNode(
                          { style: fixed(cardStyle()), visual: cardVisual(props.palette) },
                          Show({
                            when: () =>
                              dAcc().description.trim().length > 0
                                ? dAcc().description.trim()
                                : null,
                            children: (tScope, descText) =>
                              Text(tScope, {
                                text: descText,
                                fontSize: fixed(TYPOGRAPHY.caption),
                                color: () => color4f(props.palette().secondary),
                              }),
                          }),
                          Show({
                            when: () => dAcc().tags.length > 0,
                            children: (tagsScope) =>
                              Row(
                                tagsScope,
                                { width: '100%', wrap: true, gap: SPACING.xs },
                                For({
                                  each: () => dAcc().tags,
                                  key: (tag: WatchTagItem) => `tag:${tag.id}:${tag.name}`,
                                  children: (tagScope, tagAcc) =>
                                    Chip(tagScope, {
                                      label: () => `# ${tagAcc().name}`,
                                      minHitHeight: HIT_TARGET_MIN,
                                      palette: props.palette,
                                      interactions: props.interactions,
                                      reduced: props.reduced,
                                      onClick: () => props.store.searchTag(tagAcc().name),
                                    }),
                                }),
                              ),
                          }),
                          Show({
                            when: () => dAcc().tagsFailed && dAcc().tags.length === 0,
                            children: (tfScope) =>
                              Button(tfScope, {
                                variant: 'ghost',
                                label: fixed('标签加载失败，点击重试'),
                                minHitHeight: HIT_TARGET_MIN,
                                palette: props.palette,
                                interactions: props.interactions,
                                reduced: props.reduced,
                                onClick: () => props.store.retryDetail(),
                              }),
                          }),
                        ),
                    }),
                    Show({
                      when: () => proj()?.aiSummary.available === true,
                      children: (aiScope) => AiSummaryCard(aiScope, props),
                    }),
                  ),
              }),
              Show({
                when: () => props.store.inlineDownloadOpen() && !dAcc().isOffline,
                children: (dlScope) =>
                  LimNode(
                    { style: fixed(cardStyle()), visual: cardVisual(props.palette) },
                    Row(
                      dlScope,
                      { width: '100%', align: 'center', justify: 'between' },
                      Text(dlScope, {
                        text: fixed('离线下载'),
                        fontSize: fixed(TYPOGRAPHY.label),
                        fontWeight: fixed(600),
                        color: () => color4f(props.palette().ink),
                      }),
                      IconActionButton(dlScope, {
                        icon: fixed('close'),
                        size: fixed(HIT_TARGET_MIN),
                        visualSize: fixed(34),
                        label: fixed('关闭下载面板'),
                        palette: props.palette,
                        reduced: props.reduced,
                        interactions: props.interactions,
                        onClick: () => props.store.setInlineDownloadOpen(false),
                      }),
                    ),
                    Row(
                      dlScope,
                      { width: '100%', wrap: true, gap: SPACING.xs },
                      ...INLINE_DOWNLOAD_QUALITIES.map((q) =>
                        Chip(dlScope, {
                          label: fixed(q.label),
                          selected: () =>
                            !props.store.inlineDownloadAudioOnly() &&
                            props.store.inlineDownloadQuality() === q.id,
                          minHitHeight: HIT_TARGET_MIN,
                          palette: props.palette,
                          interactions: props.interactions,
                          reduced: props.reduced,
                          onClick: () => {
                            props.store.setInlineDownloadAudioOnly(false);
                            props.store.setInlineDownloadQuality(q.id);
                          },
                        }),
                      ),
                    ),
                    Row(
                      dlScope,
                      { width: '100%', align: 'center', justify: 'between' },
                      Text(dlScope, {
                        text: fixed('仅下载音频'),
                        fontSize: fixed(TYPOGRAPHY.caption),
                        color: () => color4f(props.palette().secondary),
                      }),
                      Switch(dlScope, {
                        checked: props.store.inlineDownloadAudioOnly,
                        palette: props.palette,
                        interactions: props.interactions,
                        reduced: props.reduced,
                        a11yLabel: fixed('仅下载音频'),
                        onChange: (next) => props.store.setInlineDownloadAudioOnly(next),
                      }),
                    ),
                    Row(
                      dlScope,
                      { width: '100%', align: 'center', gap: SPACING.sm },
                      Button(dlScope, {
                        variant: 'primary',
                        label: fixed('开始下载'),
                        minHitHeight: HIT_TARGET_MIN,
                        palette: props.palette,
                        interactions: props.interactions,
                        reduced: props.reduced,
                        onClick: () => props.store.startInlineDownload(),
                      }),
                      Button(dlScope, {
                        variant: 'secondary',
                        label: fixed('查看下载列表'),
                        minHitHeight: HIT_TARGET_MIN,
                        palette: props.palette,
                        interactions: props.interactions,
                        reduced: props.reduced,
                        onClick: () => props.store.openDownloads(),
                      }),
                    ),
                  ),
              }),
            ),
        }),
    }),
  );
}
