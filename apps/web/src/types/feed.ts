import type { VideoCardModel } from '@/types/app'

export type FeedCategory =
  | 'rcmd'
  | 'popular'
  | 'rank_anime'
  | 'rank_game'
  | 'rank_knowledge'
  | 'rank_tech'
  | 'music'
  | 'rank_life'

export interface FeedCategoryOption {
  readonly id: FeedCategory
  readonly label: string
}

export const FEED_CATEGORIES: readonly FeedCategoryOption[] = [
  { id: 'rcmd', label: '推荐' },
  { id: 'popular', label: '热门' },
  { id: 'rank_anime', label: '动画' },
  { id: 'rank_game', label: '游戏' },
  { id: 'rank_knowledge', label: '知识' },
  { id: 'rank_tech', label: '科技' },
  { id: 'music', label: '音乐' },
  { id: 'rank_life', label: '生活' },
]

export interface FeedPageModel {
  category: FeedCategory
  items: VideoCardModel[]
  page: number
  freshIdx: number
  hasMore: boolean
  chartLabel?: string
}
