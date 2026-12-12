import { markRaw } from 'vue'
import { defineStore } from 'pinia'
import type {
  PlayerSession,
  VideoCardModel,
  VideoDetailModel,
  VideoPartModel,
} from '@/types/app'

export interface PlayerVideoContext {
  videoId: string
  posterUrl: string
  parts: VideoPartModel[]
  nextRelated: VideoCardModel | null
  detail: VideoDetailModel | null
}

export interface PlayerRuntimeMirror {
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
    dockVideoId: string | null
    dockHost: HTMLElement | null
    videoContext: PlayerVideoContext | null
    pendingAutoExpand: boolean
    buffering: boolean
    playbackError: string
    loopActive: boolean
    canPrev: boolean
    canNext: boolean
  } => ({
    session: null,
    playbackIntent: false,
    attached: false,
    expanded: false,
    dockVideoId: null,
    dockHost: null,
    videoContext: null,
    pendingAutoExpand: false,
    buffering: false,
    playbackError: '',
    loopActive: false,
    canPrev: false,
    canNext: false,
  }),
  actions: {
    replace(session: PlayerSession | null) {
      this.session = session
      this.playbackIntent = !!session
      if (!session) {
        this.attached = false
        this.expanded = false
        this.dockVideoId = null
        this.dockHost = null
        this.videoContext = null
        this.pendingAutoExpand = false
        this.buffering = false
        this.playbackError = ''
        this.loopActive = false
        this.canPrev = false
        this.canNext = false
      }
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
      if (patch.buffering !== undefined) this.buffering = patch.buffering
      if (patch.playbackError !== undefined) this.playbackError = patch.playbackError
      if (patch.loopActive !== undefined) this.loopActive = patch.loopActive
      if (patch.canPrev !== undefined) this.canPrev = patch.canPrev
      if (patch.canNext !== undefined) this.canNext = patch.canNext
    },
  },
})
