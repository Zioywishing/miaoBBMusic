import { afterEach, describe, expect, test } from 'bun:test';
import { ClipScope, HitMode } from '@lim/ui-core';
import type {
  LimCoreGlobal,
  NodeHandle,
  ReactivePictureHandle,
  SlotHandle,
  TaffyStyleFull,
} from '@lim/ui-core';
import {
  LimNode,
  createScope,
  createSlot,
  fixed,
  flushAll,
  flushDeferredDisposals,
  mountLimApp,
  signal,
} from '@lim/signals-runtime';
import { SlotKind } from '@lim/ui-core';
import {
  resetA11yRegistry,
  type LimTextGlobal,
  type ParagraphSpec,
  type PointerDetail,
} from '@lim/signals-widgets';
import { createStrictMockLimCore } from '../../lim/bindings/js/signals-runtime/tests/mockLimCore';
import type { DiscussionProjection } from '../contracts/discussion';
import { CommentListPanel } from '../features/discussion/CommentListPanel';
import { createDiscussionStore } from '../stores/discussion';
import { createTsOverlayStore } from '../stores/overlay';
import { createAppInteractions } from '../native/interactions';
import { observedLayoutCount, syncObservedLayouts } from '../native/layoutMeasure';
import type { LimMediaImageGlobal } from '../native/mediaImage';
import {
  resetMockTweens,
  stepMockTweens,
  type ElasticCreateParams,
  type LimMotionGlobal,
} from '../native/motion';
import {
  clearPrimaryScrolls,
  clearScrollStateListeners,
  createScrollController,
  dispatchScrollStateEvents,
  getPrimaryScrollId,
  setPrimaryScrollReporter,
} from '../native/scroll';
import type {
  LimScrollGlobal,
  PullOverscrollConfig,
  ScrollControllerHandle,
  ScrollStateEvent,
  ScrollStateSnapshot,
  ScrollTransformSpec,
} from '../native/scroll';
import { PullRefreshIndicator } from '../features/videoFeed/PullRefreshIndicator';
import { SCALE } from '../theme/motion';
import { DARK_PALETTE, LIGHT_PALETTE, RADIUS } from '../theme/tokens';
import type { ThemePalette } from '../theme/tokens';
import { ScrollView } from './ScrollView';
import {
  VideoCard,
  computeVideoCardHeight,
  formatDuration,
  formatPlayCount,
  formatPublishDate,
} from './VideoCard';
import type { VideoCardAnchorRect } from './VideoCard';
import { VirtualGrid, computeGridWindow } from './VirtualGrid';
import type { VirtualGridController } from './VirtualGrid';
import { VirtualList, computeLinearWindow, computeVirtualSyncThreshold } from './VirtualList';
import type { VirtualListController } from './VirtualList';

interface TestGlobals {
  __lim_core?: LimCoreGlobal | undefined;
  __lim_scroll?: LimScrollGlobal | undefined;
  __lim_motion?: LimMotionGlobal | undefined;
  __lim_media_image?: LimMediaImageGlobal | undefined;
  __lim_text?: LimTextGlobal | undefined;
}

const g = globalThis as unknown as TestGlobals;

function setupMockCore() {
  const mock = createStrictMockLimCore();
  g.__lim_core = mock.core;
  const root = mock.core.engine.createViewport(0, { width: 1024, height: 768 }, 2.0);
  return { mock, root };
}

function assertZeroLeaks(mock: ReturnType<typeof createStrictMockLimCore>) {
  expect(mock.core.engine.slotCount()).toBe(0);
  expect(mock.liveEffectCount()).toBe(0);
  expect(mock.liveReactiveCount()).toBe(0);
  expect(mock.livePictureCount()).toBe(0);
}

function makePointer(overrides: Partial<PointerDetail> = {}): PointerDetail {
  return {
    pointerId: 1,
    device: 'mouse',
    phase: 'up',
    viewportPos: [160, 120],
    downPos: [160, 120],
    localPos: [40, 30],
    timestampSecs: 1.5,
    shift: false,
    secondary: false,
    ...overrides,
  };
}

function installMockTextCapture() {
  const specsByNode = new Map<NodeHandle, ParagraphSpec>();
  const liveIds = new Set<number>();
  let nextId = 1;

  g.__lim_text = {
    bindParagraph(node, spec) {
      const id = nextId++;
      liveIds.add(id);
      specsByNode.set(node, spec);
      const picture = g.__lim_core!.skia.recordPicture([]) as unknown as ReactivePictureHandle;
      return { id, picture, width: Math.max(24, spec.text.length * 8), height: 18 };
    },
    updateParagraph(_id, node, spec) {
      specsByNode.set(node, spec);
      const picture = g.__lim_core!.skia.recordPicture([]) as unknown as ReactivePictureHandle;
      return { picture, width: Math.max(24, spec.text.length * 8), height: 18 };
    },
    destroyParagraph(id, node) {
      liveIds.delete(id);
      if (node !== undefined) {
        specsByNode.delete(node);
      }
    },
  };

  return { specsByNode, liveIds };
}

function installMockMediaCapture() {
  const liveIds = new Set<number>();
  const boundKeys: string[] = [];
  let nextId = 1;

  g.__lim_media_image = {
    bind(_node, key) {
      const id = nextId++;
      liveIds.add(id);
      boundKeys.push(key);
      const picture = g.__lim_core!.skia.recordPicture([]) as unknown as ReactivePictureHandle;
      return { id, picture };
    },
    update() {
      return true;
    },
    unbind(id) {
      return liveIds.delete(id);
    },
  };

  return { liveIds, boundKeys };
}

function installMockMotionCapture() {
  const events: string[] = [];
  const liveElastics = new Set<number>();
  const liveTweens = new Set<number>();
  let nextId = 1;
  let nextRunId = 1;

  g.__lim_motion = {
    createSpring() {
      return nextId++;
    },
    setSpringTarget() {},
    snapSpring() {},
    impulseSpring() {},
    destroySpring() {},
    createLiquidLens() {
      return nextId++;
    },
    setLensTarget() {},
    snapLens() {},
    impulseLens() {},
    destroyLiquidLens() {},
    createHero() {
      return nextId++;
    },
    setHeroState() {},
    impulseHero() {},
    destroyHero() {},
    createElastic(_mat, _energy, params: ElasticCreateParams) {
      const id = nextId++;
      liveElastics.add(id);
      events.push(`create:${id}:${params.pivotX ?? 0},${params.pivotY ?? 0}`);
      return id;
    },
    setElasticTarget(id, sx, sy, tx, ty) {
      events.push(`target:${id}:${sx},${sy},${tx},${ty}`);
    },
    impulseElastic() {},
    snapElastic(id, sx, sy, tx, ty) {
      events.push(`snap:${id}:${sx},${sy},${tx},${ty}`);
    },
    destroyElastic(id) {
      liveElastics.delete(id);
      events.push(`destroy:${id}`);
    },
    createScalarTween() {
      const id = nextId++;
      liveTweens.add(id);
      return id;
    },
    startScalarTween() {
      return nextRunId++;
    },
    snapScalarTween() {},
    createMatrixTween(_slot, params) {
      const id = nextId++;
      liveTweens.add(id);
      liveElastics.add(id);
      events.push(`create:${id}:${params?.pivot?.[0] ?? 0},${params?.pivot?.[1] ?? 0}`);
      return id;
    },
    startMatrixTween(id, target) {
      events.push(`target:${id}:${target[0]},${target[1]},${target[2]},${target[3]}`);
      return nextRunId++;
    },
    snapMatrixTween(id, value) {
      events.push(`snap:${id}:${value[0]},${value[1]},${value[2]},${value[3]}`);
    },
    setMatrixTweenPivot() {},
    cancelTween() {},
    destroyTween(id) {
      liveTweens.delete(id);
      liveElastics.delete(id);
      events.push(`destroy:${id}`);
    },
    createClock() {
      return nextId++;
    },
    setClockRunning() {},
    destroyClock() {},
    isActive() {
      return false;
    },
    hasActiveAnimations() {
      return false;
    },
  };

  return { events, liveElastics, liveTweens };
}

function installMockScrollCapture() {
  const calls: string[] = [];
  const liveIds = new Set<number>();
  let nextId = 1;
  let storedOffset: readonly [number, number] = [0, 0];

  g.__lim_scroll = {
    create(_slot, cfg) {
      const id = nextId++;
      liveIds.add(id);
      storedOffset = cfg?.initialOffset ?? [0, 0];
      calls.push(`create:${id}`);
      return id;
    },
    setBounds() {},
    scrollTo(id, offset) {
      storedOffset = offset;
      calls.push(`scrollTo:${id}:${offset[0]},${offset[1]}`);
    },
    animateTo(id, target) {
      storedOffset = target;
      calls.push(`animateTo:${id}:${target[0]},${target[1]}`);
    },
    cancel(id) {
      calls.push(`cancel:${id}`);
    },
    offset() {
      return storedOffset;
    },
    destroy(id) {
      liveIds.delete(id);
      calls.push(`destroy:${id}`);
    },
  };

  return { calls, liveIds };
}

interface NativeScrollMockRecord {
  offset: readonly [number, number];
  targetOffset: readonly [number, number];
  viewport: readonly [number, number];
  content: readonly [number, number];
  maxOffset: readonly [number, number];
  active: boolean;
  dragging: boolean;
  animating: boolean;
  hasBounds: boolean;
}

function installNativeScrollEventMock() {
  const records = new Map<number, NativeScrollMockRecord>();
  const subscribedThresholds = new Map<number, number>();
  const subscribeCalls: Array<{ readonly id: number; readonly threshold: number }> = [];
  const thresholdCalls: Array<{ readonly id: number; readonly threshold: number }> = [];
  const unsubscribeCalls: number[] = [];
  const animateCalls: Array<{
    readonly id: number;
    readonly target: readonly [number, number];
    readonly stiffness: number;
    readonly damping: number;
  }> = [];
  const scrollToCalls: Array<{ readonly id: number; readonly offset: readonly [number, number] }> =
    [];
  let nextId = 1;

  g.__lim_scroll = {
    create(_slot, cfg) {
      const id = nextId++;
      const initial: readonly [number, number] = cfg?.initialOffset
        ? [cfg.initialOffset[0], cfg.initialOffset[1]]
        : [0, 0];
      records.set(id, {
        offset: initial,
        targetOffset: initial,
        viewport: [0, 0],
        content: [0, 0],
        maxOffset: [0, 0],
        active: false,
        dragging: false,
        animating: false,
        hasBounds: false,
      });
      return id;
    },
    setBounds(id, viewport, content) {
      const rec = records.get(id);
      if (!rec) return;
      rec.hasBounds = true;
      rec.viewport = [viewport[0], viewport[1]];
      rec.content = [content[0], content[1]];
      rec.maxOffset = [
        Math.max(0, content[0] - viewport[0]),
        Math.max(0, content[1] - viewport[1]),
      ];
      rec.offset = [
        Math.max(0, Math.min(rec.maxOffset[0], rec.offset[0])),
        Math.max(0, Math.min(rec.maxOffset[1], rec.offset[1])),
      ];
      rec.targetOffset = rec.offset;
    },
    scrollTo(id, offset) {
      scrollToCalls.push({ id, offset: [offset[0], offset[1]] });
      const rec = records.get(id);
      if (!rec) return;
      const clampedX = rec.hasBounds
        ? Math.max(0, Math.min(rec.maxOffset[0], offset[0]))
        : Math.max(0, offset[0]);
      const clampedY = rec.hasBounds
        ? Math.max(0, Math.min(rec.maxOffset[1], offset[1]))
        : Math.max(0, offset[1]);
      rec.offset = [clampedX, clampedY];
      rec.targetOffset = [clampedX, clampedY];
      rec.active = false;
      rec.animating = false;
    },
    animateTo(id, target, stiffness, damping) {
      // Faithfully models Rust ScrollStore: starts spring toward target WITHOUT jumping offset!
      animateCalls.push({ id, target: [target[0], target[1]], stiffness, damping });
      const rec = records.get(id);
      if (!rec) return;
      rec.targetOffset = [target[0], target[1]];
      rec.active = true;
      rec.animating = true;
    },
    cancel(id) {
      const rec = records.get(id);
      if (!rec) return;
      rec.targetOffset = rec.offset;
      rec.active = false;
      rec.dragging = false;
      rec.animating = false;
    },
    offset(id) {
      return records.get(id)?.offset ?? [0, 0];
    },
    subscribe(id, threshold) {
      const t = threshold ?? 0;
      subscribedThresholds.set(id, t);
      subscribeCalls.push({ id, threshold: t });
    },
    unsubscribe(id) {
      subscribedThresholds.delete(id);
      unsubscribeCalls.push(id);
    },
    setEventThreshold(id, threshold) {
      subscribedThresholds.set(id, threshold);
      thresholdCalls.push({ id, threshold });
    },
    state(id): ScrollStateSnapshot {
      const rec = records.get(id);
      if (!rec) {
        return {
          offset: [0, 0],
          targetOffset: [0, 0],
          viewport: [0, 0],
          content: [0, 0],
          maxOffset: [0, 0],
          active: false,
          dragging: false,
          animating: false,
        };
      }
      return {
        offset: rec.offset,
        targetOffset: rec.targetOffset,
        viewport: rec.viewport,
        content: rec.content,
        maxOffset: rec.maxOffset,
        active: rec.active,
        dragging: rec.dragging,
        animating: rec.animating,
      };
    },
    drainEvents() {
      return [];
    },
    destroy(id) {
      records.delete(id);
      subscribedThresholds.delete(id);
    },
  };

  const emitEvent = (
    id: number,
    overrides: Partial<Omit<ScrollStateEvent, 'id'>> & {
      readonly offset: readonly [number, number];
      readonly reason: ScrollStateEvent['reason'];
    },
  ): void => {
    const rec = records.get(id);
    const viewport = overrides.viewport ?? rec?.viewport ?? [0, 0];
    const content = overrides.content ?? rec?.content ?? [0, 0];
    const maxOffset =
      overrides.maxOffset ??
      (content[1] > 0 || content[0] > 0
        ? [Math.max(0, content[0] - viewport[0]), Math.max(0, content[1] - viewport[1])]
        : (rec?.maxOffset ?? [0, 0]));
    const targetOffset = overrides.targetOffset ?? rec?.targetOffset ?? overrides.offset;
    const active = overrides.active ?? false;
    const settled = overrides.settled ?? !active;

    if (rec) {
      rec.offset = [overrides.offset[0], overrides.offset[1]];
      rec.targetOffset = [targetOffset[0], targetOffset[1]];
      rec.viewport = [viewport[0], viewport[1]];
      rec.content = [content[0], content[1]];
      rec.maxOffset = [maxOffset[0], maxOffset[1]];
      rec.active = active;
      rec.dragging = overrides.reason === 'drag' ? active : false;
      rec.animating = overrides.reason === 'animation' ? active : false;
    }

    dispatchScrollStateEvents([
      {
        id,
        offset: [overrides.offset[0], overrides.offset[1]],
        targetOffset: [targetOffset[0], targetOffset[1]],
        viewport: [viewport[0], viewport[1]],
        content: [content[0], content[1]],
        maxOffset: [maxOffset[0], maxOffset[1]],
        reason: overrides.reason,
        active,
        settled,
      },
    ]);
  };

  return {
    records,
    subscribedThresholds,
    subscribeCalls,
    thresholdCalls,
    unsubscribeCalls,
    animateCalls,
    scrollToCalls,
    emitEvent,
  };
}

