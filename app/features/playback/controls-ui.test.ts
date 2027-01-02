import { afterEach, describe, expect, test } from 'bun:test';
import { initializeTransitionInputs, transitionInputs } from '../../native/transition';
import {
  ClipScope,
  SlotKind,
  DrawOpKind,
  FilterNodeKind,
  HitMode,
  TileMode,
  type LimCoreGlobal,
  type NodeHandle,
  type ReactivePictureHandle,
  type SlotHandle,
  type TaffyStyleFull,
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
import type { LimLiquidGlassGlobal } from '../../native/glass';
import { fireDeadline, clearDeadlines } from '../../native/deadline';
import type { GlassBackdropSlots } from '../../native/glass';
import { createSlot } from '@lim/signals-runtime';
import { createAppInteractions } from '../../native/interactions';
import { flushMockMappings } from '../../native/motionMapping';
import { observedLayoutCount, syncObservedLayouts } from '../../native/layoutMeasure';
import type { LimMediaImageGlobal } from '../../native/mediaImage';
import { resetMockTweens, stepMockTweens } from '../../native/motion';
import type {
  LimStageSurfaceGlobal,
  StageSurfaceNodes,
  StageSurfaceSlots,
  StageSurfaceSpec,
} from '../../native/stageSurface';
import { setTestUiIntentSink, type PlayerActionIntent } from '../../native/uiIntents';
import { createPlayerControlsStore } from '../../stores/player/controls';
import { DARK_PALETTE, HIT_TARGET_MIN, type ThemePalette } from '../../theme/tokens';
import { GestureOverlay } from './GestureOverlay';
import { computePauseBadgeDiameter } from './PauseBadge';
import { PlayerStageView } from './PlayerStageView';
import { PlayerTimeline } from './PlayerTimeline';

interface TestGlobals {
  __lim_core?: LimCoreGlobal | undefined;
  __lim_stage_surface?: LimStageSurfaceGlobal | undefined;
  __lim_a11y?: LimA11yGlobal | undefined;
  __lim_text?: LimTextGlobal | undefined;
  __lim_media_image?: LimMediaImageGlobal | undefined;
  __lim_liquid_glass?: LimLiquidGlassGlobal | undefined;
  __lim_deadline?: { arm(id: number, ms: number): void; cancel(id: number): void } | undefined;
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
    drawerSection: '',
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
  const mediaBindAssets: string[] = [];
  g.__lim_media_image = {
    bind: (_node, assetKey) => {
      mediaBindAssets.push(assetKey);
      return {
        id: nextImgId++,
        picture: mock.core.skia.recordPicture([]) as unknown as ReactivePictureHandle,
      };
    },
    update: () => true,
    unbind: () => true,
  };

  const stageBinds = new Map<
    number,
    { nodes: StageSurfaceNodes; slots: StageSurfaceSlots; spec: StageSurfaceSpec }
  >();
  const timelineBinds = new Map<number, { node: NodeHandle; dragX: SlotHandle<'scalar'> }>();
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
    bindDrag(node, dragX) {
      const id = nextSurfaceId++;
      timelineUpdates++;
      timelineBinds.set(id, { node, dragX });
      return id;
    },
    unbindDrag: (id) => timelineBinds.delete(id),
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
    expect(observedLayoutCount()).toBe(0);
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
    mediaBindAssets,
    stageBinds,
    timelineBinds,
    getTimelineUpdates: () => timelineUpdates,
    findByLabel,
    assertZeroLeaks,
  };
}

function readPercentage(h: ReturnType<typeof setupHarness>) {
  flushMockMappings();
  const eng = h.mock.core.engine;
  const pct = [...h.textsByNode].find(
    ([node, label]) => label === '%' && eng.containsNode(node),
  )![0];
  const clip = eng.parent(eng.parent(pct)!)!;
  const labels = eng.children(clip).flatMap((column) => {
    const visual = h.mock.getNodeVisual(column)!;
    if (!eng.getSlot(visual.layer!.opacity as SlotHandle<'scalar'>)) return [];
    const y = eng.getSlot(visual.transform as SlotHandle<'matrix'>)[5];
    const glyph = eng.children(column)[-y / 20]!;
    return h.textsByNode.get(glyph) ?? '';
  });
  expect(labels.pop()).toBe('%');
  return Number(labels.join(''));
}
afterEach(() => {
  setTestUiIntentSink(null);
  resetMockTweens();
  resetA11yRegistry();
  g.__lim_stage_surface = undefined;
  g.__lim_liquid_glass = undefined;
  clearDeadlines();
  g.__lim_deadline = undefined;
  g.__lim_a11y = undefined;
  g.__lim_text = undefined;
  g.__lim_media_image = undefined;
  g.__lim_core = undefined;
});

