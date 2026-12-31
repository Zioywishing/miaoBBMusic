import { afterEach, describe, expect, test } from 'bun:test';
import {
  flushAll,
  flushDeferredDisposals,
  mountLimApp,
  signal,
  type MountedLimApp,
} from '@lim/signals-runtime';
import {
  FilterNodeKind,
  TileMode,
  type Dim,
  type LimCoreGlobal,
  type Matrix3,
  type NativePictureCmd,
  type NodeHandle,
  type PictureHandle,
  type ReactiveImageFilterHandle,
  type ReactivePaintHandle,
  type ReactivePictureHandle,
  type SlotHandle,
  type TaffyStyle,
} from '@lim/ui-core';
import {
  A11yRole,
  InteractionRegistry,
  resetA11yRegistry,
  type LimA11yGlobal,
  type LimA11yNodeSpec,
  type LimHostIoGlobal,
} from '@lim/signals-widgets';
import { createStrictMockLimCore } from '../../../lim/bindings/js/signals-runtime/tests/mockLimCore';
import type {
  GlassSurfaceMode,
  TextInputInstance,
  VirtualGridController,
  VirtualListController,
} from '../../components';
import type { LoadFailure } from '../../contracts/loadFailure';
import type {
  FeedCardProjection,
  M3PageFrame,
  SearchDirectJumpProjection,
  SearchFilterRowProjection,
  SearchLiveItemProjection,
  SearchPgcItemProjection,
  SearchProjection,
  SearchTabId,
  SearchUserItemProjection,
} from '../../contracts/m3';
import type { LimLiquidGlassGlobal } from '../../native/glass';
import { observedLayoutCount } from '../../native/layoutMeasure';
import type { LimMediaImageGlobal } from '../../native/mediaImage';
import type { LimMotionGlobal } from '../../native/motion';
import {
  clearPrimaryScrolls,
  clearScrollOffsetObservers,
  getPrimaryScrollId,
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
  DEFAULT_SEARCH_PROJECTION,
  DEFAULT_SEARCH_TABS,
  SEARCH_FILTER_DISCLOSURE_OFFSET_Y,
  computeSearchIdlePadding,
  createSearchStore,
} from '../../stores/search';
import { DARK_PALETTE, LIGHT_PALETTE, color4f, edgeMargin } from '../../theme/tokens';
import {
  computeSearchResultGridMetrics,
  computeSearchVideoGridMetrics,
  estimateSearchLiveRowHeight,
  estimateSearchPgcRowHeight,
  estimateSearchUserRowHeight,
} from './cards';
import {
  SEARCH_BAR_IDLE_HEIGHT,
  SEARCH_BAR_MAX_WIDTH,
  SEARCH_BAR_RESULTS_HEIGHT,
  SEARCH_END_TEXT,
  SEARCH_HISTORY_CLEAR,
  SEARCH_HISTORY_HEADING,
  SEARCH_HOT_HEADING,
  SEARCH_PLACEHOLDER,
  SearchView,
  mountSearchPage,
  type SearchPageAddress,
} from './view';