afterEach(() => {
  resetA11yRegistry();
  clearScrollStateListeners();
  clearPrimaryScrolls();
  setPrimaryScrollReporter(null);
  resetMockTweens();
  g.__lim_scroll = undefined;
  g.__lim_motion = undefined;
  g.__lim_media_image = undefined;
  g.__lim_text = undefined;
  g.__lim_core = undefined;
});

describe('VirtualList', () => {
  test('computeLinearWindow handles empty, fixed O(1), and variable prefix-sum windows with exact spacers', () => {
    expect(
      computeLinearWindow({
        itemCount: 0,
        scrollTop: 0,
        viewportHeight: 600,
        itemHeight: 80,
      }),
    ).toEqual({
      startIndex: 0,
      endIndex: 0,
      topSpacer: 0,
      bottomSpacer: 0,
      totalHeight: 0,
    });

    // Fixed height with gap: 2000 items * 70 + 1999 * 10 = 159990
    const fixedWin = computeLinearWindow({
      itemCount: 2000,
      scrollTop: 8000,
      viewportHeight: 640,
      itemHeight: 70,
      gap: 10,
      overscan: 2,
    });
    expect(fixedWin.totalHeight).toBe(2000 * 70 + 1999 * 10);
    expect(fixedWin.startIndex).toBe(98);
    expect(fixedWin.endIndex).toBe(110);
    const fixedVisCount = fixedWin.endIndex - fixedWin.startIndex;
    const fixedVisHeight = fixedVisCount * 70 + (fixedVisCount - 1) * 10;
    expect(fixedWin.topSpacer + fixedVisHeight + fixedWin.bottomSpacer).toBe(fixedWin.totalHeight);

    // Variable height with prefix sums + binary search
    const heights = [100, 150, 80, 200, 60, 120, 90, 180, 110, 140];
    const gap = 12;
    const expectedTotal = heights.reduce((a, b) => a + b, 0) + (heights.length - 1) * gap;
    const varWin = computeLinearWindow({
      itemCount: heights.length,
      scrollTop: 300,
      viewportHeight: 260,
      itemHeight: (i) => heights[i]!,
      gap,
      overscan: 1,
    });
    expect(varWin.totalHeight).toBe(expectedTotal);
    const varSliceHeights = heights.slice(varWin.startIndex, varWin.endIndex);
    const varVisHeight =
      varSliceHeights.reduce((a, b) => a + b, 0) + Math.max(0, varSliceHeights.length - 1) * gap;
    expect(varWin.topSpacer + varVisHeight + varWin.bottomSpacer).toBe(varWin.totalHeight);
    expect(varWin.startIndex).toBeLessThanOrEqual(2);
    expect(varWin.endIndex).toBeGreaterThanOrEqual(5);
  });

  test('mounts only viewport slice + overscan for 2,000 items, disposes scrolled-out Scopes, handles scrollToIndex and onEndReached', () => {
    const { mock, root } = setupMockCore();
    const scrollCapture = installMockScrollCapture();
    const t = mock.core.taffy;

    const totalItems = 2000;
    const itemsSig = signal(
      Array.from({ length: totalItems }, (_, i) => ({ id: `row-${i}`, label: `Item ${i}` })),
    );
    const vpHeight = signal(600);
    const mountedKeys = new Set<string>();
    const disposedKeys: string[] = [];
    const offsetChanges: number[] = [];
    let endReachedCalls = 0;
    let listCtrl: VirtualListController | null = null;

    const app = mountLimApp(
      (s) =>
        VirtualList(s, {
          items: itemsSig,
          keyOf: (item) => item.id,
          itemHeight: 80,
          gap: 10,
          overscan: 2,
          padding: { top: 12, bottom: 24, left: 16, right: 16 },
          viewportHeight: vpHeight,
          endReachedThreshold: 420,
          onEndReached: () => {
            endReachedCalls++;
          },
          onScrollOffsetChange: (y) => {
            offsetChanges.push(y);
          },
          onController: (ctrl) => {
            listCtrl = ctrl;
          },
          header: () =>
            LimNode({
              style: fixed({ size: { height: t.Dimension.length(40) } }),
            }),
          footer: () =>
            LimNode({
              style: fixed({ size: { height: t.Dimension.length(32) } }),
            }),
          renderItem: (itemScope, item, index) => {
            const key = item().id;
            mountedKeys.add(key);
            itemScope.onCleanup(() => {
              mountedKeys.delete(key);
              disposedKeys.push(key);
            });
            return LimNode({
              style: () => ({
                size: {
                  width: t.Dimension.percent(1),
                  height: t.Dimension.length(80),
                },
                flexShrink: 0,
              }),
              visual: fixed({ hit: HitMode.IgnoreSubtree }),
              onMountNode: () => {
                // Touch index accessor to verify global index mapping.
                expect(index()).toBeGreaterThanOrEqual(0);
              },
            });
          },
        }),
      { viewport: 0, root },
    );

    expect(listCtrl).not.toBeNull();
    const ctrl = listCtrl!;
    expect(ctrl.nativeController()?.id).toBe(1);

    // Must mount ONLY viewport slice + overscan, never all 2,000 items.
    // listOriginY = paddingTop (12) + mockLimCore default header layout height (100) = 112.
    // effectiveVpH = 600 - 112 = 488 -> ceil(488/90) = 6 visible + 2 overscan = 8.
    const initialWin = ctrl.window();
    expect(initialWin.startIndex).toBe(0);
    expect(initialWin.endIndex).toBe(8);
    expect(mountedKeys.size).toBe(8);
    expect(mountedKeys.size).toBeLessThan(30);

    // Verify ScrollView content retained flexShrink: 0 alongside padding.
    const scrollNode = mock.core.engine.children(root)[0]!;
    const contentNode = mock.core.engine.children(scrollNode)[0]!;
    const contentStyle = mock.getNodeStyle(contentNode) as TaffyStyleFull;
    expect(contentStyle.flexShrink).toBe(0);
    expect(contentStyle.padding.left).toEqual(t.LengthPercentage.length(16));
    expect(contentStyle.padding.top).toEqual(t.LengthPercentage.length(12));

    // Scroll far down -> old Scopes are cleanly disposed, only new slice remains mounted.
    ctrl.syncScrollOffset(9000);
    flushAll();
    expect(offsetChanges).toEqual([9000]);
    expect(disposedKeys).toHaveLength(8);
    expect(disposedKeys).toContain('row-0');
    expect(disposedKeys).toContain('row-7');
    expect(mountedKeys.has('row-0')).toBe(false);
    expect(mountedKeys.has('row-100')).toBe(true);
    expect(mountedKeys.size).toBe(ctrl.window().endIndex - ctrl.window().startIndex);
    expect(endReachedCalls).toBe(0);

    // scrollToIndex includes listOriginY (paddingTop 12 + header 100 = 112).
    const expectedIdx500Y = 112 + 500 * 90;
    ctrl.scrollToIndex(500, true);
    flushAll();
    expect(scrollCapture.calls).toContain(`animateTo:1:0,${expectedIdx500Y}`);
    expect(ctrl.offsetY()).toBe(expectedIdx500Y);
    expect(mountedKeys.has('row-500')).toBe(true);

    // Scroll near bottom -> triggers deduplicated onEndReached once.
    const nearBottom = ctrl.window().totalHeight - vpHeight() - 200;
    ctrl.syncScrollOffset(nearBottom);
    ctrl.syncScrollOffset(nearBottom + 50);
    ctrl.syncScrollOffset(nearBottom + 100);
    expect(endReachedCalls).toBe(1);

    // Scrolling back above threshold re-arms onEndReached.
    ctrl.syncScrollOffset(nearBottom - 1000);
    ctrl.syncScrollOffset(nearBottom + 20);
    expect(endReachedCalls).toBe(2);

    // Appending items re-arms onEndReached.
    itemsSig([...itemsSig(), { id: 'row-2000', label: 'Item 2000' }]);
    flushAll();
    ctrl.syncScrollOffset(ctrl.window().totalHeight - vpHeight() - 100);
    expect(endReachedCalls).toBe(3);

    app.unmount();
    flushDeferredDisposals();
    expect(mountedKeys.size).toBe(0);
    expect(scrollCapture.liveIds.size).toBe(0);
    expect(ctrl.nativeController()).toBeNull();
    assertZeroLeaks(mock);
  });

  test('supports variable-height items with accurate spacers and scrollToIndex', () => {
    const { mock, root } = setupMockCore();
    const t = mock.core.taffy;

    const items = signal(
      Array.from({ length: 120 }, (_, i) => ({
        id: i,
        height: 50 + (i % 4) * 30, // 50, 80, 110, 140
      })),
    );
    const vpHeight = signal(400);
    const seenIndices = new Map<number, number>();
    let ctrl: VirtualListController | null = null;

    const app = mountLimApp(
      (s) =>
        VirtualList(s, {
          items,
          keyOf: (item) => item.id,
          itemHeight: (item) => item.height,
          gap: 8,
          overscan: 1,
          viewportHeight: vpHeight,
          onController: (c) => {
            ctrl = c;
          },
          renderItem: (itemScope, item, index) => {
            seenIndices.set(item().id, index());
            itemScope.onCleanup(() => {
              seenIndices.delete(item().id);
            });
            return LimNode({
              style: () => ({
                size: {
                  width: t.Dimension.percent(1),
                  height: t.Dimension.length(item().height),
                },
                flexShrink: 0,
              }),
            });
          },
        }),
      { viewport: 0, root },
    );

    const listCtrl = ctrl!;
    const expectedIdx40Offset = items()
      .slice(0, 40)
      .reduce((acc, item) => acc + item.height + 8, 0);

    listCtrl.scrollToIndex(40);
    flushAll();
    expect(listCtrl.offsetY()).toBe(expectedIdx40Offset);
    expect(seenIndices.get(40)).toBe(40);
    expect(seenIndices.size).toBeLessThan(15);

    const win = listCtrl.window();
    const slice = items().slice(win.startIndex, win.endIndex);
    const sliceH =
      slice.reduce((acc, it) => acc + it.height, 0) + Math.max(0, slice.length - 1) * 8;
    expect(win.topSpacer + sliceH + win.bottomSpacer).toBe(win.totalHeight);

    app.unmount();
    flushDeferredDisposals();
    expect(seenIndices.size).toBe(0);
    assertZeroLeaks(mock);
  });
});

