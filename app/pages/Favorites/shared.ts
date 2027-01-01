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
  type Color4f,
  type DrawOp,
  type NodeHandle,
  type NodeShape,
  type TaffyStyle,
  type Track,
  type VisualSpec,
} from '@lim/ui-core';
import { A11yRole, useInteractive, type InteractionRegistry } from '@lim/signals-widgets';
import {
  Button,
  Card,
  Column,
  CoverOverlayBadge,
  EmptyState,
  Flex,
  Grid,
  Icon,
  IconActionButton,
  Image,
  ProgressBar,
  Row,
  ScrollView,
  Skeleton,
  Tabs,
  Text,
  type SpacingInput,
  type TabItem,
  type VirtualListController,
} from '../../components';
import type { LoadFailure } from '../../contracts/loadFailure';
import type { PageFrame } from '../../contracts/page';
import type { PageInput } from '../../contracts/sections';
import { measureAnchorBox } from '../../native/measureAnchor';
import type { MediaCoverDecorSpec } from '../../native/mediaImage';
import { createTactileScale } from '../../native/motion';
import type { AnchorBoxTuple } from '../../native/uiIntents';
import type {
  FavoritesFolderCardItem,
  FavoritesFolderScope,
  FavoritesPgcTabOption,
  FavoritesStore,
  FavoritesTopTabId,
  FavoritesVideoItem,
} from '../../stores/favorites';
import { SCALE } from '../../theme/motion';
import {
  HIT_TARGET_MIN,
  NARROW_BREAKPOINT,
  RADIUS,
  WIDE_BREAKPOINT,
  color4f,
  edgeMargin,
  type ThemePalette,
} from '../../theme/tokens';
import { chunkIntoRows, quantizeDp } from '../../utils/collections';

export const FAVORITES_MAX_WIDTH = 1248;
export const FAVORITES_TOP_TABS_HEIGHT = 44;
export const FAVORITES_MOBILE_BREAKPOINT = 600;
export const FAVORITES_SMALL_BREAKPOINT = 360;
export const FAVORITES_CLOUD_RAIL_WIDTH = 264;
export const FAVORITES_PICKER_MAX_WIDTH = 448;
export const FAVORITES_VIDEO_SKELETON_COUNT = 6;
export const FAVORITES_FOLDER_SKELETON_COUNT = 4;

export const FAVORITES_VIDEO_ASPECT_RATIO = 9 / 16;
export const FAVORITES_RAIL_GAP = 24;
export const FAVORITES_TOP_TABS_TOTAL_HEIGHT = FAVORITES_TOP_TABS_HEIGHT + 16;
export const FAVORITES_FOLDER_SKELETON_INDICES = [0, 1, 2, 3] as const;

export interface FavoritesContentGeometry {
  readonly contentWidth: number;
  readonly paddingLeft: number;
  readonly paddingRight: number;
  readonly paddingTop: number;
  readonly paddingBottom: number;
}

export interface FavoritesBranchSharedProps {
  readonly width: Accessor<number>;
  readonly viewportHeight: Accessor<number>;
  readonly geometry: Accessor<FavoritesContentGeometry>;
  readonly contentWidth: Accessor<number>;
  readonly pagePadding: Accessor<SpacingInput>;
  readonly splitBodyHeight: Accessor<number>;
  readonly isWide: Accessor<boolean>;
  readonly isMobile: Accessor<boolean>;
  readonly ctlHeight: Accessor<number>;
  readonly palette: Accessor<ThemePalette>;
  readonly reduced: Accessor<boolean>;
  readonly store: FavoritesStore;
  readonly interactions: InteractionRegistry;
  readonly initialFailure: Accessor<LoadFailure | null>;
  readonly refreshFailure: Accessor<LoadFailure | null>;
  readonly appendFailure: Accessor<LoadFailure | null>;
  readonly renderTopTabs: () => LimChild;
  readonly onListController?: ((ctrl: VirtualListController) => void) | undefined;
}

export interface PgcViewProps {
  readonly width: Accessor<number>;
  readonly viewportHeight: Accessor<number>;
  readonly contentWidth: Accessor<number>;
  readonly pagePadding: Accessor<SpacingInput>;
  readonly palette: Accessor<ThemePalette>;
  readonly reduced: Accessor<boolean>;
  readonly store: FavoritesStore;
  readonly interactions: InteractionRegistry;
  readonly topHeader?: ((scope: Scope) => LimChild) | undefined;
  readonly onListController?: ((ctrl: VirtualListController) => void) | undefined;
}

export interface VideoRowSlice {
  readonly key: string;
  readonly skeleton: boolean;
  readonly items: readonly FavoritesVideoItem[];
  readonly skeletonSlots: readonly number[];
}

export function computeFavoritesContentGeometry(
  width: number,
  frame: PageFrame,
): FavoritesContentGeometry {
  const contentWidth = Math.max(1, Math.min(frame.width, FAVORITES_MAX_WIDTH));
  const paddingLeft = Math.max(0, frame.x + (frame.width - contentWidth) * 0.5);
  const paddingRight = Math.max(0, width - paddingLeft - contentWidth);
  return {
    contentWidth,
    paddingLeft,
    paddingRight,
    paddingTop: frame.y,
    paddingBottom: frame.bottom + 24,
  };
}

export function computeLocalRailWidth(contentWidth: number): number {
  return Math.max(180, Math.min(256, contentWidth * 0.28));
}

export function computeFavoritesControlHeight(viewportWidth: number, coarse: boolean): number {
  return viewportWidth <= FAVORITES_MOBILE_BREAKPOINT || coarse ? HIT_TARGET_MIN : 36;
}