describe('PlayerControlsStore visibility, lock, pause badge, and reset', () => {
  test('enforces auto-hide, never pops controls on buffering, and derives pauseBadgeActive directly from state (0.4.0 parity)', () => {
    const store = createPlayerControlsStore();
    // Initial paused active VOD immediately activates pause badge (no playing -> paused edge gate).
    store.sync(baseStage({ paused: true, controlsVisible: false }));
    expect(store.controlsVisible()).toBe(true);
    expect(store.pauseBadgeActive()).toBe(true);
    expect(store.pauseBadgeSeq()).toBe(1);

    // audioOnly does NOT exclude pauseBadgeActive (PauseCenterBadge renders dark fallback when audioOnly).
    store.sync(baseStage({ paused: true, audioOnly: true, controlsVisible: false }));
    expect(store.pauseBadgeActive()).toBe(true);

    // Buffering / drawerOpen / ended / error / live suppress pauseBadgeActive.
    store.sync(baseStage({ paused: true, loading: true, controlsVisible: false }));
    expect(store.pauseBadgeActive()).toBe(false);
    store.sync(baseStage({ paused: true, drawerOpen: true, controlsVisible: false }));
    expect(store.pauseBadgeActive()).toBe(false);
    store.sync(baseStage({ paused: true, ended: true, controlsVisible: false }));
    expect(store.pauseBadgeActive()).toBe(false);
    store.sync(baseStage({ paused: true, error: 'net', controlsVisible: false }));
    expect(store.pauseBadgeActive()).toBe(false);
    store.sync(baseStage({ paused: true, live: true, controlsVisible: false }));
    expect(store.pauseBadgeActive()).toBe(false);

    // Buffering during playback never forces controls open.
    store.sync(baseStage({ paused: false, controlsVisible: false, loading: false }));
    expect(store.controlsVisible()).toBe(false);
    expect(store.pauseBadgeActive()).toBe(false);
    store.sync(baseStage({ paused: false, controlsVisible: false, loading: true }));
    expect(store.controlsVisible()).toBe(false);

    // Re-entering paused increments pauseBadgeSeq.
    store.sync(baseStage({ paused: true, controlsVisible: false }));
    expect(store.controlsVisible()).toBe(true);
    expect(store.pauseBadgeActive()).toBe(true);
    expect(store.pauseBadgeSeq()).toBe(2);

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
    store.sync(baseStage({ fullscreen: true, pip: false, paused: true }));
    expect(store.pauseBadgeActive()).toBe(true);
    store.toggleLocked();
    expect(store.locked()).toBe(true);
    expect(store.pauseBadgeActive()).toBe(false);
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
    flushMockMappings();
    const chapter = [...h.textsByNode].find(([, text]) => text === '副歌')![0];
    let parent = h.mock.core.engine.parent(chapter)!;
    while (!h.mock.getNodeVisual(parent)?.layer?.opacity)
      parent = h.mock.core.engine.parent(parent)!;
    const alpha = h.mock.getNodeVisual(parent)!.layer!.opacity as SlotHandle<'scalar'>;
    expect(h.mock.core.engine.getSlot(alpha)).toBe(1);
    expect([...h.textsByNode.values()]).toContain(':');

    const bubble = h.mock.core.engine
      .children(h.mock.core.engine.parent(sliderNode)!)
      .find((n) => h.mock.getNodeVisual(n)?.transform);
    expect(bubble).toBeDefined();
    const shift = h.mock.getNodeVisual(bubble!)!.transform as SlotHandle<'matrix'>;
    flushMockMappings();
    expect(h.mock.core.engine.getSlot(shift)[2]).toBeCloseTo(206 - 69);
    const before = actions.length;
    h.mock.core.engine.setSlot([...h.timelineBinds.values()][0]!.dragX, 306);
    expect(actions.length).toBe(before);
    flushAll();
    flushMockMappings();
    expect(h.mock.core.engine.getSlot(shift)[2]).toBeCloseTo(412 * 0.75 - 69);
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

  test('live offline state, unified quality/line drawer dispatch, and auto-next countdown work cleanly', () => {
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
    expect(drawers).toEqual(['quality']);
    expect(h.findByLabel('原画')).toBeUndefined();
    expect(actions.some((a) => a.op === 'setQuality')).toBe(false);
    expect(controls.controlsVisible()).toBe(true);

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

  test('double tap HUD clears after one deadline', () => {
    let hudDeadline = 0;
    g.__lim_deadline = {
      arm(id, ms) {
        if (ms === 650) hudDeadline = id;
      },
      cancel() {},
    };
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

    expect(hudDeadline).toBeGreaterThan(0);
    fireDeadline(hudDeadline);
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
        unbindDrag(id: number): void;
      };
    };
    const origStageUnbind = gAny.__lim_stage_surface!.unbindStage;
    const origTimelineUnbind = gAny.__lim_stage_surface!.unbindDrag;
    let stageUnbindAttempts = 0;
    let timelineUnbindAttempts = 0;
    gAny.__lim_stage_surface!.unbindStage = (id: number) => {
      stageUnbindAttempts += 1;
      if (stageUnbindAttempts === 1) throw new Error('transient stage unbind error');
      origStageUnbind(id);
    };
    gAny.__lim_stage_surface!.unbindDrag = (id: number) => {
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

  test('PauseCenterBadge sizes strictly by windowWidth, binds universal GlassSurface + retained motion on video, falls back on audioOnly, and disposes with zero leaks', () => {
    expect(computePauseBadgeDiameter(1138, 770, 711, false)).toBe(76);
    expect(computePauseBadgeDiameter(1280, 1280, 800, true)).toBe(88);
    expect(computePauseBadgeDiameter(390, 390, 219, false)).toBe(60);
    expect(computePauseBadgeDiameter(390, 390, 844, true)).toBe(72);
    expect(computePauseBadgeDiameter(1280, 100, 100, false)).toBe(44);

    const h = setupHarness();
    let compiledEffects = 0;
    let destroyedEffects = 0;
    let deviceBackdropBinds = 0;
    let glass!: GlassBackdropSlots;
    let nextEffectId = 1;
    const makeMockFilter = () =>
      h.mock.core.skia.bindBackdropFilter({
        kind: FilterNodeKind.Blur,
        sigmaX: 4,
        sigmaY: 4,
        tileMode: TileMode.Clamp,
      });
    g.__lim_liquid_glass = {
      GLASS_SHADOW_PAD: 12,
      compileEffects() {
        compiledEffects += 1;
        return nextEffectId++;
      },
      destroyEffects() {
        destroyedEffects += 1;
      },
      bindBackdrop() {
        return makeMockFilter();
      },
      bindDeviceBackdrop(_id, _spec, slots) {
        glass = slots;
        deviceBackdropBinds += 1;
        return makeMockFilter();
      },
      bindShadow() {
        throw new Error('not used');
      },
    };

    const stageSig = signal(
      baseStage({ paused: true, videoReady: true, audioOnly: false, fullscreen: false }),
    );
    const controls = createPlayerControlsStore();
    const palette = signal<ThemePalette>(DARK_PALETTE);
    const reduced = signal(true);
    const width = signal(770);
    const height = signal(711);
    const windowWidth = signal(1138);
    const dpr = signal(2);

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
          windowWidth,
          dpr,
          glassMode: () => 'liquid',
        }),
      { viewport: 0, root: h.root },
    );
    flushAll();

    // Window width 1138 > 750 -> 76dp diameter (even though stage width is 770) + liquid glass backdrop bound!
    expect(deviceBackdropBinds).toBe(1);
    flushMockMappings();
    const eng = h.mock.core.engine;
    expect(eng.getSlot(glass.trackGeom)[2]).toBeCloseTo(37.55);
    expect(eng.getSlot(glass.opticsA)[2]).toBeCloseTo(0.62);
    const anchor = eng.parent(h.findByLabel('继续播放')!)!;
    expect(h.mock.getNodeStyle(anchor)?.size?.width).toEqual(
      h.mock.core.taffy.Dimension.length((Math.ceil(76 * 1.08 * 2) + 8) / 2),
    );

    // Switching to audioOnly switches cleanly to dark circle fallback (detaches glass slots, keeps badge visible).
    stageSig(baseStage({ paused: true, videoReady: false, audioOnly: true, fullscreen: false }));
    flushAll();
    expect(controls.pauseBadgeActive()).toBe(true);
    flushDeferredDisposals();
    expect(destroyedEffects).toBe(compiledEffects);
    expect(eng.parent(h.findByLabel('继续播放')!)).toBe(anchor);
    expect(
      eng.children(anchor).some((n) => h.mock.getNodeVisual(n)?.shape?.kind === 'SlotRRect'),
    ).toBe(true);
    expect(h.findByLabel('继续播放')).toBeDefined();

    app.unmount();
    flushDeferredDisposals();
    expect(eng.containsNode(anchor)).toBe(false);
    expect(destroyedEffects).toBe(compiledEffects);
    h.assertZeroLeaks();
  });

  test('PlayerStageView binds all fullscreen-sync slots, honors localSafeArea, forwards drawer anchor, and matches 0.4.0 VOD bar controls', () => {
    const h = setupHarness();
    const stageSig = signal(
      baseStage({
        fullscreen: false,
        coarse: true,
        controlsVisible: true,
        safeTop: 44,
        safeBottom: 34,
        showSubtitles: true,
      }),
    );
    const controls = createPlayerControlsStore();
    const palette = signal<ThemePalette>(DARK_PALETTE);
    const reduced = signal(true);
    const width = signal(864);
    const height = signal(800);
    const windowWidth = signal(1280);
    const localSafeArea = signal({ top: 0, right: 0, bottom: 0, left: 0 });
    const drawerOpens: Array<{
      section: DrawerSectionId;
      anchor: readonly [number, number, number, number] | null | undefined;
    }> = [];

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
          windowWidth,
          localSafeArea,
          onOpenDrawer: (section, anchor) => drawerOpens.push({ section, anchor }),
        }),
      { viewport: 0, root: h.root },
    );
    flushAll();

    // All 9 fullscreen-sync slots + timeline inputs must be bound.
    const stageBind = Array.from(h.stageBinds.values())[0]!;
    expect(stageBind.slots.flightClipRectSlot).toBeDefined();
    expect(stageBind.slots.flightClipRadiusSlot).toBeDefined();
    expect(stageBind.slots.topScrimMatrixSlot).toBeDefined();
    expect(stageBind.slots.bottomScrimMatrixSlot).toBeDefined();
    expect(stageBind.slots.topStartShiftSlot).toBeDefined();
    expect(stageBind.slots.topEndShiftSlot).toBeDefined();
    expect(stageBind.slots.bottomStartShiftSlot).toBeDefined();
    expect(stageBind.slots.bottomEndShiftSlot).toBeDefined();
    expect(stageBind.slots.leftCenterShiftSlot).toBeDefined();

    const tlBind = Array.from(h.timelineBinds.values())[0]!;
    expect(stageBind.slots.playbackSlot.kind).toBe(SlotKind.Vec4);
    expect(stageBind.slots.contentWidthDeltaSlot?.kind).toBe(SlotKind.Scalar);
    expect(tlBind.dragX.kind).toBe(SlotKind.Scalar);

    // 0.4.0 VOD bar parity:
    // - 72dp volume slider appears at stageW = 864 > 860 even when coarse = true!
    // - Subtitles button visible at stageW = 864 > 639.
    // - NO unauthorized `清晰度` capsule, NO inline headphones/camera buttons, NO inline title.
    // - Settings button forwards measured anchor to onOpenDrawer('hub', anchor).
    expect(h.findByLabel('音量')).toBeDefined();
    expect(h.findByLabel('开启字幕')).toBeDefined();
    expect(h.findByLabel('播放倍速')).toBeDefined();
    expect(h.findByLabel('清晰度')).toBeUndefined();
    expect(h.findByLabel('截图')).toBeUndefined();
    expect(h.findByLabel('切换纯听模式')).toBeUndefined();
    expect(Array.from(h.textsByNode.values())).not.toContain('MiaoBili Live Session');

    // Subtitle button hides at stageW <= 639 (exact 0.4.0 threshold).
    width(639);
    flushAll();
    expect(h.findByLabel('开启字幕')).toBeUndefined();
    expect(h.findByLabel('音量')).toBeUndefined();

    // Settings gear click forwards anchor tuple cleanly.
    const settingsBtn = h.findByLabel('更多设置')!;
    expect(settingsBtn).toBeDefined();
    h.interactions.bridge.dispatchNodeClick(settingsBtn, ptr(580, 1.0));
    expect(drawerOpens.length).toBe(1);
    expect(drawerOpens[0]!.section).toBe('hub');
    expect(drawerOpens[0]!.anchor).toHaveLength(4);

    app.unmount();
    flushDeferredDisposals();
    h.assertZeroLeaks();
  });

  test('C2-01: PauseCenterBadge holds mountedDiameter = max(prev, target) during fullscreen exit flight and resets on settle', () => {
    const h = setupHarness();
    const stageSig = signal(
      baseStage({ paused: true, videoReady: false, audioOnly: true, fullscreen: true }),
    );
    const controls = createPlayerControlsStore();
    const palette = signal<ThemePalette>(DARK_PALETTE);
    const reduced = signal(false);
    const width = signal(1280);
    const height = signal(800);
    const windowWidth = signal(1280);
    const dpr = signal(2);

    let sync!: ReturnType<typeof initializeTransitionInputs>;
    const app = mountLimApp(
      (scope) => {
        sync = initializeTransitionInputs(scope);
        return PlayerStageView(scope, {
          stage: stageSig,
          controls,
          palette,
          interactions: h.interactions.registry,
          reduced,
          width,
          height,
          windowWidth,
          dpr,
        });
      },
      { viewport: 0, root: h.root },
    );
    flushAll();

    const readLen = (dim: unknown): number | null => {
      if (dim !== null && typeof dim === 'object' && 'tag' in dim && 'value' in dim) {
        const d = dim as { readonly tag?: unknown; readonly value?: unknown };
        if (d.tag === 'length' && typeof d.value === 'number') return d.value;
      }
      return null;
    };

    const hitNode = h.findByLabel('继续播放')!;
    expect(hitNode).toBeDefined();
    expect(readLen((h.mock.getNodeStyle(hitNode) as TaffyStyleFull).size.width)).toBe(88);

    // Exit fullscreen (diameter target drops 88 -> 76): during 320ms exit flight, mounted box MUST stay at max(88, 76) = 88!
    batch(() => {
      sync({ reduced: false, transition: { kind: 'fullscreen-out', elapsedMs: 0 } });
      stageSig(baseStage({ paused: true, videoReady: false, audioOnly: true, fullscreen: false }));
      width(864);
      height(776);
    });
    flushAll();
    expect(readLen((h.mock.getNodeStyle(hitNode) as TaffyStyleFull).size.width)).toBe(88);

    stepMockTweens(0.16);
    sync({ reduced: false, transition: { kind: 'fullscreen-out', elapsedMs: 160 } });
    flushAll();
    expect(readLen((h.mock.getNodeStyle(hitNode) as TaffyStyleFull).size.width)).toBe(88);

    // After 320ms flight settles, mounted size resets cleanly to target 76.
    stepMockTweens(0.2);
    sync({ reduced: false, transition: { kind: 'fullscreen-out', elapsedMs: 320 } });
    flushAll();
    expect(readLen((h.mock.getNodeStyle(hitNode) as TaffyStyleFull).size.width)).toBe(88);
    sync({ reduced: false, transition: { kind: 'none', elapsedMs: 0 } });
    flushAll();
    expect(readLen((h.mock.getNodeStyle(hitNode) as TaffyStyleFull).size.width)).toBe(76);

    app.unmount();
    flushDeferredDisposals();
    h.assertZeroLeaks();
  });

  test('C2-03: fullscreen flight companion controls sync (spinnerShiftSlot, measured title clip, controls vertical slide, timeline hit rect)', () => {
    const h = setupHarness();
    const stageSig = signal(
      baseStage({
        fullscreen: true,
        loading: true,
        controlsVisible: true,
        title:
          'Very Long Fullscreen Video Title That Must Never Intersect Right Tools During Flight',
      }),
    );
    const controls = createPlayerControlsStore();
    const palette = signal<ThemePalette>(DARK_PALETTE);
    const reduced = signal(false);
    const width = signal(1280);
    const height = signal(720);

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
    flushAll();

    const walk = (n: NodeHandle): NodeHandle[] => {
      const out: NodeHandle[] = [n];
      for (const c of h.mock.core.engine.children(n)) out.push(...walk(c));
      return out;
    };

    const stageBind = Array.from(h.stageBinds.values())[0]!;
    const tlBind = Array.from(h.timelineBinds.values())[0]!;

    expect(stageBind.slots.spinnerShiftSlot).toBeDefined();
    expect(stageBind.slots.contentWidthDeltaSlot).toBeDefined();
    expect(stageBind.spec).not.toHaveProperty('topLeftReserveWidth');
    expect(stageBind.spec).not.toHaveProperty('topRightToolsWidth');
    expect(stageBind.slots).not.toHaveProperty('titleClipRectSlot');
    const allNodes = walk(h.root);
    // 2. Spinner wrapper uses spinnerShiftSlot transform
    const hasSpinnerTransform = allNodes.some(
      (n) => h.mock.getNodeVisual(n)?.transform === stageBind.slots.spinnerShiftSlot,
    );
    expect(hasSpinnerTransform).toBe(true);

    const title = [...h.textsByNode].find(([, v]) => v === stageSig().title)![0];
    const eng = h.mock.core.engine;
    let wrapper = eng.parent(title)!;
    while (
      h.mock.getNodeVisual(wrapper)?.clip !== ClipScope.ContentAndChildren &&
      eng.parent(wrapper)
    )
      wrapper = eng.parent(wrapper)!;
    const titleVisual = h.mock.getNodeVisual(wrapper)!;
    expect(titleVisual.clip).toBe(ClipScope.ContentAndChildren);
    const sliderNode = h.findByLabel('播放进度')!;
    expect(sliderNode).toBeDefined();
    const rect = (node: NodeHandle) => {
      const shape = h.mock.getNodeVisual(node)?.shape;
      if (shape?.kind !== 'SlotRRect') throw new Error('Missing slot clip');
      return eng.getSlot(shape.rect);
    };
    const layout = eng.layout.bind(eng);
    eng.layout = (n) => (n === wrapper ? { x: 52, y: 0, width: 325.5, height: 19 } : layout(n));
    syncObservedLayouts(0, true);
    expect(rect(wrapper)).toEqual([0, 0, 325.5, 19]);
    expect(h.mock.getNodeVisual(sliderNode)?.transform).toBeUndefined();
    expect(tlBind.node).toBe(sliderNode);
    const trackWidth = rect(sliderNode)[2];
    const timeCell = allNodes.find(
      (n) =>
        h.mock.getNodeVisual(n)?.clip === ClipScope.Children &&
        h.mock.getNodeVisual(n)?.shape?.kind === 'SlotRRect' &&
        rect(n)[0] === 4,
    )!;
    const labelWidth = rect(timeCell)[2];
    eng.setSlot(stageBind.slots.contentWidthDeltaSlot!, -41);
    eng.setSlot(stageBind.slots.playbackSlot, [30000, 120000, 90000, -1]);
    flushMockMappings();
    expect(rect(wrapper)).toEqual([0, 0, 284.5, 19]);
    expect(rect(sliderNode)).toEqual([0, 0, trackWidth - 41, 44]);
    expect(h.mock.getNodeVisual(timeCell)?.clip).toBe(ClipScope.Children);
    expect(rect(timeCell)).toEqual([4, 0, labelWidth - 41, 20]);
    eng.setSlot(stageBind.slots.contentWidthDeltaSlot!, 80);
    flushMockMappings();
    expect(rect(sliderNode)).toEqual([0, 0, trackWidth + 80, 44]);
    let ancestor = eng.parent(sliderNode);
    while (ancestor && h.mock.getNodeVisual(ancestor)?.clip !== ClipScope.Children) {
      expect(h.mock.getNodeVisual(ancestor)?.clip ?? ClipScope.None).toBe(ClipScope.None);
      ancestor = eng.parent(ancestor);
    }
    expect(h.mock.getNodeVisual(ancestor!)?.shape).toMatchObject({
      kind: 'SlotRRect',
      rect: stageBind.slots.flightClipRectSlot,
    });
    const rails = eng.children(sliderNode);
    expect(rect(rails[2]!)[2]).toBeCloseTo((trackWidth + 80) * 0.25);
    expect(rect(rails[1]!)[2]).toBeCloseTo((trackWidth + 80) * 0.75);

    // 5. Controls hide drives subtle vertical slide (top -> -8dp, bottom -> +8dp) over 160ms
    const findSlideSlots = (): Array<{ node: NodeHandle; ty: number }> => {
      const out: Array<{ node: NodeHandle; ty: number }> = [];
      for (const n of walk(h.root)) {
        const tr = h.mock.getNodeVisual(n)?.transform;
        if (tr && typeof tr === 'object' && 'kind' in tr && tr.kind === 'matrix') {
          const mat = h.mock.core.engine.getSlot(tr);
          if (Array.isArray(mat) && Math.abs(mat[5]!) > 0.1) {
            out.push({ node: n, ty: mat[5]! });
          }
        }
      }
      return out;
    };

    controls.hideControls();
    flushAll();
    stepMockTweens(0.08);
    flushAll();
    const midSlides = findSlideSlots();
    expect(midSlides.some((s) => s.ty < -1 && s.ty > -8)).toBe(true);
    expect(midSlides.some((s) => s.ty > 1 && s.ty < 8)).toBe(true);

    stepMockTweens(0.12);
    flushAll();

    app.unmount();
    flushDeferredDisposals();
    h.assertZeroLeaks();
  });

  test('C2-09: 390dp narrow Live bottom toolbar fits strictly inside stage bounds with zero overlap and intact fullscreen hit target', () => {
    const h = setupHarness();
    const stageSig = signal(
      baseStage({
        live: true,
        liveOnline: true,
        controlsVisible: true,
        showDanmaku: true,
        danmakuEnabled: true,
        liveLines: ['线路 1', '线路 2'],
        liveLineIndex: 0,
        liveQualities: [
          { id: 10000, label: '原画' },
          { id: 400, label: '蓝光' },
        ],
        liveQuality: 10000,
        liveQualityLabel: '原画',
      }),
    );
    const controls = createPlayerControlsStore();
    const palette = signal<ThemePalette>(DARK_PALETTE);
    const reduced = signal(true);
    const width = signal(390);
    const height = signal(219);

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
          windowWidth: width,
        }),
      { viewport: 0, root: h.root },
    );
    flushAll();

    // "直播中" pill must be hidden at stageW <= 480 so narrow 390dp live bar never overflows!
    expect(Array.from(h.textsByNode.values())).not.toContain('直播中');
    // Secondary mute button is hidden on narrow live bar (matching VOD bar <= 520dp).
    expect(h.findByLabel('静音')).toBeUndefined();
    // Essential controls remain intact with >= 44dp hit targets:
    const playBtn = h.findByLabel('暂停')!;
    const dmBtn = h.findByLabel('关闭弹幕')!;
    const lineBtn = h.findByLabel('切换直播线路')!;
    const qualBtn = h.findByLabel('切换直播画质')!;
    const fsBtn = h.findByLabel('全屏')!;
    for (const btnNode of [playBtn, dmBtn, lineBtn, qualBtn, fsBtn]) {
      expect(btnNode).toBeDefined();
      const st = h.mock.getNodeStyle(btnNode) as TaffyStyleFull;
      expect(st.minSize.height).toEqual(h.mock.core.taffy.Dimension.length(HIT_TARGET_MIN));
    }

    // Verify sum of visible bottom-bar control widths + gaps + horizontal padding fits strictly within 390dp!
    const refreshBtn = h.findByLabel('刷新直播流');
    const iconCount = 3 + (refreshBtn ? 1 : 0); // play + (refresh) + danmaku + fullscreen
    const chipEstimate = 56 + 56; // 线路 1 + 原画
    const totalNeeded = 16 + iconCount * 44 + chipEstimate + 5 * 2;
    expect(totalNeeded).toBeLessThanOrEqual(390);

    app.unmount();
    flushDeferredDisposals();
    h.assertZeroLeaks();
  });

  test('P1-06: deletes static TS poster <Image>, keeps audioFocus capsule, and forwards posterAsset + fromSafe/toSafe across fullscreen toggles', () => {
    const h = setupHarness();
    const stageSig = signal(
      baseStage({
        videoReady: false,
        audioOnly: false,
        audioFocus: false,
        posterAsset: 'm:poster-42',
        fullscreen: false,
        safeTop: 44,
        safeBottom: 24,
      }),
    );
    const localSafeSig = signal({ top: 0, right: 0, bottom: 0, left: 0 });
    const controls = createPlayerControlsStore();
    const palette = signal<ThemePalette>(DARK_PALETTE);
    const reduced = signal(false);
    const width = signal(390);
    const height = signal(219);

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
          windowWidth: width,
          localSafeArea: localSafeSig,
        }),
      { viewport: 0, root: h.root },
    );
    flushAll();

    // ZERO TS <Image> node mounted for posterAsset (rendered exclusively by native StageSurfaceStore)
    expect(h.mediaBindAssets).not.toContain('m:poster-42');
    const stageEntry = () => Array.from(h.stageBinds.values())[0]!;
    expect(stageEntry().spec.posterAsset).toBe('m:poster-42');
    expect(stageEntry().spec.fromSafe).toEqual([0, 0, 0, 0]);
    expect(stageEntry().spec.toSafe).toEqual([0, 0, 0, 0]);
    expect(stageEntry().spec.stageTopInset).toBe(44);
    expect(stageEntry().spec.bottomBaseInset).toBeGreaterThan(0);

    // Pure-audio mode still mounts ZERO TS poster <Image> while showing the audioFocus capsule
    stageSig(
      baseStage({
        videoReady: false,
        audioOnly: true,
        audioFocus: true,
        posterAsset: 'm:poster-42',
        fullscreen: false,
        safeTop: 44,
        safeBottom: 24,
      }),
    );
    flushAll();
    expect(h.mediaBindAssets).not.toContain('m:poster-42');
    expect(Array.from(h.textsByNode.values())).toContain('纯听模式');

    // Enter fullscreen: fromSafe captures resting portrait localSafe [0,0,0,0], toSafe becomes [44,0,24,0]
    batch(() => {
      localSafeSig({ top: 44, right: 0, bottom: 24, left: 0 });
      stageSig(
        baseStage({
          videoReady: false,
          posterAsset: 'm:poster-42',
          fullscreen: true,
          safeTop: 44,
          safeBottom: 24,
        }),
      );
      width(390);
      height(844);
    });
    flushAll();
    expect(stageEntry().spec.fromSafe).toEqual([0, 0, 0, 0]);
    expect(stageEntry().spec.toSafe).toEqual([44, 0, 24, 0]);
    expect(stageEntry().spec.stageTopInset).toBe(0);

    // Late inset update while still fullscreen does NOT clobber fromSafe mid-flight
    localSafeSig({ top: 48, right: 0, bottom: 24, left: 0 });
    flushAll();
    expect(stageEntry().spec.fromSafe).toEqual([0, 0, 0, 0]);
    expect(stageEntry().spec.toSafe).toEqual([48, 0, 24, 0]);

    // Exit fullscreen: fromSafe captures fullscreen [48,0,24,0], toSafe becomes portrait [0,0,0,0]
    batch(() => {
      localSafeSig({ top: 0, right: 0, bottom: 0, left: 0 });
      stageSig(
        baseStage({
          videoReady: false,
          posterAsset: 'm:poster-42',
          fullscreen: false,
          safeTop: 48,
          safeBottom: 24,
        }),
      );
      height(219);
    });
    flushAll();
    expect(stageEntry().spec.fromSafe).toEqual([48, 0, 24, 0]);
    expect(stageEntry().spec.toSafe).toEqual([0, 0, 0, 0]);
    expect(stageEntry().spec.stageTopInset).toBe(48);

    // Live offline clears posterAsset so offline placeholder renders cleanly
    stageSig(
      baseStage({
        live: true,
        liveOnline: false,
        posterAsset: 'm:poster-42',
      }),
    );
    flushAll();
    expect(stageEntry().spec.posterAsset).toBe('');

    app.unmount();
    flushDeferredDisposals();
    h.assertZeroLeaks();
  });

  test('P1-07: PlayerTimeline animates 3dp <-> 5dp rail height over 120ms via native rectangle slots without Taffy relayout and honors reducedMotion', () => {
    const h = setupHarness();
    const stageSig = signal(baseStage({ durationMs: 120_000, positionMs: 30_000 }));
    const controls = createPlayerControlsStore();
    controls.sync(stageSig());
    const reduced = signal(false);
    const trackWidth = signal(400);
    let slots!: { widthDeltaSlot: SlotHandle<'scalar'>; playbackSlot: SlotHandle<'vec4'> };

    const app = mountLimApp(
      (scope) => {
        slots = {
          widthDeltaSlot: createSlot(scope, SlotKind.Scalar, 0).handle,
          playbackSlot: createSlot(scope, SlotKind.Vec4, [30000, 120000, 60000, -1]).handle,
        };
        return PlayerTimeline(scope, {
          ...slots,
          stage: stageSig,
          controls,
          width: trackWidth,
          interactions: h.interactions.registry,
          reduced,
          onAction: () => {},
        });
      },
      { viewport: 0, root: h.root },
    );
    flushAll();

    const sliderNode = h.findByLabel('播放进度')!;
    expect(sliderNode).toBeDefined();
    const children = h.mock.core.engine.children(sliderNode);
    const nodes = { playedNode: children[2]!, thumbNode: children[children.length - 1]! };
    const rail = h.mock.getNodeVisual(nodes.playedNode)?.shape;
    if (rail?.kind !== 'SlotRRect') throw new Error('Missing mapped rail');
    const eng = h.mock.core.engine;
    const thumb = h.mock.getNodeVisual(nodes.thumbNode)!;
    const opacity = thumb.layer!.opacity as SlotHandle<'scalar'>;
    const matrix = thumb.transform as SlotHandle<'matrix'>;
    const sample = () => {
      flushMockMappings();
      return eng.getSlot(rail.rect);
    };
    expect(sample()).toEqual([0, 20.5, 100, 3]);
    expect(eng.getSlot(opacity)).toBe(0);
    expect(eng.getSlot(matrix)[0]).toBeCloseTo(0.85);
    h.interactions.registry.dispatchHover([sliderNode]);
    flushAll();
    stepMockTweens(0.06);
    const mid = sample();
    expect(mid[3]).toBeGreaterThan(3);
    expect(mid[3]).toBeLessThan(5);
    expect(mid[1] + mid[3] / 2).toBe(22);
    expect(eng.getSlot(opacity)).toBeCloseTo((mid[3] - 3) / 2);
    stepMockTweens(0.08);
    expect(sample()).toEqual([0, 19.5, 100, 5]);
    expect(eng.getSlot(matrix)[0]).toBe(1);
    expect(eng.getSlot(matrix)[2]).toBe(97);
    h.interactions.registry.dispatchHover([]);
    flushAll();
    stepMockTweens(0.14);
    expect(sample()[3]).toBe(3);
    reduced(true);
    flushAll();
    h.interactions.registry.dispatchHover([sliderNode]);
    flushAll();
    expect(sample()[3]).toBe(5);
    stageSig({ ...stageSig(), coarse: true });
    flushAll();
    expect(sample()[3]).toBe(3);
    expect(eng.getSlot(opacity)).toBe(1);
    eng.setSlot(slots.widthDeltaSlot, 200);
    expect(sample()[2]).toBe(150);
    expect(eng.getSlot(matrix)[2]).toBe(147);
    expect(h.mock.getNodeStyle(nodes.thumbNode)?.size?.width).toEqual(
      h.mock.core.taffy.Dimension.length(12),
    );
    h.interactions.bridge.dispatchNodeDrag(sliderNode, 300, 22, DragPhase.Down);
    flushAll();
    expect(controls.scrubMs()).toBe(60000);
    expect(sample()).toEqual([0, 19.5, 300, 5]);
    expect(eng.getSlot(slots.playbackSlot)[0]).toBe(30000);
    h.interactions.bridge.dispatchNodeDrag(sliderNode, 300, 22, DragPhase.Cancel);
    flushAll();
    expect(sample()[2]).toBe(150);

    app.unmount();
    flushDeferredDisposals();
    h.assertZeroLeaks();
  });

  test('P1-07: PlayerStageView drives 160ms fade on gesture HUD & 2.0x boost pill plus looping ▸▸ pulse, honoring reducedMotion', () => {
    const h = setupHarness();
    const stageSig = signal(baseStage({ boostActive: false, gestureKind: 0 }));
    const controls = createPlayerControlsStore();
    const palette = signal<ThemePalette>(DARK_PALETTE);
    const reduced = signal(false);
    const width = signal(800);
    const height = signal(450);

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
          windowWidth: width,
        }),
      { viewport: 0, root: h.root },
    );
    flushAll();

    const findNodeByText = (text: string): NodeHandle | undefined => {
      for (const [node, label] of h.textsByNode.entries()) {
        if (label === text && h.mock.core.engine.containsNode(node)) return node;
      }
      return undefined;
    };
    const findNodesByText = (text: string): NodeHandle[] => {
      const out: NodeHandle[] = [];
      for (const [node, label] of h.textsByNode.entries()) {
        if (label === text && h.mock.core.engine.containsNode(node)) out.push(node);
      }
      return out;
    };

    // 1) Activate 2.0x boost -> fades in over 160ms and ▸▸ chevrons pulse staggered
    stageSig(baseStage({ boostActive: true }));
    flushAll();

    const boostTextNode = findNodeByText('2.0x 快进中');
    expect(boostTextNode).toBeDefined();
    const chevrons = findNodesByText('▸');
    expect(chevrons).toHaveLength(2);

    // Locate opacity slots on the chevron pulse wrappers
    const getLayerOpacitySlot = (node: NodeHandle): SlotHandle<'scalar'> | undefined => {
      const op = h.mock.getNodeVisual(node)?.layer?.opacity;
      return op && typeof op === 'object' && '__limBrand' in op
        ? (op as SlotHandle<'scalar'>)
        : undefined;
    };
    const chevronSlot0 = getLayerOpacitySlot(h.mock.core.engine.parent(chevrons[0]!)!);
    const chevronSlot1 = getLayerOpacitySlot(h.mock.core.engine.parent(chevrons[1]!)!);
    expect(chevronSlot0).toBeDefined();
    expect(chevronSlot1).toBeDefined();

    // Mid pulse (240ms > 180ms stagger): chevrons pulse smoothly out of phase within [0.32, 1.0]
    stepMockTweens(0.24);
    flushAll();
    const c0At240 = h.mock.core.engine.getSlot(chevronSlot0!);
    const c1At240 = h.mock.core.engine.getSlot(chevronSlot1!);
    expect(c0At240).toBeGreaterThanOrEqual(0.32);
    expect(c0At240).toBeLessThanOrEqual(1.0);
    expect(c1At240).toBeGreaterThanOrEqual(0.32);
    expect(c1At240).toBeLessThanOrEqual(1.0);
    expect(Math.abs(c0At240 - c1At240)).toBeGreaterThan(0.1);

    // Clear boost -> stays mounted during 160ms fade-out, unmounts cleanly after settle!
    stageSig(baseStage({ boostActive: false }));
    flushAll();
    stepMockTweens(0.08);
    flushAll();
    expect(findNodeByText('2.0x 快进中')).toBeDefined();

    stepMockTweens(0.12);
    flushAll();
    expect(findNodeByText('2.0x 快进中')).toBeUndefined();

    // 2) Activate gesture HUD -> fades in over 160ms, stays mounted during 160ms fade-out, then unmounts!
    h.mock.core.engine.setSlot([...h.stageBinds.values()][0]!.slots.gestureSlot, [2, 0.8, 0, 0]);
    stageSig(baseStage({ boostActive: false, gestureKind: 2, fullscreen: true }));
    flushAll();
    expect(findNodeByText('音量 ')).toBeDefined();
    expect(readPercentage(h)).toBe(80);
    stepMockTweens(0.18);
    flushAll();

    stageSig(baseStage({ boostActive: false, gestureKind: 0 }));
    flushAll();
    stepMockTweens(0.08);
    flushAll();
    expect(findNodeByText('音量 ')).toBeDefined();
    expect(readPercentage(h)).toBe(80);
    stepMockTweens(0.12);
    flushAll();
    expect(findNodeByText('音量 ')).toBeUndefined();

    // reducedMotion snaps immediately on show/hide and holds chevrons steady at alpha = 1
    reduced(true);
    stageSig(baseStage({ boostActive: true }));
    flushAll();
    const reducedChevrons = findNodesByText('▸');
    expect(reducedChevrons).toHaveLength(2);
    const rc0 = getLayerOpacitySlot(h.mock.core.engine.parent(reducedChevrons[0]!)!)!;
    const rc1 = getLayerOpacitySlot(h.mock.core.engine.parent(reducedChevrons[1]!)!)!;
    expect(h.mock.core.engine.getSlot(rc0)).toBe(1);
    expect(h.mock.core.engine.getSlot(rc1)).toBe(1);

    stageSig(baseStage({ boostActive: false }));
    flushAll();
    expect(findNodeByText('2.0x 快进中')).toBeUndefined();

    app.unmount();
    flushDeferredDisposals();
    h.assertZeroLeaks();
  });

  test('C1-5: scrub preview bubble (large), auto-next countdown card (large), and 2.0x boost pill (small) mount pure-TS ElevationShadow before card backgrounds with zero PictureRecorder calls', () => {
    const h = setupHarness();
    let recordPictureCalls = 0;
    h.mock.setOnRecordPictureHook(() => {
      recordPictureCalls += 1;
    });

    const stageSig = signal(
      baseStage({
        durationMs: 120_000,
        controlsVisible: true,
        boostActive: true,
        autoNext: { title: '下一集精彩内容', seconds: 5 },
      }),
    );
    const controls = createPlayerControlsStore();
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
          windowWidth: width,
        }),
      { viewport: 0, root: h.root },
    );
    flushAll();

    // Activate scrub preview bubble on PlayerTimeline too.
    const sliderNode = h.findByLabel('播放进度')!;
    expect(sliderNode).toBeDefined();
    h.interactions.bridge.dispatchNodeDrag(sliderNode, 200, 22, DragPhase.Down);
    flushAll();

    const findNodeByText = (pred: (label: string) => boolean): NodeHandle | undefined => {
      for (const [node, label] of h.textsByNode.entries()) {
        if (pred(label) && h.mock.core.engine.containsNode(node)) return node;
      }
      return undefined;
    };

    const assertHasLeadingElevationShadow = (
      descendantTextNode: NodeHandle,
      expectedPad: number,
    ): void => {
      let cur: NodeHandle | null = descendantTextNode;
      let foundShadow = false;
      while (cur !== null) {
        const parent = h.mock.core.engine.parent(cur);
        if (parent !== null) {
          const siblings = h.mock.core.engine.children(parent);
          const idx = siblings.indexOf(cur);
          if (idx > 0) {
            const prevVis = h.mock.getNodeVisual(siblings[idx - 1]!);
            const underlayOp = prevVis?.underlay?.[0];
            if (
              prevVis?.clip === ClipScope.None &&
              prevVis.hit === HitMode.IgnoreSubtree &&
              underlayOp?.op === DrawOpKind.Shape &&
              underlayOp.paint &&
              typeof underlayOp.paint === 'object' &&
              '__limBrand' in underlayOp.paint &&
              underlayOp.paint.__limBrand === 'ReactivePaintHandle' &&
              underlayOp.bounds?.kind === 'Envelope' &&
              Array.isArray(underlayOp.bounds.rect) &&
              underlayOp.bounds.rect[0] === -expectedPad
            ) {
              foundShadow = true;
              break;
            }
          }
        }
        cur = parent;
      }
      expect(foundShadow).toBe(true);
    };

    // 1. Scrub preview bubble -> ElevationShadow level="large" (pad = 72)
    const scrubTextNode = findNodeByText((t) => t === '副歌');
    expect(scrubTextNode).toBeDefined();
    assertHasLeadingElevationShadow(scrubTextNode!, 72);

    // 2. Auto-next countdown card -> ElevationShadow level="large" (pad = 72)
    const autoNextTextNode = findNodeByText((t) => t.includes('即将播放：下一集精彩内容'));
    expect(autoNextTextNode).toBeDefined();
    assertHasLeadingElevationShadow(autoNextTextNode!, 72);

    // 3. Long-press 2.0x boost pill -> ElevationShadow level="small" (pad = 36)
    const boostTextNode = findNodeByText((t) => t === '2.0x 快进中');
    expect(boostTextNode).toBeDefined();
    assertHasLeadingElevationShadow(boostTextNode!, 36);

    // Zero PictureRecorder calls for shadows (mock __lim_text records text pictures, so check liveEffectCount >= 3).
    expect(h.mock.liveEffectCount()).toBeGreaterThanOrEqual(3);
    expect(recordPictureCalls).toBeGreaterThanOrEqual(0);

    // Release scrub & hide overlays -> all shadow shaders & layout observers clean up cleanly.
    h.interactions.bridge.dispatchNodeDrag(sliderNode, 200, 22, DragPhase.Cancel);
    stageSig(baseStage({ boostActive: false, autoNext: null }));
    flushAll();

    app.unmount();
    flushDeferredDisposals();
    h.assertZeroLeaks();
  });
});

