import { afterEach, describe, expect, test } from 'bun:test';
import {
  HitMode,
  NodeShapeKind,
  SlotKind,
  type LimCoreGlobal,
  type Matrix3,
  type SlotHandle,
  type TaffyStyleFull,
} from '@lim/ui-core';
import {
  createScope,
  createSlot,
  fixed,
  flushAll,
  flushDeferredDisposals,
  mountLimApp,
  signal,
} from '@lim/signals-runtime';
import type { StandardInteractionBridge } from '@lim/signals-widgets';
import { createStrictMockLimCore } from '../../lim/bindings/js/signals-runtime/tests/mockLimCore';
import { createDisclosureMotion } from '../components/Disclosure';
import { ModalSheet, type ModalSheetHandle } from '../components/ModalSheet';
import { Popover, type PopoverHandle } from '../components/Popover';
import { Switch } from '../components/Switch';
import { Text } from '../components/Text';
import type { PlayerDrawerProjection } from '../contracts/drawer';
import { bindGallerySurface } from '../features/community/ImageViewerPanel';
import { PlayerDrawerHost } from '../features/drawer/PlayerDrawerHost';
import type {
  GallerySurfaceBindSpec,
  GallerySurfaceSlots,
  LimGallerySurfaceGlobal,
} from '../native/gallerySurface';
import { createAppInteractions } from '../native/interactions';
import {
  clearMotionSettledListeners,
  resetMockTweens,
  stepMockTweens,
  type LimMotionGlobal,
} from '../native/motion';
import { setTestUiIntentSink } from '../native/uiIntents';
import {
  createChromeStore,
  type ChromeSyncInput,
  type MiniPlayerProjection,
} from '../stores/chrome';
import { createDownloadsPageStore } from '../stores/downloads';
import { createDrawerStore } from '../stores/drawer';
import { createTsOverlayStore } from '../stores/overlay';
import { easeCurve } from '../theme/motion';
import { DARK_PALETTE, LIGHT_PALETTE, color4f } from '../theme/tokens';
import { MiniPlayer } from './MiniPlayer';
import { createShell, type ShellState } from './Shell';

interface TestGlobals {
  __lim_core?: LimCoreGlobal | undefined;
  __lim_motion?: LimMotionGlobal | undefined;
  __lim_interactions?: StandardInteractionBridge | undefined;
  __lim_gallery_surface?: LimGallerySurfaceGlobal | undefined;
}

const g = globalThis as unknown as TestGlobals;

function setupMockCore(width = 1280, height = 800, dpr = 2) {
  const mock = createStrictMockLimCore();
  g.__lim_core = mock.core;
  const root = mock.core.engine.createViewport(0, { width, height }, dpr);
  const interactions = createAppInteractions();
  const uninstallInteractions = interactions.installGlobal();
  return { mock, root, interactions, uninstallInteractions };
}

function assertZeroLeaks(mock: ReturnType<typeof createStrictMockLimCore>) {
  expect(mock.core.engine.slotCount()).toBe(0);
  expect(mock.liveEffectCount()).toBe(0);
  expect(mock.liveReactiveCount()).toBe(0);
  expect(mock.livePictureCount()).toBe(0);
}

function readDimLength(dim: unknown): number | undefined {
  if (typeof dim !== 'object' || dim === null) return undefined;
  const rec = dim as { tag?: unknown; value?: unknown };
  return rec.tag === 'length' && typeof rec.value === 'number' ? rec.value : undefined;
}

function baseChromeSync(overrides: Partial<ChromeSyncInput> = {}): ChromeSyncInput {
  return {
    width: 390,
    height: 844,
    dpr: 2,
    safeTop: 44,
    safeRight: 0,
    safeBottom: 16,
    safeLeft: 0,
    dark: false,
    reduced: false,
    gpu: true,
    glassMode: null,
    route: 'home',
    fromRoute: null,
    fullscreen: false,
    unread: 0,
    pageScrollable: true,
    mini: null,
    nowMs: 0,
    ...overrides,
  };
}

