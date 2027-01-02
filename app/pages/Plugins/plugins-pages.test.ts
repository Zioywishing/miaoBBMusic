import { afterEach, describe, expect, test } from 'bun:test';
import {
  batch,
  flushAll,
  flushDeferredDisposals,
  mountLimApp,
  signal,
  type MountedLimApp,
} from '@lim/signals-runtime';
import type {
  Dim,
  LimCoreGlobal,
  Matrix3,
  NodeHandle,
  ReactivePictureHandle,
  SlotHandle,
} from '@lim/ui-core';
import {
  A11yRole,
  DragPhase,
  InteractionRegistry,
  resetA11yRegistry,
  type LimA11yGlobal,
  type LimA11yNodeSpec,
  type LimHostIoGlobal,
  type PointerDetail,
} from '@lim/signals-widgets';
import { createStrictMockLimCore } from '../../../lim/bindings/js/signals-runtime/tests/mockLimCore';
import type { PageFrame } from '../../contracts/page';
import type {
  PluginCatalogItemProjection,
  PluginDetailItemProjection,
  PluginDetailProjection,
  PluginPanelHitProjection,
  PluginPreviewProjection,
  PluginsCatalogProjection,
} from '../../contracts/plugins';
import type { LimExtensionPanelGlobal } from '../../native/extensionPanel';
import type { LimMotionGlobal } from '../../native/motion';
import { clearPrimaryScrolls, getPrimaryScrollId, type LimScrollGlobal } from '../../native/scroll';
import { emitUiIntent, setTestUiIntentSink, type UiIntent } from '../../native/uiIntents';
import type { MountedNativePage, NativePageContext } from '../../router/pages';
import type { DomainStores } from '../../stores/domains';
import { createTsOverlayStore } from '../../stores/overlay';
import {
  clampUnit,
  createPluginDetailStore,
  createPluginsCatalogStore,
  derivePluginControllerJob,
  derivePluginRouting,
  formatModelSize,
  formatPluginFrameInfo,
  formatPluginPanelError,
  formatPluginStatusText,
  formatSignatureText,
  quantizeParamValue,
} from '../../stores/plugins';
import { DARK_PALETTE, LIGHT_PALETTE, color4f, edgeMargin } from '../../theme/tokens';
import {
  ExtensionPanelSurface,
  computePanelSliderRatio,
  isValidPanelHitRect,
} from '../../features/plugins/ExtensionPanelSurface';
import {
  PLUGIN_DETAIL_MAX_CONTENT_WIDTH,
  PLUGIN_PANEL_SKELETON_HEIGHT,
  PluginDetailView,
  mountPluginDetailPage,
  type PluginDetailPageAddress,
} from '../Plugin/view';
import {
  PLUGINS_ITEM_CARD_HEIGHT,
  PLUGINS_MAX_CONTENT_WIDTH,
  PluginsView,
  mountPluginsPage,
  type PluginsPageAddress,
} from './view';

interface TestGlobals {
  __lim_core?: LimCoreGlobal | undefined;
  __lim_host_io?: LimHostIoGlobal | undefined;
  __lim_a11y?: LimA11yGlobal | undefined;
  __lim_scroll?: LimScrollGlobal | undefined;
  __lim_motion?: LimMotionGlobal | undefined;
  __lim_extension_panel?: LimExtensionPanelGlobal | undefined;
}

const g = globalThis as unknown as TestGlobals;

interface DimLike {
  readonly tag?: string;
  readonly value?: number;
}

function dimLength(dim: Dim | undefined): number | undefined {
  if (dim === undefined) return undefined;
  const raw = dim as unknown as DimLike;
  return raw.tag === 'length' ? raw.value : undefined;
}

function makePointer(localX: number, localY = 10): PointerDetail {
  return {
    pointerId: 1,
    device: 'mouse',
    phase: 'up',
    viewportPos: [localX, localY],
    downPos: [localX, localY],
    localPos: [localX, localY],
    timestampSecs: 1,
    shift: false,
    secondary: false,
  };
}

function makeFrame(width: number, height: number): PageFrame {
  const edge = edgeMargin(width);
  const available = Math.max(1, width - edge * 2);
  const contentWidth = Math.min(available, width < 1280 ? 768 : 832);
  const x = edge + (available - contentWidth) / 2;
  const top = 56;
  const bottom = width <= 750 ? 34 : 0;
  return {
    x,
    y: top,
    width: contentWidth,
    height: Math.max(1, height - top - bottom),
    top,
    bottom,
  };
}

function samplePreview(overrides: Partial<PluginPreviewProjection> = {}): PluginPreviewProjection {
  return {
    id: 'com.demo.eq',
    name: '十段均衡器',
    version: '1.2.0',
    author: 'MiaoLab',
    signed: true,
    signerShort: 'ab12cd34ef56',
    sizeBytes: 1468006,
    warning: '将替换当前版本并保留参数设置。',
    replacing: false,
    deferred: false,
    canDefer: false,
    ...overrides,
  };
}

function sampleCatalogItem(
  overrides: Partial<PluginCatalogItemProjection> = {},
): PluginCatalogItemProjection {
  return {
    id: 'com.demo.eq',
    name: '十段均衡器',
    version: '1.2.0',
    kindLabel: '音效',
    originLabel: '已签名',
    statusLabel: '已启用',
    openable: true,
    ...overrides,
  };
}

function sampleDetailItem(
  overrides: Partial<PluginDetailItemProjection> = {},
): PluginDetailItemProjection {
  return {
    id: 'com.demo.eq',
    name: '十段均衡器',
    author: 'MiaoLab',
    version: '1.2.0',
    description: '高质量十段参量均衡与空间混响插件。',
    enabled: true,
    connected: true,
    ready: true,
    running: false,
    error: '',
    buttonLabel: '停用',
    toggleKind: 'disable',
    signed: true,
    bundled: false,
    signerShort: 'ab12cd34ef567890',
    canRemove: true,
    removeLabel: '卸载插件',
    canRollback: true,
    models: null,
    statusKind: 'effectPlaying',
    statusDetail: '',
    frameStats: null,
    controller: null,
    hasPanel: false,
    panel: null,
    presets: [
      { index: 0, label: '默认', active: true },
      { index: 1, label: '人声增强', active: false },
    ],
    parameters: [
      {
        index: 0,
        id: 'bypass',
        label: '启用增强',
        value: 1,
        physicalValue: 1,
        unit: '',
        isBoolean: true,
        min: 0,
        max: 1,
        step: 1,
      },
      {
        index: 1,
        id: 'gain',
        label: '主增益',
        value: 0.5,
        physicalValue: 0,
        unit: ' dB',
        isBoolean: false,
        min: -12,
        max: 12,
        step: 3,
      },
    ],
    tasks: [{ id: 'calibrate', label: '分析当前曲目' }],
    taskResultText: '最近一次分析：-14.2 LUFS',
    routing: {
      ready: true,
      active: '人声置前',
      presets: [{ id: 'vocal', label: '人声置前' }],
      saved: ['夜间模式'],
    },
    order: {
      index: 1,
      count: 3,
      canUp: true,
      canDown: true,
    },
    ...overrides,
  };
}

interface PanelBindingRecord {
  readonly id: number;
  readonly node: NodeHandle;
  pluginId: string;
  mount?: string | undefined;
  revision?: number | undefined;
  readonly versionSlot: SlotHandle<'scalar'>;
  readonly picture: ReactivePictureHandle;
}

interface PanelCallRecord {
  readonly id: number;
  readonly pluginId: string;
  readonly mount?: string | undefined;
  readonly revision?: number | undefined;
}

interface TestHarness {
  readonly mock: ReturnType<typeof createStrictMockLimCore>;
  readonly root: NodeHandle;
  readonly interactions: InteractionRegistry;
  readonly a11yNodes: Map<NodeHandle, LimA11yNodeSpec>;
  readonly activeScrolls: Set<number>;
  readonly activeElastics: Set<number>;
  readonly activeSprings: Set<number>;
  readonly activeCapabilities: Map<NodeHandle, number>;
  readonly dragAxes: Map<NodeHandle, 'any' | 'horizontal' | 'vertical'>;
  readonly activePanelBindings: Map<number, PanelBindingRecord>;
  readonly panelBindCalls: PanelCallRecord[];
  readonly panelUpdateCalls: PanelCallRecord[];
  readonly panelUnbindCalls: number[];
  readonly lifecycleEvents: string[];
  readonly springTargets: Array<{
    readonly id: number;
    readonly target: number;
    readonly snapped: boolean;
  }>;
  readonly elasticTargets: Array<{
    readonly id: number;
    readonly sx: number;
    readonly sy: number;
    readonly tx: number;
    readonly snapped: boolean;
  }>;
  findA11yNodes(predicate: (spec: LimA11yNodeSpec) => boolean): NodeHandle[];
  findButtons(label: string): NodeHandle[];
  findLiveTexts(predicate: (text: string) => boolean): string[];
  walkSubtree(node: NodeHandle): NodeHandle[];
  cleanup(): void;
}

