<script setup lang="ts">
import { computed, inject, nextTick, onBeforeUnmount, ref, watch } from 'vue'
import { routeLocationKey, routerKey } from 'vue-router'
import { Ban, Check, Clock, Copy, FolderInput, ListPlus, ListStart, Trash2, User } from '@lucide/vue'
import { registerBackHandler } from '@/app/navigation/back'
import { SERVICES_KEY } from '@/services/context'
import { useAuthStore } from '@/stores/auth'
import { useBlocklistStore } from '@/stores/blocklist'
import { useQueueStore } from '@/stores/queue'
import { useTileMenuStore, type VideoTileMenuTarget } from '@/stores/tileMenu'
import { useWatchLaterStore } from '@/stores/watchLater'
import { AppError } from '@/types/app'
import { humanizeAppError } from '@/utils/errorMessage'
import type { QueueItem } from '@/types/queue'
import type { WatchLaterItem } from '@/types/watchLater'

const MICRO_SCROLL_GUARD_MS = 80
const MICRO_SCROLL_DELTA_PX = 8
const VIEWPORT_MARGIN_PX = 8
const ANCHOR_GAP_PX = 6

const tileMenu = useTileMenuStore()
const queueStore = useQueueStore()
const watchLaterStore = useWatchLaterStore()
const blocklistStore = useBlocklistStore()
const authStore = useAuthStore()
const services = inject(SERVICES_KEY, null)
const router = inject(routerKey, undefined)
const route = inject(routeLocationKey, undefined)

const menuRef = ref<HTMLElement | null>(null)
const menuTop = ref(VIEWPORT_MARGIN_PX)
const menuLeft = ref(VIEWPORT_MARGIN_PX)
const watchLaterPending = ref(false)
const blockUpPending = ref(false)
const isAuthorBlocked = computed(() =>
  Boolean(target.value?.authorId && blocklistStore.isUpBlocked(target.value.authorId)),
)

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

function showTimedToast(
  message: string,
  options?:
    | boolean
    | {
        needsLogin?: boolean
        actionLabel?: string
        onAction?: (() => void) | null
        durationMs?: number
      },
) {
  const opts = typeof options === 'boolean' ? { needsLogin: options } : (options ?? {})
  const duration =
    typeof opts.durationMs === 'number' && opts.durationMs > 0
      ? opts.durationMs
      : opts.needsLogin
        ? 3_500
        : 1_800
  tileMenu.showToast(message, {
    needsLogin: opts.needsLogin,
    actionLabel: opts.actionLabel,
    onAction: opts.onAction,
    durationMs: duration,
  })
  if (toastTimer) clearTimeout(toastTimer)
  const toastId = tileMenu.toast?.id
  toastTimer = setTimeout(() => {
    tileMenu.clearToast(toastId)
    toastTimer = null
  }, duration)
}

function closeMenu(restoreFocus = false) {
  tileMenu.close({ restoreFocus })
}

