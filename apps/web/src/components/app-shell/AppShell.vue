<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { Bell, Bookmark, Clock, Download, Flame, Home, LayoutGrid, Play, Radio, Search, Settings, Tv, User, X } from '@lucide/vue'
import { RouterLink, useRoute } from 'vue-router'
import { useSettingsStore } from '@/stores/settings'
import type { MobileNavPosition } from '@/types/app'
import { scrollElementWithinContainer } from '@/utils/scrollSurface'

const props = withDefaults(defineProps<{
  hasPlayer?: boolean
  miniPlayerVisible?: boolean
  immersive?: boolean
  authenticated?: boolean
  userName?: string
  userAvatarUrl?: string
  userId?: string
  mobileNavPosition?: MobileNavPosition
  sessionExpired?: boolean
  unreadMessagesCount?: number
}>(), {
  hasPlayer: false,
  miniPlayerVisible: false,
  immersive: false,
  authenticated: false,
  userName: '',
  userAvatarUrl: '',
  userId: '',
  mobileNavPosition: 'auto',
  sessionExpired: false,
  unreadMessagesCount: 0,
})

const emit = defineEmits<{
  dismissSessionExpired: []
}>()

const route = useRoute()
const settingsStore = useSettingsStore()
const avatarBroken = ref(false)
const topNavRef = ref<HTMLElement | null>(null)
const topNavOverflowLeft = ref(false)
const topNavOverflowRight = ref(false)
const moreMenuRef = ref<HTMLElement | null>(null)
const moreTriggerRef = ref<HTMLButtonElement | null>(null)
const moreMenuOpen = ref(false)

let topNavObserver: ResizeObserver | null = null

watch(
  () => props.userAvatarUrl,
  () => {
    avatarBroken.value = false
  },
)

const navModeClass = computed(() => `nav-mode-${props.mobileNavPosition}`)
const showExpiryBanner = computed(() => Boolean(props.sessionExpired && !props.immersive))

const hideBottomNav = computed(
  () =>
    props.immersive
    || props.mobileNavPosition === 'top'
    || route.meta.mediaEntry === true
    || route.meta.player === true
    || route.path.startsWith('/video/')
    || route.path.startsWith('/player')
    || route.path.startsWith('/live/')
    || route.path === '/login',
)

const bottomNavColsClass = computed(() => (settingsStore.showFollowingNav ? 'cols-5' : 'cols-4'))

const mobileOptinCount = computed(
  () =>
    Number(settingsStore.showRankingNav)
    + Number(settingsStore.showLiveNav)
    + Number(settingsStore.showDownloadsNav)
    + Number(settingsStore.showMessagesNav),
)

// On narrow phone bottom-nav mode, fold >= 2 optional topbar entries into a single
// popover trigger so .utilities never exceeds 3 buttons ([更多] + [头像] + [设置]).
// In classic top-nav mode (mobileNavPosition === 'top'), .top-nav shares the single
// topbar row with .utilities on phones, so fold opt-ins whenever >= 1 is enabled.
const collapseMobileOptins = computed(() =>
  props.mobileNavPosition === 'top' ? mobileOptinCount.value >= 1 : mobileOptinCount.value >= 2,
)

const isMobileOptinRoute = computed(
  () =>
    route.path === '/ranking'
    || route.path === '/live'
    || route.path.startsWith('/live/')
    || route.path === '/downloads'
    || route.path === '/messages',
)

const moreOptinsAriaLabel = computed(() =>
  settingsStore.showMessagesNav && props.unreadMessagesCount > 0 ? '更多入口（有新消息）' : '更多入口',
)

