/**
 * Viewport-windowed multi-column virtual grid (`VirtualGrid`) backed by `ScrollView`
 * (`lim-scroll-rquickjs`) and Taffy CSS Grid (`Display.Grid`).
 *
 * Strictly uses Taffy `Display.Grid` for 2D column alignment while only mounting items in the
 * visible row window plus `overscanRows`, maintaining exact total scroll height via top/bottom
 * spacers and releasing offscreen item `Scope` trees cleanly.
 */

import { ContentFrame } from './ContentFrame';
import { HitMode, taffy } from '@lim/ui-core';
import type { TaffyStyle, TaffyStyleFull } from '@lim/ui-core';
import { For, LimNode, computed, fixed, signal, untrack, watch } from '@lim/signals-runtime';
import type { Accessor, LimChild, Prop, Scope } from '@lim/signals-runtime';
import { observeNodeLayout } from '../native/layoutMeasure';
import type {
  PullOverscrollConfig,
  ScrollControllerHandle,
  ScrollStateEvent,
} from '../native/scroll';
import { SPRING_PRESETS } from '../theme/motion';
import { Spacer, isReactiveAccessor, resolveMaybeProp } from './Flex';
import type { MaybeProp, SpacingInput } from './Flex';
import { Grid } from './Grid';
import { ScrollView, type ScrollPullConfig, type ScrollPullSlots } from './ScrollView';
import { computeLinearWindow, computeVirtualSyncThreshold } from './VirtualList';

export interface VirtualGridWindow {
  readonly startRow: number;
  readonly endRow: number;
  readonly startIndex: number;
  readonly endIndex: number;
  readonly topSpacer: number;
  readonly bottomSpacer: number;
  readonly totalHeight: number;
  readonly totalRows: number;
}

export interface ComputeGridWindowOptions {
  readonly itemCount: number;
  readonly columns: number;
  readonly scrollTop: number;
  readonly viewportHeight: number;
  readonly rowHeight: number;
  readonly rowGap?: number | undefined;
  readonly overscanRows?: number | undefined;
}

export interface VirtualGridProps<T> {
  readonly contentWidth?: Accessor<number> | undefined;
  readonly items: Accessor<readonly T[]>;
  readonly keyOf: (item: T, index: number) => string | number;
  readonly columns: Accessor<number>;
  readonly rowHeight: Accessor<number>;
  readonly viewportHeight: Accessor<number>;
  readonly primary?: boolean | undefined;
  readonly pull?: PullOverscrollConfig | ScrollPullConfig | boolean | undefined;
  readonly pullEnabled?: Accessor<boolean> | boolean | undefined;
  readonly onPullRefresh?: (() => void) | undefined;
  readonly onPullStateChange?: ((event: ScrollStateEvent) => void) | undefined;
  readonly onPullSlots?: ((slots: ScrollPullSlots) => void) | undefined;
  readonly width?: Prop<number | '100%' | undefined> | undefined;
  readonly columnGap?: MaybeProp<number | undefined> | undefined;
  readonly rowGap?: MaybeProp<number | undefined> | undefined;
  readonly overscanRows?: number | undefined;
  readonly padding?: MaybeProp<SpacingInput | undefined> | undefined;
  readonly initialOffset?: number | undefined;
  readonly endReachedThreshold?: number | undefined;
  readonly onEndReached?: (() => void) | undefined;
  readonly onScrollOffsetChange?: ((offsetY: number) => void) | undefined;
  readonly onController?: ((ctrl: VirtualGridController) => void) | undefined;
  readonly header?: ((scope: Scope) => LimChild) | undefined;
  readonly footer?: ((scope: Scope) => LimChild) | undefined;
  readonly renderItem: (scope: Scope, item: Accessor<T>, index: Accessor<number>) => LimChild;
  readonly style?: Prop<TaffyStyle | undefined> | undefined;
}

export interface VirtualGridController {
  readonly scrollToOffset: (y: number, animated?: boolean) => void;
  readonly scrollToIndex: (index: number, animated?: boolean) => void;
  readonly syncScrollOffset: (y: number) => void;
  readonly offsetY: Accessor<number>;
  readonly window: Accessor<VirtualGridWindow>;
  readonly nativeController: () => ScrollControllerHandle | null;
}

interface GridSliceItem<T> {
  readonly key: string | number;
  readonly item: T;
  readonly index: number;
}

const DEFAULT_OVERSCAN_ROWS = 2;
const DEFAULT_END_REACHED_THRESHOLD = 420;
const SCROLL_SPRING_STIFFNESS = SPRING_PRESETS.standard.stiffness;
const SCROLL_SPRING_DAMPING = SPRING_PRESETS.standard.damping;

