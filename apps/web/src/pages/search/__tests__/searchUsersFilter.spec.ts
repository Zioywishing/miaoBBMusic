import { flushPromises, mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { defineComponent, nextTick } from 'vue'
import { createMemoryHistory, createRouter } from 'vue-router'
import { mockWebPipeline } from '@test/mockWebPipeline'
import { MockNativeTransport } from '@test/MockNativeTransport'
import SearchPageView from '@/pages/search/components/SearchPageView.vue'
import {
  normalizeSearchUserOrder,
  normalizeSearchUserType,
  useSearchPage,
} from '@/pages/search/hooks/useSearchPage'
import SearchPage from '@/pages/search/index.vue'
import type { SearchPageViewModel } from '@/pages/search/types'
import { SERVICES_KEY } from '@/services/context'
import { NativeServices } from '@/services/NativeServices'
import type { SearchUsersPageModel } from '@/types/app'

function createBaseModel(overrides: Partial<SearchPageViewModel> = {}): SearchPageViewModel {
  return {
    query: '音乐',
    activeTab: 'user',
    order: 'totalrank',
    duration: 0,
    tid: 0,
    pubtimeRange: 'all',
    hasActiveFilters: false,
    showSearchDiscovery: false,
    status: 'ready',
    videos: [],
    totalLabel: '',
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
    users: [
      {
        mid: '1001',
        name: '音乐实验室',
        avatarUrl: 'mock-avatar-1',
        initial: '音',
        sign: '现场音乐制作人',
        level: 6,
        fansLabel: '12.5万',
        videosLabel: '86',
        officialDesc: 'bilibili 知名音乐UP主',
        isLive: false,
        isFollowing: false,
      },
    ],
    userTotalLabel: '1 位 UP 主',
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

describe('Sprint 25 Pillar 3: Search UP user server-side order & userType filter', () => {
  afterEach(() => {
    vi.restoreAllMocks()
    document.body.innerHTML = ''
  })

  it('enforces strict 0 DOM on idle state and all 4 non-user tabs, and renders rails + deep-link type 2 gracefully on active user tab', async () => {
    const pinia = createPinia()
    setActivePinia(pinia)
    const services = new NativeServices(new MockNativeTransport({ jobTickMs: 1 }), mockWebPipeline)

    // 1. Idle state on user tab -> strictly 0 DOM
    const idleUserView = mount(SearchPageView, {
      props: { model: createBaseModel({ activeTab: 'user', userStatus: 'idle', query: '', users: [] }) },
      global: { plugins: [pinia], provide: { [SERVICES_KEY as symbol]: services } },
    })
    expect(idleUserView.find('[data-testid="search-user-filters"]').exists()).toBe(false)
    expect(idleUserView.find('[data-testid="search-user-order-rail"]').exists()).toBe(false)
    expect(idleUserView.find('[data-testid="search-user-type-rail"]').exists()).toBe(false)
    idleUserView.unmount()

    // 2. All 4 non-user tabs -> strictly 0 DOM
    for (const tab of ['video', 'bangumi', 'ft', 'live'] as const) {
      const nonUserView = mount(SearchPageView, {
        props: { model: createBaseModel({ activeTab: tab }) },
        global: { plugins: [pinia], provide: { [SERVICES_KEY as symbol]: services } },
      })
      expect(nonUserView.find('[data-testid="search-user-filters"]').exists()).toBe(false)
      expect(nonUserView.findAll('[data-testid="search-user-order-pill"]')).toHaveLength(0)
      expect(nonUserView.findAll('[data-testid="search-user-type-pill"]')).toHaveLength(0)
      nonUserView.unmount()
    }

    // 3. Active user tab -> renders exact labels, data-no-pull-refresh, and toggles reset button
    const userView = mount(SearchPageView, {
      props: { model: createBaseModel({ activeTab: 'user', userOrder: 'default', userType: 0, hasActiveUserFilters: false }) },
      global: { plugins: [pinia], provide: { [SERVICES_KEY as symbol]: services } },
    })
    expect(userView.find('[data-testid="search-user-filters"]').exists()).toBe(true)
    const orderRail = userView.get('[data-testid="search-user-order-rail"]')
    const typeRail = userView.get('[data-testid="search-user-type-rail"]')
    expect(orderRail.attributes('data-no-pull-refresh')).toBe('true')
    expect(typeRail.attributes('data-no-pull-refresh')).toBe('true')
    expect(userView.findAll('[data-testid="search-user-order-pill"]').map((p) => [p.attributes('data-user-order'), p.text()])).toEqual([
      ['default', '默认排序'],
      ['fans', '粉丝数最多'],
      ['level', '等级最高'],
    ])
    expect(userView.findAll('[data-testid="search-user-type-pill"]').map((p) => [p.attributes('data-user-type'), p.text()])).toEqual([
      ['0', '全部'],
      ['1', 'UP 主'],
      ['3', '认证用户'],
    ])
    expect(userView.find('[data-testid="search-user-reset-btn"]').exists()).toBe(false)

    // Deep-linked userType=2 renders gracefully with active 普通用户 pill + reset button
    await userView.setProps({
      model: createBaseModel({ activeTab: 'user', userOrder: 'fans', userType: 2, hasActiveUserFilters: true }),
    })
    expect(userView.find('[data-testid="search-user-reset-btn"]').exists()).toBe(true)
    const normalUserPill = userView.find('[data-testid="search-user-type-pill"][data-user-type="2"]')
    expect(normalUserPill.exists()).toBe(true)
    expect(normalUserPill.text()).toBe('普通用户')
    expect(normalUserPill.classes()).toContain('active')

    // Empty filtered user state exposes reset CTA
    await userView.setProps({
      model: createBaseModel({
        activeTab: 'user',
        userStatus: 'empty',
        users: [],
        userOrder: 'level',
        userType: 3,
        hasActiveUserFilters: true,
      }),
    })
    const emptyResetBtn = userView.find('.empty-state button')
    expect(emptyResetBtn.exists()).toBe(true)
    expect(emptyResetBtn.text()).toContain('重置筛选条件')
    await emptyResetBtn.trigger('click')
    expect(userView.emitted('resetUserFilters')).toHaveLength(1)

    userView.unmount()
  })

  it('normalizes userOrder/userType, forwards non-default filters to searchUsers, preserves them across loadMore, and resets cleanly', async () => {
    expect(normalizeSearchUserOrder('default')).toBe('default')
    expect(normalizeSearchUserOrder('fans')).toBe('fans')
    expect(normalizeSearchUserOrder('level')).toBe('level')
    expect(normalizeSearchUserOrder('bogus')).toBe('default')
    expect(normalizeSearchUserOrder(undefined)).toBe('default')

    expect(normalizeSearchUserType(0)).toBe(0)
    expect(normalizeSearchUserType(1)).toBe(1)
    expect(normalizeSearchUserType(2)).toBe(2)
    expect(normalizeSearchUserType(3)).toBe(3)
    expect(normalizeSearchUserType('1')).toBe(1)
    expect(normalizeSearchUserType('2')).toBe(2)
    expect(normalizeSearchUserType('3')).toBe(3)
    expect(normalizeSearchUserType('99')).toBe(0)
    expect(normalizeSearchUserType(null)).toBe(0)

    const pinia = createPinia()
    setActivePinia(pinia)
    const services = new NativeServices(new MockNativeTransport({ jobTickMs: 1 }), mockWebPipeline)
    const searchUsersSpy = vi.spyOn(services.catalog, 'searchUsers')
    const searchVideosSpy = vi.spyOn(services.catalog, 'search')
    const page = useSearchPage(services, vi.fn())

    // Staying on video tab never sends user filters or calls searchUsers
    await page.actions.selectKeyword('音乐')
    expect(searchVideosSpy).toHaveBeenCalledTimes(1)
    expect(searchUsersSpy).not.toHaveBeenCalled()

    // Switch to UP tab -> default order & userType are omitted
    await page.actions.setActiveTab('user')
    expect(page.vm.value.userOrder).toBe('default')
    expect(page.vm.value.userType).toBe(0)
    expect(page.vm.value.hasActiveUserFilters).toBe(false)
    expect(searchUsersSpy).toHaveBeenCalledTimes(1)
    expect(searchUsersSpy.mock.calls.at(-1)?.[0]).not.toHaveProperty('order')
    expect(searchUsersSpy.mock.calls.at(-1)?.[0]).not.toHaveProperty('userType')

    // Switch order -> fans
    await page.actions.setUserOrder('fans')
    expect(page.vm.value.userOrder).toBe('fans')
    expect(page.vm.value.hasActiveUserFilters).toBe(true)
    expect(searchUsersSpy.mock.calls.at(-1)?.[0]).toMatchObject({ keyword: '音乐', page: 1, order: 'fans' })
    expect(searchUsersSpy.mock.calls.at(-1)?.[0]).not.toHaveProperty('userType')

    // Switch order -> level & userType -> 1 (UP 主)
    await page.actions.setUserOrder('level')
    await page.actions.setUserType(1)
    expect(page.vm.value.userOrder).toBe('level')
    expect(page.vm.value.userType).toBe(1)
    expect(searchUsersSpy.mock.calls.at(-1)?.[0]).toMatchObject({
      keyword: '音乐',
      page: 1,
      order: 'level',
      userType: 1,
    })

    // Pagination loadMore preserves current order & userType
    searchUsersSpy.mockResolvedValueOnce({
      items: [
        {
          mid: '9001',
          name: '认证创作者 A',
          avatarId: 'mock-avatar-1',
          sign: '乐评人',
          fans: 900000,
          videos: 120,
          level: 6,
          officialDesc: 'bilibili 知名音乐UP主',
          isLive: false,
          isFollowing: false,
        },
      ],
      page: 1,
      total: 2,
      nextCursor: 'page-2',
      hasMore: true,
    })
    await page.actions.setUserType(3)
    expect(searchUsersSpy.mock.calls.at(-1)?.[0]).toMatchObject({
      keyword: '音乐',
      page: 1,
      order: 'level',
      userType: 3,
    })

    searchUsersSpy.mockResolvedValueOnce({
      items: [
        {
          mid: '9002',
          name: '认证创作者 B',
          avatarId: 'mock-avatar-2',
          sign: '混音师',
          fans: 500000,
          videos: 64,
          level: 6,
          officialDesc: '音乐制作人',
          isLive: false,
          isFollowing: false,
        },
      ],
      page: 2,
      total: 2,
      nextCursor: '',
      hasMore: false,
    })
    await page.actions.loadMore()
    expect(searchUsersSpy.mock.calls.at(-1)?.[0]).toMatchObject({
      keyword: '音乐',
      cursor: 'page-2',
      page: 2,
      order: 'level',
      userType: 3,
    })
    expect(page.vm.value.users.map((u) => u.mid)).toEqual(['9001', '9002'])

    // Reset restores defaults and re-fetches without order/userType
    await page.actions.resetUserFilters()
    expect(page.vm.value.userOrder).toBe('default')
    expect(page.vm.value.userType).toBe(0)
    expect(page.vm.value.hasActiveUserFilters).toBe(false)
    expect(searchUsersSpy.mock.calls.at(-1)?.[0]).toMatchObject({ keyword: '音乐', page: 1 })
    expect(searchUsersSpy.mock.calls.at(-1)?.[0]).not.toHaveProperty('order')
    expect(searchUsersSpy.mock.calls.at(-1)?.[0]).not.toHaveProperty('userType')
  })

  it('syncs ?tab=user&q=...&uorder=fans&utype=3 bidirectionally, restores on reload, resets on reset/clear, and handles deep-link utype=2', async () => {
    const pinia = createPinia()
    setActivePinia(pinia)
    const services = new NativeServices(new MockNativeTransport({ jobTickMs: 1 }), mockWebPipeline)
    const searchUsersSpy = vi.spyOn(services.catalog, 'searchUsers')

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

    // Submit keyword -> writes ?q=音乐, then switch to UP 主 tab -> writes ?tab=user&q=音乐
    const input = wrapper.get('input[aria-label="搜索关键词"]')
    await input.setValue('音乐')
    await wrapper.get('form[role="search"]').trigger('submit')
    await flushPromises()
    expect(router.currentRoute.value.query.q).toBe('音乐')

    const userTab = wrapper.findAll('[role="tab"]').find((el) => el.text() === 'UP 主')
    expect(userTab).toBeDefined()
    await userTab!.trigger('click')
    await flushPromises()
    expect(router.currentRoute.value.query).toEqual({ tab: 'user', q: '音乐' })

    // Click 粉丝数最多 & 认证用户 -> syncs ?tab=user&q=音乐&uorder=fans&utype=3
    await wrapper.get('[data-testid="search-user-order-pill"][data-user-order="fans"]').trigger('click')
    await flushPromises()
    expect(router.currentRoute.value.query).toEqual({ tab: 'user', q: '音乐', uorder: 'fans' })
    expect(searchUsersSpy.mock.calls.at(-1)?.[0]).toMatchObject({ keyword: '音乐', order: 'fans' })

    await wrapper.get('[data-testid="search-user-type-pill"][data-user-type="3"]').trigger('click')
    await flushPromises()
    expect(router.currentRoute.value.query).toEqual({
      tab: 'user',
      q: '音乐',
      uorder: 'fans',
      utype: '3',
    })
    expect(searchUsersSpy.mock.calls.at(-1)?.[0]).toMatchObject({
      keyword: '音乐',
      order: 'fans',
      userType: 3,
    })

    const persistedFullPath = router.currentRoute.value.fullPath
    wrapper.unmount()

    // Simulated page reload with fresh Pinia store restores full UP tab + order + type
    const reloadPinia = createPinia()
    setActivePinia(reloadPinia)
    const reloadServices = new NativeServices(new MockNativeTransport({ jobTickMs: 1 }), mockWebPipeline)
    const reloadSpy = vi.spyOn(reloadServices.catalog, 'searchUsers')
    const reloadRouter = createRouter({
      history: createMemoryHistory(),
      routes: [
        { path: '/', component: defineComponent({ template: '<div />' }) },
        { path: '/search', component: SearchPage },
      ],
    })
    await reloadRouter.push(persistedFullPath)
    await reloadRouter.isReady()

    const reloaded = mount(SearchPage, {
      global: {
        plugins: [reloadPinia, reloadRouter],
        provide: { [SERVICES_KEY as symbol]: reloadServices },
      },
    })
    await flushPromises()

    expect((reloaded.get('input[aria-label="搜索关键词"]').element as HTMLInputElement).value).toBe('音乐')
    expect(reloaded.get('[data-testid="search-user-order-pill"][data-user-order="fans"]').classes()).toContain('active')
    expect(reloaded.get('[data-testid="search-user-type-pill"][data-user-type="3"]').classes()).toContain('active')
    expect(reloaded.find('[data-testid="search-user-reset-btn"]').exists()).toBe(true)
    expect(reloadSpy).toHaveBeenCalledTimes(1)
    expect(reloadSpy).toHaveBeenCalledWith(expect.objectContaining({
      keyword: '音乐',
      page: 1,
      order: 'fans',
      userType: 3,
    }))

    // Click reset -> removes uorder/utype from URL and re-fetches cleanly
    await reloaded.get('[data-testid="search-user-reset-btn"]').trigger('click')
    await flushPromises()
    expect(reloadRouter.currentRoute.value.query).toEqual({ tab: 'user', q: '音乐' })
    expect(reloadSpy.mock.calls.at(-1)?.[0]).not.toHaveProperty('order')
    expect(reloadSpy.mock.calls.at(-1)?.[0]).not.toHaveProperty('userType')

    // Deep-link utype=2 is accepted and cleared on clearQuery
    await reloadRouter.push('/search?tab=user&q=%E9%9F%B3%E4%B9%90&uorder=level&utype=2')
    await flushPromises()
    expect(reloadSpy.mock.calls.at(-1)?.[0]).toMatchObject({
      keyword: '音乐',
      order: 'level',
      userType: 2,
    })
    expect(reloaded.get('[data-testid="search-user-type-pill"][data-user-type="2"]').classes()).toContain('active')

    // Clicking clear button strips q/uorder/utype and hides filter panel (0 DOM)
    await reloaded.get('button[aria-label="清空搜索词"]').trigger('click')
    await flushPromises()
    expect(reloadRouter.currentRoute.value.query.q).toBeUndefined()
    expect(reloadRouter.currentRoute.value.query.uorder).toBeUndefined()
    expect(reloadRouter.currentRoute.value.query.utype).toBeUndefined()
    expect(reloaded.find('[data-testid="search-user-filters"]').exists()).toBe(false)

    reloaded.unmount()
  })

  it('cleans orphan /search?tab=user&uorder=fans&utype=3 (no q) back to defaults without polluting subsequent search (S24-UX1-01)', async () => {
    const pinia = createPinia()
    setActivePinia(pinia)
    const services = new NativeServices(new MockNativeTransport({ jobTickMs: 1 }), mockWebPipeline)
    const searchUsersSpy = vi.spyOn(services.catalog, 'searchUsers')
    const router = createRouter({
      history: createMemoryHistory(),
      routes: [
        { path: '/', component: defineComponent({ template: '<div />' }) },
        { path: '/search', component: SearchPage },
      ],
    })
    await router.push('/search?tab=user&uorder=fans&utype=3')
    await router.isReady()

    const wrapper = mount(SearchPage, {
      global: {
        plugins: [pinia, router],
        provide: { [SERVICES_KEY as symbol]: services },
      },
    })
    await flushPromises()

    // Orphan uorder/utype must be stripped immediately and must not trigger any RPC
    expect(router.currentRoute.value.query.uorder).toBeUndefined()
    expect(router.currentRoute.value.query.utype).toBeUndefined()
    expect(searchUsersSpy).not.toHaveBeenCalled()
    expect(wrapper.find('[data-testid="search-user-filters"]').exists()).toBe(false)

    // Subsequent search must stay clean with default order & userType=0
    const input = wrapper.get('input[aria-label="搜索关键词"]')
    await input.setValue('现场')
    await wrapper.get('form[role="search"]').trigger('submit')
    await flushPromises()

    expect(router.currentRoute.value.query).toEqual({ tab: 'user', q: '现场' })
    expect(searchUsersSpy).toHaveBeenCalledTimes(1)
    expect(searchUsersSpy.mock.calls.at(-1)?.[0]).toMatchObject({ keyword: '现场', page: 1 })
    expect(searchUsersSpy.mock.calls.at(-1)?.[0]).not.toHaveProperty('order')
    expect(searchUsersSpy.mock.calls.at(-1)?.[0]).not.toHaveProperty('userType')
    expect(wrapper.get('[data-testid="search-user-order-pill"][data-user-order="default"]').classes()).toContain('active')
    expect(wrapper.get('[data-testid="search-user-type-pill"][data-user-type="0"]').classes()).toContain('active')
    expect(wrapper.find('[data-testid="search-user-reset-btn"]').exists()).toBe(false)

    wrapper.unmount()
  })

  it('guards against out-of-order race conditions when rapidly switching UP filters', async () => {
    const pinia = createPinia()
    setActivePinia(pinia)
    const services = new NativeServices(new MockNativeTransport({ jobTickMs: 1 }), mockWebPipeline)
    const searchUsersSpy = vi.spyOn(services.catalog, 'searchUsers')
    const page = useSearchPage(services, vi.fn())

    await page.actions.setActiveTab('user')
    await page.actions.selectKeyword('吉他')

    let resolveSlowFans!: (val: SearchUsersPageModel) => void
    let rejectSlowType!: (err: unknown) => void
    const slowFansPromise = new Promise<SearchUsersPageModel>((resolve) => {
      resolveSlowFans = resolve
    })
    const slowTypePromise = new Promise<SearchUsersPageModel>((_, reject) => {
      rejectSlowType = reject
    })

    searchUsersSpy.mockReset()
    searchUsersSpy
      .mockReturnValueOnce(slowFansPromise)
      .mockReturnValueOnce(slowTypePromise)
      .mockResolvedValueOnce({
        items: [
          {
            mid: '777',
            name: '最新等级认证 UP',
            avatarId: 'mock-avatar-1',
            sign: '最新结果',
            fans: 320000,
            videos: 99,
            level: 6,
            officialDesc: '认证音乐人',
            isLive: false,
            isFollowing: false,
          },
        ],
        page: 1,
        total: 1,
        nextCursor: '',
        hasMore: false,
      })

    const req1 = page.actions.setUserOrder('fans')
    const req2 = page.actions.setUserType(1)
    const req3 = page.actions.setUserOrder('level')

    await req3
    expect(page.vm.value.users.map((u) => u.mid)).toEqual(['777'])
    expect(page.vm.value.userStatus).toBe('ready')

    // Stale req1 resolves late and stale req2 rejects late -> neither may overwrite req3
    resolveSlowFans({
      items: [
        {
          mid: '111',
          name: '过期粉丝排序结果',
          avatarId: 'mock-avatar-2',
          sign: '旧结果',
          fans: 9999999,
          videos: 10,
          level: 5,
          officialDesc: null,
          isLive: false,
          isFollowing: false,
        },
      ],
      page: 1,
      total: 1,
      nextCursor: '',
      hasMore: false,
    })
    rejectSlowType(new Error('late network timeout'))
    await Promise.all([req1, req2])

    expect(page.vm.value.userStatus).toBe('ready')
    expect(page.vm.value.userErrorCode).toBeNull()
    expect(page.vm.value.users.map((u) => u.mid)).toEqual(['777'])
  })

  it('scrolls narrow 320px UP order/type rails via rail.scrollLeft to keep active pill >= 24px clear of right fade mask with zero vertical scrollIntoView', async () => {
    const pinia = createPinia()
    setActivePinia(pinia)
    const services = new NativeServices(new MockNativeTransport({ jobTickMs: 1 }), mockWebPipeline)

    const wrapper = mount(SearchPageView, {
      props: { model: createBaseModel({ activeTab: 'user', userOrder: 'default', userType: 0 }) },
      global: { plugins: [pinia], provide: { [SERVICES_KEY as symbol]: services } },
    })

    const orderRail = wrapper.get('[data-testid="search-user-order-rail"]').element as HTMLElement
    Object.defineProperty(orderRail, 'clientWidth', { configurable: true, value: 214 })
    Object.defineProperty(orderRail, 'scrollWidth', { configurable: true, value: 280 })
    orderRail.scrollLeft = 0

    const orderGeos = [
      { left: 0, width: 76 },
      { left: 80, width: 88 },
      { left: 172, width: 76 },
    ]
    const scrollIntoViewSpies: ReturnType<typeof vi.fn>[] = []
    wrapper.findAll('[data-testid="search-user-order-pill"]').forEach((pill, idx) => {
      const el = pill.element as HTMLElement
      Object.defineProperty(el, 'offsetLeft', { configurable: true, value: orderGeos[idx]!.left })
      Object.defineProperty(el, 'offsetWidth', { configurable: true, value: orderGeos[idx]!.width })
      const spy = vi.fn()
      el.scrollIntoView = spy
      scrollIntoViewSpies.push(spy)
    })

    const typeRail = wrapper.get('[data-testid="search-user-type-rail"]').element as HTMLElement
    Object.defineProperty(typeRail, 'clientWidth', { configurable: true, value: 214 })
    Object.defineProperty(typeRail, 'scrollWidth', { configurable: true, value: 264 })
    typeRail.scrollLeft = 0

    const typeGeos = [
      { left: 0, width: 52 },
      { left: 56, width: 64 },
      { left: 124, width: 84 },
    ]
    wrapper.findAll('[data-testid="search-user-type-pill"]').forEach((pill, idx) => {
      const el = pill.element as HTMLElement
      Object.defineProperty(el, 'offsetLeft', { configurable: true, value: typeGeos[idx]!.left })
      Object.defineProperty(el, 'offsetWidth', { configurable: true, value: typeGeos[idx]!.width })
      const spy = vi.fn()
      el.scrollIntoView = spy
      scrollIntoViewSpies.push(spy)
    })

    // Activate level ("等级最高", right edge 248) & 3 ("认证用户", right edge 208)
    await wrapper.setProps({
      model: createBaseModel({
        activeTab: 'user',
        userOrder: 'level',
        userType: 3,
        hasActiveUserFilters: true,
      }),
    })
    await nextTick()
    await nextTick()

    expect(orderRail.scrollLeft).toBeGreaterThanOrEqual(58)
    expect(248 - orderRail.scrollLeft).toBeLessThanOrEqual(214 - 24)
    expect(typeRail.scrollLeft).toBeGreaterThanOrEqual(18)
    expect(208 - typeRail.scrollLeft).toBeLessThanOrEqual(214 - 24)
    expect(scrollIntoViewSpies.every((s) => s.mock.calls.length === 0)).toBe(true)

    // Reset back to defaults -> both scrollLeft return to 0
    await wrapper.setProps({
      model: createBaseModel({
        activeTab: 'user',
        userOrder: 'default',
        userType: 0,
        hasActiveUserFilters: false,
      }),
    })
    await nextTick()
    await nextTick()

    expect(orderRail.scrollLeft).toBe(0)
    expect(typeRail.scrollLeft).toBe(0)
    wrapper.unmount()
  })
})
