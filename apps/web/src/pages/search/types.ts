export interface SearchVideoView {
  videoId: string
  title: string
  authorName: string
  coverUrl: string
  durationLabel: string
  playCountLabel: string
  tone: string
}

export interface SearchPageViewModel {
  query: string
  status: 'idle' | 'loading' | 'ready' | 'empty' | 'error'
  videos: SearchVideoView[]
  totalLabel: string
  hasMore: boolean
  errorCode: string | null
  canRetry: boolean
}
