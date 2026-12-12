import { computed, ref } from 'vue'
import type { NativeServices } from '@/services/NativeServices'
import { useAuthStore } from '@/stores/auth'

export function useLoginPage(services: NativeServices, navigate: (path: string) => void) {
  const store = useAuthStore()
  const qrImageUrl = ref('')
  const errorMessage = ref('')
  const requesting = ref(false), refreshing = ref(false)
  let pollingTimer = 0
  let generation = 0, disposed = false, polling = false

  function stopPolling() {
    if (pollingTimer) window.clearInterval(pollingTimer)
    pollingTimer = 0
  }

  async function poll() {
    if (disposed || polling) return
    const current = generation
    polling = true; refreshing.value = true
    try {
      const auth = await services.auth.pollQrLogin()
      if (disposed || current !== generation) return
      errorMessage.value = ''
      store.replace(auth.status, auth.user)
      if (auth.status === 'authenticated') {
        stopPolling()
        navigate('/search')
      } else if (auth.status === 'expired') {
        stopPolling()
        qrImageUrl.value = ''
        errorMessage.value = '登录二维码已过期，请重新获取。'
      }
    } catch {
      if (disposed || current !== generation) return
      errorMessage.value = '暂时无法刷新登录状态，请检查网络后重试。'
    } finally { polling = false; refreshing.value = false }
  }

  const actions = {
    async start() {
      if (disposed || requesting.value) return
      requesting.value = true; errorMessage.value = ''
      const current = ++generation
      stopPolling()
      try {
        const qr = await services.auth.startQrLogin()
        if (disposed || current !== generation) return
        errorMessage.value = ''
        qrImageUrl.value = qr.qrResourceId
        store.replace('waiting', null)
        stopPolling()
        pollingTimer = window.setInterval(() => { void poll() }, 2_000)
      } catch {
        if (disposed || current !== generation) return
        errorMessage.value = '登录二维码生成失败，请检查网络后重试。'
      } finally { if (current === generation) requesting.value = false }
    },
    poll,
    async logout() {
      stopPolling()
      const auth = await services.auth.logout()
      store.replace(auth.status, null)
    },
    stop() { disposed = true; generation++; stopPolling() },
  }

  return { vm: computed(() => ({ status: store.status, requesting: requesting.value, refreshing: refreshing.value, user: store.user, qrImageUrl: qrImageUrl.value, errorMessage: errorMessage.value })), actions }
}
