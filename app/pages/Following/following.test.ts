import { afterEach, describe, expect, test } from 'bun:test';
import {
  flushAll,
  flushDeferredDisposals,
  mountLimApp,
  signal,
  type MountedLimApp,
} from '@lim/signals-runtime';
import type {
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
import type { DynamicPostProjection } from '../../contracts/community';
import type { FeedCardProjection } from '../../contracts/feed';
import type { FollowingProjection, PortalCreatorProjection } from '../../contracts/following';
import type { LoadFailure } from '../../contracts/loadFailure';
import type { PageFrame } from '../../contracts/page';
import { resetFeedCardMenuSession } from '../../features/videoCard/feedMenu';
import type { LimMediaImageGlobal, MediaImageBindOptions } from '../../native/mediaImage';
import { resetMockTweens, type LimMotionGlobal } from '../../native/motion';
import {
  clearPrimaryScrolls,
  clearScrollOffsetObservers,
  dispatchScrollStateEvents,
  getPrimaryScrollId,
  type LimScrollGlobal,
  type PullOverscrollConfig,
} from '../../native/scroll';
import { setTestUiIntentSink, type UiIntent } from '../../native/uiIntents';
import { createFollowingStore } from '../../stores/following';
import { createTsOverlayStore } from '../../stores/overlay';
import { edgeMargin } from '../../theme/tokens';
import {
  FOLLOWING_TABS,
  FollowingView,
  estimateDynamicCardHeight,
  mountFollowingPage,
  type FollowingPageAddress,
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

function makeFrame(width: number, height: number): PageFrame {
  const margin = edgeMargin(width);
  const top = 48;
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

function makeCreator(overrides: Partial<PortalCreatorProjection> = {}): PortalCreatorProjection {
  return {
    mid: '10001',
    name: '音乐台',
    avatarAsset: 'm:avatar-1',
    isLive: false,
    hasUpdate: false,
    ...overrides,
  };
}

function makeVideo(overrides: Partial<FeedCardProjection> = {}): FeedCardProjection {
  const index = overrides.index ?? 0;
  return {
    index,
    mediaKey: `BV1FOL0000${index}`,
    aid: 1000 + index,
    coverAsset: `m:cover-${index}`,
    title: `关注视频标题 ${index}`,
    author: `创作者 ${index}`,
    authorId: `${20000 + index}`,
    playCount: 45_600,
    durationMs: 245_000,
    publishTs: 1_700_000_000,
    progress: null,
    editorialNote: '',
    rank: null,
    canOpenMenu: true,
    ...overrides,
  };
}

function makeDynamic(overrides: Partial<DynamicPostProjection> = {}): DynamicPostProjection {
  return {
    id: '880001',
    kind: 'draw',
    title: '录音棚日记',
    authorMid: '10001',
    authorName: '音乐台',
    authorAvatarAsset: 'm:avatar-1',
    pubTimeLabel: '10分钟前',
    pubTs: 1_700_000_000,
    text: '分享今天录制的现场片段',
    emotes: [],
    mentions: {},
    hasFullArticle: false,
    images: [],
    attachments: [],
    orig: null,
    liked: false,
    likeCount: 12,
    commentCount: 3,
    forwardCount: 1,
    canOpenCard: true,
    canOpenComments: true,
    canLike: true,
    ...overrides,
  };
}

function makeProjection(overrides: Partial<FollowingProjection> = {}): FollowingProjection {
  return {
    frame: makeFrame(1280, 800),
    authenticated: true,
    authKnown: true,
    loginPrompt: false,
    portalLoading: false,
    feedType: 'video',
    hostMid: '',
    creators: [
      makeCreator({ mid: '10001', name: '直播主播', isLive: true }),
      makeCreator({ mid: '10002', name: '更新作者', hasUpdate: true }),
    ],
    videos: [makeVideo({ index: 0 }), makeVideo({ index: 1 })],
    dynamics: [],
    loading: false,
    pending: false,
    appending: false,
    hasMore: true,
    issues: [],
    ...overrides,
  };
}

function makeSecondaryPointer(x = 120, y = 200): PointerDetail {
  return {
    pointerId: 1,
    device: 'mouse',
    phase: 'up',
    viewportPos: [x, y],
    downPos: [x, y],
    localPos: [10, 10],
    timestampSecs: 1,
    shift: false,
    secondary: true,
  };
}

interface TestHarness {
  readonly mock: ReturnType<typeof createStrictMockLimCore>;
  readonly root: NodeHandle;
  readonly interactions: InteractionRegistry;
  readonly a11yNodes: Map<NodeHandle, LimA11yNodeSpec>;
  readonly activeScrolls: Set<number>;
  readonly activeSprings: Set<number>;
  readonly rectTweens: Map<number, SlotHandle<'vec4'>>;
  readonly activeElastics: Set<number>;
  readonly activeMediaBindings: Map<
    number,
    { readonly node: NodeHandle; readonly assetKey: string }
  >;
  findA11yNodes(predicate: (spec: LimA11yNodeSpec) => boolean): NodeHandle[];
  clickNode(node: NodeHandle): void;
  cleanup(): void;
}

function setupHarness(width = 1280, height = 800): TestHarness {
  const mock = createStrictMockLimCore();
  g.__lim_core = mock.core;
  const root = mock.core.engine.createViewport(1, { width, height }, 2);

  const a11yNodes = new Map<NodeHandle, LimA11yNodeSpec>();
  const activeScrolls = new Set<number>();
  const activeSprings = new Set<number>();
  const activeElastics = new Set<number>();
  const activeMediaBindings = new Map<
    number,
    {
      readonly node: NodeHandle;
      readonly assetKey: string;
      readonly opts?: MediaImageBindOptions | undefined;
    }
  >();
  const scrollOffsets = new Map<number, readonly [number, number]>();
  const springSlots = new Map<number, SlotHandle<'scalar'>>();
  const elasticSlots = new Map<number, SlotHandle<'matrix'>>();

  let nextScrollId = 1;
  let nextSpringId = 1;
  let nextElasticId = 1;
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
    destroy(id) {
      activeScrolls.delete(id);
      scrollOffsets.delete(id);
    },
  };

  const rectTweens = new Map<number, SlotHandle<'vec4'>>();
  let nextTweenId = 1;
  g.__lim_motion = {
    createVec4Tween(slot) {
      const id = nextTweenId++;
      rectTweens.set(id, slot);
      return id;
    },
    startVec4Tween(id, value) {
      mock.core.engine.setSlot(rectTweens.get(id)!, value);
      return 1;
    },
    snapVec4Tween(id, value) {
      mock.core.engine.setSlot(rectTweens.get(id)!, value);
    },
    cancelTween() {},
    destroyTween(id) {
      rectTweens.delete(id);
    },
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
    createElastic(matrixSlot) {
      const id = nextElasticId++;
      activeElastics.add(id);
      elasticSlots.set(id, matrixSlot);
      mock.core.engine.setSlot(matrixSlot, [1, 0, 0, 0, 1, 0, 0, 0, 1] as Matrix3);
      return id;
    },
    setElasticTarget(id, sx, sy, tx, ty) {
      const slot = elasticSlots.get(id);
      if (slot) mock.core.engine.setSlot(slot, [sx, 0, tx, 0, sy, ty, 0, 0, 1] as Matrix3);
    },
    snapElastic(id, sx, sy, tx, ty) {
      const slot = elasticSlots.get(id);
      if (slot) mock.core.engine.setSlot(slot, [sx, 0, tx, 0, sy, ty, 0, 0, 1] as Matrix3);
    },
    impulseElastic() {},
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
    bind(node, assetKey, _role, _imageSlot, _alphaSlot, opts) {
      const id = nextMediaId++;
      activeMediaBindings.set(id, { node, assetKey, opts });
      const picture = mock.core.skia.recordPicture([]) as unknown as ReactivePictureHandle;
      return { id, picture };
    },
    update(id, assetKey, _role, opts) {
      const existing = activeMediaBindings.get(id);
      if (!existing) return false;
      activeMediaBindings.set(id, { node: existing.node, assetKey, opts });
      return true;
    },
    unbind(id) {
      return activeMediaBindings.delete(id);
    },
  };

  const interactions = new InteractionRegistry();

  function findA11yNodes(predicate: (spec: LimA11yNodeSpec) => boolean): NodeHandle[] {
    const out: NodeHandle[] = [];
    for (const [node, spec] of a11yNodes.entries()) {
      if (!mock.core.engine.containsNode(node)) continue;
      if (predicate(spec)) out.push(node);
    }
    return out;
  }

  function clickNode(node: NodeHandle): void {
    interactions.dispatchClick(node);
    flushAll();
  }

  function cleanup(): void {
    resetFeedCardMenuSession();
    resetA11yRegistry();
    clearPrimaryScrolls();
    clearScrollOffsetObservers();
    resetMockTweens();
    setTestUiIntentSink(null);
    g.__lim_core = undefined;
    g.__lim_host_io = undefined;
    g.__lim_a11y = undefined;
    g.__lim_scroll = undefined;
    g.__lim_motion = undefined;
    g.__lim_media_image = undefined;
  }

  return {
    mock,
    root,
    interactions,
    a11yNodes,
    activeScrolls,
    activeSprings,
    rectTweens,
    activeElastics,
    activeMediaBindings,
    findA11yNodes,
    clickNode,
    cleanup,
  };
}

let activeApp: MountedLimApp | null = null;
let activeHarness: TestHarness | null = null;

afterEach(() => {
  if (activeApp !== null) {
    activeApp.unmount();
    flushAll();
    flushDeferredDisposals();
    activeApp = null;
  }
  if (activeHarness !== null) {
    activeHarness.cleanup();
    activeHarness = null;
  }
});

describe('FollowingStore', () => {
  test('emits typed intents, opens feed card & dynamic menus, and guards guest likes', () => {
    const intents: UiIntent[] = [];
    const overlay = createTsOverlayStore((i) => intents.push(i));
    const store = createFollowingStore({
      emitIntent: (i) => intents.push(i),
      overlay,
      queueVisible: () => true,
    });

    store.sync(makeProjection());
    expect(store.feedType()).toBe('video');
    expect(store.mode()).toBe('videos');
    expect(store.showLoginGate()).toBe(false);

    // Selecting valid creator & clearing creator.
    store.selectCreator('10001');
    store.selectCreator('');
    store.selectCreator('0'); // ignored
    store.selectCreator('abc'); // ignored
    expect(intents).toEqual([
      { kind: 'followingAction', op: 'selectCreator', hostMid: '10001' },
      { kind: 'followingAction', op: 'selectCreator', hostMid: '' },
    ]);

    // Switching feed tab skips redundant current tab.
    intents.length = 0;
    store.selectFeedType('video');
    store.selectFeedType('all');
    expect(intents).toEqual([{ kind: 'followingAction', op: 'selectFeedType', feedType: 'all' }]);

    // Video card menu opens via shared openFeedCardMenu & dispatches actions.
    intents.length = 0;
    const video = makeVideo({ index: 0 });
    store.openCardMenu(video, [10, 20, 200, 120]);
    expect(overlay.activeKind()).toBe('menu');
    expect(intents.some((i) => i.kind === 'followingAction' && i.op === 'queryCardFacts')).toBe(
      true,
    );
    const activeMenu = overlay.active();
    expect(activeMenu?.kind).toBe('menu');
    if (activeMenu?.kind === 'menu') {
      const nextIdx = activeMenu.items.findIndex((item) => item.key === 'next');
      expect(nextIdx).toBeGreaterThanOrEqual(0);
      intents.length = 0;
      overlay.selectMenu(nextIdx);
      expect(intents).toEqual([
        { kind: 'followingAction', op: 'queueNext', videoId: video.mediaKey },
      ]);
    }

    // Dynamic menu opens via overlay.openMenu with copy/author/refresh.
    intents.length = 0;
    const post = makeDynamic({ id: '880001', authorMid: '10001' });
    store.openDynamicMenu(post, [50, 60, 44, 44]);
    const dynMenu = overlay.active();
    expect(dynMenu?.kind).toBe('menu');
    if (dynMenu?.kind === 'menu') {
      expect(dynMenu.items.map((item) => item.key)).toEqual(['copy', 'author', 'refresh']);
      intents.length = 0;
      overlay.selectMenu(0);
      expect(intents).toEqual([
        { kind: 'followingAction', op: 'copyDynamicLink', dynamicId: '880001' },
      ]);
    }

    // Authenticated like emits toggleDynamicLike; unauthenticated like redirects to login.
    intents.length = 0;
    store.toggleDynamicLike('880001', true);
    expect(intents).toEqual([
      { kind: 'followingAction', op: 'toggleDynamicLike', dynamicId: '880001', liked: true },
    ]);

    store.sync(makeProjection({ authenticated: false, authKnown: true }));
    expect(store.showLoginGate()).toBe(true);
    intents.length = 0;
    store.toggleDynamicLike('880001', true);
    expect(intents).toEqual([{ kind: 'followingAction', op: 'goLogin' }]);

    // loadMore deduplicates while in-flight and respects append failures.
    store.sync(makeProjection({ hasMore: true }));
    intents.length = 0;
    store.loadMore();
    store.loadMore();
    expect(intents).toEqual([{ kind: 'followingAction', op: 'loadMore' }]);

    store.sync(makeProjection({ hasMore: true }), {
      phase: 'append',
      message: '网络错误',
      retryable: true,
    });
    intents.length = 0;
    store.loadMore();
    expect(intents).toEqual([]);
    store.retry('append');
    expect(intents).toEqual([{ kind: 'retry', phase: 'append' }]);
  });
});

describe('FollowingView & mountFollowingPage', () => {
  test('mounts pinned UP strip + 3 tabs, registers primaryScroll, and handles creator/tab/card interactions cleanly', () => {
    const h = setupHarness(1280, 800);
    activeHarness = h;
    const intents: UiIntent[] = [];
    const overlay = createTsOverlayStore((i) => intents.push(i));
    const store = createFollowingStore({
      emitIntent: (i) => intents.push(i),
      overlay,
      queueVisible: () => true,
    });

    const addressSig = signal<FollowingPageAddress>({
      route: 'following',
      w: 1280,
      h: 800,
      viewportHeight: 800,
      dpr: 2,
      top: 48,
      bottom: 0,
      mini: 0,
      params: { feedType: 'video' },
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
        next: true,
        pending: false,
        authenticated: true,
        userId: '42',
        frame: makeFrame(1280, 800),
        followingData: makeProjection(),
      },
    });

    let mountedPage: ReturnType<typeof mountFollowingPage> | null = null;
    activeApp = mountLimApp(
      (scope) => {
        mountedPage = mountFollowingPage(scope, {
          address: addressSig,
          dark: () => false,
          reduced: () => false,
          interactions: h.interactions,
          stores: { following: store, overlay },
        });
        return mountedPage.node;
      },
      { viewport: 1, root: h.root },
    );
    flushAll();

    // Primary scroll is registered in video mode and the tab indicator owns a native rectangle tween.
    expect(getPrimaryScrollId()).not.toBeNull();
    expect(h.rectTweens.size).toBeGreaterThan(0);

    // Clicking live creator in UP strip navigates to creator space (openAuthor per UI spec).
    const liveCreatorNodes = h.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label?.includes('直播主播') === true,
    );
    expect(liveCreatorNodes.length).toBe(1);
    intents.length = 0;
    h.clickNode(liveCreatorNodes[0]!);
    expect(intents).toEqual([{ kind: 'followingAction', op: 'openAuthor', mid: '10001' }]);

    // Clicking "全部" opens standalone relations page (openRelations per UI spec).
    const allCreatorNodes = h.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '全部',
    );
    expect(allCreatorNodes.length).toBe(1);
    intents.length = 0;
    h.clickNode(allCreatorNodes[0]!);
    expect(intents).toEqual([{ kind: 'followingAction', op: 'openRelations' }]);

    // Verify restored 0.4.0 tab labels ('视频' / '全部动态' / '图文') and compact layout.
    const tabLabels = h
      .findA11yNodes((s) => s.role === A11yRole.Tab)
      .map((node) => h.a11yNodes.get(node)?.label);
    expect(tabLabels).toEqual(['视频', '全部动态', '图文']);
    const tabListNodes = h.findA11yNodes((s) => s.role === A11yRole.TabList);
    expect(tabListNodes.length).toBe(1);
    expect(h.mock.getNodeStyle(tabListNodes[0]!)?.size?.width).not.toEqual({
      tag: 'length',
      value: 300,
    });

    // Clicking tab '全部动态' emits selectFeedType('all').
    const allTabNodes = h.findA11yNodes((s) => s.role === A11yRole.Tab && s.label === '全部动态');
    expect(allTabNodes.length).toBe(1);
    intents.length = 0;
    h.clickNode(allTabNodes[0]!);
    expect(intents).toEqual([{ kind: 'followingAction', op: 'selectFeedType', feedType: 'all' }]);

    // Right-clicking first VideoCard opens feed card menu via overlay.
    const videoCardNodes = h.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '关注视频标题 0',
    );
    expect(videoCardNodes.length).toBe(1);
    expect(h.interactions.dispatchClick(videoCardNodes[0]!, makeSecondaryPointer())).toBe(true);
    flushAll();
    expect(overlay.activeKind()).toBe('menu');
    overlay.dismiss(true);

    // Switching to dynamic mode mounts VirtualList with primaryScroll.
    const dynAddr: FollowingPageAddress = {
      ...addressSig(),
      snapshot: {
        ...addressSig().snapshot!,
        followingData: makeProjection({
          feedType: 'all',
          videos: [],
          dynamics: [makeDynamic()],
        }),
      },
    };
    addressSig(dynAddr);
    mountedPage!.sync(dynAddr);
    flushAll();
    expect(getPrimaryScrollId()).not.toBeNull();
    expect(estimateDynamicCardHeight(makeDynamic({ text: '👩‍💻中'.repeat(200) }), false)).toBe(
      estimateDynamicCardHeight(makeDynamic({ text: 'W' }), false),
    );
    expect(estimateDynamicCardHeight(makeDynamic(), false)).toBeGreaterThan(120);

    // Unmount cleanly releases every native resource.
    activeApp.unmount();
    activeApp = null;
    flushAll();
    flushDeferredDisposals();
    expect(h.activeScrolls.size).toBe(0);
    expect(h.activeSprings.size).toBe(0);
    expect(h.rectTweens.size).toBe(0);
    expect(h.activeElastics.size).toBe(0);
    expect(h.activeMediaBindings.size).toBe(0);
    expect(getPrimaryScrollId()).toBeNull();
  });

  test('renders RetryState on initial/refresh/append failures and login gate when unauthenticated', () => {
    const h = setupHarness(390, 844);
    activeHarness = h;
    const intents: UiIntent[] = [];
    const overlay = createTsOverlayStore((i) => intents.push(i));
    const store = createFollowingStore({
      emitIntent: (i) => intents.push(i),
      overlay,
      queueVisible: () => true,
    });

    const initialErr: LoadFailure = {
      phase: 'initial',
      message: '网络连接超时',
      retryable: true,
    };
    store.sync(makeProjection({ videos: [], loading: false }), initialErr);

    activeApp = mountLimApp(
      (scope) =>
        FollowingView(scope, {
          width: () => 390,
          height: () => 844,
          viewportHeight: () => 844,
          frame: () => makeFrame(390, 844),
          dark: () => false,
          reduced: () => true,
          store,
          interactions: h.interactions,
        }),
      { viewport: 1, root: h.root },
    );
    flushAll();

    // Retry button emits retry('initial') and has >= 44 dp hit height.
    const retryButtons = h.findA11yNodes((s) => s.role === A11yRole.Button && s.label === '重试');
    expect(retryButtons.length).toBeGreaterThanOrEqual(1);
    const retryMinH = (
      h.mock.getNodeStyle(retryButtons[0]!)?.minSize?.height as
        | { readonly tag?: string; readonly value?: number }
        | undefined
    )?.value;
    expect(retryMinH).toBeGreaterThanOrEqual(44);
    intents.length = 0;
    h.clickNode(retryButtons[0]!);
    expect(intents).toEqual([{ kind: 'retry', phase: 'initial' }]);

    // Refresh & append failures + issues render inline retry CTAs.
    store.sync(
      makeProjection({
        videos: [makeVideo({ index: 0 })],
        issues: [{ label: '关注动态', detail: '接口限流' }],
      }),
      { phase: 'refresh', message: '刷新超时', retryable: true },
    );
    flushAll();
    const refreshAndIssueRetries = h.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '重试',
    );
    expect(refreshAndIssueRetries.length).toBe(2);
    intents.length = 0;
    h.clickNode(refreshAndIssueRetries[0]!);
    h.clickNode(refreshAndIssueRetries[1]!);
    expect(intents.length).toBe(2);
    expect(intents).toContainEqual({ kind: 'retry', phase: 'refresh' });
    expect(intents).toContainEqual({ kind: 'followingAction', op: 'refresh' });

    store.sync(makeProjection({ videos: [makeVideo({ index: 0 })], hasMore: true }), {
      phase: 'append',
      message: '翻页失败',
      retryable: true,
    });
    flushAll();
    const appendRetries = h.findA11yNodes((s) => s.role === A11yRole.Button && s.label === '重试');
    expect(appendRetries.length).toBe(1);
    intents.length = 0;
    h.clickNode(appendRetries[0]!);
    expect(intents).toEqual([{ kind: 'retry', phase: 'append' }]);

    // Guest state displays login EmptyState and emits goLogin on click.
    store.sync(makeProjection({ authenticated: false, authKnown: true, videos: [] }), null);
    flushAll();
    expect(getPrimaryScrollId()).not.toBeNull();
    const loginButtons = h.findA11yNodes((s) => s.role === A11yRole.Button && s.label === '去登录');
    expect(loginButtons.length).toBe(1);
    intents.length = 0;
    h.clickNode(loginButtons[0]!);
    expect(intents).toEqual([{ kind: 'followingAction', op: 'goLogin' }]);
  });

  test('w4fix_b06: clicking 全部 opens standalone relations and clicking UP avatar opens space', () => {
    const h = setupHarness(1280, 800);
    activeHarness = h;
    const intents: UiIntent[] = [];
    const emit = (intent: UiIntent) => {
      intents.push(intent);
    };
    const overlay = createTsOverlayStore(emit);
    const store = createFollowingStore({ emitIntent: emit, overlay, queueVisible: () => false });
    const addressSig = signal<FollowingPageAddress>({
      route: 'following',
      w: 1280,
      h: 800,
      viewportHeight: 800,
      dpr: 2,
      top: 48,
      bottom: 0,
      mini: 0,
      params: { feedType: 'video' },
      settings: null,
      systemDark: false,
      fullscreen: false,
      reduced: true,
      loading: false,
      failed: false,
      generation: '1',
      snapshot: {
        empty: false,
        hasGrid: true,
        next: true,
        pending: false,
        authenticated: true,
        userId: '42',
        frame: makeFrame(1280, 800),
        followingData: makeProjection(),
      },
    });

    activeApp = mountLimApp(
      (scope) =>
        mountFollowingPage(scope, {
          address: addressSig,
          dark: () => false,
          reduced: () => true,
          interactions: h.interactions,
          stores: { following: store, overlay },
        }).node,
      { viewport: 1, root: h.root },
    );
    flushAll();

    // Clicking "全部" must open standalone followings/followers page (NOT selectCreator).
    const allBtn = h.findA11yNodes((s) => s.role === A11yRole.Button && s.label === '全部');
    expect(allBtn.length).toBe(1);
    intents.length = 0;
    h.clickNode(allBtn[0]!);
    expect(intents).toEqual([
      { kind: 'followingAction', op: 'openRelations' } as unknown as UiIntent,
    ]);

    // Verify 0.4.0 "全部" circle visual: soft bg + 4 solid RRect grid squares, no Icon child.
    const allChildren = h.mock.core.engine.children(allBtn[0]!);
    expect(allChildren.length).toBe(2);
    const allCircleVisual = h.mock.getNodeVisual(allChildren[0]!);
    expect(allCircleVisual?.underlay?.length).toBe(5);
    expect(h.mock.core.engine.children(allChildren[0]!).length).toBe(0);

    // Clicking a live UP avatar must navigate to creator space (openAuthor, NOT selectCreator).
    const liveCreatorBtn = h.findA11yNodes(
      (s) => s.role === A11yRole.Button && (s.label ?? '').includes('直播主播'),
    );
    expect(liveCreatorBtn.length).toBe(1);
    // Verify crisp explicit RRect circular live dot (10x10 r=5 outer, 6x6 r=3 inner).
    const liveChildren = h.mock.core.engine.children(liveCreatorBtn[0]!);
    const ringChildren = h.mock.core.engine.children(liveChildren[0]!);
    const liveDotNode = ringChildren[ringChildren.length - 1]!;
    const liveDotVisual = h.mock.getNodeVisual(liveDotNode);
    expect(liveDotVisual?.shape).toEqual({
      kind: 'RRect',
      rect: { x: 0, y: 0, width: 10, height: 10 },
      radius: 5,
    });
    expect(liveDotVisual?.underlay?.[1]).toMatchObject({
      op: 'shape',
      geometry: {
        kind: 'RRect',
        rect: { x: 2, y: 2, width: 6, height: 6 },
        radius: 3,
      },
    });
    intents.length = 0;
    h.clickNode(liveCreatorBtn[0]!);
    expect(intents).toEqual([{ kind: 'followingAction', op: 'openAuthor', mid: '10001' }]);

    // Verify narrow video dynamic height estimator accounts for vertical 16:9 cover.
    const videoPost = makeDynamic({
      attachments: [
        {
          kind: 'video',
          videoId: 'BV1EST000001',
          aid: 1,
          title: '竖排封面估高测试',
          coverAsset: 'm:cover-est',
          durationMs: 180_000,
          playCount: 1000,
          authorName: '音乐台',
          authorId: '10001',
        },
      ],
    });
    expect(estimateDynamicCardHeight(videoPost, true)).toBeGreaterThan(
      estimateDynamicCardHeight(videoPost, false),
    );
  });

  test('w6_c1_05_c1_06: FOLLOWING_TABS sets 0.4.0 underlineWidth and empty states use clean muted text without circular icon', () => {
    // C1-06: Exact 0.4.0 underline widths matching 6d8dfca:src/social_ui.rs:2361-2369
    expect(FOLLOWING_TABS.map((tab) => [tab.id, tab.label, tab.underlineWidth])).toEqual([
      ['video', '视频', 24],
      ['all', '全部动态', 52],
      ['draw', '图文', 24],
    ]);

    // C1-05: Video & dynamic empty states render clean centered muted text without heavy circular medallion or refresh button
    const h = setupHarness(1280, 800);
    activeHarness = h;
    const overlay = createTsOverlayStore(() => {});
    const store = createFollowingStore({
      emitIntent: () => {},
      overlay,
      queueVisible: () => false,
    });

    store.sync(makeProjection({ feedType: 'video', videos: [], dynamics: [], loading: false }));

    activeApp = mountLimApp(
      (scope) =>
        FollowingView(scope, {
          width: () => 1280,
          height: () => 800,
          viewportHeight: () => 800,
          frame: () => makeFrame(1280, 800),
          dark: () => false,
          reduced: () => true,
          store,
          interactions: h.interactions,
        }),
      { viewport: 1, root: h.root },
    );
    flushAll();

    const videoEmptyText = h.findA11yNodes((s) => s.label === '关注列表暂时没有新的视频投稿');
    expect(videoEmptyText).toHaveLength(1);
    expect(h.findA11yNodes((s) => s.role === A11yRole.Button && s.label === '刷新')).toHaveLength(
      0,
    );

    // Switch to dynamic empty state
    store.sync(makeProjection({ feedType: 'all', videos: [], dynamics: [], loading: false }));
    flushAll();

    const dynEmptyText = h.findA11yNodes((s) => s.label === '关注动态暂时为空');
    expect(dynEmptyText).toHaveLength(1);
    expect(h.findA11yNodes((s) => s.role === A11yRole.Button && s.label === '刷新')).toHaveLength(
      0,
    );
  });

  test('W7-A: FollowingUpStrip renders left/right 20dp/24dp LinearGradient edge fade masks and Following wires native pull-to-refresh on Video & Dynamics feeds', () => {
    const h = setupHarness(1280, 800);
    activeHarness = h;
    const intents: UiIntent[] = [];
    const overlay = createTsOverlayStore((i) => intents.push(i));
    const store = createFollowingStore({
      emitIntent: (i) => intents.push(i),
      overlay,
      queueVisible: () => true,
    });

    const pullConfigs: Array<{ id: number; pull?: PullOverscrollConfig | undefined }> = [];
    const pullEnabledCalls: Array<{ id: number; enabled: boolean }> = [];
    const rampBindings: Array<{ id: number; source: string; end: number }> = [];
    const origScroll = g.__lim_scroll!;
    g.__lim_scroll = {
      ...origScroll,
      create(slot, cfg) {
        const id = origScroll.create(slot, cfg);
        if (cfg?.pull !== undefined) {
          pullConfigs.push({ id, pull: cfg.pull });
        }
        return id;
      },
      setPullEnabled(id, enabled) {
        pullEnabledCalls.push({ id, enabled });
      },
      resetPull() {},
      bindScrollRamp(id, _slot, source, _from, _to, _start, end) {
        rampBindings.push({ id, source, end });
        return rampBindings.length;
      },
      updateScrollRamp() {},
      bindScrollTransform() {
        return 1;
      },
      unbindDerived() {},
    };

    const widthSig = signal(1280);
    store.sync(makeProjection({ feedType: 'video', loading: false }));

    activeApp = mountLimApp(
      (scope) =>
        FollowingView(scope, {
          width: widthSig,
          height: () => 800,
          viewportHeight: () => 800,
          frame: () => makeFrame(widthSig(), 800),
          dark: () => false,
          reduced: () => true,
          store,
          interactions: h.interactions,
        }),
      { viewport: 1, root: h.root },
    );
    flushAll();

    const walk = (n: NodeHandle): NodeHandle[] => {
      const out: NodeHandle[] = [n];
      for (const c of h.mock.core.engine.children(n)) out.push(...walk(c));
      return out;
    };

    // 1. Desktop UP strip has left (1 -> 0) and right (0 -> 1) 24dp LinearGradient edge fade masks
    const findFadeMasks = () =>
      walk(h.root).filter((n) => {
        const op = h.mock.getNodeVisual(n)?.underlay?.[0];
        return (
          op?.op === 'shape' &&
          typeof op.paint === 'object' &&
          op.paint !== null &&
          'gradient' in op.paint &&
          op.paint.gradient?.kind === 'linear'
        );
      });
    const desktopMasks = findFadeMasks();
    expect(desktopMasks).toHaveLength(2);
    for (const maskNode of desktopMasks) {
      expect(
        (h.mock.getNodeStyle(maskNode)?.size?.width as { readonly value?: number } | undefined)
          ?.value,
      ).toBe(24);
    }
    expect(rampBindings.some((r) => r.source === 'x' && r.end === 24)).toBe(true);

    // Narrow (<= 600dp) shrinks UP strip edge fade masks to 20dp
    widthSig(390);
    flushAll();
    for (const maskNode of findFadeMasks()) {
      expect(
        (h.mock.getNodeStyle(maskNode)?.size?.width as { readonly value?: number } | undefined)
          ?.value,
      ).toBe(20);
    }

    // 2. Video feed VirtualGrid registers native pull config, toggles pullEnabled with loading, and triggers refresh
    expect(pullConfigs.length).toBeGreaterThanOrEqual(1);
    const videoScrollId = getPrimaryScrollId()!;
    expect(pullConfigs.some((c) => c.id === videoScrollId)).toBe(true);

    store.sync(makeProjection({ feedType: 'video', loading: true }));
    flushAll();
    expect(pullEnabledCalls).toContainEqual({ id: videoScrollId, enabled: false });

    store.sync(makeProjection({ feedType: 'video', loading: false }));
    flushAll();
    expect(pullEnabledCalls).toContainEqual({ id: videoScrollId, enabled: true });

    intents.length = 0;
    dispatchScrollStateEvents([
      {
        id: videoScrollId,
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
    expect(intents).toEqual([{ kind: 'followingAction', op: 'refresh' }]);

    // 3. Dynamics feed VirtualList also registers native pull and triggers refresh
    store.sync(
      makeProjection({ feedType: 'all', videos: [], dynamics: [makeDynamic()], loading: false }),
    );
    flushAll();
    const dynScrollId = getPrimaryScrollId()!;
    expect(dynScrollId).not.toBe(videoScrollId);
    expect(pullConfigs.some((c) => c.id === dynScrollId)).toBe(true);

    intents.length = 0;
    dispatchScrollStateEvents([
      {
        id: dynScrollId,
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
    expect(intents).toEqual([{ kind: 'followingAction', op: 'refresh' }]);
  });

  test('C2-7: FollowingUpStrip binds right edge fade mask to remainingX ramp (0..16) and stays 0 when non-scrollable or at right end', () => {
    const h = setupHarness(1280, 800);
    activeHarness = h;
    const overlay = createTsOverlayStore(() => {});
    const store = createFollowingStore({
      emitIntent: () => {},
      overlay,
      queueVisible: () => false,
    });

    // Use pure JS fallback scroll (__lim_scroll absent) to verify real remainingX ramp evaluation
    // AND verify native bindScrollRamp registration arguments in a second pass.
    const rampBindings: Array<{
      id: number;
      slot: SlotHandle<'scalar'>;
      source: string;
      from: number;
      to: number;
      start: number;
      end: number;
    }> = [];
    const origScroll = g.__lim_scroll!;
    g.__lim_scroll = {
      ...origScroll,
      bindScrollRamp(id, slot, source, from, to, start, end) {
        rampBindings.push({ id, slot, source, from, to, start, end });
        return rampBindings.length;
      },
      updateScrollRamp() {},
      bindScrollTransform() {
        return 1;
      },
      unbindDerived() {},
    };

    store.sync(makeProjection({ feedType: 'video', loading: false }));

    activeApp = mountLimApp(
      (scope) =>
        FollowingView(scope, {
          width: () => 1280,
          height: () => 800,
          viewportHeight: () => 800,
          frame: () => makeFrame(1280, 800),
          dark: () => false,
          reduced: () => true,
          store,
          interactions: h.interactions,
        }),
      { viewport: 1, root: h.root },
    );
    flushAll();

    // 1. Right fade mask MUST bind native `remainingX` ramp (0 -> 1 over 0..16)
    const rightBinding = rampBindings.find((r) => r.source === 'remainingX');
    expect(rightBinding).toBeDefined();
    expect(rightBinding).toMatchObject({
      source: 'remainingX',
      from: 0,
      to: 1,
      start: 0,
      end: 16,
    });

    const walk = (n: NodeHandle): NodeHandle[] => {
      const out: NodeHandle[] = [n];
      for (const c of h.mock.core.engine.children(n)) out.push(...walk(c));
      return out;
    };
    const rightMaskNode = walk(h.root).find(
      (n) => h.mock.getNodeVisual(n)?.layer?.opacity === rightBinding!.slot,
    );
    expect(rightMaskNode).toBeDefined();

    activeApp.unmount();
    activeApp = null;
    flushAll();
    flushDeferredDisposals();

    // 2. Fallback scroll verification: short non-scrollable list -> 0, scrollable -> 1, at right end -> 0
    g.__lim_scroll = undefined;
    let stripCtrl: import('../../native/scroll').ScrollControllerHandle | null = null;
    const { FollowingUpStrip } = require('./upStrip') as typeof import('./upStrip');
    const { LIGHT_PALETTE } = require('../../theme/tokens') as typeof import('../../theme/tokens');

    activeApp = mountLimApp(
      (scope) =>
        FollowingUpStrip(scope, {
          creators: () => [makeCreator({ mid: '10001' })],
          activeHostMid: () => '',
          portalLoading: () => false,
          width: () => 390,
          narrow: () => true,
          palette: () => LIGHT_PALETTE,
          reduced: () => true,
          interactions: h.interactions,
          onOpenRelations: () => {},
          onOpenAuthor: () => {},
          onScrollController: (ctrl) => {
            stripCtrl = ctrl;
          },
        }),
      { viewport: 1, root: h.root },
    );
    flushAll();
    expect(stripCtrl).not.toBeNull();

    const fadeNodes = walk(h.root).filter((n) => {
      const op = h.mock.getNodeVisual(n)?.underlay?.[0];
      return (
        op?.op === 'shape' &&
        typeof op.paint === 'object' &&
        op.paint !== null &&
        'gradient' in op.paint &&
        op.paint.gradient?.kind === 'linear'
      );
    });
    expect(fadeNodes).toHaveLength(2);
    const rightOpacitySlot = h.mock.getNodeVisual(fadeNodes[1]!)?.layer?.opacity as
      | SlotHandle<'scalar'>
      | undefined;
    expect(rightOpacitySlot).toBeDefined();

    // Short non-scrollable list (content 200 <= viewport 390): remainingX = 0 -> opacity strictly 0
    stripCtrl!.setBounds([390, 84], [200, 84]);
    expect(h.mock.core.engine.getSlot(rightOpacitySlot!)).toBe(0);

    // Long scrollable list (content 600 > viewport 390, maxOffsetX = 210): at x=0 -> remainingX=210 -> opacity 1
    stripCtrl!.setBounds([390, 84], [600, 84]);
    expect(h.mock.core.engine.getSlot(rightOpacitySlot!)).toBe(1);

    // Near right end (x = 202 -> remainingX = 8): opacity = 0.5
    stripCtrl!.scrollTo([202, 0]);
    expect(h.mock.core.engine.getSlot(rightOpacitySlot!)).toBe(0.5);

    // Scrolled all the way to right end (x = 210 -> remainingX = 0): opacity strictly 0
    stripCtrl!.scrollTo([210, 0]);
    expect(h.mock.core.engine.getSlot(rightOpacitySlot!)).toBe(0);
  });
});
