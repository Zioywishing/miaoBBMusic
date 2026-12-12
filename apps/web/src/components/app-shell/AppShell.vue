<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { Bookmark, Clock, Home, Play, Radio, Search, Settings, User } from '@lucide/vue'
import { RouterLink, useRoute } from 'vue-router'
import { useSettingsStore } from '@/stores/settings'
import type { MobileNavPosition } from '@/types/app'

const props = withDefaults(defineProps<{
  hasPlayer?: boolean
  miniPlayerVisible?: boolean
  immersive?: boolean
  authenticated?: boolean
  userName?: string
  userAvatarUrl?: string
  userId?: string
  mobileNavPosition?: MobileNavPosition
}>(), {
  hasPlayer: false,
  miniPlayerVisible: false,
  immersive: false,
  authenticated: false,
  userName: '',
  userAvatarUrl: '',
  userId: '',
  mobileNavPosition: 'auto',
})

const route = useRoute()
const settingsStore = useSettingsStore()
const avatarBroken = ref(false)

watch(
  () => props.userAvatarUrl,
  () => {
    avatarBroken.value = false
  },
)

const navModeClass = computed(() => `nav-mode-${props.mobileNavPosition}`)

const hideBottomNav = computed(
  () =>
    props.immersive
    || props.mobileNavPosition === 'top'
    || route.meta.mediaEntry === true
    || route.meta.player === true
    || route.path.startsWith('/video/')
    || route.path.startsWith('/player')
    || route.path === '/login',
)

const bottomNavColsClass = computed(() => (settingsStore.showFollowingNav ? 'cols-5' : 'cols-4'))

const mobileTitle = computed(() => {
  if (route.path === '/home') return 'Miao'
  if (route.path === '/following') return '动态'
  if (route.path === '/search') return '搜索'
  if (route.path === '/history') return '历史'
  if (route.path === '/favorites') return '收藏'
  if (route.path === '/settings') return '设置'
  if (route.path === '/plugins') return '扩展插件'
  if (route.path.startsWith('/space/')) return 'UP 主空间'
  if (route.path.startsWith('/video/')) return '视频'
  return 'Miao'
})

const isWordmark = computed(() => mobileTitle.value === 'Miao')

const authTarget = computed(() => {
  if (!props.authenticated) return '/login'
  const uid = props.userId.trim()
  return uid ? `/space/${encodeURIComponent(uid)}` : '/settings'
})

const authAriaLabel = computed(() => {
  if (!props.authenticated) return '登录 B 站账号'
  return props.userName ? `个人空间：${props.userName}` : '个人空间'
})

const userInitial = computed(() => {
  const trimmed = props.userName.trim()
  return trimmed ? trimmed.charAt(0).toUpperCase() : ''
})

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
  <div
    class="shell"
    :class="[
      navModeClass,
      {
        immersive,
        'has-mini-player': miniPlayerVisible,
        'has-bottom-nav': !hideBottomNav,
      },
    ]"
    data-testid="app-ready"
  >
    <header class="topbar" :inert="immersive" :aria-hidden="immersive">
      <div class="mobile-title" :class="{ 'is-wordmark': isWordmark }">{{ mobileTitle }}</div>
      <nav class="top-nav" aria-label="主导航">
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
        <RouterLink
          :to="authTarget"
          class="icon-link auth-link"
          :class="{ 'is-authenticated': authenticated }"
          :aria-label="authAriaLabel"
          data-testid="topbar-auth-link"
        >
          <span v-if="authenticated" class="auth-avatar">
            <img
              v-if="userAvatarUrl && !avatarBroken"
              :src="userAvatarUrl"
              alt=""
              aria-hidden="true"
              @error="avatarBroken = true"
            />
            <span v-else-if="userInitial" class="auth-initial" aria-hidden="true">{{ userInitial }}</span>
            <User v-else aria-hidden="true" />
            <span class="auth-dot" aria-hidden="true" />
          </span>
          <User v-else aria-hidden="true" />
        </RouterLink>
        <RouterLink to="/settings" class="icon-link" aria-label="设置"><Settings /></RouterLink>
      </div>
    </header>

    <main class="content"><slot /></main>

    <nav
      v-if="mobileNavPosition !== 'top'"
      class="bottom-nav"
      :class="[bottomNavColsClass, { 'is-hidden': hideBottomNav }]"
      :inert="hideBottomNav"
      :aria-hidden="hideBottomNav"
      aria-label="底部主导航"
      data-testid="phone-bottom-nav"
    >
      <RouterLink
        to="/home"
        class="bottom-tab"
        :tabindex="hideBottomNav ? -1 : undefined"
        @click="onHomeClick"
      >
        <Home aria-hidden="true" />
        <span>首页</span>
      </RouterLink>
      <RouterLink
        v-if="settingsStore.showFollowingNav"
        to="/following"
        class="bottom-tab"
        :tabindex="hideBottomNav ? -1 : undefined"
        @click="onFollowingClick"
      >
        <Radio aria-hidden="true" />
        <span>动态</span>
      </RouterLink>
      <RouterLink
        to="/search"
        class="bottom-tab"
        :tabindex="hideBottomNav ? -1 : undefined"
      >
        <Search aria-hidden="true" />
        <span>搜索</span>
      </RouterLink>
      <RouterLink
        to="/history"
        class="bottom-tab"
        :tabindex="hideBottomNav ? -1 : undefined"
      >
        <Clock aria-hidden="true" />
        <span>历史</span>
      </RouterLink>
      <RouterLink
        to="/favorites"
        class="bottom-tab"
        :tabindex="hideBottomNav ? -1 : undefined"
      >
        <Bookmark aria-hidden="true" />
        <span>收藏</span>
      </RouterLink>
    </nav>

    <slot name="overlay" />
  </div>
