import { defineStore } from 'pinia'
import { MAX_SAVED_QUEUE_ITEMS, type PlayMode, type QueueItem, type SavedQueueState } from '@/types/queue'

export { MAX_SAVED_QUEUE_ITEMS }
export type { SavedQueueState }

const PLAY_MODE_ORDER: readonly PlayMode[] = ['order', 'loop', 'single', 'shuffle']
const VALID_PLAY_MODES = new Set<PlayMode>(PLAY_MODE_ORDER)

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

function normalizePlayMode(mode: unknown): PlayMode {
  return typeof mode === 'string' && VALID_PLAY_MODES.has(mode as PlayMode)
    ? (mode as PlayMode)
    : 'order'
}

export const useQueueStore = defineStore('queue', {
  state: (): {
    items: QueueItem[]
    currentIndex: number
    playMode: PlayMode
    autoNext: boolean
    revision: number
  } => ({
    items: [],
    currentIndex: -1,
    playMode: 'order',
    autoNext: false,
    revision: 0,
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
    hydrateSaved(
      savedOrItems: SavedQueueState | QueueItem[],
      currentIndexArg?: number,
      playModeArg?: PlayMode,
    ) {
      const rawItems = Array.isArray(savedOrItems) ? savedOrItems : savedOrItems.items
      const rawIndex = Array.isArray(savedOrItems)
        ? (currentIndexArg ?? -1)
        : savedOrItems.currentIndex
      const rawMode = Array.isArray(savedOrItems) ? playModeArg : savedOrItems.playMode

      const sanitized = (rawItems ?? [])
        .filter((item) => Boolean(item && typeof item.videoId === 'string' && item.videoId.trim()))
        .slice(0, MAX_SAVED_QUEUE_ITEMS)
        .map((item) => ({
          videoId: item.videoId.trim(),
          partId: typeof item.partId === 'string' ? item.partId : '',
          title: typeof item.title === 'string' ? item.title : item.videoId.trim(),
          authorName: typeof item.authorName === 'string' ? item.authorName : '',
          authorId: item.authorId ?? null,
          coverId: item.coverId,
          durationMs:
            typeof item.durationMs === 'number' && Number.isFinite(item.durationMs)
              ? Math.max(0, Math.floor(item.durationMs))
              : 0,
        }))

      this.items = sanitized
      if (!sanitized.length) {
        this.currentIndex = -1
      } else {
        const parsedIndex = Number.isInteger(rawIndex) ? rawIndex : -1
        this.currentIndex = Math.max(-1, Math.min(parsedIndex, sanitized.length - 1))
      }
      if (rawMode !== undefined) {
        this.playMode = normalizePlayMode(rawMode)
      }
      // Intentionally does NOT bump revision to avoid echo-writing hydrated state back to SQLite.
    },
    toSavedState(): SavedQueueState {
      const items = this.items.slice(0, MAX_SAVED_QUEUE_ITEMS).map((item) => ({ ...item }))
      const currentIndex = items.length
        ? Math.max(-1, Math.min(this.currentIndex, items.length - 1))
        : -1
      return {
        items,
        currentIndex,
        playMode: this.playMode,
      }
    },
    setQueue(items: QueueItem[], startIndex = 0) {
      this.items = items.map((item) => ({ ...item }))
      if (!this.items.length) {
        this.currentIndex = -1
        this.revision += 1
        return
      }
      this.currentIndex = Math.max(0, Math.min(startIndex, this.items.length - 1))
      this.revision += 1
    },
    replaceQueue(items: QueueItem[], startIndex = 0) {
      this.setQueue(items, startIndex)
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
      this.revision += 1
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
        this.revision += 1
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
          this.revision += 1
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
      this.revision += 1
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
      this.revision += 1
    },
    moveItem(fromIndex: number, toIndex: number): boolean {
      const len = this.items.length
      if (
        !Number.isInteger(fromIndex) ||
        !Number.isInteger(toIndex) ||
        fromIndex === toIndex ||
        fromIndex < 0 ||
        toIndex < 0 ||
        fromIndex >= len ||
        toIndex >= len
      ) {
        return false
      }
      const [moved] = this.items.splice(fromIndex, 1)
      if (!moved) return false
      this.items.splice(toIndex, 0, moved)
      if (this.currentIndex === fromIndex) {
        this.currentIndex = toIndex
      } else if (fromIndex < this.currentIndex && toIndex >= this.currentIndex) {
        this.currentIndex -= 1
      } else if (fromIndex > this.currentIndex && toIndex <= this.currentIndex) {
        this.currentIndex += 1
      }
      this.revision += 1
      return true
    },
    clear() {
      this.items = []
      this.currentIndex = -1
      this.revision += 1
    },
    setCurrentIndex(index: number) {
      if (!Number.isInteger(index) || index < -1 || index >= this.items.length) return
      if (this.currentIndex === index) return
      this.currentIndex = index
      this.revision += 1
    },
    setCurrentByVideo(videoId: string, partId?: string): boolean {
      const index = this.items.findIndex((item) =>
        partId !== undefined ? item.videoId === videoId && item.partId === partId : item.videoId === videoId,
      )
      if (index < 0) return false
      if (this.currentIndex !== index) {
        this.currentIndex = index
        this.revision += 1
      }
      return true
    },
    setPlayMode(mode: PlayMode) {
      const normalized = normalizePlayMode(mode)
      if (this.playMode === normalized) return
      this.playMode = normalized
      this.revision += 1
    },
    setAutoNext(enabled: boolean) {
      this.autoNext = enabled
    },
    cyclePlayMode(): PlayMode {
      const nextIndex = (PLAY_MODE_ORDER.indexOf(this.playMode) + 1) % PLAY_MODE_ORDER.length
      this.playMode = PLAY_MODE_ORDER[nextIndex]!
      this.revision += 1
      return this.playMode
    },
    nextItem(options: { manual?: boolean; random?: () => number } = {}): QueueItem | null {
      const len = this.items.length
      if (!len) return null
      const prev = this.currentIndex
      if (this.playMode === 'single' && !options.manual) {
        const index = this.currentIndex >= 0 ? this.currentIndex : 0
        this.currentIndex = index
        if (this.currentIndex !== prev) this.revision += 1
        return this.items[index]!
      }
      if (this.playMode === 'shuffle') {
        this.currentIndex = pickShuffleIndex(len, this.currentIndex, options.random ?? Math.random)
        if (this.currentIndex !== prev) this.revision += 1
        return this.items[this.currentIndex]!
      }
      if (this.playMode === 'loop' || this.playMode === 'single') {
        this.currentIndex = (this.currentIndex + 1) % len
        if (this.currentIndex !== prev) this.revision += 1
        return this.items[this.currentIndex]!
      }
      if (this.currentIndex + 1 >= len) return null
      this.currentIndex += 1
      this.revision += 1
      return this.items[this.currentIndex]!
    },
    prevItem(options: { random?: () => number } = {}): QueueItem | null {
      const len = this.items.length
      if (!len) return null
      const prev = this.currentIndex
      if (this.playMode === 'shuffle') {
        this.currentIndex = pickShuffleIndex(len, this.currentIndex, options.random ?? Math.random)
        if (this.currentIndex !== prev) this.revision += 1
        return this.items[this.currentIndex]!
      }
      if (this.playMode === 'loop' || this.playMode === 'single') {
        this.currentIndex = this.currentIndex <= 0 ? len - 1 : this.currentIndex - 1
        if (this.currentIndex !== prev) this.revision += 1
        return this.items[this.currentIndex]!
      }
      if (this.currentIndex <= 0) return null
      this.currentIndex -= 1
      this.revision += 1
      return this.items[this.currentIndex]!
    },
  },
})
