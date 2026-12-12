import { createPinia, setActivePinia } from 'pinia'
import { beforeEach, describe, expect, it } from 'vitest'
import { useQueueStore } from '@/stores/queue'
import type { QueueItem } from '@/types/queue'

const makeItem = (n: number, part = 1): QueueItem => ({
  videoId: `video-${n}`,
  partId: `video-${n}-part-${part}`,
  title: `Track ${n}`,
  authorName: `Artist ${n}`,
  coverId: `cover-${n}`,
  durationMs: 180_000 + n * 1_000,
})

describe('useQueueStore', () => {
  beforeEach(() => setActivePinia(createPinia()))

  it('sets, enqueues, dedupes, removes, moves, and clears queue items while tracking currentIndex', () => {
    const store = useQueueStore()
    expect(store.currentItem).toBeNull()
    expect(store.hasNext).toBe(false)
    expect(store.hasPrev).toBe(false)

    store.setQueue([], 2)
    expect(store.currentIndex).toBe(-1)

    store.enqueue(makeItem(1))
    expect(store.currentIndex).toBe(0)
    expect(store.currentItem?.videoId).toBe('video-1')

    // Enqueue dedupes by videoId+partId and updates metadata
    store.enqueue({ ...makeItem(1), title: 'Track 1 Remastered' })
    expect(store.items).toHaveLength(1)
    expect(store.items[0]!.title).toBe('Track 1 Remastered')

    store.enqueueAll([makeItem(2), makeItem(3), makeItem(4)])
    expect(store.items).toHaveLength(4)
    expect(store.hasNext).toBe(true)
    expect(store.hasPrev).toBe(false)

    // setCurrentByVideo
    expect(store.setCurrentByVideo('video-3')).toBe(true)
    expect(store.currentIndex).toBe(2)
    expect(store.setCurrentByVideo('video-2', 'video-2-part-1')).toBe(true)
    expect(store.currentIndex).toBe(1)
    expect(store.setCurrentByVideo('missing')).toBe(false)

    // moveItem keeps currentIndex pointing at the same playing track
    store.moveItem(1, 3)
    expect(store.currentItem?.videoId).toBe('video-2')
    expect(store.currentIndex).toBe(3)

    store.moveItem(0, 3) // from < current, to >= current
    expect(store.currentItem?.videoId).toBe('video-2')
    expect(store.currentIndex).toBe(2)

    store.moveItem(3, 0) // from > current, to <= current
    expect(store.currentItem?.videoId).toBe('video-2')
    expect(store.currentIndex).toBe(3)

    // Out-of-bounds or no-op moves are safely ignored
    store.moveItem(-1, 1)
    store.moveItem(1, 1)
    expect(store.currentIndex).toBe(3)

    // removeAt adjusts currentIndex cleanly
    store.removeAt(-1)
    store.removeAt(0) // before current -> decrements
    expect(store.currentIndex).toBe(2)
    store.removeAt(2) // at end -> clamps
    expect(store.currentIndex).toBe(1)

    store.clear()
    expect(store.items).toEqual([])
    expect(store.currentIndex).toBe(-1)

    // Removing the only item resets currentIndex to -1
    store.setQueue([makeItem(9)], 5)
    expect(store.currentIndex).toBe(0)
    store.removeAt(0)
    expect(store.currentIndex).toBe(-1)
  })

  it('cycles playMode and navigates next/prev accurately across order, loop, single, and shuffle', () => {
    const store = useQueueStore()
    expect(store.nextItem()).toBeNull()
    expect(store.prevItem()).toBeNull()

    store.setQueue([makeItem(1), makeItem(2), makeItem(3)], 0)
    store.setAutoNext(false)
    expect(store.autoNext).toBe(false)

    // Order mode stops at ends
    expect(store.prevItem()).toBeNull()
    expect(store.nextItem()?.videoId).toBe('video-2')
    expect(store.nextItem()?.videoId).toBe('video-3')
    expect(store.nextItem()).toBeNull()
    expect(store.prevItem()?.videoId).toBe('video-2')

    // Cycle -> loop
    expect(store.cyclePlayMode()).toBe('loop')
    store.setCurrentByVideo('video-3')
    expect(store.nextItem()?.videoId).toBe('video-1')
    expect(store.prevItem()?.videoId).toBe('video-3')
    expect(store.prevItem()?.videoId).toBe('video-2')

    // Cycle -> single
    expect(store.cyclePlayMode()).toBe('single')
    expect(store.nextItem()?.videoId).toBe('video-2') // auto repeat stays on current
    expect(store.nextItem({ manual: true })?.videoId).toBe('video-3') // manual advances
    expect(store.prevItem()?.videoId).toBe('video-2')
    store.currentIndex = -1
    expect(store.nextItem()?.videoId).toBe('video-1')

    // Cycle -> shuffle
    expect(store.cyclePlayMode()).toBe('shuffle')
    const pickedNext = store.nextItem({ random: () => 0.1 })
    expect(pickedNext?.videoId).not.toBe('video-1')
    const pickedPrev = store.prevItem({ random: () => 0.9 })
    expect(pickedPrev?.videoId).not.toBe(pickedNext?.videoId)

    // Shuffle with 1 item returns that item
    store.setQueue([makeItem(7)], 0)
    expect(store.nextItem()?.videoId).toBe('video-7')
    expect(store.prevItem()?.videoId).toBe('video-7')

    // Cycle back -> order
    expect(store.cyclePlayMode()).toBe('order')
    store.setPlayMode('loop')
    expect(store.playMode).toBe('loop')
  })

  it('supports insertNext on empty queue, middle insert, dedup moves (earlier/later), and currently-playing no-op (Sprint 4)', () => {
    const store = useQueueStore()
    // Law 5 default: autoNext starts false
    expect(store.autoNext).toBe(false)

    // 1. Empty queue: inserts at 0, keeps currentIndex = -1 so hasNext is true and nextItem() returns it immediately
    store.insertNext(makeItem(1))
    expect(store.items.map((i) => i.videoId)).toEqual(['video-1'])
    expect(store.currentIndex).toBe(-1)
    expect(store.hasNext).toBe(true)

    // Repeated insertNext while currentIndex === -1 uses Play Next LIFO order at index 0
    store.insertNext(makeItem(2))
    expect(store.items.map((i) => i.videoId)).toEqual(['video-2', 'video-1'])
    expect(store.currentIndex).toBe(-1)
    expect(store.nextItem()?.videoId).toBe('video-2')
    expect(store.currentIndex).toBe(0)

    // 2. Middle insert right after currentIndex
    store.setQueue([makeItem(1), makeItem(2), makeItem(3)], 0)
    store.insertNext(makeItem(4))
    expect(store.items.map((i) => i.videoId)).toEqual(['video-1', 'video-4', 'video-2', 'video-3'])
    expect(store.currentIndex).toBe(0)
    expect(store.nextItem()?.videoId).toBe('video-4')

    // 3. Dedup moving an earlier item (existingIndex < currentIndex) keeps currentIndex on the same playing track
    store.setQueue([makeItem(1), makeItem(2), makeItem(3), makeItem(4)], 2) // playing video-3
    store.insertNext(makeItem(1))
    expect(store.items.map((i) => i.videoId)).toEqual(['video-2', 'video-3', 'video-1', 'video-4'])
    expect(store.currentIndex).toBe(1)
    expect(store.currentItem?.videoId).toBe('video-3')
    expect(store.nextItem()?.videoId).toBe('video-1')

    // 4. Dedup moving a later item (existingIndex > currentIndex) moves it right after currentIndex
    store.setQueue([makeItem(1), makeItem(2), makeItem(3), makeItem(4)], 0) // playing video-1
    store.insertNext({ ...makeItem(4), partId: '' }) // empty partId from feed tile dedups by videoId & preserves real partId
    expect(store.items.map((i) => i.videoId)).toEqual(['video-1', 'video-4', 'video-2', 'video-3'])
    expect(store.items[1]!.partId).toBe('video-4-part-1')
    expect(store.currentIndex).toBe(0)

    // 5. Currently-playing item is a positional no-op (preserves partId & order)
    store.setQueue([makeItem(1), makeItem(2), makeItem(3)], 1) // playing video-2
    store.insertNext({ ...makeItem(2), partId: '', title: 'Track 2 Updated' })
    expect(store.items.map((i) => i.videoId)).toEqual(['video-1', 'video-2', 'video-3'])
    expect(store.currentIndex).toBe(1)
    expect(store.items[1]!.partId).toBe('video-2-part-1')
    expect(store.items[1]!.title).toBe('Track 2 Updated')
  })

  it('manages Similar Radio lifecycle, deduplication, head trimming > 30, and clean stop on setQueue / clear', () => {
    const store = useQueueStore()
    store.startRadio(makeItem(1), [makeItem(2), makeItem(1), makeItem(3), makeItem(2)])
    expect(store.radioActive).toBe(true)
    expect(store.radioSeedVideoId).toBe('video-1')
    expect(store.radioSeedTitle).toBe('Track 1')
    expect(store.playMode).toBe('order')
    expect(store.autoNext).toBe(true)
    expect(store.items.map((item) => item.videoId)).toEqual(['video-1', 'video-2', 'video-3'])
    expect(store.currentIndex).toBe(0)

    const added = store.appendRadioItems([makeItem(2), makeItem(4), makeItem(5)])
    expect(added).toBe(2)
    expect(store.items.map((item) => item.videoId)).toEqual(['video-1', 'video-2', 'video-3', 'video-4', 'video-5'])

    const batchA = Array.from({ length: 10 }, (_, idx) => makeItem(100 + idx))
    const batchB = Array.from({ length: 10 }, (_, idx) => makeItem(200 + idx))
    const batchC = Array.from({ length: 10 }, (_, idx) => makeItem(300 + idx))
    store.appendRadioItems(batchA)
    store.appendRadioItems(batchB)
    store.appendRadioItems(batchC)
    store.currentIndex = 32
    const playingBefore = store.currentItem!.videoId
    store.appendRadioItems([makeItem(401), makeItem(402)])
    expect(store.currentItem!.videoId).toBe(playingBefore)
    expect(store.currentIndex).toBe(10)

    const countBeforeStop = store.items.length
    store.stopRadio()
    expect(store.radioActive).toBe(false)
    expect(store.radioSeedTitle).toBe('')
    expect(store.items).toHaveLength(countBeforeStop)

    store.startRadio(makeItem(1), [makeItem(2)])
    expect(store.radioActive).toBe(true)
    store.setQueue([makeItem(9)], 0)
    expect(store.radioActive).toBe(false)

    store.startRadio(makeItem(1), [makeItem(2)])
    store.clear()
    expect(store.radioActive).toBe(false)
    expect(store.items).toEqual([])
  })
})
