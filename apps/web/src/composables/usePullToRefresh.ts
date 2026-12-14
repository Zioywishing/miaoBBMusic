import {
  computed,
  getCurrentInstance,
  inject,
  onActivated,
  onBeforeUnmount,
  onDeactivated,
  onMounted,
  ref,
  watch,
  type ComputedRef,
  type Ref,
} from 'vue'
import { PAGE_SCROLLER_KEY } from '@/components/app-shell/PageFrame.vue'

export type PullRefreshState = 'idle' | 'pulling' | 'armed' | 'refreshing'

export interface UsePullToRefreshOptions {
  onRefresh: () => Promise<void> | void
  enabled?: () => boolean
  thresholdPx?: number
  maxPullPx?: number
  minRefreshMs?: number
  enableDesktopShortcuts?: boolean
  scrollerEl?: Ref<HTMLElement | undefined>
}

export interface UsePullToRefreshReturn {
  state: Ref<PullRefreshState>
  pullOffset: Ref<number>
  progress: ComputedRef<number>
  indicatorText: ComputedRef<string>
  contentStyle: ComputedRef<Record<string, string>>
  triggerRefresh: () => Promise<void>
  scrollToTopOrRefresh: () => Promise<void>
}

const DEFAULT_THRESHOLD_PX = 64
const DEFAULT_MAX_PULL_PX = 96
const DAMPING_FACTOR = 0.45
const REFRESH_HOLD_PX = 36
const AXIS_LOCK_MIN_DY = 8
const AXIS_LOCK_RATIO = 1.5
const TOP_SETTLE_MS = 600
const WHEEL_TRIGGER_PX = 320
const WHEEL_WINDOW_MS = 450
const WHEEL_MIN_EVENTS = 4
const WHEEL_DISCRETE_TICK_PX = 80
const IGNORED_TARGET_SELECTOR = '.editorial-tabs, [role="tablist"], m-slider, input[type="range"], [data-no-pull-refresh]'
const OPEN_OVERLAY_SELECTOR = 'dialog[open], [role="menu"], .ui-popover-content, .ui-select-menu.is-open'

function prefersReducedMotion(): boolean {
  return typeof window !== 'undefined' && Boolean(window.matchMedia?.('(prefers-reduced-motion: reduce)').matches)
}

function isEditableElement(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false
  if (target.isContentEditable) return true
  const tag = target.tagName
  return tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT'
}

function isElementVisible(el: Element): boolean {
  if (!(el instanceof HTMLElement)) return true
  if (el.hidden || el.inert || el.getAttribute('aria-hidden') === 'true') return false
  if (el.style.display === 'none' || el.style.visibility === 'hidden') return false
  if (typeof window !== 'undefined' && typeof window.getComputedStyle === 'function') {
    const style = window.getComputedStyle(el)
    if (style.display === 'none' || style.visibility === 'hidden') return false
  }
  return true
}

function hasVisibleOverlay(): boolean {
  if (typeof document === 'undefined') return false
  const candidates = document.querySelectorAll(OPEN_OVERLAY_SELECTOR)
  for (const el of candidates) {
    if (isElementVisible(el)) return true
  }
  return false
}

function hasScrolledInnerAncestor(target: EventTarget | null, boundary: HTMLElement): boolean {
  let node: Element | null = target instanceof Element ? target : null
  while (node && node !== boundary) {
    if (node instanceof HTMLElement && node.scrollHeight > node.clientHeight + 1 && node.scrollTop > 0) {
      return true
    }
    node = node.parentElement
  }
  return false
}

