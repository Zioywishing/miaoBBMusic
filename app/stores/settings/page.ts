import { batch, computed, signal, untrack, type Accessor } from '@lim/signals-runtime';
import type {
  SettingsBlockKeyword,
  SettingsBlockUp,
  SettingsBlocklistProjection,
  SettingsDiagnosticsPlugin,
  SettingsDiagnosticsProjection,
  SettingsProjection,
} from '../../contracts/m2';
import {
  emitUiIntent,
  type AllowedSettingKey,
  type AllowedSettingSelectKey,
  type UiIntent,
} from '../../native/uiIntents';
import type { Fields } from '../../utils/scalars';
import { content, playback } from './keys';
import { resolvePreferences } from './resolve';

export type SettingsSectionId =
  | 'hub'
  | 'appearance'
  | 'content'
  | 'playback'
  | 'storage'
  | 'backup'
  | 'shortcuts'
  | 'diagnostics'
  | 'blocklist';

export type ThemeModeValue = 'system' | 'light' | 'dark';
export type GlassModeValue = 'auto' | 'liquid' | 'liquidPerformance' | 'blur' | 'tint';

export interface SettingsStoreInput {
  readonly projection?: SettingsProjection | null | undefined;
  readonly loading?: boolean | undefined;
  readonly forceDark?: boolean | undefined;
  readonly sectionFallback?: string | undefined;
  readonly fallbackValues?: Readonly<Record<string, unknown>> | undefined;
  readonly fallbackSigned?: boolean | undefined;
  readonly fallbackName?: string | undefined;
  readonly fallbackUid?: string | undefined;
  readonly fallbackPending?: boolean | undefined;
  readonly fallbackCoarse?: boolean | undefined;
  readonly fallbackCacheLabel?: string | null | undefined;
  readonly fallbackRulesCount?: number | null | undefined;
}

export interface SettingsAccountView {
  readonly signed: boolean;
  readonly name: string;
  readonly subtitle: string;
  readonly uid: string;
  readonly avatarAsset: string;
}

export type SettingsHubLinkTarget =
  | { readonly kind: 'section'; readonly section: Exclude<SettingsSectionId, 'hub'> }
  | { readonly kind: 'route'; readonly route: 'plugins' | 'downloads' };

export interface SettingsHubLinkItem {
  readonly id: string;
  readonly label: string;
  readonly value: string;
  readonly pending: boolean;
  readonly target: SettingsHubLinkTarget;
}

export interface SettingsThemeOption {
  readonly value: ThemeModeValue;
  readonly label: string;
  readonly active: boolean;
  readonly dark: readonly [boolean, boolean];
}

export interface SettingsDiagnosticsView {
  readonly checking: boolean;
  readonly hasSummary: boolean;
  readonly rows: readonly [
    readonly [string, string],
    readonly [string, string],
    readonly [string, string],
    readonly [string, string],
  ];
  readonly note: string;
}

export interface SettingsStore {
  readonly section: Accessor<SettingsSectionId>;
  readonly signed: Accessor<boolean>;
  readonly account: Accessor<SettingsAccountView>;
  readonly pending: Accessor<boolean>;
  readonly loading: Accessor<boolean>;
  readonly coarse: Accessor<boolean>;
  readonly values: Accessor<Readonly<Record<string, string | number | boolean | null>>>;
  readonly cacheLabel: Accessor<string | null>;
  readonly rulesCount: Accessor<number | null>;
  readonly themeMode: Accessor<ThemeModeValue>;
  readonly themeLabel: Accessor<string>;
  readonly themeOptions: Accessor<readonly SettingsThemeOption[]>;
  readonly glassMode: Accessor<string>;
  readonly glassModeLabel: Accessor<string>;
  readonly hubGroups: Accessor<readonly (readonly SettingsHubLinkItem[])[]>;
  readonly diagnostics: Accessor<SettingsDiagnosticsProjection | null>;
  readonly diagnosticsView: Accessor<SettingsDiagnosticsView | null>;
  readonly blocklist: Accessor<SettingsBlocklistProjection | null>;
  readonly keywords: Accessor<readonly SettingsBlockKeyword[]>;
  readonly visibleKeywords: Accessor<readonly SettingsBlockKeyword[]>;
  readonly ups: Accessor<readonly SettingsBlockUp[]>;
  readonly visibleUps: Accessor<readonly SettingsBlockUp[]>;
  readonly draftPattern: Accessor<string>;
  readonly draftIsRegex: Accessor<boolean>;
  readonly keywordError: Accessor<string>;
  readonly showAllKeywords: Accessor<boolean>;
  readonly showAllUps: Accessor<boolean>;
  readonly canAddKeyword: Accessor<boolean>;
  readonly canAddUp: Accessor<boolean>;
  sync(input: SettingsStoreInput): void;
  openAccount(): void;
  logout(): void;
  openHubLink(target: SettingsHubLinkTarget): void;
  selectTheme(mode: ThemeModeValue): void;
  updateSetting(key: string, value: string | number | boolean): void;
  openSelectMenu(key: AllowedSettingSelectKey): void;
  clearCache(): void;
  refresh(): void;
  importBackup(): void;
  exportBackup(): void;
  checkUpdate(): void;
  copyDiagnostics(): void;
  setDraftPattern(text: string): void;
  setDraftIsRegex(isRegex: boolean): void;
  toggleDraftIsRegex(): void;
  submitBlockKeyword(): boolean;
  removeBlockKeyword(id: string): void;
  addBlockUp(mid?: string): void;
  removeBlockUp(mid: string): void;
  toggleShowAllKeywords(): void;
  toggleShowAllUps(): void;
}

