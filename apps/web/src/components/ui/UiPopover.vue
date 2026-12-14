<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { findClosestScrollSurface } from '@/utils/scrollSurface'

const VIEWPORT_MARGIN_PX = 8
const ANCHOR_GAP_PX = 6

const props = withDefaults(
  defineProps<{
    label: string
    align?: 'left' | 'right' | 'auto'
    collisionAnchor?: HTMLElement | null
  }>(),
  {
    align: 'auto',
    collisionAnchor: null,
  },
)

const root = ref<HTMLElement | null>(null)
const triggerRef = ref<HTMLButtonElement | null>(null)
const contentRef = ref<HTMLElement | null>(null)
const open = ref(false)
const posLeft = ref(VIEWPORT_MARGIN_PX)
const posTop = ref(VIEWPORT_MARGIN_PX)
const posMaxHeight = ref<number | null>(null)
const posOrigin = ref('top right')

const contentStyle = computed(() => ({
  left: `${Math.round(posLeft.value)}px`,
  top: `${Math.round(posTop.value)}px`,
  maxHeight: posMaxHeight.value ? `${Math.round(posMaxHeight.value)}px` : undefined,
  transformOrigin: posOrigin.value,
}))

function readTopChromeClearance(triggerEl: HTMLElement): number {
  if (typeof document === 'undefined' || typeof getComputedStyle !== 'function') return VIEWPORT_MARGIN_PX
  if (triggerEl.closest('dialog, .player-view.is-fullscreen')) return VIEWPORT_MARGIN_PX
  const topbar = document.querySelector<HTMLElement>('.shell:not(.immersive) > .topbar')
  if (!topbar) return VIEWPORT_MARGIN_PX
  const style = getComputedStyle(topbar)
  if (style.display === 'none' || style.visibility === 'hidden') return VIEWPORT_MARGIN_PX
  const rect = topbar.getBoundingClientRect()
  if (rect.height > 0 && rect.bottom > 0) {
    return Math.max(VIEWPORT_MARGIN_PX, Math.round(rect.bottom) + VIEWPORT_MARGIN_PX)
  }
  return VIEWPORT_MARGIN_PX
}

