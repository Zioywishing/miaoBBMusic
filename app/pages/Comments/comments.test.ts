import { afterEach, describe, expect, test } from 'bun:test';
import { VirtualList, type VirtualListController } from '../../components/VirtualList';
import { syncObservedLayouts } from '../../native/layoutMeasure';
import { LimNode, flushAll, mountLimApp, signal, type MountedLimApp } from '@lim/signals-runtime';
import type { LimCoreGlobal, NodeHandle, ReactivePictureHandle } from '@lim/ui-core';
import {
  A11yRole,
  InteractionRegistry,
  resetA11yRegistry,
  type LimA11yGlobal,
  type LimA11yNodeSpec,
  type LimHostIoGlobal,
  type LimTextGlobal,
  type ParagraphSpec,
} from '@lim/signals-widgets';
import { createStrictMockLimCore } from '../../../lim/bindings/js/signals-runtime/tests/mockLimCore';
import type {
  CommentItemProjection,
  DiscussionProjection,
  EmotePackageProjection,
} from '../../contracts/discussion';
import type { PageFrame } from '../../contracts/page';
import {
  applyAtomicEmoteBackspaceOnDiff,
  computeAtomicEmoteBackspaceRange,
} from '../../features/discussion/CommentComposer';
import { CommentListPanel } from '../../features/discussion/CommentListPanel';
import type { TsOverlayHostHandle } from '../../layouts/TsOverlayHost';
import {
  bumpMediaImageStatusRevision,
  type LimMediaImageGlobal,
  type MediaImageStatus,
} from '../../native/mediaImage';
import { resetMockTweens, stepMockTweens, type LimMotionGlobal } from '../../native/motion';
import {
  clearPrimaryScrolls,
  clearScrollOffsetObservers,
  getPrimaryScrollId,
  type LimScrollGlobal,
} from '../../native/scroll';
import {
  clearTextInputHostListeners,
  dispatchTextInputHostEvent,
  type LimTextInputGlobal,
  type TextEditingSnapshot,
  type TextInputHostFocusOptions,
} from '../../native/textInput';
import type { UiIntent, UiIntentEmitResult } from '../../native/uiIntents';
import { createDiscussionStore } from '../../stores/discussion';
import { createTsOverlayStore } from '../../stores/overlay';
import { resolvePalette } from '../../theme/tokens';
import { mountCommentsPage, type CommentsPageAddress } from './view';

interface TestGlobals {
  __lim_core?: LimCoreGlobal | undefined;
  __lim_host_io?: LimHostIoGlobal | undefined;
  __lim_a11y?: LimA11yGlobal | undefined;
  __lim_scroll?: LimScrollGlobal | undefined;
  __lim_motion?: LimMotionGlobal | undefined;
  __lim_media_image?: LimMediaImageGlobal | undefined;
  __lim_text?: LimTextGlobal | undefined;
  __lim_text_input?: LimTextInputGlobal | undefined;
}

const g = globalThis as unknown as TestGlobals;

interface FocusCallRecord {
  readonly id: number;
  readonly node: NodeHandle;
  readonly options: TextInputHostFocusOptions;
}

interface TestHarness {
  readonly mock: ReturnType<typeof createStrictMockLimCore>;
  readonly root: NodeHandle;
  readonly interactions: InteractionRegistry;
  readonly a11yNodes: Map<NodeHandle, LimA11yNodeSpec>;
  readonly activeScrolls: Set<number>;
  readonly activeMediaBindings: Map<number, { readonly assetKey: string; readonly role: string }>;
  readonly focusCalls: FocusCallRecord[];
  readonly controllerTexts: Map<number, string>;
  findA11yNodes(predicate: (spec: LimA11yNodeSpec) => boolean): NodeHandle[];
  cleanup(): void;
}

