import { computed, ref } from 'vue'
import type { NativeServices } from '@/services/NativeServices'
import { useAuthStore } from '@/stores/auth'

export function useLoginPage(services: NativeServices, navigate: (path: string) => void) {
  const store = useAuthStore()
  const qrImageUrl = ref('')
  const errorMessage = ref('')
  let pollingTimer = 0

  function stopPolling() {
    if (pollingTimer) window.clearInterval(pollingTimer)
    pollingTimer = 0
  }

  async function poll() {
    try {
      const auth = await services.auth.pollQrLogin()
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
      errorMessage.value = '暂时无法刷新登录状态，请检查网络后重试。'
    }
  }

  const actions = {
    async start() {
      try {
        const qr = await services.auth.startQrLogin()
        errorMessage.value = ''
        qrImageUrl.value = qr.qrResourceId
        store.replace('waiting', null)
        stopPolling()
        pollingTimer = window.setInterval(() => { void poll() }, 2_000)
      } catch {
        errorMessage.value = '登录二维码生成失败，请检查网络后重试。'
      }
    },
    poll,
    async logout() {
      stopPolling()
      const auth = await services.auth.logout()
      store.replace(auth.status, null)
    },
    stop: stopPolling,
  }

  return { vm: computed(() => ({ status: store.status, user: store.user, qrImageUrl: qrImageUrl.value, errorMessage: errorMessage.value })), actions }
}
