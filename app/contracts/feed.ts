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
