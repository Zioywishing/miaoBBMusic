import { afterEach, describe, expect, test } from 'bun:test';
import { ClipScope, DrawOpKind, PictureCmdOp } from '@lim/ui-core';
import type {
  LimCoreGlobal,
  Matrix3,
  NativePictureCmd,
  NodeHandle,
  ShapeDrawOp,
  SlotHandle,
} from '@lim/ui-core';
import {
  createScope,
  flushAll,
  flushDeferredDisposals,
  mountLimApp,
  signal,
} from '@lim/signals-runtime';
import { createStrictMockLimCore } from '../../lim/bindings/js/signals-runtime/tests/mockLimCore';
import { createAppInteractions } from '../native/interactions';
import {
  EMPTY_TEXT_EDIT_EFFECTS,
  createTextInputController,
  hostTextInput,
  type LimTextInputGlobal,
  type TextDocumentConfig,
  type TextEditingSnapshot,
} from '../native/textInput';
import { DARK_PALETTE, LIGHT_PALETTE, color4f, type ThemePalette } from '../theme/tokens';
import { TextInput, type TextInputInstance } from './TextInput';

interface TestGlobals {
  __lim_core?: LimCoreGlobal | undefined;
  __lim_text_input?: LimTextInputGlobal | undefined;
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
}

function collectTree(core: LimCoreGlobal, node: NodeHandle): NodeHandle[] {
  const out: NodeHandle[] = [node];
  for (const child of core.engine.children(node)) {
    out.push(...collectTree(core, child));
  }
  return out;
}

afterEach(() => {
  g.__lim_text_input = undefined;
  g.__lim_core = undefined;
});