function setupHarness(width = 390, height = 844): TestHarness {
  const mock = createStrictMockLimCore();
  g.__lim_core = mock.core;
  const root = mock.core.engine.createViewport(1, { width, height }, 2);

  const a11yNodes = new Map<NodeHandle, LimA11yNodeSpec>();
  const activeCapabilities = new Map<NodeHandle, number>();
  const dragAxes = new Map<NodeHandle, 'any' | 'horizontal' | 'vertical'>();
  const activeScrolls = new Set<number>();
  const activeElastics = new Set<number>();
  const activeSprings = new Set<number>();
  const activePanelBindings = new Map<number, PanelBindingRecord>();
  const panelBindCalls: PanelCallRecord[] = [];
  const panelUpdateCalls: PanelCallRecord[] = [];
  const panelUnbindCalls: number[] = [];
  const lifecycleEvents: string[] = [];
  const springTargets: Array<{
    readonly id: number;
    readonly target: number;
    readonly snapped: boolean;
  }> = [];
  const elasticTargets: Array<{
    readonly id: number;
    readonly sx: number;
    readonly sy: number;
    readonly tx: number;
    readonly snapped: boolean;
  }> = [];

  let nextScrollId = 1;
  let nextElasticId = 1;
  let nextSpringId = 1;
  let nextPanelId = 1;

  // Mirror removeNode, destroyPicture, destroySlot into `lifecycleEvents` so strict
  // `unbind -> removeNode -> destroyPicture -> destroySlot` ordering can be asserted.
  const origRemoveNode = mock.core.engine.removeNode.bind(mock.core.engine);
  mock.core.engine.removeNode = (node) => {
    const nid = mock.getNodeId(node);
    lifecycleEvents.push(`removeNode:#${nid}`);
    return origRemoveNode(node);
  };
  const origDestroySlot = mock.core.engine.destroySlot.bind(mock.core.engine);
  mock.core.engine.destroySlot = (slot) => {
    lifecycleEvents.push(`destroySlot:${slot.kind}`);
    origDestroySlot(slot);
  };
  mock.setOnDestroyPictureHook(() => {
    lifecycleEvents.push('destroyPicture');
  });

  g.__lim_host_io = {
    setNodeCapabilities(node, bits) {
      if (bits > 0) activeCapabilities.set(node, bits);
      else activeCapabilities.delete(node);
    },
    clearNodeCapabilities(node) {
      activeCapabilities.delete(node);
    },
    setNodeDragAxis(node, axis) {
      dragAxes.set(node, axis);
    },
  };

  g.__lim_a11y = {
    setNode(node, spec) {
      a11yNodes.set(node, spec);
    },
    removeNode(node) {
      a11yNodes.delete(node);
    },
    setFocus() {},
    setTitle() {},
    announce() {},
    isActive: () => true,
    nodeCount: () => a11yNodes.size,
    setActionHandler() {},
  };

  g.__lim_scroll = {
    create(_slot, _config) {
      const id = nextScrollId++;
      activeScrolls.add(id);
      return id;
    },
    setBounds() {},
    scrollTo() {},
    animateTo() {},
    cancel() {},
    offset: () => [0, 0] as const,
    destroy(id) {
      activeScrolls.delete(id);
    },
  };

  const springSlots = new Map<number, SlotHandle<'scalar'>>();
  const elasticSlots = new Map<
    number,
    { readonly slot: SlotHandle<'matrix'>; readonly px: number; readonly py: number }
  >();

  function writeElasticMatrix(id: number, sx: number, sy: number, tx: number, ty: number): void {
    const rec = elasticSlots.get(id);
    if (!rec) return;
    const mat: Matrix3 =
      sx === 1 && sy === 1 && tx === 0 && ty === 0
        ? [1, 0, 0, 0, 1, 0, 0, 0, 1]
        : [sx, 0, rec.px * (1 - sx) + tx, 0, sy, rec.py * (1 - sy) + ty, 0, 0, 1];
    mock.core.engine.setSlot(rec.slot, mat);
  }

  g.__lim_motion = {
    createSpring(slot, params) {
      const id = nextSpringId++;
      activeSprings.add(id);
      springSlots.set(id, slot);
      if (params.initial !== undefined) {
        mock.core.engine.setSlot(slot, params.initial);
      }
      return id;
    },
    setSpringTarget(id, target) {
      springTargets.push({ id, target, snapped: false });
      const slot = springSlots.get(id);
      if (slot) mock.core.engine.setSlot(slot, target);
    },
    snapSpring(id, target) {
      springTargets.push({ id, target, snapped: true });
      const slot = springSlots.get(id);
      if (slot) mock.core.engine.setSlot(slot, target);
    },
    impulseSpring() {},
    destroySpring(id) {
      activeSprings.delete(id);
      springSlots.delete(id);
    },
    createLiquidLens: () => 0,
    setLensTarget() {},
    snapLens() {},
    impulseLens() {},
    destroyLiquidLens() {},
    createHero: () => 0,
    setHeroState() {},
    impulseHero() {},
    destroyHero() {},
    createElastic(matrixSlot, _energySlot, params) {
      const id = nextElasticId++;
      activeElastics.add(id);
      elasticSlots.set(id, {
        slot: matrixSlot,
        px: params.pivotX ?? 0,
        py: params.pivotY ?? 0,
      });
      writeElasticMatrix(id, 1, 1, 0, 0);
      return id;
    },
    setElasticTarget(id, sx, sy, tx, ty) {
      elasticTargets.push({ id, sx, sy, tx, snapped: false });
      writeElasticMatrix(id, sx, sy, tx, ty);
    },
    impulseElastic() {},
    snapElastic(id, sx, sy, tx, ty) {
      elasticTargets.push({ id, sx, sy, tx, snapped: true });
      writeElasticMatrix(id, sx, sy, tx, ty);
    },
    destroyElastic(id) {
      activeElastics.delete(id);
      elasticSlots.delete(id);
    },
    createScalarTween(slot, params) {
      const id = nextSpringId++;
      activeSprings.add(id);
      springSlots.set(id, slot);
      if (params?.initial !== undefined) {
        mock.core.engine.setSlot(slot, params.initial);
      }
      return id;
    },
    startScalarTween(id, target) {
      springTargets.push({ id, target, snapped: false });
      const slot = springSlots.get(id);
      if (slot) mock.core.engine.setSlot(slot, target);
      return 1;
    },
    snapScalarTween(id, value) {
      springTargets.push({ id, target: value, snapped: true });
      const slot = springSlots.get(id);
      if (slot) mock.core.engine.setSlot(slot, value);
    },
    createMatrixTween(slot, params) {
      const id = nextElasticId++;
      activeElastics.add(id);
      elasticSlots.set(id, { slot, px: params?.pivot?.[0] ?? 0, py: params?.pivot?.[1] ?? 0 });
      const [sx, sy, tx, ty] = params?.initial ?? [1, 1, 0, 0];
      writeElasticMatrix(id, sx, sy, tx, ty);
      return id;
    },
    startMatrixTween(id, target) {
      const [sx, sy, tx, ty] = target;
      elasticTargets.push({ id, sx, sy, tx, snapped: false });
      writeElasticMatrix(id, sx, sy, tx, ty);
      return 1;
    },
    snapMatrixTween(id, value) {
      const [sx, sy, tx, ty] = value;
      elasticTargets.push({ id, sx, sy, tx, snapped: true });
      writeElasticMatrix(id, sx, sy, tx, ty);
    },
    setMatrixTweenPivot() {},
    cancelTween() {},
    destroyTween(id) {
      activeSprings.delete(id);
      springSlots.delete(id);
      activeElastics.delete(id);
      elasticSlots.delete(id);
    },
    createClock: () => 0,
    setClockRunning() {},
    destroyClock() {},
    isActive: () => false,
    hasActiveAnimations: () => false,
  };

  g.__lim_extension_panel = {
    bind(node, pluginId, versionSlot, mount, revision) {
      const id = nextPanelId++;
      const picture = mock.core.skia.recordPicture([]) as unknown as ReactivePictureHandle;
      const rec: PanelBindingRecord = { id, node, pluginId, mount, revision, versionSlot, picture };
      activePanelBindings.set(id, rec);
      panelBindCalls.push({ id, pluginId, mount, revision });
      lifecycleEvents.push(`bind:${id}:${pluginId}`);
      return { id, picture };
    },
    update(id, pluginId, mount, revision) {
      const rec = activePanelBindings.get(id);
      if (!rec) return false;
      rec.pluginId = pluginId;
      rec.mount = mount;
      rec.revision = revision;
      panelUpdateCalls.push({ id, pluginId, mount, revision });
      return true;
    },
    unbind(id) {
      const existed = activePanelBindings.delete(id);
      panelUnbindCalls.push(id);
      lifecycleEvents.push(`unbind:${id}`);
      return existed;
    },
  };

  const interactions = new InteractionRegistry();

  function walkSubtree(node: NodeHandle): NodeHandle[] {
    const result: NodeHandle[] = [node];
    for (const child of mock.core.engine.children(node)) {
      result.push(...walkSubtree(child));
    }
    return result;
  }

  function findA11yNodes(predicate: (spec: LimA11yNodeSpec) => boolean): NodeHandle[] {
    const matches: NodeHandle[] = [];
    for (const [node, spec] of a11yNodes) {
      if (mock.core.engine.containsNode(node) && predicate(spec)) {
        matches.push(node);
      }
    }
    return matches;
  }

  function findButtons(label: string): NodeHandle[] {
    return findA11yNodes((spec) => spec.role === A11yRole.Button && spec.label === label);
  }

  function findLiveTexts(predicate: (text: string) => boolean): string[] {
    const out: string[] = [];
    for (const [node, spec] of a11yNodes) {
      if (
        mock.core.engine.containsNode(node) &&
        (spec.role === A11yRole.Label || spec.role === A11yRole.Heading) &&
        spec.label !== undefined &&
        predicate(spec.label)
      ) {
        out.push(spec.label);
      }
    }
    return out;
  }

  function cleanup(): void {
    setTestUiIntentSink(null);
    clearPrimaryScrolls();
    interactions.clearAll();
    resetA11yRegistry();
    g.__lim_extension_panel = undefined;
    g.__lim_motion = undefined;
    g.__lim_scroll = undefined;
    g.__lim_a11y = undefined;
    g.__lim_host_io = undefined;
    g.__lim_core = undefined;
  }

  return {
    mock,
    root,
    interactions,
    a11yNodes,
    activeScrolls,
    activeElastics,
    activeSprings,
    activeCapabilities,
    dragAxes,
    activePanelBindings,
    panelBindCalls,
    panelUpdateCalls,
    panelUnbindCalls,
    lifecycleEvents,
    springTargets,
    elasticTargets,
    findA11yNodes,
    findButtons,
    findLiveTexts,
    walkSubtree,
    cleanup,
  };
}

let activeApp: MountedLimApp | null = null;
let activeHarness: TestHarness | null = null;

afterEach(() => {
  if (activeApp !== null) {
    activeApp.unmount();
    activeApp = null;
  }
  if (activeHarness !== null) {
    activeHarness.cleanup();
    activeHarness = null;
  }
});

// ---------------------------------------------------------------------------
// 1. Pure Store & Helper Unit Tests
// ---------------------------------------------------------------------------