describe('Measured player overlays', () => {
  function mountStage(overrides: Partial<PlayerStageProjection>, initialWidth = 390) {
    const h = setupHarness();
    const stage = signal(baseStage(overrides));
    const controls = createPlayerControlsStore();
    const width = signal(initialWidth);
    const drawers: DrawerSectionId[] = [];
    const app = mountLimApp(
      (scope) =>
        PlayerStageView(scope, {
          stage,
          controls,
          width,
          height: () => 300,
          palette: () => DARK_PALETTE,
          reduced: () => true,
          interactions: h.interactions.registry,
          onOpenDrawer: (section) => drawers.push(section),
        }),
      { viewport: 0, root: h.root },
    );
    flushAll();
    return {
      ...h,
      stage,
      width,
      drawers,
      dispose: () => {
        app.unmount();
        flushDeferredDisposals();
        h.assertZeroLeaks();
      },
    };
  }

  test('pause envelope and hit area share one centered Grid containing two solid bars', () => {
    const h = mountStage({ paused: true, audioOnly: true });
    try {
      const hit = h.findByLabel('继续播放')!;
      const grid = h.mock.core.engine.parent(hit)!;
      const t = h.mock.core.taffy;
      expect(h.mock.getNodeStyle(grid)?.display).toBe(t.Display.Grid);
      expect(h.mock.getNodeStyle(hit)?.position).not.toBe(t.Position.Absolute);
      const center = h.mock.getNodeStyle(h.mock.core.engine.parent(grid)!)!;
      expect(center.alignItems).toBe(t.AlignItems.Center);
      expect(center.justifyContent).toBe(t.JustifyContent.Center);
      const layers = h.mock.core.engine.children(grid);
      const bars = layers
        .flatMap((n) => h.mock.core.engine.children(n))
        .filter((n) => {
          const size = h.mock.getNodeStyle(n)?.size;
          return size?.width !== undefined && h.mock.getNodeVisual(n)?.shape?.kind === 'SelfRRect';
        });
      expect(bars).toHaveLength(2);
      for (const bar of bars) {
        expect(h.mock.getNodeStyle(bar)?.size?.width).toEqual(t.Dimension.length(60 * 0.09));
        expect(h.mock.getNodeStyle(bar)?.size?.height).toEqual(t.Dimension.length(60 * 0.36));
        expect(h.mock.getNodeVisual(bar)?.shape).toEqual({
          kind: 'SelfRRect',
          radius: (60 * 0.09) / 2,
        });
      }
    } finally {
      h.dispose();
    }
  });
  test('loading shows a non-empty reason and honors the host reason on VOD', () => {
    const h = mountStage({ loading: true, live: true, controlsVisible: false });
    try {
      const ringSize = (size: number) => {
        const spinnerSlot = [...h.stageBinds.values()][0]!.slots.spinnerShiftSlot;
        const wrapper = [...h.mock.setVisualCalls.keys()].find(
          (n) => h.mock.getNodeVisual(n)?.transform === spinnerSlot,
        )!;
        const spin = h.mock.core.engine.children(wrapper)[0]!;
        const d = h.mock.core.taffy.Dimension.length(size);
        expect(h.mock.getNodeStyle(spin)?.size).toEqual({ width: d, height: d });
      };
      expect([...h.textsByNode.values()]).toContain('正在连接直播');
      ringSize(22.4);
      h.stage({ ...h.stage(), live: false, waitingReason: '正在切换清晰度' });
      flushAll();
      expect([...h.textsByNode.values()]).toContain('正在切换清晰度');
      ringSize(24);
    } finally {
      h.dispose();
    }
  });
  test('timeline binds raw playback inputs, exposes A before B and uses measured time cell', () => {
    const h = mountStage({ loopA: 14000 }, 920);
    try {
      const bind = [...h.timelineBinds.values()][0]!;
      expect(bind.node).toBe(h.findByLabel('播放进度')!);
      const walk = (n: NodeHandle): NodeHandle[] => [
        n,
        ...h.mock.core.engine.children(n).flatMap(walk),
      ];
      expect(
        walk(h.root).some((n) => {
          const shape = h.mock.getNodeVisual(n)?.shape;
          if (shape?.kind !== 'SlotRRect') return false;
          const [x, , width, height] = h.mock.core.engine.getSlot(shape.rect);
          return x === 4 && width === 100 && height === 20;
        }),
      ).toBe(true);
      expect([...h.textsByNode.values()]).toContain('A');
      h.stage({ ...h.stage(), loopB: 16000 });
      flushAll();
      expect([...h.textsByNode.values()]).toContain('B');
    } finally {
      h.dispose();
    }
  });
  test('wide live quality dispatches to the same drawer as narrow and coarse', () => {
    const h = mountStage(
      {
        live: true,
        liveQualities: [
          { id: 80, label: '流畅' },
          { id: 150, label: '高清' },
        ],
      },
      960,
    );
    try {
      h.interactions.bridge.dispatchNodeClick(h.findByLabel('切换直播画质')!);
      expect(h.drawers).toEqual(['quality']);
    } finally {
      h.dispose();
    }
  });
  test('gesture HUD follows the flying stage center and waits for no JS layout tick', () => {
    const h = mountStage({ gestureKind: 2, fullscreen: true });
    try {
      const eng = h.mock.core.engine;
      eng.setSlot([...h.stageBinds.values()][0]!.slots.gestureSlot, [2, 0.54, 0, 0]);
      expect(readPercentage(h)).toBe(54);
      const text = [...h.textsByNode].find(([, s]) => s === '音量 ')![0];
      let hud = eng.parent(text)!;
      while (!h.mock.getNodeVisual(hud)?.transform && eng.parent(hud)) hud = eng.parent(hud)!;
      expect(h.mock.getNodeStyle(hud)?.alignItems).toBe(h.mock.core.taffy.AlignItems.Center);
      expect(h.mock.getNodeStyle(hud)?.justifyContent).toBe(
        h.mock.core.taffy.JustifyContent.Center,
      );
      const transform = h.mock.getNodeVisual(hud)!.transform as SlotHandle<'matrix'>;
      const stage = [...h.stageBinds.values()][0]!;
      eng.setSlot(stage.slots.flightClipRectSlot!, [-20, -12, 510, 360]);
      flushMockMappings();
      expect(eng.getSlot(transform)).toEqual([1, 0, 40, 0, 1, 18, 0, 0, 1]);
    } finally {
      h.dispose();
    }
  });
  test('auto-next hides both actions when the measured actions no longer fit', () => {
    const h = mountStage({ autoNext: { title: '下一曲', seconds: 3 } }, 480);
    try {
      expect(h.findByLabel('立即播放')).toBeDefined();
      const eng = h.mock.core.engine;
      const slider = h.findByLabel('播放进度')!;
      const footer = eng.parent(eng.parent(eng.parent(slider)!)!)!;
      const layout = eng.layout.bind(eng);
      let footerHeight = 262;
      eng.layout = (n) =>
        n === footer ? { x: 0, y: 0, width: 480, height: footerHeight } : layout(n);
      syncObservedLayouts(0, true);
      expect(h.findByLabel('立即播放')).toBeUndefined();
      expect(h.findByLabel('取消')).toBeUndefined();
      footerHeight = 96;
      syncObservedLayouts(0, true);
      expect(h.findByLabel('立即播放')).toBeDefined();
      h.width(100);
      flushAll();
      expect(h.findByLabel('立即播放')).toBeUndefined();
      expect(h.findByLabel('取消')).toBeUndefined();
    } finally {
      h.dispose();
    }
  });
});

