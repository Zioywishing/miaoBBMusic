import { flushMockMappings } from '../../native/motionMapping';
import { afterEach, describe, expect, spyOn, test } from 'bun:test';
import {
  batch,
  Show,
  createSlot,
  flushAll,
  flushDeferredDisposals,
  mountLimApp,
  signal,
  type MountedLimApp,
} from '@lim/signals-runtime';
import {
  ClipScope,
  DrawOpKind,
  FilterNodeKind,
  NodeShapeKind,
  SlotKind,
  TileMode,
  type Dim,
  type ImageHandle,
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
import { createTsOverlayStore } from '../../stores/overlay';
import type {
  GlassSurfaceMode,
  TextInputInstance,
  VirtualGridController,
  VirtualListController,
} from '../../components';
import type { LoadFailure } from '../../contracts/loadFailure';
import type { FeedCardProjection } from '../../contracts/feed';
import type { PageFrame } from '../../contracts/page';
import type {
  SearchDirectJumpProjection,
  SearchFilterRowProjection,
  SearchLiveItemProjection,
  SearchPgcItemProjection,
  SearchProjection,
  SearchTabId,
  SearchUserItemProjection,
} from '../../contracts/search';
import type { LimLiquidGlassGlobal } from '../../native/glass';
import type { SearchGlassFlightSlots, SearchGlassFlightSpec } from '../../domain/searchFlight';
import * as flights from '../../domain/searchFlight';
import { observedLayoutCount, syncObservedLayouts } from '../../native/layoutMeasure';
import type { LimMediaImageGlobal } from '../../native/mediaImage';
import {
  clearMotionSettledListeners,
  resetMockTweens,
  stepMockTweens,
  type LimMotionGlobal,
} from '../../native/motion';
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
import { NavigationBar } from '../../layouts/NavigationBar';
import { SearchTransitionOverlay } from '../../layouts/SearchTransitionOverlay';
import { createChromeStore } from '../../stores/chrome';
import {
  DEFAULT_SEARCH_PROJECTION,
  DEFAULT_SEARCH_TABS,
  SEARCH_USER_FOLLOW_BUSY_TEXT,
  computeSearchIdlePadding,
  createSearchStore,
  formatSearchDirectJump,
  formatSearchLive,
  formatSearchPgc,
  formatSearchUser,
} from '../../stores/search';
import { DARK_PALETTE, LIGHT_PALETTE, color4f, edgeMargin } from '../../theme/tokens';
import {
  computeSearchResultGridMetrics,
  computeSearchVideoGridMetrics,
  estimateSearchLiveRowHeight,
  estimateSearchPgcRowHeight,
  estimateSearchUserRowHeight,
} from './resultCards';
import { SEARCH_MAGNIFIER_SVG } from '../../components/SearchMagnifier';
import {
  SEARCH_BAR_BACK_OFFSET_X,
  SEARCH_BAR_FONT_SIZE,
  SEARCH_BAR_IDLE_HEIGHT,
  SEARCH_BAR_MAX_WIDTH,
  SEARCH_BAR_RESULTS_HEIGHT,
  SEARCH_END_TEXT,
  SEARCH_HISTORY_CLEAR,
  SEARCH_HISTORY_HEADING,
  SEARCH_HOT_HEADING,
  SEARCH_PLACEHOLDER,
  SearchView,
  computeSearchBarPillWidth,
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

function makeFrame(width: number, height: number, topInset = 16): PageFrame {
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
    fans: (i + 1) * 15_000,
    videos: 40 + i,
    isLive: i === 0,
    following: i === 1,
    followPending: false,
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
    seasonTypeName: '番剧',
    pubtime: 1_735_689_600, // 2025-01-01T00:00:00Z
    areas: '日本',
    styles: ['奇幻', '冒险', '热血'],
    indexShow: i === 0 ? `全 ${12 + i} 话` : '',
    epCount: 12 + i,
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
    online: i % 2 === 0 ? 18_000 : 0,
    cateName: '音乐电台',
  }));
}

