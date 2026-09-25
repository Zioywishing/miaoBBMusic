import { defineStore } from 'pinia'
import type { VideoCardModel } from '@/types/app'

export type SearchStatus = 'idle' | 'loading' | 'ready' | 'empty' | 'error'

export const useCatalogStore = defineStore('catalog', {
  state: (): {
    keyword: string
    videos: VideoCardModel[]
    nextCursor: string
    total: number
    status: SearchStatus
    errorCode: string | null
    canRetry: boolean
  } => ({ keyword: '', videos: [], nextCursor: '', total: 0, status: 'idle', errorCode: null, canRetry: false }),
  actions: {
    begin(keyword: string, append: boolean) {
      this.keyword = keyword
      this.status = 'loading'
      this.errorCode = null
      this.canRetry = false
      if (!append) {
        this.videos = []
        this.nextCursor = ''
        this.total = 0
      }
    },
    complete(videos: VideoCardModel[], nextCursor: string, total: number, append: boolean) {
      this.videos = append ? [...this.videos, ...videos] : videos
      this.nextCursor = nextCursor
      this.total = total
      this.status = this.videos.length ? 'ready' : 'empty'
    },
    fail(code: string, canRetry: boolean) {
      this.status = 'error'
      this.errorCode = code
      this.canRetry = canRetry
    },
  },
})
