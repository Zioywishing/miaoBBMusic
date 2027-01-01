import { afterEach, describe, expect, test } from 'bun:test';
import { flushAll, mountLimApp, signal, type MountedLimApp } from '@lim/signals-runtime';
import type {
  Dim,
  LimCoreGlobal,
  Matrix3,
  NativePictureCmd,
  NodeHandle,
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
  type LimTextGlobal,
  type ParagraphSpec,
  type PointerDetail,
} from '@lim/signals-widgets';
import { createStrictMockLimCore } from '../../../lim/bindings/js/signals-runtime/tests/mockLimCore';
import { computeVideoCardHeight, type VirtualGridController } from '../../components';
import type { LoadFailure } from '../../contracts/loadFailure';
import type {
  FeedCardProjection,
  FeedTabProjection,
  HomeProjection,
  RankingProjection,
  WeeklyIssueOption,
} from '../../contracts/feed';
import type { PageFrame } from '../../contracts/page';
import {
  FeedGridView,
  HOME_STRIP_DESKTOP_HEIGHT,
  HOME_STRIP_TOUCH_HEIGHT,
  RANKING_BAR_DESKTOP_HEIGHT,
  RANKING_BAR_TOUCH_HEIGHT,
  readFeedFrame,
  type FeedPageAddress,
} from '../../features/videoFeed/FeedGridView';
import { observedLayoutCount } from '../../native/layoutMeasure';
import type { LimMediaImageGlobal, MediaImageBindOptions } from '../../native/mediaImage';
import type { LimMotionGlobal } from '../../native/motion';
import {
  clearPrimaryScrolls,
  clearScrollOffsetObservers,
  getPrimaryScrollId,
  notifyScrollOffsets,
  type LimScrollGlobal,
} from '../../native/scroll';
import { emitUiIntent, setTestUiIntentSink, type UiIntent } from '../../native/uiIntents';
import {
  resetFeedCardMenuSession,
  setFeedMenuAuthenticated,
  syncFeedCardMenuFacts,
} from '../../features/videoCard/feedMenu';
import { createTsOverlayStore } from '../../stores/overlay';
import {
  DEFAULT_HOME_CATEGORIES,
  DEFAULT_RANKING_BOARDS,
  FEED_END_FOOTER_TEXT,
  PULL_INDICATOR_SIZE,
  buildFallbackHomeTabs,
  buildFallbackRankingBoards,
  computeFeedGridMetrics,
  computeFeedPlaceholderCount,
  createHomeStore,
  createPullToRefresh,
  createRankingStore,
  formatFeedCardDuration,
  formatRankingSummaryText,
  formatWeeklyIssueLabel,
  type PullToRefreshController,
} from '../../stores/feed';
import { DARK_PALETTE, LIGHT_PALETTE, color4f, edgeMargin } from '../../theme/tokens';
import { mountRankingPage } from '../Ranking/view';
import { mountHomePage } from './view';

interface TestGlobals {
  __lim_core?: LimCoreGlobal | undefined;
  __lim_host_io?: LimHostIoGlobal | undefined;
  __lim_a11y?: LimA11yGlobal | undefined;
  __lim_scroll?: LimScrollGlobal | undefined;
  __lim_motion?: LimMotionGlobal | undefined;
  __lim_media_image?: LimMediaImageGlobal | undefined;
  __lim_text?: LimTextGlobal | undefined;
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

function makeFeedFrame(width: number, height: number, ranked = false): PageFrame {
  const edge = edgeMargin(width);
  const rail = !ranked && width > 750 ? 60 + edge : 0;
  const left = edge + rail;
  const available = Math.max(1, width - left - edge);
  const limit = width < 1280 ? 1032 : 1248;
  const contentWidth = Math.min(available, limit);
  const x = left + (available - contentWidth) * 0.5;
  const y = edge;
  const bottom = width <= 750 ? 96 : 0;
  return {
    x,
    y,
    width: contentWidth,
    height: Math.max(1, height - y - bottom),
    top: edge,
    bottom,
  };
}

function makeCard(index: number, overrides: Partial<FeedCardProjection> = {}): FeedCardProjection {
  return {
    index,
    mediaKey: `BV1TEST${String(index).padStart(5, '0')}`,
    coverAsset: `m:cover-${index}`,
    title: `测试视频标题 #${index} · 城市漫游实录`,
    author: `创作者${index}`,
    authorId: String(10000 + index),
    playCount: 125_000 + index * 1000,
    durationMs: 272_000,
    publishTs: 1_760_000_000,
    progress: null,
    editorialNote: '',
    rank: null,
    canOpenMenu: true,
    ...overrides,
  };
}

function makeHomeTabs(active = 'rcmd'): readonly FeedTabProjection[] {
  return buildFallbackHomeTabs(active);
}

function makeRankingBoards(active = 'popular'): readonly FeedTabProjection[] {
  return buildFallbackRankingBoards(active);
}

function makeWeeklyIssues(activeNumber = 371): readonly WeeklyIssueOption[] {
  return [
    {
      number: 371,
      name: '每周必看第 371 期 05.01-05.07',
      active: activeNumber === 371,
    },
    {
      number: 370,
      name: '每周必看第 370 期 04.24-04.30',
      active: activeNumber === 370,
    },
  ];
}

function makeHomeProjection(overrides: Partial<HomeProjection> = {}): HomeProjection {
  const active = overrides.activeCategory ?? 'rcmd';
  return {
    showCategories: true,
    activeCategory: active,
    categories: makeHomeTabs(active),
    cards: [],
    loading: false,
    empty: false,
    hasMore: true,
    emptyMessage: '当前暂无内容，下拉可刷新',
    issues: [],
    coarse: false,
    initialScrollY: 0,
    scrollResetToken: 0,
    ...overrides,
  };
}

function makeRankingProjection(overrides: Partial<RankingProjection> = {}): RankingProjection {
  const active = overrides.activeBoard ?? 'popular';
  return {
    activeBoard: active,
    boards: makeRankingBoards(active),
    chartLabel: active === 'weekly' ? '每周必看' : '',
    isWeekly: active === 'weekly',
    weeklyLoading: false,
    weeklyIssues: active === 'weekly' ? makeWeeklyIssues(371) : [],
    cards: [],
    loading: false,
    empty: false,
    hasMore: false,
    emptyMessage: '该榜单暂无数据',
    issues: [],
    coarse: false,
    initialScrollY: 0,
    scrollResetToken: 0,
    ...overrides,
  };
}

interface MediaBindingRecord {
  readonly node: NodeHandle;
  readonly assetKey: string;
  readonly role: string;
  readonly mediaKey?: string | undefined;
  readonly mediaTitle?: string | undefined;
  readonly mediaInstanceKey?: string | undefined;
}

interface ScrollCall {
  readonly id: number;
  readonly op: 'scrollTo' | 'animateTo';
  readonly target: readonly [number, number];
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

interface TestHarness {
  readonly mock: ReturnType<typeof createStrictMockLimCore>;
  readonly root: NodeHandle;
  readonly interactions: InteractionRegistry;
  readonly a11yNodes: Map<NodeHandle, LimA11yNodeSpec>;
  readonly activeCapabilities: Map<NodeHandle, number>;
  readonly activeScrolls: Set<number>;
  readonly scrollCalls: ScrollCall[];
  readonly activeElastics: Set<number>;
  readonly elasticEvents: ElasticEvent[];
  readonly activeSprings: Set<number>;
  readonly springEvents: SpringEvent[];
  readonly activeClocks: Set<number>;
  readonly activeMediaBindings: Map<number, MediaBindingRecord>;
  readonly textSpecsByNode: Map<NodeHandle, ParagraphSpec>;
  readonly activeTextIds: Set<number>;
  readonly slotUpdates: Array<{ readonly slot: SlotHandle; readonly value: unknown }>;
  readonly shaderColorSlots: SlotHandle[];
  getPictureCommands(handle: PictureHandle): readonly NativePictureCmd[] | undefined;
  findA11yNodes(predicate: (spec: LimA11yNodeSpec) => boolean): NodeHandle[];
  walkSubtree(node: NodeHandle): NodeHandle[];
  getAllTexts(): string[];
  setMockLayout(
    handle: NodeHandle,
    rect: { x: number; y: number; width: number; height: number },
  ): void;
  cleanup(): void;
}

function setupHarness(width = 1138, height = 711): TestHarness {
  const mock = createStrictMockLimCore();
  const pictureCommands = new Map<PictureHandle, readonly NativePictureCmd[]>();
  const customLayouts = new Map<
    NodeHandle,
    { x: number; y: number; width: number; height: number }
  >();
  const slotUpdates: Array<{ readonly slot: SlotHandle; readonly value: unknown }> = [];
  const shaderColorSlots: SlotHandle[] = [];

  mock.setOnSetSlotHook((slot, value) => {
    slotUpdates.push({ slot, value });
  });
  mock.setOnBindShaderPaintHook((spec) => {
    const colorUniform = spec.uniforms?.u_color;
    if (
      colorUniform !== undefined &&
      typeof colorUniform === 'object' &&
      '__limBrand' in colorUniform
    ) {
      shaderColorSlots.push(colorUniform as SlotHandle);
    }
  });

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

  const origLayout = mock.core.engine.layout.bind(mock.core.engine);
  (
    mock.core.engine as {
      layout: typeof mock.core.engine.layout;
    }
  ).layout = (handle) => {
    const override = customLayouts.get(handle);
    if (override !== undefined) return override;
    const base = origLayout(handle);
    if (base.width > 0 || base.height > 0) return base;
    const st = mock.getNodeStyle(handle);
    const w = dimLength(st?.size?.width) ?? dimLength(st?.minSize?.width) ?? 0;
    const h = dimLength(st?.size?.height) ?? dimLength(st?.minSize?.height) ?? 0;
    if (w > 0 && h > 0) {
      return { x: 0, y: 0, width: w, height: h };
    }
    return base;
  };

  g.__lim_core = mock.core;
  const root = mock.core.engine.createViewport(1, { width, height }, 2);

  const a11yNodes = new Map<NodeHandle, LimA11yNodeSpec>();
  const activeCapabilities = new Map<NodeHandle, number>();
  const activeScrolls = new Set<number>();
  const scrollCalls: ScrollCall[] = [];
  const scrollOffsets = new Map<number, readonly [number, number]>();
  const activeElastics = new Set<number>();
  const elasticEvents: ElasticEvent[] = [];
  const elasticSlots = new Map<number, SlotHandle<'matrix'>>();
  const activeSprings = new Set<number>();
  const springEvents: SpringEvent[] = [];
  const springSlots = new Map<number, SlotHandle<'scalar'>>();
  const activeClocks = new Set<number>();
  const activeMediaBindings = new Map<number, MediaBindingRecord>();
  const textSpecsByNode = new Map<NodeHandle, ParagraphSpec>();
  const activeTextIds = new Set<number>();

  let nextScrollId = 1;
  let nextElasticId = 1;
  let nextSpringId = 1;
  let nextClockId = 1;
  let nextMediaId = 1;
  let nextTextId = 1;

  g.__lim_host_io = {
    setNodeCapabilities(node, bits) {
      if (bits > 0) activeCapabilities.set(node, bits);
      else activeCapabilities.delete(node);
    },
    clearNodeCapabilities(node) {
      activeCapabilities.delete(node);
    },
    setPointerObservation() {},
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
      scrollCalls.push({ id, op: 'scrollTo', target: offset });
    },
    animateTo(id, target) {
      scrollOffsets.set(id, target);
      scrollCalls.push({ id, op: 'animateTo', target });
    },
    cancel() {},
    offset(id) {
      return scrollOffsets.get(id) ?? [0, 0];
    },
    destroy(id) {
      activeScrolls.delete(id);
      scrollOffsets.delete(id);
    },
  };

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
      if (slot !== undefined) mock.core.engine.setSlot(slot, target);
    },
    snapSpring(id, value) {
      springEvents.push({ id, kind: 'snap', value });
      const slot = springSlots.get(id);
      if (slot !== undefined) mock.core.engine.setSlot(slot, value);
    },
    impulseSpring() {},
    destroySpring(id) {
      activeSprings.delete(id);
      springSlots.delete(id);
    },
    createLiquidLens() {
      return 1;
    },
    setLensTarget() {},
    snapLens() {},
    impulseLens() {},
    destroyLiquidLens() {},
    createHero() {
      return 1;
    },
    setHeroState() {},
    impulseHero() {},
    destroyHero() {},
    createElastic(matrixSlot) {
      const id = nextElasticId++;
      activeElastics.add(id);
      elasticSlots.set(id, matrixSlot);
      mock.core.engine.setSlot(matrixSlot, mock.core.skia.Matrix.identity());
      return id;
    },
    setElasticTarget(id, sx, sy, tx, ty) {
      elasticEvents.push({ id, kind: 'target', sx, sy, tx, ty });
      const slot = elasticSlots.get(id);
      if (slot !== undefined) {
        const mat: Matrix3 = [sx, 0, tx, 0, sy, ty, 0, 0, 1];
        mock.core.engine.setSlot(slot, mat);
      }
    },
    impulseElastic() {},
    snapElastic(id, sx, sy, tx, ty) {
      elasticEvents.push({ id, kind: 'snap', sx, sy, tx, ty });
      const slot = elasticSlots.get(id);
      if (slot !== undefined) {
        const mat: Matrix3 = [sx, 0, tx, 0, sy, ty, 0, 0, 1];
        mock.core.engine.setSlot(slot, mat);
      }
    },
    destroyElastic(id) {
      activeElastics.delete(id);
      elasticSlots.delete(id);
    },
    createClock() {
      const id = nextClockId++;
      activeClocks.add(id);
      return id;
    },
    setClockRunning() {},
    destroyClock(id) {
      activeClocks.delete(id);
    },
    isActive: () => false,
    hasActiveAnimations: () => false,
  };

  g.__lim_media_image = {
    bind(node, assetKey, role, _imgSlot, _alphaSlot, opts?: MediaImageBindOptions) {
      const id = nextMediaId++;
      activeMediaBindings.set(id, {
        node,
        assetKey,
        role,
        mediaKey: opts?.mediaKey,
        mediaTitle: opts?.mediaTitle,
        mediaInstanceKey: opts?.mediaInstanceKey,
      });
      const picture = mock.core.skia.recordPicture([]) as unknown as ReactivePictureHandle;
      return { id, picture };
    },
    update(id, assetKey, role, opts?: MediaImageBindOptions) {
      const prev = activeMediaBindings.get(id);
      if (prev === undefined) return false;
      activeMediaBindings.set(id, {
        node: prev.node,
        assetKey,
        role,
        mediaKey: opts?.mediaKey,
        mediaTitle: opts?.mediaTitle,
        mediaInstanceKey: opts?.mediaInstanceKey,
      });
      return true;
    },
    unbind(id) {
      return activeMediaBindings.delete(id);
    },
  };

  g.__lim_text = {
    bindParagraph(node, spec) {
      const id = nextTextId++;
      activeTextIds.add(id);
      textSpecsByNode.set(node, spec);
      const picture = mock.core.skia.recordPicture([]) as unknown as ReactivePictureHandle;
      return { id, picture, width: Math.max(24, spec.text.length * 10), height: 18 };
    },
    updateParagraph(_id, node, spec) {
      textSpecsByNode.set(node, spec);
      const picture = mock.core.skia.recordPicture([]) as unknown as ReactivePictureHandle;
      return { picture, width: Math.max(24, spec.text.length * 10), height: 18 };
    },
    destroyParagraph(id, node) {
      activeTextIds.delete(id);
      if (node !== undefined) textSpecsByNode.delete(node);
    },
  };

  const interactions = new InteractionRegistry();

  const walkSubtree = (node: NodeHandle): NodeHandle[] => {
    const out: NodeHandle[] = [node];
    for (const child of mock.core.engine.children(node)) {
      out.push(...walkSubtree(child));
    }
    return out;
  };

  return {
    mock,
    root,
    interactions,
    a11yNodes,
    activeCapabilities,
    activeScrolls,
    scrollCalls,
    activeElastics,
    elasticEvents,
    activeSprings,
    springEvents,
    activeClocks,
    activeMediaBindings,
    textSpecsByNode,
    activeTextIds,
    slotUpdates,
    shaderColorSlots,
    getPictureCommands(handle) {
      return pictureCommands.get(handle);
    },
    findA11yNodes(predicate) {
      const found: NodeHandle[] = [];
      for (const [node, spec] of a11yNodes.entries()) {
        if (mock.core.engine.containsNode(node) && predicate(spec)) {
          found.push(node);
        }
      }
      return found;
    },
    walkSubtree,
    getAllTexts() {
      const texts: string[] = [];
      for (const [node, spec] of textSpecsByNode.entries()) {
        if (mock.core.engine.containsNode(node)) {
          texts.push(spec.text);
        }
      }
      return texts;
    },
    setMockLayout(handle, rect) {
      customLayouts.set(handle, rect);
    },
    cleanup() {
      interactions.clearAll();
      clearScrollOffsetObservers();
      clearPrimaryScrolls();
      resetA11yRegistry();
      setTestUiIntentSink(null);
      g.__lim_core = undefined;
      g.__lim_host_io = undefined;
      g.__lim_a11y = undefined;
      g.__lim_scroll = undefined;
      g.__lim_motion = undefined;
      g.__lim_media_image = undefined;
      g.__lim_text = undefined;
    },
  };
}

