<script setup lang="ts">
import { Settings, Play } from '@lucide/vue'
import { RouterLink } from 'vue-router'
defineProps<{ hasPlayer?: boolean; immersive?: boolean }>()
</script>
<template>
  <div class="shell" :class="{ immersive }" data-testid="app-ready">
    <header class="topbar" :inert="immersive" :aria-hidden="immersive">
      <nav aria-label="主导航"><RouterLink to="/search">搜索</RouterLink><RouterLink to="/favorites">收藏</RouterLink></nav>
      <div class="utilities"><RouterLink to="/player" class="icon-link" :class="{ unavailable: !hasPlayer }" :tabindex="hasPlayer ? undefined : -1" :aria-hidden="!hasPlayer" aria-label="返回播放"><Play /></RouterLink><RouterLink to="/settings" class="icon-link" aria-label="设置"><Settings /></RouterLink></div>
    </header>
    <main class="content"><slot /></main>
  </div>
</template>
<style scoped>
.shell { --bar-height: 5rem; height: 100svh; overflow: hidden; background: var(--surface); }
.shell.immersive { background: transparent; } .shell.immersive > .topbar { visibility: hidden; }
.topbar { height: var(--bar-height); max-width: 78rem; margin: auto; padding: 0 2.5rem; display: grid; grid-template-columns: auto 1fr; align-items: center; }
.wordmark { font-size: .85rem; font-weight: 650; text-decoration: none; letter-spacing: -.025em; justify-self: start; }
nav { display: flex; gap: 2rem; }nav a { position: relative; padding: .7rem 0; font-size: .85rem; text-decoration: none; color: var(--muted); transition: color var(--motion-duration) var(--motion-easing); }nav a.router-link-active { color: var(--ink); }nav a::after { content: ''; position: absolute; bottom: .25rem; left: .2rem; right: .2rem; height: 1px; background: var(--ink); transform: scaleX(0); transform-origin: center; transition: transform var(--motion-duration) var(--motion-easing); }nav a.router-link-active::after { transform: scaleX(1); }
.utilities { display: flex; justify-content: flex-end; gap: .25rem; }.icon-link { display: grid; place-items: center; width: 2.5rem; height: 2.5rem; border-radius: .25rem; }.icon-link:hover { background: var(--soft); }
.content { position: relative; width: 100%; height: calc(100% - var(--bar-height)); }
.unavailable { visibility: hidden; pointer-events: none; }
@media (max-width: 750px) { .shell { --bar-height: 4rem; }.topbar { padding: 0 1.25rem; grid-template-columns: auto 1fr; gap: 1.25rem; }.wordmark { font-size: .75rem; }nav { gap: 1.25rem; }nav a { font-size: .8rem; }.utilities { gap: 0; }.icon-link { width: 2rem; } }
</style>
