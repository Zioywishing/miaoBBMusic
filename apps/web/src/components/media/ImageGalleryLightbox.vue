<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onDeactivated, ref, watch } from 'vue'
import { ChevronLeft, ChevronRight, X, ZoomIn, ZoomOut } from '@lucide/vue'
import { registerBackHandler } from '@/app/navigation/back'

defineOptions({ name: 'ImageGalleryLightbox' })

const props = withDefaults(
  defineProps<{
    images: string[]
    initialIndex?: number
    open: boolean
    ariaLabel?: string
    imageAlt?: string
    testId?: string
    returnFocusEl?: HTMLElement | null
  }>(),
  {
    initialIndex: 0,
    ariaLabel: '图片预览',
    imageAlt: '原图预览',
    testId: 'image-gallery-lightbox',
    returnFocusEl: null,
  },
)

const emit = defineEmits<{
  close: []
}>()

const LIGHTBOX_EDGE_GUARD_PX = 28
const LIGHTBOX_SWIPE_LOCK_PX = 10
const LIGHTBOX_SWIPE_THRESHOLD_PX = 48
const LIGHTBOX_SWIPE_RATIO = 1.3
const LIGHTBOX_PAN_LIMIT_PX = 320

const validImages = computed(() =>
  props.images.filter((url): url is string => typeof url === 'string' && url.trim().length > 0),
)
const isVisible = computed(() => props.open && validImages.value.length > 0)

const dialogRef = ref<HTMLDialogElement | null>(null)
const currentIndex = ref(0)
const zoomed = ref(false)
const isDragging = ref(false)
const pan = ref({ x: 0, y: 0 })
const swipeX = ref(0)

let pointerId: number | null = null
let startX = 0
let startY = 0
let panOriginX = 0
let panOriginY = 0
let gestureAxis: 'none' | 'x' | 'y' | 'pan' = 'none'
let suppressBackdropClick = false
let keyListenerAttached = false
let capturedReturnEl: HTMLElement | null = null
let activeDialogEl: HTMLDialogElement | null = null

const currentSrc = computed(() => validImages.value[currentIndex.value] ?? '')
const count = computed(() => validImages.value.length)
const isMulti = computed(() => count.value > 1)
const canPrev = computed(() => currentIndex.value > 0)
const canNext = computed(() => currentIndex.value < count.value - 1)

const imageStyle = computed((): Record<string, string> => {
  if (zoomed.value) {
    return {
      transform: `translate3d(${pan.value.x}px, ${pan.value.y}px, 0) scale(2)`,
    }
  }
  if (swipeX.value !== 0) {
    return {
      transform: `translate3d(${swipeX.value}px, 0, 0)`,
    }
  }
  return {}
})

function prefersReducedMotion(): boolean {
  return (
    typeof window !== 'undefined' &&
    typeof window.matchMedia === 'function' &&
    window.matchMedia('(prefers-reduced-motion: reduce)').matches
  )
}

function resetGesture() {
  pointerId = null
  gestureAxis = 'none'
  isDragging.value = false
  swipeX.value = 0
}

function attachKeyListener() {
  if (keyListenerAttached || typeof window === 'undefined') return
  window.addEventListener('keydown', onKeydown, true)
  keyListenerAttached = true
}

function detachKeyListener() {
  if (!keyListenerAttached || typeof window === 'undefined') return
  window.removeEventListener('keydown', onKeydown, true)
  keyListenerAttached = false
}

function clampIndex(idx: number): number {
  const max = Math.max(0, validImages.value.length - 1)
  return Math.max(0, Math.min(idx, max))
}

function isDialogStillModal(): boolean {
  const el = dialogRef.value ?? activeDialogEl
  return Boolean(el && el.isConnected && (el.open || el.hasAttribute('open')))
}

function restoreReturnFocus() {
  const el = capturedReturnEl
  if (!el || !el.isConnected) {
    capturedReturnEl = null
    return
  }
  if (isDialogStillModal()) {
    return
  }
  capturedReturnEl = null
  if (el.closest('[inert]')) {
    return
  }
  el.focus({ preventScroll: true })
}

function openDialogElement() {
  const el = dialogRef.value
  if (!el) return
  activeDialogEl = el
  if (el.open) return
  if (typeof el.showModal === 'function') {
    try {
      el.showModal()
      return
    } catch {
      // Fallback for non-connected or test environments where showModal throws
    }
  }
  el.setAttribute('open', '')
}

