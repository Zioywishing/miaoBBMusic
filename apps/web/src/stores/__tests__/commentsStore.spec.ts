import { createPinia, setActivePinia } from 'pinia'
import { beforeEach, describe, expect, it } from 'vitest'
import { useCommentsStore } from '@/stores/comments'
import type { CommentModel } from '@/types/comments'

const makeComment = (rpid: number, overrides: Partial<CommentModel> = {}): CommentModel => ({
  rpid,
  root: 0,
  parent: 0,
  memberMid: '100',
  memberName: `User ${rpid}`,
  memberAvatar: 'av',
  memberLevel: 5,
  isUp: false,
  isPinned: false,
  message: `Comment ${rpid}`,
  emotes: {},
  pictures: [],
  likeCount: 10,
  liked: false,
  replyCount: 0,
  ctime: 1_710_000_000 + rpid,
  location: null,
  repliesPreview: [],
  ...overrides,
})

describe('useCommentsStore', () => {
  beforeEach(() => setActivePinia(createPinia()))

  it('loads, paginates, toggles optimistic likes, prepends posted comments, and stores sub-replies', () => {
    const store = useCommentsStore()
    expect(store.toggleLikeOptimistic('missing', 1, true)).toBe(false)

    const pinned = makeComment(1, { isPinned: true, repliesPreview: [makeComment(11, { root: 1, parent: 1 })] })
    store.begin('v1', 'hot')
    store.complete('v1', {
      aid: 99,
      total: 3,
      next: 1,
      nextOffset: 'o1',
      isEnd: false,
      pinned,
      items: [makeComment(2)],
    })

    const state = store.ensure('v1')
    expect(state.status).toBe('ready')
    expect(state.pinned?.rpid).toBe(1)
    expect(state.items.map((c) => c.rpid)).toEqual([2])

    // Append dedupes existing rpid
    store.begin('v1', 'hot', true)
    store.complete(
      'v1',
      {
        aid: 99,
        total: 3,
        next: 2,
        nextOffset: null,
        isEnd: true,
        pinned: null,
        items: [makeComment(2), makeComment(3)],
      },
      true,
    )
    expect(state.items.map((c) => c.rpid)).toEqual([2, 3])
    expect(state.isEnd).toBe(true)

    // Sub-replies load, append, and fail
    store.beginReplies('v1', 2)
    expect(state.replies[2]!.loading).toBe(true)
    store.completeReplies('v1', 2, {
      aid: 99,
      root: null,
      items: [makeComment(21, { root: 2, parent: 2 })],
      page: 1,
      pageSize: 10,
      total: 2,
      hasMore: true,
    })
    store.completeReplies(
      'v1',
      2,
      {
        aid: 99,
        root: null,
        items: [makeComment(21, { root: 2, parent: 2 }), makeComment(22, { root: 2, parent: 2 })],
        page: 2,
        pageSize: 10,
        total: 2,
        hasMore: false,
      },
      true,
    )
    expect(state.replies[2]!.items.map((c) => c.rpid)).toEqual([21, 22])

    // Optimistic like across pinned, preview, top-level, and sub-replies
    expect(store.toggleLikeOptimistic('v1', 1, true)).toBe(true)
    expect(state.pinned?.liked).toBe(true)
    expect(state.pinned?.likeCount).toBe(11)
    expect(store.toggleLikeOptimistic('v1', 1, true)).toBe(true) // idempotent
    expect(state.pinned?.likeCount).toBe(11)
    expect(store.toggleLikeOptimistic('v1', 11, true)).toBe(true)
    expect(state.pinned?.repliesPreview[0]!.liked).toBe(true)
    expect(store.toggleLikeOptimistic('v1', 2, true)).toBe(true)
    expect(state.items[0]!.likeCount).toBe(11)
    expect(store.toggleLikeOptimistic('v1', 2, false)).toBe(true)
    expect(state.items[0]!.likeCount).toBe(10)
    expect(store.toggleLikeOptimistic('v1', 22, true)).toBe(true)
    expect(state.replies[2]!.items[1]!.liked).toBe(true)

    // Prepend posted top-level and reply comments
    store.prependPosted('v1', makeComment(99))
    expect(state.items[0]!.rpid).toBe(99)
    expect(state.total).toBe(4)

    store.prependPosted('v1', makeComment(23, { root: 2, parent: 2 }))
    expect(state.items.find((c) => c.rpid === 2)?.replyCount).toBe(1)
    expect(state.replies[2]!.items.map((c) => c.rpid)).toContain(23)

    // Reply preview caps at 3 items
    store.prependPosted('v1', makeComment(24, { root: 2, parent: 2 }))
    store.prependPosted('v1', makeComment(25, { root: 2, parent: 2 }))
    store.prependPosted('v1', makeComment(26, { root: 2, parent: 2 }))
    expect(state.items.find((c) => c.rpid === 2)?.repliesPreview).toHaveLength(3)

    // Reply to unknown root does not crash
    store.prependPosted('v1', makeComment(77, { root: 999, parent: 999 }))

    store.failReplies('v1', 2, 'REPLY_ERR')
    expect(state.replies[2]!.error).toBe('REPLY_ERR')

    // Changing sort resets list; empty page sets status 'empty'
    store.begin('v1', 'time', true)
    store.complete('v1', { aid: 99, total: 0, next: 0, nextOffset: null, isEnd: true, pinned: null, items: [] })
    expect(state.status).toBe('empty')
    // Prepending reply when pinned is null
    store.prependPosted('v1', makeComment(88, { root: 500, parent: 500 }))

    store.fail('v1', 'LOAD_ERR')
    expect(state.status).toBe('error')

    store.clear('v1')
    expect(store.byVideo['v1']).toBeUndefined()
    store.ensure('v2')
    store.clear()
    expect(store.byVideo).toEqual({})
  })
})