function setupHarness(width = 412, height = 860): TestHarness {
  const mock = createStrictMockLimCore();
  g.__lim_core = mock.core;
  const root = mock.core.engine.createViewport(1, { width, height }, 2);

  const a11yNodes = new Map<NodeHandle, LimA11yNodeSpec>();
  const activeScrolls = new Set<number>();
  const activeMediaBindings = new Map<
    number,
    { readonly assetKey: string; readonly role: string }
  >();
  const focusCalls: FocusCallRecord[] = [];
  const controllerTexts = new Map<number, string>();
  const controllerSelections = new Map<number, [number, number]>();

  let nextScrollId = 1;
  let nextSpringId = 1;
  let nextElasticId = 1;
  let nextMediaId = 1;
  let nextTextId = 1;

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
    create() {
      const id = nextScrollId++;
      activeScrolls.add(id);
      return id;
    },
    setBounds() {},
    scrollTo() {},
    animateTo() {},
    cancel() {},
    offset: () => [0, 0],
    destroy(id) {
      activeScrolls.delete(id);
    },
  };

  g.__lim_motion = {
    createSpring(slot, params) {
      const id = nextSpringId++;
      mock.core.engine.setSlot(slot, params.initial ?? 0);
      return id;
    },
    setSpringTarget() {},
    snapSpring() {},
    impulseSpring() {},
    destroySpring() {},
    createLiquidLens: () => 0,
    setLensTarget() {},
    snapLens() {},
    impulseLens() {},
    destroyLiquidLens() {},
    createHero: () => 0,
    setHeroState() {},
    impulseHero() {},
    destroyHero() {},
    createElastic() {
      return nextElasticId++;
    },
    setElasticTarget() {},
    impulseElastic() {},
    snapElastic() {},
    destroyElastic() {},
    createClock: () => 0,
    setClockRunning() {},
    destroyClock() {},
    isActive: () => false,
    hasActiveAnimations: () => false,
  };

  g.__lim_media_image = {
    bind(_node, assetKey, role) {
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

  const makeSnap = (id: number): TextEditingSnapshot => {
    const text = controllerTexts.get(id) ?? '';
    const [base, extent] = controllerSelections.get(id) ?? [text.length, text.length];
    return {
      text,
      selectionBase: base,
      selectionExtent: extent,
      affinity: 'downstream',
      composingStart: null,
      composingEnd: null,
      scrollX: 0,
      canUndo: false,
      canRedo: false,
      revision: 1,
    };
  };

  const emptyEffects = {
    textChanged: false,
    selectionChanged: false,
    composingChanged: false,
    syncToIme: false,
    clipboardWrite: null,
    requestPaste: false,
  };

  g.__lim_text_input = {
    create() {
      const id = nextTextId++;
      controllerTexts.set(id, '');
      controllerSelections.set(id, [0, 0]);
      return id;
    },
    destroy(id) {
      controllerTexts.delete(id);
      controllerSelections.delete(id);
      return true;
    },
    value: makeSnap,
    setText(id, text) {
      controllerTexts.set(id, text);
      controllerSelections.set(id, [text.length, text.length]);
      return { ...emptyEffects, textChanged: true, selectionChanged: true };
    },
    setValue(id, text, base, extent) {
      controllerTexts.set(id, text);
      controllerSelections.set(id, [base, extent]);
      return { ...emptyEffects, textChanged: true, selectionChanged: true };
    },
    applyImeValue(id, text, base, extent) {
      controllerTexts.set(id, text);
      controllerSelections.set(id, [base, extent]);
      return { ...emptyEffects, textChanged: true, selectionChanged: true };
    },
    applyAction(id, actionName, payload) {
      const cur = controllerTexts.get(id) ?? '';
      const [base, extent] = controllerSelections.get(id) ?? [cur.length, cur.length];
      const lo = Math.min(base, extent);
      const hi = Math.max(base, extent);
      if (actionName === 'deleteBackward') {
        if (lo < hi) {
          const next = cur.slice(0, lo) + cur.slice(hi);
          controllerTexts.set(id, next);
          controllerSelections.set(id, [lo, lo]);
          return { ...emptyEffects, textChanged: true, selectionChanged: true };
        }
        if (lo > 0) {
          const next = cur.slice(0, lo - 1) + cur.slice(lo);
          controllerTexts.set(id, next);
          controllerSelections.set(id, [lo - 1, lo - 1]);
          return { ...emptyEffects, textChanged: true, selectionChanged: true };
        }
      } else if (actionName === 'insertText' && typeof payload === 'string') {
        const next = cur.slice(0, lo) + payload + cur.slice(hi);
        const caret = lo + payload.length;
        controllerTexts.set(id, next);
        controllerSelections.set(id, [caret, caret]);
        return { ...emptyEffects, textChanged: true, selectionChanged: true };
      }
      return emptyEffects;
    },
    selectPosition(id, offset) {
      controllerSelections.set(id, [offset, offset]);
      return { ...emptyEffects, selectionChanged: true };
    },
    selectWord: () => emptyEffects,
    beginSelectionDrag: () => emptyEffects,
    beginWordSelectionDrag: () => emptyEffects,
    updateSelectionDrag: () => emptyEffects,
    endSelectionDrag: () => emptyEffects,
    beginHandleDrag: () => emptyEffects,
    updateHandleDrag: () => emptyEffects,
    endHandleDrag: () => emptyEffects,
    clampViewportScroll: () => ({ changed: false, scrollX: 0 }),
    panViewportScroll: () => ({ changed: false, scrollX: 0 }),
    autoScrollVelocity: () => 0,
    stepAutoScroll: () => ({ changed: false, scrollX: 0 }),
    focus(id, node, options) {
      focusCalls.push({ id, node, options });
    },
    blur() {},
    detach() {},
    notifyProgrammaticSync() {},
    usesNativeEditor: () => false,
  };

  const interactions = new InteractionRegistry();

  function findA11yNodes(predicate: (spec: LimA11yNodeSpec) => boolean): NodeHandle[] {
    const matches: NodeHandle[] = [];
    for (const [node, spec] of a11yNodes) {
      if (!mock.core.engine.containsNode(node)) continue;
      if (predicate(spec)) matches.push(node);
    }
    return matches;
  }

  function cleanup(): void {
    clearPrimaryScrolls();
    clearScrollOffsetObservers();
    clearTextInputHostListeners();
    interactions.clearAll();
    resetA11yRegistry();
    g.__lim_text_input = undefined;
    g.__lim_text = undefined;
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
    activeMediaBindings,
    focusCalls,
    controllerTexts,
    findA11yNodes,
    cleanup,
  };
}

function makeComment(overrides: Partial<CommentItemProjection> = {}): CommentItemProjection {
  return {
    rpid: '101',
    memberMid: '2001',
    memberName: '测试用户',
    memberAvatarAsset: 'm:avatar-1',
    message: '这是一条测试评论 [doge]',
    emotes: [{ text: '[doge]', assetKey: 'm:emote-doge', size: 1 }],
    mentions: { UP主: '3001' },
    pictures: [{ assetKey: 'm:pic-1', width: 800, height: 600 }],
    ctime: Math.floor(Date.now() / 1000) - 120,
    location: 'IP属地：上海',
    liked: false,
    likeCount: 15,
    upLiked: true,
    pinned: false,
    replyCount: 3,
    repliesPreview: [
      {
        rpid: '1001',
        memberMid: '2002',
        memberName: '路人甲',
        message: '楼中楼预览回复',
        hasPictures: false,
      },
    ],
    canDelete: false,
    ...overrides,
  };
}

const SAMPLE_EMOTE_PACKAGES: readonly EmotePackageProjection[] = [
  {
    name: '小黄脸',
    iconAsset: 'm:pack-yellow',
    emotes: [
      { text: '[doge]', assetKey: 'm:emote-doge', size: 1, isText: false },
      { text: '[微笑]', assetKey: 'm:emote-smile', size: 1, isText: false },
    ],
  },
  {
    name: '颜文字',
    iconAsset: '',
    emotes: [{ text: '(^_^)', assetKey: '', size: 1, isText: true }],
  },
];

function makeFrame(width = 412, height = 860): PageFrame {
  return {
    x: 0,
    y: 44,
    width: Math.min(width, 780),
    height: height - 44,
    top: 44,
    bottom: 0,
  };
}

function makeProjection(overrides: Partial<DiscussionProjection> = {}): DiscussionProjection {
  return {
    frame: makeFrame(),
    targetKey: '987654321:17',
    authenticated: true,
    showCommentBadges: true,
    sort: 'hot',
    total: 42,
    closed: false,
    commentsError: null,
    commentsMoreError: null,
    pinned: null,
    items: [
      makeComment({ rpid: '101', memberMid: '2001', canDelete: false }),
      makeComment({ rpid: '102', memberMid: '9999', memberName: '我自己', canDelete: true }),
    ],
    loading: false,
    pending: false,
    appending: false,
    hasMore: true,
    focused: null,
    thread: null,
    emotes: {
      packages: SAMPLE_EMOTE_PACKAGES,
      recent: [{ text: '[doge]', assetKey: 'm:emote-doge', size: 1, isText: false }],
      loading: false,
      error: false,
    },
    postStatus: 'idle',
    postSeq: 0,
    issues: [],
    ...overrides,
  };
}

function makeAddress(
  proj: DiscussionProjection,
  overrides: Partial<CommentsPageAddress> = {},
): CommentsPageAddress {
  return {
    w: 412,
    h: 860,
    viewportHeight: 860,
    dpr: 2,
    top: 44,
    bottom: 0,
    mini: 0,
    route: 'comments',
    params: { oidStr: '987654321', replyType: 17 },
    settings: null,
    systemDark: false,
    fullscreen: false,
    reduced: true,
    loading: false,
    coarse: false,
    failed: false,
    generation: '1',
    snapshot: {
      empty: proj.items.length === 0,
      hasGrid: false,
      next: proj.hasMore,
      pending: proj.loading,
      authenticated: proj.authenticated,
      userId: '9999',
      frame: proj.frame,
      commentsData: proj,
    },
    ...overrides,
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

describe('DiscussionStore drafts, menu/confirm modals, and postSeq clearing', () => {
  test('isolates drafts per targetKey and clears submitted draft when postSeq advances with sent', () => {
    const intents: UiIntent[] = [];
    const overlay = createTsOverlayStore((i) => intents.push(i));
    const store = createDiscussionStore({
      emitIntent: (i): UiIntentEmitResult => {
        intents.push(i);
        return { ok: true };
      },
      overlay,
    });

    store.sync(makeProjection({ targetKey: 'oid:1', postStatus: 'idle', postSeq: 1 }));
    store.setDraft('oid:1', '主评论草稿');
    store.setDraft('oid:1:reply:101', '回复101的草稿');
    expect(store.getDraft('oid:1')).toBe('主评论草稿');
    expect(store.getDraft('oid:1:reply:101')).toBe('回复101的草稿');

    store.setActiveComposerTarget({
      targetKey: 'oid:1:reply:101',
      rootRpid: '101',
      parentRpid: '101',
    });
    store.postComment('回复101的草稿', '101', '101');
    expect(intents[intents.length - 1]).toEqual({
      kind: 'discussionAction',
      op: 'postComment',
      message: '回复101的草稿',
      rootRpid: '101',
      parentRpid: '101',
    });

    // Host confirms sent with incremented postSeq -> clears only reply draft, preserves main draft
    store.sync(makeProjection({ targetKey: 'oid:1', postStatus: 'sent', postSeq: 2 }));
    expect(store.getDraft('oid:1:reply:101')).toBe('');
    expect(store.getDraft('oid:1')).toBe('主评论草稿');
  });

  test('openCommentMenu gates delete behind canDelete and double-confirms via overlay.openConfirm', () => {
    const intents: UiIntent[] = [];
    const overlay = createTsOverlayStore((i) => intents.push(i));
    const store = createDiscussionStore({
      emitIntent: (i): UiIntentEmitResult => {
        intents.push(i);
        return { ok: true };
      },
      overlay,
    });

    // Non-owned comment: only copy option
    const foreign = makeComment({ rpid: '101', canDelete: false });
    store.openCommentMenu(foreign, [10, 20, 44, 44]);
    const foreignMenu = overlay.active();
    expect(foreignMenu?.kind).toBe('menu');
    if (foreignMenu?.kind === 'menu') {
      expect(foreignMenu.items.map((x) => x.label)).toEqual(['复制评论']);
    }
    overlay.selectMenu(0);
    expect(intents).toContainEqual({ kind: 'discussionAction', op: 'copyComment', rpid: '101' });

    // Owned comment: copy + delete -> delete opens confirm dialog before emitting deleteComment
    intents.length = 0;
    const own = makeComment({ rpid: '102', canDelete: true });
    store.openCommentMenu(own, [10, 20, 44, 44]);
    const ownMenu = overlay.active();
    expect(ownMenu?.kind).toBe('menu');
    if (ownMenu?.kind === 'menu') {
      expect(ownMenu.items.map((x) => x.label)).toEqual(['复制评论', '删除评论']);
    }
    overlay.selectMenu(1);
    expect(overlay.activeKind()).toBe('confirm');
    expect(intents.filter((i) => i.kind === 'discussionAction')).toHaveLength(0);

    overlay.confirmActive();
    expect(intents).toContainEqual({ kind: 'discussionAction', op: 'deleteComment', rpid: '102' });
  });
});

describe('Atomic [emote] deletion helpers', () => {
  test('deletes complete [emote] token atomically on caret erase and single-] diff', () => {
    const known = new Set(['[doge]', '[微笑]']);
    expect(computeAtomicEmoteBackspaceRange('你好[doge]', 8, known)).toEqual([2, 8]);
    expect(computeAtomicEmoteBackspaceRange('你好[doge]世界', 8, known)).toEqual([2, 8]);
    expect(computeAtomicEmoteBackspaceRange('普通文本', 4, known)).toBeNull();

    // Native keyboard deletes single `]` from `你好[doge]啊` -> `你好[doge啊`
    expect(applyAtomicEmoteBackspaceOnDiff('你好[doge]啊', '你好[doge啊', known)).toEqual({
      text: '你好啊',
      caret: 2,
    });
    // Non-emote single-char deletion returns null
    expect(applyAtomicEmoteBackspaceOnDiff('你好世界', '你好世', known)).toBeNull();
  });
});

describe('Comments page, CommentListPanel, CommentThreadPanel & CommentComposer IME', () => {
  test('renders comments, switches sort, opens thread with primaryScroll, and handles closed state', () => {
    const harness = setupHarness();
    activeHarness = harness;

    const intents: UiIntent[] = [];
    const overlay = createTsOverlayStore((i) => intents.push(i));
    const store = createDiscussionStore({
      emitIntent: (i): UiIntentEmitResult => {
        intents.push(i);
        return { ok: true };
      },
      overlay,
    });

    const proj = makeProjection();
    const addr = signal<CommentsPageAddress>(makeAddress(proj));
    const dark = signal(false);
    const reduced = signal(true);

    let mountedSync: ((a: CommentsPageAddress) => void) | null = null;
    activeApp = mountLimApp(
      (scope) => {
        const page = mountCommentsPage(scope, {
          address: addr,
          dark,
          reduced,
          interactions: harness.interactions,
          stores: { discussion: store, overlay },
        });
        mountedSync = page.sync;
        return page.node;
      },
      { viewport: 1, root: harness.root },
    );
    flushAll();

    // Standalone Comments registers primaryScroll
    expect(getPrimaryScrollId()).not.toBeNull();
    expect(harness.activeScrolls.size).toBeGreaterThan(0);

    // Switch sort to 最新
    const timeTab = harness.findA11yNodes((s) => s.role === A11yRole.Tab && s.label === '最新');
    expect(timeTab).toHaveLength(1);
    expect(harness.interactions.dispatchClick(timeTab[0]!)).toBeTrue();
    expect(intents).toContainEqual({ kind: 'discussionAction', op: 'setSort', sort: 'time' });

    // Click replies preview card to open thread
    const previewBtns = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && (s.label ?? '').includes('查看全部 3 条回复'),
    );
    expect(previewBtns.length).toBeGreaterThanOrEqual(1);
    expect(harness.interactions.dispatchClick(previewBtns[0]!)).toBeTrue();
    expect(intents).toContainEqual({ kind: 'discussionAction', op: 'openThread', rootRpid: '101' });

    // Sync thread projection -> mounts CommentThreadPanel with back button & primaryScroll
    const threadProj = makeProjection({
      thread: {
        rootRpid: '101',
        root: makeComment({ rpid: '101', message: '根评论内容' }),
        items: [makeComment({ rpid: '501', memberName: '楼中楼作者', message: '高亮回复' })],
        total: 1,
        loading: false,
        hasMore: false,
        error: null,
        highlightRpid: '501',
      },
    });
    const nextAddr = makeAddress(threadProj);
    addr(nextAddr);
    mountedSync!(nextAddr);
    flushAll();

    expect(getPrimaryScrollId()).not.toBeNull();
    const backBtn = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '返回评论列表',
    );
    expect(backBtn).toHaveLength(1);
    expect(harness.interactions.dispatchClick(backBtn[0]!)).toBeTrue();
    expect(intents).toContainEqual({ kind: 'discussionAction', op: 'closeThread' });

    // Closed comment section hides composer trigger bar
    const closedProj = makeProjection({
      thread: null,
      closed: true,
      commentsError: 'UP主已关闭评论区',
      items: [],
    });
    const closedAddr = makeAddress(closedProj);
    addr(closedAddr);
    mountedSync!(closedAddr);
    flushAll();

    expect(
      harness.findA11yNodes((s) => s.role === A11yRole.Button && s.label === '发表评论'),
    ).toHaveLength(0);

    activeApp.unmount();
    activeApp = null;
    expect(harness.activeScrolls.size).toBe(0);
    expect(harness.activeMediaBindings.size).toBe(0);
    expect(harness.mock.liveNodeCount()).toBe(1);
    expect(harness.mock.livePictureCount()).toBe(0);
    expect(harness.mock.liveReactiveCount()).toBe(0);
    expect(harness.mock.liveEffectCount()).toBe(0);
    expect(harness.mock.core.engine.slotCount()).toBe(0);
  });

  test('renders RetryState on initial loadFailure and triggers refresh on retry click', () => {
    const harness = setupHarness();
    activeHarness = harness;

    const intents: UiIntent[] = [];
    const overlay = createTsOverlayStore((i) => intents.push(i));
    const store = createDiscussionStore({
      emitIntent: (i): UiIntentEmitResult => {
        intents.push(i);
        return { ok: true };
      },
      overlay,
    });

    const emptyProj = makeProjection({ items: [], pinned: null, loading: false });
    const addr = signal<CommentsPageAddress>(
      makeAddress(emptyProj, {
        failed: true,
        loadFailure: { phase: 'initial', message: '网络异常，无法加载评论', retryable: true },
      }),
    );

    activeApp = mountLimApp(
      (scope) =>
        mountCommentsPage(scope, {
          address: addr,
          dark: signal(false),
          reduced: signal(true),
          interactions: harness.interactions,
          stores: { discussion: store, overlay },
        }).node,
      { viewport: 1, root: harness.root },
    );
    flushAll();

    const retryBtns = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '重试',
    );
    expect(retryBtns).toHaveLength(1);
    expect(harness.interactions.dispatchClick(retryBtns[0]!)).toBeTrue();
    expect(intents).toContainEqual({ kind: 'discussionAction', op: 'refresh' });

    activeApp.unmount();
    activeApp = null;
    expect(harness.mock.liveNodeCount()).toBe(1);
    expect(harness.mock.core.engine.slotCount()).toBe(0);
  });

  test('CommentListPanel embedded mode mounts without nested VirtualList scroll container', () => {
    const harness = setupHarness();
    activeHarness = harness;

    const overlay = createTsOverlayStore(() => {});
    const store = createDiscussionStore({
      emitIntent: (): UiIntentEmitResult => ({ ok: true }),
      overlay,
    });
    store.sync(makeProjection());

    activeApp = mountLimApp(
      (scope) =>
        CommentListPanel(scope, {
          store,
          overlay,
          width: signal(400),
          narrow: signal(true),
          coarse: signal(true),
          palette: signal(resolvePalette(false)),
          reduced: signal(true),
          interactions: harness.interactions,
          embedded: true,
          showComposerBar: false,
        }),
      { viewport: 1, root: harness.root },
    );
    flushAll();

    expect(harness.activeScrolls.size).toBe(0);
    expect(getPrimaryScrollId()).toBeNull();
  });

  test('CommentComposer opens in TsOverlayHost, toggles suppressSoftKeyboard, inserts/erases emotes, and clears draft on sent', async () => {
    const harness = setupHarness();
    activeHarness = harness;
    const { TsOverlayHost } = await import('../../layouts/TsOverlayHost');

    const intents: UiIntent[] = [];
    let forceTooLong = false;
    const overlay = createTsOverlayStore((i) => intents.push(i));
    const store = createDiscussionStore({
      emitIntent: (i): UiIntentEmitResult => {
        intents.push(i);
        if (forceTooLong && i.kind === 'discussionAction' && i.op === 'postComment') {
          return { ok: false, code: 'TOO_LONG', field: 'message', maxChars: 1000 };
        }
        return { ok: true };
      },
      overlay,
    });

    const proj = makeProjection({ postStatus: 'idle', postSeq: 5 });
    const addr = signal<CommentsPageAddress>(makeAddress(proj));
    const dark = signal(false);
    const reduced = signal(true);

    let overlayHandle: TsOverlayHostHandle | null = null;
    let mountedSync: ((a: CommentsPageAddress) => void) | null = null;

    activeApp = mountLimApp(
      (scope) => {
        const page = mountCommentsPage(scope, {
          address: addr,
          dark,
          reduced,
          interactions: harness.interactions,
          stores: { discussion: store, overlay },
        });
        mountedSync = page.sync;
        overlayHandle = TsOverlayHost(scope, {
          store: overlay,
          width: () => addr().w,
          height: () => addr().h,
          safeArea: () => ({ top: 44, right: 0, bottom: 0, left: 0 }),
          coarse: () => false,
          dark,
          reduced,
          interactions: harness.interactions,
        });
        return [page.node, overlayHandle.node];
      },
      { viewport: 1, root: harness.root },
    );
    flushAll();

    // 1. Open composer via bottom trigger bar -> mounts inside TsOverlayHost 'composer' modal root
    const triggerBtns = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '发表评论',
    );
    expect(triggerBtns).toHaveLength(1);
    expect(harness.interactions.dispatchClick(triggerBtns[0]!)).toBeTrue();
    flushAll();

    expect(overlay.activeKind()).toBe('composer');
    expect(overlayHandle!.modalRoot()).not.toBeNull();
    expect(harness.focusCalls.length).toBeGreaterThanOrEqual(1);
    expect(harness.focusCalls[harness.focusCalls.length - 1]!.options.suppressSoftKeyboard).toBe(
      false,
    );
    expect(harness.focusCalls[harness.focusCalls.length - 1]!.options.multiline).toBe(true);
    const activeControllerId = harness.focusCalls[harness.focusCalls.length - 1]!.id;

    // 2. Toggle emote grid -> suppressSoftKeyboard switches to true & emits loadEmotes
    const emoteToggleBtn = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '选择表情',
    );
    expect(emoteToggleBtn).toHaveLength(1);
    expect(harness.interactions.dispatchClick(emoteToggleBtn[0]!)).toBeTrue();
    flushAll();

    expect(store.composerGridOpen()).toBeTrue();
    expect(intents).toContainEqual({ kind: 'discussionAction', op: 'loadEmotes' });
    expect(harness.focusCalls[harness.focusCalls.length - 1]!.options.suppressSoftKeyboard).toBe(
      true,
    );

    // 3. Insert emote `[doge]` -> updates draft & records recent emote
    const dogeBtns = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '插入表情 [doge]',
    );
    expect(dogeBtns.length).toBeGreaterThanOrEqual(1);
    expect(harness.interactions.dispatchClick(dogeBtns[0]!)).toBeTrue();
    flushAll();

    expect(store.getDraft('987654321:17')).toBe('[doge]');
    expect(intents).toContainEqual({
      kind: 'discussionAction',
      op: 'recordRecentEmote',
      text: '[doge]',
    });

    // Insert `[微笑]` too -> `[doge][微笑]`
    const smileBtns = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '插入表情 [微笑]',
    );
    expect(smileBtns).toHaveLength(1);
    expect(harness.interactions.dispatchClick(smileBtns[0]!)).toBeTrue();
    flushAll();
    expect(store.getDraft('987654321:17')).toBe('[doge][微笑]');

    // 4. Atomic backspace button deletes entire `[微笑]` token in one tap
    const eraseBtn = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '删除字符或表情',
    );
    expect(eraseBtn).toHaveLength(1);
    expect(harness.interactions.dispatchClick(eraseBtn[0]!)).toBeTrue();
    flushAll();
    expect(store.getDraft('987654321:17')).toBe('[doge]');

    // 5. Native host focus event triggers onSoftKeyboardRequest -> closes emote grid & restores soft keyboard
    expect(
      dispatchTextInputHostEvent({ kind: 'focus', controllerId: activeControllerId }),
    ).toBeTrue();
    flushAll();
    expect(store.composerGridOpen()).toBeFalse();
    expect(harness.focusCalls[harness.focusCalls.length - 1]!.options.suppressSoftKeyboard).toBe(
      false,
    );

    // 6. TOO_LONG response surfaces inline error without closing composer
    forceTooLong = true;
    const sendBtn = harness.findA11yNodes((s) => s.role === A11yRole.Button && s.label === '发送');
    expect(sendBtn).toHaveLength(1);
    expect(harness.interactions.dispatchClick(sendBtn[0]!)).toBeTrue();
    flushAll();
    expect(overlay.activeKind()).toBe('composer');

    // 7. Successful post + host postSeq increment -> clears draft & auto-dismisses modal
    forceTooLong = false;
    expect(harness.interactions.dispatchClick(sendBtn[0]!)).toBeTrue();
    flushAll();
    expect(intents).toContainEqual({
      kind: 'discussionAction',
      op: 'postComment',
      message: '[doge]',
    });

    const sentProj = makeProjection({ postStatus: 'sent', postSeq: 6 });
    const sentAddr = makeAddress(sentProj);
    addr(sentAddr);
    mountedSync!(sentAddr);
    flushAll();

    expect(store.getDraft('987654321:17')).toBe('');
    expect(overlay.activeKind()).toBeNull();

    activeApp.unmount();
    activeApp = null;
    expect(harness.mock.liveNodeCount()).toBe(1);
    expect(harness.mock.livePictureCount()).toBe(0);
    expect(harness.mock.liveReactiveCount()).toBe(0);
    expect(harness.mock.liveEffectCount()).toBe(0);
    expect(harness.mock.core.engine.slotCount()).toBe(0);
  });

  test('w4fix_b09: closing reply thread restores previous main comment list scroll offset', () => {
    const harness = setupHarness(412, 860);
    activeHarness = harness;
    const { dispatchScrollStateEvents } =
      require('../../native/scroll') as typeof import('../../native/scroll');
    const scrollOffsets = new Map<number, readonly [number, number]>();
    let nextScrollId = 100;
    g.__lim_scroll = {
      create(_slot, config) {
        const id = nextScrollId++;
        harness.activeScrolls.add(id);
        scrollOffsets.set(id, config?.initialOffset ?? [0, 0]);
        return id;
      },
      setBounds() {},
      scrollTo(id, offset) {
        scrollOffsets.set(id, offset);
        dispatchScrollStateEvents([
          {
            id,
            offset: [offset[0], offset[1]],
            targetOffset: [offset[0], offset[1]],
            viewport: [412, 700],
            content: [412, 2700],
            maxOffset: [0, 2000],
            active: false,
            settled: true,
            reason: 'jump',
          },
        ]);
      },
      animateTo(id, target) {
        scrollOffsets.set(id, target);
      },
      cancel() {},
      offset: (id) => scrollOffsets.get(id) ?? [0, 0],
      subscribe() {},
      unsubscribe() {},
      setEventThreshold() {},
      destroy(id) {
        harness.activeScrolls.delete(id);
        scrollOffsets.delete(id);
      },
    };

    const emit = (): UiIntentEmitResult => ({ ok: true });
    const overlay = createTsOverlayStore(emit);
    const store = createDiscussionStore({ emitIntent: emit, overlay });

    const items = Array.from({ length: 20 }, (_, i) =>
      makeComment({ rpid: String(2000 + i), message: `评论条目 #${i}` }),
    );
    const baseProj = makeProjection({ items, total: 20 });
    const addr = signal<CommentsPageAddress>(makeAddress(baseProj));
    let mountedSync: ((next: CommentsPageAddress) => void) | null = null;

    activeApp = mountLimApp(
      (scope) => {
        const mounted = mountCommentsPage(scope, {
          address: addr,
          dark: () => false,
          reduced: () => true,
          interactions: harness.interactions,
          stores: { discussion: store, overlay },
        });
        mountedSync = mounted.sync;
        return mounted.node;
      },
      { viewport: 1, root: harness.root },
    );
    flushAll();

    const mainId = getPrimaryScrollId()!;
    expect(mainId).toBeGreaterThan(0);
    g.__lim_scroll!.scrollTo(mainId, [0, 300]);
    flushAll();

    // Enter thread view (unmounts main CommentListPanel VirtualList).
    const threadProj = makeProjection({
      items,
      total: 20,
      thread: {
        rootRpid: '2000',
        root: items[0]!,
        items: [makeComment({ rpid: '3001', message: '楼中楼回复' })],
        total: 1,
        loading: false,
        hasMore: false,
        error: null,
        highlightRpid: '',
      },
    });
    const threadAddr = makeAddress(threadProj);
    addr(threadAddr);
    mountedSync!(threadAddr);
    flushAll();

    // Close thread view -> remounted main VirtualList MUST restore scroll offset 300!
    const backAddr = makeAddress(baseProj);
    addr(backAddr);
    mountedSync!(backAddr);
    flushAll();

    const restoredMainId = getPrimaryScrollId()!;
    expect(scrollOffsets.get(restoredMainId)?.[1]).toBe(300);

    activeApp.unmount();
    activeApp = null;
  });

  test('w4fix_b11: replying to root comment R shares one canonical draft key across list, thread bar, and thread root', () => {
    const harness = setupHarness(412, 860);
    activeHarness = harness;
    const emit = (): UiIntentEmitResult => ({ ok: true });
    const overlay = createTsOverlayStore(emit);
    const store = createDiscussionStore({ emitIntent: emit, overlay });

    const rootComment = makeComment({ rpid: '5001', memberName: '楼主A', message: '主楼内容' });
    const baseProj = makeProjection({
      targetKey: 'dyn:99',
      items: [rootComment],
      total: 1,
      postSeq: 1,
    });
    const addr = signal<CommentsPageAddress>(makeAddress(baseProj));
    let mountedSync: ((next: CommentsPageAddress) => void) | null = null;
    const { TsOverlayHost } =
      require('../../layouts/TsOverlayHost') as typeof import('../../layouts/TsOverlayHost');

    activeApp = mountLimApp(
      (scope) => {
        const mounted = mountCommentsPage(scope, {
          address: addr,
          dark: () => false,
          reduced: () => true,
          interactions: harness.interactions,
          stores: { discussion: store, overlay },
        });
        mountedSync = mounted.sync;
        const host = TsOverlayHost(scope, {
          store: overlay,
          width: () => 412,
          height: () => 860,
          safeArea: () => ({ top: 0, right: 0, bottom: 0, left: 0 }),
          coarse: () => false,
          dark: () => false,
          reduced: () => true,
          interactions: harness.interactions,
        });
        return [mounted.node, host.node];
      },
      { viewport: 1, root: harness.root },
    );
    flushAll();

    // 1. Reply to root R from main list -> type draft "同一草稿", dismiss without sending.
    const replyBtns = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '回复',
    );
    expect(replyBtns.length).toBeGreaterThanOrEqual(1);
    expect(harness.interactions.dispatchClick(replyBtns[0]!)).toBeTrue();
    flushAll();
    const ctrl1 = harness.focusCalls[harness.focusCalls.length - 1]!.id;
    g.__lim_text_input!.setText(ctrl1, '同一草稿');
    dispatchTextInputHostEvent({ kind: 'imeSync', controllerId: ctrl1 });
    flushAll();
    overlay.dismiss(true);
    flushAll();

    // 2. Open thread for root R -> thread bottom bar MUST display draft preview "同一草稿".
    const threadProj = makeProjection({
      targetKey: 'dyn:99',
      items: [rootComment],
      total: 1,
      postSeq: 1,
      thread: {
        rootRpid: '5001',
        root: rootComment,
        items: [],
        total: 0,
        loading: false,
        hasMore: false,
        error: null,
        highlightRpid: '',
      },
    });
    const threadAddr = makeAddress(threadProj);
    addr(threadAddr);
    mountedSync!(threadAddr);
    flushAll();

    const barWithDraft = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && (s.label ?? '').includes('同一草稿'),
    );
    expect(barWithDraft.length).toBe(1);

    // 3. Tapping reply on root R inside thread MUST open composer prefilled with "同一草稿".
    const rootReplyBtn = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '回复',
    );
    expect(rootReplyBtn.length).toBeGreaterThanOrEqual(1);
    expect(harness.interactions.dispatchClick(rootReplyBtn[0]!)).toBeTrue();
    flushAll();
    const ctrl2 = harness.focusCalls[harness.focusCalls.length - 1]!.id;
    expect(harness.controllerTexts.get(ctrl2)).toBe('同一草稿');

    activeApp.unmount();
    activeApp = null;
  });

  test('w4fix_b13: CommentComposer uses centered dialog on wide screens and tracks imeHeight/lastImeHeight on narrow screens', () => {
    const harness = setupHarness(1280, 800);
    activeHarness = harness;
    const emit = (): UiIntentEmitResult => ({ ok: true });
    const overlay = createTsOverlayStore(emit);
    const store = createDiscussionStore({ emitIntent: emit, overlay });
    store.sync(makeProjection());

    const widthSig = signal(1280);
    const heightSig = signal(800);
    const imeHeightSig = signal(0);
    const lastImeHeightSig = signal(0);
    const { TsOverlayHost } =
      require('../../layouts/TsOverlayHost') as typeof import('../../layouts/TsOverlayHost');
    const { openCommentComposer } =
      require('../../features/discussion/CommentComposer') as typeof import('../../features/discussion/CommentComposer');

    activeApp = mountLimApp(
      (scope) => {
        const host = TsOverlayHost(scope, {
          store: overlay,
          width: widthSig,
          height: heightSig,
          imeHeight: imeHeightSig,
          lastImeHeight: lastImeHeightSig,
          safeArea: () => ({ top: 0, right: 0, bottom: 0, left: 0 }),
          coarse: () => widthSig() <= 750,
          dark: () => false,
          reduced: () => true,
          interactions: harness.interactions,
        });
        return host.node;
      },
      { viewport: 1, root: harness.root },
    );
    flushAll();

    openCommentComposer({
      overlay,
      store,
      target: { targetKey: 'b13:wide' },
      palette: () => resolvePalette(false),
      reduced: () => true,
      coarse: () => false,
      interactions: harness.interactions,
    });
    flushAll();

    const collectDims = (): { widths: number[]; heights: number[] } => {
      const widths: number[] = [];
      const heights: number[] = [];
      const visit = (node: NodeHandle): void => {
        const style = harness.mock.getNodeStyle(node);
        const wVal = (
          style?.size?.width as { readonly tag?: string; readonly value?: number } | undefined
        )?.value;
        const hVal = (
          style?.size?.height as { readonly tag?: string; readonly value?: number } | undefined
        )?.value;
        if (typeof wVal === 'number') widths.push(wVal);
        if (typeof hVal === 'number') heights.push(hVal);
        for (const child of harness.mock.core.engine.children(node)) visit(child);
      };
      visit(harness.root);
      return { widths, heights };
    };

    // 1. Wide 1280 -> centered 532dp dialog.
    expect(collectDims().widths).toContain(532);

    // 2. Medium-wide 960 -> centered 492dp dialog.
    widthSig(960);
    flushAll();
    expect(collectDims().widths).toContain(492);

    // 3. Narrow 390x844 with lastImeHeight=310 -> emote grid height matches 310dp (>= 168).
    overlay.dismiss(true);
    flushAll();
    widthSig(390);
    heightSig(844);
    imeHeightSig(310);
    lastImeHeightSig(310);
    flushAll();
    openCommentComposer({
      overlay,
      store,
      target: { targetKey: 'b13:narrow', initialGrid: true },
      palette: () => resolvePalette(false),
      reduced: () => true,
      coarse: () => true,
      interactions: harness.interactions,
    });
    flushAll();
    expect(collectDims().heights).toContain(310);

    activeApp.unmount();
    activeApp = null;
  });

  test('w4fix_b14: visible measurement keeps a tall multi-newline comment mounted past its seed', () => {
    const { estimateCommentRowHeight } =
      require('../../features/discussion/CommentRow') as typeof import('../../features/discussion/CommentRow');
    const multiLine = makeComment({
      rpid: '9001',
      message: Array.from({ length: 12 }, (_, i) => `第${i + 1}行`).join('\n'),
      pictures: [],
      upLiked: false,
      replyCount: 0,
      repliesPreview: [],
    });
    const h = setupHarness(380, 640);
    activeHarness = h;
    const rows = [
      multiLine,
      ...Array.from({ length: 12 }, (_, i) => makeComment({ rpid: String(i + 1) })),
    ];
    let controller!: VirtualListController;
    h.mock.core.engine.layout = () => ({ x: 0, y: 0, width: 380, height: 362 });
    activeApp = mountLimApp(
      (scope) =>
        VirtualList(scope, {
          items: () => rows,
          keyOf: (item) => item.rpid,
          itemHeightOf: (item) => estimateCommentRowHeight(item, 380),
          viewportHeight: () => 160,
          overscan: 0,
          renderItem: () => LimNode({}),
          onController: (c) => {
            controller = c;
          },
        }),
      { viewport: 1, root: h.root },
    );
    syncObservedLayouts(1, true);
    expect(controller.window().totalHeight).toBeGreaterThanOrEqual(
      360 + 12 * estimateCommentRowHeight(multiLine, 380),
    );
    controller.scrollToOffset(300);
    flushAll();
    expect(controller.window().startIndex).toBe(0);
    activeApp.unmount();
    activeApp = null;
  });

  test('stage2d: restores UP, plain-text 置顶 (no pin icon), LV badges, 2dp vertical-line reply preview, inner-pill smile button, hideHeader, and 1138 3-thumbnail single row', () => {
    const harness = setupHarness(1138, 711);
    activeHarness = harness;

    const intents: UiIntent[] = [];
    const overlay = createTsOverlayStore((i) => intents.push(i));
    const store = createDiscussionStore({
      emitIntent: (i): UiIntentEmitResult => {
        intents.push(i);
        return { ok: true };
      },
      overlay,
    });

    const threeThumbComment = makeComment({
      rpid: '701',
      memberName: 'UP主本人',
      isUp: true,
      pinned: true,
      memberLevel: 6,
      pictures: [
        { assetKey: 'm:pic-a', width: 800, height: 800 },
        { assetKey: 'm:pic-b', width: 800, height: 800 },
        { assetKey: 'm:pic-c', width: 800, height: 800 },
      ],
      replyCount: 5,
      repliesPreview: [
        {
          rpid: '7001',
          memberMid: '3001',
          memberName: '一楼',
          message: '第一条预览',
          hasPictures: false,
        },
        {
          rpid: '7002',
          memberMid: '3002',
          memberName: '二楼',
          message: '第二条预览',
          hasPictures: false,
        },
        {
          rpid: '7003',
          memberMid: '3003',
          memberName: '三楼',
          message: '不应渲染的第三条',
          hasPictures: false,
        },
      ],
    });
    store.sync(
      makeProjection({
        showCommentBadges: true,
        items: [threeThumbComment],
        pinned: null,
        total: 1,
      }),
    );

    const hideHeaderSig = signal(true);
    const darkSig = signal(false);

    // Mount CommentListPanel in 368dp watch right rail at 1138x711 (`narrow = false`, `hideHeader = true`)
    activeApp = mountLimApp(
      (scope) =>
        CommentListPanel(scope, {
          store,
          overlay,
          width: signal(368),
          height: signal(640),
          narrow: signal(false),
          coarse: signal(false),
          palette: () => resolvePalette(darkSig()),
          reduced: signal(true),
          interactions: harness.interactions,
          hideHeader: hideHeaderSig(),
          showComposerBar: true,
        }),
      { viewport: 1, root: harness.root },
    );
    flushAll();

    // 1. hideHeader === true omits duplicate 评论 / 最热 / 最新 header banner
    expect(
      harness.findA11yNodes((s) => s.role === A11yRole.Tab && s.label === '最热'),
    ).toHaveLength(0);
    expect(
      harness.findA11yNodes((s) => s.role === A11yRole.Tab && s.label === '最新'),
    ).toHaveLength(0);

    const findParent = (target: NodeHandle): NodeHandle | null => {
      const visit = (node: NodeHandle): NodeHandle | null => {
        for (const child of harness.mock.core.engine.children(node)) {
          if (child === target) return node;
          const found = visit(child);
          if (found !== null) return found;
        }
        return null;
      };
      return visit(harness.root);
    };

    // 2. Author badges: UP, plain-text 置顶 (zero icon siblings, 1px line stroke), LV6
    const upNodes = harness.findA11yNodes((s) => s.label === 'UP');
    expect(upNodes).toHaveLength(1);
    const pinTextNodes = harness.findA11yNodes((s) => s.label === '置顶');
    expect(pinTextNodes).toHaveLength(1);
    const pinBadgeParent = findParent(pinTextNodes[0]!);
    expect(pinBadgeParent).not.toBeNull();
    // Plain-text 置顶 badge has ONLY the text node child (NO pin icon!) and includes stroke border
    expect(harness.mock.core.engine.children(pinBadgeParent!)).toHaveLength(1);
    const pinBadgeVisual = harness.mock.getNodeVisual(pinBadgeParent!);
    expect(
      (pinBadgeVisual?.underlay ?? []).some(
        (op) =>
          op.op === 'shape' &&
          typeof op.paint === 'object' &&
          op.paint !== null &&
          'style' in op.paint &&
          op.paint.style === 'Stroke',
      ),
    ).toBeTrue();
    const lvNodes = harness.findA11yNodes((s) => s.label === 'LV6');
    expect(lvNodes).toHaveLength(1);

    // 3. Reply preview: NO rounded box background, 2dp left vertical bar, max 2 replies + 查看全部 5 条回复 ›
    const previewBtnNodes = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '查看全部 5 条回复',
    );
    expect(previewBtnNodes).toHaveLength(1);
    const previewBox = previewBtnNodes[0]!;
    const previewVisual = harness.mock.getNodeVisual(previewBox);
    expect(previewVisual?.underlay).toBeUndefined();
    const previewStyle = harness.mock.getNodeStyle(previewBox);
    expect((previewStyle?.padding?.left as { readonly value?: number } | undefined)?.value).toBe(
      12,
    );
    const previewChildren = harness.mock.core.engine.children(previewBox);
    const barNode = previewChildren[0]!;
    const barStyle = harness.mock.getNodeStyle(barNode);
    expect((barStyle?.size?.width as { readonly value?: number } | undefined)?.value).toBe(2);
    expect((barStyle?.inset?.top as { readonly value?: number } | undefined)?.value).toBe(2);
    expect((barStyle?.inset?.bottom as { readonly value?: number } | undefined)?.value).toBe(3);
    // Max 2 replies rendered (third preview omitted)
    expect(harness.findA11yNodes((s) => (s.label ?? '').includes('第一条预览'))).toHaveLength(1);
    expect(harness.findA11yNodes((s) => (s.label ?? '').includes('第二条预览'))).toHaveLength(1);
    expect(harness.findA11yNodes((s) => (s.label ?? '').includes('不应渲染的第三条'))).toHaveLength(
      0,
    );
    expect(harness.findA11yNodes((s) => s.label === '查看全部 5 条回复 ›')).toHaveLength(1);

    // 4. Inner-pill emoji button: `发表评论` trigger and `打开表情发表评论` smile button share the same 42dp pill parent
    const composeBtns = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '发表评论',
    );
    const smileBtns = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '打开表情发表评论',
    );
    expect(composeBtns).toHaveLength(1);
    expect(smileBtns).toHaveLength(1);
    const pillParent = findParent(composeBtns[0]!);
    expect(pillParent).not.toBeNull();
    expect(findParent(smileBtns[0]!)).toBe(pillParent);
    const pillStyle = harness.mock.getNodeStyle(pillParent!);
    expect((pillStyle?.size?.height as { readonly value?: number } | undefined)?.value).toBe(42);
    // Clicking inner-pill smile button opens composer directly with emote grid open
    expect(harness.interactions.dispatchClick(smileBtns[0]!)).toBeTrue();
    flushAll();
    expect(overlay.activeKind()).toBe('composer');
    expect(store.composerGridOpen()).toBeTrue();
    overlay.dismiss(true);
    flushAll();

    // 5. 1138x711 368dp rail 3-thumbnail single row fit (pad=20 -> inner=328 -> body=284; 3*84+2*8=268 <= 284)
    const { layoutCommentThumbnails } =
      require('../../components/ThumbnailStrip') as typeof import('../../components/ThumbnailStrip');
    const { COMMENT_AVATAR_COL_WIDTH, estimateCommentRowHeight } =
      require('../../features/discussion/CommentRow') as typeof import('../../features/discussion/CommentRow');
    const innerAt1138 = 368 - 20 * 2;
    const bodyAt1138 = innerAt1138 - COMMENT_AVATAR_COL_WIDTH;
    expect(bodyAt1138).toBe(284);
    const thumbLayout = layoutCommentThumbnails(threeThumbComment.pictures, bodyAt1138);
    expect(thumbLayout.rows).toBe(1);
    expect(thumbLayout.height).toBe(84);
    expect(thumbLayout.widths).toEqual([84, 84, 84]);
    const singleRowH = estimateCommentRowHeight(threeThumbComment, innerAt1138);
    const noPicH = estimateCommentRowHeight({ ...threeThumbComment, pictures: [] }, innerAt1138);
    expect(singleRowH - noPicH).toBe(92);

    // Also verify all 3 thumbnails in the mounted tree have width=84, height=84
    const picButtons = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && (s.label ?? '').startsWith('查看第 '),
    );
    expect(picButtons).toHaveLength(3);
    for (const btn of picButtons) {
      const st = harness.mock.getNodeStyle(btn);
      expect((st?.size?.width as { readonly value?: number } | undefined)?.value).toBe(84);
      expect((st?.size?.height as { readonly value?: number } | undefined)?.value).toBe(84);
    }

    activeApp.unmount();
    activeApp = null;
    expect(harness.mock.liveNodeCount()).toBe(1);
    expect(harness.mock.core.engine.slotCount()).toBe(0);
  });

  test('stage2d: Comments standalone view consumes unified safeInsets and coarse from address', () => {
    const { resolveCommentsFrame } = require('./view') as typeof import('./view');
    const proj = makeProjection({
      frame: { x: 0, y: 0, width: 900, height: 500, top: 20, bottom: 16 },
    });
    const addr = makeAddress(proj, {
      w: 900,
      h: 500,
      viewportHeight: 500,
      coarse: true,
      safeInsets: { top: 24, right: 44, bottom: 20, left: 44 },
    });
    const frame = resolveCommentsFrame(addr);
    expect(frame.top).toBe(24);
    expect(frame.bottom).toBe(20);
    // 900 - 44 - 44 = 812, clamped to COMMENTS_MAX_RAIL_WIDTH (780)
    expect(frame.width).toBe(780);
    const inset = makeProjection({
      frame: { x: 52, y: 24, width: 640, height: 456, top: 24, bottom: 20 },
    });
    expect(
      resolveCommentsFrame(
        makeAddress(inset, {
          w: 740,
          h: 500,
          viewportHeight: 500,
          safeInsets: { left: 44, right: 42, top: 24, bottom: 20 },
        }),
      ).width,
    ).toBe(640);
  });

  test('c2_10: CommentRow and CommentThreadPanel fall back to raw [doge] text on failed/pending emote status and swap to emote image on ready + bumpMediaImageStatusRevision', () => {
    const harness = setupHarness(412, 860);
    activeHarness = harness;

    let emoteStatus: MediaImageStatus = 'failed';
    const baseMedia = g.__lim_media_image!;
    g.__lim_media_image = {
      ...baseMedia,
      status(assetKey) {
        return assetKey === 'm:emote-doge' ? emoteStatus : 'ready';
      },
    };

    const paragraphSpecs = new Map<number, ParagraphSpec>();
    let nextParaId = 1;
    g.__lim_text = {
      bindParagraph(_node, spec) {
        const id = nextParaId++;
        paragraphSpecs.set(id, spec);
        const picture = harness.mock.core.skia.recordPicture(
          [],
        ) as unknown as ReactivePictureHandle;
        return { id, picture, width: 220, height: 22 };
      },
      updateParagraph(id, _node, spec) {
        paragraphSpecs.set(id, spec);
        const picture = harness.mock.core.skia.recordPicture(
          [],
        ) as unknown as ReactivePictureHandle;
        return { picture, width: 220, height: 22 };
      },
      destroyParagraph(id) {
        paragraphSpecs.delete(id);
      },
      placeholderRects(id) {
        const spec = paragraphSpecs.get(id);
        const count = (spec?.runs ?? []).filter((r) => r.kind === 'placeholder').length;
        return Array.from({ length: count }, (_, i) => [28 + i * 24, 2, 48 + i * 24, 22] as const);
      },
    };

    const intents: UiIntent[] = [];
    const overlay = createTsOverlayStore((i) => intents.push(i));
    const store = createDiscussionStore({
      emitIntent: (i): UiIntentEmitResult => {
        intents.push(i);
        return { ok: true };
      },
      overlay,
    });

    const emoteComment = makeComment({
      rpid: '801',
      message: '前文[doge]后文 BV1xx411c7mD',
      emotes: [{ text: '[doge]', assetKey: 'm:emote-doge', size: 1 }],
      pictures: [],
      repliesPreview: [],
      replyCount: 0,
    });
    const threadProj = makeProjection({
      items: [emoteComment],
      thread: {
        rootRpid: '801',
        root: emoteComment,
        items: [
          makeComment({
            rpid: '802',
            memberName: '楼中楼用户',
            message: '回复[doge]结束',
            emotes: [{ text: '[doge]', assetKey: 'm:emote-doge', size: 1 }],
            pictures: [],
            repliesPreview: [],
            replyCount: 0,
          }),
        ],
        total: 1,
        loading: false,
        hasMore: false,
        error: null,
        highlightRpid: '',
      },
    });
    const addr = signal<CommentsPageAddress>(makeAddress(threadProj));

    activeApp = mountLimApp(
      (scope) =>
        mountCommentsPage(scope, {
          address: addr,
          dark: signal(false),
          reduced: signal(true),
          interactions: harness.interactions,
          stores: { discussion: store, overlay },
        }).node,
      { viewport: 1, root: harness.root },
    );
    flushAll();

    const activeEmoteBindings = () =>
      Array.from(harness.activeMediaBindings.values()).filter((b) => b.role === 'emote');

    const commentParagraphs = () =>
      Array.from(paragraphSpecs.values()).filter(
        (s) => s.text.includes('前文[doge]后文') || s.text.includes('回复[doge]结束'),
      );

    // 1. status = 'failed': 0 emote images mounted, raw [doge] preserved in both root and thread reply.
    expect(activeEmoteBindings()).toHaveLength(0);
    expect(commentParagraphs()).toHaveLength(2);
    for (const spec of commentParagraphs()) {
      expect((spec.runs ?? []).filter((r) => r.kind === 'placeholder')).toHaveLength(0);
    }

    // 2. status = 'pending': still 0 emote images mounted.
    emoteStatus = 'pending';
    bumpMediaImageStatusRevision();
    flushAll();
    expect(activeEmoteBindings()).toHaveLength(0);

    // 3. status = 'ready' + bumpMediaImageStatusRevision(): both root & reply swap to placeholder + <Image role="emote">.
    emoteStatus = 'ready';
    bumpMediaImageStatusRevision();
    flushAll();
    expect(activeEmoteBindings().map((b) => b.assetKey)).toEqual(['m:emote-doge', 'm:emote-doge']);
    for (const spec of commentParagraphs()) {
      expect((spec.runs ?? []).filter((r) => r.kind === 'placeholder')).toHaveLength(1);
      const joinedText = (spec.runs ?? [])
        .filter((r) => r.kind === 'text')
        .map((r) => r.text)
        .join('');
      expect(joinedText.includes('[doge]')).toBe(false);
    }

    activeApp.unmount();
    activeApp = null;
    expect(harness.activeMediaBindings.size).toBe(0);
    expect(harness.mock.liveNodeCount()).toBe(1);
    expect(harness.mock.core.engine.slotCount()).toBe(0);
  });

  test('c1_07: CommentRow avatar keeps 32x32 visual size inside a centered 44x44 hit target with -6dp margin', () => {
    const harness = setupHarness(412, 860);
    activeHarness = harness;
    const t = harness.mock.core.taffy;

    const overlay = createTsOverlayStore(() => {});
    const store = createDiscussionStore({
      emitIntent: (): UiIntentEmitResult => ({ ok: true }),
      overlay,
    });
    store.sync(makeProjection());

    activeApp = mountLimApp(
      (scope) =>
        CommentListPanel(scope, {
          store,
          overlay,
          width: signal(400),
          narrow: signal(true),
          coarse: signal(true),
          palette: signal(resolvePalette(false)),
          reduced: signal(true),
          interactions: harness.interactions,
          embedded: true,
          showComposerBar: false,
        }),
      { viewport: 1, root: harness.root },
    );
    flushAll();

    const avatarBtns = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && (s.label ?? '').includes('测试用户'),
    );
    expect(avatarBtns.length).toBeGreaterThanOrEqual(1);
    const avatarHitNode = avatarBtns[0]!;
    const hitStyle = harness.mock.getNodeStyle(avatarHitNode)!;
    expect(hitStyle.size?.width).toEqual(t.Dimension.length(44));
    expect(hitStyle.size?.height).toEqual(t.Dimension.length(44));
    expect(hitStyle.minSize?.width).toEqual(t.Dimension.length(44));
    expect(hitStyle.minSize?.height).toEqual(t.Dimension.length(44));
    expect(hitStyle.margin?.top).toEqual(t.LengthPercentageAuto.length(-6));
    expect(hitStyle.margin?.right).toEqual(t.LengthPercentageAuto.length(-6));
    expect(hitStyle.margin?.bottom).toEqual(t.LengthPercentageAuto.length(-6));
    expect(hitStyle.margin?.left).toEqual(t.LengthPercentageAuto.length(-6));

    // Visual Avatar child remains exact 32x32dp
    const visualAvatar = harness.mock.core.engine.children(avatarHitNode)[0]!;
    const visualStyle = harness.mock.getNodeStyle(visualAvatar)!;
    expect(visualStyle.size?.width).toEqual(t.Dimension.length(32));
    expect(visualStyle.size?.height).toEqual(t.Dimension.length(32));

    activeApp.unmount();
    activeApp = null;
    expect(harness.mock.liveNodeCount()).toBe(1);
    expect(harness.mock.core.engine.slotCount()).toBe(0);
  });

  test('W7-A: CommentComposer animates 14dp emote panel disclosure, 6dp pack switch slide, and resets grid/pack scroll to top on pack switch and reopen', async () => {
    const harness = setupHarness(412, 860);
    activeHarness = harness;
    // Use mock tween engine so 160ms disclosure & pack-switch tweens step deterministically
    g.__lim_motion = undefined;

    const scrollToCalls: Array<{ id: number; axes: string; offset: readonly [number, number] }> =
      [];
    const axesById = new Map<number, string>();
    const origScroll = g.__lim_scroll!;
    g.__lim_scroll = {
      ...origScroll,
      create(slot, cfg) {
        const id = origScroll.create(slot, cfg);
        axesById.set(id, cfg?.axes ?? 'vertical');
        return id;
      },
      scrollTo(id, offset) {
        scrollToCalls.push({ id, axes: axesById.get(id) ?? 'vertical', offset });
        origScroll.scrollTo(id, offset);
      },
    };

    const { TsOverlayHost } = await import('../../layouts/TsOverlayHost');
    const { openCommentComposer } = await import('../../features/discussion/CommentComposer');
    const overlay = createTsOverlayStore(() => {});
    const store = createDiscussionStore({
      emitIntent: (): UiIntentEmitResult => ({ ok: true }),
      overlay,
    });
    store.sync(makeProjection());

    const reducedSig = signal(false);
    activeApp = mountLimApp(
      (scope) =>
        TsOverlayHost(scope, {
          store: overlay,
          width: () => 412,
          height: () => 860,
          safeArea: () => ({ top: 0, right: 0, bottom: 0, left: 0 }),
          coarse: () => true,
          dark: () => false,
          reduced: reducedSig,
          interactions: harness.interactions,
        }).node,
      { viewport: 1, root: harness.root },
    );
    flushAll();

    openCommentComposer({
      overlay,
      store,
      target: { targetKey: 'w7a:emote-motion', initialGrid: false },
      palette: () => resolvePalette(false),
      reduced: reducedSig,
      coarse: () => true,
      interactions: harness.interactions,
    });
    flushAll();

    // 1. Toggle emote panel open -> 14dp slide-up fade-in mounts panel
    const openBtn = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '选择表情',
    )[0]!;
    expect(harness.interactions.dispatchClick(openBtn)).toBeTrue();
    flushAll();

    // Panel is mounted immediately and settles after 160ms
    const packTabs = harness.findA11yNodes((s) => s.role === A11yRole.Tab);
    expect(packTabs.length).toBeGreaterThanOrEqual(2);
    stepMockTweens(0.17);
    flushAll();

    // 2. Switch to second emote pack -> grid scrolls back to [0, 0] and plays 6dp slide-in fade
    scrollToCalls.length = 0;
    expect(harness.interactions.dispatchClick(packTabs[1]!)).toBeTrue();
    flushAll();
    expect(
      scrollToCalls.some((c) => c.axes === 'vertical' && c.offset[0] === 0 && c.offset[1] === 0),
    ).toBeTrue();
    stepMockTweens(0.08);
    stepMockTweens(0.1);
    flushAll();

    // 3. Close emote panel -> stays mounted during 160ms symmetric exit, then unmounts on settle
    const closeBtn = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '切换键盘',
    )[0]!;
    expect(harness.interactions.dispatchClick(closeBtn)).toBeTrue();
    flushAll();
    expect(harness.findA11yNodes((s) => s.role === A11yRole.Tab).length).toBeGreaterThanOrEqual(2);

    // Interrupt close mid-flight by reopening -> resets pack to 0 and scrolls BOTH grid & pack strip to [0, 0]
    stepMockTweens(0.05);
    scrollToCalls.length = 0;
    const reopenBtn = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '选择表情',
    )[0]!;
    expect(harness.interactions.dispatchClick(reopenBtn)).toBeTrue();
    flushAll();
    expect(
      scrollToCalls.some((c) => c.axes === 'vertical' && c.offset[0] === 0 && c.offset[1] === 0),
    ).toBeTrue();
    expect(
      scrollToCalls.some((c) => c.axes === 'horizontal' && c.offset[0] === 0 && c.offset[1] === 0),
    ).toBeTrue();
    const reopenedTabs = harness.findA11yNodes((s) => s.role === A11yRole.Tab);
    expect(harness.a11yNodes.get(reopenedTabs[0]!)?.selected).toBeTrue();

    // Complete close cleanly and verify zero leaks
    stepMockTweens(0.17);
    flushAll();
    overlay.dismiss(true);
    flushAll();
    resetMockTweens();

    activeApp.unmount();
    activeApp = null;
    expect(harness.mock.liveNodeCount()).toBe(1);
    expect(harness.mock.core.engine.slotCount()).toBe(0);
  });
});