function makePointer(overrides: Partial<PointerDetail> = {}): PointerDetail {
  return {
    pointerId: 1,
    device: 'touch',
    phase: 'down',
    viewportPos: [180, 120],
    downPos: [180, 120],
    localPos: [40, 20],
    timestampSecs: 1.0,
    shift: false,
    secondary: false,
    ...overrides,
  };
}

function assertZeroLeaks(harness: TestHarness): void {
  expect(harness.mock.liveNodeCount()).toBe(1);
  expect(harness.mock.core.engine.slotCount()).toBe(0);
  expect(harness.mock.livePictureCount()).toBe(0);
  expect(harness.mock.liveEffectCount()).toBe(0);
  expect(harness.mock.liveReactiveCount()).toBe(0);
  expect(harness.activeScrolls.size).toBe(0);
  expect(harness.activeElastics.size).toBe(0);
  expect(harness.activeSprings.size).toBe(0);
  expect(harness.activeClocks.size).toBe(0);
  expect(harness.activeMediaBindings.size).toBe(0);
  expect(harness.activeCapabilities.size).toBe(0);
  expect(harness.activeTextIds.size).toBe(0);
  expect(observedLayoutCount()).toBe(0);
  expect(
    Array.from(harness.a11yNodes.keys()).filter((node) =>
      harness.mock.core.engine.containsNode(node),
    ),
  ).toHaveLength(0);
}

let activeApp: MountedLimApp | null = null;
let activeHarness: TestHarness | null = null;

afterEach(() => {
  if (activeApp !== null) {
    activeApp.unmount();
    activeApp = null;
    flushAll();
  }
  if (activeHarness !== null) {
    activeHarness.cleanup();
    activeHarness = null;
  }
});

// ---------------------------------------------------------------------------
// 1. Grid Metrics (1:1 parity with `src/tiles.rs::Grid::new`)
// ---------------------------------------------------------------------------

describe('computeFeedGridMetrics & placeholders', () => {
  test('matches src/tiles.rs::Grid::new across 300 / 390 / 800 / 1138 / 1280 viewports', () => {
    const narrow1 = computeFeedGridMetrics(300, 267, false, false);
    expect(narrow1.mobile).toBeTrue();
    expect(narrow1.columns).toBe(1);
    expect(narrow1.columnGap).toBe(12);
    expect(narrow1.rowGap).toBe(20);
    expect(narrow1.cardWidth).toBeCloseTo(267, 4);

    const phone = computeFeedGridMetrics(390, 358, false, false);
    expect(phone.mobile).toBeTrue();
    expect(phone.columns).toBe(2);
    expect(phone.columnGap).toBe(12);
    expect(phone.rowGap).toBe(20);
    expect(phone.cardWidth).toBeCloseTo(173, 4);
    expect(phone.rowHeight).toBeCloseTo(
      computeVideoCardHeight(173, { hasEditorialNote: false }),
      4,
    );

    const tabletNarrow = computeFeedGridMetrics(800, 506, false, false);
    expect(tabletNarrow.mobile).toBeFalse();
    expect(tabletNarrow.columns).toBe(2);
    expect(tabletNarrow.columnGap).toBe(16);
    expect(tabletNarrow.rowGap).toBe(24);

    const desktop1138 = computeFeedGridMetrics(1138, 1032, false, false);
    expect(desktop1138.mobile).toBeFalse();
    expect(desktop1138.columns).toBe(4);
    expect(desktop1138.cardWidth).toBeCloseTo((1032 - 48) / 4, 4);

    const wide1280 = computeFeedGridMetrics(1280, 1186, true, true);
    expect(wide1280.mobile).toBeFalse();
    expect(wide1280.columns).toBe(5);
    expect(wide1280.cardWidth).toBeCloseTo((1186 - 64) / 5, 4);
    expect(wide1280.hasEditorialNote).toBeTrue();
    expect(wide1280.rowHeight).toBeCloseTo(
      computeVideoCardHeight(wide1280.cardWidth, { hasEditorialNote: true }),
      4,
    );

    // Non-ranked Home ignores hasEditorialNotes
    const homeNoNotes = computeFeedGridMetrics(1280, 1186, false, true);
    expect(homeNoNotes.hasEditorialNote).toBeFalse();
    expect(homeNoNotes.rowHeight).toBeCloseTo(
      computeVideoCardHeight(homeNoNotes.cardWidth, { hasEditorialNote: false }),
      4,
    );

    // Full-row placeholder rounding
    expect(computeFeedPlaceholderCount(2, 6)).toBe(6);
    expect(computeFeedPlaceholderCount(4, 6)).toBe(8);
    expect(computeFeedPlaceholderCount(5, 8)).toBe(10);
    expect(computeFeedPlaceholderCount(3, 8)).toBe(9);
  });
});

