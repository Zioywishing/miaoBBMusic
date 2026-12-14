import { flushPromises, mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { defineComponent, nextTick } from 'vue'
import { createMemoryHistory, createRouter } from 'vue-router'
import { mockWebPipeline } from '@test/mockWebPipeline'
import { MockNativeTransport } from '@test/MockNativeTransport'
import SearchPageView from '@/pages/search/components/SearchPageView.vue'
import { normalizeSearchPubtimeRange, useSearchPage } from '@/pages/search/hooks/useSearchPage'
import SearchPage from '@/pages/search/index.vue'
import type { SearchPageViewModel } from '@/pages/search/types'
import { SERVICES_KEY } from '@/services/context'
import { NativeServices } from '@/services/NativeServices'

function createBaseModel(overrides: Partial<SearchPageViewModel> = {}): SearchPageViewModel {
  return {
    query: '吉他',
    activeTab: 'video',
    order: 'totalrank',
    duration: 0,
    tid: 0,
    pubtimeRange: 'all',
    hasActiveFilters: false,
    showSearchDiscovery: false,
    status: 'ready',
    videos: [
      {
        videoId: 'BV1TEST0001',
        title: '吉他现场测试',
        authorName: '音乐现场',
        coverUrl: 'mock-cover-1',
        durationLabel: '4:00',
        playCountLabel: '1.2万',
        tone: 'slate',
      },
    ],
    totalLabel: '共 1 个结果',
    hasMore: false,
    errorCode: null,
    canRetry: false,
    bangumiStatus: 'idle',
    bangumiItems: [],
    bangumiTotalLabel: '',
    bangumiHasMore: false,
    bangumiErrorCode: null,
    bangumiCanRetry: false,
    ftStatus: 'idle',
    ftItems: [],
    ftTotalLabel: '',
    ftHasMore: false,
    ftErrorCode: null,
    ftCanRetry: false,
    liveStatus: 'idle',
    liveItems: [],
    liveTotalLabel: '',
    liveHasMore: false,
    liveErrorCode: null,
    liveCanRetry: false,
    userOrder: 'default',
    userType: 0,
    hasActiveUserFilters: false,
    userStatus: 'idle',
    users: [],
    userTotalLabel: '',
    userHasMore: false,
    userErrorCode: null,
    userCanRetry: false,
    followPendingMid: '',
    followError: '',
    followRequiresLogin: false,
    searchHistory: [],
    hotSearch: [],
    suggestions: [],
    suggestOpen: false,
    activeSuggestionIndex: -1,
    ...overrides,
  }
}

describe('Sprint 24 Pillar 1: Search publish-time server-side filter (all | 1d | 7d | 180d)', () => {
  afterEach(() => {
    vi.restoreAllMocks()
    document.body.innerHTML = ''
  })

  it('normalizes valid/invalid pubtime ranges and forwards 1d/7d/180d (omitting all) to services.catalog.search', async () => {
    expect(normalizeSearchPubtimeRange('1d')).toBe('1d')
    expect(normalizeSearchPubtimeRange('7d')).toBe('7d')
    expect(normalizeSearchPubtimeRange('180d')).toBe('180d')
    expect(normalizeSearchPubtimeRange('all')).toBe('all')
    expect(normalizeSearchPubtimeRange('999d')).toBe('all')
    expect(normalizeSearchPubtimeRange(undefined)).toBe('all')

    const pinia = createPinia()
    setActivePinia(pinia)
    const services = new NativeServices(new MockNativeTransport({ jobTickMs: 1 }), mockWebPipeline)
    const searchSpy = vi.spyOn(services.catalog, 'search')
    const page = useSearchPage(services, vi.fn())

    await page.actions.selectKeyword('现场')
    expect(page.vm.value.pubtimeRange).toBe('all')
    expect(page.vm.value.hasActiveFilters).toBe(false)
    expect(searchSpy.mock.calls.at(-1)?.[0]).not.toHaveProperty('pubtimeRange')

    await page.actions.setPubtimeRange('1d')
    expect(page.vm.value.pubtimeRange).toBe('1d')
    expect(page.vm.value.hasActiveFilters).toBe(true)
    expect(searchSpy.mock.calls.at(-1)?.[0]).toMatchObject({ keyword: '现场', pubtimeRange: '1d' })

    await page.actions.setPubtimeRange('7d')
    expect(searchSpy.mock.calls.at(-1)?.[0]).toMatchObject({ keyword: '现场', pubtimeRange: '7d' })

    await page.actions.setPubtimeRange('180d')
    expect(searchSpy.mock.calls.at(-1)?.[0]).toMatchObject({ keyword: '现场', pubtimeRange: '180d' })

    // resetFilters restores all & re-fetches without pubtimeRange
    await page.actions.resetFilters()
    expect(page.vm.value.pubtimeRange).toBe('all')
    expect(page.vm.value.hasActiveFilters).toBe(false)
    expect(searchSpy.mock.calls.at(-1)?.[0]).not.toHaveProperty('pubtimeRange')
  })

  it('restores ?pubtime=7d from URL, syncs URL query on click, and strips ?pubtime on resetFilters', async () => {
    const pinia = createPinia()
    setActivePinia(pinia)
    const services = new NativeServices(new MockNativeTransport({ jobTickMs: 1 }), mockWebPipeline)
    const searchSpy = vi.spyOn(services.catalog, 'search')

    const router = createRouter({
      history: createMemoryHistory(),
      routes: [
        { path: '/', component: defineComponent({ template: '<div />' }) },
        { path: '/search', component: SearchPage },
      ],
    })
    await router.push('/search?q=晴天&pubtime=7d')
    await router.isReady()

    const wrapper = mount(SearchPage, {
      global: {
        plugins: [pinia, router],
        provide: { [SERVICES_KEY as symbol]: services },
      },
    })
    await flushPromises()

    expect(searchSpy).toHaveBeenCalledWith(expect.objectContaining({ keyword: '晴天', pubtimeRange: '7d' }))
    const activePill = wrapper.get('[data-testid="search-pubtime-pill"][data-pubtime="7d"]')
    expect(activePill.classes()).toContain('active')

    // Click 1d -> syncs URL & triggers search with 1d
    await wrapper.get('[data-testid="search-pubtime-pill"][data-pubtime="1d"]').trigger('click')
    await flushPromises()
    expect(router.currentRoute.value.query.pubtime).toBe('1d')
    expect(searchSpy).toHaveBeenLastCalledWith(expect.objectContaining({ keyword: '晴天', pubtimeRange: '1d' }))

    // Click reset -> strips pubtime from URL & re-runs without pubtimeRange
    await wrapper.get('[data-testid="search-reset-filters"]').trigger('click')
    await flushPromises()
    expect(router.currentRoute.value.query.pubtime).toBeUndefined()
    expect(searchSpy.mock.calls.at(-1)?.[0]).not.toHaveProperty('pubtimeRange')

    wrapper.unmount()
  })

  it('renders search-pubtime-rail strictly on active video tab and enforces 0 DOM on idle and non-video tabs', () => {
    const pinia = createPinia()
    setActivePinia(pinia)
    const services = new NativeServices(new MockNativeTransport({ jobTickMs: 1 }), mockWebPipeline)

    // 1. Video tab ready -> renders 4 pills with data-no-pull-refresh
    const videoView = mount(SearchPageView, {
      props: { model: createBaseModel() },
      global: { plugins: [pinia], provide: { [SERVICES_KEY as symbol]: services } },
    })
    const rail = videoView.get('[data-testid="search-pubtime-rail"]')
    expect(rail.attributes('data-no-pull-refresh')).toBe('true')
    expect(rail.findAll('[data-testid="search-pubtime-pill"]').map((el) => el.text())).toEqual([
      '全部时间',
      '一天内',
      '一周内',
      '半年内',
    ])
    videoView.unmount()

    // 2. Idle state -> 0 DOM
    const idleView = mount(SearchPageView, {
      props: { model: createBaseModel({ status: 'idle', videos: [] }) },
      global: { plugins: [pinia], provide: { [SERVICES_KEY as symbol]: services } },
    })
    expect(idleView.find('[data-testid="search-pubtime-rail"]').exists()).toBe(false)
    idleView.unmount()

    // 3. All 4 non-video tabs -> strictly 0 DOM
    for (const tab of ['bangumi', 'ft', 'live', 'user'] as const) {
      const nonVideoView = mount(SearchPageView, {
        props: {
          model: createBaseModel({
            activeTab: tab,
            bangumiStatus: 'ready',
            ftStatus: 'ready',
            liveStatus: 'ready',
            userStatus: 'ready',
          }),
        },
        global: { plugins: [pinia], provide: { [SERVICES_KEY as symbol]: services } },
      })
      expect(nonVideoView.find('[data-testid="search-pubtime-rail"]').exists()).toBe(false)
      nonVideoView.unmount()
    }
  })

  it('syncs ?q= on blank /search submit, produces ?q=晴天&pubtime=7d with zero orphan URL, and restores on reload (S24-UX1-01)', async () => {
    const pinia = createPinia()
    setActivePinia(pinia)
    const services = new NativeServices(new MockNativeTransport({ jobTickMs: 1 }), mockWebPipeline)
    const searchSpy = vi.spyOn(services.catalog, 'search')
    const router = createRouter({
      history: createMemoryHistory(),
      routes: [
        { path: '/', component: defineComponent({ template: '<div />' }) },
        { path: '/search', component: SearchPage },
      ],
    })
    await router.push('/search')
    await router.isReady()

    const wrapper = mount(SearchPage, {
      global: {
        plugins: [pinia, router],
        provide: { [SERVICES_KEY as symbol]: services },
      },
    })
    await flushPromises()

    // 1. Submit "晴天" from blank /search -> URL gets ?q=晴天 immediately
    const input = wrapper.get('input[aria-label="搜索关键词"]')
    await input.setValue('晴天')
    await wrapper.get('form[role="search"]').trigger('submit')
    await flushPromises()

    expect(router.currentRoute.value.query.q).toBe('晴天')
    expect(router.currentRoute.value.query.pubtime).toBeUndefined()

    // 2. Click 一周内 (7d) -> URL becomes /search?q=晴天&pubtime=7d (zero orphan URL)
    await wrapper.get('[data-testid="search-pubtime-pill"][data-pubtime="7d"]').trigger('click')
    await flushPromises()

    expect(router.currentRoute.value.query).toMatchObject({ q: '晴天', pubtime: '7d' })
    expect(searchSpy).toHaveBeenLastCalledWith(expect.objectContaining({ keyword: '晴天', pubtimeRange: '7d' }))
    wrapper.unmount()

    // 3. Simulated page refresh on /search?q=晴天&pubtime=7d -> fully restores query & 7d
    const freshPinia = createPinia()
    setActivePinia(freshPinia)
    const reloadServices = new NativeServices(new MockNativeTransport({ jobTickMs: 1 }), mockWebPipeline)
    const reloadSpy = vi.spyOn(reloadServices.catalog, 'search')
    const reloadRouter = createRouter({
      history: createMemoryHistory(),
      routes: [
        { path: '/', component: defineComponent({ template: '<div />' }) },
        { path: '/search', component: SearchPage },
      ],
    })
    await reloadRouter.push('/search?q=晴天&pubtime=7d')
    await reloadRouter.isReady()

    const reloaded = mount(SearchPage, {
      global: {
        plugins: [freshPinia, reloadRouter],
        provide: { [SERVICES_KEY as symbol]: reloadServices },
      },
    })
    await flushPromises()

    expect((reloaded.get('input[aria-label="搜索关键词"]').element as HTMLInputElement).value).toBe('晴天')
    expect(reloaded.get('[data-testid="search-pubtime-pill"][data-pubtime="7d"]').classes()).toContain('active')
    expect(reloadSpy).toHaveBeenCalledWith(expect.objectContaining({ keyword: '晴天', pubtimeRange: '7d' }))
    reloaded.unmount()
  })

  it('resets orphan /search?pubtime=7d (no q) back to all, cleans URL, and prevents polluting subsequent "吉他" search (S24-UX1-01)', async () => {
    const pinia = createPinia()
    setActivePinia(pinia)
    const services = new NativeServices(new MockNativeTransport({ jobTickMs: 1 }), mockWebPipeline)
    const searchSpy = vi.spyOn(services.catalog, 'search')
    const router = createRouter({
      history: createMemoryHistory(),
      routes: [
        { path: '/', component: defineComponent({ template: '<div />' }) },
        { path: '/search', component: SearchPage },
      ],
    })
    await router.push('/search?pubtime=7d')
    await router.isReady()

    const wrapper = mount(SearchPage, {
      global: {
        plugins: [pinia, router],
        provide: { [SERVICES_KEY as symbol]: services },
      },
    })
    await flushPromises()

    // Orphan ?pubtime=7d must be stripped and must not trigger a search
    expect(router.currentRoute.value.query.pubtime).toBeUndefined()
    expect(searchSpy).not.toHaveBeenCalled()

    // Subsequent search for "吉他" must NOT carry stale 7d filter
    const input = wrapper.get('input[aria-label="搜索关键词"]')
    await input.setValue('吉他')
    await wrapper.get('form[role="search"]').trigger('submit')
    await flushPromises()

    expect(router.currentRoute.value.query.q).toBe('吉他')
    expect(router.currentRoute.value.query.pubtime).toBeUndefined()
    expect(searchSpy).toHaveBeenCalledTimes(1)
    expect(searchSpy.mock.calls.at(-1)?.[0]).toMatchObject({ keyword: '吉他' })
    expect(searchSpy.mock.calls.at(-1)?.[0]).not.toHaveProperty('pubtimeRange')
    expect(wrapper.get('[data-testid="search-pubtime-pill"][data-pubtime="all"]').classes()).toContain('active')

    wrapper.unmount()
  })

  it('scrolls narrow 320px pubtime rail horizontally via rail.scrollLeft to keep active pill >= 24px clear of right fade mask with zero vertical jump (S24-UX1-02)', async () => {
    const pinia = createPinia()
    setActivePinia(pinia)
    const services = new NativeServices(new MockNativeTransport({ jobTickMs: 1 }), mockWebPipeline)

    const wrapper = mount(SearchPageView, {
      props: { model: createBaseModel({ pubtimeRange: 'all' }) },
      global: { plugins: [pinia], provide: { [SERVICES_KEY as symbol]: services } },
    })

    const railEl = wrapper.get('[data-testid="search-pubtime-rail"]').element as HTMLElement
    Object.defineProperty(railEl, 'clientWidth', { configurable: true, value: 214 })
    Object.defineProperty(railEl, 'scrollWidth', { configurable: true, value: 298 })
    railEl.scrollLeft = 0

    const pills = wrapper.findAll('[data-testid="search-pubtime-pill"]')
    const geometries = [
      { left: 0, width: 75 },
      { left: 79, width: 62 },
      { left: 145, width: 62 },
      { left: 211, width: 62 },
    ]
    const scrollIntoViewSpies: ReturnType<typeof vi.fn>[] = []
    pills.forEach((pill, idx) => {
      const el = pill.element as HTMLElement
      const geo = geometries[idx]!
      Object.defineProperty(el, 'offsetLeft', { configurable: true, value: geo.left })
      Object.defineProperty(el, 'offsetWidth', { configurable: true, value: geo.width })
      const spy = vi.fn()
      el.scrollIntoView = spy
      scrollIntoViewSpies.push(spy)
    })

    // Activate 7d ("一周内"): centered and well clear of the 24px right fade mask
    await wrapper.setProps({ model: createBaseModel({ pubtimeRange: '7d' }) })
    await nextTick()
    await nextTick()
    expect(railEl.scrollLeft).toBeGreaterThanOrEqual(17)
    expect(207 - railEl.scrollLeft).toBeLessThanOrEqual(214 - 24)
    expect(scrollIntoViewSpies.every((s) => s.mock.calls.length === 0)).toBe(true)

    // Activate 180d ("半年内"): scrolls to maxScroll (84) so right edge 273-84=189 <= 190 (clears 24px fade)
    await wrapper.setProps({ model: createBaseModel({ pubtimeRange: '180d' }) })
    await nextTick()
    await nextTick()
    expect(railEl.scrollLeft).toBe(84)
    expect(273 - railEl.scrollLeft).toBeLessThanOrEqual(214 - 24)
    expect(scrollIntoViewSpies.every((s) => s.mock.calls.length === 0)).toBe(true)

    // Reset back to "all" -> resets horizontal scrollLeft cleanly to 0
    await wrapper.setProps({ model: createBaseModel({ pubtimeRange: 'all' }) })
    await nextTick()
    await nextTick()
    expect(railEl.scrollLeft).toBe(0)

    wrapper.unmount()
  })
})
