import { describe, expect, test } from 'bun:test';
import { preferenceReads, preferences } from './sections';
describe('设置查询与回退', () => {
  test('分区只请求所需附加服务', () => {
    expect(preferenceReads(null, null).queries).toEqual(['blocklist']);
    for (const section of ['appearance', 'content', 'playback', 'shortcuts', 'backup'])
      expect(preferenceReads(section, 'storage').queries).toEqual([]);
    expect(preferenceReads(null, 'storage').queries).toEqual(['usage', 'downloads']);
    expect(preferenceReads('about', null).queries).toEqual(['diagnostics']);
    expect(preferenceReads('blocklist', null).queries).toEqual(['blocklist']);
    expect(preferenceReads('storage', null).fields).toEqual([]);
    expect(preferenceReads('appearance', null).fields).toEqual([
      'themeMode',
      'followSystem',
      'glassMode',
    ]);
  });
  test('旧键、显式关闭、主题与网络画质', () => {
    const profile = {
      autoNext: true,
      subtitleEnabled: true,
      showSearchDiscovery: false,
      followSystem: true,
      preferredVideoQuality: '2160p',
      enablePlayQueue: false,
      restoreQueueOnLaunch: true,
      showComments: false,
    };
    const sections = preferenceReads(null, null).sections;
    const view = preferences(sections, profile, 'authenticated', []);
    expect(view.values).toMatchObject({
      themeMode: 'system',
      autoPlayNext: true,
      showSubtitles: true,
      showSearchHistory: false,
      preferredVideoQualityWifi: 'highest',
      preferredVideoQualityCellular: '720p',
      restoreQueueOnLaunch: false,
    });
    expect(view.disabled).toEqual(['showCommentBadges', 'restoreQueueOnLaunch']);
    expect(view.signed).toBe(true);
    const updated = preferences(
      sections,
      {
        ...profile,
        autoPlayNext: false,
        showSubtitles: false,
        showSearchHistory: true,
        preferredVideoQualityWifi: '480p',
        preferredVideoQualityCellular: '2160p',
      },
      'anonymous',
      ['blocklist'],
    );
    expect(updated.values).toMatchObject({
      autoPlayNext: false,
      showSubtitles: false,
      showSearchHistory: true,
      preferredVideoQualityWifi: '480p',
      preferredVideoQualityCellular: 'highest',
    });
    expect(updated.retry).toEqual(['blocklist']);
    expect(updated.signed).toBe(false);
  });
  test('保留各开关默认值，弹幕总开关与嵌套设置独立', () => {
    const values = preferences(
      ['playback', 'content'],
      { danmaku: { enabled: true }, showSearchHistory: null, autoPlayNext: null },
      'anonymous',
      [],
    ).values;
    expect(values).toMatchObject({
      showDanmaku: false,
      showSearchHistory: true,
      autoPlayNext: false,
      showComments: true,
      enablePlayerGestures: true,
      autoRotateFullscreen: true,
      syncCloudHistory: true,
    });
  });
});
