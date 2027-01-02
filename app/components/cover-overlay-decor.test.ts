import { afterEach, describe, expect, test } from 'bun:test';
import {
  ClipScope,
  HitMode,
  SlotKind,
  type LimCoreGlobal,
  type NodeHandle,
  type ReactivePictureHandle,
  type SlotHandle,
  type TaffyStyleFull,
} from '@lim/ui-core';
import {
  batch,
  createSlot,
  flushAll,
  flushDeferredDisposals,
  mountLimApp,
  signal,
} from '@lim/signals-runtime';
import {
  resetA11yRegistry,
  type LimA11yGlobal,
  type LimA11yNodeSpec,
  type LimTextGlobal,
  type ParagraphSpec,
} from '@lim/signals-widgets';
import { createStrictMockLimCore } from '../../lim/bindings/js/signals-runtime/tests/mockLimCore';
import { createAppInteractions } from '../native/interactions';
import { observedLayoutCount, syncObservedLayouts } from '../native/layoutMeasure';
import {
  clearCoverDecorRegistry,
  lookupCoverDecorEntry,
  lookupCoverDecorSpec,
  registerCoverDecorSpec,
  type LimMediaImageGlobal,
  type MediaImageBindOptions,
} from '../native/mediaImage';
import { resetMockTweens, stepMockTweens } from '../native/motion';
import { SCALE } from '../theme/motion';
import { DARK_PALETTE, LIGHT_PALETTE, RADIUS, color4f } from '../theme/tokens';
import { CoverCard } from './CoverCard';
import {
  COVER_DECOR_DEFAULT_BADGE_SHADE,
  COVER_DECOR_DEFAULT_PROGRESS_TRACK,
  COVER_DECOR_ME_PROGRESS_TRACK,
  CoverOverlayDecor,
  shouldShowCoverLeftBadge,
  type CoverOverlayDecorSpec,
} from './CoverOverlayDecor';
import { VideoCard } from './VideoCard';

interface TestGlobals {
  __lim_core?: LimCoreGlobal | undefined;
  __lim_a11y?: LimA11yGlobal | undefined;
  __lim_text?: LimTextGlobal | undefined;
  __lim_media_image?: LimMediaImageGlobal | undefined;
}

const g = globalThis as unknown as TestGlobals;

function setupHarness() {
  const mock = createStrictMockLimCore();
  g.__lim_core = mock.core;
  const root = mock.core.engine.createViewport(0, { width: 1280, height: 800 }, 1.0);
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

  const textsByNode = new Map<NodeHandle, ParagraphSpec>();
  let nextPara = 1;
  g.__lim_text = {
    bindParagraph(node, spec) {
      textsByNode.set(node, spec);
      return {
        id: nextPara++,
        picture: mock.core.skia.recordPicture([]) as unknown as ReactivePictureHandle,
        width: 48,
        height: 16,
      };
    },
    updateParagraph(_id, node, spec) {
      textsByNode.set(node, spec);
      return {
        picture: mock.core.skia.recordPicture([]) as unknown as ReactivePictureHandle,
        width: 48,
        height: 16,
      };
    },
    destroyParagraph() {},
  };

  const mediaBinds: Array<{
    readonly key: string;
    readonly opts?: MediaImageBindOptions | undefined;
  }> = [];
  let nextImgId = 1;
  g.__lim_media_image = {
    bind(_node, assetKey, _role, _img, _alpha, opts) {
      mediaBinds.push({ key: assetKey, opts });
      return {
        id: nextImgId++,
        picture: mock.core.skia.recordPicture([]) as unknown as ReactivePictureHandle,
      };
    },
    update: () => true,
    unbind: () => true,
  };

  const walk = (n: NodeHandle): NodeHandle[] => {
    const out: NodeHandle[] = [n];
    for (const c of mock.core.engine.children(n)) {
      out.push(...walk(c));
    }
    return out;
  };

  const visibleTexts = (node: NodeHandle = root): string[] => {
    if (mock.getNodeVisual(node)?.layer?.opacity === 0) return [];
    const spec = textsByNode.get(node);
    return [...(spec ? [spec.text] : []), ...mock.core.engine.children(node).flatMap(visibleTexts)];
  };

  const findA11y = (label: string): NodeHandle | undefined => {
    for (const [node, spec] of a11yByNode.entries()) {
      if (spec.label === label && mock.core.engine.containsNode(node)) return node;
    }
    return undefined;
  };

  const assertZeroLeaks = () => {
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
    mediaBinds,
    walk,
    visibleTexts,
    findA11y,
    assertZeroLeaks,
  };
}