// ---------------------------------------------------------------------------
// 2. Pull-to-Refresh State Machine (every single threshold & guard)
// ---------------------------------------------------------------------------

describe('createPullToRefresh state machine', () => {
  test('enforces 12dp slop, 119/120dp arming, 91/90dp hysteresis cancel, push-past-start, and 120ms retract', () => {
    let now = 1000;
    let refreshes = 0;
    const reduced = signal(false);

    const pull = createPullToRefresh({
      reduced,
      nowMs: () => now,
      onRefresh: () => {
        refreshes += 1;
      },
    });

    // 1) dy <= 12dp hidden, 13dp visible, 119dp not armed, 120dp armed
    expect(
      pull.onPointerDown(100, { scrollOffsetY: 0, isScrolling: false, nowMs: now }),
    ).toBeTrue();
    expect(pull.phase()).toBe('pulling');
    expect(pull.visible()).toBeFalse();

    const m12 = pull.onPointerMove(112, { scrollOffsetY: 0 });
    expect(m12.consumed).toBeTrue();
    expect(m12.listScrollDeltaY).toBe(0);
    expect(m12.visible).toBeFalse();
    expect(m12.armed).toBeFalse();
    expect(pull.offset()).toBe(0);

    const m13 = pull.onPointerMove(113, { scrollOffsetY: 0 });
    expect(m13.visible).toBeTrue();
    expect(m13.armed).toBeFalse();
    expect(pull.offset()).toBeGreaterThan(0);

    const m119 = pull.onPointerMove(219, { scrollOffsetY: 0 });
    expect(m119.visible).toBeTrue();
    expect(m119.armed).toBeFalse();

    const m120 = pull.onPointerMove(220, { scrollOffsetY: 0 });
    expect(m120.visible).toBeTrue();
    expect(m120.armed).toBeTrue();
    expect(pull.armed()).toBeTrue();

    // 2) Hysteresis: push back to 91dp keeps armed=true; release triggers refresh
    const m91 = pull.onPointerMove(191, { scrollOffsetY: 0 });
    expect(m91.armed).toBeTrue();
    expect(pull.armed()).toBeTrue();

    now = 1100;
    expect(pull.onPointerUp(191, { scrollOffsetY: 0, nowMs: now })).toBeTrue();
    expect(refreshes).toBe(1);
    expect(pull.phase()).toBe('retracting');
    expect(pull.retracting()).toBeTrue();
    expect(pull.visible()).toBeTrue();

    // 120ms retract progression
    const startVis = pull.visibility();
    expect(pull.step(1160)).toBeTrue();
    expect(pull.phase()).toBe('retracting');
    expect(pull.visibility()).toBeGreaterThan(0);
    expect(pull.visibility()).toBeLessThan(startVis);
    expect(pull.retractDy()).toBeLessThan(0);

    expect(pull.step(1220)).toBeFalse();
    expect(pull.phase()).toBe('idle');
    expect(pull.visible()).toBeFalse();
    expect(pull.visibility()).toBe(0);
    expect(pull.offset()).toBe(0);

    // 3) Hysteresis cancel: pull to 120dp -> push back to 90dp cancels armed; release does NOT refresh
    now = 2000;
    expect(
      pull.onPointerDown(100, { scrollOffsetY: 0, isScrolling: false, nowMs: now }),
    ).toBeTrue();
    expect(pull.onPointerMove(220, { scrollOffsetY: 0 }).armed).toBeTrue();
    const m90 = pull.onPointerMove(190, { scrollOffsetY: 0 });
    expect(m90.armed).toBeFalse();
    expect(m90.visible).toBeTrue();
    expect(pull.onPointerUp(190, { scrollOffsetY: 0, nowMs: 2050 })).toBeFalse();
    expect(refreshes).toBe(1);
    expect(pull.phase()).toBe('retracting');
    expect(pull.step(2170)).toBeFalse();
    expect(pull.phase()).toBe('idle');

    // 4) Final Up reversal directly from 125dp to 90dp without Move must NOT trigger refresh
    expect(
      pull.onPointerDown(100, { scrollOffsetY: 0, isScrolling: false, nowMs: 3000 }),
    ).toBeTrue();
    expect(pull.onPointerMove(225, { scrollOffsetY: 0 }).armed).toBeTrue();
    expect(pull.onPointerUp(190, { scrollOffsetY: 0, nowMs: 3010 })).toBeFalse();
    expect(refreshes).toBe(1);
    pull.step(3130);

    // 5) Push past touch start (dy <= 0) hands back to list scroll and stays inactive for same gesture
    expect(
      pull.onPointerDown(100, { scrollOffsetY: 0, isScrolling: false, nowMs: 4000 }),
    ).toBeTrue();
    expect(pull.onPointerMove(160, { scrollOffsetY: 0 }).consumed).toBeTrue();
    const pastStart = pull.onPointerMove(90, { scrollOffsetY: 0, nowMs: 4020 });
    expect(pastStart.consumed).toBeFalse();
    expect(pastStart.listScrollDeltaY).toBe(10); // delta=70, -dy=10 -> min(70,10)=10
    expect(pull.active()).toBeFalse();
    expect(pull.retracting()).toBeTrue();

    // Dragging down again during the same contact must NOT re-enter pull
    const retrySameContact = pull.onPointerMove(260, { scrollOffsetY: 0 });
    expect(retrySameContact.consumed).toBeFalse();
    expect(pull.active()).toBeFalse();
    expect(pull.onPointerUp(260)).toBeFalse();
    expect(refreshes).toBe(1);
    pull.step(4140);
    expect(pull.phase()).toBe('idle');

    // 6) Pointer cancel retracts over 120ms and never refreshes
    expect(
      pull.onPointerDown(100, { scrollOffsetY: 0, isScrolling: false, nowMs: 5000 }),
    ).toBeTrue();
    expect(pull.onPointerMove(230, { scrollOffsetY: 0 }).armed).toBeTrue();
    pull.onPointerCancel(5050);
    expect(pull.phase()).toBe('retracting');
    expect(refreshes).toBe(1);
    expect(pull.step(5170)).toBeFalse();
    expect(pull.phase()).toBe('idle');

    // 7) reducedMotion snaps immediately on release/cancel
    reduced(true);
    expect(
      pull.onPointerDown(100, { scrollOffsetY: 0, isScrolling: false, nowMs: 6000 }),
    ).toBeTrue();
    expect(pull.onPointerMove(230, { scrollOffsetY: 0 }).armed).toBeTrue();
    expect(pull.onPointerUp(230, { scrollOffsetY: 0, nowMs: 6010 })).toBeTrue();
    expect(refreshes).toBe(2);
    expect(pull.phase()).toBe('idle');
    expect(pull.visible()).toBeFalse();
  });

  test('blocks pull entry when off-top, scrolling/inertial, edge-blocked, or fetching', () => {
    let refreshes = 0;
    const pull = createPullToRefresh({
      onRefresh: () => {
        refreshes += 1;
      },
    });

    // Not at top
    expect(pull.onPointerDown(100, { scrollOffsetY: 24, isScrolling: false })).toBeFalse();
    expect(pull.onPointerMove(260, { scrollOffsetY: 0 }).consumed).toBeFalse();
    expect(pull.onPointerUp(260)).toBeFalse();

    // At top but inertia / returning to top (`isScrolling: true`)
    expect(pull.onPointerDown(100, { scrollOffsetY: 0, isScrolling: true })).toBeFalse();
    expect(pull.onPointerMove(260, { scrollOffsetY: 0 }).consumed).toBeFalse();
    expect(pull.onPointerUp(260)).toBeFalse();

    // System top edge gesture zone blocked
    expect(
      pull.onPointerDown(10, { scrollOffsetY: 0, isScrolling: false, edgeBlocked: true }),
    ).toBeFalse();

    // Already fetching
    expect(
      pull.onPointerDown(100, { scrollOffsetY: 0, isScrolling: false, isFetching: true }),
    ).toBeFalse();

    expect(refreshes).toBe(0);
    expect(pull.phase()).toBe('idle');
    expect(pull.visible()).toBeFalse();
  });
});

// ---------------------------------------------------------------------------
// 3. Home Page: categories, repeat-tap scroll-to-top, pull indicator, cards, virtualization
// ---------------------------------------------------------------------------

