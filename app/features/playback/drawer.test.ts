import { expect, test } from 'bun:test';
import { danmakuControls, drawerEvent } from './drawer';
test('弹幕发送、选项、样式和显示值取自同一个媒体快照', () => {
  const e = {
    type: 'danmaku',
    mode: 5,
    color: '#00CD00',
    guest: true,
    count: 811,
    style: {
      opacity: 0.65,
      area: 0.75,
      fontSize: 17,
      speed: 1.25,
      scroll: true,
      top: false,
      bottom: true,
      preventOverlap: true,
    },
  } as const;
  const plan = danmakuControls(e);
  expect(drawerEvent(e)).toEqual(plan);
  expect(plan.hint).toBe('登录后发送弹幕');
  expect(plan.modes.filter((c) => c.active).map((c) => c.label)).toEqual(['顶部']);
  expect(plan.areas.filter((c) => c.active).map((c) => c.label)).toEqual(['3/4']);
  expect(plan.colors.filter((c) => c.active).map((c) => c.rgb)).toEqual([0x00cd00]);
  expect(plan.sliders.map((s) => s.label)).toEqual(['65%', '17px', '1.2×']);
  expect(plan.sliders.map((s) => [s.min, s.max])).toEqual([
    [0.2, 1],
    [14, 28],
    [0.6, 1.6],
  ]);
  expect(plan.switches.map((s) => s.on)).toEqual([true, false, false, true]);
  expect(danmakuControls({ ...e, guest: false }).hint).toBe('发一条友善的弹幕…');
});

test('直接命令和别名在挂载同一分区时加载相同的资源', () => {
  const open = (target: string) => drawerEvent({ type: 'open', key: 'player.more', target });
  for (const name of ['plugins', 'scenes', 'audioScenes'])
    expect(open(name)).toMatchObject({ target: name, scenes: true, inventory: true, queue: false });
  expect(open('extension')).toMatchObject({ inventory: true, scenes: false });
  for (const name of ['tracks', 'subtitles'])
    expect(open(name)).toMatchObject({ captions: true, comments: false });
  expect(open('danmaku')).toMatchObject({ comments: true, captions: false });
  expect(open('download')).toMatchObject({ downloads: true });
  expect(drawerEvent({ type: 'open', key: 'player.queue', target: 'download' })).toEqual(
    open('queue'),
  );
  expect(drawerEvent({ type: 'open', key: 'player.sleep', target: 'queue' })).toEqual(
    open('sleep'),
  );
});
