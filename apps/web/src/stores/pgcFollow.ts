import { defineStore } from 'pinia'
import type { PgcFollowItem, PgcFollowPage, PgcFollowType } from '@/types/pgcFollow'

export type PgcFollowStatus = 'idle' | 'loading' | 'ready' | 'empty' | 'error'

export interface PgcFollowBucket {
  items: PgcFollowItem[]
  page: number
  pageSize: number
  total: number
  hasMore: boolean
  status: PgcFollowStatus
  loaded: boolean
  refreshing: boolean
  loadingMore: boolean
  errorMessage: string | null
  loadMoreError: string | null
  authExpired: boolean
}

export interface PgcFollowRemovalSnapshot {
  followType: PgcFollowType
  item: PgcFollowItem
  index: number
  previousTotal: number
  previousStatus: PgcFollowStatus
}

function createEmptyBucket(): PgcFollowBucket {
  return {
    items: [],
    page: 0,
    pageSize: 15,
    total: 0,
    hasMore: false,
    status: 'idle',
    loaded: false,
    refreshing: false,
    loadingMore: false,
    errorMessage: null,
    loadMoreError: null,
    authExpired: false,
  }
}

export const usePgcFollowStore = defineStore('pgcFollow', {
  state: (): {
    activeType: PgcFollowType
    buckets: Record<PgcFollowType, PgcFollowBucket>
    stale: boolean
    staleTypes: Record<PgcFollowType, boolean>
  } => ({
    activeType: 1,
    buckets: {
      1: createEmptyBucket(),
      2: createEmptyBucket(),
    },
    stale: false,
    staleTypes: {
      1: false,
      2: false,
    },
  }),
  getters: {
    activeBucket(state): PgcFollowBucket {
      return state.buckets[state.activeType]
    },
  },
  actions: {
    setActiveType(followType: PgcFollowType) {
      this.activeType = followType === 2 ? 2 : 1
    },

    beginLoad(followType: PgcFollowType, mode: 'initial' | 'refresh' | 'more') {
      const bucket = this.buckets[followType]
      if (mode === 'more') {
        bucket.loadingMore = true
        bucket.loadMoreError = null
        return
      }
      if (mode === 'refresh') {
        bucket.refreshing = true
        bucket.errorMessage = null
        bucket.loadMoreError = null
        bucket.authExpired = false
        return
      }
      bucket.status = 'loading'
      bucket.errorMessage = null
      bucket.loadMoreError = null
      bucket.authExpired = false
    },

    applyPage(pageData: PgcFollowPage, append: boolean) {
      const followType: PgcFollowType = pageData.followType === 2 ? 2 : 1
      const bucket = this.buckets[followType]
      if (append) {
        const seen = new Set(bucket.items.map((entry) => entry.seasonId))
        const incoming = pageData.items.filter((entry) => {
          if (seen.has(entry.seasonId)) return false
          seen.add(entry.seasonId)
          return true
        })
        bucket.items = [...bucket.items, ...incoming]
      } else {
        const seen = new Set<number>()
        bucket.items = pageData.items.filter((entry) => {
          if (seen.has(entry.seasonId)) return false
          seen.add(entry.seasonId)
          return true
        })
      }
      bucket.page = pageData.page
      bucket.pageSize = pageData.pageSize
      bucket.total = Math.max(pageData.total, bucket.items.length)
      bucket.hasMore = Boolean(pageData.hasMore)
      bucket.loaded = true
      bucket.refreshing = false
      bucket.loadingMore = false
      bucket.errorMessage = null
      bucket.loadMoreError = null
      bucket.authExpired = false
      bucket.status = bucket.items.length > 0 ? 'ready' : 'empty'
      this.staleTypes[followType] = false
      this.stale = this.staleTypes[1] || this.staleTypes[2]
    },

    failLoad(followType: PgcFollowType, mode: 'initial' | 'refresh' | 'more', message: string, authExpired = false) {
      const bucket = this.buckets[followType]
      bucket.refreshing = false
      bucket.loadingMore = false
      if (authExpired) {
        bucket.authExpired = true
        bucket.errorMessage = message
        bucket.loadMoreError = null
        if (!bucket.items.length) bucket.status = 'error'
        return
      }
      if (mode === 'more') {
        bucket.loadMoreError = message
        return
      }
      bucket.errorMessage = message
      if (!bucket.items.length) {
        bucket.status = 'error'
      }
    },

    markStale(followType?: PgcFollowType) {
      if (followType === 1 || followType === 2) {
        this.staleTypes[followType] = true
      } else {
        this.staleTypes[1] = true
        this.staleTypes[2] = true
      }
      this.stale = this.staleTypes[1] || this.staleTypes[2]
    },

    removeItemOptimistic(followType: PgcFollowType, seasonId: number): PgcFollowRemovalSnapshot | null {
      const bucket = this.buckets[followType]
      const index = bucket.items.findIndex((entry) => entry.seasonId === seasonId)
      if (index < 0) return null
      const item = bucket.items[index]!
      const snapshot: PgcFollowRemovalSnapshot = {
        followType,
        item: { ...item, areas: [...item.areas] },
        index,
        previousTotal: bucket.total,
        previousStatus: bucket.status,
      }
      const next = [...bucket.items]
      next.splice(index, 1)
      bucket.items = next
      bucket.total = Math.max(0, bucket.total - 1)
      bucket.status = bucket.items.length > 0 ? 'ready' : 'empty'
      return snapshot
    },

    restoreItem(snapshot: PgcFollowRemovalSnapshot) {
      const bucket = this.buckets[snapshot.followType]
      if (!bucket.items.some((entry) => entry.seasonId === snapshot.item.seasonId)) {
        const next = [...bucket.items]
        const insertAt = Math.max(0, Math.min(snapshot.index, next.length))
        next.splice(insertAt, 0, snapshot.item)
        bucket.items = next
      }
      bucket.total = Math.max(snapshot.previousTotal, bucket.items.length)
      bucket.status = bucket.items.length > 0 ? 'ready' : snapshot.previousStatus
    },

    reset() {
      this.buckets = {
        1: createEmptyBucket(),
        2: createEmptyBucket(),
      }
      this.stale = false
      this.staleTypes = { 1: false, 2: false }
    },
  },
})