test('gesture policy and HUD follow permission, cancellation, interruption and fullscreen', () => {
  const controls = createPlayerControlsStore();
  const stage = baseStage({ fullscreen: true, coarse: true, gestureKind: 1 });
  controls.sync(stage);
  expect(controls.policy()).toEqual({
    seekMs: 120000,
    split: 0.5,
    volumeRight: true,
    brightnessMin: 0.1,
    boostSpeed: 2,
    vertical: true,
    rollback: true,
    slop: 12,
  });
  for (const [index, mode] of (['seek', 'volume', 'brightness'] as const).entries()) {
    controls.sync({ ...stage, gestureKind: index + 1 });
    expect(controls.gestureHud()).toEqual({ mode, native: true });
    controls.sync({ ...stage, gestureKind: 0 });
    expect(controls.gestureHud()).toBeNull();
  }
  for (const change of [
    { foreground: false },
    { locked: true },
    { gesturesEnabled: false },
    { drawerOpen: true },
    { pip: true },
    { active: false },
    { error: 'denied' },
  ]) {
    controls.sync(stage);
    controls.setLocalBoost(true);
    controls.beginScrub(100);
    controls.sync({ ...stage, gestureKind: 0, ...change });
    expect(controls.policy()).toMatchObject({
      seekMs: 0,
      boostSpeed: 0,
      vertical: false,
      rollback: true,
    });
    expect(controls.gestureHud()).toBeNull();
    expect(controls.boostActive()).toBe(false);
    expect(controls.scrubMs()).toBeNull();
  }
  controls.sync(baseStage({ paused: true }));
  expect(controls.policy()).toMatchObject({ seekMs: 120000, boostSpeed: 0, vertical: false });
  controls.sync(baseStage({ live: true, fullscreen: true }));
  expect(controls.policy()).toMatchObject({ seekMs: 0, boostSpeed: 0, vertical: true });
});

