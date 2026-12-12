export type PlayMode = 'order' | 'single' | 'loop' | 'shuffle'

export interface QueueItem {
  videoId: string
  partId: string
  title: string
  authorName: string
  authorId?: string | null
  coverId?: string
  durationMs: number
}