const mobileTitle = computed(() => {
  if (route.path === '/home') return 'Miao'
  if (route.path === '/following') return '动态'
  if (route.path === '/search') return '搜索'
  if (route.path === '/history') return '历史'
  if (route.path === '/favorites') return '收藏'
  if (route.path === '/messages') return '消息'
  if (route.path === '/ranking') return '排行榜'
  if (route.path === '/live') return '直播'
  if (route.path.startsWith('/live/')) return '直播间'
  if (route.path === '/downloads') return '离线缓存'
  if (route.path === '/settings') return '设置'
  if (route.path === '/plugins' || route.path.startsWith('/plugins/')) return '扩展插件'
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

function updateTopNavOverflow() {
  const el = topNavRef.value
  if (!el || el.clientWidth === 0) {
    topNavOverflowLeft.value = false
    topNavOverflowRight.value = false
    return
  }
  const maxScroll = el.scrollWidth - el.clientWidth
  if (maxScroll <= 2) {
    topNavOverflowLeft.value = false
    topNavOverflowRight.value = false
    return
  }
  topNavOverflowLeft.value = el.scrollLeft > 2
  topNavOverflowRight.value = el.scrollLeft < maxScroll - 2
}

function onTopNavWheel(event: WheelEvent) {
  const el = topNavRef.value
  if (!el || el.scrollWidth <= el.clientWidth + 2) return
  if (Math.abs(event.deltaY) > Math.abs(event.deltaX)) {
    el.scrollLeft += event.deltaY
    event.preventDefault()
    updateTopNavOverflow()
  }
}

function toggleMoreMenu() {
  moreMenuOpen.value = !moreMenuOpen.value
}

function closeMoreMenu() {
  moreMenuOpen.value = false
}

function onDocumentPointerDown(event: PointerEvent) {
  if (!moreMenuOpen.value) return
  const target = event.target as Node | null
  if (target && moreMenuRef.value?.contains(target)) return
  moreMenuOpen.value = false
}

function onDocumentKeydown(event: KeyboardEvent) {
  if (!moreMenuOpen.value) return
  if (event.key === 'Escape') {
    event.preventDefault()
    moreMenuOpen.value = false
    moreTriggerRef.value?.focus()
  }
}

watch(moreMenuOpen, (open) => {
  if (typeof document === 'undefined') return
  if (open) {
    document.addEventListener('pointerdown', onDocumentPointerDown)
    document.addEventListener('keydown', onDocumentKeydown)
  } else {
    document.removeEventListener('pointerdown', onDocumentPointerDown)
    document.removeEventListener('keydown', onDocumentKeydown)
  }
})

watch(
  [() => route.fullPath, collapseMobileOptins, () => props.immersive],
  async () => {
    moreMenuOpen.value = false
    await nextTick()
    const el = topNavRef.value
    if (el && el.scrollWidth > el.clientWidth + 2) {
      const activeLink = el.querySelector<HTMLElement>('a.router-link-active')
      scrollElementWithinContainer(activeLink, el, { inline: 'nearest' })
    }
    updateTopNavOverflow()
  },
)

watch(
  [
    () => settingsStore.showFollowingNav,
    () => settingsStore.showRankingNav,
    () => settingsStore.showLiveNav,
    () => settingsStore.showDownloadsNav,
    () => settingsStore.showMessagesNav,
    () => props.mobileNavPosition,
    () => props.hasPlayer,
    () => props.miniPlayerVisible,
  ],
  async () => {
    await nextTick()
    updateTopNavOverflow()
  },
)

onMounted(() => {
  updateTopNavOverflow()
  if (typeof window !== 'undefined') {
    window.addEventListener('resize', updateTopNavOverflow, { passive: true })
  }
  if (typeof ResizeObserver !== 'undefined' && topNavRef.value) {
    topNavObserver = new ResizeObserver(() => updateTopNavOverflow())
    topNavObserver.observe(topNavRef.value)
  }
})

onBeforeUnmount(() => {
  if (typeof document !== 'undefined') {
    document.removeEventListener('pointerdown', onDocumentPointerDown)
    document.removeEventListener('keydown', onDocumentKeydown)
  }
  if (typeof window !== 'undefined') {
    window.removeEventListener('resize', updateTopNavOverflow)
  }
  topNavObserver?.disconnect()
  topNavObserver = null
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
        'has-expiry-banner': showExpiryBanner,
      },
    ]"
    data-testid="app-ready"
  >
    <header class="topbar" :inert="immersive" :aria-hidden="immersive">
      <div class="topbar-inner">
        <RouterLink to="/home" class="brand-lockup" aria-label="MiaoBili 首页" @click="onHomeClick">
          <span class="brand-mark" aria-hidden="true">
            <svg viewBox="0 0 24 24" fill="none">
              <path
                d="M7.5 4.2 9.9 6.6M16.5 4.2 14.1 6.6"
                stroke="currentColor"
                stroke-width="1.75"
                stroke-linecap="round"
                stroke-linejoin="round"
              />
              <rect
                x="3.5"
                y="6.75"
                width="17"
                height="13"
                rx="3.75"
                stroke="currentColor"
                stroke-width="1.75"
              />
              <path
                d="M10.4 10.65 14.85 13.25 10.4 15.85V10.65Z"
                fill="currentColor"
              />
            </svg>
          </span>
          <span class="brand-wordmark">MiaoBili</span>
        </RouterLink>

        <div class="mobile-title" :class="{ 'is-wordmark': isWordmark }">{{ mobileTitle }}</div>

        <nav
          ref="topNavRef"
          class="top-nav"
          :class="{
            'is-overflow-left': topNavOverflowLeft,
            'is-overflow-right': topNavOverflowRight,
            'has-left-fade': topNavOverflowLeft,
            'has-right-fade': topNavOverflowRight,
          }"
          aria-label="主导航"
          data-scroll-surface="x"
          @scroll.passive="updateTopNavOverflow"
          @wheel="onTopNavWheel"
        >
          <RouterLink to="/home" @click="onHomeClick">首页</RouterLink>
          <RouterLink v-if="settingsStore.showFollowingNav" to="/following" @click="onFollowingClick">动态</RouterLink>
          <RouterLink to="/search">搜索</RouterLink>
          <RouterLink to="/history">历史</RouterLink>
          <RouterLink to="/favorites">收藏</RouterLink>
          <RouterLink
            v-if="settingsStore.showRankingNav"
            to="/ranking"
            :class="{ 'is-folded-mobile': collapseMobileOptins }"
            data-testid="topnav-ranking-link"
          >排行榜</RouterLink>
          <RouterLink
            v-if="settingsStore.showLiveNav"
            to="/live"
            :class="{ 'is-folded-mobile': collapseMobileOptins }"
            data-testid="topnav-live-link"
          >直播</RouterLink>
          <RouterLink
            v-if="settingsStore.showDownloadsNav"
            to="/downloads"
            :class="{ 'is-folded-mobile': collapseMobileOptins }"
            data-testid="topnav-downloads-link"
          >缓存</RouterLink>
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

          <div v-if="collapseMobileOptins" ref="moreMenuRef" class="mobile-more-wrap">
            <button
              ref="moreTriggerRef"
              type="button"
              class="icon-link mobile-more-trigger"
              :class="{ 'is-active': moreMenuOpen || isMobileOptinRoute }"
              :aria-expanded="moreMenuOpen"
              aria-haspopup="menu"
              :aria-label="moreOptinsAriaLabel"
              data-testid="topbar-more-optins"
              @click="toggleMoreMenu"
            >
              <span class="messages-icon-wrap">
                <LayoutGrid aria-hidden="true" />
                <span
                  v-if="settingsStore.showMessagesNav && unreadMessagesCount > 0"
                  class="messages-unread-dot"
                  data-testid="topbar-more-unread-dot"
                  aria-hidden="true"
                />
              </span>
            </button>
            <div
              v-show="moreMenuOpen"
              class="mobile-more-menu"
              role="menu"
              aria-label="更多入口"
              :aria-hidden="!moreMenuOpen"
              :inert="!moreMenuOpen"
              data-testid="topbar-more-menu"
            >
              <RouterLink
                v-if="settingsStore.showRankingNav"
                to="/ranking"
                class="mobile-more-item"
                role="menuitem"
                data-testid="topbar-ranking-link"
                @click="closeMoreMenu"
              >
                <Flame aria-hidden="true" />
                <span>排行榜</span>
              </RouterLink>
              <RouterLink
                v-if="settingsStore.showLiveNav"
                to="/live"
                class="mobile-more-item"
                role="menuitem"
                data-testid="topbar-live-link"
                @click="closeMoreMenu"
              >
                <Tv aria-hidden="true" />
                <span>直播</span>
              </RouterLink>
              <RouterLink
                v-if="settingsStore.showDownloadsNav"
                to="/downloads"
                class="mobile-more-item"
                role="menuitem"
                data-testid="topbar-downloads-link"
                @click="closeMoreMenu"
              >
                <Download aria-hidden="true" />
                <span>离线缓存</span>
              </RouterLink>
              <RouterLink
                v-if="settingsStore.showMessagesNav"
                to="/messages"
                class="mobile-more-item"
                role="menuitem"
                data-testid="mobile-more-messages-link"
                @click="closeMoreMenu"
              >
                <Bell aria-hidden="true" />
                <span>消息中心</span>
                <span v-if="unreadMessagesCount > 0" class="mobile-more-badge">
                  {{ unreadMessagesCount > 99 ? '99+' : unreadMessagesCount }}
                </span>
              </RouterLink>
            </div>
          </div>

          <RouterLink
            v-if="settingsStore.showRankingNav && !collapseMobileOptins"
            to="/ranking"
            class="icon-link mobile-optin-link"
            aria-label="排行榜"
            data-testid="topbar-ranking-link"
          >
            <Flame aria-hidden="true" />
          </RouterLink>
          <RouterLink
            v-if="settingsStore.showLiveNav && !collapseMobileOptins"
            to="/live"
            class="icon-link mobile-optin-link"
            aria-label="直播"
            data-testid="topbar-live-link"
          >
            <Tv aria-hidden="true" />
          </RouterLink>
          <RouterLink
            v-if="settingsStore.showDownloadsNav && !collapseMobileOptins"
            to="/downloads"
            class="icon-link mobile-optin-link"
            aria-label="离线缓存"
            data-testid="topbar-downloads-link"
          >
            <Download aria-hidden="true" />
          </RouterLink>
          <RouterLink
            v-if="settingsStore.showMessagesNav"
            to="/messages"
            class="icon-link messages-link"
            :class="{ 'is-folded-mobile': collapseMobileOptins }"
            :aria-label="unreadMessagesCount > 0 ? '消息中心（有新消息）' : '消息中心'"
            data-testid="topbar-messages-link"
          >
            <span class="messages-icon-wrap">
              <Bell aria-hidden="true" />
              <span
                v-if="unreadMessagesCount > 0"
                class="messages-unread-dot"
                data-testid="messages-unread-dot"
                aria-hidden="true"
              />
            </span>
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
            </span>
            <User v-else aria-hidden="true" />
          </RouterLink>
          <RouterLink to="/settings" class="icon-link" aria-label="设置"><Settings /></RouterLink>
        </div>
      </div>
    </header>

    <div
      v-if="showExpiryBanner"
      class="session-expiry-banner"
      role="status"
      aria-live="polite"
      data-testid="session-expiry-banner"
    >
      <div class="expiry-inner">
        <span class="expiry-message">
          <span class="expiry-dot" aria-hidden="true" />
          <span class="expiry-copy-full">B 站登录状态已过期，本地播放与收藏不受影响</span>
          <span class="expiry-copy-short">登录已过期</span>
        </span>
        <div class="expiry-actions">
          <RouterLink to="/login" class="expiry-login-link">重新扫码登录</RouterLink>
          <button
            type="button"
            class="expiry-dismiss-btn"
            aria-label="关闭登录过期提示"
            @click="emit('dismissSessionExpired')"
          >
            <X aria-hidden="true" />
          </button>
        </div>
      </div>
    </div>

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
        <span class="bottom-tab-icon" aria-hidden="true"><Home /></span>
        <span class="bottom-tab-label">首页</span>
      </RouterLink>
      <RouterLink
        v-if="settingsStore.showFollowingNav"
        to="/following"
        class="bottom-tab"
        :tabindex="hideBottomNav ? -1 : undefined"
        @click="onFollowingClick"
      >
        <span class="bottom-tab-icon" aria-hidden="true"><Radio /></span>
        <span class="bottom-tab-label">动态</span>
      </RouterLink>
      <RouterLink
        to="/search"
        class="bottom-tab"
        :tabindex="hideBottomNav ? -1 : undefined"
      >
        <span class="bottom-tab-icon" aria-hidden="true"><Search /></span>
        <span class="bottom-tab-label">搜索</span>
      </RouterLink>
      <RouterLink
        to="/history"
        class="bottom-tab"
        :tabindex="hideBottomNav ? -1 : undefined"
      >
        <span class="bottom-tab-icon" aria-hidden="true"><Clock /></span>
        <span class="bottom-tab-label">历史</span>
      </RouterLink>
      <RouterLink
        to="/favorites"
        class="bottom-tab"
        :tabindex="hideBottomNav ? -1 : undefined"
      >
        <span class="bottom-tab-icon" aria-hidden="true"><Bookmark /></span>
        <span class="bottom-tab-label">收藏</span>
      </RouterLink>
    </nav>

    <slot name="overlay" />
  </div>
</template>
<style scoped>
.shell {
  --bar-height: 3.75rem;
  --expiry-banner-offset: 0px;
  --bottom-nav-offset: 0px;
  --mini-player-offset: 0px;
  --mini-player-safe-bottom: env(safe-area-inset-bottom, 0px);
  --bottom-chrome-offset: calc(var(--bottom-nav-offset) + var(--mini-player-offset));
  height: 100svh;
  overflow: clip;
  background: var(--bg-canvas, var(--surface));
}
.shell.has-mini-player {
  --mini-player-offset: calc(4.375rem + env(safe-area-inset-bottom, 0px));
}
.shell.has-expiry-banner { --expiry-banner-offset: 2.75rem; }
.shell.immersive { background: transparent; --expiry-banner-offset: 0px; }
.shell.immersive > .topbar { visibility: hidden; }

.topbar {
  width: 100%;
  background: var(--bg-canvas, var(--surface));
  border-bottom: 1px solid var(--border-subtle, var(--line));
}
.topbar-inner {
  height: var(--bar-height);
  max-width: 78rem;
  margin: 0 auto;
  padding: 0 2.5rem;
  display: grid;
  grid-template-columns: auto minmax(0, 1fr) auto;
  align-items: center;
  gap: 1.25rem;
}

.brand-lockup {
  display: inline-flex;
  align-items: center;
  gap: .5rem;
  min-height: 2.25rem;
  padding: 0 .25rem 0 0;
  color: var(--ink);
  text-decoration: none;
  flex-shrink: 0;
  transition: opacity var(--motion-duration) var(--motion-easing);
}
.brand-lockup:hover { opacity: .82; }
.brand-lockup:active { opacity: .68; }
.brand-mark {
  display: grid;
  place-items: center;
  width: 1.75rem;
  height: 1.75rem;
  border-radius: var(--radius-sm, .5rem);
  background: var(--surface-2, var(--soft));
  border: 1px solid var(--border-subtle, var(--line));
  color: var(--ink);
}
.brand-mark svg { width: 1.05rem; height: 1.05rem; }
.brand-wordmark {
  font-size: .95rem;
  font-weight: 650;
  letter-spacing: -.025em;
  line-height: 1;
}

.mobile-title {
  display: none;
  min-width: 0;
  font-size: .95rem;
  font-weight: 600;
  color: var(--ink);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
.mobile-title.is-wordmark {
  font-size: 1rem;
  font-weight: 650;
  letter-spacing: -.025em;
}

.top-nav {
  justify-self: center;
  display: inline-flex;
  align-items: center;
  gap: .15rem;
  max-width: 100%;
  min-width: 0;
  padding: .25rem;
  border-radius: var(--radius-pill, 999px);
  background: var(--surface-2, var(--soft));
  border: 1px solid var(--border-subtle, var(--line));
  overflow-x: auto;
  overflow-y: clip;
  scroll-padding-inline: 1rem;
  scrollbar-width: none;
}
.top-nav::-webkit-scrollbar { display: none; }
.top-nav.is-overflow-right,
.top-nav.has-right-fade {
  -webkit-mask-image: linear-gradient(to right, #000 0, #000 calc(100% - 1.5rem), transparent 100%);
  mask-image: linear-gradient(to right, #000 0, #000 calc(100% - 1.5rem), transparent 100%);
}
.top-nav.is-overflow-left,
.top-nav.has-left-fade {
  -webkit-mask-image: linear-gradient(to right, transparent 0, #000 1.5rem, #000 100%);
  mask-image: linear-gradient(to right, transparent 0, #000 1.5rem, #000 100%);
}
.top-nav.is-overflow-left.is-overflow-right,
.top-nav.has-left-fade.has-right-fade {
  -webkit-mask-image: linear-gradient(to right, transparent 0, #000 1.25rem, #000 calc(100% - 1.25rem), transparent 100%);
  mask-image: linear-gradient(to right, transparent 0, #000 1.25rem, #000 calc(100% - 1.25rem), transparent 100%);
}
.top-nav a {
  position: relative;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-width: 2.5rem;
  min-height: 2rem;
  padding: 0 .875rem;
  font-size: .84rem;
  font-weight: 500;
  text-decoration: none;
  color: var(--muted);
  white-space: nowrap;
  flex-shrink: 0;
  border-radius: var(--radius-pill, 999px);
  transition:
    color var(--motion-duration) var(--motion-easing),
    background var(--motion-duration) var(--motion-easing),
    box-shadow var(--motion-duration) var(--motion-easing),
    opacity var(--motion-duration) var(--motion-easing);
}
.top-nav a:hover {
  color: var(--ink);
  background: var(--surface-hover, var(--soft));
}
.top-nav a:active { opacity: .78; }
.top-nav a.router-link-active {
  color: var(--ink);
  font-weight: 600;
  background: var(--surface-1, var(--surface));
  box-shadow: var(--shadow-sm);
}

:root[data-appearance="dark"] .top-nav {
  background: var(--surface-1, #16171C);
}
:root[data-appearance="dark"] .top-nav a.router-link-active {
  background: var(--surface-2, #1F2128);
  box-shadow: inset 0 0 0 1px var(--border-subtle);
}
@media (prefers-color-scheme: dark) {
  :root[data-appearance="system"] .top-nav {
    background: var(--surface-1, #16171C);
  }
  :root[data-appearance="system"] .top-nav a.router-link-active {
    background: var(--surface-2, #1F2128);
    box-shadow: inset 0 0 0 1px var(--border-subtle);
  }
}

.utilities {
  display: flex;
  justify-content: flex-end;
  align-items: center;
  gap: .35rem;
  flex-shrink: 0;
}
.icon-link {
  position: relative;
  display: grid;
  place-items: center;
  width: 2.25rem;
  height: 2.25rem;
  border-radius: 50%;
  color: var(--muted);
  transition:
    color var(--motion-duration) var(--motion-easing),
    opacity var(--motion-duration) var(--motion-easing);
}
.icon-link::before {
  content: '';
  position: absolute;
  width: 2rem;
  height: 2rem;
  border-radius: 50%;
  background: transparent;
  transition:
    background var(--motion-duration) var(--motion-easing),
    transform var(--motion-duration) var(--motion-easing);
}
.icon-link > * {
  position: relative;
  z-index: 1;
}
.icon-link:hover {
  color: var(--ink);
}
.icon-link:hover::before {
  background: var(--surface-2, var(--soft));
}
.icon-link:active {
  opacity: .84;
}
.icon-link:active::before {
  background: var(--surface-2, var(--soft));
  transform: scale(.94);
}
.icon-link.router-link-active,
.icon-link.is-active {
  color: var(--ink);
}
.icon-link.router-link-active::before,
.icon-link.is-active::before {
  background: var(--surface-2, var(--soft));
}
.mobile-optin-link { display: none; }
.mobile-more-wrap {
  position: relative;
  display: none;
  align-items: center;
}
.mobile-more-trigger {
  border: 0;
  padding: 0;
  background: transparent;
  cursor: pointer;
}
.mobile-more-menu {
  position: absolute;
  top: calc(100% + .35rem);
  right: -1rem;
  z-index: 45;
  min-width: 10.5rem;
  padding: .35rem;
  display: grid;
  gap: .15rem;
  border-radius: var(--radius-md, 12px);
  background: var(--surface-3, var(--surface));
  border: 1px solid var(--border-strong, var(--line));
  box-shadow: var(--shadow-md);
}
.mobile-more-item {
  display: flex;
  align-items: center;
  gap: .65rem;
  min-height: 2.75rem;
  padding: 0 .75rem;
  border-radius: var(--radius-sm, 8px);
  color: var(--ink);
  font-size: .86rem;
  font-weight: 500;
  text-decoration: none;
  white-space: nowrap;
  transition: background var(--motion-duration) var(--motion-easing), color var(--motion-duration) var(--motion-easing);
}
.mobile-more-item svg {
  width: 1rem;
  height: 1rem;
  color: var(--muted);
  flex-shrink: 0;
}
.mobile-more-item:hover,
.mobile-more-item:active,
.mobile-more-item.router-link-active {
  background: var(--surface-2, var(--soft));
}
.mobile-more-item.router-link-active {
  font-weight: 600;
}
.mobile-more-item.router-link-active svg {
  color: var(--ink);
}
.mobile-more-badge {
  margin-left: auto;
  min-width: 1.25rem;
  height: 1.25rem;
  padding: 0 .35rem;
  border-radius: var(--radius-pill, 999px);
  background: var(--live-soft, var(--soft));
  color: var(--live, var(--ink));
  font-size: .68rem;
  font-weight: 600;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  font-variant-numeric: tabular-nums;
}

.auth-avatar {
  position: relative;
  display: grid;
  place-items: center;
  width: 1.75rem;
  height: 1.75rem;
  border-radius: 50%;
  border: 1px solid var(--border-strong, var(--line));
  background: var(--surface-2, var(--soft));
  color: var(--ink);
  overflow: hidden;
}
.auth-avatar img { display: block; width: 100%; height: 100%; border-radius: 50%; object-fit: cover; }
.auth-initial { font-size: .72rem; font-weight: 600; line-height: 1; }
.messages-icon-wrap { position: relative; display: grid; place-items: center; }
.messages-unread-dot {
  position: absolute;
  top: -1px;
  right: -1px;
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: var(--live, var(--danger, var(--ink)));
  border: 1.5px solid var(--bg-canvas, var(--surface));
}

.session-expiry-banner {
  background: var(--surface-1, var(--soft));
  border-bottom: 1px solid var(--border-subtle, var(--line));
  color: var(--ink);
}
.expiry-inner {
  max-width: 78rem;
  min-height: 2.75rem;
  margin: 0 auto;
  padding: 0 2.5rem;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: .75rem;
}
.expiry-message {
  display: inline-flex;
  align-items: center;
  gap: .5rem;
  min-width: 0;
  font-size: .8rem;
  color: var(--ink);
}
.expiry-dot {
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: var(--danger, var(--error, #e05252));
  flex-shrink: 0;
}
.expiry-copy-full { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.expiry-copy-short { display: none; white-space: nowrap; }
.expiry-actions { display: inline-flex; align-items: center; gap: .4rem; flex-shrink: 0; }
.expiry-login-link {
  display: inline-flex;
  align-items: center;
  min-height: 2rem;
  padding: 0 .75rem;
  font-size: .78rem;
  font-weight: 550;
  color: var(--ink);
  background: var(--surface-2, var(--soft));
  border: 1px solid var(--border-subtle, var(--line));
  border-radius: var(--radius-pill, 999px);
  text-decoration: none;
  white-space: nowrap;
  transition: background var(--motion-duration) var(--motion-easing), border-color var(--motion-duration) var(--motion-easing);
}
.expiry-login-link:hover {
  background: var(--surface-3, var(--surface-2));
  border-color: var(--border-strong, var(--line));
}
.expiry-login-link:active { opacity: .78; }
.expiry-dismiss-btn {
  display: grid;
  place-items: center;
  width: 2.25rem;
  min-width: 2.25rem;
  min-height: 2.25rem;
  padding: 0;
  border: 0;
  border-radius: 50%;
  background: transparent;
  color: var(--muted);
  transition: background var(--motion-duration) var(--motion-easing), color var(--motion-duration) var(--motion-easing);
}
.expiry-dismiss-btn:hover { background: var(--surface-2, var(--soft)); color: var(--ink); }
.expiry-dismiss-btn:active { background: var(--surface-2, var(--soft)); opacity: .75; }
.expiry-dismiss-btn svg { width: .95rem; height: .95rem; }

.content { position: relative; width: 100%; height: calc(100% - var(--bar-height) - var(--expiry-banner-offset, 0px)); }
.unavailable { display: none; }

.bottom-nav {
  display: none;
  position: fixed;
  left: 0;
  right: 0;
  bottom: 0;
  z-index: 35;
  height: calc(3.5rem + env(safe-area-inset-bottom, 0px));
  padding-bottom: env(safe-area-inset-bottom, 0px);
  background: var(--surface-1, var(--surface));
  border-top: 1px solid var(--border-subtle, var(--line));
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
  gap: .15rem;
  min-height: 3.5rem;
  padding: .25rem 0;
  color: var(--muted);
  text-decoration: none;
  transition: color var(--motion-duration) var(--motion-easing), opacity var(--motion-duration) var(--motion-easing);
}
.bottom-tab-icon {
  display: grid;
  place-items: center;
  width: 2.75rem;
  height: 1.625rem;
  border-radius: var(--radius-pill, 999px);
  transition: background var(--motion-duration) var(--motion-easing), transform var(--motion-duration) var(--motion-easing);
}
.bottom-tab-icon svg { width: 1.15rem; height: 1.15rem; stroke-width: 1.75; }
.bottom-tab-label { font-size: .66rem; line-height: 1.15; font-weight: 500; white-space: nowrap; }
.bottom-tab:active { opacity: .8; }
.bottom-tab:active .bottom-tab-icon { transform: scale(.94); }
.bottom-tab.router-link-active { color: var(--ink); }
.bottom-tab.router-link-active .bottom-tab-icon {
  background: var(--surface-2, var(--soft));
  color: var(--ink);
}
.bottom-tab.router-link-active .bottom-tab-label { font-weight: 600; }

@media (max-height: 760px) and (min-width: 751px) {
  .shell { --bar-height: 3.5rem; }
}
@media (max-width: 960px) {
  .topbar-inner { padding: 0 1rem; gap: .5rem; }
  .top-nav { padding: .2rem; gap: .1rem; }
  .top-nav a { padding: 0 .65rem; font-size: .82rem; min-width: 2.25rem; }
  .utilities { gap: .2rem; }
}
@media (max-width: 860px) {
  .brand-wordmark { display: none; }
  .brand-lockup { padding: 0; }
  .top-nav a { padding: 0 .52rem; font-size: .8rem; min-width: 2rem; }
}
@media (max-width: 750px) {
  .expiry-inner { padding: 0 1.25rem; }
  .expiry-login-link { min-height: 2.25rem; }
  .expiry-dismiss-btn { width: 2.5rem; min-width: 2.5rem; min-height: 2.5rem; }
  .shell { --bar-height: 3.5rem; }
  .topbar-inner {
    padding: 0 1.25rem;
    gap: .75rem;
    grid-template-columns: minmax(0, 1fr) auto;
  }
  .brand-lockup { display: none; }
  .top-nav { justify-self: start; padding: .2rem; gap: .1rem; }
  .top-nav a { font-size: .82rem; padding: 0 .6rem; min-height: 2rem; }
  .utilities { gap: .15rem; }
  .icon-link { width: 2.75rem; height: 2.75rem; }

  .shell.nav-mode-bottom { --bar-height: 3.125rem; }
  .shell.nav-mode-bottom.has-bottom-nav {
    --bottom-nav-offset: calc(3.5rem + env(safe-area-inset-bottom, 0px));
    --mini-player-safe-bottom: 0px;
  }
  .shell.nav-mode-bottom.has-bottom-nav.has-mini-player {
    --mini-player-offset: 3.5rem;
  }
  .shell.nav-mode-bottom .topbar-inner { padding: 0 1rem; gap: .5rem; }
  .shell.nav-mode-bottom .top-nav { display: none; }
  .shell.nav-mode-bottom .mobile-title { display: block; }
  .shell.nav-mode-bottom .bottom-nav { display: grid; }
  .shell.nav-mode-bottom .mobile-optin-link { display: grid; }
  .shell.nav-mode-bottom .mobile-more-wrap { display: inline-flex; }
  .shell.nav-mode-bottom .is-folded-mobile { display: none; }
}
@media (max-width: 600px) {
  .expiry-inner { padding: 0 1rem; gap: .5rem; }
  .expiry-copy-full { display: none; }
  .expiry-copy-short { display: inline; }
  .shell.nav-mode-auto { --bar-height: 3.125rem; }
  .shell.nav-mode-auto.has-bottom-nav {
    --bottom-nav-offset: calc(3.5rem + env(safe-area-inset-bottom, 0px));
    --mini-player-safe-bottom: 0px;
  }
  .shell.nav-mode-auto.has-bottom-nav.has-mini-player {
    --mini-player-offset: 3.5rem;
  }
  .shell.nav-mode-auto .topbar-inner { padding: 0 1rem; gap: .5rem; }
  .shell.nav-mode-auto .top-nav { display: none; }
  .shell.nav-mode-auto .mobile-title { display: block; }
  .shell.nav-mode-auto .bottom-nav { display: grid; }
  .shell.nav-mode-auto .mobile-optin-link { display: grid; }
  .shell.nav-mode-auto .mobile-more-wrap { display: inline-flex; }
  .shell.nav-mode-auto .is-folded-mobile { display: none; }

  .shell.nav-mode-top .topbar-inner { padding: 0 .75rem; gap: .4rem; }
  .shell.nav-mode-top .top-nav a { font-size: .78rem; min-width: 2rem; min-height: 2rem; padding: 0 .5rem; }
  .shell.nav-mode-top .mobile-more-wrap { display: inline-flex; }
  .shell.nav-mode-top .top-nav a.is-folded-mobile,
  .shell.nav-mode-top .is-folded-mobile { display: none; }
}
@media (max-width: 420px) {
  .shell.nav-mode-top .topbar-inner { padding: 0 .65rem; gap: .35rem; }
  .shell.nav-mode-top .utilities { gap: .1rem; }
  .shell.nav-mode-top .top-nav { gap: .08rem; }
  .shell.nav-mode-top .top-nav a { font-size: .78rem; min-width: 2rem; min-height: 2rem; padding: 0 .46rem; }
}
@media (max-width: 380px) {
  .shell.nav-mode-top .topbar-inner { padding: 0 .35rem; gap: .25rem; }
  .shell.nav-mode-top .utilities { gap: .0625rem; }
  .shell.nav-mode-top .icon-link { width: 2.25rem; height: 2.75rem; }
  .shell.nav-mode-top .top-nav { padding: .15rem; gap: .0625rem; }
  .shell.nav-mode-top .top-nav a { font-size: .78rem; min-width: 0; padding: 0 .42rem; }
}
@media (max-width: 360px) {
  .shell.nav-mode-auto .topbar-inner,
  .shell.nav-mode-bottom .topbar-inner { padding: 0 .85rem; gap: .4rem; }
}
@media (max-width: 350px) {
  .shell.nav-mode-top .topbar-inner { padding: 0 .3rem; gap: .2rem; }
  .shell.nav-mode-top .utilities { gap: 0; }
  .shell.nav-mode-top .top-nav { padding: .125rem; gap: .05rem; }
  .shell.nav-mode-top .top-nav a { font-size: .75rem; min-width: 0; padding: 0 .34rem; }
}
@media (prefers-reduced-motion: reduce) {
  .bottom-nav,
  .bottom-tab,
  .bottom-tab-icon,
  .icon-link,
  .icon-link::before,
  .mobile-more-item { transition: none; }
  .icon-link:active::before,
  .bottom-tab:active .bottom-tab-icon { transform: none; }
}
</style>