function makeProjection(overrides: Partial<SearchProjection> = {}): SearchProjection {
  const activeTab: SearchTabId = overrides.activeTab ?? 'video';
  const query = overrides.query ?? '';
  const resultTab = overrides.resultTab ?? (query.trim().length > 0 ? activeTab : '');
  return {
    ...DEFAULT_SEARCH_PROJECTION,
    tabs: DEFAULT_SEARCH_TABS.map((t) => ({ ...t, active: t.id === activeTab })),
    ...overrides,
    activeTab,
    resultTab,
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
  findDrawText(
    text: string,
    node?: NodeHandle,
  ): Extract<NativePictureCmd, { op: 'drawText' }> | undefined;
  findDrawTextFontSize(text: string, node?: NodeHandle): number | undefined;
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

  function findDrawText(targetText: string, node: NodeHandle = root) {
    for (const h of walkSubtree(node)) {
      const visual = mock.getNodeVisual(h);
      if (!visual?.content) continue;
      for (const op of visual.content) {
        if (op.op !== 'picture') continue;
        const cmds = pictureCommands.get(op.handle as PictureHandle);
        if (!cmds) continue;
        for (const cmd of cmds) {
          if (cmd.op === 'drawText' && cmd.text === targetText) {
            return cmd;
          }
        }
      }
    }
    return undefined;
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
    clearMotionSettledListeners();
    resetMockTweens();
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
    findDrawText,
    findDrawTextFontSize: (text, node) => findDrawText(text, node)?.fontSize,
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
// 1. Store, Formatting, Single-Source Editing & Layout Math Tests
// ---------------------------------------------------------------------------

describe('SearchStore, TS formatting & layout math', () => {
  test('computeSearchIdlePadding matches Rust idle_padding and shifts up under IME', () => {
    expect(computeSearchIdlePadding(400, 56)).toBe(0);
    expect(computeSearchIdlePadding(844, 16)).toBeCloseTo(186.56, 2);
    expect(computeSearchIdlePadding(524, 16)).toBeCloseTo(109.76, 2);
    expect(computeSearchIdlePadding(380, 44)).toBe(0);
  });

  test('responsive grid math aligns with src/tiles.rs (2/4/5) and src/search_ui.rs', () => {
    expect(computeSearchVideoGridMetrics(390, 358).columns).toBe(2);
    expect(computeSearchVideoGridMetrics(1024, 892).columns).toBe(4);
    expect(computeSearchVideoGridMetrics(1440, 1284).columns).toBe(5);

    expect(computeSearchResultGridMetrics('user', 719, 679).columns).toBe(1);
    expect(computeSearchResultGridMetrics('user', 720, 680).columns).toBe(2);

    expect(computeSearchResultGridMetrics('bangumi', 680, 648).columns).toBe(1);
    expect(computeSearchResultGridMetrics('bangumi', 750, 710).columns).toBe(2);
    expect(computeSearchResultGridMetrics('ft', 751, 657).columns).toBe(1);
    expect(computeSearchResultGridMetrics('bangumi', 1440, 1284).columns).toBe(2);

    expect(computeSearchResultGridMetrics('live', 600, 568).columns).toBe(1);
    const desktopLive = computeSearchResultGridMetrics('live', 1280, 1186);
    expect(desktopLive.columns).toBe(4);
    expect(desktopLive.cardWidth).toBeCloseTo(283, 1);

    expect(estimateSearchUserRowHeight(390)).toBeGreaterThan(80);
    expect(estimateSearchPgcRowHeight(makePgc(2).map(formatSearchPgc), 340, 1024)).toBeGreaterThan(
      120,
    );
    expect(estimateSearchLiveRowHeight(283, 1280)).toBeGreaterThan(180);
  });

  test('formats directJump, users, pgc, live, and tab copy cleanly in TS', () => {
    const videoJump = formatSearchDirectJump({
      kind: 'video',
      targetId: 'BV1xx411c7mD',
      displayHost: '',
      displayPath: '',
      part: 3,
      startSecs: 125,
      direct: true,
    });
    expect(videoJump.title).toBe('打开视频 BV1xx411c7mD（P3 · 跳至 02:05）');
    expect(videoJump.meta).toBe('P3 · 跳至 02:05');
    expect(videoJump.badge).toBe('Enter 直达');
    expect(videoJump.buttonLabel).toBe('打开视频');

    const barePgcJump = formatSearchDirectJump({
      kind: 'pgc',
      targetId: 'ss5001',
      displayHost: '',
      displayPath: '',
      part: null,
      startSecs: 3723,
      direct: false,
    });
    expect(barePgcJump.title).toBe('打开剧集 ss5001（跳至 1:02:03）');
    expect(barePgcJump.badge).toBe('点击直达');
    expect(barePgcJump.buttonLabel).toBe('打开剧集');

    const liveJump = formatSearchDirectJump({
      kind: 'live',
      targetId: '7777',
      displayHost: '',
      displayPath: '',
      part: null,
      startSecs: null,
      direct: true,
    });
    expect(liveJump.title).toBe('进入直播间 7777');
    expect(liveJump.buttonLabel).toBe('进入直播间');

    const shortBusy = formatSearchDirectJump(
      {
        kind: 'short',
        targetId: '',
        displayHost: 'b23.tv',
        displayPath: '/abc',
        part: null,
        startSecs: null,
        direct: true,
      },
      { busy: true, error: null },
    );
    expect(shortBusy.title).toBe('正在解析 B 站短链…');
    expect(shortBusy.badge).toBe('解析中');
    expect(shortBusy.buttonLabel).toBe('解析中');

    const shortReady = formatSearchDirectJump(
      {
        kind: 'short',
        targetId: '',
        displayHost: 'b23.tv',
        displayPath: '/abc',
        part: null,
        startSecs: null,
        direct: true,
      },
      { busy: false, error: null },
    );
    expect(shortReady.title).toBe('解析并打开 B 站短链 b23.tv/abc');
    expect(shortReady.meta).toBe('b23.tv/abc');
    expect(shortReady.badge).toBe('Enter 直达');

    const userView = formatSearchUser(makeUsers(2)[0]!);
    expect(userView.fansLabel).toBe('1.5万 粉丝');
    expect(userView.videosLabel).toBe('40 视频');
    expect(userView.followOffLabel).toBe('关注');
    expect(userView.followOnLabel).toBe('已关注');
    expect(userView.followLabel).toBe('关注');
    expect(userView.busyText).toBe(SEARCH_USER_FOLLOW_BUSY_TEXT);
    expect(formatSearchUser(makeUsers(2)[1]!).bioText).toBe('暂无简介');

    const pgc0 = formatSearchPgc(makePgc(2)[0]!);
    expect(pgc0.meta).toBe('番剧 · 2025 · 日本 · 奇幻/冒险');
    expect(pgc0.indexShowText).toBe('全 12 话');
    expect(pgc0.scoreValue).toBe('9.8');
    expect(pgc0.scoreLabel).toBe('9.8分');
    expect(pgc0.badgeLabel).toBe('独家');
    const pgc1 = formatSearchPgc(makePgc(2)[1]!);
    expect(pgc1.indexShowText).toBe('共 13 集');

    const live0 = formatSearchLive(makeLive(2)[0]!);
    expect(live0.statusLabel).toBe('直播中');
    expect(live0.onlineLabel).toBe('1.8万人气');
    const live1 = formatSearchLive(makeLive(2)[1]!);
    expect(live1.statusLabel).toBe('未开播');
    expect(live1.onlineLabel).toBe('');
  });

  test('pure TS filter disclosure, single-source draft authority, suggestVisible DI & reset()', () => {
    const intents: UiIntent[] = [];
    const hostSuggestOpen = signal(true);
    const store = createSearchStore(
      {
        emitIntent: (intent) => intents.push(intent),
        suggestVisible: (gen) => hostSuggestOpen() && gen >= 1,
      },
      makeProjection({
        query: '初音',
        draft: '初音',
        activeTab: 'video',
        routeFilterOpen: false,
        hasActiveFilters: false,
        filterRows: makeVideoFilters('totalrank', 0),
        total: 42,
        videos: makeVideos(2),
      }),
    );

    expect(store.statusText()).toBe('42 个结果');
    expect(store.filtersOpen()).toBe(false);

    // Pure TS toggleFilters emits ZERO intents
    store.toggleFilters();
    expect(store.filtersOpen()).toBe(true);
    expect(intents).toEqual([]);

    // User manually collapses even when route activates non-default filters -> stays collapsed on same tab/query
    store.toggleFilters(false);
    expect(store.filtersOpen()).toBe(false);
    store.sync(
      makeProjection({
        query: '初音',
        draft: '初音',
        activeTab: 'video',
        routeFilterOpen: true,
        hasActiveFilters: true,
        filterRows: makeVideoFilters('click', 1),
        total: 10,
        videos: makeVideos(2),
      }),
    );
    expect(store.filtersOpen()).toBe(false);
    expect(intents).toEqual([]);

    // Switching tab resets manual filter override -> stays collapsed when routeFilterOpen is false
    // even if active filters exist (C1-05: matches 0.4.0 src/search_ui.rs `view.open`)
    store.sync(
      makeProjection({
        query: '初音',
        draft: '初音',
        activeTab: 'user',
        routeFilterOpen: false,
        hasActiveFilters: true,
        filterRows: makeUserFilters(),
        total: 2,
        users: makeUsers(2),
      }),
    );
    expect(store.filtersOpen()).toBe(false);
    expect(store.emptyText()).toBe('当前筛选条件下没有找到相关 UP 主');
    expect(store.statusText()).toBe('2 位 UP 主');

    // Explicit routeFilterOpen: true expands filter panel when manual override is unset
    store.sync(
      makeProjection({
        query: '初音',
        draft: '初音',
        activeTab: 'video',
        routeFilterOpen: true,
        hasActiveFilters: false,
        filterRows: makeVideoFilters('totalrank', 0),
        total: 2,
        videos: makeVideos(2),
      }),
    );
    expect(store.filtersOpen()).toBe(true);

    // Single-source draft authority: editing locally is NEVER overwritten by redraws with unchanged query
    store.focus();
    expect(intents).toEqual([]); // pure TS focus
    store.setDraft('初音未来 live');
    expect(store.draft()).toBe('初音未来 live');
    expect(intents).toEqual([
      { kind: 'searchAction', op: 'syncQueryForSuggest', query: '初音未来 live' },
    ]);

    // Redraw with stale projection.draft === '初音' and same query === '初音' MUST NOT clobber draft
    store.sync(
      makeProjection({
        query: '初音',
        draft: '初音',
        activeTab: 'user',
        suggestions: ['初音未来 live 2025'],
        users: makeUsers(2),
      }),
      null,
      '2',
    );
    expect(store.draft()).toBe('初音未来 live');
    expect(store.editing()).toBe(true);
    expect(store.showSuggestions()).toBe(true);

    // suggestVisible gate controls showSuggestions reactively
    hostSuggestOpen(false);
    expect(store.showSuggestions()).toBe(false);
    hostSuggestOpen(true);
    expect(store.showSuggestions()).toBe(true);

    // Pure TS dismissSuggestions emits 0 intents, persists across redraws, and clears on focus/setDraft
    intents.length = 0;
    store.dismissSuggestions();
    expect(store.showSuggestions()).toBe(false);
    expect(intents).toEqual([]);
    store.sync(
      makeProjection({
        query: '初音',
        draft: '初音',
        activeTab: 'user',
        suggestions: ['初音未来 live 2025'],
        users: makeUsers(2),
      }),
      null,
      '2',
    );
    expect(store.showSuggestions()).toBe(false);
    store.focus();
    expect(store.showSuggestions()).toBe(true);

    // Route query change updates draft cleanly and resets manual filter disclosure
    store.sync(
      makeProjection({
        query: '新查询词',
        draft: '新查询词',
        activeTab: 'video',
        filterRows: makeVideoFilters('totalrank', 0),
        videos: makeVideos(1),
      }),
      null,
      '3',
    );
    expect(store.draft()).toBe('新查询词');
    expect(store.filtersOpen()).toBe(false);

    // submit() sends current draft; submit(override) sends explicit query
    intents.length = 0;
    store.submit();
    store.submit('自定义词');
    expect(intents).toEqual([
      { kind: 'searchAction', op: 'submit', query: '新查询词', acceptSuggestion: false },
      { kind: 'searchAction', op: 'submit', query: '自定义词', acceptSuggestion: false },
    ]);

    // reset() clears everything back to clean defaults
    store.reset();
    expect(store.idle()).toBe(true);
    expect(store.query()).toBe('');
    expect(store.draft()).toBe('');
    expect(store.editing()).toBe(false);
    expect(store.filtersOpen()).toBe(false);
    expect(store.suggestionsDismissed()).toBe(false);
    expect(store.videos()).toEqual([]);
  });

  test('C1-02 / C1-04 / C2-04: TS derives modes & tab gating, syncDraftFromHost emits 0 intents, and dismissed suggestions never submit hidden item', () => {
    const intents: UiIntent[] = [];
    const store = createSearchStore(
      { emitIntent: (i) => intents.push(i) },
      makeProjection({
        query: '初音',
        draft: '初音',
        activeTab: 'user',
        resultTab: 'video',
        videos: makeVideos(2),
        users: makeUsers(2),
      }),
    );

    // Tab mismatch hides stale resultTab items in TS until resultTab matches activeTab
    expect(store.idle()).toBe(false);
    expect(store.videos()).toEqual([]);
    expect(store.users()).toEqual([]);
    expect(store.currentResultCount()).toBe(0);

    store.sync(
      makeProjection({
        query: '初音',
        draft: '初音',
        activeTab: 'user',
        resultTab: 'user',
        users: makeUsers(2),
      }),
    );
    expect(store.users()).toHaveLength(2);
    expect(store.currentResultCount()).toBe(2);

    // C2-04: active suggestion visible -> submit emits acceptSuggestion: true
    store.sync(makeProjection({ query: '', draft: '', editing: true }));
    store.setDraft('初音');
    store.sync(
      makeProjection({
        query: '',
        draft: '初音',
        editing: true,
        suggestions: ['初音未来', '初音 现场'],
        activeSuggestion: 1,
      }),
    );
    expect(store.showSuggestions()).toBe(true);
    expect(store.activeSuggestion()).toBe(1);
    intents.length = 0;
    store.submit();
    store.submit('手动词');
    expect(intents).toEqual([
      { kind: 'searchAction', op: 'submit', query: '初音', acceptSuggestion: true },
      { kind: 'searchAction', op: 'submit', query: '手动词', acceptSuggestion: false },
    ]);

    // C2-04: dismissing suggestions clears activeSuggestion to null even across stale redraws,
    // and pressing Enter (submit) MUST emit acceptSuggestion: false
    store.setDraft('初音');
    intents.length = 0;
    store.dismissSuggestions();
    expect(store.showSuggestions()).toBe(false);
    expect(store.activeSuggestion()).toBeNull();
    store.sync(
      makeProjection({
        query: '',
        draft: '初音',
        editing: true,
        suggestions: ['初音未来', '初音 现场'],
        activeSuggestion: 1,
      }),
    );
    expect(store.activeSuggestion()).toBeNull();
    expect(store.showSuggestions()).toBe(false);
    store.submit();
    expect(intents).toEqual([
      { kind: 'searchAction', op: 'submit', query: '初音', acceptSuggestion: false },
    ]);

    // C1-04: syncDraftFromHost updates local draft & reopens suggestions with ZERO intents
    intents.length = 0;
    store.syncDraftFromHost('宿主键盘同步词');
    expect(store.draft()).toBe('宿主键盘同步词');
    expect(store.suggestionsDismissed()).toBe(false);
    expect(intents).toEqual([]);
  });

  test('store covers all semantic actions and optimistic follow reconciliation + rollback', () => {
    const intents: UiIntent[] = [];
    const overlay = createTsOverlayStore((intent) => intents.push(intent));
    const store = createSearchStore(
      { emitIntent: (intent) => intents.push(intent), overlay, queueVisible: () => true },
      makeProjection({
        query: '初音',
        draft: '初音',
        activeTab: 'user',
        filterRows: makeUserFilters(),
        users: makeUsers(2),
        videos: makeVideos(2),
        hasMore: true,
        history: ['旧词'],
      }),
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
        query: '初音',
        activeTab: 'user',
        users: [{ ...makeUsers(2)[0]!, following: false, followPending: true }, makeUsers(2)[1]!],
      }),
    );
    expect(store.users()[0]!.following).toBe(true);
    expect(store.optimisticFollowCount()).toBe(1);

    // Server resolves with failure rollback (followPending: false, following: false) -> reconciles
    store.sync(
      makeProjection({
        query: '初音',
        activeTab: 'user',
        users: [{ ...makeUsers(2)[0]!, following: false, followPending: false }, makeUsers(2)[1]!],
      }),
    );
    expect(store.users()[0]!.following).toBe(false);
    expect(store.users()[0]!.followLabel).toBe('关注');
    expect(store.optimisticFollowCount()).toBe(0);

    // Semantic actions emit slimmed SearchActionIntent payloads (zero pure-UI round-trips)
    intents.length = 0;
    store.setDraft('VOCALOID');
    store.focus();
    store.blur();
    store.submit();
    store.clearInput(); // results page -> replaces back to idle search
    store.cancel();
    store.selectTab('video');
    store.applyFilter('order', 'fans');
    store.resetFilters();
    store.selectKeyword('现场');
    store.dismissSuggestions();
    store.openDirectJump('BV1xx411c7mD');
    store.searchAsKeyword();
    store.openResult(1);
    store.openResultAuthor('2000');
    store.openResultMenu(1, [10, 20, 100, 40]);
    store.loadMore(); // hasMore is false after sync -> guarded

    expect(intents).toEqual([
      { kind: 'searchAction', op: 'syncQueryForSuggest', query: 'VOCALOID' },
      { kind: 'searchAction', op: 'submit', query: 'VOCALOID', acceptSuggestion: false },
      { kind: 'replace', route: 'search' },
      { kind: 'searchAction', op: 'cancel' },
      { kind: 'searchAction', op: 'selectTab', tab: 'video' },
      { kind: 'searchAction', op: 'applyFilter', key: 'order', value: 'fans' },
      { kind: 'searchAction', op: 'resetFilters' },
      { kind: 'searchAction', op: 'selectKeyword', keyword: '现场' },
      { kind: 'searchAction', op: 'openDirectJump', query: 'BV1xx411c7mD' },
      { kind: 'searchAction', op: 'searchAsKeyword' },
      { kind: 'searchAction', op: 'openResult', index: 1 },
      { kind: 'searchAction', op: 'openResultAuthor', mid: '2000' },
    ]);

    // A4: openResultMenu on video tab opens pure-TS overlay menu and emits queryCardFacts
    store.sync(
      makeProjection({ query: '初音', draft: '初音', activeTab: 'video', videos: makeVideos(2) }),
    );
    intents.length = 0;
    store.openResultMenu(1, [10, 20, 100, 40]);
    expect(overlay.activeKind()).toBe('menu');
    expect(intents.filter((i) => i.kind === 'searchAction')).toEqual([
      { kind: 'searchAction', op: 'queryCardFacts', videoId: 'BV1test000001' },
    ]);
    overlay.dismiss(true);
  });

  test('handles long Chinese queries (120+ chars), clamps overlong inputs, and reconciles TOO_LONG without throwing', () => {
    const intents: UiIntent[] = [];
    const store = createSearchStore(
      makeProjection({ draft: '原词', editing: true, suggestions: ['联想'] }),
      (intent) => intents.push(intent),
    );

    const cjk120 = '搜'.repeat(120);
    store.setDraft(cjk120);
    store.selectKeyword(cjk120);
    store.removeHistory(cjk120);
    expect(store.draft()).toBe(cjk120);
    expect(intents).toEqual([
      { kind: 'searchAction', op: 'syncQueryForSuggest', query: cjk120 },
      { kind: 'searchAction', op: 'selectKeyword', keyword: cjk120 },
      { kind: 'searchAction', op: 'removeHistory', keyword: cjk120 },
    ]);

    intents.length = 0;
    expect(() => store.setDraft('草'.repeat(1200))).not.toThrow();
    expect(() => store.selectKeyword('词'.repeat(600))).not.toThrow();
    expect(store.draft()).toBe('草'.repeat(UI_INTENT_LIMITS.editDraft));
    expect(intents).toEqual([
      {
        kind: 'searchAction',
        op: 'syncQueryForSuggest',
        query: '草'.repeat(UI_INTENT_LIMITS.editDraft),
      },
      {
        kind: 'searchAction',
        op: 'selectKeyword',
        keyword: '词'.repeat(UI_INTENT_LIMITS.searchKeyword),
      },
    ]);

    const bridgeCalls: UiIntent[] = [];
    const guardedStore = createSearchStore(
      makeProjection({ draft: '初始' }),
      (intent): UiIntentEmitResult => {
        bridgeCalls.push(intent);
        if (
          intent.kind === 'searchAction' &&
          intent.op === 'syncQueryForSuggest' &&
          intent.query.length > 8
        ) {
          return { ok: false, code: 'TOO_LONG', field: 'query', maxChars: 8 };
        }
        return { ok: true };
      },
    );
    expect(() => guardedStore.setDraft('一二三四五六七八九十')).not.toThrow();
    expect(guardedStore.draft()).toBe('一二三四五六七八');
    expect(bridgeCalls).toEqual([
      { kind: 'searchAction', op: 'syncQueryForSuggest', query: '一二三四五六七八九十' },
      { kind: 'searchAction', op: 'syncQueryForSuggest', query: '一二三四五六七八' },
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

    // Search bar idle height = 52dp, centered max width <= 640dp (0.4.0 baseline)
    expect(SEARCH_BAR_MAX_WIDTH).toBe(640);
    expect(SEARCH_BAR_FONT_SIZE).toBe(16);
    expect(SEARCH_BAR_BACK_OFFSET_X).toBe(-6);
    expect(computeSearchBarPillWidth(120, true)).toBe(56);
    expect(computeSearchBarPillWidth(120, false)).toBe(76);
    expect(computeSearchBarPillWidth(40, true)).toBe(1);
    const barWrapper = h.mock.core.engine.children(pageRoot)[0]!;
    const barWrapperStyle = h.mock.getNodeStyle(barWrapper) as TaffyStyle;
    const expectedIdlePad = 24 + computeSearchIdlePadding(768, 24);
    expect(lpLength(barWrapperStyle.padding?.top)).toBeCloseTo(expectedIdlePad, 1);

    const barRow = h.mock.core.engine.children(barWrapper)[0]!;
    const barRowStyle = h.mock.getNodeStyle(barRow) as TaffyStyle;
    expect(dimLength(barRowStyle.size?.height)).toBe(SEARCH_BAR_IDLE_HEIGHT);
    expect(dimLength(barRowStyle.size?.width)).toBe(SEARCH_BAR_MAX_WIDTH);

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

    // TextInput controller focus (pure TS, 0 focus intent), IME composing -> syncQueryForSuggest, submit, clear
    expect(inputHandle).not.toBeNull();
    h.intents.length = 0;
    inputHandle!.focus();
    flushAll();
    expect(store.editing()).toBe(true);
    expect(h.intents).toEqual([]);

    const imeFx = inputHandle!.applyIme('nihao', 5, 5, 0, 5);
    flushAll();
    expect(imeFx.textChanged).toBe(true);
    expect(inputHandle!.snapshot().composingStart).toBe(0);
    expect(inputHandle!.snapshot().composingEnd).toBe(5);
    expect(h.intents).toEqual([
      { kind: 'searchAction', op: 'syncQueryForSuggest', query: 'nihao' },
    ]);

    // Submit button (44x44) appears when editing && draft non-empty
    const submitBtn = h.findA11yNodes((s) => s.role === A11yRole.Button && s.label === '搜索')[0];
    expect(submitBtn).toBeDefined();
    const submitStyle = h.mock.getNodeStyle(submitBtn!) as TaffyStyle;
    expect(dimLength(submitStyle.size?.width)).toBe(44);
    expect(dimLength(submitStyle.size?.height)).toBe(44);
    expect(h.interactions.dispatchClick([submitBtn!])).toBe(true);
    expect(h.intents).toContainEqual({
      kind: 'searchAction',
      op: 'submit',
      query: 'nihao',
      acceptSuggestion: false,
    });

    // Enter action submits via TextInput with query
    const prevSubmitCount = h.intents.filter(
      (i) => i.kind === 'searchAction' && i.op === 'submit',
    ).length;
    inputHandle!.applyAction('insertText', '\n');
    expect(h.intents.filter((i) => i.kind === 'searchAction' && i.op === 'submit').length).toBe(
      prevSubmitCount + 1,
    );

    // Clear button inside TextInput on idle clears draft & emits ONE syncQueryForSuggest: ''
    h.intents.length = 0;
    const clearInputBtn = h.findA11yNodes((s) => s.label === '清除')[0]!;
    expect(h.interactions.dispatchClick([clearInputBtn])).toBe(true);
    flushAll();
    expect(h.intents).toEqual([{ kind: 'searchAction', op: 'syncQueryForSuggest', query: '' }]);
    expect(store.draft()).toBe('');

    // Pure TS blur updates editing to false with 0 intents
    h.intents.length = 0;
    inputHandle!.blur();
    flushAll();
    expect(store.editing()).toBe(false);
    expect(h.intents).toEqual([]);

    // Soft keyboard popup (imeHeight > 0): search bar automatically shifts upward
    const beforeImePad = lpLength((h.mock.getNodeStyle(barWrapper) as TaffyStyle).padding?.top)!;
    store.sync(makeProjection({ imeHeight: 340 }));
    viewportHeight(768 - 340);
    flushAll();
    const afterImePad = lpLength((h.mock.getNodeStyle(barWrapper) as TaffyStyle).padding?.top)!;
    expect(afterImePad).toBeLessThan(beforeImePad);
    expect(afterImePad).toBeCloseTo(24 + computeSearchIdlePadding(428, 24), 1);

    // Empty discovery + issues state
    store.sync(
      makeProjection({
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
  test('renders video/live/short direct jump previews, spinner reducedMotion, error retry & pure-TS linkFallback edit', () => {
    const h = setupHarness(390, 844);
    activeHarness = h;

    const reduced = signal(false);
    const store = createSearchStore(
      makeProjection({
        draft: 'https://www.bilibili.com/video/BV1xx411c7mD',
        directJump: {
          kind: 'video',
          targetId: 'BV1xx411c7mD',
          displayHost: '',
          displayPath: '',
          part: null,
          startSecs: null,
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

    // Video direct jump clickable -> openDirectJump with query
    const videoJumpBtn = h.findA11yNodes((s) => s.label === '打开视频 BV1xx411c7mD')[0]!;
    expect(h.interactions.dispatchClick([videoJumpBtn])).toBe(true);
    expect(h.intents).toContainEqual({
      kind: 'searchAction',
      op: 'openDirectJump',
      query: 'https://www.bilibili.com/video/BV1xx411c7mD',
    });

    // Live direct jump
    const liveJump: SearchDirectJumpProjection = {
      kind: 'live',
      targetId: '7777',
      displayHost: '',
      displayPath: '',
      part: null,
      startSecs: null,
      direct: true,
    };
    store.sync(
      makeProjection({
        draft: 'https://live.bilibili.com/7777',
        directJump: liveJump,
      }),
    );
    flushAll();
    expect(h.collectTexts()).toContain('进入直播间 7777');

    // Short link busy -> shared Spinner clock runs; reducedMotion pauses clock & snaps phase
    store.sync(
      makeProjection({
        query: 'https://b23.tv/abc',
        draft: 'https://b23.tv/abc',
        linkFlag: true,
        loading: true,
        directJump: {
          kind: 'short',
          targetId: '',
          displayHost: 'b23.tv',
          displayPath: '/abc',
          part: null,
          startSecs: null,
          direct: true,
        },
      }),
    );
    flushAll();
    expect(h.activeClocks.size).toBe(1);
    const spinnerClock = Array.from(h.activeClocks.values())[0]!;
    expect(spinnerClock.running).toBe(true);

    const prevOpenCount = h.intents.filter(
      (i) => i.kind === 'searchAction' && i.op === 'openDirectJump',
    ).length;
    const busyJumpBtn = h.findA11yNodes((s) => s.label === '正在解析 B 站短链…')[0]!;
    h.interactions.dispatchClick([busyJumpBtn]);
    expect(
      h.intents.filter((i) => i.kind === 'searchAction' && i.op === 'openDirectJump').length,
    ).toBe(prevOpenCount);

    reduced(true);
    flushAll();
    expect(spinnerClock.running).toBe(false);
    expect(h.mock.core.engine.getSlot(spinnerClock.slot)).toBeCloseTo(0.375, 4);

    // Short link failed -> red error banner + PillButton 重试
    store.sync(
      makeProjection({
        query: 'https://b23.tv/abc',
        draft: 'https://b23.tv/abc',
        linkFlag: true,
        loading: false,
        issues: [{ label: '短链解析失败', detail: '短链解析超时' }],
        directJump: {
          kind: 'short',
          targetId: '',
          displayHost: 'b23.tv',
          displayPath: '/abc',
          part: null,
          startSecs: null,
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

    // Link fallback view: 修改关键词 fills draft & focuses in pure TS (0 intents); 按关键词搜索 & target row emit intents
    store.sync(
      makeProjection({
        linkFlag: true,
        query: 'https://b23.tv/abc',
        draft: 'https://b23.tv/abc',
        editing: false,
        directJump: null,
        linkTarget: {
          title: '解析结果：精彩现场回放',
          canOpenTarget: true,
        },
      }),
    );
    flushAll();
    h.intents.length = 0;

    const editBtn = h.findA11yNodes((s) => s.label === '修改关键词')[0]!;
    const kwBtn = h.findA11yNodes((s) => s.label === '按关键词搜索')[0]!;
    const targetRow = h.findA11yNodes((s) => s.label === '解析结果：精彩现场回放')[0]!;

    expect(h.interactions.dispatchClick([editBtn])).toBe(true);
    flushAll();
    expect(store.draft()).toBe('https://b23.tv/abc');
    expect(store.editing()).toBe(true);
    expect(h.intents).toEqual([]); // pure TS editLinkQuery

    expect(h.interactions.dispatchClick([kwBtn])).toBe(true);
    expect(h.interactions.dispatchClick([targetRow])).toBe(true);
    expect(h.intents).toEqual([
      { kind: 'searchAction', op: 'searchAsKeyword' },
      { kind: 'searchAction', op: 'openDirectJump', query: 'https://b23.tv/abc' },
    ]);

    activeApp.unmount();
    activeApp = null;
    h.assertZeroLeaks();
  });

  test('renders suggestions with activeSuggestion highlight, keyword selection & pure-TS dismissSuggestions', () => {
    const h = setupHarness(1024, 768);
    activeHarness = h;

    const store = createSearchStore(
      makeProjection({
        draft: '初音',
        editing: true,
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

    const activeRow = h.findA11yNodes((s) => s.label === '初音 现场')[0]!;
    expect(h.a11yNodes.get(activeRow)?.selected).toBe(true);
    expect(h.mock.getNodeVisual(activeRow)?.underlay?.length).toBeGreaterThan(0);

    const firstRow = h.findA11yNodes((s) => s.label === '初音未来')[0]!;
    expect(h.interactions.dispatchClick([firstRow])).toBe(true);
    expect(h.intents).toContainEqual({
      kind: 'searchAction',
      op: 'selectKeyword',
      keyword: '初音未来',
    });
    expect(store.showSuggestions()).toBe(false);

    // Refocus re-opens suggestions; clicking dismiss closes them purely in TS (0 intents)
    h.intents.length = 0;
    store.focus();
    flushAll();
    expect(store.showSuggestions()).toBe(true);

    const dismissNode = h.findA11yNodes((s) => s.label === '收起搜索建议')[0]!;
    expect(h.interactions.dispatchClick([dismissNode])).toBe(true);
    flushAll();
    expect(h.intents).toEqual([]);
    expect(store.showSuggestions()).toBe(false);

    activeApp.unmount();
    activeApp = null;
    h.assertZeroLeaks();
  });
});

// ---------------------------------------------------------------------------
// 4. Filter Panel 160ms Disclosure Motion (createDisclosureMotion) & Pure TS Toggle
// ---------------------------------------------------------------------------

describe('SearchView 160ms filter disclosure panel', () => {
  test('toggles purely in TS, runs symmetric 160ms enter/exit via createDisclosureMotion, snaps under reducedMotion', () => {
    const h = setupHarness(1280, 800);
    activeHarness = h;

    const reduced = signal(false);
    const store = createSearchStore(
      makeProjection({
        query: '测试',
        draft: '测试',
        activeTab: 'video',
        routeFilterOpen: false,
        hasActiveFilters: false,
        filterRows: makeVideoFilters('totalrank', 0),
        total: 42,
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

    // Closed initially -> filter chip not mounted
    expect(
      h.findA11yNodes((s) => s.role === A11yRole.Button && s.label === '最多播放'),
    ).toHaveLength(0);

    // Click "展开筛选" -> 100% pure TS toggle (0 intents!) & mounts panel with 160ms enter motion
    h.intents.length = 0;
    const toggleBtn = h.findA11yNodes((s) => s.label === '展开筛选')[0]!;
    expect(h.interactions.dispatchClick([toggleBtn])).toBe(true);
    flushAll();

    expect(h.intents).toEqual([]);
    expect(store.filtersOpen()).toBe(true);
    expect(
      h.findA11yNodes((s) => s.role === A11yRole.Button && s.label === '最多播放'),
    ).toHaveLength(1);

    // Advance mock tween 160ms -> open settles cleanly
    stepMockTweens(0.2);
    flushAll();

    // Click filter Chip "最多播放" -> applyFilter('order', 'click')
    const clickChip = h.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '最多播放',
    )[0]!;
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
        query: '测试',
        draft: '测试',
        activeTab: 'video',
        routeFilterOpen: true,
        hasActiveFilters: true,
        filterRows: makeVideoFilters('click', 0),
        total: 18,
        videos: makeVideos(2),
      }),
    );
    flushAll();
    const resetBtn = h.findA11yNodes((s) => s.label === '重置筛选')[0]!;
    expect(h.interactions.dispatchClick([resetBtn])).toBe(true);
    expect(h.intents).toContainEqual({ kind: 'searchAction', op: 'resetFilters' });

    // Collapse with animation -> remains mounted mid-flight and unmounts after 160ms settle
    h.intents.length = 0;
    const collapseBtn = h.findA11yNodes((s) => s.label === '收起筛选')[0]!;
    expect(h.interactions.dispatchClick([collapseBtn])).toBe(true);
    flushAll();
    expect(h.intents).toEqual([]);
    expect(store.filtersOpen()).toBe(false);
    expect(
      h.findA11yNodes((s) => s.role === A11yRole.Button && s.label === '最多播放'),
    ).toHaveLength(1); // animating out

    // Mid-flight interruption: reopen halfway through exit -> stays mounted after 200ms settle
    stepMockTweens(0.08);
    store.toggleFilters(true);
    flushAll();
    stepMockTweens(0.2);
    flushAll();
    expect(
      h.findA11yNodes((s) => s.role === A11yRole.Button && s.label === '最多播放'),
    ).toHaveLength(1);

    // Now collapse fully and let exit settle -> unmounts cleanly
    store.toggleFilters(false);
    flushAll();
    stepMockTweens(0.2);
    flushAll();
    expect(
      h.findA11yNodes((s) => s.role === A11yRole.Button && s.label === '最多播放'),
    ).toHaveLength(0);

    // Under reducedMotion: reopen & collapse snaps immediately with zero tween delay
    reduced(true);
    flushAll();
    const reopenBtn = h.findA11yNodes((s) => s.label === '展开筛选')[0]!;
    expect(h.interactions.dispatchClick([reopenBtn])).toBe(true);
    flushAll();
    expect(
      h.findA11yNodes((s) => s.role === A11yRole.Button && s.label === '最多播放'),
    ).toHaveLength(1);

    const instantCollapseBtn = h.findA11yNodes((s) => s.label === '收起筛选')[0]!;
    expect(h.interactions.dispatchClick([instantCollapseBtn])).toBe(true);
    flushAll();
    expect(
      h.findA11yNodes((s) => s.role === A11yRole.Button && s.label === '最多播放'),
    ).toHaveLength(0);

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
    const overlay = createTsOverlayStore((i) => h.intents.push(i));
    const store = createSearchStore(
      { emitIntent: (i) => h.intents.push(i), overlay, queueVisible: () => true },
      makeProjection({
        query: '音乐',
        draft: '音乐',
        activeTab: 'video',
        total: 120,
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

    // Results canvas backdrop paints light theme canvas bg on opacity-animated backdrop child
    // (root itself stays transparent so Idle -> Results leaving_search_bg fades smoothly behind pill).
    const pageRoot = h.mock.core.engine.children(h.root)[0]!;
    expect(h.mock.getNodeVisual(pageRoot)?.underlay).toBeUndefined();
    const bgChild = h.mock.core.engine.children(pageRoot)[0]!;
    const lightUnderlay = h.mock.getNodeVisual(bgChild)?.underlay;
    expect(lightUnderlay).toBeDefined();
    expect(lightUnderlay?.[0]?.op === 'shape' && lightUnderlay[0].paint).toMatchObject({
      color: color4f(LIGHT_PALETTE.bg),
    });

    // Dark theme switch updates canvas bg to DARK_PALETTE.bg
    dark(true);
    flushAll();
    const darkUnderlay = h.mock.getNodeVisual(bgChild)?.underlay;
    expect(darkUnderlay?.[0]?.op === 'shape' && darkUnderlay[0].paint).toMatchObject({
      color: color4f(DARK_PALETTE.bg),
    });

    // Results search bar has height 48dp and back button -> cancel (child 0 is the backdrop node)
    const barWrapper = h.mock.core.engine.children(pageRoot)[1]!;
    const barRow = h.mock.core.engine.children(barWrapper)[0]!;
    expect(dimLength((h.mock.getNodeStyle(barRow) as TaffyStyle).size?.height)).toBe(
      SEARCH_BAR_RESULTS_HEIGHT,
    );
    const backBtn = h.findA11yNodes((s) => s.label === '返回')[0]!;
    expect(h.interactions.dispatchClick([backBtn])).toBe(true);
    expect(h.intents).toContainEqual({ kind: 'searchAction', op: 'cancel' });

    // Video tab: VideoCard forwards `mediaKey` & formats durationMs cleanly
    const mediaKeys = Array.from(h.activeMediaBindings.values()).map((b) => b.mediaKey);
    expect(mediaKeys).toContain('BV1test000000');
    expect(h.collectTexts()).toContain('04:20');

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
    expect(overlay.activeKind()).toBe('menu');
    expect(h.intents.some((i) => i.kind === 'searchAction' && i.op === 'queryCardFacts')).toBe(
      true,
    );
    overlay.dismiss(true);

    // Trigger end reached on VirtualGrid -> loadMore
    expect(videoCtrl).not.toBeNull();
    videoCtrl!.syncScrollOffset(9999);
    expect(h.intents).toContainEqual({ kind: 'searchAction', op: 'loadMore' });

    // Switch tab to UP 主 -> selectTab('user')
    const userTabNode = h.findA11yNodes((s) => s.role === A11yRole.Tab && s.label === 'UP 主')[0]!;
    expect(h.interactions.dispatchClick([userTabNode])).toBe(true);
    expect(h.intents).toContainEqual({ kind: 'searchAction', op: 'selectTab', tab: 'user' });

    // Sync UP 主 results (with TS-formatted fansLabel/videosLabel, live badge, bio fallback & follow PillButton)
    store.sync(
      makeProjection({
        query: '音乐',
        draft: '音乐',
        activeTab: 'user',
        filterRows: makeUserFilters(),
        total: 2,
        hasMore: false,
        users: makeUsers(2),
      }),
    );
    flushAll();

    expect(listCtrl).not.toBeNull();
    expect(h.collectTexts()).toContain('2 位 UP 主');
    expect(h.collectTexts()).toContain('直播中');
    expect(h.collectTexts()).toContain('暂无简介');
    expect(h.collectTexts()).toContain('1.5万 粉丝 · 40 视频');
    expect(h.collectTexts()).toContain(SEARCH_END_TEXT);

    // Clicking Follow PillButton stops propagation to outer user card
    const userCardNode = h.findA11yNodes((s) => s.label === '创作者 0')[0]!;
    const followBtnNode = h.findA11yNodes((s) => s.label === '关注 创作者 0')[0]!;
    const prevOpenResults = h.intents.filter(
      (i) => i.kind === 'searchAction' && i.op === 'openResult',
    ).length;
    expect(h.interactions.dispatchClick([followBtnNode, userCardNode])).toBe(true);
    flushAll();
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
    expect(h.findA11yNodes((s) => s.label === '已关注 创作者 0').length).toBe(1);

    // Clicking outer card opens user space (openResult)
    expect(h.interactions.dispatchClick([userCardNode])).toBe(true);
    expect(h.intents.filter((i) => i.kind === 'searchAction' && i.op === 'openResult').length).toBe(
      prevOpenResults + 1,
    );

    // Switch to Bangumi (PGC) tab with TS-formatted meta, missing cover fallback & mediaKey forwarding
    store.sync(
      makeProjection({
        query: '音乐',
        draft: '音乐',
        activeTab: 'bangumi',
        total: 2,
        hasMore: false,
        pgc: makePgc(2, true),
      }),
    );
    flushAll();
    const pgcMediaKeys = Array.from(h.activeMediaBindings.values()).map((b) => b.mediaKey);
    expect(pgcMediaKeys).toContain('ss5001');
    expect(h.collectTexts()).toContain('2 部番剧');
    expect(h.collectTexts()).toContain('剧集番剧标题 0');
    expect(h.collectTexts()).toContain('番剧 · 2025 · 日本 · 奇幻/冒险');
    expect(h.collectTexts()).toContain('9.8');
    expect(h.collectTexts()).toContain('独家');

    // Switch to Film/TV ('ft') tab
    store.sync(
      makeProjection({
        query: '音乐',
        draft: '音乐',
        activeTab: 'ft',
        total: 1,
        hasMore: false,
        pgc: makePgc(1, false),
      }),
    );
    flushAll();
    expect(Array.from(h.activeMediaBindings.values()).map((b) => b.mediaKey)).toContain('ss5000');

    // Switch to Live tab (TS-formatted onlineLabel + CoverOverlayBadge + author stopPropagation)
    store.sync(
      makeProjection({
        query: '音乐',
        draft: '音乐',
        activeTab: 'live',
        total: 2,
        hasMore: false,
        live: makeLive(2),
      }),
    );
    flushAll();
    expect(h.collectTexts()).toContain('2 个直播间');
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

    // Skeleton loading state -> derives TS busy status text & mounts skeletons
    store.sync(
      makeProjection({
        query: '音乐',
        draft: '音乐',
        activeTab: 'video',
        loading: true,
        videos: [],
      }),
    );
    flushAll();
    expect(h.collectTexts()).toContain('搜索中…');

    // Empty state with active filters (e.g. `{query: "现场", duration: 2}`) keeps filtersOpen === false,
    // shows "筛选" toggle (NOT auto-expanded "收起"), renders lightweight 224dp band with
    // "重置筛选条件" pill button, and has NO heavy 56dp circular magnifying-glass medallion.
    store.sync(
      makeProjection({
        query: '现场',
        draft: '现场',
        activeTab: 'video',
        routeFilterOpen: false,
        loading: false,
        hasMore: false,
        hasActiveFilters: true,
        filterRows: makeVideoFilters('totalrank', 2),
        videos: [],
      }),
    );
    flushAll();
    expect(store.filtersOpen()).toBe(false);
    expect(h.collectTexts()).toContain('筛选');
    expect(h.collectTexts()).not.toContain('收起');
    expect(h.collectTexts()).toContain('没有找到相关视频');
    const hasHeavyCircularMedallion = h.walkSubtree(h.root).some((n) => {
      const st = h.mock.getNodeStyle(n);
      const vis = h.mock.getNodeVisual(n);
      return (
        dimLength(st?.size?.width) === 56 &&
        dimLength(st?.size?.height) === 56 &&
        vis?.shape?.kind === 'RRect' &&
        'radius' in vis.shape &&
        vis.shape.radius === 28
      );
    });
    expect(hasHeavyCircularMedallion).toBe(false);
    const emptyResetBtn = h.findA11yNodes((s) => s.label === '重置筛选条件')[0]!;
    expect(h.interactions.dispatchClick([emptyResetBtn])).toBe(true);
    expect(h.intents).toContainEqual({ kind: 'searchAction', op: 'resetFilters' });

    activeApp.unmount();
    activeApp = null;
    h.assertZeroLeaks();
  });

  test('mountSearchPage injects singleton ctx.stores.search, syncs lifecycle & leaves zero leaks on Scope dispose', () => {
    const h = setupHarness(390, 844);
    activeHarness = h;

    const singletonStore = createSearchStore();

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
        hasGrid:
          searchData.query.length > 0 && !searchData.linkFlag && searchData.activeTab === 'video',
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
          stores: { search: singletonStore },
        });
        mountedSync = mounted.sync;
        return mounted.node;
      },
      { viewport: 1, root: h.root },
    );
    flushAll();

    // Singleton store received initial sync
    expect(singletonStore.history()).toEqual(['搜索记录A']);
    expect(h.collectTexts()).toContain('搜索记录A');
    expect(h.collectTexts()).toContain('热门1');
    expect(h.findA11yNodes((s) => s.label === SEARCH_PLACEHOLDER).length).toBe(1);

    // Sync into results state via mounted.sync()
    const resultsAddr = makeAddress(
      makeProjection({
        query: '测试',
        draft: '测试',
        activeTab: 'video',
        total: 3,
        videos: makeVideos(3),
      }),
      { generation: '2' },
    );
    addressSig(resultsAddr);
    mountedSync!(resultsAddr);
    flushAll();

    expect(singletonStore.query()).toBe('测试');
    expect(h.collectTexts()).toContain('3 个结果');
    expect(h.collectTexts()).toContain('测试搜索视频标题 0');

    activeApp.unmount();
    activeApp = null;
    h.assertZeroLeaks();
  });
});

// ---------------------------------------------------------------------------
// 6. Wave 3.1-A / 3.1-C: IME search action, primary scroll isolation, VideoCard
//    context menu isolation, and Search RetryState (initial / refresh / append)
// ---------------------------------------------------------------------------

const CAP_CLICK_BIT = 1 << 0;
const CAP_CONTEXT_MENU_BIT = 1 << 7;

describe('Search IME, primary scroll, right-click isolation & RetryState', () => {
  test('wires TextInput imeAction="search" with host IME focus/imeSync/submit/blur and single-source draft authority', () => {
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

    const store = createSearchStore(makeProjection({ editing: false }));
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

    // Focusing search TextInput invokes host focus with `search: true` and 0 focus intents
    inputHandle!.focus();
    flushAll();
    expect(focusCalls).toHaveLength(1);
    expect(focusCalls[0]!.options.search).toBe(true);
    expect(focusCalls[0]!.options.multiline).toBe(false);
    expect(h.intents).toEqual([]);

    // Host IME composing sync updates draft via syncDraftFromHost (C1-04: zero redundant suggest echo)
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
    expect(h.intents).toEqual([]);

    // Redraw while composing MUST NOT touch composing range or draft
    store.sync(makeProjection({ query: '', draft: '' }));
    flushAll();
    expect(store.draft()).toBe('mihoyo');
    expect(inputHandle!.snapshot().composingStart).toBe(0);
    expect(inputHandle!.snapshot().composingEnd).toBe(6);

    // Host IME submit triggers Search submit intent carrying the edited query
    expect(dispatchTextInputHostEvent({ kind: 'submit', controllerId })).toBe(true);
    expect(h.intents).toContainEqual({
      kind: 'searchAction',
      op: 'submit',
      query: 'mihoyo',
      acceptSuggestion: false,
    });

    // Host blur updates TS editing state without emitting a blur intent
    h.intents.length = 0;
    expect(dispatchTextInputHostEvent({ kind: 'blur', controllerId })).toBe(true);
    flushAll();
    expect(store.editing()).toBe(false);
    expect(h.intents).toEqual([]);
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
        editing: true,
        draft: '',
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

    // Idle discovery main ScrollView is primary; SearchHistoryCard nested scroll is NOT
    const idlePrimaryId = getPrimaryScrollId();
    expect(idlePrimaryId).not.toBeNull();
    expect(h.activeScrolls.size).toBe(2);

    // Typing draft mounts SuggestionsCard nested scroll without hijacking primary scroll
    store.setDraft('初音');
    flushAll();
    expect(h.activeScrolls.size).toBe(2);
    expect(getPrimaryScrollId()).toBe(idlePrimaryId);

    // Dismissing SuggestionsCard must NOT alter getPrimaryScrollId()
    store.dismissSuggestions();
    flushAll();
    expect(h.activeScrolls.size).toBe(1);
    expect(getPrimaryScrollId()).toBe(idlePrimaryId);

    // Switch to video results -> VirtualGrid becomes primary; opening FilterPanel horizontal rails must NOT hijack it
    const mixedVideos: readonly FeedCardProjection[] = [
      { ...makeVideos(2)[0]!, canOpenMenu: true },
      { ...makeVideos(2)[1]!, canOpenMenu: false },
    ];
    store.sync(
      makeProjection({
        query: '测试',
        draft: '测试',
        activeTab: 'video',
        routeFilterOpen: false,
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

    // Switch to user tab -> VirtualList becomes primary; SearchUserCard & follow PillButton have NO CAP_CONTEXT_MENU
    store.sync(
      makeProjection({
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

    const singletonStore = createSearchStore();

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
        hasGrid:
          searchData.query.length > 0 && !searchData.linkFlag && searchData.activeTab === 'video',
        next: searchData.hasMore,
        pending: searchData.pending,
        authenticated: true,
        userId: '100',
      },
    });

    // 1) Initial search failure: shows RetryState and suppresses EmptyState
    const addressSig = signal<SearchPageAddress>(
      makeAddress(
        makeProjection({
          query: '量子力学',
          draft: '量子力学',
          activeTab: 'video',
          loading: false,
          hasMore: false,
          hasActiveFilters: true,
          filterRows: makeVideoFilters('click', 1),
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
          stores: { search: singletonStore },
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
        query: '量子力学',
        draft: '量子力学',
        activeTab: 'video',
        loading: false,
        hasMore: true,
        total: 4,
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
        query: '量子力学',
        draft: '量子力学',
        activeTab: 'video',
        loading: false,
        hasMore: false,
        total: 4,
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
        query: '量子力学',
        draft: '量子力学',
        activeTab: 'user',
        loading: false,
        hasMore: false,
        total: 2,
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
        query: '量子力学',
        draft: '量子力学',
        activeTab: 'user',
        loading: false,
        hasMore: false,
        total: 2,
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
        query: '量子力学',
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

// ---------------------------------------------------------------------------
// 7. Bidirectional Search Glass Flight, Zero +8dp Shift & Returning Overlay
// ---------------------------------------------------------------------------

// Observe the real mapping declaration, leaving its native slot writes and cleanup intact.
function observeFlights() {
  const records = new Map<
    number,
    {
      slots: SearchGlassFlightSlots;
      spec: SearchGlassFlightSpec;
      glassSlots: SearchGlassFlightSlots['glassSlots'];
    }
  >();
  const counts = { created: 0, removed: 0 };
  const bind = flights.bindSearchGlassFlight;
  const spy = spyOn(flights, 'bindSearchGlassFlight').mockImplementation(
    (scope, flight, slots, spec, glass) => {
      const id = ++counts.created;
      records.set(id, {
        slots,
        get spec() {
          return spec();
        },
        get glassSlots() {
          return glass();
        },
      });
      scope.onCleanup(() => {
        counts.removed++;
        records.delete(id);
      });
      return bind(scope, flight, slots, spec, glass);
    },
  );
  restoreFlightObserver = () => spy.mockRestore();
  return { records, counts };
}
let restoreFlightObserver: (() => void) | undefined;
afterEach(() => {
  restoreFlightObserver?.();
  restoreFlightObserver = undefined;
});

function startReturn(
  store: ReturnType<typeof createSearchStore>,
  mode: 'idle' | 'results',
  target: readonly [number, number, number, number],
  bar: readonly [number, number, number, number],
  query: string,
) {
  batch(() => {
    store.syncRoute('search', true, mode === 'results');
    store.flight.measure(mode, bar);
    store.flight.measure('nav', target);
    store.flight.syncRoute('home', false, false, query, store.draft(), store.showSubmitButton());
  });
}
describe('Search bidirectional glass flight, zero +8dp shift & returning overlay', () => {
  test.each([
    [true, '', false],
    [false, '', false],
    [true, 'rust', false],
    [false, ' 试一试 ', false],
    [true, '', true],
    [false, '', true],
    [true, 'rust', true],
    [false, ' 试一试 ', true],
  ] as const)(
    'exit retains the actual editor caret after teardown, visible=%j, draft=%s, blur before route=%j',
    (visible, draft, blurFirst) => {
      const h = setupHarness();
      activeHarness = h;
      const store = createSearchStore(makeProjection({ editing: true }));
      const shown = signal(true);
      let input!: TextInputInstance;
      store.syncRoute('search', true, false);
      store.flight.measure('nav', [289, 764, 60, 60]);
      activeApp = mountLimApp(
        (scope) => {
          const overlay = SearchTransitionOverlay(scope, {
            store: createChromeStore(),
            searchStore: store,
            interactions: h.interactions,
            navSearchHideSlot: createSlot(
              scope,
              SlotKind.Matrix,
              h.mock.core.skia.Matrix.identity(),
            ).handle,
          });
          return [
            Show({
              when: shown,
              children: (pageScope) =>
                SearchView(pageScope, {
                  width: () => 390,
                  height: () => 844,
                  viewportHeight: () => 844,
                  frame: () => makeFrame(390, 844),
                  dark: () => false,
                  reduced: () => false,
                  store,
                  interactions: h.interactions,
                  onTextInputController: (handle) => {
                    input = handle;
                  },
                }),
            }),
            overlay.node,
          ];
        },
        { viewport: 1, root: h.root },
      );
      store.flight.measure('idle', [16, 202, 294, 52]);
      flushAll();
      input.focus();
      flushAll();
      if (draft) input.applyIme(draft, draft.length, draft.length, null, null);
      flushAll();
      input.setCaretVisible(visible);
      flushMockMappings();
      const world = store.flight.outputs()!;
      const engine = h.mock.core.engine;
      const drawCaret = (returning = false) => {
        const group = h
          .walkSubtree(h.root)
          .find((n) => h.mock.getNodeVisual(n)?.transform === world.textShift)!;
        expect(group).toBeDefined();
        return h.walkSubtree(group).flatMap((n) => {
          const v = h.mock.getNodeVisual(n);
          const alpha = v?.layer?.opacity;
          const opacity = typeof alpha === 'number' ? alpha : alpha ? engine.getSlot(alpha) : 1;
          const ops = [...(v?.content ?? []), ...(v?.overlay ?? [])];
          const caret = ops.filter((op) => op.op === 'shape' && op.geometry?.kind === 'Rect');
          if (returning && caret.length) {
            // The captured rect is in editor viewport coordinates. Verify that
            // its paint host is the same measured viewport that clips the text.
            expect(h.findDrawText(draft || SEARCH_PLACEHOLDER, n)).toBeDefined();
            expect(dimLength(h.mock.getNodeStyle(n)?.size?.height)).toBe(52);
            expect(v?.overlay).toEqual(caret);
            const clip = engine.parent(n)!;
            expect(h.mock.getNodeVisual(clip)?.clip).toBe(ClipScope.Children);
            expect(h.mock.getNodeStyle(clip)?.overflow?.x).toBe(h.mock.core.taffy.Overflow.Hidden);
          }
          return ops.flatMap((op) =>
            op.op === 'shape' && op.geometry?.kind === 'Rect' && opacity > 0
              ? [{ op, opacity }]
              : [],
          );
        });
      };
      const text = draft || SEARCH_PLACEHOLDER;
      const command = h.findDrawText(text);
      expect(command?.fontSize).toBe(SEARCH_BAR_FONT_SIZE);
      const before = drawCaret();
      expect(before).toHaveLength(visible ? 1 : 0);
      const hadSubmit = store.showSubmitButton();
      if (blurFirst) {
        store.flight.captureEditor();
        input.blur();
        flushAll();
        expect(store.editing()).toBeFalse();
        expect(drawCaret()).toHaveLength(0);
      }
      batch(() => {
        store.syncRoute('home', false, false);
        shown(false);
      });
      flushAll();
      flushDeferredDisposals();
      flushMockMappings();
      expect(h.findDrawText(text)).toEqual(command);
      expect(store.flight.leaving()?.showSubmit).toBe(hadSubmit);
      expect(drawCaret(true)).toEqual(before);
      stepMockTweens(0.056);
      flushMockMappings();
      expect(drawCaret(true)).toEqual(before);
      expect(engine.getSlot(world.textAlpha)).toBeLessThan(1);
      activeApp.unmount();
      activeApp = null;
      h.assertZeroLeaks();
    },
  );

  test.each([56, 140, 224])(
    'reversing a mounted search at %d ms preserves text, glyph and material',
    (ms) => {
      const width = ms === 140 ? 390 : 540;
      const h = setupHarness(width, 844);
      activeHarness = h;
      const store = createSearchStore();
      const chrome = createChromeStore();
      const nav = [width - 76, 748, 60, 60] as const;
      store.syncRoute('home', false, false);
      store.flight.measure('nav', nav);
      activeApp = mountLimApp(
        (scope) => {
          const overlay = SearchTransitionOverlay(scope, {
            store: chrome,
            searchStore: store,
            interactions: h.interactions,
            navSearchHideSlot: createSlot(
              scope,
              SlotKind.Matrix,
              h.mock.core.skia.Matrix.identity(),
            ).handle,
          });
          const page = SearchView(scope, {
            width: () => width,
            dpr: () => 3,
            chrome: () => ({ gpu: false, glassMode: 'auto' }),
            height: () => 844,
            viewportHeight: () => 844,
            frame: () => makeFrame(width, 844, 44),
            dark: () => false,
            reduced: () => false,
            navLight: () => false,
            store,
            interactions: h.interactions,
          });
          return [page, overlay.node];
        },
        { viewport: 1, root: h.root },
      );
      const world = store.flight.outputs()!;
      const engine = h.mock.core.engine;
      const bar = [16, 200, width - 96, 52] as const;
      store.syncRoute('search', false, false);
      store.flight.measure('idle', bar);
      flushAll();
      flushMockMappings();
      expect(engine.getSlot(world.clock)).toBe(0);
      expect(engine.getSlot(world.rect)).toEqual(nav);
      expect(engine.getSlot(world.textAlpha)).toBe(0);
      if (width === 540) {
        const layer = h
          .walkSubtree(h.root)
          .map((n) => h.mock.getNodeVisual(n)?.layer)
          .find((layer) => layer?.backdrop && layer.opacity === world.blurOpacity);
        expect(layer).toBeDefined();
        expect(engine.getSlot(world.blurOpacity)).toBe(1);
      }
      stepMockTweens(ms / 1000);
      flushMockMappings();
      const textLayers = () =>
        h
          .walkSubtree(h.root)
          .map((n) => h.mock.getNodeVisual(n))
          .filter((v) => v?.transform === world.textShift)
          .map((v) => v!.layer!.opacity);
      const body = h
        .walkSubtree(h.root)
        .map((n) => h.mock.getNodeVisual(n))
        .find(
          (v) =>
            v?.transform && v.transform === world.bodyShift && v.layer?.opacity === world.bodyAlpha,
        );
      expect(body).toBeDefined();
      expect(engine.getSlot(world.bodyShift)[5]).toBe(engine.getSlot(world.offsets)[1]);
      expect(engine.getSlot(world.bodyAlpha)).toBe(engine.getSlot(world.alpha)[1]);
      const sample = () => [
        engine.getSlot(world.rect),
        engine.getSlot(world.blurOpacity),
        engine.getSlot(world.background),
        engine.getSlot(world.chromeShift),
        engine.getSlot(world.bodyShift),
        engine.getSlot(world.bodyAlpha),
        engine.getSlot(world.textAlpha),
      ];
      const displayed = sample();
      if (ms === 56) expect(engine.getSlot(world.background)).toBeCloseTo(0.104, 8);
      const before = textLayers();
      expect(before).toHaveLength(1);
      const opacity = engine.getSlot(before[0] as SlotHandle<'scalar'>);
      store.syncRoute('home', false, false);
      flushAll();
      flushMockMappings();
      expect(sample()).toEqual(displayed);
      const after = textLayers();
      expect(after).toHaveLength(2);
      expect(engine.getSlot(after[1] as SlotHandle<'scalar'>)).toBe(opacity);
      expect(after).toEqual([world.textAlpha, world.textAlpha]);
      const glyphs = h.walkSubtree(h.root).flatMap((n) => {
        const visual = h.mock.getNodeVisual(n);
        const paths = (visual?.content ?? []).flatMap((op) =>
          op.op === 'shape' &&
          op.geometry?.kind === 'Path' &&
          'svg' in op.geometry &&
          op.geometry.svg === SEARCH_MAGNIFIER_SVG
            ? [op.geometry.matrix]
            : [],
        );
        if (!paths.length) return [];
        const scale = engine.getSlot(visual!.transform as SlotHandle<'matrix'>);
        return [{ paths, scale: scale[0] }];
      });
      expect(glyphs).toHaveLength(2);
      expect(glyphs[0]!.paths).toHaveLength(2);
      expect(glyphs[0]).toEqual(glyphs[1]!);
      if (ms === 56) {
        store.syncRoute('search', false, false);
        store.flight.measure('idle', bar);
        flushAll();
        flushMockMappings();
        expect(sample()).toEqual(displayed);
        store.syncRoute('home', false, false);
        flushAll();
        flushMockMappings();
        expect(sample()).toEqual(displayed);
      }
      stepMockTweens(0.08);
      flushMockMappings();
      const closing = sample();
      const fading = engine.getSlot(world.textAlpha);
      expect(fading).toBeLessThan(opacity);
      store.syncRoute('search', false, false);
      store.flight.measure('idle', bar);
      flushAll();
      flushMockMappings();
      expect(sample()).toEqual(closing);
      expect(engine.getSlot(world.textAlpha)).toBe(fading);
      expect(textLayers()).toEqual([world.textAlpha]);
    },
  );

  test('SearchView binds active SearchGlassFlight with zero +8dp shift, reactive destRect/glassSlots updates, and unified chrome/dpr resolution', () => {
    const h = setupHarness(1024, 768);
    activeHarness = h;

    const { records: activeFlights, counts } = observeFlights();

    const store = createSearchStore(
      makeProjection({
        query: '',
        draft: '',
        showDiscovery: true,
        history: ['进击的巨人'],
      }),
      (intent) => h.intents.push(intent),
    );

    const frame = makeFrame(1024, 768, 24);
    const makeAddr = (overrides: Partial<SearchPageAddress> = {}): SearchPageAddress => ({
      route: 'search',
      w: 1024,
      h: 768,
      viewportHeight: 768,
      dpr: 2,
      top: 24,
      bottom: 24,
      mini: 0,
      safeLeft: 0,
      safeRight: 0,
      safeInsets: { top: 24, right: 0, bottom: 0, left: 0 },
      chrome: { glassMode: 'liquid', gpu: true },
      params: {},
      settings: null,
      systemDark: false,
      fullscreen: false,
      reduced: false,
      loading: false,
      coarse: false,
      failed: false,
      generation: 'g1',
      snapshot: {
        frame,
        searchData: makeProjection({
          query: '',
          draft: '',
          showDiscovery: true,
          history: ['进击的巨人'],
        }),
        empty: false,
        hasGrid: false,
        next: false,
        pending: false,
        authenticated: true,
        userId: '1',
      },
      ...overrides,
    });

    const addressSig = signal<SearchPageAddress>(makeAddr());
    const dark = signal(false);
    const reduced = signal(false);
    let hide!: SlotHandle<'matrix'>;
    let mountedSync: ((addr: SearchPageAddress) => void) | null = null;

    activeApp = mountLimApp(
      (scope) => {
        hide = createSlot(scope, SlotKind.Matrix, h.mock.core.skia.Matrix.identity()).handle;
        scope.onCleanup(store.bindHeaderHideSlot(hide));
        const mounted = mountSearchPage(scope, {
          address: addressSig,
          dark,
          reduced,
          interactions: h.interactions,
          stores: { search: store },
        });
        mountedSync = mounted.sync;
        return mounted.node;
      },
      { viewport: 1, root: h.root },
    );
    flushAll();

    // Active flight bound once with role='active' and real liquid glassSlots.
    expect(counts.created).toBe(1);
    expect(activeFlights.size).toBe(1);
    const flight = activeFlights.get(1)!;
    expect(flight.spec.role).toBe('active');
    expect(flight.spec.dpr).toBe(2);
    expect(flight.spec.light).toBe(true);
    expect(flight.spec.performance).toBe(false);
    expect(flight.spec.spaceScale).toBe(2);
    expect(flight.glassSlots).not.toBeNull();

    // Check the idle pill against its actual content constraints.
    const expectedBarW = Math.min(frame.width, SEARCH_BAR_MAX_WIDTH);
    const expectedFieldX = frame.x + (frame.width - expectedBarW) * 0.5;
    const expectedIdleY = frame.y + computeSearchIdlePadding(768, frame.y);
    const expectedIdlePillW = expectedBarW - SEARCH_BAR_IDLE_HEIGHT - 12;
    expect(flight.spec.destRect[0]).toBeCloseTo(expectedFieldX, 2);
    expect(flight.spec.destRect[1]).toBeCloseTo(expectedIdleY, 2);
    expect(flight.spec.destRect[2]).toBeCloseTo(expectedIdlePillW, 2);
    expect(flight.spec.destRect[3]).toBe(SEARCH_BAR_IDLE_HEIGHT);

    const tree = h.walkSubtree(h.root);
    const head = tree.find((n) => h.mock.getNodeVisual(n)?.transform === hide)!;
    expect(head).toBeDefined();
    const headerNodes = h.walkSubtree(head);
    const plate = headerNodes.find(
      (n) => h.mock.getNodeVisual(n)?.transform === flight.slots.pillTranslation,
    )!;
    const pill = h.mock.core.engine.parent(plate)!;
    expect(headerNodes).toContain(h.findA11yNodes((s) => s.label === '取消搜索')[0]!);
    expect(
      headerNodes.some((n) => h.mock.getNodeVisual(n)?.transform === flight.slots.searchBodyShift),
    ).toBe(false);
    expect(h.mock.getNodeStyle(pill)?.flexGrow).toBe(1);
    const eng = h.mock.core.engine;
    const withSpatial = eng.withSpatial.bind(eng);
    eng.withSpatial = (vp, cb) =>
      withSpatial(vp, (snap) =>
        cb({
          ...snap,
          worldRect: (n) =>
            n === pill ? { x: 191.5, y: 139.25, width: 575.5, height: 52 } : snap.worldRect(n),
        }),
      );
    syncObservedLayouts(1, true);
    expect(flight.spec.destRect).toEqual([191.5, 139.25, 575.5, 52]);
    eng.withSpatial = withSpatial;
    // Zero +8dp entrance shift: zero entrance elastic/spring events on mount, body starts at identity + alpha=1.
    expect(h.elasticEvents.length).toBe(0);
    expect(h.springEvents.length).toBe(0);
    expect(h.mock.core.engine.getSlot(flight.slots.searchBodyShift)).toEqual([
      1, 0, 0, 0, 1, 0, 0, 0, 1,
    ]);
    expect(h.mock.core.engine.getSlot(flight.slots.searchBodyAlpha)).toBe(1);

    // Transition to results mode + dark + liquidPerformance -> updates destRect, light, performance, spaceScale.
    const resultsAddr = makeAddr({
      generation: 'g2',
      dpr: 1.5,
      chrome: { glassMode: 'liquidPerformance', gpu: true },
      snapshot: {
        frame,
        searchData: makeProjection({
          query: '测试',
          draft: '测试',
          activeTab: 'video',
          videos: makeVideos(2),
          total: 2,
        }),
        empty: false,
        hasGrid: true,
        next: false,
        pending: false,
        authenticated: true,
        userId: '1',
      },
    });
    dark(true);
    addressSig(resultsAddr);
    mountedSync!(resultsAddr);
    flushAll();

    expect(flight.spec.role).toBe('active');
    expect(flight.spec.light).toBe(false);
    expect(flight.spec.performance).toBe(true);
    expect(flight.spec.dpr).toBe(1.5);
    expect(flight.spec.spaceScale).toBe(1); // performance mode uses logical 1x GlassSpace
    expect(flight.spec.destRect[0]).toBeCloseTo(expectedFieldX + 44, 2);
    expect(flight.spec.destRect[1]).toBeCloseTo(frame.y, 2);
    expect(flight.spec.destRect[2]).toBeCloseTo(expectedBarW - 44, 2);
    expect(flight.spec.destRect[3]).toBe(SEARCH_BAR_RESULTS_HEIGHT);

    expect(h.walkSubtree(head)).toContain(h.findA11yNodes((s) => s.label === '返回')[0]!);
    // Still zero +8dp entrance shift after idle -> results switch: body remains at identity + alpha=1.
    expect(h.elasticEvents.filter((e) => Math.abs(e.ty) >= 7.5)).toEqual([]);
    expect(h.mock.core.engine.getSlot(flight.slots.searchBodyShift)).toEqual([
      1, 0, 0, 0, 1, 0, 0, 0, 1,
    ]);
    expect(h.mock.core.engine.getSlot(flight.slots.searchBodyAlpha)).toBe(1);

    // Unmount cleanly unbinds SearchGlassFlight and leaves zero leaks.
    activeApp.unmount();
    activeApp = null;
    expect(counts.removed).toBe(1);
    expect(activeFlights.size).toBe(0);
    h.assertZeroLeaks();
  });

  test('SearchTransitionOverlay mounts real liquid glass returning flight with navSearchHide handoff and zero leaks', () => {
    const h = setupHarness(390, 844);
    activeHarness = h;

    const { records: activeFlights, counts } = observeFlights();

    const searchStore = createSearchStore();
    const chromeStore = createChromeStore({
      width: 390,
      height: 844,
      dpr: 2,
      safeTop: 44,
      safeRight: 0,
      safeBottom: 16,
      safeLeft: 0,
      dark: false,
      reduced: false,
      gpu: true,
      glassMode: 'liquid',
      route: 'home',
      fromRoute: null,
      fullscreen: false,
      unread: 0,
      pageScrollable: true,
      mini: null,
      nowMs: 0,
    });
    searchStore.syncRoute('home', true, false);

    let navHandle!: ReturnType<typeof NavigationBar>;
    let overlayHandle!: ReturnType<typeof SearchTransitionOverlay>;

    activeApp = mountLimApp(
      (scope) => {
        navHandle = NavigationBar(scope, {
          store: chromeStore,
          searchStore,
          interactions: h.interactions,
        });
        overlayHandle = SearchTransitionOverlay(scope, {
          store: chromeStore,
          searchStore,
          navSearchHideSlot: navHandle.searchShiftSlot,
          interactions: h.interactions,
        });
        return [navHandle.node, overlayHandle.node];
      },
      { viewport: 1, root: h.root },
    );
    flushAll();

    // Inactive initially -> zero returning flight bindings.
    expect(overlayHandle.active()).toBe(false);
    expect(counts.created).toBe(0);

    // Activate returningSearch from idle search -> mounts real liquid glass returning overlay.
    chromeStore.sync({
      width: 390,
      height: 844,
      dpr: 2,
      safeTop: 44,
      safeRight: 0,
      safeBottom: 16,
      safeLeft: 0,
      dark: false,
      reduced: false,
      gpu: true,
      glassMode: 'liquid',
      route: 'home',
      fromRoute: 'search',
      fullscreen: false,
      unread: 0,
      pageScrollable: true,
      mini: null,
      nowMs: 16,
    });
    startReturn(searchStore, 'idle', [314, 748, 60, 60], [16, 200, 294, 52], '离开关键词');
    flushAll();

    expect(overlayHandle.active()).toBe(true);
    expect(counts.created).toBe(1);
    const returningFlight = activeFlights.get(1)!;
    expect(returningFlight.spec.role).toBe('returning');
    expect(returningFlight.spec.destRect).toEqual([314, 748, 60, 60]);
    expect(returningFlight.spec.light).toBe(false);
    expect(returningFlight.spec.dpr).toBe(2);
    expect(returningFlight.spec.spaceScale).toBe(2);
    expect(returningFlight.slots.navSearchHide).toBe(navHandle.searchShiftSlot);
    expect(returningFlight.slots.overlayHide).toBeDefined();
    expect(returningFlight.glassSlots).not.toBeNull();
    expect(h.collectTexts()).toContain('离开关键词');

    // End returningSearch -> overlay unmounts and unbinds cleanly while NavigationBar stays mounted.
    chromeStore.sync({
      width: 390,
      height: 844,
      dpr: 2,
      safeTop: 44,
      safeRight: 0,
      safeBottom: 16,
      safeLeft: 0,
      dark: false,
      reduced: false,
      gpu: true,
      glassMode: 'liquid',
      route: 'home',
      fromRoute: null,
      fullscreen: false,
      unread: 0,
      pageScrollable: true,
      mini: null,
      nowMs: 320,
    });
    const hide = returningFlight.slots.overlayHide!;
    const engine = h.mock.core.engine;
    stepMockTweens(0.279);
    flushMockMappings();
    expect(engine.getSlot(hide)[2]).toBe(0);
    expect(engine.getSlot(navHandle.searchShiftSlot)[2]).toBe(-32768);
    stepMockTweens(0.001);
    flushAll();
    flushMockMappings();
    expect(engine.getSlot(hide)[2]).toBe(0);
    expect(engine.getSlot(navHandle.searchShiftSlot)[2]).toBe(-32768);
    expect(overlayHandle.active()).toBe(true);
    expect(engine.getSlot(overlayHandle.slots.visual)).toEqual([0, 25, 1, 1]);
    expect(searchStore.flight.settleCommitted()).toBe(true);
    flushAll();
    flushMockMappings();
    expect(engine.getSlot(hide)[2]).toBe(-32768);
    expect(engine.getSlot(navHandle.searchShiftSlot)[2]).toBe(0);
    expect(overlayHandle.active()).toBe(false);
    expect(counts.removed).toBe(1);
    expect(activeFlights.size).toBe(0);
    expect(h.collectTexts()).not.toContain('离开关键词');

    activeApp.unmount();
    activeApp = null;
    h.assertZeroLeaks();
  });

  test('C2-04: SearchTransitionOverlay anchors returning query text to destRect and binds searchTextShift smoothly for both results and idle returns', () => {
    const h = setupHarness(390, 844);
    activeHarness = h;

    const { records: activeFlights } = observeFlights();

    const searchStore = createSearchStore();
    const chromeStore = createChromeStore({
      width: 390,
      height: 844,
      dpr: 2,
      safeTop: 44,
      safeRight: 0,
      safeBottom: 16,
      safeLeft: 0,
      dark: false,
      reduced: false,
      gpu: true,
      glassMode: 'liquid',
      route: 'home',
      fromRoute: 'search',
      fullscreen: false,
      unread: 0,
      pageScrollable: true,
      mini: null,
      nowMs: 16,
    });
    startReturn(searchStore, 'idle', [314, 748, 60, 60], [16, 200, 294, 52], '离开关键词');

    let navHandle!: ReturnType<typeof NavigationBar>;
    activeApp = mountLimApp(
      (scope) => {
        navHandle = NavigationBar(scope, {
          store: chromeStore,
          searchStore,
          interactions: h.interactions,
        });
        const overlay = SearchTransitionOverlay(scope, {
          store: chromeStore,
          searchStore,
          navSearchHideSlot: navHandle.searchShiftSlot,
          interactions: h.interactions,
        });
        return [navHandle.node, overlay.node];
      },
      { viewport: 1, root: h.root },
    );
    flushAll();

    const slots = activeFlights.get(1)!.slots;
    const findQueryContainer = (query: string): NodeHandle => {
      const textNode = h.findA11yNodes(
        (spec) => spec.role === A11yRole.Label && spec.label === query,
      )[0];
      expect(textNode).toBeDefined();
      let cur = h.mock.core.engine.parent(textNode!);
      while (cur !== null && h.mock.getNodeVisual(cur)?.transform !== slots.searchTextShift) {
        cur = h.mock.core.engine.parent(cur);
      }
      expect(cur).not.toBeNull();
      return cur!;
    };

    // 1) Returning with leavingRect present: container MUST still anchor at destRect (not leavingRect)
    //    so `searchTextShift = translate(flight.current - dest)` never double-offsets off-screen.
    const idleQueryBox = findQueryContainer('离开关键词');
    const idleStyle = h.mock.getNodeStyle(idleQueryBox);
    const idleVisual = h.mock.getNodeVisual(idleQueryBox);
    expect(lpLength(idleStyle?.inset?.left)).toBe(314);
    expect(lpLength(idleStyle?.padding?.left)).toBe(44);
    expect(dimLength(idleStyle?.size?.width)).toBe(294);
    expect(lpLength(idleStyle?.inset?.top)).toBe(748);
    expect(dimLength(idleStyle?.size?.height)).toBe(60);
    expect(idleVisual?.transform).toBe(slots.searchTextShift);
    expect(idleVisual?.layer?.opacity).toBe(searchStore.flight.outputs()!.textAlpha);
    expect(idleVisual?.layer?.opacity).not.toBe(slots.searchBodyAlpha);

    // 2) Returning from Search results (leavingRect === null, compact dest height 44):
    //    keeps exact destRect vertical center and tracks live searchTextShift updates.
    chromeStore.sync({
      width: 390,
      height: 844,
      dpr: 2,
      safeTop: 44,
      safeRight: 0,
      safeBottom: 16,
      safeLeft: 0,
      dark: false,
      reduced: false,
      gpu: true,
      glassMode: 'liquid',
      route: 'home',
      fromRoute: 'search',
      fullscreen: false,
      unread: 0,
      pageScrollable: true,
      mini: null,
      nowMs: 32,
    });
    searchStore.setDraft('现场');
    startReturn(searchStore, 'results', [24, 160, 44, 44], [16, 44, 260, 48], '现场');
    flushAll();

    const resultsQueryBox = findQueryContainer('现场');
    const resultsStyle = h.mock.getNodeStyle(resultsQueryBox);
    const resultsVisual = h.mock.getNodeVisual(resultsQueryBox);
    expect(lpLength(resultsStyle?.inset?.left)).toBe(24);
    expect(lpLength(resultsStyle?.padding?.left)).toBe(44);
    expect(resultsStyle?.alignItems).toBe(h.mock.core.taffy.AlignItems.Center);
    expect(lpLength(resultsStyle?.inset?.top)).toBe(160);
    expect(dimLength(resultsStyle?.size?.height)).toBe(44);
    expect(resultsVisual?.transform).toBe(slots.searchTextShift);

    expect(
      h
        .walkSubtree(resultsQueryBox)
        .filter(
          (n) =>
            dimLength(h.mock.getNodeStyle(n)?.size?.width) === 14 &&
            h.mock.getNodeVisual(n)?.content?.some((op) => op.op === DrawOpKind.Picture),
        ),
    ).toHaveLength(1);
    expect(lpLength(resultsStyle?.padding?.right)).toBe(8);

    const midFlight: Matrix3 = [1, 0, -180, 0, 1, -420, 0, 0, 1];
    h.mock.core.engine.setSlot(slots.searchTextShift, midFlight);
    expect(h.mock.core.engine.getSlot(resultsVisual!.transform as SlotHandle<'matrix'>)).toEqual(
      midFlight,
    );

    activeApp.unmount();
    activeApp = null;
    h.assertZeroLeaks();
  });

  test('P0-09 & P1-02: SearchView uses 640dp/16dp/-6dp back offset, unified SearchMagnifier, iconScale/toneAlpha slots, and SearchTransitionOverlay separates Idle vs Results exit cleanly', () => {
    const h = setupHarness(1024, 768);
    activeHarness = h;

    const { records: activeFlights, counts } = observeFlights();

    // 1) Active SearchView in Results mode verifies 640dp width, 16dp input font, -6dp back offset,
    //    unified SearchMagnifier path, and iconScale/toneAlpha/navLight flight slot wiring.
    const store = createSearchStore(
      makeProjection({
        query: '鬼畜',
        draft: '鬼畜',
        activeTab: 'video',
        videos: makeVideos(2),
        total: 2,
      }),
      (intent) => h.intents.push(intent),
    );
    const frame = makeFrame(1024, 768, 24);
    const searchStore = createSearchStore();
    const chromeStore = createChromeStore({
      width: 390,
      height: 844,
      dpr: 2,
      safeTop: 44,
      safeRight: 0,
      safeBottom: 16,
      safeLeft: 0,
      dark: false,
      reduced: false,
      gpu: true,
      glassMode: 'liquid',
      route: 'home',
      fromRoute: null,
      fullscreen: false,
      unread: 0,
      pageScrollable: true,
      mini: null,
      nowMs: 0,
    });
    // Phone scrollable home has dark glass navLight=false; opening search passes navLight=false, searchLight=true!
    expect(chromeStore.navLight()).toBe(false);

    const addrSig = signal<SearchPageAddress>({
      route: 'search',
      w: 1024,
      h: 768,
      viewportHeight: 768,
      dpr: 2,
      top: 24,
      bottom: 24,
      mini: 0,
      safeLeft: 0,
      safeRight: 0,
      safeInsets: { top: 24, right: 0, bottom: 0, left: 0 },
      chrome: { glassMode: 'liquid', gpu: true },
      params: { query: '鬼畜' },
      settings: null,
      systemDark: false,
      fullscreen: false,
      reduced: false,
      loading: false,
      coarse: false,
      failed: false,
      generation: 'g-p09',
      snapshot: {
        frame,
        searchData: makeProjection({
          query: '鬼畜',
          draft: '鬼畜',
          activeTab: 'video',
          videos: makeVideos(2),
          total: 2,
        }),
        empty: false,
        hasGrid: true,
        next: false,
        pending: false,
        authenticated: true,
        userId: '1',
      },
    });

    activeApp = mountLimApp(
      (scope) =>
        mountSearchPage(scope, {
          address: addrSig,
          dark: signal(false),
          reduced: signal(false),
          interactions: h.interactions,
          stores: { search: store, chrome: chromeStore },
        }).node,
      { viewport: 1, root: h.root },
    );
    flushAll();

    const activeFlight = activeFlights.get(1)!;
    expect(activeFlight.spec.role).toBe('active');
    expect(activeFlight.spec.navLight).toBe(false);
    expect(activeFlight.spec.searchLight).toBe(true);
    expect(activeFlight.spec.iconBaseSize).toBe(20);
    expect(activeFlight.slots.iconScale).toBeDefined();
    expect(activeFlight.slots.toneAlpha).toBeDefined();

    // Expected 640dp centered bar on 976dp content frame -> fieldX = 24 + (976 - 640) / 2 = 192.
    const expectedFieldX = frame.x + (frame.width - 640) * 0.5;
    expect(activeFlight.spec.destRect[0]).toBeCloseTo(expectedFieldX + 44, 2);
    expect(activeFlight.spec.destRect[2]).toBeCloseTo(640 - 44, 2);

    // Results back button wrapper sits at `fieldX - 6` (`SEARCH_BAR_BACK_OFFSET_X`).
    const backBtn = h.findA11yNodes((s) => s.label === '返回')[0]!;
    const backWrapper = h.mock.core.engine.parent(backBtn)!;
    expect(h.mock.getNodeStyle(backWrapper)?.position).toBe(h.mock.core.taffy.Position.Relative);
    expect(lpLength(h.mock.getNodeStyle(backWrapper)?.inset?.left)).toBe(-6);
    const companionRow = h.mock.core.engine.parent(backWrapper)!;
    expect(dimLength(h.mock.getNodeStyle(companionRow)?.size?.width)).toBe(640);
    expect(h.mock.getNodeStyle(companionRow)?.justifyContent).toBe(
      h.mock.core.taffy.JustifyContent.FlexStart,
    );

    // Input text uses 16dp font size.
    expect(h.findDrawTextFontSize('鬼畜')).toBe(16);

    // Unified SearchMagnifier SVG path is mounted inside SearchBarSection.
    const allSearchNodes = h.walkSubtree(h.root);
    expect(
      allSearchNodes.some((n) =>
        (h.mock.getNodeVisual(n)?.content ?? []).some(
          (op) =>
            op.op === 'shape' &&
            op.geometry !== undefined &&
            op.geometry !== null &&
            op.geometry.kind === 'Path' &&
            'svg' in op.geometry &&
            op.geometry.svg === SEARCH_MAGNIFIER_SVG,
        ),
      ),
    ).toBe(true);

    activeApp.unmount();
    activeApp = null;
    h.assertZeroLeaks();

    let bodyImage!: SlotHandle<'image'>;
    // 2) SearchTransitionOverlay: Idle close retains 16dp placeholder, right × glass button + shadow,
    //    captured body, and zero left back button; Results close retains left ← back at -6dp
    //    and NEVER renders right × glass button!
    activeFlights.clear();
    counts.created = 0;
    chromeStore.sync({
      width: 390,
      height: 844,
      dpr: 2,
      safeTop: 44,
      safeRight: 0,
      safeBottom: 16,
      safeLeft: 0,
      dark: false,
      reduced: false,
      gpu: true,
      glassMode: 'liquid',
      route: 'home',
      fromRoute: 'search',
      fullscreen: false,
      unread: 0,
      pageScrollable: true,
      mini: null,
      nowMs: 16,
    });
    startReturn(searchStore, 'idle', [314, 748, 60, 60], [16, 200, 294, 52], '');

    let navHandle!: ReturnType<typeof NavigationBar>;
    activeApp = mountLimApp(
      (scope) => {
        navHandle = NavigationBar(scope, {
          store: chromeStore,
          searchStore,
          interactions: h.interactions,
        });
        const overlay = SearchTransitionOverlay(scope, {
          store: chromeStore,
          searchStore,
          navSearchHideSlot: navHandle.searchShiftSlot,
          interactions: h.interactions,
        });
        bodyImage = overlay.leavingSnapshotSlot;
        h.mock.core.engine.setSlot(
          bodyImage,
          Object.freeze({ __limBrand: 'ImageHandle' as const }) as ImageHandle,
        );
        return [navHandle.node, overlay.node];
      },
      { viewport: 1, root: h.root },
    );
    flushAll();

    const retFlight = activeFlights.get(1)!;
    expect(retFlight.spec.role).toBe('returning');
    expect(retFlight.spec.navLight).toBe(false);
    expect(retFlight.spec.searchLight).toBe(true);
    expect(retFlight.spec.iconBaseSize).toBe(25);
    expect(retFlight.slots.iconScale).toBeDefined();
    expect(retFlight.slots.toneAlpha).toBeDefined();

    // Idle exit displays 16dp placeholder + leaving history & hot discovery snapshot!
    const idleTexts = h.collectTexts();
    expect(idleTexts).toContain(SEARCH_PLACEHOLDER);
    const frozenBody = () =>
      h
        .walkSubtree(h.root)
        .flatMap((n) => h.mock.getNodeVisual(n)?.content ?? [])
        .filter((op) => op.op === DrawOpKind.Image);
    expect(frozenBody()).toHaveLength(1);
    expect(frozenBody()[0]).toMatchObject({ source: bodyImage, dst: { width: 390, height: 844 } });
    expect(idleTexts).toEqual([SEARCH_PLACEHOLDER, SEARCH_PLACEHOLDER]); // recorded text and its accessibility label
    expect(h.findDrawTextFontSize(SEARCH_PLACEHOLDER)).toBe(16);

    // Idle exit has right × glass button at x = 16 + 294 + 12 = 322, NO left ← back button at x = 16 - 50!
    const overlayRoot = h.mock.core.engine.children(h.root)[1]!;
    const idleNodes = h.walkSubtree(overlayRoot);
    expect(
      idleNodes.some((n) => lpLength(h.mock.getNodeStyle(n)?.inset?.left) === 16 + 294 + 12),
    ).toBe(true);
    expect(idleNodes.some((n) => lpLength(h.mock.getNodeStyle(n)?.inset?.left) === 16 - 50)).toBe(
      false,
    );

    // Switch returningSearch to Results mode: renders left ← back at lr.x - 50 (-6dp offset),
    // real 16dp query, captured results, and NEVER renders right × button at lr.x + lr.w + 12!
    chromeStore.sync({
      width: 390,
      height: 844,
      dpr: 2,
      safeTop: 44,
      safeRight: 0,
      safeBottom: 16,
      safeLeft: 0,
      dark: false,
      reduced: false,
      gpu: true,
      glassMode: 'liquid',
      route: 'home',
      fromRoute: 'search',
      fullscreen: false,
      unread: 0,
      pageScrollable: true,
      mini: null,
      nowMs: 32,
    });
    startReturn(searchStore, 'results', [314, 748, 60, 60], [60, 60, 314, 48], '结果离场词');
    flushAll();

    const resultsTexts = h.collectTexts();
    expect(resultsTexts).toContain('结果离场词');
    expect(frozenBody()).toHaveLength(1);
    expect(frozenBody()[0]).toMatchObject({ source: bodyImage, dst: { width: 390, height: 844 } });
    expect(resultsTexts).toEqual(['结果离场词', '结果离场词']); // recorded text and its accessibility label
    expect(resultsTexts).not.toContain('离场历史项');

    const resultsNodes = h.walkSubtree(overlayRoot);
    // Left ← back button at leavingRect.x - 44 - 6 = 10dp!
    expect(resultsNodes.some((n) => lpLength(h.mock.getNodeStyle(n)?.inset?.left) === 10)).toBe(
      true,
    );
    // Right × close button MUST NOT exist in Results exit!
    expect(
      resultsNodes.some((n) => lpLength(h.mock.getNodeStyle(n)?.inset?.left) === 60 + 314 + 12),
    ).toBe(false);

    activeApp.unmount();
    activeApp = null;
    h.assertZeroLeaks();
  });

  test('C1-1 / C2-11: SearchTransitionOverlay renders pure-TS frozen leavingSnapshotSlot DrawOp::Image for Idle (+16dp clipped below bar) & Results (0..splitY bg mask + splitY..h snapshot under searchBgAlpha) with live searchStore draft and zero leaks', () => {
    const h = setupHarness(390, 844);
    activeHarness = h;

    const { records: activeFlights } = observeFlights();

    const searchStore = createSearchStore(
      makeProjection({ query: '', draft: '实时草稿关键词', editing: true }),
      (intent) => h.intents.push(intent),
    );
    const chromeStore = createChromeStore({
      width: 390,
      height: 844,
      dpr: 2,
      safeTop: 44,
      safeRight: 0,
      safeBottom: 16,
      safeLeft: 0,
      dark: false,
      reduced: false,
      gpu: true,
      glassMode: 'liquid',
      route: 'home',
      fromRoute: null,
      fullscreen: false,
      unread: 0,
      pageScrollable: true,
      mini: null,
      nowMs: 0,
    });
    searchStore.syncRoute('home', true, false);

    let navHandle!: ReturnType<typeof NavigationBar>;
    let overlayHandle!: ReturnType<typeof SearchTransitionOverlay>;
    activeApp = mountLimApp(
      (scope) => {
        navHandle = NavigationBar(scope, {
          store: chromeStore,
          searchStore,
          interactions: h.interactions,
        });
        overlayHandle = SearchTransitionOverlay(scope, {
          store: chromeStore,
          searchStore,
          navSearchHideSlot: navHandle.searchShiftSlot,
          interactions: h.interactions,
        });
        return [navHandle.node, overlayHandle.node];
      },
      { viewport: 1, root: h.root },
    );
    flushAll();

    // 1. leavingSnapshotSlot MUST be allocated in outer scope immediately on mount (even while inactive!).
    expect(overlayHandle.leavingSnapshotSlot).toBeDefined();
    expect(overlayHandle.leavingSnapshotSlot.kind).toBe(SlotKind.Image);
    expect(h.mock.core.engine.getSlot(overlayHandle.leavingSnapshotSlot)).toBeNull();

    expect(overlayHandle.searchHeaderHideSlot?.kind).toBe(SlotKind.Matrix);
    expect(h.mock.core.engine.getSlot(overlayHandle.searchHeaderHideSlot)).toEqual([
      1, 0, 0, 0, 1, 0, 0, 0, 1,
    ]);
    expect(searchStore.headerHideSlot()).toBe(overlayHandle.searchHeaderHideSlot);

    // Populate a frozen snapshot image handle before activating Idle returning flight.
    const fakeSnapshot = Object.freeze({ __limBrand: 'ImageHandle' as const }) as ImageHandle;
    h.mock.core.engine.setSlot(overlayHandle.leavingSnapshotSlot, fakeSnapshot);

    chromeStore.sync({
      width: 390,
      height: 844,
      dpr: 2,
      safeTop: 44,
      safeRight: 0,
      safeBottom: 16,
      safeLeft: 0,
      dark: false,
      reduced: false,
      gpu: true,
      glassMode: 'liquid',
      route: 'home',
      fromRoute: 'search',
      fullscreen: false,
      unread: 0,
      pageScrollable: true,
      mini: null,
      nowMs: 16,
    });
    startReturn(searchStore, 'idle', [314, 748, 60, 60], [16, 200, 294, 52], '');
    flushAll();

    const retFlight = activeFlights.get(1)!;
    expect(retFlight.slots.searchBgAlpha).toBeDefined();
    expect(retFlight.slots.searchBgAlpha?.kind).toBe(SlotKind.Scalar);

    // The visible TS draft belongs to this departure, including after a late edit.
    expect(searchStore.flight.leaving()).toMatchObject({ mode: 'idle', draft: '实时草稿关键词' });
    searchStore.setDraft('迟到的输入');
    flushAll();
    expect(searchStore.flight.leaving()?.draft).toBe('实时草稿关键词');
    const idleTexts = h.collectTexts();
    expect(idleTexts).toContain('实时草稿关键词');
    expect(idleTexts).toEqual(['实时草稿关键词', '实时草稿关键词']); // recorded text and its accessibility label
    expect(h.findDrawTextFontSize('实时草稿关键词')).toBe(16);

    // Idle frozen snapshot node clips below leavingRect bottom (200 + 52 = 252) with searchBodyShift + searchBodyAlpha.
    const overlayRoot = h.mock.core.engine.children(h.root)[1]!;
    const idleNodes = h.walkSubtree(overlayRoot);
    const idleFrozenNode = idleNodes.find((n) => {
      const vis = h.mock.getNodeVisual(n);
      const op = vis?.content?.[0];
      return op?.op === DrawOpKind.Image && op.source === overlayHandle.leavingSnapshotSlot;
    });
    expect(idleFrozenNode).toBeDefined();
    const idleFrozenVis = h.mock.getNodeVisual(idleFrozenNode!)!;
    expect(idleFrozenVis.clip).toBe(ClipScope.Content);
    expect(idleFrozenVis.transform).toBe(retFlight.slots.searchBodyShift);
    expect(idleFrozenVis.layer?.opacity).toBe(retFlight.slots.searchBodyAlpha);
    expect(idleFrozenVis.shape).toEqual({
      kind: NodeShapeKind.Rect,
      rect: { x: 0, y: 252, width: 390, height: 844 - 252 },
    });

    // 2. Switch to Results close: pure-TS 0..splitY palette().bg mask + splitY..h DrawOp::Image under searchBgAlpha.
    chromeStore.sync({
      width: 390,
      height: 844,
      dpr: 2,
      safeTop: 44,
      safeRight: 0,
      safeBottom: 16,
      safeLeft: 0,
      dark: false,
      reduced: false,
      gpu: true,
      glassMode: 'liquid',
      route: 'home',
      fromRoute: 'search',
      fullscreen: false,
      unread: 0,
      pageScrollable: true,
      mini: null,
      nowMs: 32,
    });
    startReturn(searchStore, 'results', [314, 748, 60, 60], [60, 60, 314, 48], '冻结结果查询');
    flushAll();

    const expectedSplitY = 60 + 48 + 6; // 114
    const resultsNodes = h.walkSubtree(overlayRoot);
    const resultsBgWrap = resultsNodes.find(
      (n) => h.mock.getNodeVisual(n)?.layer?.opacity === retFlight.slots.searchBgAlpha,
    );
    expect(resultsBgWrap).toBeDefined();
    const bgWrapChildren = h.mock.core.engine.children(resultsBgWrap!);
    expect(bgWrapChildren).toHaveLength(2);
    const [topMaskNode, frozenResultsNode] = bgWrapChildren;
    expect(dimLength(h.mock.getNodeStyle(topMaskNode!)?.size?.height)).toBe(expectedSplitY);
    expect(h.mock.getNodeVisual(topMaskNode!)?.content?.[0]).toMatchObject({
      op: DrawOpKind.Shape,
      paint: { color: color4f(LIGHT_PALETTE.bg) },
    });
    const frozenResultsVis = h.mock.getNodeVisual(frozenResultsNode!)!;
    expect(frozenResultsVis.clip).toBe(ClipScope.Content);
    expect(frozenResultsVis.shape).toEqual({
      kind: NodeShapeKind.Rect,
      rect: { x: 0, y: expectedSplitY, width: 390, height: 844 - expectedSplitY },
    });
    expect(frozenResultsVis.content?.[0]).toMatchObject({
      op: DrawOpKind.Image,
      source: overlayHandle.leavingSnapshotSlot,
    });
    // Results exit keeps left ← back button at 10dp and NEVER renders right × button at 386dp.
    expect(resultsNodes.some((n) => lpLength(h.mock.getNodeStyle(n)?.inset?.left) === 10)).toBe(
      true,
    );
    expect(
      resultsNodes.some((n) => lpLength(h.mock.getNodeStyle(n)?.inset?.left) === 60 + 314 + 12),
    ).toBe(false);

    // 3. Deactivate returningSearch -> inner Show unmounts with zero SlotInUse while outer leavingSnapshotSlot stays valid!
    chromeStore.sync({
      width: 390,
      height: 844,
      dpr: 2,
      safeTop: 44,
      safeRight: 0,
      safeBottom: 16,
      safeLeft: 0,
      dark: false,
      reduced: false,
      gpu: true,
      glassMode: 'liquid',
      route: 'home',
      fromRoute: null,
      fullscreen: false,
      unread: 0,
      pageScrollable: true,
      mini: null,
      nowMs: 320,
    });
    searchStore.syncRoute('home', true, false);
    flushAll();
    expect(overlayHandle.active()).toBe(false);
    expect(h.mock.core.engine.getSlot(overlayHandle.leavingSnapshotSlot)).toBe(fakeSnapshot);

    activeApp.unmount();
    expect(searchStore.headerHideSlot()).toBeNull();
    activeApp = null;
    h.assertZeroLeaks();
  });

  test('C2-13: SearchTransitionOverlay resolves dynamic pill glass mode from max(destAreaPx, leavingAreaPx) envelope to prevent DPR=3 software tint->blur jump', () => {
    const h = setupHarness(480, 844);
    activeHarness = h;

    const paints = spyOn(h.mock.core.skia, 'bindShaderPaint');
    // Software rendering at DPR=3:
    // - destRect 60x60 => 60*60*9 = 32,400 px² (<= 180,000 => blur)
    // - leavingRect 420x52 => 420*52*9 = 196,560 px² (> 180,000 => tint!)
    // Pill MUST resolve 'tint' (zero DrawOp::Backdrop) so frame 0 matches SearchBarSection without tint->blur flash!
    const searchStore = createSearchStore();
    const chromeStore = createChromeStore({
      width: 480,
      height: 844,
      dpr: 3,
      safeTop: 44,
      safeRight: 0,
      safeBottom: 16,
      safeLeft: 0,
      dark: false,
      reduced: false,
      gpu: false,
      glassMode: 'auto',
      route: 'home',
      fromRoute: 'search',
      fullscreen: false,
      unread: 0,
      pageScrollable: true,
      mini: null,
      nowMs: 16,
    });
    startReturn(searchStore, 'idle', [390, 748, 60, 60], [16, 200, 420, 52], '');

    let navHandle!: ReturnType<typeof NavigationBar>;
    activeApp = mountLimApp(
      (scope) => {
        navHandle = NavigationBar(scope, {
          store: chromeStore,
          searchStore,
          interactions: h.interactions,
        });
        const overlay = SearchTransitionOverlay(scope, {
          store: chromeStore,
          searchStore,
          navSearchHideSlot: navHandle.searchShiftSlot,
          interactions: h.interactions,
        });
        return [navHandle.node, overlay.node];
      },
      { viewport: 1, root: h.root },
    );
    flushAll();

    const overlayRoot = h.mock.core.engine.children(h.root)[1]!;
    // Find the pill GlassSurface container anchored at destRect (left = 390, top = 748)
    const pillContainer = h
      .walkSubtree(overlayRoot)
      .find(
        (n) =>
          lpLength(h.mock.getNodeStyle(n)?.inset?.left) === 390 &&
          lpLength(h.mock.getNodeStyle(n)?.inset?.top) === 748 &&
          h.mock.core.engine.children(n).length >= 2,
      );
    expect(pillContainer).toBeDefined();
    const pillHasBackdrop = h
      .walkSubtree(pillContainer!)
      .some((n) => h.mock.getNodeVisual(n)?.underlay?.some((op) => op.op === DrawOpKind.Backdrop));
    expect(pillHasBackdrop).toBe(false);

    const blurOpacity = () => {
      flushMockMappings();
      const plate = h
        .walkSubtree(pillContainer!)
        .map((n) => h.mock.getNodeVisual(n)?.layer)
        .find((layer) => layer?.backdrop);
      expect(plate).toBeDefined();
      return h.mock.core.engine.getSlot(plate!.opacity as SlotHandle<'scalar'>);
    };
    const shaderTints = (root: NodeHandle) => {
      const used = new Set<unknown>(
        h
          .walkSubtree(root)
          .flatMap((n) =>
            (h.mock.getNodeVisual(n)?.content ?? []).flatMap((op) =>
              op.op === DrawOpKind.Shape ? [op.paint] : [],
            ),
          ),
      );
      return paints.mock.calls.flatMap(([spec], idx) => {
        if (
          !used.has(paints.mock.results[idx]!.value) ||
          spec.paint?.style ||
          !spec.uniforms?.u_tone
        )
          return [];
        const engine = h.mock.core.engine;
        return [
          {
            from: engine.getSlot(spec.uniforms.u_from as SlotHandle<'vec4'>),
            to: engine.getSlot(spec.uniforms.u_to as SlotHandle<'vec4'>),
            tone: engine.getSlot(spec.uniforms.u_tone as SlotHandle<'scalar'>),
          },
        ];
      });
    };
    expect(blurOpacity()).toBe(0);
    const navTints = shaderTints(
      h
        .walkSubtree(h.root)
        .find((n) => h.mock.getNodeVisual(n)?.transform === navHandle.searchShiftSlot)!,
    );
    const [pill] = shaderTints(pillContainer!);
    expect(pill?.tone).toBe(1);
    expect(pill?.to[3]).toBe(212 / 255);
    expect(pill?.from[3]).toBe(81 / 255);
    expect(
      navTints.some((t) => t.tone === 0 && t.from.every((v, i) => v === pill!.from[i])),
    ).toBeTrue();
    stepMockTweens(0.056);
    expect(blurOpacity()).toBeGreaterThan(0);
    expect(blurOpacity()).toBeLessThan(1);
    stepMockTweens(0.224);
    expect(blurOpacity()).toBe(1);
    expect(shaderTints(pillContainer!)[0]!.tone).toBe(0);
    paints.mockRestore();

    // When leavingRect area at DPR=2 is small (294*52*4 = 61,152 <= 180,000), software auto cleanly uses blur!
    chromeStore.sync({
      width: 390,
      height: 844,
      dpr: 2,
      safeTop: 44,
      safeRight: 0,
      safeBottom: 16,
      safeLeft: 0,
      dark: false,
      reduced: false,
      gpu: false,
      glassMode: 'auto',
      route: 'home',
      fromRoute: 'search',
      fullscreen: false,
      unread: 0,
      pageScrollable: true,
      mini: null,
      nowMs: 32,
    });
    startReturn(searchStore, 'idle', [314, 748, 60, 60], [16, 200, 294, 52], '');
    flushAll();

    const smallPillContainer = h
      .walkSubtree(overlayRoot)
      .find(
        (n) =>
          lpLength(h.mock.getNodeStyle(n)?.inset?.left) === 314 &&
          lpLength(h.mock.getNodeStyle(n)?.inset?.top) === 748 &&
          h.mock.core.engine.children(n).length >= 2,
      );
    expect(smallPillContainer).toBeDefined();
    const smallPillHasBackdrop = h
      .walkSubtree(smallPillContainer!)
      .some((n) => h.mock.getNodeVisual(n)?.underlay?.some((op) => op.op === DrawOpKind.Backdrop));
    expect(smallPillHasBackdrop).toBe(true);

    activeApp.unmount();
    activeApp = null;
    h.assertZeroLeaks();
  });
});
