import { expect, test } from 'bun:test';
import { subscriptions } from './subscriptions';
import { scheduleEntry } from '../../features/library/policy';
const input = {
  followType: '2',
  followStatus: '1',
  timelineType: '4',
  date: '12-04',
  total: '9007199254740993',
  days: Array.from({ length: 13 }, (_, i) => ({
    date: '12-' + String(i + 1).padStart(2, '0'),
    dayOfWeek: (i % 7) + 1,
    isToday: i === 6,
    count: i,
  })),
};
test('订阅状态、菜单与跳转都由已选标签派生，不丢失大计数', () => {
  const [tabs, grid] = subscriptions(false, false, false, 3, input);
  expect(tabs).toMatchObject({ kind: 'subscriptionTabs', count: '共 9007199254740993 部' });
  if (tabs?.kind !== 'subscriptionTabs' || grid?.kind !== 'seasonGrid') throw Error();
  expect(tabs.kinds[0]?.target).toEqual({ tab: 'pgc', followType: 1, followStatus: 1 });
  expect(tabs.states[1]?.active).toBe(true);
  expect(grid.menu.map((m) => m.label)).toEqual([
    '标记为想看',
    '标记为在看',
    '标记为看过',
    '取消追剧',
  ]);
  expect(subscriptions(false, false, false, 0, input)[1]).toMatchObject({
    target: { tab: 'pgc', followStatus: 0, followType: 2 },
  });
  expect(subscriptions(false, true, true, 0, input)[1]).toMatchObject({ target: 'login' });
  expect(subscriptions(false, false, true, 0, input)[1]).toMatchObject({
    kind: 'seasonGrid',
    loading: true,
  });
});
test('日期和目标用同一窗口，未登录也可浏览日历。延迟条目显示原因并打开季', () => {
  const [, calendar, list] = subscriptions(true, false, false, 0, input);
  if (calendar?.kind !== 'calendarTabs') throw Error();
  expect(calendar.days.length).toBe(7);
  expect(calendar.days[0]).toMatchObject({
    active: true,
    label: '周四 12-04',
    target: { tab: 'timeline', timelineType: 4, date: '12-04' },
  });
  expect(calendar.days[3]?.label).toBe('今天 12-07');
  expect(calendar.count).toBe('当日 3 部');
  expect(list).toMatchObject({ loading: false });
  const item = { seasonId: '123', epId: '456', pubIndex: '第 4 话' };
  expect(scheduleEntry(item)).toMatchObject({ state: '第 4 话 · 待开播', id: 'ss123' });
  expect(scheduleEntry({ ...item, published: true })).toMatchObject({
    state: '更新至 第 4 话',
    id: 'ep456',
  });
  expect(
    scheduleEntry({ ...item, published: true, delayed: true, delayReason: '延期' }),
  ).toMatchObject({ state: '延期', id: 'ss123', published: false });
});
