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
import {
  ClipScope,
  HitMode,
  taffy,
  type DrawOp,
  type NodeHandle,
  type TaffyStyle,
  type VisualSpec,
} from '@lim/ui-core';
import { A11yRole, useInteractive, type InteractionRegistry } from '@lim/signals-widgets';
import {
  Button,
  Card,
  Column,
  Divider,
  EmptyState,
  Icon,
  IconActionButton,
  Image,
  RetryState,
  Row,
  Skeleton,
  Text,
  VirtualList,
  type TabItem,
  type VirtualListController,
} from '../../components';
import {
  CoverOverlayDecor,
  createCoverFrame,
  resolveCoverHairlineBorder,
  type CoverOverlayDecorSpec,
} from '../../components/CoverOverlayDecor';
import { FilterPills } from '../../components/Tabs';
import type { CollectionProjection } from '../../contracts/collection';
import type { FeedCardProjection } from '../../contracts/feed';
import { normalizeLoadFailure, type LoadFailure } from '../../contracts/loadFailure';
import type { PageFrame } from '../../contracts/page';
import type { PageInput } from '../../contracts/sections';
import { resolveWindowSafeInsets, type WindowSafeInsets } from '../../contracts/window';
import { ProfileHeaderCard } from '../../features/community/ProfileHeaderCard';
import { measureAnchorBox } from '../../native/measureAnchor';
import { bindCoverDecorSpec } from '../../native/mediaImage';
import type { CollectionStore } from '../../stores/collection';
import type { DomainStores } from '../../stores/domains';
import {
  HIT_TARGET_MIN,
  NARROW_BREAKPOINT,
  RADIUS,
  SPACING,
  TYPOGRAPHY,
  color4f,
  edgeMargin,
  resolvePalette,
  type ThemePalette,
} from '../../theme/tokens';
import { readPageFrame, sanitizeNonNegative } from '../../utils/collections';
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
  readonly safeInsets?: Accessor<WindowSafeInsets> | undefined;
  readonly coarse: Accessor<boolean>;
  readonly dark: Accessor<boolean>;
  readonly reduced: Accessor<boolean>;
  readonly store: CollectionStore;
  readonly interactions: InteractionRegistry;
  readonly onListController?: ((ctrl: VirtualListController) => void) | undefined;
}

type CollectionSpaceTab = 'videos' | 'collections' | 'favorites' | 'dynamics' | 'coins' | 'likes';

const COLLECTION_SPACE_TABS: readonly TabItem<CollectionSpaceTab>[] = Object.freeze([
  { id: 'videos', label: '投稿' },
  { id: 'collections', label: '合集' },
  { id: 'favorites', label: '收藏' },
  { id: 'dynamics', label: '动态' },
  { id: 'coins', label: '投币' },
  { id: 'likes', label: '点赞' },
]);

const EPISODE_ROW_HEIGHT = 72;
const EPISODE_GROUP_RADIUS = RADIUS.cover;
const EMPTY_EPISODES: readonly FeedCardProjection[] = Object.freeze([]);
const SKELETON_EPISODES = [0, 1, 2, 3, 4] as const;

function formatEpisodeDuration(durationMs: number): string {
  if (!Number.isFinite(durationMs) || durationMs <= 0) return '';
  return formatDurationSeconds(Math.floor(durationMs / 1000));
}

function readInitialScrollY(data: CollectionProjection | null | undefined): number {
  const raw = (data as unknown as { readonly initialScrollY?: unknown } | null | undefined)
    ?.initialScrollY;
  return typeof raw === 'number' && Number.isFinite(raw) && raw > 0 ? raw : 0;
}

function readResetToken(data: CollectionProjection | null | undefined): number {
  const raw = (data as unknown as { readonly scrollResetToken?: unknown } | null | undefined)
    ?.scrollResetToken;
  return typeof raw === 'number' && Number.isFinite(raw) && raw > 0 ? Math.floor(raw) : 0;
}

export function resolveCollectionFrame(address: CollectionPageAddress): PageFrame {
  if (address.snapshot?.frame !== undefined) {
    return readPageFrame(address);
  }
  const safe = resolveWindowSafeInsets(address);
  const margin = edgeMargin(address.w);
  const left = margin + safe.left;
  const right = margin + safe.right;
  const top = Math.max(sanitizeNonNegative(address.top), safe.top);
  const bottom = Math.max(
    sanitizeNonNegative(address.bottom) + sanitizeNonNegative(address.mini),
    safe.bottom,
  );
  const vpH = address.viewportHeight > 0 ? address.viewportHeight : address.h;
  return {
    x: left,
    y: top,
    width: Math.max(1, sanitizeNonNegative(address.w) - left - right),
    height: Math.max(1, sanitizeNonNegative(vpH) - top),
    top,
    bottom,
  };
}

