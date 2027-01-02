import { afterEach, describe, expect, test } from 'bun:test';
import {
  flushAll,
  flushDeferredDisposals,
  mountLimApp,
  signal,
  type MountedLimApp,
} from '@lim/signals-runtime';
import type {
  Dim,
  LimCoreGlobal,
  Matrix3,
  NodeHandle,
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
import type { TextInputInstance, VirtualListController } from '../../components';
import type { LoadFailure } from '../../contracts/loadFailure';
import type { HistoryProjection } from '../../contracts/history';
import type { LibraryVideoItemProjection } from '../../contracts/library';
import type { PageFrame } from '../../contracts/page';
import { observedLayoutCount } from '../../native/layoutMeasure';
import type { LimMediaImageGlobal, MediaImageBindOptions } from '../../native/mediaImage';
import { resetMockTweens, stepMockTweens, type LimMotionGlobal } from '../../native/motion';
import {
  clearPrimaryScrolls,
  clearScrollOffsetObservers,
  getPrimaryScrollId,
  notifyScrollOffsets,
  type LimScrollGlobal,
} from '../../native/scroll';
import {
  EMPTY_TEXT_EDIT_EFFECTS,
  clearTextInputHostListeners,
  dispatchTextInputHostEvent,
  type LimTextInputGlobal,
  type TextEditingSnapshot,
  type TextInputHostFocusOptions,
} from '../../native/textInput';
import {
  UI_INTENT_LIMITS,
  setTestUiIntentSink,
  type UiIntent,
  type UiIntentEmitResult,
} from '../../native/uiIntents';
import {
  DEFAULT_HISTORY_GROUP_LABELS,
  HISTORY_CLOUD_MAX_WIDTH,
  HISTORY_LOCAL_MAX_WIDTH,
  buildHistoryVirtualRows,
  computeHistoryColumns,
  createHistoryStore,
  formatHistoryVideoItem,
  sortHistoryItems,
  type HistoryDateBucket,
} from '../../stores/history';
import { createTsOverlayStore } from '../../stores/overlay';
import { DARK_PALETTE, LIGHT_PALETTE, color4f, edgeMargin } from '../../theme/tokens';
import {
  HISTORY_ARTICLE_TAG_LABEL,
  HISTORY_DISCLOSURE_SLIDE_Y,
  HISTORY_GATE_DEFAULT_ACTION,
  HISTORY_GATE_DEFAULT_HINT,
  HISTORY_LIVE_ONLINE_DARK,
  HISTORY_LIVE_ONLINE_LIGHT,
  HISTORY_TABS_HEIGHT,
  HISTORY_UNAVAILABLE_BADGE_LABEL,
  HistoryView,
  estimateHistoryVirtualRowHeight,
  mountHistoryPage,
  type HistoryPageAddress,
} from './view';

interface TestGlobals {
  __lim_core?: LimCoreGlobal | undefined;
  __lim_host_io?: LimHostIoGlobal | undefined;
  __lim_a11y?: LimA11yGlobal | undefined;
  __lim_scroll?: LimScrollGlobal | undefined;
  __lim_motion?: LimMotionGlobal | undefined;
  __lim_media_image?: LimMediaImageGlobal | undefined;
  __lim_text_input?: LimTextInputGlobal | undefined;
}

const g = globalThis as unknown as TestGlobals;

function makeSecondaryPointer(x = 80, y = 80): PointerDetail {
  return {
    pointerId: 1,
    device: 'mouse',
    phase: 'up',
    viewportPos: [x, y],
    downPos: [x, y],
    localPos: [8, 8],
    timestampSecs: 1,
    shift: false,
    secondary: true,
  };
}

interface DimLike {
  readonly tag?: string;
  readonly value?: number;
}

function dimLength(dim: Dim | undefined): number | undefined {
  if (dim === undefined) return undefined;
  const raw = dim as unknown as DimLike;
  return raw.tag === 'length' ? raw.value : undefined;
}

function makeFrame(width: number, height: number): PageFrame {
  const margin = edgeMargin(width);
  const top = 56;
  const bottom = width <= 750 ? 24 : 0;
  return {
    x: margin,
    y: top,
    width: Math.max(1, width - margin * 2),
    height: Math.max(1, height - top - bottom),
    top,
    bottom,
  };
}

const MS_PER_DAY = 86_400_000;

function watchedAtForBucket(bucket: HistoryDateBucket): number {
  const now = new Date();
  const baseToday = new Date(
    now.getFullYear(),
    now.getMonth(),
    now.getDate(),
    14,
    30,
    0,
    0,
  ).getTime();
  switch (bucket) {
    case 0:
      return baseToday;
    case 1:
      return baseToday - MS_PER_DAY;
    case 2:
      return baseToday - 3 * MS_PER_DAY;
    case 3:
    default:
      return baseToday - 15 * MS_PER_DAY;
  }
}

function makeHistoryItem(
  overrides: Partial<LibraryVideoItemProjection> & { readonly dateBucket?: HistoryDateBucket } = {},
): LibraryVideoItemProjection {
  const { dateBucket, ...rest } = overrides;
  const index = rest.index ?? 0;
  const unavailable = rest.unavailable ?? false;
  const canOpen = rest.canOpen ?? true;
  const business = rest.business ?? 'archive';
  return {
    index,
    id: `BV1hist${index}`,
    mediaKey: `BV1hist${index}`,
    coverAsset: `m:cover-${index}`,
    title: `历史视频标题 ${index}`,
    author: `UP主_${index}`,
    authorId: `${10000 + index}`,
    durationMs: 754_000,
    positionMs: 260_000,
    playCount: 32_000,
    watchedAtMs: watchedAtForBucket(dateBucket ?? 0),
    order: 1000 - index,
    business,
    badge: '',
    showTitle: '',
    watched: false,
    unavailable,
    liveOnline: false,
    canOpen,
    canPlay: !unavailable && canOpen && business !== 'live' && business !== 'article',
    canOrganize: false,
    canRemove: true,
    ...rest,
  };
}

function makeProjection(overrides: Partial<HistoryProjection> = {}): HistoryProjection {
  const cloud = overrides.cloud ?? false;
  const items = overrides.items ?? [];
  return {
    cloud,
    authRequired: false,
    loading: false,
    pending: false,
    hasMore: false,
    query: '',
    activeBusiness: 'all',
    totalRecords: overrides.totalRecords ?? items.length,
    paused: false,
    shadowError: false,
    hasPausedState: cloud,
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

interface TestHarness {
  readonly mock: ReturnType<typeof createStrictMockLimCore>;
  readonly root: NodeHandle;
  readonly interactions: InteractionRegistry;
  readonly a11yNodes: Map<NodeHandle, LimA11yNodeSpec>;
  readonly activeScrolls: Set<number>;
  readonly activeSprings: Set<number>;
  readonly activeElastics: Set<number>;
  readonly activeMediaBindings: Map<number, MediaBindingRecord>;
  readonly activeCapabilities: Map<NodeHandle, number>;
  readonly springEvents: SpringEvent[];
  readonly elasticEvents: ElasticEvent[];
  findA11yNodes(predicate: (spec: LimA11yNodeSpec) => boolean): NodeHandle[];
  walkSubtree(node: NodeHandle): NodeHandle[];
  collectTexts(node: NodeHandle): string[];
  cleanup(): void;
}

function setupHarness(width = 1280, height = 800): TestHarness {
  const mock = createStrictMockLimCore();
  g.__lim_core = mock.core;
  const root = mock.core.engine.createViewport(1, { width, height }, 2);

  const a11yNodes = new Map<NodeHandle, LimA11yNodeSpec>();
  const activeCapabilities = new Map<NodeHandle, number>();
  const activeScrolls = new Set<number>();
  const activeSprings = new Set<number>();
  const activeElastics = new Set<number>();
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
  let nextSpringId = 1;
  let nextElasticId = 1;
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
    destroy(id) {
      activeScrolls.delete(id);
      scrollOffsets.delete(id);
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

  g.__lim_motion = {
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
      const existing = activeMediaBindings.get(id);
      if (!existing) return false;
      activeMediaBindings.set(id, { node: existing.node, assetKey, role, opts });
      return true;
    },
    unbind(id) {
      return activeMediaBindings.delete(id);
    },
  };

  const interactions = new InteractionRegistry();

  function walkSubtree(node: NodeHandle): NodeHandle[] {
    const out: NodeHandle[] = [node];
    for (const child of mock.core.engine.children(node)) {
      out.push(...walkSubtree(child));
    }
    return out;
  }

  function findA11yNodes(predicate: (spec: LimA11yNodeSpec) => boolean): NodeHandle[] {
    const matches: NodeHandle[] = [];
    for (const [node, spec] of a11yNodes.entries()) {
      if (!mock.core.engine.containsNode(node)) continue;
      if (predicate(spec)) matches.push(node);
    }
    return matches;
  }

  function collectTexts(node: NodeHandle): string[] {
    const texts: string[] = [];
    for (const handle of walkSubtree(node)) {
      const spec = a11yNodes.get(handle);
      if (spec?.label !== undefined && spec.label.length > 0) {
        texts.push(spec.label);
      }
    }
    return texts;
  }

  return {
    mock,
    root,
    interactions,
    a11yNodes,
    activeScrolls,
    activeSprings,
    activeElastics,
    activeMediaBindings,
    activeCapabilities,
    springEvents,
    elasticEvents,
    findA11yNodes,
    walkSubtree,
    collectTexts,
    cleanup() {
      setTestUiIntentSink(null);
      clearPrimaryScrolls();
      clearScrollOffsetObservers();
      clearTextInputHostListeners();
      resetMockTweens();
      interactions.clearAll();
      resetA11yRegistry();
      g.__lim_text_input = undefined;
      g.__lim_media_image = undefined;
      g.__lim_motion = undefined;
      g.__lim_scroll = undefined;
      g.__lim_a11y = undefined;
      g.__lim_host_io = undefined;
      g.__lim_core = undefined;
    },
  };
}

function assertZeroLeaks(h: TestHarness): void {
  flushAll();
  flushDeferredDisposals();
  expect(h.mock.liveNodeCount()).toBe(1);
  expect(h.mock.core.engine.slotCount()).toBe(0);
  expect(h.mock.liveEffectCount()).toBe(0);
  expect(h.mock.liveReactiveCount()).toBe(0);
  expect(h.mock.livePictureCount()).toBe(0);
  expect(h.activeScrolls.size).toBe(0);
  expect(getPrimaryScrollId()).toBeNull();
  expect(h.activeSprings.size).toBe(0);
  expect(h.activeElastics.size).toBe(0);
  expect(h.activeMediaBindings.size).toBe(0);
  expect(
    Array.from(h.a11yNodes.values()).filter(
      (spec) =>
        spec.role === A11yRole.Button ||
        spec.role === A11yRole.Tab ||
        spec.role === A11yRole.TabList ||
        spec.role === A11yRole.TextInput,
    ),
  ).toHaveLength(0);
  expect(
    Array.from(h.a11yNodes.keys()).filter((node) => h.mock.core.engine.containsNode(node)),
  ).toHaveLength(0);
  expect(h.activeCapabilities.size).toBe(0);
  expect(observedLayoutCount()).toBe(0);
}

let activeApps: MountedLimApp[] = [];
let activeHarness: TestHarness | null = null;

afterEach(() => {
  for (const app of activeApps.splice(0)) {
    app.unmount();
  }
  flushAll();
  flushDeferredDisposals();
  if (activeHarness !== null) {
    activeHarness.cleanup();
    activeHarness = null;
  }
});

// ---------------------------------------------------------------------------
// 1. Pure Store & Row Slicer Unit Tests
// ---------------------------------------------------------------------------

describe('History store and virtual row slicer', () => {
  test('computeHistoryColumns matches mobile/tablet/desktop formula', () => {
    expect(computeHistoryColumns(360, 328)).toBe(1);
    expect(computeHistoryColumns(390, 358)).toBe(1);
    expect(computeHistoryColumns(600, 568)).toBe(1);
    expect(computeHistoryColumns(768, 720)).toBe(3); // floor((720 + 20) / 236) = 3
    expect(computeHistoryColumns(1280, HISTORY_LOCAL_MAX_WIDTH)).toBe(4); // floor(996 / 236) = 4
    expect(computeHistoryColumns(1440, HISTORY_CLOUD_MAX_WIDTH)).toBe(5); // floor(1268 / 236) = 5
    expect(computeHistoryColumns(601, 100)).toBe(1);
    expect(computeHistoryColumns(Number.NaN, 976)).toBe(1);
  });

  test('buildHistoryVirtualRows buckets dates, omits empty buckets, and chunks rows', () => {
    const items = [
      formatHistoryVideoItem(makeHistoryItem({ index: 0, dateBucket: 0 }), false),
      formatHistoryVideoItem(makeHistoryItem({ index: 1, dateBucket: 0 }), false),
      formatHistoryVideoItem(makeHistoryItem({ index: 2, dateBucket: 0 }), false),
      // bucket 1 (昨天) intentionally empty!
      formatHistoryVideoItem(makeHistoryItem({ index: 3, dateBucket: 2 }), false),
      formatHistoryVideoItem(makeHistoryItem({ index: 4, dateBucket: 3 }), false),
      formatHistoryVideoItem(makeHistoryItem({ index: 5, dateBucket: 3 }), false),
    ];

    const grouped = buildHistoryVirtualRows(items, DEFAULT_HISTORY_GROUP_LABELS, false, 2);
    expect(grouped.map((r) => r.kind)).toEqual([
      'groupHeader',
      'videoRow',
      'videoRow',
      'groupHeader',
      'videoRow',
      'groupHeader',
      'videoRow',
    ]);

    expect(grouped[0]).toMatchObject({
      kind: 'groupHeader',
      bucket: 0,
      label: '今天',
      count: 3,
      isFirst: true,
    });
    expect(grouped[1]).toMatchObject({ kind: 'videoRow', items: [items[0], items[1]] });
    expect(grouped[2]).toMatchObject({ kind: 'videoRow', items: [items[2]] });
    expect(grouped[3]).toMatchObject({
      kind: 'groupHeader',
      bucket: 2,
      label: '本周',
      count: 1,
      isFirst: false,
    });
    expect(grouped[5]).toMatchObject({
      kind: 'groupHeader',
      bucket: 3,
      label: '更早',
      count: 2,
      isFirst: false,
    });

    // Search mode omits group headers and chunks flatly.
    const searched = buildHistoryVirtualRows(items, DEFAULT_HISTORY_GROUP_LABELS, true, 4);
    expect(searched.every((r) => r.kind === 'videoRow')).toBe(true);
    expect(searched).toHaveLength(2);
    expect(searched[0]?.kind === 'videoRow' && searched[0].items).toHaveLength(4);
    expect(searched[1]?.kind === 'videoRow' && searched[1].items).toHaveLength(2);

    expect(buildHistoryVirtualRows([], DEFAULT_HISTORY_GROUP_LABELS, false, 4)).toEqual([]);
  });

  test('sortHistoryItems sorts descending by order with stable tie-break', () => {
    const unsorted = [
      makeHistoryItem({ index: 0, id: 'A', order: 10 }),
      makeHistoryItem({ index: 1, id: 'B', order: 30 }),
      makeHistoryItem({ index: 2, id: 'C', order: 20 }),
      makeHistoryItem({ index: 3, id: 'D', order: 30 }),
    ];
    expect(sortHistoryItems(unsorted).map((item) => item.id)).toEqual(['B', 'D', 'C', 'A']);
  });

  test('createHistoryStore maps HistoryActionIntent, overlay dialogs/menus, sorting, and reset()', () => {
    const intents: UiIntent[] = [];
    const emit = (intent: UiIntent) => intents.push(intent);
    const overlay = createTsOverlayStore(emit);
    const items = [
      makeHistoryItem({
        index: 0,
        id: 'BV1hist0',
        order: 10,
        canOpen: true,
        canRemove: true,
      }),
      makeHistoryItem({
        index: 1,
        id: 'BV1hist1',
        order: 30,
        unavailable: true,
        canOpen: false,
        canRemove: true,
      }),
      makeHistoryItem({
        index: 2,
        id: 'cv2024',
        order: 20,
        business: 'article',
        canOpen: true,
        canRemove: true,
      }),
    ];

    const store = createHistoryStore(
      { emitIntent: emit, queueVisible: () => true, overlay },
      makeProjection({
        cloud: false,
        totalRecords: 3,
        items,
      }),
    );

    expect(store.activeTab()).toBe('local');
    expect(store.maxContentWidth()).toBe(HISTORY_LOCAL_MAX_WIDTH);
    expect(store.mode()).toBe('items');
    expect(store.countText()).toBe('3 条记录');
    expect(store.canClearLocal()).toBe(true);
    // Items are sorted descending by order in TS
    expect(store.items().map((it) => it.id)).toEqual(['BV1hist1', 'cv2024', 'BV1hist0']);

    // No-op when selecting already active tab or calling cloud-only ops on local tab.
    store.switchTab('local');
    store.selectBusiness('pgc');
    store.openCloudMenu();
    store.resumeCloudHistory();
    store.retryCloudShadow();
    store.loadMore();
    expect(intents).toEqual([]);

    // Valid local ops with stable IDs.
    store.switchTab('cloud');
    store.setQuery('rust');
    store.clearSearch();
    store.openItem('BV1hist0');
    store.openItem('BV1hist1'); // unavailable -> ignored
    store.openItem('cv2024'); // article -> emits openItem
    store.openAuthor('10000');
    store.openAuthor('   '); // blank -> ignored
    store.removeItem('BV1hist1');
    store.goLogin();

    expect(intents).toEqual([
      { kind: 'historyAction', op: 'switchTab', tab: 'cloud' },
      { kind: 'historyAction', op: 'setQuery', query: 'rust' },
      { kind: 'historyAction', op: 'clearSearch' },
      { kind: 'historyAction', op: 'openItem', id: 'BV1hist0' },
      { kind: 'historyAction', op: 'openItem', id: 'cv2024' },
      { kind: 'historyAction', op: 'openAuthor', mid: '10000' },
      { kind: 'historyAction', op: 'removeItem', id: 'BV1hist1' },
      { kind: 'historyAction', op: 'goLogin' },
    ]);

    // Pure-TS library card menu for local history: queue, watchLater, block confirm, direct remove
    intents.length = 0;
    store.openItemMenu('BV1hist0', [10, 20, 30, 40]);
    const localMenu = overlay.active();
    expect(localMenu?.kind).toBe('menu');
    if (localMenu?.kind === 'menu') {
      expect(localMenu.anchor).toEqual({ x: 10, y: 20, width: 30, height: 40 });
      expect(localMenu.items.map((it) => it.label)).toEqual([
        '下一个播放',
        '加入播放队列',
        '加入稍后再看',
        '前往 UP 主空间',
        '屏蔽此 UP 主',
        '删除历史记录',
      ]);
    }
    expect(intents.filter((i) => i.kind === 'historyAction')).toEqual([]);
    expect(overlay.selectMenu(0)).toBe(true);
    store.openItemMenu('BV1hist0');
    expect(overlay.selectMenu(1)).toBe(true);
    store.openItemMenu('BV1hist0');
    expect(overlay.selectMenu(2)).toBe(true);
    // Block author requires danger confirm
    store.openItemMenu('BV1hist0');
    expect(overlay.selectMenu(4)).toBe(true);
    const blockConfirm = overlay.active();
    expect(blockConfirm?.kind).toBe('confirm');
    if (blockConfirm?.kind === 'confirm') {
      expect(blockConfirm.message).toBe('屏蔽「UP主_0」？');
      expect(blockConfirm.danger).toBe(true);
    }
    expect(overlay.confirmActive()).toBe(true);
    // Local history delete fires directly without confirm
    store.openItemMenu('BV1hist0');
    expect(overlay.selectMenu(5)).toBe(true);
    expect(overlay.activeKind()).toBeNull();
    expect(intents.filter((i) => i.kind === 'historyAction')).toEqual([
      { kind: 'historyAction', op: 'queueNext', id: 'BV1hist0' },
      { kind: 'historyAction', op: 'enqueue', id: 'BV1hist0' },
      { kind: 'historyAction', op: 'addWatchLater', id: 'BV1hist0' },
      { kind: 'historyAction', op: 'blockAuthor', id: 'BV1hist0' },
      { kind: 'historyAction', op: 'removeItem', id: 'BV1hist0' },
    ]);

    // promptSearch opens TsOverlayStore input -> submit emits setQuery
    intents.length = 0;
    store.promptSearch();
    expect(overlay.active()?.kind).toBe('input');
    intents.length = 0;
    expect(overlay.submitInput('鬼畜合集')).toBeNull();
    expect(intents).toEqual([{ kind: 'historyAction', op: 'setQuery', query: '鬼畜合集' }]);

    // clearLocal opens TsOverlayStore confirm -> confirm emits clearLocalHistory
    store.clearLocal();
    expect(overlay.active()?.kind).toBe('confirm');
    intents.length = 0;
    expect(overlay.confirmActive()).toBe(true);
    expect(intents).toEqual([{ kind: 'historyAction', op: 'clearLocalHistory' }]);

    // Sync to cloud tab with paused + hasMore + hasPausedState.
    intents.length = 0;
    store.sync(
      makeProjection({
        cloud: true,
        activeBusiness: 'all',
        hasPausedState: true,
        paused: true,
        hasMore: true,
        items,
      }),
    );
    expect(store.activeTab()).toBe('cloud');
    expect(store.maxContentWidth()).toBe(HISTORY_CLOUD_MAX_WIDTH);

    // Cloud history menu delete requires confirm before emitting removeItem, and finished/watched renders 已看完.
    const finishedItem = formatHistoryVideoItem(
      makeHistoryItem({
        index: 0,
        id: 'BV1DONE',
        durationMs: 600_000,
        positionMs: 0,
        watched: true,
      }),
      true,
    );
    expect(finishedItem.statusText).toBe('已看完');
    expect(finishedItem.progress).toBe(1);

    intents.length = 0;
    store.openItemMenu('BV1hist0');
    expect(overlay.activeKind()).toBe('menu');
    expect(overlay.selectMenu(5)).toBe(true);
    expect(overlay.activeKind()).toBe('confirm');
    expect(intents.filter((i) => i.kind === 'historyAction')).toEqual([]);
    expect(overlay.confirmActive()).toBe(true);
    expect(intents.filter((i) => i.kind === 'historyAction')).toEqual([
      { kind: 'historyAction', op: 'removeItem', id: 'BV1hist0' },
    ]);

    intents.length = 0;
    store.selectBusiness('all'); // already active -> no-op
    store.selectBusiness('pgc');
    store.resumeCloudHistory();
    store.retryCloudShadow();
    store.clearLocal(); // cloud tab -> ignored
    store.loadMore();
    store.loadMore(); // deduplicated while in flight!

    expect(intents).toEqual([
      { kind: 'historyAction', op: 'selectBusiness', business: 'pgc' },
      { kind: 'historyAction', op: 'resumeCloudHistory' },
      { kind: 'historyAction', op: 'retryCloudShadow' },
      { kind: 'historyAction', op: 'loadMore' },
    ]);

    // Cloud menu via TsOverlayStore: toggle paused -> setCloudPaused, clear -> confirm -> clearCloudHistory
    store.openCloudMenu([100, 12, 44, 44]);
    const cloudMenu = overlay.active();
    expect(cloudMenu?.kind).toBe('menu');
    if (cloudMenu?.kind === 'menu') {
      expect(cloudMenu.items.map((it) => it.label)).toEqual([
        '恢复云端历史记录',
        '清空 B 站云端历史',
      ]);
    }
    intents.length = 0;
    expect(overlay.selectMenu(0)).toBe(true);
    expect(intents).toEqual([{ kind: 'historyAction', op: 'setCloudPaused', paused: false }]);

    store.openCloudMenu([100, 12, 44, 44]);
    expect(overlay.selectMenu(1)).toBe(true);
    expect(overlay.active()?.kind).toBe('confirm');
    intents.length = 0;
    expect(overlay.confirmActive()).toBe(true);
    expect(intents).toEqual([{ kind: 'historyAction', op: 'clearCloudHistory' }]);

    // Next sync unlocks loadMore.
    intents.length = 0;
    store.sync(
      makeProjection({
        cloud: true,
        hasMore: true,
        loading: false,
        items: [...items, makeHistoryItem({ index: 3 })],
      }),
    );
    store.loadMore();
    expect(intents).toEqual([{ kind: 'historyAction', op: 'loadMore' }]);

    // LoadFailure sync + retry + append failure suppresses duplicate auto loadMore.
    intents.length = 0;
    const appendErr: LoadFailure = {
      phase: 'append',
      message: '分页加载失败',
      retryable: true,
    };
    store.sync(
      makeProjection({
        cloud: true,
        hasMore: true,
        loading: false,
        items,
      }),
      appendErr,
    );
    expect(store.loadFailure()).toEqual(appendErr);
    store.loadMore();
    expect(intents).toEqual([]);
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
    store.reset();
    expect(store.loadFailure()).toBeNull();
    expect(store.items()).toEqual([]);
    expect(store.cloud()).toBe(false);
  });

  test('emits stable id on removeItem and handles long CJK history queries & TOO_LONG gracefully', () => {
    const intents: UiIntent[] = [];
    const store = createHistoryStore(
      (intent) => intents.push(intent),
      makeProjection({
        cloud: true,
        items: [
          makeHistoryItem({ index: 0, id: 'BV1NEW', canRemove: true }),
          makeHistoryItem({ index: 1, id: 'live_8842', canRemove: true }),
        ],
      }),
    );

    store.removeItem('live_8842');
    store.removeItem('');
    store.removeItem('   ');
    expect(intents[0]).toEqual({
      kind: 'historyAction',
      op: 'removeItem',
      id: 'live_8842',
    });

    // 120 Chinese chars (360 UTF-8 bytes > 256 bytes) passes intact.
    const cjk120 = '历'.repeat(120);
    store.setQuery(cjk120);
    expect(intents[1]).toEqual({ kind: 'historyAction', op: 'setQuery', query: cjk120 });

    // 600 Chinese chars clamps cleanly to UI_INTENT_LIMITS.historyQuery (512) without throwing.
    const cjk600 = '史'.repeat(600);
    expect(() => store.setQuery(cjk600)).not.toThrow();
    expect(intents[2]).toEqual({
      kind: 'historyAction',
      op: 'setQuery',
      query: '史'.repeat(UI_INTENT_LIMITS.historyQuery),
    });

    // Structured TOO_LONG response from bridge never throws.
    const tooLongStore = createHistoryStore(
      (): UiIntentEmitResult => ({
        ok: false,
        code: 'TOO_LONG',
        field: 'query',
        maxChars: UI_INTENT_LIMITS.historyQuery,
      }),
      makeProjection({ cloud: true }),
    );
    expect(() => tooLongStore.setQuery(cjk120)).not.toThrow();
  });
});

// ---------------------------------------------------------------------------
// 2. Mounted HistoryView & mountHistoryPage Integration Tests
// ---------------------------------------------------------------------------

describe('HistoryView mounted UI and interactions', () => {
  test('switches local/cloud tabs, respects centered max-width (976 vs 1248), and handles login gate', () => {
    const h = setupHarness(1440, 900);
    activeHarness = h;
    const intents: UiIntent[] = [];
    setTestUiIntentSink((intent) => intents.push(intent));

    const width = signal(1440);
    const height = signal(900);
    const dark = signal(false);
    const reduced = signal(false);
    const store = createHistoryStore(
      undefined,
      makeProjection({
        cloud: false,
        items: [makeHistoryItem({ index: 0 })],
      }),
    );

    const app = mountLimApp(
      (scope) =>
        HistoryView(scope, {
          width,
          height,
          viewportHeight: height,
          frame: () => makeFrame(width(), height()),
          dark,
          reduced,
          store,
          interactions: h.interactions,
        }),
      { viewport: 1, root: h.root },
    );
    activeApps.push(app);
    flushAll();

    // Local tab active; clicking B 站云端 emits switchTab('cloud').
    const tabNodes = h.findA11yNodes((spec) => spec.role === A11yRole.Tab);
    expect(tabNodes).toHaveLength(2);
    const cloudTab = tabNodes.find((n) => h.a11yNodes.get(n)?.label === 'B 站云端')!;
    const localTab = tabNodes.find((n) => h.a11yNodes.get(n)?.label === '本地')!;
    expect(h.a11yNodes.get(localTab)?.selected).toBe(true);
    expect(h.a11yNodes.get(cloudTab)?.selected).toBe(false);

    // Check Tabs container width respects local max width (976dp).
    const tabList = h.findA11yNodes((spec) => spec.role === A11yRole.TabList)[0]!;
    expect(dimLength(h.mock.getNodeStyle(tabList)?.size?.width)).toBe(HISTORY_LOCAL_MAX_WIDTH);

    h.interactions.dispatchClick(cloudTab);
    expect(intents).toEqual([{ kind: 'historyAction', op: 'switchTab', tab: 'cloud' }]);

    // Sync to unauthenticated cloud gate -> Tabs remain accessible and width widens to 1248dp.
    intents.length = 0;
    store.sync(
      makeProjection({
        cloud: true,
        authRequired: true,
      }),
    );
    flushAll();

    expect(dimLength(h.mock.getNodeStyle(tabList)?.size?.width)).toBe(HISTORY_CLOUD_MAX_WIDTH);
    expect(h.a11yNodes.get(cloudTab)?.selected).toBe(true);
    const gateTexts = h.collectTexts(h.root);
    expect(gateTexts).toContain(HISTORY_GATE_DEFAULT_HINT);

    // Clicking 去登录 emits goLogin.
    const loginBtn = h.findA11yNodes(
      (spec) => spec.role === A11yRole.Button && spec.label === HISTORY_GATE_DEFAULT_ACTION,
    )[0]!;
    h.interactions.dispatchClick(loginBtn);
    expect(intents).toEqual([{ kind: 'historyAction', op: 'goLogin' }]);

    // User can still switch back to 本地 from the gated cloud view.
    intents.length = 0;
    h.interactions.dispatchClick(localTab);
    expect(intents).toEqual([{ kind: 'historyAction', op: 'switchTab', tab: 'local' }]);

    app.unmount();
    activeApps.pop();
    assertZeroLeaks(h);
  });

  test('local toolbar: count, clear disabled state, search live/submit/clear, and <= 480dp wrap', () => {
    const h = setupHarness(1024, 800);
    activeHarness = h;
    const intents: UiIntent[] = [];
    setTestUiIntentSink((intent) => intents.push(intent));

    const width = signal(1024);
    const height = signal(800);
    const dark = signal(false);
    const reduced = signal(false);
    let searchCtrl: TextInputInstance | null = null;

    const overlay = createTsOverlayStore((intent) => intents.push(intent));
    const store = createHistoryStore(
      { emitIntent: (intent) => intents.push(intent), overlay },
      makeProjection({
        cloud: false,
        totalRecords: 0,
        items: [],
      }),
    );

    const app = mountLimApp(
      (scope) =>
        HistoryView(scope, {
          width,
          height,
          viewportHeight: height,
          frame: () => makeFrame(width(), height()),
          dark,
          reduced,
          store,
          interactions: h.interactions,
          onSearchInputController: (ctrl) => {
            searchCtrl = ctrl;
          },
        }),
      { viewport: 1, root: h.root },
    );
    activeApps.push(app);
    flushAll();

    // No search input when showSearch is false; 清空历史 disabled when canClearLocal is false.
    expect(h.findA11yNodes((s) => s.role === A11yRole.TextInput)).toHaveLength(0);
    const clearLocalDisabled = h.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '清空历史',
    )[0]!;
    expect(h.a11yNodes.get(clearLocalDisabled)?.disabled).toBe(true);
    const clearCell = h.mock.getNodeStyle(h.mock.core.engine.parent(clearLocalDisabled)!);
    expect(dimLength(clearCell?.size?.height)).toBe(36);
    expect(clearCell?.justifyContent).toBe(h.mock.core.taffy.JustifyContent.Center);
    expect(
      dimLength(h.mock.getNodeStyle(clearLocalDisabled)?.minSize?.height),
    ).toBeGreaterThanOrEqual(44);
    h.interactions.dispatchClick(clearLocalDisabled);
    expect(intents).toEqual([]);

    // Sync with 12 records (showSearch becomes true automatically when totalRecords >= 10).
    store.sync(
      makeProjection({
        cloud: false,
        totalRecords: 12,
        items: [makeHistoryItem({ index: 0 })],
      }),
    );
    flushAll();

    expect(h.collectTexts(h.root)).toContain('12 条记录');
    expect(h.findA11yNodes((s) => s.role === A11yRole.TextInput)).toHaveLength(1);
    expect(searchCtrl).not.toBeNull();

    // Live typing emits setQuery immediately.
    searchCtrl!.applyIme('Rust', 4, 4, null, null);
    flushAll();
    expect(intents).toEqual([{ kind: 'historyAction', op: 'setQuery', query: 'Rust' }]);

    // Submitting emits setQuery.
    intents.length = 0;
    searchCtrl!.applyAction('insertText', '\n');
    expect(intents).toEqual([{ kind: 'historyAction', op: 'setQuery', query: 'Rust' }]);

    // Clicking clear button inside TextInput emits clearSearch exactly once.
    intents.length = 0;
    const clearInputBtn = h.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '清除',
    )[0]!;
    h.interactions.dispatchClick(clearInputBtn);
    flushAll();
    expect(intents).toEqual([{ kind: 'historyAction', op: 'clearSearch' }]);

    // Clicking 清空历史 opens confirm dialog; confirming emits clearLocalHistory.
    intents.length = 0;
    const clearLocalEnabled = h.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '清空历史',
    )[0]!;
    expect(h.a11yNodes.get(clearLocalEnabled)?.disabled).toBe(false);
    h.interactions.dispatchClick(clearLocalEnabled);
    expect(overlay.active()?.kind).toBe('confirm');
    intents.length = 0;
    expect(overlay.confirmActive()).toBe(true);
    expect(intents).toEqual([{ kind: 'historyAction', op: 'clearLocalHistory' }]);

    // Narrow viewport <= 480dp wraps search input to full width (100%).
    width(420);
    flushAll();
    const stackedInput = h.findA11yNodes((s) => s.role === A11yRole.TextInput)[0]!;
    const stackedStyle = h.mock.getNodeStyle(stackedInput);
    expect((stackedStyle?.size?.width as unknown as DimLike | undefined)?.tag).toBe('percent');
    const touchClear = h.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '清空历史',
    )[0]!;
    expect(
      dimLength(h.mock.getNodeStyle(h.mock.core.engine.parent(touchClear)!)?.size?.height),
    ).toBe(44);

    app.unmount();
    activeApps.pop();
    assertZeroLeaks(h);
  });

  test('cloud toolbar: business chips, 44x44 cloud menu, paused banner disclosure (160ms + reducedMotion), search banner', () => {
    const h = setupHarness(1280, 800);
    activeHarness = h;
    const intents: UiIntent[] = [];
    setTestUiIntentSink((intent) => intents.push(intent));

    const width = signal(1280);
    const height = signal(800);
    const dark = signal(false);
    const reduced = signal(false);
    let searchCtrl: TextInputInstance | null = null;

    const overlay = createTsOverlayStore((intent) => intents.push(intent));
    const store = createHistoryStore(
      { emitIntent: (intent) => intents.push(intent), overlay },
      makeProjection({
        cloud: true,
        activeBusiness: 'all',
        hasPausedState: true,
        paused: false,
        items: [makeHistoryItem({ index: 0 })],
      }),
    );

    const app = mountLimApp(
      (scope) =>
        HistoryView(scope, {
          width,
          height,
          viewportHeight: height,
          frame: () => makeFrame(width(), height()),
          dark,
          reduced,
          store,
          interactions: h.interactions,
          onSearchInputController: (ctrl) => {
            searchCtrl = ctrl;
          },
        }),
      { viewport: 1, root: h.root },
    );
    activeApps.push(app);
    flushAll();

    // Verify business filter chips: 全部 / 视频 / 番剧 / 直播 with >= 44x44dp real hit area (C1-07).
    const tabLists = h.findA11yNodes((s) => s.role === A11yRole.TabList);
    const businessTabList = tabLists[tabLists.length - 1]!;
    expect(dimLength(h.mock.getNodeStyle(businessTabList)?.size?.height)).toBe(44);
    for (const label of ['全部', '视频', '番剧', '直播']) {
      const pill = h.findA11yNodes((s) => s.role === A11yRole.Tab && s.label === label)[0];
      expect(pill).toBeDefined();
      expect(dimLength(h.mock.getNodeStyle(pill!)?.minSize?.width)).toBeGreaterThanOrEqual(44);
    }
    const allChip = h.findA11yNodes((s) => s.role === A11yRole.Tab && s.label === '全部')[0]!;
    const pgcChip = h.findA11yNodes((s) => s.role === A11yRole.Tab && s.label === '番剧')[0]!;
    expect(h.a11yNodes.get(allChip)?.selected).toBe(true);
    expect(h.a11yNodes.get(pgcChip)?.selected).toBe(false);
    h.interactions.dispatchClick(pgcChip);
    expect(intents).toEqual([{ kind: 'historyAction', op: 'selectBusiness', business: 'pgc' }]);

    // Verify 44x44 cloud menu button opens pure-TS overlay menu.
    intents.length = 0;
    const cloudMenuBtn = h.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '云端历史选项',
    )[0]!;
    const menuStyle = h.mock.getNodeStyle(cloudMenuBtn);
    expect(dimLength(menuStyle?.size?.width)).toBe(44);
    expect(dimLength(menuStyle?.size?.height)).toBe(44);
    h.interactions.dispatchClick(cloudMenuBtn);
    expect(overlay.active()?.kind).toBe('menu');
    overlay.dismiss(true);

    // Cloud search input: Enter submits setQuery; no premature per-keystroke intent.
    intents.length = 0;
    expect(searchCtrl).not.toBeNull();
    searchCtrl!.applyIme('动画', 2, 2, null, null);
    flushAll();
    expect(intents).toEqual([]);
    searchCtrl!.applyAction('insertText', '\n');
    expect(intents).toEqual([{ kind: 'historyAction', op: 'setQuery', query: '动画' }]);

    // Toggle paused banner ON with reduced: false -> mounts 160ms Disclosure tween (0->1, -6->0).
    expect(HISTORY_DISCLOSURE_SLIDE_Y).toBe(-6);
    store.sync(
      makeProjection({
        cloud: true,
        paused: true,
        query: '动画',
        items: [makeHistoryItem({ index: 0 })],
      }),
    );
    flushAll();
    stepMockTweens(0.2);
    flushAll();

    const texts = h.collectTexts(h.root);
    expect(texts).toContain('已暂停记录 B 站云端观看历史');
    expect(texts).toContain('关键词“动画”的云端历史结果');

    // Click 恢复记录 -> resumeCloudHistory (with >= 44x44 hit target, C1-07).
    intents.length = 0;
    const resumeBtn = h.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '恢复记录',
    )[0]!;
    const resumeStyle = h.mock.getNodeStyle(resumeBtn);
    expect(
      dimLength(h.mock.getNodeStyle(h.mock.core.engine.parent(resumeBtn)!)?.size?.height),
    ).toBe(32);
    expect(dimLength(resumeStyle?.minSize?.height)).toBeGreaterThanOrEqual(44);
    expect(dimLength(resumeStyle?.minSize?.width)).toBeGreaterThanOrEqual(44);
    h.interactions.dispatchClick(resumeBtn);
    expect(intents).toEqual([{ kind: 'historyAction', op: 'resumeCloudHistory' }]);

    // Click 清除搜索 in search banner -> clearSearch (with >= 44x44 hit target, C1-07).
    intents.length = 0;
    const clearSearchBtn = h.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '清除搜索',
    )[0]!;
    const clearSearchStyle = h.mock.getNodeStyle(clearSearchBtn);
    expect(
      dimLength(h.mock.getNodeStyle(h.mock.core.engine.parent(clearSearchBtn)!)?.size?.height),
    ).toBe(32);
    expect(dimLength(clearSearchStyle?.minSize?.height)).toBeGreaterThanOrEqual(44);
    expect(dimLength(clearSearchStyle?.minSize?.width)).toBeGreaterThanOrEqual(44);
    h.interactions.dispatchClick(clearSearchBtn);
    expect(intents).toEqual([{ kind: 'historyAction', op: 'clearSearch' }]);

    // Turn off paused banner -> symmetric exit tween settles and unmounts cleanly, then re-open under reducedMotion.
    store.sync(
      makeProjection({
        cloud: true,
        paused: false,
        query: '',
        items: [makeHistoryItem({ index: 0 })],
      }),
    );
    flushAll();
    stepMockTweens(0.2);
    flushAll();
    expect(
      h.findA11yNodes((s) => s.role === A11yRole.Button && s.label === '恢复记录'),
    ).toHaveLength(0);

    reduced(true);
    flushAll();
    store.sync(
      makeProjection({
        cloud: true,
        paused: true,
        items: [makeHistoryItem({ index: 0 })],
      }),
    );
    flushAll();
    expect(
      h.findA11yNodes((s) => s.role === A11yRole.Button && s.label === '恢复记录'),
    ).toHaveLength(1);

    // Narrow width <= 750dp wraps cloud search input to full width.
    width(720);
    flushAll();
    const narrowSearch = h.findA11yNodes((s) => s.role === A11yRole.TextInput)[0]!;
    expect(
      (h.mock.getNodeStyle(narrowSearch)?.size?.width as unknown as DimLike | undefined)?.tag,
    ).toBe('percent');

    app.unmount();
    activeApps.pop();
    assertZeroLeaks(h);
  });

  test('date-grouped VirtualList slices long lists, binds mediaKey anchors, and triggers cloud loadMore', () => {
    const h = setupHarness(1280, 720);
    activeHarness = h;
    const intents: UiIntent[] = [];
    setTestUiIntentSink((intent) => intents.push(intent));

    const width = signal(1280);
    const height = signal(720);
    const dark = signal(false);
    const reduced = signal(false);
    let listCtrl: VirtualListController | null = null;

    // 100 items across all 4 date buckets (25 each).
    const items: LibraryVideoItemProjection[] = [];
    for (let i = 0; i < 100; i++) {
      const bucket = Math.min(3, Math.floor(i / 25)) as HistoryDateBucket;
      items.push(
        makeHistoryItem({
          index: i,
          id: `BV1long${i}`,
          mediaKey: `BV1long${i}`,
          coverAsset: `m:long-${i}`,
          title: `长列表历史视频 #${i}`,
          dateBucket: bucket,
        }),
      );
    }

    const store = createHistoryStore(
      undefined,
      makeProjection({
        cloud: true,
        hasMore: true,
        loading: false,
        items,
      }),
    );

    const app = mountLimApp(
      (scope) =>
        HistoryView(scope, {
          width,
          height,
          viewportHeight: height,
          frame: () => makeFrame(width(), height()),
          dark,
          reduced,
          store,
          interactions: h.interactions,
          onListController: (ctrl) => {
            listCtrl = ctrl;
          },
        }),
      { viewport: 1, root: h.root },
    );
    activeApps.push(app);
    flushAll();

    expect(listCtrl).not.toBeNull();
    const initialWin = listCtrl!.window();
    // 100 items in 5 columns (1216dp contentWidth -> 5 cols) = 4 headers + 20 video rows = 24 rows.
    // Viewport height ~619dp fits ~3 rows + 3 overscan -> significantly fewer than all 24 rows!
    expect(initialWin.startIndex).toBe(0);
    expect(initialWin.endIndex).toBeLessThan(12);
    expect(initialWin.bottomSpacer).toBeGreaterThan(0);

    // Mounted covers expose opaque mediaKey anchors.
    const boundKeys = Array.from(h.activeMediaBindings.values()).map((r) => r.opts?.mediaKey);
    expect(boundKeys.length).toBeGreaterThan(0);
    expect(boundKeys.length).toBeLessThan(50);
    expect(boundKeys).toContain('BV1long0');
    expect(boundKeys).not.toContain('BV1long99');

    // Today heading is mounted initially.
    const headings = h.findA11yNodes((s) => s.role === A11yRole.Heading);
    expect(headings.some((n) => h.a11yNodes.get(n)?.label === '今天')).toBe(true);

    // Scroll deep into the list via native scroll offset notification -> window advances and triggers loadMore.
    const scrollId = listCtrl!.nativeController()!.id!;
    expect(getPrimaryScrollId()).toBe(scrollId);
    notifyScrollOffsets([[scrollId, initialWin.totalHeight]]);
    flushAll();

    const bottomWin = listCtrl!.window();
    expect(bottomWin.startIndex).toBeGreaterThan(initialWin.startIndex);
    expect(bottomWin.topSpacer).toBeGreaterThan(0);
    const laterBoundKeys = Array.from(h.activeMediaBindings.values()).map((r) => r.opts?.mediaKey);
    expect(laterBoundKeys).toContain('BV1long99');
    expect(laterBoundKeys).not.toContain('BV1long0');

    // Reached end in cloud mode with hasMore: true -> emits loadMore once.
    expect(intents).toEqual([{ kind: 'historyAction', op: 'loadMore' }]);

    // Sync with hasMore: false -> shows footerText and does not emit another loadMore.
    intents.length = 0;
    store.sync(
      makeProjection({
        cloud: true,
        hasMore: false,
        items,
      }),
    );
    flushAll();
    notifyScrollOffsets([[scrollId, bottomWin.totalHeight]]);
    flushAll();
    expect(intents).toEqual([]);
    expect(h.collectTexts(h.root)).toContain('已显示全部云端历史');

    app.unmount();
    activeApps.pop();
    assertZeroLeaks(h);
  });

  test('card interactions: open video, open author, item menu, article tag, live dot, unavailable remove', () => {
    const h = setupHarness(1280, 800);
    activeHarness = h;
    const intents: UiIntent[] = [];
    setTestUiIntentSink((intent) => intents.push(intent));

    const width = signal(1280);
    const height = signal(800);
    const dark = signal(false);
    const reduced = signal(false);

    const items: LibraryVideoItemProjection[] = [
      makeHistoryItem({
        index: 0,
        id: 'BV1video',
        mediaKey: 'BV1video',
        title: '普通视频条目',
        author: '影视飓风',
        authorId: '946974',
        durationMs: 1_085_000,
        positionMs: 650_000,
      }),
      makeHistoryItem({
        index: 1,
        id: 'cv9988',
        mediaKey: 'cv9988',
        title: '深度长文专栏',
        author: '技术编辑部',
        authorId: '88888',
        business: 'article',
        durationMs: 0,
        positionMs: 0,
      }),
      makeHistoryItem({
        index: 2,
        id: 'live:777',
        mediaKey: 'live:777',
        title: '直播间标题',
        author: '某主播',
        authorId: '77777',
        business: 'live',
        liveOnline: true,
        durationMs: 0,
        positionMs: 0,
      }),
      makeHistoryItem({
        index: 3,
        id: 'BV1gone',
        mediaKey: 'BV1gone',
        title: '已失效视频',
        author: '已注销',
        authorId: '',
        unavailable: true,
        canOpen: false,
        canRemove: true,
      }),
      makeHistoryItem({
        index: 4,
        id: 'live:888',
        mediaKey: 'live:888',
        title: '未开播房间',
        author: '休息主播',
        authorId: '88889',
        business: 'live',
        liveOnline: false,
        durationMs: 0,
        positionMs: 0,
      }),
    ];

    const overlay = createTsOverlayStore((intent) => intents.push(intent));
    const store = createHistoryStore(
      { emitIntent: (intent) => intents.push(intent), queueVisible: () => true, overlay },
      makeProjection({
        cloud: true,
        items,
      }),
    );

    const app = mountLimApp(
      (scope) =>
        HistoryView(scope, {
          width,
          height,
          viewportHeight: height,
          frame: () => makeFrame(width(), height()),
          dark,
          reduced,
          store,
          interactions: h.interactions,
        }),
      { viewport: 1, root: h.root },
    );
    activeApps.push(app);
    flushAll();

    // Unavailable card does NOT bind a media cover anchor; valid cards do.
    const mediaKeys = Array.from(h.activeMediaBindings.values()).map((r) => r.opts?.mediaKey);
    expect(mediaKeys).toContain('BV1video');
    expect(mediaKeys).toContain('cv9988');
    expect(mediaKeys).toContain('live:777');
    expect(mediaKeys).not.toContain('BV1gone');

    const texts = h.collectTexts(h.root);
    expect(texts).toContain(HISTORY_ARTICLE_TAG_LABEL);
    expect(texts).toContain('直播中');
    expect(texts).toContain('未开播');
    expect(texts).toContain(HISTORY_UNAVAILABLE_BADGE_LABEL);

    // Verify light theme live dot color vs dark theme live dot color.
    const hasDotColor = (hex: string): boolean => {
      const target = color4f(hex);
      return h.walkSubtree(h.root).some((node) => {
        const vis = h.mock.getNodeVisual(node);
        return (
          vis?.content?.some(
            (op) =>
              op.op === 'shape' &&
              'color' in op.paint &&
              Array.isArray(op.paint.color) &&
              Math.abs(op.paint.color[0] - target[0]) < 1e-4 &&
              Math.abs(op.paint.color[1] - target[1]) < 1e-4 &&
              Math.abs(op.paint.color[2] - target[2]) < 1e-4,
          ) === true
        );
      });
    };
    expect(hasDotColor(HISTORY_LIVE_ONLINE_LIGHT)).toBe(true);
    dark(true);
    flushAll();
    expect(hasDotColor(HISTORY_LIVE_ONLINE_DARK)).toBe(true);
    dark(false);
    flushAll();

    // Click normal video card -> openItem(0).
    const videoCard = h.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '普通视频条目',
    )[0]!;
    h.interactions.dispatchClick(videoCard);

    // Click article card -> openItem(1).
    const articleCard = h.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '深度长文专栏',
    )[0]!;
    h.interactions.dispatchClick(articleCard);

    // Click unavailable card -> no-op.
    const invalidCard = h.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '已失效视频',
    )[0]!;
    h.interactions.dispatchClick(invalidCard);

    // Click author button -> openAuthor('946974').
    const authorBtn = h.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '影视飓风',
    )[0]!;
    h.interactions.dispatchClick(authorBtn);

    // Click item menu button -> opens pure-TS overlay menu (no openItemMenu intent).
    const moreBtn = h.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '更多操作',
    )[0]!;
    h.interactions.dispatchClick(moreBtn);
    expect(overlay.activeKind()).toBe('menu');
    overlay.dismiss();

    // Click unavailable remove (close) button -> removeItem(3); right-click MUST NOT remove or fire onClick!
    const removeBtn = h.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '移除失效记录',
    )[0]!;
    expect(h.interactions.dispatchClick(removeBtn, makeSecondaryPointer())).toBeFalse();
    expect(h.interactions.dispatchClick(moreBtn, makeSecondaryPointer())).toBeFalse();
    h.interactions.dispatchClick(removeBtn);

    // Right-click on normal desktop card opens pure-TS item menu via onContextMenu.
    expect(h.interactions.dispatchClick(videoCard, makeSecondaryPointer(240, 180))).toBeTrue();
    expect(overlay.activeKind()).toBe('menu');
    overlay.dismiss(true);

    expect(intents.filter((i) => i.kind === 'historyAction')).toEqual([
      { kind: 'historyAction', op: 'openItem', id: 'BV1video' },
      { kind: 'historyAction', op: 'openItem', id: 'cv9988' },
      { kind: 'historyAction', op: 'openAuthor', mid: '946974' },
      { kind: 'historyAction', op: 'removeItem', id: 'BV1gone' },
    ]);

    // Mobile layout (390dp): horizontal cards keep 44x44 touch menu & remove actions and support onContextMenu.
    intents.length = 0;
    width(390);
    flushAll();
    const mobileCard = h.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '普通视频条目',
    )[0]!;
    expect(h.interactions.dispatchClick(mobileCard, makeSecondaryPointer(120, 220))).toBeTrue();
    expect(overlay.activeKind()).toBe('menu');
    overlay.dismiss(true);
    const mobileMoreBtn = h.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '更多操作',
    )[0]!;
    expect(dimLength(h.mock.getNodeStyle(mobileMoreBtn)?.size?.width)).toBe(44);
    expect(dimLength(h.mock.getNodeStyle(mobileMoreBtn)?.size?.height)).toBe(44);
    h.interactions.dispatchClick(mobileMoreBtn);
    expect(overlay.activeKind()).toBe('menu');
    overlay.dismiss(true);
    const mobileRemoveBtn = h.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '移除失效记录',
    )[0]!;
    expect(h.interactions.dispatchClick(mobileRemoveBtn, makeSecondaryPointer())).toBeFalse();
    h.interactions.dispatchClick(mobileRemoveBtn);
    expect(intents.filter((i) => i.kind === 'historyAction')).toEqual([
      { kind: 'historyAction', op: 'removeItem', id: 'BV1gone' },
    ]);

    app.unmount();
    activeApps.pop();
    assertZeroLeaks(h);
  });

  test('skeleton, empty state with reset action, dark/light theme, and responsive phone/tablet/desktop layouts', () => {
    const h = setupHarness(360, 780);
    activeHarness = h;
    const intents: UiIntent[] = [];
    setTestUiIntentSink((intent) => intents.push(intent));

    const width = signal(360);
    const height = signal(780);
    const dark = signal(false);
    const reduced = signal(false);

    const store = createHistoryStore(
      undefined,
      makeProjection({
        cloud: true,
        loading: true,
        items: [],
      }),
    );

    const app = mountLimApp(
      (scope) =>
        HistoryView(scope, {
          width,
          height,
          viewportHeight: height,
          frame: () => makeFrame(width(), height()),
          dark,
          reduced,
          store,
          interactions: h.interactions,
        }),
      { viewport: 1, root: h.root },
    );
    activeApps.push(app);
    flushAll();

    // Small phone (360dp) skeleton renders 104dp wide covers (8 cards for cloud non-search).
    const smallCoverSkels = h.walkSubtree(h.root).filter((n) => {
      const st = h.mock.getNodeStyle(n);
      return dimLength(st?.size?.width) === 104;
    });
    expect(smallCoverSkels).toHaveLength(8);

    // Regular phone (390dp) switches cover width to 120dp.
    width(390);
    flushAll();
    const phoneCoverSkels = h.walkSubtree(h.root).filter((n) => {
      const st = h.mock.getNodeStyle(n);
      return dimLength(st?.size?.width) === 120;
    });
    expect(phoneCoverSkels).toHaveLength(8);

    // Empty state with resetLabel renders lightweight EmptyState (no heavy circular icon) and reset button emits clearSearch.
    store.sync(
      makeProjection({
        cloud: true,
        loading: false,
        query: '不存在的视频',
        items: [],
      }),
    );
    flushAll();

    expect(h.collectTexts(h.root)).toContain('未找到与“不存在的视频”匹配的云端历史记录。');
    const hasHeavyMedallion = h.walkSubtree(h.root).some((n) => {
      const st = h.mock.getNodeStyle(n);
      return dimLength(st?.size?.width) === 56 && dimLength(st?.size?.height) === 56;
    });
    expect(hasHeavyMedallion).toBe(false);
    const resetBtns = h.findA11yNodes((s) => s.role === A11yRole.Button && s.label === '清除搜索');
    expect(resetBtns.length).toBeGreaterThanOrEqual(1);
    for (const btn of resetBtns) {
      expect(dimLength(h.mock.getNodeStyle(btn)?.minSize?.height)).toBeGreaterThanOrEqual(44);
    }
    h.interactions.dispatchClick(resetBtns[resetBtns.length - 1]!);
    expect(intents).toEqual([{ kind: 'historyAction', op: 'clearSearch' }]);

    // Tablet (768dp) and Desktop (1280dp) switch to Display.Grid video rows.
    store.sync(
      makeProjection({
        cloud: true,
        loading: false,
        query: '',
        items: [
          makeHistoryItem({ index: 0 }),
          makeHistoryItem({ index: 1 }),
          makeHistoryItem({ index: 2 }),
          makeHistoryItem({ index: 3 }),
        ],
      }),
    );
    width(768);
    flushAll();

    const tabletGrids = h
      .walkSubtree(h.root)
      .filter((n) => h.mock.getNodeStyle(n)?.display === h.mock.core.taffy.Display.Grid);
    expect(tabletGrids.length).toBeGreaterThanOrEqual(1);
    expect(h.mock.getNodeStyle(tabletGrids[0]!)?.gridTemplateColumns).toHaveLength(3);

    // Dark theme switch updates page header underlay color to DARK_PALETTE.bg.
    const hasBg = (hex: string): boolean => {
      const target = color4f(hex);
      return h.walkSubtree(h.root).some((n) => {
        const vis = h.mock.getNodeVisual(n);
        return (
          vis?.underlay?.some(
            (op) =>
              op.op === 'shape' &&
              'color' in op.paint &&
              Array.isArray(op.paint.color) &&
              Math.abs(op.paint.color[0] - target[0]) < 1e-4 &&
              Math.abs(op.paint.color[1] - target[1]) < 1e-4 &&
              Math.abs(op.paint.color[2] - target[2]) < 1e-4,
          ) === true
        );
      });
    };
    expect(hasBg(LIGHT_PALETTE.bg)).toBe(true);
    dark(true);
    flushAll();
    expect(hasBg(DARK_PALETTE.bg)).toBe(true);

    // Row height estimator returns positive finite numbers across breakpoints.
    const sampleRow = buildHistoryVirtualRows(
      [formatHistoryVideoItem(makeHistoryItem({ index: 0 }), false)],
      DEFAULT_HISTORY_GROUP_LABELS,
      false,
      1,
    );
    expect(estimateHistoryVirtualRowHeight(sampleRow[0]!, 358, 390)).toBe(34);
    expect(estimateHistoryVirtualRowHeight(sampleRow[1]!, 358, 390)).toBe(90);
    expect(estimateHistoryVirtualRowHeight(sampleRow[1]!, 976, 1280)).toBeGreaterThan(220);

    app.unmount();
    activeApps.pop();
    assertZeroLeaks(h);
  });

  test('mountHistoryPage syncs host snapshots and leaves zero leaks on Scope unmount', () => {
    const h = setupHarness(1280, 800);
    activeHarness = h;
    const intents: UiIntent[] = [];
    setTestUiIntentSink((intent) => intents.push(intent));

    const makeAddress = (overrides: Partial<HistoryPageAddress> = {}): HistoryPageAddress => ({
      w: 1280,
      h: 800,
      viewportHeight: 800,
      dpr: 2,
      top: 56,
      bottom: 0,
      mini: 0,
      route: 'history',
      params: { tab: 'local' },
      settings: null,
      systemDark: false,
      fullscreen: false,
      reduced: false,
      loading: false,
      failed: false,
      generation: '1',
      snapshot: {
        empty: false,
        hasGrid: true,
        next: false,
        pending: false,
        authenticated: true,
        userId: '42',
        frame: makeFrame(1280, 800),
        historyData: makeProjection({
          cloud: false,
          totalRecords: 12,
          items: [
            makeHistoryItem({ index: 0, dateBucket: 0 }),
            makeHistoryItem({ index: 1, dateBucket: 1 }),
          ],
        }),
      },
      ...overrides,
    });

    const address = signal<HistoryPageAddress>(makeAddress());
    const dark = signal(false);
    const reduced = signal(false);
    const store = createHistoryStore();
    let mountedSync: ((addr: HistoryPageAddress) => void) | null = null;

    const app = mountLimApp(
      (scope) => {
        const mounted = mountHistoryPage(scope, {
          address,
          dark,
          reduced,
          interactions: h.interactions,
          stores: { history: store },
        });
        mountedSync = mounted.sync;
        return mounted.node;
      },
      { viewport: 1, root: h.root },
    );
    activeApps.push(app);
    flushAll();

    expect(HISTORY_TABS_HEIGHT).toBe(44);
    expect(h.activeMediaBindings.size).toBe(2);

    // Sync to cloud paused + searching state via mounted.sync().
    const cloudAddr = makeAddress({
      params: { tab: 'cloud', business: 'archive', keyword: 'LIM' },
      snapshot: {
        empty: false,
        hasGrid: true,
        next: true,
        pending: false,
        authenticated: true,
        userId: '42',
        frame: makeFrame(1280, 800),
        historyData: makeProjection({
          cloud: true,
          activeBusiness: 'archive',
          paused: true,
          query: 'LIM',
          hasMore: true,
          items: [makeHistoryItem({ index: 0, mediaKey: 'BV1cloud0' })],
        }),
      },
    });
    address(cloudAddr);
    mountedSync!(cloudAddr);
    flushAll();

    expect(h.activeMediaBindings.size).toBe(1);
    expect(Array.from(h.activeMediaBindings.values())[0]?.opts?.mediaKey).toBe('BV1cloud0');

    // Also test fallback projection when historyData is absent (guest cloud gate).
    const fallbackAddr = makeAddress({
      params: { tab: 'cloud' },
      snapshot: {
        empty: true,
        hasGrid: false,
        next: false,
        pending: false,
        authenticated: false,
        userId: '0',
      },
    });
    address(fallbackAddr);
    mountedSync!(fallbackAddr);
    flushAll();

    expect(h.collectTexts(h.root)).toContain(HISTORY_GATE_DEFAULT_HINT);

    // Full unmount -> strict zero-leak verification!
    app.unmount();
    activeApps.pop();
    assertZeroLeaks(h);
  });

  test('focuses host IME with search action on local/cloud search inputs and handles RetryState for initial/refresh/append failures', () => {
    const h = setupHarness(1280, 800);
    activeHarness = h;
    const intents: UiIntent[] = [];
    setTestUiIntentSink((intent) => intents.push(intent));

    const focusCalls: { readonly id: number; readonly opts: TextInputHostFocusOptions }[] = [];
    const docs = new Map<number, string>();
    let nextInputId = 1;
    const makeSnap = (text: string): TextEditingSnapshot => ({
      text,
      selectionBase: text.length,
      selectionExtent: text.length,
      affinity: 'downstream',
      composingStart: null,
      composingEnd: null,
      scrollX: 0,
      canUndo: false,
      canRedo: false,
      revision: 1,
    });
    g.__lim_text_input = {
      create: () => {
        const id = nextInputId++;
        docs.set(id, '');
        return id;
      },
      destroy: (id) => docs.delete(id),
      value: (id) => makeSnap(docs.get(id) ?? ''),
      setText: (id, text) => {
        const changed = (docs.get(id) ?? '') !== text;
        docs.set(id, text);
        return { ...EMPTY_TEXT_EDIT_EFFECTS, textChanged: changed };
      },
      setValue: (id, text) => {
        docs.set(id, text);
        return { ...EMPTY_TEXT_EDIT_EFFECTS, textChanged: true };
      },
      applyImeValue: (id, text) => {
        docs.set(id, text);
        return { ...EMPTY_TEXT_EDIT_EFFECTS, textChanged: true };
      },
      applyAction: () => EMPTY_TEXT_EDIT_EFFECTS,
      selectPosition: () => EMPTY_TEXT_EDIT_EFFECTS,
      selectWord: () => EMPTY_TEXT_EDIT_EFFECTS,
      beginSelectionDrag: () => EMPTY_TEXT_EDIT_EFFECTS,
      beginWordSelectionDrag: () => EMPTY_TEXT_EDIT_EFFECTS,
      updateSelectionDrag: () => EMPTY_TEXT_EDIT_EFFECTS,
      endSelectionDrag: () => EMPTY_TEXT_EDIT_EFFECTS,
      beginHandleDrag: () => EMPTY_TEXT_EDIT_EFFECTS,
      updateHandleDrag: () => EMPTY_TEXT_EDIT_EFFECTS,
      endHandleDrag: () => EMPTY_TEXT_EDIT_EFFECTS,
      clampViewportScroll: () => ({ changed: false, scrollX: 0 }),
      panViewportScroll: () => ({ changed: false, scrollX: 0 }),
      autoScrollVelocity: () => 0,
      stepAutoScroll: () => ({ changed: false, scrollX: 0 }),
      focus: (id, _node, opts) => {
        focusCalls.push({ id, opts });
      },
      blur: () => {},
      detach: () => {},
      notifyProgrammaticSync: () => {},
    };

    const makeAddress = (
      proj: HistoryProjection,
      loadFailure: LoadFailure | null = null,
    ): HistoryPageAddress => ({
      w: 1280,
      h: 800,
      viewportHeight: 800,
      dpr: 2,
      top: 56,
      bottom: 0,
      mini: 0,
      route: 'history',
      params: { tab: proj.cloud ? 'cloud' : 'local' },
      settings: null,
      systemDark: false,
      fullscreen: false,
      reduced: false,
      loading: proj.loading,
      failed: loadFailure !== null,
      generation: '1',
      loadFailure,
      snapshot: {
        empty: proj.items.length === 0,
        hasGrid: proj.items.length > 0,
        next: proj.hasMore,
        pending: proj.pending,
        authenticated: true,
        userId: '42',
        frame: makeFrame(1280, 800),
        historyData: proj,
      },
    });

    const address = signal<HistoryPageAddress>(
      makeAddress(
        makeProjection({
          cloud: false,
          totalRecords: 10,
          items: [],
        }),
        { phase: 'initial', message: '历史记录加载失败', retryable: true },
      ),
    );
    const dark = signal(false);
    const reduced = signal(false);
    const store = createHistoryStore();
    let mountedSync: ((addr: HistoryPageAddress) => void) | null = null;

    const app = mountLimApp(
      (scope) => {
        const mounted = mountHistoryPage(scope, {
          address,
          dark,
          reduced,
          interactions: h.interactions,
          stores: { history: store },
        });
        mountedSync = mounted.sync;
        return mounted.node;
      },
      { viewport: 1, root: h.root },
    );
    activeApps.push(app);
    flushAll();

    // 1. Local search input focuses host IME with search: true and handles host sync/submit.
    const localInput = h.findA11yNodes((s) => s.role === A11yRole.TextInput)[0]!;
    h.interactions.dispatchClick(localInput);
    flushAll();
    expect(focusCalls.length).toBeGreaterThanOrEqual(1);
    expect(focusCalls[focusCalls.length - 1]!.opts.search).toBe(true);
    const localInputId = focusCalls[focusCalls.length - 1]!.id;
    docs.set(localInputId, '鬼畜');
    dispatchTextInputHostEvent({ kind: 'imeSync', controllerId: localInputId });
    dispatchTextInputHostEvent({ kind: 'submit', controllerId: localInputId });
    flushAll();
    expect(intents).toContainEqual({ kind: 'historyAction', op: 'setQuery', query: '鬼畜' });

    // 2. Initial failure renders RetryState and suppresses EmptyState ('还没有观看历史').
    intents.length = 0;
    expect(
      h.findA11yNodes((s) => s.role === A11yRole.Heading && s.label === '加载失败'),
    ).toHaveLength(1);
    expect(h.collectTexts(h.root)).toContain('历史记录加载失败');
    expect(h.collectTexts(h.root)).not.toContain('还没有观看历史');
    const retryInitial = h.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '重试',
    )[0]!;
    h.interactions.dispatchClick(retryInitial);
    expect(intents).toEqual([{ kind: 'retry', phase: 'initial' }]);

    // 3. Cloud tab: refresh failure keeps items + shows refresh RetryState banner; cloud search uses search IME action.
    intents.length = 0;
    const refreshAddr = makeAddress(
      makeProjection({
        cloud: true,
        items: [makeHistoryItem({ index: 0, title: '云端保留条目' })],
      }),
      { phase: 'refresh', message: '云端刷新异常', retryable: true },
    );
    address(refreshAddr);
    mountedSync!(refreshAddr);
    flushAll();

    const cloudInput = h.findA11yNodes((s) => s.role === A11yRole.TextInput)[0]!;
    h.interactions.dispatchClick(cloudInput);
    flushAll();
    expect(focusCalls[focusCalls.length - 1]!.opts.search).toBe(true);
    const cloudInputId = focusCalls[focusCalls.length - 1]!.id;
    docs.set(cloudInputId, '纪录片');
    dispatchTextInputHostEvent({ kind: 'imeSync', controllerId: cloudInputId });
    dispatchTextInputHostEvent({ kind: 'submit', controllerId: cloudInputId });
    flushAll();
    expect(intents).toContainEqual({ kind: 'historyAction', op: 'setQuery', query: '纪录片' });

    intents.length = 0;
    expect(
      h.findA11yNodes((s) => s.role === A11yRole.Heading && s.label === '刷新失败'),
    ).toHaveLength(1);
    expect(h.collectTexts(h.root)).toContain('云端保留条目');
    const retryRefresh = h.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '重试',
    )[0]!;
    h.interactions.dispatchClick(retryRefresh);
    expect(intents).toEqual([{ kind: 'retry', phase: 'refresh' }]);

    // 4. Append failure in cloud mode renders RetryState footer bar and suppresses end-of-list footer text!
    intents.length = 0;
    const appendAddr = makeAddress(
      makeProjection({
        cloud: true,
        hasMore: false,
        items: [makeHistoryItem({ index: 0, title: '云端保留条目' })],
      }),
      { phase: 'append', message: '加载下一页历史失败', retryable: true },
    );
    address(appendAddr);
    mountedSync!(appendAddr);
    flushAll();

    expect(
      h.findA11yNodes((s) => s.role === A11yRole.Heading && s.label === '加载更多失败'),
    ).toHaveLength(1);
    expect(h.collectTexts(h.root)).toContain('加载下一页历史失败');
    expect(h.collectTexts(h.root)).not.toContain('已显示全部云端历史');
    const retryAppend = h.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '重试',
    )[0]!;
    h.interactions.dispatchClick(retryAppend);
    expect(intents).toEqual([{ kind: 'retry', phase: 'append' }]);

    app.unmount();
    activeApps.pop();
    assertZeroLeaks(h);
  });
});
