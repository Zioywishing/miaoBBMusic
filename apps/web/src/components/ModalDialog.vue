<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref } from 'vue'
import { X } from '@lucide/vue'
import { UiIconButton } from '@/components/ui/controls'

const props = withDefaults(defineProps<{ title: string; swipeDismiss?: boolean }>(), {
  swipeDismiss: false,
})
const emit = defineEmits<{ close: [] }>()
const panel = ref<HTMLDialogElement>()
const headerRef = ref<HTMLElement>()
const bodyRef = ref<HTMLElement>()
let previous: Element | null = null
let activePointerId: number | null = null
let activeTouchId: number | null = null
let touchInHeaderZone = false
let touchStartTarget: Element | null = null
let startX = 0
let startY = 0
let lockedY = false
let dragOffsetY = 0

const INTERACTIVE_EXCLUDE_SELECTOR = 'input, textarea, select, iframe, m-slider, [role="slider"], .ui-popover-content, [data-no-pull-refresh]'

function prefersReducedMotion(): boolean {
  return typeof window !== 'undefined'
    && typeof window.matchMedia === 'function'
    && window.matchMedia('(prefers-reduced-motion: reduce)').matches
}

function isEveryScrollAncestorAtTop(target: Element | null, boundary: HTMLElement): boolean {
  if (boundary.scrollTop > 0) return false
  if (bodyRef.value && bodyRef.value.scrollTop > 0) return false
  let node: Element | null = target
  while (node && node !== boundary) {
    if (node instanceof HTMLElement && node.scrollHeight > node.clientHeight + 1 && node.scrollTop > 0) {
      return false
    }
    node = node.parentElement
  }
  return true
}

function clearDragStyle() {
  const el = panel.value
  if (el) {
    el.style.transform = ''
    el.style.transition = ''
  }
  activePointerId = null
  activeTouchId = null
  touchInHeaderZone = false
  touchStartTarget = null
  lockedY = false
  dragOffsetY = 0
}

function isInHeaderZone(target: Element): boolean {
  return Boolean(
    target.closest('.drawer-handle')
    || (headerRef.value && headerRef.value.contains(target)),
  )
}

function findTrackedTouch(list: TouchList, id: number): Touch | null {
  for (let i = 0; i < list.length; i++) {
    const item = list.item(i)
    if (item && item.identifier === id) return item
  }
  return null
}

function onTouchStart(event: TouchEvent) {
  if (!props.swipeDismiss) return
  if (typeof window === 'undefined' || window.innerWidth > 600) return
  if (event.touches.length !== 1) return
  const el = panel.value
  const touch = event.touches.item(0)
  if (!el || !touch) return
  const target = event.target instanceof Element ? event.target : null
  if (!target || target === el) return
  if (target.closest(INTERACTIVE_EXCLUDE_SELECTOR)) return

  const inHeader = isInHeaderZone(target)
  if (!inHeader && !isEveryScrollAncestorAtTop(target, el)) return

  activePointerId = null
  activeTouchId = touch.identifier
  touchInHeaderZone = inHeader
  touchStartTarget = target
  startX = touch.clientX
  startY = touch.clientY
  lockedY = false
  dragOffsetY = 0
}

function onTouchMove(event: TouchEvent) {
  if (activeTouchId === null) return
  const el = panel.value
  const touch = findTrackedTouch(event.touches, activeTouchId)
  if (!el || !touch) return

  const dx = touch.clientX - startX
  const dy = touch.clientY - startY

  if (!lockedY) {
    if (dy < -6 || Math.abs(dx) > Math.max(12, Math.abs(dy))) {
      clearDragStyle()
      return
    }
    if (dy > 8 && dy > Math.abs(dx)) {
      if (!touchInHeaderZone && !isEveryScrollAncestorAtTop(touchStartTarget, el)) {
        clearDragStyle()
        return
      }
      lockedY = true
      el.style.transition = 'none'
    } else {
      return
    }
  }

  if (event.cancelable) event.preventDefault()
  dragOffsetY = Math.max(0, Math.min(280, dy))
  if (!prefersReducedMotion()) {
    el.style.transform = dragOffsetY > 0 ? `translateY(${dragOffsetY}px)` : ''
  }
}