function handleBackdropContextMenu(event: MouseEvent) {
  const backdrop = event.currentTarget as HTMLElement | null
  let underlyingTile: HTMLElement | null = null
  if (typeof document !== 'undefined' && typeof document.elementFromPoint === 'function') {
    const prevPointerEvents = backdrop?.style.pointerEvents ?? ''
    if (backdrop) backdrop.style.pointerEvents = 'none'
    try {
      const hit = document.elementFromPoint(event.clientX, event.clientY)
      underlyingTile = hit?.closest<HTMLElement>('.video-tile') ?? null
    } finally {
      if (backdrop) backdrop.style.pointerEvents = prevPointerEvents
    }
  }
  closeMenu(false)
  if (underlyingTile) {
    const forwarded = new MouseEvent('contextmenu', {
      bubbles: true,
      cancelable: true,
      clientX: event.clientX,
      clientY: event.clientY,
      screenX: event.screenX,
      screenY: event.screenY,
      button: 2,
    })
    underlyingTile.dispatchEvent(forwarded)
  }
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

function readTopChromeClearance(): number {
  if (typeof document === 'undefined' || typeof getComputedStyle !== 'function') return VIEWPORT_MARGIN_PX
  const topbar = document.querySelector<HTMLElement>('.shell:not(.immersive) > .topbar')
  if (!topbar) return VIEWPORT_MARGIN_PX
  const style = getComputedStyle(topbar)
  if (style.display === 'none' || style.visibility === 'hidden') return VIEWPORT_MARGIN_PX
  const rect = topbar.getBoundingClientRect()
  if (rect.height > 0 && rect.bottom > 0) {
    return Math.max(56, Math.round(rect.bottom) + VIEWPORT_MARGIN_PX)
  }
  return VIEWPORT_MARGIN_PX
}

function readBottomChromeClearance(vh: number): number {
  if (typeof document === 'undefined' || typeof getComputedStyle !== 'function') return 0
  let clearance = 0
  for (const selector of [
    '[data-testid="mini-player-bar"]',
    '.mini-player-bar',
    '[data-testid="phone-bottom-nav"]:not(.is-hidden)',
  ]) {
    const el = document.querySelector<HTMLElement>(selector)
    if (!el) continue
    const style = getComputedStyle(el)
    if (style.display === 'none' || style.visibility === 'hidden' || style.opacity === '0') continue
    const rect = el.getBoundingClientRect()
    if (rect.height > 0 && rect.top < vh) {
      clearance = Math.max(clearance, Math.max(0, vh - rect.top))
    }
  }
  const host = document.querySelector<HTMLElement>('.shell') ?? document.documentElement
  const raw = getComputedStyle(host).getPropertyValue('--bottom-chrome-offset').trim()
  if (raw && raw !== '0' && raw !== '0px') {
    if (/^-?\d+(\.\d+)?px$/i.test(raw)) {
      const direct = Number.parseFloat(raw)
      if (Number.isFinite(direct) && direct > 0) clearance = Math.max(clearance, direct)
    } else if (document.body) {
      const probe = document.createElement('div')
      probe.style.cssText = 'position:fixed;visibility:hidden;pointer-events:none;height:var(--bottom-chrome-offset,0px);top:-9999px;'
      const mountHost = host === document.documentElement ? document.body : host
      mountHost.appendChild(probe)
      const px = Number.parseFloat(getComputedStyle(probe).height) || 0
      probe.remove()
      if (Number.isFinite(px) && px > 0) clearance = Math.max(clearance, px)
    }
  }
  return Math.min(clearance, Math.max(0, vh - 120))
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

  const topMin = readTopChromeClearance()
  const bottomClearance = readBottomChromeClearance(vh)
  const usableBottom = Math.max(topMin + 40, vh - bottomClearance - VIEWPORT_MARGIN_PX)

  const spaceBelow = usableBottom - rect.bottom
  const spaceAbove = rect.top - topMin
  let top = rect.bottom + ANCHOR_GAP_PX
  if (spaceBelow < menuHeight + ANCHOR_GAP_PX && spaceAbove > spaceBelow) {
    top = rect.top - menuHeight - ANCHOR_GAP_PX
  }
  const maxTop = Math.max(topMin, usableBottom - menuHeight)
  top = Math.min(Math.max(topMin, top), maxTop)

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
  showTimedToast('已设为下一个播放')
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
      showTimedToast(humanizeAppError(caught, '稍后再看操作失败，请重试'))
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

async function handleToggleBlockUp() {
  const current = target.value
  const mid = current?.authorId?.trim() ?? ''
  if (!current || !mid || blockUpPending.value) return
  if (!services?.blocklist) {
    closeMenu(false)
    showTimedToast('屏蔽服务暂不可用')
    return
  }
  const name = current.authorName?.trim() || `UID ${mid}`
  const wasBlocked = blocklistStore.isUpBlocked(mid)
  blockUpPending.value = true
  closeMenu(false)
  try {
    if (wasBlocked) {
      const updated = await services.blocklist.removeUp({ mid })
      blocklistStore.replace(updated)
      showTimedToast(`已取消屏蔽「${name}」`)
    } else {
      const updated = await services.blocklist.addUp({ mid, name })
      blocklistStore.replace(updated)
      showTimedToast(`已屏蔽 UP 主「${name}」`, {
        actionLabel: '撤回',
        durationMs: 5_000,
        onAction: () => {
          if (!services?.blocklist) return
          void services.blocklist
            .removeUp({ mid })
            .then((restored) => {
              blocklistStore.replace(restored)
              showTimedToast(`已撤回屏蔽「${name}」`)
            })
            .catch(() => {
              showTimedToast('撤回失败，请在设置中管理屏蔽列表')
            })
        },
      })
    }
  } catch {
    showTimedToast(wasBlocked ? '取消屏蔽失败，请重试' : '屏蔽 UP 主失败，请重试')
  } finally {
    blockUpPending.value = false
  }
}

function handleToastAction() {
  const callback = tileMenu.toast?.onAction
  if (toastTimer) {
    clearTimeout(toastTimer)
    toastTimer = null
  }
  tileMenu.clearToast()
  callback?.()
}

function handleMove() {
  const callback = target.value?.onMove
  closeMenu(false)
  callback?.()
}

function handleCopy() {
  const callback = target.value?.onCopy
  closeMenu(false)
  callback?.()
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
      @contextmenu.stop.prevent="handleBackdropContextMenu"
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
      @contextmenu.stop.prevent
    >
      <button
        type="button"
        role="menuitem"
        class="tile-menu-item"
        @click="handlePlayNext"
      >
        <ListStart />
        <span>下一个播放</span>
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
        <button
          type="button"
          role="menuitem"
          class="tile-menu-item"
          :class="{ 'is-danger': !isAuthorBlocked }"
          :disabled="blockUpPending"
          data-testid="tile-menu-block-up"
          @click="handleToggleBlockUp"
        >
          <Ban />
          <span>{{ isAuthorBlocked ? '取消屏蔽此 UP 主' : '屏蔽此 UP 主' }}</span>
        </button>
      </template>

      <template v-if="(target.moveLabel && target.onMove) || (target.copyLabel && target.onCopy)">
        <div class="tile-menu-divider" role="separator" />
        <button
          v-if="target.moveLabel && target.onMove"
          type="button"
          role="menuitem"
          class="tile-menu-item"
          data-testid="tile-menu-move"
          @click="handleMove"
        >
          <FolderInput aria-hidden="true" />
          <span>{{ target.moveLabel }}</span>
        </button>
        <button
          v-if="target.copyLabel && target.onCopy"
          type="button"
          role="menuitem"
          class="tile-menu-item"
          data-testid="tile-menu-copy"
          @click="handleCopy"
        >
          <Copy aria-hidden="true" />
          <span>{{ target.copyLabel }}</span>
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
      :class="{ 'has-action': Boolean(tileMenu.toast.needsLogin || tileMenu.toast.actionLabel) }"
      role="status"
      aria-live="polite"
      data-testid="tile-menu-toast"
    >
      <span class="toast-message">{{ tileMenu.toast.message }}</span>
      <button
        v-if="tileMenu.toast.actionLabel"
        type="button"
        class="toast-action-btn"
        data-testid="tile-menu-toast-action"
        @click.stop="handleToastAction"
      >
        {{ tileMenu.toast.actionLabel }}
      </button>
      <button
        v-if="tileMenu.toast.needsLogin"
        type="button"
        class="toast-login-btn"
        @click.stop="goToLogin"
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
  gap: 0.125rem;
  min-width: 12rem;
  max-width: min(16rem, calc(100vw - 16px));
  padding: 0.25rem;
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-md, 12px);
  background: var(--surface-3);
  color: var(--ink);
  box-shadow: var(--shadow-md);
}

.tile-menu-divider {
  height: 1px;
  margin: 0.25rem 0.5rem;
  background: var(--border-subtle);
}

.tile-menu-item {
  display: flex;
  align-items: center;
  justify-content: flex-start;
  gap: 0.625rem;
  width: 100%;
  min-width: 0;
  min-height: 2.375rem;
  padding: 0.45rem 0.7rem;
  border: 0;
  border-radius: 8px;
  background: transparent;
  color: var(--ink);
  font: inherit;
  font-size: var(--text-meta, 0.8125rem);
  font-weight: 450;
  text-align: left;
  cursor: pointer;
  transition: background var(--motion-duration) var(--motion-easing), color var(--motion-duration) var(--motion-easing), opacity var(--motion-duration) var(--motion-easing);
}

.tile-menu-item:hover:not(:disabled),
.tile-menu-item:focus-visible {
  background: var(--surface-hover);
  outline: none;
}

.tile-menu-item:focus-visible {
  box-shadow: inset 0 0 0 1.5px var(--focus);
}

.tile-menu-item:active:not(:disabled) {
  background: var(--surface-hover);
  opacity: 0.76;
}

.tile-menu-item.is-active {
  font-weight: 600;
}

.tile-menu-item.is-danger {
  color: var(--danger);
}

.tile-menu-item.is-danger:hover:not(:disabled),
.tile-menu-item.is-danger:focus-visible {
  background: var(--danger-soft);
}

.tile-menu-item.is-danger svg {
  color: var(--danger);
}

.tile-menu-item svg {
  width: 1rem;
  height: 1rem;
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
  gap: 0.625rem;
  max-width: calc(100vw - 2rem);
  padding: 0.5rem 1rem;
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-pill, 999px);
  background: var(--surface-3);
  color: var(--ink);
  font-size: var(--text-meta, 0.8125rem);
  font-weight: 500;
  line-height: 1.4;
  white-space: nowrap;
  pointer-events: none;
  box-shadow: var(--shadow-md);
}

.tile-menu-toast.has-action {
  pointer-events: auto;
  padding-right: 0.5rem;
}

.toast-message {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
}

.toast-login-btn,
.toast-action-btn {
  display: inline-flex;
  align-items: center;
  min-height: 2rem;
  margin: -0.25rem 0;
  padding: 0 0.7rem;
  border: 0;
  border-radius: var(--radius-pill, 999px);
  background: var(--surface-2);
  color: var(--ink);
  font: inherit;
  font-size: var(--text-micro, 0.75rem);
  font-weight: 600;
  flex-shrink: 0;
  cursor: pointer;
  transition: background var(--motion-duration) var(--motion-easing), opacity var(--motion-duration) var(--motion-easing);
}

.toast-login-btn:hover,
.toast-action-btn:hover {
  background: var(--surface-hover);
}

.toast-login-btn:active,
.toast-action-btn:active {
  opacity: 0.78;
}

@media (max-width: 600px), (pointer: coarse) {
  .tile-menu-item {
    min-height: 2.75rem;
  }

  .toast-login-btn,
  .toast-action-btn {
    min-height: 2.5rem;
    margin: -0.35rem 0;
  }
}
</style>
