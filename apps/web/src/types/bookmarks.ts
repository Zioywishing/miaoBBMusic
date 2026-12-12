export interface PracticeBookmark {
  id: string
  videoId: string
  partId: string | null
  label: string
  startMs: number
  endMs: number
  createdAt: number
}

export interface PracticeBookmarkSaveInput {
  videoId: string
  partId?: string
  label?: string
  startMs: number
  endMs: number
}