describe('Plugins stores & pure helpers', () => {
  test('clampUnit, quantizeParamValue, and formatSignatureText match Rust rules', () => {
    expect(clampUnit(-0.4)).toBe(0);
    expect(clampUnit(Number.NaN)).toBe(0);
    expect(clampUnit(0.42)).toBe(0.42);
    expect(clampUnit(1.9)).toBe(1);

    // Stepped [-12, 12] step 3 => 8 intervals (0.125 each)
    expect(quantizeParamValue(0.2, -12, 12, 3)).toBeCloseTo(0.25, 6);
    expect(quantizeParamValue(0.5, -12, 12, 3)).toBeCloseTo(0.5, 6);
    expect(quantizeParamValue(1.5, -12, 12, 3)).toBe(1);
    expect(quantizeParamValue(-0.3, -12, 12, 3)).toBe(0);
    // Continuous (step === 0) passes through clamped
    expect(quantizeParamValue(0.37, 0, 100, 0)).toBeCloseTo(0.37, 6);

    expect(formatSignatureText({ signed: true, bundled: false, signerShort: 'abc123456789' })).toBe(
      '作者签名  abc123456789…',
    );
    expect(formatSignatureText({ signed: false, bundled: true, signerShort: '' })).toBe(
      '随应用安装',
    );
    expect(formatSignatureText({ signed: false, bundled: false, signerShort: '' })).toBe(
      '本地导入 · 未签名',
    );
  });

  test('createPluginsCatalogStore derives catalog visibility and emits typed intents with guards', () => {
    const intents: UiIntent[] = [];
    const store = createPluginsCatalogStore((i) => intents.push(i));

    expect(store.mbx()).toBeFalse();
    expect(store.showCatalogSection()).toBeTrue();
    expect(store.emptyMessage()).toBe('当前设备尚未提供插件运行环境。');

    // Busy blocks importPackage
    store.sync({
      mbx: true,
      busy: true,
      scanning: false,
      error: '',
      attached: false,
      preview: null,
      items: [],
    });
    expect(store.emptyMessage()).toBe('还没有安装插件。可从本机导入音效、视频处理或控制器。');
    store.importPackage();
    expect(intents).toEqual([]);

    // Non-busy allows import + refresh; preview with empty items hides catalog section
    store.sync({
      mbx: true,
      busy: false,
      scanning: false,
      error: '',
      attached: true,
      preview: samplePreview({ replacing: true, canDefer: true }),
      items: [],
    });
    expect(store.showCatalogSection()).toBeFalse();
    store.importPackage();
    store.refresh();
    store.installPreview();
    store.deferPreview();
    store.discardPreview();

    // Openable vs non-openable items
    store.openPlugin(sampleCatalogItem({ id: 'open.ok', openable: true }));
    store.openPlugin(sampleCatalogItem({ id: 'open.no', openable: false }));

    expect(intents).toEqual([
      { kind: 'extensionAction', op: 'import' },
      { kind: 'extensionAction', op: 'refresh' },
      { kind: 'extensionAction', op: 'install' },
      { kind: 'extensionAction', op: 'defer' },
      { kind: 'extensionAction', op: 'discard' },
      { kind: 'go', route: 'plugin', params: { id: 'open.ok', extension: true } },
    ]);

    // reset() returns catalog store to clean default state
    store.reset();
    expect(store.mbx()).toBeFalse();
    expect(store.preview()).toBeNull();
    expect(store.items()).toEqual([]);
    expect(store.loadFailure()).toBeNull();
  });

  test('TS derivation helpers cover statusKind, frameStats, controller.job, panel.errorCode, routing, and model sizeBytes', () => {
    expect(formatPluginStatusText({ statusKind: 'custom', statusDetail: '未启用' })).toBe('未启用');
    expect(formatPluginStatusText({ statusKind: 'running', statusDetail: '' })).toBe(
      '后台任务运行中',
    );
    expect(formatPluginStatusText({ statusKind: 'window', statusDetail: '分轨运行中' })).toBe(
      '分轨运行中',
    );
    expect(formatPluginStatusText({ statusKind: 'model', statusDetail: '模型就绪' })).toBe(
      '模型就绪',
    );
    expect(formatPluginStatusText({ statusKind: 'video', statusDetail: '插帧激活' })).toBe(
      '插帧激活',
    );
    expect(formatPluginStatusText({ statusKind: 'service', statusDetail: '' })).toBe(
      '插件服务已启用',
    );
    expect(formatPluginStatusText({ statusKind: 'effectPlaying', statusDetail: '' })).toBe(
      '正在处理播放音频',
    );
    expect(formatPluginStatusText({ statusKind: 'effectWaiting', statusDetail: '' })).toBe(
      '音效已启用，等待播放',
    );
    expect(formatPluginStatusText({ statusKind: 'controller', statusDetail: '' })).toBe(
      '控制器已启用',
    );
    expect(formatPluginStatusText({ statusKind: 'task', statusDetail: '' })).toBe('可运行后台任务');
    expect(formatPluginStatusText({ statusKind: 'audioPlaying', statusDetail: '' })).toBe(
      '正在处理播放音频',
    );
    expect(formatPluginStatusText({ statusKind: 'audioWaiting', statusDetail: '' })).toBe(
      '已连接，等待播放',
    );

    expect(formatPluginFrameInfo(null)).toBeNull();
    expect(
      formatPluginFrameInfo({ detail: 'RIFE 2x', effectiveFps: 60, inserted: 120, late: 0 }),
    ).toBe('RIFE 2x · 目标 60 fps · 已插入 120 帧 · 迟到 0 帧');

    expect(formatPluginPanelError({ error: '', errorCode: 'invalidPanelSize' })).toBe(
      '面板文件大小不正确',
    );
    expect(formatPluginPanelError({ error: 'syntax error', errorCode: 'panelLoadFailed' })).toBe(
      '面板加载失败 · syntax error',
    );
    expect(formatPluginPanelError({ error: 'oom', errorCode: 'panelRenderFailed' })).toBe(
      '面板显示失败 · oom',
    );
    expect(formatPluginPanelError({ error: '自定义错误', errorCode: null })).toBe('自定义错误');

    expect(formatModelSize(38_500_000)).toBe('38.5 MB');
    expect(formatModelSize(96_000_000)).toBe('96.0 MB');
    expect(formatModelSize(512_000)).toBe('512 KB');

    expect(
      derivePluginControllerJob({
        message: '正在分析',
        progress: 0.5,
        running: true,
        cancelled: false,
        failed: false,
        hasArtifact: false,
      }),
    ).toEqual({
      text: '正在分析 · 50%',
      failed: false,
      running: true,
      buttonLabel: '取消任务',
      cancel: true,
    });
    expect(
      derivePluginControllerJob({
        message: '',
        progress: 1,
        running: false,
        cancelled: false,
        failed: false,
        hasArtifact: true,
      }),
    ).toEqual({
      text: '任务已完成',
      failed: false,
      running: false,
      buttonLabel: '导出结果',
      cancel: false,
    });
    expect(
      derivePluginControllerJob({
        message: '',
        progress: 0,
        running: false,
        cancelled: true,
        failed: false,
        hasArtifact: false,
      }).text,
    ).toBe('任务已取消');
    expect(
      derivePluginControllerJob({
        message: '',
        progress: 0,
        running: false,
        cancelled: false,
        failed: true,
        hasArtifact: false,
      }).text,
    ).toBe('任务未完成');

    const dryRouting = derivePluginRouting({
      ready: true,
      active: '',
      presets: [{ id: 'vocal', label: '人声置前' }],
      saved: ['夜间模式'],
    });
    expect(dryRouting.activeLabel).toBe('原始分轨');
    expect(dryRouting.presets).toEqual([
      { id: 'dry', label: '原始分轨', active: true },
      { id: 'vocal', label: '人声置前', active: false },
    ]);

    const vocalRouting = derivePluginRouting({
      ready: true,
      active: '人声置前',
      presets: [
        { id: 'dry', label: '原始分轨' },
        { id: 'vocal', label: '人声置前' },
      ],
      saved: [],
    });
    expect(vocalRouting.activeLabel).toBe('人声置前');
    expect(vocalRouting.presets).toEqual([
      { id: 'dry', label: '原始分轨', active: false },
      { id: 'vocal', label: '人声置前', active: true },
    ]);
  });

  test('createPluginDetailStore enforces state guards, non-empty IDs, confirm overlays, graph menu, and reset()', () => {
    const intents: UiIntent[] = [];
    const store = createPluginDetailStore((i) => intents.push(i));

    // Absent plugin ignores item-scoped actions except refresh
    store.refresh();
    store.toggleEnabled();
    store.removePlugin();
    expect(intents).toEqual([{ kind: 'extensionAction', op: 'refresh' }]);
    intents.length = 0;

    // Disabled plugin with offline models allows enable, remove, rollback, model actions (direct when no overlay)
    store.sync({
      pluginId: 'com.demo.eq',
      present: true,
      loading: false,
      mbx: true,
      item: sampleDetailItem({
        enabled: false,
        toggleKind: 'enable',
        buttonLabel: '启用',
        models: {
          selectedId: 'small',
          selectedName: 'Small Model',
          selectedFilename: 'small.onnx',
          progress: null,
          importing: false,
          canRemoveModel: false,
          items: [
            {
              id: 'small',
              name: 'Small Model',
              sizeBytes: 42_000_000,
              local: false,
              selected: true,
            },
            {
              id: 'large',
              name: 'Large Model',
              sizeBytes: 128_000_000,
              local: true,
              selected: false,
            },
          ],
        },
      }),
    });

    store.toggleEnabled();
    store.removePlugin();
    store.rollbackPlugin();
    store.selectModel('large');
    store.importSelectedModel();
    store.removeSelectedModel(); // blocked because canRemoveModel === false
    store.setPreset(1); // blocked while disabled
    store.panelHit(0, 'm-1', 1); // blocked while disabled

    // Switch canRemoveModel -> true
    store.sync({
      pluginId: 'com.demo.eq',
      present: true,
      loading: false,
      mbx: true,
      item: sampleDetailItem({
        enabled: false,
        toggleKind: 'modelCancel',
        models: {
          selectedId: 'large',
          selectedName: 'Large Model',
          selectedFilename: 'large.onnx',
          progress: null,
          importing: false,
          canRemoveModel: true,
          items: [],
        },
      }),
    });
    store.toggleEnabled();
    store.removeSelectedModel();

    // Enabled + connected + ready plugin with controller + panel + controls + routing + order
    store.sync({
      pluginId: 'com.demo.eq',
      present: true,
      loading: false,
      mbx: true,
      item: sampleDetailItem({
        enabled: true,
        connected: true,
        ready: true,
        running: false,
        toggleKind: 'disable',
        controller: {
          error: '连接中断',
          job: {
            message: '运行中',
            progress: 0.4,
            running: true,
            cancelled: false,
            failed: false,
            hasArtifact: false,
          },
          commands: [{ key: 'export', label: '导出配置' }],
        },
      }),
    });
    store.toggleEnabled();
    store.reloadPlugin();
    store.triggerControllerJob();
    store.runControllerCommand('export');
    store.panelHit(2, 'm-1', 3);
    store.panelHit(2, '', 3); // rejected: empty mount
    store.panelHit(2, '   ', 3); // rejected: whitespace mount
    store.panelHit(2, 'm-1', -1); // rejected: negative revision
    store.panelHit(2, 'm-1', 1.5); // rejected: non-integer revision
    store.panelHit(2, 'm-1', Number.NaN); // rejected: NaN revision
    store.panelSlider(3, 1.4);
    store.setPreset(1);
    store.setPreset(99); // unknown index with no label -> blocked
    store.setParam(0, 0);
    store.setParam(1, 0.2); // quantized to 0.25 for [-12, 12] step 3
    store.setParam(99, 0.5); // unknown index with no paramId -> blocked
    store.runTask('calibrate');
    store.selectGraphPreset('vocal');
    store.openGraphMenu(); // no-op when overlay not injected
    store.moveOrder(-1);
    store.moveOrder(1);
    store.cancelTask(); // blocked when running === false

    // Running === true allows cancelTask and blocks runTask
    store.sync({
      pluginId: 'com.demo.eq',
      present: true,
      loading: false,
      mbx: true,
      item: sampleDetailItem({ running: true }),
    });
    store.runTask('calibrate'); // blocked while running
    store.cancelTask();

    expect(intents).toEqual([
      { kind: 'extensionAction', op: 'enable', id: 'com.demo.eq' },
      { kind: 'extensionAction', op: 'remove', id: 'com.demo.eq' },
      { kind: 'extensionAction', op: 'rollback', id: 'com.demo.eq' },
      { kind: 'extensionAction', op: 'modelSelect', id: 'com.demo.eq', model: 'large' },
      { kind: 'extensionAction', op: 'modelImport', id: 'com.demo.eq', model: 'small' },
      { kind: 'extensionAction', op: 'modelCancel', id: 'com.demo.eq' },
      { kind: 'extensionAction', op: 'modelRemove', id: 'com.demo.eq', model: 'large' },
      { kind: 'extensionAction', op: 'disable', id: 'com.demo.eq' },
      { kind: 'extensionAction', op: 'reload', id: 'com.demo.eq' },
      { kind: 'extensionAction', op: 'controllerJob', id: 'com.demo.eq', cancel: true },
      { kind: 'extensionAction', op: 'controllerAction', id: 'com.demo.eq', actionKey: 'export' },
      {
        kind: 'extensionAction',
        op: 'panelHit',
        id: 'com.demo.eq',
        hitIndex: 2,
        mount: 'm-1',
        revision: 3,
      },
      { kind: 'extensionAction', op: 'panelSlider', id: 'com.demo.eq', hitIndex: 3, value: 1 },
      {
        kind: 'extensionAction',
        op: 'setPreset',
        id: 'com.demo.eq',
        presetLabel: '人声增强',
      },
      {
        kind: 'extensionAction',
        op: 'setParam',
        id: 'com.demo.eq',
        paramId: 'bypass',
        value: 0,
      },
      {
        kind: 'extensionAction',
        op: 'setParam',
        id: 'com.demo.eq',
        paramId: 'gain',
        value: 0.25,
      },
      { kind: 'extensionAction', op: 'runTask', id: 'com.demo.eq', taskId: 'calibrate' },
      { kind: 'extensionAction', op: 'graphPreset', id: 'com.demo.eq', preset: 'vocal' },
      { kind: 'extensionAction', op: 'move', id: 'com.demo.eq', delta: -1 },
      { kind: 'extensionAction', op: 'move', id: 'com.demo.eq', delta: 1 },
      { kind: 'extensionAction', op: 'cancel', id: 'com.demo.eq' },
    ]);

    // DI overlay path: confirm dialogs & graph menu via TsOverlayStore
    const overlayIntents: UiIntent[] = [];
    const overlay = createTsOverlayStore(() => {});
    const diStore = createPluginDetailStore(
      { emitIntent: (i) => overlayIntents.push(i), overlay },
      {
        pluginId: 'com.demo.eq',
        present: true,
        loading: false,
        mbx: true,
        item: sampleDetailItem({
          enabled: false,
          canRemove: true,
          canRollback: true,
          models: {
            selectedId: 'large',
            selectedName: '高清模型',
            selectedFilename: 'hq.onnx',
            progress: null,
            importing: false,
            canRemoveModel: true,
            items: [],
          },
        }),
      },
    );

    // removePlugin -> confirm dialog (cancel does not emit, confirm emits)
    diStore.removePlugin();
    expect(overlay.activeKind()).toBe('confirm');
    overlay.dismiss();
    expect(overlayIntents).toEqual([]);
    diStore.removePlugin();
    expect(overlay.confirmActive()).toBeTrue();
    expect(overlayIntents).toEqual([{ kind: 'extensionAction', op: 'remove', id: 'com.demo.eq' }]);
    overlayIntents.length = 0;

    // rollbackPlugin -> confirm dialog
    diStore.rollbackPlugin();
    expect(overlay.activeKind()).toBe('confirm');
    expect(overlay.confirmActive()).toBeTrue();
    expect(overlayIntents).toEqual([
      { kind: 'extensionAction', op: 'rollback', id: 'com.demo.eq' },
    ]);
    overlayIntents.length = 0;

    // removeSelectedModel -> confirm dialog
    diStore.removeSelectedModel();
    expect(overlay.activeKind()).toBe('confirm');
    expect(overlay.confirmActive()).toBeTrue();
    expect(overlayIntents).toEqual([
      { kind: 'extensionAction', op: 'modelRemove', id: 'com.demo.eq', model: 'large' },
    ]);
    overlayIntents.length = 0;

    // Enable plugin -> openGraphMenu builds import / save / restore / remove menu
    diStore.sync({
      pluginId: 'com.demo.eq',
      present: true,
      loading: false,
      mbx: true,
      item: sampleDetailItem({
        enabled: true,
        connected: true,
        ready: true,
        routing: {
          ready: true,
          active: '人声置前',
          presets: [{ id: 'vocal', label: '人声置前' }],
          saved: ['夜间模式'],
        },
      }),
    });

    diStore.openGraphMenu([20, 40, 200, 40]);
    const activeMenu = overlay.active();
    expect(activeMenu?.kind).toBe('menu');
    if (activeMenu?.kind === 'menu') {
      expect(activeMenu.items.map((item) => item.label)).toEqual([
        '粘贴场景 JSON',
        '保存当前场景',
        '应用 · 夜间模式',
        '删除 · 夜间模式',
      ]);
    }
    // Select '粘贴场景 JSON' -> opens input modal, rejects empty, submits graphOp:'import'
    expect(overlay.selectMenu(0)).toBeTrue();
    expect(overlay.activeKind()).toBe('input');
    expect(overlay.submitInput('   ')).not.toBeNull();
    expect(overlay.submitInput('{"nodes":[]}')).toBeNull();
    expect(overlayIntents).toEqual([
      {
        kind: 'extensionAction',
        op: 'graphOp',
        id: 'com.demo.eq',
        graphOp: 'import',
        value: '{"nodes":[]}',
      },
    ]);
    overlayIntents.length = 0;

    // Select '保存当前场景' -> input prefilled with active name, submits graphOp:'save'
    diStore.openGraphMenu([20, 40, 200, 40]);
    expect(overlay.selectMenu(1)).toBeTrue();
    const saveInput = overlay.active();
    expect(saveInput?.kind).toBe('input');
    if (saveInput?.kind === 'input') {
      expect(saveInput.initialValue).toBe('人声置前');
    }
    expect(overlay.submitInput('自定义方案')).toBeNull();
    expect(overlayIntents).toEqual([
      {
        kind: 'extensionAction',
        op: 'graphOp',
        id: 'com.demo.eq',
        graphOp: 'save',
        value: '自定义方案',
      },
    ]);
    overlayIntents.length = 0;

    // Select '应用 · 夜间模式' -> emits graphOp:'restore'
    diStore.openGraphMenu([20, 40, 200, 40]);
    expect(overlay.selectMenu(2)).toBeTrue();
    expect(overlayIntents).toEqual([
      {
        kind: 'extensionAction',
        op: 'graphOp',
        id: 'com.demo.eq',
        graphOp: 'restore',
        value: '夜间模式',
      },
    ]);
    overlayIntents.length = 0;

    // Select '删除 · 夜间模式' -> confirm dialog -> emits graphOp:'remove'
    diStore.openGraphMenu([20, 40, 200, 40]);
    expect(overlay.selectMenu(3)).toBeTrue();
    expect(overlay.activeKind()).toBe('confirm');
    expect(overlay.confirmActive()).toBeTrue();
    expect(overlayIntents).toEqual([
      {
        kind: 'extensionAction',
        op: 'graphOp',
        id: 'com.demo.eq',
        graphOp: 'remove',
        value: '夜间模式',
      },
    ]);

    // reset() restores default empty detail state
    diStore.reset();
    expect(diStore.present()).toBeFalse();
    expect(diStore.loading()).toBeTrue();
    expect(diStore.activeItem()).toBeNull();
    expect(diStore.loadFailure()).toBeNull();
  });

  test('C1-05: PluginDetailView & mountPluginDetailPage render full/banner RetryState and emit typed retry intents', () => {
    const harness = setupHarness(1138, 711);
    activeHarness = harness;

    const intents: UiIntent[] = [];
    setTestUiIntentSink((intent) => intents.push(intent));

    const makeAddress = (
      detailData: PluginDetailProjection,
      loadFailure: PluginDetailPageAddress['loadFailure'] = null,
    ): PluginDetailPageAddress => ({
      w: 1138,
      h: 711,
      viewportHeight: 711,
      dpr: 2,
      top: 56,
      bottom: 0,
      mini: 0,
      route: 'plugin',
      params: { id: detailData.pluginId, extension: true },
      settings: null,
      systemDark: false,
      fullscreen: false,
      reduced: false,
      loading: detailData.loading,
      failed: loadFailure !== null && loadFailure !== undefined,
      loadFailure,
      generation: 'g1',
      snapshot: {
        frame: makeFrame(1138, 711),
        pluginDetailData: detailData,
        empty: detailData.item === null,
        hasGrid: false,
        next: false,
        pending: detailData.loading,
        authenticated: true,
        userId: '1',
      },
    });

    const detailStore = createPluginDetailStore({ emitIntent: emitUiIntent });
    const addrSig = signal<PluginDetailPageAddress>(
      makeAddress(
        {
          pluginId: 'com.demo.eq',
          present: false,
          loading: false,
          mbx: true,
          item: null,
        },
        { phase: 'initial', message: '插件详情加载失败', retryable: true },
      ),
    );

    let mountedSync: ((next: PluginDetailPageAddress) => void) | null = null;
    activeApp = mountLimApp(
      (scope) => {
        const mounted = mountPluginDetailPage(scope, {
          address: addrSig,
          dark: signal(false),
          reduced: signal(false),
          interactions: harness.interactions,
          stores: { pluginDetail: detailStore },
        });
        mountedSync = mounted.sync;
        return mounted.node;
      },
      { viewport: 1, root: harness.root },
    );
    flushAll();

    // 1. item === null && phase === 'initial' -> full RetryState (H2) suppresses missing notice
    expect(detailStore.loadFailure()).toEqual({
      phase: 'initial',
      message: '插件详情加载失败',
      retryable: true,
    });
    expect(
      harness.findA11yNodes(
        (s) => s.role === A11yRole.Heading && s.level === 2 && s.label === '加载失败',
      ),
    ).toHaveLength(1);
    expect(harness.findLiveTexts((t) => t === '插件详情加载失败')).toHaveLength(1);
    expect(harness.findLiveTexts((t) => t === '未找到这个插件，请确认安装状态。')).toHaveLength(0);

    harness.interactions.dispatchClick(harness.findButtons('重试')[0]!);
    expect(intents).toEqual([{ kind: 'retry', phase: 'initial' }]);
    intents.length = 0;

    // 2. Loaded item + refresh failure -> top banner RetryState (H3) preserves detail header
    const refreshAddr = makeAddress(
      {
        pluginId: 'com.demo.eq',
        present: true,
        loading: false,
        mbx: true,
        item: sampleDetailItem({ name: '十段均衡器' }),
      },
      { phase: 'refresh', message: '刷新插件详情失败', retryable: true },
    );
    addrSig(refreshAddr);
    mountedSync!(refreshAddr);
    flushAll();

    expect(
      harness.findA11yNodes(
        (s) => s.role === A11yRole.Heading && s.level === 3 && s.label === '刷新失败',
      ),
    ).toHaveLength(1);
    expect(harness.findLiveTexts((t) => t === '刷新插件详情失败')).toHaveLength(1);
    expect(harness.findLiveTexts((t) => t === '十段均衡器')).toHaveLength(1);

    harness.interactions.dispatchClick(harness.findButtons('重试')[0]!);
    expect(intents).toEqual([{ kind: 'retry', phase: 'refresh' }]);
    intents.length = 0;

    // 3. Clearing failure removes RetryState cleanly with zero leaks on unmount
    const cleanAddr = makeAddress(
      {
        pluginId: 'com.demo.eq',
        present: true,
        loading: false,
        mbx: true,
        item: sampleDetailItem({ name: '十段均衡器' }),
      },
      null,
    );
    addrSig(cleanAddr);
    mountedSync!(cleanAddr);
    flushAll();

    expect(detailStore.loadFailure()).toBeNull();
    expect(harness.findButtons('重试')).toHaveLength(0);

    activeApp.unmount();
    activeApp = null;
    flushAll();
    expect(harness.mock.liveNodeCount()).toBe(1);
    expect(harness.mock.core.engine.slotCount()).toBe(0);
  });
});

