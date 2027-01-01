import { afterEach, describe, expect, test } from 'bun:test';
import { HitMode, PictureCmdOp, SlotKind } from '@lim/ui-core';
import type {
  Color4f,
  LimCoreGlobal,
  NodeHandle,
  Point,
  ReactivePictureHandle,
  SpatialSnapshot,
  Vec2,
} from '@lim/ui-core';
import {
  Fragment,
  LimNode,
  Show,
  batch,
  createPicture,
  createScope,
  createSlot,
  fixed,
  flushAll,
  flushDeferredDisposals,
  flushPendingVisuals,
  mountLimApp,
  reactiveAttach,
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
  TextAffinity,
  TextInputRegistry,
  makeVisual,
  pictureOp,
  resetA11yRegistry,
  setLimWidgetsContext,
  useInteractive,
} from '../src/index';
import type {
  DragAxis,
  ImeOpenConfig,
  LimHostIoGlobal,
  LimTextGlobal,
  LimTextHandle,
  ParagraphRunSpec,
  ParagraphSpec,
  PressDetail,
  RectTuple,
} from '../src/index';

interface WidgetTestGlobal {
  __lim_core?: LimCoreGlobal | undefined;
  __lim_host_io?: LimHostIoGlobal | undefined;
  __lim_text?: LimTextGlobal | undefined;
}

const g = globalThis as unknown as WidgetTestGlobal;

