import { defineStore } from 'pinia'
import type {
  CloudFavoriteFolder,
  CloudFavoriteResourceItem,
  CloudFavoriteResourcesPageModel,
} from '@/types/cloudFavorites'

export type CloudFavoriteStatus = 'idle' | 'loading' | 'ready' | 'empty' | 'error'

export interface CloudFolderResourcesBucket {
  folderId: number
  title: string
  coverId: string | null
  mediaCount: number
  keyword: string
  items: CloudFavoriteResourceItem[]
  page: number
  hasMore: boolean
  status: CloudFavoriteStatus
  error: string | null
}

function createEmptyBucket(
  folderId: number,
  title = '',
  coverId: string | null = null,
  mediaCount = 0,
  keyword = '',
): CloudFolderResourcesBucket {
  return {
    folderId,
    title,
    coverId,
    mediaCount,
    keyword,
    items: [],
    page: 0,
    hasMore: true,
    status: 'idle',
    error: null,
  }
}

export const useCloudFavoriteStore = defineStore('cloudFavorites', {
  state: (): {
    mid: string
    folders: CloudFavoriteFolder[]
    foldersStatus: CloudFavoriteStatus
    foldersError: string | null
    selectedFolderId: number | null
    buckets: Record<number, CloudFolderResourcesBucket>
  } => ({
    mid: '',
    folders: [],
    foldersStatus: 'idle',
    foldersError: null,
    selectedFolderId: null,
    buckets: {},
  }),
  getters: {
    selectedFolder: (state): CloudFavoriteFolder | null => {
      if (state.selectedFolderId === null) return state.folders[0] ?? null
      return state.folders.find((folder) => folder.id === state.selectedFolderId) ?? state.folders[0] ?? null
    },
    bucket: (state) => (folderId: number): CloudFolderResourcesBucket | null => state.buckets[folderId] ?? null,
    selectedBucket(state): CloudFolderResourcesBucket | null {
      const targetId = state.selectedFolderId ?? state.folders[0]?.id ?? null
      return targetId !== null ? (state.buckets[targetId] ?? null) : null
    },
  },
  actions: {
    beginFolders() {
      this.foldersStatus = 'loading'
      this.foldersError = null
    },
    setFolders(mid: string, folders: CloudFavoriteFolder[]) {
      this.mid = mid
      this.folders = [...folders]
      this.foldersError = null
      this.foldersStatus = folders.length > 0 ? 'ready' : 'empty'
      if (folders.length === 0) {
        this.selectedFolderId = null
      } else if (this.selectedFolderId === null || !folders.some((folder) => folder.id === this.selectedFolderId)) {
        this.selectedFolderId = folders[0]!.id
      }
    },
    failFolders(error: string) {
      this.foldersStatus = 'error'
      this.foldersError = error
    },
    selectFolder(folderId: number | null) {
      this.selectedFolderId = folderId
    },
    beginResources(folderId: number, append = false, keyword?: string) {
      const folder = this.folders.find((item) => item.id === folderId)
      const existing = this.buckets[folderId] ?? createEmptyBucket(
        folderId,
        folder?.title ?? '',
        folder?.coverId ?? null,
        folder?.mediaCount ?? 0,
        keyword?.trim() ?? '',
      )
      existing.status = 'loading'
      existing.error = null
      if (keyword !== undefined) {
        existing.keyword = keyword.trim()
      }
      if (!append) {
        existing.items = []
        existing.page = 0
        existing.hasMore = true
      }
      this.buckets[folderId] = existing
    },
    completeResources(page: CloudFavoriteResourcesPageModel, append = false, keyword = '') {
      const trimmedKeyword = keyword.trim()
      const existing = this.buckets[page.folderId] ?? createEmptyBucket(
        page.folderId,
        page.title,
        page.coverId,
        page.mediaCount,
        trimmedKeyword,
      )
      if (append) {
        const seen = new Set(existing.items.map((item) => item.videoId || String(item.aid ?? '')))
        const incoming = page.items.filter((item) => {
          const key = item.videoId || String(item.aid ?? '')
          if (!key || seen.has(key)) return false
          seen.add(key)
          return true
        })
        existing.items = [...existing.items, ...incoming]
      } else {
        existing.items = [...page.items]
      }
      existing.title = page.title || existing.title
      existing.coverId = page.coverId ?? existing.coverId
      existing.keyword = trimmedKeyword
      if (!trimmedKeyword) {
        existing.mediaCount = page.mediaCount
      }
      existing.page = page.page
      existing.hasMore = page.hasMore
      existing.error = null
      existing.status = existing.items.length > 0 ? 'ready' : 'empty'
      this.buckets[page.folderId] = existing

      const folder = this.folders.find((item) => item.id === page.folderId)
      if (folder) {
        // Never overwrite total folder mediaCount with a filtered search subset count (Sprint 8 UXO #5)
        if (!trimmedKeyword) {
          folder.mediaCount = page.mediaCount
        }
        if (page.coverId) folder.coverId = page.coverId
      }
    },
    failResources(folderId: number, error: string) {
      const folder = this.folders.find((item) => item.id === folderId)
      const existing = this.buckets[folderId] ?? createEmptyBucket(
        folderId,
        folder?.title ?? '',
        folder?.coverId ?? null,
        folder?.mediaCount ?? 0,
      )
      existing.status = 'error'
      existing.error = error
      this.buckets[folderId] = existing
    },
    applyDeal(videoId: string, addedFolderIds: number[], removedFolderIds: number[]) {
      const added = new Set(addedFolderIds)
      const removed = new Set(removedFolderIds)
      for (const folder of this.folders) {
        if (added.has(folder.id)) {
          folder.mediaCount += 1
          folder.favState = true
        }
        if (removed.has(folder.id)) {
          folder.mediaCount = Math.max(0, folder.mediaCount - 1)
          folder.favState = false
        }
      }
      for (const folderId of removedFolderIds) {
        const bucket = this.buckets[folderId]
        if (!bucket) continue
        bucket.items = bucket.items.filter((item) => item.videoId !== videoId && item.bvid !== videoId)
        bucket.mediaCount = Math.max(0, bucket.mediaCount - 1)
        if (bucket.status === 'ready' && bucket.items.length === 0 && !bucket.hasMore) {
          bucket.status = 'empty'
        }
      }
      for (const folderId of addedFolderIds) {
        if (this.buckets[folderId]) {
          delete this.buckets[folderId]
        }
      }
    },
    invalidateFolder(folderId: number) {
      delete this.buckets[folderId]
    },
    reset() {
      this.mid = ''
      this.folders = []
      this.foldersStatus = 'idle'
      this.foldersError = null
      this.selectedFolderId = null
      this.buckets = {}
    },
  },
})