function closeDialogElement(targetEl?: Element | null) {
  const el =
    (targetEl instanceof HTMLDialogElement ? targetEl : null) ??
    dialogRef.value ??
    activeDialogEl
  if (el && el === activeDialogEl) {
    activeDialogEl = null
  }
  if (!el) return
  if (typeof el.close === 'function' && el.open) {
    try {
      el.close()
    } catch {
      // Ignore close errors in test DOM
    }
  }
  if (el.hasAttribute('open')) {
    el.removeAttribute('open')
  }
}

function requestClose(restoreFocus = true) {
  if (!isVisible.value && !keyListenerAttached) return
  detachKeyListener()
  resetGesture()
  if (!restoreFocus) {
    capturedReturnEl = null
  }
  emit('close')
  if (restoreFocus) {
    void nextTick(() => {
      // In real browsers, <Transition name="dialog-motion"> keeps activeDialogEl connected
      // and modal-open during the ~160ms leave animation, so isDialogStillModal() stays true
      // and focus restore cleanly waits for onAfterLeave(el). In test environments where
      // <Transition> is stubbed, Vue removes the dialog immediately and @after-leave does not fire.
      if (!isVisible.value && !isDialogStillModal()) {
        activeDialogEl = null
        restoreReturnFocus()
      }
    })
  }
}

function onAfterLeave(el?: Element) {
  if (isVisible.value) return
  closeDialogElement(el)
  activeDialogEl = null
  zoomed.value = false
  pan.value = { x: 0, y: 0 }
  resetGesture()
  restoreReturnFocus()
}

function step(delta: -1 | 1) {
  if (!isVisible.value) return
  const nextIndex = currentIndex.value + delta
  if (nextIndex < 0 || nextIndex >= count.value) return
  zoomed.value = false
  pan.value = { x: 0, y: 0 }
  resetGesture()
  currentIndex.value = nextIndex
}

function toggleZoom() {
  if (!isVisible.value) return
  zoomed.value = !zoomed.value
  pan.value = { x: 0, y: 0 }
  resetGesture()
}

function onKeydown(event: KeyboardEvent) {
  if (!isVisible.value) return
  if (event.key === 'Escape') {
    event.preventDefault()
    event.stopImmediatePropagation()
    requestClose(true)
    return
  }
  if (event.key === 'ArrowLeft') {
    event.preventDefault()
    event.stopImmediatePropagation()
    step(-1)
    return
  }
  if (event.key === 'ArrowRight') {
    event.preventDefault()
    event.stopImmediatePropagation()
    step(1)
    return
  }
  if ([' ', 'f', 'F', 'm', 'M', 'ArrowUp', 'ArrowDown'].includes(event.key)) {
    event.stopImmediatePropagation()
  }
}

function onBackdropClick() {
  if (suppressBackdropClick) {
    suppressBackdropClick = false
    return
  }
  requestClose(true)
}

function captureStagePointer(event: PointerEvent) {
  const stage = event.currentTarget as HTMLElement | null
  if (stage && typeof stage.setPointerCapture === 'function') {
    try {
      stage.setPointerCapture(event.pointerId)
    } catch {
      // Ignore synthetic/test pointer events without an active pointer
    }
  }
}

function releaseStagePointer(event: PointerEvent) {
  const stage = event.currentTarget as HTMLElement | null
  if (stage && typeof stage.releasePointerCapture === 'function') {
    try {
      if (typeof stage.hasPointerCapture !== 'function' || stage.hasPointerCapture(event.pointerId)) {
        stage.releasePointerCapture(event.pointerId)
      }
    } catch {
      // Ignore release errors when capture is no longer active
    }
  }
}

