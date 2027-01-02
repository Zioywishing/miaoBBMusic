import { afterEach, describe, expect, test } from 'bun:test';
import {
  createSlot,
  flushAll,
  mountLimApp,
  signal,
  type MountedLimApp,
} from '@lim/signals-runtime';
import {
  HitMode,
  SlotKind,
  type LimCoreGlobal,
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
  type PointerDetail,
} from '@lim/signals-widgets';
import { createStrictMockLimCore } from '../../../lim/bindings/js/signals-runtime/tests/mockLimCore';
import type { DiscussionProjection } from '../../contracts/discussion';
import type { PlayerStageProjection } from '../../contracts/player';
import type { WatchProjection } from '../../contracts/watch';
import { observedLayoutCount, syncObservedLayouts } from '../../native/layoutMeasure';
import type { LimMediaImageGlobal } from '../../native/mediaImage';
import { resetMockTweens, stepMockTweens, type LimMotionGlobal } from '../../native/motion';
import {
  clearPrimaryScrolls,
  clearScrollOffsetObservers,
  dispatchScrollStateEvents,
  getPrimaryScrollId,
  type LimScrollGlobal,
  type ScrollAxis,
  type ScrollDerivedSource,
} from '../../native/scroll';
import { setTestUiIntentSink, type UiIntent } from '../../native/uiIntents';
import { createDiscussionStore } from '../../stores/discussion';
import { createTsOverlayStore } from '../../stores/overlay';
import { createPlayerControlsStore } from '../../stores/player/controls';
import { createWatchStore } from '../../stores/watch';
import { computeLocalStageSafeArea } from '../../features/playback/stageSafeArea';
import { formatFullPublishDate } from './infoHeader';
import { mountPlayerPage } from './index';
import {
  WATCH_RAIL_MEDIUM_WIDTH,
  WATCH_RAIL_WIDE_WIDTH,
  computeStickyCornerRadius,
  computeWatchLayout,
  mountVideoDetailPage,
  type WatchPageAddress,
} from './index';
import { WATCH_TAB_BAR_HEIGHT } from './readingTabs';

interface TestGlobals {
  __lim_core?: LimCoreGlobal | undefined;
  __lim_host_io?: LimHostIoGlobal | undefined;
  __lim_a11y?: LimA11yGlobal | undefined;
  __lim_scroll?: LimScrollGlobal | undefined;
  __lim_motion?: LimMotionGlobal | undefined;
  __lim_media_image?: LimMediaImageGlobal | undefined;
}
const g = globalThis as unknown as TestGlobals;

function pointerUp(): PointerDetail {
  return {
    pointerId: 1,
    device: 'mouse',
    phase: 'up',
    viewportPos: [100, 100],
    downPos: [100, 100],
    localPos: [8, 8],
    timestampSecs: 1,
    shift: false,
    secondary: false,
  };
}

interface Harness {
  readonly mock: ReturnType<typeof createStrictMockLimCore>;
  readonly root: NodeHandle;
  readonly interactions: InteractionRegistry;
  readonly a11yNodes: Map<NodeHandle, LimA11yNodeSpec>;
  readonly activeSlots: Set<SlotHandle>;
  readonly activeScrolls: Set<number>;
  readonly activeMedia: Set<number>;
  clickLabel(substring: string): NodeHandle;
  hasLabel(substring: string): boolean;
  assertZeroLeaks(): void;
  cleanup(): void;
}

function setupHarness(width = 1280, height = 800): Harness {
  const mock = createStrictMockLimCore();
  const activeSlots = new Set<SlotHandle>();
  const origCreate = mock.core.engine.createSlot.bind(mock.core.engine);
  const origDestroy = mock.core.engine.destroySlot.bind(mock.core.engine);
  (
    mock.core.engine as { createSlot: typeof origCreate; destroySlot: typeof origDestroy }
  ).createSlot = ((
    kind: Parameters<typeof origCreate>[0],
    initial: Parameters<typeof origCreate>[1],
  ) => {
    const h = origCreate(kind, initial as never);
    activeSlots.add(h);
    return h;
  }) as typeof origCreate;
  (
    mock.core.engine as { createSlot: typeof origCreate; destroySlot: typeof origDestroy }
  ).destroySlot = ((h: SlotHandle) => {
    activeSlots.delete(h);
    return origDestroy(h);
  }) as typeof origDestroy;

  g.__lim_core = mock.core;
  const root = mock.core.engine.createViewport(1, { width, height }, 2);
  const a11yNodes = new Map<NodeHandle, LimA11yNodeSpec>();
  const activeScrolls = new Set<number>();
  const activeMedia = new Set<number>();
  let nextScroll = 1;
  let nextSpring = 1;
  let nextElastic = 1;
  let nextMedia = 1;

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
    create() {
      const id = nextScroll++;
      activeScrolls.add(id);
      return id;
    },
    setBounds() {},
    scrollTo() {},
    animateTo() {},
    cancel() {},
    offset: () => [0, 0],
    destroy(id) {
      activeScrolls.delete(id);
    },
  };
  g.__lim_motion = {
    createSpring(slot, params) {
      mock.core.engine.setSlot(slot, params.initial ?? 0);
      return nextSpring++;
    },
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
    createElastic: () => nextElastic++,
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
    bind() {
      const id = nextMedia++;
      activeMedia.add(id);
      return { id, picture: mock.core.skia.recordPicture([]) as unknown as ReactivePictureHandle };
    },
    update(id) {
      return activeMedia.has(id);
    },
    unbind(id) {
      return activeMedia.delete(id);
    },
  };

  const interactions = new InteractionRegistry();
  const findByLabel = (substring: string): NodeHandle | undefined => {
    let fallback: NodeHandle | undefined;
    for (const [node, spec] of a11yNodes.entries()) {
      if (!mock.core.engine.containsNode(node)) continue;
      const lbl = spec.label ?? '';
      if (spec.role === A11yRole.Button && lbl === substring) return node;
      if (spec.role === A11yRole.Button && lbl.includes(substring) && fallback === undefined) {
        fallback = node;
      }
    }
    if (fallback !== undefined) return fallback;
    for (const [node, spec] of a11yNodes.entries()) {
      if (!mock.core.engine.containsNode(node)) continue;
      if ((spec.label ?? '').includes(substring)) return node;
    }
    return undefined;
  };

  return {
    mock,
    root,
    interactions,
    a11yNodes,
    activeSlots,
    activeScrolls,
    activeMedia,
    hasLabel: (sub) => findByLabel(sub) !== undefined,
    clickLabel(sub) {
      const node = findByLabel(sub);
      if (node === undefined) throw new Error(`Missing a11y label matching "${sub}"`);
      interactions.dispatchClick(node, pointerUp());
      flushAll();
      return node;
    },
    assertZeroLeaks() {
      flushAll();
      expect(mock.liveNodeCount()).toBe(1);
      expect(mock.core.engine.slotCount()).toBe(0);
      expect(activeSlots.size).toBe(0);
      expect(mock.livePictureCount()).toBe(0);
      expect(mock.liveReactiveCount()).toBe(0);
      expect(mock.liveEffectCount()).toBe(0);
      expect(activeScrolls.size).toBe(0);
      expect(getPrimaryScrollId()).toBeNull();
      expect(activeMedia.size).toBe(0);
      expect(observedLayoutCount()).toBe(0);
    },
    cleanup() {
      resetA11yRegistry();
      clearPrimaryScrolls();
      clearScrollOffsetObservers();
      resetMockTweens();
      setTestUiIntentSink(null);
      delete g.__lim_core;
      delete g.__lim_host_io;
      delete g.__lim_a11y;
      delete g.__lim_scroll;
      delete g.__lim_motion;
      delete g.__lim_media_image;
    },
  };
}

function sampleStage(overrides: Partial<PlayerStageProjection> = {}): PlayerStageProjection {
  return {
    active: true,
    live: false,
    videoReady: true,
    paused: false,
    ended: false,
    loading: false,
    error: null,
    audioOnly: false,
    audioFocus: false,
    fullscreen: false,
    pip: false,
    pipSupported: true,
    locked: false,
    controlsVisible: true,
    drawerOpen: false,
    drawerSplit: false,
    boostActive: false,
    gesturesEnabled: true,
    title: 'Sample Concert',
    posterAsset: 'm:1',
    aspectRatio: 'fit',
    mirrorHorizontal: false,
    positionMs: 15_000,
    durationMs: 240_000,
    bufferedMs: 60_000,
    scrubMs: null,
    scrubThumbAsset: '',
    scrubChapterTitle: '',
    speed: 1,
    volume: 1,
    muted: false,
    canNext: true,
    canPrev: false,
    showDanmaku: true,
    danmakuEnabled: true,
    showSubtitles: true,
    subtitlesEnabled: false,
    sleepLabel: '',
    sleepEndOfTrack: false,
    loopA: null,
    loopB: null,
    loopCount: 0,
    chapters: [],
    gestureHud: null,
    autoNext: null,
    liveOnline: false,
    liveQuality: 0,
    liveQualityLabel: '',
    liveQualities: [],
    liveLineIndex: 0,
    liveLines: [],
    liveNotice: null,
    coarse: false,
    reduced: false,
    safeTop: 0,
    safeRight: 0,
    safeBottom: 0,
    safeLeft: 0,
    ...overrides,
  };
}

