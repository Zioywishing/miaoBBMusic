import { onBeforeUnmount, watch } from 'vue'
import { useAppStore } from '@/stores/app'
import { useQueueStore } from '@/stores/queue'
import { useSettingsStore } from '@/stores/settings'
import type { SavedQueueState } from '@/types/queue'

export interface QueuePersistenceSink {
  readonly queue: {
    save: (state: SavedQueueState) => Promise<{ savedCount: number }>
  }
}

export const QUEUE_PERSIST_DEBOUNCE_MS = 500

export function useQueuePersistence(
  services: QueuePersistenceSink,
  debounceMs = QUEUE_PERSIST_DEBOUNCE_MS,
) {
  const appStore = useAppStore()
  const queueStore = useQueueStore()
  const settingsStore = useSettingsStore()

  let timer: ReturnType<typeof setTimeout> | null = null

  function cancelPending() {
    if (timer !== null) {
      clearTimeout(timer)
      timer = null
    }
  }

  function scheduleSave() {
    cancelPending()
    timer = setTimeout(() => {
      timer = null
      if (!appStore.ready || !settingsStore.settings.restoreQueueOnLaunch) return
      void services.queue.save(queueStore.toSavedState()).catch(() => undefined)
    }, debounceMs)
  }

  const stopWatch = watch(
    [
      () => appStore.ready,
      () => settingsStore.settings.restoreQueueOnLaunch,
      () => queueStore.revision,
    ] as const,
    ([ready, enabled, revision], [prevReady, prevEnabled, prevRevision]) => {
      if (!ready || !enabled) {
        cancelPending()
        return
      }
      // Avoid echo-writing right after initial cold-start hydration completes.
      if (!prevReady && ready && revision === prevRevision) {
        return
      }
      if (revision !== prevRevision) {
        scheduleSave()
        return
      }
      // User enabled restoreQueueOnLaunch while app is already ready and a queue already exists.
      if (prevReady && !prevEnabled && enabled && queueStore.items.length > 0) {
        scheduleSave()
      }
    },
  )

  function stop() {
    cancelPending()
    stopWatch()
  }

  onBeforeUnmount(stop)

  return { stop, cancelPending }
}