// ---------------------------------------------------------------------------
// 2. Plugins Catalog Page View & Mount Tests
// ---------------------------------------------------------------------------

describe('PluginsView & mountPluginsPage', () => {
  test('renders centered 640dp layout across breakpoints, import/preview/defer/installed/skeleton/empty/error states, and dark theme', () => {
    const harness = setupHarness(1138, 711);
    activeHarness = harness;

    const width = signal(1138);
    const height = signal(711);
    const viewportHeight = signal(711);
    const frame = signal<PageFrame>(makeFrame(1138, 711));
    const dark = signal(false);
    const reduced = signal(false);
    const intents: UiIntent[] = [];

    const store = createPluginsCatalogStore((i) => intents.push(i), {
      mbx: false,
      busy: false,
      scanning: false,
      error: '',
      attached: false,
      preview: null,
      items: [],
    });

    activeApp = mountLimApp(
      (scope) =>
        PluginsView(scope, {
          width,
          height,
          viewportHeight,
          frame,
          dark,
          reduced,
          store,
          interactions: harness.interactions,
        }),
      { viewport: 1, root: harness.root },
    );
    flushAll();

    // Center the 640dp column in the 768dp frame, keeping the scroll surface full width.
    const outerScroll = harness.mock.core.engine.children(harness.root)[0]!;
    const outerStyle = harness.mock.getNodeStyle(outerScroll);
    expect(outerStyle?.position).toBe(harness.mock.core.taffy.Position.Absolute);
    const contentNode = harness.mock.core.engine.children(outerScroll)[0]!;
    const contentStyle = harness.mock.getNodeStyle(contentNode);
    const left = (contentStyle?.padding?.left as unknown as DimLike | undefined)?.value;
    const right = (contentStyle?.padding?.right as unknown as DimLike | undefined)?.value;
    expect(left).toBe(185);
    expect(right).toBe(185);
    expect(contentStyle?.alignItems).toBe(harness.mock.core.taffy.AlignItems.Center);
    const column = harness.mock.core.engine.children(contentNode)[0]!;
    const colWidth = dimLength(harness.mock.getNodeStyle(column)?.size?.width);
    expect(colWidth).toBe(640);
    expect(left! + (width() - left! - right! - colWidth!) / 2).toBeCloseTo(249, 2);
    expect((contentStyle?.padding?.top as unknown as DimLike)?.value).toBe(64);
    expect((contentStyle?.padding?.bottom as unknown as DimLike)?.value).toBe(edgeMargin(1138));

    // When mbx === false, no import button exists; empty card displays environment notice.
    expect(harness.findButtons('导入 .mbx')).toHaveLength(0);
    expect(harness.findLiveTexts((t) => t === '当前设备尚未提供插件运行环境。')).toHaveLength(1);
    const refreshBtn = harness.findButtons('刷新插件列表')[0]!;
    expect(harness.interactions.dispatchClick(refreshBtn)).toBeTrue();
    expect(intents).toEqual([{ kind: 'extensionAction', op: 'refresh' }]);
    intents.length = 0;

    // Switch to scanning skeleton -> 2 skeleton cards of height 68dp
    store.sync({
      mbx: true,
      busy: false,
      scanning: true,
      error: '',
      attached: false,
      preview: null,
      items: [],
    });
    flushAll();

    const importBtn = harness.findButtons('导入 .mbx')[0]!;
    expect(harness.interactions.dispatchClick(importBtn)).toBeTrue();
    expect(intents).toEqual([{ kind: 'extensionAction', op: 'import' }]);
    intents.length = 0;

    const skelCards = harness.walkSubtree(harness.root).filter((n) => {
      const shapeKind = harness.mock.getNodeVisual(n)?.shape?.kind;
      return (
        dimLength(harness.mock.getNodeStyle(n)?.size?.height) === PLUGINS_ITEM_CARD_HEIGHT &&
        (shapeKind === 'SelfRRect' || shapeKind === 'RRect')
      );
    });
    expect(skelCards).toHaveLength(2);
    expect(dimLength(harness.mock.getNodeStyle(skelCards[0]!)?.size?.width)).toBe(
      PLUGINS_MAX_CONTENT_WIDTH,
    );

    // Busy disables import button & changes label to '正在读取…'; error hides skeleton/empty
    store.sync({
      mbx: true,
      busy: true,
      scanning: false,
      error: '扫描插件目录失败',
      attached: false,
      preview: null,
      items: [],
    });
    flushAll();
    expect(harness.findLiveTexts((t) => t === '扫描插件目录失败')).toHaveLength(1);
    const busyBtn = harness.findButtons('正在读取…')[0]!;
    expect(harness.a11yNodes.get(busyBtn)?.disabled).toBeTrue();
    harness.interactions.dispatchClick(busyBtn);
    expect(intents).toEqual([]);

    // Preview with empty items hides catalog section (aligning with Catalog.ts)
    store.sync({
      mbx: true,
      busy: false,
      scanning: false,
      error: '',
      attached: true,
      preview: samplePreview({ replacing: true, canDefer: true, deferred: false }),
      items: [],
    });
    flushAll();
    expect(harness.findButtons('刷新插件列表')).toHaveLength(0);
    expect(
      harness.findLiveTexts((t) => t.includes('十段均衡器') && t.includes('1.4 MiB')),
    ).toHaveLength(1);
    expect(harness.findLiveTexts((t) => t.includes('签名 ab12cd34ef56…'))).toHaveLength(1);

    const updateBtn = harness.findButtons('确认更新')[0]!;
    const cancelBtn = harness.findButtons('取消')[0]!;
    const deferBtn = harness.findButtons('本次播放结束后更新')[0]!;
    harness.interactions.dispatchClick(updateBtn);
    harness.interactions.dispatchClick(deferBtn);
    harness.interactions.dispatchClick(cancelBtn);
    expect(intents).toEqual([
      { kind: 'extensionAction', op: 'install' },
      { kind: 'extensionAction', op: 'defer' },
      { kind: 'extensionAction', op: 'discard' },
    ]);
    intents.length = 0;

    // Preview deferred + installed items shows both preview and catalog list
    store.sync({
      mbx: true,
      busy: false,
      scanning: false,
      error: '',
      attached: true,
      preview: samplePreview({
        replacing: false,
        signed: false,
        deferred: true,
        canDefer: false,
      }),
      items: [
        sampleCatalogItem({ id: 'ext.a', name: '插件 A', openable: true }),
        sampleCatalogItem({ id: 'ext.b', name: '插件 B', openable: false }),
      ],
    });
    flushAll();
    expect(harness.findButtons('确认安装')).toHaveLength(1);
    expect(harness.findButtons('本次播放结束后更新')).toHaveLength(0);
    expect(
      harness.findLiveTexts((t) => t === '本次播放结束或切换曲目时更新。退出应用将取消预约。'),
    ).toHaveLength(1);
    expect(harness.findLiveTexts((t) => t.includes('未签名'))).toHaveLength(1);
    expect(harness.findButtons('刷新插件列表')).toHaveLength(1);

    const cardA = harness.findButtons('插件 A')[0]!;
    const cardB = harness.findButtons('插件 B')[0]!;
    expect(harness.a11yNodes.get(cardA)?.disabled).toBeFalse();
    expect(harness.a11yNodes.get(cardB)?.disabled).toBeTrue();

    // Verify light -> dark theme updates card surface fill
    expect(harness.mock.getNodeVisual(cardA)?.underlay?.[0]).toMatchObject({
      op: 'shape',
      paint: { color: color4f(LIGHT_PALETTE.surface) },
    });
    dark(true);
    flushAll();
    expect(harness.mock.getNodeVisual(cardA)?.underlay?.[0]).toMatchObject({
      op: 'shape',
      paint: { color: color4f(DARK_PALETTE.surface) },
    });

    // Click openable vs unopenable item
    harness.interactions.dispatchClick(cardA);
    harness.interactions.dispatchClick(cardB);
    expect(intents).toEqual([
      { kind: 'go', route: 'plugin', params: { id: 'ext.a', extension: true } },
    ]);

    // Phone width (390dp) clamps column width below 640dp
    width(390);
    height(844);
    viewportHeight(844);
    frame(makeFrame(390, 844));
    flushAll();
    expect(dimLength(harness.mock.getNodeStyle(cardA)?.size?.width)).toBe(358);

    // Unmount leaks zero resources
    activeApp.unmount();
    activeApp = null;
    flushAll();
    expect(harness.mock.liveNodeCount()).toBe(1);
    expect(harness.mock.core.engine.slotCount()).toBe(0);
    expect(harness.mock.livePictureCount()).toBe(0);
    expect(harness.activeScrolls.size).toBe(0);
    expect(harness.activeCapabilities.size).toBe(0);
  });

  test('mountPluginsPage matches NativePageContext contract and syncs snapshots', () => {
    const harness = setupHarness(390, 844);
    activeHarness = harness;

    const intents: UiIntent[] = [];
    setTestUiIntentSink((intent) => intents.push(intent));

    const makeAddress = (pluginsData: PluginsCatalogProjection): PluginsPageAddress => ({
      w: 390,
      h: 844,
      viewportHeight: 844,
      dpr: 2,
      top: 56,
      bottom: 0,
      mini: 0,
      route: 'plugins',
      params: null,
      settings: null,
      systemDark: false,
      fullscreen: false,
      reduced: false,
      loading: false,
      failed: false,
      generation: 'g1',
      snapshot: {
        empty: pluginsData.items.length === 0,
        hasGrid: false,
        next: false,
        pending: false,
        authenticated: true,
        userId: '1',
        frame: makeFrame(390, 844),
        pluginsData,
      },
    });

    const addrSig = signal<PluginsPageAddress>(
      makeAddress({
        mbx: true,
        busy: false,
        scanning: false,
        error: '',
        attached: false,
        preview: null,
        items: [sampleCatalogItem({ id: 'ext.one', name: '空间音频' })],
      }),
    );
    const dark = signal(false);
    const reduced = signal(false);

    // Compile-time check that mountPluginsPage accepts NativePageContext + DomainStores
    const checkNativeMount: (
      scope: Parameters<typeof mountPluginsPage>[0],
      ctx: NativePageContext & { readonly stores: DomainStores },
    ) => MountedNativePage = mountPluginsPage;
    expect(typeof checkNativeMount).toBe('function');

    const pluginsStore = createPluginsCatalogStore({ emitIntent: emitUiIntent });
    let mountedRef: ReturnType<typeof mountPluginsPage> | null = null;
    activeApp = mountLimApp(
      (scope) => {
        mountedRef = mountPluginsPage(scope, {
          address: addrSig,
          dark,
          reduced,
          interactions: harness.interactions,
          stores: { plugins: pluginsStore },
        });
        return mountedRef.node;
      },
      { viewport: 1, root: harness.root },
    );
    flushAll();

    const itemNode = harness.findButtons('空间音频')[0]!;
    harness.interactions.dispatchClick(itemNode);
    expect(intents).toEqual([
      { kind: 'go', route: 'plugin', params: { id: 'ext.one', extension: true } },
    ]);

    const nextAddr = makeAddress({
      mbx: true,
      busy: false,
      scanning: false,
      error: '',
      attached: false,
      preview: null,
      items: [sampleCatalogItem({ id: 'ext.two', name: '超分辨率' })],
    });
    addrSig(nextAddr);
    mountedRef!.sync(nextAddr);
    flushAll();

    expect(harness.findButtons('超分辨率')).toHaveLength(1);
    expect(harness.findButtons('空间音频')).toHaveLength(0);
  });

  test('unifies host loadFailure and projection.error into RetryState, suppresses fake empty state, and sets primary scroll', () => {
    const harness = setupHarness(1138, 711);
    activeHarness = harness;

    const intents: UiIntent[] = [];
    setTestUiIntentSink((intent) => intents.push(intent));

    const makeAddress = (
      pluginsData: PluginsCatalogProjection,
      loadFailure: PluginsPageAddress['loadFailure'] = null,
    ): PluginsPageAddress => ({
      w: 1138,
      h: 711,
      viewportHeight: 711,
      dpr: 2,
      top: 56,
      bottom: 0,
      mini: 0,
      route: 'plugins',
      params: null,
      settings: null,
      systemDark: false,
      fullscreen: false,
      reduced: false,
      loading: pluginsData.scanning,
      failed: loadFailure !== null && loadFailure !== undefined,
      loadFailure,
      generation: 'g1',
      snapshot: {
        empty: pluginsData.items.length === 0,
        hasGrid: false,
        next: false,
        pending: pluginsData.scanning,
        authenticated: true,
        userId: '1',
        frame: makeFrame(1138, 711),
        pluginsData,
      },
    });

    // 1. projection.error with empty items normalizes to initial RetryState and suppresses empty notice
    const initialErrAddr = makeAddress({
      mbx: true,
      busy: false,
      scanning: false,
      error: '扫描插件目录失败',
      attached: false,
      preview: null,
      items: [],
    });
    const addrSig = signal<PluginsPageAddress>(initialErrAddr);
    const dark = signal(false);
    const reduced = signal(false);

    const pluginsStore = createPluginsCatalogStore({ emitIntent: emitUiIntent });
    let mountedRef: ReturnType<typeof mountPluginsPage> | null = null;
    activeApp = mountLimApp(
      (scope) => {
        mountedRef = mountPluginsPage(scope, {
          address: addrSig,
          dark,
          reduced,
          interactions: harness.interactions,
          stores: { plugins: pluginsStore },
        });
        return mountedRef.node;
      },
      { viewport: 1, root: harness.root },
    );
    flushAll();

    expect(harness.activeScrolls.size).toBe(1);
    expect(getPrimaryScrollId()).toBe(Array.from(harness.activeScrolls)[0]!);
    expect(harness.findLiveTexts((t) => t === '加载失败')).toHaveLength(1);
    expect(harness.findLiveTexts((t) => t === '扫描插件目录失败')).toHaveLength(1);
    expect(
      harness.findLiveTexts((t) => t === '还没有安装插件。可从本机导入音效、视频处理或控制器。'),
    ).toHaveLength(0);

    harness.interactions.dispatchClick(harness.findButtons('重试')[0]!);
    expect(intents).toEqual([{ kind: 'retry', phase: 'initial' }]);
    intents.length = 0;

    // 2. projection.error with installed items normalizes to refresh banner and preserves items
    const refreshProjErrAddr = makeAddress({
      mbx: true,
      busy: false,
      scanning: false,
      error: '刷新插件列表失败',
      attached: false,
      preview: null,
      items: [sampleCatalogItem({ id: 'ext.a', name: '均衡器' })],
    });
    addrSig(refreshProjErrAddr);
    mountedRef!.sync(refreshProjErrAddr);
    flushAll();

    expect(harness.findLiveTexts((t) => t === '刷新失败')).toHaveLength(1);
    expect(harness.findLiveTexts((t) => t === '刷新插件列表失败')).toHaveLength(1);
    expect(harness.findButtons('均衡器')).toHaveLength(1);
    harness.interactions.dispatchClick(harness.findButtons('重试')[0]!);
    expect(intents).toEqual([{ kind: 'retry', phase: 'refresh' }]);
    intents.length = 0;

    // 3. Host loadFailure takes priority over projection.error (including append phase)
    const hostPriorityAddr = makeAddress(
      {
        mbx: true,
        busy: false,
        scanning: false,
        error: '旧的投影错误',
        attached: false,
        preview: null,
        items: [sampleCatalogItem({ id: 'ext.a', name: '均衡器' })],
      },
      { phase: 'append', message: '宿主追加失败', retryable: true },
    );
    addrSig(hostPriorityAddr);
    mountedRef!.sync(hostPriorityAddr);
    flushAll();

    expect(harness.findLiveTexts((t) => t === '加载更多失败')).toHaveLength(1);
    expect(harness.findLiveTexts((t) => t === '宿主追加失败')).toHaveLength(1);
    expect(harness.findLiveTexts((t) => t === '旧的投影错误')).toHaveLength(0);
    harness.interactions.dispatchClick(harness.findButtons('重试')[0]!);
    expect(intents).toEqual([{ kind: 'retry', phase: 'append' }]);

    activeApp.unmount();
    activeApp = null;
    flushAll();
    expect(getPrimaryScrollId()).toBeNull();
    expect(harness.mock.liveNodeCount()).toBe(1);
    expect(harness.mock.core.engine.slotCount()).toBe(0);
  });
});

