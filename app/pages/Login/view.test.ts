import { afterEach, describe, expect, test } from 'bun:test';
import { flushAll, mountLimApp, signal, type MountedLimApp } from '@lim/signals-runtime';
import type {
  Dim,
  LP,
  LimCoreGlobal,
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
import type { LoginProjection } from '../../contracts/account';
import type { PageFrame } from '../../contracts/page';
import type {
  LimMediaImageGlobal,
  MediaImageBindOptions,
  MediaImageRole,
} from '../../native/mediaImage';
import type { LimMotionGlobal } from '../../native/motion';
import type { LimScrollGlobal } from '../../native/scroll';
import { emitUiIntent, setTestUiIntentSink, type UiIntent } from '../../native/uiIntents';
import { createLoginStore } from '../../stores/login';
import { DURATION } from '../../theme/motion';
import { DARK_PALETTE, LIGHT_PALETTE, color4f, edgeMargin } from '../../theme/tokens';
import {
  LOGIN_ACCOUNT_CARD_HEIGHT,
  LOGIN_ACTION_BUTTON_WIDTH,
  LOGIN_QR_BOX_SIZE,
  LOGIN_QR_CARD_MAX_WIDTH,
  LOGIN_QR_INNER_SIZE,
  LOGIN_QR_PLACEHOLDER_ICON_SIZE,
  LOGIN_QUICK_LINK_ROW_HEIGHT,
  LOGIN_SIGNED_MAX_WIDTH,
  LoginView,
  mountLoginPage,
  type LoginPageAddress,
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

function dimLength(dim: Dim | LP | undefined): number | undefined {
  if (dim === undefined) return undefined;
  const raw = dim as unknown as DimLike;
  return raw.tag === 'length' ? raw.value : undefined;
}

function makeFrame(width: number, height: number): PageFrame {
  const edge = edgeMargin(width);
  const maxContent = width < 1280 ? 768 : 832;
  const available = Math.max(1, width - edge * 2);
  const contentWidth = Math.min(available, maxContent);
  const x = edge + (available - contentWidth) / 2;
  const top = 52 + edge;
  const bottom = 0;
  return {
    x,
    y: top,
    width: contentWidth,
    height: Math.max(1, height - top - bottom),
    top: 0,
    bottom,
  };
}

function makeLoginProjection(overrides: Partial<LoginProjection> = {}): LoginProjection {
  return {
    status: 'anonymous',
    sessionExpired: false,
    pending: false,
    loading: false,
    authenticated: false,
    hasQr: false,
    qrAsset: '',
    error: '',
    user: {
      name: '',
      uid: '',
      mid: '0',
      avatarAsset: '',
    },
    ...overrides,
  };
}

interface MediaBindingRecord {
  readonly id: number;
  readonly node: NodeHandle;
  assetKey: string;
  role: MediaImageRole;
  opts: MediaImageBindOptions | undefined;
}

interface ClockRecord {
  readonly id: number;
  readonly slot: SlotHandle<'scalar'>;
  readonly speed: number;
  running: boolean;
}

interface TestHarness {
  readonly mock: ReturnType<typeof createStrictMockLimCore>;
  readonly root: NodeHandle;
  readonly interactions: InteractionRegistry;
  readonly a11yNodes: Map<NodeHandle, LimA11yNodeSpec>;
  readonly activeScrolls: Set<number>;
  readonly activeClocks: Map<number, ClockRecord>;
  readonly activeMediaBindings: Map<number, MediaBindingRecord>;
  readonly mediaBindLog: Array<{
    readonly op: 'bind' | 'update' | 'unbind';
    readonly id: number;
    readonly assetKey?: string | undefined;
    readonly role?: MediaImageRole | undefined;
    readonly opts?: MediaImageBindOptions | undefined;
  }>;
  readonly activeCapabilities: Map<NodeHandle, number>;
  findA11yNodes(predicate: (spec: LimA11yNodeSpec) => boolean): NodeHandle[];
  walkSubtree(node: NodeHandle): NodeHandle[];
  cleanup(): void;
}

function setupHarness(width = 390, height = 844): TestHarness {
  const mock = createStrictMockLimCore();
  g.__lim_core = mock.core;
  const root = mock.core.engine.createViewport(1, { width, height }, 2);

  const a11yNodes = new Map<NodeHandle, LimA11yNodeSpec>();
  const activeCapabilities = new Map<NodeHandle, number>();
  const activeScrolls = new Set<number>();
  const activeClocks = new Map<number, ClockRecord>();
  const activeMediaBindings = new Map<number, MediaBindingRecord>();
  const mediaBindLog: TestHarness['mediaBindLog'] = [];

  let nextScrollId = 1;
  let nextClockId = 1;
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

  g.__lim_motion = {
    createSpring: () => 0,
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
    createElastic: () => 0,
    setElasticTarget() {},
    impulseElastic() {},
    snapElastic() {},
    destroyElastic() {},
    createClock(slot, speed = 1) {
      const id = nextClockId++;
      activeClocks.set(id, { id, slot, speed, running: false });
      return id;
    },
    setClockRunning(id, running) {
      const rec = activeClocks.get(id);
      if (rec) rec.running = running;
    },
    destroyClock(id) {
      activeClocks.delete(id);
    },
    isActive(id) {
      return activeClocks.get(id)?.running === true;
    },
    hasActiveAnimations() {
      for (const rec of activeClocks.values()) {
        if (rec.running) return true;
      }
      return false;
    },
  };

  g.__lim_media_image = {
    bind(node, assetKey, role, _imageSlot, _alphaSlot, opts) {
      const id = nextMediaId++;
      activeMediaBindings.set(id, { id, node, assetKey, role, opts });
      mediaBindLog.push({ op: 'bind', id, assetKey, role, opts });
      const picture = mock.core.skia.recordPicture([]) as unknown as ReactivePictureHandle;
      return { id, picture };
    },
    update(id, assetKey, role, opts) {
      const rec = activeMediaBindings.get(id);
      if (!rec) return false;
      rec.assetKey = assetKey;
      rec.role = role;
      rec.opts = opts;
      mediaBindLog.push({ op: 'update', id, assetKey, role, opts });
      return true;
    },
    unbind(id) {
      mediaBindLog.push({ op: 'unbind', id });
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
      if (predicate(spec)) matches.push(node);
    }
    return matches;
  }

  function cleanup(): void {
    setTestUiIntentSink(null);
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
    activeClocks,
    activeMediaBindings,
    mediaBindLog,
    activeCapabilities,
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

describe('LoginStore domain state & semantic intents', () => {
  test('derives QR loading, ready, placeholder, expired, error, and signed-in states accurately', () => {
    const intents: UiIntent[] = [];
    const store = createLoginStore((intent) => intents.push(intent));

    // Initial anonymous placeholder state
    expect(store.signed()).toBeFalse();
    expect(store.poll()).toBeFalse();
    expect(store.expired()).toBeFalse();
    expect(store.requesting()).toBeFalse();
    expect(store.busy()).toBeFalse();
    expect(store.imageMode()).toBe('placeholder');
    expect(store.qrAsset()).toBe('');
    expect(store.showError()).toBeFalse();
    expect(store.actionLabel()).toBe('获取二维码');
    expect(store.actionVariant()).toBe('primary');
    expect(store.actionOp()).toBe('startQr');
    expect(store.laterLabel()).toBe('稍后登录');
    expect(store.links().map((l) => l.dest)).toEqual(['favorites', 'history', 'later', 'messages']);

    // Loading state hides error banner and enters skeleton mode
    store.sync(
      makeLoginProjection({
        status: 'anonymous',
        loading: true,
        authenticated: false,
        error: '旧错误信息',
      }),
    );
    expect(store.requesting()).toBeTrue();
    expect(store.busy()).toBeTrue();
    expect(store.imageMode()).toBe('loading');
    expect(store.showError()).toBeFalse();

    // Waiting with QR asset -> resource mode & secondary poll button
    store.sync(
      makeLoginProjection({
        status: 'waiting',
        hasQr: true,
        qrAsset: 'm:12',
        pending: false,
        loading: false,
      }),
    );
    expect(store.signed()).toBeFalse();
    expect(store.poll()).toBeTrue();
    expect(store.requesting()).toBeFalse();
    expect(store.busy()).toBeFalse();
    expect(store.imageMode()).toBe('resource');
    expect(store.qrAsset()).toBe('m:12');
    expect(store.actionLabel()).toBe('刷新状态');
    expect(store.actionVariant()).toBe('secondary');
    expect(store.actionOp()).toBe('pollQr');

    // Polling while pending -> stays resource mode, busy is true, error remains visible if present
    store.sync(
      makeLoginProjection({
        status: 'waiting',
        hasQr: true,
        qrAsset: 'm:12',
        pending: true,
        error: '暂时无法刷新登录状态，请检查网络后重试。',
      }),
    );
    expect(store.poll()).toBeTrue();
    expect(store.requesting()).toBeFalse();
    expect(store.busy()).toBeTrue();
    expect(store.imageMode()).toBe('resource');
    expect(store.showError()).toBeTrue();

    // Expired state -> invalidates QR resource, shows placeholder & error & primary retry button
    store.sync(
      makeLoginProjection({
        status: 'expired',
        hasQr: true,
        qrAsset: 'm:12',
        pending: false,
        error: '登录二维码已过期，请重新获取。',
      }),
    );
    expect(store.expired()).toBeTrue();
    expect(store.poll()).toBeFalse();
    expect(store.imageMode()).toBe('placeholder');
    expect(store.qrAsset()).toBe('');
    expect(store.showError()).toBeTrue();
    expect(store.actionLabel()).toBe('重新获取二维码');
    expect(store.actionVariant()).toBe('primary');
    expect(store.actionOp()).toBe('startQr');

    // Re-requesting from expired -> loading skeleton & error hidden
    store.sync(
      makeLoginProjection({
        status: 'expired',
        hasQr: true,
        qrAsset: 'm:12',
        pending: true,
        error: '登录二维码已过期，请重新获取。',
      }),
    );
    expect(store.requesting()).toBeTrue();
    expect(store.busy()).toBeTrue();
    expect(store.imageMode()).toBe('loading');
    expect(store.showError()).toBeFalse();

    // Signed-in state vs sessionExpired vs active renewal QR
    store.sync(
      makeLoginProjection({
        status: 'authenticated',
        authenticated: true,
        sessionExpired: false,
        hasQr: false,
        user: { name: ' 喵春 ', uid: '10086', mid: '10086', avatarAsset: 'm:99' },
      }),
    );
    expect(store.signed()).toBeTrue();
    expect(store.account()).toEqual({
      displayName: '喵春',
      caption: 'UID 10086',
      mid: '10086',
      canOpenSpace: true,
      avatarAsset: 'm:99',
    });

    // Session expired forces QR login view even when status === 'authenticated'
    store.sync(
      makeLoginProjection({
        status: 'authenticated',
        authenticated: true,
        sessionExpired: true,
        hasQr: false,
      }),
    );
    expect(store.signed()).toBeFalse();

    // Renewal QR while authenticated also exits signed view into poll mode
    store.sync(
      makeLoginProjection({
        status: 'authenticated',
        authenticated: true,
        sessionExpired: false,
        hasQr: true,
        qrAsset: 'm:77',
      }),
    );
    expect(store.signed()).toBeFalse();
    expect(store.poll()).toBeTrue();
    expect(store.imageMode()).toBe('resource');

    // Fallback account name & caption when fields are empty/invalid
    store.sync(
      makeLoginProjection({
        status: 'authenticated',
        authenticated: true,
        user: { name: '   ', uid: '', mid: '0', avatarAsset: '' },
      }),
    );
    expect(store.signed()).toBeTrue();
    expect(store.account()).toEqual({
      displayName: '我的账号',
      caption: '已登录 B 站账号',
      mid: '0',
      canOpenSpace: false,
      avatarAsset: '',
    });

    // reset() clears auth, QR, pending, error, and user projection state
    store.sync(
      makeLoginProjection({
        status: 'waiting',
        hasQr: true,
        qrAsset: 'm:10',
        pending: true,
        error: '错误',
        user: { name: 'A', uid: '1', mid: '1', avatarAsset: 'm:2' },
      }),
    );
    store.reset();
    expect(store.signed()).toBeFalse();
    expect(store.poll()).toBeFalse();
    expect(store.busy()).toBeFalse();
    expect(store.imageMode()).toBe('placeholder');
    expect(store.qrAsset()).toBe('');
    expect(store.error()).toBe('');
    expect(store.account()).toEqual({
      displayName: '我的账号',
      caption: '已登录 B 站账号',
      mid: '0',
      canOpenSpace: false,
      avatarAsset: '',
    });

    expect(intents).toEqual([]);
  });

  test('dispatches every Login UiIntent and enforces busy/disabled/mid guards', () => {
    const intents: UiIntent[] = [];
    const store = createLoginStore((intent) => intents.push(intent));

    // 1. startQr from idle
    store.submitPrimaryAction();

    // 2. blocked while busy
    store.sync(makeLoginProjection({ status: 'anonymous', pending: true }));
    store.submitPrimaryAction();

    // 3. pollQr when waiting
    store.sync(makeLoginProjection({ status: 'waiting', hasQr: true, qrAsset: 'm:1' }));
    store.submitPrimaryAction();

    // 4. startQr when expired
    store.sync(makeLoginProjection({ status: 'expired', hasQr: true, qrAsset: 'm:1' }));
    store.submitPrimaryAction();

    // 5. deferLogin -> replace('search')
    store.deferLogin();

    // 6. openAccountSpace: invalid/zero mid -> ignored; safe int -> number; large u64 -> string
    store.sync(
      makeLoginProjection({
        status: 'authenticated',
        authenticated: true,
        user: { name: 'Zero', uid: '', mid: '0', avatarAsset: '' },
      }),
    );
    store.openAccountSpace();

    store.sync(
      makeLoginProjection({
        status: 'authenticated',
        authenticated: true,
        user: { name: 'SafeInt', uid: '42', mid: '42', avatarAsset: '' },
      }),
    );
    store.openAccountSpace();

    store.sync(
      makeLoginProjection({
        status: 'authenticated',
        authenticated: true,
        user: {
          name: 'BigMid',
          uid: '18446744073709551615',
          mid: '18446744073709551615',
          avatarAsset: '',
        },
      }),
    );
    store.openAccountSpace();

    // 7. Quick links
    store.openQuickLink('favorites');
    store.openQuickLink('history');
    store.openQuickLink('later');
    store.openQuickLink('messages');

    // 8. Logout allowed when !pending, blocked when pending
    store.logout();
    store.sync(
      makeLoginProjection({
        status: 'authenticated',
        authenticated: true,
        pending: true,
      }),
    );
    store.logout();

    expect(intents).toEqual([
      { kind: 'loginAction', op: 'startQr' },
      { kind: 'loginAction', op: 'pollQr' },
      { kind: 'loginAction', op: 'startQr' },
      { kind: 'replace', route: 'search' },
      { kind: 'go', route: 'space', params: { mid: 42 } },
      { kind: 'go', route: 'space', params: { mid: '18446744073709551615' } },
      { kind: 'go', route: 'favorites' },
      { kind: 'go', route: 'history', params: { tab: 'cloud' } },
      { kind: 'go', route: 'later' },
      { kind: 'go', route: 'messages' },
      { kind: 'loginAction', op: 'logout' },
    ]);
  });
});

describe('LoginView pure TS Signals QR states, Image(role="qr"), signed-in UI & lifecycle', () => {
  test('renders QR loading/resource/placeholder/expired/error states and binds Image with role="qr" and fit="contain"', () => {
    const harness = setupHarness(390, 844);
    activeHarness = harness;

    const width = signal(390);
    const height = signal(844);
    const viewportHeight = signal(844);
    const frame = signal<PageFrame>(makeFrame(390, 844));
    const dark = signal(false);
    const reduced = signal(false);
    const intents: UiIntent[] = [];

    const store = createLoginStore(
      (intent) => intents.push(intent),
      makeLoginProjection({
        status: 'anonymous',
        loading: true,
        authenticated: false,
        error: '加载中应隐藏的旧错误',
      }),
    );

    activeApp = mountLimApp(
      (scope) =>
        LoginView(scope, {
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

    // Must never duplicate TopBar's back button
    expect(
      harness.findA11yNodes((spec) => spec.role === A11yRole.Button && spec.label === '返回'),
    ).toHaveLength(0);

    // 1. Loading state: 194x194 white outlined QR box with 168x168 radius-8 Skeleton, no Image binding
    expect(harness.activeMediaBindings.size).toBe(0);
    const findQrBox = (): NodeHandle => {
      const nodes = harness.walkSubtree(harness.root).filter((n) => {
        const st = harness.mock.getNodeStyle(n);
        return (
          dimLength(st?.size?.width) === LOGIN_QR_BOX_SIZE &&
          dimLength(st?.size?.height) === LOGIN_QR_BOX_SIZE
        );
      });
      expect(nodes).toHaveLength(1);
      return nodes[0]!;
    };

    const qrBoxNode = findQrBox();
    const qrBoxVisual = harness.mock.getNodeVisual(qrBoxNode);
    expect(qrBoxVisual?.shape).toMatchObject({ kind: 'SelfRRect', radius: 12 });
    expect(qrBoxVisual?.underlay).toHaveLength(2);
    expect(qrBoxVisual?.underlay?.[0]).toMatchObject({
      op: 'shape',
      paint: { color: color4f('#ffffff') },
    });

    const skelChildren = harness.mock.core.engine.children(qrBoxNode);
    expect(skelChildren).toHaveLength(1);
    expect(dimLength(harness.mock.getNodeStyle(skelChildren[0]!)?.size?.width)).toBe(
      LOGIN_QR_INNER_SIZE,
    );
    expect(dimLength(harness.mock.getNodeStyle(skelChildren[0]!)?.size?.height)).toBe(
      LOGIN_QR_INNER_SIZE,
    );
    expect(harness.mock.getNodeVisual(skelChildren[0]!)?.shape).toMatchObject({
      kind: 'RRect',
      rx: 8,
      ry: 8,
    });

    // Error banner hidden while requesting
    expect(harness.findA11yNodes((spec) => spec.label === '加载中应隐藏的旧错误')).toHaveLength(0);

    // Primary button busy: disabled, opacity 0.42, spinner clock active, click ignored
    expect(harness.activeClocks.size).toBe(1);
    const loadingBtn = harness.findA11yNodes(
      (spec) => spec.role === A11yRole.Button && spec.label === '获取二维码',
    )[0]!;
    expect(harness.a11yNodes.get(loadingBtn)?.disabled).toBeTrue();
    expect(harness.mock.getNodeVisual(loadingBtn)?.layer?.opacity).toBe(0.42);
    expect(dimLength(harness.mock.getNodeStyle(loadingBtn)?.size?.width)).toBe(
      LOGIN_ACTION_BUTTON_WIDTH,
    );
    expect(dimLength(harness.mock.getNodeStyle(loadingBtn)?.size?.height)).toBe(44);
    harness.interactions.dispatchClick(loadingBtn);
    expect(intents).toEqual([]);

    // 2. Ready (resource) state: Image bound with role === 'qr' and fit === 'contain'
    store.sync(
      makeLoginProjection({
        status: 'waiting',
        hasQr: true,
        qrAsset: 'm:42',
        pending: false,
        loading: false,
      }),
    );
    flushAll();

    expect(harness.activeClocks.size).toBe(0);
    expect(harness.activeMediaBindings.size).toBe(1);
    const qrBinding = Array.from(harness.activeMediaBindings.values())[0]!;
    expect(qrBinding.assetKey).toBe('m:42');
    expect(qrBinding.role).toBe('qr');
    expect(qrBinding.opts).toStrictEqual({
      reveal: { durationMs: DURATION.standard, curve: [1 / 3, 2 / 3, 2 / 3, 1] },
      visibilitySlot: undefined,
      fit: 'contain',
      width: LOGIN_QR_INNER_SIZE,
      height: LOGIN_QR_INNER_SIZE,
      radius: 0,
    });

    // Updating qrAsset while remaining in resource mode updates in place with role='qr' & fit='contain'
    store.sync(
      makeLoginProjection({
        status: 'waiting',
        hasQr: true,
        qrAsset: 'm:43',
      }),
    );
    flushAll();

    expect(harness.activeMediaBindings.size).toBe(1);
    expect(qrBinding.assetKey).toBe('m:43');
    expect(qrBinding.role).toBe('qr');
    expect(qrBinding.opts?.fit).toBe('contain');
    expect(harness.mediaBindLog.some((e) => e.op === 'update' && e.assetKey === 'm:43')).toBeTrue();

    // Refresh button switches to secondary style (soft fill + 1dp stroke) and emits pollQr
    const pollBtn = harness.findA11yNodes(
      (spec) => spec.role === A11yRole.Button && spec.label === '刷新状态',
    )[0]!;
    expect(harness.a11yNodes.get(pollBtn)?.disabled).toBeFalse();
    expect(harness.mock.getNodeVisual(pollBtn)?.underlay).toHaveLength(2);
    expect(harness.mock.getNodeVisual(pollBtn)?.underlay?.[0]).toMatchObject({
      op: 'shape',
      paint: { color: color4f(LIGHT_PALETTE.soft) },
    });
    expect(harness.interactions.dispatchClick(pollBtn)).toBeTrue();
    expect(intents).toEqual([{ kind: 'loginAction', op: 'pollQr' }]);

    // 3. Expired + Error state: QR Image unbound, 88dp qr-code placeholder icon rendered, error banner shown
    store.sync(
      makeLoginProjection({
        status: 'expired',
        hasQr: true,
        qrAsset: 'm:43',
        error: '登录二维码已过期，请重新获取。',
      }),
    );
    flushAll();

    expect(harness.activeMediaBindings.size).toBe(0);
    expect(harness.mediaBindLog.some((e) => e.op === 'unbind' && e.id === qrBinding.id)).toBeTrue();

    const placeholderChildren = harness.mock.core.engine.children(findQrBox());
    expect(placeholderChildren).toHaveLength(1);
    expect(dimLength(harness.mock.getNodeStyle(placeholderChildren[0]!)?.size?.width)).toBe(
      LOGIN_QR_PLACEHOLDER_ICON_SIZE,
    );
    expect(dimLength(harness.mock.getNodeStyle(placeholderChildren[0]!)?.size?.height)).toBe(
      LOGIN_QR_PLACEHOLDER_ICON_SIZE,
    );

    // Verify error banner text and rounded-10 soft danger container
    const errorLabelNodes = harness.findA11yNodes(
      (spec) => spec.label === '登录二维码已过期，请重新获取。',
    );
    expect(errorLabelNodes).toHaveLength(1);
    const errorBannerNodes = harness.walkSubtree(harness.root).filter((n) => {
      const vis = harness.mock.getNodeVisual(n);
      return vis?.shape?.kind === 'SelfRRect' && 'radius' in vis.shape && vis.shape.radius === 10;
    });
    expect(errorBannerNodes).toHaveLength(1);
    expect(
      dimLength(harness.mock.getNodeStyle(errorBannerNodes[0]!)?.size?.height),
    ).toBeUndefined();
    expect(harness.mock.getNodeVisual(errorBannerNodes[0]!)?.underlay?.[0]).toMatchObject({
      op: 'shape',
      paint: { color: color4f(LIGHT_PALETTE.danger, 0.09) },
    });

    // Primary button switches back to primary style ('重新获取二维码') and emits startQr
    const retryBtn = harness.findA11yNodes(
      (spec) => spec.role === A11yRole.Button && spec.label === '重新获取二维码',
    )[0]!;
    expect(harness.mock.getNodeVisual(retryBtn)?.underlay).toHaveLength(1);
    expect(harness.mock.getNodeVisual(retryBtn)?.underlay?.[0]).toMatchObject({
      op: 'shape',
      paint: { color: color4f(LIGHT_PALETTE.cta) },
    });
    expect(harness.interactions.dispatchClick(retryBtn)).toBeTrue();

    // 4. Later button emits replace('search')
    const laterBtn = harness.findA11yNodes(
      (spec) => spec.role === A11yRole.Button && spec.label === '稍后登录',
    )[0]!;
    expect(harness.interactions.dispatchClick(laterBtn)).toBeTrue();

    expect(intents).toEqual([
      { kind: 'loginAction', op: 'pollQr' },
      { kind: 'loginAction', op: 'startQr' },
      { kind: 'replace', route: 'search' },
    ]);
  });

  test('renders signed-in account card, quick links, logout button, mid guard, and dispatches all intents', () => {
    const harness = setupHarness(1138, 711);
    activeHarness = harness;

    const width = signal(1138);
    const height = signal(711);
    const viewportHeight = signal(711);
    const frame = signal<PageFrame>(makeFrame(1138, 711));
    const dark = signal(false);
    const reduced = signal(false);
    const intents: UiIntent[] = [];

    const store = createLoginStore(
      (intent) => intents.push(intent),
      makeLoginProjection({
        status: 'authenticated',
        authenticated: true,
        user: {
          name: '喵春',
          uid: '7788',
          mid: '7788',
          avatarAsset: 'm:88',
        },
      }),
    );

    activeApp = mountLimApp(
      (scope) =>
        LoginView(scope, {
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

    // Avatar bound with role === 'avatar' & assetKey === 'm:88' and 52dp soft circle background
    expect(harness.activeMediaBindings.size).toBe(1);
    const avatarBinding = Array.from(harness.activeMediaBindings.values())[0]!;
    expect(avatarBinding.role).toBe('avatar');
    expect(avatarBinding.assetKey).toBe('m:88');

    const avatarNodes = harness.walkSubtree(harness.root).filter((n) => {
      const st = harness.mock.getNodeStyle(n);
      return dimLength(st?.size?.width) === 52 && dimLength(st?.size?.height) === 52;
    });
    expect(avatarNodes.length).toBeGreaterThanOrEqual(1);
    const avatarBox = avatarNodes.find((n) => {
      const vis = harness.mock.getNodeVisual(n);
      return vis?.underlay?.[0]?.op === 'shape';
    })!;
    expect(harness.mock.getNodeVisual(avatarBox)?.underlay?.[0]).toMatchObject({
      op: 'shape',
      paint: { color: color4f(LIGHT_PALETTE.soft) },
    });

    // Account card: 448x84, radius 20, outlined (fill + stroke)
    const accountBtn = harness.findA11yNodes(
      (spec) => spec.role === A11yRole.Button && spec.label === '喵春',
    )[0]!;
    expect(dimLength(harness.mock.getNodeStyle(accountBtn)?.size?.width)).toBe(
      LOGIN_SIGNED_MAX_WIDTH,
    );
    expect(dimLength(harness.mock.getNodeStyle(accountBtn)?.size?.height)).toBe(
      LOGIN_ACCOUNT_CARD_HEIGHT,
    );
    expect(harness.mock.getNodeVisual(accountBtn)?.shape).toMatchObject({
      kind: 'SelfRRect',
      radius: 20,
    });
    expect(harness.mock.getNodeVisual(accountBtn)?.underlay).toHaveLength(2);
    expect(harness.a11yNodes.get(accountBtn)?.description).toBe('UID 7788');

    // Quick links card: 448 x (4 * 56), radius 20, outlined, 3 dividers inset 16dp on both sides
    const linksCards = harness.walkSubtree(harness.root).filter((n) => {
      const st = harness.mock.getNodeStyle(n);
      return (
        dimLength(st?.size?.width) === LOGIN_SIGNED_MAX_WIDTH &&
        dimLength(st?.size?.height) === 4 * LOGIN_QUICK_LINK_ROW_HEIGHT
      );
    });
    expect(linksCards).toHaveLength(1);
    expect(harness.mock.getNodeVisual(linksCards[0]!)?.underlay).toHaveLength(2);

    const dividers = harness.walkSubtree(linksCards[0]!).filter((n) => {
      const st = harness.mock.getNodeStyle(n);
      return dimLength(st?.size?.height) === 1;
    });
    expect(dividers).toHaveLength(3);
    for (const divNode of dividers) {
      const st = harness.mock.getNodeStyle(divNode);
      expect(dimLength(st?.inset?.left as unknown as LP)).toBe(16);
      expect(dimLength(st?.inset?.right as unknown as LP)).toBe(16);
    }

    // Click account card, all 4 quick links, and logout button
    const clickByLabel = (label: string): NodeHandle => {
      const matches = harness.findA11yNodes(
        (spec) => spec.role === A11yRole.Button && spec.label === label,
      );
      expect(matches).toHaveLength(1);
      expect(harness.interactions.dispatchClick(matches[0]!)).toBeTrue();
      return matches[0]!;
    };

    clickByLabel('喵春');
    clickByLabel('我的收藏');
    clickByLabel('云端历史');
    clickByLabel('稍后再看');
    clickByLabel('我的消息');
    const logoutBtn = clickByLabel('退出登录');

    expect(dimLength(harness.mock.getNodeStyle(logoutBtn)?.size?.width)).toBe(
      LOGIN_SIGNED_MAX_WIDTH,
    );
    expect(dimLength(harness.mock.getNodeStyle(logoutBtn)?.size?.height)).toBe(40);
    expect(harness.mock.getNodeVisual(logoutBtn)?.shape).toMatchObject({
      kind: 'RRect',
      radius: 20,
    });
    expect(harness.mock.getNodeVisual(logoutBtn)?.underlay?.[0]).toMatchObject({
      op: 'shape',
      paint: { color: color4f(LIGHT_PALETTE.danger, 0.09) },
    });

    expect(intents).toEqual([
      { kind: 'go', route: 'space', params: { mid: 7788 } },
      { kind: 'go', route: 'favorites' },
      { kind: 'go', route: 'history', params: { tab: 'cloud' } },
      { kind: 'go', route: 'later' },
      { kind: 'go', route: 'messages' },
      { kind: 'loginAction', op: 'logout' },
    ]);

    // Pending disables logout with opacity 0.42 and blocks clicks
    intents.length = 0;
    store.sync(
      makeLoginProjection({
        status: 'authenticated',
        authenticated: true,
        pending: true,
        user: { name: '喵春', uid: '7788', mid: '7788', avatarAsset: 'm:88' },
      }),
    );
    flushAll();

    expect(harness.a11yNodes.get(logoutBtn)?.disabled).toBeTrue();
    expect(harness.mock.getNodeVisual(logoutBtn)?.layer?.opacity).toBe(0.42);
    harness.interactions.dispatchClick(logoutBtn);
    expect(intents).toEqual([]);

    // Invalid/zero mid removes interactive button & chevron and uses fallback name/caption
    store.sync(
      makeLoginProjection({
        status: 'authenticated',
        authenticated: true,
        pending: false,
        user: { name: '', uid: '', mid: '0', avatarAsset: '' },
      }),
    );
    flushAll();

    expect(harness.activeMediaBindings.size).toBe(0);
    expect(
      harness.findA11yNodes((spec) => spec.role === A11yRole.Button && spec.label === '我的账号'),
    ).toHaveLength(0);
    expect(harness.findA11yNodes((spec) => spec.label === '我的账号')).toHaveLength(1);
    expect(harness.findA11yNodes((spec) => spec.label === '已登录 B 站账号')).toHaveLength(1);
  });

  test('adapts narrow/wide responsive layouts, light/dark themes, and reducedMotion', () => {
    const harness = setupHarness(390, 844);
    activeHarness = harness;

    const width = signal(390);
    const height = signal(844);
    const viewportHeight = signal(844);
    const frame = signal<PageFrame>(makeFrame(390, 844));
    const dark = signal(false);
    const reduced = signal(false);

    const store = createLoginStore(
      () => {},
      makeLoginProjection({
        status: 'waiting',
        hasQr: true,
        qrAsset: 'm:5',
        pending: true,
        error: '网络超时，请重试',
      }),
    );

    activeApp = mountLimApp(
      (scope) =>
        LoginView(scope, {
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

    const getScrollContent = (): NodeHandle => {
      const scrollRoot = harness.mock.core.engine.children(harness.root)[0]!;
      return harness.mock.core.engine.children(scrollRoot)[0]!;
    };

    // Compact (w = 390, frame.width = 358): QR card width 358, padding 21/29/25, button height 44
    const qrCardCompact = harness.mock.core.engine.children(getScrollContent())[0]!;
    const compactStyle = harness.mock.getNodeStyle(qrCardCompact);
    expect(dimLength(compactStyle?.size?.width)).toBe(358);
    expect(dimLength(compactStyle?.padding?.left)).toBe(21);
    expect(dimLength(compactStyle?.padding?.right)).toBe(21);
    expect(dimLength(compactStyle?.padding?.top)).toBe(29);
    expect(dimLength(compactStyle?.padding?.bottom)).toBe(25);

    const actionBtn = harness.findA11yNodes(
      (spec) => spec.role === A11yRole.Button && spec.label === '刷新状态',
    )[0]!;
    expect(dimLength(harness.mock.getNodeStyle(actionBtn)?.size?.height)).toBe(44);

    // reducedMotion toggles spinner clock running state & snaps phase slot to static 0.375
    expect(harness.activeClocks.size).toBe(1);
    const spinnerClock = Array.from(harness.activeClocks.values())[0]!;
    expect(spinnerClock.running).toBeTrue();

    reduced(true);
    flushAll();
    expect(spinnerClock.running).toBeFalse();
    expect(harness.mock.core.engine.getSlot(spinnerClock.slot)).toBeCloseTo(0.375, 4);

    reduced(false);
    flushAll();
    expect(spinnerClock.running).toBeTrue();

    // Wide (w = 1138, frame.width = 768): QR card capped at 384, padding 29/33/29, button height 40
    width(1138);
    height(711);
    viewportHeight(711);
    frame(makeFrame(1138, 711));
    flushAll();

    const wideStyle = harness.mock.getNodeStyle(qrCardCompact);
    expect(dimLength(wideStyle?.size?.width)).toBe(LOGIN_QR_CARD_MAX_WIDTH);
    expect(dimLength(wideStyle?.padding?.left)).toBe(29);
    expect(dimLength(wideStyle?.padding?.top)).toBe(33);
    expect(dimLength(wideStyle?.padding?.bottom)).toBe(29);
    expect(dimLength(harness.mock.getNodeStyle(actionBtn)?.size?.height)).toBe(40);

    // Hover under reducedMotion suppresses secondary hover highlight
    store.sync(
      makeLoginProjection({
        status: 'waiting',
        hasQr: true,
        qrAsset: 'm:5',
        pending: false,
        error: '网络超时，请重试',
      }),
    );
    flushAll();

    harness.interactions.dispatchHover(actionBtn);
    flushAll();
    expect(harness.mock.getNodeVisual(actionBtn)?.underlay?.[0]).toMatchObject({
      op: 'shape',
      paint: { color: color4f(LIGHT_PALETTE.hover) },
    });

    reduced(true);
    flushAll();
    expect(harness.mock.getNodeVisual(actionBtn)?.underlay?.[0]).toMatchObject({
      op: 'shape',
      paint: { color: color4f(LIGHT_PALETTE.soft) },
    });
    harness.interactions.dispatchHover([]);

    // Dark theme: QR card surface switches to dark, error banner uses 0.13 alpha, QR box stays #ffffff
    dark(true);
    flushAll();
    expect(harness.mock.getNodeVisual(qrCardCompact)?.underlay?.[0]).toMatchObject({
      op: 'shape',
      paint: { color: color4f(DARK_PALETTE.surface) },
    });
    const qrBox = harness.walkSubtree(qrCardCompact).find((n) => {
      const st = harness.mock.getNodeStyle(n);
      return dimLength(st?.size?.width) === LOGIN_QR_BOX_SIZE;
    })!;
    expect(harness.mock.getNodeVisual(qrBox)?.underlay?.[0]).toMatchObject({
      op: 'shape',
      paint: { color: color4f('#ffffff') },
    });
    const errorBanner = harness.walkSubtree(qrCardCompact).find((n) => {
      const vis = harness.mock.getNodeVisual(n);
      return vis?.shape?.kind === 'SelfRRect' && 'radius' in vis.shape && vis.shape.radius === 10;
    })!;
    expect(harness.mock.getNodeVisual(errorBanner)?.underlay?.[0]).toMatchObject({
      op: 'shape',
      paint: { color: color4f(DARK_PALETTE.danger, 0.13) },
    });

    // Switch to signed-in state & verify compact vs wide top padding + dark danger button color
    store.sync(
      makeLoginProjection({
        status: 'authenticated',
        authenticated: true,
        user: { name: '喵春', uid: '123', mid: '123', avatarAsset: '' },
      }),
    );
    flushAll();

    const logoutBtn = harness.findA11yNodes(
      (spec) => spec.role === A11yRole.Button && spec.label === '退出登录',
    )[0]!;
    expect(harness.mock.getNodeVisual(logoutBtn)?.underlay?.[0]).toMatchObject({
      op: 'shape',
      paint: { color: color4f(DARK_PALETTE.danger, 0.13) },
    });
    expect(dimLength(harness.mock.getNodeStyle(getScrollContent())?.padding?.top)).toBe(
      frame().y + 24,
    );
    expect(dimLength(harness.mock.getNodeStyle(logoutBtn)?.size?.width)).toBe(
      LOGIN_SIGNED_MAX_WIDTH,
    );
    expect(dimLength(harness.mock.getNodeStyle(logoutBtn)?.size?.height)).toBe(40);

    // Resize down to compact (390)
    width(390);
    height(844);
    viewportHeight(844);
    frame(makeFrame(390, 844));
    flushAll();

    expect(dimLength(harness.mock.getNodeStyle(getScrollContent())?.padding?.top)).toBe(
      frame().y + 12,
    );
    expect(dimLength(harness.mock.getNodeStyle(logoutBtn)?.size?.width)).toBe(358);
    expect(dimLength(harness.mock.getNodeStyle(logoutBtn)?.size?.height)).toBe(44);
  });

  test('mountLoginPage syncs projection lifecycle and leaks zero native resources after unmount', () => {
    const harness = setupHarness(390, 844);
    activeHarness = harness;

    const intents: UiIntent[] = [];
    setTestUiIntentSink((intent) => intents.push(intent));

    const makeAddress = (
      loginData: LoginProjection | undefined,
      overrides: Partial<LoginPageAddress> = {},
    ): LoginPageAddress => ({
      w: 390,
      h: 844,
      viewportHeight: 844,
      dpr: 2,
      top: 52,
      bottom: 0,
      mini: 0,
      route: 'login',
      params: {},
      settings: null,
      systemDark: false,
      fullscreen: false,
      reduced: false,
      loading: false,
      failed: false,
      generation: '1',
      snapshot: {
        frame: makeFrame(390, 844),
        loginData,
        empty: false,
        hasGrid: false,
        next: false,
        pending: false,
        authenticated: loginData?.authenticated ?? false,
        userId: loginData?.user.mid ?? '0',
      },
      ...overrides,
    });

    const address = signal<LoginPageAddress>(
      makeAddress(
        makeLoginProjection({
          status: 'waiting',
          hasQr: true,
          qrAsset: 'm:200',
          pending: true,
        }),
      ),
    );
    const dark = signal(false);
    const reduced = signal(false);

    const syncRef: { fn: ((next: LoginPageAddress) => void) | null } = { fn: null };
    const app = mountLimApp(
      (scope) => {
        const mounted = mountLoginPage(scope, {
          address,
          dark,
          reduced,
          interactions: harness.interactions,
          stores: { login: createLoginStore(emitUiIntent) },
        });
        syncRef.fn = mounted.sync;
        return mounted.node;
      },
      { viewport: 1, root: harness.root },
    );
    activeApp = app;
    flushAll();

    // Active resources in waiting + busy state: 1 scroll, 1 QR media binding, 1 spinner clock
    expect(harness.activeScrolls.size).toBe(1);
    expect(harness.activeMediaBindings.size).toBe(1);
    expect(harness.activeClocks.size).toBe(1);

    // Sync to signed-in state -> unbinds QR + destroys spinner clock, binds avatar
    const signedAddr = makeAddress(
      makeLoginProjection({
        status: 'authenticated',
        authenticated: true,
        user: { name: '测试用户', uid: '9527', mid: '9527', avatarAsset: 'm:201' },
      }),
    );
    address(signedAddr);
    syncRef.fn?.(signedAddr);
    flushAll();

    expect(harness.activeClocks.size).toBe(0);
    expect(harness.activeMediaBindings.size).toBe(1);
    expect(Array.from(harness.activeMediaBindings.values())[0]?.role).toBe('avatar');

    const spaceBtn = harness.findA11yNodes(
      (spec) => spec.role === A11yRole.Button && spec.label === '测试用户',
    )[0]!;
    const logoutBtn = harness.findA11yNodes(
      (spec) => spec.role === A11yRole.Button && spec.label === '退出登录',
    )[0]!;
    expect(harness.interactions.dispatchClick(spaceBtn)).toBeTrue();
    expect(harness.interactions.dispatchClick(logoutBtn)).toBeTrue();
    expect(intents).toEqual([
      { kind: 'go', route: 'space', params: { mid: 9527 } },
      { kind: 'loginAction', op: 'logout' },
    ]);

    // Sync back to busy QR state before unmounting so we verify full unmount of all resource kinds
    const busyQrAddr = makeAddress(
      makeLoginProjection({
        status: 'waiting',
        hasQr: true,
        qrAsset: 'm:202',
        pending: true,
      }),
    );
    address(busyQrAddr);
    syncRef.fn?.(busyQrAddr);
    flushAll();
    expect(harness.activeMediaBindings.size).toBe(1);
    expect(harness.activeClocks.size).toBe(1);

    const laterBtn = harness.findA11yNodes(
      (spec) => spec.role === A11yRole.Button && spec.label === '稍后登录',
    )[0]!;

    // Unmount entire page -> ZERO leaks across nodes, slots, pictures, shaders, clocks, scrolls, media, a11y
    app.unmount();
    activeApp = null;
    flushAll();

    expect(harness.mock.liveNodeCount()).toBe(1); // only viewport root
    expect(harness.mock.core.engine.slotCount()).toBe(0);
    expect(harness.mock.livePictureCount()).toBe(0);
    expect(harness.mock.liveEffectCount()).toBe(0);
    expect(harness.mock.liveReactiveCount()).toBe(0);
    expect(harness.activeScrolls.size).toBe(0);
    expect(harness.activeClocks.size).toBe(0);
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

    // Stale clicks on previously mounted handles must not fire after unmount
    intents.length = 0;
    expect(harness.interactions.dispatchClick(spaceBtn)).toBeFalse();
    expect(harness.interactions.dispatchClick(logoutBtn)).toBeFalse();
    expect(harness.interactions.dispatchClick(laterBtn)).toBeFalse();
    expect(intents).toEqual([]);
  });

  test('mountLoginPage falls back cleanly when snapshot.loginData or frame is absent', () => {
    const harness = setupHarness(390, 844);
    activeHarness = harness;

    const intents: UiIntent[] = [];
    setTestUiIntentSink((intent) => intents.push(intent));

    const address = signal<LoginPageAddress>({
      w: 390,
      h: 844,
      viewportHeight: 844,
      dpr: 2,
      top: 52,
      bottom: 0,
      mini: 0,
      route: 'login',
      params: {},
      settings: null,
      systemDark: false,
      fullscreen: false,
      reduced: false,
      loading: false,
      failed: false,
      generation: '2',
      snapshot: {
        empty: false,
        hasGrid: false,
        next: false,
        pending: false,
        authenticated: true,
        userId: '5566',
      },
    });

    const app = mountLimApp(
      (scope) =>
        mountLoginPage(scope, {
          address,
          dark: signal(false),
          reduced: signal(false),
          interactions: harness.interactions,
          stores: { login: createLoginStore(emitUiIntent) },
        }).node,
      { viewport: 1, root: harness.root },
    );
    activeApp = app;
    flushAll();

    const accountBtn = harness.findA11yNodes(
      (spec) => spec.role === A11yRole.Button && spec.label === '我的账号',
    )[0]!;
    expect(harness.a11yNodes.get(accountBtn)?.description).toBe('UID 5566');
    expect(harness.interactions.dispatchClick(accountBtn)).toBeTrue();
    expect(intents).toEqual([{ kind: 'go', route: 'space', params: { mid: 5566 } }]);
  });

  test('C1-05: renders RetryState for initial (full) and refresh/active (banner) LoadFailure and emits typed retry intents', () => {
    const harness = setupHarness(390, 844);
    activeHarness = harness;

    const intents: UiIntent[] = [];
    setTestUiIntentSink((intent) => intents.push(intent));

    const makeAddress = (
      loginData: LoginProjection,
      loadFailure: LoginPageAddress['loadFailure'] = null,
    ): LoginPageAddress => ({
      w: 390,
      h: 844,
      viewportHeight: 844,
      dpr: 2,
      top: 52,
      bottom: 0,
      mini: 0,
      route: 'login',
      params: {},
      settings: null,
      systemDark: false,
      fullscreen: false,
      reduced: false,
      loading: loginData.loading,
      failed: loadFailure !== null && loadFailure !== undefined,
      loadFailure,
      generation: 'g1',
      snapshot: {
        frame: makeFrame(390, 844),
        loginData,
        empty: false,
        hasGrid: false,
        next: false,
        pending: loginData.pending,
        authenticated: loginData.authenticated,
        userId: loginData.user.mid,
      },
    });

    const store = createLoginStore(emitUiIntent);
    const addrSig = signal<LoginPageAddress>(
      makeAddress(makeLoginProjection({ status: 'anonymous', hasQr: false }), {
        phase: 'initial',
        message: '登录服务暂不可用',
        retryable: true,
      }),
    );

    let mountedSync: ((next: LoginPageAddress) => void) | null = null;
    activeApp = mountLimApp(
      (scope) => {
        const mounted = mountLoginPage(scope, {
          address: addrSig,
          dark: signal(false),
          reduced: signal(false),
          interactions: harness.interactions,
          stores: { login: store },
        });
        mountedSync = mounted.sync;
        return mounted.node;
      },
      { viewport: 1, root: harness.root },
    );
    flushAll();

    // 1. Initial failure when !signed && !poll -> full RetryState (H2) replaces QR card
    const findLiveA11y = (pred: (s: LimA11yNodeSpec) => boolean): NodeHandle[] =>
      harness.findA11yNodes(pred).filter((n) => harness.mock.core.engine.containsNode(n));

    expect(store.loadFailure()).toEqual({
      phase: 'initial',
      message: '登录服务暂不可用',
      retryable: true,
    });
    expect(
      findLiveA11y((s) => s.role === A11yRole.Heading && s.level === 2 && s.label === '加载失败'),
    ).toHaveLength(1);
    expect(findLiveA11y((s) => s.label === '登录服务暂不可用')).toHaveLength(1);
    expect(
      findLiveA11y((s) => s.role === A11yRole.Button && s.label === '获取二维码'),
    ).toHaveLength(0);

    const initialRetryBtn = findLiveA11y(
      (s) => s.role === A11yRole.Button && s.label === '重试',
    )[0]!;
    expect(harness.interactions.dispatchClick(initialRetryBtn)).toBeTrue();
    expect(intents).toEqual([{ kind: 'retry', phase: 'initial' }]);
    intents.length = 0;

    // 2. Refresh failure while polling QR -> banner RetryState (H3) above QR card without unmounting QR
    const pollRefreshAddr = makeAddress(
      makeLoginProjection({ status: 'waiting', hasQr: true, qrAsset: 'm:55' }),
      { phase: 'refresh', message: '刷新登录状态失败', retryable: true },
    );
    addrSig(pollRefreshAddr);
    mountedSync!(pollRefreshAddr);
    flushAll();

    expect(
      findLiveA11y((s) => s.role === A11yRole.Heading && s.level === 3 && s.label === '刷新失败'),
    ).toHaveLength(1);
    expect(findLiveA11y((s) => s.label === '刷新登录状态失败')).toHaveLength(1);
    expect(findLiveA11y((s) => s.role === A11yRole.Button && s.label === '刷新状态')).toHaveLength(
      1,
    );
    expect(harness.activeMediaBindings.size).toBe(1);

    const refreshRetryBtn = findLiveA11y(
      (s) => s.role === A11yRole.Button && s.label === '重试',
    )[0]!;
    expect(harness.interactions.dispatchClick(refreshRetryBtn)).toBeTrue();
    expect(intents).toEqual([{ kind: 'retry', phase: 'refresh' }]);
    intents.length = 0;

    // 3. Initial failure while signed-in -> top banner (H3) preserves signed-in account & links
    const signedFailAddr = makeAddress(
      makeLoginProjection({
        status: 'authenticated',
        authenticated: true,
        user: { name: '喵春', uid: '10086', mid: '10086', avatarAsset: '' },
      }),
      { phase: 'initial', message: '账号刷新失败', retryable: true },
    );
    addrSig(signedFailAddr);
    mountedSync!(signedFailAddr);
    flushAll();

    expect(
      findLiveA11y((s) => s.role === A11yRole.Heading && s.level === 3 && s.label === '加载失败'),
    ).toHaveLength(1);
    expect(findLiveA11y((s) => s.role === A11yRole.Button && s.label === '退出登录')).toHaveLength(
      1,
    );
    const signedRetryBtn = findLiveA11y(
      (s) => s.role === A11yRole.Button && s.label === '重试',
    )[0]!;
    expect(harness.interactions.dispatchClick(signedRetryBtn)).toBeTrue();
    expect(intents).toEqual([{ kind: 'retry', phase: 'initial' }]);

    // 4. Clearing failure via reset/sync removes RetryState cleanly with zero leaks on unmount
    store.reset();
    flushAll();
    expect(store.loadFailure()).toBeNull();
    expect(findLiveA11y((s) => s.role === A11yRole.Button && s.label === '重试')).toHaveLength(0);

    activeApp.unmount();
    activeApp = null;
    flushAll();
    expect(harness.mock.liveNodeCount()).toBe(1);
    expect(harness.mock.core.engine.slotCount()).toBe(0);
  });
});
