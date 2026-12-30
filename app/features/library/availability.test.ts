import { expect, test } from 'bun:test';
import { resourceControls } from './availability';
import { activity } from './activity';

test('失效标题、BV 与非 BV 来源分别约束播放，移除仍可用', () => {
  const check = (
    hasBvid: boolean,
    hasVideo: boolean,
    shortTitle: string | null,
    invalid: boolean,
    cloud: boolean,
    later: boolean,
  ) => {
    const resource = { hasBvid, hasVideo, shortTitle, invalid };
    expect(resourceControls(true, { ...resource, aid: true })).toEqual({
      open: cloud,
      organize: cloud,
      remove: true,
    });
    expect(resourceControls(false, { ...resource, aid: true })).toEqual({
      open: cloud,
      organize: false,
      remove: false,
    });
    expect(activity('later', {}, [{ resource, invalid }])[0]?.unavailable).toBe(!later);
  };
  check(true, true, null, false, true, true);
  check(true, true, '已失效视频', false, false, true);
  check(false, true, '已失效视频', false, false, false);
  check(false, true, '普通', false, false, true);
  check(false, false, null, false, false, false);
  check(true, true, null, true, false, false);
  expect(
    activity('history', {}, [{ invalid: true }, { title: '已失效视频' }]).map((r) => r.unavailable),
  ).toEqual([true, false]);
});
