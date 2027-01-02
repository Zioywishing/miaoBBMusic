import { syncObservedLayouts } from '../../native/layoutMeasure';
import { afterEach, describe, expect, test } from 'bun:test';
import { flushAll, mountLimApp, signal, type MountedLimApp } from '@lim/signals-runtime';
import type {
  Dim,
  LimCoreGlobal,
  Matrix3,
  NativePictureCmd,
  NodeHandle,
  PictureHandle,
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
import type {
  MessageControlProjection,
  MessageItemProjection,
  MessagesProjection,
} from '../../contracts/messages';
import type { PageFrame } from '../../contracts/page';
import type { LimMediaImageGlobal } from '../../native/mediaImage';
import type { LimMotionGlobal } from '../../native/motion';
import {
  clearPrimaryScrolls,
  clearScrollOffsetObservers,
  getPrimaryScrollId,
  notifyScrollOffsets,
  type LimScrollGlobal,
} from '../../native/scroll';
import { emitUiIntent, setTestUiIntentSink, type UiIntent } from '../../native/uiIntents';
import { createMessagesStore } from '../../stores/messages';
import { DARK_PALETTE, LIGHT_PALETTE, color4f, edgeMargin } from '../../theme/tokens';
import {
  MESSAGES_GUEST_ACTION,
  MESSAGES_GUEST_DESCRIPTION,
  MESSAGES_GUEST_TITLE,
  MESSAGES_LIGHT_LIKE_ACTIVE,
  MESSAGES_MAX_WIDTH,
  MESSAGES_NOTICE_TEXT,
  MESSAGES_SKELETON_COUNT,
  MESSAGES_TABS_HEIGHT,
  MessagesView,
  estimateMessageRowHeight,
  mountMessagesPage,
  type MessagesPageAddress,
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

interface DimLike {
  readonly tag?: string;
  readonly value?: number;
}

function dimLength(dim: Dim | undefined): number | undefined {
  if (dim === undefined) return undefined;
  const raw = dim as unknown as DimLike;
  return raw.tag === 'length' ? raw.value : undefined;
}

function makeFrame(width: number, height: number, maxContent?: number): PageFrame {
  const edge = edgeMargin(width);
  const rail = width > 750 ? 60 + edge : 0;
  const left = edge + rail;
  const limit = maxContent ?? (width < 1280 ? 780 : 828);
  const available = Math.max(1, width - left - edge);
  const contentWidth = Math.min(available, limit);
  const x = left + (available - contentWidth) / 2;
  const top = edge;
  const bottom = width <= 750 ? 96 : 0;
  return {
    x,
    y: top,
    width: contentWidth,
    height: Math.max(1, height - top - bottom),
    top,
    bottom,
  };
}

function makeControls(liked = false): readonly MessageControlProjection[] {
  return [
    {
      controlIndex: 0,
      kind: 'like',
      active: liked,
    },
    {
      controlIndex: 1,
      kind: 'reply',
      active: false,
    },
  ];
}

function makeMessageItem(overrides: Partial<MessageItemProjection> = {}): MessageItemProjection {
  const index = overrides.index ?? 0;
  return {
    index,
    id: `msg-${index}`,
    system: false,
    title: '',
    actorName: `用户${index}`,
    summary: '回复了你的评论',
    avatarAsset: `m:avatar-${index}`,
    thumbAsset: `m:thumb-${index}`,
    timeMs: Date.now() - 180_000,
    content: `这是第 ${index} 条测试消息正文内容`,
    quote: '原评论：这条视频剪辑非常有节奏感，配乐也很棒',
    canOpenActor: true,
    bodyAction: 'open',
    canOpenCover: true,
    controls: makeControls(false),
    ...overrides,
  };
}

function makeSystemItem(overrides: Partial<MessageItemProjection> = {}): MessageItemProjection {
  const index = overrides.index ?? 0;
  return {
    index,
    id: `sys-${index}`,
    system: true,
    title: `系统公告 ${index}`,
    summary: '',
    avatarAsset: '',
    actorName: '',
    thumbAsset: `m:ignored-thumb-${index}`,
    timeMs: Date.now() - 86_400_000,
    content: '您的投稿已通过审核，现已发布上线。',
    quote: '系统通知不应渲染引用块',
    canOpenActor: true,
    bodyAction: 'open',
    canOpenCover: true,
    controls: makeControls(false),
    ...overrides,
  };
}

function makeProjection(overrides: Partial<MessagesProjection> = {}): MessagesProjection {
  return {
    authenticated: true,
    tab: 'reply',
    counts: { reply: 0, at: 0, like: 0, system: 0 },
    loading: false,
    pending: false,
    appending: false,
    hasMore: false,
    coarse: false,
    items: [],
    ...overrides,
  };
}

interface SpringEvent {
  readonly id: number;
  readonly kind: 'snap' | 'target';
  readonly value: number;
}

interface ElasticEvent {
  readonly id: number;
  readonly kind: 'snap' | 'target';
  readonly sx: number;
  readonly sy: number;
  readonly tx: number;
  readonly ty: number;
}

interface TestHarness {
  readonly mock: ReturnType<typeof createStrictMockLimCore>;
  readonly root: NodeHandle;
  readonly interactions: InteractionRegistry;
  readonly a11yNodes: Map<NodeHandle, LimA11yNodeSpec>;
  readonly activeScrolls: Set<number>;
  readonly rectTweens: Map<number, SlotHandle<'vec4'>>;
  readonly rectEvents: { kind: 'snap' | 'target'; x: number }[];
  readonly fadeEvents: SpringEvent[];
  readonly scalarTweens: Map<number, SlotHandle<'scalar'>>;
  readonly activeElastics: Set<number>;
  readonly activeSprings: Set<number>;
  readonly activeMediaBindings: Map<number, { readonly assetKey: string; readonly role: string }>;
  readonly activeCapabilities: Map<NodeHandle, number>;
  readonly springEvents: SpringEvent[];
  readonly elasticEvents: ElasticEvent[];
  getPictureCommands(handle: PictureHandle): readonly NativePictureCmd[] | undefined;
  findA11yNodes(predicate: (spec: LimA11yNodeSpec) => boolean): NodeHandle[];
  walkSubtree(node: NodeHandle): NodeHandle[];
  cleanup(): void;
}

function setupHarness(width = 390, height = 844): TestHarness {
  const mock = createStrictMockLimCore();
  const pictureCommands = new Map<PictureHandle, readonly NativePictureCmd[]>();
  const origRecordPicture = mock.core.skia.recordPicture.bind(mock.core.skia);
  const origDestroyPicture = mock.core.skia.destroyPicture.bind(mock.core.skia);
  (
    mock.core.skia as {
      recordPicture: typeof mock.core.skia.recordPicture;
      destroyPicture: typeof mock.core.skia.destroyPicture;
    }
  ).recordPicture = (cmds, cullRect) => {
    const handle = origRecordPicture(cmds, cullRect);
    pictureCommands.set(handle, cmds);
    return handle;
  };
  (
    mock.core.skia as {
      destroyPicture: typeof mock.core.skia.destroyPicture;
    }
  ).destroyPicture = (handle) => {
    pictureCommands.delete(handle as PictureHandle);
    origDestroyPicture(handle);
  };
  g.__lim_core = mock.core;
  const root = mock.core.engine.createViewport(1, { width, height }, 2);

  const a11yNodes = new Map<NodeHandle, LimA11yNodeSpec>();
  const activeCapabilities = new Map<NodeHandle, number>();
  const activeScrolls = new Set<number>();
  const activeElastics = new Set<number>();
  const activeSprings = new Set<number>();
  const activeMediaBindings = new Map<
    number,
    { readonly assetKey: string; readonly role: string }
  >();
  const springEvents: SpringEvent[] = [];
  const elasticEvents: ElasticEvent[] = [];

  const scrollOffsets = new Map<number, readonly [number, number]>();
  const springSlots = new Map<number, SlotHandle<'scalar'>>();
  const elasticSlots = new Map<
    number,
    {
      readonly slot: SlotHandle<'matrix'>;
      readonly px: number;
      readonly py: number;
    }
  >();

  let nextScrollId = 1;
  let nextElasticId = 1;
  let nextSpringId = 1;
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
  const rectEvents: { kind: 'snap' | 'target'; x: number }[] = [];
  const fadeEvents: SpringEvent[] = [];
  const scalarTweens = new Map<number, SlotHandle<'scalar'>>();
  let nextTweenId = 1;
  g.__lim_motion = {
    createVec4Tween(slot) {
      const id = nextTweenId++;
      rectTweens.set(id, slot);
      return id;
    },
    startVec4Tween(id, value) {
      rectEvents.push({ kind: 'target', x: value[0] });
      mock.core.engine.setSlot(rectTweens.get(id)!, value);
      return 1;
    },
    snapVec4Tween(id, value) {
      rectEvents.push({ kind: 'snap', x: value[0] });
      mock.core.engine.setSlot(rectTweens.get(id)!, value);
    },
    createScalarTween(slot) {
      const id = nextTweenId++;
      scalarTweens.set(id, slot);
      return id;
    },
    startScalarTween(id, target, options) {
      if (options?.from !== undefined) fadeEvents.push({ kind: 'snap', value: options.from, id });
      fadeEvents.push({ kind: 'target', value: target, id });
      mock.core.engine.setSlot(scalarTweens.get(id)!, target);
      return 1;
    },
    snapScalarTween(id, value) {
      fadeEvents.push({ kind: 'snap', value, id });
      mock.core.engine.setSlot(scalarTweens.get(id)!, value);
    },
    cancelTween() {},
    destroyTween(id) {
      rectTweens.delete(id);
      scalarTweens.delete(id);
    },

    createSpring(slot, params) {
      const id = nextSpringId++;
      activeSprings.add(id);
      springSlots.set(id, slot);
      mock.core.engine.setSlot(slot, params.initial ?? 0);
      return id;
    },
    setSpringTarget(id, target) {
      springEvents.push({ id, kind: 'target', value: target });
      const slot = springSlots.get(id);
      if (slot) mock.core.engine.setSlot(slot, target);
    },
    snapSpring(id, value) {
      springEvents.push({ id, kind: 'snap', value });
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
      elasticEvents.push({ id, kind: 'target', sx, sy, tx, ty });
      writeElasticMatrix(id, sx, sy, tx, ty);
    },
    impulseElastic() {},
    snapElastic(id, sx, sy, tx, ty) {
      elasticEvents.push({ id, kind: 'snap', sx, sy, tx, ty });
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
    bind(_node, assetKey, role, _imageSlot, _alphaSlot, _opts) {
      const id = nextMediaId++;
      activeMediaBindings.set(id, { assetKey, role });
      const picture = mock.core.skia.recordPicture([]) as unknown as ReactivePictureHandle;
      return { id, picture };
    },
    update(id, assetKey, role) {
      if (!activeMediaBindings.has(id)) return false;
      activeMediaBindings.set(id, { assetKey, role });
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
      if (!mock.core.engine.containsNode(node)) continue;
      if (predicate(spec)) matches.push(node);
    }
    return matches;
  }

  function cleanup(): void {
    setTestUiIntentSink(null);
    clearPrimaryScrolls();
    clearScrollOffsetObservers();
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
    rectTweens,
    rectEvents,
    fadeEvents,
    scalarTweens,
    activeElastics,
    activeSprings,
    activeMediaBindings,
    activeCapabilities,
    springEvents,
    elasticEvents,
    getPictureCommands: (handle) => pictureCommands.get(handle),
    findA11yNodes,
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

test('message headings and Unicode avatar initials come from raw facts', () => {
  const store = createMessagesStore(
    undefined,
    makeProjection({
      items: [
        makeMessageItem({ actorName: ' 🐱甲 ', title: 'ignored' }),
        makeSystemItem({ index: 1, title: '' }),
        makeMessageItem({ index: 2, actorName: '' }),
      ],
    }),
  );
  expect(store.items()[0]).toMatchObject({ title: '🐱甲', avatarFallback: '🐱' });
  expect(store.items()[1]?.title).toBe('系统通知');
  expect(store.items()[2]?.avatarFallback).toBe('B');
  store.sync(makeProjection({ items: [makeMessageItem({ actorName: 'alice' })] }));
  expect(store.items()[0]).toMatchObject({ title: 'alice', avatarFallback: 'A' });
});

describe('MessagesStore domain state, optimistic like, and semantic intents', () => {
  test('derives tabs, unread red dots, list modes, empty copy, and footer text', () => {
    const intents: UiIntent[] = [];
    const store = createMessagesStore((intent) => intents.push(intent));

    expect(store.authenticated()).toBeFalse();
    expect(store.activeTab()).toBe('reply');
    expect(store.mode()).toBe('empty');
    expect(store.emptyText()).toBe('暂无回复消息');
    expect(store.footerText()).toBe('已浏览全部消息');

    // Authenticated loading skeleton with unread counts across channels
    store.sync(
      makeProjection({
        authenticated: true,
        tab: 'reply',
        counts: { reply: 5, at: 2, like: 0, system: 1 },
        loading: true,
        items: [],
      }),
    );

    expect(store.mode()).toBe('skeleton');
    expect(store.isSystemTab()).toBeFalse();
    expect(store.tabs()).toEqual([
      { id: 'reply', label: '回复我的', dot: false }, // active tab never shows dot
      { id: 'at', label: '@我的', dot: true },
      { id: 'like', label: '收到的赞', dot: false },
      { id: 'system', label: '系统通知', dot: true },
    ]);

    // Channel empty strings
    for (const [tab, expectedEmpty] of [
      ['reply', '暂无回复消息'],
      ['at', '暂无 @ 我的消息'],
      ['like', '暂无收到的赞'],
      ['system', '暂无系统通知'],
    ] as const) {
      store.sync(makeProjection({ tab, loading: false, items: [] }));
      expect(store.mode()).toBe('empty');
      expect(store.emptyText()).toBe(expectedEmpty);
      expect(store.isSystemTab()).toBe(tab === 'system');
    }

    // Items mode + footer states
    store.sync(
      makeProjection({
        items: [makeMessageItem({ index: 0 })],
        hasMore: true,
        appending: false,
      }),
    );
    expect(store.mode()).toBe('items');
    expect(store.footerText()).toBe('');

    store.sync(
      makeProjection({
        items: [makeMessageItem({ index: 0 })],
        hasMore: true,
        appending: true,
      }),
    );
    expect(store.footerText()).toBe('正在加载…');

    store.sync(
      makeProjection({
        items: [makeMessageItem({ index: 0 })],
        hasMore: false,
        appending: false,
      }),
    );
    expect(store.footerText()).toBe('已浏览全部消息');
    expect(intents).toEqual([]);
  });

  test('derives timeText, control labels/icons, live unread accessor, and reset()', () => {
    const intents: UiIntent[] = [];
    const liveUnread = signal<{
      readonly reply: number;
      readonly at: number;
      readonly like: number;
      readonly system: number;
    } | null>({ reply: 0, at: 4, like: 0, system: 2 });
    const store = createMessagesStore(
      { emitIntent: (intent) => intents.push(intent), unread: liveUnread },
      makeProjection({
        tab: 'reply',
        items: [makeMessageItem({ index: 0, timeMs: Date.now() - 180_000 })],
      }),
    );

    expect(store.counts()).toEqual({ reply: 0, at: 4, like: 0, system: 2 });
    expect(store.tabs()).toEqual([
      { id: 'reply', label: '回复我的', dot: false },
      { id: 'at', label: '@我的', dot: true },
      { id: 'like', label: '收到的赞', dot: false },
      { id: 'system', label: '系统通知', dot: true },
    ]);

    const item = store.items()[0]!;
    expect(item.timeText).toBe('3分钟前');
    expect(item.canOpenBody).toBeTrue();
    expect(item.controls).toEqual([
      { controlIndex: 0, kind: 'like', active: false, label: '赞', icon: 'thumb-up' },
      { controlIndex: 1, kind: 'reply', active: false, label: '回复', icon: 'message-circle' },
    ]);

    // reset() clears auth, items, notice, loadFailure, and reverts tab
    liveUnread(null);
    store.sync(
      makeProjection({
        authenticated: true,
        tab: 'at',
        items: [makeMessageItem({ index: 0, bodyAction: 'unsupported' })],
      }),
      { phase: 'refresh', message: '失败', retryable: true },
    );
    store.openBody(0);
    expect(store.unsupportedNotice()).toBeTrue();
    store.reset();
    expect(store.authenticated()).toBeFalse();
    expect(store.activeTab()).toBe('reply');
    expect(store.unsupportedNotice()).toBeFalse();
    expect(store.items()).toEqual([]);
    expect(store.loadFailure()).toBeNull();
    expect(intents).toEqual([]);
  });

  test('dispatches login, tab replace, local unsupportedNotice, body/actor/cover, and loadMore intents with guards', () => {
    const intents: UiIntent[] = [];
    const store = createMessagesStore(
      (intent) => intents.push(intent),
      makeProjection({
        tab: 'reply',
        hasMore: true,
        items: [
          makeMessageItem({ index: 0, bodyAction: 'open' }),
          makeMessageItem({
            index: 1,
            canOpenActor: false,
            bodyAction: 'none',
            canOpenCover: false,
          }),
          makeSystemItem({ index: 2, bodyAction: 'open' }),
          makeMessageItem({ index: 3, bodyAction: 'unsupported' }),
        ],
      }),
    );

    store.openLogin();
    // Clicking unsupported body sets local unsupportedNotice(true) with zero Rust intent round-trip
    expect(store.unsupportedNotice()).toBeFalse();
    store.openBody(3);
    expect(store.unsupportedNotice()).toBeTrue();
    // Dismiss clears locally without emitting any Rust intent
    store.dismissNotice();
    expect(store.unsupportedNotice()).toBeFalse();

    // Set notice again, then verify switching tabs clears unsupportedNotice
    store.openBody(3);
    expect(store.unsupportedNotice()).toBeTrue();
    // Clicking active tab is a no-op; non-active tab clears notice & emits replace
    store.selectTab('reply');
    expect(store.unsupportedNotice()).toBeTrue();
    store.selectTab('at');
    expect(store.unsupportedNotice()).toBeFalse();

    // Item 0: all navigable
    store.openBody(0);
    store.openActor(0);
    store.openCover(0);

    // Item 1: all disabled -> no-op
    store.openBody(1);
    store.openActor(1);
    store.openCover(1);

    // Item 2: system notification allows body only (no actor/cover)
    store.openBody(2);
    store.openActor(2);
    store.openCover(2);

    // Pagination deduplicates until next sync
    store.loadMore();
    store.loadMore();

    expect(intents).toEqual([
      { kind: 'go', route: 'login' },
      { kind: 'replace', route: 'messages', params: { tab: 'at' } },
      { kind: 'messageAction', op: 'body', index: 0 },
      { kind: 'messageAction', op: 'actor', index: 0 },
      { kind: 'messageAction', op: 'cover', index: 0 },
      { kind: 'messageAction', op: 'body', index: 2 },
      { kind: 'run', command: 'ui.append' },
    ]);

    // loadMore blocked when appending or !hasMore
    intents.length = 0;
    store.sync(
      makeProjection({
        hasMore: true,
        appending: true,
        items: [makeMessageItem({ index: 0 })],
      }),
    );
    store.dismissNotice();
    store.loadMore();
    expect(intents).toEqual([]);

    store.sync(
      makeProjection({
        hasMore: false,
        appending: false,
        items: [makeMessageItem({ index: 0 })],
      }),
    );
    store.loadMore();
    expect(intents).toEqual([]);
  });

  test('supports optimistic like toggle, authoritative rollback/confirm overwrite, and pending lock', () => {
    const intents: UiIntent[] = [];
    const baseProj = makeProjection({
      items: [makeMessageItem({ index: 0, controls: makeControls(false) })],
    });
    const store = createMessagesStore((intent) => intents.push(intent), baseProj);

    // 1. Optimistic like flip: 赞 -> 已赞
    store.triggerControl(0, 0);
    expect(intents).toEqual([
      { kind: 'messageAction', op: 'control', controlIndex: 0, itemId: 'msg-0' },
    ]);
    expect(store.items()[0]!.controls[0]).toMatchObject({
      kind: 'like',
      active: true,
      label: '已赞',
      icon: 'thumb-up',
    });

    // 2. Host rollback (authoritative snapshot still active: false) overwrites optimistic state
    store.sync(baseProj);
    expect(store.items()[0]!.controls[0]).toMatchObject({
      kind: 'like',
      active: false,
      label: '赞',
    });

    // 3. Optimistic like again, then host confirms active: true
    store.triggerControl(0, 0);
    expect(store.items()[0]!.controls[0]!.active).toBeTrue();
    store.sync(
      makeProjection({
        items: [makeMessageItem({ index: 0, controls: makeControls(true) })],
      }),
    );
    expect(store.items()[0]!.controls[0]).toMatchObject({
      active: true,
      label: '已赞',
    });

    // 4. Optimistic unlike (已赞 -> 赞)
    store.triggerControl(0, 0);
    expect(store.items()[0]!.controls[0]).toMatchObject({
      active: false,
      label: '赞',
    });

    // 5. Reply control emits intent without affecting like state
    store.triggerControl(0, 1);
    expect(intents[intents.length - 1]).toEqual({
      kind: 'messageAction',
      op: 'control',
      controlIndex: 1,
      itemId: 'msg-0',
    });
    expect(store.items()[0]!.controls[0]!.active).toBeFalse();

    // 6. Pending state blocks duplicate clicks and prevents optimistic mutation
    intents.length = 0;
    store.sync(
      makeProjection({
        pending: true,
        items: [makeMessageItem({ index: 0, controls: makeControls(false) })],
      }),
    );
    store.triggerControl(0, 0);
    store.triggerControl(0, 1);
    expect(intents).toEqual([]);
    expect(store.items()[0]!.controls[0]!.active).toBeFalse();
  });

  test('triggerControl enforces non-empty stable itemId and resolves explicit itemId after list shift', () => {
    const intents: UiIntent[] = [];
    const store = createMessagesStore(
      (intent) => intents.push(intent),
      makeProjection({
        items: [
          makeMessageItem({ index: 0, id: '2002', controls: makeControls(false) }),
          makeMessageItem({ index: 1, id: '1001', controls: makeControls(false) }),
          makeMessageItem({ index: 2, id: '   ', controls: makeControls(false) }),
        ],
      }),
    );

    store.triggerControl(0, 0, '1001');
    expect(intents).toEqual([
      { kind: 'messageAction', op: 'control', controlIndex: 0, itemId: '1001' },
    ]);
    expect(store.items()[0]!.controls[0]!.active).toBeFalse();
    expect(store.items()[1]!.controls[0]!.active).toBeTrue();

    // Missing explicit itemId or blank itemId emits nothing and mutates nothing.
    intents.length = 0;
    store.triggerControl(0, 0, '9999');
    store.triggerControl(2, 0);
    expect(intents).toEqual([]);
    expect(store.items()[0]!.controls[0]!.active).toBeFalse();
  });
});

describe('MessagesView pure TS Signals UI, VirtualList, themes & lifecycle', () => {
  test('renders Guest EmptyState across narrow/wide widths and navigates to login', () => {
    const harness = setupHarness(390, 844);
    activeHarness = harness;

    const width = signal(390);
    const height = signal(844);
    const viewportHeight = signal(844);
    const frame = signal<PageFrame>(makeFrame(390, 844));
    const dark = signal(false);
    const reduced = signal(false);

    const intents: UiIntent[] = [];
    const store = createMessagesStore(
      (intent) => intents.push(intent),
      makeProjection({ authenticated: false }),
    );

    activeApp = mountLimApp(
      (scope) =>
        MessagesView(scope, {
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

    // No TabList or ScrollView mounted while unauthenticated
    expect(harness.findA11yNodes((s) => s.role === A11yRole.TabList)).toHaveLength(0);
    expect(harness.activeScrolls.size).toBe(0);

    // Narrow width <= 600 omits title (LimText suppresses empty headings from a11y)
    const headingsNarrow = harness.findA11yNodes((s) => s.role === A11yRole.Heading);
    expect(headingsNarrow).toHaveLength(0);

    // Description text present
    const descNodes = harness.findA11yNodes((s) => s.label === MESSAGES_GUEST_DESCRIPTION);
    expect(descNodes).toHaveLength(1);

    // Wide width > 600 displays '消息中心'
    width(1024);
    frame(makeFrame(1024, 844));
    flushAll();
    const headingsWide = harness.findA11yNodes(
      (s) => s.role === A11yRole.Heading && s.label === MESSAGES_GUEST_TITLE,
    );
    expect(headingsWide).toHaveLength(1);

    // Click '去登录' -> go('login')
    const loginBtns = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === MESSAGES_GUEST_ACTION,
    );
    expect(loginBtns).toHaveLength(1);
    expect(harness.interactions.dispatchClick(loginBtns[0]!)).toBeTrue();
    expect(intents).toEqual([{ kind: 'go', route: 'login' }]);
  });

  test('renders sticky Tabs with unread dots, maxWidth 976 centering, fade motion, and reducedMotion', () => {
    const harness = setupHarness(1360, 800);
    activeHarness = harness;

    const width = signal(1360);
    const height = signal(800);
    const viewportHeight = signal(800);
    // Deliberately pass frame wider than 976 to verify maxWidth 976 clamping
    const frame = signal<PageFrame>({
      x: 100,
      y: 32,
      width: 1160,
      height: 768,
      top: 0,
      bottom: 0,
    });
    const dark = signal(false);
    const reduced = signal(false);

    const intents: UiIntent[] = [];
    const store = createMessagesStore(
      (intent) => intents.push(intent),
      makeProjection({
        authenticated: true,
        tab: 'reply',
        counts: { reply: 3, at: 2, like: 0, system: 4 },
        loading: false,
        items: [],
      }),
    );

    activeApp = mountLimApp(
      (scope) =>
        MessagesView(scope, {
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

    // Verify root is absolute full-screen Column
    const rootColumn = harness.mock.core.engine.children(harness.root)[0]!;
    const rootStyle = harness.mock.getNodeStyle(rootColumn);
    expect(rootStyle?.position).toBe(harness.mock.core.taffy.Position.Absolute);
    expect(dimLength(rootStyle?.size?.width)).toBe(1360);
    expect(dimLength(rootStyle?.size?.height)).toBe(800);

    // Sticky header & content container geometry
    const authColumn = harness.mock.core.engine.children(rootColumn)[0]!;
    const [stickyHeader, contentContainer] = harness.mock.core.engine.children(authColumn);
    expect(stickyHeader).toBeDefined();
    expect(contentContainer).toBeDefined();

    // Content container height = viewportHeight - frame.y - 44 = 800 - 32 - 44 = 724
    expect(dimLength(harness.mock.getNodeStyle(contentContainer!)?.size?.height)).toBe(
      800 - 32 - MESSAGES_TABS_HEIGHT,
    );

    // Sticky header has palette.bg underlay and centers Tabs at maxWidth 976
    const headerVisualLight = harness.mock.getNodeVisual(stickyHeader!);
    expect(headerVisualLight?.underlay?.[0]).toMatchObject({
      op: 'shape',
      paint: { color: color4f(LIGHT_PALETTE.bg) },
    });
    const tabListNodes = harness.findA11yNodes((s) => s.role === A11yRole.TabList);
    expect(tabListNodes).toHaveLength(1);
    const tabListStyle = harness.mock.getNodeStyle(tabListNodes[0]!);
    expect(dimLength(tabListStyle?.size?.width)).toBe(MESSAGES_MAX_WIDTH);
    expect(dimLength(tabListStyle?.size?.height)).toBe(MESSAGES_TABS_HEIGHT);

    // Verify 4 tabs & red dot badges ONLY on non-active tabs with count > 0 ('@我的', '系统通知')
    const tabNodes = harness.findA11yNodes((s) => s.role === A11yRole.Tab);
    expect(tabNodes).toHaveLength(4);
    const hasDotBadge = (tabNode: NodeHandle): boolean =>
      harness.walkSubtree(tabNode).some((n) => {
        const st = harness.mock.getNodeStyle(n);
        const vis = harness.mock.getNodeVisual(n);
        return (
          dimLength(st?.size?.width) === 8 &&
          dimLength(st?.size?.height) === 8 &&
          vis?.underlay?.some(
            (op) =>
              op.op === 'shape' &&
              'color' in op.paint &&
              JSON.stringify(op.paint.color) === JSON.stringify(color4f(LIGHT_PALETTE.danger)),
          )
        );
      });

    const tabByLabel = (label: string) =>
      harness.findA11yNodes((s) => s.role === A11yRole.Tab && s.label === label)[0]!;

    expect(hasDotBadge(tabByLabel('回复我的'))).toBeFalse(); // active tab suppresses dot
    expect(hasDotBadge(tabByLabel('@我的'))).toBeTrue();
    expect(hasDotBadge(tabByLabel('收到的赞'))).toBeFalse();
    expect(hasDotBadge(tabByLabel('系统通知'))).toBeTrue();

    // Clicking active tab emits nothing; clicking non-active tab emits replace
    harness.interactions.dispatchClick(tabByLabel('回复我的'));
    expect(intents).toEqual([]);
    harness.interactions.dispatchClick(tabByLabel('@我的'));
    expect(intents).toEqual([{ kind: 'replace', route: 'messages', params: { tab: 'at' } }]);

    // Host syncs new tab with reducedMotion = false -> fade dips 0.45 -> 1.0 & indicator animates
    const measuredTab = tabByLabel('@我的');
    const layout = harness.mock.core.engine.layout.bind(harness.mock.core.engine);
    harness.mock.core.engine.layout = (n) => ({ ...layout(n), x: n === measuredTab ? 108 : 0 });
    syncObservedLayouts(1, true);
    harness.fadeEvents.length = 0;
    harness.rectEvents.length = 0;
    store.sync(
      makeProjection({
        authenticated: true,
        tab: 'at',
        counts: { reply: 3, at: 2, like: 0, system: 4 },
        loading: false,
        items: [],
      }),
    );
    flushAll();

    expect(harness.fadeEvents).toContainEqual(
      expect.objectContaining({ kind: 'snap', value: 0.45 }),
    );
    expect(harness.fadeEvents).toContainEqual(
      expect.objectContaining({ kind: 'target', value: 1.0 }),
    );
    expect(harness.rectEvents.some((e) => e.kind === 'target')).toBeTrue();

    // Now '回复我的' shows red dot and '@我的' hides red dot
    expect(hasDotBadge(tabByLabel('回复我的'))).toBeTrue();
    expect(hasDotBadge(tabByLabel('@我的'))).toBeFalse();

    // Enable reducedMotion -> tab switch snaps straight to 1.0 and snaps elastic indicator
    reduced(true);
    flushAll();
    harness.fadeEvents.length = 0;
    harness.rectEvents.length = 0;
    store.sync(
      makeProjection({
        authenticated: true,
        tab: 'system',
        counts: { reply: 3, at: 2, like: 0, system: 4 },
        loading: false,
        items: [],
      }),
    );
    flushAll();

    expect(harness.fadeEvents.some((e) => e.value === 0.45)).toBeFalse();
    expect(harness.fadeEvents.some((e) => e.kind === 'snap' && e.value === 1.0)).toBeTrue();
    expect(harness.rectEvents.some((e) => e.kind === 'snap')).toBeTrue();
    expect(harness.rectEvents.some((e) => e.kind === 'target')).toBeFalse();

    // Dark theme switches sticky header background to DARK_PALETTE.bg
    dark(true);
    flushAll();
    expect(harness.mock.getNodeVisual(stickyHeader!)?.underlay?.[0]).toMatchObject({
      op: 'shape',
      paint: { color: color4f(DARK_PALETTE.bg) },
    });
  });

  test('renders unsupported notice banner locally on unsupported body click and dismisses it without Rust round-trips', () => {
    const harness = setupHarness(760, 800);
    activeHarness = harness;

    const width = signal(760);
    const height = signal(800);
    const viewportHeight = signal(800);
    const frame = signal<PageFrame>(makeFrame(760, 800));
    const dark = signal(false);
    const reduced = signal(false);

    const intents: UiIntent[] = [];
    const store = createMessagesStore(
      (intent) => intents.push(intent),
      makeProjection({
        authenticated: true,
        tab: 'reply',
        items: [makeMessageItem({ index: 0, actorName: '不支持消息', bodyAction: 'unsupported' })],
      }),
    );

    activeApp = mountLimApp(
      (scope) =>
        MessagesView(scope, {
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

    // Initially hidden until user clicks an unsupported item body
    expect(harness.findA11yNodes((s) => s.label === MESSAGES_NOTICE_TEXT)).toHaveLength(0);
    const bodyBtn = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '不支持消息',
    )[0]!;
    expect(harness.interactions.dispatchClick(bodyBtn)).toBeTrue();
    flushAll();
    expect(intents).toEqual([]);

    // Notice copy and close button (>= 44x44 hit target) present
    expect(harness.findA11yNodes((s) => s.label === MESSAGES_NOTICE_TEXT)).toHaveLength(1);
    const closeBtns = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '关闭提示',
    );
    expect(closeBtns).toHaveLength(1);
    const closeStyle = harness.mock.getNodeStyle(closeBtns[0]!);
    expect(dimLength(closeStyle?.minSize?.width)).toBeGreaterThanOrEqual(44);
    expect(dimLength(closeStyle?.minSize?.height)).toBeGreaterThanOrEqual(44);

    // Click close -> clears notice locally with ZERO Rust intents
    expect(harness.interactions.dispatchClick(closeBtns[0]!)).toBeTrue();
    flushAll();
    expect(intents).toEqual([]);
    expect(harness.findA11yNodes((s) => s.label === MESSAGES_NOTICE_TEXT)).toHaveLength(0);
    expect(
      harness.findA11yNodes((s) => s.role === A11yRole.Button && s.label === '关闭提示'),
    ).toHaveLength(0);
  });

  test('renders 5-row skeleton (with/without avatar) and channel-specific empty states', () => {
    const harness = setupHarness(390, 844);
    activeHarness = harness;

    const width = signal(390);
    const height = signal(844);
    const viewportHeight = signal(844);
    const frame = signal<PageFrame>(makeFrame(390, 844));
    const dark = signal(false);
    const reduced = signal(false);

    const store = createMessagesStore(
      () => {},
      makeProjection({
        authenticated: true,
        tab: 'reply',
        loading: true,
        items: [],
      }),
    );

    activeApp = mountLimApp(
      (scope) =>
        MessagesView(scope, {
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

    const rrectRadius = (shape: unknown): number | undefined => {
      if (!shape || typeof shape !== 'object') return undefined;
      const rec = shape as {
        readonly kind?: string;
        readonly radius?: number;
        readonly rx?: number;
      };
      if (rec.kind !== 'RRect') return undefined;
      return rec.radius ?? rec.rx;
    };

    const countCircularSkeletons = (size: number): number =>
      harness.walkSubtree(harness.root).filter((n) => {
        const st = harness.mock.getNodeStyle(n);
        const vis = harness.mock.getNodeVisual(n);
        return (
          dimLength(st?.size?.width) === size &&
          dimLength(st?.size?.height) === size &&
          rrectRadius(vis?.shape) === size * 0.5
        );
      }).length;

    const countTextSkeletonBars = (): number =>
      harness.walkSubtree(harness.root).filter((n) => {
        const st = harness.mock.getNodeStyle(n);
        const h = dimLength(st?.size?.height);
        const vis = harness.mock.getNodeVisual(n);
        return (h === 14 || h === 13) && rrectRadius(vis?.shape) === 6;
      }).length;

    const countDividers = (): number =>
      harness.walkSubtree(harness.root).filter((n) => {
        const st = harness.mock.getNodeStyle(n);
        return dimLength(st?.size?.height) === 1;
      }).length;

    // Non-system mobile skeleton: 5 circular 40dp avatars + 15 text bars + 4 dividers
    expect(countCircularSkeletons(40)).toBe(MESSAGES_SKELETON_COUNT);
    expect(countTextSkeletonBars()).toBe(MESSAGES_SKELETON_COUNT * 3);
    expect(countDividers()).toBe(MESSAGES_SKELETON_COUNT - 1);

    // Desktop width > 600 switches avatar skeleton size to 44dp
    width(1024);
    frame(makeFrame(1024, 844));
    flushAll();
    expect(countCircularSkeletons(44)).toBe(MESSAGES_SKELETON_COUNT);

    // System tab skeleton omits avatar circle, retains 15 text bars + 4 dividers
    store.sync(
      makeProjection({
        authenticated: true,
        tab: 'system',
        loading: true,
        items: [],
      }),
    );
    flushAll();
    expect(countCircularSkeletons(44)).toBe(0);
    expect(countTextSkeletonBars()).toBe(MESSAGES_SKELETON_COUNT * 3);
    expect(countDividers()).toBe(MESSAGES_SKELETON_COUNT - 1);

    // Empty state shows channel-specific empty copy
    store.sync(
      makeProjection({
        authenticated: true,
        tab: 'system',
        loading: false,
        items: [],
      }),
    );
    flushAll();
    expect(
      harness.findA11yNodes((s) => s.role === A11yRole.Heading && s.label === '暂无系统通知'),
    ).toHaveLength(1);

    store.sync(
      makeProjection({
        authenticated: true,
        tab: 'reply',
        loading: false,
        items: [],
      }),
    );
    flushAll();
    expect(
      harness.findA11yNodes((s) => s.role === A11yRole.Heading && s.label === '暂无回复消息'),
    ).toHaveLength(1);
  });

  test('slices large message lists via VirtualList, releases scrolled-out items, and triggers ui.append near end', () => {
    const harness = setupHarness(390, 720);
    activeHarness = harness;

    const width = signal(390);
    const height = signal(720);
    const viewportHeight = signal(720);
    const frame = signal<PageFrame>(makeFrame(390, 720));
    const dark = signal(false);
    const reduced = signal(false);

    const items = Array.from({ length: 60 }, (_, i) =>
      makeMessageItem({
        index: i,
        id: `bulk-${i}`,
        actorName: `用户${i}`,
        content:
          i % 2 === 0
            ? `较长的测试回复正文内容，用于验证变高估算函数第 ${i} 条消息。`
            : `短消息 ${i}`,
        quote: i % 3 === 0 ? `原评论摘录第 ${i} 条` : '',
      }),
    );

    const intents: UiIntent[] = [];
    const store = createMessagesStore(
      (intent) => intents.push(intent),
      makeProjection({
        authenticated: true,
        tab: 'reply',
        hasMore: true,
        appending: false,
        items,
      }),
    );

    let listCtrl: VirtualListController | null = null;
    activeApp = mountLimApp(
      (scope) =>
        MessagesView(scope, {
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
    expect(initialWin.endIndex).toBeLessThan(20);
    expect(initialWin.topSpacer).toBe(0);
    expect(initialWin.bottomSpacer).toBeGreaterThan(0);

    // Only the sliced window is mounted (far fewer than 60 rows!)
    const mountedActorButtons = () =>
      harness.findA11yNodes(
        (s) => s.role === A11yRole.Button && (s.label?.endsWith('个人空间') ?? false),
      );
    expect(mountedActorButtons().length).toBe(initialWin.endIndex - initialWin.startIndex);
    expect(mountedActorButtons().length).toBeLessThan(20);

    // Verify variable height estimator differentiates items with/without quote
    const viewItems = store.items();
    const hWithQuote = estimateMessageRowHeight(viewItems[0]!, 0, 358, 390, false);
    const hWithoutQuote = estimateMessageRowHeight(viewItems[1]!, 1, 358, 390, false);
    expect(hWithQuote).toBeGreaterThan(hWithoutQuote);
    expect(
      estimateMessageRowHeight(
        { ...viewItems[0]!, content: '中😀'.repeat(300) },
        0,
        358,
        390,
        false,
      ),
    ).toBe(hWithQuote);

    // Scroll into the middle via native scroll offset observer -> window slides & topSpacer grows
    const scrollId = listCtrl!.nativeController()!.id!;
    notifyScrollOffsets([[scrollId, 2600]]);
    flushAll();

    const midWin = listCtrl!.window();
    expect(midWin.startIndex).toBeGreaterThan(5);
    expect(midWin.endIndex).toBeLessThan(60);
    expect(midWin.topSpacer).toBeGreaterThan(0);
    expect(mountedActorButtons().length).toBe(midWin.endIndex - midWin.startIndex);
    expect(
      harness.findA11yNodes((s) => s.role === A11yRole.Button && s.label === '用户0 个人空间'),
    ).toHaveLength(0);

    // Scroll near the end -> triggers onEndReached -> ui.append
    const nearEndY = Math.max(
      0,
      midWin.totalHeight - (720 - frame().y - MESSAGES_TABS_HEIGHT) - 80,
    );
    notifyScrollOffsets([[scrollId, nearEndY]]);
    flushAll();
    expect(intents).toEqual([{ kind: 'run', command: 'ui.append' }]);

    // Host marks appending: true -> footer shows '正在加载…'
    store.sync(
      makeProjection({
        authenticated: true,
        tab: 'reply',
        hasMore: true,
        appending: true,
        items,
      }),
    );
    flushAll();
    expect(harness.findA11yNodes((s) => s.label === '正在加载…')).toHaveLength(1);

    // Host marks hasMore: false -> footer shows '已浏览全部消息'
    store.sync(
      makeProjection({
        authenticated: true,
        tab: 'reply',
        hasMore: false,
        appending: false,
        items,
      }),
    );
    flushAll();
    expect(harness.findA11yNodes((s) => s.label === '已浏览全部消息')).toHaveLength(1);
  });

  test('renders non-system & system rows, handles all clicks, optimistic like colors in light/dark, and thumbnail threshold', () => {
    const harness = setupHarness(760, 800);
    activeHarness = harness;

    const width = signal(760);
    const height = signal(800);
    const viewportHeight = signal(800);
    const frame = signal<PageFrame>(makeFrame(760, 800));
    const dark = signal(false);
    const reduced = signal(false);

    const baseItems: readonly MessageItemProjection[] = [
      makeMessageItem({
        index: 0,
        id: 'm-0',
        actorName: '小春',
        summary: '回复了你的评论',
        avatarAsset: 'm:avatar-0',
        thumbAsset: 'm:thumb-0',
        timeMs: Date.now() - 300_000,
        content: '太赞了！',
        quote: '这是一条被引用的原评论',
        controls: makeControls(false),
      }),
      makeSystemItem({
        index: 1,
        id: 's-1',
        title: '系统安全提醒',
        timeMs: Date.now() - 86_400_000,
        content: '您在新设备上登录了账号。',
      }),
    ];

    const intents: UiIntent[] = [];
    const store = createMessagesStore(
      (intent) => intents.push(intent),
      makeProjection({
        authenticated: true,
        tab: 'reply',
        items: baseItems,
      }),
    );

    activeApp = mountLimApp(
      (scope) =>
        MessagesView(scope, {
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

    // Non-system row mounts 1 avatar + 1 thumbnail; system row mounts NEITHER avatar NOR thumbnail!
    const mediaRoles = Array.from(harness.activeMediaBindings.values());
    expect(mediaRoles).toEqual([
      { assetKey: 'm:avatar-0', role: 'avatar' },
      { assetKey: 'm:thumb-0', role: 'thumbnail' },
    ]);

    // System row does NOT mount actor button, cover button, quote text, or controls
    expect(
      harness.findA11yNodes(
        (s) => s.role === A11yRole.Button && s.label === '系统安全提醒 个人空间',
      ),
    ).toHaveLength(0);
    expect(
      harness.findA11yNodes((s) => s.role === A11yRole.Button && s.label === '系统安全提醒 封面'),
    ).toHaveLength(0);
    expect(harness.findA11yNodes((s) => s.label === '系统通知不应渲染引用块')).toHaveLength(0);

    // Click avatar, cover, reply, body (non-system), and body (system)
    const clickButton = (label: string): NodeHandle => {
      const matches = harness.findA11yNodes((s) => s.role === A11yRole.Button && s.label === label);
      expect(matches).toHaveLength(1);
      expect(harness.interactions.dispatchClick(matches[0]!)).toBeTrue();
      return matches[0]!;
    };

    clickButton('小春 个人空间');
    clickButton('小春 封面');
    clickButton('回复');
    clickButton('小春');
    clickButton('系统安全提醒');

    expect(intents).toEqual([
      { kind: 'messageAction', op: 'actor', index: 0 },
      { kind: 'messageAction', op: 'cover', index: 0 },
      { kind: 'messageAction', op: 'control', controlIndex: 1, itemId: 'm-0' },
      { kind: 'messageAction', op: 'body', index: 0 },
      { kind: 'messageAction', op: 'body', index: 1 },
    ]);

    // Optimistic like click: '赞' -> '已赞' + light active color '#bd335d'
    intents.length = 0;
    const likeBtn = clickButton('赞');
    flushAll();
    expect(intents).toEqual([
      { kind: 'messageAction', op: 'control', controlIndex: 0, itemId: 'm-0' },
    ]);
    expect(harness.a11yNodes.get(likeBtn)?.label).toBe('已赞');

    const likeIconColor = (btnNode: NodeHandle): readonly number[] | undefined => {
      for (const n of harness.walkSubtree(btnNode)) {
        const vis = harness.mock.getNodeVisual(n);
        for (const op of vis?.content ?? []) {
          if (op.op === 'picture') {
            const cmds = harness.getPictureCommands(op.handle as PictureHandle);
            const first = cmds?.[0];
            if (first && 'paint' in first && Array.isArray(first.paint.color)) {
              return first.paint.color;
            }
          }
        }
      }
      return undefined;
    };

    expect(likeIconColor(likeBtn)).toEqual(color4f(MESSAGES_LIGHT_LIKE_ACTIVE));

    // Verify quote block renders 2dp left vertical bar in palette.strong and soft quote backdrop
    const hasQuoteAccentBar = (hex: string): boolean =>
      harness.walkSubtree(harness.root).some((n) => {
        const st = harness.mock.getNodeStyle(n);
        const vis = harness.mock.getNodeVisual(n);
        return (
          dimLength(st?.size?.width) === 2 &&
          vis?.content?.some(
            (op) =>
              op.op === 'shape' &&
              'color' in op.paint &&
              JSON.stringify(op.paint.color) === JSON.stringify(color4f(hex)),
          ) === true
        );
      });
    expect(hasQuoteAccentBar(LIGHT_PALETTE.strong)).toBeTrue();

    // Switch to dark theme -> active like highlights with DARK_PALETTE.accent & quote bar updates
    dark(true);
    flushAll();
    expect(likeIconColor(likeBtn)).toEqual(color4f(DARK_PALETTE.accent));
    expect(hasQuoteAccentBar(DARK_PALETTE.strong)).toBeTrue();

    // Host rollback (active: false) reverts label to '赞' and color to DARK_PALETTE.muted
    store.sync(
      makeProjection({
        authenticated: true,
        tab: 'reply',
        items: baseItems,
      }),
    );
    flushAll();
    expect(harness.a11yNodes.get(likeBtn)?.label).toBe('赞');
    expect(likeIconColor(likeBtn)).toEqual(color4f(DARK_PALETTE.muted));

    // Pending state disables control clicks in UI
    intents.length = 0;
    store.sync(
      makeProjection({
        authenticated: true,
        tab: 'reply',
        pending: true,
        items: baseItems,
      }),
    );
    flushAll();
    expect(harness.a11yNodes.get(likeBtn)?.disabled).toBeTrue();
    harness.interactions.dispatchClick(likeBtn);
    expect(intents).toEqual([]);

    // Narrow viewport < 360 hides thumbnail and releases its media binding
    width(340);
    frame(makeFrame(340, 800));
    flushAll();
    expect(
      harness.findA11yNodes((s) => s.role === A11yRole.Button && s.label === '小春 封面'),
    ).toHaveLength(0);
    expect(Array.from(harness.activeMediaBindings.values())).toEqual([
      { assetKey: 'm:avatar-0', role: 'avatar' },
    ]);
  });

  test('mounts via mountMessagesPage, syncs address updates, and leaks zero resources after unmount', () => {
    const harness = setupHarness(1138, 711);
    activeHarness = harness;

    const intents: UiIntent[] = [];
    setTestUiIntentSink((intent) => intents.push(intent));

    const makeAddress = (
      messagesData: MessagesProjection | null,
      overrides: Partial<MessagesPageAddress> = {},
    ): MessagesPageAddress => ({
      w: 1138,
      h: 711,
      viewportHeight: 711,
      dpr: 2,
      top: 0,
      bottom: 0,
      mini: 0,
      route: 'messages',
      params: { tab: messagesData?.tab ?? 'reply' },
      settings: { themeMode: 'light' },
      systemDark: false,
      fullscreen: false,
      reduced: false,
      loading: false,
      failed: false,
      generation: '1',
      snapshot: {
        frame: makeFrame(1138, 711),
        messagesData,
        empty: (messagesData?.items.length ?? 0) === 0,
        hasGrid: false,
        next: messagesData?.hasMore ?? false,
        pending: messagesData?.loading ?? false,
        authenticated: messagesData?.authenticated ?? false,
        userId: messagesData?.authenticated ? '10086' : '0',
      },
      ...overrides,
    });

    const address = signal<MessagesPageAddress>(
      makeAddress(null, {
        inbox: { counts: { reply: 0, at: 1, like: 0, system: 0, total: 1 }, unsupported: false },
      }),
    );
    const dark = signal(false);
    const reduced = signal(false);
    let mountedSync: ((addr: MessagesPageAddress) => void) | null = null;

    activeApp = mountLimApp(
      (scope) => {
        const mounted = mountMessagesPage(scope, {
          address,
          dark,
          reduced,
          interactions: harness.interactions,
          stores: { messages: createMessagesStore(emitUiIntent) },
        });
        mountedSync = mounted.sync;
        return mounted.node;
      },
      { viewport: 1, root: harness.root },
    );
    flushAll();

    // Initially unauthenticated fallback -> Guest Gate
    const loginBtn = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === MESSAGES_GUEST_ACTION,
    )[0]!;
    harness.interactions.dispatchClick(loginBtn);
    expect(intents).toEqual([{ kind: 'go', route: 'login' }]);

    // Sync authenticated messagesData with items
    const loadedAddr = makeAddress(
      makeProjection({
        authenticated: true,
        tab: 'reply',
        counts: { reply: 0, at: 2, like: 1, system: 0 },
        items: [makeMessageItem({ index: 0, actorName: '测试UP' }), makeSystemItem({ index: 1 })],
      }),
    );
    address(loadedAddr);
    mountedSync!(loadedAddr);
    flushAll();

    expect(harness.activeScrolls.size).toBe(1);
    expect(harness.rectTweens.size).toBe(1);
    expect(harness.scalarTweens.size).toBe(1);
    expect(harness.activeMediaBindings.size).toBe(2);

    const actorBtn = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '测试UP 个人空间',
    )[0]!;
    expect(harness.interactions.dispatchClick(actorBtn)).toBeTrue();
    expect(intents[intents.length - 1]).toEqual({ kind: 'messageAction', op: 'actor', index: 0 });

    // Unmount entire page scope -> ZERO resource leaks across nodes, slots, pictures, controllers, a11y, host_io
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
    expect(harness.activeElastics.size).toBe(0);
    expect(harness.scalarTweens.size).toBe(0);
    expect(harness.activeSprings.size).toBe(0);
    expect(harness.activeMediaBindings.size).toBe(0);
    expect(harness.activeCapabilities.size).toBe(0);
    expect(
      Array.from(harness.a11yNodes.values()).filter((spec) => spec.role === A11yRole.Button),
    ).toHaveLength(0);
    expect(
      Array.from(harness.a11yNodes.keys()).filter((node) =>
        harness.mock.core.engine.containsNode(node),
      ),
    ).toHaveLength(0);

    // Stale clicks on previously mounted handles must do nothing
    intents.length = 0;
    expect(harness.interactions.dispatchClick(actorBtn)).toBeFalse();
    expect(intents).toEqual([]);
  });

  test('renders RetryState for initial, refresh, and append LoadFailure, suppresses fake empty/end states, and sets primary scroll', () => {
    const harness = setupHarness(1138, 711);
    activeHarness = harness;

    const intents: UiIntent[] = [];
    setTestUiIntentSink((intent) => intents.push(intent));

    const makeAddress = (
      messagesData: MessagesProjection,
      loadFailure: MessagesPageAddress['loadFailure'] = null,
    ): MessagesPageAddress => ({
      w: 1138,
      h: 711,
      viewportHeight: 711,
      dpr: 2,
      top: 0,
      bottom: 0,
      mini: 0,
      route: 'messages',
      params: { tab: messagesData.tab },
      settings: { themeMode: 'light' },
      systemDark: false,
      fullscreen: false,
      reduced: false,
      loading: messagesData.loading,
      failed: loadFailure !== null && loadFailure !== undefined,
      loadFailure,
      generation: '1',
      snapshot: {
        frame: makeFrame(1138, 711),
        messagesData,
        empty: messagesData.items.length === 0,
        hasGrid: false,
        next: messagesData.hasMore,
        pending: messagesData.loading,
        authenticated: messagesData.authenticated,
        userId: '10086',
      },
    });

    // 1. Initial load failure: shows RetryState, suppresses EmptyState, click emits retry('initial')
    const initialAddr = makeAddress(
      makeProjection({ authenticated: true, tab: 'reply', loading: false, items: [] }),
      { phase: 'initial', message: '消息加载超时', retryable: true },
    );
    const address = signal<MessagesPageAddress>(initialAddr);
    const dark = signal(false);
    const reduced = signal(false);
    let mountedSync: ((addr: MessagesPageAddress) => void) | null = null;

    activeApp = mountLimApp(
      (scope) => {
        const mounted = mountMessagesPage(scope, {
          address,
          dark,
          reduced,
          interactions: harness.interactions,
          stores: { messages: createMessagesStore(emitUiIntent) },
        });
        mountedSync = mounted.sync;
        return mounted.node;
      },
      { viewport: 1, root: harness.root },
    );
    flushAll();

    expect(
      harness.findA11yNodes((s) => s.role === A11yRole.Heading && s.label === '加载失败'),
    ).toHaveLength(1);
    expect(harness.findA11yNodes((s) => s.label === '消息加载超时')).toHaveLength(1);
    // Fake EmptyState must be suppressed!
    expect(harness.findA11yNodes((s) => s.label === '暂无回复消息')).toHaveLength(0);

    const initialRetryBtn = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '重试',
    )[0]!;
    expect(harness.interactions.dispatchClick(initialRetryBtn)).toBeTrue();
    expect(intents).toEqual([{ kind: 'retry', phase: 'initial' }]);
    intents.length = 0;

    // 2. Refresh failure with loaded items: shows top banner, keeps items, marks VirtualList primary
    const refreshAddr = makeAddress(
      makeProjection({
        authenticated: true,
        tab: 'reply',
        hasMore: true,
        items: [makeMessageItem({ index: 0, actorName: '已加载消息' })],
      }),
      { phase: 'refresh', message: '刷新消息失败', retryable: true },
    );
    address(refreshAddr);
    mountedSync!(refreshAddr);
    flushAll();

    expect(harness.activeScrolls.size).toBe(1);
    expect(getPrimaryScrollId()).toBe(Array.from(harness.activeScrolls)[0]!);
    expect(
      harness.findA11yNodes((s) => s.role === A11yRole.Heading && s.label === '刷新失败'),
    ).toHaveLength(1);
    expect(harness.findA11yNodes((s) => s.label === '刷新消息失败')).toHaveLength(1);
    expect(
      harness.findA11yNodes((s) => s.role === A11yRole.Button && s.label === '已加载消息'),
    ).toHaveLength(1);

    const refreshRetryBtn = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '重试',
    )[0]!;
    expect(harness.interactions.dispatchClick(refreshRetryBtn)).toBeTrue();
    expect(intents).toEqual([{ kind: 'retry', phase: 'refresh' }]);
    intents.length = 0;

    // 3. Append failure: shows footer RetryState bar, suppresses '已浏览全部消息', click emits retry('append')
    const appendAddr = makeAddress(
      makeProjection({
        authenticated: true,
        tab: 'reply',
        hasMore: false,
        appending: false,
        items: [makeMessageItem({ index: 0, actorName: '已加载消息' })],
      }),
      { phase: 'append', message: '加载更多消息失败', retryable: true },
    );
    address(appendAddr);
    mountedSync!(appendAddr);
    flushAll();

    expect(
      harness.findA11yNodes((s) => s.role === A11yRole.Heading && s.label === '加载更多失败'),
    ).toHaveLength(1);
    expect(harness.findA11yNodes((s) => s.label === '加载更多消息失败')).toHaveLength(1);
    expect(harness.findA11yNodes((s) => s.label === '已浏览全部消息')).toHaveLength(0);

    const appendRetryBtn = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '重试',
    )[0]!;
    expect(harness.interactions.dispatchClick(appendRetryBtn)).toBeTrue();
    expect(intents).toEqual([{ kind: 'retry', phase: 'append' }]);

    // Unmount clears primary scroll and leaks zero resources
    activeApp.unmount();
    activeApp = null;
    flushAll();
    expect(getPrimaryScrollId()).toBeNull();
    expect(harness.mock.liveNodeCount()).toBe(1);
    expect(harness.mock.core.engine.slotCount()).toBe(0);
    expect(harness.activeScrolls.size).toBe(0);
  });
});
