import {
  For,
  LimNode,
  Show,
  computed,
  createSlot,
  fixed,
  signal,
  untrack,
  watch,
  type Accessor,
  type LimChild,
  type LimSlotRef,
  type Scope,
} from '@lim/signals-runtime';
import {
  ClipScope,
  HitMode,
  SlotKind,
  engine,
  skia,
  taffy,
  type DrawOp,
  type NodeHandle,
  type NodeShape,
  type TaffyStyle,
  type TaffyStyleFull,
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
  Chip,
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
  TextInput,
  VirtualList,
  createTabContentFade,
  type IconName,
  type TabItem,
  type TextInputInstance,
  type VirtualListController,
} from '../../components';
import { normalizeLoadFailure, type LoadFailure } from '../../contracts/loadFailure';
import type {
  HistoryBusinessId,
  HistoryProjection,
  LibraryGateProjection,
  LibraryVideoItemProjection,
  M4PageFrame,
} from '../../contracts/m4';
import type { PageInput } from '../../contracts/sections';
import { observeNodeLayout } from '../../native/layoutMeasure';
import {
  createElasticController,
  createSpringController,
  createTactileScale,
} from '../../native/motion';
import { emitUiIntent, type AnchorBoxTuple } from '../../native/uiIntents';
import {
  DEFAULT_HISTORY_GROUP_LABELS,
  HISTORY_GRID_COLUMN_GAP,
  HISTORY_MOBILE_BREAKPOINT,
  buildHistoryVirtualRows,
  computeHistoryColumns,
  createHistoryStore,
  normalizeHistoryBusiness,
  type HistoryGroupHeaderRow,
  type HistoryStore,
  type HistoryTabId,
  type HistoryVideoRow,
  type HistoryVirtualRow,
} from '../../stores/history';
import { SCALE, SPRING_PRESETS } from '../../theme/motion';
import {
  HIT_TARGET_MIN,
  NARROW_BREAKPOINT,
  RADIUS,
  TYPOGRAPHY,
  color4f,
  edgeMargin,
  resolvePalette,
  type ThemePalette,
} from '../../theme/tokens';

export type HistoryPageAddress = PageInput & {
  readonly viewportHeight: number;
  readonly failed: boolean;
  readonly generation: string;
};

export interface HistoryPageContext {
  readonly address: Accessor<HistoryPageAddress>;
  readonly dark: Accessor<boolean>;
  readonly reduced: Accessor<boolean>;
  readonly interactions: InteractionRegistry;
}

export interface MountedHistoryPage {
  readonly node: LimChild;
  readonly sync: (address: HistoryPageAddress) => void;
}

export interface HistoryViewProps {
  readonly width: Accessor<number>;
  readonly height: Accessor<number>;
  readonly viewportHeight: Accessor<number>;
  readonly frame: Accessor<M4PageFrame>;
  readonly dark: Accessor<boolean>;
  readonly reduced: Accessor<boolean>;
  readonly store: HistoryStore;
  readonly interactions: InteractionRegistry;
  readonly onListController?: ((ctrl: VirtualListController) => void) | undefined;
  readonly onSearchInputController?: ((ctrl: TextInputInstance) => void) | undefined;
}

export const HISTORY_TABS_HEIGHT = 44;
export const HISTORY_LOCAL_STACK_BREAKPOINT = 480;
export const HISTORY_CLOUD_STACK_BREAKPOINT = NARROW_BREAKPOINT;
export const HISTORY_SMALL_MOBILE_BREAKPOINT = 360;
export const HISTORY_DISCLOSURE_SLIDE_Y = -6;
export const HISTORY_GROUP_HEADER_HEIGHT = 34;
export const HISTORY_GROUP_TOP_GAP = 28;
export const HISTORY_DESKTOP_ROW_GAP = 28;
export const HISTORY_MOBILE_ROW_GAP = 18;
export const HISTORY_GATE_DEFAULT_HINT = '登录后同步查看 B 站云端观看历史，支持跨设备断点续播。';
export const HISTORY_GATE_DEFAULT_ACTION = '去登录';
export const HISTORY_ARTICLE_TAG_LABEL = '专栏文章';
export const HISTORY_UNAVAILABLE_BADGE_LABEL = '已失效';
export const HISTORY_LIVE_ONLINE_LIGHT = '#dc3545';
export const HISTORY_LIVE_ONLINE_DARK = '#fb5a7a';

const COVER_ASPECT_RATIO = 9 / 16;
const DESKTOP_COVER_RADIUS = RADIUS.thumb;
const MOBILE_COVER_RADIUS = 8;
const MOBILE_COVER_WIDTH = 120;
const SMALL_MOBILE_COVER_WIDTH = 104;
const CLOUD_MENU_BUTTON_SIZE = HIT_TARGET_MIN;
const DESKTOP_CARD_ACTION_SIZE = 30;
const TOUCH_CARD_ACTION_SIZE = HIT_TARGET_MIN;
const PROGRESS_BAR_HEIGHT = 3;
const PROGRESS_TRACK_COLOR = color4f('#0e0f1294');
const DURATION_BADGE_BG = color4f('#0e0f12c7');
const DURATION_BADGE_FG = color4f('#f2f3f5');
const DURATION_BADGE_RADIUS = 6;
const LIVE_DOT_SIZE = 6;
const GATE_MAX_WIDTH = 448;
const CLOUD_SEARCH_DESKTOP_WIDTH = 256;
const LOCAL_SEARCH_MAX_WIDTH = 288;
const EMPTY_VIRTUAL_ROWS: readonly HistoryVirtualRow[] = Object.freeze([]);
const SKELETON_SIX = [0, 1, 2, 3, 4, 5] as const;
const SKELETON_EIGHT = [0, 1, 2, 3, 4, 5, 6, 7] as const;

export function estimateHistoryVirtualRowHeight(
  row: HistoryVirtualRow,
  contentWidth: number,
  viewportWidth: number,
): number {
  if (row.kind === 'groupHeader') {
    return row.isFirst
      ? HISTORY_GROUP_HEADER_HEIGHT
      : HISTORY_GROUP_HEADER_HEIGHT + HISTORY_GROUP_TOP_GAP;
  }

  if (viewportWidth <= HISTORY_MOBILE_BREAKPOINT) {
    const coverW =
      viewportWidth <= HISTORY_SMALL_MOBILE_BREAKPOINT
        ? SMALL_MOBILE_COVER_WIDTH
        : MOBILE_COVER_WIDTH;
    const coverH = coverW * COVER_ASPECT_RATIO;
    return Math.ceil(Math.max(coverH, 86) + HISTORY_MOBILE_ROW_GAP);
  }

  const cols = computeHistoryColumns(viewportWidth, contentWidth);
  const cardW = Math.max(1, (contentWidth - HISTORY_GRID_COLUMN_GAP * (cols - 1)) / cols);
  const coverH = cardW * COVER_ASPECT_RATIO;
  return Math.ceil(coverH + 95 + HISTORY_DESKTOP_ROW_GAP);
}

function resolveAnchorTuple(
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
      // Fall back to local layout rect below.
    }
    try {
      const rect = eng.layout(handle);
      if (rect.width > 0 || rect.height > 0) {
        return [rect.x, rect.y, rect.width, rect.height];
      }
    } catch {
      // Fall back to pointer position below.
    }
  }
  if (pointer?.viewportPos !== undefined) {
    return [pointer.viewportPos[0], pointer.viewportPos[1], 1, 1];
  }
  return [0, 0, fallbackW, fallbackH];
}

function createDisclosureMotion(
  scope: Scope,
  reduced: Accessor<boolean>,
): {
  readonly opacity: LimSlotRef<SlotKind.Scalar>;
  readonly transform: LimSlotRef<SlotKind.Matrix>;
} {
  const isReducedInitial = untrack(reduced);
  const opacity = createSlot(scope, SlotKind.Scalar, isReducedInitial ? 1.0 : 0.0);
  const transform = createSlot(
    scope,
    SlotKind.Matrix,
    isReducedInitial
      ? skia().Matrix.identity()
      : skia().Matrix.translate(0, HISTORY_DISCLOSURE_SLIDE_Y),
  );

  const opacitySpring = createSpringController(scope, opacity.handle, {
    stiffness: SPRING_PRESETS.standard.stiffness,
    damping: SPRING_PRESETS.standard.damping,
    mass: SPRING_PRESETS.standard.mass,
    initial: isReducedInitial ? 1.0 : 0.0,
  });
  const translateCtrl = createElasticController(scope, transform.handle, {
    pivotX: 0,
    pivotY: 0,
    stiffnessX: SPRING_PRESETS.standard.stiffness,
    dampingX: SPRING_PRESETS.standard.damping,
    stiffnessY: SPRING_PRESETS.standard.stiffness,
    dampingY: SPRING_PRESETS.standard.damping,
    stiffnessPos: SPRING_PRESETS.standard.stiffness,
    dampingPos: SPRING_PRESETS.standard.damping,
    mass: SPRING_PRESETS.standard.mass,
  });

  if (isReducedInitial) {
    opacitySpring.snap(1.0);
    translateCtrl.snap(1, 1, 0, 0);
  } else {
    opacitySpring.setTarget(1.0);
    translateCtrl.snap(1, 1, 0, HISTORY_DISCLOSURE_SLIDE_Y);
    translateCtrl.setTarget(1, 1, 0, 0);
  }

  watch(scope, reduced, (nowReduced) => {
    if (nowReduced) {
      opacitySpring.snap(1.0);
      translateCtrl.snap(1, 1, 0, 0);
    }
  });

  return { opacity, transform };
}