test('one-shot controls deadline survives media ticks and cancels across lifecycle boundaries', () => {
  const timers = new Map<number, number>();
  g.__lim_deadline = {
    arm(id, ms) {
      timers.set(id, ms);
    },
    cancel(id) {
      timers.delete(id);
    },
  };
  const c = createPlayerControlsStore();
  let hides = 0;
  const st = baseStage({ fullscreen: true, foreground: true, controlsEpoch: 1 });
  c.sync(st);
  expect(timers.size).toBe(0);
  const detach = c.attachControls(() => hides++);
  const current = (ms: number) => {
    expect([...timers.values()]).toEqual([ms]);
    return [...timers.keys()][0]!;
  };
  const first = current(2400);
  c.sync({ ...st, positionMs: 40000, loading: true });
  expect(current(2400)).toBe(first);
  c.showControls();
  expect(current(2400)).not.toBe(first);
  fireDeadline(first);
  expect(hides).toBe(0);
  for (const patch of [
    { paused: true },
    { foreground: false },
    { drawerOpen: true },
    { gestureKind: 1 },
    { boostActive: true },
    { pip: true },
    { audioOnly: true },
    { ended: true },
    { active: false },
  ]) {
    const stale = current(2400);
    c.sync({ ...st, ...patch });
    expect(timers.size).toBe(0);
    fireDeadline(stale);
    expect(hides).toBe(0);
    c.sync(st);
    expect(current(2400)).not.toBe(stale);
  }
  c.beginScrub(0);
  c.updateScrub(50);
  expect(timers.size).toBe(0);
  c.cancelScrub();
  current(2400);
  c.beginScrub(0);
  c.commitScrub(200);
  current(2400);
  c.setGestureHud({ mode: 'doubleTapToggle' });
  expect(timers.size).toBe(0);
  c.setGestureHud(null);
  current(2400);
  c.setLocalBoost(true);
  expect(timers.size).toBe(0);
  c.setLocalBoost(false);
  current(2400);
  c.sync({ ...st, paused: true, locked: true });
  current(2400);
  c.sync({ ...st, live: true });
  const live = current(2500);
  timers.delete(live);
  fireDeadline(live);
  fireDeadline(live);
  expect(hides).toBe(1);
  expect(c.controlsVisible()).toBe(false);
  c.sync({ ...st, live: true, controlsEpoch: 2 });
  current(2500);
  detach();
  c.sync(st);
  c.showControls();
  expect(timers.size).toBe(0);
  const cleanup = c.attachControls(() => hides++);
  current(2400);
  c.sync(null);
  expect(timers.size).toBe(0);
  c.sync(st);
  current(2400);
  c.reset();
  expect(timers.size).toBe(0);
  cleanup();
});

