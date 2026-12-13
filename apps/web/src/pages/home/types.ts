import type { FeedCategory, FeedCategoryOption } from '@/types/feed'

export interface HomeVideoView {
  videoId: string
  title: string
  authorName: string
  authorId?: string
  coverUrl: string
  durationLabel: string
  playCountLabel: string
  danmakuLabel?: string
  rcmdReason?: string
}

export interface HomePageViewModel {
  activeCategory: FeedCategory
  categories: readonly FeedCategoryOption[]
  showHomeCategories?: boolean
  status: 'idle' | 'loading' | 'ready' | 'empty' | 'error'
  videos: HomeVideoView[]
  hasMore: boolean
  refreshing: boolean
  loadingMore: boolean
  errorMessage: string | null
  loadMoreError?: string | null
}
