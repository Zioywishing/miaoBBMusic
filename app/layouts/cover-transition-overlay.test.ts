import { createTransitions } from '../stores/chrome/transitions';
import { coverMotion } from './coverMotion';
import { bindMotionMapping, flushMockMappings } from '../native/motionMapping';
import { afterEach, describe, expect, test } from 'bun:test';
import {
  SlotKind,
  ClipScope,
  HitMode,
  type LimCoreGlobal,
  type NodeHandle,
  type ReactivePictureHandle,
} from '@lim/ui-core';
import {
  createSlot,
  flushAll,
  flushDeferredDisposals,
  mountLimApp,
  signal,
} from '@lim/signals-runtime';
import {
  resetA11yRegistry,
  type LimA11yGlobal,
  type LimTextGlobal,
  type ParagraphSpec,
} from '@lim/signals-widgets';
import { createStrictMockLimCore } from '../../lim/bindings/js/signals-runtime/tests/mockLimCore';
import {
  COVER_DECOR_ME_PROGRESS_TRACK,
  type CoverOverlayDecorSpec,
} from '../components/CoverOverlayDecor';
import { observedLayoutCount } from '../native/layoutMeasure';
import { clearCoverDecorRegistry, registerCoverDecorSpec } from '../native/mediaImage';
import { DARK_PALETTE, LIGHT_PALETTE, RADIUS, color4f } from '../theme/tokens';
import {
  CoverTransitionOverlay,
  type CoverTransitionOverlayHandle,
} from './CoverTransitionOverlay';

interface TestGlobals {
  __lim_core?: LimCoreGlobal | undefined;
  __lim_a11y?: LimA11yGlobal | undefined;
  __lim_text?: LimTextGlobal | undefined;
}

const g = globalThis as unknown as TestGlobals;

