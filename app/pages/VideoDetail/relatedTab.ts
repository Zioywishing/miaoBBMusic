/**
 * Related videos recommendation tab (`RelatedTab`).
 *
 * `0.4.0` parity (`6d8dfca:src/watch.rs:2691-2830`):
 * - No duplicate `相关推荐 + 自动连播` header bar (auto-next switch lives on the tab header right end).
 * - Compact horizontal left-thumbnail (`128×72` / `140×79` 16:9 cover with duration badge,
 *   `mediaKey`, and `coverDecor`) + right-text (2-line title + author + play count) rows.
 * - Loading skeletons, `<RetryState>` failure recovery, `<EmptyState>`, and `feedMenu` context menu.
 */

import {
  ClipScope,
  HitMode,
  taffy,
  type NodeHandle,
  type TaffyStyle,
  type VisualSpec,
} from '@lim/ui-core';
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
import { A11yRole, useInteractive, type InteractionRegistry } from '@lim/signals-widgets';
import {
  Column,
  EmptyState,
  Image,
  RetryState,
  Row,
  Skeleton,
  Text,
  VirtualList,
  type VirtualListExternalScroll,
} from '../../components';
import {
  CoverOverlayDecor,
  createCoverFrame,
  resolveCoverHairlineBorder,
  type CoverOverlayDecorSpec,
} from '../../components/CoverOverlayDecor';
import type { LoadFailure } from '../../contracts/loadFailure';
import type { WatchRelatedItem } from '../../contracts/watch';
import { measureAnchorBox } from '../../native/measureAnchor';
import { bindCoverDecorSpec } from '../../native/mediaImage';
import type { TsOverlayStore } from '../../stores/overlay';
import type { WatchStore } from '../../stores/watch';
import { RADIUS, SPACING, TYPOGRAPHY, color4f, type ThemePalette } from '../../theme/tokens';
import { formatDurationMs, formatPlayCount } from '../../utils/format';

export interface RelatedTabProps {
  readonly store: WatchStore;
  readonly overlay: TsOverlayStore;
  readonly width: Accessor<number>;
  readonly height: Accessor<number>;
  readonly paddingX: Accessor<number>;
  readonly coarse: Accessor<boolean>;
  readonly primary: boolean;
  readonly palette: Accessor<ThemePalette>;
  readonly reduced: Accessor<boolean>;
  readonly interactions: InteractionRegistry;
  readonly externalScroll?: VirtualListExternalScroll | undefined;
  readonly onScrollOffsetChange?: ((offsetY: number) => void) | undefined;
}

const SKELETON_ROWS = [0, 1, 2, 3, 4] as const;

const RELATED_FAILURE: LoadFailure = Object.freeze({
  phase: 'initial',
  message: '相关推荐加载失败，请稍后重试',
  retryable: true,
});

function RelatedSkeletonList(
  scope: Scope,
  coverW: Accessor<number>,
  coverH: Accessor<number>,
  palette: Accessor<ThemePalette>,
): LimChild {
  return Column(
    scope,
    {
      width: '100%',
      gap: 12,
      padding: { top: SPACING.sm, bottom: SPACING.md },
      visual: fixed({ hit: HitMode.IgnoreSubtree }),
    },
    ...SKELETON_ROWS.map(() =>
      Row(
        scope,
        { width: '100%', align: 'start', gap: 10 },
        Skeleton(scope, {
          width: coverW,
          height: coverH,
          radius: fixed(RADIUS.thumb),
          color: () => color4f(palette().soft),
        }),
        Column(
          scope,
          { grow: 1, shrink: 1, minWidth: 0, gap: 6, padding: { top: 2 } },
          Skeleton(scope, {
            width: fixed('100%'),
            height: fixed(13),
            radius: fixed(6),
            color: () => color4f(palette().soft),
          }),
          Skeleton(scope, {
            width: fixed(140),
            height: fixed(13),
            radius: fixed(6),
            color: () => color4f(palette().soft),
          }),
          Skeleton(scope, {
            width: fixed(108),
            height: fixed(11),
            radius: fixed(5.5),
            color: () => color4f(palette().soft),
          }),
        ),
      ),
    ),
  );
}

