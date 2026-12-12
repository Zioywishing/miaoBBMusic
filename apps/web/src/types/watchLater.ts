import type { VideoCardModel } from '@/types/app'

export interface WatchLaterItem extends VideoCardModel {
  partId: string | null
  progressMs: number
  progressPercent: number
  watched: boolean
  addAt: number
  invalid: boolean
}

export interface WatchLaterListModel {
  total: number
  items: WatchLaterItem[]
}