// ---------------------------------------------------------------------------
// 3. Plugin Detail Page View, Default Controls, Models, Routing & Order Tests
// ---------------------------------------------------------------------------

describe('PluginDetailView & mountPluginDetailPage', () => {
  test('renders loading skeleton (>150dp), missing state, disabled state with models, and version actions', () => {
    const harness = setupHarness(1138, 711);
    activeHarness = harness;

    const width = signal(1138);
    const height = signal(711);
    const viewportHeight = signal(711);
    const frame = signal<PageFrame>(makeFrame(1138, 711));
    const dark = signal(false);
    const reduced = signal(false);
    const intents: UiIntent[] = [];

    const store = createPluginDetailStore((i) => intents.push(i), {
      pluginId: 'com.demo.ai',
      present: false,
      loading: true,
      mbx: true,
      item: null,
    });

    activeApp = mountLimApp(
      (scope) =>
        PluginDetailView(scope, {
          width,
          height,
          viewportHeight,
          frame,
          dark,
          reduced,
          store,
          interactions: harness.interactions,
        }),
      { viewport: 1, root: harness.root },
    );
    flushAll();

    // Loading state has refresh button + 132dp panel skeleton + 48dp header skeleton + 12dp ID (> 150dp)
    const loadingRefresh = harness.findA11yNodes((s) => s.label === '刷新插件状态')[0]!;
    harness.interactions.dispatchClick(loadingRefresh);
    expect(intents).toEqual([{ kind: 'extensionAction', op: 'refresh' }]);
    intents.length = 0;

    const panelSkelNodes = harness
      .walkSubtree(harness.root)
      .filter(
        (n) =>
          dimLength(harness.mock.getNodeStyle(n)?.size?.height) === PLUGIN_PANEL_SKELETON_HEIGHT,
      );
    expect(panelSkelNodes).toHaveLength(1);
    expect(dimLength(harness.mock.getNodeStyle(panelSkelNodes[0]!)?.size?.width)).toBe(
      PLUGIN_DETAIL_MAX_CONTENT_WIDTH,
    );
    // Total loading skeleton height = 48 (header) + 12 (gap) + 12 (id) + 12 (gap) + 132 (panel) = 216 > 150
    const skeletonHeights = harness
      .walkSubtree(harness.root)
      .map((n) => dimLength(harness.mock.getNodeStyle(n)?.size?.height) ?? 0);
    expect(skeletonHeights.some((h) => h === 48)).toBeTrue();
    expect(skeletonHeights.some((h) => h === 132)).toBeTrue();

    // Missing state
    store.sync({
      pluginId: 'com.demo.ai',
      present: false,
      loading: false,
      mbx: true,
      item: null,
    });
    flushAll();
    expect(harness.findLiveTexts((t) => t === '未找到这个插件，请确认安装状态。')).toHaveLength(1);
    const missingRefresh = harness.findButtons('刷新插件状态')[0]!;
    harness.interactions.dispatchClick(missingRefresh);
    expect(intents).toEqual([{ kind: 'extensionAction', op: 'refresh' }]);
    intents.length = 0;

    // Present + Disabled + Models picker (import local file path) + Version management
    store.sync({
      pluginId: 'com.demo.ai',
      present: true,
      loading: false,
      mbx: true,
      item: sampleDetailItem({
        id: 'com.demo.ai',
        name: 'AI 伴奏分离',
        enabled: false,
        buttonLabel: '启用',
        toggleKind: 'enable',
        error: '上次运行发生异常',
        canRemove: true,
        removeLabel: '卸载插件',
        canRollback: true,
        models: {
          selectedId: 'm1',
          selectedName: '轻量模型',
          selectedFilename: 'demucs-lite.onnx',
          progress: null,
          importing: false,
          canRemoveModel: false,
          items: [
            { id: 'm1', name: '轻量模型', sizeBytes: 38_500_000, local: false, selected: true },
            { id: 'm2', name: '高清模型', sizeBytes: 96_000_000, local: true, selected: false },
          ],
        },
      }),
    });
    flushAll();

    // Disabled state must NOT mount controls / switches / sliders / routing
    expect(harness.findA11yNodes((s) => s.role === A11yRole.Switch)).toHaveLength(0);
    expect(harness.findA11yNodes((s) => s.role === A11yRole.Slider)).toHaveLength(0);
    expect(harness.findLiveTexts((t) => t === '上次运行发生异常')).toHaveLength(1);
    expect(harness.findLiveTexts((t) => t.startsWith('作者签名  '))).toHaveLength(1);
    expect(harness.findLiveTexts((t) => t === 'demucs-lite.onnx')).toHaveLength(1);
    expect(harness.findLiveTexts((t) => t.includes('只启用你信任的插件'))).toHaveLength(1);

    harness.interactions.dispatchClick(harness.findButtons('启用')[0]!);
    harness.interactions.dispatchClick(harness.findButtons('卸载插件')[0]!);
    harness.interactions.dispatchClick(harness.findButtons('回退版本')[0]!);
    harness.interactions.dispatchClick(harness.findButtons('选用 高清模型')[0]!);
    harness.interactions.dispatchClick(harness.findButtons('导入本地文件')[0]!);

    expect(intents).toEqual([
      { kind: 'extensionAction', op: 'enable', id: 'com.demo.ai' },
      { kind: 'extensionAction', op: 'remove', id: 'com.demo.ai' },
      { kind: 'extensionAction', op: 'rollback', id: 'com.demo.ai' },
      { kind: 'extensionAction', op: 'modelSelect', id: 'com.demo.ai', model: 'm2' },
      { kind: 'extensionAction', op: 'modelImport', id: 'com.demo.ai', model: 'm1' },
    ]);
    intents.length = 0;

    // Switch canRemoveModel -> true
    store.sync({
      pluginId: 'com.demo.ai',
      present: true,
      loading: false,
      mbx: true,
      item: sampleDetailItem({
        id: 'com.demo.ai',
        enabled: false,
        buttonLabel: '启用',
        toggleKind: 'enable',
        models: {
          selectedId: 'm2',
          selectedName: '高清模型',
          selectedFilename: 'demucs-hq.onnx',
          progress: null,
          importing: false,
          canRemoveModel: true,
          items: [
            { id: 'm1', name: '轻量模型', sizeBytes: 38_500_000, local: false, selected: false },
            { id: 'm2', name: '高清模型', sizeBytes: 96_000_000, local: true, selected: true },
          ],
        },
      }),
    });
    flushAll();
    harness.interactions.dispatchClick(
      harness.findA11yNodes((s) => s.label === '移除所选模型')[0]!,
    );
    expect(intents).toEqual([
      { kind: 'extensionAction', op: 'modelRemove', id: 'com.demo.ai', model: 'm2' },
    ]);
    intents.length = 0;

    // Model download progress state + modelCancel toggle
    store.sync({
      pluginId: 'com.demo.ai',
      present: true,
      loading: false,
      mbx: true,
      item: sampleDetailItem({
        id: 'com.demo.ai',
        enabled: false,
        buttonLabel: '取消',
        toggleKind: 'modelCancel',
        models: {
          selectedId: 'm1',
          selectedName: '轻量模型',
          selectedFilename: 'demucs-lite.onnx',
          progress: 65,
          importing: false,
          canRemoveModel: false,
          items: [],
        },
      }),
    });
    flushAll();
    expect(harness.findLiveTexts((t) => t === '正在下载 轻量模型  ·  65%')).toHaveLength(1);
    // 4dp ProgressBar track with 65% inner fill exists
    const progressBarTracks = harness
      .walkSubtree(harness.root)
      .filter((n) => dimLength(harness.mock.getNodeStyle(n)?.size?.height) === 4);
    expect(progressBarTracks.length).toBeGreaterThanOrEqual(1);
    const fillChild = harness.mock.core.engine.children(progressBarTracks[0]!)[0];
    expect(fillChild).toBeDefined();
    expect(
      (harness.mock.getNodeStyle(fillChild!)?.size?.width as unknown as DimLike)?.value,
    ).toBeCloseTo(0.65, 2);
    harness.interactions.dispatchClick(harness.findButtons('取消')[0]!);
    expect(intents).toEqual([{ kind: 'extensionAction', op: 'modelCancel', id: 'com.demo.ai' }]);
    intents.length = 0;

    // Model import progress state ('正在导入') and enabled locked model state ('停用后可切换模型')
    store.sync({
      pluginId: 'com.demo.ai',
      present: true,
      loading: false,
      mbx: true,
      item: sampleDetailItem({
        id: 'com.demo.ai',
        enabled: false,
        buttonLabel: '取消',
        toggleKind: 'modelCancel',
        models: {
          selectedId: 'm1',
          selectedName: '轻量模型',
          selectedFilename: 'demucs-lite.onnx',
          progress: 40,
          importing: true,
          canRemoveModel: false,
          items: [],
        },
      }),
    });
    flushAll();
    expect(harness.findLiveTexts((t) => t === '正在导入 轻量模型  ·  40%')).toHaveLength(1);

    store.sync({
      pluginId: 'com.demo.ai',
      present: true,
      loading: false,
      mbx: true,
      item: sampleDetailItem({
        id: 'com.demo.ai',
        enabled: true,
        buttonLabel: '停用',
        toggleKind: 'disable',
        models: {
          selectedId: 'm1',
          selectedName: '轻量模型',
          selectedFilename: 'demucs-lite.onnx',
          progress: null,
          importing: false,
          canRemoveModel: true,
          items: [],
        },
      }),
    });
    flushAll();
    expect(harness.findLiveTexts((t) => t === '轻量模型  ·  停用后可切换模型')).toHaveLength(1);
  });

  test('drives default controls (presets, Switch, quantized slider drag/click, tasks, controller, routing, order, cancel) and reducedMotion', () => {
    const harness = setupHarness(1138, 711);
    activeHarness = harness;

    const width = signal(1138);
    const height = signal(711);
    const viewportHeight = signal(711);
    const frame = signal<PageFrame>(makeFrame(1138, 711));
    const dark = signal(false);
    const reduced = signal(false);
    const intents: UiIntent[] = [];

    const overlay = createTsOverlayStore((i) => intents.push(i));
    const store = createPluginDetailStore(
      { emitIntent: (i) => intents.push(i), overlay },
      {
        pluginId: 'com.demo.eq',
        present: true,
        loading: false,
        mbx: true,
        item: sampleDetailItem({
          frameStats: { detail: 'RIFE 2x', effectiveFps: 60, inserted: 120, late: 0 },
          controller: {
            error: '控制器超时',
            job: {
              message: '正在分析',
              progress: 0.5,
              running: true,
              cancelled: false,
              failed: false,
              hasArtifact: false,
            },
            commands: [{ key: 'measure', label: '测量响度' }],
          },
        }),
      },
    );

    activeApp = mountLimApp(
      (scope) =>
        PluginDetailView(scope, {
          width,
          height,
          viewportHeight,
          frame,
          dark,
          reduced,
          store,
          interactions: harness.interactions,
        }),
      { viewport: 1, root: harness.root },
    );
    flushAll();

    // 1. Controller retry, job button (derived '取消任务'), command button
    expect(
      harness.findLiveTexts((t) => t === 'RIFE 2x · 目标 60 fps · 已插入 120 帧 · 迟到 0 帧'),
    ).toHaveLength(1);
    expect(harness.findLiveTexts((t) => t === '正在分析 · 50%')).toHaveLength(1);
    harness.interactions.dispatchClick(harness.findA11yNodes((s) => s.label === '重试控制器')[0]!);
    harness.interactions.dispatchClick(harness.findA11yNodes((s) => s.label === '取消任务')[0]!);
    harness.interactions.dispatchClick(harness.findA11yNodes((s) => s.label === '测量响度')[0]!);

    // 2. Preset chip click
    harness.interactions.dispatchClick(harness.findA11yNodes((s) => s.label === '人声增强')[0]!);

    // 3. Boolean parameter Switch click (value: 1 -> next false -> 0)
    const switchNode = harness.findA11yNodes(
      (s) => s.role === A11yRole.Switch && s.label === '启用增强',
    )[0]!;
    harness.interactions.dispatchClick(switchNode);

    // 4. Stepped parameter Slider click & drag quantization (contentWidth=640, railWidth=620)
    const sliderNode = harness.findA11yNodes(
      (s) => s.role === A11yRole.Slider && s.label === '主增益',
    )[0]!;
    // Parameter slider must declare horizontal drag axis to arbitrate with vertical ScrollView
    expect(harness.dragAxes.get(sliderNode)).toBe('horizontal');
    expect(getPrimaryScrollId()).toBe(Array.from(harness.activeScrolls)[0]!);
    const expectedRailW = PLUGIN_DETAIL_MAX_CONTENT_WIDTH - 20; // 620
    // Click at 20% of 620 = 124 -> quantizes [-12,12] step 3 to 0.25
    harness.interactions.dispatchClick(sliderNode, makePointer(expectedRailW * 0.2));
    // Drag Move to 74% -> quantizes to 0.75
    harness.interactions.dispatchDrag(sliderNode, expectedRailW * 0.74, 22, DragPhase.Move);
    // Drag Cancel -> must NOT emit
    harness.interactions.dispatchDrag(sliderNode, 0, 22, DragPhase.Cancel);

    // 5. Task button
    harness.interactions.dispatchClick(
      harness.findA11yNodes((s) => s.label === '分析当前曲目')[0]!,
    );

    // 6. Routing preset chip + manage scenes button (opens pure-TS overlay menu)
    harness.interactions.dispatchClick(harness.findA11yNodes((s) => s.label === '原始分轨')[0]!);
    harness.interactions.dispatchClick(
      harness.findA11yNodes((s) => s.label === '管理分轨场景')[0]!,
    );
    expect(overlay.activeKind()).toBe('menu');
    expect(overlay.selectMenu(2)).toBeTrue(); // '应用 · 夜间模式'

    // 7. Order up / down
    harness.interactions.dispatchClick(harness.findA11yNodes((s) => s.label === '上移')[0]!);
    harness.interactions.dispatchClick(harness.findA11yNodes((s) => s.label === '下移')[0]!);

    expect(intents).toEqual([
      { kind: 'extensionAction', op: 'reload', id: 'com.demo.eq' },
      { kind: 'extensionAction', op: 'controllerJob', id: 'com.demo.eq', cancel: true },
      { kind: 'extensionAction', op: 'controllerAction', id: 'com.demo.eq', actionKey: 'measure' },
      {
        kind: 'extensionAction',
        op: 'setPreset',
        id: 'com.demo.eq',
        presetLabel: '人声增强',
      },
      {
        kind: 'extensionAction',
        op: 'setParam',
        id: 'com.demo.eq',
        paramId: 'bypass',
        value: 0,
      },
      {
        kind: 'extensionAction',
        op: 'setParam',
        id: 'com.demo.eq',
        paramId: 'gain',
        value: 0.25,
      },
      {
        kind: 'extensionAction',
        op: 'setParam',
        id: 'com.demo.eq',
        paramId: 'gain',
        value: 0.75,
      },
      { kind: 'extensionAction', op: 'runTask', id: 'com.demo.eq', taskId: 'calibrate' },
      { kind: 'extensionAction', op: 'graphPreset', id: 'com.demo.eq', preset: 'dry' },
      { kind: 'run', command: 'ui.dismiss' },
      {
        kind: 'extensionAction',
        op: 'graphOp',
        id: 'com.demo.eq',
        graphOp: 'restore',
        value: '夜间模式',
      },
      { kind: 'extensionAction', op: 'move', id: 'com.demo.eq', delta: -1 },
      { kind: 'extensionAction', op: 'move', id: 'com.demo.eq', delta: 1 },
    ]);
    intents.length = 0;

    // Verify reducedMotion snaps Switch spring/elastic immediately on value update
    reduced(true);
    flushAll();
    const prevSpringCount = harness.springTargets.length;
    store.sync({
      pluginId: 'com.demo.eq',
      present: true,
      loading: false,
      mbx: true,
      item: sampleDetailItem({
        running: true,
        parameters: [
          {
            index: 0,
            id: 'bypass',
            label: '启用增强',
            value: 0,
            physicalValue: 0,
            unit: '',
            isBoolean: true,
            min: 0,
            max: 1,
            step: 1,
          },
          {
            index: 1,
            id: 'gain',
            label: '主增益',
            value: 0.75,
            physicalValue: 6,
            unit: ' dB',
            isBoolean: false,
            min: -12,
            max: 12,
            step: 3,
          },
        ],
        routing: { ready: false, active: '人声置前', presets: [], saved: [] },
        order: { index: 0, count: 2, canUp: false, canDown: true },
      }),
    });
    flushAll();

    // Spring snapped directly to 0 under reducedMotion
    const newSprings = harness.springTargets.slice(prevSpringCount);
    expect(newSprings.some((s) => s.snapped && s.target === 0)).toBeTrue();

    // Running === true shows '取消任务', disables task button; routing.ready === false shows skeleton;
    // canUp === false hides '上移'
    expect(harness.findButtons('上移')).toHaveLength(0);
    expect(harness.findButtons('管理分轨场景')).toHaveLength(0);
    const disabledTaskBtn = harness.findButtons('分析当前曲目')[0]!;
    expect(harness.a11yNodes.get(disabledTaskBtn)?.disabled).toBeTrue();
    harness.interactions.dispatchClick(disabledTaskBtn);
    harness.interactions.dispatchClick(harness.findButtons('取消任务')[0]!);
    expect(intents).toEqual([{ kind: 'extensionAction', op: 'cancel', id: 'com.demo.eq' }]);
    intents.length = 0;

    // Not-ready state disables presets, switch, and slider
    store.sync({
      pluginId: 'com.demo.eq',
      present: true,
      loading: false,
      mbx: true,
      item: sampleDetailItem({ connected: true, ready: false }),
    });
    flushAll();
    const disabledPreset = harness.findA11yNodes((s) => s.label === '人声增强')[0]!;
    const disabledSwitch = harness.findA11yNodes((s) => s.role === A11yRole.Switch)[0]!;
    const disabledSlider = harness.findA11yNodes((s) => s.role === A11yRole.Slider)[0]!;
    expect(harness.a11yNodes.get(disabledPreset)?.disabled).toBeTrue();
    expect(harness.a11yNodes.get(disabledSwitch)?.disabled).toBeTrue();
    expect(harness.a11yNodes.get(disabledSlider)?.disabled).toBeTrue();
    harness.interactions.dispatchClick(disabledPreset);
    harness.interactions.dispatchClick(disabledSwitch);
    harness.interactions.dispatchClick(disabledSlider, makePointer(310));
    harness.interactions.dispatchDrag(disabledSlider, 310, 22, DragPhase.Move);
    expect(intents).toEqual([]);

    // Dark theme switch works cleanly & unmount leaves zero leaks
    dark(true);
    flushAll();
    activeApp.unmount();
    activeApp = null;
    flushAll();
    expect(harness.mock.liveNodeCount()).toBe(1);
    expect(harness.mock.core.engine.slotCount()).toBe(0);
    expect(harness.mock.livePictureCount()).toBe(0);
    expect(harness.activeScrolls.size).toBe(0);
    expect(harness.activeElastics.size).toBe(0);
    expect(harness.activeSprings.size).toBe(0);
    expect(harness.activeCapabilities.size).toBe(0);
  });

  test('mountPluginDetailPage matches NativePageContext contract and syncs snapshots', () => {
    const harness = setupHarness(390, 844);
    activeHarness = harness;

    const intents: UiIntent[] = [];
    setTestUiIntentSink((intent) => intents.push(intent));

    const makeAddress = (detail: PluginDetailProjection): PluginDetailPageAddress => ({
      w: 390,
      h: 844,
      viewportHeight: 844,
      dpr: 2,
      top: 56,
      bottom: 0,
      mini: 0,
      route: 'plugin',
      params: { id: detail.pluginId, extension: true },
      settings: null,
      systemDark: false,
      fullscreen: false,
      reduced: false,
      loading: false,
      failed: false,
      generation: 'g1',
      snapshot: {
        empty: false,
        hasGrid: false,
        next: false,
        pending: false,
        authenticated: true,
        userId: '1',
        frame: makeFrame(390, 844),
        pluginDetailData: detail,
      },
    });

    const addrSig = signal<PluginDetailPageAddress>(
      makeAddress({
        pluginId: 'com.demo.eq',
        present: true,
        loading: false,
        mbx: true,
        item: sampleDetailItem({ enabled: true, buttonLabel: '停用', toggleKind: 'disable' }),
      }),
    );
    const dark = signal(false);
    const reduced = signal(false);

    // Compile-time check against NativePageContext + DomainStores contract
    const checkNativeMount: (
      scope: Parameters<typeof mountPluginDetailPage>[0],
      ctx: NativePageContext & { readonly stores: DomainStores },
    ) => MountedNativePage = mountPluginDetailPage;
    expect(typeof checkNativeMount).toBe('function');

    const detailStore = createPluginDetailStore({ emitIntent: emitUiIntent });
    let mountedRef: ReturnType<typeof mountPluginDetailPage> | null = null;
    activeApp = mountLimApp(
      (scope) => {
        mountedRef = mountPluginDetailPage(scope, {
          address: addrSig,
          dark,
          reduced,
          interactions: harness.interactions,
          stores: { pluginDetail: detailStore },
        });
        return mountedRef.node;
      },
      { viewport: 1, root: harness.root },
    );
    flushAll();

    harness.interactions.dispatchClick(harness.findButtons('停用')[0]!);
    expect(intents).toEqual([{ kind: 'extensionAction', op: 'disable', id: 'com.demo.eq' }]);

    const nextAddr = makeAddress({
      pluginId: 'com.demo.eq',
      present: true,
      loading: false,
      mbx: true,
      item: sampleDetailItem({ enabled: false, buttonLabel: '启用', toggleKind: 'enable' }),
    });
    addrSig(nextAddr);
    mountedRef!.sync(nextAddr);
    flushAll();

    expect(harness.findButtons('启用')).toHaveLength(1);
    expect(harness.findButtons('停用')).toHaveLength(0);
  });
});

