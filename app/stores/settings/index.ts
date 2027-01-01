import { batch, computed, signal, untrack, type Accessor } from '@lim/signals-runtime';
import {
  normalizeLoadFailure,
  sameLoadFailure,
  type LoadFailure,
  type LoadFailurePhase,
} from '../../contracts/loadFailure';
import type {
  SettingsBlockKeyword,
  SettingsBlockUp,
  SettingsBlocklistProjection,
  SettingsDiagnosticsPlugin,
  SettingsDiagnosticsProjection,
  SettingsProjection,
} from '../../contracts/settings';
import { logoutPrompt } from '../../features/account/logout';
import { livePreferences } from '../../features/playback/quality';
import {
  UI_INTENT_LIMITS,
  clampUnicodeChars,
  emitUiIntent,
  type AllowedSettingKey,
  type AllowedSettingSelectKey,
  type AnchorBoxTuple,
  type UiIntentEmitter,
} from '../../native/uiIntents';
import { numberKey } from '../../router/routes';
import { mode, type Fields, type Mode } from '../../types/preferences';
import { sameArrayBy } from '../../utils/collections';
import { formatBinaryBytes, formatDecimalBytes } from '../../utils/format';
import type { TsOverlayStore } from '../overlay';
import { content, playback } from './keys';
import { resolvePreferences, switchValue } from './resolve';

export { switchValue };
import {
  BLOCKLIST_KEYWORD_MAX_CHARS,
  BLOCKLIST_LIMIT,
  BLOCKLIST_PREVIEW_LIMIT,
  normalizeBlockUpMid,
  validateBlockKeyword,
  validateBlockRegex,
  validateBlockUpMid,
} from './validation';

export {
  BLOCKLIST_KEYWORD_MAX_CHARS,
  BLOCKLIST_LIMIT,
  BLOCKLIST_PREVIEW_LIMIT,
  normalizeBlockUpMid,
  validateBlockKeyword,
  validateBlockRegex,
  validateBlockUpMid,
};

export type Origin =
  | { kind: 'queue' | 'tracks' | 'feed' }
  | { kind: 'page'; generation: number; ticket: number };
type Intent = { id: number; origin: Origin; patch: Fields };
export type QueuePrefs = {
  enabled: boolean;
  mode: Mode;
  auto: boolean;
  restore: boolean;
  resume: boolean;
};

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

export interface SettingsDeps {
  readonly emitIntent?: UiIntentEmitter | undefined;
  readonly overlay?: TsOverlayStore | undefined;
  readonly isUiMounted?: (() => boolean) | undefined;
}