function onTouchEnd(event: TouchEvent) {
  if (activeTouchId === null) return
  const ended = findTrackedTouch(event.changedTouches, activeTouchId)
  if (!ended && findTrackedTouch(event.touches, activeTouchId)) return
  const shouldClose = lockedY && dragOffsetY >= 60
  clearDragStyle()
  if (shouldClose) emit('close')
}

function onTouchCancel() {
  if (activeTouchId === null) return
  clearDragStyle()
}

function onPointerDown(event: PointerEvent) {
  if (activeTouchId !== null) return
  if (!props.swipeDismiss) return
  if (typeof window === 'undefined' || window.innerWidth > 600) return
  if (event.pointerType === 'mouse' && event.button !== 0) return
  const el = panel.value
  if (!el) return
  const target = event.target instanceof Element ? event.target : null
  if (!target || target === el) return
  if (target.closest(INTERACTIVE_EXCLUDE_SELECTOR)) return

  const inHeaderZone = isInHeaderZone(target)
  if (!inHeaderZone && !isEveryScrollAncestorAtTop(target, el)) return

  activePointerId = event.pointerId
  startX = event.clientX
  startY = event.clientY
  lockedY = false
  dragOffsetY = 0
}

function onPointerMove(event: PointerEvent) {
  if (activeTouchId !== null) return
  if (activePointerId === null || event.pointerId !== activePointerId) return
  const el = panel.value
  if (!el) return
  const dx = event.clientX - startX
  const dy = event.clientY - startY

  if (!lockedY) {
    if (dy < -6 || Math.abs(dx) > Math.max(12, Math.abs(dy))) {
      clearDragStyle()
      return
    }
    if (dy >= 10 && dy > Math.abs(dx) * 1.5) {
      lockedY = true
      el.style.transition = 'none'
    } else {
      return
    }
  }

  dragOffsetY = Math.max(0, Math.min(280, dy))
  if (!prefersReducedMotion()) {
    el.style.transform = dragOffsetY > 0 ? `translateY(${dragOffsetY}px)` : ''
  }
}

function onPointerUp(event: PointerEvent) {
  if (activeTouchId !== null) return
  if (activePointerId === null || event.pointerId !== activePointerId) return
  const shouldClose = lockedY && dragOffsetY >= 60
  clearDragStyle()
  if (shouldClose) emit('close')
}

function onPointerCancel(event: PointerEvent) {
  if (activeTouchId !== null) return
  if (activePointerId === null || event.pointerId !== activePointerId) return
  clearDragStyle()
}

let escClearTimer: ReturnType<typeof setTimeout> | null = null

function onDialogKeyUp(event: KeyboardEvent) {
  if (event.key !== 'Escape') return
  const el = panel.value
  const captured = el?.dataset.popoverEscTs
  if (!el || !captured) return
  if (escClearTimer !== null) clearTimeout(escClearTimer)
  escClearTimer = setTimeout(() => {
    escClearTimer = null
    if (el.dataset.popoverEscTs === captured) {
      delete el.dataset.popoverEscTs
    }
  }, 0)
}

onMounted(() => {
  previous = document.activeElement
  const el = panel.value
  el?.showModal()
  if (el) {
    el.addEventListener('touchstart', onTouchStart, { passive: true })
    el.addEventListener('touchmove', onTouchMove, { passive: false })
    el.addEventListener('touchend', onTouchEnd, { passive: true })
    el.addEventListener('touchcancel', onTouchCancel, { passive: true })
    el.addEventListener('keyup', onDialogKeyUp)
  }
})

function onDialogCancel() {
  const el = panel.value
  if (el?.querySelector('.ui-popover-content:not(.popover-motion-leave-active):not(.popover-motion-leave-to)')) {
    if (el.dataset.popoverEscTs !== undefined) {
      delete el.dataset.popoverEscTs
    }
    return
  }
  const escTs = Number(el?.dataset.popoverEscTs ?? '0')
  if (escTs > 0 && Date.now() - escTs < 80) {
    if (el) delete el.dataset.popoverEscTs
    return
  }
  if (el && el.dataset.popoverEscTs !== undefined) {
    delete el.dataset.popoverEscTs
  }
  emit('close')
}

