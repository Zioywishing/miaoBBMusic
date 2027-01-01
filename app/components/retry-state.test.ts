import { afterEach, describe, expect, test } from 'bun:test';
import { NodeShapeKind } from '@lim/ui-core';
import type {
  DrawOp,
  LimCoreGlobal,
  NodeHandle,
  PaintSpec,
  ReactivePictureHandle,
  ShapeDrawOp,
  TaffyStyleFull,
} from '@lim/ui-core';
import { batch, flushAll, flushDeferredDisposals, mountLimApp, signal } from '@lim/signals-runtime';
import { A11yRole, resetA11yRegistry } from '@lim/signals-widgets';
import type {
  LimA11yGlobal,
  LimA11yNodeSpec,
  LimTextGlobal,
  ParagraphSpec,
  StandardInteractionBridge,
} from '@lim/signals-widgets';
import { createStrictMockLimCore } from '../../lim/bindings/js/signals-runtime/tests/mockLimCore';
import {
  isLoadFailure,
  normalizeLoadFailure,
  sameLoadFailure,
  type LoadFailure,
} from '../contracts/loadFailure';
import { createAppInteractions } from '../native/interactions';
import { observedLayoutCount, syncObservedLayouts } from '../native/layoutMeasure';
import { DARK_PALETTE, LIGHT_PALETTE, RADIUS, color4f, type ThemePalette } from '../theme/tokens';
import { RetryState } from './RetryState';

