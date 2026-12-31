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
  HitMode,
  engine,
  taffy,
  type Color4f,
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
  Card,
  Column,
  EmptyState,
  Grid,
  Icon,
  Image,
  RetryState,
  Row,
  ScrollView,
  SegmentedControl,
  Skeleton,
  Spacer,
  Tabs,
  Text,
  VirtualList,
  createTabContentFade,
  type SpacingInput,
  type TabItem,
  type VirtualListController,
} from '../../components';
import type { LoadFailure } from '../../contracts/loadFailure';
import type {
  FavoritesPgcSeasonItem,
  FavoritesPgcTabOption,
  FavoritesTimelineEpisodeItem,
} from '../../contracts/m4';
import { observeNodeLayout } from '../../native/layoutMeasure';
import { createTactileScale } from '../../native/motion';
import type { AnchorBoxTuple } from '../../native/uiIntents';
import type { FavoritesStore } from '../../stores/favorites';
import { SCALE } from '../../theme/motion';
import { TYPOGRAPHY, color4f, type ThemePalette } from '../../theme/tokens';

export const PGC_COMPACT_BREAKPOINT = 680;
export const PGC_SMALL_BREAKPOINT = 420;
export const PGC_SEASON_SKELETON_COUNT = 6;
export const PGC_TIMELINE_DAY_SKELETON_COUNT = 7;
export const PGC_TIMELINE_EPISODE_SKELETON_COUNT = 4;

const POSTER_ASPECT_RATIO = 4 / 3;
const NOTICE_CARD_MAX_WIDTH = 448;
const TIMELINE_EMPTY_CARD_HEIGHT = 136;
const TIMELINE_DAY_STRIP_HEIGHT = 50;
const DAY_SKELETON_INDICES = [0, 1, 2, 3, 4, 5, 6] as const;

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

export interface PgcCardMetrics {
  readonly pad: number;
  readonly gap: number;
  readonly posterWidth: number;
  readonly posterHeight: number;
  readonly cardHeight: number;
}

function quantizeDp(value: number): number {
  return Math.trunc(value * 64) / 64;
}

export function computePgcSeasonColumns(contentWidth: number, viewportWidth: number): number {
  if (viewportWidth <= PGC_COMPACT_BREAKPOINT) return 1;
  return Math.max(1, Math.floor((contentWidth + 16) / 320));
}

export function computePgcSeasonCardMetrics(viewportWidth: number): PgcCardMetrics {
  const small = viewportWidth <= PGC_SMALL_BREAKPOINT;
  const pad = small ? 13 : quantizeDp(14.6);
  const gap = small ? 12 : quantizeDp(14.4);
  const posterWidth = small ? 72 : 88;
  const posterHeight = quantizeDp(posterWidth * POSTER_ASPECT_RATIO);
  return {
    pad,
    gap,
    posterWidth,
    posterHeight,
    cardHeight: Math.ceil(posterHeight + pad * 2),
  };
}

export function computePgcTimelineColumns(viewportWidth: number): number {
  return viewportWidth <= PGC_COMPACT_BREAKPOINT ? 1 : 2;
}

export function computePgcTimelineCardMetrics(viewportWidth: number): PgcCardMetrics {
  const small = viewportWidth <= PGC_SMALL_BREAKPOINT;
  const pad = quantizeDp(small ? 12.2 : 13.8);
  const gap = quantizeDp(small ? 10.4 : 13.6);
  const posterWidth = small ? 64 : 72;
  const posterHeight = quantizeDp(posterWidth * POSTER_ASPECT_RATIO);
  return {
    pad,
    gap,
    posterWidth,
    posterHeight,
    cardHeight: Math.ceil(Math.max(posterHeight, 88) + pad * 2),
  };
}

export function resolveInnerBorderColor(palette: ThemePalette): Color4f {
  return palette.dark ? color4f('#ffffff', 20 / 255) : color4f('#0f172a', 20 / 255);
}

export function resolveAnchorBoxTuple(
  handle: NodeHandle | null,
  pointer: PointerDetail | null | undefined,
  fallbackW: number,
  fallbackH: number,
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
  return [0, 0, Math.max(1, fallbackW), Math.max(1, fallbackH)];
}

export function buildHorizontalDivider(palette: Accessor<ThemePalette>): LimChild {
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
      content: [{ op: 'shape', paint: { color: color4f(palette().line) } }],
    }),
  });
}

function optionId(opt: FavoritesPgcTabOption, index?: number): string {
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

function toTabItems(options: readonly FavoritesPgcTabOption[]): readonly TabItem[] {
  return options.map((opt, idx) => ({
    id: optionId(opt, idx),
    label: opt.label,
  }));
}

function activeOptionId(options: readonly FavoritesPgcTabOption[]): string {
  for (let i = 0; i < options.length; i++) {
    const opt = options[i]!;
    if (opt.active) return optionId(opt, i);
  }
  return options.length > 0 ? optionId(options[0]!, 0) : '';
}

function findOptionById(
  options: readonly FavoritesPgcTabOption[],
  id: string,
): FavoritesPgcTabOption | undefined {
  for (let i = 0; i < options.length; i++) {
    const opt = options[i]!;
    if (optionId(opt, i) === id) return opt;
  }
  return undefined;
}

interface PosterFrameProps {
  readonly assetKey: Accessor<string>;
  readonly mediaKey: Accessor<string>;
  readonly mediaTitle: Accessor<string>;
  readonly width: Accessor<number>;
  readonly height: Accessor<number>;
  readonly radius: number;
  readonly palette: Accessor<ThemePalette>;
}

function PosterFrame(scope: Scope, props: PosterFrameProps): LimChild {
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
    }),
  );
}

interface IconMenuTriggerProps {
  readonly size: Accessor<number>;
  readonly a11yLabel: Accessor<string>;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly reduced: Accessor<boolean>;
  readonly onTrigger: (anchor: AnchorBoxTuple) => void;
}

