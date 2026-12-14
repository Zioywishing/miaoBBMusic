import { defineStore } from 'pinia'
import type {
  PgcFollowItem,
  PgcFollowPage,
  PgcFollowStatus as PgcWatchStatus,
  PgcFollowStatusFilter,
  PgcFollowType,
} from '@/types/pgcFollow'

export type PgcFollowStatus = 'idle' | 'loading' | 'ready' | 'empty' | 'error'
export type PgcFollowBucketKey = `${PgcFollowType}:${PgcFollowStatusFilter}`

const FOLLOW_TYPES: readonly PgcFollowType[] = [1, 2]
const FOLLOW_STATUS_FILTERS: readonly PgcFollowStatusFilter[] = [0, 1, 2, 3]

export function makePgcFollowBucketKey(
  followType: PgcFollowType,
  followStatus: PgcFollowStatusFilter = 0,
): PgcFollowBucketKey {
  const t: PgcFollowType = followType === 2 ? 2 : 1
  const s: PgcFollowStatusFilter =
    followStatus === 1 || followStatus === 2 || followStatus === 3 ? followStatus : 0
  return `${t}:${s}`
}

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
  followStatus: PgcFollowStatusFilter
  item: PgcFollowItem
  index: number
  previousTotal: number
  previousStatus: PgcFollowStatus
}

