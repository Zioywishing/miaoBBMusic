import { afterEach, describe, expect, test } from 'bun:test';
import {
  ClipScope,
  HitMode,
  type LimCoreGlobal,
  type Matrix3,
  type NodeHandle,
  type TaffyStyleFull,
  type Vec2,
  type Vec4,
} from '@lim/ui-core';
import {
  batch,
  flushAll,
  flushDeferredDisposals,
  mountLimApp,
  signal,
  type Accessor,
} from '@lim/signals-runtime';
import type { LimTextGlobal, StandardInteractionBridge } from '@lim/signals-widgets';
import { createStrictMockLimCore } from '../../lim/bindings/js/signals-runtime/tests/mockLimCore';
import { createAppInteractions } from '../native/interactions';
import {
  clearMotionSettledListeners,
  dispatchMotionSettledEvents,
  resetMockTweens,
  stepMockTweens,
  type LimMotionGlobal,
} from '../native/motion';
import type { LimScrollGlobal, ScrollCreateConfig } from '../native/scroll';
import { setTestUiIntentSink, type UiIntent } from '../native/uiIntents';
import { easeCurve } from '../theme/motion';
import { DARK_PALETTE, LIGHT_PALETTE, RADIUS, color4f } from '../theme/tokens';
import type { DialogBounds } from '../components/Dialog';
import { Menu, type MenuHandle, type MenuItemSpec, type MenuKind } from '../components/Menu';
import {
  ModalSheet,
  type ModalSheetHandle,
  type ModalSheetVariant,
} from '../components/ModalSheet';
import {
  Popover,
  computePopoverPlacement,
  type PopoverHandle,
  type PopoverPlacement,
  type RectBox,
} from '../components/Popover';
import { Text } from '../components/Text';
import { GlobalMenu, type GlobalMenuHandle, type GlobalMenuState } from './GlobalMenu';
import { createShell, type LegacyOverlayPayload, type ShellState } from './Shell';
import { UpdateModal, type UpdateModalHandle, type UpdateModalState } from './UpdateModal';

interface TestGlobals {
  __lim_core?: LimCoreGlobal | undefined;
  __lim_motion?: LimMotionGlobal | undefined;
  __lim_scroll?: LimScrollGlobal | undefined;
  __lim_interactions?: StandardInteractionBridge | undefined;
  __lim_text?: LimTextGlobal | undefined;
}

const g = globalThis as unknown as TestGlobals;

function setupMockCore(width = 1280, height = 800) {
  const mock = createStrictMockLimCore();
  g.__lim_core = mock.core;
  const root = mock.core.engine.createViewport(0, { width, height }, 2.0);
  const interactions = createAppInteractions();
  const uninstallInteractions = interactions.installGlobal();
  return { mock, root, interactions, uninstallInteractions };
}

function assertZeroLeaks(mock: ReturnType<typeof createStrictMockLimCore>) {
  expect(mock.core.engine.slotCount()).toBe(0);
  expect(mock.liveEffectCount()).toBe(0);
  expect(mock.liveReactiveCount()).toBe(0);
  expect(mock.livePictureCount()).toBe(0);
}

function walkTree(
  mock: ReturnType<typeof createStrictMockLimCore>,
  node: NodeHandle,
  out: NodeHandle[] = [],
): NodeHandle[] {
  out.push(node);
  for (const child of mock.core.engine.children(node)) {
    walkTree(mock, child, out);
  }
  return out;
}

function readDimLength(dim: unknown): number | undefined {
  if (typeof dim !== 'object' || dim === null) return undefined;
  const rec = dim as { tag?: unknown; value?: unknown };
  return rec.tag === 'length' && typeof rec.value === 'number' ? rec.value : undefined;
}

function always<T>(value: T): Accessor<T> {
  return () => value;
}

function dp(px: number): number {
  return Math.trunc(px * 64) / 64;
}

function baseShellState(overrides: Partial<ShellState> = {}): ShellState {
  return {
    w: 1280,
    h: 800,
    dpr: 2,
    top: 44,
    bottom: 0,
    mini: 0,
    route: 'home',
    params: null,
    settings: {},
    systemDark: false,
    fullscreen: false,
    reduced: false,
    loading: false,
    ...overrides,
  };
}

function installFakeHostMotion() {
  let nextId = 1;
  let nextRunId = 1;
  const scalarState = new Map<
    number,
    { value: number; target: number; active: boolean; runId: number }
  >();
  const matrixState = new Map<
    number,
    { value: Vec4; target: Vec4; pivot: Vec2; active: boolean; runId: number }
  >();
  const startedScalarRuns: { controllerId: number; runId: number; target: number }[] = [];

  const api: LimMotionGlobal = {
    createSpring: () => nextId++,
    setSpringTarget: () => {},
    snapSpring: () => {},
    impulseSpring: () => {},
    destroySpring: () => {},
    createLiquidLens: () => nextId++,
    setLensTarget: () => {},
    snapLens: () => {},
    impulseLens: () => {},
    destroyLiquidLens: () => {},
    createHero: () => nextId++,
    setHeroState: () => {},
    impulseHero: () => {},
    destroyHero: () => {},
    createElastic: () => nextId++,
    setElasticTarget: () => {},
    impulseElastic: () => {},
    snapElastic: () => {},
    destroyElastic: () => {},
    createClock: () => nextId++,
    setClockRunning: () => {},
    destroyClock: () => {},
    createScalarTween: (_slot, params) => {
      const id = nextId++;
      const init = params?.initial ?? 0;
      scalarState.set(id, { value: init, target: init, active: false, runId: 0 });
      return id;
    },
    createMatrixTween: (_slot, params) => {
      const id = nextId++;
      const init: Vec4 = params?.initial ? [...params.initial] : [1, 1, 0, 0];
      const pivot: Vec2 = params?.pivot ? [params.pivot[0], params.pivot[1]] : [0, 0];
      matrixState.set(id, { value: init, target: init, pivot, active: false, runId: 0 });
      return id;
    },
    startScalarTween: (id, target, opts) => {
      const st = scalarState.get(id)!;
      const runId = nextRunId++;
      const from = opts?.from ?? st.value;
      st.runId = runId;
      if (opts?.reducedMotion || Math.abs(from - target) <= 1e-5) {
        st.value = target;
        st.target = target;
        st.active = false;
      } else {
        st.value = from;
        st.target = target;
        st.active = true;
      }
      startedScalarRuns.push({ controllerId: id, runId, target });
      return runId;
    },
    startMatrixTween: (id, target, opts) => {
      const st = matrixState.get(id)!;
      const runId = nextRunId++;
      const from: Vec4 = opts?.from ? [...opts.from] : [...st.value];
      if (opts?.pivot) st.pivot = [opts.pivot[0], opts.pivot[1]];
      st.runId = runId;
      if (opts?.reducedMotion) {
        st.value = [...target];
        st.target = [...target];
        st.active = false;
      } else {
        st.value = from;
        st.target = [...target];
        st.active = true;
      }
      return runId;
    },
    snapScalarTween: (id, value) => {
      const st = scalarState.get(id)!;
      st.value = value;
      st.target = value;
      st.active = false;
      st.runId = nextRunId++;
    },
    snapMatrixTween: (id, value, pivot) => {
      const st = matrixState.get(id)!;
      st.value = [...value];
      st.target = [...value];
      if (pivot) st.pivot = [pivot[0], pivot[1]];
      st.active = false;
      st.runId = nextRunId++;
    },
    setMatrixTweenPivot: (id, pivot) => {
      const st = matrixState.get(id);
      if (st) st.pivot = [pivot[0], pivot[1]];
    },
    cancelTween: (id) => {
      const s = scalarState.get(id);
      if (s) {
        s.active = false;
        s.runId = nextRunId++;
      }
      const m = matrixState.get(id);
      if (m) {
        m.active = false;
        m.runId = nextRunId++;
      }
    },
    destroyTween: (id) => {
      scalarState.delete(id);
      matrixState.delete(id);
    },
    getScalarTween: (id) => scalarState.get(id)?.value ?? 0,
    getMatrixTween: (id) => matrixState.get(id)?.value ?? [1, 1, 0, 0],
    isActive: (id) => scalarState.get(id)?.active ?? matrixState.get(id)?.active ?? false,
    hasActiveAnimations: () =>
      Array.from(scalarState.values()).some((s) => s.active) ||
      Array.from(matrixState.values()).some((m) => m.active),
    currentRunId: (id) => scalarState.get(id)?.runId ?? matrixState.get(id)?.runId ?? 0,
  };

  g.__lim_motion = api;
  return {
    startedScalarRuns,
    settleScalar(controllerId: number, runId: number) {
      const s = scalarState.get(controllerId);
      if (s && s.runId === runId) {
        s.value = s.target;
        s.active = false;
      }
      for (const m of matrixState.values()) {
        m.value = [...m.target];
        m.active = false;
      }
      dispatchMotionSettledEvents([{ controllerId, runId }]);
    },
  };
}

