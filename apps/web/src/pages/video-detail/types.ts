export interface VideoDetailViewModel {
  videoId: string
  title: string
  coverUrl: string
  authorName: string
  durationLabel: string
  tone: string
  description: string
  partCountLabel: string
  multipart: boolean
  parts: Array<{ partId: string; label: string; durationLabel: string }>
}

export interface FavoriteFolderOption {
  nodeId: string
  label: string
  depth: number
}
