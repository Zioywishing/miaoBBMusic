import { describe, expect, test } from 'bun:test';
import {
  appearance,
  controlRows,
  preferenceControls,
  type PreferenceEvent,
} from '../features/preferences';
import { preferenceReads, preferences } from '../library/preferences';
import { preferenceRows } from './preferences';

function keys(section: string) {
  const group = preferenceRows({ section });
  if (group.type !== 'controls') throw new Error('Expected controls');
  return group.keys;
}
function control(key: string, settings: Record<string, unknown> = {}) {
  const row = controlRows([key], settings, null, false)[0];
  if (!row) throw new Error('Missing control');
  return row.control;
}
function menu(key: string, settings: Record<string, unknown> = {}) {
  const value = control(key, settings);
  if (value.kind !== 'select') throw new Error('Expected select');
  return value;
}

describe('设置控件与库命令', () => {
  test('按分区批量生成选项与绝对值补丁', () => {
    const settings = {
      autoNext: true,
      subtitleEnabled: true,
      showComments: false,
      restoreQueueOnLaunch: true,
      preferredLiveQuality: '10000',
    };
    for (const section of ['content', 'playback']) {
      const fields = preferenceReads(section, null).fields;
      for (const key of keys(section)) expect(fields).toContain(key);
      const event = {
        type: 'controls' as const,
        keys: keys(section),
        settings,
        cache: null,
        loading: false,
      };
      const rows = controlRows(event.keys, settings, null, false);
      expect(preferenceControls(event)).toEqual(rows);
      const commands = preferences([section], settings, 'anonymous', []).controls[section];
      expect(commands?.slice(-rows.length)).toEqual(rows);
      expect(preferenceRows({ tab: section })).toEqual(preferenceRows({ section, tab: 'storage' }));
    }
    expect(preferenceRows({ section: 'about' })).toEqual({ type: 'diagnostics' });
    expect(preferenceRows({ section: 'other' })).toEqual({ type: 'hub' });
    expect(() => control('__proto__')).toThrow('Unknown preference control');
  });
  test('18 个开关保持默认值，提交不翻转后续编辑', () => {
    const defaults = [
      'showSearchHistory',
      'showComments',
      'showRelated',
      'enableMiniPlayer',
      'enablePlayerGestures',
      'autoRotateFullscreen',
      'resumePlayback',
      'syncCloudHistory',
    ];
    const rows = controlRows([...keys('content'), ...keys('playback')], {}, null, false);
    const switches = rows.flatMap(({ control }) => (control.kind === 'toggle' ? [control] : []));
    expect(switches).toHaveLength(18);
    expect(switches.filter((s) => s.on).map((s) => s.key)).toEqual(defaults);
    for (const { key } of switches) {
      for (const value of [true, false]) {
        const initial = { enablePlayQueue: true, [key]: value };
        const toggle = control(key, initial);
        if (toggle.kind !== 'toggle') throw new Error(key);
        expect(toggle.on).toBe(value);
        expect(toggle.patch).toEqual({ [key]: !value });
        const saved = { ...initial, ...toggle.patch };
        expect(control(key, { ...saved, ...toggle.patch })).toMatchObject({ on: !value });
      }
    }
    expect(
      control('showCommentBadges', { showComments: false, showCommentBadges: true }),
    ).toMatchObject({ on: true, patch: null });
    expect(
      control('restoreQueueOnLaunch', { enablePlayQueue: false, restoreQueueOnLaunch: true }),
    ).toMatchObject({ on: false, patch: null });
    expect(control('showDanmaku', { danmaku: { enabled: true } })).toMatchObject({
      on: false,
      patch: { showDanmaku: true },
    });
  });
  test('旧键继承与显式覆盖', () => {
    for (const [key, legacy] of [
      ['autoPlayNext', 'autoNext'],
      ['showSubtitles', 'subtitleEnabled'],
      ['showSearchHistory', 'showSearchDiscovery'],
    ] as const) {
      for (const value of [true, false]) {
        expect(control(key, { [legacy]: value })).toMatchObject({ on: value });
        expect(control(key, { [legacy]: !value, [key]: value })).toMatchObject({ on: value });
      }
    }
    expect(appearance({ followSystem: true }).themes.map((t) => t.active)).toEqual([
      true,
      false,
      false,
    ]);
    expect(
      appearance({ themeMode: 'dark', followSystem: true }).themes.map((t) => t.active),
    ).toEqual([false, false, true]);
    expect(appearance({}).themes.map((t) => t.patch.themeMode)).toEqual([
      'system',
      'light',
      'dark',
    ]);
    expect(appearance({}).rows[0]?.control.items.map((i) => i.patch.glassMode)).toEqual([
      'auto',
      'liquid',
      'liquidPerformance',
      'blur',
      'tint',
    ]);
  });
  test('网络画质与独立直播 QN 保持原顺序和类型', () => {
    const wifi = 'preferredVideoQualityWifi',
      cell = 'preferredVideoQualityCellular',
      live = 'preferredLiveQuality';
    for (const key of [wifi, cell]) {
      expect(menu(key).items.map((i) => i.patch[key])).toEqual([
        'highest',
        '1080p60',
        '1080p+',
        '1080p',
        '720p',
        '480p',
      ]);
      expect(menu(key, { [key]: '2160p' }).label).toBe('最高画质');
    }
    expect(menu(wifi, { preferredVideoQuality: '1080p60' }).label).toBe('1080P60');
    expect(menu(cell, { preferredVideoQuality: '1080p60' }).label).toBe('720P');
    expect(menu('preferredAudioQuality').items.map((i) => i.patch.preferredAudioQuality)).toEqual([
      'auto',
      'flac',
      'high',
      'standard',
    ]);
    expect(menu(live).items.map((i) => i.patch[live])).toEqual([
      0, 80, 150, 250, 400, 10000, 20000,
    ]);
    for (const value of [20000, '20000', '+020000'])
      expect(menu(live, { [live]: value }).label).toBe('4K');
    for (const value of [25000, 30000, '18446744073709551615']) {
      const selector = menu(live, { [live]: value });
      expect(selector.label).toBe('自动');
      expect(selector.items.some((i) => i.active)).toBe(false);
    }
  });
  test('缓存读取、失败重试和备份加载态', () => {
    expect(controlRows(keys('storage'), {}, null, true)[0]?.control).toMatchObject({
      value: null,
      retry: null,
    });
    expect(controlRows(keys('storage'), {}, null, false)[0]?.control).toMatchObject({
      value: null,
      retry: '重新读取',
    });
    expect(controlRows(keys('storage'), {}, '42 KB', false)[0]?.control).toMatchObject({
      value: '42 KB',
      retry: null,
    });
    expect(controlRows(keys('backup'), {}, null, true)[0]?.control).toMatchObject({
      exportLabel: '导出备份',
      importLabel: '导入备份',
    });
  });
});

