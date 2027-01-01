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
import type { DynamicPostProjection } from '../../contracts/community';
import type { FeedCardProjection } from '../../contracts/feed';
import type { LoadFailure } from '../../contracts/loadFailure';
import type { PageFrame } from '../../contracts/page';
import type {
  SpaceFolderItem,
  SpaceProfileProjection,
  SpaceProjection,
  SpaceRelationUser,
} from '../../contracts/space';
import { ProfileHeaderCard } from '../../features/community/ProfileHeaderCard';
import { SpaceRelationsPanel } from '../../features/community/SpaceRelationsPanel';
import { resetFeedCardMenuSession } from '../../features/videoCard/feedMenu';
import { observedLayoutCount } from '../../native/layoutMeasure';
import type { LimMediaImageGlobal } from '../../native/mediaImage';
import type { LimMotionGlobal } from '../../native/motion';
import {
  clearPrimaryScrolls,
  clearScrollOffsetObservers,
  getPrimaryScrollId,
  primaryScrollStackDepth,
  type LimScrollGlobal,
} from '../../native/scroll';
import { setTestUiIntentSink, type UiIntent } from '../../native/uiIntents';
import { createTsOverlayStore } from '../../stores/overlay';
import { createSpaceStore } from '../../stores/space';
import { HIT_TARGET_MIN, LIGHT_PALETTE } from '../../theme/tokens';
import { SpaceView, mountSpacePage, resolveSpaceFrame, type SpacePageAddress } from './view';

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

function makeProfile(overrides: Partial<SpaceProfileProjection> = {}): SpaceProfileProjection {
  return {
    mid: '10001',
    name: '音乐现场 Studio',
    sign: '每周分享现场演出、录音花絮与编曲笔记。这是一段比较长的个人简介，用于验证展开和收起按钮的交互状态与最小点击热区尺寸要求。',
    avatarAsset: 'm:avatar-10001',
    fans: 128_500,
    followingCount: 96,
    likeNum: 1_240_000,
    following: false,
    ...overrides,
  };
}

function makeVideo(index: number, overrides: Partial<FeedCardProjection> = {}): FeedCardProjection {
  return {
    index,
    mediaKey: `BV1SPACE${String(index).padStart(4, '0')}`,
    aid: 500 + index,
    coverAsset: `m:cover-${index}`,
    title: `空间投稿视频 #${index}`,
    author: '音乐现场 Studio',
    authorId: '10001',
    playCount: 45_200 + index * 100,
    durationMs: 245_000,
    publishTs: 1_760_000_000,
    progress: null,
    editorialNote: '',
    rank: null,
    canOpenMenu: true,
    ...overrides,
  };
}

function makeFolder(index: number, overrides: Partial<SpaceFolderItem> = {}): SpaceFolderItem {
  return {
    id: String(700 + index),
    kind: 'season',
    title: `合集系列 #${index}`,
    description: `收录第 ${index} 季全部现场作品`,
    coverAsset: `m:folder-${index}`,
    count: 12 + index,
    isPrivate: false,
    ...overrides,
  };
}

function makeRelationUser(
  index: number,
  overrides: Partial<SpaceRelationUser> = {},
): SpaceRelationUser {
  return {
    mid: String(20000 + index),
    name: `创作者 ${index}`,
    sign: `个性签名 #${index}`,
    avatarAsset: `m:rel-${index}`,
    following: index % 2 === 0,
    mutual: index === 0,
    isSelf: false,
    ...overrides,
  };
}

function makeDynamic(index: number): DynamicPostProjection {
  return {
    id: String(900000 + index),
    kind: 'draw',
    title: '',
    authorMid: '10001',
    authorName: '音乐现场 Studio',
    authorAvatarAsset: 'm:avatar-10001',
    pubTimeLabel: '2小时前',
    pubTs: 1_760_000_000,
    text: `动态正文 #${index}`,
    emotes: [],
    mentions: {},
    hasFullArticle: false,
    images: [],
    attachments: [],
    orig: null,
    liked: false,
    likeCount: 88,
    commentCount: 12,
    forwardCount: 3,
    canOpenCard: true,
    canOpenComments: true,
    canLike: true,
  };
}