describe('VirtualGrid', () => {
  test('computeGridWindow computes row/item ranges and exact spacer totals across column counts', () => {
    expect(
      computeGridWindow({
        itemCount: 0,
        columns: 4,
        scrollTop: 0,
        viewportHeight: 800,
        rowHeight: 220,
        rowGap: 20,
      }),
    ).toEqual({
      startRow: 0,
      endRow: 0,
      startIndex: 0,
      endIndex: 0,
      topSpacer: 0,
      bottomSpacer: 0,
      totalHeight: 0,
      totalRows: 0,
    });

    // 1000 items, 4 cols -> 250 rows, rowHeight 220, rowGap 20 -> totalHeight = 250*220 + 249*20 = 59980
    const win = computeGridWindow({
      itemCount: 1000,
      columns: 4,
      scrollTop: 4800,
      viewportHeight: 720,
      rowHeight: 220,
      rowGap: 20,
      overscanRows: 1,
    });
    expect(win.totalRows).toBe(250);
    expect(win.totalHeight).toBe(250 * 220 + 249 * 20);
    expect(win.startRow).toBe(19);
    expect(win.endRow).toBe(24);
    expect(win.startIndex).toBe(76);
    expect(win.endIndex).toBe(96);
    const visRows = win.endRow - win.startRow;
    const visHeight = visRows * 220 + (visRows - 1) * 20;
    expect(win.topSpacer + visHeight + win.bottomSpacer).toBe(win.totalHeight);
  });

  test('mounts 1,000 items via Taffy Display.Grid across 2/4/5 columns, slices by row, supports header/footer, and releases Scopes cleanly', () => {
    const { mock, root } = setupMockCore();
    const scrollCapture = installMockScrollCapture();
    const t = mock.core.taffy;

    const itemsSig = signal(Array.from({ length: 1000 }, (_, i) => ({ id: `vid-${i}`, idx: i })));
    const columnsSig = signal(2);
    const rowHeightSig = signal(220);
    const vpHeightSig = signal(680);
    const mounted = new Set<string>();
    const disposed: string[] = [];
    let endReachedCount = 0;
    let gridCtrl: VirtualGridController | null = null;

    const app = mountLimApp(
      (s) =>
        VirtualGrid(s, {
          items: itemsSig,
          keyOf: (item) => item.id,
          columns: columnsSig,
          rowHeight: rowHeightSig,
          viewportHeight: vpHeightSig,
          columnGap: 16,
          rowGap: 20,
          overscanRows: 1,
          padding: { left: 24, right: 24, top: 16, bottom: 24 },
          onEndReached: () => {
            endReachedCount++;
          },
          onController: (ctrl) => {
            gridCtrl = ctrl;
          },
          header: () =>
            LimNode({
              style: fixed({ size: { height: t.Dimension.length(48) } }),
            }),
          footer: () =>
            LimNode({
              style: fixed({ size: { height: t.Dimension.length(40) } }),
            }),
          renderItem: (itemScope, item) => {
            const id = item().id;
            mounted.add(id);
            itemScope.onCleanup(() => {
              mounted.delete(id);
              disposed.push(id);
            });
            return LimNode({
              style: () => ({
                size: { width: t.Dimension.percent(1), height: t.Dimension.length(rowHeightSig()) },
              }),
            });
          },
        }),
      { viewport: 0, root },
    );

    const ctrl = gridCtrl!;
    const scrollNode = mock.core.engine.children(root)[0]!;
    const contentNode = mock.core.engine.children(scrollNode)[0]!;
    // Children inside ScrollView content: [header, topSpacer, Grid, bottomSpacer, footer]
    const contentChildren = mock.core.engine.children(contentNode);
    expect(contentChildren).toHaveLength(5);
    const gridNode = contentChildren[2]!;
    const gridStyle2 = mock.getNodeStyle(gridNode) as TaffyStyleFull;
    expect(gridStyle2.display).toBe(t.Display.Grid);
    expect(gridStyle2.gridTemplateColumns).toHaveLength(2);
    expect(gridStyle2.gap.width).toEqual(t.LengthPercentage.length(16));
    expect(gridStyle2.gap.height).toEqual(t.LengthPercentage.length(20));

    // Only visible rows + overscan mounted (ceil(680/240)=3 + 1 = 4 rows * 2 cols = 8 items).
    expect(mounted.size).toBe(8);
    expect(mounted.size).toBeLessThan(30);

    // Switch to 4 columns -> Taffy Display.Grid tracks and mounted slice update reactively.
    columnsSig(4);
    flushAll();
    expect((mock.getNodeStyle(gridNode) as TaffyStyleFull).gridTemplateColumns).toHaveLength(4);
    expect(ctrl.window().totalRows).toBe(250);
    expect(mounted.size).toBe(16);

    // Switch to 5 columns -> 200 total rows, 4 rows * 5 cols = 20 items mounted.
    columnsSig(5);
    flushAll();
    expect((mock.getNodeStyle(gridNode) as TaffyStyleFull).gridTemplateColumns).toHaveLength(5);
    expect(ctrl.window().totalRows).toBe(200);
    expect(mounted.size).toBe(20);

    // Jump to item 500 -> row 100 in 5-col grid + listOriginY (paddingTop 16 + header 100 = 116).
    ctrl.scrollToIndex(500);
    flushAll();
    expect(ctrl.offsetY()).toBe(116 + 100 * 240);
    expect(mounted.has('vid-0')).toBe(false);
    expect(mounted.has('vid-500')).toBe(true);
    expect(disposed).toContain('vid-0');

    // Reach bottom -> triggers onEndReached cleanly.
    ctrl.syncScrollOffset(ctrl.window().totalHeight - vpHeightSig() - 100);
    ctrl.syncScrollOffset(ctrl.window().totalHeight - vpHeightSig() - 50);
    expect(endReachedCount).toBe(1);

    app.unmount();
    flushDeferredDisposals();
    expect(mounted.size).toBe(0);
    expect(scrollCapture.liveIds.size).toBe(0);
    assertZeroLeaks(mock);
  });
});

describe('VideoCard formatters and component', () => {
  test('formats play counts, durations, local-year publish dates, and 16:9 card heights accurately', () => {
    expect(formatPlayCount(null)).toBe('');
    expect(formatPlayCount(undefined)).toBe('');
    expect(formatPlayCount(-5)).toBe('');
    expect(formatPlayCount(Number.NaN)).toBe('');
    expect(formatPlayCount(0)).toBe('0');
    expect(formatPlayCount(9999)).toBe('9999');
    expect(formatPlayCount(10_000)).toBe('1.0万');
    expect(formatPlayCount(1_257_000)).toBe('125.7万');
    expect(formatPlayCount(10_500)).toBe('1.1万');
    expect(formatPlayCount(100_000_000)).toBe('1.0亿');
    expect(formatPlayCount(120_000_000)).toBe('1.2亿');

    expect(formatDuration(null)).toBe('');
    expect(formatDuration(undefined)).toBe('');
    expect(formatDuration(-1)).toBe('');
    expect(formatDuration(0)).toBe('00:00');
    expect(formatDuration(65)).toBe('01:05');
    expect(formatDuration(754)).toBe('12:34');
    expect(formatDuration(3661)).toBe('1:01:01');

    const sameYearSec = Math.floor(new Date(2026, 4, 9, 12, 0, 0).getTime() / 1000);
    const crossYearSec = Math.floor(new Date(2024, 11, 3, 12, 0, 0).getTime() / 1000);
    expect(formatPublishDate(sameYearSec, 2026)).toBe('05-09');
    expect(formatPublishDate(crossYearSec, 2026)).toBe('24-12-03');
    expect(formatPublishDate(sameYearSec * 1000, 2026)).toBe('05-09');
    expect(formatPublishDate(0, 2026)).toBe('');
    expect(formatPublishDate(-100, 2026)).toBe('');
    expect(formatPublishDate(null, 2026)).toBe('');
    expect(formatPublishDate(undefined, 2026)).toBe('');

    const h320 = computeVideoCardHeight(320);
    expect(h320).toBe(180 + 50);
    expect(computeVideoCardHeight(0)).toBe(50);
  });

  test('renders 16:9 cover with Position.Relative + Position.Absolute badges, date/author row, tactile scale, reducedMotion, context menu triggers, and zero leaks', () => {
    const { mock, root } = setupMockCore();
    const t = mock.core.taffy;
    const textCapture = installMockTextCapture();
    const mediaCapture = installMockMediaCapture();
    const motionCapture = installMockMotionCapture();
    const appInteractions = createAppInteractions();

    const widthSig = signal(320);
    const coverSig = signal('cover:bv100');
    const titleSig = signal('测试视频标题两行截断表现');
    const authorSig = signal('测试UP主');
    const playCountSig = signal<number | string | null | undefined>(1_257_000);
    const durationSig = signal<number | string | null | undefined>(754);
    const nowYear = new Date().getFullYear();
    const sameYearTs = Math.floor(new Date(nowYear, 3, 8, 12, 0, 0).getTime() / 1000);
    const crossYearTs = Math.floor(new Date(nowYear - 2, 10, 15, 12, 0, 0).getTime() / 1000);
    const publishDateSig = signal<number | string | null | undefined>(sameYearTs);
    const progressSig = signal<number | null | undefined>(0.4);
    const badgeTextSig = signal<string | null | undefined>('TOP 01');
    const coarseSig = signal(false);
    const paletteSig = signal<ThemePalette>(LIGHT_PALETTE);
    const reducedSig = signal(false);

    let clicks = 0;
    const contextAnchors: VideoCardAnchorRect[] = [];

    const app = mountLimApp(
      (s) =>
        VideoCard(s, {
          width: widthSig,
          coverAsset: coverSig,
          title: titleSig,
          author: authorSig,
          playCount: playCountSig,
          duration: durationSig,
          publishDate: publishDateSig,
          progress: progressSig,
          badgeText: badgeTextSig,
          coarse: coarseSig,
          palette: paletteSig,
          interactions: appInteractions.registry,
          reduced: reducedSig,
          onClick: () => {
            clicks++;
          },
          onContextMenu: (anchor) => {
            contextAnchors.push(anchor);
          },
        }),
      { viewport: 0, root },
    );

    const cardNode = mock.core.engine.children(root)[0]!;
    const cardStyle = mock.getNodeStyle(cardNode) as TaffyStyleFull;
    expect(cardStyle.size.width).toEqual(t.Dimension.length(320));
    expect(cardStyle.size.height).toEqual(t.Dimension.length(computeVideoCardHeight(320)));

    const [coverContainer, captionCol] = mock.core.engine.children(cardNode);
    const coverStyle = mock.getNodeStyle(coverContainer!) as TaffyStyleFull;
    // M0 pitfall #1 invariant: explicit Position.Relative containing block + 16:9 size!
    expect(coverStyle.position).toBe(t.Position.Relative);
    expect(coverStyle.size.width).toEqual(t.Dimension.length(320));
    expect(coverStyle.size.height).toEqual(t.Dimension.length(180));

    const coverVisual = mock.getNodeVisual(coverContainer!)!;
    expect(coverVisual.clip).toBe(ClipScope.ContentAndChildren);
    expect(coverVisual.content?.[0]).toMatchObject({
      op: 'shape',
      geometry: { kind: 'SelfBox' },
      paint: { color: [0, 0, 0, 1] },
    });
    expect(coverVisual.underlay).toBeUndefined();
    expect(coverVisual.transform).toBeDefined();
    expect(coverVisual.shape).toEqual({
      kind: 'RRect',
      rect: { x: 0, y: 0, width: 320, height: 180 },
      radius: RADIUS.cover,
    });

    // Cover children: [Image, CoverOverlayDecor] (badges & progress rendered via CoverOverlayDecor)
    const coverChildren = mock.core.engine.children(coverContainer!);
    expect(coverChildren).toHaveLength(2);
    const decorNode = coverChildren[1]!;
    expect((mock.getNodeStyle(decorNode) as TaffyStyleFull).position).toBe(t.Position.Absolute);

    // Clearing progress updates CoverOverlayDecor without leaking nodes.
    progressSig(null);
    flushAll();
    expect(mock.core.engine.children(coverContainer!)).toHaveLength(2);

    // Caption column: [titleText, authorRow]
    const [titleNode, authorRowNode] = mock.core.engine.children(captionCol!);
    expect(textCapture.specsByNode.get(titleNode!)?.maxLines).toBe(2);
    expect(textCapture.specsByNode.get(titleNode!)?.fontSize).toBe(13.44);

    // Same-year publish date -> MM-DD
    let authorRowChildren = mock.core.engine.children(authorRowNode!);
    expect(authorRowChildren).toHaveLength(2);
    expect(textCapture.specsByNode.get(authorRowChildren[0]!)?.text).toBe('测试UP主');
    expect(textCapture.specsByNode.get(authorRowChildren[1]!)?.text).toBe('04-08');

    // Cross-year publish date -> YY-MM-DD
    const expectedCrossYear = `${String((nowYear - 2) % 100).padStart(2, '0')}-11-15`;
    publishDateSig(crossYearTs);
    flushAll();
    authorRowChildren = mock.core.engine.children(authorRowNode!);
    expect(authorRowChildren).toHaveLength(2);
    expect(textCapture.specsByNode.get(authorRowChildren[1]!)?.text).toBe(expectedCrossYear);

    // Missing publish date -> date node unmounted, author occupies full row width.
    publishDateSig(null);
    flushAll();
    authorRowChildren = mock.core.engine.children(authorRowNode!);
    expect(authorRowChildren).toHaveLength(1);
    expect(textCapture.specsByNode.get(authorRowChildren[0]!)?.maxWidth).toBe(320);

    // Tactile scale: press -> 0.984, hover -> 1.009, no gray press scrim.
    appInteractions.bridge.dispatchNodePress(cardNode, true, 1);
    expect(motionCapture.events).toContain(`target:1:${SCALE.press},${SCALE.press},0,0`);
    expect(mock.getNodeVisual(cardNode)?.layer).toBeUndefined();

    // Scroll cancellation releases press and suppresses stale long-press.
    appInteractions.bridge.dispatchNodePress(cardNode, false, 1, {
      pointerId: 1,
      reason: 'scroll',
      pointer: makePointer({ phase: 'cancel' }),
      target: cardNode,
    });
    expect(motionCapture.events).toContain('target:1:1,1,0,0');
    appInteractions.bridge.dispatchNodeLongPress(cardNode, makePointer({ device: 'touch' }));
    expect(contextAnchors).toHaveLength(0);

    // Fresh press + long-press triggers onContextMenu with anchor rect.
    appInteractions.bridge.dispatchNodePress(cardNode, true, 2);
    appInteractions.bridge.dispatchNodeLongPress(cardNode, makePointer({ device: 'touch' }));
    expect(contextAnchors).toHaveLength(1);
    expect(contextAnchors[0]!.width).toBeGreaterThan(0);
    appInteractions.bridge.dispatchNodePress(cardNode, false, 2);

    // Primary click triggers onClick; secondary (right) click triggers onContextMenu only.
    appInteractions.bridge.dispatchNodeClick(cardNode, makePointer({ secondary: false }));
    expect(clicks).toBe(1);
    appInteractions.bridge.dispatchNodeClick(cardNode, makePointer({ secondary: true }));
    expect(clicks).toBe(1);
    expect(contextAnchors).toHaveLength(2);

    // Desktop hover triggers 1.009 hover scale and mounts top-right `more` button.
    appInteractions.bridge.dispatchNodeHover(cardNode, makePointer({ phase: 'hover' }));
    expect(motionCapture.events).toContain(`target:1:${SCALE.hover},${SCALE.hover},0,0`);
    const hoveredCoverChildren = mock.core.engine.children(coverContainer!);
    const moreBtnNode = hoveredCoverChildren[hoveredCoverChildren.length - 1]!;
    expect((mock.getNodeStyle(moreBtnNode) as TaffyStyleFull).position).toBe(t.Position.Absolute);
    appInteractions.bridge.dispatchNodeClick(moreBtnNode, makePointer());
    expect(clicks).toBe(1);
    expect(contextAnchors).toHaveLength(3);

    // Coarse pointer hides desktop hover `more` button.
    coarseSig(true);
    flushAll();
    expect(mock.core.engine.children(coverContainer!)).toHaveLength(
      hoveredCoverChildren.length - 1,
    );
    coarseSig(false);
    flushAll();

    // reducedMotion disables press/hover scaling (snaps to 1.0).
    reducedSig(true);
    flushAll();
    expect(motionCapture.events).toContain('snap:1:1,1,0,0');
    const eventCountBeforePress = motionCapture.events.length;
    appInteractions.bridge.dispatchNodePress(cardNode, true, 3);
    expect(
      motionCapture.events.slice(eventCountBeforePress).some((ev) => ev.includes(`${SCALE.press}`)),
    ).toBe(false);
    appInteractions.bridge.dispatchNodePress(cardNode, false, 3);

    // Dark theme switch works cleanly without errors.
    paletteSig(DARK_PALETTE);
    flushAll();

    // Full unmount releases all slots, pictures, images, text paragraphs, and motion controllers.
    app.unmount();
    flushDeferredDisposals();
    expect(mediaCapture.liveIds.size).toBe(0);
    expect(textCapture.liveIds.size).toBe(0);
    expect(motionCapture.liveElastics.size).toBe(0);
    assertZeroLeaks(mock);
  });

  test('VirtualGrid + VideoCard integration unmounts cleanly with zero leaks', () => {
    const { mock, root } = setupMockCore();
    installMockTextCapture();
    const mediaCapture = installMockMediaCapture();
    const motionCapture = installMockMotionCapture();
    const appInteractions = createAppInteractions();

    const items = signal(
      Array.from({ length: 200 }, (_, i) => ({
        bvid: `BV${i}`,
        cover: `cover:${i}`,
        title: `推荐视频 ${i}`,
        author: `作者 ${i}`,
        playCount: 15_000 + i * 1000,
        duration: 180 + i,
      })),
    );
    const cols = signal(4);
    const cardW = signal(220);
    const rowH = () => computeVideoCardHeight(cardW());
    const vpH = signal(600);
    const palette = signal<ThemePalette>(LIGHT_PALETTE);
    const reduced = signal(false);
    let gridCtrl: VirtualGridController | null = null;

    const app = mountLimApp(
      (s) =>
        VirtualGrid(s, {
          items,
          keyOf: (item) => item.bvid,
          columns: cols,
          rowHeight: rowH,
          viewportHeight: vpH,
          columnGap: 16,
          rowGap: 20,
          overscanRows: 1,
          onController: (c) => {
            gridCtrl = c;
          },
          renderItem: (itemScope, item) =>
            VideoCard(itemScope, {
              width: cardW,
              coverAsset: () => item().cover,
              title: () => item().title,
              author: () => item().author,
              playCount: () => item().playCount,
              duration: () => item().duration,
              palette,
              interactions: appInteractions.registry,
              reduced,
              onClick: () => {},
            }),
        }),
      { viewport: 0, root },
    );

    const initialMediaCount = mediaCapture.liveIds.size;
    expect(initialMediaCount).toBeGreaterThan(0);
    expect(initialMediaCount).toBeLessThan(30); // Never mounts all 200 VideoCards

    // Scroll mid-list -> old VideoCard media & motion handles are freed, new ones bound.
    gridCtrl!.scrollToIndex(100);
    flushAll();
    expect(mediaCapture.liveIds.size).toBeLessThan(32);
    expect(motionCapture.liveElastics.size).toBe(mediaCapture.liveIds.size);

    app.unmount();
    flushDeferredDisposals();
    expect(mediaCapture.liveIds.size).toBe(0);
    expect(motionCapture.liveElastics.size).toBe(0);
    assertZeroLeaks(mock);
  });
});