afterEach(() => {
  clearCoverDecorRegistry();
  resetMockTweens();
  resetA11yRegistry();
  g.__lim_a11y = undefined;
  g.__lim_text = undefined;
  g.__lim_media_image = undefined;
  g.__lim_core = undefined;
});

describe('CoverOverlayDecor & pure-TS decor registry (P0-08)', () => {
  test('renders top-left badge, bottom-left play count (Lucide play), bottom-right duration, progress bar, tint, and 1px stroke, and auto-hides play count on narrow cards', () => {
    // Pure collision math check
    expect(shouldShowCoverLeftBadge(260, 70, 46)).toBe(true);
    expect(shouldShowCoverLeftBadge(104, 70, 46)).toBe(false);
    expect(shouldShowCoverLeftBadge(104, 70, 0)).toBe(true);

    const h = setupHarness();
    const widthSig = signal(280);
    const heightSig = signal(157.5);
    const specSig = signal<CoverOverlayDecorSpec>({
      topLeftText: '热门',
      topLeftTone: 'accent',
      leftText: '12.5万',
      leftIcon: 'play',
      durationText: '12:34',
      progress: 0.45,
      progressColor: color4f(LIGHT_PALETTE.accent),
      progressTrackColor: COVER_DECOR_DEFAULT_PROGRESS_TRACK,
      progressHeight: 3,
      borderColor: color4f('#0f172a', 20 / 255),
      tintColor: color4f('#f0f0e7', 71 / 255),
    });

    let opacityHandle!: SlotHandle<'scalar'>;
    const app = mountLimApp(
      (s) => {
        const slot = createSlot(s, SlotKind.Scalar, 0.85);
        opacityHandle = slot.handle;
        return CoverOverlayDecor(s, {
          width: widthSig,
          height: heightSig,
          radius: () => RADIUS.cover,
          spec: specSig,
          palette: () => LIGHT_PALETTE,
          opacitySlot: slot.handle,
        });
      },
      { viewport: 0, root: h.root },
    );

    const decorRoot = h.mock.core.engine.children(h.root)[0]!;
    const rootVis = h.mock.getNodeVisual(decorRoot)!;
    expect(rootVis.hit).toBe(HitMode.IgnoreSubtree);
    expect(rootVis.clip).toBe(ClipScope.Children);
    expect(rootVis.layer).toEqual({ opacity: opacityHandle });
    expect(rootVis.underlay?.[0]).toMatchObject({
      op: 'shape',
      paint: { color: color4f('#f0f0e7', 71 / 255) },
    });
    expect(rootVis.overlay?.[0]).toMatchObject({
      op: 'shape',
      paint: { style: 'Stroke', strokeWidth: 1, color: color4f('#0f172a', 20 / 255) },
    });

    // Wide card shows top-left, bottom-left play count (with play icon child), and bottom-right duration
    expect(h.visibleTexts()).toEqual(['热门', '12.5万', '12:34']);
    const decorChildren = h.mock.core.engine.children(decorRoot);
    // [progressBar, topLeftBadge, leftPlayBadge, rightDurationBadge]
    expect(decorChildren).toHaveLength(4);
    const playWrapper = decorChildren[2]!;
    const playBadge = h.mock.core.engine.children(playWrapper)[0]!;
    const playBadgeChildren = h.mock.core.engine.children(playBadge);
    expect(h.mock.getNodeVisual(playWrapper)?.layer?.opacity).toBeUndefined();
    // Leading Lucide `play` icon + play count text
    expect(playBadgeChildren).toHaveLength(2);
    expect(h.mock.getNodeVisual(playBadge)?.underlay?.[0]).toMatchObject({
      op: 'shape',
      paint: { color: COVER_DECOR_DEFAULT_BADGE_SHADE },
    });
    expect(h.mock.getNodeVisual(decorChildren[0]!)?.content?.[0]).toMatchObject({
      op: 'shape',
      paint: { color: COVER_DECOR_DEFAULT_PROGRESS_TRACK },
    });

    // Narrow card (104dp): automatically hides bottom-left play count while preserving bottom-right duration!
    batch(() => {
      widthSig(104);
      heightSig(58.5);
    });
    flushAll();
    expect(h.mock.getNodeVisual(playWrapper)?.layer?.opacity).toBe(0);
    expect(h.mock.getNodeVisual(decorChildren[3]!)?.layer?.opacity).toBeUndefined();
    expect(h.visibleTexts()).toEqual(['热门', '12:34']);

    // Custom Me 110/255 white progress track
    specSig({
      progress: 0.6,
      progressColor: color4f('#ffffff'),
      progressTrackColor: COVER_DECOR_ME_PROGRESS_TRACK,
      progressHeight: 2,
      progressInsetX: 10,
      progressBottom: 4,
      progressRadius: 1,
      borderColor: color4f('#ffffff', 20 / 255),
    });
    flushAll();
    const progNode = h.mock.core.engine.children(decorRoot)[0]!;
    expect(h.mock.getNodeVisual(progNode)?.content?.[0]).toMatchObject({
      op: 'shape',
      paint: { color: color4f('#ffffff', 110 / 255) },
    });

    app.unmount();
    flushDeferredDisposals();
    h.assertZeroLeaks();
  });

  test('measured badge collision responds to native font changes even when text and cover size stay fixed', () => {
    const h = setupHarness();
    let badgeWidth = 110;
    h.mock.core.engine.layout = () => ({ x: 0, y: 0, width: badgeWidth, height: 18 });
    const app = mountLimApp(
      (s) =>
        CoverOverlayDecor(s, {
          width: () => 180,
          height: () => 100,
          spec: () => ({ leftText: '1', durationText: '0:01' }),
        }),
      { viewport: 0, root: h.root },
    );
    try {
      syncObservedLayouts(0, true);
      expect(h.visibleTexts()).toEqual(['0:01']);
      badgeWidth = 49;
      syncObservedLayouts(0, true);
      expect(h.visibleTexts()).toEqual(['1', '0:01']);
    } finally {
      app.unmount();
      flushDeferredDisposals();
    }
    h.assertZeroLeaks();
  });

  test('pure-TS CoverOverlayDecorSpec registry resolves priority keys and unregisters cleanly without clobbering duplicates', () => {
    const specA: CoverOverlayDecorSpec = { rightText: '01:23' };
    const specB: CoverOverlayDecorSpec = { rightText: '04:56', progress: 0.5 };
    const unregA = registerCoverDecorSpec('BV1DUP', specA, {
      width: 200,
      height: 112.5,
      radius: 16,
    });
    const unregB = registerCoverDecorSpec('BV1DUP', specB, { width: 240, height: 135, radius: 12 });
    const unregInst = registerCoverDecorSpec('home:0:BV1DUP', specA, {
      width: 173,
      height: 97,
      radius: 16,
    });

    expect(lookupCoverDecorSpec('BV1DUP')).toEqual(specB);
    expect(lookupCoverDecorEntry(['home:0:BV1DUP', 'BV1DUP'])).toEqual({
      spec: specA,
      width: 173,
      height: 97,
      radius: 16,
    });

    // Unregistering B falls back cleanly to live A under the same mediaKey
    unregB();
    expect(lookupCoverDecorSpec('BV1DUP')).toEqual(specA);
    unregA();
    expect(lookupCoverDecorSpec('BV1DUP')).toBeNull();
    unregInst();
    expect(lookupCoverDecorSpec('home:0:BV1DUP')).toBeNull();
  });
});

