import { defineStore } from 'pinia'
import type { SubtitleCue, SubtitleTrack } from '@/types/subtitles'

export type SubtitleLoadStatus = 'idle' | 'loading' | 'ready' | 'empty' | 'error'

export interface SubtitleLoopRange {
  startMs: number
  endMs: number
}

export interface SubtitleLoopRequest {
  startMs: number
  endMs: number
  clear?: boolean
  seq: number
}

/** O(log N) binary search for the active cue at positionMs, handling overlapping cues cleanly. */
export function findActiveCueIndex(cues: readonly SubtitleCue[], positionMs: number): number {
  const len = cues.length
  if (len === 0 || !Number.isFinite(positionMs)) return -1
  if (positionMs < cues[0]!.fromMs) return -1

  let lo = 0
  let hi = len - 1
  let candidate = -1
  while (lo <= hi) {
    const mid = (lo + hi) >>> 1
    if (cues[mid]!.fromMs <= positionMs) {
      candidate = mid
      lo = mid + 1
    } else {
      hi = mid - 1
    }
  }
  if (candidate < 0) return -1

  for (let i = candidate; i >= 0; i--) {
    const cue = cues[i]!
    if (positionMs >= cue.fromMs && positionMs < cue.toMs) return i
    if (candidate - i > 6 && cue.toMs < positionMs) break
  }
  return -1
}

/** Auto-select subtitle track by preference: exact preferredLan -> manual Chinese -> AI Chinese -> first track. */
export function pickPreferredTrack(
  tracks: readonly SubtitleTrack[],
  preferredLan = 'zh-CN',
): SubtitleTrack | null {
  if (!tracks.length) return null
  const normalizedPref = preferredLan.trim().toLowerCase()
  if (normalizedPref) {
    const exact = tracks.find((track) => track.lan.toLowerCase() === normalizedPref)
    if (exact) return exact
  }
  const manualZh = tracks.find((track) => !track.isAi && /^zh/i.test(track.lan))
  if (manualZh) return manualZh
  const aiZh = tracks.find((track) => track.isAi && /zh/i.test(track.lan))
  if (aiZh) return aiZh
  return tracks[0] ?? null
}

const MAX_CACHED_TRACKS = 32