describe('P0-03 ScrollStateEvent contract, VirtualList/VirtualGrid correctness & primary scroll stack', () => {
  test('native animateTo across >40 rows never jumps window ahead (zero white screen) for VirtualList and VirtualGrid', () => {
    const { mock, root } = setupMockCore();
    const nativeScroll = installNativeScrollEventMock();
    const t = mock.core.taffy;

    // 1. VirtualList crossing 45 rows (4050dp)
    const listItems = signal(Array.from({ length: 200 }, (_, i) => ({ id: `row-${i}`, idx: i })));
    const listVpH = signal(540);
    const listMounted = new Set<string>();
    let listCtrl: VirtualListController | null = null;

    const listApp = mountLimApp(
      (s) =>
        VirtualList(s, {
          items: listItems,
          keyOf: (it) => it.id,
          fixedItemHeight: 80,
          gap: 10,
          overscan: 2,
          viewportHeight: listVpH,
          onController: (c) => {
            listCtrl = c;
          },
          renderItem: (itemScope, item) => {
            const key = item().id;
            listMounted.add(key);
            itemScope.onCleanup(() => listMounted.delete(key));
            return LimNode({
              style: fixed({
                size: { width: t.Dimension.percent(1), height: t.Dimension.length(80) },
                flexShrink: 0,
              }),
            });
          },
        }),
      { viewport: 0, root },
    );

    const lCtrl = listCtrl!;
    const listScrollId = lCtrl.nativeController()!.id!;
    expect(nativeScroll.subscribedThresholds.get(listScrollId)).toBe(
      computeVirtualSyncThreshold(90, 2),
    );
    expect(lCtrl.offsetY()).toBe(0);
    expect(listMounted.has('row-0')).toBe(true);

    // Start animated jump across 45 rows (target = 45 * 90 = 4050dp)
    const listTargetY = 45 * 90;
    lCtrl.scrollToIndex(45, true);
    flushAll();

    expect(nativeScroll.animateCalls).toHaveLength(1);
    expect(nativeScroll.animateCalls[0]!.target).toEqual([0, listTargetY]);
    // Critical: BEFORE native animation advances, offsetY & visible window MUST stay at 0 (no blank frame!)
    expect(lCtrl.offsetY()).toBe(0);
    expect(lCtrl.window().startIndex).toBe(0);
    expect(listMounted.has('row-0')).toBe(true);
    expect(listMounted.has('row-45')).toBe(false);

    // Pump native intermediate animation frames across all 45 rows -> visible viewport always 100% mounted
    const listContentH = lCtrl.window().totalHeight;
    const listSteps = [360, 720, 1260, 1800, 2340, 2880, 3420, 3870];
    for (const y of listSteps) {
      nativeScroll.emitEvent(listScrollId, {
        offset: [0, y],
        targetOffset: [0, listTargetY],
        viewport: [1024, 540],
        content: [1024, listContentH],
        reason: 'animation',
        active: true,
        settled: false,
      });
      flushAll();

      expect(lCtrl.offsetY()).toBe(y);
      const win = lCtrl.window();
      const firstVisible = y < 80 ? 0 : Math.floor((y - 80) / 90) + 1;
      const lastVisible = Math.min(199, Math.ceil((y + 540) / 90) - 1);
      expect(win.startIndex).toBeLessThanOrEqual(firstVisible);
      expect(win.endIndex).toBeGreaterThan(lastVisible);
      for (let idx = firstVisible; idx <= lastVisible; idx++) {
        expect(listMounted.has(`row-${idx}`)).toBe(true);
      }
    }

    // Settled terminal event aligns precisely at row 45
    nativeScroll.emitEvent(listScrollId, {
      offset: [0, listTargetY],
      targetOffset: [0, listTargetY],
      viewport: [1024, 540],
      content: [1024, listContentH],
      reason: 'animation',
      active: false,
      settled: true,
    });
    flushAll();
    expect(lCtrl.offsetY()).toBe(listTargetY);
    expect(listMounted.has('row-45')).toBe(true);
    expect(listMounted.has('row-50')).toBe(true);
    expect(listMounted.has('row-0')).toBe(false);

    listApp.unmount();
    flushDeferredDisposals();
    expect(nativeScroll.subscribedThresholds.size).toBe(0);
    expect(nativeScroll.records.size).toBe(0);

    // 2. VirtualGrid crossing 45 rows (4 columns -> item 180, target = 45 * 220 = 9900dp)
    const gridItems = signal(Array.from({ length: 400 }, (_, i) => ({ id: `cell-${i}`, idx: i })));
    const gridCols = signal(4);
    const gridRowH = signal(200);
    const gridVpH = signal(660);
    const gridMounted = new Set<string>();
    let gridCtrl: VirtualGridController | null = null;

    const gridApp = mountLimApp(
      (s) =>
        VirtualGrid(s, {
          items: gridItems,
          keyOf: (it) => it.id,
          columns: gridCols,
          rowHeight: gridRowH,
          rowGap: 20,
          columnGap: 16,
          overscanRows: 1,
          viewportHeight: gridVpH,
          onController: (c) => {
            gridCtrl = c;
          },
          renderItem: (itemScope, item) => {
            const key = item().id;
            gridMounted.add(key);
            itemScope.onCleanup(() => gridMounted.delete(key));
            return LimNode({
              style: () => ({
                size: { width: t.Dimension.percent(1), height: t.Dimension.length(gridRowH()) },
              }),
            });
          },
        }),
      { viewport: 0, root },
    );

    const gCtrl = gridCtrl!;
    const gridScrollId = gCtrl.nativeController()!.id!;
    expect(nativeScroll.subscribedThresholds.get(gridScrollId)).toBe(
      computeVirtualSyncThreshold(220, 1),
    );

    // Changing rowHeight dynamically updates native sync threshold via setEventThreshold
    gridRowH(260);
    flushAll();
    expect(nativeScroll.subscribedThresholds.get(gridScrollId)).toBe(
      computeVirtualSyncThreshold(280, 1),
    );
    gridRowH(200);
    flushAll();
    expect(nativeScroll.subscribedThresholds.get(gridScrollId)).toBe(
      computeVirtualSyncThreshold(220, 1),
    );

    const gridTargetY = 45 * 220;
    gCtrl.scrollToIndex(45 * 4, true);
    flushAll();

    // Before native animation pushes offsets, VirtualGrid MUST stay at row 0
    expect(gCtrl.offsetY()).toBe(0);
    expect(gCtrl.window().startRow).toBe(0);
    expect(gridMounted.has('cell-0')).toBe(true);
    expect(gridMounted.has('cell-180')).toBe(false);

    const gridContentH = gCtrl.window().totalHeight;
    const gridSteps = [880, 1980, 3300, 4840, 6380, 7920, 9240];
    for (const y of gridSteps) {
      nativeScroll.emitEvent(gridScrollId, {
        offset: [0, y],
        targetOffset: [0, gridTargetY],
        viewport: [1024, 660],
        content: [1024, gridContentH],
        reason: 'animation',
        active: true,
        settled: false,
      });
      flushAll();

      expect(gCtrl.offsetY()).toBe(y);
      const win = gCtrl.window();
      const firstRow = y < 200 ? 0 : Math.floor((y - 200) / 220) + 1;
      const lastRow = Math.min(99, Math.ceil((y + 660) / 220) - 1);
      expect(win.startRow).toBeLessThanOrEqual(firstRow);
      expect(win.endRow).toBeGreaterThan(lastRow);
      for (let row = firstRow; row <= lastRow; row++) {
        for (let col = 0; col < 4; col++) {
          expect(gridMounted.has(`cell-${row * 4 + col}`)).toBe(true);
        }
      }
    }

    nativeScroll.emitEvent(gridScrollId, {
      offset: [0, gridTargetY],
      targetOffset: [0, gridTargetY],
      viewport: [1024, 660],
      content: [1024, gridContentH],
      reason: 'animation',
      active: false,
      settled: true,
    });
    flushAll();
    expect(gCtrl.offsetY()).toBe(gridTargetY);
    expect(gridMounted.has('cell-180')).toBe(true);
    expect(gridMounted.has('cell-183')).toBe(true);
    expect(gridMounted.has('cell-0')).toBe(false);

    gridApp.unmount();
    flushDeferredDisposals();
    expect(nativeScroll.subscribedThresholds.size).toBe(0);
    expect(nativeScroll.records.size).toBe(0);
    assertZeroLeaks(mock);
  });

  test('dynamic 240dp header + paddingTop preserves rows 0..2 at 260dp scroll and deducts listOriginY for scrollToIndex and onEndReached', () => {
    const { mock, root } = setupMockCore();
    const nativeScroll = installNativeScrollEventMock();
    const t = mock.core.taffy;

    let measuredHeaderH = 240;
    const origLayout = mock.core.engine.layout.bind(mock.core.engine);
    (mock.core.engine as { layout: typeof mock.core.engine.layout }).layout = (handle) => {
      const base = origLayout(handle);
      return { ...base, width: 1024, height: measuredHeaderH };
    };

    // 1. VirtualList with overscan: 0 so ONLY genuinely visible rows stay mounted
    const listItems = signal(Array.from({ length: 50 }, (_, i) => ({ id: `hrow-${i}` })));
    const vpH = signal(400);
    const listMounted = new Set<string>();
    let listEndReached = 0;
    let listCtrl: VirtualListController | null = null;
    const baseObserved = observedLayoutCount();

    const listApp = mountLimApp(
      (s) =>
        VirtualList(s, {
          items: listItems,
          keyOf: (it) => it.id,
          fixedItemHeight: 80,
          gap: 10,
          overscan: 0,
          padding: { top: 20, bottom: 20 },
          viewportHeight: vpH,
          endReachedThreshold: 200,
          onEndReached: () => {
            listEndReached++;
          },
          onController: (c) => {
            listCtrl = c;
          },
          header: () =>
            LimNode({
              style: fixed({ size: { height: t.Dimension.length(240) } }),
            }),
          renderItem: (itemScope, item) => {
            const key = item().id;
            listMounted.add(key);
            itemScope.onCleanup(() => listMounted.delete(key));
            return LimNode({
              style: fixed({
                size: { width: t.Dimension.percent(1), height: t.Dimension.length(80) },
                flexShrink: 0,
              }),
            });
          },
        }),
      { viewport: 0, root },
    );

    const lCtrl = listCtrl!;
    const listScrollId = lCtrl.nativeController()!.id!;
    expect(observedLayoutCount()).toBe(baseObserved + 1);

    // At scrollTop = 260 (= 20 paddingTop + 240 header), list localScrollTop = 0:
    // Rows 0, 1, 2 MUST remain in the visible window and mounted!
    lCtrl.syncScrollOffset(260);
    flushAll();
    expect(lCtrl.window().startIndex).toBe(0);
    expect(lCtrl.window().endIndex).toBeGreaterThanOrEqual(3);
    expect(listMounted.has('hrow-0')).toBe(true);
    expect(listMounted.has('hrow-1')).toBe(true);
    expect(listMounted.has('hrow-2')).toBe(true);

    // scrollToIndex(10) adds listOriginY (260) -> 260 + 10 * 90 = 1160
    lCtrl.scrollToIndex(10, false);
    flushAll();
    expect(lCtrl.offsetY()).toBe(260 + 10 * 90);

    // onEndReached deducts listOriginY (260):
    // totalHeight = 50*80 + 49*10 = 4490, list bottom = 260 + 4490 = 4750.
    // At y = 4090: remaining = 4750 - (4090 + 400) = 260 > 200 -> must NOT fire yet!
    const totalH = lCtrl.window().totalHeight;
    expect(totalH).toBe(50 * 80 + 49 * 10);
    lCtrl.syncScrollOffset(260 + totalH - 400 - 260);
    expect(listEndReached).toBe(0);

    // At y = 4170: remaining = 180 <= 200 -> fires exactly once!
    lCtrl.syncScrollOffset(260 + totalH - 400 - 180);
    expect(listEndReached).toBe(1);

    // Dynamic header resize (240 -> 320 -> listOriginY = 340) updates window & scrollToIndex reactively
    measuredHeaderH = 320;
    syncObservedLayouts(0, true);
    lCtrl.syncScrollOffset(340);
    flushAll();
    expect(lCtrl.window().startIndex).toBe(0);
    expect(listMounted.has('hrow-0')).toBe(true);
    expect(listMounted.has('hrow-2')).toBe(true);

    // Native ScrollStateEvent with real content[1] > 0 & maxOffset takes precedence in checkEndReached
    listEndReached = 0;
    nativeScroll.emitEvent(listScrollId, {
      offset: [0, 3000],
      viewport: [1024, 400],
      content: [1024, 5200],
      maxOffset: [0, 4800],
      reason: 'drag',
      active: true,
      settled: false,
    });
    expect(listEndReached).toBe(0); // remaining = 4800 - 3000 = 1800 > 200
    nativeScroll.emitEvent(listScrollId, {
      offset: [0, 4650],
      viewport: [1024, 400],
      content: [1024, 5200],
      maxOffset: [0, 4800],
      reason: 'drag',
      active: false,
      settled: true,
    });
    expect(listEndReached).toBe(1); // remaining = 4800 - 4650 = 150 <= 200

    listApp.unmount();
    flushDeferredDisposals();
    expect(observedLayoutCount()).toBe(baseObserved);

    // 2. VirtualGrid with 240dp header + 20dp paddingTop, overscanRows: 0
    measuredHeaderH = 240;
    const gridItems = signal(Array.from({ length: 60 }, (_, i) => ({ id: `hgrid-${i}` })));
    const gridMounted = new Set<string>();
    let gridEndReached = 0;
    let gridCtrl: VirtualGridController | null = null;

    const gridApp = mountLimApp(
      (s) =>
        VirtualGrid(s, {
          items: gridItems,
          keyOf: (it) => it.id,
          columns: () => 2,
          rowHeight: () => 100,
          rowGap: 10,
          overscanRows: 0,
          padding: { top: 20, bottom: 20 },
          viewportHeight: () => 350,
          endReachedThreshold: 150,
          onEndReached: () => {
            gridEndReached++;
          },
          onController: (c) => {
            gridCtrl = c;
          },
          header: () =>
            LimNode({
              style: fixed({ size: { height: t.Dimension.length(240) } }),
            }),
          renderItem: (itemScope, item) => {
            const key = item().id;
            gridMounted.add(key);
            itemScope.onCleanup(() => gridMounted.delete(key));
            return LimNode({
              style: fixed({
                size: { width: t.Dimension.percent(1), height: t.Dimension.length(100) },
              }),
            });
          },
        }),
      { viewport: 0, root },
    );

    const gCtrl = gridCtrl!;
    expect(observedLayoutCount()).toBe(baseObserved + 1);

    // At 260dp scroll, grid rows 0..2 (items 0..5) remain visible and mounted
    gCtrl.syncScrollOffset(260);
    flushAll();
    expect(gCtrl.window().startRow).toBe(0);
    expect(gCtrl.window().endRow).toBeGreaterThanOrEqual(3);
    for (let i = 0; i < 6; i++) {
      expect(gridMounted.has(`hgrid-${i}`)).toBe(true);
    }

    // scrollToIndex(10) -> row 5 -> 260 + 5 * 110 = 810
    gCtrl.scrollToIndex(10, false);
    flushAll();
    expect(gCtrl.offsetY()).toBe(260 + 5 * 110);

    // onEndReached deducts listOriginY (260)
    const gridTotalH = gCtrl.window().totalHeight; // 30*100 + 29*10 = 3290
    gCtrl.syncScrollOffset(260 + gridTotalH - 350 - 200); // remaining = 200 > 150
    expect(gridEndReached).toBe(0);
    gCtrl.syncScrollOffset(260 + gridTotalH - 350 - 120); // remaining = 120 <= 150
    expect(gridEndReached).toBe(1);

    gridApp.unmount();
    flushDeferredDisposals();
    expect(observedLayoutCount()).toBe(baseObserved);
    assertZeroLeaks(mock);
  });

  test('VirtualList fixedItemHeight reactive Accessor<number> takes O(1) fixed path and updates dynamic threshold', () => {
    const { mock, root } = setupMockCore();
    const nativeScroll = installNativeScrollEventMock();
    const t = mock.core.taffy;

    const items = signal(Array.from({ length: 1000 }, (_, i) => ({ id: `f-${i}` })));
    const rowHeightSig = signal(80);
    const gapSig = signal(10);
    const vpH = signal(500);
    let heightAccessorCalls = 0;
    let ctrl: VirtualListController | null = null;

    const app = mountLimApp(
      (s) =>
        VirtualList(s, {
          items,
          keyOf: (it) => it.id,
          fixedItemHeight: () => {
            heightAccessorCalls++;
            return rowHeightSig();
          },
          gap: gapSig,
          overscan: 2,
          viewportHeight: vpH,
          onController: (c) => {
            ctrl = c;
          },
          renderItem: () =>
            LimNode({
              style: fixed({
                size: { width: t.Dimension.percent(1), height: t.Dimension.length(80) },
                flexShrink: 0,
              }),
            }),
        }),
      { viewport: 0, root },
    );

    const listCtrl = ctrl!;
    const scrollId = listCtrl.nativeController()!.id!;
    // O(1) path: called a constant handful of times, NEVER 1,000 times (variable prefix-sum path)!
    expect(heightAccessorCalls).toBeGreaterThan(0);
    expect(heightAccessorCalls).toBeLessThan(10);
    expect(listCtrl.window().totalHeight).toBe(1000 * 80 + 999 * 10);
    expect(nativeScroll.subscribedThresholds.get(scrollId)).toBe(
      computeVirtualSyncThreshold(90, 2),
    );

    // Reactive height & gap update stays O(1) and updates native threshold
    const callsBeforeUpdate = heightAccessorCalls;
    rowHeightSig(120);
    gapSig(16);
    flushAll();

    expect(heightAccessorCalls - callsBeforeUpdate).toBeLessThan(10);
    expect(listCtrl.window().totalHeight).toBe(1000 * 120 + 999 * 16);
    expect(nativeScroll.subscribedThresholds.get(scrollId)).toBe(
      computeVirtualSyncThreshold(136, 2),
    );
    expect(nativeScroll.thresholdCalls[nativeScroll.thresholdCalls.length - 1]).toEqual({
      id: scrollId,
      threshold: computeVirtualSyncThreshold(136, 2),
    });

    app.unmount();
    flushDeferredDisposals();

    // Explicit itemHeightOf variable-height path also works cleanly
    let varCtrl: VirtualListController | null = null;
    const varItems = signal([
      { id: 'v0', h: 60 },
      { id: 'v1', h: 140 },
      { id: 'v2', h: 90 },
    ]);
    const varApp = mountLimApp(
      (s) =>
        VirtualList(s, {
          items: varItems,
          keyOf: (it) => it.id,
          itemHeightOf: (it) => it.h,
          gap: 10,
          viewportHeight: vpH,
          onController: (c) => {
            varCtrl = c;
          },
          renderItem: () => LimNode({ style: fixed({}) }),
        }),
      { viewport: 0, root },
    );
    expect(varCtrl!.window().totalHeight).toBe(60 + 140 + 90 + 20);
    varCtrl!.scrollToIndex(2, false);
    flushAll();
    expect(varCtrl!.offsetY()).toBe(60 + 10 + 140 + 10);

    varApp.unmount();
    flushDeferredDisposals();
    assertZeroLeaks(mock);
  });

  test('bounds/restore clamp events unconditionally sync offsetY back to 0 and fallback mode emits complete ScrollStateEvents', () => {
    const { mock, root } = setupMockCore();
    const nativeScroll = installNativeScrollEventMock();
    const t = mock.core.taffy;

    // 1. VirtualList bounds/restore clamping & non-animated scrollTo clamping
    const items = signal(Array.from({ length: 100 }, (_, i) => ({ id: `b-${i}` })));
    const mounted = new Set<string>();
    const offsetHistory: number[] = [];
    let listCtrl: VirtualListController | null = null;

    const app = mountLimApp(
      (s) =>
        VirtualList(s, {
          items,
          keyOf: (it) => it.id,
          fixedItemHeight: 80,
          gap: 10,
          overscan: 1,
          viewportHeight: () => 500,
          onScrollOffsetChange: (y) => offsetHistory.push(y),
          onController: (c) => {
            listCtrl = c;
          },
          renderItem: (itemScope, item) => {
            const key = item().id;
            mounted.add(key);
            itemScope.onCleanup(() => mounted.delete(key));
            return LimNode({
              style: fixed({
                size: { width: t.Dimension.percent(1), height: t.Dimension.length(80) },
                flexShrink: 0,
              }),
            });
          },
        }),
      { viewport: 0, root },
    );

    const ctrl = listCtrl!;
    const scrollId = ctrl.nativeController()!.id!;
    ctrl.nativeController()!.setBounds([400, 500], [400, 8990]);

    // Non-animated scrollTo beyond maxOffset must sync native's clamped offset (8490), NOT 99999!
    ctrl.scrollToOffset(99_999, false);
    flushAll();
    expect(ctrl.offsetY()).toBe(8490);
    expect(mounted.has('b-0')).toBe(false);

    // Content shrinks -> native reports bounds event clamped to [0, 0]
    items(items().slice(0, 3));
    flushAll();
    nativeScroll.emitEvent(scrollId, {
      offset: [0, 0],
      targetOffset: [0, 0],
      viewport: [400, 500],
      content: [400, 260],
      maxOffset: [0, 0],
      reason: 'bounds',
      active: false,
      settled: true,
    });
    flushAll();
    expect(ctrl.offsetY()).toBe(0);
    expect(offsetHistory[offsetHistory.length - 1]).toBe(0);
    expect(mounted.has('b-0')).toBe(true);

    // Restore event clamped to [0, 0] also resets offsetY unconditionally
    ctrl.syncScrollOffset(120);
    expect(ctrl.offsetY()).toBe(120);
    nativeScroll.emitEvent(scrollId, {
      offset: [0, 0],
      targetOffset: [0, 0],
      viewport: [400, 500],
      content: [400, 260],
      maxOffset: [0, 0],
      reason: 'restore',
      active: false,
      settled: true,
    });
    flushAll();
    expect(ctrl.offsetY()).toBe(0);
    expect(ctrl.nativeController()!.state()).toMatchObject({
      offset: [0, 0],
      maxOffset: [0, 0],
      active: false,
      dragging: false,
      animating: false,
    });

    app.unmount();
    flushDeferredDisposals();

    // 2. VirtualGrid bounds clamp sync
    const gItems = signal(Array.from({ length: 80 }, (_, i) => ({ id: `gb-${i}` })));
    let gridCtrl: VirtualGridController | null = null;
    const gridApp = mountLimApp(
      (s) =>
        VirtualGrid(s, {
          items: gItems,
          keyOf: (it) => it.id,
          columns: () => 4,
          rowHeight: () => 180,
          rowGap: 16,
          overscanRows: 1,
          viewportHeight: () => 500,
          onController: (c) => {
            gridCtrl = c;
          },
          renderItem: () => LimNode({ style: fixed({}) }),
        }),
      { viewport: 0, root },
    );
    const gScrollId = gridCtrl!.nativeController()!.id!;
    gridCtrl!.syncScrollOffset(2400);
    expect(gridCtrl!.offsetY()).toBe(2400);
    gItems(gItems().slice(0, 4));
    nativeScroll.emitEvent(gScrollId, {
      offset: [0, 0],
      targetOffset: [0, 0],
      viewport: [800, 500],
      content: [800, 180],
      maxOffset: [0, 0],
      reason: 'bounds',
      active: false,
      settled: true,
    });
    flushAll();
    expect(gridCtrl!.offsetY()).toBe(0);
    gridApp.unmount();
    flushDeferredDisposals();

    // 3. Pure JS fallback mode (__lim_scroll absent) emits complete ScrollStateEvents
    g.__lim_scroll = undefined;
    const fallbackScope = createScope();
    const fallbackSlot = createSlot(fallbackScope, SlotKind.Vec2, [0, 0]);
    const fallbackCtrl = createScrollController(fallbackScope, fallbackSlot.handle, {
      axes: 'vertical',
      initialOffset: [0, 500],
    });
    const fallbackEvents: ScrollStateEvent[] = [];
    const unsub = fallbackCtrl.subscribe((ev) => fallbackEvents.push(ev));

    // First setBounds consumes initialOffset -> clamps to 300 and emits 'restore'
    fallbackCtrl.setBounds([400, 600], [400, 900]);
    // Second setBounds shrinks content -> clamps to 100 and emits 'bounds'
    fallbackCtrl.setBounds([400, 600], [400, 700]);
    // scrollTo -> 'jump', animateTo -> 'animation' (settled: true), cancel -> 'jump'
    fallbackCtrl.scrollTo([0, 50]);
    fallbackCtrl.animateTo([0, 80], 320, 30);
    fallbackCtrl.cancel();

    expect(fallbackEvents.map((e) => e.reason)).toEqual([
      'restore',
      'bounds',
      'jump',
      'animation',
      'jump',
    ]);
    expect(fallbackEvents[0]).toMatchObject({
      offset: [0, 300],
      maxOffset: [0, 300],
      viewport: [400, 600],
      content: [400, 900],
      active: false,
      settled: true,
    });
    expect(fallbackEvents[1]).toMatchObject({ offset: [0, 100], maxOffset: [0, 100] });
    expect(fallbackEvents[2]).toMatchObject({ offset: [0, 50], settled: true });
    expect(fallbackEvents[3]).toMatchObject({ offset: [0, 80], settled: true });
    expect(fallbackCtrl.state()).toEqual({
      offset: [0, 80],
      targetOffset: [0, 80],
      viewport: [400, 600],
      content: [400, 700],
      maxOffset: [0, 100],
      active: false,
      dragging: false,
      animating: false,
      pullActive: false,
      pullArmed: false,
      pullOffset: 0,
      pullEnabled: false,
    });

    unsub();
    fallbackCtrl.scrollTo([0, 10]);
    expect(fallbackEvents).toHaveLength(5);
    fallbackScope.dispose();
    assertZeroLeaks(mock);
  });

  test('explicit primary: true scroll stack reports active primary scroll, ignores non-primary scrolls, and restores on unmount', () => {
    const { mock, root } = setupMockCore();
    const nativeScroll = installNativeScrollEventMock();

    const reported: Array<number | null> = [];
    setPrimaryScrollReporter((id) => reported.push(id));
    expect(getPrimaryScrollId()).toBeNull();

    // Non-primary ScrollView (default) does NOT claim primary scroll identity
    const stateEvents: ScrollStateEvent[] = [];
    let auxCtrl: ScrollControllerHandle | null = null;
    const auxApp = mountLimApp(
      (s) =>
        ScrollView(s, {
          height: fixed(300),
          scrollEventThreshold: 24,
          onScrollStateChange: (ev) => stateEvents.push(ev),
          onScrollController: (c) => {
            auxCtrl = c;
          },
        }),
      { viewport: 0, root },
    );
    const auxId = auxCtrl!.id!;
    expect(getPrimaryScrollId()).toBeNull();
    expect(reported).toEqual([]);
    expect(nativeScroll.subscribedThresholds.get(auxId)).toBe(24);
    nativeScroll.emitEvent(auxId, {
      offset: [0, 120],
      viewport: [400, 300],
      content: [400, 1200],
      reason: 'wheel',
      active: false,
      settled: true,
    });
    expect(stateEvents).toHaveLength(1);
    expect(stateEvents[0]!.offset).toEqual([0, 120]);

    // Mount primary VirtualList -> becomes active primary scroll (idA)
    let listCtrl: VirtualListController | null = null;
    const listApp = mountLimApp(
      (s) =>
        VirtualList(s, {
          items: () => [{ id: '1' }],
          keyOf: (it) => it.id,
          fixedItemHeight: 60,
          viewportHeight: () => 500,
          primary: true,
          onController: (c) => {
            listCtrl = c;
          },
          renderItem: () => LimNode({ style: fixed({}) }),
        }),
      { viewport: 0, root },
    );
    const idA = listCtrl!.nativeController()!.id!;
    expect(getPrimaryScrollId()).toBe(idA);
    expect(reported).toEqual([idA]);

    // Mount stacked primary VirtualGrid -> pushes idB on top
    let gridCtrl: VirtualGridController | null = null;
    const gridApp = mountLimApp(
      (s) =>
        VirtualGrid(s, {
          items: () => [{ id: 'g1' }],
          keyOf: (it) => it.id,
          columns: () => 2,
          rowHeight: () => 120,
          viewportHeight: () => 500,
          primary: true,
          onController: (c) => {
            gridCtrl = c;
          },
          renderItem: () => LimNode({ style: fixed({}) }),
        }),
      { viewport: 0, root },
    );
    const idB = gridCtrl!.nativeController()!.id!;
    expect(getPrimaryScrollId()).toBe(idB);
    expect(reported).toEqual([idA, idB]);

    // Unmount non-primary aux ScrollView -> does not disturb primary stack and unsubscribes cleanly
    auxApp.unmount();
    flushDeferredDisposals();
    expect(nativeScroll.unsubscribeCalls).toContain(auxId);
    expect(getPrimaryScrollId()).toBe(idB);
    expect(reported).toEqual([idA, idB]);

    // Unmount stacked primary VirtualGrid -> stack falls back to idA
    gridApp.unmount();
    flushDeferredDisposals();
    expect(getPrimaryScrollId()).toBe(idA);
    expect(reported).toEqual([idA, idB, idA]);

    // Destroying idA directly via controller also clears primary scroll & listeners
    listCtrl!.nativeController()!.destroy();
    expect(getPrimaryScrollId()).toBeNull();
    expect(reported).toEqual([idA, idB, idA, null]);

    // Unmounting listApp afterwards is idempotent (no duplicate null report)
    listApp.unmount();
    flushDeferredDisposals();
    expect(reported).toEqual([idA, idB, idA, null]);
    expect(nativeScroll.subscribedThresholds.size).toBe(0);
    expect(nativeScroll.records.size).toBe(0);
    assertZeroLeaks(mock);
  });
});

