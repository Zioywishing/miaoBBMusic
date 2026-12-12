<script setup lang="ts">
import { computed, inject, nextTick, onBeforeUnmount, ref, watch } from 'vue'
import { routeLocationKey, routerKey } from 'vue-router'
import { Check, Clock, ListPlus, ListStart, Trash2, User } from '@lucide/vue'
import { registerBackHandler } from '@/app/navigation/back'
import { SERVICES_KEY } from '@/services/context'
import { useAuthStore } from '@/stores/auth'
import { useQueueStore } from '@/stores/queue'
import { useTileMenuStore, type VideoTileMenuTarget } from '@/stores/tileMenu'
import { useWatchLaterStore } from '@/stores/watchLater'
import { AppError } from '@/types/app'
import type { QueueItem } from '@/types/queue'
import type { WatchLaterItem } from '@/types/watchLater'

const MICRO_SCROLL_GUARD_MS = 80
const MICRO_SCROLL_DELTA_PX = 8
const VIEWPORT_MARGIN_PX = 8
const ANCHOR_GAP_PX = 6

const tileMenu = useTileMenuStore()
const queueStore = useQueueStore()
const watchLaterStore = useWatchLaterStore()
const authStore = useAuthStore()
const services = inject(SERVICES_KEY, null)
const router = inject(routerKey, undefined)
const route = inject(routeLocationKey, undefined)

const menuRef = ref<HTMLElement | null>(null)
const menuTop = ref(VIEWPORT_MARGIN_PX)
const menuLeft = ref(VIEWPORT_MARGIN_PX)
const watchLaterPending = ref(false)

let listenersAttached = false
let unregisterBack: (() => void) | null = null
let toastTimer: ReturnType<typeof setTimeout> | null = null
let initialWindowScrollY = 0
let initialWindowScrollX = 0
let ancestorScrollStarts = new WeakMap<EventTarget, { top: number; left: number }>()

const active = computed(() => tileMenu.active)
const target = computed(() => tileMenu.active?.target ?? null)
const inWatchLater = computed(() =>
  target.value ? watchLaterStore.hasVideo(target.value.videoId) : false,
)
const menuStyle = computed(() => ({
  top: `${Math.round(menuTop.value)}px`,
  left: `${Math.round(menuLeft.value)}px`,
}))

function toQueueItem(item: VideoTileMenuTarget): QueueItem {
  return {
    videoId: item.videoId,
    partId: item.partId ?? '',
    title: item.title,
    authorName: item.authorName,
    coverId: item.coverUrl,
    durationMs: item.durationMs ?? 0,
  }
}

function showTimedToast(message: string, needsLogin = false) {
  tileMenu.showToast(message, { needsLogin })
  if (toastTimer) clearTimeout(toastTimer)
  const duration = needsLogin ? 3500 : 1800
  const toastId = tileMenu.toast?.id
  toastTimer = setTimeout(() => {
    tileMenu.clearToast(toastId)
    toastTimer = null
  }, duration)
}

function closeMenu(restoreFocus = false) {
  tileMenu.close({ restoreFocus })
}

function getMenuItems(): HTMLButtonElement[] {
  const menu = menuRef.value
  if (!menu) return []
  return Array.from(menu.querySelectorAll<HTMLButtonElement>('[role="menuitem"]:not(:disabled)'))
}

function focusMenuItem(index: number) {
  const items = getMenuItems()
  if (!items.length) return
  const clamped = ((index % items.length) + items.length) % items.length
  items[clamped]?.focus({ preventScroll: true })
}

function updatePosition() {
  const current = tileMenu.active
  if (!current || typeof window === 'undefined') return
  const rect = current.anchorRect
  const menuEl = menuRef.value
  const measured = menuEl?.getBoundingClientRect()
  const menuWidth = measured && measured.width > 0 ? measured.width : 196
  const menuHeight = measured && measured.height > 0 ? measured.height : 184
  const vw = window.innerWidth || 1024
  const vh = window.innerHeight || 768

  let left = rect.right - menuWidth
  const maxLeft = Math.max(VIEWPORT_MARGIN_PX, vw - menuWidth - VIEWPORT_MARGIN_PX)
  left = Math.min(Math.max(VIEWPORT_MARGIN_PX, left), maxLeft)

  const spaceBelow = vh - rect.bottom - VIEWPORT_MARGIN_PX
  const spaceAbove = rect.top - VIEWPORT_MARGIN_PX
  let top = rect.bottom + ANCHOR_GAP_PX
  if (spaceBelow < menuHeight + ANCHOR_GAP_PX && spaceAbove > spaceBelow) {
    top = rect.top - menuHeight - ANCHOR_GAP_PX
  }
  const maxTop = Math.max(VIEWPORT_MARGIN_PX, vh - menuHeight - VIEWPORT_MARGIN_PX)
  top = Math.min(Math.max(VIEWPORT_MARGIN_PX, top), maxTop)

  menuLeft.value = left
  menuTop.value = top
}

