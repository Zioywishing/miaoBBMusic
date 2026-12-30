import { describe, expect, test } from 'bun:test';
import { discoveryEvent, searchTab } from './requests';
import { feedPlan, type FeedInput } from '../../features/videoFeed/query';
import { controls, searchPlan, type SearchInput } from './composables/useSearchFilters';

type Params = Record<string, unknown>;
function feed(patch: Partial<FeedInput> = {}) {
  const input: FeedInput = patch.ranking
    ? {
        type: 'feed',
        page: 0,
        board: '',
        weeklyNumber: 0,
        skipIssues: false,
        cached: false,
        queue: true,
        ...patch,
        ranking: true,
      }
    : {
        type: 'feed',
        page: 0,
        category: '',
        saved: '',
        showCategories: true,
        freshIdx: 0,
        ...patch,
        ranking: false,
      };
  const plan = feedPlan(input);
  expect(JSON.parse(JSON.stringify(feedPlan(JSON.parse(JSON.stringify(input)))))).toEqual(plan);
  return plan;
}
function search(params: Params = {}, patch: Partial<SearchInput> = {}) {
  const input: SearchInput = {
    type: 'search',
    params,
    hasQuery: true,
    hasSuggest: false,
    link: false,
    showDiscovery: false,
    showHistory: true,
    ...patch,
  };
  const plan = searchPlan(input);
  expect(JSON.parse(JSON.stringify(discoveryEvent(input)))).toEqual(plan);
  return plan;
}
function click(params: Params, label: string) {
  const view = controls(params);
  const option = [...view.tabs, ...view.rows.flatMap((row) => row.options)].find(
    (item) => item.label === label,
  );
  if (!option) throw new Error('Missing choice ' + label);
  return option.params;
}

describe('B03 首页分类和榜单', () => {
  test('八个分类，关闭分类和无效分类均回到推荐', () => {
    const home = feed({ saved: 'music' });
    expect(home.tabs.map((t) => t.params)).toEqual(
      (
        [
          'rcmd',
          'popular',
          'rank_anime',
          'rank_game',
          'rank_knowledge',
          'rank_tech',
          'music',
          'rank_life',
        ] as const
      ).map((category) => ({ category })),
    );
    expect(home.tabs.filter((t) => t.active).map((t) => t.label)).toEqual(['音乐']);
    expect(home.save).toBeNull();
    expect(feed({ category: 'rank_music' }).payload).toEqual({
      category: 'rcmd',
      page: 1,
      freshIdx: 1,
    });
    expect(feed({ showCategories: false, category: 'popular', saved: 'music' })).toMatchObject({
      show: false,
      save: null,
      payload: { category: 'rcmd', page: 1, freshIdx: 1 },
    });
  });
  test('页码与刷新序号独立，切换只保留目标分类', () => {
    const home = feed({ category: 'music', saved: 'popular', page: 2, freshIdx: 9 });
    expect(home.payload).toEqual({ category: 'music', page: 2, freshIdx: 9 });
    expect(home.save).toBe('music');
    expect(home.tabs.find((t) => t.label === '游戏')?.params).toEqual({ category: 'rank_game' });
    expect(feed({ category: 'music', saved: 'music', page: 3, freshIdx: 9 }).save).toBeNull();
  });
  test('十四个榜单项及周次切换，其他榜单不保留周次', () => {
    const ranking = feed({ ranking: true, board: 'weekly', weeklyNumber: 370, page: 2 });
    expect(ranking.tabs.map((t) => t.label)).toEqual([
      '全站热门',
      '每周必看',
      '入站必刷',
      '全站榜',
      '动画',
      '音乐',
      '游戏',
      '知识',
      '科技',
      '生活',
      '美食',
      '鬼畜',
      '影视',
      '纪录片',
    ]);
    expect(ranking.payload).toEqual({ board: 'weekly', page: 2, weeklyNumber: 370 });
    expect(ranking.picker).toMatchObject({
      source: 'fetch',
      selected: 370,
      params: { board: 'weekly' },
    });
    expect(ranking.tabs.find((t) => t.label === '音乐')?.params).toEqual({ board: 'rank_music' });
    expect(feed({ ranking: true, board: 'rank_music', weeklyNumber: 370 }).payload).toEqual({
      board: 'rank_music',
      page: 1,
    });
    expect(feed({ ranking: true }).picker).toBeNull();
  });
  test('周榜缓存优先，未缓存可跳过或重试', () => {
    const weekly = { ranking: true, board: 'weekly' } as const;
    expect(feed({ ...weekly, skipIssues: true, cached: true }).picker?.source).toBe('cached');
    expect(feed({ ...weekly, cached: true }).picker?.source).toBe('cached');
    expect(feed({ ...weekly, skipIssues: true }).picker?.source).toBe('skip');
    expect(feed(weekly).picker).toMatchObject({ source: 'fetch', selected: null });
  });
});