function SeasonMoreButton(scope: Scope, props: IconMenuTriggerProps): LimChild {
  const t = taffy();
  let btnHandle: NodeHandle | null = null;

  const interactive = useInteractive(scope, props.interactions, {
    onClick: (handle, pointer) => {
      const sz = props.size();
      props.onTrigger(resolveAnchorBoxTuple(handle ?? btnHandle, pointer, sz, sz));
    },
    trackPress: true,
    trackHover: true,
    pressInScroll: true,
    a11y: () => ({
      role: A11yRole.Button,
      label: props.a11yLabel(),
    }),
  });

  const style = computed<TaffyStyle>(() => {
    const sz = props.size();
    return {
      display: t.Display.Flex,
      flexDirection: t.FlexDirection.Row,
      alignItems: t.AlignItems.Center,
      justifyContent: t.JustifyContent.Center,
      flexShrink: 0,
      size: {
        width: t.Dimension.length(sz),
        height: t.Dimension.length(sz),
      },
    };
  });

  const visual = (): VisualSpec => {
    const p = props.palette();
    const sz = props.size();
    const hovered = !props.reduced() && interactive.hovered();
    const pressed = interactive.pressed();
    const shape: NodeShape = {
      kind: 'RRect',
      rect: { x: 0, y: 0, width: sz, height: sz },
      radius: sz * 0.5,
    };
    const spec: VisualSpec = {
      shape,
      hit: HitMode.Auto,
      ...(hovered
        ? {
            underlay: [{ op: 'shape', paint: { color: color4f(p.soft), antiAlias: true } }],
          }
        : {}),
    };
    if (pressed) {
      spec.layer = { opacity: 0.7 };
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
      name: fixed('more'),
      size: fixed(16),
      color: () => color4f(interactive.hovered() ? props.palette().ink : props.palette().muted),
    }),
  );
}

interface DayPillProps {
  readonly option: Accessor<FavoritesPgcTabOption>;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly reduced: Accessor<boolean>;
  readonly onSelect: () => void;
}

function DayPillButton(scope: Scope, props: DayPillProps): LimChild {
  const t = taffy();
  const measured = signal<{ readonly width: number; readonly height: number } | null>(null);
  const isActive = computed(() => props.option().active);
  const isToday = computed(() => props.option().label.startsWith('今天'));

  const interactive = useInteractive(scope, props.interactions, {
    onClick: () => props.onSelect(),
    trackPress: true,
    trackHover: true,
    pressInScroll: true,
    a11y: () => ({
      role: A11yRole.Tab,
      label: props.option().label,
      selected: isActive(),
    }),
  });

  const style = fixed<TaffyStyle>({
    display: t.Display.Flex,
    flexDirection: t.FlexDirection.Row,
    alignItems: t.AlignItems.Center,
    justifyContent: t.JustifyContent.Center,
    flexShrink: 0,
    gap: { width: t.LengthPercentage.length(5) },
    minSize: { width: t.Dimension.length(84) },
    size: { height: t.Dimension.length(TIMELINE_DAY_STRIP_HEIGHT) },
    padding: {
      left: t.LengthPercentage.length(16),
      right: t.LengthPercentage.length(16),
    },
  });

  const visual = (): VisualSpec => {
    const p = props.palette();
    const active = isActive();
    const today = isToday();
    const hovered = !props.reduced() && interactive.hovered();
    const pressed = interactive.pressed();
    const box = measured();
    const hasBounds = box !== null && box.width > 0 && box.height > 0;
    const w = hasBounds ? box.width : 0;
    const h = hasBounds ? box.height : TIMELINE_DAY_STRIP_HEIGHT;
    const radius = h * 0.5;
    const shape: NodeShape = hasBounds
      ? { kind: 'RRect', rect: { x: 0, y: 0, width: w, height: h }, radius }
      : { kind: 'SelfBox' };
    const bgHex = active ? p.cta : hovered ? p.hover : p.surface;
    const underlay: DrawOp[] = [{ op: 'shape', paint: { color: color4f(bgHex), antiAlias: true } }];
    if (!active && hasBounds && w > 1 && h > 1) {
      underlay.push({
        op: 'shape',
        geometry: {
          kind: 'RRect',
          rect: { x: 0.5, y: 0.5, width: w - 1, height: h - 1 },
          radius: Math.max(0, radius - 0.5),
        },
        paint: {
          style: 'Stroke',
          strokeWidth: 1,
          color: color4f(today ? p.strong : p.line),
          antiAlias: true,
        },
      });
    }
    const spec: VisualSpec = {
      shape,
      hit: HitMode.Auto,
      underlay,
    };
    if (pressed) {
      spec.layer = { opacity: 0.82 };
    }
    return spec;
  };

  let unobserve: (() => void) | undefined;
  return LimNode(
    {
      style,
      visual,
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
      when: () => isToday() && !isActive(),
      children: () =>
        LimNode({
          style: fixed({
            flexShrink: 0,
            size: { width: t.Dimension.length(6), height: t.Dimension.length(6) },
          }),
          visual: () => ({
            shape: { kind: 'RRect', rect: { x: 0, y: 0, width: 6, height: 6 }, radius: 3 },
            hit: HitMode.IgnoreSubtree,
            content: [
              { op: 'shape', paint: { color: color4f(props.palette().accent), antiAlias: true } },
            ],
          }),
        }),
    }),
    Text(scope, {
      text: () => props.option().label,
      fontSize: fixed(13),
      fontWeight: () => (isActive() || isToday() ? 600 : 500),
      color: () => color4f(isActive() ? props.palette().onCta : props.palette().ink),
      maxLines: fixed(1),
    }),
  );
}

interface SeasonRowSlice {
  readonly key: string;
  readonly skeleton: boolean;
  readonly items: readonly FavoritesPgcSeasonItem[];
  readonly skeletonSlots: readonly number[];
}

interface TimelineRowSlice {
  readonly key: string;
  readonly skeleton: boolean;
  readonly items: readonly FavoritesTimelineEpisodeItem[];
  readonly skeletonSlots: readonly number[];
}

// ---------------------------------------------------------------------------
// 1. PgcFollowView (`pgc-follow`)
// ---------------------------------------------------------------------------