interface TestGlobals {
  __lim_core?: LimCoreGlobal | undefined;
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
  expect(observedLayoutCount()).toBe(0);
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

function findButtonNode(a11yNodes: Map<NodeHandle, LimA11yNodeSpec>): NodeHandle | undefined {
  for (const [handle, spec] of a11yNodes) {
    if (spec.role === A11yRole.Button) {
      return handle;
    }
  }
  return undefined;
}

function shapeOpColor(ops: readonly DrawOp[] | undefined, index = 0) {
  const op = ops?.[index] as ShapeDrawOp | undefined;
  return (op?.paint as PaintSpec | undefined)?.color;
}

afterEach(() => {
  resetA11yRegistry();
  g.__lim_interactions = undefined;
  g.__lim_text = undefined;
  g.__lim_a11y = undefined;
  g.__lim_core = undefined;
});

describe('LoadFailure contract helpers', () => {
  test('isLoadFailure validates phase, non-blank message, and boolean retryable', () => {
    expect(isLoadFailure({ phase: 'initial', message: '网络异常', retryable: true })).toBe(true);
    expect(isLoadFailure({ phase: 'refresh', message: '刷新超时', retryable: false })).toBe(true);
    expect(isLoadFailure({ phase: 'append', message: '分页失败', retryable: true })).toBe(true);

    expect(isLoadFailure(null)).toBe(false);
    expect(isLoadFailure(undefined)).toBe(false);
    expect(isLoadFailure('网络异常')).toBe(false);
    expect(isLoadFailure(123)).toBe(false);
    expect(isLoadFailure([])).toBe(false);
    expect(isLoadFailure({ phase: 'unknown', message: '网络异常', retryable: true })).toBe(false);
    expect(isLoadFailure({ phase: 'initial', message: '', retryable: true })).toBe(false);
    expect(isLoadFailure({ phase: 'initial', message: '   \n\t ', retryable: true })).toBe(false);
    expect(isLoadFailure({ phase: 'initial', message: 404, retryable: true })).toBe(false);
    expect(isLoadFailure({ phase: 'initial', message: '网络异常' })).toBe(false);
    expect(isLoadFailure({ phase: 'initial', message: '网络异常', retryable: 'true' })).toBe(false);
  });

  test('normalizeLoadFailure trims strings, defaults retryable to true, and rejects invalid phases or empty messages', () => {
    expect(normalizeLoadFailure({ phase: 'initial', message: '  请求超时  ' })).toEqual({
      phase: 'initial',
      message: '请求超时',
      retryable: true,
    });
    expect(
      normalizeLoadFailure({
        phase: 'refresh',
        message: '\t服务暂不可用\n',
        retryable: false,
        extra: 'ignored',
      }),
    ).toEqual({
      phase: 'refresh',
      message: '服务暂不可用',
      retryable: false,
    });
    expect(
      normalizeLoadFailure({ phase: 'append', message: '加载更多失败', retryable: 'yes' }),
    ).toEqual({
      phase: 'append',
      message: '加载更多失败',
      retryable: true,
    });
    expect(
      normalizeLoadFailure({ phase: 'append', message: '加载更多失败', retryable: null }),
    ).toEqual({
      phase: 'append',
      message: '加载更多失败',
      retryable: true,
    });

    // Rejected inputs
    expect(normalizeLoadFailure(null)).toBeNull();
    expect(normalizeLoadFailure(undefined)).toBeNull();
    expect(normalizeLoadFailure('error')).toBeNull();
    expect(normalizeLoadFailure(['initial', 'err'])).toBeNull();
    expect(normalizeLoadFailure({ phase: 'boot', message: 'bad phase' })).toBeNull();
    expect(normalizeLoadFailure({ phase: 'initial ', message: 'bad phase' })).toBeNull();
    expect(normalizeLoadFailure({ phase: 'initial', message: '' })).toBeNull();
    expect(normalizeLoadFailure({ phase: 'initial', message: '   ' })).toBeNull();
    expect(normalizeLoadFailure({ phase: 'refresh', message: 500 })).toBeNull();
    expect(normalizeLoadFailure({ phase: 'append' })).toBeNull();
  });

  test('sameLoadFailure compares nullable/undefined and structural equality', () => {
    const a: LoadFailure = { phase: 'initial', message: '网络错误', retryable: true };
    const b: LoadFailure = { phase: 'initial', message: '网络错误', retryable: true };

    expect(sameLoadFailure(null, null)).toBe(true);
    expect(sameLoadFailure(undefined, undefined)).toBe(true);
    expect(sameLoadFailure(null, undefined)).toBe(true);
    expect(sameLoadFailure(undefined, null)).toBe(true);
    expect(sameLoadFailure(a, a)).toBe(true);
    expect(sameLoadFailure(a, b)).toBe(true);

    expect(sameLoadFailure(a, null)).toBe(false);
    expect(sameLoadFailure(null, a)).toBe(false);
    expect(sameLoadFailure(a, undefined)).toBe(false);
    expect(sameLoadFailure(a, { ...a, phase: 'refresh' })).toBe(false);
    expect(sameLoadFailure(a, { ...a, message: '服务超时' })).toBe(false);
    expect(sameLoadFailure(a, { ...a, retryable: false })).toBe(false);
  });
});

describe('RetryState component', () => {
  test('mounts zero nodes when failure is null and cleans up completely when cleared', () => {
    const { mock, root } = setupMockCore();
    const { destroyedIds } = installMockText(mock);
    const a11yNodes = installMockA11y();
    const interactions = createAppInteractions();

    const failureSig = signal<LoadFailure | null>(null);
    let retries = 0;

    const app = mountLimApp(
      (s) =>
        RetryState(s, {
          failure: failureSig,
          onRetry: () => {
            retries++;
          },
          palette: () => LIGHT_PALETTE,
          interactions: interactions.registry,
          reduced: () => false,
        }),
      { viewport: 0, root },
    );

    expect(mock.core.engine.children(root)).toHaveLength(0);
    expect(observedLayoutCount()).toBe(0);
    expect(a11yNodes.size).toBe(0);

    // Mount initial failure, capture button handle, then clear back to null
    failureSig({ phase: 'initial', message: '网络连接失败', retryable: true });
    expect(mock.core.engine.children(root)).toHaveLength(1);
    expect(observedLayoutCount()).toBe(0);

    const retryBtn = findButtonNode(a11yNodes);
    expect(retryBtn).toBeDefined();
    expect(interactions.bridge.dispatchNodeClick(retryBtn!)).toBe(true);
    expect(retries).toBe(1);

    // Clearing failure removes every node, layout observer, button a11y node, and interaction binding
    failureSig(null);
    flushDeferredDisposals();
    expect(mock.core.engine.children(root)).toHaveLength(0);
    expect(observedLayoutCount()).toBe(0);
    expect(findButtonNode(a11yNodes)).toBeUndefined();
    expect(destroyedIds).toHaveLength(3);
    expect(interactions.bridge.dispatchNodeClick(retryBtn!)).toBe(false);
    expect(retries).toBe(1);

    app.unmount();
    flushDeferredDisposals();
    assertZeroLeaks(mock);
  });

  test('renders initial, refresh, and append phases with distinct visuals, text, and working retry buttons', () => {
    const { mock, root } = setupMockCore();
    const { boundSpecs, updatedSpecs } = installMockText(mock);
    const a11yNodes = installMockA11y();
    const interactions = createAppInteractions();

    const failureSig = signal<LoadFailure | null>({
      phase: 'initial',
      message: '请求首页推荐超时，请检查网络',
      retryable: true,
    });
    const titleSig = signal<string | undefined>(undefined);
    const retryLabelSig = signal<string | undefined>(undefined);
    let retries = 0;

    const app = mountLimApp(
      (s) =>
        RetryState(s, {
          failure: failureSig,
          onRetry: () => {
            retries++;
          },
          title: titleSig,
          retryLabel: retryLabelSig,
          palette: () => LIGHT_PALETTE,
          interactions: interactions.registry,
          reduced: () => false,
        }),
      { viewport: 0, root },
    );

    // 1. Initial phase: centered card (20dp SelfRRect), 56x56 danger 12% medallion, heading, message, primary button
    const initialOuter = mock.core.engine.children(root)[0]!;
    const initialCard = mock.core.engine.children(initialOuter)[0]!;
    const cardVis = mock.getNodeVisual(initialCard)!;
    expect(cardVis.shape).toMatchObject({ kind: NodeShapeKind.SelfRRect, radius: RADIUS.card });
    expect((cardVis.underlay?.[1] as ShapeDrawOp | undefined)?.geometry).toEqual({
      kind: NodeShapeKind.SelfRRect,
      radius: RADIUS.card,
      inset: 0.5,
    });
    expect(shapeOpColor(cardVis.underlay, 0)).toEqual(color4f(LIGHT_PALETTE.surface));

    const [medallion] = mock.core.engine.children(initialCard);
    const medallionStyle = mock.getNodeStyle(medallion!) as TaffyStyleFull;
    expect(medallionStyle.size.width).toEqual(mock.core.taffy.Dimension.length(56));
    expect(medallionStyle.size.height).toEqual(mock.core.taffy.Dimension.length(56));
    expect(shapeOpColor(mock.getNodeVisual(medallion!)?.underlay, 0)).toEqual(
      color4f(LIGHT_PALETTE.danger, 0.12),
    );

    expect(boundSpecs.some((s) => s.text === '加载失败')).toBe(true);
    const initialMsgSpec = boundSpecs.find((s) => s.text === '请求首页推荐超时，请检查网络');
    expect(initialMsgSpec).toBeDefined();
    expect(initialMsgSpec?.maxLines).toBe(3);
    expect(initialMsgSpec?.maxWidth).toBe(380);
    expect(boundSpecs.some((s) => s.text === '重试')).toBe(true);

    const headingSpec = Array.from(a11yNodes.values()).find((n) => n.role === A11yRole.Heading);
    expect(headingSpec).toMatchObject({ role: A11yRole.Heading, label: '加载失败' });

    const initialBtn = findButtonNode(a11yNodes)!;
    expect(initialBtn).toBeDefined();
    const initialBtnStyle = mock.getNodeStyle(initialBtn) as TaffyStyleFull;
    expect(initialBtnStyle.minSize.height).toEqual(mock.core.taffy.Dimension.length(44));
    expect(shapeOpColor(mock.getNodeVisual(initialBtn)?.underlay, 0)).toEqual(
      color4f(LIGHT_PALETTE.cta),
    );
    expect(interactions.bridge.dispatchNodeClick(initialBtn)).toBe(true);
    expect(retries).toBe(1);

    // Updating message within same phase updates text in place without remounting the card
    failureSig({ phase: 'initial', message: '服务返回 503', retryable: true });
    expect(mock.core.engine.children(initialOuter)[0]).toBe(initialCard);
    expect(updatedSpecs.some((s) => s.text === '服务返回 503')).toBe(true);

    // 2. Refresh phase: compact horizontal danger-tinted banner with 12dp RRect & 1dp danger stroke
    boundSpecs.length = 0;
    failureSig({ phase: 'refresh', message: '下拉刷新失败，已保留当前列表', retryable: true });
    flushDeferredDisposals();
    expect(interactions.bridge.dispatchNodeClick(initialBtn)).toBe(false);

    const refreshBanner = mock.core.engine.children(root)[0]!;
    const refreshVis = mock.getNodeVisual(refreshBanner)!;
    expect(refreshVis.shape).toMatchObject({ kind: NodeShapeKind.SelfRRect, radius: RADIUS.thumb });
    expect((refreshVis.underlay?.[1] as ShapeDrawOp | undefined)?.geometry).toEqual({
      kind: NodeShapeKind.SelfRRect,
      radius: RADIUS.thumb,
      inset: 0.5,
    });
    expect(shapeOpColor(refreshVis.underlay, 0)).toEqual(color4f(LIGHT_PALETTE.danger, 0.08));
    expect(shapeOpColor(refreshVis.underlay, 1)).toEqual(color4f(LIGHT_PALETTE.danger, 0.24));
    expect(boundSpecs.some((s) => s.text === '刷新失败')).toBe(true);
    expect(boundSpecs.some((s) => s.text === '下拉刷新失败，已保留当前列表')).toBe(true);

    const refreshBtn = findButtonNode(a11yNodes)!;
    expect(refreshBtn).toBeDefined();
    expect((mock.getNodeStyle(refreshBtn) as TaffyStyleFull).minSize.height).toEqual(
      mock.core.taffy.Dimension.length(44),
    );
    expect(interactions.bridge.dispatchNodeClick(refreshBtn)).toBe(true);
    expect(retries).toBe(2);

    // 3. Append phase: compact footer bar with 12/16 padding, 12dp RRect, custom title/retryLabel overrides
    boundSpecs.length = 0;
    batch(() => {
      titleSig('无法继续加载');
      retryLabelSig('重新加载');
      failureSig({ phase: 'append', message: '分页接口异常', retryable: true });
    });
    flushDeferredDisposals();
    expect(interactions.bridge.dispatchNodeClick(refreshBtn)).toBe(false);

    const appendBar = mock.core.engine.children(root)[0]!;
    const appendStyle = mock.getNodeStyle(appendBar) as TaffyStyleFull;
    expect(appendStyle.padding.top).toEqual(mock.core.taffy.LengthPercentage.length(12));
    expect(appendStyle.padding.bottom).toEqual(mock.core.taffy.LengthPercentage.length(12));
    expect(appendStyle.padding.left).toEqual(mock.core.taffy.LengthPercentage.length(16));
    expect(appendStyle.padding.right).toEqual(mock.core.taffy.LengthPercentage.length(16));
    expect(mock.getNodeVisual(appendBar)?.shape).toMatchObject({
      kind: NodeShapeKind.SelfRRect,
      radius: RADIUS.thumb,
    });
    expect(boundSpecs.some((s) => s.text === '无法继续加载')).toBe(true);
    expect(boundSpecs.some((s) => s.text === '分页接口异常')).toBe(true);
    expect(boundSpecs.some((s) => s.text === '重新加载')).toBe(true);

    const appendBtn = findButtonNode(a11yNodes)!;
    expect(appendBtn).toBeDefined();
    expect(interactions.bridge.dispatchNodeClick(appendBtn)).toBe(true);
    expect(retries).toBe(3);

    // Verify RetryState registers zero observeNodeLayout observers (uses native SelfRRect)
    expect(observedLayoutCount()).toBe(0);
    expect(syncObservedLayouts(0, true)).toBe(false);

    app.unmount();
    flushDeferredDisposals();
    expect(interactions.bridge.dispatchNodeClick(appendBtn)).toBe(false);
    assertZeroLeaks(mock);
  });

  test('hides retry button when retryable is false and disables retry button while busy', () => {
    const { mock, root } = setupMockCore();
    installMockText(mock);
    const a11yNodes = installMockA11y();
    const interactions = createAppInteractions();

    const failureSig = signal<LoadFailure | null>({
      phase: 'initial',
      message: '当前内容暂不可访问',
      retryable: false,
    });
    const busySig = signal(false);
    let retries = 0;

    const app = mountLimApp(
      (s) =>
        RetryState(s, {
          failure: failureSig,
          busy: busySig,
          onRetry: () => {
            retries++;
          },
          palette: () => LIGHT_PALETTE,
          interactions: interactions.registry,
          reduced: () => false,
        }),
      { viewport: 0, root },
    );

    // retryable: false -> no Button mounted
    expect(findButtonNode(a11yNodes)).toBeUndefined();

    // Flip retryable to true -> Button appears and works
    failureSig({ phase: 'initial', message: '请重试', retryable: true });
    const btn = findButtonNode(a11yNodes)!;
    expect(btn).toBeDefined();
    expect(a11yNodes.get(btn)?.disabled).toBe(false);
    expect(interactions.bridge.dispatchNodeClick(btn)).toBe(true);
    expect(retries).toBe(1);

    // busy: true -> Button dimmed (0.45), a11y disabled, click blocked
    busySig(true);
    flushAll();
    expect(mock.getNodeVisual(btn)?.layer?.opacity).toBe(0.45);
    expect(a11yNodes.get(btn)?.disabled).toBe(true);
    interactions.bridge.dispatchNodeClick(btn);
    expect(retries).toBe(1);

    // busy: false -> Button active again
    busySig(false);
    flushAll();
    expect(a11yNodes.get(btn)?.disabled).toBe(false);
    expect(interactions.bridge.dispatchNodeClick(btn)).toBe(true);
    expect(retries).toBe(2);

    // Flip retryable back to false -> Button torn down and old handle unregistered
    failureSig({ phase: 'initial', message: '无权限访问', retryable: false });
    flushDeferredDisposals();
    expect(findButtonNode(a11yNodes)).toBeUndefined();
    expect(interactions.bridge.dispatchNodeClick(btn)).toBe(false);
    expect(retries).toBe(2);

    app.unmount();
    flushDeferredDisposals();
    assertZeroLeaks(mock);
  });

  test('reacts to light/dark theme switches and reducedMotion, leaving zero residual interactions on unmount', () => {
    const { mock, root } = setupMockCore();
    installMockText(mock);
    const a11yNodes = installMockA11y();
    const interactions = createAppInteractions();

    const paletteSig = signal<ThemePalette>(LIGHT_PALETTE);
    const reducedSig = signal(false);
    const failureSig = signal<LoadFailure | null>({
      phase: 'refresh',
      message: '刷新请求失败',
      retryable: true,
    });
    let retries = 0;

    const app = mountLimApp(
      (s) =>
        RetryState(s, {
          failure: failureSig,
          onRetry: () => {
            retries++;
          },
          width: 480,
          palette: paletteSig,
          interactions: interactions.registry,
          reduced: reducedSig,
        }),
      { viewport: 0, root },
    );

    const bannerNode = mock.core.engine.children(root)[0]!;
    const bannerStyle = mock.getNodeStyle(bannerNode) as TaffyStyleFull;
    expect(bannerStyle.size.width).toEqual(mock.core.taffy.Dimension.length(480));
    expect(shapeOpColor(mock.getNodeVisual(bannerNode)?.underlay, 0)).toEqual(
      color4f(LIGHT_PALETTE.danger, 0.08),
    );

    const retryBtn = findButtonNode(a11yNodes)!;
    expect(retryBtn).toBeDefined();

    // Hover secondary retry button with reducedMotion=false -> uses palette.hover
    interactions.bridge.dispatchNodeHover(retryBtn);
    flushAll();
    expect(shapeOpColor(mock.getNodeVisual(retryBtn)?.underlay, 0)).toEqual(
      color4f(LIGHT_PALETTE.hover),
    );

    // Enable reducedMotion -> hover highlight suppresses immediately to palette.soft
    reducedSig(true);
    flushAll();
    expect(shapeOpColor(mock.getNodeVisual(retryBtn)?.underlay, 0)).toEqual(
      color4f(LIGHT_PALETTE.soft),
    );

    // Switch to DARK_PALETTE -> banner fill, border, and button fill update to dark tokens
    paletteSig(DARK_PALETTE);
    flushAll();
    expect(shapeOpColor(mock.getNodeVisual(bannerNode)?.underlay, 0)).toEqual(
      color4f(DARK_PALETTE.danger, 0.14),
    );
    expect(shapeOpColor(mock.getNodeVisual(bannerNode)?.underlay, 1)).toEqual(
      color4f(DARK_PALETTE.danger, 0.34),
    );
    expect(shapeOpColor(mock.getNodeVisual(retryBtn)?.underlay, 0)).toEqual(
      color4f(DARK_PALETTE.soft),
    );

    // Collect every mounted handle before unmount to verify zero residual interactive bindings
    const mountedHandles = collectSubtree(mock, bannerNode);
    expect(mountedHandles.length).toBeGreaterThan(2);

    app.unmount();
    flushDeferredDisposals();

    expect(mock.core.engine.children(root)).toHaveLength(0);
    expect(findButtonNode(a11yNodes)).toBeUndefined();
    for (const handle of mountedHandles) {
      expect(interactions.bridge.dispatchNodeClick(handle)).toBe(false);
    }
    expect(retries).toBe(0);
    assertZeroLeaks(mock);
  });
});
