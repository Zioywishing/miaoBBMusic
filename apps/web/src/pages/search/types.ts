import type { HotSearchItem } from '@/types/history'

export interface SearchVideoView {
  videoId: string
  title: string
  authorName: string
  authorId?: string
  coverUrl: string
  durationLabel: string
  playCountLabel: string
  danmakuLabel?: string
  rcmdReason?: string
  tone: string
}

export interface SearchPageViewModel {
  query: string
  status: 'idle' | 'loading' | 'ready' | 'empty' | 'error'
  videos: SearchVideoView[]
  totalLabel: string
  hasMore: boolean
  errorCode: string | null
  canRetry: boolean
  searchHistory: string[]
  hotSearch: HotSearchItem[]
  suggestions: string[]
  suggestOpen: boolean
  activeSuggestionIndex: number
}
