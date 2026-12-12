import { computed, ref } from 'vue'
import type { NativeServices } from '@/services/NativeServices'
import { useAuthStore } from '@/stores/auth'
import { useQueueStore } from '@/stores/queue'
import { useSettingsStore } from '@/stores/settings'
import { useStorageStore } from '@/stores/storage'
import { useSubtitlesStore } from '@/stores/subtitles'
import type { FeatureSwitchKey, MobileNavPosition, ThemeMode } from '@/types/app'

export function useSettingsPage(services: NativeServices, navigate: (path: string) => void = () => undefined) {
  const settingsStore = useSettingsStore()
  const queueStore = useQueueStore()
  const subtitlesStore = useSubtitlesStore()
  const busy = ref(false)
  const authStore = useAuthStore()
  const storageStore = useStorageStore()
  const message = ref('')
  const loaded = ref(false)
  const loading = ref(false)
  const appearancePending = ref(false)
  const mobileNavPending = ref(false)
  const autoNextPending = ref(false)
  const resumePending = ref(false)
  const logoutPending = ref(false)
  const pendingKeys = ref<Record<string, boolean>>({})

  function setPending(key: string, value: boolean) {
    if (value) {
      pendingKeys.value = { ...pendingKeys.value, [key]: true }
    } else {
      const next = { ...pendingKeys.value }
      delete next[key]
      pendingKeys.value = next
    }
  }

  async function setThemeMode(themeMode: ThemeMode) {
    if (appearancePending.value) return
    const previous = { ...settingsStore.settings }
    appearancePending.value = true
    message.value = ''
    settingsStore.patch({ themeMode, followSystem: themeMode === 'system' })
    try {
      settingsStore.replace(await services.settings.update({ themeMode }))
    } catch {
      settingsStore.replace(previous)
      message.value = '外观设置保存失败，请重试。'
    } finally {
      appearancePending.value = false
    }
  }

  async function setMobileNavPosition(mobileNavPosition: MobileNavPosition) {
    if (mobileNavPending.value) return
    const previous = { ...settingsStore.settings }
    mobileNavPending.value = true
    message.value = ''
    settingsStore.patch({ mobileNavPosition })
    try {
      settingsStore.replace(await services.settings.update({ mobileNavPosition }))
    } catch {
      settingsStore.replace(previous)
      message.value = '导航位置设置保存失败，请重试。'
    } finally {
      mobileNavPending.value = false
    }
  }

  async function setFeatureSwitch(key: FeatureSwitchKey, value: boolean) {
    if (pendingKeys.value[key]) return
    const previous = { ...settingsStore.settings }
    setPending(key, true)
    if (key === 'autoPlayNext') autoNextPending.value = true
    message.value = ''

    settingsStore.setSwitch(key, value)
    if (key === 'autoPlayNext') queueStore.setAutoNext(value)
    if (key === 'showSubtitles') subtitlesStore.setPreference(value, settingsStore.settings.subtitlePreferredLan)

    try {
      const updated = await services.settings.update({ [key]: value })
      settingsStore.replace(updated)
      queueStore.setAutoNext(updated.autoPlayNext)
      subtitlesStore.setPreference(updated.showSubtitles, updated.subtitlePreferredLan)
    } catch {
      settingsStore.replace(previous)
      queueStore.setAutoNext(previous.autoPlayNext)
      subtitlesStore.setPreference(previous.showSubtitles, previous.subtitlePreferredLan)
      message.value = '设置保存失败，请重试。'
    } finally {
      setPending(key, false)
      if (key === 'autoPlayNext') autoNextPending.value = false
    }
  }

  const actions = {
    async load() {
      if (loading.value) return
      loading.value = true
      try { storageStore.replace(await services.storage.usage()); loaded.value = true }
      catch { message.value = '无法读取存储信息，请重试。' }
      finally { loading.value = false }
    },
    setThemeMode,
    setMobileNavPosition,
    setAppearance(value: boolean | ThemeMode) {
      const themeMode: ThemeMode = typeof value === 'boolean' ? (value ? 'system' : 'light') : value
      return setThemeMode(themeMode)
    },
    setFeatureSwitch,
    async setAutoNext(autoNext: boolean) {
      if (autoNextPending.value || pendingKeys.value.autoPlayNext) return
      const previous = { ...settingsStore.settings }
      autoNextPending.value = true
      setPending('autoPlayNext', true)
      message.value = ''
      settingsStore.patch({ autoNext, autoPlayNext: autoNext })
      queueStore.setAutoNext(autoNext)
      try {
        const updated = await services.settings.update({ autoNext, autoPlayNext: autoNext })
        settingsStore.replace(updated)
        queueStore.setAutoNext(updated.autoPlayNext)
      } catch {
        settingsStore.replace(previous)
        queueStore.setAutoNext(previous.autoPlayNext)
        message.value = '播放设置保存失败，请重试。'
      } finally {
        autoNextPending.value = false
        setPending('autoPlayNext', false)
      }
    },
    async setResumePlayback(resumePlayback: boolean) {
      if (resumePending.value) return
      const previous = { ...settingsStore.settings }
      resumePending.value = true
      message.value = ''
      settingsStore.patch({ resumePlayback })
      try {
        settingsStore.replace(await services.settings.update({ resumePlayback }))
      } catch {
        settingsStore.replace(previous)
        message.value = '播放设置保存失败，请重试。'
      } finally {
        resumePending.value = false
      }
    },
    async clearCache() {
      if (busy.value) return 0
      busy.value = true
      try {
        const result = await services.cache.clear()
        storageStore.replace(await services.storage.usage())
        loaded.value = true
        message.value = `已清理 ${Math.round(result.clearedBytes / 1_000_000)} MB 缓存`
        return result.clearedBytes
      } catch { message.value = '缓存清理失败，请重试。'; return 0 }
      finally { busy.value = false }
    },
    async logout() {
      if (logoutPending.value) return
      logoutPending.value = true
      try { await services.auth.logout(); navigate('/login') }
      catch { message.value = '退出登录失败，请重试。' }
      finally { logoutPending.value = false }
    },
    login() {
      navigate('/login')
    },
  }

  return {
    vm: computed(() => {
      const usage = storageStore.usage
      const mediaBytes = usage.mediaCacheBytes
      const s = settingsStore.settings
      return {
        userName: authStore.user?.displayName ?? '未登录',
        loggedIn: authStore.status === 'authenticated',
        message: message.value,
        mediaStorage: {
          label: '播放缓存',
          sizeLabel: formatSize(mediaBytes),
          widthStyle: ratio(mediaBytes, usage.totalBytes),
        },
        totalStorageLabel: loaded.value ? formatSize(usage.totalBytes) : '未读取',
        loaded: loaded.value,
        loading: loading.value,
        appearancePending: appearancePending.value,
        mobileNavPending: mobileNavPending.value,
        autoNextPending: autoNextPending.value,
        resumePending: resumePending.value,
        logoutPending: logoutPending.value,
        pendingKeys: pendingKeys.value,
        followSystem: s.followSystem,
        themeMode: s.themeMode,
        autoNext: s.autoPlayNext,
        autoPlayNext: s.autoPlayNext,
        resumePlayback: s.resumePlayback,
        showHomeCategories: s.showHomeCategories,
        showSearchDiscovery: s.showSearchDiscovery,
        showDanmaku: s.showDanmaku,
        showSubtitles: s.showSubtitles,
        enableMiniPlayer: s.enableMiniPlayer,
        showComments: s.showComments,
        showRelated: s.showRelated,
        showCommentBadges: s.showCommentBadges,
        showResumePrompt: s.showResumePrompt,
        showFollowingNav: s.showFollowingNav,
        mobileNavPosition: s.mobileNavPosition,
        busy: busy.value,
      }
    }),
    actions,
  }
}

function formatSize(bytes: number): string {
  if (bytes < 1_000_000) return `${Math.round(bytes / 1_000)} KB`
  if (bytes < 1_000_000_000) return `${(bytes / 1_000_000).toFixed(1)} MB`
  return `${(bytes / 1_000_000_000).toFixed(2)} GB`
}

function ratio(value: number, total: number): string {
  return `${total ? Math.max(2, value / total * 100) : 0}%`
}
