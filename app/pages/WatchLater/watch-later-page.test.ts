import { afterEach, describe, expect, test } from 'bun:test';
import { flushAll, mountLimApp, signal, type MountedLimApp } from '@lim/signals-runtime';
import type {
  AnyPictureHandle,
  Dim,
  LimCoreGlobal,
  Matrix3,
  NativePictureCmd,
  NodeHandle,
  PaintInput,
  PictureHandle,
  ReactivePictureHandle,
  SlotHandle,
} from '@lim/ui-core';
import {
  A11yRole,
  InteractionRegistry,
  resetA11yRegistry,
  type LimA11yGlobal,
  type LimA11yNodeSpec,
  type LimHostIoGlobal,
  type PointerDetail,
} from '@lim/signals-widgets';
import { createStrictMockLimCore } from '../../../lim/bindings/js/signals-runtime/tests/mockLimCore';
import { computeVirtualSyncThreshold, type VirtualListController } from '../../components';
import type { LoadFailure } from '../../contracts/loadFailure';
import type { LibraryVideoItemProjection } from '../../contracts/library';
import type { PageFrame } from '../../contracts/page';
import type { WatchLaterProjection } from '../../contracts/watchLater';
import { observedLayoutCount, syncObservedLayouts } from '../../native/layoutMeasure';
import type { LimMediaImageGlobal, MediaImageBindOptions } from '../../native/mediaImage';
import type { LimMotionGlobal } from '../../native/motion';
import {
  clearPrimaryScrolls,
  clearScrollOffsetObservers,
  getPrimaryScrollId,
  notifyScrollOffsets,
  type LimScrollGlobal,
} from '../../native/scroll';
import { setTestUiIntentSink, type UiIntent } from '../../native/uiIntents';
import {
  WATCH_LATER_AUTH_GATE,
  buildWatchLaterRows,
  computeWatchLaterColumns,
  createWatchLaterStore,
  formatWatchLaterVideoItem,
} from '../../stores/watchLater';
import { createTsOverlayStore } from '../../stores/overlay';
import {
  DARK_PALETTE,
  HIT_TARGET_MIN,
  LIGHT_PALETTE,
  color4f,
  edgeMargin,
} from '../../theme/tokens';
import {
  WATCH_LATER_DESKTOP_ROW_GAP,
  WATCH_LATER_GATE_DEFAULT_ACTION,
  WATCH_LATER_GATE_DEFAULT_HINT,
  WATCH_LATER_MAX_WIDTH,
  WATCH_LATER_MOBILE_COVER_WIDTH,
  WATCH_LATER_SKELETON_COUNT,
  WATCH_LATER_SMALL_COVER_WIDTH,
  WATCH_LATER_TOOLBAR_HEIGHT,
  WATCH_LATER_UNAVAILABLE_BADGE,
  WATCH_LATER_UNAVAILABLE_SUBTITLE,
  WatchLaterView,
  estimateWatchLaterRowHeight,
  mountWatchLaterPage,
  resolveWatchLaterCoverWidth,
  type WatchLaterPageAddress,
} from './view';

interface TestGlobals {
  __lim_core?: LimCoreGlobal | undefined;
  __lim_host_io?: LimHostIoGlobal | undefined;
  __lim_a11y?: LimA11yGlobal | undefined;
  __lim_scroll?: LimScrollGlobal | undefined;
  __lim_motion?: LimMotionGlobal | undefined;
  __lim_media_image?: LimMediaImageGlobal | undefined;
}

const g = globalThis as unknown as TestGlobals;

interface DimLike {
  readonly tag?: string;
  readonly value?: number;
}

function dimLength(dim: Dim | undefined): number | undefined {
  if (dim === undefined) return undefined;
  const raw = dim as unknown as DimLike;
  return raw.tag === 'length' ? raw.value : undefined;
}

function makeFrame(width: number, height: number, maxContent?: number): PageFrame {
  const edge = edgeMargin(width);
  const available = Math.max(1, width - edge * 2);
  const limit = maxContent ?? WATCH_LATER_MAX_WIDTH;
  const contentWidth = Math.min(available, limit);
  const x = edge + (available - contentWidth) / 2;
  const top = edge;
  const bottom = width <= 750 ? 96 : 0;
  return {
    x,
    y: top,
    width: contentWidth,
    height: Math.max(1, height - top - bottom),
    top,
    bottom,
  };
}

function makeVideoItem(
  overrides: Partial<LibraryVideoItemProjection> = {},
): LibraryVideoItemProjection {
  const index = overrides.index ?? 0;
  const unavailable = overrides.unavailable ?? false;
  const canOpen = overrides.canOpen ?? true;
  return {
    index,
    id: `BV1TEST${String(index).padStart(4, '0')}`,
    mediaKey: `BV1TEST${String(index).padStart(4, '0')}`,
    coverAsset: `m:cover-${index}`,
    title: `测试稍后再看视频标题 #${index}`,
    author: `UP主${index}`,
    authorId: `${10000 + index}`,
    durationMs: 754_000,
    positionMs: 301_600,
    playCount: 123_000,
    watchedAtMs: 0,
    order: 0,
    business: 'archive',
    badge: '',
    showTitle: '',
    watched: false,
    unavailable,
    liveOnline: false,
    canOpen,
    canPlay: !unavailable && canOpen,
    canOrganize: false,
    canRemove: true,
    ...overrides,
  };
}

function makeUnavailableItem(
  overrides: Partial<LibraryVideoItemProjection> = {},
): LibraryVideoItemProjection {
  const index = overrides.index ?? 99;
  return makeVideoItem({
    index,
    id: `BV1DEAD${String(index).padStart(4, '0')}`,
    mediaKey: `BV1DEAD${String(index).padStart(4, '0')}`,
    coverAsset: '',
    title: `已失效稿件 #${index}`,
    author: '',
    authorId: '',
    durationMs: 0,
    positionMs: 0,
    playCount: 0,
    watched: false,
    unavailable: true,
    canOpen: false,
    canRemove: true,
    ...overrides,
  });
}

function makeProjection(overrides: Partial<WatchLaterProjection> = {}): WatchLaterProjection {
  const items = overrides.items ?? [];
  const totalCount = overrides.totalCount ?? items.length;
  return {
    authRequired: false,
    loading: false,
    pending: false,
    filterPending: false,
    totalCount,
    items,
    coarse: false,
    initialScrollY: 0,
    ...overrides,
  };
}

interface SpringEvent {
  readonly id: number;
  readonly kind: 'snap' | 'target';
  readonly value: number;
}

interface ElasticEvent {
  readonly id: number;
  readonly kind: 'snap' | 'target';
  readonly sx: number;
  readonly sy: number;
  readonly tx: number;
  readonly ty: number;
}

interface MediaBindingRecord {
  readonly node: NodeHandle;
  readonly assetKey: string;
  readonly role: string;
  readonly opts?: MediaImageBindOptions | undefined;
}

function makeSecondaryPointer(x: number, y: number): PointerDetail {
  return {
    pointerId: 1,
    device: 'mouse',
    phase: 'up',
    viewportPos: [x, y],
    downPos: [x, y],
    localPos: [4, 4],
    timestampSecs: 1,
    shift: false,
    secondary: true,
  };
}

function paintColorOf(
  paint: PaintInput | undefined,
): readonly [number, number, number, number] | undefined {
  if (paint === undefined || typeof paint !== 'object' || !('color' in paint)) {
    return undefined;
  }
  return paint.color as readonly [number, number, number, number] | undefined;
}

interface TestHarness {
  readonly mock: ReturnType<typeof createStrictMockLimCore>;
  readonly root: NodeHandle;
  readonly interactions: InteractionRegistry;
  readonly a11yNodes: Map<NodeHandle, LimA11yNodeSpec>;
  readonly activeSlots: Set<SlotHandle>;
  readonly activeScrolls: Set<number>;
  readonly scrollThresholds: Map<number, number>;
  readonly rectTweens: Map<number, SlotHandle<'vec4'>>;
  readonly rectEvents: { kind: 'snap' | 'target'; x: number }[];
  readonly fadeEvents: SpringEvent[];
  readonly scalarTweens: Map<number, SlotHandle<'scalar'>>;
  readonly activeElastics: Set<number>;
  readonly activeSprings: Set<number>;
  readonly activeMediaBindings: Map<number, MediaBindingRecord>;
  readonly activeCapabilities: Map<NodeHandle, number>;
  readonly springEvents: SpringEvent[];
  readonly elasticEvents: ElasticEvent[];
  getPictureCommands(handle: AnyPictureHandle): readonly NativePictureCmd[] | undefined;
  findA11yNodes(predicate: (spec: LimA11yNodeSpec) => boolean): NodeHandle[];
  walkSubtree(node: NodeHandle): NodeHandle[];
  cleanup(): void;
}

