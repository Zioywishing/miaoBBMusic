import { afterEach, describe, expect, test } from 'bun:test';
import { ClipScope, NodeShapeKind, SlotKind } from '@lim/ui-core';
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
import type { ElasticCreateParams, LimMotionGlobal, SpringCreateParams } from '../native/motion';
import { SPRING_PRESETS } from '../theme/motion';
import { DARK_PALETTE, LIGHT_PALETTE, color4f, type ThemePalette } from '../theme/tokens';
import { Badge, Chip, type BadgeTone } from './Badge';
import { EmptyState } from './EmptyState';
import { SectionHeader } from './SectionHeader';
import { Switch } from './Switch';
import { SegmentedControl, Tabs, createTabContentFade, type TabItem } from './Tabs';
import { Text, truncateTextWithEllipsis } from './Text';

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
  const springSlots = new Map<number, SlotHandle<'scalar'>>();
  const elasticSlots = new Map<number, SlotHandle<'matrix'>>();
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
    createClock() {
      return nextId++;
    },
    setClockRunning() {},
    destroyClock() {},
    isActive: () => false,
    hasActiveAnimations: () => false,
  };

  return { calls, liveSprings, liveElastics };
}

function hasLoneSurrogate(str: string): boolean {
  for (let i = 0; i < str.length; i++) {
    const code = str.charCodeAt(i);
    if (code >= 0xd800 && code <= 0xdbff) {
      const next = i + 1 < str.length ? str.charCodeAt(i + 1) : 0;
      if (next < 0xdc00 || next > 0xdfff) return true;
      i++;
    } else if (code >= 0xdc00 && code <= 0xdfff) {
      return true;
    }
  }
  return false;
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
  g.__lim_motion = undefined;
  g.__lim_interactions = undefined;
  g.__lim_text = undefined;
  g.__lim_a11y = undefined;
  g.__lim_core = undefined;
});

