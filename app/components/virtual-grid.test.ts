import { afterEach, describe, expect, test } from 'bun:test';
import { ClipScope, HitMode } from '@lim/ui-core';
import type {
  LimCoreGlobal,
  NodeHandle,
  ReactivePictureHandle,
  TaffyStyleFull,
} from '@lim/ui-core';
import {
  LimNode,
  fixed,
  flushAll,
  flushDeferredDisposals,
  mountLimApp,
  signal,
} from '@lim/signals-runtime';
import type { LimTextGlobal, ParagraphSpec, PointerDetail } from '@lim/signals-widgets';
import { createStrictMockLimCore } from '../../lim/bindings/js/signals-runtime/tests/mockLimCore';
import { createAppInteractions } from '../native/interactions';
import type { LimMediaImageGlobal } from '../native/mediaImage';
import type { ElasticCreateParams, LimMotionGlobal } from '../native/motion';
import type { LimScrollGlobal } from '../native/scroll';
import { SCALE } from '../theme/motion';
import { DARK_PALETTE, LIGHT_PALETTE, RADIUS, color4f } from '../theme/tokens';
import type { ThemePalette } from '../theme/tokens';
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
import { VirtualList, computeLinearWindow } from './VirtualList';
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
  let nextId = 1;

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

  return { events, liveElastics };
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

afterEach(() => {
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
    const initialWin = ctrl.window();
    expect(initialWin.startIndex).toBe(0);
    expect(initialWin.endIndex).toBe(9); // ceil(600/90)=7 visible + 2 overscan = 9
    expect(mountedKeys.size).toBe(9);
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
    expect(disposedKeys).toHaveLength(9);
    expect(disposedKeys).toContain('row-0');
    expect(disposedKeys).toContain('row-8');
    expect(mountedKeys.has('row-0')).toBe(false);
    expect(mountedKeys.has('row-100')).toBe(true);
    expect(mountedKeys.size).toBe(ctrl.window().endIndex - ctrl.window().startIndex);
    expect(endReachedCalls).toBe(0);

    // scrollToIndex updates both native controller and visible slice.
    ctrl.scrollToIndex(500, true);
    flushAll();
    expect(scrollCapture.calls).toContain(`animateTo:1:0,${500 * 90}`);
    expect(ctrl.offsetY()).toBe(500 * 90);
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

    // Jump to item 500 -> row 100 in 5-col grid -> old items disposed!
    ctrl.scrollToIndex(500);
    flushAll();
    expect(ctrl.offsetY()).toBe(100 * 240);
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
    expect(h320).toBe(180 + 72);
    expect(computeVideoCardHeight(0)).toBe(72);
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
    expect(coverVisual.clip).toBe(ClipScope.Children);
    expect(coverVisual.transform).toBeDefined();
    expect(coverVisual.shape).toEqual({
      kind: 'RRect',
      rect: { x: 0, y: 0, width: 320, height: 180 },
      radius: RADIUS.cover,
    });

    // Cover children: [Image, progressBar, topBadge, playCountBadge, durationBadge]
    const coverChildren = mock.core.engine.children(coverContainer!);
    expect(coverChildren).toHaveLength(5);

    const progressNode = coverChildren[1]!;
    const topBadgeNode = coverChildren[2]!;
    const playBadgeNode = coverChildren[3]!;
    const durationBadgeNode = coverChildren[4]!;

    expect((mock.getNodeStyle(progressNode) as TaffyStyleFull).position).toBe(t.Position.Absolute);
    expect((mock.getNodeStyle(topBadgeNode) as TaffyStyleFull).position).toBe(t.Position.Absolute);

    const playBadgeStyle = mock.getNodeStyle(playBadgeNode) as TaffyStyleFull;
    expect(playBadgeStyle.position).toBe(t.Position.Absolute);
    expect(playBadgeStyle.inset.left).toEqual(t.LengthPercentageAuto.length(6));
    expect(playBadgeStyle.inset.bottom).toEqual(t.LengthPercentageAuto.length(9));
    // Play badge contains play icon + 11dp white text on #0e0f12b8 shade.
    const playBadgeChildren = mock.core.engine.children(playBadgeNode);
    expect(playBadgeChildren).toHaveLength(2);
    expect(textCapture.specsByNode.get(playBadgeChildren[1]!)?.text).toBe('125.7万');
    expect(textCapture.specsByNode.get(playBadgeChildren[1]!)?.fontSize).toBe(11);
    expect(mock.getNodeVisual(playBadgeNode)?.underlay?.[0]).toMatchObject({
      op: 'shape',
      paint: { color: color4f('#0e0f12b8') },
    });

    const durationBadgeStyle = mock.getNodeStyle(durationBadgeNode) as TaffyStyleFull;
    expect(durationBadgeStyle.position).toBe(t.Position.Absolute);
    expect(durationBadgeStyle.inset.right).toEqual(t.LengthPercentageAuto.length(6));
    expect(durationBadgeStyle.inset.bottom).toEqual(t.LengthPercentageAuto.length(9));
    const durationTextNode = mock.core.engine.children(durationBadgeNode)[0]!;
    expect(textCapture.specsByNode.get(durationTextNode)?.text).toBe('12:34');

    // Clearing progress lowers badge bottom inset back from 9dp to 6dp.
    progressSig(null);
    flushAll();
    expect((mock.getNodeStyle(playBadgeNode) as TaffyStyleFull).inset.bottom).toEqual(
      t.LengthPercentageAuto.length(6),
    );
    expect((mock.getNodeStyle(durationBadgeNode) as TaffyStyleFull).inset.bottom).toEqual(
      t.LengthPercentageAuto.length(6),
    );

    // Caption column: [titleText, authorRow]
    const [titleNode, authorRowNode] = mock.core.engine.children(captionCol!);
    expect(textCapture.specsByNode.get(titleNode!)?.maxLines).toBe(2);
    expect(textCapture.specsByNode.get(titleNode!)?.fontSize).toBe(14);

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
