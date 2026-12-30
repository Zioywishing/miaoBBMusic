const categories = [
  ['rcmd', '推荐'],
  ['popular', '热门'],
  ['rank_anime', '动画'],
  ['rank_game', '游戏'],
  ['rank_knowledge', '知识'],
  ['rank_tech', '科技'],
  ['music', '音乐'],
  ['rank_life', '生活'],
] as const;
const boards = [
  ['popular', '全站热门'],
  ['weekly', '每周必看'],
  ['precious', '入站必刷'],
  ['rank_all', '全站榜'],
  ['rank_anime', '动画'],
  ['rank_music', '音乐'],
  ['rank_game', '游戏'],
  ['rank_knowledge', '知识'],
  ['rank_tech', '科技'],
  ['rank_life', '生活'],
  ['rank_food', '美食'],
  ['rank_kichiku', '鬼畜'],
  ['rank_cinephile', '影视'],
  ['rank_doc', '纪录片'],
] as const;

type HomeInput = {
  ranking: false;
  category: string;
  saved: string;
  showCategories: boolean;
  freshIdx: number;
};
type RankingInput = {
  ranking: true;
  board: string;
  weeklyNumber: number;
  cached: boolean;
  skipIssues: boolean;
  queue: boolean;
};

export type FeedInput = { type: 'feed'; page: number } & (HomeInput | RankingInput);

export function feedPlan(input: FeedInput) {
  const index = input.ranking ? input.weeklyNumber : input.freshIdx;
  if (
    ![input.page, index].every(
      (value) => Number.isInteger(value) && value >= 0 && value <= 0xffff_ffff,
    )
  ) {
    throw new Error('内容列表页码或序号无效');
  }
  const page = Math.max(1, input.page);
  if (!input.ranking) {
    const requested = input.showCategories ? input.category || input.saved : '';
    const category = categories.find(([id]) => id === requested)?.[0] ?? 'rcmd';
    return {
      title: '发现',
      method: 'recommended',
      payload: { category, page, freshIdx: Math.max(1, input.freshIdx) },
      show: input.showCategories,
      queue: false,
      empty: '当前暂无内容，下拉可刷新',
      save: input.showCategories && !!input.category && input.saved !== category ? category : null,
      tabs: categories.map(([id, label]) => ({
        label,
        active: id === category,
        params: { category: id },
      })),
    };
  }
  const board = input.board || 'popular';
  const weekly = board === 'weekly';
  const issue = weekly && input.weeklyNumber > 0 ? { weeklyNumber: input.weeklyNumber } : {};
  return {
    title: '排行榜',
    method: 'ranking',
    payload: { board, page, ...issue },
    show: true,
    queue: input.queue,
    empty: '该榜单暂无数据',
    save: null,
    tabs: boards.map(([id, label]) => ({
      label,
      active: id === board,
      params: { board: id, ...(id === board ? issue : {}) },
    })),
    picker: weekly
      ? {
          source: input.cached ? 'cached' : input.skipIssues ? 'skip' : 'fetch',
          selected: input.weeklyNumber || null,
          params: { board },
          title: '每周必看',
          failure: '往期列表',
        }
      : null,
  };
}