function onStagePointerDown(event: PointerEvent) {
  if (!isVisible.value) return
  if (event.pointerType === 'mouse' && event.button !== 0) return
  if (zoomed.value) {
    pointerId = event.pointerId
    startX = event.clientX
    startY = event.clientY
    panOriginX = pan.value.x
    panOriginY = pan.value.y
    gestureAxis = 'pan'
    isDragging.value = true
    suppressBackdropClick = false
    captureStagePointer(event)
    return
  }
  if (!isMulti.value) return
  const viewportW = typeof window !== 'undefined' ? window.innerWidth : 0
  if (
    viewportW > 0 &&
    (event.clientX < LIGHTBOX_EDGE_GUARD_PX || event.clientX > viewportW - LIGHTBOX_EDGE_GUARD_PX)
  ) {
    return
  }
  pointerId = event.pointerId
  startX = event.clientX
  startY = event.clientY
  gestureAxis = 'none'
  isDragging.value = false
  suppressBackdropClick = false
  swipeX.value = 0
  captureStagePointer(event)
}

function onStagePointerMove(event: PointerEvent) {
  if (pointerId === null || event.pointerId !== pointerId) return
  const dx = event.clientX - startX
  const dy = event.clientY - startY
  if (gestureAxis === 'pan') {
    if (Math.hypot(dx, dy) > 4) suppressBackdropClick = true
    pan.value = {
      x: Math.max(-LIGHTBOX_PAN_LIMIT_PX, Math.min(LIGHTBOX_PAN_LIMIT_PX, Math.round(panOriginX + dx))),
      y: Math.max(-LIGHTBOX_PAN_LIMIT_PX, Math.min(LIGHTBOX_PAN_LIMIT_PX, Math.round(panOriginY + dy))),
    }
    return
  }
  if (gestureAxis === 'none') {
    if (Math.hypot(dx, dy) < LIGHTBOX_SWIPE_LOCK_PX) return
    if (Math.abs(dx) > Math.abs(dy) * LIGHTBOX_SWIPE_RATIO) {
      gestureAxis = 'x'
      isDragging.value = true
      suppressBackdropClick = true
    } else {
      gestureAxis = 'y'
      return
    }
  }
  if (gestureAxis !== 'x') return
  swipeX.value = prefersReducedMotion() ? 0 : Math.max(-96, Math.min(96, Math.round(dx * 0.45)))
}

function onStagePointerUp(event: PointerEvent) {
  if (pointerId === null || event.pointerId !== pointerId) return
  releaseStagePointer(event)
  const dx = event.clientX - startX
  const dy = event.clientY - startY
  const mode = gestureAxis
  resetGesture()
  if (mode !== 'x' || zoomed.value) return
  if (Math.abs(dx) >= LIGHTBOX_SWIPE_THRESHOLD_PX && Math.abs(dx) > Math.abs(dy) * LIGHTBOX_SWIPE_RATIO) {
    if (dx <= -LIGHTBOX_SWIPE_THRESHOLD_PX) step(1)
    else if (dx >= LIGHTBOX_SWIPE_THRESHOLD_PX) step(-1)
  }
}

function onStagePointerCancel(event: PointerEvent) {
  if (pointerId === null || event.pointerId !== pointerId) return
  releaseStagePointer(event)
  resetGesture()
}

watch(
  [() => props.open, () => props.initialIndex, () => props.images] as const,
  ([open, initialIndex], prev) => {
    const wasOpen = prev ? prev[0] : false
    if (open && validImages.value.length > 0) {
      if (!wasOpen) {
        capturedReturnEl =
          props.returnFocusEl ??
          (typeof document !== 'undefined' ? (document.activeElement as HTMLElement | null) : null)
        currentIndex.value = clampIndex(initialIndex)
        zoomed.value = false
        pan.value = { x: 0, y: 0 }
        resetGesture()
        suppressBackdropClick = false
        attachKeyListener()
      } else {
        currentIndex.value = clampIndex(currentIndex.value)
      }
    } else if (wasOpen) {
      detachKeyListener()
      resetGesture()
    }
  },
  { immediate: true },
)

const removeBackHandler = registerBackHandler(() => {
  if (!isVisible.value) return false
  requestClose(true)
  return true
})

onDeactivated(() => {
  if (isVisible.value) {
    requestClose(false)
  } else {
    detachKeyListener()
  }
  closeDialogElement()
  activeDialogEl = null
})

watch(
  [isVisible, dialogRef] as const,
  ([visible, el]) => {
    if (visible && el) {
      openDialogElement()
    }
  },
  { immediate: true, flush: 'post' },
)

onBeforeUnmount(() => {
  detachKeyListener()
  closeDialogElement()
  activeDialogEl = null
  removeBackHandler()
  capturedReturnEl = null
})
</script>

