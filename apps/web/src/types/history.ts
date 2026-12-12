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

export interface CloudHistoryItem {
  videoId: string
  aid: number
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
}

export interface CloudHistoryPageModel {
  items: CloudHistoryItem[]
  max: number
  viewAt: number
  hasMore: boolean
}

export interface CloudResumeHint {
  partId: string | null
  positionMs: number
}

export interface HotSearchItem {
  keyword: string
  showName: string
  iconId: string | null
  position: number
}