export const BLOCKLIST_LIMIT = 200;
export const BLOCKLIST_PREVIEW_LIMIT = 6;
export const BLOCKLIST_KEYWORD_MAX_CHARS = 80;

export const THEME_OPTIONS: readonly (readonly [ThemeModeValue, string])[] = Object.freeze([
  ['system', '跟随系统'],
  ['light', '浅色'],
  ['dark', '深色'],
] as const);

export const GLASS_OPTIONS: readonly (readonly [GlassModeValue, string])[] = Object.freeze([
  ['auto', '自动'],
  ['liquid', '液态玻璃 · 质量'],
  ['liquidPerformance', '液态玻璃 · 性能'],
  ['blur', '高斯模糊'],
  ['tint', '半透明底色'],
] as const);

export const DIAGNOSTICS_PRIVACY_NOTE = '仅包含版本与本地统计，不含账号、Cookie 或私密路径';

const KNOWN_SETTING_KEYS: ReadonlySet<string> = new Set<string>([
  'themeMode',
  'glassMode',
  ...Object.keys(content),
  ...Object.keys(playback),
]);

const KNOWN_SELECT_KEYS: ReadonlySet<string> = new Set<AllowedSettingSelectKey>([
  'glassMode',
  'preferredVideoQualityWifi',
  'preferredVideoQualityCellular',
  'preferredAudioQuality',
  'preferredLiveQuality',
]);

const EMPTY_VALUES: Readonly<Record<string, string | number | boolean | null>> = Object.freeze({});
const EMPTY_KEYWORDS: readonly SettingsBlockKeyword[] = Object.freeze([]);
const EMPTY_UPS: readonly SettingsBlockUp[] = Object.freeze([]);

export function normalizeSettingsSection(raw: string | null | undefined): SettingsSectionId {
  switch (raw) {
    case 'appearance':
    case 'content':
    case 'playback':
    case 'storage':
    case 'backup':
    case 'shortcuts':
    case 'diagnostics':
    case 'blocklist':
      return raw;
    case 'about':
      return 'diagnostics';
    default:
      return 'hub';
  }
}

export function isKnownSettingKey(key: string): boolean {
  return KNOWN_SETTING_KEYS.has(key);
}

export function isKnownSelectKey(key: string): key is AllowedSettingSelectKey {
  return KNOWN_SELECT_KEYS.has(key);
}

function isAsciiDigit(code: number): boolean {
  return code >= 0x30 && code <= 0x39;
}

/**
 * Pure TypeScript regex safety & syntax validator aligned 1:1 with
 * `src/settings_ui.rs::regex_error`.
 */
