import { onBeforeUnmount, watch } from 'vue'
import { useRouter } from 'vue-router'
import { handleBack } from '@/app/navigation/back'
import { useMobileAppearance } from '@/app/navigation/useMobileAppearance'
import { publishMobilePlayback } from '@/hybrid/MobileHost'
import { useAppStore } from '@/stores/app'
import { usePlayerStore } from '@/stores/player'

export function useMobileNavigation() {
  useMobileAppearance()
  const router = useRouter(), app = useAppStore(), player = usePlayerStore()
  function updatePlayback() {
    if (app.ready) publishMobilePlayback(player.session, player.attached && !!player.session, player.playbackIntent)
  }
  const back = () => handleBack(router, player.session && router.currentRoute.value.meta.player === true ? `/video/${encodeURIComponent(player.session.videoId)}` : undefined)
  window.__miaoMobileBack = back
  // Update media controls; foreground protection is owned by the native app lifetime.
  watch(() => [app.ready, router.currentRoute.value.path, player.session?.sessionId, player.playbackIntent, player.session?.playing, player.attached], updatePlayback, { flush: 'post' })
  document.addEventListener('visibilitychange', updatePlayback)
  onBeforeUnmount(() => {
    publishMobilePlayback(null, false, false)
    if (window.__miaoMobileBack === back) delete window.__miaoMobileBack
    document.removeEventListener('visibilitychange', updatePlayback)
  })
}
