import { computed, ref } from 'vue'
import type { NativeServices } from '@/services/NativeServices'
import { useAppStore } from '@/stores/app'
import { useAuthStore } from '@/stores/auth'
import { useFavoriteStore } from '@/stores/favorites'
import { useModelStore } from '@/stores/models'
import { usePlayerStore } from '@/stores/player'
import { useSettingsStore } from '@/stores/settings'
import { useTaskStore } from '@/stores/tasks'
import { useStorageStore } from '@/stores/storage'

export function useAppBootstrap(services: NativeServices) {
  const appStore = useAppStore()
  const authStore = useAuthStore()
  const favoriteStore = useFavoriteStore()
  const modelStore = useModelStore()
  const playerStore = usePlayerStore()
  const settingsStore = useSettingsStore()
  const taskStore = useTaskStore()
  const storageStore = useStorageStore()
  const error = ref<string | null>(null)
  let hydrated = false
  let unsubscribe: (() => void) | null = null
  let refreshing: Promise<void> | null = null

  async function hydrate() {
    if (refreshing) return refreshing
    refreshing = (async () => {
      const snapshot = await services.app.getBootstrapSnapshot()
      authStore.replace(snapshot.authStatus, snapshot.user)
      favoriteStore.replace(snapshot.favoriteTree, snapshot.revision, snapshot.favoriteVideos)
      modelStore.replace(snapshot.models)
      modelStore.replaceRuntime(snapshot.inferenceRuntime)
      settingsStore.replace(snapshot.settings)
      if (!hydrated && !playerStore.session) playerStore.replace(snapshot.player)
      hydrated = true
      taskStore.replace(snapshot.tasks)
      storageStore.replace(snapshot.storage)
      appStore.replace(snapshot.platform, snapshot.revision)
    })()
    try {
      await refreshing
      error.value = null
    } catch (caught) {
      error.value = caught instanceof Error ? caught.message : 'BOOTSTRAP_FAILED'
      throw caught
    } finally {
      refreshing = null
    }
  }

  async function start() {
    if (!unsubscribe) unsubscribe = services.events.subscribe(() => hydrate())
    await hydrate()
  }

  function stop() {
    unsubscribe?.()
    unsubscribe = null
  }

  return { ready: computed(() => appStore.ready), error, start, stop, refresh: hydrate }
}
