import { mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { defineComponent, nextTick } from 'vue'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { QUEUE_PERSIST_DEBOUNCE_MS, useQueuePersistence } from '@/composables/useQueuePersistence'
import { useAppStore } from '@/stores/app'
import { MAX_SAVED_QUEUE_ITEMS, useQueueStore } from '@/stores/queue'
import { useSettingsStore } from '@/stores/settings'
import type { QueueItem } from '@/types/queue'

function makeItem(index: number): QueueItem {
  return {
    videoId: `BV1queue${String(index).padStart(4, '0')}`,
    partId: `p${index}`,
    title: `Track ${index}`,
    authorName: `Artist ${index}`,
    durationMs: 180_000 + index * 1000,
  }
}

describe('queue reorder & opt-in persistence (Sprint 7)', () => {
  beforeEach(() => {
    vi.useFakeTimers()
    setActivePinia(createPinia())
  })

  afterEach(() => {
    vi.useRealTimers()
  })

  it('tracks currentIndex across all 3 moveItem cases without disrupting active track', () => {
    const queue = useQueueStore()
    const items = [makeItem(0), makeItem(1), makeItem(2), makeItem(3)]
    queue.setQueue(items, 1)
    const activeId = queue.currentItem!.videoId
    const rev0 = queue.revision

    // Case 1: move active item itself (1 -> 3)
    expect(queue.moveItem(1, 3)).toBe(true)
    expect(queue.items.map((item) => item.videoId)).toEqual([
      items[0]!.videoId,
      items[2]!.videoId,
      items[3]!.videoId,
      items[1]!.videoId,
    ])
    expect(queue.currentIndex).toBe(3)
    expect(queue.currentItem?.videoId).toBe(activeId)
    expect(queue.revision).toBe(rev0 + 1)

    // Case 2: move item from before active to after active (reset to active index 2)
    queue.setQueue(items, 2)
    const activeId2 = queue.currentItem!.videoId
    expect(queue.moveItem(0, 3)).toBe(true)
    expect(queue.currentIndex).toBe(1)
    expect(queue.currentItem?.videoId).toBe(activeId2)

    // Case 3: move item from after active to before active (3 -> 0)
    expect(queue.moveItem(3, 0)).toBe(true)
    expect(queue.currentIndex).toBe(2)
    expect(queue.currentItem?.videoId).toBe(activeId2)

    // Case 4: move two items strictly before active (0 -> 1 while active is 2) -> currentIndex unchanged
    expect(queue.moveItem(0, 1)).toBe(true)
    expect(queue.currentIndex).toBe(2)
    expect(queue.currentItem?.videoId).toBe(activeId2)
  })

  it('ignores invalid or no-op moveItem indices without bumping revision', () => {
    const queue = useQueueStore()
    queue.setQueue([makeItem(0), makeItem(1), makeItem(2)], 1)
    const rev = queue.revision

    expect(queue.moveItem(1, 1)).toBe(false)
    expect(queue.moveItem(-1, 1)).toBe(false)
    expect(queue.moveItem(0, 3)).toBe(false)
    expect(queue.moveItem(1.5, 2)).toBe(false)
    expect(queue.revision).toBe(rev)
    expect(queue.currentIndex).toBe(1)
  })

  it('hydrateSaved caps at 100 items, clamps index, stops radio, and does not bump revision', () => {
    const queue = useQueueStore()
    queue.startRadio(makeItem(0), [makeItem(1)])
    expect(queue.radioActive).toBe(true)
    const revBefore = queue.revision

    const many = Array.from({ length: 120 }, (_, i) => makeItem(i))
    queue.hydrateSaved({
      items: many,
      currentIndex: 999,
      playMode: 'loop',
    })

    expect(queue.items).toHaveLength(MAX_SAVED_QUEUE_ITEMS)
    expect(queue.currentIndex).toBe(MAX_SAVED_QUEUE_ITEMS - 1)
    expect(queue.playMode).toBe('loop')
    expect(queue.radioActive).toBe(false)
    expect(queue.revision).toBe(revBefore)

    const saved = queue.toSavedState()
    expect(saved.items).toHaveLength(MAX_SAVED_QUEUE_ITEMS)
    expect(saved.currentIndex).toBe(MAX_SAVED_QUEUE_ITEMS - 1)
    expect(saved.playMode).toBe('loop')
  })

  it('enforces Law 5 zero-I/O when restoreQueueOnLaunch is false and debounces saves when true', async () => {
    const pinia = createPinia()
    setActivePinia(pinia)
    const appStore = useAppStore()
    const settingsStore = useSettingsStore()
    const queueStore = useQueueStore()
    const save = vi.fn().mockResolvedValue({ savedCount: 0 })

    const Host = defineComponent({
      setup() {
        useQueuePersistence({ queue: { save } })
        return () => null
      },
    })

    const wrapper = mount(Host, { global: { plugins: [pinia] } })

    // Default: restoreQueueOnLaunch is false
    expect(settingsStore.settings.restoreQueueOnLaunch).toBe(false)
    appStore.replace('desktop', 'rev-1')
    await nextTick()

    queueStore.setQueue([makeItem(0), makeItem(1), makeItem(2)], 0)
    queueStore.moveItem(2, 0)
    await nextTick()
    vi.advanceTimersByTime(QUEUE_PERSIST_DEBOUNCE_MS * 2)
    expect(save).not.toHaveBeenCalled()

    // Enable restoreQueueOnLaunch -> saves existing queue after debounce
    settingsStore.patch({ restoreQueueOnLaunch: true })
    await nextTick()
    vi.advanceTimersByTime(QUEUE_PERSIST_DEBOUNCE_MS)
    expect(save).toHaveBeenCalledTimes(1)
    expect(save.mock.calls[0]![0].items.map((i: QueueItem) => i.videoId)).toEqual([
      makeItem(2).videoId,
      makeItem(0).videoId,
      makeItem(1).videoId,
    ])

    // Rapid reorder bursts collapse into a single trailing debounced save
    save.mockClear()
    queueStore.moveItem(0, 2)
    await nextTick()
    vi.advanceTimersByTime(200)
    queueStore.moveItem(2, 1)
    await nextTick()
    vi.advanceTimersByTime(200)
    expect(save).not.toHaveBeenCalled()
    vi.advanceTimersByTime(300)
    expect(save).toHaveBeenCalledTimes(1)

    // Turning restoreQueueOnLaunch OFF cancels any pending debounced write
    save.mockClear()
    queueStore.moveItem(0, 1)
    await nextTick()
    vi.advanceTimersByTime(200)
    settingsStore.patch({ restoreQueueOnLaunch: false })
    await nextTick()
    vi.advanceTimersByTime(QUEUE_PERSIST_DEBOUNCE_MS * 2)
    expect(save).not.toHaveBeenCalled()

    wrapper.unmount()
  })

  it('does not echo-write immediately after cold-start hydrateSaved', async () => {
    const pinia = createPinia()
    setActivePinia(pinia)
    const appStore = useAppStore()
    const settingsStore = useSettingsStore()
    const queueStore = useQueueStore()
    const save = vi.fn().mockResolvedValue({ savedCount: 2 })

    const Host = defineComponent({
      setup() {
        useQueuePersistence({ queue: { save } })
        return () => null
      },
    })

    const wrapper = mount(Host, { global: { plugins: [pinia] } })

    settingsStore.patch({ restoreQueueOnLaunch: true })
    queueStore.hydrateSaved({ items: [makeItem(0), makeItem(1)], currentIndex: 1, playMode: 'order' })
    appStore.replace('desktop', 'rev-1')
    await nextTick()
    vi.advanceTimersByTime(QUEUE_PERSIST_DEBOUNCE_MS * 2)

    expect(save).not.toHaveBeenCalled()
    wrapper.unmount()
  })
})
