import { expect, test } from 'bun:test';
import { laterSections } from './index';
test('later selection, cleanup and empty reset reflect the remaining entries', () => {
  expect(laterSections(3, 1, true, false)).toMatchObject([
    { kind: 'laterFilters', all: '全部 3', unfinished: '未看完 2', pending: true },
    { kind: 'watchLater', menu: [{ action: 'viewed' }, { action: 'all' }], reset: '全部 3' },
  ]);
  expect(laterSections(1, 0, false, false)[1]).toMatchObject({
    menu: [{ action: 'all' }],
    reset: null,
  });
  expect(laterSections(0, 0, false, true)).toMatchObject([
    { all: '全部', unfinished: '未看完' },
    { menu: [], showQueue: false, loading: true },
  ]);
});

import { Settings } from '../../stores/settings';
import { computed } from '@lim/signals-runtime';

test('已挂载的队列工具响应开关和保存失败，不重置当前筛选', () => {
  const settings = new Settings();
  settings.invalidate({ enablePlayQueue: true });
  const section = computed(() => laterSections(3, 1, true, false, settings.display().queue)[1]);
  const initial = section();
  expect(initial).toMatchObject({
    queueTools: { play: '播放全部', enqueue: '加入队列' },
    reset: '全部 3',
  });
  const id = settings.stage({ kind: 'page', generation: 1, ticket: 1 }, { enablePlayQueue: false });
  expect(settings.next()?.id).toBe(id);
  expect(section()).toMatchObject({ queueTools: null, reset: '全部 3' });
  settings.finish(id, null);
  expect(section()).toEqual(initial);
});
