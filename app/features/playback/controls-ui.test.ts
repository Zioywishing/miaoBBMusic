import { afterEach, describe, expect, test } from 'bun:test';
import type {
  LimCoreGlobal,
  NodeHandle,
  ReactivePictureHandle,
  TaffyStyleFull,
} from '@lim/ui-core';
import { batch, flushAll, flushDeferredDisposals, mountLimApp, signal } from '@lim/signals-runtime';
import {
  DragPhase,
  resetA11yRegistry,
  type LimA11yGlobal,
  type LimA11yNodeSpec,
  type LimTextGlobal,
  type ParagraphSpec,
  type PointerDetail,
} from '@lim/signals-widgets';
import { createStrictMockLimCore } from '../../../lim/bindings/js/signals-runtime/tests/mockLimCore';
import type { DrawerSectionId } from '../../contracts/drawer';
import type { PlayerStageProjection } from '../../contracts/player';
import { createAppInteractions } from '../../native/interactions';
import type { LimMediaImageGlobal } from '../../native/mediaImage';
import { resetMockTweens, stepMockTweens } from '../../native/motion';
import type {
  LimStageSurfaceGlobal,
  StageSurfaceNodes,
  StageSurfaceSlots,
  StageSurfaceSpec,
  StageTimelineNodes,
  StageTimelineSlots,
  StageTimelineSpec,
} from '../../native/stageSurface';
import { setTestUiIntentSink, type PlayerActionIntent } from '../../native/uiIntents';
import { createPlayerControlsStore } from '../../stores/player/controls';
import { DARK_PALETTE, HIT_TARGET_MIN, type ThemePalette } from '../../theme/tokens';
import { GestureOverlay } from './GestureOverlay';
import { PlayerStageView } from './PlayerStageView';
import { PlayerTimeline } from './PlayerTimeline';

interface TestGlobals {
  __lim_core?: LimCoreGlobal | undefined;
  __lim_stage_surface?: LimStageSurfaceGlobal | undefined;
  __lim_a11y?: LimA11yGlobal | undefined;
  __lim_text?: LimTextGlobal | undefined;
  __lim_media_image?: LimMediaImageGlobal | undefined;
}

const g = globalThis as unknown as TestGlobals;

