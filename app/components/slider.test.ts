import { expect, test } from 'bun:test';
import { flushAll, flushDeferredDisposals, mountLimApp, signal } from '@lim/signals-runtime';
import { DragPhase } from '@lim/signals-widgets';
import type { NodeHandle, SlotHandle } from '@lim/ui-core';
import { createStrictMockLimCore } from '../../lim/bindings/js/signals-runtime/tests/mockLimCore';
import { createAppInteractions } from '../native/interactions';
import { flushMockMappings } from '../native/motionMapping';
import { LIGHT_PALETTE } from '../theme/tokens';
import { createPluginDetailStore } from '../stores/plugins';
import { PluginControlsSection } from '../pages/Plugin/controlsSection';
import type { PluginDetailItemProjection } from '../contracts/plugins';
import { Slider } from './Slider';

for (const plugin of [false, true]) {
  test(
    (plugin ? 'Plugin parameter' : 'Slider') + ' keeps round caps and moves without layout on drag',
    () => {
      const mock = createStrictMockLimCore();
      const globals = globalThis as Record<string, unknown>;
      const previous = globals['__lim_core'];
      globals['__lim_core'] = mock.core;
      const eng = mock.core.engine;
      const root = eng.createViewport(0, { width: plugin ? 236 : 216, height: 160 }, 2);
      const interactions = createAppInteractions();
      const value = signal(0.25);
      const values: number[] = [];
      const store = createPluginDetailStore((i) => {
        if (i.kind === 'extensionAction' && i.op === 'setParam') {
          values.push(i.value);
          value(i.value);
        }
      });
      const item = (): PluginDetailItemProjection => ({
        id: 'eq',
        name: 'EQ',
        author: '',
        version: '',
        description: '',
        enabled: true,
        connected: true,
        ready: true,
        running: false,
        error: '',
        buttonLabel: '',
        toggleKind: 'none',
        signed: true,
        bundled: false,
        signerShort: '',
        canRemove: false,
        removeLabel: '',
        canRollback: false,
        models: null,
        statusKind: 'effectPlaying',
        statusDetail: '',
        frameStats: null,
        controller: null,
        hasPanel: false,
        panel: null,
        presets: [],
        parameters: [
          {
            index: 0,
            id: 'gain',
            label: 'Gain',
            value: value(),
            physicalValue: value(),
            unit: '',
            min: 0,
            max: 1,
            step: 0.25,
            isBoolean: false,
          },
        ],
        tasks: [],
        taskResultText: '',
        routing: null,
        order: null,
      });
      store.sync({ pluginId: 'eq', present: true, loading: false, mbx: true, item: item() });
      const common = { palette: () => LIGHT_PALETTE, interactions: interactions.registry };
      const app = mountLimApp(
        (s) =>
          plugin
            ? PluginControlsSection(s, {
                ...common,
                store,
                item,
                controlsReady: () => true,
                contentWidth: () => 236,
                reduced: () => true,
              })
            : Slider(s, {
                ...common,
                width: () => 216,
                value,
                step: () => 0.25,
                onChange: (v) => {
                  values.push(v);
                  value(v);
                },
              }),
        { viewport: 0, root },
      );
      try {
        flushAll();
        const find = (n: NodeHandle): NodeHandle | undefined => {
          const children = eng.children(n);
          if (
            children.length === 3 &&
            mock.getNodeVisual(children[2]!)?.shape?.kind === 'SelfRRect'
          )
            return n;
          for (const child of children) {
            const found = find(child);
            if (found) return found;
          }
          return undefined;
        };
        const slider = find(root)!;
        expect(slider).toBeDefined();
        const [, fill, thumb] = eng.children(slider);
        mock.setStyleCalls.clear();
        mock.setVisualCalls.clear();
        const drag = (x: number, phase: DragPhase) => {
          interactions.bridge.dispatchNodeDrag(slider, x, 22, phase);
          flushAll();
          flushMockMappings();
        };
        drag(108, DragPhase.Down);
        drag(158, DragPhase.Move);
        expect(values).toEqual([0.5, 0.75]);
        expect(mock.setStyleCalls.size).toBe(0);
        const visual = mock.getNodeVisual(fill!)!;
        expect(visual.transform).toBeUndefined();
        const shape = visual.shape;
        if (shape?.kind !== 'SlotRRect') throw new Error('Expected a slot-driven fill');
        expect(shape.radius).toBe(2);
        const position = mock.getNodeVisual(thumb!)!.transform as SlotHandle<'matrix'>;
        for (const [x, w] of [
          [158, 150],
          [8, 0],
          [208, 200],
        ] as const) {
          drag(x, DragPhase.Move);
          expect(eng.getSlot(shape.rect)).toEqual([0, 0, w, 4]);
          expect(eng.getSlot(position)[2]).toBe(w);
        }
        const before = values.length;
        drag(8, DragPhase.Cancel);
        if (plugin) expect(values.length).toBe(before);
        else expect(value()).toBe(0.25);
        expect(mock.setStyleCalls.size).toBe(0);
        expect(mock.setVisualCalls.has(fill!)).toBeFalse();
        expect(mock.setVisualCalls.has(thumb!)).toBeFalse();
      } finally {
        app.unmount();
        flushDeferredDisposals();
        globals['__lim_core'] = previous;
      }
      expect(eng.slotCount()).toBe(0);
    },
  );
}
