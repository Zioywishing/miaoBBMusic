import { defineStore } from 'pinia'
import type { PlayMode, QueueItem } from '@/types/queue'

const PLAY_MODE_ORDER: readonly PlayMode[] = ['order', 'loop', 'single', 'shuffle']

function itemKey(item: Pick<QueueItem, 'videoId' | 'partId'>): string {
  return `${item.videoId}::${item.partId}`
}

function isSameQueueItem(
  a: Pick<QueueItem, 'videoId' | 'partId'>,
  b: Pick<QueueItem, 'videoId' | 'partId'>,
): boolean {
  if (a.videoId !== b.videoId) return false
  if (a.partId && b.partId) return a.partId === b.partId
  return true
}

function pickShuffleIndex(length: number, currentIndex: number, random: () => number): number {
  if (length <= 1) return 0
  const candidate = Math.floor(Math.max(0, Math.min(0.999999, random())) * (length - 1))
  return candidate >= currentIndex ? candidate + 1 : candidate
}

export const useQueueStore = defineStore('queue', {
  state: (): {
    items: QueueItem[]
    currentIndex: number
    playMode: PlayMode
    autoNext: boolean
  } => ({
    items: [],
    currentIndex: -1,
    playMode: 'order',
    autoNext: false,
  }),
  getters: {
    currentItem: (state): QueueItem | null =>
      state.currentIndex >= 0 && state.currentIndex < state.items.length
        ? state.items[state.currentIndex]!
        : null,
    hasNext: (state): boolean =>
      state.items.length > 0 && (state.playMode !== 'order' || state.currentIndex < state.items.length - 1),
    hasPrev: (state): boolean =>
      state.items.length > 0 && (state.playMode !== 'order' || state.currentIndex > 0),
  },
  actions: {
    setQueue(items: QueueItem[], startIndex = 0) {
      this.items = items.map((item) => ({ ...item }))
      if (!this.items.length) {
        this.currentIndex = -1
        return
      }
      this.currentIndex = Math.max(0, Math.min(startIndex, this.items.length - 1))
    },
    enqueue(item: QueueItem) {
      const key = itemKey(item)
      const existingIndex = this.items.findIndex((entry) => itemKey(entry) === key)
      if (existingIndex >= 0) {
        this.items[existingIndex] = { ...item }
      } else {
        this.items.push({ ...item })
      }
      if (this.currentIndex === -1) {
        this.currentIndex = 0
      }
    },
    enqueueAll(items: QueueItem[]) {
      for (const item of items) {
        this.enqueue(item)
      }
    },
    insertNext(item: QueueItem) {
      const nextItem: QueueItem = { ...item }
      if (!this.items.length) {
        this.items.push(nextItem)
        // Keep currentIndex = -1 so hasNext === true and nextItem() returns this item immediately
        return
      }
      const existingIndex = this.items.findIndex((entry) => isSameQueueItem(entry, nextItem))
      if (existingIndex >= 0) {
        if (existingIndex === this.currentIndex) {
          const current = this.items[existingIndex]!
          this.items[existingIndex] = {
            ...current,
            ...nextItem,
            partId: nextItem.partId || current.partId,
          }
          return
        }
        const [existing] = this.items.splice(existingIndex, 1)
        if (!nextItem.partId && existing?.partId) {
          nextItem.partId = existing.partId
        }
        if (existingIndex < this.currentIndex) {
          this.currentIndex -= 1
        }
      }
      const insertIndex = Math.max(0, Math.min(this.currentIndex + 1, this.items.length))
      this.items.splice(insertIndex, 0, nextItem)
    },
    removeAt(index: number) {
      if (index < 0 || index >= this.items.length) return
      this.items.splice(index, 1)
      if (!this.items.length) {
        this.currentIndex = -1
      } else if (index < this.currentIndex) {
        this.currentIndex -= 1
      } else if (this.currentIndex >= this.items.length) {
        this.currentIndex = this.items.length - 1
      }
    },
    moveItem(fromIndex: number, toIndex: number) {
      const len = this.items.length
      if (fromIndex < 0 || fromIndex >= len || toIndex < 0 || toIndex >= len || fromIndex === toIndex) return
      const [moved] = this.items.splice(fromIndex, 1)
      this.items.splice(toIndex, 0, moved!)
      if (this.currentIndex === fromIndex) {
        this.currentIndex = toIndex
      } else if (fromIndex < this.currentIndex && toIndex >= this.currentIndex) {
        this.currentIndex -= 1
      } else if (fromIndex > this.currentIndex && toIndex <= this.currentIndex) {
        this.currentIndex += 1
      }
    },
    clear() {
      this.items = []
      this.currentIndex = -1
    },
    setCurrentByVideo(videoId: string, partId?: string): boolean {
      const index = this.items.findIndex((item) =>
        partId !== undefined ? item.videoId === videoId && item.partId === partId : item.videoId === videoId,
      )
      if (index < 0) return false
      this.currentIndex = index
      return true
    },
    setPlayMode(mode: PlayMode) {
      this.playMode = mode
    },
    setAutoNext(enabled: boolean) {
      this.autoNext = enabled
    },
    cyclePlayMode(): PlayMode {
      const nextIndex = (PLAY_MODE_ORDER.indexOf(this.playMode) + 1) % PLAY_MODE_ORDER.length
      this.playMode = PLAY_MODE_ORDER[nextIndex]!
      return this.playMode
    },
    nextItem(options: { manual?: boolean; random?: () => number } = {}): QueueItem | null {
      const len = this.items.length
      if (!len) return null
      if (this.playMode === 'single' && !options.manual) {
        const index = this.currentIndex >= 0 ? this.currentIndex : 0
        this.currentIndex = index
        return this.items[index]!
      }
      if (this.playMode === 'shuffle') {
        this.currentIndex = pickShuffleIndex(len, this.currentIndex, options.random ?? Math.random)
        return this.items[this.currentIndex]!
      }
      if (this.playMode === 'loop' || this.playMode === 'single') {
        this.currentIndex = (this.currentIndex + 1) % len
        return this.items[this.currentIndex]!
      }
      if (this.currentIndex + 1 >= len) return null
      this.currentIndex += 1
      return this.items[this.currentIndex]!
    },
    prevItem(options: { random?: () => number } = {}): QueueItem | null {
      const len = this.items.length
      if (!len) return null
      if (this.playMode === 'shuffle') {
        this.currentIndex = pickShuffleIndex(len, this.currentIndex, options.random ?? Math.random)
        return this.items[this.currentIndex]!
      }
      if (this.playMode === 'loop' || this.playMode === 'single') {
        this.currentIndex = this.currentIndex <= 0 ? len - 1 : this.currentIndex - 1
        return this.items[this.currentIndex]!
      }
      if (this.currentIndex <= 0) return null
      this.currentIndex -= 1
      return this.items[this.currentIndex]!
    },
  },
})