<template>
  <Transition name="dialog-motion" @after-leave="onAfterLeave">
    <dialog
      v-if="isVisible"
      ref="dialogRef"
      class="gallery-lightbox"
      :aria-label="ariaLabel"
      :data-testid="testId"
      @cancel.prevent.stop="requestClose(true)"
      @click="onBackdropClick"
    >
      <header class="lightbox-topbar" @click.stop>
        <span
          v-if="isMulti"
          class="lightbox-counter"
          data-testid="lightbox-counter"
        >
          {{ currentIndex + 1 }} / {{ count }}
        </span>
        <span v-else class="lightbox-counter-spacer" aria-hidden="true" />
        <div class="lightbox-actions">
          <button
            type="button"
            class="lightbox-ctrl-btn"
            :aria-label="zoomed ? '还原图片' : '放大图片'"
            :aria-pressed="zoomed"
            data-testid="lightbox-zoom-btn"
            @click="toggleZoom"
          >
            <ZoomOut v-if="zoomed" aria-hidden="true" />
            <ZoomIn v-else aria-hidden="true" />
          </button>
          <button
            type="button"
            class="lightbox-ctrl-btn"
            aria-label="关闭图片预览"
            data-testid="lightbox-close-btn"
            @click="requestClose(true)"
          >
            <X aria-hidden="true" />
          </button>
        </div>
      </header>

      <div
        class="lightbox-stage"
        :class="{ 'is-zoomed': zoomed, 'is-dragging': isDragging }"
        data-testid="lightbox-stage"
        @pointerdown="onStagePointerDown"
        @pointermove="onStagePointerMove"
        @pointerup="onStagePointerUp"
        @pointercancel="onStagePointerCancel"
      >
        <button
          v-if="isMulti"
          type="button"
          class="lightbox-nav-btn is-prev"
          aria-label="上一张图片"
          data-testid="lightbox-prev"
          :disabled="!canPrev"
          @click.stop="step(-1)"
        >
          <ChevronLeft aria-hidden="true" />
        </button>

        <img
          :src="currentSrc"
          :alt="imageAlt"
          class="lightbox-image"
          :class="{ 'is-zoomed': zoomed, 'is-dragging': isDragging }"
          :style="imageStyle"
          draggable="false"
          @click.stop
          @dblclick.stop="toggleZoom"
        />

        <button
          v-if="isMulti"
          type="button"
          class="lightbox-nav-btn is-next"
          aria-label="下一张图片"
          data-testid="lightbox-next"
          :disabled="!canNext"
          @click.stop="step(1)"
        >
          <ChevronRight aria-hidden="true" />
        </button>
      </div>
    </dialog>
  </Transition>
</template>

<style scoped>
dialog.gallery-lightbox {
  position: fixed;
  inset: 0;
  width: 100vw;
  height: 100dvh;
  max-width: none;
  max-height: none;
  margin: 0;
  padding: 0;
  border: 0;
  background: rgba(8, 9, 12, 0.92);
  color: #F2F3F5;
  overscroll-behavior: contain;
  overflow: hidden;
}

dialog.gallery-lightbox[open] {
  display: grid;
  grid-template-rows: auto minmax(0, 1fr);
}

dialog.gallery-lightbox:not([open]) {
  display: none;
}

dialog.gallery-lightbox::backdrop {
  background: transparent;
}

.lightbox-topbar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 0.75rem;
  padding: max(0.85rem, env(safe-area-inset-top, 0px)) 1rem 0.5rem;
}

.lightbox-counter {
  display: inline-flex;
  align-items: center;
  padding: 0.25rem 0.75rem;
  border: 1px solid rgba(255, 255, 255, 0.12);
  border-radius: var(--radius-pill, 999px);
  background: rgba(255, 255, 255, 0.10);
  font-size: var(--text-meta, 0.8125rem);
  font-weight: 500;
  color: #F2F3F5;
  font-variant-numeric: tabular-nums;
}

.lightbox-counter-spacer {
  width: 1px;
  height: 1px;
}

.lightbox-actions {
  display: inline-flex;
  align-items: center;
  gap: 0.5rem;
}

