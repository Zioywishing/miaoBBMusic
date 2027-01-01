import { afterEach, describe, expect, test } from 'bun:test';
import { fixed, flushAll, mountLimApp, signal, type MountedLimApp } from '@lim/signals-runtime';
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
import {
  lookupCoverDecorEntry,
  type LimMediaImageGlobal,
  type MediaCoverDecorSpec,
} from '../../native/mediaImage';
import { resetMockTweens, stepMockTweens, type LimMotionGlobal } from '../../native/motion';
import {
  clearPrimaryScrolls,
  getPrimaryScrollId,
  type LimScrollGlobal,
  type ScrollCreateConfig,
} from '../../native/scroll';
import { emitUiIntent, setTestUiIntentSink, type UiIntent } from '../../native/uiIntents';
import { createMeStore, type MeRecentItem } from '../../stores/me';
import { Button, Card, ListRow } from '../../components';
import { DARK_PALETTE, LIGHT_PALETTE, color4f, edgeMargin } from '../../theme/tokens';
import { mountMePage, type MePageAddress } from './index';
import {
  ME_RECENT_HEADER_HEIGHT,
  ME_SHORTCUT_CARD_HEIGHT,
  MeView,
  computeRecentShelfMetrics,
  type MeFrame,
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

interface DimLike {
  readonly tag?: string;
  readonly value?: number;
}

function dimLength(dim: Dim | undefined): number | undefined {
  if (dim === undefined) return undefined;
  const raw = dim as unknown as DimLike;
  return raw.tag === 'length' ? raw.value : undefined;
}

function makeFrame(width: number, height: number): MeFrame {
  const edge = edgeMargin(width);
  const rail = width > 750 ? 60 + edge : 0;
  const left = edge + rail;
  const maxContent = width < 1280 ? 768 : 832;
  const available = Math.max(1, width - left - edge);
  const contentWidth = Math.min(available, maxContent);
  const x = left + (available - contentWidth) / 2;
  const top = edge;
  const bottom = width <= 750 ? 96 : 0;
  return {
    x,
    y: top,
    width: contentWidth,
    height: Math.max(1, height - top - bottom),
    top,
    bottom,
  };
}

function sampleRecentItems(): readonly MeRecentItem[] {
  return [
    {
      id: 'rec-video-1',
      title: '测试视频一 · 带分P进度',
      coverAsset: 'asset://cover/1',
      positionMs: 30_000,
      durationMs: 120_000,
      target: {
        kind: 'detail',
        videoId: 'BV1FIXTURE001',
        partId: 2,
        startMs: 30_000,
      },
    },
    {
      id: 'rec-live-2',
      title: '测试直播间二',
      coverAsset: 'asset://cover/2',
      positionMs: 0,
      durationMs: 0,
      target: {
        kind: 'live',
        roomId: 9876,
      },
    },
    {
      id: 'rec-article-3',
      title: '测试专栏三',
      coverAsset: 'asset://cover/3',
      positionMs: 0,
      durationMs: 0,
      target: {
        kind: 'articleNotice',
      },
    },
  ];
}

interface TestHarness {
  readonly mock: ReturnType<typeof createStrictMockLimCore>;
  readonly root: NodeHandle;
  readonly interactions: InteractionRegistry;
  readonly a11yNodes: Map<NodeHandle, LimA11yNodeSpec>;
  readonly activeScrolls: Set<number>;
  readonly scrollConfigs: Map<number, ScrollCreateConfig | undefined>;
  readonly activeElastics: Set<number>;
  readonly activeMediaBindings: Set<number>;
  readonly mediaBindingRecords: Map<
    number,
    {
      readonly assetKey: string;
      readonly role: string;
      readonly mediaKey?: string | undefined;
      readonly mediaTitle?: string | undefined;
      readonly mediaInstanceKey?: string | undefined;
      readonly hasCoverDecor: boolean;
      readonly coverDecor?: MediaCoverDecorSpec | null | undefined;
    }
  >;
  readonly activeCapabilities: Map<NodeHandle, number>;
  readonly elasticTargets: Array<{
    readonly id: number;
    readonly sx: number;
    readonly sy: number;
    readonly snapped: boolean;
  }>;
  findA11yNodes(predicate: (spec: LimA11yNodeSpec) => boolean): NodeHandle[];
  walkSubtree(node: NodeHandle): NodeHandle[];
  cleanup(): void;
}

function setupHarness(width = 390, height = 844): TestHarness {
  const mock = createStrictMockLimCore();
  g.__lim_core = mock.core;
  const root = mock.core.engine.createViewport(1, { width, height }, 2);

  const a11yNodes = new Map<NodeHandle, LimA11yNodeSpec>();
  const activeCapabilities = new Map<NodeHandle, number>();
  const activeScrolls = new Set<number>();
  const scrollConfigs = new Map<number, ScrollCreateConfig | undefined>();
  const activeElastics = new Set<number>();
  const activeMediaBindings = new Set<number>();
  const mediaBindingRecords = new Map<
    number,
    {
      readonly assetKey: string;
      readonly role: string;
      readonly mediaKey?: string | undefined;
      readonly mediaTitle?: string | undefined;
      readonly mediaInstanceKey?: string | undefined;
      readonly hasCoverDecor: boolean;
      readonly coverDecor?: MediaCoverDecorSpec | null | undefined;
    }
  >();
  const elasticTargets: Array<{
    readonly id: number;
    readonly sx: number;
    readonly sy: number;
    readonly snapped: boolean;
  }> = [];

  let nextScrollId = 1;
  let nextElasticId = 1;
  let nextMediaId = 1;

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
      scrollConfigs.set(id, config);
      return id;
    },
    setBounds() {},
    scrollTo() {},
    animateTo() {},
    cancel() {},
    offset: () => [0, 0] as const,
    destroy(id) {
      activeScrolls.delete(id);
      scrollConfigs.delete(id);
    },
  };

  const elasticSlots = new Map<
    number,
    {
      readonly slot: Parameters<LimMotionGlobal['createElastic']>[0];
      readonly px: number;
      readonly py: number;
    }
  >();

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
    createSpring: () => 0,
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
      elasticTargets.push({ id, sx, sy, snapped: false });
      writeElasticMatrix(id, sx, sy, tx, ty);
    },
    impulseElastic() {},
    snapElastic(id, sx, sy, tx, ty) {
      elasticTargets.push({ id, sx, sy, snapped: true });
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
    bind(_node, assetKey, role, _imageSlot, _alphaSlot, opts) {
      const id = nextMediaId++;
      activeMediaBindings.add(id);
      mediaBindingRecords.set(id, {
        assetKey,
        role,
        mediaKey: opts?.mediaKey,
        mediaTitle: opts?.mediaTitle,
        mediaInstanceKey: opts?.mediaInstanceKey,
        hasCoverDecor: opts?.coverDecor !== undefined && opts?.coverDecor !== null,
        coverDecor: opts?.coverDecor,
      });
      const picture = mock.core.skia.recordPicture([]) as unknown as ReactivePictureHandle;
      return { id, picture };
    },
    update(id, assetKey, role, opts) {
      if (!activeMediaBindings.has(id)) return false;
      mediaBindingRecords.set(id, {
        assetKey,
        role,
        mediaKey: opts?.mediaKey,
        mediaTitle: opts?.mediaTitle,
        mediaInstanceKey: opts?.mediaInstanceKey,
        hasCoverDecor: opts?.coverDecor !== undefined && opts?.coverDecor !== null,
        coverDecor: opts?.coverDecor,
      });
      return true;
    },
    unbind(id) {
      mediaBindingRecords.delete(id);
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
      if (predicate(spec)) matches.push(node);
    }
    return matches;
  }

  function cleanup(): void {
    resetMockTweens();
    setTestUiIntentSink(null);
    clearPrimaryScrolls();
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
    activeScrolls,
    scrollConfigs,
    activeElastics,
    activeMediaBindings,
    mediaBindingRecords,
    activeCapabilities,
    elasticTargets,
    findA11yNodes,
    walkSubtree,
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

describe('MeStore domain state & semantic intents', () => {
  test('derives guest vs authenticated profile and loading / loaded / hidden recent states', () => {
    const intents: UiIntent[] = [];
    const store = createMeStore((intent) => intents.push(intent));

    expect(store.profile()).toEqual({
      guest: true,
      title: '登录',
      caption: '登录后同步观看记录和收藏',
      mid: '0',
      avatarAsset: '',
    });
    expect(store.showRecent()).toBeFalse();
    expect(store.recentPending()).toBeFalse();
    expect(store.recentItems()).toEqual([]);
    expect(store.shortcuts().map((s) => s.dest)).toEqual([
      'history',
      'favorites',
      'later',
      'downloads',
    ]);
    expect(store.settingsLinks().map((l) => l.dest)).toEqual(['plugins', 'settings']);

    // Loading skeleton state
    store.sync({
      authenticated: true,
      userId: '123456',
      empty: true,
      pending: true,
      me: { name: '喵春', avatarAsset: 'asset://avatar/123456', recent: [] },
    });
    expect(store.profile()).toEqual({
      guest: false,
      title: '喵春',
      caption: '查看个人主页',
      mid: '123456',
      avatarAsset: 'asset://avatar/123456',
    });
    expect(store.showRecent()).toBeTrue();
    expect(store.recentPending()).toBeTrue();

    // Loaded state with items + fallback empty name
    const items = sampleRecentItems();
    store.sync({
      authenticated: true,
      userId: '18446744073709551615',
      empty: false,
      pending: false,
      me: { name: '   ', avatarAsset: 'asset://avatar/max', recent: items },
    });
    expect(store.profile()).toEqual({
      guest: false,
      title: '我的账号',
      caption: '查看个人主页',
      mid: '18446744073709551615',
      avatarAsset: 'asset://avatar/max',
    });
    expect(store.showRecent()).toBeTrue();
    expect(store.recentPending()).toBeFalse();
    expect(store.recentItems()).toHaveLength(3);

    // Empty idle state hides recent shelf
    store.sync({
      authenticated: false,
      userId: '0',
      empty: true,
      pending: false,
    });
    expect(store.profile().guest).toBeTrue();
    expect(store.showRecent()).toBeFalse();
    expect(store.recentPending()).toBeFalse();
    expect(intents).toEqual([]);

    // reset() clears authenticated user, recent list, pending, and loadFailure
    store.sync(
      {
        authenticated: true,
        userId: '999',
        empty: false,
        pending: true,
        me: { name: '测试', avatarAsset: 'm:9', recent: items },
      },
      { phase: 'refresh', message: '失败', retryable: true },
    );
    expect(store.profile().guest).toBeFalse();
    expect(store.recentItems()).toHaveLength(3);
    expect(store.loadFailure()).not.toBeNull();

    store.reset();
    expect(store.profile()).toEqual({
      guest: true,
      title: '登录',
      caption: '登录后同步观看记录和收藏',
      mid: '0',
      avatarAsset: '',
    });
    expect(store.pending()).toBeFalse();
    expect(store.showRecent()).toBeFalse();
    expect(store.recentItems()).toEqual([]);
    expect(store.loadFailure()).toBeNull();
  });

  test('dispatches all five semantic intent categories accurately', () => {
    const intents: UiIntent[] = [];
    const store = createMeStore((intent) => intents.push(intent));

    // 1. Profile -> login (guest), space numeric mid, space large u64 mid
    store.openProfile();
    store.sync({
      authenticated: true,
      userId: '42',
      empty: true,
      pending: false,
      me: { name: 'UP', avatarAsset: '', recent: [] },
    });
    store.openProfile();
    store.sync({
      authenticated: true,
      userId: '18446744073709551615',
      empty: true,
      pending: false,
      me: { name: 'BigMid', avatarAsset: '', recent: [] },
    });
    store.openProfile();

    // 2. Shortcuts
    store.openShortcut('history');
    store.openShortcut('favorites');
    store.openShortcut('later');
    store.openShortcut('downloads');

    // 3. Settings links
    store.openSettingsLink('plugins');
    store.openSettingsLink('settings');

    // 4. All history
    store.openAllHistory();

    // 5. Recent targets (detail w/ partId, detail w/o partId, live, articleNotice, none)
    const [videoItem, liveItem, articleItem] = sampleRecentItems();
    store.openRecent(videoItem!);
    store.openRecent({
      id: 'rec-video-no-part',
      title: '无分P视频',
      coverAsset: 'asset://cover/4',
      positionMs: 0,
      durationMs: 60_000,
      target: { kind: 'detail', videoId: 'BV1NOPART', startMs: 0 },
    });
    store.openRecent(liveItem!);
    store.openRecent(articleItem!);
    store.openRecent({
      id: 'rec-none',
      title: '失效条目',
      coverAsset: '',
      positionMs: 0,
      durationMs: 0,
      target: { kind: 'none' },
    });

    expect(intents).toEqual([
      { kind: 'go', route: 'login' },
      { kind: 'go', route: 'space', params: { mid: 42 } },
      { kind: 'go', route: 'space', params: { mid: '18446744073709551615' } },
      { kind: 'go', route: 'history' },
      { kind: 'go', route: 'favorites' },
      { kind: 'go', route: 'later' },
      { kind: 'go', route: 'downloads' },
      { kind: 'go', route: 'plugins' },
      { kind: 'go', route: 'settings' },
      { kind: 'go', route: 'history' },
      {
        kind: 'go',
        route: 'detail',
        params: { videoId: 'BV1FIXTURE001', partId: 2, startMs: 30_000 },
      },
      { kind: 'go', route: 'detail', params: { videoId: 'BV1NOPART', startMs: 0 } },
      { kind: 'go', route: 'live', params: { roomId: 9876 } },
      { kind: 'run', command: 'history.articleNotice' },
    ]);
  });
});

describe('MeView pure TS Signals rendering, layout, interaction & lifecycle', () => {
  test('mounts across phone/tablet/desktop breakpoints, switches themes, and honors reducedMotion', () => {
    const harness = setupHarness(390, 844);
    activeHarness = harness;

    const width = signal(390);
    const height = signal(844);
    const viewportHeight = signal(844);
    const frame = signal<MeFrame>(makeFrame(390, 844));
    const dark = signal(false);
    const reduced = signal(false);

    const intents: UiIntent[] = [];
    const store = createMeStore((intent) => intents.push(intent), {
      authenticated: true,
      userId: '10086',
      empty: false,
      pending: false,
      me: {
        name: '喵春',
        avatarAsset: 'asset://avatar/10086',
        recent: sampleRecentItems(),
      },
    });

    activeApp = mountLimApp(
      (scope) =>
        MeView(scope, {
          width,
          height,
          viewportHeight,
          frame,
          dark,
          reduced,
          store,
          interactions: harness.interactions,
        }),
      { viewport: 1, root: harness.root },
    );
    flushAll();

    // Verify 4-column Taffy CSS Grid exists inside shortcuts card with radius 20.
    const allNodes = harness.walkSubtree(harness.root);
    const gridNodes = allNodes.filter((n) => {
      const st = harness.mock.getNodeStyle(n);
      return st?.display === harness.mock.core.taffy.Display.Grid;
    });
    expect(gridNodes).toHaveLength(1);
    const gridStyle = harness.mock.getNodeStyle(gridNodes[0]!);
    expect(gridStyle?.gridTemplateColumns).toHaveLength(4);
    expect(dimLength(gridStyle?.size?.height)).toBe(ME_SHORTCUT_CARD_HEIGHT);

    // Verify light surface color on shortcut card, then switch to dark theme.
    const shortcutCardNode = harness.mock.core.engine.parent(gridNodes[0]!)!;
    const lightVisual = harness.mock.getNodeVisual(shortcutCardNode);
    expect(lightVisual?.shape).toMatchObject({ kind: 'SelfRRect', radius: 20 });
    expect(lightVisual?.underlay?.[0]).toMatchObject({
      op: 'shape',
      paint: { color: color4f(LIGHT_PALETTE.surface) },
    });

    dark(true);
    flushAll();
    const darkVisual = harness.mock.getNodeVisual(shortcutCardNode);
    expect(darkVisual?.underlay?.[0]).toMatchObject({
      op: 'shape',
      paint: { color: color4f(DARK_PALETTE.surface) },
    });

    // Resize through tablet (1138x711) and desktop (1360x800).
    for (const [w, h, expectedProfileH, expectedGap] of [
      [390, 844, 64, 24],
      [1138, 711, 72, 24],
      [1360, 800, 72, 32],
    ] as const) {
      width(w);
      height(h);
      viewportHeight(h);
      frame(makeFrame(w, h));
      flushAll();

      const outerScroll = harness.mock.core.engine.children(harness.root)[0]!;
      const outerContent = harness.mock.core.engine.children(outerScroll)[0]!;
      const contentStyle = harness.mock.getNodeStyle(outerContent);
      const gapVal = (contentStyle?.gap?.height as unknown as DimLike | undefined)?.value;
      expect(gapVal).toBe(expectedGap);

      const profileNode = harness.mock.core.engine.children(outerContent)[0]!;
      expect(dimLength(harness.mock.getNodeStyle(profileNode)?.size?.height)).toBe(
        expectedProfileH,
      );
    }

    // Verify CoverCard tactile scale matrix responds to press/hover and locks to identity on reducedMotion.
    const coverCardNodes = harness.findA11yNodes(
      (spec) => spec.role === A11yRole.Button && spec.label === '测试视频一 · 带分P进度',
    );
    expect(coverCardNodes).toHaveLength(1);
    const firstCardNode = coverCardNodes[0]!;
    const coverContainer = harness.mock.core.engine.children(firstCardNode)[0]!;
    const coverTransform = harness.mock.getNodeVisual(coverContainer)?.transform;
    expect(coverTransform).toBeDefined();
    const isMatrixSlot = (v: unknown): v is SlotHandle<'matrix'> =>
      typeof v === 'object' && v !== null && '__limBrand' in v;
    expect(isMatrixSlot(coverTransform)).toBeTrue();

    if (isMatrixSlot(coverTransform)) {
      // Hover -> 120ms ease tween towards 1.009
      harness.interactions.dispatchHover(firstCardNode);
      flushAll();
      stepMockTweens(0.06);
      const midHoverMat = harness.mock.core.engine.getSlot(coverTransform);
      expect(midHoverMat[0]).toBeGreaterThan(1.0);
      expect(midHoverMat[0]).toBeLessThan(1.009);
      stepMockTweens(0.08);
      const hoverMat = harness.mock.core.engine.getSlot(coverTransform);
      expect(hoverMat[0]).toBeCloseTo(1.009, 4);
      expect(hoverMat[4]).toBeCloseTo(1.009, 4);

      // Press -> 120ms ease tween towards 0.984
      harness.interactions.dispatchPress(firstCardNode, true, 1);
      flushAll();
      stepMockTweens(0.14);
      const pressMat = harness.mock.core.engine.getSlot(coverTransform);
      expect(pressMat[0]).toBeCloseTo(0.984, 4);
      expect(pressMat[4]).toBeCloseTo(0.984, 4);

      // Enable reducedMotion -> snaps back to exact identity matrix [1,0,0,0,1,0,0,0,1]
      reduced(true);
      flushAll();
      const reducedMat = harness.mock.core.engine.getSlot(coverTransform);
      expect(reducedMat).toEqual([1, 0, 0, 0, 1, 0, 0, 0, 1]);

      // Release and press again under reducedMotion -> stays exact identity matrix
      harness.interactions.dispatchPress(firstCardNode, false, 1);
      harness.interactions.dispatchHover([]);
      harness.interactions.dispatchPress(firstCardNode, true, 2);
      flushAll();
      expect(harness.mock.core.engine.getSlot(coverTransform)).toEqual([1, 0, 0, 0, 1, 0, 0, 0, 1]);
      harness.interactions.dispatchPress(firstCardNode, false, 2);
    }
  });

  test('maintains exact zero height jump from skeleton to loaded state across all breakpoints', () => {
    for (const [w, h] of [
      [390, 844],
      [1138, 711],
      [1360, 800],
    ] as const) {
      const harness = setupHarness(w, h);
      activeHarness = harness;

      const frameVal = makeFrame(w, h);
      const width = signal(w);
      const height = signal(h);
      const viewportHeight = signal(h);
      const frame = signal<MeFrame>(frameVal);
      const dark = signal(false);
      const reduced = signal(false);

      const store = createMeStore(() => {}, {
        authenticated: true,
        userId: '1',
        empty: true,
        pending: true,
        me: { name: '喵春', avatarAsset: '', recent: [] },
      });

      const app = mountLimApp(
        (scope) =>
          MeView(scope, {
            width,
            height,
            viewportHeight,
            frame,
            dark,
            reduced,
            store,
            interactions: harness.interactions,
          }),
        { viewport: 1, root: harness.root },
      );
      activeApp = app;
      flushAll();

      const measureRecentSection = () => {
        const outerScroll = harness.mock.core.engine.children(harness.root)[0]!;
        const outerContent = harness.mock.core.engine.children(outerScroll)[0]!;
        // Children: [profile, shortcuts, recent, settings]
        const recentSectionNode = harness.mock.core.engine.children(outerContent)[2]!;
        const [headerNode, hScrollNode] = harness.mock.core.engine.children(recentSectionNode);
        const headerH = dimLength(harness.mock.getNodeStyle(headerNode!)?.size?.height) ?? 0;
        const shelfH = dimLength(harness.mock.getNodeStyle(hScrollNode!)?.size?.height) ?? 0;
        const hScrollContent = harness.mock.core.engine.children(hScrollNode!)[0]!;
        const stripRow = harness.mock.core.engine.children(hScrollContent)[0]!;
        const stripH = dimLength(harness.mock.getNodeStyle(stripRow!)?.size?.height) ?? 0;
        const itemHeights = harness.mock.core.engine
          .children(stripRow!)
          .map((child) => dimLength(harness.mock.getNodeStyle(child)?.size?.height) ?? 0);
        const itemWidths = harness.mock.core.engine
          .children(stripRow!)
          .map((child) => dimLength(harness.mock.getNodeStyle(child)?.size?.width) ?? 0);
        return {
          headerH,
          shelfH,
          stripH,
          totalH: headerH + shelfH,
          itemHeights,
          itemWidths,
        };
      };

      const expected = computeRecentShelfMetrics(w, frameVal.width);
      const loadingMetrics = measureRecentSection();
      expect(loadingMetrics.headerH).toBe(ME_RECENT_HEADER_HEIGHT);
      expect(loadingMetrics.shelfH).toBeCloseTo(expected.shelfHeight, 4);
      expect(loadingMetrics.stripH).toBeCloseTo(expected.shelfHeight, 4);
      expect(loadingMetrics.itemHeights).toHaveLength(4);
      for (const itemH of loadingMetrics.itemHeights) {
        expect(itemH).toBeCloseTo(expected.shelfHeight, 4);
      }

      // Transition from loading skeleton -> loaded cards
      store.sync({
        authenticated: true,
        userId: '1',
        empty: false,
        pending: false,
        me: { name: '喵春', avatarAsset: '', recent: sampleRecentItems() },
      });
      flushAll();

      const loadedMetrics = measureRecentSection();
      expect(loadedMetrics.headerH).toBe(loadingMetrics.headerH);
      expect(Math.abs(loadedMetrics.shelfH - loadingMetrics.shelfH)).toBeLessThan(0.001);
      expect(Math.abs(loadedMetrics.stripH - loadingMetrics.stripH)).toBeLessThan(0.001);
      expect(Math.abs(loadedMetrics.totalH - loadingMetrics.totalH)).toBeLessThan(0.001);
      expect(loadedMetrics.itemHeights).toHaveLength(3);
      for (const itemH of loadedMetrics.itemHeights) {
        expect(Math.abs(itemH - loadingMetrics.itemHeights[0]!)).toBeLessThan(0.001);
      }
      for (const itemW of loadedMetrics.itemWidths) {
        expect(Math.abs(itemW - loadingMetrics.itemWidths[0]!)).toBeLessThan(0.001);
      }

      app.unmount();
      activeApp = null;
      harness.cleanup();
      activeHarness = null;
    }
  });

  test('dispatches every interactive click via InteractionRegistry and leaks zero resources after unmount', () => {
    const harness = setupHarness(1138, 711);
    activeHarness = harness;

    const width = signal(1138);
    const height = signal(711);
    const viewportHeight = signal(711);
    const frame = signal<MeFrame>(makeFrame(1138, 711));
    const dark = signal(false);
    const reduced = signal(false);

    const intents: UiIntent[] = [];
    const store = createMeStore((intent) => intents.push(intent), {
      authenticated: true,
      userId: '7788',
      empty: false,
      pending: false,
      me: {
        name: '喵春',
        avatarAsset: 'asset://avatar/7788',
        recent: sampleRecentItems(),
      },
    });

    const app = mountLimApp(
      (scope) =>
        MeView(scope, {
          width,
          height,
          viewportHeight,
          frame,
          dark,
          reduced,
          store,
          interactions: harness.interactions,
        }),
      { viewport: 1, root: harness.root },
    );
    activeApp = app;
    flushAll();

    expect(harness.activeScrolls.size).toBe(2); // outer vertical + recent horizontal
    expect(harness.activeElastics.size).toBe(0); // CoverCards use 120ms ease Matrix tweens (P1-07)
    expect(harness.activeMediaBindings.size).toBe(4); // 1 profile avatar + 3 recent covers
    const recentBindings = Array.from(harness.mediaBindingRecords.values()).filter(
      (rec) => rec.role === 'cover',
    );
    expect(recentBindings).toHaveLength(3);
    expect(recentBindings[0]).toMatchObject({
      mediaKey: 'BV1FIXTURE001',
      mediaTitle: '测试视频一 · 带分P进度',
      mediaInstanceKey: 'me:recent:0',
      hasCoverDecor: false,
    });
    expect(recentBindings[1]).toMatchObject({
      mediaKey: undefined,
      mediaTitle: '测试直播间二',
      mediaInstanceKey: 'me:recent:1',
      hasCoverDecor: false,
    });

    // P0-08: Pure-TS CoverOverlayDecorSpec registry holds Me recent specs with 110/255 white track.
    const recentDecor0 = lookupCoverDecorEntry(['me:recent:0', 'BV1FIXTURE001']);
    expect(recentDecor0?.spec).toMatchObject({
      progress: 0.25,
      progressColor: color4f('#ffffff'),
      progressTrackColor: color4f('#ffffff', 110 / 255),
    });
    const recentDecor1 = lookupCoverDecorEntry(['me:recent:1']);
    expect(recentDecor1?.spec.progressTrackColor).toBeUndefined();

    // P0-08: Verify <CoverOverlayDecor> progress bar node inside first recent CoverCard uses
    // 110/255 white track matching Me specification.
    const firstRecentCard = harness.findA11yNodes(
      (spec) => spec.role === A11yRole.Button && spec.label === '测试视频一 · 带分P进度',
    )[0]!;
    const firstRecentCoverBox = harness.mock.core.engine.children(firstRecentCard)[0]!;
    const progressBarNode = harness.walkSubtree(firstRecentCoverBox).find((child) => {
      const vis = harness.mock.getNodeVisual(child);
      return (vis?.content?.length ?? 0) === 2;
    });
    expect(progressBarNode).toBeDefined();
    const progressOps = harness.mock.getNodeVisual(progressBarNode!)?.content;
    expect(progressOps?.[0]).toMatchObject({
      op: 'shape',
      paint: { color: color4f('#ffffff', 110 / 255) },
    });
    expect(progressOps?.[1]).toMatchObject({
      op: 'shape',
      paint: { color: color4f('#ffffff') },
    });

    const clickByLabel = (label: string): NodeHandle => {
      const nodes = harness.findA11yNodes(
        (spec) => spec.role === A11yRole.Button && spec.label === label,
      );
      expect(nodes).toHaveLength(1);
      const target = nodes[0]!;
      expect(harness.interactions.dispatchClick(target)).toBeTrue();
      return target;
    };

    const clickedNodes: NodeHandle[] = [
      clickByLabel('喵春'),
      clickByLabel('历史'),
      clickByLabel('收藏'),
      clickByLabel('稍后再看'),
      clickByLabel('离线缓存'),
      clickByLabel('全部'),
      clickByLabel('测试视频一 · 带分P进度'),
      clickByLabel('测试直播间二'),
      clickByLabel('测试专栏三'),
      clickByLabel('插件管理'),
      clickByLabel('设置'),
    ];

    expect(intents).toEqual([
      { kind: 'go', route: 'space', params: { mid: 7788 } },
      { kind: 'go', route: 'history' },
      { kind: 'go', route: 'favorites' },
      { kind: 'go', route: 'later' },
      { kind: 'go', route: 'downloads' },
      { kind: 'go', route: 'history' },
      {
        kind: 'go',
        route: 'detail',
        params: { videoId: 'BV1FIXTURE001', partId: 2, startMs: 30_000 },
      },
      { kind: 'go', route: 'live', params: { roomId: 9876 } },
      { kind: 'run', command: 'history.articleNotice' },
      { kind: 'go', route: 'plugins' },
      { kind: 'go', route: 'settings' },
    ]);

    // Unmount entire page scope -> ZERO leaks across nodes, slots, pictures, controllers, a11y, interactions!
    app.unmount();
    activeApp = null;
    flushAll();

    expect(harness.mock.liveNodeCount()).toBe(1); // only host-owned viewport root
    expect(harness.mock.core.engine.slotCount()).toBe(0);
    expect(harness.mock.livePictureCount()).toBe(0);
    expect(harness.mock.liveEffectCount()).toBe(0);
    expect(harness.mock.liveReactiveCount()).toBe(0);
    expect(harness.activeScrolls.size).toBe(0);
    expect(harness.activeElastics.size).toBe(0);
    expect(harness.activeMediaBindings.size).toBe(0);
    expect(
      Array.from(harness.a11yNodes.values()).filter((spec) => spec.role === A11yRole.Button),
    ).toHaveLength(0);
    expect(
      Array.from(harness.a11yNodes.keys()).filter((node) =>
        harness.mock.core.engine.containsNode(node),
      ),
    ).toHaveLength(0);
    expect(harness.activeCapabilities.size).toBe(0);

    // Stale clicks on previously mounted handles must NOT fire any callbacks after unmount.
    intents.length = 0;
    for (const staleNode of clickedNodes) {
      expect(harness.interactions.dispatchClick(staleNode)).toBeFalse();
    }
    expect(intents).toEqual([]);
  });

  test('composite primitives Card, Button, and ListRow handle variants, disabled state, dividers, and cleanup', () => {
    const harness = setupHarness(400, 600);
    activeHarness = harness;

    const palette = signal(LIGHT_PALETTE);
    const reduced = signal(false);
    const disabled = signal(true);
    const events: string[] = [];

    const app = mountLimApp(
      (scope) =>
        Card(
          scope,
          {
            palette,
            width: 320,
            height: 200,
            outlined: true,
            padding: 12,
          },
          Button(scope, {
            variant: 'primary',
            label: fixed('主操作'),
            icon: fixed('check'),
            disabled,
            palette,
            interactions: harness.interactions,
            reduced,
            onClick: () => events.push('primary'),
          }),
          Button(scope, {
            variant: 'secondary',
            label: fixed('次操作'),
            palette,
            interactions: harness.interactions,
            reduced,
            onClick: () => events.push('secondary'),
          }),
          ListRow(scope, {
            icon: fixed('settings'),
            label: fixed('外观设置'),
            value: fixed('跟随系统'),
            showDivider: true,
            palette,
            interactions: harness.interactions,
            reduced,
            onClick: () => events.push('row'),
          }),
        ),
      { viewport: 1, root: harness.root },
    );
    activeApp = app;
    flushAll();

    // Card has fill + 1dp stroke underlay ops
    const cardNode = harness.mock.core.engine.children(harness.root)[0]!;
    const cardVisual = harness.mock.getNodeVisual(cardNode);
    expect(cardVisual?.shape).toMatchObject({ kind: 'SelfRRect', radius: 20 });
    expect(cardVisual?.underlay).toHaveLength(2);

    // Disabled primary button ignores clicks until re-enabled
    const primaryBtn = harness.findA11yNodes(
      (spec) => spec.role === A11yRole.Button && spec.label === '主操作',
    )[0]!;
    const secondaryBtn = harness.findA11yNodes(
      (spec) => spec.role === A11yRole.Button && spec.label === '次操作',
    )[0]!;
    const listRow = harness.findA11yNodes(
      (spec) => spec.role === A11yRole.Button && spec.label === '外观设置',
    )[0]!;

    harness.interactions.dispatchClick(primaryBtn);
    expect(events).toEqual([]);

    disabled(false);
    flushAll();
    harness.interactions.dispatchClick(primaryBtn);
    harness.interactions.dispatchClick(secondaryBtn);
    harness.interactions.dispatchClick(listRow);
    expect(events).toEqual(['primary', 'secondary', 'row']);

    app.unmount();
    activeApp = null;
    flushAll();
    expect(harness.mock.liveNodeCount()).toBe(1);
    expect(harness.mock.core.engine.slotCount()).toBe(0);
    expect(harness.mock.livePictureCount()).toBe(0);
    expect(harness.activeCapabilities.size).toBe(0);
  });

  test('registers only the outer vertical ScrollView as primary scroll (never the horizontal recent shelf)', () => {
    const harness = setupHarness(390, 844);
    activeHarness = harness;

    const width = signal(390);
    const height = signal(844);
    const viewportHeight = signal(844);
    const frame = signal<MeFrame>(makeFrame(390, 844));
    const dark = signal(false);
    const reduced = signal(false);

    const store = createMeStore(() => {}, {
      authenticated: true,
      userId: '10086',
      empty: false,
      pending: false,
      me: {
        name: '喵春',
        avatarAsset: 'asset://avatar/10086',
        recent: sampleRecentItems(),
      },
    });

    activeApp = mountLimApp(
      (scope) =>
        MeView(scope, {
          width,
          height,
          viewportHeight,
          frame,
          dark,
          reduced,
          store,
          interactions: harness.interactions,
        }),
      { viewport: 1, root: harness.root },
    );
    flushAll();

    expect(harness.activeScrolls.size).toBe(2);
    const verticalIds = Array.from(harness.scrollConfigs.entries())
      .filter(([, cfg]) => cfg?.axes === 'vertical')
      .map(([id]) => id);
    const horizontalIds = Array.from(harness.scrollConfigs.entries())
      .filter(([, cfg]) => cfg?.axes === 'horizontal')
      .map(([id]) => id);
    expect(verticalIds).toHaveLength(1);
    expect(horizontalIds).toHaveLength(1);
    expect(getPrimaryScrollId()).toBe(verticalIds[0]!);
    expect(getPrimaryScrollId()).not.toBe(horizontalIds[0]!);

    // Hide and re-mount horizontal recent shelf: primary scroll MUST stay the outer vertical ScrollView
    store.sync({
      authenticated: true,
      userId: '10086',
      empty: true,
      pending: false,
      me: { name: '喵春', avatarAsset: '', recent: [] },
    });
    flushAll();
    expect(harness.activeScrolls.size).toBe(1);
    expect(getPrimaryScrollId()).toBe(verticalIds[0]!);

    store.sync({
      authenticated: true,
      userId: '10086',
      empty: false,
      pending: false,
      me: { name: '喵春', avatarAsset: '', recent: sampleRecentItems() },
    });
    flushAll();
    expect(harness.activeScrolls.size).toBe(2);
    expect(getPrimaryScrollId()).toBe(verticalIds[0]!);

    activeApp.unmount();
    activeApp = null;
    flushAll();
    expect(getPrimaryScrollId()).toBeNull();
  });

  test('mountMePage renders RetryState for initial (empty) and refresh LoadFailure and emits typed retry intents', () => {
    const harness = setupHarness(1138, 711);
    activeHarness = harness;

    const intents: UiIntent[] = [];
    setTestUiIntentSink((intent) => intents.push(intent));

    const makeAddress = (opts: {
      readonly empty: boolean;
      readonly recent: readonly MeRecentItem[];
      readonly loadFailure: MePageAddress['loadFailure'];
    }): MePageAddress => ({
      w: 1138,
      h: 711,
      viewportHeight: 711,
      dpr: 2,
      top: 0,
      bottom: 0,
      mini: 0,
      route: 'me',
      params: null,
      settings: null,
      systemDark: false,
      fullscreen: false,
      reduced: false,
      loading: false,
      failed: opts.loadFailure !== null && opts.loadFailure !== undefined,
      loadFailure: opts.loadFailure,
      generation: '1',
      snapshot: {
        frame: makeFrame(1138, 711),
        empty: opts.empty,
        hasGrid: false,
        next: false,
        pending: false,
        authenticated: true,
        userId: '7788',
        me: {
          name: '喵春',
          avatarAsset: 'asset://avatar/7788',
          recent: opts.recent,
        },
      },
    });

    // 1. Initial failure with no loaded data -> shows RetryState and suppresses recent shelf
    const initialAddr = makeAddress({
      empty: true,
      recent: [],
      loadFailure: { phase: 'initial', message: '个人主页加载失败', retryable: true },
    });
    const addrSig = signal<MePageAddress>(initialAddr);
    const dark = signal(false);
    const reduced = signal(false);
    let mountedRef: ReturnType<typeof mountMePage> | null = null;

    activeApp = mountLimApp(
      (scope) => {
        mountedRef = mountMePage(scope, {
          address: addrSig,
          dark,
          reduced,
          interactions: harness.interactions,
          stores: { me: createMeStore(emitUiIntent) },
        });
        return mountedRef.node;
      },
      { viewport: 1, root: harness.root },
    );
    flushAll();

    expect(
      harness.findA11yNodes((s) => s.role === A11yRole.Heading && s.label === '加载失败'),
    ).toHaveLength(1);
    expect(harness.findA11yNodes((s) => s.label === '个人主页加载失败')).toHaveLength(1);
    expect(
      harness.findA11yNodes((s) => s.role === A11yRole.Heading && s.label === '最近观看'),
    ).toHaveLength(0);

    const initialRetry = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '重试',
    )[0]!;
    expect(harness.interactions.dispatchClick(initialRetry)).toBeTrue();
    expect(intents).toEqual([{ kind: 'retry', phase: 'initial' }]);
    intents.length = 0;

    // 2. Refresh failure with loaded recent items -> shows top banner and preserves recent shelf
    const refreshAddr = makeAddress({
      empty: false,
      recent: sampleRecentItems(),
      loadFailure: { phase: 'refresh', message: '刷新最近观看失败', retryable: true },
    });
    addrSig(refreshAddr);
    mountedRef!.sync(refreshAddr);
    flushAll();

    expect(
      harness.findA11yNodes((s) => s.role === A11yRole.Heading && s.label === '刷新失败'),
    ).toHaveLength(1);
    expect(harness.findA11yNodes((s) => s.label === '刷新最近观看失败')).toHaveLength(1);
    expect(
      harness.findA11yNodes((s) => s.role === A11yRole.Heading && s.label === '最近观看'),
    ).toHaveLength(1);

    const refreshRetry = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '重试',
    )[0]!;
    expect(harness.interactions.dispatchClick(refreshRetry)).toBeTrue();
    expect(intents).toEqual([{ kind: 'retry', phase: 'refresh' }]);

    activeApp.unmount();
    activeApp = null;
    flushAll();
    expect(getPrimaryScrollId()).toBeNull();
    expect(harness.mock.liveNodeCount()).toBe(1);
    expect(harness.mock.core.engine.slotCount()).toBe(0);
    expect(harness.activeScrolls.size).toBe(0);
  });
});