export function usePullToRefresh(options: UsePullToRefreshOptions): UsePullToRefreshReturn {
  const injectedScroller = getCurrentInstance() ? inject(PAGE_SCROLLER_KEY, ref<HTMLElement | undefined>()) : ref<HTMLElement | undefined>()
  const scrollerRef = options.scrollerEl ?? injectedScroller

  const thresholdPx = options.thresholdPx ?? DEFAULT_THRESHOLD_PX
  const maxPullPx = options.maxPullPx ?? DEFAULT_MAX_PULL_PX
  const minRefreshMs = options.minRefreshMs ?? 0
  const desktopShortcutsEnabled = options.enableDesktopShortcuts !== false

  const state = ref<PullRefreshState>('idle')
  const pullOffset = ref(0)

  let active = true
  let tracking = false
  let pulling = false
  let startX = 0
  let startY = 0
  let attachedEl: HTMLElement | null = null
  let windowBound = false
  let refreshPromise: Promise<void> | null = null
  let topSettledAt = Date.now()
  let wheelAccum = 0
  let wheelEvents = 0
  let wheelWindowStart = 0

  const progress = computed(() => {
    if (state.value === 'refreshing') return 1
    if (pullOffset.value <= 0 || thresholdPx <= 0) return 0
    return Math.min(1, pullOffset.value / thresholdPx)
  })

  const indicatorText = computed(() => {
    switch (state.value) {
      case 'pulling':
        return '下拉刷新'
      case 'armed':
        return '松开刷新'
      case 'refreshing':
        return '刷新中…'
      default:
        return ''
    }
  })

  const contentStyle = computed((): Record<string, string> => {
    if (pullOffset.value <= 0 || prefersReducedMotion()) {
      return {}
    }
    const isDragging = state.value === 'pulling' || state.value === 'armed'
    return {
      transform: `translate3d(0, ${pullOffset.value}px, 0)`,
      transition: isDragging ? 'none' : 'transform var(--motion-duration, .15s) var(--motion-easing, ease)',
    }
  })

  function isEnabled(): boolean {
    return active && (options.enabled ? options.enabled() : true)
  }

  function resetGesture() {
    tracking = false
    pulling = false
    if (state.value !== 'refreshing') {
      state.value = 'idle'
      pullOffset.value = 0
    }
  }

  async function triggerRefresh(): Promise<void> {
    if (refreshPromise) return refreshPromise
    if (!isEnabled()) return
    state.value = 'refreshing'
    pullOffset.value = REFRESH_HOLD_PX
    wheelAccum = 0
    wheelEvents = 0
    const startedAt = Date.now()

    const task = Promise.resolve()
      .then(() => options.onRefresh())
      .catch(() => undefined)
      .then(async () => {
        if (minRefreshMs > 0) {
          const remaining = minRefreshMs - (Date.now() - startedAt)
          if (remaining > 0) {
            await new Promise<void>((resolve) => { window.setTimeout(resolve, remaining) })
          }
        }
      })
      .finally(() => {
        refreshPromise = null
        tracking = false
        pulling = false
        state.value = 'idle'
        pullOffset.value = 0
      })

    refreshPromise = task
    return task
  }

  async function scrollToTopOrRefresh(): Promise<void> {
    if (!isEnabled()) return
    const scroller = attachedEl ?? scrollerRef.value
    if (scroller && scroller.scrollTop > 0) {
      scroller.scrollTo?.({
        top: 0,
        behavior: prefersReducedMotion() ? 'auto' : 'smooth',
      })
      return
    }
    await triggerRefresh()
  }

  function onScroll() {
    const scroller = attachedEl
    if (!scroller) return
    if (scroller.scrollTop > 0) {
      topSettledAt = 0
      wheelAccum = 0
      wheelEvents = 0
    } else if (topSettledAt === 0) {
      topSettledAt = Date.now()
    }
  }

  function onWheel(event: WheelEvent) {
    if (!desktopShortcutsEnabled || !isEnabled() || state.value === 'refreshing') return
    if (event.ctrlKey || event.metaKey || event.altKey) return
    if (hasVisibleOverlay()) {
      wheelAccum = 0
      wheelEvents = 0
      return
    }
    if (event.target instanceof Element && event.target.closest(IGNORED_TARGET_SELECTOR)) {
      wheelAccum = 0
      wheelEvents = 0
      return
    }
    const scroller = attachedEl
    if (!scroller || scroller.scrollTop > 0 || hasScrolledInnerAncestor(event.target, scroller)) {
      topSettledAt = 0
      wheelAccum = 0
      wheelEvents = 0
      return
    }
    const now = Date.now()
    if (topSettledAt === 0) {
      topSettledAt = now
      wheelAccum = 0
      wheelEvents = 0
      return
    }
    if (now - topSettledAt < TOP_SETTLE_MS) {
      wheelAccum = 0
      wheelEvents = 0
      return
    }
    if (
      event.deltaMode !== 0
      || event.deltaY >= 0
      || Math.abs(event.deltaX) > Math.abs(event.deltaY)
      || Math.abs(event.deltaY) >= WHEEL_DISCRETE_TICK_PX
    ) {
      wheelAccum = 0
      wheelEvents = 0
      return
    }
    if (now - wheelWindowStart > WHEEL_WINDOW_MS) {
      wheelWindowStart = now
      wheelAccum = 0
      wheelEvents = 0
    }
    wheelAccum += Math.abs(event.deltaY)
    wheelEvents += 1
    if (wheelEvents >= WHEEL_MIN_EVENTS && wheelAccum >= WHEEL_TRIGGER_PX) {
      wheelAccum = 0
      wheelEvents = 0
      void triggerRefresh()
    }
  }

  function onWindowKeydown(event: KeyboardEvent) {
    if (!desktopShortcutsEnabled || !isEnabled() || state.value === 'refreshing') return
    if (event.ctrlKey || event.metaKey || event.altKey || event.shiftKey) return
    if (event.key.toLowerCase() !== 'r') return
    if (isEditableElement(event.target) || isEditableElement(document.activeElement)) return
    if (hasVisibleOverlay()) return
    event.preventDefault()
    void triggerRefresh()
  }

  function onTouchStart(event: TouchEvent) {
    if (!isEnabled() || state.value === 'refreshing') return
    if (event.touches.length !== 1) {
      resetGesture()
      return
    }
    if (event.target instanceof Element && event.target.closest(IGNORED_TARGET_SELECTOR)) {
      tracking = false
      pulling = false
      return
    }
    const scroller = attachedEl
    if (!scroller || scroller.scrollTop > 0) {
      tracking = false
      pulling = false
      return
    }
    const touch = event.touches[0]!
    tracking = true
    pulling = false
    startX = touch.clientX
    startY = touch.clientY
  }

  function onTouchMove(event: TouchEvent) {
    if (!tracking || !isEnabled() || state.value === 'refreshing') return
    if (event.touches.length !== 1) {
      resetGesture()
      return
    }
    const scroller = attachedEl
    if (!scroller || scroller.scrollTop > 0) {
      resetGesture()
      return
    }
    const touch = event.touches[0]!
    const dx = touch.clientX - startX
    const dy = touch.clientY - startY

    if (!pulling) {
      if (dy <= 0) {
        tracking = false
        return
      }
      if (Math.abs(dx) > AXIS_LOCK_MIN_DY && Math.abs(dx) >= dy) {
        tracking = false
        return
      }
      if (dy <= AXIS_LOCK_MIN_DY || dy <= Math.abs(dx) * AXIS_LOCK_RATIO) {
        return
      }
      pulling = true
    }

    if (dy <= 0) {
      resetGesture()
      return
    }

    if (event.cancelable) {
      event.preventDefault()
    }
    const nextOffset = Math.min(maxPullPx, Math.round(dy * DAMPING_FACTOR))
    pullOffset.value = nextOffset
    state.value = nextOffset >= thresholdPx ? 'armed' : 'pulling'
  }

  function onTouchEnd() {
    if (!tracking && !pulling) return
    const shouldRefresh = pulling && state.value === 'armed'
    tracking = false
    pulling = false
    if (shouldRefresh) {
      void triggerRefresh()
    } else if (state.value !== 'refreshing') {
      state.value = 'idle'
      pullOffset.value = 0
    }
  }

  function onTouchCancel() {
    tracking = false
    pulling = false
    if (state.value !== 'refreshing') {
      state.value = 'idle'
      pullOffset.value = 0
    }
  }

  function detach() {
    if (attachedEl) {
      attachedEl.removeEventListener('touchstart', onTouchStart)
      attachedEl.removeEventListener('touchmove', onTouchMove)
      attachedEl.removeEventListener('touchend', onTouchEnd)
      attachedEl.removeEventListener('touchcancel', onTouchCancel)
      attachedEl.removeEventListener('scroll', onScroll)
      attachedEl.removeEventListener('wheel', onWheel)
      attachedEl = null
    }
    if (windowBound && typeof window !== 'undefined') {
      window.removeEventListener('keydown', onWindowKeydown)
      windowBound = false
    }
  }

  function attach(el: HTMLElement | undefined) {
    if (attachedEl !== (el ?? null)) {
      if (attachedEl) {
        attachedEl.removeEventListener('touchstart', onTouchStart)
        attachedEl.removeEventListener('touchmove', onTouchMove)
        attachedEl.removeEventListener('touchend', onTouchEnd)
        attachedEl.removeEventListener('touchcancel', onTouchCancel)
        attachedEl.removeEventListener('scroll', onScroll)
        attachedEl.removeEventListener('wheel', onWheel)
        attachedEl = null
      }
      if (el && active) {
        attachedEl = el
        topSettledAt = el.scrollTop <= 0 ? Date.now() : 0
        attachedEl.addEventListener('touchstart', onTouchStart, { passive: true })
        attachedEl.addEventListener('touchmove', onTouchMove, { passive: false })
        attachedEl.addEventListener('touchend', onTouchEnd, { passive: true })
        attachedEl.addEventListener('touchcancel', onTouchCancel, { passive: true })
        attachedEl.addEventListener('scroll', onScroll, { passive: true })
        attachedEl.addEventListener('wheel', onWheel, { passive: true })
      }
    }
    if (active && desktopShortcutsEnabled && !windowBound && typeof window !== 'undefined') {
      window.addEventListener('keydown', onWindowKeydown)
      windowBound = true
    }
  }

  if (getCurrentInstance()) {
    watch(scrollerRef, (el) => {
      if (active) attach(el)
    })
    onMounted(() => {
      active = true
      attach(scrollerRef.value)
    })
    onActivated(() => {
      active = true
      attach(scrollerRef.value)
    })
    onDeactivated(() => {
      active = false
      detach()
      tracking = false
      pulling = false
      wheelAccum = 0
      wheelEvents = 0
      state.value = 'idle'
      pullOffset.value = 0
    })
    onBeforeUnmount(() => {
      active = false
      detach()
      tracking = false
      pulling = false
      wheelAccum = 0
      wheelEvents = 0
      state.value = 'idle'
      pullOffset.value = 0
    })
  } else if (scrollerRef.value) {
    attach(scrollerRef.value)
  }

  return {
    state,
    pullOffset,
    progress,
    indicatorText,
    contentStyle,
    triggerRefresh,
    scrollToTopOrRefresh,
  }
}
