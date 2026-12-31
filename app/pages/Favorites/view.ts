import {
  For,
  LimNode,
  Show,
  computed,
  fixed,
  readProp,
  signal,
  untrack,
  type Accessor,
  type LimChild,
  type Prop,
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
  Chip,
  Column,
  EmptyState,
  Flex,
  Grid,
  Icon,
  Image,
  RetryState,
  Row,
  ScrollView,
  Skeleton,
  Spacer,
  Tabs,
  Text,
  TextInput,
  VirtualList,
  createTabContentFade,
  type IconName,
  type SpacingInput,
  type TabItem,
  type VirtualListController,
} from '../../components';
import { normalizeLoadFailure, type LoadFailure } from '../../contracts/loadFailure';
import type {
  FavoritesFolderItemProjection,
  FavoritesMode,
  FavoritesPickerRowProjection,
  FavoritesProjection,
  LibraryVideoItemProjection,
  M4PageFrame,
} from '../../contracts/m4';
import type { PageInput } from '../../contracts/sections';
import { observeNodeLayout } from '../../native/layoutMeasure';
import { createTactileScale } from '../../native/motion';
import { emitUiIntent, type AnchorBoxTuple } from '../../native/uiIntents';
import {
  DEFAULT_FAVORITES_PROJECTION,
  DEFAULT_FAVORITES_TOP_TABS,
  createFavoritesStore,
  type CloudOrderId,
  type FavoritesFolderScope,
  type FavoritesStore,
  type FavoritesTopTabId,
} from '../../stores/favorites';
import { SCALE } from '../../theme/motion';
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
import {
  PgcFollowView,
  PgcTimelineView,
  buildHorizontalDivider,
  resolveAnchorBoxTuple,
  resolveInnerBorderColor,
} from './pgcView';

export const FAVORITES_MAX_WIDTH = 1248;
export const FAVORITES_TOP_TABS_HEIGHT = 44;
export const FAVORITES_MOBILE_BREAKPOINT = 600;
export const FAVORITES_SMALL_BREAKPOINT = 360;
export const FAVORITES_CLOUD_RAIL_WIDTH = 264;
export const FAVORITES_PICKER_MAX_WIDTH = 448;
export const FAVORITES_VIDEO_SKELETON_COUNT = 6;
export const FAVORITES_FOLDER_SKELETON_COUNT = 4;

const VIDEO_ASPECT_RATIO = 9 / 16;
const RAIL_GAP = 24;
const TOP_TABS_TOTAL_HEIGHT = FAVORITES_TOP_TABS_HEIGHT + 1 + 16;
const BADGE_BG_COLOR = color4f('#0e0f12c7');
const BADGE_FG_COLOR = color4f('#f2f3f5');
const PROGRESS_TRACK_COLOR = color4f('#0e0f1294');
const FOLDER_SKELETON_INDICES = [0, 1, 2, 3] as const;
const PICKER_SKELETON_RATIOS = [0.58, 0.72, 0.46, 0.64] as const;

export type FavoritesPageAddress = PageInput & {
  readonly viewportHeight: number;
  readonly failed: boolean;
  readonly generation: string;
};

export interface FavoritesPageContext {
  readonly address: Accessor<FavoritesPageAddress>;
  readonly dark: Accessor<boolean>;
  readonly reduced: Accessor<boolean>;
  readonly interactions: InteractionRegistry;
}

export interface MountedFavoritesPage {
  readonly node: LimChild;
  readonly sync: (address: FavoritesPageAddress) => void;
}

export interface FavoritesViewProps {
  readonly width: Accessor<number>;
  readonly height: Accessor<number>;
  readonly viewportHeight: Accessor<number>;
  readonly frame: Accessor<M4PageFrame>;
  readonly dark: Accessor<boolean>;
  readonly reduced: Accessor<boolean>;
  readonly store: FavoritesStore;
  readonly interactions: InteractionRegistry;
  readonly onListController?: ((ctrl: VirtualListController) => void) | undefined;
}

export interface FavoritesContentGeometry {
  readonly contentWidth: number;
  readonly paddingLeft: number;
  readonly paddingRight: number;
  readonly paddingTop: number;
  readonly paddingBottom: number;
}

function quantizeDp(value: number): number {
  return Math.trunc(value * 64) / 64;
}

export function computeFavoritesContentGeometry(
  width: number,
  frame: M4PageFrame,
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
    const coverH = quantizeDp(coverW * VIDEO_ASPECT_RATIO);
    return Math.ceil(Math.max(coverH, 76));
  }
  const cols = computeVideoGridColumns(areaWidth, viewportWidth);
  const cellW = Math.max(1, (areaWidth - 16 * (cols - 1)) / cols);
  const coverH = quantizeDp(cellW * VIDEO_ASPECT_RATIO);
  return Math.ceil(coverH + 78);
}

interface TrackSizingWithMinmax {
  minmax?(min: Track, max: Track): Track;
}

function makeSplitGridTracks(railWidth: number): readonly Track[] {
  const t = taffy();
  const ts = t.TrackSizing as typeof t.TrackSizing & TrackSizingWithMinmax;
  const detailTrack =
    typeof ts.minmax === 'function'
      ? ts.minmax(t.TrackSizing.length(0), t.TrackSizing.fr(1))
      : t.TrackSizing.fr(1);
  return [t.TrackSizing.length(railWidth), detailTrack];
}

// ---------------------------------------------------------------------------
// Shared Small Primitives (all rounded auto-sized boxes measured via observeNodeLayout)
// ---------------------------------------------------------------------------

interface RoundIconButtonProps {
  readonly icon: IconName;
  readonly iconSize?: number | undefined;
  readonly size: Prop<number>;
  readonly a11yLabel: Prop<string>;
  readonly color?: Accessor<Color4f> | undefined;
  readonly disabled?: Accessor<boolean> | undefined;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly reduced: Accessor<boolean>;
  readonly onClick: (anchor: AnchorBoxTuple) => void;
}

function RoundIconButton(scope: Scope, props: RoundIconButtonProps): LimChild {
  const t = taffy();
  let btnHandle: NodeHandle | null = null;
  const isDisabled = (): boolean => props.disabled?.() === true;

  const interactive = useInteractive(scope, props.interactions, {
    onClick: (handle, pointer) => {
      if (isDisabled()) return;
      const sz = readProp(props.size);
      props.onClick(resolveAnchorBoxTuple(handle ?? btnHandle, pointer, sz, sz));
    },
    trackPress: true,
    trackHover: true,
    pressInScroll: true,
    a11y: () => ({
      role: A11yRole.Button,
      label: readProp(props.a11yLabel),
      disabled: isDisabled(),
    }),
  });

  const style = computed<TaffyStyle>(() => {
    const sz = readProp(props.size);
    return {
      display: t.Display.Flex,
      flexDirection: t.FlexDirection.Row,
      alignItems: t.AlignItems.Center,
      justifyContent: t.JustifyContent.Center,
      flexShrink: 0,
      size: { width: t.Dimension.length(sz), height: t.Dimension.length(sz) },
    };
  });

  const visual = (): VisualSpec => {
    const p = props.palette();
    const sz = readProp(props.size);
    const disabled = isDisabled();
    const hovered = !disabled && !props.reduced() && interactive.hovered();
    const pressed = !disabled && interactive.pressed();
    const shape: NodeShape = {
      kind: 'RRect',
      rect: { x: 0, y: 0, width: sz, height: sz },
      radius: sz * 0.5,
    };
    const spec: VisualSpec = {
      shape,
      hit: HitMode.Auto,
      ...(hovered
        ? { underlay: [{ op: 'shape', paint: { color: color4f(p.soft), antiAlias: true } }] }
        : {}),
    };
    if (disabled) {
      spec.layer = { opacity: 0.4 };
    } else if (pressed) {
      spec.layer = { opacity: 0.68 };
    }
    return spec;
  };

  return LimNode(
    {
      style,
      visual,
      attach: interactive.attach,
      onMountNode: (h) => {
        btnHandle = h;
      },
      onUnmountNode: () => {
        btnHandle = null;
      },
    },
    Icon(scope, {
      name: fixed(props.icon),
      size: fixed(props.iconSize ?? 18),
      color: () => props.color?.() ?? color4f(props.palette().ink),
    }),
  );
}

interface SelectPillProps {
  readonly label: Accessor<string>;
  readonly a11yLabel: Prop<string>;
  readonly height: Accessor<number>;
  readonly maxWidth?: Accessor<number> | undefined;
  readonly grow?: Accessor<boolean> | boolean | undefined;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly reduced: Accessor<boolean>;
  readonly onClick: (anchor: AnchorBoxTuple) => void;
}

function SelectPillButton(scope: Scope, props: SelectPillProps): LimChild {
  const t = taffy();
  const measured = signal<{ readonly width: number; readonly height: number } | null>(null);
  let pillHandle: NodeHandle | null = null;

  const interactive = useInteractive(scope, props.interactions, {
    onClick: (handle, pointer) => {
      const box = measured();
      props.onClick(
        resolveAnchorBoxTuple(
          handle ?? pillHandle,
          pointer,
          box?.width ?? 120,
          box?.height ?? props.height(),
        ),
      );
    },
    trackPress: true,
    trackHover: true,
    pressInScroll: true,
    a11y: () => ({
      role: A11yRole.Button,
      label: `${readProp(props.a11yLabel)}：${props.label()}`,
    }),
  });

  const style = computed<TaffyStyle>(() => {
    const h = props.height();
    const maxW = props.maxWidth?.();
    const shouldGrow = typeof props.grow === 'function' ? props.grow() : props.grow === true;
    return {
      display: t.Display.Flex,
      flexDirection: t.FlexDirection.Row,
      alignItems: t.AlignItems.Center,
      justifyContent: t.JustifyContent.SpaceBetween,
      flexGrow: shouldGrow ? 1 : 0,
      flexShrink: 1,
      gap: { width: t.LengthPercentage.length(8) },
      minSize: { width: t.Dimension.length(64) },
      ...(maxW !== undefined ? { maxSize: { width: t.Dimension.length(Math.max(64, maxW)) } } : {}),
      size: { height: t.Dimension.length(h) },
      padding: {
        left: t.LengthPercentage.length(14),
        right: t.LengthPercentage.length(12),
      },
    };
  });

  const visual = (): VisualSpec => {
    const p = props.palette();
    const hovered = !props.reduced() && interactive.hovered();
    const pressed = interactive.pressed();
    const box = measured();
    const hasBounds = box !== null && box.width > 0 && box.height > 0;
    const w = hasBounds ? box.width : 0;
    const h = hasBounds ? box.height : props.height();
    const radius = h * 0.5;
    const shape: NodeShape = hasBounds
      ? { kind: 'RRect', rect: { x: 0, y: 0, width: w, height: h }, radius }
      : { kind: 'SelfBox' };
    const underlay: DrawOp[] = [
      { op: 'shape', paint: { color: color4f(hovered ? p.hover : p.soft), antiAlias: true } },
    ];
    if (hasBounds && w > 1 && h > 1) {
      underlay.push({
        op: 'shape',
        geometry: {
          kind: 'RRect',
          rect: { x: 0.5, y: 0.5, width: w - 1, height: h - 1 },
          radius: Math.max(0, radius - 0.5),
        },
        paint: { style: 'Stroke', strokeWidth: 1, color: color4f(p.line), antiAlias: true },
      });
    }
    const spec: VisualSpec = { shape, hit: HitMode.Auto, underlay };
    if (pressed) spec.layer = { opacity: 0.78 };
    return spec;
  };

  let unobserve: (() => void) | undefined;
  return LimNode(
    {
      style,
      visual,
      attach: interactive.attach,
      onMountNode: (handle) => {
        pillHandle = handle;
        unobserve?.();
        unobserve = observeNodeLayout(handle, (box) => {
          const prev = measured();
          if (
            prev === null ||
            Math.abs(prev.width - box.width) > 0.25 ||
            Math.abs(prev.height - box.height) > 0.25
          ) {
            measured(box);
          }
        });
      },
      onUnmountNode: () => {
        pillHandle = null;
        unobserve?.();
        unobserve = undefined;
        measured(null);
      },
    },
    Text(scope, {
      text: props.label,
      fontSize: fixed(13),
      fontWeight: fixed(500),
      color: () => color4f(props.palette().ink),
      maxLines: fixed(1),
      ellipsis: fixed(true),
      style: fixed({ flexShrink: 1, minSize: { width: t.Dimension.length(0) } }),
    }),
    Icon(scope, {
      name: fixed('down'),
      size: fixed(12),
      color: () => color4f(props.palette().muted),
    }),
  );
}