describe('createTextInputController', () => {
  test('delegates all methods to native __lim_text_input and destroys idempotently on Scope cleanup', () => {
    expect(hostTextInput()).toBeNull();

    const calls: string[] = [];
    const liveIds = new Set<number>();
    let nextId = 1;
    let snap: TextEditingSnapshot = {
      text: '',
      selectionBase: 0,
      selectionExtent: 0,
      affinity: 'downstream',
      composingStart: null,
      composingEnd: null,
      scrollX: 0,
      canUndo: false,
      canRedo: false,
      revision: 0,
    };

    const nativeMock: LimTextInputGlobal = {
      create(cfg?: TextDocumentConfig) {
        const id = nextId++;
        liveIds.add(id);
        calls.push(
          `create:${id}:${String(cfg?.multiline ?? false)}:${String(cfg?.maxUtf16Len ?? 'none')}`,
        );
        return id;
      },
      destroy(id) {
        if (!liveIds.delete(id)) throw new Error(`double destroy ${id}`);
        calls.push(`destroy:${id}`);
        return true;
      },
      value(id) {
        calls.push(`value:${id}`);
        return snap;
      },
      setText(id, text) {
        calls.push(`setText:${id}:${text}`);
        snap = {
          ...snap,
          text,
          selectionBase: text.length,
          selectionExtent: text.length,
          revision: snap.revision + 1,
        };
        return { ...EMPTY_TEXT_EDIT_EFFECTS, textChanged: true, selectionChanged: true };
      },
      setValue(id, text, base, extent, affinity = 'downstream', cStart = null, cEnd = null) {
        calls.push(`setValue:${id}:${text}:${base}:${extent}:${affinity}:${cStart}:${cEnd}`);
        snap = {
          ...snap,
          text,
          selectionBase: base,
          selectionExtent: extent,
          affinity,
          composingStart: cStart,
          composingEnd: cEnd,
          revision: snap.revision + 1,
        };
        return { ...EMPTY_TEXT_EDIT_EFFECTS, textChanged: true, selectionChanged: true };
      },
      applyImeValue(id, text, base, extent, affinity = 'downstream', cStart = null, cEnd = null) {
        calls.push(`applyImeValue:${id}:${text}:${base}:${extent}:${affinity}:${cStart}:${cEnd}`);
        snap = {
          ...snap,
          text,
          selectionBase: base,
          selectionExtent: extent,
          affinity,
          composingStart: cStart,
          composingEnd: cEnd,
          revision: snap.revision + 1,
        };
        return { ...EMPTY_TEXT_EDIT_EFFECTS, textChanged: true, composingChanged: true };
      },
      applyAction(id, action, payload) {
        calls.push(`applyAction:${id}:${action}:${JSON.stringify(payload ?? null)}`);
        return { ...EMPTY_TEXT_EDIT_EFFECTS, selectionChanged: true };
      },
      selectPosition(id, offset, affinity = 'downstream', extend = false) {
        calls.push(`selectPosition:${id}:${offset}:${affinity}:${extend}`);
        return { ...EMPTY_TEXT_EDIT_EFFECTS, selectionChanged: true };
      },
      selectWord(id, start, end) {
        calls.push(`selectWord:${id}:${start}:${end}`);
        return { ...EMPTY_TEXT_EDIT_EFFECTS, selectionChanged: true };
      },
      beginSelectionDrag(id, offset, affinity = 'downstream') {
        calls.push(`beginSelectionDrag:${id}:${offset}:${affinity}`);
        return { ...EMPTY_TEXT_EDIT_EFFECTS, selectionChanged: true };
      },
      beginWordSelectionDrag(id, start, end) {
        calls.push(`beginWordSelectionDrag:${id}:${start}:${end}`);
        return { ...EMPTY_TEXT_EDIT_EFFECTS, selectionChanged: true };
      },
      updateSelectionDrag(id, offset, affinity = 'downstream', ws = null, we = null) {
        calls.push(`updateSelectionDrag:${id}:${offset}:${affinity}:${ws}:${we}`);
        return { ...EMPTY_TEXT_EDIT_EFFECTS, selectionChanged: true };
      },
      endSelectionDrag(id) {
        calls.push(`endSelectionDrag:${id}`);
        return EMPTY_TEXT_EDIT_EFFECTS;
      },
      beginHandleDrag(id, handle) {
        calls.push(`beginHandleDrag:${id}:${handle}`);
        return EMPTY_TEXT_EDIT_EFFECTS;
      },
      updateHandleDrag(id, offset, affinity = 'downstream') {
        calls.push(`updateHandleDrag:${id}:${offset}:${affinity}`);
        return { ...EMPTY_TEXT_EDIT_EFFECTS, selectionChanged: true };
      },
      endHandleDrag(id) {
        calls.push(`endHandleDrag:${id}`);
        return EMPTY_TEXT_EDIT_EFFECTS;
      },
      clampViewportScroll(id, vpW, contentW, caretX, caretW) {
        calls.push(`clampViewportScroll:${id}:${vpW}:${contentW}:${caretX}:${caretW}`);
        snap = { ...snap, scrollX: 42 };
        return { changed: true, scrollX: 42 };
      },
      panViewportScroll(id, dx, vpW, contentW) {
        calls.push(`panViewportScroll:${id}:${dx}:${vpW}:${contentW}`);
        snap = { ...snap, scrollX: 52 };
        return { changed: true, scrollX: 52 };
      },
      autoScrollVelocity(localX, vpW) {
        calls.push(`autoScrollVelocity:${localX}:${vpW}`);
        return 180;
      },
      stepAutoScroll(id, dt, vel, vpW, contentW) {
        calls.push(`stepAutoScroll:${id}:${dt}:${vel}:${vpW}:${contentW}`);
        snap = { ...snap, scrollX: 60 };
        return { changed: true, scrollX: 60 };
      },
    };

    g.__lim_text_input = nativeMock;
    expect(hostTextInput()).toBe(nativeMock);

    const scope = createScope();
    const ctrl = createTextInputController(scope, { multiline: false, maxUtf16Len: 32 });
    expect(ctrl.id).toBe(1);

    ctrl.setText('hello');
    expect(ctrl.value().text).toBe('hello');
    ctrl.setValue('hi', 0, 2, 'upstream', 0, 2);
    ctrl.applyImeValue('ni', 2, 2, 'downstream', 0, 2);
    ctrl.applyAction('moveLeft', { select: true });
    ctrl.selectPosition(1, 'upstream', false);
    ctrl.selectWord(0, 2);
    ctrl.beginSelectionDrag(0, 'downstream');
    ctrl.updateSelectionDrag(2, 'downstream', 0, 2);
    ctrl.endSelectionDrag();
    ctrl.beginWordSelectionDrag(0, 2);
    ctrl.endSelectionDrag();
    ctrl.beginHandleDrag('start');
    ctrl.updateHandleDrag(1, 'upstream');
    ctrl.endHandleDrag();
    expect(ctrl.clampViewportScroll(100, 300, 180, 1.5)).toEqual({ changed: true, scrollX: 42 });
    expect(ctrl.panViewportScroll(10, 100, 300)).toEqual({ changed: true, scrollX: 52 });
    expect(ctrl.autoScrollVelocity(95, 100)).toBe(180);
    expect(ctrl.stepAutoScroll(0.05, 180, 100, 300)).toEqual({ changed: true, scrollX: 60 });
    expect(ctrl.value().scrollX).toBe(60);

    // Idempotent destroy + scope cleanup must call native destroy exactly once.
    ctrl.destroy();
    ctrl.destroy();
    expect(ctrl.id).toBeNull();
    // Post-destroy calls return cached snapshot / safe no-op effects.
    expect(ctrl.value().scrollX).toBe(60);
    expect(ctrl.setText('ignored')).toEqual(EMPTY_TEXT_EDIT_EFFECTS);
    expect(ctrl.applyAction('selectAll')).toEqual(EMPTY_TEXT_EDIT_EFFECTS);
    expect(ctrl.clampViewportScroll(100, 200, 150, 1)).toEqual({ changed: false, scrollX: 60 });
    scope.dispose();

    expect(liveIds.size).toBe(0);
    expect(calls.filter((c) => c.startsWith('destroy:'))).toEqual(['destroy:1']);
  });

  test('pure-JS fallback enforces UTF-16 surrogate safety, IME composing, single-line & maxUtf16Len', () => {
    const scope = createScope();
    const ctrl = createTextInputController(scope, { multiline: false, maxUtf16Len: 6 });
    expect(ctrl.id).toBeNull();

    // 1. IME composing with emoji surrogate pair ("你好🌱ni" = 1+1+2+1+1 = 6 UTF-16 units)
    const imeFx = ctrl.applyImeValue('你好🌱ni', 6, 6, 'downstream', 4, 6);
    expect(imeFx.textChanged).toBe(true);
    expect(imeFx.composingChanged).toBe(true);
    expect(imeFx.syncToIme).toBe(false); // Zero echo loop!
    expect(ctrl.value().composingStart).toBe(4);
    expect(ctrl.value().composingEnd).toBe(6);

    // 2. Surrogate-splitting offset (3 lands inside '🌱' at 2..4) must be rejected cleanly
    expect(() => ctrl.applyImeValue('你好🌱', 3, 3, 'downstream', null, null)).toThrow(
      /invalid UTF-16 offset/i,
    );
    expect(() => ctrl.setValue('你好🌱', 0, 4, 'downstream', 3, 4)).toThrow(
      /invalid UTF-16 range/i,
    );
    expect(ctrl.value().text).toBe('你好🌱ni');

    // 3. Single-line newline sanitization remaps directional selection & sets syncToIme: true
    const nlFx = ctrl.applyImeValue('你\n好🌱', 5, 2, 'downstream', null, null);
    expect(nlFx.syncToIme).toBe(true);
    expect(ctrl.value().text).toBe('你好🌱');
    expect(ctrl.value().selectionBase).toBe(4);
    expect(ctrl.value().selectionExtent).toBe(1);

    // 4. Truncation at maxUtf16Len=6 never splits a 2-unit emoji surrogate pair
    const truncFx = ctrl.applyImeValue('abcde🌱', 7, 7, 'downstream', null, null);
    expect(truncFx.syncToIme).toBe(true);
    expect(ctrl.value().text).toBe('abcde');
    expect(ctrl.value().selectionExtent).toBe(5);

    // 5. Surrogate-safe caret movement & deletion
    ctrl.setText('a🌱b');
    expect(ctrl.value().selectionExtent).toBe(4);
    ctrl.applyAction('moveLeft');
    expect(ctrl.value().selectionExtent).toBe(3); // right after '🌱'
    ctrl.applyAction('moveLeft');
    expect(ctrl.value().selectionExtent).toBe(1); // skips whole surrogate pair!
    ctrl.applyAction('moveRight', { select: true });
    expect(ctrl.value().selectionBase).toBe(1);
    expect(ctrl.value().selectionExtent).toBe(3);
    expect(ctrl.applyAction('copy').clipboardWrite).toBe('🌱');
    ctrl.applyAction('deleteBackward');
    expect(ctrl.value().text).toBe('ab');
    expect(ctrl.value().selectionExtent).toBe(1);

    scope.dispose();
  });

  test('pure-JS fallback supports undo/redo, selection/handle drags, readOnly, obscure, multiline, and viewport scroll', () => {
    const scope = createScope();

    // 1. Undo/redo collapsing composing session + multiline line navigation
    const ml = createTextInputController(scope, { multiline: true, maxUndoSteps: 8 });
    ml.applyAction('insertText', 'hello');
    ml.applyImeValue('hello ni', 8, 8, 'downstream', 6, 8);
    ml.applyImeValue('hello 你', 7, 7, 'downstream', null, null);
    ml.applyAction('insertText', '\nworld');
    expect(ml.value().text).toBe('hello 你\nworld');
    expect(ml.value().canUndo).toBe(true);

    // Line navigation on line 2
    ml.applyAction('moveLineStart');
    expect(ml.value().selectionExtent).toBe(8);
    ml.applyAction('moveLineEnd', true);
    expect(ml.value().selectionBase).toBe(8);
    expect(ml.value().selectionExtent).toBe(13);

    // Edge case: lineStart at offset 0 when text begins with '\n'
    const nlFirst = createTextInputController(scope, { multiline: true });
    nlFirst.setValue('\nab', 0, 0);
    nlFirst.applyAction('moveLineStart');
    expect(nlFirst.value().selectionExtent).toBe(0);

    // Undo / redo round-trip
    ml.applyAction('undo');
    expect(ml.value().text).toBe('hello 你');
    ml.applyAction('undo');
    expect(ml.value().text).toBe('hello');
    expect(ml.value().canRedo).toBe(true);
    ml.applyAction('redo');
    expect(ml.value().text).toBe('hello 你');

    // 2. Selection drag + word drag + handle drag crossover normalization
    const sel = createTextInputController(scope);
    sel.setText('hello world test');
    sel.beginSelectionDrag(6);
    sel.updateSelectionDrag(11);
    sel.endSelectionDrag();
    expect(sel.applyAction('copy').clipboardWrite).toBe('world');

    sel.beginWordSelectionDrag(6, 11);
    sel.updateSelectionDrag(2);
    sel.endSelectionDrag();
    expect(sel.value().selectionBase).toBe(11);
    expect(sel.value().selectionExtent).toBe(0);

    sel.selectWord(6, 11);
    sel.beginHandleDrag('start'); // fixedAnchor = 11
    sel.updateHandleDrag(16); // crossover past 11!
    expect(sel.value().selectionBase).toBe(11);
    expect(sel.value().selectionExtent).toBe(16);
    sel.beginHandleDrag('end'); // fixedAnchor = 11
    sel.updateHandleDrag(0); // reversed crossover!
    expect(sel.value().selectionBase).toBe(11);
    expect(sel.value().selectionExtent).toBe(0);
    sel.endHandleDrag(); // normalizes base <= extent
    expect(sel.value().selectionBase).toBe(0);
    expect(sel.value().selectionExtent).toBe(11);

    // 3. Read-only & obscure constraints
    const ro = createTextInputController(scope, { readOnly: true });
    ro.setText('secret');
    expect(ro.applyAction('selectAll').syncToIme).toBe(false);
    expect(ro.applyAction('copy').clipboardWrite).toBe('secret');
    expect(() => ro.applyAction('insertText', 'x')).toThrow(/read-only/i);
    expect(() => ro.applyImeValue('x', 1, 1)).toThrow(/read-only/i);

    const pwd = createTextInputController(scope, { obscure: true });
    pwd.setText('pass123');
    pwd.applyAction('selectAll');
    expect(pwd.applyAction('copy').clipboardWrite).toBeNull();
    expect(pwd.applyAction('cut').clipboardWrite).toBeNull();
    expect(pwd.value().text).toBe('pass123');

    // 4. Horizontal viewport scroll
    const sc = createTextInputController(scope);
    const c1 = sc.clampViewportScroll(100, 300, 150, 2);
    expect(c1.changed).toBe(true);
    expect(c1.scrollX).toBeCloseTo(56, 3); // 152 - (100 - 4)
    const p1 = sc.panViewportScroll(30, 100, 300);
    expect(p1.changed).toBe(true);
    expect(p1.scrollX).toBeCloseTo(86, 3);
    expect(sc.panViewportScroll(500, 100, 300).scrollX).toBe(200);
    expect(sc.autoScrollVelocity(5, 100)).toBeLessThan(0);
    expect(sc.autoScrollVelocity(50, 100)).toBe(0);
    expect(sc.autoScrollVelocity(95, 100)).toBeGreaterThan(0);
    const stepped = sc.stepAutoScroll(0.1, -200, 100, 300);
    expect(stepped.changed).toBe(true);
    expect(stepped.scrollX).toBeCloseTo(180, 3);

    scope.dispose();
  });
});

