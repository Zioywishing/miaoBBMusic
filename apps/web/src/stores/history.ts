import { defineStore } from 'pinia'
import type {
  CloudHistoryFilterType,
  CloudHistoryItem,
  CloudHistoryPageModel,
  CloudHistorySearchPageModel,
  CloudResumeHint,
  HotSearchItem,
  WatchHistoryItem,
} from '@/types/history'

export type CloudHistoryStatus = 'idle' | 'loading' | 'ready' | 'empty' | 'error'

export interface CloudHistoryRemovalRollback {
  item: CloudHistoryItem
  listIndex: number
  listStatus: CloudHistoryStatus
  searchIndex: number
  searchStatus: CloudHistoryStatus
  resumeHints: Array<{ key: string; hint: CloudResumeHint }>
}

const MAX_WATCH_HISTORY = 200
const MAX_SEARCH_HISTORY = 20

export function getCloudHistoryItemKey(
  item: Pick<CloudHistoryItem, 'kid' | 'business' | 'videoId' | 'aid' | 'roomId'>,
): string {
  const kid = item.kid?.trim()
  if (kid) return kid
  const business = item.business ?? 'archive'
  if (business === 'live' && typeof item.roomId === 'number' && item.roomId > 0) {
    return `live_${item.roomId}`
  }
  if ((business === 'archive' || business === 'pgc') && typeof item.aid === 'number' && item.aid > 0) {
    return `${business}_${item.aid}`
  }
  return item.videoId
}

export function getCloudHistoryResumeKeys(
  item: Pick<CloudHistoryItem, 'videoId' | 'business' | 'epId' | 'seasonId'>,
): string[] {
  const keys = new Set<string>()
  if (item.videoId.trim()) keys.add(item.videoId.trim())
  if (item.business === 'pgc') {
    if (typeof item.epId === 'number' && item.epId > 0) keys.add(`ep${item.epId}`)
    if (typeof item.seasonId === 'number' && item.seasonId > 0) keys.add(`ss${item.seasonId}`)
  }
  return [...keys]
}

function matchesCloudHistoryKey(item: CloudHistoryItem, keyOrVideoId: string): boolean {
  return getCloudHistoryItemKey(item) === keyOrVideoId || item.videoId === keyOrVideoId
}

