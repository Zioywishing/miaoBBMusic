import { afterEach, describe, expect, test } from 'bun:test';
import { ClipScope, DrawOpKind, HitMode, NodeShapeKind, PaintStyle, SlotKind } from '@lim/ui-core';
import type {
  Color4f,
  LimCoreGlobal,
  ReactiveImageFilterHandle,
  ReactivePictureHandle,
  SlotHandle,
  SlotKindValue,
  TaffyStyleFull,
} from '@lim/ui-core';
import {
  batch,
  createScope,
  createSlot,
  fixed,
  flushAll,
  flushDeferredDisposals,
  mountLimApp,
  signal,
} from '@lim/signals-runtime';
import { TextAffinity, TextAlign } from '@lim/signals-widgets';
import type { LimTextGlobal, ParagraphSpec, StandardInteractionBridge } from '@lim/signals-widgets';
import { createStrictMockLimCore } from '../../lim/bindings/js/signals-runtime/tests/mockLimCore';
import { DARK_PALETTE, LIGHT_PALETTE, color4f } from '../theme/tokens';
import type { ThemePalette } from '../theme/tokens';
import { resolveWindowGlassMode, resolveWindowSafeInsets } from '../contracts/window';
import { computeLocalStageSafeArea } from '../features/playback/stageSafeArea';
import { createGlassEffects } from '../native/glass';
import type { GlassBackdropSlots, GlassBackdropSpec, LimLiquidGlassGlobal } from '../native/glass';
import { createAppInteractions } from '../native/interactions';
import { observedLayoutCount, syncObservedLayouts } from '../native/layoutMeasure';
import {
  bindCoverDecorSpec,
  bumpMediaImageStatusRevision,
  clearCoverDecorRegistry,
  lookupCoverDecorEntry,
  type LimMediaImageGlobal,
  type MediaCoverDecorSpec,
  type MediaImageBindOptions,
  type MediaImageRole,
  type MediaImageStatus,
} from '../native/mediaImage';
import {
  createElasticController,
  createSpringController,
  createTactileScale,
} from '../native/motion';
import type { ElasticCreateParams, LimMotionGlobal, SpringCreateParams } from '../native/motion';
import { createScrollController } from '../native/scroll';
import type { LimScrollGlobal, ScrollControllerHandle, ScrollCreateConfig } from '../native/scroll';
import { emitUiIntent, setTestUiIntentSink } from '../native/uiIntents';
import type { LimUiIntentsGlobal, UiIntent } from '../native/uiIntents';
import { Avatar } from './Avatar';
import { Button } from './Button';
import { Card } from './Card';
import { CoverCard } from './CoverCard';
import { Column, Flex, Row, Spacer } from './Flex';
import { GlassSurface } from './GlassSurface';
import type { GlassSurfaceMode } from './GlassSurface';
import { Grid } from './Grid';
import { Image } from './Image';
import { RichText, type RichLinkTarget } from './RichText';
import { ScrollView } from './ScrollView';
import { Skeleton } from './Skeleton';
import { Text } from './Text';
import { VideoCard, computeVideoCardHeight } from './VideoCard';

interface TestGlobals {
  __lim_core?: LimCoreGlobal | undefined;
  __lim_scroll?: LimScrollGlobal | undefined;
  __lim_motion?: LimMotionGlobal | undefined;
  __lim_liquid_glass?: LimLiquidGlassGlobal | undefined;
  __lim_media_image?: LimMediaImageGlobal | undefined;
  __lim_ui_intents?: LimUiIntentsGlobal | undefined;
  __lim_interactions?: StandardInteractionBridge | undefined;
  __lim_text?: LimTextGlobal | undefined;
}

const g = globalThis as unknown as TestGlobals;

function setupMockCore() {
  const mock = createStrictMockLimCore();
  g.__lim_core = mock.core;
  const root = mock.core.engine.createViewport(0, { width: 800, height: 600 }, 2.0);
  return { mock, root };
}

function assertZeroLeaks(mock: ReturnType<typeof createStrictMockLimCore>) {
  expect(mock.core.engine.slotCount()).toBe(0);
  expect(mock.liveEffectCount()).toBe(0);
  expect(mock.liveReactiveCount()).toBe(0);
  expect(mock.livePictureCount()).toBe(0);
}

afterEach(() => {
  setTestUiIntentSink(null);
  g.__lim_scroll = undefined;
  g.__lim_motion = undefined;
  g.__lim_liquid_glass = undefined;
  g.__lim_media_image = undefined;
  g.__lim_ui_intents = undefined;
  g.__lim_interactions = undefined;
  g.__lim_text = undefined;
  g.__lim_core = undefined;
});

