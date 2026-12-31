import {
  For,
  LimNode,
  Show,
  computed,
  fixed,
  signal,
  untrack,
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import {
  ClipScope,
  HitMode,
  engine,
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
  Badge,
  Button,
  Card,
  Column,
  EmptyState,
  Grid,
  Icon,
  Image,
  RetryState,
  Row,
  Skeleton,
  Spacer,
  Tabs,
  Text,
  VirtualList,
  createTabContentFade,
  type VirtualListController,
} from '../../components';
import { normalizeLoadFailure, type LoadFailure } from '../../contracts/loadFailure';
import type {
  LibraryGateProjection,
  LibraryVideoItemProjection,
  M4PageFrame,
  WatchLaterProjection,
} from '../../contracts/m4';
import type { PageInput } from '../../contracts/sections';
import { observeNodeLayout } from '../../native/layoutMeasure';
import { createTactileScale } from '../../native/motion';
import { emitUiIntent, type AnchorBoxTuple } from '../../native/uiIntents';
import {
  DEFAULT_WATCH_LATER_TOP_TABS,
  WATCH_LATER_GRID_COL_GAP,
  WATCH_LATER_MOBILE_BREAKPOINT,
  buildWatchLaterRows,
  computeWatchLaterColumns,
  createWatchLaterStore,
  type WatchLaterStore,
  type WatchLaterVirtualRow,
} from '../../stores/watchLater';
import { SCALE } from '../../theme/motion';
import {
  HIT_TARGET_MIN,
  RADIUS,
  TYPOGRAPHY,
  color4f,
  edgeMargin,
  resolvePalette,
  type ThemePalette,
} from '../../theme/tokens';

export type WatchLaterPageAddress = PageInput & {
  readonly viewportHeight: number;
  readonly failed: boolean;
  readonly generation: string;
};

export interface WatchLaterPageContext {
  readonly address: Accessor<WatchLaterPageAddress>;
  readonly dark: Accessor<boolean>;
  readonly reduced: Accessor<boolean>;
  readonly interactions: InteractionRegistry;
}

export interface MountedWatchLaterPage {
  readonly node: LimChild;
  readonly sync: (address: WatchLaterPageAddress) => void;
}

export interface WatchLaterViewProps {
  readonly width: Accessor<number>;
  readonly height: Accessor<number>;
  readonly viewportHeight: Accessor<number>;
  readonly frame: Accessor<M4PageFrame>;
  readonly dark: Accessor<boolean>;
  readonly reduced: Accessor<boolean>;
  readonly store: WatchLaterStore;
  readonly interactions: InteractionRegistry;
  readonly onListController?: ((ctrl: VirtualListController) => void) | undefined;
}

export const WATCH_LATER_MAX_WIDTH = 1248;
export const WATCH_LATER_TOP_TABS_HEIGHT = 44;
export const WATCH_LATER_FILTER_TABS_HEIGHT = 44;
export const WATCH_LATER_FILTER_TOP_GAP = 8;
export const WATCH_LATER_TOOLBAR_HEIGHT = HIT_TARGET_MIN;
export const WATCH_LATER_SMALL_BREAKPOINT = 360;
export const WATCH_LATER_MOBILE_COVER_WIDTH = 120;
export const WATCH_LATER_SMALL_COVER_WIDTH = 104;
export const WATCH_LATER_SKELETON_COUNT = 8;
export const WATCH_LATER_DESKTOP_ROW_GAP = 22;
export const WATCH_LATER_MOBILE_ROW_GAP = 18;
export const WATCH_LATER_UNAVAILABLE_BADGE = '已失效';
export const WATCH_LATER_UNAVAILABLE_TITLE_FALLBACK = '已失效视频';
export const WATCH_LATER_UNAVAILABLE_SUBTITLE = '视频已失效';
export const WATCH_LATER_GATE_DEFAULT_HINT = '登录后管理 B 站稍后再看';
export const WATCH_LATER_GATE_DEFAULT_ACTION = '去登录';

const VIDEO_ASPECT_RATIO = 9 / 16;
const SKELETON_INDICES = [0, 1, 2, 3, 4, 5, 6, 7] as const;
const EMPTY_ROWS: readonly WatchLaterVirtualRow[] = Object.freeze([]);
const PROGRESS_TRACK_COLOR = color4f('#0e0f1294');
const PROGRESS_HEIGHT = 3;
const DESKTOP_CARD_CAPTION_HEIGHT = 78;
const MOBILE_ROW_MIN_HEIGHT = 72;

function resolveAnchorTuple(
  handle: NodeHandle | null,
  pointer: PointerDetail | null | undefined,
  fallbackWidth: number,
  fallbackHeight: number,
): AnchorBoxTuple {
  if (handle !== null) {
    const eng = engine();
    try {
      const vp = eng.nodeViewport(handle);
      const world = eng.withSpatial(vp, (snap) =>
        snap.contains(handle) ? snap.worldRect(handle) : null,
      );
      if (world !== null && (world.width > 0 || world.height > 0)) {
        return [world.x, world.y, world.width, world.height];
      }
    } catch {
      // Fallback below when spatial snapshot is unavailable.
    }
    try {
      const rect = eng.layout(handle);
      if (rect.width > 0 || rect.height > 0) {
        return [rect.x, rect.y, rect.width, rect.height];
      }
    } catch {
      // Fallback to pointer coordinates below.
    }
  }
  if (pointer?.viewportPos !== undefined) {
    return [pointer.viewportPos[0], pointer.viewportPos[1], 1, 1];
  }
  return [0, 0, fallbackWidth, fallbackHeight];
}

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
  const coverH = coverW * VIDEO_ASPECT_RATIO;
  if (viewportWidth <= WATCH_LATER_MOBILE_BREAKPOINT) {
    return Math.max(MOBILE_ROW_MIN_HEIGHT, Math.ceil(coverH));
  }
  return Math.ceil(coverH + DESKTOP_CARD_CAPTION_HEIGHT);
}