export interface SettingsStoreInput {
  readonly projection?: SettingsProjection | null | undefined;
  readonly loading?: boolean | undefined;
  readonly forceDark?: boolean | undefined;
  readonly sectionFallback?: string | undefined;
  readonly fallbackSigned?: boolean | undefined;
  readonly fallbackName?: string | undefined;
  readonly fallbackUid?: string | undefined;
  readonly fallbackPending?: boolean | undefined;
  readonly fallbackCoarse?: boolean | undefined;
  readonly fallbackMediaCacheBytes?: number | null | undefined;
  readonly fallbackRulesCount?: number | null | undefined;
  readonly loadFailure?: LoadFailure | null | undefined;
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
  readonly loadFailure: Accessor<LoadFailure | null>;
  readonly coarse: Accessor<boolean>;
  readonly values: Accessor<Readonly<Record<string, string | number | boolean | null>>>;
  readonly mediaCacheBytes: Accessor<number | null>;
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
  reset(): void;
  retryLoad(phase?: LoadFailurePhase): void;
  openAccount(): void;
  logout(): void;
  openHubLink(target: SettingsHubLinkTarget): void;
  selectTheme(mode: ThemeModeValue): void;
  updateSetting(key: string, value: string | number | boolean): void;
  openSelectMenu(key: AllowedSettingSelectKey, anchor?: AnchorBoxTuple): void;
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

export const VIDEO_QUALITY_OPTIONS: readonly (readonly [string, string])[] = Object.freeze([
  ['highest', '最高画质'],
  ['1080p60', '1080P60'],
  ['1080p+', '1080P 高码率'],
  ['1080p', '1080P'],
  ['720p', '720P'],
  ['480p', '480P'],
] as const);

export const AUDIO_QUALITY_OPTIONS: readonly (readonly [string, string])[] = Object.freeze([
  ['auto', '自动最高'],
  ['flac', 'Hi-Res 无损'],
  ['high', '高品质'],
  ['standard', '标准'],
] as const);

export const DIAGNOSTICS_PRIVACY_NOTE = '仅包含版本与本地统计，不含账号、Cookie 或私密路径';

const queueKeys = [
  'enablePlayQueue',
  'restoreQueueOnLaunch',
  'resumePlayback',
  'resume_playback',
  'autoPlayNext',
  'autoNext',
  'playMode',
];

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
const DEFAULT_SELECT_ANCHOR: AnchorBoxTuple = Object.freeze([0, 0, 144, 40]);

export function queueValues(v: Fields, base?: QueuePrefs): QueuePrefs {
  const enabled = switchValue(v.enablePlayQueue, null, base?.enabled ?? false);
  const selected = mode(v.playMode) ?? base?.mode ?? 'order';
  return {
    enabled,
    mode: enabled || selected === 'single' ? selected : 'order',
    auto: switchValue(v.autoPlayNext, v.autoNext, base?.auto ?? false),
    restore: enabled && switchValue(v.restoreQueueOnLaunch, null, base?.restore ?? false),
    resume: switchValue(v.resumePlayback, v.resume_playback, base?.resume ?? true),
  };
}

function apply(base: Fields, patch: Fields) {
  const next = { ...base };
  for (const [key, value] of Object.entries(patch)) {
    if (value === null) delete next[key];
    else if (key === 'danmaku' && typeof value === 'object' && !Array.isArray(value)) {
      next.danmaku = { ...(typeof base.danmaku === 'object' ? base.danmaku : {}), ...value };
    } else next[key] = value;
  }
  for (const [primary, alias] of [
    ['autoPlayNext', 'autoNext'],
    ['showSubtitles', 'subtitleEnabled'],
  ] as const) {
    const value = patch[primary] === undefined ? patch[alias] : patch[primary];
    if (typeof value === 'boolean') next[primary] = next[alias] = value;
    if (value === null && typeof patch[alias] !== 'boolean') {
      delete next[primary];
      delete next[alias];
    }
  }
  if (typeof patch.showDanmaku === 'boolean' && next.danmaku && typeof next.danmaku === 'object') {
    const enabled = (patch.danmaku as Fields | undefined)?.enabled;
    if (!patch.showDanmaku || typeof enabled !== 'boolean')
      next.danmaku = { ...next.danmaku, enabled: patch.showDanmaku };
  }
  if (patch.themeMode === 'system' || patch.themeMode === 'dark' || patch.themeMode === 'light')
    next.followSystem = patch.themeMode === 'system';
  if (patch.enablePlayQueue === false) next.restoreQueueOnLaunch = false;
  return next;
}

// Project just the fields consumed by already mounted native controls. Missing
// chapter/queue flags have a separate meaning for an existing track or list.
function presentation(v: Fields) {
  const dm = v.danmaku && typeof v.danmaku === 'object' ? (v.danmaku as Fields) : {};
  const language = typeof v.subtitlePreferredLan === 'string' ? v.subtitlePreferredLan.trim() : '';
  const comments = v.showDanmaku === true;
  const subtitles = switchValue(v.showSubtitles, v.subtitleEnabled, false);
  return Object.freeze({
    queue: v.enablePlayQueue === true,
    keepQueue: v.enablePlayQueue !== false,
    chapters: v.showVideoChapters === true,
    keepChapters: v.showVideoChapters !== false,
    mini: v.enableMiniPlayer !== false,
    history: v.showSearchHistory !== false,
    auto: switchValue(v.autoPlayNext, v.autoNext, false),
    aspect: typeof v.aspectRatio === 'string' ? v.aspectRatio : '',
    mirror: v.mirrorHorizontal === true,
    subtitles,
    comments,
    defaultComments: dm.enabled !== false,
    danmaku: comments && dm.enabled !== false,
    language: language || 'zh-CN',
    style: Object.freeze({
      opacity: dm.opacity,
      speed: dm.speed,
      area: dm.area,
      fontSize: dm.fontSize,
      blockScroll: dm.blockScroll,
      blockTop: dm.blockTop,
      blockBottom: dm.blockBottom,
      preventOverlap: dm.preventOverlap,
    }),
  });
}
export const emptyPresentation = presentation({});

// Device preferences have a single ordered write stream. A completion changes
// the confirmed values, then any newer intent is projected over those values.
export function canCommit(saving: boolean, pending: boolean) {
  return pending && !saving;
}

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
  const storageLabel = formatDecimalBytes(d.storageBytes);
  const local = `${localLabels.map((label, idx) => `${label} ${d.counts[idx] ?? 0}`).join(' · ')} · 缓存 ${storageLabel}`;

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

export function formatDiagnosticsSummary(d: SettingsDiagnosticsProjection): string {
  const app = d.appName.trim();
  const displayName = app && app !== 'MiaoMusic' ? app : d.fallbackName || 'MiaoBili';
  const ver = d.buildVersion || d.appVersion;
  const versionPart = `${displayName} v${ver}${d.buildCommit ? ` · ${d.buildCommit}` : ''}`;
  const header = [versionPart, d.platform, d.arch]
    .filter((part) => part.trim().length > 0)
    .join(' · ');

  const pluginNames = d.plugins.map((p) => {
    const v = p.version.replace(/^[vV]+/, '');
    return `${p.name}${v ? ` v${v}` : ''}${p.enabled ? '' : '（已停用）'}`;
  });
  const pluginCount = Math.max(d.pluginCount, d.plugins.length);
  const pluginLine =
    pluginNames.length > 0
      ? `已安装插件 ${pluginCount} 个：${pluginNames.join('、')}`
      : `已安装插件 ${pluginCount} 个`;

  const countsLine = [
    `收藏夹 ${d.counts[0] ?? 0}`,
    `收藏视频 ${d.counts[1] ?? 0}`,
    `历史记录 ${d.counts[2] ?? 0}`,
    `片段书签 ${d.counts[3] ?? 0}`,
    `音频场景 ${d.counts[4] ?? 0}`,
    `本地歌词 ${d.counts[5] ?? 0}`,
    `缓存 ${formatDecimalBytes(d.storageBytes)} (${formatBinaryBytes(d.storageBytes)})`,
  ].join(' · ');

  const sanitized = [header, pluginLine, countsLine]
    .join('\n')
    .replace(/:\/\//g, ' ')
    .replace(/\0/g, '');
  return clampUnicodeChars(sanitized, UI_INTENT_LIMITS.diagnosticsText);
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

function samePlugin(l: SettingsDiagnosticsPlugin, r: SettingsDiagnosticsPlugin): boolean {
  return l.name === r.name && l.version === r.version && l.enabled === r.enabled;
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
    a.storageBytes !== b.storageBytes
  ) {
    return false;
  }
  for (let i = 0; i < 6; i++) {
    if (a.counts[i] !== b.counts[i]) return false;
  }
  return sameArrayBy(a.plugins, b.plugins, samePlugin);
}

function sameKeyword(l: SettingsBlockKeyword, r: SettingsBlockKeyword): boolean {
  return l.id === r.id && l.pattern === r.pattern && l.isRegex === r.isRegex;
}

function sameUp(l: SettingsBlockUp, r: SettingsBlockUp): boolean {
  return l.mid === r.mid && l.name === r.name;
}

function sameBlocklist(
  a: SettingsBlocklistProjection | null,
  b: SettingsBlocklistProjection | null,
): boolean {
  if (a === b) return true;
  if (a === null || b === null) return false;
  return (
    a.ready === b.ready &&
    sameArrayBy(a.keywords, b.keywords, sameKeyword) &&
    sameArrayBy(a.ups, b.ups, sameUp)
  );
}

function normalizeThemeMode(raw: unknown): ThemeModeValue {
  if (raw === 'system' || raw === 'light' || raw === 'dark') {
    return raw;
  }
  return 'light';
}

function resolveSelectMenuSpec(
  key: AllowedSettingSelectKey,
  currentValues: Readonly<Record<string, string | number | boolean | null>>,
): {
  readonly options: readonly (readonly [string | number, string])[];
  readonly selectedIndex: number;
} {
  switch (key) {
    case 'glassMode': {
      const resolved = resolvePreferences(['appearance'], currentValues as Fields, '', []).values
        .glassMode;
      const idx = GLASS_OPTIONS.findIndex(([v]) => v === resolved);
      return { options: GLASS_OPTIONS, selectedIndex: idx };
    }
    case 'preferredVideoQualityWifi':
    case 'preferredVideoQualityCellular': {
      const resolved = resolvePreferences(['playback'], currentValues as Fields, '', []).values[
        key
      ];
      const idx = VIDEO_QUALITY_OPTIONS.findIndex(([v]) => v === resolved);
      return { options: VIDEO_QUALITY_OPTIONS, selectedIndex: idx };
    }
    case 'preferredAudioQuality': {
      const resolved = resolvePreferences(['playback'], currentValues as Fields, '', []).values
        .preferredAudioQuality;
      const idx = AUDIO_QUALITY_OPTIONS.findIndex(([v]) => v === resolved);
      return { options: AUDIO_QUALITY_OPTIONS, selectedIndex: idx };
    }
    case 'preferredLiveQuality': {
      const raw = currentValues[key];
      const qn = typeof raw === 'string' && raw !== raw.trim() ? '0' : numberKey(raw);
      const idx = livePreferences.findIndex(([v]) => String(v) === qn);
      return { options: livePreferences, selectedIndex: idx };
    }
  }
}

export class Settings {
  private serial = 0;
  private readonly persisted = signal<Fields>({});
  private readonly writes = signal<readonly Intent[]>([]);
  private get confirmed() {
    return this.persisted();
  }
  private get pending() {
    return this.writes();
  }
  private readonly projected = computed(() =>
    // The requested category is already in the address. Only offer a saved
    // category as a future home default after its transaction succeeds.
    this.pending.reduce<Fields>((v, r) => (r.origin.kind === 'feed' ? v : apply(v, r.patch)), {
      ...this.confirmed,
    }),
  );
  // Lease-safe mirror of `projected` for live mounted UI effects (`page.values`
  // and `uiDisplay`). Outside a mounted UiEngine (`!isUiMounted()`), mutations
  // sync immediately; while mounted, `syncUiProjection()` commits under an
  // active `&mut UiEngine` lease so headless `Program::session` RPC calls never
  // fire DOM effects without a lease.
  private readonly isUiMounted: () => boolean;
  private readonly uiProjected = signal<Fields>({});
  private lastSyncedProjected: Fields | null = null;
  readonly display = computed(() => presentation(this.projected()));
  readonly uiDisplay = computed(() => presentation(this.uiProjected()));
  // The detail rail offers a manual prompt, distinct from restoring a queue.
  // Keep the original defaults for absent keys and the detail alias order.
  readonly reading = computed(() => {
    const v = this.projected();
    return Object.freeze({
      comments: v.showComments !== false,
      badges: v.showCommentBadges === true,
      related: v.showRelated !== false,
      subtitles: v.showSubtitles === true,
      chapters: this.display().chapters,
      queue: this.display().queue,
      auto: switchValue(v.autoNext, v.autoPlayNext, false),
      prompt: Object.freeze({
        automatic: v.resumePlayback === true,
        show: v.showResumePrompt === true,
        sync: v.syncCloudHistory !== false,
      }),
    });
  });
  readonly theme = computed(() => {
    const value = this.projected();
    return typeof value.themeMode === 'string'
      ? value.themeMode
      : value.followSystem
        ? 'system'
        : 'light';
  });
  private active: number | null = null;
  private rev = 0;

  readonly page: SettingsStore;

  constructor(deps?: SettingsDeps) {
    const emitIntent: UiIntentEmitter = deps?.emitIntent ?? emitUiIntent;
    const overlay = deps?.overlay;
    this.isUiMounted = deps?.isUiMounted ?? (() => false);

    const sectionSig = signal<SettingsSectionId>('hub');
    const signedSig = signal(false);
    const nameSig = signal('');
    const uidSig = signal('0');
    const avatarAssetSig = signal('');
    const pendingSig = signal(false);
    const loadingSig = signal(false);
    const loadFailureSig = signal<LoadFailure | null>(null);
    const coarseSig = signal(false);
    const forceDarkSig = signal(false);
    const mediaCacheBytesSig = signal<number | null>(null);
    const rulesCountSig = signal<number | null>(null);
    const diagnosticsSig = signal<SettingsDiagnosticsProjection | null>(null);
    const blocklistSig = signal<SettingsBlocklistProjection | null>(null);

    const draftPatternSig = signal('');
    const draftIsRegexSig = signal(false);
    const keywordErrorSig = signal('');
    const showAllKeywordsSig = signal(false);
    const showAllUpsSig = signal(false);

    // Single source of truth for preference values: derived directly from `this.projected()`
    // via the lease-safe `uiProjected` mirror, only overlaying `themeMode: 'dark'` when
    // `forceDark()` is active.
    const values = computed<Readonly<Record<string, string | number | boolean | null>>>((prev) => {
      const next = sanitizeValues(this.uiProjected(), forceDarkSig());
      if (prev !== undefined && sameValues(prev, next)) {
        return prev;
      }
      return next;
    });

    const cacheLabel = computed<string | null>(() => {
      const bytes = mediaCacheBytesSig();
      if (bytes === null || !Number.isFinite(bytes) || bytes < 0) {
        return null;
      }
      return formatDecimalBytes(bytes);
    });

    const resolvedAppearance = computed(() =>
      resolvePreferences(['general', 'appearance'], values() as Fields, '', []),
    );

    const themeMode = computed<ThemeModeValue>(() =>
      normalizeThemeMode(resolvedAppearance().values.themeMode),
    );

    const themeLabel = computed<string>(() => {
      const current = themeMode();
      return THEME_OPTIONS.find(([v]) => v === current)?.[1] ?? '';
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
      const isSigned = signedSig();
      const trimmedName = nameSig().trim();
      const rawUid = uidSig().trim();
      const cleanUid = rawUid.length > 0 ? rawUid : '0';
      const next: SettingsAccountView = isSigned
        ? {
            signed: true,
            name: trimmedName || '我的账号',
            subtitle: `UID ${cleanUid}`,
            uid: cleanUid,
            avatarAsset: avatarAssetSig(),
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
      const rules = rulesCountSig();
      const isLoading = loadingSig();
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
      const d = diagnosticsSig();
      if (d === null || !d.ready) return null;
      return formatDiagnosticsView(d);
    });

    const keywords = computed<readonly SettingsBlockKeyword[]>(
      () => blocklistSig()?.keywords ?? EMPTY_KEYWORDS,
    );
    const ups = computed<readonly SettingsBlockUp[]>(() => blocklistSig()?.ups ?? EMPTY_UPS);

    const visibleKeywords = computed<readonly SettingsBlockKeyword[]>(() => {
      const list = keywords();
      if (showAllKeywordsSig() || list.length <= BLOCKLIST_PREVIEW_LIMIT) {
        return list;
      }
      return list.slice(0, BLOCKLIST_PREVIEW_LIMIT);
    });

    const visibleUps = computed<readonly SettingsBlockUp[]>(() => {
      const list = ups();
      if (showAllUpsSig() || list.length <= BLOCKLIST_PREVIEW_LIMIT) {
        return list;
      }
      return list.slice(0, BLOCKLIST_PREVIEW_LIMIT);
    });

    const canAddKeyword = computed<boolean>(() => keywords().length < BLOCKLIST_LIMIT);
    const canAddUp = computed<boolean>(() => ups().length < BLOCKLIST_LIMIT);

    const sync = (input: SettingsStoreInput): void => {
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
      const nextForceDark = Boolean(input.forceDark ?? p?.forceDark);
      const nextMediaCacheBytes =
        p !== null ? p.mediaCacheBytes : (input.fallbackMediaCacheBytes ?? null);
      const nextRules = p !== null ? p.rulesCount : (input.fallbackRulesCount ?? null);
      const nextDiagnostics = p !== null ? p.diagnostics : null;
      const nextBlocklist = p !== null ? p.blocklist : null;
      const nextLoadFailure = normalizeLoadFailure(input.loadFailure);

      const sectionChanged = untrack(sectionSig) !== nextSection;

      batch(() => {
        this.syncUiProjection();
        if (sectionChanged) {
          sectionSig(nextSection);
          draftPatternSig('');
          draftIsRegexSig(false);
          keywordErrorSig('');
          showAllKeywordsSig(false);
          showAllUpsSig(false);
        }
        if (untrack(signedSig) !== nextSigned) signedSig(nextSigned);
        if (untrack(nameSig) !== nextName) nameSig(nextName);
        if (untrack(uidSig) !== nextUid) uidSig(nextUid);
        if (untrack(avatarAssetSig) !== nextAvatar) avatarAssetSig(nextAvatar);
        if (untrack(pendingSig) !== nextPending) pendingSig(nextPending);
        if (untrack(loadingSig) !== nextLoading) loadingSig(nextLoading);
        if (!sameLoadFailure(untrack(loadFailureSig), nextLoadFailure)) {
          loadFailureSig(nextLoadFailure);
        }
        if (untrack(coarseSig) !== nextCoarse) coarseSig(nextCoarse);
        if (untrack(forceDarkSig) !== nextForceDark) forceDarkSig(nextForceDark);
        if (untrack(mediaCacheBytesSig) !== nextMediaCacheBytes) {
          mediaCacheBytesSig(nextMediaCacheBytes);
        }
        if (untrack(rulesCountSig) !== nextRules) rulesCountSig(nextRules);
        if (!sameDiagnostics(untrack(diagnosticsSig), nextDiagnostics)) {
          diagnosticsSig(nextDiagnostics);
        }
        if (!sameBlocklist(untrack(blocklistSig), nextBlocklist)) {
          blocklistSig(nextBlocklist);
        }
      });
    };

    const reset = (): void => {
      batch(() => {
        if (untrack(sectionSig) !== 'hub') sectionSig('hub');
        if (untrack(signedSig)) signedSig(false);
        if (untrack(nameSig) !== '') nameSig('');
        if (untrack(uidSig) !== '0') uidSig('0');
        if (untrack(avatarAssetSig) !== '') avatarAssetSig('');
        if (untrack(pendingSig)) pendingSig(false);
        if (untrack(loadingSig)) loadingSig(false);
        if (untrack(loadFailureSig) !== null) loadFailureSig(null);
        if (untrack(coarseSig)) coarseSig(false);
        if (untrack(forceDarkSig)) forceDarkSig(false);
        if (untrack(mediaCacheBytesSig) !== null) mediaCacheBytesSig(null);
        if (untrack(rulesCountSig) !== null) rulesCountSig(null);
        if (untrack(diagnosticsSig) !== null) diagnosticsSig(null);
        if (untrack(blocklistSig) !== null) blocklistSig(null);
        if (untrack(draftPatternSig) !== '') draftPatternSig('');
        if (untrack(draftIsRegexSig)) draftIsRegexSig(false);
        if (untrack(keywordErrorSig) !== '') keywordErrorSig('');
        if (untrack(showAllKeywordsSig)) showAllKeywordsSig(false);
        if (untrack(showAllUpsSig)) showAllUpsSig(false);
      });
    };

    const retryLoad = (phase?: LoadFailurePhase): void => {
      const resolvedPhase = phase ?? untrack(loadFailureSig)?.phase;
      if (resolvedPhase !== undefined) {
        emitIntent({ kind: 'retry', phase: resolvedPhase });
      } else {
        emitIntent({ kind: 'retry' });
      }
    };

    const openAccount = (): void => {
      emitIntent({ kind: 'go', route: 'login' });
    };

    const logout = (): void => {
      if (untrack(pendingSig)) return;
      const runLogout = () => {
        if (!untrack(pendingSig)) {
          emitIntent({ kind: 'settingsAction', op: 'logout' });
        }
      };
      if (overlay !== undefined) {
        overlay.openConfirm({
          title: '退出登录',
          message: logoutPrompt,
          confirmLabel: '退出',
          cancelLabel: '取消',
          danger: true,
          onConfirm: runLogout,
        });
        return;
      }
      runLogout();
    };

    const openHubLink = (target: SettingsHubLinkTarget): void => {
      if (target.kind === 'section') {
        emitIntent({ kind: 'go', route: 'settings', params: { section: target.section } });
        return;
      }
      emitIntent({ kind: 'go', route: target.route });
    };

    const selectTheme = (nextMode: ThemeModeValue): void => {
      if (untrack(pendingSig)) return;
      emitIntent({ kind: 'settingsUpdate', key: 'themeMode', value: nextMode });
    };

    const updateSetting = (key: string, value: string | number | boolean): void => {
      if (untrack(pendingSig)) return;
      if (!isKnownSettingKey(key)) return;
      emitIntent({
        kind: 'settingsUpdate',
        key: key as AllowedSettingKey,
        value,
      });
    };

    const openSelectMenu = (key: AllowedSettingSelectKey, anchor?: AnchorBoxTuple): void => {
      if (untrack(pendingSig)) return;
      if (!isKnownSelectKey(key)) return;
      if (overlay === undefined) return;
      const spec = resolveSelectMenuSpec(key, untrack(values));
      overlay.openMenu({
        kind: 'select',
        items: spec.options.map(([val, label], idx) => ({
          key: String(val),
          label,
          selected: idx === spec.selectedIndex,
        })),
        anchor: anchor ?? DEFAULT_SELECT_ANCHOR,
        initialFocusIndex: spec.selectedIndex >= 0 ? spec.selectedIndex : 0,
        onSelect: (index) => {
          const picked = spec.options[index];
          if (picked !== undefined) {
            updateSetting(key, picked[0]);
          }
        },
      });
    };

    const clearCache = (): void => {
      if (untrack(pendingSig) || untrack(cacheLabel) === null) return;
      const runClear = () => {
        if (!untrack(pendingSig) && untrack(cacheLabel) !== null) {
          emitIntent({ kind: 'settingsAction', op: 'clearCache' });
        }
      };
      if (overlay !== undefined) {
        overlay.openConfirm({
          title: '清理缓存',
          message: '清理临时媒体缓存？已下载的离线文件将保留。',
          confirmLabel: '清理',
          cancelLabel: '取消',
          danger: true,
          onConfirm: runClear,
        });
        return;
      }
      runClear();
    };

    const refresh = (): void => {
      emitIntent({ kind: 'refresh' });
    };

    const importBackup = (): void => {
      if (untrack(pendingSig)) return;
      emitIntent({ kind: 'settingsAction', op: 'importBackup' });
    };

    const exportBackup = (): void => {
      if (untrack(pendingSig)) return;
      emitIntent({ kind: 'settingsAction', op: 'exportBackup' });
    };

    const checkUpdate = (): void => {
      const diag = untrack(diagnosticsSig);
      if (untrack(pendingSig) || diag?.checking === true) return;
      emitIntent({ kind: 'run', command: 'ui.update.check' });
    };

    const copyDiagnostics = (): void => {
      const diag = untrack(diagnosticsSig);
      if (untrack(pendingSig) || !diag?.hasSummary) return;
      emitIntent({
        kind: 'settingsAction',
        op: 'copyDiagnostics',
        text: formatDiagnosticsSummary(diag),
      });
    };

    const setDraftPattern = (text: string): void => {
      batch(() => {
        draftPatternSig(text);
        if (untrack(keywordErrorSig).length > 0) {
          keywordErrorSig('');
        }
      });
    };

    const setDraftIsRegex = (isRegex: boolean): void => {
      batch(() => {
        draftIsRegexSig(isRegex);
        if (untrack(keywordErrorSig).length > 0) {
          keywordErrorSig('');
        }
      });
    };

    const toggleDraftIsRegex = (): void => {
      setDraftIsRegex(!untrack(draftIsRegexSig));
    };

    const submitBlockKeyword = (): boolean => {
      if (untrack(pendingSig) || !untrack(canAddKeyword)) return false;
      const raw = untrack(draftPatternSig);
      const isRegex = untrack(draftIsRegexSig);
      const err = validateBlockKeyword(raw, isRegex, untrack(keywords));
      if (err !== null) {
        keywordErrorSig(err);
        return false;
      }
      const pattern = raw.trim();
      batch(() => {
        draftPatternSig('');
        keywordErrorSig('');
      });
      emitIntent({
        kind: 'settingsAction',
        op: 'addBlockKeyword',
        pattern,
        isRegex,
      });
      return true;
    };

    const removeBlockKeyword = (id: string): void => {
      if (untrack(pendingSig) || id.length === 0) return;
      emitIntent({ kind: 'settingsAction', op: 'removeBlockKeyword', id });
    };

    const addBlockUp = (mid?: string): void => {
      if (untrack(pendingSig) || !untrack(canAddUp)) return;
      if (mid !== undefined) {
        const normalized = normalizeBlockUpMid(mid);
        if (normalized !== null && validateBlockUpMid(normalized, untrack(ups)) === null) {
          emitIntent({ kind: 'settingsAction', op: 'addBlockUp', mid: normalized });
        }
        return;
      }
      if (overlay !== undefined) {
        overlay.openInput({
          title: '屏蔽 UP 主',
          label: '输入要屏蔽的 UP 主 UID',
          placeholder: '请输入正整数 UID',
          confirmLabel: '屏蔽',
          cancelLabel: '取消',
          maxLength: 20,
          validate: (value) => validateBlockUpMid(value, untrack(ups)),
          onSubmit: (value) => {
            if (untrack(pendingSig) || !untrack(canAddUp)) return;
            const normalized = normalizeBlockUpMid(value);
            if (normalized !== null) {
              emitIntent({ kind: 'settingsAction', op: 'addBlockUp', mid: normalized });
            }
          },
        });
      }
    };

    const removeBlockUp = (mid: string): void => {
      if (untrack(pendingSig) || mid.length === 0) return;
      emitIntent({ kind: 'settingsAction', op: 'removeBlockUp', mid });
    };

    const toggleShowAllKeywords = (): void => {
      showAllKeywordsSig(!untrack(showAllKeywordsSig));
    };

    const toggleShowAllUps = (): void => {
      showAllUpsSig(!untrack(showAllUpsSig));
    };

    this.page = {
      section: sectionSig,
      signed: signedSig,
      account,
      pending: pendingSig,
      loading: loadingSig,
      loadFailure: loadFailureSig,
      coarse: coarseSig,
      values,
      mediaCacheBytes: mediaCacheBytesSig,
      cacheLabel,
      rulesCount: rulesCountSig,
      themeMode,
      themeLabel,
      themeOptions,
      glassMode,
      glassModeLabel,
      hubGroups,
      diagnostics: diagnosticsSig,
      diagnosticsView,
      blocklist: blocklistSig,
      keywords,
      visibleKeywords,
      ups,
      visibleUps,
      draftPattern: draftPatternSig,
      draftIsRegex: draftIsRegexSig,
      keywordError: keywordErrorSig,
      showAllKeywords: showAllKeywordsSig,
      showAllUps: showAllUpsSig,
      canAddKeyword,
      canAddUp,
      sync,
      reset,
      retryLoad,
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

  get loadFailure(): Accessor<LoadFailure | null> {
    return this.page.loadFailure;
  }
  retryLoad(phase?: LoadFailurePhase): void {
    this.page.retryLoad(phase);
  }
  get revision() {
    return this.rev;
  }
  get saving() {
    return this.pending.length > 0;
  }
  get savingQueue() {
    return this.pending.some(
      (r) =>
        r.origin.kind === 'queue' ||
        queueKeys.some((k) => Object.prototype.hasOwnProperty.call(r.patch, k)),
    );
  }
  get values() {
    return { ...this.projected() };
  }
  // Only acknowledge durable policy changes after the transaction. The
  // settings controls can already show pending edits at this point.
  get policy() {
    return {
      mini: this.confirmed.enableMiniPlayer !== false,
      restore: this.queue.restore,
    };
  }
  get queue() {
    return queueValues(this.confirmed);
  }
  projectQueue(base: QueuePrefs) {
    return this.pending.reduce((p, r) => queueValues(r.patch, p), base);
  }
  syncUiProjection(): void {
    const next = untrack(this.projected);
    if (this.lastSyncedProjected === next) {
      return;
    }
    this.lastSyncedProjected = next;
    this.uiProjected(next);
  }
  private maybeSyncUi(): void {
    if (!this.isUiMounted()) {
      this.syncUiProjection();
    }
  }
  stage(origin: Origin, patch: Fields) {
    const id = ++this.serial;
    this.writes([...this.pending, { id, origin, patch }]);
    this.rev++;
    this.maybeSyncUi();
    return id;
  }
  next() {
    const head = this.pending[0];
    if (!canCommit(this.active !== null, this.pending.length > 0) || !head) return null;
    this.active = head.id;
    return { id: head.id, patch: head.patch };
  }
  finish(id: number, values: Fields | null) {
    if (this.active !== id) return null;
    this.active = null;
    const first = this.pending[0];
    if (!first || first.id !== id) return null;
    batch(() => {
      this.rev++;
      this.writes(this.pending.slice(1));
      if (values) this.persisted({ ...values });
      this.maybeSyncUi();
    });
    return first;
  }
  // Cancellation detaches the old receipt but keeps the native write barrier
  // until the active task actually returns.
  invalidate(values?: Fields | null) {
    batch(() => {
      this.rev++;
      if (values) this.persisted({ ...values });
      this.writes([]);
      this.maybeSyncUi();
    });
  }
  replace(values: Fields, revision: number) {
    if (this.revision !== revision || this.saving) return false;
    this.persisted({ ...values });
    this.rev++;
    this.maybeSyncUi();
    return true;
  }
  observeQueue(value: Fields, revision?: number) {
    if (revision !== undefined && revision !== this.rev) return;
    const next = { ...this.confirmed };
    for (const key of queueKeys) {
      if (value[key] == null) delete next[key];
      else next[key] = value[key];
    }
    this.persisted(next);
    this.maybeSyncUi();
  }
}

export type CreateSettingsStoreInitial = SettingsStoreInput & {
  readonly initialValues?: Fields | undefined;
};

/**
 * Convenience factory for isolated store/view tests.
 * Application code should construct a single `new Settings(deps)` in `createOwners.ts`
 * and pass `settings.page` via `DomainStores.settings`.
 */
export function createSettingsStore(
  deps?: SettingsDeps | UiIntentEmitter,
  initial?: CreateSettingsStoreInitial,
): SettingsStore {
  const resolvedDeps: SettingsDeps =
    typeof deps === 'function' ? { emitIntent: deps } : (deps ?? {});
  const owner = new Settings(resolvedDeps);
  if (initial?.initialValues !== undefined) {
    owner.invalidate(initial.initialValues);
  }
  if (initial !== undefined) {
    owner.page.sync(initial);
  }
  return owner.page;
}
