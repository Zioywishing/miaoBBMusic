<script setup lang="ts">
import { onMounted, onBeforeUnmount, ref } from 'vue'
import { UiIconButton } from '@/components/ui/controls'
import { X } from '@lucide/vue'

const props = withDefaults(defineProps<{ title: string; swipeDismiss?: boolean }>(), {
  swipeDismiss: false,
})
const emit = defineEmits<{ close: [] }>()
const panel = ref<HTMLDialogElement>()
const headerRef = ref<HTMLElement>()
let previous: Element | null = null
let activePointerId: number | null = null
let startX = 0
let startY = 0
let lockedY = false
let dragOffsetY = 0

const INTERACTIVE_EXCLUDE_SELECTOR = 'input, textarea, select, iframe, m-slider, [role="slider"]'

function prefersReducedMotion(): boolean {
  return typeof window !== 'undefined'
    && typeof window.matchMedia === 'function'
    && window.matchMedia('(prefers-reduced-motion: reduce)').matches
}

function isEveryScrollAncestorAtTop(target: Element | null, boundary: HTMLElement): boolean {
  if (boundary.scrollTop > 0) return false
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
  lockedY = false
  dragOffsetY = 0
}

function onPointerDown(event: PointerEvent) {
  if (!props.swipeDismiss) return
  if (typeof window === 'undefined' || window.innerWidth > 600) return
  if (event.pointerType === 'mouse' && event.button !== 0) return
  const el = panel.value
  if (!el) return
  const target = event.target instanceof Element ? event.target : null
  if (!target || target === el) return
  if (target.closest(INTERACTIVE_EXCLUDE_SELECTOR)) return

  const inHeaderZone = Boolean(
    target.closest('.drawer-handle')
    || (headerRef.value && headerRef.value.contains(target)),
  )
  if (!inHeaderZone && !isEveryScrollAncestorAtTop(target, el)) return

  activePointerId = event.pointerId
  startX = event.clientX
  startY = event.clientY
  lockedY = false
  dragOffsetY = 0
}

function onPointerMove(event: PointerEvent) {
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

  dragOffsetY = Math.max(0, Math.min(240, dy))
  if (!prefersReducedMotion()) {
    el.style.transform = dragOffsetY > 0 ? `translateY(${dragOffsetY}px)` : ''
  }
}

function onPointerUp(event: PointerEvent) {
  if (activePointerId === null || event.pointerId !== activePointerId) return
  const shouldClose = lockedY && dragOffsetY >= 60
  clearDragStyle()
  if (shouldClose) emit('close')
}

function onPointerCancel(event: PointerEvent) {
  if (activePointerId === null || event.pointerId !== activePointerId) return
  clearDragStyle()
}

onMounted(() => { previous = document.activeElement; panel.value?.showModal() })
onBeforeUnmount(() => {
  clearDragStyle()
  const element = panel.value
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
    aria-modal="true"
    :aria-label="title"
    :class="{ 'is-swipe-dismiss': swipeDismiss }"
    @cancel.prevent="emit('close')"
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
      <slot />
    </div>
  </dialog>
</template>
<style scoped>
dialog { width: min(27rem, calc(100% - 2rem)); max-height: 85dvh; margin: auto; padding: 0; overflow: auto; color: var(--ink); background: var(--surface); border: 1px solid var(--line); border-radius: .4rem; }
dialog::backdrop { background: #0004; }
.dialog-body { padding: 1.5rem; }
.drawer-handle { display: none; width: 2rem; height: .25rem; border-radius: 999px; background: var(--line); margin: -.35rem auto .75rem; touch-action: none; }
header { display: flex; align-items: center; justify-content: space-between; gap: 1rem; margin-bottom: 1.25rem; }
header button { margin: -.5rem -.5rem -.5rem 0; }
@media (max-width: 600px) {
  .drawer-handle { display: block; }
  dialog.is-swipe-dismiss .dialog-body { padding: 1rem 1.15rem 1.25rem; }
  dialog.is-swipe-dismiss header { margin-bottom: .9rem; touch-action: none; }
}
</style>
