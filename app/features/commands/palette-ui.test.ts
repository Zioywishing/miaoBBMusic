import { afterEach, describe, expect, test } from 'bun:test';
import type {
  LimCoreGlobal,
  NodeHandle,
  ReactivePictureHandle,
  TaffyStyleFull,
} from '@lim/ui-core';
import { flushAll, flushDeferredDisposals, mountLimApp, signal } from '@lim/signals-runtime';
import {
  resetA11yRegistry,
  type LimA11yGlobal,
  type LimA11yNodeSpec,
  type LimTextGlobal,
  type ParagraphSpec,
} from '@lim/signals-widgets';
import { createStrictMockLimCore } from '../../../lim/bindings/js/signals-runtime/tests/mockLimCore';
import type { CommandPaletteHostFacts } from '../../contracts/player';
import { createAppInteractions } from '../../native/interactions';
import { resetMockTweens } from '../../native/motion';
import type { LimScrollGlobal } from '../../native/scroll';
import { setTestUiIntentSink, type PaletteActionIntent } from '../../native/uiIntents';
import { HIT_TARGET_MIN, LIGHT_PALETTE, type ThemePalette } from '../../theme/tokens';
import {
  CommandPaletteView,
  buildResolvedPaletteItems,
  matchesPaletteDirectJump,
  type CommandPaletteController,
} from './CommandPaletteView';
import {
  ShortcutHelpView,
  buildShortcutHelpGroups,
  type ShortcutHelpController,
} from './ShortcutHelpView';

interface TestGlobals {
  __lim_core?: LimCoreGlobal | undefined;
  __lim_a11y?: LimA11yGlobal | undefined;
  __lim_text?: LimTextGlobal | undefined;
  __lim_scroll?: LimScrollGlobal | undefined;
}

const g = globalThis as unknown as TestGlobals;

function baseFacts(overrides: Partial<CommandPaletteHostFacts> = {}): CommandPaletteHostFacts {
  return {
    openSeq: 1,
    playing: true,
    stage: true,
    live: false,
    paused: false,
    canNext: true,
    audioStream: false,
    audioFocus: false,
    showDanmaku: true,
    showSubtitles: true,
    liveChatEnabled: true,
    danmakuEnabled: true,
    subtitlesEnabled: false,
    hasTimer: false,
    stopAt: null,
    queueCount: 3,
    hasActivePlugins: false,
    ...overrides,
  };
}

function setupHarness() {
  const mock = createStrictMockLimCore();
  g.__lim_core = mock.core;
  const root = mock.core.engine.createViewport(0, { width: 1280, height: 800 }, 1.0);
  const interactions = createAppInteractions();

  const a11yByNode = new Map<NodeHandle, LimA11yNodeSpec>();
  g.__lim_a11y = {
    setNode(handle, spec) {
      a11yByNode.set(handle, spec);
    },
    removeNode(handle) {
      a11yByNode.delete(handle);
    },
    setFocus() {},
    setTitle() {},
    announce() {},
    isActive: () => true,
    nodeCount: () => a11yByNode.size,
    setActionHandler() {},
  };

  const textsByNode = new Map<NodeHandle, string>();
  let nextPara = 1;
  g.__lim_text = {
    bindParagraph(node, spec: ParagraphSpec) {
      textsByNode.set(node, spec.text);
      const picture = mock.core.skia.recordPicture([]) as unknown as ReactivePictureHandle;
      return { id: nextPara++, picture, width: 100, height: 20 };
    },
    updateParagraph(_id, node, spec: ParagraphSpec) {
      textsByNode.set(node, spec.text);
      const picture = mock.core.skia.recordPicture([]) as unknown as ReactivePictureHandle;
      return { picture, width: 100, height: 20 };
    },
    destroyParagraph() {},
  };

  let scrollOffset: readonly [number, number] = [0, 0];
  const scrollOffsets: Array<readonly [number, number]> = [];
  let nextScrollId = 1;
  g.__lim_scroll = {
    create(_slot, cfg) {
      scrollOffset = cfg?.initialOffset ?? [0, 0];
      return nextScrollId++;
    },
    setBounds() {},
    scrollTo(_id, offset) {
      scrollOffset = offset;
      scrollOffsets.push(offset);
    },
    animateTo(_id, offset) {
      scrollOffset = offset;
      scrollOffsets.push(offset);
    },
    cancel() {},
    offset() {
      return scrollOffset;
    },
    destroy() {},
  };

  const findByLabel = (label: string): NodeHandle | undefined => {
    for (const [node, spec] of a11yByNode.entries()) {
      if (spec.label === label && mock.core.engine.containsNode(node)) {
        return node;
      }
    }
    return undefined;
  };

  const assertZeroLeaks = () => {
    expect(mock.core.engine.slotCount()).toBe(0);
    expect(mock.liveEffectCount()).toBe(0);
    expect(mock.liveReactiveCount()).toBe(0);
    expect(mock.livePictureCount()).toBe(0);
  };

  return {
    mock,
    root,
    interactions,
    a11yByNode,
    textsByNode,
    scrollOffsets,
    findByLabel,
    assertZeroLeaks,
  };
}

