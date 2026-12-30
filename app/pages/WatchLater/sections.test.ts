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