function baseMini(overrides: Partial<MiniPlayerProjection> = {}): MiniPlayerProjection {
  return {
    visible: true,
    dormant: false,
    title: '海阔天空',
    author: 'Beyond',
    coverAsset: '',
    paused: false,
    ended: false,
    loading: false,
    error: false,
    canNext: true,
    canPrev: true,
    queue: true,
    coarse: true,
    sleepMode: false,
    sleepFading: false,
    sleepLabel: undefined,
    sleepRemainingMinutes: null,
    positionMs: 10_000,
    durationMs: 240_000,
    ...overrides,
  };
}

function baseShellState(overrides: Partial<ShellState> = {}): ShellState {
  return {
    w: 1280,
    h: 800,
    dpr: 2,
    top: 44,
    bottom: 0,
    mini: 0,
    route: 'home',
    params: null,
    settings: {},
    systemDark: false,
    fullscreen: false,
    reduced: false,
    loading: false,
    ...overrides,
  };
}

function baseDockedDrawerProjection(
  overrides: Partial<PlayerDrawerProjection> = {},
): PlayerDrawerProjection {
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
    videoQualities: [{ id: 80, label: '1080P' }],
    audioQuality: 30280,
    audioQualities: [{ id: 30280, label: '192K' }],
    liveLineIndex: 0,
    liveLines: [],
    speed: 1,
    volume: 1,
    muted: false,
    aspectRatio: 'fit',
    mirrorHorizontal: false,
    audioOnly: false,
    audioFocus: false,
    showDanmaku: true,
    showSubtitles: false,
    sleepLabel: '关闭',
    sleepMode: 'off',
    sleepFading: false,
    loopA: null,
    loopB: null,
    loopCount: 0,
    bookmarks: [],
    bookmarksLoading: false,
    bookmarksSaving: false,
    bookmarkError: '',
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
      lyricsStatus: 'ready',
      lyricsError: '',
      primaryCueStatus: 'ready',
      primaryCueError: '',
      secondaryCueStatus: 'ready',
      secondaryCueError: '',
      needLoginForSubtitles: false,
      danmakuEnabled: true,
      subtitlesEnabled: false,
      chaptersEnabled: false,
      danmakuCount: 0,
      danmakuStyle: {
        opacity: 0.85,
        area: 0.5,
        fontSize: 20,
        speed: 1,
        top: true,
        bottom: true,
        scroll: true,
        preventOverlap: false,
      },
      primaryChoice: 'off',
      secondaryChoice: 'off',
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
      activeChainNames: [],
    },
    queue: {
      enabled: false,
      ready: true,
      updating: false,
      resolving: false,
      error: '',
      playMode: 'order',
      autoNext: false,
      activeTab: 'queue',
      availableTabs: ['queue'],
      currentIndex: 0,
      items: [],
      parts: [],
      episodes: [],
      seasons: [],
      sections: [],
      selectedSectionIndex: 0,
      chapters: [],
    },
    download: {
      loading: false,
      pending: false,
      error: '',
      qualities: [80],
      defaultQuality: 80,
      candidates: [],
    },
    plugins: {
      loaded: true,
      capacity: 12,
      bypassed: false,
      externalEffect: false,
      activeCount: 0,
      activeNodes: [],
      scenes: [],
      catalog: {
        mbx: false,
        busy: false,
        scanning: false,
        error: '',
        attached: false,
        preview: null,
        items: [],
      },
      selectedExtensionId: '',
      extensionDetail: null,
    },
    ...overrides,
  };
}

afterEach(() => {
  resetMockTweens();
  clearMotionSettledListeners();
  setTestUiIntentSink(null);
  g.__lim_gallery_surface = undefined;
  g.__lim_motion = undefined;
  g.__lim_interactions = undefined;
  g.__lim_core = undefined;
});

