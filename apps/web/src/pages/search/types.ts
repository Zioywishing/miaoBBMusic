import type { SearchDuration, SearchOrder, SearchPubtimeRange, SearchTab, SearchTid, SearchUserOrder, SearchUserType } from '@/types/app'
import type { HotSearchItem } from '@/types/history'
import type {
  ParsedBilibiliLiveInput,
  ParsedBilibiliShortLink,
  ParsedBilibiliVideoInput,
} from '@/utils/bilibiliUrl'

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

export interface SearchPgcCardView {
  seasonId: number
  title: string
  coverUrl: string
  metaLine: string
  indexShow: string
  score: string | null
  desc: string
  badge: string | null
}

export interface SearchLiveCardView {
  roomId: number
  uid: string
  title: string
  uname: string
  avatarUrl: string
  coverUrl: string
  onlineLabel: string
  cateName: string
  liveStatus: number
}

export interface SearchPageViewModel {
  query: string
  quickJump?: ParsedBilibiliVideoInput | null
  liveQuickJump?: ParsedBilibiliLiveInput | null
  shortLink?: ParsedBilibiliShortLink | null
  shortLinkResolving?: boolean
  shortLinkError?: string
  shortLinkCanRetry?: boolean
  activeTab: SearchTab
  order: SearchOrder
  duration: SearchDuration
  tid: SearchTid
  pubtimeRange: SearchPubtimeRange
  hasActiveFilters: boolean
  showSearchDiscovery?: boolean
  status: 'idle' | 'loading' | 'ready' | 'empty' | 'error'
  videos: SearchVideoView[]
  totalLabel: string
  hasMore: boolean
  errorCode: string | null
  canRetry: boolean
  bangumiStatus: 'idle' | 'loading' | 'ready' | 'empty' | 'error'
  bangumiItems: SearchPgcCardView[]
  bangumiTotalLabel: string
  bangumiHasMore: boolean
  bangumiErrorCode: string | null
  bangumiCanRetry: boolean
  ftStatus: 'idle' | 'loading' | 'ready' | 'empty' | 'error'
  ftItems: SearchPgcCardView[]
  ftTotalLabel: string
  ftHasMore: boolean
  ftErrorCode: string | null
  ftCanRetry: boolean
  liveStatus: 'idle' | 'loading' | 'ready' | 'empty' | 'error'
  liveItems: SearchLiveCardView[]
  liveTotalLabel: string
  liveHasMore: boolean
  liveErrorCode: string | null
  liveCanRetry: boolean
  userOrder: SearchUserOrder
  userType: SearchUserType
  hasActiveUserFilters: boolean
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