describe('native adapters', () => {
  test('scroll adapter binds __lim_scroll, supports idempotent destroy, and falls back in-memory', () => {
    const { mock } = setupMockCore();

    // 1. Native __lim_scroll path
    const events: string[] = [];
    const liveIds = new Set<number>();
    let nextId = 1;
    let storedOffset: readonly [number, number] = [0, 0];

    g.__lim_scroll = {
      create(_slot, cfg) {
        const id = nextId++;
        liveIds.add(id);
        storedOffset = cfg?.initialOffset ?? [0, 0];
        events.push(`create:${id}:${cfg?.axes ?? 'vertical'}:${String(cfg?.autoBounds ?? false)}`);
        return id;
      },
      setBounds(id, vp, content) {
        events.push(`setBounds:${id}:${vp[0]}x${vp[1]}->${content[0]}x${content[1]}`);
      },
      scrollTo(id, offset) {
        storedOffset = offset;
        events.push(`scrollTo:${id}:${offset[0]},${offset[1]}`);
      },
      animateTo(id, target, stiffness, damping) {
        storedOffset = target;
        events.push(`animateTo:${id}:${target[0]},${target[1]}:${stiffness}:${damping}`);
      },
      cancel(id) {
        events.push(`cancel:${id}`);
      },
      offset() {
        return storedOffset;
      },
      destroy(id) {
        if (!liveIds.delete(id)) throw new Error(`double destroy ${id}`);
        events.push(`destroy:${id}`);
      },
    };

    const s1 = createScope();
    const slot1 = createSlot(s1, SlotKind.Vec2, [0, 0]);
    const ctrl1 = createScrollController(s1, slot1.handle, {
      axes: 'vertical',
      autoBounds: true,
      initialOffset: [0, 24],
    });
    expect(ctrl1.id).toBe(1);
    ctrl1.setBounds([400, 600], [400, 1800]);
    ctrl1.scrollTo([0, 120]);
    expect(ctrl1.offset()).toEqual([0, 120]);
    ctrl1.animateTo([0, 300], 320, 30);
    ctrl1.cancel();
    // Idempotent destroy + scope cleanup must only call native destroy once.
    ctrl1.destroy();
    ctrl1.destroy();
    expect(ctrl1.id).toBeNull();
    s1.dispose();
    expect(liveIds.size).toBe(0);
    expect(events.filter((e) => e.startsWith('destroy:'))).toHaveLength(1);

    // 2. Fallback path when __lim_scroll is absent
    g.__lim_scroll = undefined;
    const s2 = createScope();
    const slot2 = createSlot(s2, SlotKind.Vec2, [0, 0]);
    const ctrl2 = createScrollController(s2, slot2.handle, { axes: 'vertical' });
    expect(ctrl2.id).toBeNull();
    ctrl2.setBounds([360, 500], [360, 1200]);
    ctrl2.scrollTo([99, 900]);
    expect(ctrl2.offset()).toEqual([0, 700]);
    expect(slot2.get()).toEqual([0, 700]);
    s2.dispose();

    assertZeroLeaks(mock);
  });

  test('motion adapter drives springs, elastics, and createTactileScale with reducedMotion snap', () => {
    const { mock } = setupMockCore();

    const calls: string[] = [];
    const liveSprings = new Set<number>();
    const liveElastics = new Set<number>();
    let nextId = 1;

    g.__lim_motion = {
      createSpring(_slot, params: SpringCreateParams) {
        const id = nextId++;
        liveSprings.add(id);
        calls.push(`createSpring:${id}:${params.stiffness}`);
        return id;
      },
      setSpringTarget(id, target) {
        calls.push(`setSpringTarget:${id}:${target}`);
      },
      snapSpring(id, value) {
        calls.push(`snapSpring:${id}:${value}`);
      },
      impulseSpring(id, dv) {
        calls.push(`impulseSpring:${id}:${dv}`);
      },
      destroySpring(id) {
        if (!liveSprings.delete(id)) throw new Error(`double destroy spring ${id}`);
        calls.push(`destroySpring:${id}`);
      },
      createLiquidLens() {
        return nextId++;
      },
      setLensTarget() {},
      snapLens() {},
      impulseLens() {},
      destroyLiquidLens() {},
      createHero() {
        return nextId++;
      },
      setHeroState() {},
      impulseHero() {},
      destroyHero() {},
      createElastic(_mat, _energy, params: ElasticCreateParams) {
        const id = nextId++;
        liveElastics.add(id);
        calls.push(`createElastic:${id}:${params.pivotX ?? 0},${params.pivotY ?? 0}`);
        return id;
      },
      setElasticTarget(id, sx, sy, tx, ty) {
        calls.push(`setElasticTarget:${id}:${sx},${sy},${tx},${ty}`);
      },
      impulseElastic(id, dsx, dsy, dtx, dty) {
        calls.push(`impulseElastic:${id}:${dsx},${dsy},${dtx},${dty}`);
      },
      snapElastic(id, sx, sy, tx, ty) {
        calls.push(`snapElastic:${id}:${sx},${sy},${tx},${ty}`);
      },
      destroyElastic(id) {
        if (!liveElastics.delete(id)) throw new Error(`double destroy elastic ${id}`);
        calls.push(`destroyElastic:${id}`);
      },
      createClock() {
        return nextId++;
      },
      setClockRunning() {},
      destroyClock() {},
      isActive() {
        return false;
      },
      hasActiveAnimations() {
        return false;
      },
    };

    const s1 = createScope();
    const scalarSlot = createSlot(s1, SlotKind.Scalar, 0);
    const spring = createSpringController(s1, scalarSlot.handle, {
      stiffness: 360,
      damping: 32,
    });
    spring.setTarget(1);
    spring.impulse(2);
    spring.snap(0.5);

    const w = signal(200);
    const h = signal(100);
    const pressed = signal(false);
    const hovered = signal(false);
    const reduced = signal(false);
    const tactileSlot = createTactileScale(s1, {
      width: w,
      height: h,
      pressed,
      hovered,
      reduced,
    });
    expect(tactileSlot.kind).toBe(SlotKind.Matrix);
    expect(calls).toContain('createElastic:2:100,50');

    hovered(true);
    expect(calls).toContain('setElasticTarget:2:1.009,1.009,0,0');

    pressed(true);
    expect(calls).toContain('setElasticTarget:2:0.984,0.984,0,0');

    // When reducedMotion is true, transitions snap immediately via snapElastic.
    reduced(true);
    expect(calls).toContain('snapElastic:2:0.984,0.984,0,0');
    pressed(false);
    expect(calls).toContain('snapElastic:2:1.009,1.009,0,0');

    // Resize destroys previous elastic controller and recreates around new center pivot.
    w(300);
    expect(calls).toContain('destroyElastic:2');
    expect(calls).toContain('createElastic:3:150,50');

    s1.dispose();
    expect(liveSprings.size).toBe(0);
    expect(liveElastics.size).toBe(0);

    // Fallback mode (no __lim_motion): writes skia Matrix directly to matrixSlot!
    g.__lim_motion = undefined;
    const s2 = createScope();
    const matSlot = createSlot(s2, SlotKind.Matrix, mock.core.skia.Matrix.identity());
    const energySlot = createSlot(s2, SlotKind.Scalar, 0);
    const elastic = createElasticController(
      s2,
      matSlot.handle,
      { pivotX: 100, pivotY: 50, stiffnessX: 500, dampingX: 35 },
      energySlot.handle,
    );
    expect(elastic.id).toBeNull();
    elastic.setTarget(0.5, 0.5, 0, 0);
    expect(matSlot.get()).toEqual([0.5, 0, 50, 0, 0.5, 25, 0, 0, 1]);
    expect(energySlot.get()).toBeGreaterThan(0);
    s2.dispose();

    assertZeroLeaks(mock);
  });

  test('uiIntents and interactions adapters wire globals cleanly and restore on cleanup', () => {
    const { mock, root } = setupMockCore();

    const captured: UiIntent[] = [];
    const hostCaptured: UiIntent[] = [];
    setTestUiIntentSink((intent) => captured.push(intent));
    g.__lim_ui_intents = {
      emit(intent) {
        hostCaptured.push(intent);
      },
    };

    emitUiIntent({ kind: 'go', route: 'settings', params: { section: 'appearance' } });
    emitUiIntent({ kind: 'back' });
    emitUiIntent({ kind: 'run', command: 'history.articleNotice' });

    expect(captured).toHaveLength(3);
    expect(hostCaptured).toEqual(captured);
    setTestUiIntentSink(null);

    const interactions = createAppInteractions();
    const uninstall = interactions.installGlobal();
    expect(g.__lim_interactions).toBe(interactions.bridge);

    const node = mock.core.engine.createNode(0, {}, {});
    mock.core.engine.appendChild(root, node);
    let clicked = 0;
    const unreg = interactions.registry.registerScoped(node, {
      onClick: () => {
        clicked++;
      },
    });
    expect(interactions.bridge.dispatchNodeClick(node)).toBe(true);
    expect(clicked).toBe(1);

    unreg();
    uninstall();
    expect(g.__lim_interactions).toBeUndefined();
    mock.core.engine.removeNode(node);

    assertZeroLeaks(mock);
  });
});