export function validateBlockRegex(pattern: string): string | null {
  const STACKED = '正则表达式包含嵌套或连续量词';
  const NO_TARGET = '正则表达式量词缺少作用目标';

  const groups: Array<readonly [boolean, boolean]> = [];
  let repeat = false;
  let alternate = false;
  let inClass = false;
  let afterRepeat = false;
  let afterOpen = false;
  let i = 0;

  while (i < pattern.length) {
    const ch = pattern.charCodeAt(i);
    i += 1;

    if (ch === 0x5c /* '\' */) {
      if (i >= pattern.length) {
        return '正则表达式结尾缺少转义字符';
      }
      const next = pattern.charCodeAt(i);
      if (!inClass && next >= 0x31 /* '1' */ && next <= 0x39 /* '9' */) {
        return '正则表达式不支持反向引用';
      }
      const cp = pattern.codePointAt(i) ?? next;
      i += cp > 0xffff ? 2 : 1;
      afterOpen = false;
      afterRepeat = false;
      continue;
    }

    if (inClass) {
      if (ch === 0x5d /* ']' */) {
        inClass = false;
      }
      afterOpen = false;
      afterRepeat = false;
      continue;
    }

    if (ch === 0x5b /* '[' */) {
      inClass = true;
      afterOpen = false;
      afterRepeat = false;
      continue;
    }

    if (ch === 0x28 /* '(' */) {
      const c0 = i < pattern.length ? pattern.charCodeAt(i) : -1;
      const c1 = i + 1 < pattern.length ? pattern.charCodeAt(i + 1) : -1;
      const c2 = i + 2 < pattern.length ? pattern.charCodeAt(i + 2) : -1;
      if (c0 === 0x3f /* '?' */) {
        if (c1 === 0x3d /* '=' */ || c1 === 0x21 /* '!' */) {
          return '正则表达式不支持环视断言（lookaround）';
        }
        if (c1 === 0x3c /* '<' */ && (c2 === 0x3d /* '=' */ || c2 === 0x21) /* '!' */) {
          return '正则表达式不支持环视断言（lookaround）';
        }
        if (c1 === 0x3a /* ':' */) {
          i += 2;
        }
      }
      groups.push([repeat, alternate]);
      repeat = false;
      alternate = false;
      afterOpen = true;
      afterRepeat = false;
      continue;
    }

    if (ch === 0x29 /* ')' */) {
      const popped = groups.pop();
      if (popped === undefined) {
        return '正则表达式括号不匹配';
      }
      const [parentRepeat, parentAlternate] = popped;
      const next = i < pattern.length ? pattern.charCodeAt(i) : -1;
      const repeating =
        next === 0x2b /* '+' */ || next === 0x2a /* '*' */ || next === 0x7b; /* '{' */
      if (repeating && (repeat || alternate)) {
        return '正则表达式包含存在回溯风险的嵌套量词';
      }
      repeat = parentRepeat || repeat || repeating;
      alternate = parentAlternate;
      afterOpen = false;
      afterRepeat = false;
      continue;
    }

    if (ch === 0x7c /* '|' */) {
      alternate = true;
      afterOpen = false;
      afterRepeat = false;
      continue;
    }

    if (ch === 0x2a /* '*' */ || ch === 0x2b /* '+' */ || ch === 0x3f /* '?' */) {
      if (afterOpen) {
        return NO_TARGET;
      }
      const prev = i >= 2 ? pattern.charCodeAt(i - 2) : -1;
      const next = i < pattern.length ? pattern.charCodeAt(i) : -1;
      if (
        afterRepeat &&
        (ch !== 0x3f /* '?' */ ||
          prev === 0x3f /* '?' */ ||
          next === 0x2b /* '+' */ ||
          next === 0x2a /* '*' */ ||
          next === 0x3f /* '?' */ ||
          next === 0x7b) /* '{' */
      ) {
        return STACKED;
      }
      if (ch !== 0x3f /* '?' */) {
        repeat = true;
      }
      afterRepeat = true;
      continue;
    }

    if (ch === 0x7b /* '{' */ && i < pattern.length && isAsciiDigit(pattern.charCodeAt(i))) {
      const closeIdx = pattern.indexOf('}', i);
      if (closeIdx !== -1) {
        const range = pattern.slice(i, closeIdx);
        let allValid = true;
        for (let r = 0; r < range.length; r++) {
          const rc = range.charCodeAt(r);
          if (rc !== 0x2c /* ',' */ && !isAsciiDigit(rc)) {
            allValid = false;
            break;
          }
        }
        if (allValid) {
          if (afterOpen) {
            return NO_TARGET;
          }
          if (afterRepeat) {
            return STACKED;
          }
          const parts = range.split(',');
          for (let p = 0; p < parts.length; p++) {
            const num = parts[p]!;
            let count = 0;
            for (let d = 0; d < num.length; d++) {
              count = count * 10 + (num.charCodeAt(d) - 0x30);
              if (count > 100) {
                return '正则重复次数不能超过 100';
              }
            }
          }
          i = closeIdx + 1;
          repeat = true;
          afterRepeat = true;
          continue;
        }
      }
    }

    afterOpen = false;
    afterRepeat = false;
  }

  if (inClass || groups.length > 0) {
    return '正则表达式语法无效';
  }

  try {
    // Validate remaining syntax (e.g., invalid ranges like `{5,2}` or leading quantifiers like `*abc`).
    // eslint-disable-next-line no-new
    new RegExp(pattern);
  } catch {
    return '正则表达式语法无效';
  }

  return null;
}