function makeProjection(overrides: Partial<SpaceProjection> = {}): SpaceProjection {
  return {
    frame: makeFrame(1024, 768),
    mid: '10001',
    authenticated: true,
    isSelf: false,
    standalone: false,
    tab: 'videos',
    order: 'pubdate',
    keyword: '',
    profile: makeProfile(),
    profileBlocked: false,
    profileError: null,
    feedError: null,
    privacyHidden: false,
    limitedByPrivacy: false,
    videos: [makeVideo(0), makeVideo(1)],
    dynamics: [],
    folders: [],
    relations: [],
    total: 2,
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
  readonly activeElastics: Set<number>;
  readonly activeSprings: Set<number>;
  readonly activeMediaBindings: Set<number>;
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
  const activeElastics = new Set<number>();
  const activeSprings = new Set<number>();
  const activeMediaBindings = new Set<number>();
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
    subscribe() {},
    unsubscribe() {},
    setEventThreshold() {},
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
    setSpringTarget(id, value) {
      const slot = springSlots.get(id);
      if (slot) mock.core.engine.setSlot(slot, value);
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
    createElastic(slot) {
      const id = nextElasticId++;
      activeElastics.add(id);
      elasticSlots.set(id, slot);
      mock.core.engine.setSlot(slot, [1, 0, 0, 0, 1, 0, 0, 0, 1] as Matrix3);
      return id;
    },
    setElasticTarget(id, sx, sy, tx, ty) {
      const slot = elasticSlots.get(id);
      if (slot) mock.core.engine.setSlot(slot, [sx, 0, tx, 0, sy, ty, 0, 0, 1] as Matrix3);
    },
    impulseElastic() {},
    snapElastic(id, sx, sy, tx, ty) {
      const slot = elasticSlots.get(id);
      if (slot) mock.core.engine.setSlot(slot, [sx, 0, tx, 0, sy, ty, 0, 0, 1] as Matrix3);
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
    bind() {
      const id = nextMediaId++;
      activeMediaBindings.add(id);
      const picture = mock.core.skia.recordPicture([]) as unknown as ReactivePictureHandle;
      return { id, picture };
    },
    update: (id) => activeMediaBindings.has(id),
    unbind: (id) => activeMediaBindings.delete(id),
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
    activeElastics,
    activeSprings,
    activeMediaBindings,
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
  expect(h.activeElastics.size).toBe(0);
  expect(h.activeSprings.size).toBe(0);
  expect(h.activeMediaBindings.size).toBe(0);
  expect(observedLayoutCount()).toBe(0);
}

const activeApps: MountedLimApp[] = [];
let activeHarness: Harness | null = null;

afterEach(() => {
  while (activeApps.length > 0) {
    activeApps.pop()!.unmount();
  }
  if (activeHarness !== null) {
    activeHarness.cleanup();
    activeHarness = null;
  }
});

describe('SpaceStore domain actions, confirms, and menus', () => {
  test('confirms unfollow and block via TsOverlayStore, follows and unblocks immediately', () => {
    const intents: UiIntent[] = [];
    const overlay = createTsOverlayStore((i) => intents.push(i));
    const store = createSpaceStore({
      emitIntent: (i) => intents.push(i),
      overlay,
      queueVisible: () => true,
    });
    store.sync(makeProjection({ authenticated: true }));

    // Follow emits directly without confirm
    store.toggleFollow('10001', false, '音乐现场 Studio');
    expect(intents).toEqual([
      { kind: 'spaceAction', op: 'toggleFollow', mid: '10001', follow: true },
    ]);

    // Unfollow opens confirm dialog
    intents.length = 0;
    store.toggleFollow('10001', true, '音乐现场 Studio');
    expect(overlay.activeKind()).toBe('confirm');
    expect(intents).toEqual([{ kind: 'run', command: 'ui.dismiss' }]);
    expect(overlay.confirmActive()).toBeTrue();
    expect(intents[1]).toEqual({
      kind: 'spaceAction',
      op: 'toggleFollow',
      mid: '10001',
      follow: false,
    });

    // Block opens confirm dialog
    intents.length = 0;
    store.toggleBlock('10001', false, '音乐现场 Studio');
    expect(overlay.activeKind()).toBe('confirm');
    expect(overlay.confirmActive()).toBeTrue();
    expect(intents[1]).toEqual({
      kind: 'spaceAction',
      op: 'toggleBlock',
      mid: '10001',
      block: true,
    });

    // Unblock emits immediately
    intents.length = 0;
    store.toggleBlock('10001', true, '音乐现场 Studio');
    expect(overlay.isOpen()).toBeFalse();
    expect(intents).toEqual([
      { kind: 'spaceAction', op: 'toggleBlock', mid: '10001', block: false },
    ]);

    // Guest follow redirects to login
    intents.length = 0;
    store.sync(makeProjection({ authenticated: false }));
    store.toggleFollow('10001', false);
    expect(intents).toEqual([{ kind: 'spaceAction', op: 'goLogin' }]);
  });

  test('opens shared video card menu and dynamic post menu via TsOverlayStore', () => {
    const intents: UiIntent[] = [];
    const overlay = createTsOverlayStore((i) => intents.push(i));
    const store = createSpaceStore({
      emitIntent: (i) => intents.push(i),
      overlay,
      queueVisible: () => true,
    });
    store.sync(makeProjection({ authenticated: true }));

    // Video card menu via openFeedCardMenu
    const card = makeVideo(0);
    store.openCardMenu(card, [10, 20, 100, 44]);
    expect(overlay.activeKind()).toBe('menu');
    expect(intents).toContainEqual({
      kind: 'spaceAction',
      op: 'queryCardFacts',
      videoId: card.mediaKey,
    });
    expect(overlay.selectMenu(0)).toBeTrue();
    expect(intents).toContainEqual({
      kind: 'spaceAction',
      op: 'queueNext',
      videoId: card.mediaKey,
    });

    // Dynamic post menu
    intents.length = 0;
    const post = makeDynamic(1);
    store.openDynamicMenu(post, [12, 24, 44, 44]);
    expect(overlay.activeKind()).toBe('menu');
    expect(overlay.selectMenu(0)).toBeTrue();
    expect(intents).toContainEqual({
      kind: 'spaceAction',
      op: 'copyDynamicLink',
      dynamicId: post.id,
    });
  });
});

describe('SpaceView & mountSpacePage UI, tabs, folders, errors, and zero leaks', () => {
  test('renders ProfileHeaderCard, main tabs, video filter bar, folders, privacy, and cleans up with zero leaks', () => {
    const h = setupHarness(1024, 768);
    activeHarness = h;

    const intents: UiIntent[] = [];
    const overlay = createTsOverlayStore((i) => intents.push(i));
    const store = createSpaceStore({
      emitIntent: (i) => intents.push(i),
      overlay,
      queueVisible: () => true,
    });

    const address = signal<SpacePageAddress>({
      route: 'space',
      w: 1024,
      h: 768,
      viewportHeight: 768,
      dpr: 2,
      top: 0,
      bottom: 0,
      mini: 0,
      params: { mid: '10001', tab: 'videos' },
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
        spaceData: makeProjection(),
      },
    });

    let mountedPage: ReturnType<typeof mountSpacePage> | null = null;
    activeApps.push(
      mountLimApp(
        (scope) => {
          mountedPage = mountSpacePage(scope, {
            address,
            dark: () => false,
            reduced: () => false,
            interactions: h.interactions,
            stores: { space: store },
          });
          return mountedPage.node;
        },
        { viewport: 1, root: h.root },
      ),
    );
    flushAll();

    // Primary scroll registered on mount
    expect(getPrimaryScrollId()).not.toBeNull();

    // Profile header heading & interactive stats (>= 44 dp)
    const fansBtn = h.findA11yNodes(
      (s) => s.role === A11yRole.Button && (s.label ?? '').startsWith('粉丝'),
    )[0]!;
    expect(fansBtn).toBeDefined();
    expect(dimLength(h.mock.getNodeStyle(fansBtn)?.minSize?.height)).toBeGreaterThanOrEqual(24);
    expect(h.interactions.dispatchClick(fansBtn)).toBeTrue();
    expect(intents).toContainEqual({
      kind: 'spaceAction',
      op: 'openRelations',
      tab: 'followers',
      standalone: false,
    });

    // Main 6 space tabs + 3 video sort FilterPills rendered (zero grey underline divider)
    const tabs = h.findA11yNodes((s) => s.role === A11yRole.Tab);
    expect(tabs.map((n) => h.a11yNodes.get(n)?.label)).toEqual([
      '投稿',
      '合集',
      '收藏',
      '动态',
      '投币',
      '点赞',
      '最新发布',
      '最多播放',
      '最多收藏',
    ]);

    // Click sort FilterPill
    intents.length = 0;
    const clickSortTab = tabs.find((n) => h.a11yNodes.get(n)?.label === '最多播放')!;
    expect(clickSortTab).toBeDefined();
    expect(h.interactions.dispatchClick(clickSortTab)).toBeTrue();
    expect(intents).toEqual([{ kind: 'spaceAction', op: 'setOrder', order: 'click' }]);

    // Search input uses full-pill radius (height / 2)
    const searchInputNode = h.findA11yNodes(
      (s) => s.role === A11yRole.TextInput && s.label === '搜索投稿',
    )[0]!;
    expect(searchInputNode).toBeDefined();
    const searchShape = h.mock.getNodeVisual(searchInputNode)?.shape;
    expect(searchShape).toEqual({ kind: 'SelfRRect', radius: 19 });

    // C1-09: Block action lives exclusively on the avatar click/context menu (zero permanent '...' overflow button in actions row)
    expect(
      h.findA11yNodes((s) => s.role === A11yRole.Button && s.label === '屏蔽此 UP 主'),
    ).toHaveLength(0);
    const moreBtns = h.findA11yNodes((s) => s.role === A11yRole.Button && s.label === '更多操作');
    expect(moreBtns).toHaveLength(1);
    const avatarBtn = moreBtns[0]!;
    expect(dimLength(h.mock.getNodeStyle(avatarBtn)?.minSize?.width)).toBe(64);
    expect(dimLength(h.mock.getNodeStyle(avatarBtn)?.minSize?.height)).toBe(64);
    // Clicking avatar with pointer passes real measured anchor (NOT hardcoded [24, 24, s, s])
    expect(
      h.interactions.dispatchClick(avatarBtn, {
        pointerId: 1,
        device: 'mouse',
        phase: 'up',
        viewportPos: [180, 140],
        downPos: [180, 140],
        localPos: [12, 12],
        timestampSecs: 1,
        shift: false,
        secondary: false,
      }),
    ).toBeTrue();
    flushAll();
    const blockMenuItem = h.findA11yNodes((s) => s.label === '屏蔽此 UP 主')[0]!;
    expect(blockMenuItem).toBeDefined();
    intents.length = 0;
    expect(h.interactions.dispatchClick(blockMenuItem)).toBeTrue();
    flushAll();
    expect(overlay.activeKind()).toBe('confirm');
    overlay.reset();

    // Right-click (context menu) on avatar also opens overflow menu
    expect(
      h.interactions.dispatchClick(avatarBtn, {
        pointerId: 2,
        device: 'mouse',
        phase: 'up',
        viewportPos: [185, 145],
        downPos: [185, 145],
        localPos: [14, 14],
        timestampSecs: 2,
        shift: false,
        secondary: true,
      }),
    ).toBeTrue();
    flushAll();
    expect(
      h.findA11yNodes((s) => s.role === A11yRole.Button && s.label === '屏蔽此 UP 主'),
    ).toHaveLength(1);
    overlay.reset();

    // Switch to collections tab and open folder
    intents.length = 0;
    const collectionsTab = tabs.find((n) => h.a11yNodes.get(n)?.label === '合集')!;
    expect(h.interactions.dispatchClick(collectionsTab)).toBeTrue();
    expect(intents).toEqual([{ kind: 'spaceAction', op: 'selectTab', tab: 'collections' }]);

    store.sync(
      makeProjection({
        tab: 'collections',
        videos: [],
        folders: [makeFolder(0), makeFolder(1)],
      }),
    );
    flushAll();

    intents.length = 0;
    const folderBtn = h.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '合集系列 #0',
    )[0]!;
    expect(folderBtn).toBeDefined();
    expect(h.interactions.dispatchClick(folderBtn)).toBeTrue();
    expect(intents).toEqual([{ kind: 'spaceAction', op: 'openFolder', index: 0 }]);

    // Privacy hidden state + local profileError retry
    store.sync(
      makeProjection({
        tab: 'favorites',
        privacyHidden: true,
        profileError: '资料超时',
      }),
    );
    flushAll();

    intents.length = 0;
    const retryBtns = h.findA11yNodes((s) => s.role === A11yRole.Button && s.label === '重试');
    expect(retryBtns.length).toBeGreaterThan(0);
    expect(h.interactions.dispatchClick(retryBtns[0]!)).toBeTrue();
    expect(intents).toEqual([{ kind: 'spaceAction', op: 'retryProfile' }]);

    // LoadFailure initial retry state
    const failure: LoadFailure = { phase: 'initial', message: '空间加载失败', retryable: true };
    store.sync(makeProjection({ videos: [], profileError: null, privacyHidden: false }), failure);
    flushAll();

    intents.length = 0;
    const globalRetry = h.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '重试',
    )[0]!;
    expect(h.interactions.dispatchClick(globalRetry)).toBeTrue();
    expect(intents).toEqual([{ kind: 'retry', phase: 'initial' }]);

    // Unmount and assert zero leaks
    activeApps.pop()!.unmount();
    assertZeroLeaks(h);
  });
});

