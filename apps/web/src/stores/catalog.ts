import { defineStore } from 'pinia'
import type {
  SearchDuration,
  SearchLiveRoomItem,
  SearchOrder,
  SearchPubtimeRange,
  SearchPgcItem,
  SearchTab,
  SearchTid,
  SearchUserItem,
  SearchUserOrder,
  SearchUserType,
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

export interface SearchLiveBucket {
  items: SearchLiveRoomItem[]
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

function createEmptyLiveBucket(): SearchLiveBucket {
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
    tid: SearchTid
    pubtimeRange: SearchPubtimeRange
    videos: VideoCardModel[]
    nextCursor: string
    total: number
    status: SearchStatus
    errorCode: string | null
    canRetry: boolean
    videoSignature: string
    userOrder: SearchUserOrder
    userType: SearchUserType
    users: SearchUserItem[]
    userNextCursor: string
    userTotal: number
    userStatus: SearchStatus
    userErrorCode: string | null
    userCanRetry: boolean
    userKeyword: string
    userSignature: string
    pgcBuckets: Record<SearchPgcTab, SearchPgcBucket>
    liveSearch: SearchLiveBucket
  } => ({
    keyword: '',
    activeTab: 'video',
    order: 'totalrank',
    duration: 0,
    tid: 0,
    pubtimeRange: 'all',
    videos: [],
    nextCursor: '',
    total: 0,
    status: 'idle',
    errorCode: null,
    canRetry: false,
    videoSignature: '',
    userOrder: 'default',
    userType: 0,
    users: [],
    userNextCursor: '',
    userTotal: 0,
    userStatus: 'idle',
    userErrorCode: null,
    userCanRetry: false,
    userKeyword: '',
    userSignature: '',
    pgcBuckets: {
      bangumi: createEmptyPgcBucket(),
      ft: createEmptyPgcBucket(),
    },
    liveSearch: createEmptyLiveBucket(),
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
    setTid(tid: SearchTid) {
      this.tid = tid
    },
    setPubtimeRange(range: SearchPubtimeRange) {
      this.pubtimeRange = range
    },
    resetFilters() {
      this.order = 'totalrank'
      this.duration = 0
      this.tid = 0
      this.pubtimeRange = 'all'
    },
    setUserOrder(order: SearchUserOrder) {
      this.userOrder = order
    },
    setUserType(userType: SearchUserType) {
      this.userType = userType
    },
    resetUserFilters() {
      this.userOrder = 'default'
      this.userType = 0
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
      this.videoSignature = `${this.keyword}|${this.order}|${this.duration}|${this.tid}|${this.pubtimeRange}`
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
      this.userSignature = `${this.userKeyword}|${this.userOrder}|${this.userType}`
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
    beginLiveSearch(keyword: string, append: boolean) {
      this.keyword = keyword
      this.liveSearch.keyword = keyword
      this.liveSearch.status = 'loading'
      this.liveSearch.errorCode = null
      this.liveSearch.canRetry = false
      if (!append) {
        this.liveSearch.items = []
        this.liveSearch.page = 0
        this.liveSearch.total = 0
        this.liveSearch.hasMore = false
      }
    },
    completeLiveSearch(
      items: SearchLiveRoomItem[],
      page: number,
      total: number,
      hasMore: boolean,
      append: boolean,
    ) {
      if (append) {
        const seen = new Set(this.liveSearch.items.map((entry) => entry.roomId))
        this.liveSearch.items = [
          ...this.liveSearch.items,
          ...items.filter((entry) => !seen.has(entry.roomId)),
        ]
      } else {
        const seen = new Set<number>()
        this.liveSearch.items = items.filter((entry) => {
          if (seen.has(entry.roomId)) return false
          seen.add(entry.roomId)
          return true
        })
      }
      this.liveSearch.page = page
      this.liveSearch.total = Math.max(total, this.liveSearch.items.length)
      this.liveSearch.hasMore = Boolean(hasMore)
      this.liveSearch.status = this.liveSearch.items.length ? 'ready' : 'empty'
    },
    failLiveSearch(code: string, canRetry: boolean) {
      this.liveSearch.status = 'error'
      this.liveSearch.errorCode = code
      this.liveSearch.canRetry = canRetry
    },
    clearLiveSearch() {
      this.liveSearch = createEmptyLiveBucket()
    },
  },
})
