import { expect, test } from 'bun:test';
import { drawerFilters, filterFor, isFilterTarget } from './filters';
import { createEpisodePanel } from './panels';

test('详情和抽屉共用选集提示与阈值，查询随详情页实例保存', () => {
  const left = createEpisodePanel();
  const right = createEpisodePanel();
  for (const name of ['chapters', 'parts', 'season'] as const) {
    const field = filterFor(name)!;
    expect(field.threshold).toBe(15);
    expect(field.threshold).toBe(drawerFilters.threshold);
    expect(field.placeholder).toBe(drawerFilters[name]);
    expect(isFilterTarget(field.key)).toBe(true);
    left.select({ kind: 'detailFilter', target: field.key, value: name });
    expect(left.view()[field.key]).toBe(name);
    expect(right.view()[field.key]).toBeUndefined();
  }
  left.select({ kind: 'section', id: '7' });
  expect(left.view().seasonFilter).toBe('');
  expect(left.view().partsFilter).toBe('parts');
  expect(filterFor('subtitles')).toEqual({
    key: 'subtitleFilter',
    placeholder: '搜索字幕…',
    gap: 8,
    threshold: 15,
  });
  for (const key of ['queue', '', 'constructor', '__proto__', 'drawerQuery', 'watchSide']) {
    expect(filterFor(key)).toBeNull();
    expect(isFilterTarget(key)).toBeFalse();
  }
});
