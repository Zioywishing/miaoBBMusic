import { afterEach, expect, test } from 'bun:test';
import {
  flushAll,
  flushDeferredDisposals,
  mountLimApp,
  signal,
  LimNode,
} from '@lim/signals-runtime';
import type { LimCoreGlobal, NodeHandle, ReactivePictureHandle } from '@lim/ui-core';
import { resetA11yRegistry, type LimTextGlobal } from '@lim/signals-widgets';
import { createStrictMockLimCore } from '../../lim/bindings/js/signals-runtime/tests/mockLimCore';
import { createAppInteractions } from '../native/interactions';
import { observedLayoutCount, syncObservedLayouts } from '../native/layoutMeasure';
import { LIGHT_PALETTE } from '../theme/tokens';
import { Menu } from './Menu';
import { VirtualList, type VirtualListController } from './VirtualList';

const host = globalThis as unknown as {
  __lim_core?: LimCoreGlobal | undefined;
  __lim_text?: LimTextGlobal | undefined;
};
afterEach(() => {
  resetA11yRegistry();
  host.__lim_text = undefined;
  host.__lim_core = undefined;
});
function setup() {
  const mock = createStrictMockLimCore();
  host.__lim_core = mock.core;
  const root = mock.core.engine.createViewport(0, { width: 800, height: 640 }, 1);
  function walk(node: NodeHandle): NodeHandle[] {
    return [node, ...mock.core.engine.children(node).flatMap(walk)];
  }
  function clean() {
    flushDeferredDisposals();
    expect(observedLayoutCount()).toBe(0);
    expect(mock.liveNodeCount()).toBe(1);
    expect(mock.livePictureCount()).toBe(0);
    expect(mock.core.engine.slotCount()).toBe(0);
  }
  return { mock, root, walk, clean };
}
test('menu fits native Paragraph width and wrapped select height, then releases its observers', () => {
  const { mock, root, walk, clean } = setup();
  let natural = 278;
  let height = 22;
  const picture = () => mock.core.skia.recordPicture([]) as unknown as ReactivePictureHandle;
  host.__lim_text = {
    bindParagraph() {
      return { id: 1, width: natural, height, picture: picture() };
    },
    updateParagraph() {
      return { width: natural, height, picture: picture() };
    },
    destroyParagraph() {},
    measureMetrics() {
      return {
        width: natural,
        height,
        maxIntrinsicWidth: natural,
        minIntrinsicWidth: 12,
        lineCount: 1,
        alphabeticBaseline: 16,
      };
    },
  };
  const kind = signal<'popover' | 'select'>('popover');
  const app = mountLimApp(
    (s) =>
      Menu(s, {
        open: () => true,
        presentationKey: kind,
        kind,
        items: () => [{ key: 'row', label: 'M' }],
        anchor: () => ({ x: 400, y: 80, width: 150, height: 44 }),
        viewport: () => ({ x: 0, y: 0, width: 800, height: 640 }),
        viewportWidth: () => 800,
        viewportHeight: () => 640,
        coarse: () => false,
        palette: () => LIGHT_PALETTE,
        reduced: () => true,
        interactions: createAppInteractions().registry,
        onDismiss: () => {},
        onSelect: () => {},
      }).node,
    { viewport: 0, root },
  );
  function hasDimension(axis: 'width' | 'height', low: number, high: number) {
    return walk(root).some((node) => {
      const size = mock.getNodeStyle(node)?.size?.[axis] as { value?: number } | undefined;
      return size?.value !== undefined && size.value >= low && size.value <= high;
    });
  }
  try {
    syncObservedLayouts(0, true);
    expect(hasDimension('width', 310, 311)).toBeTrue();
    natural = 326;
    syncObservedLayouts(0, true);
    expect(hasDimension('width', 358, 359)).toBeTrue();
    height = 87;
    kind('select');
    flushAll();
    syncObservedLayouts(0, true);
    expect(hasDimension('height', 101, 102)).toBeTrue();
  } finally {
    app.unmount();
    clean();
  }
});
test('changing measured list width clears stale heights even when every mounted row now matches its seed', () => {
  const { mock, root, clean } = setup();
  let width = 340;
  mock.core.engine.layout = () => ({ x: 0, y: 0, width, height: width === 340 ? 150 : 100 });
  let ctrl!: VirtualListController;
  const rows = Array.from({ length: 100 }, (_, i) => i);
  const app = mountLimApp(
    (s) =>
      VirtualList(s, {
        items: () => rows,
        keyOf: (i) => i,
        itemHeightOf: () => 100,
        viewportHeight: () => 300,
        overscan: 1,
        onController: (c) => {
          ctrl = c;
        },
        renderItem: () => LimNode({}),
      }),
    { viewport: 0, root },
  );
  try {
    syncObservedLayouts(0, true);
    expect(ctrl.window().totalHeight).toBeGreaterThan(10000);
    width = 600;
    syncObservedLayouts(0, true);
    expect(ctrl.window().totalHeight).toBe(10000);
    expect(ctrl.window().endIndex).toBe(4);
  } finally {
    app.unmount();
    clean();
  }
});