export function computeVideoGridColumns(areaWidth: number, viewportWidth: number): number {
  if (viewportWidth <= FAVORITES_MOBILE_BREAKPOINT) return 1;
  return Math.max(1, Math.floor((areaWidth + 16) / 232));
}

export function computeVideoRowHeight(areaWidth: number, viewportWidth: number): number {
  if (viewportWidth <= FAVORITES_MOBILE_BREAKPOINT) {
    const small = viewportWidth <= FAVORITES_SMALL_BREAKPOINT;
    const coverW = Math.min(areaWidth, small ? 104 : 120);
    const coverH = quantizeDp(coverW * FAVORITES_VIDEO_ASPECT_RATIO);
    return Math.ceil(Math.max(coverH, 76));
  }
  const cols = computeVideoGridColumns(areaWidth, viewportWidth);
  const cellW = Math.max(1, (areaWidth - 16 * (cols - 1)) / cols);
  const coverH = quantizeDp(cellW * FAVORITES_VIDEO_ASPECT_RATIO);
  return Math.ceil(coverH + 78);
}

interface TrackSizingWithMinmax {
  minmax?(min: Track, max: Track): Track;
}

export function makeSplitGridTracks(railWidth: number): readonly Track[] {
  const t = taffy();
  const ts = t.TrackSizing as typeof t.TrackSizing & TrackSizingWithMinmax;
  const detailTrack =
    typeof ts.minmax === 'function'
      ? ts.minmax(t.TrackSizing.length(0), t.TrackSizing.fr(1))
      : t.TrackSizing.fr(1);
  return [t.TrackSizing.length(railWidth), detailTrack];
}

export function resolveInnerBorderColor(palette: ThemePalette): Color4f {
  return palette.dark ? color4f('#ffffff', 20 / 255) : color4f('#0f172a', 20 / 255);
}

