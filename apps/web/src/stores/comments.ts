import { markRaw } from 'vue'
import { defineStore } from 'pinia'
import type {
  CommentModel,
  CommentRepliesPageModel,
  CommentSort,
  CommentsPageModel,
} from '@/types/comments'

export const MAX_CACHED_COMMENT_VIDEOS = 20

export function buildCommentCacheKey(
  videoId: string,
  oid?: string | null,
  replyType?: number | null,
): string {
  const normalizedOid = oid?.trim() ?? ''
  const typeNum =
    typeof replyType === 'number' && Number.isFinite(replyType) && replyType > 0
      ? Math.floor(replyType)
      : 1
  if (normalizedOid && typeNum !== 1) {
    return `dyn:${typeNum}:${normalizedOid}`
  }
  return videoId
}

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
  oidStr: string | null
  replyType: number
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

function freezeRawComment(comment: CommentModel): CommentModel {
  const emotes = comment.emotes ? markRaw(comment.emotes) : markRaw({})
  const pictures = markRaw(comment.pictures ? [...comment.pictures] : [])
  const repliesPreview = markRaw(
    comment.repliesPreview?.length
      ? comment.repliesPreview.map((reply) => freezeRawComment(reply))
      : [],
  )
  return markRaw({
    ...comment,
    emotes,
    pictures,
    repliesPreview,
  })
}

function freezeRawList(items: CommentModel[]): CommentModel[] {
  return markRaw(items.map((item) => freezeRawComment(item)))
}

function createVideoComments(sort: CommentSort = 'hot'): VideoCommentsState {
  return {
    aid: 0,
    oidStr: null,
    replyType: 1,
    sort,
    total: 0,
    pinned: null,
    items: markRaw([]),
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
    items: markRaw([]),
    page: 0,
    total: 0,
    hasMore: true,
    loading: false,
    error: null,
  }
}

function applyLikeToComment(
  item: CommentModel,
  rpid: number,
  liked: boolean,
): { item: CommentModel; touched: boolean } {
  let touched = false
  let nextLiked = item.liked
  let nextLikeCount = item.likeCount

  if (item.rpid === rpid) {
    if (item.liked !== liked) {
      nextLiked = liked
      nextLikeCount = Math.max(0, item.likeCount + (liked ? 1 : -1))
    }
    touched = true
  }

  let nextPreview = item.repliesPreview
  if (item.repliesPreview.length) {
    const nested = applyLikeToList(item.repliesPreview, rpid, liked)
    if (nested.touched) {
      touched = true
      nextPreview = nested.items
    }
  }

  if (!touched) return { item, touched: false }
  return {
    item: freezeRawComment({
      ...item,
      liked: nextLiked,
      likeCount: nextLikeCount,
      repliesPreview: nextPreview,
    }),
    touched: true,
  }
}

function applyLikeToList(
  items: CommentModel[],
  rpid: number,
  liked: boolean,
): { items: CommentModel[]; touched: boolean } {
  let touched = false
  const nextItems = items.map((item) => {
    const result = applyLikeToComment(item, rpid, liked)
    if (result.touched) touched = true
    return result.item
  })
  return touched ? { items: markRaw(nextItems), touched: true } : { items, touched: false }
}

function updateRootComment(
  state: VideoCommentsState,
  rootRpid: number,
  updater: (root: CommentModel) => CommentModel,
): boolean {
  if (state.pinned && state.pinned.rpid === rootRpid) {
    state.pinned = freezeRawComment(updater(state.pinned))
    return true
  }
  const index = state.items.findIndex((item) => item.rpid === rootRpid)
  if (index < 0) return false
  const nextItems = [...state.items]
  nextItems[index] = freezeRawComment(updater(state.items[index]!))
  state.items = markRaw(nextItems)
  return true
}

