import { resolvePreferences as preferences } from './preferencesValues';
import type { Fields } from '../library/policy';
import { numberKey } from '../router/routes';
import { content, playback, sections, shortcuts } from '../views/preferences';

type Options = readonly (readonly [string | number, string])[];
const themes = [
  ['system', '跟随系统'],
  ['light', '浅色'],
  ['dark', '深色'],
] as const;
const glass = [
  ['auto', '自动'],
  ['liquid', '液态玻璃 · 质量'],
  ['liquidPerformance', '液态玻璃 · 性能'],
  ['blur', '高斯模糊'],
  ['tint', '半透明底色'],
] as const;
const video = [
  ['highest', '最高画质'],
  ['1080p60', '1080P60'],
  ['1080p+', '1080P 高码率'],
  ['1080p', '1080P'],
  ['720p', '720P'],
  ['480p', '480P'],
] as const;
const audio = [
  ['auto', '自动最高'],
  ['flac', 'Hi-Res 无损'],
  ['high', '高品质'],
  ['standard', '标准'],
] as const;
const live = [
  [0, '自动'],
  [80, '流畅'],
  [150, '高清'],
  [250, '超清'],
  [400, '蓝光'],
  [10000, '原画'],
  [20000, '4K'],
] as const;
const controls = { ...content, ...playback };

function select(key: string, options: Options, selected: unknown, fallback = '请选择') {
  const items = options.map(([value, label]) => ({
    label,
    active: value === selected,
    patch: { [key]: value },
  }));
  return {
    kind: 'select' as const,
    items,
    label: items.find((item) => item.active)?.label ?? fallback,
  };
}

export function controlRows(
  keys: readonly string[],
  settings: Fields,
  cache: string | null,
  loading: boolean,
  resolved?: ReturnType<typeof preferences>,
) {
  const groups = [];
  if (keys.some((key) => Object.prototype.hasOwnProperty.call(content, key)))
    groups.push('content');
  if (keys.some((key) => Object.prototype.hasOwnProperty.call(playback, key)))
    groups.push('playback');
  const { values, disabled } = resolved ?? preferences(groups, settings, '', []);
  return keys.map((key) => {
    if (key === 'backup')
      return {
        title: '备份与迁移',
        hint: '备份或合并导入本地收藏夹与片段书签 (.miaobili.json / \u200b.miaomusic.json)',
        control: {
          kind: 'backup' as const,
          importLabel: '导入备份',
          exportLabel: '导出备份',
          importPrompt: '输入要合并的 .json 备份文件完整路径',
          exportPrompt: '保存到新的 .json 文件，输入完整路径',
        },
      };
    if (key === 'cache')
      return {
        title: '本地缓存',
        hint: '',
        control: {
          kind: 'cache' as const,
          value: cache,
          retry: cache === null && !loading ? '重新读取' : null,
          label: '清理缓存',
        },
      };
    if (!Object.prototype.hasOwnProperty.call(controls, key))
      throw new Error('Unknown preference control');
    const [title, hint] = controls[key as keyof typeof controls];
    const value = values[key];
    switch (key) {
      case 'preferredVideoQualityWifi':
      case 'preferredVideoQualityCellular':
        return { title, hint, control: select(key, video, value) };
      case 'preferredAudioQuality':
        return { title, hint, control: select(key, audio, value) };
      case 'preferredLiveQuality': {
        const raw = settings[key];
        // Compare decimal text. Unknown native QNs display 自动 with no active option.
        const qn = typeof raw === 'string' && raw !== raw.trim() ? '0' : numberKey(raw);
        const selected = live.find(([value]) => String(value) === qn)?.[0];
        return { title, hint, control: select(key, live, selected, '自动') };
      }
      default: {
        if (typeof value !== 'boolean') throw new Error('Missing preference value');
        return {
          title,
          hint,
          control: {
            kind: 'toggle' as const,
            key,
            on: value,
            patch: disabled.includes(key) ? null : { [key]: !value },
          },
        };
      }
    }
  });
}

export function appearance(settings: Fields, resolved?: ReturnType<typeof preferences>) {
  const { values } = resolved ?? preferences(['appearance'], settings, '', []);
  return {
    themes: themes.map(([value, label]) => ({
      label,
      active: value === values.themeMode,
      dark: [value === 'dark', value !== 'light'],
      patch: { themeMode: value },
    })),
    title: '玻璃效果',
    rows: [
      {
        title: '材质',
        hint: '质量版以全分辨率渲染，性能版降低模糊层采样精度',
        control: select('glassMode', glass, values.glassMode),
      },
    ],
  };
}

type Hub = {
  type: 'hub';
  settings: Fields;
  rules: number | null;
  loading: boolean;
  status: string;
  name: string;
  uid: string;
};
function hub(e: Hub) {
  const { values, signed } = preferences(['general'], e.settings, e.status, []);
  const theme = themes.find(([v]) => v === values.themeMode)?.[1] ?? '';
  const link = (section: keyof typeof sections, value = '', pending = false) => ({
    dest: 'settings',
    section,
    label: sections[section],
    value,
    pending,
  });
  const direct = (dest: 'plugins' | 'downloads', label: string) => ({
    dest,
    label,
    value: '',
    pending: false,
  });
  return {
    signed,
    name: signed ? e.name : '登录',
    tip: signed ? 'UID ' + e.uid : '登录后同步账号数据',
    account: 'login',
    logout: '退出',
    groups: [
      [link('appearance', theme), link('content'), link('shortcuts')],
      [
        link('playback'),
        link(
          'blocklist',
          e.rules === null ? '' : e.rules + ' 条规则',
          e.rules === null && e.loading,
        ),
        direct('plugins', '插件管理'),
      ],
      [link('storage'), direct('downloads', '离线缓存'), link('backup')],
      [link('diagnostics')],
    ],
  };
}

