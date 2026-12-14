import { defineStore } from 'pinia'
import type { WatchLaterItem } from '@/types/watchLater'

export type WatchLaterStatus = 'idle' | 'loading' | 'ready' | 'empty' | 'error'

function matchesVideoId(item: WatchLaterItem, videoId: string): boolean {
  const key = videoId.trim()
  if (!key) return false
  return item.videoId === key || item.bvid === key
}

export const useWatchLaterStore = defineStore('watchLater', {
  state: (): {
    items: WatchLaterItem[]
    total: number
    knownIds: string[]
    status: WatchLaterStatus
    loaded: boolean
    refreshing: boolean
    error: string | null
    authRequired: boolean
  } => ({
    items: [],
    total: 0,
    knownIds: [],
    status: 'idle',
    loaded: false,
    refreshing: false,
    error: null,
    authRequired: false,
  }),
  getters: {
    hasVideo: (state) => (videoId: string): boolean => {
      const key = videoId.trim()
      if (!key) return false
      if (state.knownIds.includes(key)) return true
      return state.items.some((item) => matchesVideoId(item, key))
    },
    validItems: (state): WatchLaterItem[] => state.items.filter((item) => !item.invalid),
    watchedCount: (state): number => state.items.filter((item) => item.watched).length,
  },
  actions: {
    beginLoad(refresh = false) {
      this.error = null
      this.authRequired = false
      if (refresh && this.loaded) {
        this.refreshing = true
      } else {
        this.status = 'loading'
      }
    },
    setItems(items: WatchLaterItem[], total?: number) {
      this.items = [...items]
      this.total = typeof total === 'number' ? total : items.length
      const ids = new Set<string>()
      for (const item of items) {
        if (item.videoId) ids.add(item.videoId)
        if (item.bvid) ids.add(item.bvid)
      }
      this.knownIds = [...ids]
      this.loaded = true
      this.refreshing = false
      this.error = null
      this.authRequired = false
      this.status = items.length > 0 ? 'ready' : 'empty'
    },
    failLoad(error: string, authRequired = false) {
      this.refreshing = false
      this.error = error
      this.authRequired = authRequired
      if (!this.loaded || authRequired) {
        this.status = 'error'
      }
    },
    markAdded(videoId: string, item?: WatchLaterItem) {
      const key = videoId.trim()
      if (!key) return
      const nextKnown = new Set(this.knownIds)
      nextKnown.add(key)
      if (item?.videoId) nextKnown.add(item.videoId)
      if (item?.bvid) nextKnown.add(item.bvid)
      this.knownIds = [...nextKnown]
      const alreadyPresent = item
        ? this.items.some((existing) => matchesVideoId(existing, key) || matchesVideoId(existing, item.videoId))
        : false
      if (item && !alreadyPresent) {
        this.items = [item, ...this.items]
        this.total = Math.max(this.items.length, this.total + 1)
        this.status = 'ready'
      }
    },
    markRemoved(videoId: string): WatchLaterItem | undefined {
      const key = videoId.trim()
      if (!key) return undefined
      const removed = this.items.find((item) => matchesVideoId(item, key))
      const drop = new Set([key])
      if (removed?.videoId) drop.add(removed.videoId)
      if (removed?.bvid) drop.add(removed.bvid)
      this.knownIds = this.knownIds.filter((id) => !drop.has(id))
      if (removed) {
        this.items = this.items.filter((item) => !matchesVideoId(item, key))
        this.total = Math.max(0, this.total - 1)
        if (this.loaded) {
          this.status = this.items.length > 0 ? 'ready' : 'empty'
        }
      }
      return removed
    },
    clearViewedLocal(): WatchLaterItem[] {
      const previous = [...this.items]
      const kept = this.items.filter((item) => !item.watched)
      this.setItems(kept, kept.length)
      return previous
    },
    clearAllLocal(): WatchLaterItem[] {
      const previous = [...this.items]
      this.setItems([], 0)
      return previous
    },
    reset() {
      this.items = []
      this.total = 0
      this.knownIds = []
      this.status = 'idle'
      this.loaded = false
      this.refreshing = false
      this.error = null
      this.authRequired = false
    },
  },
})
