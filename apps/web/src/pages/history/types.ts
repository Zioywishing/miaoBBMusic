import type { CloudHistoryBusiness, CloudHistoryFilterType } from '@/types/history'
import type { HistoryDateGroupKey } from '@/utils/historyGroups'

export type HistoryTab = 'local' | 'cloud'

export type { CloudHistoryBusiness, CloudHistoryFilterType }

export interface HistoryVideoView {
  videoId: string
  partId: string | null
  title: string
  authorName: string
  authorId?: string
  coverUrl: string
  durationLabel: string
  progressPercent: number
  positionLabel: string
  watchedTimeLabel: string
}

export interface HistoryGroupView {
  key: HistoryDateGroupKey
  label: string
  items: HistoryVideoView[]
}

export interface HistoryPageViewModel {
  loading: boolean
  loaded: boolean
  keyword: string
  totalCount: number
  filteredCount: number
  groups: HistoryGroupView[]
  clearDialogOpen: boolean
  clearing: boolean
  removingId: string
  errorMessage: string | null
  message: string
}

export interface CloudHistoryVideoView {
  key: string
  kid: string
  business: CloudHistoryBusiness
  videoId: string
  aid: number
  partId: string | null
  title: string
  authorName: string
  authorId?: string
  coverUrl: string
  durationLabel: string
  progressPercent: number
  finished: boolean
  positionLabel: string
  watchedTimeLabel: string
  epId: number | null
  seasonId: number | null
  roomId: number | null
  liveStatus: number | null
  badge: string | null
  showTitle: string | null
  pgcSubtitle: string
}

export interface CloudHistoryGroupView {
  key: HistoryDateGroupKey
  label: string
  items: CloudHistoryVideoView[]
}

export type CloudHistoryViewStatus = 'idle' | 'loading' | 'ready' | 'empty' | 'error'

export interface CloudHistoryViewModel {
  loggedIn: boolean
  status: CloudHistoryViewStatus
  filterType: CloudHistoryFilterType
  groups: CloudHistoryGroupView[]
  totalCount: number
  hasMore: boolean
  loadingMore: boolean
  refreshing: boolean
  removingId: string
  errorMessage: string | null
  authExpired: boolean
  searchQuery: string
  activeSearchKeyword: string
  isSearchMode: boolean
  searchStatus: CloudHistoryViewStatus
  searchItems: CloudHistoryVideoView[]
  searchHasMore: boolean
  searchLoadingMore: boolean
  searchError: string | null
  shadowPaused: boolean
  shadowPending: boolean
  clearDialogOpen: boolean
  clearing: boolean
  clearError: string | null
  notice: string
}
