import { afterEach, describe, expect, test } from 'bun:test';
import { ClipScope, HitMode, NodeShapeKind, SlotKind } from '@lim/ui-core';
import type {
  DrawOp,
  LimCoreGlobal,
  NodeHandle,
  PaintSpec,
  ReactivePictureHandle,
  ShapeDrawOp,
  SlotHandle,
  TaffyStyleFull,
} from '@lim/ui-core';
import {
  batch,
  createScope,
  fixed,
  flushAll,
  flushDeferredDisposals,
  mountLimApp,
  signal,
} from '@lim/signals-runtime';
import { A11yRole, resetA11yRegistry } from '@lim/signals-widgets';
import type {
  LimA11yGlobal,
  LimA11yNodeSpec,
  LimTextGlobal,
  ParagraphSpec,
  StandardInteractionBridge,
} from '@lim/signals-widgets';
import { createStrictMockLimCore } from '../../lim/bindings/js/signals-runtime/tests/mockLimCore';
import { createAppInteractions } from '../native/interactions';
import { observedLayoutCount, syncObservedLayouts } from '../native/layoutMeasure';
import {
  clearMotionSettledListeners,
  dispatchMotionSettledEvents,
  resetMockTweens,
  stepMockTweens,
  type ElasticCreateParams,
  type LimMotionGlobal,
  type SpringCreateParams,
} from '../native/motion';
import { DARK_PALETTE, LIGHT_PALETTE, color4f, type ThemePalette } from '../theme/tokens';
import { Badge, Chip, type BadgeTone } from './Badge';
import { CoverOverlayBadge, type CoverOverlayBadgeTone } from './CoverOverlayBadge';
import { createDisclosureMotion } from './Disclosure';
import { Divider } from './Divider';
import { EmptyState } from './EmptyState';
import { IconActionButton, type IconActionButtonTone } from './IconActionButton';
import type { IconName } from './icons/lucide';
import { PillButton, type PillButtonVariant } from './PillButton';
import { ProgressBar, type ProgressBarTone } from './ProgressBar';
import { SectionHeader } from './SectionHeader';
import { Spinner } from './Spinner';
import { Switch } from './Switch';
import {
  FilterPillBar,
  FilterPills,
  SegmentedControl,
  Tabs,
  createTabContentFade,
  type TabItem,
} from './Tabs';
import { Text } from './Text';