function setupHarness(width = 1280, height = 800): TestHarness {
  const mock = createStrictMockLimCore();
  const pictureCommands = new Map<AnyPictureHandle, readonly NativePictureCmd[]>();
  const activeSlots = new Set<SlotHandle>();
  const origCreateSlot = mock.core.engine.createSlot.bind(mock.core.engine);
  const origDestroySlot = mock.core.engine.destroySlot.bind(mock.core.engine);
  (
    mock.core.engine as {
      createSlot: typeof mock.core.engine.createSlot;
      destroySlot: typeof mock.core.engine.destroySlot;
    }
  ).createSlot = ((
    kind: Parameters<typeof origCreateSlot>[0],
    initial: Parameters<typeof origCreateSlot>[1],
  ) => {
    const slot = origCreateSlot(kind, initial);
    activeSlots.add(slot);
    return slot;
  }) as typeof mock.core.engine.createSlot;
  (
    mock.core.engine as {
      destroySlot: typeof mock.core.engine.destroySlot;
    }
  ).destroySlot = (slot) => {
    activeSlots.delete(slot);
    origDestroySlot(slot);
  };
  const origRecordPicture = mock.core.skia.recordPicture.bind(mock.core.skia);
  const origDestroyPicture = mock.core.skia.destroyPicture.bind(mock.core.skia);
  (
    mock.core.skia as {
      recordPicture: typeof mock.core.skia.recordPicture;
      destroyPicture: typeof mock.core.skia.destroyPicture;
    }
  ).recordPicture = (cmds, cullRect) => {
    const handle = origRecordPicture(cmds, cullRect);
    pictureCommands.set(handle, cmds);
    return handle;
  };
  (
    mock.core.skia as {
      destroyPicture: typeof mock.core.skia.destroyPicture;
    }
  ).destroyPicture = (handle) => {
    pictureCommands.delete(handle as PictureHandle);
    origDestroyPicture(handle);
  };
  g.__lim_core = mock.core;
  const root = mock.core.engine.createViewport(1, { width, height }, 2);

  const a11yNodes = new Map<NodeHandle, LimA11yNodeSpec>();
  const activeCapabilities = new Map<NodeHandle, number>();
  const activeScrolls = new Set<number>();
  const scrollThresholds = new Map<number, number>();
  const activeElastics = new Set<number>();
  const activeSprings = new Set<number>();
  const activeMediaBindings = new Map<number, MediaBindingRecord>();
  const springEvents: SpringEvent[] = [];
  const elasticEvents: ElasticEvent[] = [];

  const scrollOffsets = new Map<number, readonly [number, number]>();
  const springSlots = new Map<number, SlotHandle<'scalar'>>();
  const elasticSlots = new Map<
    number,
    {
      readonly slot: SlotHandle<'matrix'>;
      readonly px: number;
      readonly py: number;
    }
  >();

  let nextScrollId = 1;
  let nextElasticId = 1;
  let nextSpringId = 1;
  let nextMediaId = 1;

  g.__lim_host_io = {
    setNodeCapabilities(node, bits) {
      if (bits > 0) activeCapabilities.set(node, bits);
      else activeCapabilities.delete(node);
    },
    clearNodeCapabilities(node) {
      activeCapabilities.delete(node);
    },
  };

  g.__lim_a11y = {
    setNode(node, spec) {
      a11yNodes.set(node, spec);
    },
    removeNode(node) {
      a11yNodes.delete(node);
    },
    setFocus() {},
    setTitle() {},
    announce() {},
    isActive: () => true,
    nodeCount: () => a11yNodes.size,
    setActionHandler() {},
  };

  g.__lim_scroll = {
    create(_slot, config) {
      const id = nextScrollId++;
      activeScrolls.add(id);
      scrollOffsets.set(id, config?.initialOffset ?? [0, 0]);
      return id;
    },
    setBounds() {},
    scrollTo(id, offset) {
      scrollOffsets.set(id, offset);
    },
    animateTo(id, target) {
      scrollOffsets.set(id, target);
    },
    cancel() {},
    offset: (id) => scrollOffsets.get(id) ?? [0, 0],
    subscribe(id, threshold) {
      if (threshold !== undefined) {
        scrollThresholds.set(id, threshold);
      }
    },
    unsubscribe(id) {
      scrollThresholds.delete(id);
    },
    setEventThreshold(id, threshold) {
      scrollThresholds.set(id, threshold);
    },
    destroy(id) {
      activeScrolls.delete(id);
      scrollOffsets.delete(id);
      scrollThresholds.delete(id);
    },
  };

  function writeElasticMatrix(id: number, sx: number, sy: number, tx: number, ty: number): void {
    const rec = elasticSlots.get(id);
    if (!rec) return;
    const mat: Matrix3 =
      sx === 1 && sy === 1 && tx === 0 && ty === 0
        ? [1, 0, 0, 0, 1, 0, 0, 0, 1]
        : [sx, 0, rec.px * (1 - sx) + tx, 0, sy, rec.py * (1 - sy) + ty, 0, 0, 1];
    mock.core.engine.setSlot(rec.slot, mat);
  }

  const rectTweens = new Map<number, SlotHandle<'vec4'>>();
  const rectEvents: { kind: 'snap' | 'target'; x: number }[] = [];
  const fadeEvents: SpringEvent[] = [];
  const scalarTweens = new Map<number, SlotHandle<'scalar'>>();
  let nextTweenId = 1;
  g.__lim_motion = {
    createVec4Tween(slot) {
      const id = nextTweenId++;
      rectTweens.set(id, slot);
      return id;
    },
    startVec4Tween(id, value) {
      rectEvents.push({ kind: 'target', x: value[0] });
      mock.core.engine.setSlot(rectTweens.get(id)!, value);
      return 1;
    },
    snapVec4Tween(id, value) {
      rectEvents.push({ kind: 'snap', x: value[0] });
      mock.core.engine.setSlot(rectTweens.get(id)!, value);
    },
    createScalarTween(slot) {
      const id = nextTweenId++;
      scalarTweens.set(id, slot);
      return id;
    },
    startScalarTween(id, target, options) {
      if (options?.from !== undefined) fadeEvents.push({ kind: 'snap', value: options.from, id });
      fadeEvents.push({ kind: 'target', value: target, id });
      mock.core.engine.setSlot(scalarTweens.get(id)!, target);
      return 1;
    },
    snapScalarTween(id, value) {
      fadeEvents.push({ kind: 'snap', value, id });
      mock.core.engine.setSlot(scalarTweens.get(id)!, value);
    },
    cancelTween() {},
    destroyTween(id) {
      rectTweens.delete(id);
      scalarTweens.delete(id);
    },

    createSpring(slot, params) {
      const id = nextSpringId++;
      activeSprings.add(id);
      springSlots.set(id, slot);
      mock.core.engine.setSlot(slot, params.initial ?? 0);
      return id;
    },
    setSpringTarget(id, target) {
      springEvents.push({ id, kind: 'target', value: target });
      const slot = springSlots.get(id);
      if (slot) mock.core.engine.setSlot(slot, target);
    },
    snapSpring(id, value) {
      springEvents.push({ id, kind: 'snap', value });
      const slot = springSlots.get(id);
      if (slot) mock.core.engine.setSlot(slot, value);
    },
    impulseSpring() {},
    destroySpring(id) {
      activeSprings.delete(id);
      springSlots.delete(id);
    },
    createLiquidLens: () => 0,
    setLensTarget() {},
    snapLens() {},
    impulseLens() {},
    destroyLiquidLens() {},
    createHero: () => 0,
    setHeroState() {},
    impulseHero() {},
    destroyHero() {},
    createElastic(matrixSlot, _energySlot, params) {
      const id = nextElasticId++;
      activeElastics.add(id);
      elasticSlots.set(id, {
        slot: matrixSlot,
        px: params.pivotX ?? 0,
        py: params.pivotY ?? 0,
      });
      writeElasticMatrix(id, 1, 1, 0, 0);
      return id;
    },
    setElasticTarget(id, sx, sy, tx, ty) {
      elasticEvents.push({ id, kind: 'target', sx, sy, tx, ty });
      writeElasticMatrix(id, sx, sy, tx, ty);
    },
    impulseElastic() {},
    snapElastic(id, sx, sy, tx, ty) {
      elasticEvents.push({ id, kind: 'snap', sx, sy, tx, ty });
      writeElasticMatrix(id, sx, sy, tx, ty);
    },
    destroyElastic(id) {
      activeElastics.delete(id);
      elasticSlots.delete(id);
    },
    createClock: () => 0,
    setClockRunning() {},
    destroyClock() {},
    isActive: () => false,
    hasActiveAnimations: () => false,
  };

  g.__lim_media_image = {
    bind(node, assetKey, role, _imageSlot, _alphaSlot, opts) {
      const id = nextMediaId++;
      activeMediaBindings.set(id, { node, assetKey, role, opts });
      const picture = mock.core.skia.recordPicture([]) as unknown as ReactivePictureHandle;
      return { id, picture };
    },
    update(id, assetKey, role, opts) {
      const prev = activeMediaBindings.get(id);
      if (!prev) return false;
      activeMediaBindings.set(id, { node: prev.node, assetKey, role, opts });
      return true;
    },
    unbind(id) {
      return activeMediaBindings.delete(id);
    },
  };

  const interactions = new InteractionRegistry();

  function walkSubtree(node: NodeHandle): NodeHandle[] {
    const result: NodeHandle[] = [node];
    for (const child of mock.core.engine.children(node)) {
      result.push(...walkSubtree(child));
    }
    return result;
  }

  function findA11yNodes(predicate: (spec: LimA11yNodeSpec) => boolean): NodeHandle[] {
    const matches: NodeHandle[] = [];
    for (const [node, spec] of a11yNodes) {
      if (!mock.core.engine.containsNode(node)) continue;
      if (predicate(spec)) matches.push(node);
    }
    return matches;
  }

  function cleanup(): void {
    setTestUiIntentSink(null);
    clearPrimaryScrolls();
    clearScrollOffsetObservers();
    interactions.clearAll();
    resetA11yRegistry();
    g.__lim_media_image = undefined;
    g.__lim_motion = undefined;
    g.__lim_scroll = undefined;
    g.__lim_a11y = undefined;
    g.__lim_host_io = undefined;
    g.__lim_core = undefined;
  }

  return {
    mock,
    root,
    interactions,
    a11yNodes,
    activeSlots,
    activeScrolls,
    scrollThresholds,
    rectTweens,
    rectEvents,
    fadeEvents,
    scalarTweens,
    activeElastics,
    activeSprings,
    activeMediaBindings,
    activeCapabilities,
    springEvents,
    elasticEvents,
    getPictureCommands: (handle) => pictureCommands.get(handle),
    findA11yNodes,
    walkSubtree,
    cleanup,
  };
}