export function validateBlockKeyword(
  rawPattern: string,
  isRegex: boolean,
  existing: readonly SettingsBlockKeyword[],
): string | null {
  const trimmed = rawPattern.trim();
  const charCount = Array.from(trimmed).length;
  if (charCount === 0) {
    return '请输入屏蔽词';
  }
  if (charCount > BLOCKLIST_KEYWORD_MAX_CHARS) {
    return '屏蔽词长度不能超过 80 个字符';
  }
  if (isRegex) {
    const regexErr = validateBlockRegex(trimmed);
    if (regexErr !== null) {
      return regexErr;
    }
  }
  const folded = trimmed.toLowerCase();
  const duplicate = existing.some(
    (rule) => rule.isRegex === isRegex && rule.pattern.trim().toLowerCase() === folded,
  );
  if (duplicate) {
    return '该屏蔽规则已存在';
  }
  return null;
}

export function formatDiagnosticsView(d: SettingsDiagnosticsProjection): SettingsDiagnosticsView {
  const app = d.appName.trim();
  const displayName = app && app !== 'MiaoMusic' ? app : d.fallbackName;
  const version =
    `${displayName} v${d.buildVersion || d.appVersion}` +
    (d.buildCommit ? ` · ${d.buildCommit}` : '') +
    (d.isAndroid && d.buildChannel === 'debug' ? ' (debug)' : '');

  const plat = d.platform.trim().toLowerCase();
  const system = ['desktop', 'electron', 'linux', 'macos', 'windows'].includes(plat)
    ? 'Desktop · LIM'
    : ['mobile', 'android'].includes(plat)
      ? 'Android'
      : d.platform;

  const plugins = d.plugins.map((p) => {
    const v = p.version.replace(/^[vV]+/, '');
    return `${p.name}${v ? ` v${v}` : ''}${p.enabled ? '' : '（已停用）'}`;
  });

  const localLabels = [
    '收藏夹',
    '收藏视频',
    '历史记录',
    '片段书签',
    '音频场景',
    '本地歌词',
  ] as const;
  const local = `${localLabels.map((label, idx) => `${label} ${d.counts[idx] ?? '0'}`).join(' · ')} · 缓存 ${d.cacheLabel}`;

  return {
    checking: d.checking,
    hasSummary: d.hasSummary,
    rows: [
      ['应用版本', version],
      ['运行平台', system],
      [
        plugins.length > 0 ? `已安装插件（${plugins.length}）` : '已安装插件',
        plugins.join(' · ') || '未安装扩展插件',
      ],
      ['本地数据概览', local],
    ],
    note: DIAGNOSTICS_PRIVACY_NOTE,
  };
}

function sanitizeValues(
  raw: Readonly<Record<string, unknown>> | undefined,
  forceDark: boolean,
): Readonly<Record<string, string | number | boolean | null>> {
  const out: Record<string, string | number | boolean | null> = {};
  if (raw !== undefined) {
    for (const [k, v] of Object.entries(raw)) {
      if (typeof v === 'string' || typeof v === 'number' || typeof v === 'boolean' || v === null) {
        out[k] = v;
      }
    }
  }
  if (forceDark) {
    out.themeMode = 'dark';
  }
  return Object.keys(out).length === 0 ? EMPTY_VALUES : out;
}

