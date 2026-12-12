import { defineStore } from 'pinia'
import type {
  CommentModel,
  CommentRepliesPageModel,
  CommentSort,
  CommentsPageModel,
} from '@/types/comments'

export type CommentsStatus = 'idle' | 'loading' | 'ready' | 'empty' | 'error'

export interface CommentRemovalSnapshot {
  location: 'pinned' | 'root' | 'sub'
  comment: CommentModel
  index: number
  parentRoot?: number
  previewIndex?: number
  subIndex?: number
  prevTotal: number
  prevReplyCount?: number
  prevSubTotal?: number
  prevSubBucket?: SubRepliesState | null
}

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
    removeComment(videoId: string, rpid: number): CommentRemovalSnapshot | null {
      const state = this.byVideo[videoId]
      if (!state) return null

      if (state.pinned && state.pinned.rpid === rpid) {
        const snapshot: CommentRemovalSnapshot = {
          location: 'pinned',
          comment: state.pinned,
          index: 0,
          prevTotal: state.total,
          prevSubBucket: state.replies[rpid] ?? null,
        }
        state.pinned = null
        state.total = Math.max(0, state.total - 1)
        delete state.replies[rpid]
        state.status = state.items.length || state.pinned ? 'ready' : 'empty'
        return snapshot
      }

      const rootIndex = state.items.findIndex((item) => item.rpid === rpid)
      if (rootIndex >= 0) {
        const [removed] = state.items.splice(rootIndex, 1)
        const snapshot: CommentRemovalSnapshot = {
          location: 'root',
          comment: removed!,
          index: rootIndex,
          prevTotal: state.total,
          prevSubBucket: state.replies[rpid] ?? null,
        }
        state.total = Math.max(0, state.total - 1)
        delete state.replies[rpid]
        state.status = state.items.length || state.pinned ? 'ready' : 'empty'
        return snapshot
      }

      const roots = state.pinned ? [state.pinned, ...state.items] : state.items
      for (const root of roots) {
        const previewIndex = root.repliesPreview.findIndex((item) => item.rpid === rpid)
        const subBucket = state.replies[root.rpid]
        const subIndex = subBucket ? subBucket.items.findIndex((item) => item.rpid === rpid) : -1
        if (previewIndex >= 0 || subIndex >= 0) {
          const removed =
            previewIndex >= 0
              ? root.repliesPreview.splice(previewIndex, 1)[0]!
              : subBucket!.items[subIndex]!
          const prevReplyCount = root.replyCount
          const prevSubTotal = subBucket?.total
          if (subBucket && subIndex >= 0) {
            subBucket.items.splice(subIndex, 1)
            subBucket.total = Math.max(0, subBucket.total - 1)
          }
          root.replyCount = Math.max(0, root.replyCount - 1)
          return {
            location: 'sub',
            comment: removed,
            index: subIndex >= 0 ? subIndex : previewIndex,
            parentRoot: root.rpid,
            previewIndex,
            subIndex,
            prevTotal: state.total,
            prevReplyCount,
            prevSubTotal,
          }
        }
      }

      for (const [rootKey, subBucket] of Object.entries(state.replies)) {
        const subIndex = subBucket.items.findIndex((item) => item.rpid === rpid)
        if (subIndex >= 0) {
          const [removed] = subBucket.items.splice(subIndex, 1)
          const prevSubTotal = subBucket.total
          subBucket.total = Math.max(0, subBucket.total - 1)
          return {
            location: 'sub',
            comment: removed!,
            index: subIndex,
            parentRoot: Number(rootKey),
            previewIndex: -1,
            subIndex,
            prevTotal: state.total,
            prevSubTotal,
          }
        }
      }

      return null
    },
    restoreComment(videoId: string, snapshot: CommentRemovalSnapshot) {
      const state = this.byVideo[videoId]
      if (!state) return

      if (snapshot.location === 'pinned') {
        state.pinned = snapshot.comment
        state.total = snapshot.prevTotal
        if (snapshot.prevSubBucket) {
          state.replies[snapshot.comment.rpid] = snapshot.prevSubBucket
        }
        state.status = 'ready'
        return
      }

      if (snapshot.location === 'root') {
        const insertAt = Math.max(0, Math.min(snapshot.index, state.items.length))
        state.items.splice(insertAt, 0, snapshot.comment)
        state.total = snapshot.prevTotal
        if (snapshot.prevSubBucket) {
          state.replies[snapshot.comment.rpid] = snapshot.prevSubBucket
        }
        state.status = 'ready'
        return
      }

      if (snapshot.location === 'sub' && snapshot.parentRoot !== undefined) {
        const roots = state.pinned ? [state.pinned, ...state.items] : state.items
        const parent = roots.find((item) => item.rpid === snapshot.parentRoot)
        if (parent) {
          if (typeof snapshot.prevReplyCount === 'number') {
            parent.replyCount = snapshot.prevReplyCount
          }
          if (typeof snapshot.previewIndex === 'number' && snapshot.previewIndex >= 0) {
            const idx = Math.max(0, Math.min(snapshot.previewIndex, parent.repliesPreview.length))
            parent.repliesPreview.splice(idx, 0, snapshot.comment)
          }
        }
        const subBucket = state.replies[snapshot.parentRoot]
        if (subBucket && typeof snapshot.subIndex === 'number' && snapshot.subIndex >= 0) {
          const idx = Math.max(0, Math.min(snapshot.subIndex, subBucket.items.length))
          subBucket.items.splice(idx, 0, snapshot.comment)
          if (typeof snapshot.prevSubTotal === 'number') {
            subBucket.total = snapshot.prevSubTotal
          }
        }
      }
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
