import { afterEach, describe, expect, test } from 'bun:test';
import {
  batch,
  flushAll,
  flushDeferredDisposals,
  mountLimApp,
  signal,
  type MountedLimApp,
} from '@lim/signals-runtime';
import {
  HitMode,
  type LimCoreGlobal,
  type Matrix3,
  type NodeHandle,
  type ReactivePictureHandle,
  type SlotHandle,
} from '@lim/ui-core';
import {
  A11yRole,
  DragPhase,
  InteractionRegistry,
  resetA11yRegistry,
  type LimA11yGlobal,
  type LimA11yNodeSpec,
  type LimHostIoGlobal,
  type PointerDetail,
} from '@lim/signals-widgets';
import { createStrictMockLimCore } from '../../../lim/bindings/js/signals-runtime/tests/mockLimCore';
import type {
  DownloadCandidateItem,
  PlayerDrawerProjection,
  TracksPanelProjection,
} from '../../contracts/drawer';
import type { PluginDetailItemProjection } from '../../contracts/plugins';
import type { LimExtensionPanelGlobal } from '../../native/extensionPanel';
import { observedLayoutCount } from '../../native/layoutMeasure';
import type { LimMotionGlobal } from '../../native/motion';
import { clearPrimaryScrolls, type LimScrollGlobal } from '../../native/scroll';
import { setTestUiIntentSink, type UiIntent } from '../../native/uiIntents';
import { createDownloadsPageStore } from '../../stores/downloads';
import { DRAWER_BATCH_DOWNLOAD_LIMIT, createDrawerStore } from '../../stores/drawer';
import { createTsOverlayStore } from '../../stores/overlay';
import { DARK_PALETTE, HIT_TARGET_MIN, color4f } from '../../theme/tokens';
import { DRAWER_SPLIT_WIDTH, PlayerDrawerHost, resolveDrawerLayoutMode } from './PlayerDrawerHost';
import { SubtitlesSection } from './SubtitlesSection';

interface TestGlobals {
  __lim_core?: LimCoreGlobal | undefined;
  __lim_host_io?: LimHostIoGlobal | undefined;
  __lim_a11y?: LimA11yGlobal | undefined;
  __lim_scroll?: LimScrollGlobal | undefined;
  __lim_motion?: LimMotionGlobal | undefined;
  __lim_extension_panel?: LimExtensionPanelGlobal | undefined;
}
const g = globalThis as unknown as TestGlobals;

interface PanelRec {
  readonly id: number;
  readonly node: NodeHandle;
  pluginId: string;
  mount?: string | undefined;
  revision?: number | undefined;
  readonly picture: ReactivePictureHandle;
}
interface TestHarness {
  readonly mock: ReturnType<typeof createStrictMockLimCore>;
  readonly root: NodeHandle;
  readonly interactions: InteractionRegistry;
  readonly activeScrolls: Set<number>;
  readonly activeSprings: Set<number>;
  readonly activeElastics: Set<number>;
  readonly activeCapabilities: Map<NodeHandle, number>;
  readonly activePanelBindings: Map<number, PanelRec>;
  readonly panelBindCalls: Array<{
    readonly id: number;
    readonly pluginId: string;
    readonly mount?: string | undefined;
    readonly revision?: number | undefined;
  }>;
  readonly lifecycleEvents: string[];
  findA11y(pred: (spec: LimA11yNodeSpec) => boolean): NodeHandle[];
  findButtons(label: string): NodeHandle[];
  findTexts(pred: (text: string) => boolean): string[];
  findScrimNodes(): NodeHandle[];
  cleanup(): void;
}

const makePointer = (x: number, y = 22): PointerDetail => ({
  pointerId: 1,
  device: 'mouse',
  phase: 'up',
  viewportPos: [x, y],
  downPos: [x, y],
  localPos: [x, y],
  timestampSecs: 1,
  shift: false,
  secondary: false,
});

