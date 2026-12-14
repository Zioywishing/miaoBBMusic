import { defineStore } from 'pinia'
import type {
  CloudFavoriteFolder,
  CloudFavoriteResourceItem,
  CloudFavoriteResourcesPageModel,
  CloudFavoriteSortOrder,
} from '@/types/cloudFavorites'

export type CloudFavoriteStatus = 'idle' | 'loading' | 'ready' | 'empty' | 'error'

export interface CloudFolderResourcesBucket {
  folderId: number
  title: string
  coverId: string | null
  mediaCount: number
  keyword: string
  sortOrder: CloudFavoriteSortOrder
  items: CloudFavoriteResourceItem[]
  page: number
  hasMore: boolean
  status: CloudFavoriteStatus
  error: string | null
}

export interface CloudResourceRemovalSnapshot {
  folderId: number
  removedItem: CloudFavoriteResourceItem
  index: number
  prevBucketMediaCount: number
  prevBucketStatus: CloudFavoriteStatus
  prevFolderMediaCount: number | null
}

export interface CloudFolderRemovalSnapshot {
  folder: CloudFavoriteFolder
  index: number
  bucket: CloudFolderResourcesBucket | null
  prevSelectedFolderId: number | null
  prevFoldersStatus: CloudFavoriteStatus
}

function normalizeFolder(folder: CloudFavoriteFolder): CloudFavoriteFolder {
  return {
    ...folder,
    intro: folder.intro ?? null,
    ownership: folder.ownership ?? 'created',
    ownerName: folder.ownerName ?? null,
  }
}

function normalizeSortOrder(order?: string | null): CloudFavoriteSortOrder {
  return order === 'view' || order === 'pubtime' ? order : 'mtime'
}