afterEach(() => {
  setTestUiIntentSink(null);
  resetMockTweens();
  resetA11yRegistry();
  g.__lim_scroll = undefined;
  g.__lim_a11y = undefined;
  g.__lim_text = undefined;
  g.__lim_core = undefined;
});

describe('CommandPalette direct jump and keyboard.ts palette filtering', () => {
  test('recognizes BV/av/ep/ss/live/UID and bilibili URLs for directJump', () => {
    for (const valid of [
      'BV1xx411c7mD',
      'av170001',
      'ep12345',
      'ss9876',
      'live:777',
      'uid:10086',
      'https://www.bilibili.com/video/BV1xx411c7mD?p=2',
      'https://b23.tv/abc123',
    ]) {
      expect(matchesPaletteDirectJump(valid)).toBe(true);
    }
    for (const invalid of ['', '   ', '晴天', 'settings', 'BV1']) {
      expect(matchesPaletteDirectJump(invalid)).toBe(false);
    }
  });

  test('reuses keyboard.ts palette() and filters by keyword with literal search fallbacks', () => {
    const all = buildResolvedPaletteItems(baseFacts(), '');
    expect(all.some((i) => i.label === '前往首页')).toBe(true);
    expect(all.some((i) => i.label === '暂停播放' && i.shortcutHint === 'Space')).toBe(true);
    expect(all.some((i) => i.label === '查看快捷键说明' && i.shortcutHint === '?')).toBe(true);

    const filtered = buildResolvedPaletteItems(baseFacts(), 'settings');
    expect(
      filtered.some((i) => i.intent.op === 'executeRoute' && i.intent.route === 'settings'),
    ).toBe(true);
    expect(filtered.some((i) => i.intent.op === 'literalSearch' && i.intent.tab === 'video')).toBe(
      true,
    );
    expect(filtered.some((i) => i.label === '前往首页')).toBe(false);

    const bvItems = buildResolvedPaletteItems(baseFacts(), 'BV1xx411c7mD');
    expect(bvItems[0]?.intent).toEqual({
      kind: 'paletteAction',
      op: 'directJump',
      query: 'BV1xx411c7mD',
    });
  });
});

