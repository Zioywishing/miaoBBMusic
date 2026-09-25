import { computed, ref } from 'vue'
import type { NativeServices } from '@/services/NativeServices'
import { useAuthStore } from '@/stores/auth'
import { useStorageStore } from '@/stores/storage'

export function useSettingsPage(services: NativeServices, navigate: (path: string) => void = () => undefined) {
  const authStore = useAuthStore()
  const storageStore = useStorageStore()
  const message = ref('')
  const actions = {
    async clearCache() {
      const result = await services.cache.clear()
      storageStore.replace((await services.app.getBootstrapSnapshot()).storage)
      message.value = `已清理 ${Math.round(result.clearedBytes / 1_000_000)} MB 缓存`
      return result.clearedBytes
    },
    async logout() {
      await services.auth.logout()
      navigate('/login')
    },
    login() {
      navigate('/login')
    },
  }
  return { vm: computed(() => {
    const usage = storageStore.usage
    const mediaBytes = usage.mediaCacheBytes + usage.separationBytes
    return {
      userName: authStore.user?.displayName ?? '未登录',
      loggedIn: authStore.status === 'authenticated',
      message: message.value,
      mediaStorage: {
        label: '音乐与伴奏缓存',
        sizeLabel: formatSize(mediaBytes),
        widthStyle: ratio(mediaBytes, usage.totalBytes),
      },
      modelStorage: {
        label: '模型文件',
        sizeLabel: formatSize(usage.modelBytes),
        widthStyle: ratio(usage.modelBytes, usage.totalBytes),
      },
      totalStorageLabel: formatSize(usage.totalBytes),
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
