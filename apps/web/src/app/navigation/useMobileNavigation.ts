import { onBeforeUnmount, watch } from 'vue'
import { useRouter } from 'vue-router'
import { handleBack } from '@/app/navigation/back'
import { useMobileAppearance } from '@/app/navigation/useMobileAppearance'
import { publishMobilePlayback } from '@/hybrid/MobileHost'
import { useAppStore } from '@/stores/app'
import { useMediaStore } from '@/stores/media'
import { usePlayerStore } from '@/stores/player'
import { useQueueStore } from '@/stores/queue'

export function useMobileNavigation() {
  useMobileAppearance()
  const router = useRouter()
  const app = useAppStore()
  const player = usePlayerStore()
  const queue = useQueueStore()
  const media = useMediaStore()

  function resolveCoverUrl(): string {
    const videoId = player.session?.videoId
    if (!videoId) return ''
    if (player.videoContext?.videoId === videoId && player.videoContext.posterUrl) {
      return player.videoContext.posterUrl
    }
    return media.previews[videoId]?.coverUrl ?? ''
  }

  function updatePlayback() {
    if (!app.ready) return
    const attached = player.attached && !!player.session
    const canPrev = player.canPrev || queue.currentIndex > 0
    const canNext = player.canNext || (queue.currentIndex >= 0 && queue.currentIndex < queue.items.length - 1)
    const playbackRate = player.session?.rate ?? 1
    const coverUrl = resolveCoverUrl()
    publishMobilePlayback(player.session, attached, player.playbackIntent, {
      playbackRate,
      canNext,
      canPrev,
      coverUrl,
    })
  }

  const back = () => handleBack(
    router,
    player.session && router.currentRoute.value.meta.player === true
      ? `/video/${encodeURIComponent(player.session.videoId)}`
      : undefined,
  )
  window.__miaoMobileBack = back

  // Update media controls on discrete transitions; foreground protection is owned by the native app lifetime.
  watch(
    () => [
      app.ready,
      router.currentRoute.value.path,
      player.session?.sessionId,
      player.session?.title,
      player.session?.authorName,
      player.session?.rate,
      player.playbackIntent,
      player.session?.playing,
      player.attached,
      player.canPrev,
      player.canNext,
      player.videoContext?.posterUrl,
      player.session?.videoId ? media.previews[player.session.videoId]?.coverUrl : '',
      queue.currentIndex,
      queue.items.length,
    ],
    updatePlayback,
    { flush: 'post' },
  )
  document.addEventListener('visibilitychange', updatePlayback)
  onBeforeUnmount(() => {
    publishMobilePlayback(null, false, false)
    if (window.__miaoMobileBack === back) delete window.__miaoMobileBack
    document.removeEventListener('visibilitychange', updatePlayback)
  })
}
