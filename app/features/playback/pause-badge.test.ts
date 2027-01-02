import { expect, test } from 'bun:test';
import { type LimCoreGlobal, type NodeHandle, HitMode } from '@lim/ui-core';
import { flushAll, flushDeferredDisposals, mountLimApp, signal } from '@lim/signals-runtime';
import { createStrictMockLimCore } from '../../../lim/bindings/js/signals-runtime/tests/mockLimCore';
import { createAppInteractions } from '../../native/interactions';
import { flushMockMappings } from '../../native/motionMapping';
import { hasActiveMockTweens, resetMockTweens, stepMockTweens } from '../../native/motion';
import { color4f } from '../../theme/tokens';
import { computePauseBadgeDiameter, PauseCenterBadge } from './PauseBadge';

test('pause diameter follows window breakpoints and clips against both stage dimensions', () => {
  for (const full of [false, true]) {
    expect(computePauseBadgeDiameter(750, 600, 350, full)).toBe(full ? 72 : 60);
    expect(computePauseBadgeDiameter(751, 350, 600, full)).toBe(full ? 88 : 76);
    expect(computePauseBadgeDiameter(751, 110, 600, full)).toBe(110 * 0.44);
    expect(computePauseBadgeDiameter(751, 600, 110, full)).toBe(110 * 0.44);
  }
});

test('no-frame pause plate has exact capsule stroke, solid bars, common anchor and interruptible hit lifetime', () => {
  const g = globalThis as unknown as { __lim_core?: LimCoreGlobal | undefined };
  const mock = createStrictMockLimCore();
  g.__lim_core = mock.core;
  const eng = mock.core.engine;
  const root = eng.createViewport(0, { width: 390, height: 219 }, 2.625);
  const interactions = createAppInteractions();
  const visible = signal(true);
  const ops: string[] = [];
  const app = mountLimApp(
    (scope) =>
      PauseCenterBadge(scope, {
        controls: { pauseBadgeActive: visible },
        stage: () => ({ fullscreen: false, videoReady: false, audioOnly: false }),
        dark: () => false,
        dpr: () => 2.625,
        width: () => 390,
        height: () => 219,
        interactions: interactions.registry,
        reduced: () => false,
        onAction: (a) => ops.push(a.op),
      }),
    { viewport: 0, root },
  );
  try {
    const walk = (node: NodeHandle): NodeHandle[] => [node, ...eng.children(node).flatMap(walk)];
    const hit = walk(root).find((node) => mock.getNodeVisual(node)?.hit === HitMode.SelfOnly)!;
    const grid = eng.parent(hit)!;
    const layers = eng.children(grid);
    const plate = layers.find((node) => mock.getNodeVisual(node)?.shape?.kind === 'SlotRRect')!;
    expect(mock.getNodeVisual(plate)?.content).toMatchObject([
      { op: 'shape', paint: { color: color4f('#0e0f12', 0.42) } },
      {
        op: 'shape',
        geometry: { kind: 'SlotRRect', inset: 0.5 },
        paint: { style: 'Stroke', strokeWidth: 1, color: color4f('#ffffff', 0.35) },
      },
    ]);
    const t = mock.core.taffy;
    expect(mock.getNodeStyle(grid)?.size?.width).toEqual(
      t.Dimension.length((Math.ceil(60 * 1.08 * 2.625) + 8) / 2.625),
    );
    expect(mock.getNodeStyle(grid)?.justifyItems).toBe(t.AlignItems.Center);
    expect(mock.getNodeStyle(grid)?.alignItems).toBe(t.AlignItems.Center);
    for (const layer of layers) {
      expect(mock.getNodeStyle(layer)?.gridRow?.start).toEqual(t.GridPlacement.line(1));
      expect(mock.getNodeStyle(layer)?.gridColumn?.start).toEqual(t.GridPlacement.line(1));
    }
    const glyph = layers.find((n) => eng.children(n).length === 2)!;
    expect(mock.getNodeStyle(glyph)?.gap?.width).toEqual(t.LengthPercentage.length(60 * 0.11));
    for (const bar of eng.children(glyph))
      expect(mock.getNodeVisual(bar)?.content).toMatchObject([
        { op: 'shape', paint: { color: color4f('#f2f3f5') } },
      ]);
    // Reverse at 160 ms. The alpha has saturated but the spring is still active.
    const opacity = mock.getNodeVisual(plate)!.layer!
      .opacity as import('@lim/ui-core').SlotHandle<'scalar'>;
    expect(hasActiveMockTweens()).toBe(true);
    stepMockTweens(0.16);
    flushMockMappings();
    expect(eng.getSlot(opacity)).toBeCloseTo(1);
    expect(hasActiveMockTweens()).toBe(true);
    interactions.bridge.dispatchNodeClick(hit);
    expect(ops).toEqual(['toggle']);
    visible(false);
    flushAll();
    stepMockTweens(0.1);
    expect(mock.getNodeVisual(hit)?.hit).toBe(HitMode.IgnoreSubtree);
    flushMockMappings();
    expect(eng.getSlot(opacity)).toBeGreaterThan(0);
    expect(eng.getSlot(opacity)).toBeLessThan(1);
    const sampled = eng.getSlot(opacity);
    visible(true);
    flushAll();
    flushMockMappings();
    expect(eng.getSlot(opacity)).toBeCloseTo(sampled);
    stepMockTweens(0.35);
    flushAll();
    expect(mock.getNodeVisual(hit)?.hit).toBe(HitMode.SelfOnly);
    visible(false);
    flushAll();
    stepMockTweens(0.35);
    flushAll();
    expect(eng.containsNode(hit)).toBe(false);
    expect(hasActiveMockTweens()).toBe(false);

    // A reversal exactly halfway through the 320 ms spring must settle in 160 ms.
    visible(true);
    flushAll();
    const second = walk(root).find(
      (node) => mock.getNodeVisual(node)?.shape?.kind === 'SlotRRect',
    )!;
    const fade = mock.getNodeVisual(second)!.layer!
      .opacity as import('@lim/ui-core').SlotHandle<'scalar'>;
    stepMockTweens(0.16);
    flushMockMappings();
    expect(eng.getSlot(fade)).toBeCloseTo(1, 4);
    expect(hasActiveMockTweens()).toBe(true);
    visible(false);
    flushAll();
    stepMockTweens(0.159);
    flushMockMappings();
    expect(eng.getSlot(fade)).toBeGreaterThan(0);
    expect(hasActiveMockTweens()).toBe(true);
    stepMockTweens(0.001);
    flushAll();
    flushMockMappings();
    expect(hasActiveMockTweens()).toBe(false);
    expect(eng.containsNode(second)).toBe(false);
  } finally {
    app.unmount();
    flushDeferredDisposals();
    resetMockTweens();
    expect(eng.slotCount()).toBe(0);
    expect(mock.liveEffectCount()).toBe(0);
    g.__lim_core = undefined;
  }
});
