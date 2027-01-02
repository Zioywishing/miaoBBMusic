import { afterEach, describe, expect, test } from 'bun:test';
import {
  flushAll,
  flushDeferredDisposals,
  mountLimApp,
  signal,
  type LimChild,
  type MountedLimApp,
  type Scope,
} from '@lim/signals-runtime';
import {
  taffy,
  type Dim,
  type LimCoreGlobal,
  type Matrix3,
  type NodeHandle,
  type ReactivePictureHandle,
  type SlotHandle,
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
import { computeVirtualSyncThreshold, type VirtualListController } from '../../components';
import type { LoadFailure } from '../../contracts/loadFailure';
import type {
  FavoritesCloudFolderCapabilities,
  FavoritesCloudFolderItemProjection,
  FavoritesCloudProjection,
  FavoritesLocalFolderItemProjection,
  FavoritesLocalProjection,
  FavoritesPgcProjection,
  FavoritesPgcSeasonItem,
  FavoritesPickerProjection,
  FavoritesProjection,
  FavoritesTimelineDayProjection,
  FavoritesTimelineEpisodeItem,
  FavoritesTimelineProjection,
} from '../../contracts/favorites';
import type { LibraryVideoItemProjection } from '../../contracts/library';
import type { PageFrame } from '../../contracts/page';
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
  createFavoritesStore,
  filterAndSortLocalVideos,
  sliceTimelineDayWindow,
} from '../../stores/favorites';
import { createTsOverlayStore, type TsOverlayStore } from '../../stores/overlay';
import { DARK_PALETTE, LIGHT_PALETTE, color4f, edgeMargin } from '../../theme/tokens';
import {
  FAVORITES_CLOUD_RAIL_WIDTH,
  FAVORITES_MAX_WIDTH,
  FAVORITES_PICKER_MAX_WIDTH,
  FavoritesView,
  PGC_TIMELINE_DAY_SKELETON_COUNT,
  computeFavoritesContentGeometry,
  computeLocalRailWidth,
  computePgcSeasonColumns,
  computePgcTimelineColumns,
  computeVideoGridColumns,
  computeVideoRowHeight,
  mountFavoritesPage,
  type FavoritesPageAddress,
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
  const edge = edgeMargin(width);
  const rail = width > 750 ? 60 + edge : 0;
  const left = edge + rail;
  const available = Math.max(1, width - left - edge);
  const contentWidth = Math.min(available, FAVORITES_MAX_WIDTH);
  const x = left + (available - contentWidth) * 0.5;
  const top = 52 + edge;
  const bottom = width <= 750 ? 84 : 0;
  return {
    x,
    y: top,
    width: contentWidth,
    height: Math.max(1, height - top - bottom),
    top: 24,
    bottom,
  };
}

