import { onUnmounted } from 'vue'
import { useSleepTimerStore, type SleepTimerPreset } from '@/stores/sleepTimer'

export interface SleepTimerControllerOptions {
  isPlaying: () => boolean
  getVolume: () => number
  applyFadeVolume: (volume: number) => Promise<void>
  restoreVolume: (volume: number) => Promise<void>
  pausePlayback: () => Promise<void>
  notify: (message: string) => void
}

export interface SleepTimerTrackEndedContext {
  isLastInQueue?: boolean
}

const FADE_WINDOW_MS = 5_000

export function useSleepTimerController(options: SleepTimerControllerOptions) {
  const store = useSleepTimerStore()
  let timerId: ReturnType<typeof setTimeout> | undefined

  function clearTicker() {
    if (timerId !== undefined) {
      clearTimeout(timerId)
      timerId = undefined
    }
  }

  function scheduleTick() {
    clearTicker()
    if (store.mode !== 'countdown' || store.endsAtMs === null) return
    const delay = store.remainingMs <= FADE_WINDOW_MS ? 100 : 250
    timerId = setTimeout(() => {
      void tick()
    }, delay)
  }

  async function tick() {
    timerId = undefined
    if (store.mode !== 'countdown' || store.endsAtMs === null) return
    const remaining = Math.max(0, store.endsAtMs - Date.now())
    store.updateRemaining(remaining)

    if (remaining <= 0) {
      clearTicker()
      const saved = store.savedVolume
      const wasFading = store.fading
      if (options.isPlaying()) {
        await options.pausePlayback().catch(() => undefined)
      }
      if (wasFading && saved !== null) {
        await options.restoreVolume(saved).catch(() => undefined)
      }
      store.complete()
      options.notify('定时关闭已生效，已暂停播放')
      return
    }

    if (remaining <= FADE_WINDOW_MS && options.isPlaying()) {
      if (!store.fading) {
        store.beginFade(options.getVolume())
      }
      const base = store.savedVolume ?? options.getVolume()
      const factor = Math.max(0, Math.min(1, remaining / FADE_WINDOW_MS))
      await options.applyFadeVolume(base * factor).catch(() => undefined)
    }

    scheduleTick()
  }

  function selectPreset(preset: SleepTimerPreset) {
    clearTicker()
    const restoreVol = store.fading ? store.savedVolume : null
    if (preset === 0) {
      store.cancel()
      if (restoreVol !== null) {
        void options.restoreVolume(restoreVol).catch(() => undefined)
      }
      options.notify('已取消定时关闭')
      return
    }
    if (preset === 'end-of-track') {
      store.startEndOfTrack()
      if (restoreVol !== null) {
        void options.restoreVolume(restoreVol).catch(() => undefined)
      }
      options.notify('已设定：播完当前后暂停')
      return
    }
    if (preset === 'end-of-queue') {
      store.startEndOfQueue()
      if (restoreVol !== null) {
        void options.restoreVolume(restoreVol).catch(() => undefined)
      }
      options.notify('已设定：播完当前队列后暂停')
      return
    }
    store.startCountdown(preset)
    if (restoreVol !== null) {
      void options.restoreVolume(restoreVol).catch(() => undefined)
    }
    options.notify(`已设定：${preset} 分钟后渐弱暂停`)
    scheduleTick()
  }

  function onManualVolumeChange() {
    if (!store.fading) return
    clearTicker()
    store.cancel()
  }

  function handleTrackEnded(context?: SleepTimerTrackEndedContext): boolean {
    if (store.mode === 'end-of-track') {
      clearTicker()
      store.complete()
      options.notify('定时关闭已生效，已暂停播放')
      return true
    }
    if (store.mode === 'end-of-queue') {
      if (context?.isLastInQueue !== false) {
        clearTicker()
        store.complete()
        options.notify('当前队列已播完，定时关闭已生效')
        return true
      }
      return false
    }
    return false
  }

  onUnmounted(() => {
    clearTicker()
    const restoreVol = store.fading ? store.savedVolume : null
    store.cancel()
    if (restoreVol !== null) {
      void options.restoreVolume(restoreVol).catch(() => undefined)
    }
  })

  return {
    selectPreset,
    onManualVolumeChange,
    handleTrackEnded,
  }
}