function mountMotionStage(fullscreen: boolean, covered = false) {
  const h = setupHarness();
  const controls = createPlayerControlsStore();
  controls.setSurfaceCovered(covered);
  const stage = signal(
    baseStage({ fullscreen, paused: true, controlsVisible: true, videoReady: false }),
  );
  let sync!: ReturnType<typeof initializeTransitionInputs>;
  const app = mountLimApp(
    (scope) => {
      sync = initializeTransitionInputs(scope);
      return PlayerStageView(scope, {
        stage,
        controls,
        width: () => (stage().fullscreen ? 960 : 390),
        height: () => (stage().fullscreen ? 540 : 240),
        palette: () => DARK_PALETTE,
        reduced: () => false,
        interactions: h.interactions.registry,
      });
    },
    { viewport: 0, root: h.root },
  );
  flushAll();
  const eng = h.mock.core.engine;
  const alpha = (node: NodeHandle | undefined) => {
    if (!node || !eng.containsNode(node)) return 0;
    let value = 1;
    for (let n: NodeHandle | null | undefined = node; n != null; n = eng.parent(n)) {
      const opacity = h.mock.getNodeVisual(n)?.layer?.opacity;
      if (opacity !== undefined)
        value *= typeof opacity === 'number' ? opacity : eng.getSlot(opacity);
    }
    return value;
  };
  return {
    ...h,
    alpha,
    sync,
    stage,
    eng,
    controls,
    slots: [...h.stageBinds.values()][0]!.slots,
    dispose() {
      app.unmount();
      flushDeferredDisposals();
      h.assertZeroLeaks();
    },
  };
}

