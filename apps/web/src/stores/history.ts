import { defineStore } from 'pinia'
import type { HotSearchItem, WatchHistoryItem } from '@/types/history'

const MAX_WATCH_HISTORY = 200
const MAX_SEARCH_HISTORY = 20

export const useHistoryStore = defineStore('history', {
  state: (): {
    watchHistory: WatchHistoryItem[]
    searchHistory: string[]
    hotSearch: HotSearchItem[]
    loaded: boolean
  } => ({
    watchHistory: [],
    searchHistory: [],
    hotSearch: [],
    loaded: false,
  }),
  getters: {
    getProgress: (state) => (videoId: string): { positionMs: number; partId: string | null } | null => {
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
    },
    removeWatchHistory(videoId: string) {
      this.watchHistory = this.watchHistory.filter((entry) => entry.videoId !== videoId)
    },
    clearWatchHistory() {
      this.watchHistory = []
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