.lightbox-ctrl-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 2.5rem;
  height: 2.5rem;
  min-width: 2.5rem;
  min-height: 2.5rem;
  padding: 0;
  border: 1px solid rgba(255, 255, 255, 0.12);
  border-radius: var(--radius-pill, 999px);
  background: rgba(255, 255, 255, 0.10);
  color: rgba(242, 243, 245, 0.92);
  cursor: pointer;
  transition:
    background var(--motion-duration, 160ms) var(--motion-easing, ease),
    border-color var(--motion-duration, 160ms) var(--motion-easing, ease),
    color var(--motion-duration, 160ms) var(--motion-easing, ease),
    opacity var(--motion-duration, 160ms) var(--motion-easing, ease);
}

.lightbox-ctrl-btn:hover {
  background: rgba(255, 255, 255, 0.18);
  border-color: rgba(255, 255, 255, 0.22);
  color: #FFFFFF;
}

.lightbox-ctrl-btn:active {
  background: rgba(255, 255, 255, 0.24);
  opacity: 0.8;
}

.lightbox-ctrl-btn:focus-visible {
  outline: 2px solid #EDEEF0;
  outline-offset: 2px;
}

.lightbox-ctrl-btn svg {
  width: 1.125rem;
  height: 1.125rem;
}

.lightbox-stage {
  position: relative;
  display: grid;
  place-items: center;
  min-height: 0;
  overflow: hidden;
  padding: 0.5rem 1rem max(1rem, env(safe-area-inset-bottom, 0px));
  touch-action: pan-y;
}

.lightbox-stage.is-zoomed {
  touch-action: none;
  cursor: grab;
}

.lightbox-image {
  display: block;
  max-width: min(94vw, 68rem);
  max-height: calc(100dvh - 5.5rem);
  border-radius: var(--radius-sm, 10px);
  object-fit: contain;
  user-select: none;
  transition: transform var(--motion-duration, 160ms) var(--motion-easing, ease);
}

.lightbox-image.is-dragging {
  transition: none;
}

.lightbox-image.is-zoomed {
  cursor: grab;
}

.lightbox-stage.is-zoomed.is-dragging,
.lightbox-stage.is-zoomed:active,
.lightbox-image.is-zoomed.is-dragging,
.lightbox-image.is-zoomed:active {
  cursor: grabbing;
}

.lightbox-nav-btn {
  position: absolute;
  top: 50%;
  z-index: 2;
  transform: translateY(-50%);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 2.75rem;
  height: 2.75rem;
  min-width: 2.75rem;
  min-height: 2.75rem;
  padding: 0;
  border: 1px solid rgba(255, 255, 255, 0.12);
  border-radius: var(--radius-pill, 999px);
  background: rgba(255, 255, 255, 0.12);
  color: rgba(242, 243, 245, 0.9);
  cursor: pointer;
  transition:
    background var(--motion-duration, 160ms) var(--motion-easing, ease),
    border-color var(--motion-duration, 160ms) var(--motion-easing, ease),
    color var(--motion-duration, 160ms) var(--motion-easing, ease),
    opacity var(--motion-duration, 160ms) var(--motion-easing, ease);
}

.lightbox-nav-btn.is-prev {
  left: 1rem;
}

.lightbox-nav-btn.is-next {
  right: 1rem;
}

.lightbox-nav-btn:hover:not(:disabled) {
  background: rgba(255, 255, 255, 0.22);
  border-color: rgba(255, 255, 255, 0.24);
  color: #FFFFFF;
}

.lightbox-nav-btn:active:not(:disabled) {
  opacity: 0.76;
}

.lightbox-nav-btn:focus-visible {
  outline: 2px solid #EDEEF0;
  outline-offset: 2px;
}

.lightbox-nav-btn:disabled {
  opacity: 0.24;
  cursor: default;
}

.lightbox-nav-btn svg {
  width: 1.25rem;
  height: 1.25rem;
}

@media (max-width: 600px), (pointer: coarse) {
  .lightbox-ctrl-btn {
    width: 2.75rem;
    height: 2.75rem;
    min-width: 2.75rem;
    min-height: 2.75rem;
  }
}

@media (hover: none), (max-width: 639px) {
  .lightbox-nav-btn {
    display: none;
  }
}

@media (prefers-reduced-motion: reduce) {
  .lightbox-image {
    transition: none;
  }
}
</style>