export const useHistoryStore = defineStore('history', {
  state: (): {
    watchHistory: WatchHistoryItem[]
    searchHistory: string[]
    hotSearch: HotSearchItem[]
    loaded: boolean
    cloudResumeHints: Record<string, CloudResumeHint>
    cloudType: CloudHistoryFilterType
    cloudItems: CloudHistoryItem[]
    cloudMax: number
    cloudViewAt: number
    cloudCursorBusiness: string
    cloudHasMore: boolean
    cloudStatus: CloudHistoryStatus
    cloudLoadingMore: boolean
    cloudError: string | null
    cloudAuthRequired: boolean
    cloudShadowPaused: boolean
    cloudShadowLoaded: boolean
    cloudSearchQuery: string
    cloudSearchItems: CloudHistoryItem[]
    cloudSearchPage: number
    cloudSearchHasMore: boolean
    cloudSearchStatus: CloudHistoryStatus
    cloudSearchLoadingMore: boolean
    cloudSearchError: string | null
  } => ({
    watchHistory: [],
    searchHistory: [],
    hotSearch: [],
    loaded: false,
    cloudResumeHints: {},
    cloudType: 'all',
    cloudItems: [],
    cloudMax: 0,
    cloudViewAt: 0,
    cloudCursorBusiness: '',
    cloudHasMore: false,
    cloudStatus: 'idle',
    cloudLoadingMore: false,
    cloudError: null,
    cloudAuthRequired: false,
    cloudShadowPaused: false,
    cloudShadowLoaded: false,
    cloudSearchQuery: '',
    cloudSearchItems: [],
    cloudSearchPage: 0,
    cloudSearchHasMore: false,
    cloudSearchStatus: 'idle',
    cloudSearchLoadingMore: false,
    cloudSearchError: null,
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
    setCloudType(type: CloudHistoryFilterType) {
      this.cloudType = type
    },
    setCloudShadow(paused: boolean) {
      this.cloudShadowPaused = paused
      this.cloudShadowLoaded = true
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
        this.cloudCursorBusiness = ''
        this.cloudHasMore = false
        this.cloudLoadingMore = false
      }
    },
    completeCloudHistory(page: CloudHistoryPageModel, append = false) {
      if (append) {
        const seen = new Set(this.cloudItems.map((item) => getCloudHistoryItemKey(item)))
        const fresh = page.items.filter((item) => {
          const key = getCloudHistoryItemKey(item)
          if (seen.has(key)) return false
          seen.add(key)
          return true
        })
        this.cloudItems = [...this.cloudItems, ...fresh]
      } else {
        const seen = new Set<string>()
        this.cloudItems = page.items.filter((item) => {
          const key = getCloudHistoryItemKey(item)
          if (seen.has(key)) return false
          seen.add(key)
          return true
        })
      }
      this.cloudMax = page.max
      this.cloudViewAt = page.viewAt
      this.cloudCursorBusiness = page.cursorBusiness ?? ''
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
    beginCloudSearch(keyword: string, append = false) {
      this.cloudSearchError = null
      this.cloudSearchQuery = keyword
      if (append) {
        this.cloudSearchLoadingMore = true
      } else {
        this.cloudSearchStatus = 'loading'
        this.cloudSearchItems = []
        this.cloudSearchPage = 0
        this.cloudSearchHasMore = false
        this.cloudSearchLoadingMore = false
      }
    },
    completeCloudSearch(page: CloudHistorySearchPageModel, append = false) {
      if (append) {
        const seen = new Set(this.cloudSearchItems.map((item) => getCloudHistoryItemKey(item)))
        const fresh = page.items.filter((item) => {
          const key = getCloudHistoryItemKey(item)
          if (seen.has(key)) return false
          seen.add(key)
          return true
        })
        this.cloudSearchItems = [...this.cloudSearchItems, ...fresh]
      } else {
        const seen = new Set<string>()
        this.cloudSearchItems = page.items.filter((item) => {
          const key = getCloudHistoryItemKey(item)
          if (seen.has(key)) return false
          seen.add(key)
          return true
        })
      }
      this.cloudSearchQuery = page.keyword
      this.cloudSearchPage = page.page
      this.cloudSearchHasMore = page.hasMore
      this.cloudSearchLoadingMore = false
      this.cloudSearchError = null
      this.cloudAuthRequired = false
      this.cloudSearchStatus = this.cloudSearchItems.length > 0 ? 'ready' : 'empty'
    },
    failCloudSearch(error: string, authRequired = false) {
      this.cloudSearchLoadingMore = false
      this.cloudSearchError = error
      if (authRequired) {
        this.cloudAuthRequired = true
      }
      if (this.cloudSearchItems.length === 0 || authRequired) {
        this.cloudSearchStatus = 'error'
      }
    },
    clearCloudSearch() {
      this.cloudSearchQuery = ''
      this.cloudSearchItems = []
      this.cloudSearchPage = 0
      this.cloudSearchHasMore = false
      this.cloudSearchStatus = 'idle'
      this.cloudSearchLoadingMore = false
      this.cloudSearchError = null
    },
    removeCloudHistoryItem(keyOrVideoId: string): CloudHistoryRemovalRollback | null {
      const listIndex = this.cloudItems.findIndex((item) => matchesCloudHistoryKey(item, keyOrVideoId))
      const searchIndex = this.cloudSearchItems.findIndex((item) => matchesCloudHistoryKey(item, keyOrVideoId))
      const target =
        (listIndex >= 0 ? this.cloudItems[listIndex] : undefined)
        ?? (searchIndex >= 0 ? this.cloudSearchItems[searchIndex] : undefined)
      if (!target) return null

      const rollback: CloudHistoryRemovalRollback = {
        item: target,
        listIndex,
        listStatus: this.cloudStatus,
        searchIndex,
        searchStatus: this.cloudSearchStatus,
        resumeHints: [],
      }

      for (const resumeKey of getCloudHistoryResumeKeys(target)) {
        const hint = this.cloudResumeHints[resumeKey]
        if (hint) {
          rollback.resumeHints.push({ key: resumeKey, hint })
          this.clearCloudResumeHint(resumeKey)
        }
      }

      if (listIndex >= 0) {
        this.cloudItems = this.cloudItems.filter((item) => !matchesCloudHistoryKey(item, keyOrVideoId))
        if (this.cloudStatus === 'ready' && this.cloudItems.length === 0) {
          this.cloudStatus = 'empty'
        }
      }

      if (searchIndex >= 0) {
        this.cloudSearchItems = this.cloudSearchItems.filter((item) => !matchesCloudHistoryKey(item, keyOrVideoId))
        if (this.cloudSearchStatus === 'ready' && this.cloudSearchItems.length === 0) {
          this.cloudSearchStatus = 'empty'
        }
      }

      return rollback
    },
    restoreCloudHistoryItem(rollback: CloudHistoryRemovalRollback) {
      const key = getCloudHistoryItemKey(rollback.item)
      if (
        rollback.listIndex >= 0
        && !this.cloudItems.some((item) => getCloudHistoryItemKey(item) === key)
      ) {
        const nextList = [...this.cloudItems]
        const insertAt = Math.min(rollback.listIndex, nextList.length)
        nextList.splice(insertAt, 0, rollback.item)
        this.cloudItems = nextList
        this.cloudStatus = this.cloudItems.length > 0 ? 'ready' : rollback.listStatus
      }

      if (
        rollback.searchIndex >= 0
        && this.cloudSearchQuery.trim().length > 0
        && !this.cloudSearchItems.some((item) => getCloudHistoryItemKey(item) === key)
      ) {
        const nextSearch = [...this.cloudSearchItems]
        const insertAt = Math.min(rollback.searchIndex, nextSearch.length)
        nextSearch.splice(insertAt, 0, rollback.item)
        this.cloudSearchItems = nextSearch
        this.cloudSearchStatus = this.cloudSearchItems.length > 0 ? 'ready' : rollback.searchStatus
      }

      for (const entry of rollback.resumeHints) {
        this.setCloudResumeHint(entry.key, entry.hint)
      }
    },
    clearCloudHistory() {
      this.cloudItems = []
      this.cloudMax = 0
      this.cloudViewAt = 0
      this.cloudCursorBusiness = ''
      this.cloudHasMore = false
      this.cloudLoadingMore = false
      this.cloudError = null
      this.cloudStatus = 'empty'
      this.cloudSearchItems = []
      this.cloudSearchPage = 0
      this.cloudSearchHasMore = false
      this.cloudSearchLoadingMore = false
      this.cloudSearchError = null
      if (this.cloudSearchQuery.trim()) {
        this.cloudSearchStatus = 'empty'
      } else {
        this.cloudSearchStatus = 'idle'
      }
      this.cloudResumeHints = {}
    },
    resetCloudHistory() {
      this.cloudType = 'all'
      this.cloudItems = []
      this.cloudMax = 0
      this.cloudViewAt = 0
      this.cloudCursorBusiness = ''
      this.cloudHasMore = false
      this.cloudStatus = 'idle'
      this.cloudLoadingMore = false
      this.cloudError = null
      this.cloudAuthRequired = false
      this.cloudShadowPaused = false
      this.cloudShadowLoaded = false
      this.clearCloudSearch()
    },
    setSearchHistory(items: string[]) {
      this.searchHistory = [...items].slice(0, MAX_SEARCH_HISTORY)
    },
    addSearchHistory(keyword: string) {
      const normalized = keyword.trim()
      if (!normalized) return
      this.searchHistory = [
        normalized,
        ...this.searchHistory.filter((item) => item !== normalized),
      ].slice(0, MAX_SEARCH_HISTORY)
    },
    removeSearchHistory(keyword: string) {
      this.searchHistory = this.searchHistory.filter((item) => item !== keyword)
    },
    clearSearchHistory() {
      this.searchHistory = []
    },
    setHotSearch(items: HotSearchItem[]) {
      this.hotSearch = [...items]
    },
  },
})