function sanitizeNonNegative(value: number | undefined, fallback = 0): number {
  if (value === undefined || !Number.isFinite(value)) return fallback;
  return Math.max(0, value);
}

function sanitizeColumns(value: number): number {
  if (!Number.isFinite(value)) return 1;
  return Math.max(1, Math.floor(value));
}

export function computeGridWindow(opts: ComputeGridWindowOptions): VirtualGridWindow {
  const count = Number.isFinite(opts.itemCount) ? Math.max(0, Math.floor(opts.itemCount)) : 0;
  if (count === 0) {
    return {
      startRow: 0,
      endRow: 0,
      startIndex: 0,
      endIndex: 0,
      topSpacer: 0,
      bottomSpacer: 0,
      totalHeight: 0,
      totalRows: 0,
    };
  }

  const cols = sanitizeColumns(opts.columns);
  const totalRows = Math.ceil(count / cols);
  const overscanRows =
    opts.overscanRows !== undefined && Number.isFinite(opts.overscanRows)
      ? Math.max(0, Math.floor(opts.overscanRows))
      : DEFAULT_OVERSCAN_ROWS;

  const rowWindow = computeLinearWindow({
    itemCount: totalRows,
    scrollTop: opts.scrollTop,
    viewportHeight: opts.viewportHeight,
    itemHeight: opts.rowHeight,
    gap: opts.rowGap,
    overscan: overscanRows,
  });

  const startRow = rowWindow.startIndex;
  const endRow = rowWindow.endIndex;
  const startIndex = Math.min(count, startRow * cols);
  const endIndex = Math.min(count, endRow * cols);

  return {
    startRow,
    endRow,
    startIndex,
    endIndex,
    topSpacer: rowWindow.topSpacer,
    bottomSpacer: rowWindow.bottomSpacer,
    totalHeight: rowWindow.totalHeight,
    totalRows,
  };
}

function equalGridWindow(a: VirtualGridWindow, b: VirtualGridWindow): boolean {
  return (
    a.startRow === b.startRow &&
    a.endRow === b.endRow &&
    a.startIndex === b.startIndex &&
    a.endIndex === b.endIndex &&
    a.topSpacer === b.topSpacer &&
    a.bottomSpacer === b.bottomSpacer &&
    a.totalHeight === b.totalHeight &&
    a.totalRows === b.totalRows
  );
}

function paddingToContentStyle(padding: SpacingInput | undefined): TaffyStyle | undefined {
  if (padding === undefined) return undefined;
  const t = taffy();
  if (typeof padding === 'number') {
    const lp = t.LengthPercentage.length(padding);
    return { padding: { top: lp, right: lp, bottom: lp, left: lp } };
  }
  return {
    padding: {
      ...(padding.top !== undefined ? { top: t.LengthPercentage.length(padding.top) } : {}),
      ...(padding.right !== undefined ? { right: t.LengthPercentage.length(padding.right) } : {}),
      ...(padding.bottom !== undefined
        ? { bottom: t.LengthPercentage.length(padding.bottom) }
        : {}),
      ...(padding.left !== undefined ? { left: t.LengthPercentage.length(padding.left) } : {}),
    },
  };
}

function extractPaddingTop(padding: SpacingInput | undefined): number {
  if (padding === undefined) return 0;
  if (typeof padding === 'number') return sanitizeNonNegative(padding);
  return sanitizeNonNegative(padding.top);
}

function buildHeaderWrapperStyle(): TaffyStyleFull {
  const t = taffy();
  const st = t.Style.default();
  st.display = t.Display.Flex;
  st.flexDirection = t.FlexDirection.Column;
  st.flexShrink = 0;
  st.size.width = t.Dimension.percent(1);
  return st;
}

