import { mockWebPipeline } from '@test/mockWebPipeline'
import { MockNativeTransport } from '@test/MockNativeTransport'
import { flushPromises, mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { createMemoryHistory, createRouter } from 'vue-router'
import SearchPageView from '@/pages/search/components/SearchPageView.vue'
import { normalizeSearchTid, useSearchPage } from '@/pages/search/hooks/useSearchPage'
import SearchPage from '@/pages/search/index.vue'
import type { SearchPageViewModel } from '@/pages/search/types'
import { SERVICES_KEY } from '@/services/context'
import { NativeServices } from '@/services/NativeServices'
import { SEARCH_VIDEO_TIDS, type SearchTab } from '@/types/app'

function createBaseModel(overrides: Partial<SearchPageViewModel> = {}): SearchPageViewModel {
  return {
    query: '现场',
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
        videoId: 'BV1TID001',
        title: '现场演出',
        authorName: '乐队官方',
        coverUrl: 'cover-1',
        durationLabel: '04:12',
        playCountLabel: '1.2万',
        tone: '#111',
      },
    ],
    totalLabel: '1 个结果',
    hasMore: false,
    errorCode: null,
    canRetry: false,
    bangumiStatus: 'ready',
    bangumiItems: [],
    bangumiTotalLabel: '',
    bangumiHasMore: false,
    bangumiErrorCode: null,
    bangumiCanRetry: false,
    ftStatus: 'ready',
    ftItems: [],
    ftTotalLabel: '',
    ftHasMore: false,
    ftErrorCode: null,
    ftCanRetry: false,
    liveStatus: 'ready',
    liveItems: [],
    liveTotalLabel: '',
    liveHasMore: false,
    liveErrorCode: null,
    liveCanRetry: false,
    userOrder: 'default',
    userType: 0,
    hasActiveUserFilters: false,
    userStatus: 'ready',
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

describe('Sprint 18 Pillar 3 — Video Search Official Partition Filter (tids)', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
  })

  it('normalizes valid official SearchTids and sanitizes invalid values to 0', () => {
    for (const item of SEARCH_VIDEO_TIDS) {
      expect(normalizeSearchTid(item.id)).toBe(item.id)
      expect(normalizeSearchTid(String(item.id))).toBe(item.id)
    }
    expect(normalizeSearchTid(' 188 ')).toBe(188)
    expect(normalizeSearchTid(99999)).toBe(0)
    expect(normalizeSearchTid('99999')).toBe(0)
    expect(normalizeSearchTid(-1)).toBe(0)
    expect(normalizeSearchTid('music')).toBe(0)
    expect(normalizeSearchTid('')).toBe(0)
    expect(normalizeSearchTid(null)).toBe(0)
    expect(normalizeSearchTid(undefined)).toBe(0)
  })

  it('renders all 14 official partition pills ONLY on non-idle video tab and 0 DOM on idle + other 4 tabs', () => {
    const pinia = createPinia()

    // Active video tab renders all 14 pills with data-no-pull-refresh="true"
    const videoWrapper = mount(SearchPageView, {
      global: { plugins: [pinia] },
      props: { model: createBaseModel({ activeTab: 'video', status: 'ready', tid: 3 }) },
    })
    const rail = videoWrapper.find('[data-testid="search-tid-rail"]')
    expect(rail.exists()).toBe(true)
    expect(rail.attributes('data-no-pull-refresh')).toBe('true')
    const pills = videoWrapper.findAll('[data-testid="search-tid-pill"]')
    expect(pills).toHaveLength(SEARCH_VIDEO_TIDS.length)
    expect(pills).toHaveLength(14)
    expect(pills.map((btn) => btn.text())).toEqual(SEARCH_VIDEO_TIDS.map((item) => item.label))
    const musicPill = pills.find((btn) => btn.attributes('data-tid') === '3')
    expect(musicPill?.classes()).toContain('active')
    expect(musicPill?.attributes('aria-pressed')).toBe('true')
    videoWrapper.unmount()

    // Idle state renders strictly 0 DOM for partition rail
    const idleWrapper = mount(SearchPageView, {
      global: { plugins: [pinia] },
      props: { model: createBaseModel({ activeTab: 'video', status: 'idle', query: '', videos: [] }) },
    })
    expect(idleWrapper.find('[data-testid="search-tid-rail"]').exists()).toBe(false)
    expect(idleWrapper.findAll('[data-testid="search-tid-pill"]')).toHaveLength(0)
    idleWrapper.unmount()

    // Other 4 tabs (bangumi / ft / live / user) render strictly 0 DOM for partition rail
    const otherTabs: SearchTab[] = ['bangumi', 'ft', 'live', 'user']
    for (const tab of otherTabs) {
      const wrapper = mount(SearchPageView, {
        global: { plugins: [pinia] },
        props: { model: createBaseModel({ activeTab: tab }) },
      })
      expect(wrapper.find('[data-testid="search-tid-rail"]').exists()).toBe(false)
      expect(wrapper.findAll('[data-testid="search-tid-pill"]')).toHaveLength(0)
      wrapper.unmount()
    }
  })

  it('forwards tid to services.catalog.search, tracks hasActiveFilters, and resets tid on resetFilters()', async () => {
    const transport = new MockNativeTransport({ jobTickMs: 1 })
    const services = new NativeServices(transport, mockWebPipeline)
    const searchSpy = vi.spyOn(services.catalog, 'search')
    const page = useSearchPage(services, vi.fn())

    await page.actions.selectKeyword('现场')
    expect(page.vm.value.tid).toBe(0)
    expect(page.vm.value.hasActiveFilters).toBe(false)
    expect(searchSpy).toHaveBeenLastCalledWith({ keyword: '现场', cursor: '' })

    await page.actions.setTid(3)
    expect(page.vm.value.tid).toBe(3)
    expect(page.vm.value.hasActiveFilters).toBe(true)
    expect(searchSpy).toHaveBeenLastCalledWith({ keyword: '现场', cursor: '', tid: 3 })

    await page.actions.setTid(1)
    expect(page.vm.value.tid).toBe(1)
    expect(searchSpy).toHaveBeenLastCalledWith({ keyword: '现场', cursor: '', tid: 1 })

    await page.actions.resetFilters()
    expect(page.vm.value.tid).toBe(0)
    expect(page.vm.value.order).toBe('totalrank')
    expect(page.vm.value.duration).toBe(0)
    expect(page.vm.value.hasActiveFilters).toBe(false)
    expect(searchSpy).toHaveBeenLastCalledWith({ keyword: '现场', cursor: '' })
  })

  it('parses ?tid= from URL, sanitizes invalid values, and bidirectionally syncs URL query on change & reset', async () => {
    const pinia = createPinia()
    setActivePinia(pinia)
    const transport = new MockNativeTransport({ jobTickMs: 1 })
    const services = new NativeServices(transport, mockWebPipeline)
    const searchSpy = vi.spyOn(services.catalog, 'search')

    const router = createRouter({
      history: createMemoryHistory(),
      routes: [
        { path: '/search', component: SearchPage },
        { path: '/video/:id', component: { template: '<div />' } },
      ],
    })
    await router.push('/search?q=%E7%8E%B0%E5%9C%BA&tid=3')
    await router.isReady()

    const wrapper = mount(SearchPage, {
      global: {
        plugins: [pinia, router],
        provide: { [SERVICES_KEY as symbol]: services },
      },
    })
    await flushPromises()

    // Initial deep-link triggers exactly 1 video search with tid: 3
    expect(searchSpy).toHaveBeenCalledTimes(1)
    expect(searchSpy).toHaveBeenLastCalledWith({ keyword: '现场', cursor: '', tid: 3 })
    expect(router.currentRoute.value.query.tid).toBe('3')

    // Clicking 动画 (tid=1) updates URL ?tid=1 and calls search with tid: 1
    const animePill = wrapper.find('[data-testid="search-tid-pill"][data-tid="1"]')
    expect(animePill.exists()).toBe(true)
    await animePill.trigger('click')
    await flushPromises()

    expect(router.currentRoute.value.query.tid).toBe('1')
    expect(searchSpy).toHaveBeenLastCalledWith({ keyword: '现场', cursor: '', tid: 1 })

    // Clicking 重置筛选 removes ?tid from URL and calls search without tid
    const resetBtn = wrapper.find('[data-testid="search-reset-filters"]')
    expect(resetBtn.exists()).toBe(true)
    await resetBtn.trigger('click')
    await flushPromises()

    expect(router.currentRoute.value.query.tid).toBeUndefined()
    expect(searchSpy).toHaveBeenLastCalledWith({ keyword: '现场', cursor: '' })

    // Navigating to an invalid ?tid=99999 sanitizes cleanly to 0
    await router.push('/search?q=%E4%B9%90%E9%98%9F&tid=99999')
    await flushPromises()
    expect(searchSpy).toHaveBeenLastCalledWith({ keyword: '乐队', cursor: '' })

    wrapper.unmount()
  })
})
