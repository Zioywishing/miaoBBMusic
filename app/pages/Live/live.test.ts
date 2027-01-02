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
} from '@lim/signals-widgets';
import { createStrictMockLimCore } from '../../../lim/bindings/js/signals-runtime/tests/mockLimCore';
import type { TextInputInstance, VirtualListController } from '../../components';
import type {
  LiveChatMessageItem,
  LiveDirectoryProjection,
  LiveProjection,
  LiveRoomCardItem,
  LiveRoomDetailProjection,
} from '../../contracts/live';
import type { LoadFailure } from '../../contracts/loadFailure';
import type { PageFrame } from '../../contracts/page';
import { syncObservedLayouts } from '../../native/layoutMeasure';
import type { LimMediaImageGlobal } from '../../native/mediaImage';
import { resetMockTweens, type LimMotionGlobal } from '../../native/motion';
import {
  clearPrimaryScrolls,
  clearScrollOffsetObservers,
  getPrimaryScrollId,
  type LimScrollGlobal,
} from '../../native/scroll';
import { UI_INTENT_LIMITS, setTestUiIntentSink, type UiIntent } from '../../native/uiIntents';
import { createLiveStore } from '../../stores/live';
import { createTsOverlayStore } from '../../stores/overlay';
import { createPlayerControlsStore } from '../../stores/player/controls';
import { LIGHT_PALETTE, edgeMargin } from '../../theme/tokens';
import { computeLocalStageSafeArea } from '../../features/playback/stageSafeArea';
import { LiveChatPanel, resolveSuperChatAccent } from './chatPanel';
import { LIVE_DIRECTORY_TABS, computeLiveGridMetrics } from './directoryView';
import {
  computeLiveRoomCardHeight,
  computeLiveRoomCoverWidth,
  formatLiveOnline,
  formatLiveOnlineCompact,
} from './liveRoomCard';
import { computeLiveRoomLayout } from './roomView';
import { LiveView, mountLivePage, type LivePageAddress } from './view';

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

function makeRoomCard(index: number, overrides: Partial<LiveRoomCardItem> = {}): LiveRoomCardItem {
  return {
    roomId: String(100000 + index),
    title: `深夜电台直播 ${index}`,
    uname: `主播 ${index}`,
    uid: String(50000 + index),
    coverAsset: `m:cover-${index}`,
    faceAsset: `m:face-${index}`,
    areaName: '电台',
    cateName: '',
    parentAreaName: '音乐',
    online: 12500 + index * 100,
    liveStatus: 1,
    isLive: true,
    ...overrides,
  };
}

function makeDirectory(overrides: Partial<LiveDirectoryProjection> = {}): LiveDirectoryProjection {
  return {
    tab: 'popular',
    authenticated: true,
    loading: false,
    appending: false,
    hasMore: true,
    selectedParentId: '0',
    selectedAreaId: '0',
    parentAreas: [
      {
        id: '2',
        name: '网游',
        children: [
          { id: '86', name: '英雄联盟' },
          { id: '107', name: '无畏契约' },
        ],
      },
      { id: '1', name: '音乐', children: [{ id: '192', name: '唱见电台' }] },
    ],
    rooms: [makeRoomCard(1), makeRoomCard(2)],
    ...overrides,
  };
}

function makeMessage(
  index: number,
  overrides: Partial<LiveChatMessageItem> = {},
): LiveChatMessageItem {
  return {
    id: `dm-${index}`,
    kind: 'danmaku',
    uid: String(8000 + index),
    uname: `观众${index}`,
    text: `弹幕消息内容 ${index}`,
    color: '#ffffff',
    price: 0,
    isSelf: false,
    timestampMs: 1_700_000_000_000 + index * 1000,
    ...overrides,
  };
}

function makeRoomDetail(
  overrides: Partial<LiveRoomDetailProjection> = {},
): LiveRoomDetailProjection {
  return {
    roomId: '7734200',
    shortId: '773',
    uid: '42001',
    uname: '音频主播',
    faceAsset: 'm:anchor-face',
    title: '不插电现场 Live',
    description: '每周五晚八点不插电翻唱',
    areaName: '唱见电台',
    cateName: '',
    parentAreaName: '音乐',
    online: 24800,
    liveStatus: 1,
    isLive: true,
    coverAsset: 'm:anchor-cover',
    isFollowed: false,
    followPending: false,
    authenticated: true,
    chatStatus: 'connected',
    sending: false,
    messages: [
      makeMessage(1),
      makeMessage(2, { kind: 'superchat', price: 100, color: '#e53935', text: '打赏支持！' }),
    ],
    ...overrides,
  };
}

function makeProjection(overrides: Partial<LiveProjection> = {}): LiveProjection {
  const mode = overrides.mode ?? 'directory';
  return {
    frame: makeFrame(1280, 800),
    mode,
    loading: false,
    pending: false,
    coarse: false,
    fullscreen: false,
    loadFailure: null,
    directory: mode === 'directory' ? makeDirectory() : null,
    room: mode === 'room' ? makeRoomDetail() : null,
    stage: null,
    initialScrollY: 0,
    scrollResetToken: 0,
    ...overrides,
  };
}

function makeAddress(
  proj: LiveProjection,
  width = 1280,
  height = 800,
  loadFailure: LoadFailure | null = null,
): LivePageAddress {
  return {
    route: 'live',
    w: width,
    h: height,
    viewportHeight: height,
    dpr: 2,
    top: 48,
    bottom: width <= 750 ? 24 : 0,
    mini: 0,
    safeLeft: 0,
    safeRight: 0,
    params:
      proj.mode === 'room'
        ? { roomId: proj.room?.roomId ?? '7734200' }
        : { tab: proj.directory?.tab ?? 'popular' },
    settings: null,
    systemDark: false,
    fullscreen: proj.fullscreen,
    reduced: true,
    loading: proj.loading,
    failed: loadFailure !== null,
    loadFailure,
    generation: '1',
    snapshot: {
      liveData: proj,
      frame: makeFrame(width, height),
      empty: false,
      hasGrid: proj.mode === 'directory',
      next: proj.directory?.hasMore ?? false,
      pending: proj.loading,
      authenticated: proj.directory?.authenticated ?? proj.room?.authenticated ?? false,
      userId: '50001',
    },
  };
}

