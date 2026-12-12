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

export interface HotSearchItem {
  keyword: string
  showName: string
  iconId: string | null
  position: number
}