describe('W7-A VirtualList externalScroll & native Pull-to-Refresh + PullRefreshIndicator', () => {
  test('VirtualList externalScroll embeds inside an outer ScrollView without creating a second ScrollView and deducts contentTopOffset', () => {
    const { mock, root } = setupMockCore();
    const nativeScroll = installNativeScrollEventMock();
    const t = mock.core.taffy;

    const items = signal(Array.from({ length: 100 }, (_, i) => ({ id: `ext-${i}` })));
    const contentTopSig = signal(224);
    const vpHeightSig = signal(500);
    const mounted = new Set<string>();
    const extOffsetLog: number[] = [];
    let endReachedCount = 0;
    let listCtrl: VirtualListController | null = null;
    let outerCtrl: ScrollControllerHandle | null = null;

    const app = mountLimApp(
      (s) => {
        const outerSlot = createSlot(s, SlotKind.Vec2, [0, 0]);
        const outerCtrlSig = signal<ScrollControllerHandle | null>(null);
        return ScrollView(
          s,
          {
            axes: 'vertical',
            primary: true,
            scrollSlot: outerSlot.handle,
            height: vpHeightSig,
            onScrollController: (ctrl) => {
              outerCtrl = ctrl;
              outerCtrlSig(ctrl);
            },
          },
          LimNode({
            style: fixed({
              flexShrink: 0,
              size: { width: t.Dimension.percent(1), height: t.Dimension.length(224) },
            }),
          }),
          VirtualList(s, {
            items,
            keyOf: (it) => it.id,
            fixedItemHeight: 60,
            gap: 10,
            overscan: 1,
            viewportHeight: vpHeightSig,
            endReachedThreshold: 200,
            externalScroll: {
              controller: outerCtrlSig,
              scrollSlot: outerSlot.handle,
              contentTopOffset: contentTopSig,
              viewportHeight: vpHeightSig,
              onScrollOffsetChange: (y) => extOffsetLog.push(y),
            },
            onEndReached: () => {
              endReachedCount++;
            },
            onController: (c) => {
              listCtrl = c;
            },
            renderItem: (itemScope, item) => {
              const key = item().id;
              mounted.add(key);
              itemScope.onCleanup(() => mounted.delete(key));
              return LimNode({
                style: fixed({
                  flexShrink: 0,
                  size: { width: t.Dimension.percent(1), height: t.Dimension.length(60) },
                }),
              });
            },
          }),
        );
      },
      { viewport: 0, root },
    );
    flushAll();

    // ONLY ONE native ScrollController created (outer ScrollView); zero nested vertical ScrollView!
    expect(nativeScroll.records.size).toBe(1);
    expect(outerCtrl).not.toBeNull();
    expect(listCtrl).not.toBeNull();
    expect(listCtrl!.nativeController()).toBe(outerCtrl);

    // At outer scrollY = 0 with contentTopOffset = 224 and vpHeight = 500:
    // effective list viewport is 500 - 224 = 276 -> rows 0..3 visible + 1 overscan = 5 items
    expect(listCtrl!.window().startIndex).toBe(0);
    expect(listCtrl!.window().endIndex).toBe(5);
    expect(mounted.has('ext-0')).toBe(true);
    expect(mounted.has('ext-10')).toBe(false);

    // Scrolling outer controller to y = 224 + 20 * 70 = 1624 mounts slice around row 20
    const outerId = outerCtrl!.id!;
    const totalListH = listCtrl!.window().totalHeight; // 100*60 + 99*10 = 6990
    nativeScroll.emitEvent(outerId, {
      offset: [0, 224 + 20 * 70],
      viewport: [1024, 500],
      content: [1024, 224 + totalListH],
      reason: 'drag',
      active: true,
      settled: false,
    });
    flushAll();
    expect(extOffsetLog).toContain(1624);
    expect(mounted.has('ext-20')).toBe(true);
    expect(mounted.has('ext-0')).toBe(false);
    expect(endReachedCount).toBe(0);

    // Scroll near end deducting contentTopOffset -> fires onEndReached once
    nativeScroll.emitEvent(outerId, {
      offset: [0, 224 + totalListH - 500 - 120],
      viewport: [1024, 500],
      content: [1024, 224 + totalListH],
      reason: 'drag',
      active: false,
      settled: true,
    });
    flushAll();
    expect(endReachedCount).toBe(1);

    // scrollToIndex(50) drives the outer ScrollView directly with contentTopOffset added
    listCtrl!.scrollToIndex(50, false);
    flushAll();
    expect(nativeScroll.scrollToCalls[nativeScroll.scrollToCalls.length - 1]).toEqual({
      id: outerId,
      offset: [0, 224 + 50 * 70],
    });

    app.unmount();
    flushDeferredDisposals();
    expect(nativeScroll.records.size).toBe(0);
    assertZeroLeaks(mock);
  });

  test('ScrollView/VirtualGrid native pull config, setPullEnabled, pullTriggered refresh, and PullRefreshIndicator 120Hz bindings + 120ms crossfade/retract/interrupt', () => {
    const { mock, root } = setupMockCore();

    const createdPullConfigs: Array<PullOverscrollConfig | undefined> = [];
    const pullEnabledCalls: Array<{ id: number; enabled: boolean }> = [];
    const resetPullCalls: number[] = [];
    const boundRamps: Array<{
      id: number;
      bid: number;
      slot: SlotHandle<'scalar'>;
      source: string;
      from: number;
      to: number;
      start: number;
      end: number;
    }> = [];
    const boundTransforms: Array<{
      id: number;
      bid: number;
      slot: SlotHandle<'matrix'>;
      spec: ScrollTransformSpec;
    }> = [];
    const unboundIds: number[] = [];
    let nextId = 1;
    let nextBid = 1;

    g.__lim_scroll = {
      create(_slot, cfg) {
        const id = nextId++;
        createdPullConfigs.push(cfg?.pull);
        return id;
      },
      setBounds() {},
      scrollTo() {},
      animateTo() {},
      cancel() {},
      offset: () => [0, 0],
      subscribe() {},
      unsubscribe() {},
      setEventThreshold() {},
      setPullEnabled(id, enabled) {
        pullEnabledCalls.push({ id, enabled });
      },
      resetPull(id) {
        resetPullCalls.push(id);
      },
      bindScrollRamp(id, slot, source, from, to, start, end) {
        const bid = nextBid++;
        boundRamps.push({ id, bid, slot, source, from, to, start, end });
        return bid;
      },
      bindScrollTransform(id, slot, spec) {
        const bid = nextBid++;
        boundTransforms.push({ id, bid, slot, spec });
        return bid;
      },
      unbindDerived(_id, bid) {
        unboundIds.push(bid);
      },
      destroy() {},
    };

    const pullEnabledSig = signal(true);
    const reducedSig = signal(false);
    const ctrlSig = signal<ScrollControllerHandle | null>(null);
    let refreshCount = 0;

    const app = mountLimApp(
      (s) => [
        VirtualGrid(s, {
          items: () => [{ id: 'a' }, { id: 'b' }],
          keyOf: (it) => it.id,
          columns: () => 2,
          rowHeight: () => 180,
          viewportHeight: () => 600,
          primary: true,
          pull: true,
          pullEnabled: pullEnabledSig,
          onPullRefresh: () => {
            refreshCount++;
          },
          onController: (c) => {
            ctrlSig(c.nativeController());
          },
          renderItem: () => LimNode({ style: fixed({}) }),
        }),
        PullRefreshIndicator(s, {
          controller: ctrlSig,
          width: () => 390,
          topOffset: () => 44,
          palette: () => LIGHT_PALETTE,
          reduced: reducedSig,
        }),
      ],
      { viewport: 0, root },
    );
    flushAll();

    // 1. Pull config matches exact Stage 1 defaults (deadzone 12, trigger 120, cancel 90, resistance 0.45, maxOffset 84, progressDistance 54)
    expect(createdPullConfigs).toHaveLength(1);
    expect(createdPullConfigs[0]).toMatchObject({
      deadzone: 12,
      triggerDistance: 120,
      cancelDistance: 90,
      resistance: 0.45,
      maxOffset: 84,
      progressDistance: 54,
      enabled: true,
    });

    // 2. All 4 120Hz native derived bindings registered on PullRefreshIndicator
    expect(boundRamps).toHaveLength(1);
    expect(boundRamps[0]).toMatchObject({
      source: 'pullProgress',
      from: 0,
      to: 1,
      start: 0,
      end: 1 / 3,
    });
    expect(boundTransforms.map((b) => b.spec)).toEqual([
      { kind: 'translate', source: 'pullOffset', axis: 'y' },
      {
        kind: 'scale',
        source: 'pullProgress',
        from: 0.72,
        to: 1.0,
        start: 0,
        end: 1 / 3,
        pivot: [20, 20],
      },
      {
        kind: 'rotate',
        source: 'pullProgress',
        fromDeg: 0,
        toDeg: 300,
        start: 0,
        end: 1,
        pivot: [9, 9],
      },
    ]);

    // 3. Reactive pullEnabled toggles native setPullEnabled
    const scrollId = ctrlSig()!.id!;
    pullEnabledSig(false);
    flushAll();
    pullEnabledSig(true);
    flushAll();
    expect(pullEnabledCalls).toEqual([
      { id: scrollId, enabled: false },
      { id: scrollId, enabled: true },
    ]);

    // 4. Indicator hidden at rest (only VirtualGrid mounted under root)
    expect(mock.core.engine.children(root)).toHaveLength(1);

    // 5. Edge event `pullActive: true` mounts 40x40 indicator + ElevationShadow + 36x36 circle + dual static Icon('refresh')
    dispatchScrollStateEvents([
      {
        id: scrollId,
        offset: [0, 0],
        targetOffset: [0, 0],
        viewport: [390, 600],
        content: [390, 1200],
        maxOffset: [0, 600],
        reason: 'drag',
        active: true,
        settled: false,
        pullActive: true,
        pullArmed: false,
        pullTriggered: false,
        pullOffset: 24,
      },
    ]);
    flushAll();
    expect(mock.core.engine.children(root)).toHaveLength(2);
    const indicatorRow = mock.core.engine.children(root)[1]!;
    const indicatorStyle = mock.getNodeStyle(indicatorRow)!;
    expect(indicatorStyle.justifyContent).toBe(mock.core.taffy.JustifyContent.Center);
    expect(indicatorStyle.inset?.left).toEqual(mock.core.taffy.LengthPercentageAuto.length(0));
    expect(indicatorStyle.inset?.right).toEqual(mock.core.taffy.LengthPercentageAuto.length(0));
    const picsAfterMount = mock.livePictureCount();

    // 6. Edge flip `pullArmed: true` cross-fades dual static refresh icons with ZERO Picture re-recording
    dispatchScrollStateEvents([
      {
        id: scrollId,
        offset: [0, 0],
        targetOffset: [0, 0],
        viewport: [390, 600],
        content: [390, 1200],
        maxOffset: [0, 600],
        reason: 'drag',
        active: true,
        settled: false,
        pullActive: true,
        pullArmed: true,
        pullTriggered: false,
        pullOffset: 54,
      },
    ]);
    flushAll();
    stepMockTweens(0.06);
    expect(mock.livePictureCount()).toBe(picsAfterMount);

    // 7. Release with `pullTriggered: true` fires onPullRefresh and starts 120ms ease retract
    dispatchScrollStateEvents([
      {
        id: scrollId,
        offset: [0, 0],
        targetOffset: [0, 0],
        viewport: [390, 600],
        content: [390, 1200],
        maxOffset: [0, 600],
        reason: 'drag',
        active: false,
        settled: true,
        pullActive: false,
        pullArmed: false,
        pullTriggered: true,
        pullOffset: 54,
      },
    ]);
    flushAll();
    expect(refreshCount).toBe(1);
    expect(mock.core.engine.children(root)).toHaveLength(2); // still retracting
    expect(resetPullCalls).toHaveLength(0);

    // Mid-retract interruption: re-entering `pullActive: true` cancels retract and keeps indicator mounted
    stepMockTweens(0.05);
    dispatchScrollStateEvents([
      {
        id: scrollId,
        offset: [0, 0],
        targetOffset: [0, 0],
        viewport: [390, 600],
        content: [390, 1200],
        maxOffset: [0, 600],
        reason: 'drag',
        active: true,
        settled: false,
        pullActive: true,
        pullArmed: false,
        pullTriggered: false,
        pullOffset: 20,
      },
    ]);
    flushAll();
    stepMockTweens(0.15);
    flushAll();
    expect(mock.core.engine.children(root)).toHaveLength(2);
    expect(resetPullCalls).toHaveLength(0);

    // Release without trigger -> 120ms retract completes, calls resetPull(), and unmounts indicator
    dispatchScrollStateEvents([
      {
        id: scrollId,
        offset: [0, 0],
        targetOffset: [0, 0],
        viewport: [390, 600],
        content: [390, 1200],
        maxOffset: [0, 600],
        reason: 'drag',
        active: false,
        settled: true,
        pullActive: false,
        pullArmed: false,
        pullTriggered: false,
        pullOffset: 20,
      },
    ]);
    flushAll();
    stepMockTweens(0.13);
    flushAll();
    expect(resetPullCalls).toEqual([scrollId]);
    expect(mock.core.engine.children(root)).toHaveLength(1);

    // 8. reducedMotion snaps immediately on release with zero retract frames
    reducedSig(true);
    dispatchScrollStateEvents([
      {
        id: scrollId,
        offset: [0, 0],
        targetOffset: [0, 0],
        viewport: [390, 600],
        content: [390, 1200],
        maxOffset: [0, 600],
        reason: 'drag',
        active: true,
        settled: false,
        pullActive: true,
        pullArmed: false,
        pullTriggered: false,
        pullOffset: 30,
      },
    ]);
    flushAll();
    expect(mock.core.engine.children(root)).toHaveLength(2);
    dispatchScrollStateEvents([
      {
        id: scrollId,
        offset: [0, 0],
        targetOffset: [0, 0],
        viewport: [390, 600],
        content: [390, 1200],
        maxOffset: [0, 600],
        reason: 'drag',
        active: false,
        settled: true,
        pullActive: false,
        pullArmed: false,
        pullTriggered: false,
        pullOffset: 30,
      },
    ]);
    flushAll();
    expect(resetPullCalls).toEqual([scrollId, scrollId]);
    expect(mock.core.engine.children(root)).toHaveLength(1);

    // Detaching controller explicitly unbinds all 4 native derived bindings before unmount
    ctrlSig(null);
    flushAll();
    expect(unboundIds).toHaveLength(4);

    app.unmount();
    flushDeferredDisposals();
    assertZeroLeaks(mock);
  });

  test('C2-2: CommentListPanel pure-image comment height estimate omits phantom 22dp text line', () => {
    const { mock, root } = setupMockCore();
    const interactions = createAppInteractions();
    const overlay = createTsOverlayStore(() => {});
    const discussion = createDiscussionStore({
      emitIntent: () => ({ ok: true }),
      overlay,
    });

    const baseItem = {
      rpid: 'img-1',
      memberMid: '101',
      memberName: 'ImageUser',
      memberAvatarAsset: 'm:av1',
      emotes: [],
      mentions: {},
      pictures: [{ assetKey: 'm:pic1', width: 1200, height: 800 }],
      ctime: 1700000000,
      location: 'Beijing',
      liked: false,
      likeCount: 5,
      upLiked: false,
      pinned: false,
      replyCount: 0,
      repliesPreview: [],
      canDelete: false,
    };

    const makeProj = (message: string): DiscussionProjection => ({
      frame: { x: 0, y: 0, width: 390, height: 600, top: 0, bottom: 0 },
      targetKey: '42:1',
      authenticated: true,
      showCommentBadges: false,
      sort: 'hot',
      total: 1,
      closed: false,
      commentsError: null,
      commentsMoreError: null,
      pinned: null,
      items: [{ ...baseItem, message }],
      loading: false,
      pending: false,
      appending: false,
      hasMore: false,
      focused: null,
      thread: null,
      emotes: { packages: [], recent: [], loading: false, error: false },
      postStatus: 'idle',
      postSeq: 0,
      issues: [],
    });

    discussion.sync(makeProj('一行文字评论'));
    let listCtrl: VirtualListController | null = null;
    const app = mountLimApp(
      (s) =>
        CommentListPanel(s, {
          store: discussion,
          overlay,
          width: () => 390,
          height: () => 600,
          narrow: () => true,
          coarse: () => false,
          palette: () => LIGHT_PALETTE,
          reduced: () => true,
          interactions: interactions.registry,
          hideHeader: true,
          showComposerBar: false,
          onListController: (c) => {
            listCtrl = c;
          },
        }),
      { viewport: 0, root },
    );
    flushAll();

    expect(listCtrl).not.toBeNull();
    const withOneLineTextH = listCtrl!.window().totalHeight;
    discussion.sync(makeProj('👩‍💻中'.repeat(120)));
    flushAll();
    expect(listCtrl!.window().totalHeight).toBe(withOneLineTextH);

    // Pure-image comment (`message: ''` or whitespace) must NOT add a phantom 22dp text line!
    discussion.sync(makeProj(''));
    flushAll();
    const pureImageH = listCtrl!.window().totalHeight;
    expect(pureImageH).toBe(withOneLineTextH - 22);

    discussion.sync(makeProj('   \n  '));
    flushAll();
    expect(listCtrl!.window().totalHeight).toBe(withOneLineTextH - 22);

    app.unmount();
    flushDeferredDisposals();
    assertZeroLeaks(mock);
  });

  test('C2-2: VirtualList backfills measured item heights via observeNodeLayout and compensates anchor scroll offset on upward scroll without jumping (standalone & externalScroll)', () => {
    const { mock, root } = setupMockCore();
    const nativeScroll = installNativeScrollEventMock();
    const t = mock.core.taffy;

    // 25 items initially estimated at 100dp, while actual rendered heights vary wildly (180dp / 70dp / 240dp)
    const items = signal(
      Array.from({ length: 25 }, (_, i) => ({
        id: `c-${i}`,
        estimatedH: 100,
        actualH: i % 3 === 0 ? 220 : i % 3 === 1 ? 80 : 150,
      })),
    );
    const actualHeightByNode = new Map<NodeHandle, number>();
    const origLayout = mock.core.engine.layout.bind(mock.core.engine);
    (mock.core.engine as { layout: typeof mock.core.engine.layout }).layout = (handle) => {
      const base = origLayout(handle);
      // Look up actual height stored on item wrapper's first child (or wrapper itself)
      const direct = actualHeightByNode.get(handle);
      if (direct !== undefined) return { ...base, width: 390, height: direct };
      const ch = mock.core.engine.children(handle);
      for (const c of ch) {
        const h = actualHeightByNode.get(c);
        if (h !== undefined) return { ...base, width: 390, height: h };
      }
      return base;
    };

    const baseObserved = observedLayoutCount();
    let listCtrl: VirtualListController | null = null;
    const app = mountLimApp(
      (s) =>
        VirtualList(s, {
          items,
          keyOf: (it) => it.id,
          itemHeightOf: (it) => it.estimatedH,
          gap: 0,
          overscan: 1,
          viewportHeight: () => 300,
          onController: (c) => {
            listCtrl = c;
          },
          renderItem: (_itemScope, item) =>
            LimNode({
              style: fixed({
                flexShrink: 0,
                size: { width: t.Dimension.percent(1), height: t.Dimension.auto() },
              }),
              onMountNode: (h) => {
                actualHeightByNode.set(h, item().actualH);
              },
              onUnmountNode: (h) => {
                actualHeightByNode.delete(h);
              },
            }),
        }),
      { viewport: 0, root },
    );
    flushAll();

    const ctrl = listCtrl!;
    const scrollId = ctrl.nativeController()!.id!;
    // 1. Measure mounted items 0..3 via syncObservedLayouts -> backfills actual heights (220, 80, 150, 220)
    syncObservedLayouts(0, true);
    flushAll();
    // Scrolling down past item 0 eviction boundary: topSpacer MUST equal measured actualH of item 0 (220), NOT estimate (100)!
    nativeScroll.emitEvent(scrollId, {
      offset: [0, 350],
      viewport: [390, 300],
      content: [390, 4000],
      reason: 'drag',
      active: true,
      settled: false,
    });
    flushAll();
    syncObservedLayouts(0, true);
    flushAll();
    expect(ctrl.window().startIndex).toBeGreaterThanOrEqual(1);
    expect(ctrl.window().topSpacer).toBe(220);

    app.unmount();
    flushDeferredDisposals();
    expect(observedLayoutCount()).toBe(baseObserved);

    // 2. ExternalScroll upward scroll anchor compensation: jump directly to mid-list (items above unmeasured),
    //    then slowly drag UP across overscan boundary so an unmeasured item above mounts with +120dp real height diff.
    //    Visible anchor item's screen Y (itemTop - scrollY) MUST stay invariant (0 jump)!
    const extItems = signal(
      Array.from({ length: 30 }, (_, i) => ({
        id: `ec-${i}`,
        estimatedH: 100,
        actualH: i === 11 ? 220 : 100, // item 11 is +120dp taller than estimate
      })),
    );
    const contentTop = 200;
    let extCtrl: VirtualListController | null = null;
    let outerCtrl: ScrollControllerHandle | null = null;
    const extApp = mountLimApp(
      (s) => {
        const outerSlot = createSlot(s, SlotKind.Vec2, [0, 0]);
        const outerCtrlSig = signal<ScrollControllerHandle | null>(null);
        return ScrollView(
          s,
          {
            axes: 'vertical',
            primary: true,
            scrollSlot: outerSlot.handle,
            height: () => 300,
            onScrollController: (c) => {
              outerCtrl = c;
              outerCtrlSig(c);
            },
          },
          VirtualList(s, {
            items: extItems,
            keyOf: (it) => it.id,
            itemHeightOf: (it) => it.estimatedH,
            gap: 0,
            overscan: 2,
            viewportHeight: () => 300,
            externalScroll: {
              controller: outerCtrlSig,
              scrollSlot: outerSlot.handle,
              contentTopOffset: () => contentTop,
              viewportHeight: () => 300,
            },
            onController: (c) => {
              extCtrl = c;
            },
            renderItem: (_itemScope, item) =>
              LimNode({
                style: fixed({
                  flexShrink: 0,
                  size: { width: t.Dimension.percent(1), height: t.Dimension.auto() },
                }),
                onMountNode: (h) => {
                  actualHeightByNode.set(h, item().actualH);
                },
                onUnmountNode: (h) => {
                  actualHeightByNode.delete(h);
                },
              }),
          }),
        );
      },
      { viewport: 0, root },
    );
    flushAll();

    const outerId = outerCtrl!.id!;
    // Jump directly to scrollY = 200 + 1500 = 1700 (firstVisible = 15, overscan 2 -> mounts 13..19; item 11 NOT mounted yet)
    nativeScroll.emitEvent(outerId, {
      offset: [0, 1700],
      viewport: [390, 300],
      content: [390, 3500],
      reason: 'jump',
      active: false,
      settled: true,
    });
    flushAll();
    syncObservedLayouts(0, true);
    flushAll();

    // Drag upward to scrollY = 1550 (local = 1350 -> firstVisible = 13, startIndex = 11 -> item 11 mounts above anchor 13!)
    // Before layout measurement: anchor item 13 top = contentTop (200) + 1300 = 1500 -> screenY = 1500 - 1550 = -50dp
    nativeScroll.emitEvent(outerId, {
      offset: [0, 1550],
      viewport: [390, 300],
      content: [390, 3500],
      reason: 'drag',
      active: true,
      settled: false,
    });
    flushAll();
    expect(extCtrl!.window().startIndex).toBe(11);

    // Measure item 11 (actualH = 220 vs estimatedH = 100 -> delta = +120dp above visible anchor 13!)
    syncObservedLayouts(0, true);
    flushAll();

    // External scroll offset MUST be compensated by +120dp (1550 -> 1670) so anchor item 13 stays at screenY = -50dp (0 jump!)
    expect(outerCtrl!.offset()[1]).toBe(1670);
    expect(extCtrl!.offsetY()).toBe(1670);

    extApp.unmount();
    flushDeferredDisposals();
    expect(observedLayoutCount()).toBe(baseObserved);
    assertZeroLeaks(mock);
  });

  test('C2-5: PullRefreshIndicator keeps gesture alive when pulled back to pullOffset==0 deadzone with pullEngaged=true and triggers refresh on re-pull', () => {
    const { mock, root } = setupMockCore();
    const resetPullCalls: number[] = [];
    let nextId = 1;
    let nextBid = 1;

    g.__lim_scroll = {
      create() {
        return nextId++;
      },
      setBounds() {},
      scrollTo() {},
      animateTo() {},
      cancel() {},
      offset: () => [0, 0],
      subscribe() {},
      unsubscribe() {},
      setEventThreshold() {},
      setPullEnabled() {},
      resetPull(id) {
        resetPullCalls.push(id);
      },
      bindScrollRamp() {
        return nextBid++;
      },
      bindScrollTransform() {
        return nextBid++;
      },
      unbindDerived() {},
      destroy() {},
    };

    const ctrlSig = signal<ScrollControllerHandle | null>(null);
    let refreshCount = 0;

    const app = mountLimApp(
      (s) => [
        VirtualGrid(s, {
          items: () => [{ id: 'a' }],
          keyOf: (it) => it.id,
          columns: () => 1,
          rowHeight: () => 180,
          viewportHeight: () => 600,
          primary: true,
          pull: true,
          onPullRefresh: () => {
            refreshCount++;
          },
          onController: (c) => ctrlSig(c.nativeController()),
          renderItem: () => LimNode({ style: fixed({}) }),
        }),
        PullRefreshIndicator(s, {
          controller: ctrlSig,
          width: () => 390,
          topOffset: () => 44,
          palette: () => LIGHT_PALETTE,
          reduced: () => false,
        }),
      ],
      { viewport: 0, root },
    );
    flushAll();

    const scrollId = ctrlSig()!.id!;
    // 1. User pulls down past deadzone
    dispatchScrollStateEvents([
      {
        id: scrollId,
        offset: [0, 0],
        targetOffset: [0, 0],
        viewport: [390, 600],
        content: [390, 1200],
        maxOffset: [0, 600],
        reason: 'drag',
        active: true,
        settled: false,
        pullActive: true,
        pullEngaged: true,
        pullArmed: false,
        pullTriggered: false,
        pullOffset: 30,
      },
    ]);
    flushAll();
    expect(mock.core.engine.children(root)).toHaveLength(2);

    // 2. Finger pushes back into deadzone (pullOffset==0, pullActive=false), STILL touching (pullEngaged=true):
    //    MUST NOT start retract, MUST NOT call resetPull(), MUST keep indicator mounted!
    dispatchScrollStateEvents([
      {
        id: scrollId,
        offset: [0, 0],
        targetOffset: [0, 0],
        viewport: [390, 600],
        content: [390, 1200],
        maxOffset: [0, 600],
        reason: 'drag',
        active: true,
        settled: false,
        pullActive: false,
        pullEngaged: true,
        pullArmed: false,
        pullTriggered: false,
        pullOffset: 0,
      },
    ]);
    flushAll();
    stepMockTweens(0.2);
    flushAll();
    expect(resetPullCalls).toHaveLength(0);
    expect(mock.core.engine.children(root)).toHaveLength(2);

    // 3. Same gesture pulls down again >= 120dp -> arms and triggers refresh on release!
    dispatchScrollStateEvents([
      {
        id: scrollId,
        offset: [0, 0],
        targetOffset: [0, 0],
        viewport: [390, 600],
        content: [390, 1200],
        maxOffset: [0, 600],
        reason: 'drag',
        active: true,
        settled: false,
        pullActive: true,
        pullEngaged: true,
        pullArmed: true,
        pullTriggered: false,
        pullOffset: 54,
      },
    ]);
    flushAll();
    expect(resetPullCalls).toHaveLength(0);

    dispatchScrollStateEvents([
      {
        id: scrollId,
        offset: [0, 0],
        targetOffset: [0, 0],
        viewport: [390, 600],
        content: [390, 1200],
        maxOffset: [0, 600],
        reason: 'drag',
        active: false,
        settled: true,
        pullActive: false,
        pullEngaged: false,
        pullArmed: false,
        pullTriggered: true,
        pullOffset: 54,
      },
    ]);
    flushAll();
    expect(refreshCount).toBe(1);
    expect(resetPullCalls).toHaveLength(0); // retracting 120ms first
    stepMockTweens(0.13);
    flushAll();
    expect(resetPullCalls).toEqual([scrollId]);
    expect(mock.core.engine.children(root)).toHaveLength(1);

    app.unmount();
    flushDeferredDisposals();
    assertZeroLeaks(mock);
  });

  test('C2-6: PullRefreshIndicator runs 120ms ease retract before calling resetPull when pullEngaged flips true->false on cancel or release', () => {
    const { mock, root } = setupMockCore();
    const resetPullCalls: number[] = [];
    let nextId = 1;
    let nextBid = 1;

    g.__lim_scroll = {
      create() {
        return nextId++;
      },
      setBounds() {},
      scrollTo() {},
      animateTo() {},
      cancel() {},
      offset: () => [0, 0],
      subscribe() {},
      unsubscribe() {},
      setEventThreshold() {},
      setPullEnabled() {},
      resetPull(id) {
        resetPullCalls.push(id);
      },
      bindScrollRamp() {
        return nextBid++;
      },
      bindScrollTransform() {
        return nextBid++;
      },
      unbindDerived() {},
      destroy() {},
    };

    const ctrlSig = signal<ScrollControllerHandle | null>(null);
    const app = mountLimApp(
      (s) => [
        ScrollView(s, {
          axes: 'vertical',
          height: () => 600,
          pull: true,
          onScrollController: (c) => ctrlSig(c),
        }),
        PullRefreshIndicator(s, {
          controller: ctrlSig,
          width: () => 390,
          topOffset: () => 44,
          palette: () => LIGHT_PALETTE,
          reduced: () => false,
        }),
      ],
      { viewport: 0, root },
    );
    flushAll();

    const scrollId = ctrlSig()!.id!;
    // Engage gesture in deadzone -> pull down -> push back into deadzone (pullActive=false, pullEngaged=true)
    // -> system cancel while engaged (pullEngaged: true -> false with pullOffset=36)
    dispatchScrollStateEvents([
      {
        id: scrollId,
        offset: [0, 0],
        targetOffset: [0, 0],
        viewport: [390, 600],
        content: [390, 1200],
        maxOffset: [0, 600],
        reason: 'drag',
        active: true,
        settled: false,
        pullActive: false,
        pullEngaged: true,
        pullArmed: false,
        pullTriggered: false,
        pullOffset: 36,
      },
    ]);
    flushAll();
    expect(mock.core.engine.children(root)).toHaveLength(2);

    // System cancel: pullEngaged flips true -> false with preserved pullOffset=36
    dispatchScrollStateEvents([
      {
        id: scrollId,
        offset: [0, 0],
        targetOffset: [0, 0],
        viewport: [390, 600],
        content: [390, 1200],
        maxOffset: [0, 600],
        reason: 'drag',
        active: false,
        settled: true,
        pullActive: false,
        pullEngaged: false,
        pullArmed: false,
        pullTriggered: false,
        pullOffset: 36,
      },
    ]);
    flushAll();

    // During the 120ms retract animation: indicator stays mounted and resetPull is NOT called prematurely!
    stepMockTweens(0.06);
    flushAll();
    expect(mock.core.engine.children(root)).toHaveLength(2);
    expect(resetPullCalls).toHaveLength(0);

    // After 120ms ease retract settles: resetPull() is called and indicator unmounts cleanly
    stepMockTweens(0.08);
    flushAll();
    expect(resetPullCalls).toEqual([scrollId]);
    expect(mock.core.engine.children(root)).toHaveLength(1);

    app.unmount();
    flushDeferredDisposals();
    assertZeroLeaks(mock);
  });
});
