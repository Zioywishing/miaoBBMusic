export interface PlayerSessionView {
  sessionId: string
  videoId: string
  partId: string
  title: string
  authorName: string
  durationMs: number
  positionMs: number
  playing: boolean
  quality: number
  positionLabel: string
  durationLabel: string
  qualityLabel: string
  nextQuality: number
}