export function readFavoritesFrame(address: PageInput): PageFrame {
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
  const limit = address.w < WIDE_BREAKPOINT ? available : Math.min(available, FAVORITES_MAX_WIDTH);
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

export function buildVideoRowSlices(
  videos: readonly FavoritesVideoItem[],
  loading: boolean,
  columns: number,
  prefix: string,
): readonly VideoRowSlice[] {
  const cols = Math.max(1, columns);
  if (loading && videos.length === 0) {
    const rows: VideoRowSlice[] = [];
    for (let i = 0; i < FAVORITES_VIDEO_SKELETON_COUNT; i += cols) {
      const count = Math.min(cols, FAVORITES_VIDEO_SKELETON_COUNT - i);
      rows.push({
        key: `${prefix}-skel-${i}-${cols}`,
        skeleton: true,
        items: [],
        skeletonSlots: Array.from({ length: count }, (_, off) => i + off),
      });
    }
    return rows;
  }
  if (videos.length === 0) return [];
  return chunkIntoRows(videos, cols).map((slice) => ({
    key: `${prefix}-row-${slice.map((v) => v.id || v.index).join(',')}`,
    skeleton: false,
    items: slice,
    skeletonSlots: [],
  }));
}

// ---------------------------------------------------------------------------
// PGC Tab Option Helpers
// ---------------------------------------------------------------------------

export function pgcOptionId(opt: FavoritesPgcTabOption, index?: number): string {
  if (opt.tab === 'timeline') {
    if (opt.date !== undefined && opt.date.length > 0) {
      return `timeline:${opt.timelineType ?? 1}:${opt.date}`;
    }
    if (opt.timelineType !== undefined) {
      return `timeline:type:${opt.timelineType}`;
    }
    return `timeline:${index ?? opt.label}`;
  }
  if (opt.followStatus !== undefined) {
    return `pgc:${opt.followType ?? 1}:status:${opt.followStatus}`;
  }
  return `pgc:kind:${opt.followType ?? (index !== undefined ? index + 1 : opt.label)}`;
}

export function pgcOptionsToTabItems(
  options: readonly FavoritesPgcTabOption[],
): readonly TabItem[] {
  return options.map((opt, idx) => ({
    id: pgcOptionId(opt, idx),
    label: opt.label,
  }));
}

export function activePgcOptionId(options: readonly FavoritesPgcTabOption[]): string {
  for (let i = 0; i < options.length; i++) {
    const opt = options[i]!;
    if (opt.active) return pgcOptionId(opt, i);
  }
  return options.length > 0 ? pgcOptionId(options[0]!, 0) : '';
}

export function findPgcOptionById(
  options: readonly FavoritesPgcTabOption[],
  id: string,
): FavoritesPgcTabOption | undefined {
  for (let i = 0; i < options.length; i++) {
    const opt = options[i]!;
    if (pgcOptionId(opt, i) === id) return opt;
  }
  return undefined;
}

// ---------------------------------------------------------------------------
// Shared Top Tabs & Login Gate
// ---------------------------------------------------------------------------

export interface FavoritesTopTabsProps {
  readonly contentWidth: Accessor<number>;
  readonly isMobile: Accessor<boolean>;
  readonly topTabItems: Accessor<readonly TabItem<FavoritesTopTabId>[]>;
  readonly palette: Accessor<ThemePalette>;
  readonly reduced: Accessor<boolean>;
  readonly interactions: InteractionRegistry;
  readonly store: FavoritesStore;
}

export function FavoritesTopTabs(props: FavoritesTopTabsProps): LimChild {
  return Show({
    when: () => !props.store.organize() && props.topTabItems().length > 0,
    children: (tabsScope) =>
      Column(
        tabsScope,
        { width: props.contentWidth, shrink: 0, padding: { bottom: 16 } },
        Tabs(tabsScope, {
          items: props.topTabItems,
          activeId: props.store.activeTopTab,
          onSelect: (id) => props.store.switchTopTab(id),
          variant: 'underline',
          layout: 'compact',
          fontSize: 15,
          height: FAVORITES_TOP_TABS_HEIGHT,
          width: props.contentWidth,
          palette: props.palette,
          interactions: props.interactions,
          reduced: props.reduced,
        }),
      ),
  });
}

export function FavoritesGateBranch(
  branchScope: Scope,
  props: Pick<
    FavoritesBranchSharedProps,
    | 'width'
    | 'viewportHeight'
    | 'geometry'
    | 'contentWidth'
    | 'palette'
    | 'reduced'
    | 'store'
    | 'interactions'
    | 'renderTopTabs'
  >,
): LimChild {
  const t = taffy();
  return ScrollView(
    branchScope,
    {
      axes: 'vertical',
      primary: true,
      width: props.width,
      height: props.viewportHeight,
      contentStyle: () => {
        const g = props.geometry();
        return {
          padding: {
            top: t.LengthPercentage.length(g.paddingTop),
            right: t.LengthPercentage.length(g.paddingRight),
            bottom: t.LengthPercentage.length(g.paddingBottom),
            left: t.LengthPercentage.length(g.paddingLeft),
          },
        };
      },
    },
    props.renderTopTabs(),
    Column(
      branchScope,
      { width: props.contentWidth, align: 'center', padding: { top: 24 } },
      Card(
        branchScope,
        {
          palette: props.palette,
          width: () => Math.min(props.contentWidth(), FAVORITES_PICKER_MAX_WIDTH),
          radius: fixed(16),
          background: () => props.palette().surface,
        },
        EmptyState(branchScope, {
          icon: () => props.store.gate()?.icon ?? 'cloud',
          title: () => props.store.gate()?.title ?? '未登录 B 站账号',
          description: () => props.store.gate()?.hint ?? '',
          actionLabel: () => props.store.gate()?.buttonLabel ?? '去登录',
          onAction: () => props.store.goLogin(),
          palette: props.palette,
          interactions: props.interactions,
          reduced: props.reduced,
        }),
      ),
    ),
  );
}

// ---------------------------------------------------------------------------
// Queue Bar (Play All + Enqueue All + Detail Menu Trigger)
// ---------------------------------------------------------------------------

export interface QueueBarProps {
  readonly loading: Accessor<boolean>;
  readonly queueVisible: Accessor<boolean>;
  readonly playable: Accessor<boolean>;
  readonly pending: Accessor<boolean>;
  readonly hasMenu: Accessor<boolean>;
  readonly ctlHeight: Accessor<number>;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly reduced: Accessor<boolean>;
  readonly onPlayAll: () => void;
  readonly onEnqueueAll: () => void;
  readonly onMenu: (anchor: AnchorBoxTuple) => void;
}

export function QueueBarView(_scope: Scope, props: QueueBarProps): LimChild {
  const t = taffy();
  const disabledQueue = computed(() => !props.playable() || props.pending());

  return Show({
    when: props.loading,
    fallback: (barScope) =>
      Row(
        barScope,
        { align: 'center', gap: 7.2, wrap: true, shrink: 0 },
        Show({
          when: props.queueVisible,
          children: (qScope) =>
            Row(
              qScope,
              { align: 'center', gap: 7.2, shrink: 0 },
              Button(qScope, {
                variant: 'primary',
                icon: fixed('play'),
                iconSize: fixed(14.4),
                label: fixed('播放全部'),
                fontSize: fixed(13),
                fontWeight: fixed(550),
                minHitHeight: HIT_TARGET_MIN,
                visualHeight: props.ctlHeight,
                disabled: disabledQueue,
                palette: props.palette,
                interactions: props.interactions,
                reduced: props.reduced,
                onClick: props.onPlayAll,
                pressInScroll: true,
                style: fixed({
                  padding: {
                    left: t.LengthPercentage.length(15),
                    right: t.LengthPercentage.length(15),
                    top: t.LengthPercentage.length(0),
                    bottom: t.LengthPercentage.length(0),
                  },
                }),
              }),
              Button(qScope, {
                variant: 'ghost',
                icon: fixed('list-plus'),
                iconSize: fixed(14.4),
                label: fixed('加入队列'),
                fontSize: fixed(13),
                fontWeight: fixed(500),
                color: () => props.palette().secondary,
                minHitHeight: HIT_TARGET_MIN,
                visualHeight: props.ctlHeight,
                disabled: disabledQueue,
                palette: props.palette,
                interactions: props.interactions,
                reduced: props.reduced,
                onClick: props.onEnqueueAll,
                pressInScroll: true,
                style: fixed({
                  padding: {
                    left: t.LengthPercentage.length(12),
                    right: t.LengthPercentage.length(12),
                  },
                  gap: { width: t.LengthPercentage.length(6) },
                }),
              }),
            ),
        }),
        Show({
          when: props.hasMenu,
          children: (menuScope) =>
            IconActionButton(menuScope, {
              icon: fixed('more'),
              iconSize: fixed(17.6),
              size: fixed(HIT_TARGET_MIN),
              visualSize: props.ctlHeight,
              tone: fixed('ghost'),
              label: fixed('收藏夹更多操作'),
              palette: props.palette,
              interactions: props.interactions,
              reduced: props.reduced,
              pressInScroll: true,
              onTrigger: props.onMenu,
            }),
        }),
      ),
    children: (skelScope) =>
      Row(
        skelScope,
        { align: 'center', gap: 7.2, shrink: 0 },
        Show({
          when: props.queueVisible,
          children: (qsScope) =>
            Row(
              qsScope,
              { align: 'center', gap: 7.2, shrink: 0 },
              Skeleton(qsScope, {
                width: fixed(104),
                height: props.ctlHeight,
                radius: () => props.ctlHeight() * 0.5,
                color: () => color4f(props.palette().soft),
              }),
              Skeleton(qsScope, {
                width: fixed(96),
                height: props.ctlHeight,
                radius: () => props.ctlHeight() * 0.5,
                color: () => color4f(props.palette().soft),
              }),
            ),
        }),
        Show({
          when: props.hasMenu,
          children: (msScope) =>
            Skeleton(msScope, {
              width: props.ctlHeight,
              height: props.ctlHeight,
              radius: () => props.ctlHeight() * 0.5,
              color: () => color4f(props.palette().soft),
            }),
        }),
      ),
  });
}

// ---------------------------------------------------------------------------
// Video Tile & Skeleton (Desktop Vertical / Mobile Horizontal)
// ---------------------------------------------------------------------------

function UnavailableBadge(scope: Scope, palette: Accessor<ThemePalette>): LimChild {
  const t = taffy();

  return LimNode(
    {
      style: fixed<TaffyStyle>({
        display: t.Display.Flex,
        flexDirection: t.FlexDirection.Row,
        alignItems: t.AlignItems.Center,
        justifyContent: t.JustifyContent.Center,
        size: { height: t.Dimension.length(26.4) },
        padding: {
          left: t.LengthPercentage.length(10),
          right: t.LengthPercentage.length(10),
        },
      }),
      visual: (): VisualSpec => {
        const p = palette();
        return {
          shape: { kind: 'SelfRRect', radius: RADIUS.pill },
          hit: HitMode.IgnoreSubtree,
          underlay: [
            { op: 'shape', paint: { color: color4f(p.surface), antiAlias: true } },
            {
              op: 'shape',
              geometry: { kind: 'SelfRRect', radius: RADIUS.pill, inset: 0.5 },
              paint: { style: 'Stroke', strokeWidth: 1, color: color4f(p.strong), antiAlias: true },
            },
          ],
        };
      },
    },
    Text(scope, {
      text: fixed('已失效'),
      fontSize: fixed(12),
      color: () => color4f(palette().secondary),
      maxLines: fixed(1),
    }),
  );
}

export interface LibraryVideoTileProps {
  readonly item: Accessor<FavoritesVideoItem>;
  readonly scopeKind: FavoritesFolderScope;
  readonly cardWidth: Accessor<number>;
  readonly viewportWidth: Accessor<number>;
  readonly coarse: Accessor<boolean>;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly reduced: Accessor<boolean>;
  readonly onOpen: () => void;
  readonly onOpenAuthor: (mid: string) => void;
  readonly onMenu: (anchor: AnchorBoxTuple) => void;
  readonly onRemove: () => void;
}

export function LibraryVideoTile(scope: Scope, props: LibraryVideoTileProps): LimChild {
  const t = taffy();

  const isMobile = computed(() => props.viewportWidth() <= FAVORITES_MOBILE_BREAKPOINT);
  const isTiny = computed(() => props.viewportWidth() <= FAVORITES_SMALL_BREAKPOINT);
  const touchControls = computed(() => isMobile() || props.coarse());
  const isUnavailable = computed(() => props.item().unavailable);

  const coverWidth = computed(() =>
    isMobile() ? Math.min(props.cardWidth(), isTiny() ? 104 : 120) : Math.max(1, props.cardWidth()),
  );
  const coverHeight = computed(() => quantizeDp(coverWidth() * FAVORITES_VIDEO_ASPECT_RATIO));
  const coverRadius = computed(() => (isMobile() ? 8 : 12));
  const progressRatio = computed<number | null>(() => props.item().progress);
  const badgeBottomInset = computed(() => (progressRatio() !== null ? 9 : 6));
  const actionBtnVisualSize = computed(() => (touchControls() ? HIT_TARGET_MIN : 30));
  const coverDecor = computed<MediaCoverDecorSpec>(() => {
    const cur = props.item();
    const dur = !cur.unavailable && cur.durationText.length > 0 ? cur.durationText : '';
    const prog = progressRatio();
    return {
      ...(dur.length > 0 ? { rightText: dur } : {}),
      badgeInset: 6,
      badgeRadius: 6,
      badgeFontSize: 11,
      ...(prog !== null
        ? {
            progress: prog,
            progressColor: color4f(props.palette().accent),
            progressHeight: 3,
            progressInsetX: 0,
            progressBottom: 0,
            progressRadius: 0,
          }
        : {}),
      borderColor: resolveInnerBorderColor(props.palette()),
    };
  });

  let cardHandle: NodeHandle | null = null;
  let cancelledByScroll = false;

  const interactive = useInteractive(scope, props.interactions, {
    onClick: () => {
      const cur = props.item();
      if (!cur.unavailable && cur.canOpen) {
        props.onOpen();
      }
    },
    onContextMenu: (handle, pointer) => {
      const cur = props.item();
      if (!cur.unavailable && cur.hasMenu) {
        props.onMenu(
          measureAnchorBox(handle ?? cardHandle, pointer, {
            fallbackWidth: Math.max(1, props.cardWidth()),
            fallbackHeight: Math.max(1, coverHeight()),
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
      const cur = props.item();
      if (cancelledByScroll || cur.unavailable || !cur.hasMenu) return;
      props.onMenu(
        measureAnchorBox(cardHandle, pointer, {
          fallbackWidth: Math.max(1, props.cardWidth()),
          fallbackHeight: Math.max(1, coverHeight()),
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
        label: cur.unavailable && cur.title.length === 0 ? '已失效视频' : cur.title,
        description: cur.displayAuthor,
        disabled: cur.unavailable || !cur.canOpen,
      };
    },
  });

  const tactileScale = createTactileScale(scope, {
    width: coverWidth,
    height: coverHeight,
    pressed: () => !props.reduced() && !isUnavailable() && interactive.pressed(),
    hovered: () => !props.reduced() && !isUnavailable() && !props.coarse() && interactive.hovered(),
    reduced: props.reduced,
    pressScale: SCALE.press,
    hoverScale: SCALE.hover,
  });

  const coverBoxStyle = computed<TaffyStyle>(() => ({
    display: t.Display.Flex,
    position: t.Position.Relative,
    alignItems: t.AlignItems.Center,
    justifyContent: t.JustifyContent.Center,
    flexShrink: 0,
    size: {
      width: t.Dimension.length(coverWidth()),
      height: t.Dimension.length(coverHeight()),
    },
  }));

  const coverBoxVisual = computed<VisualSpec>(() => {
    const w = coverWidth();
    const h = coverHeight();
    const r = Math.min(coverRadius(), w * 0.5, h * 0.5);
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
                  : { kind: 'Rect', rect: { x: 0.5, y: 0.5, width: w - 1, height: h - 1 } },
              paint: {
                style: 'Stroke',
                strokeWidth: 1,
                color: resolveInnerBorderColor(props.palette()),
                antiAlias: true,
              },
            },
          ]
        : [];
    return {
      shape,
      clip: ClipScope.Children,
      hit: HitMode.IgnoreSubtree,
      transform: tactileScale.handle,
      underlay: [{ op: 'shape', paint: { color: color4f(props.palette().soft), antiAlias: true } }],
      ...(overlay.length > 0 ? { overlay } : {}),
    };
  });

  const coverNode = LimNode(
    {
      style: coverBoxStyle,
      visual: coverBoxVisual,
    },
    Show({
      when: isUnavailable,
      fallback: (imgScope) =>
        Image(imgScope, {
          assetKey: () => props.item().coverAsset,
          role: fixed('cover'),
          width: coverWidth,
          height: coverHeight,
          radius: coverRadius,
          backdrop: () => color4f(props.palette().soft),
          mediaKey: () => props.item().mediaKey,
          mediaTitle: () => props.item().title,
          mediaInstanceKey: () => {
            const cur = props.item();
            return `favorites:${props.scopeKind}:${cur.index}:${cur.mediaKey}`;
          },
          coverDecor,
        }),
      children: (unavailScope) => UnavailableBadge(unavailScope, props.palette),
    }),
    Show({
      when: () => {
        const cur = props.item();
        return !cur.unavailable && cur.durationText.length > 0 ? cur.durationText : null;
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
    Show({
      when: progressRatio,
      children: (progScope, ratio) =>
        ProgressBar(progScope, {
          progress: ratio,
          height: fixed(3),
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
  );

  const authorText = computed(() => props.item().displayAuthor);

  const statText = computed(() => {
    const cur = props.item();
    if (cur.unavailable) return '';
    if (cur.statusText.length > 0) return cur.statusText;
    if (cur.playCountText.length > 0) return cur.playCountText;
    return '';
  });

  const canClickAuthor = computed(() => {
    const cur = props.item();
    return (
      !cur.unavailable && cur.business !== 'live' && cur.canOpenAuthor && cur.authorId.length > 0
    );
  });

  const authorInteractive = useInteractive(scope, props.interactions, {
    onClick: () => {
      if (canClickAuthor()) {
        props.onOpenAuthor(props.item().authorId);
      }
    },
    trackPress: true,
    pressInScroll: true,
    a11y: () => ({
      role: A11yRole.Button,
      label: `打开 UP 主 ${authorText()}`,
      disabled: !canClickAuthor(),
    }),
  });

  const captionNode = Column(
    scope,
    {
      grow: 1,
      shrink: 1,
      minWidth: 0,
      gap: 4,
      padding: () => (isMobile() ? { top: 1 } : { top: 10 }),
    },
    Row(
      scope,
      { width: '100%', align: 'start', justify: 'between', gap: 4 },
      Text(scope, {
        text: () => {
          const cur = props.item();
          return cur.unavailable && cur.title.length === 0 ? '已失效视频' : cur.title;
        },
        fontSize: () => (isMobile() && !isUnavailable() ? 13.44 : 14),
        fontWeight: fixed(500),
        lineHeight: () => (isMobile() && !isUnavailable() ? 13.44 * 1.42 : 14 * 1.45),
        color: () => color4f(isUnavailable() ? props.palette().secondary : props.palette().ink),
        maxLines: () => (isUnavailable() && props.scopeKind === 'cloud' ? 1 : 2),
        ellipsis: fixed(true),
        style: fixed({
          flexGrow: 1,
          flexShrink: 1,
          minSize: { width: t.Dimension.length(0) },
        }),
      }),
      Show({
        when: () => isUnavailable() && props.item().canRemove,
        children: (rmScope) =>
          IconActionButton(rmScope, {
            icon: fixed('close'),
            iconSize: fixed(15.2),
            size: fixed(HIT_TARGET_MIN),
            visualSize: actionBtnVisualSize,
            tone: fixed('ghost'),
            label: () => `移除失效视频 ${props.item().title}`,
            palette: props.palette,
            interactions: props.interactions,
            reduced: props.reduced,
            pressInScroll: true,
            onClick: () => props.onRemove(),
          }),
      }),
      Show({
        when: () =>
          !isUnavailable() &&
          props.item().hasMenu &&
          !isMobile() &&
          !props.coarse() &&
          interactive.hovered(),
        children: (menuScope) =>
          IconActionButton(menuScope, {
            icon: fixed('more'),
            iconSize: fixed(16),
            size: fixed(HIT_TARGET_MIN),
            visualSize: actionBtnVisualSize,
            tone: fixed('ghost'),
            label: () => `视频更多操作 ${props.item().title}`,
            palette: props.palette,
            interactions: props.interactions,
            reduced: props.reduced,
            pressInScroll: true,
            onTrigger: props.onMenu,
          }),
      }),
    ),
    Show({
      when: () => authorText().length > 0 || statText().length > 0,
      children: (metaScope) =>
        Row(
          metaScope,
          { width: '100%', align: 'center', gap: 5 },
          Show({
            when: () => authorText().length > 0,
            children: () =>
              Show({
                when: canClickAuthor,
                fallback: (plainScope) =>
                  Text(plainScope, {
                    text: authorText,
                    fontSize: () => (isMobile() || isUnavailable() ? 12 : 13),
                    color: () => color4f(props.palette().muted),
                    maxLines: fixed(1),
                    ellipsis: fixed(true),
                    style: fixed({ flexShrink: 1, minSize: { width: t.Dimension.length(0) } }),
                  }),
                children: (linkScope) =>
                  LimNode(
                    {
                      style: fixed({
                        display: t.Display.Flex,
                        flexShrink: 1,
                        minSize: { width: t.Dimension.length(0) },
                      }),
                      visual: () => ({
                        hit: HitMode.Auto,
                        ...(authorInteractive.pressed() ? { layer: { opacity: 0.65 } } : {}),
                      }),
                      attach: authorInteractive.attach,
                    },
                    Text(linkScope, {
                      text: authorText,
                      fontSize: () => (isMobile() ? 12 : 13),
                      color: () => color4f(props.palette().muted),
                      maxLines: fixed(1),
                      ellipsis: fixed(true),
                    }),
                  ),
              }),
          }),
          Show({
            when: () => authorText().length > 0 && statText().length > 0,
            children: (dotScope) =>
              Text(dotScope, {
                text: fixed('·'),
                fontSize: () => (isMobile() ? 12 : 13),
                color: () => color4f(props.palette().tertiary),
                maxLines: fixed(1),
              }),
          }),
          Show({
            when: () => statText().length > 0,
            children: (statScope) =>
              Text(statScope, {
                text: statText,
                fontSize: () => (isMobile() ? 12 : 13),
                color: () => color4f(props.palette().muted),
                maxLines: fixed(1),
                ellipsis: fixed(true),
              }),
          }),
        ),
    }),
  );

  const rootStyle = computed<TaffyStyle>(() => ({
    display: t.Display.Flex,
    flexDirection: isMobile() ? t.FlexDirection.Row : t.FlexDirection.Column,
    alignItems: t.AlignItems.FlexStart,
    flexShrink: 0,
    gap: isMobile() ? { width: t.LengthPercentage.length(isTiny() ? 10 : 12) } : undefined,
    size: { width: t.Dimension.percent(1) },
  }));

  const rootVisual = (): VisualSpec => {
    const spec: VisualSpec = {
      hit: isUnavailable() ? HitMode.PassThroughSelf : HitMode.Auto,
    };
    if (isUnavailable()) {
      spec.layer = { opacity: 0.72 };
    }
    return spec;
  };

  return LimNode(
    {
      style: rootStyle,
      visual: rootVisual,
      attach: interactive.attach,
      onMountNode: (h) => {
        cardHandle = h;
      },
      onUnmountNode: () => {
        cardHandle = null;
      },
    },
    coverNode,
    captionNode,
  );
}

export function VideoTileSkeleton(
  scope: Scope,
  cardWidth: Accessor<number>,
  viewportWidth: Accessor<number>,
  palette: Accessor<ThemePalette>,
): LimChild {
  const isMobile = computed(() => viewportWidth() <= FAVORITES_MOBILE_BREAKPOINT);
  const isTiny = computed(() => viewportWidth() <= FAVORITES_SMALL_BREAKPOINT);
  const coverW = computed(() =>
    isMobile() ? Math.min(cardWidth(), isTiny() ? 104 : 120) : Math.max(1, cardWidth()),
  );
  const coverH = computed(() => quantizeDp(coverW() * FAVORITES_VIDEO_ASPECT_RATIO));
  const coverR = computed(() => (isMobile() ? 8 : 12));

  return Flex(
    scope,
    {
      width: '100%',
      direction: () => (isMobile() ? 'row' : 'column'),
      align: 'start',
      gap: () => (isMobile() ? (isTiny() ? 10 : 12) : 10),
      shrink: 0,
    },
    Skeleton(scope, {
      width: coverW,
      height: coverH,
      radius: coverR,
      color: () => color4f(palette().soft),
    }),
    Column(
      scope,
      { grow: 1, shrink: 1, minWidth: 0, width: () => (isMobile() ? 'auto' : '100%'), gap: 8 },
      Skeleton(scope, {
        width: fixed('100%'),
        height: fixed(14),
        radius: fixed(6),
        color: () => color4f(palette().soft),
      }),
      Skeleton(scope, {
        width: fixed(116),
        height: fixed(12),
        radius: fixed(6),
        color: () => color4f(palette().soft),
      }),
    ),
  );
}

// ---------------------------------------------------------------------------
// Mobile 2-Column Stacked Folder Card & Skeleton
// ---------------------------------------------------------------------------

export interface StackedFolderCardProps {
  readonly folder: Accessor<FavoritesFolderCardItem>;
  readonly cardWidth: Accessor<number>;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly reduced: Accessor<boolean>;
  readonly onSelect: () => void;
  readonly onMenu: (anchor: AnchorBoxTuple) => void;
}

export function StackedFolderCard(scope: Scope, props: StackedFolderCardProps): LimChild {
  const t = taffy();
  const coverH = computed(() =>
    Math.min(quantizeDp(props.cardWidth() * FAVORITES_VIDEO_ASPECT_RATIO), 182),
  );

  let cardHandle: NodeHandle | null = null;
  let cancelledByScroll = false;

  const interactive = useInteractive(scope, props.interactions, {
    onClick: () => props.onSelect(),
    onContextMenu: (handle, pointer) => {
      if (props.folder().hasMenu) {
        props.onMenu(
          measureAnchorBox(handle ?? cardHandle, pointer, {
            fallbackWidth: Math.max(1, props.cardWidth()),
            fallbackHeight: Math.max(1, coverH()),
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
      if (!cancelledByScroll && props.folder().hasMenu) {
        props.onMenu(
          measureAnchorBox(cardHandle, pointer, {
            fallbackWidth: Math.max(1, props.cardWidth()),
            fallbackHeight: Math.max(1, coverH()),
          }),
        );
      }
    },
    trackPress: true,
    trackHover: true,
    pressInScroll: true,
    a11y: () => ({
      role: A11yRole.Button,
      label: props.folder().title,
      description: props.folder().countText || props.folder().meta,
    }),
  });

  const tactileScale = createTactileScale(scope, {
    width: props.cardWidth,
    height: coverH,
    pressed: () => !props.reduced() && interactive.pressed(),
    hovered: () => !props.reduced() && interactive.hovered(),
    reduced: props.reduced,
    pressScale: SCALE.press,
    hoverScale: SCALE.hover,
  });

  const stackStyle = computed<TaffyStyle>(() => ({
    display: t.Display.Flex,
    position: t.Position.Relative,
    flexShrink: 0,
    margin: { top: t.LengthPercentageAuto.length(8) },
    size: {
      width: t.Dimension.length(props.cardWidth()),
      height: t.Dimension.length(coverH()),
    },
  }));

  return LimNode(
    {
      style: computed<TaffyStyle>(() => ({
        display: t.Display.Flex,
        flexDirection: t.FlexDirection.Column,
        flexShrink: 0,
        size: { width: t.Dimension.length(props.cardWidth()) },
      })),
      visual: () => ({
        hit: HitMode.Auto,
        transform: tactileScale.handle,
      }),
      attach: interactive.attach,
      onMountNode: (h) => {
        cardHandle = h;
      },
      onUnmountNode: () => {
        cardHandle = null;
      },
    },
    LimNode(
      {
        style: stackStyle,
        visual: fixed({ hit: HitMode.IgnoreSubtree }),
      },
      LimNode({
        style: computed<TaffyStyle>(() => ({
          position: t.Position.Absolute,
          inset: {
            top: t.LengthPercentageAuto.length(-8),
            left: t.LengthPercentageAuto.length(14),
            right: t.LengthPercentageAuto.length(14),
          },
          size: { height: t.Dimension.length(coverH()) },
        })),
        visual: () => {
          const w = Math.max(0, props.cardWidth() - 28);
          const h = coverH();
          return {
            shape:
              w > 0 && h > 0
                ? { kind: 'RRect', rect: { x: 0, y: 0, width: w, height: h }, radius: 13 }
                : { kind: 'SelfBox' },
            hit: HitMode.IgnoreSubtree,
            content: [
              { op: 'shape', paint: { color: color4f(props.palette().strong), antiAlias: true } },
            ],
          };
        },
      }),
      LimNode({
        style: computed<TaffyStyle>(() => ({
          position: t.Position.Absolute,
          inset: {
            top: t.LengthPercentageAuto.length(-4),
            left: t.LengthPercentageAuto.length(7),
            right: t.LengthPercentageAuto.length(7),
          },
          size: { height: t.Dimension.length(coverH()) },
        })),
        visual: () => {
          const w = Math.max(0, props.cardWidth() - 14);
          const h = coverH();
          return {
            shape:
              w > 0 && h > 0
                ? { kind: 'RRect', rect: { x: 0, y: 0, width: w, height: h }, radius: 15 }
                : { kind: 'SelfBox' },
            hit: HitMode.IgnoreSubtree,
            content: [
              { op: 'shape', paint: { color: color4f(props.palette().surface), antiAlias: true } },
            ],
          };
        },
      }),
      LimNode(
        {
          style: computed<TaffyStyle>(() => ({
            display: t.Display.Flex,
            position: t.Position.Relative,
            alignItems: t.AlignItems.Center,
            justifyContent: t.JustifyContent.Center,
            size: {
              width: t.Dimension.length(props.cardWidth()),
              height: t.Dimension.length(coverH()),
            },
          })),
          visual: () => {
            const w = props.cardWidth();
            const h = coverH();
            return {
              shape: { kind: 'RRect', rect: { x: 0, y: 0, width: w, height: h }, radius: 16 },
              clip: ClipScope.Children,
              hit: HitMode.IgnoreSubtree,
              underlay: [
                { op: 'shape', paint: { color: color4f(props.palette().soft), antiAlias: true } },
              ],
            };
          },
        },
        Show({
          when: () => props.folder().coverAsset.length > 0,
          fallback: (fbScope) =>
            Icon(fbScope, {
              name: fixed('favorites'),
              size: fixed(26),
              color: () => color4f(props.palette().muted),
            }),
          children: (imgScope) =>
            Image(imgScope, {
              assetKey: () => props.folder().coverAsset,
              role: fixed('cover'),
              width: props.cardWidth,
              height: coverH,
              radius: fixed(16),
              backdrop: () => color4f(props.palette().soft),
            }),
        }),
      ),
    ),
    Column(
      scope,
      { width: props.cardWidth, gap: 4, padding: { top: 8 } },
      Row(
        scope,
        { width: '100%', align: 'center', gap: 4 },
        Text(scope, {
          text: () => props.folder().title,
          fontSize: fixed(15),
          fontWeight: fixed(600),
          color: () => color4f(props.palette().ink),
          maxLines: fixed(1),
          ellipsis: fixed(true),
          style: fixed({ flexShrink: 1, minSize: { width: t.Dimension.length(0) } }),
        }),
        Show({
          when: () => props.folder().isPrivate,
          children: (lockScope) =>
            Icon(lockScope, {
              name: fixed('lock'),
              size: fixed(13),
              color: () => color4f(props.palette().muted),
              style: fixed({ flexShrink: 0 }),
            }),
        }),
      ),
      Text(scope, {
        text: () => props.folder().countText || props.folder().meta,
        fontSize: fixed(13),
        color: () => color4f(props.palette().muted),
        maxLines: fixed(1),
        ellipsis: fixed(true),
      }),
    ),
  );
}

export function StackedFolderSkeletonGrid(
  scope: Scope,
  title: string,
  contentWidth: Accessor<number>,
  palette: Accessor<ThemePalette>,
): LimChild {
  const cardW = computed(() => Math.max(80, (contentWidth() - 12) * 0.5));
  const coverH = computed(() => Math.min(quantizeDp(cardW() * FAVORITES_VIDEO_ASPECT_RATIO), 182));

  return Column(
    scope,
    { width: contentWidth, gap: 12, shrink: 0 },
    Row(
      scope,
      { width: contentWidth, height: HIT_TARGET_MIN, align: 'center' },
      Text(scope, {
        text: fixed(title),
        fontSize: fixed(15),
        fontWeight: fixed(600),
        color: () => color4f(palette().ink),
        maxLines: fixed(1),
      }),
    ),
    Grid(
      scope,
      { columns: 2, columnGap: 12, rowGap: 20, width: contentWidth },
      For({
        each: () => FAVORITES_FOLDER_SKELETON_INDICES,
        key: (idx) => idx,
        children: (skelScope) =>
          Column(
            skelScope,
            { width: cardW, gap: 8, padding: { top: 8 }, shrink: 0 },
            Skeleton(skelScope, {
              width: cardW,
              height: coverH,
              radius: fixed(16),
              color: () => color4f(palette().soft),
            }),
            Skeleton(skelScope, {
              width: () => cardW() * 0.72,
              height: fixed(14),
              radius: fixed(6),
              color: () => color4f(palette().soft),
            }),
            Skeleton(skelScope, {
              width: () => cardW() * 0.44,
              height: fixed(12),
              radius: fixed(6),
              color: () => color4f(palette().soft),
            }),
          ),
      }),
    ),
  );
}

// ---------------------------------------------------------------------------
// Shared PGC Poster Frame (3:4 with 1dp hairline inner border)
// ---------------------------------------------------------------------------

export interface PosterFrameProps {
  readonly assetKey: Accessor<string>;
  readonly mediaKey: Accessor<string>;
  readonly mediaTitle: Accessor<string>;
  readonly width: Accessor<number>;
  readonly height: Accessor<number>;
  readonly radius: number;
  readonly palette: Accessor<ThemePalette>;
}

export function PosterFrame(scope: Scope, props: PosterFrameProps): LimChild {
  const t = taffy();

  const style = computed<TaffyStyle>(() => ({
    display: t.Display.Flex,
    position: t.Position.Relative,
    flexShrink: 0,
    size: {
      width: t.Dimension.length(props.width()),
      height: t.Dimension.length(props.height()),
    },
  }));

  const visual = computed<VisualSpec>(() => {
    const w = props.width();
    const h = props.height();
    const r = Math.min(props.radius, w * 0.5, h * 0.5);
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
                  : { kind: 'Rect', rect: { x: 0.5, y: 0.5, width: w - 1, height: h - 1 } },
              paint: {
                style: 'Stroke',
                strokeWidth: 1,
                color: resolveInnerBorderColor(props.palette()),
                antiAlias: true,
              },
            },
          ]
        : [];
    return {
      shape,
      hit: HitMode.IgnoreSubtree,
      ...(overlay.length > 0 ? { overlay } : {}),
    };
  });

  return LimNode(
    { style, visual },
    Image(scope, {
      assetKey: props.assetKey,
      role: fixed('cover'),
      width: props.width,
      height: props.height,
      radius: fixed(props.radius),
      backdrop: () => color4f(props.palette().soft),
      mediaKey: props.mediaKey,
      mediaTitle: props.mediaTitle,
      coverDecor: () => ({ borderColor: resolveInnerBorderColor(props.palette()) }),
    }),
  );
}