describe('@lim/signals-widgets standalone contract', () => {
  afterEach(() => {
    setLimWidgetsContext(null);
    resetA11yRegistry();
    g.__lim_text = undefined;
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

  test('LimText forwards native ellipsis reactively and exposes safe onParagraphReady handle', () => {
    const mock = createStrictMockLimCore();
    g.__lim_core = mock.core;
    const root = mock.core.engine.createViewport(0, { width: 320, height: 200 }, 1.0);

    const boundSpecs: ParagraphSpec[] = [];
    const updatedSpecs: ParagraphSpec[] = [];
    const destroyedIds: number[] = [];
    let nextParagraphId = 10;

    g.__lim_text = {
      bindParagraph(_node, spec) {
        boundSpecs.push({ ...spec });
        const id = nextParagraphId++;
        const pic = mock.core.skia.recordPicture([]) as unknown as ReactivePictureHandle;
        return { id, picture: pic, width: 120, height: 22 };
      },
      updateParagraph(_id, _node, spec) {
        updatedSpecs.push({ ...spec });
        const pic = mock.core.skia.recordPicture([]) as unknown as ReactivePictureHandle;
        return { picture: pic, width: 120, height: 22 };
      },
      destroyParagraph(id) {
        destroyedIds.push(id);
      },
      lineCount() {
        return 1;
      },
      didExceedMaxLines() {
        return true;
      },
      measureMetrics() {
        return {
          width: 118,
          height: 22,
          maxIntrinsicWidth: 280,
          minIntrinsicWidth: 42,
          alphabeticBaseline: 16,
          lineCount: 1,
          didExceedMaxLines: true,
        };
      },
      hitTestPosition(_id, x) {
        return {
          offset: Math.max(0, Math.round(x / 8)),
          affinity: TextAffinity.Downstream,
        };
      },
      selectionRects(_id, startUtf16, endUtf16) {
        return startUtf16 < endUtf16 ? [[startUtf16 * 8, 0, endUtf16 * 8, 22]] : [];
      },
    };

    const textSig = signal('Long single-line headline truncated natively');
    const ellipsisSig = signal<boolean | string | undefined>(true);
    const maxLinesSig = signal<number | undefined>(1);
    let readyHandle: LimTextHandle | null = null;

    const app = mountLimApp(
      (s) =>
        LimText(s, {
          text: textSig,
          color: fixed([1, 1, 1, 1]),
          fontSize: fixed(16),
          maxLines: maxLinesSig,
          ellipsis: ellipsisSig,
          onParagraphReady: (ref) => {
            readyHandle = ref;
          },
        }),
      { viewport: 0, root },
    );

    expect(boundSpecs.length).toBe(1);
    expect(boundSpecs[0]!.ellipsis).toBe('\u2026');
    expect(boundSpecs[0]!.maxLines).toBe(1);
    expect(readyHandle).not.toBeNull();
    expect(readyHandle!.paragraphId).toBe(10);
    expect(readyHandle!.lineCount()).toBe(1);
    expect(readyHandle!.didExceedMaxLines()).toBe(true);
    expect(readyHandle!.measureMetrics()?.maxIntrinsicWidth).toBe(280);
    expect(readyHandle!.hitTestPosition(16, 10)).toEqual({
      offset: 2,
      affinity: TextAffinity.Downstream,
    });
    expect(readyHandle!.selectionRects(0, 4)).toEqual([[0, 0, 32, 22]]);

    // Custom ellipsis string triggers reactive updateParagraph.
    ellipsisSig('...');
    expect(updatedSpecs.length).toBe(1);
    expect(updatedSpecs[0]!.ellipsis).toBe('...');
    expect(updatedSpecs[0]!.maxLines).toBe(1);

    // Disabling ellipsis omits spec.ellipsis; empty string normalizes to same undefined (no extra update).
    ellipsisSig(false);
    expect(updatedSpecs.length).toBe(2);
    expect(updatedSpecs[1]!.ellipsis).toBeUndefined();

    ellipsisSig('');
    expect(updatedSpecs.length).toBe(2);

    // Enabling ellipsis with omitted maxLines forwards both faithfully without rewriting maxLines.
    batch(() => {
      ellipsisSig(true);
      maxLinesSig(undefined);
    });
    expect(updatedSpecs.length).toBe(3);
    expect(updatedSpecs[2]!.ellipsis).toBe('\u2026');
    expect(updatedSpecs[2]!.maxLines).toBeUndefined();

    app.unmount();
    flushDeferredDisposals();

    expect(destroyedIds).toEqual([10]);
    // Post-unmount queries fail safely without touching destroyed paragraph IDs.
    expect(readyHandle!.lineCount()).toBe(0);
    expect(readyHandle!.didExceedMaxLines()).toBe(false);
    expect(readyHandle!.measureMetrics()).toBeNull();
    expect(readyHandle!.hitTestPosition(0, 0)).toBeNull();
    expect(readyHandle!.selectionRects(0, 2)).toEqual([]);
    expect(mock.core.engine.slotCount()).toBe(0);
    expect(mock.livePictureCount()).toBe(0);
    expect(mock.liveEffectCount()).toBe(0);
    expect(mock.liveReactiveCount()).toBe(0);
  });

  test('LimText onParagraphReady handle exposes and forwards caretRect safely', () => {
    const mock = createStrictMockLimCore();
    g.__lim_core = mock.core;
    const root = mock.core.engine.createViewport(0, { width: 320, height: 200 }, 1.0);

    const caretCalls: Array<{
      readonly id: number;
      readonly offsetUtf16: number;
      readonly affinity: TextAffinity | undefined;
    }> = [];

    g.__lim_text = {
      bindParagraph() {
        const pic = mock.core.skia.recordPicture([]) as unknown as ReactivePictureHandle;
        return { id: 21, picture: pic, width: 120, height: 22 };
      },
      updateParagraph() {
        const pic = mock.core.skia.recordPicture([]) as unknown as ReactivePictureHandle;
        return { picture: pic, width: 120, height: 22 };
      },
      destroyParagraph() {},
      caretRect(id, offsetUtf16, affinity) {
        caretCalls.push({ id, offsetUtf16, affinity });
        return [offsetUtf16 * 8, affinity === TextAffinity.Upstream ? 0 : 22, 2, 22];
      },
    };

    let readyHandle: LimTextHandle | null = null;
    const app = mountLimApp(
      (s) =>
        LimText(s, {
          text: fixed('Caret geometry probe'),
          color: fixed([1, 1, 1, 1]),
          fontSize: fixed(16),
          onParagraphReady: (ref) => {
            readyHandle = ref;
          },
        }),
      { viewport: 0, root },
    );

    expect(readyHandle).not.toBeNull();
    expect(readyHandle!.caretRect(4)).toEqual([32, 22, 2, 22]);
    expect(readyHandle!.caretRect(6, TextAffinity.Upstream)).toEqual([48, 0, 2, 22]);
    expect(caretCalls).toEqual([
      { id: 21, offsetUtf16: 4, affinity: undefined },
      { id: 21, offsetUtf16: 6, affinity: TextAffinity.Upstream },
    ]);

    app.unmount();
    flushDeferredDisposals();

    // Post-unmount queries must return null without calling the host adapter.
    expect(readyHandle!.caretRect(4)).toBeNull();
    expect(caretCalls.length).toBe(2);
    expect(mock.core.engine.slotCount()).toBe(0);
    expect(mock.livePictureCount()).toBe(0);
    expect(mock.liveEffectCount()).toBe(0);
    expect(mock.liveReactiveCount()).toBe(0);
  });

  test('InteractionRegistry.bridge() enforces canonical 5-phase batch commit order without duplicate flushes', () => {
    const mock = createStrictMockLimCore();
    g.__lim_core = mock.core;
    const root = mock.core.engine.createViewport(0, { width: 400, height: 600 }, 1.0);

    const timeline: string[] = [];
    const capCallsByNode = new Map<NodeHandle, number[]>();
    const dragRegCalls: string[] = [];
    const dragAxisCalls: Array<{ readonly node: NodeHandle; readonly axis: DragAxis }> = [];
    const obsCalls: number[] = [];

    const reg = new InteractionRegistry();
    const showA = signal(true);
    const activeC = signal(false);

    let nodeAHandle: NodeHandle | null = null;
    let nodeBHandle: NodeHandle | null = null;
    let nodeCHandle: NodeHandle | null = null;

    // Standalone nodes for capability coalescing (D) and stale capture cancellation (E).
    const nodeD = mock.core.engine.createNode(0, {}, {});
    const nodeE = mock.core.engine.createNode(0, {}, {});
    mock.core.engine.appendChild(root, nodeD);
    mock.core.engine.appendChild(root, nodeE);

    const labelOf = (handle: NodeHandle): string => {
      if (handle === nodeAHandle) return 'A';
      if (handle === nodeBHandle) return 'B';
      if (handle === nodeCHandle) return 'C';
      if (handle === nodeD) return 'D';
      if (handle === nodeE) return 'E';
      return mock.core.engine.nodeKey(handle);
    };

    const disposeInitialD = reg.registerScoped(nodeD, {
      onDrag: () => {},
      dragAxis: 'horizontal',
    });
    const disposeInitialObs = reg.observePointer(() => {}, { contact: true });

    const lostPressDetails: Array<PressDetail | null | undefined> = [];
    const lostHoverStates: boolean[] = [];
    const disposeE = reg.registerScoped(nodeE, {
      onPressChange: (down, detail) => {
        if (!down) {
          lostPressDetails.push(detail);
          timeline.push('phase4:pressTargetLost');
        }
      },
      onHoverChange: (hovered) => {
        if (!hovered) {
          lostHoverStates.push(hovered);
          timeline.push('phase4:hoverTargetLost');
        }
      },
    });

    // Establish active press + hover capture on nodeE before the click event.
    reg.dispatchPress([nodeE], true, 7);
    reg.dispatchHover([nodeE]);

    let recording = false;
    g.__lim_host_io = {
      setNodeCapabilities(node, bits) {
        if (!recording) return;
        const list = capCallsByNode.get(node) ?? [];
        list.push(bits);
        capCallsByNode.set(node, list);
        timeline.push(`phase2:cap:${labelOf(node)}:${bits}`);
      },
      clearNodeCapabilities(node) {
        if (!recording) return;
        const list = capCallsByNode.get(node) ?? [];
        list.push(0);
        capCallsByNode.set(node, list);
        timeline.push(`phase2:cap:${labelOf(node)}:0`);
      },
      registerDragTarget(node) {
        if (!recording) return;
        dragRegCalls.push(`reg:${labelOf(node)}`);
        timeline.push(`phase2:dragReg:${labelOf(node)}`);
      },
      unregisterDragTarget(node) {
        if (!recording) return;
        dragRegCalls.push(`unreg:${labelOf(node)}`);
        timeline.push(`phase2:dragUnreg:${labelOf(node)}`);
      },
      setNodeDragAxis(node, axis) {
        if (!recording) return;
        dragAxisCalls.push({ node, axis });
        timeline.push(`phase2:dragAxis:${labelOf(node)}:${axis}`);
      },
      setPointerObservation(maskBits) {
        if (!recording) return;
        obsCalls.push(maskBits);
        timeline.push(`phase2:obs:${maskBits}`);
      },
    };

    const dynamicCAttach = (handle: NodeHandle) => {
      timeline.push('phase3:attachDynamicC');
      return reg.registerScoped(handle, {
        onClick: () => {},
      });
    };

    const app = mountLimApp(
      (_s) =>
        Fragment(
          Show({
            when: showA,
            fallback: () =>
              LimNode({
                attach: (h) => {
                  nodeBHandle = h;
                  timeline.push('phase1:mountB');
                  return reg.registerScoped(h, { onClick: () => {} });
                },
                visual: fixed(makeVisual({ hit: HitMode.Auto })),
              }),
            children: (aScope) => {
              const slotA = createSlot(aScope, SlotKind.Scalar, 1);
              const picA = createPicture(
                aScope,
                () => [1] as const,
                () => [
                  {
                    op: PictureCmdOp.DrawRect,
                    rect: [0, 0, 10, 10],
                    paint: { color: [1, 1, 1, 1] },
                  },
                ],
              );
              const interA = useInteractive(aScope, reg, {
                onClick: () => {
                  timeline.push('phase1:clickHandlerStart');
                  // 1. Multiple mutations to nodeD in one event must coalesce to 1 cap + 1 axis + 0 drag churn!
                  disposeInitialD();
                  reg.register(nodeD, {
                    onClick: () => {},
                    onDrag: () => {},
                    dragAxis: 'horizontal',
                  });
                  reg.register(nodeD, {
                    onClick: () => {},
                    onHoverChange: () => {},
                    onDrag: () => {},
                    dragAxis: 'vertical',
                  });
                  // 2. Replace passive observer -> single observation mask sync!
                  disposeInitialObs();
                  reg.observePointer(() => {}, { hover: true });
                  // 3. Remove captured nodeE directly from engine to verify Phase 4 stale capture cancellation!
                  mock.core.engine.removeNode(nodeE);
                  // 4. Trigger reactive Show unmount (A) + mount (B) + visual & reactiveAttach update (C)!
                  showA(false);
                  activeC(true);
                  timeline.push('phase1:clickHandlerEnd');
                },
                trackPress: false,
                trackHover: false,
              });
              return LimNode({
                attach: [
                  (h) => {
                    nodeAHandle = h;
                    return () => {
                      timeline.push('phase1:detachA');
                    };
                  },
                  interA.attach,
                ],
                visual: () => {
                  const pic = picA();
                  return makeVisual({
                    hit: HitMode.Auto,
                    layer: { opacity: slotA.handle },
                    ...(pic !== null ? { content: [pictureOp(pic)] } : {}),
                  });
                },
              });
            },
          }),
          LimNode({
            attach: reactiveAttach(() => [
              (h) => {
                nodeCHandle = h;
              },
              ...(activeC() ? [dynamicCAttach] : []),
            ]),
            visual: () =>
              makeVisual({
                hit: activeC() ? HitMode.Auto : HitMode.None,
              }),
          }),
        ),
      { viewport: 0, root },
    );

    flushPendingVisuals();
    expect(nodeAHandle).not.toBeNull();
    expect(nodeCHandle).not.toBeNull();

    // Hook mock core visual & disposal lifecycle to record exact ordering.
    mock.setOnSetVisualHook((handle) => {
      if (recording) {
        timeline.push(`phase3:setVisual:${labelOf(handle)}`);
      }
    });
    mock.setOnDestroyPictureHook(() => {
      if (recording) {
        timeline.push('phase5:destroyPicture');
      }
    });
    const origDestroySlot = mock.core.engine.destroySlot.bind(mock.core.engine);
    mock.core.engine.destroySlot = (slot) => {
      if (recording) {
        timeline.push('phase5:destroySlot');
      }
      origDestroySlot(slot);
    };

    recording = true;
    const bridge = reg.bridge();
    const clickNodeA = nodeAHandle!;
    expect(bridge.dispatchNodeClick([clickNodeA], null, clickNodeA)).toBe(true);
    recording = false;

    expect(nodeBHandle).not.toBeNull();

    // 1. Per-node capability coalescing: D updated 3x in one click -> ONLY 1 host capability call!
    // CLICK(1) | HOVER(16) | DRAG(32) = 49
    expect(capCallsByNode.get(nodeD)).toEqual([49]);
    // Drag target on D was unregistered then re-registered -> 0 redundant register/unregister churn!
    expect(dragRegCalls).toEqual([]);
    // Drag axis on D updated twice -> ONLY 1 final host call ('vertical')!
    expect(dragAxisCalls).toEqual([{ node: nodeD, axis: 'vertical' }]);
    // Observation mask updated twice -> ONLY 1 final host call (OBS_HOVER = 4)!
    expect(obsCalls).toEqual([4]);
    // Node A cleared once, Node B set once, Node C converged once after Phase 3 dynamic attach!
    expect(capCallsByNode.get(nodeAHandle!)).toEqual([0]);
    expect(capCallsByNode.get(nodeBHandle!)).toEqual([1]);
    expect(capCallsByNode.get(nodeCHandle!)).toEqual([1]);

    // 2. Stale capture on removed nodeE was cancelled with targetLost + hover false.
    expect(lostPressDetails.length).toBe(1);
    expect(lostPressDetails[0]?.reason).toBe('targetLost');
    expect(lostPressDetails[0]?.pointerId).toBe(7);
    expect(lostPressDetails[0]?.target).toBe(nodeE);
    expect(lostHoverStates).toEqual([false]);

    // 3. Verify STRICT 5-phase chronological ordering in `timeline`!
    const idx = (entry: string): number => timeline.indexOf(entry);
    const phase1End = Math.max(
      idx('phase1:clickHandlerEnd'),
      idx('phase1:detachA'),
      idx('phase1:mountB'),
    );
    const phase2Start = Math.min(
      idx('phase2:cap:D:49'),
      idx('phase2:cap:A:0'),
      idx('phase2:cap:B:1'),
      idx('phase2:dragAxis:D:vertical'),
      idx('phase2:obs:4'),
    );
    const phase2End = Math.max(
      idx('phase2:cap:D:49'),
      idx('phase2:cap:A:0'),
      idx('phase2:cap:B:1'),
      idx('phase2:dragAxis:D:vertical'),
      idx('phase2:obs:4'),
    );
    const phase3Visual = idx('phase3:setVisual:C');
    const phase3Attach = idx('phase3:attachDynamicC');
    const phase3ConvergeCapC = idx('phase2:cap:C:1');
    const phase4Press = idx('phase4:pressTargetLost');
    const phase4Hover = idx('phase4:hoverTargetLost');
    const phase5Pic = idx('phase5:destroyPicture');
    const phase5Slot = idx('phase5:destroySlot');

    expect(phase1End).toBeGreaterThanOrEqual(0);
    expect(phase2Start).toBeGreaterThan(phase1End);
    expect(phase3Visual).toBeGreaterThan(phase2End);
    expect(phase3Attach).toBeGreaterThan(phase3Visual);
    expect(phase3ConvergeCapC).toBeGreaterThan(phase3Attach);
    expect(phase4Press).toBeGreaterThan(phase3ConvergeCapC);
    expect(phase4Hover).toBeGreaterThan(phase3ConvergeCapC);
    expect(phase5Pic).toBeGreaterThan(Math.max(phase4Press, phase4Hover));
    expect(phase5Slot).toBeGreaterThan(phase5Pic);

    // 4. All old resources from unmounted branch A were reclaimed cleanly in the single tail flush.
    expect(mock.core.engine.slotCount()).toBe(0);
    expect(mock.livePictureCount()).toBe(0);

    disposeE();
    app.unmount();
    reg.clearAll();
    flushDeferredDisposals();
  });

  test('InteractionRegistry.bridge() handles reentrant dispatch and legacy batch+flushAll wrap without duplicate flush', () => {
    const mock = createStrictMockLimCore();
    g.__lim_core = mock.core;
    const root = mock.core.engine.createViewport(0, { width: 300, height: 200 }, 1.0);

    const timeline: string[] = [];
    const reg = new InteractionRegistry();
    const showOld = signal(true);
    const visualActive = signal(false);

    let triggerHandle: NodeHandle | null = null;
    let targetHandle: NodeHandle | null = null;
    let visualHandle: NodeHandle | null = null;

    g.__lim_host_io = {
      setNodeCapabilities(node, bits) {
        if (node === targetHandle) {
          timeline.push(`cap:target:${bits}`);
        }
      },
      clearNodeCapabilities(node) {
        if (node === targetHandle) {
          timeline.push('cap:target:0');
        }
      },
    };

    const app = mountLimApp(
      (_s) =>
        Fragment(
          Show({
            when: showOld,
            children: (oldScope) => {
              const oldSlot = createSlot(oldScope, SlotKind.Scalar, 42);
              return LimNode({
                attach: (h) => {
                  triggerHandle = h;
                  return reg.registerScoped(h, {
                    onClick: () => {
                      timeline.push('outer:click');
                      // Reentrant dispatch inside active transaction must NOT flush early!
                      bridge.dispatchNodeHover([targetHandle!]);
                      reg.register(targetHandle!, { onClick: () => {}, onHoverChange: () => {} });
                      showOld(false);
                      visualActive(true);
                    },
                  });
                },
                visual: () => makeVisual({ hit: HitMode.Auto, layer: { opacity: oldSlot.handle } }),
              });
            },
          }),
          LimNode({
            attach: (h) => {
              targetHandle = h;
              return reg.registerScoped(h, {
                onHoverChange: (hov) => {
                  if (hov) timeline.push('nested:hover');
                },
              });
            },
          }),
          LimNode({
            attach: (h) => {
              visualHandle = h;
            },
            visual: () => makeVisual({ hit: visualActive() ? HitMode.Auto : HitMode.None }),
          }),
        ),
      { viewport: 0, root },
    );

    flushPendingVisuals();
    timeline.length = 0;

    mock.setOnSetVisualHook((handle) => {
      if (handle === visualHandle) {
        timeline.push('visual:updated');
      }
    });
    const origDestroySlot = mock.core.engine.destroySlot.bind(mock.core.engine);
    let slotDestroyCount = 0;
    mock.core.engine.destroySlot = (slot) => {
      slotDestroyCount++;
      timeline.push('reclaim:destroySlot');
      origDestroySlot(slot);
    };

    // Legacy wrap calling batch() + flushAll() must still preserve exact 5-phase order with 1 disposal!
    const bridge = reg.bridge((fn) => {
      const res = batch(fn);
      flushAll();
      return res;
    });

    const clickTrigger = triggerHandle!;
    expect(bridge.dispatchNodeClick([clickTrigger], null, clickTrigger)).toBe(true);

    expect(slotDestroyCount).toBe(1);
    expect(mock.core.engine.slotCount()).toBe(0);
    expect(timeline).toEqual([
      'outer:click',
      'nested:hover',
      'cap:target:17',
      'visual:updated',
      'reclaim:destroySlot',
    ]);

    app.unmount();
    reg.clearAll();
    flushDeferredDisposals();
  });

  test('LimText forwards styled runs and placeholderRects reactively', () => {
    const mock = createStrictMockLimCore();
    g.__lim_core = mock.core;
    const root = mock.core.engine.createViewport(0, { width: 320, height: 240 }, 1.0);

    const seenSpecs: ParagraphSpec[] = [];
    const expectedPlaceholders: RectTuple[] = [
      [32, 4, 54, 26],
      [110, 4, 150, 44],
    ];
    g.__lim_text = {
      bindParagraph(_node, spec) {
        seenSpecs.push(spec);
        return {
          id: 7,
          picture: mock.core.skia.recordPicture([]) as unknown as ReactivePictureHandle,
          width: 200,
          height: 44,
        };
      },
      updateParagraph(_id, _node, spec) {
        seenSpecs.push(spec);
        return {
          picture: mock.core.skia.recordPicture([]) as unknown as ReactivePictureHandle,
          width: 220,
          height: 44,
        };
      },
      destroyParagraph() {},
      placeholderRects(id) {
        return id === 7 ? expectedPlaceholders : [];
      },
    };

    const runsSig = signal<readonly ParagraphRunSpec[]>([
      { kind: 'text', text: 'Hi ' },
      { kind: 'placeholder', width: 22, height: 22 },
      { kind: 'text', text: ' @bob', color: [0.1, 0.4, 0.9, 1], weight: 600, underline: true },
    ]);
    let handle: LimTextHandle | null = null;
    const app = mountLimApp(
      (s) =>
        LimText(s, {
          text: fixed(''),
          runs: runsSig,
          fontSize: fixed(15),
          color: fixed([0.1, 0.1, 0.1, 1] as Color4f),
          onParagraphReady: (ref) => {
            handle = ref;
          },
        }),
      { viewport: 0, root },
    );

    expect(seenSpecs.length).toBe(1);
    expect(seenSpecs[0]?.runs?.length).toBe(3);
    expect(handle).not.toBeNull();
    expect(handle!.placeholderRects()).toEqual(expectedPlaceholders);

    runsSig([
      { kind: 'text', text: 'Updated ' },
      { kind: 'placeholder', width: 40, height: 40 },
    ]);
    flushAll();
    expect(seenSpecs.length).toBe(2);
    expect(seenSpecs[1]?.runs?.length).toBe(2);

    app.unmount();
    flushDeferredDisposals();
  });
});
