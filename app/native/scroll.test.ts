import { afterEach, describe, expect, test } from 'bun:test';
import {
  createScope,
  createSlot,
  flushAll,
  flushDeferredDisposals,
  mountLimApp,
} from '@lim/signals-runtime';
import { SlotKind, type LimCoreGlobal, type ReactivePictureHandle } from '@lim/ui-core';
import {
  InteractionRegistry,
  resetA11yRegistry,
  type LimA11yGlobal,
  type LimHostIoGlobal,
} from '@lim/signals-widgets';
import { createStrictMockLimCore } from '../../lim/bindings/js/signals-runtime/tests/mockLimCore';
import type { WatchProjection } from '../contracts/watch';
import { observedLayoutCount } from './layoutMeasure';
import type { LimMediaImageGlobal } from './mediaImage';
import { resetMockTweens } from './motion';
import {
  clearPrimaryScrolls,
  clearScrollStateListeners,
  createScrollController,
  dispatchScrollStateEvents,
  type LimScrollGlobal,
  type ScrollStateEvent,
} from './scroll';
import { setTestUiIntentSink } from './uiIntents';
import { EpisodesTab } from '../pages/VideoDetail/episodesTab';
import { createTsOverlayStore } from '../stores/overlay';
import { createWatchStore } from '../stores/watch';
import { LIGHT_PALETTE } from '../theme/tokens';

interface TestGlobals {
  __lim_core?: LimCoreGlobal | undefined;
  __lim_scroll?: LimScrollGlobal | undefined;
  __lim_host_io?: LimHostIoGlobal | undefined;
  __lim_a11y?: LimA11yGlobal | undefined;
  __lim_media_image?: LimMediaImageGlobal | undefined;
}

const g = globalThis as unknown as TestGlobals;

function setupCore() {
  const mock = createStrictMockLimCore();
  g.__lim_core = mock.core;
  const root = mock.core.engine.createViewport(1, { width: 416, height: 700 }, 2);
  return { mock, root };
}

function assertZeroLeaks(mock: ReturnType<typeof createStrictMockLimCore>) {
  flushAll();
  flushDeferredDisposals();
  expect(mock.core.engine.slotCount()).toBe(0);
  expect(mock.liveEffectCount()).toBe(0);
  expect(mock.liveReactiveCount()).toBe(0);
  expect(mock.livePictureCount()).toBe(0);
  expect(observedLayoutCount()).toBe(0);
}

afterEach(() => {
  resetA11yRegistry();
  clearScrollStateListeners();
  clearPrimaryScrolls();
  resetMockTweens();
  setTestUiIntentSink(null);
  delete g.__lim_scroll;
  delete g.__lim_core;
  delete g.__lim_host_io;
  delete g.__lim_a11y;
  delete g.__lim_media_image;
});