describe('Home FeedGridView & mountHomePage', () => {
  test('renders category strip toggle, 160ms tab transitions, card/author/menu intents, issues, skeleton & empty states', () => {
    const harness = setupHarness(1138, 711);
    activeHarness = harness;

    const intents: UiIntent[] = [];
    setTestUiIntentSink((intent) => intents.push(intent));

    const width = signal(1138);
    const height = signal(711);
    const frame = signal(makeFeedFrame(1138, 711, false));
    const dark = signal(false);
    const reduced = signal(false);

    const overlay = createTsOverlayStore((intent) => intents.push(intent));
    const store = createHomeStore(
      { emitIntent: (intent) => intents.push(intent), overlay, queueVisible: () => true },
      makeHomeProjection({
        showCategories: true,
        activeCategory: 'rcmd',
        loading: true,
        cards: [],
      }),
    );

    activeApp = mountLimApp(
      (scope) =>
        FeedGridView(scope, {
          width,
          height,
          viewportHeight: height,
          frame,
          dark,
          reduced,
          store,
          interactions: harness.interactions,
          enablePullToRefresh: true,
        }),
      { viewport: 1, root: harness.root },
    );
    flushAll();

    // Desktop Home category strip has 8 tabs with 34dp height
    const tabs = harness.findA11yNodes((s) => s.role === A11yRole.Tab);
    expect(tabs).toHaveLength(DEFAULT_HOME_CATEGORIES.length);
    const musicTab = harness.findA11yNodes(
      (s) => s.role === A11yRole.Tab && s.label === '音乐',
    )[0]!;
    expect(dimLength(harness.mock.getNodeStyle(musicTab)?.size?.height)).toBe(
      HOME_STRIP_DESKTOP_HEIGHT,
    );

    // Clicking active tab ('推荐') is a no-op; clicking inactive tab ('音乐') emits selectCategory
    const rcmdTab = harness.findA11yNodes((s) => s.role === A11yRole.Tab && s.label === '推荐')[0]!;
    expect(harness.a11yNodes.get(rcmdTab)?.selected).toBeTrue();
    harness.interactions.dispatchClick(rcmdTab);
    expect(intents).toEqual([]);

    harness.interactions.dispatchClick(musicTab);
    expect(intents).toEqual([{ kind: 'feedAction', op: 'selectCategory', category: 'music' }]);

    // Host switches activeCategory -> sliding capsule animates (target) & content fades (0.45 -> 1.0)
    harness.elasticEvents.length = 0;
    harness.springEvents.length = 0;
    store.sync(
      makeHomeProjection({
        showCategories: true,
        activeCategory: 'music',
        loading: false,
        hasMore: false,
        issues: [{ label: '推荐流', detail: '网络波动，请稍后重试' }],
        cards: [makeCard(0), makeCard(1, { canOpenMenu: false, authorId: '' })],
      }),
    );
    flushAll();

    expect(harness.elasticEvents.some((e) => e.kind === 'target')).toBeTrue();
    expect(harness.springEvents.some((e) => e.kind === 'snap' && e.value === 0.45)).toBeTrue();
    expect(harness.springEvents.some((e) => e.kind === 'target' && e.value === 1)).toBeTrue();

    // Load issue banner renders with Retry button
    expect(harness.getAllTexts().some((t) => t.includes('推荐流加载失败'))).toBeTrue();
    const retryBtn = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '重试',
    )[0]!;
    intents.length = 0;
    harness.interactions.dispatchClick(retryBtn);
    expect(intents).toEqual([{ kind: 'feedAction', op: 'refresh' }]);

    // Footer shows end text when !hasMore && cards.length > 0
    expect(harness.getAllTexts()).toContain(FEED_END_FOOTER_TEXT);

    // Card click -> openVideo; author click -> openAuthor; secondary click -> openTileMenu with anchor tuple
    intents.length = 0;
    const card0Btn = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '测试视频标题 #0 · 城市漫游实录',
    )[0]!;
    harness.interactions.dispatchClick(card0Btn);
    expect(intents[0]).toEqual({ kind: 'feedAction', op: 'openVideo', index: 0 });

    const author0Btn = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '创作者0',
    )[0]!;
    harness.interactions.dispatchClick(author0Btn);
    expect(intents[1]).toEqual({ kind: 'feedAction', op: 'openAuthor', mid: '10000' });

    harness.interactions.dispatchClick(
      card0Btn,
      makePointer({ device: 'mouse', phase: 'up', secondary: true, viewportPos: [210, 180] }),
    );
    expect(overlay.activeKind()).toBe('menu');
    expect(intents).toContainEqual({
      kind: 'feedAction',
      op: 'queryCardFacts',
      videoId: 'BV1TEST00000',
    });

    // A4: async host facts live-update the open TS menu in-place, and selecting block opens confirm.
    setFeedMenuAuthenticated(true);
    syncFeedCardMenuFacts({
      videoId: 'BV1TEST00000',
      aid: 9001,
      inWatchLater: true,
      isAuthorBlocked: false,
    });
    const updatedMenu = overlay.active();
    expect(updatedMenu?.kind).toBe('menu');
    if (updatedMenu?.kind === 'menu') {
      expect(updatedMenu.items.map((it) => it.label)).toContain('移出稍后再看');
      const removeIdx = updatedMenu.items.findIndex((it) => it.label === '移出稍后再看');
      intents.length = 0;
      expect(overlay.selectMenu(removeIdx)).toBe(true);
      expect(intents).toContainEqual({
        kind: 'feedAction',
        op: 'removeWatchLater',
        videoId: 'BV1TEST00000',
        aid: 9001,
      });
    }

    // Long press opens TS menu and emits queryCardFacts
    intents.length = 0;
    harness.interactions.dispatchLongPress(
      card0Btn,
      makePointer({ device: 'touch', phase: 'move', viewportPos: [140, 220] }),
    );
    expect(overlay.activeKind()).toBe('menu');
    expect(intents.filter((i) => i.kind === 'feedAction')).toEqual([
      { kind: 'feedAction', op: 'queryCardFacts', videoId: 'BV1TEST00000' },
    ]);
    overlay.dismiss(true);

    // Desktop hover-more button on VideoCard opens TS menu and emits queryCardFacts
    intents.length = 0;
    harness.interactions.dispatchHover(card0Btn);
    flushAll();
    const moreBtn = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '更多操作',
    )[0]!;
    harness.interactions.dispatchClick(moreBtn);
    expect(overlay.activeKind()).toBe('menu');
    expect(intents.filter((i) => i.kind === 'feedAction')).toEqual([
      { kind: 'feedAction', op: 'queryCardFacts', videoId: 'BV1TEST00000' },
    ]);
    overlay.dismiss(true);
    resetFeedCardMenuSession();
    harness.interactions.dispatchHover([]);
    flushAll();

    // Card 1 has canOpenMenu=false -> secondary click does not emit openTileMenu
    intents.length = 0;
    const card1Btn = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '测试视频标题 #1 · 城市漫游实录',
    )[0]!;
    harness.interactions.dispatchClick(
      card1Btn,
      makePointer({ device: 'mouse', phase: 'up', secondary: true }),
    );
    expect(intents).toEqual([]);

    // Hide categories -> zero Tab nodes remain
    store.sync(
      makeHomeProjection({
        showCategories: false,
        activeCategory: 'rcmd',
        loading: false,
        empty: true,
        cards: [],
        emptyMessage: '推荐列表为空，下拉或点击刷新',
      }),
    );
    flushAll();
    expect(harness.findA11yNodes((s) => s.role === A11yRole.Tab)).toHaveLength(0);
    expect(harness.getAllTexts()).toContain('推荐列表为空，下拉或点击刷新');

    // EmptyState refresh button emits refresh
    const refreshBtn = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '刷新',
    )[0]!;
    intents.length = 0;
    harness.interactions.dispatchClick(refreshBtn);
    expect(intents).toEqual([{ kind: 'feedAction', op: 'refresh' }]);

    // Mobile 390dp viewport enlarges Home category strip to 44dp touch target
    width(390);
    height(844);
    frame(makeFeedFrame(390, 844, false));
    store.sync(
      makeHomeProjection({ showCategories: true, activeCategory: 'rcmd', cards: [makeCard(0)] }),
    );
    flushAll();
    const mobileTab = harness.findA11yNodes(
      (s) => s.role === A11yRole.Tab && s.label === '推荐',
    )[0]!;
    expect(dimLength(harness.mock.getNodeStyle(mobileTab)?.size?.height)).toBe(
      HOME_STRIP_TOUCH_HEIGHT,
    );

    // reducedMotion snaps indicator & content fade without spring target transitions
    reduced(true);
    harness.elasticEvents.length = 0;
    harness.springEvents.length = 0;
    store.sync(
      makeHomeProjection({ showCategories: true, activeCategory: 'popular', cards: [makeCard(0)] }),
    );
    flushAll();
    expect(harness.elasticEvents.every((e) => e.kind === 'snap')).toBeTrue();
    expect(harness.springEvents.every((e) => e.kind === 'snap')).toBeTrue();
  });

  test('virtualizes 60 cards, binds mediaKey cover anchors, paginates onEndReached, and handles repeat-tap scroll-to-top without refresh', () => {
    const harness = setupHarness(1138, 711);
    activeHarness = harness;

    const intents: UiIntent[] = [];
    setTestUiIntentSink((intent) => intents.push(intent));

    const cards = Array.from({ length: 60 }, (_, i) => makeCard(i));
    const store = createHomeStore(
      makeHomeProjection({
        showCategories: false,
        cards,
        loading: false,
        hasMore: true,
        scrollResetToken: 0,
      }),
    );

    const width = signal(1138);
    const height = signal(711);
    const frame = signal(makeFeedFrame(1138, 711, false));
    const dark = signal(false);
    const reduced = signal(false);

    let gridCtrl: VirtualGridController | null = null;
    activeApp = mountLimApp(
      (scope) =>
        FeedGridView(scope, {
          width,
          height,
          viewportHeight: height,
          frame,
          dark,
          reduced,
          store,
          interactions: harness.interactions,
          onGridController: (ctrl) => {
            gridCtrl = ctrl;
          },
        }),
      { viewport: 1, root: harness.root },
    );
    flushAll();

    expect(gridCtrl).not.toBeNull();
    const scrollId = gridCtrl!.nativeController()!.id!;
    const initialWin = gridCtrl!.window();
    // 60 items / 4 cols = 15 rows; viewport 711 only mounts a small window (< 32 items)
    expect(initialWin.endIndex).toBeLessThan(36);
    expect(harness.activeMediaBindings.size).toBe(initialWin.endIndex - initialWin.startIndex);

    // Every mounted card exposes its opaque mediaKey and title for cover-in / cover-out transitions
    const boundKeys = Array.from(harness.activeMediaBindings.values()).map((b) => b.mediaKey);
    expect(boundKeys).toContain('BV1TEST00000');
    expect(boundKeys).not.toContain('BV1TEST00059');
    expect(
      Array.from(harness.activeMediaBindings.values()).every(
        (b) =>
          b.role === 'cover' && typeof b.mediaKey === 'string' && b.mediaKey.startsWith('BV1TEST'),
      ),
    ).toBeTrue();

    // Scroll deep into the list via host scroll offset notification -> virtual window shifts & fires loadMore near bottom
    intents.length = 0;
    const nearBottomY = Math.max(0, initialWin.totalHeight - 711 - 100);
    notifyScrollOffsets([[scrollId, nearBottomY]]);
    flushAll();

    const bottomWin = gridCtrl!.window();
    expect(bottomWin.startIndex).toBeGreaterThan(0);
    expect(bottomWin.endIndex).toBe(60);
    const bottomMediaKeys = Array.from(harness.activeMediaBindings.values()).map((b) => b.mediaKey);
    expect(bottomMediaKeys).toContain('BV1TEST00059');
    expect(bottomMediaKeys).not.toContain('BV1TEST00000');
    expect(intents).toEqual([{ kind: 'feedAction', op: 'loadMore' }]);

    // Repeat Home tap while scrolled -> scrollResetToken 0 -> 1 animates scroll back to 0 without refreshing!
    intents.length = 0;
    harness.scrollCalls.length = 0;
    store.sync(
      makeHomeProjection({
        showCategories: false,
        cards,
        loading: false,
        hasMore: true,
        scrollResetToken: 1,
      }),
    );
    flushAll();
    expect(harness.scrollCalls).toEqual([{ id: scrollId, op: 'animateTo', target: [0, 0] }]);
    expect(gridCtrl!.offsetY()).toBe(0);
    expect(intents).toEqual([]);

    // Repeat Home tap when ALREADY at top -> scrollResetToken 1 -> 2 preserves content, NO scroll, NO refresh
    harness.scrollCalls.length = 0;
    store.sync(
      makeHomeProjection({
        showCategories: false,
        cards,
        loading: false,
        hasMore: true,
        scrollResetToken: 2,
      }),
    );
    flushAll();
    expect(harness.scrollCalls).toEqual([]);
    expect(intents).toEqual([]);
    expect(store.cards()).toHaveLength(60);

    // Repeat Home tap under reducedMotion -> instant scrollTo([0, 0]) instead of animateTo
    reduced(true);
    notifyScrollOffsets([[scrollId, 900]]);
    flushAll();
    harness.scrollCalls.length = 0;
    store.sync(
      makeHomeProjection({
        showCategories: false,
        cards,
        loading: false,
        hasMore: true,
        scrollResetToken: 3,
      }),
    );
    flushAll();
    expect(harness.scrollCalls).toEqual([{ id: scrollId, op: 'scrollTo', target: [0, 0] }]);
    expect(intents).toEqual([]);
  });

  test('renders zero-reflow 40x40 floating pull-to-refresh indicator via Slot<Matrix> + Slot<Scalar> and cleans up after retract', () => {
    const harness = setupHarness(390, 844);
    activeHarness = harness;

    const intents: UiIntent[] = [];
    setTestUiIntentSink((intent) => intents.push(intent));

    let now = 500;
    const width = signal(390);
    const height = signal(844);
    const frame = signal(makeFeedFrame(390, 844, false));
    const dark = signal(false);
    const reduced = signal(false);
    const store = createHomeStore(
      makeHomeProjection({
        showCategories: false,
        cards: [makeCard(0), makeCard(1)],
        loading: false,
      }),
    );

    let pullCtrl: PullToRefreshController | null = null;
    activeApp = mountLimApp(
      (scope) =>
        FeedGridView(scope, {
          width,
          height,
          viewportHeight: height,
          frame,
          dark,
          reduced,
          store,
          interactions: harness.interactions,
          enablePullToRefresh: true,
          nowMs: () => now,
          onPullController: (ctrl) => {
            pullCtrl = ctrl;
          },
        }),
      { viewport: 1, root: harness.root },
    );
    flushAll();

    const findIndicatorNode = (): NodeHandle | undefined =>
      harness.walkSubtree(harness.root).find((node) => {
        const st = harness.mock.getNodeStyle(node);
        const vis = harness.mock.getNodeVisual(node);
        return (
          dimLength(st?.size?.width) === PULL_INDICATOR_SIZE &&
          dimLength(st?.size?.height) === PULL_INDICATOR_SIZE &&
          vis?.transform !== undefined &&
          vis?.layer?.opacity !== undefined
        );
      });

    // Initially hidden (not mounted)
    expect(findIndicatorNode()).toBeUndefined();

    // Pointer down at top + move 12dp -> still hidden
    harness.interactions.dispatchPointer(
      makePointer({ phase: 'down', viewportPos: [195, 120] }),
      0.016,
      true,
    );
    harness.interactions.dispatchPointer(
      makePointer({ phase: 'move', viewportPos: [195, 132] }),
      0.016,
      true,
    );
    flushAll();
    expect(findIndicatorNode()).toBeUndefined();

    // Move to 70dp -> 40x40 indicator mounts with Slot<Matrix> + Slot<Scalar>
    harness.interactions.dispatchPointer(
      makePointer({ phase: 'move', viewportPos: [195, 190] }),
      0.016,
      true,
    );
    flushAll();
    const indicatorNode = findIndicatorNode();
    expect(indicatorNode).toBeDefined();
    const styleCountBeforeDrag = harness.mock.setStyleCalls.get(indicatorNode!)?.length ?? 0;

    // Continue dragging to 125dp (armed!) -> updates Spinner u_color slot with ZERO setStyle reflows
    const readSpinnerColor = (): readonly number[] | undefined => {
      const slot = harness.shaderColorSlots[harness.shaderColorSlots.length - 1];
      if (slot === undefined) return undefined;
      return harness.mock.core.engine.getSlot(slot) as readonly number[];
    };
    expect(readSpinnerColor()).toEqual(color4f(LIGHT_PALETTE.muted));

    harness.slotUpdates.length = 0;
    harness.interactions.dispatchPointer(
      makePointer({ phase: 'move', viewportPos: [195, 245] }),
      0.016,
      true,
    );
    flushAll();
    expect(pullCtrl!.armed()).toBeTrue();
    expect(readSpinnerColor()).toEqual(color4f(LIGHT_PALETTE.accent));
    expect(harness.mock.setStyleCalls.get(indicatorNode!)?.length ?? 0).toBe(styleCountBeforeDrag);
    expect(harness.slotUpdates.length).toBeGreaterThanOrEqual(2);

    // Dark theme switches armed pull indicator Spinner color to DARK_PALETTE.accent
    dark(true);
    flushAll();
    expect(readSpinnerColor()).toEqual(color4f(DARK_PALETTE.accent));
    dark(false);
    flushAll();

    // Release -> triggers refresh intent and starts 120ms retract
    now = 1000;
    harness.interactions.dispatchPointer(
      makePointer({ phase: 'up', viewportPos: [195, 245] }),
      0.016,
      false,
    );
    flushAll();
    expect(intents).toEqual([{ kind: 'feedAction', op: 'refresh' }]);
    expect(pullCtrl!.retracting()).toBeTrue();
    expect(findIndicatorNode()).toBe(indicatorNode);

    // Mid-retract at 60ms -> still zero setStyle reflows
    expect(pullCtrl!.step(1060)).toBeTrue();
    flushAll();
    expect(harness.mock.setStyleCalls.get(indicatorNode!)?.length ?? 0).toBe(styleCountBeforeDrag);

    // Complete retract at 120ms -> indicator unmounts cleanly
    expect(pullCtrl!.step(1120)).toBeFalse();
    flushAll();
    expect(findIndicatorNode()).toBeUndefined();

    // When list is scrolled off top OR still scrolling/inertial at top, passive pointer drag
    // must NOT mount indicator or trigger refresh
    intents.length = 0;
    pullCtrl!.setScrollState(180, false);
    harness.interactions.dispatchPointer(
      makePointer({ phase: 'down', viewportPos: [195, 120] }),
      0.016,
      true,
    );
    harness.interactions.dispatchPointer(
      makePointer({ phase: 'move', viewportPos: [195, 280] }),
      0.016,
      true,
    );
    harness.interactions.dispatchPointer(
      makePointer({ phase: 'up', viewportPos: [195, 280] }),
      0.016,
      false,
    );
    flushAll();
    expect(findIndicatorNode()).toBeUndefined();
    expect(intents).toEqual([]);

    pullCtrl!.setScrollState(0, true);
    harness.interactions.dispatchPointer(
      makePointer({ phase: 'down', viewportPos: [195, 120] }),
      0.016,
      true,
    );
    harness.interactions.dispatchPointer(
      makePointer({ phase: 'move', viewportPos: [195, 280] }),
      0.016,
      true,
    );
    harness.interactions.dispatchPointer(
      makePointer({ phase: 'up', viewportPos: [195, 280] }),
      0.016,
      false,
    );
    flushAll();
    expect(findIndicatorNode()).toBeUndefined();
    expect(intents).toEqual([]);
  });
});