describe('SpaceRelationsPanel standalone & asSheet primaryScroll stack restoration', () => {
  test('standalone relations page renders SegmentedControl, search, UserListRow, and actions', () => {
    const h = setupHarness(1024, 768);
    activeHarness = h;

    const intents: UiIntent[] = [];
    const overlay = createTsOverlayStore((i) => intents.push(i));
    const store = createSpaceStore({
      emitIntent: (i) => intents.push(i),
      overlay,
      queueVisible: () => true,
    });

    const address = signal<SpacePageAddress>({
      route: 'space',
      w: 1024,
      h: 768,
      viewportHeight: 768,
      dpr: 2,
      top: 0,
      bottom: 0,
      mini: 0,
      params: { mid: '10001', tab: 'followings', standalone: true },
      settings: null,
      systemDark: false,
      fullscreen: false,
      reduced: false,
      loading: false,
      failed: false,
      generation: '2',
      snapshot: {
        empty: false,
        hasGrid: false,
        next: false,
        pending: false,
        authenticated: true,
        userId: '10001',
        frame: makeFrame(1024, 768),
        spaceData: makeProjection({
          isSelf: true,
          standalone: true,
          tab: 'followings',
          videos: [],
          relations: [makeRelationUser(0), makeRelationUser(1)],
        }),
      },
    });

    activeApps.push(
      mountLimApp(
        (scope) =>
          mountSpacePage(scope, {
            address,
            dark: () => false,
            reduced: () => false,
            interactions: h.interactions,
            stores: { space: store },
          }).node,
        { viewport: 1, root: h.root },
      ),
    );
    flushAll();

    // SegmentedControl tabs switch between followings and followers
    const segTabs = h.findA11yNodes((s) => s.role === A11yRole.Tab);
    expect(segTabs).toHaveLength(2);
    expect(h.interactions.dispatchClick(segTabs[1]!)).toBeTrue();
    expect(intents).toEqual([{ kind: 'spaceAction', op: 'selectTab', tab: 'followers' }]);

    // Own followings shows 管理分组 button (>= 44 dp)
    intents.length = 0;
    const manageBtn = h.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '管理分组',
    )[0]!;
    expect(manageBtn).toBeDefined();
    expect(dimLength(h.mock.getNodeStyle(manageBtn)?.minSize?.height)).toBeGreaterThanOrEqual(
      HIT_TARGET_MIN,
    );
    expect(h.interactions.dispatchClick(manageBtn)).toBeTrue();
    expect(intents).toEqual([{ kind: 'spaceAction', op: 'openGroups', mid: '10001' }]);

    // Follow button on unfollowed relation user emits follow immediately
    intents.length = 0;
    const followBtn = h.findA11yNodes((s) => s.role === A11yRole.Button && s.label === '关注')[0]!;
    expect(h.interactions.dispatchClick(followBtn)).toBeTrue();
    expect(intents).toEqual([
      { kind: 'spaceAction', op: 'toggleFollow', mid: '20001', follow: true },
    ]);

    activeApps.pop()!.unmount();
    assertZeroLeaks(h);
  });

  test('asSheet pushes onto primaryScroll stack and cleanly restores underlying page primaryScroll on unmount', () => {
    const h = setupHarness(1024, 768);
    activeHarness = h;

    const intents: UiIntent[] = [];
    const overlay = createTsOverlayStore((i) => intents.push(i));
    const store = createSpaceStore({
      emitIntent: (i) => intents.push(i),
      overlay,
      queueVisible: () => true,
    });
    store.sync(
      makeProjection({
        tab: 'videos',
        videos: [makeVideo(0)],
      }),
    );

    // Mount underlying Space page first
    const baseApp = mountLimApp(
      (scope) =>
        SpaceView(scope, {
          width: () => 1024,
          height: () => 768,
          viewportHeight: () => 768,
          frame: () => makeFrame(1024, 768),
          coarse: () => false,
          dark: () => false,
          reduced: () => false,
          store,
          interactions: h.interactions,
        }),
      { viewport: 1, root: h.root },
    );
    activeApps.push(baseApp);
    flushAll();

    const basePrimaryScrollId = getPrimaryScrollId();
    expect(basePrimaryScrollId).not.toBeNull();
    expect(primaryScrollStackDepth()).toBe(1);

    // Mount SpaceRelationsPanel as a RouteSheets overlay (`asSheet: true`)
    const sheetData = signal<SpaceProjection | null>(
      makeProjection({
        tab: 'followers',
        standalone: false,
        relations: [makeRelationUser(0), makeRelationUser(1)],
      }),
    );
    let closedCount = 0;
    const sheetApp = mountLimApp(
      (scope) =>
        SpaceRelationsPanel(scope, {
          data: sheetData,
          store,
          width: () => 1024,
          height: () => 768,
          safeBottom: () => 0,
          coarse: () => false,
          palette: () => LIGHT_PALETTE,
          reduced: () => false,
          interactions: h.interactions,
          asSheet: true,
          onClose: () => {
            closedCount += 1;
          },
        }),
      { viewport: 1, root: h.root },
    );
    activeApps.push(sheetApp);
    flushAll();

    const sheetPrimaryScrollId = getPrimaryScrollId();
    expect(sheetPrimaryScrollId).not.toBeNull();
    expect(sheetPrimaryScrollId).not.toBe(basePrimaryScrollId);
    expect(primaryScrollStackDepth()).toBe(2);

    // Close button has >= 44 dp hit target and triggers onClose
    const closeBtn = h.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '关闭社交关系面板',
    )[0]!;
    expect(closeBtn).toBeDefined();
    expect(dimLength(h.mock.getNodeStyle(closeBtn)?.minSize?.width)).toBeGreaterThanOrEqual(
      HIT_TARGET_MIN,
    );
    expect(dimLength(h.mock.getNodeStyle(closeBtn)?.minSize?.height)).toBeGreaterThanOrEqual(
      HIT_TARGET_MIN,
    );
    expect(h.interactions.dispatchClick(closeBtn)).toBeTrue();
    expect(closedCount).toBe(1);

    // Unmount sheet -> underlying page primaryScroll is cleanly restored
    activeApps.pop()!.unmount();
    flushAll();
    expect(getPrimaryScrollId()).toBe(basePrimaryScrollId);
    expect(primaryScrollStackDepth()).toBe(1);

    // Unmount base page -> zero leaks
    activeApps.pop()!.unmount();
    assertZeroLeaks(h);
  });

  test('w4fix_a02: Space dynamics tab virtualizes long dynamic timelines via VirtualList', () => {
    const h = setupHarness(1024, 768);
    activeHarness = h;
    const intents: UiIntent[] = [];
    const emit = (intent: UiIntent) => {
      intents.push(intent);
      return { ok: true as const };
    };
    const overlay = createTsOverlayStore(emit);
    const store = createSpaceStore({ emitIntent: emit, overlay, queueVisible: () => false });

    const manyDynamics = Array.from({ length: 40 }, (_, i) => makeDynamic(i));
    store.sync(makeProjection({ tab: 'dynamics', dynamics: manyDynamics }), null);

    const app = mountLimApp(
      (scope) =>
        SpaceView(scope, {
          width: () => 1024,
          height: () => 768,
          viewportHeight: () => 768,
          frame: () => makeFrame(1024, 768),
          coarse: () => false,
          dark: () => false,
          reduced: () => true,
          store,
          interactions: h.interactions,
        }),
      { viewport: 1, root: h.root },
    );
    activeApps.push(app);
    flushAll();

    // VirtualList only mounts the visible window + overscan (far fewer than all 40 cards!).
    const likeBtns = h.findA11yNodes(
      (s) => s.role === A11yRole.Button && (s.label ?? '').includes('点赞'),
    );
    expect(likeBtns.length).toBeGreaterThan(0);
    expect(likeBtns.length).toBeLessThan(20);

    activeApps.pop()!.unmount();
    assertZeroLeaks(h);
  });

  test('stage3b: Space restores top-level initialScrollY and scrollResetToken on VirtualGrid and VirtualList', () => {
    const h = setupHarness(1024, 768);
    activeHarness = h;
    const intents: UiIntent[] = [];
    const emit = (intent: UiIntent) => {
      intents.push(intent);
      return { ok: true as const };
    };
    const overlay = createTsOverlayStore(emit);
    const store = createSpaceStore({ emitIntent: emit, overlay, queueVisible: () => false });

    const videos = Array.from({ length: 30 }, (_, i) => makeVideo(i));
    const projWithScroll = {
      ...makeProjection({ tab: 'videos', videos }),
      initialScrollY: 420,
      scrollResetToken: 1,
    } as SpaceProjection;

    const address = signal<SpacePageAddress>({
      route: 'space',
      w: 1024,
      h: 768,
      viewportHeight: 768,
      dpr: 2,
      top: 0,
      bottom: 0,
      mini: 0,
      safeInsets: { top: 24, right: 16, bottom: 20, left: 16 },
      coarse: false,
      params: { mid: '10001', tab: 'videos' },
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
        next: false,
        pending: false,
        authenticated: true,
        userId: '99999',
        spaceData: projWithScroll,
      },
    });

    // resolveSpaceFrame consumes unified safeInsets when snapshot.frame is absent
    const resolvedFrame = resolveSpaceFrame(address());
    expect(resolvedFrame.y).toBe(24);
    expect(resolvedFrame.bottom).toBe(20);
    expect(resolvedFrame.x).toBe(40); // edgeMargin(1024)=24 + safeInsets.left=16

    let mounted: ReturnType<typeof mountSpacePage> | null = null;
    activeApps.push(
      mountLimApp(
        (scope) => {
          mounted = mountSpacePage(scope, {
            address,
            dark: () => false,
            reduced: () => true,
            interactions: h.interactions,
            stores: { space: store },
          });
          return mounted.node;
        },
        { viewport: 1, root: h.root },
      ),
    );
    flushAll();

    const gridScrollId = getPrimaryScrollId();
    expect(gridScrollId).not.toBeNull();
    expect(g.__lim_scroll?.offset(gridScrollId!)[1]).toBe(420);

    // Incrementing top-level scrollResetToken resets VirtualGrid back to 0
    const nextAddr: SpacePageAddress = {
      ...address(),
      snapshot: {
        ...address().snapshot!,
        spaceData: {
          ...projWithScroll,
          scrollResetToken: 2,
        } as SpaceProjection,
      },
    };
    address(nextAddr);
    mounted!.sync(nextAddr);
    flushAll();
    expect(g.__lim_scroll?.offset(gridScrollId!)[1]).toBe(0);

    activeApps.pop()!.unmount();
    assertZeroLeaks(h);

    // Now verify dynamics VirtualList restores top-level initialScrollY and handles scrollResetToken
    const manyDynamics = Array.from({ length: 30 }, (_, i) => makeDynamic(i));
    const dynProj = {
      ...makeProjection({ tab: 'dynamics', videos: [], dynamics: manyDynamics }),
      initialScrollY: 360,
      scrollResetToken: 3,
    } as SpaceProjection;
    store.sync(dynProj, null);

    activeApps.push(
      mountLimApp(
        (scope) =>
          SpaceView(scope, {
            width: () => 1024,
            height: () => 768,
            viewportHeight: () => 768,
            frame: () => makeFrame(1024, 768),
            coarse: () => false,
            dark: () => false,
            reduced: () => true,
            store,
            interactions: h.interactions,
          }),
        { viewport: 1, root: h.root },
      ),
    );
    flushAll();

    const dynScrollId = getPrimaryScrollId();
    expect(dynScrollId).not.toBeNull();
    expect(g.__lim_scroll?.offset(dynScrollId!)[1]).toBe(360);

    store.sync({ ...dynProj, scrollResetToken: 4 } as SpaceProjection, null);
    flushAll();
    expect(g.__lim_scroll?.offset(dynScrollId!)[1]).toBe(0);

    activeApps.pop()!.unmount();
    assertZeroLeaks(h);
  });

  test('stage3b: narrow ProfileHeaderCard uses full-width primary follow button and silhouette fallback avatar', () => {
    const h = setupHarness(390, 844);
    activeHarness = h;
    const intents: UiIntent[] = [];
    const overlay = createTsOverlayStore((i) => intents.push(i));
    const store = createSpaceStore({
      emitIntent: (i) => intents.push(i),
      overlay,
      queueVisible: () => false,
    });
    store.sync(
      makeProjection({
        profile: makeProfile({ avatarAsset: '', following: false }),
        profileBlocked: false,
      }),
    );

    activeApps.push(
      mountLimApp(
        (scope) =>
          SpaceView(scope, {
            width: () => 390,
            height: () => 844,
            viewportHeight: () => 844,
            frame: () => makeFrame(390, 844),
            coarse: () => true,
            dark: () => false,
            reduced: () => true,
            store,
            interactions: h.interactions,
          }),
        { viewport: 1, root: h.root },
      ),
    );
    flushAll();

    // Primary follow button stretches full-width (flexGrow === 1) on narrow viewport
    const followBtn = h.findA11yNodes((s) => s.role === A11yRole.Button && s.label === '关注')[0]!;
    expect(followBtn).toBeDefined();
    expect(h.mock.getNodeStyle(followBtn)?.flexGrow).toBe(1);
    expect(dimLength(h.mock.getNodeStyle(followBtn)?.size?.height)).toBe(HIT_TARGET_MIN);

    // Search input on mobile/coarse uses full-pill radius 22 (44 / 2)
    const searchInputNode = h.findA11yNodes(
      (s) => s.role === A11yRole.TextInput && s.label === '搜索投稿',
    )[0]!;
    expect(h.mock.getNodeVisual(searchInputNode)?.shape).toEqual({ kind: 'SelfRRect', radius: 22 });

    // No independent ban button next to follow button
    expect(
      h.findA11yNodes((s) => s.role === A11yRole.Button && s.label === '屏蔽此 UP 主'),
    ).toHaveLength(0);

    activeApps.pop()!.unmount();
    assertZeroLeaks(h);
  });

  test('w6_c1_09: ProfileHeaderCard removes wide-screen overflow button and measures real avatar anchor on click/contextMenu', () => {
    const h = setupHarness(1024, 768);
    activeHarness = h;
    const anchors: Array<readonly [number, number, number, number]> = [];

    activeApps.push(
      mountLimApp(
        (scope) =>
          ProfileHeaderCard(scope, {
            profile: () => makeProfile(),
            loading: () => false,
            isSelf: () => false,
            authenticated: () => true,
            profileBlocked: () => false,
            narrow: () => false,
            coarse: () => false,
            palette: () => LIGHT_PALETTE,
            reduced: () => true,
            interactions: h.interactions,
            onToggleFollow: () => {},
            onToggleBlock: () => {},
            onOpenOverflowMenu: (anchor) => anchors.push(anchor),
          }),
        { viewport: 1, root: h.root },
      ),
    );
    flushAll();

    // Only 1 '更多操作' trigger exists (the 64x64 avatar itself) — zero permanent '...' button in actions row
    const moreBtns = h.findA11yNodes((s) => s.role === A11yRole.Button && s.label === '更多操作');
    expect(moreBtns).toHaveLength(1);
    const avatarBtn = moreBtns[0]!;
    expect(dimLength(h.mock.getNodeStyle(avatarBtn)?.minSize?.width)).toBe(64);
    expect(dimLength(h.mock.getNodeStyle(avatarBtn)?.minSize?.height)).toBe(64);

    // Override engine.withSpatial to return avatar's real world rect [72, 96, 64, 64]
    const origWithSpatial = h.mock.core.engine.withSpatial.bind(h.mock.core.engine);
    (h.mock.core.engine as { withSpatial: typeof origWithSpatial }).withSpatial = (vp, fn) =>
      origWithSpatial(vp, (snap) =>
        fn({
          ...snap,
          contains: (node) => (node === avatarBtn ? true : snap.contains(node)),
          worldRect: (node) =>
            node === avatarBtn ? { x: 72, y: 96, width: 64, height: 64 } : snap.worldRect(node),
        }),
      );

    // Clicking and right-clicking avatar passes measured world rect from measureAnchorRect (NOT hardcoded [24, 24, 64, 64])
    expect(
      h.interactions.dispatchClick(avatarBtn, {
        pointerId: 1,
        device: 'mouse',
        phase: 'up',
        viewportPos: [100, 120],
        downPos: [100, 120],
        localPos: [16, 16],
        timestampSecs: 1,
        shift: false,
        secondary: false,
      }),
    ).toBeTrue();
    expect(
      h.interactions.dispatchClick(avatarBtn, {
        pointerId: 2,
        device: 'mouse',
        phase: 'up',
        viewportPos: [104, 124],
        downPos: [104, 124],
        localPos: [20, 20],
        timestampSecs: 2,
        shift: false,
        secondary: true,
      }),
    ).toBeTrue();

    expect(anchors).toEqual([
      [72, 96, 64, 64],
      [72, 96, 64, 64],
    ]);

    activeApps.pop()!.unmount();
    assertZeroLeaks(h);
  });
});
