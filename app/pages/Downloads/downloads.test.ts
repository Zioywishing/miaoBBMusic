import { afterEach, describe, expect, test } from 'bun:test';
import { flushAll, mountLimApp, signal, type MountedLimApp } from '@lim/signals-runtime';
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
  InteractionRegistry,
  resetA11yRegistry,
  type LimA11yGlobal,
  type LimA11yNodeSpec,
  type LimHostIoGlobal,
} from '@lim/signals-widgets';
import { createStrictMockLimCore } from '../../../lim/bindings/js/signals-runtime/tests/mockLimCore';
import type { VirtualListController } from '../../components';
import type { DownloadItemProjection, DownloadsProjection } from '../../contracts/downloads';
import type { PageFrame } from '../../contracts/page';
import type { LimMediaImageGlobal, MediaImageRole } from '../../native/mediaImage';
import { stepMockTweens, type LimMotionGlobal } from '../../native/motion';
import { clearPrimaryScrolls, getPrimaryScrollId, type LimScrollGlobal } from '../../native/scroll';
import { emitUiIntent, setTestUiIntentSink, type UiIntent } from '../../native/uiIntents';
import {
  DOWNLOADS_EMPTY_HINT,
  DOWNLOADS_WARNING_TEXT,
  createDownloadsDomain,
  createDownloadsPageStore,
  normalizeDownloadTab,
  resolveActiveQuotaGb,
} from '../../stores/downloads';
import { createTsOverlayStore } from '../../stores/overlay';
import { DARK_PALETTE, LIGHT_PALETTE, color4f, edgeMargin } from '../../theme/tokens';
import {
  DOWNLOADS_CARD_RADIUS,
  DOWNLOADS_MAX_WIDTH,
  DownloadsView,
  computeDownloadItemHeight,
  computeDownloadsContentGeometry,
  mountDownloadsPage,
  type DownloadsPageAddress,
} from './view';

interface TestGlobals {
  __lim_core?: LimCoreGlobal | undefined;
  __lim_host_io?: LimHostIoGlobal | undefined;
  __lim_a11y?: LimA11yGlobal | undefined;
  __lim_scroll?: LimScrollGlobal | undefined;
  __lim_motion?: LimMotionGlobal | undefined;
  __lim_media_image?: LimMediaImageGlobal | undefined;
}

const g = globalThis as unknown as TestGlobals;
const GB = 1024 * 1024 * 1024;

interface DimLike {
  readonly tag?: string;
  readonly value?: number;
}

function dimLength(dim: Dim | undefined): number | undefined {
  if (dim === undefined) return undefined;
  const raw = dim as unknown as DimLike;
  return raw.tag === 'length' ? raw.value : undefined;
}

function makeFrame(width: number, height: number): PageFrame {
  const edge = edgeMargin(width);
  const left = edge;
  const maxContent = width < 1280 ? 768 : 832;
  const available = Math.max(1, width - left - edge);
  const contentWidth = Math.min(available, maxContent);
  const x = left + (available - contentWidth) / 2;
  const top = 52 + edge;
  const bottom = width <= 750 ? 24 : 0;
  return {
    x,
    y: top,
    width: contentWidth,
    height: Math.max(1, height - top - bottom),
    top: 24,
    bottom,
  };
}

function sampleItems(): readonly DownloadItemProjection[] {
  return [
    {
      id: 'dl-done-1',
      videoId: 'BV1TEST0001',
      partId: '1',
      title: '已完成视频一 · 高清缓存',
      partTitle: '',
      coverAsset: 'm:101',
      status: 'completed',
      mode: 'video',
      quality: 80,
      qualityLabel: '1080P',
      totalBytes: 128 * 1024 * 1024,
      downloadedBytes: 128 * 1024 * 1024,
      speedBytesPerSec: 0,
      errorCode: null,
      httpStatus: null,
      errorMessage: null,
    },
    {
      id: 'dl-done-2',
      videoId: 'BV1TEST0002',
      partId: '2',
      title: '已完成音频二 · 仅音频',
      partTitle: '',
      coverAsset: 'm:102',
      status: 'completed',
      mode: 'audio',
      quality: 0,
      qualityLabel: '',
      totalBytes: 18 * 1024 * 1024,
      downloadedBytes: 18 * 1024 * 1024,
      speedBytesPerSec: 0,
      errorCode: null,
      httpStatus: null,
      errorMessage: null,
    },
    {
      id: 'dl-active-3',
      videoId: 'BV1TEST0003',
      partId: '3',
      title: '下载中视频三 · 实时进度',
      partTitle: '',
      coverAsset: 'm:103',
      status: 'downloading',
      mode: 'video',
      quality: 80,
      qualityLabel: '1080P',
      totalBytes: 100 * 1024 * 1024,
      downloadedBytes: 42 * 1024 * 1024,
      speedBytesPerSec: Math.round(4.2 * 1024 * 1024),
      errorCode: null,
      httpStatus: null,
      errorMessage: null,
    },
    {
      id: 'dl-paused-4',
      videoId: 'BV1TEST0004',
      partId: '4',
      title: '已暂停视频四 · 断点续传',
      partTitle: '',
      coverAsset: 'm:104',
      status: 'paused',
      mode: 'video',
      quality: 64,
      qualityLabel: '720P',
      totalBytes: 100 * 1024 * 1024,
      downloadedBytes: 65 * 1024 * 1024,
      speedBytesPerSec: 0,
      errorCode: null,
      httpStatus: null,
      errorMessage: null,
    },
    {
      id: 'dl-queued-5',
      videoId: 'BV1TEST0005',
      partId: '5',
      title: '排队中视频五 · 等待队列',
      partTitle: '',
      coverAsset: 'm:105',
      status: 'queued',
      mode: 'video',
      quality: 80,
      qualityLabel: '1080P',
      totalBytes: 100 * 1024 * 1024,
      downloadedBytes: 0,
      speedBytesPerSec: 0,
      errorCode: null,
      httpStatus: null,
      errorMessage: null,
    },
    {
      id: 'dl-failed-6',
      videoId: 'BV1TEST0006',
      partId: '6',
      title: '失败任务六 · 网络中断',
      partTitle: '',
      coverAsset: 'm:106',
      status: 'failed',
      mode: 'video',
      quality: 80,
      qualityLabel: '1080P',
      totalBytes: 100 * 1024 * 1024,
      downloadedBytes: 12 * 1024 * 1024,
      speedBytesPerSec: 0,
      errorCode: null,
      httpStatus: null,
      errorMessage: 'connection reset',
    },
  ];
}

function makeProjection(overrides: Partial<DownloadsProjection> = {}): DownloadsProjection {
  const items = overrides.items ?? sampleItems();
  return {
    known: true,
    loading: false,
    tab: 'all',
    totalBytes: 512 * 1024 * 1024,
    quotaBytes: 2 * GB,
    coarse: false,
    items,
    ...overrides,
  };
}