describe('Text ellipsis & truncateTextWithEllipsis', () => {
  test('truncateTextWithEllipsis handles CJK, ASCII, Emoji/surrogates, multiline, custom ellipsis, and ultra-narrow bounds', () => {
    // 1. Exact fit returns untouched
    expect(truncateTextWithEllipsis('', { maxWidth: 100, fontSize: 14 })).toBe('');
    expect(truncateTextWithEllipsis('Hello', { maxWidth: 100, fontSize: 14 })).toBe('Hello');
    expect(truncateTextWithEllipsis('你好世界欢', { maxWidth: 70, fontSize: 14 })).toBe(
      '你好世界欢',
    );
    expect(
      truncateTextWithEllipsis('Unbounded', { maxWidth: Number.POSITIVE_INFINITY, fontSize: 14 }),
    ).toBe('Unbounded');

    // 2. Single-line CJK truncation (~1.0 * fontSize)
    const cjkTrunc = truncateTextWithEllipsis('你好世界欢迎来到MiaoBili', {
      maxWidth: 70,
      fontSize: 14,
    });
    expect(cjkTrunc).toBe('你好世界…');
    expect(Array.from(cjkTrunc).length).toBe(5); // 4 CJK + '…' = 70 <= 70

    // 3. Single-line ASCII truncation (~0.56 * fontSize) with custom ellipsis
    const asciiTrunc = truncateTextWithEllipsis('HelloWorldLongTitle', {
      maxWidth: 60,
      fontSize: 14,
      ellipsis: '...',
    });
    expect(asciiTrunc.endsWith('...')).toBe(true);
    expect(asciiTrunc.length).toBeLessThan('HelloWorldLongTitle'.length);
    // 4 ASCII chars + '...' = 7 * 0.56 * 14 = 54.88 <= 60
    expect(asciiTrunc).toBe('Hell...');

    // 4. Emoji / surrogate pair safety across every narrow width
    const emojiText = '🎵🎬🔥🚀🎉✨🌟';
    for (let w = 0; w <= 120; w += 7) {
      const res = truncateTextWithEllipsis(emojiText, { maxWidth: w, fontSize: 14 });
      expect(hasLoneSurrogate(res)).toBe(false);
    }
    expect(truncateTextWithEllipsis(emojiText, { maxWidth: 42, fontSize: 14 })).toBe('🎵🎬…');

    // ZWJ emoji sequence never leaves dangling ZWJ before ellipsis
    const zwjText = '👨‍👩‍👧‍👦🚀🎉';
    const zwjRes = truncateTextWithEllipsis(zwjText, { maxWidth: 28, fontSize: 14 });
    expect(hasLoneSurrogate(zwjRes)).toBe(false);
    expect(zwjRes.endsWith('\u200D…')).toBe(false);
    expect(zwjRes.endsWith('…')).toBe(true);

    // 5. Explicit newline + maxLines
    expect(
      truncateTextWithEllipsis('第一行\n第二行\n第三行', {
        maxWidth: 200,
        fontSize: 14,
        maxLines: 2,
      }),
    ).toBe('第一行\n第二行…');

    expect(
      truncateTextWithEllipsis('第一行\n第二行非常长的内容会被截断', {
        maxWidth: 70,
        fontSize: 14,
        maxLines: 2,
      }),
    ).toBe('第一行\n第二行非…');

    // 6. Soft wrap across maxLines does not inject synthetic '\n'
    const softWrapped = truncateTextWithEllipsis('一二三四五六七八九十', {
      maxWidth: 56,
      fontSize: 14,
      maxLines: 2,
    });
    expect(softWrapped).not.toContain('\n');
    expect(softWrapped).toBe('一二三四五六七…');

    // 7. Extremely narrow width returns ellipsis (if ellipsis fits) or empty string
    expect(truncateTextWithEllipsis('你好世界', { maxWidth: 14, fontSize: 14 })).toBe('…');
    expect(truncateTextWithEllipsis('你好世界', { maxWidth: 5, fontSize: 14 })).toBe('');
    expect(truncateTextWithEllipsis('你好世界', { maxWidth: 0, fontSize: 14 })).toBe('');
    expect(truncateTextWithEllipsis('你好世界', { maxWidth: 100, fontSize: 14, maxLines: 0 })).toBe(
      '',
    );
  });

  test('Text applies reactive ellipsis truncation and clipping while preserving LimText props and zero leaks', () => {
    const { mock, root } = setupMockCore();
    const { boundSpecs, updatedSpecs, destroyedIds } = installMockText(mock);

    const textSig = signal('这是一段非常长的测试标题用于验证截断');
    const maxWidthSig = signal(70);
    const ellipsisSig = signal<boolean | string | undefined>(true);

    const app = mountLimApp(
      (s) =>
        Text(s, {
          text: textSig,
          color: color4f('#14161a'),
          fontSize: 14,
          maxWidth: maxWidthSig,
          maxLines: fixed(1),
          ellipsis: ellipsisSig,
        }),
      { viewport: 0, root },
    );

    // Clip wrapper is created automatically when ellipsis is enabled.
    const wrapperNode = mock.core.engine.children(root)[0]!;
    expect(mock.getNodeVisual(wrapperNode)?.clip).toBe(ClipScope.Children);
    const wrapperStyle = mock.getNodeStyle(wrapperNode) as TaffyStyleFull;
    expect(wrapperStyle.overflow.x).toBe(mock.core.taffy.Overflow.Clip);

    // LimText receives truncated text while native maxWidth and maxLines pass through unchanged.
    expect(boundSpecs).toHaveLength(1);
    expect(boundSpecs[0]!.text).toBe('这是一段…');
    expect(boundSpecs[0]!.maxWidth).toBe(70);
    expect(boundSpecs[0]!.maxLines).toBe(1);

    // Reactive width & custom ellipsis updates
    batch(() => {
      maxWidthSig(112);
      ellipsisSig('...');
    });
    expect(updatedSpecs).toHaveLength(1);
    expect(updatedSpecs[0]!.text.endsWith('...')).toBe(true);
    expect(updatedSpecs[0]!.maxWidth).toBe(112);

    // Disabling ellipsis restores raw text and disables clip
    ellipsisSig(false);
    flushAll();
    expect(updatedSpecs[updatedSpecs.length - 1]!.text).toBe(
      '这是一段非常长的测试标题用于验证截断',
    );
    expect(mock.getNodeVisual(wrapperNode)?.clip).toBe(ClipScope.None);

    app.unmount();
    flushDeferredDisposals();
    expect(destroyedIds).toEqual([1]);
    assertZeroLeaks(mock);

    // Explicit `clip: false` with `ellipsis: true` avoids wrapper node altogether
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
    expect(boundSpecs[boundSpecs.length - 1]!.text).toBe('一二三\n四五六…');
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

    // Verify native spring & elastic created with SPRING_PRESETS.micro
    expect(motion.calls).toContain(
      `createSpring:1:${SPRING_PRESETS.micro.stiffness}:${SPRING_PRESETS.micro.damping}:0`,
    );
    expect(motion.calls).toContain(
      `createElastic:2:${SPRING_PRESETS.micro.stiffness}:${SPRING_PRESETS.micro.damping}:${SPRING_PRESETS.micro.stiffness}`,
    );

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

    // Click toggles checked false -> true
    expect(interactions.bridge.dispatchNodeClick(outerNode)).toBe(true);
    expect(changes).toEqual([true]);
    expect(checkedSig()).toBe(true);
    expect(motion.calls).toContain('setSpringTarget:1:1');
    expect(motion.calls).toContain('setElasticTarget:2:1,1,18,0');
    expect(a11yNodes.get(outerNode)?.toggled).toBe(true);

    // Zero Taffy layout mutation on toggle!
    const styleCountsAfter = allNodes.map((n) => mock.setStyleCalls.get(n)?.length ?? 0);
    expect(styleCountsAfter).toEqual(styleCountsBefore);

    // Reduced motion snaps immediately instead of springing
    reducedSig(true);
    expect(motion.calls).toContain('snapSpring:1:1');
    expect(motion.calls).toContain('snapElastic:2:1,1,18,0');

    expect(interactions.bridge.dispatchNodeClick(outerNode)).toBe(true);
    expect(changes).toEqual([true, false]);
    expect(motion.calls).toContain('snapSpring:1:0');
    expect(motion.calls).toContain('snapElastic:2:1,1,0,0');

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
    expect(motion.liveSprings.size).toBe(0);
    expect(motion.liveElastics.size).toBe(0);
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
    expect(mock.core.engine.getSlot(progHandle)).toBe(0);
    expect(mock.core.engine.getSlot(matHandle)).toEqual([1, 0, 0, 0, 1, 0, 0, 0, 1]);

    appFallback.unmount();
    flushDeferredDisposals();
    assertZeroLeaks(mock);
  });
});

