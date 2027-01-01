import { afterEach, describe, expect, test } from 'bun:test';
import { flushAll, mountLimApp, signal, type MountedLimApp } from '@lim/signals-runtime';
import type {
  AnyPictureHandle,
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
  TextAffinity,
  resetA11yRegistry,
  type LimA11yGlobal,
  type LimA11yNodeSpec,
  type LimHostIoGlobal,
  type LimTextGlobal,
  type PointerDetail,
} from '@lim/signals-widgets';
import { createStrictMockLimCore } from '../../../lim/bindings/js/signals-runtime/tests/mockLimCore';
import type { DynamicPostProjection } from '../../contracts/community';
import type { DiscussionProjection } from '../../contracts/discussion';
import type { ArticleBlockProjection, DynamicDetailProjection } from '../../contracts/dynamic';
import type { LoadFailure } from '../../contracts/loadFailure';
import { ArticleBlocks } from '../../features/community/ArticleBlocks';
import {
  DynamicPostCard,
  type DynamicPostCardCallbacks,
} from '../../features/community/DynamicPostCard';
import { observedLayoutCount } from '../../native/layoutMeasure';
import {
  clearCoverDecorRegistry,
  lookupCoverDecorEntry,
  type LimMediaImageGlobal,
  type MediaImageBindOptions,
} from '../../native/mediaImage';
import type { LimMotionGlobal } from '../../native/motion';
import {
  clearPrimaryScrolls,
  clearScrollOffsetObservers,
  getPrimaryScrollId,
  type LimScrollGlobal,
} from '../../native/scroll';
import { setTestUiIntentSink, type UiIntent } from '../../native/uiIntents';
import { createDiscussionStore } from '../../stores/discussion';
import { createDynamicDetailStore } from '../../stores/dynamic';
import { createTsOverlayStore } from '../../stores/overlay';
import { HIT_TARGET_MIN, LIGHT_PALETTE } from '../../theme/tokens';
import { mountArticlePage } from '../Article/view';
import { mountDynamicPage, type DynamicPageAddress } from './view';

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