function captureInitialScrollOffsets(anchorEl: HTMLElement | null) {
  ancestorScrollStarts = new WeakMap<EventTarget, { top: number; left: number }>()
  if (typeof window === 'undefined') return
  initialWindowScrollY = window.scrollY || 0
  initialWindowScrollX = window.scrollX || 0
  let cur: HTMLElement | null = anchorEl?.parentElement ?? null
  while (cur) {
    ancestorScrollStarts.set(cur, { top: cur.scrollTop, left: cur.scrollLeft })
    cur = cur.parentElement
  }
}

function onWindowKeydown(event: KeyboardEvent) {
  if (!tileMenu.active) return
  if (event.key === 'Escape') {
    event.preventDefault()
    event.stopPropagation()
    closeMenu(true)
    return
  }
  if (event.key === 'Tab') {
    closeMenu(false)
    return
  }
  const items = getMenuItems()
  if (!items.length) return
  const activeEl = document.activeElement as HTMLButtonElement | null
  const currentIndex = activeEl ? items.indexOf(activeEl) : -1
  if (event.key === 'ArrowDown') {
    event.preventDefault()
    focusMenuItem(currentIndex < 0 ? 0 : currentIndex + 1)
  } else if (event.key === 'ArrowUp') {
    event.preventDefault()
    focusMenuItem(currentIndex < 0 ? items.length - 1 : currentIndex - 1)
  } else if (event.key === 'Home') {
    event.preventDefault()
    focusMenuItem(0)
  } else if (event.key === 'End') {
    event.preventDefault()
    focusMenuItem(items.length - 1)
  }
}

function onWindowScroll(event: Event) {
  const current = tileMenu.active
  if (!current) return
  if (Date.now() - current.openedAt < MICRO_SCROLL_GUARD_MS) return

  const scrollTarget = event.target
  if (
    !(scrollTarget instanceof HTMLElement) ||
    scrollTarget === document.documentElement ||
    scrollTarget === document.body
  ) {
    const dy = Math.abs((window.scrollY || 0) - initialWindowScrollY)
    const dx = Math.abs((window.scrollX || 0) - initialWindowScrollX)
    if (dy < MICRO_SCROLL_DELTA_PX && dx < MICRO_SCROLL_DELTA_PX) return
    closeMenu(false)
    return
  }

  if (scrollTarget instanceof HTMLElement) {
    const start = ancestorScrollStarts.get(scrollTarget)
    if (start) {
      const dy = Math.abs(scrollTarget.scrollTop - start.top)
      const dx = Math.abs(scrollTarget.scrollLeft - start.left)
      if (dy < MICRO_SCROLL_DELTA_PX && dx < MICRO_SCROLL_DELTA_PX) return
    } else if (scrollTarget.scrollTop < MICRO_SCROLL_DELTA_PX && scrollTarget.scrollLeft < MICRO_SCROLL_DELTA_PX) {
      return
    }
    closeMenu(false)
  }
}

function onWindowResize() {
  closeMenu(false)
}

function attachListeners() {
  if (listenersAttached || typeof window === 'undefined') return
  listenersAttached = true
  window.addEventListener('keydown', onWindowKeydown)
  window.addEventListener('scroll', onWindowScroll, { capture: true, passive: true })
  window.addEventListener('resize', onWindowResize, { passive: true })
  unregisterBack = registerBackHandler(() => {
    if (!tileMenu.active) return false
    closeMenu(true)
    return true
  })
}

function detachListeners() {
  if (!listenersAttached || typeof window === 'undefined') return
  listenersAttached = false
  window.removeEventListener('keydown', onWindowKeydown)
  window.removeEventListener('scroll', onWindowScroll, { capture: true })
  window.removeEventListener('resize', onWindowResize)
  unregisterBack?.()
  unregisterBack = null
}

watch(
  () => tileMenu.active,
  (nextActive) => {
    if (nextActive) {
      captureInitialScrollOffsets(nextActive.anchorEl)
      attachListeners()
      void nextTick(() => {
        updatePosition()
        if (nextActive.openedByKeyboard) {
          focusMenuItem(0)
        }
      })
    } else {
      detachListeners()
    }
  },
  { immediate: true },
)

