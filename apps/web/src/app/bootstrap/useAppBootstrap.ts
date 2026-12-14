import { computed, ref } from 'vue'
import type { NativeServices } from '@/services/NativeServices'
import { useAppStore } from '@/stores/app'
import { useAuthStore } from '@/stores/auth'
import { useBlocklistStore } from '@/stores/blocklist'
import { useFavoriteStore } from '@/stores/favorites'
import { useFeedStore } from '@/stores/feed'
import { useMessagesStore } from '@/stores/messages'
import { usePlayerStore } from '@/stores/player'
import { useQueueStore } from '@/stores/queue'
import { useSettingsStore } from '@/stores/settings'
import { useSubtitlesStore } from '@/stores/subtitles'
import { humanizeAppError } from '@/utils/errorMessage'

export function useAppBootstrap(services: NativeServices) {
  const appStore = useAppStore()
  const authStore = useAuthStore()
  const blocklistStore = useBlocklistStore()
  const favoriteStore = useFavoriteStore()
  const feedStore = useFeedStore()
  const messagesStore = useMessagesStore()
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
        if (!blocklistStore.loaded && typeof services.blocklist?.get === 'function') {
          try {
            const blocklist = await services.blocklist.get()
            blocklistStore.hydrate(blocklist)
          } catch {
            // Non-fatal: unavailable blocklist must never block launch.
          }
        }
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
      // Law 5 strict gating: 0 messages.unread RPCs when showMessagesNav is OFF or user is anonymous
      if (snapshot.settings.showMessagesNav && snapshot.authStatus === 'authenticated') {
        if (!hydrated && typeof services.messages?.unread === 'function') {
          try {
            const unread = await services.messages.unread()
            messagesStore.setUnread(unread, Date.now())
          } catch {
            // Non-fatal: unread indicator is best-effort.
          }
        }
      } else {
        messagesStore.reset()
      }
      hydrated = true
      appStore.replace(snapshot.platform, snapshot.revision)
    })()
    try {
      await refreshing
      error.value = null
    } catch (caught) {
      error.value = humanizeAppError(caught, '应用初始化失败，请重启后重试')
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