function createEmptyBucket(
  folderId: number,
  title = '',
  coverId: string | null = null,
  mediaCount = 0,
  keyword = '',
  sortOrder: CloudFavoriteSortOrder = 'mtime',
): CloudFolderResourcesBucket {
  return {
    folderId,
    title,
    coverId,
    mediaCount,
    keyword,
    sortOrder,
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
    stale: boolean
    selectedFolderId: number | null
    sortOrder: CloudFavoriteSortOrder
    buckets: Record<number, CloudFolderResourcesBucket>
  } => ({
    mid: '',
    folders: [],
    foldersStatus: 'idle',
    foldersError: null,
    stale: false,
    selectedFolderId: null,
    sortOrder: 'mtime',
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
    markStale() {
      this.stale = true
    },
    markFoldersStale() {
      this.stale = true
    },
    clearStale() {
      this.stale = false
    },
    setFolders(mid: string, folders: CloudFavoriteFolder[]) {
      const midChanged = Boolean(this.mid && mid && this.mid !== mid)
      const prevSelected = this.selectedFolderId
      this.mid = mid
      this.folders = folders.map(normalizeFolder)
      this.foldersError = null
      this.stale = false
      this.foldersStatus = this.folders.length > 0 ? 'ready' : 'empty'
      if (this.folders.length === 0) {
        this.selectedFolderId = null
        this.sortOrder = 'mtime'
      } else if (this.selectedFolderId === null || !this.folders.some((folder) => folder.id === this.selectedFolderId)) {
        this.selectedFolderId = this.folders[0]!.id
        if (prevSelected !== this.selectedFolderId) {
          this.sortOrder = 'mtime'
        }
      }
      if (midChanged) {
        this.sortOrder = 'mtime'
      }
    },
    failFolders(error: string) {
      this.foldersStatus = 'error'
      this.foldersError = error
    },
    selectFolder(folderId: number | null) {
      if (this.selectedFolderId !== folderId) {
        this.sortOrder = 'mtime'
      }
      this.selectedFolderId = folderId
    },
    setSortOrder(order: CloudFavoriteSortOrder) {
      this.sortOrder = normalizeSortOrder(order)
    },
    upsertFolder(incoming: CloudFavoriteFolder) {
      const normalized = normalizeFolder(incoming)
      const existingIdx = this.folders.findIndex((item) => item.id === normalized.id)
      if (existingIdx >= 0) {
        const existing = this.folders[existingIdx]!
        const merged: CloudFavoriteFolder = {
          ...existing,
          ...normalized,
          fid: normalized.fid || existing.fid,
          mid: normalized.mid || existing.mid,
          intro: incoming.intro !== undefined ? (incoming.intro ?? null) : (existing.intro ?? null),
          coverId: normalized.coverId ?? existing.coverId,
          mediaCount: normalized.mediaCount > 0 ? normalized.mediaCount : existing.mediaCount,
          isDefault: existing.isDefault || normalized.isDefault,
          favState: existing.favState,
          ownership: existing.ownership ?? normalized.ownership ?? 'created',
          ownerName: normalized.ownerName ?? existing.ownerName ?? null,
        }
        this.folders.splice(existingIdx, 1, merged)
        const bucket = this.buckets[merged.id]
        if (bucket) {
          bucket.title = merged.title
          if (merged.coverId) bucket.coverId = merged.coverId
        }
      } else if (normalized.ownership === 'collected') {
        this.folders.push(normalized)
      } else {
        // Insert new created folders at the end of the created section (before collected folders)
        const firstCollectedIdx = this.folders.findIndex((item) => item.ownership === 'collected')
        if (firstCollectedIdx >= 0) {
          this.folders.splice(firstCollectedIdx, 0, normalized)
        } else {
          this.folders.push(normalized)
        }
      }
      this.foldersError = null
      this.foldersStatus = this.folders.length > 0 ? 'ready' : 'empty'
      if (this.selectedFolderId === null && this.folders.length > 0) {
        this.selectedFolderId = normalized.id
      }
    },
    removeFolderLocal(folderId: number): CloudFolderRemovalSnapshot | null {
      const index = this.folders.findIndex((item) => item.id === folderId)
      if (index < 0) return null
      const folder = this.folders[index]!
      const bucket = this.buckets[folderId] ?? null
      const snapshot: CloudFolderRemovalSnapshot = {
        folder,
        index,
        bucket,
        prevSelectedFolderId: this.selectedFolderId,
        prevFoldersStatus: this.foldersStatus,
      }
      this.folders = this.folders.filter((item) => item.id !== folderId)
      if (this.buckets[folderId]) {
        delete this.buckets[folderId]
      }
      this.foldersStatus = this.folders.length > 0 ? 'ready' : 'empty'
      if (this.folders.length === 0) {
        this.selectedFolderId = null
        return snapshot
      }
      if (this.selectedFolderId === folderId || !this.folders.some((item) => item.id === this.selectedFolderId)) {
        const fallback =
          this.folders.find((item) => item.isDefault && item.ownership !== 'collected')
          ?? this.folders.find((item) => item.ownership !== 'collected')
          ?? this.folders[0]!
        this.selectedFolderId = fallback.id
      }
      return snapshot
    },
    restoreFolderLocal(snapshot: CloudFolderRemovalSnapshot) {
      if (!this.folders.some((item) => item.id === snapshot.folder.id)) {
        const next = [...this.folders]
        const insertAt = Math.min(Math.max(0, snapshot.index), next.length)
        next.splice(insertAt, 0, snapshot.folder)
        this.folders = next
      }
      if (snapshot.bucket) {
        this.buckets[snapshot.folder.id] = snapshot.bucket
      }
      this.selectedFolderId = snapshot.prevSelectedFolderId
      this.foldersStatus = this.folders.length > 0 ? 'ready' : snapshot.prevFoldersStatus
    },
    removeCollectedFolder(folderId: number): CloudFolderRemovalSnapshot | null {
      return this.removeFolderLocal(folderId)
    },
    removeFolder(folderId: number) {
      this.removeFolderLocal(folderId)
    },
    beginResources(
      folderId: number,
      append = false,
      keyword?: string,
      order?: CloudFavoriteSortOrder,
    ) {
      const folder = this.folders.find((item) => item.id === folderId)
      const normalizedOrder = order ? normalizeSortOrder(order) : undefined
      const existing = this.buckets[folderId] ?? createEmptyBucket(
        folderId,
        folder?.title ?? '',
        folder?.coverId ?? null,
        folder?.mediaCount ?? 0,
        keyword?.trim() ?? '',
        normalizedOrder ?? this.sortOrder,
      )
      existing.status = 'loading'
      existing.error = null
      if (keyword !== undefined) {
        existing.keyword = keyword.trim()
      }
      if (normalizedOrder !== undefined) {
        existing.sortOrder = normalizedOrder
      }
      if (!append) {
        existing.items = []
        existing.page = 0
        existing.hasMore = true
      }
      this.buckets[folderId] = existing
    },
    completeResources(
      page: CloudFavoriteResourcesPageModel,
      append = false,
      keyword = '',
      order?: CloudFavoriteSortOrder,
    ) {
      const trimmedKeyword = keyword.trim()
      const resolvedOrder = order ? normalizeSortOrder(order) : this.sortOrder
      const existing = this.buckets[page.folderId] ?? createEmptyBucket(
        page.folderId,
        page.title,
        page.coverId,
        page.mediaCount,
        trimmedKeyword,
        resolvedOrder,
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
      existing.sortOrder = resolvedOrder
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
    removeResourceOptimistic(
      folderId: number,
      match: { aid?: number | null; videoId: string },
    ): CloudResourceRemovalSnapshot | null {
      const bucket = this.buckets[folderId]
      if (!bucket) return null
      const trimmedId = match.videoId.trim()
      const index = bucket.items.findIndex((item) => {
        if (trimmedId && (item.bvid === trimmedId || item.videoId === trimmedId)) return true
        if (typeof match.aid === 'number' && match.aid > 0 && item.aid === match.aid) return true
        return false
      })
      if (index < 0) return null

      const removedItem = bucket.items[index]!
      const folder = this.folders.find((item) => item.id === folderId) ?? null
      const snapshot: CloudResourceRemovalSnapshot = {
        folderId,
        removedItem,
        index,
        prevBucketMediaCount: bucket.mediaCount,
        prevBucketStatus: bucket.status,
        prevFolderMediaCount: folder ? folder.mediaCount : null,
      }

      bucket.items = bucket.items.filter((_, idx) => idx !== index)
      bucket.mediaCount = Math.max(0, bucket.mediaCount - 1)
      if (bucket.status === 'ready' && bucket.items.length === 0 && !bucket.hasMore) {
        bucket.status = 'empty'
      }
      if (folder) {
        folder.mediaCount = Math.max(0, folder.mediaCount - 1)
      }
      return snapshot
    },
    restoreResource(folderId: number, snapshot: CloudResourceRemovalSnapshot) {
      const bucket = this.buckets[folderId]
      if (bucket) {
        const alreadyPresent = bucket.items.some((item) => {
          if (snapshot.removedItem.videoId && item.videoId === snapshot.removedItem.videoId) return true
          if (snapshot.removedItem.bvid && item.bvid === snapshot.removedItem.bvid) return true
          if (
            typeof snapshot.removedItem.aid === 'number'
            && snapshot.removedItem.aid > 0
            && item.aid === snapshot.removedItem.aid
          ) {
            return true
          }
          return false
        })
        if (!alreadyPresent) {
          const next = [...bucket.items]
          const insertAt = Math.min(Math.max(0, snapshot.index), next.length)
          next.splice(insertAt, 0, snapshot.removedItem)
          bucket.items = next
        }
        bucket.mediaCount = snapshot.prevBucketMediaCount
        bucket.status = snapshot.prevBucketStatus
      }
      if (snapshot.prevFolderMediaCount !== null) {
        const folder = this.folders.find((item) => item.id === folderId)
        if (folder) {
          folder.mediaCount = snapshot.prevFolderMediaCount
        }
      }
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
    recordTargetAddition(targetFolderId: number, delta = 1) {
      const folder = this.folders.find((item) => item.id === targetFolderId)
      if (folder && delta !== 0) {
        folder.mediaCount = Math.max(0, folder.mediaCount + delta)
      }
      if (this.buckets[targetFolderId]) {
        delete this.buckets[targetFolderId]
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
      this.stale = false
      this.selectedFolderId = null
      this.sortOrder = 'mtime'
      this.buckets = {}
    },
  },
})
