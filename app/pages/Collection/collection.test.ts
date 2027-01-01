import { afterEach, describe, expect, test } from 'bun:test';
import { flushAll, mountLimApp, signal, type MountedLimApp } from '@lim/signals-runtime';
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
} from '@lim/signals-widgets';
import { createStrictMockLimCore } from '../../../lim/bindings/js/signals-runtime/tests/mockLimCore';
import type { CollectionProjection } from '../../contracts/collection';
import type { FeedCardProjection } from '../../contracts/feed';
import type { LoadFailure } from '../../contracts/loadFailure';
import type { PageFrame } from '../../contracts/page';
import { resetFeedCardMenuSession } from '../../features/videoCard/feedMenu';
import { observedLayoutCount } from '../../native/layoutMeasure';
import {
  lookupCoverDecorEntry,
  type LimMediaImageGlobal,
  type MediaImageBindOptions,
} from '../../native/mediaImage';
import type { LimMotionGlobal } from '../../native/motion';
import {
  clearPrimaryScrolls,
  clearScrollOffsetObservers,
  getPrimaryScrollId,
  primaryScrollStackDepth,
  type LimScrollGlobal,
} from '../../native/scroll';
import { setTestUiIntentSink, type UiIntent } from '../../native/uiIntents';
import { createCollectionStore } from '../../stores/collection';
import { createTsOverlayStore } from '../../stores/overlay';
import { HIT_TARGET_MIN } from '../../theme/tokens';
import { mountCollectionPage, resolveCollectionFrame, type CollectionPageAddress } from './view';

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

function makeFrame(width: number, height: number): PageFrame {
  const edge = width <= 750 ? 16 : width < 1280 ? 24 : 32;
  const contentWidth = Math.min(Math.max(1, width - edge * 2), 1248);
  const x = edge + Math.max(0, width - edge * 2 - contentWidth) * 0.5;
  return {
    x,
    y: edge,
    width: contentWidth,
    height: Math.max(1, height - edge),
    top: edge,
    bottom: width <= 750 ? 80 : 0,
  };
}

function makeEpisode(
  index: number,
  overrides: Partial<FeedCardProjection> = {},
): FeedCardProjection {
  return {
    index,
    mediaKey: `BV1COL${String(index).padStart(5, '0')}`,
    aid: 800 + index,
    coverAsset: `m:ep-${index}`,
    title: `合集第 ${index + 1} 集 · 现场实录`,
    author: '音乐现场 Studio',
    authorId: '10001',
    playCount: 32_100 + index * 500,
    durationMs: 318_000,
    publishTs: 1_760_000_000,
    progress: null,
    editorialNote: '',
    rank: null,
    canOpenMenu: true,
    ...overrides,
  };
}

function makeProjection(overrides: Partial<CollectionProjection> = {}): CollectionProjection {
  const episodes = overrides.episodes ?? [makeEpisode(0), makeEpisode(1), makeEpisode(2)];
  return {
    frame: makeFrame(1024, 768),
    mid: '10001',
    authenticated: true,
    isSelf: false,
    profile: {
      mid: '10001',
      name: '音乐现场 Studio',
      sign: '每周分享现场演出',
      avatarAsset: 'm:avatar-10001',
      fans: 88_000,
      followingCount: 42,
      likeNum: 650_000,
      following: true,
    },
    folder: {
      id: '77',
      kind: 'season',
      title: '2026 夏季巡演合集',
      description: '完整巡演现场高清收录',
      total: episodes.length,
    },
    episodes,
    loading: false,
    pending: false,
    appending: false,
    hasMore: false,
    issues: [],
    ...overrides,
  };
}

interface Harness {
  readonly mock: ReturnType<typeof createStrictMockLimCore>;
  readonly root: NodeHandle;
  readonly interactions: InteractionRegistry;
  readonly a11yNodes: Map<NodeHandle, LimA11yNodeSpec>;
  readonly activeSlots: Set<SlotHandle>;
  readonly activeScrolls: Set<number>;
  readonly activeMediaBindings: Set<number>;
  readonly mediaBindOpts: Map<number, MediaImageBindOptions | undefined>;
  findA11yNodes(predicate: (spec: LimA11yNodeSpec) => boolean): NodeHandle[];
  cleanup(): void;
}