afterEach(() => {
  resetMockTweens();
  clearMotionSettledListeners();
  setTestUiIntentSink(null);
  g.__lim_motion = undefined;
  g.__lim_scroll = undefined;
  g.__lim_interactions = undefined;
  g.__lim_text = undefined;
  g.__lim_core = undefined;
});

describe('Popover', () => {
  test('computePopoverPlacement matches src/menu_ui.rs tile, select, detail, auto, and pivot rules', () => {
    // 1. Exact parity with src/menu_ui.rs::tests::tile_geometry_matches_the_three_pointer_layouts
    const tileCases: readonly {
      readonly w: number;
      readonly h: number;
      readonly anchor: RectBox;
      readonly touch: boolean;
      readonly expected: readonly [number, number, number];
    }[] = [
      {
        w: 1280,
        h: 800,
        anchor: { x: 245.390625, y: 272, width: 30, height: 30 },
        touch: false,
        expected: [63, 308, 219],
      },
      {
        w: 1138,
        h: 711,
        anchor: { x: 252.5, y: 282.0625, width: 44, height: 44 },
        touch: true,
        expected: [85, 332, 249],
      },
      {
        w: 390,
        h: 844,
        anchor: { x: 340, y: 114.578125, width: 44, height: 44 },
        touch: true,
        expected: [170, 165, 249],
      },
    ];

    for (const c of tileCases) {
      const height = 10 + 5 * (c.touch ? 44 : 38) + 5 * 2 + 1 + 8;
      const res = computePopoverPlacement({
        anchor: c.anchor,
        viewport: { x: 8, y: 65, width: c.w - 16, height: c.h - 73 },
        viewportHeight: c.h,
        panelWidth: 212,
        panelHeight: height,
        align: 'end',
      });
      expect(res.panel.width).toBe(212);
      expect([res.panel.x, res.panel.y, res.panel.height]).toEqual([...c.expected]);
      expect(res.flippedUp).toBe(false);
      // Right-aligned tile menu scales from its resolved right-top corner.
      expect(res.pivotX).toBe(res.panel.x + res.panel.width);
      expect(res.pivotY).toBe(res.panel.y);
    }

    // 2. Exact parity with src/menu_ui.rs::tests::selects_preserve_subpixels_and_scroll_upward_for_long_lists
    const view: RectBox = { x: 8, y: 65, width: 1264, height: 727 };
    const trigger: RectBox = { x: 167.390625, y: 151.171875, width: 166, height: 36 };
    const selectDown = computePopoverPlacement({
      anchor: trigger,
      viewport: view,
      viewportHeight: 800,
      panelWidth: 166,
      panelHeight: 10 + 3 * dp(37.6),
      align: 'start',
      selectRules: { itemCount: 3 },
    });
    expect(selectDown.panel).toEqual({
      x: 167.390625,
      y: 193.171875,
      width: 166,
      height: 122.78125,
    });
    expect(selectDown.flippedUp).toBe(false);
    expect(selectDown.pivotX).toBe(selectDown.panel.x);
    expect(selectDown.pivotY).toBe(selectDown.panel.y);

    const low: RectBox = { x: 1200, y: 730, width: 52, height: 36 };
    const selectUp = computePopoverPlacement({
      anchor: low,
      viewport: view,
      viewportHeight: 800,
      panelWidth: 144,
      panelHeight: 1200,
      align: 'start',
      selectRules: { itemCount: 30 },
    });
    expect(selectUp.panel.x + selectUp.panel.width).toBe(1272);
    expect(selectUp.panel.y + selectUp.panel.height).toBe(724);
    expect(selectUp.panel.width).toBe(144);
    expect(selectUp.panel.height).toBe(320);
    expect(selectUp.flippedUp).toBe(true);
    // Flipped up: pivotY resolves to panel bottom edge.
    expect(selectUp.pivotY).toBe(selectUp.panel.y + selectUp.panel.height);

    // 3. Detail rules: flips up when below < 340 and above > below, uses dp(5.6) gap, caps at 384
    const detailUp = computePopoverPlacement({
      anchor: { x: 300, y: 500, width: 40, height: 36 },
      viewport: { x: 8, y: 8, width: 1264, height: 784 },
      viewportHeight: 800,
      panelWidth: 216,
      panelHeight: 500,
      align: 'end',
      detailRules: true,
    });
    expect(detailUp.flippedUp).toBe(true);
    expect(detailUp.panel.height).toBe(384);
    expect(detailUp.panel.y).toBeCloseTo(500 - dp(5.6) - 384, 4);

    // 4. Auto align flips to start when end-aligned overflows left edge
    const autoLeft = computePopoverPlacement({
      anchor: { x: 20, y: 100, width: 40, height: 32 },
      viewport: { x: 8, y: 8, width: 1264, height: 784 },
      viewportHeight: 800,
      panelWidth: 200,
      panelHeight: 120,
      align: 'auto',
    });
    expect(autoLeft.panel.x).toBe(20);
  });

  test('drives pivot matrix & opacity slots via native Tween over 160ms ease, freezes on exit (incl. t=0 immediate close), retargets in-flight, and cleans up with zero leaks', () => {
    const { mock, root, interactions, uninstallInteractions } = setupMockCore(1280, 800);

    const open = signal(false);
    const presKey = signal<string | number>(0); // Also verifies falsy numeric key 0 mounts!
    const reduced = signal(false);
    const placement = signal<PopoverPlacement>({
      panel: { x: 100, y: 120, width: 220, height: 180 },
      pivotX: 320,
      pivotY: 120,
      flippedUp: false,
    });

    let dismissCount = 0;
    let handle!: PopoverHandle;

    const app = mountLimApp(
      (s) => {
        handle = Popover(s, {
          open,
          presentationKey: presKey,
          placement,
          palette: always(LIGHT_PALETTE),
          reduced,
          interactions: interactions.registry,
          viewportWidth: always(1280),
          viewportHeight: always(800),
          zIndex: 40,
          onDismiss: () => {
            dismissCount++;
          },
          children: (cs) => Text(cs, { text: 'Menu body', color: color4f(LIGHT_PALETTE.ink) }),
        });
        return handle.node;
      },
      { viewport: 0, root },
    );

    expect(mock.core.engine.children(root)).toHaveLength(0);
    expect(handle.active()).toBe(false);
    expect(handle.isClosing()).toBe(false);

    // Open with falsy numeric presentationKey = 0
    open(true);
    flushAll();
    expect(mock.core.engine.children(root)).toHaveLength(1);
    expect(handle.active()).toBe(true);
    expect(handle.isClosing()).toBe(false);

    const overlayRoot = mock.core.engine.children(root)[0]!;
    expect(mock.getNodeVisual(overlayRoot)?.zIndex).toBe(40);
    const [backdropNode, animLayerNode] = mock.core.engine.children(overlayRoot);
    const panelNode = mock.core.engine.children(animLayerNode!)[0]!;
    const matrixSlot = mock.getNodeVisual(animLayerNode!)?.transform;
    const opacitySlot = mock.getNodeVisual(animLayerNode!)?.layer?.opacity;
    expect(typeof matrixSlot).toBe('object');
    expect(typeof opacitySlot).toBe('object');

    // Clear call logs before stepping tweens to verify ZERO per-frame reflow/setVisual
    mock.setStyleCalls.clear();
    mock.setVisualCalls.clear();

    // At t = 0 ms: initial closed transform & opacity 0
    const m0 = mock.core.engine.getSlot(matrixSlot as never) as Matrix3;
    const a0 = mock.core.engine.getSlot(opacitySlot as never) as number;
    expect(a0).toBe(0);
    expect(m0[0]).toBeCloseTo(0.98, 5);
    expect(m0[2]).toBeCloseTo(320 * 0.02, 4);
    expect(m0[5]).toBeCloseTo(120 * 0.02 - 4, 4);

    // Step 80 ms -> progress = easeCurve(0.5)
    expect(stepMockTweens(0.08)).toBe(true);
    const pMid = easeCurve(0.5);
    const aMid = mock.core.engine.getSlot(opacitySlot as never) as number;
    const mMid = mock.core.engine.getSlot(matrixSlot as never) as Matrix3;
    expect(aMid).toBeCloseTo(pMid, 5);
    expect(mMid[0]).toBeCloseTo(1 - 0.02 * (1 - pMid), 5);
    expect(mock.setStyleCalls.size).toBe(0);
    expect(mock.setVisualCalls.size).toBe(0);

    // Backdrop click fires onDismiss while open
    expect(interactions.bridge.dispatchNodeClick(backdropNode!)).toBe(true);
    expect(dismissCount).toBe(1);

    // Step remaining 80 ms -> settled at 1.0
    expect(stepMockTweens(0.08)).toBe(false);
    expect(handle.active()).toBe(false);
    expect(mock.core.engine.getSlot(opacitySlot as never)).toBe(1);
    expect(mock.core.engine.getSlot(matrixSlot as never)).toEqual([1, 0, 0, 0, 1, 0, 0, 0, 1]);

    // Begin closing + mutate placement simultaneously -> panel geometry must STAY FROZEN!
    batch(() => {
      open(false);
      placement({
        panel: { x: 900, y: 600, width: 100, height: 50 },
        pivotX: 900,
        pivotY: 600,
        flippedUp: true,
      });
    });
    expect(handle.isClosing()).toBe(true);
    expect(handle.active()).toBe(true);
    expect(mock.getNodeVisual(animLayerNode!)?.hit).toBe(HitMode.IgnoreSubtree);
    expect(mock.getNodeVisual(backdropNode!)?.hit).toBe(HitMode.IgnoreSubtree);

    // Panel kept original frozen position (100, 120) instead of jumping to (900, 600)
    const frozenPanelStyle = mock.getNodeStyle(panelNode) as TaffyStyleFull;
    expect(readDimLength(frozenPanelStyle.inset.left)).toBe(100);
    expect(readDimLength(frozenPanelStyle.inset.top)).toBe(120);

    // Clicking backdrop during closing is ignored
    interactions.bridge.dispatchNodeClick(backdropNode!);
    expect(dismissCount).toBe(1);

    // Step closing halfway (80 ms)
    expect(stepMockTweens(0.08)).toBe(true);
    const pClosingMid = 1 - easeCurve(0.5);
    expect(mock.core.engine.getSlot(opacitySlot as never) as number).toBeCloseTo(pClosingMid, 5);

    // In-flight interruption: reopen SAME key mid-close -> smoothly resumes from pClosingMid!
    open(true);
    flushAll();
    expect(handle.isClosing()).toBe(false);
    expect(handle.active()).toBe(true);
    expect(mock.core.engine.getSlot(opacitySlot as never) as number).toBeCloseTo(pClosingMid, 5);
    expect(stepMockTweens(0.08)).toBe(true);
    expect(mock.core.engine.getSlot(opacitySlot as never) as number).toBeCloseTo(
      pClosingMid + (1 - pClosingMid) * easeCurve(0.5),
      5,
    );
    expect(stepMockTweens(0.08)).toBe(false);
    expect(mock.core.engine.getSlot(opacitySlot as never)).toBe(1);

    // Complete exit unmounts subtree via onSettled
    open(false);
    flushAll();
    expect(stepMockTweens(0.08)).toBe(true);
    expect(stepMockTweens(0.08)).toBe(false);
    flushAll();
    expect(handle.isClosing()).toBe(false);
    expect(handle.active()).toBe(false);
    expect(mock.core.engine.children(root)).toHaveLength(0);

    // 踩坑备忘 #7: Same-frame t=0 open + immediate close MUST NOT bypass exit freeze!
    open(true);
    flushAll();
    open(false);
    flushAll();
    expect(handle.isClosing()).toBe(true);
    expect(handle.active()).toBe(true);
    expect(mock.core.engine.children(root)).toHaveLength(1);
    expect(stepMockTweens(0.16)).toBe(false);
    flushAll();
    expect(handle.isClosing()).toBe(false);
    expect(mock.core.engine.children(root)).toHaveLength(0);

    // Reduced motion snaps straight to terminal open and closed states
    reduced(true);
    open(true);
    flushAll();
    expect(handle.active()).toBe(false);
    expect(mock.core.engine.getSlot(opacitySlot as never)).toBe(1);
    expect(mock.core.engine.children(root)).toHaveLength(1);
    open(false);
    flushAll();
    expect(handle.active()).toBe(false);
    expect(handle.isClosing()).toBe(false);
    expect(mock.core.engine.children(root)).toHaveLength(0);

    // Switching presentationKey while open restarts enter animation from 0 -> 1
    reduced(false);
    presKey(1);
    open(true);
    flushAll();
    stepMockTweens(0.16);
    expect(handle.active()).toBe(false);

    presKey(2);
    flushAll();
    expect(handle.active()).toBe(true);
    expect(mock.core.engine.getSlot(opacitySlot as never)).toBe(0);

    // Toggling reducedMotion mid-flight immediately snaps to terminal state
    reduced(true);
    flushAll();
    expect(handle.active()).toBe(false);
    expect(mock.core.engine.getSlot(opacitySlot as never)).toBe(1);

    app.unmount();
    flushDeferredDisposals();
    uninstallInteractions();
    assertZeroLeaks(mock);
  });
});