function assertZeroLeaks(harness: TestHarness): void {
  flushAll();
  expect(harness.mock.liveNodeCount()).toBe(1); // Only the root viewport node remains
  expect(harness.mock.core.engine.slotCount()).toBe(0);
  expect(harness.activeSlots.size).toBe(0);
  expect(harness.mock.livePictureCount()).toBe(0);
  expect(harness.mock.liveReactiveCount()).toBe(0);
  expect(harness.mock.liveEffectCount()).toBe(0);
  expect(harness.activeScrolls.size).toBe(0);
  expect(getPrimaryScrollId()).toBeNull();
  expect(harness.rectTweens.size).toBe(0);
  expect(harness.activeElastics.size).toBe(0);
  expect(harness.scalarTweens.size).toBe(0);
  expect(harness.activeSprings.size).toBe(0);
  expect(harness.activeMediaBindings.size).toBe(0);
  expect(harness.activeCapabilities.size).toBe(0);
  expect(
    Array.from(harness.a11yNodes.values()).filter(
      (spec) => spec.role === A11yRole.Button || spec.role === A11yRole.Tab,
    ),
  ).toHaveLength(0);
  expect(
    Array.from(harness.a11yNodes.keys()).filter((node) =>
      harness.mock.core.engine.containsNode(node),
    ),
  ).toHaveLength(0);
  expect(observedLayoutCount()).toBe(0);
}

let activeApp: MountedLimApp | null = null;
let activeHarness: TestHarness | null = null;

afterEach(() => {
  if (activeApp !== null) {
    activeApp.unmount();
    activeApp = null;
  }
  if (activeHarness !== null) {
    activeHarness.cleanup();
    activeHarness = null;
  }
});

describe('WatchLaterStore domain state, playableCount, and pure row builder', () => {
  test('computeWatchLaterColumns and buildWatchLaterRows pack items cleanly across breakpoints', () => {
    // Mobile <= 600 always 1 column
    expect(computeWatchLaterColumns(360, 328)).toBe(1);
    expect(computeWatchLaterColumns(390, 358)).toBe(1);
    expect(computeWatchLaterColumns(600, 568)).toBe(1);

    // Wide > 600: max(1, floor((contentWidth + 16) / (216 + 16)))
    expect(computeWatchLaterColumns(601, 400)).toBe(1);
    expect(computeWatchLaterColumns(768, 720)).toBe(3); // floor(736 / 232) = 3
    expect(computeWatchLaterColumns(1024, 976)).toBe(4); // floor(992 / 232) = 4
    expect(computeWatchLaterColumns(1280, 1216)).toBe(5); // floor(1232 / 232) = 5
    expect(computeWatchLaterColumns(1440, 1248)).toBe(5); // floor(1264 / 232) = 5

    expect(buildWatchLaterRows([], 4)).toEqual([]);

    const items = Array.from({ length: 11 }, (_, i) =>
      formatWatchLaterVideoItem(makeVideoItem({ index: i })),
    );
    const rows4 = buildWatchLaterRows(items, 4);
    expect(rows4).toHaveLength(3);
    expect(rows4[0]!.items.map((x) => x.index)).toEqual([0, 1, 2, 3]);
    expect(rows4[1]!.items.map((x) => x.index)).toEqual([4, 5, 6, 7]);
    expect(rows4[2]!.items.map((x) => x.index)).toEqual([8, 9, 10]);
    expect(new Set(rows4.map((r) => r.key)).size).toBe(3);

    const rows1 = buildWatchLaterRows(items.slice(0, 3), 1);
    expect(rows1).toHaveLength(3);
    expect(rows1.map((r) => r.items[0]!.index)).toEqual([0, 1, 2]);
  });

  test('computes playableCount, TS watched filtering, overlay clean menu, reset(), and WatchLaterActionIntent', () => {
    const intents: UiIntent[] = [];
    const emit = (intent: UiIntent) => intents.push(intent);
    const overlay = createTsOverlayStore(emit);
    const queueVisibleSig = signal(true);
    const store = createWatchLaterStore(
      { emitIntent: emit, queueVisible: queueVisibleSig, overlay },
      makeProjection({
        items: [
          makeVideoItem({ index: 0, id: 'BV1OPEN0000', canOpen: true, unavailable: false }),
          makeUnavailableItem({ index: 1, id: 'BV1DEAD0001' }),
          makeVideoItem({
            index: 2,
            id: 'BV1NEAR95',
            canOpen: false,
            unavailable: false,
            durationMs: 100_000,
            positionMs: 96_000,
            watched: false,
          }),
        ],
        totalCount: 3,
      }),
    );

    expect(store.playableCount()).toBe(1);
    expect(store.canPlayQueue()).toBeTrue();
    // Item 2 has positionMs/durationMs >= 0.95 so TS marks it as watched automatically
    expect(store.watchedCount()).toBe(1);
    expect(store.unfinishedCount()).toBe(2);
    expect(store.allLabel()).toBe('全部 3');
    expect(store.unfinishedLabel()).toBe('未看完 2');
    expect(store.activeTopTab()).toBe('later');
    expect(store.activeFilter()).toBe('all');

    // No-op when switching to active tab or same filter
    store.switchTopTab('later');
    store.setFilter(false);
    expect(intents).toEqual([]);

    // Valid intents (stable IDs, no index)
    store.switchTopTab('cloud');
    store.setFilter(true);
    store.playAll();
    store.enqueueAll();
    store.openItem('BV1OPEN0000');
    store.openAuthor('10000');
    store.removeItem('BV1DEAD0001');
    store.goLogin();

    expect(intents).toEqual([
      { kind: 'watchLaterAction', op: 'switchTopTab', tab: 'cloud' },
      { kind: 'watchLaterAction', op: 'setFilter', pending: true },
      { kind: 'watchLaterAction', op: 'playAll' },
      { kind: 'watchLaterAction', op: 'enqueueAll' },
      { kind: 'watchLaterAction', op: 'openItem', id: 'BV1OPEN0000' },
      { kind: 'watchLaterAction', op: 'openAuthor', mid: '10000' },
      { kind: 'watchLaterAction', op: 'removeItem', id: 'BV1DEAD0001' },
      { kind: 'watchLaterAction', op: 'goLogin' },
    ]);

    // Pure-TS card menu via TsOverlayStore (WatchLater omits 加入稍后再看; remove is direct; block requires confirm)
    intents.length = 0;
    store.openItemMenu('BV1OPEN0000', [100, 200, 36, 36]);
    const cardMenu = overlay.active();
    expect(cardMenu?.kind).toBe('menu');
    if (cardMenu?.kind === 'menu') {
      expect(cardMenu.anchor).toEqual({ x: 100, y: 200, width: 36, height: 36 });
      expect(cardMenu.items.map((it) => it.label)).toEqual([
        '下一个播放',
        '加入播放队列',
        '前往 UP 主空间',
        '屏蔽此 UP 主',
        '移出稍后再看',
      ]);
    }
    expect(intents.filter((i) => i.kind === 'watchLaterAction')).toEqual([]);
    expect(overlay.selectMenu(0)).toBeTrue();
    store.openItemMenu('BV1OPEN0000');
    expect(overlay.selectMenu(1)).toBeTrue();
    store.openItemMenu('BV1OPEN0000');
    expect(overlay.selectMenu(3)).toBeTrue();
    const blockConfirm = overlay.active();
    expect(blockConfirm?.kind).toBe('confirm');
    if (blockConfirm?.kind === 'confirm') {
      expect(blockConfirm.message).toBe('屏蔽「UP主0」？');
      expect(blockConfirm.danger).toBeTrue();
    }
    expect(overlay.confirmActive()).toBeTrue();
    store.openItemMenu('BV1OPEN0000');
    expect(overlay.selectMenu(4)).toBeTrue();
    expect(overlay.activeKind()).toBeNull();
    expect(intents.filter((i) => i.kind === 'watchLaterAction')).toEqual([
      { kind: 'watchLaterAction', op: 'queueNext', id: 'BV1OPEN0000' },
      { kind: 'watchLaterAction', op: 'enqueue', id: 'BV1OPEN0000' },
      { kind: 'watchLaterAction', op: 'blockAuthor', id: 'BV1OPEN0000' },
      { kind: 'watchLaterAction', op: 'removeItem', id: 'BV1OPEN0000' },
    ]);

    // Clean menu opens via TsOverlayStore -> confirm -> clearViewed / clearAll
    intents.length = 0;
    store.openCleanMenu([10, 20, 44, 44]);
    const menuOverlay = overlay.active();
    expect(menuOverlay?.kind).toBe('menu');
    if (menuOverlay?.kind === 'menu') {
      expect(menuOverlay.items.map((item) => item.label)).toEqual([
        '清除已看完视频',
        '清空稍后再看',
      ]);
    }
    expect(overlay.selectMenu(0)).toBeTrue();
    expect(overlay.active()?.kind).toBe('confirm');
    intents.length = 0;
    expect(overlay.confirmActive()).toBeTrue();
    expect(intents).toEqual([{ kind: 'watchLaterAction', op: 'clearViewed' }]);

    store.openCleanMenu([10, 20, 44, 44]);
    expect(overlay.selectMenu(1)).toBeTrue();
    expect(overlay.active()?.kind).toBe('confirm');
    intents.length = 0;
    expect(overlay.confirmActive()).toBeTrue();
    expect(intents).toEqual([{ kind: 'watchLaterAction', op: 'clearAll' }]);

    // filterPending filters watched items cleanly in TS and preserves full-list watchedCount & positionMs
    store.sync(
      makeProjection({
        items: [
          makeVideoItem({ index: 0, id: 'BV1KEEP', durationMs: 300_000, positionMs: 90_000 }),
          makeVideoItem({ index: 1, id: 'BV1DONE', durationMs: 100_000, positionMs: 95_000 }),
        ],
        totalCount: 2,
        filterPending: true,
      }),
    );
    expect(store.watchedCount()).toBe(1);
    expect(store.unfinishedCount()).toBe(1);
    expect(store.items().map((it) => it.id)).toEqual(['BV1KEEP']);
    expect(store.items()[0]?.statusText).toBe('看到 01:30');
    expect(store.items()[0]?.progress).toBeCloseTo(0.3, 4);

    // Blocked intents: unavailable openItem/openItemMenu, empty id, blank author
    intents.length = 0;
    store.openItem('');
    store.openItem('BV1DONE');
    store.openItemMenu('');
    store.openAuthor('   ');
    expect(intents).toEqual([]);

    // When all items are unavailable, playableCount === 0 disables playAll & enqueueAll
    store.sync(
      makeProjection({
        items: [makeUnavailableItem({ index: 0, id: 'BV1DEAD0000' })],
        totalCount: 1,
      }),
    );
    expect(store.playableCount()).toBe(0);
    expect(store.canPlayQueue()).toBeFalse();
    store.playAll();
    store.enqueueAll();
    expect(intents).toEqual([]);

    // Reactive queueVisible reflects deps.queueVisible()
    queueVisibleSig(false);
    expect(store.queueVisible()).toBeFalse();
    queueVisibleSig(true);
    expect(store.queueVisible()).toBeTrue();

    // reset() restores defaults cleanly
    store.reset();
    expect(store.items()).toHaveLength(0);
    expect(store.playableCount()).toBe(0);
    expect(store.showQueue()).toBeFalse();
    expect(store.loadFailure()).toBeNull();

    // LoadFailure sync normalization + retry intent forwarding
    intents.length = 0;
    const failure: LoadFailure = {
      phase: 'initial',
      message: '网络连接失败',
      retryable: true,
    };
    store.sync(makeProjection({ items: [] }), failure);
    expect(store.loadFailure()).toEqual(failure);
    store.retry();
    store.retry('initial');
    store.retry('refresh');
    store.retry('append');
    expect(intents).toEqual([
      { kind: 'retry' },
      { kind: 'retry', phase: 'initial' },
      { kind: 'retry', phase: 'refresh' },
      { kind: 'retry', phase: 'append' },
    ]);
    store.sync(makeProjection({ items: [] }), null);
    expect(store.loadFailure()).toBeNull();
  });

  test('emits non-empty stable id on removeItem and ignores empty or unknown ids', () => {
    const intents: UiIntent[] = [];
    const store = createWatchLaterStore(
      (intent) => intents.push(intent),
      makeProjection({
        items: [
          makeVideoItem({ index: 0, id: 'BV1SHIFT_A', canRemove: true }),
          makeVideoItem({ index: 1, id: 'BV1SHIFT_B', canRemove: true }),
        ],
      }),
    );

    store.removeItem('BV1SHIFT_B');
    expect(intents).toEqual([{ kind: 'watchLaterAction', op: 'removeItem', id: 'BV1SHIFT_B' }]);

    // Empty or missing id emits nothing.
    intents.length = 0;
    store.removeItem('');
    store.removeItem('   ');
    store.removeItem('BV1MISSING');
    expect(intents).toEqual([]);
  });
});

