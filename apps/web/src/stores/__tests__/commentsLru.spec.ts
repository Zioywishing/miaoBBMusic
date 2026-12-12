import { isReactive } from 'vue'
import { createPinia, setActivePinia } from 'pinia'
import { beforeEach, describe, expect, it } from 'vitest'
import { MAX_CACHED_COMMENT_VIDEOS, useCommentsStore } from '@/stores/comments'
import type { CommentModel, CommentsPageModel } from '@/types/comments'

function makeComment(rpid: number, overrides: Partial<CommentModel> = {}): CommentModel {
  return {
    rpid,
    root: 0,
    parent: 0,
    memberMid: '10001',
    memberName: `用户${rpid}`,
    memberAvatar: '',
    memberLevel: 4,
    message: `测试评论 #${rpid}`,
    ctime: 1_710_000_000 + rpid,
    likeCount: 1,
    liked: false,
    replyCount: 0,
    isUp: false,
    isPinned: false,
    location: '',
    emotes: {},
    pictures: [],
    repliesPreview: [],
    ...overrides,
  }
}

function makePage(index: number): CommentsPageModel {
  return {
    aid: 100_000 + index,
    total: 1,
    next: 0,
    nextOffset: null,
    isEnd: true,
    pinned: null,
    items: [makeComment(index * 10 + 1)],
  }
}

describe('useCommentsStore 20-video bounded LRU cache', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
  })

  it('caps byVideo strictly at MAX_CACHED_COMMENT_VIDEOS (20) across 30 videos and evicts oldest first', () => {
    const store = useCommentsStore()
    expect(MAX_CACHED_COMMENT_VIDEOS).toBe(20)

    for (let i = 1; i <= 30; i++) {
      const id = `video-${String(i).padStart(2, '0')}`
      store.begin(id, 'hot', false)
      store.complete(id, makePage(i), false)
    }

    const keys = Object.keys(store.byVideo)
    expect(keys).toHaveLength(20)
    expect(store.lruKeys).toHaveLength(20)
    expect(store.byVideo['video-01']).toBeUndefined()
    expect(store.byVideo['video-10']).toBeUndefined()
    expect(store.byVideo['video-11']).toBeDefined()
    expect(store.byVideo['video-30']).toBeDefined()
  })

  it('preserves recently touched entries and never evicts activeVideoId', () => {
    const store = useCommentsStore()

    for (let i = 1; i <= 20; i++) {
      const id = `video-${i}`
      store.complete(id, makePage(i), false)
    }

    // Mark video-1 as active, and touch video-2 via like toggle
    store.setActiveVideo('video-1')
    expect(store.toggleLikeOptimistic('video-2', 21, true)).toBe(true)

    // Add 5 more videos -> video-3..video-7 should be evicted, NOT video-1 or video-2
    for (let i = 21; i <= 25; i++) {
      store.complete(`video-${i}`, makePage(i), false)
    }

    expect(Object.keys(store.byVideo)).toHaveLength(20)
    expect(store.byVideo['video-1']).toBeDefined()
    expect(store.byVideo['video-2']).toBeDefined()
    expect(store.byVideo['video-3']).toBeUndefined()
    expect(store.byVideo['video-7']).toBeUndefined()
    expect(store.byVideo['video-8']).toBeDefined()

    // Even if video-1 ages to oldest while active, it is protected from eviction
    for (let i = 26; i <= 45; i++) {
      store.complete(`video-${i}`, makePage(i), false)
    }
    expect(Object.keys(store.byVideo)).toHaveLength(20)
    expect(store.byVideo['video-1']).toBeDefined()
    expect(store.activeVideoId).toBe('video-1')
  })

  it('keeps lruKeys synchronized on clear(videoId) and clear() and preserves delete/restore rollback', () => {
    const store = useCommentsStore()
    const subReply = makeComment(999, { root: 11, parent: 11, message: '楼中楼回复' })
    const rootComment = makeComment(11, { replyCount: 1, repliesPreview: [subReply] })
    const secondRoot = makeComment(12, { message: '第二条评论' })

    store.complete('video-1', {
      aid: 100_001,
      total: 2,
      next: 0,
      nextOffset: null,
      isEnd: true,
      pinned: null,
      items: [rootComment, secondRoot],
    })
    store.complete('video-2', makePage(2))

    // Delete & restore sub-reply
    const subSnap = store.removeComment('video-1', 999)
    expect(subSnap).not.toBeNull()
    expect(store.byVideo['video-1']!.items[0]!.repliesPreview).toHaveLength(0)
    expect(store.byVideo['video-1']!.items[0]!.replyCount).toBe(0)

    store.restoreComment('video-1', subSnap!)
    expect(store.byVideo['video-1']!.items[0]!.repliesPreview).toHaveLength(1)
    expect(store.byVideo['video-1']!.items[0]!.replyCount).toBe(1)

    // Delete & restore root comment
    const rootSnap = store.removeComment('video-1', 11)
    expect(rootSnap).not.toBeNull()
    expect(store.byVideo['video-1']!.items.map((item) => item.rpid)).toEqual([12])
    expect(store.byVideo['video-1']!.total).toBe(1)

    store.restoreComment('video-1', rootSnap!)
    expect(store.byVideo['video-1']!.items.map((item) => item.rpid)).toEqual([11, 12])
    expect(store.byVideo['video-1']!.total).toBe(2)

    // Clear single video & clear all keep lruKeys synchronized
    store.setActiveVideo('video-1')
    store.clear('video-1')
    expect(store.byVideo['video-1']).toBeUndefined()
    expect(store.lruKeys).toEqual(['video-2'])
    expect(store.activeVideoId).toBeNull()

    store.clear()
    expect(store.byVideo).toEqual({})
    expect(store.lruKeys).toEqual([])
  })
  it('stores cached CommentModel items and nested arrays as markRaw without deep Vue Proxy wrappers', () => {
    const store = useCommentsStore()
    const subReply = makeComment(901, { root: 101, parent: 101, message: '子回复' })
    const root = makeComment(101, {
      replyCount: 1,
      repliesPreview: [subReply],
      emotes: { '[doge]': { text: '[doge]', url: '/doge.png' } },
      pictures: ['/pic.jpg'],
    })
    store.complete('video-raw', {
      aid: 100_101,
      total: 1,
      next: 0,
      nextOffset: null,
      isEnd: true,
      pinned: null,
      items: [root],
    })

    const bucket = store.byVideo['video-raw']!
    expect(isReactive(bucket)).toBe(true)
    expect(isReactive(bucket.items)).toBe(false)
    expect(isReactive(bucket.items[0])).toBe(false)
    expect(isReactive(bucket.items[0]!.repliesPreview)).toBe(false)
    expect(isReactive(bucket.items[0]!.repliesPreview[0])).toBe(false)
    expect(isReactive(bucket.items[0]!.emotes)).toBe(false)
    expect(isReactive(bucket.items[0]!.pictures)).toBe(false)

    // Optimistic like replaces comment immutably and stays markRaw
    const prevRef = bucket.items[0]
    expect(store.toggleLikeOptimistic('video-raw', 101, true)).toBe(true)
    expect(bucket.items[0]).not.toBe(prevRef)
    expect(bucket.items[0]!.liked).toBe(true)
    expect(bucket.items[0]!.likeCount).toBe(2)
    expect(isReactive(bucket.items[0])).toBe(false)
  })
})
