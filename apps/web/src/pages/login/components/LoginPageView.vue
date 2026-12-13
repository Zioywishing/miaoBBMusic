<script setup lang="ts">
import { UiButton, UiSkeleton } from '@/components/ui'
import { QrCode } from '@lucide/vue'

defineProps<{
  status: string
  requesting?: boolean
  refreshing?: boolean
  qrImageUrl: string
  errorMessage: string
}>()

const emit = defineEmits<{
  start: []
  poll: []
}>()
</script>

<template>
  <section class="login-page" aria-label="扫码登录">
    <div class="login-card">
      <h1>登录</h1>
      <p class="login-subtitle">使用哔哩哔哩 App 扫码登录</p>

      <div class="qr-frame">
        <div class="qr">
          <UiSkeleton v-if="requesting" height="100%" label="正在获取登录二维码" />
          <img v-else-if="qrImageUrl" :src="qrImageUrl" alt="哔哩哔哩登录二维码" />
          <QrCode v-else aria-hidden="true" />
        </div>
      </div>

      <p v-if="errorMessage" class="message error" role="alert">{{ errorMessage }}</p>

      <div class="login-actions">
        <UiButton
          v-if="!qrImageUrl || status === 'expired'"
          class="primary login-cta"
          :loading="requesting"
          @click="emit('start')"
        >
          {{ status === 'expired' ? '重新获取二维码' : '获取二维码' }}
        </UiButton>
        <UiButton
          v-else
          class="login-cta"
          :loading="refreshing"
          @click="emit('poll')"
        >
          刷新状态
        </UiButton>
      </div>

      <a class="skip" href="#/search">稍后登录</a>
    </div>
  </section>
</template>

<style scoped>
.login-page {
  min-height: calc(100dvh - 12rem);
  display: grid;
  place-items: center;
  padding: 1.5rem 0 6vh;
}

.login-card {
  width: min(100%, 24rem);
  display: flex;
  flex-direction: column;
  align-items: center;
  text-align: center;
  padding: 2rem 1.75rem 1.75rem;
  background: var(--surface-1);
  border: 1px solid var(--border-subtle);
  border-radius: 20px;
  box-shadow: var(--shadow-md);
}

.login-card h1 {
  margin: 0;
  font-size: var(--text-title, 1.25rem);
  font-weight: 600;
  letter-spacing: -0.015em;
  color: var(--ink);
}

.login-subtitle {
  margin: 0.45rem 0 0;
  font-size: var(--text-meta, 0.8125rem);
  color: var(--muted);
}

.qr-frame {
  margin: 1.5rem 0 1.15rem;
  padding: 0.75rem;
  border-radius: var(--radius-md, 12px);
  background: #FFFFFF;
  border: 1px solid var(--border-subtle);
  box-shadow: var(--shadow-sm);
}

.qr {
  width: 10.5rem;
  height: 10.5rem;
  display: grid;
  place-items: center;
  border-radius: 8px;
  overflow: hidden;
  background: #FFFFFF;
}

.qr img {
  display: block;
  width: 100%;
  height: 100%;
  object-fit: contain;
}

.qr svg {
  width: 5.5rem;
  height: 5.5rem;
  color: #D1D5DB;
}

.message.error {
  margin: 0 0 0.75rem;
  padding: 0.5rem 0.85rem;
  border-radius: var(--radius-sm, 10px);
  background: var(--danger-soft);
  color: var(--danger);
  font-size: var(--text-micro, 0.75rem);
  line-height: 1.45;
}

.login-actions {
  display: flex;
  justify-content: center;
  width: 100%;
  margin-top: 0.25rem;
}

.login-cta {
  min-width: 9.5rem;
  min-height: 2.5rem;
  padding: 0.45rem 1.25rem;
  font-size: var(--text-meta, 0.8125rem);
}

.skip {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-height: 2.5rem;
  margin-top: 1.5rem;
  padding: 0 0.85rem;
  border-radius: var(--radius-pill, 999px);
  font-size: var(--text-meta, 0.8125rem);
  text-decoration: none;
  color: var(--muted);
  transition: color var(--motion-duration) var(--motion-easing), background var(--motion-duration) var(--motion-easing);
}

.skip:hover {
  color: var(--ink);
  background: var(--surface-2);
}

@media (max-width: 600px) {
  .login-card {
    padding: 1.75rem 1.25rem 1.5rem;
  }
  .login-cta,
  .skip {
    min-height: 2.75rem;
  }
}
</style>