type Login = {
  type: 'login';
  status: string;
  sessionExpired: boolean;
  authenticated: boolean;
  hasQr: boolean;
  pending: boolean;
  loading: boolean;
};
function login(e: Login) {
  const expired = e.status === 'expired';
  const poll = e.hasQr && !expired;
  const requesting = !poll && (e.pending || (e.loading && !e.authenticated));
  return {
    signed: e.status === 'authenticated' && !poll && !e.sessionExpired,
    poll,
    requesting,
    busy: requesting || e.pending,
    label: expired ? '重新获取二维码' : poll ? '刷新状态' : '获取二维码',
    later: '稍后登录',
    dest: 'search',
    links: [
      { dest: 'favorites', label: '我的收藏' },
      { dest: 'history', label: '云端历史', tab: 'cloud' },
      { dest: 'later', label: '稍后再看' },
      { dest: 'messages', label: '我的消息' },
    ],
  };
}

type Diagnostic = {
  type: 'diagnostics';
  app: string;
  fallback: string;
  version: string;
  platform: string;
  build: { version: string; commit: string; android: boolean; channel: string };
  checking: boolean;
  plugins: { name: string; version: string; enabled: boolean }[];
  counts: string[];
  cache: string;
};
function diagnostics(e: Diagnostic) {
  const app = e.app.trim();
  const { build } = e;
  const version =
    (app && app !== 'MiaoMusic' ? app : e.fallback) +
    ' v' +
    (build.version || e.version) +
    (build.commit ? ' · ' + build.commit : '') +
    (build.android && build.channel === 'debug' ? ' (debug)' : '');
  const platform = e.platform.trim().toLowerCase();
  const system = ['desktop', 'electron', 'linux', 'macos', 'windows'].includes(platform)
    ? 'Desktop · LIM'
    : ['mobile', 'android'].includes(platform)
      ? 'Android'
      : e.platform;
  const plugins = e.plugins.map((p) => {
    const v = p.version.replace(/^[vV]+/, '');
    return p.name + (v ? ' v' + v : '') + (p.enabled ? '' : '（已停用）');
  });
  const local =
    ['收藏夹', '收藏视频', '历史记录', '片段书签', '音频场景', '本地歌词']
      .map((label, i) => label + ' ' + e.counts[i])
      .join(' · ') +
    ' · 缓存 ' +
    e.cache;
  return {
    checking: e.checking,
    check: '检查更新',
    busy: '检查中…',
    copy: '复制诊断摘要',
    note: '仅包含版本与本地统计，不含账号、Cookie 或私密路径',
    rows: [
      ['应用版本', version],
      ['运行平台', system],
      [
        plugins.length ? '已安装插件（' + plugins.length + '）' : '已安装插件',
        plugins.join(' · ') || '未安装扩展插件',
      ],
      ['本地数据概览', local],
    ],
  };
}

type Blocklist = {
  type: 'blocklist';
  keywords: number;
  ups: number;
  showAllKeywords: boolean;
  showAllUps: boolean;
  length: number;
  regexError: string | null;
  duplicate: boolean;
  regex: boolean;
};
function blocklist(e: Blocklist) {
  const limit = 200;
  const error =
    e.length === 0
      ? '请输入屏蔽词'
      : e.length > 80
        ? '屏蔽词长度不能超过 80 个字符'
        : e.regex && e.regexError
          ? e.regexError
          : e.duplicate
            ? '该屏蔽规则已存在'
            : null;
  const group = (kind: 'keywords' | 'ups', label: string, empty: string, all: boolean) => {
    const count = e[kind];
    const keywords = kind === 'keywords';
    const more = keywords ? 'showAllKeywords' : 'showAllUps';
    return {
      kind,
      label,
      empty,
      all,
      count: count + ' / ' + limit,
      add: count < limit,
      preview: Math.min(6, count),
      expand:
        count <= 6
          ? null
          : all
            ? keywords
              ? '收起关键词列表'
              : '收起 UP 主列表'
            : '展开全部 ' + count + (keywords ? ' 条' : ' 位'),
      patch: { [more]: !all },
    };
  };
  return {
    error,
    primary: e.length > 0,
    toggle: { draftIsRegex: !e.regex, keywordError: '' },
    groups: [
      group(
        'keywords',
        '关键词屏蔽',
        '暂无关键词屏蔽规则，添加后将静默过滤推荐、搜索、弹幕与评论',
        e.showAllKeywords,
      ),
      group(
        'ups',
        'UP 主屏蔽',
        '暂无已屏蔽的 UP 主，可在上方添加 UID 或在视频卡片「⋯」菜单中屏蔽',
        e.showAllUps,
      ),
    ],
  };
}

export type PreferenceEvent =
  | Hub
  | Login
  | Diagnostic
  | Blocklist
  | { type: 'controls'; keys: string[]; settings: Fields; cache: string | null; loading: boolean }
  | { type: 'appearance'; settings: Fields }
  | { type: 'shortcuts' };
export function preferenceControls(e: PreferenceEvent) {
  switch (e.type) {
    case 'controls':
      return controlRows(e.keys, e.settings, e.cache, e.loading);
    case 'appearance':
      return appearance(e.settings);
    case 'shortcuts':
      return shortcuts;
    case 'hub':
      return hub(e);
    case 'diagnostics':
      return diagnostics(e);
    case 'blocklist':
      return blocklist(e);
    case 'login':
      return login(e);
    default:
      throw new Error('Unknown preference event');
  }
}