function setupHarness(width = 1024, height = 768): Harness {
  const mock = createStrictMockLimCore();
  const activeSlots = new Set<SlotHandle>();
  const origCreateSlot = mock.core.engine.createSlot.bind(mock.core.engine);
  const origDestroySlot = mock.core.engine.destroySlot.bind(mock.core.engine);
  (mock.core.engine as { createSlot: typeof origCreateSlot }).createSlot = ((
    kind: Parameters<typeof origCreateSlot>[0],
    initial: Parameters<typeof origCreateSlot>[1],
  ) => {
    const slot = origCreateSlot(kind, initial);
    activeSlots.add(slot);
    return slot;
  }) as typeof origCreateSlot;
  (mock.core.engine as { destroySlot: typeof origDestroySlot }).destroySlot = (slot) => {
    activeSlots.delete(slot);
    origDestroySlot(slot);
  };

  g.__lim_core = mock.core;
  const root = mock.core.engine.createViewport(1, { width, height }, 2);

  const a11yNodes = new Map<NodeHandle, LimA11yNodeSpec>();
  const activeScrolls = new Set<number>();
  const activeMediaBindings = new Set<number>();
  const mediaBindOpts = new Map<number, MediaImageBindOptions | undefined>();
  const scrollOffsets = new Map<number, readonly [number, number]>();

  let nextScrollId = 1;
  let nextMediaId = 1;

  g.__lim_host_io = {
    setNodeCapabilities() {},
    clearNodeCapabilities() {},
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
    subscribe() {},
    unsubscribe() {},
    setEventThreshold() {},
    destroy(id) {
      activeScrolls.delete(id);
      scrollOffsets.delete(id);
    },
  };

  g.__lim_motion = {
    createSpring: () => 1,
    setSpringTarget() {},
    snapSpring() {},
    impulseSpring() {},
    destroySpring() {},
    createLiquidLens: () => 0,
    setLensTarget() {},
    snapLens() {},
    impulseLens() {},
    destroyLiquidLens() {},
    createHero: () => 0,
    setHeroState() {},
    impulseHero() {},
    destroyHero() {},
    createElastic: (slot) => {
      mock.core.engine.setSlot(slot, [1, 0, 0, 0, 1, 0, 0, 0, 1] as Matrix3);
      return 1;
    },
    setElasticTarget() {},
    impulseElastic() {},
    snapElastic() {},
    destroyElastic() {},
    createClock: () => 0,
    setClockRunning() {},
    destroyClock() {},
    isActive: () => false,
    hasActiveAnimations: () => false,
  };

  g.__lim_media_image = {
    bind(_node, _assetKey, _role, _imageSlot, _alphaSlot, opts) {
      const id = nextMediaId++;
      activeMediaBindings.add(id);
      mediaBindOpts.set(id, opts);
      const picture = mock.core.skia.recordPicture([]) as unknown as ReactivePictureHandle;
      return { id, picture };
    },
    update(id, _assetKey, _role, opts) {
      if (!activeMediaBindings.has(id)) return false;
      mediaBindOpts.set(id, opts);
      return true;
    },
    unbind(id) {
      mediaBindOpts.delete(id);
      return activeMediaBindings.delete(id);
    },
  };

  const interactions = new InteractionRegistry();

  function findA11yNodes(predicate: (spec: LimA11yNodeSpec) => boolean): NodeHandle[] {
    const out: NodeHandle[] = [];
    for (const [node, spec] of a11yNodes) {
      if (!mock.core.engine.containsNode(node)) continue;
      if (predicate(spec)) out.push(node);
    }
    return out;
  }

  function cleanup(): void {
    resetFeedCardMenuSession();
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
    activeMediaBindings,
    mediaBindOpts,
    findA11yNodes,
    cleanup,
  };
}

