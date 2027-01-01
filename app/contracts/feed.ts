import type { LoadIssue } from './page';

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

export interface FeedTabProjection {
  readonly id: string;
  readonly label: string;
  readonly active: boolean;
}

export interface FeedCardProjection {
  readonly index: number;
  readonly mediaKey: string;
  readonly aid?: number | null | undefined;
  readonly coverAsset: string;
  readonly title: string;
  readonly author: string;
  readonly authorId: string;
  readonly playCount: number | null;
  readonly durationMs: number;
  readonly publishTs: number | null;
  readonly progress: number | null;
  readonly editorialNote: string;
  readonly rank: number | null;
  readonly canOpenMenu?: boolean | undefined;
}

export interface WeeklyIssueOption {
  readonly number: number;
  readonly name: string;
  readonly active: boolean;
}

export interface HomeProjection {
  readonly showCategories: boolean;
  readonly activeCategory: string;
  readonly categories: readonly FeedTabProjection[];
  readonly cards: readonly FeedCardProjection[];
  readonly loading: boolean;
  readonly empty: boolean;
  readonly hasMore: boolean;
  readonly emptyMessage: string;
  readonly issues: readonly LoadIssue[];
  readonly coarse: boolean;
  readonly initialScrollY: number;
  readonly scrollResetToken: number;
}

export interface RankingProjection {
  readonly activeBoard: string;
  readonly boards: readonly FeedTabProjection[];
  readonly chartLabel: string;
  readonly isWeekly: boolean;
  readonly weeklyLoading: boolean;
  readonly weeklyIssues: readonly WeeklyIssueOption[];
  readonly cards: readonly FeedCardProjection[];
  readonly loading: boolean;
  readonly empty: boolean;
  readonly hasMore: boolean;
  readonly emptyMessage: string;
  readonly issues: readonly LoadIssue[];
  readonly coarse: boolean;
  readonly initialScrollY: number;
  readonly scrollResetToken: number;
}
