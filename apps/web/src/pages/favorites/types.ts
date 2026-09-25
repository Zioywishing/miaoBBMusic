export interface FavoriteNodeView {
  nodeId: string
  label: string
  nodes: FavoriteNodeView[]
  videoIds: string[]
}

export interface FavoriteVideoView {
  videoId: string
  title: string
  authorName: string
  coverUrl: string
  durationLabel: string
}
