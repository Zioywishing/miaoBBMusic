import { createPinia, setActivePinia } from 'pinia'
import { beforeEach, describe, expect, it } from 'vitest'
import { useHistoryStore } from '@/stores/history'
import type { WatchHistoryItem } from '@/types/history'

const makeEntry = (videoId: string, positionMs: number, partId: string | null = 'p1'): WatchHistoryItem => ({
  videoId,
  partId,
  title: `Title ${videoId}`,
  authorName: 'Author',
  authorId: '10001',
  coverId: `cover-${videoId}`,
  durationMs: 200_000,
  positionMs,
  watchedAt: 1_710_000_000,
})

describe('useHistoryStore', () => {
  beforeEach(() => setActivePinia(createPinia()))

  it('manages watch history, progress lookup, search history, and hot search', () => {
    const store = useHistoryStore()
    expect(store.loaded).toBe(false)
    expect(store.getProgress('v1')).toBeNull()

    store.setWatchHistory([makeEntry('v1', 32_000, 'v1-p2'), makeEntry('v2', 12_000, 'v2-p1')])
    expect(store.loaded).toBe(true)
    expect(store.getProgress('v1')).toEqual({ positionMs: 32_000, partId: 'v1-p2' })

    // Upsert moves existing item to front and preserves existing cover/author when omitted
    store.upsertWatchHistory({ ...makeEntry('v2', 65_000, 'v2-p3'), coverId: '', authorId: null })
    expect(store.watchHistory[0]!.videoId).toBe('v2')
    expect(store.watchHistory[0]!.coverId).toBe('cover-v2')
    expect(store.watchHistory[0]!.authorId).toBe('10001')
    expect(store.getProgress('v2')).toEqual({ positionMs: 65_000, partId: 'v2-p3' })

    store.removeWatchHistory('v1')
    expect(store.watchHistory.map((item) => item.videoId)).toEqual(['v2'])

    store.clearWatchHistory()
    expect(store.watchHistory).toEqual([])

    // Search history
    store.setSearchHistory(['晴天', '夜曲'])
    store.addSearchHistory('   ')
    expect(store.searchHistory).toEqual(['晴天', '夜曲'])
    store.addSearchHistory('夜曲')
    expect(store.searchHistory).toEqual(['夜曲', '晴天'])
    store.removeSearchHistory('晴天')
    expect(store.searchHistory).toEqual(['夜曲'])
    store.clearSearchHistory()
    expect(store.searchHistory).toEqual([])

    // Hot search
    store.setHotSearch([{ keyword: 'Live', showName: 'Live 现场', iconId: null, position: 1 }])
    expect(store.hotSearch).toHaveLength(1)
  })

  it('clears one-shot cloud resume hints when local watch history is upserted, removed, or cleared', () => {
    const store = useHistoryStore()
    store.setCloudResumeHint('v1', { partId: 'v1-p1', positionMs: 92_000 })
    expect(store.getProgress('v1')).toEqual({ positionMs: 92_000, partId: 'v1-p1' })

    // Fresh local playback progress supersedes stale cloud hint immediately
    store.upsertWatchHistory(makeEntry('v1', 15_000, 'v1-p2'))
    expect(store.cloudResumeHints['v1']).toBeUndefined()
    expect(store.getProgress('v1')).toEqual({ positionMs: 15_000, partId: 'v1-p2' })

    // removeWatchHistory clears any hint for that video
    store.setCloudResumeHint('v2', { partId: 'v2-p1', positionMs: 45_000 })
    store.removeWatchHistory('v2')
    expect(store.cloudResumeHints['v2']).toBeUndefined()
    expect(store.getProgress('v2')).toBeNull()

    // clearWatchHistory clears all cloud resume hints
    store.setCloudResumeHint('v3', { partId: null, positionMs: 60_000 })
    store.clearWatchHistory()
    expect(store.cloudResumeHints).toEqual({})
  })
})