describe('<TextInput>', () => {
  test('renders placeholder, handles input/clear/submit, and syncs external value without echo', () => {
    const { mock, root } = setupMockCore();
    const interactions = createAppInteractions();

    const valueSig = signal('');
    const paletteSig = signal<ThemePalette>(LIGHT_PALETTE);
    const reducedSig = signal(false);
    const changes: string[] = [];
    const submits: string[] = [];
    let clears = 0;
    let instance: TextInputInstance | null = null;

    const recordedTexts: string[] = [];
    mock.setOnRecordPictureHook((cmds: readonly NativePictureCmd[]) => {
      for (const cmd of cmds) {
        if (cmd.op === PictureCmdOp.DrawText) {
          recordedTexts.push(cmd.text);
        }
      }
    });

    const app = mountLimApp(
      (s) =>
        TextInput(s, {
          value: valueSig,
          onChange: (v) => {
            changes.push(v);
            valueSig(v);
          },
          onSubmit: (v) => submits.push(v),
          onClear: () => {
            clears++;
          },
          placeholder: '搜索视频、番剧或 UP 主',
          clearable: true,
          leadingIcon: 'search',
          width: 260,
          height: 40,
          palette: paletteSig,
          interactions: interactions.registry,
          reduced: reducedSig,
          onController: (h) => {
            instance = h;
          },
        }),
      { viewport: 0, root },
    );

    expect(instance).not.toBeNull();
    expect(recordedTexts).toContain('搜索视频、番剧或 UP 主');

    const rootContainer = mock.core.engine.children(root)[0]!;
    // Leading icon + clipped viewport (clear button hidden while empty)
    expect(mock.core.engine.children(rootContainer)).toHaveLength(2);
    const viewportNode = mock.core.engine.children(rootContainer)[1]!;
    expect(mock.getNodeVisual(viewportNode)?.clip).toBe(ClipScope.Children);

    // Type text via applyAction -> calls onChange, displays text, reveals clear button
    instance!.applyAction('insertText', '你好');
    flushAll();
    expect(valueSig()).toBe('你好');
    expect(changes).toEqual(['你好']);
    expect(recordedTexts).toContain('你好');
    expect(mock.core.engine.children(rootContainer)).toHaveLength(3);

    // Single-line Enter submits without inserting newline
    instance!.applyAction('insertText', '\n');
    flushAll();
    expect(submits).toEqual(['你好']);
    expect(valueSig()).toBe('你好');

    // Clicking trailing clear button clears text and triggers onChange('') + onClear()
    const clearBtnNode = mock.core.engine.children(rootContainer)[2]!;
    interactions.bridge.dispatchNodeClick(clearBtnNode);
    expect(valueSig()).toBe('');
    expect(changes).toEqual(['你好', '']);
    expect(clears).toBe(1);
    expect(mock.core.engine.children(rootContainer)).toHaveLength(2);

    // External value update syncs controller with ZERO echo back to onChange
    valueSig('外部同步');
    flushAll();
    expect(instance!.snapshot().text).toBe('外部同步');
    expect(changes).toEqual(['你好', '']);

    app.unmount();
    flushDeferredDisposals();
    assertZeroLeaks(mock);
  });

  test('renders selection highlight without reflow, 1.5dp IME composing underline, and slot-driven caret blink + reducedMotion', () => {
    const { mock, root } = setupMockCore();
    const interactions = createAppInteractions();

    const valueSig = signal('你好世界');
    const paletteSig = signal<ThemePalette>(DARK_PALETTE);
    const reducedSig = signal(false);
    let focusCount = 0;
    let blurCount = 0;
    let instance: TextInputInstance | null = null;

    const app = mountLimApp(
      (s) =>
        TextInput(s, {
          value: valueSig,
          onChange: (v) => valueSig(v),
          onFocus: () => {
            focusCount++;
          },
          onBlur: () => {
            blurCount++;
          },
          width: 220,
          height: 40,
          palette: paletteSig,
          interactions: interactions.registry,
          reduced: reducedSig,
          onController: (h) => {
            instance = h;
          },
        }),
      { viewport: 0, root },
    );

    const container = mock.core.engine.children(root)[0]!;
    const viewport = mock.core.engine.children(container)[0]!;
    // Children inside viewport: [0]=selectionLayer, [1]=actualTextWrapper, [2]=composingLayer, [3]=caretLayer
    const getLayers = () => {
      const children = mock.core.engine.children(viewport);
      return {
        selectionLayer: children[0]!,
        composingLayer: children[children.length - 2]!,
        caretLayer: children[children.length - 1]!,
      };
    };

    const { selectionLayer, composingLayer, caretLayer } = getLayers();
    const caretOpacitySlot = mock.getNodeVisual(caretLayer)?.layer?.opacity as SlotHandle<'scalar'>;
    expect(caretOpacitySlot).toBeDefined();

    // Unfocused: caret opacity slot = 0, border strokeWidth = 1
    expect(mock.core.engine.getSlot(caretOpacitySlot)).toBe(0);
    const unfocusedBorder = mock.getNodeVisual(container)?.underlay?.[1] as ShapeDrawOp | undefined;
    expect(unfocusedBorder?.paint).toMatchObject({ style: 'Stroke', strokeWidth: 1 });

    // Click container -> focuses input, border highlights to 1.5dp, caret opacity slot = 1
    interactions.bridge.dispatchNodeClick(container);
    expect(focusCount).toBe(1);
    expect(mock.core.engine.getSlot(caretOpacitySlot)).toBe(1);
    const focusedBorder = mock.getNodeVisual(container)?.underlay?.[1] as ShapeDrawOp | undefined;
    expect(focusedBorder?.paint).toMatchObject({
      style: 'Stroke',
      strokeWidth: 1.5,
      color: color4f(DARK_PALETTE.accent),
    });
    const caretOp = mock.getNodeVisual(caretLayer)?.content?.[0] as ShapeDrawOp | undefined;
    expect(caretOp?.op).toBe(DrawOpKind.Shape);
    expect(caretOp?.geometry).toMatchObject({
      kind: 'Rect',
      rect: expect.objectContaining({ width: 1.5 }),
    });

    // Record style call counts to verify zero reflow during blink, selection, and composing
    const selStyleBefore = mock.setStyleCalls.get(selectionLayer)?.length ?? 0;
    const compStyleBefore = mock.setStyleCalls.get(composingLayer)?.length ?? 0;
    const caretStyleBefore = mock.setStyleCalls.get(caretLayer)?.length ?? 0;

    // Blink toggle via setCaretVisible updates ONLY slot (zero reflow)
    instance!.setCaretVisible(false);
    expect(mock.core.engine.getSlot(caretOpacitySlot)).toBe(0);
    instance!.setCaretVisible(true);
    expect(mock.core.engine.getSlot(caretOpacitySlot)).toBe(1);

    // reducedMotion keeps caret steadily visible even when setCaretVisible(false) is called
    reducedSig(true);
    flushAll();
    instance!.setCaretVisible(false);
    expect(mock.core.engine.getSlot(caretOpacitySlot)).toBe(1);
    reducedSig(false);
    flushAll();
    expect(mock.core.engine.getSlot(caretOpacitySlot)).toBe(0);
    instance!.setCaretVisible(true);
    expect(mock.core.engine.getSlot(caretOpacitySlot)).toBe(1);

    // Selection highlight layer draws semi-transparent rect below text and hides caret
    instance!.applyAction('selectAll');
    flushAll();
    const selOps = mock.getNodeVisual(selectionLayer)?.content;
    expect(selOps).toHaveLength(1);
    expect(selOps?.[0]?.op).toBe(DrawOpKind.Shape);
    expect(mock.core.engine.getSlot(caretOpacitySlot)).toBe(0);

    // Collapse selection -> removes selection rect and restores caret
    instance!.applyAction('collapseSelection', { toEnd: true });
    flushAll();
    expect(mock.getNodeVisual(selectionLayer)?.content).toBeUndefined();
    expect(mock.core.engine.getSlot(caretOpacitySlot)).toBe(1);

    // IME composing draws 1.5dp underline directly beneath composing range
    instance!.applyIme('你好世界ni', 6, 6, 4, 6);
    flushAll();
    const compOps = mock.getNodeVisual(composingLayer)?.content;
    expect(compOps).toHaveLength(1);
    expect((compOps?.[0] as ShapeDrawOp | undefined)?.geometry).toMatchObject({
      kind: 'Rect',
      rect: expect.objectContaining({ height: 1.5 }),
    });

    // Committing IME composition clears composing underline
    instance!.applyIme('你好世界你', 5, 5, null, null);
    flushAll();
    expect(valueSig()).toBe('你好世界你');
    expect(mock.getNodeVisual(composingLayer)?.content).toBeUndefined();

    // Zero style updates (zero reflow) on selection, composing, and caret layers
    expect(mock.setStyleCalls.get(selectionLayer)?.length ?? 0).toBe(selStyleBefore);
    expect(mock.setStyleCalls.get(composingLayer)?.length ?? 0).toBe(compStyleBefore);
    expect(mock.setStyleCalls.get(caretLayer)?.length ?? 0).toBe(caretStyleBefore);

    // Blur hides caret and calls onBlur
    instance!.blur();
    flushAll();
    expect(blurCount).toBe(1);
    expect(mock.core.engine.getSlot(caretOpacitySlot)).toBe(0);

    app.unmount();
    flushDeferredDisposals();
    assertZeroLeaks(mock);
  });

  test('supports readOnly, disabled, obscure masking, variants, multiline newlines, horizontal scroll slot, and native cleanup', () => {
    const { mock, root } = setupMockCore();
    const interactions = createAppInteractions();

    // 1. readOnly + disabled + obscure + variants
    const valueSig = signal('ab🌱');
    const roSig = signal(true);
    const disabledSig = signal(false);
    const focusedSig = signal(true);
    const paletteSig = signal<ThemePalette>(LIGHT_PALETTE);
    const reducedSig = signal(false);
    const changes: string[] = [];
    let instance: TextInputInstance | null = null;

    const recordedTexts: string[] = [];
    mock.setOnRecordPictureHook((cmds: readonly NativePictureCmd[]) => {
      for (const cmd of cmds) {
        if (cmd.op === PictureCmdOp.DrawText) {
          recordedTexts.push(cmd.text);
        }
      }
    });

    const app = mountLimApp(
      (s) =>
        TextInput(s, {
          value: valueSig,
          onChange: (v) => {
            changes.push(v);
            valueSig(v);
          },
          focused: focusedSig,
          readOnly: roSig,
          disabled: disabledSig,
          obscure: true,
          clearable: true,
          variant: 'outlined',
          width: 140,
          palette: paletteSig,
          interactions: interactions.registry,
          reduced: reducedSig,
          onController: (h) => {
            instance = h;
          },
        }),
      { viewport: 0, root },
    );

    const container = mock.core.engine.children(root)[0]!;
    // Outlined uses palette.surface fill + border
    expect(
      (mock.getNodeVisual(container)?.underlay?.[0] as ShapeDrawOp | undefined)?.paint,
    ).toEqual({ color: color4f(LIGHT_PALETTE.surface), antiAlias: true });

    // Obscure masks 3 Unicode scalars ('a', 'b', '🌱') into 3 bullets ('•••')
    expect(recordedTexts).toContain('•••');

    // readOnly blocks mutations, hides clear button, hides caret, permits selection
    expect(mock.core.engine.children(container)).toHaveLength(1); // no clear button
    expect(instance!.applyAction('insertText', 'z')).toEqual(EMPTY_TEXT_EDIT_EFFECTS);
    expect(instance!.applyIme('hacked', 6, 6, null, null)).toEqual(EMPTY_TEXT_EDIT_EFFECTS);
    expect(valueSig()).toBe('ab🌱');
    expect(changes).toEqual([]);
    instance!.applyAction('selectAll');
    expect(instance!.snapshot().selectionExtent).toBe(4);
    expect(instance!.applyAction('copy').clipboardWrite).toBeNull(); // obscure blocks clipboard

    const allNodes = collectTree(mock.core, container);
    const caretNode = allNodes.find((n) => mock.getNodeVisual(n)?.layer?.opacity !== undefined)!;
    const caretSlot = mock.getNodeVisual(caretNode)?.layer?.opacity as SlotHandle<'scalar'>;
    expect(mock.core.engine.getSlot(caretSlot)).toBe(0);

    // Toggle readOnly -> false dynamically allows editing & shows clear button + caret
    roSig(false);
    flushAll();
    instance!.applyAction('collapseSelection', { toEnd: true });
    flushAll();
    expect(mock.core.engine.children(container)).toHaveLength(2); // viewport + clear button
    expect(mock.core.engine.getSlot(caretSlot)).toBe(1);

    // Insert long string to trigger horizontal scrollMatrixSlot negative translation
    instance!.applyAction('insertText', '0123456789abcdefghijklmnopqrstuvwxyz');
    flushAll();
    expect(instance!.snapshot().scrollX).toBeGreaterThan(0);
    const scrollSlot = mock.getNodeVisual(caretNode)?.transform as SlotHandle<'matrix'>;
    const mat = mock.core.engine.getSlot(scrollSlot) as Matrix3;
    expect(mat[2]).toBeLessThan(0); // negative X translation matching -scrollX

    // Disabled dims opacity, hides clear button, hides caret, blocks edits
    disabledSig(true);
    flushAll();
    expect(mock.getNodeVisual(container)?.layer?.opacity).toBeLessThan(1);
    expect(mock.core.engine.children(container)).toHaveLength(1);
    expect(mock.core.engine.getSlot(caretSlot)).toBe(0);
    const beforeDisabled = valueSig();
    expect(instance!.applyAction('deleteBackward')).toEqual(EMPTY_TEXT_EDIT_EFFECTS);
    expect(valueSig()).toBe(beforeDisabled);

    app.unmount();
    flushDeferredDisposals();
    assertZeroLeaks(mock);

    // 2. Ghost variant has zero underlay fill/border, and multiline inserts '\n' without onSubmit
    const ghostVal = signal('line1');
    let ghostSubmits = 0;
    let ghostInst: TextInputInstance | null = null;
    const ghostApp = mountLimApp(
      (s) =>
        TextInput(s, {
          value: ghostVal,
          onChange: (v) => ghostVal(v),
          onSubmit: () => {
            ghostSubmits++;
          },
          multiline: true,
          variant: 'ghost',
          palette: paletteSig,
          interactions: interactions.registry,
          reduced: reducedSig,
          onController: (h) => {
            ghostInst = h;
          },
        }),
      { viewport: 0, root },
    );

    const ghostContainer = mock.core.engine.children(root)[0]!;
    expect(mock.getNodeVisual(ghostContainer)?.underlay).toBeUndefined();
    ghostInst!.applyAction('insertText', '\nline2');
    flushAll();
    expect(ghostVal()).toBe('line1\nline2');
    expect(ghostSubmits).toBe(0);

    ghostApp.unmount();
    flushDeferredDisposals();
    assertZeroLeaks(mock);

    // 3. Mounting <TextInput> with native __lim_text_input active destroys native controller on Scope unmount
    const liveNativeIds = new Set<number>();
    let nativeNextId = 10;
    let nativeSnap: TextEditingSnapshot = {
      text: '',
      selectionBase: 0,
      selectionExtent: 0,
      affinity: 'downstream',
      composingStart: null,
      composingEnd: null,
      scrollX: 0,
      canUndo: false,
      canRedo: false,
      revision: 0,
    };
    g.__lim_text_input = {
      create() {
        const id = nativeNextId++;
        liveNativeIds.add(id);
        return id;
      },
      destroy(id) {
        return liveNativeIds.delete(id);
      },
      value() {
        return nativeSnap;
      },
      setText(_id, text) {
        nativeSnap = {
          ...nativeSnap,
          text,
          selectionBase: text.length,
          selectionExtent: text.length,
          revision: nativeSnap.revision + 1,
        };
        return { ...EMPTY_TEXT_EDIT_EFFECTS, textChanged: true, selectionChanged: true };
      },
      setValue() {
        return EMPTY_TEXT_EDIT_EFFECTS;
      },
      applyImeValue() {
        return EMPTY_TEXT_EDIT_EFFECTS;
      },
      applyAction() {
        return EMPTY_TEXT_EDIT_EFFECTS;
      },
      selectPosition() {
        return EMPTY_TEXT_EDIT_EFFECTS;
      },
      selectWord() {
        return EMPTY_TEXT_EDIT_EFFECTS;
      },
      beginSelectionDrag() {
        return EMPTY_TEXT_EDIT_EFFECTS;
      },
      beginWordSelectionDrag() {
        return EMPTY_TEXT_EDIT_EFFECTS;
      },
      updateSelectionDrag() {
        return EMPTY_TEXT_EDIT_EFFECTS;
      },
      endSelectionDrag() {
        return EMPTY_TEXT_EDIT_EFFECTS;
      },
      beginHandleDrag() {
        return EMPTY_TEXT_EDIT_EFFECTS;
      },
      updateHandleDrag() {
        return EMPTY_TEXT_EDIT_EFFECTS;
      },
      endHandleDrag() {
        return EMPTY_TEXT_EDIT_EFFECTS;
      },
      clampViewportScroll() {
        return { changed: false, scrollX: 0 };
      },
      panViewportScroll() {
        return { changed: false, scrollX: 0 };
      },
      autoScrollVelocity() {
        return 0;
      },
      stepAutoScroll() {
        return { changed: false, scrollX: 0 };
      },
    };

    const nativeVal = signal('init');
    let nativeInst: TextInputInstance | null = null;
    const nativeApp = mountLimApp(
      (s) =>
        TextInput(s, {
          value: nativeVal,
          onChange: (v) => nativeVal(v),
          clearable: true,
          leadingIcon: 'search',
          palette: paletteSig,
          interactions: interactions.registry,
          reduced: reducedSig,
          onController: (h) => {
            nativeInst = h;
          },
        }),
      { viewport: 0, root },
    );

    expect(nativeInst!.controller.id).toBe(10);
    expect(liveNativeIds.size).toBe(1);
    nativeApp.unmount();
    flushDeferredDisposals();
    expect(nativeInst!.controller.id).toBeNull();
    expect(liveNativeIds.size).toBe(0);
    assertZeroLeaks(mock);
  });
});