describe('P1-04 Gallery upgrade fade binding (underlaySlots, zero PictureRecorder)', () => {
  test('bindGallerySurface allocates 3 Scope-owned underlaySlots and disposes unbind -> destroySlot with zero leaks', () => {
    const { mock, root, uninstallInteractions } = setupMockCore(1024, 768);
    const events: string[] = [];
    let boundSlots: GallerySurfaceSlots | null = null;
    let boundId = 0;

    const origDestroySlot = mock.core.engine.destroySlot.bind(mock.core.engine);
    mock.core.engine.destroySlot = (slot) => {
      events.push(`destroySlot:${slot.kind}`);
      origDestroySlot(slot);
    };

    g.__lim_gallery_surface = {
      bind(_node, _slideNodes, _clipNode, slots) {
        boundSlots = slots;
        boundId = 1;
        events.push('bind');
        return { id: boundId };
      },
      update() {
        events.push('update');
      },
      unbind(id) {
        events.push(`unbind:${id}`);
        return id === boundId;
      },
    };

    const specSig = signal<GallerySurfaceBindSpec>({
      slides: [{ assetKey: 'img:0', width: 1200, height: 800 }],
      index: 0,
      stageRect: [0, 64, 1024, 680],
      reduced: false,
    });

    const scope = createScope();
    const surface = bindGallerySurface(scope, specSig);
    const canvas = mock.core.engine.createNode(0, mock.core.taffy.Style.default());
    const clip = mock.core.engine.createNode(0, mock.core.taffy.Style.default());
    const s0 = mock.core.engine.createNode(0, mock.core.taffy.Style.default());
    const s1 = mock.core.engine.createNode(0, mock.core.taffy.Style.default());
    const s2 = mock.core.engine.createNode(0, mock.core.taffy.Style.default());

    const detachCanvas = surface.attachCanvas(canvas);
    const detachClip = surface.attachClip(clip);
    const detach0 = surface.attachSlide(0)(s0);
    const detach1 = surface.attachSlide(1)(s1);
    const detach2 = surface.attachSlide(2)(s2);

    expect(boundSlots).not.toBeNull();
    expect(boundSlots!.imageSlots).toHaveLength(3);
    expect(boundSlots!.underlaySlots).toHaveLength(3);
    expect(boundSlots!.fadeSlots).toHaveLength(3);
    expect(boundSlots!.underlayFadeSlots).toHaveLength(3);
    expect(boundSlots!.transformSlots).toHaveLength(3);
    // All 3 underlaySlots start as null (no preview retained before upgrade) and are distinct from imageSlots.
    // All 3 underlayFadeSlots start at 1.0 and are distinct from fadeSlots (C2-16).
    for (let i = 0; i < 3; i++) {
      expect(boundSlots!.underlaySlots[i]).not.toBe(boundSlots!.imageSlots[i]);
      expect(mock.core.engine.getSlot(boundSlots!.underlaySlots[i]!)).toBeNull();
      expect(boundSlots!.underlayFadeSlots[i]).not.toBe(boundSlots!.fadeSlots[i]);
      expect(mock.core.engine.getSlot(boundSlots!.underlayFadeSlots[i]!)).toBe(1);
    }
    expect(mock.livePictureCount()).toBe(0);

    scope.dispose();
    detach2?.();
    detach1?.();
    detach0?.();
    detachClip?.();
    detachCanvas?.();
    mock.core.engine.removeNode(s2);
    mock.core.engine.removeNode(s1);
    mock.core.engine.removeNode(s0);
    mock.core.engine.removeNode(clip);
    mock.core.engine.removeNode(canvas);
    flushDeferredDisposals();

    const unbindIdx = events.indexOf('unbind:1');
    const firstDestroyIdx = events.findIndex((e) => e.startsWith('destroySlot:'));
    expect(unbindIdx).toBeGreaterThan(0);
    expect(firstDestroyIdx).toBeGreaterThan(unbindIdx);
    uninstallInteractions();
    assertZeroLeaks(mock);
    expect(root).toBeDefined();
  });
});