describe('Menu', () => {
  test('supports title, group dividers, icon-column space reservation, toggle switch row, scrolling, and keyboard navigation', () => {
    const { mock, root, interactions, uninstallInteractions } = setupMockCore(1280, 800);

    const scrollConfigs: ScrollCreateConfig[] = [];
    const scrollOffsets: [number, number][] = [];
    let currentOffset: [number, number] = [0, 0];
    let nextScrollId = 1;
    const destroyedScrollIds: number[] = [];

    g.__lim_scroll = {
      create(_slot, cfg) {
        if (cfg) scrollConfigs.push(cfg);
        currentOffset = cfg?.initialOffset ? [cfg.initialOffset[0], cfg.initialOffset[1]] : [0, 0];
        return nextScrollId++;
      },
      setBounds() {},
      scrollTo(_id, offset) {
        currentOffset = [offset[0], offset[1]];
        scrollOffsets.push(currentOffset);
      },
      animateTo() {},
      cancel() {},
      offset() {
        return currentOffset;
      },
      destroy(id) {
        destroyedScrollIds.push(id);
      },
    };

    const open = signal(true);
    const key = signal<string | number>(1);
    const kind = signal<MenuKind>('video');
    const title = signal<string | null>('操作菜单');
    const items = signal<readonly MenuItemSpec[]>([
      { key: 'a', label: '下一个播放', icon: 'queue-next', group: 0 },
      { key: 'b', label: '正在查询稍后再看…', icon: 'space', group: 0, enabled: false },
      { key: 'c', label: '屏蔽此 UP 主', icon: 'ban', group: 1, danger: true },
      {
        key: 'd',
        label: '暂停记录云端历史',
        group: 2,
        toggle: true,
        selected: false,
        subtitle: '开启后不再同步新播放',
      },
    ]);
    const initialFocus = signal<number | null>(null);
    const selectedIndices: number[] = [];
    let dismissed = 0;
    let handle!: MenuHandle;

    const app = mountLimApp(
      (s) => {
        handle = Menu(s, {
          open,
          presentationKey: key,
          title,
          items,
          anchor: always({ x: 300, y: 100, width: 30, height: 30 }),
          viewport: always({ x: 8, y: 65, width: 1264, height: 727 }),
          viewportWidth: always(1280),
          viewportHeight: always(800),
          coarse: always(false),
          kind,
          initialFocusIndex: initialFocus,
          palette: always(LIGHT_PALETTE),
          reduced: always(false),
          interactions: interactions.registry,
          onSelect: (idx) => selectedIndices.push(idx),
          onDismiss: () => {
            dismissed++;
          },
        });
        return handle.node;
      },
      { viewport: 0, root },
    );

    expect(scrollConfigs).toHaveLength(1);
    expect(scrollConfigs[0]!.axes).toBe('vertical');

    // Video menu width is reserved in [212, 256] dp so async backfill doesn't jump width.
    const overlayRoot = mock.core.engine.children(root)[0]!;
    const animLayer = mock.core.engine.children(overlayRoot)[1]!;
    const panelNode = mock.core.engine.children(animLayer)[0]!;
    const widthBeforeBackfill = readDimLength(
      (mock.getNodeStyle(panelNode) as TaffyStyleFull).size.width,
    );
    expect(widthBeforeBackfill).toBeGreaterThanOrEqual(212);
    expect(widthBeforeBackfill).toBeLessThanOrEqual(256);

    // Async backfill replaces 'space' placeholder with 'check' icon without shifting panel width.
    items([
      { key: 'a', label: '下一个播放', icon: 'queue-next', group: 0 },
      { key: 'b', label: '取消屏蔽此 UP 主', icon: 'ban', group: 0, enabled: false },
      { key: 'c', label: '屏蔽此 UP 主', icon: 'ban', group: 1, danger: true },
      {
        key: 'd',
        label: '暂停记录云端历史',
        group: 2,
        toggle: true,
        selected: true,
        subtitle: '开启后不再同步新播放',
      },
    ]);
    flushAll();
    const widthAfterBackfill = readDimLength(
      (mock.getNodeStyle(panelNode) as TaffyStyleFull).size.width,
    );
    expect(widthAfterBackfill).toBe(widthBeforeBackfill);

    // Verify keyboard navigation skips disabled index 1 and cycles enabled indices [0, 2, 3].
    expect(handle.focusedIndex()).toBeNull();
    expect(handle.handleKey('Enter')).toBe(false); // Nothing focused yet
    expect(handle.handleKey('Down')).toBe(true);
    expect(handle.focusedIndex()).toBe(0);
    expect(handle.handleKey('Down')).toBe(true);
    expect(handle.focusedIndex()).toBe(2); // Skipped disabled index 1!
    expect(handle.handleKey('Tab')).toBe(true);
    expect(handle.focusedIndex()).toBe(3);
    expect(handle.handleKey('Down')).toBe(true);
    expect(handle.focusedIndex()).toBe(0); // Wrapped around
    expect(handle.handleKey('ShiftTab')).toBe(true);
    expect(handle.focusedIndex()).toBe(3); // Wrapped backward
    expect(handle.handleKey('Home')).toBe(true);
    expect(handle.focusedIndex()).toBe(0);
    expect(handle.handleKey('End')).toBe(true);
    expect(handle.focusedIndex()).toBe(3);

    // Focus ring overlay (1.5 dp stroke) is rendered on focused row!
    const allNodes = walkTree(mock, overlayRoot);
    const hasFocusRing = allNodes.some((n) =>
      mock
        .getNodeVisual(n)
        ?.overlay?.some(
          (op) =>
            op.op === 'shape' &&
            typeof op.paint === 'object' &&
            'strokeWidth' in op.paint &&
            op.paint.strokeWidth === 1.5,
        ),
    );
    expect(hasFocusRing).toBe(true);

    // Space / Enter activates currently focused enabled row
    expect(handle.handleKey('Space')).toBe(true);
    expect(handle.handleKey('Enter')).toBe(true);
    expect(selectedIndices).toEqual([3, 3]);

    // Escape triggers onDismiss
    expect(handle.handleKey('Escape')).toBe(true);
    expect(dismissed).toBe(1);

    // Settle enter, then close while clearing items -> menu stays frozen during exit
    stepMockTweens(0.16);
    batch(() => {
      open(false);
      items([]);
      title(null);
    });
    expect(handle.isClosing()).toBe(true);
    // Keyboard events are ignored while closing
    expect(handle.handleKey('Down')).toBe(false);
    expect(handle.handleKey('Escape')).toBe(false);
    // Panel still mounted with frozen width until exit finishes
    expect(readDimLength((mock.getNodeStyle(panelNode) as TaffyStyleFull).size.width)).toBe(
      widthBeforeBackfill,
    );

    expect(stepMockTweens(0.16)).toBe(false);
    flushAll();
    expect(handle.isClosing()).toBe(false);
    expect(handle.focusedIndex()).toBeNull();
    expect(destroyedScrollIds).toEqual([1]);

    app.unmount();
    flushDeferredDisposals();
    uninstallInteractions();
    assertZeroLeaks(mock);
  });

  test('kind width rules reserve exact dimensions for select, history, and detail menus', () => {
    const { mock, root, interactions, uninstallInteractions } = setupMockCore(1280, 800);

    const kind = signal<MenuKind>('select');
    const anchor = signal<RectBox>({ x: 100, y: 120, width: 110, height: 36 });
    const items = signal<readonly MenuItemSpec[]>([
      { key: 1, label: '选项 A', selected: true },
      { key: 2, label: '选项 B' },
    ]);

    const app = mountLimApp(
      (s) =>
        Menu(s, {
          open: always(true),
          presentationKey: always('w'),
          items,
          anchor,
          viewport: always({ x: 8, y: 65, width: 1264, height: 727 }),
          viewportWidth: always(1280),
          viewportHeight: always(800),
          coarse: always(false),
          kind,
          palette: always(DARK_PALETTE),
          reduced: always(true),
          interactions: interactions.registry,
          onSelect: () => {},
          onDismiss: () => {},
        }).node,
      { viewport: 0, root },
    );

    const overlayRoot = mock.core.engine.children(root)[0]!;
    const animLayer = mock.core.engine.children(overlayRoot)[1]!;
    const panelNode = mock.core.engine.children(animLayer)[0]!;

    // Select with anchor.width=110 -> clamped up to >= 144 dp
    expect(readDimLength((mock.getNodeStyle(panelNode) as TaffyStyleFull).size.width)).toBe(144);

    // Select with anchor.width=190 -> matches anchor.width
    anchor({ x: 100, y: 120, width: 190, height: 36 });
    flushAll();
    expect(readDimLength((mock.getNodeStyle(panelNode) as TaffyStyleFull).size.width)).toBe(190);

    // History -> 10 + min(248, 1280 - 32) = 258 dp
    kind('history');
    flushAll();
    expect(readDimLength((mock.getNodeStyle(panelNode) as TaffyStyleFull).size.width)).toBe(258);

    // Detail -> >= 216 dp
    kind('detail');
    flushAll();
    expect(
      readDimLength((mock.getNodeStyle(panelNode) as TaffyStyleFull).size.width),
    ).toBeGreaterThanOrEqual(216);

    app.unmount();
    flushDeferredDisposals();
    uninstallInteractions();
    assertZeroLeaks(mock);
  });
});