</template>
<style scoped>
.shell {
  --bar-height: 4.5rem;
  --bottom-nav-offset: 0px;
  --mini-player-offset: 0px;
  --mini-player-safe-bottom: env(safe-area-inset-bottom, 0px);
  --bottom-chrome-offset: calc(var(--bottom-nav-offset) + var(--mini-player-offset));
  height: 100svh;
  overflow: hidden;
  background: var(--surface);
}
.shell.has-mini-player {
  --mini-player-offset: calc(3.5rem + env(safe-area-inset-bottom, 0px));
}
.shell.immersive { background: transparent; }
.shell.immersive > .topbar { visibility: hidden; }
.topbar { height: var(--bar-height); max-width: 78rem; margin: auto; padding: 0 2.5rem; display: grid; grid-template-columns: minmax(0, 1fr) auto; align-items: center; gap: 1rem; }
.mobile-title { display: none; min-width: 0; font-size: .95rem; font-weight: 600; color: var(--ink); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.mobile-title.is-wordmark { font-size: .98rem; letter-spacing: -.02em; }
.top-nav { display: flex; align-items: center; gap: 1.5rem; min-width: 0; }
.top-nav a { position: relative; display: inline-flex; align-items: center; justify-content: center; min-width: 2.5rem; min-height: 2.5rem; padding: .5rem .35rem; font-size: .86rem; font-weight: 450; text-decoration: none; color: var(--muted); white-space: nowrap; flex-shrink: 0; border-radius: .25rem; transition: color var(--motion-duration) var(--motion-easing), background var(--motion-duration) var(--motion-easing), opacity var(--motion-duration) var(--motion-easing); }
.top-nav a:hover { color: var(--ink); }
.top-nav a:active { background: var(--soft); opacity: .78; }
.top-nav a.router-link-active { color: var(--ink); font-weight: 600; }
.top-nav a::after { content: ''; position: absolute; bottom: .25rem; left: .35rem; right: .35rem; height: 1.5px; background: var(--ink); transform: scaleX(0); transform-origin: center; transition: transform var(--motion-duration) var(--motion-easing); }
.top-nav a.router-link-active::after { transform: scaleX(1); }
.utilities { display: flex; justify-content: flex-end; align-items: center; gap: .25rem; flex-shrink: 0; }
.icon-link { display: grid; place-items: center; width: 2.5rem; height: 2.5rem; border-radius: .25rem; color: var(--muted); transition: color var(--motion-duration) var(--motion-easing), background var(--motion-duration) var(--motion-easing), opacity var(--motion-duration) var(--motion-easing); }
.icon-link:hover { background: var(--soft); color: var(--ink); }
.icon-link:active { background: var(--soft); opacity: .78; }
.icon-link.router-link-active { color: var(--ink); }
.auth-avatar { position: relative; display: grid; place-items: center; width: 1.375rem; height: 1.375rem; border-radius: 50%; border: 1px solid var(--line); background: var(--soft); color: var(--ink); overflow: visible; }
.auth-avatar img { display: block; width: 100%; height: 100%; border-radius: 50%; object-fit: cover; }
.auth-initial { font-size: .68rem; font-weight: 600; line-height: 1; }
.auth-dot { position: absolute; right: -1px; bottom: -1px; width: 5px; height: 5px; border-radius: 50%; background: var(--ink); border: 1px solid var(--surface); }
.content { position: relative; width: 100%; height: calc(100% - var(--bar-height)); }
.unavailable { visibility: hidden; pointer-events: none; }

.bottom-nav {
  display: none;
  position: fixed;
  left: 0;
  right: 0;
  bottom: 0;
  z-index: 35;
  height: calc(3.25rem + env(safe-area-inset-bottom, 0px));
  padding-bottom: env(safe-area-inset-bottom, 0px);
  background: var(--surface);
  border-top: 1px solid var(--line);
  transition: transform var(--motion-duration) var(--motion-easing), opacity var(--motion-duration) var(--motion-easing);
}
.bottom-nav.cols-4 { grid-template-columns: repeat(4, minmax(0, 1fr)); }
.bottom-nav.cols-5 { grid-template-columns: repeat(5, minmax(0, 1fr)); }
.bottom-nav.is-hidden {
  transform: translateY(100%);
  opacity: 0;
  pointer-events: none;
}
.bottom-tab {
  position: relative;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: .18rem;
  min-height: 3.25rem;
  padding: .25rem 0;
  color: var(--muted);
  text-decoration: none;
  transition: color var(--motion-duration) var(--motion-easing), background var(--motion-duration) var(--motion-easing), opacity var(--motion-duration) var(--motion-easing);
}
.bottom-tab svg { width: 1.15rem; height: 1.15rem; stroke-width: 1.6; }
.bottom-tab span { font-size: .66rem; line-height: 1.1; font-weight: 450; white-space: nowrap; }
.bottom-tab:active { background: var(--soft); opacity: .78; }
.bottom-tab.router-link-active { color: var(--ink); }
.bottom-tab.router-link-active span { font-weight: 600; }
.bottom-tab::before {
  content: '';
  position: absolute;
  top: -1px;
  left: 50%;
  width: 1.25rem;
  height: 1.5px;
  background: var(--ink);
  transform: translateX(-50%) scaleX(0);
  transform-origin: center;
  transition: transform var(--motion-duration) var(--motion-easing);
}
.bottom-tab.router-link-active::before { transform: translateX(-50%) scaleX(1); }

@media (max-height: 760px) and (min-width: 751px) {
  .shell { --bar-height: 3.5rem; }
}
@media (max-width: 750px) {
  .shell { --bar-height: 3.75rem; }
  .topbar { padding: 0 1.25rem; gap: .75rem; }
  .top-nav { gap: .75rem; }
  .top-nav a { font-size: .82rem; }
  .utilities { gap: .1rem; }
  .icon-link { width: 2.75rem; height: 2.75rem; }

  .shell.nav-mode-bottom { --bar-height: 3rem; }
  .shell.nav-mode-bottom.has-bottom-nav {
    --bottom-nav-offset: calc(3.25rem + env(safe-area-inset-bottom, 0px));
    --mini-player-safe-bottom: 0px;
  }
  .shell.nav-mode-bottom.has-bottom-nav.has-mini-player {
    --mini-player-offset: 3.5rem;
  }
  .shell.nav-mode-bottom .topbar { padding: 0 1rem; }
  .shell.nav-mode-bottom .top-nav { display: none; }
  .shell.nav-mode-bottom .mobile-title { display: block; }
  .shell.nav-mode-bottom .bottom-nav { display: grid; }
}
@media (max-width: 600px) {
  .shell.nav-mode-auto { --bar-height: 3rem; }
  .shell.nav-mode-auto.has-bottom-nav {
    --bottom-nav-offset: calc(3.25rem + env(safe-area-inset-bottom, 0px));
    --mini-player-safe-bottom: 0px;
  }
  .shell.nav-mode-auto.has-bottom-nav.has-mini-player {
    --mini-player-offset: 3.5rem;
  }
  .shell.nav-mode-auto .topbar { padding: 0 1rem; }
  .shell.nav-mode-auto .top-nav { display: none; }
  .shell.nav-mode-auto .mobile-title { display: block; }
  .shell.nav-mode-auto .bottom-nav { display: grid; }
}
@media (max-width: 520px) {
  .unavailable { display: none; }
}
@media (max-width: 420px) {
  .shell.nav-mode-top .topbar { padding: 0 .75rem; gap: .4rem; }
  .shell.nav-mode-top .auth-link { display: none; }
  .shell.nav-mode-top .top-nav { gap: .35rem; }
  .shell.nav-mode-top .top-nav a { font-size: .8rem; min-width: 2.25rem; min-height: 2.75rem; padding: .5rem .25rem; }
}
@media (max-width: 360px) {
  .shell.nav-mode-auto .topbar,
  .shell.nav-mode-bottom .topbar { padding: 0 .85rem; }
}
@media (max-width: 350px) {
  .shell.nav-mode-top .topbar { padding: 0 .5rem; gap: .25rem; }
  .shell.nav-mode-top .top-nav { gap: .2rem; }
  .shell.nav-mode-top .top-nav a { font-size: .76rem; min-width: 2.25rem; min-height: 2.75rem; padding: .5rem .2rem; }
}
@media (prefers-reduced-motion: reduce) {
  .bottom-nav,
  .bottom-tab,
  .bottom-tab::before { transition: none; }
}
</style>