function setupHarness(width = 1280, height = 800): TestHarness {
  const mock = createStrictMockLimCore();
  g.__lim_core = mock.core;
  const root = mock.core.engine.createViewport(1, { width, height }, 2);
  const a11yNodes = new Map<NodeHandle, LimA11yNodeSpec>();
  const activeCapabilities = new Map<NodeHandle, number>();
  const activeScrolls = new Set<number>(),
    activeSprings = new Set<number>(),
    activeElastics = new Set<number>();
  const activePanelBindings = new Map<number, PanelRec>();
  const panelBindCalls: TestHarness['panelBindCalls'] = [];
  const lifecycleEvents: string[] = [];
  let nextScroll = 1,
    nextSpring = 1,
    nextElastic = 1,
    nextPanel = 1;

  const origRemove = mock.core.engine.removeNode.bind(mock.core.engine);
  mock.core.engine.removeNode = (n) => {
    lifecycleEvents.push(`removeNode:#${mock.getNodeId(n)}`);
    a11yNodes.delete(n);
    return origRemove(n);
  };
  const origDestroySlot = mock.core.engine.destroySlot.bind(mock.core.engine);
  mock.core.engine.destroySlot = (s) => {
    lifecycleEvents.push(`destroySlot:${s.kind}`);
    origDestroySlot(s);
  };
  mock.setOnDestroyPictureHook(() => lifecycleEvents.push('destroyPicture'));

  g.__lim_host_io = {
    setNodeCapabilities(n, bits) {
      if (bits > 0) activeCapabilities.set(n, bits);
      else activeCapabilities.delete(n);
    },
    clearNodeCapabilities: (n) => {
      activeCapabilities.delete(n);
    },
    setNodeDragAxis() {},
  };
  g.__lim_a11y = {
    setNode: (n, spec) => {
      a11yNodes.set(n, spec);
    },
    removeNode: (n) => {
      a11yNodes.delete(n);
    },
    setFocus() {},
    setTitle() {},
    announce() {},
    isActive: () => true,
    nodeCount: () => a11yNodes.size,
    setActionHandler() {},
  };
  g.__lim_scroll = {
    create: () => {
      const id = nextScroll++;
      activeScrolls.add(id);
      return id;
    },
    setBounds() {},
    scrollTo() {},
    animateTo() {},
    cancel() {},
    offset: () => [0, 0] as const,
    destroy: (id) => {
      activeScrolls.delete(id);
    },
  };
  const springSlots = new Map<number, SlotHandle<'scalar'>>(),
    elasticSlots = new Map<number, SlotHandle<'matrix'>>();
  const identity: Matrix3 = [1, 0, 0, 0, 1, 0, 0, 0, 1];
  g.__lim_motion = {
    createSpring(slot, params) {
      const id = nextSpring++;
      activeSprings.add(id);
      springSlots.set(id, slot);
      if (params.initial !== undefined) mock.core.engine.setSlot(slot, params.initial);
      return id;
    },
    setSpringTarget(id, v) {
      const s = springSlots.get(id);
      if (s) mock.core.engine.setSlot(s, v);
    },
    snapSpring(id, v) {
      const s = springSlots.get(id);
      if (s) mock.core.engine.setSlot(s, v);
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
      const id = nextElastic++;
      activeElastics.add(id);
      elasticSlots.set(id, slot);
      mock.core.engine.setSlot(slot, identity);
      return id;
    },
    setElasticTarget(id) {
      const s = elasticSlots.get(id);
      if (s) mock.core.engine.setSlot(s, identity);
    },
    impulseElastic() {},
    snapElastic(id) {
      const s = elasticSlots.get(id);
      if (s) mock.core.engine.setSlot(s, identity);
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
  g.__lim_extension_panel = {
    bind(node, pluginId, _slot, mount, revision) {
      const id = nextPanel++;
      const picture = mock.core.skia.recordPicture([]) as unknown as ReactivePictureHandle;
      activePanelBindings.set(id, { id, node, pluginId, mount, revision, picture });
      panelBindCalls.push({ id, pluginId, mount, revision });
      lifecycleEvents.push(`bind:${id}:${pluginId}`);
      return { id, picture };
    },
    update(id, pluginId, mount, revision) {
      const rec = activePanelBindings.get(id);
      if (!rec) return false;
      rec.pluginId = pluginId;
      rec.mount = mount;
      rec.revision = revision;
      return true;
    },
    unbind(id) {
      const ok = activePanelBindings.delete(id);
      lifecycleEvents.push(`unbind:${id}`);
      return ok;
    },
  };

  const interactions = new InteractionRegistry();
  const walk = (n: NodeHandle): NodeHandle[] => {
    const out: NodeHandle[] = [n];
    for (const c of mock.core.engine.children(n)) out.push(...walk(c));
    return out;
  };
  const findA11y = (pred: (s: LimA11yNodeSpec) => boolean): NodeHandle[] => {
    const out: NodeHandle[] = [];
    for (const [n, s] of a11yNodes) if (mock.core.engine.containsNode(n) && pred(s)) out.push(n);
    return out;
  };
  const findButtons = (label: string): NodeHandle[] =>
    findA11y((s) => s.role === A11yRole.Button && s.label === label);
  const findTexts = (pred: (t: string) => boolean): string[] => {
    const out: string[] = [];
    for (const [n, s] of a11yNodes)
      if (
        mock.core.engine.containsNode(n) &&
        (s.role === A11yRole.Label || s.role === A11yRole.Heading) &&
        s.label &&
        pred(s.label)
      )
        out.push(s.label);
    return out;
  };
  const scrimColor = color4f(DARK_PALETTE.scrim);
  const findScrimNodes = (): NodeHandle[] =>
    walk(root).filter((n) => {
      const v = mock.getNodeVisual(n);
      const op = v?.hit === HitMode.SelfOnly && v.content?.length === 1 ? v.content[0] : undefined;
      if (
        !op ||
        op.op !== 'shape' ||
        !op.paint ||
        !('color' in op.paint) ||
        !Array.isArray(op.paint.color)
      )
        return false;
      const c = op.paint.color;
      return Math.abs(c[0] - scrimColor[0]) < 0.01 && Math.abs(c[3] - scrimColor[3]) < 0.01;
    });

  return {
    mock,
    root,
    interactions,
    activeScrolls,
    activeSprings,
    activeElastics,
    activeCapabilities,
    activePanelBindings,
    panelBindCalls,
    lifecycleEvents,
    findA11y,
    findButtons,
    findTexts,
    findScrimNodes,
    cleanup() {
      setTestUiIntentSink(null);
      clearPrimaryScrolls();
      interactions.clearAll();
      resetA11yRegistry();
      g.__lim_extension_panel = undefined;
      g.__lim_motion = undefined;
      g.__lim_scroll = undefined;
      g.__lim_a11y = undefined;
      g.__lim_host_io = undefined;
      g.__lim_core = undefined;
    },
  };
}

function sampleTracks(overrides: Partial<TracksPanelProjection> = {}): TracksPanelProjection {
  return {
    hasVideo: true,
    settingsStatus: 'ready',
    settingsError: '',
    catalogStatus: 'ready',
    catalogError: '',
    danmakuStatus: 'ready',
    danmakuError: '',
    chaptersStatus: 'ready',
    chaptersError: '',
    lyricsStatus: 'ready',
    lyricsError: '',
    primaryCueStatus: 'ready',
    primaryCueError: '',
    secondaryCueStatus: 'ready',
    secondaryCueError: '',
    needLoginForSubtitles: false,
    danmakuEnabled: true,
    subtitlesEnabled: true,
    chaptersEnabled: true,
    danmakuCount: 120,
    danmakuStyle: {
      opacity: 0.85,
      area: 0.5,
      fontSize: 20,
      speed: 1.0,
      top: true,
      bottom: true,
      scroll: true,
      preventOverlap: false,
    },
    primaryChoice: 'lyrics',
    secondaryChoice: 'translation',
    choices: [
      {
        id: 'remote:0',
        kind: 'remote',
        index: 0,
        label: '中文(AI)',
        activePrimary: false,
        activeSecondary: false,
      },
      {
        id: 'lyrics',
        kind: 'lyrics',
        index: null,
        label: '我的歌词',
        activePrimary: true,
        activeSecondary: false,
      },
      {
        id: 'translation',
        kind: 'translation',
        index: null,
        label: '本地译文',
        activePrimary: false,
        activeSecondary: true,
      },
    ],
    offsetMs: 200,
    cues: [
      {
        index: 0,
        fromMs: 1000,
        toMs: 4000,
        text: 'First lyric line',
        secondaryText: '第一句',
        localTranslation: '第一句',
      },
      {
        index: 1,
        fromMs: 5000,
        toMs: 8500,
        text: 'Second lyric line',
        secondaryText: '',
        localTranslation: '',
      },
    ],
    chapters: [{ id: 'ch-1', fromMs: 0, toMs: 30_000, title: 'Intro', coverAsset: '' }],
    localLyrics: { label: '我的歌词', format: 'lrc', lineCount: 2, bilingual: true, version: 7 },
    editorBusy: false,
    editorNotice: '',
    editorError: '',
    editorRetryOp: null,
    ...overrides,
  };
}

function sampleExtDetail(
  overrides: Partial<PluginDetailItemProjection> = {},
): PluginDetailItemProjection {
  return {
    id: 'com.demo.eq',
    name: '十段均衡器',
    author: 'MiaoLab',
    version: '1.0.0',
    description: 'EQ plugin',
    enabled: true,
    connected: true,
    ready: true,
    running: false,
    error: '',
    buttonLabel: '停用',
    toggleKind: 'disable',
    signed: true,
    bundled: false,
    signerShort: 'abcd',
    canRemove: true,
    removeLabel: '卸载',
    canRollback: false,
    models: null,
    statusKind: 'effectPlaying',
    statusDetail: '',
    frameStats: null,
    controller: null,
    hasPanel: true,
    panel: {
      state: 'ready',
      mount: 'eq-mount-1',
      height: 140,
      revision: 3,
      error: '',
      hits: [{ hitIndex: 0, kind: 'click', rect: [10, 10, 60, 32] }],
    },
    presets: [],
    parameters: [],
    tasks: [],
    taskResultText: '',
    routing: null,
    order: null,
    ...overrides,
  };
}

function sampleProjection(overrides: Partial<PlayerDrawerProjection> = {}): PlayerDrawerProjection {
  return {
    open: true,
    section: 'hub',
    fromHub: false,
    live: false,
    fullscreen: true,
    embedded: false,
    dockedRight: false,
    split: true,
    livePopup: false,
    stageRect: [0, 0, 920, 800],
    anchorRect: null,
    pending: false,
    authenticated: true,
    coarse: false,
    positionMs: 12_000,
    durationMs: 180_000,
    quality: 80,
    qualityLabel: '1080P',
    videoQualities: [
      { id: 112, label: '1080P+' },
      { id: 80, label: '1080P' },
      { id: 64, label: '720P' },
    ],
    audioQuality: 30280,
    audioQualities: [{ id: 30280, label: '192K' }],
    liveLineIndex: 0,
    liveLines: ['主线', '备线'],
    speed: 1.0,
    volume: 0.75,
    muted: false,
    aspectRatio: 'fit',
    mirrorHorizontal: false,
    audioOnly: false,
    audioFocus: false,
    showDanmaku: true,
    showSubtitles: true,
    sleepLabel: '关闭',
    sleepMode: 'off',
    sleepFading: false,
    loopA: 10_000,
    loopB: 20_000,
    loopCount: 2,
    bookmarks: [{ id: 'bm-1', positionMs: 15_000, label: '副歌' }],
    bookmarksLoading: false,
    bookmarksSaving: false,
    bookmarkError: '',
    tracks: sampleTracks(),
    mediaInfo: {
      offline: false,
      live: false,
      audioOnly: false,
      audioFocus: false,
      quality: 80,
      qualityLabel: '1080P',
      audioQuality: 30280,
      audioCodec: 'AAC',
      videoCodec: 'HEVC',
      width: 1920,
      height: 1080,
      fps: 60,
      lineLabel: '',
      hires: false,
      flacFallback: false,
      activeChainNames: ['十段均衡器'],
    },
    queue: {
      enabled: true,
      ready: true,
      updating: false,
      resolving: false,
      error: '',
      playMode: 'order',
      autoNext: true,
      activeTab: 'queue',
      availableTabs: ['queue', 'parts', 'chapters'],
      currentIndex: 0,
      items: [
        {
          index: 0,
          videoId: 'BV1xx',
          partId: '101',
          title: 'Track 1',
          authorName: 'UP',
          durationMs: 180_000,
          coverAsset: '',
          current: true,
        },
      ],
      parts: [{ id: '101', pageNumber: 1, title: 'P1 Intro', durationMs: 180_000, active: true }],
      episodes: [],
      seasons: [],
      sections: [],
      selectedSectionIndex: 0,
      chapters: [{ id: 'ch-1', fromMs: 0, toMs: 30_000, title: 'Intro', coverAsset: '' }],
    },
    download: {
      loading: false,
      pending: false,
      error: '',
      qualities: [80, 64],
      defaultQuality: 80,
      candidates: [
        {
          id: 'c1',
          partId: '101',
          videoId: 'BV1xx',
          title: 'P1 已完成视频',
          durationMs: 60_000,
          current: true,
          videoStatus: 'completed',
          audioStatus: '',
        },
        {
          id: 'c2',
          partId: '102',
          videoId: 'BV1xx',
          title: 'P2 未缓存分集',
          durationMs: 90_000,
          current: false,
          videoStatus: '',
          audioStatus: '',
        },
      ],
    },
    plugins: {
      loaded: true,
      capacity: 12,
      bypassed: false,
      externalEffect: false,
      activeCount: 2,
      activeNodes: [
        { id: 'com.demo.eq', name: '十段均衡器', index: 0 },
        { id: 'com.demo.rev', name: '空间混响', index: 1 },
      ],
      scenes: [{ id: 'sc-1', name: '深夜人声', nodeCount: 2, active: true }],
      catalog: {
        mbx: true,
        busy: false,
        scanning: false,
        error: '',
        attached: true,
        preview: null,
        items: [
          {
            id: 'com.demo.eq',
            name: '十段均衡器',
            version: '1.0.0',
            kindLabel: '音效',
            originLabel: '已签名',
            statusLabel: '已启用',
            openable: true,
          },
        ],
      },
      selectedExtensionId: 'com.demo.eq',
      extensionDetail: {
        pluginId: 'com.demo.eq',
        present: true,
        loading: false,
        mbx: true,
        item: sampleExtDetail(),
      },
    },
    ...overrides,
  };
}

let activeApp: MountedLimApp | null = null;
let activeHarness: TestHarness | null = null;

afterEach(() => {
  if (activeApp) {
    activeApp.unmount();
    activeApp = null;
  }
  flushAll();
  flushDeferredDisposals();
  if (activeHarness) {
    activeHarness.cleanup();
    activeHarness = null;
  }
});

function unmountAndAssertZeroLeaks(h: TestHarness): void {
  if (activeApp) {
    activeApp.unmount();
    activeApp = null;
  }
  flushAll();
  flushDeferredDisposals();
  expect(h.activePanelBindings.size).toBe(0);
  expect(h.mock.livePictureCount()).toBe(0);
  expect(h.mock.core.engine.slotCount()).toBe(0);
  expect(h.mock.liveNodeCount()).toBe(1);
  expect(h.activeScrolls.size + h.activeSprings.size + h.activeElastics.size).toBe(0);
  expect(h.findA11y(() => true).length + h.activeCapabilities.size + observedLayoutCount()).toBe(0);
}

describe('DrawerStore', () => {
  test('reconciles downloads, enforces 30-item cap, validates danmaku, goBack & resets atomically', () => {
    const intents: UiIntent[] = [];
    const store = createDrawerStore({ emitIntent: (i) => intents.push(i) });
    const many: DownloadCandidateItem[] = Array.from({ length: 35 }, (_, idx) => ({
      id: `c-${idx}`,
      partId: `p-${idx}`,
      videoId: 'BV1cap',
      title: `Part ${idx + 1}`,
      durationMs: 10_000,
      current: idx === 0,
      videoStatus: idx === 0 ? 'completed' : '',
      audioStatus: '',
    }));
    store.sync(
      sampleProjection({
        download: {
          loading: false,
          pending: false,
          error: '',
          qualities: [80, 64],
          defaultQuality: 80,
          candidates: many,
        },
      }),
    );

    expect(store.eligibleDownloadPartIds().length).toBe(34);
    expect(store.submitBatchDownload()).toBeFalse();
    store.toggleSelectAllDownloads();
    expect(store.selectedPartIds().length).toBe(DRAWER_BATCH_DOWNLOAD_LIMIT);
    store.setDownloadQuality(64);
    expect(store.submitBatchDownload()).toBeTrue();
    expect(intents[intents.length - 1]).toEqual({
      kind: 'drawerAction',
      op: 'downloadStartBatch',
      quality: 64,
      audioOnly: false,
      partIds: many.slice(1, 31).map((c) => c.partId),
    });

    store.setDanmakuDraft('弹'.repeat(130));
    expect(Array.from(store.danmakuDraft()).length).toBe(100);
    store.setDanmakuColor('bad');
    expect(store.danmakuColor()).toBe('#FFFFFF');
    store.setDanmakuColor('#66ccff');
    store.setDanmakuMode(5);
    expect(store.sendDanmaku()).toBeTrue();
    expect(store.danmakuDraft()).toBe('');
    expect(intents[intents.length - 1]).toEqual({
      kind: 'drawerAction',
      op: 'sendDanmaku',
      text: '弹'.repeat(100),
      mode: 5,
      color: '#66CCFF',
    });

    store.sync(sampleProjection({ section: 'extension', fromHub: true }));
    store.goBack();
    expect(intents[intents.length - 1]).toEqual({
      kind: 'drawerAction',
      op: 'selectSection',
      section: 'plugins',
    });
    store.sync(sampleProjection({ section: 'danmaku', fromHub: true }));
    store.goBack();
    expect(intents[intents.length - 1]).toEqual({
      kind: 'drawerAction',
      op: 'selectSection',
      section: 'hub',
    });
    store.sync(sampleProjection({ section: 'hub', fromHub: false }));
    store.goBack();
    expect(intents[intents.length - 1]).toEqual({ kind: 'drawerAction', op: 'close' });

    store.setQueueSearchQuery('abc');
    store.toggleSceneManageMode();
    store.reset();
    expect(store.projection()).toBeNull();
    expect(store.selectedPartIds()).toEqual([]);
    expect(store.queueSearchQuery()).toBe('');
    expect(store.sceneManageMode()).toBeFalse();
  });
});

describe('PlayerDrawerHost 4 layout modes & navigation', () => {
  test('switches split / livePopup / embedded / modal cleanly with zero leaks on dispose', () => {
    const h = setupHarness(1280, 800);
    activeHarness = h;
    const intents: UiIntent[] = [];
    setTestUiIntentSink((i) => intents.push(i));
    const drawer = createDrawerStore({ emitIntent: (i) => intents.push(i) });
    const downloads = createDownloadsPageStore((i) => intents.push(i));
    const overlay = createTsOverlayStore((i) => intents.push(i));
    const vw = signal(1280),
      vh = signal(800);

    // 1) split (360dp right panel, ZERO scrim)
    drawer.sync(
      sampleProjection({
        open: true,
        section: 'hub',
        fullscreen: true,
        split: true,
        embedded: false,
        livePopup: false,
      }),
    );
    expect(resolveDrawerLayoutMode(drawer.projection())).toBe('split');
    expect(DRAWER_SPLIT_WIDTH).toBe(360);
    expect(HIT_TARGET_MIN).toBeGreaterThanOrEqual(44);

    activeApp = mountLimApp(
      (scope) =>
        PlayerDrawerHost(scope, {
          drawer,
          downloads,
          overlay,
          viewportWidth: vw,
          viewportHeight: vh,
          dark: () => true,
          reduced: () => false,
          interactions: h.interactions,
        }),
      { viewport: 1, root: h.root },
    );
    flushAll();

    expect(h.findButtons('关闭设置抽屉').length).toBe(1);
    expect(h.findScrimNodes().length).toBe(0);
    h.interactions.dispatchClick(
      h.findA11y((s) => s.role === A11yRole.Button && (s.label ?? '').includes('弹幕设置'))[0]!,
    );
    expect(intents[intents.length - 1]).toEqual({
      kind: 'drawerAction',
      op: 'selectSection',
      section: 'danmaku',
    });

    // 2) livePopup (Popover anchored to anchorRect, compact live quality selector, ZERO modal scrim)
    drawer.sync(
      sampleProjection({
        open: true,
        live: true,
        section: 'quality',
        livePopup: true,
        split: false,
        embedded: false,
        anchorRect: [900, 720, 84, 36],
        quality: 10000,
        videoQualities: [
          { id: 10000, label: '原画' },
          { id: 400, label: '蓝光' },
        ],
      }),
    );
    flushAll();
    expect(resolveDrawerLayoutMode(drawer.projection())).toBe('livePopup');
    expect(h.findScrimNodes().length).toBe(0);
    h.interactions.dispatchClick(h.findButtons('蓝光')[0]!);
    expect(intents.slice(-2)).toEqual([
      { kind: 'playerAction', op: 'setQuality', quality: 400 },
      { kind: 'drawerAction', op: 'close' },
    ]);

    // 3) embedded (right column, ZERO scrim, fromHub Back button)
    drawer.sync(
      sampleProjection({
        open: true,
        section: 'display',
        fromHub: true,
        fullscreen: false,
        split: false,
        embedded: true,
        livePopup: false,
      }),
    );
    flushAll();
    expect(resolveDrawerLayoutMode(drawer.projection())).toBe('embedded');
    expect(h.findScrimNodes().length).toBe(0);
    expect(h.findButtons('返回上级').length).toBe(1);
    h.interactions.dispatchClick(h.findButtons('返回上级')[0]!);
    expect(intents[intents.length - 1]).toEqual({
      kind: 'drawerAction',
      op: 'selectSection',
      section: 'hub',
    });

    // 4) modal (ModalSheet WITH scrim; clicking scrim emits close)
    batch(() => {
      vw(420);
      vh(840);
      drawer.sync(
        sampleProjection({
          open: true,
          section: 'loop',
          fromHub: false,
          fullscreen: false,
          split: false,
          embedded: false,
          dockedRight: false,
          livePopup: false,
        }),
      );
    });
    flushAll();
    expect(resolveDrawerLayoutMode(drawer.projection())).toBe('modal');
    const scrims = h.findScrimNodes();
    expect(scrims.length).toBe(1);
    h.interactions.dispatchClick(scrims[0]!);
    expect(intents[intents.length - 1]).toEqual({ kind: 'drawerAction', op: 'close' });

    unmountAndAssertZeroLeaks(h);
  });
});

describe('DanmakuSection Slider & Switch linkage', () => {
  test('drives Slider opacity/drag, filter switches & send bar with zero leaks', () => {
    const h = setupHarness(1280, 800);
    activeHarness = h;
    const intents: UiIntent[] = [];
    const drawer = createDrawerStore({ emitIntent: (i) => intents.push(i) });
    const downloads = createDownloadsPageStore((i) => intents.push(i));
    const overlay = createTsOverlayStore((i) => intents.push(i));
    drawer.sync(sampleProjection({ section: 'danmaku', split: true }));

    activeApp = mountLimApp(
      (scope) =>
        PlayerDrawerHost(scope, {
          drawer,
          downloads,
          overlay,
          viewportWidth: () => 1280,
          viewportHeight: () => 800,
          dark: () => true,
          reduced: () => false,
          interactions: h.interactions,
        }),
      { viewport: 1, root: h.root },
    );
    flushAll();

    const opacitySlider = h.findA11y(
      (s) => s.role === A11yRole.Slider && s.label === '不透明度',
    )[0]!;
    h.interactions.dispatchClick(opacitySlider, makePointer(8, 22));
    expect(intents[intents.length - 1]).toEqual({
      kind: 'drawerAction',
      op: 'tracksStyleNumber',
      key: 'opacity',
      value: 0.2,
    });
    h.interactions.dispatchDrag(opacitySlider, 300, 22, DragPhase.Down);
    h.interactions.dispatchDrag(opacitySlider, 300, 22, DragPhase.Up);
    expect(intents[intents.length - 1]).toEqual({
      kind: 'drawerAction',
      op: 'tracksStyleNumber',
      key: 'opacity',
      value: 1,
    });

    h.interactions.dispatchClick(
      h.findA11y((s) => s.role === A11yRole.Switch && s.label === '屏蔽滚动弹幕')[0]!,
    );
    expect(intents[intents.length - 1]).toEqual({
      kind: 'drawerAction',
      op: 'tracksStyleToggle',
      key: 'scroll',
      value: false,
    });
    h.interactions.dispatchClick(
      h.findA11y((s) => s.role === A11yRole.Switch && s.label === '防重叠显示')[0]!,
    );
    expect(intents[intents.length - 1]).toEqual({
      kind: 'drawerAction',
      op: 'tracksStyleToggle',
      key: 'overlap',
      value: true,
    });

    drawer.setDanmakuDraft('前方高能');
    flushAll();
    h.interactions.dispatchClick(h.findButtons('发送')[0]!);
    expect(intents[intents.length - 1]).toEqual({
      kind: 'drawerAction',
      op: 'sendDanmaku',
      text: '前方高能',
      mode: 1,
      color: '#FFFFFF',
    });

    unmountAndAssertZeroLeaks(h);
  });
});

describe('SubtitlesSection tracks, offset, local lyrics & retries', () => {
  test('supports frozen SubtitlesSectionProps, track selection, offset, lyric editing, seek & retry', () => {
    const h = setupHarness(480, 800);
    activeHarness = h;
    const intents: UiIntent[] = [];
    setTestUiIntentSink((i) => intents.push(i));
    const overlay = createTsOverlayStore((i) => intents.push(i));
    const sought: number[] = [];
    let loginClicks = 0;
    const tracksSig = signal<TracksPanelProjection | null>(
      sampleTracks({
        needLoginForSubtitles: true,
        catalogStatus: 'error',
        catalogError: 'timeout',
        settingsStatus: 'error',
        settingsError: 'prefs failed',
      }),
    );

    activeApp = mountLimApp(
      (scope) =>
        SubtitlesSection(scope, {
          tracks: tracksSig,
          currentPositionMs: () => 2000,
          palette: () => DARK_PALETTE,
          interactions: h.interactions,
          reduced: () => false,
          overlay,
          width: () => 340,
          onSeek: (ms) => sought.push(ms),
          onLoginRequest: () => {
            loginClicks += 1;
          },
        }),
      { viewport: 1, root: h.root },
    );
    flushAll();

    h.interactions.dispatchClick(h.findButtons('去登录')[0]!);
    expect(loginClicks).toBe(1);
    h.interactions.dispatchClick(h.findButtons('手动选择')[0]!);
    expect(intents[intents.length - 1]).toEqual({ kind: 'drawerAction', op: 'tracksManual' });
    const retries = h.findButtons('重试');
    expect(retries.length).toBe(2);
    h.interactions.dispatchClick(retries[1]!);
    expect(intents[intents.length - 1]).toEqual({
      kind: 'drawerAction',
      op: 'tracksRetry',
      target: 'catalog',
    });

    h.interactions.dispatchClick(h.findButtons('中文(AI)')[0]!);
    expect(intents[intents.length - 1]).toEqual({
      kind: 'drawerAction',
      op: 'tracksPrimary',
      track: 'remote:0',
    });
    h.interactions.dispatchClick(h.findButtons('关闭双语')[0]!);
    expect(intents[intents.length - 1]).toEqual({
      kind: 'drawerAction',
      op: 'tracksSecondary',
      track: null,
    });
    h.interactions.dispatchClick(h.findButtons('+500ms')[0]!);
    expect(intents[intents.length - 1]).toEqual({
      kind: 'drawerAction',
      op: 'tracksOffset',
      ms: 700,
    });
    h.interactions.dispatchClick(h.findButtons('重置')[0]!);
    expect(intents[intents.length - 1]).toEqual({
      kind: 'drawerAction',
      op: 'tracksOffset',
      ms: 0,
    });

    h.interactions.dispatchClick(
      h.findA11y(
        (s) => s.role === A11yRole.Button && (s.label ?? '').includes('First lyric line'),
      )[0]!,
    );
    expect(sought).toEqual([1000]);

    h.interactions.dispatchClick(h.findButtons('粘贴导入')[0]!);
    overlay.confirmActive();
    overlay.submitInput('[00:01.00] New lyric');
    expect(intents[intents.length - 1]).toEqual({
      kind: 'drawerAction',
      op: 'tracksLyricOp',
      lyricOp: 'paste',
      input: '[00:01.00] New lyric',
      version: 7,
    });
    h.interactions.dispatchClick(h.findButtons('改词')[0]!);
    overlay.submitInput('Edited line 1');
    expect(intents[intents.length - 1]).toEqual({
      kind: 'drawerAction',
      op: 'tracksLyricOp',
      lyricOp: 'line',
      line: 0,
      input: 'Edited line 1',
      version: 7,
    });
    h.interactions.dispatchClick(h.findButtons('译文')[0]!);
    overlay.submitInput('   ');
    expect(intents[intents.length - 1]).toEqual({
      kind: 'drawerAction',
      op: 'tracksLyricOp',
      lyricOp: 'clearTranslation',
      line: 0,
      input: '',
      version: 7,
    });
    h.interactions.dispatchClick(h.findButtons('移除')[0]!);
    overlay.confirmActive();
    expect(intents[intents.length - 1]).toEqual({
      kind: 'drawerAction',
      op: 'tracksLyricOp',
      lyricOp: 'remove',
      version: 7,
    });

    unmountAndAssertZeroLeaks(h);
  });
});

describe('DownloadSection & PluginsSection integration', () => {
  test('DownloadSection reads DownloadsPageStore and dispatches validated batch download', () => {
    const h = setupHarness(1280, 800);
    activeHarness = h;
    const intents: UiIntent[] = [];
    const drawer = createDrawerStore({ emitIntent: (i) => intents.push(i) });
    const downloads = createDownloadsPageStore((i) => intents.push(i), {
      known: true,
      loading: false,
      tab: 'all',
      totalBytes: 512 * 1024 * 1024,
      quotaBytes: 2 * 1024 * 1024 * 1024,
      coarse: false,
      items: [
        {
          id: 'dl-1',
          videoId: 'BV1xx',
          partId: '101',
          title: 'Done',
          partTitle: 'P1',
          coverAsset: '',
          mode: 'video',
          quality: 80,
          qualityLabel: '1080P',
          status: 'completed',
          downloadedBytes: 100,
          totalBytes: 100,
          speedBytesPerSec: 0,
        },
        {
          id: 'dl-2',
          videoId: 'BV1yy',
          partId: '202',
          title: 'Running',
          partTitle: 'P1',
          coverAsset: '',
          mode: 'video',
          quality: 80,
          qualityLabel: '1080P',
          status: 'downloading',
          downloadedBytes: 20,
          totalBytes: 100,
          speedBytesPerSec: 1024,
        },
      ],
    });
    const overlay = createTsOverlayStore((i) => intents.push(i));
    drawer.sync(sampleProjection({ section: 'download', split: true }));

    activeApp = mountLimApp(
      (scope) =>
        PlayerDrawerHost(scope, {
          drawer,
          downloads,
          overlay,
          viewportWidth: () => 1280,
          viewportHeight: () => 800,
          dark: () => true,
          reduced: () => false,
          interactions: h.interactions,
        }),
      { viewport: 1, root: h.root },
    );
    flushAll();

    expect(h.findTexts((t) => t.includes('进行中 1 · 已完成 1')).length).toBeGreaterThan(0);
    h.interactions.dispatchClick(h.findButtons('P2 未缓存分集')[0]!);
    flushAll();
    h.interactions.dispatchClick(h.findButtons('开始批量下载 (1)')[0]!);
    expect(intents[intents.length - 1]).toEqual({
      kind: 'drawerAction',
      op: 'downloadStartBatch',
      quality: 80,
      audioOnly: false,
      partIds: ['102'],
    });

    h.interactions.dispatchClick(
      h.findA11y((s) => s.role === A11yRole.Tab && s.label === '仅音频')[0]!,
    );
    flushAll();
    h.interactions.dispatchClick(h.findButtons('P1 已完成视频')[0]!);
    flushAll();
    h.interactions.dispatchClick(h.findButtons('开始批量下载 (2)')[0]!);
    expect(intents[intents.length - 1]).toEqual({
      kind: 'drawerAction',
      op: 'downloadStartBatch',
      quality: 80,
      audioOnly: true,
      partIds: ['102', '101'],
    });

    unmountAndAssertZeroLeaks(h);
  });

  test('PluginsSection handles bypass, reorder, scenes & ExtensionPanelSurface (mount, revision) lifecycle', () => {
    const h = setupHarness(1280, 800);
    activeHarness = h;
    const intents: UiIntent[] = [];
    const drawer = createDrawerStore({ emitIntent: (i) => intents.push(i) });
    const downloads = createDownloadsPageStore((i) => intents.push(i));
    const overlay = createTsOverlayStore((i) => intents.push(i));
    drawer.sync(sampleProjection({ section: 'plugins', split: true }));

    activeApp = mountLimApp(
      (scope) =>
        PlayerDrawerHost(scope, {
          drawer,
          downloads,
          overlay,
          viewportWidth: () => 1280,
          viewportHeight: () => 800,
          dark: () => true,
          reduced: () => false,
          interactions: h.interactions,
        }),
      { viewport: 1, root: h.root },
    );
    flushAll();

    h.interactions.dispatchClick(
      h.findA11y((s) => s.role === A11yRole.Switch && s.label === '全局旁路开关')[0]!,
    );
    expect(intents[intents.length - 1]).toEqual({
      kind: 'drawerAction',
      op: 'pluginBypass',
      enabled: true,
    });
    h.interactions.dispatchClick(h.findButtons('下移插件')[0]!);
    expect(intents[intents.length - 1]).toEqual({
      kind: 'drawerAction',
      op: 'pluginMove',
      id: 'com.demo.eq',
      delta: 1,
    });

    drawer.setSceneDraft('影院低频');
    flushAll();
    h.interactions.dispatchClick(h.findButtons('保存')[0]!);
    expect(intents[intents.length - 1]).toEqual({
      kind: 'drawerAction',
      op: 'sceneSave',
      name: '影院低频',
    });

    h.interactions.dispatchClick(h.findButtons('管理')[0]!);
    flushAll();
    h.interactions.dispatchClick(h.findButtons('重命名')[0]!);
    overlay.submitInput('午夜轻音');
    expect(intents[intents.length - 1]).toEqual({
      kind: 'drawerAction',
      op: 'sceneRename',
      id: 'sc-1',
      name: '午夜轻音',
    });
    h.interactions.dispatchClick(h.findButtons('删除场景')[0]!);
    overlay.confirmActive();
    expect(intents[intents.length - 1]).toEqual({
      kind: 'drawerAction',
      op: 'sceneDelete',
      id: 'sc-1',
    });

    // Extension section mounts ExtensionPanelSurface with (mount, revision)
    drawer.sync(sampleProjection({ section: 'extension', fromHub: true, split: true }));
    flushAll();
    expect(h.panelBindCalls.length).toBe(1);
    expect(h.panelBindCalls[0]).toMatchObject({
      pluginId: 'com.demo.eq',
      mount: 'eq-mount-1',
      revision: 3,
    });

    h.interactions.dispatchClick(h.findButtons('panel-hit-0')[0]!);
    expect(intents[intents.length - 1]).toEqual({
      kind: 'extensionAction',
      op: 'panelHit',
      id: 'com.demo.eq',
      hitIndex: 0,
      mount: 'eq-mount-1',
      revision: 3,
    });

    h.lifecycleEvents.length = 0;
    unmountAndAssertZeroLeaks(h);
    const unbindIdx = h.lifecycleEvents.findIndex((e) => e.startsWith('unbind:'));
    const destroyPicIdx = h.lifecycleEvents.indexOf('destroyPicture');
    expect(unbindIdx).toBeGreaterThanOrEqual(0);
    expect(destroyPicIdx).toBeGreaterThan(unbindIdx);
  });
});