interface TestGlobals {
  __lim_core?: LimCoreGlobal | undefined;
  __lim_motion?: LimMotionGlobal | undefined;
  __lim_interactions?: StandardInteractionBridge | undefined;
  __lim_text?: LimTextGlobal | undefined;
  __lim_a11y?: LimA11yGlobal | undefined;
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

function installMockText(mock: ReturnType<typeof createStrictMockLimCore>) {
  const boundSpecs: ParagraphSpec[] = [];
  const updatedSpecs: ParagraphSpec[] = [];
  const destroyedIds: number[] = [];
  let nextId = 1;

  g.__lim_text = {
    bindParagraph(_node, spec) {
      const id = nextId++;
      boundSpecs.push(spec);
      const picture = mock.core.skia.recordPicture([]) as unknown as ReactivePictureHandle;
      return { id, picture, width: 100, height: 20 };
    },
    updateParagraph(_id, _node, spec) {
      updatedSpecs.push(spec);
      const picture = mock.core.skia.recordPicture([]) as unknown as ReactivePictureHandle;
      return { picture, width: 100, height: 20 };
    },
    destroyParagraph(id) {
      destroyedIds.push(id);
    },
  };

  return { boundSpecs, updatedSpecs, destroyedIds };
}

function installMockA11y() {
  const nodes = new Map<NodeHandle, LimA11yNodeSpec>();
  g.__lim_a11y = {
    setNode(node, spec) {
      nodes.set(node, spec);
    },
    removeNode(node) {
      nodes.delete(node);
    },
    setFocus() {},
    setTitle() {},
    announce() {},
    isActive: () => true,
    nodeCount: () => nodes.size,
    setActionHandler() {},
  };
  return nodes;
}

function installMockMotion(mock: ReturnType<typeof createStrictMockLimCore>) {
  const calls: string[] = [];
  const liveSprings = new Set<number>();
  const liveElastics = new Set<number>();
  const rects = new Map<number, SlotHandle<'vec4'>>();
  const liveScalarTweens = new Set<number>();
  const liveMatrixTweens = new Set<number>();
  const springSlots = new Map<number, SlotHandle<'scalar'>>();
  const elasticSlots = new Map<number, SlotHandle<'matrix'>>();
  const scalarTweenSlots = new Map<number, SlotHandle<'scalar'>>();
  const matrixTweenSlots = new Map<number, SlotHandle<'matrix'>>();
  let nextId = 1;

  g.__lim_motion = {
    createSpring(slot, params: SpringCreateParams) {
      const id = nextId++;
      liveSprings.add(id);
      springSlots.set(id, slot);
      calls.push(`createSpring:${id}:${params.stiffness}:${params.damping}:${params.initial ?? 0}`);
      return id;
    },
    setSpringTarget(id, target) {
      calls.push(`setSpringTarget:${id}:${target}`);
    },
    snapSpring(id, value) {
      calls.push(`snapSpring:${id}:${value}`);
      const slot = springSlots.get(id);
      if (slot) mock.core.engine.setSlot(slot, value);
    },
    impulseSpring(id, dv) {
      calls.push(`impulseSpring:${id}:${dv}`);
    },
    destroySpring(id) {
      if (!liveSprings.delete(id)) throw new Error(`double destroy spring ${id}`);
      springSlots.delete(id);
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
    createElastic(matSlot, _energy, params: ElasticCreateParams) {
      const id = nextId++;
      liveElastics.add(id);
      elasticSlots.set(id, matSlot);
      calls.push(
        `createElastic:${id}:${params.stiffnessX}:${params.dampingX}:${params.stiffnessPos ?? params.stiffnessX}`,
      );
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
      const slot = elasticSlots.get(id);
      if (slot) {
        mock.core.engine.setSlot(slot, [sx, 0, tx, 0, sy, ty, 0, 0, 1]);
      }
    },
    destroyElastic(id) {
      if (!liveElastics.delete(id)) throw new Error(`double destroy elastic ${id}`);
      elasticSlots.delete(id);
      calls.push(`destroyElastic:${id}`);
    },
    createVec4Tween(slot, params) {
      const id = nextId++;
      rects.set(id, slot);
      calls.push(`createVec4Tween:${id}:${params?.curve}:${params?.durationSecs}`);
      return id;
    },
    startVec4Tween(id, target, options) {
      calls.push(
        `startVec4Tween:${id}:${target.join(',')}:${options?.durationSecs}:${options?.curve}`,
      );
      mock.core.engine.setSlot(rects.get(id)!, target);
      return 1;
    },
    snapVec4Tween(id, value) {
      calls.push(`snapVec4Tween:${id}:${value.join(',')}`);
      mock.core.engine.setSlot(rects.get(id)!, value);
    },
    createScalarTween(slot, params) {
      const id = nextId++;
      liveScalarTweens.add(id);
      scalarTweenSlots.set(id, slot);
      calls.push(`createScalarTween:${id}:${params?.curve ?? 'ease'}:${params?.initial ?? 0}`);
      return id;
    },
    startScalarTween(id, target, opts) {
      if (opts?.from !== undefined) calls.push(`fromScalarTween:${id}:${opts.from}`);
      calls.push(
        `startScalarTween:${id}:${target}:${opts?.durationSecs ?? ''}:${opts?.curve ?? ''}`,
      );
      const slot = scalarTweenSlots.get(id);
      if (slot) mock.core.engine.setSlot(slot, target);
      return 1;
    },
    snapScalarTween(id, value) {
      calls.push(`snapScalarTween:${id}:${value}`);
      const slot = scalarTweenSlots.get(id);
      if (slot) mock.core.engine.setSlot(slot, value);
    },
    createMatrixTween(slot, params) {
      const id = nextId++;
      liveMatrixTweens.add(id);
      matrixTweenSlots.set(id, slot);
      calls.push(
        `createMatrixTween:${id}:${params?.curve ?? 'ease'}:${(params?.initial ?? [1, 1, 0, 0]).join(',')}`,
      );
      return id;
    },
    startMatrixTween(id, target, opts) {
      calls.push(
        `startMatrixTween:${id}:${target.join(',')}:${opts?.durationSecs ?? ''}:${opts?.curve ?? ''}`,
      );
      const slot = matrixTweenSlots.get(id);
      if (slot) {
        const [sx, sy, tx, ty] = target;
        mock.core.engine.setSlot(slot, [sx, 0, tx, 0, sy, ty, 0, 0, 1]);
      }
      return 1;
    },
    snapMatrixTween(id, value) {
      calls.push(`snapMatrixTween:${id}:${value.join(',')}`);
      const slot = matrixTweenSlots.get(id);
      if (slot) {
        const [sx, sy, tx, ty] = value;
        mock.core.engine.setSlot(slot, [sx, 0, tx, 0, sy, ty, 0, 0, 1]);
      }
    },
    setMatrixTweenPivot() {},
    cancelTween() {},
    destroyTween(id) {
      rects.delete(id);
      if (liveScalarTweens.delete(id)) {
        scalarTweenSlots.delete(id);
        calls.push(`destroyScalarTween:${id}`);
      } else if (liveMatrixTweens.delete(id)) {
        matrixTweenSlots.delete(id);
        calls.push(`destroyMatrixTween:${id}`);
      }
    },
    createClock() {
      return nextId++;
    },
    setClockRunning() {},
    destroyClock() {},
    isActive: () => false,
    hasActiveAnimations: () => false,
  };

  return { calls, rects, liveSprings, liveElastics, liveScalarTweens, liveMatrixTweens };
}

function collectSubtree(
  mock: ReturnType<typeof createStrictMockLimCore>,
  node: NodeHandle,
): NodeHandle[] {
  const out: NodeHandle[] = [node];
  for (const child of mock.core.engine.children(node)) {
    out.push(...collectSubtree(mock, child));
  }
  return out;
}

function firstShapeColor(ops: readonly DrawOp[] | undefined) {
  const first = ops?.[0] as ShapeDrawOp | undefined;
  return (first?.paint as PaintSpec | undefined)?.color;
}

afterEach(() => {
  resetA11yRegistry();
  resetMockTweens();
  clearMotionSettledListeners();
  g.__lim_motion = undefined;
  g.__lim_interactions = undefined;
  g.__lim_text = undefined;
  g.__lim_a11y = undefined;
  g.__lim_core = undefined;
});

describe('Text native LimText ellipsis', () => {
  test('forwards native ellipsis to __lim_text, defaults maxLines to 1 when omitted, preserves explicit maxLines, and keeps raw text untruncated', () => {
    const { mock, root } = setupMockCore();
    const { boundSpecs, updatedSpecs, destroyedIds } = installMockText(mock);

    // 1. Static `ellipsis: true` with `maxLines` omitted defaults `maxLines` to 1.
    const appDefaultMaxLines = mountLimApp(
      (s) =>
        Text(s, {
          text: '你好世界欢迎来到MiaoBili',
          color: color4f('#14161a'),
          fontSize: 14,
          maxWidth: 70,
          ellipsis: true,
        }),
      { viewport: 0, root },
    );

    expect(boundSpecs).toHaveLength(1);
    expect(boundSpecs[0]!.text).toBe('你好世界欢迎来到MiaoBili');
    expect(boundSpecs[0]!.ellipsis).toBe('…');
    expect(boundSpecs[0]!.maxLines).toBe(1);
    expect(boundSpecs[0]!.maxWidth).toBe(70);

    appDefaultMaxLines.unmount();
    flushDeferredDisposals();
    expect(destroyedIds).toEqual([1]);
    assertZeroLeaks(mock);

    // 2. Reactive ellipsis with omitted maxLines toggles `ellipsis`, default `maxLines`, and clip wrapper.
    const textSig = signal('这是一段非常长的测试标题用于验证原生省略');
    const maxWidthSig = signal(70);
    const ellipsisSig = signal<boolean | string | undefined>(true);

    const app = mountLimApp(
      (s) =>
        Text(s, {
          text: textSig,
          color: color4f('#14161a'),
          fontSize: 14,
          maxWidth: maxWidthSig,
          ellipsis: ellipsisSig,
        }),
      { viewport: 0, root },
    );

    // Clip wrapper is created automatically when ellipsis is enabled.
    const wrapperNode = mock.core.engine.children(root)[0]!;
    expect(mock.getNodeVisual(wrapperNode)?.clip).toBe(ClipScope.Children);
    const wrapperStyle = mock.getNodeStyle(wrapperNode) as TaffyStyleFull;
    expect(wrapperStyle.overflow.x).toBe(mock.core.taffy.Overflow.Clip);

    // LimText receives untouched raw text + native ellipsis + default maxLines = 1.
    const bound = boundSpecs[boundSpecs.length - 1]!;
    expect(bound.text).toBe('这是一段非常长的测试标题用于验证原生省略');
    expect(bound.ellipsis).toBe('…');
    expect(bound.maxLines).toBe(1);
    expect(bound.maxWidth).toBe(70);

    // Reactive width & custom ellipsis string updates
    batch(() => {
      maxWidthSig(112);
      ellipsisSig('...');
    });
    expect(updatedSpecs).toHaveLength(1);
    expect(updatedSpecs[0]!.text).toBe('这是一段非常长的测试标题用于验证原生省略');
    expect(updatedSpecs[0]!.ellipsis).toBe('...');
    expect(updatedSpecs[0]!.maxLines).toBe(1);
    expect(updatedSpecs[0]!.maxWidth).toBe(112);

    // Disabling ellipsis clears native ellipsis + default maxLines and disables clip
    ellipsisSig(false);
    flushAll();
    const afterDisable = updatedSpecs[updatedSpecs.length - 1]!;
    expect(afterDisable.text).toBe('这是一段非常长的测试标题用于验证原生省略');
    expect(afterDisable.ellipsis).toBeUndefined();
    expect(afterDisable.maxLines).toBeUndefined();
    expect(mock.getNodeVisual(wrapperNode)?.clip).toBe(ClipScope.None);

    app.unmount();
    flushDeferredDisposals();
    expect(destroyedIds).toEqual([1, 2]);
    assertZeroLeaks(mock);

    // 3. Explicit `maxLines: 2` and `clip: false` with `ellipsis: true` avoids wrapper node and forwards `maxLines: 2` faithfully.
    const appNoClip = mountLimApp(
      (s) =>
        Text(s, {
          text: '一二三\n四五六\n七八九',
          color: color4f('#14161a'),
          maxLines: 2,
          ellipsis: true,
          clip: false,
        }),
      { viewport: 0, root },
    );
    const lastSpec = boundSpecs[boundSpecs.length - 1]!;
    expect(lastSpec.text).toBe('一二三\n四五六\n七八九');
    expect(lastSpec.ellipsis).toBe('…');
    expect(lastSpec.maxLines).toBe(2);
    expect(mock.core.engine.children(mock.core.engine.children(root)[0]!)).toHaveLength(0);
    appNoClip.unmount();
    flushDeferredDisposals();
    assertZeroLeaks(mock);
  });
});

describe('Switch primitive', () => {
  test('renders 44dp hit target + 40x22 track, drives Slot motion with zero reflow, respects disabled/reducedMotion/a11y/palette', () => {
    const { mock, root } = setupMockCore();
    const a11yNodes = installMockA11y();
    const motion = installMockMotion(mock);
    const interactions = createAppInteractions();

    const checkedSig = signal(false);
    const disabledSig = signal(false);
    const reducedSig = signal(false);
    const paletteSig = signal<ThemePalette>(LIGHT_PALETTE);
    const changes: boolean[] = [];

    const app = mountLimApp(
      (s) =>
        Switch(s, {
          checked: checkedSig,
          disabled: disabledSig,
          palette: paletteSig,
          interactions: interactions.registry,
          reduced: reducedSig,
          a11yLabel: '自动连播',
          onChange: (next) => {
            changes.push(next);
            checkedSig(next);
          },
        }),
      { viewport: 0, root },
    );

    const outerNode = mock.core.engine.children(root)[0]!;
    const outerStyle = mock.getNodeStyle(outerNode) as TaffyStyleFull;
    expect(outerStyle.minSize.width).toEqual(mock.core.taffy.Dimension.length(44));
    expect(outerStyle.minSize.height).toEqual(mock.core.taffy.Dimension.length(44));

    const trackNode = mock.core.engine.children(outerNode)[0]!;
    const trackStyle = mock.getNodeStyle(trackNode) as TaffyStyleFull;
    expect(trackStyle.size.width).toEqual(mock.core.taffy.Dimension.length(40));
    expect(trackStyle.size.height).toEqual(mock.core.taffy.Dimension.length(22));
    expect(mock.getNodeVisual(trackNode)?.shape?.kind).toBe(NodeShapeKind.RRect);

    // Verify native 120ms ease scalar & matrix tweens created (0.4.0 Switch motion spec)
    expect(motion.calls).toContain('createScalarTween:1:ease:0');
    expect(motion.calls).toContain('createMatrixTween:2:ease:1,1,0,0');

    // Verify A11yRole.Switch initial state
    expect(a11yNodes.get(outerNode)).toMatchObject({
      role: A11yRole.Switch,
      label: '自动连播',
      toggled: false,
      disabled: false,
    });

    // Record setStyle counts BEFORE toggle — toggling must NEVER mutate Taffy layout!
    const allNodes = collectSubtree(mock, outerNode);
    const styleCountsBefore = allNodes.map((n) => mock.setStyleCalls.get(n)?.length ?? 0);

    // Click toggles checked false -> true (16dp thumb with 3dp padding -> 18dp travel)
    expect(interactions.bridge.dispatchNodeClick(outerNode)).toBe(true);
    expect(changes).toEqual([true]);
    expect(checkedSig()).toBe(true);
    expect(motion.calls).toContain('startScalarTween:1:1:0.12:ease');
    expect(motion.calls).toContain('startMatrixTween:2:1,1,18,0:0.12:ease');
    expect(a11yNodes.get(outerNode)?.toggled).toBe(true);

    // Zero Taffy layout mutation on toggle!
    const styleCountsAfter = allNodes.map((n) => mock.setStyleCalls.get(n)?.length ?? 0);
    expect(styleCountsAfter).toEqual(styleCountsBefore);

    // Reduced motion snaps immediately instead of animating
    reducedSig(true);
    expect(motion.calls).toContain('snapScalarTween:1:1');
    expect(motion.calls).toContain('snapMatrixTween:2:1,1,18,0');

    expect(interactions.bridge.dispatchNodeClick(outerNode)).toBe(true);
    expect(changes).toEqual([true, false]);
    expect(motion.calls).toContain('snapScalarTween:1:0');
    expect(motion.calls).toContain('snapMatrixTween:2:1,1,0,0');

    // Disabled drops opacity to 0.45 and blocks clicks
    disabledSig(true);
    flushAll();
    expect(mock.getNodeVisual(outerNode)?.layer?.opacity).toBe(0.45);
    expect(a11yNodes.get(outerNode)?.disabled).toBe(true);
    interactions.bridge.dispatchNodeClick(outerNode);
    expect(changes).toEqual([true, false]);

    // Theme switch updates track/thumb colors cleanly
    paletteSig(DARK_PALETTE);
    flushAll();
    expect(firstShapeColor(mock.getNodeVisual(trackNode)?.underlay)).toEqual(
      color4f(DARK_PALETTE.soft),
    );

    app.unmount();
    flushDeferredDisposals();
    expect(motion.liveScalarTweens.size).toBe(0);
    expect(motion.liveMatrixTweens.size).toBe(0);
    assertZeroLeaks(mock);

    // Fallback mode (no __lim_motion) writes directly to slots and starts settled when initially checked
    g.__lim_motion = undefined;
    const initOn = signal(true);
    const appFallback = mountLimApp(
      (s) =>
        Switch(s, {
          checked: initOn,
          palette: () => LIGHT_PALETTE,
          interactions: interactions.registry,
          reduced: () => false,
          onChange: (next) => initOn(next),
        }),
      { viewport: 0, root },
    );
    const fbOuter = mock.core.engine.children(root)[0]!;
    const fbTrack = mock.core.engine.children(fbOuter)[0]!;
    const [fbActiveTrack, fbThumb] = mock.core.engine.children(fbTrack);
    const progHandle = mock.getNodeVisual(fbActiveTrack!)?.layer?.opacity as SlotHandle<'scalar'>;
    const matHandle = mock.getNodeVisual(fbThumb!)?.transform as SlotHandle<'matrix'>;
    expect(mock.core.engine.getSlot(progHandle)).toBe(1);
    expect(mock.core.engine.getSlot(matHandle)).toEqual([1, 0, 18, 0, 1, 0, 0, 0, 1]);

    interactions.bridge.dispatchNodeClick(fbOuter);
    stepMockTweens(0.12);
    expect(mock.core.engine.getSlot(progHandle)).toBe(0);
    expect(mock.core.engine.getSlot(matHandle)).toEqual([1, 0, 0, 0, 1, 0, 0, 0, 1]);

    appFallback.unmount();
    flushDeferredDisposals();
    assertZeroLeaks(mock);
  });
});

describe('Tabs, SegmentedControl, and createTabContentFade', () => {
  test('Tabs slides underline/capsule indicator via Slot<Vec4> with zero reflow, handles disabled & reducedMotion', () => {
    const { mock, root } = setupMockCore();
    const a11yNodes = installMockA11y();
    const motion = installMockMotion(mock);
    const interactions = createAppInteractions();

    type TabId = 'comments' | 'episodes' | 'related';
    const itemsSig = signal<readonly TabItem<TabId>[]>([
      { id: 'comments', label: '评论', badge: 42 },
      { id: 'episodes', label: '选集', icon: 'film' },
      { id: 'related', label: '推荐', disabled: true },
    ]);
    const activeSig = signal<TabId>('comments');
    const reducedSig = signal(false);
    const paletteSig = signal<ThemePalette>(LIGHT_PALETTE);
    const selected: TabId[] = [];

    const app = mountLimApp(
      (s) =>
        Tabs(s, {
          items: itemsSig,
          activeId: activeSig,
          onSelect: (id) => {
            selected.push(id);
            activeSig(id);
          },
          palette: paletteSig,
          interactions: interactions.registry,
          reduced: reducedSig,
          width: 300,
        }),
      { viewport: 0, root },
    );

    const container = mock.core.engine.children(root)[0]!;
    const containerStyle = mock.getNodeStyle(container) as TaffyStyleFull;
    expect(containerStyle.position).toBe(mock.core.taffy.Position.Relative);
    expect(containerStyle.size.height).toEqual(mock.core.taffy.Dimension.length(44));
    expect(a11yNodes.get(container)?.role).toBe(A11yRole.TabList);

    // Children: 3 tab items + 1 underline indicator
    const children = mock.core.engine.children(container);
    expect(children).toHaveLength(4);
    const [tab0, tab1, tab2, indicator] = children;
    expect(a11yNodes.get(tab0!)).toMatchObject({ role: A11yRole.Tab, selected: true });
    expect(a11yNodes.get(tab2!)).toMatchObject({ role: A11yRole.Tab, disabled: true });
    expect(mock.getNodeVisual(tab2!)?.layer?.opacity).toBe(0.45);

    expect(mock.getNodeVisual(indicator!)?.shape).toMatchObject({
      kind: NodeShapeKind.SlotRRect,
      rect: motion.rects.get(1),
    });
    expect(motion.calls).toContain('createVec4Tween:1:smooth:0.16');

    // Record indicator setStyle count before switch — zero layout reflow on switch!
    const indicatorStyleCountBefore = mock.setStyleCalls.get(indicator!)?.length ?? 0;

    // Clicking disabled tab is ignored
    interactions.bridge.dispatchNodeClick(tab2!);
    expect(selected).toEqual([]);

    // Clicking second tab fires onSelect and slides indicator via startVec4Tween
    // cellWidth = 300 / 3 = 100, barWidth = 28 -> tab 1 tx = 100 + (100 - 28)/2 = 136
    interactions.bridge.dispatchNodeClick(tab1!);
    expect(selected).toEqual(['episodes']);
    expect(motion.calls).toContain('startVec4Tween:1:136,41.5,28,2.5:0.16:smooth');
    expect(mock.setStyleCalls.get(indicator!)?.length ?? 0).toBe(indicatorStyleCountBefore);

    // Reduced motion snaps immediately
    reducedSig(true);
    interactions.bridge.dispatchNodeClick(tab0!);
    expect(selected).toEqual(['episodes', 'comments']);
    // tab 0 tx = 0 + (100 - 28)/2 = 36
    expect(motion.calls).toContain('snapVec4Tween:1:36,41.5,28,2.5');

    // Theme switch updates indicator color cleanly
    paletteSig(DARK_PALETTE);
    flushAll();
    expect(firstShapeColor(mock.getNodeVisual(indicator!)?.content)).toEqual(
      color4f(DARK_PALETTE.ink),
    );

    app.unmount();
    flushDeferredDisposals();
    expect(motion.rects.size).toBe(0);
    expect(motion.liveElastics.size).toBe(0);
    assertZeroLeaks(mock);

    // Capsule variant + explicit itemWidth + fallback mode without __lim_motion
    g.__lim_motion = undefined;
    const capActive = signal<'a' | 'b'>('b');
    const appCapsule = mountLimApp(
      (s) =>
        Tabs(s, {
          items: () => [
            { id: 'a', label: '综合' },
            { id: 'b', label: '番剧' },
          ],
          activeId: capActive,
          onSelect: (id) => capActive(id),
          palette: () => DARK_PALETTE,
          interactions: interactions.registry,
          reduced: () => false,
          itemWidth: () => 90,
          variant: 'capsule',
        }),
      { viewport: 0, root },
    );
    const capRoot = mock.core.engine.children(root)[0]!;
    const [capIndicator] = mock.core.engine.children(capRoot);
    const capShape = mock.getNodeVisual(capIndicator!)?.shape;
    expect(capShape?.kind).toBe(NodeShapeKind.SlotRRect);
    const capRectSlot = (
      capShape as { readonly kind: 'SlotRRect'; readonly rect: SlotHandle<'vec4'> }
    ).rect;
    expect(mock.core.engine.getSlot(capRectSlot)).toEqual([92, 4, 86, 36]);
    capActive('a');
    flushAll();
    stepMockTweens(0.16);
    expect(mock.core.engine.getSlot(capRectSlot)).toEqual([2, 4, 86, 36]);

    appCapsule.unmount();
    flushDeferredDisposals();
    assertZeroLeaks(mock);
  });

  test('Tabs compact layout left-aligns natural-width tabs with inline countText and slides underline across measured tabs', () => {
    const { mock, root } = setupMockCore();
    const { boundSpecs, updatedSpecs } = installMockText(mock);
    const motion = installMockMotion(mock);
    const interactions = createAppInteractions();
    const t = mock.core.taffy;

    type WatchTab = 'comments' | 'queue' | 'related';
    const activeSig = signal<WatchTab>('comments');
    const reducedSig = signal(false);

    const app = mountLimApp(
      (s) =>
        Tabs(s, {
          items: () => [
            { id: 'comments', label: '评论', countText: '128' },
            { id: 'queue', label: '选集' },
            { id: 'related', label: '推荐' },
          ],
          activeId: activeSig,
          onSelect: (id) => activeSig(id),
          palette: () => LIGHT_PALETTE,
          interactions: interactions.registry,
          reduced: reducedSig,
          layout: 'compact',
          gap: 20,
          fontSize: 16,
        }),
      { viewport: 0, root },
    );

    const container = mock.core.engine.children(root)[0]!;
    const containerStyle = mock.getNodeStyle(container) as TaffyStyleFull;
    expect(containerStyle.justifyContent).toBe(t.JustifyContent.FlexStart);
    expect(containerStyle.gap.width).toEqual(t.LengthPercentage.length(20));

    const [tab0, tab1, tab2, indicator] = mock.core.engine.children(container);
    const tab0Style = mock.getNodeStyle(tab0!) as TaffyStyleFull;
    expect(tab0Style.flexGrow).toBe(0);
    expect(tab0Style.flexShrink).toBe(0);

    // Inline muted count text rendered cleanly beside label (not heavy badge pill).
    expect(boundSpecs.some((s) => s.text === '评论' && s.fontSize === 16)).toBe(true);
    expect(boundSpecs.find((s) => s.text === '评论')?.weight).toBe(700);
    expect(boundSpecs.find((s) => s.text === '选集')?.weight).toBe(500);
    expect(
      boundSpecs.some(
        (s) =>
          s.text === '128' &&
          s.fontSize === 12 &&
          s.color?.[0] === color4f(LIGHT_PALETTE.tertiary)[0],
      ),
    ).toBe(true);
    expect(observedLayoutCount()).toBe(3);

    const layout = mock.core.engine.layout.bind(mock.core.engine);
    mock.core.engine.layout = (n) => ({ ...layout(n), x: n === tab1 ? 100 : n === tab2 ? 200 : 0 });
    syncObservedLayouts(0, true);
    // Clicking tab1 slides indicator smoothly via startVec4Tween
    interactions.bridge.dispatchNodeClick(tab1!);
    expect(activeSig()).toBe('queue');
    expect(updatedSpecs.some((s) => s.text === '选集' && s.weight === 700)).toBe(true);
    expect(motion.calls.some((c) => c.startsWith('startVec4Tween:1:'))).toBe(true);

    // Clicking tab2 under reducedMotion snaps immediately
    reducedSig(true);
    interactions.bridge.dispatchNodeClick(tab2!);
    expect(activeSig()).toBe('related');
    expect(motion.calls.some((c) => c.startsWith('snapVec4Tween:1:'))).toBe(true);
    expect(mock.getNodeVisual(indicator!)?.shape).toMatchObject({
      kind: NodeShapeKind.SlotRRect,
      radius: 1.5,
    });

    app.unmount();
    flushDeferredDisposals();
    expect(observedLayoutCount()).toBe(0);
    expect(motion.rects.size).toBe(0);
    expect(motion.liveElastics.size).toBe(0);
    assertZeroLeaks(mock);
  });

  test('compact underline is centered on the measured label and ignores count string length', () => {
    const { mock, root } = setupMockCore();
    installMockText(mock);
    const interactions = createAppInteractions();
    const count = signal('1');
    const app = mountLimApp(
      (s) =>
        Tabs(s, {
          items: () => [{ id: 'a', label: '评论', countText: count(), underlineWidth: 24 }],
          layout: 'compact',
          activeId: () => 'a',
          onSelect: () => {},
          palette: () => LIGHT_PALETTE,
          reduced: () => true,
          interactions: interactions.registry,
        }),
      { viewport: 0, root },
    );
    try {
      const container = mock.core.engine.children(root)[0]!;
      const indicator = mock.core.engine.children(container)[1]!;
      const tab = mock.core.engine.children(container)[0]!;
      const label = mock.core.engine.children(tab)[0]!;
      const layout = mock.core.engine.layout.bind(mock.core.engine);
      mock.core.engine.layout = (n) => ({
        ...layout(n),
        x: n === tab ? 18 : n === label ? 7 : 0,
        width: n === label ? 42 : 100,
      });
      syncObservedLayouts(0, true);
      const rect = (mock.getNodeVisual(indicator)!.shape as { rect: SlotHandle<'vec4'> }).rect;
      const before = mock.core.engine.getSlot(rect);
      expect(before[0]).toBe(34);
      count('999999');
      flushAll();
      syncObservedLayouts(0, true);
      expect(mock.core.engine.getSlot(rect)).toEqual(before);
    } finally {
      app.unmount();
      flushDeferredDisposals();
    }
    assertZeroLeaks(mock);
  });
  test('FilterPills renders white elevated active pill over transparent borderless inactive labels', () => {
    const { mock, root } = setupMockCore();
    const motion = installMockMotion(mock);
    const interactions = createAppInteractions();

    expect(FilterPillBar).toBe(FilterPills);

    type SortId = 'pubdate' | 'click' | 'stow';
    const activeSig = signal<SortId>('pubdate');
    const paletteSig = signal<ThemePalette>(LIGHT_PALETTE);

    const app = mountLimApp(
      (s) =>
        FilterPills(s, {
          items: () => [
            { id: 'pubdate', label: '最新发布' },
            { id: 'click', label: '最多播放' },
            { id: 'stow', label: '最多收藏' },
          ],
          activeId: activeSig,
          onSelect: (id) => activeSig(id),
          palette: paletteSig,
          interactions: interactions.registry,
          reduced: () => false,
        }),
      { viewport: 0, root },
    );

    const container = mock.core.engine.children(root)[0]!;
    const [indicator, pill0, pill1] = mock.core.engine.children(container);

    // Light mode active pill: white surface fill + subtle border + SlotRRect capsule
    const lightIndVis = mock.getNodeVisual(indicator!)!;
    expect(lightIndVis.shape).toMatchObject({ kind: NodeShapeKind.SlotRRect });
    const lightFillOp = lightIndVis.content?.find(
      (op) => op.op === 'shape' && !('style' in (op.paint as PaintSpec)),
    ) as ShapeDrawOp | undefined;
    expect((lightFillOp?.paint as PaintSpec | undefined)?.color).toEqual(
      color4f(LIGHT_PALETTE.surface),
    );

    // Inactive pill has transparent borderless visual (zero underlay at rest)
    expect(mock.getNodeVisual(pill1!)?.underlay).toBeUndefined();
    expect(mock.getNodeVisual(pill0!)?.underlay).toBeUndefined();

    // Dark mode active pill uses surfaceElevated
    paletteSig(DARK_PALETTE);
    flushAll();
    const darkIndVis = mock.getNodeVisual(indicator!)!;
    expect(firstShapeColor(darkIndVis.content)).toEqual(color4f(DARK_PALETTE.surfaceElevated));

    const layout = mock.core.engine.layout.bind(mock.core.engine);
    mock.core.engine.layout = (n) => ({ ...layout(n), x: n === pill1 ? 100 : 0 });
    syncObservedLayouts(0, true);
    // Selecting another pill updates activeId and slides indicator
    interactions.bridge.dispatchNodeClick(pill1!);
    expect(activeSig()).toBe('click');
    expect(motion.calls.some((c) => c.startsWith('startVec4Tween:1:'))).toBe(true);

    // A new label width after the switch must retarget the running indicator.
    g.__lim_motion!.isActive = (id) => id === 1;
    motion.calls.length = 0;
    mock.core.engine.layout = (n) => ({ ...layout(n), x: n === pill1 ? 102 : 0 });
    syncObservedLayouts(0, true);
    expect(motion.calls.some((c) => c.startsWith('startVec4Tween:1:102,'))).toBe(true);
    expect(motion.calls.some((c) => c.startsWith('snapVec4Tween:1:'))).toBe(false);

    app.unmount();
    flushDeferredDisposals();
    expect(observedLayoutCount()).toBe(0);
    expect(motion.rects.size).toBe(0);
    expect(motion.liveElastics.size).toBe(0);
    assertZeroLeaks(mock);
  });

  test('SegmentedControl slides surface capsule inside soft track and obeys reducedMotion', () => {
    const { mock, root } = setupMockCore();
    const motion = installMockMotion(mock);
    const interactions = createAppInteractions();

    type Mode = 'videos' | 'all' | 'draw';
    const activeSig = signal<Mode>('videos');
    const reducedSig = signal(false);
    const paletteSig = signal<ThemePalette>(LIGHT_PALETTE);
    const picked: Mode[] = [];

    const app = mountLimApp(
      (s) =>
        SegmentedControl(s, {
          items: () => [
            { id: 'videos', label: '视频' },
            { id: 'all', label: '全部动态' },
            { id: 'draw', label: '图文' },
          ],
          activeId: activeSig,
          onSelect: (id) => {
            picked.push(id);
            activeSig(id);
          },
          palette: paletteSig,
          interactions: interactions.registry,
          reduced: reducedSig,
          width: 306, // inner track = 300, cellWidth = 100
          height: 40,
        }),
      { viewport: 0, root },
    );

    const container = mock.core.engine.children(root)[0]!;
    const containerStyle = mock.getNodeStyle(container) as TaffyStyleFull;
    expect(containerStyle.position).toBe(mock.core.taffy.Position.Relative);
    expect(containerStyle.size.height).toEqual(mock.core.taffy.Dimension.length(40));

    const containerVis = mock.getNodeVisual(container)!;
    expect(containerVis.shape).toEqual({ kind: NodeShapeKind.SelfRRect, radius: 12 });
    expect(firstShapeColor(containerVis.underlay)).toEqual(color4f(LIGHT_PALETTE.soft));
    expect((containerVis.underlay?.[1] as ShapeDrawOp | undefined)?.geometry).toEqual({
      kind: NodeShapeKind.SelfRRect,
      radius: 12,
      inset: 0.5,
    });

    const [indicator, seg0, seg1, seg2] = mock.core.engine.children(container);
    const t = mock.core.taffy;
    expect(mock.getNodeStyle(container)?.alignItems).toBe(t.AlignItems.Center);
    for (const segment of [seg0!, seg1!, seg2!]) {
      const style = mock.getNodeStyle(segment)!;
      expect(style.minSize?.height).toEqual(t.Dimension.length(44));
      expect(style.margin?.top ?? t.Style.default().margin.top).toEqual(
        t.Style.default().margin.top,
      );
      expect(style.margin?.bottom ?? t.Style.default().margin.bottom).toEqual(
        t.Style.default().margin.bottom,
      );
    }
    const indVis = mock.getNodeVisual(indicator!)!;
    expect(indVis.shape).toMatchObject({ kind: NodeShapeKind.SlotRRect, radius: 9 });
    expect(firstShapeColor(indVis.content)).toEqual(color4f(LIGHT_PALETTE.surface));
    expect((indVis.content?.[1] as ShapeDrawOp | undefined)?.geometry).toMatchObject({
      kind: NodeShapeKind.SlotRRect,
      radius: 9,
      inset: 0.5,
    });

    // Click third segment -> slides to tx = 200 with zero style reflow
    const indStyleCallsBefore = mock.setStyleCalls.get(indicator!)?.length ?? 0;
    interactions.bridge.dispatchNodeClick(seg2!);
    expect(picked).toEqual(['draw']);
    expect(motion.calls).toContain('startVec4Tween:1:200,0,100,34:0.16:smooth');
    expect(mock.setStyleCalls.get(indicator!)?.length ?? 0).toBe(indStyleCallsBefore);

    // Reduced motion snaps to segment 1 (tx = 100)
    reducedSig(true);
    interactions.bridge.dispatchNodeClick(seg1!);
    expect(picked).toEqual(['draw', 'all']);
    expect(motion.calls).toContain('snapVec4Tween:1:100,0,100,34');

    // Click segment 0 while reduced
    interactions.bridge.dispatchNodeClick(seg0!);
    expect(motion.calls).toContain('snapVec4Tween:1:0,0,100,34');

    paletteSig(DARK_PALETTE);
    flushAll();
    expect(firstShapeColor(mock.getNodeVisual(indicator!)?.content)).toEqual(
      color4f(DARK_PALETTE.surface),
    );

    app.unmount();
    flushDeferredDisposals();
    expect(motion.rects.size).toBe(0);
    expect(motion.liveElastics.size).toBe(0);
    assertZeroLeaks(mock);
  });

  test('createTabContentFade shares the 160ms smooth tween and respects reducedMotion with zero leaks', () => {
    const { mock } = setupMockCore();
    const motion = installMockMotion(mock);

    const keySig = signal('tab-a');
    const reducedSig = signal(false);
    const s = createScope();

    const opacitySlot = createTabContentFade(s, keySig, reducedSig);
    expect(opacitySlot.kind).toBe(SlotKind.Scalar);
    expect(opacitySlot.get()).toBe(1);
    expect(motion.calls).toContain('createScalarTween:1:smooth:1');

    // Switching tab dips opacity to 0.45 and tweens back to 1.0
    keySig('tab-b');
    expect(motion.calls).toContain('fromScalarTween:1:0.45');
    expect(motion.calls).toContain('startScalarTween:1:1:0.16:smooth');

    // Under reducedMotion, tab switch snaps directly to 1.0 without fade dip
    reducedSig(true);
    motion.calls.length = 0;
    keySig('tab-c');
    expect(motion.calls).toEqual(['snapScalarTween:1:1']);
    expect(opacitySlot.get()).toBe(1);

    s.dispose();
    expect(motion.liveScalarTweens.size).toBe(0);
    expect(motion.liveSprings.size).toBe(0);
    assertZeroLeaks(mock);
  });

  test('C1-06: Tabs underlineWidth (24/52/24), SlotRRect x+width 160ms smooth tween, and createTabContentFade animate in lockstep with zero reflow', () => {
    const { mock, root } = setupMockCore();
    const interactions = createAppInteractions();

    type FeedTab = 'video' | 'all' | 'draw';
    const activeSig = signal<FeedTab>('video');
    const reducedSig = signal(false);

    let fadeHandle: ReturnType<typeof createTabContentFade> | null = null;
    const app = mountLimApp(
      (s) => {
        fadeHandle = createTabContentFade(s, activeSig, reducedSig);
        return Tabs<FeedTab>(s, {
          items: () => [
            { id: 'video', label: '视频', underlineWidth: 24 },
            { id: 'all', label: '全部动态', underlineWidth: 52 },
            { id: 'draw', label: '图文', underlineWidth: 24 },
          ],
          activeId: activeSig,
          onSelect: (id) => activeSig(id),
          palette: () => LIGHT_PALETTE,
          interactions: interactions.registry,
          reduced: reducedSig,
          layout: 'compact',
          gap: 28,
          fontSize: 16,
        });
      },
      { viewport: 0, root },
    );

    const container = mock.core.engine.children(root)[0]!;
    const [, tab1, tab2, indicator] = mock.core.engine.children(container);
    const originalLayout = mock.core.engine.layout.bind(mock.core.engine);
    mock.core.engine.layout = (node) => ({
      ...originalLayout(node),
      x: node === tab1 ? 128 : node === tab2 ? 256 : 0,
    });
    syncObservedLayouts(0, true);
    const shape = mock.getNodeVisual(indicator!)?.shape;
    expect(shape?.kind).toBe(NodeShapeKind.SlotRRect);
    const rectSlot = (shape as { readonly kind: 'SlotRRect'; readonly rect: SlotHandle<'vec4'> })
      .rect;

    const startRect = mock.core.engine.getSlot(rectSlot);
    expect(startRect[2]).toBe(24);
    expect(startRect[3]).toBe(3);
    expect(fadeHandle!.active()).toBe(false);
    expect(fadeHandle!.get()).toBe(1);

    const indStyleCountBefore = mock.setStyleCalls.get(indicator!)?.length ?? 0;

    // Switch from `video` (24dp) -> `all` (52dp): both rect [x, w] AND content fade animate smoothly over 160ms
    interactions.bridge.dispatchNodeClick(tab1!);
    expect(activeSig()).toBe('all');
    expect(mock.setStyleCalls.get(indicator!)?.length ?? 0).toBe(indStyleCountBefore);
    expect(fadeHandle!.active()).toBe(true);
    expect(fadeHandle!.get()).toBeCloseTo(0.45, 4);

    // Mid-flight at 80ms (t = 0.5, smoothstep(0.5) = 0.5): width is halfway (38dp), opacity halfway (0.725)
    stepMockTweens(0.08);
    const midRect = mock.core.engine.getSlot(rectSlot);
    expect(midRect[0]).toBeGreaterThan(startRect[0]);
    expect(midRect[2]).toBeCloseTo(38, 2);
    expect(fadeHandle!.get()).toBeCloseTo(0.725, 2);
    expect(fadeHandle!.active()).toBe(true);

    // Settle at 160ms: width reaches 52dp, opacity reaches 1.0, fade layer deactivates!
    stepMockTweens(0.08);
    const endRect = mock.core.engine.getSlot(rectSlot);
    expect(endRect[2]).toBeCloseTo(52, 4);
    expect(fadeHandle!.get()).toBeCloseTo(1.0, 4);
    expect(fadeHandle!.active()).toBe(false);

    // Reduced motion snaps width back to 24dp immediately without fade dip
    reducedSig(true);
    interactions.bridge.dispatchNodeClick(tab2!);
    expect(mock.core.engine.getSlot(rectSlot)[2]).toBe(24);
    expect(fadeHandle!.get()).toBe(1);
    expect(fadeHandle!.active()).toBe(false);
    expect(mock.setStyleCalls.get(indicator!)?.length ?? 0).toBe(indStyleCountBefore);

    app.unmount();
    flushDeferredDisposals();
    assertZeroLeaks(mock);
  });

  test('C1-07: compact Tabs (36dp) and FilterPills (34dp) enforce >= 44x44dp interactive hit targets while keeping container and visual pill heights exact', () => {
    const { mock, root } = setupMockCore();
    const interactions = createAppInteractions();
    const t = mock.core.taffy;

    const app = mountLimApp(
      (s) => [
        Tabs(s, {
          items: () => [
            { id: 'a', label: '视频' },
            { id: 'b', label: '动态' },
          ],
          activeId: () => 'a',
          onSelect: () => {},
          palette: () => LIGHT_PALETTE,
          interactions: interactions.registry,
          reduced: () => true,
          layout: 'compact',
          variant: 'underline',
        }),
        FilterPills(s, {
          items: () => [
            { id: 'hot', label: '最热' },
            { id: 'new', label: '最新' },
          ],
          activeId: () => 'hot',
          onSelect: () => {},
          palette: () => LIGHT_PALETTE,
          interactions: interactions.registry,
          reduced: () => true,
        }),
      ],
      { viewport: 0, root },
    );

    const [tabsContainer, pillsContainer] = mock.core.engine.children(root);

    // Compact underline Tabs: container height stays exact 36dp, interactive tabs >= 44x44dp
    const tabsStyle = mock.getNodeStyle(tabsContainer!) as TaffyStyleFull;
    expect(tabsStyle.size.height).toEqual(t.Dimension.length(36));
    const [tab0, tab1] = mock.core.engine.children(tabsContainer!);
    for (const tabNode of [tab0!, tab1!]) {
      const st = mock.getNodeStyle(tabNode) as TaffyStyleFull;
      expect(st.minSize.width).toEqual(t.Dimension.length(44));
      expect(st.minSize.height).toEqual(t.Dimension.length(44));
      expect(st.size.height).toEqual(t.Dimension.length(44));
      expect(mock.getNodeStyle(tabsContainer!)?.alignItems).toEqual(t.AlignItems.Center);
      expect(st.margin.top).toEqual(t.Style.default().margin.top);
      expect(st.margin.bottom).toEqual(t.Style.default().margin.bottom);
    }

    // FilterPills: container height stays exact 34dp, inner visual pill stays 34dp, interactive pill >= 44x44dp
    const pillsStyle = mock.getNodeStyle(pillsContainer!) as TaffyStyleFull;
    expect(pillsStyle.size.height).toEqual(t.Dimension.length(34));
    const [, pill0, pill1] = mock.core.engine.children(pillsContainer!);
    for (const pillNode of [pill0!, pill1!]) {
      const st = mock.getNodeStyle(pillNode) as TaffyStyleFull;
      expect(st.minSize.width).toEqual(t.Dimension.length(44));
      expect(st.minSize.height).toEqual(t.Dimension.length(44));
      expect(st.size.height).toEqual(t.Dimension.length(44));
      expect(mock.getNodeStyle(pillsContainer!)?.alignItems).toEqual(t.AlignItems.Center);
      expect(st.margin.top).toEqual(t.Style.default().margin.top);
      expect(st.margin.bottom).toEqual(t.Style.default().margin.bottom);
      const innerVisualPill = mock.core.engine.children(pillNode)[0]!;
      const innerStyle = mock.getNodeStyle(innerVisualPill) as TaffyStyleFull;
      expect(innerStyle.size.height).toEqual(t.Dimension.length(34));
    }

    app.unmount();
    flushDeferredDisposals();
    assertZeroLeaks(mock);
  });
});

describe('Badge and Chip primitives', () => {
  test('Badge supports dot, numeric/text tones, overlay translucent badge, icon, and zero leaks', () => {
    const { mock, root } = setupMockCore();
    const { boundSpecs, updatedSpecs } = installMockText(mock);

    const paletteSig = signal<ThemePalette>(LIGHT_PALETTE);
    const toneSig = signal<BadgeTone | undefined>('overlay');
    const textSig = signal<string | number | undefined>(0);
    const dotSig = signal(false);

    const app = mountLimApp(
      (s) =>
        Badge(s, {
          text: textSig,
          dot: dotSig,
          tone: toneSig,
          icon: 'play',
          palette: paletteSig,
        }),
      { viewport: 0, root },
    );

    const badgeNode = mock.core.engine.children(root)[0]!;
    // Overlay tone uses #0e0f12b8 bg + #ffffff text, SelfRRect(6), and renders numeric `0`
    expect(mock.getNodeVisual(badgeNode)?.shape).toEqual({
      kind: NodeShapeKind.SelfRRect,
      radius: 6,
    });
    expect(firstShapeColor(mock.getNodeVisual(badgeNode)?.underlay)).toEqual(color4f('#0e0f12b8'));
    expect(boundSpecs[0]!.text).toBe('0');
    expect(boundSpecs[0]!.color).toEqual(color4f('#ffffff'));

    // Switch to accent tone & dark palette -> capsule SelfRRect(9999)
    batch(() => {
      toneSig('accent');
      textSig('99+');
      paletteSig(DARK_PALETTE);
    });
    expect(mock.getNodeVisual(badgeNode)?.shape).toEqual({
      kind: NodeShapeKind.SelfRRect,
      radius: 9999,
    });
    expect(firstShapeColor(mock.getNodeVisual(badgeNode)?.underlay)).toEqual(
      color4f(DARK_PALETTE.cta),
    );
    expect(updatedSpecs[updatedSpecs.length - 1]!.text).toBe('99+');

    // Switch to red dot mode (clears text & icon children, uses 8x8 RRect)
    batch(() => {
      toneSig(undefined);
      dotSig(true);
    });
    expect(mock.core.engine.children(badgeNode)).toHaveLength(0);
    const dotStyle = mock.getNodeStyle(badgeNode) as TaffyStyleFull;
    expect(dotStyle.size.width).toEqual(mock.core.taffy.Dimension.length(8));
    expect(dotStyle.size.height).toEqual(mock.core.taffy.Dimension.length(8));
    expect(firstShapeColor(mock.getNodeVisual(badgeNode)?.underlay)).toEqual(
      color4f(DARK_PALETTE.danger),
    );

    app.unmount();
    flushDeferredDisposals();
    assertZeroLeaks(mock);
  });

  test('Chip toggles selected/unselected styles, touch hit area, tactile hover/press, disabled, and zero leaks', () => {
    const { mock, root } = setupMockCore();
    const a11yNodes = installMockA11y();
    const motion = installMockMotion(mock);
    const interactions = createAppInteractions();

    const selectedSig = signal(false);
    const disabledSig = signal(false);
    const reducedSig = signal(false);
    const paletteSig = signal<ThemePalette>(LIGHT_PALETTE);
    let clicks = 0;

    const app = mountLimApp(
      (s) =>
        Chip(s, {
          label: '热门',
          selected: selectedSig,
          disabled: disabledSig,
          icon: 'sparkles',
          trailingIcon: 'close',
          palette: paletteSig,
          interactions: interactions.registry,
          reduced: reducedSig,
          onClick: () => {
            clicks++;
            selectedSig(!selectedSig());
          },
        }),
      { viewport: 0, root },
    );

    const outerNode = mock.core.engine.children(root)[0]!;
    const outerStyle = mock.getNodeStyle(outerNode) as TaffyStyleFull;
    expect(outerStyle.minSize.height).toEqual(mock.core.taffy.Dimension.length(44));

    const pillNode = mock.core.engine.children(outerNode)[0]!;
    const pillVis = mock.getNodeVisual(pillNode)!;
    expect(pillVis.shape).toEqual({ kind: NodeShapeKind.SelfRRect, radius: 9999 });
    expect((pillVis.underlay?.[1] as ShapeDrawOp | undefined)?.geometry).toEqual({
      kind: NodeShapeKind.SelfRRect,
      radius: 9999,
      inset: 0.5,
    });
    expect(firstShapeColor(pillVis.underlay)).toEqual(color4f(LIGHT_PALETTE.soft));
    expect(a11yNodes.get(outerNode)).toMatchObject({
      role: A11yRole.Button,
      label: '热门',
      selected: false,
      disabled: false,
    });

    // Hover tints background to palette.hover and triggers tactile hover scale (1.009)
    interactions.bridge.dispatchNodeHover(outerNode);
    flushAll();
    expect(firstShapeColor(mock.getNodeVisual(pillNode)?.underlay)).toEqual(
      color4f(LIGHT_PALETTE.hover),
    );
    expect(motion.calls.some((c) => c.endsWith(':1.009,1.009,0,0'))).toBe(true);

    // Press dims opacity and triggers tactile press scale (0.984)
    interactions.bridge.dispatchNodePress(outerNode, true);
    flushAll();
    expect(mock.getNodeVisual(outerNode)?.layer?.opacity).toBe(0.84);
    expect(motion.calls.some((c) => c.endsWith(':0.984,0.984,0,0'))).toBe(true);
    interactions.bridge.dispatchNodePress(outerNode, false);
    interactions.bridge.dispatchNodeHover([]);
    flushAll();

    // Click selects chip -> bg becomes cta
    expect(interactions.bridge.dispatchNodeClick(outerNode)).toBe(true);
    expect(clicks).toBe(1);
    expect(selectedSig()).toBe(true);
    expect(firstShapeColor(mock.getNodeVisual(pillNode)?.underlay)).toEqual(
      color4f(LIGHT_PALETTE.cta),
    );
    expect(a11yNodes.get(outerNode)?.selected).toBe(true);

    // Disabled blocks click and lowers opacity to 0.45
    disabledSig(true);
    flushAll();
    expect(mock.getNodeVisual(outerNode)?.layer?.opacity).toBe(0.45);
    interactions.bridge.dispatchNodeClick(outerNode);
    expect(clicks).toBe(1);

    // Dark theme update & reducedMotion snap
    disabledSig(false);
    reducedSig(true);
    paletteSig(DARK_PALETTE);
    flushAll();
    expect(firstShapeColor(mock.getNodeVisual(pillNode)?.underlay)).toEqual(
      color4f(DARK_PALETTE.cta),
    );
    expect(motion.calls.some((c) => c.startsWith('snapElastic:'))).toBe(true);

    app.unmount();
    flushDeferredDisposals();
    expect(motion.liveElastics.size).toBe(0);
    assertZeroLeaks(mock);
  });
});

describe('SectionHeader and EmptyState primitives', () => {
  test('SectionHeader renders 18dp bold heading, count badge, subtitle, and ghost action button', () => {
    const { mock, root } = setupMockCore();
    const { boundSpecs } = installMockText(mock);
    const a11yNodes = installMockA11y();
    const interactions = createAppInteractions();

    const paletteSig = signal<ThemePalette>(LIGHT_PALETTE);
    const countSig = signal<number | undefined>(0);
    let actionClicks = 0;

    const app = mountLimApp(
      (s) =>
        SectionHeader(s, {
          title: '最近观看',
          subtitle: '同步云端历史',
          count: countSig,
          actionLabel: '全部',
          actionIcon: 'chevron',
          onAction: () => {
            actionClicks++;
          },
          palette: paletteSig,
          interactions: interactions.registry,
          reduced: () => false,
        }),
      { viewport: 0, root },
    );

    // Heading typography & A11yRole.Heading
    expect(boundSpecs[0]).toMatchObject({
      text: '最近观看',
      fontSize: 18,
      weight: 700,
    });
    const headingSpec = Array.from(a11yNodes.values()).find((n) => n.role === A11yRole.Heading);
    expect(headingSpec).toMatchObject({ role: A11yRole.Heading, label: '最近观看', level: 2 });

    // Count `0` renders in Badge
    expect(boundSpecs.some((s) => s.text === '0')).toBe(true);
    expect(boundSpecs.some((s) => s.text === '同步云端历史')).toBe(true);
    expect(boundSpecs.some((s) => s.text === '全部')).toBe(true);

    // Click right ghost action button
    const headerRow = mock.core.engine.children(root)[0]!;
    const [, actionBtn] = mock.core.engine.children(headerRow);
    expect(interactions.bridge.dispatchNodeClick(actionBtn!)).toBe(true);
    expect(actionClicks).toBe(1);

    // Switch palette and clear count
    batch(() => {
      paletteSig(DARK_PALETTE);
      countSig(undefined);
    });

    app.unmount();
    flushDeferredDisposals();
    assertZeroLeaks(mock);

    // Static fallback without interactions registry
    const appStatic = mountLimApp(
      (s) =>
        SectionHeader(s, {
          title: '推荐',
          actionLabel: '更多',
          actionIcon: 'chevron',
          palette: () => DARK_PALETTE,
        }),
      { viewport: 0, root },
    );
    appStatic.unmount();
    flushDeferredDisposals();
    assertZeroLeaks(mock);
  });

  test('EmptyState renders medallion icon, title, description, primary & secondary actions, and cleans up with zero leaks', () => {
    const { mock, root } = setupMockCore();
    const { boundSpecs } = installMockText(mock);
    const a11yNodes = installMockA11y();
    const interactions = createAppInteractions();

    const paletteSig = signal<ThemePalette>(LIGHT_PALETTE);
    const descSig = signal<string | undefined>('暂无收藏视频，去首页发现喜欢的作品吧');
    let primaryClicks = 0;
    let secondaryClicks = 0;

    const app = mountLimApp(
      (s) =>
        EmptyState(s, {
          icon: 'favorites',
          title: '收藏夹空空如也',
          description: descSig,
          actionLabel: '去逛逛',
          onAction: () => {
            primaryClicks++;
          },
          secondaryActionLabel: '重试',
          onSecondaryAction: () => {
            secondaryClicks++;
          },
          palette: paletteSig,
          interactions: interactions.registry,
          reduced: () => false,
        }),
      { viewport: 0, root },
    );

    expect(boundSpecs.some((s) => s.text === '收藏夹空空如也')).toBe(true);
    expect(boundSpecs.some((s) => s.text === '暂无收藏视频，去首页发现喜欢的作品吧')).toBe(true);

    const headingSpec = Array.from(a11yNodes.values()).find((n) => n.role === A11yRole.Heading);
    expect(headingSpec).toMatchObject({ role: A11yRole.Heading, label: '收藏夹空空如也' });

    const container = mock.core.engine.children(root)[0]!;
    const children = mock.core.engine.children(container);
    // medallion, title, description, actionsRow
    expect(children).toHaveLength(4);
    const [medallion, , , actionsRow] = children;
    expect(mock.getNodeVisual(medallion!)?.shape?.kind).toBe(NodeShapeKind.RRect);

    const [primaryBtn, secondaryBtn] = mock.core.engine.children(actionsRow!);
    expect(interactions.bridge.dispatchNodeClick(primaryBtn!)).toBe(true);
    expect(interactions.bridge.dispatchNodeClick(secondaryBtn!)).toBe(true);
    expect(primaryClicks).toBe(1);
    expect(secondaryClicks).toBe(1);

    // Dark theme + hide description reactively
    batch(() => {
      paletteSig(DARK_PALETTE);
      descSig(undefined);
    });
    expect(mock.core.engine.children(container)).toHaveLength(3);

    app.unmount();
    flushDeferredDisposals();
    assertZeroLeaks(mock);

    // Minimal EmptyState (title only)
    const appMinimal = mountLimApp(
      (s) =>
        EmptyState(s, {
          title: '暂无内容',
          palette: () => DARK_PALETTE,
          interactions: interactions.registry,
          reduced: () => true,
        }),
      { viewport: 0, root },
    );
    expect(mock.core.engine.children(mock.core.engine.children(root)[0]!)).toHaveLength(1);
    appMinimal.unmount();
    flushDeferredDisposals();
    assertZeroLeaks(mock);

    // Compact 0.4.0 library EmptyState with minHeight + subtle unboxed icon
    const minHSig = signal(320);
    const appCompact = mountLimApp(
      (s) =>
        EmptyState(s, {
          icon: 'downloads',
          title: '还没有离线缓存',
          description: '在视频详情页可将喜欢的视频缓存到本地',
          minHeight: minHSig,
          compact: true,
          iconTone: 'subtle',
          palette: () => LIGHT_PALETTE,
          interactions: interactions.registry,
          reduced: () => false,
        }),
      { viewport: 0, root },
    );
    const compactContainer = mock.core.engine.children(root)[0]!;
    const compactStyle = mock.getNodeStyle(compactContainer) as TaffyStyleFull;
    expect(compactStyle.minSize.height).toEqual(mock.core.taffy.Dimension.length(320));
    const compactChildren = mock.core.engine.children(compactContainer);
    // Direct Icon (no circular medallion RRect wrapper), title, description
    expect(compactChildren).toHaveLength(3);
    expect(mock.getNodeVisual(compactChildren[0]!)?.underlay).toBeUndefined();
    expect(
      boundSpecs.some((s) => s.text === '还没有离线缓存' && s.fontSize === 14 && s.weight === 400),
    ).toBe(true);

    minHSig(380);
    flushAll();
    expect((mock.getNodeStyle(compactContainer) as TaffyStyleFull).minSize.height).toEqual(
      mock.core.taffy.Dimension.length(380),
    );

    appCompact.unmount();
    flushDeferredDisposals();
    assertZeroLeaks(mock);
  });
});

describe('Wave 3.1-C pure UI primitives', () => {
  test('Divider renders flow and absoluteTop hairlines with inset, verticalMargin, custom color, and zero leaks', () => {
    const { mock, root } = setupMockCore();
    const t = mock.core.taffy;
    const paletteSig = signal<ThemePalette>(LIGHT_PALETTE);
    const insetSig = signal(0);
    const marginSig = signal(8);

    const app = mountLimApp(
      (s) =>
        Divider(s, {
          palette: paletteSig,
          inset: insetSig,
          verticalMargin: marginSig,
          thickness: 2,
        }),
      { viewport: 0, root },
    );

    const flowNode = mock.core.engine.children(root)[0]!;
    const flowStyle = mock.getNodeStyle(flowNode) as TaffyStyleFull;
    expect(flowStyle.size.width).toEqual(t.Dimension.percent(1));
    expect(flowStyle.size.height).toEqual(t.Dimension.length(2));
    expect(flowStyle.margin.top).toEqual(t.LengthPercentageAuto.length(8));
    expect(flowStyle.margin.bottom).toEqual(t.LengthPercentageAuto.length(8));
    expect(firstShapeColor(mock.getNodeVisual(flowNode)?.content)).toEqual(
      color4f(LIGHT_PALETTE.line),
    );

    // Reactive inset switches flow divider to Stretch + horizontal margins; palette updates color
    batch(() => {
      insetSig(16);
      paletteSig(DARK_PALETTE);
    });
    const insetStyle = mock.getNodeStyle(flowNode) as TaffyStyleFull;
    expect(insetStyle.alignSelf).toBe(t.AlignItems.Stretch);
    expect(insetStyle.margin.left).toEqual(t.LengthPercentageAuto.length(16));
    expect(insetStyle.margin.right).toEqual(t.LengthPercentageAuto.length(16));
    expect(firstShapeColor(mock.getNodeVisual(flowNode)?.content)).toEqual(
      color4f(DARK_PALETTE.line),
    );

    app.unmount();
    flushDeferredDisposals();
    assertZeroLeaks(mock);

    // Static absoluteTop mode with explicit custom color
    const customColor = color4f('#ff000080');
    const appAbs = mountLimApp(
      (s) =>
        Divider(s, {
          palette: fixed(LIGHT_PALETTE),
          inset: fixed(12),
          position: 'absoluteTop',
          color: fixed(customColor),
        }),
      { viewport: 0, root },
    );

    const absNode = mock.core.engine.children(root)[0]!;
    const absStyle = mock.getNodeStyle(absNode) as TaffyStyleFull;
    expect(absStyle.position).toBe(t.Position.Absolute);
    expect(absStyle.inset.left).toEqual(t.LengthPercentageAuto.length(12));
    expect(absStyle.inset.right).toEqual(t.LengthPercentageAuto.length(12));
    expect(absStyle.inset.top).toEqual(t.LengthPercentageAuto.length(0));
    expect(absStyle.size.height).toEqual(t.Dimension.length(1));
    expect(firstShapeColor(mock.getNodeVisual(absNode)?.content)).toEqual(customColor);
    expect(observedLayoutCount()).toBe(0);

    appAbs.unmount();
    flushDeferredDisposals();
    assertZeroLeaks(mock);
  });

  test('IconActionButton uses SelfRRect with zero layout observers, supports all 5 tones, onTrigger anchor, and disabled/reduced states', () => {
    const { mock, root } = setupMockCore();
    const a11yNodes = installMockA11y();
    const interactions = createAppInteractions();
    const t = mock.core.taffy;

    const paletteSig = signal<ThemePalette>(LIGHT_PALETTE);
    const toneSig = signal<IconActionButtonTone>('ghost');
    const activeSig = signal(false);
    const disabledSig = signal(false);
    const reducedSig = signal(false);
    let clicks = 0;
    const anchors: Array<readonly [number, number, number, number]> = [];

    const app = mountLimApp(
      (s) =>
        IconActionButton(s, {
          icon: fixed('more'),
          size: fixed(44),
          visualSize: fixed(34),
          iconSize: fixed(18),
          tone: toneSig,
          active: activeSig,
          disabled: disabledSig,
          label: fixed('更多操作'),
          palette: paletteSig,
          reduced: reducedSig,
          interactions: interactions.registry,
          onClick: () => {
            clicks++;
          },
          onTrigger: (anchor) => {
            anchors.push(anchor);
          },
        }),
      { viewport: 0, root },
    );

    expect(observedLayoutCount()).toBe(0);
    const outerNode = mock.core.engine.children(root)[0]!;
    const surfaceNode = mock.core.engine.children(outerNode)[0]!;

    const outerStyle = mock.getNodeStyle(outerNode) as TaffyStyleFull;
    expect(outerStyle.size.width).toEqual(t.Dimension.length(44));
    expect(outerStyle.size.height).toEqual(t.Dimension.length(44));
    const surfaceStyle = mock.getNodeStyle(surfaceNode) as TaffyStyleFull;
    expect(surfaceStyle.size.width).toEqual(t.Dimension.length(34));
    expect(surfaceStyle.size.height).toEqual(t.Dimension.length(34));

    // Uses native SelfRRect(visualSize / 2 = 17)
    expect(mock.getNodeVisual(surfaceNode)?.shape).toEqual({
      kind: NodeShapeKind.SelfRRect,
      radius: 17,
    });
    expect(a11yNodes.get(outerNode)).toMatchObject({
      role: A11yRole.Button,
      label: '更多操作',
      selected: false,
      disabled: false,
    });

    // Click triggers both onClick and onTrigger with measured anchor box
    expect(interactions.bridge.dispatchNodeClick(outerNode)).toBe(true);
    expect(clicks).toBe(1);
    expect(anchors).toEqual([[0, 0, 100, 100]]);

    // Hover adds hover background on ghost; reducedMotion suppresses hover tint
    interactions.bridge.dispatchNodeHover(outerNode);
    flushAll();
    expect(firstShapeColor(mock.getNodeVisual(surfaceNode)?.underlay)).toEqual(
      color4f(LIGHT_PALETTE.hover),
    );
    reducedSig(true);
    flushAll();
    expect(mock.getNodeVisual(surfaceNode)?.underlay).toBeUndefined();
    reducedSig(false);
    interactions.bridge.dispatchNodeHover([]);
    flushAll();

    // Soft, surface, overlay, danger tones + active state
    toneSig('soft');
    flushAll();
    expect(firstShapeColor(mock.getNodeVisual(surfaceNode)?.underlay)).toEqual(
      color4f(LIGHT_PALETTE.soft),
    );
    expect((mock.getNodeVisual(surfaceNode)?.underlay?.[1] as ShapeDrawOp)?.geometry).toEqual({
      kind: NodeShapeKind.SelfRRect,
      radius: 17,
      inset: 0.5,
    });

    activeSig(true);
    flushAll();
    expect(firstShapeColor(mock.getNodeVisual(surfaceNode)?.underlay)).toEqual(
      color4f(LIGHT_PALETTE.cta),
    );
    expect(a11yNodes.get(outerNode)?.selected).toBe(true);

    activeSig(false);
    toneSig('surface');
    flushAll();
    expect(firstShapeColor(mock.getNodeVisual(surfaceNode)?.underlay)).toEqual(
      color4f(LIGHT_PALETTE.surface),
    );

    toneSig('overlay');
    flushAll();
    expect(firstShapeColor(mock.getNodeVisual(surfaceNode)?.underlay)).toEqual(
      color4f('#0e0f12', 156 / 255),
    );

    toneSig('danger');
    paletteSig(DARK_PALETTE);
    flushAll();
    expect(firstShapeColor(mock.getNodeVisual(surfaceNode)?.underlay)).toEqual(
      color4f(DARK_PALETTE.danger, 28 / 255),
    );

    // Disabled dims opacity and blocks triggers
    disabledSig(true);
    flushAll();
    expect(mock.getNodeVisual(outerNode)?.layer?.opacity).toBe(0.42);
    interactions.bridge.dispatchNodeClick(outerNode);
    expect(clicks).toBe(1);
    expect(anchors).toHaveLength(1);

    app.unmount();
    flushDeferredDisposals();
    expect(observedLayoutCount()).toBe(0);
    assertZeroLeaks(mock);
  });

  test('C1-07: IconActionButton enforces >= 44dp outer hit box while preserving smaller visual surface and blocking style.size shrink', () => {
    const { mock, root } = setupMockCore();
    const interactions = createAppInteractions();
    const t = mock.core.taffy;

    // 1. size: 32 without visualSize -> outer >= 44x44 (with minSize 44x44), inner visual == 32x32
    const appCompact = mountLimApp(
      (s) =>
        IconActionButton(s, {
          icon: fixed('more'),
          size: fixed(32),
          label: fixed('紧凑操作'),
          palette: fixed(LIGHT_PALETTE),
          reduced: () => false,
          interactions: interactions.registry,
        }),
      { viewport: 0, root },
    );

    const outerCompact = mock.core.engine.children(root)[0]!;
    const surfaceCompact = mock.core.engine.children(outerCompact)[0]!;
    const outerCompactStyle = mock.getNodeStyle(outerCompact) as TaffyStyleFull;
    const surfaceCompactStyle = mock.getNodeStyle(surfaceCompact) as TaffyStyleFull;

    expect(outerCompactStyle.size.width).toEqual(t.Dimension.length(44));
    expect(outerCompactStyle.size.height).toEqual(t.Dimension.length(44));
    expect(outerCompactStyle.minSize.width).toEqual(t.Dimension.length(44));
    expect(outerCompactStyle.minSize.height).toEqual(t.Dimension.length(44));
    expect(surfaceCompactStyle.size.width).toEqual(t.Dimension.length(32));
    expect(surfaceCompactStyle.size.height).toEqual(t.Dimension.length(32));
    expect(mock.getNodeVisual(surfaceCompact)?.shape).toEqual({
      kind: NodeShapeKind.SelfRRect,
      radius: 16,
    });

    appCompact.unmount();
    flushDeferredDisposals();

    // 2. props.style.size < 44 cannot shrink outer hit box below 44dp; >= 44dp override is preserved
    const appOverride = mountLimApp(
      (s) =>
        IconActionButton(s, {
          icon: fixed('back'),
          size: fixed(30),
          label: fixed('返回'),
          palette: fixed(LIGHT_PALETTE),
          reduced: () => false,
          interactions: interactions.registry,
          style: fixed({
            size: {
              width: t.Dimension.length(28),
              height: t.Dimension.length(48),
            },
          }),
        }),
      { viewport: 0, root },
    );

    const outerOverride = mock.core.engine.children(root)[0]!;
    const surfaceOverride = mock.core.engine.children(outerOverride)[0]!;
    const outerOverrideStyle = mock.getNodeStyle(outerOverride) as TaffyStyleFull;
    const surfaceOverrideStyle = mock.getNodeStyle(surfaceOverride) as TaffyStyleFull;

    expect(outerOverrideStyle.size.width).toEqual(t.Dimension.length(44));
    expect(outerOverrideStyle.size.height).toEqual(t.Dimension.length(48));
    expect(outerOverrideStyle.minSize.width).toEqual(t.Dimension.length(44));
    expect(outerOverrideStyle.minSize.height).toEqual(t.Dimension.length(44));
    expect(surfaceOverrideStyle.size.width).toEqual(t.Dimension.length(30));
    expect(surfaceOverrideStyle.size.height).toEqual(t.Dimension.length(30));

    appOverride.unmount();
    flushDeferredDisposals();
    assertZeroLeaks(mock);
  });

  test('PillButton renders all 5 variants with SelfRRect capsule, leading/trailing icons, hitHeight, maxWidth ellipsis, and anchor trigger', () => {
    const { mock, root } = setupMockCore();
    const { boundSpecs } = installMockText(mock);
    const a11yNodes = installMockA11y();
    const interactions = createAppInteractions();
    const t = mock.core.taffy;

    const paletteSig = signal<ThemePalette>(LIGHT_PALETTE);
    const variantSig = signal<PillButtonVariant>('outlined');
    const activeSig = signal(false);
    const disabledSig = signal(false);
    const reducedSig = signal(false);
    const trailingSig = signal<IconName | null>('down');
    let clicks = 0;
    const anchors: Array<readonly [number, number, number, number]> = [];

    const app = mountLimApp(
      (s) =>
        PillButton(s, {
          label: fixed('全部分区'),
          leadingIcon: fixed('search'),
          trailingIcon: trailingSig,
          variant: variantSig,
          active: activeSig,
          disabled: disabledSig,
          height: fixed(34),
          hitHeight: fixed(44),
          minWidth: fixed(80),
          maxWidth: fixed(180),
          paddingX: fixed(14),
          palette: paletteSig,
          reduced: reducedSig,
          interactions: interactions.registry,
          a11yLabel: fixed('筛选分区'),
          onClick: () => {
            clicks++;
          },
          onTrigger: (anchor) => {
            anchors.push(anchor);
          },
        }),
      { viewport: 0, root },
    );

    expect(observedLayoutCount()).toBe(0);
    const outerNode = mock.core.engine.children(root)[0]!;
    const pillNode = mock.core.engine.children(outerNode)[0]!;

    const outerStyle = mock.getNodeStyle(outerNode) as TaffyStyleFull;
    expect(outerStyle.minSize.height).toEqual(t.Dimension.length(44));
    expect(outerStyle.minSize.width).toEqual(t.Dimension.length(80));
    expect(outerStyle.maxSize.width).toEqual(t.Dimension.length(180));

    const pillStyle = mock.getNodeStyle(pillNode) as TaffyStyleFull;
    expect(pillStyle.size.height).toEqual(t.Dimension.length(34));
    expect(mock.getNodeVisual(pillNode)?.shape).toEqual({
      kind: NodeShapeKind.SelfRRect,
      radius: 9999,
    });
    // Outlined inactive has 1dp SelfRRect stroke
    expect((mock.getNodeVisual(pillNode)?.underlay?.[0] as ShapeDrawOp)?.geometry).toEqual({
      kind: NodeShapeKind.SelfRRect,
      radius: 9999,
      inset: 0.5,
    });

    // Constrained maxWidth enables native ellipsis
    expect(boundSpecs[0]).toMatchObject({
      text: '全部分区',
      ellipsis: '…',
      maxLines: 1,
    });
    expect(a11yNodes.get(outerNode)).toMatchObject({
      role: A11yRole.Button,
      label: '筛选分区',
      selected: false,
      disabled: false,
    });

    // Leading icon + text + trailing icon = 3 children
    expect(mock.core.engine.children(pillNode)).toHaveLength(3);
    trailingSig(null);
    flushAll();
    expect(mock.core.engine.children(pillNode)).toHaveLength(2);

    // Click triggers both callbacks
    expect(interactions.bridge.dispatchNodeClick(outerNode)).toBe(true);
    expect(clicks).toBe(1);
    expect(anchors).toEqual([[0, 0, 100, 100]]);

    // Exercise soft, filled, danger, ghost + active
    variantSig('soft');
    flushAll();
    expect(firstShapeColor(mock.getNodeVisual(pillNode)?.underlay)).toEqual(
      color4f(LIGHT_PALETTE.soft),
    );
    activeSig(true);
    flushAll();
    expect(firstShapeColor(mock.getNodeVisual(pillNode)?.underlay)).toEqual(
      color4f(LIGHT_PALETTE.cta),
    );

    variantSig('filled');
    paletteSig(DARK_PALETTE);
    flushAll();
    expect(firstShapeColor(mock.getNodeVisual(pillNode)?.underlay)).toEqual(
      color4f(DARK_PALETTE.cta),
    );

    variantSig('danger');
    flushAll();
    expect(firstShapeColor(mock.getNodeVisual(pillNode)?.underlay)).toEqual(
      color4f(DARK_PALETTE.danger, 48 / 255),
    );

    activeSig(false);
    variantSig('ghost');
    flushAll();
    expect(mock.getNodeVisual(pillNode)?.underlay).toBeUndefined();

    // Disabled blocks triggers
    disabledSig(true);
    flushAll();
    expect(mock.getNodeVisual(outerNode)?.layer?.opacity).toBe(0.45);
    interactions.bridge.dispatchNodeClick(outerNode);
    expect(clicks).toBe(1);

    app.unmount();
    flushDeferredDisposals();
    expect(observedLayoutCount()).toBe(0);
    assertZeroLeaks(mock);
  });

  test('ProgressBar clamps progress, uses SelfRRect + percentage fill with zero observers, and supports all tones', () => {
    const { mock, root } = setupMockCore();
    const t = mock.core.taffy;
    const paletteSig = signal<ThemePalette>(LIGHT_PALETTE);
    const progressSig = signal(0.65);
    const toneSig = signal<ProgressBarTone>('accent');
    const heightSig = signal(6);

    const app = mountLimApp(
      (s) =>
        ProgressBar(s, {
          progress: progressSig,
          height: heightSig,
          tone: toneSig,
          palette: paletteSig,
        }),
      { viewport: 0, root },
    );

    expect(observedLayoutCount()).toBe(0);
    const trackNode = mock.core.engine.children(root)[0]!;
    const fillNode = mock.core.engine.children(trackNode)[0]!;

    const trackStyle = mock.getNodeStyle(trackNode) as TaffyStyleFull;
    expect(trackStyle.size.width).toEqual(t.Dimension.percent(1));
    expect(trackStyle.size.height).toEqual(t.Dimension.length(6));
    expect(mock.getNodeVisual(trackNode)?.shape).toEqual({
      kind: NodeShapeKind.SelfRRect,
      radius: 3,
    });
    expect(mock.getNodeVisual(trackNode)?.clip).toBe(ClipScope.Children);
    expect(firstShapeColor(mock.getNodeVisual(trackNode)?.underlay)).toEqual(
      color4f(LIGHT_PALETTE.soft),
    );

    const fillStyle = mock.getNodeStyle(fillNode) as TaffyStyleFull;
    expect(fillStyle.size.width).toEqual(t.Dimension.percent(0.65));
    expect(mock.getNodeVisual(fillNode)?.shape).toEqual({
      kind: NodeShapeKind.SelfRRect,
      radius: 3,
    });
    expect(firstShapeColor(mock.getNodeVisual(fillNode)?.content)).toEqual(
      color4f(LIGHT_PALETTE.accent),
    );

    // Clamp > 1 -> 1.0, switch to warning tone
    batch(() => {
      progressSig(1.8);
      toneSig('warning');
    });
    expect((mock.getNodeStyle(fillNode) as TaffyStyleFull).size.width).toEqual(
      t.Dimension.percent(1),
    );
    expect(firstShapeColor(mock.getNodeVisual(fillNode)?.content)).toEqual(
      color4f(LIGHT_PALETTE.danger),
    );

    // Clamp < 0 / NaN -> 0% with empty fill content; overlay tone uses translucent dark track
    batch(() => {
      progressSig(-0.5);
      toneSig('overlay');
      paletteSig(DARK_PALETTE);
    });
    expect((mock.getNodeStyle(fillNode) as TaffyStyleFull).size.width).toEqual(
      t.Dimension.percent(0),
    );
    expect(mock.getNodeVisual(fillNode)?.content).toEqual([]);
    expect(firstShapeColor(mock.getNodeVisual(trackNode)?.underlay)).toEqual(color4f('#0e0f1294'));

    app.unmount();
    flushDeferredDisposals();
    expect(observedLayoutCount()).toBe(0);
    assertZeroLeaks(mock);
  });

  test('CoverOverlayBadge renders SelfRRect badge, optional live dot, absolute corner position, and tones', () => {
    const { mock, root } = setupMockCore();
    const { boundSpecs, updatedSpecs } = installMockText(mock);
    const t = mock.core.taffy;

    const textSig = signal('04:20');
    const toneSig = signal<CoverOverlayBadgeTone>('dark');
    const dotSig = signal<string | null>(null);

    const app = mountLimApp(
      (s) =>
        CoverOverlayBadge(s, {
          text: textSig,
          tone: toneSig,
          dotColor: dotSig,
          position: { right: 6, bottom: 9 },
        }),
      { viewport: 0, root },
    );

    expect(observedLayoutCount()).toBe(0);
    const badgeNode = mock.core.engine.children(root)[0]!;
    const badgeStyle = mock.getNodeStyle(badgeNode) as TaffyStyleFull;
    expect(badgeStyle.position).toBe(t.Position.Absolute);
    expect(badgeStyle.inset.right).toEqual(t.LengthPercentageAuto.length(6));
    expect(badgeStyle.inset.bottom).toEqual(t.LengthPercentageAuto.length(9));
    expect(mock.getNodeVisual(badgeNode)?.shape).toEqual({
      kind: NodeShapeKind.SelfRRect,
      radius: 6,
    });
    expect(mock.getNodeVisual(badgeNode)?.hit).toBe(HitMode.IgnoreSubtree);
    expect(mock.core.engine.children(badgeNode)).toHaveLength(1);
    expect(boundSpecs[0]).toMatchObject({ text: '04:20', fontSize: 11 });

    // Adding dotColor mounts SelfRRect(3) dot before text; switching to danger updates background
    batch(() => {
      textSig('直播中');
      dotSig('#fb5a7a');
      toneSig('danger');
    });
    expect(mock.core.engine.children(badgeNode)).toHaveLength(2);
    const dotNode = mock.core.engine.children(badgeNode)[0]!;
    expect(mock.getNodeVisual(dotNode)?.shape).toEqual({
      kind: NodeShapeKind.SelfRRect,
      radius: 3,
    });
    expect(firstShapeColor(mock.getNodeVisual(dotNode)?.content)).toEqual(color4f('#fb5a7a'));
    expect(updatedSpecs[updatedSpecs.length - 1]?.text).toBe('直播中');

    app.unmount();
    flushDeferredDisposals();
    expect(observedLayoutCount()).toBe(0);
    assertZeroLeaks(mock);
  });

  test('createDisclosureMotion drives 160ms fade + slideY, unmounts via onSettled, retargets mid-exit, and respects reducedMotion', () => {
    const { mock } = setupMockCore();

    // 1. Mock fallback tween path (deterministic stepping via stepMockTweens)
    const openSig = signal(false);
    const reducedSig = signal(false);
    const s1 = createScope();

    const disclosure = createDisclosureMotion(s1, {
      open: openSig,
      reduced: reducedSig,
    });

    expect(disclosure.mounted()).toBe(false);
    expect(disclosure.isActive()).toBe(false);
    expect(mock.core.engine.getSlot(disclosure.opacitySlot)).toBe(0);
    expect(mock.core.engine.getSlot(disclosure.transformSlot)).toEqual([
      1, 0, 0, 0, 1, -6, 0, 0, 1,
    ]);

    // Open -> mounts immediately and animates over 160ms
    openSig(true);
    expect(disclosure.mounted()).toBe(true);
    expect(disclosure.isActive()).toBe(true);

    stepMockTweens(0.08);
    const midOpacity = mock.core.engine.getSlot(disclosure.opacitySlot);
    const midMatrix = mock.core.engine.getSlot(disclosure.transformSlot);
    expect(midOpacity).toBeGreaterThan(0);
    expect(midOpacity).toBeLessThan(1);
    expect(midMatrix[5]).toBeGreaterThan(-6);
    expect(midMatrix[5]).toBeLessThan(0);

    stepMockTweens(0.1);
    expect(disclosure.mounted()).toBe(true);
    expect(disclosure.isActive()).toBe(false);
    expect(mock.core.engine.getSlot(disclosure.opacitySlot)).toBe(1);
    expect(mock.core.engine.getSlot(disclosure.transformSlot)).toEqual([1, 0, 0, 0, 1, 0, 0, 0, 1]);

    // Close -> stays mounted during exit, then mid-exit interruption smoothly retargets to open
    openSig(false);
    expect(disclosure.mounted()).toBe(true);
    expect(disclosure.isActive()).toBe(true);
    stepMockTweens(0.08);
    expect(disclosure.mounted()).toBe(true);
    const closingOpacity = mock.core.engine.getSlot(disclosure.opacitySlot);
    expect(closingOpacity).toBeGreaterThan(0);
    expect(closingOpacity).toBeLessThan(1);

    openSig(true);
    expect(disclosure.mounted()).toBe(true);
    expect(disclosure.isActive()).toBe(true);
    // Starting from live closingOpacity without resetting to 0
    expect(mock.core.engine.getSlot(disclosure.opacitySlot)).toBeCloseTo(closingOpacity, 5);
    stepMockTweens(0.2);
    expect(disclosure.mounted()).toBe(true);
    expect(disclosure.isActive()).toBe(false);
    expect(mock.core.engine.getSlot(disclosure.opacitySlot)).toBe(1);

    // Full exit unmounts strictly via onSettled
    openSig(false);
    expect(disclosure.mounted()).toBe(true);
    stepMockTweens(0.08);
    expect(disclosure.mounted()).toBe(true);
    stepMockTweens(0.12);
    expect(disclosure.mounted()).toBe(false);
    expect(disclosure.isActive()).toBe(false);
    expect(mock.core.engine.getSlot(disclosure.opacitySlot)).toBe(0);
    expect(mock.core.engine.getSlot(disclosure.transformSlot)).toEqual([
      1, 0, 0, 0, 1, -6, 0, 0, 1,
    ]);

    // Reduced motion snaps immediately on both open & close
    reducedSig(true);
    openSig(true);
    expect(disclosure.mounted()).toBe(true);
    expect(disclosure.isActive()).toBe(false);
    expect(mock.core.engine.getSlot(disclosure.opacitySlot)).toBe(1);
    expect(mock.core.engine.getSlot(disclosure.transformSlot)).toEqual([1, 0, 0, 0, 1, 0, 0, 0, 1]);

    openSig(false);
    expect(disclosure.mounted()).toBe(false);
    expect(disclosure.isActive()).toBe(false);
    expect(mock.core.engine.getSlot(disclosure.opacitySlot)).toBe(0);

    s1.dispose();
    assertZeroLeaks(mock);

    // 2. Native __lim_motion tween path with versioned settled events
    let nextId = 1;
    let nextRunId = 1;
    const activeIds = new Set<number>();
    const liveTweens = new Set<number>();
    const lastRunById = new Map<number, number>();
    const scalarVals = new Map<number, number>();
    let scalarTweenId = 0;

    g.__lim_motion = {
      createSpring: () => nextId++,
      setSpringTarget() {},
      snapSpring() {},
      impulseSpring() {},
      destroySpring() {},
      createLiquidLens: () => nextId++,
      setLensTarget() {},
      snapLens() {},
      impulseLens() {},
      destroyLiquidLens() {},
      createHero: () => nextId++,
      setHeroState() {},
      impulseHero() {},
      destroyHero() {},
      createElastic: () => nextId++,
      setElasticTarget() {},
      impulseElastic() {},
      snapElastic() {},
      destroyElastic() {},
      createClock: () => nextId++,
      setClockRunning() {},
      destroyClock() {},
      createScalarTween(_slot, params) {
        const id = nextId++;
        scalarTweenId = id;
        liveTweens.add(id);
        scalarVals.set(id, params?.initial ?? 0);
        return id;
      },
      createMatrixTween() {
        const id = nextId++;
        liveTweens.add(id);
        return id;
      },
      startScalarTween(id, target) {
        const runId = nextRunId++;
        lastRunById.set(id, runId);
        activeIds.add(id);
        scalarVals.set(id, target === 1 ? 0.5 : 0.5);
        return runId;
      },
      startMatrixTween(id) {
        const runId = nextRunId++;
        lastRunById.set(id, runId);
        activeIds.add(id);
        return runId;
      },
      snapScalarTween(id, val) {
        activeIds.delete(id);
        scalarVals.set(id, val);
      },
      snapMatrixTween(id) {
        activeIds.delete(id);
      },
      setMatrixTweenPivot() {},
      cancelTween(id) {
        activeIds.delete(id);
      },
      destroyTween(id) {
        if (!liveTweens.delete(id)) throw new Error(`double destroy tween ${id}`);
        activeIds.delete(id);
      },
      getScalarTween: (id) => scalarVals.get(id) ?? 0,
      currentRunId: (id) => lastRunById.get(id) ?? 0,
      isActive: (id) => activeIds.has(id),
      hasActiveAnimations: () => activeIds.size > 0,
    };

    const nativeOpen = signal(true);
    const nativeReduced = signal(false);
    const s2 = createScope();
    const nativeDisc = createDisclosureMotion(s2, {
      open: nativeOpen,
      reduced: nativeReduced,
      slideY: -10,
      durationMs: 200,
    });
    expect(nativeDisc.mounted()).toBe(true);
    expect(nativeDisc.isActive()).toBe(true);

    // Close and deliver native settled event to trigger unmount
    nativeOpen(false);
    const closeRunId = lastRunById.get(scalarTweenId)!;
    expect(nativeDisc.mounted()).toBe(true);
    activeIds.clear();
    dispatchMotionSettledEvents([{ controllerId: scalarTweenId, runId: closeRunId }]);
    expect(nativeDisc.mounted()).toBe(false);
    expect(nativeDisc.isActive()).toBe(false);

    s2.dispose();
    expect(liveTweens.size).toBe(0);
    assertZeroLeaks(mock);
  });

  test('Spinner drives SkSL clock when active & non-reduced, stops clock on inactive/reducedMotion, and disposes with zero leaks', () => {
    const { mock, root } = setupMockCore();
    const t = mock.core.taffy;

    const clockCalls: string[] = [];
    const liveClocks = new Set<number>();
    let clockRunning = false;
    let nextId = 1;

    g.__lim_motion = {
      createSpring: () => nextId++,
      setSpringTarget() {},
      snapSpring() {},
      impulseSpring() {},
      destroySpring() {},
      createLiquidLens: () => nextId++,
      setLensTarget() {},
      snapLens() {},
      impulseLens() {},
      destroyLiquidLens() {},
      createHero: () => nextId++,
      setHeroState() {},
      impulseHero() {},
      destroyHero() {},
      createElastic: () => nextId++,
      setElasticTarget() {},
      impulseElastic() {},
      snapElastic() {},
      destroyElastic() {},
      createClock(_slot, speed) {
        const id = nextId++;
        liveClocks.add(id);
        clockCalls.push(`createClock:${id}:${(speed ?? 1).toFixed(2)}`);
        return id;
      },
      setClockRunning(id, running) {
        clockRunning = running;
        clockCalls.push(`setClockRunning:${id}:${running}`);
      },
      destroyClock(id) {
        if (!liveClocks.delete(id)) throw new Error(`double destroy clock ${id}`);
        clockRunning = false;
        clockCalls.push(`destroyClock:${id}`);
      },
      isActive: () => clockRunning,
      hasActiveAnimations: () => clockRunning,
    };

    const activeSig = signal(true);
    const reducedSig = signal(false);
    const sizeSig = signal(24);
    const paletteSig = signal<ThemePalette>(LIGHT_PALETTE);

    const app = mountLimApp(
      (s) =>
        Spinner(s, {
          size: sizeSig,
          palette: paletteSig,
          active: activeSig,
          reduced: reducedSig,
        }),
      { viewport: 0, root },
    );

    const spinnerNode = mock.core.engine.children(root)[0]!;
    const st = mock.getNodeStyle(spinnerNode) as TaffyStyleFull;
    expect(st.size.width).toEqual(t.Dimension.length(24));
    expect(st.size.height).toEqual(t.Dimension.length(24));
    expect(mock.getNodeVisual(spinnerNode)?.hit).toBe(HitMode.IgnoreSubtree);
    expect(clockCalls).toContain('setClockRunning:1:true');
    expect(clockRunning).toBe(true);

    // Pausing via active=false stops clock immediately (zero idle wakeups)
    activeSig(false);
    expect(clockRunning).toBe(false);
    expect(clockCalls[clockCalls.length - 1]).toBe('setClockRunning:1:false');

    // Re-activating restarts clock
    activeSig(true);
    expect(clockRunning).toBe(true);

    // Enabling reducedMotion stops clock immediately
    reducedSig(true);
    expect(clockRunning).toBe(false);

    // Reactive size & palette updates keep node geometry synced
    batch(() => {
      sizeSig(32);
      paletteSig(DARK_PALETTE);
    });
    const resizedStyle = mock.getNodeStyle(spinnerNode) as TaffyStyleFull;
    expect(resizedStyle.size.width).toEqual(t.Dimension.length(32));
    expect(resizedStyle.size.height).toEqual(t.Dimension.length(32));

    app.unmount();
    flushDeferredDisposals();
    expect(liveClocks.size).toBe(0);
    expect(clockCalls).toContain('destroyClock:1');
    assertZeroLeaks(mock);

    // Fallback mode without __lim_motion
    g.__lim_motion = undefined;
    const appFallback = mountLimApp(
      (s) =>
        Spinner(s, {
          palette: fixed(DARK_PALETTE),
          strokeWidth: fixed(3),
          color: fixed(color4f('#ffffff')),
          reduced: () => false,
        }),
      { viewport: 0, root },
    );
    appFallback.unmount();
    flushDeferredDisposals();
    assertZeroLeaks(mock);
  });
});
