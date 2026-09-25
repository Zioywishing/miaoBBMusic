<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted } from 'vue'
import { RouterView, useRoute } from 'vue-router'
import { useAppBootstrap } from '@/app/bootstrap/useAppBootstrap'
import AppShell from '@/components/app-shell/AppShell.vue'
import { useServices } from '@/services/context'
import { useAppStore } from '@/stores/app'
import { useAuthStore } from '@/stores/auth'

const route = useRoute()
const appStore = useAppStore()
const authStore = useAuthStore()
const bootstrap = useAppBootstrap(useServices())
const standalone = computed(() => route.meta.standalone === true)
const bootstrapStarted = bootstrap.start().catch(() => undefined)

onMounted(async () => {
  await bootstrapStarted
})

onBeforeUnmount(bootstrap.stop)
</script>

<template>
  <div v-if="bootstrap.error.value" class="launch-error" role="alert"><span>M</span><h1>应用启动失败</h1><p>请检查网络后重试；若问题持续，请重新启动应用。</p><button @click="bootstrap.refresh">重试</button></div>
  <div v-else-if="!appStore.ready" class="launch-screen" aria-label="正在启动"><span>M</span></div>
  <RouterView v-else-if="standalone" />
  <AppShell v-else :user-name="authStore.user?.displayName ?? '未登录'" :logged-in="authStore.status === 'authenticated'">
    <RouterView />
  </AppShell>
</template>

<style>
:root {
  font-family: "PingFang SC", "Noto Sans SC", "Microsoft YaHei", system-ui, sans-serif;
  color: #101828;
  background: #f5f8fc;
  font-synthesis: none;
  --blue: #168fff;
  --blue-dark: #0878ec;
  --blue-soft: #eaf5ff;
  --pink: #ff2d6f;
  --pink-soft: #fff0f5;
  --yellow: #ffd400;
  --ink: #101828;
  --muted: #667085;
  --faint: #98a2b3;
  --line: #e3eaf3;
  --surface: #fff;
  --radius: 18px;
  --shadow: 0 14px 40px rgb(39 77 135 / 9%);
}
* { box-sizing: border-box; }
html, body, #app { min-width: 320px; min-height: 100%; }
body { margin: 0; min-height: 100vh; background: #f5f8fc; }
button, input, select { font: inherit; }
button, a { -webkit-tap-highlight-color: transparent; }
button { cursor: pointer; }
button:focus-visible, input:focus-visible, select:focus-visible, a:focus-visible { outline: 3px solid rgb(22 143 255 / 28%); outline-offset: 2px; }
button:disabled { cursor: default; opacity: .6; }
h1, h2, h3, p { margin-top: 0; }
.launch-screen { min-height: 100vh; display: grid; place-items: center; background: linear-gradient(145deg, #147ffc, #3159e9 58%, #7a3ee7); }
.launch-screen span { width: 72px; height: 72px; display: grid; place-items: center; color: #fff; background: var(--blue); border-radius: 24px; box-shadow: 9px 9px 0 var(--yellow); font-size: 34px; font-weight: 900; transform: rotate(-5deg); }
.launch-error { min-height: 100vh; display: grid; place-items: center; align-content: center; gap: 12px; padding: 24px; text-align: center; }.launch-error > span { width: 64px; height: 64px; display: grid; place-items: center; color: #fff; background: var(--pink); border-radius: 20px; font-size: 30px; font-weight: 900; }.launch-error h1 { margin: 10px 0 0; }.launch-error p { color: var(--muted); }.launch-error button { min-height: 44px; padding: 0 20px; color: #fff; background: var(--blue); border: 0; border-radius: 12px; font-weight: 800; }

@media (max-width: 750px) {
  :root { font-size: 1vw; --radius: 2.4rem; --shadow: 0 1.8667rem 5.3333rem rgb(39 77 135 / 9%); }
  html, body, #app { min-width: 42.6667rem; }
  button:focus-visible, input:focus-visible, select:focus-visible, a:focus-visible { outline-width: .4rem; outline-offset: .2667rem; }
  .launch-screen span { width: 12.8rem; height: 12.8rem; border-radius: 4.2667rem; box-shadow: 1.6rem 1.6rem 0 var(--yellow); font-size: 6.1333rem; transform: rotate(-5deg); }
  .launch-error { gap: 2.1333rem; padding: 5.3333rem; }.launch-error > span { width: 12.8rem; height: 12.8rem; border-radius: 4.2667rem; font-size: 6.1333rem; }.launch-error h1 { margin: 2.1333rem 0 0; font-size: 5.3333rem; }.launch-error p { font-size: 3.2rem; }.launch-error button { min-height: 10.6667rem; padding: 0 4.2667rem; border-radius: 2.4rem; font-size: 3.4667rem; }
}
</style>
