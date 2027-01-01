/**
 * Viewport-windowed vertical virtual list (`VirtualList`) backed by `ScrollView`
 * (`lim-scroll-rquickjs`) and keyed `For`.
 *
 * Only mounts items intersecting the active viewport plus `overscan`, keeping total content height
 * exact via top/bottom spacer nodes while releasing child `Scope` trees deterministically as items
 * scroll out of the active window.
 */

import { HitMode, taffy } from '@lim/ui-core';
import type { SlotHandle, TaffyStyle, TaffyStyleFull } from '@lim/ui-core';
import {
  For,
  LimNode,
  computed,
  fixed,
  readProp,
  signal,
  untrack,
  watch,
} from '@lim/signals-runtime';
import type { Accessor, LimChild, Prop, Scope } from '@lim/signals-runtime';
import { observeNodeLayout } from '../native/layoutMeasure';
import type {
  PullOverscrollConfig,
  ScrollControllerHandle,
  ScrollStateEvent,
} from '../native/scroll';
import { SPRING_PRESETS } from '../theme/motion';
import { Column, Spacer, isReactiveAccessor, mergeTaffyStyle, resolveMaybeProp } from './Flex';
import type { MaybeProp, SpacingInput } from './Flex';
import { ScrollView, type ScrollPullConfig, type ScrollPullSlots } from './ScrollView';

export interface VirtualListExternalScroll {
  readonly controller: ScrollControllerHandle | Accessor<ScrollControllerHandle | null>;
  readonly scrollSlot: SlotHandle<'vec2'>;
  readonly contentTopOffset: Accessor<number>;
  readonly viewportHeight: Accessor<number>;
  readonly onScrollOffsetChange?: ((y: number) => void) | undefined;
}

export interface VirtualWindow {
  readonly startIndex: number;
  readonly endIndex: number;
  readonly topSpacer: number;
  readonly bottomSpacer: number;
  readonly totalHeight: number;
}

export interface ComputeLinearWindowOptions {
  readonly itemCount: number;
  readonly scrollTop: number;
  readonly viewportHeight: number;
  readonly itemHeight: number | ((index: number) => number);
  readonly gap?: number | undefined;
  readonly overscan?: number | undefined;
}

export interface VirtualListProps<T> {
  readonly items: Accessor<readonly T[]>;
  readonly keyOf: (item: T, index: number) => string | number;
  readonly fixedItemHeight?: number | Accessor<number> | undefined;
  readonly itemHeightOf?: ((item: T, index: number) => number) | undefined;
  readonly itemHeight?: number | ((item: T, index: number) => number) | undefined;
  readonly viewportHeight: Accessor<number>;
  readonly externalScroll?: VirtualListExternalScroll | undefined;
  readonly primary?: boolean | undefined;
  readonly drawer?: boolean | undefined;
  readonly pull?: PullOverscrollConfig | ScrollPullConfig | boolean | undefined;
  readonly pullEnabled?: Accessor<boolean> | boolean | undefined;
  readonly onPullRefresh?: (() => void) | undefined;
  readonly onPullStateChange?: ((event: ScrollStateEvent) => void) | undefined;
  readonly onPullSlots?: ((slots: ScrollPullSlots) => void) | undefined;
  readonly width?: Prop<number | '100%' | undefined> | undefined;
  readonly gap?: MaybeProp<number | undefined> | undefined;
  readonly overscan?: number | undefined;
  readonly padding?: MaybeProp<SpacingInput | undefined> | undefined;
  readonly initialOffset?: number | undefined;
  readonly endReachedThreshold?: number | undefined;
  readonly onEndReached?: (() => void) | undefined;
  readonly onScrollOffsetChange?: ((offsetY: number) => void) | undefined;
  readonly onController?: ((ctrl: VirtualListController) => void) | undefined;
  readonly header?: ((scope: Scope) => LimChild) | undefined;
  readonly footer?: ((scope: Scope) => LimChild) | undefined;
  readonly renderItem: (scope: Scope, item: Accessor<T>, index: Accessor<number>) => LimChild;
  readonly style?: Prop<TaffyStyle | undefined> | undefined;
}

export interface VirtualListController {
  readonly scrollToOffset: (y: number, animated?: boolean) => void;
  readonly scrollToIndex: (index: number, animated?: boolean) => void;
  readonly syncScrollOffset: (y: number) => void;
  readonly offsetY: Accessor<number>;
  readonly window: Accessor<VirtualWindow>;
  readonly nativeController: () => ScrollControllerHandle | null;
}