export function PgcFollowView(scope: Scope, props: PgcViewProps): LimChild {
  const t = taffy();

  const pgcData = computed(() => props.store.pgc());
  const isCompact = computed(() => props.width() <= PGC_COMPACT_BREAKPOINT);
  const isSmall = computed(() => props.width() <= PGC_SMALL_BREAKPOINT);
  const touchControls = computed(() => props.width() <= 600 || props.store.coarse());

  const columns = computed(() => computePgcSeasonColumns(props.contentWidth(), props.width()));
  const metrics = computed(() => computePgcSeasonCardMetrics(props.width()));
  const rowGap = computed(() => (isCompact() ? 12 : 16));

  const kindOptions = computed<readonly FavoritesPgcTabOption[]>(() => pgcData()?.kindTabs ?? []);
  const statusOptions = computed<readonly FavoritesPgcTabOption[]>(
    () => pgcData()?.statusTabs ?? [],
  );
  const kindItems = computed(() => toTabItems(kindOptions()));
  const statusItems = computed(() => toTabItems(statusOptions()));
  const activeKindId = computed(() => activeOptionId(kindOptions()));
  const activeStatusId = computed(() => activeOptionId(statusOptions()));
  const segWidth = computed(() => Math.min(isCompact() ? 216 : 228, props.contentWidth()));
  const initialSegHeight = untrack(() => (props.width() <= PGC_COMPACT_BREAKPOINT ? 40 : 36));

  const fadeKey = computed(() => `${activeKindId()}|${activeStatusId()}`);
  const contentFadeSlot = createTabContentFade(scope, fadeKey, props.reduced);

  const showNotice = computed(() => pgcData()?.notice !== null && pgcData()?.notice !== undefined);
  const showSkeleton = computed(() => {
    const p = pgcData();
    return p !== null && p.notice === null && p.loading && p.items.length === 0;
  });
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

  const rowSlices = computed<readonly SeasonRowSlice[]>(() => {
    const p = pgcData();
    if (p === null || p.notice !== null || initialFailure() !== null) return [];
    const cols = columns();
    if (p.loading && p.items.length === 0) {
      const rows: SeasonRowSlice[] = [];
      for (let i = 0; i < PGC_SEASON_SKELETON_COUNT; i += cols) {
        const count = Math.min(cols, PGC_SEASON_SKELETON_COUNT - i);
        rows.push({
          key: `pgc-skel-row-${i}-${cols}`,
          skeleton: true,
          items: [],
          skeletonSlots: Array.from({ length: count }, (_, offset) => i + offset),
        });
      }
      return rows;
    }
    const items = p.items;
    if (items.length === 0) return [];
    const rows: SeasonRowSlice[] = [];
    for (let i = 0; i < items.length; i += cols) {
      const slice = items.slice(i, i + cols);
      rows.push({
        key: `pgc-row-${slice.map((item) => item.seasonId || item.index).join(',')}`,
        skeleton: false,
        items: slice,
        skeletonSlots: [],
      });
    }
    return rows;
  });

  function renderSeasonCardSkeleton(cardScope: Scope): LimChild {
    const pad = () => metrics().pad;
    const gap = () => metrics().gap;
    const pw = () => metrics().posterWidth;
    const ph = () => metrics().posterHeight;
    const h = () => metrics().cardHeight;

    return Card(
      cardScope,
      {
        palette: props.palette,
        height: h,
        radius: fixed(12),
        background: () => props.palette().surface,
        padding: pad,
        style: fixed({ flexShrink: 0, size: { width: t.Dimension.percent(1) } }),
      },
      Row(
        cardScope,
        { width: '100%', height: ph, gap, align: 'start' },
        Skeleton(cardScope, {
          width: pw,
          height: ph,
          radius: fixed(10),
          color: () => color4f(props.palette().soft),
        }),
        Column(
          cardScope,
          { grow: 1, shrink: 1, minWidth: 0, height: ph, justify: 'between' },
          Column(
            cardScope,
            { width: '100%', gap: 8 },
            Skeleton(cardScope, {
              width: fixed('100%'),
              height: fixed(16),
              radius: fixed(6),
              color: () => color4f(props.palette().soft),
            }),
            Skeleton(cardScope, {
              width: fixed(120),
              height: fixed(13),
              radius: fixed(6),
              color: () => color4f(props.palette().soft),
            }),
          ),
          Skeleton(cardScope, {
            width: fixed(140),
            height: fixed(13),
            radius: fixed(6),
            color: () => color4f(props.palette().soft),
          }),
        ),
      ),
    );
  }

  function renderSeasonCard(cardScope: Scope, item: Accessor<FavoritesPgcSeasonItem>): LimChild {
    const pad = computed(() => metrics().pad);
    const gap = computed(() => metrics().gap);
    const pw = computed(() => metrics().posterWidth);
    const ph = computed(() => metrics().posterHeight);
    const cardH = computed(() => metrics().cardHeight);
    const menuSize = computed(() => (touchControls() ? 40 : 32));
    const measured = signal<{ readonly width: number; readonly height: number } | null>(null);
    let cardHandle: NodeHandle | null = null;
    let cancelledByScroll = false;

    const interactive = useInteractive(cardScope, props.interactions, {
      onClick: () => {
        props.store.openSeason(item().index);
      },
      onContextMenu: (handle, pointer) => {
        const box = measured();
        props.store.openSeasonMenu(
          item().index,
          resolveAnchorBoxTuple(
            handle ?? cardHandle,
            pointer,
            box?.width ?? 300,
            box?.height ?? cardH(),
          ),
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
      onLongPress: (pointer) => {
        if (cancelledByScroll) return;
        const box = measured();
        props.store.openSeasonMenu(
          item().index,
          resolveAnchorBoxTuple(cardHandle, pointer, box?.width ?? 300, box?.height ?? cardH()),
        );
      },
      trackPress: true,
      trackHover: true,
      pressInScroll: true,
      a11y: () => ({
        role: A11yRole.Button,
        label: item().title,
        description: item().metaText,
      }),
    });

    const tactileScale = createTactileScale(cardScope, {
      width: () => measured()?.width ?? 300,
      height: cardH,
      pressed: () => !props.reduced() && interactive.pressed(),
      hovered: () => !props.reduced() && !props.store.coarse() && interactive.hovered(),
      reduced: props.reduced,
      pressScale: SCALE.press,
      hoverScale: SCALE.hover,
    });

    const cardStyle = computed<TaffyStyle>(() => {
      const p = pad();
      const lp = t.LengthPercentage.length(p);
      return {
        display: t.Display.Flex,
        flexDirection: t.FlexDirection.Row,
        alignItems: t.AlignItems.FlexStart,
        flexShrink: 0,
        gap: { width: t.LengthPercentage.length(gap()) },
        padding: { top: lp, right: lp, bottom: lp, left: lp },
        size: {
          width: t.Dimension.percent(1),
          height: t.Dimension.length(cardH()),
        },
      };
    });

    const cardVisual = (): VisualSpec => {
      const box = measured();
      const h = cardH();
      const hasBounds = box !== null && box.width > 0;
      const shape: NodeShape = hasBounds
        ? { kind: 'RRect', rect: { x: 0, y: 0, width: box.width, height: h }, radius: 12 }
        : { kind: 'SelfBox' };
      return {
        shape,
        hit: HitMode.Auto,
        transform: tactileScale.handle,
        underlay: [
          {
            op: 'shape',
            paint: { color: color4f(props.palette().surface), antiAlias: true },
          },
        ],
      };
    };

    let unobserve: (() => void) | undefined;

    const hasWatchedProgress = computed(() => {
      const cur = item();
      return cur.progressText.length > 0 && cur.progressText !== '尚未观看';
    });

    return LimNode(
      {
        style: cardStyle,
        visual: cardVisual,
        attach: interactive.attach,
        onMountNode: (handle) => {
          cardHandle = handle;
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
          cardHandle = null;
          unobserve?.();
          unobserve = undefined;
          measured(null);
        },
      },
      PosterFrame(cardScope, {
        assetKey: () => item().coverAsset,
        mediaKey: () => item().mediaKey,
        mediaTitle: () => item().title,
        width: pw,
        height: ph,
        radius: 10,
        palette: props.palette,
      }),
      Column(
        cardScope,
        {
          grow: 1,
          shrink: 1,
          minWidth: 0,
          height: ph,
          justify: 'between',
        },
        Column(
          cardScope,
          { width: '100%', gap: 5.6 },
          Row(
            cardScope,
            { width: '100%', align: 'start', justify: 'between', gap: 4 },
            Text(cardScope, {
              text: () => item().title,
              fontSize: () => (isSmall() ? 14 : 14.72),
              fontWeight: fixed(600),
              lineHeight: () => (isSmall() ? 14 : 14.72) * 1.4,
              color: () => color4f(props.palette().ink),
              maxLines: fixed(2),
              ellipsis: fixed(true),
              style: fixed({
                flexGrow: 1,
                flexShrink: 1,
                minSize: { width: t.Dimension.length(0) },
              }),
            }),
            SeasonMoreButton(cardScope, {
              size: menuSize,
              a11yLabel: () => `更多操作 ${item().title}`,
              palette: props.palette,
              interactions: props.interactions,
              reduced: props.reduced,
              onTrigger: (anchor) => props.store.openSeasonMenu(item().index, anchor),
            }),
          ),
          Show({
            when: () => item().metaText.length > 0,
            children: (metaScope) =>
              Text(metaScope, {
                text: () => item().metaText,
                fontSize: fixed(12.5),
                color: () => color4f(props.palette().muted),
                maxLines: fixed(1),
                ellipsis: fixed(true),
              }),
          }),
        ),
        Show({
          when: hasWatchedProgress,
          fallback: (fbScope) =>
            Text(fbScope, {
              text: () => (item().progressText.length > 0 ? item().progressText : '尚未观看'),
              fontSize: fixed(12.48),
              color: () => color4f(props.palette().muted),
              maxLines: fixed(1),
              ellipsis: fixed(true),
            }),
          children: (progScope) =>
            Row(
              progScope,
              { width: '100%', align: 'center', gap: 5.6 },
              Icon(progScope, {
                name: fixed('history'),
                size: fixed(13),
                color: () => color4f(props.palette().muted),
              }),
              Text(progScope, {
                text: () => item().progressText,
                fontSize: fixed(12.48),
                color: () => color4f(props.palette().secondary),
                maxLines: fixed(1),
                ellipsis: fixed(true),
                style: fixed({
                  flexGrow: 1,
                  flexShrink: 1,
                  minSize: { width: t.Dimension.length(0) },
                }),
              }),
            ),
        }),
      ),
    );
  }

  function renderPgcHeader(headerScope: Scope): LimChild {
    const segControl = (segScope: Scope): LimChild =>
      SegmentedControl(segScope, {
        items: kindItems,
        activeId: activeKindId,
        onSelect: (id) => {
          const opt = findOptionById(kindOptions(), id);
          if (opt !== undefined) props.store.selectPgcTarget(opt);
        },
        palette: props.palette,
        interactions: props.interactions,
        reduced: props.reduced,
        width: segWidth,
        height: initialSegHeight,
        pill: true,
      });

    const countNode = (): LimChild =>
      Show({
        when: () => {
          const text = pgcData()?.countText ?? '';
          return text.length > 0 ? text : null;
        },
        children: (textScope, countText) =>
          Text(textScope, {
            text: countText,
            fontSize: fixed(TYPOGRAPHY.micro),
            color: () => color4f(props.palette().muted),
            maxLines: fixed(1),
          }),
      });

    const statusTabsBar = (tabsScope: Scope): LimChild =>
      Tabs(tabsScope, {
        items: statusItems,
        activeId: activeStatusId,
        onSelect: (id) => {
          const opt = findOptionById(statusOptions(), id);
          if (opt !== undefined) props.store.selectPgcTarget(opt);
        },
        variant: 'underline',
        height: 44,
        width: () =>
          isCompact()
            ? props.contentWidth()
            : Math.min(248, Math.max(160, props.contentWidth() - segWidth() - 16 - 92)),
        palette: props.palette,
        interactions: props.interactions,
        reduced: props.reduced,
      });

    return Column(
      headerScope,
      {
        width: props.contentWidth,
        shrink: 0,
        padding: { bottom: 16 },
      },
      props.topHeader !== undefined ? props.topHeader(headerScope) : null,
      Show({
        when: isCompact,
        fallback: (wideScope) =>
          Row(
            wideScope,
            { width: props.contentWidth, align: 'center', gap: 16, shrink: 0 },
            segControl(wideScope),
            Show({
              when: () => statusOptions().length > 0,
              children: (stScope) => statusTabsBar(stScope),
            }),
            Spacer({ grow: 1 }),
            countNode(),
          ),
        children: (compactScope) =>
          Column(
            compactScope,
            { width: props.contentWidth, gap: 7.2, shrink: 0 },
            Row(
              compactScope,
              { width: props.contentWidth, align: 'center', justify: 'between', gap: 12 },
              segControl(compactScope),
              countNode(),
            ),
            Show({
              when: () => statusOptions().length > 0,
              children: (stScope) =>
                Column(
                  stScope,
                  { width: props.contentWidth, shrink: 0 },
                  statusTabsBar(stScope),
                  buildHorizontalDivider(props.palette),
                ),
            }),
          ),
      }),
      Show({
        when: refreshFailure,
        children: (refreshScope) =>
          Column(
            refreshScope,
            { width: props.contentWidth, padding: { top: 12 }, shrink: 0 },
            RetryState(refreshScope, {
              failure: refreshFailure,
              onRetry: () => props.store.retry('refresh'),
              busy: props.store.pending,
              width: props.contentWidth,
              palette: props.palette,
              interactions: props.interactions,
              reduced: props.reduced,
              pressInScroll: true,
            }),
          ),
      }),
    );
  }

  function renderPgcFooter(footerScope: Scope): LimChild {
    return Column(
      footerScope,
      {
        width: props.contentWidth,
        align: 'center',
        shrink: 0,
      },
      Show({
        when: initialFailure,
        children: (retryScope) =>
          RetryState(retryScope, {
            failure: initialFailure,
            onRetry: () => props.store.retry('initial'),
            busy: props.store.pending,
            width: props.contentWidth,
            palette: props.palette,
            interactions: props.interactions,
            reduced: props.reduced,
            pressInScroll: true,
          }),
      }),
      Show({
        when: () => initialFailure() === null && showNotice(),
        children: (noticeScope) =>
          Card(
            noticeScope,
            {
              palette: props.palette,
              width: () => Math.min(props.contentWidth(), NOTICE_CARD_MAX_WIDTH),
              radius: fixed(16),
              background: () => props.palette().surface,
              style: fixed({
                margin: { top: t.LengthPercentageAuto.length(24) },
              }),
            },
            EmptyState(noticeScope, {
              icon: fixed('film'),
              title: () => pgcData()?.notice?.title ?? '',
              description: () => pgcData()?.notice?.hint ?? '',
              actionLabel: () => pgcData()?.notice?.buttonLabel ?? '',
              onAction: () => props.store.triggerPgcNoticeAction(),
              palette: props.palette,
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
            { width: props.contentWidth, padding: { top: 16, bottom: 12 }, shrink: 0 },
            RetryState(appendScope, {
              failure: appendFailure,
              onRetry: () => props.store.retry('append'),
              busy: props.store.pending,
              width: props.contentWidth,
              palette: props.palette,
              interactions: props.interactions,
              reduced: props.reduced,
              pressInScroll: true,
            }),
          ),
      }),
      Show({
        when: () => {
          const p = pgcData();
          return (
            initialFailure() === null &&
            appendFailure() === null &&
            p !== null &&
            p.notice === null &&
            p.hasMore &&
            p.loading &&
            p.items.length > 0
          );
        },
        children: (moreScope) =>
          Column(
            moreScope,
            { width: '100%', align: 'center', padding: { top: 16, bottom: 12 } },
            Text(moreScope, {
              text: fixed('加载更多…'),
              fontSize: fixed(TYPOGRAPHY.micro),
              color: () => color4f(props.palette().muted),
              align: fixed('center'),
            }),
          ),
      }),
      Show({
        when: () => {
          const p = pgcData();
          return (
            initialFailure() === null &&
            appendFailure() === null &&
            p !== null &&
            p.notice === null &&
            !showSkeleton() &&
            !p.hasMore &&
            p.items.length > 0 &&
            p.footerText.length > 0
          );
        },
        children: (endScope) =>
          Column(
            endScope,
            { width: '100%', align: 'center', padding: { top: 18, bottom: 12 } },
            Text(endScope, {
              text: () => pgcData()?.footerText ?? '',
              fontSize: fixed(TYPOGRAPHY.micro),
              color: () => color4f(props.palette().muted),
              align: fixed('center'),
            }),
          ),
      }),
    );
  }

  return VirtualList(scope, {
    items: rowSlices,
    keyOf: (row) => row.key,
    fixedItemHeight: () => metrics().cardHeight,
    primary: true,
    viewportHeight: props.viewportHeight,
    width: props.width,
    gap: rowGap,
    overscan: 3,
    padding: props.pagePadding,
    initialOffset: untrack(() => props.store.initialScrollY()),
    onEndReached: () => props.store.loadMore(),
    onController: props.onListController,
    style: fixed({
      position: t.Position.Absolute,
      inset: {
        left: t.LengthPercentageAuto.length(0),
        top: t.LengthPercentageAuto.length(0),
      },
    }),
    header: renderPgcHeader,
    renderItem: (rowScope, row) =>
      Grid(
        rowScope,
        {
          columns,
          columnGap: 16,
          width: props.contentWidth,
          visual: () => ({
            hit: HitMode.PassThroughSelf,
            ...(contentFadeSlot.active() ? { layer: { opacity: contentFadeSlot.handle } } : {}),
          }),
        },
        Show({
          when: () => row().skeleton,
          fallback: () =>
            For({
              each: () => row().items,
              key: (item) => item.seasonId || item.index,
              children: (cardScope, item) => renderSeasonCard(cardScope, item),
            }),
          children: () =>
            For({
              each: () => row().skeletonSlots,
              key: (slot) => slot,
              children: (cardScope) => renderSeasonCardSkeleton(cardScope),
            }),
        }),
      ),
    footer: renderPgcFooter,
  });
}

// ---------------------------------------------------------------------------
// 2. PgcTimelineView (`pgc-timeline`)
// ---------------------------------------------------------------------------

export function PgcTimelineView(scope: Scope, props: PgcViewProps): LimChild {
  const t = taffy();

  const timelineData = computed(() => props.store.timeline());
  const isCompact = computed(() => props.width() <= PGC_COMPACT_BREAKPOINT);
  const isSmall = computed(() => props.width() <= PGC_SMALL_BREAKPOINT);

  const columns = computed(() => computePgcTimelineColumns(props.width()));
  const metrics = computed(() => computePgcTimelineCardMetrics(props.width()));
  const rowGap = computed(() => (isCompact() ? 11.2 : 13.6));

  const kindOptions = computed<readonly FavoritesPgcTabOption[]>(
    () => timelineData()?.kindTabs ?? [],
  );
  const typeOptions = computed<readonly FavoritesPgcTabOption[]>(
    () => timelineData()?.typeTabs ?? [],
  );
  const dayOptions = computed<readonly FavoritesPgcTabOption[]>(
    () => timelineData()?.dayTabs ?? [],
  );

  const kindItems = computed(() => toTabItems(kindOptions()));
  const typeItems = computed(() => toTabItems(typeOptions()));
  const activeKindId = computed(() => activeOptionId(kindOptions()));
  const activeTypeId = computed(() => activeOptionId(typeOptions()));
  const activeDayId = computed(() => activeOptionId(dayOptions()));

  const segWidth = computed(() => Math.min(isCompact() ? 216 : 228, props.contentWidth()));
  const initialSegHeight = untrack(() => (props.width() <= PGC_COMPACT_BREAKPOINT ? 40 : 36));

  const fadeKey = computed(() => `${activeTypeId()}|${activeDayId()}`);
  const contentFadeSlot = createTabContentFade(scope, fadeKey, props.reduced);

  const showSkeleton = computed(() => {
    const tl = timelineData();
    return tl !== null && tl.loading && tl.items.length === 0;
  });

  const showEmpty = computed(() => {
    const tl = timelineData();
    return tl !== null && !tl.loading && tl.items.length === 0;
  });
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

  const rowSlices = computed<readonly TimelineRowSlice[]>(() => {
    const tl = timelineData();
    if (tl === null || initialFailure() !== null) return [];
    const cols = columns();
    if (tl.loading && tl.items.length === 0) {
      const rows: TimelineRowSlice[] = [];
      for (let i = 0; i < PGC_TIMELINE_EPISODE_SKELETON_COUNT; i += cols) {
        const count = Math.min(cols, PGC_TIMELINE_EPISODE_SKELETON_COUNT - i);
        rows.push({
          key: `tl-skel-row-${i}-${cols}`,
          skeleton: true,
          items: [],
          skeletonSlots: Array.from({ length: count }, (_, offset) => i + offset),
        });
      }
      return rows;
    }
    const items = tl.items;
    if (items.length === 0) return [];
    const rows: TimelineRowSlice[] = [];
    for (let i = 0; i < items.length; i += cols) {
      const slice = items.slice(i, i + cols);
      rows.push({
        key: `tl-row-${slice.map((item) => item.mediaKey || item.index).join(',')}`,
        skeleton: false,
        items: slice,
        skeletonSlots: [],
      });
    }
    return rows;
  });

  function renderEpisodeSkeleton(cardScope: Scope): LimChild {
    const pad = () => metrics().pad;
    const gap = () => metrics().gap;
    const pw = () => metrics().posterWidth;
    const ph = () => metrics().posterHeight;
    const h = () => metrics().cardHeight;

    return Card(
      cardScope,
      {
        palette: props.palette,
        height: h,
        radius: fixed(12),
        background: () => props.palette().surface,
        padding: pad,
        style: fixed({ flexShrink: 0, size: { width: t.Dimension.percent(1) } }),
      },
      Row(
        cardScope,
        { width: '100%', height: ph, gap, align: 'center' },
        Skeleton(cardScope, {
          width: pw,
          height: ph,
          radius: fixed(8),
          color: () => color4f(props.palette().soft),
        }),
        Column(
          cardScope,
          { grow: 1, shrink: 1, minWidth: 0, height: ph, justify: 'between' },
          Column(
            cardScope,
            { width: '100%', gap: 7 },
            Skeleton(cardScope, {
              width: fixed(108),
              height: fixed(12.8),
              radius: fixed(6),
              color: () => color4f(props.palette().soft),
            }),
            Skeleton(cardScope, {
              width: fixed('100%'),
              height: fixed(13),
              radius: fixed(6),
              color: () => color4f(props.palette().soft),
            }),
            Skeleton(cardScope, {
              width: fixed(130),
              height: fixed(13),
              radius: fixed(6),
              color: () => color4f(props.palette().soft),
            }),
          ),
          Skeleton(cardScope, {
            width: fixed(86),
            height: fixed(12),
            radius: fixed(6),
            color: () => color4f(props.palette().soft),
          }),
        ),
      ),
    );
  }

  function renderEpisodeCard(
    cardScope: Scope,
    item: Accessor<FavoritesTimelineEpisodeItem>,
  ): LimChild {
    const pad = computed(() => metrics().pad);
    const gap = computed(() => metrics().gap);
    const pw = computed(() => metrics().posterWidth);
    const ph = computed(() => metrics().posterHeight);
    const cardH = computed(() => metrics().cardHeight);
    const measured = signal<{ readonly width: number; readonly height: number } | null>(null);

    const interactive = useInteractive(cardScope, props.interactions, {
      onClick: () => props.store.openEpisode(item().index),
      trackPress: true,
      trackHover: true,
      pressInScroll: true,
      a11y: () => ({
        role: A11yRole.Button,
        label: item().title || '未命名番剧',
        description: `${item().pubTime || '--:--'} · ${item().stateText}`,
      }),
    });

    const tactileScale = createTactileScale(cardScope, {
      width: () => measured()?.width ?? 320,
      height: cardH,
      pressed: () => !props.reduced() && interactive.pressed(),
      hovered: () => !props.reduced() && !props.store.coarse() && interactive.hovered(),
      reduced: props.reduced,
      pressScale: SCALE.press,
      hoverScale: SCALE.hover,
    });

    const cardStyle = computed<TaffyStyle>(() => {
      const p = pad();
      const lp = t.LengthPercentage.length(p);
      return {
        display: t.Display.Flex,
        flexDirection: t.FlexDirection.Row,
        alignItems: t.AlignItems.Center,
        flexShrink: 0,
        gap: { width: t.LengthPercentage.length(gap()) },
        padding: { top: lp, right: lp, bottom: lp, left: lp },
        size: {
          width: t.Dimension.percent(1),
          height: t.Dimension.length(cardH()),
        },
      };
    });

    const cardVisual = (): VisualSpec => {
      const box = measured();
      const h = cardH();
      const hasBounds = box !== null && box.width > 0;
      const shape: NodeShape = hasBounds
        ? { kind: 'RRect', rect: { x: 0, y: 0, width: box.width, height: h }, radius: 12 }
        : { kind: 'SelfBox' };
      return {
        shape,
        hit: HitMode.Auto,
        transform: tactileScale.handle,
        underlay: [
          {
            op: 'shape',
            paint: { color: color4f(props.palette().surface), antiAlias: true },
          },
        ],
      };
    };

    let unobserve: (() => void) | undefined;

    return LimNode(
      {
        style: cardStyle,
        visual: cardVisual,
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
      PosterFrame(cardScope, {
        assetKey: () => item().coverAsset,
        mediaKey: () => item().mediaKey,
        mediaTitle: () => item().title || '未命名番剧',
        width: pw,
        height: ph,
        radius: 8,
        palette: props.palette,
      }),
      Column(
        cardScope,
        { grow: 1, shrink: 1, minWidth: 0, justify: 'center', gap: 4.8 },
        Row(
          cardScope,
          { width: '100%', align: 'center', gap: 4.8 },
          Text(cardScope, {
            text: () => (item().pubTime.length > 0 ? item().pubTime : '--:--'),
            fontSize: fixed(12.5),
            fontWeight: fixed(600),
            color: () => color4f(item().published ? props.palette().ink : props.palette().muted),
            maxLines: fixed(1),
          }),
          Text(cardScope, {
            text: fixed('·'),
            fontSize: fixed(12.5),
            color: () => color4f(props.palette().muted),
            maxLines: fixed(1),
          }),
          Text(cardScope, {
            text: () => item().stateText,
            fontSize: fixed(12.5),
            color: () =>
              color4f(item().published ? props.palette().secondary : props.palette().muted),
            maxLines: fixed(1),
            ellipsis: fixed(true),
            style: fixed({
              flexGrow: 1,
              flexShrink: 1,
              minSize: { width: t.Dimension.length(0) },
            }),
          }),
        ),
        Text(cardScope, {
          text: () => (item().title.length > 0 ? item().title : '未命名番剧'),
          fontSize: () => (isSmall() ? 14 : 14.72),
          fontWeight: fixed(600),
          lineHeight: () => (isSmall() ? 14 : 14.72) * 1.4,
          color: () => color4f(props.palette().ink),
          maxLines: fixed(2),
          ellipsis: fixed(true),
        }),
        Show({
          when: () => item().followsText.length > 0,
          children: (followScope) =>
            Text(followScope, {
              text: () => item().followsText,
              fontSize: fixed(TYPOGRAPHY.micro),
              color: () => color4f(props.palette().muted),
              maxLines: fixed(1),
              ellipsis: fixed(true),
            }),
        }),
      ),
    );
  }

  function renderTimelineHeader(headerScope: Scope): LimChild {
    return Column(
      headerScope,
      {
        width: props.contentWidth,
        shrink: 0,
        padding: { bottom: 17.6 },
      },
      props.topHeader !== undefined ? props.topHeader(headerScope) : null,
      Row(
        headerScope,
        {
          width: props.contentWidth,
          align: 'center',
          padding: { bottom: 16 },
          shrink: 0,
        },
        SegmentedControl(headerScope, {
          items: kindItems,
          activeId: activeKindId,
          onSelect: (id) => {
            const opt = findOptionById(kindOptions(), id);
            if (opt !== undefined) props.store.selectPgcTarget(opt);
          },
          palette: props.palette,
          interactions: props.interactions,
          reduced: props.reduced,
          width: segWidth,
          height: initialSegHeight,
          pill: true,
        }),
      ),
      Row(
        headerScope,
        {
          width: props.contentWidth,
          align: 'center',
          justify: 'between',
          gap: 12,
          shrink: 0,
        },
        Tabs(headerScope, {
          items: typeItems,
          activeId: activeTypeId,
          onSelect: (id) => {
            const opt = findOptionById(typeOptions(), id);
            if (opt !== undefined) props.store.selectPgcTarget(opt);
          },
          variant: 'underline',
          height: 44,
          itemWidth: () => 72,
          palette: props.palette,
          interactions: props.interactions,
          reduced: props.reduced,
        }),
        Show({
          when: () => {
            const count = timelineData()?.countText ?? '';
            return count.length > 0 ? count : null;
          },
          children: (cntScope, countText) =>
            Text(cntScope, {
              text: countText,
              fontSize: fixed(12.48),
              color: () => color4f(props.palette().muted),
              maxLines: fixed(1),
            }),
        }),
      ),
      buildHorizontalDivider(props.palette),
      Spacer({ height: 14.4 }),
      Show({
        when: () => dayOptions().length > 0 || timelineData()?.loading === true,
        children: (daysScope) =>
          ScrollView(
            daysScope,
            {
              axes: 'horizontal',
              width: props.contentWidth,
              height: fixed(TIMELINE_DAY_STRIP_HEIGHT),
            },
            Show({
              when: () => dayOptions().length > 0,
              fallback: (skelRowScope) =>
                Row(
                  skelRowScope,
                  { gap: 6, align: 'center', height: TIMELINE_DAY_STRIP_HEIGHT, shrink: 0 },
                  For({
                    each: () => DAY_SKELETON_INDICES,
                    key: (idx) => idx,
                    children: (skelScope) =>
                      Skeleton(skelScope, {
                        width: fixed(84),
                        height: fixed(TIMELINE_DAY_STRIP_HEIGHT),
                        radius: fixed(TIMELINE_DAY_STRIP_HEIGHT * 0.5),
                        color: () => color4f(props.palette().soft),
                      }),
                  }),
                ),
              children: (daysRowScope) =>
                Row(
                  daysRowScope,
                  { gap: 6, align: 'center', height: TIMELINE_DAY_STRIP_HEIGHT, shrink: 0 },
                  For({
                    each: dayOptions,
                    key: (opt) => optionId(opt),
                    children: (dayScope, dayOpt) =>
                      DayPillButton(dayScope, {
                        option: dayOpt,
                        palette: props.palette,
                        interactions: props.interactions,
                        reduced: props.reduced,
                        onSelect: () => props.store.selectPgcTarget(dayOpt()),
                      }),
                  }),
                ),
            }),
          ),
      }),
      Show({
        when: refreshFailure,
        children: (refreshScope) =>
          Column(
            refreshScope,
            { width: props.contentWidth, padding: { top: 12 }, shrink: 0 },
            RetryState(refreshScope, {
              failure: refreshFailure,
              onRetry: () => props.store.retry('refresh'),
              busy: props.store.pending,
              width: props.contentWidth,
              palette: props.palette,
              interactions: props.interactions,
              reduced: props.reduced,
              pressInScroll: true,
            }),
          ),
      }),
    );
  }

  function renderTimelineFooter(footerScope: Scope): LimChild {
    return Column(
      footerScope,
      {
        width: props.contentWidth,
        align: 'center',
        shrink: 0,
      },
      Show({
        when: initialFailure,
        children: (retryScope) =>
          RetryState(retryScope, {
            failure: initialFailure,
            onRetry: () => props.store.retry('initial'),
            busy: props.store.pending,
            width: props.contentWidth,
            palette: props.palette,
            interactions: props.interactions,
            reduced: props.reduced,
            pressInScroll: true,
          }),
      }),
      Show({
        when: () => initialFailure() === null && !showSkeleton() && showEmpty(),
        children: (emptyScope) =>
          Column(
            emptyScope,
            { width: props.contentWidth, align: 'center', padding: { top: 24, bottom: 16 } },
            Card(
              emptyScope,
              {
                palette: props.palette,
                width: () => Math.min(props.contentWidth(), NOTICE_CARD_MAX_WIDTH),
                height: fixed(TIMELINE_EMPTY_CARD_HEIGHT),
                radius: fixed(16),
                background: () => props.palette().surface,
                style: fixed({
                  alignItems: t.AlignItems.Center,
                  justifyContent: t.JustifyContent.Center,
                }),
              },
              Column(
                emptyScope,
                { align: 'center', justify: 'center', gap: 12 },
                Icon(emptyScope, {
                  name: fixed('calendar'),
                  size: fixed(30),
                  color: () => color4f(props.palette().muted),
                }),
                Text(emptyScope, {
                  text: () => timelineData()?.emptyText || '当天暂无排期更新',
                  fontSize: fixed(TYPOGRAPHY.caption),
                  color: () => color4f(props.palette().muted),
                  align: fixed('center'),
                }),
              ),
            ),
          ),
      }),
      Show({
        when: appendFailure,
        children: (appendScope) =>
          Column(
            appendScope,
            { width: props.contentWidth, padding: { top: 16, bottom: 12 }, shrink: 0 },
            RetryState(appendScope, {
              failure: appendFailure,
              onRetry: () => props.store.retry('append'),
              busy: props.store.pending,
              width: props.contentWidth,
              palette: props.palette,
              interactions: props.interactions,
              reduced: props.reduced,
              pressInScroll: true,
            }),
          ),
      }),
    );
  }

  return VirtualList(scope, {
    items: rowSlices,
    keyOf: (row) => row.key,
    fixedItemHeight: () => metrics().cardHeight,
    primary: true,
    viewportHeight: props.viewportHeight,
    width: props.width,
    gap: rowGap,
    overscan: 3,
    padding: props.pagePadding,
    initialOffset: untrack(() => props.store.initialScrollY()),
    onController: props.onListController,
    style: fixed({
      position: t.Position.Absolute,
      inset: {
        left: t.LengthPercentageAuto.length(0),
        top: t.LengthPercentageAuto.length(0),
      },
    }),
    header: renderTimelineHeader,
    renderItem: (rowScope, row) =>
      Grid(
        rowScope,
        {
          columns,
          columnGap: 13.6,
          width: props.contentWidth,
          visual: () => ({
            hit: HitMode.PassThroughSelf,
            ...(contentFadeSlot.active() ? { layer: { opacity: contentFadeSlot.handle } } : {}),
          }),
        },
        Show({
          when: () => row().skeleton,
          fallback: () =>
            For({
              each: () => row().items,
              key: (item) => item.mediaKey || item.index,
              children: (cardScope, item) => renderEpisodeCard(cardScope, item),
            }),
          children: () =>
            For({
              each: () => row().skeletonSlots,
              key: (slot) => slot,
              children: (cardScope) => renderEpisodeSkeleton(cardScope),
            }),
        }),
      ),
    footer: renderTimelineFooter,
  });
}