onBeforeUnmount(() => {
  if (escClearTimer !== null) {
    clearTimeout(escClearTimer)
    escClearTimer = null
  }
  const element = panel.value
  if (element) {
    element.removeEventListener('touchstart', onTouchStart)
    element.removeEventListener('touchmove', onTouchMove)
    element.removeEventListener('touchend', onTouchEnd)
    element.removeEventListener('touchcancel', onTouchCancel)
    element.removeEventListener('keyup', onDialogKeyUp)
  }
  clearDragStyle()
  const restore = () => { if (previous instanceof HTMLElement && previous.isConnected && !previous.closest('[inert]')) previous.focus({ preventScroll: true }) }
  if (!element?.isConnected) { restore(); return }
  const observer = new MutationObserver(() => { if (!element.isConnected) { observer.disconnect(); restore() } })
  // The dialog stays in the top layer through its leave transition. Removing
  // it closes it natively; closing here would skip the animation entirely.
  observer.observe(document.documentElement, { childList: true, subtree: true })
})
</script>
<template>
  <dialog
    ref="panel"
    class="modal"
    aria-modal="true"
    :aria-label="title"
    :class="{ 'is-swipe-dismiss': swipeDismiss }"
    @cancel.prevent="onDialogCancel"
    @click="event => { if (event.target === panel) emit('close') }"
    @pointerdown="onPointerDown"
    @pointermove="onPointerMove"
    @pointerup="onPointerUp"
    @pointercancel="onPointerCancel"
  >
    <div class="dialog-body">
      <div v-if="swipeDismiss" class="drawer-handle" aria-hidden="true" data-testid="drawer-handle" />
      <header ref="headerRef">
        <h2>{{ title }}</h2>
        <UiIconButton aria-label="关闭" @click="emit('close')"><X /></UiIconButton>
      </header>
      <div ref="bodyRef" class="modal-body" data-scroll-surface="y">
        <slot />
      </div>
    </div>
  </dialog>
</template>
<style scoped>
dialog.modal {
  width: min(28rem, calc(100% - 2rem));
  max-height: 85dvh;
  margin: auto;
  padding: 0;
  overflow: clip;
  color: var(--ink);
  background: var(--surface-3);
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-lg, 16px);
  box-shadow: var(--shadow-lg);
}

dialog.modal[open] {
  display: flex;
  flex-direction: column;
}

dialog.modal::backdrop {
  background: var(--scrim-backdrop);
}

.dialog-body {
  display: flex;
  flex-direction: column;
  flex: 1 1 auto;
  min-height: 0;
  overflow: clip;
  padding: 0;
}

.drawer-handle {
  display: none;
  flex-shrink: 0;
  width: 2.25rem;
  height: 0.25rem;
  border-radius: var(--radius-pill, 999px);
  background: var(--border-strong);
  margin: 0.7rem auto 0.45rem;
  touch-action: none;
}

header {
  flex-shrink: 0;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 1rem;
  padding: 1.25rem 1.5rem 0.9rem;
}

header h2 {
  margin: 0;
  font-size: var(--text-section, 0.9375rem);
  font-weight: 600;
  line-height: var(--lh-tight, 1.35);
  letter-spacing: -0.01em;
  color: var(--ink);
}

header button {
  margin: -0.35rem -0.45rem -0.35rem 0;
}

.modal-body {
  flex: 1 1 auto;
  min-height: 0;
  overflow-y: auto;
  overflow-x: clip;
  overscroll-behavior: contain;
  padding: 0 1.5rem 1.5rem;
}

dialog.modal.command-dialog .modal-body {
  padding: 0;
  overflow: clip;
}

@media (max-width: 600px) {
  .drawer-handle {
    display: block;
  }

  dialog.modal.is-swipe-dismiss header {
    padding: 0.2rem 1.25rem 0.75rem;
    touch-action: none;
  }

  dialog.modal.is-swipe-dismiss .modal-body {
    padding: 0 1.25rem 1.25rem;
  }
}
</style>