function buildGroupedCardSliceVisual(
  palette: ThemePalette,
  width: number,
  height: number,
  radius: number,
  isFirst: boolean,
  isLast: boolean,
): VisualSpec {
  const w = Math.max(1, width);
  const h = Math.max(1, height);
  const r = Math.min(radius, w * 0.5, h * 0.5);
  const fillColor = color4f(palette.surface);
  const strokeColor = color4f(palette.line);

  if (isFirst && isLast) {
    return {
      shape: { kind: 'SelfRRect', radius: r },
      hit: HitMode.PassThroughSelf,
      underlay: [
        { op: 'shape', paint: { color: fillColor, antiAlias: true } },
        {
          op: 'shape',
          geometry: { kind: 'SelfRRect', radius: r, inset: 0.5 },
          paint: { style: 'Stroke', strokeWidth: 1, color: strokeColor, antiAlias: true },
        },
      ],
    };
  }

  if (isFirst) {
    const content: DrawOp[] = [
      {
        op: 'shape',
        geometry: { kind: 'RRect', rect: { x: 0, y: 0, width: w, height: h + r }, radius: r },
        paint: { color: fillColor, antiAlias: true },
      },
      {
        op: 'shape',
        geometry: {
          kind: 'RRect',
          rect: { x: 0.5, y: 0.5, width: Math.max(0, w - 1), height: h + r },
          radius: Math.max(0, r - 0.5),
        },
        paint: { style: 'Stroke', strokeWidth: 1, color: strokeColor, antiAlias: true },
      },
      {
        op: 'shape',
        geometry: { kind: 'Rect', rect: { x: 1, y: h - 1, width: Math.max(0, w - 2), height: 1 } },
        paint: { color: strokeColor, antiAlias: false },
      },
    ];
    return {
      shape: { kind: 'SelfBox' },
      clip: ClipScope.Content,
      hit: HitMode.PassThroughSelf,
      content,
    };
  }

  if (isLast) {
    const content: DrawOp[] = [
      {
        op: 'shape',
        geometry: { kind: 'RRect', rect: { x: 0, y: -r, width: w, height: h + r }, radius: r },
        paint: { color: fillColor, antiAlias: true },
      },
      {
        op: 'shape',
        geometry: {
          kind: 'RRect',
          rect: { x: 0.5, y: -r, width: Math.max(0, w - 1), height: h + r - 0.5 },
          radius: Math.max(0, r - 0.5),
        },
        paint: { style: 'Stroke', strokeWidth: 1, color: strokeColor, antiAlias: true },
      },
    ];
    return {
      shape: { kind: 'SelfBox' },
      clip: ClipScope.Content,
      hit: HitMode.PassThroughSelf,
      content,
    };
  }

  return {
    shape: { kind: 'SelfBox' },
    hit: HitMode.PassThroughSelf,
    underlay: [
      {
        op: 'shape',
        geometry: { kind: 'Rect', rect: { x: 0, y: 0, width: w, height: h } },
        paint: { color: fillColor, antiAlias: false },
      },
      {
        op: 'shape',
        geometry: { kind: 'Rect', rect: { x: 0, y: 0, width: 1, height: h } },
        paint: { color: strokeColor, antiAlias: false },
      },
      {
        op: 'shape',
        geometry: { kind: 'Rect', rect: { x: Math.max(0, w - 1), y: 0, width: 1, height: h } },
        paint: { color: strokeColor, antiAlias: false },
      },
      {
        op: 'shape',
        geometry: { kind: 'Rect', rect: { x: 1, y: h - 1, width: Math.max(0, w - 2), height: 1 } },
        paint: { color: strokeColor, antiAlias: false },
      },
    ],
  };
}