if (route) {
  watch(
    () => route.fullPath,
    () => {
      if (tileMenu.active) closeMenu(false)
    },
  )
}

onBeforeUnmount(() => {
  detachListeners()
  if (toastTimer) {
    clearTimeout(toastTimer)
    toastTimer = null
  }
})

function handlePlayNext() {
  const current = target.value
  if (!current) return
  queueStore.insertNext(toQueueItem(current))
  closeMenu(false)
  showTimedToast('已设为下一首播放')
}

function handleAddQueue() {
  const current = target.value
  if (!current) return
  queueStore.enqueue(toQueueItem(current))
  closeMenu(false)
  showTimedToast('已加入播放队列')
}

async function handleToggleWatchLater() {
  const current = target.value
  if (!current || watchLaterPending.value) return
  if (authStore.status !== 'authenticated') {
    closeMenu(false)
    showTimedToast('请先登录 B 站账号', true)
    return
  }
  if (!services?.watchLater) {
    closeMenu(false)
    showTimedToast('稍后再看暂不可用')
    return
  }

  const wasInWatchLater = watchLaterStore.hasVideo(current.videoId)
  watchLaterPending.value = true
  closeMenu(false)

  let removedItem: WatchLaterItem | undefined
  if (wasInWatchLater) {
    removedItem = watchLaterStore.markRemoved(current.videoId)
  } else {
    watchLaterStore.markAdded(current.videoId, {
      videoId: current.videoId,
      bvid: current.bvid ?? current.videoId,
      aid: current.aid ?? null,
      partId: current.partId ?? `${current.videoId}-part-1`,
      title: current.title,
      authorName: current.authorName,
      authorId: current.authorId ?? null,
      coverId: current.coverUrl,
      durationMs: current.durationMs ?? 0,
      plays: 0,
      tone: 'neutral',
      progressMs: 0,
      progressPercent: 0,
      watched: false,
      addAt: Math.floor(Date.now() / 1000),
      invalid: false,
    })
  }

  try {
    if (wasInWatchLater) {
      await services.watchLater.remove({
        videoId: current.videoId,
        aid: current.aid ?? undefined,
      })
      showTimedToast('已移出稍后再看')
    } else {
      await services.watchLater.add({
        videoId: current.videoId,
        bvid: current.bvid ?? current.videoId,
        aid: current.aid ?? undefined,
      })
      showTimedToast('已加入稍后再看')
    }
  } catch (caught) {
    if (wasInWatchLater) {
      watchLaterStore.markAdded(current.videoId, removedItem)
    } else {
      watchLaterStore.markRemoved(current.videoId)
    }
    if (caught instanceof AppError && caught.code === 'AUTH_REQUIRED') {
      showTimedToast('请先登录 B 站账号', true)
    } else {
      showTimedToast('稍后再看操作失败，请重试')
    }
  } finally {
    watchLaterPending.value = false
  }
}

function handleOpenAuthor() {
  const mid = target.value?.authorId?.trim()
  closeMenu(false)
  if (mid && router) {
    void router.push(`/space/${encodeURIComponent(mid)}`)
  }
}

function handleRemove() {
  const callback = target.value?.onRemove
  closeMenu(false)
  callback?.()
}

function goToLogin() {
  tileMenu.clearToast()
  if (router) void router.push('/login')
}
</script>