describe('Tabs, SegmentedControl, and createTabContentFade', () => {
  test('Tabs slides underline/capsule indicator via Slot<Matrix> with zero reflow, handles disabled & reducedMotion', () => {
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

    // Indicator uses Slot<Matrix> with SPRING_PRESETS.standard
    expect(mock.getNodeVisual(indicator!)?.transform).toBeDefined();
    expect(motion.calls).toContain(
      `createElastic:1:${SPRING_PRESETS.standard.stiffness}:${SPRING_PRESETS.standard.damping}:${SPRING_PRESETS.standard.stiffness}`,
    );

    // Record indicator setStyle count before switch — zero layout reflow on switch!
    const indicatorStyleCountBefore = mock.setStyleCalls.get(indicator!)?.length ?? 0;

    // Clicking disabled tab is ignored
    interactions.bridge.dispatchNodeClick(tab2!);
    expect(selected).toEqual([]);

    // Clicking second tab fires onSelect and slides indicator via setElasticTarget
    // cellWidth = 300 / 3 = 100, barWidth = 28 -> tab 1 tx = 100 + (100 - 28)/2 = 136
    interactions.bridge.dispatchNodeClick(tab1!);
    expect(selected).toEqual(['episodes']);
    expect(motion.calls).toContain('setElasticTarget:1:1,1,136,0');
    expect(mock.setStyleCalls.get(indicator!)?.length ?? 0).toBe(indicatorStyleCountBefore);

    // Reduced motion snaps immediately
    reducedSig(true);
    interactions.bridge.dispatchNodeClick(tab0!);
    expect(selected).toEqual(['episodes', 'comments']);
    // tab 0 tx = 0 + (100 - 28)/2 = 36
    expect(motion.calls).toContain('snapElastic:1:1,1,36,0');

    // Theme switch updates indicator color cleanly
    paletteSig(DARK_PALETTE);
    flushAll();
    expect(firstShapeColor(mock.getNodeVisual(indicator!)?.content)).toEqual(
      color4f(DARK_PALETTE.ink),
    );

    app.unmount();
    flushDeferredDisposals();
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
    const capSlot = mock.getNodeVisual(capIndicator!)?.transform as SlotHandle<'matrix'>;
    expect(mock.core.engine.getSlot(capSlot)).toEqual([1, 0, 90, 0, 1, 0, 0, 0, 1]);
    capActive('a');
    flushAll();
    expect(mock.core.engine.getSlot(capSlot)).toEqual([1, 0, 0, 0, 1, 0, 0, 0, 1]);

    appCapsule.unmount();
    flushDeferredDisposals();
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
    expect(containerVis.shape?.kind).toBe(NodeShapeKind.RRect);
    expect(firstShapeColor(containerVis.underlay)).toEqual(color4f(LIGHT_PALETTE.soft));

    const [indicator, seg0, seg1, seg2] = mock.core.engine.children(container);
    const indVis = mock.getNodeVisual(indicator!)!;
    expect(indVis.shape?.kind).toBe(NodeShapeKind.RRect);
    expect(firstShapeColor(indVis.content)).toEqual(color4f(LIGHT_PALETTE.surface));

    // Click third segment -> slides to tx = 200 with zero style reflow
    const indStyleCallsBefore = mock.setStyleCalls.get(indicator!)?.length ?? 0;
    interactions.bridge.dispatchNodeClick(seg2!);
    expect(picked).toEqual(['draw']);
    expect(motion.calls).toContain('setElasticTarget:1:1,1,200,0');
    expect(mock.setStyleCalls.get(indicator!)?.length ?? 0).toBe(indStyleCallsBefore);

    // Reduced motion snaps to segment 1 (tx = 100)
    reducedSig(true);
    interactions.bridge.dispatchNodeClick(seg1!);
    expect(picked).toEqual(['draw', 'all']);
    expect(motion.calls).toContain('snapElastic:1:1,1,100,0');

    // Click segment 0 while reduced
    interactions.bridge.dispatchNodeClick(seg0!);
    expect(motion.calls).toContain('snapElastic:1:1,1,0,0');

    paletteSig(DARK_PALETTE);
    flushAll();
    expect(firstShapeColor(mock.getNodeVisual(indicator!)?.content)).toEqual(
      color4f(DARK_PALETTE.surface),
    );

    app.unmount();
    flushDeferredDisposals();
    expect(motion.liveElastics.size).toBe(0);
    assertZeroLeaks(mock);
  });

  test('createTabContentFade shares 160ms spring rhythm and respects reducedMotion with zero leaks', () => {
    const { mock } = setupMockCore();
    const motion = installMockMotion(mock);

    const keySig = signal('tab-a');
    const reducedSig = signal(false);
    const s = createScope();

    const opacitySlot = createTabContentFade(s, keySig, reducedSig);
    expect(opacitySlot.kind).toBe(SlotKind.Scalar);
    expect(opacitySlot.get()).toBe(1);
    expect(motion.calls).toContain(
      `createSpring:1:${SPRING_PRESETS.standard.stiffness}:${SPRING_PRESETS.standard.damping}:1`,
    );

    // Switching tab dips opacity to 0.45 and springs back to 1.0
    keySig('tab-b');
    expect(motion.calls).toContain('snapSpring:1:0.45');
    expect(motion.calls).toContain('setSpringTarget:1:1');

    // Under reducedMotion, tab switch snaps directly to 1.0 without fade dip
    reducedSig(true);
    motion.calls.length = 0;
    keySig('tab-c');
    expect(motion.calls).toEqual(['snapSpring:1:1']);
    expect(opacitySlot.get()).toBe(1);

    s.dispose();
    expect(motion.liveSprings.size).toBe(0);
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
    // Overlay tone uses #0e0f12b8 bg + #ffffff text, and renders numeric `0`
    expect(firstShapeColor(mock.getNodeVisual(badgeNode)?.underlay)).toEqual(color4f('#0e0f12b8'));
    expect(boundSpecs[0]!.text).toBe('0');
    expect(boundSpecs[0]!.color).toEqual(color4f('#ffffff'));

    // Switch to accent tone & dark palette
    batch(() => {
      toneSig('accent');
      textSig('99+');
      paletteSig(DARK_PALETTE);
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
    expect(firstShapeColor(mock.getNodeVisual(pillNode)?.underlay)).toEqual(
      color4f(LIGHT_PALETTE.soft),
    );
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
  });
});
