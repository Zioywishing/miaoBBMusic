export interface SubtitleTrack {
  id: string
  lan: string
  lanDoc: string
  isAi: boolean
  subtitleUrl: string
  isLocal?: boolean
}

export interface VideoChapter {
  title: string
  fromMs: number
  toMs: number
}

export interface VideoChaptersModel {
  cid: number
  chapters: VideoChapter[]
}

export interface SubtitleTracksModel {
  cid: number
  needLogin: boolean
  tracks: SubtitleTrack[]
  chapters?: VideoChapter[]
}

export interface SubtitleCue {
  index: number
  fromMs: number
  toMs: number
  text: string
}

export interface SubtitleFetchModel {
  url: string
  cues: SubtitleCue[]
}

export type LocalLyricsFormat = 'lrc' | 'srt'

export interface LocalLyricsEntry {
  scopeKey: string
  videoId: string
  partId: string | null
  label: string
  format: LocalLyricsFormat
  cues: SubtitleCue[]
  secondaryCues: SubtitleCue[]
  updatedAt: number
}

export interface LocalLyricsSaveInput {
  videoId: string
  partId?: string
  label: string
  format: LocalLyricsFormat
  cues: SubtitleCue[]
  secondaryCues?: SubtitleCue[]
}