function readBottomChromeClearance(triggerEl: HTMLElement, vh: number): number {
  if (typeof document === 'undefined' || typeof getComputedStyle !== 'function') return 0
  if (triggerEl.closest('dialog, .player-view.is-fullscreen')) return 0
  let clearance = 0
  const chromeSelectors = [
    '[data-testid="mini-player-bar"]',
    '.mini-player-bar',
    '[data-testid="phone-bottom-nav"]:not(.is-hidden)',
  ]
  for (const selector of chromeSelectors) {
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

let didAutoScrollOnOpen = false

function updatePosition(allowAutoScroll = false) {
  if (!open.value || typeof window === 'undefined') return
  const triggerEl = triggerRef.value
  const popEl = contentRef.value
  if (!triggerEl || !popEl) return

  let triggerRect = triggerEl.getBoundingClientRect()
  const popRect = popEl.getBoundingClientRect()
  const vw = window.innerWidth || 1024
  const vh = window.innerHeight || 768

  const rawWidth = Math.max(popEl.offsetWidth || 0, popRect.width || 0)
  const rawHeight = Math.max(popEl.offsetHeight || 0, popRect.height || 0)
  const popWidth = rawWidth > 0 ? rawWidth : 152
  const measuredHeight = rawHeight > 0 ? rawHeight : 120

  let left: number
  let originX = 'right'
  if (props.align === 'left') {
    left = triggerRect.left
    originX = 'left'
  } else if (props.align === 'right') {
    left = triggerRect.right - popWidth
    originX = 'right'
  } else {
    const rightAlignedLeft = triggerRect.right - popWidth
    const leftAlignedRight = triggerRect.left + popWidth
    if (rightAlignedLeft >= VIEWPORT_MARGIN_PX) {
      left = rightAlignedLeft
      originX = 'right'
    } else if (leftAlignedRight <= vw - VIEWPORT_MARGIN_PX) {
      left = triggerRect.left
      originX = 'left'
    } else {
      left = rightAlignedLeft
      originX = 'center'
    }
  }

  const maxLeft = Math.max(VIEWPORT_MARGIN_PX, vw - popWidth - VIEWPORT_MARGIN_PX)
  left = Math.min(Math.max(VIEWPORT_MARGIN_PX, left), maxLeft)

  const topMin = readTopChromeClearance(triggerEl)
  const bottomClearance = readBottomChromeClearance(triggerEl, vh)
  const usableBottom = Math.max(topMin + 40, vh - bottomClearance - VIEWPORT_MARGIN_PX)
  const maxViewportHeight = Math.max(80, usableBottom - topMin)
  const naturalHeight =
    popEl.scrollHeight > measuredHeight ? popEl.scrollHeight : measuredHeight
  const popHeight = Math.min(naturalHeight, maxViewportHeight)

  const avoidEl = props.collisionAnchor ?? null
  let avoidRect = avoidEl ? avoidEl.getBoundingClientRect() : null
  const hasAvoid = Boolean(avoidRect && (avoidRect.height > 0 || avoidRect.width > 0))

  if (hasAvoid && avoidEl && avoidRect) {
    let avoidTop = Math.min(triggerRect.top, avoidRect.top)
    let avoidBottom = Math.max(triggerRect.bottom, avoidRect.bottom)
    let spaceBelow = usableBottom - avoidBottom - ANCHOR_GAP_PX
    let spaceAbove = avoidTop - topMin - ANCHOR_GAP_PX

    if (allowAutoScroll && !didAutoScrollOnOpen && spaceBelow < popHeight && spaceAbove < popHeight) {
      didAutoScrollOnOpen = true
      const surface = findClosestScrollSurface(avoidEl, 'y')
      if (surface) {
        const surfaceRect = surface.getBoundingClientRect()
        const minAnchorTop = Math.max(topMin, surfaceRect.top) + VIEWPORT_MARGIN_PX
        const maxUpwardShift = Math.max(0, avoidTop - minAnchorTop)
        const maxScrollAdvance = Math.max(
          0,
          surface.scrollHeight - surface.clientHeight - surface.scrollTop,
        )
        const needed = popHeight - spaceBelow + VIEWPORT_MARGIN_PX
        const delta = Math.min(needed, maxUpwardShift, maxScrollAdvance)
        if (delta > 4) {
          surface.scrollTop += delta
          triggerRect = triggerEl.getBoundingClientRect()
          avoidRect = avoidEl.getBoundingClientRect()
          avoidTop = Math.min(triggerRect.top, avoidRect.top)
          avoidBottom = Math.max(triggerRect.bottom, avoidRect.bottom)
          spaceBelow = usableBottom - avoidBottom - ANCHOR_GAP_PX
          spaceAbove = avoidTop - topMin - ANCHOR_GAP_PX
        }
      }
    }

    const flipUp = spaceBelow < popHeight && spaceAbove > spaceBelow
    let top: number
    let maxHeight: number
    if (flipUp) {
      const availableAbove = Math.floor(spaceAbove)
      if (availableAbove >= 80) {
        const placedHeight = Math.min(popHeight, availableAbove)
        top = Math.max(topMin, avoidTop - placedHeight - ANCHOR_GAP_PX)
        maxHeight = availableAbove
      } else {
        maxHeight = maxViewportHeight
        top = topMin
      }
    } else {
      const availableBelow = Math.floor(spaceBelow)
      if (availableBelow >= 80) {
        top = avoidBottom + ANCHOR_GAP_PX
        maxHeight = availableBelow
      } else {
        maxHeight = maxViewportHeight
        const maxTop = Math.max(topMin, usableBottom - Math.min(popHeight, maxHeight))
        top = Math.min(Math.max(topMin, avoidBottom + ANCHOR_GAP_PX), maxTop)
      }
    }

    posLeft.value = left
    posTop.value = top
    posMaxHeight.value = maxHeight
    posOrigin.value = `${flipUp ? 'bottom' : 'top'} ${originX}`
    return
  }

  const spaceBelow = usableBottom - triggerRect.bottom - ANCHOR_GAP_PX
  const spaceAbove = triggerRect.top - topMin - ANCHOR_GAP_PX
  const flipUp = spaceBelow < popHeight && spaceAbove > spaceBelow

  let top = flipUp
    ? triggerRect.top - popHeight - ANCHOR_GAP_PX
    : triggerRect.bottom + ANCHOR_GAP_PX

  const maxAvailableHeight = Math.max(80, flipUp ? spaceAbove : Math.max(spaceBelow, usableBottom - topMin))
  const clampedHeight = Math.min(popHeight, maxAvailableHeight)
  const maxTop = Math.max(topMin, usableBottom - clampedHeight)
  top = Math.min(Math.max(topMin, top), maxTop)

  posLeft.value = left
  posTop.value = top
  posMaxHeight.value = maxViewportHeight
  posOrigin.value = `${flipUp ? 'bottom' : 'top'} ${originX}`
}

function close(restoreFocus = true) {
  if (!open.value) return
  open.value = false
  if (restoreFocus) {
    triggerRef.value?.focus({ preventScroll: true })
  }
}

function outside(event: PointerEvent) {
  if (!open.value) return
  if (!root.value?.contains(event.target as Node)) {
    open.value = false
  }
}

let openedAt = 0

function onScroll(event: Event) {
  if (!open.value) return
  if (contentRef.value && event.target instanceof Node && contentRef.value.contains(event.target)) {
    return
  }
  const now = typeof performance !== 'undefined' ? performance.now() : Date.now()
  if (now - openedAt < 200) {
    updatePosition()
    return
  }
  open.value = false
}

function onResize() {
  if (!open.value) return
  open.value = false
}

let openListenersAttached = false
let attachedHostDialog: HTMLDialogElement | null = null

function onEscape(event: KeyboardEvent) {
  if (!open.value || event.key !== 'Escape') return
  event.preventDefault()
  event.stopImmediatePropagation()
  if (attachedHostDialog) {
    attachedHostDialog.dataset.popoverEscTs = String(Date.now())
  }
  close(true)
}

function onDialogCancel(event: Event) {
  if (!open.value) return
  event.preventDefault()
  event.stopImmediatePropagation()
  close(true)
}

function attachOpenListeners() {
  if (openListenersAttached || typeof window === 'undefined') return
  openListenersAttached = true
  document.addEventListener('scroll', onScroll, { capture: true, passive: true })
  window.addEventListener('resize', onResize, { passive: true })
  window.addEventListener('keydown', onEscape, { capture: true })
  attachedHostDialog = root.value?.closest('dialog') ?? null
  attachedHostDialog?.addEventListener('cancel', onDialogCancel, { capture: true })
}

function detachOpenListeners() {
  if (!openListenersAttached || typeof window === 'undefined') return
  openListenersAttached = false
  document.removeEventListener('scroll', onScroll, { capture: true })
  window.removeEventListener('resize', onResize)
  window.removeEventListener('keydown', onEscape, { capture: true })
  attachedHostDialog?.removeEventListener('cancel', onDialogCancel, { capture: true })
  attachedHostDialog = null
}

let repositionRafId: number | null = null
let repositionTimer: ReturnType<typeof setTimeout> | null = null
let contentResizeObserver: ResizeObserver | null = null
let lastObservedHeight = 0

function detachContentObserver() {
  contentResizeObserver?.disconnect()
  contentResizeObserver = null
  lastObservedHeight = 0
}

function attachContentObserver() {
  detachContentObserver()
  if (!open.value || !contentRef.value || typeof ResizeObserver === 'undefined') return
  lastObservedHeight = contentRef.value.getBoundingClientRect().height
  contentResizeObserver = new ResizeObserver((entries) => {
    if (!open.value) return
    const nextHeight = entries[0]?.contentRect.height ?? 0
    if (Math.abs(nextHeight - lastObservedHeight) > 1) {
      lastObservedHeight = nextHeight
      updatePosition(false)
    }
  })
  contentResizeObserver.observe(contentRef.value)
}

function clearPendingReposition() {
  if (repositionRafId !== null && typeof cancelAnimationFrame === 'function') {
    cancelAnimationFrame(repositionRafId)
    repositionRafId = null
  }
  if (repositionTimer !== null) {
    clearTimeout(repositionTimer)
    repositionTimer = null
  }
}

function reposition() {
  if (!open.value) return
  updatePosition(false)
}

function scheduleReposition() {
  clearPendingReposition()
  if (typeof requestAnimationFrame === 'function') {
    repositionRafId = requestAnimationFrame(() => {
      repositionRafId = null
      if (open.value) updatePosition(false)
    })
  }
  repositionTimer = setTimeout(() => {
    repositionTimer = null
    if (open.value) updatePosition(false)
  }, 80)
}

watch(open, (isOpen) => {
  if (isOpen) {
    didAutoScrollOnOpen = false
    openedAt = typeof performance !== 'undefined' ? performance.now() : Date.now()
    attachOpenListeners()
    void nextTick(() => {
      updatePosition(true)
      attachContentObserver()
      scheduleReposition()
    })
  } else {
    didAutoScrollOnOpen = false
    clearPendingReposition()
    detachContentObserver()
    detachOpenListeners()
  }
})

defineExpose({
  reposition,
})

onMounted(() => document.addEventListener('pointerdown', outside))
onBeforeUnmount(() => {
  document.removeEventListener('pointerdown', outside)
  clearPendingReposition()
  detachContentObserver()
  detachOpenListeners()
})
</script>
<template>
  <div ref="root" class="ui-popover">
    <button
      ref="triggerRef"
      type="button"
      class="ui-icon-button"
      :aria-label="label"
      :aria-expanded="open"
      @click="open = !open"
    >
      <slot name="trigger">{{ label }}</slot>
    </button>
    <Transition name="popover-motion">
      <div
        v-if="open"
        ref="contentRef"
        class="ui-popover-content"
        data-scroll-surface="y"
        :style="contentStyle"
        @click="close(true)"
      >
        <slot />
      </div>
    </Transition>
  </div>
</template>
<style scoped>
.ui-popover {
  position: relative;
}

.ui-popover-content {
  position: fixed;
  z-index: 60;
  min-width: 9.5rem;
  max-width: calc(100vw - 16px);
  overflow-y: auto;
  overflow-x: clip;
  overscroll-behavior: contain;
  padding: 0.25rem;
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-md, 12px);
  background: var(--surface-3);
  color: var(--ink);
  box-shadow: var(--shadow-md);
}

.ui-popover-content :deep(button) {
  width: 100%;
  min-height: 2.35rem;
  padding: 0.45rem 0.7rem;
  justify-content: flex-start;
  border: 0;
  border-radius: 8px;
  background: transparent;
  color: var(--ink);
}

.ui-popover-content :deep(button:hover:not(:disabled)) {
  background: var(--surface-hover);
}
</style>