// ---------------------------------------------------------------------------
// 4. Ranking Page: 14 boards, playChart CTA/skeleton, weekly picker + SelfRRect, rank 01..03
// ---------------------------------------------------------------------------

describe('Ranking FeedGridView & mountRankingPage', () => {
  test('renders 14 boards, responsive playChart CTA/skeleton, weekly picker with SelfRRect, and rank 01..03 emphasis + editorial notes', () => {
    const harness = setupHarness(1280, 800);
    activeHarness = harness;

    const intents: UiIntent[] = [];
    setTestUiIntentSink((intent) => intents.push(intent));

    const width = signal(1280);
    const height = signal(800);
    const frame = signal(makeFeedFrame(1280, 800, true));
    const dark = signal(false);
    const reduced = signal(false);

    const rankedCards: readonly FeedCardProjection[] = [
      makeCard(0, { rank: 1, editorialNote: '编辑推荐：超燃现场编排与丝滑镜头衔接' }),
      makeCard(1, { rank: 2, editorialNote: '年度科普神作，信息密度极高' }),
      makeCard(2, { rank: 3, editorialNote: '节奏明快，适合周末放松观看' }),
      makeCard(3, { rank: 4, editorialNote: '第四名编辑短评测试' }),
    ];

    const queueVisibleSig = signal(true);
    const overlay = createTsOverlayStore((intent) => intents.push(intent));
    const store = createRankingStore(
      {
        emitIntent: (intent) => intents.push(intent),
        overlay,
        queueVisible: queueVisibleSig,
      },
      makeRankingProjection({
        activeBoard: 'popular',
        cards: rankedCards,
      }),
    );

    activeApp = mountLimApp(
      (scope) =>
        FeedGridView(scope, {
          width,
          height,
          viewportHeight: height,
          frame,
          dark,
          reduced,
          store,
          interactions: harness.interactions,
          enablePullToRefresh: false,
        }),
      { viewport: 1, root: harness.root },
    );
    flushAll();

    // All 14 ranking boards present
    const boardTabs = harness.findA11yNodes((s) => s.role === A11yRole.Tab);
    expect(boardTabs).toHaveLength(DEFAULT_RANKING_BOARDS.length);
    expect(boardTabs).toHaveLength(14);
    expect(dimLength(harness.mock.getNodeStyle(boardTabs[0]!)?.size?.height)).toBe(
      RANKING_BAR_DESKTOP_HEIGHT,
    );

    // Non-weekly single-line summary rendered
    expect(harness.getAllTexts()).toContain('全站热门 · 共 4 个视频');

    // Play chart CTA clickable -> emits playChart
    const playBtn = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '播放榜单',
    )[0]!;
    harness.interactions.dispatchClick(playBtn);
    expect(intents).toEqual([{ kind: 'feedAction', op: 'playChart' }]);

    // Rank 01..03 emphasized (weight 650, ink color) vs Rank 04 (weight 500, muted color) + editorialNote
    const findTextSpec = (text: string): ParagraphSpec | undefined => {
      for (const [node, spec] of harness.textSpecsByNode.entries()) {
        if (harness.mock.core.engine.containsNode(node) && spec.text === text) {
          return spec;
        }
      }
      return undefined;
    };
    expect(findTextSpec('01')?.weight).toBe(650);
    expect(findTextSpec('01')?.color).toEqual(color4f(LIGHT_PALETTE.ink));
    expect(findTextSpec('03')?.weight).toBe(650);
    expect(findTextSpec('04')?.weight).toBe(500);
    expect(findTextSpec('04')?.color).toEqual(color4f(LIGHT_PALETTE.muted));
    expect(findTextSpec('编辑推荐：超燃现场编排与丝滑镜头衔接')).toBeDefined();

    // Switch to dark theme -> rank colors update to DARK_PALETTE
    dark(true);
    flushAll();
    expect(findTextSpec('01')?.color).toEqual(color4f(DARK_PALETTE.ink));
    expect(findTextSpec('04')?.color).toEqual(color4f(DARK_PALETTE.muted));

    // Clicking '每周必看' board tab emits selectBoard('weekly')
    intents.length = 0;
    const weeklyTab = harness.findA11yNodes(
      (s) => s.role === A11yRole.Tab && s.label === '每周必看',
    )[0]!;
    harness.interactions.dispatchClick(weeklyTab);
    expect(intents).toEqual([{ kind: 'feedAction', op: 'selectBoard', board: 'weekly' }]);

    // Weekly loading skeleton state + playChart loading skeleton (canPlayChart=false)
    store.sync(
      makeRankingProjection({
        activeBoard: 'weekly',
        isWeekly: true,
        weeklyLoading: true,
        weeklyIssues: [],
        loading: true,
        cards: [],
      }),
    );
    flushAll();
    // Play CTA is skeleton placeholder (not clickable button), weekly picker is skeleton (no trigger button)
    expect(
      harness.findA11yNodes((s) => s.role === A11yRole.Button && s.label === '播放榜单'),
    ).toHaveLength(0);
    expect(
      harness.findA11yNodes(
        (s) => s.role === A11yRole.Button && (s.label?.includes('第 371 期') ?? false),
      ),
    ).toHaveLength(0);

    // Weekly loaded state -> picker pill uses SelfRRect capsule shape + opens pure-TS overlay menu
    store.sync(
      makeRankingProjection({
        activeBoard: 'weekly',
        isWeekly: true,
        weeklyLoading: false,
        weeklyIssues: makeWeeklyIssues(371),
        loading: false,
        cards: rankedCards,
      }),
    );
    flushAll();

    const pickerBtn = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '第 371 期',
    )[0]!;
    // Auto-width capsule pill directly uses NodeShape::SelfRRect (zero observeNodeLayout round-trip)
    const pickerVisual = harness.mock.getNodeVisual(pickerBtn);
    expect(pickerVisual?.shape).toEqual({
      kind: 'SelfRRect',
      radius: 9999,
    });
    expect(pickerVisual?.underlay).toContainEqual(
      expect.objectContaining({
        op: 'shape',
        geometry: {
          kind: 'SelfRRect',
          radius: 9999,
          inset: 0.5,
        },
      }),
    );
    expect(harness.getAllTexts()).toContain('05.01 - 05.07 · 共 4 个视频');
    // Verify mediaInstanceKey disambiguates feed cards (`feed:<index>:<mediaKey>`)
    const boundInstanceKeys = Array.from(harness.activeMediaBindings.values()).map(
      (rec) => rec.mediaInstanceKey,
    );
    expect(boundInstanceKeys).toContain('feed:0:BV1TEST00000');

    // Mock layout rect for measureAnchorBox click anchor resolution -> opens TsOverlayStore select menu
    harness.setMockLayout(pickerBtn, { x: 48, y: 92, width: 228, height: 40 });
    intents.length = 0;
    harness.interactions.dispatchClick(pickerBtn);
    const weeklyMenu = overlay.active();
    expect(weeklyMenu?.kind).toBe('menu');
    if (weeklyMenu?.kind === 'menu') {
      expect(weeklyMenu.menuKind).toBe('select');
      expect(weeklyMenu.anchor).toEqual({ x: 48, y: 92, width: 228, height: 40 });
      expect(weeklyMenu.initialFocusIndex).toBe(0);
      expect(weeklyMenu.items.map((item) => item.label)).toEqual([
        '第 371 期 · 05.01 - 05.07',
        '第 370 期 · 04.24 - 04.30',
      ]);
      expect(weeklyMenu.items[0]?.selected).toBeTrue();
      expect(weeklyMenu.items[1]?.selected).toBeFalse();
    }

    // Selecting issue 370 from TS overlay menu emits typed selectWeeklyIssue intent
    intents.length = 0;
    expect(overlay.selectMenu(1)).toBeTrue();
    expect(intents).toEqual([
      {
        kind: 'feedAction',
        op: 'selectWeeklyIssue',
        weeklyNumber: 370,
        weeklyName: '每周必看第 370 期 04.24-04.30',
      },
    ]);

    // Weekly fallback when weeklyIssues=[] and !weeklyLoading renders single-line summaryText,
    // and queueVisible=false hides the play CTA & skeleton completely
    queueVisibleSig(false);
    store.sync(
      makeRankingProjection({
        activeBoard: 'weekly',
        isWeekly: true,
        weeklyLoading: false,
        weeklyIssues: [],
        chartLabel: '每周必看',
        loading: false,
        cards: rankedCards,
      }),
    );
    flushAll();
    expect(harness.getAllTexts()).toContain('每周必看 · 共 4 个视频');
    expect(
      harness.findA11yNodes((s) => s.role === A11yRole.Button && s.label === '播放榜单'),
    ).toHaveLength(0);

    // Restore queueVisible for mobile stacking check
    queueVisibleSig(true);
    store.sync(
      makeRankingProjection({
        activeBoard: 'weekly',
        isWeekly: true,
        weeklyLoading: false,
        weeklyIssues: makeWeeklyIssues(371),
        loading: false,
        cards: rankedCards,
      }),
    );
    flushAll();

    // Mobile <= 640dp stacks playChart full-width with 44dp touch height
    width(390);
    height(844);
    frame(makeFeedFrame(390, 844, true));
    flushAll();
    const mobilePlayBtn = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '播放榜单',
    )[0]!;
    expect(dimLength(harness.mock.getNodeStyle(mobilePlayBtn)?.size?.height)).toBe(
      RANKING_BAR_TOUCH_HEIGHT,
    );
    const mobileBoardTab = harness.findA11yNodes((s) => s.role === A11yRole.Tab)[0]!;
    expect(dimLength(harness.mock.getNodeStyle(mobileBoardTab)?.size?.height)).toBe(
      RANKING_BAR_TOUCH_HEIGHT,
    );

    // Ranking skeleton reserves 16:9 cover + 3 caption lines + 2 editorial note lines (6 blocks per card, 8 cards on 2 cols = 48 blocks)
    queueVisibleSig(false);
    store.sync(
      makeRankingProjection({
        activeBoard: 'popular',
        isWeekly: false,
        loading: true,
        cards: [],
      }),
    );
    flushAll();
    const countSkeletonLeaves = (): number =>
      harness.walkSubtree(harness.root).filter((n) => {
        const vis = harness.mock.getNodeVisual(n);
        return (
          vis?.hit === 'IgnoreSubtree' &&
          vis.content?.length === 1 &&
          vis.content[0]?.op === 'shape' &&
          harness.mock.core.engine.children(n).length === 0
        );
      }).length;
    expect(countSkeletonLeaves()).toBe(computeFeedPlaceholderCount(2, 8) * 6);
  });

  test('adapts columns and VirtualGrid padding across 390 / 1138 / 1280 viewports', () => {
    const harness = setupHarness(390, 844);
    activeHarness = harness;

    const width = signal(390);
    const height = signal(844);
    const frame = signal(makeFeedFrame(390, 844, false));
    const dark = signal(false);
    const reduced = signal(false);
    const store = createHomeStore(
      makeHomeProjection({
        showCategories: false,
        cards: Array.from({ length: 12 }, (_, i) => makeCard(i)),
        loading: false,
      }),
    );

    let gridCtrl: VirtualGridController | null = null;
    activeApp = mountLimApp(
      (scope) =>
        FeedGridView(scope, {
          width,
          height,
          viewportHeight: height,
          frame,
          dark,
          reduced,
          store,
          interactions: harness.interactions,
          onGridController: (ctrl) => {
            gridCtrl = ctrl;
          },
        }),
      { viewport: 1, root: harness.root },
    );
    flushAll();

    // 390dp -> 2 columns -> 12 items = 6 rows
    expect(gridCtrl!.window().totalRows).toBe(6);

    // 1138dp -> 4 columns -> 12 items = 3 rows
    width(1138);
    height(711);
    frame(makeFeedFrame(1138, 711, false));
    flushAll();
    expect(gridCtrl!.window().totalRows).toBe(3);

    // 1280dp -> 5 columns -> 12 items = 3 rows (ceil(12/5) = 3)
    width(1280);
    height(800);
    frame(makeFeedFrame(1280, 800, false));
    flushAll();
    expect(gridCtrl!.window().totalRows).toBe(3);

    // Verify VirtualGrid ScrollView content padding matches frame.x / rightPad / frame.y / frame.bottom + 20
    const curFrame = frame();
    const expectedRightPad = Math.max(0, 1280 - curFrame.x - curFrame.width);
    const hasExpectedPadding = harness.walkSubtree(harness.root).some((n) => {
      const pad = harness.mock.getNodeStyle(n)?.padding;
      if (!pad) return false;
      const lpVal = (x: unknown): number | undefined =>
        x !== null && typeof x === 'object' && 'value' in x
          ? (x as { value?: number }).value
          : undefined;
      return (
        lpVal(pad.left) === curFrame.x &&
        lpVal(pad.right) === expectedRightPad &&
        lpVal(pad.top) === curFrame.y &&
        lpVal(pad.bottom) === curFrame.bottom + 20
      );
    });
    expect(hasExpectedPadding).toBeTrue();
  });

  test('mountHomePage & mountRankingPage sync via batch() and leave ZERO leaks after Scope unmount', () => {
    const makeAddress = (
      route: 'home' | 'ranking',
      w: number,
      h: number,
      overrides: {
        homeData?: HomeProjection | null;
        rankingData?: RankingProjection | null;
      } = {},
    ): FeedPageAddress => ({
      w,
      h,
      viewportHeight: h,
      dpr: 2,
      top: 0,
      bottom: w <= 750 ? 96 : 0,
      mini: 0,
      route,
      params: {},
      settings: { themeMode: 'light' },
      systemDark: false,
      fullscreen: false,
      reduced: false,
      loading: false,
      failed: false,
      generation: '1',
      snapshot: {
        frame: makeFeedFrame(w, h, route === 'ranking'),
        ...(overrides.homeData !== undefined ? { homeData: overrides.homeData } : {}),
        ...(overrides.rankingData !== undefined ? { rankingData: overrides.rankingData } : {}),
        empty: false,
        hasGrid: true,
        next: false,
        pending: false,
        authenticated: true,
        userId: '10086',
      },
    });

    // 1) Home mount + sync + unmount zero-leak check
    const homeHarness = setupHarness(390, 844);
    activeHarness = homeHarness;
    const homeAddr = signal<FeedPageAddress>(
      makeAddress('home', 390, 844, {
        homeData: makeHomeProjection({
          showCategories: true,
          activeCategory: 'rcmd',
          cards: [makeCard(0), makeCard(1), makeCard(2), makeCard(3)],
        }),
      }),
    );
    const dark = signal(false);
    const reduced = signal(false);
    const homeStore = createHomeStore({ emitIntent: emitUiIntent });
    let homeSync: ((addr: FeedPageAddress) => void) | null = null;

    activeApp = mountLimApp(
      (scope) => {
        const mounted = mountHomePage(scope, {
          address: homeAddr,
          dark,
          reduced,
          interactions: homeHarness.interactions,
          stores: { home: homeStore },
        });
        homeSync = mounted.sync;
        return mounted.node;
      },
      { viewport: 1, root: homeHarness.root },
    );
    flushAll();
    expect(homeHarness.activeMediaBindings.size).toBe(4);
    expect(readFeedFrame(homeAddr(), false).width).toBe(358);

    // Sync updated Home projection
    const nextHomeAddr = makeAddress('home', 1280, 800, {
      homeData: makeHomeProjection({
        showCategories: true,
        activeCategory: 'music',
        cards: [makeCard(0), makeCard(1)],
        hasMore: false,
      }),
    });
    homeAddr(nextHomeAddr);
    homeSync!(nextHomeAddr);
    flushAll();
    expect(homeHarness.activeMediaBindings.size).toBe(2);

    // Unmount Home -> zero leaks across nodes, slots, pictures, controllers, media, text, layouts, a11y
    activeApp.unmount();
    activeApp = null;
    flushAll();
    assertZeroLeaks(homeHarness);
    homeHarness.cleanup();
    activeHarness = null;

    // 2) Ranking mount + sync + unmount zero-leak check
    const rankingHarness = setupHarness(1138, 711);
    activeHarness = rankingHarness;
    const rankingAddr = signal<FeedPageAddress>(
      makeAddress('ranking', 1138, 711, {
        rankingData: makeRankingProjection({
          activeBoard: 'weekly',
          isWeekly: true,
          weeklyIssues: makeWeeklyIssues(371),
          cards: [
            makeCard(0, { rank: 1, editorialNote: '短评 1' }),
            makeCard(1, { rank: 2, editorialNote: '短评 2' }),
            makeCard(2, { rank: 3, editorialNote: '短评 3' }),
          ],
        }),
      }),
    );
    const rankingStore = createRankingStore({
      emitIntent: emitUiIntent,
      queueVisible: () => true,
    });
    let rankingSync: ((addr: FeedPageAddress) => void) | null = null;

    activeApp = mountLimApp(
      (scope) => {
        const mounted = mountRankingPage(scope, {
          address: rankingAddr,
          dark,
          reduced,
          interactions: rankingHarness.interactions,
          stores: { ranking: rankingStore },
        });
        rankingSync = mounted.sync;
        return mounted.node;
      },
      { viewport: 1, root: rankingHarness.root },
    );
    flushAll();
    expect(rankingHarness.activeMediaBindings.size).toBe(3);

    // Sync switched board to popular
    const nextRankingAddr = makeAddress('ranking', 1138, 711, {
      rankingData: makeRankingProjection({
        activeBoard: 'popular',
        isWeekly: false,
        weeklyIssues: [],
        cards: [makeCard(0, { rank: 1 }), makeCard(1, { rank: 2 })],
      }),
    });
    rankingAddr(nextRankingAddr);
    rankingSync!(nextRankingAddr);
    flushAll();
    expect(rankingHarness.activeMediaBindings.size).toBe(2);

    // Unmount Ranking -> zero leaks
    activeApp.unmount();
    activeApp = null;
    flushAll();
    assertZeroLeaks(rankingHarness);
  });
});

