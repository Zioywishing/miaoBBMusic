import { defineStore } from 'pinia'
import type {
  CloudHistoryItem,
  CloudHistoryPageModel,
  CloudResumeHint,
  HotSearchItem,
  WatchHistoryItem,
} from '@/types/history'

export type CloudHistoryStatus = 'idle' | 'loading' | 'ready' | 'empty' | 'error'

const MAX_WATCH_HISTORY = 200
const MAX_SEARCH_HISTORY = 20

export const useHistoryStore = defineStore('history', {
  state: (): {
    watchHistory: WatchHistoryItem[]
    searchHistory: string[]
    hotSearch: HotSearchItem[]
    loaded: boolean
    cloudResumeHints: Record<string, CloudResumeHint>
    cloudItems: CloudHistoryItem[]
    cloudMax: number
    cloudViewAt: number
    cloudHasMore: boolean
    cloudStatus: CloudHistoryStatus
    cloudLoadingMore: boolean
    cloudError: string | null
    cloudAuthRequired: boolean
  } => ({
    watchHistory: [],
    searchHistory: [],
    hotSearch: [],
    loaded: false,
    cloudResumeHints: {},
    cloudItems: [],
    cloudMax: 0,
    cloudViewAt: 0,
    cloudHasMore: false,
    cloudStatus: 'idle',
    cloudLoadingMore: false,
    cloudError: null,
    cloudAuthRequired: false,
  }),
  getters: {
    getProgress: (state) => (videoId: string): { positionMs: number; partId: string | null } | null => {
      const hint = state.cloudResumeHints[videoId]
      if (hint) return { positionMs: hint.positionMs, partId: hint.partId }
      const found = state.watchHistory.find((item) => item.videoId === videoId)
      return found ? { positionMs: found.positionMs, partId: found.partId } : null
    },
  },
  actions: {
    setWatchHistory(items: WatchHistoryItem[]) {
      this.watchHistory = [...items].slice(0, MAX_WATCH_HISTORY)
      this.loaded = true
    },
    upsertWatchHistory(item: WatchHistoryItem) {
      const existing = this.watchHistory.find((entry) => entry.videoId === item.videoId)
      const merged: WatchHistoryItem = {
        ...item,
        coverId: item.coverId || existing?.coverId || '',
        authorId: item.authorId ?? existing?.authorId ?? null,
      }
      this.watchHistory = [
        merged,
        ...this.watchHistory.filter((entry) => entry.videoId !== item.videoId),
      ].slice(0, MAX_WATCH_HISTORY)
      this.clearCloudResumeHint(item.videoId)
    },
    removeWatchHistory(videoId: string) {
      this.watchHistory = this.watchHistory.filter((entry) => entry.videoId !== videoId)
      this.clearCloudResumeHint(videoId)
    },
    clearWatchHistory() {
      this.watchHistory = []
      this.cloudResumeHints = {}
    },
    setCloudResumeHint(videoId: string, hint: CloudResumeHint) {
      const key = videoId.trim()
      if (!key) return
      this.cloudResumeHints = {
        ...this.cloudResumeHints,
        [key]: { partId: hint.partId, positionMs: Math.max(0, Math.round(hint.positionMs)) },
      }
    },
    clearCloudResumeHint(videoId: string) {
      if (!(videoId in this.cloudResumeHints)) return
      const next = { ...this.cloudResumeHints }
      delete next[videoId]
      this.cloudResumeHints = next
    },
    beginCloudHistory(append = false) {
      this.cloudError = null
      this.cloudAuthRequired = false
      if (append) {
        this.cloudLoadingMore = true
      } else {
        this.cloudStatus = 'loading'
        this.cloudItems = []
        this.cloudMax = 0
        this.cloudViewAt = 0
        this.cloudHasMore = false
      }
    },
    completeCloudHistory(page: CloudHistoryPageModel, append = false) {
      if (append) {
        const seen = new Set(this.cloudItems.map((item) => item.videoId))
        const fresh = page.items.filter((item) => !seen.has(item.videoId))
        this.cloudItems = [...this.cloudItems, ...fresh]
      } else {
        this.cloudItems = [...page.items]
      }
      this.cloudMax = page.max
      this.cloudViewAt = page.viewAt
      this.cloudHasMore = page.hasMore
      this.cloudLoadingMore = false
      this.cloudError = null
      this.cloudAuthRequired = false
      this.cloudStatus = this.cloudItems.length > 0 ? 'ready' : 'empty'
    },
    failCloudHistory(error: string, authRequired = false) {
      this.cloudLoadingMore = false
      this.cloudError = error
      this.cloudAuthRequired = authRequired
      if (this.cloudItems.length === 0 || authRequired) {
        this.cloudStatus = 'error'
      }
    },
    removeCloudHistoryItem(videoId: string) {
      this.cloudItems = this.cloudItems.filter((item) => item.videoId !== videoId)
      this.clearCloudResumeHint(videoId)
      if (this.cloudStatus === 'ready' && this.cloudItems.length === 0) {
        this.cloudStatus = 'empty'
      }
    },
    resetCloudHistory() {
      this.cloudItems = []
      this.cloudMax = 0
      this.cloudViewAt = 0
      this.cloudHasMore = false
      this.cloudStatus = 'idle'
      this.cloudLoadingMore = false
      this.cloudError = null
      this.cloudAuthRequired = false
    },
    setSearchHistory(items: string[]) {
      this.searchHistory = [...items].slice(0, MAX_SEARCH_HISTORY)
    },
    addSearchHistory(keyword: string) {
      const trimmed = keyword.trim()
      if (!trimmed) return
      this.searchHistory = [
        trimmed,
        ...this.searchHistory.filter((entry) => entry !== trimmed),
      ].slice(0, MAX_SEARCH_HISTORY)
    },
    removeSearchHistory(keyword: string) {
      this.searchHistory = this.searchHistory.filter((entry) => entry !== keyword)
    },
    clearSearchHistory() {
      this.searchHistory = []
    },
    setHotSearch(items: HotSearchItem[]) {
      this.hotSearch = [...items]
    },
  },
})