describe('B05 搜索计划、筛选与提交', () => {
  test('别名、未选中和五个标签对应的查询', () => {
    expect(searchTab(null)).toBe('video');
    expect(searchTab({ tab: 'unknown' })).toBe('video');
    expect(searchTab({ tab: ' users ' })).toBe('user');
    const view = controls({});
    expect(discoveryEvent({ type: 'controls', params: {} })).toEqual(view);
    expect(view.tabs.map((item) => item.label)).toEqual(['视频', '番剧', '影视', '直播', 'UP 主']);
    for (const [tab, method] of [
      ['video', 'videos'],
      ['user', 'users'],
      ['users', 'users'],
      ['live', 'live'],
      ['ft', 'pgc'],
      ['bangumi', 'pgc'],
    ] as const) {
      const plan = search({ tab, page: 2, cursor: 'native-only', _skipHistory: false });
      expect(plan.method).toBe(method);
      expect(plan.payload).toEqual(method === 'pgc' ? { page: 2, searchType: tab } : { page: 2 });
      expect(plan.cursor).toBe(['users', 'videos'].includes(method));
      expect(plan.record).toBe(false);
    }
  });
  test('视频和用户排序跨标签分别记忆，清空只影响当前标签', () => {
    const original = {
      query: '现场',
      order: 'click',
      duration: 2,
      pubtimeRange: '1d',
      tid: 3,
      filterOpen: true,
      page: 3,
      cursor: 'next',
      offset: 1,
      freshIdx: 3,
      next: 3,
      _suggestions: ['现场版'],
      _activeSuggestion: 0,
    };
    const user = click(original, 'UP 主');
    expect(user).toEqual({
      tab: 'user',
      literal: true,
      filterOpen: true,
      duration: 2,
      pubtimeRange: '1d',
      tid: 3,
      _videoOrder: 'click',
      _skipHistory: true,
    });
    const filtered = click(click(user, '粉丝数最多'), '认证用户');
    expect(search(filtered).payload).toEqual({ order: 'fans', userType: 3 });
    const other = click(filtered, '番剧');
    expect(search(other).payload).toEqual({ searchType: 'bangumi' });
    expect(controls(other).open).toBe(false);
    const restored = click(other, '视频');
    expect(search(restored).payload).toEqual({
      order: 'click',
      duration: 2,
      pubtimeRange: '1d',
      tid: 3,
    });
    const reset = controls(restored).reset;
    expect(reset).toEqual({
      tab: 'video',
      filterOpen: true,
      literal: true,
      userType: 3,
      _userOrder: 'fans',
      _skipHistory: true,
    });
    const again = click(reset!, 'UP 主');
    expect(search(again).payload).toEqual({ order: 'fans', userType: 3 });
    expect(search(controls(again).reset!).payload).toEqual({});
    expect(search({ tab: 'users', order: 'click', duration: 4 }).payload).toEqual({});
    expect(search({ tab: 'video', order: 'fans', userType: 2 }).payload).toEqual({});
  });
  test('默认按钮移除参数，普通用户仅在当前选择时可见', () => {
    expect(controls({}).rows.map((row) => row.options.length)).toEqual([5, 5, 4, 14]);
    expect(click({ duration: 2 }, '全部')).not.toHaveProperty('duration');
    expect(click({}, '10-30分钟')).toMatchObject({ duration: 2, _skipHistory: true });
    expect(click({}, '10-30分钟')).not.toHaveProperty('filterOpen');
    expect(click({ pubtimeRange: '1d' }, '全部时间')).not.toHaveProperty('pubtimeRange');
    expect(click({ order: 'click' }, '综合')).not.toHaveProperty('order');
    for (const userType of [0, 1, 2, 3]) {
      const view = controls({ tab: 'users', userType });
      expect(view.rows[1]?.options.find((o) => o.label === '普通用户')?.visible).toBe(
        userType === 2,
      );
      expect(view.reset !== null).toBe(userType !== 0);
    }
  });
  test('历史写入与展示独立，同词、追加、重置和筛选不重复写入', () => {
    expect(search({}, { showHistory: false }).record).toBe(true);
    expect(search({ page: 1 }).record).toBe(true);
    for (const p of [
      { page: 2 },
      { duration: 2 },
      { order: 'pubdate' },
      { tid: 3 },
      { pubtimeRange: '180d' },
      { tab: 'user' },
      { _skipHistory: true },
    ]) {
      expect(search(p).record).toBe(false);
    }
    expect(search({ tab: 'live', _skipHistory: false }).record).toBe(true);
    expect(search(controls({ order: 'stow' }).reset!).record).toBe(false);
    for (const showHistory of [false, true])
      for (const showDiscovery of [false, true]) {
        expect(search({}, { hasQuery: false, showHistory, showDiscovery })).toMatchObject({
          kind: 'idle',
          history: showHistory,
          hot: showDiscovery,
        });
      }
    expect(search({}, { hasQuery: false, showDiscovery: true, hasSuggest: true })).toMatchObject({
      kind: 'idle',
      history: false,
      hot: false,
      suggest: true,
    });
  });
  test('直达优先于方向键，裸 ID 保留字面查询，显式关键词跳过解析', () => {
    const request = {
      type: 'submit',
      params: { tab: 'users', filterOpen: true, page: 3 },
      draft: 'new',
      suggestion: 'same',
      jump: null,
    };
    expect(discoveryEvent(request)).toEqual({
      source: 'suggestion',
      params: { tab: 'user', filterOpen: true, literal: true, _skipHistory: true },
    });
    expect(discoveryEvent({ ...request, jump: 'direct' })).toEqual({ source: 'jump' });
    expect(discoveryEvent({ ...request, palette: true, jump: 'bare' })).toEqual({ source: 'push' });
    expect(discoveryEvent({ ...request, palette: true, jump: null })).toEqual({ source: 'none' });
    expect(discoveryEvent({ ...request, jump: 'bare' })).toEqual({
      source: 'draft',
      params: { tab: 'user', filterOpen: true, literal: true, _skipHistory: false },
    });
    expect(discoveryEvent({ ...request, draft: 'empty', suggestion: null })).toEqual({
      source: 'none',
    });
    expect(search({}, { link: true }).kind).toBe('link');
    expect(search({ literal: true }, { link: true }).kind).toBe('results');
  });
  test('关键词入口复用当前筛选，链接回退清除游标并按字面搜索', () => {
    const params = { tab: 'users', order: 'fans', userType: 3, page: 9, cursor: 'native-only' };
    const expected = {
      tab: 'user',
      literal: true,
      order: 'fans',
      userType: 3,
      _skipHistory: false,
    };
    expect(search(params, { hasQuery: false }).keyword).toEqual(expected);
    expect(search(params, { link: true }).keyword).toEqual(expected);
    expect(controls(params).keyword).toEqual(expected);
  });

  test('错误事件拒绝执行', () => {
    expect(() => feed({ page: Number.MAX_SAFE_INTEGER })).toThrow();
    expect(() => feed({ ranking: true, weeklyNumber: 0x1_0000_0000 })).toThrow();
    expect(() => discoveryEvent(null)).toThrow();
    expect(() => discoveryEvent({ type: 'unsupported' })).toThrow();
  });
});