describe('设置分区状态', () => {
  test('登录等待、二维码失效与账号续期', () => {
    const login = {
      type: 'login',
      status: 'authenticated',
      hasQr: false,
      sessionExpired: false,
      authenticated: true,
      pending: false,
      loading: false,
    } satisfies PreferenceEvent;
    expect(preferenceControls(login)).toMatchObject({ signed: true });
    expect(preferenceControls({ ...login, sessionExpired: true })).toMatchObject({ signed: false });
    expect(
      preferenceControls({ ...login, hasQr: true, status: 'waiting', pending: true }),
    ).toMatchObject({ signed: false, poll: true, busy: true });
    expect(preferenceControls({ ...login, hasQr: true, status: 'expired' })).toMatchObject({
      signed: false,
      poll: false,
      label: '重新获取二维码',
    });
  });
  test('屏蔽词本地错误、两类独立上限和预览', () => {
    const draft = {
      type: 'blocklist',
      keywords: 200,
      ups: 6,
      showAllKeywords: false,
      showAllUps: false,
      length: 80,
      regex: false,
      regexError: '无效正则',
      duplicate: false,
    } satisfies PreferenceEvent;
    expect(preferenceControls(draft)).toMatchObject({
      error: null,
      groups: [
        { preview: 6, add: false, expand: '展开全部 200 条', patch: { showAllKeywords: true } },
        { preview: 6, add: true, expand: null },
      ],
    });
    expect(preferenceControls({ ...draft, regex: true })).toMatchObject({ error: '无效正则' });
    expect(preferenceControls({ ...draft, duplicate: true })).toMatchObject({
      error: '该屏蔽规则已存在',
    });
    expect(preferenceControls({ ...draft, length: 81 })).toMatchObject({
      error: '屏蔽词长度不能超过 80 个字符',
    });
    expect(preferenceControls({ ...draft, ups: 200, keywords: 7, showAllUps: true })).toMatchObject(
      {
        groups: [
          { add: true },
          { add: false, expand: '收起 UP 主列表', patch: { showAllUps: false } },
        ],
      },
    );
  });
  test('账号与诊断中的大整数全程使用十进制文本', () => {
    const uid = '18446744073709551615';
    expect(
      preferenceControls({
        type: 'hub',
        settings: {},
        status: 'authenticated',
        name: '测试',
        uid,
        rules: null,
        loading: true,
      }),
    ).toMatchObject({ tip: 'UID ' + uid });
    const diag = preferenceControls({
      type: 'diagnostics',
      app: 'MiaoMusic',
      fallback: '测试版',
      version: '1',
      platform: 'linux',
      build: { version: '2', channel: 'debug', commit: 'abc', android: false },
      checking: true,
      plugins: [{ version: 'V1', name: '插件', enabled: false }],
      counts: [uid, '2', '3', '4', '5', '6'],
      cache: '1 KB',
    });
    expect(diag).toMatchObject({
      checking: true,
      rows: [
        ['应用版本', '测试版 v2 · abc'],
        ['运行平台', 'Desktop · LIM'],
        ['已安装插件（1）', '插件 v1（已停用）'],
        [
          '本地数据概览',
          '收藏夹 ' +
            uid +
            ' · 收藏视频 2 · 历史记录 3 · 片段书签 4 · 音频场景 5 · 本地歌词 6 · 缓存 1 KB',
        ],
      ],
    });
  });
});
