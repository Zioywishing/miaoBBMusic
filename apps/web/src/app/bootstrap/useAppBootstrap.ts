import { computed, ref } from 'vue'
import type { NativeServices } from '@/services/NativeServices'
import { useAppStore } from '@/stores/app'
import { useAuthStore } from '@/stores/auth'
import { useFavoriteStore } from '@/stores/favorites'
import { useFeedStore } from '@/stores/feed'
import { usePlayerStore } from '@/stores/player'
import { useQueueStore } from '@/stores/queue'
import { useSettingsStore } from '@/stores/settings'
import { useSubtitlesStore } from '@/stores/subtitles'

export function useAppBootstrap(services: NativeServices) {
  const appStore = useAppStore()
  const authStore = useAuthStore()
  const favoriteStore = useFavoriteStore()
  const feedStore = useFeedStore()
  const playerStore = usePlayerStore()
  const queueStore = useQueueStore()
  const settingsStore = useSettingsStore()
  const subtitlesStore = useSubtitlesStore()
  const error = ref<string | null>(null)
  let hydrated = false
  let unsubscribe: (() => void) | null = null
  let refreshing: Promise<void> | null = null

  async function hydrate() {
    if (refreshing) return refreshing
    refreshing = (async () => {
      const snapshot = await services.app.getCoreSnapshot()
      authStore.replace(snapshot.authStatus, snapshot.user)
      favoriteStore.replace(snapshot.favoriteTree, snapshot.revision, snapshot.favoriteVideos)
      settingsStore.replace(snapshot.settings)
      queueStore.setPlayMode(snapshot.settings.playMode)
      queueStore.setAutoNext(snapshot.settings.autoPlayNext)
      subtitlesStore.setPreference(snapshot.settings.showSubtitles, snapshot.settings.subtitlePreferredLan)
      if (!hydrated) {
        feedStore.setCategory(snapshot.settings.showHomeCategories ? snapshot.settings.lastFeedCategory : 'rcmd')
        if (!playerStore.session) playerStore.replace(snapshot.player)
        if (snapshot.settings.restoreQueueOnLaunch && queueStore.items.length === 0) {
          try {
            const saved = await services.queue.getSaved()
            if (queueStore.items.length === 0 && saved.items.length > 0) {
              queueStore.hydrateSaved(saved)
            }
          } catch {
            // Non-fatal: unavailable saved queue must never block launch.
          }
        }
      }
      hydrated = true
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
    if (!unsubscribe) unsubscribe = services.events.subscribe(event => {
      if (event.topic === 'auth.expired') {
        if (authStore.status === 'authenticated') {
          authStore.markSessionExpired()
        }
        return
      }
      if (/^(auth|favorites?|settings)\./.test(event.topic)) return hydrate()
    })
    await hydrate()
  }

  function stop() {
    unsubscribe?.()
    unsubscribe = null
  }

  return { ready: computed(() => appStore.ready), error, start, stop, refresh: hydrate }
}