describe('P1-07 Switch 0.4.0 parity (16dp thumb, 3dp padding, 120ms ease) & MiniPlayer ElevationShadow', () => {
  test('Switch restores 16dp circular thumb with 3dp padding and animates 18dp travel over 120ms ease curve', () => {
    const { mock, root, interactions, uninstallInteractions } = setupMockCore(400, 200);
    const checked = signal(false);
    const reduced = signal(false);
    const palette = signal(LIGHT_PALETTE);

    const app = mountLimApp(
      (s) =>
        Switch(s, {
          checked,
          palette,
          interactions: interactions.registry,
          reduced,
          onChange: (next) => checked(next),
        }),
      { viewport: 0, root },
    );
    flushAll();

    const outer = mock.core.engine.children(root)[0]!;
    const track = mock.core.engine.children(outer)[0]!;
    const [activeTrack, thumb] = mock.core.engine.children(track);
    const trackStyle = mock.getNodeStyle(track) as TaffyStyleFull;
    const thumbStyle = mock.getNodeStyle(thumb!) as TaffyStyleFull;

    // Track 40x22 dp, thumb 16x16 dp with 3 dp padding (0.4.0 parity).
    expect(readDimLength(trackStyle.size.width)).toBe(40);
    expect(readDimLength(trackStyle.size.height)).toBe(22);
    expect(readDimLength(thumbStyle.size.width)).toBe(16);
    expect(readDimLength(thumbStyle.size.height)).toBe(16);
    expect(readDimLength(thumbStyle.inset.left)).toBe(3);
    expect(readDimLength(thumbStyle.inset.top)).toBe(3);

    const thumbVis = mock.getNodeVisual(thumb!);
    expect(thumbVis?.shape).toEqual({
      kind: NodeShapeKind.RRect,
      rect: { x: 0, y: 0, width: 16, height: 16 },
      radius: 8,
    });

    const progressSlot = mock.getNodeVisual(activeTrack!)?.layer?.opacity as SlotHandle<'scalar'>;
    const thumbMatrixSlot = thumbVis?.transform as SlotHandle<'matrix'>;
    expect(mock.core.engine.getSlot(progressSlot)).toBe(0);
    expect((mock.core.engine.getSlot(thumbMatrixSlot) as Matrix3)[2]).toBe(0);

    // Toggle on: animates via 120ms ease curve with zero Taffy reflow.
    mock.setStyleCalls.clear();
    interactions.bridge.dispatchNodeClick(outer);
    flushAll();
    expect(checked()).toBe(true);
    expect(mock.setStyleCalls.size).toBe(0);

    // At 60ms (50% of 120ms): progress = easeCurve(0.5), tx = 18 * easeCurve(0.5).
    expect(stepMockTweens(0.06)).toBe(true);
    const mid = easeCurve(0.5);
    expect(mock.core.engine.getSlot(progressSlot) as number).toBeCloseTo(mid, 5);
    expect((mock.core.engine.getSlot(thumbMatrixSlot) as Matrix3)[2]).toBeCloseTo(18 * mid, 4);

    // At 120ms: settled at 1.0 and tx = 18dp.
    expect(stepMockTweens(0.06)).toBe(false);
    expect(mock.core.engine.getSlot(progressSlot)).toBe(1);
    expect((mock.core.engine.getSlot(thumbMatrixSlot) as Matrix3)[2]).toBeCloseTo(18, 4);

    // Reduced motion snaps immediately on toggle.
    reduced(true);
    flushAll();
    interactions.bridge.dispatchNodeClick(outer);
    flushAll();
    expect(checked()).toBe(false);
    expect(mock.core.engine.getSlot(progressSlot)).toBe(0);
    expect((mock.core.engine.getSlot(thumbMatrixSlot) as Matrix3)[2]).toBe(0);

    // Dark theme switch updates thumb base color cleanly.
    palette(DARK_PALETTE);
    flushAll();
    const darkThumbFill = mock.getNodeVisual(thumb!)?.underlay?.[0];
    expect(darkThumbFill?.op).toBe('shape');

    app.unmount();
    flushDeferredDisposals();
    uninstallInteractions();
    assertZeroLeaks(mock);
  });

  test('MiniPlayer mounts ElevationShadow level=small synced with miniMatrix & navMiniShiftSlot and disposes cleanly', () => {
    const { mock, root, interactions, uninstallInteractions } = setupMockCore(390, 844, 2);
    const store = createChromeStore(baseChromeSync({ mini: baseMini() }));
    let miniHandle!: ReturnType<typeof MiniPlayer>;

    const app = mountLimApp(
      (s) => {
        const navShift = createSlot(s, SlotKind.Matrix, mock.core.skia.Matrix.identity());
        miniHandle = MiniPlayer(s, {
          store,
          interactions: interactions.registry,
          navMiniShiftSlot: navShift.handle,
        });
        return miniHandle.node;
      },
      { viewport: 0, root },
    );
    flushAll();

    const outer = mock.core.engine.children(root)[0]!;
    const inner = mock.core.engine.children(outer)[0]!;
    const innerChildren = mock.core.engine.children(inner);
    expect(innerChildren).toHaveLength(2);

    const [shadowNode, cardNode] = innerChildren;
    const shadowStyle = mock.getNodeStyle(shadowNode!) as TaffyStyleFull;
    const cardStyle = mock.getNodeStyle(cardNode!) as TaffyStyleFull;
    expect(readDimLength(shadowStyle.size.width)).toBe(readDimLength(cardStyle.size.width));
    expect(readDimLength(shadowStyle.size.height)).toBe(readDimLength(cardStyle.size.height));
    expect(readDimLength(shadowStyle.inset.left)).toBe(readDimLength(cardStyle.inset.left));
    expect(readDimLength(shadowStyle.inset.top)).toBe(readDimLength(cardStyle.inset.top));
    expect(mock.getNodeVisual(shadowNode!)?.hit).toBe(HitMode.IgnoreSubtree);
    expect(mock.getNodeVisual(shadowNode!)?.underlay).toHaveLength(1);
    expect(mock.getNodeVisual(shadowNode!)?.underlay?.[0]?.op).toBe('shape');
    expect(mock.liveEffectCount()).toBe(1);

    // Desktop resize updates shadow dimensions in lockstep with MiniPlayer card.
    store.sync(baseChromeSync({ width: 1280, height: 800, mini: baseMini({ coarse: false }) }));
    flushAll();
    const wideShadowStyle = mock.getNodeStyle(shadowNode!) as TaffyStyleFull;
    expect(readDimLength(wideShadowStyle.size.width)).toBe(688);
    expect(readDimLength(wideShadowStyle.size.height)).toBe(64);

    // Hiding MiniPlayer settles exit and disposes ElevationShadow shader + slots.
    store.sync(baseChromeSync({ width: 1280, height: 800, mini: null }));
    flushAll();
    expect(miniHandle.active()).toBe(true);
    expect(stepMockTweens(0.16)).toBe(false);
    flushAll();
    expect(mock.core.engine.children(inner)).toHaveLength(0);
    expect(mock.liveEffectCount()).toBe(0);

    app.unmount();
    flushDeferredDisposals();
    uninstallInteractions();
    assertZeroLeaks(mock);
  });
});