function RelatedHorizontalRow(
  scope: Scope,
  props: {
    readonly item: Accessor<WatchRelatedItem>;
    readonly coverW: Accessor<number>;
    readonly coverH: Accessor<number>;
    readonly palette: Accessor<ThemePalette>;
    readonly reduced: Accessor<boolean>;
    readonly interactions: InteractionRegistry;
    readonly onOpen: () => void;
    readonly onOpenAuthor: () => void;
    readonly onContextMenu: (anchor: readonly [number, number, number, number]) => void;
  },
): LimChild {
  const t = taffy();
  let rowRef: NodeHandle | null = null;

  const durationText = computed(() => {
    const ms = props.item().durationMs;
    return ms > 0 ? formatDurationMs(ms) : '';
  });

  const coverFrame = createCoverFrame(scope);
  const coverDecorSpec = computed<CoverOverlayDecorSpec>(() => {
    const dur = durationText();
    return {
      ...(dur.length > 0 ? { durationText: dur, rightText: dur } : {}),
      badgeInset: 5,
      badgeRadius: 5,
      badgeFontSize: 11,
      borderColor: resolveCoverHairlineBorder(props.palette()),
    };
  });

  bindCoverDecorSpec(
    scope,
    () => {
      const cur = props.item();
      return [`related:${cur.index}:${cur.videoId}`, cur.videoId, cur.coverAsset];
    },
    coverDecorSpec,
    () => ({ width: props.coverW(), height: props.coverH(), radius: RADIUS.thumb }),
  );

  let cancelledByScroll = false;
  const rowInteractive = useInteractive(scope, props.interactions, {
    onClick: () => props.onOpen(),
    onLongPress: (ptr) => {
      if (cancelledByScroll) return;
      props.onContextMenu(
        measureAnchorBox(rowRef, ptr, { fallbackWidth: 240, fallbackHeight: 84 }),
      );
    },
    onContextMenu: (h, ptr) => {
      props.onContextMenu(
        measureAnchorBox(h ?? rowRef, ptr, { fallbackWidth: 240, fallbackHeight: 84 }),
      );
    },
    onPressChange: (pressed, detail) => {
      if (pressed) {
        cancelledByScroll = false;
      } else if (detail?.reason === 'scroll' || detail?.reason === 'cancel') {
        cancelledByScroll = true;
      }
    },
    trackPress: true,
    trackHover: true,
    pressInScroll: true,
    a11y: () => ({
      role: A11yRole.Button,
      label: `${props.item().title} ${props.item().authorName}`.trim(),
    }),
  });

  const authorInteractive = useInteractive(scope, props.interactions, {
    onClick: () => props.onOpenAuthor(),
    trackPress: true,
    trackHover: true,
    pressInScroll: true,
    a11y: () => ({
      role: A11yRole.Button,
      label: props.item().authorName ? `作者 ${props.item().authorName}` : '作者',
    }),
  });

  const viewsText = computed(() => {
    const views = props.item().viewCount;
    return views > 0 ? formatPlayCount(views, { withUnit: true }) : '';
  });

  return LimNode(
    {
      style: computed<TaffyStyle>(() => ({
        display: t.Display.Flex,
        flexDirection: t.FlexDirection.Row,
        alignItems: t.AlignItems.FlexStart,
        gap: { width: t.LengthPercentage.length(10) },
        padding: {
          top: t.LengthPercentage.length(6),
          bottom: t.LengthPercentage.length(6),
        },
        size: {
          width: t.Dimension.percent(1),
          height: t.Dimension.length(props.coverH() + 12),
        },
      })),
      visual: (): VisualSpec => {
        const hovered = !props.reduced() && rowInteractive.hovered();
        const pressed = rowInteractive.pressed();
        return {
          hit: HitMode.Auto,
          shape: { kind: 'SelfRRect', radius: 10 },
          ...(hovered
            ? {
                underlay: [
                  { op: 'shape', paint: { color: color4f(props.palette().soft), antiAlias: true } },
                ],
              }
            : {}),
          ...(pressed ? { layer: { opacity: 0.78 } } : {}),
        };
      },
      attach: rowInteractive.attach,
      onMountNode: (h) => {
        rowRef = h;
      },
      onUnmountNode: () => {
        rowRef = null;
      },
    },
    // Left 16:9 thumbnail with duration badge & transition anchor
    LimNode(
      {
        style: computed<TaffyStyle>(() => ({
          position: t.Position.Relative,
          flexShrink: 0,
          size: {
            width: t.Dimension.length(props.coverW()),
            height: t.Dimension.length(props.coverH()),
          },
        })),
        visual: fixed<VisualSpec>({
          shape: { kind: 'SelfRRect', radius: RADIUS.thumb },
          clip: ClipScope.ContentAndChildren,
          hit: HitMode.IgnoreSubtree,
          ...coverFrame.visual,
        }),
      },
      Image(scope, {
        visibilitySlot: coverFrame.visibilitySlot,
        assetKey: () => props.item().coverAsset,
        role: fixed('cover'),
        width: props.coverW,
        height: props.coverH,
        radius: fixed(RADIUS.thumb),
        fit: fixed('cover'),
        mediaKey: () => props.item().videoId,
        mediaTitle: () => props.item().title,
        mediaInstanceKey: () => `related:${props.item().index}:${props.item().videoId}`,
      }),
      CoverOverlayDecor(scope, {
        width: props.coverW,
        height: props.coverH,
        radius: fixed(RADIUS.thumb),
        spec: coverDecorSpec,
        palette: props.palette,
      }),
    ),
    // Right text column: 2-line title + author + play count
    Column(
      scope,
      {
        grow: 1,
        shrink: 1,
        minWidth: 0,
        justify: 'between',
        gap: 4,
        style: computed<TaffyStyle>(() => ({
          minSize: { height: t.Dimension.length(props.coverH()) },
        })),
        visual: fixed({ hit: HitMode.PassThroughSelf }),
      },
      Text(scope, {
        text: () => props.item().title,
        fontSize: fixed(TYPOGRAPHY.caption),
        fontWeight: fixed(500),
        lineHeight: fixed(13 * 1.42),
        maxLines: fixed(2),
        ellipsis: fixed(true),
        color: () => color4f(props.palette().ink),
        style: fixed({
          flexShrink: 1,
          minSize: { width: t.Dimension.length(0) },
        }),
      }),
      Row(
        scope,
        {
          width: '100%',
          align: 'center',
          gap: 4,
          visual: fixed({ hit: HitMode.PassThroughSelf }),
        },
        Show({
          when: () => (props.item().authorName.length > 0 ? props.item().authorName : null),
          children: (aScope, authorName) =>
            LimNode(
              {
                style: fixed<TaffyStyle>({
                  flexShrink: 1,
                  minSize: { width: t.Dimension.length(0) },
                }),
                visual: () => ({
                  hit: props.item().authorMid.length > 0 ? HitMode.Auto : HitMode.IgnoreSubtree,
                }),
                attach: authorInteractive.attach,
              },
              Text(aScope, {
                text: authorName,
                fontSize: fixed(TYPOGRAPHY.micro),
                maxLines: fixed(1),
                ellipsis: fixed(true),
                color: () =>
                  color4f(
                    !props.reduced() && authorInteractive.hovered()
                      ? props.palette().ink
                      : props.palette().muted,
                  ),
              }),
            ),
        }),
        Show({
          when: () => (viewsText().length > 0 ? viewsText() : null),
          children: (vScope, viewsAcc) =>
            Text(vScope, {
              text: () => (props.item().authorName.length > 0 ? `· ${viewsAcc()}` : viewsAcc()),
              fontSize: fixed(TYPOGRAPHY.micro),
              maxLines: fixed(1),
              color: () => color4f(props.palette().muted),
              style: fixed({ flexShrink: 0 }),
            }),
        }),
      ),
    ),
  );
}