describe('WatchLaterView pure TS Signals UI, interactions, virtualization, themes & zero leaks', () => {
  test('renders top library tabs, switches top tabs, and shows centered login gate when gate != null', () => {
    const harness = setupHarness(1024, 768);
    activeHarness = harness;

    const width = signal(1024);
    const height = signal(768);
    const viewportHeight = signal(768);
    const frame = signal(makeFrame(1024, 768));
    const dark = signal(false);
    const reduced = signal(false);

    const intents: UiIntent[] = [];
    const store = createWatchLaterStore(
      { emitIntent: (intent) => intents.push(intent), queueVisible: () => true },
      makeProjection({
        authRequired: true,
        items: [],
      }),
    );

    activeApp = mountLimApp(
      (scope) =>
        WatchLaterView(scope, {
          width,
          height,
          viewportHeight,
          frame,
          dark,
          reduced,
          store,
          interactions: harness.interactions,
        }),
      { viewport: 1, root: harness.root },
    );
    flushAll();

    // Top library tabs remain mounted and interactive even under login gate
    const topTabNodes = harness.findA11yNodes((s) => s.role === A11yRole.Tab);
    expect(topTabNodes.map((n) => harness.a11yNodes.get(n)?.label)).toEqual([
      '本地收藏',
      'B 站收藏',
      '稍后再看',
      '追番追剧',
    ]);
    const localTab = topTabNodes.find((n) => harness.a11yNodes.get(n)?.label === '本地收藏')!;
    expect(harness.interactions.dispatchClick(localTab)).toBeTrue();
    expect(intents).toEqual([{ kind: 'watchLaterAction', op: 'switchTopTab', tab: 'local' }]);

    // No VirtualList scroll surface while unauthenticated
    expect(harness.activeScrolls.size).toBe(0);

    // Gate heading + hint + login button
    expect(
      harness.findA11yNodes(
        (s) => s.role === A11yRole.Heading && s.label === WATCH_LATER_AUTH_GATE.title,
      ),
    ).toHaveLength(1);
    expect(harness.findA11yNodes((s) => s.label === WATCH_LATER_GATE_DEFAULT_HINT)).toHaveLength(1);
    const loginBtns = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === WATCH_LATER_GATE_DEFAULT_ACTION,
    );
    expect(loginBtns).toHaveLength(1);

    intents.length = 0;
    expect(harness.interactions.dispatchClick(loginBtns[0]!)).toBeTrue();
    expect(intents).toEqual([{ kind: 'watchLaterAction', op: 'goLogin' }]);

    activeApp.unmount();
    activeApp = null;
    assertZeroLeaks(harness);
  });

  test('switches filter tabs (全部 / 未看完) with 160ms indicator + content fade + reducedMotion', () => {
    const harness = setupHarness(1280, 800);
    activeHarness = harness;

    const width = signal(1280);
    const height = signal(800);
    const viewportHeight = signal(800);
    const frame = signal(makeFrame(1280, 800));
    const dark = signal(false);
    const reduced = signal(false);

    const intents: UiIntent[] = [];
    const items = [
      makeVideoItem({ index: 0, watched: false, durationMs: 300_000, positionMs: 135_000 }),
      makeVideoItem({ index: 1, watched: true, durationMs: 300_000, positionMs: 300_000 }),
      makeVideoItem({
        index: 2,
        watched: false,
        durationMs: 300_000,
        positionMs: 0,
        playCount: 88_000,
      }),
    ];
    const store = createWatchLaterStore(
      { emitIntent: (intent) => intents.push(intent), queueVisible: () => true },
      makeProjection({
        items,
        totalCount: 3,
        filterPending: false,
      }),
    );

    activeApp = mountLimApp(
      (scope) =>
        WatchLaterView(scope, {
          width,
          height,
          viewportHeight,
          frame,
          dark,
          reduced,
          store,
          interactions: harness.interactions,
        }),
      { viewport: 1, root: harness.root },
    );
    flushAll();

    // Two TabLists: top library tabs + filter tabs
    expect(harness.findA11yNodes((s) => s.role === A11yRole.TabList)).toHaveLength(2);
    const allFilterTab = harness.findA11yNodes(
      (s) => s.role === A11yRole.Tab && s.label === '全部 3',
    );
    const unfinishedFilterTab = harness.findA11yNodes(
      (s) => s.role === A11yRole.Tab && s.label === '未看完 2',
    );
    expect(allFilterTab).toHaveLength(1);
    expect(unfinishedFilterTab).toHaveLength(1);
    expect(harness.a11yNodes.get(allFilterTab[0]!)?.selected).toBeTrue();
    expect(harness.a11yNodes.get(unfinishedFilterTab[0]!)?.selected).toBeFalse();

    // Click '未看完 2' -> emits setFilter(true)
    expect(harness.interactions.dispatchClick(unfinishedFilterTab[0]!)).toBeTrue();
    expect(intents).toEqual([{ kind: 'watchLaterAction', op: 'setFilter', pending: true }]);

    // Host responds by syncing filterPending = true -> triggers animated underline + content fade
    const measuredTab = unfinishedFilterTab[0];
    const layout = harness.mock.core.engine.layout.bind(harness.mock.core.engine);
    harness.mock.core.engine.layout = (n) => ({ ...layout(n), x: n === measuredTab ? 108 : 0 });
    syncObservedLayouts(1, true);
    harness.fadeEvents.length = 0;
    harness.rectEvents.length = 0;
    store.sync(
      makeProjection({
        items,
        totalCount: 3,
        filterPending: true,
      }),
    );
    flushAll();

    expect(harness.a11yNodes.get(unfinishedFilterTab[0]!)?.selected).toBeTrue();
    expect(harness.fadeEvents.some((e) => e.kind === 'snap' && e.value < 1)).toBeTrue();
    expect(harness.fadeEvents.some((e) => e.kind === 'target' && e.value === 1)).toBeTrue();
    expect(harness.rectEvents.some((e) => e.kind === 'target' && e.x > 0)).toBeTrue();

    // Under reducedMotion: switching back snaps immediately without dip/target animation
    reduced(true);
    flushAll();
    harness.fadeEvents.length = 0;
    harness.rectEvents.length = 0;
    store.sync(
      makeProjection({
        items,
        totalCount: 3,
        filterPending: false,
      }),
    );
    flushAll();
    expect(harness.fadeEvents.some((e) => e.kind === 'snap' && e.value === 1)).toBeTrue();
    expect(harness.fadeEvents.some((e) => e.kind === 'target')).toBeFalse();
    expect(harness.rectEvents.some((e) => e.kind === 'snap')).toBeTrue();

    activeApp.unmount();
    activeApp = null;
    assertZeroLeaks(harness);
  });

  test('manages queue toolbar enabled/disabled states, queueVisible=false, clean menu 44dp hit target, and loading skeleton', () => {
    const harness = setupHarness(1280, 800);
    activeHarness = harness;

    const width = signal(1280);
    const height = signal(800);
    const viewportHeight = signal(800);
    const frame = signal(makeFrame(1280, 800));
    const dark = signal(false);
    const reduced = signal(false);

    const intents: UiIntent[] = [];
    const emit = (intent: UiIntent) => intents.push(intent);
    const overlay = createTsOverlayStore(emit);
    const queueVisibleSig = signal(true);
    const store = createWatchLaterStore(
      { emitIntent: emit, queueVisible: queueVisibleSig, overlay },
      makeProjection({
        loading: true,
        items: [],
        totalCount: 0,
      }),
    );

    activeApp = mountLimApp(
      (scope) =>
        WatchLaterView(scope, {
          width,
          height,
          viewportHeight,
          frame,
          dark,
          reduced,
          store,
          interactions: harness.interactions,
        }),
      { viewport: 1, root: harness.root },
    );
    flushAll();

    // 1. Loading state: toolbar skeleton + 8 skeleton cards (no real play/enqueue buttons yet)
    expect(
      harness.findA11yNodes((s) => s.role === A11yRole.Button && s.label === '播放全部'),
    ).toHaveLength(0);
    expect(
      harness.findA11yNodes((s) => s.role === A11yRole.Button && s.label === '清理菜单'),
    ).toHaveLength(0);
    const skelGridNodes = harness.walkSubtree(harness.root).filter((n) => {
      const st = harness.mock.getNodeStyle(n);
      return st?.display === harness.mock.core.taffy.Display.Grid;
    });
    expect(skelGridNodes.length).toBeGreaterThanOrEqual(1);
    expect(harness.mock.core.engine.children(skelGridNodes[0]!)).toHaveLength(
      WATCH_LATER_SKELETON_COUNT,
    );

    // 2. Ready state with playable items: Play All + Enqueue All + 44dp Clean Menu all active
    store.sync(
      makeProjection({
        loading: false,
        items: [makeVideoItem({ index: 0 }), makeUnavailableItem({ index: 1 })],
        totalCount: 2,
      }),
    );
    flushAll();

    const playBtn = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '播放全部',
    )[0]!;
    const enqueueBtn = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '加入队列',
    )[0]!;
    const cleanBtn = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '清理菜单',
    )[0]!;

    expect(harness.a11yNodes.get(playBtn)?.disabled).toBeFalse();
    expect(harness.a11yNodes.get(enqueueBtn)?.disabled).toBeFalse();
    const cleanStyle = harness.mock.getNodeStyle(cleanBtn);
    expect(dimLength(cleanStyle?.size?.width)).toBe(HIT_TARGET_MIN);
    expect(dimLength(cleanStyle?.size?.height)).toBe(HIT_TARGET_MIN);

    expect(harness.interactions.dispatchClick(playBtn)).toBeTrue();
    expect(harness.interactions.dispatchClick(enqueueBtn)).toBeTrue();
    expect(harness.interactions.dispatchClick(cleanBtn)).toBeTrue();
    expect(intents.slice(0, 2)).toEqual([
      { kind: 'watchLaterAction', op: 'playAll' },
      { kind: 'watchLaterAction', op: 'enqueueAll' },
    ]);
    // Clicking clean button opens pure-TS overlay menu (with anchor box > 0)
    const activeMenu = overlay.active();
    expect(activeMenu?.kind).toBe('menu');
    if (activeMenu?.kind === 'menu') {
      expect(activeMenu.anchor.width).toBeGreaterThan(0);
      expect(activeMenu.anchor.height).toBeGreaterThan(0);
      expect(activeMenu.items.map((item) => item.label)).toEqual(['清空稍后再看']);
    }
    overlay.dismiss(true);

    // 3. All unavailable -> playableCount === 0 -> playAll & enqueueAll dimmed and disabled
    intents.length = 0;
    store.sync(
      makeProjection({
        loading: false,
        items: [makeUnavailableItem({ index: 0 }), makeUnavailableItem({ index: 1 })],
        totalCount: 2,
      }),
    );
    flushAll();

    expect(harness.a11yNodes.get(playBtn)?.disabled).toBeTrue();
    expect(harness.a11yNodes.get(enqueueBtn)?.disabled).toBeTrue();
    const playPill = harness.mock.core.engine.children(playBtn)[0] ?? playBtn;
    const enqueuePill = harness.mock.core.engine.children(enqueueBtn)[0] ?? enqueueBtn;
    expect(harness.mock.getNodeVisual(playPill)?.layer?.opacity).toBeLessThan(0.6);
    expect(harness.mock.getNodeVisual(enqueuePill)?.layer?.opacity).toBeLessThan(0.6);
    harness.interactions.dispatchClick(playBtn);
    harness.interactions.dispatchClick(enqueueBtn);
    expect(intents).toEqual([]);

    // 4. queueVisible === false hides Play All & Enqueue All while preserving Clean Menu
    queueVisibleSig(false);
    store.sync(
      makeProjection({
        loading: false,
        items: [makeVideoItem({ index: 0 })],
        totalCount: 1,
      }),
    );
    flushAll();

    expect(
      harness.findA11yNodes((s) => s.role === A11yRole.Button && s.label === '播放全部'),
    ).toHaveLength(0);
    expect(
      harness.findA11yNodes((s) => s.role === A11yRole.Button && s.label === '加入队列'),
    ).toHaveLength(0);
    const remainingCleanBtns = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '清理菜单',
    );
    expect(remainingCleanBtns).toHaveLength(1);
    expect(harness.interactions.dispatchClick(remainingCleanBtns[0]!)).toBeTrue();
    expect(overlay.active()?.kind).toBe('menu');
    overlay.dismiss(true);

    expect(WATCH_LATER_TOOLBAR_HEIGHT).toBe(HIT_TARGET_MIN);

    activeApp.unmount();
    activeApp = null;
    assertZeroLeaks(harness);
  });

  test('renders normal & unavailable items accurately, binds <Image mediaKey> only on normal covers, and handles card actions', () => {
    const harness = setupHarness(1280, 800);
    activeHarness = harness;

    const width = signal(1280);
    const height = signal(800);
    const viewportHeight = signal(800);
    const frame = signal(makeFrame(1280, 800));
    const dark = signal(false);
    const reduced = signal(false);

    const intents: UiIntent[] = [];
    const normalItem = makeVideoItem({
      index: 0,
      id: 'BV1GOOD0001',
      mediaKey: 'BV1GOOD0001',
      coverAsset: 'm:good-1',
      title: '高清 4K 风景纪录片',
      author: '风光摄影师',
      authorId: '54321',
      durationMs: 1_125_000,
      positionMs: 312_000,
    });
    const unavailableItem = makeUnavailableItem({
      index: 1,
      id: 'BV1GONE0002',
      mediaKey: 'BV1GONE0002',
      title: '已下架的原视频',
    });

    const emit = (intent: UiIntent) => intents.push(intent);
    const overlay = createTsOverlayStore(emit);
    const store = createWatchLaterStore(
      { emitIntent: emit, queueVisible: () => true, overlay },
      makeProjection({
        items: [normalItem, unavailableItem],
        totalCount: 2,
      }),
    );

    activeApp = mountLimApp(
      (scope) =>
        WatchLaterView(scope, {
          width,
          height,
          viewportHeight,
          frame,
          dark,
          reduced,
          store,
          interactions: harness.interactions,
        }),
      { viewport: 1, root: harness.root },
    );
    flushAll();

    // 1. <Image mediaKey> anchor bound ONLY for normal card, NEVER for unavailable card
    const bindings = Array.from(harness.activeMediaBindings.values());
    expect(bindings).toHaveLength(1);
    expect(bindings[0]!.assetKey).toBe('m:good-1');
    expect(bindings[0]!.role).toBe('cover');
    expect(bindings[0]!.opts?.mediaKey).toBe('BV1GOOD0001');
    expect(bindings[0]!.opts?.mediaTitle).toBe('高清 4K 风景纪录片');

    // 2. Normal item interactions: openItem, openAuthor, pure-TS openItemMenu (button + right-click + long-press)
    const normalCardNode = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '高清 4K 风景纪录片',
    )[0]!;
    expect(harness.a11yNodes.get(normalCardNode)?.disabled).toBeFalse();
    expect(harness.interactions.dispatchClick(normalCardNode)).toBeTrue();
    expect(intents[0]).toEqual({ kind: 'watchLaterAction', op: 'openItem', id: 'BV1GOOD0001' });

    const authorLink = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '风光摄影师',
    )[0]!;
    expect(harness.interactions.dispatchClick(authorLink)).toBeTrue();
    expect(intents[1]).toEqual({ kind: 'watchLaterAction', op: 'openAuthor', mid: '54321' });

    const moreMenuBtn = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '更多操作 高清 4K 风景纪录片',
    )[0]!;
    expect(harness.interactions.dispatchClick(moreMenuBtn)).toBeTrue();
    expect(overlay.activeKind()).toBe('menu');
    overlay.dismiss(true);

    // Secondary click (right-click) opens pure-TS item menu with resolved anchor box
    intents.length = 0;
    expect(
      harness.interactions.dispatchClick(normalCardNode, makeSecondaryPointer(320, 260)),
    ).toBeTrue();
    const rightClickMenu = overlay.active();
    expect(rightClickMenu?.kind).toBe('menu');
    if (rightClickMenu?.kind === 'menu') {
      expect(rightClickMenu.anchor.width).toBeGreaterThan(0);
    }
    expect(intents.filter((i) => i.kind === 'watchLaterAction')).toEqual([]);
    overlay.dismiss(true);

    // Long-press opens pure-TS item menu; scroll-cancelled press suppresses long-press
    intents.length = 0;
    const touchPointer = makeSecondaryPointer(320, 260);
    harness.interactions.dispatchPress(normalCardNode, true, 1, {
      pointerId: 1,
      reason: 'down',
      pointer: touchPointer,
      target: normalCardNode,
    });
    expect(harness.interactions.dispatchLongPress(normalCardNode, touchPointer)).toBeTrue();
    expect(overlay.activeKind()).toBe('menu');
    overlay.dismiss(true);

    intents.length = 0;
    harness.interactions.dispatchPress(normalCardNode, false, 1, {
      pointerId: 1,
      reason: 'scroll',
      pointer: touchPointer,
      target: normalCardNode,
    });
    harness.interactions.dispatchLongPress(normalCardNode, touchPointer);
    expect(overlay.activeKind()).toBeNull();
    expect(intents.filter((i) => i.kind === 'watchLaterAction')).toEqual([]);

    // Duration & watch status texts rendered
    expect(harness.findA11yNodes((s) => s.label === '18:45')).toHaveLength(1);
    expect(harness.findA11yNodes((s) => s.label === '看到 05:12')).toHaveLength(1);

    // 3. Unavailable item: badge '已失效', subtitle '视频已失效', muted title, click disabled, 44dp close remove button
    expect(harness.findA11yNodes((s) => s.label === WATCH_LATER_UNAVAILABLE_BADGE)).toHaveLength(1);
    expect(harness.findA11yNodes((s) => s.label === WATCH_LATER_UNAVAILABLE_SUBTITLE)).toHaveLength(
      1,
    );

    const deadCardNode = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '已下架的原视频',
    )[0]!;
    expect(harness.a11yNodes.get(deadCardNode)?.disabled).toBeTrue();

    intents.length = 0;
    harness.interactions.dispatchClick(deadCardNode);
    harness.interactions.dispatchClick(deadCardNode, makeSecondaryPointer(400, 260));
    expect(intents).toEqual([]);

    // Verify unavailable title uses muted color vs normal title ink color
    const normalTitleText = harness.findA11yNodes(
      (s) => s.role === A11yRole.Label && s.label === '高清 4K 风景纪录片',
    )[0]!;
    const normalTitlePic = harness.mock.getNodeVisual(normalTitleText)?.content?.[0];
    expect(normalTitlePic?.op).toBe('picture');
    if (normalTitlePic?.op === 'picture') {
      const cmds = harness.getPictureCommands(normalTitlePic.handle);
      const drawText = cmds?.find((c) => c.op === 'drawText');
      expect(drawText?.op).toBe('drawText');
      if (drawText?.op === 'drawText') {
        expect(drawText.color ?? drawText.paint?.color).toEqual(color4f(LIGHT_PALETTE.ink));
      }
    }

    const deadTitleText = harness.findA11yNodes(
      (s) => s.role === A11yRole.Label && s.label === '已下架的原视频',
    )[0]!;
    const deadTitlePic = harness.mock.getNodeVisual(deadTitleText)?.content?.[0];
    expect(deadTitlePic?.op).toBe('picture');
    if (deadTitlePic?.op === 'picture') {
      const cmds = harness.getPictureCommands(deadTitlePic.handle);
      const drawText = cmds?.find((c) => c.op === 'drawText');
      expect(drawText?.op).toBe('drawText');
      if (drawText?.op === 'drawText') {
        expect(drawText.color ?? drawText.paint?.color).toEqual(color4f(LIGHT_PALETTE.muted));
      }
    }

    // Direct 44dp close remove button emits removeItem(1) on left-click only; right-click MUST NOT delete or trigger anything!
    const removeBtn = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '移除 已下架的原视频',
    )[0]!;
    const removeStyle = harness.mock.getNodeStyle(removeBtn);
    expect(dimLength(removeStyle?.size?.width)).toBe(HIT_TARGET_MIN);
    expect(dimLength(removeStyle?.size?.height)).toBe(HIT_TARGET_MIN);

    intents.length = 0;
    expect(
      harness.interactions.dispatchClick(removeBtn, makeSecondaryPointer(500, 260)),
    ).toBeFalse();
    expect(
      harness.interactions.dispatchClick([removeBtn, deadCardNode], makeSecondaryPointer(500, 260)),
    ).toBeTrue();
    expect(intents).toEqual([]);

    // Right-clicking ordinary action buttons (more menu / clean menu) never fires their onClick!
    expect(
      harness.interactions.dispatchClick(moreMenuBtn, makeSecondaryPointer(300, 260)),
    ).toBeFalse();
    expect(intents).toEqual([]);

    expect(harness.interactions.dispatchClick(removeBtn)).toBeTrue();
    expect(intents).toEqual([{ kind: 'watchLaterAction', op: 'removeItem', id: 'BV1GONE0002' }]);

    activeApp.unmount();
    activeApp = null;
    assertZeroLeaks(harness);
  });

  test('virtualizes long lists (120 items) via VirtualList viewport slicing and updates on scroll', () => {
    const harness = setupHarness(1280, 760);
    activeHarness = harness;

    const width = signal(1280);
    const height = signal(760);
    const viewportHeight = signal(760);
    const frame = signal(makeFrame(1280, 760));
    const dark = signal(false);
    const reduced = signal(false);

    const items = Array.from({ length: 120 }, (_, i) =>
      makeVideoItem({ index: i, id: `BV1LONG${String(i).padStart(4, '0')}` }),
    );
    const store = createWatchLaterStore(
      { queueVisible: () => true },
      makeProjection({ items, totalCount: 120 }),
    );

    let listCtrl: VirtualListController | null = null;
    activeApp = mountLimApp(
      (scope) =>
        WatchLaterView(scope, {
          width,
          height,
          viewportHeight,
          frame,
          dark,
          reduced,
          store,
          interactions: harness.interactions,
          onListController: (ctrl) => {
            listCtrl = ctrl;
          },
        }),
      { viewport: 1, root: harness.root },
    );
    flushAll();

    expect(listCtrl).not.toBeNull();
    // Primary scroll identity + O(1) fixedItemHeight path verification
    const scrollId = listCtrl!.nativeController()!.id!;
    expect(getPrimaryScrollId()).toBe(scrollId);
    const rowH = estimateWatchLaterRowHeight(1280, frame().width);
    expect(harness.scrollThresholds.get(scrollId)).toBe(
      computeVirtualSyncThreshold(rowH + WATCH_LATER_DESKTOP_ROW_GAP, 3),
    );
    // 120 items / 5 cols = 24 rows; O(1) linear totalHeight matches 24 * rowH + 23 * gap
    const initialWindow = listCtrl!.window();
    expect(initialWindow.totalHeight).toBe(24 * rowH + 23 * WATCH_LATER_DESKTOP_ROW_GAP);
    expect(initialWindow.startIndex).toBe(0);
    expect(initialWindow.endIndex).toBeLessThan(12);
    expect(harness.activeMediaBindings.size).toBeLessThan(60);
    expect(
      harness.findA11yNodes(
        (s) => s.role === A11yRole.Button && s.label === '测试稍后再看视频标题 #0',
      ),
    ).toHaveLength(1);
    expect(
      harness.findA11yNodes(
        (s) => s.role === A11yRole.Button && s.label === '测试稍后再看视频标题 #115',
      ),
    ).toHaveLength(0);

    // Scroll deep into the list via native scroll offset notification
    notifyScrollOffsets([[scrollId, rowH * 18]]);
    flushAll();

    const scrolledWindow = listCtrl!.window();
    expect(scrolledWindow.startIndex).toBeGreaterThan(10);
    expect(scrolledWindow.topSpacer).toBeGreaterThan(0);
    expect(
      harness.findA11yNodes(
        (s) => s.role === A11yRole.Button && s.label === '测试稍后再看视频标题 #0',
      ),
    ).toHaveLength(0);
    expect(
      harness.findA11yNodes(
        (s) => s.role === A11yRole.Button && s.label === '测试稍后再看视频标题 #95',
      ),
    ).toHaveLength(1);
    expect(harness.activeMediaBindings.size).toBeLessThan(60);

    activeApp.unmount();
    activeApp = null;
    assertZeroLeaks(harness);
  });

  test('renders EmptyState with filter reset recovery button when unfinished filter yields 0 items', () => {
    const harness = setupHarness(390, 844);
    activeHarness = harness;

    const width = signal(390);
    const height = signal(844);
    const viewportHeight = signal(844);
    const frame = signal(makeFrame(390, 844));
    const dark = signal(false);
    const reduced = signal(false);

    const intents: UiIntent[] = [];
    const store = createWatchLaterStore(
      { emitIntent: (intent) => intents.push(intent), queueVisible: () => true },
      makeProjection({
        items: Array.from({ length: 4 }, (_, i) => makeVideoItem({ index: i, watched: true })),
        totalCount: 4,
        filterPending: true,
      }),
    );

    activeApp = mountLimApp(
      (scope) =>
        WatchLaterView(scope, {
          width,
          height,
          viewportHeight,
          frame,
          dark,
          reduced,
          store,
          interactions: harness.interactions,
        }),
      { viewport: 1, root: harness.root },
    );
    flushAll();

    // Empty heading rendered
    expect(
      harness.findA11yNodes(
        (s) => s.role === A11yRole.Heading && s.label === '列表里的视频都看完了',
      ),
    ).toHaveLength(1);

    // Reset button restores '全部' filter -> emits setFilter(false)
    const resetBtns = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '全部 4',
    );
    expect(resetBtns).toHaveLength(1);
    expect(harness.interactions.dispatchClick(resetBtns[0]!)).toBeTrue();
    expect(intents).toEqual([{ kind: 'watchLaterAction', op: 'setFilter', pending: false }]);

    // True empty list (resetLabel === null) renders hint text and no reset button
    intents.length = 0;
    store.sync(
      makeProjection({
        items: [],
        totalCount: 0,
        filterPending: false,
      }),
    );
    flushAll();

    expect(
      harness.findA11yNodes((s) => s.role === A11yRole.Heading && s.label === '稍后再看列表为空'),
    ).toHaveLength(1);
    expect(
      harness.findA11yNodes((s) => s.label === '可在任意视频卡片「⋯」或播放页一键加入'),
    ).toHaveLength(1);
    expect(
      harness.findA11yNodes((s) => s.role === A11yRole.Button && s.label === '全部 4'),
    ).toHaveLength(0);

    activeApp.unmount();
    activeApp = null;
    assertZeroLeaks(harness);
  });

  test('adapts across phone (360dp / 390dp), tablet (768dp), desktop (1440dp clamped 1248dp), and light/dark themes', () => {
    const harness = setupHarness(360, 740);
    activeHarness = harness;

    const width = signal(360);
    const height = signal(740);
    const viewportHeight = signal(740);
    const frame = signal(makeFrame(360, 740));
    const dark = signal(false);
    const reduced = signal(false);

    const items = Array.from({ length: 6 }, (_, i) => makeVideoItem({ index: i }));
    const store = createWatchLaterStore(
      { queueVisible: () => true },
      makeProjection({ items, totalCount: 6 }),
    );

    activeApp = mountLimApp(
      (scope) =>
        WatchLaterView(scope, {
          width,
          height,
          viewportHeight,
          frame,
          dark,
          reduced,
          store,
          interactions: harness.interactions,
        }),
      { viewport: 1, root: harness.root },
    );
    flushAll();

    // 1. Small phone (360dp): 1-col horizontal cards with 104dp cover, no Taffy Grid
    expect(resolveWatchLaterCoverWidth(360, frame().width, 1)).toBe(WATCH_LATER_SMALL_COVER_WIDTH);
    const smallCovers = Array.from(harness.activeMediaBindings.values());
    expect(smallCovers.length).toBeGreaterThan(0);
    expect(smallCovers[0]!.opts?.width).toBe(WATCH_LATER_SMALL_COVER_WIDTH);
    expect(
      harness
        .walkSubtree(harness.root)
        .filter(
          (n) => harness.mock.getNodeStyle(n)?.display === harness.mock.core.taffy.Display.Grid,
        ),
    ).toHaveLength(0);

    // 2. Standard phone (390dp): 1-col horizontal cards with 120dp cover
    width(390);
    frame(makeFrame(390, 844));
    flushAll();
    expect(Array.from(harness.activeMediaBindings.values())[0]!.opts?.width).toBe(
      WATCH_LATER_MOBILE_COVER_WIDTH,
    );

    // 3. Tablet (768dp): switches to Taffy Display.Grid with 3 columns
    width(768);
    frame(makeFrame(768, 1024));
    viewportHeight(1024);
    flushAll();
    const tabletGrids = harness
      .walkSubtree(harness.root)
      .filter(
        (n) => harness.mock.getNodeStyle(n)?.display === harness.mock.core.taffy.Display.Grid,
      );
    expect(tabletGrids.length).toBeGreaterThanOrEqual(2);
    expect(harness.mock.getNodeStyle(tabletGrids[0]!)?.gridTemplateColumns).toHaveLength(3);

    // 4. Desktop (1440dp): centered maxWidth 1248dp with 5-column Taffy Display.Grid
    width(1440);
    frame({ x: 32, y: 32, width: 1376, height: 868, top: 0, bottom: 0 });
    viewportHeight(900);
    flushAll();
    const desktopGrids = harness
      .walkSubtree(harness.root)
      .filter(
        (n) => harness.mock.getNodeStyle(n)?.display === harness.mock.core.taffy.Display.Grid,
      );
    expect(desktopGrids.length).toBeGreaterThanOrEqual(2);
    expect(dimLength(harness.mock.getNodeStyle(desktopGrids[0]!)?.size?.width)).toBe(
      WATCH_LATER_MAX_WIDTH,
    );
    expect(harness.mock.getNodeStyle(desktopGrids[0]!)?.gridTemplateColumns).toHaveLength(5);

    // 5. Light -> Dark theme transition updates top header bg underlay reactively
    const rootColumn = harness.mock.core.engine.children(harness.root)[0]!;
    const topTabsHeader = harness.mock.core.engine.children(rootColumn)[0]!;
    const lightUnderlay = harness.mock.getNodeVisual(topTabsHeader)?.underlay?.[0];
    expect(lightUnderlay?.op).toBe('shape');
    if (lightUnderlay?.op === 'shape') {
      expect(paintColorOf(lightUnderlay.paint)).toEqual(color4f(LIGHT_PALETTE.bg));
    }

    dark(true);
    flushAll();
    const darkUnderlay = harness.mock.getNodeVisual(topTabsHeader)?.underlay?.[0];
    expect(darkUnderlay?.op).toBe('shape');
    if (darkUnderlay?.op === 'shape') {
      expect(paintColorOf(darkUnderlay.paint)).toEqual(color4f(DARK_PALETTE.bg));
    }

    activeApp.unmount();
    activeApp = null;
    assertZeroLeaks(harness);
  });

  test('mountWatchLaterPage integrates NativePageContext, syncs host snapshots, and disposes cleanly', () => {
    const harness = setupHarness(1280, 800);
    activeHarness = harness;

    const intents: UiIntent[] = [];
    setTestUiIntentSink((intent) => intents.push(intent));

    const makeAddress = (proj: WatchLaterProjection | null): WatchLaterPageAddress => ({
      w: 1280,
      h: 800,
      viewportHeight: 800,
      dpr: 2,
      top: 0,
      bottom: 0,
      mini: 0,
      route: 'later',
      params: {},
      settings: { themeMode: 'light' },
      systemDark: false,
      fullscreen: false,
      reduced: false,
      loading: false,
      coarse: false,
      failed: false,
      generation: '1',
      snapshot: {
        empty: false,
        hasGrid: true,
        next: false,
        pending: false,
        authenticated: proj?.authRequired !== true,
        userId: '10086',
        frame: makeFrame(1280, 800),
        watchLaterData: proj,
      },
    });

    const address = signal<WatchLaterPageAddress>(
      makeAddress(
        makeProjection({
          items: [makeVideoItem({ index: 0, id: 'BV1MOUNT_A', title: '挂载测试视频 A' })],
          totalCount: 1,
        }),
      ),
    );
    const dark = signal(false);
    const reduced = signal(false);
    const store = createWatchLaterStore({ queueVisible: () => true });

    let mountedSync: ((addr: WatchLaterPageAddress) => void) | null = null;
    activeApp = mountLimApp(
      (scope) => {
        const mounted = mountWatchLaterPage(scope, {
          address,
          dark,
          reduced,
          interactions: harness.interactions,
          stores: { watchLater: store },
        });
        mountedSync = mounted.sync;
        return mounted.node;
      },
      { viewport: 1, root: harness.root },
    );
    flushAll();

    expect(
      harness.findA11yNodes((s) => s.role === A11yRole.Button && s.label === '挂载测试视频 A'),
    ).toHaveLength(1);

    // Sync updated projection through mounted.sync(address)
    const nextAddress = makeAddress(
      makeProjection({
        items: [makeVideoItem({ index: 0, id: 'BV1MOUNT_B', title: '同步后新视频 B' })],
        totalCount: 1,
      }),
    );
    address(nextAddress);
    mountedSync!(nextAddress);
    flushAll();

    const cardB = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '同步后新视频 B',
    )[0]!;
    expect(harness.interactions.dispatchClick(cardB)).toBeTrue();
    expect(intents).toEqual([{ kind: 'watchLaterAction', op: 'openItem', id: 'BV1MOUNT_B' }]);

    activeApp.unmount();
    activeApp = null;
    assertZeroLeaks(harness);

    // Stale clicks on previously mounted handles must do nothing
    intents.length = 0;
    expect(harness.interactions.dispatchClick(cardB)).toBeFalse();
    expect(intents).toEqual([]);
  });

  test('uses fixedItemHeight O(1) stride even when empty and renders RetryState for initial/refresh/append load failures', () => {
    const harness = setupHarness(1280, 800);
    activeHarness = harness;

    const intents: UiIntent[] = [];
    setTestUiIntentSink((intent) => intents.push(intent));

    const makeAddress = (
      proj: WatchLaterProjection,
      loadFailure: LoadFailure | null = null,
    ): WatchLaterPageAddress => ({
      w: 1280,
      h: 800,
      viewportHeight: 800,
      dpr: 2,
      top: 0,
      bottom: 0,
      mini: 0,
      route: 'later',
      params: {},
      settings: { themeMode: 'light' },
      systemDark: false,
      fullscreen: false,
      reduced: false,
      loading: proj.loading,
      coarse: false,
      failed: loadFailure !== null,
      generation: '1',
      loadFailure,
      snapshot: {
        empty: proj.items.length === 0,
        hasGrid: proj.items.length > 0,
        next: false,
        pending: proj.pending,
        authenticated: true,
        userId: '10086',
        frame: makeFrame(1280, 800),
        watchLaterData: proj,
      },
    });

    const address = signal<WatchLaterPageAddress>(
      makeAddress(
        makeProjection({
          items: [],
          totalCount: 0,
        }),
        {
          phase: 'initial',
          message: '无法连接 B 站服务',
          retryable: true,
        },
      ),
    );
    const dark = signal(false);
    const reduced = signal(false);
    const store = createWatchLaterStore({ queueVisible: () => true });
    let mountedSync: ((addr: WatchLaterPageAddress) => void) | null = null;

    activeApp = mountLimApp(
      (scope) => {
        const mounted = mountWatchLaterPage(scope, {
          address,
          dark,
          reduced,
          interactions: harness.interactions,
          stores: { watchLater: store },
        });
        mountedSync = mounted.sync;
        return mounted.node;
      },
      { viewport: 1, root: harness.root },
    );
    flushAll();

    // Even with 0 rows, fixedItemHeight computes threshold from rowHeight rather than variable fallback 72dp.
    const primaryId = getPrimaryScrollId();
    expect(primaryId).not.toBeNull();
    const expectedRowH = estimateWatchLaterRowHeight(1280, makeFrame(1280, 800).width);
    expect(harness.scrollThresholds.get(primaryId!)).toBe(
      computeVirtualSyncThreshold(expectedRowH + WATCH_LATER_DESKTOP_ROW_GAP, 3),
    );

    // 1. Initial load failure shows RetryState and suppresses EmptyState ('稍后再看列表为空').
    expect(
      harness.findA11yNodes((s) => s.role === A11yRole.Heading && s.label === '加载失败'),
    ).toHaveLength(1);
    expect(harness.findA11yNodes((s) => s.label === '无法连接 B 站服务')).toHaveLength(1);
    expect(harness.findA11yNodes((s) => s.label === '稍后再看列表为空')).toHaveLength(0);

    const initialRetryBtn = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '重试',
    )[0]!;
    expect(harness.interactions.dispatchClick(initialRetryBtn)).toBeTrue();
    expect(intents).toEqual([{ kind: 'retry', phase: 'initial' }]);

    // 2. Refresh load failure keeps existing items visible and shows refresh RetryState banner.
    intents.length = 0;
    const refreshAddr = makeAddress(
      makeProjection({
        items: [makeVideoItem({ index: 0, title: '保留的稍后再看视频' })],
        totalCount: 1,
      }),
      {
        phase: 'refresh',
        message: '刷新超时，请稍后重试',
        retryable: true,
      },
    );
    address(refreshAddr);
    mountedSync!(refreshAddr);
    flushAll();

    expect(
      harness.findA11yNodes((s) => s.role === A11yRole.Button && s.label === '保留的稍后再看视频'),
    ).toHaveLength(1);
    expect(
      harness.findA11yNodes((s) => s.role === A11yRole.Heading && s.label === '刷新失败'),
    ).toHaveLength(1);
    expect(harness.findA11yNodes((s) => s.label === '刷新超时，请稍后重试')).toHaveLength(1);
    const refreshRetryBtn = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '重试',
    )[0]!;
    expect(harness.interactions.dispatchClick(refreshRetryBtn)).toBeTrue();
    expect(intents).toEqual([{ kind: 'retry', phase: 'refresh' }]);

    // 3. Append load failure keeps items visible and shows append RetryState footer bar.
    intents.length = 0;
    const appendAddr = makeAddress(
      makeProjection({
        items: [makeVideoItem({ index: 0, title: '保留的稍后再看视频' })],
        totalCount: 1,
      }),
      {
        phase: 'append',
        message: '追加分页请求失败',
        retryable: true,
      },
    );
    address(appendAddr);
    mountedSync!(appendAddr);
    flushAll();

    expect(
      harness.findA11yNodes((s) => s.role === A11yRole.Heading && s.label === '加载更多失败'),
    ).toHaveLength(1);
    expect(harness.findA11yNodes((s) => s.label === '追加分页请求失败')).toHaveLength(1);
    const appendRetryBtn = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '重试',
    )[0]!;
    expect(harness.interactions.dispatchClick(appendRetryBtn)).toBeTrue();
    expect(intents).toEqual([{ kind: 'retry', phase: 'append' }]);

    // Clearing loadFailure unmounts RetryState with zero leaks.
    const okAddr = makeAddress(
      makeProjection({
        items: [makeVideoItem({ index: 0, title: '保留的稍后再看视频' })],
        totalCount: 1,
      }),
      null,
    );
    address(okAddr);
    mountedSync!(okAddr);
    flushAll();
    expect(
      harness.findA11yNodes((s) => s.role === A11yRole.Button && s.label === '重试'),
    ).toHaveLength(0);

    activeApp.unmount();
    activeApp = null;
    assertZeroLeaks(harness);
  });

  test('w4fix_a08: PlayAll and EnqueueAll enforce >= 44 dp hit height with visualHeight pill', () => {
    const harness = setupHarness(1280, 800);
    activeHarness = harness;
    const intents: UiIntent[] = [];
    const emit = (intent: UiIntent) => {
      intents.push(intent);
    };
    const overlay = createTsOverlayStore(emit);
    const store = createWatchLaterStore({
      emitIntent: emit,
      overlay,
      queueVisible: () => true,
    });

    const proj = makeProjection({
      loading: false,
      items: [makeVideoItem({ index: 0, title: '稍后再看测试项' })],
      totalCount: 1,
    });
    const addr = signal<WatchLaterPageAddress>({
      route: 'later',
      w: 1280,
      h: 800,
      viewportHeight: 800,
      dpr: 2,
      top: 56,
      bottom: 0,
      mini: 0,
      params: {},
      settings: null,
      systemDark: false,
      fullscreen: false,
      reduced: true,
      loading: false,
      failed: false,
      generation: 'w4fix_a08',
      loadFailure: null,
      snapshot: {
        empty: false,
        hasGrid: false,
        next: false,
        pending: false,
        authenticated: true,
        userId: '10001',
        frame: makeFrame(1280, 800),
        watchLaterData: proj,
      },
    });

    activeApp = mountLimApp(
      (scope) =>
        mountWatchLaterPage(scope, {
          address: addr,
          dark: () => false,
          reduced: () => true,
          interactions: harness.interactions,
          stores: { watchLater: store },
        }).node,
      { viewport: 1, root: harness.root },
    );
    flushAll();

    for (const label of ['播放全部', '加入队列']) {
      const btn = harness.findA11yNodes((s) => s.role === A11yRole.Button && s.label === label)[0];
      expect(btn).toBeDefined();
      const minH = (
        harness.mock.getNodeStyle(btn!)?.minSize?.height as
          | { readonly tag?: string; readonly value?: number }
          | undefined
      )?.value;
      expect(minH).toBeGreaterThanOrEqual(44);
    }

    activeApp.unmount();
    activeApp = null;
    assertZeroLeaks(harness);
  });
});
