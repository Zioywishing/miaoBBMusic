import { defineStore } from 'pinia'
import type { LocalLyricsEntry, SubtitleCue, SubtitleTrack, VideoChapter } from '@/types/subtitles'

export type SubtitleLoadStatus = 'idle' | 'loading' | 'ready' | 'empty' | 'error'

export const SUBTITLE_OFFSET_MIN_MS = -5_000
export const SUBTITLE_OFFSET_MAX_MS = 5_000
export const SUBTITLE_OFFSET_STEP_MS = 500

export const LOCAL_LYRICS_TRACK_ID = 'local-lyrics'
export const LOCAL_LYRICS_SECONDARY_TRACK_ID = 'local-lyrics-secondary'
export const LOCAL_LYRICS_URL = 'local://lyrics'
export const LOCAL_LYRICS_SECONDARY_URL = 'local://lyrics-secondary'

export interface SubtitleLoopRange {
  startMs: number
  endMs: number
}

export interface SubtitleLoopRequest {
  startMs: number
  endMs: number
  clear?: boolean
  kind?: 'cue' | 'chapter'
  label?: string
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

/** O(log N) binary search for the active chapter at positionMs. */
export function findActiveChapterIndex(chapters: readonly VideoChapter[], positionMs: number): number {
  const len = chapters.length
  if (len === 0 || !Number.isFinite(positionMs)) return -1
  if (positionMs < chapters[0]!.fromMs) return -1

  let lo = 0
  let hi = len - 1
  let candidate = -1
  while (lo <= hi) {
    const mid = (lo + hi) >>> 1
    if (chapters[mid]!.fromMs <= positionMs) {
      candidate = mid
      lo = mid + 1
    } else {
      hi = mid - 1
    }
  }
  if (candidate < 0) return -1
  const ch = chapters[candidate]!
  if (positionMs >= ch.fromMs && positionMs < ch.toMs) return candidate
  for (let i = candidate - 1; i >= 0; i--) {
    const prev = chapters[i]!
    if (positionMs >= prev.fromMs && positionMs < prev.toMs) return i
    if (prev.toMs < positionMs) break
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

function buildLocalPrimaryTrack(entry: LocalLyricsEntry): SubtitleTrack {
  const suffix = entry.label.trim()
  return {
    id: LOCAL_LYRICS_TRACK_ID,
    lan: 'local',
    lanDoc: suffix ? `本地歌词 · ${suffix}` : '本地歌词',
    isAi: false,
    subtitleUrl: LOCAL_LYRICS_URL,
    isLocal: true,
  }
}

function buildLocalSecondaryTrack(): SubtitleTrack {
  return {
    id: LOCAL_LYRICS_SECONDARY_TRACK_ID,
    lan: 'local-secondary',
    lanDoc: '本地译文',
    isAi: false,
    subtitleUrl: LOCAL_LYRICS_SECONDARY_URL,
    isLocal: true,
  }
}

function composeTracks(
  remoteTracks: readonly SubtitleTrack[],
  localEntry: LocalLyricsEntry | null,
  activeTrackId: string | null,
): SubtitleTrack[] {
  if (!localEntry || localEntry.cues.length === 0) {
    return [...remoteTracks]
  }
  const localTracks: SubtitleTrack[] = [buildLocalPrimaryTrack(localEntry)]
  // UXO #2: Only expose local-lyrics-secondary while local-lyrics is the active primary track.
  if (activeTrackId === LOCAL_LYRICS_TRACK_ID && localEntry.secondaryCues.length > 0) {
    localTracks.push(buildLocalSecondaryTrack())
  }
  return [...localTracks, ...remoteTracks]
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
    localEntry: LocalLyricsEntry | null
    chaptersCid: string
    chapters: VideoChapter[]
    chaptersStatus: SubtitleLoadStatus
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
    localEntry: null,
    chaptersCid: '',
    chapters: [],
    chaptersStatus: 'idle',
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
    hasLocalLyrics: (state): boolean => Boolean(state.localEntry && state.localEntry.cues.length > 0),
    hasChapters: (state): boolean => state.chapters.length > 0,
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
    activeChapterAt: (state) => (positionMs: number): VideoChapter | null => {
      const index = findActiveChapterIndex(state.chapters, positionMs)
      return index >= 0 ? (state.chapters[index] ?? null) : null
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
        const remoteTracks = this.tracks.filter((t) => !t.isLocal)
        this.tracks = composeTracks(remoteTracks, this.localEntry, null)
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
      this.localEntry = null
      this.offsetMs = 0
      this.error = null
    },
    setTracks(cid: string, tracks: SubtitleTrack[], needLogin: boolean): SubtitleTrack | null {
      this.cid = cid
      const remoteTracks = tracks.filter((t) => !t.isLocal)
      this.needLogin = needLogin
      this.error = null

      const hasLocal = Boolean(this.localEntry && this.localEntry.cues.length > 0)
      if (remoteTracks.length === 0 && !hasLocal) {
        this.tracks = []
        this.status = 'empty'
        this.activeTrackId = null
        this.cues = []
        this.cuesStatus = 'idle'
        this.secondaryTrackId = null
        this.secondaryCues = []
        this.secondaryCuesStatus = 'idle'
        return null
      }

      this.status = 'ready'
      if (!this.enabled) {
        this.activeTrackId = null
        this.cues = []
        this.cuesStatus = 'idle'
        this.secondaryTrackId = null
        this.secondaryCues = []
        this.secondaryCuesStatus = 'idle'
        this.tracks = composeTracks(remoteTracks, this.localEntry, null)
        return null
      }

      // Preserve active local lyrics if already activated OR if Bilibili returned 0 tracks / needLogin
      if (hasLocal && (this.activeTrackId === LOCAL_LYRICS_TRACK_ID || remoteTracks.length === 0 || needLogin)) {
        this.activeTrackId = LOCAL_LYRICS_TRACK_ID
        this.cues = [...this.localEntry!.cues]
        this.cuesStatus = 'ready'
        if (this.localEntry!.secondaryCues.length > 0 && !this.secondaryTrackId) {
          this.secondaryTrackId = LOCAL_LYRICS_SECONDARY_TRACK_ID
          this.secondaryCues = [...this.localEntry!.secondaryCues]
          this.secondaryCuesStatus = 'ready'
        }
        this.tracks = composeTracks(remoteTracks, this.localEntry, this.activeTrackId)
        return null
      }

      const chosen = pickPreferredTrack(remoteTracks, this.preferredLan)
      this.activeTrackId = chosen?.id ?? null
      this.tracks = composeTracks(remoteTracks, this.localEntry, this.activeTrackId)
      if (
        this.secondaryTrackId &&
        (this.secondaryTrackId === this.activeTrackId ||
          this.secondaryTrackId === LOCAL_LYRICS_SECONDARY_TRACK_ID ||
          !this.tracks.some((item) => item.id === this.secondaryTrackId))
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
      if (this.localEntry && this.localEntry.cues.length > 0) {
        this.status = 'ready'
        this.error = null
        return
      }
      this.status = 'error'
      this.error = error
    },
    setLocalLyrics(entry: LocalLyricsEntry | null, options: { activate?: boolean } = {}) {
      if (!entry || entry.cues.length === 0) {
        this.clearLocalLyrics()
        return
      }
      this.localEntry = {
        ...entry,
        cues: [...entry.cues],
        secondaryCues: [...entry.secondaryCues],
      }
      const remoteTracks = this.tracks.filter((t) => !t.isLocal)
      const shouldActivate =
        options.activate === true ||
        remoteTracks.length === 0 ||
        this.needLogin ||
        !this.activeTrackId

      if (shouldActivate) {
        this.enabled = true
        this.activeTrackId = LOCAL_LYRICS_TRACK_ID
        this.cues = [...this.localEntry.cues]
        this.cuesStatus = 'ready'
        this.status = 'ready'
        this.error = null
        if (this.localEntry.secondaryCues.length > 0) {
          this.secondaryTrackId = LOCAL_LYRICS_SECONDARY_TRACK_ID
          this.secondaryCues = [...this.localEntry.secondaryCues]
          this.secondaryCuesStatus = 'ready'
        } else if (
          this.secondaryTrackId === LOCAL_LYRICS_TRACK_ID ||
          this.secondaryTrackId === LOCAL_LYRICS_SECONDARY_TRACK_ID
        ) {
          this.secondaryTrackId = null
          this.secondaryCues = []
          this.secondaryCuesStatus = 'idle'
        }
      }
      this.tracks = composeTracks(remoteTracks, this.localEntry, this.activeTrackId)
    },
    clearLocalLyrics(): SubtitleTrack | null {
      const wasLocalPrimary = this.activeTrackId === LOCAL_LYRICS_TRACK_ID
      const wasLocalSecondary =
        this.secondaryTrackId === LOCAL_LYRICS_TRACK_ID ||
        this.secondaryTrackId === LOCAL_LYRICS_SECONDARY_TRACK_ID
      this.localEntry = null
      const remoteTracks = this.tracks.filter((t) => !t.isLocal)
      this.tracks = [...remoteTracks]
      if (wasLocalSecondary) {
        this.secondaryTrackId = null
        this.secondaryCues = []
        this.secondaryCuesStatus = 'idle'
      }
      if (!wasLocalPrimary) {
        return null
      }
      if (remoteTracks.length > 0 && this.enabled) {
        const chosen = pickPreferredTrack(remoteTracks, this.preferredLan)
        if (chosen) {
          this.activeTrackId = chosen.id
          this.status = 'ready'
          if (this.cuesCache[chosen.subtitleUrl]) {
            this.cues = [...this.cuesCache[chosen.subtitleUrl]!]
            this.cuesStatus = this.cues.length > 0 ? 'ready' : 'empty'
            return null
          }
          this.cues = []
          this.cuesStatus = 'idle'
          return chosen
        }
      }
      this.activeTrackId = null
      this.cues = []
      this.cuesStatus = 'idle'
      this.status = remoteTracks.length > 0 ? 'ready' : 'empty'
      return null
    },
    selectTrack(trackId: string | null): SubtitleTrack | null {
      const remoteTracks = this.tracks.filter((t) => !t.isLocal)
      if (!trackId) {
        this.activeTrackId = null
        this.cues = []
        this.cuesStatus = 'idle'
        this.secondaryTrackId = null
        this.secondaryCues = []
        this.secondaryCuesStatus = 'idle'
        this.tracks = composeTracks(remoteTracks, this.localEntry, null)
        return null
      }
      if (trackId === LOCAL_LYRICS_TRACK_ID && this.localEntry && this.localEntry.cues.length > 0) {
        this.enabled = true
        this.activeTrackId = LOCAL_LYRICS_TRACK_ID
        this.cues = [...this.localEntry.cues]
        this.cuesStatus = 'ready'
        this.status = 'ready'
        this.error = null
        if (this.localEntry.secondaryCues.length > 0) {
          this.secondaryTrackId = LOCAL_LYRICS_SECONDARY_TRACK_ID
          this.secondaryCues = [...this.localEntry.secondaryCues]
          this.secondaryCuesStatus = 'ready'
        } else if (
          this.secondaryTrackId === LOCAL_LYRICS_TRACK_ID ||
          this.secondaryTrackId === LOCAL_LYRICS_SECONDARY_TRACK_ID
        ) {
          this.secondaryTrackId = null
          this.secondaryCues = []
          this.secondaryCuesStatus = 'idle'
        }
        this.tracks = composeTracks(remoteTracks, this.localEntry, this.activeTrackId)
        return null
      }
      const track = remoteTracks.find((item) => item.id === trackId) ?? null
      if (!track) return null
      this.enabled = true
      this.activeTrackId = track.id
      this.preferredLan = track.lan
      if (
        this.secondaryTrackId === track.id ||
        this.secondaryTrackId === LOCAL_LYRICS_SECONDARY_TRACK_ID
      ) {
        this.secondaryTrackId = null
        this.secondaryCues = []
        this.secondaryCuesStatus = 'idle'
      }
      this.tracks = composeTracks(remoteTracks, this.localEntry, this.activeTrackId)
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
      if (trackId === LOCAL_LYRICS_SECONDARY_TRACK_ID) {
        if (
          this.activeTrackId === LOCAL_LYRICS_TRACK_ID &&
          this.localEntry &&
          this.localEntry.secondaryCues.length > 0
        ) {
          this.secondaryTrackId = LOCAL_LYRICS_SECONDARY_TRACK_ID
          this.secondaryCues = [...this.localEntry.secondaryCues]
          this.secondaryCuesStatus = 'ready'
          return null
        }
        this.secondaryTrackId = null
        this.secondaryCues = []
        this.secondaryCuesStatus = 'idle'
        return null
      }
      if (trackId === LOCAL_LYRICS_TRACK_ID) {
        if (this.localEntry && this.localEntry.cues.length > 0 && this.activeTrackId !== LOCAL_LYRICS_TRACK_ID) {
          this.secondaryTrackId = LOCAL_LYRICS_TRACK_ID
          this.secondaryCues = [...this.localEntry.cues]
          this.secondaryCuesStatus = 'ready'
          return null
        }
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
    beginChapters(cid: string) {
      this.chaptersCid = cid
      this.chaptersStatus = 'loading'
      this.chapters = []
    },
    setChapters(cid: string, chapters: VideoChapter[]) {
      this.chaptersCid = cid
      this.chapters = [...chapters]
      this.chaptersStatus = chapters.length > 0 ? 'ready' : 'empty'
    },
    clearChapters() {
      this.chaptersCid = ''
      this.chapters = []
      this.chaptersStatus = 'idle'
    },
    requestLoopRange(
      range: SubtitleLoopRange | null,
      meta?: { kind?: 'cue' | 'chapter'; label?: string },
    ) {
      this.loopRequestSeq += 1
      if (!range) {
        this.activeLoopRange = null
        this.pendingLoopRequest = {
          startMs: 0,
          endMs: 0,
          clear: true,
          kind: meta?.kind,
          label: meta?.label,
          seq: this.loopRequestSeq,
        }
        return
      }
      const startMs = Math.max(0, Math.round(range.startMs))
      const endMs = Math.max(startMs + 600, Math.round(range.endMs))
      this.activeLoopRange = { startMs, endMs }
      this.pendingLoopRequest = {
        startMs,
        endMs,
        clear: false,
        kind: meta?.kind,
        label: meta?.label,
        seq: this.loopRequestSeq,
      }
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
      this.localEntry = null
      this.offsetMs = 0
      this.error = null
      this.activeLoopRange = null
      this.pendingLoopRequest = null
    },
  },
})