// ---------------------------------------------------------------------------
// 5. Wave 3.1-A: Right-click isolation, primary scroll & LoadFailure RetryState
// ---------------------------------------------------------------------------

const CAP_CLICK_BIT = 1 << 0;
const CAP_CONTEXT_MENU_BIT = 1 << 7;

describe('Wave 3.1-A: VideoCard context menu isolation, primary scroll, and Feed RetryState', () => {
  test('isolates VideoCard right-click to onContextMenu, keeps primary clicks/buttons free of CAP_CONTEXT_MENU, and registers primary scroll only on VirtualGrid', () => {
    const harness = setupHarness(1138, 711);
    activeHarness = harness;

    const intents: UiIntent[] = [];
    setTestUiIntentSink((intent) => intents.push(intent));

    const overlay = createTsOverlayStore((intent) => intents.push(intent));
    const store = createHomeStore(
      { emitIntent: (intent) => intents.push(intent), overlay, queueVisible: () => true },
      makeHomeProjection({
        showCategories: true,
        activeCategory: 'rcmd',
        loading: false,
        hasMore: false,
        cards: [makeCard(0, { canOpenMenu: true }), makeCard(1, { canOpenMenu: false })],
      }),
    );

    let gridCtrl: VirtualGridController | null = null;
    activeApp = mountLimApp(
      (scope) =>
        FeedGridView(scope, {
          width: () => 1138,
          height: () => 711,
          viewportHeight: () => 711,
          frame: () => makeFeedFrame(1138, 711, false),
          dark: () => false,
          reduced: () => false,
          store,
          interactions: harness.interactions,
          onGridController: (ctrl) => {
            gridCtrl = ctrl;
          },
        }),
      { viewport: 1, root: harness.root },
    );
    flushAll();

    // Main VirtualGrid registers as primary scroll; horizontal FeedPillStrip does NOT hijack it.
    const primaryId = gridCtrl!.nativeController()!.id!;
    expect(getPrimaryScrollId()).toBe(primaryId);
    expect(harness.activeScrolls.size).toBe(2); // VirtualGrid + horizontal category strip

    // Toggling categories off and on keeps primary scroll bound to the main VirtualGrid.
    store.sync(
      makeHomeProjection({
        showCategories: false,
        activeCategory: 'rcmd',
        loading: false,
        hasMore: false,
        cards: [makeCard(0, { canOpenMenu: true }), makeCard(1, { canOpenMenu: false })],
      }),
    );
    flushAll();
    expect(getPrimaryScrollId()).toBe(primaryId);

    store.sync(
      makeHomeProjection({
        showCategories: true,
        activeCategory: 'rcmd',
        loading: false,
        hasMore: false,
        cards: [makeCard(0, { canOpenMenu: true }), makeCard(1, { canOpenMenu: false })],
      }),
    );
    flushAll();
    expect(getPrimaryScrollId()).toBe(primaryId);

    const card0Btn = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '测试视频标题 #0 · 城市漫游实录',
    )[0]!;
    const card1Btn = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '测试视频标题 #1 · 城市漫游实录',
    )[0]!;
    const author0Btn = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '创作者0',
    )[0]!;

    // Card 0 allows context menu -> registers both CAP_CLICK and CAP_CONTEXT_MENU.
    const card0Caps = harness.activeCapabilities.get(card0Btn) ?? 0;
    expect((card0Caps & CAP_CLICK_BIT) !== 0).toBeTrue();
    expect((card0Caps & CAP_CONTEXT_MENU_BIT) !== 0).toBeTrue();

    // Card 1 disallows context menu -> registers CAP_CLICK only, NO CAP_CONTEXT_MENU.
    const card1Caps = harness.activeCapabilities.get(card1Btn) ?? 0;
    expect((card1Caps & CAP_CLICK_BIT) !== 0).toBeTrue();
    expect((card1Caps & CAP_CONTEXT_MENU_BIT) !== 0).toBeFalse();

    // Author link button & hover-more button NEVER register CAP_CONTEXT_MENU.
    const authorCaps = harness.activeCapabilities.get(author0Btn) ?? 0;
    expect((authorCaps & CAP_CONTEXT_MENU_BIT) !== 0).toBeFalse();

    harness.interactions.dispatchHover(card0Btn);
    flushAll();
    const moreBtn = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '更多操作',
    )[0]!;
    const moreCaps = harness.activeCapabilities.get(moreBtn) ?? 0;
    expect((moreCaps & CAP_CONTEXT_MENU_BIT) !== 0).toBeFalse();
    harness.interactions.dispatchHover([]);
    flushAll();

    // Primary click on Card 0 fires openVideo ONLY (never openTileMenu).
    intents.length = 0;
    expect(
      harness.interactions.dispatchClick(
        card0Btn,
        makePointer({ device: 'mouse', phase: 'up', secondary: false }),
      ),
    ).toBeTrue();
    expect(intents).toEqual([{ kind: 'feedAction', op: 'openVideo', index: 0 }]);

    // Secondary click on Card 0 routes via onContextMenu -> TS overlay menu ONLY (never openVideo).
    intents.length = 0;
    expect(
      harness.interactions.dispatchClick(
        card0Btn,
        makePointer({ device: 'mouse', phase: 'up', secondary: true, viewportPos: [200, 180] }),
      ),
    ).toBeTrue();
    expect(overlay.activeKind()).toBe('menu');
    expect(intents.filter((i) => i.kind === 'feedAction')).toEqual([
      { kind: 'feedAction', op: 'queryCardFacts', videoId: 'BV1TEST00000' },
    ]);
    overlay.dismiss(true);

    // Secondary click on Card 1 (no onContextMenu) returns false and fires NOTHING.
    intents.length = 0;
    expect(
      harness.interactions.dispatchClick(
        card1Btn,
        makePointer({ device: 'mouse', phase: 'up', secondary: true }),
      ),
    ).toBeFalse();
    expect(intents).toEqual([]);

    // Secondary click on author link alone returns false (never fires openAuthor);
    // along visual path [author0Btn, card0Btn], bubbles cleanly to card0's onContextMenu!
    intents.length = 0;
    expect(
      harness.interactions.dispatchClick(
        [author0Btn],
        makePointer({ device: 'mouse', phase: 'up', secondary: true }),
      ),
    ).toBeFalse();
    expect(intents).toEqual([]);

    expect(
      harness.interactions.dispatchClick(
        [author0Btn, card0Btn],
        makePointer({ device: 'mouse', phase: 'up', secondary: true, viewportPos: [150, 260] }),
      ),
    ).toBeTrue();
    expect(overlay.activeKind()).toBe('menu');
    expect(intents.filter((i) => i.kind === 'feedAction')).toEqual([
      { kind: 'feedAction', op: 'queryCardFacts', videoId: 'BV1TEST00000' },
    ]);
    overlay.dismiss(true);
    resetFeedCardMenuSession();

    activeApp.unmount();
    activeApp = null;
    flushAll();
    expect(getPrimaryScrollId()).toBeNull();
    assertZeroLeaks(harness);
  });

  test('Home & Ranking mount pages render RetryState for initial/refresh/append failures, suppress EmptyState & end footer, and emit typed retry intents', () => {
    const makeAddress = (
      route: 'home' | 'ranking',
      overrides: {
        homeData?: HomeProjection | null;
        rankingData?: RankingProjection | null;
        loadFailure?: LoadFailure | null;
      } = {},
    ): FeedPageAddress => ({
      w: 1138,
      h: 711,
      viewportHeight: 711,
      dpr: 2,
      top: 0,
      bottom: 0,
      mini: 0,
      route,
      params: {},
      settings: { themeMode: 'light' },
      systemDark: false,
      fullscreen: false,
      reduced: false,
      loading: false,
      failed: overrides.loadFailure !== null && overrides.loadFailure !== undefined,
      loadFailure: overrides.loadFailure ?? null,
      generation: '1',
      snapshot: {
        frame: makeFeedFrame(1138, 711, route === 'ranking'),
        ...(overrides.homeData !== undefined ? { homeData: overrides.homeData } : {}),
        ...(overrides.rankingData !== undefined ? { rankingData: overrides.rankingData } : {}),
        empty: false,
        hasGrid: true,
        next: false,
        pending: false,
        authenticated: true,
        userId: '10086',
      },
    });

    // --- 1) Home page initial / refresh / append failure lifecycle ---
    const homeHarness = setupHarness(1138, 711);
    activeHarness = homeHarness;
    const intents: UiIntent[] = [];
    setTestUiIntentSink((intent) => intents.push(intent));

    const homeAddr = signal<FeedPageAddress>(
      makeAddress('home', {
        homeData: makeHomeProjection({
          showCategories: true,
          cards: [],
          loading: false,
          empty: true,
          hasMore: false,
          emptyMessage: '当前暂无内容，下拉可刷新',
        }),
        loadFailure: { phase: 'initial', message: '首页推荐网络超时', retryable: true },
      }),
    );
    const dark = signal(false);
    const reduced = signal(false);
    const homeStore = createHomeStore({ emitIntent: emitUiIntent });
    let homeSync: ((addr: FeedPageAddress) => void) | null = null;

    activeApp = mountLimApp(
      (scope) => {
        const mounted = mountHomePage(scope, {
          address: homeAddr,
          dark,
          reduced,
          interactions: homeHarness.interactions,
          stores: { home: homeStore },
        });
        homeSync = mounted.sync;
        return mounted.node;
      },
      { viewport: 1, root: homeHarness.root },
    );
    flushAll();

    // Initial failure renders RetryState and SUPPRESSES EmptyState completely
    expect(homeHarness.getAllTexts()).toContain('加载失败');
    expect(homeHarness.getAllTexts()).toContain('首页推荐网络超时');
    expect(homeHarness.getAllTexts()).not.toContain('当前暂无内容，下拉可刷新');
    expect(
      homeHarness.findA11yNodes((s) => s.role === A11yRole.Button && s.label === '刷新'),
    ).toHaveLength(0);

    const homeInitialRetry = homeHarness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '重试',
    )[0]!;
    intents.length = 0;
    homeHarness.interactions.dispatchClick(homeInitialRetry);
    expect(intents).toEqual([{ kind: 'retry', phase: 'initial' }]);

    // Refresh failure renders RetryState refresh banner above existing cards
    const homeRefreshAddr = makeAddress('home', {
      homeData: makeHomeProjection({
        showCategories: true,
        cards: [makeCard(0), makeCard(1)],
        loading: false,
        hasMore: true,
      }),
      loadFailure: { phase: 'refresh', message: '刷新失败，请检查网络', retryable: true },
    });
    homeAddr(homeRefreshAddr);
    homeSync!(homeRefreshAddr);
    flushAll();

    expect(homeHarness.getAllTexts()).toContain('刷新失败');
    expect(homeHarness.getAllTexts()).toContain('刷新失败，请检查网络');
    expect(homeHarness.getAllTexts()).toContain('测试视频标题 #0 · 城市漫游实录');
    const homeRefreshRetry = homeHarness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '重试',
    )[0]!;
    intents.length = 0;
    homeHarness.interactions.dispatchClick(homeRefreshRetry);
    expect(intents).toEqual([{ kind: 'retry', phase: 'refresh' }]);

    // Append failure renders footer RetryState bar, suppresses "已浏览全部内容", and emits append retry
    const homeAppendAddr = makeAddress('home', {
      homeData: makeHomeProjection({
        showCategories: true,
        cards: [makeCard(0), makeCard(1)],
        loading: false,
        hasMore: false,
      }),
      loadFailure: { phase: 'append', message: '翻页请求失败', retryable: true },
    });
    homeAddr(homeAppendAddr);
    homeSync!(homeAppendAddr);
    flushAll();

    expect(homeHarness.getAllTexts()).toContain('加载更多失败');
    expect(homeHarness.getAllTexts()).toContain('翻页请求失败');
    expect(homeHarness.getAllTexts()).not.toContain(FEED_END_FOOTER_TEXT);
    const homeAppendRetry = homeHarness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '重试',
    )[0]!;
    intents.length = 0;
    homeHarness.interactions.dispatchClick(homeAppendRetry);
    expect(intents).toEqual([{ kind: 'retry', phase: 'append' }]);

    // Clearing loadFailure removes RetryState and restores FEED_END_FOOTER_TEXT
    const homeHealthyAddr = makeAddress('home', {
      homeData: makeHomeProjection({
        showCategories: true,
        cards: [makeCard(0), makeCard(1)],
        loading: false,
        hasMore: false,
      }),
      loadFailure: null,
    });
    homeAddr(homeHealthyAddr);
    homeSync!(homeHealthyAddr);
    flushAll();
    expect(homeHarness.getAllTexts()).not.toContain('加载更多失败');
    expect(homeHarness.getAllTexts()).toContain(FEED_END_FOOTER_TEXT);

    activeApp.unmount();
    activeApp = null;
    flushAll();
    assertZeroLeaks(homeHarness);
    homeHarness.cleanup();
    activeHarness = null;

    // --- 2) Ranking page initial / refresh / append failure lifecycle ---
    const rankHarness = setupHarness(1138, 711);
    activeHarness = rankHarness;
    intents.length = 0;
    setTestUiIntentSink((intent) => intents.push(intent));

    const rankAddr = signal<FeedPageAddress>(
      makeAddress('ranking', {
        rankingData: makeRankingProjection({
          cards: [],
          loading: false,
          empty: true,
          hasMore: false,
          emptyMessage: '该榜单暂无数据',
        }),
        loadFailure: { phase: 'initial', message: '排行榜加载失败', retryable: true },
      }),
    );
    const rankStore = createRankingStore({ emitIntent: emitUiIntent });
    let rankSync: ((addr: FeedPageAddress) => void) | null = null;

    activeApp = mountLimApp(
      (scope) => {
        const mounted = mountRankingPage(scope, {
          address: rankAddr,
          dark,
          reduced,
          interactions: rankHarness.interactions,
          stores: { ranking: rankStore },
        });
        rankSync = mounted.sync;
        return mounted.node;
      },
      { viewport: 1, root: rankHarness.root },
    );
    flushAll();

    expect(rankHarness.getAllTexts()).toContain('加载失败');
    expect(rankHarness.getAllTexts()).toContain('排行榜加载失败');
    expect(rankHarness.getAllTexts()).not.toContain('该榜单暂无数据');
    const rankInitialRetry = rankHarness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '重试',
    )[0]!;
    intents.length = 0;
    rankHarness.interactions.dispatchClick(rankInitialRetry);
    expect(intents).toEqual([{ kind: 'retry', phase: 'initial' }]);

    // Ranking refresh failure
    const rankRefreshAddr = makeAddress('ranking', {
      rankingData: makeRankingProjection({
        cards: [makeCard(0, { rank: 1 }), makeCard(1, { rank: 2 })],
        loading: false,
        hasMore: true,
      }),
      loadFailure: { phase: 'refresh', message: '榜单刷新失败', retryable: true },
    });
    rankAddr(rankRefreshAddr);
    rankSync!(rankRefreshAddr);
    flushAll();
    expect(rankHarness.getAllTexts()).toContain('刷新失败');
    expect(rankHarness.getAllTexts()).toContain('榜单刷新失败');
    const rankRefreshRetry = rankHarness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '重试',
    )[0]!;
    intents.length = 0;
    rankHarness.interactions.dispatchClick(rankRefreshRetry);
    expect(intents).toEqual([{ kind: 'retry', phase: 'refresh' }]);

    // Ranking append failure
    const rankAppendAddr = makeAddress('ranking', {
      rankingData: makeRankingProjection({
        cards: [makeCard(0, { rank: 1 }), makeCard(1, { rank: 2 })],
        loading: false,
        hasMore: false,
      }),
      loadFailure: { phase: 'append', message: '榜单追加失败', retryable: true },
    });
    rankAddr(rankAppendAddr);
    rankSync!(rankAppendAddr);
    flushAll();
    expect(rankHarness.getAllTexts()).toContain('加载更多失败');
    expect(rankHarness.getAllTexts()).toContain('榜单追加失败');
    expect(rankHarness.getAllTexts()).not.toContain(FEED_END_FOOTER_TEXT);
    const rankAppendRetry = rankHarness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '重试',
    )[0]!;
    intents.length = 0;
    rankHarness.interactions.dispatchClick(rankAppendRetry);
    expect(intents).toEqual([{ kind: 'retry', phase: 'append' }]);

    activeApp.unmount();
    activeApp = null;
    flushAll();
    assertZeroLeaks(rankHarness);
  });

  test('FeedStore loadMore refuses to auto-swallow append failure and retry() emits optional phase', () => {
    const intents: UiIntent[] = [];
    const store = createHomeStore(
      makeHomeProjection({ cards: [makeCard(0)], loading: false, hasMore: true }),
      (intent) => intents.push(intent),
      { phase: 'append', message: '追加失败', retryable: true },
    );

    expect(store.loadFailure()).toEqual({
      phase: 'append',
      message: '追加失败',
      retryable: true,
    });
    expect(store.showEndFooter()).toBeFalse();
    expect(store.footerText()).toBe('');

    // Auto loadMore is guarded while append failure is active.
    store.loadMore();
    expect(intents).toEqual([]);

    // Explicit retry emits `{ kind: 'retry' }` or `{ kind: 'retry', phase }`.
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

    // Clearing loadFailure re-enables loadMore.
    intents.length = 0;
    store.sync(makeHomeProjection({ cards: [makeCard(0)], loading: false, hasMore: true }), null);
    expect(store.loadFailure()).toBeNull();
    store.loadMore();
    expect(intents).toEqual([{ kind: 'feedAction', op: 'loadMore' }]);

    // reset() restores default empty home store state.
    store.reset();
    expect(store.cards()).toEqual([]);
    expect(store.activeCategory()).toBe('rcmd');
    expect(store.loading()).toBeTrue();
    expect(store.loadFailure()).toBeNull();
  });

  test('Feed formatting helpers, RankingStore TS derivations, and reset() align with slimmed m3 contract', () => {
    expect(formatFeedCardDuration(0)).toBe('');
    expect(formatFeedCardDuration(-500)).toBe('');
    expect(formatFeedCardDuration(272_000)).toBe('04:32');
    expect(formatFeedCardDuration(3_723_000)).toBe('1:02:03');

    expect(formatWeeklyIssueLabel({ number: 371, name: '2026第371期 05.01 - 05.07' })).toBe(
      '第 371 期 · 05.01 - 05.07',
    );
    expect(formatWeeklyIssueLabel({ number: 370, name: '深夜不插电合辑' })).toBe(
      '第 370 期 · 深夜不插电合辑',
    );
    expect(formatWeeklyIssueLabel({ number: 369, name: '' })).toBe('第 369 期');

    expect(formatRankingSummaryText('全站热门', 20)).toBe('全站热门 · 共 20 个视频');
    expect(formatRankingSummaryText('', 5)).toBe('共 5 个视频');
    expect(formatRankingSummaryText('全站热门', 0)).toBe('全站热门');

    const intents: UiIntent[] = [];
    const queueVisible = signal(false);
    const overlay = createTsOverlayStore((i) => intents.push(i));
    const store = createRankingStore(
      { emitIntent: (i) => intents.push(i), overlay, queueVisible },
      makeRankingProjection({
        activeBoard: 'weekly',
        isWeekly: true,
        weeklyIssues: makeWeeklyIssues(370),
        cards: [makeCard(0), makeCard(1)],
        emptyMessage: '',
      }),
    );

    expect(store.queueVisible()).toBeFalse();
    expect(store.canPlayChart()).toBeFalse();
    expect(store.playLabel()).toBeNull();
    expect(store.weeklySelectedLabel()).toBe('第 370 期 · 04.24 - 04.30');
    expect(store.weeklySummaryMeta()).toBe('04.24 - 04.30 · 共 2 个视频');
    expect(store.summaryText()).toBe('04.24 - 04.30 · 共 2 个视频');
    expect(store.emptyMessage()).toBe('该期每周必看暂无数据');

    queueVisible(true);
    expect(store.queueVisible()).toBeTrue();
    expect(store.canPlayChart()).toBeTrue();
    expect(store.playLabel()).toBe('播放榜单');

    store.playChart();
    expect(intents).toEqual([{ kind: 'feedAction', op: 'playChart' }]);

    store.reset();
    expect(store.activeBoard()).toBe('popular');
    expect(store.cards()).toEqual([]);
    expect(store.weeklyIssues()).toEqual([]);
    expect(store.loading()).toBeTrue();
  });
});
