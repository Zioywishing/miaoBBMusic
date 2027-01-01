import { afterEach, describe, expect, test } from 'bun:test';
import {
  flushAll,
  flushDeferredDisposals,
  mountLimApp,
  signal,
  type MountedLimApp,
} from '@lim/signals-runtime';
import type {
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
import type { FollowGroupItem, GroupsProjection } from '../../contracts/groups';
import type { LoadFailure } from '../../contracts/loadFailure';
import type { PageFrame } from '../../contracts/page';
import type { SpaceRelationUser } from '../../contracts/space';
import type { LimMediaImageGlobal, MediaImageBindOptions } from '../../native/mediaImage';
import { resetMockTweens, type LimMotionGlobal } from '../../native/motion';
import {
  clearPrimaryScrolls,
  clearScrollOffsetObservers,
  getPrimaryScrollId,
  type LimScrollGlobal,
} from '../../native/scroll';
import { UI_INTENT_LIMITS, setTestUiIntentSink, type UiIntent } from '../../native/uiIntents';
import { createGroupsStore, validateGroupTagName } from '../../stores/groups';
import { createTsOverlayStore } from '../../stores/overlay';
import { edgeMargin } from '../../theme/tokens';
import { GroupsView, mountGroupsPage, readGroupsFrame, type GroupsPageAddress } from './view';

interface TestGlobals {
  __lim_core?: LimCoreGlobal | undefined;
  __lim_host_io?: LimHostIoGlobal | undefined;
  __lim_a11y?: LimA11yGlobal | undefined;
  __lim_scroll?: LimScrollGlobal | undefined;
  __lim_motion?: LimMotionGlobal | undefined;
  __lim_media_image?: LimMediaImageGlobal | undefined;
}

const g = globalThis as unknown as TestGlobals;

function makeFrame(width: number, height: number): PageFrame {
  const margin = edgeMargin(width);
  const top = 56;
  const bottom = width <= 750 ? 24 : 0;
  return {
    x: margin,
    y: top,
    width: Math.max(1, width - margin * 2),
    height: Math.max(1, height - top - bottom),
    top,
    bottom,
  };
}

const SAMPLE_TAGS: readonly FollowGroupItem[] = [
  { tagId: '-10', name: '特别关注', count: 2, tip: '动态优先提醒' },
  { tagId: '0', name: '默认分组', count: 12, tip: '' },
  { tagId: '101', name: '音乐精选', count: 5, tip: '常听歌单' },
];

const SAMPLE_MEMBERS: readonly SpaceRelationUser[] = [
  {
    mid: '10001',
    name: '音乐台',
    sign: '每日音乐现场',
    avatarAsset: 'm:avatar-10001',
    following: true,
    mutual: true,
    isSelf: false,
  },
  {
    mid: '10002',
    name: '吉他手',
    sign: '指弹翻奏',
    avatarAsset: 'm:avatar-10002',
    following: true,
    mutual: false,
    isSelf: false,
  },
];

function makeProjection(overrides: Partial<GroupsProjection> = {}): GroupsProjection {
  return {
    frame: makeFrame(1024, 800),
    authenticated: true,
    mode: 'list',
    targetMid: '',
    targetName: '',
    matchingGroup: false,
    tagId: '',
    groupName: '',
    total: 0,
    tags: SAMPLE_TAGS,
    storedTagIds: [],
    members: [],
    loading: false,
    pending: false,
    appending: false,
    hasMore: false,
    issues: [],
    ...overrides,
  };
}

interface TestHarness {
  readonly mock: ReturnType<typeof createStrictMockLimCore>;
  readonly root: NodeHandle;
  readonly interactions: InteractionRegistry;
  readonly a11yNodes: Map<NodeHandle, LimA11yNodeSpec>;
  readonly activeScrolls: Set<number>;
  readonly activeSprings: Set<number>;
  readonly activeElastics: Set<number>;
  readonly activeMediaBindings: Map<
    number,
    { readonly node: NodeHandle; readonly assetKey: string }
  >;
  findA11yNodes(predicate: (spec: LimA11yNodeSpec) => boolean): NodeHandle[];
  clickNode(node: NodeHandle): void;
  cleanup(): void;
}

function setupHarness(width = 1024, height = 800): TestHarness {
  const mock = createStrictMockLimCore();
  g.__lim_core = mock.core;
  const root = mock.core.engine.createViewport(1, { width, height }, 2);

  const a11yNodes = new Map<NodeHandle, LimA11yNodeSpec>();
  const activeScrolls = new Set<number>();
  const activeSprings = new Set<number>();
  const activeElastics = new Set<number>();
  const activeMediaBindings = new Map<
    number,
    {
      readonly node: NodeHandle;
      readonly assetKey: string;
      readonly opts?: MediaImageBindOptions | undefined;
    }
  >();
  const scrollOffsets = new Map<number, readonly [number, number]>();
  const springSlots = new Map<number, SlotHandle<'scalar'>>();
  const elasticSlots = new Map<number, SlotHandle<'matrix'>>();

  let nextScrollId = 1;
  let nextSpringId = 1;
  let nextElasticId = 1;
  let nextMediaId = 1;

  g.__lim_host_io = {
    setNodeCapabilities() {},
    clearNodeCapabilities() {},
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

  g.__lim_motion = {
    createSpring(slot, params) {
      const id = nextSpringId++;
      activeSprings.add(id);
      springSlots.set(id, slot);
      mock.core.engine.setSlot(slot, params.initial ?? 0);
      return id;
    },
    setSpringTarget(id, target) {
      const slot = springSlots.get(id);
      if (slot) mock.core.engine.setSlot(slot, target);
    },
    snapSpring(id, value) {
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
    createElastic(matrixSlot) {
      const id = nextElasticId++;
      activeElastics.add(id);
      elasticSlots.set(id, matrixSlot);
      mock.core.engine.setSlot(matrixSlot, [1, 0, 0, 0, 1, 0, 0, 0, 1] as Matrix3);
      return id;
    },
    setElasticTarget(id, sx, sy, tx, ty) {
      const slot = elasticSlots.get(id);
      if (slot) mock.core.engine.setSlot(slot, [sx, 0, tx, 0, sy, ty, 0, 0, 1] as Matrix3);
    },
    snapElastic(id, sx, sy, tx, ty) {
      const slot = elasticSlots.get(id);
      if (slot) mock.core.engine.setSlot(slot, [sx, 0, tx, 0, sy, ty, 0, 0, 1] as Matrix3);
    },
    impulseElastic() {},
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
    bind(node, assetKey, _role, _imageSlot, _alphaSlot, opts) {
      const id = nextMediaId++;
      activeMediaBindings.set(id, { node, assetKey, opts });
      const picture = mock.core.skia.recordPicture([]) as unknown as ReactivePictureHandle;
      return { id, picture };
    },
    update(id, assetKey, _role, opts) {
      const existing = activeMediaBindings.get(id);
      if (!existing) return false;
      activeMediaBindings.set(id, { node: existing.node, assetKey, opts });
      return true;
    },
    unbind(id) {
      return activeMediaBindings.delete(id);
    },
  };

  const interactions = new InteractionRegistry();

  function findA11yNodes(predicate: (spec: LimA11yNodeSpec) => boolean): NodeHandle[] {
    const out: NodeHandle[] = [];
    for (const [node, spec] of a11yNodes.entries()) {
      if (!mock.core.engine.containsNode(node)) continue;
      if (predicate(spec)) out.push(node);
    }
    return out;
  }

  function clickNode(node: NodeHandle): void {
    interactions.dispatchClick(node);
    flushAll();
  }

  function cleanup(): void {
    resetA11yRegistry();
    clearPrimaryScrolls();
    clearScrollOffsetObservers();
    resetMockTweens();
    setTestUiIntentSink(null);
    g.__lim_core = undefined;
    g.__lim_host_io = undefined;
    g.__lim_a11y = undefined;
    g.__lim_scroll = undefined;
    g.__lim_motion = undefined;
    g.__lim_media_image = undefined;
  }

  return {
    mock,
    root,
    interactions,
    a11yNodes,
    activeScrolls,
    activeSprings,
    activeElastics,
    activeMediaBindings,
    findA11yNodes,
    clickNode,
    cleanup,
  };
}

let activeApp: MountedLimApp | null = null;
let activeHarness: TestHarness | null = null;

afterEach(() => {
  if (activeApp !== null) {
    activeApp.unmount();
    flushAll();
    flushDeferredDisposals();
    activeApp = null;
  }
  if (activeHarness !== null) {
    activeHarness.cleanup();
    activeHarness = null;
  }
});

describe('GroupsStore', () => {
  test('validates tag name length against UI_INTENT_LIMITS.tagName and protects system tags', () => {
    const intents: UiIntent[] = [];
    const overlay = createTsOverlayStore((i) => intents.push(i));
    const store = createGroupsStore({
      emitIntent: (i) => intents.push(i),
      overlay,
    });

    expect(validateGroupTagName('   ')).not.toBeNull();
    expect(validateGroupTagName('a'.repeat(UI_INTENT_LIMITS.tagName))).toBeNull();
    expect(validateGroupTagName('a'.repeat(UI_INTENT_LIMITS.tagName + 1))).not.toBeNull();

    // Create group uses overlay.openInput with maxLength=64.
    store.promptCreateGroup();
    const createModal = overlay.active();
    expect(createModal?.kind).toBe('input');
    if (createModal?.kind === 'input') {
      expect(createModal.maxLength).toBe(UI_INTENT_LIMITS.tagName);
    }
    expect(overlay.submitInput('')).not.toBeNull();
    expect(overlay.submitInput('x'.repeat(UI_INTENT_LIMITS.tagName + 1))).not.toBeNull();
    intents.length = 0;
    expect(overlay.submitInput('  摇滚现场  ')).toBeNull();
    expect(intents).toEqual([{ kind: 'groupsAction', op: 'createGroup', name: '摇滚现场' }]);

    // System tags (<= 0) cannot be renamed or deleted.
    store.promptRenameGroup('-10', '特别关注');
    expect(overlay.isOpen()).toBe(false);
    store.promptRenameGroup('0', '默认分组');
    expect(overlay.isOpen()).toBe(false);
    store.confirmDeleteGroup('-10', '特别关注');
    expect(overlay.isOpen()).toBe(false);

    // Custom tag rename & danger delete confirm work as expected.
    store.promptRenameGroup('101', '音乐精选');
    expect(overlay.activeKind()).toBe('input');
    intents.length = 0;
    expect(overlay.submitInput('  古典精选  ')).toBeNull();
    expect(intents).toEqual([
      { kind: 'groupsAction', op: 'renameGroup', tagId: '101', name: '古典精选' },
    ]);

    store.confirmDeleteGroup('101', '古典精选');
    const confirmModal = overlay.active();
    expect(confirmModal?.kind).toBe('confirm');
    if (confirmModal?.kind === 'confirm') {
      expect(confirmModal.danger).toBe(true);
    }
    intents.length = 0;
    overlay.confirmActive();
    expect(intents).toEqual([{ kind: 'groupsAction', op: 'deleteGroup', tagId: '101' }]);
  });

  test('manages exclusive default-group draft state and resets on target change', () => {
    const intents: UiIntent[] = [];
    const overlay = createTsOverlayStore((i) => intents.push(i));
    const store = createGroupsStore({
      emitIntent: (i) => intents.push(i),
      overlay,
    });

    store.sync(
      makeProjection({
        mode: 'assignment',
        targetMid: '10001',
        targetName: '音乐台',
        matchingGroup: true,
        storedTagIds: ['-10', '101'],
      }),
    );
    expect(store.selectedTagIds()).toEqual(['-10', '101']);
    expect(store.dirty()).toBe(false);

    // Unknown tag ID is ignored.
    store.toggleAssignTag('404');
    expect(store.dirty()).toBe(false);

    // Toggling off '101' marks dirty and submits ['-10'].
    store.toggleAssignTag('101');
    expect(store.selectedTagIds()).toEqual(['-10']);
    expect(store.dirty()).toBe(true);
    intents.length = 0;
    store.submitAssignTags();
    expect(intents).toEqual([
      { kind: 'groupsAction', op: 'setUserTags', fid: '10001', tagIds: ['-10'] },
    ]);

    // Toggling default group '0' clears all other groups exclusively.
    store.toggleAssignTag('0');
    expect(store.selectedTagIds()).toEqual(['0']);
    expect(store.dirty()).toBe(true);
    intents.length = 0;
    store.submitAssignTags();
    expect(intents).toEqual([
      { kind: 'groupsAction', op: 'setUserTags', fid: '10001', tagIds: ['0'] },
    ]);

    // Resetting draft restores stored tags and clears dirty flag.
    store.resetAssignDraft();
    expect(store.selectedTagIds()).toEqual(['-10', '101']);
    expect(store.dirty()).toBe(false);

    // Re-syncing identical target preserves draft; switching target resets draft.
    store.toggleAssignTag('101');
    expect(store.dirty()).toBe(true);
    store.sync(
      makeProjection({
        mode: 'assignment',
        targetMid: '10001',
        targetName: '音乐台',
        matchingGroup: true,
        storedTagIds: ['-10', '101'],
      }),
    );
    expect(store.dirty()).toBe(true);

    store.sync(
      makeProjection({
        mode: 'assignment',
        targetMid: '10002',
        targetName: '吉他手',
        matchingGroup: true,
        storedTagIds: [],
      }),
    );
    expect(store.dirty()).toBe(false);
    expect(store.selectedTagIds()).toEqual(['0']);
  });
});

describe('GroupsView & mountGroupsPage', () => {
  test('renders list, members, and assignment modes with primaryScroll and clean unmount', () => {
    const h = setupHarness(1024, 800);
    activeHarness = h;
    const intents: UiIntent[] = [];
    const overlay = createTsOverlayStore((i) => intents.push(i));
    const store = createGroupsStore({
      emitIntent: (i) => intents.push(i),
      overlay,
    });

    const addressSig = signal<GroupsPageAddress>({
      route: 'groups',
      w: 1024,
      h: 800,
      viewportHeight: 800,
      dpr: 2,
      top: 56,
      bottom: 0,
      mini: 0,
      params: {},
      settings: null,
      systemDark: false,
      fullscreen: false,
      reduced: false,
      loading: false,
      failed: false,
      generation: '1',
      snapshot: {
        empty: false,
        hasGrid: false,
        next: false,
        pending: false,
        authenticated: true,
        userId: '42',
        frame: makeFrame(1024, 800),
        groupsData: makeProjection({ mode: 'list' }),
      },
    });

    let mountedPage: ReturnType<typeof mountGroupsPage> | null = null;
    activeApp = mountLimApp(
      (scope) => {
        mountedPage = mountGroupsPage(scope, {
          address: addressSig,
          dark: () => false,
          reduced: () => false,
          interactions: h.interactions,
          stores: { groups: store, overlay },
        });
        return mountedPage.node;
      },
      { viewport: 1, root: h.root },
    );
    flushAll();

    // 1. List mode: primaryScroll registered; only custom tag exposes rename/delete (>= 44 dp hit height).
    expect(getPrimaryScrollId()).not.toBeNull();
    const renameNodes = h.findA11yNodes((s) => s.role === A11yRole.Button && s.label === '重命名');
    const deleteNodes = h.findA11yNodes((s) => s.role === A11yRole.Button && s.label === '删除');
    expect(renameNodes.length).toBe(1);
    expect(deleteNodes.length).toBe(1);
    const renameMinH = (
      h.mock.getNodeStyle(renameNodes[0]!)?.minSize?.height as
        | { readonly tag?: string; readonly value?: number }
        | undefined
    )?.value;
    const deleteMinH = (
      h.mock.getNodeStyle(deleteNodes[0]!)?.minSize?.height as
        | { readonly tag?: string; readonly value?: number }
        | undefined
    )?.value;
    expect(renameMinH).toBeGreaterThanOrEqual(44);
    expect(deleteMinH).toBeGreaterThanOrEqual(44);

    const specialRow = h.findA11yNodes((s) => s.role === A11yRole.Button && s.label === '特别关注');
    expect(specialRow.length).toBe(1);
    intents.length = 0;
    h.clickNode(specialRow[0]!);
    expect(intents).toEqual([{ kind: 'groupsAction', op: 'openGroup', tagId: '-10' }]);

    // 2. Members mode: mounts VirtualList + UserListRow + primaryScroll.
    const membersAddr: GroupsPageAddress = {
      ...addressSig(),
      params: { tagId: -10 },
      snapshot: {
        ...addressSig().snapshot!,
        next: true,
        groupsData: makeProjection({
          mode: 'members',
          tagId: '-10',
          groupName: '特别关注',
          total: 20,
          members: SAMPLE_MEMBERS,
          hasMore: true,
        }),
      },
    };
    addressSig(membersAddr);
    mountedPage!.sync(membersAddr);
    flushAll();
    expect(getPrimaryScrollId()).not.toBeNull();

    const userRows = h.findA11yNodes((s) => s.role === A11yRole.Button && s.label === '音乐台');
    expect(userRows.length).toBe(1);
    intents.length = 0;
    h.clickNode(userRows[0]!);
    expect(intents).toEqual([{ kind: 'groupsAction', op: 'openUser', mid: '10001' }]);

    const assignBtns = h.findA11yNodes((s) => s.role === A11yRole.Button && s.label === '设置分组');
    expect(assignBtns.length).toBe(2);
    intents.length = 0;
    h.clickNode(assignBtns[0]!);
    expect(intents).toEqual([{ kind: 'groupsAction', op: 'openAssign', mid: '10001' }]);

    const moreBtns = h.findA11yNodes((s) => s.role === A11yRole.Button && s.label === '加载更多');
    expect(moreBtns.length).toBe(1);
    intents.length = 0;
    h.clickNode(moreBtns[0]!);
    expect(intents).toEqual([{ kind: 'groupsAction', op: 'loadMore' }]);

    // 3. Assignment mode: mismatched group hides switches; matching group toggles & saves.
    const mismatchAddr: GroupsPageAddress = {
      ...addressSig(),
      params: { mid: '10001' },
      snapshot: {
        ...addressSig().snapshot!,
        groupsData: makeProjection({
          mode: 'assignment',
          targetMid: '10001',
          targetName: '音乐台',
          matchingGroup: false,
          storedTagIds: ['101'],
        }),
      },
    };
    addressSig(mismatchAddr);
    mountedPage!.sync(mismatchAddr);
    flushAll();
    expect(h.findA11yNodes((s) => s.role === A11yRole.Switch).length).toBe(0);

    const assignAddr: GroupsPageAddress = {
      ...addressSig(),
      params: { mid: '10001' },
      snapshot: {
        ...addressSig().snapshot!,
        groupsData: makeProjection({
          mode: 'assignment',
          targetMid: '10001',
          targetName: '音乐台',
          matchingGroup: true,
          storedTagIds: ['101'],
        }),
      },
    };
    addressSig(assignAddr);
    mountedPage!.sync(assignAddr);
    flushAll();
    expect(getPrimaryScrollId()).not.toBeNull();
    expect(h.findA11yNodes((s) => s.role === A11yRole.Button && s.label === '完成').length).toBe(1);

    const specialSwitch = h.findA11yNodes(
      (s) => s.role === A11yRole.Switch && s.label === '特别关注',
    );
    expect(specialSwitch.length).toBeGreaterThanOrEqual(1);
    h.clickNode(specialSwitch[0]!);
    expect(store.dirty()).toBe(true);

    const saveBtns = h.findA11yNodes((s) => s.role === A11yRole.Button && s.label === '保存');
    expect(saveBtns.length).toBe(1);
    intents.length = 0;
    h.clickNode(saveBtns[0]!);
    expect(intents).toEqual([
      { kind: 'groupsAction', op: 'setUserTags', fid: '10001', tagIds: ['-10', '101'] },
    ]);

    const cancelBtns = h.findA11yNodes((s) => s.role === A11yRole.Button && s.label === '取消');
    expect(cancelBtns.length).toBe(1);
    h.clickNode(cancelBtns[0]!);
    expect(store.dirty()).toBe(false);

    // Unmount cleanly releases every native resource.
    activeApp.unmount();
    activeApp = null;
    flushAll();
    flushDeferredDisposals();
    expect(h.activeScrolls.size).toBe(0);
    expect(h.activeSprings.size).toBe(0);
    expect(h.activeElastics.size).toBe(0);
    expect(h.activeMediaBindings.size).toBe(0);
    expect(getPrimaryScrollId()).toBeNull();
  });

  test('renders RetryState on load failure and login gate when unauthenticated', () => {
    const h = setupHarness(390, 844);
    activeHarness = h;
    const intents: UiIntent[] = [];
    const overlay = createTsOverlayStore((i) => intents.push(i));
    const store = createGroupsStore({
      emitIntent: (i) => intents.push(i),
      overlay,
    });

    const initialErr: LoadFailure = {
      phase: 'initial',
      message: '请求失败',
      retryable: true,
    };
    store.sync(makeProjection({ tags: [], loading: false }), initialErr);

    activeApp = mountLimApp(
      (scope) =>
        GroupsView(scope, {
          width: () => 390,
          height: () => 844,
          viewportHeight: () => 844,
          frame: () => makeFrame(390, 844),
          dark: () => false,
          reduced: () => true,
          store,
          interactions: h.interactions,
        }),
      { viewport: 1, root: h.root },
    );
    flushAll();

    const retryBtns = h.findA11yNodes((s) => s.role === A11yRole.Button && s.label === '重试');
    expect(retryBtns.length).toBe(1);
    intents.length = 0;
    h.clickNode(retryBtns[0]!);
    expect(intents).toEqual([{ kind: 'retry', phase: 'initial' }]);

    store.sync(makeProjection({ authenticated: false, tags: [], members: [] }), null);
    flushAll();
    const loginBtns = h.findA11yNodes((s) => s.role === A11yRole.Button && s.label === '去登录');
    expect(loginBtns.length).toBe(1);
    intents.length = 0;
    h.clickNode(loginBtns[0]!);
    expect(intents).toEqual([{ kind: 'groupsAction', op: 'goLogin' }]);
  });

  test('stage3b: readGroupsFrame consumes unified safeInsets and members mode uses single grouped card', () => {
    const h = setupHarness(1024, 800);
    activeHarness = h;
    const intents: UiIntent[] = [];
    const overlay = createTsOverlayStore((i) => intents.push(i));
    const store = createGroupsStore({
      emitIntent: (i) => intents.push(i),
      overlay,
    });

    const address: GroupsPageAddress = {
      route: 'groups',
      w: 1024,
      h: 800,
      viewportHeight: 800,
      dpr: 2,
      top: 0,
      bottom: 0,
      mini: 0,
      safeInsets: { top: 24, right: 16, bottom: 20, left: 16 },
      coarse: true,
      params: { tagId: -10 },
      settings: null,
      systemDark: false,
      fullscreen: false,
      reduced: true,
      loading: false,
      failed: false,
      generation: '2',
      snapshot: {
        empty: false,
        hasGrid: false,
        next: false,
        pending: false,
        authenticated: true,
        userId: '42',
        groupsData: makeProjection({
          frame: { x: 0, y: 0, width: 0, height: 0, top: 0, bottom: 0 },
          mode: 'members',
          tagId: '-10',
          groupName: '特别关注',
          total: 2,
          members: SAMPLE_MEMBERS,
        }),
      },
    };

    const resolved = readGroupsFrame(address);
    expect(resolved.y).toBe(24);
    expect(resolved.bottom).toBe(20);
    expect(resolved.x).toBe(40); // edgeMargin(1024)=24 + safeInsets.left=16

    const addressSig = signal(address);
    activeApp = mountLimApp(
      (scope) =>
        mountGroupsPage(scope, {
          address: addressSig,
          dark: () => false,
          reduced: () => true,
          interactions: h.interactions,
          stores: { groups: store, overlay },
        }).node,
      { viewport: 1, root: h.root },
    );
    flushAll();

    // Both members render interactive identity rows and >= 44 dp assign buttons
    const assignBtns = h.findA11yNodes((s) => s.role === A11yRole.Button && s.label === '设置分组');
    expect(assignBtns).toHaveLength(2);
    const minH = (
      h.mock.getNodeStyle(assignBtns[0]!)?.minSize?.height as
        | { readonly tag?: string; readonly value?: number }
        | undefined
    )?.value;
    expect(minH).toBeGreaterThanOrEqual(44);

    activeApp.unmount();
    activeApp = null;
    flushAll();
    flushDeferredDisposals();
    expect(h.activeScrolls.size).toBe(0);
    expect(getPrimaryScrollId()).toBeNull();
  });
});
