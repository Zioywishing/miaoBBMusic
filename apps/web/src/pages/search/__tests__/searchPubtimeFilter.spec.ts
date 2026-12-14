import { flushPromises, mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { defineComponent } from 'vue'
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
})
