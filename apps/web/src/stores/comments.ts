import { defineStore } from 'pinia'
import type {
  CommentModel,
  CommentRepliesPageModel,
  CommentSort,
  CommentsPageModel,
} from '@/types/comments'

export type CommentsStatus = 'idle' | 'loading' | 'ready' | 'empty' | 'error'

export interface SubRepliesState {
  items: CommentModel[]
  page: number
  total: number
  hasMore: boolean
  loading: boolean
  error: string | null
}

export interface VideoCommentsState {
  aid: number
  sort: CommentSort
  total: number
  pinned: CommentModel | null
  items: CommentModel[]
  next: number
  nextOffset: string | null
  isEnd: boolean
  status: CommentsStatus
  error: string | null
  replies: Record<number, SubRepliesState>
}

function createVideoComments(sort: CommentSort = 'hot'): VideoCommentsState {
  return {
    aid: 0,
    sort,
    total: 0,
    pinned: null,
    items: [],
    next: 0,
    nextOffset: null,
    isEnd: false,
    status: 'idle',
    error: null,
    replies: {},
  }
}

function createSubReplies(): SubRepliesState {
  return {
    items: [],
    page: 0,
    total: 0,
    hasMore: true,
    loading: false,
    error: null,
  }
}

function applyLikeToTree(items: CommentModel[], rpid: number, liked: boolean): boolean {
  let updated = false
  for (const item of items) {
    if (item.rpid === rpid) {
      if (item.liked !== liked) {
        item.liked = liked
        item.likeCount = Math.max(0, item.likeCount + (liked ? 1 : -1))
      }
      updated = true
    }
    if (item.repliesPreview.length && applyLikeToTree(item.repliesPreview, rpid, liked)) {
      updated = true
    }
  }
  return updated
}

export const useCommentsStore = defineStore('comments', {
  state: (): { byVideo: Record<string, VideoCommentsState> } => ({ byVideo: {} }),
  actions: {
    ensure(videoId: string): VideoCommentsState {
      return (this.byVideo[videoId] ??= createVideoComments())
    },
    begin(videoId: string, sort: CommentSort, append = false) {
      const state = this.ensure(videoId)
      const sortChanged = state.sort !== sort
      state.sort = sort
      state.status = 'loading'
      state.error = null
      if (!append || sortChanged) {
        state.items = []
        state.pinned = null
        state.next = 0
        state.nextOffset = null
        state.isEnd = false
        state.replies = {}
      }
    },
    complete(videoId: string, page: CommentsPageModel, append = false) {
      const state = this.ensure(videoId)
      state.aid = page.aid
      state.total = page.total
      if (!append) {
        state.pinned = page.pinned
        state.items = [...page.items]
      } else {
        const seen = new Set(state.items.map((item) => item.rpid))
        const incoming = page.items.filter((item) => !seen.has(item.rpid))
        state.items = [...state.items, ...incoming]
      }
      state.next = page.next
      state.nextOffset = page.nextOffset
      state.isEnd = page.isEnd
      state.error = null
      state.status = state.items.length || state.pinned ? 'ready' : 'empty'
    },
    fail(videoId: string, error: string) {
      const state = this.ensure(videoId)
      state.status = 'error'
      state.error = error
    },
    toggleLikeOptimistic(videoId: string, rpid: number, liked: boolean): boolean {
      const state = this.byVideo[videoId]
      if (!state) return false
      let touched = false
      if (state.pinned && applyLikeToTree([state.pinned], rpid, liked)) touched = true
      if (applyLikeToTree(state.items, rpid, liked)) touched = true
      for (const bucket of Object.values(state.replies)) {
        if (applyLikeToTree(bucket.items, rpid, liked)) touched = true
      }
      return touched
    },
    prependPosted(videoId: string, comment: CommentModel) {
      const state = this.ensure(videoId)
      if (comment.root === 0) {
        state.items = [comment, ...state.items.filter((item) => item.rpid !== comment.rpid)]
        state.total += 1
        state.status = 'ready'
        return
      }
      const roots = state.pinned ? [state.pinned, ...state.items] : state.items
      const parent = roots.find((item) => item.rpid === comment.root)
      if (parent) {
        parent.replyCount += 1
        if (parent.repliesPreview.length < 3) {
          parent.repliesPreview = [...parent.repliesPreview, comment]
        }
      }
      const sub = state.replies[comment.root]
      if (sub) {
        sub.items = [...sub.items, comment]
        sub.total += 1
      }
    },
    beginReplies(videoId: string, root: number) {
      const state = this.ensure(videoId)
      const sub = (state.replies[root] ??= createSubReplies())
      sub.loading = true
      sub.error = null
    },
    completeReplies(videoId: string, root: number, page: CommentRepliesPageModel, append = false) {
      const state = this.ensure(videoId)
      const sub = (state.replies[root] ??= createSubReplies())
      if (append) {
        const seen = new Set(sub.items.map((item) => item.rpid))
        const incoming = page.items.filter((item) => !seen.has(item.rpid))
        sub.items = [...sub.items, ...incoming]
      } else {
        sub.items = [...page.items]
      }
      sub.page = page.page
      sub.total = page.total
      sub.hasMore = page.hasMore
      sub.loading = false
      sub.error = null
    },
    failReplies(videoId: string, root: number, error: string) {
      const state = this.ensure(videoId)
      const sub = (state.replies[root] ??= createSubReplies())
      sub.loading = false
      sub.error = error
    },
    clear(videoId?: string) {
      if (videoId) {
        delete this.byVideo[videoId]
      } else {
        this.byVideo = {}
      }
    },
  },
})