export function RelatedTab(scope: Scope, props: RelatedTabProps): LimChild {
  const proj = props.store.projection;
  const related = computed(() => proj()?.related ?? null);
  const items = computed<readonly WatchRelatedItem[]>(() => related()?.items ?? []);
  const isLoading = computed(() => related()?.loading === true && items().length === 0);
  const isFailed = computed(() => related()?.failed === true && items().length === 0);
  const failure = computed<LoadFailure | null>(() => (isFailed() ? RELATED_FAILURE : null));

  const coverW = computed(() => (props.width() >= 400 ? 140 : 128));
  const coverH = computed(() => Math.round((coverW() * 9) / 16));
  const rowHeight = computed(() => coverH() + 12);

  const isEmbedded = props.externalScroll !== undefined;

  return Column(
    scope,
    {
      width: '100%',
      ...(isEmbedded ? { shrink: 0 } : { height: props.height }),
      visual: fixed({ hit: HitMode.PassThroughSelf }),
    },
    Show({
      when: isLoading,
      fallback: () =>
        Show({
          when: isFailed,
          fallback: () =>
            Show({
              when: () => items().length > 0,
              fallback: (emptyScope) =>
                EmptyState(emptyScope, {
                  icon: fixed('film'),
                  title: fixed('暂无相关推荐'),
                  palette: props.palette,
                  interactions: props.interactions,
                  reduced: props.reduced,
                }),
              children: (listScope) =>
                VirtualList<WatchRelatedItem>(listScope, {
                  primary: isEmbedded ? false : props.primary,
                  ...(props.externalScroll !== undefined
                    ? { externalScroll: props.externalScroll }
                    : {}),
                  items,
                  keyOf: (item) => `rel:${item.index}:${item.videoId}`,
                  fixedItemHeight: rowHeight,
                  gap: 4,
                  overscan: 4,
                  viewportHeight: props.height,
                  initialOffset: isEmbedded ? 0 : props.store.getTabScrollOffset('related'),
                  onScrollOffsetChange: isEmbedded
                    ? undefined
                    : (y) => {
                        props.store.setTabScrollOffset('related', y);
                        props.onScrollOffsetChange?.(y);
                      },
                  padding: () => ({
                    left: props.paddingX(),
                    right: props.paddingX(),
                    top: SPACING.xs,
                    bottom: SPACING.xxl,
                  }),
                  renderItem: (rowScope, itemAcc) =>
                    RelatedHorizontalRow(rowScope, {
                      item: itemAcc,
                      coverW,
                      coverH,
                      palette: props.palette,
                      reduced: props.reduced,
                      interactions: props.interactions,
                      onOpen: () => props.store.openRelated(untrack(itemAcc).index),
                      onOpenAuthor: () => {
                        const mid = untrack(itemAcc).authorMid;
                        if (mid.length > 0) props.store.openRelatedAuthor(mid);
                      },
                      onContextMenu: (anchor) => {
                        props.store.openRelatedCardMenu(untrack(itemAcc), anchor, props.overlay);
                      },
                    }),
                }),
            }),
          children: (failScope) =>
            Column(
              failScope,
              {
                width: '100%',
                padding: () => ({
                  left: props.paddingX(),
                  right: props.paddingX(),
                  top: SPACING.lg,
                }),
              },
              RetryState(failScope, {
                failure,
                onRetry: () => props.store.retryRelated(),
                palette: props.palette,
                interactions: props.interactions,
                reduced: props.reduced,
              }),
            ),
        }),
      children: (skScope) =>
        Column(
          skScope,
          { width: '100%', padding: () => ({ left: props.paddingX(), right: props.paddingX() }) },
          RelatedSkeletonList(skScope, coverW, coverH, props.palette),
        ),
    }),
  );
}
