import { afterEach, describe, expect, test } from 'bun:test';
import { flushAll, mountLimApp, signal, type MountedLimApp } from '@lim/signals-runtime';
import type {
  Dim,
  DrawOp,
  LimCoreGlobal,
  Matrix3,
  NodeHandle,
  ReactivePictureHandle,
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
import type { TextInputInstance } from '../../components';
import type { PageFrame } from '../../contracts/page';
import type {
  SettingsBlockKeyword,
  SettingsBlockUp,
  SettingsDiagnosticsProjection,
  SettingsProjection,
} from '../../contracts/settings';
import type { LimMediaImageGlobal } from '../../native/mediaImage';
import type { LimMotionGlobal } from '../../native/motion';
import { clearPrimaryScrolls, getPrimaryScrollId, type LimScrollGlobal } from '../../native/scroll';
import {
  EMPTY_TEXT_EDIT_EFFECTS,
  clearTextInputHostListeners,
  dispatchTextInputHostEvent,
  type LimTextInputGlobal,
  type TextEditingSnapshot,
  type TextInputHostFocusOptions,
} from '../../native/textInput';
import { emitUiIntent, setTestUiIntentSink, type UiIntent } from '../../native/uiIntents';
import { createTsOverlayStore } from '../../stores/overlay';
import {
  Settings,
  createSettingsStore,
  formatDiagnosticsSummary,
  formatDiagnosticsView,
  normalizeBlockUpMid,
  normalizeSettingsSection,
  validateBlockKeyword,
  validateBlockRegex,
  validateBlockUpMid,
} from '../../stores/settings';
import { DARK_PALETTE, LIGHT_PALETTE, color4f, edgeMargin } from '../../theme/tokens';
import { SETTINGS_ACCOUNT_CARD_HEIGHT, SETTINGS_HUB_ROW_HEIGHT } from './sections/shared';
import { SettingsView, mountSettingsPage, type SettingsPageAddress } from './view';

interface TestGlobals {
  __lim_core?: LimCoreGlobal | undefined;
  __lim_host_io?: LimHostIoGlobal | undefined;
  __lim_a11y?: LimA11yGlobal | undefined;
  __lim_scroll?: LimScrollGlobal | undefined;
  __lim_motion?: LimMotionGlobal | undefined;
  __lim_media_image?: LimMediaImageGlobal | undefined;
  __lim_text_input?: LimTextInputGlobal | undefined;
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

function makeFrame(width: number, height: number): PageFrame {
  const edge = edgeMargin(width);
  const rail = width > 750 ? 60 + edge : 0;
  const left = edge + rail;
  const maxContent = width < 1280 ? 768 : 832;
  const available = Math.max(1, width - left - edge);
  const contentWidth = Math.min(available, maxContent);
  const x = left + (available - contentWidth) / 2;
  const top = 56;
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

function makeProjection(overrides: Partial<SettingsProjection> = {}): SettingsProjection {
  return {
    section: '',
    signed: false,
    name: '',
    uid: '0',
    avatarAsset: '',
    pending: false,
    coarse: false,
    forceDark: false,
    mediaCacheBytes: null,
    rulesCount: null,
    diagnostics: null,
    blocklist: null,
    ...overrides,
  };
}

function makeDiagnostics(
  overrides: Partial<SettingsDiagnosticsProjection> = {},
): SettingsDiagnosticsProjection {
  return {
    ready: true,
    checking: false,
    hasSummary: true,
    appName: 'MiaoBili',
    fallbackName: 'MiaoBili 预览版',
    appVersion: '0.4.1',
    platform: 'linux',
    arch: 'x86_64',
    buildVersion: '0.4.1-beta',
    buildCommit: 'abc1234',
    buildChannel: 'beta',
    isAndroid: false,
    plugins: [
      { name: 'Prism', version: 'v1.2.0', enabled: true },
      { name: 'Lyrics', version: 'V0.9.1', enabled: false },
    ],
    pluginCount: 2,
    counts: [3, 42, 128, 5, 1, 9],
    storageBytes: 18_400_000,
    ...overrides,
  };
}

interface SpringCallRecord {
  readonly id: number;
  readonly target: number;
  readonly snapped: boolean;
}

interface TestHarness {
  readonly mock: ReturnType<typeof createStrictMockLimCore>;
  readonly root: NodeHandle;
  readonly interactions: InteractionRegistry;
  readonly a11yNodes: Map<NodeHandle, LimA11yNodeSpec>;
  readonly activeScrolls: Set<number>;
  readonly activeSprings: Set<number>;
  readonly activeElastics: Set<number>;
  readonly activeTweens: Set<number>;
  readonly activeMediaBindings: Set<number>;
  readonly activeCapabilities: Map<NodeHandle, number>;
  readonly springCalls: SpringCallRecord[];
  readonly tweenCalls: SpringCallRecord[];
  findA11yNodes(predicate: (spec: LimA11yNodeSpec) => boolean): NodeHandle[];
  walkSubtree(node: NodeHandle): NodeHandle[];
  allTexts(): string[];
  cleanup(): void;
}

function setupHarness(width = 800, height = 900): TestHarness {
  const mock = createStrictMockLimCore();
  g.__lim_core = mock.core;
  const root = mock.core.engine.createViewport(1, { width, height }, 2);

  const a11yNodes = new Map<NodeHandle, LimA11yNodeSpec>();
  const activeCapabilities = new Map<NodeHandle, number>();
  const activeScrolls = new Set<number>();
  const activeSprings = new Set<number>();
  const activeElastics = new Set<number>();
  const activeTweens = new Set<number>();
  const activeMediaBindings = new Set<number>();
  const springCalls: SpringCallRecord[] = [];
  const tweenCalls: SpringCallRecord[] = [];

  let nextScrollId = 1;
  let nextSpringId = 1;
  let nextElasticId = 1;
  let nextTweenId = 1;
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

  const springSlots = new Map<number, Parameters<LimMotionGlobal['createSpring']>[0]>();
  const elasticSlots = new Map<
    number,
    {
      readonly slot: Parameters<LimMotionGlobal['createElastic']>[0];
      readonly px: number;
      readonly py: number;
    }
  >();

  function writeElasticMatrix(id: number, sx: number, sy: number, tx: number, ty: number): void {
    const rec = elasticSlots.get(id);
    if (!rec) return;
    const mat: Matrix3 =
      sx === 1 && sy === 1 && tx === 0 && ty === 0
        ? [1, 0, 0, 0, 1, 0, 0, 0, 1]
        : [sx, 0, rec.px * (1 - sx) + tx, 0, sy, rec.py * (1 - sy) + ty, 0, 0, 1];
    mock.core.engine.setSlot(rec.slot, mat);
  }

  g.__lim_motion = {
    createSpring(slot, params) {
      const id = nextSpringId++;
      activeSprings.add(id);
      springSlots.set(id, slot);
      if (params.initial !== undefined) {
        mock.core.engine.setSlot(slot, params.initial);
      }
      return id;
    },
    setSpringTarget(id, target) {
      springCalls.push({ id, target, snapped: false });
      const slot = springSlots.get(id);
      if (slot) mock.core.engine.setSlot(slot, target);
    },
    snapSpring(id, value) {
      springCalls.push({ id, target: value, snapped: true });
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
      writeElasticMatrix(id, sx, sy, tx, ty);
    },
    impulseElastic() {},
    snapElastic(id, sx, sy, tx, ty) {
      writeElasticMatrix(id, sx, sy, tx, ty);
    },
    destroyElastic(id) {
      activeElastics.delete(id);
      elasticSlots.delete(id);
    },
    createScalarTween(slot, params) {
      const id = nextTweenId++;
      activeTweens.add(id);
      springSlots.set(id, slot);
      if (params?.initial !== undefined) {
        mock.core.engine.setSlot(slot, params.initial);
      }
      return id;
    },
    startScalarTween(id, target) {
      tweenCalls.push({ id, target, snapped: false });
      const slot = springSlots.get(id);
      if (slot) mock.core.engine.setSlot(slot, target);
      return 1;
    },
    snapScalarTween(id, value) {
      tweenCalls.push({ id, target: value, snapped: true });
      const slot = springSlots.get(id);
      if (slot) mock.core.engine.setSlot(slot, value);
    },
    createMatrixTween(slot, params) {
      const id = nextTweenId++;
      activeTweens.add(id);
      elasticSlots.set(id, { slot, px: params?.pivot?.[0] ?? 0, py: params?.pivot?.[1] ?? 0 });
      const [sx, sy, tx, ty] = params?.initial ?? [1, 1, 0, 0];
      writeElasticMatrix(id, sx, sy, tx, ty);
      return id;
    },
    startMatrixTween(id, target) {
      const [sx, sy, tx, ty] = target;
      writeElasticMatrix(id, sx, sy, tx, ty);
      return 1;
    },
    snapMatrixTween(id, value) {
      const [sx, sy, tx, ty] = value;
      writeElasticMatrix(id, sx, sy, tx, ty);
    },
    setMatrixTweenPivot() {},
    cancelTween() {},
    destroyTween(id) {
      activeTweens.delete(id);
      springSlots.delete(id);
      elasticSlots.delete(id);
    },
    createClock: () => 0,
    setClockRunning() {},
    destroyClock() {},
    isActive: () => false,
    hasActiveAnimations: () => false,
  };

  g.__lim_media_image = {
    bind(_node, _assetKey, _role, _imageSlot, _alphaSlot, _opts) {
      const id = nextMediaId++;
      activeMediaBindings.add(id);
      const picture = mock.core.skia.recordPicture([]) as unknown as ReactivePictureHandle;
      return { id, picture };
    },
    update(id) {
      return activeMediaBindings.has(id);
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
      if (predicate(spec)) matches.push(node);
    }
    return matches;
  }

  function allTexts(): string[] {
    const out: string[] = [];
    for (const spec of a11yNodes.values()) {
      if (spec.label !== undefined && spec.label.length > 0) {
        out.push(spec.label);
      }
      if (spec.value !== undefined && String(spec.value).length > 0) {
        out.push(String(spec.value));
      }
    }
    return out;
  }

  function cleanup(): void {
    setTestUiIntentSink(null);
    clearPrimaryScrolls();
    clearTextInputHostListeners();
    interactions.clearAll();
    resetA11yRegistry();
    g.__lim_text_input = undefined;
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
    activeSprings,
    activeElastics,
    activeTweens,
    activeMediaBindings,
    activeCapabilities,
    springCalls,
    tweenCalls,
    findA11yNodes,
    walkSubtree,
    allTexts,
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

// ---------------------------------------------------------------------------
// 1. Store & Regex Validation Unit Tests
// ---------------------------------------------------------------------------

describe('SettingsStore & blocklist regex validation', () => {
  test('normalizes all 9 section identifiers and aliases', () => {
    expect(normalizeSettingsSection('')).toBe('hub');
    expect(normalizeSettingsSection('hub')).toBe('hub');
    expect(normalizeSettingsSection('unknown')).toBe('hub');
    expect(normalizeSettingsSection(undefined)).toBe('hub');
    expect(normalizeSettingsSection('appearance')).toBe('appearance');
    expect(normalizeSettingsSection('content')).toBe('content');
    expect(normalizeSettingsSection('playback')).toBe('playback');
    expect(normalizeSettingsSection('storage')).toBe('storage');
    expect(normalizeSettingsSection('backup')).toBe('backup');
    expect(normalizeSettingsSection('shortcuts')).toBe('shortcuts');
    expect(normalizeSettingsSection('diagnostics')).toBe('diagnostics');
    expect(normalizeSettingsSection('about')).toBe('diagnostics');
    expect(normalizeSettingsSection('blocklist')).toBe('blocklist');
  });

  test('derives values solely from Settings.projected, handles forceDark/overlay/reset, and guards pending/unknown keys', () => {
    const intents: UiIntent[] = [];
    const overlay = createTsOverlayStore((i) => intents.push(i));
    const owner = new Settings({ emitIntent: (i) => intents.push(i), overlay });
    const store = owner.page;

    expect(store.section()).toBe('hub');
    expect(store.account()).toEqual({
      signed: false,
      name: '登录',
      subtitle: '登录后同步账号数据',
      uid: '0',
      avatarAsset: '',
    });
    expect(store.themeMode()).toBe('light');
    expect(store.themeLabel()).toBe('浅色');

    // Single-source: Settings.invalidate & Settings.stage directly drive store.values()
    owner.invalidate({ followSystem: true, glassMode: 'liquid' });
    const maxU64 = '18446744073709551615';
    store.sync({
      projection: makeProjection({
        section: 'blocklist',
        signed: true,
        name: '   ',
        uid: maxU64,
        avatarAsset: 'm:42',
        mediaCacheBytes: 1_500_000,
        rulesCount: 7,
        blocklist: { ready: true, keywords: [], ups: [] },
      }),
      loading: false,
    });

    expect(store.section()).toBe('blocklist');
    expect(store.account()).toEqual({
      signed: true,
      name: '我的账号',
      subtitle: `UID ${maxU64}`,
      uid: maxU64,
      avatarAsset: 'm:42',
    });
    expect(store.themeMode()).toBe('system');
    expect(store.themeLabel()).toBe('跟随系统');
    expect(store.glassMode()).toBe('liquid');
    expect(store.glassModeLabel()).toBe('液态玻璃 · 质量');
    expect(store.cacheLabel()).toBe('1.5 MB');

    // Staged write immediately reflects in store.values() without duplicating state
    owner.stage({ kind: 'page', generation: 1, ticket: 1 }, { glassMode: 'blur' });
    expect(store.glassMode()).toBe('blur');
    expect(store.glassModeLabel()).toBe('高斯模糊');

    // Local blocklist state is retained across same-section updates; forceDark overlays themeMode
    store.setDraftPattern('广告');
    store.setDraftIsRegex(true);
    store.toggleShowAllKeywords();
    store.toggleShowAllUps();
    owner.invalidate({ themeMode: 'light' });
    store.sync({
      projection: makeProjection({
        section: 'blocklist',
        signed: true,
        name: '测试用户',
        uid: '42',
        forceDark: true,
        blocklist: { ready: true, keywords: [], ups: [] },
      }),
    });
    expect(store.themeMode()).toBe('dark');
    expect(owner.values.themeMode).toBe('light');
    expect(store.draftPattern()).toBe('广告');
    expect(store.draftIsRegex()).toBeTrue();
    expect(store.showAllKeywords()).toBeTrue();
    expect(store.showAllUps()).toBeTrue();

    // Switching section resets local blocklist state
    store.sync({
      projection: makeProjection({ section: 'hub', pending: true }),
    });
    expect(store.section()).toBe('hub');
    expect(store.draftPattern()).toBe('');
    expect(store.draftIsRegex()).toBeFalse();
    expect(store.showAllKeywords()).toBeFalse();
    expect(store.showAllUps()).toBeFalse();

    // Pending blocks mutating actions and rejects unknown setting keys
    store.logout();
    store.selectTheme('dark');
    store.updateSetting('showComments', false);
    store.openSelectMenu('glassMode');
    store.importBackup();
    store.exportBackup();
    store.clearCache();
    expect(intents).toEqual([]);
    expect(overlay.isOpen()).toBeFalse();

    // Non-pending rejects unknown setting key
    store.sync({ projection: makeProjection({ section: 'hub', pending: false }) });
    store.updateSetting('__proto__', true);
    store.updateSetting('arbitraryEvilKey', 'x');
    expect(intents).toEqual([]);

    // Overlay-backed select menu, confirm dialogs, and block-UP UID input
    store.sync({
      projection: makeProjection({
        section: 'storage',
        mediaCacheBytes: 2_000_000,
        blocklist: { ready: true, keywords: [], ups: [{ mid: '42', name: 'Existing' }] },
      }),
    });
    store.openSelectMenu('glassMode', [10, 20, 120, 36]);
    expect(overlay.activeKind()).toBe('menu');
    expect(overlay.selectMenu(1)).toBeTrue();
    expect(intents).toContainEqual({ kind: 'settingsUpdate', key: 'glassMode', value: 'liquid' });

    intents.length = 0;
    store.logout();
    expect(overlay.activeKind()).toBe('confirm');
    expect(overlay.confirmActive()).toBeTrue();
    expect(intents).toContainEqual({ kind: 'settingsAction', op: 'logout' });

    intents.length = 0;
    store.clearCache();
    expect(overlay.activeKind()).toBe('confirm');
    expect(overlay.confirmActive()).toBeTrue();
    expect(intents).toContainEqual({ kind: 'settingsAction', op: 'clearCache' });

    intents.length = 0;
    store.addBlockUp();
    expect(overlay.activeKind()).toBe('input');
    expect(overlay.submitInput('abc')).toBe('请输入有效的正整数 UID');
    expect(overlay.submitInput('0')).toBe('请输入有效的正整数 UID');
    expect(overlay.submitInput('42')).toBe('该 UP 主已在屏蔽列表中');
    expect(overlay.submitInput(' 007788 ')).toBeNull();
    expect(intents).toContainEqual({ kind: 'settingsAction', op: 'addBlockUp', mid: '7788' });

    // normalizeBlockUpMid & validateBlockUpMid edge cases
    expect(normalizeBlockUpMid('00042')).toBe('42');
    expect(normalizeBlockUpMid('18446744073709551615')).toBe('18446744073709551615');
    expect(normalizeBlockUpMid('18446744073709551616')).toBeNull();
    expect(validateBlockUpMid('', [])).toBe('请输入 UP 主 UID');

    // store.reset() resets page projection state without clearing persisted preference values
    store.reset();
    expect(store.section()).toBe('hub');
    expect(store.signed()).toBeFalse();
    expect(store.mediaCacheBytes()).toBeNull();
    expect(store.cacheLabel()).toBeNull();
    expect(store.blocklist()).toBeNull();
    expect(store.diagnostics()).toBeNull();
    expect(owner.values.themeMode).toBe('light');
  });

  test('formats diagnostics rows and copy summary with formatDecimalBytes/formatBinaryBytes', () => {
    const desktopProj = makeDiagnostics({
      appName: 'MiaoMusic',
      fallbackName: '测试版',
      appVersion: '1',
      platform: 'linux',
      arch: 'x86_64',
      buildVersion: '2',
      buildCommit: 'abc',
      buildChannel: 'debug',
      isAndroid: false,
      plugins: [{ name: '插件', version: 'V1', enabled: false }],
      pluginCount: 1,
      counts: [10, 2, 3, 4, 5, 6],
      storageBytes: 1000,
    });
    const desktop = formatDiagnosticsView(desktopProj);
    expect(desktop.rows).toEqual([
      ['应用版本', '测试版 v2 · abc'],
      ['运行平台', 'Desktop · LIM'],
      ['已安装插件（1）', '插件 v1（已停用）'],
      [
        '本地数据概览',
        '收藏夹 10 · 收藏视频 2 · 历史记录 3 · 片段书签 4 · 音频场景 5 · 本地歌词 6 · 缓存 1 KB',
      ],
    ]);

    const summary = formatDiagnosticsSummary(desktopProj);
    expect(summary).toContain('测试版 v2 · abc · linux · x86_64');
    expect(summary).toContain('已安装插件 1 个：插件 v1（已停用）');
    expect(summary).toContain('收藏夹 10');
    expect(summary).toContain('1 KB');
    expect(summary).not.toContain('://');

    const androidDebug = formatDiagnosticsView(
      makeDiagnostics({
        appName: 'MiaoBili',
        platform: 'android',
        buildVersion: '0.4.1',
        buildCommit: '',
        buildChannel: 'debug',
        isAndroid: true,
        plugins: [],
      }),
    );
    expect(androidDebug.rows[0]).toEqual(['应用版本', 'MiaoBili v0.4.1 (debug)']);
    expect(androidDebug.rows[1]).toEqual(['运行平台', 'Android']);
    expect(androidDebug.rows[2]).toEqual(['已安装插件', '未安装扩展插件']);
  });

  test('validates all legal and illegal blocklist keywords & regex patterns (1:1 with settings_ui.rs)', () => {
    const existing: readonly SettingsBlockKeyword[] = [
      { id: 'k1', pattern: ' Spam ', isRegex: false },
      { id: 'k2', pattern: '剧透|广告', isRegex: true },
    ];

    // Plain keyword rules
    expect(validateBlockKeyword('   ', false, existing)).toBe('请输入屏蔽词');
    expect(validateBlockKeyword('中'.repeat(81), false, existing)).toBe(
      '屏蔽词长度不能超过 80 个字符',
    );
    expect(validateBlockKeyword('中'.repeat(80), false, existing)).toBeNull();
    expect(validateBlockKeyword('😀'.repeat(80), false, existing)).toBeNull();
    expect(validateBlockKeyword('😀'.repeat(81), false, existing)).toBe(
      '屏蔽词长度不能超过 80 个字符',
    );
    expect(validateBlockKeyword('spam', false, existing)).toBe('该屏蔽规则已存在');
    // Same text allowed when isRegex differs
    expect(validateBlockKeyword(' spam ', true, existing)).toBeNull();
    // Plain rule does not run regex safety checks
    expect(validateBlockKeyword('(a+)+', false, existing)).toBeNull();
    // Duplicate regex detection
    expect(validateBlockKeyword('  剧透|广告 ', true, existing)).toBe('该屏蔽规则已存在');

    // All illegal regex categories aligned with src/settings_ui.rs::regex_error
    const illegalCases: ReadonlyArray<readonly [string, string]> = [
      ['abc\\', '正则表达式结尾缺少转义字符'],
      ['(a)\\1', '正则表达式不支持反向引用'],
      ['\\9', '正则表达式不支持反向引用'],
      ['(?=a)b', '正则表达式不支持环视断言（lookaround）'],
      ['(?!a)b', '正则表达式不支持环视断言（lookaround）'],
      ['(?<=a)b', '正则表达式不支持环视断言（lookaround）'],
      ['(?<!a)b', '正则表达式不支持环视断言（lookaround）'],
      ['abc)', '正则表达式括号不匹配'],
      ['(a+)+', '正则表达式包含存在回溯风险的嵌套量词'],
      ['((a+)b)+', '正则表达式包含存在回溯风险的嵌套量词'],
      ['(a|aa)+', '正则表达式包含存在回溯风险的嵌套量词'],
      ['(?:a+)+', '正则表达式包含存在回溯风险的嵌套量词'],
      ['(a|b){1,3}', '正则表达式包含存在回溯风险的嵌套量词'],
      ['(+abc)', '正则表达式量词缺少作用目标'],
      ['(*abc)', '正则表达式量词缺少作用目标'],
      ['(?abc)', '正则表达式量词缺少作用目标'],
      ['({1,3}abc)', '正则表达式量词缺少作用目标'],
      ['a**', '正则表达式包含嵌套或连续量词'],
      ['a+*', '正则表达式包含嵌套或连续量词'],
      ['a{1,5}+', '正则表达式包含嵌套或连续量词'],
      ['a??', '正则表达式包含嵌套或连续量词'],
      ['a+?+', '正则表达式包含嵌套或连续量词'],
      ['a+{1,3}', '正则表达式包含嵌套或连续量词'],
      ['a{1,200}', '正则重复次数不能超过 100'],
      ['a{101}', '正则重复次数不能超过 100'],
      ['[unclosed', '正则表达式语法无效'],
      ['(unclosed', '正则表达式语法无效'],
      ['*abc', '正则表达式语法无效'],
      ['a{5,2}', '正则表达式语法无效'],
    ];

    for (const [pattern, expectedError] of illegalCases) {
      expect(validateBlockRegex(pattern)).toBe(expectedError);
      expect(validateBlockKeyword(pattern, true, [])).toBe(expectedError);
    }

    // All legal regex patterns aligned with src/settings_ui.rs tests
    const legalCases = [
      '剧透|标题党',
      'BV1[0-9A-Za-z]{9}',
      '^广告.*推广$',
      '测试+?',
      '\\\\1',
      '(?:抽奖|转发)',
      '第[0-9]{1,3}期',
      'a{100}',
      '[a-z+]+',
      '[\\]]+',
      'a{1,3}?',
    ];

    for (const pattern of legalCases) {
      expect(validateBlockRegex(pattern)).toBeNull();
      expect(validateBlockKeyword(pattern, true, [])).toBeNull();
    }
  });
});

// ---------------------------------------------------------------------------
// 2. All 9 Sections Rendering, Exact UiIntents, Themes, ReducedMotion & Leaks
// ---------------------------------------------------------------------------

describe('SettingsView pure TS Signals rendering across all 9 sections', () => {
  test('Hub section: guest & signed account cards, 4 groups, skeleton/count, breakpoint gaps, and all 10 link intents', () => {
    const harness = setupHarness(390, 844);
    activeHarness = harness;

    const width = signal(390);
    const height = signal(844);
    const viewportHeight = signal(844);
    const frame = signal<PageFrame>(makeFrame(390, 844));
    const dark = signal(false);
    const reduced = signal(false);

    const intents: UiIntent[] = [];
    const owner = new Settings({ emitIntent: (i) => intents.push(i) });
    owner.invalidate({ themeMode: 'system' });
    const store = owner.page;
    store.sync({
      projection: makeProjection({
        section: '',
        signed: false,
        rulesCount: null,
      }),
      loading: true,
    });

    activeApp = mountLimApp(
      (scope) =>
        SettingsView(scope, {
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

    // Verify outer ScrollView content padding (compact topPad = frame.y + 4)
    const outerScroll = harness.mock.core.engine.children(harness.root)[0]!;
    const outerContent = harness.mock.core.engine.children(outerScroll)[0]!;
    const padTopCompact = (
      harness.mock.getNodeStyle(outerContent)?.padding?.top as unknown as DimLike | undefined
    )?.value;
    expect(padTopCompact).toBe(makeFrame(390, 844).y + 4);

    // Hub root column gap: 24 below 1280, 32 at >= 1280
    const hubRoot = harness.mock.core.engine.children(outerContent)[0]!;
    const gapNarrow = (
      harness.mock.getNodeStyle(hubRoot)?.gap?.height as unknown as DimLike | undefined
    )?.value;
    expect(gapNarrow).toBe(24);

    // Account card height = 84, radius = 20, light surface
    const accountCardNode = harness.mock.core.engine.children(hubRoot)[0]!;
    expect(dimLength(harness.mock.getNodeStyle(accountCardNode)?.size?.height)).toBe(
      SETTINGS_ACCOUNT_CARD_HEIGHT,
    );
    expect(harness.mock.getNodeVisual(accountCardNode)?.shape).toMatchObject({
      kind: 'SelfRRect',
      radius: 20,
    });
    expect(harness.mock.getNodeVisual(accountCardNode)?.underlay?.[0]).toMatchObject({
      op: 'shape',
      paint: { color: color4f(LIGHT_PALETTE.surface) },
    });

    // Verify 56x13 skeleton exists while rulesCount === null && loading === true
    const hasRulesSkeleton = harness.walkSubtree(hubRoot).some((n) => {
      const st = harness.mock.getNodeStyle(n);
      return dimLength(st?.size?.width) === 56 && dimLength(st?.size?.height) === 13;
    });
    expect(hasRulesSkeleton).toBeTrue();

    // Guest account card click -> go('login')
    const guestBtn = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '登录',
    )[0]!;
    expect(harness.interactions.dispatchClick(guestBtn)).toBeTrue();
    expect(intents.pop()).toEqual({ kind: 'go', route: 'login' });

    // Switch to desktop width >= 1280, dark theme, signed in with 12 rules
    width(1360);
    height(800);
    viewportHeight(800);
    frame(makeFrame(1360, 800));
    dark(true);
    owner.invalidate({ themeMode: 'dark' });
    store.sync({
      projection: makeProjection({
        section: 'hub',
        signed: true,
        name: '喵春',
        uid: '7788',
        avatarAsset: 'm:7788',
        rulesCount: 12,
      }),
      loading: false,
    });
    flushAll();

    const padTopWide = (
      harness.mock.getNodeStyle(outerContent)?.padding?.top as unknown as DimLike | undefined
    )?.value;
    expect(padTopWide).toBe(makeFrame(1360, 800).y + 12);
    const gapWide = (
      harness.mock.getNodeStyle(hubRoot)?.gap?.height as unknown as DimLike | undefined
    )?.value;
    expect(gapWide).toBe(32);
    expect(harness.mock.getNodeVisual(accountCardNode)?.underlay?.[0]).toMatchObject({
      op: 'shape',
      paint: { color: color4f(DARK_PALETTE.surface) },
    });
    expect(harness.activeMediaBindings.size).toBe(1); // signed avatar bound

    // Signed-in left area click -> go('login'); logout button -> settingsAction logout
    const signedAccountBtn = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '喵春' && s.description === 'UID 7788',
    )[0]!;
    const logoutBtn = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '退出',
    )[0]!;
    harness.interactions.dispatchClick(signedAccountBtn);
    harness.interactions.dispatchClick(logoutBtn);
    expect(intents).toEqual([
      { kind: 'go', route: 'login' },
      { kind: 'settingsAction', op: 'logout' },
    ]);
    intents.length = 0;

    // Verify Appearance row displays current theme label and Blocklist row displays '12 条规则'
    const appearanceRow = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '外观',
    )[0]!;
    expect(harness.a11yNodes.get(appearanceRow)?.value).toBe('深色');
    expect(dimLength(harness.mock.getNodeStyle(appearanceRow)?.size?.height)).toBe(
      SETTINGS_HUB_ROW_HEIGHT,
    );

    const blocklistRow = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '屏蔽管理',
    )[0]!;
    expect(harness.a11yNodes.get(blocklistRow)?.value).toBe('12 条规则');

    // Click all 10 hub links across the 4 groups
    const labels = [
      '外观',
      '界面与内容',
      '快捷键说明',
      '播放体验',
      '屏蔽管理',
      '插件管理',
      '存储空间',
      '离线缓存',
      '备份与迁移',
      '关于与诊断',
    ];
    for (const label of labels) {
      const node = harness.findA11yNodes(
        (s) => s.role === A11yRole.Button && s.label === label,
      )[0]!;
      expect(harness.interactions.dispatchClick(node)).toBeTrue();
    }

    expect(intents).toEqual([
      { kind: 'go', route: 'settings', params: { section: 'appearance' } },
      { kind: 'go', route: 'settings', params: { section: 'content' } },
      { kind: 'go', route: 'settings', params: { section: 'shortcuts' } },
      { kind: 'go', route: 'settings', params: { section: 'playback' } },
      { kind: 'go', route: 'settings', params: { section: 'blocklist' } },
      { kind: 'go', route: 'plugins' },
      { kind: 'go', route: 'settings', params: { section: 'storage' } },
      { kind: 'go', route: 'downloads' },
      { kind: 'go', route: 'settings', params: { section: 'backup' } },
      { kind: 'go', route: 'settings', params: { section: 'diagnostics' } },
    ]);
  });

  test('Appearance section: 3-column Grid(gap: 12), split preview card, active border, theme & glass intents', () => {
    const harness = setupHarness(800, 900);
    activeHarness = harness;

    const width = signal(800);
    const height = signal(900);
    const viewportHeight = signal(900);
    const frame = signal<PageFrame>(makeFrame(800, 900));
    const dark = signal(false);
    const reduced = signal(false);

    const intents: UiIntent[] = [];
    const overlay = createTsOverlayStore((i) => intents.push(i));
    const owner = new Settings({ emitIntent: (i) => intents.push(i), overlay });
    owner.invalidate({ themeMode: 'system', glassMode: 'liquid' });
    const store = owner.page;
    store.sync({
      projection: makeProjection({
        section: 'appearance',
      }),
    });

    activeApp = mountLimApp(
      (scope) =>
        SettingsView(scope, {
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

    // Must use Taffy Display.Grid with 3 columns and gap 12
    const gridNodes = harness.walkSubtree(harness.root).filter((n) => {
      return harness.mock.getNodeStyle(n)?.display === harness.mock.core.taffy.Display.Grid;
    });
    expect(gridNodes).toHaveLength(1);
    const gridStyle = harness.mock.getNodeStyle(gridNodes[0]!);
    expect(gridStyle?.gridTemplateColumns).toHaveLength(3);
    expect((gridStyle?.gap?.width as unknown as DimLike | undefined)?.value).toBe(12);

    // Inspect split preview card visual for '跟随系统' (left light surface, right dark surface, radius 15, ink border)
    const systemBtn = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '跟随系统',
    )[0]!;
    const systemPreviewNode = harness.mock.core.engine.children(systemBtn)[0]!;
    const systemVis = harness.mock.getNodeVisual(systemPreviewNode);
    expect(systemVis?.shape).toMatchObject({ kind: 'RRect', radius: 15 });
    expect(systemVis?.underlay?.[0]).toMatchObject({
      op: 'shape',
      paint: { color: color4f(LIGHT_PALETTE.surface) },
    });
    expect(systemVis?.underlay?.[1]).toMatchObject({
      op: 'shape',
      paint: { color: color4f(DARK_PALETTE.surface) },
    });
    const overlayOp = systemVis?.overlay?.[0] as Extract<DrawOp, { op: 'shape' }> | undefined;
    expect(overlayOp?.paint).toMatchObject({
      style: 'Stroke',
      strokeWidth: 2,
      color: color4f(LIGHT_PALETTE.ink),
    });

    // Click all 3 theme cards and the glassMode select trigger
    for (const label of ['跟随系统', '浅色', '深色']) {
      const btn = harness.findA11yNodes((s) => s.role === A11yRole.Button && s.label === label)[0]!;
      harness.interactions.dispatchClick(btn);
    }

    const glassBtn = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '材质',
    )[0]!;
    expect(harness.allTexts()).toContain('液态玻璃 · 质量');
    harness.interactions.dispatchClick(glassBtn);
    expect(overlay.activeKind()).toBe('menu');
    expect(overlay.selectMenu(3)).toBeTrue();

    expect(intents.filter((i) => i.kind !== 'run')).toEqual([
      { kind: 'settingsUpdate', key: 'themeMode', value: 'system' },
      { kind: 'settingsUpdate', key: 'themeMode', value: 'light' },
      { kind: 'settingsUpdate', key: 'themeMode', value: 'dark' },
      { kind: 'settingsUpdate', key: 'glassMode', value: 'blur' },
    ]);
  });

  test('Content & Playback sections: switches, row-click, disabled dependencies, select menus, and reducedMotion', () => {
    const harness = setupHarness(800, 900);
    activeHarness = harness;

    const width = signal(800);
    const height = signal(900);
    const viewportHeight = signal(900);
    const frame = signal<PageFrame>(makeFrame(800, 900));
    const dark = signal(false);
    const reduced = signal(false);

    const intents: UiIntent[] = [];
    const overlay = createTsOverlayStore((i) => intents.push(i));
    const owner = new Settings({ emitIntent: (i) => intents.push(i), overlay });
    owner.invalidate({
      showComments: false,
      showCommentBadges: true,
      showSearchHistory: false,
      showHomeCategories: false,
    });
    const store = owner.page;
    store.sync({
      projection: makeProjection({
        section: 'content',
      }),
    });

    activeApp = mountLimApp(
      (scope) =>
        SettingsView(scope, {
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

    // 7 switches in content section
    const contentSwitches = harness.findA11yNodes((s) => s.role === A11yRole.Switch);
    expect(contentSwitches).toHaveLength(7);

    // showCommentBadges disabled when showComments === false
    const badgesSwitch = harness.findA11yNodes(
      (s) => s.role === A11yRole.Switch && s.label === '评论等级与属地',
    )[0]!;
    expect(harness.a11yNodes.get(badgesSwitch)?.disabled).toBeTrue();
    const badgesRow = harness.mock.core.engine.parent(badgesSwitch)!;
    harness.interactions.dispatchClick(badgesSwitch);
    harness.interactions.dispatchClick(badgesRow);
    expect(intents).toEqual([]);

    // Clicking Switch AND clicking Row both emit settingsUpdate
    const searchHistSwitch = harness.findA11yNodes(
      (s) => s.role === A11yRole.Switch && s.label === '搜索历史',
    )[0]!;
    const searchHistRow = harness.mock.core.engine.parent(searchHistSwitch)!;
    harness.interactions.dispatchClick(searchHistSwitch);
    harness.interactions.dispatchClick(searchHistRow);
    expect(intents).toEqual([
      { kind: 'settingsUpdate', key: 'showSearchHistory', value: true },
      { kind: 'settingsUpdate', key: 'showSearchHistory', value: true },
    ]);
    intents.length = 0;

    // Also verify content-only key from keys.ts (`showHomeCategories`) toggles cleanly
    const homeCatSwitch = harness.findA11yNodes(
      (s) => s.role === A11yRole.Switch && s.label === '首页分类栏',
    )[0]!;
    harness.interactions.dispatchClick(homeCatSwitch);
    expect(intents).toHaveLength(1);
    expect(intents[0]).toMatchObject({
      kind: 'settingsUpdate',
      key: 'showHomeCategories',
      value: true,
    });
    intents.length = 0;

    // Verify reducedMotion snaps Switch tweens instead of animating startScalarTween
    harness.tweenCalls.length = 0;
    owner.invalidate({ showHomeCategories: true });
    flushAll();
    expect(harness.tweenCalls.some((c) => !c.snapped && c.target === 1)).toBeTrue();

    reduced(true);
    flushAll();
    harness.tweenCalls.length = 0;
    owner.invalidate({ showHomeCategories: false });
    flushAll();
    expect(harness.tweenCalls.length).toBeGreaterThan(0);
    expect(harness.tweenCalls.every((c) => c.snapped)).toBeTrue();

    // Switch to playback section: 4 select menus + 11 switches
    owner.invalidate({
      preferredVideoQualityWifi: '2160p',
      preferredVideoQualityCellular: '720p',
      preferredAudioQuality: 'flac',
      preferredLiveQuality: '20000',
      enablePlayQueue: false,
      restoreQueueOnLaunch: true,
    });
    store.sync({
      projection: makeProjection({
        section: 'playback',
      }),
    });
    flushAll();

    const playbackSwitches = harness.findA11yNodes((s) => s.role === A11yRole.Switch);
    expect(playbackSwitches).toHaveLength(11);

    // restoreQueueOnLaunch disabled & forced off when enablePlayQueue === false
    const restoreSwitch = harness.findA11yNodes(
      (s) => s.role === A11yRole.Switch && s.label === '启动时恢复上次播放队列',
    )[0]!;
    expect(harness.a11yNodes.get(restoreSwitch)?.disabled).toBeTrue();
    expect(harness.a11yNodes.get(restoreSwitch)?.toggled).toBeFalse();
    harness.interactions.dispatchClick(restoreSwitch);
    expect(intents).toEqual([]);

    // Click all 4 select buttons, verify displayed labels & TsOverlayStore menu selection -> settingsUpdate
    const expectedSelects: ReadonlyArray<
      readonly [string, string, number, string, string | number]
    > = [
      ['Wi-Fi 默认画质', '最高画质', 3, 'preferredVideoQualityWifi', '1080p'],
      ['流量默认画质', '720P', 5, 'preferredVideoQualityCellular', '480p'],
      ['首选音质', 'Hi-Res 无损', 2, 'preferredAudioQuality', 'high'],
      ['默认直播画质', '4K', 5, 'preferredLiveQuality', 10000],
    ];
    for (const [label, expectedVal, pickIdx] of expectedSelects) {
      expect(harness.allTexts()).toContain(expectedVal);
      const btn = harness.findA11yNodes((s) => s.role === A11yRole.Button && s.label === label)[0]!;
      harness.interactions.dispatchClick(btn);
      expect(overlay.activeKind()).toBe('menu');
      expect(overlay.selectMenu(pickIdx)).toBeTrue();
    }

    // Enable queue -> restoreQueueOnLaunch becomes interactive
    owner.invalidate({ enablePlayQueue: true, restoreQueueOnLaunch: false });
    flushAll();
    const enabledRestore = harness.findA11yNodes(
      (s) => s.role === A11yRole.Switch && s.label === '启动时恢复上次播放队列',
    )[0]!;
    expect(harness.a11yNodes.get(enabledRestore)?.disabled).toBeFalse();
    harness.interactions.dispatchClick(enabledRestore);

    expect(intents.filter((i) => i.kind !== 'run')).toEqual([
      { kind: 'settingsUpdate', key: 'preferredVideoQualityWifi', value: '1080p' },
      { kind: 'settingsUpdate', key: 'preferredVideoQualityCellular', value: '480p' },
      { kind: 'settingsUpdate', key: 'preferredAudioQuality', value: 'high' },
      { kind: 'settingsUpdate', key: 'preferredLiveQuality', value: 10000 },
      { kind: 'settingsUpdate', key: 'restoreQueueOnLaunch', value: true },
    ]);
  });

  test('Storage, Backup, Shortcuts, and Diagnostics sections: loading, error retry, responsive wrap, and exact intents', () => {
    const harness = setupHarness(800, 900);
    activeHarness = harness;

    const width = signal(800);
    const height = signal(900);
    const viewportHeight = signal(900);
    const frame = signal<PageFrame>(makeFrame(800, 900));
    const dark = signal(false);
    const reduced = signal(false);

    const intents: UiIntent[] = [];
    const store = createSettingsStore((i) => intents.push(i), {
      projection: makeProjection({ section: 'storage', mediaCacheBytes: null }),
      loading: true,
    });

    activeApp = mountLimApp(
      (scope) =>
        SettingsView(scope, {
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

    // 1. Storage: loading shows 72x14 skeleton & disabled clearCache
    const hasCacheSkel = harness.walkSubtree(harness.root).some((n) => {
      const st = harness.mock.getNodeStyle(n);
      return dimLength(st?.size?.width) === 72 && dimLength(st?.size?.height) === 14;
    });
    expect(hasCacheSkel).toBeTrue();
    const clearDisabled = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '清理缓存',
    )[0]!;
    expect(harness.a11yNodes.get(clearDisabled)?.disabled).toBeTrue();
    harness.interactions.dispatchClick(clearDisabled);
    expect(intents).toEqual([]);

    // Storage: failed (null & !loading) shows 重新读取 -> refresh
    store.sync({
      projection: makeProjection({ section: 'storage', mediaCacheBytes: null }),
      loading: false,
    });
    flushAll();
    const retryCacheBtn = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '重新读取',
    )[0]!;
    harness.interactions.dispatchClick(retryCacheBtn);
    expect(intents.pop()).toEqual({ kind: 'refresh' });

    // Storage: loaded shows formatted capacity & enables 清理缓存 -> clearCache
    store.sync({
      projection: makeProjection({ section: 'storage', mediaCacheBytes: 24_800_000 }),
      loading: false,
    });
    flushAll();
    expect(harness.allTexts()).toContain('24.8 MB');
    const clearEnabled = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '清理缓存',
    )[0]!;
    expect(harness.a11yNodes.get(clearEnabled)?.disabled).toBeFalse();
    harness.interactions.dispatchClick(clearEnabled);
    expect(intents.pop()).toEqual({ kind: 'settingsAction', op: 'clearCache' });

    // 2. Backup: works even while loading; flips FlexDirection on narrow <= 600
    store.sync({
      projection: makeProjection({ section: 'backup' }),
      loading: true,
    });
    flushAll();
    const outerContent = harness.mock.core.engine.children(
      harness.mock.core.engine.children(harness.root)[0]!,
    )[0]!;
    const backupCard = harness.mock.core.engine.children(outerContent)[0]!;
    const backupFlex = harness.mock.core.engine.children(backupCard)[0]!;
    expect(harness.mock.getNodeStyle(backupFlex)?.flexDirection).toBe(
      harness.mock.core.taffy.FlexDirection.Row,
    );

    width(420);
    frame(makeFrame(420, 900));
    flushAll();
    expect(harness.mock.getNodeStyle(backupFlex)?.flexDirection).toBe(
      harness.mock.core.taffy.FlexDirection.Column,
    );

    const importBtn = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '导入备份',
    )[0]!;
    const exportBtn = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '导出备份',
    )[0]!;
    harness.interactions.dispatchClick(importBtn);
    harness.interactions.dispatchClick(exportBtn);
    expect(intents).toEqual([
      { kind: 'settingsAction', op: 'importBackup' },
      { kind: 'settingsAction', op: 'exportBackup' },
    ]);
    intents.length = 0;

    // 3. Shortcuts: renders all 4 group headings
    width(800);
    frame(makeFrame(800, 900));
    store.sync({ projection: makeProjection({ section: 'shortcuts' }) });
    flushAll();
    const headings = harness
      .findA11yNodes((s) => s.role === A11yRole.Heading)
      .map((n) => harness.a11yNodes.get(n)?.label);
    expect(headings).toEqual(['播放控制', '声音与画面', '播放与队列', '导航与效率']);

    // 4. Diagnostics: loading skeleton -> error retry -> ready (via 'about' alias)
    store.sync({
      projection: makeProjection({ section: 'about', diagnostics: null }),
      loading: true,
    });
    flushAll();
    expect(harness.findA11yNodes((s) => s.role === A11yRole.Button && s.label === '重试')).toEqual(
      [],
    );

    store.sync({
      projection: makeProjection({ section: 'diagnostics', diagnostics: null }),
      loading: false,
    });
    flushAll();
    const diagRetry = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '重试',
    )[0]!;
    harness.interactions.dispatchClick(diagRetry);
    expect(intents.pop()).toEqual({ kind: 'refresh' });

    // Diagnostics ready + coarse touch target check
    store.sync({
      projection: makeProjection({
        section: 'diagnostics',
        coarse: true,
        diagnostics: makeDiagnostics({ checking: false, hasSummary: true }),
      }),
      loading: false,
    });
    flushAll();
    const checkBtn = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '检查更新',
    )[0]!;
    expect(dimLength(harness.mock.getNodeStyle(checkBtn)?.minSize?.height)).toBeGreaterThanOrEqual(
      44,
    );
    const copyBtn = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '复制诊断摘要',
    )[0]!;
    harness.interactions.dispatchClick(checkBtn);
    harness.interactions.dispatchClick(copyBtn);
    expect(intents).toEqual([
      { kind: 'run', command: 'ui.update.check' },
      {
        kind: 'settingsAction',
        op: 'copyDiagnostics',
        text: formatDiagnosticsSummary(makeDiagnostics({ checking: false, hasSummary: true })),
      },
    ]);
    intents.length = 0;

    // Diagnostics checking state disables button & hides copy when hasSummary is false
    store.sync({
      projection: makeProjection({
        section: 'diagnostics',
        diagnostics: makeDiagnostics({ checking: true, hasSummary: false }),
      }),
    });
    flushAll();
    const busyBtn = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '检查中…',
    )[0]!;
    expect(harness.a11yNodes.get(busyBtn)?.disabled).toBeTrue();
    harness.interactions.dispatchClick(busyBtn);
    expect(intents).toEqual([]);
    expect(
      harness.findA11yNodes((s) => s.role === A11yRole.Button && s.label === '复制诊断摘要'),
    ).toEqual([]);
  });

  test('Blocklist section: skeleton, retry, TextInput + regex validation, >= 44x44 close/remove targets, expand/collapse, and narrow stack', () => {
    const harness = setupHarness(800, 900);
    activeHarness = harness;

    const width = signal(800);
    const height = signal(900);
    const viewportHeight = signal(900);
    const frame = signal<PageFrame>(makeFrame(800, 900));
    const dark = signal(false);
    const reduced = signal(false);

    const intents: UiIntent[] = [];
    const overlay = createTsOverlayStore((i) => intents.push(i));
    let inputCtrl: TextInputInstance | null = null;

    const keywords: SettingsBlockKeyword[] = Array.from({ length: 8 }, (_, i) => ({
      id: `kw-${i + 1}`,
      pattern: i === 0 ? '广告' : `屏蔽词${i + 1}`,
      isRegex: i === 1,
    }));
    const ups: SettingsBlockUp[] = Array.from({ length: 7 }, (_, i) => ({
      mid: String(1000 + i),
      name: i === 0 ? '' : `UP主${i + 1}`,
    }));

    const store = createSettingsStore(
      { emitIntent: (i) => intents.push(i), overlay },
      {
        projection: makeProjection({ section: 'blocklist', blocklist: null }),
        loading: true,
      },
    );

    activeApp = mountLimApp(
      (scope) =>
        SettingsView(scope, {
          width,
          height,
          viewportHeight,
          frame,
          dark,
          reduced,
          store,
          interactions: harness.interactions,
          onKeywordInputController: (ctrl) => {
            inputCtrl = ctrl;
          },
        }),
      { viewport: 1, root: harness.root },
    );
    flushAll();

    // Not ready + loading -> skeleton, no retry button
    expect(harness.findA11yNodes((s) => s.role === A11yRole.Button && s.label === '重试')).toEqual(
      [],
    );

    // Not ready + !loading -> retry button
    store.sync({
      projection: makeProjection({ section: 'blocklist', blocklist: null }),
      loading: false,
    });
    flushAll();
    const retryBtn = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '重试',
    )[0]!;
    harness.interactions.dispatchClick(retryBtn);
    expect(intents.pop()).toEqual({ kind: 'refresh' });

    // Ready state
    store.sync({
      projection: makeProjection({
        section: 'blocklist',
        blocklist: { ready: true, keywords, ups },
      }),
      loading: false,
    });
    flushAll();

    expect(inputCtrl).not.toBeNull();

    // Submit empty -> local error, no intent
    const addBtnInitial = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '添加',
    )[0]!;
    harness.interactions.dispatchClick(addBtnInitial);
    flushAll();
    expect(store.keywordError()).toBe('请输入屏蔽词');
    expect(intents).toEqual([]);

    // Toggle regex switch and type invalid regex via L2 TextInput
    const regexSwitch = harness.findA11yNodes(
      (s) => s.role === A11yRole.Switch && s.label === '正则',
    )[0]!;
    harness.interactions.dispatchClick(regexSwitch);
    flushAll();
    expect(store.draftIsRegex()).toBeTrue();

    inputCtrl!.applyAction('insertText', '(a+)+');
    flushAll();
    // Submit via Enter key on TextInput
    inputCtrl!.applyAction('insertText', '\n');
    flushAll();
    expect(store.keywordError()).toBe('正则表达式包含存在回溯风险的嵌套量词');
    expect(intents).toEqual([]);

    // Replace with valid regex and click 添加 -> emits addBlockKeyword and clears draft
    inputCtrl!.applyAction('selectAll');
    inputCtrl!.applyAction('insertText', '  剧透|标题党  ');
    flushAll();
    expect(store.keywordError()).toBe('');

    const addBtnPrimary = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '添加',
    )[0]!;
    harness.interactions.dispatchClick(addBtnPrimary);
    flushAll();
    expect(intents.pop()).toEqual({
      kind: 'settingsAction',
      op: 'addBlockKeyword',
      pattern: '剧透|标题党',
      isRegex: true,
    });
    expect(store.draftPattern()).toBe('');
    expect(inputCtrl!.snapshot().text).toBe('');

    // Preview shows only first 6 keywords; close button is >= 44x44 dp
    const visibleKeywordCloses = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && Boolean(s.label?.startsWith('移除关键词 ')),
    );
    expect(visibleKeywordCloses).toHaveLength(6);
    const firstCloseStyle = harness.mock.getNodeStyle(visibleKeywordCloses[0]!);
    expect(dimLength(firstCloseStyle?.size?.width)).toBeGreaterThanOrEqual(44);
    expect(dimLength(firstCloseStyle?.size?.height)).toBeGreaterThanOrEqual(44);

    harness.interactions.dispatchClick(visibleKeywordCloses[0]!);
    expect(intents.pop()).toEqual({
      kind: 'settingsAction',
      op: 'removeBlockKeyword',
      id: 'kw-1',
    });

    // Expand all 8 keywords -> shows all 8, then collapse back to 6
    const expandKwBtn = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '展开全部 8 条',
    )[0]!;
    harness.interactions.dispatchClick(expandKwBtn);
    flushAll();
    expect(
      harness.findA11yNodes(
        (s) => s.role === A11yRole.Button && Boolean(s.label?.startsWith('移除关键词 ')),
      ),
    ).toHaveLength(8);
    expect(harness.a11yNodes.get(expandKwBtn)?.label).toBe('收起关键词列表');
    harness.interactions.dispatchClick(expandKwBtn);
    flushAll();
    expect(
      harness.findA11yNodes(
        (s) => s.role === A11yRole.Button && Boolean(s.label?.startsWith('移除关键词 ')),
      ),
    ).toHaveLength(6);

    // UP section: addBlockUp opens TsOverlayStore input dialog, validates, and emits addBlockUp with mid
    const addUpBtn = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '添加 UP 主',
    )[0]!;
    harness.interactions.dispatchClick(addUpBtn);
    expect(overlay.activeKind()).toBe('input');
    expect(overlay.submitInput('999888')).toBeNull();
    expect(intents.pop()).toEqual({ kind: 'settingsAction', op: 'addBlockUp', mid: '999888' });

    const visibleUpRemoves = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && Boolean(s.label?.startsWith('移除 UP 主 ')),
    );
    expect(visibleUpRemoves).toHaveLength(6);
    expect(
      dimLength(harness.mock.getNodeStyle(visibleUpRemoves[0]!)?.minSize?.height),
    ).toBeGreaterThanOrEqual(44);
    harness.interactions.dispatchClick(visibleUpRemoves[0]!);
    expect(intents.pop()).toEqual({ kind: 'settingsAction', op: 'removeBlockUp', mid: '1000' });

    const expandUpBtn = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '展开全部 7 位',
    )[0]!;
    harness.interactions.dispatchClick(expandUpBtn);
    flushAll();
    expect(
      harness.findA11yNodes(
        (s) => s.role === A11yRole.Button && Boolean(s.label?.startsWith('移除 UP 主 ')),
      ),
    ).toHaveLength(7);
    expect(harness.a11yNodes.get(expandUpBtn)?.label).toBe('收起 UP 主列表');

    // Narrow screen <= 480 stacks form into Column
    const textInputNode = harness.findA11yNodes((s) => s.role === A11yRole.TextInput)[0]!;
    const formNode = harness.mock.core.engine.parent(textInputNode)!;
    expect(harness.mock.getNodeStyle(formNode)?.flexDirection).toBe(
      harness.mock.core.taffy.FlexDirection.Row,
    );
    width(420);
    frame(makeFrame(420, 900));
    flushAll();
    expect(harness.mock.getNodeStyle(formNode)?.flexDirection).toBe(
      harness.mock.core.taffy.FlexDirection.Column,
    );
  });

  test('mountSettingsPage integrates with NativePageContext and leaks ZERO resources after cycling all 9 sections and unmounting', () => {
    const harness = setupHarness(1138, 711);
    activeHarness = harness;

    const intents: UiIntent[] = [];
    setTestUiIntentSink((intent) => intents.push(intent));

    const makeAddress = (
      section: string,
      overrides: Partial<SettingsProjection> = {},
    ): SettingsPageAddress => ({
      w: 1138,
      h: 711,
      viewportHeight: 711,
      dpr: 2,
      top: 56,
      bottom: 0,
      mini: 0,
      route: 'settings',
      params: section ? { section } : {},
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
        userId: '999',
        frame: makeFrame(1138, 711),
        settingsData: makeProjection({
          section,
          signed: true,
          name: '集成测试',
          uid: '999',
          avatarAsset: 'm:999',
          mediaCacheBytes: 10_000_000,
          rulesCount: 2,
          diagnostics: makeDiagnostics(),
          blocklist: {
            ready: true,
            keywords: [{ id: 'k1', pattern: '测试', isRegex: false }],
            ups: [{ mid: '42', name: 'UP' }],
          },
          ...overrides,
        }),
      },
    });

    const address = signal<SettingsPageAddress>(makeAddress(''));
    const dark = signal(false);
    const reduced = signal(false);
    const settingsOwner = new Settings({ emitIntent: emitUiIntent });
    settingsOwner.invalidate({ themeMode: 'system', glassMode: 'auto', enablePlayQueue: true });

    let mountedSync: ((addr: SettingsPageAddress) => void) | null = null;
    activeApp = mountLimApp(
      (scope) => {
        const mounted = mountSettingsPage(scope, {
          address,
          dark,
          reduced,
          interactions: harness.interactions,
          stores: { settings: settingsOwner.page },
        });
        mountedSync = mounted.sync;
        return mounted.node;
      },
      { viewport: 1, root: harness.root },
    );
    flushAll();

    const capturedButtons: NodeHandle[] = [];

    // Cycle through ALL 9 sections dynamically to stress branch scope disposal & re-mount
    const allSections = [
      '',
      'appearance',
      'content',
      'playback',
      'storage',
      'backup',
      'shortcuts',
      'diagnostics',
      'blocklist',
    ];
    for (const sec of allSections) {
      const next = makeAddress(sec);
      address(next);
      mountedSync!(next);
      flushAll();
      const firstBtn = harness.findA11yNodes((s) => s.role === A11yRole.Button)[0];
      if (firstBtn !== undefined) capturedButtons.push(firstBtn);
    }

    // Also test dark mode switch on final section before unmount
    dark(true);
    flushAll();

    // Verify mounted active controllers exist before unmount
    expect(harness.activeScrolls.size).toBe(1);
    expect(harness.activeTweens.size).toBeGreaterThan(0);

    // Unmount entire page -> ZERO leaks across all native/JS registries
    activeApp.unmount();
    activeApp = null;
    flushAll();

    expect(harness.mock.liveNodeCount()).toBe(1); // only host-owned viewport root
    expect(harness.mock.core.engine.slotCount()).toBe(0);
    expect(harness.mock.livePictureCount()).toBe(0);
    expect(harness.mock.liveEffectCount()).toBe(0);
    expect(harness.mock.liveReactiveCount()).toBe(0);
    expect(harness.activeScrolls.size).toBe(0);
    expect(harness.activeSprings.size).toBe(0);
    expect(harness.activeElastics.size).toBe(0);
    expect(harness.activeTweens.size).toBe(0);
    expect(harness.activeMediaBindings.size).toBe(0);
    expect(harness.activeCapabilities.size).toBe(0);
    expect(
      Array.from(harness.a11yNodes.keys()).filter((node) =>
        harness.mock.core.engine.containsNode(node),
      ),
    ).toHaveLength(0);
    expect(
      Array.from(harness.a11yNodes.values()).filter(
        (s) =>
          s.role === A11yRole.Button || s.role === A11yRole.Switch || s.role === A11yRole.TextInput,
      ),
    ).toHaveLength(0);

    // Stale clicks on previously mounted handles must NOT fire any intents
    intents.length = 0;
    for (const stale of capturedButtons) {
      expect(harness.interactions.dispatchClick(stale)).toBeFalse();
    }
    expect(intents).toEqual([]);
  });

  test('Blocklist keyword TextInput closes the host IME loop (imeAction=done, imeSync, Enter submit, clear sync, blur/detach) and registers primary scroll', () => {
    const harness = setupHarness(800, 900);
    activeHarness = harness;

    const focusCalls: Array<{
      readonly id: number;
      readonly node: NodeHandle;
      readonly options: TextInputHostFocusOptions;
    }> = [];
    const blurCalls: number[] = [];
    const detachCalls: number[] = [];
    const programmaticSyncCalls: number[] = [];
    const docs = new Map<number, { text: string; rev: number }>();
    let nextInputId = 1;

    const makeSnap = (id: number): TextEditingSnapshot => {
      const doc = docs.get(id) ?? { text: '', rev: 0 };
      return {
        text: doc.text,
        selectionBase: doc.text.length,
        selectionExtent: doc.text.length,
        affinity: 'downstream',
        composingStart: null,
        composingEnd: null,
        scrollX: 0,
        canUndo: false,
        canRedo: false,
        revision: doc.rev,
      };
    };

    g.__lim_text_input = {
      create() {
        const id = nextInputId++;
        docs.set(id, { text: '', rev: 0 });
        return id;
      },
      destroy(id) {
        return docs.delete(id);
      },
      value: makeSnap,
      setText(id, text) {
        const doc = docs.get(id);
        if (!doc) return EMPTY_TEXT_EDIT_EFFECTS;
        const changed = doc.text !== text;
        doc.text = text;
        if (changed) doc.rev++;
        return { ...EMPTY_TEXT_EDIT_EFFECTS, textChanged: changed, syncToIme: changed };
      },
      setValue(id, text) {
        return g.__lim_text_input!.setText(id, text);
      },
      applyImeValue(id, text) {
        return g.__lim_text_input!.setText(id, text);
      },
      applyAction: () => EMPTY_TEXT_EDIT_EFFECTS,
      selectPosition: () => EMPTY_TEXT_EDIT_EFFECTS,
      selectWord: () => EMPTY_TEXT_EDIT_EFFECTS,
      beginSelectionDrag: () => EMPTY_TEXT_EDIT_EFFECTS,
      beginWordSelectionDrag: () => EMPTY_TEXT_EDIT_EFFECTS,
      updateSelectionDrag: () => EMPTY_TEXT_EDIT_EFFECTS,
      endSelectionDrag: () => EMPTY_TEXT_EDIT_EFFECTS,
      beginHandleDrag: () => EMPTY_TEXT_EDIT_EFFECTS,
      updateHandleDrag: () => EMPTY_TEXT_EDIT_EFFECTS,
      endHandleDrag: () => EMPTY_TEXT_EDIT_EFFECTS,
      clampViewportScroll: () => ({ changed: false, scrollX: 0 }),
      panViewportScroll: () => ({ changed: false, scrollX: 0 }),
      autoScrollVelocity: () => 0,
      stepAutoScroll: () => ({ changed: false, scrollX: 0 }),
      focus(id, node, options) {
        focusCalls.push({ id, node, options });
      },
      blur(id) {
        blurCalls.push(id);
      },
      detach(id) {
        if (id != null) {
          detachCalls.push(id);
        }
      },
      notifyProgrammaticSync(id) {
        programmaticSyncCalls.push(id);
      },
    };

    const width = signal(800);
    const height = signal(900);
    const viewportHeight = signal(900);
    const frame = signal<PageFrame>(makeFrame(800, 900));
    const dark = signal(false);
    const reduced = signal(false);
    const intents: UiIntent[] = [];
    let inputCtrl: TextInputInstance | null = null;

    const store = createSettingsStore((i) => intents.push(i), {
      projection: makeProjection({
        section: 'blocklist',
        blocklist: { ready: true, keywords: [], ups: [] },
      }),
    });

    activeApp = mountLimApp(
      (scope) =>
        SettingsView(scope, {
          width,
          height,
          viewportHeight,
          frame,
          dark,
          reduced,
          store,
          interactions: harness.interactions,
          onKeywordInputController: (ctrl) => {
            inputCtrl = ctrl;
          },
        }),
      { viewport: 1, root: harness.root },
    );
    flushAll();

    // Settings outer ScrollView registers as primary scroll
    expect(harness.activeScrolls.size).toBe(1);
    expect(getPrimaryScrollId()).toBe(Array.from(harness.activeScrolls)[0]!);

    expect(inputCtrl).not.toBeNull();
    const controllerId = inputCtrl!.controller.id!;
    expect(controllerId).toBe(1);

    // Clicking TextInput focuses host IME with imeAction='done' (search: false, multiline: false)
    const inputNode = harness.findA11yNodes((s) => s.role === A11yRole.TextInput)[0]!;
    expect(harness.interactions.dispatchClick(inputNode)).toBeTrue();
    flushAll();
    expect(focusCalls).toHaveLength(1);
    expect(focusCalls[0]!.id).toBe(controllerId);
    expect(focusCalls[0]!.options.multiline).toBeFalse();
    expect(focusCalls[0]!.options.search).toBeFalse();

    // Host IME types keyword and fires imeSync -> updates store draftPattern
    docs.get(controllerId)!.text = '  恶意剧透  ';
    expect(dispatchTextInputHostEvent({ kind: 'imeSync', controllerId })).toBeTrue();
    flushAll();
    expect(store.draftPattern()).toBe('  恶意剧透  ');

    // Host IME presses Done/Enter -> submits keyword, clears input, and syncs cleared text to host IME
    expect(dispatchTextInputHostEvent({ kind: 'submit', controllerId })).toBeTrue();
    flushAll();
    expect(intents).toEqual([
      { kind: 'settingsAction', op: 'addBlockKeyword', pattern: '恶意剧透', isRegex: false },
    ]);
    expect(store.draftPattern()).toBe('');
    expect(docs.get(controllerId)!.text).toBe('');
    expect(programmaticSyncCalls).toEqual([controllerId]);

    // Typing again and clicking the clear button clears draft and syncs to host IME
    docs.get(controllerId)!.text = '临时屏蔽词';
    dispatchTextInputHostEvent({ kind: 'imeSync', controllerId });
    flushAll();
    expect(store.draftPattern()).toBe('临时屏蔽词');
    const clearBtn = harness.findA11yNodes(
      (s) => s.role === A11yRole.Button && s.label === '清除',
    )[0]!;
    expect(harness.interactions.dispatchClick(clearBtn)).toBeTrue();
    flushAll();
    expect(store.draftPattern()).toBe('');
    expect(docs.get(controllerId)!.text).toBe('');
    expect(programmaticSyncCalls).toEqual([controllerId, controllerId]);

    // Host blur transitions cleanly; unmount detaches host IME and clears primary scroll
    expect(dispatchTextInputHostEvent({ kind: 'blur', controllerId })).toBeTrue();
    flushAll();
    activeApp.unmount();
    activeApp = null;
    flushAll();
    expect(detachCalls).toEqual([controllerId]);
    expect(blurCalls).toEqual([]);
    expect(getPrimaryScrollId()).toBeNull();
    expect(harness.mock.liveNodeCount()).toBe(1);
    expect(harness.mock.core.engine.slotCount()).toBe(0);
  });

  test('C1-05: renders full RetryState for unready remote sections and non-blocking top banner for local/refresh failures', () => {
    const harness = setupHarness(800, 900);
    activeHarness = harness;

    const intents: UiIntent[] = [];
    setTestUiIntentSink((intent) => intents.push(intent));

    const makeAddress = (
      projection: SettingsProjection,
      loadFailure: SettingsPageAddress['loadFailure'] = null,
    ): SettingsPageAddress => ({
      w: 800,
      h: 900,
      viewportHeight: 900,
      dpr: 2,
      top: 56,
      bottom: 0,
      mini: 0,
      route: 'settings',
      params: projection.section.length > 0 ? { section: projection.section } : null,
      settings: null,
      systemDark: false,
      fullscreen: false,
      reduced: false,
      loading: false,
      failed: loadFailure !== null && loadFailure !== undefined,
      loadFailure,
      generation: 'g1',
      snapshot: {
        frame: makeFrame(800, 900),
        settingsData: projection,
        empty: false,
        hasGrid: false,
        next: false,
        pending: false,
        authenticated: true,
        userId: '77',
      },
    });

    const settingsOwner = new Settings({ emitIntent: emitUiIntent });
    const addrSig = signal<SettingsPageAddress>(
      makeAddress(
        makeProjection({
          section: 'blocklist',
          blocklist: { ready: false, keywords: [], ups: [] },
        }),
        { phase: 'initial', message: '屏蔽列表加载失败', retryable: true },
      ),
    );

    let mountedSync: ((next: SettingsPageAddress) => void) | null = null;
    activeApp = mountLimApp(
      (scope) => {
        const mounted = mountSettingsPage(scope, {
          address: addrSig,
          dark: signal(false),
          reduced: signal(false),
          interactions: harness.interactions,
          stores: { settings: settingsOwner.page },
        });
        mountedSync = mounted.sync;
        return mounted.node;
      },
      { viewport: 1, root: harness.root },
    );
    flushAll();

    // 1. Unready remote blocklist + initial failure -> full RetryState (H2, suppresses section fallback)
    const findLiveA11y = (pred: (s: LimA11yNodeSpec) => boolean): NodeHandle[] =>
      harness.findA11yNodes(pred).filter((n) => harness.mock.core.engine.containsNode(n));

    expect(settingsOwner.loadFailure()).toEqual({
      phase: 'initial',
      message: '屏蔽列表加载失败',
      retryable: true,
    });
    expect(
      findLiveA11y((s) => s.role === A11yRole.Heading && s.level === 2 && s.label === '加载失败'),
    ).toHaveLength(1);
    expect(findLiveA11y((s) => s.label === '屏蔽列表加载失败')).toHaveLength(1);
    expect(findLiveA11y((s) => s.role === A11yRole.TextInput)).toHaveLength(0);

    const retryBtn1 = findLiveA11y((s) => s.role === A11yRole.Button && s.label === '重试')[0]!;
    expect(harness.interactions.dispatchClick(retryBtn1)).toBeTrue();
    expect(intents).toEqual([{ kind: 'retry', phase: 'initial' }]);
    intents.length = 0;

    // 2. Unready remote diagnostics + initial failure -> full RetryState (H2)
    const diagFailAddr = makeAddress(
      makeProjection({
        section: 'diagnostics',
        diagnostics: makeDiagnostics({ ready: false }),
      }),
      { phase: 'initial', message: '诊断信息读取失败', retryable: true },
    );
    addrSig(diagFailAddr);
    mountedSync!(diagFailAddr);
    flushAll();

    expect(
      findLiveA11y((s) => s.role === A11yRole.Heading && s.level === 2 && s.label === '加载失败'),
    ).toHaveLength(1);
    expect(findLiveA11y((s) => s.label === '诊断信息读取失败')).toHaveLength(1);
    expect(findLiveA11y((s) => s.role === A11yRole.Button && s.label === '检查更新')).toHaveLength(
      0,
    );
    const retryBtn2 = findLiveA11y((s) => s.role === A11yRole.Button && s.label === '重试')[0]!;
    expect(harness.interactions.dispatchClick(retryBtn2)).toBeTrue();
    expect(intents).toEqual([{ kind: 'retry', phase: 'initial' }]);
    intents.length = 0;

    // 3. Ready remote blocklist + refresh failure -> top banner (H3) keeps blocklist controls interactive
    const blocklistRefreshAddr = makeAddress(
      makeProjection({
        section: 'blocklist',
        blocklist: { ready: true, keywords: [], ups: [] },
      }),
      { phase: 'refresh', message: '屏蔽规则同步失败', retryable: true },
    );
    addrSig(blocklistRefreshAddr);
    mountedSync!(blocklistRefreshAddr);
    flushAll();

    expect(
      findLiveA11y((s) => s.role === A11yRole.Heading && s.level === 3 && s.label === '刷新失败'),
    ).toHaveLength(1);
    expect(findLiveA11y((s) => s.role === A11yRole.TextInput)).toHaveLength(1);
    const retryBtn3 = findLiveA11y((s) => s.role === A11yRole.Button && s.label === '重试')[0]!;
    expect(harness.interactions.dispatchClick(retryBtn3)).toBeTrue();
    expect(intents).toEqual([{ kind: 'retry', phase: 'refresh' }]);
    intents.length = 0;

    // 4. Local preferences section (appearance) + initial failure -> top banner (H3) does NOT block local theme toggles
    const localFailAddr = makeAddress(makeProjection({ section: 'appearance' }), {
      phase: 'initial',
      message: '远端配置拉取失败',
      retryable: true,
    });
    addrSig(localFailAddr);
    mountedSync!(localFailAddr);
    flushAll();

    expect(
      findLiveA11y((s) => s.role === A11yRole.Heading && s.level === 3 && s.label === '加载失败'),
    ).toHaveLength(1);
    const darkThemeBtn = findLiveA11y((s) => s.role === A11yRole.Button && s.label === '深色')[0]!;
    expect(harness.interactions.dispatchClick(darkThemeBtn)).toBeTrue();
    expect(intents).toEqual([{ kind: 'settingsUpdate', key: 'themeMode', value: 'dark' }]);
    intents.length = 0;

    const retryBtn4 = findLiveA11y((s) => s.role === A11yRole.Button && s.label === '重试')[0]!;
    expect(harness.interactions.dispatchClick(retryBtn4)).toBeTrue();
    expect(intents).toEqual([{ kind: 'retry', phase: 'initial' }]);

    // 5. Clearing failure via sync/reset removes RetryState cleanly with zero leaks on unmount
    settingsOwner.page.reset();
    flushAll();
    expect(settingsOwner.loadFailure()).toBeNull();
    expect(findLiveA11y((s) => s.role === A11yRole.Button && s.label === '重试')).toHaveLength(0);

    activeApp.unmount();
    activeApp = null;
    flushAll();
    expect(harness.mock.liveNodeCount()).toBe(1);
    expect(harness.mock.core.engine.slotCount()).toBe(0);
  });
});