function makePointer(localX = 4, localY = 4): PointerDetail {
  return {
    pointerId: 1,
    device: 'mouse',
    phase: 'up',
    viewportPos: [120, 80],
    downPos: [120, 80],
    localPos: [localX, localY],
    timestampSecs: 1,
    shift: false,
    secondary: false,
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
  readonly activeSlots: Set<SlotHandle>;
  readonly activeScrolls: Set<number>;
  readonly activeMediaBindings: Map<number, MediaBindingRecord>;
  readonly paragraphNodes: Map<
    number,
    { readonly node: NodeHandle; readonly text: string; readonly fontSize?: number | undefined }
  >;
  findA11yNodes(predicate: (spec: LimA11yNodeSpec) => boolean): NodeHandle[];
  clickA11yLabel(label: string): NodeHandle;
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
  const activeScrolls = new Set<number>();
  const activeMediaBindings = new Map<number, MediaBindingRecord>();
  const scrollOffsets = new Map<number, readonly [number, number]>();
  const springSlots = new Map<number, SlotHandle<'scalar'>>();
  const elasticSlots = new Map<number, SlotHandle<'matrix'>>();

  let nextScrollId = 1;
  let nextSpringId = 1;
  let nextElasticId = 1;
  let nextMediaId = 1;
  let nextParaId = 1;
  const paragraphNodes = new Map<
    number,
    { readonly node: NodeHandle; readonly text: string; readonly fontSize?: number | undefined }
  >();

  g.__lim_text = {
    bindParagraph(node, spec) {
      const id = nextParaId++;
      paragraphNodes.set(id, { node, text: spec.text, fontSize: spec.fontSize });
      const picture = mock.core.skia.recordPicture([]) as unknown as ReactivePictureHandle;
      return { id, picture, width: 120, height: 22 };
    },
    updateParagraph(id, node, spec) {
      paragraphNodes.set(id, { node, text: spec.text, fontSize: spec.fontSize });
      const picture = mock.core.skia.recordPicture([]) as unknown as ReactivePictureHandle;
      return { picture, width: 120, height: 22 };
    },
    destroyParagraph(id) {
      paragraphNodes.delete(id);
    },
    hitTestPosition(_id, x) {
      return {
        offset: Math.max(0, Math.round(x / 8)),
        affinity: TextAffinity.Downstream,
      };
    },
    lineCount: () => 1,
    didExceedMaxLines: () => false,
    placeholderRects: () => [[4, 4, 24, 24]],
  };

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

  const identity: Matrix3 = [1, 0, 0, 0, 1, 0, 0, 0, 1];
  g.__lim_motion = {
    createSpring(slot, params) {
      const id = nextSpringId++;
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
      elasticSlots.set(id, matrixSlot);
      mock.core.engine.setSlot(matrixSlot, identity);
      return id;
    },
    setElasticTarget() {},
    impulseElastic() {},
    snapElastic() {},
    destroyElastic(id) {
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
    const out: NodeHandle[] = [node];
    for (const child of mock.core.engine.children(node)) {
      out.push(...walkSubtree(child));
    }
    return out;
  }

  function findA11yNodes(predicate: (spec: LimA11yNodeSpec) => boolean): NodeHandle[] {
    const out: NodeHandle[] = [];
    for (const [node, spec] of a11yNodes) {
      if (!mock.core.engine.containsNode(node)) continue;
      if (predicate(spec)) out.push(node);
    }
    return out;
  }

  function clickA11yLabel(label: string): NodeHandle {
    const buttons = findA11yNodes((spec) => spec.role === A11yRole.Button && spec.label === label);
    const nodes = buttons.length > 0 ? buttons : findA11yNodes((spec) => spec.label === label);
    expect(nodes.length).toBeGreaterThan(0);
    const target = nodes[0]!;
    interactions.dispatchClick(target, makePointer());
    flushAll();
    return target;
  }

  function cleanup(): void {
    setTestUiIntentSink(null);
    clearPrimaryScrolls();
    clearScrollOffsetObservers();
    interactions.clearAll();
    resetA11yRegistry();
    g.__lim_text = undefined;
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
    paragraphNodes,
    findA11yNodes,
    clickA11yLabel,
    walkSubtree,
    cleanup,
  };
}

function assertZeroLeaks(harness: TestHarness): void {
  flushAll();
  expect(harness.mock.liveNodeCount()).toBe(1);
  expect(harness.mock.core.engine.slotCount()).toBe(0);
  expect(harness.activeSlots.size).toBe(0);
  expect(harness.mock.livePictureCount()).toBe(0);
  expect(harness.mock.liveReactiveCount()).toBe(0);
  expect(harness.mock.liveEffectCount()).toBe(0);
  expect(harness.activeScrolls.size).toBe(0);
  expect(getPrimaryScrollId()).toBeNull();
  expect(harness.activeMediaBindings.size).toBe(0);
  expect(harness.paragraphNodes.size).toBe(0);
  expect(observedLayoutCount()).toBe(0);
}

function makeDiscussion(overrides: Partial<DiscussionProjection> = {}): DiscussionProjection {
  return {
    frame: { x: 0, y: 0, width: 1280, height: 800, top: 0, bottom: 0 },
    targetKey: '900100200',
    authenticated: true,
    showCommentBadges: true,
    sort: 'hot',
    total: 12,
    closed: false,
    commentsError: null,
    commentsMoreError: null,
    pinned: null,
    items: [],
    loading: false,
    pending: false,
    appending: false,
    hasMore: false,
    focused: null,
    thread: null,
    emotes: { packages: [], recent: [], loading: false, error: false },
    postStatus: 'idle',
    postSeq: 0,
    issues: [],
    ...overrides,
  };
}

function makeAllSevenBlocks(): readonly ArticleBlockProjection[] {
  return [
    { kind: 'heading', text: '一、现场拾音与摆位' },
    {
      kind: 'text',
      text: '欢迎查看 @音乐现场 BV1FIXTURE01 以及 https://www.bilibili.com/read/cv100 [doge]',
      emotes: [{ text: '[doge]', assetKey: 'm:emote-doge', size: 1 }],
      mentions: { 音乐现场: '10001' },
    },
    { kind: 'quote', text: '好听的现场是留住空气感。' },
    { kind: 'list', ordered: true, items: ['大振膜电容麦', '立体声 XY 拾音'] },
    {
      kind: 'image',
      assetKey: 'm:art-photo-0',
      width: 1280,
      height: 720,
      caption: '排练室机位实拍',
      galleryIndex: 0,
    },
    { kind: 'code', content: '{"sampleRate":48000,"channels":2}' },
    { kind: 'divider' },
  ];
}

function makeDetailProjection(
  overrides: Partial<DynamicDetailProjection> = {},
): DynamicDetailProjection {
  return {
    frame: { x: 0, y: 0, width: 1280, height: 800, top: 0, bottom: 0 },
    id: '900100200',
    isArticle: false,
    loaded: true,
    title: '',
    previewText: '',
    authorMid: '10001',
    authorName: '音乐现场',
    authorAvatarAsset: 'm:avatar-10001',
    authorFollowing: false,
    isAuthorSelf: false,
    pubTimeLabel: '2026-12-13 20:00',
    likeCount: 92,
    liked: false,
    commentCount: 12,
    forwardCount: 6,
    canCopyLink: true,
    blocks: makeAllSevenBlocks(),
    attachments: [
      {
        kind: 'video',
        videoId: 'BV1CLIP00001',
        aid: 1001,
        title: '现场实录片段',
        coverAsset: 'm:cover-clip',
        durationMs: 185_000,
        playCount: 45_200,
        authorName: '音乐现场',
        authorId: '10001',
      },
    ],
    orig: {
      deleted: false,
      deletedReason: '',
      id: '800100100',
      authorMid: '20002',
      authorName: '原作者',
      text: '原动态正文 https://example.com/orig',
      emotes: [],
      mentions: {},
      images: [{ assetKey: 'm:orig-img-0', width: 640, height: 480, caption: '原图' }],
      attachments: [
        {
          kind: 'live',
          roomId: '8888',
          title: '原动态直播间',
          coverAsset: 'm:orig-live',
          uname: '原作者',
          areaName: '弹唱',
          online: 3200,
          liveStatus: 1,
        },
      ],
    },
    discussion: makeDiscussion(),
    loading: false,
    pending: false,
    authenticated: true,
    issues: [],
    ...overrides,
  };
}

function makePostProjection(overrides: Partial<DynamicPostProjection> = {}): DynamicPostProjection {
  return {
    id: '555666777',
    kind: 'forward',
    title: '周末弹唱合集',
    authorMid: '10001',
    authorName: '音乐现场',
    authorAvatarAsset: 'm:avatar-1',
    pubTimeLabel: '2小时前',
    pubTs: 1_797_000_000,
    text: '第一行\n第二行\n第三行\n第四行\n第五行\n第六行\n第七行 @好友 BV1TEST00001 https://example.com/post',
    emotes: [{ text: '[doge]', assetKey: 'm:doge', size: 1 }],
    mentions: { 好友: '30003' },
    hasFullArticle: false,
    images: [
      { assetKey: 'm:img-0', width: 800, height: 600, caption: '图一' },
      { assetKey: 'm:img-1', width: 800, height: 800, caption: '图二' },
    ],
    attachments: [
      {
        kind: 'video',
        videoId: 'BV1ATT000001',
        aid: 11,
        title: '附属视频卡片',
        coverAsset: 'm:vid-cover',
        durationMs: 240_000,
        playCount: 1_257_000,
        danmakuCount: 320,
        authorName: '音乐现场',
        authorId: '10001',
      },
      {
        kind: 'live',
        roomId: '7777',
        title: '排练室直播',
        coverAsset: 'm:live-cover',
        uname: '音乐现场',
        areaName: '音乐',
        online: 9200,
        liveStatus: 1,
      },
      {
        kind: 'pgc',
        epId: '4001',
        seasonId: '9001',
        title: '番剧推荐',
        coverAsset: 'm:pgc-cover',
        badge: '国创',
        subTitle: '第 1 话',
      },
    ],
    orig: {
      deleted: false,
      deletedReason: '',
      id: '444333222',
      authorMid: '20002',
      authorName: '原动态作者',
      text: '转发来源内容',
      emotes: [],
      mentions: {},
      images: [{ assetKey: 'm:orig-pic-0', width: 600, height: 600, caption: '转发配图' }],
      attachments: [
        {
          kind: 'pgc',
          epId: '5001',
          seasonId: '9002',
          title: '原动态番剧',
          coverAsset: 'm:orig-pgc',
          badge: '番剧',
          subTitle: '全 12 话',
        },
      ],
    },
    liked: false,
    likeCount: 128,
    commentCount: 34,
    forwardCount: 9,
    canOpenCard: true,
    canOpenComments: true,
    canLike: true,
    ...overrides,
  };
}

function makePageAddress(
  route: 'dynamic' | 'article',
  width: number,
  height: number,
  dynamicData: DynamicDetailProjection | null,
  loadFailure: LoadFailure | null = null,
): DynamicPageAddress {
  return {
    w: width,
    h: height,
    viewportHeight: height,
    dpr: 2,
    top: 0,
    bottom: 0,
    mini: 0,
    route,
    params: { dynamicId: dynamicData?.id ?? '900100200' },
    settings: null,
    systemDark: false,
    fullscreen: false,
    reduced: true,
    loading: dynamicData?.loading ?? false,
    coarse: width < 960,
    failed: loadFailure !== null,
    loadFailure,
    generation: '1',
    snapshot: {
      frame: { x: 0, y: 0, width, height, top: 0, bottom: 0 },
      dynamicData,
      empty: false,
      hasGrid: false,
      next: false,
      pending: dynamicData?.pending ?? false,
      authenticated: dynamicData?.authenticated ?? false,
      userId: dynamicData?.authenticated ? '99999' : '0',
    },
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

describe('DynamicDetailStore intents and TsOverlayStore coordination', () => {
  test('emits typed intents, guards follow/like auth, and drives confirm & more menu via overlay', () => {
    const intents: UiIntent[] = [];
    const emit = (intent: UiIntent) => {
      intents.push(intent);
    };
    const overlay = createTsOverlayStore(emit);
    const store = createDynamicDetailStore({ emitIntent: emit, overlay });

    store.sync(makeDetailProjection({ authorFollowing: false, liked: false }), null);

    // Follow when not following -> direct intent
    store.toggleFollowAuthor(false, '音乐现场');
    expect(intents).toEqual([{ kind: 'dynamicAction', op: 'toggleFollowAuthor', follow: true }]);

    // Unfollow -> overlay confirm first, intent only on confirm
    intents.length = 0;
    store.toggleFollowAuthor(true, '音乐现场');
    expect(intents.filter((i) => i.kind === 'dynamicAction')).toEqual([]);
    const confirm = overlay.active();
    expect(confirm?.kind).toBe('confirm');
    if (confirm?.kind === 'confirm') {
      expect(confirm.message).toBe('确定取消关注「音乐现场」？');
      expect(confirm.danger).toBeTrue();
    }
    expect(overlay.confirmActive()).toBeTrue();
    expect(intents.filter((i) => i.kind === 'dynamicAction')).toEqual([
      { kind: 'dynamicAction', op: 'toggleFollowAuthor', follow: false },
    ]);

    // More menu -> copy / author / refresh
    intents.length = 0;
    store.openMoreMenu([100, 12, 44, 44]);
    const menu = overlay.active();
    expect(menu?.kind).toBe('menu');
    if (menu?.kind === 'menu') {
      expect(menu.items.map((it) => it.label)).toEqual(['复制动态链接', '前往 UP 主空间', '刷新']);
      expect(menu.anchor).toEqual({ x: 100, y: 12, width: 44, height: 44 });
    }
    expect(overlay.selectMenu(0)).toBeTrue();
    store.openMoreMenu();
    expect(overlay.selectMenu(1)).toBeTrue();
    store.openMoreMenu();
    expect(overlay.selectMenu(2)).toBeTrue();
    expect(intents.filter((i) => i.kind === 'dynamicAction')).toEqual([
      { kind: 'dynamicAction', op: 'copyLink' },
      { kind: 'dynamicAction', op: 'openAuthor', mid: '10001' },
      { kind: 'dynamicAction', op: 'refresh' },
    ]);

    // Like, image, attachment, orig, rich link, video link, retry, back
    intents.length = 0;
    store.toggleLike(true);
    store.openImage(1, false);
    store.openImage(0, true);
    store.openAttachment(0, false);
    store.openAttachment(0, true);
    store.openOrig();
    store.openRichLink(1, 0, false);
    store.openRichLink(0, 0, true);
    store.openVideoLink('BV1FIXTURE001');
    store.retry('initial');
    store.back();
    expect(intents).toEqual([
      { kind: 'dynamicAction', op: 'toggleLike', liked: true },
      { kind: 'dynamicAction', op: 'openImage', index: 1 },
      { kind: 'dynamicAction', op: 'openImage', index: 0, orig: true },
      { kind: 'dynamicAction', op: 'openAttachment', attachmentIndex: 0 },
      { kind: 'dynamicAction', op: 'openAttachment', attachmentIndex: 0, orig: true },
      { kind: 'dynamicAction', op: 'openOrig' },
      { kind: 'dynamicAction', op: 'openRichLink', blockIndex: 1, urlIndex: 0 },
      { kind: 'dynamicAction', op: 'openRichLink', blockIndex: 0, urlIndex: 0, orig: true },
      { kind: 'go', route: 'detail', params: { videoId: 'BV1FIXTURE001' } },
      { kind: 'retry', phase: 'initial' },
      { kind: 'dynamicAction', op: 'back' },
    ]);

    // Guest follow & like redirect to goLogin; self author & deleted orig are no-ops
    intents.length = 0;
    store.sync(
      makeDetailProjection({
        authenticated: false,
        canCopyLink: false,
        orig: {
          deleted: true,
          deletedReason: '已删除',
          id: '',
          authorMid: '',
          authorName: '',
          text: '',
          emotes: [],
          mentions: {},
          images: [],
          attachments: [],
        },
      }),
    );
    store.toggleFollowAuthor(false);
    store.toggleLike(true);
    store.copyLink();
    store.openOrig();
    store.openAuthor('0');
    expect(intents).toEqual([
      { kind: 'dynamicAction', op: 'goLogin' },
      { kind: 'dynamicAction', op: 'goLogin' },
    ]);

    store.openMoreMenu();
    const restrictedMenu = overlay.active();
    expect(restrictedMenu?.kind).toBe('menu');
    if (restrictedMenu?.kind === 'menu') {
      expect(restrictedMenu.items.map((it) => it.label)).toEqual(['前往 UP 主空间', '刷新']);
    }

    store.reset();
    expect(store.data()).toBeNull();
    expect(store.loadFailure()).toBeNull();
  });
});

describe('DynamicPostCard shared community component', () => {
  test('renders author, long-text pure TS expand/collapse, gallery, attachments, orig card, and >=44dp actions', () => {
    const harness = setupHarness(760, 900);
    activeHarness = harness;

    const events: string[] = [];
    const postSig = signal<DynamicPostProjection>(makePostProjection());
    const narrowSig = signal(false);
    const coarseSig = signal(false);
    const paletteSig = signal(LIGHT_PALETTE);
    const reducedSig = signal(true);

    const callbacks: DynamicPostCardCallbacks = {
      onOpenAuthor: (mid) => events.push(`author:${mid}`),
      onOpenCard: (id) => events.push(`card:${id}`),
      onOpenVideo: (id, orig) => events.push(`video:${id}:${orig ? 1 : 0}`),
      onOpenImage: (id, idx, orig) => events.push(`image:${id}:${idx}:${orig ? 1 : 0}`),
      onOpenRichLink: (id, urlIndex, orig) => events.push(`link:${id}:${urlIndex}:${orig ? 1 : 0}`),
      onOpenVideoLink: (vid) => events.push(`vidlink:${vid}`),
      onOpenAttachment: (id, idx, orig) => events.push(`att:${id}:${idx}:${orig ? 1 : 0}`),
      onOpenComments: (id) => events.push(`comments:${id}`),
      onToggleLike: (id, liked) => events.push(`like:${id}:${liked ? 1 : 0}`),
      onOpenMenu: (p) => events.push(`menu:${p.id}`),
    };

    activeApp = mountLimApp(
      (scope) =>
        DynamicPostCard(scope, {
          post: postSig,
          narrow: narrowSig,
          coarse: coarseSig,
          cardWidth: () => (narrowSig() ? 358 : 736),
          palette: paletteSig,
          reduced: reducedSig,
          interactions: harness.interactions,
          callbacks,
        }),
      { viewport: 1, root: harness.root },
    );
    flushAll();

    // Pure TS expand/collapse toggle (> 6 lines) emits ZERO callbacks
    const expandNode = harness.clickA11yLabel('展开全文');
    expect(
      dimLength(harness.mock.getNodeStyle(expandNode)?.minSize?.height),
    ).toBeGreaterThanOrEqual(HIT_TARGET_MIN);
    expect(events).toEqual([]);
    expect(
      harness.findA11yNodes((s) => s.role === A11yRole.Button && s.label === '收起正文'),
    ).toHaveLength(1);
    harness.clickA11yLabel('收起正文');
    expect(
      harness.findA11yNodes((s) => s.role === A11yRole.Button && s.label === '展开全文'),
    ).toHaveLength(1);

    // RichText link hit-testing inside DynamicPostCard body: @好友, BV1TEST00001, https://example.com/post
    const bodyPara = Array.from(harness.paragraphNodes.values()).find((p) =>
      p.text.includes('@好友'),
    );
    expect(bodyPara).toBeDefined();
    const bodyWrapper = harness
      .walkSubtree(harness.root)
      .find((node) => harness.mock.core.engine.children(node).includes(bodyPara!.node));
    expect(bodyWrapper).toBeDefined();
    const bodyStr = bodyPara!.text;
    harness.interactions.dispatchClick(
      bodyWrapper!,
      makePointer((bodyStr.indexOf('@好友') + 1) * 8, 8),
    );
    harness.interactions.dispatchClick(
      bodyWrapper!,
      makePointer((bodyStr.indexOf('BV1TEST00001') + 2) * 8, 8),
    );
    harness.interactions.dispatchClick(
      bodyWrapper!,
      makePointer((bodyStr.indexOf('https://') + 2) * 8, 8),
    );
    flushAll();
    expect(events).toEqual(['author:30003', 'vidlink:BV1TEST00001', 'link:555666777:0:0']);
    events.length = 0;

    // Author, gallery, attachments (video / live / pgc), orig author/image/attachment, footer actions
    harness.clickA11yLabel('前往 音乐现场 的空间');
    harness.clickA11yLabel('图一');
    harness.clickA11yLabel('附属视频卡片');
    harness.clickA11yLabel('排练室直播');
    harness.clickA11yLabel('番剧推荐');
    harness.clickA11yLabel('@原动态作者');
    harness.clickA11yLabel('转发配图');
    harness.clickA11yLabel('原动态番剧');

    const likeBtn = harness.clickA11yLabel('点赞');
    const commentBtn = harness.clickA11yLabel('查看评论');
    // 0.4.0 clean 3-item action bar: NO extra '...' more button on DynamicPostCard
    expect(harness.findA11yNodes((s) => s.label === '更多操作')).toHaveLength(0);
    for (const btn of [likeBtn, commentBtn]) {
      const style = harness.mock.getNodeStyle(btn);
      const minH = dimLength(style?.minSize?.height) ?? dimLength(style?.size?.height) ?? 0;
      const minW = dimLength(style?.minSize?.width) ?? dimLength(style?.size?.width) ?? 0;
      expect(minH).toBeGreaterThanOrEqual(HIT_TARGET_MIN);
      expect(minW).toBeGreaterThanOrEqual(HIT_TARGET_MIN);
    }

    // 0.4.0 same-row header: author and `· 2小时前` sit in the same horizontal Row
    const timePara = Array.from(harness.paragraphNodes.values()).find((p) =>
      p.text.includes('· 2小时前'),
    );
    expect(timePara).toBeDefined();
    const authorBtn = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '前往 音乐现场 的空间',
    )[0]!;
    const headerRow = harness
      .walkSubtree(harness.root)
      .find(
        (node) =>
          harness.mock.core.engine.children(node).includes(authorBtn) &&
          harness.mock.core.engine.children(node).includes(timePara!.node),
      );
    expect(headerRow).toBeDefined();
    expect(harness.mock.getNodeStyle(headerRow!)?.flexDirection).toBe(
      harness.mock.core.taffy.FlexDirection.Row,
    );

    // C1-08: Video attachment subtitle uses `04:00 · 125.7万播放 · 320弹幕`, no cover duration badge,
    // and coverDecor keeps borderColor only (no rightText) so static & flight match 1:1
    const videoMetaPara = Array.from(harness.paragraphNodes.values()).find(
      (p) => p.text === '04:00 · 125.7万播放 · 320弹幕',
    );
    expect(videoMetaPara).toBeDefined();
    expect(
      Array.from(harness.paragraphNodes.values()).filter((p) => p.text === '04:00'),
    ).toHaveLength(0);

    const videoBinding = Array.from(harness.activeMediaBindings.values()).find(
      (b) => b.assetKey === 'm:vid-cover',
    );
    expect(videoBinding).toBeDefined();
    expect(videoBinding!.opts?.mediaKey).toBe('BV1ATT000001');
    expect(videoBinding!.opts?.mediaTitle).toBe('附属视频卡片');
    const videoDecor = lookupCoverDecorEntry(['BV1ATT000001', 'm:vid-cover'])?.spec;
    expect(videoDecor?.rightText).toBeUndefined();
    expect(videoDecor?.badgeInset).toBeUndefined();
    expect(videoDecor?.borderColor).toBeDefined();
    clearCoverDecorRegistry();

    // Narrow mode renders vertical full-width 16:9 video attachment (NOT tiny 136dp thumb)
    narrowSig(true);
    flushAll();
    const narrowVideoAtt = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '附属视频卡片',
    )[0]!;
    expect(harness.mock.getNodeStyle(narrowVideoAtt)?.flexDirection).toBe(
      harness.mock.core.taffy.FlexDirection.Column,
    );
    const narrowVideoBinding = Array.from(harness.activeMediaBindings.values()).find(
      (b) => b.assetKey === 'm:vid-cover',
    );
    expect(narrowVideoBinding?.opts?.width).toBe(304);
    expect(narrowVideoBinding?.opts?.height).toBe(171);
    expect(narrowVideoBinding?.opts?.mediaKey).toBe('BV1ATT000001');

    expect(events).toEqual([
      'author:10001',
      'image:555666777:0:0',
      'att:555666777:0:0',
      'att:555666777:1:0',
      'att:555666777:2:0',
      'author:20002',
      'image:555666777:0:1',
      'att:555666777:0:1',
      'like:555666777:1',
      'comments:555666777',
    ]);

    // Switching to hasFullArticle + deleted orig shows 阅读全文 and hides orig attachments
    events.length = 0;
    postSig(
      makePostProjection({
        hasFullArticle: true,
        orig: {
          deleted: true,
          deletedReason: '原动态已被作者删除',
          id: '',
          authorMid: '',
          authorName: '',
          text: '',
          emotes: [],
          mentions: {},
          images: [],
          attachments: [],
        },
      }),
    );
    flushAll();
    harness.clickA11yLabel('阅读全文');
    expect(events).toEqual(['card:555666777']);
    expect(harness.findA11yNodes((s) => s.label === '@原动态作者')).toHaveLength(0);

    activeApp.unmount();
    activeApp = null;
    assertZeroLeaks(harness);
  });
});

describe('ArticleBlocks renderer', () => {
  test('renders all 7 ArticleBlockProjection variants and routes image + horizontal code scroll cleanly', () => {
    const harness = setupHarness(720, 900);
    activeHarness = harness;

    const events: string[] = [];
    const blocksSig = signal<readonly ArticleBlockProjection[]>(makeAllSevenBlocks());

    activeApp = mountLimApp(
      (scope) =>
        ArticleBlocks(scope, {
          blocks: blocksSig,
          contentWidth: () => 640,
          palette: () => LIGHT_PALETTE,
          interactions: harness.interactions,
          onOpenImage: (idx) => events.push(`img:${idx}`),
          onOpenRichLink: (blockIdx, urlIdx) => events.push(`rich:${blockIdx}:${urlIdx}`),
          onOpenAuthor: (mid) => events.push(`author:${mid}`),
          onOpenVideoLink: (vid) => events.push(`video:${vid}`),
        }),
      { viewport: 1, root: harness.root },
    );
    flushAll();

    // Code block creates a horizontal ScrollView
    expect(harness.activeScrolls.size).toBe(1);
    // Image block registers media image binding and routes click to galleryIndex 0
    expect(
      Array.from(harness.activeMediaBindings.values()).some((b) => b.assetKey === 'm:art-photo-0'),
    ).toBeTrue();
    harness.clickA11yLabel('排练室机位实拍');

    // RichText link hit-testing on block 1: '@音乐现场', 'BV1FIXTURE01', 'https://www.bilibili.com/read/cv100'
    const richParaEntry = Array.from(harness.paragraphNodes.values()).find((p) =>
      p.text.includes('@音乐现场'),
    );
    expect(richParaEntry).toBeDefined();
    // RichText interactive wrapper is the parent node of LimText
    const richWrapper = harness
      .walkSubtree(harness.root)
      .find((node) => harness.mock.core.engine.children(node).includes(richParaEntry!.node));
    expect(richWrapper).toBeDefined();
    const richText = richParaEntry!.text;
    const mentionOffset = richText.indexOf('@音乐现场') + 1;
    const videoOffset = richText.indexOf('BV1FIXTURE01') + 2;
    const urlOffset = richText.indexOf('https://') + 2;
    harness.interactions.dispatchClick(richWrapper!, makePointer(mentionOffset * 8, 8));
    harness.interactions.dispatchClick(richWrapper!, makePointer(videoOffset * 8, 8));
    harness.interactions.dispatchClick(richWrapper!, makePointer(urlOffset * 8, 8));
    flushAll();

    expect(events).toEqual(['img:0', 'author:10001', 'video:BV1FIXTURE01', 'rich:1:0']);

    activeApp.unmount();
    activeApp = null;
    assertZeroLeaks(harness);
  });
});

describe('Dynamic & Article pages (wide grid, narrow flow, thread switch, RetryState, zero leaks)', () => {
  test('mountDynamicPage renders wide dual-column CSS Grid with primaryScroll, thread switch, and interactions', () => {
    const harness = setupHarness(1280, 800);
    activeHarness = harness;

    const intents: UiIntent[] = [];
    const emit = (intent: UiIntent) => {
      intents.push(intent);
      return { ok: true as const };
    };
    const overlay = createTsOverlayStore(emit);
    const dynamicStore = createDynamicDetailStore({ emitIntent: emit, overlay });
    const discussionStore = createDiscussionStore({ emitIntent: emit, overlay });

    const addrSig = signal<DynamicPageAddress>(
      makePageAddress('dynamic', 1280, 800, makeDetailProjection()),
    );
    let pageSync: ((addr: DynamicPageAddress) => void) | null = null;

    activeApp = mountLimApp(
      (scope) => {
        const mounted = mountDynamicPage(scope, {
          address: addrSig,
          dark: () => false,
          reduced: () => true,
          interactions: harness.interactions,
          stores: { dynamic: dynamicStore, discussion: discussionStore, overlay },
        });
        pageSync = mounted.sync;
        return mounted.node;
      },
      { viewport: 1, root: harness.root },
    );
    flushAll();

    // Wide layout uses Taffy CSS Grid and registers primary scroll
    const allNodes = harness.walkSubtree(harness.root);
    const gridNodes = allNodes.filter(
      (n) => harness.mock.getNodeStyle(n)?.display === harness.mock.core.taffy.Display.Grid,
    );
    expect(gridNodes.length).toBeGreaterThanOrEqual(1);
    expect(getPrimaryScrollId()).not.toBeNull();
    // Body scroll + right comment scroll + code block horizontal scroll
    expect(harness.activeScrolls.size).toBeGreaterThanOrEqual(2);
    expect(discussionStore.data()?.targetKey).toBe('900100200');

    // Interactive buttons: back, author, follow, like, attachment, orig, more menu
    harness.clickA11yLabel('返回');
    harness.clickA11yLabel('前往 音乐现场 的空间');
    harness.clickA11yLabel('关注');
    harness.clickA11yLabel('点赞');
    harness.clickA11yLabel('现场实录片段');
    harness.clickA11yLabel('查看 原作者 的原动态');
    harness.clickA11yLabel('更多操作');
    expect(overlay.activeKind()).toBe('menu');

    expect(intents.filter((i) => i.kind === 'dynamicAction')).toEqual([
      { kind: 'dynamicAction', op: 'back' },
      { kind: 'dynamicAction', op: 'openAuthor', mid: '10001' },
      { kind: 'dynamicAction', op: 'toggleFollowAuthor', follow: true },
      { kind: 'dynamicAction', op: 'toggleLike', liked: true },
      { kind: 'dynamicAction', op: 'openAttachment', attachmentIndex: 0 },
      { kind: 'dynamicAction', op: 'openOrig' },
    ]);

    // Resize to narrow (< 960): sticky composer bar appears and opens composer on click
    overlay.dismiss(true);
    intents.length = 0;
    const narrowAddr = makePageAddress('dynamic', 412, 844, makeDetailProjection());
    addrSig(narrowAddr);
    pageSync!(narrowAddr);
    flushAll();

    expect(getPrimaryScrollId()).not.toBeNull();
    const composerTrigger = harness.clickA11yLabel('说点什么…');
    expect(
      dimLength(harness.mock.getNodeStyle(composerTrigger)?.minSize?.height),
    ).toBeGreaterThanOrEqual(HIT_TARGET_MIN);

    // Switch to active reply thread on narrow: composer bar hides, primary scroll stays valid
    const threadAddr = makePageAddress(
      'dynamic',
      412,
      844,
      makeDetailProjection({
        discussion: makeDiscussion({
          thread: {
            rootRpid: '1001',
            root: null,
            items: [],
            total: 0,
            loading: false,
            hasMore: false,
            error: null,
            highlightRpid: '',
          },
        }),
      }),
    );
    addrSig(threadAddr);
    pageSync!(threadAddr);
    flushAll();
    expect(harness.findA11yNodes((s) => s.label === '说点什么…')).toHaveLength(0);
    expect(getPrimaryScrollId()).not.toBeNull();

    // Initial load failure renders RetryState and emits retry intent
    intents.length = 0;
    const failAddr = makePageAddress(
      'dynamic',
      412,
      844,
      makeDetailProjection({
        loaded: false,
        loading: false,
        issues: [{ label: '评论区异常', detail: '网络超时' }],
        discussion: makeDiscussion({ thread: null }),
      }),
      { phase: 'initial', message: '动态加载失败', retryable: true },
    );
    addrSig(failAddr);
    pageSync!(failAddr);
    flushAll();

    const retryButtons = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '重试',
    );
    expect(retryButtons).toHaveLength(2);
    // Issue row retry -> refresh, RetryState retry -> retry initial
    harness.interactions.dispatchClick(retryButtons[0]!, makePointer());
    harness.interactions.dispatchClick(retryButtons[1]!, makePointer());
    flushAll();
    expect(intents).toContainEqual({ kind: 'dynamicAction', op: 'refresh' });
    expect(intents).toContainEqual({ kind: 'retry', phase: 'initial' });

    // Guest narrow composer bar redirects to login; loading skeleton renders cleanly
    intents.length = 0;
    const guestAddr = makePageAddress(
      'dynamic',
      412,
      844,
      makeDetailProjection({
        loaded: false,
        loading: true,
        authenticated: false,
        previewText: '加载中的预览文案',
        discussion: makeDiscussion({ authenticated: false, closed: false }),
      }),
      null,
    );
    addrSig(guestAddr);
    pageSync!(guestAddr);
    flushAll();
    harness.clickA11yLabel('登录后发表评论');
    expect(intents).toContainEqual({ kind: 'dynamicAction', op: 'goLogin' });

    // Closed discussion hides narrow composer bar
    const closedAddr = makePageAddress(
      'dynamic',
      412,
      844,
      makeDetailProjection({
        discussion: makeDiscussion({ closed: true }),
      }),
      null,
    );
    addrSig(closedAddr);
    pageSync!(closedAddr);
    flushAll();
    expect(
      harness.findA11yNodes((s) => s.role === A11yRole.Button && s.label === '说点什么…'),
    ).toHaveLength(0);

    activeApp.unmount();
    activeApp = null;
    assertZeroLeaks(harness);
  });

  test('mountArticlePage renders article title and all 7 blocks using singleton stores with zero leaks', () => {
    const harness = setupHarness(1100, 800);
    activeHarness = harness;

    const intents: UiIntent[] = [];
    const emit = (intent: UiIntent) => {
      intents.push(intent);
      return { ok: true as const };
    };
    const overlay = createTsOverlayStore(emit);
    const dynamicStore = createDynamicDetailStore({ emitIntent: emit, overlay });
    const discussionStore = createDiscussionStore({ emitIntent: emit, overlay });

    const addrSig = signal<DynamicPageAddress>(
      makePageAddress(
        'article',
        1100,
        800,
        makeDetailProjection({
          isArticle: true,
          title: '不插电现场录制全流程记录',
          authorFollowing: true,
        }),
      ),
    );

    activeApp = mountLimApp(
      (scope) => {
        const mounted = mountArticlePage(scope, {
          address: addrSig,
          dark: () => false,
          reduced: () => true,
          interactions: harness.interactions,
          stores: { dynamic: dynamicStore, discussion: discussionStore, overlay },
        });
        return mounted.node;
      },
      { viewport: 1, root: harness.root },
    );
    flushAll();

    expect(dynamicStore.data()?.isArticle).toBeTrue();
    expect(discussionStore.data()?.total).toBe(12);
    expect(getPrimaryScrollId()).not.toBeNull();

    // Clicking article image emits openImage(0)
    harness.clickA11yLabel('排练室机位实拍');
    expect(intents).toEqual([{ kind: 'dynamicAction', op: 'openImage', index: 0 }]);

    // Clicking 已关注 opens unfollow confirm via overlay and renders plain text (no leading icon)
    const followBtn = harness.clickA11yLabel('已关注');
    const pillInner = harness.mock.core.engine.children(followBtn)[0]!;
    expect(harness.mock.core.engine.children(pillInner)).toHaveLength(1);
    expect(overlay.activeKind()).toBe('confirm');
    overlay.confirmActive();
    expect(intents).toContainEqual({
      kind: 'dynamicAction',
      op: 'toggleFollowAuthor',
      follow: false,
    });

    // Verify 0.4.0 article title (19dp) and heading block (16dp) typography hierarchy
    const titlePara = Array.from(harness.paragraphNodes.values()).find(
      (p) => p.text === '不插电现场录制全流程记录',
    );
    const headingPara = Array.from(harness.paragraphNodes.values()).find(
      (p) => p.text === '一、现场拾音与摆位',
    );
    expect(titlePara?.fontSize).toBe(19);
    expect(headingPara?.fontSize).toBe(16);

    activeApp.unmount();
    activeApp = null;
    assertZeroLeaks(harness);
  });

  test('w4fix_b12: DynamicPostCard expand disables ellipsis and RichText clears ellipsis when maxLines is undefined', () => {
    const harness = setupHarness(720, 800);
    activeHarness = harness;
    const recordedSpecs: Array<{
      readonly text: string;
      readonly maxLines: number | undefined;
      readonly ellipsis: string | undefined;
    }> = [];
    const origBind = g.__lim_text!.bindParagraph.bind(g.__lim_text!);
    const origUpdate = g.__lim_text!.updateParagraph.bind(g.__lim_text!);
    g.__lim_text = {
      ...g.__lim_text!,
      bindParagraph(node, spec) {
        recordedSpecs.push({
          text: spec.text,
          maxLines: spec.maxLines,
          ellipsis: spec.ellipsis,
        });
        return origBind(node, spec);
      },
      updateParagraph(id, node, spec) {
        recordedSpecs.push({
          text: spec.text,
          maxLines: spec.maxLines,
          ellipsis: spec.ellipsis,
        });
        return origUpdate(id, node, spec);
      },
    };

    const longBody = '第一段排练室长文记录\n'.repeat(10);
    const post = makePostProjection({ text: longBody });
    const callbacks: DynamicPostCardCallbacks = {
      onOpenAuthor() {},
      onOpenCard() {},
      onOpenVideo() {},
      onOpenImage() {},
      onOpenRichLink() {},
      onOpenVideoLink() {},
      onOpenAttachment() {},
      onOpenComments() {},
      onToggleLike() {},
      onOpenMenu() {},
    };

    activeApp = mountLimApp(
      (scope) =>
        DynamicPostCard(scope, {
          post: () => post,
          narrow: () => false,
          coarse: () => false,
          palette: () => LIGHT_PALETTE,
          reduced: () => true,
          interactions: harness.interactions,
          callbacks,
        }),
      { viewport: 1, root: harness.root },
    );
    flushAll();

    const collapsedBody = recordedSpecs.filter((s) => s.text.includes('第一段排练室长文记录'));
    expect(collapsedBody.length).toBeGreaterThanOrEqual(1);
    expect(collapsedBody[collapsedBody.length - 1]!.maxLines).toBe(6);

    // Click "展开全文" -> maxLines becomes undefined AND ellipsis MUST become false!
    recordedSpecs.length = 0;
    harness.clickA11yLabel('展开全文');
    flushAll();

    const expandedBody = recordedSpecs.filter((s) => s.text.includes('第一段排练室长文记录'));
    expect(expandedBody.length).toBeGreaterThanOrEqual(1);
    const latest = expandedBody[expandedBody.length - 1]!;
    expect(latest.maxLines).toBeUndefined();
    expect(latest.ellipsis).toBeUndefined();

    activeApp.unmount();
    activeApp = null;
    assertZeroLeaks(harness);
  });

  test('w4fix_a02: narrow DynamicDetailView virtualizes comments via VirtualList', () => {
    const harness = setupHarness(390, 844);
    activeHarness = harness;
    const intents: UiIntent[] = [];
    const emit = (intent: UiIntent) => {
      intents.push(intent);
      return { ok: true as const };
    };
    const overlay = createTsOverlayStore(emit);
    const dynamicStore = createDynamicDetailStore({ emitIntent: emit, overlay });
    const discussionStore = createDiscussionStore({ emitIntent: emit, overlay });

    const manyComments = Array.from({ length: 40 }, (_, i) => ({
      rpid: String(7000 + i),
      memberMid: String(3000 + i),
      memberName: `评论用户${i}`,
      memberAvatarAsset: `m:av-${i}`,
      message: `窄屏动态虚拟列表评论内容第 ${i} 条`,
      emotes: [],
      mentions: {},
      pictures: [],
      ctime: 1_700_000_000 + i,
      location: '上海',
      liked: false,
      likeCount: i,
      upLiked: false,
      pinned: false,
      replyCount: 0,
      repliesPreview: [],
      canDelete: false,
    }));

    const detail = makeDetailProjection({
      discussion: makeDiscussion({ items: manyComments, total: 40 }),
    });
    const addrSig = signal<DynamicPageAddress>(makePageAddress('dynamic', 390, 844, detail));

    activeApp = mountLimApp(
      (scope) =>
        mountDynamicPage(scope, {
          address: addrSig,
          dark: () => false,
          reduced: () => true,
          interactions: harness.interactions,
          stores: { dynamic: dynamicStore, discussion: discussionStore, overlay },
        }).node,
      { viewport: 1, root: harness.root },
    );
    flushAll();

    // VirtualList renders only visible window + overscan (strictly fewer than all 40 comment rows!).
    const replyBtns = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '回复',
    );
    expect(replyBtns.length).toBeGreaterThan(0);
    expect(replyBtns.length).toBeLessThan(20);

    activeApp.unmount();
    activeApp = null;
    assertZeroLeaks(harness);
  });

  test('c2_10: DynamicPostCard and ArticleBlocks pass image emotes through RichText and fall back to text for isText/blank-asset emotes', () => {
    const harness = setupHarness(720, 800);
    activeHarness = harness;
    // Return enough placeholder rects for up to 3 emotes per paragraph
    g.__lim_text = {
      ...g.__lim_text!,
      placeholderRects: () => [
        [4, 4, 24, 24],
        [32, 4, 52, 24],
        [60, 4, 80, 24],
      ],
    };

    const post = makePostProjection({
      text: '主正文 [doge] [热词] [空白]',
      emotes: [
        { text: '[doge]', assetKey: 'm:emote-doge', size: 1, isText: false },
        { text: '[热词]', assetKey: 'm:emote-text-only', size: 1, isText: true },
        { text: '[空白]', assetKey: '   ', size: 1 },
      ],
      images: [],
      attachments: [],
      orig: {
        deleted: false,
        deletedReason: '',
        id: '777',
        authorMid: '20002',
        authorName: '原动态作者',
        text: '转发 [doge] [原热词]',
        emotes: [
          { text: '[doge]', assetKey: 'm:orig-doge', size: 1 },
          { text: '[原热词]', assetKey: 'm:orig-text-only', size: 1, isText: true },
        ],
        mentions: {},
        images: [],
        attachments: [],
      },
    });
    const blocks: readonly ArticleBlockProjection[] = [
      {
        kind: 'text',
        text: '专栏正文 [art_ok] [art_text] [art_blank]',
        emotes: [
          { text: '[art_ok]', assetKey: 'm:art-emote-ok', size: 1 },
          { text: '[art_text]', assetKey: 'm:art-emote-text', size: 1, isText: true },
          { text: '[art_blank]', assetKey: '  ', size: 1 },
        ],
        mentions: {},
      },
    ];
    const noopCallbacks: DynamicPostCardCallbacks = {
      onOpenAuthor() {},
      onOpenCard() {},
      onOpenVideo() {},
      onOpenImage() {},
      onOpenRichLink() {},
      onOpenVideoLink() {},
      onOpenAttachment() {},
      onOpenComments() {},
      onToggleLike() {},
      onOpenMenu() {},
    };

    activeApp = mountLimApp(
      (scope) => [
        DynamicPostCard(scope, {
          post: () => post,
          narrow: () => false,
          coarse: () => false,
          palette: () => LIGHT_PALETTE,
          reduced: () => true,
          interactions: harness.interactions,
          callbacks: noopCallbacks,
        }),
        ArticleBlocks(scope, {
          blocks: () => blocks,
          contentWidth: () => 640,
          palette: () => LIGHT_PALETTE,
          interactions: harness.interactions,
          onOpenImage() {},
          onOpenRichLink() {},
          onOpenAuthor() {},
          onOpenVideoLink() {},
        }),
      ],
      { viewport: 1, root: harness.root },
    );
    flushAll();

    const emoteAssets = Array.from(harness.activeMediaBindings.values())
      .filter((b) => b.role === 'emote')
      .map((b) => b.assetKey);

    // Valid image emotes pass through RichText
    expect(emoteAssets).toContain('m:emote-doge');
    expect(emoteAssets).toContain('m:orig-doge');
    expect(emoteAssets).toContain('m:art-emote-ok');

    // Text-only (`isText: true`) and blank-assetKey emotes MUST NOT bind broken emote images
    expect(emoteAssets).not.toContain('m:emote-text-only');
    expect(emoteAssets).not.toContain('m:orig-text-only');
    expect(emoteAssets).not.toContain('m:art-emote-text');
    expect(emoteAssets.some((k) => k.trim().length === 0)).toBeFalse();

    activeApp.unmount();
    activeApp = null;
    assertZeroLeaks(harness);
  });
});