interface VirtualSliceItem<T> {
  readonly key: string | number;
  readonly item: T;
  readonly index: number;
}

const DEFAULT_OVERSCAN = 3;
const DEFAULT_END_REACHED_THRESHOLD = 420;
const DEFAULT_VARIABLE_ITEM_HEIGHT = 72;
const SCROLL_SPRING_STIFFNESS = SPRING_PRESETS.standard.stiffness;
const SCROLL_SPRING_DAMPING = SPRING_PRESETS.standard.damping;

function sanitizeNonNegative(value: number | undefined, fallback = 0): number {
  if (value === undefined || !Number.isFinite(value)) return fallback;
  return Math.max(0, value);
}

function sanitizeCount(value: number): number {
  if (!Number.isFinite(value)) return 0;
  return Math.max(0, Math.floor(value));
}

export function computeVirtualSyncThreshold(stride: number, overscan: number): number {
  const safeOverscan = Number.isFinite(overscan) ? Math.max(0, Math.floor(overscan)) : 0;
  if (safeOverscan === 0) return 16;
  const safeStride = sanitizeNonNegative(stride);
  const raw = safeOverscan * safeStride * 0.4;
  const upper = Math.max(24, safeOverscan * safeStride * 0.5);
  return Math.max(16, Math.min(upper, raw));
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

function buildPrefixOffsets(
  count: number,
  heightOf: (index: number) => number,
  gap: number,
): Float64Array {
  const offsets = new Float64Array(count + 1);
  let acc = 0;
  for (let i = 0; i < count; i++) {
    offsets[i] = acc;
    const h = sanitizeNonNegative(heightOf(i));
    acc += h + (i + 1 < count ? gap : 0);
  }
  offsets[count] = acc;
  return offsets;
}

function computeWindowFromOffsets(
  offsets: Float64Array,
  count: number,
  rawScrollTop: number,
  rawViewportHeight: number,
  gap: number,
  overscan: number,
): VirtualWindow {
  if (count <= 0) {
    return {
      startIndex: 0,
      endIndex: 0,
      topSpacer: 0,
      bottomSpacer: 0,
      totalHeight: 0,
    };
  }

  const totalHeight = offsets[count]!;
  const vpH = sanitizeNonNegative(rawViewportHeight);
  const maxScroll = Math.max(0, totalHeight - vpH);
  const scroll = Math.min(sanitizeNonNegative(rawScrollTop), maxScroll);
  const scrollEnd = scroll + vpH;

  // Binary search for first index i whose bottom > scroll.
  let lo = 0;
  let hi = count;
  while (lo < hi) {
    const mid = (lo + hi) >>> 1;
    const bottomMid = mid + 1 < count ? offsets[mid + 1]! - gap : totalHeight;
    if (bottomMid > scroll) {
      hi = mid;
    } else {
      lo = mid + 1;
    }
  }
  const firstVisible = Math.min(count, lo);

  // Binary search for first index i whose top >= scrollEnd.
  lo = firstVisible;
  hi = count;
  while (lo < hi) {
    const mid = (lo + hi) >>> 1;
    if (offsets[mid]! < scrollEnd) {
      lo = mid + 1;
    } else {
      hi = mid;
    }
  }
  const visibleEnd = Math.min(count, Math.max(firstVisible, lo));

  const startIndex = Math.max(0, firstVisible - overscan);
  const endIndex = Math.min(count, visibleEnd + overscan);
  const topSpacer = offsets[startIndex]!;

  let bottomSpacer = 0;
  if (endIndex > startIndex) {
    const renderedBottom = endIndex < count ? offsets[endIndex]! - gap : totalHeight;
    bottomSpacer = Math.max(0, totalHeight - renderedBottom);
  } else {
    bottomSpacer = Math.max(0, totalHeight - topSpacer);
  }

  return {
    startIndex,
    endIndex,
    topSpacer,
    bottomSpacer,
    totalHeight,
  };
}

export function computeLinearWindow(opts: ComputeLinearWindowOptions): VirtualWindow {
  const count = sanitizeCount(opts.itemCount);
  if (count === 0) {
    return {
      startIndex: 0,
      endIndex: 0,
      topSpacer: 0,
      bottomSpacer: 0,
      totalHeight: 0,
    };
  }

  const gap = sanitizeNonNegative(opts.gap);
  const overscan =
    opts.overscan !== undefined && Number.isFinite(opts.overscan)
      ? Math.max(0, Math.floor(opts.overscan))
      : DEFAULT_OVERSCAN;
  const vpH = sanitizeNonNegative(opts.viewportHeight);

  if (typeof opts.itemHeight === 'function') {
    const offsets = buildPrefixOffsets(count, opts.itemHeight, gap);
    return computeWindowFromOffsets(offsets, count, opts.scrollTop, vpH, gap, overscan);
  }

  const h = sanitizeNonNegative(opts.itemHeight);
  const stride = h + gap;
  const totalHeight = count * h + Math.max(0, count - 1) * gap;

  if (stride <= 0) {
    const endIndex = Math.min(count, overscan * 2 + 1);
    return {
      startIndex: 0,
      endIndex,
      topSpacer: 0,
      bottomSpacer: 0,
      totalHeight: 0,
    };
  }

  const maxScroll = Math.max(0, totalHeight - vpH);
  const scroll = Math.min(sanitizeNonNegative(opts.scrollTop), maxScroll);
  const scrollEnd = scroll + vpH;

  const firstVisible = scroll < h ? 0 : Math.min(count, Math.floor((scroll - h) / stride) + 1);
  const visibleEnd =
    scrollEnd <= 0 ? 0 : Math.min(count, Math.max(firstVisible, Math.ceil(scrollEnd / stride)));

  const startIndex = Math.max(0, firstVisible - overscan);
  const endIndex = Math.min(count, visibleEnd + overscan);
  const topSpacer = startIndex * stride;

  let bottomSpacer = 0;
  if (endIndex > startIndex) {
    const visibleCount = endIndex - startIndex;
    const visibleHeight = visibleCount * h + Math.max(0, visibleCount - 1) * gap;
    bottomSpacer = Math.max(0, totalHeight - topSpacer - visibleHeight);
  } else {
    bottomSpacer = Math.max(0, totalHeight - topSpacer);
  }

  return {
    startIndex,
    endIndex,
    topSpacer,
    bottomSpacer,
    totalHeight,
  };
}

function equalVirtualWindow(a: VirtualWindow, b: VirtualWindow): boolean {
  return (
    a.startIndex === b.startIndex &&
    a.endIndex === b.endIndex &&
    a.topSpacer === b.topSpacer &&
    a.bottomSpacer === b.bottomSpacer &&
    a.totalHeight === b.totalHeight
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

export function VirtualList<T>(scope: Scope, props: VirtualListProps<T>): LimChild {
  const extScroll = props.externalScroll;
  const initialY = sanitizeNonNegative(props.initialOffset);
  const overscan =
    props.overscan !== undefined && Number.isFinite(props.overscan)
      ? Math.max(0, Math.floor(props.overscan))
      : DEFAULT_OVERSCAN;
  const endReachedThreshold = sanitizeNonNegative(
    props.endReachedThreshold,
    DEFAULT_END_REACHED_THRESHOLD,
  );

  const offsetSig = signal(initialY);
  const headerHeightSig = signal(0);
  const measuredVersionSig = signal(0);
  const measuredHeights = new Map<string | number, number>();
  let lastMeasuredWidth: number | null = null;
  let unobserveHeader: (() => void) | null = null;
  let nativeCtrl: ScrollControllerHandle | null = null;
  let detachScrollObserver: (() => void) | null = null;
  let nativeMaxOffsetY: number | null = null;
  let hasLiveNativeScroll = false;
  let notifiedController = false;
  let endReachedFired = false;

  const resolvedGap = computed(() => sanitizeNonNegative(resolveMaybeProp(props.gap)));
  const paddingTopAcc = computed(() => extractPaddingTop(resolveMaybeProp(props.padding)));
  const externalTopAcc = computed(() =>
    extScroll !== undefined ? sanitizeNonNegative(extScroll.contentTopOffset()) : 0,
  );
  const effectiveViewportHeight = computed(() =>
    sanitizeNonNegative(
      extScroll !== undefined ? extScroll.viewportHeight() : props.viewportHeight(),
    ),
  );
  const listOriginY = computed(() => externalTopAcc() + paddingTopAcc() + headerHeightSig());

  const usesFixedHeight =
    props.fixedItemHeight !== undefined ||
    (props.itemHeightOf === undefined && typeof props.itemHeight !== 'function');

  const fixedHeightAcc: Accessor<number> | null = usesFixedHeight
    ? computed(() => {
        if (props.fixedItemHeight !== undefined) {
          return sanitizeNonNegative(
            typeof props.fixedItemHeight === 'function'
              ? props.fixedItemHeight()
              : props.fixedItemHeight,
          );
        }
        return sanitizeNonNegative(
          typeof props.itemHeight === 'number' ? props.itemHeight : undefined,
        );
      })
    : null;

  const variableHeightFn = usesFixedHeight
    ? null
    : (props.itemHeightOf ?? (props.itemHeight as (item: T, index: number) => number));

  const variableOffsets =
    variableHeightFn !== null
      ? computed(() => {
          measuredVersionSig();
          const list = props.items();
          return buildPrefixOffsets(
            list.length,
            (idx) => {
              const item = list[idx]!;
              const measured = measuredHeights.get(props.keyOf(item, idx));
              return measured !== undefined ? measured : variableHeightFn(item, idx);
            },
            resolvedGap(),
          );
        })
      : null;

  const estimatedStride = computed(() => {
    const gap = resolvedGap();
    if (fixedHeightAcc !== null) {
      return fixedHeightAcc() + gap;
    }
    if (variableOffsets !== null) {
      const offsets = variableOffsets();
      const count = offsets.length - 1;
      if (count > 0) {
        const total = offsets[count]!;
        if (total > 0) {
          return (total + gap) / count;
        }
      }
    }
    return DEFAULT_VARIABLE_ITEM_HEIGHT + gap;
  });

  const syncThresholdAcc = computed(() => computeVirtualSyncThreshold(estimatedStride(), overscan));

  const windowAcc = computed<VirtualWindow>((prev) => {
    const list = props.items();
    const gap = resolvedGap();
    const vpH = effectiveViewportHeight();
    const scrollTop = offsetSig();
    const originY = listOriginY();
    const localScrollTop = Math.max(0, scrollTop - originY);
    const visibleEndInList = Math.max(0, scrollTop + vpH - originY);
    const effectiveVpH = Math.max(0, visibleEndInList - localScrollTop);

    const next =
      variableOffsets !== null
        ? computeWindowFromOffsets(
            variableOffsets(),
            list.length,
            localScrollTop,
            effectiveVpH,
            gap,
            overscan,
          )
        : computeLinearWindow({
            itemCount: list.length,
            scrollTop: localScrollTop,
            viewportHeight: effectiveVpH,
            itemHeight: fixedHeightAcc!(),
            gap,
            overscan,
          });

    if (prev !== undefined && equalVirtualWindow(prev, next)) {
      return prev;
    }
    return next;
  });

  const visibleSlice = computed<readonly VirtualSliceItem<T>[]>(() => {
    const list = props.items();
    const win = windowAcc();
    const start = Math.max(0, Math.min(list.length, win.startIndex));
    const end = Math.max(start, Math.min(list.length, win.endIndex));
    const slice: VirtualSliceItem<T>[] = [];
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

  // Reset end-reached deduplication, stale native maxOffset, and removed measured item keys when items change.
  watch(
    scope,
    () => props.items(),
    (list) => {
      endReachedFired = false;
      nativeMaxOffsetY = null;
      if (variableHeightFn !== null && measuredHeights.size > 0) {
        if (list.length === 0) {
          measuredHeights.clear();
        } else {
          const liveKeys = new Set<string | number>();
          for (let i = 0; i < list.length; i++) {
            liveKeys.add(props.keyOf(list[i]!, i));
          }
          for (const key of measuredHeights.keys()) {
            if (!liveKeys.has(key)) {
              measuredHeights.delete(key);
            }
          }
        }
      }
    },
  );

  // Dynamically adjust native scroll sync threshold when row stride changes.
  watch(scope, syncThresholdAcc, (nextThreshold) => {
    if (extScroll === undefined) {
      nativeCtrl?.setEventThreshold(nextThreshold);
    } else if (nativeCtrl !== null) {
      detachScrollObserver?.();
      detachScrollObserver = nativeCtrl.subscribe(handleScrollEvent, nextThreshold);
    }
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
    if (extScroll !== undefined) {
      const win = untrack(() => windowAcc());
      const vpH = untrack(effectiveViewportHeight);
      const originY = untrack(listOriginY);
      const estimatedRemaining = Math.max(0, originY + win.totalHeight - (y + vpH));
      remaining =
        nativeMaxOffsetY !== null
          ? Math.min(Math.max(0, nativeMaxOffsetY - y), estimatedRemaining)
          : estimatedRemaining;
    } else if (nativeMaxOffsetY !== null) {
      remaining = Math.max(0, nativeMaxOffsetY - y);
    } else {
      const win = untrack(() => windowAcc());
      const vpH = untrack(effectiveViewportHeight);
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

  const notifyOffsetChange = (y: number): void => {
    props.onScrollOffsetChange?.(y);
    extScroll?.onScrollOffsetChange?.(y);
  };

  const syncScrollOffset = (rawY: number): void => {
    hasLiveNativeScroll = false;
    const y = sanitizeNonNegative(rawY);
    const prev = untrack(offsetSig);
    if (y !== prev) {
      offsetSig(y);
      notifyOffsetChange(y);
    }
    checkEndReached(y);
  };

  const handleScrollEvent = (event: ScrollStateEvent): void => {
    hasLiveNativeScroll = true;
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
        notifyOffsetChange(y);
      }
    }
    checkEndReached(y);
  };

  const recordMeasuredItemHeight = (
    key: string | number,
    hintedIndex: number,
    rawWidth: number,
    rawHeight: number,
  ): void => {
    if (variableHeightFn === null || variableOffsets === null) return;
    if (!Number.isFinite(rawHeight) || rawHeight <= 0) return;

    const nextH = rawHeight;
    if (Number.isFinite(rawWidth) && rawWidth > 0) {
      if (lastMeasuredWidth !== null && Math.abs(rawWidth - lastMeasuredWidth) > 1) {
        measuredHeights.clear();
      }
      lastMeasuredWidth = rawWidth;
    }

    const list = untrack(props.items);
    const count = list.length;
    if (count === 0) return;

    let idx = -1;
    if (
      hintedIndex >= 0 &&
      hintedIndex < count &&
      props.keyOf(list[hintedIndex]!, hintedIndex) === key
    ) {
      idx = hintedIndex;
    } else {
      for (let i = 0; i < count; i++) {
        if (props.keyOf(list[i]!, i) === key) {
          idx = i;
          break;
        }
      }
    }
    if (idx < 0) return;

    const prevMeasured = measuredHeights.get(key);
    const prevH =
      prevMeasured !== undefined
        ? prevMeasured
        : sanitizeNonNegative(variableHeightFn(list[idx]!, idx));
    if (Math.abs(nextH - prevH) <= 0.5) return;

    const curScrollY =
      hasLiveNativeScroll && nativeCtrl !== null
        ? sanitizeNonNegative(nativeCtrl.offset()[1])
        : untrack(offsetSig);
    const originY = untrack(listOriginY);
    const localScrollTop = curScrollY - originY;
    let delta = 0;
    if (localScrollTop > 0) {
      const oldOffsets = untrack(variableOffsets);
      const gap = untrack(resolvedGap);
      const totalH = oldOffsets[count]!;
      let lo = 0;
      let hi = count;
      while (lo < hi) {
        const mid = (lo + hi) >>> 1;
        const bottomMid = mid + 1 < count ? oldOffsets[mid + 1]! - gap : totalH;
        if (bottomMid > localScrollTop) {
          hi = mid;
        } else {
          lo = mid + 1;
        }
      }
      const anchorIdx = Math.min(count, lo);
      if (idx < anchorIdx) {
        delta = nextH - prevH;
      }
    }

    measuredHeights.set(key, nextH);
    measuredVersionSig(untrack(measuredVersionSig) + 1);

    if (Math.abs(delta) > 0.5) {
      const nextY = sanitizeNonNegative(curScrollY + delta);
      if (nativeCtrl !== null) {
        const prevNativeY = sanitizeNonNegative(nativeCtrl.offset()[1]);
        nativeCtrl.scrollTo([0, nextY]);
        const afterNativeY = sanitizeNonNegative(nativeCtrl.offset()[1]);
        const appliedY =
          afterNativeY !== prevNativeY || prevNativeY === nextY ? afterNativeY : nextY;
        if (untrack(offsetSig) !== appliedY) {
          offsetSig(appliedY);
          notifyOffsetChange(appliedY);
        }
      } else if (untrack(offsetSig) !== nextY) {
        offsetSig(nextY);
        notifyOffsetChange(nextY);
      }
    }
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
    let itemOffsetInList = 0;
    if (variableOffsets !== null) {
      const offsets = untrack(variableOffsets);
      itemOffsetInList = offsets[clampedIdx] ?? 0;
    } else {
      const h = untrack(fixedHeightAcc!);
      const gap = untrack(resolvedGap);
      itemOffsetInList = clampedIdx * (h + gap);
    }
    scrollToOffset(untrack(listOriginY) + itemOffsetInList, animated);
  };

  const controller: VirtualListController = {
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
    measuredHeights.clear();
    lastMeasuredWidth = null;
    hasLiveNativeScroll = false;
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

  const listChildren: LimChild[] = [
    headerNode,
    Spacer({ height: () => windowAcc().topSpacer }),
    Column(
      scope,
      {
        width: '100%',
        shrink: 0,
        gap: resolvedGap,
      },
      For({
        each: visibleSlice,
        key: (entry) => entry.key,
        children: (itemScope, entry) => {
          const itemAccessor = computed(() => entry().item);
          const indexAccessor = computed(() => entry().index);
          const rendered = props.renderItem(itemScope, itemAccessor, indexAccessor);
          if (variableHeightFn === null) {
            return rendered;
          }
          let unobserveItem: (() => void) | null = null;
          const stopObserving = (): void => {
            unobserveItem?.();
            unobserveItem = null;
          };
          itemScope.onCleanup(stopObserving);
          return LimNode(
            {
              style: fixed(buildHeaderWrapperStyle()),
              visual: fixed({ hit: HitMode.PassThroughSelf }),
              onMountNode: (handle) => {
                stopObserving();
                let registering = true;
                unobserveItem = observeNodeLayout(handle, (box) => {
                  if (registering) return;
                  const cur = untrack(entry);
                  recordMeasuredItemHeight(cur.key, cur.index, box.width, box.height);
                });
                registering = false;
              },
              onUnmountNode: stopObserving,
            },
            rendered,
          );
        },
      }),
    ),
    Spacer({ height: () => windowAcc().bottomSpacer }),
    props.footer !== undefined ? props.footer(scope) : null,
  ];

  if (extScroll !== undefined) {
    const bindExternal = (ctrl: ScrollControllerHandle | null): void => {
      detachScrollObserver?.();
      detachScrollObserver = null;
      nativeCtrl = ctrl;
      nativeMaxOffsetY = null;
      hasLiveNativeScroll = false;
      if (ctrl !== null) {
        const curY = sanitizeNonNegative(ctrl.offset()[1]);
        if (untrack(offsetSig) !== curY) {
          offsetSig(curY);
        }
        const snap = ctrl.state();
        if (snap.content[1] > 0 && Number.isFinite(snap.maxOffset[1])) {
          nativeMaxOffsetY = Math.max(0, snap.maxOffset[1]);
        }
        detachScrollObserver = ctrl.subscribe(handleScrollEvent, untrack(syncThresholdAcc));
        if (!notifiedController) {
          notifiedController = true;
          props.onController?.(controller);
        }
      }
    };

    if (typeof extScroll.controller === 'function') {
      watch(scope, extScroll.controller, bindExternal);
      bindExternal(untrack(extScroll.controller));
    } else {
      bindExternal(extScroll.controller);
    }

    const buildEmbeddedStyle = (): TaffyStyleFull => {
      const t = taffy();
      const st = t.Style.default();
      const extraStyle = readProp(props.style);
      mergeTaffyStyle(st, paddingToContentStyle(resolveMaybeProp(props.padding)));
      mergeTaffyStyle(st, extraStyle);
      st.display = t.Display.Flex;
      st.flexDirection = t.FlexDirection.Column;
      st.flexShrink = 0;
      if (extraStyle?.size?.width === undefined) {
        st.size.width = t.Dimension.percent(1);
      }
      return st;
    };

    const reactiveEmbeddedStyle =
      isReactiveAccessor(props.padding) || isReactiveAccessor(props.style);

    return LimNode(
      {
        style: reactiveEmbeddedStyle ? computed(buildEmbeddedStyle) : fixed(buildEmbeddedStyle()),
        visual: fixed({ hit: HitMode.PassThroughSelf }),
      },
      ...listChildren,
    );
  }

  return ScrollView(
    scope,
    {
      axes: 'vertical',
      width: props.width ?? fixed('100%'),
      height: props.viewportHeight,
      ...(props.primary !== undefined ? { primary: props.primary } : {}),
      ...(props.drawer !== undefined ? { drawer: props.drawer } : {}),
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
    ...listChildren,
  );
}
