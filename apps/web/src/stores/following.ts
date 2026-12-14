import { defineStore } from 'pinia'
import type { FollowingFeedPageModel, FollowingLiveUser, FollowingUp, FollowingVideoItem } from '@/types/following'

export type FollowingStatus = 'idle' | 'loading' | 'ready' | 'empty' | 'error'

export const useFollowingStore = defineStore('following', {
  state: (): {
    ups: FollowingUp[]
    liveUsers: FollowingLiveUser[]
    portalLoaded: boolean
    selectedMid: string | null
    items: FollowingVideoItem[]
    offset: string
    hasMore: boolean
    status: FollowingStatus
    loadingMore: boolean
    refreshing: boolean
    error: string | null
    authRequired: boolean
  } => ({
    ups: [],
    liveUsers: [],
    portalLoaded: false,
    selectedMid: null,
    items: [],
    offset: '',
    hasMore: false,
    status: 'idle',
    loadingMore: false,
    refreshing: false,
    error: null,
    authRequired: false,
  }),
  getters: {
    selectedUp: (state): FollowingUp | null =>
      state.selectedMid ? (state.ups.find((up) => up.mid === state.selectedMid) ?? null) : null,
  },
  actions: {
    setUps(ups: FollowingUp[]) {
      this.ups = [...ups]
      this.portalLoaded = true
    },
    setLiveUsers(liveUsers: FollowingLiveUser[]) {
      this.liveUsers = [...liveUsers]
    },
    setPortal(ups: FollowingUp[], liveUsers: FollowingLiveUser[]) {
      this.ups = [...ups]
      this.liveUsers = [...liveUsers]
      this.portalLoaded = true
    },
    selectMid(mid: string | null) {
      this.selectedMid = mid
    },
    beginFeed(options: { append?: boolean; refresh?: boolean } = {}) {
      this.error = null
      this.authRequired = false
      if (options.append) {
        this.loadingMore = true
      } else if (options.refresh && this.items.length > 0) {
        this.refreshing = true
      } else {
        this.status = 'loading'
        this.items = []
        this.offset = ''
        this.hasMore = false
      }
    },
    completeFeed(page: FollowingFeedPageModel, append = false) {
      if (append) {
        const seen = new Set(this.items.map((item) => item.dynamicId || item.videoId))
        const fresh = page.items.filter((item) => !seen.has(item.dynamicId || item.videoId))
        this.items = [...this.items, ...fresh]
      } else {
        this.items = [...page.items]
      }
      this.offset = page.offset
      this.hasMore = page.hasMore
      this.loadingMore = false
      this.refreshing = false
      this.error = null
      this.authRequired = false
      this.status = this.items.length > 0 ? 'ready' : 'empty'
    },
    failFeed(error: string, authRequired = false) {
      this.loadingMore = false
      this.refreshing = false
      this.error = error
      this.authRequired = authRequired
      if (this.items.length === 0 || authRequired) {
        this.status = 'error'
      }
    },
    reset() {
      this.ups = []
      this.liveUsers = []
      this.portalLoaded = false
      this.selectedMid = null
      this.items = []
      this.offset = ''
      this.hasMore = false
      this.status = 'idle'
      this.loadingMore = false
      this.refreshing = false
      this.error = null
      this.authRequired = false
    },
  },
})
