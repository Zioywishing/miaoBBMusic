import type { VideoCardModel } from '@/types/app'

export type FeedCategory =
  | 'rcmd'
  | 'popular'
  | 'weekly'
  | 'rank_music'
  | 'rank_cover'
  | 'music'
  | 'cover'
  | 'performance'
  | 'live'

export type ChartFeedCategory = 'popular' | 'weekly' | 'rank_music' | 'rank_cover'

export interface FeedCategoryOption {
  readonly id: FeedCategory
  readonly label: string
}

export const FEED_CATEGORIES: readonly FeedCategoryOption[] = [
  { id: 'rcmd', label: '推荐' },
  { id: 'popular', label: '热门' },
  { id: 'music', label: '音乐' },
  { id: 'cover', label: '翻唱' },
  { id: 'performance', label: '演奏' },
  { id: 'live', label: '现场' },
]

export const CHART_SUBCATEGORIES: readonly { readonly id: ChartFeedCategory; readonly label: string }[] = [
  { id: 'popular', label: '全站热门' },
  { id: 'weekly', label: '每周必看' },
  { id: 'rank_music', label: '音乐榜' },
  { id: 'rank_cover', label: '翻唱榜' },
]

export interface FeedPageModel {
  category: FeedCategory
  items: VideoCardModel[]
  page: number
  freshIdx: number
  hasMore: boolean
  chartLabel?: string
}
