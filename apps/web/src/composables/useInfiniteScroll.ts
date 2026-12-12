import {
  getCurrentInstance,
  inject,
  onActivated,
  onBeforeUnmount,
  onDeactivated,
  ref,
  watch,
  type ComponentPublicInstance,
  type Ref,
} from 'vue'
import { PAGE_SCROLLER_KEY } from '@/components/app-shell/PageFrame.vue'

export interface UseInfiniteScrollOptions {
  hasMore: () => boolean
  loading: () => boolean
  refreshing?: () => boolean
  onLoadMore: () => Promise<void> | void
  rootMargin?: string
  maxConsecutiveAutoFills?: number
  scrollerEl?: Ref<HTMLElement | undefined>
}

export interface UseInfiniteScrollReturn {
  setSentinel: (el: Element | ComponentPublicInstance | null) => void
  resetAutoFills: () => void
}

const DEFAULT_ROOT_MARGIN = '420px 0px'
const TALL_VIEWPORT_BUFFER_PX = 420
const DEFAULT_MAX_AUTO_FILLS = 2

function resolveElement(target: Element | ComponentPublicInstance | null): Element | null {
  if (!target) return null
  if (target instanceof Element) return target
  const candidate = (target as ComponentPublicInstance).$el
  return candidate instanceof Element ? candidate : null
}

export function useInfiniteScroll(options: UseInfiniteScrollOptions): UseInfiniteScrollReturn {
  const injectedScroller = getCurrentInstance() ? inject(PAGE_SCROLLER_KEY, ref<HTMLElement | undefined>()) : ref<HTMLElement | undefined>()
  const scrollerRef = options.scrollerEl ?? injectedScroller
  const rootMargin = options.rootMargin ?? DEFAULT_ROOT_MARGIN
  const maxAutoFills = options.maxConsecutiveAutoFills ?? DEFAULT_MAX_AUTO_FILLS

  let active = true
  let inFlight = false
  let autoFillCount = 0
  let sentinelEl: Element | null = null
  let observer: IntersectionObserver | null = null
  let rafId = 0
  let rafGeneration = 0

  function cancelPendingFrame() {
    rafGeneration += 1
    if (rafId && typeof cancelAnimationFrame === 'function') {
      cancelAnimationFrame(rafId)
    }
    rafId = 0
  }

  function disconnect() {
    observer?.disconnect()
    observer = null
    cancelPendingFrame()
  }

  function resetAutoFills() {
    autoFillCount = 0
  }

  function canLoad(): boolean {
    if (!active || inFlight) return false
    if (options.refreshing?.()) return false
    return options.hasMore() && !options.loading()
  }

  function resolveRoot(): HTMLElement | null {
    if (scrollerRef.value?.isConnected) return scrollerRef.value
    const closest = sentinelEl?.closest('.page-frame')
    return closest instanceof HTMLElement ? closest : null
  }

  function isSentinelNearFold(): boolean {
    if (!sentinelEl || !sentinelEl.isConnected) return false
    const bounds = sentinelEl.getBoundingClientRect()
    const root = resolveRoot()
    const rootRect = root ? root.getBoundingClientRect() : { top: 0, bottom: window.innerHeight }
    if (bounds.height === 0 && bounds.width === 0 && bounds.top === 0 && bounds.bottom === 0) {
      return false
    }
    return bounds.top <= rootRect.bottom + TALL_VIEWPORT_BUFFER_PX && bounds.bottom >= rootRect.top - TALL_VIEWPORT_BUFFER_PX
  }

  function scheduleTallScreenCheck() {
    cancelPendingFrame()
    if (!active || !sentinelEl || autoFillCount >= maxAutoFills || typeof requestAnimationFrame !== 'function') return
    const gen = rafGeneration
    rafId = requestAnimationFrame(() => {
      if (gen !== rafGeneration) return
      rafId = 0
      if (!canLoad() || autoFillCount >= maxAutoFills) return
      if (isSentinelNearFold()) {
        autoFillCount += 1
        void triggerLoad(true)
      }
    })
  }

  async function triggerLoad(isAutoFill: boolean) {
    if (!canLoad()) return
    if (!isAutoFill) {
      autoFillCount = 0
    }
    inFlight = true
    try {
      await options.onLoadMore()
    } catch {
      // Page hook owns error reporting
    } finally {
      inFlight = false
      if (canLoad() && autoFillCount < maxAutoFills) {
        scheduleTallScreenCheck()
      }
    }
  }

  function observe() {
    disconnect()
    if (!active || !sentinelEl || typeof IntersectionObserver === 'undefined') return
    observer = new IntersectionObserver(
      (entries) => {
        if (entries.some((entry) => entry.isIntersecting) && canLoad()) {
          void triggerLoad(false)
        }
      },
      {
        root: resolveRoot(),
        rootMargin,
      },
    )
    observer.observe(sentinelEl)
    scheduleTallScreenCheck()
  }

  function setSentinel(target: Element | ComponentPublicInstance | null) {
    const next = resolveElement(target)
    if (next === sentinelEl && observer) return
    sentinelEl = next
    autoFillCount = 0
    if (sentinelEl && active) {
      observe()
    } else {
      disconnect()
    }
  }

  if (getCurrentInstance()) {
    watch(scrollerRef, () => {
      if (active && sentinelEl) observe()
    })
    watch(
      () => Boolean(options.refreshing?.()),
      (isRefreshing, wasRefreshing) => {
        if (wasRefreshing && !isRefreshing && active && sentinelEl) {
          autoFillCount = 0
          observe()
        }
      },
    )
    onActivated(() => {
      active = true
      autoFillCount = 0
      if (sentinelEl) observe()
    })
    onDeactivated(() => {
      active = false
      disconnect()
    })
    onBeforeUnmount(() => {
      active = false
      sentinelEl = null
      disconnect()
    })
  }

  return { setSentinel, resetAutoFills }
}