export function VirtualGrid<T>(scope: Scope, props: VirtualGridProps<T>): LimChild {
  const initialY = sanitizeNonNegative(props.initialOffset);
  const overscanRows =
    props.overscanRows !== undefined && Number.isFinite(props.overscanRows)
      ? Math.max(0, Math.floor(props.overscanRows))
      : DEFAULT_OVERSCAN_ROWS;
  const endReachedThreshold = sanitizeNonNegative(
    props.endReachedThreshold,
    DEFAULT_END_REACHED_THRESHOLD,
  );

  const offsetSig = signal(initialY);
  const headerHeightSig = signal(0);
  let unobserveHeader: (() => void) | null = null;
  let nativeCtrl: ScrollControllerHandle | null = null;
  let detachScrollObserver: (() => void) | null = null;
  let nativeMaxOffsetY: number | null = null;
  let notifiedController = false;
  let endReachedFired = false;

  const safeColumns = computed(() => sanitizeColumns(props.columns()));
  const safeRowHeight = computed(() => sanitizeNonNegative(props.rowHeight()));
  const resolvedRowGap = computed(() => sanitizeNonNegative(resolveMaybeProp(props.rowGap)));
  const paddingTopAcc = computed(() => extractPaddingTop(resolveMaybeProp(props.padding)));
  const listOriginY = computed(() => paddingTopAcc() + headerHeightSig());

  const estimatedStride = computed(() => safeRowHeight() + resolvedRowGap());
  const syncThresholdAcc = computed(() =>
    computeVirtualSyncThreshold(estimatedStride(), overscanRows),
  );

  const windowAcc = computed<VirtualGridWindow>((prev) => {
    const scrollTop = offsetSig();
    const vpH = sanitizeNonNegative(props.viewportHeight());
    const originY = listOriginY();
    const localScrollTop = Math.max(0, scrollTop - originY);
    const visibleEndInList = Math.max(0, scrollTop + vpH - originY);
    const effectiveVpH = Math.max(0, visibleEndInList - localScrollTop);

    const next = computeGridWindow({
      itemCount: props.items().length,
      columns: safeColumns(),
      scrollTop: localScrollTop,
      viewportHeight: effectiveVpH,
      rowHeight: safeRowHeight(),
      rowGap: resolvedRowGap(),
      overscanRows,
    });
    if (prev !== undefined && equalGridWindow(prev, next)) {
      return prev;
    }
    return next;
  });

  const visibleSlice = computed<readonly GridSliceItem<T>[]>(() => {
    const list = props.items();
    const win = windowAcc();
    const start = Math.max(0, Math.min(list.length, win.startIndex));
    const end = Math.max(start, Math.min(list.length, win.endIndex));
    const slice: GridSliceItem<T>[] = [];
    for (let i = start; i < end; i++) {
      const item = list[i]!;
      slice.push({
        key: props.keyOf(item, i),
        item,
        index: i,
      });
    }
    return slice;
  });

  watch(
    scope,
    () => props.items().length,
    () => {
      endReachedFired = false;
      nativeMaxOffsetY = null;
    },
  );

  watch(scope, syncThresholdAcc, (nextThreshold) => {
    nativeCtrl?.setEventThreshold(nextThreshold);
  });

  const checkEndReached = (y: number): void => {
    const cb = props.onEndReached;
    if (cb === undefined) return;
    const count = untrack(() => props.items().length);
    if (count === 0) {
      endReachedFired = false;
      return;
    }
    let remaining: number;
    if (nativeMaxOffsetY !== null) {
      remaining = Math.max(0, nativeMaxOffsetY - y);
    } else {
      const win = untrack(() => windowAcc());
      const vpH = sanitizeNonNegative(untrack(() => props.viewportHeight()));
      const originY = untrack(listOriginY);
      remaining = Math.max(0, originY + win.totalHeight - (y + vpH));
    }
    if (remaining <= endReachedThreshold) {
      if (!endReachedFired) {
        endReachedFired = true;
        cb();
      }
    } else if (endReachedFired) {
      endReachedFired = false;
    }
  };

  const syncScrollOffset = (rawY: number): void => {
    const y = sanitizeNonNegative(rawY);
    const prev = untrack(offsetSig);
    if (y !== prev) {
      offsetSig(y);
      props.onScrollOffsetChange?.(y);
    }
    checkEndReached(y);
  };

  const handleScrollEvent = (event: ScrollStateEvent): void => {
    if (event.content[1] > 0 && Number.isFinite(event.maxOffset[1])) {
      nativeMaxOffsetY = Math.max(0, event.maxOffset[1]);
    } else if (event.reason === 'bounds' || event.reason === 'restore') {
      nativeMaxOffsetY = null;
    }
    const y = sanitizeNonNegative(event.offset[1]);
    const forceSync =
      event.reason === 'bounds' || event.reason === 'restore' || event.reason === 'jump';
    const prev = untrack(offsetSig);
    if (forceSync || y !== prev) {
      offsetSig(y);
      if (y !== prev) {
        props.onScrollOffsetChange?.(y);
      }
    }
    checkEndReached(y);
  };

  const scrollToOffset = (rawY: number, animated = false): void => {
    const y = sanitizeNonNegative(rawY);
    if (nativeCtrl !== null && nativeCtrl.id !== null) {
      if (animated) {
        // Never jump the virtual window ahead of an active native spring animation.
        nativeCtrl.animateTo([0, y], SCROLL_SPRING_STIFFNESS, SCROLL_SPRING_DAMPING);
        return;
      }
      nativeCtrl.scrollTo([0, y]);
      syncScrollOffset(sanitizeNonNegative(nativeCtrl.offset()[1]));
      return;
    }
    if (nativeCtrl !== null) {
      if (animated) {
        nativeCtrl.animateTo([0, y], SCROLL_SPRING_STIFFNESS, SCROLL_SPRING_DAMPING);
      } else {
        nativeCtrl.scrollTo([0, y]);
      }
      syncScrollOffset(sanitizeNonNegative(nativeCtrl.offset()[1]));
      return;
    }
    syncScrollOffset(y);
  };

  const scrollToIndex = (index: number, animated = false): void => {
    const list = untrack(() => props.items());
    if (list.length === 0) {
      scrollToOffset(0, animated);
      return;
    }
    const clampedIdx = Number.isFinite(index)
      ? Math.max(0, Math.min(list.length - 1, Math.floor(index)))
      : 0;
    const cols = untrack(safeColumns);
    const row = Math.floor(clampedIdx / cols);
    const stride = untrack(safeRowHeight) + untrack(resolvedRowGap);
    scrollToOffset(untrack(listOriginY) + row * stride, animated);
  };

  const controller: VirtualGridController = {
    scrollToOffset,
    scrollToIndex,
    syncScrollOffset,
    offsetY: () => offsetSig(),
    window: windowAcc,
    nativeController: () => nativeCtrl,
  };

  scope.onCleanup(() => {
    unobserveHeader?.();
    unobserveHeader = null;
    headerHeightSig(0);
    detachScrollObserver?.();
    detachScrollObserver = null;
    nativeCtrl = null;
  });

  const contentStyleProp: Prop<TaffyStyle | undefined> | undefined =
    props.padding === undefined
      ? undefined
      : isReactiveAccessor(props.padding)
        ? computed(() => paddingToContentStyle(resolveMaybeProp(props.padding)))
        : fixed(paddingToContentStyle(resolveMaybeProp(props.padding)));

  const headerNode: LimChild =
    props.header !== undefined
      ? LimNode(
          {
            style: fixed(buildHeaderWrapperStyle()),
            visual: fixed({ hit: HitMode.PassThroughSelf }),
            onMountNode: (handle) => {
              unobserveHeader?.();
              unobserveHeader = observeNodeLayout(handle, (box) => {
                const nextH = sanitizeNonNegative(box.height);
                if (untrack(headerHeightSig) !== nextH) {
                  headerHeightSig(nextH);
                }
              });
            },
            onUnmountNode: () => {
              unobserveHeader?.();
              unobserveHeader = null;
              headerHeightSig(0);
            },
          },
          props.header(scope),
        )
      : null;

  const children: LimChild[] = [
    headerNode,
    Spacer({ height: () => windowAcc().topSpacer }),
    Grid(
      scope,
      {
        columns: safeColumns,
        ...(props.columnGap !== undefined ? { columnGap: props.columnGap } : {}),
        ...(props.rowGap !== undefined ? { rowGap: props.rowGap } : {}),
        width: '100%',
        style: fixed({ flexShrink: 0 }),
      },
      For({
        each: visibleSlice,
        key: (entry) => entry.key,
        children: (itemScope, entry) => {
          const itemAccessor = computed(() => entry().item);
          const indexAccessor = computed(() => entry().index);
          return props.renderItem(itemScope, itemAccessor, indexAccessor);
        },
      }),
    ),
    Spacer({ height: () => windowAcc().bottomSpacer }),
    props.footer !== undefined ? props.footer(scope) : null,
  ];
  return ScrollView(
    scope,
    {
      axes: 'vertical',
      width: props.width ?? fixed('100%'),
      height: props.viewportHeight,
      ...(props.primary !== undefined ? { primary: props.primary } : {}),
      ...(props.pull !== undefined ? { pull: props.pull } : {}),
      ...(props.pullEnabled !== undefined ? { pullEnabled: props.pullEnabled } : {}),
      ...(props.onPullRefresh !== undefined ? { onPullRefresh: props.onPullRefresh } : {}),
      ...(props.onPullStateChange !== undefined
        ? { onPullStateChange: props.onPullStateChange }
        : {}),
      ...(props.onPullSlots !== undefined ? { onPullSlots: props.onPullSlots } : {}),
      ...(props.initialOffset !== undefined ? { initialOffset: [0, initialY] as const } : {}),
      ...(contentStyleProp !== undefined ? { contentStyle: contentStyleProp } : {}),
      ...(props.style !== undefined ? { style: props.style } : {}),
      onScrollController: (ctrl) => {
        detachScrollObserver?.();
        detachScrollObserver = null;
        nativeCtrl = ctrl;
        detachScrollObserver = ctrl.subscribe(handleScrollEvent, untrack(syncThresholdAcc));
        if (!notifiedController) {
          notifiedController = true;
          props.onController?.(controller);
        }
      },
    },
    ...(props.contentWidth ? [ContentFrame(scope, props.contentWidth, ...children)] : children),
  );
}