describe('native/scroll Stage A contract & C1-2 zero-reentry invariants', () => {
  test('unsubscribe immediately recalculates minimum threshold to native and unsubscribes on last listener', () => {
    const { mock } = setupCore();
    const subscribeCalls: Array<{ id: number; threshold: number | undefined }> = [];
    const thresholdCalls: Array<{ id: number; threshold: number }> = [];
    const unsubscribeCalls: number[] = [];

    g.__lim_scroll = {
      create: () => 42,
      setBounds() {},
      scrollTo() {},
      animateTo() {},
      cancel() {},
      offset: () => [0, 0],
      subscribe(id, threshold) {
        subscribeCalls.push({ id, threshold });
      },
      setEventThreshold(id, threshold) {
        thresholdCalls.push({ id, threshold });
      },
      unsubscribe(id) {
        unsubscribeCalls.push(id);
      },
      destroy() {},
    };

    const scope = createScope();
    const slot = createSlot(scope, SlotKind.Vec2, [0, 0]);
    const ctrl = createScrollController(scope, slot.handle, { axes: 'vertical' });

    const unsubInf = ctrl.subscribe(() => {}, Number.POSITIVE_INFINITY);
    expect(subscribeCalls[subscribeCalls.length - 1]).toEqual({
      id: 42,
      threshold: Number.POSITIVE_INFINITY,
    });

    const unsub16 = ctrl.subscribe(() => {}, 16);
    expect(subscribeCalls[subscribeCalls.length - 1]).toEqual({ id: 42, threshold: 16 });

    const unsub4 = ctrl.subscribe(() => {}, 4);
    expect(subscribeCalls[subscribeCalls.length - 1]).toEqual({ id: 42, threshold: 4 });

    // Removing the strictest listener (4) MUST immediately push the next minimum (16) to native
    unsub4();
    expect(thresholdCalls).toEqual([{ id: 42, threshold: 16 }]);
    expect(unsubscribeCalls).toEqual([]);

    // Removing 16 MUST immediately relax native threshold back to Infinity (zero fling re-entry)
    unsub16();
    expect(thresholdCalls).toEqual([
      { id: 42, threshold: 16 },
      { id: 42, threshold: Number.POSITIVE_INFINITY },
    ]);
    expect(unsubscribeCalls).toEqual([]);

    // Removing last listener unsubscribes completely; duplicate calls are idempotent
    unsubInf();
    unsubInf();
    expect(unsubscribeCalls).toEqual([42]);

    scope.dispose();
    assertZeroLeaks(mock);
  });

  test('derived disposers retain active state when unbindDerived throws and allow retry', () => {
    const { mock } = setupCore();
    let nextBid = 1;
    const failOnceBids = new Set<number>([1, 2, 3]);
    const unbindAttempts: number[] = [];

    g.__lim_scroll = {
      create: () => 7,
      setBounds() {},
      scrollTo() {},
      animateTo() {},
      cancel() {},
      offset: () => [0, 0],
      bindStickyTransform: () => nextBid++,
      bindScrollRamp: () => nextBid++,
      bindScrollTransform: () => nextBid++,
      unbindDerived(_id, bid) {
        unbindAttempts.push(bid);
        if (failOnceBids.has(bid)) {
          failOnceBids.delete(bid);
          throw new Error(`transient unbind failure for ${bid}`);
        }
      },
      destroy() {},
    };

    const scope = createScope();
    const scrollSlot = createSlot(scope, SlotKind.Vec2, [0, 0]);
    const stickySlot = createSlot(scope, SlotKind.Matrix, [1, 0, 0, 0, 1, 0, 0, 0, 1]);
    const rampSlot = createSlot(scope, SlotKind.Scalar, 0);
    const txSlot = createSlot(scope, SlotKind.Matrix, [1, 0, 0, 0, 1, 0, 0, 0, 1]);
    const ctrl = createScrollController(scope, scrollSlot.handle, { axes: 'vertical' });

    const sticky = ctrl.bindStickyTransform(stickySlot.handle, 'y', 120);
    const ramp = ctrl.bindScrollRamp(rampSlot.handle, 'remainingX', 0, 1, 0, 16);
    const tx = ctrl.bindScrollTransform(txSlot.handle, {
      kind: 'translate',
      source: 'y',
      axis: 'y',
    });

    // First dispose throws for each derived handle -> MUST NOT mark inactive so retry succeeds!
    expect(() => sticky.dispose()).toThrow('transient unbind failure for 1');
    expect(() => ramp.dispose()).toThrow('transient unbind failure for 2');
    expect(() => tx.dispose()).toThrow('transient unbind failure for 3');

    // Retry succeeds cleanly
    sticky.dispose();
    ramp.dispose();
    tx.dispose();
    expect(unbindAttempts).toEqual([1, 2, 3, 1, 2, 3]);

    // Subsequent calls after successful unbind are no-ops
    sticky.dispose();
    ramp.dispose();
    tx.dispose();
    expect(unbindAttempts).toEqual([1, 2, 3, 1, 2, 3]);

    scope.dispose();
    assertZeroLeaks(mock);
  });

  test('remainingX and remainingY fallback evaluate (maxOffset - offset).max(0) accurately in fallback and partial-native modes', () => {
    const { mock } = setupCore();

    // 1. Pure JS fallback mode (__lim_scroll absent)
    g.__lim_scroll = undefined;
    const scope = createScope();
    const scrollSlot = createSlot(scope, SlotKind.Vec2, [0, 0]);
    const rightFadeSlot = createSlot(scope, SlotKind.Scalar, -1);
    const bottomFadeSlot = createSlot(scope, SlotKind.Scalar, -1);
    const ctrl = createScrollController(scope, scrollSlot.handle, { axes: 'both' });

    const rightBinding = ctrl.bindScrollRamp(rightFadeSlot.handle, 'remainingX', 0, 1, 0, 16);
    const bottomBinding = ctrl.bindScrollRamp(bottomFadeSlot.handle, 'remainingY', 0, 1, 0, 20);

    // Before bounds: remainingX = 0, remainingY = 0 -> 0
    expect(mock.core.engine.getSlot(rightFadeSlot.handle)).toBe(0);
    expect(mock.core.engine.getSlot(bottomFadeSlot.handle)).toBe(0);

    // Short non-scrollable bounds -> strictly 0
    ctrl.setBounds([390, 600], [320, 500]);
    expect(mock.core.engine.getSlot(rightFadeSlot.handle)).toBe(0);
    expect(mock.core.engine.getSlot(bottomFadeSlot.handle)).toBe(0);

    // Scrollable bounds: maxOffset = [210, 400]
    ctrl.setBounds([390, 600], [600, 1000]);
    expect(mock.core.engine.getSlot(rightFadeSlot.handle)).toBe(1);
    expect(mock.core.engine.getSlot(bottomFadeSlot.handle)).toBe(1);

    // Approach right & bottom edges: remainingX = 8 -> 0.5, remainingY = 5 -> 0.25
    ctrl.scrollTo([202, 395]);
    expect(mock.core.engine.getSlot(rightFadeSlot.handle)).toBe(0.5);
    expect(mock.core.engine.getSlot(bottomFadeSlot.handle)).toBe(0.25);

    // At far right & bottom edges: strictly 0
    ctrl.scrollTo([210, 400]);
    expect(mock.core.engine.getSlot(rightFadeSlot.handle)).toBe(0);
    expect(mock.core.engine.getSlot(bottomFadeSlot.handle)).toBe(0);

    rightBinding.dispose();
    bottomBinding.dispose();
    scope.dispose();

    // 2. Partial native mock (__lim_scroll without bindScrollRamp) evaluates remainingX from lastMaxOffset
    let storedOffset: readonly [number, number] = [0, 0];
    g.__lim_scroll = {
      create: () => 99,
      setBounds() {},
      scrollTo(_id, off) {
        storedOffset = off;
      },
      animateTo() {},
      cancel() {},
      offset: () => storedOffset,
      destroy() {},
    };
    const scope2 = createScope();
    const slot2 = createSlot(scope2, SlotKind.Vec2, [0, 0]);
    const fade2 = createSlot(scope2, SlotKind.Scalar, -1);
    const ctrl2 = createScrollController(scope2, slot2.handle, { axes: 'horizontal' });
    ctrl2.setBounds([390, 84], [490, 84]); // maxOffsetX = 100
    ctrl2.scrollTo([92, 0]); // remainingX = 8
    const b2 = ctrl2.bindScrollRamp(fade2.handle, 'remainingX', 0, 1, 0, 16);
    expect(mock.core.engine.getSlot(fade2.handle)).toBe(0.5);
    b2.dispose();
    scope2.dispose();

    assertZeroLeaks(mock);
  });

  test('C1-2: long EpisodesTab inertia fling causes 0 intermediate JS callbacks via Number.POSITIVE_INFINITY and guards animating state', () => {
    const { mock, root } = setupCore();
    const interactions = new InteractionRegistry();
    g.__lim_host_io = { setNodeCapabilities() {}, clearNodeCapabilities() {} };
    g.__lim_a11y = {
      setNode() {},
      removeNode() {},
      setFocus() {},
      setTitle() {},
      announce() {},
      isActive: () => true,
      nodeCount: () => 0,
      setActionHandler() {},
    };
    g.__lim_media_image = {
      bind: () => ({
        id: 1,
        picture: mock.core.skia.recordPicture([]) as unknown as ReactivePictureHandle,
      }),
      update: () => true,
      unbind: () => true,
    };

    // Faithful native threshold gate: intermediate active frames are emitted ONLY when
    // |offsetY - lastDispatchedY| >= subscribedThreshold; Infinity suppresses ALL intermediate fling frames.
    const subscribedThresholds = new Map<number, number>();
    const lastEmittedY = new Map<number, number>();
    const scrollToCalls: number[] = [];
    let currentOffset: readonly [number, number] = [0, 0];
    let currentViewport: readonly [number, number] = [0, 0];
    let isAnimating = false;
    let nextScrollId = 1;
    let dispatchedIntermediateFlingEvents = 0;

    g.__lim_scroll = {
      create() {
        const id = nextScrollId++;
        lastEmittedY.set(id, 0);
        return id;
      },
      setBounds() {},
      scrollTo(_id, off) {
        currentOffset = off;
        scrollToCalls.push(off[1]);
      },
      animateTo(_id, target) {
        currentOffset = target;
        scrollToCalls.push(target[1]);
      },
      cancel() {},
      offset: () => currentOffset,
      subscribe(id, threshold) {
        subscribedThresholds.set(id, threshold ?? 0);
      },
      setEventThreshold(id, threshold) {
        subscribedThresholds.set(id, threshold);
      },
      unsubscribe(id) {
        subscribedThresholds.delete(id);
      },
      state: () => ({
        offset: currentOffset,
        targetOffset: currentOffset,
        viewport: currentViewport,
        content: currentViewport[1] > 0 ? [416, 6200] : [0, 0],
        maxOffset: currentViewport[1] > 0 ? [0, 5800] : [0, 0],
        active: isAnimating,
        dragging: false,
        animating: isAnimating,
      }),
      destroy(id) {
        subscribedThresholds.delete(id);
      },
    };

    const simulateNativeFlingFrame = (id: number, y: number): void => {
      currentOffset = [0, y];
      isAnimating = true;
      const threshold = subscribedThresholds.get(id) ?? Number.POSITIVE_INFINITY;
      const prev = lastEmittedY.get(id) ?? 0;
      if (Math.abs(y - prev) < threshold) {
        return; // Gated natively in Rust: 0 JS callbacks!
      }
      lastEmittedY.set(id, y);
      dispatchedIntermediateFlingEvents++;
      dispatchScrollStateEvents([
        {
          id,
          offset: [0, y],
          targetOffset: [0, 5000],
          viewport: [416, 400],
          content: [416, 6200],
          maxOffset: [0, 5800],
          reason: 'animation',
          active: true,
          settled: false,
        },
      ]);
    };

    // Mount standalone EpisodesTab with 120 parts backed by externalScroll whose controller
    // has ONLY EpisodesTab's auto-reveal subscriber (isolating EpisodesTab's exact threshold).
    const overlay = createTsOverlayStore(() => {});
    const watch = createWatchStore({ emitIntent: () => {}, overlay });
    const parts = Array.from({ length: 120 }, (_, i) => ({
      id: `p-${i + 1}`,
      pageNumber: i + 1,
      title: `Episode ${i + 1}`,
      durationMs: 120_000,
      active: i === 60,
    }));
    const proj: WatchProjection = {
      frame: { x: 0, y: 0, width: 416, height: 700, top: 0, bottom: 0 },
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
      stage: {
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
        pipSupported: false,
        locked: false,
        controlsVisible: false,
        drawerOpen: false,
        drawerSplit: false,
        boostActive: false,
        gesturesEnabled: true,
        title: '',
        posterAsset: '',
        aspectRatio: 'fit',
        mirrorHorizontal: false,
        positionMs: 0,
        durationMs: 120_000,
        bufferedMs: 0,
        scrubMs: null,
        scrubThumbAsset: '',
        scrubChapterTitle: '',
        speed: 1,
        volume: 1,
        muted: false,
        canNext: false,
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
        reduced: true,
        safeTop: 0,
        safeRight: 0,
        safeBottom: 0,
        safeLeft: 0,
      },
      detail: {
        videoId: 'BV1FLING0001',
        bvid: 'BV1FLING0001',
        aid: 1,
        partId: 'p-61',
        title: 'Long Series',
        description: '',
        coverAsset: '',
        authorMid: '1',
        authorName: 'UP',
        authorAvatarAsset: '',
        authorFans: 0,
        isOwnVideo: false,
        isFollowingAuthor: false,
        isPgc: false,
        seasonId: '',
        episodeId: '',
        seasonType: 0,
        pgcOptedIn: false,
        pgcFollowStatus: 0,
        viewCount: 0,
        danmakuCount: 0,
        likeCount: 0,
        coinCount: 0,
        favoriteCount: 0,
        shareCount: 0,
        pubdateMs: 0,
        liked: false,
        coined: 0,
        saved: false,
        inWatchLater: false,
        isOffline: false,
        isPreview: false,
        canInteract: true,
        staff: [],
        tags: [],
        tagsFailed: false,
      },
      activeTab: 'queue',
      availableTabs: ['queue'],
      resumePrompt: null,
      aiSummary: {
        available: false,
        loading: false,
        failed: false,
        unsupported: false,
        summary: '',
        outlines: [],
      },
      discussion: null,
      tracks: null,
      episodes: {
        activeList: 'parts',
        availableLists: ['parts'],
        queueEnabled: false,
        playMode: 'order',
        autoNext: true,
        currentPartIndex: 60,
        currentQueueIndex: -1,
        parts,
        episodes: [],
        seasons: [],
        sections: [],
        selectedSectionIndex: 0,
        chapters: [],
        queueItems: [],
      },
      related: { loading: false, failed: false, items: [] },
      showRelated: false,
      showSubtitles: false,
      showComments: false,
      showChapters: false,
      currentPositionMs: 0,
      initialScrollY: 0,
      scrollResetToken: 0,
    };
    watch.sync(proj);

    // Track threshold specifically passed by EpisodesTab's own subscribe() call
    const rawSubThresholds: number[] = [];
    const origSubscribe = g.__lim_scroll!.subscribe!;
    g.__lim_scroll!.subscribe = (id, threshold) => {
      origSubscribe(id, threshold);
    };

    let autoRevealSubThreshold: number | undefined;
    let episodesCallbackCount = 0;

    const app = mountLimApp(
      (s) => {
        const outerSlot = createSlot(s, SlotKind.Vec2, [0, 0]);
        const realCtrl = createScrollController(s, outerSlot.handle, { axes: 'vertical' });
        const wrappedCtrl: typeof realCtrl = {
          ...realCtrl,
          get id() {
            return realCtrl.id;
          },
          subscribe(listener, threshold) {
            rawSubThresholds.push(threshold ?? 0);
            if (threshold === Number.POSITIVE_INFINITY) {
              autoRevealSubThreshold = threshold;
              return realCtrl.subscribe((ev: ScrollStateEvent) => {
                episodesCallbackCount++;
                listener(ev);
              }, threshold);
            }
            return realCtrl.subscribe(listener, threshold);
          },
        };
        return EpisodesTab(s, {
          store: watch,
          overlay,
          width: () => 416,
          height: () => 400,
          paddingX: () => 16,
          primary: false,
          externalScroll: {
            controller: wrappedCtrl,
            scrollSlot: outerSlot.handle,
            contentTopOffset: () => 152,
            viewportHeight: () => 400,
          },
          palette: () => LIGHT_PALETTE,
          reduced: () => true,
          interactions,
        });
      },
      { viewport: 1, root },
    );
    flushAll();

    try {
      // EpisodesTab auto-reveal MUST register with Number.POSITIVE_INFINITY (NEVER 0!)
      expect(autoRevealSubThreshold).toBe(Number.POSITIVE_INFINITY);
      expect(rawSubThresholds).not.toContain(0);

      // Simulate a pure Infinity-only controller experiencing 120 frames of inertia fling -> 0 JS callbacks!
      const flingScope = createScope();
      const flingSlot = createSlot(flingScope, SlotKind.Vec2, [0, 0]);
      const flingCtrl = createScrollController(flingScope, flingSlot.handle, { axes: 'vertical' });
      let flingListenerCalls = 0;
      const unsubFling = flingCtrl.subscribe(() => {
        flingListenerCalls++;
      }, Number.POSITIVE_INFINITY);
      for (let frame = 1; frame <= 120; frame++) {
        simulateNativeFlingFrame(flingCtrl.id!, frame * 40);
      }
      expect(dispatchedIntermediateFlingEvents).toBe(0);
      expect(flingListenerCalls).toBe(0);
      unsubFling();
      flingScope.dispose();

      // While snap.animating === true, bounds events MUST NOT hijack scroll in tryReveal()
      currentViewport = [416, 400];
      isAnimating = true;
      scrollToCalls.length = 0;
      const epScrollId = 1;
      dispatchScrollStateEvents([
        {
          id: epScrollId,
          offset: [0, 100],
          targetOffset: [0, 2000],
          viewport: [416, 400],
          content: [416, 6200],
          maxOffset: [0, 5800],
          reason: 'bounds',
          active: true,
          settled: false,
        },
      ]);
      flushAll();
      expect(scrollToCalls).toHaveLength(0);

      // Once animation settles (animating = false, settled = true), tryReveal() runs and reveals part 61
      isAnimating = false;
      dispatchScrollStateEvents([
        {
          id: epScrollId,
          offset: [0, 0],
          targetOffset: [0, 0],
          viewport: [416, 400],
          content: [416, 6200],
          maxOffset: [0, 5800],
          reason: 'animation',
          active: false,
          settled: true,
        },
      ]);
      flushAll();
      expect(episodesCallbackCount).toBeGreaterThan(0);
      expect(scrollToCalls.length).toBeGreaterThanOrEqual(1);
      expect(scrollToCalls[scrollToCalls.length - 1]!).toBeGreaterThan(2000);
    } finally {
      app.unmount();
    }
    assertZeroLeaks(mock);
  });
});