describe('layout and surface UI primitives', () => {
  test('Flex, Row, Column, Spacer, Grid, and Skeleton map Taffy styles and update reactively', () => {
    const { mock, root } = setupMockCore();
    const t = mock.core.taffy;

    const gapSig = signal(8);
    const colsSig = signal(2);
    const skelColor = signal<Color4f>(color4f('#e9e9e2'));

    const app = mountLimApp(
      (s) =>
        Column(
          s,
          {
            gap: gapSig,
            padding: { top: 12, right: 16, bottom: 12, left: 16 },
            align: 'stretch',
            justify: 'between',
            width: '100%',
            height: 600,
          },
          Row(
            s,
            { gap: 10, align: 'center', wrap: true },
            Flex(s, { direction: 'row-reverse', grow: 1, shrink: 0, minWidth: 100, maxWidth: 400 }),
            Spacer(),
            Spacer({ width: 12 }),
          ),
          Grid(
            s,
            { columns: colsSig, rows: 2, columnGap: 16, rowGap: 12, padding: 8, width: '100%' },
            Skeleton(s, {
              width: fixed(160),
              height: fixed(90),
              radius: fixed(12),
              color: skelColor,
            }),
            Skeleton(s, {
              width: fixed('100%'),
              height: fixed(16),
              color: skelColor,
            }),
          ),
        ),
      { viewport: 0, root },
    );

    const colNode = mock.core.engine.children(root)[0]!;
    const colStyle = mock.getNodeStyle(colNode) as TaffyStyleFull;
    expect(colStyle.display).toBe(t.Display.Flex);
    expect(colStyle.flexDirection).toBe(t.FlexDirection.Column);
    expect(colStyle.alignItems).toBe(t.AlignItems.Stretch);
    expect(colStyle.justifyContent).toBe(t.JustifyContent.SpaceBetween);
    expect(colStyle.gap.height).toEqual(t.LengthPercentage.length(8));
    expect(colStyle.padding.left).toEqual(t.LengthPercentage.length(16));

    const [rowNode, gridNode] = mock.core.engine.children(colNode);
    const rowStyle = mock.getNodeStyle(rowNode!) as TaffyStyleFull;
    expect(rowStyle.flexDirection).toBe(t.FlexDirection.Row);
    expect(rowStyle.flexWrap).toBe(t.FlexWrap.Wrap);

    const gridStyle = mock.getNodeStyle(gridNode!) as TaffyStyleFull;
    expect(gridStyle.display).toBe(t.Display.Grid);
    expect(gridStyle.gridTemplateColumns).toHaveLength(2);
    expect(gridStyle.gridTemplateRows).toHaveLength(2);
    expect(gridStyle.gap.width).toEqual(t.LengthPercentage.length(16));
    expect(gridStyle.gap.height).toEqual(t.LengthPercentage.length(12));

    const [fixedSkel, fullSkel] = mock.core.engine.children(gridNode!);
    expect(mock.getNodeVisual(fixedSkel!)?.hit).toBe(HitMode.IgnoreSubtree);
    expect(mock.getNodeVisual(fixedSkel!)?.shape?.kind).toBe(NodeShapeKind.RRect);
    expect(mock.getNodeVisual(fullSkel!)?.shape?.kind).toBe(NodeShapeKind.SelfBox);

    // Reactive updates
    gapSig(20);
    colsSig(4);
    skelColor(color4f('#1f2128'));
    flushAll();

    expect((mock.getNodeStyle(colNode) as TaffyStyleFull).gap.height).toEqual(
      t.LengthPercentage.length(20),
    );
    expect((mock.getNodeStyle(gridNode!) as TaffyStyleFull).gridTemplateColumns).toHaveLength(4);

    app.unmount();
    flushDeferredDisposals();
    assertZeroLeaks(mock);
  });

  test('Text wraps LimText with 1.45 lineHeight ratio and zero leaks with/without __lim_text', () => {
    const { mock, root } = setupMockCore();

    const boundSpecs: ParagraphSpec[] = [];
    const updatedSpecs: ParagraphSpec[] = [];
    const destroyedIds: number[] = [];
    let nextParagraphId = 1;

    g.__lim_text = {
      bindParagraph(_node, spec) {
        const id = nextParagraphId++;
        boundSpecs.push(spec);
        const picture = mock.core.skia.recordPicture([]) as unknown as ReactivePictureHandle;
        return { id, picture, width: 100, height: 20 };
      },
      updateParagraph(_id, _node, spec) {
        updatedSpecs.push(spec);
        const picture = mock.core.skia.recordPicture([]) as unknown as ReactivePictureHandle;
        return { picture, width: 120, height: 20 };
      },
      destroyParagraph(id) {
        destroyedIds.push(id);
      },
    };

    const label = signal('我的');
    const alignSig = signal<'left' | 'center' | 'right'>('center');

    const app = mountLimApp(
      (s) =>
        Text(s, {
          text: label,
          color: color4f('#14161a'),
          align: alignSig,
        }),
      { viewport: 0, root },
    );

    expect(boundSpecs).toHaveLength(1);
    expect(boundSpecs[0]!.fontSize).toBe(14);
    expect(boundSpecs[0]!.weight).toBe(400);
    expect(boundSpecs[0]!.lineHeight).toBeCloseTo(1.45, 4);
    expect(boundSpecs[0]!.align).toBe(TextAlign.Center);

    batch(() => {
      label('离线缓存');
      alignSig('right');
    });
    expect(updatedSpecs).toHaveLength(1);
    expect(updatedSpecs[0]!.text).toBe('离线缓存');
    expect(updatedSpecs[0]!.align).toBe(TextAlign.Right);

    app.unmount();
    flushDeferredDisposals();
    expect(destroyedIds).toEqual([1]);
    assertZeroLeaks(mock);

    // Fallback mode without __lim_text
    g.__lim_text = undefined;
    const appFallback = mountLimApp(
      (s) => Text(s, { text: 'Fallback', color: color4f('#eeeeee'), fontSize: 16 }),
      { viewport: 0, root },
    );
    appFallback.unmount();
    flushDeferredDisposals();
    assertZeroLeaks(mock);
  });

  test('Image binds __lim_media_image, updates reactively, and releases picture before slots', () => {
    const { mock, root } = setupMockCore();

    const bound: Array<{
      id: number;
      key: string;
      role: MediaImageRole;
      opts?: MediaImageBindOptions | undefined;
    }> = [];
    const updated: Array<{
      id: number;
      key: string;
      role: MediaImageRole;
      opts?: MediaImageBindOptions | undefined;
    }> = [];
    const unbound: number[] = [];
    let nextId = 1;

    g.__lim_media_image = {
      bind(_node, assetKey, role, _imageSlot, _alphaSlot, opts) {
        const id = nextId++;
        bound.push({ id, key: assetKey, role, opts });
        const picture = mock.core.skia.recordPicture([]) as unknown as ReactivePictureHandle;
        return { id, picture };
      },
      update(id, assetKey, role, opts) {
        updated.push({ id, key: assetKey, role, opts });
        return true;
      },
      unbind(id) {
        unbound.push(id);
        return true;
      },
    };

    const keySig = signal('cover:bv1');
    const fitSig = signal<'cover' | 'contain'>('cover');
    const radiusSig = signal(16);

    const app = mountLimApp(
      (s) =>
        Image(s, {
          assetKey: keySig,
          role: fixed('cover'),
          width: fixed(320),
          height: fixed(180),
          radius: radiusSig,
          fit: fitSig,
          backdrop: fixed(color4f('#e9e9e2')),
        }),
      { viewport: 0, root },
    );

    expect(bound).toHaveLength(1);
    expect(bound[0]).toMatchObject({ id: 1, key: 'cover:bv1', role: 'cover' });
    expect(mock.core.engine.slotCount()).toBe(2);

    const imgNode = mock.core.engine.children(root)[0]!;
    const vis = mock.getNodeVisual(imgNode)!;
    expect(vis.shape?.kind).toBe(NodeShapeKind.RRect);
    expect(vis.clip).toBe(ClipScope.Content);
    expect(vis.hit).toBe(HitMode.IgnoreSubtree);
    expect(vis.underlay).toHaveLength(1);
    expect(vis.content).toHaveLength(1);
    expect(vis.content![0]!.op).toBe(DrawOpKind.Picture);

    batch(() => {
      keySig('cover:bv2');
      fitSig('contain');
      radiusSig(0);
    });

    expect(updated).toHaveLength(1);
    expect(updated[0]).toMatchObject({ id: 1, key: 'cover:bv2', role: 'cover' });
    expect(updated[0]!.opts?.fit).toBe('contain');
    expect(mock.getNodeVisual(imgNode)?.shape?.kind).toBe(NodeShapeKind.SelfBox);

    app.unmount();
    flushDeferredDisposals();
    expect(unbound).toEqual([1]);
    assertZeroLeaks(mock);

    // Safe backdrop-only render when __lim_media_image is absent
    g.__lim_media_image = undefined;
    const appNoMedia = mountLimApp(
      (s) =>
        Image(s, {
          assetKey: fixed('cover:missing'),
          width: fixed(120),
          height: fixed(80),
          radius: fixed(12),
          backdrop: fixed(color4f('#e9e9e2')),
        }),
      { viewport: 0, root },
    );
    const fallbackNode = mock.core.engine.children(root)[0]!;
    expect(mock.getNodeVisual(fallbackNode)?.underlay).toHaveLength(1);
    expect(mock.getNodeVisual(fallbackNode)?.content).toBeUndefined();
    appNoMedia.unmount();
    flushDeferredDisposals();
    assertZeroLeaks(mock);
  });

  test('Avatar renders profile and initial/creator variants with zero leaked resources', () => {
    const { mock, root } = setupMockCore();

    const boundAssets: string[] = [];
    const unboundIds: number[] = [];
    let nextId = 1;
    g.__lim_media_image = {
      bind(_node, key) {
        const id = nextId++;
        boundAssets.push(key);
        const picture = mock.core.skia.recordPicture([]) as unknown as ReactivePictureHandle;
        return { id, picture };
      },
      update() {
        return true;
      },
      unbind(id) {
        unboundIds.push(id);
        return true;
      },
    };

    const paletteSig = signal<ThemePalette>(LIGHT_PALETTE);
    const variantSig = signal<'profile' | 'initial' | 'creator'>('profile');
    const assetSig = signal<string | undefined>('avatar:user1');
    const nameSig = signal<string | undefined>('Miao');

    const app = mountLimApp(
      (s) =>
        Avatar(s, {
          size: fixed(64),
          assetKey: assetSig,
          variant: variantSig,
          name: nameSig,
          palette: paletteSig,
        }),
      { viewport: 0, root },
    );

    const avatarNode = mock.core.engine.children(root)[0]!;
    // Profile variant: surface bg, NO outer border overlay.
    expect(mock.getNodeVisual(avatarNode)?.overlay).toBeUndefined();
    expect(boundAssets).toEqual(['avatar:user1']);

    // Switch to initial variant + dark palette -> gains 1dp outer stroke in palette.line.
    variantSig('initial');
    paletteSig(DARK_PALETTE);
    flushAll();
    expect(mock.getNodeVisual(avatarNode)?.overlay).toHaveLength(1);

    // Clearing assetKey unmounts the Image overlay and frees its binding & slots.
    assetSig('');
    flushAll();
    expect(unboundIds).toEqual([1]);
    expect(mock.core.engine.slotCount()).toBe(0);

    // Creator with empty name switches fallback to login icon.
    variantSig('creator');
    nameSig('');
    flushAll();

    app.unmount();
    flushDeferredDisposals();
    assertZeroLeaks(mock);
  });

  test('ScrollView configures vertical/horizontal flexShrink:0 content and destroys scroll controller cleanly', () => {
    const { mock, root } = setupMockCore();
    const t = mock.core.taffy;

    const createdConfigs: ScrollCreateConfig[] = [];
    const destroyedIds: number[] = [];
    let nextId = 1;

    g.__lim_scroll = {
      create(_slot, cfg) {
        const id = nextId++;
        if (cfg) createdConfigs.push(cfg);
        return id;
      },
      setBounds() {},
      scrollTo() {},
      animateTo() {},
      cancel() {},
      offset() {
        return [0, 0];
      },
      destroy(id) {
        destroyedIds.push(id);
      },
    };

    const capturedCtrls: ScrollControllerHandle[] = [];

    const app = mountLimApp(
      (s) =>
        Column(
          s,
          { width: 400, height: 600 },
          ScrollView(
            s,
            {
              axes: 'vertical',
              width: fixed('100%'),
              height: fixed(500),
              initialOffset: [0, 40],
              onScrollController: (c) => capturedCtrls.push(c),
            },
            Skeleton(s, {
              width: fixed('100%'),
              height: fixed(1200),
              color: fixed(color4f('#e9e9e2')),
            }),
          ),
          ScrollView(
            s,
            {
              axes: 'horizontal',
              width: fixed('100%'),
              height: fixed(80),
              onScrollController: (c) => capturedCtrls.push(c),
            },
            Skeleton(s, { width: fixed(600), height: fixed(60), color: fixed(color4f('#e9e9e2')) }),
          ),
        ),
      { viewport: 0, root },
    );

    const wrapper = mock.core.engine.children(root)[0]!;
    const [vScroll, hScroll] = mock.core.engine.children(wrapper);
    expect(createdConfigs).toHaveLength(2);
    expect(createdConfigs[0]).toMatchObject({ axes: 'vertical', autoBounds: true, node: vScroll });
    expect(createdConfigs[1]).toMatchObject({
      axes: 'horizontal',
      autoBounds: true,
      node: hScroll,
    });
    expect(capturedCtrls).toHaveLength(2);

    // Outer scroll nodes own scroll slot + ClipScope.Children + HitMode.Auto.
    expect(mock.getNodeVisual(vScroll!)?.clip).toBe(ClipScope.Children);
    expect(mock.getNodeVisual(vScroll!)?.hit).toBe(HitMode.Auto);
    expect(mock.getNodeVisual(vScroll!)?.scroll).toBeDefined();

    // Inner content nodes MUST have flexShrink: 0 so Taffy never compresses overflowing content.
    const vContent = mock.core.engine.children(vScroll!)[0]!;
    const vContentStyle = mock.getNodeStyle(vContent) as TaffyStyleFull;
    expect(vContentStyle.flexDirection).toBe(t.FlexDirection.Column);
    expect(vContentStyle.flexShrink).toBe(0);
    expect(vContentStyle.size.width).toEqual(t.Dimension.percent(1));
    expect(vContentStyle.size.height).toEqual(t.Dimension.auto());

    const hContent = mock.core.engine.children(hScroll!)[0]!;
    const hContentStyle = mock.getNodeStyle(hContent) as TaffyStyleFull;
    expect(hContentStyle.flexDirection).toBe(t.FlexDirection.Row);
    expect(hContentStyle.flexShrink).toBe(0);
    expect(hContentStyle.alignItems).toBe(t.AlignItems.FlexStart);
    expect(hContentStyle.size.width).toEqual(t.Dimension.auto());
    expect(hContentStyle.minSize.width).toEqual(t.Dimension.percent(1));

    app.unmount();
    flushDeferredDisposals();
    expect(destroyedIds).toEqual([2, 1]);
    assertZeroLeaks(mock);
  });

  test('GlassSurface supports liquid, performance, blur, tint modes and enforces destroyReactive -> destroyEffects -> destroySlot order', () => {
    const { mock, root } = setupMockCore();

    const disposalOrder: string[] = [];
    let liveEffects = 0;
    let nextEffId = 1;
    const boundModes: string[] = [];

    mock.setOnDestroyReactiveHook(() => {
      disposalOrder.push('destroyReactive');
    });

    const originalDestroySlot = mock.core.engine.destroySlot.bind(mock.core.engine);
    mock.core.engine.destroySlot = <K extends SlotKindValue>(slot: SlotHandle<K>) => {
      disposalOrder.push('destroySlot');
      originalDestroySlot(slot);
    };

    const bindTrackedFilter = (
      kind: 'device' | 'logical',
      spec: GlassBackdropSpec,
      slots: GlassBackdropSlots,
    ): ReactiveImageFilterHandle => {
      boundModes.push(`${kind}:${spec.tier}:${spec.material}:${spec.dpr ?? 1}`);
      // Reference a slot inside a mock matrixTransform blur filter so strict mock enforces
      // `destroyReactive` strictly BEFORE `destroySlot`!
      const eff = mock.core.skia.compileRuntimeShader('half4 main(float2 p) { return half4(1); }');
      const filter = mock.core.skia.bindBackdropFilter({
        kind: 'runtimeShader',
        effect: eff,
        sampleRadius: 4,
        childShaderName: 'u_bg',
        uniforms: {
          u_viewport: slots.viewportMeta,
          u_track: slots.trackGeom,
          u_optics_a: slots.opticsA,
          u_optics_b: slots.opticsB,
          u_lift: slots.lensLift,
        },
      });
      // Track effect cleanup when filter is destroyed.
      const prevDestroy = mock.core.skia.destroyReactive.bind(mock.core.skia);
      const handleMap = g as unknown as { __effByFilter?: Map<object, typeof eff> };
      handleMap.__effByFilter ??= new Map();
      handleMap.__effByFilter.set(filter, eff);
      if (!(mock.core.skia as unknown as { __wrapped?: boolean }).__wrapped) {
        (mock.core.skia as unknown as { __wrapped?: boolean }).__wrapped = true;
        mock.core.skia.destroyReactive = (h) => {
          prevDestroy(h);
          const paired = handleMap.__effByFilter?.get(h);
          if (paired) {
            handleMap.__effByFilter?.delete(h);
            mock.core.skia.destroyRuntimeEffect(paired);
          }
        };
      }
      return filter;
    };

    g.__lim_liquid_glass = {
      GLASS_SHADOW_PAD: 24,
      compileEffects() {
        liveEffects++;
        return nextEffId++;
      },
      destroyEffects() {
        liveEffects--;
        disposalOrder.push('destroyEffects');
      },
      bindBackdrop(_id, spec, slots) {
        return bindTrackedFilter('logical', spec, slots);
      },
      bindDeviceBackdrop(_id, spec, slots) {
        return bindTrackedFilter('device', spec, slots);
      },
      bindShadow() {
        throw new Error('not used');
      },
    };

    const modeSig = signal<GlassSurfaceMode>('liquid');
    const lightSig = signal(false);
    const dprSig = signal(2.0);

    const app = mountLimApp(
      (s) =>
        GlassSurface(
          s,
          {
            mode: modeSig,
            material: fixed('clear'),
            width: fixed(240),
            height: fixed(60),
            radius: fixed(30),
            light: lightSig,
            dpr: dprSig,
          },
          Text(s, { text: 'Nav', color: color4f('#ffffff') }),
        ),
      { viewport: 0, root },
    );

    const surfaceNode = mock.core.engine.children(root)[0]!;
    const surfaceChildren = mock.core.engine.children(surfaceNode);
    const [plateNode, shadowNode] = surfaceChildren as [typeof surfaceNode, typeof surfaceNode];
    expect(surfaceChildren).toHaveLength(3);
    expect(mock.getNodeVisual(shadowNode)?.clip).toBe(ClipScope.None);

    // Liquid quality mode uses bindDeviceBackdrop + physical pixel transform (1 / dpr).
    expect(boundModes).toEqual(['device:ultra:clear:2']);
    expect(mock.getNodeVisual(plateNode)?.transform).toEqual([0.5, 0, 0, 0, 0.5, 0, 0, 0, 1]);
    expect(mock.getNodeVisual(plateNode)?.underlay?.[0]?.op).toBe(DrawOpKind.Backdrop);
    expect(liveEffects).toBe(1);
    expect(mock.core.engine.slotCount()).toBeGreaterThanOrEqual(10);

    // Switch to performance mode -> bindBackdrop with tier 'balanced', logical 1x transform.
    modeSig('performance');
    flushAll();
    expect(boundModes).toContain('logical:balanced:clear:2');
    expect(mock.getNodeVisual(plateNode)?.transform).toBeUndefined();

    // Switch to blur mode -> uses createBackdropFilter Gaussian blur + ~32% dark tint.
    modeSig('blur');
    flushAll();
    expect(mock.getNodeVisual(plateNode)?.underlay?.[0]?.op).toBe(DrawOpKind.Backdrop);

    // Switch to tint mode -> no backdrop filter, ~67% dark tint.
    modeSig('tint');
    flushAll();
    expect(mock.getNodeVisual(plateNode)?.underlay).toBeUndefined();

    // Switch back to liquid before unmount to assert full ordered disposal!
    modeSig('liquid');
    flushAll();
    disposalOrder.length = 0;

    app.unmount();
    flushDeferredDisposals();

    expect(liveEffects).toBe(0);
    assertZeroLeaks(mock);

    const firstReactive = disposalOrder.indexOf('destroyReactive');
    const firstEffects = disposalOrder.indexOf('destroyEffects');
    const firstSlot = disposalOrder.indexOf('destroySlot');
    expect(firstReactive).toBeGreaterThanOrEqual(0);
    expect(firstEffects).toBeGreaterThan(firstReactive);
    expect(firstSlot).toBeGreaterThan(firstEffects);

    // Also test createGlassEffects graceful null fallback when __lim_liquid_glass is missing.
    g.__lim_liquid_glass = undefined;
    const emptyScope = createScope();
    const emptyFx = createGlassEffects(emptyScope);
    expect(emptyFx.id).toBeNull();
    emptyFx.dispose();
    emptyScope.dispose();
  });

  test('SelfRRect shapes need no measurement and only the two bottom badge wrappers measure collision', () => {
    const { mock, root } = setupMockCore();
    const interactions = createAppInteractions();
    const paletteSig = signal<ThemePalette>(LIGHT_PALETTE);
    const reducedSig = signal(false);
    const cardRadius = signal(20);
    const contextAnchors: Array<{ x: number; y: number; width: number; height: number }> = [];

    const app = mountLimApp(
      (s) =>
        Column(
          s,
          { gap: 12 },
          Button(s, {
            variant: 'primary',
            label: '立即登录',
            palette: paletteSig,
            interactions: interactions.registry,
            reduced: reducedSig,
            onClick: () => {},
          }),
          Button(s, {
            variant: 'secondary',
            label: '设置',
            radius: 12,
            palette: paletteSig,
            interactions: interactions.registry,
            reduced: reducedSig,
            onClick: () => {},
          }),
          Button(s, {
            variant: 'ghost',
            label: '更多',
            palette: paletteSig,
            interactions: interactions.registry,
            reduced: reducedSig,
            onClick: () => {},
          }),
          Card(s, {
            palette: paletteSig,
            radius: cardRadius,
            outlined: true,
          }),
          VideoCard(s, {
            width: () => 240,
            coverAsset: () => 'cover:1',
            title: () => '测试视频',
            author: () => '测试UP主',
            playCount: () => 12345,
            duration: () => 185,
            badgeText: () => '合集',
            palette: paletteSig,
            interactions: interactions.registry,
            reduced: reducedSig,
            onClick: () => {},
            onContextMenu: (anchor) => contextAnchors.push(anchor),
          }),
        ),
      { viewport: 0, root },
    );

    expect(observedLayoutCount()).toBe(2);

    const col = mock.core.engine.children(root)[0]!;
    const [primaryBtn, secondaryBtn, ghostBtn, cardNode, videoCardNode] =
      mock.core.engine.children(col);

    expect(mock.getNodeVisual(primaryBtn!)?.shape).toEqual({
      kind: NodeShapeKind.SelfRRect,
      radius: 9999,
    });
    expect(mock.getNodeVisual(secondaryBtn!)?.shape).toEqual({
      kind: NodeShapeKind.SelfRRect,
      radius: 12,
    });
    expect(mock.getNodeVisual(ghostBtn!)?.shape).toEqual({
      kind: NodeShapeKind.SelfBox,
    });

    const cardVis = mock.getNodeVisual(cardNode!)!;
    expect(cardVis.shape).toEqual({ kind: NodeShapeKind.SelfRRect, radius: 20 });
    expect(cardVis.underlay?.[1]).toMatchObject({
      op: 'shape',
      geometry: { kind: NodeShapeKind.SelfRRect, radius: 20, inset: 0.5 },
    });

    // Card radius = 0 uses SelfBox body + SelfRRect(radius: 0, inset: 0.5) stroke
    cardRadius(0);
    flushAll();
    const zeroCardVis = mock.getNodeVisual(cardNode!)!;
    expect(zeroCardVis.shape).toEqual({ kind: NodeShapeKind.SelfBox });
    expect(zeroCardVis.underlay?.[1]).toMatchObject({
      op: 'shape',
      geometry: { kind: NodeShapeKind.SelfRRect, radius: 0, inset: 0.5 },
    });

    // VideoCard cover badges (inside CoverOverlayDecor) all use SelfRRect(6) with zero observeNodeLayout
    const coverContainer = mock.core.engine.children(videoCardNode!)[0]!;
    const collectSubtree = (node: typeof coverContainer): Array<typeof coverContainer> => {
      const out: Array<typeof coverContainer> = [node];
      for (const child of mock.core.engine.children(node)) {
        out.push(...collectSubtree(child));
      }
      return out;
    };
    const badgeNodes = collectSubtree(coverContainer).filter((n) => {
      const s = mock.getNodeVisual(n)?.shape;
      return s?.kind === NodeShapeKind.SelfRRect && 'radius' in s && s.radius === 6;
    });
    expect(badgeNodes).toHaveLength(3);
    const [left, right] = badgeNodes.slice(1).map((n) => mock.core.engine.parent(n)!);
    const engine = mock.core.engine;
    const originalLayout = engine.layout.bind(engine);
    const observed = new Set<typeof coverContainer>();
    let badgeWidth = 130;
    engine.layout = (node) => {
      observed.add(node);
      return { ...originalLayout(node), width: badgeWidth };
    };
    syncObservedLayouts(0, true);
    expect(observed).toEqual(new Set([left!, right!]));
    expect(mock.getNodeVisual(left!)?.layer?.opacity).toBe(0);
    expect(mock.getNodeVisual(right!)?.layer).toBeUndefined();
    observed.clear();
    badgeWidth = 90;
    syncObservedLayouts(0, true);
    expect(observed).toEqual(new Set([left!, right!]));
    expect(mock.getNodeVisual(left!)?.layer).toBeUndefined();
    engine.layout = originalLayout;

    // VideoCard context menu resolves anchor via shared measureAnchorRect
    expect(
      interactions.bridge.dispatchNodeClick(videoCardNode!, {
        pointerId: 1,
        device: 'mouse',
        phase: 'up',
        viewportPos: [120, 80],
        downPos: [120, 80],
        localPos: [10, 10],
        timestampSecs: 1,
        shift: false,
        secondary: true,
      }),
    ).toBe(true);
    expect(contextAnchors).toHaveLength(1);
    expect(contextAnchors[0]).toEqual({ x: 0, y: 0, width: 100, height: 100 });

    app.unmount();
    flushDeferredDisposals();
    expect(observedLayoutCount()).toBe(0);
    assertZeroLeaks(mock);
  });

  test('Image forwards mediaInstanceKey cleanly and pure-TS bindCoverDecorSpec tracks reactive CoverOverlayDecorSpec', () => {
    const { mock, root } = setupMockCore();
    clearCoverDecorRegistry();

    const boundOpts: Array<MediaImageBindOptions | undefined> = [];
    const updatedOpts: Array<MediaImageBindOptions | undefined> = [];
    let nextId = 1;

    g.__lim_media_image = {
      bind(_node, _key, _role, _img, _alpha, opts) {
        const id = nextId++;
        boundOpts.push(opts);
        const picture = mock.core.skia.recordPicture([]) as unknown as ReactivePictureHandle;
        return { id, picture };
      },
      update(_id, _key, _role, opts) {
        updatedOpts.push(opts);
        return true;
      },
      unbind() {
        return true;
      },
    };

    const decorSig = signal<MediaCoverDecorSpec | null>({
      leftText: '1.2万',
      leftIcon: 'play',
      rightText: '04:20',
      progress: 0.5,
      progressColor: color4f('#181a1f'),
      borderColor: color4f('#0f172a', 20 / 255),
    });
    const instKeySig = signal<string | undefined>('home:row0:col1');

    const app = mountLimApp(
      (s) => {
        bindCoverDecorSpec(
          s,
          () => [instKeySig(), 'BV1xx411c7mD', 'cover:bv42'],
          () => decorSig(),
          () => ({ width: 173, height: 97, radius: 16 }),
        );
        return Image(s, {
          assetKey: fixed('cover:bv42'),
          role: fixed('cover'),
          width: fixed(173),
          height: fixed(97),
          radius: fixed(16),
          mediaKey: fixed('BV1xx411c7mD'),
          mediaTitle: fixed('测试标题'),
          mediaInstanceKey: instKeySig,
        });
      },
      { viewport: 0, root },
    );

    expect(boundOpts).toHaveLength(1);
    expect(boundOpts[0]?.mediaInstanceKey).toBe('home:row0:col1');
    expect(lookupCoverDecorEntry(['home:row0:col1'])?.spec).toMatchObject({
      leftText: '1.2万',
      leftIcon: 'play',
      rightText: '04:20',
      progress: 0.5,
    });
    // Image itself NEVER draws coverDecor statically (only the single native Picture op).
    const imgNode = mock.core.engine.children(root)[0]!;
    expect(mock.getNodeVisual(imgNode)?.content).toHaveLength(1);
    expect(mock.getNodeVisual(imgNode)?.overlay).toBeUndefined();

    // Updating instance key forwards through Image update while pure-TS decor updates in registry.
    batch(() => {
      decorSig({
        leftText: '1.2万',
        leftIcon: 'play',
        rightText: '04:20',
        progress: 0.75,
        progressColor: color4f('#edeef0'),
      });
      instKeySig('home:row0:col2');
    });
    expect(updatedOpts).toHaveLength(1);
    expect(updatedOpts[0]?.mediaInstanceKey).toBe('home:row0:col2');
    expect(lookupCoverDecorEntry(['home:row0:col2'])?.spec.progress).toBe(0.75);

    // Clearing decor removes entry from pure-TS registry cleanly.
    decorSig(null);
    flushAll();
    expect(lookupCoverDecorEntry(['home:row0:col2', 'BV1xx411c7mD', 'cover:bv42'])).toBeNull();

    app.unmount();
    flushDeferredDisposals();
    clearCoverDecorRegistry();
    assertZeroLeaks(mock);
  });

  test('VideoCard matches 0.4.0 compact row pitch and registers pure-TS coverDecor + mediaInstanceKey, and CoverCard forwards mediaKey & pure-TS coverDecor', () => {
    const { mock, root } = setupMockCore();
    clearCoverDecorRegistry();
    const interactions = createAppInteractions();

    // 390x844 mobile 2-col cardWidth = 173, rowGap = 20 -> row pitch ~165-167dp (down from 189dp)
    const mobileCardH = computeVideoCardHeight(173);
    expect(mobileCardH).toBeCloseTo(173 * (9 / 16) + 50, 4);
    expect(mobileCardH + 20).toBeGreaterThanOrEqual(165);
    expect(mobileCardH + 20).toBeLessThanOrEqual(169);
    expect(computeVideoCardHeight(173, { hasEditorialNote: true })).toBeCloseTo(
      mobileCardH + 32,
      4,
    );

    const bound: Array<{ key: string; opts?: MediaImageBindOptions | undefined }> = [];
    let nextId = 1;
    g.__lim_media_image = {
      bind(_node, assetKey, _role, _img, _alpha, opts) {
        const id = nextId++;
        bound.push({ key: assetKey, opts });
        const picture = mock.core.skia.recordPicture([]) as unknown as ReactivePictureHandle;
        return { id, picture };
      },
      update() {
        return true;
      },
      unbind() {
        return true;
      },
    };

    const app = mountLimApp(
      (s) =>
        Column(
          s,
          { gap: 12 },
          VideoCard(s, {
            width: () => 173,
            coverAsset: () => 'cover:v1',
            title: () => '测试视频',
            author: () => '测试UP主',
            mediaKey: () => 'BV1test0001',
            mediaInstanceKey: () => 'feed:0',
            playCount: () => 25000,
            duration: () => 245,
            badgeText: () => '热门',
            progress: () => 0.35,
            palette: () => LIGHT_PALETTE,
            interactions: interactions.registry,
            reduced: () => false,
            onClick: () => {},
          }),
          CoverCard(s, {
            width: () => 200,
            coverAsset: () => 'cover:c1',
            title: () => '继续观看',
            mediaKey: () => 'BV1recent01',
            mediaTitle: () => '继续观看封面',
            mediaInstanceKey: () => 'me:recent:0',
            progress: () => 0.6,
            palette: () => DARK_PALETTE,
            interactions: interactions.registry,
            reduced: () => false,
            onClick: () => {},
          }),
        ),
      { viewport: 0, root },
    );

    expect(bound).toHaveLength(2);
    expect(bound[0]?.opts).toMatchObject({
      mediaKey: 'BV1test0001',
      mediaTitle: '测试视频',
      mediaInstanceKey: 'feed:0',
    });
    expect(lookupCoverDecorEntry(['feed:0', 'BV1test0001', 'cover:v1'])?.spec).toMatchObject({
      leftText: '2.5万',
      leftIcon: 'play',
      rightText: '04:05',
      topLeftText: '热门',
      progress: 0.35,
      progressColor: color4f(LIGHT_PALETTE.accent),
      borderColor: color4f('#0f172a', 20 / 255),
    });
    expect(bound[1]?.opts).toMatchObject({
      mediaKey: 'BV1recent01',
      mediaTitle: '继续观看封面',
      mediaInstanceKey: 'me:recent:0',
    });
    expect(lookupCoverDecorEntry(['me:recent:0', 'BV1recent01', 'cover:c1'])?.spec).toMatchObject({
      progress: 0.6,
      progressColor: color4f('#ffffff'),
      progressHeight: 2,
      progressInsetX: 10,
      progressBottom: 4,
      progressRadius: 1,
      borderColor: color4f('#ffffff', 20 / 255),
    });

    app.unmount();
    flushDeferredDisposals();
    clearCoverDecorRegistry();
    assertZeroLeaks(mock);
  });

  test('window contract helpers and computeLocalStageSafeArea sanitize and clamp accurately', () => {
    expect(resolveWindowSafeInsets(null)).toEqual({ top: 0, right: 0, bottom: 0, left: 0 });
    expect(
      resolveWindowSafeInsets({
        top: 44,
        bottom: -5,
        safeLeft: 12,
        safeRight: Number.NaN,
      }),
    ).toEqual({ top: 44, right: 0, bottom: 0, left: 12 });
    expect(
      resolveWindowSafeInsets({
        safeInsets: { top: 24, right: 8, bottom: 34, left: 8 },
        top: 99,
      }),
    ).toEqual({ top: 24, right: 8, bottom: 34, left: 8 });

    expect(resolveWindowGlassMode({ glassMode: 'liquid', gpu: false })).toBe('liquid');
    expect(resolveWindowGlassMode({ glassMode: 'liquidPerformance', gpu: true })).toBe(
      'performance',
    );
    expect(resolveWindowGlassMode({ glassMode: 'blur', gpu: true })).toBe('blur');
    expect(resolveWindowGlassMode({ glassMode: 'tint', gpu: true })).toBe('tint');
    expect(resolveWindowGlassMode({ glassMode: 'auto', gpu: true })).toBe('liquid');
    expect(resolveWindowGlassMode({ glassMode: 'auto', gpu: false }, 100_000)).toBe('blur');
    expect(resolveWindowGlassMode({ glassMode: 'auto', gpu: false }, 250_000)).toBe('tint');

    // Fullscreen stage inherits full window safe insets
    expect(
      computeLocalStageSafeArea({ x: 0, y: 0, width: 844, height: 390 }, 844, 390, {
        top: 12,
        right: 44,
        bottom: 21,
        left: 44,
      }),
    ).toEqual({ top: 12, right: 44, bottom: 21, left: 44 });

    // Top-docked phone portrait stage overlaps top/left/right safe insets, zero bottom overlap
    expect(
      computeLocalStageSafeArea({ x: 0, y: 0, width: 390, height: 264 }, 390, 844, {
        top: 44,
        right: 0,
        bottom: 34,
        left: 0,
      }),
    ).toEqual({ top: 44, right: 0, bottom: 0, left: 0 });

    // Embedded wide-screen stage inset inside safe margins has zero local safe insets
    expect(
      computeLocalStageSafeArea({ x: 84, y: 40, width: 720, height: 405 }, 1280, 800, {
        top: 24,
        right: 16,
        bottom: 24,
        left: 16,
      }),
    ).toEqual({ top: 0, right: 0, bottom: 0, left: 0 });

    // Non-finite / negative values clamp safely
    expect(
      computeLocalStageSafeArea({ x: Number.NaN, y: -10, width: 100, height: 50 }, 100, 50, {
        top: 80,
        right: -10,
        bottom: Number.POSITIVE_INFINITY,
        left: 120,
      }),
    ).toEqual({ top: 50, right: 0, bottom: 0, left: 100 });
  });

  test('c2_06: CoverCard unifies progressTrackColor (default 0.34 white) across static progress track and coverDecor', () => {
    const { mock, root } = setupMockCore();
    const interactions = createAppInteractions();
    const boundOpts: Array<MediaImageBindOptions | undefined> = [];
    let nextId = 1;

    g.__lim_media_image = {
      bind(_node, _key, _role, _img, _alpha, opts) {
        boundOpts.push(opts);
        const picture = mock.core.skia.recordPicture([]) as unknown as ReactivePictureHandle;
        return { id: nextId++, picture };
      },
      update() {
        return true;
      },
      unbind() {
        return true;
      },
    };

    const app = mountLimApp(
      (s) =>
        CoverCard(s, {
          width: () => 200,
          coverAsset: () => 'cover:recent-1',
          title: () => '最近观看卡片',
          mediaKey: () => 'BV1recent99',
          progress: () => 0.5,
          palette: () => LIGHT_PALETTE,
          interactions: interactions.registry,
          reduced: () => false,
          onClick: () => {},
        }),
      { viewport: 0, root },
    );

    const expectedTrack = color4f('#ffffff', 110 / 255);
    expect(
      lookupCoverDecorEntry(['BV1recent99', 'cover:recent-1'])?.spec.progressTrackColor,
    ).toEqual(expectedTrack);

    const cardNode = mock.core.engine.children(root)[0]!;
    const coverContainer = mock.core.engine.children(cardNode)[0]!;
    const findTrackOp = (node: typeof coverContainer) => {
      const stack = [node];
      while (stack.length > 0) {
        const cur = stack.pop()!;
        const op = mock.getNodeVisual(cur)?.content?.[0];
        if (op?.op === 'shape' && 'paint' in op && op.paint && 'color' in op.paint) {
          const st = mock.getNodeStyle(cur) as TaffyStyleFull | undefined;
          if (st?.size?.height && 'value' in st.size.height && st.size.height.value === 2) {
            return op;
          }
        }
        for (const c of mock.core.engine.children(cur)) stack.push(c);
      }
      return undefined;
    };
    expect(findTrackOp(coverContainer)).toMatchObject({
      op: 'shape',
      paint: { color: expectedTrack },
    });

    app.unmount();
    flushDeferredDisposals();

    // Custom progressTrackColor is forwarded identically to both pure-TS registry and static track.
    const customTrack = color4f('#123456', 0.5);
    const appCustom = mountLimApp(
      (s) =>
        CoverCard(s, {
          width: () => 200,
          coverAsset: () => 'cover:recent-2',
          title: () => '自定义进度底轨',
          mediaKey: () => 'BV1recent98',
          progress: () => 0.25,
          progressTrackColor: customTrack,
          palette: () => DARK_PALETTE,
          interactions: interactions.registry,
          reduced: () => false,
          onClick: () => {},
        }),
      { viewport: 0, root },
    );
    expect(
      lookupCoverDecorEntry(['BV1recent98', 'cover:recent-2'])?.spec.progressTrackColor,
    ).toEqual(customTrack);
    const customCard = mock.core.engine.children(root)[0]!;
    const customCover = mock.core.engine.children(customCard)[0]!;
    expect(findTrackOp(customCover)).toMatchObject({
      op: 'shape',
      paint: { color: customTrack },
    });

    appCustom.unmount();
    flushDeferredDisposals();
    clearCoverDecorRegistry();
    assertZeroLeaks(mock);
  });

  test('c2_10: RichText falls back to raw [doge] text when status is failed/pending and swaps to emote image on ready + bumpMediaImageStatusRevision with exact link UTF-16 hit offsets', () => {
    const { mock, root } = setupMockCore();
    const interactions = createAppInteractions();

    let emoteStatus: MediaImageStatus = 'failed';
    const activeEmotes = new Map<number, string>();
    let nextMediaId = 1;
    g.__lim_media_image = {
      bind(_node, assetKey, role) {
        const id = nextMediaId++;
        if (role === 'emote') activeEmotes.set(id, assetKey);
        const picture = mock.core.skia.recordPicture([]) as unknown as ReactivePictureHandle;
        return { id, picture };
      },
      update(id, assetKey, role) {
        if (role === 'emote') activeEmotes.set(id, assetKey);
        return true;
      },
      unbind(id) {
        activeEmotes.delete(id);
        return true;
      },
      status(assetKey) {
        return assetKey === 'm:emote-doge' ? emoteStatus : 'ready';
      },
    };

    const paragraphSpecs = new Map<number, ParagraphSpec>();
    let nextParaId = 1;
    g.__lim_text = {
      bindParagraph(_node, spec) {
        const id = nextParaId++;
        paragraphSpecs.set(id, spec);
        const picture = mock.core.skia.recordPicture([]) as unknown as ReactivePictureHandle;
        return { id, picture, width: 200, height: 22 };
      },
      updateParagraph(id, _node, spec) {
        paragraphSpecs.set(id, spec);
        const picture = mock.core.skia.recordPicture([]) as unknown as ReactivePictureHandle;
        return { picture, width: 200, height: 22 };
      },
      destroyParagraph(id) {
        paragraphSpecs.delete(id);
      },
      placeholderRects(id) {
        const spec = paragraphSpecs.get(id);
        const count = (spec?.runs ?? []).filter((r) => r.kind === 'placeholder').length;
        return Array.from({ length: count }, (_, i) => [28 + i * 24, 2, 48 + i * 24, 22] as const);
      },
      hitTestPosition(_id, x, _y) {
        // Encode UTF-16 offset directly in x for deterministic hit-testing.
        return { offset: Math.round(x), affinity: TextAffinity.Downstream };
      },
    };

    const clickedLinks: RichLinkTarget[] = [];
    const app = mountLimApp(
      (s) =>
        RichText(s, {
          text: '前文[doge]后文 BV1xx411c7mD',
          emotes: [{ text: '[doge]', assetKey: 'm:emote-doge', size: 1 }],
          color: () => color4f(LIGHT_PALETTE.ink),
          linkColor: () => color4f('#43657d'),
          interactions: interactions.registry,
          onLinkClick: (target) => clickedLinks.push(target),
        }),
      { viewport: 0, root },
    );

    const wrapperNode = mock.core.engine.children(root)[0]!;
    const dispatchClickAtOffset = (utf16Offset: number): void => {
      interactions.bridge.dispatchNodeClick(wrapperNode, {
        pointerId: 1,
        device: 'mouse',
        phase: 'up',
        viewportPos: [utf16Offset, 10],
        downPos: [utf16Offset, 10],
        localPos: [utf16Offset, 10],
        timestampSecs: 1,
        shift: false,
        secondary: false,
      });
    };

    // 1. status = 'failed': raw [doge] text preserved, 0 placeholder runs, 0 emote images, link at offset 11..23.
    const failedSpec = paragraphSpecs.get(1)!;
    const failedPlaceholders = (failedSpec.runs ?? []).filter((r) => r.kind === 'placeholder');
    expect(failedPlaceholders).toHaveLength(0);
    expect(activeEmotes.size).toBe(0);
    const failedText = (failedSpec.runs ?? [])
      .filter((r) => r.kind === 'text')
      .map((r) => r.text)
      .join('');
    expect(failedText).toBe('前文[doge]后文 BV1xx411c7mD');

    dispatchClickAtOffset(11);
    expect(clickedLinks).toHaveLength(1);
    expect(clickedLinks[0]).toEqual({
      kind: 'video',
      videoId: 'BV1xx411c7mD',
      label: 'BV1xx411c7mD',
    });

    // 2. status = 'pending': still raw [doge] text, 0 placeholder runs, 0 emote images, link at offset 11..23.
    emoteStatus = 'pending';
    bumpMediaImageStatusRevision();
    flushAll();
    const pendingSpec = paragraphSpecs.get(1)!;
    expect((pendingSpec.runs ?? []).filter((r) => r.kind === 'placeholder')).toHaveLength(0);
    expect(activeEmotes.size).toBe(0);
    clickedLinks.length = 0;
    dispatchClickAtOffset(11);
    expect(clickedLinks).toHaveLength(1);

    // 3. status = 'ready' + bumpMediaImageStatusRevision(): swaps to 1 placeholder + 1 emote <Image>, no raw [doge], link at offset 6..18.
    emoteStatus = 'ready';
    bumpMediaImageStatusRevision();
    flushAll();
    const readySpec = paragraphSpecs.get(1)!;
    expect((readySpec.runs ?? []).filter((r) => r.kind === 'placeholder')).toHaveLength(1);
    const readyText = (readySpec.runs ?? [])
      .filter((r) => r.kind === 'text')
      .map((r) => r.text)
      .join('');
    expect(readyText).toBe('前文后文 BV1xx411c7mD');
    expect(readyText.includes('[doge]')).toBe(false);
    expect(Array.from(activeEmotes.values())).toEqual(['m:emote-doge']);

    clickedLinks.length = 0;
    dispatchClickAtOffset(6);
    expect(clickedLinks).toHaveLength(1);
    expect(clickedLinks[0]).toEqual({
      kind: 'video',
      videoId: 'BV1xx411c7mD',
      label: 'BV1xx411c7mD',
    });

    app.unmount();
    flushDeferredDisposals();
    expect(activeEmotes.size).toBe(0);
    assertZeroLeaks(mock);
  });

  test('GlassSurface clips the inset rim with the tint and samples before the shadow', () => {
    const { mock, root } = setupMockCore();

    let liveEffects = 0;
    let nextEffId = 1;
    const effByFilter = new Map<object, ReturnType<typeof mock.core.skia.compileRuntimeShader>>();
    const origDestroyReactive = mock.core.skia.destroyReactive.bind(mock.core.skia);
    mock.core.skia.destroyReactive = (h) => {
      origDestroyReactive(h);
      const eff = effByFilter.get(h);
      if (eff) {
        effByFilter.delete(h);
        mock.core.skia.destroyRuntimeEffect(eff);
      }
    };
    const makeFilter = (slots: GlassBackdropSlots): ReactiveImageFilterHandle => {
      const eff = mock.core.skia.compileRuntimeShader('half4 main(float2 p) { return half4(1); }');
      const filter = mock.core.skia.bindBackdropFilter({
        kind: 'runtimeShader',
        effect: eff,
        sampleRadius: 4,
        childShaderName: 'u_bg',
        uniforms: { u_viewport: slots.viewportMeta },
      });
      effByFilter.set(filter, eff);
      return filter;
    };
    g.__lim_liquid_glass = {
      GLASS_SHADOW_PAD: 24,
      compileEffects() {
        liveEffects++;
        return nextEffId++;
      },
      destroyEffects() {
        liveEffects--;
      },
      bindBackdrop: (_id, _spec, slots) => makeFilter(slots),
      bindDeviceBackdrop: (_id, _spec, slots) => makeFilter(slots),
      bindShadow() {
        throw new Error('unused');
      },
    };

    const parentScope = createScope();
    const translationSlot = createSlot(
      parentScope,
      SlotKind.Matrix,
      mock.core.skia.Matrix.identity(),
    );
    const shapeRectSlot = createSlot(parentScope, SlotKind.Vec4, [0, 0, 480, 104]);
    const opacitySlot = createSlot(parentScope, SlotKind.Scalar, 0.75);
    const toneSlot = createSlot(parentScope, SlotKind.Scalar, 0.4);

    // 1. Static branch
    const staticApp = mountLimApp(
      (s) =>
        GlassSurface(s, {
          mode: fixed('liquid'),
          width: fixed(240),
          height: fixed(60),
          radius: fixed(30),
          light: fixed(false),
          dpr: fixed(2),
        }),
      { viewport: 0, root },
    );
    flushAll();
    const staticContainer = mock.core.engine.children(root)[0]!;
    const staticChildren = mock.core.engine.children(staticContainer);
    expect(staticChildren).toHaveLength(2);
    const staticPlateVis = mock.getNodeVisual(staticChildren[0]!)!;
    expect(staticPlateVis.clip).toBe(ClipScope.Content);
    expect(staticPlateVis.hit).toBe(HitMode.IgnoreSubtree);
    expect(staticPlateVis.content).toHaveLength(2);
    expect(staticPlateVis.shape).toMatchObject({ rect: [0, 0, 480, 120], rx: 60, ry: 60 });
    expect(staticPlateVis.content![1]).toMatchObject({
      op: DrawOpKind.Shape,
      geometry: { kind: NodeShapeKind.RRect, rect: [1, 1, 479, 119], rx: 59, ry: 59 },
      paint: { style: PaintStyle.Stroke, strokeWidth: 2, color: [1, 1, 1, 110 / 255] },
    });
    staticApp.unmount();
    flushDeferredDisposals();

    // 2. Dynamic normal branch (with toneAlphaSlot -> toneRimPaint inside the plate)
    const dynNormalApp = mountLimApp(
      (s) =>
        GlassSurface(s, {
          mode: fixed('liquid'),
          width: fixed(240),
          height: fixed(52),
          radius: fixed(26),
          light: fixed(true),
          dpr: fixed(2),
          dynamic: {
            rimPlacement: 'inset',
            uniformOwner: 'self',
            groupOpacitySlot: null,
            translationSlot: translationSlot.handle,
            shapeRectSlot: shapeRectSlot.handle,
            toneAlphaSlot: toneSlot.handle,
            fromLight: fixed(false),
            toLight: fixed(true),
            envelopeWidth: fixed(300),
            envelopeHeight: fixed(60),
          },
        }),
      { viewport: 0, root },
    );
    flushAll();
    const dynNormalContainer = mock.core.engine.children(root)[0]!;
    const dynNormalChildren = mock.core.engine.children(dynNormalContainer);
    expect(dynNormalChildren).toHaveLength(2);
    const dynNormalPlateVis = mock.getNodeVisual(dynNormalChildren[0]!)!;
    expect(dynNormalPlateVis.clip).toBe(ClipScope.Content);
    expect(dynNormalPlateVis.hit).toBe(HitMode.IgnoreSubtree);
    expect(dynNormalPlateVis.shape).toEqual({
      kind: NodeShapeKind.SlotRRect,
      rect: shapeRectSlot.handle,
    });
    expect(dynNormalPlateVis.transform).toBe(translationSlot.handle);
    expect(dynNormalPlateVis.content).toHaveLength(2);
    expect(dynNormalPlateVis.content![1]).toMatchObject({
      op: DrawOpKind.Shape,
      geometry: { kind: NodeShapeKind.SlotRRect, rect: shapeRectSlot.handle, inset: 1 },
      paint: { __limBrand: 'ReactivePaintHandle' },
    });
    dynNormalApp.unmount();
    flushDeferredDisposals();

    // 3. Dynamic opacity branch (opacity and backdrop on one layer)
    const dynOpacityApp = mountLimApp(
      (s) =>
        GlassSurface(s, {
          mode: fixed('liquid'),
          width: fixed(52),
          height: fixed(52),
          radius: fixed(26),
          light: fixed(true),
          dpr: fixed(2),
          dynamic: {
            rimPlacement: 'inset',
            uniformOwner: 'self',
            translationSlot: translationSlot.handle,
            shapeRectSlot: shapeRectSlot.handle,
            groupOpacitySlot: opacitySlot.handle,
            toneAlphaSlot: toneSlot.handle,
            fromLight: fixed(false),
            toLight: fixed(true),
            envelopeWidth: fixed(52),
            envelopeHeight: fixed(52),
            rimWidthDp: 1.5,
          },
        }),
      { viewport: 0, root },
    );
    flushAll();
    const dynOpacityContainer = mock.core.engine.children(root)[0]!;
    const dynOpacityChildren = mock.core.engine.children(dynOpacityContainer);
    expect(dynOpacityChildren).toHaveLength(2);
    const outer = mock.getNodeVisual(dynOpacityChildren[0]!)!;
    expect(outer.clip).toBe(ClipScope.Children);
    expect(outer.transform).toBe(translationSlot.handle);
    const inner = mock.getNodeVisual(mock.core.engine.children(dynOpacityChildren[0]!)[0]!)!;
    expect(inner.clip).toBe(ClipScope.Content);
    expect(inner.hit).toBe(HitMode.IgnoreSubtree);
    expect(inner.shape).toEqual({ kind: NodeShapeKind.SlotRRect, rect: shapeRectSlot.handle });
    expect(inner.layer?.opacity).toBe(opacitySlot.handle);
    expect(inner.layer?.backdrop).toBeDefined();
    expect(inner.content).toHaveLength(2);
    expect(inner.content![1]).toMatchObject({
      geometry: { kind: NodeShapeKind.SlotRRect, rect: shapeRectSlot.handle, inset: 1 },
      paint: { __limBrand: 'ReactivePaintHandle' },
    });
    dynOpacityApp.unmount();
    flushDeferredDisposals();

    expect(liveEffects).toBe(0);
    parentScope.dispose();
    assertZeroLeaks(mock);
  });
});