function assertZeroLeaks(h: Harness): void {
  flushAll();
  expect(h.mock.liveNodeCount()).toBe(1);
  expect(h.mock.core.engine.slotCount()).toBe(0);
  expect(h.activeSlots.size).toBe(0);
  expect(h.mock.livePictureCount()).toBe(0);
  expect(h.mock.liveReactiveCount()).toBe(0);
  expect(h.mock.liveEffectCount()).toBe(0);
  expect(h.activeScrolls.size).toBe(0);
  expect(getPrimaryScrollId()).toBeNull();
  expect(primaryScrollStackDepth()).toBe(0);
  expect(h.activeMediaBindings.size).toBe(0);
  expect(observedLayoutCount()).toBe(0);
}

let activeApp: MountedLimApp | null = null;
let activeHarness: Harness | null = null;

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

describe('CollectionStore actions and card menu integration', () => {
  test('dispatches playback, author, pagination, retry, and feed card menu actions', () => {
    const intents: UiIntent[] = [];
    const overlay = createTsOverlayStore((i) => intents.push(i));
    const store = createCollectionStore({
      emitIntent: (i) => intents.push(i),
      overlay,
      queueVisible: () => true,
    });
    store.sync(makeProjection());

    store.playAll();
    store.enqueueAll();
    store.openVideo(1);
    store.openAuthor('10001');
    store.loadMore();
    store.refresh();
    store.retry('initial');
    store.back();

    expect(intents).toEqual([
      { kind: 'collectionAction', op: 'playAll' },
      { kind: 'collectionAction', op: 'enqueueAll' },
      { kind: 'collectionAction', op: 'openVideo', index: 1 },
      { kind: 'collectionAction', op: 'openAuthor', mid: '10001' },
      { kind: 'collectionAction', op: 'loadMore' },
      { kind: 'collectionAction', op: 'refresh' },
      { kind: 'retry', phase: 'initial' },
      { kind: 'back' },
    ]);

    // Card menu via shared openFeedCardMenu
    intents.length = 0;
    const ep = makeEpisode(0);
    store.openCardMenu(ep, [40, 80, 44, 44]);
    expect(overlay.activeKind()).toBe('menu');
    expect(intents).toContainEqual({
      kind: 'collectionAction',
      op: 'queryCardFacts',
      videoId: ep.mediaKey,
    });
    expect(overlay.selectMenu(0)).toBeTrue();
    expect(intents).toContainEqual({
      kind: 'collectionAction',
      op: 'queueNext',
      videoId: ep.mediaKey,
    });
  });
});