export const useCommentsStore = defineStore('comments', {
  state: (): {
    byVideo: Record<string, VideoCommentsState>
    lruKeys: string[]
    activeVideoId: string | null
  } => ({
    byVideo: {},
    lruKeys: [],
    activeVideoId: null,
  }),
  actions: {
    setActiveVideo(videoId: string | null) {
      this.activeVideoId = videoId
      if (videoId && this.byVideo[videoId]) {
        this.touch(videoId)
      }
    },
    touch(videoId: string) {
      if (!videoId) return
      const idx = this.lruKeys.indexOf(videoId)
      if (idx !== -1) this.lruKeys.splice(idx, 1)
      this.lruKeys.push(videoId)
      this.evictIfNeeded()
    },
    evictIfNeeded() {
      while (this.lruKeys.length > MAX_CACHED_COMMENT_VIDEOS) {
        const victimIdx = this.lruKeys.findIndex((id) => id !== this.activeVideoId)
        if (victimIdx === -1) break
        const [victim] = this.lruKeys.splice(victimIdx, 1)
        if (victim) delete this.byVideo[victim]
      }
    },
    ensure(videoId: string): VideoCommentsState {
      const state = (this.byVideo[videoId] ??= createVideoComments())
      this.touch(videoId)
      return state
    },
    begin(videoId: string, sort: CommentSort, append = false) {
      const state = this.ensure(videoId)
      const sortChanged = state.sort !== sort
      state.sort = sort
      state.status = 'loading'
      state.error = null
      if (!append || sortChanged) {
        state.items = markRaw([])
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
      if (typeof page.oidStr === 'string' && page.oidStr.trim()) {
        state.oidStr = page.oidStr.trim()
      }
      if (typeof page.replyType === 'number' && Number.isFinite(page.replyType) && page.replyType > 0) {
        state.replyType = Math.floor(page.replyType)
      }
      state.total = page.total
      if (!append) {
        state.pinned = page.pinned ? freezeRawComment(page.pinned) : null
        state.items = freezeRawList(page.items)
      } else {
        const seen = new Set(state.items.map((item) => item.rpid))
        const incoming = page.items
          .filter((item) => !seen.has(item.rpid))
          .map((item) => freezeRawComment(item))
        state.items = markRaw([...state.items, ...incoming])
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
      this.touch(videoId)
      let touched = false
      if (state.pinned) {
        const pinnedResult = applyLikeToComment(state.pinned, rpid, liked)
        if (pinnedResult.touched) {
          state.pinned = pinnedResult.item
          touched = true
        }
      }
      const listResult = applyLikeToList(state.items, rpid, liked)
      if (listResult.touched) {
        state.items = listResult.items
        touched = true
      }
      for (const bucket of Object.values(state.replies)) {
        const subResult = applyLikeToList(bucket.items, rpid, liked)
        if (subResult.touched) {
          bucket.items = subResult.items
          touched = true
        }
      }
      return touched
    },
    prependPosted(videoId: string, comment: CommentModel) {
      const state = this.ensure(videoId)
      const rawComment = freezeRawComment(comment)
      if (rawComment.root === 0) {
        state.items = markRaw([
          rawComment,
          ...state.items.filter((item) => item.rpid !== rawComment.rpid),
        ])
        state.total += 1
        state.status = 'ready'
        return
      }
      updateRootComment(state, rawComment.root, (parent) => ({
        ...parent,
        replyCount: parent.replyCount + 1,
        repliesPreview:
          parent.repliesPreview.length < 3
            ? markRaw([...parent.repliesPreview, rawComment])
            : parent.repliesPreview,
      }))
      const sub = state.replies[rawComment.root]
      if (sub) {
        sub.items = markRaw([...sub.items, rawComment])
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
        const incoming = page.items
          .filter((item) => !seen.has(item.rpid))
          .map((item) => freezeRawComment(item))
        sub.items = markRaw([...sub.items, ...incoming])
      } else {
        sub.items = freezeRawList(page.items)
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
      this.touch(videoId)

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
        const removed = state.items[rootIndex]!
        state.items = markRaw(state.items.filter((_, idx) => idx !== rootIndex))
        const snapshot: CommentRemovalSnapshot = {
          location: 'root',
          comment: removed,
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
              ? root.repliesPreview[previewIndex]!
              : subBucket!.items[subIndex]!
          const prevReplyCount = root.replyCount
          const prevSubTotal = subBucket?.total
          if (subBucket && subIndex >= 0) {
            subBucket.items = markRaw(subBucket.items.filter((_, idx) => idx !== subIndex))
            subBucket.total = Math.max(0, subBucket.total - 1)
          }
          updateRootComment(state, root.rpid, (parent) => ({
            ...parent,
            replyCount: Math.max(0, parent.replyCount - 1),
            repliesPreview:
              previewIndex >= 0
                ? markRaw(parent.repliesPreview.filter((_, idx) => idx !== previewIndex))
                : parent.repliesPreview,
          }))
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
          const removed = subBucket.items[subIndex]!
          const prevSubTotal = subBucket.total
          subBucket.items = markRaw(subBucket.items.filter((_, idx) => idx !== subIndex))
          subBucket.total = Math.max(0, subBucket.total - 1)
          return {
            location: 'sub',
            comment: removed,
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
      const rawComment = freezeRawComment(snapshot.comment)

      if (snapshot.location === 'pinned') {
        state.pinned = rawComment
        state.total = snapshot.prevTotal
        if (snapshot.prevSubBucket) {
          state.replies[rawComment.rpid] = snapshot.prevSubBucket
        }
        state.status = 'ready'
        return
      }

      if (snapshot.location === 'root') {
        const insertAt = Math.max(0, Math.min(snapshot.index, state.items.length))
        const nextItems = [...state.items]
        nextItems.splice(insertAt, 0, rawComment)
        state.items = markRaw(nextItems)
        state.total = snapshot.prevTotal
        if (snapshot.prevSubBucket) {
          state.replies[rawComment.rpid] = snapshot.prevSubBucket
        }
        state.status = 'ready'
        return
      }

      if (snapshot.location === 'sub' && snapshot.parentRoot !== undefined) {
        updateRootComment(state, snapshot.parentRoot, (parent) => {
          let nextPreview = parent.repliesPreview
          if (typeof snapshot.previewIndex === 'number' && snapshot.previewIndex >= 0) {
            const idx = Math.max(0, Math.min(snapshot.previewIndex, parent.repliesPreview.length))
            const copy = [...parent.repliesPreview]
            copy.splice(idx, 0, rawComment)
            nextPreview = markRaw(copy)
          }
          return {
            ...parent,
            replyCount:
              typeof snapshot.prevReplyCount === 'number'
                ? snapshot.prevReplyCount
                : parent.replyCount,
            repliesPreview: nextPreview,
          }
        })
        const subBucket = state.replies[snapshot.parentRoot]
        if (subBucket && typeof snapshot.subIndex === 'number' && snapshot.subIndex >= 0) {
          const idx = Math.max(0, Math.min(snapshot.subIndex, subBucket.items.length))
          const copy = [...subBucket.items]
          copy.splice(idx, 0, rawComment)
          subBucket.items = markRaw(copy)
          if (typeof snapshot.prevSubTotal === 'number') {
            subBucket.total = snapshot.prevSubTotal
          }
        }
      }
    },
    clear(videoId?: string) {
      if (videoId) {
        delete this.byVideo[videoId]
        const idx = this.lruKeys.indexOf(videoId)
        if (idx !== -1) this.lruKeys.splice(idx, 1)
        if (this.activeVideoId === videoId) this.activeVideoId = null
      } else {
        this.byVideo = {}
        this.lruKeys = []
        this.activeVideoId = null
      }
    },
  },
})