function makeLargeItems(count: number): readonly DownloadItemProjection[] {
  return Array.from({ length: count }, (_, idx) => ({
    id: `dl-bulk-${idx}`,
    videoId: `BV1BULK${String(idx).padStart(4, '0')}`,
    partId: String(idx + 1),
    title: `批量缓存条目 #${idx + 1}`,
    partTitle: '',
    coverAsset: `m:${1000 + idx}`,
    status: idx % 3 === 0 ? 'completed' : idx % 3 === 1 ? 'downloading' : 'paused',
    mode: 'video',
    quality: 80,
    qualityLabel: '1080P',
    totalBytes: 80 * 1024 * 1024,
    downloadedBytes: idx % 3 === 0 ? 80 * 1024 * 1024 : 40 * 1024 * 1024,
    speedBytesPerSec: 0,
    errorCode: null,
    httpStatus: null,
    errorMessage: null,
  }));
}

interface SpringEvent {
  readonly id: number;
  readonly value: number;
  readonly snapped: boolean;
}

interface ElasticEvent {
  readonly id: number;
  readonly sx: number;
  readonly sy: number;
  readonly tx: number;
  readonly ty: number;
  readonly snapped: boolean;
}

interface MediaBindRecord {
  readonly id: number;
  readonly assetKey: string;
  readonly role: MediaImageRole;
  readonly width?: number | undefined;
  readonly height?: number | undefined;
}

interface TestHarness {
  readonly mock: ReturnType<typeof createStrictMockLimCore>;
  readonly root: NodeHandle;
  readonly interactions: InteractionRegistry;
  readonly a11yNodes: Map<NodeHandle, LimA11yNodeSpec>;
  readonly activeScrolls: Set<number>;
  readonly activeSprings: Set<number>;
  readonly rectTweens: Map<number, SlotHandle<'vec4'>>;
  readonly scalarTweens: Map<number, SlotHandle<'scalar'>>;
  readonly fadeEvents: SpringEvent[];
  readonly activeElastics: Set<number>;
  readonly activeMediaBindings: Map<number, MediaBindRecord>;
  readonly activeCapabilities: Map<NodeHandle, number>;
  readonly springEvents: SpringEvent[];
  readonly elasticEvents: ElasticEvent[];
  findA11yNodes(predicate: (spec: LimA11yNodeSpec) => boolean): NodeHandle[];
  findButton(label: string): NodeHandle;
  clickButton(label: string): NodeHandle;
  hasText(text: string): boolean;
  walkSubtree(node: NodeHandle): NodeHandle[];
  cleanup(): void;
}