describe('CollectionView & mountCollectionPage UI, interactions, states & zero leaks', () => {
  test('renders ProfileHeaderCard, folder controls, episodes, overflow menu, retry, and zero leaks', () => {
    const h = setupHarness(1024, 768);
    activeHarness = h;

    const intents: UiIntent[] = [];
    const queueEnabled = signal(true);
    const overlay = createTsOverlayStore((i) => intents.push(i));
    const store = createCollectionStore({
      emitIntent: (i) => intents.push(i),
      overlay,
      queueVisible: () => queueEnabled(),
    });

    const address = signal<CollectionPageAddress>({
      route: 'collection',
      w: 1024,
      h: 768,
      viewportHeight: 768,
      dpr: 2,
      top: 0,
      bottom: 0,
      mini: 0,
      params: { mid: '10001', id: '77', kind: 'season' },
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
        userId: '99999',
        frame: makeFrame(1024, 768),
        collectionData: makeProjection(),
      },
    });

    activeApp = mountLimApp(
      (scope) =>
        mountCollectionPage(scope, {
          address,
          dark: () => false,
          reduced: () => false,
          interactions: h.interactions,
          stores: { collection: store },
        }).node,
      { viewport: 1, root: h.root },
    );
    flushAll();

    // Primary scroll registered
    expect(getPrimaryScrollId()).not.toBeNull();

    // Play all and enqueue all buttons have >= 44 dp hit height
    const playAllBtn = h.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '播放全部',
    )[0]!;
    const enqueueAllBtn = h.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '全部加入队列',
    )[0]!;
    expect(dimLength(h.mock.getNodeStyle(playAllBtn)?.minSize?.height)).toBeGreaterThanOrEqual(
      HIT_TARGET_MIN,
    );
    expect(dimLength(h.mock.getNodeStyle(enqueueAllBtn)?.minSize?.height)).toBeGreaterThanOrEqual(
      HIT_TARGET_MIN,
    );
    expect(h.interactions.dispatchClick(playAllBtn)).toBeTrue();
    expect(h.interactions.dispatchClick(enqueueAllBtn)).toBeTrue();
    expect(intents).toEqual([
      { kind: 'collectionAction', op: 'playAll' },
      { kind: 'collectionAction', op: 'enqueueAll' },
    ]);

    // Click compact creator header opens creator space
    intents.length = 0;
    const authorBtn = h.findA11yNodes(
      (s) => s.role === A11yRole.Button && (s.label ?? '').includes('音乐现场 Studio'),
    )[0]!;
    expect(h.interactions.dispatchClick(authorBtn)).toBeTrue();
    expect(intents).toEqual([{ kind: 'collectionAction', op: 'openAuthor', mid: '10001' }]);

    // Click episode 02 opens video index 1
    intents.length = 0;
    const ep2Btn = h.findA11yNodes(
      (s) => s.role === A11yRole.Button && (s.label ?? '').startsWith('02 '),
    )[0]!;
    expect(h.interactions.dispatchClick(ep2Btn)).toBeTrue();
    expect(intents).toEqual([{ kind: 'collectionAction', op: 'openVideo', index: 1 }]);

    // Space tabs context FilterPills rendered with 合集 selected
    const spaceTabs = h.findA11yNodes((s) => s.role === A11yRole.Tab);
    expect(spaceTabs.map((n) => h.a11yNodes.get(n)?.label)).toEqual([
      '投稿',
      '合集',
      '收藏',
      '动态',
      '投币',
      '点赞',
    ]);
    const collectionsTab = spaceTabs.find((n) => h.a11yNodes.get(n)?.label === '合集')!;
    expect(h.a11yNodes.get(collectionsTab)?.selected).toBeTrue();

    // P0-08 / C2-06: Episode covers no longer pass Rust coverDecor; pure-TS CoverOverlayDecor
    // registers hairline borderColor ONLY (duration lives in text column, NOT badge on cover).
    const coverBinds = Array.from(h.mediaBindOpts.values()).filter(
      (opts) => opts?.mediaKey?.startsWith('BV1COL') === true,
    );
    expect(coverBinds).toHaveLength(3);
    expect(coverBinds[0]?.coverDecor).toBeUndefined();
    const decorEntry = lookupCoverDecorEntry([
      coverBinds[0]?.mediaInstanceKey,
      coverBinds[0]?.mediaKey,
    ]);
    expect(decorEntry).not.toBeNull();
    expect(decorEntry?.spec.rightText).toBeUndefined();
    expect(decorEntry?.spec.durationText).toBeUndefined();
    expect(decorEntry?.spec.badgeInset).toBeUndefined();
    expect(decorEntry?.spec.badgeRadius).toBeUndefined();
    expect(decorEntry?.spec.badgeFontSize).toBeUndefined();
    expect(decorEntry?.spec.borderColor).toBeDefined();

    // Hovering an episode row reveals the >= 44 dp overflow button and clicking opens the feed card menu
    intents.length = 0;
    const epRow = h.findA11yNodes(
      (s) => s.role === A11yRole.Button && (s.label?.includes('第 1 集') ?? false),
    )[0]!;
    h.interactions.dispatchHover(epRow);
    flushAll();
    const moreBtns = h.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '剧集更多操作',
    );
    expect(moreBtns).toHaveLength(1);
    expect(dimLength(h.mock.getNodeStyle(moreBtns[0]!)?.minSize?.width)).toBeGreaterThanOrEqual(
      HIT_TARGET_MIN,
    );
    expect(dimLength(h.mock.getNodeStyle(moreBtns[0]!)?.minSize?.height)).toBeGreaterThanOrEqual(
      HIT_TARGET_MIN,
    );
    expect(h.interactions.dispatchClick(moreBtns[0]!)).toBeTrue();
    expect(overlay.activeKind()).toBe('menu');

    // Empty state + initial load failure retry
    overlay.reset();
    const failure: LoadFailure = { phase: 'initial', message: '合集加载失败', retryable: true };
    store.sync(makeProjection({ episodes: [] }), failure);
    flushAll();

    intents.length = 0;
    const retryBtn = h.findA11yNodes((s) => s.role === A11yRole.Button && s.label === '重试')[0]!;
    expect(h.interactions.dispatchClick(retryBtn)).toBeTrue();
    expect(intents).toEqual([{ kind: 'retry', phase: 'initial' }]);

    // Unmount and assert zero leaks
    activeApp.unmount();
    activeApp = null;
    assertZeroLeaks(h);
  });

  test('w4fix_b10: collection view restores top-level host initialScrollY and scrollResetToken on VirtualList', () => {
    const h = setupHarness(1024, 768);
    activeHarness = h;
    const intents: UiIntent[] = [];
    const emit = (intent: UiIntent) => {
      intents.push(intent);
      return { ok: true as const };
    };
    const overlay = createTsOverlayStore(emit);
    const store = createCollectionStore({ emitIntent: emit, overlay, queueVisible: () => false });

    const episodes = Array.from({ length: 24 }, (_, i) => makeEpisode(i));
    const proj = {
      ...makeProjection({ episodes }),
      initialScrollY: 220,
      scrollResetToken: 1,
    } as CollectionProjection;
    const addr = signal<CollectionPageAddress>({
      route: 'collection',
      w: 1024,
      h: 768,
      viewportHeight: 768,
      top: 24,
      bottom: 0,
      mini: 0,
      safeInsets: { top: 28, right: 12, bottom: 18, left: 12 },
      coarse: false,
      dpr: 2,
      params: null,
      settings: null,
      systemDark: false,
      fullscreen: false,
      reduced: true,
      loading: false,
      failed: false,
      generation: 'g1',
      snapshot: {
        empty: false,
        hasGrid: false,
        next: false,
        pending: false,
        authenticated: true,
        userId: '10001',
        collectionData: proj,
      },
    });

    // resolveCollectionFrame consumes unified safeInsets when snapshot.frame is absent
    const resolvedFrame = resolveCollectionFrame(addr());
    expect(resolvedFrame.y).toBe(28);
    expect(resolvedFrame.bottom).toBe(18);
    expect(resolvedFrame.x).toBe(36); // edgeMargin(1024)=24 + safeInsets.left=12

    let mounted: ReturnType<typeof mountCollectionPage> | null = null;
    activeApp = mountLimApp(
      (scope) => {
        mounted = mountCollectionPage(scope, {
          address: addr,
          dark: () => false,
          reduced: () => true,
          interactions: h.interactions,
          stores: { collection: store },
        });
        return mounted.node;
      },
      { viewport: 1, root: h.root },
    );
    flushAll();

    const scrollId = getPrimaryScrollId();
    expect(scrollId).not.toBeNull();
    expect(g.__lim_scroll?.offset(scrollId!)[1]).toBe(220);

    // Bumping top-level scrollResetToken scrolls back to 0
    const resetAddr: CollectionPageAddress = {
      ...addr(),
      snapshot: {
        ...addr().snapshot!,
        collectionData: {
          ...proj,
          scrollResetToken: 2,
        } as CollectionProjection,
      },
    };
    addr(resetAddr);
    mounted!.sync(resetAddr);
    flushAll();
    expect(g.__lim_scroll?.offset(scrollId!)[1]).toBe(0);

    activeApp.unmount();
    activeApp = null;
    assertZeroLeaks(h);
  });
});
