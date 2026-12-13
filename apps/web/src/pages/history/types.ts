import type { HistoryDateGroupKey } from '@/utils/historyGroups'

export type HistoryTab = 'local' | 'cloud'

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
}

export interface CloudHistoryGroupView {
  key: HistoryDateGroupKey
  label: string
  items: CloudHistoryVideoView[]
}

export interface CloudHistoryViewModel {
  loggedIn: boolean
  status: 'idle' | 'loading' | 'ready' | 'empty' | 'error'
  keyword?: string
  filteredCount?: number
  groups: CloudHistoryGroupView[]
  totalCount: number
  hasMore: boolean
  loadingMore: boolean
  refreshing: boolean
  removingId: string
  errorMessage: string | null
  authExpired: boolean
}
