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
  key: 'today' | 'yesterday' | 'earlier'
  label: '今天' | '昨天' | '更早'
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
