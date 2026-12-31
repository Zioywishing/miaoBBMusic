import { afterEach, describe, expect, test } from 'bun:test';
import { SlotKind } from '@lim/ui-core';
import type {
  Color4f,
  LimCoreGlobal,
  NodeHandle,
  Point,
  SpatialSnapshot,
  Vec2,
} from '@lim/ui-core';
import {
  Fragment,
  createScope,
  createSlot,
  fixed,
  flushDeferredDisposals,
  flushPendingVisuals,
  mountLimApp,
  signal,
} from '@lim/signals-runtime';
import { createStrictMockLimCore } from '../../signals-runtime/tests/mockLimCore';
import {
  ImeActionKind,
  InteractionRegistry,
  LimColorScheme,
  LimFocusRing,
  LimSelectableText,
  LimText,
  LimTextInput,
  TextInputRegistry,
  resetA11yRegistry,
  setLimWidgetsContext,
  useInteractive,
} from '../src/index';
import type { DragAxis, ImeOpenConfig, LimHostIoGlobal } from '../src/index';

interface WidgetTestGlobal {
  __lim_core?: LimCoreGlobal | undefined;
  __lim_host_io?: LimHostIoGlobal | undefined;
}

const g = globalThis as unknown as WidgetTestGlobal;

describe('@lim/signals-widgets standalone contract', () => {
  afterEach(() => {
    setLimWidgetsContext(null);
    resetA11yRegistry();
    g.__lim_host_io = undefined;
    g.__lim_core = undefined;
  });

  test('LimText, LimFocusRing, LimTextInput, and LimSelectableText work standalone with zero VERRE deps and zero leaked slots', () => {
    const mock = createStrictMockLimCore();
    const mapPoint: SpatialSnapshot['mapPoint'] = (
      from: NodeHandle | null,
      to: NodeHandle | null,
      ptOrX: Point | Vec2 | number,
      maybeY?: number,
    ): Vec2 => {
      let x = 0;
      let y = 0;
      if (typeof ptOrX === 'number') {
        x = ptOrX;
        y = maybeY ?? 0;
      } else if ('x' in ptOrX) {
        x = ptOrX.x;
        y = ptOrX.y;
      } else {
        x = ptOrX[0];
        y = ptOrX[1];
      }
      if (from !== null && to === null) {
        return [x + 200, y + 60];
      }
      if (from === null && to !== null) {
        return [x - 200, y - 60];
      }
      return [x, y];
    };
    const translatedCore: LimCoreGlobal = {
      ...mock.core,
      engine: {
        ...mock.core.engine,
        withSpatial<R>(viewport: number, fn: (snap: SpatialSnapshot) => R): R {
          return mock.core.engine.withSpatial(viewport, (snap) => fn({ ...snap, mapPoint }));
        },
      },
    };
    g.__lim_core = translatedCore;
    const root = translatedCore.engine.createViewport(0, { width: 800, height: 600 }, 1.0);

    const appScope = createScope();
    const focusRingSlot = createSlot(appScope, SlotKind.Vec4, [0, 0, 0, 0]);
    const interactions = new InteractionRegistry();
    const textInputs = new TextInputRegistry();

    const width = signal(800);
    const height = signal(600);
    const zero = signal(0);
    const scheme = signal(LimColorScheme.Dark);

    const openedActions: Array<ImeActionKind | undefined> = [];
    const caretCalls: Array<{
      x: number;
      y: number;
      w: number;
      h: number;
      transform: readonly number[] | undefined;
    }> = [];

    g.__lim_host_io = {
      openIme(
        _text: string,
        _base: number,
        _extent: number,
        _cs: number | null,
        _ce: number | null,
        cfg?: ImeOpenConfig,
      ): number {
        openedActions.push(cfg?.action);
        return 1;
      },
      syncIme(): void {},
      closeIme(): void {},
      setImeCaretRect(
        x: number,
        y: number,
        w: number,
        h: number,
        transform4x4?: readonly number[],
      ): void {
        caretCalls.push({ x, y, w, h, transform: transform4x4 });
      },
      registerTextSelectionTarget(): void {},
      unregisterTextSelectionTarget(): void {},
      registerDragTarget(): void {},
      unregisterDragTarget(): void {},
      setAutoScrollVelocity(): void {},
    };

    setLimWidgetsContext({
      viewportId: 0,
      rootNode: root,
      interactions,
      textInputs,
      viewport: {
        width,
        height,
        safeAreaLeft: zero,
        safeAreaTop: zero,
        safeAreaRight: zero,
        safeAreaBottom: zero,
      },
      colorScheme: scheme,
      focusRingRectSlot: focusRingSlot,
    });

    const inputText = signal('Hello');
    const inputFocused = signal(true);
    const proseText = signal('Selectable curatorial note');
    const ink: Color4f = [0.95, 0.95, 0.95, 1.0];

    const app = mountLimApp(
      (s) =>
        Fragment([
          LimText(s, {
            text: fixed('Standalone Title'),
            color: fixed(ink),
            fontSize: fixed(18),
          }),
          LimTextInput(s, {
            modelValue: inputText,
            focused: inputFocused,
            viewportWidth: () => 280,
            height: () => 40,
            fontSize: fixed(14),
            isCompact: () => false,
            imeAction: fixed(ImeActionKind.Send),
            originX: fixed(200),
            originY: fixed(60),
          }),
          LimSelectableText(s, {
            text: proseText,
            color: () => ink,
            fontSize: fixed(14),
            isCompact: () => false,
          }),
          LimFocusRing(s),
        ]),
      { viewport: 0, root },
    );

    flushPendingVisuals();
    flushDeferredDisposals();

    // Verify configurable imeAction (not hardcoded to Search!).
    expect(openedActions).toEqual([ImeActionKind.Send]);

    // Verify IME caret double-transform fix: caret rect is editable-local (NOT pre-translated
    // by originX=200 / originY=60), while transform4x4 carries the (200, 60) translation!
    expect(caretCalls.length).toBeGreaterThan(0);
    const lastCaret = caretCalls[caretCalls.length - 1]!;
    expect(lastCaret.x).toBeGreaterThanOrEqual(0);
    expect(lastCaret.x).toBeLessThan(120);
    expect(lastCaret.y).toBeGreaterThanOrEqual(0);
    expect(lastCaret.y).toBeLessThan(40);
    expect(lastCaret.transform).toBeDefined();
    expect(lastCaret.transform?.[12]).toBe(200);
    expect(lastCaret.transform?.[13]).toBe(60);

    // Unmount and dispose context scope -> ZERO leaked slots, effects, pictures, or reactives!
    app.unmount();
    appScope.dispose();
    flushDeferredDisposals();

    expect(mock.core.engine.slotCount()).toBe(0);
    expect(mock.liveEffectCount()).toBe(0);
    expect(mock.livePictureCount()).toBe(0);
    expect(mock.liveReactiveCount()).toBe(0);

    const _rootCheck: NodeHandle = root;
    expect(_rootCheck).toBeDefined();
  });

  test('InteractionRegistry syncs static capabilities, passive observation mask, native slots, and bridge()', () => {
    const mock = createStrictMockLimCore();
    g.__lim_core = mock.core;
    const root = mock.core.engine.createViewport(0, { width: 400, height: 600 }, 1.0);
    const parent = mock.core.engine.createNode(0, {}, {});
    const child = mock.core.engine.createNode(0, {}, {});
    mock.core.engine.appendChild(root, parent);
    mock.core.engine.appendChild(parent, child);

    const capsLog: number[] = [];
    const obsLog: number[] = [];
    let boundPtrSlot: unknown = null;
    let boundLocalSlot: unknown = null;
    g.__lim_host_io = {
      setNodeCapabilities(_node, bits) {
        capsLog.push(bits);
      },
      clearNodeCapabilities() {
        capsLog.push(0);
      },
      setPointerObservation(maskBits) {
        obsLog.push(maskBits);
      },
      setPointerSlot(slot) {
        boundPtrSlot = slot;
      },
      registerLocalPointerSlot(_node, slot) {
        boundLocalSlot = slot;
      },
      unregisterLocalPointerSlot() {
        boundLocalSlot = null;
      },
    };

    const reg = new InteractionRegistry();
    const ptrSlot = mock.core.engine.createSlot(SlotKind.Vec4, [0, 0, 0, 0]);
    const locSlot = mock.core.engine.createSlot(SlotKind.Vec4, [0, 0, 0, 0]);
    const unbindPtr = reg.bindPointerSlot(ptrSlot);
    const unbindLoc = reg.bindLocalPointerSlot(parent, locSlot);
    expect(boundPtrSlot).toBe(ptrSlot);
    expect(boundLocalSlot).toBe(locSlot);

    const log: string[] = [];
    const disposeParent = reg.registerScoped(parent, {
      onClick: (_h, ptr) => log.push(`click:${ptr ? ptr.viewportPos[0] : 'a11y'}`),
      onPressChange: (down, detail) => log.push(`press:${down}:${detail?.reason ?? 'none'}`),
      onPressMove: (ptr) => log.push(`pm:${ptr.localPos?.[0] ?? -1}`),
      pressInScroll: true,
      onLongPress: (ptr) => log.push(`lp:${ptr.device}`),
    });
    // CLICK(1) | PRESS(2) | PRESS_MOVE(4) | PRESS_IN_SCROLL(8) | LONG_PRESS(64) = 79
    expect(capsLog[capsLog.length - 1]).toBe(79);

    const disposeObs = reg.observePointer(
      (ev, _dt, pressed) => log.push(`obs:${ev.phase}:${pressed}`),
      { contact: true },
    );
    expect(obsLog[obsLog.length - 1]).toBe(1);

    const bridge = reg.bridge();
    // Single child handle MUST NOT secretly walk eng.parent() to parent!
    expect(bridge.dispatchNodeClick(child)).toBe(false);
    // Explicit visual path [child, parent] dispatches with pointer detail!
    const detail = {
      pointerId: 1,
      device: 'touch' as const,
      phase: 'up' as const,
      viewportPos: [180, 320] as const,
      downPos: [180, 320] as const,
      localPos: [60, 20] as const,
      timestampSecs: 1.0,
      shift: false,
      secondary: false,
    };
    expect(bridge.dispatchNodeClick([child, parent], detail, parent)).toBe(true);
    expect(bridge.dispatchNodePressMove(parent, detail)).toBe(true);
    expect(bridge.dispatchNodeLongPress(parent, detail)).toBe(true);
    expect(bridge.dispatchPointer(detail, 0.016, false)).toBe(true);
    // Move is NOT subscribed in { contact: true } -> ignored!
    expect(bridge.dispatchPointer({ ...detail, phase: 'move' }, 0.016, true)).toBe(false);

    expect(log).toEqual(['click:180', 'pm:60', 'lp:touch', 'obs:up:false']);

    disposeObs();
    expect(obsLog[obsLog.length - 1]).toBe(0);
    disposeParent();
    expect(capsLog[capsLog.length - 1]).toBe(0);
    unbindPtr();
    unbindLoc();
    expect(boundPtrSlot).toBeNull();
    expect(boundLocalSlot).toBeNull();
    mock.core.engine.destroySlot(ptrSlot);
    mock.core.engine.destroySlot(locSlot);
  });

  test('InteractionRegistry isolates secondary clicks to onContextMenu and syncs dragAxis lifecycle', () => {
    const mock = createStrictMockLimCore();
    g.__lim_core = mock.core;
    const root = mock.core.engine.createViewport(0, { width: 400, height: 600 }, 1.0);
    const parent = mock.core.engine.createNode(0, {}, {});
    const clickOnlyChild = mock.core.engine.createNode(0, {}, {});
    const sliderNode = mock.core.engine.createNode(0, {}, {});
    mock.core.engine.appendChild(root, parent);
    mock.core.engine.appendChild(parent, clickOnlyChild);
    mock.core.engine.appendChild(root, sliderNode);

    const capsByNode = new Map<string, number>();
    const axisLog: Array<{ readonly key: string; readonly axis: DragAxis }> = [];
    g.__lim_host_io = {
      setNodeCapabilities(node, bits) {
        capsByNode.set(mock.core.engine.nodeKey(node), bits);
      },
      clearNodeCapabilities(node) {
        capsByNode.set(mock.core.engine.nodeKey(node), 0);
      },
      setNodeDragAxis(node, axis) {
        axisLog.push({ key: mock.core.engine.nodeKey(node), axis });
      },
      registerDragTarget() {},
      unregisterDragTarget() {},
    };

    const reg = new InteractionRegistry();
    const events: string[] = [];

    const disposeClickOnly = reg.registerScoped(clickOnlyChild, {
      onClick: () => events.push('child-click'),
    });

    const primaryDetail = {
      pointerId: 1,
      device: 'mouse' as const,
      phase: 'up' as const,
      viewportPos: [100, 120] as const,
      downPos: [100, 120] as const,
      localPos: [20, 10] as const,
      timestampSecs: 1.0,
      shift: false,
      secondary: false,
    };
    const secondaryDetail = {
      ...primaryDetail,
      pointerId: 2,
      secondary: true,
    };

    // Secondary click on an onClick-only node MUST return false and never activate onClick.
    expect(reg.dispatchClick([clickOnlyChild], secondaryDetail, clickOnlyChild)).toBe(false);
    expect(events).toEqual([]);

    // Primary click on the same node still dispatches normally.
    expect(reg.dispatchClick([clickOnlyChild], primaryDetail, clickOnlyChild)).toBe(true);
    expect(events).toEqual(['child-click']);

    // Register onContextMenu on parent -> CAP_CONTEXT_MENU (1 << 7 = 128) synced to host.
    const disposeParent = reg.registerScoped(parent, {
      onContextMenu: (_h, ptr) => events.push(`ctx:${ptr.viewportPos[0]},${ptr.secondary}`),
    });
    expect(capsByNode.get(mock.core.engine.nodeKey(parent))).toBe(1 << 7);

    // Primary click on onContextMenu-only parent MUST NOT invoke onContextMenu.
    expect(reg.dispatchClick([parent], primaryDetail, parent)).toBe(false);
    expect(events).toEqual(['child-click']);

    // Secondary click along [clickOnlyChild, parent] skips child's onClick and hits parent's onContextMenu.
    expect(reg.dispatchClick([clickOnlyChild, parent], secondaryDetail, clickOnlyChild)).toBe(true);
    expect(events).toEqual(['child-click', 'ctx:100,true']);

    // Direct target hit on parent also invokes onContextMenu.
    expect(reg.dispatchClick([clickOnlyChild, parent], secondaryDetail, parent)).toBe(true);
    expect(events).toEqual(['child-click', 'ctx:100,true', 'ctx:100,true']);

    // useInteractive forwards onContextMenu and dragAxis and resets dragAxis to 'any' on cleanup.
    const scope = createScope();
    const interactive = useInteractive(scope, reg, {
      onContextMenu: (_h, ptr) => events.push(`slider-ctx:${ptr.viewportPos[1]}`),
      onDrag: () => {},
      dragAxis: 'horizontal',
      trackPress: false,
      trackHover: false,
    });
    const detachSlider = interactive.attach(sliderNode);
    const sliderKey = mock.core.engine.nodeKey(sliderNode);
    // DRAG(32) | CONTEXT_MENU(128) = 160
    expect(capsByNode.get(sliderKey)).toBe((1 << 5) | (1 << 7));
    expect(axisLog[axisLog.length - 1]).toEqual({ key: sliderKey, axis: 'horizontal' });
    expect(reg.dispatchClick([sliderNode], secondaryDetail, sliderNode)).toBe(true);
    expect(events[events.length - 1]).toBe('slider-ctx:120');

    detachSlider?.();
    expect(capsByNode.get(sliderKey)).toBe(0);
    expect(axisLog[axisLog.length - 1]).toEqual({ key: sliderKey, axis: 'any' });
    scope.dispose();

    // Non-scoped register + unregisterDrag + clearAll also synchronize and clean up dragAxis.
    reg.register(sliderNode, {
      onDrag: () => {},
      dragAxis: 'vertical',
    });
    expect(axisLog[axisLog.length - 1]).toEqual({ key: sliderKey, axis: 'vertical' });
    reg.unregisterDrag(sliderNode);
    expect(axisLog[axisLog.length - 1]).toEqual({ key: sliderKey, axis: 'any' });

    reg.register(sliderNode, {
      onDrag: () => {},
      dragAxis: 'horizontal',
    });
    expect(axisLog[axisLog.length - 1]).toEqual({ key: sliderKey, axis: 'horizontal' });
    reg.clearAll();
    expect(axisLog[axisLog.length - 1]).toEqual({ key: sliderKey, axis: 'any' });

    disposeParent();
    disposeClickOnly();
  });
});