describe('VideoCard & CoverCard CoverOverlayDecor migration + 120ms micro-motion (P1-07)', () => {
  test('VideoCard renders CoverOverlayDecor, registers pure-TS spec (no Rust coverDecor), drives 120ms press/hover scale & 120ms HoverMore alpha fade', () => {
    const h = setupHarness();
    const reducedSig = signal(false);
    const coarseSig = signal(false);
    let menuCalls = 0;

    const app = mountLimApp(
      (s) =>
        VideoCard(s, {
          width: () => 260,
          coverAsset: () => 'asset:v1',
          title: () => '微动效测试视频',
          author: () => 'UP主',
          mediaKey: () => 'BV1MOTION01',
          mediaInstanceKey: () => 'home:0:BV1MOTION01',
          playCount: () => 34500,
          duration: () => 305,
          progress: () => 0.4,
          badgeText: () => '精选',
          coarse: coarseSig,
          palette: () => LIGHT_PALETTE,
          interactions: h.interactions.registry,
          reduced: reducedSig,
          onClick: () => {},
          onContextMenu: () => {
            menuCalls += 1;
          },
        }),
      { viewport: 0, root: h.root },
    );

    // Rust __lim_media_image receives NO coverDecor (handled 100% in pure TS!)
    expect(h.mediaBinds).toHaveLength(1);
    expect(h.mediaBinds[0]?.opts?.coverDecor).toBeUndefined();

    // Pure-TS registry contains exact card spec & dimensions for CoverTransitionOverlay
    const regEntry = lookupCoverDecorEntry(['home:0:BV1MOTION01', 'BV1MOTION01', 'asset:v1']);
    expect(regEntry).not.toBeNull();
    expect(regEntry?.width).toBe(260);
    expect(regEntry?.radius).toBe(RADIUS.cover);
    expect(regEntry?.spec).toMatchObject({
      topLeftText: '精选',
      leftText: '3.5万',
      leftIcon: 'play',
      rightText: '05:05',
      progress: 0.4,
    });

    const cardNode = h.mock.core.engine.children(h.root)[0]!;
    const coverContainer = h.mock.core.engine.children(cardNode)[0]!;
    const scaleSlot = h.mock.getNodeVisual(coverContainer)?.transform as SlotHandle<'matrix'>;
    expect(scaleSlot).toBeDefined();

    // Hover -> 120ms ease scale towards 100.9% AND 120ms HoverMore alpha fade-in!
    h.interactions.registry.dispatchHover([cardNode]);
    flushAll();
    const moreBtn = h.findA11y('更多操作')!;
    expect(moreBtn).toBeDefined();
    const moreOpacitySlot = h.mock.getNodeVisual(moreBtn)?.layer?.opacity as SlotHandle<'scalar'>;
    expect(moreOpacitySlot).toBeDefined();
    expect(h.mock.core.engine.getSlot(moreOpacitySlot)).toBe(0);

    stepMockTweens(0.06);
    const midHoverScale = h.mock.core.engine.getSlot(scaleSlot)[0];
    const midMoreAlpha = h.mock.core.engine.getSlot(moreOpacitySlot);
    expect(midHoverScale).toBeGreaterThan(1.0);
    expect(midHoverScale).toBeLessThan(SCALE.hover);
    expect(midMoreAlpha).toBeGreaterThan(0);
    expect(midMoreAlpha).toBeLessThan(1);

    stepMockTweens(0.08);
    expect(h.mock.core.engine.getSlot(scaleSlot)[0]).toBeCloseTo(SCALE.hover, 5);
    expect(h.mock.core.engine.getSlot(moreOpacitySlot)).toBeCloseTo(1, 5);

    // Click HoverMore button triggers context menu
    expect(h.interactions.bridge.dispatchNodeClick(moreBtn)).toBe(true);
    expect(menuCalls).toBe(1);

    // Press -> 120ms ease scale towards 98.4%
    h.interactions.bridge.dispatchNodePress(cardNode, true, 1);
    flushAll();
    stepMockTweens(0.14);
    expect(h.mock.core.engine.getSlot(scaleSlot)[0]).toBeCloseTo(SCALE.press, 5);
    h.interactions.bridge.dispatchNodePress(cardNode, false, 1);

    // Leave hover -> 120ms fade-out of HoverMore and unmount after settle!
    h.interactions.registry.dispatchHover([]);
    flushAll();
    stepMockTweens(0.06);
    expect(h.findA11y('更多操作')).toBeDefined();
    expect(h.mock.core.engine.getSlot(moreOpacitySlot)).toBeGreaterThan(0);
    expect(h.mock.core.engine.getSlot(moreOpacitySlot)).toBeLessThan(1);
    stepMockTweens(0.08);
    flushAll();
    expect(h.findA11y('更多操作')).toBeUndefined();
    expect(h.mock.core.engine.getSlot(scaleSlot)[0]).toBeCloseTo(SCALE.rest, 5);

    // reducedMotion snaps immediately on hover without tween lag
    reducedSig(true);
    flushAll();
    h.interactions.registry.dispatchHover([cardNode]);
    flushAll();
    const reducedMore = h.findA11y('更多操作')!;
    expect(reducedMore).toBeDefined();
    expect(h.mock.core.engine.getSlot(moreOpacitySlot)).toBe(1);
    expect(h.mock.core.engine.getSlot(scaleSlot)[0]).toBe(SCALE.rest);

    app.unmount();
    flushDeferredDisposals();
    expect(lookupCoverDecorSpec('home:0:BV1MOTION01')).toBeNull();
    h.assertZeroLeaks();
  });

  test('CoverCard renders CoverOverlayDecor with 110/255 white progress track and registers pure-TS spec', () => {
    const h = setupHarness();
    const app = mountLimApp(
      (s) =>
        CoverCard(s, {
          width: () => 200,
          coverAsset: () => 'asset:me-recent',
          title: () => '最近观看测试',
          mediaKey: () => 'BV1ME001',
          mediaInstanceKey: () => 'me:recent:0',
          progress: () => 0.5,
          palette: () => DARK_PALETTE,
          interactions: h.interactions.registry,
          reduced: () => false,
          onClick: () => {},
        }),
      { viewport: 0, root: h.root },
    );

    expect(h.mediaBinds).toHaveLength(1);
    expect(h.mediaBinds[0]?.opts?.coverDecor).toBeUndefined();

    const entry = lookupCoverDecorEntry(['me:recent:0', 'BV1ME001']);
    expect(entry?.spec.progressTrackColor).toEqual(color4f('#ffffff', 110 / 255));
    expect(entry?.spec.progressColor).toEqual(color4f('#ffffff'));

    const cardNode = h.mock.core.engine.children(h.root)[0]!;
    const coverContainer = h.mock.core.engine.children(cardNode)[0]!;
    const decorRoot = h.mock.core.engine.children(coverContainer)[1]!;
    const progressBarNode = h.mock.core.engine.children(decorRoot)[0]!;
    const style = h.mock.getNodeStyle(progressBarNode) as TaffyStyleFull;
    expect(style.position).toBe(h.mock.core.taffy.Position.Absolute);
    expect(h.mock.getNodeVisual(progressBarNode)?.content?.[0]).toMatchObject({
      op: 'shape',
      paint: { color: color4f('#ffffff', 110 / 255) },
    });

    app.unmount();
    flushDeferredDisposals();
    expect(lookupCoverDecorSpec('me:recent:0')).toBeNull();
    h.assertZeroLeaks();
  });
});