interface TestGlobals {
  __lim_core?: LimCoreGlobal | undefined;
  __lim_host_io?: LimHostIoGlobal | undefined;
  __lim_a11y?: LimA11yGlobal | undefined;
  __lim_scroll?: LimScrollGlobal | undefined;
  __lim_motion?: LimMotionGlobal | undefined;
  __lim_media_image?: LimMediaImageGlobal | undefined;
  __lim_liquid_glass?: LimLiquidGlassGlobal | undefined;
  __lim_text_input?: LimTextInputGlobal | undefined;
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

function lpLength(lp: unknown): number | undefined {
  if (lp === null || lp === undefined || typeof lp !== 'object') return undefined;
  const raw = lp as DimLike;
  return raw.tag === 'length' ? raw.value : undefined;
}

function makeFrame(width: number, height: number, topInset = 16): M3PageFrame {
  const edge = edgeMargin(width);
  const rail = width > 750 ? 60 + edge : 0;
  const left = edge + rail;
  const contentWidth = Math.max(1, width - left - edge);
  const bottom = width <= 750 ? 96 : 24;
  return {
    x: left,
    y: topInset,
    width: contentWidth,
    height: Math.max(1, height - topInset - bottom),
    top: topInset,
    bottom,
  };
}

function makeVideoFilters(
  activeOrder = 'totalrank',
  activeDuration = 0,
): readonly SearchFilterRowProjection[] {
  return [
    {
      rail: 'search.sort',
      key: 'order',
      label: '排序',
      options: [
        { value: 'totalrank', label: '综合', active: activeOrder === 'totalrank', visible: true },
        { value: 'click', label: '最多播放', active: activeOrder === 'click', visible: true },
        { value: 'pubdate', label: '最新发布', active: activeOrder === 'pubdate', visible: true },
      ],
    },
    {
      rail: 'search.duration',
      key: 'duration',
      label: '时长',
      options: [
        { value: 0, label: '全部', active: activeDuration === 0, visible: true },
        { value: 1, label: '10分钟内', active: activeDuration === 1, visible: true },
        { value: 2, label: '10-30分钟', active: activeDuration === 2, visible: true },
      ],
    },
  ];
}

function makeUserFilters(): readonly SearchFilterRowProjection[] {
  return [
    {
      rail: 'search.userOrder',
      key: 'order',
      label: '排序',
      options: [
        { value: 'default', label: '默认排序', active: true, visible: true },
        { value: 'fans', label: '粉丝数最多', active: false, visible: true },
      ],
    },
    {
      rail: 'search.userType',
      key: 'userType',
      label: '身份',
      options: [
        { value: 0, label: '全部', active: true, visible: true },
        { value: 1, label: 'UP 主', active: false, visible: true },
        { value: 2, label: '普通用户', active: false, visible: false },
        { value: 3, label: '认证用户', active: false, visible: true },
      ],
    },
  ];
}

function makeVideos(count: number): readonly FeedCardProjection[] {
  return Array.from({ length: count }, (_, i) => ({
    index: i,
    mediaKey: `BV1test000${String(i).padStart(3, '0')}`,
    coverAsset: `m:vid-cover-${i}`,
    title: `测试搜索视频标题 ${i}`,
    author: `测试UP主${i}`,
    authorId: `${10000 + i}`,
    playCount: 12300 + i * 1000,
    durationText: '04:20',
    durationMs: 260_000,
    publishTs: 1_735_000_000,
    progress: i === 0 ? 0.45 : null,
    editorialNote: '',
    rank: null,
    canOpenMenu: true,
  }));
}

function makeUsers(count: number): readonly SearchUserItemProjection[] {
  return Array.from({ length: count }, (_, i) => ({
    index: i,
    mid: `${2000 + i}`,
    name: `创作者 ${i}`,
    avatarAsset: `m:user-av-${i}`,
    bio: i === 1 ? '' : `专注音频与影像创作 ${i}`,
    fansText: `${(i + 1) * 1.5}万粉丝`,
    videosText: `${40 + i} 视频`,
    isLive: i === 0,
    following: i === 1,
    followPending: false,
    followLabel: i === 1 ? '已关注' : '关注',
  }));
}

function makePgc(count: number, withMissingCover = false): readonly SearchPgcItemProjection[] {
  return Array.from({ length: count }, (_, i) => ({
    index: i,
    seasonId: `${5000 + i}`,
    mediaKey: `ss${5000 + i}`,
    title: `剧集番剧标题 ${i}`,
    coverAsset: withMissingCover && i === 0 ? '' : `m:pgc-cover-${i}`,
    score: i === 0 ? '9.8' : '',
    meta: '番剧 · 2025 · 日本 · 奇幻/冒险',
    indexShow: `全 ${12 + i} 话`,
    badge: i === 0 ? '独家' : '',
    desc: `关于剧集 ${i} 的精彩剧情简介内容。`,
  }));
}

function makeLive(count: number): readonly SearchLiveItemProjection[] {
  return Array.from({ length: count }, (_, i) => ({
    index: i,
    roomId: `${88000 + i}`,
    uid: `${9000 + i}`,
    title: `高能直播现场 ${i}`,
    coverAsset: `m:live-cover-${i}`,
    avatarAsset: i === 1 ? '' : `m:live-av-${i}`,
    uname: `主播${i}`,
    isLive: i % 2 === 0,
    onlineText: i % 2 === 0 ? '1.8万人气' : '',
    cateName: '音乐电台',
  }));
}

function makeProjection(overrides: Partial<SearchProjection> = {}): SearchProjection {
  const activeTab: SearchTabId = overrides.activeTab ?? 'video';
  return {
    ...DEFAULT_SEARCH_PROJECTION,
    tabs: DEFAULT_SEARCH_TABS.map((t) => ({ ...t, active: t.id === activeTab })),
    ...overrides,
    activeTab,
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
  readonly assetKey: string;
  readonly role: string;
  readonly mediaKey?: string | undefined;
  readonly mediaTitle?: string | undefined;
}

interface ClockRecord {
  readonly slot: SlotHandle<'scalar'>;
  running: boolean;
}

interface TestHarness {
  readonly mock: ReturnType<typeof createStrictMockLimCore>;
  readonly root: NodeHandle;
  readonly interactions: InteractionRegistry;
  readonly a11yNodes: Map<NodeHandle, LimA11yNodeSpec>;
  readonly activeScrolls: Set<number>;
  readonly activeElastics: Set<number>;
  readonly activeSprings: Set<number>;
  readonly activeClocks: Map<number, ClockRecord>;
  readonly activeMediaBindings: Map<number, MediaBindingRecord>;
  readonly activeLiquidEffects: Set<number>;
  readonly activeCapabilities: Map<NodeHandle, number>;
  readonly springEvents: SpringEvent[];
  readonly elasticEvents: ElasticEvent[];
  readonly intents: UiIntent[];
  findA11yNodes(predicate: (spec: LimA11yNodeSpec) => boolean): NodeHandle[];
  walkSubtree(node: NodeHandle): NodeHandle[];
  collectTexts(node?: NodeHandle): string[];
  assertZeroLeaks(): void;
  cleanup(): void;
}

function setupHarness(width = 390, height = 844): TestHarness {
  const mock = createStrictMockLimCore();
  const pictureCommands = new Map<PictureHandle, readonly NativePictureCmd[]>();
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
  const activeElastics = new Set<number>();
  const activeSprings = new Set<number>();
  const activeClocks = new Map<number, ClockRecord>();
  const activeMediaBindings = new Map<number, MediaBindingRecord>();
  const activeLiquidEffects = new Set<number>();
  const springEvents: SpringEvent[] = [];
  const elasticEvents: ElasticEvent[] = [];
  const intents: UiIntent[] = [];

  setTestUiIntentSink((intent) => {
    intents.push(intent);
  });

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
  let nextClockId = 1;
  let nextMediaId = 1;
  let nextLiquidEffectId = 1;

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
    createClock(slot) {
      const id = nextClockId++;
      activeClocks.set(id, { slot, running: false });
      return id;
    },
    setClockRunning(id, running) {
      const rec = activeClocks.get(id);
      if (rec) rec.running = running;
    },
    destroyClock(id) {
      activeClocks.delete(id);
    },
    isActive: () => false,
    hasActiveAnimations: () => false,
  };

  g.__lim_media_image = {
    bind(_node, assetKey, role, _imageSlot, _alphaSlot, opts) {
      const id = nextMediaId++;
      activeMediaBindings.set(id, {
        assetKey,
        role,
        mediaKey: opts?.mediaKey,
        mediaTitle: opts?.mediaTitle,
      });
      const picture = mock.core.skia.recordPicture([]) as unknown as ReactivePictureHandle;
      return { id, picture };
    },
    update(id, assetKey, role, opts) {
      if (!activeMediaBindings.has(id)) return false;
      activeMediaBindings.set(id, {
        assetKey,
        role,
        mediaKey: opts?.mediaKey,
        mediaTitle: opts?.mediaTitle,
      });
      return true;
    },
    unbind(id) {
      return activeMediaBindings.delete(id);
    },
  };

  g.__lim_liquid_glass = {
    GLASS_SHADOW_PAD: 24,
    compileEffects() {
      const id = nextLiquidEffectId++;
      activeLiquidEffects.add(id);
      return id;
    },
    destroyEffects(id) {
      if (!activeLiquidEffects.delete(id)) {
        throw new Error(`double destroyEffects ${id}`);
      }
    },
    bindBackdrop() {
      return mock.core.skia.bindBackdropFilter({
        kind: FilterNodeKind.Blur,
        sigmaX: 8,
        sigmaY: 8,
        tileMode: TileMode.Clamp,
      }) as ReactiveImageFilterHandle;
    },
    bindDeviceBackdrop() {
      return mock.core.skia.bindBackdropFilter({
        kind: FilterNodeKind.Blur,
        sigmaX: 8,
        sigmaY: 8,
        tileMode: TileMode.Clamp,
      }) as ReactiveImageFilterHandle;
    },
    bindShadow() {
      return mock.core.skia.bindBackdropFilter({
        kind: FilterNodeKind.Blur,
        sigmaX: 2,
        sigmaY: 2,
        tileMode: TileMode.Clamp,
      }) as unknown as ReactivePaintHandle;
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
    for (const [node, spec] of a11yNodes) {
      if (!mock.core.engine.containsNode(node)) continue;
      if (predicate(spec)) matches.push(node);
    }
    return matches;
  }

  function collectTexts(node: NodeHandle = root): string[] {
    const texts: string[] = [];
    for (const h of walkSubtree(node)) {
      const visual = mock.getNodeVisual(h);
      if (visual?.content) {
        for (const op of visual.content) {
          if (op.op === 'picture') {
            const cmds = pictureCommands.get(op.handle as PictureHandle);
            if (cmds) {
              for (const cmd of cmds) {
                if (cmd.op === 'drawText' && cmd.text.length > 0) {
                  texts.push(cmd.text);
                }
              }
            }
          }
        }
      }
      const spec = a11yNodes.get(h);
      if (
        spec !== undefined &&
        (spec.role === A11yRole.Label || spec.role === A11yRole.Heading) &&
        spec.label !== undefined &&
        spec.label.length > 0
      ) {
        texts.push(spec.label);
      }
    }
    return texts;
  }

  function assertZeroLeaks(): void {
    flushDeferredDisposals();
    expect(mock.core.engine.children(root).length).toBe(0);
    expect(mock.liveNodeCount()).toBe(1); // Only the viewport root remains
    expect(mock.core.engine.slotCount()).toBe(0);
    expect(mock.liveEffectCount()).toBe(0);
    expect(mock.liveReactiveCount()).toBe(0);
    expect(mock.livePictureCount()).toBe(0);
    expect(activeScrolls.size).toBe(0);
    expect(activeSprings.size).toBe(0);
    expect(activeElastics.size).toBe(0);
    expect(activeClocks.size).toBe(0);
    expect(activeMediaBindings.size).toBe(0);
    expect(activeLiquidEffects.size).toBe(0);
    expect(activeCapabilities.size).toBe(0);
    expect(
      Array.from(a11yNodes.values()).filter((spec) => spec.role === A11yRole.Button),
    ).toHaveLength(0);
    expect(
      Array.from(a11yNodes.keys()).filter((node) => mock.core.engine.containsNode(node)),
    ).toHaveLength(0);
    expect(observedLayoutCount()).toBe(0);
  }

  function cleanup(): void {
    setTestUiIntentSink(null);
    clearScrollOffsetObservers();
    clearPrimaryScrolls();
    clearTextInputHostListeners();
    interactions.clearAll();
    resetA11yRegistry();
    g.__lim_text_input = undefined;
    g.__lim_liquid_glass = undefined;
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
    activeScrolls,
    activeElastics,
    activeSprings,
    activeClocks,
    activeMediaBindings,
    activeLiquidEffects,
    activeCapabilities,
    springEvents,
    elasticEvents,
    intents,
    findA11yNodes,
    walkSubtree,
    collectTexts,
    assertZeroLeaks,
    cleanup,
  };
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

// ---------------------------------------------------------------------------
// 1. Store & Geometry Math Tests
// ---------------------------------------------------------------------------

describe('SearchStore & layout math', () => {
  test('computeSearchIdlePadding matches Rust idle_padding and shifts up under IME', () => {
    expect(computeSearchIdlePadding(400, 56)).toBe(0);
    expect(computeSearchIdlePadding(844, 16)).toBeCloseTo(186.56, 2);
    // Soft keyboard reduces viewportHeight from 844 -> 524 -> max padding = 524 - 16 - 344 = 164
    // desired = 524 * 0.24 - 16 = 109.76 < 164
    expect(computeSearchIdlePadding(524, 16)).toBeCloseTo(109.76, 2);
    // Very short viewport with IME (380dp) clamps to 0
    expect(computeSearchIdlePadding(380, 44)).toBe(0);
  });

  test('responsive grid math aligns with src/tiles.rs (2/4/5) and src/search_ui.rs', () => {
    // Video: phone 2, tablet 4, desktop 5
    expect(computeSearchVideoGridMetrics(390, 358).columns).toBe(2);
    expect(computeSearchVideoGridMetrics(1024, 892).columns).toBe(4);
    expect(computeSearchVideoGridMetrics(1440, 1284).columns).toBe(5);

    // User: <= 719 -> 1 col, > 719 -> 2 cols
    expect(computeSearchResultGridMetrics('user', 719, 679).columns).toBe(1);
    expect(computeSearchResultGridMetrics('user', 720, 680).columns).toBe(2);

    // Bangumi / FT: <= 680 -> 1, 681..1023 -> auto-fill 336, > 1023 -> 2
    expect(computeSearchResultGridMetrics('bangumi', 680, 648).columns).toBe(1);
    expect(computeSearchResultGridMetrics('bangumi', 750, 710).columns).toBe(2);
    expect(computeSearchResultGridMetrics('ft', 751, 657).columns).toBe(1);
    expect(computeSearchResultGridMetrics('bangumi', 1440, 1284).columns).toBe(2);

    // Live: <= 600 -> 1 col, > 600 -> auto-fill 248 + 18 gap
    expect(computeSearchResultGridMetrics('live', 600, 568).columns).toBe(1);
    const desktopLive = computeSearchResultGridMetrics('live', 1280, 1186);
    expect(desktopLive.columns).toBe(4);
    expect(desktopLive.cardWidth).toBeCloseTo(283, 1);

    // Row height estimators produce positive finite numbers
    expect(estimateSearchUserRowHeight(390)).toBeGreaterThan(80);
    expect(estimateSearchPgcRowHeight(makePgc(2), 340, 1024)).toBeGreaterThan(120);
    expect(estimateSearchLiveRowHeight(283, 1280)).toBeGreaterThan(180);
  });

  test('store covers all semantic actions and optimistic follow reconciliation + rollback', () => {
    const intents: UiIntent[] = [];
    const store = createSearchStore(
      makeProjection({
        idle: false,
        discovery: false,
        query: '初音',
        draft: '初音',
        activeTab: 'user',
        filterRows: makeUserFilters(),
        users: makeUsers(2),
        hasMore: true,
        history: ['旧词'],
      }),
      (intent) => intents.push(intent),
    );

    expect(store.activeTab()).toBe('user');
    expect(store.users()[0]!.following).toBe(false);
    expect(store.users()[0]!.followLabel).toBe('关注');

    // Optimistic follow update by mid
    store.toggleFollowUser(0, '2000');
    expect(store.users()[0]!.following).toBe(true);
    expect(store.users()[0]!.followLabel).toBe('已关注');
    expect(store.optimisticFollowCount()).toBe(1);
    expect(intents[intents.length - 1]).toEqual({
      kind: 'searchAction',
      op: 'toggleFollowUser',
      index: 0,
      mid: '2000',
      follow: true,
    });

    // While server reports followPending: true, keep optimistic state
    store.sync(
      makeProjection({
        idle: false,
        activeTab: 'user',
        users: [{ ...makeUsers(2)[0]!, following: false, followPending: true }, makeUsers(2)[1]!],
      }),
    );
    expect(store.users()[0]!.following).toBe(true);
    expect(store.optimisticFollowCount()).toBe(1);

    // Server resolves with failure rollback (followPending: false, following: false) -> reconciles
    store.sync(
      makeProjection({
        idle: false,
        activeTab: 'user',
        users: [{ ...makeUsers(2)[0]!, following: false, followPending: false }, makeUsers(2)[1]!],
      }),
    );
    expect(store.users()[0]!.following).toBe(false);
    expect(store.users()[0]!.followLabel).toBe('关注');
    expect(store.optimisticFollowCount()).toBe(0);

    // Other semantic actions emit exact SearchActionIntent payloads
    store.editDraft('VOCALOID');
    store.focus();
    store.blur();
    store.submit();
    store.clearInput();
    store.cancel();
    store.selectTab('video');
    store.applyFilter('order', 'fans');
    store.resetFilters();
    store.selectKeyword('现场');
    store.dismissSuggestions();
    store.openDirectJump();
    store.editLinkQuery();
    store.searchAsKeyword();
    store.openResult(1);
    store.openResultAuthor('2000');
    store.openResultMenu(1, [10, 20, 100, 40]);
    store.loadMore(); // hasMore is false after sync -> guarded

    expect(intents).toContainEqual({ kind: 'searchAction', op: 'editDraft', text: 'VOCALOID' });
    expect(intents).toContainEqual({ kind: 'searchAction', op: 'focus' });
    expect(intents).toContainEqual({ kind: 'searchAction', op: 'blur' });
    expect(intents).toContainEqual({ kind: 'searchAction', op: 'submit' });
    expect(intents).toContainEqual({ kind: 'searchAction', op: 'clearInput' });
    expect(intents).toContainEqual({ kind: 'searchAction', op: 'cancel' });
    expect(intents).toContainEqual({ kind: 'searchAction', op: 'selectTab', tab: 'video' });
    expect(intents).toContainEqual({
      kind: 'searchAction',
      op: 'applyFilter',
      key: 'order',
      value: 'fans',
    });
    expect(intents).toContainEqual({ kind: 'searchAction', op: 'resetFilters' });
    expect(intents).toContainEqual({ kind: 'searchAction', op: 'selectKeyword', keyword: '现场' });
    expect(intents).toContainEqual({ kind: 'searchAction', op: 'dismissSuggestions' });
    expect(intents).toContainEqual({ kind: 'searchAction', op: 'openDirectJump' });
    expect(intents).toContainEqual({ kind: 'searchAction', op: 'editLinkQuery' });
    expect(intents).toContainEqual({ kind: 'searchAction', op: 'searchAsKeyword' });
    expect(intents).toContainEqual({ kind: 'searchAction', op: 'openResult', index: 1 });
    expect(intents).toContainEqual({ kind: 'searchAction', op: 'openResultAuthor', mid: '2000' });
    expect(intents).toContainEqual({
      kind: 'searchAction',
      op: 'openResultMenu',
      index: 1,
      anchor: [10, 20, 100, 40],
    });
    expect(intents.filter((i) => i.kind === 'searchAction' && i.op === 'loadMore').length).toBe(0);
  });

  test('handles long Chinese queries (120+ chars), clamps overlong inputs, and reconciles TOO_LONG without throwing', () => {
    const intents: UiIntent[] = [];
    const store = createSearchStore(
      makeProjection({ idle: true, draft: '原词', showSuggestions: true, suggestions: ['联想'] }),
      (intent) => intents.push(intent),
    );

    // 120 Chinese chars (360 UTF-8 bytes > legacy 256-byte limit) emits intact.
    const cjk120 = '搜'.repeat(120);
    store.editDraft(cjk120);
    store.selectKeyword(cjk120);
    store.removeHistory(cjk120);
    expect(store.draft()).toBe(cjk120);
    expect(intents).toEqual([
      { kind: 'searchAction', op: 'editDraft', text: cjk120 },
      { kind: 'searchAction', op: 'selectKeyword', keyword: cjk120 },
      { kind: 'searchAction', op: 'removeHistory', keyword: cjk120 },
    ]);

    // Overlong draft (1200 Chinese chars) and keyword (600 Chinese chars) clamp cleanly without throwing.
    intents.length = 0;
    expect(() => store.editDraft('草'.repeat(1200))).not.toThrow();
    expect(() => store.selectKeyword('词'.repeat(600))).not.toThrow();
    expect(store.draft()).toBe('草'.repeat(UI_INTENT_LIMITS.editDraft));
    expect(intents).toEqual([
      { kind: 'searchAction', op: 'editDraft', text: '草'.repeat(UI_INTENT_LIMITS.editDraft) },
      {
        kind: 'searchAction',
        op: 'selectKeyword',
        keyword: '词'.repeat(UI_INTENT_LIMITS.searchKeyword),
      },
    ]);

    // Simulated bridge TOO_LONG response reconciles draft cleanly without throwing or desyncing.
    const bridgeCalls: UiIntent[] = [];
    const guardedStore = createSearchStore(
      makeProjection({ idle: true, draft: '初始' }),
      (intent): UiIntentEmitResult => {
        bridgeCalls.push(intent);
        if (intent.kind === 'searchAction' && intent.op === 'editDraft' && intent.text.length > 8) {
          return { ok: false, code: 'TOO_LONG', field: 'text', maxChars: 8 };
        }
        return { ok: true };
      },
    );
    expect(() => guardedStore.editDraft('一二三四五六七八九十')).not.toThrow();
    expect(guardedStore.draft()).toBe('一二三四五六七八');
    expect(bridgeCalls).toEqual([
      { kind: 'searchAction', op: 'editDraft', text: '一二三四五六七八九十' },
      { kind: 'searchAction', op: 'editDraft', text: '一二三四五六七八' },
    ]);
  });
});

// ---------------------------------------------------------------------------
// 2. Idle Discovery, TextInput, IME & Backdrop Transparency
// ---------------------------------------------------------------------------

describe('SearchView idle state, TextInput & IME avoidance', () => {
  test('renders transparent root in idle state for blurred backdrop, history & hot search interactions', () => {
    const h = setupHarness(1024, 768);
    activeHarness = h;

    const width = signal(1024);
    const height = signal(768);
    const viewportHeight = signal(768);
    const dark = signal(false);
    const reduced = signal(false);
    const store = createSearchStore(
      makeProjection({
        idle: true,
        discovery: true,
        historyEnabled: true,
        showDiscovery: true,
        history: ['进击的巨人', 'Rust 教程'],
        hot: [
          { rank: 1, keyword: '热搜词一', showName: '热搜词一' },
          { rank: 2, keyword: '热搜词二', showName: '展示名二' },
          { rank: 3, keyword: '热搜词三', showName: '热搜词三' },
          { rank: 4, keyword: '热搜词四', showName: '热搜词四' },
        ],
      }),
    );

    let inputHandle: TextInputInstance | null = null;

    activeApp = mountLimApp(
      (scope) =>
        SearchView(scope, {
          width,
          height,
          viewportHeight,
          dpr: () => 2,
          glassMode: () => 'liquid' as GlassSurfaceMode,
          frame: () => makeFrame(width(), height(), 24),
          dark,
          reduced,
          store,
          interactions: h.interactions,
          onTextInputController: (ctrl) => {
            inputHandle = ctrl;
          },
        }),
      { viewport: 1, root: h.root },
    );
    flushAll();

    // Idle root stays transparent (no underlay fill) so host `plan.backdrop` shows through
    const pageRoot = h.mock.core.engine.children(h.root)[0]!;
    expect(h.mock.getNodeVisual(pageRoot)?.underlay).toBeUndefined();

    // Liquid glass effects compiled for search pill + circular close button
    expect(h.activeLiquidEffects.size).toBeGreaterThanOrEqual(2);

    // Search bar idle height = 52dp, centered max width <= 672dp
    const barWrapper = h.mock.core.engine.children(pageRoot)[0]!;
    const barWrapperStyle = h.mock.getNodeStyle(barWrapper) as TaffyStyle;
    const expectedIdlePad = 24 + computeSearchIdlePadding(768, 24);
    expect(lpLength(barWrapperStyle.padding?.top)).toBeCloseTo(expectedIdlePad, 1);

    const barRow = h.mock.core.engine.children(barWrapper)[0]!;
    const barRowStyle = h.mock.getNodeStyle(barRow) as TaffyStyle;
    expect(dimLength(barRowStyle.size?.height)).toBe(SEARCH_BAR_IDLE_HEIGHT);
    expect(dimLength(barRowStyle.size?.width)).toBe(SEARCH_BAR_MAX_WIDTH);

    // History & Hot sections present
    const allTexts = h.collectTexts();
    expect(allTexts).toContain(SEARCH_HISTORY_HEADING);
    expect(allTexts).toContain(SEARCH_HOT_HEADING);
    expect(allTexts).toContain('进击的巨人');
    expect(allTexts).toContain('展示名二');

    // Click history item -> selectKeyword
    const histBtn = h.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '进击的巨人',
    )[0]!;
    expect(h.interactions.dispatchClick([histBtn])).toBe(true);
    expect(h.intents).toContainEqual({
      kind: 'searchAction',
      op: 'selectKeyword',
      keyword: '进击的巨人',
    });

    // Click single history delete button -> removeHistory
    const delBtn = h.findA11yNodes((s) => s.label === '删除搜索历史 Rust 教程')[0]!;
    expect(h.interactions.dispatchClick([delBtn])).toBe(true);
    expect(h.intents).toContainEqual({
      kind: 'searchAction',
      op: 'removeHistory',
      keyword: 'Rust 教程',
    });

    // Click clear history button -> clearHistory
    const clearHistBtn = h.findA11yNodes((s) => s.label === SEARCH_HISTORY_CLEAR)[0]!;
    expect(h.interactions.dispatchClick([clearHistBtn])).toBe(true);
    expect(h.intents).toContainEqual({ kind: 'searchAction', op: 'clearHistory' });

    // Click hot item -> selectKeyword (uses keyword, not showName)
    const hotBtn = h.findA11yNodes((s) => s.label === '2. 展示名二')[0]!;
    expect(h.interactions.dispatchClick([hotBtn])).toBe(true);
    expect(h.intents).toContainEqual({
      kind: 'searchAction',
      op: 'selectKeyword',
      keyword: '热搜词二',
    });

    // Click idle circular close button -> cancel
    const closeBtn = h.findA11yNodes((s) => s.label === '取消搜索')[0]!;
    expect(h.interactions.dispatchClick([closeBtn])).toBe(true);
    expect(h.intents).toContainEqual({ kind: 'searchAction', op: 'cancel' });

    // TextInput controller focus, IME composing, edit, submit, clear
    expect(inputHandle).not.toBeNull();
    inputHandle!.focus();
    flushAll();
    expect(h.intents).toContainEqual({ kind: 'searchAction', op: 'focus' });

    // IME composition sets composingStart/composingEnd & triggers editDraft
    const imeFx = inputHandle!.applyIme('nihao', 5, 5, 0, 5);
    flushAll();
    expect(imeFx.textChanged).toBe(true);
    expect(inputHandle!.snapshot().composingStart).toBe(0);
    expect(inputHandle!.snapshot().composingEnd).toBe(5);
    expect(h.intents).toContainEqual({ kind: 'searchAction', op: 'editDraft', text: 'nihao' });

    // Submit button (44x44) appears when editing && draft non-empty
    const submitBtn = h.findA11yNodes((s) => s.role === A11yRole.Button && s.label === '搜索')[0];
    expect(submitBtn).toBeDefined();
    const submitStyle = h.mock.getNodeStyle(submitBtn!) as TaffyStyle;
    expect(dimLength(submitStyle.size?.width)).toBe(44);
    expect(dimLength(submitStyle.size?.height)).toBe(44);
    expect(h.interactions.dispatchClick([submitBtn!])).toBe(true);
    expect(h.intents).toContainEqual({ kind: 'searchAction', op: 'submit' });

    // Enter action submits via TextInput
    const prevSubmitCount = h.intents.filter(
      (i) => i.kind === 'searchAction' && i.op === 'submit',
    ).length;
    inputHandle!.applyAction('insertText', '\n');
    expect(h.intents.filter((i) => i.kind === 'searchAction' && i.op === 'submit').length).toBe(
      prevSubmitCount + 1,
    );

    // Clear button inside TextInput triggers clearInput
    const clearInputBtn = h.findA11yNodes((s) => s.label === '清除')[0]!;
    expect(h.interactions.dispatchClick([clearInputBtn])).toBe(true);
    flushAll();
    expect(h.intents).toContainEqual({ kind: 'searchAction', op: 'clearInput' });
    expect(store.draft()).toBe('');

    // Blur emits blur
    inputHandle!.blur();
    expect(h.intents).toContainEqual({ kind: 'searchAction', op: 'blur' });

    // Soft keyboard popup (imeHeight > 0): search bar automatically shifts upward!
    const beforeImePad = lpLength((h.mock.getNodeStyle(barWrapper) as TaffyStyle).padding?.top)!;
    store.sync(makeProjection({ idle: true, imeHeight: 340 }));
    viewportHeight(768 - 340);
    flushAll();
    const afterImePad = lpLength((h.mock.getNodeStyle(barWrapper) as TaffyStyle).padding?.top)!;
    expect(afterImePad).toBeLessThan(beforeImePad);
    expect(afterImePad).toBeCloseTo(24 + computeSearchIdlePadding(428, 24), 1);

    // Empty discovery + issues state
    store.sync(
      makeProjection({
        idle: true,
        discovery: true,
        history: [],
        hot: [],
        issues: [{ label: '热搜加载失败', detail: '网络超时，请稍后重试' }],
      }),
    );
    flushAll();
    expect(h.collectTexts()).toContain('热搜加载失败');
    expect(h.collectTexts()).toContain('网络超时，请稍后重试');

    activeApp.unmount();
    activeApp = null;
    h.assertZeroLeaks();
  });
});

// ---------------------------------------------------------------------------
// 3. Direct Jump, Short Link Retry, Link Fallback & Suggestions
// ---------------------------------------------------------------------------

describe('DirectJumpCard, LinkFallback & Suggestions', () => {
  test('renders video/live/short direct jump previews, spinner reducedMotion, error retry & linkFallback', () => {
    const h = setupHarness(390, 844);
    activeHarness = h;

    const reduced = signal(false);
    const store = createSearchStore(
      makeProjection({
        idle: true,
        discovery: false,
        draft: 'https://www.bilibili.com/video/BV1xx411c7mD',
        directJump: {
          kind: 'video',
          label: '打开视频 BV1xx411c7mD',
          hint: 'Enter 直达',
          busy: false,
          error: null,
          direct: true,
        },
      }),
    );

    activeApp = mountLimApp(
      (scope) =>
        SearchView(scope, {
          width: () => 390,
          height: () => 844,
          viewportHeight: () => 844,
          frame: () => makeFrame(390, 844, 16),
          dark: () => false,
          reduced,
          store,
          interactions: h.interactions,
        }),
      { viewport: 1, root: h.root },
    );
    flushAll();

    // Video direct jump clickable
    const videoJumpBtn = h.findA11yNodes((s) => s.label === '打开视频 BV1xx411c7mD')[0]!;
    expect(h.interactions.dispatchClick([videoJumpBtn])).toBe(true);
    expect(h.intents).toContainEqual({ kind: 'searchAction', op: 'openDirectJump' });

    // Live direct jump
    const liveJump: SearchDirectJumpProjection = {
      kind: 'live',
      label: '进入直播间 7777',
      hint: 'Enter 直达',
      busy: false,
      error: null,
      direct: true,
    };
    store.sync(makeProjection({ idle: true, discovery: false, directJump: liveJump }));
    flushAll();
    expect(h.collectTexts()).toContain('进入直播间 7777');

    // Short link busy -> spinner clock runs; reducedMotion pauses clock & snaps phase
    store.sync(
      makeProjection({
        idle: true,
        discovery: false,
        directJump: {
          kind: 'short',
          label: '正在解析 B 站短链…',
          hint: '解析中',
          busy: true,
          error: null,
          direct: true,
        },
      }),
    );
    flushAll();
    expect(h.activeClocks.size).toBe(1);
    const spinnerClock = Array.from(h.activeClocks.values())[0]!;
    expect(spinnerClock.running).toBe(true);

    // Busy direct jump ignores clicks
    const prevOpenCount = h.intents.filter(
      (i) => i.kind === 'searchAction' && i.op === 'openDirectJump',
    ).length;
    const busyJumpBtn = h.findA11yNodes((s) => s.label === '正在解析 B 站短链…')[0]!;
    h.interactions.dispatchClick([busyJumpBtn]);
    expect(
      h.intents.filter((i) => i.kind === 'searchAction' && i.op === 'openDirectJump').length,
    ).toBe(prevOpenCount);

    // reducedMotion stops spinner clock and snaps phase to static 0.375
    reduced(true);
    flushAll();
    expect(spinnerClock.running).toBe(false);
    expect(h.mock.core.engine.getSlot(spinnerClock.slot)).toBeCloseTo(0.375, 4);

    // Short link failed -> red error banner + 重试 button
    store.sync(
      makeProjection({
        idle: true,
        discovery: false,
        directJump: {
          kind: 'short',
          label: '解析并打开 B 站短链 b23.tv/abc',
          hint: 'Enter 直达',
          busy: false,
          error: '短链解析超时',
          direct: true,
        },
      }),
    );
    flushAll();
    expect(h.activeClocks.size).toBe(0);
    expect(h.collectTexts()).toContain('短链解析超时');
    const retryBtn = h.findA11yNodes((s) => s.label === '重试')[0]!;
    expect(h.interactions.dispatchClick([retryBtn])).toBe(true);
    expect(
      h.intents.filter((i) => i.kind === 'searchAction' && i.op === 'openDirectJump').length,
    ).toBe(prevOpenCount + 1);

    // Link fallback view (修改关键词 / 按关键词搜索 / resolved target row)
    store.sync(
      makeProjection({
        idle: true,
        linkPage: true,
        fallback: true,
        discovery: false,
        directJump: null,
        linkFallback: {
          query: 'https://b23.tv/abc',
          resolvedTitle: '解析结果：精彩现场回放',
          canOpenTarget: true,
          editLabel: '修改关键词',
          keywordLabel: '按关键词搜索',
        },
      }),
    );
    flushAll();
    const editBtn = h.findA11yNodes((s) => s.label === '修改关键词')[0]!;
    const kwBtn = h.findA11yNodes((s) => s.label === '按关键词搜索')[0]!;
    const targetRow = h.findA11yNodes((s) => s.label === '解析结果：精彩现场回放')[0]!;
    expect(h.interactions.dispatchClick([editBtn])).toBe(true);
    expect(h.interactions.dispatchClick([kwBtn])).toBe(true);
    expect(h.interactions.dispatchClick([targetRow])).toBe(true);
    expect(h.intents).toContainEqual({ kind: 'searchAction', op: 'editLinkQuery' });
    expect(h.intents).toContainEqual({ kind: 'searchAction', op: 'searchAsKeyword' });

    activeApp.unmount();
    activeApp = null;
    h.assertZeroLeaks();
  });

  test('renders suggestions with activeSuggestion highlight, keyword selection & dismissSuggestions', () => {
    const h = setupHarness(1024, 768);
    activeHarness = h;

    const store = createSearchStore(
      makeProjection({
        idle: true,
        discovery: false,
        draft: '初音',
        editing: true,
        showSuggestions: true,
        suggestions: ['初音未来', '初音 现场', '初音 十周年'],
        activeSuggestion: 1,
      }),
    );

    activeApp = mountLimApp(
      (scope) =>
        SearchView(scope, {
          width: () => 1024,
          height: () => 768,
          viewportHeight: () => 768,
          frame: () => makeFrame(1024, 768, 24),
          dark: () => false,
          reduced: () => false,
          store,
          interactions: h.interactions,
        }),
      { viewport: 1, root: h.root },
    );
    flushAll();

    // Active suggestion carries selected=true & hover highlight underlay
    const activeRow = h.findA11yNodes((s) => s.label === '初音 现场')[0]!;
    expect(h.a11yNodes.get(activeRow)?.selected).toBe(true);
    expect(h.mock.getNodeVisual(activeRow)?.underlay?.length).toBeGreaterThan(0);

    // Clicking a suggestion row emits selectKeyword and dismisses suggestions
    const firstRow = h.findA11yNodes((s) => s.label === '初音未来')[0]!;
    expect(h.interactions.dispatchClick([firstRow])).toBe(true);
    expect(h.intents).toContainEqual({
      kind: 'searchAction',
      op: 'selectKeyword',
      keyword: '初音未来',
    });

    // Re-sync with suggestions open, then click outside/dismiss container -> dismissSuggestions
    store.sync(
      makeProjection({
        idle: true,
        discovery: false,
        draft: '初音',
        editing: true,
        showSuggestions: true,
        suggestions: ['初音未来', '初音 现场'],
        activeSuggestion: 0,
      }),
    );
    flushAll();
    const dismissNode = h.findA11yNodes((s) => s.label === '收起搜索建议')[0]!;
    expect(h.interactions.dispatchClick([dismissNode])).toBe(true);
    flushAll();
    expect(h.intents).toContainEqual({ kind: 'searchAction', op: 'dismissSuggestions' });
    expect(store.showSuggestions()).toBe(false);

    activeApp.unmount();
    activeApp = null;
    h.assertZeroLeaks();
  });
});

// ---------------------------------------------------------------------------
// 4. Filter Panel 160ms Disclosure Motion & Filter Operations
// ---------------------------------------------------------------------------

describe('SearchView 160ms filter disclosure panel', () => {
  test('drives -6->0dp shift + 0->1 fade on open, snaps under reducedMotion, applies & resets filters', () => {
    const h = setupHarness(1280, 800);
    activeHarness = h;

    const reduced = signal(false);
    const store = createSearchStore(
      makeProjection({
        idle: false,
        discovery: false,
        query: '测试',
        draft: '测试',
        activeTab: 'video',
        filtersOpen: false,
        hasActiveFilters: false,
        filterRows: makeVideoFilters('totalrank', 0),
        statusText: '42 个结果',
        videos: makeVideos(4),
      }),
    );

    activeApp = mountLimApp(
      (scope) =>
        SearchView(scope, {
          width: () => 1280,
          height: () => 800,
          viewportHeight: () => 800,
          frame: () => makeFrame(1280, 800, 24),
          dark: () => false,
          reduced,
          store,
          interactions: h.interactions,
        }),
      { viewport: 1, root: h.root },
    );
    flushAll();

    // Clear initial mount motion events
    h.springEvents.length = 0;
    h.elasticEvents.length = 0;

    // Click "展开筛选" -> emits toggleFilters(true) & runs -6->0dp + 0->1 motion
    const toggleBtn = h.findA11yNodes((s) => s.label === '展开筛选')[0]!;
    expect(h.interactions.dispatchClick([toggleBtn])).toBe(true);
    flushAll();

    expect(h.intents).toContainEqual({ kind: 'searchAction', op: 'toggleFilters', open: true });
    expect(store.filtersOpen()).toBe(true);
    expect(
      h.elasticEvents.some((e) => e.kind === 'snap' && e.ty === SEARCH_FILTER_DISCLOSURE_OFFSET_Y),
    ).toBe(true);
    expect(h.elasticEvents.some((e) => e.kind === 'target' && e.ty === 0)).toBe(true);
    expect(h.springEvents.some((e) => e.kind === 'snap' && e.value === 0)).toBe(true);
    expect(h.springEvents.some((e) => e.kind === 'target' && e.value === 1)).toBe(true);

    // Click filter Chip "最多播放" -> applyFilter('order', 'click')
    const clickChip = h.findA11yNodes((s) => s.label === '最多播放')[0]!;
    expect(h.interactions.dispatchClick([clickChip])).toBe(true);
    expect(h.intents).toContainEqual({
      kind: 'searchAction',
      op: 'applyFilter',
      key: 'order',
      value: 'click',
    });

    // Sync active filter state -> "重置筛选" button appears and emits resetFilters
    store.sync(
      makeProjection({
        idle: false,
        discovery: false,
        query: '测试',
        draft: '测试',
        activeTab: 'video',
        filtersOpen: true,
        hasActiveFilters: true,
        filterRows: makeVideoFilters('click', 0),
        statusText: '18 个结果',
        videos: makeVideos(2),
      }),
    );
    flushAll();
    const resetBtn = h.findA11yNodes((s) => s.label === '重置筛选')[0]!;
    expect(h.interactions.dispatchClick([resetBtn])).toBe(true);
    expect(h.intents).toContainEqual({ kind: 'searchAction', op: 'resetFilters' });

    // Under reducedMotion: collapsing & reopening snaps immediately without target animations
    reduced(true);
    flushAll();
    h.springEvents.length = 0;
    h.elasticEvents.length = 0;

    const collapseBtn = h.findA11yNodes((s) => s.label === '收起筛选')[0]!;
    expect(h.interactions.dispatchClick([collapseBtn])).toBe(true);
    flushAll();
    expect(h.intents).toContainEqual({ kind: 'searchAction', op: 'toggleFilters', open: false });
    expect(h.springEvents.some((e) => e.kind === 'target')).toBe(false);
    expect(h.elasticEvents.some((e) => e.kind === 'target')).toBe(false);
    expect(
      h.elasticEvents.some((e) => e.kind === 'snap' && e.ty === SEARCH_FILTER_DISCLOSURE_OFFSET_Y),
    ).toBe(true);

    activeApp.unmount();
    activeApp = null;
    h.assertZeroLeaks();
  });
});

// ---------------------------------------------------------------------------
// 5. All 5 Result Tabs, Cards, MediaKey, Optimistic Follow, Theme & Viewports
// ---------------------------------------------------------------------------

describe('SearchView 5 result tabs, cards, dark/light themes & viewports', () => {
  test('switches across video/user/bangumi/ft/live tabs, verifies mediaKey, stopPropagation & loadMore', () => {
    const h = setupHarness(1440, 900);
    activeHarness = h;

    const width = signal(1440);
    const height = signal(900);
    const dark = signal(false);
    const store = createSearchStore(
      makeProjection({
        idle: false,
        discovery: false,
        query: '音乐',
        draft: '音乐',
        activeTab: 'video',
        statusText: '120 个结果',
        hasMore: true,
        filterRows: makeVideoFilters(),
        videos: makeVideos(10),
      }),
    );

    let videoCtrl: VirtualGridController | null = null;
    let listCtrl: VirtualListController | null = null;

    activeApp = mountLimApp(
      (scope) =>
        SearchView(scope, {
          width,
          height,
          viewportHeight: height,
          frame: () => makeFrame(width(), height(), 24),
          dark,
          reduced: () => false,
          store,
          interactions: h.interactions,
          onVideoGridController: (c) => {
            videoCtrl = c;
          },
          onResultsListController: (c) => {
            listCtrl = c;
          },
        }),
      { viewport: 1, root: h.root },
    );
    flushAll();

    // Results root paints opaque light theme canvas bg
    const pageRoot = h.mock.core.engine.children(h.root)[0]!;
    const lightUnderlay = h.mock.getNodeVisual(pageRoot)?.underlay;
    expect(lightUnderlay).toBeDefined();
    expect(lightUnderlay?.[0]?.op === 'shape' && lightUnderlay[0].paint).toMatchObject({
      color: color4f(LIGHT_PALETTE.bg),
    });

    // Dark theme switch updates canvas bg to DARK_PALETTE.bg
    dark(true);
    flushAll();
    const darkUnderlay = h.mock.getNodeVisual(pageRoot)?.underlay;
    expect(darkUnderlay?.[0]?.op === 'shape' && darkUnderlay[0].paint).toMatchObject({
      color: color4f(DARK_PALETTE.bg),
    });

    // Results search bar has height 48dp and back button -> cancel
    const barWrapper = h.mock.core.engine.children(pageRoot)[0]!;
    const barRow = h.mock.core.engine.children(barWrapper)[0]!;
    expect(dimLength((h.mock.getNodeStyle(barRow) as TaffyStyle).size?.height)).toBe(
      SEARCH_BAR_RESULTS_HEIGHT,
    );
    const backBtn = h.findA11yNodes((s) => s.label === '返回')[0]!;
    expect(h.interactions.dispatchClick([backBtn])).toBe(true);
    expect(h.intents).toContainEqual({ kind: 'searchAction', op: 'cancel' });

    // Video tab: VideoCard forwards `mediaKey` to Image binding
    const mediaKeys = Array.from(h.activeMediaBindings.values()).map((b) => b.mediaKey);
    expect(mediaKeys).toContain('BV1test000000');

    // Clicking a video card -> openResult(0); right-click -> openResultMenu
    const videoCardNode = h.findA11yNodes((s) => s.label === '测试搜索视频标题 0')[0]!;
    expect(h.interactions.dispatchClick([videoCardNode])).toBe(true);
    expect(h.intents).toContainEqual({ kind: 'searchAction', op: 'openResult', index: 0 });
    expect(
      h.interactions.dispatchClick([videoCardNode], {
        pointerId: 1,
        device: 'mouse',
        phase: 'up',
        viewportPos: [120, 220],
        downPos: [120, 220],
        localPos: [20, 20],
        timestampSecs: 1,
        shift: false,
        secondary: true,
      }),
    ).toBe(true);
    expect(h.intents.some((i) => i.kind === 'searchAction' && i.op === 'openResultMenu')).toBe(
      true,
    );

    // Trigger end reached on VirtualGrid -> loadMore
    expect(videoCtrl).not.toBeNull();
    videoCtrl!.syncScrollOffset(9999);
    expect(h.intents).toContainEqual({ kind: 'searchAction', op: 'loadMore' });

    // Switch tab to UP 主 -> selectTab('user')
    const userTabNode = h.findA11yNodes((s) => s.role === A11yRole.Tab && s.label === 'UP 主')[0]!;
    expect(h.interactions.dispatchClick([userTabNode])).toBe(true);
    expect(h.intents).toContainEqual({ kind: 'searchAction', op: 'selectTab', tab: 'user' });

    // Sync UP 主 results (with live badge + bio fallback + follow button)
    store.sync(
      makeProjection({
        idle: false,
        discovery: false,
        query: '音乐',
        draft: '音乐',
        activeTab: 'user',
        filterRows: makeUserFilters(),
        statusText: '2 位 UP 主',
        hasMore: false,
        users: makeUsers(2),
      }),
    );
    flushAll();

    expect(listCtrl).not.toBeNull();
    expect(h.collectTexts()).toContain('直播中');
    expect(h.collectTexts()).toContain('暂无简介');
    expect(h.collectTexts()).toContain(SEARCH_END_TEXT);

    // Clicking Follow button stops propagation to outer user card!
    const userCardNode = h.findA11yNodes((s) => s.label === '创作者 0')[0]!;
    const followBtnNode = h.findA11yNodes((s) => s.label === '关注 创作者 0')[0]!;
    const prevOpenResults = h.intents.filter(
      (i) => i.kind === 'searchAction' && i.op === 'openResult',
    ).length;
    expect(h.interactions.dispatchClick([followBtnNode, userCardNode])).toBe(true);
    flushAll();
    // Only toggleFollowUser fired, NOT openResult!
    expect(h.intents.filter((i) => i.kind === 'searchAction' && i.op === 'openResult').length).toBe(
      prevOpenResults,
    );
    expect(h.intents).toContainEqual({
      kind: 'searchAction',
      op: 'toggleFollowUser',
      index: 0,
      mid: '2000',
      follow: true,
    });
    // Button label updated optimistically to 已关注
    expect(h.findA11yNodes((s) => s.label === '已关注 创作者 0').length).toBe(1);

    // Clicking outer card opens user space (openResult)
    expect(h.interactions.dispatchClick([userCardNode])).toBe(true);
    expect(h.intents.filter((i) => i.kind === 'searchAction' && i.op === 'openResult').length).toBe(
      prevOpenResults + 1,
    );

    // Switch to Bangumi (PGC) tab with missing cover fallback + mediaKey forwarding
    store.sync(
      makeProjection({
        idle: false,
        discovery: false,
        query: '音乐',
        draft: '音乐',
        activeTab: 'bangumi',
        statusText: '2 部番剧',
        hasMore: false,
        pgc: makePgc(2, true),
      }),
    );
    flushAll();
    const pgcMediaKeys = Array.from(h.activeMediaBindings.values()).map((b) => b.mediaKey);
    expect(pgcMediaKeys).toContain('ss5001'); // item 1 has coverAsset + mediaKey
    expect(h.collectTexts()).toContain('剧集番剧标题 0');
    expect(h.collectTexts()).toContain('9.8');
    expect(h.collectTexts()).toContain('独家');

    // Switch to Film/TV ('ft') tab
    store.sync(
      makeProjection({
        idle: false,
        discovery: false,
        query: '音乐',
        draft: '音乐',
        activeTab: 'ft',
        statusText: '1 部影视',
        hasMore: false,
        pgc: makePgc(1, false),
      }),
    );
    flushAll();
    expect(Array.from(h.activeMediaBindings.values()).map((b) => b.mediaKey)).toContain('ss5000');

    // Switch to Live tab (desktop vertical card -> phone horizontal card, author click stops bubble)
    store.sync(
      makeProjection({
        idle: false,
        discovery: false,
        query: '音乐',
        draft: '音乐',
        activeTab: 'live',
        statusText: '2 个直播间',
        hasMore: false,
        live: makeLive(2),
      }),
    );
    flushAll();
    expect(h.collectTexts()).toContain('直播中');
    expect(h.collectTexts()).toContain('未开播');
    expect(h.collectTexts()).toContain('1.8万人气');
    expect(h.collectTexts()).toContain('音乐电台');

    const liveCardNode = h.findA11yNodes((s) => s.label === '高能直播现场 0')[0]!;
    const liveAuthorNode = h.findA11yNodes((s) => s.label === '主播0')[0]!;
    const prevOpenCount = h.intents.filter(
      (i) => i.kind === 'searchAction' && i.op === 'openResult',
    ).length;
    expect(h.interactions.dispatchClick([liveAuthorNode, liveCardNode])).toBe(true);
    expect(h.intents).toContainEqual({
      kind: 'searchAction',
      op: 'openResultAuthor',
      mid: '9000',
    });
    expect(h.intents.filter((i) => i.kind === 'searchAction' && i.op === 'openResult').length).toBe(
      prevOpenCount,
    );

    // Resize to Phone (390x844) & Tablet (1024x768) cleanly without leaks
    width(390);
    height(844);
    flushAll();
    width(1024);
    height(768);
    flushAll();

    // Skeleton loading state -> preserves status row height and mounts skeletons
    store.sync(
      makeProjection({
        idle: false,
        discovery: false,
        query: '音乐',
        draft: '音乐',
        activeTab: 'video',
        loading: true,
        statusText: '搜索中…',
        videos: [],
      }),
    );
    flushAll();
    expect(h.collectTexts()).toContain('搜索中…');

    // Empty state with active filters shows "重置筛选条件" button
    store.sync(
      makeProjection({
        idle: false,
        discovery: false,
        query: '冷门无结果词',
        draft: '冷门无结果词',
        activeTab: 'video',
        loading: false,
        hasMore: false,
        hasActiveFilters: true,
        filterRows: makeVideoFilters('click', 2),
        emptyText: '没有找到相关视频',
        resetEmptyLabel: '重置筛选条件',
        videos: [],
      }),
    );
    flushAll();
    expect(h.collectTexts()).toContain('没有找到相关视频');
    const emptyResetBtn = h.findA11yNodes((s) => s.label === '重置筛选条件')[0]!;
    expect(h.interactions.dispatchClick([emptyResetBtn])).toBe(true);
    expect(h.intents).toContainEqual({ kind: 'searchAction', op: 'resetFilters' });

    activeApp.unmount();
    activeApp = null;
    h.assertZeroLeaks();
  });

  test('mountSearchPage syncs projection lifecycle and leaves zero nodes or slots on Scope dispose', () => {
    const h = setupHarness(390, 844);
    activeHarness = h;

    const makeAddress = (
      searchData: SearchProjection,
      overrides: Partial<SearchPageAddress> = {},
    ): SearchPageAddress => ({
      w: 390,
      h: 844,
      dpr: 2,
      top: 16,
      bottom: 34,
      mini: 0,
      route: 'search',
      params: {},
      settings: null,
      systemDark: false,
      fullscreen: false,
      reduced: false,
      loading: searchData.loading,
      coarse: true,
      viewportHeight: 844 - searchData.imeHeight,
      failed: false,
      generation: '1',
      chrome: { glassMode: 'liquidPerformance', gpu: true },
      snapshot: {
        searchData,
        empty: false,
        hasGrid: !searchData.idle && searchData.activeTab === 'video',
        next: searchData.hasMore,
        pending: searchData.pending,
        authenticated: true,
        userId: '100',
      },
      ...overrides,
    });

    const addressSig = signal<SearchPageAddress>(
      makeAddress(
        makeProjection({
          idle: true,
          discovery: true,
          history: ['搜索记录A'],
          hot: [{ rank: 1, keyword: '热门1', showName: '热门1' }],
        }),
      ),
    );
    const darkSig = signal(false);
    const reducedSig = signal(false);

    let mountedSync: ((addr: SearchPageAddress) => void) | null = null;

    activeApp = mountLimApp(
      (scope) => {
        const mounted = mountSearchPage(scope, {
          address: addressSig,
          dark: darkSig,
          reduced: reducedSig,
          interactions: h.interactions,
        });
        mountedSync = mounted.sync;
        return mounted.node;
      },
      { viewport: 1, root: h.root },
    );
    flushAll();

    expect(h.collectTexts()).toContain('搜索记录A');
    expect(h.collectTexts()).toContain('热门1');
    expect(h.findA11yNodes((s) => s.label === SEARCH_PLACEHOLDER).length).toBe(1);

    // Sync into results state via mounted.sync()
    const resultsAddr = makeAddress(
      makeProjection({
        idle: false,
        discovery: false,
        query: '测试',
        draft: '测试',
        activeTab: 'video',
        statusText: '3 个结果',
        videos: makeVideos(3),
      }),
      { generation: '2' },
    );
    addressSig(resultsAddr);
    mountedSync!(resultsAddr);
    flushAll();

    expect(h.collectTexts()).toContain('3 个结果');
    expect(h.collectTexts()).toContain('测试搜索视频标题 0');

    // Unmount Scope and assert zero leaked nodes, slots, effects, reactives, pictures, clocks, scrolls, media bindings, or layout observers
    activeApp.unmount();
    activeApp = null;
    h.assertZeroLeaks();
  });
});

// ---------------------------------------------------------------------------
// 6. Wave 3.1-A: IME search action, primary scroll isolation, VideoCard
//    context menu isolation, and Search RetryState (initial / refresh / append)
// ---------------------------------------------------------------------------

const CAP_CLICK_BIT = 1 << 0;
const CAP_CONTEXT_MENU_BIT = 1 << 7;

describe('Wave 3.1-A: Search IME, primary scroll, right-click isolation & RetryState', () => {
  test('wires TextInput imeAction="search" with host IME focus/imeSync/submit/blur round-trip', () => {
    const h = setupHarness(1024, 768);
    activeHarness = h;

    const focusCalls: Array<{
      readonly id: number;
      readonly node: NodeHandle;
      readonly options: TextInputHostFocusOptions;
    }> = [];
    const blurCalls: number[] = [];
    const docs = new Map<number, TextEditingSnapshot>();
    let nextDocId = 1;

    g.__lim_text_input = {
      create() {
        const id = nextDocId++;
        docs.set(id, {
          text: '',
          selectionBase: 0,
          selectionExtent: 0,
          affinity: 'downstream',
          composingStart: null,
          composingEnd: null,
          scrollX: 0,
          canUndo: false,
          canRedo: false,
          revision: 0,
        });
        return id;
      },
      destroy(id) {
        return docs.delete(id);
      },
      value(id) {
        return docs.get(id)!;
      },
      setText(id, text) {
        const prev = docs.get(id)!;
        docs.set(id, {
          ...prev,
          text,
          selectionBase: text.length,
          selectionExtent: text.length,
          composingStart: null,
          composingEnd: null,
          revision: prev.revision + 1,
        });
        return {
          ...EMPTY_TEXT_EDIT_EFFECTS,
          textChanged: prev.text !== text,
          selectionChanged: true,
        };
      },
      setValue(id, text, base, extent, affinity = 'downstream', compStart = null, compEnd = null) {
        const prev = docs.get(id)!;
        docs.set(id, {
          ...prev,
          text,
          selectionBase: base,
          selectionExtent: extent,
          affinity,
          composingStart: compStart,
          composingEnd: compEnd,
          revision: prev.revision + 1,
        });
        return {
          ...EMPTY_TEXT_EDIT_EFFECTS,
          textChanged: prev.text !== text,
          selectionChanged: true,
          composingChanged: true,
        };
      },
      applyImeValue(
        id,
        text,
        base,
        extent,
        affinity = 'downstream',
        compStart = null,
        compEnd = null,
      ) {
        const prev = docs.get(id)!;
        docs.set(id, {
          ...prev,
          text,
          selectionBase: base,
          selectionExtent: extent,
          affinity,
          composingStart: compStart,
          composingEnd: compEnd,
          revision: prev.revision + 1,
        });
        return {
          ...EMPTY_TEXT_EDIT_EFFECTS,
          textChanged: prev.text !== text,
          selectionChanged: true,
          composingChanged: true,
        };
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
      focus(id, node, options) {
        focusCalls.push({ id, node, options });
      },
      blur(id) {
        blurCalls.push(id);
      },
      detach() {},
      notifyProgrammaticSync() {},
    };

    const store = createSearchStore(makeProjection({ idle: true, editing: false }));
    let inputHandle: TextInputInstance | null = null;

    activeApp = mountLimApp(
      (scope) =>
        SearchView(scope, {
          width: () => 1024,
          height: () => 768,
          viewportHeight: () => 768,
          frame: () => makeFrame(1024, 768, 24),
          dark: () => false,
          reduced: () => false,
          store,
          interactions: h.interactions,
          onTextInputController: (ctrl) => {
            inputHandle = ctrl;
          },
        }),
      { viewport: 1, root: h.root },
    );
    flushAll();

    expect(inputHandle).not.toBeNull();
    const controllerId = inputHandle!.controller.id!;
    expect(controllerId).toBeGreaterThan(0);

    // Focusing search TextInput invokes host focus with `search: true` (`imeAction: 'search'`)
    inputHandle!.focus();
    flushAll();
    expect(focusCalls).toHaveLength(1);
    expect(focusCalls[0]!.options.search).toBe(true);
    expect(focusCalls[0]!.options.multiline).toBe(false);

    // Host IME composing sync updates draft and emits editDraft
    docs.set(controllerId, {
      ...docs.get(controllerId)!,
      text: 'mihoyo',
      selectionBase: 6,
      selectionExtent: 6,
      composingStart: 0,
      composingEnd: 6,
      revision: 2,
    });
    expect(dispatchTextInputHostEvent({ kind: 'imeSync', controllerId })).toBe(true);
    flushAll();
    expect(store.draft()).toBe('mihoyo');
    expect(inputHandle!.snapshot().composingStart).toBe(0);
    expect(inputHandle!.snapshot().composingEnd).toBe(6);
    expect(h.intents).toContainEqual({ kind: 'searchAction', op: 'editDraft', text: 'mihoyo' });

    // Host IME submit triggers Search submit intent
    expect(dispatchTextInputHostEvent({ kind: 'submit', controllerId })).toBe(true);
    expect(h.intents).toContainEqual({ kind: 'searchAction', op: 'submit' });

    // Host blur triggers Search blur intent
    expect(dispatchTextInputHostEvent({ kind: 'blur', controllerId })).toBe(true);
    expect(h.intents).toContainEqual({ kind: 'searchAction', op: 'blur' });
    expect(blurCalls).toEqual([]);

    activeApp.unmount();
    activeApp = null;
    h.assertZeroLeaks();
  });

  test('marks only main Search scroll containers as primary and isolates VideoCard context menu capabilities', () => {
    const h = setupHarness(1280, 800);
    activeHarness = h;

    const store = createSearchStore(
      makeProjection({
        idle: true,
        discovery: true,
        editing: true,
        draft: '初音',
        showSuggestions: true,
        suggestions: ['初音未来', '初音 现场'],
        history: ['历史一', '历史二'],
        hot: [{ rank: 1, keyword: '热词', showName: '热词' }],
      }),
    );

    let videoCtrl: VirtualGridController | null = null;
    let listCtrl: VirtualListController | null = null;

    activeApp = mountLimApp(
      (scope) =>
        SearchView(scope, {
          width: () => 1280,
          height: () => 800,
          viewportHeight: () => 800,
          frame: () => makeFrame(1280, 800, 24),
          dark: () => false,
          reduced: () => false,
          store,
          interactions: h.interactions,
          onVideoGridController: (ctrl) => {
            videoCtrl = ctrl;
          },
          onResultsListController: (ctrl) => {
            listCtrl = ctrl;
          },
        }),
      { viewport: 1, root: h.root },
    );
    flushAll();

    // Idle discovery main ScrollView is primary; SuggestionsCard & SearchHistoryCard nested scrolls are NOT!
    const idlePrimaryId = getPrimaryScrollId();
    expect(idlePrimaryId).not.toBeNull();
    expect(h.activeScrolls.size).toBe(3); // idle main + suggestions + history

    // Dismissing SuggestionsCard must NOT alter getPrimaryScrollId()
    store.dismissSuggestions();
    flushAll();
    expect(getPrimaryScrollId()).toBe(idlePrimaryId);

    // Switch to video results -> VirtualGrid becomes primary; opening FilterPanel horizontal rails must NOT hijack it!
    const mixedVideos: readonly FeedCardProjection[] = [
      { ...makeVideos(2)[0]!, canOpenMenu: true },
      { ...makeVideos(2)[1]!, canOpenMenu: false },
    ];
    store.sync(
      makeProjection({
        idle: false,
        discovery: false,
        query: '测试',
        draft: '测试',
        activeTab: 'video',
        filtersOpen: false,
        filterRows: makeVideoFilters(),
        videos: mixedVideos,
        hasMore: true,
      }),
    );
    flushAll();

    const videoPrimaryId = videoCtrl!.nativeController()!.id!;
    expect(getPrimaryScrollId()).toBe(videoPrimaryId);

    store.toggleFilters(true);
    flushAll();
    expect(getPrimaryScrollId()).toBe(videoPrimaryId);

    // Verify VideoCard context menu capability isolation on Search video results
    const vid0Node = h.findA11yNodes((s) => s.label === '测试搜索视频标题 0')[0]!;
    const vid1Node = h.findA11yNodes((s) => s.label === '测试搜索视频标题 1')[0]!;
    const author0Node = h.findA11yNodes((s) => s.label === '测试UP主0')[0]!;

    expect(((h.activeCapabilities.get(vid0Node) ?? 0) & CAP_CLICK_BIT) !== 0).toBe(true);
    expect(((h.activeCapabilities.get(vid0Node) ?? 0) & CAP_CONTEXT_MENU_BIT) !== 0).toBe(true);
    expect(((h.activeCapabilities.get(vid1Node) ?? 0) & CAP_CONTEXT_MENU_BIT) !== 0).toBe(false);
    expect(((h.activeCapabilities.get(author0Node) ?? 0) & CAP_CONTEXT_MENU_BIT) !== 0).toBe(false);

    // Primary click on vid0 -> openResult ONLY; right click on vid1 -> ignored
    h.intents.length = 0;
    expect(h.interactions.dispatchClick([vid0Node])).toBe(true);
    expect(h.intents).toEqual([{ kind: 'searchAction', op: 'openResult', index: 0 }]);

    h.intents.length = 0;
    expect(
      h.interactions.dispatchClick([vid1Node], {
        pointerId: 1,
        device: 'mouse',
        phase: 'up',
        viewportPos: [100, 200],
        downPos: [100, 200],
        localPos: [10, 10],
        timestampSecs: 1,
        shift: false,
        secondary: true,
      }),
    ).toBe(false);
    expect(h.intents).toEqual([]);

    // Switch to user tab -> VirtualList becomes primary; SearchUserCard & follow button have NO CAP_CONTEXT_MENU
    store.sync(
      makeProjection({
        idle: false,
        discovery: false,
        query: '测试',
        draft: '测试',
        activeTab: 'user',
        users: makeUsers(2),
        hasMore: false,
      }),
    );
    flushAll();
    const userPrimaryId = listCtrl!.nativeController()!.id!;
    expect(getPrimaryScrollId()).toBe(userPrimaryId);

    const userCard = h.findA11yNodes((s) => s.label === '创作者 0')[0]!;
    const followBtn = h.findA11yNodes((s) => s.label === '关注 创作者 0')[0]!;
    expect(((h.activeCapabilities.get(userCard) ?? 0) & CAP_CONTEXT_MENU_BIT) !== 0).toBe(false);
    expect(((h.activeCapabilities.get(followBtn) ?? 0) & CAP_CONTEXT_MENU_BIT) !== 0).toBe(false);

    activeApp.unmount();
    activeApp = null;
    expect(getPrimaryScrollId()).toBeNull();
    h.assertZeroLeaks();
  });

  test('renders RetryState on Search initial/refresh/append failures across VirtualGrid & VirtualList, suppresses EmptyState & end footer, and emits typed retry intents', () => {
    const h = setupHarness(1280, 800);
    activeHarness = h;

    const makeAddress = (
      searchData: SearchProjection,
      loadFailure: LoadFailure | null = null,
    ): SearchPageAddress => ({
      w: 1280,
      h: 800,
      dpr: 2,
      top: 16,
      bottom: 24,
      mini: 0,
      route: 'search',
      params: {},
      settings: null,
      systemDark: false,
      fullscreen: false,
      reduced: false,
      loading: searchData.loading,
      coarse: false,
      viewportHeight: 800,
      failed: loadFailure !== null,
      loadFailure,
      generation: '1',
      chrome: { glassMode: 'liquid', gpu: true },
      snapshot: {
        searchData,
        empty: false,
        hasGrid: !searchData.idle && searchData.activeTab === 'video',
        next: searchData.hasMore,
        pending: searchData.pending,
        authenticated: true,
        userId: '100',
      },
    });

    // 1) Initial search failure: MUST show RetryState and suppress "没有找到相关视频" EmptyState!
    const addressSig = signal<SearchPageAddress>(
      makeAddress(
        makeProjection({
          idle: false,
          discovery: false,
          query: '量子力学',
          draft: '量子力学',
          activeTab: 'video',
          loading: false,
          hasMore: false,
          hasActiveFilters: true,
          filterRows: makeVideoFilters('click', 1),
          emptyText: '没有找到相关视频',
          resetEmptyLabel: '重置筛选条件',
          videos: [],
        }),
        { phase: 'initial', message: '搜索接口请求失败', retryable: true },
      ),
    );
    const darkSig = signal(false);
    const reducedSig = signal(false);
    let mountedSync: ((addr: SearchPageAddress) => void) | null = null;

    activeApp = mountLimApp(
      (scope) => {
        const mounted = mountSearchPage(scope, {
          address: addressSig,
          dark: darkSig,
          reduced: reducedSig,
          interactions: h.interactions,
        });
        mountedSync = mounted.sync;
        return mounted.node;
      },
      { viewport: 1, root: h.root },
    );
    flushAll();

    expect(h.collectTexts()).toContain('加载失败');
    expect(h.collectTexts()).toContain('搜索接口请求失败');
    expect(h.collectTexts()).not.toContain('没有找到相关视频');
    expect(h.findA11yNodes((s) => s.label === '重置筛选条件')).toHaveLength(0);

    const initialRetryBtn = h.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '重试',
    )[0]!;
    h.intents.length = 0;
    expect(h.interactions.dispatchClick([initialRetryBtn])).toBe(true);
    expect(h.intents).toEqual([{ kind: 'retry', phase: 'initial' }]);

    // 2) Refresh failure: shows refresh banner above existing video results
    const refreshAddr = makeAddress(
      makeProjection({
        idle: false,
        discovery: false,
        query: '量子力学',
        draft: '量子力学',
        activeTab: 'video',
        loading: false,
        hasMore: true,
        statusText: '4 个结果',
        videos: makeVideos(4),
      }),
      { phase: 'refresh', message: '刷新搜索结果超时', retryable: true },
    );
    addressSig(refreshAddr);
    mountedSync!(refreshAddr);
    flushAll();

    expect(h.collectTexts()).toContain('刷新失败');
    expect(h.collectTexts()).toContain('刷新搜索结果超时');
    expect(h.collectTexts()).toContain('测试搜索视频标题 0');
    const refreshRetryBtn = h.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '重试',
    )[0]!;
    h.intents.length = 0;
    expect(h.interactions.dispatchClick([refreshRetryBtn])).toBe(true);
    expect(h.intents).toEqual([{ kind: 'retry', phase: 'refresh' }]);

    // 3) Append failure on VirtualGrid (video tab): shows footer RetryState & suppresses SEARCH_END_TEXT
    const videoAppendAddr = makeAddress(
      makeProjection({
        idle: false,
        discovery: false,
        query: '量子力学',
        draft: '量子力学',
        activeTab: 'video',
        loading: false,
        hasMore: false,
        statusText: '4 个结果',
        videos: makeVideos(4),
      }),
      { phase: 'append', message: '加载更多视频失败', retryable: true },
    );
    addressSig(videoAppendAddr);
    mountedSync!(videoAppendAddr);
    flushAll();

    expect(h.collectTexts()).toContain('加载更多失败');
    expect(h.collectTexts()).toContain('加载更多视频失败');
    expect(h.collectTexts()).not.toContain(SEARCH_END_TEXT);
    const videoAppendRetryBtn = h.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '重试',
    )[0]!;
    h.intents.length = 0;
    expect(h.interactions.dispatchClick([videoAppendRetryBtn])).toBe(true);
    expect(h.intents).toEqual([{ kind: 'retry', phase: 'append' }]);

    // 4) Append failure on VirtualList (user tab): shows footer RetryState & suppresses SEARCH_END_TEXT
    const userAppendAddr = makeAddress(
      makeProjection({
        idle: false,
        discovery: false,
        query: '量子力学',
        draft: '量子力学',
        activeTab: 'user',
        loading: false,
        hasMore: false,
        statusText: '2 位 UP 主',
        users: makeUsers(2),
      }),
      { phase: 'append', message: '加载更多 UP 主失败', retryable: true },
    );
    addressSig(userAppendAddr);
    mountedSync!(userAppendAddr);
    flushAll();

    expect(h.collectTexts()).toContain('加载更多失败');
    expect(h.collectTexts()).toContain('加载更多 UP 主失败');
    expect(h.collectTexts()).not.toContain(SEARCH_END_TEXT);
    const userAppendRetryBtn = h.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '重试',
    )[0]!;
    h.intents.length = 0;
    expect(h.interactions.dispatchClick([userAppendRetryBtn])).toBe(true);
    expect(h.intents).toEqual([{ kind: 'retry', phase: 'append' }]);

    // 5) Clearing loadFailure removes RetryState and restores SEARCH_END_TEXT cleanly
    const healthyAddr = makeAddress(
      makeProjection({
        idle: false,
        discovery: false,
        query: '量子力学',
        draft: '量子力学',
        activeTab: 'user',
        loading: false,
        hasMore: false,
        statusText: '2 位 UP 主',
        users: makeUsers(2),
      }),
      null,
    );
    addressSig(healthyAddr);
    mountedSync!(healthyAddr);
    flushAll();
    expect(h.collectTexts()).not.toContain('加载更多失败');
    expect(h.collectTexts()).toContain(SEARCH_END_TEXT);

    // Store guard: loadMore refuses to auto-swallow append failure
    const storeIntents: UiIntent[] = [];
    const guardedStore = createSearchStore(
      makeProjection({
        idle: false,
        activeTab: 'video',
        loading: false,
        hasMore: true,
        videos: makeVideos(2),
      }),
      (intent) => storeIntents.push(intent),
      { phase: 'append', message: '网络断开', retryable: true },
    );
    guardedStore.loadMore();
    expect(storeIntents).toEqual([]);
    guardedStore.retry('append');
    expect(storeIntents).toEqual([{ kind: 'retry', phase: 'append' }]);

    activeApp.unmount();
    activeApp = null;
    h.assertZeroLeaks();
  });
});
