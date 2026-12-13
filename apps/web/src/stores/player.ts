import { markRaw } from 'vue'
import { defineStore } from 'pinia'
import type {
  PlayerSession,
  VideoCardModel,
  VideoDetailModel,
  VideoPartModel,
  VideoSeasonModel,
} from '@/types/app'

export interface PlayerVideoContext {
  videoId: string
  posterUrl: string
  parts: VideoPartModel[]
  nextRelated: VideoCardModel | null
  detail: VideoDetailModel | null
  season?: VideoSeasonModel | null
}

export interface PlayerRuntimeMirror {
  opening?: boolean
  buffering?: boolean
  playbackError?: string
  loopActive?: boolean
  canPrev?: boolean
  canNext?: boolean
}

export const usePlayerStore = defineStore('player', {
  state: (): {
    session: PlayerSession | null
    playbackIntent: boolean
    attached: boolean
    expanded: boolean
    audioFocusMode: boolean
    activeSubtitleText: string
    commandPaletteOpen: boolean
    dockVideoId: string | null
    dockHost: HTMLElement | null
    videoContext: PlayerVideoContext | null
    pendingAutoExpand: boolean
    opening: boolean
    buffering: boolean
    playbackError: string
    loopActive: boolean
    canPrev: boolean
    canNext: boolean
    desktopMiniMode: boolean
    liveActive: boolean
    liveFullscreen: boolean
  } => ({
    session: null,
    playbackIntent: false,
    attached: false,
    expanded: false,
    audioFocusMode: false,
    activeSubtitleText: '',
    commandPaletteOpen: false,
    dockVideoId: null,
    dockHost: null,
    videoContext: null,
    pendingAutoExpand: false,
    opening: false,
    buffering: false,
    playbackError: '',
    loopActive: false,
    canPrev: false,
    canNext: false,
    desktopMiniMode: false,
    liveActive: false,
    liveFullscreen: false,
  }),
  actions: {
    replace(session: PlayerSession | null) {
      this.session = session
      this.playbackIntent = !!session
      if (!session) {
        this.attached = false
        this.expanded = false
        this.audioFocusMode = false
        this.activeSubtitleText = ''
        this.dockVideoId = null
        this.dockHost = null
        this.videoContext = null
        this.pendingAutoExpand = false
        this.opening = false
        this.buffering = false
        this.playbackError = ''
        this.loopActive = false
        this.canPrev = false
        this.canNext = false
        this.desktopMiniMode = false
      }
    },
    setAudioFocusMode(enabled: boolean) {
      this.audioFocusMode = Boolean(enabled)
    },
    toggleAudioFocusMode() {
      this.audioFocusMode = !this.audioFocusMode
    },
    setActiveSubtitleText(text: string) {
      this.activeSubtitleText = text
    },
    setCommandPaletteOpen(open: boolean) {
      this.commandPaletteOpen = Boolean(open)
    },
    setDesktopMiniMode(enabled: boolean) {
      this.desktopMiniMode = Boolean(enabled)
    },
    setLiveActive(active: boolean) {
      this.liveActive = Boolean(active)
      if (!this.liveActive) {
        this.liveFullscreen = false
      }
    },
    setLiveFullscreen(fullscreen: boolean) {
      this.liveFullscreen = Boolean(fullscreen)
    },
    setDockTarget(videoId: string, element: HTMLElement) {
      this.dockVideoId = videoId
      this.dockHost = markRaw(element)
    },
    clearDockTarget(videoId: string, element?: HTMLElement | null) {
      if (this.dockVideoId === videoId && (!element || this.dockHost === element)) {
        this.dockVideoId = null
        this.dockHost = null
      }
    },
    setVideoContext(ctx: PlayerVideoContext | null) {
      this.videoContext = ctx
    },
    requestAutoExpand() {
      this.pendingAutoExpand = true
    },
    consumeAutoExpand(): boolean {
      if (!this.pendingAutoExpand) return false
      this.pendingAutoExpand = false
      return true
    },
    syncRuntime(patch: PlayerRuntimeMirror) {
      if (patch.opening !== undefined) this.opening = patch.opening
      if (patch.buffering !== undefined) this.buffering = patch.buffering
      if (patch.playbackError !== undefined) this.playbackError = patch.playbackError
      if (patch.loopActive !== undefined) this.loopActive = patch.loopActive
      if (patch.canPrev !== undefined) this.canPrev = patch.canPrev
      if (patch.canNext !== undefined) this.canNext = patch.canNext
    },
  },
})
