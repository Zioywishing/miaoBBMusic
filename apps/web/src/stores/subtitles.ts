import { defineStore } from 'pinia'
import type { SubtitleCue, SubtitleTrack } from '@/types/subtitles'

export type SubtitleLoadStatus = 'idle' | 'loading' | 'ready' | 'empty' | 'error'

export const SUBTITLE_OFFSET_MIN_MS = -5_000
export const SUBTITLE_OFFSET_MAX_MS = 5_000
export const SUBTITLE_OFFSET_STEP_MS = 500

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

/** O(log N) pairing helper matching a primary cue to its overlapping secondary track line. */
export function findPairedCueText(
  secondaryCues: readonly SubtitleCue[],
  primaryCue: Pick<SubtitleCue, 'fromMs' | 'toMs'>,
): string {
  if (!secondaryCues.length) return ''
  const mid = Math.floor((primaryCue.fromMs + primaryCue.toMs) / 2)
  const midIdx = findActiveCueIndex(secondaryCues, mid)
  if (midIdx >= 0) return secondaryCues[midIdx]?.text ?? ''
  const startProbe = primaryCue.fromMs + Math.min(150, Math.max(0, Math.floor((primaryCue.toMs - primaryCue.fromMs) / 4)))
  const startIdx = findActiveCueIndex(secondaryCues, startProbe)
  return startIdx >= 0 ? (secondaryCues[startIdx]?.text ?? '') : ''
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

function cacheCuesEntry(cache: Record<string, SubtitleCue[]>, url: string, cues: SubtitleCue[]): SubtitleCue[] {
  const normalized = [...cues]
  delete cache[url]
  cache[url] = normalized
  const keys = Object.keys(cache)
  if (keys.length > MAX_CACHED_TRACKS && keys[0]) {
    delete cache[keys[0]]
  }
  return normalized
}

export const useSubtitlesStore = defineStore('subtitles', {
  state: (): {
    cid: string
    status: SubtitleLoadStatus
    needLogin: boolean
    tracks: SubtitleTrack[]
    activeTrackId: string | null
    cuesStatus: SubtitleLoadStatus
    cues: SubtitleCue[]
    secondaryTrackId: string | null
    secondaryCuesStatus: SubtitleLoadStatus
    secondaryCues: SubtitleCue[]
    offsetMs: number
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
    secondaryTrackId: null,
    secondaryCuesStatus: 'idle',
    secondaryCues: [],
    offsetMs: 0,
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
    secondaryTrack: (state): SubtitleTrack | null =>
      state.secondaryTrackId
        ? (state.tracks.find((track) => track.id === state.secondaryTrackId) ?? null)
        : null,
    activeCueIndexAt: (state) => (positionMs: number): number => {
      if (!state.enabled || !state.activeTrackId) return -1
      return findActiveCueIndex(state.cues, positionMs - state.offsetMs)
    },
    activeCueAt: (state) => (positionMs: number): SubtitleCue | null => {
      if (!state.enabled || !state.activeTrackId) return null
      const index = findActiveCueIndex(state.cues, positionMs - state.offsetMs)
      return index >= 0 ? (state.cues[index] ?? null) : null
    },
    activeSecondaryCueAt: (state) => (positionMs: number): SubtitleCue | null => {
      if (!state.enabled || !state.activeTrackId || !state.secondaryTrackId) return null
      const index = findActiveCueIndex(state.secondaryCues, positionMs - state.offsetMs)
      return index >= 0 ? (state.secondaryCues[index] ?? null) : null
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
        this.secondaryTrackId = null
        this.secondaryCues = []
        this.secondaryCuesStatus = 'idle'
        this.offsetMs = 0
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
      this.secondaryTrackId = null
      this.secondaryCues = []
      this.secondaryCuesStatus = 'idle'
      this.offsetMs = 0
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
        this.secondaryTrackId = null
        this.secondaryCues = []
        this.secondaryCuesStatus = 'idle'
        return null
      }
      const chosen = pickPreferredTrack(tracks, this.preferredLan)
      this.activeTrackId = chosen?.id ?? null
      if (
        this.secondaryTrackId &&
        (this.secondaryTrackId === this.activeTrackId ||
          !tracks.some((item) => item.id === this.secondaryTrackId))
      ) {
        this.secondaryTrackId = null
        this.secondaryCues = []
        this.secondaryCuesStatus = 'idle'
      }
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
        this.secondaryTrackId = null
        this.secondaryCues = []
        this.secondaryCuesStatus = 'idle'
        return null
      }
      const track = this.tracks.find((item) => item.id === trackId) ?? null
      if (!track) return null
      this.enabled = true
      this.activeTrackId = track.id
      this.preferredLan = track.lan
      if (this.secondaryTrackId === track.id) {
        this.secondaryTrackId = null
        this.secondaryCues = []
        this.secondaryCuesStatus = 'idle'
      }
      if (this.cuesCache[track.subtitleUrl]) {
        this.cues = [...this.cuesCache[track.subtitleUrl]!]
        this.cuesStatus = this.cues.length > 0 ? 'ready' : 'empty'
      } else {
        this.cues = []
        this.cuesStatus = 'idle'
      }
      return track
    },
    selectSecondaryTrack(trackId: string | null): SubtitleTrack | null {
      if (!trackId || trackId === this.activeTrackId) {
        this.secondaryTrackId = null
        this.secondaryCues = []
        this.secondaryCuesStatus = 'idle'
        return null
      }
      const track = this.tracks.find((item) => item.id === trackId) ?? null
      if (!track) return null
      this.secondaryTrackId = track.id
      if (this.cuesCache[track.subtitleUrl]) {
        this.secondaryCues = [...this.cuesCache[track.subtitleUrl]!]
        this.secondaryCuesStatus = this.secondaryCues.length > 0 ? 'ready' : 'empty'
        return null
      }
      this.secondaryCues = []
      this.secondaryCuesStatus = 'loading'
      return track
    },
    completeSecondaryCues(url: string, cues: SubtitleCue[]) {
      const normalized = cacheCuesEntry(this.cuesCache, url, cues)
      const secondary = this.tracks.find((track) => track.id === this.secondaryTrackId)
      if (secondary && secondary.subtitleUrl === url) {
        this.secondaryCues = normalized
        this.secondaryCuesStatus = normalized.length > 0 ? 'ready' : 'empty'
      }
    },
    failSecondaryCues() {
      this.secondaryCuesStatus = 'error'
    },
    setOffsetMs(nextMs: number) {
      if (!Number.isFinite(nextMs)) return
      const clamped = Math.max(SUBTITLE_OFFSET_MIN_MS, Math.min(SUBTITLE_OFFSET_MAX_MS, Math.round(nextMs)))
      this.offsetMs = clamped
    },
    stepOffsetMs(deltaMs: number) {
      if (!Number.isFinite(deltaMs)) return
      this.setOffsetMs(this.offsetMs + deltaMs)
    },
    resetOffset() {
      this.offsetMs = 0
    },
    beginCues() {
      this.cuesStatus = 'loading'
      this.error = null
    },
    setCues(url: string, cues: SubtitleCue[]) {
      const normalized = cacheCuesEntry(this.cuesCache, url, cues)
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
      this.secondaryTrackId = null
      this.secondaryCuesStatus = 'idle'
      this.secondaryCues = []
      this.offsetMs = 0
      this.error = null
      this.activeLoopRange = null
      this.pendingLoopRequest = null
    },
  },
})
