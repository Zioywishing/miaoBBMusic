import { expect, test } from 'bun:test';
import type { SlotHandle } from '@lim/ui-core';
import { mountLimApp, signal, flushAll, flushDeferredDisposals } from '@lim/signals-runtime';
import { createStrictMockLimCore } from '../../lim/bindings/js/signals-runtime/tests/mockLimCore';
import { stepMockTweens, hasActiveMockTweens, resetMockTweens } from '../native/motion';
import { flushMockMappings } from '../native/motionMapping';

for (const phase of ['enter', 'move', 'exit']) {
  test('focus ring ' + phase + ' respects live reduced motion', async () => {
    const g = globalThis as Record<string, unknown>,
      prev = g['__lim_core'];
    const mock = createStrictMockLimCore();
    g['__lim_core'] = mock.core;
    const { FocusRing } = await import('./FocusRing');
    const eng = mock.core.engine,
      root = eng.createViewport(0, { width: 400, height: 300 }, 1);
    const reduced = signal(false);
    let ring!: ReturnType<typeof FocusRing>;
    const app = mountLimApp(
      (scope) => {
        ring = FocusRing(scope, () => false, reduced);
        return ring.node;
      },
      { viewport: 0, root },
    );
    try {
      const alpha = () =>
        eng.getSlot(
          mock.getNodeVisual(eng.children(root)[0]!)!.layer!.opacity as SlotHandle<'scalar'>,
        );
      eng.setSlot(ring.rect, [10, 20, 40, 50]);
      ring.change(true);
      if (phase === 'enter') expect(alpha()).toBe(0);
      stepMockTweens(0.04);
      flushMockMappings();
      expect(alpha()).toBeGreaterThan(0);
      expect(alpha()).toBeLessThan(1);
      if (phase !== 'enter') {
        eng.setSlot(ring.rect, [110, 20, 40, 50]);
        ring.change(true);
        stepMockTweens(0.02);
        flushMockMappings();
        expect(eng.getSlot(ring.outline)[0]).toBeGreaterThan(7);
        expect(eng.getSlot(ring.outline)[0]).toBeLessThan(107);
        if (phase === 'exit') ring.change(false);
      }
      reduced(true);
      flushAll();
      flushMockMappings();
      expect(alpha()).toBe(phase === 'exit' ? 0 : 1);
      expect(eng.getSlot(ring.outline)).toEqual([phase === 'enter' ? 7 : 107, 17, 46, 56]);
      expect(hasActiveMockTweens()).toBe(false);
      reduced(false);
      flushAll();
      ring.change(phase === 'exit');
      expect(hasActiveMockTweens()).toBe(true);
    } finally {
      app.unmount();
      flushDeferredDisposals();
      resetMockTweens();
      g['__lim_core'] = prev;
    }
  });
}
