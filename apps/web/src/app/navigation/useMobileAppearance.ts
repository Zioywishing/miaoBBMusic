import { onBeforeUnmount, ref, watch } from 'vue'
import { useRouter } from 'vue-router'
import { publishMobileAppearance } from '@/hybrid/MobileHost'
import { useAppStore } from '@/stores/app'
import { usePlayerStore } from '@/stores/player'
import { useSettingsStore } from '@/stores/settings'
import type { ThemeMode } from '@/types/app'

export function useMobileAppearance() {
  const app = useAppStore(), player = usePlayerStore(), settings = useSettingsStore(), router = useRouter()
  const media = window.matchMedia?.('(prefers-color-scheme: dark)')
  const systemDark = ref(media?.matches ?? false)
  let previous = ''
  let lastThemeMode: ThemeMode | undefined = settings.settings.themeMode
  let lastFollowSystem = settings.settings.followSystem
  let activeMode: ThemeMode = lastThemeMode ?? (lastFollowSystem ? 'system' : 'light')

  function resolveMode(): ThemeMode {
    const rawTheme = settings.settings.themeMode
    const follow = settings.settings.followSystem
    if (rawTheme !== lastThemeMode) {
      activeMode = rawTheme ?? (follow ? 'system' : 'light')
    } else if (follow !== lastFollowSystem) {
      activeMode = follow ? 'system' : 'light'
    } else if (!rawTheme) {
      activeMode = follow ? 'system' : 'light'
    }
    lastThemeMode = rawTheme
    lastFollowSystem = follow
    return activeMode
  }

  function publish(force = false) {
    const mode = resolveMode()
    document.documentElement.dataset.appearance = mode
    if (!app.ready) return
    const playingPage = player.expanded && player.attached
    const dark = playingPage || mode === 'dark' || (mode === 'system' && systemDark.value)
    const surface = getComputedStyle(document.documentElement).getPropertyValue('--surface').trim()
    const color = /^#[\da-f]{6}$/i.test(surface) ? surface : /^#[\da-f]{3}$/i.test(surface) ? '#' + [...surface.slice(1)].map(value => value + value).join('') : dark ? '#161616' : '#ffffff'
    const background = playingPage ? '#000000' : color.toLowerCase()
    const signature = `${dark}:${background}`
    if ((force || signature !== previous) && publishMobileAppearance({ dark, background })) previous = signature
  }

  const changed = (event: MediaQueryListEvent) => { systemDark.value = event.matches }
  const ready = () => publish(true)
  const resumed = () => { if (document.visibilityState === 'visible') publish(true) }
  watch(() => [app.ready, settings.settings.themeMode, settings.settings.followSystem, systemDark.value, router.currentRoute.value.path, !!player.session, player.expanded, player.attached], () => publish(), { immediate: true, flush: 'post' })
  media?.addEventListener('change', changed)
  window.addEventListener('miao-native-ready', ready)
  document.addEventListener('visibilitychange', resumed)
  onBeforeUnmount(() => {
    media?.removeEventListener('change', changed)
    window.removeEventListener('miao-native-ready', ready)
    document.removeEventListener('visibilitychange', resumed)
  })
}