function setupHarness(width = 1280, height = 800): TestHarness {
  const mock = createStrictMockLimCore();
  g.__lim_core = mock.core;
  const root = mock.core.engine.createViewport(1, { width, height }, 2);

  const a11yNodes = new Map<NodeHandle, LimA11yNodeSpec>();
  const activeCapabilities = new Map<NodeHandle, number>();
  const activeScrolls = new Set<number>();
  const activeSprings = new Set<number>();
  const activeElastics = new Set<number>();
  const activeMediaBindings = new Map<number, MediaBindRecord>();
  const springEvents: SpringEvent[] = [];
  const elasticEvents: ElasticEvent[] = [];

  let nextScrollId = 1;
  let nextSpringId = 1;
  let nextElasticId = 1;
  let nextMediaId = 1;

  g.__lim_host_io = {
    setNodeCapabilities(node, bits) {
      if (bits > 0) activeCapabilities.set(node, bits);
      else activeCapabilities.delete(node);
    },
    clearNodeCapabilities(node) {
      activeCapabilities.delete(node);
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

  const scrollOffsets = new Map<number, readonly [number, number]>();

  g.__lim_scroll = {
    create(_slot, config) {
      const id = nextScrollId++;
      activeScrolls.add(id);
      scrollOffsets.set(id, config?.initialOffset ?? [0, 0]);
      return id;
    },
    setBounds() {},
    scrollTo(id, offset) {
      scrollOffsets.set(id, offset);
    },
    animateTo(id, target) {
      scrollOffsets.set(id, target);
    },
    cancel() {},
    offset: (id) => scrollOffsets.get(id) ?? [0, 0],
    destroy(id) {
      activeScrolls.delete(id);
      scrollOffsets.delete(id);
    },
  };

  const springSlots = new Map<number, SlotHandle<'scalar'>>();
  const elasticSlots = new Map<
    number,
    {
      readonly slot: SlotHandle<'matrix'>;
      readonly px: number;
      readonly py: number;
    }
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

  const rectTweens = new Map<number, SlotHandle<'vec4'>>();
  let nextTweenId = 1;
  const scalarTweens = new Map<number, SlotHandle<'scalar'>>();
  const fadeEvents: SpringEvent[] = [];
  g.__lim_motion = {
    createVec4Tween(slot) {
      const id = nextTweenId++;
      rectTweens.set(id, slot);
      return id;
    },
    startVec4Tween(id, value) {
      mock.core.engine.setSlot(rectTweens.get(id)!, value);
      return 1;
    },
    snapVec4Tween(id, value) {
      mock.core.engine.setSlot(rectTweens.get(id)!, value);
    },
    cancelTween() {},
    destroyTween(id) {
      rectTweens.delete(id);
      scalarTweens.delete(id);
    },
    createScalarTween(slot) {
      const id = nextTweenId++;
      scalarTweens.set(id, slot);
      return id;
    },
    startScalarTween(id, value, options) {
      if (options?.from !== undefined) fadeEvents.push({ id, value: options.from, snapped: true });
      fadeEvents.push({ id, value, snapped: false });
      mock.core.engine.setSlot(scalarTweens.get(id)!, value);
      return 1;
    },
    snapScalarTween(id, value) {
      fadeEvents.push({ id, value, snapped: true });
      mock.core.engine.setSlot(scalarTweens.get(id)!, value);
    },
    createSpring(slot, params) {
      const id = nextSpringId++;
      activeSprings.add(id);
      springSlots.set(id, slot);
      mock.core.engine.setSlot(slot, params.initial ?? 0);
      return id;
    },
    setSpringTarget(id, target) {
      springEvents.push({ id, value: target, snapped: false });
      const slot = springSlots.get(id);
      if (slot) mock.core.engine.setSlot(slot, target);
    },
    snapSpring(id, value) {
      springEvents.push({ id, value, snapped: true });
      const slot = springSlots.get(id);
      if (slot) mock.core.engine.setSlot(slot, value);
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
      elasticEvents.push({ id, sx, sy, tx, ty, snapped: false });
      writeElasticMatrix(id, sx, sy, tx, ty);
    },
    impulseElastic() {},
    snapElastic(id, sx, sy, tx, ty) {
      elasticEvents.push({ id, sx, sy, tx, ty, snapped: true });
      writeElasticMatrix(id, sx, sy, tx, ty);
    },
    destroyElastic(id) {
      activeElastics.delete(id);
      elasticSlots.delete(id);
    },
    createClock: () => 0,
    setClockRunning() {},
    destroyClock() {},
    isActive: () => false,
    hasActiveAnimations: () => false,
  };

  g.__lim_media_image = {
    bind(_node, assetKey, role, _imageSlot, _alphaSlot, opts) {
      const id = nextMediaId++;
      activeMediaBindings.set(id, {
        id,
        assetKey,
        role,
        width: opts?.width,
        height: opts?.height,
      });
      const picture = mock.core.skia.recordPicture([]) as unknown as ReactivePictureHandle;
      return { id, picture };
    },
    update(id, assetKey, role, opts) {
      if (!activeMediaBindings.has(id)) return false;
      activeMediaBindings.set(id, {
        id,
        assetKey,
        role,
        width: opts?.width,
        height: opts?.height,
      });
      return true;
    },
    unbind(id) {
      return activeMediaBindings.delete(id);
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

  function findButton(label: string): NodeHandle {
    const matches = findA11yNodes((spec) => spec.role === A11yRole.Button && spec.label === label);
    expect(matches).toHaveLength(1);
    return matches[0]!;
  }

  function clickButton(label: string): NodeHandle {
    const target = findButton(label);
    expect(interactions.dispatchClick(target)).toBeTrue();
    flushAll();
    return target;
  }

  function hasText(text: string): boolean {
    return (
      findA11yNodes(
        (spec) =>
          (spec.role === A11yRole.Label || spec.role === A11yRole.Heading) && spec.label === text,
      ).length > 0
    );
  }

  function cleanup(): void {
    setTestUiIntentSink(null);
    clearPrimaryScrolls();
    interactions.clearAll();
    resetA11yRegistry();
    g.__lim_media_image = undefined;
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
    activeSprings,
    rectTweens,
    scalarTweens,
    fadeEvents,
    activeElastics,
    activeMediaBindings,
    activeCapabilities,
    springEvents,
    elasticEvents,
    findA11yNodes,
    findButton,
    clickButton,
    hasText,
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

describe('DownloadsPageStore domain logic, batch state, quota presets & intents', () => {
  test('single and queue actions use the same composed label, bounded by Unicode code points', () => {
    const intents: UiIntent[] = [];
    const items = [
      { ...sampleItems()[0]!, title: '演唱会', partTitle: '返场' },
      { ...sampleItems()[1]!, title: '专辑 · 序曲', partTitle: '序曲' },
      { ...sampleItems()[1]!, id: 'empty-title', title: '', partTitle: '尾声' },
      { ...sampleItems()[1]!, id: 'long-title', title: '\0' + '🐱'.repeat(513), partTitle: '' },
    ];
    const store = createDownloadsPageStore(
      { emitIntent: (i) => intents.push(i), queueVisible: () => true },
      makeProjection({ items }),
    );
    store.openItem(items[0]!);
    store.playAll();
    expect(intents).toEqual([
      { kind: 'downloadAction', op: 'play', id: 'dl-done-1', title: '演唱会 · 返场' },
      {
        kind: 'downloadAction',
        op: 'playAll',
        titles: [
          ['dl-done-1', '演唱会 · 返场'],
          ['dl-done-2', '专辑 · 序曲'],
          ['empty-title', '尾声'],
          ['long-title', '🐱'.repeat(512)],
        ],
      },
    ]);
    store.sync(makeProjection({ items: [] }));
    store.openItem(items[0]!);
    expect(intents).toHaveLength(2);
  });

  test('normalizes tabs, resolves quota presets, derives warning/playAll/empty copy', () => {
    expect(normalizeDownloadTab('completed')).toBe('completed');
    expect(normalizeDownloadTab('active')).toBe('active');
    expect(normalizeDownloadTab('all')).toBe('all');
    expect(normalizeDownloadTab('unexpected')).toBe('all');

    expect(resolveActiveQuotaGb(5 * GB, '5 GB')).toBe(5);
    expect(resolveActiveQuotaGb(0, '10 GB')).toBe(10);
    expect(resolveActiveQuotaGb(3 * GB, '3 GB')).toBeNull();

    const intents: UiIntent[] = [];
    const queueVisibleSig = signal(true);
    const store = createDownloadsPageStore({
      emitIntent: (intent) => intents.push(intent),
      queueVisible: queueVisibleSig,
    });

    expect(store.showSkeleton()).toBeFalse();
    expect(store.usageSummary()).toBe('已用 0 B / 2 GB');
    expect(store.activeQuotaGb()).toBe(2);
    expect(store.canClearAll()).toBeFalse();
    expect(store.canPlayAll()).toBeFalse();
    expect(store.canBatchManage()).toBeFalse();
    expect(store.emptyTitle()).toBe('暂无离线缓存');
    expect(store.emptyHint()).toBe(DOWNLOADS_EMPTY_HINT);

    // Loading skeleton state
    store.sync(makeProjection({ known: false, loading: true, items: [] }));
    expect(store.showSkeleton()).toBeTrue();
    store.toggleQuotaExpanded();
    expect(store.quotaExpanded()).toBeFalse();
    store.enterBatchMode();
    expect(store.batchMode()).toBeFalse();

    // Loaded with warning (>= 90%) and playAll available
    store.sync(
      makeProjection({
        known: true,
        loading: false,
        totalBytes: Math.round(1.88 * GB),
        quotaBytes: 2 * GB,
      }),
    );
    expect(store.showSkeleton()).toBeFalse();
    expect(store.warning()).toBeTrue();
    expect(store.usageSummary()).toBe('已用 1.88 GB / 2 GB');
    expect(store.canClearAll()).toBeTrue();
    expect(store.canPlayAll()).toBeTrue();
    expect(store.canBatchManage()).toBeTrue();
    expect(store.tabs().map((t) => t.label)).toEqual(['全部 6', '已完成 2', '下载中 4']);
    expect(store.items()[0]).toMatchObject({
      metaText: '离线可用 · 1080P · 128.0 MB',
      operation: 'play',
      removeKind: 'remove',
      progress: 1,
    });
    expect(store.items()[5]).toMatchObject({
      metaText: '下载中断',
      operation: 'retry',
      removeKind: 'remove',
    });

    // Tab empty titles and playAll gating
    store.sync(makeProjection({ tab: 'completed', items: [] }));
    expect(store.emptyTitle()).toBe('暂无已完成的离线缓存');
    expect(store.canPlayAll()).toBeFalse();

    store.sync(makeProjection({ tab: 'completed', items: sampleItems().slice(0, 2) }));
    expect(store.canPlayAll()).toBeTrue();

    store.sync(makeProjection({ tab: 'active', items: sampleItems().slice(0, 2) }));
    expect(store.emptyTitle()).toBe('当前没有进行中的下载任务');
    expect(store.visibleItems()).toHaveLength(0);
    expect(store.canPlayAll()).toBeFalse();

    store.sync(makeProjection({ tab: 'all', items: sampleItems().slice(0, 1) }));
    expect(store.canPlayAll()).toBeFalse();

    queueVisibleSig(false);
    store.sync(makeProjection({ tab: 'all', items: sampleItems() }));
    expect(store.canPlayAll()).toBeFalse();

    expect(intents).toEqual([]);
  });

  test('manages quota expansion, tab switches, overlay confirmations, single actions, and batch selection lifecycle', () => {
    const intents: UiIntent[] = [];
    const store = createDownloadsPageStore(
      { emitIntent: (intent) => intents.push(intent), queueVisible: () => true },
      makeProjection(),
    );

    // Quota toggle + preset selection collapses panel and emits setQuota
    store.toggleQuotaExpanded();
    expect(store.quotaExpanded()).toBeTrue();
    store.selectQuota(10);
    expect(store.quotaExpanded()).toBeFalse();

    // Clear all & play all
    store.clearAll();
    store.playAll();

    // Single item actions
    const [done1, , active3, paused4, queued5, failed6] = store.items();
    store.openItem(done1!);
    store.openItem(active3!);
    store.pauseItem(active3!.id);
    store.resumeItem(paused4!.id);
    store.resumeItem(failed6!.id);
    store.cancelItem(queued5!.id);
    store.removeItem(done1!.id);
    store.removeOrCancelItem(done1!);
    store.removeOrCancelItem(failed6!);
    store.removeOrCancelItem(active3!);

    // Batch selection workflow
    store.toggleBatchMode();
    expect(store.batchMode()).toBeTrue();
    // Clicking item body in batch mode selects instead of opening
    store.openItem(paused4!);
    store.toggleSelect(done1!.id);
    // Selection order follows visible item order, not click order
    expect(store.selectedIds()).toEqual(['dl-done-1', 'dl-paused-4']);
    expect(store.selectedCount()).toBe(2);
    expect(store.allSelected()).toBeFalse();

    // Select all & deselect all
    store.toggleSelectAll();
    expect(store.allSelected()).toBeTrue();
    expect(store.selectedCount()).toBe(6);
    store.toggleSelectAll();
    expect(store.allSelected()).toBeFalse();
    expect(store.selectedCount()).toBe(0);

    // removeSelected with empty selection is a no-op
    store.removeSelected();

    // Select two items and batch delete
    store.toggleSelect(failed6!.id);
    store.toggleSelect(active3!.id);
    store.removeSelected();
    expect(store.batchMode()).toBeFalse();
    expect(store.selectedIds()).toEqual([]);

    // Pruning stale selection when items shrink on sync
    store.enterBatchMode();
    store.toggleSelect(done1!.id);
    store.toggleSelect(active3!.id);
    store.sync(
      makeProjection({
        items: sampleItems().filter((item) => item.id !== active3!.id),
      }),
    );
    expect(store.selectedIds()).toEqual(['dl-done-1']);
    expect(store.batchMode()).toBeTrue();

    // Switching tabs emits replace and exits batch mode
    store.selectTab('completed');
    expect(store.batchMode()).toBeFalse();
    store.selectTab('active');
    store.selectTab('all');

    expect(intents).toEqual([
      { kind: 'downloadAction', op: 'setQuota', quotaGb: 10 },
      { kind: 'downloadAction', op: 'clearAll' },
      {
        kind: 'downloadAction',
        op: 'playAll',
        titles: [
          ['dl-done-1', '已完成视频一 · 高清缓存'],
          ['dl-done-2', '已完成音频二 · 仅音频'],
        ],
      },
      { kind: 'downloadAction', op: 'play', id: 'dl-done-1', title: '已完成视频一 · 高清缓存' },
      { kind: 'downloadAction', op: 'detail', id: 'dl-active-3' },
      { kind: 'downloadAction', op: 'pause', id: 'dl-active-3' },
      { kind: 'downloadAction', op: 'resume', id: 'dl-paused-4' },
      { kind: 'downloadAction', op: 'resume', id: 'dl-failed-6' },
      { kind: 'downloadAction', op: 'cancel', id: 'dl-queued-5' },
      { kind: 'downloadAction', op: 'remove', id: 'dl-done-1' },
      { kind: 'downloadAction', op: 'remove', id: 'dl-done-1' },
      { kind: 'downloadAction', op: 'remove', id: 'dl-failed-6' },
      { kind: 'downloadAction', op: 'cancel', id: 'dl-active-3' },
      { kind: 'downloadAction', op: 'removeBatch', ids: ['dl-active-3', 'dl-failed-6'] },
      { kind: 'replace', route: 'downloads', params: { tab: 'completed' } },
      { kind: 'replace', route: 'downloads', params: { tab: 'active' } },
      { kind: 'replace', route: 'downloads' },
    ]);

    // Destructive actions gate through TsOverlayStore confirm dialog when injected
    const overlayIntents: UiIntent[] = [];
    const overlay = createTsOverlayStore((i) => overlayIntents.push(i));
    const guarded = createDownloadsPageStore(
      { emitIntent: (i) => overlayIntents.push(i), queueVisible: () => true, overlay },
      makeProjection(),
    );
    guarded.clearAll();
    expect(overlay.activeKind()).toBe('confirm');
    overlay.confirmActive();
    guarded.cancelItem('dl-active-3');
    expect(overlay.activeKind()).toBe('confirm');
    overlay.confirmActive();
    guarded.enterBatchMode();
    guarded.toggleSelect('dl-done-1');
    guarded.removeSelected();
    expect(overlay.activeKind()).toBe('confirm');
    overlay.confirmActive();
    expect(overlayIntents.filter((i) => i.kind === 'downloadAction')).toEqual([
      { kind: 'downloadAction', op: 'clearAll' },
      { kind: 'downloadAction', op: 'cancel', id: 'dl-active-3' },
      { kind: 'downloadAction', op: 'removeBatch', ids: ['dl-done-1'] },
    ]);
  });
});

describe('DownloadsView pure TS rendering, VirtualList, interactions, themes & lifecycle', () => {
  test('renders storage summary card, quota preset Chips, 90% warning, clearAll, and 768dp centering', () => {
    const harness = setupHarness(1360, 800);
    activeHarness = harness;

    const width = signal(1360);
    const height = signal(800);
    const viewportHeight = signal(800);
    const frame = signal<PageFrame>(makeFrame(1360, 800));
    const dark = signal(false);
    const reduced = signal(false);

    const intents: UiIntent[] = [];
    const store = createDownloadsPageStore(
      { emitIntent: (intent) => intents.push(intent), queueVisible: () => true },
      makeProjection({
        totalBytes: Math.round(1.85 * GB),
        quotaBytes: 2 * GB,
      }),
    );

    activeApp = mountLimApp(
      (scope) =>
        DownloadsView(scope, {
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

    // Content max width 768dp centered inside 832dp desktop frame
    const geom = computeDownloadsContentGeometry(1360, frame());
    expect(geom.contentWidth).toBe(DOWNLOADS_MAX_WIDTH);
    expect(geom.paddingLeft).toBe(frame().x);
    expect(geom.paddingRight).toBe(1360 - frame().x - frame().width);
    expect(
      harness.walkSubtree(harness.root).some((node) => {
        const style = harness.mock.getNodeStyle(node);
        return (
          style?.alignSelf === harness.mock.core.taffy.AlignItems.Center &&
          dimLength(style?.size?.width) === DOWNLOADS_MAX_WIDTH
        );
      }),
    ).toBeTrue();

    // Desktop heading, usage summary, and 90% danger warning
    expect(harness.hasText('离线缓存')).toBeTrue();
    expect(harness.hasText('已用 1.85 GB / 2 GB')).toBeTrue();
    expect(harness.hasText(DOWNLOADS_WARNING_TEXT)).toBeTrue();

    // Verify 6dp ProgressBar fill uses danger color when warning === true
    const allNodes = harness.walkSubtree(harness.root);
    const progressTracks = allNodes.filter((n) => {
      const st = harness.mock.getNodeStyle(n);
      return dimLength(st?.size?.height) === 6 && harness.mock.core.engine.children(n).length === 1;
    });
    expect(progressTracks).toHaveLength(1);
    const fillNode = harness.mock.core.engine.children(progressTracks[0]!)[0]!;
    expect(harness.mock.getNodeVisual(fillNode)?.content?.[0]).toMatchObject({
      op: 'shape',
      paint: { color: color4f(LIGHT_PALETTE.danger) },
    });

    // Drop below 90% -> warning hides and bar fill switches to palette.cta
    store.sync(
      makeProjection({
        totalBytes: 512 * 1024 * 1024,
        quotaBytes: 2 * GB,
      }),
    );
    flushAll();
    expect(harness.hasText(DOWNLOADS_WARNING_TEXT)).toBeFalse();
    expect(harness.mock.getNodeVisual(fillNode)?.content?.[0]).toMatchObject({
      op: 'shape',
      paint: { color: color4f(LIGHT_PALETTE.cta) },
    });

    // Quota presets are collapsed by default; click '上限 2 GB' to expand all 5 Chips
    expect(
      harness.findA11yNodes((s) => s.role === A11yRole.Button && s.label === '5 GB'),
    ).toHaveLength(0);
    harness.clickButton('上限 2 GB');

    for (const label of ['1 GB', '2 GB', '5 GB', '10 GB', '20 GB']) {
      const chipNode = harness.findButton(label);
      expect(harness.a11yNodes.get(chipNode)?.selected).toBe(label === '2 GB');
    }

    // Select '5 GB' -> emits setQuota(5) and collapses preset Chip row after 160ms exit settle
    harness.clickButton('5 GB');
    stepMockTweens(0.2);
    flushAll();
    expect(
      harness.findA11yNodes((s) => s.role === A11yRole.Button && s.label === '5 GB'),
    ).toHaveLength(0);

    // Click '清空全部' -> emits clearAll
    harness.clickButton('清空全部');

    expect(intents).toEqual([
      { kind: 'downloadAction', op: 'setQuota', quotaGb: 5 },
      { kind: 'downloadAction', op: 'clearAll' },
    ]);

    // Phone width (<= 750) hides desktop '离线缓存' heading inside card (TopBar handles title)
    width(390);
    height(844);
    viewportHeight(844);
    frame(makeFrame(390, 844));
    flushAll();
    expect(harness.hasText('离线缓存')).toBeFalse();
    expect(harness.hasText('已用 512.0 MB / 2 GB')).toBeTrue();
  });

  test('drives 3-tab SegmentedControl, createTabContentFade, playAll, and all 5 task action states', () => {
    const harness = setupHarness(1138, 711);
    activeHarness = harness;

    const width = signal(1138);
    const height = signal(711);
    const viewportHeight = signal(711);
    const frame = signal<PageFrame>(makeFrame(1138, 711));
    const dark = signal(false);
    const reduced = signal(false);

    const intents: UiIntent[] = [];
    const store = createDownloadsPageStore(
      { emitIntent: (intent) => intents.push(intent), queueVisible: () => true },
      makeProjection(),
    );

    activeApp = mountLimApp(
      (scope) =>
        DownloadsView(scope, {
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

    // Verify all 6 thumbnail Images are bound with role 'thumbnail' and desktop width 104
    expect(harness.activeMediaBindings.size).toBe(6);
    for (const rec of harness.activeMediaBindings.values()) {
      expect(rec.role).toBe('thumbnail');
      expect(rec.width).toBe(104);
    }

    // Verify 3 tabs in SegmentedControl
    const allTabs = harness.findA11yNodes((spec) => spec.role === A11yRole.Tab);
    expect(allTabs).toHaveLength(3);
    expect(allTabs.map((n) => harness.a11yNodes.get(n)?.label)).toEqual([
      '全部 6',
      '已完成 2',
      '下载中 4',
    ]);
    expect(harness.a11yNodes.get(allTabs[0]!)?.selected).toBeTrue();

    // The full-size overlay centers the 22dp play badge and preserves its 26dp hover state.
    const completedBody = harness.findButton('已完成视频一 · 高清缓存');
    const findPlayBadges = (size: number) =>
      harness.walkSubtree(completedBody).filter((n) => {
        const st = harness.mock.getNodeStyle(n);
        const vis = harness.mock.getNodeVisual(n);
        return (
          harness.walkSubtree(completedBody).some((parent) => {
            const style = harness.mock.getNodeStyle(parent);
            return (
              style?.position === harness.mock.core.taffy.Position.Absolute &&
              style.justifyContent === harness.mock.core.taffy.JustifyContent.Center &&
              style.alignItems === harness.mock.core.taffy.AlignItems.Center &&
              harness.mock.core.engine.children(parent).includes(n)
            );
          }) &&
          dimLength(st?.size?.width) === size &&
          dimLength(st?.size?.height) === size &&
          vis?.shape?.kind === 'SelfRRect'
        );
      });
    expect(findPlayBadges(22)).toHaveLength(1);
    harness.interactions.dispatchHover(completedBody);
    flushAll();
    expect(findPlayBadges(26)).toHaveLength(1);
    harness.interactions.dispatchHover([]);
    flushAll();
    expect(findPlayBadges(22)).toHaveLength(1);

    // Audio item displays CoverOverlayBadge '音频'
    expect(harness.hasText('音频')).toBeTrue();

    // Verify 3dp ProgressBars appear only on downloading/paused/queued (3 items), NOT completed/failed
    const itemProgressBars = harness.walkSubtree(harness.root).filter((n) => {
      const st = harness.mock.getNodeStyle(n);
      return dimLength(st?.size?.height) === 3 && harness.mock.core.engine.children(n).length === 1;
    });
    expect(itemProgressBars).toHaveLength(3);
    for (const bar of itemProgressBars)
      expect(harness.mock.getNodeStyle(bar)?.size?.width).toEqual(
        harness.mock.core.taffy.Dimension.percent(1),
      );

    // Verify 1dp Divider primitives on sliced rows (5 dividers across 6 rows, inset 16dp)
    const rowDividers = harness.walkSubtree(harness.root).filter((n) => {
      const st = harness.mock.getNodeStyle(n);
      const insetLeft = (st?.inset?.left as unknown as DimLike | undefined)?.value;
      return (
        st?.position === harness.mock.core.taffy.Position.Absolute &&
        dimLength(st.size?.height) === 1 &&
        insetLeft === 16
      );
    });
    expect(rowDividers).toHaveLength(5);

    // Click '全部连播'
    harness.clickButton('全部连播');

    // Interact with all 5 item states: completed (play + trash), downloading (detail + pause + cancel),
    // paused (resume + cancel), queued (pause + cancel), failed (retry + remove)
    harness.clickButton('已完成视频一 · 高清缓存');
    harness.clickButton('删除 已完成视频一 · 高清缓存');
    harness.clickButton('下载中视频三 · 实时进度');
    harness.clickButton('暂停 下载中视频三 · 实时进度');
    harness.clickButton('取消 下载中视频三 · 实时进度');
    harness.clickButton('继续 已暂停视频四 · 断点续传');
    harness.clickButton('取消 已暂停视频四 · 断点续传');
    harness.clickButton('暂停 排队中视频五 · 等待队列');
    harness.clickButton('重试 失败任务六 · 网络中断');
    harness.clickButton('删除 失败任务六 · 网络中断');

    // Switch tab to 'completed' and sync -> verifies replace intent + 160ms content fade dip/target
    harness.fadeEvents.length = 0;
    expect(harness.interactions.dispatchClick(allTabs[1]!)).toBeTrue();
    flushAll();
    store.sync(
      makeProjection({
        tab: 'completed',
        items: sampleItems(),
      }),
    );
    flushAll();

    // createTabContentFade snapped to 0.45 and set target to 1.0 when !reduced
    expect(harness.fadeEvents.some((e) => e.snapped && Math.abs(e.value - 0.45) < 0.01)).toBeTrue();
    expect(harness.fadeEvents.some((e) => !e.snapped && e.value === 1.0)).toBeTrue();

    // Switch to 'active' under reducedMotion -> hides '全部连播' and snaps fade straight to 1.0
    reduced(true);
    flushAll();
    harness.fadeEvents.length = 0;
    expect(harness.interactions.dispatchClick(allTabs[2]!)).toBeTrue();
    flushAll();
    store.sync(
      makeProjection({
        tab: 'active',
        items: sampleItems(),
      }),
    );
    flushAll();

    expect(
      harness.findA11yNodes((s) => s.role === A11yRole.Button && s.label === '全部连播'),
    ).toHaveLength(0);
    expect(harness.fadeEvents.every((e) => e.snapped && e.value === 1.0)).toBeTrue();

    // Switch back to 'all'
    expect(harness.interactions.dispatchClick(allTabs[0]!)).toBeTrue();
    flushAll();

    expect(intents).toEqual([
      {
        kind: 'downloadAction',
        op: 'playAll',
        titles: [
          ['dl-done-1', '已完成视频一 · 高清缓存'],
          ['dl-done-2', '已完成音频二 · 仅音频'],
        ],
      },
      { kind: 'downloadAction', op: 'play', id: 'dl-done-1', title: '已完成视频一 · 高清缓存' },
      { kind: 'downloadAction', op: 'remove', id: 'dl-done-1' },
      { kind: 'downloadAction', op: 'detail', id: 'dl-active-3' },
      { kind: 'downloadAction', op: 'pause', id: 'dl-active-3' },
      { kind: 'downloadAction', op: 'cancel', id: 'dl-active-3' },
      { kind: 'downloadAction', op: 'resume', id: 'dl-paused-4' },
      { kind: 'downloadAction', op: 'cancel', id: 'dl-paused-4' },
      { kind: 'downloadAction', op: 'pause', id: 'dl-queued-5' },
      { kind: 'downloadAction', op: 'resume', id: 'dl-failed-6' },
      { kind: 'downloadAction', op: 'remove', id: 'dl-failed-6' },
      { kind: 'replace', route: 'downloads', params: { tab: 'completed' } },
      { kind: 'replace', route: 'downloads', params: { tab: 'active' } },
      { kind: 'replace', route: 'downloads' },
    ]);
  });

  test('executes full batch management flow (enter, checkbox/body toggle, select all, removeBatch)', () => {
    const harness = setupHarness(1024, 800);
    activeHarness = harness;

    const width = signal(1024);
    const height = signal(800);
    const viewportHeight = signal(800);
    const frame = signal<PageFrame>(makeFrame(1024, 800));
    const dark = signal(false);
    const reduced = signal(false);

    const intents: UiIntent[] = [];
    const store = createDownloadsPageStore(
      { emitIntent: (intent) => intents.push(intent), queueVisible: () => true },
      makeProjection(),
    );

    activeApp = mountLimApp(
      (scope) =>
        DownloadsView(scope, {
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

    // Enter batch mode
    harness.clickButton('批量管理');
    expect(harness.findButton('完成')).toBeDefined();
    expect(harness.findButton('全选')).toBeDefined();
    expect(harness.hasText('已选 0 / 6')).toBeTrue();

    // Single-row trash button is hidden while in batch mode
    expect(
      harness.findA11yNodes(
        (s) => s.role === A11yRole.Button && s.label === '删除 已完成视频一 · 高清缓存',
      ),
    ).toHaveLength(0);

    // Disabled '删除所选 (0)' ignores click
    harness.clickButton('删除所选 (0)');
    expect(intents).toEqual([]);

    // Toggle item via checkbox button and another via body click
    harness.clickButton('选择 已完成视频一 · 高清缓存');
    harness.clickButton('失败任务六 · 网络中断');
    expect(harness.hasText('已选 2 / 6')).toBeTrue();
    expect(harness.findButton('删除所选 (2)')).toBeDefined();
    expect(intents).toEqual([]);

    // Select all -> label flips to '取消全选'
    harness.clickButton('全选');
    expect(harness.hasText('已选 6 / 6')).toBeTrue();
    expect(harness.findButton('取消全选')).toBeDefined();
    expect(harness.findButton('删除所选 (6)')).toBeDefined();

    // Deselect one item -> back to '全选' and count 5
    harness.clickButton('选择 排队中视频五 · 等待队列');
    expect(harness.findButton('全选')).toBeDefined();
    expect(harness.hasText('已选 5 / 6')).toBeTrue();

    // Batch delete -> emits removeBatch with 5 ordered IDs and exits batch mode
    harness.clickButton('删除所选 (5)');
    expect(store.batchMode()).toBeFalse();
    expect(harness.findButton('批量管理')).toBeDefined();
    expect(intents).toEqual([
      {
        kind: 'downloadAction',
        op: 'removeBatch',
        ids: ['dl-done-1', 'dl-done-2', 'dl-active-3', 'dl-paused-4', 'dl-failed-6'],
      },
    ]);
  });

  test('slices long lists via VirtualList viewport window and releases offscreen media bindings', () => {
    const harness = setupHarness(1024, 640);
    activeHarness = harness;

    const width = signal(1024);
    const height = signal(640);
    const viewportHeight = signal(640);
    const frame = signal<PageFrame>(makeFrame(1024, 640));
    const dark = signal(false);
    const reduced = signal(false);

    const bulk = makeLargeItems(60);
    const store = createDownloadsPageStore(() => {}, makeProjection({ items: bulk }));

    let listCtrl: VirtualListController | null = null;
    activeApp = mountLimApp(
      (scope) =>
        DownloadsView(scope, {
          width,
          height,
          viewportHeight,
          frame,
          dark,
          reduced,
          store,
          interactions: harness.interactions,
          onListController: (ctrl) => {
            listCtrl = ctrl;
          },
        }),
      { viewport: 1, root: harness.root },
    );
    flushAll();

    expect(listCtrl).not.toBeNull();
    const initialWin = listCtrl!.window();
    expect(initialWin.startIndex).toBe(0);
    expect(initialWin.endIndex).toBeGreaterThan(0);
    expect(initialWin.endIndex).toBeLessThan(20);
    expect(initialWin.topSpacer).toBe(0);
    expect(initialWin.bottomSpacer).toBeGreaterThan(0);
    expect(harness.activeMediaBindings.size).toBe(initialWin.endIndex - initialWin.startIndex);

    // Scroll deep into the 60-item list -> window shifts and recycles offscreen Image bindings
    listCtrl!.scrollToOffset(2800);
    flushAll();
    const midWin = listCtrl!.window();
    expect(midWin.startIndex).toBeGreaterThan(15);
    expect(midWin.endIndex).toBeLessThan(60);
    expect(midWin.topSpacer).toBeGreaterThan(0);
    expect(midWin.bottomSpacer).toBeGreaterThan(0);
    expect(harness.activeMediaBindings.size).toBe(midWin.endIndex - midWin.startIndex);

    const mountedAssetKeys = Array.from(harness.activeMediaBindings.values()).map(
      (r) => r.assetKey,
    );
    expect(mountedAssetKeys).not.toContain('m:1000');
    expect(mountedAssetKeys).toContain(`m:${1000 + midWin.startIndex}`);
  });

  test('renders skeleton state, tab-specific EmptyState, dark/light themes, narrow 420dp layout, and zero leaks on unmount', () => {
    const harness = setupHarness(1280, 800);
    activeHarness = harness;

    const intents: UiIntent[] = [];
    setTestUiIntentSink((intent) => intents.push(intent));

    const address = signal<DownloadsPageAddress>({
      route: 'downloads',
      w: 1280,
      h: 800,
      dpr: 2,
      top: 52,
      bottom: 0,
      mini: 0,
      viewportHeight: 800,
      failed: false,
      generation: '1',
      params: null,
      settings: null,
      systemDark: false,
      fullscreen: false,
      reduced: false,
      loading: true,
      coarse: false,
      snapshot: {
        empty: true,
        hasGrid: false,
        next: false,
        pending: true,
        authenticated: true,
        userId: '1',
        frame: makeFrame(1280, 800),
        downloadsData: makeProjection({
          known: false,
          loading: true,
          items: [],
        }),
      },
    });
    const dark = signal(false);
    const reduced = signal(false);

    let mounted!: ReturnType<typeof mountDownloadsPage>;
    activeApp = mountLimApp(
      (scope) => {
        mounted = mountDownloadsPage(scope, {
          address,
          dark,
          reduced,
          interactions: harness.interactions,
          stores: {
            downloads: createDownloadsDomain({
              emitIntent: emitUiIntent,
              queueVisible: () => true,
            }).page,
          },
        });
        return mounted.node;
      },
      { viewport: 1, root: harness.root },
    );
    flushAll();

    // Skeleton state: desktop heading visible, 0 Image bindings, 0 interactive row buttons
    expect(harness.hasText('离线缓存')).toBeTrue();
    expect(harness.activeMediaBindings.size).toBe(0);
    expect(harness.findA11yNodes((s) => s.role === A11yRole.Tab)).toHaveLength(0);

    // Transition to loaded empty across all 3 tabs
    const syncProjection = (
      proj: DownloadsProjection,
      w = address().w,
      h = address().h,
      coarse = proj.coarse,
    ) => {
      const nextAddr: DownloadsPageAddress = {
        ...address(),
        w,
        h,
        viewportHeight: h,
        loading: proj.loading,
        coarse,
        snapshot: {
          ...address().snapshot!,
          pending: proj.loading,
          empty: proj.items.length === 0,
          frame: makeFrame(w, h),
          downloadsData: proj,
        },
      };
      address(nextAddr);
      mounted.sync(nextAddr);
      flushAll();
    };

    for (const [tab, expectedTitle] of [
      ['all', '暂无离线缓存'],
      ['completed', '暂无已完成的离线缓存'],
      ['active', '当前没有进行中的下载任务'],
    ] as const) {
      syncProjection(
        makeProjection({
          known: true,
          loading: false,
          tab,
          items: [],
        }),
      );
      expect(harness.hasText(expectedTitle)).toBeTrue();
      expect(harness.hasText(DOWNLOADS_EMPTY_HINT)).toBeTrue();
      // EmptyState uses 0.45 * viewportHeight proportional minHeight (360dp on 1280x800) with no heavy icon (C1-05)
      const emptyMinH = harness
        .walkSubtree(harness.root)
        .map((n) => dimLength(harness.mock.getNodeStyle(n)?.minSize?.height))
        .find((h) => h === Math.max(280, Math.round(800 * 0.45)));
      expect(emptyMinH).toBe(360);
      const hasHeavyMedallion = harness.walkSubtree(harness.root).some((n) => {
        const st = harness.mock.getNodeStyle(n);
        return dimLength(st?.size?.width) === 56 && dimLength(st?.size?.height) === 56;
      });
      expect(hasHeavyMedallion).toBe(false);
    }

    // Verify light vs dark surface color on 16dp outlined Cards
    const findRadius16Cards = () =>
      harness.walkSubtree(harness.root).filter((n) => {
        const vis = harness.mock.getNodeVisual(n);
        return (
          vis?.shape !== undefined &&
          vis.shape.kind === 'SelfRRect' &&
          'radius' in vis.shape &&
          vis.shape.radius === DOWNLOADS_CARD_RADIUS &&
          (vis.underlay?.length ?? 0) === 2
        );
      });

    const lightCards = findRadius16Cards();
    expect(lightCards.length).toBeGreaterThanOrEqual(2);
    expect(harness.mock.getNodeVisual(lightCards[0]!)?.underlay?.[0]).toMatchObject({
      op: 'shape',
      paint: { color: color4f(LIGHT_PALETTE.surface) },
    });

    dark(true);
    flushAll();
    expect(harness.mock.getNodeVisual(lightCards[0]!)?.underlay?.[0]).toMatchObject({
      op: 'shape',
      paint: { color: color4f(DARK_PALETTE.surface) },
    });

    // Populate items and resize into narrow <= 420dp phone layout (72dp thumbnail, 44dp controls)
    syncProjection(makeProjection({ coarse: true }), 390, 844, true);
    expect(harness.activeMediaBindings.size).toBe(6);
    for (const rec of harness.activeMediaBindings.values()) {
      expect(rec.role).toBe('thumbnail');
      expect(rec.width).toBe(72);
    }
    expect(computeDownloadItemHeight(390, true, sampleItems()[0])).toBeGreaterThanOrEqual(120);

    // Click an item via mounted page -> hits global test intent sink
    const staleBtn = harness.clickButton('已完成视频一 · 高清缓存');
    expect(intents).toEqual([
      { kind: 'downloadAction', op: 'play', id: 'dl-done-1', title: '已完成视频一 · 高清缓存' },
    ]);

    // Expand quota presets and enter batch mode before unmounting to stress-test full cleanup
    harness.clickButton('上限 2 GB');
    harness.clickButton('批量管理');
    expect(harness.scalarTweens.size).toBeGreaterThan(0);
    expect(harness.rectTweens.size).toBeGreaterThan(0);

    // Unmount entire Scope -> ZERO leaks across every engine/motion/scroll/media/a11y resource!
    activeApp.unmount();
    activeApp = null;
    flushAll();

    expect(harness.mock.liveNodeCount()).toBe(1);
    expect(harness.mock.core.engine.slotCount()).toBe(0);
    expect(harness.mock.livePictureCount()).toBe(0);
    expect(harness.mock.liveEffectCount()).toBe(0);
    expect(harness.mock.liveReactiveCount()).toBe(0);
    expect(harness.activeScrolls.size).toBe(0);
    expect(harness.rectTweens.size).toBe(0);
    expect(harness.scalarTweens.size).toBe(0);
    expect(harness.activeSprings.size).toBe(0);
    expect(harness.activeElastics.size).toBe(0);
    expect(harness.activeMediaBindings.size).toBe(0);
    expect(harness.activeCapabilities.size).toBe(0);
    expect(
      Array.from(harness.a11yNodes.keys()).filter((n) => harness.mock.core.engine.containsNode(n)),
    ).toHaveLength(0);

    // Stale clicks on previously mounted handles must not dispatch anything
    intents.length = 0;
    expect(harness.interactions.dispatchClick(staleBtn)).toBeFalse();
    expect(intents).toEqual([]);
  });

  test('mountDownloadsPage falls back to legacy snapshot fields when downloadsData is absent', () => {
    const harness = setupHarness(800, 700);
    activeHarness = harness;

    const address = signal<DownloadsPageAddress>({
      route: 'downloads',
      w: 800,
      h: 700,
      dpr: 2,
      top: 52,
      bottom: 0,
      mini: 0,
      viewportHeight: 700,
      failed: false,
      generation: '1',
      params: { tab: 'completed' },
      settings: null,
      systemDark: false,
      fullscreen: false,
      reduced: true,
      loading: false,
      coarse: false,
      snapshot: {
        empty: true,
        hasGrid: false,
        next: false,
        pending: false,
        authenticated: true,
        userId: '1',
      },
    });
    const dark = signal(false);
    const reduced = signal(true);

    activeApp = mountLimApp(
      (scope) =>
        mountDownloadsPage(scope, {
          address,
          dark,
          reduced,
          interactions: harness.interactions,
          stores: {
            downloads: createDownloadsDomain({
              emitIntent: emitUiIntent,
              queueVisible: () => true,
            }).page,
          },
        }).node,
      { viewport: 1, root: harness.root },
    );
    flushAll();

    expect(harness.hasText('暂无已完成的离线缓存')).toBeTrue();
    const tabs = harness.findA11yNodes((s) => s.role === A11yRole.Tab);
    expect(tabs.map((n) => harness.a11yNodes.get(n)?.label)).toEqual([
      '全部 0',
      '已完成 0',
      '下载中 0',
    ]);
    expect(harness.a11yNodes.get(tabs[1]!)?.selected).toBeTrue();
  });

  test('renders RetryState for initial, refresh, and append LoadFailure, suppresses fake EmptyState, and registers primary scroll', () => {
    const harness = setupHarness(1138, 711);
    activeHarness = harness;

    const intents: UiIntent[] = [];
    setTestUiIntentSink((intent) => intents.push(intent));

    const makeAddress = (
      proj: DownloadsProjection,
      loadFailure: DownloadsPageAddress['loadFailure'] = null,
    ): DownloadsPageAddress => ({
      route: 'downloads',
      w: 1138,
      h: 711,
      dpr: 2,
      top: 52,
      bottom: 0,
      mini: 0,
      viewportHeight: 711,
      failed: loadFailure !== null && loadFailure !== undefined,
      loadFailure,
      generation: '1',
      params: null,
      settings: null,
      systemDark: false,
      fullscreen: false,
      reduced: false,
      loading: proj.loading,
      coarse: false,
      snapshot: {
        empty: proj.items.length === 0,
        hasGrid: false,
        next: false,
        pending: proj.loading,
        authenticated: true,
        userId: '1',
        frame: makeFrame(1138, 711),
        downloadsData: proj,
      },
    });

    // 1. Initial load failure: renders RetryState and suppresses EmptyState
    const initialAddr = makeAddress(makeProjection({ known: false, loading: false, items: [] }), {
      phase: 'initial',
      message: '读取缓存索引失败',
      retryable: true,
    });
    const address = signal<DownloadsPageAddress>(initialAddr);
    const dark = signal(false);
    const reduced = signal(false);
    let mounted!: ReturnType<typeof mountDownloadsPage>;

    activeApp = mountLimApp(
      (scope) => {
        mounted = mountDownloadsPage(scope, {
          address,
          dark,
          reduced,
          interactions: harness.interactions,
          stores: {
            downloads: createDownloadsDomain({
              emitIntent: emitUiIntent,
              queueVisible: () => true,
            }).page,
          },
        });
        return mounted.node;
      },
      { viewport: 1, root: harness.root },
    );
    flushAll();

    expect(harness.activeScrolls.size).toBe(1);
    expect(getPrimaryScrollId()).toBe(Array.from(harness.activeScrolls)[0]!);
    expect(harness.hasText('加载失败')).toBeTrue();
    expect(harness.hasText('读取缓存索引失败')).toBeTrue();
    expect(harness.hasText('暂无离线缓存')).toBeFalse();
    expect(harness.hasText(DOWNLOADS_EMPTY_HINT)).toBeFalse();

    harness.clickButton('重试');
    expect(intents).toEqual([{ kind: 'retry', phase: 'initial' }]);
    intents.length = 0;

    // 2. Refresh failure with loaded items: shows top banner while preserving list items
    const refreshAddr = makeAddress(makeProjection(), {
      phase: 'refresh',
      message: '刷新离线列表失败',
      retryable: true,
    });
    address(refreshAddr);
    mounted.sync(refreshAddr);
    flushAll();

    expect(harness.hasText('刷新失败')).toBeTrue();
    expect(harness.hasText('刷新离线列表失败')).toBeTrue();
    expect(harness.findButton('已完成视频一 · 高清缓存')).toBeDefined();

    harness.clickButton('重试');
    expect(intents).toEqual([{ kind: 'retry', phase: 'refresh' }]);
    intents.length = 0;

    // 3. Append failure: renders bottom append RetryState bar
    const appendAddr = makeAddress(makeProjection(), {
      phase: 'append',
      message: '加载更多缓存项失败',
      retryable: true,
    });
    address(appendAddr);
    mounted.sync(appendAddr);
    flushAll();

    expect(harness.hasText('加载更多失败')).toBeTrue();
    expect(harness.hasText('加载更多缓存项失败')).toBeTrue();

    harness.clickButton('重试');
    expect(intents).toEqual([{ kind: 'retry', phase: 'append' }]);

    activeApp.unmount();
    activeApp = null;
    flushAll();
    expect(getPrimaryScrollId()).toBeNull();
    expect(harness.mock.liveNodeCount()).toBe(1);
    expect(harness.mock.core.engine.slotCount()).toBe(0);
    expect(harness.activeScrolls.size).toBe(0);
  });
});
