export interface SubtitleTrack {
  id: string
  lan: string
  lanDoc: string
  isAi: boolean
  subtitleUrl: string
}

export interface SubtitleTracksModel {
  cid: number
  needLogin: boolean
  tracks: SubtitleTrack[]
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