function setupHarness() {
  const mock = createStrictMockLimCore();
  g.__lim_core = mock.core;
  const root = mock.core.engine.createViewport(0, { width: 1138, height: 711 }, 2.0);

  g.__lim_a11y = {
    setNode() {},
    removeNode() {},
    setFocus() {},
    setTitle() {},
    announce() {},
    isActive: () => false,
    nodeCount: () => 0,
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

  const walk = (n: NodeHandle): NodeHandle[] => {
    const out: NodeHandle[] = [n];
    for (const c of mock.core.engine.children(n)) {
      out.push(...walk(c));
    }
    return out;
  };

  const liveTexts = (): string[] => {
    const out: string[] = [];
    for (const n of walk(root)) {
      const spec = textsByNode.get(n);
      if (spec) out.push(spec.text);
    }
    return out;
  };

  const assertZeroLeaks = () => {
    expect(observedLayoutCount()).toBe(0);
    expect(mock.core.engine.slotCount()).toBe(0);
    expect(mock.liveEffectCount()).toBe(0);
    expect(mock.liveReactiveCount()).toBe(0);
    expect(mock.livePictureCount()).toBe(0);
  };

  return { mock, root, walk, liveTexts, assertZeroLeaks };
}

afterEach(() => {
  clearCoverDecorRegistry();
  resetA11yRegistry();
  g.__lim_a11y = undefined;
  g.__lim_text = undefined;
  g.__lim_core = undefined;
});

describe('CoverTransitionOverlay (P0-06 / P0-07)', () => {
  test('mounts 4 native Slot-driven layers, swaps CoverOverlayDecor via setPayload & registry, exposes readingAlphaSlot, and disposes with zero leaks', () => {
    const h = setupHarness();
    const transitions = createTransitions();
    const widthSig = signal(1138);
    const heightSig = signal(711);
    const paletteSig = signal(LIGHT_PALETTE);
    let handle!: CoverTransitionOverlayHandle;

    const app = mountLimApp(
      (s) => {
        handle = CoverTransitionOverlay(s, {
          width: widthSig,
          height: heightSig,
          palette: paletteSig,
        });
        transitions.bindTransitions(
          s,
          {
            page: createSlot(s, SlotKind.Scalar, 0).handle,
            fullscreenRect: createSlot(s, SlotKind.Vec4, [0, 0, 0, 0]).handle,
            fullscreenState: createSlot(s, SlotKind.Vec4, [0, 0, 0, 0]).handle,
          },
          handle.slots,
        );
        return handle.node;
      },
      { viewport: 0, root: h.root },
    );

    expect(handle.active()).toBe(false);
    expect(h.mock.core.engine.getSlot(handle.slots.readingAlphaSlot)).toBe(1);
    expect(h.mock.core.engine.getSlot(handle.slots.frameRectSlot)).toEqual([0, 0, 0, 0]);
    expect(h.mock.core.engine.getSlot(handle.slots.startAlphaSlot)).toBe(0);
    expect(h.mock.core.engine.getSlot(handle.slots.coverAlphaSlot)).toBe(0);
    expect(h.mock.core.engine.getSlot(handle.slots.decorAlphaSlot)).toBe(0);

    // Layer 1a: Outer viewport clip container (`SlotRRect` radius 0 + `ClipScope.Children`)
    const outerClip = h.mock.core.engine.children(h.root)[0]!;
    const outerVis = h.mock.getNodeVisual(outerClip)!;
    expect(outerVis.hit).toBe(HitMode.IgnoreSubtree);
    expect(outerVis.clip).toBe(ClipScope.Children);
    expect(outerVis.shape).toEqual({
      kind: 'SlotRRect',
      rect: handle.slots.clipRectSlot,
      radius: 0,
    });

    // Layer 1b: Inner flying frame (`SlotRRect` rect + radius + ContentAndChildren + black backdrop)
    const frameNode = h.mock.core.engine.children(outerClip)[0]!;
    const frameVis = h.mock.getNodeVisual(frameNode)!;
    expect(frameVis.clip).toBe(ClipScope.ContentAndChildren);
    expect(frameVis.shape).toEqual({
      kind: 'SlotRRect',
      rect: handle.slots.frameRectSlot,
      radius: handle.slots.frameRadiusSlot,
    });
    expect(frameVis.layer).toEqual({ opacity: handle.slots.frameAlphaSlot });
    expect(frameVis.underlay).toBeUndefined();
    expect(frameVis.content?.[0]).toMatchObject({
      op: 'shape',
      geometry: { kind: 'SlotRRect', rect: handle.slots.frameRectSlot, radius: 0 },
      paint: { color: color4f('#000000') },
    });

    // Layer 3 (coverImage) & Layer 2 (startImage) use native `op: 'image'` with unit dst + Slot<Matrix> + Slot<Scalar>
    const frameChildren = h.mock.core.engine.children(frameNode);
    expect(frameChildren).toHaveLength(2); // decor Show not mounted while inactive
    const coverImgVis = h.mock.getNodeVisual(frameChildren[0]!)!;
    expect(coverImgVis.transform).toBe(handle.slots.coverMatrixSlot);
    expect(coverImgVis.layer).toEqual({ opacity: handle.slots.coverAlphaSlot });
    expect(coverImgVis.content?.[0]).toMatchObject({
      op: 'image',
      source: handle.slots.coverImageSlot,
      dst: { x: 0, y: 0, width: 1, height: 1 },
    });

    const startImgVis = h.mock.getNodeVisual(frameChildren[1]!)!;
    expect(startImgVis.transform).toBe(handle.slots.startMatrixSlot);
    expect(startImgVis.layer).toEqual({ opacity: handle.slots.startAlphaSlot });
    expect(startImgVis.content?.[0]).toMatchObject({
      op: 'image',
      source: handle.slots.startImageSlot,
      dst: { x: 0, y: 0, width: 1, height: 1 },
    });

    // Register a card decor spec and activate overlay via setPayloadFromRegistry
    const meSpec: CoverOverlayDecorSpec = {
      leftText: '8.9万',
      leftIcon: 'play',
      durationText: '09:42',
      progress: 0.72,
      progressColor: color4f('#ffffff'),
      progressTrackColor: COVER_DECOR_ME_PROGRESS_TRACK,
      progressHeight: 2,
      progressInsetX: 10,
      progressBottom: 4,
      progressRadius: 1,
      borderColor: color4f('#ffffff', 20 / 255),
    };
    const unregister = registerCoverDecorSpec('me:recent:0', meSpec, {
      width: 255,
      height: 143.4375,
      radius: RADIUS.cover,
    });

    paletteSig(DARK_PALETTE);
    expect(handle.setPayloadFromRegistry(['me:recent:0', 'BV1TEST'])).toBe(true);
    flushAll();
    expect(handle.active()).toBe(true);
    expect(h.liveTexts()).toEqual(['8.9万', '09:42']);

    // Layer 4 decor wrapper carries decorMatrixSlot & its child CoverOverlayDecor carries decorAlphaSlot
    const activeFrameChildren = h.mock.core.engine.children(frameNode);
    expect(activeFrameChildren).toHaveLength(3);
    const decorWrapper = activeFrameChildren[2]!;
    expect(h.mock.getNodeVisual(decorWrapper)?.transform).toBe(handle.slots.decorMatrixSlot);
    const decorNode = h.mock.core.engine.children(decorWrapper)[0]!;
    expect(h.mock.getNodeVisual(decorNode)?.layer).toEqual({
      opacity: handle.slots.decorAlphaSlot,
    });

    transitions.update({
      route: 'home',
      w: 1138,
      h: 711,
      top: 51,
      bottom: 0,
      mini: 0,
      dpr: 2,
      loading: false,
      settings: {},
      systemDark: false,
      fullscreen: false,
      params: null,
      reduced: false,
      transition: {
        kind: 'cover-out',
        elapsedMs: 0,
        from: [32, 118, 674, 379],
        to: [32, 419, 255, 143],
        image: [640, 360],
      },
    });
    flushAll();
    handle.setPayload(null);
    flushAll();
    // Detaching the asset does not own the flight or zero its geometry.
    expect(h.mock.core.engine.getSlot(handle.slots.frameRectSlot)).toEqual([32, 118, 674, 379]);
    expect(h.mock.core.engine.getSlot(handle.slots.coverAlphaSlot)).toBe(1);
    transitions.clear();
    flushAll();
    expect(handle.active()).toBe(false);
    expect(h.liveTexts()).toEqual([]);
    expect(h.mock.core.engine.children(frameNode)).toHaveLength(2);
    expect(h.mock.core.engine.getSlot(handle.slots.frameRectSlot)).toEqual([0, 0, 0, 0]);
    expect(h.mock.core.engine.getSlot(handle.slots.coverAlphaSlot)).toBe(0);

    unregister();
    app.unmount();
    flushDeferredDisposals();
    h.assertZeroLeaks();
  });

  test('C2-8: cover-out keeps lower coverImageSlot strictly below upper startImageSlot with coverAlpha=1.0 and 0<startAlpha<1 at 40ms (zero dark dip)', () => {
    const h = setupHarness();
    let handle!: CoverTransitionOverlayHandle;

    let sampleCoverOutAlphas!: (
      ms: number,
      options?: { resumeStartAlpha: number },
    ) => { startAlpha: number; coverAlpha: number };
    const app = mountLimApp(
      (s) => {
        handle = CoverTransitionOverlay(s, {
          width: () => 1138,
          height: () => 711,
          palette: () => LIGHT_PALETTE,
        });
        const progress = createSlot(s, SlotKind.Scalar, 0);
        const startAlpha = signal(1);
        bindMotionMapping(s, (m) => {
          coverMotion(
            m,
            handle.slots,
            {
              kind: 'cover-out',
              elapsedMs: 0,
              from: [32, 118, 674, 379],
              to: [32, 419, 255, 143],
              startImageSize: [674, 379],
              image: [640, 360],
              resume: {
                rect: null,
                image: null,
                radius: 0,
                alpha: 0,
                decorAlpha: 0,
                decorScale: 1,
                back: false,
                incomingAlpha: 1,
                outgoingAlpha: 0,
                incomingFrameAlpha: 1,
                outgoingFrameAlpha: 1,
                startAlpha: startAlpha(),
              },
            },
            m.read(progress.handle),
            [0, 0, 1138, 711],
            true,
            true,
            false,
          );
        });
        sampleCoverOutAlphas = (ms, options) => {
          progress.set(ms / 320);
          startAlpha(options?.resumeStartAlpha ?? 1);
          flushAll();
          flushMockMappings();
          return {
            startAlpha: h.mock.core.engine.getSlot(handle.slots.startAlphaSlot),
            coverAlpha: h.mock.core.engine.getSlot(handle.slots.coverAlphaSlot),
          };
        };
        return handle.node;
      },
      { viewport: 0, root: h.root },
    );

    // Verify exact painter order inside frameNode: black underlay -> [0] coverImage (lower) -> [1] startImage (upper).
    const outerClip = h.mock.core.engine.children(h.root)[0]!;
    const frameNode = h.mock.core.engine.children(outerClip)[0]!;
    const frameChildren = h.mock.core.engine.children(frameNode);
    expect(frameChildren).toHaveLength(2);
    const lowerVis = h.mock.getNodeVisual(frameChildren[0]!)!;
    const upperVis = h.mock.getNodeVisual(frameChildren[1]!)!;
    expect(lowerVis.content?.[0]).toMatchObject({
      op: 'image',
      source: handle.slots.coverImageSlot,
    });
    expect(lowerVis.layer).toEqual({ opacity: handle.slots.coverAlphaSlot });
    expect(upperVis.content?.[0]).toMatchObject({
      op: 'image',
      source: handle.slots.startImageSlot,
    });
    expect(upperVis.layer).toEqual({ opacity: handle.slots.startAlphaSlot });

    // At 40ms into cover-out: coverAlpha stays 1.0 throughout while upper startAlpha fades 1 -> 0 over 120ms.
    const at0 = sampleCoverOutAlphas(0);
    expect(at0.coverAlpha).toBe(1);
    expect(at0.startAlpha).toBe(1);

    const at40 = sampleCoverOutAlphas(40);
    expect(at40.coverAlpha).toBe(1);
    expect(at40.startAlpha).toBeGreaterThan(0);
    expect(at40.startAlpha).toBeLessThan(1);
    expect(at40.startAlpha).toBeCloseTo(20 / 27, 5);

    // Composite white departing stage (1.0) over white target cover (1.0) over black backdrop (0.0) -> strictly 1.0 (0% dark dip).
    const compositeLuminance =
      at40.startAlpha * 1.0 + (1 - at40.startAlpha) * (at40.coverAlpha * 1.0);
    expect(compositeLuminance).toBeCloseTo(1.0, 6);

    expect(h.mock.core.engine.getSlot(handle.slots.coverAlphaSlot)).toBe(1);
    expect(h.mock.core.engine.getSlot(handle.slots.startAlphaSlot)).toBeCloseTo(20 / 27, 5);

    // At 120ms: startAlpha settles to 0.0 while coverAlpha remains 1.0.
    const at120 = sampleCoverOutAlphas(120);
    expect(at120.coverAlpha).toBe(1);
    expect(at120.startAlpha).toBe(0);

    // Resumed cover-out with partial startAlpha (e.g. 0.6) continues smoothly without dropping coverAlpha.
    const resumed40 = sampleCoverOutAlphas(40, { resumeStartAlpha: 0.6 });
    expect(resumed40.coverAlpha).toBe(1);
    expect(resumed40.startAlpha).toBeCloseTo(0.6 * (20 / 27), 5);

    app.unmount();
    flushDeferredDisposals();
    h.assertZeroLeaks();
  });
});