describe('CommandPaletteView keyboard routing, auto-focus, and B1/B2 edit-key isolation', () => {
  test('auto-focuses TextInput, navigates with Up/Down, executes on Enter, and never intercepts editing keys', () => {
    const h = setupHarness();
    const openSig = signal(true);
    const factsSig = signal(baseFacts({ openSeq: 1 }));
    const palette = signal<ThemePalette>(LIGHT_PALETTE);
    const reduced = signal(true);
    const vw = signal(1280);
    const vh = signal(800);
    const actions: PaletteActionIntent[] = [];
    let closedCount = 0;
    let helpOpened = 0;
    let ctrl: CommandPaletteController | null = null;

    const app = mountLimApp(
      (scope) =>
        CommandPaletteView(scope, {
          open: openSig,
          facts: factsSig,
          palette,
          interactions: h.interactions.registry,
          reduced,
          viewportWidth: vw,
          viewportHeight: vh,
          onClose: () => {
            closedCount++;
            openSig(false);
          },
          onAction: (intent) => actions.push(intent),
          onOpenHelp: () => helpOpened++,
          onController: (c) => {
            ctrl = c;
          },
        }),
      { viewport: 0, root: h.root },
    );

    expect(ctrl).not.toBeNull();
    expect(ctrl!.focused()).toBe(true);
    expect(ctrl!.textInput()).not.toBeNull();
    expect(ctrl!.selectedIndex()).toBe(0);

    // Every command row meets >= 44 dp hit target requirement.
    const homeRow = h.findByLabel('前往首页')!;
    expect(homeRow).toBeDefined();
    expect((h.mock.getNodeStyle(homeRow) as TaffyStyleFull).minSize.height).toEqual(
      h.mock.core.taffy.Dimension.length(HIT_TARGET_MIN),
    );

    // B1/B2 guard: editing keys MUST return false and stay on <TextInput>!
    for (const editKey of ['Left', 'Right', 'Backspace', 'Delete', 'SelectAll', 'Home', 'End']) {
      expect(ctrl!.handleKey(editKey)).toBe(false);
    }
    expect(ctrl!.selectedIndex()).toBe(0);
    expect(closedCount).toBe(0);

    // Typing through TextInput directly updates query and filters list!
    ctrl!.textInput()!.applyAction('insertText', '云端');
    flushAll();
    expect(ctrl!.query()).toBe('云端');
    expect(ctrl!.items().some((i) => i.label.includes('云端'))).toBe(true);

    // Backspace edits TextInput cleanly (not swallowed by palette).
    ctrl!.textInput()!.applyAction('deleteBackward');
    flushAll();
    expect(ctrl!.query()).toBe('云');

    // Clear and navigate with Down/Up, verifying scroll-into-view and wrap-around.
    ctrl!.setQuery('');
    flushAll();
    expect(ctrl!.handleKey('Down')).toBe(true);
    expect(ctrl!.selectedIndex()).toBe(1);
    expect(ctrl!.handleKey('Up')).toBe(true);
    expect(ctrl!.selectedIndex()).toBe(0);
    expect(ctrl!.handleKey('Up')).toBe(true);
    expect(ctrl!.selectedIndex()).toBe(ctrl!.items().length - 1);
    expect(h.scrollOffsets.length).toBeGreaterThan(0);

    // Move back to index 0 ('前往首页') and press Enter -> emits executeRoute & closes!
    expect(ctrl!.handleKey('Down')).toBe(true);
    expect(ctrl!.selectedIndex()).toBe(0);
    expect(ctrl!.handleKey('Enter')).toBe(true);
    flushAll();
    expect(closedCount).toBe(1);
    expect(openSig()).toBe(false);
    expect(actions[0]).toEqual({ kind: 'paletteAction', op: 'executeRoute', route: 'home' });

    // Re-open with incremented openSeq: auto-focuses again, clicking '查看快捷键说明' opens help.
    factsSig(baseFacts({ openSeq: 2 }));
    openSig(true);
    flushAll();
    expect(ctrl!.focused()).toBe(true);
    expect(ctrl!.query()).toBe('');
    const helpRow = h.findByLabel('查看快捷键说明')!;
    expect(helpRow).toBeDefined();
    expect(h.interactions.bridge.dispatchNodeClick(helpRow)).toBe(true);
    flushAll();
    expect(actions[actions.length - 1]).toEqual({ kind: 'paletteAction', op: 'openHelp' });
    expect(helpOpened).toBe(1);
    expect(openSig()).toBe(false);

    // Re-open and press Escape -> closes without emitting any intent.
    const actionsBeforeEsc = actions.length;
    factsSig(baseFacts({ openSeq: 3 }));
    openSig(true);
    flushAll();
    expect(ctrl!.handleKey('Escape')).toBe(true);
    flushAll();
    expect(openSig()).toBe(false);
    expect(actions.length).toBe(actionsBeforeEsc);

    app.unmount();
    flushDeferredDisposals();
    h.assertZeroLeaks();
  });
});

describe('ShortcutHelpView grouped shortcut table and Escape close', () => {
  test('renders grouped shortcuts from keyboard.ts help() and closes on Escape or button click', () => {
    const groups = buildShortcutHelpGroups();
    expect(groups.length).toBe(4);
    const totalEntries = groups.reduce((acc, grp) => acc + grp.entries.length, 0);
    expect(totalEntries).toBeGreaterThanOrEqual(20);

    const h = setupHarness();
    const openSig = signal(true);
    const palette = signal<ThemePalette>(LIGHT_PALETTE);
    const reduced = signal(true);
    const vw = signal(1280);
    const vh = signal(800);
    let closed = 0;
    let ctrl: ShortcutHelpController | null = null;

    const app = mountLimApp(
      (scope) =>
        ShortcutHelpView(scope, {
          open: openSig,
          palette,
          interactions: h.interactions.registry,
          reduced,
          viewportWidth: vw,
          viewportHeight: vh,
          onClose: () => {
            closed++;
            openSig(false);
          },
          onController: (c) => {
            ctrl = c;
          },
        }),
      { viewport: 0, root: h.root },
    );

    const renderedTexts = Array.from(h.textsByNode.values());
    expect(renderedTexts).toContain('快捷键说明');
    expect(renderedTexts).toContain('播放控制');
    expect(renderedTexts).toContain('Space / K');
    expect(renderedTexts).toContain('播放 / 暂停');

    // Escape closes cleanly.
    expect(ctrl!.handleKey('ArrowDown')).toBe(false);
    expect(ctrl!.handleKey('Escape')).toBe(true);
    flushAll();
    expect(closed).toBe(1);
    expect(openSig()).toBe(false);

    // Re-open and click close button.
    openSig(true);
    flushAll();
    const closeBtn = h.findByLabel('关闭快捷键说明')!;
    expect(closeBtn).toBeDefined();
    expect(h.interactions.bridge.dispatchNodeClick(closeBtn)).toBe(true);
    flushAll();
    expect(closed).toBe(2);

    app.unmount();
    flushDeferredDisposals();
    h.assertZeroLeaks();
  });
});
