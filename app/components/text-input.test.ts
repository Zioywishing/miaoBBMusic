import { afterEach, describe, expect, test } from 'bun:test';
import { ClipScope, DrawOpKind, NodeShapeKind, PictureCmdOp, taffy } from '@lim/ui-core';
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
  fixed,
  flushAll,
  flushDeferredDisposals,
  mountLimApp,
  signal,
} from '@lim/signals-runtime';
import {
  TextAffinity as WidgetTextAffinity,
  type LimTextGlobal,
  type PointerDetail,
} from '@lim/signals-widgets';
import { createStrictMockLimCore } from '../../lim/bindings/js/signals-runtime/tests/mockLimCore';
import type { DiscussionProjection } from '../contracts/discussion';
import {
  eraseActiveCommentComposerEmote,
  insertActiveCommentComposerEmote,
  openCommentComposer,
} from '../features/discussion/CommentComposer';
import { createAppInteractions } from '../native/interactions';
import { observedLayoutCount } from '../native/layoutMeasure';
import { createDiscussionStore } from '../stores/discussion';
import { createTsOverlayStore } from '../stores/overlay';
import {
  EMPTY_TEXT_EDIT_EFFECTS,
  clearTextInputHostListeners,
  createTextInputController,
  detachActiveHostTextInput,
  dispatchTextInputHostEvent,
  hostTextInput,
  registerTextInputHostListener,
  usesNativeEditor,
  type LimTextInputGlobal,
  type TextDocumentConfig,
  type TextEditingSnapshot,
  type TextInputHostFocusOptions,
} from '../native/textInput';
import { DARK_PALETTE, LIGHT_PALETTE, color4f, type ThemePalette } from '../theme/tokens';
import {
  TextInput,
  hexToArgbInt,
  type TextInputChangeSource,
  type TextInputInstance,
} from './TextInput';

interface TestGlobals {
  __lim_core?: LimCoreGlobal | undefined;
  __lim_text?: LimTextGlobal | undefined;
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

function installParagraphGeometry(
  mock: ReturnType<typeof createStrictMockLimCore>,
  recorded: string[] = [],
) {
  let width = 0;
  const render = (text: string) => {
    recorded.push(text);
    width = text.length > 24 ? 672 : 56;
    return {
      width,
      height: 20,
      picture: mock.core.skia.recordPicture([]) as unknown as ReturnType<
        LimTextGlobal['bindParagraph']
      >['picture'],
    };
  };
  g.__lim_text = {
    bindParagraph(_node, spec) {
      return { id: 1, ...render(spec.text) };
    },
    updateParagraph(_id, _node, spec) {
      return render(spec.text);
    },
    destroyParagraph() {},
    measureMetrics() {
      return {
        width,
        height: 20,
        maxIntrinsicWidth: width,
        minIntrinsicWidth: 10,
        alphabeticBaseline: 16,
        lineCount: 1,
      };
    },
    selectionRects() {
      return [[8, 0, 52, 20]];
    },
    caretRect() {
      return [width, 0, width + 1, 20];
    },
  };
}

function collectTree(core: LimCoreGlobal, node: NodeHandle): NodeHandle[] {
  const out: NodeHandle[] = [node];
  for (const child of core.engine.children(node)) {
    out.push(...collectTree(core, child));
  }
  return out;
}

afterEach(() => {
  clearTextInputHostListeners();
  g.__lim_text = undefined;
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
            valueSig('');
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

    // Clicking trailing clear button invokes onClear() without duplicating onChange('')
    const clearBtnNode = mock.core.engine.children(rootContainer)[2]!;
    interactions.bridge.dispatchNodeClick(clearBtnNode);
    expect(valueSig()).toBe('');
    expect(changes).toEqual(['你好']);
    expect(clears).toBe(1);
    expect(mock.core.engine.children(rootContainer)).toHaveLength(2);

    // External value update syncs controller with ZERO echo back to onChange
    valueSig('外部同步');
    flushAll();
    expect(instance!.snapshot().text).toBe('外部同步');
    expect(changes).toEqual(['你好']);

    app.unmount();
    flushDeferredDisposals();
    assertZeroLeaks(mock);
  });