function resolveItemProgress(item: LibraryVideoItemProjection): number | null {
  if (item.unavailable || item.isArticle || item.isLive) {
    return null;
  }
  if (item.watched) {
    return 1.0;
  }
  if (item.progress === null || !Number.isFinite(item.progress) || item.progress <= 0) {
    return null;
  }
  const normalized = item.progress > 1 ? item.progress / 100 : item.progress;
  return Math.max(0, Math.min(1, normalized));
}

function resolveLiveDotColor(online: boolean, palette: ThemePalette): string {
  if (!online) return palette.strong;
  return palette.dark ? HISTORY_LIVE_ONLINE_DARK : HISTORY_LIVE_ONLINE_LIGHT;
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

interface OutlinedCapsuleButtonProps {
  readonly label: Accessor<string>;
  readonly disabled: Accessor<boolean>;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly reduced: Accessor<boolean>;
  readonly onClick: () => void;
}

function OutlinedCapsuleButton(scope: Scope, props: OutlinedCapsuleButtonProps): LimChild {
  const t = taffy();
  const measured = signal<{ readonly width: number; readonly height: number } | null>(null);
  const pillHeight = 32;

  const interactive = useInteractive(scope, props.interactions, {
    onClick: () => {
      if (!props.disabled()) {
        props.onClick();
      }
    },
    trackPress: true,
    trackHover: true,
    pressInScroll: true,
    a11y: () => ({
      role: A11yRole.Button,
      label: props.label(),
      disabled: props.disabled(),
    }),
  });

  let unobserve: (() => void) | undefined;

  const visual = (): VisualSpec => {
    const p = props.palette();
    const disabled = props.disabled();
    const hovered = !disabled && !props.reduced() && interactive.hovered();
    const pressed = !disabled && interactive.pressed();
    const box = measured();
    const hasBounds = box !== null && box.width > 0 && box.height > 0;
    const radius = hasBounds ? Math.min(box.width, box.height) * 0.5 : pillHeight * 0.5;
    const shape: NodeShape = hasBounds
      ? {
          kind: 'RRect',
          rect: { x: 0, y: 0, width: box.width, height: box.height },
          radius,
        }
      : { kind: 'SelfBox' };

    const underlay: DrawOp[] = [];
    if (hovered) {
      underlay.push({
        op: 'shape',
        paint: { color: color4f(p.soft), antiAlias: true },
      });
    }
    underlay.push({
      op: 'shape',
      geometry:
        hasBounds && box.width > 1 && box.height > 1
          ? {
              kind: 'RRect',
              rect: { x: 0.5, y: 0.5, width: box.width - 1, height: box.height - 1 },
              radius: Math.max(0, radius - 0.5),
            }
          : shape,
      paint: {
        style: 'Stroke',
        strokeWidth: 1,
        color: color4f(p.strong),
        antiAlias: true,
      },
    });

    const spec: VisualSpec = {
      shape,
      hit: HitMode.Auto,
      underlay,
    };
    if (disabled) {
      spec.layer = { opacity: 0.45 };
    } else if (pressed) {
      spec.layer = { opacity: 0.78 };
    }
    return spec;
  };

  return LimNode(
    {
      style: fixed<TaffyStyle>({
        display: t.Display.Flex,
        flexDirection: t.FlexDirection.Row,
        alignItems: t.AlignItems.Center,
        justifyContent: t.JustifyContent.Center,
        flexShrink: 0,
        size: { height: t.Dimension.length(pillHeight) },
        padding: {
          left: t.LengthPercentage.length(14),
          right: t.LengthPercentage.length(14),
        },
      }),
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
    Text(scope, {
      text: props.label,
      fontSize: fixed(TYPOGRAPHY.micro),
      fontWeight: fixed(500),
      color: () => color4f(props.palette().ink),
      maxLines: fixed(1),
    }),
  );
}

interface CircularIconActionProps {
  readonly icon: Accessor<IconName>;
  readonly iconSize: number;
  readonly size: Accessor<number>;
  readonly label: Accessor<string>;
  readonly disabled?: Accessor<boolean> | undefined;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly reduced: Accessor<boolean>;
  readonly pressInScroll?: boolean | undefined;
  readonly onClick: (anchor: AnchorBoxTuple) => void;
}

function CircularIconAction(scope: Scope, props: CircularIconActionProps): LimChild {
  const t = taffy();
  const isDisabled = (): boolean => props.disabled?.() ?? false;

  const interactive = useInteractive(scope, props.interactions, {
    onClick: (handle, pointer) => {
      if (isDisabled()) return;
      const side = props.size();
      props.onClick(resolveAnchorTuple(handle, pointer, side, side));
    },
    trackPress: true,
    trackHover: true,
    pressInScroll: props.pressInScroll,
    a11y: () => ({
      role: A11yRole.Button,
      label: props.label(),
      disabled: isDisabled(),
    }),
  });

  const fgColor = computed(() => {
    const p = props.palette();
    if (!isDisabled() && interactive.hovered()) {
      return color4f(p.ink);
    }
    return color4f(p.muted);
  });

  return LimNode(
    {
      style: computed<TaffyStyle>(() => {
        const s = props.size();
        return {
          display: t.Display.Flex,
          alignItems: t.AlignItems.Center,
          justifyContent: t.JustifyContent.Center,
          flexShrink: 0,
          size: {
            width: t.Dimension.length(s),
            height: t.Dimension.length(s),
          },
        };
      }),
      visual: (): VisualSpec => {
        const s = props.size();
        const disabled = isDisabled();
        const hovered = !disabled && !props.reduced() && interactive.hovered();
        const pressed = !disabled && interactive.pressed();
        const spec: VisualSpec = {
          shape: {
            kind: 'RRect',
            rect: { x: 0, y: 0, width: s, height: s },
            radius: s * 0.5,
          },
          hit: HitMode.Auto,
          ...(hovered
            ? {
                underlay: [
                  {
                    op: 'shape',
                    paint: { color: color4f(props.palette().soft), antiAlias: true },
                  },
                ],
              }
            : {}),
        };
        if (disabled) {
          spec.layer = { opacity: 0.42 };
        } else if (pressed) {
          spec.layer = { opacity: 0.72 };
        }
        return spec;
      },
      attach: interactive.attach,
    },
    Icon(scope, {
      name: props.icon,
      size: fixed(props.iconSize),
      color: fgColor,
    }),
  );
}

interface DurationBadgeProps {
  readonly text: Accessor<string>;
  readonly bottomInset: Accessor<number>;
}

function DurationCoverBadge(scope: Scope, props: DurationBadgeProps): LimChild {
  const t = taffy();
  const measured = signal<{ readonly width: number; readonly height: number } | null>(null);
  let mountedHandle: NodeHandle | null = null;
  let unobserve: (() => void) | undefined;

  const measureNode = (handle: NodeHandle): void => {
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
  };

  watch(scope, props.text, () => {
    if (mountedHandle !== null) {
      measureNode(mountedHandle);
    }
  });

  return LimNode(
    {
      style: computed<TaffyStyleFull>(() => {
        const st = t.Style.default();
        st.display = t.Display.Flex;
        st.position = t.Position.Absolute;
        st.flexDirection = t.FlexDirection.Row;
        st.alignItems = t.AlignItems.Center;
        st.flexShrink = 0;
        st.inset.right = t.LengthPercentageAuto.length(6);
        st.inset.bottom = t.LengthPercentageAuto.length(props.bottomInset());
        st.padding.left = t.LengthPercentage.length(6);
        st.padding.right = t.LengthPercentage.length(6);
        st.padding.top = t.LengthPercentage.length(2);
        st.padding.bottom = t.LengthPercentage.length(2);
        return st;
      }),
      visual: computed<VisualSpec>(() => {
        const box = measured();
        const shape: NodeShape =
          box !== null && box.width > 0 && box.height > 0
            ? {
                kind: 'RRect',
                rect: { x: 0, y: 0, width: box.width, height: box.height },
                radius: DURATION_BADGE_RADIUS,
              }
            : { kind: 'SelfBox' };
        return {
          shape,
          hit: HitMode.IgnoreSubtree,
          underlay: [
            {
              op: 'shape',
              paint: { color: DURATION_BADGE_BG, antiAlias: true },
            },
          ],
        };
      }),
      onMountNode: (handle) => {
        mountedHandle = handle;
        measureNode(handle);
      },
      onUnmountNode: () => {
        unobserve?.();
        unobserve = undefined;
        mountedHandle = null;
        measured(null);
      },
    },
    Text(scope, {
      text: props.text,
      fontSize: fixed(11),
      fontWeight: fixed(550),
      lineHeight: fixed(11 * 1.35),
      color: fixed(DURATION_BADGE_FG),
      maxLines: fixed(1),
    }),
  );
}

export function HistoryView(scope: Scope, props: HistoryViewProps): LimChild {
  const t = taffy();
  const palette = computed(() => resolvePalette(props.dark()));
  const isMobile = computed(() => props.width() <= HISTORY_MOBILE_BREAKPOINT);
  const isTouch = computed(() => isMobile() || props.store.coarse());

  const layoutMetrics = computed(() => {
    const f = props.frame();
    const w = props.width();
    const maxW = props.store.maxContentWidth();
    const contentWidth = Math.max(1, Math.min(maxW, f.width));
    const leftPad = Math.max(0, f.x + (f.width - contentWidth) * 0.5);
    const rightPad = Math.max(0, w - leftPad - contentWidth);
    const bottomPad = f.bottom + 20;
    const bodyViewportHeight = Math.max(1, props.viewportHeight() - f.y - HISTORY_TABS_HEIGHT - 1);
    return {
      frameY: f.y,
      contentWidth,
      leftPad,
      rightPad,
      bottomPad,
      bodyViewportHeight,
    };
  });

  const contentWidth = computed(() => layoutMetrics().contentWidth);
  const leftPad = computed(() => layoutMetrics().leftPad);
  const rightPad = computed(() => layoutMetrics().rightPad);
  const bottomPad = computed(() => layoutMetrics().bottomPad);
  const bodyViewportHeight = computed(() => layoutMetrics().bodyViewportHeight);

  const columns = computed(() => computeHistoryColumns(props.width(), contentWidth()));
  const desktopCardWidth = computed(() => {
    const cols = columns();
    return Math.max(1, (contentWidth() - HISTORY_GRID_COLUMN_GAP * (cols - 1)) / cols);
  });

  const draftQuery = signal<string>(untrack(props.store.query));
  let clearedByOnChange = false;

  watch(scope, props.store.query, (nextQuery) => {
    clearedByOnChange = false;
    if (nextQuery !== untrack(draftQuery)) {
      draftQuery(nextQuery);
    }
  });

  const handleLocalSearchChange = (next: string): void => {
    draftQuery(next);
    if (next.length > 0) {
      clearedByOnChange = false;
      props.store.setQuery(next);
    } else {
      clearedByOnChange = true;
      props.store.clearSearch();
    }
  };

  const handleLocalSearchSubmit = (value: string): void => {
    draftQuery(value);
    const trimmed = value.trim();
    if (trimmed.length > 0) {
      clearedByOnChange = false;
      props.store.setQuery(trimmed);
    } else {
      clearedByOnChange = true;
      props.store.clearSearch();
    }
  };

  const handleCloudSearchChange = (next: string): void => {
    draftQuery(next);
    if (next.length > 0) {
      clearedByOnChange = false;
    } else if (untrack(props.store.searching) || untrack(props.store.query).length > 0) {
      clearedByOnChange = true;
      props.store.clearSearch();
    }
  };

  const handleCloudSearchSubmit = (value: string): void => {
    draftQuery(value);
    const trimmed = value.trim();
    if (trimmed.length > 0) {
      clearedByOnChange = false;
      props.store.setQuery(trimmed);
    } else {
      clearedByOnChange = true;
      props.store.clearSearch();
    }
  };

  const handleSearchClear = (): void => {
    draftQuery('');
    if (clearedByOnChange) {
      clearedByOnChange = false;
      return;
    }
    props.store.clearSearch();
  };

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

  const virtualRows = computed<readonly HistoryVirtualRow[]>(() => {
    if (initialFailure() !== null || props.store.mode() !== 'items') {
      return EMPTY_VIRTUAL_ROWS;
    }
    return buildHistoryVirtualRows(
      props.store.items(),
      props.store.groupLabels(),
      props.store.searching(),
      columns(),
    );
  });

  let listController: VirtualListController | null = null;
  watch(scope, props.store.activeTab, () => {
    listController?.scrollToOffset(0, false);
  });

  const topTabItems = computed<readonly TabItem<HistoryTabId>[]>(() =>
    props.store.topTabs().map((tab) => ({
      id: tab.id,
      label: tab.label,
    })),
  );

  const tabContentFade = createTabContentFade(scope, props.store.activeTab, props.reduced);

  // -------------------------------------------------------------------------
  // Local Toolbar
  // -------------------------------------------------------------------------
  const buildLocalSearchInput = (
    inputScope: Scope,
    widthProp: number | '100%' | Accessor<number>,
    heightProp: Accessor<number>,
  ): LimChild =>
    TextInput(inputScope, {
      value: draftQuery,
      onChange: handleLocalSearchChange,
      onSubmit: handleLocalSearchSubmit,
      onClear: handleSearchClear,
      imeAction: 'search',
      placeholder: props.store.placeholder,
      leadingIcon: fixed('search'),
      clearable: fixed(true),
      fontSize: fixed(TYPOGRAPHY.caption),
      width: widthProp,
      height: heightProp,
      radius: 21,
      variant: 'filled',
      palette,
      interactions: props.interactions,
      reduced: props.reduced,
      a11yLabel: props.store.placeholder,
      onController: props.onSearchInputController,
    });

  const buildClearLocalButton = (btnScope: Scope, controlHeight: Accessor<number>): LimChild =>
    Button(btnScope, {
      variant: 'ghost',
      icon: fixed('trash'),
      label: fixed('清空历史'),
      fontSize: fixed(TYPOGRAPHY.caption),
      fontWeight: fixed(500),
      iconSize: fixed(15),
      minHitHeight: untrack(controlHeight),
      color: () => palette().muted,
      disabled: () => !props.store.canClearLocal() || props.store.pending(),
      palette,
      interactions: props.interactions,
      reduced: props.reduced,
      pressInScroll: true,
      onClick: () => props.store.clearLocalHistory(),
      style: computed<TaffyStyle>(() => ({
        minSize: { height: t.Dimension.length(controlHeight()) },
        padding: {
          left: t.LengthPercentage.length(10),
          right: t.LengthPercentage.length(10),
        },
        gap: { width: t.LengthPercentage.length(6) },
      })),
    });

  const buildLocalToolbar = (_toolbarScope: Scope): LimChild => {
    const stacked = computed(
      () => props.width() <= HISTORY_LOCAL_STACK_BREAKPOINT && props.store.showSearch(),
    );
    const controlHeight = computed(() => (isTouch() ? HIT_TARGET_MIN : 36));
    const fieldHeight = computed(() => (isMobile() ? 42 : 38));
    const inlineFieldWidth = computed(() => {
      const avail = contentWidth() - 180;
      return Math.max(120, Math.min(LOCAL_SEARCH_MAX_WIDTH, avail));
    });

    return Show({
      when: stacked,
      fallback: (inlineScope) =>
        Row(
          inlineScope,
          {
            width: '100%',
            align: 'center',
            gap: () => (isMobile() ? 8 : 10),
            padding: { bottom: 20 },
            shrink: 0,
            visual: fixed({ hit: HitMode.PassThroughSelf }),
          },
          Text(inlineScope, {
            text: props.store.countText,
            fontSize: fixed(TYPOGRAPHY.caption),
            fontWeight: fixed(400),
            color: () => color4f(palette().muted),
            maxLines: fixed(1),
          }),
          Spacer({ grow: 1 }),
          Show({
            when: props.store.showSearch,
            children: (searchScope) =>
              buildLocalSearchInput(searchScope, inlineFieldWidth, fieldHeight),
          }),
          buildClearLocalButton(inlineScope, controlHeight),
        ),
      children: (stackScope) =>
        Column(
          stackScope,
          {
            width: '100%',
            gap: 10,
            padding: { bottom: 20 },
            shrink: 0,
            visual: fixed({ hit: HitMode.PassThroughSelf }),
          },
          Row(
            stackScope,
            {
              width: '100%',
              align: 'center',
              gap: 8,
              visual: fixed({ hit: HitMode.PassThroughSelf }),
            },
            Text(stackScope, {
              text: props.store.countText,
              fontSize: fixed(TYPOGRAPHY.caption),
              fontWeight: fixed(400),
              color: () => color4f(palette().muted),
              maxLines: fixed(1),
            }),
            Spacer({ grow: 1 }),
            buildClearLocalButton(stackScope, controlHeight),
          ),
          buildLocalSearchInput(stackScope, '100%', fieldHeight),
        ),
    });
  };

  // -------------------------------------------------------------------------
  // Cloud Toolbar (Business Chips + Search + Cloud Menu + Paused Banner + Search Banner)
  // -------------------------------------------------------------------------
  const buildCloudSearchInput = (
    inputScope: Scope,
    widthProp: number | '100%',
    heightProp: Accessor<number>,
  ): LimChild =>
    TextInput(inputScope, {
      value: draftQuery,
      onChange: handleCloudSearchChange,
      onSubmit: handleCloudSearchSubmit,
      onClear: handleSearchClear,
      imeAction: 'search',
      placeholder: props.store.placeholder,
      leadingIcon: fixed('search'),
      clearable: fixed(true),
      fontSize: fixed(TYPOGRAPHY.caption),
      width: widthProp,
      height: heightProp,
      radius: 10,
      variant: 'filled',
      palette,
      interactions: props.interactions,
      reduced: props.reduced,
      a11yLabel: props.store.placeholder,
      onController: props.onSearchInputController,
    });

  const buildBusinessChips = (chipsScope: Scope): LimChild =>
    Row(
      chipsScope,
      {
        align: 'center',
        gap: 8,
        wrap: true,
        shrink: 1,
        visual: fixed({ hit: HitMode.PassThroughSelf }),
      },
      For({
        each: props.store.businessFilters,
        key: (entry) => entry.id,
        children: (chipScope, entry) =>
          Chip(chipScope, {
            label: () => entry().label,
            selected: () => entry().active,
            onClick: () => props.store.selectBusiness(entry().id),
            palette,
            interactions: props.interactions,
            reduced: props.reduced,
            pressInScroll: true,
            minHitHeight: HIT_TARGET_MIN,
          }),
      }),
    );

  const buildCloudMenuButton = (btnScope: Scope): LimChild =>
    CircularIconAction(btnScope, {
      icon: () => 'more',
      iconSize: 18,
      size: () => CLOUD_MENU_BUTTON_SIZE,
      label: () => '云端历史选项',
      disabled: () => !props.store.hasCloudMenu(),
      palette,
      interactions: props.interactions,
      reduced: props.reduced,
      pressInScroll: true,
      onClick: (anchor) => props.store.openCloudMenu(anchor),
    });

  const buildPausedBanner = (bannerScope: Scope): LimChild => {
    const disclosure = createDisclosureMotion(bannerScope, props.reduced);

    return LimNode(
      {
        style: fixed<TaffyStyle>({
          display: t.Display.Flex,
          flexDirection: t.FlexDirection.Column,
          flexShrink: 0,
          size: { width: t.Dimension.percent(1) },
        }),
        visual: fixed({
          hit: HitMode.PassThroughSelf,
          transform: disclosure.transform.handle,
          layer: { opacity: disclosure.opacity.handle },
        }),
      },
      Card(
        bannerScope,
        {
          palette,
          radius: fixed(RADIUS.thumb),
          outlined: fixed(true),
          padding: { top: 11, right: 16, bottom: 11, left: 16 },
          style: fixed({
            flexShrink: 0,
            size: { width: t.Dimension.percent(1) },
          }),
        },
        Row(
          bannerScope,
          {
            width: '100%',
            align: 'center',
            justify: 'between',
            gap: 12,
            wrap: true,
            visual: fixed({ hit: HitMode.PassThroughSelf }),
          },
          Row(
            bannerScope,
            {
              align: 'center',
              gap: 8,
              grow: 1,
              shrink: 1,
              minWidth: 160,
              visual: fixed({ hit: HitMode.PassThroughSelf }),
            },
            Icon(bannerScope, {
              name: fixed('pause'),
              size: fixed(16),
              color: () => color4f(palette().muted),
            }),
            Text(bannerScope, {
              text: props.store.pausedLabel,
              fontSize: fixed(TYPOGRAPHY.caption),
              fontWeight: fixed(400),
              color: () => color4f(palette().ink),
              maxLines: fixed(2),
              style: fixed({
                flexGrow: 1,
                flexShrink: 1,
                minSize: { width: t.Dimension.length(0) },
              }),
            }),
          ),
          OutlinedCapsuleButton(bannerScope, {
            label: props.store.resumeLabel,
            disabled: props.store.pending,
            palette,
            interactions: props.interactions,
            reduced: props.reduced,
            onClick: () => props.store.resumeCloudHistory(),
          }),
        ),
      ),
    );
  };

  const buildSearchBanner = (bannerScope: Scope): LimChild => {
    const disclosure = createDisclosureMotion(bannerScope, props.reduced);
    const bannerLabel = computed(() => {
      const text = props.store.searchBannerText();
      if (text.length > 0) return text;
      const q = props.store.query();
      return q.length > 0 ? `关键词“${q}”的云端历史结果` : '云端历史搜索结果';
    });

    return LimNode(
      {
        style: fixed<TaffyStyle>({
          display: t.Display.Flex,
          flexDirection: t.FlexDirection.Row,
          alignItems: t.AlignItems.Center,
          justifyContent: t.JustifyContent.SpaceBetween,
          gap: { width: t.LengthPercentage.length(12) },
          flexShrink: 0,
          size: { width: t.Dimension.percent(1) },
          minSize: { height: t.Dimension.length(32) },
        }),
        visual: fixed({
          hit: HitMode.PassThroughSelf,
          transform: disclosure.transform.handle,
          layer: { opacity: disclosure.opacity.handle },
        }),
      },
      Text(bannerScope, {
        text: bannerLabel,
        fontSize: fixed(TYPOGRAPHY.caption),
        fontWeight: fixed(400),
        color: () => color4f(palette().muted),
        maxLines: fixed(1),
        ellipsis: fixed(true),
        style: fixed({
          flexGrow: 1,
          flexShrink: 1,
          minSize: { width: t.Dimension.length(0) },
        }),
      }),
      Button(bannerScope, {
        variant: 'ghost',
        label: fixed('清除搜索'),
        fontSize: fixed(TYPOGRAPHY.micro),
        fontWeight: fixed(500),
        minHitHeight: 32,
        color: () => palette().ink,
        palette,
        interactions: props.interactions,
        reduced: props.reduced,
        pressInScroll: true,
        onClick: () => props.store.clearSearch(),
        style: fixed({
          padding: {
            left: t.LengthPercentage.length(8),
            right: t.LengthPercentage.length(4),
          },
        }),
      }),
    );
  };

  const buildCloudToolbar = (toolbarScope: Scope): LimChild => {
    const stacked = computed(() => props.width() <= HISTORY_CLOUD_STACK_BREAKPOINT);
    const searchHeight = computed(() => (stacked() ? 40 : 36));
    const sectionGap = computed(() => (isMobile() ? 16 : 20));

    return Column(
      toolbarScope,
      {
        width: '100%',
        gap: sectionGap,
        padding: computed(() => ({ bottom: sectionGap() })),
        shrink: 0,
        visual: fixed({ hit: HitMode.PassThroughSelf }),
      },
      Show({
        when: stacked,
        fallback: (wideScope) =>
          Row(
            wideScope,
            {
              width: '100%',
              align: 'center',
              gap: 12,
              visual: fixed({ hit: HitMode.PassThroughSelf }),
            },
            buildBusinessChips(wideScope),
            Spacer({ grow: 1 }),
            buildCloudSearchInput(wideScope, CLOUD_SEARCH_DESKTOP_WIDTH, searchHeight),
            buildCloudMenuButton(wideScope),
          ),
        children: (narrowScope) =>
          Column(
            narrowScope,
            {
              width: '100%',
              gap: 10,
              visual: fixed({ hit: HitMode.PassThroughSelf }),
            },
            Row(
              narrowScope,
              {
                width: '100%',
                align: 'center',
                gap: 8,
                visual: fixed({ hit: HitMode.PassThroughSelf }),
              },
              buildBusinessChips(narrowScope),
              Spacer({ grow: 1 }),
              buildCloudMenuButton(narrowScope),
            ),
            buildCloudSearchInput(narrowScope, '100%', searchHeight),
          ),
      }),
      Show({
        when: props.store.paused,
        children: buildPausedBanner,
      }),
      Show({
        when: props.store.searching,
        children: buildSearchBanner,
      }),
    );
  };

  // -------------------------------------------------------------------------
  // Shared Cover + Caption Builders for History Cards
  // -------------------------------------------------------------------------
  const buildCardCover = (
    cardScope: Scope,
    item: Accessor<LibraryVideoItemProjection>,
    coverWidth: Accessor<number>,
    coverHeight: Accessor<number>,
    radius: number,
    pressed: Accessor<boolean>,
    hovered: Accessor<boolean>,
  ): LimChild => {
    const tactileScale = createTactileScale(cardScope, {
      width: coverWidth,
      height: coverHeight,
      pressed: () => !props.reduced() && !item().unavailable && pressed(),
      hovered: () => !props.reduced() && !isTouch() && !item().unavailable && hovered(),
      reduced: props.reduced,
      pressScale: SCALE.press,
      hoverScale: SCALE.hover,
    });

    const progressRatio = computed(() => resolveItemProgress(item()));
    const durationText = computed(() => {
      const cur = item();
      if (cur.unavailable || cur.isArticle || cur.isLive) return '';
      return cur.durationText.trim();
    });
    const badgeBottomInset = computed(() => (progressRatio() !== null ? 9 : 6));

    return LimNode(
      {
        style: computed<TaffyStyle>(() => ({
          display: t.Display.Flex,
          position: t.Position.Relative,
          alignItems: t.AlignItems.Center,
          justifyContent: t.JustifyContent.Center,
          flexShrink: 0,
          size: {
            width: t.Dimension.length(coverWidth()),
            height: t.Dimension.length(coverHeight()),
          },
        })),
        visual: computed<VisualSpec>(() => {
          const w = coverWidth();
          const h = coverHeight();
          const r = Math.min(radius, w * 0.5, h * 0.5);
          const p = palette();
          const borderColor = p.dark ? color4f('#ffffff', 20 / 255) : color4f('#0f172a', 20 / 255);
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
            hit: HitMode.PassThroughSelf,
            transform: tactileScale.handle,
            underlay: [
              {
                op: 'shape',
                paint: { color: color4f(p.soft), antiAlias: true },
              },
            ],
            ...(overlay.length > 0 ? { overlay } : {}),
          };
        }),
      },
      Show({
        when: () => item().unavailable,
        fallback: (validScope) =>
          LimNode(
            {
              style: computed<TaffyStyle>(() => ({
                display: t.Display.Flex,
                position: t.Position.Relative,
                size: {
                  width: t.Dimension.length(coverWidth()),
                  height: t.Dimension.length(coverHeight()),
                },
              })),
              visual: fixed({ hit: HitMode.IgnoreSubtree }),
            },
            Image(validScope, {
              assetKey: () => item().coverAsset,
              role: fixed('cover'),
              width: coverWidth,
              height: coverHeight,
              radius: fixed(radius),
              fit: fixed('cover'),
              backdrop: () => color4f(palette().soft),
              mediaKey: () => item().mediaKey,
              mediaTitle: () => item().title,
            }),
            Show({
              when: progressRatio,
              children: (_progressScope, ratio) =>
                LimNode({
                  style: computed<TaffyStyle>(() => ({
                    position: t.Position.Absolute,
                    inset: {
                      left: t.LengthPercentageAuto.length(0),
                      right: t.LengthPercentageAuto.length(0),
                      bottom: t.LengthPercentageAuto.length(0),
                    },
                    size: {
                      width: t.Dimension.length(coverWidth()),
                      height: t.Dimension.length(PROGRESS_BAR_HEIGHT),
                    },
                  })),
                  visual: (): VisualSpec => {
                    const w = coverWidth();
                    const fillW = w * Math.max(0, Math.min(1, ratio()));
                    const content: DrawOp[] = [];
                    if (w > 0) {
                      content.push({
                        op: 'shape',
                        geometry: {
                          kind: 'Rect',
                          rect: { x: 0, y: 0, width: w, height: PROGRESS_BAR_HEIGHT },
                        },
                        paint: { color: PROGRESS_TRACK_COLOR, antiAlias: true },
                      });
                      if (fillW > 0) {
                        content.push({
                          op: 'shape',
                          geometry: {
                            kind: 'Rect',
                            rect: { x: 0, y: 0, width: fillW, height: PROGRESS_BAR_HEIGHT },
                          },
                          paint: { color: color4f(palette().accent), antiAlias: true },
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
                const text = durationText();
                return text.length > 0 ? text : null;
              },
              children: (badgeScope, text) =>
                DurationCoverBadge(badgeScope, {
                  text,
                  bottomInset: badgeBottomInset,
                }),
            }),
          ),
        children: (invalidScope) =>
          LimNode(
            {
              style: fixed<TaffyStyle>({
                display: t.Display.Flex,
                alignItems: t.AlignItems.Center,
                justifyContent: t.JustifyContent.Center,
                size: {
                  width: t.Dimension.length(58),
                  height: t.Dimension.length(26),
                },
              }),
              visual: () => {
                const p = palette();
                return {
                  shape: {
                    kind: 'RRect',
                    rect: { x: 0, y: 0, width: 58, height: 26 },
                    radius: 13,
                  },
                  hit: HitMode.IgnoreSubtree,
                  underlay: [
                    { op: 'shape', paint: { color: color4f(p.surface), antiAlias: true } },
                    {
                      op: 'shape',
                      geometry: {
                        kind: 'RRect',
                        rect: { x: 0.5, y: 0.5, width: 57, height: 25 },
                        radius: 12.5,
                      },
                      paint: {
                        style: 'Stroke',
                        strokeWidth: 1,
                        color: color4f(p.strong),
                        antiAlias: true,
                      },
                    },
                  ],
                };
              },
            },
            Text(invalidScope, {
              text: fixed(HISTORY_UNAVAILABLE_BADGE_LABEL),
              fontSize: fixed(TYPOGRAPHY.micro),
              fontWeight: fixed(400),
              color: () => color4f(palette().secondary),
              maxLines: fixed(1),
            }),
          ),
      }),
    );
  };

  const buildAuthorLiveRow = (
    rowScope: Scope,
    item: Accessor<LibraryVideoItemProjection>,
    fontSize: number,
  ): LimChild => {
    const showRow = computed(() => {
      const cur = item();
      return cur.isLive || cur.author.length > 0;
    });

    return Show({
      when: showRow,
      children: (metaScope) => {
        const canClickAuthor = computed(() => {
          const cur = item();
          return (
            !cur.unavailable &&
            cur.canOpenAuthor &&
            cur.authorId.trim().length > 0 &&
            cur.author.length > 0
          );
        });

        const authorInteractive = useInteractive(metaScope, props.interactions, {
          onClick: () => {
            const cur = item();
            if (cur.canOpenAuthor && cur.authorId.trim().length > 0 && !cur.unavailable) {
              props.store.openAuthor(cur.authorId);
            }
          },
          trackHover: true,
          trackPress: false,
          pressInScroll: true,
          a11y: () => ({
            role: A11yRole.Button,
            label: item().author,
          }),
        });

        return Row(
          metaScope,
          {
            width: '100%',
            align: 'center',
            gap: 5,
            shrink: 0,
            visual: fixed({ hit: HitMode.PassThroughSelf }),
          },
          Show({
            when: () => item().isLive,
            children: (liveScope) =>
              Row(
                liveScope,
                {
                  align: 'center',
                  gap: 5,
                  shrink: 0,
                  visual: fixed({ hit: HitMode.IgnoreSubtree }),
                },
                LimNode({
                  style: fixed<TaffyStyle>({
                    flexShrink: 0,
                    size: {
                      width: t.Dimension.length(LIVE_DOT_SIZE),
                      height: t.Dimension.length(LIVE_DOT_SIZE),
                    },
                  }),
                  visual: () => ({
                    shape: {
                      kind: 'RRect',
                      rect: { x: 0, y: 0, width: LIVE_DOT_SIZE, height: LIVE_DOT_SIZE },
                      radius: LIVE_DOT_SIZE * 0.5,
                    },
                    hit: HitMode.IgnoreSubtree,
                    content: [
                      {
                        op: 'shape',
                        paint: {
                          color: color4f(resolveLiveDotColor(item().liveOnline, palette())),
                          antiAlias: true,
                        },
                      },
                    ],
                  }),
                }),
                Text(liveScope, {
                  text: () => (item().liveOnline ? '直播中' : '未开播'),
                  fontSize: fixed(fontSize),
                  fontWeight: fixed(400),
                  color: () => color4f(item().liveOnline ? palette().ink : palette().muted),
                  maxLines: fixed(1),
                }),
                Show({
                  when: () => item().author.length > 0,
                  children: (sepScope) =>
                    Text(sepScope, {
                      text: fixed('·'),
                      fontSize: fixed(fontSize),
                      fontWeight: fixed(400),
                      color: () => color4f(palette().tertiary),
                      maxLines: fixed(1),
                    }),
                }),
              ),
          }),
          Show({
            when: () => item().author.length > 0,
            children: (_authorScope) =>
              Show({
                when: canClickAuthor,
                fallback: (plainScope) =>
                  Text(plainScope, {
                    text: () => item().author,
                    fontSize: fixed(fontSize),
                    fontWeight: fixed(400),
                    color: () => color4f(palette().muted),
                    maxLines: fixed(1),
                    ellipsis: fixed(true),
                    style: fixed({
                      flexGrow: 1,
                      flexShrink: 1,
                      minSize: { width: t.Dimension.length(0) },
                    }),
                  }),
                children: (linkScope) =>
                  LimNode(
                    {
                      style: fixed<TaffyStyle>({
                        display: t.Display.Flex,
                        flexShrink: 1,
                        minSize: { width: t.Dimension.length(0) },
                      }),
                      visual: fixed({ hit: HitMode.Auto }),
                      attach: authorInteractive.attach,
                    },
                    Text(linkScope, {
                      text: () => item().author,
                      fontSize: fixed(fontSize),
                      fontWeight: fixed(400),
                      color: () =>
                        color4f(
                          !isTouch() && authorInteractive.hovered()
                            ? palette().ink
                            : palette().muted,
                        ),
                      maxLines: fixed(1),
                      ellipsis: fixed(true),
                      style: fixed({
                        flexShrink: 1,
                        minSize: { width: t.Dimension.length(0) },
                      }),
                    }),
                  ),
              }),
          }),
        );
      },
    });
  };

  const buildProgressTimeRow = (
    rowScope: Scope,
    item: Accessor<LibraryVideoItemProjection>,
  ): LimChild => {
    const statusLabel = computed(() => {
      const cur = item();
      if (cur.isArticle || cur.isLive) return '';
      return cur.statusText.trim();
    });
    const showRow = computed(() => {
      const cur = item();
      return cur.isArticle || statusLabel().length > 0 || cur.timeText.trim().length > 0;
    });

    return Show({
      when: showRow,
      children: (metaScope) =>
        Row(
          metaScope,
          {
            width: '100%',
            align: 'center',
            gap: 5,
            shrink: 0,
            visual: fixed({ hit: HitMode.IgnoreSubtree }),
          },
          Show({
            when: () => item().isArticle,
            children: (tagScope) =>
              Badge(tagScope, {
                text: fixed(HISTORY_ARTICLE_TAG_LABEL),
                tone: fixed('neutral'),
                palette,
              }),
          }),
          Show({
            when: () => {
              const s = statusLabel();
              return s.length > 0 ? s : null;
            },
            children: (statusScope, statusText) =>
              Text(statusScope, {
                text: statusText,
                fontSize: fixed(TYPOGRAPHY.micro),
                fontWeight: fixed(400),
                color: () => color4f(palette().muted),
                maxLines: fixed(1),
              }),
          }),
          Show({
            when: () => {
              const cur = item();
              const hasLeft = cur.isArticle || statusLabel().length > 0;
              return hasLeft && cur.timeText.trim().length > 0;
            },
            children: (sepScope) =>
              Text(sepScope, {
                text: fixed('·'),
                fontSize: fixed(TYPOGRAPHY.micro),
                fontWeight: fixed(400),
                color: () => color4f(palette().tertiary),
                maxLines: fixed(1),
              }),
          }),
          Show({
            when: () => {
              const time = item().timeText.trim();
              return time.length > 0 ? time : null;
            },
            children: (timeScope, timeText) =>
              Text(timeScope, {
                text: timeText,
                fontSize: fixed(TYPOGRAPHY.micro),
                fontWeight: fixed(400),
                color: () => color4f(palette().muted),
                maxLines: fixed(1),
                ellipsis: fixed(true),
                style: fixed({
                  flexShrink: 1,
                  minSize: { width: t.Dimension.length(0) },
                }),
              }),
          }),
        ),
    });
  };

  const buildCardActionButton = (
    cardScope: Scope,
    item: Accessor<LibraryVideoItemProjection>,
  ): LimChild => {
    const showAction = computed(() => {
      const cur = item();
      return cur.unavailable ? cur.canRemove : cur.hasMenu;
    });
    const actionSize = computed(() =>
      isTouch() ? TOUCH_CARD_ACTION_SIZE : DESKTOP_CARD_ACTION_SIZE,
    );

    return Show({
      when: showAction,
      children: (btnScope) =>
        CircularIconAction(btnScope, {
          icon: () => (item().unavailable ? 'close' : 'more'),
          iconSize: 16,
          size: actionSize,
          label: () => (item().unavailable ? '移除失效记录' : '更多操作'),
          palette,
          interactions: props.interactions,
          reduced: props.reduced,
          pressInScroll: true,
          onClick: (anchor) => {
            const cur = item();
            if (cur.unavailable) {
              props.store.removeItem(cur.index);
            } else {
              props.store.openItemMenu(cur.index, anchor);
            }
          },
        }),
    });
  };

  // -------------------------------------------------------------------------
  // Desktop / Tablet Grid Card
  // -------------------------------------------------------------------------
  const renderDesktopHistoryCard = (
    cardScope: Scope,
    item: Accessor<LibraryVideoItemProjection>,
  ): LimChild => {
    const coverH = computed(() => desktopCardWidth() * COVER_ASPECT_RATIO);
    let cardHandle: NodeHandle | null = null;
    let cancelledByScroll = false;

    const interactive = useInteractive(cardScope, props.interactions, {
      onClick: () => {
        const cur = item();
        if (!cur.unavailable && cur.canOpen) {
          props.store.openItem(cur.index);
        }
      },
      onContextMenu: (handle, pointer) => {
        const cur = item();
        if (!cur.unavailable && cur.hasMenu) {
          props.store.openItemMenu(
            cur.index,
            resolveAnchorTuple(handle, pointer, desktopCardWidth(), coverH() + 95),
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
        if (cancelledByScroll) return;
        const cur = item();
        if (!cur.unavailable && cur.hasMenu) {
          props.store.openItemMenu(
            cur.index,
            resolveAnchorTuple(cardHandle, pointer, desktopCardWidth(), coverH() + 95),
          );
        }
      },
      trackPress: true,
      trackHover: true,
      pressInScroll: true,
      a11y: () => {
        const cur = item();
        return {
          role: A11yRole.Button,
          label: cur.title || (cur.unavailable ? '已失效视频' : '历史记录'),
          description: cur.author,
          disabled: cur.unavailable || !cur.canOpen,
        };
      },
    });

    const captureHandle = (handle: NodeHandle): (() => void) => {
      cardHandle = handle;
      return () => {
        if (cardHandle === handle) {
          cardHandle = null;
        }
      };
    };

    return Column(
      cardScope,
      {
        width: '100%',
        gap: 10,
        shrink: 0,
        visual: () => ({
          hit: item().unavailable ? HitMode.PassThroughSelf : HitMode.Auto,
        }),
        attach: [captureHandle, interactive.attach],
      },
      buildCardCover(
        cardScope,
        item,
        desktopCardWidth,
        coverH,
        DESKTOP_COVER_RADIUS,
        interactive.pressed,
        interactive.hovered,
      ),
      Column(
        cardScope,
        {
          width: '100%',
          gap: 4,
          shrink: 0,
          visual: fixed({ hit: HitMode.PassThroughSelf }),
        },
        Row(
          cardScope,
          {
            width: '100%',
            align: 'start',
            justify: 'between',
            gap: 4,
            shrink: 0,
            visual: fixed({ hit: HitMode.PassThroughSelf }),
          },
          Text(cardScope, {
            text: () => item().title || (item().unavailable ? '已失效视频' : ''),
            fontSize: fixed(TYPOGRAPHY.label),
            fontWeight: fixed(500),
            lineHeight: fixed(TYPOGRAPHY.label * 1.45),
            color: () => color4f(item().unavailable ? palette().secondary : palette().ink),
            maxLines: fixed(2),
            ellipsis: fixed(true),
            style: fixed({
              flexGrow: 1,
              flexShrink: 1,
              minSize: { width: t.Dimension.length(0) },
            }),
          }),
          buildCardActionButton(cardScope, item),
        ),
        buildAuthorLiveRow(cardScope, item, TYPOGRAPHY.caption),
        buildProgressTimeRow(cardScope, item),
      ),
    );
  };

  // -------------------------------------------------------------------------
  // Mobile Horizontal Card (viewportWidth <= 600)
  // -------------------------------------------------------------------------
  const renderMobileHistoryCard = (
    cardScope: Scope,
    item: Accessor<LibraryVideoItemProjection>,
  ): LimChild => {
    const small = computed(() => props.width() <= HISTORY_SMALL_MOBILE_BREAKPOINT);
    const coverW = computed(() => (small() ? SMALL_MOBILE_COVER_WIDTH : MOBILE_COVER_WIDTH));
    const coverH = computed(() => coverW() * COVER_ASPECT_RATIO);
    let cardHandle: NodeHandle | null = null;
    let cancelledByScroll = false;

    const interactive = useInteractive(cardScope, props.interactions, {
      onClick: () => {
        const cur = item();
        if (!cur.unavailable && cur.canOpen) {
          props.store.openItem(cur.index);
        }
      },
      onContextMenu: (handle, pointer) => {
        const cur = item();
        if (!cur.unavailable && cur.hasMenu) {
          props.store.openItemMenu(
            cur.index,
            resolveAnchorTuple(handle, pointer, contentWidth(), 88),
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
        if (cancelledByScroll) return;
        const cur = item();
        if (!cur.unavailable && cur.hasMenu) {
          props.store.openItemMenu(
            cur.index,
            resolveAnchorTuple(cardHandle, pointer, contentWidth(), 88),
          );
        }
      },
      trackPress: true,
      trackHover: false,
      pressInScroll: true,
      a11y: () => {
        const cur = item();
        return {
          role: A11yRole.Button,
          label: cur.title || (cur.unavailable ? '已失效视频' : '历史记录'),
          description: cur.author,
          disabled: cur.unavailable || !cur.canOpen,
        };
      },
    });

    const captureHandle = (handle: NodeHandle): (() => void) => {
      cardHandle = handle;
      return () => {
        if (cardHandle === handle) {
          cardHandle = null;
        }
      };
    };

    return Row(
      cardScope,
      {
        width: '100%',
        align: 'start',
        gap: () => (small() ? 10 : 12),
        padding: { bottom: HISTORY_MOBILE_ROW_GAP },
        shrink: 0,
        visual: () => ({
          hit: item().unavailable ? HitMode.PassThroughSelf : HitMode.Auto,
        }),
        attach: [captureHandle, interactive.attach],
      },
      buildCardCover(
        cardScope,
        item,
        coverW,
        coverH,
        MOBILE_COVER_RADIUS,
        interactive.pressed,
        () => false,
      ),
      Column(
        cardScope,
        {
          grow: 1,
          shrink: 1,
          minWidth: 0,
          gap: 4,
          visual: fixed({ hit: HitMode.PassThroughSelf }),
        },
        Row(
          cardScope,
          {
            width: '100%',
            align: 'start',
            justify: 'between',
            gap: 4,
            visual: fixed({ hit: HitMode.PassThroughSelf }),
          },
          Text(cardScope, {
            text: () => item().title || (item().unavailable ? '已失效视频' : ''),
            fontSize: () => (item().unavailable ? TYPOGRAPHY.label : 13.5),
            fontWeight: fixed(500),
            lineHeight: () => (item().unavailable ? TYPOGRAPHY.label * 1.45 : 13.5 * 1.42),
            color: () => color4f(item().unavailable ? palette().secondary : palette().ink),
            maxLines: fixed(2),
            ellipsis: fixed(true),
            style: fixed({
              flexGrow: 1,
              flexShrink: 1,
              minSize: { width: t.Dimension.length(0) },
            }),
          }),
          buildCardActionButton(cardScope, item),
        ),
        buildAuthorLiveRow(cardScope, item, TYPOGRAPHY.micro),
        buildProgressTimeRow(cardScope, item),
      ),
    );
  };

  // -------------------------------------------------------------------------
  // VirtualList Row Renderer
  // -------------------------------------------------------------------------
  const renderGroupHeaderRow = (rowScope: Scope, row: Accessor<HistoryGroupHeaderRow>): LimChild =>
    Row(
      rowScope,
      {
        width: '100%',
        align: 'center',
        gap: 8,
        padding: computed(() => ({
          top: row().isFirst ? 0 : HISTORY_GROUP_TOP_GAP,
          bottom: 12,
        })),
        shrink: 0,
        visual: fixed({ hit: HitMode.IgnoreSubtree }),
      },
      Text(rowScope, {
        text: () => row().label,
        fontSize: fixed(TYPOGRAPHY.caption),
        fontWeight: fixed(700),
        color: () => color4f(palette().muted),
        maxLines: fixed(1),
        a11yRole: fixed(A11yRole.Heading),
        a11yLevel: fixed(3),
      }),
      Text(rowScope, {
        text: () => String(row().count),
        fontSize: fixed(TYPOGRAPHY.micro),
        fontWeight: fixed(400),
        color: () => color4f(palette().tertiary),
        maxLines: fixed(1),
      }),
    );

  const renderVideoRow = (rowScope: Scope, row: Accessor<HistoryVideoRow>): LimChild =>
    Show({
      when: isMobile,
      fallback: (desktopScope) =>
        Grid(
          desktopScope,
          {
            columns,
            columnGap: HISTORY_GRID_COLUMN_GAP,
            width: '100%',
            align: 'start',
            padding: { bottom: HISTORY_DESKTOP_ROW_GAP },
            visual: fixed({ hit: HitMode.PassThroughSelf }),
          },
          For({
            each: () => row().items,
            key: (it) => `${it.id}:${it.index}`,
            children: renderDesktopHistoryCard,
          }),
        ),
      children: (mobileScope) =>
        Column(
          mobileScope,
          {
            width: '100%',
            shrink: 0,
            visual: fixed({ hit: HitMode.PassThroughSelf }),
          },
          For({
            each: () => row().items,
            key: (it) => `${it.id}:${it.index}`,
            children: renderMobileHistoryCard,
          }),
        ),
    });

  const renderVirtualRow = (
    rowScope: Scope,
    row: Accessor<HistoryVirtualRow>,
    _index: Accessor<number>,
  ): LimChild => {
    const kind = untrack(row).kind;
    if (kind === 'groupHeader') {
      return renderGroupHeaderRow(rowScope, row as Accessor<HistoryGroupHeaderRow>);
    }
    return renderVideoRow(rowScope, row as Accessor<HistoryVideoRow>);
  };

  // -------------------------------------------------------------------------
  // Skeleton, Empty, and Footer Views
  // -------------------------------------------------------------------------
  const buildSkeletonView = (skelScope: Scope): LimChild => {
    const skelColor = computed(() => color4f(palette().soft));
    const skelItems = computed(() =>
      props.store.cloud() && !props.store.searching() ? SKELETON_EIGHT : SKELETON_SIX,
    );

    const buildDesktopSkeletonCard = (cardScope: Scope): LimChild => {
      const coverH = computed(() => desktopCardWidth() * COVER_ASPECT_RATIO);
      return Column(
        cardScope,
        {
          width: '100%',
          gap: 10,
          shrink: 0,
          visual: fixed({ hit: HitMode.IgnoreSubtree }),
        },
        Skeleton(cardScope, {
          width: desktopCardWidth,
          height: coverH,
          radius: fixed(DESKTOP_COVER_RADIUS),
          color: skelColor,
        }),
        Column(
          cardScope,
          {
            width: '100%',
            gap: 6,
            visual: fixed({ hit: HitMode.IgnoreSubtree }),
          },
          Skeleton(cardScope, {
            width: () => Math.max(24, desktopCardWidth() * 0.92),
            height: fixed(14),
            radius: fixed(6),
            color: skelColor,
          }),
          Skeleton(cardScope, {
            width: () => Math.max(24, desktopCardWidth() * 0.65),
            height: fixed(14),
            radius: fixed(6),
            color: skelColor,
          }),
          Skeleton(cardScope, {
            width: () => Math.max(24, desktopCardWidth() * 0.48),
            height: fixed(13),
            radius: fixed(6),
            color: skelColor,
          }),
          Skeleton(cardScope, {
            width: () => Math.max(24, desktopCardWidth() * 0.42),
            height: fixed(12),
            radius: fixed(6),
            color: skelColor,
          }),
        ),
      );
    };

    const buildMobileSkeletonCard = (cardScope: Scope): LimChild => {
      const small = computed(() => props.width() <= HISTORY_SMALL_MOBILE_BREAKPOINT);
      const coverW = computed(() => (small() ? SMALL_MOBILE_COVER_WIDTH : MOBILE_COVER_WIDTH));
      const coverH = computed(() => coverW() * COVER_ASPECT_RATIO);
      const textW = computed(() => Math.max(60, contentWidth() - coverW() - (small() ? 10 : 12)));

      return Row(
        cardScope,
        {
          width: '100%',
          align: 'start',
          gap: () => (small() ? 10 : 12),
          visual: fixed({ hit: HitMode.IgnoreSubtree }),
        },
        Skeleton(cardScope, {
          width: coverW,
          height: coverH,
          radius: fixed(MOBILE_COVER_RADIUS),
          color: skelColor,
        }),
        Column(
          cardScope,
          {
            grow: 1,
            shrink: 1,
            gap: 8,
            visual: fixed({ hit: HitMode.IgnoreSubtree }),
          },
          Skeleton(cardScope, {
            width: () => textW() * 0.92,
            height: fixed(14),
            radius: fixed(6),
            color: skelColor,
          }),
          Skeleton(cardScope, {
            width: () => textW() * 0.62,
            height: fixed(12),
            radius: fixed(6),
            color: skelColor,
          }),
          Skeleton(cardScope, {
            width: () => textW() * 0.45,
            height: fixed(12),
            radius: fixed(6),
            color: skelColor,
          }),
        ),
      );
    };

    return Column(
      skelScope,
      {
        width: '100%',
        shrink: 0,
        visual: fixed({ hit: HitMode.IgnoreSubtree }),
      },
      Show({
        when: () => !props.store.searching(),
        children: (headerSkelScope) =>
          Row(
            headerSkelScope,
            {
              width: '100%',
              height: HISTORY_GROUP_HEADER_HEIGHT,
              align: 'center',
              padding: { bottom: 12 },
              shrink: 0,
              visual: fixed({ hit: HitMode.IgnoreSubtree }),
            },
            Skeleton(headerSkelScope, {
              width: fixed(48),
              height: fixed(15),
              radius: fixed(6),
              color: skelColor,
            }),
          ),
      }),
      Show({
        when: isMobile,
        fallback: (gridSkelScope) =>
          Grid(
            gridSkelScope,
            {
              columns,
              columnGap: HISTORY_GRID_COLUMN_GAP,
              rowGap: HISTORY_DESKTOP_ROW_GAP,
              width: '100%',
              align: 'start',
              visual: fixed({ hit: HitMode.IgnoreSubtree }),
            },
            For({
              each: skelItems,
              key: (idx) => idx,
              children: (itemScope) => buildDesktopSkeletonCard(itemScope),
            }),
          ),
        children: (listSkelScope) =>
          Column(
            listSkelScope,
            {
              width: '100%',
              gap: HISTORY_MOBILE_ROW_GAP,
              shrink: 0,
              visual: fixed({ hit: HitMode.IgnoreSubtree }),
            },
            For({
              each: skelItems,
              key: (idx) => idx,
              children: (itemScope) => buildMobileSkeletonCard(itemScope),
            }),
          ),
      }),
    );
  };

  const buildEmptyView = (emptyScope: Scope): LimChild =>
    Card(
      emptyScope,
      {
        palette,
        radius: fixed(RADIUS.card),
        style: computed<TaffyStyle>(() => ({
          flexShrink: 0,
          size: { width: t.Dimension.percent(1) },
          minSize: { height: t.Dimension.length(Math.max(220, props.viewportHeight() * 0.42)) },
          justifyContent: t.JustifyContent.Center,
        })),
      },
      EmptyState(emptyScope, {
        icon: fixed('history'),
        title: props.store.emptyText,
        secondaryActionLabel: () => props.store.resetLabel() ?? undefined,
        onSecondaryAction: () => props.store.clearSearch(),
        palette,
        interactions: props.interactions,
        reduced: props.reduced,
      }),
    );

  const buildCloudListFooter = (_footerScope: Scope): LimChild =>
    Show({
      when: () =>
        initialFailure() === null &&
        appendFailure() === null &&
        props.store.mode() === 'items' &&
        props.store.cloud(),
      children: (cloudFooterScope) =>
        Column(
          cloudFooterScope,
          {
            width: '100%',
            align: 'center',
            gap: 16,
            padding: { top: 8, bottom: 8 },
            shrink: 0,
            visual: fixed({ hit: HitMode.IgnoreSubtree }),
          },
          Show({
            when: () => props.store.hasMore() && props.store.loading(),
            fallback: (_endScope) =>
              Show({
                when: () => !props.store.hasMore() && props.store.footerText().length > 0,
                children: (textScope) =>
                  Column(
                    textScope,
                    {
                      width: '100%',
                      align: 'center',
                      gap: 16,
                      visual: fixed({ hit: HitMode.IgnoreSubtree }),
                    },
                    buildHairlineDivider(palette),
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
            children: (loadingScope) =>
              Text(loadingScope, {
                text: fixed('加载更多…'),
                fontSize: fixed(TYPOGRAPHY.micro),
                fontWeight: fixed(400),
                color: () => color4f(palette().muted),
                align: fixed('center'),
                maxLines: fixed(1),
              }),
          }),
        ),
    });

  // -------------------------------------------------------------------------
  // Gate View (Unauthenticated Cloud Tab)
  // -------------------------------------------------------------------------
  const buildGateView = (gateScope: Scope, gateAcc: Accessor<LibraryGateProjection>): LimChild =>
    Column(
      gateScope,
      {
        width: '100%',
        height: bodyViewportHeight,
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
        gateScope,
        {
          palette,
          radius: fixed(RADIUS.card),
          style: fixed({
            flexShrink: 0,
            size: { width: t.Dimension.percent(1) },
            maxSize: { width: t.Dimension.length(GATE_MAX_WIDTH) },
          }),
        },
        EmptyState(gateScope, {
          icon: () => gateAcc().icon || 'history',
          title: () => gateAcc().title,
          description: () => gateAcc().hint || HISTORY_GATE_DEFAULT_HINT,
          actionLabel: () => gateAcc().buttonLabel || HISTORY_GATE_DEFAULT_ACTION,
          onAction: () => props.store.goLogin(),
          palette,
          interactions: props.interactions,
          reduced: props.reduced,
        }),
      ),
    );

  // -------------------------------------------------------------------------
  // Authenticated / Active List View
  // -------------------------------------------------------------------------
  const buildHistoryListBody = (listScope: Scope): LimChild =>
    VirtualList<HistoryVirtualRow>(listScope, {
      items: virtualRows,
      keyOf: (row) => row.key,
      itemHeightOf: (row) => estimateHistoryVirtualRowHeight(row, contentWidth(), props.width()),
      primary: true,
      viewportHeight: bodyViewportHeight,
      width: props.width,
      gap: 0,
      overscan: 3,
      initialOffset: untrack(props.store.initialScrollY),
      padding: computed(() => ({
        top: 16,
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
            when: props.store.cloud,
            fallback: buildLocalToolbar,
            children: buildCloudToolbar,
          }),
          Show({
            when: refreshFailure,
            children: (refreshScope) =>
              Column(
                refreshScope,
                {
                  width: '100%',
                  padding: () => ({ bottom: isMobile() ? 14 : 16 }),
                  shrink: 0,
                  visual: fixed({ hit: HitMode.PassThroughSelf }),
                },
                RetryState(refreshScope, {
                  failure: refreshFailure,
                  onRetry: () => props.store.retry('refresh'),
                  busy: props.store.pending,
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
            width: '100%',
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
                palette,
                interactions: props.interactions,
                reduced: props.reduced,
                pressInScroll: true,
              }),
          }),
          Show({
            when: () => initialFailure() === null && props.store.mode() === 'skeleton',
            children: buildSkeletonView,
          }),
          Show({
            when: () => initialFailure() === null && props.store.mode() === 'empty',
            children: buildEmptyView,
          }),
          Show({
            when: appendFailure,
            children: (appendScope) =>
              Column(
                appendScope,
                {
                  width: '100%',
                  padding: { top: 8, bottom: 8 },
                  shrink: 0,
                  visual: fixed({ hit: HitMode.PassThroughSelf }),
                },
                RetryState(appendScope, {
                  failure: appendFailure,
                  onRetry: () => props.store.retry('append'),
                  busy: props.store.pending,
                  palette,
                  interactions: props.interactions,
                  reduced: props.reduced,
                  pressInScroll: true,
                }),
              ),
          }),
          buildCloudListFooter(footerScope),
        ),
    });

  // -------------------------------------------------------------------------
  // Root Page Frame: Top Tabs + Synchronized Content Fade Body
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
    Column(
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
          underlay: [
            {
              op: 'shape',
              paint: { color: color4f(palette().bg) },
            },
          ],
        }),
      },
      Tabs(scope, {
        items: topTabItems,
        activeId: props.store.activeTab,
        onSelect: (id) => props.store.switchTab(id),
        variant: 'underline',
        height: HISTORY_TABS_HEIGHT,
        width: contentWidth,
        itemWidth: () => (isMobile() ? contentWidth() / Math.max(1, topTabItems().length) : 108),
        palette,
        interactions: props.interactions,
        reduced: props.reduced,
      }),
      buildHairlineDivider(palette),
    ),
    Column(
      scope,
      {
        width: props.width,
        height: bodyViewportHeight,
        shrink: 0,
        visual: () => ({
          hit: HitMode.PassThroughSelf,
          ...(tabContentFade.active() ? { layer: { opacity: tabContentFade.handle } } : {}),
        }),
      },
      Show({
        when: props.store.gate,
        fallback: buildHistoryListBody,
        children: buildGateView,
      }),
    ),
  );
}

const FALLBACK_BUSINESS_SPECS: readonly {
  readonly id: HistoryBusinessId;
  readonly label: string;
  readonly empty: string;
}[] = [
  { id: 'all', label: '全部', empty: '云端' },
  { id: 'archive', label: '视频', empty: '视频' },
  { id: 'pgc', label: '番剧', empty: '番剧与影视' },
  { id: 'live', label: '直播', empty: '直播' },
];

function toHistoryProjection(address: HistoryPageAddress): HistoryProjection {
  const projected = address.snapshot?.historyData;
  if (projected !== undefined && projected !== null) {
    return projected;
  }

  const snap = address.snapshot;
  const cloud = address.params?.tab === 'cloud';
  const rawKeyword = address.params?.keyword;
  const query = typeof rawKeyword === 'string' ? rawKeyword : '';
  const hasQuery = query.trim().length > 0;
  const searching = cloud && hasQuery;
  const records = 0;
  const activeBusiness = normalizeHistoryBusiness(address.params?.business);
  const currentBiz =
    FALLBACK_BUSINESS_SPECS.find((entry) => entry.id === activeBusiness) ??
    FALLBACK_BUSINESS_SPECS[0]!;
  const gated = cloud && snap?.authenticated === false;

  return {
    cloud,
    gate: gated
      ? {
          icon: 'history',
          title: '',
          hint: HISTORY_GATE_DEFAULT_HINT,
          buttonLabel: HISTORY_GATE_DEFAULT_ACTION,
        }
      : null,
    topTabs: [
      { id: 'local', label: '本地', active: !cloud },
      { id: 'cloud', label: 'B 站云端', active: cloud },
    ],
    loading: snap?.pending ?? address.loading,
    pending: false,
    hasMore: snap?.next === true,
    query,
    searching,
    showSearch: cloud || records >= 10 || hasQuery,
    placeholder: cloud ? '搜索 B 站云端历史…' : '搜索历史记录',
    countText: records > 0 ? `${records} 条记录` : '',
    canClearLocal: !cloud && records > 0,
    activeBusiness,
    businessFilters: cloud
      ? FALLBACK_BUSINESS_SPECS.map((entry) => ({
          id: entry.id,
          label: entry.label,
          active: entry.id === activeBusiness,
        }))
      : [],
    hasCloudMenu: false,
    paused: false,
    pausedLabel: '已暂停记录 B 站云端观看历史',
    resumeLabel: '恢复记录',
    searchBannerText: searching ? `关键词“${query.trim()}”的云端历史结果` : '',
    resetLabel: hasQuery ? (cloud ? '清除搜索' : '清除筛选') : null,
    emptyText: searching
      ? `未找到与“${query.trim()}”匹配的云端历史记录。`
      : cloud
        ? `暂无${currentBiz.empty}观看历史`
        : hasQuery
          ? '没有找到匹配的观看记录'
          : '还没有观看历史',
    footerText: searching ? '已显示全部搜索结果' : '已显示全部云端历史',
    groupLabels: DEFAULT_HISTORY_GROUP_LABELS,
    items: [],
    coarse: address.coarse === true,
    initialScrollY: 0,
  };
}

function readHistoryFrame(address: HistoryPageAddress): M4PageFrame {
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
  const width = Math.max(1, address.w - left - right);
  const y = address.top;
  return {
    x: left,
    y,
    width,
    height: Math.max(1, address.h - y),
    top: address.top,
    bottom: address.bottom + address.mini,
  };
}

export function mountHistoryPage(scope: Scope, ctx: HistoryPageContext): MountedHistoryPage {
  const initial = untrack(ctx.address);
  const store = createHistoryStore(
    toHistoryProjection(initial),
    emitUiIntent,
    normalizeLoadFailure(initial.loadFailure),
  );
  const node = HistoryView(scope, {
    width: () => ctx.address().w,
    height: () => ctx.address().h,
    viewportHeight: () => ctx.address().viewportHeight,
    frame: () => readHistoryFrame(ctx.address()),
    dark: ctx.dark,
    reduced: ctx.reduced,
    store,
    interactions: ctx.interactions,
  });
  return {
    node,
    sync(address: HistoryPageAddress) {
      store.sync(toHistoryProjection(address), normalizeLoadFailure(address.loadFailure));
    },
  };
}
