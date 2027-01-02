import { expect, test } from 'bun:test';
import { flushAll, flushDeferredDisposals, mountLimApp, signal } from '@lim/signals-runtime';
import {
  A11yAction,
  A11yRole,
  type LimA11yGlobal,
  type LimA11yNodeSpec,
} from '@lim/signals-widgets';
import type { LimCoreGlobal, NodeHandle } from '@lim/ui-core';
import { createStrictMockLimCore } from '../../lim/bindings/js/signals-runtime/tests/mockLimCore';
import { ModalSheet } from '../components/ModalSheet';
import { createAppInteractions } from '../native/interactions';
import { LIGHT_PALETTE } from '../theme/tokens';

test('transparent sheet backdrop publishes dismissal semantics only while attached and enabled', () => {
  const host = globalThis as unknown as {
    __lim_core?: LimCoreGlobal | undefined;
    __lim_a11y?: LimA11yGlobal | undefined;
  };
  const core = host.__lim_core;
  const a11y = host.__lim_a11y;
  const mock = createStrictMockLimCore();
  host.__lim_core = mock.core;
  const nodes = new Map<NodeHandle, LimA11yNodeSpec>();
  host.__lim_a11y = {
    setNode(node, spec) {
      nodes.set(node, spec);
    },
    removeNode(node) {
      nodes.delete(node);
    },
    setFocus() {},
    setTitle() {},
    announce() {},
    setActionHandler() {},
    isActive: () => true,
    nodeCount: () => nodes.size,
  };
  const root = mock.core.engine.createViewport(0, { width: 900, height: 600 }, 1);
  const interactions = createAppInteractions();
  const uninstall = interactions.installGlobal();
  const blocked = signal(false);
  const embedded = signal(false);
  let dismissed = 0;
  try {
    const app = mountLimApp(
      (s) =>
        ModalSheet(s, {
          open: () => true,
          variant: () => 'side-sheet',
          sheetWidth: () => 240,
          viewportWidth: () => 520,
          viewportHeight: () => 410,
          reduced: () => true,
          showScrim: () => false,
          embedded,
          blockDismiss: blocked,
          palette: () => LIGHT_PALETTE,
          interactions: interactions.registry,
          onDismiss: () => {
            dismissed++;
          },
          children: () => null,
        }).node,
      { viewport: 0, root },
    );
    try {
      flushAll();
      const sheet = mock.core.engine.children(root)[0]!;
      const backdrop = mock.core.engine.children(sheet)[0]!;
      expect(nodes.get(backdrop)).toMatchObject({
        role: A11yRole.Button,
        roleDescription: '模态遮罩',
        actions: [A11yAction.Click],
      });
      interactions.bridge.dispatchNodeClick(backdrop);
      expect(dismissed).toBe(1);
      blocked(true);
      flushAll();
      expect(nodes.get(backdrop)?.disabled).toBe(true);
      expect(nodes.get(backdrop)?.actions).toEqual([]);
      interactions.bridge.dispatchNodeClick(backdrop);
      expect(dismissed).toBe(1);
      embedded(true);
      flushAll();
      flushDeferredDisposals();
      expect(nodes.has(backdrop)).toBe(false);
    } finally {
      app.unmount();
      flushDeferredDisposals();
    }
  } finally {
    uninstall();
    host.__lim_core = core;
    host.__lim_a11y = a11y;
  }
});