function sameValues(
  a: Readonly<Record<string, string | number | boolean | null>>,
  b: Readonly<Record<string, string | number | boolean | null>>,
): boolean {
  if (a === b) return true;
  const keysA = Object.keys(a);
  const keysB = Object.keys(b);
  if (keysA.length !== keysB.length) return false;
  for (let i = 0; i < keysA.length; i++) {
    const k = keysA[i]!;
    if (!Object.prototype.hasOwnProperty.call(b, k) || a[k] !== b[k]) {
      return false;
    }
  }
  return true;
}

function samePlugins(
  a: readonly SettingsDiagnosticsPlugin[],
  b: readonly SettingsDiagnosticsPlugin[],
): boolean {
  if (a === b) return true;
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i++) {
    const l = a[i]!;
    const r = b[i]!;
    if (l.name !== r.name || l.version !== r.version || l.enabled !== r.enabled) {
      return false;
    }
  }
  return true;
}

function sameDiagnostics(
  a: SettingsDiagnosticsProjection | null,
  b: SettingsDiagnosticsProjection | null,
): boolean {
  if (a === b) return true;
  if (a === null || b === null) return false;
  if (
    a.ready !== b.ready ||
    a.checking !== b.checking ||
    a.hasSummary !== b.hasSummary ||
    a.appName !== b.appName ||
    a.fallbackName !== b.fallbackName ||
    a.appVersion !== b.appVersion ||
    a.platform !== b.platform ||
    a.arch !== b.arch ||
    a.buildVersion !== b.buildVersion ||
    a.buildCommit !== b.buildCommit ||
    a.buildChannel !== b.buildChannel ||
    a.isAndroid !== b.isAndroid ||
    a.pluginCount !== b.pluginCount ||
    a.cacheLabel !== b.cacheLabel
  ) {
    return false;
  }
  for (let i = 0; i < 6; i++) {
    if (a.counts[i] !== b.counts[i]) return false;
  }
  return samePlugins(a.plugins, b.plugins);
}

function sameKeywords(
  a: readonly SettingsBlockKeyword[],
  b: readonly SettingsBlockKeyword[],
): boolean {
  if (a === b) return true;
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i++) {
    const l = a[i]!;
    const r = b[i]!;
    if (l.id !== r.id || l.pattern !== r.pattern || l.isRegex !== r.isRegex) {
      return false;
    }
  }
  return true;
}

function sameUps(a: readonly SettingsBlockUp[], b: readonly SettingsBlockUp[]): boolean {
  if (a === b) return true;
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i++) {
    const l = a[i]!;
    const r = b[i]!;
    if (l.mid !== r.mid || l.name !== r.name) {
      return false;
    }
  }
  return true;
}

function sameBlocklist(
  a: SettingsBlocklistProjection | null,
  b: SettingsBlocklistProjection | null,
): boolean {
  if (a === b) return true;
  if (a === null || b === null) return false;
  return a.ready === b.ready && sameKeywords(a.keywords, b.keywords) && sameUps(a.ups, b.ups);
}

function normalizeThemeMode(raw: unknown): ThemeModeValue {
  if (raw === 'system' || raw === 'light' || raw === 'dark') {
    return raw;
  }
  return 'light';
}

