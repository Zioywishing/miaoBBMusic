import { computed, ref } from 'vue'
import type { NativeServices } from '@/services/NativeServices'
import { useSettingsStore } from '@/stores/settings'
import { useAuthStore } from '@/stores/auth'
import { useStorageStore } from '@/stores/storage'

export function useSettingsPage(services: NativeServices, navigate: (path: string) => void = () => undefined) {
  const settingsStore = useSettingsStore()
  const busy = ref(false)
  const authStore = useAuthStore()
  const storageStore = useStorageStore()
  const message = ref('')
  const loaded = ref(false), loading = ref(false), appearancePending = ref(false), logoutPending = ref(false)
  const actions = {
    async load() {
      if (loading.value) return
      loading.value = true
      try { storageStore.replace(await services.storage.usage()); loaded.value = true }
      catch { message.value = '无法读取存储信息，请重试。' }
      finally { loading.value = false }
    },
    async setAppearance(followSystem: boolean) {
      if (appearancePending.value) return
      const previous = { ...settingsStore.settings }
      appearancePending.value = true
      settingsStore.replace({ ...previous, followSystem })
      try { settingsStore.replace(await services.settings.update({ followSystem })) }
      catch { settingsStore.replace(previous); message.value = '外观设置保存失败，请重试。' }
      finally { appearancePending.value = false }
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
  return { vm: computed(() => {
    const usage = storageStore.usage
    const mediaBytes = usage.mediaCacheBytes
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
      logoutPending: logoutPending.value,
      followSystem: settingsStore.settings.followSystem,
      busy: busy.value,
    }
  }), actions }
}

function formatSize(bytes: number): string {
  if (bytes < 1_000_000) return `${Math.round(bytes / 1_000)} KB`
  if (bytes < 1_000_000_000) return `${(bytes / 1_000_000).toFixed(1)} MB`
  return `${(bytes / 1_000_000_000).toFixed(2)} GB`
}

function ratio(value: number, total: number): string {
  return `${total ? Math.max(2, value / total * 100) : 0}%`
}