function makeVideo(
  index: number,
  overrides: Partial<LibraryVideoItemProjection> = {},
): LibraryVideoItemProjection {
  const unavailable = overrides.unavailable ?? false;
  const canOpen = overrides.canOpen ?? true;
  return {
    index,
    id: `BV1fav${index}`,
    mediaKey: `BV1fav${index}`,
    coverAsset: `m:${100 + index}`,
    title: `收藏视频标题 #${index + 1}`,
    author: `UP主${index + 1}`,
    authorId: `${20000 + index}`,
    durationMs: (index + 1) * 120_000,
    positionMs: index === 0 ? 54_000 : 0,
    playCount: 85_000,
    watchedAtMs: 1_735_600_000_000 - index * 86_400_000,
    order: 1000 - index,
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

function makeLocalFolder(
  id: string,
  title: string,
  overrides: Partial<FavoritesLocalFolderItemProjection> = {},
): FavoritesLocalFolderItemProjection {
  return {
    id,
    title,
    mediaCount: 12,
    coverAsset: `m:folder-${id}`,
    active: false,
    isPrivate: false,
    canRename: true,
    canDelete: true,
    canCreateChild: true,
    canExportM3u8: true,
    canExportJson: false,
    ...overrides,
  };
}

function makeCloudCaps(
  overrides: Partial<FavoritesCloudFolderCapabilities> = {},
): FavoritesCloudFolderCapabilities {
  return {
    canEditTitle: true,
    canEditIntro: true,
    canTogglePrivacy: true,
    canDelete: true,
    canUnsubscribe: false,
    canImportLocal: true,
    canExportM3u8: true,
    canRefresh: true,
    ...overrides,
  };
}

function makeCloudFolder(
  id: string,
  title: string,
  overrides: Partial<FavoritesCloudFolderItemProjection> = {},
): FavoritesCloudFolderItemProjection {
  const ownership = overrides.ownership ?? 'created';
  const subscribed = ownership === 'collected';
  return {
    id,
    title,
    intro: '同步自 B 站云端的高质量技术与纪录片合集',
    ownerName: subscribed ? '合集创建者' : '我自己',
    mediaCount: 12,
    coverAsset: `m:folder-${id}`,
    active: false,
    isPrivate: false,
    ownership,
    capabilities: subscribed
      ? makeCloudCaps({
          canEditTitle: false,
          canEditIntro: false,
          canTogglePrivacy: false,
          canDelete: false,
          canUnsubscribe: true,
        })
      : makeCloudCaps(),
    ...overrides,
  };
}

function makeLocalProjection(
  overrides: Partial<FavoritesLocalProjection> = {},
): FavoritesLocalProjection {
  return {
    folders: [
      makeLocalFolder('local-default', '默认收藏夹', { active: true, mediaCount: 3 }),
      makeLocalFolder('local-music', '精选音乐', { mediaCount: 8, coverAsset: '' }),
    ],
    activeFolderId: 'local-default',
    hasFolderParam: true,
    ancestry: [{ id: 'local-default', name: '默认收藏夹' }],
    canCreate: true,
    canCreateChild: true,
    canExportJson: false,
    canExportM3u8: true,
    childFolders: [
      { id: 'sub-1', name: 'Rust 教程' },
      { id: 'sub-2', name: '音频工程' },
    ],
    videos: [
      makeVideo(0, {
        title: 'Rust 异步引擎实战',
        author: '系统架构师',
        durationMs: 300_000,
      }),
      makeVideo(1, {
        title: 'Skia 渲染管线解析',
        author: '图形研究员',
        durationMs: 900_000,
      }),
      makeVideo(2, {
        title: '已下架旧视频',
        author: '归档账号',
        durationMs: 120_000,
        unavailable: true,
        canOpen: false,
        canRemove: true,
        coverAsset: '',
      }),
    ],
    loading: false,
    folderLoading: false,
    ...overrides,
  };
}

function makeCloudProjection(
  overrides: Partial<FavoritesCloudProjection> = {},
): FavoritesCloudProjection {
  return {
    external: false,
    folders: [
      makeCloudFolder('1001', '我的默认云端夹', {
        active: true,
        isPrivate: false,
        ownership: 'created',
        mediaCount: 24,
      }),
      makeCloudFolder('1002', '私密灵感库', {
        isPrivate: true,
        ownership: 'created',
        mediaCount: 6,
      }),
      makeCloudFolder('2001', '前端大合集', {
        ownership: 'collected',
        mediaCount: 42,
        coverAsset: '',
      }),
    ],
    activeFolderId: '1001',
    hasFolderParam: true,
    detailTitle: '我的默认云端夹',
    detailOwnerName: '',
    detailSubscribed: false,
    detailIntro: '同步自 B 站云端的高质量技术与纪录片合集',
    detailPrivate: true,
    mediaCount: 24,
    canCreate: true,
    detailCapabilities: makeCloudCaps(),
    keyword: '',
    activeOrder: 'mtime',
    videos: [
      makeVideo(0, {
        id: 'BV1cloud0',
        mediaKey: 'BV1cloud0',
        title: '云端精选一',
        authorId: '88001',
      }),
      makeVideo(1, {
        id: 'BV1cloud1',
        mediaKey: 'BV1cloud1',
        title: '云端精选二',
        authorId: '88002',
      }),
    ],
    resourcesError: false,
    loading: false,
    hasMore: true,
    ...overrides,
  };
}

function makePickerProjection(
  overrides: Partial<FavoritesPickerProjection> = {},
): FavoritesPickerProjection {
  return {
    cloud: true,
    kind: 'pick',
    organize: false,
    sourceTitle: '待收藏视频：深入理解响应式信号',
    canSubmit: true,
    canCancel: true,
    canCreate: true,
    error: false,
    loading: false,
    pending: false,
    rows: [
      {
        index: 0,
        id: 'pick-1',
        title: '默认收藏夹',
        mediaCount: 18,
        checked: true,
        isPrivate: false,
        disabled: false,
      },
      {
        index: 1,
        id: 'pick-2',
        title: '私密收藏夹',
        mediaCount: 3,
        checked: false,
        isPrivate: true,
        disabled: false,
      },
      {
        index: 2,
        id: 'pick-3',
        title: '已满收藏夹',
        mediaCount: 999,
        checked: false,
        isPrivate: false,
        disabled: true,
      },
    ],
    ...overrides,
  };
}

function makePgcSeason(
  index: number,
  overrides: Partial<FavoritesPgcSeasonItem> = {},
): FavoritesPgcSeasonItem {
  return {
    index,
    seasonId: `${40000 + index}`,
    mediaKey: `ss${40000 + index}`,
    title: `追番作品第 ${index + 1} 季`,
    coverAsset: `m:pgc-${index}`,
    seasonTypeName: '番剧',
    indexShow: '全12话',
    rawProgress: index === 0 ? '看到第 5 话 12:30' : '',
    followStatus: 2,
    ...overrides,
  };
}

function makePgcProjection(
  overrides: Partial<FavoritesPgcProjection> = {},
): FavoritesPgcProjection {
  return {
    authRequired: false,
    followType: 1,
    followStatus: 0,
    total: 2,
    loading: false,
    hasMore: false,
    items: [makePgcSeason(0), makePgcSeason(1)],
    ...overrides,
  };
}

function makeTimelineEpisode(
  index: number,
  overrides: Partial<FavoritesTimelineEpisodeItem> = {},
): FavoritesTimelineEpisodeItem {
  return {
    index,
    mediaKey: index === 0 ? 'ep90001' : 'ss90002',
    title: `新番排期作品 #${index + 1}`,
    coverAsset: `m:tl-${index}`,
    pubTime: index === 0 ? '18:00' : '23:30',
    stateText: index === 0 ? '更新至 第 8 话' : '第 9 话 · 待开播',
    published: index === 0,
    followsText: '128.4 万追番',
    ...overrides,
  };
}

function makeTimelineDays(): readonly FavoritesTimelineDayProjection[] {
  return [
    { date: '12-29', dayOfWeek: 2, isToday: false, episodeCount: 3 },
    { date: '12-30', dayOfWeek: 3, isToday: false, episodeCount: 4 },
    { date: '12-31', dayOfWeek: 4, isToday: true, episodeCount: 2 },
    { date: '01-01', dayOfWeek: 5, isToday: false, episodeCount: 5 },
  ];
}

function makeTimelineProjection(
  overrides: Partial<FavoritesTimelineProjection> = {},
): FavoritesTimelineProjection {
  return {
    timelineType: 1,
    selectedDate: '12-31',
    days: makeTimelineDays(),
    loading: false,
    items: [makeTimelineEpisode(0), makeTimelineEpisode(1)],
    ...overrides,
  };
}

function makeProjection(overrides: Partial<FavoritesProjection> = {}): FavoritesProjection {
  const mode = overrides.mode ?? 'local';
  return {
    mode,
    organize: false,
    authRequired: false,
    loading: false,
    pending: false,
    coarse: false,
    initialScrollY: 0,
    local: mode === 'local' ? makeLocalProjection() : null,
    cloud: mode === 'cloud' ? makeCloudProjection() : null,
    picker: mode === 'picker' ? makePickerProjection() : null,
    pgc: mode === 'pgc' ? makePgcProjection() : null,
    timeline: mode === 'timeline' ? makeTimelineProjection() : null,
    ...overrides,
  };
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
  readonly scrollThresholds: Map<number, number>;
  readonly activeElastics: Set<number>;
  readonly activeSprings: Set<number>;
  readonly activeMediaBindings: Map<number, MediaBindingRecord>;
  readonly activeCapabilities: Map<NodeHandle, number>;
  readonly intents: UiIntent[];
  readonly overlay: TsOverlayStore;
  findA11yNodes(predicate: (spec: LimA11yNodeSpec) => boolean): NodeHandle[];
  clickA11y(labelSubstring: string, opts?: { readonly secondary?: boolean }): NodeHandle;
  walkSubtree(node: NodeHandle): NodeHandle[];
  assertZeroLeaks(): void;
  cleanup(): void;
}

function setupHarness(width = 1280, height = 800): TestHarness {
  const mock = createStrictMockLimCore();
  g.__lim_core = mock.core;
  const root = mock.core.engine.createViewport(1, { width, height }, 2);

  const a11yNodes = new Map<NodeHandle, LimA11yNodeSpec>();
  const activeCapabilities = new Map<NodeHandle, number>();
  const activeScrolls = new Set<number>();
  const scrollThresholds = new Map<number, number>();
  const activeElastics = new Set<number>();
  const activeSprings = new Set<number>();
  const activeMediaBindings = new Map<number, MediaBindingRecord>();
  const intents: UiIntent[] = [];
  const overlay = createTsOverlayStore((intent) => {
    intents.push(intent);
  });

  const scrollOffsets = new Map<number, readonly [number, number]>();
  const springSlots = new Map<number, SlotHandle<'scalar'>>();
  const elasticSlots = new Map<
    number,
    { readonly slot: SlotHandle<'matrix'>; readonly px: number; readonly py: number }
  >();

  let nextScrollId = 1;
  let nextElasticId = 1;
  let nextSpringId = 1;
  let nextMediaId = 1;

  setTestUiIntentSink((intent) => {
    intents.push(intent);
  });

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

  g.__lim_motion = {
    createSpring(slot, params) {
      const id = nextSpringId++;
      activeSprings.add(id);
      springSlots.set(id, slot);
      mock.core.engine.setSlot(slot, params.initial ?? 0);
      return id;
    },
    setSpringTarget(id, target) {
      const slot = springSlots.get(id);
      if (slot) mock.core.engine.setSlot(slot, target);
    },
    snapSpring(id, value) {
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
      writeElasticMatrix(id, sx, sy, tx, ty);
    },
    impulseElastic() {},
    snapElastic(id, sx, sy, tx, ty) {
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
      if (prev === undefined) return false;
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

  function clickA11y(label: string, opts?: { readonly secondary?: boolean }): NodeHandle {
    const exact = findA11yNodes((spec) => spec.label === label);
    const matches =
      exact.length > 0
        ? exact
        : findA11yNodes((spec) => typeof spec.label === 'string' && spec.label.includes(label));
    expect(matches.length).toBeGreaterThan(0);
    const target = matches[0]!;
    expect(
      interactions.dispatchClick(target, {
        pointerId: 1,
        device: 'mouse',
        phase: 'up',
        viewportPos: [40, 40],
        downPos: [40, 40],
        localPos: [10, 10],
        timestampSecs: 1,
        shift: false,
        secondary: opts?.secondary === true,
      }),
    ).toBe(true);
    flushAll();
    return target;
  }

  function assertZeroLeaks(): void {
    flushDeferredDisposals();
    expect(mock.core.engine.children(root)).toHaveLength(0);
    expect(mock.core.engine.slotCount()).toBe(0);
    expect(mock.liveEffectCount()).toBe(0);
    expect(mock.liveReactiveCount()).toBe(0);
    expect(mock.livePictureCount()).toBe(0);
    expect(activeScrolls.size).toBe(0);
    expect(getPrimaryScrollId()).toBeNull();
    expect(activeElastics.size).toBe(0);
    expect(activeSprings.size).toBe(0);
    expect(activeMediaBindings.size).toBe(0);
    expect(activeCapabilities.size).toBe(0);
    expect(
      Array.from(a11yNodes.keys()).filter((node) => mock.core.engine.containsNode(node)),
    ).toHaveLength(0);
    expect(observedLayoutCount()).toBe(0);
  }

  function cleanup(): void {
    overlay.reset();
    setTestUiIntentSink(null);
    clearPrimaryScrolls();
    clearScrollOffsetObservers();
    clearTextInputHostListeners();
    interactions.clearAll();
    resetA11yRegistry();
    g.__lim_text_input = undefined;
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
    scrollThresholds,
    activeElastics,
    activeSprings,
    activeMediaBindings,
    activeCapabilities,
    intents,
    overlay,
    findA11yNodes,
    clickA11y,
    walkSubtree,
    assertZeroLeaks,
    cleanup,
  };
}

let activeApp: MountedLimApp | null = null;
let activeHarness: TestHarness | null = null;

function mountInHarness(h: TestHarness, render: (scope: Scope) => LimChild): MountedLimApp {
  return mountLimApp(render, { viewport: 1, root: h.root });
}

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
// 1. Store Unit Tests (`createFavoritesStore`, pure TS filter/sort/window & TsOverlayStore)
// ---------------------------------------------------------------------------

describe('createFavoritesStore', () => {
  test('folder labels follow the selected ancestry and react to parent renames', () => {
    const store = createFavoritesStore({ emitIntent: () => {}, queueVisible: () => true });
    function show(root: string) {
      store.sync(
        makeProjection({
          mode: 'local',
          local: makeLocalProjection({
            activeFolderId: 'local-music',
            ancestry: [
              { id: 'local-default', name: root },
              { id: 'local-music', name: '精选音乐' },
            ],
          }),
        }),
      );
    }
    show('默认收藏夹');
    expect(store.local()?.selectedPath).toBe('默认收藏夹 / 精选音乐');
    show('新名字');
    expect(store.local()?.selectedPath).toBe('新名字 / 精选音乐');
  });
  test('filters and sorts local videos 100% in TS with zero Rust intents, passes ids on playAll/enqueueAll, and supports reset()', () => {
    const emitted: UiIntent[] = [];
    const queueVisibleSig = signal(true);
    const overlay = createTsOverlayStore((i) => emitted.push(i));
    const store = createFavoritesStore(
      {
        emitIntent: (i) => emitted.push(i),
        queueVisible: queueVisibleSig,
        overlay,
      },
      makeProjection({ mode: 'local' }),
    );

    expect(store.mode()).toBe('local');
    expect(store.queueVisible()).toBe(true);
    expect(store.localQuery()).toBe('');
    expect(store.localSortId()).toBe('added');
    expect(store.localSortLabel()).toBe('默认顺序');
    expect(store.local()?.videos.map((v) => v.id)).toEqual(['BV1fav0', 'BV1fav1', 'BV1fav2']);

    // Unfiltered/default sort playAll omits ids.
    store.playAll();
    expect(emitted).toEqual([{ kind: 'favoritesAction', op: 'playAll' }]);
    emitted.length = 0;

    // Pure TS filtering: zero intents emitted!
    store.setLocalQuery('rust');
    expect(store.localQuery()).toBe('rust');
    expect(store.local()?.canClearQuery).toBe(true);
    expect(store.local()?.videos.map((v) => v.id)).toEqual(['BV1fav0']);
    expect(emitted).toEqual([]);

    // Pure TS sorting by duration descending: zero intents emitted!
    store.setLocalQuery('');
    store.setLocalSort('duration');
    expect(store.localSortId()).toBe('duration');
    expect(store.localSortLabel()).toBe('时长');
    expect(store.localSortChoices().find((c) => c.id === 'duration')?.active).toBe(true);
    expect(store.local()?.videos.map((v) => v.id)).toEqual(['BV1fav1', 'BV1fav0', 'BV1fav2']);
    expect(emitted).toEqual([]);

    // Filtered/sorted playAll & enqueueAll send ordered playable ids (excluding unavailable).
    store.playAll();
    store.enqueueAll();
    expect(emitted).toEqual([
      { kind: 'favoritesAction', op: 'playAll', ids: ['BV1fav1', 'BV1fav0'] },
      { kind: 'favoritesAction', op: 'enqueueAll', ids: ['BV1fav1', 'BV1fav0'] },
    ]);
    emitted.length = 0;

    // Pure helper verifies title & author sorting stability.
    const rawVideos = makeLocalProjection().videos;
    expect(filterAndSortLocalVideos(rawVideos, '', 'title').map((v) => v.id)).toEqual([
      'BV1fav0',
      'BV1fav1',
      'BV1fav2',
    ]);
    expect(filterAndSortLocalVideos(rawVideos, '', 'author').map((v) => v.id)).toEqual([
      'BV1fav1',
      'BV1fav2',
      'BV1fav0',
    ]);

    // Prompt local query via TsOverlayStore updates localQuery with zero favoritesAction intent!
    store.promptLocalQuery();
    expect(overlay.activeKind()).toBe('input');
    expect(overlay.submitInput('图形研究员')).toBeNull();
    expect(store.localQuery()).toBe('图形研究员');
    expect(store.local()?.videos.map((v) => v.id)).toEqual(['BV1fav1']);
    expect(emitted.filter((i) => i.kind === 'favoritesAction')).toEqual([]);

    // Open sort menu via TsOverlayStore updates localSortId with zero favoritesAction intent!
    store.openSortMenu([10, 20, 100, 36]);
    expect(overlay.activeKind()).toBe('menu');
    expect(overlay.selectMenu(1)).toBe(true); // 'title'
    expect(store.localSortId()).toBe('title');
    expect(emitted.filter((i) => i.kind === 'favoritesAction')).toEqual([]);

    // Switching to another local folder clears localQuery; queueVisible tracks signal reactively.
    queueVisibleSig(false);
    expect(store.queueVisible()).toBe(false);
    store.sync(
      makeProjection({
        mode: 'local',
        local: makeLocalProjection({ activeFolderId: 'local-music' }),
      }),
    );
    expect(store.localQuery()).toBe('');
    expect(store.localSortId()).toBe('title');

    // reset() clears everything back to clean defaults.
    store.reset();
    expect(store.mode()).toBe('local');
    expect(store.local()).toBeNull();
    expect(store.localQuery()).toBe('');
    expect(store.localSortId()).toBe('added');
    expect(store.loadFailure()).toBeNull();
  });

  test('slices 7-day rolling PGC timeline window in TS and formats weekday labels', () => {
    const tenDays: FavoritesTimelineDayProjection[] = [
      { date: '12-26', dayOfWeek: 6, isToday: false, episodeCount: 1 },
      { date: '12-27', dayOfWeek: 7, isToday: false, episodeCount: 2 },
      { date: '12-28', dayOfWeek: 1, isToday: false, episodeCount: 3 },
      { date: '12-29', dayOfWeek: 2, isToday: false, episodeCount: 4 },
      { date: '12-30', dayOfWeek: 3, isToday: false, episodeCount: 5 },
      { date: '12-31', dayOfWeek: 4, isToday: true, episodeCount: 6 },
      { date: '01-01', dayOfWeek: 5, isToday: false, episodeCount: 7 },
      { date: '01-02', dayOfWeek: 6, isToday: false, episodeCount: 8 },
      { date: '01-03', dayOfWeek: 7, isToday: false, episodeCount: 9 },
      { date: '01-04', dayOfWeek: 1, isToday: false, episodeCount: 10 },
    ];

    const centered = sliceTimelineDayWindow(tenDays, '12-31');
    expect(centered.windowDays.map((d) => d.date)).toEqual([
      '12-28',
      '12-29',
      '12-30',
      '12-31',
      '01-01',
      '01-02',
      '01-03',
    ]);

    const store = createFavoritesStore(
      undefined,
      makeProjection({
        mode: 'timeline',
        timeline: makeTimelineProjection({
          selectedDate: '',
          days: tenDays,
        }),
      }),
    );
    const tl = store.timeline();
    expect(tl?.dayTabs).toHaveLength(7);
    expect(tl?.dayTabs.find((d) => d.active)?.label).toBe('今天 12-31');
    expect(tl?.dayTabs[0]?.label).toBe('周一 12-28');
    expect(tl?.dayTabs[6]?.label).toBe('周日 01-03');
    expect(tl?.countText).toBe('当日 6 部');
  });

  test('routes local/cloud folder menus, detail menus, folder select, createFolder, and PGC season menu through TsOverlayStore', () => {
    const emitted: UiIntent[] = [];
    const overlay = createTsOverlayStore((i) => emitted.push(i));
    const store = createFavoritesStore(
      { emitIntent: (i) => emitted.push(i), overlay },
      makeProjection({ mode: 'local' }),
    );
    const favIntents = () => emitted.filter((i) => i.kind === 'favoritesAction');

    // 1. Local folder menu: rename -> input validates empty -> submits renameLocalFolder
    store.openFolderMenu('local', 'local-default', [10, 20, 44, 44]);
    expect(overlay.activeKind()).toBe('menu');
    expect(overlay.selectMenu(0)).toBe(true);
    expect(overlay.activeKind()).toBe('input');
    expect(overlay.submitInput('   ')).toBe('收藏夹名称不能为空');
    expect(overlay.submitInput('重命名后的夹')).toBeNull();
    expect(favIntents()).toContainEqual({
      kind: 'favoritesAction',
      op: 'renameLocalFolder',
      folderId: 'local-default',
      name: '重命名后的夹',
    });

    // 2. Local folder menu: createChild -> input -> createLocalFolder with parentId
    emitted.length = 0;
    store.openFolderMenu('local', 'local-default');
    expect(overlay.selectMenu(1)).toBe(true);
    expect(overlay.submitInput('新子夹')).toBeNull();
    expect(favIntents()).toContainEqual({
      kind: 'favoritesAction',
      op: 'createLocalFolder',
      parentId: 'local-default',
      name: '新子夹',
    });

    // 3. Local detail menu: exportM3u8 & delete -> confirm -> deleteLocalFolder
    emitted.length = 0;
    store.openDetailMenu([10, 20, 44, 44]);
    expect(overlay.selectMenu(2)).toBe(true);
    expect(favIntents()).toContainEqual({
      kind: 'favoritesAction',
      op: 'exportFolderM3u8',
      scope: 'local',
      folderId: 'local-default',
    });

    emitted.length = 0;
    store.openDetailMenu('local');
    expect(overlay.selectMenu(3)).toBe(true);
    expect(overlay.activeKind()).toBe('confirm');
    expect(overlay.confirmActive()).toBe(true);
    expect(favIntents()).toContainEqual({
      kind: 'favoritesAction',
      op: 'deleteLocalFolder',
      folderId: 'local-default',
    });

    // 4. Folder select menu -> selectFolder
    emitted.length = 0;
    store.openFolderSelectMenu([10, 20, 144, 36]);
    expect(overlay.selectMenu(1)).toBe(true);
    expect(favIntents()).toEqual([
      {
        kind: 'favoritesAction',
        op: 'selectFolder',
        scope: 'local',
        folderId: 'local-music',
        replace: true,
      },
    ]);

    // 5. Cloud folder menus: editTitle, editIntro, togglePrivacy, importLocal, exportM3u8, delete, unsubscribe
    store.sync(makeProjection({ mode: 'cloud' }));
    emitted.length = 0;

    store.openFolderMenu('cloud', '1001');
    expect(overlay.selectMenu(0)).toBe(true); // 重命名
    expect(overlay.submitInput('新云端标题')).toBeNull();
    expect(favIntents()).toContainEqual({
      kind: 'favoritesAction',
      op: 'editCloudFolder',
      folderId: '1001',
      title: '新云端标题',
    });

    emitted.length = 0;
    store.openFolderMenu('cloud', '1001');
    expect(overlay.selectMenu(1)).toBe(true); // 编辑简介
    expect(overlay.submitInput('全新简介')).toBeNull();
    expect(favIntents()).toContainEqual({
      kind: 'favoritesAction',
      op: 'editCloudFolder',
      folderId: '1001',
      intro: '全新简介',
    });

    emitted.length = 0;
    store.openFolderMenu('cloud', '1001');
    expect(overlay.selectMenu(2)).toBe(true); // 设为私密 -> confirm
    expect(overlay.activeKind()).toBe('confirm');
    expect(overlay.confirmActive()).toBe(true);
    expect(favIntents()).toContainEqual({
      kind: 'favoritesAction',
      op: 'editCloudFolder',
      folderId: '1001',
      isPrivate: true,
    });

    emitted.length = 0;
    store.openFolderMenu('cloud', '1001');
    expect(overlay.selectMenu(3)).toBe(true); // 导入到本地
    expect(overlay.submitInput('本地副本')).toBeNull();
    expect(favIntents()).toContainEqual({
      kind: 'favoritesAction',
      op: 'importCloudFolder',
      folderId: '1001',
      name: '本地副本',
    });

    emitted.length = 0;
    store.openFolderMenu('cloud', '1001');
    expect(overlay.selectMenu(4)).toBe(true); // 导出 .m3u8
    expect(favIntents()).toContainEqual({
      kind: 'favoritesAction',
      op: 'exportFolderM3u8',
      scope: 'cloud',
      folderId: '1001',
    });

    emitted.length = 0;
    store.openFolderMenu('cloud', '1001');
    expect(overlay.selectMenu(6)).toBe(true); // 删除收藏夹 -> confirm
    expect(overlay.confirmActive()).toBe(true);
    expect(favIntents()).toContainEqual({
      kind: 'favoritesAction',
      op: 'deleteCloudFolder',
      folderId: '1001',
    });

    // Subscribed cloud folder -> unsubscribe confirm
    emitted.length = 0;
    store.openFolderMenu('cloud', '2001');
    expect(overlay.selectMenu(3)).toBe(true); // 取消订阅
    expect(overlay.confirmActive()).toBe(true);
    expect(favIntents()).toContainEqual({
      kind: 'favoritesAction',
      op: 'unsubscribeCloudFolder',
      folderId: '2001',
    });

    // Cloud createFolder with anchor -> private menu -> input -> createCloudFolder
    emitted.length = 0;
    store.createFolder('cloud', [10, 20, 44, 44]);
    expect(overlay.activeKind()).toBe('menu');
    expect(overlay.selectMenu(1)).toBe(true); // 新建私密收藏夹
    expect(overlay.submitInput('秘密宝库')).toBeNull();
    expect(favIntents()).toContainEqual({
      kind: 'favoritesAction',
      op: 'createCloudFolder',
      title: '秘密宝库',
      isPrivate: true,
    });

    // Cloud promptCloudKeyword & openSortMenu -> setCloudKeyword / setCloudOrder
    emitted.length = 0;
    store.promptCloudKeyword();
    expect(overlay.submitInput('纪录片')).toBeNull();
    store.openSortMenu([10, 20, 120, 36]);
    expect(overlay.selectMenu(1)).toBe(true); // 'view'
    expect(favIntents()).toEqual([
      { kind: 'favoritesAction', op: 'setCloudKeyword', keyword: '纪录片' },
      { kind: 'favoritesAction', op: 'setCloudOrder', order: 'view' },
    ]);

    // 6. PGC season menu -> setPgcFollowStatus & unfollowSeason confirm
    store.sync(makeProjection({ mode: 'pgc' }));
    emitted.length = 0;
    store.openSeasonMenu('40000', 2, '追番作品第 1 季', [10, 20, 40, 40]);
    expect(overlay.selectMenu(2)).toBe(true); // 标记为看过 -> status: 3
    expect(favIntents()).toEqual([
      { kind: 'favoritesAction', op: 'setPgcFollowStatus', seasonId: '40000', status: 3 },
    ]);

    emitted.length = 0;
    store.openSeasonMenu('40000', 2, '追番作品第 1 季');
    expect(overlay.selectMenu(3)).toBe(true); // 取消追番 -> confirm
    expect(overlay.activeKind()).toBe('confirm');
    expect(overlay.confirmActive()).toBe(true);
    expect(favIntents()).toEqual([
      { kind: 'favoritesAction', op: 'unfollowSeason', seasonId: '40000' },
    ]);
  });

  test('syncs cloud order capsules, keyword, TS-derived ownership grouping/counts, and loadMore deduplication', () => {
    const emitted: UiIntent[] = [];
    const store = createFavoritesStore(
      (i) => emitted.push(i),
      makeProjection({
        mode: 'cloud',
        cloud: makeCloudProjection({
          folders: [
            makeCloudFolder('2001', '前端大合集', { ownership: 'collected', mediaCount: 42 }),
            makeCloudFolder('1001', '我的默认云端夹', {
              active: true,
              ownership: 'created',
              mediaCount: 24,
            }),
            makeCloudFolder('2002', '设计合集', { ownership: 'collected', mediaCount: 15 }),
            makeCloudFolder('1002', '私密灵感库', {
              isPrivate: true,
              ownership: 'created',
              mediaCount: 6,
            }),
          ],
        }),
      }),
    );

    expect(store.cloudCreatedFolders().map((f) => f.id)).toEqual(['1001', '1002']);
    expect(store.cloudSubscribedFolders().map((f) => f.id)).toEqual(['2001', '2002']);
    expect(store.cloud()?.folders.map((f) => f.id)).toEqual(['1001', '1002', '2001', '2002']);
    expect(store.cloud()?.createdCount).toBe(2);
    expect(store.cloud()?.subscribedCount).toBe(2);
    expect(store.cloudOrder()).toBe('mtime');

    store.setCloudOrder('view');
    expect(store.cloudOrder()).toBe('view');
    expect(store.cloud()?.orders.find((o) => o.id === 'view')?.active).toBe(true);
    expect(emitted[0]).toEqual({ kind: 'favoritesAction', op: 'setCloudOrder', order: 'view' });

    // Clicking active order again is a no-op.
    store.setCloudOrder('view');
    expect(emitted.length).toBe(1);

    store.setCloudKeyword('纪录片');
    expect(store.cloudKeyword()).toBe('纪录片');
    expect(emitted[1]).toEqual({
      kind: 'favoritesAction',
      op: 'setCloudKeyword',
      keyword: '纪录片',
    });

    // Load more deduplicates until next host sync.
    store.loadMore();
    store.loadMore();
    expect(emitted.filter((i) => i.kind === 'favoritesAction' && i.op === 'loadMore').length).toBe(
      1,
    );
    store.sync(makeProjection({ mode: 'cloud' }));
    store.loadMore();
    expect(emitted.filter((i) => i.kind === 'favoritesAction' && i.op === 'loadMore').length).toBe(
      2,
    );
  });

  test('opens TS library card menu for local & cloud videos with queue, watchLater, organize, block confirm, and remove confirm', () => {
    const emitted: UiIntent[] = [];
    const overlay = createTsOverlayStore((i) => emitted.push(i));
    const store = createFavoritesStore(
      { emitIntent: (i) => emitted.push(i), overlay, queueVisible: () => true },
      makeProjection({
        mode: 'local',
        local: makeLocalProjection({
          videos: [
            makeVideo(0, {
              id: 'BV1MENU0',
              author: '测试作者',
              authorId: '551122',
              canPlay: true,
              canOrganize: true,
              canRemove: true,
            }),
          ],
        }),
      }),
    );
    const favIntents = () => emitted.filter((i) => i.kind === 'favoritesAction');

    // Local video menu options and order
    store.openVideoMenu('BV1MENU0', [10, 20, 40, 40]);
    const localMenu = overlay.active();
    expect(localMenu?.kind).toBe('menu');
    if (localMenu?.kind === 'menu') {
      expect(localMenu.items.map((it) => it.label)).toEqual([
        '下一个播放',
        '加入播放队列',
        '加入稍后再看',
        '前往 UP 主空间',
        '屏蔽此 UP 主',
        '移至其他收藏夹',
        '复制到收藏夹',
        '从收藏夹移除',
      ]);
    }
    expect(favIntents()).toEqual([]); // Pure TS menu open emits zero intents

    // Queue next / enqueue / add watch later / organize move & copy
    expect(overlay.selectMenu(0)).toBe(true);
    store.openVideoMenu('BV1MENU0');
    expect(overlay.selectMenu(1)).toBe(true);
    store.openVideoMenu('BV1MENU0');
    expect(overlay.selectMenu(2)).toBe(true);
    store.openVideoMenu('BV1MENU0');
    expect(overlay.selectMenu(5)).toBe(true);
    store.openVideoMenu('BV1MENU0');
    expect(overlay.selectMenu(6)).toBe(true);
    expect(favIntents()).toEqual([
      { kind: 'favoritesAction', op: 'queueNext', id: 'BV1MENU0' },
      { kind: 'favoritesAction', op: 'enqueue', id: 'BV1MENU0' },
      { kind: 'favoritesAction', op: 'addWatchLater', id: 'BV1MENU0' },
      { kind: 'favoritesAction', op: 'organizeVideo', id: 'BV1MENU0', mode: 'move' },
      { kind: 'favoritesAction', op: 'organizeVideo', id: 'BV1MENU0', mode: 'copy' },
    ]);

    // Block author opens danger confirm -> emits blockAuthor only after confirm
    emitted.length = 0;
    store.openVideoMenu('BV1MENU0');
    expect(overlay.selectMenu(4)).toBe(true);
    const blockConfirm = overlay.active();
    expect(blockConfirm?.kind).toBe('confirm');
    if (blockConfirm?.kind === 'confirm') {
      expect(blockConfirm.message).toBe('屏蔽「测试作者」？');
      expect(blockConfirm.danger).toBe(true);
    }
    expect(favIntents()).toEqual([]);
    expect(overlay.confirmActive()).toBe(true);
    expect(favIntents()).toEqual([{ kind: 'favoritesAction', op: 'blockAuthor', id: 'BV1MENU0' }]);

    // Remove video from local folder opens confirm -> emits removeVideo after confirm
    emitted.length = 0;
    store.openVideoMenu('BV1MENU0');
    expect(overlay.selectMenu(7)).toBe(true);
    expect(overlay.activeKind()).toBe('confirm');
    expect(favIntents()).toEqual([]);
    expect(overlay.confirmActive()).toBe(true);
    expect(favIntents()).toEqual([{ kind: 'favoritesAction', op: 'removeVideo', id: 'BV1MENU0' }]);

    // Cloud video menu delete also requires confirm
    store.sync(
      makeProjection({
        mode: 'cloud',
        cloud: makeCloudProjection({
          videos: [
            makeVideo(0, {
              id: 'BV1CLOUDMENU',
              author: '云端UP',
              authorId: '778899',
              canPlay: true,
              canOrganize: false,
              canRemove: true,
            }),
          ],
        }),
      }),
    );
    emitted.length = 0;
    store.openVideoMenu('BV1CLOUDMENU');
    const cloudMenu = overlay.active();
    expect(cloudMenu?.kind).toBe('menu');
    if (cloudMenu?.kind === 'menu') {
      expect(cloudMenu.items.map((it) => it.label)).toEqual([
        '下一个播放',
        '加入播放队列',
        '加入稍后再看',
        '前往 UP 主空间',
        '屏蔽此 UP 主',
        '移出此收藏夹',
      ]);
    }
    expect(overlay.selectMenu(5)).toBe(true);
    expect(overlay.activeKind()).toBe('confirm');
    expect(overlay.confirmActive()).toBe(true);
    expect(favIntents()).toEqual([
      { kind: 'favoritesAction', op: 'removeVideo', id: 'BV1CLOUDMENU' },
    ]);
  });

  test('handles picker optimistic check toggle with stable id, organizeTransfer flows, pending guard, and rollback on sync', () => {
    const emitted: UiIntent[] = [];
    const overlay = createTsOverlayStore((i) => emitted.push(i));
    const store = createFavoritesStore(
      { emitIntent: (i) => emitted.push(i), overlay },
      makeProjection({ mode: 'picker' }),
    );
    const favIntents = () => emitted.filter((i) => i.kind === 'favoritesAction');

    expect(store.topTabs().length).toBe(2);
    expect(store.pickerRows()[1]?.checked).toBe(false);

    // Optimistic toggle emits stable id ONLY (no index).
    store.pickerToggle('pick-2');
    expect(store.pickerRows()[1]?.checked).toBe(true);
    expect(favIntents()[0]).toEqual({
      kind: 'favoritesAction',
      op: 'pickerToggle',
      id: 'pick-2',
    });

    // Disabled row ignores toggle.
    store.pickerToggle('pick-3');
    expect(store.pickerRows()[2]?.checked).toBe(false);
    expect(favIntents().length).toBe(1);

    store.pickerSubmit();
    store.pickerCancel();
    store.pickerRetry();
    expect(favIntents().slice(1)).toEqual([
      { kind: 'favoritesAction', op: 'pickerSubmit' },
      { kind: 'favoritesAction', op: 'pickerCancel' },
      { kind: 'favoritesAction', op: 'pickerRetry' },
    ]);

    // Organize transfer: copy emits directly; move confirms; transfer pops copy/move menu.
    emitted.length = 0;
    store.sync(
      makeProjection({
        mode: 'picker',
        organize: true,
        picker: makePickerProjection({ kind: 'copy', organize: true }),
      }),
    );
    store.pickerToggle('pick-1');
    expect(favIntents()).toEqual([
      { kind: 'favoritesAction', op: 'organizeTransfer', targetFolderId: 'pick-1', mode: 'copy' },
    ]);

    emitted.length = 0;
    store.sync(
      makeProjection({
        mode: 'picker',
        organize: true,
        picker: makePickerProjection({ kind: 'transfer', organize: true }),
      }),
    );
    store.pickerToggle('pick-2', [10, 20, 144, 44]);
    expect(overlay.activeKind()).toBe('menu');
    expect(overlay.selectMenu(1)).toBe(true); // 移到此处 -> confirm
    expect(overlay.activeKind()).toBe('confirm');
    expect(overlay.confirmActive()).toBe(true);
    expect(favIntents()).toEqual([
      { kind: 'favoritesAction', op: 'organizeTransfer', targetFolderId: 'pick-2', mode: 'move' },
    ]);

    // Pending state blocks duplicate toggle/submit and rollback on sync restores host value.
    emitted.length = 0;
    store.sync(
      makeProjection({
        mode: 'picker',
        pending: true,
        picker: makePickerProjection({ pending: true }),
      }),
    );
    expect(store.picker()?.submitLabel).toBe('保存中…');
    expect(store.pickerRows()[1]?.checked).toBe(false);
    store.pickerToggle('pick-2');
    store.pickerSubmit();
    store.switchTopTab('local');
    expect(favIntents()).toEqual([]);
  });

  test('blocks playAll/enqueueAll when all videos are unavailable, dispatches PGC notice actions, and enforces LoadFailure/retry', () => {
    const emitted: UiIntent[] = [];
    const store = createFavoritesStore(
      (i) => emitted.push(i),
      makeProjection({
        mode: 'local',
        local: makeLocalProjection({
          videos: [makeVideo(0, { unavailable: true, canOpen: false, canRemove: true })],
        }),
      }),
    );

    expect(store.hasPlayableVideos()).toBe(false);
    store.playAll();
    store.enqueueAll();
    store.openVideo('BV1fav0');
    expect(emitted.length).toBe(0);

    store.removeVideo('BV1fav0');
    expect(emitted[0]).toEqual({
      kind: 'favoritesAction',
      op: 'removeVideo',
      id: 'BV1fav0',
    });

    store.sync(
      makeProjection({
        mode: 'pgc',
        pgc: makePgcProjection({
          followType: 2,
          followStatus: 1,
          items: [],
          total: 0,
        }),
      }),
    );
    expect(store.pgc()?.notice?.actionKind).toBe('resetStatus');
    store.triggerPgcNoticeAction();
    expect(emitted[1]).toEqual({
      kind: 'favoritesAction',
      op: 'selectPgcTarget',
      tab: 'pgc',
      followType: 2,
      followStatus: 0,
    });

    // LoadFailure sync normalization + retry phase intents + append failure loadMore guard.
    emitted.length = 0;
    const appendErr: LoadFailure = {
      phase: 'append',
      message: '追加收藏页失败',
      retryable: true,
    };
    store.sync(makeProjection({ mode: 'cloud' }), appendErr);
    expect(store.loadFailure()).toEqual(appendErr);
    store.loadMore();
    expect(emitted).toEqual([]);
    store.retry();
    store.retry('initial');
    store.retry('refresh');
    store.retry('append');
    expect(emitted).toEqual([
      { kind: 'retry' },
      { kind: 'retry', phase: 'initial' },
      { kind: 'retry', phase: 'refresh' },
      { kind: 'retry', phase: 'append' },
    ]);
    store.sync(makeProjection({ mode: 'cloud' }), null);
    expect(store.loadFailure()).toBeNull();
  });

  test('emits stable id only for removeVideo and handles long CJK queries & TOO_LONG without throwing', () => {
    const emitted: UiIntent[] = [];
    const store = createFavoritesStore(
      (i) => emitted.push(i),
      makeProjection({
        mode: 'local',
        local: makeLocalProjection({
          videos: [
            makeVideo(0, { id: 'BV1NEW', canRemove: true }),
            makeVideo(1, { id: 'BV1TARGET', canRemove: true }),
          ],
        }),
      }),
    );

    store.removeVideo('BV1TARGET');
    expect(emitted[0]).toEqual({
      kind: 'favoritesAction',
      op: 'removeVideo',
      id: 'BV1TARGET',
    });

    // 120 Chinese chars & 600 Chinese chars clamp cleanly in pure TS without emitting intents.
    const cjk120 = '收'.repeat(120);
    store.setLocalQuery(cjk120);
    expect(store.localQuery()).toBe(cjk120);
    const cjk600 = '藏'.repeat(600);
    store.setLocalQuery(cjk600);
    expect(store.localQuery()).toBe('藏'.repeat(UI_INTENT_LIMITS.localQuery));
    expect(emitted).toHaveLength(1);

    // Cloud keyword + simulated TOO_LONG bridge response rolls back optimistic override gracefully.
    const cloudStore = createFavoritesStore(
      (): UiIntentEmitResult => ({
        ok: false,
        code: 'TOO_LONG',
        field: 'keyword',
        maxChars: UI_INTENT_LIMITS.cloudKeyword,
      }),
      makeProjection({ mode: 'cloud', cloud: makeCloudProjection({ keyword: '原始' }) }),
    );
    expect(() => cloudStore.setCloudKeyword(cjk120)).not.toThrow();
    expect(cloudStore.cloudKeyword()).toBe('原始');
  });
});

// ---------------------------------------------------------------------------
// 2. Geometry & Responsive Grid Formula Tests
// ---------------------------------------------------------------------------

describe('Favorites layout geometry formulas', () => {
  test('clamps max width to 1248dp, rail to 180-256dp, and computes responsive columns', () => {
    const desktopGeo = computeFavoritesContentGeometry(1600, {
      x: 92,
      y: 84,
      width: 1476,
      height: 816,
      top: 24,
      bottom: 0,
    });
    expect(desktopGeo.contentWidth).toBe(FAVORITES_MAX_WIDTH);
    expect(computeLocalRailWidth(desktopGeo.contentWidth)).toBe(256);
    expect(computeLocalRailWidth(600)).toBe(180);

    expect(computeVideoGridColumns(358, 390)).toBe(1);
    expect(computeVideoGridColumns(960, 1280)).toBe(Math.floor((960 + 16) / 232));
    expect(computePgcSeasonColumns(640, 680)).toBe(1);
    expect(computePgcSeasonColumns(1248, 1440)).toBe(Math.floor((1248 + 16) / 320));
    expect(computePgcTimelineColumns(680)).toBe(1);
    expect(computePgcTimelineColumns(1024)).toBe(2);
  });
});

// ---------------------------------------------------------------------------
// 3. Mode 1: Local Favorites UI Tests
// ---------------------------------------------------------------------------

describe('FavoritesView — Local mode', () => {
  test('renders mobile 2-column stacked folder cards and triggers create, select, and folder menu via TsOverlayStore', () => {
    const h = setupHarness(390, 844);
    activeHarness = h;
    const store = createFavoritesStore(
      { overlay: h.overlay, queueVisible: () => true },
      makeProjection({
        mode: 'local',
        local: makeLocalProjection({ hasFolderParam: false }),
      }),
    );

    activeApp = mountInHarness(h, (scope) =>
      FavoritesView(scope, {
        width: () => 390,
        height: () => 844,
        viewportHeight: () => 844,
        frame: () => makeFrame(390, 844),
        dark: () => false,
        reduced: () => false,
        store,
        interactions: h.interactions,
      }),
    );
    flushAll();

    // Verify 2-column Taffy Grid exists for mobile folder cards
    const nodes = h.walkSubtree(h.root);
    const twoColGrid = nodes.find((n) => {
      const st = h.mock.getNodeStyle(n);
      return st?.display === taffy().Display.Grid && st.gridTemplateColumns?.length === 2;
    });
    expect(twoColGrid).toBeDefined();

    // Create button opens TS input overlay -> submit emits createLocalFolder
    h.clickA11y('新建收藏夹');
    expect(h.overlay.activeKind()).toBe('input');
    expect(h.overlay.submitInput('旅拍合集')).toBeNull();
    expect(h.intents).toContainEqual({
      kind: 'favoritesAction',
      op: 'createLocalFolder',
      name: '旅拍合集',
    });

    // Folder click emits selectFolder
    h.clickA11y('默认收藏夹');
    expect(h.intents).toContainEqual({
      kind: 'favoritesAction',
      op: 'selectFolder',
      scope: 'local',
      folderId: 'local-default',
      replace: false,
    });

    // C1-09: No duplicate permanent `...` button on stacked folder cards; right-click opens TS menu overlay.
    expect(
      h.findA11yNodes(
        (s) =>
          s.role === A11yRole.Button &&
          typeof s.label === 'string' &&
          s.label.startsWith('收藏夹操作'),
      ),
    ).toHaveLength(0);
    h.clickA11y('默认收藏夹', { secondary: true });
    expect(h.overlay.activeKind()).toBe('menu');
    expect(h.overlay.selectMenu(2)).toBe(true);
    expect(h.intents).toContainEqual({
      kind: 'favoritesAction',
      op: 'exportFolderM3u8',
      scope: 'local',
      folderId: 'local-default',
    });

    activeApp.unmount();
    activeApp = null;
    h.assertZeroLeaks();
  });

  test('renders wide two-column Taffy Grid split, QueueBar, child chips, mediaKey covers, Position.Relative badges, overlay menus, and pure-TS filter clear', () => {
    const h = setupHarness(1440, 900);
    activeHarness = h;
    const store = createFavoritesStore(
      { overlay: h.overlay, queueVisible: () => true },
      makeProjection({ mode: 'local' }),
    );

    activeApp = mountInHarness(h, (scope) =>
      FavoritesView(scope, {
        width: () => 1440,
        height: () => 900,
        viewportHeight: () => 900,
        frame: () => makeFrame(1440, 900),
        dark: () => false,
        reduced: () => false,
        store,
        interactions: h.interactions,
      }),
    );
    flushAll();

    // Wide split uses Taffy Display.Grid with 2 tracks (left rail + right detail) and independent ScrollViews.
    const nodes = h.walkSubtree(h.root);
    const splitGrid = nodes.find((n) => {
      const st = h.mock.getNodeStyle(n);
      return st?.display === taffy().Display.Grid && st.gridTemplateColumns?.length === 2;
    });
    expect(splitGrid).toBeDefined();
    expect(h.activeScrolls.size).toBeGreaterThanOrEqual(2);

    // Covers expose `role: 'cover'` + `mediaKey` for shared transition anchor!
    const coverBindings = Array.from(h.activeMediaBindings.values()).filter(
      (b) => b.role === 'cover' && b.opts?.mediaKey !== undefined,
    );
    expect(coverBindings.map((b) => b.opts?.mediaKey)).toEqual(['BV1fav0', 'BV1fav1']);

    // Verify Position.Absolute cover overlays have a Position.Relative parent!
    for (const binding of coverBindings) {
      const parent = h.mock.core.engine.parent(binding.node);
      expect(parent).not.toBeNull();
      const parentStyle = h.mock.getNodeStyle(parent!);
      expect(parentStyle?.position).toBe(taffy().Position.Relative);
    }

    // Rail select, folder select menu -> selectFolder, sort menu -> pure TS sort, child chip, QueueBar, detail menu, video open/menu, unavailable remove
    h.clickA11y('精选音乐');
    h.clickA11y('选择收藏夹');
    expect(h.overlay.activeKind()).toBe('menu');
    expect(h.overlay.selectMenu(1)).toBe(true);
    h.clickA11y('排序方式');
    expect(h.overlay.activeKind()).toBe('menu');
    expect(h.overlay.selectMenu(3)).toBe(true); // duration
    expect(store.localSortId()).toBe('duration');
    h.clickA11y('Rust 教程');
    h.clickA11y('播放全部');
    h.clickA11y('加入队列');
    h.clickA11y('收藏夹更多操作');
    expect(h.overlay.activeKind()).toBe('menu');
    h.overlay.dismiss();
    h.clickA11y('Rust 异步引擎实战');
    // C1-09: No permanent `...` button on video cards at rest; right-click and desktop hover both open menu.
    expect(
      h.findA11yNodes(
        (s) =>
          s.role === A11yRole.Button &&
          typeof s.label === 'string' &&
          s.label.startsWith('视频更多操作'),
      ),
    ).toHaveLength(0);
    h.clickA11y('Rust 异步引擎实战', { secondary: true });
    expect(h.overlay.activeKind()).toBe('menu');
    h.overlay.dismiss();
    const videoCardNode = h.findA11yNodes((s) => s.label === 'Rust 异步引擎实战')[0]!;
    h.interactions.dispatchHover(videoCardNode);
    flushAll();
    h.clickA11y('视频更多操作 Rust 异步引擎实战');
    expect(h.overlay.activeKind()).toBe('menu');
    h.overlay.dismiss();
    h.interactions.dispatchHover([]);
    flushAll();
    h.clickA11y('移除失效视频 已下架旧视频');
    expect(h.overlay.activeKind()).toBe('confirm');
    expect(h.overlay.confirmActive()).toBe(true);

    expect(h.intents).toContainEqual({
      kind: 'favoritesAction',
      op: 'selectFolder',
      scope: 'local',
      folderId: 'local-music',
      replace: true,
    });
    expect(h.intents).toContainEqual({
      kind: 'favoritesAction',
      op: 'selectFolder',
      scope: 'local',
      folderId: 'sub-1',
      replace: true,
    });
    expect(h.intents).toContainEqual({
      kind: 'favoritesAction',
      op: 'playAll',
      ids: ['BV1fav1', 'BV1fav0'],
    });
    expect(h.intents).toContainEqual({
      kind: 'favoritesAction',
      op: 'enqueueAll',
      ids: ['BV1fav1', 'BV1fav0'],
    });
    expect(h.intents).toContainEqual({
      kind: 'favoritesAction',
      op: 'openVideo',
      id: 'BV1fav0',
    });
    expect(h.intents).toContainEqual({
      kind: 'favoritesAction',
      op: 'removeVideo',
      id: 'BV1fav2',
    });

    // Empty pure-TS filtered state renders 清除筛选 button and clears query locally with zero intents.
    h.intents.length = 0;
    store.setLocalQuery('不存在');
    flushAll();
    h.clickA11y('清除筛选');
    expect(store.localQuery()).toBe('');
    expect(store.local()?.videos).toHaveLength(3);
    expect(h.intents).toEqual([]);

    activeApp.unmount();
    activeApp = null;
    h.assertZeroLeaks();
  });

  test('renders mobile detail with 120dp horizontal video cards, loading skeletons, and secondary-click video menu', () => {
    const h = setupHarness(390, 844);
    activeHarness = h;
    const store = createFavoritesStore(
      { overlay: h.overlay, queueVisible: () => true },
      makeProjection({
        mode: 'local',
        local: makeLocalProjection({ hasFolderParam: true }),
      }),
    );

    activeApp = mountInHarness(h, (scope) =>
      FavoritesView(scope, {
        width: () => 390,
        height: () => 844,
        viewportHeight: () => 844,
        frame: () => makeFrame(390, 844),
        dark: () => false,
        reduced: () => false,
        store,
        interactions: h.interactions,
      }),
    );
    flushAll();

    // Mobile horizontal video cards have 120dp cover width and expose mediaKey
    const coverBindings = Array.from(h.activeMediaBindings.values()).filter(
      (b) => b.role === 'cover' && b.opts?.mediaKey !== undefined,
    );
    expect(coverBindings.length).toBe(2);
    expect(coverBindings[0]?.opts?.width).toBe(120);

    // Secondary click (right click) on card opens pure-TS video menu overlay
    h.clickA11y('Rust 异步引擎实战', { secondary: true });
    expect(h.overlay.activeKind()).toBe('menu');
    h.overlay.dismiss();

    // Loading state renders skeleton placeholders cleanly
    store.sync(
      makeProjection({
        mode: 'local',
        loading: true,
        local: makeLocalProjection({ hasFolderParam: true, folderLoading: true, videos: [] }),
      }),
    );
    flushAll();
    expect(h.activeMediaBindings.size).toBe(0);

    activeApp.unmount();
    activeApp = null;
    h.assertZeroLeaks();
  });
});

// ---------------------------------------------------------------------------
// 4. Mode 2: Cloud Favorites UI Tests
// ---------------------------------------------------------------------------

describe('FavoritesView — Cloud mode', () => {
  test('renders unauthenticated gate with top tabs and goLogin button', () => {
    const h = setupHarness(1024, 768);
    activeHarness = h;
    const store = createFavoritesStore(
      { overlay: h.overlay, queueVisible: () => true },
      makeProjection({
        mode: 'cloud',
        authRequired: true,
        cloud: null,
      }),
    );

    activeApp = mountInHarness(h, (scope) =>
      FavoritesView(scope, {
        width: () => 1024,
        height: () => 768,
        viewportHeight: () => 768,
        frame: () => makeFrame(1024, 768),
        dark: () => false,
        reduced: () => false,
        store,
        interactions: h.interactions,
      }),
    );
    flushAll();

    h.clickA11y('去登录');
    h.clickA11y('本地收藏');
    expect(h.intents).toContainEqual({ kind: 'favoritesAction', op: 'goLogin' });
    expect(h.intents).toContainEqual({
      kind: 'favoritesAction',
      op: 'switchTopTab',
      tab: 'local',
    });

    activeApp.unmount();
    activeApp = null;
    h.assertZeroLeaks();
  });

  test('renders mobile grouped created/subscribed folder cards, detail back button, and error retry', () => {
    const h = setupHarness(390, 844);
    activeHarness = h;
    const store = createFavoritesStore(
      { overlay: h.overlay, queueVisible: () => true },
      makeProjection({
        mode: 'cloud',
        cloud: makeCloudProjection({ hasFolderParam: false }),
      }),
    );

    activeApp = mountInHarness(h, (scope) =>
      FavoritesView(scope, {
        width: () => 390,
        height: () => 844,
        viewportHeight: () => 844,
        frame: () => makeFrame(390, 844),
        dark: () => false,
        reduced: () => false,
        store,
        interactions: h.interactions,
      }),
    );
    flushAll();

    // Both created and subscribed folders appear in mobile groups
    h.clickA11y('私密灵感库');
    h.clickA11y('前端大合集');
    expect(h.intents).toContainEqual({
      kind: 'favoritesAction',
      op: 'selectFolder',
      scope: 'cloud',
      folderId: '1002',
      replace: false,
    });
    expect(h.intents).toContainEqual({
      kind: 'favoritesAction',
      op: 'selectFolder',
      scope: 'cloud',
      folderId: '2001',
      replace: false,
    });

    // Enter mobile detail -> shows 返回收藏夹 button
    store.sync(
      makeProjection({
        mode: 'cloud',
        cloud: makeCloudProjection({ hasFolderParam: true }),
      }),
    );
    flushAll();
    h.clickA11y('返回收藏夹');
    expect(h.intents).toContainEqual({ kind: 'favoritesAction', op: 'back' });

    // Resources error -> shows 重试 button
    store.sync(
      makeProjection({
        mode: 'cloud',
        cloud: makeCloudProjection({ hasFolderParam: true, resourcesError: true, videos: [] }),
      }),
    );
    flushAll();
    h.clickA11y('重试');
    expect(h.intents).toContainEqual({ kind: 'favoritesAction', op: 'refresh' });

    activeApp.unmount();
    activeApp = null;
    h.assertZeroLeaks();
  });

  test('renders wide 264dp cloud rail, order pills, author click, onEndReached loadMore, and external read-only mode', () => {
    const h = setupHarness(1280, 800);
    activeHarness = h;
    let listCtrl: VirtualListController | null = null;
    const store = createFavoritesStore(
      { overlay: h.overlay, queueVisible: () => true },
      makeProjection({ mode: 'cloud' }),
    );

    activeApp = mountInHarness(h, (scope) =>
      FavoritesView(scope, {
        width: () => 1280,
        height: () => 800,
        viewportHeight: () => 800,
        frame: () => makeFrame(1280, 800),
        dark: () => false,
        reduced: () => false,
        store,
        interactions: h.interactions,
        onListController: (ctrl) => {
          listCtrl = ctrl;
        },
      }),
    );
    flushAll();

    // 264dp cloud rail Card exists in split layout
    const railCard = h.walkSubtree(h.root).find((n) => {
      const st = h.mock.getNodeStyle(n);
      return dimLength(st?.size?.width) === FAVORITES_CLOUD_RAIL_WIDTH;
    });
    expect(railCard).toBeDefined();

    // C1-07: Cloud order filter chips have >= 44x44dp real interactive hit area.
    const cloudTabLists = h.findA11yNodes((s) => s.role === A11yRole.TabList);
    const orderTabList = cloudTabLists[cloudTabLists.length - 1]!;
    expect(dimLength(h.mock.getNodeStyle(orderTabList)?.size?.height)).toBe(44);
    const orderChip = h.findA11yNodes((s) => s.role === A11yRole.Tab && s.label === '最多播放')[0]!;
    expect(dimLength(h.mock.getNodeStyle(orderChip)?.minSize?.width)).toBeGreaterThanOrEqual(44);

    // Order pills, refresh, author open, QueueBar
    h.clickA11y('最多播放');
    h.clickA11y('刷新收藏夹');
    h.clickA11y('打开 UP 主');
    h.clickA11y('播放全部');

    expect(h.intents).toContainEqual({
      kind: 'favoritesAction',
      op: 'setCloudOrder',
      order: 'view',
    });
    expect(h.intents).toContainEqual({ kind: 'favoritesAction', op: 'refresh' });
    expect(h.intents).toContainEqual({
      kind: 'favoritesAction',
      op: 'openVideoAuthor',
      mid: '88001',
    });
    expect(h.intents).toContainEqual({ kind: 'favoritesAction', op: 'playAll' });

    // Scroll to bottom triggers loadMore
    expect(listCtrl).not.toBeNull();
    const nativeId = listCtrl!.nativeController()?.id;
    expect(nativeId).not.toBeNull();
    notifyScrollOffsets([[nativeId!, 500]]);
    flushAll();
    expect(h.intents).toContainEqual({ kind: 'favoritesAction', op: 'loadMore' });

    // External read-only mode hides the 264dp rail
    store.sync(
      makeProjection({
        mode: 'cloud',
        cloud: makeCloudProjection({
          external: true,
          canCreate: false,
          detailCapabilities: makeCloudCaps({
            canEditTitle: false,
            canEditIntro: false,
            canTogglePrivacy: false,
            canDelete: false,
            canUnsubscribe: false,
            canImportLocal: false,
            canExportM3u8: false,
            canRefresh: false,
          }),
        }),
      }),
    );
    flushAll();
    const railInExternal = h.walkSubtree(h.root).find((n) => {
      const st = h.mock.getNodeStyle(n);
      return dimLength(st?.size?.width) === FAVORITES_CLOUD_RAIL_WIDTH;
    });
    expect(railInExternal).toBeUndefined();

    activeApp.unmount();
    activeApp = null;
    h.assertZeroLeaks();
  });
});

// ---------------------------------------------------------------------------
// 5. Mode 3: Folder Picker UI Tests
// ---------------------------------------------------------------------------

describe('FavoritesView — Picker mode', () => {
  test('renders 448dp centered pick card with 2 top tabs, optimistic check toggle, cancel/submit, organize mode, and error retry', () => {
    const h = setupHarness(1024, 768);
    activeHarness = h;
    const store = createFavoritesStore(
      { overlay: h.overlay, queueVisible: () => true },
      makeProjection({ mode: 'picker' }),
    );

    activeApp = mountInHarness(h, (scope) =>
      FavoritesView(scope, {
        width: () => 1024,
        height: () => 768,
        viewportHeight: () => 768,
        frame: () => makeFrame(1024, 768),
        dark: () => false,
        reduced: () => false,
        store,
        interactions: h.interactions,
      }),
    );
    flushAll();

    // Only 2 top tabs in pick mode
    const tabs = h.findA11yNodes((spec) => spec.role === A11yRole.Tab);
    expect(tabs.length).toBe(2);

    // 448dp max-width card
    const pickerCard = h.walkSubtree(h.root).find((n) => {
      const st = h.mock.getNodeStyle(n);
      return dimLength(st?.size?.width) === FAVORITES_PICKER_MAX_WIDTH;
    });
    expect(pickerCard).toBeDefined();

    // Toggle unchecked row -> optimistic selected becomes true and emits stable id
    const rowNode = h.clickA11y('私密收藏夹');
    expect(h.a11yNodes.get(rowNode)?.selected).toBe(true);
    expect(h.intents).toContainEqual({
      kind: 'favoritesAction',
      op: 'pickerToggle',
      id: 'pick-2',
    });

    h.clickA11y('完成');
    h.clickA11y('取消');
    expect(h.intents).toContainEqual({ kind: 'favoritesAction', op: 'pickerSubmit' });
    expect(h.intents).toContainEqual({ kind: 'favoritesAction', op: 'pickerCancel' });

    // Organize mode (move): hides top tabs & cancel/submit footer; clicking row opens TS confirm -> organizeTransfer
    store.sync(
      makeProjection({
        mode: 'picker',
        organize: true,
        picker: makePickerProjection({
          kind: 'move',
          organize: true,
          canCreate: true,
        }),
      }),
    );
    flushAll();
    expect(h.findA11yNodes((spec) => spec.role === A11yRole.Tab).length).toBe(0);
    expect(h.findA11yNodes((spec) => spec.label === '取消').length).toBe(0);
    h.clickA11y('默认收藏夹');
    expect(h.overlay.activeKind()).toBe('confirm');
    expect(h.overlay.confirmActive()).toBe(true);
    expect(h.intents).toContainEqual({
      kind: 'favoritesAction',
      op: 'organizeTransfer',
      targetFolderId: 'pick-1',
      mode: 'move',
    });

    // Error state with 重试 button
    store.sync(
      makeProjection({
        mode: 'picker',
        organize: false,
        picker: makePickerProjection({ error: true, rows: [] }),
      }),
    );
    flushAll();
    h.clickA11y('重试');
    expect(h.intents).toContainEqual({ kind: 'favoritesAction', op: 'pickerRetry' });

    activeApp.unmount();
    activeApp = null;
    h.assertZeroLeaks();
  });
});

// ---------------------------------------------------------------------------
// 6. Mode 4: PGC Follow (`PgcFollowView`) UI Tests
// ---------------------------------------------------------------------------

describe('FavoritesView — PGC Follow mode', () => {
  test('renders SegmentedControl, status Tabs, season grid with 3:4 cover mediaKey, overlay season menu, and empty/login notices', () => {
    const h = setupHarness(1280, 800);
    activeHarness = h;
    const widthSig = signal(1280);
    const store = createFavoritesStore(
      { overlay: h.overlay, queueVisible: () => true },
      makeProjection({ mode: 'pgc' }),
    );

    activeApp = mountInHarness(h, (scope) =>
      FavoritesView(scope, {
        width: widthSig,
        height: () => 800,
        viewportHeight: () => 800,
        frame: () => makeFrame(widthSig(), 800),
        dark: () => false,
        reduced: () => false,
        store,
        interactions: h.interactions,
      }),
    );
    flushAll();

    // 3:4 posters expose role 'cover' + mediaKey
    const coverBindings = Array.from(h.activeMediaBindings.values()).filter(
      (b) => b.role === 'cover' && b.opts?.mediaKey !== undefined,
    );
    expect(coverBindings.map((b) => b.opts?.mediaKey)).toEqual(['ss40000', 'ss40001']);

    // SegmentedControl switch (追剧), status filter (在看), season open & overlay menu
    h.clickA11y('追剧');
    h.clickA11y('在看');
    h.clickA11y('追番作品第 1 季');
    h.clickA11y('更多操作 追番作品第 1 季');
    expect(h.overlay.activeKind()).toBe('menu');
    expect(h.overlay.selectMenu(0)).toBe(true); // 标记为想看

    expect(h.intents).toContainEqual({
      kind: 'favoritesAction',
      op: 'selectPgcTarget',
      tab: 'pgc',
      followType: 2,
      followStatus: 0,
    });
    expect(h.intents).toContainEqual({
      kind: 'favoritesAction',
      op: 'selectPgcTarget',
      tab: 'pgc',
      followType: 1,
      followStatus: 2,
    });
    expect(h.intents).toContainEqual({ kind: 'favoritesAction', op: 'openSeason', index: 0 });
    expect(h.intents).toContainEqual({
      kind: 'favoritesAction',
      op: 'setPgcFollowStatus',
      seasonId: '40000',
      status: 1,
    });

    // Compact width (<= 680dp) wraps status tabs to 1-column grid
    widthSig(600);
    flushAll();
    const oneColGrid = h.walkSubtree(h.root).find((n) => {
      const st = h.mock.getNodeStyle(n);
      return st?.display === taffy().Display.Grid && st.gridTemplateColumns?.length === 1;
    });
    expect(oneColGrid).toBeDefined();

    // Unauthenticated / empty notice states derived in TS
    store.sync(
      makeProjection({
        mode: 'pgc',
        pgc: makePgcProjection({
          authRequired: true,
          items: [],
          total: 0,
        }),
      }),
    );
    flushAll();
    h.clickA11y('去登录');
    expect(h.intents).toContainEqual({ kind: 'favoritesAction', op: 'goLogin' });

    store.sync(
      makeProjection({
        mode: 'pgc',
        pgc: makePgcProjection({
          authRequired: false,
          followStatus: 0,
          items: [],
          total: 0,
        }),
      }),
    );
    flushAll();
    h.clickA11y('去搜索发现');
    expect(h.intents).toContainEqual({ kind: 'favoritesAction', op: 'goSearch' });

    activeApp.unmount();
    activeApp = null;
    h.assertZeroLeaks();
  });
});

// ---------------------------------------------------------------------------
// 7. Mode 5: PGC Timeline (`PgcTimelineView`) UI Tests
// ---------------------------------------------------------------------------

describe('FavoritesView — PGC Timeline mode', () => {
  test('renders type tabs, day pills with 今天, 2-col schedule grid with mediaKey, loading 7 skeleton pills, and empty card', () => {
    const h = setupHarness(1280, 800);
    activeHarness = h;
    const store = createFavoritesStore(
      { overlay: h.overlay, queueVisible: () => true },
      makeProjection({ mode: 'timeline' }),
    );

    activeApp = mountInHarness(h, (scope) =>
      FavoritesView(scope, {
        width: () => 1280,
        height: () => 800,
        viewportHeight: () => 800,
        frame: () => makeFrame(1280, 800),
        dark: () => false,
        reduced: () => false,
        store,
        interactions: h.interactions,
      }),
    );
    flushAll();

    // Wide timeline grid has 2 columns
    const twoColGrid = h.walkSubtree(h.root).find((n) => {
      const st = h.mock.getNodeStyle(n);
      return st?.display === taffy().Display.Grid && st.gridTemplateColumns?.length === 2;
    });
    expect(twoColGrid).toBeDefined();

    // Posters expose cover mediaKey
    const coverBindings = Array.from(h.activeMediaBindings.values()).filter(
      (b) => b.role === 'cover' && b.opts?.mediaKey !== undefined,
    );
    expect(coverBindings.map((b) => b.opts?.mediaKey)).toEqual(['ep90001', 'ss90002']);

    // Today pill is active
    const todayNode = h.findA11yNodes(
      (spec) => spec.role === A11yRole.Tab && spec.label === '今天 12-31',
    );
    expect(todayNode.length).toBe(1);
    expect(h.a11yNodes.get(todayNode[0]!)?.selected).toBe(true);

    // Click 国创, another day, and episode card
    h.clickA11y('国创');
    h.clickA11y('周五 01-01');
    h.clickA11y('新番排期作品 #1');

    expect(h.intents).toContainEqual({
      kind: 'favoritesAction',
      op: 'selectPgcTarget',
      tab: 'timeline',
      timelineType: 4,
    });
    expect(h.intents).toContainEqual({
      kind: 'favoritesAction',
      op: 'selectPgcTarget',
      tab: 'timeline',
      timelineType: 1,
      date: '01-01',
    });
    expect(h.intents).toContainEqual({ kind: 'favoritesAction', op: 'openEpisode', index: 0 });

    // Loading state renders 7 rounded skeleton day pills (width 84, height 50)
    store.sync(
      makeProjection({
        mode: 'timeline',
        timeline: makeTimelineProjection({ days: [], items: [], loading: true }),
      }),
    );
    flushAll();
    const skeletonDayPills = h.walkSubtree(h.root).filter((n) => {
      const st = h.mock.getNodeStyle(n);
      return dimLength(st?.size?.width) === 84 && dimLength(st?.size?.height) === 50;
    });
    expect(skeletonDayPills.length).toBe(PGC_TIMELINE_DAY_SKELETON_COUNT);

    // Empty schedule renders calendar empty card
    store.sync(
      makeProjection({
        mode: 'timeline',
        timeline: makeTimelineProjection({ items: [], loading: false }),
      }),
    );
    flushAll();
    expect(h.activeMediaBindings.size).toBe(0);

    activeApp.unmount();
    activeApp = null;
    h.assertZeroLeaks();
  });
});

// ---------------------------------------------------------------------------
// 8. Theme (Light/Dark), Phone/Tablet/Desktop Resize, & mountFavoritesPage Zero-Leak Test
// ---------------------------------------------------------------------------

describe('mountFavoritesPage — themes, responsive breakpoints, mode switching & zero leaks', () => {
  test('switches light/dark themes, phone/tablet/desktop viewports, and all 5 modes with injected store and zero disposal leaks', () => {
    const h = setupHarness(390, 844);
    activeHarness = h;
    const favStore = createFavoritesStore({ overlay: h.overlay, queueVisible: () => true });

    const darkSig = signal(false);
    const reducedSig = signal(false);
    const addressSig = signal<FavoritesPageAddress>({
      route: 'favorites',
      w: 390,
      h: 844,
      viewportHeight: 844,
      dpr: 2,
      top: 24,
      bottom: 84,
      mini: 0,
      params: {},
      settings: null,
      systemDark: false,
      fullscreen: false,
      reduced: false,
      loading: false,
      failed: false,
      generation: '1',
      snapshot: {
        favoritesData: makeProjection({
          mode: 'local',
          local: makeLocalProjection({ hasFolderParam: false }),
        }),
        frame: makeFrame(390, 844),
        empty: false,
        hasGrid: true,
        next: false,
        pending: false,
        authenticated: true,
        userId: '10001',
      },
    });

    let mountedSync: ((addr: FavoritesPageAddress) => void) | null = null;
    activeApp = mountInHarness(h, (scope) => {
      const mounted = mountFavoritesPage(scope, {
        address: addressSig,
        dark: darkSig,
        reduced: reducedSig,
        interactions: h.interactions,
        stores: { favorites: favStore },
      });
      mountedSync = mounted.sync;
      return mounted.node;
    });
    flushAll();
    expect(mountedSync).not.toBeNull();

    const updateAddr = (
      width: number,
      height: number,
      projection: FavoritesProjection,
      dark: boolean,
    ) => {
      darkSig(dark);
      const next: FavoritesPageAddress = {
        ...addressSig(),
        w: width,
        h: height,
        viewportHeight: height,
        systemDark: dark,
        snapshot: {
          ...addressSig().snapshot!,
          favoritesData: projection,
          frame: makeFrame(width, height),
        },
      };
      addressSig(next);
      mountedSync!(next);
      flushAll();
    };

    const hasSurfacePaint = (hex: string): boolean => {
      const expected = color4f(hex);
      return h.walkSubtree(h.root).some((n) => {
        const vis = h.mock.getNodeVisual(n);
        return vis?.underlay?.some(
          (op) =>
            op.op === 'shape' &&
            'color' in op.paint &&
            Array.isArray(op.paint.color) &&
            Math.abs(op.paint.color[0] - expected[0]) < 1e-4 &&
            Math.abs(op.paint.color[1] - expected[1]) < 1e-4 &&
            Math.abs(op.paint.color[2] - expected[2]) < 1e-4,
        );
      });
    };

    // Light -> Dark theme verification on Tablet (1024x768) in local wide mode
    updateAddr(1024, 768, makeProjection({ mode: 'local' }), true);
    expect(hasSurfacePaint(DARK_PALETTE.surface)).toBe(true);

    // Switch to Desktop (1440x900) Light theme in cloud mode
    updateAddr(1440, 900, makeProjection({ mode: 'cloud' }), false);
    expect(hasSurfacePaint(LIGHT_PALETTE.surface)).toBe(true);

    // Cycle through remaining modes (picker -> pgc -> timeline -> gate) + reducedMotion
    reducedSig(true);
    updateAddr(1024, 768, makeProjection({ mode: 'picker' }), true);
    updateAddr(1280, 800, makeProjection({ mode: 'pgc' }), false);
    updateAddr(390, 844, makeProjection({ mode: 'timeline' }), true);
    updateAddr(
      390,
      844,
      makeProjection({
        mode: 'cloud',
        authRequired: true,
        cloud: null,
      }),
      false,
    );

    // Full unmount -> strictly ZERO resource leaks across every subsystem!
    activeApp.unmount();
    activeApp = null;
    h.assertZeroLeaks();
  });

  test('wide Favorites sets getPrimaryScrollId() to right detail VirtualList (never left folder rail) and uses O(1) fixedItemHeight', () => {
    const h = setupHarness(1440, 900);
    activeHarness = h;
    let detailCtrl: VirtualListController | null = null;

    // 1. Wide Local Split: left rail starts loading (no rail ScrollView yet), then loads folders!
    const store = createFavoritesStore(
      { overlay: h.overlay, queueVisible: () => true },
      makeProjection({
        mode: 'local',
        loading: true,
        local: makeLocalProjection({
          folders: [],
          videos: [],
          loading: true,
          folderLoading: false,
        }),
      }),
    );

    activeApp = mountInHarness(h, (scope) =>
      FavoritesView(scope, {
        width: () => 1440,
        height: () => 900,
        viewportHeight: () => 900,
        frame: () => makeFrame(1440, 900),
        dark: () => false,
        reduced: () => false,
        store,
        interactions: h.interactions,
        onListController: (ctrl) => {
          detailCtrl = ctrl;
        },
      }),
    );
    flushAll();

    expect(detailCtrl).not.toBeNull();
    const localDetailScrollId = detailCtrl!.nativeController()!.id!;
    expect(getPrimaryScrollId()).toBe(localDetailScrollId);

    // Verify O(1) fixedItemHeight stride even when local video list is empty!
    const geo = computeFavoritesContentGeometry(1440, makeFrame(1440, 900));
    const localRailW = computeLocalRailWidth(geo.contentWidth);
    const localDetailW = Math.max(240, geo.contentWidth - localRailW - 24);
    const expectedLocalRowH = computeVideoRowHeight(localDetailW, 1440);
    expect(h.scrollThresholds.get(localDetailScrollId)).toBe(
      computeVirtualSyncThreshold(expectedLocalRowH + 21.6, 3),
    );

    // Populate folders so left rail ScrollView mounts AFTER right detail VirtualList!
    store.sync(
      makeProjection({
        mode: 'local',
        local: makeLocalProjection({
          videos: Array.from({ length: 40 }, (_, i) => makeVideo(i)),
        }),
      }),
    );
    flushAll();

    expect(h.activeScrolls.size).toBe(2);
    const localRailIds = Array.from(h.activeScrolls).filter((id) => id !== localDetailScrollId);
    expect(localRailIds).toHaveLength(1);
    expect(getPrimaryScrollId()).toBe(localDetailScrollId);
    expect(getPrimaryScrollId()).not.toBe(localRailIds[0]);

    // Right-click on local rail folder row opens TS overlay folder menu!
    h.clickA11y('精选音乐', { secondary: true });
    expect(h.overlay.activeKind()).toBe('menu');
    h.overlay.dismiss();

    // 2. Wide Cloud Split: left 264dp rail ScrollView MUST NOT steal primary scroll ID from right detail VirtualList!
    detailCtrl = null;
    store.sync(
      makeProjection({
        mode: 'cloud',
        cloud: makeCloudProjection({
          videos: Array.from({ length: 30 }, (_, i) => makeVideo(i)),
        }),
      }),
    );
    flushAll();

    expect(detailCtrl).not.toBeNull();
    const cloudDetailScrollId = detailCtrl!.nativeController()!.id!;
    expect(h.activeScrolls.size).toBe(2);
    const cloudRailIds = Array.from(h.activeScrolls).filter((id) => id !== cloudDetailScrollId);
    expect(cloudRailIds).toHaveLength(1);
    expect(getPrimaryScrollId()).toBe(cloudDetailScrollId);
    expect(getPrimaryScrollId()).not.toBe(cloudRailIds[0]);

    const cloudDetailW = Math.max(240, geo.contentWidth - FAVORITES_CLOUD_RAIL_WIDTH - 24);
    const expectedCloudRowH = computeVideoRowHeight(cloudDetailW, 1440);
    expect(h.scrollThresholds.get(cloudDetailScrollId)).toBe(
      computeVirtualSyncThreshold(expectedCloudRowH + 21.6, 3),
    );

    // Right-click on cloud rail folder row opens TS overlay menu; video cards have no permanent `...` button at rest,
    // and desktop hover `...` button ignores secondary click cleanly!
    h.clickA11y('私密灵感库', { secondary: true });
    expect(h.overlay.activeKind()).toBe('menu');
    h.overlay.dismiss();

    expect(
      h.findA11yNodes(
        (s) =>
          s.role === A11yRole.Button &&
          typeof s.label === 'string' &&
          s.label.startsWith('视频更多操作'),
      ),
    ).toHaveLength(0);
    const firstCloudVideo = h.findA11yNodes((s) => s.label === '收藏视频标题 #1')[0]!;
    h.interactions.dispatchHover(firstCloudVideo);
    flushAll();
    const moreBtn = h.findA11yNodes(
      (s) =>
        s.role === A11yRole.Button &&
        typeof s.label === 'string' &&
        s.label.startsWith('视频更多操作'),
    )[0]!;
    h.intents.length = 0;
    expect(
      h.interactions.dispatchClick(moreBtn, {
        pointerId: 1,
        device: 'mouse',
        phase: 'up',
        viewportPos: [50, 50],
        downPos: [50, 50],
        localPos: [5, 5],
        timestampSecs: 1,
        shift: false,
        secondary: true,
      }),
    ).toBe(false);
    expect(h.intents).toEqual([]);
    h.interactions.dispatchHover([]);
    flushAll();

    // 3. PGC Timeline: horizontal day strip ScrollView MUST NOT steal primary scroll ID from main VirtualList!
    detailCtrl = null;
    store.sync(makeProjection({ mode: 'timeline' }));
    flushAll();
    expect(detailCtrl).not.toBeNull();
    const timelineScrollId = detailCtrl!.nativeController()!.id!;
    expect(h.activeScrolls.size).toBe(2);
    expect(getPrimaryScrollId()).toBe(timelineScrollId);

    // 4. PGC Follow: right-click season card opens TS overlay menu; right-click more button is a no-op!
    detailCtrl = null;
    store.sync(makeProjection({ mode: 'pgc' }));
    flushAll();
    expect(detailCtrl).not.toBeNull();
    expect(getPrimaryScrollId()).toBe(detailCtrl!.nativeController()!.id!);
    h.clickA11y('追番作品第 1 季', { secondary: true });
    expect(h.overlay.activeKind()).toBe('menu');
    h.overlay.dismiss();

    const pgcMoreBtn = h.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '更多操作 追番作品第 1 季',
    )[0]!;
    h.intents.length = 0;
    expect(
      h.interactions.dispatchClick(pgcMoreBtn, {
        pointerId: 1,
        device: 'mouse',
        phase: 'up',
        viewportPos: [50, 50],
        downPos: [50, 50],
        localPos: [5, 5],
        timestampSecs: 1,
        shift: false,
        secondary: true,
      }),
    ).toBe(false);
    expect(h.intents).toEqual([]);

    activeApp.unmount();
    activeApp = null;
    h.assertZeroLeaks();
  });

  test('focuses host IME with search action on local/cloud search inputs and renders RetryState for initial/refresh/append load failures', () => {
    const h = setupHarness(1280, 800);
    activeHarness = h;
    const favStore = createFavoritesStore({ overlay: h.overlay, queueVisible: () => true });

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
      proj: FavoritesProjection,
      loadFailure: LoadFailure | null = null,
    ): FavoritesPageAddress => ({
      route: 'favorites',
      w: 1280,
      h: 800,
      viewportHeight: 800,
      dpr: 2,
      top: 24,
      bottom: 0,
      mini: 0,
      params: {},
      settings: null,
      systemDark: false,
      fullscreen: false,
      reduced: false,
      loading: proj.loading,
      failed: loadFailure !== null,
      generation: '1',
      loadFailure,
      snapshot: {
        favoritesData: proj,
        frame: makeFrame(1280, 800),
        empty: false,
        hasGrid: true,
        next: false,
        pending: proj.pending,
        authenticated: true,
        userId: '10001',
      },
    });

    const darkSig = signal(false);
    const reducedSig = signal(false);
    const addressSig = signal<FavoritesPageAddress>(makeAddress(makeProjection({ mode: 'local' })));
    let mountedSync: ((addr: FavoritesPageAddress) => void) | null = null;

    activeApp = mountInHarness(h, (scope) => {
      const mounted = mountFavoritesPage(scope, {
        address: addressSig,
        dark: darkSig,
        reduced: reducedSig,
        interactions: h.interactions,
        stores: { favorites: favStore },
      });
      mountedSync = mounted.sync;
      return mounted.node;
    });
    flushAll();

    const syncPage = (proj: FavoritesProjection, loadFailure: LoadFailure | null = null) => {
      const next = makeAddress(proj, loadFailure);
      addressSig(next);
      mountedSync!(next);
      flushAll();
    };

    // 1. Local filter TextInput focuses host IME with search: true and filters purely in TS (0 intents!).
    const localSearch = h.findA11yNodes((s) => s.role === A11yRole.TextInput)[0]!;
    h.interactions.dispatchClick(localSearch);
    flushAll();
    expect(focusCalls.length).toBeGreaterThanOrEqual(1);
    expect(focusCalls[focusCalls.length - 1]!.opts.search).toBe(true);
    const localInputId = focusCalls[focusCalls.length - 1]!.id;
    docs.set(localInputId, 'Skia');
    dispatchTextInputHostEvent({ kind: 'imeSync', controllerId: localInputId });
    dispatchTextInputHostEvent({ kind: 'submit', controllerId: localInputId });
    flushAll();
    expect(favStore.localQuery()).toBe('Skia');
    expect(favStore.local()?.videos.map((v) => v.id)).toEqual(['BV1fav1']);
    expect(h.intents).toEqual([]);

    // 2. Local initial failure shows RetryState and suppresses EmptyState ('这个收藏夹还是空的').
    favStore.setLocalQuery('');
    h.intents.length = 0;
    syncPage(
      makeProjection({
        mode: 'local',
        local: makeLocalProjection({
          videos: [],
          childFolders: [],
        }),
      }),
      { phase: 'initial', message: '本地收藏夹读取失败', retryable: true },
    );
    expect(
      h.findA11yNodes((s) => s.role === A11yRole.Heading && s.label === '加载失败'),
    ).toHaveLength(1);
    expect(h.findA11yNodes((s) => s.label === '本地收藏夹读取失败')).toHaveLength(1);
    expect(h.findA11yNodes((s) => s.label === '这个收藏夹还是空的')).toHaveLength(0);
    h.clickA11y('重试');
    expect(h.intents).toEqual([{ kind: 'retry', phase: 'initial' }]);

    // 3. Cloud wide split initial failure when no folders exist suppresses '还没有创建 B 站收藏夹'!
    h.intents.length = 0;
    syncPage(
      makeProjection({
        mode: 'cloud',
        cloud: makeCloudProjection({ folders: [], activeFolderId: '', videos: [] }),
      }),
      { phase: 'initial', message: '断网无法加载云端收藏夹', retryable: true },
    );
    expect(getPrimaryScrollId()).not.toBeNull();
    expect(
      h.findA11yNodes((s) => s.role === A11yRole.Heading && s.label === '加载失败'),
    ).toHaveLength(1);
    expect(h.findA11yNodes((s) => s.label === '还没有创建 B 站收藏夹')).toHaveLength(0);
    h.clickA11y('重试');
    expect(h.intents).toEqual([{ kind: 'retry', phase: 'initial' }]);

    // 4. Cloud search input focuses host IME with search: true + refresh failure banner keeps videos visible!
    h.intents.length = 0;
    syncPage(makeProjection({ mode: 'cloud' }), {
      phase: 'refresh',
      message: '收藏夹刷新失败',
      retryable: true,
    });
    const cloudSearch = h.findA11yNodes((s) => s.role === A11yRole.TextInput)[0]!;
    h.interactions.dispatchClick(cloudSearch);
    flushAll();
    expect(focusCalls[focusCalls.length - 1]!.opts.search).toBe(true);
    const cloudInputId = focusCalls[focusCalls.length - 1]!.id;
    docs.set(cloudInputId, '前端');
    dispatchTextInputHostEvent({ kind: 'imeSync', controllerId: cloudInputId });
    dispatchTextInputHostEvent({ kind: 'submit', controllerId: cloudInputId });
    flushAll();
    expect(h.intents).toContainEqual({
      kind: 'favoritesAction',
      op: 'setCloudKeyword',
      keyword: '前端',
    });

    h.intents.length = 0;
    expect(
      h.findA11yNodes((s) => s.role === A11yRole.Heading && s.label === '刷新失败'),
    ).toHaveLength(1);
    expect(
      h.findA11yNodes((s) => s.role === A11yRole.Button && s.label === '云端精选一'),
    ).toHaveLength(1);
    h.clickA11y('重试');
    expect(h.intents).toEqual([{ kind: 'retry', phase: 'refresh' }]);

    // 5. Cloud append failure shows footer RetryState and suppresses end-of-list footerText!
    h.intents.length = 0;
    syncPage(
      makeProjection({
        mode: 'cloud',
        cloud: makeCloudProjection({ hasMore: false }),
      }),
      { phase: 'append', message: '追加云端收藏视频失败', retryable: true },
    );
    expect(
      h.findA11yNodes((s) => s.role === A11yRole.Heading && s.label === '加载更多失败'),
    ).toHaveLength(1);
    expect(h.findA11yNodes((s) => s.label === '追加云端收藏视频失败')).toHaveLength(1);
    expect(h.findA11yNodes((s) => s.label === '已加载全部 2 个条目')).toHaveLength(0);
    h.clickA11y('重试');
    expect(h.intents).toEqual([{ kind: 'retry', phase: 'append' }]);

    // 6. PGC append failure suppresses PGC footerText and emits retry('append').
    h.intents.length = 0;
    syncPage(
      makeProjection({
        mode: 'pgc',
        pgc: makePgcProjection({ hasMore: false }),
      }),
      { phase: 'append', message: '追加追番列表失败', retryable: true },
    );
    expect(
      h.findA11yNodes((s) => s.role === A11yRole.Heading && s.label === '加载更多失败'),
    ).toHaveLength(1);
    expect(h.findA11yNodes((s) => s.label === '已显示全部 2 部')).toHaveLength(0);
    h.clickA11y('重试');
    expect(h.intents).toEqual([{ kind: 'retry', phase: 'append' }]);

    activeApp.unmount();
    activeApp = null;
    h.assertZeroLeaks();
  });

  test('B5: clicking remove on unavailable cloud favorite opens TS confirm before emitting removeVideo', () => {
    const h = setupHarness(1280, 800);
    activeHarness = h;
    const store = createFavoritesStore(
      { overlay: h.overlay, queueVisible: () => true },
      makeProjection({
        mode: 'cloud',
        cloud: makeCloudProjection({
          videos: [
            makeVideo(0, {
              id: 'BV1INVALID01',
              title: '已失效视频',
              unavailable: true,
              canOpen: false,
              canPlay: false,
              canRemove: true,
            }),
          ],
        }),
      }),
    );

    activeApp = mountInHarness(h, (scope) =>
      FavoritesView(scope, {
        width: () => 1280,
        height: () => 800,
        viewportHeight: () => 800,
        frame: () => makeFrame(1280, 800),
        dark: () => false,
        reduced: () => false,
        store,
        interactions: h.interactions,
      }),
    );
    flushAll();

    h.intents.length = 0;
    h.clickA11y('移除失效视频 已失效视频');
    expect(h.overlay.activeKind()).toBe('confirm');
    expect(h.intents.filter((i) => i.kind === 'favoritesAction')).toEqual([]);

    expect(h.overlay.confirmActive()).toBe(true);
    expect(h.intents).toContainEqual({
      kind: 'favoritesAction',
      op: 'removeVideo',
      id: 'BV1INVALID01',
    });

    activeApp.unmount();
    activeApp = null;
    h.assertZeroLeaks();
  });

  test('B6: cloud "+" trigger with (cloud, undefined, anchor) opens public/private menu instead of skipping to input', () => {
    const h = setupHarness(1280, 800);
    activeHarness = h;
    const store = createFavoritesStore(
      { overlay: h.overlay, queueVisible: () => true },
      makeProjection({ mode: 'cloud', cloud: makeCloudProjection({ canCreate: true }) }),
    );

    store.createFolder('cloud', undefined, [100, 120, 44, 44]);
    expect(h.overlay.activeKind()).toBe('menu');
    const active = h.overlay.active();
    expect(active?.kind).toBe('menu');
    if (active?.kind === 'menu') {
      expect(active.items.map((item) => item.label)).toEqual(['新建公开收藏夹', '新建私密收藏夹']);
    }

    h.overlay.dismiss(true);
    h.assertZeroLeaks();
  });

  test('A7: desktop QueueBar Play All and Enqueue buttons keep 36dp visual pill inside >=44dp hit target', () => {
    const h = setupHarness(1280, 800);
    activeHarness = h;
    const store = createFavoritesStore(
      { overlay: h.overlay, queueVisible: () => true },
      makeProjection({ mode: 'local' }),
    );
    activeApp = mountInHarness(h, (scope) =>
      FavoritesView(scope, {
        width: () => 1280,
        height: () => 800,
        viewportHeight: () => 800,
        frame: () => makeFrame(1280, 800),
        dark: () => false,
        reduced: () => false,
        store,
        interactions: h.interactions,
      }),
    );
    flushAll();

    for (const label of ['播放全部', '加入队列']) {
      const btn = h.findA11yNodes((s) => s.label === label)[0]!;
      const outerStyle = h.mock.getNodeStyle(btn);
      expect(dimLength(outerStyle?.minSize?.height)).toBeGreaterThanOrEqual(44);
      const inner = h.mock.core.engine.children(btn)[0]!;
      expect(dimLength(h.mock.getNodeStyle(inner)?.size?.height)).toBe(36);
    }

    activeApp.unmount();
    activeApp = null;
    h.assertZeroLeaks();
  });
});