function normalizeProgress(item: LibraryVideoItemProjection): number | null {
  if (item.unavailable || item.isLive || item.isArticle) {
    return null;
  }
  if (item.watched) {
    return 1;
  }
  const raw = item.progress;
  if (raw === null || !Number.isFinite(raw) || raw <= 0) {
    return null;
  }
  return raw > 1 ? Math.min(1, raw / 100) : Math.min(1, raw);
}

function resolveNormalStatText(item: LibraryVideoItemProjection): string {
  const status = item.statusText.trim();
  if (status.length > 0) return status;
  if (item.watched) return '已看完';
  return item.playCountText.trim();
}

function buildHairlineDivider(palette: Accessor<ThemePalette>): LimChild {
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

interface UnavailableCoverBadgeProps {
  readonly palette: Accessor<ThemePalette>;
}

function UnavailableCoverBadge(scope: Scope, props: UnavailableCoverBadgeProps): LimChild {
  const t = taffy();
  const measured = signal<{ readonly width: number; readonly height: number } | null>(null);
  let unobserve: (() => void) | undefined;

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
        const p = props.palette();
        const box = measured();
        const hasBounds = box !== null && box.width > 0 && box.height > 0;
        const radius = hasBounds ? Math.min(box.width, box.height) * 0.5 : 12;
        const shape: NodeShape = hasBounds
          ? { kind: 'RRect', rect: { x: 0, y: 0, width: box.width, height: box.height }, radius }
          : { kind: 'SelfBox' };
        const underlay: DrawOp[] = [
          {
            op: 'shape',
            paint: { color: color4f(p.surface), antiAlias: true },
          },
        ];
        if (hasBounds && box.width > 1 && box.height > 1) {
          underlay.push({
            op: 'shape',
            geometry: {
              kind: 'RRect',
              rect: { x: 0.5, y: 0.5, width: box.width - 1, height: box.height - 1 },
              radius: Math.max(0, radius - 0.5),
            },
            paint: {
              style: 'Stroke',
              strokeWidth: 1,
              color: color4f(p.line),
              antiAlias: true,
            },
          });
        }
        return {
          shape,
          hit: HitMode.IgnoreSubtree,
          underlay,
        };
      },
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
      text: fixed(WATCH_LATER_UNAVAILABLE_BADGE),
      fontSize: fixed(TYPOGRAPHY.micro),
      fontWeight: fixed(500),
      lineHeight: fixed(16),
      color: () => color4f(props.palette().muted),
      maxLines: fixed(1),
    }),
  );
}

