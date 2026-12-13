import { defineStore } from 'pinia'

export type SleepTimerMode = 'off' | 'countdown' | 'end-of-track' | 'end-of-queue'
export type SleepTimerPreset = 0 | 15 | 30 | 45 | 60 | 'end-of-track' | 'end-of-queue'

export interface SleepTimerState {
  mode: SleepTimerMode
  preset: SleepTimerPreset
  endsAtMs: number | null
  remainingMs: number
  fading: boolean
  savedVolume: number | null
}

function formatRemaining(ms: number): string {
  const totalSeconds = Math.max(0, Math.ceil(ms / 1000))
  const minutes = Math.floor(totalSeconds / 60)
  const seconds = totalSeconds % 60
  return `${String(minutes).padStart(2, '0')}:${String(seconds).padStart(2, '0')}`
}

export const useSleepTimerStore = defineStore('sleepTimer', {
  state: (): SleepTimerState => ({
    mode: 'off',
    preset: 0,
    endsAtMs: null,
    remainingMs: 0,
    fading: false,
    savedVolume: null,
  }),
  getters: {
    isActive: (state): boolean => state.mode !== 'off',
    formattedRemaining: (state): string => {
      if (state.mode === 'end-of-track') return '本曲后停'
      if (state.mode === 'end-of-queue') return '队列后停'
      if (state.mode === 'countdown') return formatRemaining(state.remainingMs)
      return ''
    },
  },
  actions: {
    startCountdown(minutes: 15 | 30 | 45 | 60, nowMs = Date.now()) {
      const durationMs = minutes * 60_000
      this.mode = 'countdown'
      this.preset = minutes
      this.endsAtMs = nowMs + durationMs
      this.remainingMs = durationMs
      this.fading = false
      this.savedVolume = null
    },
    startEndOfTrack() {
      this.mode = 'end-of-track'
      this.preset = 'end-of-track'
      this.endsAtMs = null
      this.remainingMs = 0
      this.fading = false
      this.savedVolume = null
    },
    startEndOfQueue() {
      this.mode = 'end-of-queue'
      this.preset = 'end-of-queue'
      this.endsAtMs = null
      this.remainingMs = 0
      this.fading = false
      this.savedVolume = null
    },
    updateRemaining(remainingMs: number) {
      if (this.mode !== 'countdown') return
      this.remainingMs = Math.max(0, remainingMs)
    },
    beginFade(savedVolume: number) {
      if (this.fading) return
      this.fading = true
      this.savedVolume = savedVolume
    },
    cancel() {
      this.mode = 'off'
      this.preset = 0
      this.endsAtMs = null
      this.remainingMs = 0
      this.fading = false
      this.savedVolume = null
    },
    complete() {
      this.mode = 'off'
      this.preset = 0
      this.endsAtMs = null
      this.remainingMs = 0
      this.fading = false
      this.savedVolume = null
    },
  },
})