// ---------------------------------------------------------------------------
// 4. ExtensionPanelSurface Sandbox Host & Strict Disposal Tests
// ---------------------------------------------------------------------------

describe('ExtensionPanelSurface sandbox host & PluginDetailView panel integration', () => {
  test('validates hit rects and clamps slider ratios accurately', () => {
    expect(isValidPanelHitRect([10, 5, 100, 30], 300, 120)).toBeTrue();
    expect(isValidPanelHitRect([-1, 5, 100, 30], 300, 120)).toBeFalse();
    expect(isValidPanelHitRect([10, 5, 0, 30], 300, 120)).toBeFalse();
    expect(isValidPanelHitRect([250, 5, 60, 30], 300, 120)).toBeFalse();
    expect(isValidPanelHitRect([10, 5, Number.NaN, 30], 300, 120)).toBeFalse();

    expect(computePanelSliderRatio(-10, 200)).toBe(0);
    expect(computePanelSliderRatio(50, 200)).toBeCloseTo(0.25, 6);
    expect(computePanelSliderRatio(250, 200)).toBe(1);
    expect(computePanelSliderRatio(50, 0)).toBe(0);
  });

  test('binds native picture, updates versionSlot on revision changes, handles click & slider drag hits, and enforces strict unbind -> removeNode -> destroyPicture -> destroySlot order', () => {
    const harness = setupHarness(1138, 711);
    activeHarness = harness;

    const width = signal(1138);
    const height = signal(711);
    const viewportHeight = signal(711);
    const frame = signal<PageFrame>(makeFrame(1138, 711));
    const dark = signal(false);
    const reduced = signal(false);
    const intents: UiIntent[] = [];

    const initialHits: readonly PluginPanelHitProjection[] = [
      { hitIndex: 0, rect: [16, 12, 120, 40], kind: 'click' },
      { hitIndex: 1, rect: [20, 68, 200, 28], kind: 'slider', paramIndex: 0 },
      // Invalid out-of-bounds hit must be ignored
      { hitIndex: 99, rect: [600, 10, 100, 30], kind: 'click' },
    ];

    const store = createPluginDetailStore((i) => intents.push(i), {
      pluginId: 'com.demo.panel',
      present: true,
      loading: false,
      mbx: true,
      item: sampleDetailItem({
        id: 'com.demo.panel',
        hasPanel: true,
        connected: true,
        ready: true,
        panel: {
          state: 'loading',
          error: '',
          height: 0,
          mount: '',
          revision: 0,
          hits: [],
        },
      }),
    });

    activeApp = mountLimApp(
      (scope) =>
        PluginDetailView(scope, {
          width,
          height,
          viewportHeight,
          frame,
          dark,
          reduced,
          store,
          interactions: harness.interactions,
        }),
      { viewport: 1, root: harness.root },
    );
    flushAll();

    // Loading state renders 132dp skeleton and creates zero panel bindings
    expect(harness.panelBindCalls).toHaveLength(0);
    expect(harness.activePanelBindings.size).toBe(0);

    // Transition loading -> ready mounts ExtensionPanelSurface
    store.sync({
      pluginId: 'com.demo.panel',
      present: true,
      loading: false,
      mbx: true,
      item: sampleDetailItem({
        id: 'com.demo.panel',
        hasPanel: true,
        connected: true,
        ready: true,
        panel: {
          state: 'ready',
          error: '',
          height: 112,
          mount: 'm-1',
          revision: 1,
          hits: initialHits,
        },
      }),
    });
    flushAll();

    expect(harness.panelBindCalls).toEqual([
      { id: 1, pluginId: 'com.demo.panel', mount: 'm-1', revision: 1 },
    ]);
    const binding = harness.activePanelBindings.get(1)!;
    expect(binding).toBeDefined();
    const initialVersionToken = harness.mock.core.engine.getSlot(binding.versionSlot);
    expect(initialVersionToken).toBeGreaterThan(0);
    expect(harness.mock.getNodeStyle(binding.node)?.position).toBe(
      harness.mock.core.taffy.Position.Relative,
    );
    expect(dimLength(harness.mock.getNodeStyle(binding.node)?.size?.width)).toBe(
      PLUGIN_DETAIL_MAX_CONTENT_WIDTH,
    );
    expect(dimLength(harness.mock.getNodeStyle(binding.node)?.size?.height)).toBe(112);

    // Picture draw op attached on surface node
    const surfaceVisual = harness.mock.getNodeVisual(binding.node);
    expect(surfaceVisual?.content?.[0]).toMatchObject({
      op: 'picture',
      handle: binding.picture,
    });

    // Valid hit overlays mounted (2 valid, 1 out-of-bounds filtered out)
    const clickHitNode = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === 'panel-hit-0',
    )[0]!;
    const sliderHitNode = harness.findA11yNodes(
      (s) => s.role === A11yRole.Slider && s.label === 'panel-slider-1',
    )[0]!;
    // ExtensionPanelSurface slider overlay must declare horizontal drag axis
    expect(harness.dragAxes.get(sliderHitNode)).toBe('horizontal');
    expect(harness.findA11yNodes((s) => s.label === 'panel-hit-99')).toHaveLength(0);

    // Check Absolute positioning of hit overlays
    const sliderStyle = harness.mock.getNodeStyle(sliderHitNode);
    expect(sliderStyle?.position).toBe(harness.mock.core.taffy.Position.Absolute);
    expect((sliderStyle?.inset?.left as unknown as DimLike)?.value).toBe(20);
    expect((sliderStyle?.inset?.top as unknown as DimLike)?.value).toBe(68);
    expect(dimLength(sliderStyle?.size?.width)).toBe(200);
    expect(dimLength(sliderStyle?.size?.height)).toBe(28);

    // Trigger click hit, slider click, slider drag Down/Move/Up/Cancel (clamping out-of-range)
    harness.interactions.dispatchClick(clickHitNode);
    harness.interactions.dispatchClick(sliderHitNode, makePointer(50, 14)); // 50/200 = 0.25
    harness.interactions.dispatchDrag(sliderHitNode, 150, 14, DragPhase.Down); // 0.75
    harness.interactions.dispatchDrag(sliderHitNode, 260, 14, DragPhase.Move); // clamped to 1
    harness.interactions.dispatchDrag(sliderHitNode, -20, 14, DragPhase.Up); // clamped to 0
    harness.interactions.dispatchDrag(sliderHitNode, 100, 14, DragPhase.Cancel); // ignored

    expect(intents).toEqual([
      {
        kind: 'extensionAction',
        op: 'panelHit',
        id: 'com.demo.panel',
        hitIndex: 0,
        mount: 'm-1',
        revision: 1,
      },
      {
        kind: 'extensionAction',
        op: 'panelSlider',
        id: 'com.demo.panel',
        hitIndex: 1,
        value: 0.25,
        mount: 'm-1',
        paramIndex: 0,
        revision: 1,
      },
      {
        kind: 'extensionAction',
        op: 'panelSlider',
        id: 'com.demo.panel',
        hitIndex: 1,
        value: 0.75,
        mount: 'm-1',
        paramIndex: 0,
        revision: 1,
      },
      {
        kind: 'extensionAction',
        op: 'panelSlider',
        id: 'com.demo.panel',
        hitIndex: 1,
        value: 1,
        mount: 'm-1',
        paramIndex: 0,
        revision: 1,
        dragContinue: true,
      },
      {
        kind: 'extensionAction',
        op: 'panelSlider',
        id: 'com.demo.panel',
        hitIndex: 1,
        value: 0,
        mount: 'm-1',
        paramIndex: 0,
        revision: 1,
        dragContinue: true,
      },
    ]);
    intents.length = 0;

    // Revision update writes monotonically increasing versionSlot WITHOUT rebinding panel
    store.sync({
      pluginId: 'com.demo.panel',
      present: true,
      loading: false,
      mbx: true,
      item: sampleDetailItem({
        id: 'com.demo.panel',
        hasPanel: true,
        connected: true,
        ready: true,
        panel: {
          state: 'ready',
          error: '',
          height: 128,
          mount: 'm-1',
          revision: 4,
          hits: initialHits,
        },
      }),
    });
    flushAll();
    expect(harness.panelBindCalls).toHaveLength(1);
    expect(harness.panelUpdateCalls).toEqual([
      { id: 1, pluginId: 'com.demo.panel', mount: 'm-1', revision: 4 },
    ]);
    expect(harness.mock.core.engine.getSlot(binding.versionSlot)).toBeGreaterThan(
      initialVersionToken,
    );
    expect(dimLength(harness.mock.getNodeStyle(binding.node)?.size?.height)).toBe(128);

    // Disconnecting (connected: false) removes hit overlays while keeping panel picture alive
    store.sync({
      pluginId: 'com.demo.panel',
      present: true,
      loading: false,
      mbx: true,
      item: sampleDetailItem({
        id: 'com.demo.panel',
        hasPanel: true,
        connected: false,
        ready: true,
        panel: {
          state: 'ready',
          error: '',
          height: 128,
          mount: 'm-1',
          revision: 4,
          hits: initialHits,
        },
      }),
    });
    flushAll();
    expect(harness.activePanelBindings.size).toBe(1);
    expect(harness.findA11yNodes((s) => s.label === 'panel-hit-0')).toHaveLength(0);
    expect(harness.findA11yNodes((s) => s.label === 'panel-slider-1')).toHaveLength(0);
    expect(harness.interactions.dispatchClick(clickHitNode)).toBeFalse();

    // Transition ready -> error tears down ExtensionPanelSurface in strict order:
    // unbind -> removeNode -> destroyPicture -> destroySlot
    const surfaceNodeId = harness.mock.getNodeId(binding.node);
    harness.lifecycleEvents.length = 0;
    store.sync({
      pluginId: 'com.demo.panel',
      present: true,
      loading: false,
      mbx: true,
      item: sampleDetailItem({
        id: 'com.demo.panel',
        hasPanel: true,
        connected: true,
        ready: true,
        panel: {
          state: 'error',
          error: '面板脚本超出预算',
          errorCode: 'panelRenderFailed',
          height: 0,
          mount: '',
          revision: 4,
          hits: [],
        },
      }),
    });
    flushAll();

    expect(harness.findLiveTexts((t) => t === '面板显示失败 · 面板脚本超出预算')).toHaveLength(1);

    expect(harness.activePanelBindings.size).toBe(0);
    expect(harness.panelUnbindCalls).toEqual([1]);

    const unbindIdx = harness.lifecycleEvents.indexOf('unbind:1');
    const removeIdx = harness.lifecycleEvents.indexOf(`removeNode:#${surfaceNodeId}`);
    const destroyPicIdx = harness.lifecycleEvents.indexOf('destroyPicture');
    const destroySlotIdx = harness.lifecycleEvents.indexOf('destroySlot:scalar');
    expect(unbindIdx).toBeGreaterThanOrEqual(0);
    expect(removeIdx).toBeGreaterThan(unbindIdx);
    expect(destroyPicIdx).toBeGreaterThan(removeIdx);
    expect(destroySlotIdx).toBeGreaterThan(destroyPicIdx);

    // Reload panel button emits reload intent
    harness.interactions.dispatchClick(harness.findA11yNodes((s) => s.label === '重载面板')[0]!);
    expect(intents).toEqual([{ kind: 'extensionAction', op: 'reload', id: 'com.demo.panel' }]);

    // Full unmount leaves zero leaks
    activeApp.unmount();
    activeApp = null;
    flushAll();
    expect(harness.mock.liveNodeCount()).toBe(1);
    expect(harness.mock.core.engine.slotCount()).toBe(0);
    expect(harness.mock.livePictureCount()).toBe(0);
    expect(harness.activePanelBindings.size).toBe(0);
    expect(harness.activeScrolls.size).toBe(0);
    expect(harness.activeCapabilities.size).toBe(0);
  });

  test('ExtensionPanelSurface standalone updates pluginId and disposes in strict order on full Scope unmount', () => {
    const harness = setupHarness(640, 400);
    activeHarness = harness;

    const pluginId = signal('plugin.alpha');
    const mount = signal('m-alpha-1');
    const revision = signal(2);
    const hits = signal<readonly PluginPanelHitProjection[]>([
      { hitIndex: 0, rect: [0, 0, 100, 40], kind: 'click' },
    ]);
    const interactive = signal(true);
    const events: string[] = [];

    activeApp = mountLimApp(
      (scope) =>
        ExtensionPanelSurface(scope, {
          pluginId,
          mount,
          width: () => 400,
          height: () => 120,
          revision,
          hits,
          interactive,
          interactions: harness.interactions,
          onHit: (idx, m, rev) => events.push(`hit:${idx}:${m}:${rev}`),
          onSlider: (idx, val, m, pIdx) => events.push(`slider:${idx}:${val}:${m}:${pIdx ?? ''}`),
        }),
      { viewport: 1, root: harness.root },
    );
    flushAll();

    const binding = harness.activePanelBindings.get(1)!;
    const v1 = harness.mock.core.engine.getSlot(binding.versionSlot);
    expect(v1).toBeGreaterThan(0);

    // Changing pluginId/mount/revision in one batch calls hostExtensionPanel.update once and bumps versionSlot
    batch(() => {
      pluginId('plugin.beta');
      mount('m-beta-1');
      revision(5);
    });
    flushAll();
    expect(harness.panelUpdateCalls).toEqual([
      { id: 1, pluginId: 'plugin.beta', mount: 'm-beta-1', revision: 5 },
    ]);
    expect(harness.mock.core.engine.getSlot(binding.versionSlot)).toBeGreaterThan(v1);

    // Full scope unmount follows strict unbind -> removeNode -> destroyPicture -> destroySlot
    const surfaceNodeId = harness.mock.getNodeId(binding.node);
    harness.lifecycleEvents.length = 0;
    activeApp.unmount();
    activeApp = null;
    flushAll();

    const unbindIdx = harness.lifecycleEvents.indexOf('unbind:1');
    const removeIdx = harness.lifecycleEvents.indexOf(`removeNode:#${surfaceNodeId}`);
    const destroyPicIdx = harness.lifecycleEvents.indexOf('destroyPicture');
    const destroySlotIdx = harness.lifecycleEvents.indexOf('destroySlot:scalar');
    expect(unbindIdx).toBeGreaterThanOrEqual(0);
    expect(removeIdx).toBeGreaterThan(unbindIdx);
    expect(destroyPicIdx).toBeGreaterThan(removeIdx);
    expect(destroySlotIdx).toBeGreaterThan(destroyPicIdx);

    expect(harness.mock.liveNodeCount()).toBe(1);
    expect(harness.mock.core.engine.slotCount()).toBe(0);
    expect(harness.mock.livePictureCount()).toBe(0);
    expect(harness.activePanelBindings.size).toBe(0);
    expect(harness.activeCapabilities.size).toBe(0);
    expect(events).toEqual([]);
  });

  test('P1-06: bumps versionSlot across cross-plugin/remount switches at same revision=1, passes (mount, revision) on click, and keeps slider node alive across revision increments while dragging', () => {
    const harness = setupHarness(640, 400);
    activeHarness = harness;

    const pluginId = signal('plugin.one');
    const mount = signal('mount-1');
    const revision = signal(1);
    const hits = signal<readonly PluginPanelHitProjection[]>([
      { hitIndex: 0, rect: [10, 10, 100, 36], kind: 'click' },
      { hitIndex: 1, rect: [20, 60, 200, 32], kind: 'slider', paramIndex: 7 },
    ]);
    const interactive = signal(true);

    const hitCalls: Array<{
      readonly hitIndex: number;
      readonly mount: string;
      readonly revision: number;
    }> = [];
    const sliderCalls: Array<{
      readonly hitIndex: number;
      readonly value: number;
      readonly mount: string;
      readonly paramIndex?: number | undefined;
    }> = [];

    activeApp = mountLimApp(
      (scope) =>
        ExtensionPanelSurface(scope, {
          pluginId,
          mount,
          width: () => 400,
          height: () => 120,
          revision,
          hits,
          interactive,
          interactions: harness.interactions,
          onHit: (hitIndex, m, rev) => hitCalls.push({ hitIndex, mount: m, revision: rev }),
          onSlider: (hitIndex, value, m, paramIndex) =>
            sliderCalls.push({ hitIndex, value, mount: m, paramIndex }),
        }),
      { viewport: 1, root: harness.root },
    );
    flushAll();

    const binding = harness.activePanelBindings.get(1)!;
    const v1 = harness.mock.core.engine.getSlot(binding.versionSlot);
    expect(harness.panelBindCalls).toEqual([
      { id: 1, pluginId: 'plugin.one', mount: 'mount-1', revision: 1 },
    ]);

    // 1. Click passes (hitIndex, mount, revision)
    const clickNode = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === 'panel-hit-0',
    )[0]!;
    harness.interactions.dispatchClick(clickNode);
    expect(hitCalls).toEqual([{ hitIndex: 0, mount: 'mount-1', revision: 1 }]);
    hitCalls.length = 0;

    // 2. Continuous slider drag keeps the exact same NodeHandle alive across revision bumps
    const sliderNodeInitial = harness.findA11yNodes(
      (s) => s.role === A11yRole.Slider && s.label === 'panel-slider-1',
    )[0]!;
    harness.interactions.dispatchDrag(sliderNodeInitial, 50, 16, DragPhase.Down);

    // Increment revision twice while dragging (even shifting hitIndex & rect, keeping paramIndex=7 and mount='mount-1')
    revision(2);
    hits([
      { hitIndex: 0, rect: [10, 10, 100, 36], kind: 'click' },
      { hitIndex: 2, rect: [20, 62, 200, 32], kind: 'slider', paramIndex: 7 },
    ]);
    flushAll();

    const v2 = harness.mock.core.engine.getSlot(binding.versionSlot);
    expect(v2).toBeGreaterThan(v1);

    const sliderNodeAfterRev2 = harness.findA11yNodes((s) => s.role === A11yRole.Slider)[0]!;
    expect(sliderNodeAfterRev2).toBe(sliderNodeInitial);

    harness.interactions.dispatchDrag(sliderNodeInitial, 150, 16, DragPhase.Move);

    revision(3);
    flushAll();
    const v3 = harness.mock.core.engine.getSlot(binding.versionSlot);
    expect(v3).toBeGreaterThan(v2);

    const sliderNodeAfterRev3 = harness.findA11yNodes((s) => s.role === A11yRole.Slider)[0]!;
    expect(sliderNodeAfterRev3).toBe(sliderNodeInitial);

    harness.interactions.dispatchDrag(sliderNodeInitial, 200, 16, DragPhase.Up);

    expect(sliderCalls).toEqual([
      { hitIndex: 1, value: 0.25, mount: 'mount-1', paramIndex: 7 },
      { hitIndex: 2, value: 0.75, mount: 'mount-1', paramIndex: 7 },
      { hitIndex: 2, value: 1, mount: 'mount-1', paramIndex: 7 },
    ]);

    // Click at revision=3 carries updated revision
    harness.interactions.dispatchClick(clickNode);
    expect(hitCalls).toEqual([{ hitIndex: 0, mount: 'mount-1', revision: 3 }]);

    // 3. Cross-plugin switch at same revision=1 must STILL call update & bump versionSlot
    revision(1);
    flushAll();
    const vAtRev1 = harness.mock.core.engine.getSlot(binding.versionSlot);
    harness.panelUpdateCalls.length = 0;

    batch(() => {
      pluginId('plugin.two');
      mount('mount-2');
    });
    // revision remains 1!
    flushAll();

    const vCrossPlugin = harness.mock.core.engine.getSlot(binding.versionSlot);
    expect(vCrossPlugin).toBeGreaterThan(vAtRev1);
    expect(harness.panelUpdateCalls).toEqual([
      { id: 1, pluginId: 'plugin.two', mount: 'mount-2', revision: 1 },
    ]);

    // 4. Same-plugin remount at same revision=1 must STILL call update & bump versionSlot
    harness.panelUpdateCalls.length = 0;
    mount('mount-3');
    flushAll();

    const vRemount = harness.mock.core.engine.getSlot(binding.versionSlot);
    expect(vRemount).toBeGreaterThan(vCrossPlugin);
    expect(harness.panelUpdateCalls).toEqual([
      { id: 1, pluginId: 'plugin.two', mount: 'mount-3', revision: 1 },
    ]);

    // 5. C1-06: empty mount or negative/non-integer revision strictly blocks onHit emission
    hitCalls.length = 0;
    mount('');
    flushAll();
    harness.interactions.dispatchClick(clickNode);
    expect(hitCalls).toEqual([]);

    mount('mount-3');
    revision(-1);
    flushAll();
    harness.interactions.dispatchClick(clickNode);
    expect(hitCalls).toEqual([]);

    revision(1.5);
    flushAll();
    harness.interactions.dispatchClick(clickNode);
    expect(hitCalls).toEqual([]);

    activeApp.unmount();
    activeApp = null;
    flushAll();
    expect(harness.mock.liveNodeCount()).toBe(1);
    expect(harness.mock.core.engine.slotCount()).toBe(0);
    expect(harness.mock.livePictureCount()).toBe(0);
    expect(harness.activePanelBindings.size).toBe(0);
  });

  test('P1-06: PluginDetailView wires panel().mount and forwards (mount, revision, paramIndex) to store', () => {
    const harness = setupHarness(1138, 711);
    activeHarness = harness;

    const width = signal(1138);
    const height = signal(711);
    const viewportHeight = signal(711);
    const frame = signal<PageFrame>(makeFrame(1138, 711));
    const dark = signal(false);
    const reduced = signal(false);

    const forwardedHits: unknown[][] = [];
    const forwardedSliders: unknown[][] = [];
    const baseStore = createPluginDetailStore(() => {}, {
      pluginId: 'com.demo.panel',
      present: true,
      loading: false,
      mbx: true,
      item: sampleDetailItem({
        id: 'com.demo.panel',
        hasPanel: true,
        connected: true,
        ready: true,
        panel: {
          state: 'ready',
          error: '',
          height: 120,
          mount: 'mount-42',
          revision: 7,
          hits: [
            { hitIndex: 0, rect: [12, 12, 100, 36], kind: 'click' },
            { hitIndex: 1, rect: [12, 64, 200, 32], kind: 'slider', paramIndex: 3 },
          ],
        },
      }),
    });

    const spyStore = {
      ...baseStore,
      panelHit: (...args: unknown[]) => {
        forwardedHits.push(args);
      },
      panelSlider: (...args: unknown[]) => {
        forwardedSliders.push(args);
      },
    } as typeof baseStore;

    activeApp = mountLimApp(
      (scope) =>
        PluginDetailView(scope, {
          width,
          height,
          viewportHeight,
          frame,
          dark,
          reduced,
          store: spyStore,
          interactions: harness.interactions,
        }),
      { viewport: 1, root: harness.root },
    );
    flushAll();

    expect(harness.panelBindCalls).toEqual([
      { id: 1, pluginId: 'com.demo.panel', mount: 'mount-42', revision: 7 },
    ]);

    const clickNode = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === 'panel-hit-0',
    )[0]!;
    const sliderNode = harness.findA11yNodes(
      (s) => s.role === A11yRole.Slider && s.label === 'panel-slider-1',
    )[0]!;

    harness.interactions.dispatchClick(clickNode);
    harness.interactions.dispatchDrag(sliderNode, 100, 16, DragPhase.Move);

    expect(forwardedHits).toEqual([[0, 'mount-42', 7]]);
    expect(forwardedSliders).toEqual([[1, 0.5, 'mount-42', 3, 7, false]]);

    activeApp.unmount();
    activeApp = null;
    flushAll();
    expect(harness.activePanelBindings.size).toBe(0);
    expect(harness.mock.livePictureCount()).toBe(0);
    expect(harness.mock.core.engine.slotCount()).toBe(0);
  });

  test('P1-07: preserves bindingId on unbind failure, independently disposes picture/slot, and succeeds cleanly on retry', () => {
    const harness = setupHarness(640, 400);
    activeHarness = harness;

    const origPanel = g.__lim_extension_panel!;
    let failUnbind = true;
    let unbindAttempts = 0;
    g.__lim_extension_panel = {
      bind: origPanel.bind,
      update: origPanel.update,
      unbind(id) {
        unbindAttempts += 1;
        if (failUnbind) {
          throw new Error('transient unbind failure');
        }
        return origPanel.unbind(id);
      },
    };

    const hits = signal<readonly PluginPanelHitProjection[]>([]);
    const interactive = signal(true);

    activeApp = mountLimApp(
      (scope) =>
        ExtensionPanelSurface(scope, {
          pluginId: () => 'plugin.retry',
          mount: () => 'm-retry',
          width: () => 400,
          height: () => 120,
          revision: () => 1,
          hits,
          interactive,
          interactions: harness.interactions,
          onHit: () => {},
          onSlider: () => {},
        }),
      { viewport: 1, root: harness.root },
    );
    flushAll();

    expect(harness.activePanelBindings.size).toBe(1);
    expect(harness.mock.livePictureCount()).toBe(1);

    // First unmount fails during unbind: bindingId is retained while picture & slot are disposed independently
    expect(() => activeApp!.unmount()).toThrow('transient unbind failure');
    expect(unbindAttempts).toBeGreaterThanOrEqual(1);
    expect(harness.activePanelBindings.size).toBe(1);
    expect(harness.mock.livePictureCount()).toBe(0);
    expect(harness.mock.core.engine.slotCount()).toBe(0);

    // Retry succeeds and clears bindingId with zero leaks
    failUnbind = false;
    activeApp.unmount();
    activeApp = null;
    flushAll();

    expect(harness.activePanelBindings.size).toBe(0);
    expect(harness.mock.liveNodeCount()).toBe(1);
    expect(harness.mock.livePictureCount()).toBe(0);
    expect(harness.mock.core.engine.slotCount()).toBe(0);
  });

  test('P1-07: Show branch unbind failure recovers on flushDeferredDisposals retry', () => {
    const harness = setupHarness(1138, 711);
    activeHarness = harness;

    const origPanel = g.__lim_extension_panel!;
    let failUnbindOnce = true;
    g.__lim_extension_panel = {
      bind: origPanel.bind,
      update: origPanel.update,
      unbind(id) {
        if (failUnbindOnce) {
          failUnbindOnce = false;
          throw new Error('transient branch unbind failure');
        }
        return origPanel.unbind(id);
      },
    };

    const width = signal(1138);
    const height = signal(711);
    const viewportHeight = signal(711);
    const frame = signal<PageFrame>(makeFrame(1138, 711));
    const dark = signal(false);
    const reduced = signal(false);

    const store = createPluginDetailStore(() => {}, {
      pluginId: 'com.demo.retry',
      present: true,
      loading: false,
      mbx: true,
      item: sampleDetailItem({
        id: 'com.demo.retry',
        hasPanel: true,
        connected: true,
        ready: true,
        panel: {
          state: 'ready',
          error: '',
          height: 112,
          mount: 'm-1',
          revision: 1,
          hits: [],
        },
      }),
    });

    activeApp = mountLimApp(
      (scope) =>
        PluginDetailView(scope, {
          width,
          height,
          viewportHeight,
          frame,
          dark,
          reduced,
          store,
          interactions: harness.interactions,
        }),
      { viewport: 1, root: harness.root },
    );
    flushAll();
    expect(harness.activePanelBindings.size).toBe(1);
    const panelPicture = harness.activePanelBindings.get(1)!.picture;
    const origDestroyPic = harness.mock.core.skia.destroyPicture.bind(harness.mock.core.skia);
    let destroyedPanelPicture = false;
    harness.mock.core.skia.destroyPicture = (pic) => {
      if (pic === panelPicture) {
        destroyedPanelPicture = true;
      }
      origDestroyPic(pic);
    };

    // Transition ready -> error throws on Phase 1a unbind, retaining bindingId for deferred retry
    expect(() =>
      store.sync({
        pluginId: 'com.demo.retry',
        present: true,
        loading: false,
        mbx: true,
        item: sampleDetailItem({
          id: 'com.demo.retry',
          hasPanel: true,
          connected: true,
          ready: true,
          panel: {
            state: 'error',
            error: '面板重载',
            height: 0,
            mount: '',
            revision: 1,
            hits: [],
          },
        }),
      }),
    ).toThrow('transient branch unbind failure');
    expect(harness.activePanelBindings.size).toBe(1);
    expect(destroyedPanelPicture).toBeFalse();

    // Deferred retry cleans up bindingId, panel picture, and panel versionSlot
    flushDeferredDisposals();
    expect(harness.activePanelBindings.size).toBe(0);
    expect(destroyedPanelPicture).toBeTrue();

    activeApp.unmount();
    activeApp = null;
    flushAll();
    expect(harness.mock.liveNodeCount()).toBe(1);
    expect(harness.mock.livePictureCount()).toBe(0);
    expect(harness.mock.core.engine.slotCount()).toBe(0);
  });

  test('P1-07: preserves boundPicture on destroyPicture failure, independently unbinds bindingId, and clears picture on retry', () => {
    const harness = setupHarness(640, 400);
    activeHarness = harness;

    const hits = signal<readonly PluginPanelHitProjection[]>([]);
    const interactive = signal(true);

    activeApp = mountLimApp(
      (scope) =>
        ExtensionPanelSurface(scope, {
          pluginId: () => 'plugin.picretry',
          mount: () => 'm-pic',
          width: () => 400,
          height: () => 120,
          revision: () => 1,
          hits,
          interactive,
          interactions: harness.interactions,
          onHit: () => {},
          onSlider: () => {},
        }),
      { viewport: 1, root: harness.root },
    );
    flushAll();

    const binding = harness.activePanelBindings.get(1)!;
    const targetPicture = binding.picture;
    const origDestroyPicture = harness.mock.core.skia.destroyPicture.bind(harness.mock.core.skia);
    let failPictureOnce = true;
    let destroyAttempts = 0;
    harness.mock.core.skia.destroyPicture = (pic) => {
      if (pic === targetPicture) {
        destroyAttempts += 1;
        if (failPictureOnce) {
          failPictureOnce = false;
          throw new Error('transient destroyPicture failure');
        }
      }
      origDestroyPicture(pic);
    };

    // First unmount: unbind succeeds independently while destroyPicture throws and preserves boundPicture
    expect(() => activeApp!.unmount()).toThrow('transient destroyPicture failure');
    expect(destroyAttempts).toBe(1);
    expect(harness.activePanelBindings.size).toBe(0);
    expect(harness.mock.livePictureCount()).toBe(1);

    // Retry unmount destroys boundPicture cleanly with zero leaks
    activeApp.unmount();
    activeApp = null;
    flushAll();

    expect(destroyAttempts).toBe(2);
    expect(harness.activePanelBindings.size).toBe(0);
    expect(harness.mock.livePictureCount()).toBe(0);
    expect(harness.mock.core.engine.slotCount()).toBe(0);
    expect(harness.mock.liveNodeCount()).toBe(1);
  });
});
