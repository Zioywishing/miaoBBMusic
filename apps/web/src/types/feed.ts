import type { VideoCardModel } from '@/types/app'

export type FeedCategory = 'rcmd' | 'popular' | 'music' | 'cover' | 'performance' | 'live'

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

export interface FeedPageModel {
  category: FeedCategory
  items: VideoCardModel[]
  page: number
  freshIdx: number
  hasMore: boolean
}
