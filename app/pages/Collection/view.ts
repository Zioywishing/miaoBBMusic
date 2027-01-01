/**
 * Pure TS Signals native page entrypoint for `Collection` (`mountCollectionPage`).
 *
 * - Reuses shared `ProfileHeaderCard` (`app/features/community/ProfileHeaderCard.ts`)
 *   with zero cross-page imports.
 * - Obtains singleton `ctx.stores.collection` from `NativePageContext.stores`.
 * - Registers primary vertical scroll on `VirtualList` with episode rows supporting
 *   click, right-click/long-press, and explicit >= 44 dp overflow menu triggers.
 */

import {
  LimNode,
  Show,
  batch,
  computed,
  fixed,
  untrack,
  watch,
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import { HitMode, taffy, type NodeHandle, type TaffyStyle, type VisualSpec } from '@lim/ui-core';
import { A11yRole, useInteractive, type InteractionRegistry } from '@lim/signals-widgets';
import {
  Button,
  Card,
  Column,
  Divider,
  EmptyState,
  IconActionButton,
  Image,
  RetryState,
  Row,
  Skeleton,
  Text,
  VirtualList,
  type VirtualListController,
} from '../../components';
import type { CollectionProjection } from '../../contracts/collection';
import type { FeedCardProjection } from '../../contracts/feed';
import { normalizeLoadFailure, type LoadFailure } from '../../contracts/loadFailure';
import type { PageFrame } from '../../contracts/page';
import type { PageInput } from '../../contracts/sections';
import { ProfileHeaderCard } from '../../features/community/ProfileHeaderCard';
import { measureAnchorBox } from '../../native/measureAnchor';
import type { CollectionStore } from '../../stores/collection';
import type { DomainStores } from '../../stores/domains';
import {
  HIT_TARGET_MIN,
  NARROW_BREAKPOINT,
  RADIUS,
  SPACING,
  TYPOGRAPHY,
  color4f,
  resolvePalette,
  type ThemePalette,
} from '../../theme/tokens';
import { readPageFrame } from '../../utils/collections';
import { formatDurationSeconds, formatPlayCount } from '../../utils/format';

export type CollectionPageAddress = PageInput & {
  readonly viewportHeight: number;
  readonly failed: boolean;
  readonly generation: string;
};

export interface CollectionPageContext {
  readonly address: Accessor<CollectionPageAddress>;
  readonly dark: Accessor<boolean>;
  readonly reduced: Accessor<boolean>;
  readonly interactions: InteractionRegistry;
  readonly stores: Pick<DomainStores, 'collection'>;
}

export interface MountedCollectionPage {
  readonly node: LimChild;
  readonly sync: (address: CollectionPageAddress) => void;
}

export interface CollectionViewProps {
  readonly width: Accessor<number>;
  readonly height: Accessor<number>;
  readonly viewportHeight: Accessor<number>;
  readonly frame: Accessor<PageFrame>;
  readonly coarse: Accessor<boolean>;
  readonly dark: Accessor<boolean>;
  readonly reduced: Accessor<boolean>;
  readonly store: CollectionStore;
  readonly interactions: InteractionRegistry;
  readonly onListController?: ((ctrl: VirtualListController) => void) | undefined;
}

const EPISODE_ROW_HEIGHT = 78;
const EMPTY_EPISODES: readonly FeedCardProjection[] = Object.freeze([]);
const SKELETON_EPISODES = [0, 1, 2, 3, 4] as const;

function formatEpisodeDuration(durationMs: number): string {
  if (!Number.isFinite(durationMs) || durationMs <= 0) return '';
  return formatDurationSeconds(Math.floor(durationMs / 1000));
}

function readFrameInitialScrollY(frame: PageFrame | undefined): number {
  const raw = (frame as unknown as { readonly initialScrollY?: unknown } | undefined)
    ?.initialScrollY;
  return typeof raw === 'number' && Number.isFinite(raw) && raw > 0 ? raw : 0;
}

function readFrameResetToken(frame: PageFrame | undefined): number {
  const raw = (frame as unknown as { readonly scrollResetToken?: unknown } | undefined)
    ?.scrollResetToken;
  return typeof raw === 'number' && Number.isFinite(raw) && raw > 0 ? Math.floor(raw) : 0;
}

function formatEpisodeIndex(index: number): string {
  const num = index + 1;
  return num < 10 ? `0${num}` : `${num}`;
}

function EpisodeRow(
  scope: Scope,
  props: {
    readonly episode: Accessor<FeedCardProjection>;
    readonly index: Accessor<number>;
    readonly isLast: Accessor<boolean>;
    readonly tiny: Accessor<boolean>;
    readonly palette: Accessor<ThemePalette>;
    readonly reduced: Accessor<boolean>;
    readonly interactions: InteractionRegistry;
    readonly onOpenVideo: (index: number) => void;
    readonly onOpenCardMenu: (
      card: FeedCardProjection,
      anchor: readonly [number, number, number, number],
    ) => void;
  },
): LimChild {
  const t = taffy();
  let rowHandle: NodeHandle | null = null;

  const triggerContextMenu = (
    handle: NodeHandle | null,
    pointer?: Parameters<typeof measureAnchorBox>[1],
  ) => {
    const cur = untrack(props.episode);
    if (!cur.canOpenMenu) return;
    const anchor = measureAnchorBox(handle ?? rowHandle, pointer, {
      fallbackWidth: 240,
      fallbackHeight: EPISODE_ROW_HEIGHT,
    });
    props.onOpenCardMenu(cur, anchor);
  };

  const rowInteractive = useInteractive(scope, props.interactions, {
    onClick: () => props.onOpenVideo(untrack(props.episode).index),
    onContextMenu: (handle, pointer) => triggerContextMenu(handle, pointer),
    onLongPress: (pointer) => triggerContextMenu(rowHandle, pointer),
    trackPress: true,
    trackHover: true,
    pressInScroll: true,
    a11y: () => ({
      role: A11yRole.Button,
      label: `${formatEpisodeIndex(props.index())} ${props.episode().title}`,
    }),
  });

  const coverW = computed(() => (props.tiny() ? 72 : 92));
  const coverH = computed(() => (props.tiny() ? 40 : 52));
  const numW = computed(() => (props.tiny() ? 22 : 28));

  const rowVisual = (): VisualSpec => {
    const p = props.palette();
    const hovered = !props.reduced() && rowInteractive.hovered();
    const pressed = rowInteractive.pressed();
    return {
      shape: { kind: 'SelfRRect', radius: RADIUS.thumb },
      hit: HitMode.Auto,
      ...(hovered || pressed
        ? {
            underlay: [
              {
                op: 'shape',
                paint: { color: color4f(p.hover), antiAlias: true },
              },
            ],
          }
        : {}),
      ...(pressed ? { layer: { opacity: 0.86 } } : {}),
    };
  };

  return Column(
    scope,
    { width: '100%', shrink: 0, visual: fixed({ hit: HitMode.PassThroughSelf }) },
    LimNode(
      {
        style: computed<TaffyStyle>(() => ({
          display: t.Display.Flex,
          flexDirection: t.FlexDirection.Row,
          alignItems: t.AlignItems.Center,
          flexShrink: 0,
          size: { width: t.Dimension.percent(1), height: t.Dimension.length(EPISODE_ROW_HEIGHT) },
          padding: {
            left: t.LengthPercentage.length(props.tiny() ? 10 : 14),
            right: t.LengthPercentage.length(props.tiny() ? 4 : 8),
            top: t.LengthPercentage.length(10),
            bottom: t.LengthPercentage.length(10),
          },
          gap: { width: t.LengthPercentage.length(props.tiny() ? 8 : 12) },
        })),
        visual: rowVisual,
        attach: rowInteractive.attach,
        onMountNode: (h) => {
          rowHandle = h;
        },
        onUnmountNode: () => {
          rowHandle = null;
        },
      },
      LimNode(
        {
          style: computed<TaffyStyle>(() => ({
            display: t.Display.Flex,
            alignItems: t.AlignItems.Center,
            justifyContent: t.JustifyContent.Center,
            flexShrink: 0,
            size: { width: t.Dimension.length(numW()) },
          })),
          visual: fixed({ hit: HitMode.IgnoreSubtree }),
        },
        Text(scope, {
          text: () => formatEpisodeIndex(props.index()),
          fontSize: fixed(TYPOGRAPHY.micro),
          fontWeight: fixed(500),
          color: () => color4f(props.palette().muted),
          align: fixed('center'),
          maxLines: fixed(1),
        }),
      ),
      Image(scope, {
        assetKey: () => props.episode().coverAsset,
        mediaKey: () => props.episode().mediaKey,
        mediaTitle: () => props.episode().title,
        role: fixed('cover'),
        width: coverW,
        height: coverH,
        radius: fixed(10),
        fit: fixed('cover'),
        backdrop: () => color4f(props.palette().soft),
      }),
      Column(
        scope,
        {
          gap: 4,
          grow: 1,
          shrink: 1,
          minWidth: 0,
          visual: fixed({ hit: HitMode.IgnoreSubtree }),
        },
        Text(scope, {
          text: () => props.episode().title,
          fontSize: fixed(TYPOGRAPHY.label),
          fontWeight: fixed(550),
          lineHeight: fixed(19),
          maxLines: fixed(2),
          ellipsis: fixed(true),
          color: () => color4f(props.palette().ink),
        }),
        Show({
          when: () => {
            const label = formatPlayCount(props.episode().playCount, { withUnit: true });
            return label.length > 0 ? label : null;
          },
          children: (playScope, playAcc) =>
            Text(playScope, {
              text: playAcc,
              fontSize: fixed(TYPOGRAPHY.micro),
              fontWeight: fixed(400),
              color: () => color4f(props.palette().muted),
              maxLines: fixed(1),
            }),
        }),
      ),
      Show({
        when: () => {
          const d = formatEpisodeDuration(props.episode().durationMs);
          return d.length > 0 ? d : null;
        },
        children: (durScope, durAcc) =>
          Text(durScope, {
            text: durAcc,
            fontSize: fixed(TYPOGRAPHY.micro),
            fontWeight: fixed(400),
            color: () => color4f(props.palette().muted),
            maxLines: fixed(1),
            style: fixed({ flexShrink: 0 }),
          }),
      }),
      Show({
        when: () => props.episode().canOpenMenu,
        children: (menuScope) =>
          IconActionButton(menuScope, {
            icon: fixed('more'),
            label: fixed('剧集更多操作'),
            size: fixed(HIT_TARGET_MIN),
            visualSize: fixed(34),
            tone: fixed('ghost'),
            palette: props.palette,
            reduced: props.reduced,
            interactions: props.interactions,
            onTrigger: (anchor) => props.onOpenCardMenu(untrack(props.episode), anchor),
          }),
      }),
    ),
    Show({
      when: () => !props.isLast(),
      children: (divScope) => Divider(divScope, { palette: props.palette, inset: fixed(12) }),
    }),
  );
}

function EpisodesSkeleton(scope: Scope, palette: Accessor<ThemePalette>): LimChild {
  const softColor = computed(() => color4f(palette().soft));
  return Card(
    scope,
    {
      palette,
      radius: RADIUS.card,
      outlined: true,
      padding: { top: 4, bottom: 4, left: 12, right: 12 },
      style: fixed({ flexShrink: 0, size: { width: taffy().Dimension.percent(1) } }),
    },
    ...SKELETON_EPISODES.map((idx) =>
      Column(
        scope,
        { width: '100%', shrink: 0, visual: fixed({ hit: HitMode.IgnoreSubtree }) },
        Row(
          scope,
          { width: '100%', align: 'center', gap: 12, padding: { top: 12, bottom: 12 } },
          Skeleton(scope, {
            width: fixed(24),
            height: fixed(12),
            radius: fixed(4),
            color: softColor,
          }),
          Skeleton(scope, {
            width: fixed(88),
            height: fixed(50),
            radius: fixed(10),
            color: softColor,
          }),
          Column(
            scope,
            { gap: 8, grow: 1, shrink: 1, minWidth: 0 },
            Skeleton(scope, {
              width: fixed(220),
              height: fixed(13),
              radius: fixed(6),
              color: softColor,
            }),
            Skeleton(scope, {
              width: fixed(120),
              height: fixed(11),
              radius: fixed(5),
              color: softColor,
            }),
          ),
          Skeleton(scope, {
            width: fixed(36),
            height: fixed(12),
            radius: fixed(5),
            color: softColor,
          }),
        ),
        idx < SKELETON_EPISODES.length - 1 ? Divider(scope, { palette }) : null,
      ),
    ),
  );
}

export function CollectionView(scope: Scope, props: CollectionViewProps): LimChild {
  const t = taffy();
  const palette = computed(() => resolvePalette(props.dark()));
  const contentWidth = computed(() => Math.max(1, props.frame().width));
  const isNarrow = computed(() => props.width() <= NARROW_BREAKPOINT);
  const isTiny = computed(() => props.width() <= 420);

  const initialFailure = computed<LoadFailure | null>(() => {
    const f = props.store.loadFailure();
    return f?.phase === 'initial' ? f : null;
  });
  const refreshFailure = computed<LoadFailure | null>(() => {
    const f = props.store.loadFailure();
    return f?.phase === 'refresh' ? f : null;
  });
  const appendFailure = computed<LoadFailure | null>(() => {
    const f = props.store.loadFailure();
    return f?.phase === 'append' ? f : null;
  });

  const episodes = computed<readonly FeedCardProjection[]>(() => {
    if (initialFailure() !== null) return EMPTY_EPISODES;
    return props.store.data()?.episodes ?? EMPTY_EPISODES;
  });

  const totalCount = computed(() => {
    const cur = props.store.data();
    return Math.max(cur?.folder.total ?? 0, cur?.episodes.length ?? 0);
  });

  const listPadding = computed(() => {
    const f = props.frame();
    const rightPad = Math.max(0, props.width() - f.x - f.width);
    return {
      left: Math.max(0, f.x),
      right: rightPad,
      top: Math.max(0, f.y),
      bottom: Math.max(0, f.bottom) + 20,
    };
  });

  const rootStyle = computed<TaffyStyle>(() => ({
    display: t.Display.Flex,
    position: t.Position.Absolute,
    flexDirection: t.FlexDirection.Column,
    inset: {
      left: t.LengthPercentageAuto.length(0),
      top: t.LengthPercentageAuto.length(0),
    },
    size: {
      width: t.Dimension.length(Math.max(1, props.width())),
      height: t.Dimension.length(Math.max(1, props.viewportHeight())),
    },
  }));

  let listCtrl: VirtualListController | null = null;
  let lastResetToken = readFrameResetToken(untrack(props.store.data)?.frame);
  const initialScrollOffset = readFrameInitialScrollY(untrack(props.store.data)?.frame);

  watch(
    scope,
    () => readFrameResetToken(props.store.data()?.frame),
    (nextToken) => {
      if (nextToken <= lastResetToken) {
        lastResetToken = nextToken;
        return;
      }
      lastResetToken = nextToken;
      listCtrl?.scrollToOffset(0, !untrack(props.reduced));
    },
  );

  return LimNode(
    {
      style: rootStyle,
      visual: fixed({ hit: HitMode.PassThroughSelf }),
    },
    VirtualList<FeedCardProjection>(scope, {
      items: episodes,
      keyOf: (ep) => (ep.mediaKey.length > 0 ? `${ep.mediaKey}:${ep.index}` : `ep:${ep.index}`),
      fixedItemHeight: EPISODE_ROW_HEIGHT + 1,
      primary: true,
      width: props.width,
      viewportHeight: props.viewportHeight,
      ...(initialScrollOffset > 0 ? { initialOffset: initialScrollOffset } : {}),
      padding: listPadding,
      overscan: 3,
      onController: (ctrl) => {
        listCtrl = ctrl;
        props.onListController?.(ctrl);
      },
      onEndReached: () => {
        const cur = untrack(props.store.data);
        if (cur === null || !cur.hasMore || cur.loading || cur.appending) return;
        if (untrack(appendFailure) !== null) return;
        props.store.loadMore();
      },
      header: (headerScope) =>
        Column(
          headerScope,
          {
            width: contentWidth,
            gap: SPACING.lg,
            padding: { bottom: SPACING.md },
            shrink: 0,
            visual: fixed({ hit: HitMode.PassThroughSelf }),
          },
          Row(
            headerScope,
            {
              width: contentWidth,
              align: 'center',
              visual: fixed({ hit: HitMode.PassThroughSelf }),
            },
            Button(headerScope, {
              variant: 'secondary',
              icon: fixed('back'),
              label: fixed('返回合集列表'),
              minHitHeight: HIT_TARGET_MIN,
              visualHeight: () => (isNarrow() || props.coarse() ? HIT_TARGET_MIN : 38),
              palette,
              interactions: props.interactions,
              reduced: props.reduced,
              pressInScroll: true,
              onClick: () => props.store.back(),
            }),
          ),
          ProfileHeaderCard(headerScope, {
            profile: () => props.store.data()?.profile ?? null,
            loading: () => false,
            isSelf: () => props.store.data()?.isSelf === true,
            authenticated: () => props.store.data()?.authenticated === true,
            compact: true,
            narrow: isNarrow,
            coarse: props.coarse,
            palette,
            reduced: props.reduced,
            interactions: props.interactions,
            onOpenAuthor: (mid) => props.store.openAuthor(mid),
          }),
          Card(
            headerScope,
            {
              palette,
              radius: RADIUS.card,
              outlined: true,
              padding: () => ({
                top: 18,
                bottom: 18,
                left: isNarrow() ? 16 : 20,
                right: isNarrow() ? 16 : 20,
              }),
              style: fixed({ flexShrink: 0, size: { width: t.Dimension.percent(1) } }),
            },
            LimNode(
              {
                style: computed<TaffyStyle>(() => ({
                  display: t.Display.Flex,
                  flexDirection:
                    isNarrow() || contentWidth() < 560
                      ? t.FlexDirection.Column
                      : t.FlexDirection.Row,
                  alignItems:
                    isNarrow() || contentWidth() < 560 ? t.AlignItems.Stretch : t.AlignItems.Center,
                  justifyContent: t.JustifyContent.SpaceBetween,
                  gap: {
                    width: t.LengthPercentage.length(SPACING.lg),
                    height: t.LengthPercentage.length(SPACING.md),
                  },
                  size: { width: t.Dimension.percent(1) },
                })),
                visual: fixed({ hit: HitMode.PassThroughSelf }),
              },
              Column(
                headerScope,
                { gap: 4, grow: 1, shrink: 1, minWidth: 0 },
                Text(headerScope, {
                  text: () => props.store.data()?.folder.title || '合集',
                  fontSize: fixed(TYPOGRAPHY.h2),
                  fontWeight: fixed(650),
                  lineHeight: fixed(24),
                  maxLines: fixed(2),
                  ellipsis: fixed(true),
                  color: () => color4f(palette().ink),
                  a11yRole: fixed(A11yRole.Heading),
                  a11yLevel: fixed(1),
                }),
                Text(headerScope, {
                  text: () => `共 ${totalCount()} 集`,
                  fontSize: fixed(TYPOGRAPHY.caption),
                  fontWeight: fixed(400),
                  color: () => color4f(palette().muted),
                  maxLines: fixed(1),
                }),
                Show({
                  when: () => {
                    const desc = props.store.data()?.folder.description.trim() ?? '';
                    return desc.length > 0 ? desc : null;
                  },
                  children: (descScope, descAcc) =>
                    Text(descScope, {
                      text: descAcc,
                      fontSize: fixed(TYPOGRAPHY.caption),
                      fontWeight: fixed(400),
                      lineHeight: fixed(20),
                      maxLines: fixed(3),
                      ellipsis: fixed(true),
                      color: () => color4f(palette().muted),
                    }),
                }),
              ),
              Row(
                headerScope,
                {
                  align: 'center',
                  gap: SPACING.sm,
                  wrap: true,
                  visual: fixed({ hit: HitMode.PassThroughSelf }),
                },
                Button(headerScope, {
                  variant: 'primary',
                  icon: fixed('play'),
                  label: fixed('播放全部'),
                  minHitHeight: HIT_TARGET_MIN,
                  visualHeight: () => (isNarrow() || props.coarse() ? HIT_TARGET_MIN : 38),
                  disabled: () => episodes().length === 0,
                  palette,
                  interactions: props.interactions,
                  reduced: props.reduced,
                  pressInScroll: true,
                  onClick: () => props.store.playAll(),
                }),
                Show({
                  when: () => props.store.queueVisible(),
                  children: (queueScope) =>
                    Button(queueScope, {
                      variant: 'secondary',
                      icon: fixed('queue'),
                      label: fixed('全部加入队列'),
                      minHitHeight: HIT_TARGET_MIN,
                      visualHeight: () => (isNarrow() || props.coarse() ? HIT_TARGET_MIN : 38),
                      disabled: () => episodes().length === 0,
                      palette,
                      interactions: props.interactions,
                      reduced: props.reduced,
                      pressInScroll: true,
                      onClick: () => props.store.enqueueAll(),
                    }),
                }),
              ),
            ),
          ),
          Show({
            when: refreshFailure,
            children: (refScope) =>
              RetryState(refScope, {
                failure: refreshFailure,
                onRetry: () => props.store.retry('refresh'),
                busy: () => props.store.data()?.loading === true,
                width: contentWidth,
                palette,
                interactions: props.interactions,
                reduced: props.reduced,
                pressInScroll: true,
              }),
          }),
        ),
      renderItem: (itemScope, epAcc, idxAcc) =>
        EpisodeRow(itemScope, {
          episode: epAcc,
          index: idxAcc,
          isLast: () => idxAcc() + 1 >= episodes().length,
          tiny: isTiny,
          palette,
          reduced: props.reduced,
          interactions: props.interactions,
          onOpenVideo: (idx) => props.store.openVideo(idx),
          onOpenCardMenu: (card, anchor) => props.store.openCardMenu(card, anchor),
        }),
      footer: (footerScope) =>
        Column(
          footerScope,
          {
            width: contentWidth,
            gap: SPACING.md,
            shrink: 0,
            visual: fixed({ hit: HitMode.PassThroughSelf }),
          },
          Show({
            when: initialFailure,
            children: (retryScope) =>
              RetryState(retryScope, {
                failure: initialFailure,
                onRetry: () => props.store.retry('initial'),
                busy: () => props.store.data()?.loading === true,
                width: contentWidth,
                palette,
                interactions: props.interactions,
                reduced: props.reduced,
                pressInScroll: true,
              }),
          }),
          Show({
            when: () =>
              initialFailure() === null &&
              episodes().length === 0 &&
              props.store.data()?.loading === true,
            children: (skelScope) => EpisodesSkeleton(skelScope, palette),
          }),
          Show({
            when: () =>
              initialFailure() === null &&
              episodes().length === 0 &&
              props.store.data()?.loading !== true,
            children: (emptyScope) =>
              EmptyState(emptyScope, {
                icon: fixed('folder'),
                title: fixed('该合集暂无公开剧集'),
                actionLabel: fixed('刷新'),
                onAction: () => props.store.refresh(),
                palette,
                interactions: props.interactions,
                reduced: props.reduced,
              }),
          }),
          Show({
            when: appendFailure,
            children: (appScope) =>
              RetryState(appScope, {
                failure: appendFailure,
                onRetry: () => props.store.retry('append'),
                busy: () => props.store.data()?.appending === true,
                width: contentWidth,
                palette,
                interactions: props.interactions,
                reduced: props.reduced,
                pressInScroll: true,
              }),
          }),
          Show({
            when: () => {
              const cur = props.store.data();
              if (initialFailure() !== null || appendFailure() !== null || cur === null)
                return null;
              if (cur.episodes.length === 0) return null;
              if (cur.appending) return '正在加载…';
              if (!cur.hasMore) return `共 ${totalCount()} 集`;
              return null;
            },
            children: (endScope, textAcc) =>
              Row(
                endScope,
                {
                  width: contentWidth,
                  align: 'center',
                  justify: 'center',
                  padding: { top: 16, bottom: 8 },
                  shrink: 0,
                  visual: fixed({ hit: HitMode.IgnoreSubtree }),
                },
                Text(endScope, {
                  text: textAcc,
                  fontSize: fixed(TYPOGRAPHY.micro),
                  fontWeight: fixed(400),
                  color: () => color4f(palette().muted),
                  align: fixed('center'),
                  maxLines: fixed(1),
                }),
              ),
          }),
        ),
    }),
  );
}

export function toCollectionProjection(address: CollectionPageAddress): CollectionProjection {
  const projected = address.snapshot?.collectionData;
  if (projected !== undefined && projected !== null) {
    return projected;
  }
  const frame = readPageFrame(address);
  const rawMid = address.params?.mid;
  const mid =
    typeof rawMid === 'string'
      ? rawMid.trim()
      : typeof rawMid === 'number' && Number.isFinite(rawMid)
        ? String(Math.trunc(rawMid))
        : '';
  const rawId = address.params?.id;
  const id =
    typeof rawId === 'string'
      ? rawId.trim()
      : typeof rawId === 'number' && Number.isFinite(rawId)
        ? String(Math.trunc(rawId))
        : '';
  const authenticated = address.snapshot?.authenticated === true;
  const userId = address.snapshot?.userId ?? '0';
  return {
    frame,
    mid,
    authenticated,
    isSelf: mid.length > 0 && mid !== '0' && userId === mid,
    profile: null,
    folder: {
      id,
      kind: typeof address.params?.kind === 'string' ? address.params.kind : 'season',
      title: '',
      description: '',
      total: 0,
    },
    episodes: [],
    loading: address.loading,
    pending: address.snapshot?.pending === true,
    appending: false,
    hasMore: address.snapshot?.next === true,
    issues: [],
  };
}

export function mountCollectionPage(
  scope: Scope,
  ctx: CollectionPageContext,
): MountedCollectionPage {
  const store = ctx.stores.collection;
  const initial = untrack(ctx.address);
  batch(() => {
    store.sync(toCollectionProjection(initial), normalizeLoadFailure(initial.loadFailure));
  });

  const node = CollectionView(scope, {
    width: () => ctx.address().w,
    height: () => ctx.address().h,
    viewportHeight: () => ctx.address().viewportHeight,
    frame: () => readPageFrame(ctx.address()),
    coarse: () => ctx.address().coarse === true,
    dark: ctx.dark,
    reduced: ctx.reduced,
    store,
    interactions: ctx.interactions,
  });

  return {
    node,
    sync(address: CollectionPageAddress): void {
      batch(() => {
        store.sync(toCollectionProjection(address), normalizeLoadFailure(address.loadFailure));
      });
    },
  };
}
