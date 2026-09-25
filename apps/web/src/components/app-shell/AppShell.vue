<script setup lang="ts">
import { Box, FolderHeart, Music2, Search, Settings, UserRound } from '@lucide/vue'
import { RouterLink } from 'vue-router'

defineProps<{ userName: string; loggedIn: boolean }>()

const navItems = [
  { path: '/search', label: '搜索', icon: Search },
  { path: '/favorites', label: '本地收藏', icon: FolderHeart },
  { path: '/models', label: '模型管理', icon: Box },
  { path: '/settings', label: '设置', icon: Settings },
]
</script>

<template>
  <div class="app-shell" data-testid="app-ready">
    <aside class="sidebar">
      <RouterLink class="brand" to="/search" aria-label="miaoBBMusic 首页">
        <span class="brand-mark">M</span><strong>miao<span>BB</span>Music</strong>
      </RouterLink>
      <nav aria-label="主导航">
        <RouterLink v-for="item in navItems" :key="item.path" :to="item.path">
          <component :is="item.icon" :size="20" /><span>{{ item.label }}</span>
        </RouterLink>
      </nav>
      <RouterLink class="account" to="/settings">
        <span class="avatar"><UserRound :size="18" /></span>
        <span><b>{{ userName }}</b><small>{{ loggedIn ? '已登录' : '点击设置后登录' }}</small></span>
      </RouterLink>
    </aside>
    <main class="main-content"><slot /></main>
    <nav class="mobile-nav" aria-label="移动端主导航">
      <RouterLink v-for="item in navItems" :key="item.path" :to="item.path">
        <component :is="item.icon" /><span>{{ item.label }}</span>
      </RouterLink>
    </nav>
    <div class="music-dot" aria-hidden="true"><Music2 /></div>
  </div>
</template>

<style scoped>
.app-shell { min-height: 100vh; }
.sidebar { position: fixed; inset: 0 auto 0 0; z-index: 20; width: 224px; padding: 26px 18px 24px; display: flex; flex-direction: column; background: #fff; border-right: 1px solid var(--line); }
.sidebar .brand { display: flex; align-items: center; gap: 10px; padding: 0 10px 30px; color: var(--ink); text-decoration: none; font-size: 19px; letter-spacing: -.5px; }
.sidebar .brand strong span { color: var(--pink); }
.sidebar .brand-mark { width: 36px; height: 36px; display: grid; place-items: center; flex: 0 0 auto; color: #fff; background: var(--blue); border-radius: 12px 12px 14px 14px; font-weight: 900; transform: rotate(-4deg); box-shadow: 4px 4px 0 var(--yellow); }
.sidebar nav { display: grid; gap: 7px; }
.sidebar nav a { min-height: 44px; display: flex; align-items: center; gap: 13px; padding: 0 14px; color: #556074; border-radius: 13px; text-decoration: none; font-weight: 650; font-size: 15px; }
.sidebar nav a:hover { color: var(--blue); background: #f3f8ff; }
.sidebar nav a.router-link-active { color: #087bf1; background: var(--blue-soft); box-shadow: inset 3px 0 0 var(--blue); }
.sidebar .account { margin-top: auto; min-height: 60px; display: grid; grid-template-columns: auto 1fr; align-items: center; gap: 10px; padding: 10px; color: var(--ink); border: 1px solid var(--line); border-radius: 15px; text-decoration: none; }
.sidebar .account > span:last-child { display: grid; font-size: 14px; }
.sidebar .account small { color: var(--muted); font-size: 12px; }
.sidebar .avatar { width: 36px; height: 36px; display: grid; place-items: center; color: var(--pink); background: var(--pink-soft); border-radius: 50%; }
.main-content { width: calc(100% - 224px); min-height: 100vh; margin-left: 224px; padding: 38px clamp(24px, 4vw, 64px) 120px; }
.mobile-nav, .music-dot { display: none; }

@media (max-width: 750px) {
  .sidebar { display: none; }
  .main-content { width: 100%; min-height: 100vh; margin-left: 0; padding: 5.3333rem 4.2667rem 20rem; }
  .mobile-nav { position: fixed; inset: auto 0 0; z-index: 40; min-height: 15.2rem; display: grid; grid-template-columns: repeat(4, 1fr); gap: 0; padding: 1.6rem 1.6rem 2.1333rem; background: rgb(255 255 255 / 96%); border-top: .1333rem solid var(--line); backdrop-filter: blur(1.8667rem); }
  .mobile-nav a { min-height: 10.6667rem; display: grid; place-items: center; align-content: center; gap: .8rem; padding: 0; border-radius: 2.1333rem; font-size: 2.9333rem; }
  .mobile-nav a :deep(svg) { width: 5.0667rem; height: 5.0667rem; }
  .mobile-nav a.router-link-active { box-shadow: none; }
}
</style>
