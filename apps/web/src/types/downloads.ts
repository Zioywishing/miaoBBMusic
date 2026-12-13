export type OfflineDownloadMode = 'video' | 'audio'
export type OfflineDownloadStatus = 'queued' | 'downloading' | 'paused' | 'completed' | 'failed'

export const DEFAULT_OFFLINE_QUOTA_BYTES = 2 * 1024 * 1024 * 1024
export const MIN_OFFLINE_QUOTA_BYTES = 256 * 1024 * 1024
export const MAX_OFFLINE_QUOTA_BYTES = 20 * 1024 * 1024 * 1024

export interface OfflineDownloadRecord {
  id: string
  videoId: string
  bvid: string
  aid: number | null
  partId: string
  partTitle: string
  title: string
  authorName: string
  authorId: string | null
  coverUrl: string
  durationMs: number
  mode: OfflineDownloadMode
  quality: number
  qualityLabel: string
  audioQuality: number
  status: OfflineDownloadStatus
  downloadedBytes: number
  totalBytes: number
  speedBytesPerSec: number
  error: string | null
  createdAt: number
  updatedAt: number
  completedAt: number | null
}

export interface OfflineDownloadsSnapshot {
  items: OfflineDownloadRecord[]
  totalBytes: number
  quotaBytes: number
}

export interface OfflineDownloadStartInput {
  videoId: string
  partId: string
  mode: OfflineDownloadMode
  quality?: number
  audioQuality?: number
  title?: string
  partTitle?: string
  authorName?: string
  authorId?: string | null
  coverUrl?: string
  durationMs?: number
}