interface WatchLaterCardProps {
  readonly item: Accessor<LibraryVideoItemProjection>;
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

function WatchLaterCard(scope: Scope, props: WatchLaterCardProps): LimChild {
  const t = taffy();

  const isUnavailable = computed(() => props.item().unavailable);
  const isOpenable = computed(() => !props.item().unavailable && props.item().canOpen);
  const isTouch = computed(() => props.mobile() || props.coarse());
  const coverRadius = computed(() => (props.mobile() ? 8 : RADIUS.thumb));
  const progressRatio = computed(() => normalizeProgress(props.item()));
  const durationText = computed(() =>
    props.item().unavailable ? '' : props.item().durationText.trim(),
  );
  const badgeBottomInset = computed(() => (progressRatio() !== null ? 9 : 6));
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

  const actionButtonSize = computed(() => {
    const kind = actionKind();
    if (kind === null) return 0;
    if (kind === 'remove') return HIT_TARGET_MIN;
    return isTouch() ? HIT_TARGET_MIN : 36;
  });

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
        props.store.openItem(cur.index);
      }
    },
    onContextMenu: (handle, pointer) => {
      const cur = props.item();
      if (cur.unavailable || !cur.hasMenu) {
        return;
      }
      props.store.openItemMenu(
        cur.index,
        resolveAnchorTuple(handle, pointer, props.cardWidth(), props.rowHeight()),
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
        cur.index,
        resolveAnchorTuple(cardHandle, pointer, props.cardWidth(), props.rowHeight()),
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
          : [cur.author, resolveNormalStatText(cur)].filter((s) => s.length > 0).join(' · '),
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
        }),
        Show({
          when: () => props.item().watched,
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
          children: (_progScope, ratio) =>
            LimNode({
              style: () => ({
                position: t.Position.Absolute,
                inset: {
                  left: t.LengthPercentageAuto.length(0),
                  right: t.LengthPercentageAuto.length(0),
                  bottom: t.LengthPercentageAuto.length(0),
                },
                size: {
                  width: t.Dimension.length(props.coverWidth()),
                  height: t.Dimension.length(PROGRESS_HEIGHT),
                },
              }),
              visual: (): VisualSpec => {
                const w = props.coverWidth();
                const fillW = w * Math.max(0, Math.min(1, ratio()));
                const content: DrawOp[] = [];
                if (w > 0) {
                  content.push({
                    op: 'shape',
                    geometry: {
                      kind: 'Rect',
                      rect: { x: 0, y: 0, width: w, height: PROGRESS_HEIGHT },
                    },
                    paint: { color: PROGRESS_TRACK_COLOR, antiAlias: true },
                  });
                  if (fillW > 0) {
                    content.push({
                      op: 'shape',
                      geometry: {
                        kind: 'Rect',
                        rect: { x: 0, y: 0, width: fillW, height: PROGRESS_HEIGHT },
                      },
                      paint: { color: color4f(props.palette().accent), antiAlias: true },
                    });
                  }
                }
                return {
                  hit: HitMode.IgnoreSubtree,
                  content,
                };
              },
            }),
        }),
        Show({
          when: () => {
            const dur = durationText();
            return dur.length > 0 ? dur : null;
          },
          children: (durScope, dur) =>
            Badge(durScope, {
              text: dur,
              tone: 'overlay',
              palette: props.palette,
              style: () => ({
                position: t.Position.Absolute,
                inset: {
                  right: t.LengthPercentageAuto.length(6),
                  bottom: t.LengthPercentageAuto.length(badgeBottomInset()),
                },
                minSize: {
                  width: t.Dimension.length(0),
                  height: t.Dimension.length(18),
                },
                padding: {
                  left: t.LengthPercentage.length(6),
                  right: t.LengthPercentage.length(6),
                  top: t.LengthPercentage.length(2),
                  bottom: t.LengthPercentage.length(2),
                },
              }),
            }),
        }),
      ],
      children: (unavailScope) => UnavailableCoverBadge(unavailScope, { palette: props.palette }),
    }),
  );

  const actionButtonNode = Show({
    when: actionKind,
    keyed: true,
    children: (btnScope, kindAcc) => {
      const kind = untrack(kindAcc);
      if (kind === 'remove') {
        const removeInteractive = useInteractive(btnScope, props.interactions, {
          onClick: () => {
            props.store.removeItem(props.item().index);
          },
          trackPress: true,
          trackHover: true,
          pressInScroll: true,
          a11y: () => ({
            role: A11yRole.Button,
            label: `移除 ${titleText()}`,
            disabled: props.store.pending(),
          }),
        });

        const side = HIT_TARGET_MIN;
        return LimNode(
          {
            style: fixed<TaffyStyle>({
              display: t.Display.Flex,
              alignItems: t.AlignItems.Center,
              justifyContent: t.JustifyContent.Center,
              flexShrink: 0,
              size: {
                width: t.Dimension.length(side),
                height: t.Dimension.length(side),
              },
              minSize: {
                width: t.Dimension.length(side),
                height: t.Dimension.length(side),
              },
            }),
            visual: (): VisualSpec => {
              const p = props.palette();
              const disabled = props.store.pending();
              const hovered = !disabled && !props.reduced() && removeInteractive.hovered();
              const pressed = !disabled && removeInteractive.pressed();
              const visualCircle = 32;
              const inset = (side - visualCircle) * 0.5;
              const underlay: DrawOp[] = hovered
                ? [
                    {
                      op: 'shape',
                      geometry: {
                        kind: 'RRect',
                        rect: { x: inset, y: inset, width: visualCircle, height: visualCircle },
                        radius: visualCircle * 0.5,
                      },
                      paint: { color: color4f(p.soft), antiAlias: true },
                    },
                  ]
                : [];
              return {
                hit: HitMode.Auto,
                ...(underlay.length > 0 ? { underlay } : {}),
                ...(disabled
                  ? { layer: { opacity: 0.45 } }
                  : pressed
                    ? { layer: { opacity: 0.72 } }
                    : {}),
              };
            },
            attach: removeInteractive.attach,
          },
          Icon(btnScope, {
            name: fixed('close'),
            size: fixed(16),
            color: () =>
              color4f(
                !props.store.pending() && removeInteractive.hovered()
                  ? props.palette().ink
                  : props.palette().muted,
              ),
          }),
        );
      }

      const menuInteractive = useInteractive(btnScope, props.interactions, {
        onClick: (handle, pointer) => {
          const s = actionButtonSize();
          props.store.openItemMenu(props.item().index, resolveAnchorTuple(handle, pointer, s, s));
        },
        trackPress: true,
        trackHover: true,
        pressInScroll: true,
        a11y: () => ({
          role: A11yRole.Button,
          label: `更多操作 ${titleText()}`,
        }),
      });

      return LimNode(
        {
          style: () => {
            const side = actionButtonSize();
            return {
              display: t.Display.Flex,
              alignItems: t.AlignItems.Center,
              justifyContent: t.JustifyContent.Center,
              flexShrink: 0,
              size: {
                width: t.Dimension.length(side),
                height: t.Dimension.length(side),
              },
              minSize: {
                width: t.Dimension.length(side),
                height: t.Dimension.length(side),
              },
            };
          },
          visual: (): VisualSpec => {
            const p = props.palette();
            const side = actionButtonSize();
            const hovered = !props.reduced() && menuInteractive.hovered();
            const pressed = menuInteractive.pressed();
            const visualCircle = 30;
            const inset = Math.max(0, (side - visualCircle) * 0.5);
            const underlay: DrawOp[] = hovered
              ? [
                  {
                    op: 'shape',
                    geometry: {
                      kind: 'RRect',
                      rect: { x: inset, y: inset, width: visualCircle, height: visualCircle },
                      radius: visualCircle * 0.5,
                    },
                    paint: { color: color4f(p.soft), antiAlias: true },
                  },
                ]
              : [];
            return {
              hit: HitMode.Auto,
              ...(underlay.length > 0 ? { underlay } : {}),
              ...(pressed ? { layer: { opacity: 0.72 } } : {}),
            };
          },
          attach: menuInteractive.attach,
        },
        Icon(btnScope, {
          name: fixed('more'),
          size: fixed(16),
          color: () =>
            color4f(menuInteractive.hovered() ? props.palette().ink : props.palette().muted),
        }),
      );
    },
  });

  const metaNode = Show({
    when: isUnavailable,
    fallback: (metaScope) => {
      const authorText = computed(() => props.item().author.trim());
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
        visual: () => ({
          hit: HitMode.Auto,
        }),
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
      visual: () => ({
        hit: HitMode.Auto,
      }),
      attach: [captureCardHandle, cardInteractive.attach],
    },
    coverNode,
    captionBlock,
  );
}