interface QueueBarProps {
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

function QueueBarView(scope: Scope, props: QueueBarProps): LimChild {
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
                minHitHeight: untrack(props.ctlHeight),
                disabled: disabledQueue,
                palette: props.palette,
                interactions: props.interactions,
                reduced: props.reduced,
                onClick: props.onPlayAll,
                pressInScroll: true,
                style: () => ({
                  size: { height: t.Dimension.length(props.ctlHeight()) },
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
                minHitHeight: untrack(props.ctlHeight),
                disabled: disabledQueue,
                palette: props.palette,
                interactions: props.interactions,
                reduced: props.reduced,
                onClick: props.onEnqueueAll,
                pressInScroll: true,
                style: () => ({
                  size: { height: t.Dimension.length(props.ctlHeight()) },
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
            RoundIconButton(menuScope, {
              icon: 'more',
              iconSize: 17.6,
              size: props.ctlHeight,
              a11yLabel: fixed('收藏夹更多操作'),
              palette: props.palette,
              interactions: props.interactions,
              reduced: props.reduced,
              onClick: props.onMenu,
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
// Cover Badges & Video Tile (Desktop Multi-Column Vertical / Mobile Horizontal)
// ---------------------------------------------------------------------------

interface DurationBadgeProps {
  readonly text: Accessor<string>;
  readonly bottomInset: Accessor<number>;
}

function CoverDurationBadge(scope: Scope, props: DurationBadgeProps): LimChild {
  const t = taffy();
  const measured = signal<{ readonly width: number; readonly height: number } | null>(null);

  const style = computed<TaffyStyle>(() => ({
    display: t.Display.Flex,
    position: t.Position.Absolute,
    flexDirection: t.FlexDirection.Row,
    alignItems: t.AlignItems.Center,
    justifyContent: t.JustifyContent.Center,
    inset: {
      right: t.LengthPercentageAuto.length(6),
      bottom: t.LengthPercentageAuto.length(props.bottomInset()),
    },
    padding: {
      left: t.LengthPercentage.length(6),
      right: t.LengthPercentage.length(6),
      top: t.LengthPercentage.length(2),
      bottom: t.LengthPercentage.length(2),
    },
  }));

  const visual = (): VisualSpec => {
    const box = measured();
    const shape: NodeShape =
      box !== null && box.width > 0 && box.height > 0
        ? { kind: 'RRect', rect: { x: 0, y: 0, width: box.width, height: box.height }, radius: 6 }
        : { kind: 'SelfBox' };
    return {
      shape,
      hit: HitMode.IgnoreSubtree,
      underlay: [{ op: 'shape', paint: { color: BADGE_BG_COLOR, antiAlias: true } }],
    };
  };

  let unobserve: (() => void) | undefined;
  return LimNode(
    {
      style,
      visual,
      onMountNode: (handle) => {
        unobserve?.();
        unobserve = observeNodeLayout(handle, (box) => {
          const prev = measured();
          if (
            prev === null ||
            Math.abs(prev.width - box.width) > 0.25 ||
            Math.abs(prev.height - box.height) > 0.25
          ) {
            measured(box);
          }
        });
      },
      onUnmountNode: () => {
        unobserve?.();
        unobserve = undefined;
        measured(null);
      },
    },
    Text(scope, {
      text: props.text,
      fontSize: fixed(11),
      fontWeight: fixed(550),
      lineHeight: fixed(14.85),
      color: fixed(BADGE_FG_COLOR),
      maxLines: fixed(1),
    }),
  );
}

interface UnavailablePillProps {
  readonly palette: Accessor<ThemePalette>;
}

function UnavailableBadge(scope: Scope, props: UnavailablePillProps): LimChild {
  const t = taffy();
  const measured = signal<{ readonly width: number; readonly height: number } | null>(null);

  const style = fixed<TaffyStyle>({
    display: t.Display.Flex,
    flexDirection: t.FlexDirection.Row,
    alignItems: t.AlignItems.Center,
    justifyContent: t.JustifyContent.Center,
    size: { height: t.Dimension.length(26.4) },
    padding: {
      left: t.LengthPercentage.length(10),
      right: t.LengthPercentage.length(10),
    },
  });

  const visual = (): VisualSpec => {
    const p = props.palette();
    const box = measured();
    const hasBounds = box !== null && box.width > 0 && box.height > 0;
    const w = hasBounds ? box.width : 58.8;
    const h = hasBounds ? box.height : 26.4;
    const r = h * 0.5;
    const shape: NodeShape = hasBounds
      ? { kind: 'RRect', rect: { x: 0, y: 0, width: w, height: h }, radius: r }
      : { kind: 'SelfBox' };
    const underlay: DrawOp[] = [
      { op: 'shape', paint: { color: color4f(p.surface), antiAlias: true } },
    ];
    if (hasBounds && w > 1 && h > 1) {
      underlay.push({
        op: 'shape',
        geometry: {
          kind: 'RRect',
          rect: { x: 0.5, y: 0.5, width: w - 1, height: h - 1 },
          radius: Math.max(0, r - 0.5),
        },
        paint: { style: 'Stroke', strokeWidth: 1, color: color4f(p.strong), antiAlias: true },
      });
    }
    return { shape, hit: HitMode.IgnoreSubtree, underlay };
  };

  let unobserve: (() => void) | undefined;
  return LimNode(
    {
      style,
      visual,
      onMountNode: (handle) => {
        unobserve?.();
        unobserve = observeNodeLayout(handle, (box) => {
          const prev = measured();
          if (
            prev === null ||
            Math.abs(prev.width - box.width) > 0.25 ||
            Math.abs(prev.height - box.height) > 0.25
          ) {
            measured(box);
          }
        });
      },
      onUnmountNode: () => {
        unobserve?.();
        unobserve = undefined;
        measured(null);
      },
    },
    Text(scope, {
      text: fixed('已失效'),
      fontSize: fixed(12),
      color: () => color4f(props.palette().secondary),
      maxLines: fixed(1),
    }),
  );
}

interface LibraryVideoTileProps {
  readonly item: Accessor<LibraryVideoItemProjection>;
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

function LibraryVideoTile(scope: Scope, props: LibraryVideoTileProps): LimChild {
  const t = taffy();

  const isMobile = computed(() => props.viewportWidth() <= FAVORITES_MOBILE_BREAKPOINT);
  const isTiny = computed(() => props.viewportWidth() <= FAVORITES_SMALL_BREAKPOINT);
  const touchControls = computed(() => isMobile() || props.coarse());
  const isUnavailable = computed(() => props.item().unavailable);

  const coverWidth = computed(() => {
    if (isMobile()) {
      return Math.min(props.cardWidth(), isTiny() ? 104 : 120);
    }
    return Math.max(1, props.cardWidth());
  });
  const coverHeight = computed(() => quantizeDp(coverWidth() * VIDEO_ASPECT_RATIO));
  const coverRadius = computed(() => (isMobile() ? 8 : 12));

  const progressRatio = computed<number | null>(() => {
    const cur = props.item();
    if (cur.unavailable || cur.isLive || cur.isArticle) return null;
    if (cur.watched) return 1;
    const raw = cur.progress;
    if (raw === null || !Number.isFinite(raw) || raw <= 0) return null;
    return Math.min(1, raw > 1 ? raw / 100 : raw);
  });

  const badgeBottomInset = computed(() => (progressRatio() !== null ? 9 : 6));
  const actionBtnSize = computed(() => (touchControls() ? HIT_TARGET_MIN : 30));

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
          resolveAnchorBoxTuple(handle ?? cardHandle, pointer, props.cardWidth(), coverHeight()),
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
      props.onMenu(resolveAnchorBoxTuple(cardHandle, pointer, props.cardWidth(), coverHeight()));
    },
    trackPress: true,
    trackHover: true,
    pressInScroll: true,
    a11y: () => {
      const cur = props.item();
      return {
        role: A11yRole.Button,
        label: cur.unavailable && cur.title.length === 0 ? '已失效视频' : cur.title,
        description: cur.author,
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

  // Explicit Position.Relative containing block for Position.Absolute cover overlays.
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
        }),
      children: (unavailScope) => UnavailableBadge(unavailScope, { palette: props.palette }),
    }),
    Show({
      when: () => {
        const cur = props.item();
        return !cur.unavailable && !cur.isLive && !cur.isArticle && cur.durationText.length > 0;
      },
      children: (durScope) =>
        CoverDurationBadge(durScope, {
          text: () => props.item().durationText,
          bottomInset: badgeBottomInset,
        }),
    }),
    Show({
      when: () => progressRatio() !== null,
      children: () =>
        LimNode(
          {
            style: fixed({
              display: t.Display.Flex,
              position: t.Position.Absolute,
              flexDirection: t.FlexDirection.Row,
              inset: {
                left: t.LengthPercentageAuto.length(0),
                right: t.LengthPercentageAuto.length(0),
                bottom: t.LengthPercentageAuto.length(0),
              },
              size: { height: t.Dimension.length(3) },
            }),
            visual: fixed({
              hit: HitMode.IgnoreSubtree,
              underlay: [{ op: 'shape', paint: { color: PROGRESS_TRACK_COLOR } }],
            }),
          },
          LimNode({
            style: () => ({
              flexShrink: 0,
              size: {
                width: t.Dimension.length(coverWidth() * (progressRatio() ?? 0)),
                height: t.Dimension.length(3),
              },
            }),
            visual: () => ({
              hit: HitMode.IgnoreSubtree,
              content: [{ op: 'shape', paint: { color: color4f(props.palette().accent) } }],
            }),
          }),
        ),
    }),
  );

  const authorText = computed(() => {
    const cur = props.item();
    if (cur.author.length > 0) return cur.author;
    if (props.scopeKind === 'cloud') return '未知 UP 主';
    return '';
  });

  const statText = computed(() => {
    const cur = props.item();
    if (cur.unavailable) return '';
    if (cur.statusText.length > 0) return cur.statusText;
    if (cur.playCountText.length > 0) return cur.playCountText;
    return '';
  });

  const canClickAuthor = computed(() => {
    const cur = props.item();
    return !cur.unavailable && !cur.isLive && cur.canOpenAuthor && cur.authorId.length > 0;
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
          RoundIconButton(rmScope, {
            icon: 'close',
            iconSize: 15.2,
            size: actionBtnSize,
            a11yLabel: () => `移除失效视频 ${props.item().title}`,
            color: () => color4f(props.palette().muted),
            palette: props.palette,
            interactions: props.interactions,
            reduced: props.reduced,
            onClick: () => props.onRemove(),
          }),
      }),
      Show({
        when: () => !isUnavailable() && props.item().hasMenu,
        children: (menuScope) =>
          RoundIconButton(menuScope, {
            icon: 'more',
            iconSize: 16,
            size: actionBtnSize,
            a11yLabel: () => `视频更多操作 ${props.item().title}`,
            color: () => color4f(props.palette().muted),
            palette: props.palette,
            interactions: props.interactions,
            reduced: props.reduced,
            onClick: props.onMenu,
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

function VideoTileSkeleton(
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
  const coverH = computed(() => quantizeDp(coverW() * VIDEO_ASPECT_RATIO));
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

interface StackedFolderCardProps {
  readonly folder: Accessor<FavoritesFolderItemProjection>;
  readonly cardWidth: Accessor<number>;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly reduced: Accessor<boolean>;
  readonly onSelect: () => void;
  readonly onMenu: (anchor: AnchorBoxTuple) => void;
}

function StackedFolderCard(scope: Scope, props: StackedFolderCardProps): LimChild {
  const t = taffy();
  const coverH = computed(() => Math.min(quantizeDp(props.cardWidth() * VIDEO_ASPECT_RATIO), 182));

  const interactive = useInteractive(scope, props.interactions, {
    onClick: () => props.onSelect(),
    onContextMenu: (handle, pointer) => {
      if (props.folder().hasMenu) {
        props.onMenu(resolveAnchorBoxTuple(handle, pointer, props.cardWidth(), coverH()));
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

  // Explicit Position.Relative container for the stacked peek layers.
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
    },
    LimNode(
      {
        style: stackStyle,
        visual: fixed({ hit: HitMode.IgnoreSubtree }),
      },
      // Top-most back peek card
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
      // Middle peek card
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
      // Front cover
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
    Row(
      scope,
      {
        width: props.cardWidth,
        align: 'start',
        justify: 'between',
        padding: { top: 8 },
        gap: 4,
      },
      Column(
        scope,
        { grow: 1, shrink: 1, minWidth: 0, gap: 4 },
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
      Show({
        when: () => props.folder().hasMenu,
        children: (menuScope) =>
          RoundIconButton(menuScope, {
            icon: 'more',
            iconSize: 18,
            size: fixed(HIT_TARGET_MIN),
            a11yLabel: () => `收藏夹操作 ${props.folder().title}`,
            color: () => color4f(props.palette().muted),
            palette: props.palette,
            interactions: props.interactions,
            reduced: props.reduced,
            onClick: props.onMenu,
          }),
      }),
    ),
  );
}

function StackedFolderSkeletonGrid(
  scope: Scope,
  title: string,
  contentWidth: Accessor<number>,
  palette: Accessor<ThemePalette>,
): LimChild {
  const cardW = computed(() => Math.max(80, (contentWidth() - 12) * 0.5));
  const coverH = computed(() => Math.min(quantizeDp(cardW() * VIDEO_ASPECT_RATIO), 182));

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
        each: () => FOLDER_SKELETON_INDICES,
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
// Video Row Slicing Helper (VirtualList + Taffy Grid)
// ---------------------------------------------------------------------------

interface VideoRowSlice {
  readonly key: string;
  readonly skeleton: boolean;
  readonly items: readonly LibraryVideoItemProjection[];
  readonly skeletonSlots: readonly number[];
}

function buildVideoRowSlices(
  videos: readonly LibraryVideoItemProjection[],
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
  const rows: VideoRowSlice[] = [];
  for (let i = 0; i < videos.length; i += cols) {
    const slice = videos.slice(i, i + cols);
    rows.push({
      key: `${prefix}-row-${slice.map((v) => v.id || v.index).join(',')}`,
      skeleton: false,
      items: slice,
      skeletonSlots: [],
    });
  }
  return rows;
}

// ---------------------------------------------------------------------------
// Folder Picker Row
// ---------------------------------------------------------------------------

interface PickerRowProps {
  readonly row: Accessor<FavoritesPickerRowProjection>;
  readonly organize: Accessor<boolean>;
  readonly cloud: Accessor<boolean>;
  readonly pending: Accessor<boolean>;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly reduced: Accessor<boolean>;
  readonly onToggle: () => void;
}

function PickerRowView(scope: Scope, props: PickerRowProps): LimChild {
  const t = taffy();
  const measured = signal<{ readonly width: number; readonly height: number } | null>(null);
  const isDisabled = computed(() => props.row().disabled || props.pending());
  const isChecked = computed(() => props.row().checked);

  const interactive = useInteractive(scope, props.interactions, {
    onClick: () => {
      if (!isDisabled()) {
        props.onToggle();
      }
    },
    trackPress: true,
    trackHover: true,
    pressInScroll: true,
    a11y: () => ({
      role: A11yRole.Button,
      label: props.row().title,
      selected: isChecked(),
      toggled: isChecked(),
      disabled: isDisabled(),
    }),
  });

  const rowStyle = fixed<TaffyStyle>({
    display: t.Display.Flex,
    flexDirection: t.FlexDirection.Row,
    alignItems: t.AlignItems.Center,
    flexShrink: 0,
    gap: { width: t.LengthPercentage.length(10) },
    size: { width: t.Dimension.percent(1), height: t.Dimension.length(HIT_TARGET_MIN) },
    padding: {
      left: t.LengthPercentage.length(10),
      right: t.LengthPercentage.length(12),
    },
  });

  const rowVisual = (): VisualSpec => {
    const p = props.palette();
    const disabled = isDisabled();
    const hovered = !disabled && !props.reduced() && interactive.hovered();
    const pressed = !disabled && interactive.pressed();
    const box = measured();
    const hasBounds = box !== null && box.width > 0 && box.height > 0;
    const shape: NodeShape = hasBounds
      ? { kind: 'RRect', rect: { x: 0, y: 0, width: box.width, height: box.height }, radius: 10 }
      : { kind: 'SelfBox' };
    const spec: VisualSpec = {
      shape,
      hit: HitMode.Auto,
      ...(hovered
        ? { underlay: [{ op: 'shape', paint: { color: color4f(p.soft), antiAlias: true } }] }
        : {}),
    };
    if (disabled) {
      spec.layer = { opacity: 0.45 };
    } else if (pressed) {
      spec.layer = { opacity: 0.78 };
    }
    return spec;
  };

  let unobserve: (() => void) | undefined;

  return Column(
    scope,
    { width: '100%', shrink: 0 },
    LimNode(
      {
        style: rowStyle,
        visual: rowVisual,
        attach: interactive.attach,
        onMountNode: (handle) => {
          unobserve?.();
          unobserve = observeNodeLayout(handle, (box) => {
            const prev = measured();
            if (
              prev === null ||
              Math.abs(prev.width - box.width) > 0.25 ||
              Math.abs(prev.height - box.height) > 0.25
            ) {
              measured(box);
            }
          });
        },
        onUnmountNode: () => {
          unobserve?.();
          unobserve = undefined;
          measured(null);
        },
      },
      Show({
        when: props.organize,
        fallback: () =>
          LimNode(
            {
              style: fixed({
                display: t.Display.Flex,
                alignItems: t.AlignItems.Center,
                justifyContent: t.JustifyContent.Center,
                flexShrink: 0,
                size: { width: t.Dimension.length(18), height: t.Dimension.length(18) },
              }),
              visual: () => {
                const p = props.palette();
                const checked = isChecked();
                const shape: NodeShape = {
                  kind: 'RRect',
                  rect: { x: 0, y: 0, width: 18, height: 18 },
                  radius: 5,
                };
                const underlay: DrawOp[] = [
                  {
                    op: 'shape',
                    paint: { color: color4f(checked ? p.cta : p.soft), antiAlias: true },
                  },
                  {
                    op: 'shape',
                    geometry: {
                      kind: 'RRect',
                      rect: { x: 0.5, y: 0.5, width: 17, height: 17 },
                      radius: 4.5,
                    },
                    paint: {
                      style: 'Stroke',
                      strokeWidth: 1,
                      color: color4f(p.strong),
                      antiAlias: true,
                    },
                  },
                ];
                return { shape, hit: HitMode.IgnoreSubtree, underlay };
              },
            },
            Show({
              when: isChecked,
              children: (chkScope) =>
                Icon(chkScope, {
                  name: fixed('check'),
                  size: fixed(13),
                  color: () => color4f(props.palette().onCta),
                }),
            }),
          ),
        children: (folderIconScope) =>
          Icon(folderIconScope, {
            name: fixed('folder'),
            size: fixed(16),
            color: () => color4f(props.palette().muted),
          }),
      }),
      Text(scope, {
        text: () => props.row().title,
        fontSize: fixed(14),
        color: () => color4f(props.palette().ink),
        maxLines: fixed(1),
        ellipsis: fixed(true),
        style: fixed({
          flexGrow: 1,
          flexShrink: 1,
          minSize: { width: t.Dimension.length(0) },
        }),
      }),
      Show({
        when: () => props.row().isPrivate,
        children: (lockScope) =>
          Icon(lockScope, {
            name: fixed('lock'),
            size: fixed(12),
            color: () => color4f(props.palette().muted),
          }),
      }),
      Show({
        when: () => props.row().countText.length > 0,
        children: (cntScope) =>
          Text(cntScope, {
            text: () => props.row().countText,
            fontSize: fixed(12),
            color: () => color4f(props.palette().muted),
            maxLines: fixed(1),
          }),
      }),
    ),
    Show({
      when: props.organize,
      children: () => buildHorizontalDivider(props.palette),
    }),
  );
}

// ---------------------------------------------------------------------------
// FavoritesView Main Component
// ---------------------------------------------------------------------------

type FavoritesBranchKey =
  | 'gate'
  | 'pgc'
  | 'timeline'
  | 'picker'
  | 'local-mobile-folders'
  | 'local-mobile-detail'
  | 'local-wide'
  | 'cloud-mobile-folders'
  | 'cloud-mobile-detail'
  | 'cloud-wide-split'
  | 'cloud-wide-external';

export function FavoritesView(scope: Scope, props: FavoritesViewProps): LimChild {
  const t = taffy();

  const palette = computed(() => resolvePalette(props.dark()));
  const isWide = computed(() => props.width() > NARROW_BREAKPOINT);
  const isMobile = computed(() => props.width() <= FAVORITES_MOBILE_BREAKPOINT);
  const ctlHeight = computed(() =>
    computeFavoritesControlHeight(props.width(), props.store.coarse()),
  );

  const geometry = computed(() => computeFavoritesContentGeometry(props.width(), props.frame()));
  const contentWidth = computed(() => geometry().contentWidth);
  const pagePadding = computed<SpacingInput>(() => {
    const g = geometry();
    return {
      left: g.paddingLeft,
      right: g.paddingRight,
      top: g.paddingTop,
      bottom: g.paddingBottom,
    };
  });

  const topTabItems = computed<readonly TabItem<FavoritesTopTabId>[]>(() =>
    props.store.topTabs().map((tab) => ({ id: tab.id, label: tab.label })),
  );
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

  const branchKey = computed<FavoritesBranchKey>(() => {
    if (props.store.gate() !== null) return 'gate';
    const mode = props.store.mode();
    if (mode === 'pgc') return 'pgc';
    if (mode === 'timeline') return 'timeline';
    if (mode === 'picker') return 'picker';
    if (mode === 'cloud') {
      const c = props.store.cloud();
      if (isWide()) {
        return c?.external === true ? 'cloud-wide-external' : 'cloud-wide-split';
      }
      if (c !== null && !c.external && !c.hasFolderParam) {
        return 'cloud-mobile-folders';
      }
      return 'cloud-mobile-detail';
    }
    // mode === 'local'
    if (isWide()) return 'local-wide';
    const l = props.store.local();
    if (
      l !== null &&
      !l.hasFolderParam &&
      (l.folders.length > 0 || l.loading || props.store.loading())
    ) {
      return 'local-mobile-folders';
    }
    return 'local-mobile-detail';
  });

  const splitBodyHeight = computed(() => {
    const g = geometry();
    const tabsH = props.store.organize() ? 0 : TOP_TABS_TOTAL_HEIGHT;
    return Math.max(160, props.viewportHeight() - g.paddingTop - tabsH);
  });

  function renderTopTabs(): LimChild {
    return Show({
      when: () => !props.store.organize() && topTabItems().length > 0,
      children: (tabsScope) =>
        Column(
          tabsScope,
          { width: contentWidth, shrink: 0, padding: { bottom: 16 } },
          Tabs(tabsScope, {
            items: topTabItems,
            activeId: props.store.activeTopTab,
            onSelect: (id) => props.store.switchTopTab(id),
            variant: 'underline',
            height: FAVORITES_TOP_TABS_HEIGHT,
            width: contentWidth,
            itemWidth: () => {
              const count = Math.max(1, topTabItems().length);
              return isMobile() ? contentWidth() / count : Math.min(104, contentWidth() / count);
            },
            palette,
            interactions: props.interactions,
            reduced: props.reduced,
          }),
          buildHorizontalDivider(palette),
        ),
    });
  }

  // -------------------------------------------------------------------------
  // Gate Branch
  // -------------------------------------------------------------------------
  function renderGateBranch(branchScope: Scope): LimChild {
    return ScrollView(
      branchScope,
      {
        axes: 'vertical',
        primary: true,
        width: props.width,
        height: props.viewportHeight,
        contentStyle: () => {
          const g = geometry();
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
      renderTopTabs(),
      Column(
        branchScope,
        { width: contentWidth, align: 'center', padding: { top: 24 } },
        Card(
          branchScope,
          {
            palette,
            width: () => Math.min(contentWidth(), FAVORITES_PICKER_MAX_WIDTH),
            radius: fixed(16),
            background: () => palette().surface,
          },
          EmptyState(branchScope, {
            icon: () => props.store.gate()?.icon ?? 'cloud',
            title: () => props.store.gate()?.title ?? '未登录 B 站账号',
            description: () => props.store.gate()?.hint ?? '',
            actionLabel: () => props.store.gate()?.buttonLabel ?? '去登录',
            onAction: () => props.store.goLogin(),
            palette,
            interactions: props.interactions,
            reduced: props.reduced,
          }),
        ),
      ),
    );
  }

  // -------------------------------------------------------------------------
  // Local Detail VirtualList (shared by mobile detail & desktop right pane)
  // -------------------------------------------------------------------------
  function renderLocalDetailPane(
    paneScope: Scope,
    opts: {
      readonly paneWidth: Accessor<number>;
      readonly listWidth: Accessor<number>;
      readonly listHeight: Accessor<number>;
      readonly listPadding: Accessor<SpacingInput>;
      readonly includeTopTabs: boolean;
    },
  ): LimChild {
    const localData = computed(() => props.store.local());
    const videoCols = computed(() => computeVideoGridColumns(opts.paneWidth(), props.width()));
    const videoCardW = computed(() => {
      const cols = videoCols();
      return cols <= 1 ? opts.paneWidth() : (opts.paneWidth() - 16 * (cols - 1)) / cols;
    });
    const videoRowGap = computed(() => (isMobile() ? 18.4 : 21.6));
    const isDetailLoading = computed(() => {
      const l = localData();
      return l !== null && (l.folderLoading || (l.loading && l.videos.length === 0));
    });
    const rows = computed(() => {
      if (initialFailure() !== null) return [];
      return buildVideoRowSlices(
        localData()?.videos ?? [],
        isDetailLoading(),
        videoCols(),
        'local-vid',
      );
    });

    function renderToolbarCard(headerScope: Scope): LimChild {
      const tiny = computed(() => props.width() <= FAVORITES_SMALL_BREAKPOINT);
      const padX = computed(() => (tiny() ? 11.4 : isMobile() ? 13 : 15.4));
      const padY = computed(() => (tiny() ? 9.8 : 11.4));
      const innerW = computed(() => Math.max(1, opts.paneWidth() - padX() * 2));
      const wrapToolbar = computed(() => isMobile() || innerW() < 520);

      return Card(
        headerScope,
        {
          palette,
          width: opts.paneWidth,
          radius: fixed(16),
          background: () => palette().surface,
          padding: () => ({ top: padY(), bottom: padY(), left: padX(), right: padX() }),
          style: fixed({ flexShrink: 0 }),
        },
        Flex(
          headerScope,
          {
            width: innerW,
            direction: () => (wrapToolbar() ? 'column' : 'row'),
            align: () => (wrapToolbar() ? 'stretch' : 'center'),
            justify: 'between',
            gap: () => (wrapToolbar() ? 10 : 12),
            shrink: 0,
          },
          Show({
            when: isDetailLoading,
            fallback: (selRowScope) =>
              Row(
                selRowScope,
                {
                  align: 'center',
                  gap: 6.4,
                  grow: () => (wrapToolbar() ? 0 : 1),
                  shrink: 1,
                  minWidth: 0,
                },
                SelectPillButton(selRowScope, {
                  label: () => localData()?.selectedPath || '默认收藏夹',
                  a11yLabel: fixed('选择收藏夹'),
                  height: ctlHeight,
                  maxWidth: () => Math.max(96, innerW() - 48),
                  grow: wrapToolbar,
                  palette,
                  interactions: props.interactions,
                  reduced: props.reduced,
                  onClick: (anchor) => props.store.openFolderSelectMenu(anchor),
                }),
                Show({
                  when: () => localData()?.canCreateChild === true,
                  children: (plusScope) =>
                    RoundIconButton(plusScope, {
                      icon: 'plus',
                      iconSize: 17.6,
                      size: ctlHeight,
                      a11yLabel: fixed('新建子收藏夹'),
                      palette,
                      interactions: props.interactions,
                      reduced: props.reduced,
                      onClick: (anchor) => props.store.createFolder('local', anchor),
                    }),
                }),
              ),
            children: (skelScope) =>
              Skeleton(skelScope, {
                width: fixed(140),
                height: ctlHeight,
                radius: () => ctlHeight() * 0.5,
                color: () => color4f(palette().soft),
              }),
          }),
          QueueBarView(headerScope, {
            loading: isDetailLoading,
            queueVisible: () =>
              props.store.queueVisible() &&
              ((localData()?.videos.length ?? 0) > 0 || isDetailLoading()),
            playable: props.store.hasPlayableVideos,
            pending: props.store.pending,
            hasMenu: () => localData()?.hasDetailMenu === true || isDetailLoading(),
            ctlHeight,
            palette,
            interactions: props.interactions,
            reduced: props.reduced,
            onPlayAll: () => props.store.playAll(),
            onEnqueueAll: () => props.store.enqueueAll(),
            onMenu: (anchor) => props.store.openDetailMenu('local', anchor),
          }),
        ),
      );
    }

    function renderFilterBar(): LimChild {
      const showFilter = computed(() => {
        const l = localData();
        return (
          l !== null &&
          (l.videos.length > 0 || props.store.localQuery().length > 0 || isDetailLoading())
        );
      });
      const wrapSearch = computed(() => opts.paneWidth() < 346);
      const inputHeight = computed(() => (isMobile() ? 44 : 38));
      const inputWidth = computed(() =>
        wrapSearch()
          ? opts.paneWidth()
          : Math.min(isMobile() ? opts.paneWidth() : 384, Math.max(160, opts.paneWidth() - 132)),
      );

      return Show({
        when: showFilter,
        children: () =>
          Show({
            when: isDetailLoading,
            fallback: (barScope) =>
              Flex(
                barScope,
                {
                  width: opts.paneWidth,
                  direction: () => (wrapSearch() ? 'column' : 'row'),
                  align: () => (wrapSearch() ? 'start' : 'center'),
                  justify: 'between',
                  gap: 10.4,
                  shrink: 0,
                },
                TextInput(barScope, {
                  value: props.store.localQuery,
                  onChange: (val) => props.store.setLocalQuery(val),
                  onSubmit: (val) => props.store.setLocalQuery(val),
                  onClear: () => props.store.setLocalQuery(''),
                  imeAction: 'search',
                  placeholder: fixed('搜收藏夹…'),
                  leadingIcon: fixed('search'),
                  clearable: fixed(true),
                  variant: 'filled',
                  width: inputWidth,
                  height: inputHeight,
                  radius: untrack(inputHeight) * 0.5,
                  fontSize: fixed(13),
                  a11yLabel: fixed('筛选当前收藏夹'),
                  palette,
                  interactions: props.interactions,
                  reduced: props.reduced,
                }),
                SelectPillButton(barScope, {
                  label: props.store.localSortLabel,
                  a11yLabel: fixed('排序方式'),
                  height: ctlHeight,
                  palette,
                  interactions: props.interactions,
                  reduced: props.reduced,
                  onClick: (anchor) => props.store.openSortMenu(anchor),
                }),
              ),
            children: (skelScope) =>
              Flex(
                skelScope,
                {
                  width: opts.paneWidth,
                  direction: () => (wrapSearch() ? 'column' : 'row'),
                  align: () => (wrapSearch() ? 'start' : 'center'),
                  justify: 'between',
                  gap: 10.4,
                  shrink: 0,
                },
                Skeleton(skelScope, {
                  width: inputWidth,
                  height: inputHeight,
                  radius: () => inputHeight() * 0.5,
                  color: () => color4f(palette().soft),
                }),
                Skeleton(skelScope, {
                  width: fixed(112),
                  height: ctlHeight,
                  radius: () => ctlHeight() * 0.5,
                  color: () => color4f(palette().soft),
                }),
              ),
          }),
      });
    }

    function renderChildFolderChips(): LimChild {
      return Show({
        when: () => (localData()?.childFolders.length ?? 0) > 0,
        children: (chipsScope) =>
          Row(
            chipsScope,
            { width: opts.paneWidth, wrap: true, gap: 8, shrink: 0 },
            For({
              each: () => localData()?.childFolders ?? [],
              key: (child) => child.id,
              children: (chipScope, child) =>
                Chip(chipScope, {
                  label: () => child().name,
                  icon: fixed('folder'),
                  palette,
                  interactions: props.interactions,
                  reduced: props.reduced,
                  pressInScroll: true,
                  onClick: () => props.store.selectFolder('local', child().id, isWide()),
                }),
            }),
          ),
      });
    }

    return VirtualList(paneScope, {
      items: rows,
      keyOf: (row) => row.key,
      fixedItemHeight: () => computeVideoRowHeight(opts.paneWidth(), props.width()),
      primary: true,
      viewportHeight: opts.listHeight,
      width: opts.listWidth,
      gap: videoRowGap,
      overscan: 3,
      padding: opts.listPadding,
      initialOffset: untrack(() => props.store.initialScrollY()),
      onController: props.onListController,
      header: (headerScope) =>
        Column(
          headerScope,
          {
            width: opts.paneWidth,
            gap: () => (isMobile() ? 16 : 20),
            padding: () => ({ bottom: isMobile() ? 16 : 20 }),
            shrink: 0,
          },
          opts.includeTopTabs ? renderTopTabs() : null,
          Show({
            when: () => initialFailure() === null,
            children: (hdrScope) =>
              Column(
                hdrScope,
                {
                  width: opts.paneWidth,
                  gap: () => (isMobile() ? 16 : 20),
                  shrink: 0,
                },
                renderToolbarCard(hdrScope),
                renderFilterBar(),
                renderChildFolderChips(),
              ),
          }),
          Show({
            when: refreshFailure,
            children: (refreshScope) =>
              RetryState(refreshScope, {
                failure: refreshFailure,
                onRetry: () => props.store.retry('refresh'),
                busy: props.store.pending,
                width: opts.paneWidth,
                palette,
                interactions: props.interactions,
                reduced: props.reduced,
                pressInScroll: true,
              }),
          }),
        ),
      renderItem: (rowScope, row) =>
        Grid(
          rowScope,
          { columns: videoCols, columnGap: 16, width: opts.paneWidth },
          Show({
            when: () => row().skeleton,
            fallback: () =>
              For({
                each: () => row().items,
                key: (v) => v.id || v.index,
                children: (tileScope, video) =>
                  LibraryVideoTile(tileScope, {
                    item: video,
                    scopeKind: 'local',
                    cardWidth: videoCardW,
                    viewportWidth: props.width,
                    coarse: props.store.coarse,
                    palette,
                    interactions: props.interactions,
                    reduced: props.reduced,
                    onOpen: () => props.store.openVideo(video().index),
                    onOpenAuthor: (mid) => props.store.openVideoAuthor(mid),
                    onMenu: (anchor) => props.store.openVideoMenu(video().index, anchor),
                    onRemove: () => props.store.removeVideo(video().index),
                  }),
              }),
            children: () =>
              For({
                each: () => row().skeletonSlots,
                key: (slot) => slot,
                children: (skelScope) =>
                  VideoTileSkeleton(skelScope, videoCardW, props.width, palette),
              }),
          }),
        ),
      footer: (footerScope) =>
        Column(
          footerScope,
          { width: opts.paneWidth, align: 'center', shrink: 0 },
          Show({
            when: initialFailure,
            children: (retryScope) =>
              RetryState(retryScope, {
                failure: initialFailure,
                onRetry: () => props.store.retry('initial'),
                busy: props.store.pending,
                width: opts.paneWidth,
                palette,
                interactions: props.interactions,
                reduced: props.reduced,
                pressInScroll: true,
              }),
          }),
          Show({
            when: () => {
              if (initialFailure() !== null) return false;
              const l = localData();
              if (l === null || isDetailLoading() || l.videos.length > 0) return false;
              return l.canClearQuery || l.childFolders.length === 0;
            },
            children: (emptyScope) =>
              Card(
                emptyScope,
                {
                  palette,
                  width: opts.paneWidth,
                  radius: fixed(16),
                  background: () => palette().surface,
                  style: fixed({ flexShrink: 0 }),
                },
                EmptyState(emptyScope, {
                  icon: fixed('favorites'),
                  title: () =>
                    localData()?.emptyText ||
                    (props.store.localQuery().length > 0
                      ? `当前收藏夹中没有匹配「${props.store.localQuery()}」的视频`
                      : '这个收藏夹还是空的'),
                  actionLabel: () => (localData()?.canClearQuery ? '清除筛选' : undefined),
                  onAction: () => {
                    if (localData()?.canClearQuery) {
                      props.store.setLocalQuery('');
                    }
                  },
                  palette,
                  interactions: props.interactions,
                  reduced: props.reduced,
                }),
              ),
          }),
          Show({
            when: appendFailure,
            children: (appendScope) =>
              Column(
                appendScope,
                { width: opts.paneWidth, padding: { top: 16, bottom: 8 }, shrink: 0 },
                RetryState(appendScope, {
                  failure: appendFailure,
                  onRetry: () => props.store.retry('append'),
                  busy: props.store.pending,
                  width: opts.paneWidth,
                  palette,
                  interactions: props.interactions,
                  reduced: props.reduced,
                  pressInScroll: true,
                }),
              ),
          }),
        ),
    });
  }

  // -------------------------------------------------------------------------
  // Local Branches (Mobile Folders / Mobile Detail / Wide Split)
  // -------------------------------------------------------------------------
  function renderLocalMobileFoldersBranch(branchScope: Scope): LimChild {
    const localData = computed(() => props.store.local());
    const cardW = computed(() => Math.max(80, (contentWidth() - 12) * 0.5));

    return ScrollView(
      branchScope,
      {
        axes: 'vertical',
        primary: true,
        width: props.width,
        height: props.viewportHeight,
        contentStyle: () => {
          const g = geometry();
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
      renderTopTabs(),
      Show({
        when: refreshFailure,
        children: (refreshScope) =>
          Column(
            refreshScope,
            { width: contentWidth, padding: { bottom: 16 }, shrink: 0 },
            RetryState(refreshScope, {
              failure: refreshFailure,
              onRetry: () => props.store.retry('refresh'),
              busy: props.store.pending,
              width: contentWidth,
              palette,
              interactions: props.interactions,
              reduced: props.reduced,
              pressInScroll: true,
            }),
          ),
      }),
      Show({
        when: initialFailure,
        fallback: () =>
          Show({
            when: () =>
              (localData()?.folders.length ?? 0) === 0 &&
              (localData()?.loading === true || props.store.loading()),
            fallback: (readyScope) =>
              Column(
                readyScope,
                { width: contentWidth, gap: 12, shrink: 0 },
                Row(
                  readyScope,
                  {
                    width: contentWidth,
                    height: HIT_TARGET_MIN,
                    align: 'center',
                    justify: 'between',
                  },
                  Text(readyScope, {
                    text: fixed('我的收藏夹'),
                    fontSize: fixed(15),
                    fontWeight: fixed(600),
                    color: () => color4f(palette().ink),
                    maxLines: fixed(1),
                  }),
                  Show({
                    when: () => localData()?.canCreate === true,
                    children: (plusScope) =>
                      RoundIconButton(plusScope, {
                        icon: 'plus',
                        iconSize: 19,
                        size: fixed(HIT_TARGET_MIN),
                        a11yLabel: fixed('新建收藏夹'),
                        palette,
                        interactions: props.interactions,
                        reduced: props.reduced,
                        onClick: (anchor) => props.store.createFolder('local', anchor),
                      }),
                  }),
                ),
                Grid(
                  readyScope,
                  { columns: 2, columnGap: 12, rowGap: 20, width: contentWidth },
                  For({
                    each: () => localData()?.folders ?? [],
                    key: (folder) => folder.id,
                    children: (cardScope, folder) =>
                      StackedFolderCard(cardScope, {
                        folder,
                        cardWidth: cardW,
                        palette,
                        interactions: props.interactions,
                        reduced: props.reduced,
                        onSelect: () => props.store.selectFolder('local', folder().id, false),
                        onMenu: (anchor) =>
                          props.store.openFolderMenu('local', folder().id, anchor),
                      }),
                  }),
                ),
              ),
            children: (skelScope) =>
              StackedFolderSkeletonGrid(skelScope, '我的收藏夹', contentWidth, palette),
          }),
        children: (retryScope) =>
          RetryState(retryScope, {
            failure: initialFailure,
            onRetry: () => props.store.retry('initial'),
            busy: props.store.pending,
            width: contentWidth,
            palette,
            interactions: props.interactions,
            reduced: props.reduced,
            pressInScroll: true,
          }),
      }),
      Show({
        when: appendFailure,
        children: (appendScope) =>
          Column(
            appendScope,
            { width: contentWidth, padding: { top: 16, bottom: 8 }, shrink: 0 },
            RetryState(appendScope, {
              failure: appendFailure,
              onRetry: () => props.store.retry('append'),
              busy: props.store.pending,
              width: contentWidth,
              palette,
              interactions: props.interactions,
              reduced: props.reduced,
              pressInScroll: true,
            }),
          ),
      }),
    );
  }

  function renderLocalWideBranch(branchScope: Scope): LimChild {
    const localData = computed(() => props.store.local());
    const railW = computed(() => computeLocalRailWidth(contentWidth()));
    const detailW = computed(() => Math.max(240, contentWidth() - railW() - RAIL_GAP));
    const railScrollH = computed(() => Math.max(144, splitBodyHeight() - 52 - 24));
    const splitTracks = computed(() => makeSplitGridTracks(railW()));

    function renderLocalRailRow(
      rowScope: Scope,
      folder: Accessor<FavoritesFolderItemProjection>,
    ): LimChild {
      const isSelected = computed(
        () => folder().active || folder().id === localData()?.activeFolderId,
      );
      const interactive = useInteractive(rowScope, props.interactions, {
        onClick: () => {
          props.store.selectFolder('local', folder().id, true);
        },
        onContextMenu: (handle, pointer) => {
          if (folder().hasMenu) {
            props.store.openFolderMenu(
              'local',
              folder().id,
              resolveAnchorBoxTuple(handle, pointer, railW(), 60),
            );
          }
        },
        trackPress: true,
        trackHover: true,
        pressInScroll: true,
        a11y: () => ({
          role: A11yRole.Button,
          label: folder().title,
          selected: isSelected(),
        }),
      });

      return LimNode(
        {
          style: computed<TaffyStyle>(() => ({
            display: t.Display.Flex,
            flexDirection: t.FlexDirection.Row,
            alignItems: t.AlignItems.Center,
            flexShrink: 0,
            gap: { width: t.LengthPercentage.length(10) },
            padding: {
              left: t.LengthPercentage.length(10),
              right: t.LengthPercentage.length(10),
            },
            size: { width: t.Dimension.length(railW()), height: t.Dimension.length(60) },
          })),
          visual: () => {
            const p = palette();
            const active = isSelected();
            const hovered = !props.reduced() && interactive.hovered();
            const w = railW();
            const shape: NodeShape = {
              kind: 'RRect',
              rect: { x: 0, y: 0, width: w, height: 60 },
              radius: 16,
            };
            const bg = active ? p.surface : hovered ? p.hover : undefined;
            const spec: VisualSpec = {
              shape,
              hit: HitMode.Auto,
              ...(bg !== undefined
                ? { underlay: [{ op: 'shape', paint: { color: color4f(bg), antiAlias: true } }] }
                : {}),
            };
            if (interactive.pressed()) spec.layer = { opacity: 0.78 };
            return spec;
          },
          attach: interactive.attach,
        },
        LimNode(
          {
            style: fixed({
              display: t.Display.Flex,
              alignItems: t.AlignItems.Center,
              justifyContent: t.JustifyContent.Center,
              flexShrink: 0,
              size: { width: t.Dimension.length(40), height: t.Dimension.length(40) },
            }),
            visual: () => ({
              shape: { kind: 'RRect', rect: { x: 0, y: 0, width: 40, height: 40 }, radius: 10 },
              clip: ClipScope.Children,
              hit: HitMode.IgnoreSubtree,
              underlay: [
                { op: 'shape', paint: { color: color4f(palette().soft), antiAlias: true } },
              ],
            }),
          },
          Show({
            when: () => folder().coverAsset.length > 0,
            fallback: (fbScope) =>
              Icon(fbScope, {
                name: fixed('favorites'),
                size: fixed(20),
                color: () => color4f(palette().muted),
              }),
            children: (imgScope) =>
              Image(imgScope, {
                assetKey: () => folder().coverAsset,
                role: fixed('thumbnail'),
                width: fixed(40),
                height: fixed(40),
                radius: fixed(10),
                backdrop: () => color4f(palette().soft),
              }),
          }),
        ),
        Column(
          rowScope,
          { grow: 1, shrink: 1, minWidth: 0, gap: 3 },
          Text(rowScope, {
            text: () => folder().title,
            fontSize: fixed(14),
            fontWeight: () => (isSelected() ? 600 : 400),
            color: () => color4f(palette().ink),
            maxLines: fixed(1),
            ellipsis: fixed(true),
          }),
          Text(rowScope, {
            text: () => folder().countText || folder().meta,
            fontSize: fixed(12),
            color: () => color4f(palette().muted),
            maxLines: fixed(1),
            ellipsis: fixed(true),
          }),
        ),
      );
    }

    return Column(
      branchScope,
      {
        width: props.width,
        height: props.viewportHeight,
        padding: () => ({
          top: geometry().paddingTop,
          left: geometry().paddingLeft,
          right: geometry().paddingRight,
        }),
      },
      renderTopTabs(),
      Grid(
        branchScope,
        {
          columns: splitTracks,
          columnGap: RAIL_GAP,
          width: contentWidth,
          height: splitBodyHeight,
          align: 'start',
        },
        // Left Rail (180-256dp)
        Column(
          branchScope,
          { width: railW, height: splitBodyHeight, shrink: 0 },
          Row(
            branchScope,
            { width: railW, height: HIT_TARGET_MIN, align: 'center', justify: 'between' },
            Text(branchScope, {
              text: fixed('我的收藏夹'),
              fontSize: fixed(15),
              fontWeight: fixed(600),
              color: () => color4f(palette().ink),
              maxLines: fixed(1),
            }),
            Show({
              when: () => localData()?.canCreate === true,
              children: (plusScope) =>
                RoundIconButton(plusScope, {
                  icon: 'plus',
                  iconSize: 18,
                  size: fixed(HIT_TARGET_MIN),
                  a11yLabel: fixed('新建收藏夹'),
                  palette,
                  interactions: props.interactions,
                  reduced: props.reduced,
                  onClick: (anchor) => props.store.createFolder('local', anchor),
                }),
            }),
          ),
          Spacer({ height: 8 }),
          Show({
            when: () =>
              (localData()?.folders.length ?? 0) === 0 &&
              (localData()?.loading === true || props.store.loading()),
            fallback: (railListScope) =>
              ScrollView(
                railListScope,
                { axes: 'vertical', width: railW, height: railScrollH },
                Column(
                  railListScope,
                  { width: railW, gap: 4, shrink: 0 },
                  For({
                    each: () => localData()?.folders ?? [],
                    key: (folder) => folder.id,
                    children: (rowScope, folder) => renderLocalRailRow(rowScope, folder),
                  }),
                ),
              ),
            children: (skelScope) =>
              Column(
                skelScope,
                { width: railW, gap: 4, shrink: 0 },
                For({
                  each: () => FOLDER_SKELETON_INDICES,
                  key: (idx) => idx,
                  children: (rScope) =>
                    Row(
                      rScope,
                      {
                        width: railW,
                        height: 60,
                        align: 'center',
                        gap: 10,
                        padding: { left: 10, right: 10 },
                      },
                      Skeleton(rScope, {
                        width: fixed(40),
                        height: fixed(40),
                        radius: fixed(10),
                        color: () => color4f(palette().soft),
                      }),
                      Column(
                        rScope,
                        { grow: 1, shrink: 1, minWidth: 0, gap: 8 },
                        Skeleton(rScope, {
                          width: () => Math.max(40, (railW() - 76) * 0.72),
                          height: fixed(13),
                          radius: fixed(6),
                          color: () => color4f(palette().soft),
                        }),
                        Skeleton(rScope, {
                          width: () => Math.max(30, (railW() - 76) * 0.45),
                          height: fixed(11),
                          radius: fixed(6),
                          color: () => color4f(palette().soft),
                        }),
                      ),
                    ),
                }),
              ),
          }),
        ),
        // Right Detail Pane
        renderLocalDetailPane(branchScope, {
          paneWidth: detailW,
          listWidth: detailW,
          listHeight: splitBodyHeight,
          listPadding: () => ({ bottom: geometry().paddingBottom }),
          includeTopTabs: false,
        }),
      ),
    );
  }

  // -------------------------------------------------------------------------
  // Cloud Detail VirtualList (shared by mobile detail, wide right pane, & external)
  // -------------------------------------------------------------------------
  function renderCloudDetailPane(
    paneScope: Scope,
    opts: {
      readonly paneWidth: Accessor<number>;
      readonly listWidth: Accessor<number>;
      readonly listHeight: Accessor<number>;
      readonly listPadding: Accessor<SpacingInput>;
      readonly includeTopTabs: boolean;
      readonly showBackButton: Accessor<boolean>;
    },
  ): LimChild {
    const cloudData = computed(() => props.store.cloud());
    const videoCols = computed(() => computeVideoGridColumns(opts.paneWidth(), props.width()));
    const videoCardW = computed(() => {
      const cols = videoCols();
      return cols <= 1 ? opts.paneWidth() : (opts.paneWidth() - 16 * (cols - 1)) / cols;
    });
    const videoRowGap = computed(() => (isMobile() ? 18.4 : 21.6));
    const isInitialLoading = computed(() => {
      const c = cloudData();
      return c !== null && !c.resourcesError && c.loading && c.videos.length === 0;
    });
    const orderFadeSlot = createTabContentFade(paneScope, props.store.cloudOrder, props.reduced);

    const rows = computed(() => {
      const c = cloudData();
      if (c === null || c.resourcesError || initialFailure() !== null) return [];
      return buildVideoRowSlices(c.videos, isInitialLoading(), videoCols(), 'cloud-vid');
    });

    function renderCloudHeaderCard(headerScope: Scope): LimChild {
      const padX = computed(() => (isMobile() ? 15.4 : 18.6));
      const padY = computed(() => (isMobile() ? 13.8 : 15.4));
      const innerW = computed(() => Math.max(1, opts.paneWidth() - padX() * 2));
      const wrapHeader = computed(() => isMobile() || innerW() < 520);

      return Card(
        headerScope,
        {
          palette,
          width: opts.paneWidth,
          radius: fixed(16),
          background: () => palette().surface,
          padding: () => ({ top: padY(), bottom: padY(), left: padX(), right: padX() }),
          style: fixed({ flexShrink: 0 }),
        },
        Flex(
          headerScope,
          {
            width: innerW,
            direction: () => (wrapHeader() ? 'column' : 'row'),
            align: () => (wrapHeader() ? 'start' : 'center'),
            justify: 'between',
            gap: () => (wrapHeader() ? 13.6 : 16),
            shrink: 0,
          },
          Show({
            when: () => isInitialLoading() && (cloudData()?.detailTitle.length ?? 0) === 0,
            fallback: (titleScope) =>
              Column(
                titleScope,
                { grow: 1, shrink: 1, minWidth: 0, gap: 4 },
                Row(
                  titleScope,
                  { width: '100%', align: 'center', gap: 7 },
                  Text(titleScope, {
                    text: () => cloudData()?.detailTitle ?? '',
                    fontSize: fixed(16),
                    fontWeight: fixed(600),
                    color: () => color4f(palette().ink),
                    maxLines: fixed(1),
                    ellipsis: fixed(true),
                    style: fixed({ flexShrink: 1, minSize: { width: t.Dimension.length(0) } }),
                    a11yRole: fixed(A11yRole.Heading),
                    a11yLevel: fixed(2),
                  }),
                  Show({
                    when: () => cloudData()?.detailPrivate === true,
                    children: (lockScope) =>
                      Icon(lockScope, {
                        name: fixed('lock'),
                        size: fixed(14),
                        color: () => color4f(palette().muted),
                      }),
                  }),
                ),
                Show({
                  when: () => (cloudData()?.detailSubtitle.length ?? 0) > 0,
                  children: (subScope) =>
                    Text(subScope, {
                      text: () => cloudData()?.detailSubtitle ?? '',
                      fontSize: fixed(12),
                      color: () => color4f(palette().muted),
                      maxLines: fixed(1),
                      ellipsis: fixed(true),
                    }),
                }),
                Show({
                  when: () => (cloudData()?.detailIntro.length ?? 0) > 0,
                  children: (introScope) =>
                    Text(introScope, {
                      text: () => cloudData()?.detailIntro ?? '',
                      fontSize: fixed(13),
                      color: () => color4f(palette().secondary),
                      maxLines: fixed(2),
                      ellipsis: fixed(true),
                    }),
                }),
              ),
            children: (skelScope) =>
              Column(
                skelScope,
                { grow: 1, shrink: 1, minWidth: 0, gap: 8 },
                Skeleton(skelScope, {
                  width: () => Math.min(180, innerW() * 0.55),
                  height: fixed(18),
                  radius: fixed(6),
                  color: () => color4f(palette().soft),
                }),
                Skeleton(skelScope, {
                  width: () => Math.min(110, innerW() * 0.35),
                  height: fixed(13),
                  radius: fixed(6),
                  color: () => color4f(palette().soft),
                }),
              ),
          }),
          QueueBarView(headerScope, {
            loading: isInitialLoading,
            queueVisible: props.store.queueVisible,
            playable: props.store.hasPlayableVideos,
            pending: props.store.pending,
            hasMenu: () => cloudData()?.hasDetailMenu === true || isInitialLoading(),
            ctlHeight,
            palette,
            interactions: props.interactions,
            reduced: props.reduced,
            onPlayAll: () => props.store.playAll(),
            onEnqueueAll: () => props.store.enqueueAll(),
            onMenu: (anchor) => props.store.openDetailMenu('cloud', anchor),
          }),
        ),
      );
    }

    function renderCloudOrderAndSearch(): LimChild {
      const showControls = computed(() => {
        const c = cloudData();
        if (c === null || c.resourcesError) return false;
        return (
          c.mediaCount > 0 ||
          props.store.cloudKeyword().length > 0 ||
          c.videos.length > 0 ||
          isInitialLoading()
        );
      });
      const showSearch = computed(() => cloudData()?.showSearch === true);
      const wrapSearch = computed(() => isMobile() || opts.paneWidth() < 544);
      const inputHeight = computed(() => (isMobile() ? 42 : 38));
      const inputWidth = computed(() =>
        isMobile() ? opts.paneWidth() : Math.min(288, opts.paneWidth()),
      );

      return Show({
        when: showControls,
        children: () =>
          Show({
            when: isInitialLoading,
            fallback: (barScope) =>
              Flex(
                barScope,
                {
                  width: opts.paneWidth,
                  direction: () => (wrapSearch() ? 'column' : 'row'),
                  align: () => (wrapSearch() ? 'start' : 'center'),
                  justify: 'between',
                  gap: () => (isMobile() ? 8.8 : 10.4),
                  shrink: 0,
                },
                Row(
                  barScope,
                  { wrap: true, align: 'center', gap: 6, shrink: 0 },
                  For({
                    each: () => cloudData()?.orders ?? [],
                    key: (opt) => opt.id,
                    children: (chipScope, opt) =>
                      Chip(chipScope, {
                        label: () => opt().label,
                        selected: () => opt().active,
                        palette,
                        interactions: props.interactions,
                        reduced: props.reduced,
                        pressInScroll: true,
                        onClick: () => props.store.setCloudOrder(opt().id as CloudOrderId),
                      }),
                  }),
                ),
                Show({
                  when: showSearch,
                  children: (searchScope) =>
                    TextInput(searchScope, {
                      value: props.store.cloudKeyword,
                      onChange: (kw) => props.store.setCloudKeyword(kw),
                      onSubmit: (kw) => props.store.setCloudKeyword(kw),
                      onClear: () => props.store.setCloudKeyword(''),
                      imeAction: 'search',
                      placeholder: fixed('搜收藏夹…'),
                      leadingIcon: fixed('search'),
                      clearable: fixed(true),
                      variant: 'filled',
                      width: inputWidth,
                      height: inputHeight,
                      radius: untrack(inputHeight) * 0.5,
                      fontSize: fixed(13),
                      a11yLabel: fixed('搜索云端收藏夹'),
                      palette,
                      interactions: props.interactions,
                      reduced: props.reduced,
                    }),
                }),
              ),
            children: (skelScope) =>
              Flex(
                skelScope,
                {
                  width: opts.paneWidth,
                  direction: () => (wrapSearch() ? 'column' : 'row'),
                  align: () => (wrapSearch() ? 'start' : 'center'),
                  justify: 'between',
                  gap: 10,
                  shrink: 0,
                },
                Skeleton(skelScope, {
                  width: () => Math.min(236, opts.paneWidth()),
                  height: fixed(36),
                  radius: fixed(18),
                  color: () => color4f(palette().soft),
                }),
                Show({
                  when: showSearch,
                  children: (sSkelScope) =>
                    Skeleton(sSkelScope, {
                      width: inputWidth,
                      height: inputHeight,
                      radius: () => inputHeight() * 0.5,
                      color: () => color4f(palette().soft),
                    }),
                }),
              ),
          }),
      });
    }

    return VirtualList(paneScope, {
      items: rows,
      keyOf: (row) => row.key,
      fixedItemHeight: () => computeVideoRowHeight(opts.paneWidth(), props.width()),
      primary: true,
      viewportHeight: opts.listHeight,
      width: opts.listWidth,
      gap: videoRowGap,
      overscan: 3,
      padding: opts.listPadding,
      initialOffset: untrack(() => props.store.initialScrollY()),
      onEndReached: () => props.store.loadMore(),
      onController: props.onListController,
      header: (headerScope) =>
        Column(
          headerScope,
          {
            width: opts.paneWidth,
            gap: 18.4,
            padding: { bottom: 18.4 },
            shrink: 0,
          },
          opts.includeTopTabs ? renderTopTabs() : null,
          Show({
            when: opts.showBackButton,
            children: (backScope) =>
              Row(
                backScope,
                { width: opts.paneWidth, align: 'center', shrink: 0 },
                Button(backScope, {
                  variant: 'ghost',
                  icon: fixed('back'),
                  iconSize: fixed(17.6),
                  label: fixed('返回收藏夹'),
                  fontSize: fixed(13),
                  fontWeight: fixed(500),
                  color: () => palette().muted,
                  minHitHeight: 40,
                  palette,
                  interactions: props.interactions,
                  reduced: props.reduced,
                  onClick: () => props.store.back(),
                  style: fixed({
                    gap: { width: t.LengthPercentage.length(5.6) },
                    padding: { right: t.LengthPercentage.length(12) },
                  }),
                }),
              ),
          }),
          Show({
            when: () => cloudData()?.resourcesError !== true && initialFailure() === null,
            children: (detailHdrScope) =>
              Column(
                detailHdrScope,
                { width: opts.paneWidth, gap: 18.4, shrink: 0 },
                renderCloudHeaderCard(detailHdrScope),
                renderCloudOrderAndSearch(),
              ),
          }),
          Show({
            when: refreshFailure,
            children: (refreshScope) =>
              RetryState(refreshScope, {
                failure: refreshFailure,
                onRetry: () => props.store.retry('refresh'),
                busy: props.store.pending,
                width: opts.paneWidth,
                palette,
                interactions: props.interactions,
                reduced: props.reduced,
                pressInScroll: true,
              }),
          }),
        ),
      renderItem: (rowScope, row) =>
        Grid(
          rowScope,
          {
            columns: videoCols,
            columnGap: 16,
            width: opts.paneWidth,
            visual: () => ({
              hit: HitMode.PassThroughSelf,
              ...(orderFadeSlot.active() ? { layer: { opacity: orderFadeSlot.handle } } : {}),
            }),
          },
          Show({
            when: () => row().skeleton,
            fallback: () =>
              For({
                each: () => row().items,
                key: (v) => v.id || v.index,
                children: (tileScope, video) =>
                  LibraryVideoTile(tileScope, {
                    item: video,
                    scopeKind: 'cloud',
                    cardWidth: videoCardW,
                    viewportWidth: props.width,
                    coarse: props.store.coarse,
                    palette,
                    interactions: props.interactions,
                    reduced: props.reduced,
                    onOpen: () => props.store.openVideo(video().index),
                    onOpenAuthor: (mid) => props.store.openVideoAuthor(mid),
                    onMenu: (anchor) => props.store.openVideoMenu(video().index, anchor),
                    onRemove: () => props.store.removeVideo(video().index),
                  }),
              }),
            children: () =>
              For({
                each: () => row().skeletonSlots,
                key: (slot) => slot,
                children: (skelScope) =>
                  VideoTileSkeleton(skelScope, videoCardW, props.width, palette),
              }),
          }),
        ),
      footer: (footerScope) =>
        Column(
          footerScope,
          { width: opts.paneWidth, align: 'center', shrink: 0 },
          Show({
            when: initialFailure,
            children: (retryScope) =>
              RetryState(retryScope, {
                failure: initialFailure,
                onRetry: () => props.store.retry('initial'),
                busy: props.store.pending,
                width: opts.paneWidth,
                palette,
                interactions: props.interactions,
                reduced: props.reduced,
                pressInScroll: true,
              }),
          }),
          Show({
            when: () => initialFailure() === null && cloudData()?.resourcesError === true,
            children: (errScope) =>
              Card(
                errScope,
                {
                  palette,
                  width: opts.paneWidth,
                  radius: fixed(16),
                  background: () => palette().surface,
                },
                EmptyState(errScope, {
                  icon: fixed('cloud'),
                  title: fixed('暂时无法加载收藏夹视频'),
                  actionLabel: fixed('重试'),
                  onAction: () => props.store.refresh(),
                  palette,
                  interactions: props.interactions,
                  reduced: props.reduced,
                }),
              ),
          }),
          Show({
            when: () => {
              const c = cloudData();
              return (
                initialFailure() === null &&
                c !== null &&
                !c.resourcesError &&
                !c.loading &&
                c.videos.length === 0
              );
            },
            children: (emptyScope) =>
              Card(
                emptyScope,
                {
                  palette,
                  width: opts.paneWidth,
                  radius: fixed(16),
                  background: () => palette().surface,
                },
                EmptyState(emptyScope, {
                  icon: fixed('cloud'),
                  title: () => {
                    const c = cloudData();
                    if (c !== null && c.emptyText.length > 0) return c.emptyText;
                    const kw = props.store.cloudKeyword();
                    return kw.length > 0 ? `未找到包含「${kw}」的收藏视频` : '这个收藏夹还是空的';
                  },
                  actionLabel: () =>
                    props.store.cloudKeyword().length > 0 ? '清除搜索' : undefined,
                  onAction: () => {
                    if (props.store.cloudKeyword().length > 0) {
                      props.store.setCloudKeyword('');
                    }
                  },
                  palette,
                  interactions: props.interactions,
                  reduced: props.reduced,
                }),
              ),
          }),
          Show({
            when: appendFailure,
            children: (appendScope) =>
              Column(
                appendScope,
                { width: opts.paneWidth, padding: { top: 16, bottom: 8 }, shrink: 0 },
                RetryState(appendScope, {
                  failure: appendFailure,
                  onRetry: () => props.store.retry('append'),
                  busy: props.store.pending,
                  width: opts.paneWidth,
                  palette,
                  interactions: props.interactions,
                  reduced: props.reduced,
                  pressInScroll: true,
                }),
              ),
          }),
          Show({
            when: () => {
              const c = cloudData();
              return (
                initialFailure() === null &&
                appendFailure() === null &&
                c !== null &&
                !c.resourcesError &&
                c.hasMore &&
                c.loading &&
                c.videos.length > 0
              );
            },
            children: (moreScope) =>
              Column(
                moreScope,
                { width: '100%', align: 'center', padding: { top: 18, bottom: 8 } },
                Text(moreScope, {
                  text: fixed('加载更多…'),
                  fontSize: fixed(TYPOGRAPHY.micro),
                  color: () => color4f(palette().muted),
                  align: fixed('center'),
                }),
              ),
          }),
          Show({
            when: () => {
              const c = cloudData();
              return (
                initialFailure() === null &&
                appendFailure() === null &&
                c !== null &&
                !c.resourcesError &&
                !c.hasMore &&
                !c.loading &&
                c.videos.length > 0 &&
                c.footerText.length > 0
              );
            },
            children: (endScope) =>
              Column(
                endScope,
                { width: '100%', align: 'center', padding: { top: 18, bottom: 8 } },
                Text(endScope, {
                  text: () => cloudData()?.footerText ?? '',
                  fontSize: fixed(TYPOGRAPHY.micro),
                  color: () => color4f(palette().muted),
                  align: fixed('center'),
                }),
              ),
          }),
        ),
    });
  }

  // -------------------------------------------------------------------------
  // Cloud Branches (Mobile Folders / Mobile Detail / Wide Split / Wide External)
  // -------------------------------------------------------------------------
  function renderCloudMobileFoldersBranch(branchScope: Scope): LimChild {
    const cloudData = computed(() => props.store.cloud());
    const cardW = computed(() => Math.max(80, (contentWidth() - 12) * 0.5));

    return ScrollView(
      branchScope,
      {
        axes: 'vertical',
        primary: true,
        width: props.width,
        height: props.viewportHeight,
        contentStyle: () => {
          const g = geometry();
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
      renderTopTabs(),
      Show({
        when: refreshFailure,
        children: (refreshScope) =>
          Column(
            refreshScope,
            { width: contentWidth, padding: { bottom: 16 }, shrink: 0 },
            RetryState(refreshScope, {
              failure: refreshFailure,
              onRetry: () => props.store.retry('refresh'),
              busy: props.store.pending,
              width: contentWidth,
              palette,
              interactions: props.interactions,
              reduced: props.reduced,
              pressInScroll: true,
            }),
          ),
      }),
      Show({
        when: initialFailure,
        fallback: () =>
          Show({
            when: () =>
              (cloudData()?.folders.length ?? 0) === 0 &&
              (cloudData()?.loading === true || props.store.loading()),
            fallback: () =>
              Show({
                when: () => (cloudData()?.folders.length ?? 0) > 0,
                fallback: (emptyScope) =>
                  Card(
                    emptyScope,
                    {
                      palette,
                      width: contentWidth,
                      radius: fixed(16),
                      background: () => palette().surface,
                    },
                    EmptyState(emptyScope, {
                      icon: fixed('cloud'),
                      title: fixed('还没有创建 B 站收藏夹'),
                      actionLabel: () => (cloudData()?.canCreate ? '新建收藏夹' : undefined),
                      onAction: () => props.store.createFolder('cloud'),
                      palette,
                      interactions: props.interactions,
                      reduced: props.reduced,
                    }),
                  ),
                children: (groupsScope) =>
                  Column(
                    groupsScope,
                    { width: contentWidth, gap: 24, shrink: 0 },
                    // Group 1: 我创建的
                    Column(
                      groupsScope,
                      { width: contentWidth, gap: 12, shrink: 0 },
                      Row(
                        groupsScope,
                        {
                          width: contentWidth,
                          height: HIT_TARGET_MIN,
                          align: 'center',
                          justify: 'between',
                        },
                        Text(groupsScope, {
                          text: fixed('我创建的'),
                          fontSize: fixed(15),
                          fontWeight: fixed(600),
                          color: () => color4f(palette().ink),
                          maxLines: fixed(1),
                        }),
                        Show({
                          when: () => cloudData()?.canCreate === true,
                          children: (plusScope) =>
                            RoundIconButton(plusScope, {
                              icon: 'plus',
                              iconSize: 19,
                              size: fixed(HIT_TARGET_MIN),
                              a11yLabel: fixed('新建云端收藏夹'),
                              palette,
                              interactions: props.interactions,
                              reduced: props.reduced,
                              onClick: (anchor) => props.store.createFolder('cloud', anchor),
                            }),
                        }),
                      ),
                      Grid(
                        groupsScope,
                        { columns: 2, columnGap: 12, rowGap: 20, width: contentWidth },
                        For({
                          each: props.store.cloudCreatedFolders,
                          key: (folder) => folder.id,
                          children: (cardScope, folder) =>
                            StackedFolderCard(cardScope, {
                              folder,
                              cardWidth: cardW,
                              palette,
                              interactions: props.interactions,
                              reduced: props.reduced,
                              onSelect: () => props.store.selectFolder('cloud', folder().id, false),
                              onMenu: (anchor) =>
                                props.store.openFolderMenu('cloud', folder().id, anchor),
                            }),
                        }),
                      ),
                    ),
                    // Group 2: 我订阅的
                    Show({
                      when: () => props.store.cloudSubscribedFolders().length > 0,
                      children: (subScope) =>
                        Column(
                          subScope,
                          { width: contentWidth, gap: 12, shrink: 0 },
                          Row(
                            subScope,
                            { width: contentWidth, height: HIT_TARGET_MIN, align: 'center' },
                            Text(subScope, {
                              text: fixed('我订阅的'),
                              fontSize: fixed(15),
                              fontWeight: fixed(600),
                              color: () => color4f(palette().ink),
                              maxLines: fixed(1),
                            }),
                          ),
                          Grid(
                            subScope,
                            { columns: 2, columnGap: 12, rowGap: 20, width: contentWidth },
                            For({
                              each: props.store.cloudSubscribedFolders,
                              key: (folder) => folder.id,
                              children: (cardScope, folder) =>
                                StackedFolderCard(cardScope, {
                                  folder,
                                  cardWidth: cardW,
                                  palette,
                                  interactions: props.interactions,
                                  reduced: props.reduced,
                                  onSelect: () =>
                                    props.store.selectFolder('cloud', folder().id, false),
                                  onMenu: (anchor) =>
                                    props.store.openFolderMenu('cloud', folder().id, anchor),
                                }),
                            }),
                          ),
                        ),
                    }),
                  ),
              }),
            children: (skelScope) =>
              StackedFolderSkeletonGrid(skelScope, '我创建的', contentWidth, palette),
          }),
        children: (retryScope) =>
          RetryState(retryScope, {
            failure: initialFailure,
            onRetry: () => props.store.retry('initial'),
            busy: props.store.pending,
            width: contentWidth,
            palette,
            interactions: props.interactions,
            reduced: props.reduced,
            pressInScroll: true,
          }),
      }),
      Show({
        when: appendFailure,
        children: (appendScope) =>
          Column(
            appendScope,
            { width: contentWidth, padding: { top: 16, bottom: 8 }, shrink: 0 },
            RetryState(appendScope, {
              failure: appendFailure,
              onRetry: () => props.store.retry('append'),
              busy: props.store.pending,
              width: contentWidth,
              palette,
              interactions: props.interactions,
              reduced: props.reduced,
              pressInScroll: true,
            }),
          ),
      }),
    );
  }

  function renderCloudWideSplitBranch(branchScope: Scope): LimChild {
    const cloudData = computed(() => props.store.cloud());
    const detailW = computed(() =>
      Math.max(240, contentWidth() - FAVORITES_CLOUD_RAIL_WIDTH - RAIL_GAP),
    );
    const railInnerW = FAVORITES_CLOUD_RAIL_WIDTH - 29.2;
    const railScrollH = computed(() => Math.max(120, splitBodyHeight() - 88));
    const splitTracks = makeSplitGridTracks(FAVORITES_CLOUD_RAIL_WIDTH);

    function renderCloudRailRow(
      rowScope: Scope,
      folder: Accessor<FavoritesFolderItemProjection>,
    ): LimChild {
      const isSelected = computed(
        () => folder().active || folder().id === cloudData()?.activeFolderId,
      );
      const interactive = useInteractive(rowScope, props.interactions, {
        onClick: () => {
          props.store.selectFolder('cloud', folder().id, true);
        },
        onContextMenu: (handle, pointer) => {
          if (folder().hasMenu) {
            props.store.openFolderMenu(
              'cloud',
              folder().id,
              resolveAnchorBoxTuple(handle, pointer, railInnerW, 56),
            );
          }
        },
        trackPress: true,
        trackHover: true,
        pressInScroll: true,
        a11y: () => ({
          role: A11yRole.Button,
          label: folder().title,
          selected: isSelected(),
        }),
      });

      return LimNode(
        {
          style: fixed<TaffyStyle>({
            display: t.Display.Flex,
            flexDirection: t.FlexDirection.Row,
            alignItems: t.AlignItems.Center,
            flexShrink: 0,
            gap: { width: t.LengthPercentage.length(10.4) },
            padding: {
              left: t.LengthPercentage.length(9.8),
              right: t.LengthPercentage.length(9.8),
              top: t.LengthPercentage.length(8.2),
              bottom: t.LengthPercentage.length(8.2),
            },
            size: { width: t.Dimension.length(railInnerW), height: t.Dimension.length(56) },
          }),
          visual: () => {
            const p = palette();
            const active = isSelected();
            const hovered = !props.reduced() && interactive.hovered();
            const shape: NodeShape = {
              kind: 'RRect',
              rect: { x: 0, y: 0, width: railInnerW, height: 56 },
              radius: 10,
            };
            const underlay: DrawOp[] = [];
            if (active) {
              underlay.push(
                { op: 'shape', paint: { color: color4f(p.soft), antiAlias: true } },
                {
                  op: 'shape',
                  geometry: {
                    kind: 'RRect',
                    rect: { x: 0.5, y: 0.5, width: railInnerW - 1, height: 55 },
                    radius: 9.5,
                  },
                  paint: {
                    style: 'Stroke',
                    strokeWidth: 1,
                    color: color4f(p.line),
                    antiAlias: true,
                  },
                },
              );
            } else if (hovered) {
              underlay.push({ op: 'shape', paint: { color: color4f(p.hover), antiAlias: true } });
            }
            const spec: VisualSpec = {
              shape,
              hit: HitMode.Auto,
              ...(underlay.length > 0 ? { underlay } : {}),
            };
            if (interactive.pressed()) spec.layer = { opacity: 0.78 };
            return spec;
          },
          attach: interactive.attach,
        },
        // 56x31.5 (16:9) Thumbnail with fallback folder icon
        LimNode(
          {
            style: fixed({
              display: t.Display.Flex,
              position: t.Position.Relative,
              alignItems: t.AlignItems.Center,
              justifyContent: t.JustifyContent.Center,
              flexShrink: 0,
              size: { width: t.Dimension.length(56), height: t.Dimension.length(31.5) },
            }),
            visual: () => ({
              shape: { kind: 'RRect', rect: { x: 0, y: 0, width: 56, height: 31.5 }, radius: 7 },
              clip: ClipScope.Children,
              hit: HitMode.IgnoreSubtree,
              underlay: [
                { op: 'shape', paint: { color: color4f(palette().soft), antiAlias: true } },
              ],
              overlay: [
                {
                  op: 'shape',
                  geometry: {
                    kind: 'RRect',
                    rect: { x: 0.5, y: 0.5, width: 55, height: 30.5 },
                    radius: 6.5,
                  },
                  paint: {
                    style: 'Stroke',
                    strokeWidth: 1,
                    color: resolveInnerBorderColor(palette()),
                    antiAlias: true,
                  },
                },
              ],
            }),
          },
          Show({
            when: () => folder().coverAsset.length > 0,
            fallback: (fbScope) =>
              Icon(fbScope, {
                name: fixed('folder'),
                size: fixed(16),
                color: () => color4f(palette().muted),
              }),
            children: (imgScope) =>
              Image(imgScope, {
                assetKey: () => folder().coverAsset,
                role: fixed('thumbnail'),
                width: fixed(56),
                height: fixed(31.5),
                radius: fixed(7),
                backdrop: () => color4f(palette().soft),
              }),
          }),
        ),
        Column(
          rowScope,
          { grow: 1, shrink: 1, minWidth: 0, gap: 2.8 },
          Text(rowScope, {
            text: () => folder().title,
            fontSize: fixed(13),
            fontWeight: () => (isSelected() ? 600 : 400),
            color: () => color4f(palette().ink),
            maxLines: fixed(1),
            ellipsis: fixed(true),
          }),
          Row(
            rowScope,
            { width: '100%', align: 'center', gap: 5 },
            Text(rowScope, {
              text: () => folder().countText || folder().meta,
              fontSize: fixed(11.52),
              color: () => color4f(palette().muted),
              maxLines: fixed(1),
              ellipsis: fixed(true),
            }),
            Show({
              when: () => folder().isPrivate,
              children: (lockScope) =>
                Icon(lockScope, {
                  name: fixed('lock'),
                  size: fixed(12.48),
                  color: () => color4f(palette().muted),
                }),
            }),
          ),
        ),
      );
    }

    const showEmptyNoFolders = computed(() => {
      const c = cloudData();
      return (
        c !== null &&
        !c.loading &&
        !props.store.loading() &&
        c.folders.length === 0 &&
        c.activeFolderId.length === 0
      );
    });

    return Column(
      branchScope,
      {
        width: props.width,
        height: props.viewportHeight,
        padding: () => ({
          top: geometry().paddingTop,
          left: geometry().paddingLeft,
          right: geometry().paddingRight,
        }),
      },
      renderTopTabs(),
      Show({
        when: showEmptyNoFolders,
        fallback: (splitScope) =>
          Grid(
            splitScope,
            {
              columns: splitTracks,
              columnGap: RAIL_GAP,
              width: contentWidth,
              height: splitBodyHeight,
              align: 'start',
            },
            // Left Cloud Rail (264dp Card)
            Card(
              splitScope,
              {
                palette,
                width: fixed(FAVORITES_CLOUD_RAIL_WIDTH),
                radius: fixed(16),
                background: () => palette().surface,
                padding: fixed(14.6),
                style: fixed({ flexShrink: 0 }),
              },
              Row(
                splitScope,
                { width: railInnerW, height: 32, align: 'center', justify: 'between', gap: 4 },
                Text(splitScope, {
                  text: () =>
                    `我的收藏夹 (${cloudData()?.createdCount ?? props.store.cloudCreatedFolders().length})`,
                  fontSize: fixed(12),
                  color: () => color4f(palette().muted),
                  maxLines: fixed(1),
                  ellipsis: fixed(true),
                  style: fixed({
                    flexGrow: 1,
                    flexShrink: 1,
                    minSize: { width: t.Dimension.length(0) },
                  }),
                }),
                Row(
                  splitScope,
                  { align: 'center', gap: 4, shrink: 0 },
                  Show({
                    when: () => cloudData()?.canCreate === true,
                    children: (plusScope) =>
                      RoundIconButton(plusScope, {
                        icon: 'plus',
                        iconSize: 14.72,
                        size: fixed(32),
                        a11yLabel: fixed('新建云端收藏夹'),
                        color: () => color4f(palette().muted),
                        palette,
                        interactions: props.interactions,
                        reduced: props.reduced,
                        onClick: (anchor) => props.store.createFolder('cloud', anchor),
                      }),
                  }),
                  RoundIconButton(splitScope, {
                    icon: 'refresh',
                    iconSize: 14.72,
                    size: fixed(32),
                    a11yLabel: fixed('刷新收藏夹'),
                    color: () => color4f(palette().muted),
                    palette,
                    interactions: props.interactions,
                    reduced: props.reduced,
                    onClick: () => props.store.refresh(),
                  }),
                ),
              ),
              Spacer({ height: 12 }),
              Show({
                when: () =>
                  (cloudData()?.folders.length ?? 0) === 0 &&
                  (cloudData()?.loading === true || props.store.loading()),
                fallback: (railListScope) =>
                  ScrollView(
                    railListScope,
                    { axes: 'vertical', width: fixed(railInnerW), height: railScrollH },
                    Column(
                      railListScope,
                      { width: fixed(railInnerW), gap: 4, shrink: 0 },
                      For({
                        each: props.store.cloudCreatedFolders,
                        key: (folder) => folder.id,
                        children: (rowScope, folder) => renderCloudRailRow(rowScope, folder),
                      }),
                      Show({
                        when: () => props.store.cloudSubscribedFolders().length > 0,
                        children: (subScope) =>
                          Column(
                            subScope,
                            { width: fixed(railInnerW), gap: 4, padding: { top: 12 }, shrink: 0 },
                            buildHorizontalDivider(palette),
                            Row(
                              subScope,
                              { width: fixed(railInnerW), padding: { top: 8, bottom: 4, left: 4 } },
                              Text(subScope, {
                                text: () =>
                                  `订阅的收藏夹 (${cloudData()?.subscribedCount ?? props.store.cloudSubscribedFolders().length})`,
                                fontSize: fixed(12),
                                color: () => color4f(palette().muted),
                                maxLines: fixed(1),
                              }),
                            ),
                            For({
                              each: props.store.cloudSubscribedFolders,
                              key: (folder) => folder.id,
                              children: (rowScope, folder) => renderCloudRailRow(rowScope, folder),
                            }),
                          ),
                      }),
                    ),
                  ),
                children: (skelScope) =>
                  Column(
                    skelScope,
                    { width: fixed(railInnerW), gap: 4, shrink: 0 },
                    For({
                      each: () => FOLDER_SKELETON_INDICES,
                      key: (idx) => idx,
                      children: (rScope) =>
                        Row(
                          rScope,
                          {
                            width: fixed(railInnerW),
                            height: 56,
                            align: 'center',
                            gap: 10.4,
                            padding: { left: 9.8, right: 9.8 },
                          },
                          Skeleton(rScope, {
                            width: fixed(56),
                            height: fixed(31.5),
                            radius: fixed(7),
                            color: () => color4f(palette().soft),
                          }),
                          Column(
                            rScope,
                            { grow: 1, shrink: 1, minWidth: 0, gap: 6 },
                            Skeleton(rScope, {
                              width: fixed(104),
                              height: fixed(13),
                              radius: fixed(6),
                              color: () => color4f(palette().soft),
                            }),
                            Skeleton(rScope, {
                              width: fixed(68),
                              height: fixed(11),
                              radius: fixed(6),
                              color: () => color4f(palette().soft),
                            }),
                          ),
                        ),
                    }),
                  ),
              }),
            ),
            // Right Cloud Detail Pane
            renderCloudDetailPane(splitScope, {
              paneWidth: detailW,
              listWidth: detailW,
              listHeight: splitBodyHeight,
              listPadding: () => ({ bottom: geometry().paddingBottom }),
              includeTopTabs: false,
              showBackButton: () => false,
            }),
          ),
        children: (emptyScope) =>
          ScrollView(
            emptyScope,
            {
              axes: 'vertical',
              primary: true,
              width: contentWidth,
              height: splitBodyHeight,
              contentStyle: () => ({
                padding: { bottom: t.LengthPercentage.length(geometry().paddingBottom) },
              }),
            },
            Show({
              when: refreshFailure,
              children: (refreshScope) =>
                Column(
                  refreshScope,
                  { width: contentWidth, padding: { bottom: 16 }, shrink: 0 },
                  RetryState(refreshScope, {
                    failure: refreshFailure,
                    onRetry: () => props.store.retry('refresh'),
                    busy: props.store.pending,
                    width: contentWidth,
                    palette,
                    interactions: props.interactions,
                    reduced: props.reduced,
                    pressInScroll: true,
                  }),
                ),
            }),
            Show({
              when: initialFailure,
              fallback: (cardScope) =>
                Card(
                  cardScope,
                  {
                    palette,
                    width: contentWidth,
                    radius: fixed(16),
                    background: () => palette().surface,
                  },
                  EmptyState(cardScope, {
                    icon: fixed('cloud'),
                    title: fixed('还没有创建 B 站收藏夹'),
                    actionLabel: () => (cloudData()?.canCreate ? '新建收藏夹' : undefined),
                    onAction: () => props.store.createFolder('cloud'),
                    palette,
                    interactions: props.interactions,
                    reduced: props.reduced,
                  }),
                ),
              children: (retryScope) =>
                RetryState(retryScope, {
                  failure: initialFailure,
                  onRetry: () => props.store.retry('initial'),
                  busy: props.store.pending,
                  width: contentWidth,
                  palette,
                  interactions: props.interactions,
                  reduced: props.reduced,
                  pressInScroll: true,
                }),
            }),
            Show({
              when: appendFailure,
              children: (appendScope) =>
                Column(
                  appendScope,
                  { width: contentWidth, padding: { top: 16, bottom: 8 }, shrink: 0 },
                  RetryState(appendScope, {
                    failure: appendFailure,
                    onRetry: () => props.store.retry('append'),
                    busy: props.store.pending,
                    width: contentWidth,
                    palette,
                    interactions: props.interactions,
                    reduced: props.reduced,
                    pressInScroll: true,
                  }),
                ),
            }),
          ),
      }),
    );
  }

  // -------------------------------------------------------------------------
  // Picker Branch (max-width 448dp centered card)
  // -------------------------------------------------------------------------
  function renderPickerBranch(branchScope: Scope): LimChild {
    const pickerData = computed(() => props.store.picker());
    const cardW = computed(() => Math.min(contentWidth(), FAVORITES_PICKER_MAX_WIDTH));
    const innerW = computed(() => Math.max(1, cardW() - 32));
    const isOrganize = computed(() => pickerData()?.organize === true);
    const isCloudPicker = computed(() => pickerData()?.cloud === true);
    const isPickerPending = computed(() => pickerData()?.pending === true || props.store.pending());
    const isPickerLoading = computed(() => {
      const p = pickerData();
      return p !== null && p.loading && props.store.pickerRows().length === 0;
    });

    return ScrollView(
      branchScope,
      {
        axes: 'vertical',
        primary: true,
        width: props.width,
        height: props.viewportHeight,
        contentStyle: () => {
          const g = geometry();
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
      renderTopTabs(),
      Show({
        when: refreshFailure,
        children: (refreshScope) =>
          Column(
            refreshScope,
            { width: contentWidth, align: 'center', padding: { bottom: 16 }, shrink: 0 },
            RetryState(refreshScope, {
              failure: refreshFailure,
              onRetry: () => props.store.retry('refresh'),
              busy: props.store.pending,
              width: cardW,
              palette,
              interactions: props.interactions,
              reduced: props.reduced,
              pressInScroll: true,
            }),
          ),
      }),
      Show({
        when: initialFailure,
        fallback: (pickerCardScope) =>
          Column(
            pickerCardScope,
            { width: contentWidth, align: 'center', shrink: 0 },
            Card(
              pickerCardScope,
              {
                palette,
                width: cardW,
                radius: fixed(16),
                background: () => palette().surface,
                padding: fixed({ top: 12, right: 16, bottom: 14, left: 16 }),
              },
              Row(
                pickerCardScope,
                { width: innerW, minHeight: 36, align: 'center', justify: 'between', gap: 8 },
                Text(pickerCardScope, {
                  text: () => pickerData()?.title || '收藏到',
                  fontSize: fixed(16),
                  fontWeight: fixed(600),
                  color: () => color4f(palette().ink),
                  maxLines: fixed(1),
                  ellipsis: fixed(true),
                  a11yRole: fixed(A11yRole.Heading),
                  a11yLevel: fixed(2),
                  style: fixed({
                    flexGrow: 1,
                    flexShrink: 1,
                    minSize: { width: t.Dimension.length(0) },
                  }),
                }),
                Show({
                  when: () => pickerData()?.canCreate === true,
                  children: (plusScope) =>
                    RoundIconButton(plusScope, {
                      icon: 'plus',
                      iconSize: 17.6,
                      size: fixed(36),
                      a11yLabel: fixed('新建收藏夹'),
                      color: () => color4f(palette().muted),
                      palette,
                      interactions: props.interactions,
                      reduced: props.reduced,
                      onClick: (anchor) =>
                        props.store.createFolder(isCloudPicker() ? 'cloud' : 'local', anchor),
                    }),
                }),
              ),
              Show({
                when: () => (pickerData()?.sourceTitle.length ?? 0) > 0,
                children: (srcScope) =>
                  Column(
                    srcScope,
                    { width: innerW, padding: { top: 4, bottom: 8 } },
                    Text(srcScope, {
                      text: () => pickerData()?.sourceTitle ?? '',
                      fontSize: fixed(12.48),
                      color: () => color4f(palette().muted),
                      maxLines: fixed(1),
                      ellipsis: fixed(true),
                    }),
                  ),
              }),
              Spacer({ height: 6 }),
              // Loading / Error / Empty / Rows
              Show({
                when: isPickerLoading,
                fallback: () =>
                  Show({
                    when: () => props.store.pickerRows().length > 0,
                    fallback: () =>
                      Show({
                        when: () => pickerData()?.error === true,
                        fallback: (emptyScope) =>
                          Row(
                            emptyScope,
                            {
                              width: innerW,
                              height: HIT_TARGET_MIN,
                              align: 'center',
                              justify: 'center',
                            },
                            Text(emptyScope, {
                              text: () => pickerData()?.emptyText || '暂无可用的收藏夹',
                              fontSize: fixed(13),
                              color: () => color4f(palette().muted),
                              align: fixed('center'),
                            }),
                          ),
                        children: (errScope) =>
                          Row(
                            errScope,
                            {
                              width: innerW,
                              minHeight: HIT_TARGET_MIN,
                              align: 'center',
                              justify: 'between',
                              gap: 12,
                            },
                            Text(errScope, {
                              text: fixed('云端收藏夹加载失败'),
                              fontSize: fixed(13),
                              color: () => color4f(palette().muted),
                              maxLines: fixed(1),
                            }),
                            Button(errScope, {
                              variant: 'secondary',
                              label: fixed('重试'),
                              minHitHeight: 36,
                              disabled: isPickerPending,
                              palette,
                              interactions: props.interactions,
                              reduced: props.reduced,
                              onClick: () => props.store.pickerRetry(),
                            }),
                          ),
                      }),
                    children: (rowsScope) =>
                      Column(
                        rowsScope,
                        { width: innerW, gap: () => (isOrganize() ? 0 : 3), shrink: 0 },
                        For({
                          each: props.store.pickerRows,
                          key: (row) => row.id,
                          children: (rScope, row) =>
                            PickerRowView(rScope, {
                              row,
                              organize: isOrganize,
                              cloud: isCloudPicker,
                              pending: isPickerPending,
                              palette,
                              interactions: props.interactions,
                              reduced: props.reduced,
                              onToggle: () => props.store.pickerToggle(row().index),
                            }),
                        }),
                      ),
                  }),
                children: (skelScope) =>
                  Column(
                    skelScope,
                    { width: innerW, gap: 3, shrink: 0 },
                    For({
                      each: () => FOLDER_SKELETON_INDICES,
                      key: (idx) => idx,
                      children: (rScope, idx) =>
                        Row(
                          rScope,
                          {
                            width: innerW,
                            height: HIT_TARGET_MIN,
                            align: 'center',
                            gap: 10,
                            padding: { left: 10, right: 12 },
                          },
                          Skeleton(rScope, {
                            width: fixed(18),
                            height: fixed(18),
                            radius: fixed(5),
                            color: () => color4f(palette().soft),
                          }),
                          Skeleton(rScope, {
                            width: () =>
                              Math.max(
                                40,
                                (innerW() - 84) * (PICKER_SKELETON_RATIOS[idx()] ?? 0.6),
                              ),
                            height: fixed(14),
                            radius: fixed(6),
                            color: () => color4f(palette().soft),
                          }),
                        ),
                    }),
                  ),
              }),
              // Footer: Cancel + Submit (non-organize pick mode)
              Show({
                when: () => !isOrganize(),
                children: (footerScope) =>
                  Column(
                    footerScope,
                    { width: innerW, padding: { top: 10 }, gap: 13.6, shrink: 0 },
                    buildHorizontalDivider(palette),
                    Row(
                      footerScope,
                      { width: innerW, align: 'center', justify: 'end', gap: 8 },
                      Button(footerScope, {
                        variant: 'secondary',
                        label: fixed('取消'),
                        minHitHeight: untrack(ctlHeight),
                        disabled: () => pickerData()?.canCancel === false,
                        palette,
                        interactions: props.interactions,
                        reduced: props.reduced,
                        onClick: () => props.store.pickerCancel(),
                      }),
                      Button(footerScope, {
                        variant: 'primary',
                        label: () =>
                          pickerData()?.submitLabel || (isPickerPending() ? '保存中…' : '完成'),
                        minHitHeight: untrack(ctlHeight),
                        disabled: () => pickerData()?.canSubmit === false || isPickerPending(),
                        palette,
                        interactions: props.interactions,
                        reduced: props.reduced,
                        onClick: () => props.store.pickerSubmit(),
                      }),
                    ),
                  ),
              }),
            ),
          ),
        children: (retryScope) =>
          Column(
            retryScope,
            { width: contentWidth, align: 'center', shrink: 0 },
            RetryState(retryScope, {
              failure: initialFailure,
              onRetry: () => props.store.retry('initial'),
              busy: props.store.pending,
              width: cardW,
              palette,
              interactions: props.interactions,
              reduced: props.reduced,
              pressInScroll: true,
            }),
          ),
      }),
    );
  }

  // -------------------------------------------------------------------------
  // Root Branch Switcher
  // -------------------------------------------------------------------------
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
      when: branchKey,
      keyed: true,
      children: (branchScope, activeBranch) => {
        const current = untrack(activeBranch);
        switch (current) {
          case 'gate':
            return renderGateBranch(branchScope);
          case 'pgc':
            return PgcFollowView(branchScope, {
              width: props.width,
              viewportHeight: props.viewportHeight,
              contentWidth,
              pagePadding,
              palette,
              reduced: props.reduced,
              store: props.store,
              interactions: props.interactions,
              topHeader: renderTopTabs,
              onListController: props.onListController,
            });
          case 'timeline':
            return PgcTimelineView(branchScope, {
              width: props.width,
              viewportHeight: props.viewportHeight,
              contentWidth,
              pagePadding,
              palette,
              reduced: props.reduced,
              store: props.store,
              interactions: props.interactions,
              topHeader: renderTopTabs,
              onListController: props.onListController,
            });
          case 'picker':
            return renderPickerBranch(branchScope);
          case 'local-mobile-folders':
            return renderLocalMobileFoldersBranch(branchScope);
          case 'local-mobile-detail':
            return renderLocalDetailPane(branchScope, {
              paneWidth: contentWidth,
              listWidth: props.width,
              listHeight: props.viewportHeight,
              listPadding: pagePadding,
              includeTopTabs: true,
            });
          case 'local-wide':
            return renderLocalWideBranch(branchScope);
          case 'cloud-mobile-folders':
            return renderCloudMobileFoldersBranch(branchScope);
          case 'cloud-mobile-detail':
            return renderCloudDetailPane(branchScope, {
              paneWidth: contentWidth,
              listWidth: props.width,
              listHeight: props.viewportHeight,
              listPadding: pagePadding,
              includeTopTabs: true,
              showBackButton: () =>
                props.store.cloud()?.external !== true &&
                (props.store.cloud()?.folders.length ?? 0) > 0,
            });
          case 'cloud-wide-external':
            return renderCloudDetailPane(branchScope, {
              paneWidth: contentWidth,
              listWidth: props.width,
              listHeight: props.viewportHeight,
              listPadding: pagePadding,
              includeTopTabs: true,
              showBackButton: () => false,
            });
          case 'cloud-wide-split':
            return renderCloudWideSplitBranch(branchScope);
        }
      },
    }),
  );
}

// ---------------------------------------------------------------------------
// Native Page Mount Bridge (`mountFavoritesPage`)
// ---------------------------------------------------------------------------

function resolveFallbackMode(address: FavoritesPageAddress): FavoritesMode {
  const params = address.params;
  if (params?.pick) return 'picker';
  const tab = params?.tab;
  if (tab === 'cloud') return 'cloud';
  if (tab === 'timeline') return 'timeline';
  if (tab === 'pgc') return 'pgc';
  return 'local';
}

function toFavoritesProjection(address: FavoritesPageAddress): FavoritesProjection {
  const projected = address.snapshot?.favoritesData;
  if (projected !== undefined && projected !== null) {
    return projected;
  }
  const mode = resolveFallbackMode(address);
  const organize = false;
  const activeTab: FavoritesTopTabId =
    mode === 'cloud' ? 'cloud' : mode === 'pgc' || mode === 'timeline' ? 'pgc' : 'local';
  const topTabs = (
    mode === 'picker' ? DEFAULT_FAVORITES_TOP_TABS.slice(0, 2) : DEFAULT_FAVORITES_TOP_TABS
  ).map((tab) => ({ ...tab, active: tab.id === activeTab }));
  return {
    ...DEFAULT_FAVORITES_PROJECTION,
    mode,
    organize,
    topTabs,
    queueVisible: address.queueVisible?.() ?? false,
    loading: address.loading,
    pending: address.snapshot?.pending === true,
    coarse: address.coarse === true,
  };
}

function readFavoritesFrame(address: FavoritesPageAddress): M4PageFrame {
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

export function mountFavoritesPage(scope: Scope, ctx: FavoritesPageContext): MountedFavoritesPage {
  const initial = untrack(ctx.address);
  const store = createFavoritesStore(
    toFavoritesProjection(initial),
    emitUiIntent,
    normalizeLoadFailure(initial.loadFailure),
  );
  const node = FavoritesView(scope, {
    width: () => ctx.address().w,
    height: () => ctx.address().h,
    viewportHeight: () => ctx.address().viewportHeight,
    frame: () => readFavoritesFrame(ctx.address()),
    dark: ctx.dark,
    reduced: ctx.reduced,
    store,
    interactions: ctx.interactions,
  });
  return {
    node,
    sync(address: FavoritesPageAddress) {
      store.sync(toFavoritesProjection(address), normalizeLoadFailure(address.loadFailure));
    },
  };
}