export const useSubtitlesStore = defineStore('subtitles', {
  state: (): {
    cid: string
    status: SubtitleLoadStatus
    needLogin: boolean
    tracks: SubtitleTrack[]
    activeTrackId: string | null
    cuesStatus: SubtitleLoadStatus
    cues: SubtitleCue[]
    cuesCache: Record<string, SubtitleCue[]>
    error: string | null
    enabled: boolean
    preferredLan: string
    activeLoopRange: SubtitleLoopRange | null
    pendingLoopRequest: SubtitleLoopRequest | null
    loopRequestSeq: number
  } => ({
    cid: '',
    status: 'idle',
    needLogin: false,
    tracks: [],
    activeTrackId: null,
    cuesStatus: 'idle',
    cues: [],
    cuesCache: {},
    error: null,
    enabled: true,
    preferredLan: 'zh-CN',
    activeLoopRange: null,
    pendingLoopRequest: null,
    loopRequestSeq: 0,
  }),
  getters: {
    hasTracks: (state): boolean => state.tracks.length > 0,
    activeTrack: (state): SubtitleTrack | null =>
      state.activeTrackId ? (state.tracks.find((track) => track.id === state.activeTrackId) ?? null) : null,
    activeCueIndexAt: (state) => (positionMs: number): number => {
      if (!state.enabled || !state.activeTrackId) return -1
      return findActiveCueIndex(state.cues, positionMs)
    },
    activeCueAt: (state) => (positionMs: number): SubtitleCue | null => {
      if (!state.enabled || !state.activeTrackId) return null
      const index = findActiveCueIndex(state.cues, positionMs)
      return index >= 0 ? (state.cues[index] ?? null) : null
    },
  },
  actions: {
    setPreference(enabled: boolean, preferredLan?: string) {
      this.enabled = enabled
      if (typeof preferredLan === 'string' && preferredLan.trim()) {
        this.preferredLan = preferredLan.trim()
      }
      if (!enabled) {
        this.activeTrackId = null
        this.cues = []
        this.cuesStatus = 'idle'
      }
    },
    beginTracks(cid: string) {
      this.cid = cid
      this.status = 'loading'
      this.needLogin = false
      this.tracks = []
      this.activeTrackId = null
      this.cues = []
      this.cuesStatus = 'idle'
      this.error = null
    },
    setTracks(cid: string, tracks: SubtitleTrack[], needLogin: boolean): SubtitleTrack | null {
      this.cid = cid
      this.tracks = [...tracks]
      this.needLogin = needLogin
      this.error = null
      this.status = tracks.length > 0 ? 'ready' : 'empty'
      if (tracks.length === 0 || !this.enabled) {
        this.activeTrackId = null
        this.cues = []
        this.cuesStatus = 'idle'
        return null
      }
      const chosen = pickPreferredTrack(tracks, this.preferredLan)
      this.activeTrackId = chosen?.id ?? null
      if (chosen && this.cuesCache[chosen.subtitleUrl]) {
        this.cues = [...this.cuesCache[chosen.subtitleUrl]!]
        this.cuesStatus = this.cues.length > 0 ? 'ready' : 'empty'
      } else {
        this.cues = []
        this.cuesStatus = 'idle'
      }
      return chosen
    },
    failTracks(error: string) {
      this.status = 'error'
      this.error = error
    },
    selectTrack(trackId: string | null): SubtitleTrack | null {
      if (!trackId) {
        this.activeTrackId = null
        this.cues = []
        this.cuesStatus = 'idle'
        return null
      }
      const track = this.tracks.find((item) => item.id === trackId) ?? null
      if (!track) return null
      this.enabled = true
      this.activeTrackId = track.id
      this.preferredLan = track.lan
      if (this.cuesCache[track.subtitleUrl]) {
        this.cues = [...this.cuesCache[track.subtitleUrl]!]
        this.cuesStatus = this.cues.length > 0 ? 'ready' : 'empty'
      } else {
        this.cues = []
        this.cuesStatus = 'idle'
      }
      return track
    },
    beginCues() {
      this.cuesStatus = 'loading'
      this.error = null
    },
    setCues(url: string, cues: SubtitleCue[]) {
      const normalized = [...cues]
      delete this.cuesCache[url]
      this.cuesCache[url] = normalized
      const keys = Object.keys(this.cuesCache)
      if (keys.length > MAX_CACHED_TRACKS && keys[0]) {
        delete this.cuesCache[keys[0]]
      }
      const active = this.tracks.find((track) => track.id === this.activeTrackId)
      if (!active || active.subtitleUrl === url) {
        this.cues = normalized
        this.cuesStatus = normalized.length > 0 ? 'ready' : 'empty'
      }
      this.error = null
    },
    failCues(error: string) {
      this.cuesStatus = 'error'
      this.error = error
    },
    requestLoopRange(range: SubtitleLoopRange | null) {
      this.loopRequestSeq += 1
      if (!range) {
        this.activeLoopRange = null
        this.pendingLoopRequest = { startMs: 0, endMs: 0, clear: true, seq: this.loopRequestSeq }
        return
      }
      const startMs = Math.max(0, Math.round(range.startMs))
      const endMs = Math.max(startMs + 600, Math.round(range.endMs))
      this.activeLoopRange = { startMs, endMs }
      this.pendingLoopRequest = { startMs, endMs, clear: false, seq: this.loopRequestSeq }
    },
    setActiveLoopRange(range: SubtitleLoopRange | null) {
      this.activeLoopRange = range ? { startMs: range.startMs, endMs: range.endMs } : null
    },
    clearPendingLoopRequest() {
      this.pendingLoopRequest = null
    },
    reset() {
      this.cid = ''
      this.status = 'idle'
      this.needLogin = false
      this.tracks = []
      this.activeTrackId = null
      this.cuesStatus = 'idle'
      this.cues = []
      this.error = null
      this.activeLoopRange = null
      this.pendingLoopRequest = null
    },
  },
})