export function WatchLaterView(scope: Scope, props: WatchLaterViewProps): LimChild {
  const t = taffy();
  const palette = computed(() => resolvePalette(props.dark()));

  const layoutMetrics = computed(() => {
    const f = props.frame();
    const w = props.width();
    const vpH = props.viewportHeight();
    const mobile = w <= WATCH_LATER_MOBILE_BREAKPOINT;
    const small = w <= WATCH_LATER_SMALL_BREAKPOINT;
    const contentWidth = Math.max(1, Math.min(WATCH_LATER_MAX_WIDTH, f.width));
    const leftPad = f.x + Math.max(0, f.width - contentWidth) * 0.5;
    const rightPad = Math.max(0, w - leftPad - contentWidth);
    const bottomPad = f.bottom + edgeMargin(w);
    const columns = computeWatchLaterColumns(w, contentWidth);
    const coverWidth = resolveWatchLaterCoverWidth(w, contentWidth, columns);
    const coverHeight = coverWidth * VIDEO_ASPECT_RATIO;
    const cardWidth = mobile ? contentWidth : coverWidth;
    const rowHeight = estimateWatchLaterRowHeight(w, contentWidth);
    const filterSectionHeight = WATCH_LATER_FILTER_TOP_GAP + WATCH_LATER_FILTER_TABS_HEIGHT + 1;
    const guestViewportHeight = Math.max(1, vpH - f.y - WATCH_LATER_TOP_TABS_HEIGHT - 1);
    const listViewportHeight = Math.max(
      1,
      vpH - f.y - WATCH_LATER_TOP_TABS_HEIGHT - 1 - filterSectionHeight,
    );
    return {
      frameY: f.y,
      frameBottom: f.bottom,
      mobile,
      small,
      contentWidth,
      leftPad,
      rightPad,
      bottomPad,
      columns,
      cardWidth,
      coverWidth,
      coverHeight,
      rowHeight,
      guestViewportHeight,
      listViewportHeight,
    };
  });

  const isMobile = computed(() => layoutMetrics().mobile);
  const isSmall = computed(() => layoutMetrics().small);
  const contentWidth = computed(() => layoutMetrics().contentWidth);
  const leftPad = computed(() => layoutMetrics().leftPad);
  const rightPad = computed(() => layoutMetrics().rightPad);
  const bottomPad = computed(() => layoutMetrics().bottomPad);
  const columns = computed(() => layoutMetrics().columns);
  const cardWidth = computed(() => layoutMetrics().cardWidth);
  const coverWidth = computed(() => layoutMetrics().coverWidth);
  const coverHeight = computed(() => layoutMetrics().coverHeight);
  const rowHeight = computed(() => layoutMetrics().rowHeight);
  const guestViewportHeight = computed(() => layoutMetrics().guestViewportHeight);
  const listViewportHeight = computed(() => layoutMetrics().listViewportHeight);
  const rowGap = computed(() =>
    isMobile() ? WATCH_LATER_MOBILE_ROW_GAP : WATCH_LATER_DESKTOP_ROW_GAP,
  );
  const toolbarButtonHeight = computed(() =>
    isSmall() ? 38 : isMobile() || props.store.coarse() ? 42 : 36,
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

  const virtualRows = computed<readonly WatchLaterVirtualRow[]>(() => {
    if (initialFailure() !== null || props.store.mode() !== 'items') {
      return EMPTY_ROWS;
    }
    return buildWatchLaterRows(props.store.items(), columns());
  });

  // ---------------------------------------------------------------------------
  // 1. Top Navigation Tabs (always visible across guest gate & authenticated view)
  // ---------------------------------------------------------------------------
  const topTabsBar = Column(
    scope,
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
        underlay: [{ op: 'shape', paint: { color: color4f(palette().bg) } }],
      }),
    },
    Tabs(scope, {
      items: props.store.topTabs,
      activeId: props.store.activeTopTab,
      onSelect: (id) => props.store.switchTopTab(id),
      variant: 'underline',
      height: WATCH_LATER_TOP_TABS_HEIGHT,
      width: contentWidth,
      itemWidth: () => (isMobile() ? contentWidth() / 4 : Math.min(104, contentWidth() / 4)),
      palette,
      interactions: props.interactions,
      reduced: props.reduced,
    }),
    buildHairlineDivider(palette),
  );

  // ---------------------------------------------------------------------------
  // 2. Unauthenticated Login Gate
  // ---------------------------------------------------------------------------
  const renderGuestGate = (guestScope: Scope): LimChild => {
    const gateData = computed<LibraryGateProjection>(
      () =>
        props.store.gate() ?? {
          icon: 'later',
          title: '',
          hint: WATCH_LATER_GATE_DEFAULT_HINT,
          buttonLabel: WATCH_LATER_GATE_DEFAULT_ACTION,
        },
    );
    const gateTitle = computed(() => {
      const g = gateData();
      const tText = g.title.trim();
      if (tText.length > 0) return tText;
      return g.hint.trim().length > 0 ? g.hint : WATCH_LATER_GATE_DEFAULT_HINT;
    });
    const gateDescription = computed(() => {
      const g = gateData();
      return g.title.trim().length > 0 ? g.hint : undefined;
    });
    const gateAction = computed(() => {
      const label = gateData().buttonLabel.trim();
      return label.length > 0 ? label : WATCH_LATER_GATE_DEFAULT_ACTION;
    });

    return Column(
      guestScope,
      {
        width: props.width,
        height: guestViewportHeight,
        align: 'center',
        justify: 'center',
        padding: computed(() => ({
          left: leftPad(),
          right: rightPad(),
          bottom: bottomPad(),
        })),
        visual: fixed({ hit: HitMode.PassThroughSelf }),
      },
      Card(
        guestScope,
        {
          palette,
          width: () => Math.min(contentWidth(), 448),
          radius: RADIUS.card,
          outlined: true,
          style: fixed({ flexShrink: 0 }),
        },
        EmptyState(guestScope, {
          icon: () => gateData().icon,
          title: gateTitle,
          description: gateDescription,
          actionLabel: gateAction,
          onAction: () => props.store.goLogin(),
          palette,
          interactions: props.interactions,
          reduced: props.reduced,
        }),
      ),
    );
  };

  // ---------------------------------------------------------------------------
  // 3. Queue Toolbar & Clean Menu (Ready + Loading Skeleton)
  // ---------------------------------------------------------------------------
  function buildCleanMenuButton(btnScope: Scope): LimChild {
    const cleanInteractive = useInteractive(btnScope, props.interactions, {
      onClick: (handle, pointer) => {
        props.store.openCleanMenu(
          resolveAnchorTuple(handle, pointer, HIT_TARGET_MIN, HIT_TARGET_MIN),
        );
      },
      trackPress: true,
      trackHover: true,
      pressInScroll: true,
      a11y: () => ({
        role: A11yRole.Button,
        label: '清理菜单',
        disabled: props.store.pending(),
      }),
    });

    return LimNode(
      {
        style: fixed<TaffyStyle>({
          display: t.Display.Flex,
          alignItems: t.AlignItems.Center,
          justifyContent: t.JustifyContent.Center,
          flexShrink: 0,
          size: {
            width: t.Dimension.length(HIT_TARGET_MIN),
            height: t.Dimension.length(HIT_TARGET_MIN),
          },
          minSize: {
            width: t.Dimension.length(HIT_TARGET_MIN),
            height: t.Dimension.length(HIT_TARGET_MIN),
          },
        }),
        visual: (): VisualSpec => {
          const disabled = props.store.pending();
          const pressed = !disabled && cleanInteractive.pressed();
          return {
            hit: HitMode.Auto,
            ...(disabled
              ? { layer: { opacity: 0.45 } }
              : pressed
                ? { layer: { opacity: 0.78 } }
                : {}),
          };
        },
        attach: cleanInteractive.attach,
      },
      LimNode(
        {
          style: () => {
            const side = toolbarButtonHeight();
            return {
              display: t.Display.Flex,
              alignItems: t.AlignItems.Center,
              justifyContent: t.JustifyContent.Center,
              flexShrink: 0,
              size: {
                width: t.Dimension.length(side),
                height: t.Dimension.length(side),
              },
            };
          },
          visual: (): VisualSpec => {
            const p = palette();
            const side = toolbarButtonHeight();
            const radius = side * 0.5;
            const disabled = props.store.pending();
            const hovered = !disabled && !props.reduced() && cleanInteractive.hovered();
            return {
              shape: {
                kind: 'RRect',
                rect: { x: 0, y: 0, width: side, height: side },
                radius,
              },
              hit: HitMode.IgnoreSubtree,
              underlay: [
                {
                  op: 'shape',
                  paint: { color: color4f(hovered ? p.hover : p.soft), antiAlias: true },
                },
                {
                  op: 'shape',
                  geometry: {
                    kind: 'RRect',
                    rect: {
                      x: 0.5,
                      y: 0.5,
                      width: Math.max(0, side - 1),
                      height: Math.max(0, side - 1),
                    },
                    radius: Math.max(0, radius - 0.5),
                  },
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
        Icon(btnScope, {
          name: fixed('more'),
          size: fixed(18),
          color: () => color4f(palette().secondary),
        }),
      ),
    );
  }

  function buildQueueToolbar(_headerScope: Scope): LimChild {
    return Show({
      when: () => initialFailure() === null && props.store.showToolbar(),
      children: (barScope) =>
        Column(
          barScope,
          {
            width: contentWidth,
            padding: computed(() => ({
              bottom: isMobile() ? 16 : 20,
            })),
            shrink: 0,
            visual: fixed({ hit: HitMode.PassThroughSelf }),
          },
          Show({
            when: props.store.showSkeleton,
            fallback: (readyScope) =>
              Row(
                readyScope,
                {
                  width: contentWidth,
                  minHeight: WATCH_LATER_TOOLBAR_HEIGHT,
                  align: 'center',
                  gap: 8,
                  shrink: 0,
                  visual: fixed({ hit: HitMode.PassThroughSelf }),
                },
                Show({
                  when: props.store.queueVisible,
                  children: (queueScope) =>
                    Row(
                      queueScope,
                      {
                        align: 'center',
                        gap: () => (isSmall() ? 6 : 8),
                        shrink: 0,
                        visual: fixed({ hit: HitMode.PassThroughSelf }),
                      },
                      Button(queueScope, {
                        variant: 'primary',
                        icon: fixed('play'),
                        label: fixed('播放全部'),
                        iconSize: fixed(14),
                        fontSize: () => (isSmall() ? TYPOGRAPHY.micro : TYPOGRAPHY.caption),
                        fontWeight: fixed(600),
                        minHitHeight: 36,
                        disabled: () => !props.store.canPlayQueue(),
                        palette,
                        interactions: props.interactions,
                        reduced: props.reduced,
                        pressInScroll: true,
                        style: () => ({
                          size: { height: t.Dimension.length(toolbarButtonHeight()) },
                          padding: {
                            left: t.LengthPercentage.length(isSmall() ? 10 : 15),
                            right: t.LengthPercentage.length(isSmall() ? 10 : 15),
                            top: t.LengthPercentage.length(0),
                            bottom: t.LengthPercentage.length(0),
                          },
                        }),
                        onClick: () => props.store.playAll(),
                      }),
                      Button(queueScope, {
                        variant: 'secondary',
                        icon: fixed('queue'),
                        label: fixed('加入队列'),
                        iconSize: fixed(14),
                        fontSize: () => (isSmall() ? TYPOGRAPHY.micro : TYPOGRAPHY.caption),
                        fontWeight: fixed(500),
                        color: () => palette().secondary,
                        minHitHeight: 36,
                        disabled: () => !props.store.canPlayQueue(),
                        palette,
                        interactions: props.interactions,
                        reduced: props.reduced,
                        pressInScroll: true,
                        style: () => ({
                          size: { height: t.Dimension.length(toolbarButtonHeight()) },
                          padding: {
                            left: t.LengthPercentage.length(isSmall() ? 8 : 12),
                            right: t.LengthPercentage.length(isSmall() ? 8 : 12),
                            top: t.LengthPercentage.length(0),
                            bottom: t.LengthPercentage.length(0),
                          },
                        }),
                        onClick: () => props.store.enqueueAll(),
                      }),
                    ),
                }),
                Spacer({ grow: 1 }),
                Show({
                  when: props.store.hasCleanMenu,
                  children: buildCleanMenuButton,
                }),
              ),
            children: (skelScope) =>
              Row(
                skelScope,
                {
                  width: contentWidth,
                  height: WATCH_LATER_TOOLBAR_HEIGHT,
                  align: 'center',
                  gap: 8,
                  shrink: 0,
                  visual: fixed({ hit: HitMode.IgnoreSubtree }),
                },
                Show({
                  when: props.store.queueVisible,
                  children: (qSkelScope) =>
                    Row(
                      qSkelScope,
                      {
                        align: 'center',
                        gap: () => (isSmall() ? 6 : 8),
                        shrink: 0,
                        visual: fixed({ hit: HitMode.IgnoreSubtree }),
                      },
                      Skeleton(qSkelScope, {
                        width: () => (isSmall() ? 88 : 104),
                        height: toolbarButtonHeight,
                        radius: () => toolbarButtonHeight() * 0.5,
                        color: () => color4f(palette().soft),
                      }),
                      Skeleton(qSkelScope, {
                        width: () => (isSmall() ? 88 : 104),
                        height: toolbarButtonHeight,
                        radius: () => toolbarButtonHeight() * 0.5,
                        color: () => color4f(palette().soft),
                      }),
                    ),
                }),
                Spacer({ grow: 1 }),
                Row(
                  skelScope,
                  {
                    width: HIT_TARGET_MIN,
                    height: HIT_TARGET_MIN,
                    align: 'center',
                    justify: 'center',
                    shrink: 0,
                    visual: fixed({ hit: HitMode.IgnoreSubtree }),
                  },
                  Skeleton(skelScope, {
                    width: toolbarButtonHeight,
                    height: toolbarButtonHeight,
                    radius: () => toolbarButtonHeight() * 0.5,
                    color: () => color4f(palette().soft),
                  }),
                ),
              ),
          }),
        ),
    });
  }

  // ---------------------------------------------------------------------------
  // 4. Skeleton Grid (8 equal-height cards: desktop multi-col Grid / mobile rows)
  // ---------------------------------------------------------------------------
  function buildSkeletonCards(_skelScope: Scope): LimChild {
    return Show({
      when: isMobile,
      fallback: (desktopScope) =>
        Grid(
          desktopScope,
          {
            width: contentWidth,
            columns,
            columnGap: WATCH_LATER_GRID_COL_GAP,
            rowGap: WATCH_LATER_DESKTOP_ROW_GAP,
            visual: fixed({ hit: HitMode.IgnoreSubtree }),
          },
          ...SKELETON_INDICES.map(() =>
            Column(
              desktopScope,
              {
                width: cardWidth,
                height: rowHeight,
                shrink: 0,
                visual: fixed({ hit: HitMode.IgnoreSubtree }),
              },
              Skeleton(desktopScope, {
                width: coverWidth,
                height: coverHeight,
                radius: fixed(RADIUS.thumb),
                color: () => color4f(palette().soft),
              }),
              Column(
                desktopScope,
                {
                  width: cardWidth,
                  gap: 6,
                  padding: { top: 10 },
                  shrink: 0,
                  visual: fixed({ hit: HitMode.IgnoreSubtree }),
                },
                Skeleton(desktopScope, {
                  width: () => Math.max(24, Math.floor(cardWidth() * 0.92)),
                  height: fixed(14),
                  radius: fixed(6),
                  color: () => color4f(palette().soft),
                }),
                Skeleton(desktopScope, {
                  width: () => Math.max(24, Math.floor(cardWidth() * 0.65)),
                  height: fixed(14),
                  radius: fixed(6),
                  color: () => color4f(palette().soft),
                }),
                Skeleton(desktopScope, {
                  width: () => Math.max(24, Math.floor(cardWidth() * 0.48)),
                  height: fixed(13),
                  radius: fixed(6),
                  color: () => color4f(palette().soft),
                  style: fixed({ margin: { top: t.LengthPercentageAuto.length(4) } }),
                }),
              ),
            ),
          ),
        ),
      children: (mobileScope) => {
        const mobileCaptionW = computed(() =>
          Math.max(40, contentWidth() - coverWidth() - (isSmall() ? 10 : 12)),
        );
        return Column(
          mobileScope,
          {
            width: contentWidth,
            gap: WATCH_LATER_MOBILE_ROW_GAP,
            shrink: 0,
            visual: fixed({ hit: HitMode.IgnoreSubtree }),
          },
          ...SKELETON_INDICES.map(() =>
            Row(
              mobileScope,
              {
                width: contentWidth,
                minHeight: rowHeight,
                align: 'start',
                gap: () => (isSmall() ? 10 : 12),
                shrink: 0,
                visual: fixed({ hit: HitMode.IgnoreSubtree }),
              },
              Skeleton(mobileScope, {
                width: coverWidth,
                height: coverHeight,
                radius: fixed(8),
                color: () => color4f(palette().soft),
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
                  color: () => color4f(palette().soft),
                }),
                Skeleton(mobileScope, {
                  width: () => Math.max(24, Math.floor(mobileCaptionW() * 0.62)),
                  height: fixed(12),
                  radius: fixed(6),
                  color: () => color4f(palette().soft),
                }),
                Skeleton(mobileScope, {
                  width: () => Math.max(24, Math.floor(mobileCaptionW() * 0.45)),
                  height: fixed(12),
                  radius: fixed(6),
                  color: () => color4f(palette().soft),
                  style: fixed({ margin: { top: t.LengthPercentageAuto.length(4) } }),
                }),
              ),
            ),
          ),
        );
      },
    });
  }

  // ---------------------------------------------------------------------------
  // 5. Empty State Card (with reset button when `resetLabel != null`)
  // ---------------------------------------------------------------------------
  function buildEmptyCard(emptyScope: Scope): LimChild {
    return Card(
      emptyScope,
      {
        palette,
        width: contentWidth,
        radius: RADIUS.card,
        outlined: true,
        style: () => ({
          flexShrink: 0,
          justifyContent: t.JustifyContent.Center,
          minSize: {
            height: t.Dimension.length(Math.max(220, Math.floor(props.viewportHeight() * 0.42))),
          },
        }),
      },
      EmptyState(emptyScope, {
        icon: fixed('later'),
        title: props.store.emptyText,
        description: () => {
          const hint = props.store.hintText().trim();
          return hint.length > 0 ? hint : undefined;
        },
        actionLabel: () => {
          const reset = props.store.resetLabel();
          return reset !== null && reset.trim().length > 0 ? reset : undefined;
        },
        onAction: () => props.store.setFilter(false),
        palette,
        interactions: props.interactions,
        reduced: props.reduced,
      }),
    );
  }

  // ---------------------------------------------------------------------------
  // 6. Virtual Row Renderer (Desktop Taffy Grid / Mobile 1-col Horizontal Card)
  // ---------------------------------------------------------------------------
  function renderVirtualRow(rowScope: Scope, row: Accessor<WatchLaterVirtualRow>): LimChild {
    if (untrack(isMobile)) {
      const initialItem = untrack(row).items[0]!;
      const singleItem = computed(() => row().items[0] ?? initialItem);
      return WatchLaterCard(rowScope, {
        item: singleItem,
        mobile: isMobile,
        small: isSmall,
        coarse: props.store.coarse,
        cardWidth,
        coverWidth,
        coverHeight,
        rowHeight,
        palette,
        reduced: props.reduced,
        interactions: props.interactions,
        store: props.store,
      });
    }

    return Grid(
      rowScope,
      {
        width: contentWidth,
        columns,
        columnGap: WATCH_LATER_GRID_COL_GAP,
        visual: fixed({ hit: HitMode.PassThroughSelf }),
      },
      For({
        each: () => row().items,
        key: (entry) => `${entry.index}:${entry.id}`,
        children: (cardScope, itemAcc) =>
          WatchLaterCard(cardScope, {
            item: itemAcc,
            mobile: isMobile,
            small: isSmall,
            coarse: props.store.coarse,
            cardWidth,
            coverWidth,
            coverHeight,
            rowHeight,
            palette,
            reduced: props.reduced,
            interactions: props.interactions,
            store: props.store,
          }),
      }),
    );
  }

  // ---------------------------------------------------------------------------
  // 7. Authenticated Body (Filter Tabs + Synchronized Fade + VirtualList)
  // ---------------------------------------------------------------------------
  const renderAuthenticatedBody = (authScope: Scope): LimChild => {
    const contentFadeSlot = createTabContentFade(
      authScope,
      props.store.activeFilter,
      props.reduced,
    );

    const listPadding = computed(() => ({
      top: 14,
      left: leftPad(),
      right: rightPad(),
      bottom: bottomPad(),
    }));

    return Column(
      authScope,
      {
        width: props.width,
        grow: 1,
        visual: fixed({ hit: HitMode.PassThroughSelf }),
      },
      Column(
        authScope,
        {
          width: props.width,
          shrink: 0,
          padding: computed(() => ({
            top: WATCH_LATER_FILTER_TOP_GAP,
            left: leftPad(),
            right: rightPad(),
          })),
          visual: () => ({
            hit: HitMode.PassThroughSelf,
            underlay: [{ op: 'shape', paint: { color: color4f(palette().bg) } }],
          }),
        },
        Tabs(authScope, {
          items: props.store.filterTabs,
          activeId: props.store.activeFilter,
          onSelect: (id) => props.store.setFilter(id === 'unfinished'),
          variant: 'underline',
          height: WATCH_LATER_FILTER_TABS_HEIGHT,
          width: contentWidth,
          itemWidth: () =>
            isMobile() ? Math.min(116, Math.max(92, Math.floor(contentWidth() * 0.34))) : 108,
          palette,
          interactions: props.interactions,
          reduced: props.reduced,
        }),
        buildHairlineDivider(palette),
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
        VirtualList(authScope, {
          items: virtualRows,
          keyOf: (row) => `${isMobile() ? 'm' : 'd'}:${row.key}`,
          fixedItemHeight: () => rowHeight(),
          primary: true,
          gap: rowGap,
          viewportHeight: listViewportHeight,
          width: props.width,
          overscan: 3,
          initialOffset: untrack(props.store.initialScrollY),
          padding: listPadding,
          onController: props.onListController,
          header: (headerScope) =>
            Column(
              headerScope,
              {
                width: contentWidth,
                shrink: 0,
                visual: fixed({ hit: HitMode.PassThroughSelf }),
              },
              buildQueueToolbar(headerScope),
              Show({
                when: refreshFailure,
                children: (refreshScope) =>
                  Column(
                    refreshScope,
                    {
                      width: contentWidth,
                      padding: () => ({ bottom: isMobile() ? 14 : 16 }),
                      shrink: 0,
                      visual: fixed({ hit: HitMode.PassThroughSelf }),
                    },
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
            ),
          renderItem: renderVirtualRow,
          footer: (footerScope) =>
            Column(
              footerScope,
              {
                width: contentWidth,
                shrink: 0,
                visual: fixed({ hit: HitMode.PassThroughSelf }),
              },
              Show({
                when: initialFailure,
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
                when: () => initialFailure() === null && props.store.showSkeleton(),
                children: buildSkeletonCards,
              }),
              Show({
                when: () => initialFailure() === null && props.store.mode() === 'empty',
                children: buildEmptyCard,
              }),
              Show({
                when: appendFailure,
                children: (appendScope) =>
                  Column(
                    appendScope,
                    {
                      width: contentWidth,
                      padding: { top: 16, bottom: 8 },
                      shrink: 0,
                      visual: fixed({ hit: HitMode.PassThroughSelf }),
                    },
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
    topTabsBar,
    Show({
      when: props.store.requiresLogin,
      fallback: renderAuthenticatedBody,
      children: renderGuestGate,
    }),
  );
}

export function toWatchLaterProjection(address: WatchLaterPageAddress): WatchLaterProjection {
  const projected = address.snapshot?.watchLaterData;
  if (projected !== null && projected !== undefined) {
    return projected;
  }

  const snap = address.snapshot;
  const totalCount = 0;
  const watchedCount = 0;
  const filterPending = address.params?.pending === true || address.params?.filter === 'unwatched';
  const loading = address.loading;
  const needsGate = !address.loading && snap?.authenticated === false;

  const label = (name: string, count: number): string => (loading ? name : `${name} ${count}`);
  const allLabel = label('全部', totalCount);
  const unfinishedLabel = label('未看完', Math.max(0, totalCount - watchedCount));

  return {
    gate: needsGate
      ? {
          icon: 'later',
          title: '',
          hint: WATCH_LATER_GATE_DEFAULT_HINT,
          buttonLabel: WATCH_LATER_GATE_DEFAULT_ACTION,
        }
      : null,
    topTabs: DEFAULT_WATCH_LATER_TOP_TABS,
    loading,
    pending: snap?.pending === true,
    filterPending,
    allLabel,
    unfinishedLabel,
    totalCount,
    watchedCount,
    queueVisible: address.queueVisible?.() ?? false,
    showQueue: totalCount > 0,
    hasCleanMenu: totalCount > 0,
    emptyText: filterPending ? '列表里的视频都看完了' : '稍后再看列表为空',
    hintText: filterPending ? '' : '可在任意视频卡片「⋯」或播放页一键加入',
    resetLabel: filterPending ? allLabel : null,
    items: [],
    coarse: address.coarse === true,
    initialScrollY: 0,
  };
}

export function readWatchLaterFrame(address: WatchLaterPageAddress): M4PageFrame {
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
  const left = margin + (address.safeLeft ?? 0);
  const right = margin + (address.safeRight ?? 0);
  const available = Math.max(1, address.w - left - right);
  const width = Math.min(available, WATCH_LATER_MAX_WIDTH);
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

export function mountWatchLaterPage(
  scope: Scope,
  ctx: WatchLaterPageContext,
): MountedWatchLaterPage {
  const initial = untrack(ctx.address);
  const store = createWatchLaterStore(
    toWatchLaterProjection(initial),
    emitUiIntent,
    normalizeLoadFailure(initial.loadFailure),
  );
  const node = WatchLaterView(scope, {
    width: () => ctx.address().w,
    height: () => ctx.address().h,
    viewportHeight: () => ctx.address().viewportHeight,
    frame: () => readWatchLaterFrame(ctx.address()),
    dark: ctx.dark,
    reduced: ctx.reduced,
    store,
    interactions: ctx.interactions,
  });
  return {
    node,
    sync(address: WatchLaterPageAddress) {
      store.sync(toWatchLaterProjection(address), normalizeLoadFailure(address.loadFailure));
    },
  };
}