export interface PgcFollowStatusSnapshot {
  followType: PgcFollowType
  activeFilter: PgcFollowStatusFilter
  seasonId: number
  previousItemStatus: PgcFollowStatusFilter
  removedFromActiveBucket: boolean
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

function createAllBuckets(): Record<PgcFollowBucketKey, PgcFollowBucket> {
  return {
    '1:0': createEmptyBucket(),
    '1:1': createEmptyBucket(),
    '1:2': createEmptyBucket(),
    '1:3': createEmptyBucket(),
    '2:0': createEmptyBucket(),
    '2:1': createEmptyBucket(),
    '2:2': createEmptyBucket(),
    '2:3': createEmptyBucket(),
  }
}

function createAllStaleBuckets(): Record<PgcFollowBucketKey, boolean> {
  return {
    '1:0': false,
    '1:1': false,
    '1:2': false,
    '1:3': false,
    '2:0': false,
    '2:1': false,
    '2:2': false,
    '2:3': false,
  }
}

function normalizeStatusFilter(value: unknown): PgcFollowStatusFilter {
  return value === 1 || value === 2 || value === 3 ? value : 0
}

export const usePgcFollowStore = defineStore('pgcFollow', {
  state: (): {
    activeType: PgcFollowType
    activeStatus: PgcFollowStatusFilter
    buckets: Record<PgcFollowBucketKey, PgcFollowBucket>
    staleBuckets: Record<PgcFollowBucketKey, boolean>
    stale: boolean
    staleTypes: Record<PgcFollowType, boolean>
  } => ({
    activeType: 1,
    activeStatus: 0,
    buckets: createAllBuckets(),
    staleBuckets: createAllStaleBuckets(),
    stale: false,
    staleTypes: {
      1: false,
      2: false,
    },
  }),
  getters: {
    activeBucketKey(state): PgcFollowBucketKey {
      return makePgcFollowBucketKey(state.activeType, state.activeStatus)
    },
    activeBucket(state): PgcFollowBucket {
      return state.buckets[makePgcFollowBucketKey(state.activeType, state.activeStatus)]
    },
    bucketFor: (state) => (followType: PgcFollowType, followStatus: PgcFollowStatusFilter = 0): PgcFollowBucket => {
      return state.buckets[makePgcFollowBucketKey(followType, followStatus)]
    },
    isBucketStale: (state) => (followType: PgcFollowType, followStatus: PgcFollowStatusFilter = 0): boolean => {
      const key = makePgcFollowBucketKey(followType, followStatus)
      return Boolean(state.staleBuckets[key])
    },
  },
  actions: {
    _syncStaleFlags() {
      for (const t of FOLLOW_TYPES) {
        this.staleTypes[t] = FOLLOW_STATUS_FILTERS.some((s) => this.staleBuckets[makePgcFollowBucketKey(t, s)])
      }
      this.stale = this.staleTypes[1] || this.staleTypes[2]
    },

    setActiveType(followType: PgcFollowType) {
      this.activeType = followType === 2 ? 2 : 1
    },

    setActiveStatus(followStatus: PgcFollowStatusFilter) {
      this.activeStatus = normalizeStatusFilter(followStatus)
    },

    beginLoad(
      followType: PgcFollowType,
      mode: 'initial' | 'refresh' | 'more',
      followStatus?: PgcFollowStatusFilter,
    ) {
      const resolvedStatus = normalizeStatusFilter(followStatus ?? this.activeStatus)
      const bucket = this.buckets[makePgcFollowBucketKey(followType, resolvedStatus)]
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

    applyPage(pageData: PgcFollowPage, append: boolean, followStatusOverride?: PgcFollowStatusFilter) {
      const followType: PgcFollowType = pageData.followType === 2 ? 2 : 1
      const followStatus = normalizeStatusFilter(followStatusOverride ?? pageData.followStatus ?? 0)
      const key = makePgcFollowBucketKey(followType, followStatus)
      const bucket = this.buckets[key]
      const normalizedIncoming = pageData.items.map((entry) => ({
        ...entry,
        followStatus: normalizeStatusFilter(
          entry.followStatus !== undefined ? entry.followStatus : followStatus,
        ),
      }))
      if (append) {
        const seen = new Set(bucket.items.map((entry) => entry.seasonId))
        const incoming = normalizedIncoming.filter((entry) => {
          if (seen.has(entry.seasonId)) return false
          seen.add(entry.seasonId)
          return true
        })
        bucket.items = [...bucket.items, ...incoming]
      } else {
        const seen = new Set<number>()
        bucket.items = normalizedIncoming.filter((entry) => {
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
      this.staleBuckets[key] = false
      this._syncStaleFlags()
    },

    failLoad(
      followType: PgcFollowType,
      mode: 'initial' | 'refresh' | 'more',
      message: string,
      authExpired = false,
      followStatus?: PgcFollowStatusFilter,
    ) {
      const resolvedStatus = normalizeStatusFilter(followStatus ?? this.activeStatus)
      const bucket = this.buckets[makePgcFollowBucketKey(followType, resolvedStatus)]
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

    markBucketStale(followType: PgcFollowType, followStatus?: PgcFollowStatusFilter) {
      const t: PgcFollowType = followType === 2 ? 2 : 1
      if (followStatus !== undefined) {
        const key = makePgcFollowBucketKey(t, followStatus)
        if (this.buckets[key].loaded) {
          this.staleBuckets[key] = true
        }
      } else {
        let markedAny = false
        for (const s of FOLLOW_STATUS_FILTERS) {
          const key = makePgcFollowBucketKey(t, s)
          if (this.buckets[key].loaded) {
            this.staleBuckets[key] = true
            markedAny = true
          }
        }
        if (!markedAny) {
          this.staleBuckets[makePgcFollowBucketKey(t, this.activeStatus)] = true
        }
      }
      this._syncStaleFlags()
    },

    markStale(followType?: PgcFollowType) {
      if (followType === 1 || followType === 2) {
        this.markBucketStale(followType)
      } else {
        this.markBucketStale(1)
        this.markBucketStale(2)
      }
    },

    markAllStale() {
      this.markStale()
    },

    updateItemStatusOptimistic(
      followType: PgcFollowType,
      activeFilter: PgcFollowStatusFilter,
      seasonId: number,
      nextStatus: PgcWatchStatus,
    ): PgcFollowStatusSnapshot | null {
      const key = makePgcFollowBucketKey(followType, activeFilter)
      const bucket = this.buckets[key]
      const index = bucket.items.findIndex((entry) => entry.seasonId === seasonId)
      if (index < 0) return null
      const item = bucket.items[index]!
      const previousItemStatus = normalizeStatusFilter(item.followStatus ?? activeFilter)
      const removedFromActiveBucket = activeFilter !== 0 && nextStatus !== activeFilter

      const snapshot: PgcFollowStatusSnapshot = {
        followType,
        activeFilter,
        seasonId,
        previousItemStatus,
        removedFromActiveBucket,
        item: { ...item, areas: [...item.areas] },
        index,
        previousTotal: bucket.total,
        previousStatus: bucket.status,
      }

      if (removedFromActiveBucket) {
        const next = [...bucket.items]
        next.splice(index, 1)
        bucket.items = next
        bucket.total = Math.max(0, bucket.total - 1)
        bucket.status = bucket.items.length > 0 ? 'ready' : 'empty'
      } else {
        const next = [...bucket.items]
        next[index] = { ...item, followStatus: nextStatus }
        bucket.items = next
      }

      // Mark affected sibling buckets of the same followType stale if previously loaded
      for (const s of FOLLOW_STATUS_FILTERS) {
        if (s === activeFilter) continue
        if (s === 0 || s === previousItemStatus || s === nextStatus) {
          const siblingKey = makePgcFollowBucketKey(followType, s)
          if (this.buckets[siblingKey].loaded) {
            this.staleBuckets[siblingKey] = true
          }
        }
      }
      this._syncStaleFlags()
      return snapshot
    },

    rollbackItemStatus(snapshot: PgcFollowStatusSnapshot) {
      const key = makePgcFollowBucketKey(snapshot.followType, snapshot.activeFilter)
      const bucket = this.buckets[key]
      if (snapshot.removedFromActiveBucket) {
        if (!bucket.items.some((entry) => entry.seasonId === snapshot.seasonId)) {
          const next = [...bucket.items]
          const insertAt = Math.max(0, Math.min(snapshot.index, next.length))
          next.splice(insertAt, 0, snapshot.item)
          bucket.items = next
        }
        bucket.total = Math.max(snapshot.previousTotal, bucket.items.length)
        bucket.status = bucket.items.length > 0 ? 'ready' : snapshot.previousStatus
      } else {
        const idx = bucket.items.findIndex((entry) => entry.seasonId === snapshot.seasonId)
        if (idx >= 0) {
          const next = [...bucket.items]
          next[idx] = { ...next[idx]!, followStatus: snapshot.previousItemStatus }
          bucket.items = next
        }
      }
    },

    removeItemOptimistic(
      followType: PgcFollowType,
      seasonId: number,
      followStatus?: PgcFollowStatusFilter,
    ): PgcFollowRemovalSnapshot | null {
      const resolvedStatus = normalizeStatusFilter(followStatus ?? this.activeStatus)
      const key = makePgcFollowBucketKey(followType, resolvedStatus)
      const bucket = this.buckets[key]
      const index = bucket.items.findIndex((entry) => entry.seasonId === seasonId)
      if (index < 0) return null
      const item = bucket.items[index]!
      const snapshot: PgcFollowRemovalSnapshot = {
        followType,
        followStatus: resolvedStatus,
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

      for (const s of FOLLOW_STATUS_FILTERS) {
        if (s === followStatus) continue
        const siblingKey = makePgcFollowBucketKey(followType, s)
        if (this.buckets[siblingKey].loaded) {
          this.staleBuckets[siblingKey] = true
        }
      }
      this._syncStaleFlags()
      return snapshot
    },

    restoreItem(snapshot: PgcFollowRemovalSnapshot) {
      const key = makePgcFollowBucketKey(snapshot.followType, snapshot.followStatus)
      const bucket = this.buckets[key]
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
      this.activeStatus = 0
      this.buckets = createAllBuckets()
      this.staleBuckets = createAllStaleBuckets()
      this.stale = false
      this.staleTypes = { 1: false, 2: false }
    },
  },
})