export function createSettingsStore(
  emitIntent: (intent: UiIntent) => void = emitUiIntent,
  initial?: SettingsStoreInput,
): SettingsStore {
  const section = signal<SettingsSectionId>('hub');
  const signed = signal(false);
  const name = signal('');
  const uid = signal('0');
  const avatarAsset = signal('');
  const pending = signal(false);
  const loading = signal(false);
  const coarse = signal(false);
  const values = signal<Readonly<Record<string, string | number | boolean | null>>>(EMPTY_VALUES);
  const cacheLabel = signal<string | null>(null);
  const rulesCount = signal<number | null>(null);
  const diagnostics = signal<SettingsDiagnosticsProjection | null>(null);
  const blocklist = signal<SettingsBlocklistProjection | null>(null);

  const draftPattern = signal('');
  const draftIsRegex = signal(false);
  const keywordError = signal('');
  const showAllKeywords = signal(false);
  const showAllUps = signal(false);

  const resolvedAppearance = computed(() =>
    resolvePreferences(['general', 'appearance'], values() as Fields, '', []),
  );

  const themeMode = computed<ThemeModeValue>(() =>
    normalizeThemeMode(resolvedAppearance().values.themeMode),
  );

  const themeLabel = computed<string>(() => {
    const mode = themeMode();
    return THEME_OPTIONS.find(([v]) => v === mode)?.[1] ?? '';
  });

  const themeOptions = computed<readonly SettingsThemeOption[]>(() => {
    const activeMode = themeMode();
    return THEME_OPTIONS.map(([value, label]) => ({
      value,
      label,
      active: value === activeMode,
      dark: [value === 'dark', value !== 'light'] as const,
    }));
  });

  const glassMode = computed<string>(() => {
    const raw = resolvedAppearance().values.glassMode;
    return typeof raw === 'string' && raw.length > 0 ? raw : 'auto';
  });

  const glassModeLabel = computed<string>(() => {
    const current = glassMode();
    return GLASS_OPTIONS.find(([v]) => v === current)?.[1] ?? '请选择';
  });

  const account = computed<SettingsAccountView>((prev) => {
    const isSigned = signed();
    const trimmedName = name().trim();
    const rawUid = uid().trim();
    const cleanUid = rawUid.length > 0 ? rawUid : '0';
    const next: SettingsAccountView = isSigned
      ? {
          signed: true,
          name: trimmedName || '我的账号',
          subtitle: `UID ${cleanUid}`,
          uid: cleanUid,
          avatarAsset: avatarAsset(),
        }
      : {
          signed: false,
          name: '登录',
          subtitle: '登录后同步账号数据',
          uid: '0',
          avatarAsset: '',
        };
    if (
      prev !== undefined &&
      prev.signed === next.signed &&
      prev.name === next.name &&
      prev.subtitle === next.subtitle &&
      prev.uid === next.uid &&
      prev.avatarAsset === next.avatarAsset
    ) {
      return prev;
    }
    return next;
  });

  const hubGroups = computed<readonly (readonly SettingsHubLinkItem[])[]>(() => {
    const rules = rulesCount();
    const isLoading = loading();
    const theme = themeLabel();
    return [
      [
        {
          id: 'appearance',
          label: '外观',
          value: theme,
          pending: false,
          target: { kind: 'section', section: 'appearance' },
        },
        {
          id: 'content',
          label: '界面与内容',
          value: '',
          pending: false,
          target: { kind: 'section', section: 'content' },
        },
        {
          id: 'shortcuts',
          label: '快捷键说明',
          value: '',
          pending: false,
          target: { kind: 'section', section: 'shortcuts' },
        },
      ],
      [
        {
          id: 'playback',
          label: '播放体验',
          value: '',
          pending: false,
          target: { kind: 'section', section: 'playback' },
        },
        {
          id: 'blocklist',
          label: '屏蔽管理',
          value: rules === null ? '' : `${rules} 条规则`,
          pending: rules === null && isLoading,
          target: { kind: 'section', section: 'blocklist' },
        },
        {
          id: 'plugins',
          label: '插件管理',
          value: '',
          pending: false,
          target: { kind: 'route', route: 'plugins' },
        },
      ],
      [
        {
          id: 'storage',
          label: '存储空间',
          value: '',
          pending: false,
          target: { kind: 'section', section: 'storage' },
        },
        {
          id: 'downloads',
          label: '离线缓存',
          value: '',
          pending: false,
          target: { kind: 'route', route: 'downloads' },
        },
        {
          id: 'backup',
          label: '备份与迁移',
          value: '',
          pending: false,
          target: { kind: 'section', section: 'backup' },
        },
      ],
      [
        {
          id: 'diagnostics',
          label: '关于与诊断',
          value: '',
          pending: false,
          target: { kind: 'section', section: 'diagnostics' },
        },
      ],
    ];
  });

  const diagnosticsView = computed<SettingsDiagnosticsView | null>(() => {
    const d = diagnostics();
    if (d === null || !d.ready) return null;
    return formatDiagnosticsView(d);
  });

  const keywords = computed<readonly SettingsBlockKeyword[]>(
    () => blocklist()?.keywords ?? EMPTY_KEYWORDS,
  );
  const ups = computed<readonly SettingsBlockUp[]>(() => blocklist()?.ups ?? EMPTY_UPS);

  const visibleKeywords = computed<readonly SettingsBlockKeyword[]>(() => {
    const list = keywords();
    if (showAllKeywords() || list.length <= BLOCKLIST_PREVIEW_LIMIT) {
      return list;
    }
    return list.slice(0, BLOCKLIST_PREVIEW_LIMIT);
  });

  const visibleUps = computed<readonly SettingsBlockUp[]>(() => {
    const list = ups();
    if (showAllUps() || list.length <= BLOCKLIST_PREVIEW_LIMIT) {
      return list;
    }
    return list.slice(0, BLOCKLIST_PREVIEW_LIMIT);
  });

  const canAddKeyword = computed<boolean>(() => keywords().length < BLOCKLIST_LIMIT);
  const canAddUp = computed<boolean>(() => ups().length < BLOCKLIST_LIMIT);

  function sync(input: SettingsStoreInput): void {
    const p = input.projection ?? null;
    const rawSection =
      p !== null ? p.section || input.sectionFallback || '' : input.sectionFallback;
    const nextSection = normalizeSettingsSection(rawSection);
    const nextSigned = p !== null ? Boolean(p.signed) : Boolean(input.fallbackSigned);
    const nextName = p !== null ? p.name : (input.fallbackName ?? '');
    const rawUid = (p !== null ? p.uid : (input.fallbackUid ?? '0')).trim();
    const nextUid = nextSigned ? (rawUid.length > 0 ? rawUid : '0') : '0';
    const nextAvatar = nextSigned && p !== null ? p.avatarAsset : '';
    const nextPending = p !== null ? Boolean(p.pending) : Boolean(input.fallbackPending);
    const nextLoading = Boolean(input.loading);
    const nextCoarse = p !== null ? Boolean(p.coarse) : Boolean(input.fallbackCoarse);
    const nextValues = sanitizeValues(
      p !== null ? p.values : input.fallbackValues,
      Boolean(input.forceDark),
    );
    const nextCache = p !== null ? p.cacheLabel : (input.fallbackCacheLabel ?? null);
    const nextRules = p !== null ? p.rulesCount : (input.fallbackRulesCount ?? null);
    const nextDiagnostics = p !== null ? p.diagnostics : null;
    const nextBlocklist = p !== null ? p.blocklist : null;

    const sectionChanged = untrack(section) !== nextSection;

    batch(() => {
      if (sectionChanged) {
        section(nextSection);
        draftPattern('');
        draftIsRegex(false);
        keywordError('');
        showAllKeywords(false);
        showAllUps(false);
      }
      if (untrack(signed) !== nextSigned) signed(nextSigned);
      if (untrack(name) !== nextName) name(nextName);
      if (untrack(uid) !== nextUid) uid(nextUid);
      if (untrack(avatarAsset) !== nextAvatar) avatarAsset(nextAvatar);
      if (untrack(pending) !== nextPending) pending(nextPending);
      if (untrack(loading) !== nextLoading) loading(nextLoading);
      if (untrack(coarse) !== nextCoarse) coarse(nextCoarse);
      if (!sameValues(untrack(values), nextValues)) values(nextValues);
      if (untrack(cacheLabel) !== nextCache) cacheLabel(nextCache);
      if (untrack(rulesCount) !== nextRules) rulesCount(nextRules);
      if (!sameDiagnostics(untrack(diagnostics), nextDiagnostics)) {
        diagnostics(nextDiagnostics);
      }
      if (!sameBlocklist(untrack(blocklist), nextBlocklist)) {
        blocklist(nextBlocklist);
      }
    });
  }

  function openAccount(): void {
    emitIntent({ kind: 'go', route: 'login' });
  }

  function logout(): void {
    if (untrack(pending)) return;
    emitIntent({ kind: 'settingsAction', op: 'logout' });
  }

  function openHubLink(target: SettingsHubLinkTarget): void {
    if (target.kind === 'section') {
      emitIntent({ kind: 'go', route: 'settings', params: { section: target.section } });
      return;
    }
    emitIntent({ kind: 'go', route: target.route });
  }

  function selectTheme(mode: ThemeModeValue): void {
    if (untrack(pending)) return;
    emitIntent({ kind: 'settingsUpdate', key: 'themeMode', value: mode });
  }

  function updateSetting(key: string, value: string | number | boolean): void {
    if (untrack(pending)) return;
    if (!isKnownSettingKey(key)) return;
    emitIntent({
      kind: 'settingsUpdate',
      key: key as AllowedSettingKey,
      value,
    });
  }

  function openSelectMenu(key: AllowedSettingSelectKey): void {
    if (untrack(pending)) return;
    if (!isKnownSelectKey(key)) return;
    emitIntent({ kind: 'settingsAction', op: 'openSelectMenu', key });
  }

  function clearCache(): void {
    if (untrack(pending) || untrack(cacheLabel) === null) return;
    emitIntent({ kind: 'settingsAction', op: 'clearCache' });
  }

  function refresh(): void {
    emitIntent({ kind: 'refresh' });
  }

  function importBackup(): void {
    if (untrack(pending)) return;
    emitIntent({ kind: 'settingsAction', op: 'importBackup' });
  }

  function exportBackup(): void {
    if (untrack(pending)) return;
    emitIntent({ kind: 'settingsAction', op: 'exportBackup' });
  }

  function checkUpdate(): void {
    const diag = untrack(diagnostics);
    if (untrack(pending) || diag?.checking === true) return;
    emitIntent({ kind: 'run', command: 'ui.update.check' });
  }

  function copyDiagnostics(): void {
    const diag = untrack(diagnostics);
    if (untrack(pending) || !diag?.hasSummary) return;
    emitIntent({ kind: 'settingsAction', op: 'copyDiagnostics' });
  }

  function setDraftPattern(text: string): void {
    batch(() => {
      draftPattern(text);
      if (untrack(keywordError).length > 0) {
        keywordError('');
      }
    });
  }

  function setDraftIsRegex(isRegex: boolean): void {
    batch(() => {
      draftIsRegex(isRegex);
      if (untrack(keywordError).length > 0) {
        keywordError('');
      }
    });
  }

  function toggleDraftIsRegex(): void {
    setDraftIsRegex(!untrack(draftIsRegex));
  }

  function submitBlockKeyword(): boolean {
    if (untrack(pending) || !untrack(canAddKeyword)) return false;
    const raw = untrack(draftPattern);
    const isRegex = untrack(draftIsRegex);
    const err = validateBlockKeyword(raw, isRegex, untrack(keywords));
    if (err !== null) {
      keywordError(err);
      return false;
    }
    const pattern = raw.trim();
    batch(() => {
      draftPattern('');
      keywordError('');
    });
    emitIntent({
      kind: 'settingsAction',
      op: 'addBlockKeyword',
      pattern,
      isRegex,
    });
    return true;
  }

  function removeBlockKeyword(id: string): void {
    if (untrack(pending) || id.length === 0) return;
    emitIntent({ kind: 'settingsAction', op: 'removeBlockKeyword', id });
  }

  function addBlockUp(mid?: string): void {
    if (untrack(pending) || !untrack(canAddUp)) return;
    if (mid !== undefined && mid.length > 0) {
      emitIntent({ kind: 'settingsAction', op: 'addBlockUp', mid });
      return;
    }
    emitIntent({ kind: 'settingsAction', op: 'addBlockUp' });
  }

  function removeBlockUp(mid: string): void {
    if (untrack(pending) || mid.length === 0) return;
    emitIntent({ kind: 'settingsAction', op: 'removeBlockUp', mid });
  }

  function toggleShowAllKeywords(): void {
    showAllKeywords(!untrack(showAllKeywords));
  }

  function toggleShowAllUps(): void {
    showAllUps(!untrack(showAllUps));
  }

  if (initial !== undefined) {
    sync(initial);
  }

  return {
    section,
    signed,
    account,
    pending,
    loading,
    coarse,
    values,
    cacheLabel,
    rulesCount,
    themeMode,
    themeLabel,
    themeOptions,
    glassMode,
    glassModeLabel,
    hubGroups,
    diagnostics,
    diagnosticsView,
    blocklist,
    keywords,
    visibleKeywords,
    ups,
    visibleUps,
    draftPattern,
    draftIsRegex,
    keywordError,
    showAllKeywords,
    showAllUps,
    canAddKeyword,
    canAddUp,
    sync,
    openAccount,
    logout,
    openHubLink,
    selectTheme,
    updateSetting,
    openSelectMenu,
    clearCache,
    refresh,
    importBackup,
    exportBackup,
    checkUpdate,
    copyDiagnostics,
    setDraftPattern,
    setDraftIsRegex,
    toggleDraftIsRegex,
    submitBlockKeyword,
    removeBlockKeyword,
    addBlockUp,
    removeBlockUp,
    toggleShowAllKeywords,
    toggleShowAllUps,
  };
}