function CollectionBackPill(
  scope: Scope,
  props: {
    readonly visualHeight: Accessor<number>;
    readonly palette: Accessor<ThemePalette>;
    readonly reduced: Accessor<boolean>;
    readonly interactions: InteractionRegistry;
    readonly onClick: () => void;
  },
): LimChild {
  const t = taffy();
  const interactive = useInteractive(scope, props.interactions, {
    onClick: props.onClick,
    trackPress: true,
    trackHover: true,
    pressInScroll: true,
    a11y: () => ({
      role: A11yRole.Button,
      label: '返回合集列表',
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
      }),
      visual: () => ({
        hit: HitMode.Auto,
        ...(interactive.pressed() ? { layer: { opacity: 0.78 } } : {}),
      }),
      attach: interactive.attach,
    },
    LimNode(
      {
        style: computed<TaffyStyle>(() => ({
          display: t.Display.Flex,
          flexDirection: t.FlexDirection.Row,
          alignItems: t.AlignItems.Center,
          justifyContent: t.JustifyContent.Center,
          flexShrink: 0,
          gap: { width: t.LengthPercentage.length(6) },
          size: { height: t.Dimension.length(props.visualHeight()) },
          padding: {
            left: t.LengthPercentage.length(12),
            right: t.LengthPercentage.length(14),
          },
        })),
        visual: (): VisualSpec => {
          const p = props.palette();
          const hovered = !props.reduced() && interactive.hovered();
          return {
            shape: { kind: 'SelfRRect', radius: RADIUS.pill },
            hit: HitMode.IgnoreSubtree,
            underlay: [
              {
                op: 'shape',
                paint: { color: color4f(hovered ? p.hover : p.surface), antiAlias: true },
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
            ],
          };
        },
      },
      Icon(scope, {
        name: fixed('back'),
        size: fixed(15),
        color: () => color4f(props.palette().muted),
      }),
      Text(scope, {
        text: fixed('返回合集列表'),
        fontSize: fixed(TYPOGRAPHY.caption),
        fontWeight: fixed(450),
        color: () => color4f(props.palette().muted),
        maxLines: fixed(1),
      }),
    ),
  );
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
    readonly isFirst: Accessor<boolean>;
    readonly isLast: Accessor<boolean>;
    readonly rowWidth: Accessor<number>;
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

  const coverW = computed(() => (props.tiny() ? 72 : 88));
  const coverH = computed(() => (props.tiny() ? 40 : 50));
  const numW = computed(() => (props.tiny() ? 22 : 28));
  const slotHeight = EPISODE_ROW_HEIGHT + 1;

  const coverBorderColor = computed(() => resolveCoverHairlineBorder(props.palette()));
  const coverFrame = createCoverFrame(scope);
  const coverDecorSpec = computed<CoverOverlayDecorSpec>(() => ({
    borderColor: coverBorderColor(),
  }));

  bindCoverDecorSpec(
    scope,
    () => {
      const ep = props.episode();
      return [`collection:${ep.index}:${ep.mediaKey}`, ep.mediaKey, ep.coverAsset];
    },
    coverDecorSpec,
    () => ({ width: coverW(), height: coverH(), radius: 10 }),
  );

  const wrapperVisual = (): VisualSpec =>
    buildGroupedCardSliceVisual(
      props.palette(),
      props.rowWidth(),
      slotHeight,
      EPISODE_GROUP_RADIUS,
      props.isFirst(),
      props.isLast(),
    );

  const rowVisual = (): VisualSpec => {
    const p = props.palette();
    const hovered = !props.reduced() && rowInteractive.hovered();
    const pressed = rowInteractive.pressed();
    return {
      shape: { kind: 'SelfRRect', radius: 10 },
      hit: HitMode.Auto,
      ...(hovered || pressed
        ? {
            underlay: [
              {
                op: 'shape',
                geometry: { kind: 'SelfRRect', radius: 10, inset: 2 },
                paint: { color: color4f(p.hover), antiAlias: true },
              },
            ],
          }
        : {}),
      ...(pressed ? { layer: { opacity: 0.86 } } : {}),
    };
  };

  return LimNode(
    {
      style: computed<TaffyStyle>(() => ({
        display: t.Display.Flex,
        flexDirection: t.FlexDirection.Column,
        flexShrink: 0,
        size: {
          width: t.Dimension.length(props.rowWidth()),
          height: t.Dimension.length(slotHeight),
        },
        padding: {
          left: t.LengthPercentage.length(1),
          right: t.LengthPercentage.length(1),
          top: t.LengthPercentage.length(props.isFirst() ? 1 : 0),
          bottom: t.LengthPercentage.length(1),
        },
      })),
      visual: wrapperVisual,
    },
    LimNode(
      {
        style: computed<TaffyStyle>(() => ({
          display: t.Display.Flex,
          flexDirection: t.FlexDirection.Row,
          alignItems: t.AlignItems.Center,
          flexGrow: 1,
          flexShrink: 1,
          size: { width: t.Dimension.percent(1) },
          padding: {
            left: t.LengthPercentage.length(props.tiny() ? 12 : 16),
            right: t.LengthPercentage.length(props.tiny() ? 6 : 10),
            top: t.LengthPercentage.length(9),
            bottom: t.LengthPercentage.length(9),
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
      LimNode(
        {
          style: computed<TaffyStyle>(() => ({
            display: t.Display.Flex,
            position: t.Position.Relative,
            flexShrink: 0,
            size: {
              width: t.Dimension.length(coverW()),
              height: t.Dimension.length(coverH()),
            },
          })),
          visual: fixed<VisualSpec>({
            shape: { kind: 'SelfRRect', radius: 10 },
            ...coverFrame.visual,
            clip: ClipScope.ContentAndChildren,
            hit: HitMode.IgnoreSubtree,
          }),
        },
        Image(scope, {
          assetKey: () => props.episode().coverAsset,
          mediaKey: () => props.episode().mediaKey,
          mediaTitle: () => props.episode().title,
          mediaInstanceKey: () => `collection:${props.episode().index}:${props.episode().mediaKey}`,
          role: fixed('cover'),
          width: coverW,
          height: coverH,
          radius: fixed(10),
          fit: fixed('cover'),
          visibilitySlot: coverFrame.visibilitySlot,
        }),
        CoverOverlayDecor(scope, {
          width: coverW,
          height: coverH,
          radius: fixed(10),
          spec: coverDecorSpec,
          palette: props.palette,
        }),
      ),
      Column(
        scope,
        {
          gap: 3,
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
        when: () => props.episode().canOpenMenu && rowInteractive.hovered(),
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
    const safe = props.safeInsets?.();
    const rightPad = Math.max(0, props.width() - f.x - f.width, safe?.right ?? 0);
    return {
      left: Math.max(0, f.x, safe?.left ?? 0),
      right: rightPad,
      top: Math.max(0, f.y, safe?.top ?? 0),
      bottom: Math.max(0, f.bottom, safe?.bottom ?? 0) + 20,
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
  let lastResetToken = readResetToken(untrack(props.store.data));
  const initialScrollOffset = readInitialScrollY(untrack(props.store.data));

  watch(
    scope,
    () => readResetToken(props.store.data()),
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
            padding: { bottom: SPACING.lg },
            shrink: 0,
            visual: fixed({ hit: HitMode.PassThroughSelf }),
          },
          Show({
            when: () => props.store.data()?.profile ?? null,
            children: (profileScope) =>
              ProfileHeaderCard(profileScope, {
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
          }),
          FilterPills<CollectionSpaceTab>(headerScope, {
            items: () => COLLECTION_SPACE_TABS,
            activeId: () => 'collections',
            onSelect: (tab) => {
              if (tab === 'collections') {
                props.store.back();
                return;
              }
              const mid = untrack(props.store.data)?.mid.trim() ?? '';
              if (mid.length > 0 && mid !== '0') {
                props.store.openAuthor(mid);
              } else {
                props.store.back();
              }
            },
            height: untrack(props.coarse) || untrack(isNarrow) ? HIT_TARGET_MIN : 36,
            width: contentWidth,
            palette,
            interactions: props.interactions,
            reduced: props.reduced,
          }),
          Row(
            headerScope,
            {
              width: contentWidth,
              align: 'center',
              visual: fixed({ hit: HitMode.PassThroughSelf }),
            },
            CollectionBackPill(headerScope, {
              visualHeight: () => (isNarrow() || props.coarse() ? HIT_TARGET_MIN : 36),
              palette,
              reduced: props.reduced,
              interactions: props.interactions,
              onClick: () => props.store.back(),
            }),
          ),
          Card(
            headerScope,
            {
              palette,
              radius: EPISODE_GROUP_RADIUS,
              outlined: true,
              padding: () => ({
                top: 19,
                bottom: 19,
                left: isNarrow() ? 16 : 21,
                right: isNarrow() ? 16 : 21,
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
          isFirst: () => idxAcc() === 0,
          isLast: () => idxAcc() + 1 >= episodes().length,
          rowWidth: contentWidth,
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
    frame: () => resolveCollectionFrame(ctx.address()),
    safeInsets: () => resolveWindowSafeInsets(ctx.address()),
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
