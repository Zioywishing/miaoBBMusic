import { mount } from '@vue/test-utils'
import { defineComponent, h, nextTick, ref } from 'vue'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { PAGE_SCROLLER_KEY } from '@/components/app-shell/PageFrame.vue'
import { useInfiniteScroll } from '@/composables/useInfiniteScroll'
import { usePullToRefresh } from '@/composables/usePullToRefresh'

function makeTouchEvent(type: string, clientY: number, clientX = 100, touchCount = 1): Event {
  const event = new Event(type, { bubbles: true, cancelable: true })
  const touches = type === 'touchend' || type === 'touchcancel'
    ? []
    : Array.from({ length: touchCount }, (_, idx) => ({ clientX: clientX + idx * 10, clientY: clientY + idx * 10 }))
  Object.defineProperty(event, 'touches', { value: touches })
  return event
}

describe('usePullToRefresh & useInfiniteScroll', () => {
  afterEach(() => {
    vi.restoreAllMocks()
    vi.unstubAllGlobals()
  })

  it('keeps contentStyle empty at rest, applies axis-locked rubber-band pull, ignores sliders/tabs, and handles R key', async () => {
    let resolveRefresh!: () => void
    const onRefresh = vi.fn(() => new Promise<void>((resolve) => { resolveRefresh = resolve }))
    const scroller = document.createElement('div')
    const tabBar = document.createElement('div')
    tabBar.className = 'editorial-tabs'
    scroller.appendChild(tabBar)
    document.body.appendChild(scroller)
    const scrollerRef = ref<HTMLElement | undefined>(scroller)

    let api!: ReturnType<typeof usePullToRefresh>
    const Harness = defineComponent({
      setup() {
        api = usePullToRefresh({ onRefresh, thresholdPx: 64, maxPullPx: 96 })
        return () => h('div', { style: api.contentStyle.value }, api.indicatorText.value)
      },
    })

    const wrapper = mount(Harness, {
      global: { provide: { [PAGE_SCROLLER_KEY as symbol]: scrollerRef } },
    })

    // UXO #4: at rest contentStyle MUST be empty (no translate3d(0,0,0)!)
    expect(api.contentStyle.value).toEqual({})

    // UXO #4: ignores touches inside .editorial-tabs
    scroller.scrollTop = 0
    tabBar.dispatchEvent(makeTouchEvent('touchstart', 100))
    const tabMove = makeTouchEvent('touchmove', 260)
    tabBar.dispatchEvent(tabMove)
    expect(tabMove.defaultPrevented).toBe(false)
    expect(api.state.value).toBe('idle')

    // UXO #4: ignores horizontal swipe without calling preventDefault
    scroller.dispatchEvent(makeTouchEvent('touchstart', 100, 100))
    const horizMove = makeTouchEvent('touchmove', 112, 160)
    scroller.dispatchEvent(horizMove)
    expect(horizMove.defaultPrevented).toBe(false)
    expect(api.state.value).toBe('idle')

    // Ignored when scrolled down
    scroller.scrollTop = 40
    scroller.dispatchEvent(makeTouchEvent('touchstart', 100))
    const scrolledMove = makeTouchEvent('touchmove', 260)
    scroller.dispatchEvent(scrolledMove)
    expect(scrolledMove.defaultPrevented).toBe(false)
    expect(api.state.value).toBe('idle')

    // Pulling vertically down at top applies 0.45x damping and prevents default only once axis-locked
    scroller.scrollTop = 0
    scroller.dispatchEvent(makeTouchEvent('touchstart', 100, 100))
    const pullMove1 = makeTouchEvent('touchmove', 200, 102)
    scroller.dispatchEvent(pullMove1)
    expect(pullMove1.defaultPrevented).toBe(true)
    expect(api.state.value).toBe('pulling')
    expect(api.pullOffset.value).toBe(45)
    expect(api.contentStyle.value.transform).toBe('translate3d(0, 45px, 0)')

    // 2nd finger cancels pull cleanly
    scroller.dispatchEvent(makeTouchEvent('touchmove', 220, 102, 2))
    expect(api.state.value).toBe('idle')
    expect(api.contentStyle.value).toEqual({})

    // Full pull past threshold arms & refreshes
    scroller.dispatchEvent(makeTouchEvent('touchstart', 100, 100))
    scroller.dispatchEvent(makeTouchEvent('touchmove', 420, 100))
    expect(api.state.value).toBe('armed')
    expect(api.pullOffset.value).toBe(96)
    scroller.dispatchEvent(makeTouchEvent('touchend', 420, 100))
    await nextTick()
    expect(onRefresh).toHaveBeenCalledTimes(1)
    expect(api.state.value).toBe('refreshing')

    resolveRefresh()
    await vi.waitFor(() => expect(api.state.value).toBe('idle'))
    expect(api.contentStyle.value).toEqual({})

    // Desktop R key triggers refresh when not typing in an input
    const rEvent = new KeyboardEvent('keydown', { key: 'r', cancelable: true })
    window.dispatchEvent(rEvent)
    await nextTick()
    expect(onRefresh).toHaveBeenCalledTimes(2)
    resolveRefresh()
    await vi.waitFor(() => expect(api.state.value).toBe('idle'))

    // R key inside input is ignored
    const input = document.createElement('input')
    document.body.appendChild(input)
    input.focus()
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'r', cancelable: true }))
    await nextTick()
    expect(onRefresh).toHaveBeenCalledTimes(2)
    input.remove()

    wrapper.unmount()
    scroller.remove()
  })

  it('pauses infinite scroll while refreshing and caps consecutive tall-screen auto-fills at 2', async () => {
    let observerCallback: IntersectionObserverCallback | null = null
    const disconnectSpy = vi.fn()
    const observeSpy = vi.fn()

    class FakeIntersectionObserver {
      constructor(cb: IntersectionObserverCallback) {
        observerCallback = cb
      }
      observe = observeSpy
      disconnect = disconnectSpy
      unobserve = vi.fn()
      takeRecords = () => []
      root = null
      rootMargin = ''
      thresholds = []
    }
    vi.stubGlobal('IntersectionObserver', FakeIntersectionObserver)

    const rafQueue: FrameRequestCallback[] = []
    vi.stubGlobal('requestAnimationFrame', (cb: FrameRequestCallback) => {
      rafQueue.push(cb)
      return rafQueue.length
    })
    vi.stubGlobal('cancelAnimationFrame', vi.fn())

    const onLoadMore = vi.fn(async () => undefined)
    const hasMore = ref(true)
    const loading = ref(false)
    const refreshing = ref(true)
    const scroller = document.createElement('div')
    document.body.appendChild(scroller)
    const scrollerRef = ref<HTMLElement | undefined>(scroller)

    const Harness = defineComponent({
      setup() {
        const { setSentinel } = useInfiniteScroll({
          hasMore: () => hasMore.value,
          loading: () => loading.value,
          refreshing: () => refreshing.value,
          maxConsecutiveAutoFills: 2,
          onLoadMore,
        })
        return () => h('div', { ref: setSentinel })
      },
    })

    const wrapper = mount(Harness, {
      attachTo: document.body,
      global: { provide: { [PAGE_SCROLLER_KEY as symbol]: scrollerRef } },
    })

    const sentinelEl = wrapper.element
    vi.spyOn(sentinelEl, 'getBoundingClientRect').mockReturnValue({
      x: 0, y: 100, width: 100, height: 1, top: 100, right: 100, bottom: 101, left: 0, toJSON: () => ({}),
    })
    vi.spyOn(scroller, 'getBoundingClientRect').mockReturnValue({
      x: 0, y: 0, width: 800, height: 900, top: 0, right: 800, bottom: 900, left: 0, toJSON: () => ({}),
    })

    // UXO #5: paused while refreshing === true
    observerCallback!([{ isIntersecting: true } as IntersectionObserverEntry], {} as IntersectionObserver)
    expect(onLoadMore).not.toHaveBeenCalled()

    // Resume after refresh settles; draining all queued rAFs caps consecutive auto-fills strictly at 2
    refreshing.value = false
    await nextTick()
    let guard = 0
    while (rafQueue.length && guard < 10) {
      guard += 1
      const cb = rafQueue.shift()!
      cb(guard * 16)
      await Promise.resolve()
      await nextTick()
    }
    expect(onLoadMore).toHaveBeenCalledTimes(2)
    expect(rafQueue).toHaveLength(0)

    wrapper.unmount()
    expect(disconnectSpy).toHaveBeenCalled()
    scroller.remove()
  })

  it('S3.5-UXO-1: re-observes sentinel and loads automatically when refreshing flips false after sentinel entered view during refresh', async () => {
    const callbacks: IntersectionObserverCallback[] = []
    const observeSpy = vi.fn()
    const disconnectSpy = vi.fn()

    class FakeIntersectionObserver {
      constructor(cb: IntersectionObserverCallback) {
        callbacks.push(cb)
      }
      observe = observeSpy
      disconnect = disconnectSpy
      unobserve = vi.fn()
      takeRecords = () => []
      root = null
      rootMargin = ''
      thresholds = []
    }
    vi.stubGlobal('IntersectionObserver', FakeIntersectionObserver)

    // Block initial mount rAF so only the refreshing -> idle recovery path drives the load
    const rafQueue: FrameRequestCallback[] = []
    vi.stubGlobal('requestAnimationFrame', (cb: FrameRequestCallback) => {
      rafQueue.push(cb)
      return rafQueue.length
    })
    vi.stubGlobal('cancelAnimationFrame', vi.fn())

    const onLoadMore = vi.fn(async () => undefined)
    const refreshing = ref(true)
    const scroller = document.createElement('div')
    document.body.appendChild(scroller)
    const scrollerRef = ref<HTMLElement | undefined>(scroller)

    const Harness = defineComponent({
      setup() {
        const { setSentinel } = useInfiniteScroll({
          hasMore: () => true,
          loading: () => false,
          refreshing: () => refreshing.value,
          onLoadMore,
        })
        return () => h('div', { ref: setSentinel })
      },
    })

    const wrapper = mount(Harness, {
      attachTo: document.body,
      global: { provide: { [PAGE_SCROLLER_KEY as symbol]: scrollerRef } },
    })

    vi.spyOn(wrapper.element, 'getBoundingClientRect').mockReturnValue({
      x: 0, y: 120, width: 100, height: 1, top: 120, right: 100, bottom: 121, left: 0, toJSON: () => ({}),
    })
    vi.spyOn(scroller, 'getBoundingClientRect').mockReturnValue({
      x: 0, y: 0, width: 390, height: 844, top: 0, right: 390, bottom: 844, left: 0, toJSON: () => ({}),
    })

    // Step 1: Sentinel enters view while Pull-to-Refresh is still finishing (dropped!)
    expect(observeSpy).toHaveBeenCalledTimes(1)
    callbacks[0]!([{ isIntersecting: true } as IntersectionObserverEntry], {} as IntersectionObserver)
    // Drain any mount rAF while still refreshing
    while (rafQueue.length) rafQueue.shift()!(16)
    expect(onLoadMore).not.toHaveBeenCalled()

    // Step 2: Pull-to-Refresh finishes (refreshing flips true -> false)
    refreshing.value = false
    await nextTick()

    // Watcher disconnects stale observer & re-observes sentinel so IntersectionObserver delivers current state immediately
    expect(disconnectSpy).toHaveBeenCalled()
    expect(observeSpy).toHaveBeenCalledTimes(2)

    // Either the newly observed IntersectionObserver callback OR the recovery rAF fires onLoadMore automatically!
    const recoveryCb = rafQueue.shift()
    expect(recoveryCb).toBeTypeOf('function')
    recoveryCb!(32)
    await Promise.resolve()
    await nextTick()
    expect(onLoadMore).toHaveBeenCalledTimes(1)

    wrapper.unmount()
    scroller.remove()
  })

  it('UXB-07: ignores accidental mouse-wheel overscroll and ignores R hotkey while menus/popovers/selects are visible', async () => {
    let now = 10_000
    vi.spyOn(Date, 'now').mockImplementation(() => now)

    const onRefresh = vi.fn(async () => undefined)
    const scroller = document.createElement('div')
    const tabBar = document.createElement('div')
    tabBar.className = 'editorial-tabs'
    scroller.appendChild(tabBar)
    document.body.appendChild(scroller)
    const scrollerRef = ref<HTMLElement | undefined>(scroller)

    let api!: ReturnType<typeof usePullToRefresh>
    const Harness = defineComponent({
      setup() {
        api = usePullToRefresh({ onRefresh })
        return () => h('div')
      },
    })
    const wrapper = mount(Harness, {
      global: { provide: { [PAGE_SCROLLER_KEY as symbol]: scrollerRef } },
    })

    // Scroll down then back to top
    scroller.scrollTop = 300
    scroller.dispatchEvent(new Event('scroll'))
    scroller.scrollTop = 0
    scroller.dispatchEvent(new Event('scroll'))

    // 2 notches at 240ms after hitting top MUST NOT trigger accidental reload
    now += 240
    scroller.dispatchEvent(new WheelEvent('wheel', { deltaY: -120, deltaMode: 0, bubbles: true }))
    scroller.dispatchEvent(new WheelEvent('wheel', { deltaY: -120, deltaMode: 0, bubbles: true }))
    await nextTick()
    expect(onRefresh).not.toHaveBeenCalled()

    // Even after settling 700ms, discrete mouse ticks (|deltaY| >= 80) MUST NOT reload
    now += 700
    for (let i = 0; i < 4; i++) {
      scroller.dispatchEvent(new WheelEvent('wheel', { deltaY: -100, deltaMode: 0, bubbles: true }))
    }
    await nextTick()
    expect(onRefresh).not.toHaveBeenCalled()

    // Wheel inside .editorial-tabs MUST NOT reload
    for (let i = 0; i < 10; i++) {
      tabBar.dispatchEvent(new WheelEvent('wheel', { deltaY: -45, deltaMode: 0, bubbles: true }))
    }
    await nextTick()
    expect(onRefresh).not.toHaveBeenCalled()

    // Deliberate sustained trackpad pull after settling >= 600ms (8 × -45px = 360px >= 320px) DOES refresh
    for (let i = 0; i < 8; i++) {
      now += 20
      scroller.dispatchEvent(new WheelEvent('wheel', { deltaY: -45, deltaMode: 0, bubbles: true }))
    }
    await nextTick()
    await vi.waitFor(() => expect(onRefresh).toHaveBeenCalledTimes(1))
    await vi.waitFor(() => expect(api.state.value).toBe('idle'))

    // R hotkey MUST bail when visible [role="menu"], .ui-popover-content, or .ui-select-menu.is-open is mounted
    const menu = document.createElement('div')
    menu.setAttribute('role', 'menu')
    document.body.appendChild(menu)
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'r', cancelable: true }))
    await nextTick()
    expect(onRefresh).toHaveBeenCalledTimes(1)

    // Hidden [role="menu"] (e.g. v-show=false mobile-more-menu) must NOT block R hotkey
    menu.style.display = 'none'
    menu.setAttribute('aria-hidden', 'true')
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'r', cancelable: true }))
    await nextTick()
    await vi.waitFor(() => expect(onRefresh).toHaveBeenCalledTimes(2))
    await vi.waitFor(() => expect(api.state.value).toBe('idle'))
    menu.remove()

    const popover = document.createElement('div')
    popover.className = 'ui-popover-content'
    document.body.appendChild(popover)
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'r', cancelable: true }))
    await nextTick()
    expect(onRefresh).toHaveBeenCalledTimes(2)
    popover.remove()

    const selectMenu = document.createElement('div')
    selectMenu.className = 'ui-select-menu is-open'
    document.body.appendChild(selectMenu)
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'r', cancelable: true }))
    await nextTick()
    expect(onRefresh).toHaveBeenCalledTimes(2)
    selectMenu.remove()

    wrapper.unmount()
    scroller.remove()
  })
})