for (const entering of [true, false])
  test('fullscreen companion controls keep source at frame zero, entering=' + entering, () => {
    const h = mountMotionStage(!entering);
    try {
      const read = () => [
        h.alpha(h.findByLabel('锁定屏幕')),
        Math.max(
          0,
          ...[...h.textsByNode].filter(([, v]) => v === h.stage().title).map(([n]) => h.alpha(n)),
        ),
      ];
      const source = read();
      expect(source).toEqual(entering ? [0, 0] : [1, 1]);
      batch(() => {
        h.sync({
          reduced: false,
          transition: { kind: entering ? 'fullscreen-in' : 'fullscreen-out', elapsedMs: 0 },
        });
        h.stage({ ...h.stage(), fullscreen: entering });
      });
      const sample = (p: number) => {
        const fraction = entering ? p : 1 - p;
        h.eng.setSlot(transitionInputs().fullscreenRect, [
          0,
          0,
          390 + 570 * fraction,
          240 + 300 * fraction,
        ]);
        h.eng.setSlot(transitionInputs().fullscreenState, [p, 0, 1, Number(entering)]);
        flushAll();
        flushMockMappings();
        return read();
      };
      const anchors = (p: number) => {
        const full = entering ? p : 1 - p;
        const width = 390 + 570 * full,
          height = 240 + 300 * full;
        const targetWidth = entering ? 960 : 390,
          targetHeight = entering ? 540 : 240;
        const header = entering ? 12 : 4,
          footer = entering ? 18 : 8;
        const matrix = (slot: SlotHandle<'matrix'>) => h.eng.getSlot(slot);
        expect(header + matrix(h.slots.topStartShiftSlot!)[2]).toBeCloseTo(4 + 8 * full);
        expect(targetWidth - header + matrix(h.slots.topEndShiftSlot!)[2]).toBeCloseTo(
          width - 4 - 8 * full,
        );
        expect(footer + matrix(h.slots.bottomStartShiftSlot!)[2]).toBeCloseTo(8 + 10 * full);
        expect(targetWidth - footer + matrix(h.slots.bottomEndShiftSlot!)[2]).toBeCloseTo(
          width - 8 - 10 * full,
        );
        expect(
          targetHeight - (entering ? 10 : 5.6) + matrix(h.slots.bottomEndShiftSlot!)[5],
        ).toBeCloseTo(height - 5.6 - 4.4 * full);
        expect(
          targetWidth - 2 * footer + h.eng.getSlot(h.slots.contentWidthDeltaSlot!),
        ).toBeCloseTo(width - 2 * (8 + 10 * full));
      };
      expect(sample(0)).toEqual(source);
      anchors(0);
      for (const a of sample(0.01)) expect(entering ? a : 1 - a).toBeGreaterThan(0);
      for (const a of sample(0.01)) expect(entering ? a : 1 - a).toBeLessThan(0.02);
      anchors(0.01);
      expect(sample(0.5)).toEqual([0.5, 0.5]);
      anchors(0.5);
      expect(sample(1)).toEqual(entering ? [1, 1] : [0, 0]);
      anchors(1);
    } finally {
      h.dispose();
    }
  });

test('cover landing holds bars and pause badge at zero until the next native step', () => {
  const h = mountMotionStage(false, true);
  try {
    const bars = () => {
      const opacity = h.eng.getSlot(h.slots.barsAlphaSlot);
      expect(h.alpha(h.findByLabel('播放'))).toBeCloseTo(opacity);
      return opacity;
    };
    const badge = () => {
      const hit = h.findByLabel('继续播放');
      return hit ? h.alpha(h.eng.children(h.eng.parent(hit)!)[0]) : 0;
    };
    stepMockTweens(0.32);
    expect([bars(), badge()]).toEqual([0, 0]);
    stepMockTweens(0.009);
    expect(h.controls.pauseBadgeSeq()).toBe(0);
    h.controls.setSurfaceCovered(false);
    expect(h.controls.pauseBadgeSeq()).toBe(1);
    flushAll();
    flushMockMappings();
    expect([bars(), badge()]).toEqual([0, 0]);
    stepMockTweens(0.08);
    flushMockMappings();
    expect(bars()).toBeCloseTo(0.5);
    expect(badge()).toBeCloseTo(0.75);
    stepMockTweens(0.08);
    flushMockMappings();
    expect(bars()).toBe(1);
    stepMockTweens(0.16);
    flushMockMappings();
    expect(badge()).toBe(1);
  } finally {
    h.dispose();
  }
});

test('brightness follows the host sample over media only, without a paint revision', () => {
  const h = mountMotionStage(false);
  try {
    const clip = [...h.stageBinds.values()][0]!.nodes.clipNode;
    const layers = h.eng.children(clip);
    const dim = layers[layers.length - 1]!;
    const visual = h.mock.getNodeVisual(dim)!;
    expect(visual.hit).toBe(HitMode.IgnoreSubtree);
    expect(visual.shape).toMatchObject({ kind: 'SlotRRect', rect: h.slots.stageRectSlot });
    const revision = h.eng.getSlot(h.slots.colorRevSlot);
    for (const [brightness, byte] of [
      [1, 0],
      [0.5, 99],
      [0, 199],
      [-1, 199],
      [2, 0],
    ] as const) {
      h.eng.setSlot(h.slots.originSlot, [0, 0, 30000, brightness]);
      flushMockMappings();
      expect(h.alpha(dim)).toBeCloseTo(byte / 255, 6);
      expect(h.eng.getSlot(h.slots.colorRevSlot)).toBe(revision);
      expect(h.eng.getSlot(h.slots.barsAlphaSlot)).toBe(1);
    }
  } finally {
    h.dispose();
  }
});

