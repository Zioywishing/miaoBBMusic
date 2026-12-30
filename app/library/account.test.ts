import { describe, expect, test } from 'bun:test';
import { createLibrary } from './index';
import { FavoriteDrafts } from './favorites';
const dispatch = createLibrary(new FavoriteDrafts());
import type { LoginRead } from './account';
import { preferenceReads, preferences } from './preferences';

const waiting: LoginRead = {
  op: 'login',
  command: 'load',
  ticket: 'waiting',
  now: '1000',
  next: '3000',
  expires: '181000',
  status: 'waiting',
  rejected: false,
  stale: false,
};

describe('登录决策', () => {
  test('等待期不重复请求，到期时优先取消旧票据', () => {
    expect(dispatch({ ...waiting, ticket: 'idle', status: 'anonymous' })).toEqual({
      effect: 'start',
      refresh: 2000,
    });
    expect(dispatch(waiting)).toMatchObject({ view: 'waiting', refresh: 2000 });
    expect(dispatch({ ...waiting, now: '2999' })).toMatchObject({ view: 'waiting' });
    expect(dispatch({ ...waiting, now: '3000' })).toEqual({ effect: 'poll' });
    expect(dispatch({ ...waiting, now: '181000' })).toMatchObject({
      view: 'expired',
      label: '重新获取二维码',
    });
    expect(dispatch({ ...waiting, status: 'anonymous' })).toMatchObject({ view: 'expired' });
    expect(dispatch({ ...waiting, ticket: 'expired' })).toMatchObject({ view: 'expired' });
  });
  test('保留本地身份的续期仍允许轮询，成功只标记本次回执', () => {
    const old = { ...waiting, status: 'authenticated' };
    expect(dispatch(old)).toEqual({ view: 'signed' });
    expect(dispatch({ ...old, rejected: true })).toMatchObject({ view: 'waiting' });
    expect(dispatch({ ...old, rejected: true, next: '0' })).toEqual({ effect: 'poll' });
    expect(dispatch({ ...old, ticket: 'idle', rejected: true })).toMatchObject({ effect: 'start' });
    expect(
      dispatch({ op: 'loginResult', effect: 'poll', status: 'authenticated', failed: false }),
    ).toMatchObject({ view: 'signed', completed: true });
    expect(dispatch({ ...old, ticket: 'idle' })).toEqual({ view: 'signed' });
  });
  test('换码、手动刷新与过期后的旧操作', () => {
    expect(dispatch({ ...waiting, command: 'auth.startQrLogin' })).toMatchObject({
      effect: 'start',
    });
    expect(dispatch({ ...waiting, command: 'auth.pollQrLogin' })).toEqual({ effect: 'poll' });
    expect(dispatch({ ...waiting, ticket: 'idle', command: 'auth.pollQrLogin' })).toMatchObject({
      effect: 'reject',
    });
    for (const command of ['auth.logout', 'auth.startQrLogin', 'auth.pollQrLogin'] as const)
      expect(dispatch({ ...waiting, command, stale: true })).toMatchObject({ effect: 'reject' });
    expect(dispatch({ ...waiting, command: 'auth.logout' })).toEqual({ effect: 'logout' });
    expect(
      dispatch({ op: 'loginResult', effect: 'logout', failed: false, status: 'anonymous' }),
    ).toMatchObject({ view: 'idle' });
  });
  test('失败保留重试入口且不误报成功', () => {
    const failed = { op: 'loginResult', status: '', failed: true } as const;
    expect(dispatch({ ...failed, effect: 'start' })).toMatchObject({
      label: '获取二维码',
      view: 'anonymous',
      error: expect.any(String),
    });
    expect(dispatch({ ...failed, effect: 'poll' })).toMatchObject({
      refresh: 2000,
      view: 'waiting',
      error: expect.any(String),
    });
    expect(dispatch({ ...failed, effect: 'logout' })).toEqual({ error: expect.any(String) });
    expect(dispatch({ ...failed, effect: 'poll', failed: false, status: 'expired' })).toMatchObject(
      { view: 'expired' },
    );
    expect(
      dispatch({
        ...waiting,
        now: '9007199254740992',
        next: '9007199254740993',
        expires: '9007199254740994',
      }),
    ).toMatchObject({ view: 'waiting' });
  });
});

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
