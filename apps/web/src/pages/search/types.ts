import type { SearchDuration, SearchOrder, SearchTab } from '@/types/app'
import type { HotSearchItem } from '@/types/history'
import type { ParsedBilibiliVideoInput } from '@/utils/bilibiliUrl'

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

export interface SearchUserView {
  mid: string
  name: string
  avatarUrl: string
  initial: string
  sign: string
  level: number
  fansLabel: string
  videosLabel: string
  officialDesc: string | null
  isLive: boolean
  isFollowing: boolean
}

export interface SearchPageViewModel {
  query: string
  quickJump?: ParsedBilibiliVideoInput | null
  activeTab: SearchTab
  order: SearchOrder
  duration: SearchDuration
  hasActiveFilters: boolean
  showSearchDiscovery?: boolean
  status: 'idle' | 'loading' | 'ready' | 'empty' | 'error'
  videos: SearchVideoView[]
  totalLabel: string
  hasMore: boolean
  errorCode: string | null
  canRetry: boolean
  userStatus: 'idle' | 'loading' | 'ready' | 'empty' | 'error'
  users: SearchUserView[]
  userTotalLabel: string
  userHasMore: boolean
  userErrorCode: string | null
  userCanRetry: boolean
  followPendingMid: string
  followError: string
  followRequiresLogin: boolean
  searchHistory: string[]
  hotSearch: HotSearchItem[]
  suggestions: string[]
  suggestOpen: boolean
  activeSuggestionIndex: number
}