describe('ModalSheet', () => {
  test('dialog, bottom-sheet, side-sheet, and lightbox match motion archetypes with zero per-frame reflow', () => {
    const { mock, root, interactions, uninstallInteractions } = setupMockCore(1000, 800);

    const open = signal(false);
    const variant = signal<ModalSheetVariant>('dialog');
    const sheetW = signal(380);
    const sheetH = signal(400);
    const embedded = signal(false);
    const blockDismiss = signal(false);
    const reduced = signal(false);
    let dismissed = 0;
    let handle!: ModalSheetHandle;

    const app = mountLimApp(
      (s) => {
        handle = ModalSheet(s, {
          open,
          variant,
          sheetWidth: sheetW,
          sheetHeight: sheetH,
          viewportWidth: always(1000),
          viewportHeight: always(800),
          palette: always(DARK_PALETTE),
          reduced,
          interactions: interactions.registry,
          blockDismiss,
          embedded,
          onDismiss: () => {
            dismissed++;
          },
          children: (cs) => Text(cs, { text: 'Sheet Body', color: color4f(DARK_PALETTE.ink) }),
        });
        return handle.node;
      },
      { viewport: 0, root },
    );

    // 1. Dialog variant: scale 0.98 -> 1.0 + dy +8 -> 0 + synced scrim & content fade
    open(true);
    flushAll();
    mock.setStyleCalls.clear();
    mock.setVisualCalls.clear();

    const mDialog0 = mock.core.engine.getSlot(handle.matrixSlot) as Matrix3;
    expect(mDialog0[0]).toBeCloseTo(0.98, 5);
    expect(mDialog0[4]).toBeCloseTo(0.98, 5);
    expect(mDialog0[2]).toBeCloseTo(500 * 0.02, 4);
    expect(mDialog0[5]).toBeCloseTo(400 * 0.02 + 8, 4);
    expect(mock.core.engine.getSlot(handle.opacitySlot)).toBe(0);
    expect(handle.progress()).toBe(0);

    expect(stepMockTweens(0.08)).toBe(true);
    const pHalf = easeCurve(0.5);
    expect(handle.progress()).toBeCloseTo(pHalf, 5);
    expect(mock.core.engine.getSlot(handle.opacitySlot) as number).toBeCloseTo(pHalf, 5);
    expect(mock.setStyleCalls.size).toBe(0);
    expect(mock.setVisualCalls.size).toBe(0);

    // Block dismiss stops backdrop clicks
    const dialogRoot = mock.core.engine.children(root)[0]!;
    const backdrop = mock.core.engine.children(dialogRoot)[0]!;
    blockDismiss(true);
    flushAll();
    interactions.bridge.dispatchNodeClick(backdrop);
    expect(dismissed).toBe(0);
    blockDismiss(false);
    flushAll();
    interactions.bridge.dispatchNodeClick(backdrop);
    expect(dismissed).toBe(1);

    expect(stepMockTweens(0.08)).toBe(false);
    expect(handle.progress()).toBe(1);

    // Close dialog via reducedMotion so we can test edge sheets cleanly
    reduced(true);
    open(false);
    flushAll();
    reduced(false);

    // 2. Bottom-sheet: pure axial translateY(sheetHeight * (1 - p)), NO scale!
    variant('bottom-sheet');
    open(true);
    flushAll();
    const mBottom0 = mock.core.engine.getSlot(handle.matrixSlot) as Matrix3;
    expect(mBottom0).toEqual([1, 0, 0, 0, 1, 400, 0, 0, 1]);
    expect(stepMockTweens(0.08)).toBe(true);
    const mBottomHalf = mock.core.engine.getSlot(handle.matrixSlot) as Matrix3;
    expect(mBottomHalf[0]).toBe(1);
    expect(mBottomHalf[4]).toBe(1);
    expect(mBottomHalf[2]).toBe(0);
    expect(mBottomHalf[5]).toBeCloseTo(400 * (1 - easeCurve(0.5)), 4);
    expect(stepMockTweens(0.08)).toBe(false);

    // Content node of bottom-sheet does NOT attach opacity fade (stays opaque sliding from edge)
    const bottomOverlay = mock.core.engine.children(root)[0]!;
    const bottomClip = mock.core.engine.children(bottomOverlay)[1]!;
    const bottomSheetNode = mock.core.engine.children(bottomClip)[0]!;
    expect(mock.getNodeVisual(bottomClip)?.clip).toBe(ClipScope.Children);
    expect(mock.getNodeVisual(bottomSheetNode)?.layer).toBeUndefined();

    // 3. Side-sheet: pure axial translateX(sheetWidth * (1 - p)), clipped to container bounds
    reduced(true);
    open(false);
    flushAll();
    reduced(false);
    variant('side-sheet');
    open(true);
    flushAll();
    const mSide0 = mock.core.engine.getSlot(handle.matrixSlot) as Matrix3;
    expect(mSide0).toEqual([1, 0, 380, 0, 1, 0, 0, 0, 1]);
    const sideOverlay = mock.core.engine.children(root)[0]!;
    const sideClip = mock.core.engine.children(sideOverlay)[1]!;
    expect(mock.getNodeVisual(sideClip)?.clip).toBe(ClipScope.Children);
    expect(readDimLength((mock.getNodeStyle(sideClip) as TaffyStyleFull).inset.left)).toBe(620);
    expect(readDimLength((mock.getNodeStyle(sideClip) as TaffyStyleFull).size.width)).toBe(380);

    // Embedded side-sheet omits full-viewport backdrop/scrim
    embedded(true);
    flushAll();
    expect(mock.core.engine.children(sideOverlay)).toHaveLength(1);
    embedded(false);
    flushAll();

    // 4. Lightbox: scale 0.96 -> 1.0 + opacity 0 -> 1
    reduced(true);
    open(false);
    flushAll();
    reduced(false);
    variant('lightbox');
    open(true);
    flushAll();
    const mLight0 = mock.core.engine.getSlot(handle.matrixSlot) as Matrix3;
    expect(mLight0[0]).toBeCloseTo(0.96, 5);
    expect(mLight0[4]).toBeCloseTo(0.96, 5);
    expect(mLight0[2]).toBeCloseTo(500 * 0.04, 4);
    expect(mLight0[5]).toBeCloseTo(400 * 0.04, 4);
    expect(mock.core.engine.getSlot(handle.opacitySlot)).toBe(0);
    expect(stepMockTweens(0.16)).toBe(false);
    expect(mock.core.engine.getSlot(handle.opacitySlot)).toBe(1);

    // 5. Same-frame t=0 immediate close preserves exit freeze (踩坑备忘 #7)
    reduced(true);
    open(false);
    flushAll();
    reduced(false);
    open(true);
    flushAll();
    open(false);
    flushAll();
    expect(handle.isClosing()).toBe(true);
    expect(mock.core.engine.children(root)).toHaveLength(1);
    stepMockTweens(0.16);
    flushAll();
    expect(handle.isClosing()).toBe(false);
    expect(mock.core.engine.children(root)).toHaveLength(0);

    app.unmount();
    flushDeferredDisposals();
    uninstallInteractions();
    assertZeroLeaks(mock);
  });

  test('enforces layer isolation between stacked sheets and smooth in-flight retargeting', () => {
    const { mock, root, interactions, uninstallInteractions } = setupMockCore(900, 700);

    const parentOpen = signal(true);
    const childOpen = signal(false);
    let parentSheet!: ModalSheetHandle;
    let childSheet!: ModalSheetHandle;

    const app = mountLimApp(
      (s) => {
        parentSheet = ModalSheet(s, {
          open: parentOpen,
          variant: always('side-sheet'),
          sheetWidth: always(416),
          viewportWidth: always(900),
          viewportHeight: always(700),
          palette: always(LIGHT_PALETTE),
          reduced: always(false),
          interactions: interactions.registry,
          showScrim: always(true),
          children: (cs) => Text(cs, { text: 'Parent', color: color4f(LIGHT_PALETTE.ink) }),
        });
        childSheet = ModalSheet(s, {
          open: childOpen,
          variant: always('side-sheet'),
          sheetWidth: always(416),
          viewportWidth: always(900),
          viewportHeight: always(700),
          palette: always(LIGHT_PALETTE),
          reduced: always(false),
          interactions: interactions.registry,
          showScrim: always(false),
          children: (cs) => Text(cs, { text: 'Child', color: color4f(LIGHT_PALETTE.ink) }),
        });
        return [parentSheet.node, childSheet.node];
      },
      { viewport: 0, root },
    );

    // Independent Slot handles (Invariant #3)
    expect(parentSheet.matrixSlot).not.toBe(childSheet.matrixSlot);
    expect(parentSheet.opacitySlot).not.toBe(childSheet.opacitySlot);

    // Settle parent open
    stepMockTweens(0.16);
    expect(mock.core.engine.getSlot(parentSheet.opacitySlot)).toBe(1);

    // Open child, interrupt halfway, close child, then inspect mid-close
    childOpen(true);
    flushAll();
    stepMockTweens(0.08);
    const midOpen = childSheet.progress();
    expect(midOpen).toBeCloseTo(easeCurve(0.5), 5);

    childOpen(false);
    flushAll();
    expect(childSheet.isClosing()).toBe(true);
    stepMockTweens(0.08);
    const midClose = childSheet.progress();
    expect(midClose).toBeCloseTo(midOpen * (1 - easeCurve(0.5)), 5);

    // Parent stayed 100% opaque and untouched throughout child transitions!
    expect(mock.core.engine.getSlot(parentSheet.opacitySlot)).toBe(1);
    expect(mock.core.engine.getSlot(parentSheet.matrixSlot)).toEqual([1, 0, 0, 0, 1, 0, 0, 0, 1]);

    // Finish child close
    expect(stepMockTweens(0.08)).toBe(false);
    flushAll();
    expect(childSheet.isClosing()).toBe(false);
    expect(mock.core.engine.getSlot(parentSheet.opacitySlot)).toBe(1);

    app.unmount();
    flushDeferredDisposals();
    uninstallInteractions();
    assertZeroLeaks(mock);
  });
});