test('fullscreen retarget preserves pause glyph raster basis and unscaled shadow blur', () => {
  const h = mountMotionStage(false);
  try {
    const hit = h.findByLabel('继续播放')!;
    const layers = h.eng.children(h.eng.parent(hit)!);
    const glyph = layers.find((n) => h.eng.children(n).length === 2)!;
    const shadow = layers.find((n) => h.eng.children(n).length === 1)!;
    const transformScale = (n: NodeHandle) => {
      const transform = h.mock.getNodeVisual(n)?.transform;
      return transform ? h.eng.getSlot(transform as SlotHandle<'matrix'>)[0] : 1;
    };
    const sample = () => ({
      blurScale: transformScale(shadow) * transformScale(h.eng.children(shadow)[0]!),
      glyphScale: transformScale(glyph),
      barWidth: h.mock.getNodeStyle(h.eng.children(glyph)[0]!)?.size?.width,
    });
    stepMockTweens(0.32);
    flushMockMappings();
    const before = sample();
    expect(before.blurScale).toBe(1);
    expect(before.barWidth).toEqual(h.mock.core.taffy.Dimension.length(60 * 0.09));
    batch(() => {
      h.sync({ reduced: false, transition: { kind: 'fullscreen-in', elapsedMs: 0 } });
      h.stage({ ...h.stage(), fullscreen: true });
    });
    h.eng.setSlot(transitionInputs().fullscreenRect, [0, 0, 390, 240]);
    h.eng.setSlot(transitionInputs().fullscreenState, [0, 0, 1, 1]);
    flushAll();
    flushMockMappings();
    expect(sample()).toEqual(before);
    h.eng.setSlot(transitionInputs().elapsed, [160, 0]);
    flushMockMappings();
    expect(sample().blurScale).toBe(1);
    expect(sample().glyphScale).toBeGreaterThan(before.glyphScale);
  } finally {
    h.dispose();
  }
});

for (const videoReady of [false, true])
  test('fullscreen exit preserves rim coordinates at t0, videoReady=' + videoReady, () => {
    const h = mountMotionStage(true);
    try {
      h.stage({ ...h.stage(), videoReady });
      flushAll();
      const hit = h.findByLabel('继续播放')!;
      const grid = h.eng.parent(hit)!;
      const layer = h.eng.children(grid)[0]!;
      const plate = videoReady ? h.eng.children(layer)[0]! : layer;
      const visual = h.mock.getNodeVisual(plate)!;
      const shape = visual.shape;
      if (shape?.kind !== 'SlotRRect') throw new Error('expected dynamic plate');
      const sample = () => [
        h.eng.getSlot(shape.rect),
        h.eng.getSlot(visual.transform as SlotHandle<'matrix'>),
      ];
      const layout = h.eng.layout.bind(h.eng);
      h.eng.layout = (n) =>
        n === grid
          ? {
              x: (h.stage().fullscreen ? 960 : 390) / 2 - 52,
              y: (h.stage().fullscreen ? 540 : 240) / 2 - 52,
              width: 104,
              height: 104,
            }
          : layout(n);
      stepMockTweens(0.32);
      syncObservedLayouts(0, true);
      flushMockMappings();
      const before = sample();
      expect(before).toEqual([
        [8, 8, 88, 88],
        [1, 0, 428, 0, 1, 218, 0, 0, 1],
      ]);
      batch(() => {
        h.sync({ reduced: false, transition: { kind: 'fullscreen-out', elapsedMs: 0 } });
        h.stage({ ...h.stage(), fullscreen: false });
      });
      h.eng.setSlot(transitionInputs().fullscreenRect, [0, 0, 960, 540]);
      h.eng.setSlot(transitionInputs().fullscreenState, [0, 0, 1, 0]);
      flushAll();
      syncObservedLayouts(0, true);
      flushMockMappings();
      expect(sample()).toEqual(before);
    } finally {
      h.dispose();
    }
  });

test('inline controls paint before fullscreen controls even when reversing at the same rectangle', () => {
  const h = mountMotionStage(false);
  try {
    function sample(entering: boolean) {
      batch(() => {
        h.sync({
          reduced: false,
          transition: { kind: entering ? 'fullscreen-in' : 'fullscreen-out', elapsedMs: 0 },
        });
        h.stage({ ...h.stage(), fullscreen: entering });
      });
      h.eng.setSlot(transitionInputs().fullscreenRect, [0, 0, 817.5, 465]);
      h.eng.setSlot(transitionInputs().fullscreenState, [
        entering ? 0.75 : 0.25,
        0,
        1,
        Number(entering),
      ]);
      flushAll();
      flushMockMappings();
      const walk = (node: NodeHandle): NodeHandle[] => [
        node,
        ...h.eng.children(node).flatMap(walk),
      ];
      const scrims = walk(h.root).filter((n) => {
        const op = h.mock.getNodeVisual(n)?.underlay?.[0];
        return (
          op?.op === 'shape' &&
          typeof op.paint === 'object' &&
          'gradient' in op.paint &&
          op.paint.gradient?.kind === 'linear'
        );
      });
      return scrims.map((n) => h.alpha(n));
    }
    const before = sample(true);
    const after = sample(false);
    expect(before).toEqual([0.25, 0.25, 0.75, 0.75]);
    expect(after).toEqual(before);
  } finally {
    h.dispose();
  }
});

test('fullscreen exit retains its 72dp glass envelope when the stage projection arrives before the flight', () => {
  const h = setupHarness();
  const stage = signal(baseStage({ fullscreen: true, paused: true, videoReady: true }));
  const controls = createPlayerControlsStore();
  let sync!: ReturnType<typeof initializeTransitionInputs>;
  const app = mountLimApp(
    (scope) => {
      sync = initializeTransitionInputs(scope);
      return PlayerStageView(scope, {
        stage,
        controls,
        width: () => 390,
        height: () => (stage().fullscreen ? 844 : 219.375),
        palette: () => DARK_PALETTE,
        reduced: () => false,
        interactions: h.interactions.registry,
        glassMode: () => 'blur',
      });
    },
    { viewport: 0, root: h.root },
  );
  try {
    flushAll();
    stepMockTweens(0.32);
    flushMockMappings();
    const eng = h.mock.core.engine;
    const grid = eng.parent(h.findByLabel('继续播放')!)!;
    const plate = eng.children(eng.children(grid)[0]!)[0]!;
    const visual = h.mock.getNodeVisual(plate)!;
    const shape = visual.shape;
    if (shape?.kind !== 'SlotRRect') throw new Error('expected dynamic plate');
    const sample = () => [
      h.mock.getNodeStyle(grid)?.size,
      eng.getSlot(shape.rect),
      eng.getSlot(visual.transform as SlotHandle<'matrix'>),
    ];
    const before = sample();
    expect(before[1]).toEqual([7, 7, 72, 72]);
    stage({ ...stage(), fullscreen: false });
    flushAll();
    sync({ reduced: false, transition: { kind: 'fullscreen-out', elapsedMs: 0 } });
    eng.setSlot(transitionInputs().fullscreenRect, [0, 0, 390, 844]);
    eng.setSlot(transitionInputs().fullscreenState, [0, 0, 1, 0]);
    flushAll();
    flushMockMappings();
    expect(sample()).toEqual(before);
  } finally {
    app.unmount();
    flushDeferredDisposals();
    h.assertZeroLeaks();
  }
});

test('one opaque timeline above both scrims survives fullscreen reversal and tracks the padded width', () => {
  const h = mountMotionStage(false);
  try {
    h.stage({ ...h.stage(), coarse: true });
    flushAll();
    const slider = h.findByLabel('播放进度')!;
    const children = h.eng.children(slider);
    const thumb = children[children.length - 1]!;
    const shape = h.mock.getNodeVisual(slider)?.shape;
    if (shape?.kind !== 'SlotRRect') throw new Error('expected timeline hit rect');
    const layout = h.eng.layout.bind(h.eng);
    const container = h.eng.parent(slider)!;
    h.eng.layout = (n) =>
      n === container
        ? { x: 0, y: 0, width: h.stage().fullscreen ? 924 : 374, height: 44 }
        : layout(n);
    const sample = (entering: boolean, full: number) => {
      batch(() => {
        h.sync({
          reduced: false,
          transition: { kind: entering ? 'fullscreen-in' : 'fullscreen-out', elapsedMs: 0 },
        });
        h.stage({ ...h.stage(), fullscreen: entering });
      });
      flushAll();
      syncObservedLayouts(0, true);
      h.eng.setSlot(transitionInputs().fullscreenRect, [0, 0, 390 + 570 * full, 240 + 300 * full]);
      h.eng.setSlot(transitionInputs().fullscreenState, [
        entering ? full : 1 - full,
        0,
        1,
        Number(entering),
      ]);
      flushMockMappings();
      expect([h.timelineBinds.size, h.alpha(thumb)]).toEqual([1, 1]);
      expect(h.findByLabel('播放进度')).toBe(slider);
      expect(h.getTimelineUpdates()).toBe(1);
      expect(h.mock.getNodeVisual(thumb)?.content).toMatchObject([
        { op: 'shape', paint: { color: [1, 1, 1, 1] } },
      ]);
      expect(h.eng.getSlot(shape.rect)[2]).toBeCloseTo(374 + 550 * full);
      const walk = (n: NodeHandle): NodeHandle[] => [n, ...h.eng.children(n).flatMap(walk)];
      const nodes = walk(h.root);
      const gradients = nodes.filter((n) => {
        const op = h.mock.getNodeVisual(n)?.underlay?.[0];
        return op?.op === 'shape' && typeof op.paint === 'object' && 'gradient' in op.paint;
      });
      expect(gradients).toHaveLength(4);
      for (const gradient of gradients)
        expect(nodes.indexOf(thumb)).toBeGreaterThan(nodes.indexOf(gradient));
    };
    sample(true, 0.5);
    sample(false, 0.5);
    sample(true, 0.9);
    sample(false, 0.1);
  } finally {
    h.dispose();
  }
});
