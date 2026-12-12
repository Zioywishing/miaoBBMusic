<script setup lang="ts">
import { UiButton, UiSkeleton } from '@/components/ui'
import { QrCode } from '@lucide/vue'
defineProps<{ status: string; requesting?: boolean; refreshing?: boolean; qrImageUrl: string; errorMessage: string }>()
const emit = defineEmits<{ start: []; poll: [] }>()
</script>
<template>
  <section class="login-page"><h1>登录</h1><div class="qr"><UiSkeleton v-if="requesting" height="100%" label="正在获取登录二维码" /><img v-else-if="qrImageUrl" :src="qrImageUrl" alt="哔哩哔哩登录二维码" /><QrCode v-else aria-hidden="true" /></div><p>使用哔哩哔哩 App 扫码登录</p><p v-if="errorMessage" class="message error" role="alert">{{ errorMessage }}</p><UiButton v-if="!qrImageUrl || status === 'expired'" :loading="requesting" @click="emit('start')">{{ status === 'expired' ? '重新获取二维码' : '获取二维码' }}</UiButton><UiButton v-else class="text-button" :loading="refreshing" @click="emit('poll')">刷新状态</UiButton><a class="skip" href="#/search">稍后登录</a></section>
</template>
<style scoped>
.login-page { min-height: calc(100dvh - 13rem); display: flex; flex-direction: column; align-items: center; justify-content: center; padding-bottom: 8vh; text-align: center; }.login-page h1 { font-size: 1rem; font-weight: 550; }.qr { width: 10rem; height: 10rem; margin: 1.5rem 0 1rem; display: grid; place-items: center; background: #fff; }.qr img { width: 100%; height: 100%; object-fit: contain; }.qr svg { width: 6rem; height: 6rem; color: #ddd; }.login-page > p { font-size: .8rem; color: var(--muted); }.login-page > button { margin-top: 1rem; font-size: .8rem; }.skip { margin-top: 4rem; font-size: .8rem; text-decoration: none; color: var(--muted); }
</style>