describe('GlobalMenu', () => {
  test('projects aliases, icons, ordering, raw indices, intents, and exit freeze', () => {
    const { mock, root, interactions, uninstallInteractions } = setupMockCore(1280, 800);

    const intents: UiIntent[] = [];
    setTestUiIntentSink((intent) => intents.push(intent));

    const state = signal<GlobalMenuState | null>({
      id: 7,
      anchor: [245, 272, 30, 30],
      viewport: [8, 65, 1264, 727],
      coarse: false,
      items: [
        {
          index: 10,
          label: '稍后再看',
          active: false,
          action: 'watchLater.add',
          folder: false,
          weekly: false,
          localSort: false,
          watchSection: false,
        },
        {
          index: 11,
          label: '加入队列',
          active: false,
          action: 'ui.enqueueAll',
          folder: false,
          weekly: false,
          localSort: false,
          watchSection: false,
        },
        {
          index: 12,
          label: '下一首播放',
          active: false,
          action: 'queue.insertNext',
          folder: false,
          weekly: false,
          localSort: false,
          watchSection: false,
        },
        {
          index: 13,
          label: '查看 UP 主',
          active: false,
          action: 'go:space',
          folder: false,
          weekly: false,
          localSort: false,
          watchSection: false,
        },
        {
          index: 14,
          label: '屏蔽此 UP 主',
          active: false,
          action: 'blocklist.addUp',
          folder: false,
          weekly: false,
          localSort: false,
          watchSection: false,
        },
      ],
    });
    const dark = signal(false);
    const reduced = signal(false);
    let handle!: GlobalMenuHandle;

    const app = mountLimApp(
      (s) => {
        handle = GlobalMenu(s, {
          state,
          width: always(1280),
          height: always(800),
          dark,
          reduced,
          interactions: interactions.registry,
        });
        return handle.node;
      },
      { viewport: 0, root },
    );

    expect(handle.active()).toBe(true);
    expect(stepMockTweens(0.16)).toBe(false);
    expect(handle.active()).toBe(false);

    // Keyboard Down selects display row 0 -> reordered '下一个播放' which has rawIndex 12!
    expect(handle.handleKey('Down')).toBe(true);
    expect(handle.handleKey('Enter')).toBe(true);
    expect(intents[0]).toEqual({ kind: 'menuSelect', index: 12 });

    // Down again -> '加入播放队列' (rawIndex 11), Down -> '加入稍后再看' (rawIndex 10)
    expect(handle.handleKey('Down')).toBe(true);
    expect(handle.handleKey('Enter')).toBe(true);
    expect(intents[1]).toEqual({ kind: 'menuSelect', index: 11 });

    // Escape emits ui.dismiss
    expect(handle.handleKey('Escape')).toBe(true);
    expect(intents[2]).toEqual({ kind: 'run', command: 'ui.dismiss' });

    // Setting state to null enters 160ms closing animation while keeping menu mounted (frozen)
    state(null);
    flushAll();
    expect(handle.isClosing()).toBe(true);
    expect(handle.active()).toBe(true);
    expect(mock.core.engine.children(root)).toHaveLength(1);

    expect(stepMockTweens(0.08)).toBe(true);
    expect(mock.core.engine.children(root)).toHaveLength(1);

    expect(stepMockTweens(0.08)).toBe(false);
    flushAll();
    expect(handle.isClosing()).toBe(false);
    expect(mock.core.engine.children(root)).toHaveLength(0);

    // Select menu initializes focus on the active option and preserves prefix vocabulary icons
    state({
      id: 8,
      anchor: [160, 150, 166, 36],
      viewport: [8, 65, 1264, 727],
      coarse: false,
      items: [
        {
          index: 0,
          label: '默认收藏夹',
          active: false,
          action: 'go:favorites',
          folder: true,
          weekly: false,
          localSort: false,
          watchSection: false,
        },
        {
          index: 1,
          label: '精选音乐',
          active: true,
          action: 'go:favorites',
          folder: true,
          weekly: false,
          localSort: false,
          watchSection: false,
        },
      ],
    });
    flushAll();
    stepMockTweens(0.16);
    // Enter immediately selects initially focused active item (rawIndex 1)
    expect(handle.handleKey('Enter')).toBe(true);
    expect(intents[3]).toEqual({ kind: 'menuSelect', index: 1 });

    // History menu with toggle row + nestedTitle
    state({
      id: 9,
      anchor: [1000, 80, 40, 40],
      viewport: [8, 65, 1264, 727],
      coarse: false,
      nestedTitle: '云端历史',
      items: [
        {
          index: 20,
          label: '暂停记录云端历史',
          active: true,
          action: 'history.cloudShadowSet',
          folder: false,
          weekly: false,
          localSort: false,
          watchSection: false,
        },
        {
          index: 21,
          label: '清空云端历史',
          active: false,
          action: 'history.clear',
          folder: false,
          weekly: false,
          localSort: false,
          watchSection: false,
        },
      ],
    });
    flushAll();
    stepMockTweens(0.16);
    expect(handle.handleKey('Down')).toBe(true);
    expect(handle.handleKey('Enter')).toBe(true);
    expect(intents[4]).toEqual({ kind: 'menuSelect', index: 20 });

    // Heading item (action === 'none' at index 0 in popover) is excluded from selectable rows
    state({
      id: 10,
      anchor: [400, 200, 40, 40],
      viewport: [8, 65, 1264, 727],
      coarse: false,
      items: [
        {
          index: 30,
          label: '选择收藏夹',
          active: false,
          action: 'none',
          folder: false,
          weekly: false,
          localSort: false,
          watchSection: false,
        },
        {
          index: 31,
          label: '复制到此',
          active: false,
          action: 'favorite.copyVideo',
          folder: false,
          weekly: false,
          localSort: false,
          watchSection: false,
        },
      ],
    });
    flushAll();
    stepMockTweens(0.16);
    expect(handle.handleKey('Down')).toBe(true);
    expect(handle.handleKey('Enter')).toBe(true);
    expect(intents[5]).toEqual({ kind: 'menuSelect', index: 31 });

    app.unmount();
    flushDeferredDisposals();
    uninstallInteractions();
    assertZeroLeaks(mock);
  });
});