<template>
  <Teleport to="body">
    <div
      v-if="active"
      class="tile-menu-backdrop"
      data-testid="tile-menu-backdrop"
      aria-hidden="true"
      @click.stop.prevent="closeMenu(false)"
      @pointerdown.stop
    />

    <div
      v-if="active && target"
      ref="menuRef"
      class="tile-context-menu"
      role="menu"
      aria-label="视频更多操作"
      data-testid="tile-context-menu"
      :style="menuStyle"
      @click.stop
    >
      <button
        type="button"
        role="menuitem"
        class="tile-menu-item"
        @click="handlePlayNext"
      >
        <ListStart />
        <span>下一首播放</span>
      </button>

      <button
        type="button"
        role="menuitem"
        class="tile-menu-item"
        @click="handleAddQueue"
      >
        <ListPlus />
        <span>加入播放队列</span>
      </button>

      <button
        v-if="!target.removeLabel?.includes('稍后再看')"
        type="button"
        role="menuitem"
        class="tile-menu-item"
        :class="{ 'is-active': inWatchLater }"
        :disabled="watchLaterPending"
        @click="handleToggleWatchLater"
      >
        <Check v-if="inWatchLater" />
        <Clock v-else />
        <span>{{ inWatchLater ? '移出稍后再看' : '加入稍后再看' }}</span>
      </button>

      <template v-if="target.authorId">
        <div class="tile-menu-divider" role="separator" />
        <button
          type="button"
          role="menuitem"
          class="tile-menu-item"
          @click="handleOpenAuthor"
        >
          <User />
          <span>前往 UP 主空间</span>
        </button>
      </template>

      <template v-if="target.removeLabel">
        <div class="tile-menu-divider" role="separator" />
        <button
          type="button"
          role="menuitem"
          class="tile-menu-item is-danger"
          @click="handleRemove"
        >
          <Trash2 />
          <span>{{ target.removeLabel }}</span>
        </button>
      </template>
    </div>

    <div
      v-if="tileMenu.toast"
      class="tile-menu-toast"
      role="status"
      aria-live="polite"
      data-testid="tile-menu-toast"
    >
      <span>{{ tileMenu.toast.message }}</span>
      <button
        v-if="tileMenu.toast.needsLogin"
        type="button"
        class="toast-login-btn"
        @click="goToLogin"
      >
        去登录
      </button>
    </div>
  </Teleport>
</template>

<style scoped>
.tile-menu-backdrop {
  position: fixed;
  inset: 0;
  z-index: 59;
  background: transparent;
}

.tile-context-menu {
  position: fixed;
  z-index: 60;
  display: grid;
  gap: .1rem;
  min-width: 11.5rem;
  max-width: min(15.5rem, calc(100vw - 16px));
  padding: .3rem;
  border: 1px solid var(--line);
  border-radius: var(--ui-radius, .25rem);
  background: var(--surface);
  color: var(--ink);
  box-shadow: 0 4px 16px rgba(0, 0, 0, .08);
}

:global(:root[data-appearance="dark"]) .tile-context-menu {
  box-shadow: 0 8px 24px rgba(0, 0, 0, .48);
}

.tile-menu-divider {
  height: 1px;
  margin: .2rem .35rem;
  background: var(--line);
}

.tile-menu-item {
  display: flex;
  align-items: center;
  justify-content: flex-start;
  gap: .6rem;
  width: 100%;
  min-width: 0;
  min-height: 2.5rem;
  padding: .4rem .65rem;
  border: 0;
  border-radius: var(--ui-radius, .25rem);
  background: transparent;
  color: var(--ink);
  font-size: .84rem;
  text-align: left;
  cursor: pointer;
  transition: background var(--motion-duration) var(--motion-easing), opacity var(--motion-duration) var(--motion-easing);
}

.tile-menu-item:hover:not(:disabled),
.tile-menu-item:focus-visible {
  background: var(--soft);
  outline: none;
}

.tile-menu-item:focus-visible {
  box-shadow: inset 0 0 0 1px var(--focus);
}

.tile-menu-item:active:not(:disabled) {
  background: var(--soft);
  opacity: .72;
}

.tile-menu-item.is-active {
  font-weight: 550;
}

.tile-menu-item.is-danger {
  color: var(--error);
}

.tile-menu-item.is-danger svg {
  color: var(--error);
}

.tile-menu-item svg {
  width: .95rem;
  height: .95rem;
  color: var(--muted);
  flex-shrink: 0;
}

.tile-menu-item.is-active svg {
  color: var(--ink);
}

.tile-menu-item span {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.tile-menu-toast {
  position: fixed;
  left: 50%;
  bottom: calc(1rem + var(--bottom-chrome-offset, var(--mini-player-offset, 0px)));
  transform: translateX(-50%);
  z-index: 65;
  display: inline-flex;
  align-items: center;
  gap: .65rem;
  max-width: calc(100vw - 2rem);
  padding: .5rem .9rem;
  border-radius: var(--ui-radius, .25rem);
  background: var(--ink);
  color: var(--surface);
  font-size: .8rem;
  line-height: 1.4;
  white-space: nowrap;
  box-shadow: 0 4px 16px rgba(0, 0, 0, .14);
}

.toast-login-btn {
  min-height: 1.75rem;
  padding: .1rem .25rem;
  border: 0;
  border-radius: .2rem;
  background: transparent;
  color: var(--surface);
  font-size: .8rem;
  font-weight: 600;
  text-decoration: underline;
  cursor: pointer;
}

.toast-login-btn:active {
  opacity: .75;
}

@media (max-width: 600px), (pointer: coarse) {
  .tile-menu-item {
    min-height: 2.75rem;
  }
}
</style>
