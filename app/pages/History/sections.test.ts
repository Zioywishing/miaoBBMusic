import { expect, test } from 'bun:test';
import { historySections } from './index';
const base = {
  known: true,
  shadowError: false,
  watched: 0,
  pending: false,
  paused: null,
  business: 'pgc',
  query: false,
};
test('cloud menu has a single source, including failed status fetch and query banner', () => {
  expect(historySections(true, 1, { ...base, paused: true, query: true })).toMatchObject([
    {
      kind: 'historyTools',
      filters: [{ active: false }, { active: false }, { active: true }, { active: false }],
      menu: [{ id: 'pause', active: true }, { id: 'erase' }],
      search: true,
    },
    { kind: 'historyRows', search: true, reset: '清除搜索' },
  ]);
  expect(historySections(true, 1, { ...base, shadowError: true })[0]).toMatchObject({
    menu: [{ id: 'retry' }, { id: 'erase' }],
  });
  expect(historySections(true, 1, base)[1]).toMatchObject({ empty: '暂无番剧与影视观看历史' });
});
test('history search threshold does not hide an active local filter', () => {
  expect(historySections(false, 9, base)[0]).toMatchObject({ showSearch: false });
  expect(historySections(false, 10, base)[0]).toMatchObject({ showSearch: true });
  expect(historySections(false, 1, { ...base, query: true })[0]).toMatchObject({
    showSearch: true,
  });
});