describe('UpdateModal', () => {
  const sampleAvailable: UpdateModalState = {
    title: '发现新版本 v0.4.1',
    meta: '安装包 24.6 MB · ARM64',
    notes: '',
    fallback: '本次更新包含问题修复与体验改进。',
    blockDismiss: false,
    status: null,
    hint: null,
    progressLabel: null,
    progressFraction: 0,
    hasDownloadedBytes: false,
    primary: '立即更新',
    secondary: '取消',
    browser: '浏览器打开',
  };

  test('renders card geometry, emits intents, respects blockDismiss, freezes geometry on exit, and cleans up with zero leaks', () => {
    const { mock, root, interactions, uninstallInteractions } = setupMockCore(400, 800);

    const intents: UiIntent[] = [];
    setTestUiIntentSink((intent) => intents.push(intent));

    const widthSig = signal(400);
    const heightSig = signal(800);
    const safeAreaSig = signal<readonly [number, number, number, number]>([40, 0, 20, 0]);
    const darkSig = signal(false);
    const reducedSig = signal(false);
    const stateSig = signal<UpdateModalState | null>(sampleAvailable);

    let handle!: UpdateModalHandle;

    const app = mountLimApp(
      (s) => {
        handle = UpdateModal(s, {
          state: stateSig,
          width: widthSig,
          height: heightSig,
          safeArea: safeAreaSig,
          dark: darkSig,
          reduced: reducedSig,
          interactions: interactions.registry,
        });
        return handle.node;
      },
      { viewport: 0, root },
    );

    expect(handle.active()).toBe(true);
    expect(stepMockTweens(0.16)).toBe(false);
    expect(handle.active()).toBe(false);

    // Inspect card node geometry: width = min(416, 400 - 32) = 368, radius = 28
    const overlayRoot = mock.core.engine.children(root)[0]!;
    const [backdropNode, clipFrame] = mock.core.engine.children(overlayRoot);
    const contentContainer = mock.core.engine.children(clipFrame!)[0]!;
    const cardNode = mock.core.engine.children(contentContainer)[0]!;
    const cardStyle = mock.getNodeStyle(cardNode) as TaffyStyleFull;
    const cardVisual = mock.getNodeVisual(cardNode);

    const initialW = readDimLength(cardStyle.size.width)!;
    const initialH = readDimLength(cardStyle.size.height)!;
    const initialX = readDimLength(cardStyle.inset.left)!;
    const initialY = readDimLength(cardStyle.inset.top)!;
    expect(initialW).toBe(368);
    expect(initialX).toBe(16);
    expect(cardVisual?.shape?.kind).toBe('RRect');
    if (cardVisual?.shape?.kind === 'RRect' && 'radius' in cardVisual.shape) {
      expect(cardVisual.shape.radius).toBe(RADIUS.dialog);
    }

    // Collect interactive button nodes inside the card (footer has browser, secondary, primary)
    const cardChildren = mock.core.engine.children(cardNode);
    const footerRow = cardChildren[cardChildren.length - 1]!;
    const footerChildren = mock.core.engine.children(footerRow);
    const browserBtn = footerChildren[0]!;
    const rightGroup = footerChildren[footerChildren.length - 1]!;
    const [secondaryBtn, primaryBtn] = mock.core.engine.children(rightGroup);

    // Every button hit target has minSize.height >= 44 dp
    for (const btn of [browserBtn, secondaryBtn!, primaryBtn!]) {
      const btnStyle = mock.getNodeStyle(btn) as TaffyStyleFull;
      expect(readDimLength(btnStyle.minSize.height)).toBeGreaterThanOrEqual(44);
    }

    // Clicking buttons emits exact update commands
    expect(interactions.bridge.dispatchNodeClick(browserBtn)).toBe(true);
    expect(interactions.bridge.dispatchNodeClick(secondaryBtn!)).toBe(true);
    expect(interactions.bridge.dispatchNodeClick(primaryBtn!)).toBe(true);
    expect(intents).toEqual([
      { kind: 'run', command: 'ui.update.browser' },
      { kind: 'run', command: 'ui.update.cancel' },
      { kind: 'run', command: 'ui.update.start' },
    ]);

    // Backdrop click when blockDismiss === false emits ui.dismiss
    expect(interactions.bridge.dispatchNodeClick(backdropNode!)).toBe(true);
    expect(intents[3]).toEqual({ kind: 'run', command: 'ui.dismiss' });

    // Switch to downloading state (meter + blockDismiss: true)
    stateSig({
      ...sampleAvailable,
      notes: '1. 新增原生 TS 浮层\n2. 优化动效连贯性',
      blockDismiss: true,
      status: { kind: 'meter', height: 44, offset: 0, text: '正在下载安装包…' },
      progressLabel: '12.3 MB / 24.6 MB (50%)',
      progressFraction: 0.5,
      hasDownloadedBytes: true,
      primary: null,
      secondary: '取消',
    });
    flushAll();

    // Backdrop click MUST NOT dismiss while blockDismiss === true!
    const countBeforeBlocked = intents.length;
    interactions.bridge.dispatchNodeClick(backdropNode!);
    expect(intents).toHaveLength(countBeforeBlocked);

    // Switch to error state
    stateSig({
      ...sampleAvailable,
      blockDismiss: false,
      status: { kind: 'error', height: 44, offset: 0, text: '无法下载更新' },
      hint: '网络连接超时，请重试',
      primary: '重试',
    });
    flushAll();

    // Capture geometry right before closing, then close while changing viewport size!
    const preExitStyle = mock.getNodeStyle(cardNode) as TaffyStyleFull;
    const preExitW = readDimLength(preExitStyle.size.width)!;
    const preExitH = readDimLength(preExitStyle.size.height)!;
    const preExitY = readDimLength(preExitStyle.inset.top)!;

    batch(() => {
      stateSig(null);
      widthSig(1280);
      heightSig(900);
      safeAreaSig([0, 0, 0, 0]);
    });
    expect(handle.isClosing()).toBe(true);
    expect(handle.active()).toBe(true);

    // Card geometry stays strictly frozen (no collapse or recentering on first exit frame!)
    const exitStyle = mock.getNodeStyle(cardNode) as TaffyStyleFull;
    expect(readDimLength(exitStyle.size.width)).toBe(preExitW);
    expect(readDimLength(exitStyle.size.height)).toBe(preExitH);
    expect(readDimLength(exitStyle.inset.top)).toBe(preExitY);
    expect(initialH).toBeGreaterThan(220);
    expect(initialY).toBeGreaterThan(0);

    // Button clicks during closing are ignored
    const countBeforeExitClick = intents.length;
    interactions.bridge.dispatchNodeClick(secondaryBtn!);
    expect(intents).toHaveLength(countBeforeExitClick);

    // Exit completes at +160ms and unmounts cleanly
    expect(stepMockTweens(0.08)).toBe(true);
    expect(stepMockTweens(0.08)).toBe(false);
    flushAll();
    expect(handle.isClosing()).toBe(false);
    expect(mock.core.engine.children(root)).toHaveLength(0);

    // Reduced motion opens & closes immediately
    reducedSig(true);
    stateSig(sampleAvailable);
    flushAll();
    expect(handle.active()).toBe(false);
    expect(mock.core.engine.children(root)).toHaveLength(1);
    stateSig(null);
    flushAll();
    expect(handle.active()).toBe(false);
    expect(handle.isClosing()).toBe(false);
    expect(mock.core.engine.children(root)).toHaveLength(0);

    app.unmount();
    flushDeferredDisposals();
    uninstallInteractions();
    assertZeroLeaks(mock);
  });

  test('adapts card padding for narrow (< 340dp) vs wide (> 1000dp) viewports and meter minimum fill', () => {
    const { mock, root, interactions, uninstallInteractions } = setupMockCore(320, 700);

    const widthSig = signal(320);
    const heightSig = signal(700);
    const stateSig = signal<UpdateModalState | null>({
      ...sampleAvailable,
      blockDismiss: true,
      status: { kind: 'meter', height: 44, offset: 0, text: '正在下载安装包…' },
      progressLabel: '0 B / 24.6 MB (0%)',
      progressFraction: 0,
      hasDownloadedBytes: false,
      primary: null,
    });

    const app = mountLimApp(
      (s) =>
        UpdateModal(s, {
          state: stateSig,
          width: widthSig,
          height: heightSig,
          safeArea: always([0, 0, 0, 0]),
          dark: always(true),
          reduced: always(true),
          interactions: interactions.registry,
        }).node,
      { viewport: 0, root },
    );

    const overlayRoot = mock.core.engine.children(root)[0]!;
    const clipFrame = mock.core.engine.children(overlayRoot)[1]!;
    const contentContainer = mock.core.engine.children(clipFrame)[0]!;
    const cardNode = mock.core.engine.children(contentContainer)[0]!;

    // Narrow 320dp -> card width = 288 (< 340), padding = 18dp
    const narrowStyle = mock.getNodeStyle(cardNode) as TaffyStyleFull;
    expect(readDimLength(narrowStyle.size.width)).toBe(288);
    expect(readDimLength(narrowStyle.padding.left)).toBe(18);

    // Wide 1280dp -> card width capped at 416dp, padding = 24dp
    widthSig(1280);
    flushAll();
    const wideStyle = mock.getNodeStyle(cardNode) as TaffyStyleFull;
    expect(readDimLength(wideStyle.size.width)).toBe(416);
    expect(readDimLength(wideStyle.padding.left)).toBe(24);

    // Progress bar (6dp height): 0 downloaded bytes -> 1 draw op (track only);
    // hasDownloadedBytes=true with tiny fraction -> 2 draw ops (track + >= 6dp fill)
    const barNode = walkTree(mock, cardNode).find(
      (n) => readDimLength(mock.getNodeStyle(n)?.size?.height) === 6,
    )!;
    expect(mock.getNodeVisual(barNode)?.content).toHaveLength(1);

    stateSig({
      ...sampleAvailable,
      blockDismiss: true,
      status: { kind: 'meter', height: 44, offset: 0, text: '正在下载安装包…' },
      progressLabel: '128 KB / 24.6 MB (1%)',
      progressFraction: 0.001,
      hasDownloadedBytes: true,
      primary: null,
    });
    flushAll();
    const filledOps = mock.getNodeVisual(barNode)?.content;
    expect(filledOps).toHaveLength(2);
    const fillOp = filledOps![1]!;
    if (fillOp.op === 'shape' && fillOp.geometry?.kind === 'RRect' && 'rect' in fillOp.geometry) {
      const rect = fillOp.geometry.rect as { width: number };
      expect(rect.width).toBe(6);
    }

    app.unmount();
    flushDeferredDisposals();
    uninstallInteractions();
    assertZeroLeaks(mock);
  });
});