  test('renders selection highlight without reflow, 1.5dp IME composing underline, and slot-driven caret blink + reducedMotion', () => {
    const { mock, root } = setupMockCore();
    const interactions = createAppInteractions();

    installParagraphGeometry(mock);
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

    // Unfocused: container uses SelfRRect + 0.5px inset stroke, only viewport observes layout
    expect(observedLayoutCount()).toBe(1);
    expect(mock.getNodeVisual(container)?.shape).toEqual({
      kind: NodeShapeKind.SelfRRect,
      radius: 10,
    });
    expect(mock.core.engine.getSlot(caretOpacitySlot)).toBe(0);
    const unfocusedBorder = mock.getNodeVisual(container)?.underlay?.[1] as ShapeDrawOp | undefined;
    expect(unfocusedBorder?.geometry).toEqual({
      kind: NodeShapeKind.SelfRRect,
      radius: 10,
      inset: 0.5,
    });
    expect(unfocusedBorder?.paint).toMatchObject({ style: 'Stroke', strokeWidth: 1 });

    // Click container -> focuses input, border highlights to 1.5dp with 0.75px inset, caret opacity slot = 1
    interactions.bridge.dispatchNodeClick(container);
    expect(focusCount).toBe(1);
    expect(mock.core.engine.getSlot(caretOpacitySlot)).toBe(1);
    const focusedBorder = mock.getNodeVisual(container)?.underlay?.[1] as ShapeDrawOp | undefined;
    expect(focusedBorder?.geometry).toEqual({
      kind: NodeShapeKind.SelfRRect,
      radius: 10,
      inset: 0.75,
    });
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
    installParagraphGeometry(mock, recordedTexts);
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

interface MockHostTextInputHarness {
  readonly api: LimTextInputGlobal;
  readonly liveIds: Set<number>;
  readonly eventLog: string[];
  readonly focusCalls: Array<{
    readonly id: number;
    readonly node: NodeHandle;
    readonly options: TextInputHostFocusOptions;
  }>;
  readonly blurCalls: number[];
  readonly detachCalls: Array<number | null>;
  readonly destroyCalls: number[];
  readonly programmaticSyncCalls: number[];
  readonly selectPositionCalls: Array<{
    readonly id: number;
    readonly offset: number;
    readonly affinity: string;
    readonly extend: boolean;
  }>;
  readonly setTextCalls: Array<{ readonly id: number; readonly text: string }>;
  setHostSnapshot(id: number, patch: Partial<TextEditingSnapshot>): TextEditingSnapshot;
  getSnapshot(id: number): TextEditingSnapshot;
}

function createMockHostTextInput(startId = 1): MockHostTextInputHarness {
  let nextId = startId;
  const liveIds = new Set<number>();
  const snapshots = new Map<number, TextEditingSnapshot>();
  const eventLog: string[] = [];
  const focusCalls: Array<{
    readonly id: number;
    readonly node: NodeHandle;
    readonly options: TextInputHostFocusOptions;
  }> = [];
  const blurCalls: number[] = [];
  const detachCalls: Array<number | null> = [];
  const destroyCalls: number[] = [];
  const programmaticSyncCalls: number[] = [];
  const selectPositionCalls: Array<{
    readonly id: number;
    readonly offset: number;
    readonly affinity: string;
    readonly extend: boolean;
  }> = [];
  const setTextCalls: Array<{ readonly id: number; readonly text: string }> = [];

  const getSnap = (id: number): TextEditingSnapshot => {
    const snap = snapshots.get(id);
    if (snap === undefined) {
      throw new Error(`unknown controller id ${id}`);
    }
    return snap;
  };

  const api: LimTextInputGlobal = {
    create() {
      const id = nextId++;
      liveIds.add(id);
      snapshots.set(id, {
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
      });
      eventLog.push(`create:${id}`);
      return id;
    },
    destroy(id) {
      if (!liveIds.delete(id)) {
        throw new Error(`double destroy ${id}`);
      }
      destroyCalls.push(id);
      eventLog.push(`destroy:${id}`);
      return true;
    },
    value(id) {
      return getSnap(id);
    },
    setText(id, text) {
      const prev = getSnap(id);
      setTextCalls.push({ id, text });
      eventLog.push(`setText:${id}:${text}`);
      const textChanged = prev.text !== text;
      const selectionChanged =
        prev.selectionBase !== text.length || prev.selectionExtent !== text.length;
      const composingChanged = prev.composingStart !== null || prev.composingEnd !== null;
      snapshots.set(id, {
        ...prev,
        text,
        selectionBase: text.length,
        selectionExtent: text.length,
        affinity: 'downstream',
        composingStart: null,
        composingEnd: null,
        revision: prev.revision + 1,
      });
      return {
        ...EMPTY_TEXT_EDIT_EFFECTS,
        textChanged,
        selectionChanged,
        composingChanged,
        syncToIme: textChanged || selectionChanged || composingChanged,
      };
    },
    setValue(id, text, base, extent, affinity = 'downstream', cStart = null, cEnd = null) {
      const prev = getSnap(id);
      snapshots.set(id, {
        ...prev,
        text,
        selectionBase: base,
        selectionExtent: extent,
        affinity,
        composingStart: cStart,
        composingEnd: cEnd,
        revision: prev.revision + 1,
      });
      return {
        ...EMPTY_TEXT_EDIT_EFFECTS,
        textChanged: prev.text !== text,
        selectionChanged: true,
        syncToIme: true,
      };
    },
    applyImeValue(id, text, base, extent, affinity = 'downstream', cStart = null, cEnd = null) {
      const prev = getSnap(id);
      snapshots.set(id, {
        ...prev,
        text,
        selectionBase: base,
        selectionExtent: extent,
        affinity,
        composingStart: cStart,
        composingEnd: cEnd,
        revision: prev.revision + 1,
      });
      return {
        ...EMPTY_TEXT_EDIT_EFFECTS,
        textChanged: prev.text !== text,
        selectionChanged: prev.selectionBase !== base || prev.selectionExtent !== extent,
        composingChanged: prev.composingStart !== cStart || prev.composingEnd !== cEnd,
        syncToIme: false,
      };
    },
    applyAction(id, action, payload) {
      const prev = getSnap(id);
      if (action === 'insertText' && typeof payload === 'string') {
        const nextText = prev.text + payload;
        snapshots.set(id, {
          ...prev,
          text: nextText,
          selectionBase: nextText.length,
          selectionExtent: nextText.length,
          composingStart: null,
          composingEnd: null,
          revision: prev.revision + 1,
        });
        return {
          ...EMPTY_TEXT_EDIT_EFFECTS,
          textChanged: true,
          selectionChanged: true,
          syncToIme: true,
        };
      }
      if (action === 'paste' && typeof payload === 'string') {
        const nextText = prev.text + payload;
        snapshots.set(id, {
          ...prev,
          text: nextText,
          selectionBase: nextText.length,
          selectionExtent: nextText.length,
          composingStart: null,
          composingEnd: null,
          revision: prev.revision + 1,
        });
        return {
          ...EMPTY_TEXT_EDIT_EFFECTS,
          textChanged: true,
          selectionChanged: true,
          syncToIme: true,
        };
      }
      if (action === 'deleteBackward' && prev.text.length > 0) {
        const nextText = prev.text.slice(0, -1);
        snapshots.set(id, {
          ...prev,
          text: nextText,
          selectionBase: nextText.length,
          selectionExtent: nextText.length,
          composingStart: null,
          composingEnd: null,
          revision: prev.revision + 1,
        });
        return {
          ...EMPTY_TEXT_EDIT_EFFECTS,
          textChanged: true,
          selectionChanged: true,
          syncToIme: true,
        };
      }
      if (action === 'cut') {
        const lo = Math.min(prev.selectionBase, prev.selectionExtent);
        const hi = Math.max(prev.selectionBase, prev.selectionExtent);
        if (lo < hi) {
          const cutText = prev.text.slice(lo, hi);
          const nextText = prev.text.slice(0, lo) + prev.text.slice(hi);
          snapshots.set(id, {
            ...prev,
            text: nextText,
            selectionBase: lo,
            selectionExtent: lo,
            composingStart: null,
            composingEnd: null,
            revision: prev.revision + 1,
          });
          return {
            ...EMPTY_TEXT_EDIT_EFFECTS,
            textChanged: true,
            selectionChanged: true,
            syncToIme: true,
            clipboardWrite: cutText,
          };
        }
        return EMPTY_TEXT_EDIT_EFFECTS;
      }
      if (action === 'selectAll') {
        snapshots.set(id, {
          ...prev,
          selectionBase: 0,
          selectionExtent: prev.text.length,
          revision: prev.revision + 1,
        });
        return {
          ...EMPTY_TEXT_EDIT_EFFECTS,
          selectionChanged: true,
        };
      }
      if (action === 'copy') {
        const lo = Math.min(prev.selectionBase, prev.selectionExtent);
        const hi = Math.max(prev.selectionBase, prev.selectionExtent);
        return {
          ...EMPTY_TEXT_EDIT_EFFECTS,
          clipboardWrite: lo < hi ? prev.text.slice(lo, hi) : null,
        };
      }
      return EMPTY_TEXT_EDIT_EFFECTS;
    },
    selectPosition(id, offset, affinity = 'downstream', extend = false) {
      const prev = getSnap(id);
      const clamped = Math.max(0, Math.min(prev.text.length, Math.trunc(offset)));
      selectPositionCalls.push({ id, offset: clamped, affinity, extend });
      const nextBase = extend ? prev.selectionBase : clamped;
      snapshots.set(id, {
        ...prev,
        selectionBase: nextBase,
        selectionExtent: clamped,
        affinity,
        composingStart: null,
        composingEnd: null,
        revision: prev.revision + 1,
      });
      return {
        ...EMPTY_TEXT_EDIT_EFFECTS,
        selectionChanged:
          prev.selectionBase !== nextBase ||
          prev.selectionExtent !== clamped ||
          prev.affinity !== affinity,
        syncToIme: true,
      };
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
    clampViewportScroll(id, vpW, contentW, caretX, caretW) {
      const prev = getSnap(id);
      const maxS = Math.max(0, contentW - vpW);
      const margin = Math.min(4, vpW * 0.25);
      let next = Math.max(0, Math.min(maxS, prev.scrollX));
      if (caretX < next + margin) {
        next = caretX - margin;
      } else if (caretX + caretW > next + vpW - margin) {
        next = caretX + caretW - (vpW - margin);
      }
      next = Math.max(0, Math.min(maxS, next));
      const changed = Math.abs(next - prev.scrollX) > 1e-4;
      if (changed) {
        snapshots.set(id, { ...prev, scrollX: next, revision: prev.revision + 1 });
      }
      return { changed, scrollX: next };
    },
    panViewportScroll(id) {
      return { changed: false, scrollX: getSnap(id).scrollX };
    },
    autoScrollVelocity() {
      return 0;
    },
    stepAutoScroll(id) {
      return { changed: false, scrollX: getSnap(id).scrollX };
    },
    focus(id, node, options) {
      focusCalls.push({ id, node, options });
      eventLog.push(`focus:${id}`);
    },
    blur(id) {
      blurCalls.push(id);
      eventLog.push(`blur:${id}`);
    },
    detach(id) {
      const target = id ?? null;
      detachCalls.push(target);
      eventLog.push(`detach:${target === null ? 'all' : target}`);
    },
    notifyProgrammaticSync(id) {
      programmaticSyncCalls.push(id);
      eventLog.push(`sync:${id}`);
    },
  };

  return {
    api,
    liveIds,
    eventLog,
    focusCalls,
    blurCalls,
    detachCalls,
    destroyCalls,
    programmaticSyncCalls,
    selectPositionCalls,
    setTextCalls,
    setHostSnapshot(id, patch) {
      const prev = getSnap(id);
      const next: TextEditingSnapshot = {
        ...prev,
        ...patch,
        revision: patch.revision ?? prev.revision + 1,
      };
      snapshots.set(id, next);
      return next;
    },
    getSnapshot: getSnap,
  };
}

describe('TextInput host focus/IME bridge', () => {
  test('hexToArgbInt converts #RRGGBB and #RRGGBBAA to signed 32-bit Android ARGB ints', () => {
    expect(hexToArgbInt('#ffffff')).toBe(-1);
    expect(hexToArgbInt('#000000')).toBe(-16777216);
    expect(hexToArgbInt(LIGHT_PALETTE.ink) >>> 0).toBe(0xff14161a);
    expect(hexToArgbInt(LIGHT_PALETTE.tertiary) >>> 0).toBe(0xff676d79);
    expect(hexToArgbInt(DARK_PALETTE.ink) >>> 0).toBe(0xffeeeeee);
    expect(hexToArgbInt(DARK_PALETTE.tertiary) >>> 0).toBe(0xff878c99);
    expect(hexToArgbInt('#0f172a12')).toBe(0x120f172a);
    expect(hexToArgbInt('#07080aad') >>> 0).toBe(0xad07080a);
    expect(hexToArgbInt('#00000000')).toBe(0);
  });

  test('controller host methods forward to native API, auto-detach on destroy, and dispatch events safely', () => {
    const host = createMockHostTextInput(100);
    g.__lim_text_input = host.api;

    const scope = createScope();
    const ctrl = createTextInputController(scope);
    expect(ctrl.id).toBe(100);

    const events: string[] = [];
    const unregister = registerTextInputHostListener(100, {
      onHostImeSync: () => events.push('imeSync'),
      onHostSubmit: () => events.push('submit'),
      onHostBlur: () => events.push('blur'),
    });

    expect(dispatchTextInputHostEvent({ kind: 'imeSync', controllerId: 100 })).toBe(true);
    expect(dispatchTextInputHostEvent({ kind: 'submit', controllerId: 100 })).toBe(true);
    expect(dispatchTextInputHostEvent({ kind: 'blur', controllerId: 100 })).toBe(true);
    expect(dispatchTextInputHostEvent({ kind: 'imeSync', controllerId: 999 })).toBe(false);
    expect(events).toEqual(['imeSync', 'submit', 'blur']);

    const fakeNode = 42 as unknown as NodeHandle;
    const opts: TextInputHostFocusOptions = {
      multiline: false,
      search: true,
      placeholder: '搜索',
      fontSize: 15,
      inkArgb: hexToArgbInt(LIGHT_PALETTE.ink),
      mutedArgb: hexToArgbInt(LIGHT_PALETTE.tertiary),
    };
    ctrl.focusHost(fakeNode, opts);
    ctrl.notifyProgrammaticSync();
    ctrl.blurHost();

    // Disposing scope without explicit detachHost still calls detach before destroy and drops stale listener.
    scope.dispose();
    expect(host.eventLog).toEqual([
      'create:100',
      'focus:100',
      'sync:100',
      'blur:100',
      'detach:100',
      'destroy:100',
    ]);
    expect(dispatchTextInputHostEvent({ kind: 'imeSync', controllerId: 100 })).toBe(false);
    unregister();
  });

  test('mount focus -> focus(id, node, opts), blur -> blur(id), unmount -> detach(id) + destroy(id), and stale id isolation', () => {
    const { mock, root } = setupMockCore();
    const host = createMockHostTextInput(1);
    g.__lim_text_input = host.api;
    const interactions = createAppInteractions();

    const value1 = signal('');
    const focused1 = signal(true);
    const placeholder1 = signal('搜索视频');
    const fontSize1 = signal(15);
    const paletteSig = signal<ThemePalette>(LIGHT_PALETTE);
    const reducedSig = signal(false);
    let inst1: TextInputInstance | null = null;
    const changes1: string[] = [];

    const app1 = mountLimApp(
      (s) =>
        TextInput(s, {
          value: value1,
          onChange: (v) => {
            changes1.push(v);
            value1(v);
          },
          focused: focused1,
          imeAction: 'search',
          placeholder: placeholder1,
          fontSize: fontSize1,
          width: 240,
          height: 40,
          palette: paletteSig,
          interactions: interactions.registry,
          reduced: reducedSig,
          onController: (h) => {
            inst1 = h;
          },
        }),
      { viewport: 0, root },
    );

    const oldId = inst1!.controller.id!;
    expect(oldId).toBe(1);
    const container1 = mock.core.engine.children(root)[0]!;
    const viewport1 = mock.core.engine.children(container1)[0]!;

    // Auto-focused on mount -> focusHost called immediately on viewport mount with exact node & options.
    expect(host.focusCalls).toHaveLength(1);
    expect(host.focusCalls[0]).toEqual({
      id: 1,
      node: viewport1,
      options: {
        caretSlot: expect.objectContaining({ kind: 'vec4' }),
        multiline: false,
        search: true,
        suppressSoftKeyboard: false,
        richEmotes: false,
        sending: false,
        placeholder: '搜索视频',
        fontSize: 15,
        inkArgb: hexToArgbInt(LIGHT_PALETTE.ink),
        mutedArgb: hexToArgbInt(LIGHT_PALETTE.tertiary),
      },
    });

    // Theme palette change while focused refreshes host metadata with updated ARGB colors.
    paletteSig(DARK_PALETTE);
    flushAll();
    expect(host.focusCalls).toHaveLength(2);
    expect(host.focusCalls[1]!.options.inkArgb).toBe(hexToArgbInt(DARK_PALETTE.ink));
    expect(host.focusCalls[1]!.options.mutedArgb).toBe(hexToArgbInt(DARK_PALETTE.tertiary));

    const anchor = host.focusCalls[0]!.options.caretSlot!;
    expect(mock.core.engine.getSlot(anchor)[3]).toBeCloseTo(15 * 1.15);
    fontSize1(20.5);
    flushAll();
    expect(host.focusCalls).toHaveLength(3);
    expect(host.focusCalls[2]!.options.caretSlot).toBe(anchor);
    expect(host.focusCalls[2]!.options.fontSize).toBe(20.5);
    expect(mock.core.engine.getSlot(anchor)[3]).toBeCloseTo(20.5 * 1.15);

    // Blurring calls blur(id) once; palette changes while blurred do not re-call focus.
    focused1(false);
    flushAll();
    expect(host.blurCalls).toEqual([1]);
    paletteSig(LIGHT_PALETTE);
    flushAll();
    expect(host.focusCalls).toHaveLength(3);

    // Unmounting disposes Scope -> unconditionally calls detach(id) BEFORE destroy(id).
    app1.unmount();
    flushDeferredDisposals();
    expect(host.detachCalls).toEqual([1]);
    expect(host.destroyCalls).toEqual([1]);
    expect(host.eventLog.indexOf('detach:1')).toBeLessThan(host.eventLog.indexOf('destroy:1'));
    expect(inst1!.controller.id).toBeNull();
    expect(host.liveIds.size).toBe(0);
    assertZeroLeaks(mock);

    // Mount a brand-new TextInput (id = 2) and verify stale events for id = 1 return false & never affect input 2.
    const value2 = signal('keep');
    const changes2: string[] = [];
    let submits2 = 0;
    let blurs2 = 0;
    let inst2: TextInputInstance | null = null;

    const app2 = mountLimApp(
      (s) =>
        TextInput(s, {
          value: value2,
          onChange: (v) => {
            changes2.push(v);
            value2(v);
          },
          onSubmit: () => {
            submits2++;
          },
          onBlur: () => {
            blurs2++;
          },
          palette: paletteSig,
          interactions: interactions.registry,
          reduced: reducedSig,
          onController: (h) => {
            inst2 = h;
          },
        }),
      { viewport: 0, root },
    );

    expect(inst2!.controller.id).toBe(2);
    expect(dispatchTextInputHostEvent({ kind: 'imeSync', controllerId: oldId })).toBe(false);
    expect(dispatchTextInputHostEvent({ kind: 'submit', controllerId: oldId })).toBe(false);
    expect(dispatchTextInputHostEvent({ kind: 'blur', controllerId: oldId })).toBe(false);
    expect(changes1).toEqual([]);
    expect(changes2).toEqual([]);
    expect(submits2).toBe(0);
    expect(blurs2).toBe(0);
    expect(value2()).toBe('keep');

    app2.unmount();
    flushDeferredDisposals();
    expect(host.detachCalls).toEqual([1, 2]);
    expect(host.destroyCalls).toEqual([1, 2]);
    assertZeroLeaks(mock);
  });

  test('host imeSync updates snapshot (CJK + Emoji + composing + directional UTF-16 selection) and controlled onChange with zero programmatic echo', () => {
    const { mock, root } = setupMockCore();
    const host = createMockHostTextInput(10);
    g.__lim_text_input = host.api;
    const interactions = createAppInteractions();

    const valueSig = signal('');
    const paletteSig = signal<ThemePalette>(LIGHT_PALETTE);
    const reducedSig = signal(false);
    const changes: string[] = [];
    let instance: TextInputInstance | null = null;

    const app = mountLimApp(
      (s) =>
        TextInput(s, {
          value: valueSig,
          onChange: (v) => {
            changes.push(v);
            valueSig(v);
          },
          width: 240,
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
    interactions.bridge.dispatchNodeClick(container);
    const id = instance!.controller.id!;
    expect(host.focusCalls).toHaveLength(1);
    expect(host.programmaticSyncCalls).toEqual([]);
    const setTextCountBefore = host.setTextCalls.length;

    // Host edits with Chinese + Emoji surrogate pair ('🌱' = 2 UTF-16 units) + composing + backward directional selection.
    // "你好🌱ni" has UTF-16 length 1 + 1 + 2 + 1 + 1 = 6.
    host.setHostSnapshot(id, {
      text: '你好🌱ni',
      selectionBase: 6,
      selectionExtent: 2,
      affinity: 'upstream',
      composingStart: 4,
      composingEnd: 6,
    });

    expect(dispatchTextInputHostEvent({ kind: 'imeSync', controllerId: id })).toBe(true);
    flushAll();

    expect(instance!.snapshot()).toMatchObject({
      text: '你好🌱ni',
      selectionBase: 6,
      selectionExtent: 2,
      affinity: 'upstream',
      composingStart: 4,
      composingEnd: 6,
    });
    expect(valueSig()).toBe('你好🌱ni');
    expect(changes).toEqual(['你好🌱ni']);
    // Zero echo back to host: neither setText nor notifyProgrammaticSync may fire.
    expect(host.setTextCalls.length).toBe(setTextCountBefore);
    expect(host.programmaticSyncCalls).toEqual([]);

    // Selection/composing-only host update refreshes snapshot without spurious onChange or echo.
    host.setHostSnapshot(id, {
      text: '你好🌱ni',
      selectionBase: 4,
      selectionExtent: 6,
      affinity: 'downstream',
      composingStart: 4,
      composingEnd: 6,
    });
    expect(dispatchTextInputHostEvent({ kind: 'imeSync', controllerId: id })).toBe(true);
    flushAll();
    expect(instance!.snapshot().selectionBase).toBe(4);
    expect(instance!.snapshot().selectionExtent).toBe(6);
    expect(changes).toEqual(['你好🌱ni']);
    expect(host.programmaticSyncCalls).toEqual([]);

    // Direct TS applyIme also suppresses controlled value echo back to setText / notifyProgrammaticSync.
    instance!.applyIme('你好🌱你', 5, 5, null, null);
    flushAll();
    expect(valueSig()).toBe('你好🌱你');
    expect(changes).toEqual(['你好🌱ni', '你好🌱你']);
    expect(host.setTextCalls.length).toBe(setTextCountBefore);
    expect(host.programmaticSyncCalls).toEqual([]);

    app.unmount();
    flushDeferredDisposals();
    assertZeroLeaks(mock);
  });

  test('programmatic value update and clear button while focused trigger notifyProgrammaticSync once and sync selection + scroll', () => {
    const { mock, root } = setupMockCore();
    installParagraphGeometry(mock);
    const host = createMockHostTextInput(20);
    g.__lim_text_input = host.api;
    const interactions = createAppInteractions();

    const valueSig = signal('init');
    const paletteSig = signal<ThemePalette>(LIGHT_PALETTE);
    const reducedSig = signal(false);
    const changes: string[] = [];
    let clears = 0;
    let instance: TextInputInstance | null = null;

    const app = mountLimApp(
      (s) =>
        TextInput(s, {
          value: valueSig,
          onChange: (v) => {
            changes.push(v);
            valueSig(v);
          },
          onClear: () => {
            clears++;
            valueSig('');
          },
          clearable: true,
          width: 140,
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
    const id = instance!.controller.id!;

    // While unfocused, programmatic value update syncs controller but does NOT notify focused host.
    valueSig('unfocused-update');
    flushAll();
    expect(instance!.snapshot().text).toBe('unfocused-update');
    expect(host.programmaticSyncCalls).toEqual([]);

    // Focus the input.
    interactions.bridge.dispatchNodeClick(container);
    expect(host.focusCalls).toHaveLength(1);

    // 1. External value signal assignment while focused triggers notifyProgrammaticSync exactly once
    //    and updates selection + horizontal scroll matrix slot.
    const longText = '0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ';
    valueSig(longText);
    flushAll();

    expect(host.programmaticSyncCalls).toEqual([id]);
    expect(instance!.snapshot().text).toBe(longText);
    expect(instance!.snapshot().selectionBase).toBe(longText.length);
    expect(instance!.snapshot().selectionExtent).toBe(longText.length);
    expect(instance!.snapshot().scrollX).toBeGreaterThan(0);

    const allNodes = collectTree(mock.core, container);
    const caretNode = allNodes.find((n) => mock.getNodeVisual(n)?.layer?.opacity !== undefined)!;
    const scrollSlot = mock.getNodeVisual(caretNode)?.transform as SlotHandle<'matrix'>;
    expect((mock.core.engine.getSlot(scrollSlot) as Matrix3)[2]).toBeLessThan(0);

    // 2. Clicking clear button while focused triggers notifyProgrammaticSync once, resets selection & scroll.
    const clearBtnNode = mock.core.engine.children(container)[1]!;
    // A7: Clear button outer interactive hit target is >=44x44dp while inner visual circle stays 24x24dp.
    const clearOuterStyle = mock.getNodeStyle(clearBtnNode);
    expect(clearOuterStyle?.minSize?.width).toEqual(taffy().Dimension.length(44));
    expect(clearOuterStyle?.minSize?.height).toEqual(taffy().Dimension.length(44));
    const clearInnerVisual = mock.core.engine.children(clearBtnNode)[0]!;
    expect(mock.getNodeStyle(clearInnerVisual)?.size?.width).toEqual(taffy().Dimension.length(24));
    expect(mock.getNodeStyle(clearInnerVisual)?.size?.height).toEqual(taffy().Dimension.length(24));
    interactions.bridge.dispatchNodeClick(clearBtnNode);
    flushAll();

    expect(valueSig()).toBe('');
    expect(changes).toEqual([]);
    expect(clears).toBe(1);
    expect(host.programmaticSyncCalls).toEqual([id, id]);
    expect(instance!.snapshot().text).toBe('');
    expect(instance!.snapshot().selectionBase).toBe(0);
    expect(instance!.snapshot().selectionExtent).toBe(0);
    expect(instance!.snapshot().scrollX).toBe(0);
    expect((mock.core.engine.getSlot(scrollSlot) as Matrix3)[2]).toBe(0);

    // 3. Direct TS applyAction mutating text notifies host once; non-mutating copy does not.
    instance!.applyAction('insertText', 'abc');
    flushAll();
    expect(host.programmaticSyncCalls).toEqual([id, id, id]);
    instance!.applyAction('copy');
    flushAll();
    expect(host.programmaticSyncCalls).toEqual([id, id, id]);

    app.unmount();
    flushDeferredDisposals();
    assertZeroLeaks(mock);
  });

  test('host submit and blur events invoke onSubmit / onBlur without echoing blurHost back', () => {
    const { mock, root } = setupMockCore();
    const host = createMockHostTextInput(30);
    g.__lim_text_input = host.api;
    const interactions = createAppInteractions();

    const valueSig = signal('哔哩哔哩');
    const readOnlySig = signal(false);
    const disabledSig = signal(false);
    const paletteSig = signal<ThemePalette>(LIGHT_PALETTE);
    const reducedSig = signal(false);
    const submits: string[] = [];
    let blurCount = 0;
    let instance: TextInputInstance | null = null;

    const app = mountLimApp(
      (s) =>
        TextInput(s, {
          value: valueSig,
          onChange: (v) => valueSig(v),
          onSubmit: (v) => submits.push(v),
          onBlur: () => {
            blurCount++;
          },
          readOnly: readOnlySig,
          disabled: disabledSig,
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
    const allNodes = collectTree(mock.core, container);
    const caretNode = allNodes.find((n) => mock.getNodeVisual(n)?.layer?.opacity !== undefined)!;
    const caretSlot = mock.getNodeVisual(caretNode)?.layer?.opacity as SlotHandle<'scalar'>;
    const id = instance!.controller.id!;

    // Focus via container click -> caret active, host focused.
    interactions.bridge.dispatchNodeClick(container);
    expect(host.focusCalls).toHaveLength(1);
    expect(mock.core.engine.getSlot(caretSlot)).toBe(1);

    // Host submit fires onSubmit with current text (ignored when readOnly or disabled).
    expect(dispatchTextInputHostEvent({ kind: 'submit', controllerId: id })).toBe(true);
    expect(submits).toEqual(['哔哩哔哩']);

    readOnlySig(true);
    flushAll();
    expect(dispatchTextInputHostEvent({ kind: 'submit', controllerId: id })).toBe(true);
    expect(submits).toEqual(['哔哩哔哩']);
    readOnlySig(false);
    flushAll();

    // Host blur updates focus & caret opacity, invokes onBlur once, and MUST NOT echo blurHost().
    expect(dispatchTextInputHostEvent({ kind: 'blur', controllerId: id })).toBe(true);
    flushAll();
    expect(blurCount).toBe(1);
    expect(mock.core.engine.getSlot(caretSlot)).toBe(0);
    expect(host.blurCalls).toEqual([]);

    // Repeated host blur when already blurred is a safe no-op (no duplicate onBlur, no blurHost).
    expect(dispatchTextInputHostEvent({ kind: 'blur', controllerId: id })).toBe(true);
    flushAll();
    expect(blurCount).toBe(1);
    expect(host.blurCalls).toEqual([]);

    // Controlled focused mode also handles host blur without echoing blurHost back.
    const controlledFocused = signal(true);
    let controlledBlurs = 0;
    let controlledInst: TextInputInstance | null = null;
    const appControlled = mountLimApp(
      (s) =>
        TextInput(s, {
          value: signal('ctrl'),
          onChange: () => {},
          focused: controlledFocused,
          onBlur: () => {
            controlledBlurs++;
            controlledFocused(false);
          },
          palette: paletteSig,
          interactions: interactions.registry,
          reduced: reducedSig,
          onController: (h) => {
            controlledInst = h;
          },
        }),
      { viewport: 0, root },
    );

    const ctrlId = controlledInst!.controller.id!;
    expect(host.focusCalls.map((c) => c.id)).toContain(ctrlId);
    expect(dispatchTextInputHostEvent({ kind: 'blur', controllerId: ctrlId })).toBe(true);
    flushAll();
    expect(controlledBlurs).toBe(1);
    expect(controlledFocused()).toBe(false);
    expect(host.blurCalls).toEqual([]);

    appControlled.unmount();
    app.unmount();
    flushDeferredDisposals();
    assertZeroLeaks(mock);
  });

  test('C2-02: Android native LimEditText active focus suppresses duplicate TS text/placeholder/caret/selection layers and restores on blur', () => {
    const { mock, root } = setupMockCore();
    const host = createMockHostTextInput(40);
    (
      host.api as unknown as {
        usesNativeEditor?: () => boolean;
      }
    ).usesNativeEditor = () => true;
    g.__lim_text_input = host.api;
    const interactions = createAppInteractions();
    const paletteSig = signal<ThemePalette>(LIGHT_PALETTE);
    const reducedSig = signal(true);
    const valueSig = signal('hello android');
    const focusedSig = signal(false);

    const app = mountLimApp(
      (s) =>
        TextInput(s, {
          value: valueSig,
          placeholder: '搜索',
          focused: focusedSig,
          onChange: (v) => valueSig(v),
          palette: paletteSig,
          interactions: interactions.registry,
          reduced: reducedSig,
        }),
      { viewport: 0, root },
    );

    const container = mock.core.engine.children(root)[0]!;
    const countViewportDrawOps = (): { textNodes: number; overlayOps: number } => {
      const viewport = mock.core.engine.children(container)[0]!;
      const subtree = collectTree(mock.core, viewport).slice(1);
      let textNodes = 0;
      let overlayOps = 0;
      for (const n of subtree) {
        const vis = mock.getNodeVisual(n);
        const content = vis?.content ?? [];
        for (const op of content) {
          if (op.op === 'picture') textNodes++;
          else overlayOps++;
        }
      }
      return { textNodes, overlayOps };
    };

    // Unfocused: TS renders static text cleanly.
    expect(countViewportDrawOps().textNodes).toBeGreaterThan(0);

    // Focused on Android native editor: TS must suppress duplicate text/placeholder/selection/caret layers.
    focusedSig(true);
    flushAll();
    const focusedDraw = countViewportDrawOps();
    expect(focusedDraw.textNodes).toBe(0);
    expect(focusedDraw.overlayOps).toBe(0);

    // Blurred: TS static text immediately returns.
    focusedSig(false);
    flushAll();
    expect(countViewportDrawOps().textNodes).toBeGreaterThan(0);

    app.unmount();
    flushDeferredDisposals();
    assertZeroLeaks(mock);
  });

  test('password Paragraph maps bullet hits, caret, composing and selection across astral UTF-16', () => {
    const { mock, root } = setupMockCore();
    const host = createMockHostTextInput(50);
    g.__lim_text_input = host.api;
    const interactions = createAppInteractions();
    const ranges: number[][] = [];
    const carets: number[] = [];
    const texts: string[] = [];
    const picture = mock.core.skia.recordPicture([]) as unknown as ReturnType<
      LimTextGlobal['bindParagraph']
    >['picture'];
    g.__lim_text = {
      bindParagraph(_node, spec) {
        texts.push(spec.text);
        return { id: 1, picture, width: 57, height: 20 };
      },
      updateParagraph(_id, _node, spec) {
        texts.push(spec.text);
        return { picture, width: 57, height: 20 };
      },
      destroyParagraph() {},
      hitTestPosition() {
        return { offset: 2, affinity: WidgetTextAffinity.Upstream };
      },
      caretRect(_id, offset) {
        carets.push(offset);
        return [37, 0, 38, 20];
      },
      selectionRects(_id, start, end) {
        ranges.push([start, end]);
        return [[11, 0, 37, 20]];
      },
    };
    let field!: TextInputInstance;
    const app = mountLimApp(
      (s) =>
        TextInput(s, {
          value: signal('A😀文'),
          onChange: () => {},
          obscure: true,
          width: 240,
          palette: () => LIGHT_PALETTE,
          interactions: interactions.registry,
          reduced: () => true,
          onController: (h) => {
            field = h;
          },
        }),
      { viewport: 0, root },
    );
    try {
      const container = mock.core.engine.children(root)[0]!;
      interactions.bridge.dispatchNodeClick(container, {
        pointerId: 1,
        device: 'mouse',
        phase: 'up',
        viewportPos: [1, 10],
        downPos: [1, 10],
        localPos: [1, 10],
        timestampSecs: 1,
        shift: false,
        secondary: false,
      });
      flushAll();
      expect(texts).toContain('•••');
      expect(texts).not.toContain('A😀文');
      const id = field.controller.id!;
      expect(host.selectPositionCalls).toEqual([
        { id, offset: 3, affinity: 'upstream', extend: false },
      ]);
      expect(carets).toContain(2);
      host.setHostSnapshot(id, {
        selectionBase: 3,
        selectionExtent: 1,
        composingStart: 3,
        composingEnd: 4,
      });
      dispatchTextInputHostEvent({ kind: 'imeSync', controllerId: id });
      flushAll();
      expect(ranges).toContainEqual([1, 2]);
      expect(ranges).toContainEqual([2, 3]);
    } finally {
      app.unmount();
      flushDeferredDisposals();
    }
    assertZeroLeaks(mock);
  });

  test('C2-01: clicking <TextInput> maps pointer via hitTestPosition, calls selectPosition + notifyProgrammaticSync, and aligns caret/selection visuals', () => {
    const { mock, root } = setupMockCore();
    const host = createMockHostTextInput(50);
    g.__lim_text_input = host.api;
    const interactions = createAppInteractions();

    // Override worldRect for viewport node so viewportPos - vpRect[0] exercises exact world-to-paragraph math.
    const origWithSpatial = mock.core.engine.withSpatial.bind(mock.core.engine);
    let viewportRef: NodeHandle | null = null;
    mock.core.engine.withSpatial = (vp, cb) =>
      origWithSpatial(vp, (snap) =>
        cb({
          ...snap,
          worldRect(node) {
            if (viewportRef !== null && node === viewportRef) {
              return { x: 100, y: 40, width: 200, height: 40 };
            }
            return snap.worldRect(node);
          },
        }),
      );

    const hitCalls: Array<{ readonly x: number; readonly y: number }> = [];
    const caretRectCalls: Array<{
      readonly offset: number;
      readonly affinity?: string | undefined;
    }> = [];
    const selectionRectCalls: Array<{ readonly start: number; readonly end: number }> = [];
    let nextParagraphId = 1;
    const mockText: LimTextGlobal = {
      bindParagraph(_node, _spec) {
        const id = nextParagraphId++;
        const picture = mock.core.skia.recordPicture([], [0, 0, 40, 20]) as unknown as ReturnType<
          LimTextGlobal['bindParagraph']
        >['picture'];
        return { id, picture, width: 40, height: 20 };
      },
      updateParagraph(_id, _node, _spec) {
        const picture = mock.core.skia.recordPicture([], [0, 0, 40, 20]) as unknown as ReturnType<
          LimTextGlobal['updateParagraph']
        >['picture'];
        return { picture, width: 40, height: 20 };
      },
      destroyParagraph() {},
      measureMetrics() {
        return {
          width: 40,
          height: 20,
          maxIntrinsicWidth: 40,
          minIntrinsicWidth: 10,
          alphabeticBaseline: 16,
          lineCount: 1,
        };
      },
      hitTestPosition(_id, x, y) {
        hitCalls.push({ x, y });
        const offset = Math.max(0, Math.min(4, Math.round(x / 10)));
        return { offset, affinity: WidgetTextAffinity.Downstream };
      },
      caretRect(_id, offsetUtf16, affinity) {
        caretRectCalls.push({ offset: offsetUtf16, affinity });
        return [offsetUtf16 * 10, 0, 2, 20];
      },
      selectionRects(_id, startUtf16, endUtf16) {
        selectionRectCalls.push({ start: startUtf16, end: endUtf16 });
        return [[startUtf16 * 10, 0, endUtf16 * 10, 20]];
      },
    };
    g.__lim_text = mockText;

    const valueSig = signal('abcd');
    const paletteSig = signal<ThemePalette>(LIGHT_PALETTE);
    const reducedSig = signal(true);
    const changeSources: Array<readonly [string, TextInputChangeSource | undefined]> = [];
    let instance: TextInputInstance | null = null;

    const app = mountLimApp(
      (s) =>
        TextInput(s, {
          value: valueSig,
          onChange: (v, source) => {
            changeSources.push([v, source]);
            valueSig(v);
          },
          clearable: true,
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
    viewportRef = mock.core.engine.children(container)[0]!;
    const id = instance!.controller.id!;

    // Click at viewportPos x = 120 (vpRect.x = 100 -> paraX = 20 -> offset 2 between 'b' and 'c').
    const clickPointer: PointerDetail = {
      pointerId: 1,
      device: 'mouse',
      phase: 'up',
      viewportPos: [120, 60],
      downPos: [120, 60],
      localPos: [32, 20],
      timestampSecs: 1,
      shift: false,
      secondary: false,
    };
    interactions.bridge.dispatchNodeClick(container, clickPointer);
    flushAll();

    expect(hitCalls).toHaveLength(1);
    expect(hitCalls[0]!.x).toBeCloseTo(20, 3);
    expect(host.selectPositionCalls).toEqual([
      { id, offset: 2, affinity: 'downstream', extend: false },
    ]);
    expect(host.programmaticSyncCalls).toEqual([id]);
    expect(instance!.snapshot().selectionBase).toBe(2);
    expect(instance!.snapshot().selectionExtent).toBe(2);

    // Caret visual uses LimTextHandle.caretRect(2, downstream) -> x = 20.
    const vpChildren = mock.core.engine.children(viewportRef);
    const selectionLayer = vpChildren[0]!;
    const caretLayer = vpChildren[vpChildren.length - 1]!;
    const caretOp = mock.getNodeVisual(caretLayer)?.content?.[0] as ShapeDrawOp | undefined;
    expect(caretOp?.geometry).toMatchObject({
      kind: 'Rect',
      rect: expect.objectContaining({ x: 20, width: 1.5 }),
    });
    expect(caretRectCalls.some((c) => c.offset === 2)).toBe(true);

    // Selection highlight uses LimTextHandle.selectionRects(1, 3) -> x = 10, width = 20.
    host.setHostSnapshot(id, { selectionBase: 1, selectionExtent: 3 });
    expect(dispatchTextInputHostEvent({ kind: 'imeSync', controllerId: id })).toBe(true);
    flushAll();
    const selOp = mock.getNodeVisual(selectionLayer)?.content?.[0] as ShapeDrawOp | undefined;
    expect(selOp?.geometry).toMatchObject({
      kind: 'RRect',
      rect: expect.objectContaining({ x: 10, width: 20 }),
    });
    expect(selectionRectCalls).toContainEqual({ start: 1, end: 3 });

    // Host IME text change forwards source === 'host', and clear without onClear forwards 'programmatic'.
    host.setHostSnapshot(id, { text: 'abXcd', selectionBase: 3, selectionExtent: 3 });
    expect(dispatchTextInputHostEvent({ kind: 'imeSync', controllerId: id })).toBe(true);
    flushAll();
    expect(changeSources).toEqual([['abXcd', 'host']]);

    const clearBtnNode = mock.core.engine.children(container)[1]!;
    // A7: Clear button outer interactive hit target is >=44x44dp while inner visual circle stays 24x24dp.
    const clearOuterStyle = mock.getNodeStyle(clearBtnNode);
    expect(clearOuterStyle?.minSize?.width).toEqual(taffy().Dimension.length(44));
    expect(clearOuterStyle?.minSize?.height).toEqual(taffy().Dimension.length(44));
    const clearInnerVisual = mock.core.engine.children(clearBtnNode)[0]!;
    expect(mock.getNodeStyle(clearInnerVisual)?.size?.width).toEqual(taffy().Dimension.length(24));
    expect(mock.getNodeStyle(clearInnerVisual)?.size?.height).toEqual(taffy().Dimension.length(24));
    interactions.bridge.dispatchNodeClick(clearBtnNode);
    flushAll();
    expect(changeSources).toEqual([
      ['abXcd', 'host'],
      ['', 'programmatic'],
    ]);

    // Native helpers detachActiveHostTextInput() and usesNativeEditor() forward cleanly.
    expect(usesNativeEditor()).toBe(false);
    detachActiveHostTextInput();
    expect(host.detachCalls).toContain(null);

    app.unmount();
    flushDeferredDisposals();
    assertZeroLeaks(mock);
  });

  test('P1-05: forwards richEmotes and reactive sending props through focusHost metadata for Android DecorateComment', () => {
    const { mock, root } = setupMockCore();
    const host = createMockHostTextInput(60);
    g.__lim_text_input = host.api;
    const interactions = createAppInteractions();

    const valueSig = signal('赞 [doge]');
    const focusedSig = signal(true);
    const sendingSig = signal(false);
    const paletteSig = signal<ThemePalette>(LIGHT_PALETTE);
    const reducedSig = signal(true);

    const app = mountLimApp(
      (s) =>
        TextInput(s, {
          value: valueSig,
          onChange: (v) => valueSig(v),
          focused: focusedSig,
          multiline: true,
          richEmotes: fixed(true),
          sending: sendingSig,
          placeholder: '写评论',
          palette: paletteSig,
          interactions: interactions.registry,
          reduced: reducedSig,
        }),
      { viewport: 0, root },
    );
    flushAll();

    expect(host.focusCalls).toHaveLength(1);
    expect(host.focusCalls[0]!.options.richEmotes).toBe(true);
    expect(host.focusCalls[0]!.options.sending).toBe(false);
    expect(host.focusCalls[0]!.options.multiline).toBe(true);

    // Flipping sending -> true while focused refreshes host metadata in-place without blurring.
    sendingSig(true);
    flushAll();
    expect(host.focusCalls).toHaveLength(2);
    expect(host.focusCalls[1]!.options.richEmotes).toBe(true);
    expect(host.focusCalls[1]!.options.sending).toBe(true);
    expect(host.blurCalls).toEqual([]);

    // Flipping sending -> false refreshes again cleanly.
    sendingSig(false);
    flushAll();
    expect(host.focusCalls).toHaveLength(3);
    expect(host.focusCalls[2]!.options.sending).toBe(false);

    // Blurring prevents further metadata updates from calling focus.
    focusedSig(false);
    flushAll();
    expect(host.blurCalls).toEqual([60]);
    sendingSig(true);
    flushAll();
    expect(host.focusCalls).toHaveLength(3);

    app.unmount();
    flushDeferredDisposals();
    assertZeroLeaks(mock);
  });

  test('C2-17: entering sending=true keeps host editor focused with { sending: true, richEmotes: true } and intercepts all draft mutations (TextInput & CommentComposer)', () => {
    const { mock, root } = setupMockCore();
    const host = createMockHostTextInput(70);
    g.__lim_text_input = host.api;
    const interactions = createAppInteractions();

    // 1. Direct <TextInput>: sending=true keeps focus/mount, passes sending+richEmotes, blocks edits.
    const valueSig = signal('草稿 [doge]');
    const focusedSig = signal(true);
    const sendingSig = signal(false);
    const paletteSig = signal<ThemePalette>(LIGHT_PALETTE);
    const reducedSig = signal(true);
    const changes: string[] = [];
    const submits: string[] = [];
    let instance: TextInputInstance | null = null;

    const app = mountLimApp(
      (s) =>
        TextInput(s, {
          value: valueSig,
          onChange: (v) => {
            changes.push(v);
            valueSig(v);
          },
          onSubmit: (v) => submits.push(v),
          focused: focusedSig,
          multiline: true,
          clearable: true,
          richEmotes: fixed(true),
          sending: sendingSig,
          placeholder: '写评论',
          palette: paletteSig,
          interactions: interactions.registry,
          reduced: reducedSig,
          onController: (h) => {
            instance = h;
          },
        }),
      { viewport: 0, root },
    );
    flushAll();

    const id = instance!.controller.id!;
    expect(host.focusCalls).toHaveLength(1);
    expect(host.blurCalls).toEqual([]);
    expect(host.focusCalls[0]!.options).toMatchObject({ sending: false, richEmotes: true });

    // Switch to sending=true: host MUST NOT blur or detach; metadata refreshes in-place.
    sendingSig(true);
    flushAll();
    expect(host.blurCalls).toEqual([]);
    expect(host.detachCalls).toEqual([]);
    expect(host.focusCalls).toHaveLength(2);
    expect(host.focusCalls[1]!.options).toMatchObject({ sending: true, richEmotes: true });

    // Every mutating input path (typing, paste, backspace, cut, IME, host imeSync, host submit) is blocked.
    expect(instance!.applyAction('insertText', '篡改')).toEqual(EMPTY_TEXT_EDIT_EFFECTS);
    expect(instance!.applyAction('paste', '粘贴')).toEqual(EMPTY_TEXT_EDIT_EFFECTS);
    expect(instance!.applyAction('deleteBackward')).toEqual(EMPTY_TEXT_EDIT_EFFECTS);
    instance!.applyAction('selectAll');
    expect(instance!.applyAction('copy').clipboardWrite).toBe('草稿 [doge]');
    expect(instance!.applyAction('cut')).toEqual(EMPTY_TEXT_EDIT_EFFECTS);
    expect(instance!.applyIme('被改了', 3, 3, null, null)).toEqual(EMPTY_TEXT_EDIT_EFFECTS);
    expect(valueSig()).toBe('草稿 [doge]');
    expect(changes).toEqual([]);

    // Racing native imeSync mutation while sending is rejected and draft is restored back to host.
    host.setHostSnapshot(id, { text: '草稿 [doge]x', selectionBase: 10, selectionExtent: 10 });
    expect(dispatchTextInputHostEvent({ kind: 'imeSync', controllerId: id })).toBe(true);
    flushAll();
    expect(valueSig()).toBe('草稿 [doge]');
    expect(changes).toEqual([]);
    expect(host.getSnapshot(id).text).toBe('草稿 [doge]');
    expect(host.programmaticSyncCalls).toContain(id);

    // Host submit is ignored while sending.
    expect(dispatchTextInputHostEvent({ kind: 'submit', controllerId: id })).toBe(true);
    expect(submits).toEqual([]);

    // Switching sending back to false restores editing cleanly.
    sendingSig(false);
    flushAll();
    expect(host.focusCalls).toHaveLength(3);
    expect(host.focusCalls[2]!.options).toMatchObject({ sending: false, richEmotes: true });
    instance!.applyAction('insertText', '!');
    flushAll();
    expect(valueSig()).toBe('草稿 [doge]!');

    app.unmount();
    flushDeferredDisposals();
    assertZeroLeaks(mock);

    // 2. End-to-end CommentComposer: postStatus='sending' must NOT blur host editor (was broken by disabled: isSending).
    const host2 = createMockHostTextInput(80);
    g.__lim_text_input = host2.api;
    const overlay = createTsOverlayStore(() => ({ ok: true }));
    const discussion = createDiscussionStore({
      emitIntent: () => ({ ok: true }),
      overlay,
    });
    const baseProj = (postStatus: DiscussionProjection['postStatus']): DiscussionProjection => ({
      frame: { x: 0, y: 0, width: 390, height: 844, top: 44, bottom: 0 },
      targetKey: 'video:BV1SEND',
      authenticated: true,
      showCommentBadges: true,
      sort: 'hot',
      total: 0,
      closed: false,
      commentsError: null,
      commentsMoreError: null,
      pinned: null,
      items: [],
      loading: false,
      pending: false,
      appending: false,
      hasMore: false,
      focused: null,
      thread: null,
      emotes: { packages: [], recent: [], loading: false, error: false },
      postStatus,
      postSeq: 0,
      issues: [],
    });
    discussion.sync(baseProj('idle'));
    discussion.setDraft('video:BV1SEND', '你好 [doge]');

    openCommentComposer({
      overlay,
      store: discussion,
      target: { targetKey: 'video:BV1SEND' },
      palette: paletteSig,
      reduced: reducedSig,
      coarse: () => true,
      interactions: interactions.registry,
    });
    const activeOverlay = overlay.active();
    expect(activeOverlay?.kind).toBe('composer');
    if (activeOverlay?.kind !== 'composer') {
      throw new Error('expected composer overlay');
    }

    const composerApp = mountLimApp((s) => activeOverlay.render(s, () => overlay.dismiss()), {
      viewport: 0,
      root,
    });
    flushAll();

    expect(host2.focusCalls).toHaveLength(1);
    expect(host2.focusCalls[0]!.options).toMatchObject({
      multiline: true,
      richEmotes: true,
      sending: false,
    });
    expect(host2.blurCalls).toEqual([]);

    const otherOverlay = createTsOverlayStore(() => ({ ok: true }));
    expect(insertActiveCommentComposerEmote(otherOverlay, '[滑稽]')).toBe(false);
    expect(eraseActiveCommentComposerEmote(otherOverlay)).toBe(false);
    expect(discussion.getDraft('video:BV1SEND')).toBe('你好 [doge]');

    // Transition to postStatus='sending': host editor MUST stay focused and receive sending=true + richEmotes=true!
    const detachBeforeSend = host2.detachCalls.length;
    discussion.sync(baseProj('sending'));
    flushAll();
    expect(host2.blurCalls).toEqual([]);
    expect(host2.detachCalls).toHaveLength(detachBeforeSend);
    expect(host2.focusCalls).toHaveLength(2);
    expect(host2.focusCalls[1]!.options).toMatchObject({
      multiline: true,
      richEmotes: true,
      sending: true,
    });

    // Emote insert & erase callbacks are blocked while sending.
    expect(insertActiveCommentComposerEmote(overlay, '[滑稽]')).toBe(true);
    expect(eraseActiveCommentComposerEmote(overlay)).toBe(true);
    flushAll();
    expect(discussion.getDraft('video:BV1SEND')).toBe('你好 [doge]');

    // Failure returns sending=false without losing focus or draft.
    discussion.sync(baseProj('failed'));
    flushAll();
    expect(host2.blurCalls).toEqual([]);
    expect(host2.focusCalls).toHaveLength(3);
    expect(host2.focusCalls[2]!.options).toMatchObject({
      richEmotes: true,
      sending: false,
    });

    composerApp.unmount();
    flushDeferredDisposals();
    expect(eraseActiveCommentComposerEmote(overlay)).toBe(false);
    assertZeroLeaks(mock);
  });
});
