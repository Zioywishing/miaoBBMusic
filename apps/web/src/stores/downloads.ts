import { defineStore } from 'pinia'
import {
  DEFAULT_OFFLINE_QUOTA_BYTES,
  type OfflineDownloadRecord,
  type OfflineDownloadsSnapshot,
} from '@/types/downloads'

function computeTotalBytes(items: readonly OfflineDownloadRecord[]): number {
  let sum = 0
  for (const item of items) {
    if (item.status === 'completed') {
      sum += Math.max(item.totalBytes, item.downloadedBytes, 0)
    } else {
      sum += Math.max(item.downloadedBytes, 0)
    }
  }
  return sum
}

export const useDownloadsStore = defineStore('downloads', {
  state: (): {
    items: OfflineDownloadRecord[]
    totalBytes: number
    quotaBytes: number
    loaded: boolean
  } => ({
    items: [],
    totalBytes: 0,
    quotaBytes: DEFAULT_OFFLINE_QUOTA_BYTES,
    loaded: false,
  }),
  getters: {
    completedItems: (state): OfflineDownloadRecord[] =>
      state.items.filter((item) => item.status === 'completed'),
    activeItems: (state): OfflineDownloadRecord[] =>
      state.items.filter((item) => item.status !== 'completed'),
    downloadingCount: (state): number =>
      state.items.filter((item) => item.status === 'downloading').length,
    usageRatio: (state): number =>
      state.quotaBytes > 0 ? Math.min(1, Math.max(0, state.totalBytes / state.quotaBytes)) : 0,
    findCompleted: (state) => (videoId: string, partId?: string | null): OfflineDownloadRecord | null => {
      const vid = videoId.trim()
      if (!vid) return null
      const pid = partId?.trim() || ''
      return (
        state.items.find(
          (item) =>
            item.status === 'completed'
            && (item.videoId === vid || item.bvid === vid)
            && (!pid || item.partId === pid),
        ) ?? null
      )
    },
    findByVideoPart: (state) => (videoId: string, partId?: string | null): OfflineDownloadRecord | null => {
      const vid = videoId.trim()
      if (!vid) return null
      const pid = partId?.trim() || ''
      return (
        state.items.find(
          (item) =>
            (item.videoId === vid || item.bvid === vid)
            && (!pid || item.partId === pid),
        ) ?? null
      )
    },
  },
  actions: {
    applySnapshot(snapshot: OfflineDownloadsSnapshot) {
      this.items = [...(snapshot.items ?? [])]
      this.totalBytes =
        typeof snapshot.totalBytes === 'number' && Number.isFinite(snapshot.totalBytes) && snapshot.totalBytes >= 0
          ? Math.floor(snapshot.totalBytes)
          : computeTotalBytes(this.items)
      this.quotaBytes =
        typeof snapshot.quotaBytes === 'number' && Number.isFinite(snapshot.quotaBytes) && snapshot.quotaBytes > 0
          ? Math.floor(snapshot.quotaBytes)
          : DEFAULT_OFFLINE_QUOTA_BYTES
      this.loaded = true
    },
    upsertRecord(record: OfflineDownloadRecord) {
      const index = this.items.findIndex((item) => item.id === record.id)
      if (index >= 0) {
        const next = [...this.items]
        next[index] = { ...record }
        this.items = next
      } else {
        this.items = [{ ...record }, ...this.items]
      }
      this.totalBytes = computeTotalBytes(this.items)
      this.loaded = true
    },
    removeById(id: string) {
      this.items = this.items.filter((item) => item.id !== id)
      this.totalBytes = computeTotalBytes(this.items)
    },
    clearAll() {
      this.items = []
      this.totalBytes = 0
    },
    setQuotaBytes(quotaBytes: number) {
      if (typeof quotaBytes === 'number' && Number.isFinite(quotaBytes) && quotaBytes > 0) {
        this.quotaBytes = Math.floor(quotaBytes)
      }
    },
    reset() {
      this.items = []
      this.totalBytes = 0
      this.quotaBytes = DEFAULT_OFFLINE_QUOTA_BYTES
      this.loaded = false
    },
  },
})
