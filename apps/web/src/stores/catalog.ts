import { defineStore } from 'pinia'
import type {
  SearchDuration,
  SearchOrder,
  SearchPgcItem,
  SearchTab,
  SearchUserItem,
  VideoCardModel,
} from '@/types/app'

export type SearchStatus = 'idle' | 'loading' | 'ready' | 'empty' | 'error'
export type SearchPgcTab = 'bangumi' | 'ft'

export interface SearchPgcBucket {
  items: SearchPgcItem[]
  page: number
  total: number
  hasMore: boolean
  status: SearchStatus
  keyword: string
  errorCode: string | null
  canRetry: boolean
}

function createEmptyPgcBucket(): SearchPgcBucket {
  return {
    items: [],
    page: 0,
    total: 0,
    hasMore: false,
    status: 'idle',
    keyword: '',
    errorCode: null,
    canRetry: false,
  }
}

export const useCatalogStore = defineStore('catalog', {
  state: (): {
    keyword: string
    activeTab: SearchTab
    order: SearchOrder
    duration: SearchDuration
    videos: VideoCardModel[]
    nextCursor: string
    total: number
    status: SearchStatus
    errorCode: string | null
    canRetry: boolean
    videoSignature: string
    users: SearchUserItem[]
    userNextCursor: string
    userTotal: number
    userStatus: SearchStatus
    userErrorCode: string | null
    userCanRetry: boolean
    userKeyword: string
    pgcBuckets: Record<SearchPgcTab, SearchPgcBucket>
  } => ({
    keyword: '',
    activeTab: 'video',
    order: 'totalrank',
    duration: 0,
    videos: [],
    nextCursor: '',
    total: 0,
    status: 'idle',
    errorCode: null,
    canRetry: false,
    videoSignature: '',
    users: [],
    userNextCursor: '',
    userTotal: 0,
    userStatus: 'idle',
    userErrorCode: null,
    userCanRetry: false,
    userKeyword: '',
    pgcBuckets: {
      bangumi: createEmptyPgcBucket(),
      ft: createEmptyPgcBucket(),
    },
  }),
  actions: {
    setActiveTab(tab: SearchTab) {
      this.activeTab = tab
    },
    setOrder(order: SearchOrder) {
      this.order = order
    },
    setDuration(duration: SearchDuration) {
      this.duration = duration
    },
    resetFilters() {
      this.order = 'totalrank'
      this.duration = 0
    },
    begin(keyword: string, append: boolean) {
      this.keyword = keyword
      this.status = 'loading'
      this.errorCode = null
      this.canRetry = false
      if (!append) {
        this.videos = []
        this.total = 0
        this.nextCursor = ''
      }
    },
    complete(videos: VideoCardModel[], nextCursor: string, total: number, append: boolean) {
      this.videos = append ? [...this.videos, ...videos] : [...videos]
      this.nextCursor = nextCursor
      this.total = total
      this.videoSignature = `${this.keyword}|${this.order}|${this.duration}`
      this.status = this.videos.length ? 'ready' : 'empty'
    },
    fail(code: string, canRetry: boolean) {
      this.status = 'error'
      this.errorCode = code
      this.canRetry = canRetry
    },
    beginUsers(keyword: string, append: boolean) {
      this.keyword = keyword
      this.userKeyword = keyword
      this.userStatus = 'loading'
      this.userErrorCode = null
      this.userCanRetry = false
      if (!append) {
        this.users = []
        this.userTotal = 0
        this.userNextCursor = ''
      }
    },
    completeUsers(users: SearchUserItem[], nextCursor: string, total: number, append: boolean) {
      if (append) {
        const seen = new Set(this.users.map((item) => item.mid))
        this.users = [...this.users, ...users.filter((item) => !seen.has(item.mid))]
      } else {
        this.users = [...users]
      }
      this.userNextCursor = nextCursor
      this.userTotal = total
      this.userStatus = this.users.length ? 'ready' : 'empty'
    },
    failUsers(code: string, canRetry: boolean) {
      this.userStatus = 'error'
      this.userErrorCode = code
      this.userCanRetry = canRetry
    },
    setUserFollowing(mid: string, following: boolean, deltaFans = 0) {
      const target = this.users.find((item) => item.mid === mid)
      if (!target) return
      target.isFollowing = following
      if (deltaFans !== 0) {
        target.fans = Math.max(0, target.fans + deltaFans)
      }
    },
    beginPgc(tab: SearchPgcTab, keyword: string, append: boolean) {
      const bucket = this.pgcBuckets[tab]
      this.keyword = keyword
      bucket.keyword = keyword
      bucket.status = 'loading'
      bucket.errorCode = null
      bucket.canRetry = false
      if (!append) {
        bucket.items = []
        bucket.page = 0
        bucket.total = 0
        bucket.hasMore = false
      }
    },
    completePgc(
      tab: SearchPgcTab,
      items: SearchPgcItem[],
      page: number,
      total: number,
      hasMore: boolean,
      append: boolean,
    ) {
      const bucket = this.pgcBuckets[tab]
      if (append) {
        const seen = new Set(bucket.items.map((item) => item.seasonId))
        bucket.items = [...bucket.items, ...items.filter((item) => !seen.has(item.seasonId))]
      } else {
        bucket.items = [...items]
      }
      bucket.page = page
      bucket.total = total
      bucket.hasMore = hasMore
      bucket.status = bucket.items.length ? 'ready' : 'empty'
    },
    failPgc(tab: SearchPgcTab, code: string, canRetry: boolean) {
      const bucket = this.pgcBuckets[tab]
      bucket.status = 'error'
      bucket.errorCode = code
      bucket.canRetry = canRetry
    },
    resetPgcBuckets() {
      this.pgcBuckets.bangumi = createEmptyPgcBucket()
      this.pgcBuckets.ft = createEmptyPgcBucket()
    },
  },
})