function baseStage(overrides: Partial<PlayerStageProjection> = {}): PlayerStageProjection {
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
    title: 'MiaoBili Live Session',
    posterAsset: 'm:1',
    aspectRatio: 'fit',
    mirrorHorizontal: false,
    positionMs: 30_000,
    durationMs: 120_000,
    bufferedMs: 60_000,
    scrubMs: null,
    scrubThumbAsset: '',
    scrubChapterTitle: '',
    speed: 1,
    volume: 0.8,
    muted: false,
    canNext: true,
    canPrev: true,
    showDanmaku: true,
    danmakuEnabled: true,
    showSubtitles: true,
    subtitlesEnabled: false,
    sleepLabel: '',
    sleepEndOfTrack: false,
    loopA: null,
    loopB: null,
    loopCount: 0,
    chapters: [
      { fromMs: 0, title: '开场' },
      { fromMs: 60_000, title: '副歌' },
    ],
    gestureHud: null,
    autoNext: null,
    liveOnline: true,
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

function ptr(localX: number, timestampSecs: number): PointerDetail {
  return {
    pointerId: 1,
    device: 'touch',
    phase: 'up',
    viewportPos: [localX, 200],
    downPos: [localX, 200],
    localPos: [localX, 200],
    timestampSecs,
    shift: false,
    secondary: false,
  };
}

function setupHarness() {
  const mock = createStrictMockLimCore();
  g.__lim_core = mock.core;
  const root = mock.core.engine.createViewport(0, { width: 1280, height: 720 }, 1.0);
  const interactions = createAppInteractions();

  const a11yByNode = new Map<NodeHandle, LimA11yNodeSpec>();
  g.__lim_a11y = {
    setNode(handle, spec) {
      a11yByNode.set(handle, spec);
    },
    removeNode(handle) {
      a11yByNode.delete(handle);
    },
    setFocus() {},
    setTitle() {},
    announce() {},
    isActive: () => true,
    nodeCount: () => a11yByNode.size,
    setActionHandler() {},
  };

  const textsByNode = new Map<NodeHandle, string>();
  let nextPara = 1;
  g.__lim_text = {
    bindParagraph(node, spec: ParagraphSpec) {
      textsByNode.set(node, spec.text);
      return {
        id: nextPara++,
        picture: mock.core.skia.recordPicture([]) as unknown as ReactivePictureHandle,
        width: 80,
        height: 20,
      };
    },
    updateParagraph(_id, node, spec: ParagraphSpec) {
      textsByNode.set(node, spec.text);
      return {
        picture: mock.core.skia.recordPicture([]) as unknown as ReactivePictureHandle,
        width: 80,
        height: 20,
      };
    },
    destroyParagraph() {},
  };

  let nextImgId = 1;
  g.__lim_media_image = {
    bind: () => ({
      id: nextImgId++,
      picture: mock.core.skia.recordPicture([]) as unknown as ReactivePictureHandle,
    }),
    update: () => true,
    unbind: () => true,
  };

  const stageBinds = new Map<
    number,
    { nodes: StageSurfaceNodes; slots: StageSurfaceSlots; spec: StageSurfaceSpec }
  >();
  const timelineBinds = new Map<
    number,
    { nodes: StageTimelineNodes; slots: StageTimelineSlots; spec: StageTimelineSpec }
  >();
  let timelineUpdates = 0;
  let nextSurfaceId = 1;

  g.__lim_stage_surface = {
    bindStage(nodes, slots, spec) {
      const id = nextSurfaceId++;
      stageBinds.set(id, { nodes, slots, spec });
      return { id };
    },
    updateStage(id, spec) {
      const c = stageBinds.get(id);
      if (c) c.spec = spec;
    },
    unbindStage: (id) => stageBinds.delete(id),
    bindTimeline(nodes, slots, spec) {
      const id = nextSurfaceId++;
      timelineBinds.set(id, { nodes, slots, spec });
      return { id };
    },
    updateTimeline(id, spec) {
      timelineUpdates++;
      const c = timelineBinds.get(id);
      if (c) c.spec = spec;
    },
    unbindTimeline: (id) => timelineBinds.delete(id),
  };

  const findByLabel = (label: string): NodeHandle | undefined => {
    for (const [node, spec] of a11yByNode.entries()) {
      if (spec.label === label && mock.core.engine.containsNode(node)) return node;
    }
    return undefined;
  };

  const assertZeroLeaks = () => {
    expect(stageBinds.size).toBe(0);
    expect(timelineBinds.size).toBe(0);
    expect(mock.core.engine.slotCount()).toBe(0);
    expect(mock.liveEffectCount()).toBe(0);
    expect(mock.liveReactiveCount()).toBe(0);
    expect(mock.livePictureCount()).toBe(0);
  };

  return {
    mock,
    root,
    interactions,
    textsByNode,
    stageBinds,
    timelineBinds,
    getTimelineUpdates: () => timelineUpdates,
    findByLabel,
    assertZeroLeaks,
  };
}

afterEach(() => {
  setTestUiIntentSink(null);
  resetMockTweens();
  resetA11yRegistry();
  g.__lim_stage_surface = undefined;
  g.__lim_a11y = undefined;
  g.__lim_text = undefined;
  g.__lim_media_image = undefined;
  g.__lim_core = undefined;
});

describe('PlayerControlsStore visibility, lock, pause badge, and reset', () => {
  test('enforces auto-hide, never pops controls on buffering, and triggers pause badge only on playing -> paused', () => {
    const store = createPlayerControlsStore();
    store.sync(baseStage({ paused: true, controlsVisible: false }));
    expect(store.controlsVisible()).toBe(true);
    expect(store.pauseBadgeActive()).toBe(false);
    expect(store.pauseBadgeSeq()).toBe(0);

    store.sync(baseStage({ paused: false, controlsVisible: false, loading: false }));
    expect(store.controlsVisible()).toBe(false);
    store.sync(baseStage({ paused: false, controlsVisible: false, loading: true }));
    expect(store.controlsVisible()).toBe(false);

    store.sync(baseStage({ paused: true, controlsVisible: false }));
    expect(store.controlsVisible()).toBe(true);
    expect(store.pauseBadgeActive()).toBe(true);
    expect(store.pauseBadgeSeq()).toBe(1);

    store.sync(baseStage({ paused: false, controlsVisible: false }));
    expect(store.pauseBadgeActive()).toBe(false);

    for (const override of [
      { audioOnly: true },
      { error: 'net' },
      { ended: true },
      { drawerOpen: true },
    ]) {
      store.sync(baseStage({ ...override, controlsVisible: false }));
      expect(store.controlsVisible()).toBe(true);
    }

    store.sync(baseStage({ fullscreen: false }));
    store.toggleLocked();
    expect(store.locked()).toBe(false);
    store.sync(baseStage({ fullscreen: true, pip: false }));
    store.toggleLocked();
    expect(store.locked()).toBe(true);
    store.reset();
    expect(store.stage()).toBeNull();
    expect(store.locked()).toBe(false);
    expect(store.scrubMs()).toBeNull();
    expect(store.pauseBadgeActive()).toBe(false);
  });
});

describe('PlayerStageView & PlayerControls UI rules', () => {
  test('never shows prev/next on VOD inline/fullscreen, only shows Next in desktop PiP with canNext', () => {
    const h = setupHarness();
    const stageSig = signal(
      baseStage({ fullscreen: false, pip: false, canNext: true, canPrev: true }),
    );
    const controls = createPlayerControlsStore();
    const palette = signal<ThemePalette>(DARK_PALETTE);
    const reduced = signal(true);
    const width = signal(960);
    const height = signal(540);
    const actions: PlayerActionIntent[] = [];

    const app = mountLimApp(
      (scope) =>
        PlayerStageView(scope, {
          stage: stageSig,
          controls,
          palette,
          interactions: h.interactions.registry,
          reduced,
          width,
          height,
          onAction: (intent) => actions.push(intent),
        }),
      { viewport: 0, root: h.root },
    );

    expect(h.findByLabel('播放下一个')).toBeUndefined();
    expect(h.findByLabel('播放上一个')).toBeUndefined();
    const playNode = h.findByLabel('暂停')!;
    expect(playNode).toBeDefined();
    expect((h.mock.getNodeStyle(playNode) as TaffyStyleFull).minSize.height).toEqual(
      h.mock.core.taffy.Dimension.length(HIT_TARGET_MIN),
    );

    stageSig(baseStage({ fullscreen: true, pip: false, canNext: true, canPrev: true }));
    flushAll();
    expect(h.findByLabel('播放下一个')).toBeUndefined();
    expect(h.findByLabel('播放上一个')).toBeUndefined();

    stageSig(baseStage({ fullscreen: false, pip: true, canNext: true }));
    flushAll();
    const nextNode = h.findByLabel('播放下一个')!;
    expect(nextNode).toBeDefined();
    expect(h.interactions.bridge.dispatchNodeClick(nextNode)).toBe(true);
    expect(actions).toContainEqual({ kind: 'playerAction', op: 'next' });

    app.unmount();
    flushDeferredDisposals();
    h.assertZeroLeaks();
  });

  test('renders 44x44 12dp-radius lock button ONLY in landscape fullscreen, hides in portrait, and locks silently', () => {
    const h = setupHarness();
    const stageSig = signal(baseStage({ fullscreen: true, pip: false, controlsVisible: true }));
    const controls = createPlayerControlsStore();
    const palette = signal<ThemePalette>(DARK_PALETTE);
    const reduced = signal(true);
    const width = signal(1280);
    const height = signal(720);
    const actions: PlayerActionIntent[] = [];

    const app = mountLimApp(
      (scope) =>
        PlayerStageView(scope, {
          stage: stageSig,
          controls,
          palette,
          interactions: h.interactions.registry,
          reduced,
          width,
          height,
          onAction: (intent) => actions.push(intent),
        }),
      { viewport: 0, root: h.root },
    );

    const lockBtn = h.findByLabel('锁定屏幕')!;
    expect(lockBtn).toBeDefined();
    const lockStyle = h.mock.getNodeStyle(lockBtn) as TaffyStyleFull;
    expect(lockStyle.size.width).toEqual(h.mock.core.taffy.Dimension.length(44));
    expect(lockStyle.size.height).toEqual(h.mock.core.taffy.Dimension.length(44));
    expect(h.mock.getNodeVisual(lockBtn)?.shape).toEqual({ kind: 'SelfRRect', radius: 12 });

    expect(h.interactions.bridge.dispatchNodeClick(lockBtn)).toBe(true);
    flushAll();
    expect(controls.locked()).toBe(true);
    expect(actions).toContainEqual({ kind: 'playerAction', op: 'toggleLock' });
    expect(h.findByLabel('暂停')).toBeUndefined();
    expect(h.findByLabel('解锁屏幕')).toBeDefined();

    expect(h.interactions.bridge.dispatchNodeClick(h.findByLabel('解锁屏幕')!)).toBe(true);
    flushAll();
    expect(controls.locked()).toBe(false);
    batch(() => {
      width(390);
      height(844);
    });
    flushAll();
    expect(h.findByLabel('锁定屏幕')).toBeUndefined();
    expect(h.findByLabel('解锁屏幕')).toBeUndefined();

    app.unmount();
    flushDeferredDisposals();
    h.assertZeroLeaks();
  });

  test('binds native stage/timeline with zero JS ticks on playback progress, drives native barsAlpha fade, and cleans up with zero leaks', () => {
    const h = setupHarness();
    const stageSig = signal(
      baseStage({ positionMs: 10_000, bufferedMs: 20_000, controlsVisible: true }),
    );
    const controls = createPlayerControlsStore();
    const palette = signal<ThemePalette>(DARK_PALETTE);
    const reduced = signal(false);
    const width = signal(960);
    const height = signal(540);

    const app = mountLimApp(
      (scope) =>
        PlayerStageView(scope, {
          stage: stageSig,
          controls,
          palette,
          interactions: h.interactions.registry,
          reduced,
          width,
          height,
        }),
      { viewport: 0, root: h.root },
    );

    expect(h.stageBinds.size).toBe(1);
    expect(h.timelineBinds.size).toBe(1);
    const initialTimelineUpdates = h.getTimelineUpdates();

    for (let i = 1; i <= 10; i++) {
      stageSig(
        baseStage({
          positionMs: 10_000 + i * 250,
          bufferedMs: 25_000 + i * 500,
          controlsVisible: true,
        }),
      );
      flushAll();
    }
    expect(h.getTimelineUpdates()).toBe(initialTimelineUpdates);

    const boundStage = Array.from(h.stageBinds.values())[0]!;
    controls.hideControls();
    flushAll();
    stepMockTweens(0.06);
    const midAlpha = h.mock.core.engine.getSlot(boundStage.slots.barsAlphaSlot);
    expect(midAlpha).toBeGreaterThan(0);
    expect(midAlpha).toBeLessThan(1);
    stepMockTweens(0.1);
    flushAll();
    expect(h.mock.core.engine.getSlot(boundStage.slots.barsAlphaSlot)).toBe(0);
    expect(h.timelineBinds.size).toBe(0);

    stageSig(baseStage({ paused: true, controlsVisible: true }));
    flushAll();
    expect(controls.pauseBadgeActive()).toBe(true);
    expect(h.findByLabel('继续播放')).toBeDefined();

    app.unmount();
    flushDeferredDisposals();
    h.assertZeroLeaks();
  });

  test('PlayerTimeline drag emits scrubPreview + shows chapter preview, commits seek on up, and cancels cleanly', () => {
    const h = setupHarness();
    const stageSig = signal(baseStage({ durationMs: 120_000, scrubThumbAsset: 'm:thumb1' }));
    const controls = createPlayerControlsStore();
    controls.sync(stageSig());
    const reduced = signal(true);
    const width = signal(412);
    const actions: PlayerActionIntent[] = [];

    const app = mountLimApp(
      (scope) =>
        PlayerTimeline(scope, {
          stage: stageSig,
          controls,
          width,
          interactions: h.interactions.registry,
          reduced,
          onAction: (intent) => actions.push(intent),
        }),
      { viewport: 0, root: h.root },
    );

    expect(h.timelineBinds.size).toBe(1);
    const sliderNode = h.findByLabel('播放进度')!;
    expect(sliderNode).toBeDefined();

    h.interactions.bridge.dispatchNodeDrag(sliderNode, 206, 22, DragPhase.Down);
    flushAll();
    expect(controls.scrubMs()).toBe(60_000);
    expect(actions[actions.length - 1]).toEqual({
      kind: 'playerAction',
      op: 'scrubPreview',
      ms: 60_000,
    });
    expect(
      Array.from(h.textsByNode.values()).some((t) => t.includes('01:00') && t.includes('副歌')),
    ).toBe(true);

    h.interactions.bridge.dispatchNodeDrag(sliderNode, 306, 22, DragPhase.Move);
    h.interactions.bridge.dispatchNodeDrag(sliderNode, 306, 22, DragPhase.Up);
    flushAll();
    expect(controls.scrubMs()).toBeNull();
    expect(actions.slice(-2)).toEqual([
      { kind: 'playerAction', op: 'scrubPreview', ms: null },
      { kind: 'playerAction', op: 'seek', ms: 90_000 },
    ]);

    const beforeCancel = actions.length;
    h.interactions.bridge.dispatchNodeDrag(sliderNode, 106, 22, DragPhase.Down);
    h.interactions.bridge.dispatchNodeDrag(sliderNode, 106, 22, DragPhase.Cancel);
    flushAll();
    expect(controls.scrubMs()).toBeNull();
    expect(actions.slice(beforeCancel).some((a) => a.op === 'seek')).toBe(false);
    expect(actions[actions.length - 1]).toEqual({
      kind: 'playerAction',
      op: 'scrubPreview',
      ms: null,
    });

    app.unmount();
    flushDeferredDisposals();
    h.assertZeroLeaks();
  });

  test('GestureOverlay handles single/double tap, long-press 2x boost, and locked-screen guard', () => {
    const h = setupHarness();
    const stageSig = signal(baseStage({ speed: 1.25, controlsVisible: true }));
    const controls = createPlayerControlsStore();
    controls.sync(stageSig());
    const width = signal(900);
    const height = signal(500);
    const actions: PlayerActionIntent[] = [];
    let gestureNode: NodeHandle | null = null;

    const app = mountLimApp(
      (scope) =>
        GestureOverlay(scope, {
          stage: stageSig,
          controls,
          width,
          height,
          interactions: h.interactions.registry,
          onMountGestureNode: (n) => {
            gestureNode = n;
          },
          onAction: (intent) => actions.push(intent),
        }),
      { viewport: 0, root: h.root },
    );

    expect(gestureNode).not.toBeNull();
    // Single tap toggles controls visibility.
    h.interactions.bridge.dispatchNodeClick(gestureNode!, ptr(450, 1.0));
    expect(controls.controlsVisible()).toBe(false);

    // Double tap on left third seeks -10s; right third seeks +10s; center toggles play/pause.
    h.interactions.bridge.dispatchNodeClick(gestureNode!, ptr(100, 2.0));
    h.interactions.bridge.dispatchNodeClick(gestureNode!, ptr(105, 2.18));
    expect(actions[actions.length - 1]).toEqual({
      kind: 'playerAction',
      op: 'seekRelative',
      deltaMs: -10_000,
    });

    h.interactions.bridge.dispatchNodeClick(gestureNode!, ptr(800, 3.0));
    h.interactions.bridge.dispatchNodeClick(gestureNode!, ptr(805, 3.15));
    expect(actions[actions.length - 1]).toEqual({
      kind: 'playerAction',
      op: 'seekRelative',
      deltaMs: 10_000,
    });

    h.interactions.bridge.dispatchNodeClick(gestureNode!, ptr(450, 4.0));
    h.interactions.bridge.dispatchNodeClick(gestureNode!, ptr(452, 4.15));
    expect(actions[actions.length - 1]).toEqual({ kind: 'playerAction', op: 'toggle' });

    // Long-press enables 2.0x boost; release restores original speed 1.25.
    h.interactions.bridge.dispatchNodePress(gestureNode!, true, 1);
    h.interactions.bridge.dispatchNodeLongPress(gestureNode!, ptr(450, 5.0));
    expect(controls.boostActive()).toBe(true);
    expect(actions[actions.length - 1]).toEqual({
      kind: 'playerAction',
      op: 'setSpeed',
      speed: 2.0,
    });
    h.interactions.bridge.dispatchNodePress(gestureNode!, false, 1);
    expect(controls.boostActive()).toBe(false);
    expect(actions[actions.length - 1]).toEqual({
      kind: 'playerAction',
      op: 'setSpeed',
      speed: 1.25,
    });

    // Locked screen: tap only toggles lock button visibility; never triggers seek/toggle.
    stageSig(baseStage({ fullscreen: true, locked: true, controlsVisible: true }));
    controls.sync(stageSig());
    const beforeLocked = actions.length;
    h.interactions.bridge.dispatchNodeClick(gestureNode!, ptr(450, 6.0));
    h.interactions.bridge.dispatchNodeClick(gestureNode!, ptr(450, 6.1));
    expect(actions.slice(beforeLocked).every((a) => a.op === 'setControlsVisible')).toBe(true);

    app.unmount();
    flushDeferredDisposals();
    h.assertZeroLeaks();
  });

  test('live offline state, desktop live Popover quality/line switch, and auto-next countdown work cleanly', () => {
    const h = setupHarness();
    const stageSig = signal(
      baseStage({
        live: true,
        liveOnline: false,
        liveQualities: [
          { id: 150, label: '高清' },
          { id: 10000, label: '原画' },
        ],
        liveQuality: 150,
        liveQualityLabel: '高清',
        liveLines: ['主线', '备用线'],
        liveLineIndex: 0,
      }),
    );
    const controls = createPlayerControlsStore();
    const palette = signal<ThemePalette>(DARK_PALETTE);
    const reduced = signal(true);
    const width = signal(960);
    const height = signal(540);
    const actions: PlayerActionIntent[] = [];
    const drawers: DrawerSectionId[] = [];
    let retried = 0;
    let openedAuthor = 0;

    const app = mountLimApp(
      (scope) =>
        PlayerStageView(scope, {
          stage: stageSig,
          controls,
          palette,
          interactions: h.interactions.registry,
          reduced,
          width,
          height,
          onRetry: () => retried++,
          onAuthorClick: () => openedAuthor++,
          onOpenDrawer: (sec) => drawers.push(sec),
          onAction: (intent) => actions.push(intent),
        }),
      { viewport: 0, root: h.root },
    );

    expect(Array.from(h.textsByNode.values())).toContain('当前主播未开播');
    h.interactions.bridge.dispatchNodeClick(h.findByLabel('刷新状态')!);
    h.interactions.bridge.dispatchNodeClick(h.findByLabel('前往主播空间')!);
    expect(retried).toBe(1);
    expect(openedAuthor).toBe(1);

    stageSig({ ...stageSig(), liveOnline: true, controlsVisible: true });
    flushAll();
    h.interactions.bridge.dispatchNodeClick(h.findByLabel('切换直播画质')!);
    flushAll();
    expect(controls.activeLivePopover()).toBe('quality');
    h.interactions.bridge.dispatchNodeClick(h.findByLabel('原画')!);
    flushAll();
    expect(actions).toContainEqual({ kind: 'playerAction', op: 'setQuality', quality: 10000 });
    expect(controls.activeLivePopover()).toBeNull();

    width(480);
    flushAll();
    h.interactions.bridge.dispatchNodeClick(h.findByLabel('切换直播线路')!);
    expect(drawers).toContain('line');

    width(960);
    stageSig(baseStage({ autoNext: { title: '下一曲', seconds: 5 } }));
    flushAll();
    h.interactions.bridge.dispatchNodeClick(h.findByLabel('立即播放')!);
    h.interactions.bridge.dispatchNodeClick(h.findByLabel('取消')!);
    expect(actions).toContainEqual({ kind: 'playerAction', op: 'confirmAutoNext' });
    expect(actions).toContainEqual({ kind: 'playerAction', op: 'cancelAutoNext' });

    app.unmount();
    flushDeferredDisposals();
    h.assertZeroLeaks();
  });

  test('w5fix_b04_double_tap_hud_auto_clears after transient display window', () => {
    const h = setupHarness();
    const stageSig = signal(baseStage({ durationMs: 120_000, controlsVisible: false }));
    const controls = createPlayerControlsStore();
    controls.sync(stageSig());
    const width = signal(900);
    const height = signal(500);
    const actions: PlayerActionIntent[] = [];
    let gestureNode: NodeHandle | null = null;

    const app = mountLimApp(
      (scope) =>
        GestureOverlay(scope, {
          stage: stageSig,
          controls,
          width,
          height,
          interactions: h.interactions.registry,
          onMountGestureNode: (n) => {
            gestureNode = n;
          },
          onAction: (intent) => actions.push(intent),
        }),
      { viewport: 0, root: h.root },
    );

    expect(gestureNode).not.toBeNull();
    h.interactions.bridge.dispatchNodeClick(gestureNode!, ptr(100, 2.0));
    h.interactions.bridge.dispatchNodeClick(gestureNode!, ptr(104, 2.15));
    flushAll();
    expect(controls.gestureHud()).toEqual({ mode: 'doubleTapSeek', deltaMs: -10_000 });

    // Advance native motion timers past HUD auto-hide window (~650 ms): HUD must clear automatically.
    stepMockTweens(1.0);
    flushAll();
    expect(controls.gestureHud()).toBeNull();

    app.unmount();
    flushDeferredDisposals();
    h.assertZeroLeaks();
  });

  test('w5fix_a03_stage_and_timeline_unbind_retains_handle_for_retry_on_throw', () => {
    const h = setupHarness();
    const gAny = globalThis as unknown as {
      __lim_stage_surface?: {
        unbindStage(id: number): void;
        unbindTimeline(id: number): void;
      };
    };
    const origStageUnbind = gAny.__lim_stage_surface!.unbindStage;
    const origTimelineUnbind = gAny.__lim_stage_surface!.unbindTimeline;
    let stageUnbindAttempts = 0;
    let timelineUnbindAttempts = 0;
    gAny.__lim_stage_surface!.unbindStage = (id: number) => {
      stageUnbindAttempts += 1;
      if (stageUnbindAttempts === 1) throw new Error('transient stage unbind error');
      origStageUnbind(id);
    };
    gAny.__lim_stage_surface!.unbindTimeline = (id: number) => {
      timelineUnbindAttempts += 1;
      if (timelineUnbindAttempts === 1) throw new Error('transient timeline unbind error');
      origTimelineUnbind(id);
    };

    const stageSig = signal(baseStage({ controlsVisible: true }));
    const controls = createPlayerControlsStore();
    controls.sync(stageSig());
    const palette = signal<ThemePalette>(DARK_PALETTE);
    const reduced = signal(true);
    const width = signal(960);
    const height = signal(540);

    const app = mountLimApp(
      (scope) =>
        PlayerStageView(scope, {
          stage: stageSig,
          controls,
          palette,
          interactions: h.interactions.registry,
          reduced,
          width,
          height,
          onAction: () => {},
        }),
      { viewport: 0, root: h.root },
    );
    flushAll();
    expect(h.stageBinds.size).toBe(1);
    expect(h.timelineBinds.size).toBe(1);

    // First unmount attempt encounters transient throw inside scope.onCleanup;
    // onResourceDispose(Reactive) retries unbind cleanly because handle wasn't cleared prematurely!
    try {
      app.unmount();
    } catch {
      // ignore first-pass throw from onCleanup
    }
    flushDeferredDisposals();
    expect(stageUnbindAttempts).toBeGreaterThanOrEqual(2);
    expect(timelineUnbindAttempts).toBeGreaterThanOrEqual(2);
    expect(h.stageBinds.size).toBe(0);
    expect(h.timelineBinds.size).toBe(0);
  });
});
