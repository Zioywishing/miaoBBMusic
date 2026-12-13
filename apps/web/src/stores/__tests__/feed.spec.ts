import { createPinia, setActivePinia } from 'pinia'
import { beforeEach, describe, expect, it } from 'vitest'
import { useFeedStore } from '@/stores/feed'
import type { VideoCardModel } from '@/types/app'

const makeVideo = (n: number): VideoCardModel => ({
  videoId: `v-${n}`,
  bvid: `BV1FEED00${n}`,
  title: `Video ${n}`,
  authorName: 'UP',
  durationMs: 120_000,
  plays: 1000 * n,
  coverId: `cover-${n}`,
  tone: 'blue',
})

describe('useFeedStore', () => {
  beforeEach(() => setActivePinia(createPinia()))

  it('tracks per-category buckets, dedupes appended pages, handles empty/error, and resets', () => {
    const store = useFeedStore()
    expect(store.activeCategory).toBe('rcmd')
    expect(store.current.status).toBe('idle')

    store.begin('rcmd')
    expect(store.current.status).toBe('loading')

    store.complete('rcmd', {
      category: 'rcmd',
      items: [makeVideo(1), makeVideo(2)],
      page: 1,
      freshIdx: 1,
      hasMore: true,
    })
    expect(store.current.status).toBe('ready')
    expect(store.current.items.map((v) => v.videoId)).toEqual(['v-1', 'v-2'])

    // Append dedupes v-2
    store.begin('rcmd', true)
    store.complete(
      'rcmd',
      {
        category: 'rcmd',
        items: [makeVideo(2), makeVideo(3)],
        page: 2,
        freshIdx: 2,
        hasMore: false,
      },
      true,
    )
    expect(store.current.items.map((v) => v.videoId)).toEqual(['v-1', 'v-2', 'v-3'])
    expect(store.current.hasMore).toBe(false)

    // Switch category independently
    store.setCategory('rank_anime')
    store.complete('rank_anime', { category: 'rank_anime', items: [], page: 1, freshIdx: 1, hasMore: false })
    expect(store.current.status).toBe('empty')
    expect(store.bucket('rcmd').items).toHaveLength(3)

    store.fail('rank_anime', 'NETWORK_ERROR')
    expect(store.current.status).toBe('error')
    expect(store.current.error).toBe('NETWORK_ERROR')

    store.reset('rank_anime')
    expect(store.bucket('rank_anime').status).toBe('idle')
    expect(store.bucket('rcmd').items).toHaveLength(3)

    store.reset()
    expect(store.bucket('rcmd').items).toEqual([])
  })
})