function sampleDiscussion(overrides: Partial<DiscussionProjection> = {}): DiscussionProjection {
  return {
    frame: { x: 0, y: 0, width: 416, height: 740, top: 0, bottom: 0 },
    targetKey: '42:1',
    authenticated: true,
    showCommentBadges: true,
    sort: 'hot',
    total: 2,
    closed: false,
    commentsError: null,
    commentsMoreError: null,
    pinned: null,
    items: [
      {
        rpid: '9001',
        memberMid: '20001',
        memberName: 'Listener A',
        memberAvatarAsset: 'm:10',
        message: 'Great acoustic mix!',
        emotes: [],
        mentions: {},
        pictures: [],
        ctime: 1700000000,
        location: 'Shanghai',
        liked: false,
        likeCount: 12,
        upLiked: false,
        pinned: false,
        replyCount: 1,
        repliesPreview: [],
        canDelete: false,
      },
    ],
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

function sampleWatch(overrides: Partial<WatchProjection> = {}): WatchProjection {
  return {
    frame: { x: 0, y: 0, width: 1280, height: 800, top: 0, bottom: 0 },
    route: 'detail',
    authenticated: true,
    loading: false,
    pending: false,
    supplemented: true,
    attached: true,
    fullscreen: false,
    pip: false,
    coarse: false,
    loadFailure: null,
    errorState: null,
    stage: sampleStage(),
    detail: {
      videoId: 'BV1TEST00001',
      bvid: 'BV1TEST00001',
      aid: 42,
      partId: '1001',
      title: 'Live Acoustic Recording Session',
      description: 'Recorded live in Studio B.',
      coverAsset: 'm:1',
      authorMid: '10001',
      authorName: 'Studio Lab',
      authorAvatarAsset: 'm:2',
      authorFans: 18_500,
      isOwnVideo: false,
      isFollowingAuthor: false,
      isPgc: false,
      seasonId: '',
      episodeId: '',
      seasonType: 0,
      pgcOptedIn: false,
      pgcFollowStatus: 0,
      viewCount: 25_000,
      danmakuCount: 420,
      likeCount: 1_200,
      coinCount: 300,
      favoriteCount: 450,
      shareCount: 80,
      pubdateMs: 1_700_000_000_000,
      liked: false,
      coined: 0,
      saved: false,
      inWatchLater: false,
      isOffline: false,
      isPreview: false,
      canInteract: true,
      staff: [
        { mid: '10001', name: 'Studio Lab', role: 'UP', avatarAsset: 'm:2' },
        { mid: '10002', name: 'Mix Guest', role: '混音', avatarAsset: 'm:3' },
      ],
      tags: [
        { id: '1', name: '音乐现场' },
        { id: '2', name: '原声' },
      ],
      tagsFailed: false,
    },
    activeTab: 'comments',
    availableTabs: ['comments', 'queue', 'related', 'subtitles'],
    resumePrompt: {
      partIndex: 1,
      partNumber: 2,
      partCount: 2,
      positionMs: 65_000,
      samePart: false,
      playing: true,
    },
    aiSummary: {
      available: true,
      loading: false,
      failed: false,
      unsupported: false,
      summary: '整场录音解析',
      outlines: [
        {
          title: '开场调音',
          timestampSec: 42,
          points: [{ timestampSec: 75, content: '话筒摆位' }],
        },
      ],
    },
    discussion: sampleDiscussion(),
    tracks: {
      hasVideo: true,
      settingsStatus: 'ready',
      settingsError: '',
      catalogStatus: 'ready',
      catalogError: '',
      danmakuStatus: 'ready',
      danmakuError: '',
      chaptersStatus: 'ready',
      chaptersError: '',
      lyricsStatus: 'idle',
      lyricsError: '',
      primaryCueStatus: 'ready',
      primaryCueError: '',
      secondaryCueStatus: 'idle',
      secondaryCueError: '',
      needLoginForSubtitles: false,
      danmakuEnabled: true,
      subtitlesEnabled: true,
      chaptersEnabled: true,
      danmakuCount: 10,
      danmakuStyle: {
        top: true,
        bottom: true,
        scroll: true,
        preventOverlap: false,
        opacity: 1,
        area: 0.5,
        fontSize: 1,
        speed: 1,
      },
      primaryChoice: null,
      secondaryChoice: null,
      choices: [],
      offsetMs: 0,
      cues: [],
      chapters: [],
      localLyrics: null,
      editorBusy: false,
      editorNotice: '',
      editorError: '',
      editorRetryOp: null,
    },
    episodes: {
      activeList: 'parts',
      availableLists: ['chapters', 'season', 'parts', 'queue'],
      queueEnabled: true,
      playMode: 'order',
      autoNext: true,
      currentPartIndex: 0,
      currentQueueIndex: 0,
      parts: [
        { id: '1001', pageNumber: 1, title: 'Part One', durationMs: 120_000, active: true },
        { id: '1002', pageNumber: 2, title: 'Part Two', durationMs: 180_000, active: false },
      ],
      episodes: [
        {
          id: 'ep1',
          bvid: 'BV1EP1',
          aid: 11,
          cid: '1',
          title: '第一话',
          longTitle: '',
          badge: '会员',
          durationMs: 1400_000,
          coverAsset: 'm:4',
          active: true,
          disabled: false,
        },
      ],
      seasons: [
        { seasonId: '900', title: '第一季', active: true },
        { seasonId: '901', title: '第二季', active: false },
      ],
      sections: [
        { index: 0, title: '正片', count: 1, active: true },
        { index: 1, title: 'PV', count: 1, active: false },
      ],
      selectedSectionIndex: 0,
      chapters: [{ id: 'ch-0', title: 'Intro', fromMs: 10_000, toMs: 40_000, coverAsset: '' }],
      queueItems: [
        {
          index: 0,
          videoId: 'BV1TEST00001',
          partId: '1001',
          title: 'Queue A',
          authorName: 'Studio Lab',
          durationMs: 120_000,
          coverAsset: 'm:1',
          current: true,
        },
        {
          index: 1,
          videoId: 'BV1NEXT00002',
          partId: '2001',
          title: 'Queue B',
          authorName: 'Peer',
          durationMs: 90_000,
          coverAsset: 'm:5',
          current: false,
        },
      ],
    },
    related: {
      loading: false,
      failed: false,
      items: [
        {
          index: 0,
          videoId: 'BV1REL000001',
          aid: 99,
          title: 'Recommended Clip',
          authorName: 'Peer Channel',
          authorMid: '30003',
          coverAsset: 'm:6',
          durationMs: 150_000,
          viewCount: 9800,
          pubdateMs: 1_700_000_000_000,
          isFollowed: false,
          inWatchLater: false,
          isAuthorBlocked: false,
        },
      ],
    },
    showRelated: true,
    showSubtitles: true,
    showComments: true,
    showChapters: true,
    currentPositionMs: 15_000,
    initialScrollY: 0,
    scrollResetToken: 0,
    ...overrides,
  };
}

function makeAddress(proj: WatchProjection, w = 1280, h = 800): WatchPageAddress {
  return {
    route: proj.route,
    w,
    h,
    viewportHeight: h,
    dpr: 2,
    top: 0,
    bottom: 0,
    mini: 0,
    params: null,
    settings: null,
    systemDark: false,
    fullscreen: proj.fullscreen,
    reduced: true,
    loading: proj.loading,
    failed: false,
    generation: 'g1',
    loadFailure: proj.loadFailure,
    snapshot: {
      empty: false,
      hasGrid: false,
      next: false,
      pending: proj.pending,
      authenticated: proj.authenticated,
      userId: proj.authenticated ? '99999' : '',
      attached: proj.attached,
      watchData: proj,
    },
  };
}

describe('Watch responsive three-breakpoint geometry', () => {
  test('computes narrow (<=750), medium (750..1280 -> 368dp), wide (>=1280 -> 416dp), and fullscreen/pip', () => {
    const narrow = computeWatchLayout({
      width: 390,
      viewportHeight: 844,
      safeTop: 44,
      safeBottom: 34,
      fullscreen: false,
      pip: false,
    });
    expect(narrow.mode).toBe('narrow');
    expect(narrow.stageWidth).toBe(390);
    expect(narrow.stageHeight).toBe((390 * 9) / 16);
    expect(narrow.stageHeight).toBe(219.375);
    expect(narrow.stageHeight).toBeLessThanOrEqual((844 - 44) * 0.52);
    expect(narrow.stageRadius).toBe(0);
    expect(narrow.stageTopInset).toBe(44);
    expect(narrow.stageRect).toEqual({ x: 0, y: 44, width: 390, height: narrow.stageHeight });
    expect(narrow.readingMounted).toBe(true);
    // Narrow stage sits below the 44dp black safeTop bar, so localSafeArea.top MUST be 0 (zero double-safeTop!).
    expect(
      computeLocalStageSafeArea(narrow.stageRect, 390, 844, {
        top: 44,
        right: 0,
        bottom: 34,
        left: 0,
      }),
    ).toEqual({ top: 0, right: 0, bottom: 0, left: 0 });

    // Tall-capped narrow screen hits 52% ceiling
    const shortNarrow = computeWatchLayout({
      width: 750,
      viewportHeight: 500,
      safeTop: 0,
      safeBottom: 0,
      fullscreen: false,
      pip: false,
    });
    expect(shortNarrow.mode).toBe('narrow');
    expect(shortNarrow.stageHeight).toBe(Math.floor(500 * 0.52));

    // 0.4.0 medium wide (1138x711, safeTop=32 -> 770x679 stage at y=32, 368dp rail, matching Live/roomView.ts)
    const medium = computeWatchLayout({
      width: 1138,
      viewportHeight: 711,
      safeTop: 32,
      safeBottom: 0,
      fullscreen: false,
      pip: false,
    });
    expect(medium.mode).toBe('medium');
    expect(medium.railWidth).toBe(WATCH_RAIL_MEDIUM_WIDTH);
    expect(medium.readingWidth).toBe(368);
    expect(medium.stageWidth).toBe(770);
    expect(medium.stageHeight).toBe(679);
    expect(medium.stageRadius).toBe(0);
    expect(medium.stageTopInset).toBe(32);
    expect(medium.stageRect).toEqual({ x: 0, y: 32, width: 770, height: 679 });

    // 0.4.0 wide (1280x800, safeTop=24 -> 864x776 stage at y=24, 416dp rail)
    const wide = computeWatchLayout({
      width: 1280,
      viewportHeight: 800,
      safeTop: 24,
      safeBottom: 16,
      fullscreen: false,
      pip: false,
    });
    expect(wide.mode).toBe('wide');
    expect(wide.railWidth).toBe(WATCH_RAIL_WIDE_WIDTH);
    expect(wide.readingWidth).toBe(416);
    expect(wide.stageWidth).toBe(864);
    expect(wide.stageHeight).toBe(776);
    expect(wide.stageRadius).toBe(0);
    expect(wide.stageTopInset).toBe(24);
    expect(wide.stageRect).toEqual({ x: 0, y: 24, width: 864, height: 776 });

    const fs = computeWatchLayout({
      width: 1280,
      viewportHeight: 800,
      safeTop: 24,
      safeBottom: 20,
      fullscreen: true,
      pip: false,
    });
    expect(fs.mode).toBe('fullscreen');
    expect(fs.readingMounted).toBe(false);
    expect(fs.stageWidth).toBe(1280);
    expect(fs.stageHeight).toBe(800);
    expect(fs.stageRadius).toBe(0);

    const pip = computeWatchLayout({
      width: 390,
      viewportHeight: 844,
      safeTop: 44,
      safeBottom: 34,
      fullscreen: false,
      pip: true,
    });
    expect(pip.mode).toBe('fullscreen');
    expect(pip.readingMounted).toBe(false);
  });
});

describe('WatchStore domain logic and reset isolation', () => {
  test('emits typed watchAction intents, enforces coin cap, resets per-video and on account switch', () => {
    const intents: UiIntent[] = [];
    const overlay = createTsOverlayStore((i) => intents.push(i));
    const store = createWatchStore({ emitIntent: (i) => intents.push(i), overlay });
    store.sync(sampleWatch());

    store.toggleLike();
    store.coin(2, true);
    store.triple();
    store.openFavoritesPicker();
    store.toggleWatchLater();
    store.followAuthor(true);
    store.resumePlay(1, 65_000);
    store.seekChapter(42_000);
    store.selectPart('1002');
    store.selectEpisode('ep1');
    store.selectSeason('901');
    store.selectSection(1);
    store.queueMove(sampleWatch().episodes.queueItems[0]!, 1);
    store.openRelated(0);
    store.searchTag('原声');

    expect(intents).toContainEqual({ kind: 'watchAction', op: 'interact', action: 'like' });
    expect(intents).toContainEqual({
      kind: 'watchAction',
      op: 'interact',
      action: 'coin',
      multiply: 2,
      selectLike: true,
    });
    expect(intents).toContainEqual({
      kind: 'watchAction',
      op: 'interact',
      action: 'triple',
      multiply: 2,
      selectLike: true,
    });
    expect(intents).toContainEqual({ kind: 'watchAction', op: 'openFavoritesPicker' });
    expect(intents).toContainEqual({ kind: 'watchAction', op: 'toggleWatchLater' });
    expect(intents).toContainEqual({ kind: 'watchAction', op: 'followAuthor', follow: true });
    expect(intents).toContainEqual({
      kind: 'watchAction',
      op: 'resumePlay',
      partIndex: 1,
      positionMs: 65_000,
    });
    expect(intents).toContainEqual({ kind: 'watchAction', op: 'seekChapter', ms: 42_000 });
    expect(intents).toContainEqual({
      kind: 'watchAction',
      op: 'queueMove',
      index: 0,
      to: 1,
      videoId: 'BV1TEST00001',
      partId: '1001',
    });
    expect(intents).toContainEqual({ kind: 'go', route: 'search', params: { query: '原声' } });

    // Related feedMenu emits queryCardFacts + queueNext
    store.openRelatedCardMenu(sampleWatch().related.items[0]!, [10, 10, 44, 44]);
    expect(intents).toContainEqual({
      kind: 'watchAction',
      op: 'queryCardFacts',
      videoId: 'BV1REL000001',
    });
    overlay.selectMenu(0);
    expect(intents).toContainEqual({
      kind: 'watchAction',
      op: 'queueNext',
      videoId: 'BV1REL000001',
    });

    // Reset clears all state cleanly for account switch
    store.toggleInfoExpanded();
    store.setInlineDownloadOpen(true);
    expect(store.infoExpanded()).toBe(true);
    store.reset();
    expect(store.projection()).toBeNull();
    expect(store.infoExpanded()).toBe(false);
    expect(store.inlineDownloadOpen()).toBe(false);
    expect(store.inlineDownloadQuality()).toBe(80);
  });
});

describe('VideoDetail & Player mounted view integration', () => {
  let harness: Harness | null = null;
  let app: MountedLimApp | null = null;

  afterEach(() => {
    app?.unmount();
    app = null;
    harness?.cleanup();
    harness = null;
  });

  test('mounts wide layout, reuses CommentListPanel, interacts with AI summary/resume/coin/tabs, unmounts reading in fullscreen, and disposes with zero leaks', () => {
    harness = setupHarness(1280, 800);
    const intents: UiIntent[] = [];
    setTestUiIntentSink((i) => intents.push(i));

    const overlay = createTsOverlayStore((i) => intents.push(i));
    const watch = createWatchStore({ emitIntent: (i) => intents.push(i), overlay });
    const discussion = createDiscussionStore({
      emitIntent: (i) => {
        intents.push(i);
        return { ok: true };
      },
      overlay,
    });
    const playerControls = createPlayerControlsStore();
    const initial = sampleWatch();
    const addr = signal<WatchPageAddress>(makeAddress(initial, 1280, 800));
    let mountedRef: ReturnType<typeof mountVideoDetailPage> | null = null;

    app = mountLimApp(
      (scope) => {
        mountedRef = mountVideoDetailPage(scope, {
          address: addr,
          dark: () => false,
          reduced: () => true,
          interactions: harness!.interactions,
          stores: { watch, discussion, playerControls, overlay },
        });
        return mountedRef.node;
      },
      { viewport: 1, root: harness.root },
    );
    flushAll();

    // Comments tab is active by default and binds primaryScroll
    expect(getPrimaryScrollId()).not.toBeNull();
    expect(harness.hasLabel('点赞')).toBe(true);
    expect(harness.hasLabel('投币')).toBe(true);

    // Expand title -> AI summary -> click outline timestamp (42s -> 42000ms)
    harness.clickLabel('展开视频详情');
    expect(watch.infoExpanded()).toBe(true);
    harness.clickLabel('展开 AI 视频总结');
    harness.clickLabel('00:42');
    expect(intents).toContainEqual({ kind: 'watchAction', op: 'seekChapter', ms: 42_000 });

    // Coin popover opens confirm -> emits coin intent
    harness.clickLabel('投币');
    expect(overlay.activeKind()).toBe('menu');
    overlay.selectMenu(0);
    expect(overlay.activeKind()).toBe('confirm');
    overlay.confirmActive();
    expect(intents).toContainEqual({
      kind: 'watchAction',
      op: 'interact',
      action: 'coin',
      multiply: 1,
      selectLike: false,
    });

    // Resume banner Continue click
    harness.clickLabel('继续播放');
    expect(intents).toContainEqual({
      kind: 'watchAction',
      op: 'resumePlay',
      partIndex: 1,
      positionMs: 65_000,
    });

    // Switch into nested comment thread via DiscussionStore reuse
    const threadProj = sampleWatch({
      discussion: sampleDiscussion({
        thread: {
          rootRpid: '9001',
          root: sampleDiscussion().items[0]!,
          items: [],
          total: 1,
          loading: false,
          hasMore: false,
          error: null,
          highlightRpid: '',
        },
      }),
    });
    const threadAddr = makeAddress(threadProj, 1280, 800);
    addr(threadAddr);
    mountedRef!.sync(threadAddr);
    flushAll();
    harness.clickLabel('返回评论列表');
    expect(intents).toContainEqual({ kind: 'discussionAction', op: 'closeThread' });

    const mainAddr = makeAddress(initial, 1280, 800);
    addr(mainAddr);
    mountedRef!.sync(mainAddr);
    flushAll();

    // Switch tabs: queue (parts + queue reorder) -> related -> subtitles
    watch.selectTab('queue');
    flushAll();
    expect(getPrimaryScrollId()).not.toBeNull();
    harness.clickLabel('P2 Part Two');
    expect(intents).toContainEqual({ kind: 'watchAction', op: 'selectPart', partId: '1002' });

    watch.selectEpisodeListTab('queue');
    flushAll();
    harness.clickLabel('排序');
    harness.clickLabel('下移队列项');
    expect(intents).toContainEqual({
      kind: 'watchAction',
      op: 'queueMove',
      index: 0,
      to: 1,
      videoId: 'BV1TEST00001',
      partId: '1001',
    });

    watch.selectTab('related');
    flushAll();
    expect(getPrimaryScrollId()).not.toBeNull();

    watch.selectTab('subtitles');
    flushAll();
    expect(getPrimaryScrollId()).not.toBeNull();

    // Enter fullscreen: reading panel unmounts completely and primaryScroll clears
    const fsProj = sampleWatch({ fullscreen: true });
    const fsAddr = makeAddress(fsProj, 1280, 800);
    addr(fsAddr);
    mountedRef!.sync(fsAddr);
    flushAll();
    expect(harness.hasLabel('点赞')).toBe(false);
    expect(getPrimaryScrollId()).toBeNull();

    // Unmount checks: zero leaks across nodes, slots, pictures, reactives, effects, scrolls, media, layout observers
    app.unmount();
    app = null;
    harness.assertZeroLeaks();
  });

  test('mountPlayerPage delegates cleanly and renders classroom/region/network error states', () => {
    harness = setupHarness(390, 844);
    const intents: UiIntent[] = [];
    setTestUiIntentSink((i) => intents.push(i));

    const overlay = createTsOverlayStore((i) => intents.push(i));
    const watch = createWatchStore({ emitIntent: (i) => intents.push(i), overlay });
    const discussion = createDiscussionStore({
      emitIntent: (i) => {
        intents.push(i);
        return { ok: true };
      },
      overlay,
    });
    const playerControls = createPlayerControlsStore();
    const errProj = sampleWatch({
      route: 'player',
      detail: null,
      errorState: { kind: 'classroom', retryable: false },
      loadFailure: { phase: 'initial', message: 'PLAYBACK_CHEESE_UNSUPPORTED', retryable: false },
    });
    const addr = signal<WatchPageAddress>(makeAddress(errProj, 390, 844));
    let mountedRef: ReturnType<typeof mountPlayerPage> | null = null;

    app = mountLimApp(
      (scope) => {
        mountedRef = mountPlayerPage(scope, {
          address: addr,
          dark: () => true,
          reduced: () => true,
          interactions: harness!.interactions,
          stores: { watch, discussion, playerControls, overlay },
        });
        return mountedRef.node;
      },
      { viewport: 1, root: harness.root },
    );
    flushAll();

    harness.clickLabel('返回上一页');
    expect(intents).toContainEqual({ kind: 'back' });

    // Switch to retryable network error
    const netProj = sampleWatch({
      route: 'player',
      detail: null,
      errorState: { kind: 'network', retryable: true },
      loadFailure: { phase: 'initial', message: 'timeout', retryable: true },
    });
    const netAddr = makeAddress(netProj, 390, 844);
    addr(netAddr);
    mountedRef!.sync(netAddr);
    flushAll();

    harness.clickLabel('重试');
    expect(intents).toContainEqual({ kind: 'watchAction', op: 'retryDetail' });

    // Narrow related failure renders RetryState and emits retryRelated
    const relFailProj = sampleWatch({
      activeTab: 'related',
      related: { loading: false, failed: true, items: [] },
    });
    const relFailAddr = makeAddress(relFailProj, 390, 844);
    addr(relFailAddr);
    mountedRef!.sync(relFailAddr);
    flushAll();
    harness.clickLabel('重试');
    expect(intents).toContainEqual({ kind: 'watchAction', op: 'retryRelated' });

    app.unmount();
    app = null;
    harness.assertZeroLeaks();
  });

  test('w5fix_b09_wide_independent_scroll_and_narrow_collapsible_header', () => {
    // 1. Wide layout (1280x800): stage must stay fixed outside the info ScrollView so scrolling
    //    WatchInfoHeader never scrolls the video stage off-screen.
    harness = setupHarness(1280, 800);
    const intents: UiIntent[] = [];
    setTestUiIntentSink((i) => intents.push(i));

    const overlay = createTsOverlayStore((i) => intents.push(i));
    const watch = createWatchStore({ emitIntent: (i) => intents.push(i), overlay });
    const discussion = createDiscussionStore({
      emitIntent: (i) => {
        intents.push(i);
        return { ok: true };
      },
      overlay,
    });
    const playerControls = createPlayerControlsStore();

    const wideScrollNodes: NodeHandle[] = [];
    const origScroll = g.__lim_scroll!;
    g.__lim_scroll = {
      ...origScroll,
      create(slot, cfg) {
        if (cfg?.node) wideScrollNodes.push(cfg.node);
        return origScroll.create(slot, cfg);
      },
    };
    let boundClipNode: NodeHandle | null = null;
    const gAny = globalThis as unknown as { __lim_stage_surface?: unknown };
    gAny.__lim_stage_surface = {
      bindStage(nodes: { clipNode: NodeHandle }) {
        boundClipNode = nodes.clipNode;
        return { id: 1 };
      },
      updateStage() {},
      unbindStage() {},
      bindTimeline() {
        return { id: 1 };
      },
      updateTimeline() {},
      unbindTimeline() {},
    };

    try {
      const addr = signal<WatchPageAddress>(makeAddress(sampleWatch(), 1280, 800));
      app = mountLimApp(
        (scope) =>
          mountVideoDetailPage(scope, {
            address: addr,
            dark: () => false,
            reduced: () => true,
            interactions: harness!.interactions,
            stores: { watch, discussion, playerControls, overlay },
          }).node,
        { viewport: 1, root: harness.root },
      );
      flushAll();
      expect(boundClipNode).not.toBeNull();
      // Walk ancestors of stage clipNode: it must NOT be a descendant of any ScrollView node!
      const isDescendant = (parent: NodeHandle, target: NodeHandle): boolean => {
        const children = harness!.mock.core.engine.children(parent);
        for (const ch of children) {
          if (ch === target || isDescendant(ch, target)) return true;
        }
        return false;
      };
      const stageInsideScroll = wideScrollNodes.some((sn) => isDescendant(sn, boundClipNode!));
      expect(stageInsideScroll).toBe(false);
    } finally {
      gAny.__lim_stage_surface = undefined;
      if (app !== null) {
        app.unmount();
        app = null;
      }
    }

    // 2. Narrow layout (390x844): single primary ScrollView contains WatchInfoHeader + continuous
    //    surface Sheet (`SelfRRect` dynamic `16 -> 0` top corners) + sticky 44dp tab bar (`bindStickyTransform`, `zIndex: 2`)
    //    + embedded tab list with ZERO Taffy layout mutations during scroll and external composer bar outside ScrollView.
    harness.cleanup();
    harness = setupHarness(390, 844);
    const scrollOffsets = new Map<number, readonly [number, number]>();
    const stickyBindings = new Map<
      number,
      { id: number; slot: SlotHandle<'matrix'>; axis: ScrollAxis; threshold: number }
    >();
    const rampBindings = new Map<
      number,
      {
        id: number;
        slot: SlotHandle<'scalar'>;
        source: ScrollDerivedSource;
        from: number;
        to: number;
        start: number;
        end: number;
      }
    >();
    let nextDerivedBid = 1;
    const syncDerivedFor = (id: number): void => {
      const off = scrollOffsets.get(id) ?? [0, 0];
      for (const b of stickyBindings.values()) {
        if (b.id !== id) continue;
        const shift = Math.max(0, (b.axis === 'x' ? off[0] : off[1]) - b.threshold);
        harness!.mock.core.engine.setSlot(
          b.slot,
          b.axis === 'x' ? [1, 0, shift, 0, 1, 0, 0, 0, 1] : [1, 0, 0, 0, 1, shift, 0, 0, 1],
        );
      }
      for (const r of rampBindings.values()) {
        if (r.id !== id) continue;
        const v = r.source === 'x' ? off[0] : off[1];
        const span = r.end - r.start;
        const t =
          Math.abs(span) <= 1e-6
            ? v >= r.end
              ? 1
              : 0
            : Math.max(0, Math.min(1, (v - r.start) / span));
        harness!.mock.core.engine.setSlot(r.slot, r.from + (r.to - r.from) * t);
      }
    };
    const verticalScrollIds: number[] = [];
    const origScroll2 = g.__lim_scroll!;
    g.__lim_scroll = {
      ...origScroll2,
      create(slot, cfg) {
        const id = origScroll2.create(slot, cfg);
        if ((cfg?.axes ?? 'vertical') !== 'horizontal') {
          verticalScrollIds.push(id);
        }
        return id;
      },
      scrollTo(id, off) {
        scrollOffsets.set(id, off);
        syncDerivedFor(id);
      },
      offset: (id) => scrollOffsets.get(id) ?? [0, 0],
      bindStickyTransform(id, slot, axis, threshold) {
        const bid = nextDerivedBid++;
        stickyBindings.set(bid, { id, slot, axis, threshold });
        syncDerivedFor(id);
        return bid;
      },
      updateStickyTransform(id, bid, threshold) {
        const rec = stickyBindings.get(bid);
        if (rec && rec.id === id) {
          rec.threshold = threshold;
          syncDerivedFor(id);
        }
      },
      bindScrollRamp(id, slot, source, from, to, start, end) {
        const bid = nextDerivedBid++;
        rampBindings.set(bid, { id, slot, source, from, to, start, end });
        syncDerivedFor(id);
        return bid;
      },
      updateScrollRamp(id, bid, from, to, start, end) {
        const rec = rampBindings.get(bid);
        if (rec && rec.id === id) {
          rec.from = from;
          rec.to = to;
          rec.start = start;
          rec.end = end;
          syncDerivedFor(id);
        }
      },
      unbindDerived(_id, bid) {
        stickyBindings.delete(bid);
        rampBindings.delete(bid);
      },
    };
    const narrowAddr = signal<WatchPageAddress>(makeAddress(sampleWatch(), 390, 844));
    app = mountLimApp(
      (scope) =>
        mountVideoDetailPage(scope, {
          address: narrowAddr,
          dark: () => false,
          reduced: () => true,
          interactions: harness!.interactions,
          stores: { watch, discussion, playerControls, overlay },
        }).node,
      { viewport: 1, root: harness.root },
    );
    flushAll();

    const primaryId = getPrimaryScrollId();
    expect(primaryId).not.toBeNull();
    // Single primary vertical ScrollView for the entire reading flow (zero nested vertical ScrollView for comments)
    expect(verticalScrollIds).toEqual([primaryId!]);

    const snapshotStyles = (): string =>
      JSON.stringify(
        Array.from(harness!.mock.setStyleCalls.keys()).map((n) => harness!.mock.getNodeStyle(n)),
      );
    const beforeStyles = snapshotStyles();
    const walk = (n: NodeHandle): NodeHandle[] => {
      const out: NodeHandle[] = [n];
      for (const c of harness!.mock.core.engine.children(n)) out.push(...walk(c));
      return out;
    };
    const sheetNode = walk(harness!.root).find((n) => {
      const sh = harness!.mock.getNodeVisual(n)?.shape;
      return sh?.kind === 'SelfRRect' && 'radii' in sh;
    });
    expect(sheetNode).toBeDefined();
    const sheetVisual = harness!.mock.getNodeVisual(sheetNode!)!;
    const cornerRadiusSlot =
      sheetVisual.shape?.kind === 'SelfRRect' && 'radii' in sheetVisual.shape
        ? (sheetVisual.shape.radii[0] as SlotHandle<'scalar'>)
        : undefined;
    expect(cornerRadiusSlot).toBeDefined();
    expect(harness!.mock.core.engine.getSlot(cornerRadiusSlot!)).toBe(20);

    const stickyBarNode = walk(harness!.root).find((n) => {
      const v = harness!.mock.getNodeVisual(n);
      return v?.zIndex === 2 && v.transform !== undefined;
    });
    expect(stickyBarNode).toBeDefined();
    const stickySlot = harness!.mock.getNodeVisual(stickyBarNode!)!
      .transform as SlotHandle<'matrix'>;
    expect(harness!.mock.core.engine.getSlot(stickySlot)[5]).toBe(0);

    // Mid-fold (final 20dp of 100dp header -> y=90): corner radius ramps smoothly 20dp -> 10dp, sticky bar still at 0
    scrollOffsets.set(primaryId!, [0, 90]);
    syncDerivedFor(primaryId!);
    dispatchScrollStateEvents([
      {
        id: primaryId!,
        offset: [0, 90],
        targetOffset: [0, 90],
        viewport: [390, 500],
        content: [390, 1800],
        maxOffset: [0, 1300],
        reason: 'drag',
        active: false,
        settled: true,
      },
    ]);
    flushAll();
    expect(snapshotStyles()).toBe(beforeStyles);
    expect(harness!.mock.core.engine.getSlot(cornerRadiusSlot!)).toBe(10);
    expect(harness!.mock.core.engine.getSlot(stickySlot)[5]).toBe(0);

    // Folded past header (y=240 > H=100): corner radius collapses to 0dp, sticky bar pins at +140dp, ZERO layout mutations
    scrollOffsets.set(primaryId!, [0, 240]);
    syncDerivedFor(primaryId!);
    dispatchScrollStateEvents([
      {
        id: primaryId!,
        offset: [0, 240],
        targetOffset: [0, 240],
        viewport: [390, 500],
        content: [390, 1800],
        maxOffset: [0, 1300],
        reason: 'drag',
        active: false,
        settled: true,
      },
    ]);
    flushAll();
    expect(snapshotStyles()).toBe(beforeStyles);
    expect(harness!.mock.core.engine.getSlot(cornerRadiusSlot!)).toBe(0);
    expect(harness!.mock.core.engine.getSlot(stickySlot)[5]).toBe(140);

    app.unmount();
    app = null;
    harness.assertZeroLeaks();
  });

  test('w5fix_b10_reading_tab_preserves_scroll_offset_per_video', () => {
    harness = setupHarness(1280, 800);
    const intents: UiIntent[] = [];
    setTestUiIntentSink((i) => intents.push(i));

    const overlay = createTsOverlayStore((i) => intents.push(i));
    const watch = createWatchStore({ emitIntent: (i) => intents.push(i), overlay });
    const discussion = createDiscussionStore({
      emitIntent: (i) => {
        intents.push(i);
        return { ok: true };
      },
      overlay,
    });
    const playerControls = createPlayerControlsStore();

    const createdInitialOffsets: Array<readonly [number, number]> = [];
    const scrollToCalls: Array<readonly [number, number]> = [];
    const origScroll = g.__lim_scroll!;
    g.__lim_scroll = {
      ...origScroll,
      create(slot, cfg) {
        createdInitialOffsets.push(cfg?.initialOffset ?? [0, 0]);
        return origScroll.create(slot, cfg);
      },
      scrollTo(_id, off) {
        scrollToCalls.push(off);
      },
    };

    const manyRelated = Array.from({ length: 24 }, (_, idx) => ({
      index: idx,
      videoId: `BV1REL000${String(idx).padStart(3, '0')}`,
      aid: 100 + idx,
      title: `Related Clip ${idx}`,
      authorName: 'Peer Channel',
      authorMid: '30003',
      coverAsset: 'm:6',
      durationMs: 150_000,
      viewCount: 9800,
      pubdateMs: 1_700_000_000_000,
      isFollowed: false,
      inWatchLater: false,
      isAuthorBlocked: false,
    }));

    const proj = sampleWatch({
      activeTab: 'related',
      related: { loading: false, failed: false, items: manyRelated },
    });
    const addr = signal<WatchPageAddress>(makeAddress(proj, 1280, 800));
    let mountedRef: ReturnType<typeof mountVideoDetailPage> | null = null;

    app = mountLimApp(
      (scope) => {
        mountedRef = mountVideoDetailPage(scope, {
          address: addr,
          dark: () => false,
          reduced: () => true,
          interactions: harness!.interactions,
          stores: { watch, discussion, playerControls, overlay },
        });
        return mountedRef.node;
      },
      { viewport: 1, root: harness.root },
    );
    flushAll();

    const relScrollId = getPrimaryScrollId();
    expect(relScrollId).not.toBeNull();
    const { dispatchScrollStateEvents } =
      require('../../native/scroll') as typeof import('../../native/scroll');
    dispatchScrollStateEvents([
      {
        id: relScrollId!,
        offset: [0, 320],
        targetOffset: [0, 320],
        viewport: [416, 700],
        content: [416, 2400],
        maxOffset: [0, 1700],
        reason: 'wheel',
        active: false,
        settled: true,
      },
    ]);
    flushAll();

    // Switch away to queue and back to related: scroll offset 320 must be restored.
    watch.selectTab('queue');
    flushAll();
    const beforeReturnCreateCount = createdInitialOffsets.length;
    const beforeReturnScrollCount = scrollToCalls.length;
    watch.selectTab('related');
    flushAll();

    const restoredByCreate = createdInitialOffsets
      .slice(beforeReturnCreateCount)
      .some((o) => Math.abs(o[1] - 320) < 1);
    const restoredByScrollTo = scrollToCalls
      .slice(beforeReturnScrollCount)
      .some((o) => Math.abs(o[1] - 320) < 1);
    expect(restoredByCreate || restoredByScrollTo).toBe(true);

    app.unmount();
    app = null;
    harness.assertZeroLeaks();
  });

  test('w5fix_b11_leaving_video_silently_clears_comment_draft', () => {
    harness = setupHarness(1280, 800);
    const intents: UiIntent[] = [];
    setTestUiIntentSink((i) => intents.push(i));

    const overlay = createTsOverlayStore((i) => intents.push(i));
    const watch = createWatchStore({ emitIntent: (i) => intents.push(i), overlay });
    const discussion = createDiscussionStore({
      emitIntent: (i) => {
        intents.push(i);
        return { ok: true };
      },
      overlay,
    });
    const playerControls = createPlayerControlsStore();

    const projA = sampleWatch({
      detail: { ...sampleWatch().detail!, videoId: 'BV1VIDEO_A' },
      discussion: sampleDiscussion({ targetKey: 'video:BV1VIDEO_A' }),
    });
    const addr = signal<WatchPageAddress>(makeAddress(projA, 1280, 800));
    let mountedRef: ReturnType<typeof mountVideoDetailPage> | null = null;

    app = mountLimApp(
      (scope) => {
        mountedRef = mountVideoDetailPage(scope, {
          address: addr,
          dark: () => false,
          reduced: () => true,
          interactions: harness!.interactions,
          stores: { watch, discussion, playerControls, overlay },
        });
        return mountedRef.node;
      },
      { viewport: 1, root: harness.root },
    );
    flushAll();

    discussion.setDraft('video:BV1VIDEO_A', 'unsent top draft');
    discussion.setDraft('video:BV1VIDEO_A:r:9001', 'unsent reply draft');
    expect(discussion.getDraft('video:BV1VIDEO_A')).toBe('unsent top draft');

    // Switching to another video must silently clear the previous video's drafts.
    const projB = sampleWatch({
      detail: { ...sampleWatch().detail!, videoId: 'BV1VIDEO_B' },
      discussion: sampleDiscussion({ targetKey: 'video:BV1VIDEO_B' }),
    });
    const addrB = makeAddress(projB, 1280, 800);
    addr(addrB);
    mountedRef!.sync(addrB);
    flushAll();

    expect(discussion.getDraft('video:BV1VIDEO_A')).toBe('');
    expect(discussion.getDraft('video:BV1VIDEO_A:r:9001')).toBe('');

    // Leaving VideoDetail (unmount) must also silently clear current video's draft.
    discussion.setDraft('video:BV1VIDEO_B', 'leaving page draft');
    app.unmount();
    app = null;
    expect(discussion.getDraft('video:BV1VIDEO_B')).toBe('');
    harness.assertZeroLeaks();
  });

  test('w5fix_b12_fullscreen_split_drawer_shrinks_stage_width', () => {
    harness = setupHarness(1280, 800);
    const intents: UiIntent[] = [];
    setTestUiIntentSink((i) => intents.push(i));

    const overlay = createTsOverlayStore((i) => intents.push(i));
    const watch = createWatchStore({ emitIntent: (i) => intents.push(i), overlay });
    const discussion = createDiscussionStore({
      emitIntent: (i) => {
        intents.push(i);
        return { ok: true };
      },
      overlay,
    });
    const playerControls = createPlayerControlsStore();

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
      bindTimeline() {
        return { id: 1 };
      },
      updateTimeline() {},
      unbindTimeline() {},
    };

    try {
      const splitFs = sampleWatch({
        fullscreen: true,
        stage: { ...sampleStage(), fullscreen: true, drawerOpen: true, drawerSplit: true },
      });
      const addr = signal<WatchPageAddress>(makeAddress(splitFs, 1280, 800));
      app = mountLimApp(
        (scope) =>
          mountVideoDetailPage(scope, {
            address: addr,
            dark: () => false,
            reduced: () => true,
            interactions: harness!.interactions,
            stores: { watch, discussion, playerControls, overlay },
          }).node,
        { viewport: 1, root: harness.root },
      );
      flushAll();
      // Fullscreen split drawer occupies 360dp on the right; stage must shrink to 1280 - 360 = 920dp.
      expect(lastStageWidth).toBe(920);
    } finally {
      gAny.__lim_stage_surface = undefined;
      if (app !== null) {
        app.unmount();
        app = null;
      }
      harness.assertZeroLeaks();
    }
  });

  test('maintains UNIQUE STABLE PlayerStageView identity across fullscreen toggle and narrow/wide breakpoint resize, and enforces 0.4.0 infoHeader/readingTabs parity', () => {
    expect(formatFullPublishDate(1_700_000_000_000)).toMatch(/^\d{4}-\d{2}-\d{2}$/);

    harness = setupHarness(1280, 800);
    const intents: UiIntent[] = [];
    setTestUiIntentSink((i) => intents.push(i));

    const overlay = createTsOverlayStore((i) => intents.push(i));
    const watch = createWatchStore({ emitIntent: (i) => intents.push(i), overlay });
    const discussion = createDiscussionStore({
      emitIntent: (i) => {
        intents.push(i);
        return { ok: true };
      },
      overlay,
    });
    const playerControls = createPlayerControlsStore();

    let bindCount = 0;
    let unbindCount = 0;
    let lastStageRect: readonly number[] = [];
    const gAny = globalThis as unknown as { __lim_stage_surface?: unknown };
    gAny.__lim_stage_surface = {
      bindStage(_nodes: unknown, _slots: unknown, spec: { stageRect: number[] }) {
        bindCount += 1;
        lastStageRect = spec.stageRect;
        return { id: bindCount };
      },
      updateStage(_id: number, spec: { stageRect: number[] }) {
        lastStageRect = spec.stageRect;
      },
      unbindStage() {
        unbindCount += 1;
        return true;
      },
      bindTimeline() {
        return { id: 1 };
      },
      updateTimeline() {},
      unbindTimeline() {
        return true;
      },
    };

    try {
      const base = sampleWatch();
      const wideAddr: WatchPageAddress = {
        ...makeAddress(base, 1280, 800),
        bottom: 92, // composite chrome bottom (should NOT override raw safeInsets.bottom)
        safeInsets: { top: 24, right: 0, bottom: 16, left: 0 },
      };
      const addr = signal<WatchPageAddress>(wideAddr);
      let mountedRef: ReturnType<typeof mountVideoDetailPage> | null = null;

      app = mountLimApp(
        (scope) => {
          mountedRef = mountVideoDetailPage(scope, {
            address: addr,
            dark: () => false,
            reduced: () => true,
            interactions: harness!.interactions,
            stores: { watch, discussion, playerControls, overlay },
          });
          return mountedRef.node;
        },
        { viewport: 1, root: harness.root },
      );
      flushAll();

      // Wide 1280x800 with safeTop=24: stage reserves safeTop -> 864x776, single bindStage!
      expect(bindCount).toBe(1);
      expect(unbindCount).toBe(0);
      expect(lastStageRect).toEqual([0, 0, 864, 776]);

      // Exact 4 borderless action items: 点赞 / 投币 / 收藏 / ... (NO standalone 稍后再看 button!)
      expect(harness.hasLabel('点赞')).toBe(true);
      expect(harness.hasLabel('投币')).toBe(true);
      expect(harness.hasLabel('收藏')).toBe(true);
      expect(harness.hasLabel('更多视频操作')).toBe(true);
      expect(harness.hasLabel('加入稍后再看')).toBe(false);

      // Watch-later lives inside `...` menu!
      harness.clickLabel('更多视频操作');
      const activeMenu = overlay.active();
      expect(activeMenu?.kind).toBe('menu');
      const menuItems = activeMenu?.kind === 'menu' ? activeMenu.items : [];
      expect(menuItems.some((m) => m.label.includes('稍后再看'))).toBe(true);
      overlay.dismiss();
      flushAll();

      // Comments tab has right-aligned sort dropdown (`评论排序：最热`) -> switches sort to `time`.
      harness.clickLabel('评论排序：最热');
      expect(overlay.activeKind()).toBe('menu');
      overlay.selectMenu(1);
      expect(intents).toContainEqual({ kind: 'discussionAction', op: 'setSort', sort: 'time' });

      // Related tab shows `自动连播` switch on tab bar.
      watch.selectTab('related');
      flushAll();
      expect(harness.hasLabel('自动连播')).toBe(true);

      // Toggle fullscreen ON -> OFF -> resize to narrow 390x844 -> resize back to wide 1138x711:
      // PlayerStageView MUST NEVER unmount/remount (`bindCount === 1`, `unbindCount === 0`)!
      const fsAddr = makeAddress(sampleWatch({ fullscreen: true }), 1280, 800);
      addr(fsAddr);
      mountedRef!.sync(fsAddr);
      flushAll();
      expect(bindCount).toBe(1);
      expect(unbindCount).toBe(0);
      expect(lastStageRect).toEqual([0, 0, 1280, 800]);

      const narrowAddr = makeAddress(base, 390, 844);
      addr(narrowAddr);
      mountedRef!.sync(narrowAddr);
      flushAll();
      expect(bindCount).toBe(1);
      expect(unbindCount).toBe(0);
      expect(lastStageRect).toEqual([0, 0, 390, (390 * 9) / 16]);

      const medAddr = makeAddress(base, 1138, 711);
      addr(medAddr);
      mountedRef!.sync(medAddr);
      flushAll();
      expect(bindCount).toBe(1);
      expect(unbindCount).toBe(0);
      expect(lastStageRect).toEqual([0, 0, 770, 711]);
    } finally {
      gAny.__lim_stage_surface = undefined;
      if (app !== null) {
        app.unmount();
        app = null;
      }
      harness.assertZeroLeaks();
    }
  });

  test('C2-02: VideoDetail uses Taffy Grid in wide mode and paints Stage AFTER Reading area with ClipScope.None in wide and narrow modes (zero reparenting)', () => {
    harness = setupHarness(1138, 711);
    const intents: UiIntent[] = [];
    setTestUiIntentSink((i) => intents.push(i));

    const overlay = createTsOverlayStore((i) => intents.push(i));
    const watch = createWatchStore({ emitIntent: (i) => intents.push(i), overlay });
    const discussion = createDiscussionStore({
      emitIntent: (i) => {
        intents.push(i);
        return { ok: true };
      },
      overlay,
    });
    const playerControls = createPlayerControlsStore();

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
      bindTimeline() {
        return { id: 1 };
      },
      updateTimeline() {},
      unbindTimeline() {
        return true;
      },
    };

    try {
      const base = sampleWatch();
      const wideAddr: WatchPageAddress = {
        ...makeAddress(base, 1138, 711),
        safeInsets: { top: 32, right: 0, bottom: 0, left: 0 },
      };
      const addr = signal<WatchPageAddress>(wideAddr);
      let mountedRef: ReturnType<typeof mountVideoDetailPage> | null = null;
      app = mountLimApp(
        (scope) => {
          mountedRef = mountVideoDetailPage(scope, {
            address: addr,
            dark: () => false,
            reduced: () => true,
            interactions: harness!.interactions,
            stores: { watch, discussion, playerControls, overlay },
          });
          return mountedRef.node;
        },
        { viewport: 1, root: harness.root },
      );
      flushAll();

      expect(clipNode).not.toBeNull();
      const t = harness.mock.core.taffy;
      const stageRoot = harness.mock.core.engine.parent(clipNode!)!;
      const stageWrapper = harness.mock.core.engine.parent(stageRoot)!;
      const mainContainer = harness.mock.core.engine.parent(stageWrapper)!;
      const containerStyle = harness.mock.getNodeStyle(mainContainer)!;
      const siblings = harness.mock.core.engine.children(mainContainer);

      // Wide mode: standard Taffy Grid with Stage wrapper AFTER Reading column and ClipScope.None
      expect(containerStyle.display).toBe(t.Display.Grid);
      expect(containerStyle.gridTemplateColumns?.length).toBe(2);
      expect(containerStyle.gridTemplateRows?.length).toBe(1);
      const stageIdx = siblings.indexOf(stageWrapper);
      expect(stageIdx).toBe(siblings.length - 1);
      expect(stageIdx).toBeGreaterThan(0);
      const readingWrapper = siblings[stageIdx - 1]!;
      expect(harness.mock.getNodeStyle(readingWrapper)?.gridColumn?.start).toEqual({
        kind: 'line',
        value: 2,
      });
      expect(harness.mock.getNodeStyle(stageWrapper)?.gridColumn?.start).toEqual({
        kind: 'line',
        value: 1,
      });
      expect(harness.mock.getNodeVisual(stageWrapper)?.clip).toBe('None');

      // Narrow mode (390x844, safeTop = 44): Stage wrapper STILL after Reading area, Grid rows 44 / stage / reading, ClipScope.None, ZERO reparenting
      const narrowAddr: WatchPageAddress = {
        ...makeAddress(base, 390, 844),
        safeInsets: { top: 44, right: 0, bottom: 34, left: 0 },
      };
      addr(narrowAddr);
      mountedRef!.sync(narrowAddr);
      flushAll();

      expect(bindCount).toBe(1);
      expect(unbindCount).toBe(0);
      const narrowSiblings = harness.mock.core.engine.children(mainContainer);
      const narrowStageIdx = narrowSiblings.indexOf(stageWrapper);
      expect(narrowStageIdx).toBe(narrowSiblings.length - 1);
      expect(narrowStageIdx).toBeGreaterThan(0);
      const narrowStageStyle = harness.mock.getNodeStyle(stageWrapper)!;
      const grid = harness.mock.getNodeStyle(mainContainer)!;
      expect(grid.display).toBe(t.Display.Grid);
      expect(grid.gridTemplateRows).toEqual([
        t.TrackSizing.length(44),
        t.TrackSizing.length(219.375),
        t.TrackSizing.fr(1),
      ]);
      expect(narrowStageStyle.position).toBe(t.Position.Relative);
      expect(narrowStageStyle.gridRow?.start).toEqual(t.GridPlacement.line(2));
      const lower = harness.mock.getNodeStyle(narrowSiblings[narrowStageIdx - 1]!)!;
      expect(lower.gridRow?.start).toEqual(t.GridPlacement.line(3));
      expect(lower.margin?.top).not.toEqual(t.LengthPercentageAuto.length(219.375));
      expect(harness.mock.getNodeVisual(stageWrapper)?.clip).toBe('None');
    } finally {
      gAny.__lim_stage_surface = undefined;
      if (app !== null) {
        app.unmount();
        app = null;
      }
      harness.assertZeroLeaks();
    }
  });

  test('C2-08: EpisodesTab waits for laid-out scroll bounds before auto-reveal and preserves user scroll', () => {
    harness = setupHarness(1280, 800);
    const intents: UiIntent[] = [];
    setTestUiIntentSink((i) => intents.push(i));

    const overlay = createTsOverlayStore((i) => intents.push(i));
    const watch = createWatchStore({ emitIntent: (i) => intents.push(i), overlay });
    const discussion = createDiscussionStore({
      emitIntent: (i) => {
        intents.push(i);
        return { ok: true };
      },
      overlay,
    });
    const playerControls = createPlayerControlsStore();

    const scrollCalls: Array<{ id: number; kind: 'scrollTo' | 'animateTo'; y: number }> = [];
    const origScroll = g.__lim_scroll!;
    g.__lim_scroll = {
      ...origScroll,
      scrollTo(id, off) {
        scrollCalls.push({ id, kind: 'scrollTo', y: off[1] });
      },
      animateTo(id, target) {
        scrollCalls.push({ id, kind: 'animateTo', y: target[1] });
      },
    };

    const manyParts = Array.from({ length: 30 }, (_, idx) => ({
      id: `p-${idx + 1}`,
      pageNumber: idx + 1,
      title: `Part ${idx + 1}`,
      durationMs: 120_000,
      active: idx === 22,
    }));
    const proj = sampleWatch({
      activeTab: 'queue',
      episodes: {
        ...sampleWatch().episodes,
        activeList: 'parts',
        availableLists: ['parts'],
        currentPartIndex: 22,
        parts: manyParts,
      },
    });
    const addr = signal<WatchPageAddress>(makeAddress(proj, 1280, 800));
    app = mountLimApp(
      (scope) =>
        mountVideoDetailPage(scope, {
          address: addr,
          dark: () => false,
          reduced: () => true,
          interactions: harness!.interactions,
          stores: { watch, discussion, playerControls, overlay },
        }).node,
      { viewport: 1, root: harness.root },
    );
    flushAll();

    // Before native layout bounds arrive -> ZERO auto-scroll calls!
    expect(scrollCalls.length).toBe(0);

    const primaryId = getPrimaryScrollId();
    expect(primaryId).not.toBeNull();
    const { dispatchScrollStateEvents } =
      require('../../native/scroll') as typeof import('../../native/scroll');

    // Deliver real bounds -> reveals active part 22 (out of view at offset 0)!
    dispatchScrollStateEvents([
      {
        id: primaryId!,
        offset: [0, 0],
        targetOffset: [0, 0],
        viewport: [416, 400],
        content: [416, 1600],
        maxOffset: [0, 1200],
        reason: 'bounds',
        active: false,
        settled: true,
      },
    ]);
    flushAll();
    expect(scrollCalls.length).toBe(1);
    expect(scrollCalls[0]!.y).toBeGreaterThan(700);

    app.unmount();
    app = null;
    harness.assertZeroLeaks();
  });

  test('W7-A: WatchStore fold state machine, external composer outside ScrollView, thread branch 160ms slide+fade, wide topFade ramp, and readingAlphaSlot', () => {
    // 1. Pure WatchStore fold state machine `{ folded, foldY, bodyOffsetByTab }`
    const watchStore = createWatchStore();
    watchStore.sync(sampleWatch());
    expect(watchStore.getFoldState()).toEqual({
      folded: false,
      foldY: 0,
      bodyOffsetByTab: {},
    });

    // Unfolded scroll (< H=180)
    watchStore.recordReadingScroll('comments', 72, 180);
    expect(watchStore.getFoldState()).toEqual({
      folded: false,
      foldY: 72,
      bodyOffsetByTab: { comments: 0 },
    });
    expect(watchStore.computeRestoreScrollY('related', 180)).toBe(72);
    // Header shrinks below foldY -> clamps to min(foldY, H_new)
    expect(watchStore.computeRestoreScrollY('related', 60)).toBe(60);

    // Folded past H=180 -> records per-tab body offset
    watchStore.recordReadingScroll('comments', 480, 180);
    expect(watchStore.getFoldState()).toEqual({
      folded: true,
      foldY: 180,
      bodyOffsetByTab: { comments: 300 },
    });
    // Switching to related starts at H (bodyOffset 0), scrolling related preserves comments' 300
    expect(watchStore.computeRestoreScrollY('related', 180)).toBe(180);
    watchStore.recordReadingScroll('related', 310, 180);
    expect(watchStore.computeRestoreScrollY('comments', 180)).toBe(480);
    // Header re-measures to H_new=210 while folded -> exact H_new + savedBodyY
    expect(watchStore.computeRestoreScrollY('comments', 210)).toBe(510);
    expect(watchStore.computeRestoreScrollY('related', 210)).toBe(340);

    // 2. Mounted VideoDetail: wide topFade ramp, readingAlphaSlot, external composer outside ScrollView,
    //    and independent Thread branch with 160ms +20->0 / 0->-16 slide + 0.15->1 fade
    harness = setupHarness(1280, 800);
    // Use mock tweens (remove legacy __lim_motion stub without tween methods)
    delete g.__lim_motion;

    const intents: UiIntent[] = [];
    setTestUiIntentSink((i) => intents.push(i));
    const overlay = createTsOverlayStore((i) => intents.push(i));
    const watch = createWatchStore({ emitIntent: (i) => intents.push(i), overlay });
    const discussion = createDiscussionStore({
      emitIntent: (i) => {
        intents.push(i);
        return { ok: true };
      },
      overlay,
    });
    const playerControls = createPlayerControlsStore();

    const scrollNodes = new Map<number, NodeHandle>();
    const stickyUpdates: number[] = [];
    const rampUpdates: Array<{ from: number; to: number; start: number; end: number }> = [];
    const ramps: Array<{
      id: number;
      slot: SlotHandle<'scalar'>;
      from: number;
      to: number;
      start: number;
      end: number;
    }> = [];
    const scrollToLog: number[] = [];
    let nextBid = 1;
    let measuredH = 140;
    const origLayout = harness.mock.core.engine.layout.bind(harness.mock.core.engine);
    (harness.mock.core.engine as { layout: typeof origLayout }).layout = (node) => ({
      ...origLayout(node),
      height: measuredH,
    });
    const origScroll = g.__lim_scroll!;
    g.__lim_scroll = {
      ...origScroll,
      create(slot, cfg) {
        const id = origScroll.create(slot, cfg);
        if (cfg?.node) scrollNodes.set(id, cfg.node);
        return id;
      },
      scrollTo(_id, off) {
        scrollToLog.push(off[1]);
      },
      bindStickyTransform() {
        return nextBid++;
      },
      updateStickyTransform(_id, _bid, threshold) {
        stickyUpdates.push(threshold);
      },
      bindScrollRamp(id, slot, _source, from, to, start, end) {
        const bid = nextBid++;
        ramps.push({ id, slot, from, to, start, end });
        harness!.mock.core.engine.setSlot(slot, from);
        return bid;
      },
      updateScrollRamp(_id, _bid, from, to, start, end) {
        rampUpdates.push({ from, to, start, end });
      },
      unbindDerived() {},
    };

    const base = sampleWatch();
    const wideSafeAddr: WatchPageAddress = {
      ...makeAddress(base, 1280, 800),
      reduced: false,
      safeInsets: { top: 24, right: 0, bottom: 16, left: 0 },
    };
    const addr = signal<WatchPageAddress>(wideSafeAddr);
    let mountedRef: ReturnType<typeof mountVideoDetailPage> | null = null;
    let readingAlphaHandle: SlotHandle<'scalar'> | null = null;

    app = mountLimApp(
      (scope) => {
        const alphaSlot = createSlot(scope, SlotKind.Scalar, 1);
        readingAlphaHandle = alphaSlot.handle;
        mountedRef = mountVideoDetailPage(scope, {
          address: addr,
          dark: () => false,
          reduced: () => false,
          interactions: harness!.interactions,
          readingAlphaSlot: alphaSlot.handle,
          stores: { watch, discussion, playerControls, overlay },
        });
        return mountedRef.node;
      },
      { viewport: 1, root: harness.root },
    );
    flushAll();

    const walk = (n: NodeHandle): NodeHandle[] => {
      const out: NodeHandle[] = [n];
      for (const c of harness!.mock.core.engine.children(n)) out.push(...walk(c));
      return out;
    };
    const isDescendant = (parent: NodeHandle, target: NodeHandle): boolean => {
      for (const ch of harness!.mock.core.engine.children(parent)) {
        if (ch === target || isDescendant(ch, target)) return true;
      }
      return false;
    };

    // readingAlphaSlot attached to reading wrapper outer layer
    const alphaNode = walk(harness.root).find(
      (n) => harness!.mock.getNodeVisual(n)?.layer?.opacity === readingAlphaHandle,
    );
    expect(alphaNode).toBeDefined();

    // Wide topFade ramp registered (0 -> 1 over y: 0..16)
    expect(ramps.some((r) => r.from === 0 && r.to === 1 && r.start === 0 && r.end === 16)).toBe(
      true,
    );

    // CommentComposerTriggerBar ('发表评论') MUST live OUTSIDE the main ScrollView!
    const mainScrollId = getPrimaryScrollId()!;
    const mainScrollNode = scrollNodes.get(mainScrollId)!;
    expect(mainScrollNode).toBeDefined();
    let composerBtn: NodeHandle | undefined;
    for (const [node, spec] of harness.a11yNodes.entries()) {
      if (spec.label === '发表评论') {
        composerBtn = node;
        break;
      }
    }
    expect(composerBtn).toBeDefined();
    expect(isDescendant(mainScrollNode, composerBtn!)).toBe(false);

    // Re-measuring WatchInfoHeader (140 -> 200) updates sticky & ramp thresholds dynamically (20 -> 0)
    measuredH = 200;
    syncObservedLayouts(1, true);
    flushAll();
    expect(stickyUpdates).toContain(200);
    expect(rampUpdates).toContainEqual({ from: 20, to: 0, start: 180, end: 200 });

    // Open Reply Thread Detail while unfolded -> independent thread branch slides in +20->0 over 160ms
    const threadProj = sampleWatch({
      discussion: sampleDiscussion({
        thread: {
          rootRpid: '9001',
          root: sampleDiscussion().items[0]!,
          items: [],
          total: 1,
          loading: false,
          hasMore: false,
          error: null,
          highlightRpid: '',
        },
      }),
    });
    const threadAddr: WatchPageAddress = {
      ...makeAddress(threadProj, 1280, 800),
      reduced: false,
      safeInsets: { top: 24, right: 0, bottom: 16, left: 0 },
    };
    addr(threadAddr);
    mountedRef!.sync(threadAddr);
    flushAll();

    // Thread overlay mounted at zIndex: 4 with reply composer bar visible even when header was unfolded
    const threadOverlayNode = walk(harness.root).find(
      (n) => harness!.mock.getNodeVisual(n)?.zIndex === 4,
    );
    expect(threadOverlayNode).toBeDefined();
    expect(harness.hasLabel('返回评论列表')).toBe(true);
    expect(harness.hasLabel('回复楼主')).toBe(true);

    // Complete 160ms enter tween -> thread settles to 'open', main reading WatchInfoHeader unmounts cleanly
    stepMockTweens(0.17);
    flushAll();
    expect(harness.hasLabel('投币')).toBe(false);
    expect(harness.hasLabel('回复楼主')).toBe(true);

    // Close thread -> starts 160ms exit slide (0 -> -16dp), remounts main reading behind it, then unmounts thread
    addr(wideSafeAddr);
    mountedRef!.sync(wideSafeAddr);
    flushAll();
    expect(harness.hasLabel('投币')).toBe(true);
    expect(walk(harness.root).some((n) => harness!.mock.getNodeVisual(n)?.zIndex === 4)).toBe(true);
    stepMockTweens(0.17);
    flushAll();
    expect(walk(harness.root).some((n) => harness!.mock.getNodeVisual(n)?.zIndex === 4)).toBe(
      false,
    );

    app.unmount();
    app = null;
    harness.assertZeroLeaks();
  });

  test('C2-1: sticky tab bar container uses HitMode.Opaque to block clicks in blank gaps from penetrating to cards underneath', () => {
    harness = setupHarness(1280, 800);
    const intents: UiIntent[] = [];
    setTestUiIntentSink((i) => intents.push(i));

    const overlay = createTsOverlayStore((i) => intents.push(i));
    const watch = createWatchStore({ emitIntent: (i) => intents.push(i), overlay });
    const discussion = createDiscussionStore({
      emitIntent: (i) => {
        intents.push(i);
        return { ok: true };
      },
      overlay,
    });
    const playerControls = createPlayerControlsStore();

    const addr = signal<WatchPageAddress>(
      makeAddress(sampleWatch({ activeTab: 'related' }), 1280, 800),
    );
    app = mountLimApp(
      (scope) =>
        mountVideoDetailPage(scope, {
          address: addr,
          dark: () => false,
          reduced: () => true,
          interactions: harness!.interactions,
          stores: { watch, discussion, playerControls, overlay },
        }).node,
      { viewport: 1, root: harness.root },
    );
    flushAll();

    const walk = (n: NodeHandle): NodeHandle[] => {
      const out: NodeHandle[] = [n];
      for (const c of harness!.mock.core.engine.children(n)) out.push(...walk(c));
      return out;
    };
    const stickyBarNode = walk(harness.root).find((n) => {
      const v = harness!.mock.getNodeVisual(n);
      return v?.zIndex === 2 && v.transform !== undefined;
    });
    expect(stickyBarNode).toBeDefined();
    expect(harness.mock.getNodeVisual(stickyBarNode!)?.hit).toBe(HitMode.Opaque);

    app.unmount();
    app = null;
    harness.assertZeroLeaks();
  });

  test('C2-3: returning A->B->A consumes projection initialScrollY and restores WatchStore fold state and related tab deep scroll offset', () => {
    harness = setupHarness(1280, 800);
    const intents: UiIntent[] = [];
    setTestUiIntentSink((i) => intents.push(i));

    const overlay = createTsOverlayStore((i) => intents.push(i));
    const watch = createWatchStore({ emitIntent: (i) => intents.push(i), overlay });
    const discussion = createDiscussionStore({
      emitIntent: (i) => {
        intents.push(i);
        return { ok: true };
      },
      overlay,
    });
    const playerControls = createPlayerControlsStore();

    const scrollOffsets = new Map<number, readonly [number, number]>();
    const scrollToLog: number[] = [];
    const origScroll = g.__lim_scroll!;
    g.__lim_scroll = {
      ...origScroll,
      create(slot, cfg) {
        const id = origScroll.create(slot, cfg);
        scrollOffsets.set(id, cfg?.initialOffset ?? [0, 0]);
        return id;
      },
      scrollTo(id, off) {
        scrollOffsets.set(id, off);
        scrollToLog.push(off[1]);
      },
      offset: (id) => scrollOffsets.get(id) ?? [0, 0],
      state: (id) => {
        const off = scrollOffsets.get(id) ?? [0, 0];
        return {
          offset: off,
          targetOffset: off,
          viewport: [416, 700],
          content: [416, 2400],
          maxOffset: [0, 1700],
          active: false,
          dragging: false,
          animating: false,
        };
      },
    };

    const manyRelated = Array.from({ length: 24 }, (_, idx) => ({
      index: idx,
      videoId: `BV1REL000${String(idx).padStart(3, '0')}`,
      aid: 100 + idx,
      title: `Related Clip ${idx}`,
      authorName: 'Peer Channel',
      authorMid: '30003',
      coverAsset: 'm:6',
      durationMs: 150_000,
      viewCount: 9800,
      pubdateMs: 1_700_000_000_000,
      isFollowed: false,
      inWatchLater: false,
      isAuthorBlocked: false,
    }));

    const projA = sampleWatch({
      detail: { ...sampleWatch().detail!, videoId: 'BV1VIDEO_A', partId: '1001' },
      activeTab: 'related',
      related: { loading: false, failed: false, items: manyRelated },
      initialScrollY: 0,
      scrollResetToken: 1,
    });
    const addr = signal<WatchPageAddress>(makeAddress(projA, 1280, 800));
    let mountedRef: ReturnType<typeof mountVideoDetailPage> | null = null;

    app = mountLimApp(
      (scope) => {
        mountedRef = mountVideoDetailPage(scope, {
          address: addr,
          dark: () => false,
          reduced: () => true,
          interactions: harness!.interactions,
          stores: { watch, discussion, playerControls, overlay },
        });
        return mountedRef.node;
      },
      { viewport: 1, root: harness.root },
    );
    flushAll();

    const scrollId = getPrimaryScrollId()!;
    // Scroll deeply in Video A's related tab (y = 640, headerH = 100 in mockLimCore)
    scrollOffsets.set(scrollId, [0, 640]);
    dispatchScrollStateEvents([
      {
        id: scrollId,
        offset: [0, 640],
        targetOffset: [0, 640],
        viewport: [416, 700],
        content: [416, 2400],
        maxOffset: [0, 1700],
        reason: 'wheel',
        active: false,
        settled: true,
      },
    ]);
    flushAll();

    // Navigate from A -> related video B (initialScrollY = 0)
    const projB = sampleWatch({
      detail: { ...sampleWatch().detail!, videoId: 'BV1VIDEO_B', partId: '2001' },
      activeTab: 'comments',
      initialScrollY: 0,
      scrollResetToken: 2,
    });
    const addrB = makeAddress(projB, 1280, 800);
    addr(addrB);
    mountedRef!.sync(addrB);
    flushAll();
    expect(scrollOffsets.get(scrollId)?.[1]).toBe(0);

    // Navigate back B -> A with saved initialScrollY = 640 on related tab
    scrollToLog.length = 0;
    const projABack = sampleWatch({
      detail: { ...sampleWatch().detail!, videoId: 'BV1VIDEO_A', partId: '1001' },
      activeTab: 'related',
      related: { loading: false, failed: false, items: manyRelated },
      initialScrollY: 640,
      scrollResetToken: 3,
    });
    const addrABack = makeAddress(projABack, 1280, 800);
    addr(addrABack);
    mountedRef!.sync(addrABack);
    flushAll();

    // Must consume initialScrollY = 640 (NOT force 0!) and synchronize WatchStore fold + related body offset
    expect(scrollOffsets.get(scrollId)?.[1]).toBe(640);
    expect(watch.getFoldState().folded).toBe(true);
    expect(watch.computeRestoreScrollY('related', 100)).toBe(640);

    // Subsequent unrelated projection update for A carrying same initialScrollY must NOT snap user back
    scrollOffsets.set(scrollId, [0, 920]);
    dispatchScrollStateEvents([
      {
        id: scrollId,
        offset: [0, 920],
        targetOffset: [0, 920],
        viewport: [416, 700],
        content: [416, 2400],
        maxOffset: [0, 1700],
        reason: 'drag',
        active: false,
        settled: true,
      },
    ]);
    flushAll();
    const addrATick = makeAddress({ ...projABack, currentPositionMs: 25_000 }, 1280, 800);
    addr(addrATick);
    mountedRef!.sync(addrATick);
    flushAll();
    expect(scrollOffsets.get(scrollId)?.[1]).toBe(920);

    app.unmount();
    app = null;
    harness.assertZeroLeaks();
  });

  test('C2-4: EpisodesTab auto-reveal re-evaluates when viewport height, contentTopOffset, or measured controls height changes', () => {
    harness = setupHarness(1280, 800);
    const intents: UiIntent[] = [];
    setTestUiIntentSink((i) => intents.push(i));

    const overlay = createTsOverlayStore((i) => intents.push(i));
    const watch = createWatchStore({ emitIntent: (i) => intents.push(i), overlay });
    const discussion = createDiscussionStore({
      emitIntent: (i) => {
        intents.push(i);
        return { ok: true };
      },
      overlay,
    });
    const playerControls = createPlayerControlsStore();

    const scrollCalls: number[] = [];
    let currentScrollY = 0;
    let currentVpH = 700;
    let currentContentH = 1900;
    const origScroll = g.__lim_scroll!;
    g.__lim_scroll = {
      ...origScroll,
      scrollTo(_id, off) {
        currentScrollY = off[1];
        scrollCalls.push(off[1]);
      },
      animateTo(_id, target) {
        currentScrollY = target[1];
        scrollCalls.push(target[1]);
      },
      offset: () => [0, currentScrollY],
      state: () => ({
        offset: [0, currentScrollY],
        targetOffset: [0, currentScrollY],
        viewport: [416, currentVpH],
        content: [416, currentContentH],
        maxOffset: [0, Math.max(0, currentContentH - currentVpH)],
        active: false,
        dragging: false,
        animating: false,
      }),
    };

    let measuredBoxH = 100;
    const origLayout = harness.mock.core.engine.layout.bind(harness.mock.core.engine);
    (harness.mock.core.engine as { layout: typeof origLayout }).layout = (node) => ({
      ...origLayout(node),
      height: measuredBoxH,
    });

    // Active part index = 7 (with initial vpH=700, row 7 is ALREADY visible at y=0, so 0 scroll calls)
    const manyParts = Array.from({ length: 30 }, (_, idx) => ({
      id: `p-${idx + 1}`,
      pageNumber: idx + 1,
      title: `Part ${idx + 1}`,
      durationMs: 120_000,
      active: idx === 7,
    }));
    const proj = sampleWatch({
      activeTab: 'queue',
      episodes: {
        ...sampleWatch().episodes,
        activeList: 'parts',
        availableLists: ['parts'],
        currentPartIndex: 7,
        parts: manyParts,
      },
    });
    const addr = signal<WatchPageAddress>(makeAddress(proj, 1280, 800));
    app = mountLimApp(
      (scope) =>
        mountVideoDetailPage(scope, {
          address: addr,
          dark: () => false,
          reduced: () => true,
          interactions: harness!.interactions,
          stores: { watch, discussion, playerControls, overlay },
        }).node,
      { viewport: 1, root: harness.root },
    );
    flushAll();

    const primaryId = getPrimaryScrollId()!;
    // 1. First bounds at tall viewport (700dp): part 7 fits in view -> revealed without scrolling
    dispatchScrollStateEvents([
      {
        id: primaryId,
        offset: [0, 0],
        targetOffset: [0, 0],
        viewport: [416, 700],
        content: [416, 1900],
        maxOffset: [0, 1200],
        reason: 'bounds',
        active: false,
        settled: true,
      },
    ]);
    flushAll();
    expect(scrollCalls).toHaveLength(0);

    // 2. Window/split-screen shrinks viewport height (700 -> 300dp): part 7 is now below visible bottom!
    // Reveal key MUST include viewport height so auto-reveal re-evaluates and scrolls part 7 into view!
    currentVpH = 300;
    dispatchScrollStateEvents([
      {
        id: primaryId,
        offset: [0, 0],
        targetOffset: [0, 0],
        viewport: [416, 300],
        content: [416, 1900],
        maxOffset: [0, 1600],
        reason: 'bounds',
        active: false,
        settled: true,
      },
    ]);
    flushAll();
    expect(scrollCalls.length).toBeGreaterThanOrEqual(1);
    const revealedYAfterResize = scrollCalls[scrollCalls.length - 1]!;
    expect(revealedYAfterResize).toBeGreaterThan(200);

    // 3. Controls/header re-measure pushes active row further down past visible bottom -> re-reveals!
    const callsBeforeLayoutGrow = scrollCalls.length;
    measuredBoxH = 260;
    currentContentH = 2400;
    syncObservedLayouts(1, true);
    flushAll();
    expect(scrollCalls.length).toBeGreaterThan(callsBeforeLayoutGrow);
    expect(scrollCalls[scrollCalls.length - 1]!).toBeGreaterThan(revealedYAfterResize);

    app.unmount();
    app = null;
    harness.assertZeroLeaks();
  });

  test('C2-13: mountVideoDetailPage computes pause glass area from computePauseBadgeDiameter across narrow/wide/fullscreen/capped stages', () => {
    harness = setupHarness(1280, 800);
    const intents: UiIntent[] = [];
    setTestUiIntentSink((i) => intents.push(i));

    const overlay = createTsOverlayStore((i) => intents.push(i));
    const watch = createWatchStore({ emitIntent: (i) => intents.push(i), overlay });
    const discussion = createDiscussionStore({
      emitIntent: (i) => {
        intents.push(i);
        return { ok: true };
      },
      overlay,
    });
    const playerControls = createPlayerControlsStore();

    const walk = (n: NodeHandle): NodeHandle[] => {
      const out: NodeHandle[] = [n];
      for (const c of harness!.mock.core.engine.children(n)) out.push(...walk(c));
      return out;
    };
    const hasBackdropFilter = (): boolean =>
      walk(harness!.root).some((n) => {
        const v = harness!.mock.getNodeVisual(n);
        if (v?.layer?.backdrop !== undefined) return true;
        return v?.underlay?.some((op) => op.op === 'backdrop') === true;
      });

    const pausedProj = sampleWatch({
      fullscreen: false,
      stage: sampleStage({ paused: true, active: true, fullscreen: false }),
    });
    // Wide non-fullscreen (1280x800, dpr=5, gpu=false): real diam=76 -> (76*5)^2 = 144,400 <= 180,000 => 'blur'
    // Hardcoded 88 would produce (88*5)^2 = 193,600 > 180,000 => wrong 'tint'!
    const wideNonFsAddr: WatchPageAddress = {
      ...makeAddress(pausedProj, 1280, 800),
      dpr: 5,
      chrome: { gpu: false },
    };
    const addr = signal<WatchPageAddress>(wideNonFsAddr);
    let mountedRef: ReturnType<typeof mountVideoDetailPage> | null = null;

    app = mountLimApp(
      (scope) => {
        mountedRef = mountVideoDetailPage(scope, {
          address: addr,
          dark: () => false,
          reduced: () => true,
          interactions: harness!.interactions,
          stores: { watch, discussion, playerControls, overlay },
        });
        return mountedRef.node;
      },
      { viewport: 1, root: harness.root },
    );
    flushAll();
    expect(hasBackdropFilter()).toBe(true);

    // Wide fullscreen (1280x800, dpr=5, gpu=false): real diam=88 -> (88*5)^2 = 193,600 > 180,000 => 'tint'
    const wideFsProj = sampleWatch({
      fullscreen: true,
      stage: sampleStage({ paused: true, active: true, fullscreen: true }),
    });
    const wideFsAddr: WatchPageAddress = {
      ...makeAddress(wideFsProj, 1280, 800),
      dpr: 5,
      chrome: { gpu: false },
    };
    addr(wideFsAddr);
    mountedRef!.sync(wideFsAddr);
    flushAll();
    expect(hasBackdropFilter()).toBe(false);

    // Narrow non-fullscreen (390x844, dpr=6, gpu=false): real diam=60 -> (60*6)^2 = 129,600 <= 180,000 => 'blur'
    const narrowNonFsAddr: WatchPageAddress = {
      ...makeAddress(pausedProj, 390, 844),
      dpr: 6,
      chrome: { gpu: false },
    };
    addr(narrowNonFsAddr);
    mountedRef!.sync(narrowNonFsAddr);
    flushAll();
    expect(hasBackdropFilter()).toBe(true);

    // Narrow fullscreen (390x844, dpr=6, gpu=false): real diam=72 -> (72*6)^2 = 186,624 > 180,000 => 'tint'
    const narrowFsAddr: WatchPageAddress = {
      ...makeAddress(wideFsProj, 390, 844),
      dpr: 6,
      chrome: { gpu: false },
    };
    addr(narrowFsAddr);
    mountedRef!.sync(narrowFsAddr);
    flushAll();
    expect(hasBackdropFilter()).toBe(false);

    // 44% stage height cap (w=750, h=240 -> stageH=124.8 -> diam=54.912, dpr=7.5 -> area=169,612 <= 180,000 => 'blur')
    const cappedAddr: WatchPageAddress = {
      ...makeAddress(pausedProj, 750, 240),
      dpr: 7.5,
      chrome: { gpu: false },
    };
    addr(cappedAddr);
    mountedRef!.sync(cappedAddr);
    flushAll();
    expect(hasBackdropFilter()).toBe(true);

    app.unmount();
    app = null;
    harness.assertZeroLeaks();
  });

  test('C2-15: fullscreenTransitioning keeps reading area mounted at non-fullscreen geometry with IgnoreSubtree + readingAlphaSlot during enter flight and preserves single PlayerStageView identity', () => {
    harness = setupHarness(1280, 800);
    const intents: UiIntent[] = [];
    setTestUiIntentSink((i) => intents.push(i));

    const overlay = createTsOverlayStore((i) => intents.push(i));
    const watch = createWatchStore({ emitIntent: (i) => intents.push(i), overlay });
    const discussion = createDiscussionStore({
      emitIntent: (i) => {
        intents.push(i);
        return { ok: true };
      },
      overlay,
    });
    const playerControls = createPlayerControlsStore();

    let bindCount = 0;
    let unbindCount = 0;
    let lastStageRect: readonly number[] = [];
    const gAny = globalThis as unknown as { __lim_stage_surface?: unknown };
    gAny.__lim_stage_surface = {
      bindStage(_nodes: unknown, _slots: unknown, spec: { stageRect: number[] }) {
        bindCount += 1;
        lastStageRect = spec.stageRect;
        return { id: bindCount };
      },
      updateStage(_id: number, spec: { stageRect: number[] }) {
        lastStageRect = spec.stageRect;
      },
      unbindStage() {
        unbindCount += 1;
        return true;
      },
      bindTimeline() {
        return { id: 1 };
      },
      updateTimeline() {},
      unbindTimeline() {
        return true;
      },
    };

    try {
      const base = sampleWatch();
      const fsTransitioningSig = signal(false);
      const addr = signal<WatchPageAddress>({
        ...makeAddress(base, 1280, 800),
        safeInsets: { top: 24, right: 0, bottom: 16, left: 0 },
      });
      let mountedRef: ReturnType<typeof mountVideoDetailPage> | null = null;
      let readingAlphaHandle: SlotHandle<'scalar'> | null = null;

      app = mountLimApp(
        (scope) => {
          const alphaSlot = createSlot(scope, SlotKind.Scalar, 1);
          readingAlphaHandle = alphaSlot.handle;
          mountedRef = mountVideoDetailPage(scope, {
            address: addr,
            dark: () => false,
            reduced: () => false,
            interactions: harness!.interactions,
            readingAlphaSlot: alphaSlot.handle,
            fullscreenTransitioning: fsTransitioningSig,
            stores: { watch, discussion, playerControls, overlay },
          });
          return mountedRef.node;
        },
        { viewport: 1, root: harness.root },
      );
      flushAll();

      const walk = (n: NodeHandle): NodeHandle[] => {
        const out: NodeHandle[] = [n];
        for (const c of harness!.mock.core.engine.children(n)) out.push(...walk(c));
        return out;
      };
      const findReadingWrapper = () =>
        walk(harness!.root).find(
          (n) => harness!.mock.getNodeVisual(n)?.layer?.opacity === readingAlphaHandle,
        );

      expect(bindCount).toBe(1);
      expect(unbindCount).toBe(0);
      expect(lastStageRect).toEqual([0, 0, 864, 776]);
      const initialReading = findReadingWrapper();
      expect(initialReading).toBeDefined();
      expect(harness.mock.getNodeVisual(initialReading!)?.hit).toBe(HitMode.PassThroughSelf);

      // Enter fullscreen flight: fullscreen=true & fullscreenTransitioning=true
      fsTransitioningSig(true);
      const fsAddr: WatchPageAddress = {
        ...makeAddress(sampleWatch({ fullscreen: true }), 1280, 800),
        safeInsets: { top: 24, right: 0, bottom: 16, left: 0 },
      };
      addr(fsAddr);
      mountedRef!.sync(fsAddr);
      flushAll();

      // Reading area MUST remain mounted at original non-fullscreen geometry (416x776), IgnoreSubtree + readingAlphaSlot!
      const flyingReading = findReadingWrapper();
      expect(flyingReading).toBeDefined();
      expect(harness.hasLabel('点赞')).toBe(true);
      expect(harness.mock.getNodeVisual(flyingReading!)?.hit).toBe(HitMode.IgnoreSubtree);
      expect(
        (harness.mock.getNodeStyle(flyingReading!)?.size?.width as { value?: number } | undefined)
          ?.value,
      ).toBe(416);
      expect(
        (harness.mock.getNodeStyle(flyingReading!)?.size?.height as { value?: number } | undefined)
          ?.value,
      ).toBe(776);
      // Stage uses fullscreen stageRect & preserves single PlayerStageView identity
      expect(lastStageRect).toEqual([0, 0, 1280, 800]);
      expect(bindCount).toBe(1);
      expect(unbindCount).toBe(0);

      // Smoothly ramp readingAlphaSlot 1 -> 0 while mounted
      harness.mock.core.engine.setSlot(readingAlphaHandle!, 0.35);
      expect(harness.mock.core.engine.getSlot(readingAlphaHandle!)).toBe(0.35);

      // Transition settles: fullscreenTransitioning=false -> reading area unmounts completely
      fsTransitioningSig(false);
      flushAll();
      expect(findReadingWrapper()).toBeUndefined();
      expect(harness.hasLabel('点赞')).toBe(false);
      expect(getPrimaryScrollId()).toBeNull();
      expect(bindCount).toBe(1);
      expect(unbindCount).toBe(0);

      // Exit fullscreen flight: fullscreen=false & fullscreenTransitioning=true -> remounts reading with readingAlphaSlot
      harness.mock.core.engine.setSlot(readingAlphaHandle!, 0);
      fsTransitioningSig(true);
      const exitAddr: WatchPageAddress = {
        ...makeAddress(base, 1280, 800),
        safeInsets: { top: 24, right: 0, bottom: 16, left: 0 },
      };
      addr(exitAddr);
      mountedRef!.sync(exitAddr);
      flushAll();
      const exitingReading = findReadingWrapper();
      expect(exitingReading).toBeDefined();
      expect(harness.mock.getNodeVisual(exitingReading!)?.layer?.opacity).toBe(readingAlphaHandle!);
      expect(lastStageRect).toEqual([0, 0, 864, 776]);
      expect(bindCount).toBe(1);
      expect(unbindCount).toBe(0);

      // Exit settles -> hit restores to PassThroughSelf
      fsTransitioningSig(false);
      flushAll();
      expect(harness.mock.getNodeVisual(exitingReading!)?.hit).toBe(HitMode.PassThroughSelf);
    } finally {
      gAny.__lim_stage_surface = undefined;
      if (app !== null) {
        app.unmount();
        app = null;
      }
      harness.assertZeroLeaks();
    }
  });

  test('C1-4: restores 6d8dfca exact geometry (20->0 corner radius, 52dp sticky tab bar, wide top fade inside safeTop last min(safeTop, 6))', () => {
    expect(WATCH_TAB_BAR_HEIGHT).toBe(52);
    expect(computeStickyCornerRadius(0, 180)).toBe(20);
    expect(computeStickyCornerRadius(170, 180)).toBe(10);
    expect(computeStickyCornerRadius(180, 180)).toBe(0);

    harness = setupHarness(1280, 800);
    const intents: UiIntent[] = [];
    setTestUiIntentSink((i) => intents.push(i));

    const overlay = createTsOverlayStore((i) => intents.push(i));
    const watch = createWatchStore({ emitIntent: (i) => intents.push(i), overlay });
    const discussion = createDiscussionStore({
      emitIntent: (i) => {
        intents.push(i);
        return { ok: true };
      },
      overlay,
    });
    const playerControls = createPlayerControlsStore();

    const base = sampleWatch();
    const addr = signal<WatchPageAddress>({
      ...makeAddress(base, 1280, 800),
      safeInsets: { top: 24, right: 0, bottom: 16, left: 0 },
    });
    let mountedRef: ReturnType<typeof mountVideoDetailPage> | null = null;
    app = mountLimApp(
      (scope) => {
        mountedRef = mountVideoDetailPage(scope, {
          address: addr,
          dark: () => false,
          reduced: () => true,
          interactions: harness!.interactions,
          stores: { watch, discussion, playerControls, overlay },
        });
        return mountedRef.node;
      },
      { viewport: 1, root: harness.root },
    );
    flushAll();

    const walk = (n: NodeHandle): NodeHandle[] => {
      const out: NodeHandle[] = [n];
      for (const c of harness!.mock.core.engine.children(n)) out.push(...walk(c));
      return out;
    };

    // 1. Sticky tab bar height is 52dp
    const stickyBarNode = walk(harness.root).find((n) => {
      const v = harness!.mock.getNodeVisual(n);
      return v?.zIndex === 2 && v.transform !== undefined;
    });
    expect(stickyBarNode).toBeDefined();
    expect(
      (harness.mock.getNodeStyle(stickyBarNode!)?.size?.height as { value?: number } | undefined)
        ?.value,
    ).toBe(52);

    // 2. Wide top fade mask sits strictly inside safeTop last min(safeTop, 6): top = 24 - 6 = 18, height = 6
    //    and NO erroneous zIndex:3 16dp fade mask exists inside the reading area!
    const topFadeNodes = walk(harness.root).filter((n) => {
      const v = harness!.mock.getNodeVisual(n);
      const op = v?.underlay?.[0];
      return (
        op?.op === 'shape' &&
        typeof op.paint === 'object' &&
        op.paint !== null &&
        'gradient' in op.paint &&
        op.paint.gradient?.kind === 'linear' &&
        v?.layer?.opacity !== undefined
      );
    });
    expect(topFadeNodes).toHaveLength(1);
    const fadeStyle = harness.mock.getNodeStyle(topFadeNodes[0]!)!;
    expect((fadeStyle.size?.height as { value?: number } | undefined)?.value).toBe(6);
    expect((fadeStyle.inset?.top as { value?: number } | undefined)?.value).toBe(18);
    expect((fadeStyle.size?.width as { value?: number } | undefined)?.value).toBe(416);

    // 3. Small safeTop = 4 -> fadeH = min(4, 6) = 4, top = 4 - 4 = 0
    const smallSafeAddr: WatchPageAddress = {
      ...makeAddress(base, 1280, 800),
      safeInsets: { top: 4, right: 0, bottom: 0, left: 0 },
    };
    addr(smallSafeAddr);
    mountedRef!.sync(smallSafeAddr);
    flushAll();
    const smallFadeStyle = harness.mock.getNodeStyle(topFadeNodes[0]!)!;
    expect((smallFadeStyle.size?.height as { value?: number } | undefined)?.value).toBe(4);
    expect((smallFadeStyle.inset?.top as { value?: number } | undefined)?.value).toBe(0);

    app.unmount();
    app = null;
    harness.assertZeroLeaks();
  });
});
