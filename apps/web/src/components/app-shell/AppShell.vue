<script setup lang="ts">
import { Play, Settings } from '@lucide/vue'
import { RouterLink, useRoute } from 'vue-router'
import { useSettingsStore } from '@/stores/settings'

defineProps<{
  hasPlayer?: boolean
  miniPlayerVisible?: boolean
  immersive?: boolean
}>()

const route = useRoute()
const settingsStore = useSettingsStore()

function onHomeClick() {
  if (route.path === '/home') {
    window.dispatchEvent(new CustomEvent('miaomusic:home-reclick'))
  }
}

function onFollowingClick() {
  if (route.path === '/following') {
    window.dispatchEvent(new CustomEvent('miaomusic:following-reclick'))
  }
}
</script>
<template>
  <div class="shell" :class="{ immersive, 'has-mini-player': miniPlayerVisible }" data-testid="app-ready">
    <header class="topbar" :inert="immersive" :aria-hidden="immersive">
      <nav aria-label="主导航">
        <RouterLink to="/home" @click="onHomeClick">首页</RouterLink>
        <RouterLink v-if="settingsStore.showFollowingNav" to="/following" @click="onFollowingClick">动态</RouterLink>
        <RouterLink to="/search">搜索</RouterLink>
        <RouterLink to="/history">历史</RouterLink>
        <RouterLink to="/favorites">收藏</RouterLink>
      </nav>
      <div class="utilities">
        <RouterLink
          to="/player"
          class="icon-link"
          :class="{ unavailable: !hasPlayer || miniPlayerVisible }"
          :tabindex="hasPlayer && !miniPlayerVisible ? undefined : -1"
          :aria-hidden="!hasPlayer || miniPlayerVisible"
          aria-label="返回播放"
        >
          <Play />
        </RouterLink>
        <RouterLink to="/settings" class="icon-link" aria-label="设置"><Settings /></RouterLink>
      </div>
    </header>
    <main class="content"><slot /></main>
    <slot name="overlay" />
  </div>
</template>
<style scoped>
.shell { --bar-height: 4.5rem; --mini-player-offset: 0px; height: 100svh; overflow: hidden; background: var(--surface); }
.shell.has-mini-player { --mini-player-offset: calc(4rem + env(safe-area-inset-bottom, 0px)); }
.shell.immersive { background: transparent; }
.shell.immersive > .topbar { visibility: hidden; }
.topbar { height: var(--bar-height); max-width: 78rem; margin: auto; padding: 0 2.5rem; display: grid; grid-template-columns: minmax(0, 1fr) auto; align-items: center; gap: 1rem; }
nav { display: flex; align-items: center; gap: 1.5rem; min-width: 0; }
nav a { position: relative; display: inline-flex; align-items: center; justify-content: center; min-width: 2.5rem; min-height: 2.5rem; padding: .5rem .35rem; font-size: .86rem; font-weight: 450; text-decoration: none; color: var(--muted); white-space: nowrap; flex-shrink: 0; border-radius: .25rem; transition: color var(--motion-duration) var(--motion-easing), background var(--motion-duration) var(--motion-easing), opacity var(--motion-duration) var(--motion-easing); }
nav a:hover { color: var(--ink); }
nav a:active { background: var(--soft); opacity: .78; }
nav a.router-link-active { color: var(--ink); font-weight: 600; }
nav a::after { content: ''; position: absolute; bottom: .25rem; left: .35rem; right: .35rem; height: 1.5px; background: var(--ink); transform: scaleX(0); transform-origin: center; transition: transform var(--motion-duration) var(--motion-easing); }
nav a.router-link-active::after { transform: scaleX(1); }
.utilities { display: flex; justify-content: flex-end; gap: .25rem; flex-shrink: 0; }
.icon-link { display: grid; place-items: center; width: 2.5rem; height: 2.5rem; border-radius: .25rem; color: var(--muted); transition: color var(--motion-duration) var(--motion-easing), background var(--motion-duration) var(--motion-easing), opacity var(--motion-duration) var(--motion-easing); }
.icon-link:hover { background: var(--soft); color: var(--ink); }
.icon-link:active { background: var(--soft); opacity: .78; }
.icon-link.router-link-active { color: var(--ink); }
.content { position: relative; width: 100%; height: calc(100% - var(--bar-height)); }
.unavailable { visibility: hidden; pointer-events: none; }
@media (max-height: 760px) and (min-width: 751px) {
  .shell { --bar-height: 3.5rem; }
}
@media (max-width: 750px) {
  .shell { --bar-height: 3.75rem; }
  .topbar { padding: 0 1.25rem; gap: .75rem; }
  nav { gap: .75rem; }
  nav a { font-size: .82rem; }
  .utilities { gap: 0; }
  .icon-link { width: 2.75rem; height: 2.75rem; }
}
@media (max-width: 520px) {
  .unavailable { display: none; }
}
@media (max-width: 420px) {
  .topbar { padding: 0 .75rem; gap: .4rem; }
  nav { gap: .35rem; }
  nav a { font-size: .8rem; min-width: 2.25rem; min-height: 2.75rem; padding: .5rem .25rem; }
}
@media (max-width: 350px) {
  .topbar { padding: 0 .5rem; gap: .25rem; }
  nav { gap: .2rem; }
  nav a { font-size: .76rem; min-width: 2.25rem; min-height: 2.75rem; padding: .5rem .2rem; }
}
</style>