interface Harness {
  readonly mock: ReturnType<typeof createStrictMockLimCore>;
  readonly root: NodeHandle;
  readonly interactions: InteractionRegistry;
  readonly a11yNodes: Map<NodeHandle, LimA11yNodeSpec>;
  readonly activeScrolls: Set<number>;
  readonly activeSprings: Set<number>;
  readonly activeElastics: Set<number>;
  readonly activeMediaBindings: Set<number>;
  findA11y(predicate: (spec: LimA11yNodeSpec) => boolean): NodeHandle[];
  clickNode(node: NodeHandle): void;
  cleanup(): void;
}

function setupHarness(width = 1280, height = 800): Harness {
  const mock = createStrictMockLimCore();
  g.__lim_core = mock.core;
  const root = mock.core.engine.createViewport(1, { width, height }, 2);
  const a11yNodes = new Map<NodeHandle, LimA11yNodeSpec>();
  const activeScrolls = new Set<number>();
  const activeSprings = new Set<number>();
  const activeElastics = new Set<number>();
  const activeMediaBindings = new Set<number>();
  const scrollOffsets = new Map<number, readonly [number, number]>();
  const springSlots = new Map<number, SlotHandle<'scalar'>>();
  const elasticSlots = new Map<number, SlotHandle<'matrix'>>();
  let nextScroll = 1,
    nextSpring = 1,
    nextElastic = 1,
    nextMedia = 1;

  g.__lim_host_io = { setNodeCapabilities() {}, clearNodeCapabilities() {} };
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
    create(_slot, cfg) {
      const id = nextScroll++;
      activeScrolls.add(id);
      scrollOffsets.set(id, cfg?.initialOffset ?? [0, 0]);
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
  g.__lim_motion = {
    createSpring(slot, params) {
      const id = nextSpring++;
      activeSprings.add(id);
      springSlots.set(id, slot);
      mock.core.engine.setSlot(slot, params.initial ?? 0);
      return id;
    },
    setSpringTarget(id, target) {
      const s = springSlots.get(id);
      if (s) mock.core.engine.setSlot(s, target);
    },
    snapSpring(id, value) {
      const s = springSlots.get(id);
      if (s) mock.core.engine.setSlot(s, value);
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
      const id = nextElastic++;
      activeElastics.add(id);
      elasticSlots.set(id, matrixSlot);
      mock.core.engine.setSlot(matrixSlot, [1, 0, 0, 0, 1, 0, 0, 0, 1] as Matrix3);
      return id;
    },
    setElasticTarget(id, sx, sy, tx, ty) {
      const s = elasticSlots.get(id);
      if (s) mock.core.engine.setSlot(s, [sx, 0, tx, 0, sy, ty, 0, 0, 1] as Matrix3);
    },
    snapElastic(id, sx, sy, tx, ty) {
      const s = elasticSlots.get(id);
      if (s) mock.core.engine.setSlot(s, [sx, 0, tx, 0, sy, ty, 0, 0, 1] as Matrix3);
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
    bind() {
      const id = nextMedia++;
      activeMediaBindings.add(id);
      const picture = mock.core.skia.recordPicture([]) as unknown as ReactivePictureHandle;
      return { id, picture };
    },
    update() {
      return true;
    },
    unbind(id) {
      return activeMediaBindings.delete(id);
    },
  };

  const interactions = new InteractionRegistry();
  return {
    mock,
    root,
    interactions,
    a11yNodes,
    activeScrolls,
    activeSprings,
    activeElastics,
    activeMediaBindings,
    findA11y(predicate) {
      const out: NodeHandle[] = [];
      for (const [node, spec] of a11yNodes.entries()) {
        if (mock.core.engine.containsNode(node) && predicate(spec)) out.push(node);
      }
      return out;
    },
    clickNode(node) {
      interactions.dispatchClick(node);
      flushAll();
    },
    cleanup() {
      resetA11yRegistry();
      resetMockTweens();
      clearPrimaryScrolls();
      clearScrollOffsetObservers();
      setTestUiIntentSink(null);
      g.__lim_core = undefined;
      g.__lim_host_io = undefined;
      g.__lim_a11y = undefined;
      g.__lim_scroll = undefined;
      g.__lim_motion = undefined;
      g.__lim_media_image = undefined;
    },
  };
}

let activeApp: MountedLimApp | null = null;
let activeHarness: Harness | null = null;

afterEach(() => {
  if (activeApp !== null) {
    activeApp.unmount();
    flushAll();
    flushDeferredDisposals();
    activeApp = null;
  }
  activeHarness?.cleanup();
  activeHarness = null;
});

describe('LiveStore', () => {
  test('raw status and live flags both activate the card and chat', () => {
    const store = createLiveStore();
    store.sync(
      makeProjection({
        mode: 'directory',
        directory: makeDirectory({
          rooms: [
            makeRoomCard(0, { liveStatus: 1, isLive: false, areaName: '', cateName: '电台' }),
            makeRoomCard(1, { liveStatus: 0, isLive: true }),
            makeRoomCard(2, { liveStatus: 2, isLive: false }),
          ],
        }),
      }),
    );
    expect(store.directory()?.rooms[0]?.areaName).toBe('电台');
    expect(store.directory()?.rooms.map((r) => r.isLive)).toEqual([true, true, false]);
    store.sync(
      makeProjection({ mode: 'room', room: makeRoomDetail({ liveStatus: 1, isLive: false }) }),
    );
    expect(store.room()?.isLive).toBeTrue();
  });
  test('enforces 1-40 Unicode danmaku limit, handles TOO_LONG, and resets atomically', () => {
    const intents: UiIntent[] = [];
    let forceTooLong = false;
    const store = createLiveStore({
      emitIntent(intent) {
        intents.push(intent);
        return forceTooLong
          ? { ok: false, code: 'TOO_LONG', field: 'msg', maxChars: UI_INTENT_LIMITS.liveDanmaku }
          : { ok: true };
      },
    });

    store.sync(makeProjection({ mode: 'room', room: makeRoomDetail() }));
    store.setChatDraft('   ');
    expect(store.sendDanmaku()).toEqual({ ok: false, code: 'EMPTY' });
    expect(intents.length).toBe(0);

    store.setChatDraft('🎵'.repeat(41));
    expect(store.chatDraftError()).not.toBeNull();
    expect(store.sendDanmaku()).toEqual({
      ok: false,
      code: 'TOO_LONG',
      field: 'msg',
      maxChars: 40,
    });
    expect(intents.length).toBe(0);

    const exact40 = '🎵'.repeat(40);
    store.setChatDraft(exact40);
    expect(store.sendDanmaku()).toEqual({ ok: true });
    expect(intents[0]).toEqual({ kind: 'liveAction', op: 'sendDanmaku', msg: exact40 });
    expect(store.chatDraft()).toBe('');

    forceTooLong = true;
    store.setChatDraft('host-rejected');
    expect(store.sendDanmaku()).toEqual({
      ok: false,
      code: 'TOO_LONG',
      field: 'msg',
      maxChars: 40,
    });
    expect(store.chatDraft()).toBe('host-rejected');
    expect(store.chatDraftError()).not.toBeNull();

    store.setAutoScroll(false);
    const base = makeRoomDetail();
    store.sync(
      makeProjection({
        mode: 'room',
        room: makeRoomDetail({ messages: [...base.messages, makeMessage(3), makeMessage(4)] }),
      }),
    );
    expect(store.unreadCount()).toBe(2);
    store.jumpToBottom();
    expect(store.autoScroll()).toBe(true);
    expect(store.unreadCount()).toBe(0);

    store.setChatDraft('draft');
    store.setExpandedParentId('2');
    store.reset();
    expect(store.projection()).toBeNull();
    expect(store.loadFailure()).toBeNull();
    expect(store.chatDraft()).toBe('');
    expect(store.chatDraftError()).toBeNull();
    expect(store.autoScroll()).toBe(true);
    expect(store.unreadCount()).toBe(0);
    expect(store.expandedParentId()).toBe('');
  });

  test('guards loadMore deduplication, offline/sending/guest danmaku, and intents', () => {
    const intents: UiIntent[] = [];
    const store = createLiveStore({
      emitIntent: (i) => {
        intents.push(i);
        return { ok: true };
      },
    });

    store.sync(makeProjection({ mode: 'directory', directory: makeDirectory({ hasMore: true }) }));
    store.loadMore();
    store.loadMore();
    expect(intents).toEqual([{ kind: 'liveAction', op: 'loadMore' }]);

    store.selectTab('followed');
    store.selectArea('2', '86');
    store.openRoom('7734200');
    store.openAuthor('42001');
    store.selectQuality(10000);
    store.selectLine(1);
    store.toggleDanmaku();
    expect(intents.slice(1)).toEqual([
      { kind: 'liveAction', op: 'selectTab', tab: 'followed' },
      { kind: 'liveAction', op: 'selectArea', parentAreaId: '2', areaId: '86' },
      { kind: 'liveAction', op: 'openRoom', roomId: 7734200 },
      { kind: 'liveAction', op: 'openAuthor', mid: '42001' },
      { kind: 'liveAction', op: 'selectQuality', quality: 10000 },
      { kind: 'liveAction', op: 'selectLine', index: 1 },
      { kind: 'liveAction', op: 'toggleDanmaku' },
    ]);

    store.sync(
      makeProjection({ mode: 'room', room: makeRoomDetail({ isLive: false, liveStatus: 0 }) }),
    );
    expect(store.sendDanmaku('hello')).toEqual({ ok: false, code: 'OFFLINE' });
    store.sync(makeProjection({ mode: 'room', room: makeRoomDetail({ sending: true }) }));
    expect(store.sendDanmaku('hello')).toEqual({ ok: false, code: 'SENDING' });
    store.sync(makeProjection({ mode: 'room', room: makeRoomDetail({ authenticated: false }) }));
    expect(store.sendDanmaku('hello')).toEqual({ ok: false, code: 'UNAUTHENTICATED' });
    expect(intents[intents.length - 1]).toEqual({ kind: 'liveAction', op: 'goLogin' });
  });
});

describe('Live directory & responsive geometry', () => {
  test('formats Chinese online counts and computes 0.4.0 grid/card/room responsive layouts', () => {
    expect(LIVE_DIRECTORY_TABS).toEqual([
      { id: 'followed', label: '关注主播' },
      { id: 'popular', label: '热门直播' },
    ]);

    expect(formatLiveOnlineCompact(520)).toBe('520');
    expect(formatLiveOnlineCompact(12500)).toBe('1.3万');
    expect(formatLiveOnline(12000)).toBe('1.2万人气');
    expect(computeLiveRoomCardHeight(260)).toBeGreaterThanOrEqual(44);
    expect(resolveSuperChatAccent({ color: '', price: 1200 })).toBe('#e53935');
    expect(resolveSuperChatAccent({ color: '#123456', price: 30 })).toBe('#123456');

    // Mobile <= 600dp: 1-column compact horizontal left-cover / right-info cards
    const narrow390 = computeLiveGridMetrics(390, 358);
    expect(narrow390.mobile).toBe(true);
    expect(narrow390.columns).toBe(1);
    expect(narrow390.coverWidth).toBe(120);
    expect(narrow390.rowHeight).toBe(80);
    expect(computeLiveRoomCoverWidth(308, 340)).toBe(104);
    expect(computeLiveGridMetrics(600, 568)).toMatchObject({
      mobile: true,
      columns: 1,
      coverWidth: 120,
      rowHeight: 80,
    });

    // Tablet/desktop > 600dp: 0.4.0 multi-column grid (min 248dp, gap 18dp)
    expect(computeLiveGridMetrics(1138, 1006).columns).toBe(3);
    expect(computeLiveGridMetrics(1280, 1200).columns).toBe(4);

    expect(computeLiveRoomLayout(1000, 700, 24, false)).toMatchObject({
      mode: 'wide',
      chatWidth: 368,
      stageHeight: 676,
      stageRect: { x: 0, y: 24, width: 631, height: 676 },
    });
    expect(computeLiveRoomLayout(1440, 900, 0, false)).toMatchObject({
      mode: 'wide',
      chatWidth: 416,
      stageHeight: 900,
      stageRect: { x: 0, y: 0, width: 1023, height: 900 },
    });
    expect(computeLiveRoomLayout(400, 800, 40, false)).toMatchObject({
      mode: 'narrow',
      safeTopFill: 40,
      stageWidth: 400,
      stageHeight: 225,
      stageRect: { x: 0, y: 40, width: 400, height: 225 },
    });
    expect(computeLiveRoomLayout(700, 500, 0, false).stageHeight).toBe(260);
    expect(computeLiveRoomLayout(1280, 720, 40, true)).toMatchObject({
      mode: 'fullscreen',
      stageWidth: 1280,
      stageHeight: 720,
      stageRect: { x: 0, y: 0, width: 1280, height: 720 },
      chatWidth: 0,
    });
  });

  test('renders 0.4.0 directory tabs (关注主播 / 热门直播), no refresh button, area chips, guest login gate, and RetryState', () => {
    const h = setupHarness(1280, 800);
    activeHarness = h;
    const intents: UiIntent[] = [];
    const store = createLiveStore({
      emitIntent: (i) => {
        intents.push(i);
        return { ok: true };
      },
    });
    const controls = createPlayerControlsStore();
    const overlay = createTsOverlayStore((i) => intents.push(i));

    const addr = signal<LivePageAddress>(
      makeAddress(
        makeProjection({
          mode: 'directory',
          directory: makeDirectory({ selectedParentId: '2', selectedAreaId: '0' }),
        }),
      ),
    );
    let mountedPage: ReturnType<typeof mountLivePage> | null = null;
    activeApp = mountLimApp(
      (scope) => {
        mountedPage = mountLivePage(scope, {
          address: addr,
          dark: () => false,
          reduced: () => true,
          interactions: h.interactions,
          stores: { live: store, playerControls: controls, overlay },
        });
        return mountedPage.node;
      },
      { viewport: 1, root: h.root },
    );
    flushAll();

    expect(getPrimaryScrollId()).not.toBeNull();
    // Exact 0.4.0 tab order & labels: 关注主播 first, 热门直播 second
    const tabLabels = h
      .findA11y((s) => s.role === A11yRole.Tab)
      .map((node) => h.a11yNodes.get(node)?.label);
    expect(tabLabels).toEqual(['关注主播', '热门直播']);
    // No unauthorized standalone refresh button in directory header
    expect(h.findA11y((s) => s.role === A11yRole.Button && s.label === '刷新').length).toBe(0);

    const subChips = h.findA11y((s) => s.role === A11yRole.Button && s.label === '英雄联盟');
    expect(subChips.length).toBe(1);
    h.clickNode(subChips[0]!);
    expect(intents[intents.length - 1]).toEqual({
      kind: 'liveAction',
      op: 'selectArea',
      parentAreaId: '2',
      areaId: '86',
    });

    const followedTab = h.findA11y((s) => s.role === A11yRole.Tab && s.label === '关注主播');
    expect(followedTab.length).toBe(1);
    h.clickNode(followedTab[0]!);
    expect(intents[intents.length - 1]).toEqual({
      kind: 'liveAction',
      op: 'selectTab',
      tab: 'followed',
    });

    const roomCards = h.findA11y(
      (s) => s.role === A11yRole.Button && s.label?.includes('深夜电台直播 1') === true,
    );
    expect(roomCards.length).toBe(1);
    h.clickNode(roomCards[0]!);
    expect(intents[intents.length - 1]).toEqual({
      kind: 'liveAction',
      op: 'openRoom',
      roomId: 100001,
    });

    const guestAddr = makeAddress(
      makeProjection({
        mode: 'directory',
        directory: makeDirectory({ tab: 'followed', authenticated: false, rooms: [] }),
      }),
    );
    addr(guestAddr);
    mountedPage!.sync(guestAddr);
    flushAll();
    const loginBtns = h.findA11y((s) => s.role === A11yRole.Button && s.label === '去登录');
    expect(loginBtns.length).toBe(1);
    h.clickNode(loginBtns[0]!);
    expect(intents[intents.length - 1]).toEqual({ kind: 'liveAction', op: 'goLogin' });

    const failedAddr = makeAddress(
      makeProjection({ mode: 'directory', directory: makeDirectory({ rooms: [] }) }),
      1280,
      800,
      { phase: 'initial', message: '网络异常', retryable: true },
    );
    addr(failedAddr);
    mountedPage!.sync(failedAddr);
    flushAll();
    const retryBtns = h.findA11y((s) => s.role === A11yRole.Button && s.label === '重试');
    expect(retryBtns.length).toBe(1);
    h.clickNode(retryBtns[0]!);
    expect(intents[intents.length - 1]).toEqual({ kind: 'retry', phase: 'initial' });
  });
});

describe('Live room & real-time chat panel', () => {
  test('handles smart auto-scroll, unread pill, follow confirmation, offline, fullscreen, and zero-leak dispose', () => {
    const h = setupHarness(1280, 800);
    activeHarness = h;
    const intents: UiIntent[] = [];
    const store = createLiveStore({
      emitIntent: (i) => {
        intents.push(i);
        return { ok: true };
      },
    });
    const controls = createPlayerControlsStore();
    const overlay = createTsOverlayStore((i) => intents.push(i));

    const initialMessages = Array.from({ length: 30 }, (_, i) => makeMessage(i + 1));
    store.sync(
      makeProjection({
        mode: 'room',
        room: makeRoomDetail({ isFollowed: true, messages: initialMessages }),
      }),
    );

    let chatCtrl: VirtualListController | null = null;
    let inputCtrl: TextInputInstance | null = null;
    const widthSig = signal(1280);
    const heightSig = signal(800);

    activeApp = mountLimApp(
      (scope) =>
        LiveView(scope, {
          width: widthSig,
          height: heightSig,
          viewportHeight: heightSig,
          frame: () => makeFrame(widthSig(), heightSig()),
          safeTop: () => 0,
          safeRight: () => 0,
          safeBottom: () => 0,
          safeLeft: () => 0,
          dark: () => false,
          reduced: () => true,
          interactions: h.interactions,
          store,
          controls,
          overlay,
          onChatListController: (ctrl) => {
            chatCtrl = ctrl;
          },
          onChatInputController: (ctrl) => {
            inputCtrl = ctrl;
          },
        }),
      { viewport: 1, root: h.root },
    );
    flushAll();

    expect(chatCtrl).not.toBeNull();
    expect(inputCtrl).not.toBeNull();
    expect(store.autoScroll()).toBe(true);

    chatCtrl!.syncScrollOffset(0);
    flushAll();
    expect(store.autoScroll()).toBe(false);

    store.sync(
      makeProjection({
        mode: 'room',
        room: makeRoomDetail({
          isFollowed: true,
          messages: [...initialMessages, makeMessage(31), makeMessage(32)],
        }),
      }),
    );
    flushAll();
    expect(store.unreadCount()).toBe(2);
    const jumpBtns = h.findA11y(
      (s) => s.role === A11yRole.Button && s.label === '回到底部（2 条新消息）',
    );
    expect(jumpBtns.length).toBe(1);
    h.clickNode(jumpBtns[0]!);
    expect(store.autoScroll()).toBe(true);
    expect(store.unreadCount()).toBe(0);

    // Send danmaku via button when draft is populated
    store.setChatDraft('现场太棒了');
    flushAll();
    const sendBtns = h.findA11y((s) => s.role === A11yRole.Button && s.label === '发送');
    expect(sendBtns.length).toBe(1);
    h.clickNode(sendBtns[0]!);
    expect(intents).toContainEqual({ kind: 'liveAction', op: 'sendDanmaku', msg: '现场太棒了' });

    const unfollowBtns = h.findA11y((s) => s.role === A11yRole.Button && s.label === '已关注');
    expect(unfollowBtns.length).toBe(1);
    h.clickNode(unfollowBtns[0]!);
    expect(overlay.activeKind()).toBe('confirm');
    overlay.confirmActive();
    expect(intents).toContainEqual({
      kind: 'liveAction',
      op: 'followAnchor',
      mid: '42001',
      follow: false,
    });

    store.sync(
      makeProjection({ mode: 'room', room: makeRoomDetail({ isLive: false, liveStatus: 0 }) }),
    );
    flushAll();
    const authorBtns = h.findA11y((s) => s.role === A11yRole.Button && s.label === '前往主播空间');
    expect(authorBtns.length).toBe(1);
    h.clickNode(authorBtns[0]!);
    expect(intents).toContainEqual({ kind: 'liveAction', op: 'openAuthor', mid: '42001' });

    store.sync(
      makeProjection({ mode: 'room', fullscreen: true, room: makeRoomDetail({ isLive: true }) }),
    );
    flushAll();
    expect(h.findA11y((s) => s.label === '发送直播弹幕').length).toBe(0);

    widthSig(400);
    store.sync(
      makeProjection({ mode: 'room', fullscreen: false, room: makeRoomDetail({ isLive: true }) }),
    );
    flushAll();
    expect(getPrimaryScrollId()).not.toBeNull();

    activeApp.unmount();
    activeApp = null;
    flushAll();
    flushDeferredDisposals();
    expect(h.activeScrolls.size).toBe(0);
    expect(h.activeSprings.size).toBe(0);
    expect(h.activeElastics.size).toBe(0);
    expect(h.activeMediaBindings.size).toBe(0);
    expect(getPrimaryScrollId()).toBeNull();
    expect(h.findA11y(() => true).length).toBe(0);
  });

  test('chat panel renders guest login prompt when unauthenticated', () => {
    const h = setupHarness(416, 700);
    activeHarness = h;
    const intents: UiIntent[] = [];
    const store = createLiveStore({
      emitIntent: (i) => {
        intents.push(i);
        return { ok: true };
      },
    });
    const overlay = createTsOverlayStore((i) => intents.push(i));
    const room = makeRoomDetail({ authenticated: false, messages: [] });
    store.sync(makeProjection({ mode: 'room', room }));

    activeApp = mountLimApp(
      (scope) =>
        LiveChatPanel(scope, {
          room: () => store.room() ?? room,
          width: () => 416,
          height: () => 700,
          safeBottom: () => 0,
          primaryScroll: true,
          palette: () => LIGHT_PALETTE,
          interactions: h.interactions,
          reduced: () => true,
          store,
          overlay,
        }),
      { viewport: 1, root: h.root },
    );
    flushAll();

    const loginBtn = h.findA11y((s) => s.role === A11yRole.Button && s.label === '去登录');
    expect(loginBtn.length).toBe(1);
    h.clickNode(loginBtn[0]!);
    expect(intents).toContainEqual({ kind: 'liveAction', op: 'goLogin' });
  });

  test('w5fix_b12_live_fullscreen_split_drawer_shrinks_stage_width', () => {
    const h = setupHarness(1280, 800);
    activeHarness = h;
    const intents: UiIntent[] = [];
    const store = createLiveStore({
      emitIntent: (i) => {
        intents.push(i);
        return { ok: true };
      },
    });
    const controls = createPlayerControlsStore();
    const overlay = createTsOverlayStore((i) => intents.push(i));

    let lastStageWidth = 0;
    const gAny = globalThis as unknown as { __lim_stage_surface?: unknown };
    gAny.__lim_stage_surface = {
      bindStage(_nodes: unknown, _slots: unknown, spec: { stageRect: number[] }) {
        lastStageWidth = spec.stageRect[2] ?? 0;
        return { id: 1 };
      },
      updateStage(_id: number, spec: { stageRect: number[] }) {
        lastStageWidth = spec.stageRect[2] ?? 0;
      },
      unbindStage() {},
      bindDrag() {
        return 1;
      },
      unbindDrag() {},
    };

    try {
      store.sync(
        makeProjection({
          mode: 'room',
          fullscreen: true,
          room: makeRoomDetail({ isLive: true }),
          stage: {
            active: true,
            live: true,
            videoReady: true,
            paused: false,
            ended: false,
            loading: false,
            error: null,
            audioOnly: false,
            audioFocus: false,
            fullscreen: true,
            pip: false,
            pipSupported: false,
            locked: false,
            controlsVisible: true,
            drawerOpen: true,
            drawerSection: 'hub',
            boostActive: false,
            gesturesEnabled: true,
            title: 'Live',
            posterAsset: '',
            aspectRatio: 'fit',
            mirrorHorizontal: false,
            positionMs: 0,
            durationMs: 0,
            bufferedMs: 0,
            scrubMs: null,
            scrubThumbAsset: '',
            speed: 1,
            volume: 1,
            muted: false,
            canNext: false,
            canPrev: false,
            showDanmaku: true,
            danmakuEnabled: true,
            showSubtitles: false,
            subtitlesEnabled: false,
            sleepLabel: '',
            sleepEndOfTrack: false,
            loopA: null,
            loopB: null,
            loopCount: 0,
            chapters: [],
            autoNext: null,
            liveOnline: true,
            liveQuality: 10000,
            liveQualityLabel: '原画',
            liveQualities: [],
            liveLineIndex: 0,
            liveLines: [],
            liveNotice: null,
            coarse: false,
            reduced: true,
            safeTop: 0,
            safeRight: 0,
            safeBottom: 0,
            safeLeft: 0,
          },
        }),
      );
      activeApp = mountLimApp(
        (scope) =>
          LiveView(scope, {
            width: () => 1280,
            height: () => 800,
            viewportHeight: () => 800,
            frame: () => makeFrame(1280, 800),
            safeTop: () => 0,
            safeRight: () => 0,
            safeBottom: () => 0,
            safeLeft: () => 0,
            dark: () => false,
            reduced: () => true,
            interactions: h.interactions,
            store,
            controls,
            overlay,
          }),
        { viewport: 1, root: h.root },
      );
      flushAll();
      expect(lastStageWidth).toBe(920);
    } finally {
      gAny.__lim_stage_surface = undefined;
    }
  });

  test('w5fix_b19_live_chat_trim_at_200_cap_preserves_reading_anchor', () => {
    const h = setupHarness(416, 700);
    activeHarness = h;
    const intents: UiIntent[] = [];
    const store = createLiveStore({
      emitIntent: (i) => {
        intents.push(i);
        return { ok: true };
      },
    });
    const overlay = createTsOverlayStore((i) => intents.push(i));
    const initial200 = Array.from({ length: 200 }, (_, i) => makeMessage(i + 1));
    const room = makeRoomDetail({ messages: initial200 });
    store.sync(makeProjection({ mode: 'room', room }));

    let chatCtrl: VirtualListController | null = null;
    activeApp = mountLimApp(
      (scope) =>
        LiveChatPanel(scope, {
          room: () => store.room() ?? room,
          width: () => 416,
          height: () => 700,
          safeBottom: () => 0,
          primaryScroll: true,
          palette: () => LIGHT_PALETTE,
          interactions: h.interactions,
          reduced: () => true,
          store,
          overlay,
          onListController: (ctrl) => {
            chatCtrl = ctrl;
          },
        }),
      { viewport: 1, root: h.root },
    );
    flushAll();
    expect(chatCtrl).not.toBeNull();

    // User scrolls up to read earlier messages around offset 600 (autoScroll becomes false).
    chatCtrl!.scrollToOffset(600, false);
    chatCtrl!.syncScrollOffset(600);
    flushAll();
    expect(store.autoScroll()).toBe(false);

    // 5 new messages arrive at the 200-cap, evicting dm-1..dm-5 from the head.
    const shifted200 = Array.from({ length: 200 }, (_, i) => makeMessage(i + 6));
    store.sync(
      makeProjection({
        mode: 'room',
        room: makeRoomDetail({ messages: shifted200 }),
      }),
    );
    flushAll();

    // Scroll offset must be compensated downward by evicted head height so the reading anchor stays pinned.
    const sid = Array.from(h.activeScrolls)[0]!;
    const compensatedY = g.__lim_scroll!.offset(sid)[1];
    expect(compensatedY).toBeLessThan(600);
    expect(compensatedY).toBeGreaterThan(200);
  });

  test('keeps unique stable PlayerStageView across fullscreen toggle & 750dp resize, projects safeInsets to localSafeArea, and forwards openDrawer anchor', () => {
    const h = setupHarness(1280, 800);
    activeHarness = h;
    const intents: UiIntent[] = [];
    setTestUiIntentSink((intent) => intents.push(intent));
    const store = createLiveStore({
      emitIntent: (i) => {
        intents.push(i);
        return { ok: true };
      },
    });
    const controls = createPlayerControlsStore();
    const overlay = createTsOverlayStore((i) => intents.push(i));

    let bindCount = 0;
    let unbindCount = 0;
    const stageState: { rect: number[] | null } = { rect: null };
    const gAny = globalThis as unknown as { __lim_stage_surface?: unknown };
    gAny.__lim_stage_surface = {
      bindStage(_nodes: unknown, _slots: unknown, spec: { stageRect: number[] }) {
        bindCount++;
        stageState.rect = spec.stageRect;
        return { id: bindCount };
      },
      updateStage(_id: number, spec: { stageRect: number[] }) {
        stageState.rect = spec.stageRect;
      },
      unbindStage() {
        unbindCount++;
      },
      bindDrag() {
        return 1;
      },
      unbindDrag() {},
    };

    const makeLiveStage = (fullscreen: boolean, coarse: boolean) => ({
      active: true,
      live: true,
      videoReady: true,
      paused: false,
      ended: false,
      loading: false,
      error: null,
      audioOnly: false,
      audioFocus: false,
      fullscreen,
      pip: false,
      pipSupported: false,
      locked: false,
      controlsVisible: true,
      drawerOpen: false,
      drawerSection: '',
      boostActive: false,
      gesturesEnabled: true,
      title: '不插电现场 Live',
      posterAsset: '',
      aspectRatio: 'fit' as const,
      mirrorHorizontal: false,
      positionMs: 0,
      durationMs: 0,
      bufferedMs: 0,
      scrubMs: null,
      scrubThumbAsset: '',
      speed: 1,
      volume: 1,
      muted: false,
      canNext: false,
      canPrev: false,
      showDanmaku: true,
      danmakuEnabled: true,
      showSubtitles: false,
      subtitlesEnabled: false,
      sleepLabel: '',
      sleepEndOfTrack: false,
      loopA: null,
      loopB: null,
      loopCount: 0,
      chapters: [],
      autoNext: null,
      liveOnline: true,
      liveQuality: 10000,
      liveQualityLabel: '原画',
      liveQualities: [
        { id: 10000, label: '原画' },
        { id: 400, label: '蓝光' },
      ],
      liveLineIndex: 0,
      liveLines: ['线路 1', '线路 2'],
      liveNotice: null,
      coarse,
      reduced: true,
      safeTop: 0,
      safeRight: 0,
      safeBottom: 0,
      safeLeft: 0,
    });

    try {
      const safeInsets = { top: 44, right: 12, bottom: 34, left: 16 };
      const initialProj = makeProjection({
        mode: 'room',
        fullscreen: false,
        coarse: true,
        room: makeRoomDetail({ isLive: true }),
        stage: makeLiveStage(false, true),
      });
      const baseAddr: LivePageAddress = {
        ...makeAddress(initialProj, 1280, 800),
        // Intentionally zero legacy top/bottom to prove unified safeInsets is authoritative
        top: 0,
        bottom: 0,
        safeLeft: 0,
        safeRight: 0,
        safeInsets,
        coarse: true,
        chrome: { glassMode: 'blur', gpu: false },
      };
      const addr = signal<LivePageAddress>(baseAddr);
      let mountedPage: ReturnType<typeof mountLivePage> | null = null;

      activeApp = mountLimApp(
        (scope) => {
          mountedPage = mountLivePage(scope, {
            address: addr,
            dark: () => false,
            reduced: () => true,
            interactions: h.interactions,
            stores: { live: store, playerControls: controls, overlay },
          });
          return mountedPage.node;
        },
        { viewport: 1, root: h.root },
      );
      flushAll();

      // Mounted ONCE in wide mode; height excludes safeInsets.top (800 - 44 = 756)
      expect(bindCount).toBe(1);
      expect(unbindCount).toBe(0);
      expect(stageState.rect).toEqual([0, 0, 863, 756]);

      // Verify localSafeArea math for wide, narrow, and fullscreen
      const wideLayout = computeLiveRoomLayout(1280, 800, safeInsets.top, false);
      expect(computeLocalStageSafeArea(wideLayout.stageRect, 1280, 800, safeInsets)).toEqual({
        top: 0,
        left: 16,
        bottom: 34,
        right: 0,
      });
      const narrowLayout = computeLiveRoomLayout(390, 844, safeInsets.top, false);
      expect(computeLocalStageSafeArea(narrowLayout.stageRect, 390, 844, safeInsets)).toEqual({
        top: 0,
        left: 16,
        bottom: 0,
        right: 12,
      });
      const fullLayout = computeLiveRoomLayout(1280, 800, safeInsets.top, true);
      expect(computeLocalStageSafeArea(fullLayout.stageRect, 1280, 800, safeInsets)).toEqual({
        top: 44,
        left: 16,
        bottom: 34,
        right: 12,
      });

      // Toggle fullscreen -> true: PlayerStageView MUST NOT destroy/recreate!
      const fullProj = makeProjection({
        mode: 'room',
        fullscreen: true,
        coarse: true,
        room: makeRoomDetail({ isLive: true }),
        stage: makeLiveStage(true, true),
      });
      const fullAddr: LivePageAddress = {
        ...baseAddr,
        fullscreen: true,
        snapshot: { ...baseAddr.snapshot!, liveData: fullProj },
      };
      addr(fullAddr);
      mountedPage!.sync(fullAddr);
      flushAll();
      expect(bindCount).toBe(1);
      expect(unbindCount).toBe(0);
      expect(stageState.rect).toEqual([0, 0, 1280, 800]);

      // Resize across 750dp into narrow non-fullscreen (390x844): STILL unique stable stage!
      const narrowProj = makeProjection({
        mode: 'room',
        fullscreen: false,
        coarse: true,
        room: makeRoomDetail({ isLive: true }),
        stage: makeLiveStage(false, true),
      });
      const narrowAddr: LivePageAddress = {
        ...baseAddr,
        w: 390,
        h: 844,
        viewportHeight: 844,
        fullscreen: false,
        snapshot: { ...baseAddr.snapshot!, liveData: narrowProj, frame: makeFrame(390, 844) },
      };
      addr(narrowAddr);
      mountedPage!.sync(narrowAddr);
      flushAll();
      expect(bindCount).toBe(1);
      expect(unbindCount).toBe(0);
      expect(stageState.rect?.[2]).toBe(390);

      // Click live quality & line buttons on coarse narrow stage -> openDrawer MUST forward measured anchor tuple!
      const qualityBtns = h.findA11y(
        (s) => s.role === A11yRole.Button && s.label === '切换直播画质',
      );
      expect(qualityBtns.length).toBe(1);
      const eng = h.mock.core.engine;
      const spatial = eng.withSpatial.bind(eng);
      eng.withSpatial = (vp, cb) =>
        spatial(vp, (snap) =>
          cb({
            ...snap,
            worldRect: (node) =>
              node === qualityBtns[0]
                ? { x: 212.25, y: 202, width: 68, height: 44 }
                : { x: 140, y: 202, width: 70, height: 44 },
          }),
        );
      syncObservedLayouts(1, true);
      h.clickNode(qualityBtns[0]!);
      const qualityIntent = intents.find(
        (i) => i.kind === 'playerAction' && i.op === 'openDrawer' && i.section === 'quality',
      );
      expect(qualityIntent).toMatchObject({ anchor: [212.25, 202, 68, 44] });
      expect(
        qualityIntent &&
          qualityIntent.kind === 'playerAction' &&
          qualityIntent.op === 'openDrawer' &&
          Array.isArray(qualityIntent.anchor) &&
          qualityIntent.anchor.length === 4,
      ).toBe(true);

      const lineBtns = h.findA11y((s) => s.role === A11yRole.Button && s.label === '切换直播线路');
      expect(lineBtns.length).toBe(1);
      h.clickNode(lineBtns[0]!);
      const lineIntent = intents.find(
        (i) => i.kind === 'playerAction' && i.op === 'openDrawer' && i.section === 'line',
      );
      expect(lineIntent).toMatchObject({ anchor: [140, 202, 70, 44] });
      expect(
        lineIntent &&
          lineIntent.kind === 'playerAction' &&
          lineIntent.op === 'openDrawer' &&
          Array.isArray(lineIntent.anchor) &&
          lineIntent.anchor.length === 4,
      ).toBe(true);

      // Unmount releases the single bound stage cleanly
      activeApp.unmount();
      activeApp = null;
      flushAll();
      flushDeferredDisposals();
      expect(bindCount).toBe(1);
      expect(unbindCount).toBe(1);
    } finally {
      gAny.__lim_stage_surface = undefined;
    }
  });

  test('C2-02: LiveRoomView uses Taffy Grid in wide mode and paints Stage AFTER Chat rail with ClipScope.None in wide and narrow modes (zero reparenting)', () => {
    const h = setupHarness(1280, 800);
    activeHarness = h;
    const intents: UiIntent[] = [];
    const store = createLiveStore({
      emitIntent: (i) => {
        intents.push(i);
        return { ok: true };
      },
    });
    const controls = createPlayerControlsStore();
    const overlay = createTsOverlayStore((i) => intents.push(i));

    let bindCount = 0;
    let unbindCount = 0;
    let clipNode: NodeHandle | null = null;
    const gAny = globalThis as unknown as { __lim_stage_surface?: unknown };
    gAny.__lim_stage_surface = {
      bindStage(nodes: { clipNode: NodeHandle }) {
        bindCount += 1;
        clipNode = nodes.clipNode;
        return { id: bindCount };
      },
      updateStage() {},
      unbindStage() {
        unbindCount += 1;
        return true;
      },
      bindDrag() {
        return 1;
      },
      unbindDrag() {
        return true;
      },
    };

    try {
      const roomProj = makeProjection({
        mode: 'room',
        fullscreen: false,
        room: makeRoomDetail({ isLive: true }),
      });
      const wideAddr: LivePageAddress = {
        ...makeAddress(roomProj, 1138, 711),
        safeInsets: { top: 32, right: 0, bottom: 0, left: 0 },
      };
      const addr = signal<LivePageAddress>(wideAddr);
      let mountedPage: ReturnType<typeof mountLivePage> | null = null;
      activeApp = mountLimApp(
        (scope) => {
          mountedPage = mountLivePage(scope, {
            address: addr,
            dark: () => false,
            reduced: () => true,
            interactions: h.interactions,
            stores: { live: store, playerControls: controls, overlay },
          });
          return mountedPage.node;
        },
        { viewport: 1, root: h.root },
      );
      flushAll();

      expect(clipNode).not.toBeNull();
      const t = h.mock.core.taffy;
      const stageRoot = h.mock.core.engine.parent(clipNode!)!;
      const stageWrapper = h.mock.core.engine.parent(stageRoot)!;
      const mainContainer = h.mock.core.engine.parent(stageWrapper)!;
      const containerStyle = h.mock.getNodeStyle(mainContainer)!;
      const siblings = h.mock.core.engine.children(mainContainer);

      // Wide mode: Taffy Grid, Chat rail FIRST (col 2), Stage wrapper SECOND (col 1, ClipScope.None)
      expect(containerStyle.display).toBe(t.Display.Grid);
      expect(containerStyle.gridTemplateColumns?.length).toBe(2);
      expect(containerStyle.gridTemplateRows?.length).toBe(1);
      const stageIdx = siblings.indexOf(stageWrapper);
      expect(stageIdx).toBe(siblings.length - 1);
      expect(stageIdx).toBeGreaterThan(0);
      const chatWrapper = siblings[stageIdx - 1]!;
      expect(h.mock.getNodeStyle(chatWrapper)?.gridColumn?.start).toEqual({
        kind: 'line',
        value: 2,
      });
      expect(h.mock.getNodeStyle(stageWrapper)?.gridColumn?.start).toEqual({
        kind: 'line',
        value: 1,
      });
      expect(h.mock.getNodeVisual(stageWrapper)?.clip).toBe('None');

      // Narrow mode (390x844, safeTop = 44): Stage wrapper STILL after Chat rail, Grid rows 44 / stage / reading, ClipScope.None, ZERO reparenting
      const narrowAddr: LivePageAddress = {
        ...makeAddress(roomProj, 390, 844),
        safeInsets: { top: 44, right: 0, bottom: 34, left: 0 },
      };
      addr(narrowAddr);
      mountedPage!.sync(narrowAddr);
      flushAll();

      expect(bindCount).toBe(1);
      expect(unbindCount).toBe(0);
      const narrowSiblings = h.mock.core.engine.children(mainContainer);
      const narrowStageIdx = narrowSiblings.indexOf(stageWrapper);
      expect(narrowStageIdx).toBe(narrowSiblings.length - 1);
      expect(narrowStageIdx).toBeGreaterThan(0);
      const narrowStageStyle = h.mock.getNodeStyle(stageWrapper)!;
      const grid = h.mock.getNodeStyle(mainContainer)!;
      expect(grid.display).toBe(t.Display.Grid);
      expect(grid.gridTemplateRows).toEqual([
        t.TrackSizing.length(44),
        t.TrackSizing.length(219.375),
        t.TrackSizing.fr(1),
      ]);
      expect(narrowStageStyle.position).toBe(t.Position.Relative);
      expect(narrowStageStyle.gridRow?.start).toEqual(t.GridPlacement.line(2));
      const lower = h.mock.getNodeStyle(narrowSiblings[narrowStageIdx - 1]!)!;
      expect(lower.gridRow?.start).toEqual(t.GridPlacement.line(3));
      expect(lower.margin?.top).not.toEqual(t.LengthPercentageAuto.length(219.375));
      expect(h.mock.getNodeVisual(stageWrapper)?.clip).toBe('None');
    } finally {
      gAny.__lim_stage_surface = undefined;
    }
  });
});
