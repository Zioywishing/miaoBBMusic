export type PlayMode = 'order' | 'single' | 'loop' | 'shuffle'

export const MAX_SAVED_QUEUE_ITEMS = 100

export interface QueueItem {
  videoId: string
  partId: string
  title: string
  authorName: string
  authorId?: string | null
  coverId?: string
  durationMs: number
}

export interface SavedQueueState {
  items: QueueItem[]
  currentIndex: number
  playMode: PlayMode
}