describe('Expired runId settled completion immunity', () => {
  test('Popover ignores stale close completion event after mid-close reopen', () => {
    const { mock, root, interactions, uninstallInteractions } = setupMockCore(1280, 800);
    const fakeMotion = installFakeHostMotion();

    const open = signal(true);
    const key = signal(1);
    let handle!: PopoverHandle;

    const app = mountLimApp(
      (s) => {
        handle = Popover(s, {
          open,
          presentationKey: key,
          placement: always({
            panel: { x: 100, y: 120, width: 200, height: 150 },
            pivotX: 100,
            pivotY: 120,
            flippedUp: false,
          }),
          palette: always(LIGHT_PALETTE),
          reduced: always(false),
          interactions: interactions.registry,
          viewportWidth: always(1280),
          viewportHeight: always(800),
          children: (cs) => Text(cs, { text: 'Item', color: color4f(LIGHT_PALETTE.ink) }),
        });
        return handle.node;
      },
      { viewport: 0, root },
    );

    const openRun1 = fakeMotion.startedScalarRuns[fakeMotion.startedScalarRuns.length - 1]!;
    fakeMotion.settleScalar(openRun1.controllerId, openRun1.runId);
    expect(mock.core.engine.children(root)).toHaveLength(1);

    // Start closing and capture stale close runId.
    open(false);
    flushAll();
    const staleCloseRun = fakeMotion.startedScalarRuns[fakeMotion.startedScalarRuns.length - 1]!;
    expect(staleCloseRun.target).toBe(0);
    expect(handle.isClosing()).toBe(true);

    // Reopen BEFORE close settles.
    open(true);
    flushAll();
    expect(handle.isClosing()).toBe(false);

    // Late arrival of stale close completion MUST NOT unmount the reopened Popover!
    dispatchMotionSettledEvents([
      { controllerId: staleCloseRun.controllerId, runId: staleCloseRun.runId },
    ]);
    flushAll();
    expect(mock.core.engine.children(root)).toHaveLength(1);
    expect(handle.isClosing()).toBe(false);

    app.unmount();
    flushDeferredDisposals();
    uninstallInteractions();
    assertZeroLeaks(mock);
  });

  test('ModalSheet ignores stale close completion event after mid-close reopen', () => {
    const { mock, root, interactions, uninstallInteractions } = setupMockCore(1000, 800);
    const fakeMotion = installFakeHostMotion();

    const open = signal(true);
    let handle!: ModalSheetHandle;

    const app = mountLimApp(
      (s) => {
        handle = ModalSheet(s, {
          open,
          variant: always('dialog'),
          viewportWidth: always(1000),
          viewportHeight: always(800),
          palette: always(LIGHT_PALETTE),
          reduced: always(false),
          interactions: interactions.registry,
          children: (cs) => Text(cs, { text: 'Modal', color: color4f(LIGHT_PALETTE.ink) }),
        });
        return handle.node;
      },
      { viewport: 0, root },
    );

    const openRun = fakeMotion.startedScalarRuns[fakeMotion.startedScalarRuns.length - 1]!;
    fakeMotion.settleScalar(openRun.controllerId, openRun.runId);

    open(false);
    flushAll();
    const staleClose = fakeMotion.startedScalarRuns[fakeMotion.startedScalarRuns.length - 1]!;
    expect(staleClose.target).toBe(0);

    open(true);
    flushAll();
    dispatchMotionSettledEvents([
      { controllerId: staleClose.controllerId, runId: staleClose.runId },
    ]);
    flushAll();
    expect(mock.core.engine.children(root)).toHaveLength(1);
    expect(handle.isClosing()).toBe(false);

    app.unmount();
    flushDeferredDisposals();
    uninstallInteractions();
    assertZeroLeaks(mock);
  });

  test('Dialog ignores stale close completion event after mid-close reopen', async () => {
    const { mock, root, interactions, uninstallInteractions } = setupMockCore(1000, 800);
    const { Dialog } = await import('../components/Dialog');
    const fakeMotion = installFakeHostMotion();

    const frame = signal<DialogBounds | undefined>({
      presentation: 1,
      left: 0,
      top: 0,
      right: 1000,
      bottom: 800,
      edit: false,
      closing: false,
    });
    let handle!: ReturnType<typeof Dialog>;

    const app = mountLimApp(
      (s) => {
        handle = Dialog(s, {
          frame,
          dark: always(false),
          reduced: always(false),
          interactions: interactions.registry,
          labels: ['取消', '确定'],
          placeholder: '请输入',
        });
        return handle.node;
      },
      { viewport: 0, root },
    );

    const openRun = fakeMotion.startedScalarRuns[fakeMotion.startedScalarRuns.length - 1]!;
    fakeMotion.settleScalar(openRun.controllerId, openRun.runId);
    expect(handle.active()).toBe(false);

    // Begin closing dialog.
    frame({ ...frame()!, closing: true });
    flushAll();
    const staleClose = fakeMotion.startedScalarRuns[fakeMotion.startedScalarRuns.length - 1]!;
    expect(staleClose.target).toBe(0);
    expect(handle.isClosing()).toBe(true);

    // Reopen dialog before close settles.
    frame({ ...frame()!, presentation: 2, closing: false });
    flushAll();
    expect(handle.isClosing()).toBe(false);
    expect(handle.active()).toBe(true);

    // Stale close event must be ignored; dialog stays active & mounted!
    dispatchMotionSettledEvents([
      { controllerId: staleClose.controllerId, runId: staleClose.runId },
    ]);
    flushAll();
    expect(mock.core.engine.children(root)).toHaveLength(1);
    expect(handle.active()).toBe(true);
    expect(handle.isClosing()).toBe(false);

    app.unmount();
    flushDeferredDisposals();
    uninstallInteractions();
    assertZeroLeaks(mock);
  });

  test('SessionBanner uses SelfRRect(24), animates 120ms enter/exit, and ignores stale close runId', async () => {
    const { mock, root, interactions, uninstallInteractions } = setupMockCore(1280, 800);
    const { SessionBanner } = await import('./SessionBanner');
    const fakeMotion = installFakeHostMotion();
    const ui = createShell(baseShellState(), false);
    let handle!: ReturnType<typeof SessionBanner>;

    const app = mountLimApp(
      (s) => {
        handle = SessionBanner(s, ui, interactions.registry);
        return handle.node;
      },
      { viewport: 0, root },
    );

    // Show expired notice -> mounts with SelfRRect(radius: 24).
    handle.present(baseShellState(), { epoch: 1, revision: 1, expired: true });
    flushAll();
    expect(mock.core.engine.children(root)).toHaveLength(1);
    const bannerNode = mock.core.engine.children(root)[0]!;
    expect(mock.getNodeVisual(bannerNode)?.shape).toEqual({ kind: 'SelfRRect', radius: 24 });

    const openRun = fakeMotion.startedScalarRuns[fakeMotion.startedScalarRuns.length - 1]!;
    fakeMotion.settleScalar(openRun.controllerId, openRun.runId);
    expect(handle.active()).toBe(false);

    // Begin exit -> captures stale close runId.
    handle.present(baseShellState(), { epoch: 1, revision: 1, expired: false });
    flushAll();
    const staleClose = fakeMotion.startedScalarRuns[fakeMotion.startedScalarRuns.length - 1]!;
    expect(staleClose.target).toBe(0);
    expect(handle.active()).toBe(true);
    expect(mock.core.engine.children(root)).toHaveLength(1);

    // Re-show before exit settles -> stale close completion MUST NOT clear scene!
    handle.present(baseShellState(), { epoch: 1, revision: 2, expired: true });
    flushAll();
    dispatchMotionSettledEvents([
      { controllerId: staleClose.controllerId, runId: staleClose.runId },
    ]);
    flushAll();
    expect(mock.core.engine.children(root)).toHaveLength(1);

    // Fresh close & settle unmounts banner cleanly.
    const openRun2 = fakeMotion.startedScalarRuns[fakeMotion.startedScalarRuns.length - 1]!;
    fakeMotion.settleScalar(openRun2.controllerId, openRun2.runId);
    handle.present(baseShellState(), { epoch: 1, revision: 2, expired: false });
    flushAll();
    const finalClose = fakeMotion.startedScalarRuns[fakeMotion.startedScalarRuns.length - 1]!;
    fakeMotion.settleScalar(finalClose.controllerId, finalClose.runId);
    flushAll();
    expect(mock.core.engine.children(root)).toHaveLength(0);

    app.unmount();
    flushDeferredDisposals();
    uninstallInteractions();
    assertZeroLeaks(mock);
  });

  test('LegacyOverlayHost animates exit freeze via onSettled and ignores stale close runId', async () => {
    const { mock, root, interactions, uninstallInteractions } = setupMockCore(1280, 800);
    const { LegacyOverlayHost } = await import('./LegacyOverlayHost');
    const fakeMotion = installFakeHostMotion();

    const payload: LegacyOverlayPayload = {
      key: 'drawer:1',
      variant: 'side-sheet',
      sheetX: 864,
      sheetY: 0,
      sheetWidth: 416,
      sheetHeight: 800,
      showScrim: true,
      embedded: false,
    };
    const stateSig = signal<LegacyOverlayPayload | null>(payload);
    let handle!: ReturnType<typeof LegacyOverlayHost>;

    const app = mountLimApp(
      (s) => {
        handle = LegacyOverlayHost(s, {
          state: stateSig,
          width: always(1280),
          height: always(800),
          dark: always(false),
          reduced: always(false),
          interactions: interactions.registry,
        });
        return handle.node;
      },
      { viewport: 0, root },
    );

    const openRun = fakeMotion.startedScalarRuns[fakeMotion.startedScalarRuns.length - 1]!;
    fakeMotion.settleScalar(openRun.controllerId, openRun.runId);
    expect(mock.core.engine.children(root)).toHaveLength(1);
    expect(handle.nodeHandle()).toBeDefined();

    // Begin closing -> frozen remains mounted until onSettled.
    stateSig(null);
    flushAll();
    const staleClose = fakeMotion.startedScalarRuns[fakeMotion.startedScalarRuns.length - 1]!;
    expect(staleClose.target).toBe(0);
    expect(handle.isClosing()).toBe(true);
    expect(mock.core.engine.children(root)).toHaveLength(1);

    // Reopen mid-close -> stale close event MUST NOT clear frozen!
    stateSig(payload);
    flushAll();
    expect(handle.isClosing()).toBe(false);
    dispatchMotionSettledEvents([
      { controllerId: staleClose.controllerId, runId: staleClose.runId },
    ]);
    flushAll();
    expect(mock.core.engine.children(root)).toHaveLength(1);
    expect(handle.nodeHandle()).toBeDefined();

    // Clean close & settle clears frozen and unmounts subtree.
    const openRun2 = fakeMotion.startedScalarRuns[fakeMotion.startedScalarRuns.length - 1]!;
    fakeMotion.settleScalar(openRun2.controllerId, openRun2.runId);
    stateSig(null);
    flushAll();
    const finalClose = fakeMotion.startedScalarRuns[fakeMotion.startedScalarRuns.length - 1]!;
    fakeMotion.settleScalar(finalClose.controllerId, finalClose.runId);
    flushAll();
    expect(handle.isClosing()).toBe(false);
    expect(mock.core.engine.children(root)).toHaveLength(0);
    expect(handle.nodeHandle()).toBeUndefined();

    app.unmount();
    flushDeferredDisposals();
    uninstallInteractions();
    assertZeroLeaks(mock);
  });
});
