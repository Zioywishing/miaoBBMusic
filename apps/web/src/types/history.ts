export interface WatchHistoryItem {
  videoId: string
  partId: string | null
  title: string
  authorName: string
  authorId: string | null
  coverId: string
  durationMs: number
  positionMs: number
  watchedAt: number
}

export interface WatchHistoryUpsertInput {
  videoId: string
  partId?: string | null
  title?: string
  authorName?: string
  authorId?: string | null
  coverId?: string
  coverUrl?: string
  durationMs?: number
  positionMs?: number
  watchedAt?: number
}

export type CloudHistoryBusiness = 'archive' | 'pgc' | 'live'
export type CloudHistoryFilterType = 'all' | 'archive' | 'pgc' | 'live'

export interface CloudHistoryItem {
  videoId: string
  aid: number
  business?: CloudHistoryBusiness
  kid?: string
  partId: string | null
  title: string
  authorName: string
  authorId: string | null
  coverId: string
  durationMs: number
  positionMs: number
  progressPercent: number
  finished: boolean
  watchedAt: number
  epId?: number | null
  seasonId?: number | null
  roomId?: number | null
  liveStatus?: number | null
  badge?: string | null
  showTitle?: string | null
}

export interface CloudHistoryPageModel {
  items: CloudHistoryItem[]
  max: number
  viewAt: number
  cursorBusiness?: string
  hasMore: boolean
}

export interface CloudHistorySearchPageModel {
  keyword: string
  business: CloudHistoryFilterType
  items: CloudHistoryItem[]
  page: number
  hasMore: boolean
}

export interface CloudHistoryShadowResult {
  paused: boolean
}

export interface CloudResumeHint {
  partId: string | null
  positionMs: number
}

export interface VideoCloudProgress {
  positionMs: number
  cid: number | null
  finished: boolean
}

export interface HotSearchItem {
  keyword: string
  showName: string
  iconId: string | null
  position: number
}
