import { defineStore } from 'pinia'
import type { VideoCardModel } from '@/types/app'
import type { FeedCategory, FeedPageModel } from '@/types/feed'

export type FeedStatus = 'idle' | 'loading' | 'ready' | 'empty' | 'error'

export interface FeedBucket {
  items: VideoCardModel[]
  page: number
  freshIdx: number
  hasMore: boolean
  chartLabel: string
  status: FeedStatus
  error: string | null
}

function createEmptyBucket(): FeedBucket {
  return {
    items: [],
    page: 0,
    freshIdx: 0,
    hasMore: true,
    chartLabel: '',
    status: 'idle',
    error: null,
  }
}

function createInitialBuckets(): Record<FeedCategory, FeedBucket> {
  return {
    rcmd: createEmptyBucket(),
    popular: createEmptyBucket(),
    rank_anime: createEmptyBucket(),
    rank_game: createEmptyBucket(),
    rank_knowledge: createEmptyBucket(),
    rank_tech: createEmptyBucket(),
    music: createEmptyBucket(),
    rank_life: createEmptyBucket(),
  }
}

export const useFeedStore = defineStore('feed', {
  state: (): {
    activeCategory: FeedCategory
    buckets: Record<FeedCategory, FeedBucket>
  } => ({
    activeCategory: 'rcmd',
    buckets: createInitialBuckets(),
  }),
  getters: {
    current: (state): FeedBucket => state.buckets[state.activeCategory] ?? state.buckets.rcmd,
    bucket: (state) => (category: FeedCategory): FeedBucket => state.buckets[category] ?? state.buckets.rcmd,
  },
  actions: {
    setCategory(category: FeedCategory) {
      this.activeCategory = category
    },
    begin(category: FeedCategory, append = false) {
      const target = this.buckets[category]
      target.status = 'loading'
      target.error = null
      if (!append) {
        target.items = []
        target.page = 0
        target.hasMore = true
      }
    },
    complete(category: FeedCategory, result: FeedPageModel, append = false) {
      const target = this.buckets[category]
      if (append) {
        const seen = new Set(target.items.map((item) => item.videoId))
        const incoming = result.items.filter((item) => !seen.has(item.videoId))
        target.items = [...target.items, ...incoming]
      } else {
        target.items = [...result.items]
      }
      target.page = result.page
      target.freshIdx = result.freshIdx
      target.hasMore = result.hasMore
      if (typeof result.chartLabel === 'string') {
        target.chartLabel = result.chartLabel
      } else if (!append) {
        target.chartLabel = ''
      }
      target.error = null
      target.status = target.items.length ? 'ready' : 'empty'
    },
    fail(category: FeedCategory, error: string) {
      const target = this.buckets[category]
      target.status = 'error'
      target.error = error
    },
    reset(category?: FeedCategory) {
      if (category) {
        this.buckets[category] = createEmptyBucket()
      } else {
        this.buckets = createInitialBuckets()
      }
    },
  },
})