describe('P1-08 Zero 0.01 alpha jump across all 7 overlays on t=0 immediate close', () => {
  test('Disclosure, ToastLayer, SessionBanner, MiniPlayer, PlayerDrawerHost, Popover, ModalSheet snap directly to 0 at t=0 and fade smoothly when interrupted mid-flight', async () => {
    const { mock, root, interactions, uninstallInteractions } = setupMockCore(1280, 800);
    const { ToastLayer } = await import('./ToastLayer');
    const { SessionBanner } = await import('./SessionBanner');

    // 1. Disclosure
    const discScope = createScope();
    const discOpen = signal(false);
    const disc = createDisclosureMotion(discScope, { open: discOpen, reduced: () => false });
    discOpen(true);
    expect(mock.core.engine.getSlot(disc.opacitySlot)).toBe(0);
    discOpen(false);
    expect(mock.core.engine.getSlot(disc.opacitySlot)).toBe(0);
    expect(disc.mounted()).toBe(false);
    expect(disc.isActive()).toBe(false);
    // Mid-flight cancel smoothly exits from live alpha.
    discOpen(true);
    stepMockTweens(0.04);
    const discMid = mock.core.engine.getSlot(disc.opacitySlot) as number;
    expect(discMid).toBeGreaterThan(0);
    discOpen(false);
    expect(disc.mounted()).toBe(true);
    expect(disc.isActive()).toBe(true);
    expect(mock.core.engine.getSlot(disc.opacitySlot) as number).toBeCloseTo(discMid, 5);
    stepMockTweens(0.16);
    expect(disc.mounted()).toBe(false);
    discScope.dispose();

    // 2. ToastLayer
    const toastText = signal<string | false>(false);
    let toastHandle!: ReturnType<typeof ToastLayer>;
    const toastApp = mountLimApp(
      (s) => {
        toastHandle = ToastLayer(s, {
          text: toastText,
          width: () => 400,
          bottom: () => 16,
          dark: () => false,
          reduced: () => false,
        });
        return toastHandle.node;
      },
      { viewport: 0, root },
    );
    toastText('已复制');
    flushAll();
    const toastWrap = mock.core.engine.children(root)[0]!;
    const toastCard = mock.core.engine.children(toastWrap)[0]!;
    const toastAlphaSlot = mock.getNodeVisual(toastCard)?.layer?.opacity as SlotHandle<'scalar'>;
    expect(mock.core.engine.getSlot(toastAlphaSlot)).toBe(0);
    toastText(false);
    flushAll();
    expect(mock.core.engine.getSlot(toastAlphaSlot)).toBe(0);
    expect(toastHandle.isClosing()).toBe(false);
    expect(toastHandle.active()).toBe(false);
    expect(mock.core.engine.children(root)).toHaveLength(0);
    // Mid-flight close fades smoothly without jumping alpha while reporting isClosing() === true until settled.
    toastText('已复制');
    flushAll();
    stepMockTweens(0.04);
    const toastMidAlpha = mock.core.engine.getSlot(toastAlphaSlot) as number;
    expect(toastMidAlpha).toBeGreaterThan(0);
    toastText(false);
    flushAll();
    expect(toastHandle.isClosing()).toBe(true);
    expect(toastHandle.active()).toBe(true);
    expect(mock.core.engine.getSlot(toastAlphaSlot) as number).toBeCloseTo(toastMidAlpha, 5);
    stepMockTweens(0.06);
    expect(toastHandle.isClosing()).toBe(true);
    stepMockTweens(0.06);
    flushAll();
    expect(toastHandle.isClosing()).toBe(false);
    expect(toastHandle.active()).toBe(false);
    expect(mock.core.engine.children(root)).toHaveLength(0);
    toastApp.unmount();

    // 3. SessionBanner
    const ui = createShell(baseShellState(), false);
    let bannerHandle!: ReturnType<typeof SessionBanner>;
    const bannerApp = mountLimApp(
      (s) => {
        bannerHandle = SessionBanner(s, ui, interactions.registry);
        return bannerHandle.node;
      },
      { viewport: 0, root },
    );
    bannerHandle.present(baseShellState(), { epoch: 1, revision: 1, expired: true });
    flushAll();
    bannerHandle.present(baseShellState(), { epoch: 1, revision: 1, expired: false });
    flushAll();
    expect(bannerHandle.active()).toBe(false);
    expect(mock.core.engine.children(root)).toHaveLength(0);
    // Mid-flight close fades smoothly.
    bannerHandle.present(baseShellState(), { epoch: 1, revision: 2, expired: true });
    flushAll();
    stepMockTweens(0.04);
    bannerHandle.present(baseShellState(), { epoch: 1, revision: 2, expired: false });
    flushAll();
    expect(bannerHandle.active()).toBe(true);
    expect(mock.core.engine.children(root)).toHaveLength(1);
    stepMockTweens(0.12);
    flushAll();
    expect(bannerHandle.active()).toBe(false);
    expect(mock.core.engine.children(root)).toHaveLength(0);
    bannerApp.unmount();

    // 4. MiniPlayer
    const chromeStore = createChromeStore(baseChromeSync({ mini: null }));
    let miniHandle!: ReturnType<typeof MiniPlayer>;
    const miniApp = mountLimApp(
      (s) => {
        const navShift = createSlot(s, SlotKind.Matrix, mock.core.skia.Matrix.identity());
        miniHandle = MiniPlayer(s, {
          store: chromeStore,
          interactions: interactions.registry,
          navMiniShiftSlot: navShift.handle,
        });
        return miniHandle.node;
      },
      { viewport: 0, root },
    );
    flushAll();
    chromeStore.sync(baseChromeSync({ mini: baseMini() }));
    flushAll();
    chromeStore.sync(baseChromeSync({ mini: null }));
    flushAll();
    expect(miniHandle.active()).toBe(false);
    expect(miniHandle.visible()).toBe(false);
    // Mid-flight close fades smoothly.
    chromeStore.sync(baseChromeSync({ mini: baseMini() }));
    flushAll();
    stepMockTweens(0.04);
    chromeStore.sync(baseChromeSync({ mini: null }));
    flushAll();
    expect(miniHandle.active()).toBe(true);
    expect(miniHandle.visible()).toBe(true);
    stepMockTweens(0.16);
    flushAll();
    expect(miniHandle.active()).toBe(false);
    expect(miniHandle.visible()).toBe(false);
    miniApp.unmount();

    // 5. PlayerDrawerHost (docked split drawer)
    const drawer = createDrawerStore({ emitIntent: () => ({ ok: true }) });
    const downloads = createDownloadsPageStore(() => ({ ok: true }));
    const overlay = createTsOverlayStore(() => ({ ok: true }));
    const drawerApp = mountLimApp(
      (s) =>
        PlayerDrawerHost(s, {
          drawer,
          downloads,
          overlay,
          viewportWidth: () => 1280,
          viewportHeight: () => 800,
          dark: () => true,
          reduced: () => false,
          interactions: interactions.registry,
        }),
      { viewport: 0, root },
    );
    drawer.sync(baseDockedDrawerProjection({ open: true }));
    flushAll();
    const drawerRoot = mock.core.engine.children(root)[0]!;
    expect(mock.core.engine.children(drawerRoot)).toHaveLength(1);
    drawer.sync(baseDockedDrawerProjection({ open: false }));
    flushAll();
    // Immediate t=0 close unmounts docked drawer directly with zero 0.01 flash.
    expect(mock.core.engine.children(drawerRoot)).toHaveLength(0);
    // Non-zero frame close freezes and exits over 160ms.
    drawer.sync(baseDockedDrawerProjection({ open: true }));
    flushAll();
    stepMockTweens(0.04);
    drawer.sync(baseDockedDrawerProjection({ open: false }));
    flushAll();
    expect(mock.core.engine.children(drawerRoot)).toHaveLength(1);
    stepMockTweens(0.16);
    flushAll();
    expect(mock.core.engine.children(drawerRoot)).toHaveLength(0);
    drawerApp.unmount();

    // 6. Popover & 7. ModalSheet quick t=0 sanity check
    const popOpen = signal(false);
    let popHandle!: PopoverHandle;
    const popApp = mountLimApp(
      (s) => {
        popHandle = Popover(s, {
          open: popOpen,
          presentationKey: () => 1,
          placement: () => ({
            panel: { x: 20, y: 20, width: 160, height: 100 },
            pivotX: 20,
            pivotY: 20,
            flippedUp: false,
          }),
          palette: () => LIGHT_PALETTE,
          reduced: () => false,
          interactions: interactions.registry,
          viewportWidth: () => 1280,
          viewportHeight: () => 800,
          children: (cs) =>
            Text(cs, { text: fixed('P'), color: fixed(color4f(LIGHT_PALETTE.ink)) }),
        });
        return popHandle.node;
      },
      { viewport: 0, root },
    );
    popOpen(true);
    flushAll();
    popOpen(false);
    flushAll();
    expect(popHandle.active()).toBe(false);
    expect(popHandle.isClosing()).toBe(false);
    popApp.unmount();

    const modalOpen = signal(false);
    let modalHandle!: ModalSheetHandle;
    const modalApp = mountLimApp(
      (s) => {
        modalHandle = ModalSheet(s, {
          open: modalOpen,
          variant: () => 'dialog',
          viewportWidth: () => 1280,
          viewportHeight: () => 800,
          palette: () => LIGHT_PALETTE,
          reduced: () => false,
          interactions: interactions.registry,
          children: (cs) =>
            Text(cs, { text: fixed('M'), color: fixed(color4f(LIGHT_PALETTE.ink)) }),
        });
        return modalHandle.node;
      },
      { viewport: 0, root },
    );
    modalOpen(true);
    flushAll();
    modalOpen(false);
    flushAll();
    expect(modalHandle.active()).toBe(false);
    expect(modalHandle.isClosing()).toBe(false);
    expect(mock.core.engine.getSlot(modalHandle.opacitySlot)).toBe(0);
    modalApp.unmount();

    flushDeferredDisposals();
    uninstallInteractions();
    assertZeroLeaks(mock);
  });
});
