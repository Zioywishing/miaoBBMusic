import { mockWebPipeline } from '@test/mockWebPipeline'
import { MockNativeTransport } from '@test/MockNativeTransport'
import { mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { useAppBootstrap } from '@/app/bootstrap/useAppBootstrap'
import SearchPageView from '@/pages/search/components/SearchPageView.vue'
import SearchUserCard from '@/pages/search/components/SearchUserCard.vue'
import { useSearchPage } from '@/pages/search/hooks/useSearchPage'
import { NativeServices } from '@/services/NativeServices'
import { useSettingsStore } from '@/stores/settings'
import { AppError, type SearchResultModel } from '@/types/app'

async function setup() {
  const services = new NativeServices(new MockNativeTransport({ jobTickMs: 1 }), mockWebPipeline)
  await useAppBootstrap(services).start()
  return services
}

describe('Enhanced Search', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
  })
  afterEach(() => {
    vi.useRealTimers()
  })

  it('skips search.hot and search.history by default when showSearchDiscovery is false, and loads when enabled', async () => {
    const services = await setup()
    const hotSpy = vi.spyOn(services.searchMeta, 'hot')
    const histSpy = vi.spyOn(services.searchMeta, 'history')
    const addHistorySpy = vi.spyOn(services.searchMeta, 'addHistory')
    const suggestSpy = vi.spyOn(services.searchMeta, 'suggest')
    const page = useSearchPage(services, vi.fn())

    // Default OFF: zero upstream discovery requests!
    await page.actions.loadMeta()
    expect(hotSpy).not.toHaveBeenCalled()
    expect(histSpy).not.toHaveBeenCalled()

    // Opt-in ON: loads hot search & history
    useSettingsStore().setSwitch('showSearchDiscovery', true)
    await page.actions.loadMeta()
    expect(hotSpy).toHaveBeenCalledTimes(1)
    expect(page.vm.value.hotSearch.length).toBeGreaterThan(0)
    expect(page.vm.value.searchHistory.length).toBeGreaterThan(0)

    vi.useFakeTimers()
    page.actions.setQuery('林俊杰')
    expect(suggestSpy).not.toHaveBeenCalled()
    await vi.advanceTimersByTimeAsync(200)
    expect(suggestSpy).toHaveBeenCalledWith('林俊杰')
    expect(page.vm.value.suggestOpen).toBe(true)
    expect(page.vm.value.suggestions.length).toBeGreaterThan(0)

    page.actions.moveSuggestion(1)
    expect(page.vm.value.activeSuggestionIndex).toBe(0)
    const firstSuggestion = page.vm.value.suggestions[0]!
    vi.useRealTimers()

    await page.actions.submitForm()
    expect(page.vm.value.suggestOpen).toBe(false)
    expect(page.vm.value.query).toBe(firstSuggestion)
    expect(addHistorySpy).toHaveBeenCalledWith(firstSuggestion)
    expect(page.vm.value.searchHistory[0]).toBe(firstSuggestion)

    await page.actions.removeHistory(firstSuggestion)
    expect(page.vm.value.searchHistory).not.toContain(firstSuggestion)

    await page.actions.clearHistory()
    expect(page.vm.value.searchHistory).toEqual([])
  })

  it('renders pure centered search bar by default when idle, and reveals discovery when showSearchDiscovery is true', async () => {
    const pinia = createPinia()
    const baseModel = {
      query: '',
      activeTab: 'video' as const,
      order: 'totalrank' as const,
      duration: 0 as const,
      tid: 0 as const,
      pubtimeRange: 'all' as const,
      hasActiveFilters: false,
      showSearchDiscovery: false,
      status: 'idle' as const,
      videos: [],
      totalLabel: '',
      hasMore: false,
      errorCode: null,
      canRetry: false,
      bangumiStatus: 'idle' as const,
      bangumiItems: [],
      bangumiTotalLabel: '',
      bangumiHasMore: false,
      bangumiErrorCode: null,
      bangumiCanRetry: false,
      ftStatus: 'idle' as const,
      ftItems: [],
      ftTotalLabel: '',
      ftHasMore: false,
      ftErrorCode: null,
      ftCanRetry: false,
      liveStatus: 'idle' as const,
      liveItems: [],
      liveTotalLabel: '',
      liveHasMore: false,
      liveErrorCode: null,
      liveCanRetry: false,
      userOrder: 'default' as const,
      userType: 0 as const,
      hasActiveUserFilters: false,
      userStatus: 'idle' as const,
      users: [],
      userTotalLabel: '',
      userHasMore: false,
      userErrorCode: null,
      userCanRetry: false,
      followPendingMid: '',
      followError: '',
      followRequiresLogin: false,
      searchHistory: ['夜曲', '晴天'],
      hotSearch: [{ keyword: '周杰伦现场', showName: '周杰伦演唱会现场', iconId: null, position: 1 }],
      suggestions: ['周杰伦 现场版', '周杰伦 Live'],
      suggestOpen: false,
      activeSuggestionIndex: 0,
    }

    const wrapper = mount(SearchPageView, {
      global: { plugins: [pinia] },
      props: { model: baseModel },
    })

    // Default serene Frame 02: zero tabs, zero history, zero hot search
    expect(wrapper.find('[role="tab"]').exists()).toBe(false)
    expect(wrapper.find('[data-testid="search-idle"]').exists()).toBe(false)
    expect(wrapper.text()).not.toContain('搜索历史')
    expect(wrapper.text()).not.toContain('热门搜索')

    // Opt-in discovery + active typing
    await wrapper.setProps({
      model: { ...baseModel, query: '周杰伦', showSearchDiscovery: true, suggestOpen: true },
    })
    expect(wrapper.findAll('[role="tab"]').map((t) => t.text())).toEqual(['视频', '番剧', '影视', '直播', 'UP 主'])
    expect(wrapper.find('[data-testid="search-idle"]').exists()).toBe(true)
    expect(wrapper.text()).toContain('搜索历史')
    expect(wrapper.text()).toContain('夜曲')
    expect(wrapper.text()).toContain('热门搜索')
    expect(wrapper.text()).toContain('周杰伦演唱会现场')
    expect(wrapper.find('[role="listbox"]').text()).toContain('周杰伦 现场版')

    await wrapper.get('.chip-main').trigger('click')
    expect(wrapper.emitted('selectKeyword')?.[0]).toEqual(['夜曲'])
  })

  it('guards against stale out-of-order responses during rapid filter switches and supports resetFilters', async () => {
    const services = await setup()
    const page = useSearchPage(services, vi.fn())
    page.actions.setQuery('现场')
    await page.actions.search()

    let resolveClick!: (value: SearchResultModel) => void
    let resolvePubdate!: (value: SearchResultModel) => void
    const searchSpy = vi.spyOn(services.catalog, 'search')
      .mockImplementationOnce(() => new Promise((resolve) => { resolveClick = resolve }))
      .mockImplementationOnce(() => new Promise((resolve) => { resolvePubdate = resolve }))

    const req1 = page.actions.setOrder('click')
    const req2 = page.actions.setOrder('pubdate')
    expect(page.vm.value.order).toBe('pubdate')
    expect(page.vm.value.hasActiveFilters).toBe(true)

    resolvePubdate({
      videos: [{ videoId: 'v-latest', bvid: 'BVNEW', title: '最新发布现场', authorName: 'UP', durationMs: 180_000, plays: 500, coverId: 'c', tone: 'blue' }],
      nextCursor: '',
      total: 1,
    })
    await req2
    expect(page.vm.value.videos[0]!.videoId).toBe('v-latest')

    resolveClick({
      videos: [{ videoId: 'v-stale', bvid: 'BVOLD', title: '过期的最多播放', authorName: 'UP', durationMs: 180_000, plays: 99999, coverId: 'c', tone: 'pink' }],
      nextCursor: '',
      total: 1,
    })
    await req1
    expect(page.vm.value.videos[0]!.videoId).toBe('v-latest')

    await page.actions.setDuration(2)
    expect(searchSpy).toHaveBeenLastCalledWith(expect.objectContaining({ keyword: '现场', order: 'pubdate', duration: 2 }))
    expect(page.vm.value.hasActiveFilters).toBe(true)

    await page.actions.resetFilters()
    expect(page.vm.value.order).toBe('totalrank')
    expect(page.vm.value.duration).toBe(0)
    expect(page.vm.value.hasActiveFilters).toBe(false)
  })

  it('searches UP users, paginates, toggles follow optimistically with rollback, and stops click propagation on follow button', async () => {
    const services = await setup()
    const visited: string[] = []
    const page = useSearchPage(services, (path) => visited.push(path))
    page.actions.setQuery('现场')

    await page.actions.setActiveTab('user')
    expect(page.vm.value.activeTab).toBe('user')
    expect(page.vm.value.userStatus).toBe('ready')
    expect(page.vm.value.users.length).toBeGreaterThan(0)

    const target = page.vm.value.users[0]!
    expect(target.isFollowing).toBe(false)

    await page.actions.toggleFollowUser(target.mid)
    expect(page.vm.value.users[0]!.isFollowing).toBe(true)

    vi.spyOn(services.catalog, 'interact').mockRejectedValueOnce(new AppError('AUTH_REQUIRED', false))
    await page.actions.toggleFollowUser(target.mid)
    expect(page.vm.value.users[0]!.isFollowing).toBe(true)
    expect(page.vm.value.followRequiresLogin).toBe(true)
    expect(page.vm.value.followError).toContain('请先登录')

    const card = mount(SearchUserCard, {
      props: { user: page.vm.value.users[0]! },
    })
    await card.get('.follow-btn').trigger('click')
    expect(card.emitted('toggleFollow')).toEqual([[target.mid]])
    expect(card.emitted('openSpace')).toBeUndefined()

    await card.get('[data-testid="search-user-card"]').trigger('click')
    expect(card.emitted('openSpace')).toEqual([[target.mid]])
    card.unmount()

    page.actions.openSpace(target.mid)
    expect(visited).toEqual([`/space/${target.mid}`])

    page.actions.setQuery('周杰伦')
    await page.actions.search()
    const firstCount = page.vm.value.users.length
    expect(page.vm.value.userHasMore).toBe(true)
    await page.actions.loadMore()
    expect(page.vm.value.users.length).toBeGreaterThan(firstCount)
  })

  it('shows hairline quick-jump row for pasted Bilibili URLs and jumps with ?p=&t= on submit', async () => {
    const services = await setup()
    const visited: string[] = []
    const searchSpy = vi.spyOn(services.catalog, 'search')
    const page = useSearchPage(services, (path) => visited.push(path))

    page.actions.setQuery('https://www.bilibili.com/video/BV1xx411c7mD?p=2&t=1m23s')
    expect(page.vm.value.quickJump).toMatchObject({
      videoId: 'BV1xx411c7mD',
      partNumber: 2,
      startSeconds: 83,
      isUrl: true,
    })

    const wrapper = mount(SearchPageView, {
      props: { model: page.vm.value },
    })
    const jumpRow = wrapper.find('[data-testid="search-quick-jump"]')
    expect(jumpRow.exists()).toBe(true)
    expect(jumpRow.text()).toContain('打开视频 BV1xx411c7mD（P2 · 跳至 01:23）')
    await jumpRow.trigger('click')
    expect(wrapper.emitted('openQuickJump')).toHaveLength(1)
    wrapper.unmount()

    await page.actions.submitForm()
    expect(searchSpy).not.toHaveBeenCalled()
    expect(visited).toEqual(['/video/BV1xx411c7mD?p=2&t=83'])
  })

  it('suppresses .suggest-panel whenever quickJump (ep/ss/BV) or live URL matches so the quick-jump row is never occluded (S15-SQ2-01)', async () => {
    const services = await setup()
    const page = useSearchPage(services, vi.fn())
    page.actions.setQuery('ep216794')
    expect(page.vm.value.quickJump).toMatchObject({ videoId: 'ep216794' })

    const withSuggestions = {
      ...page.vm.value,
      suggestOpen: true,
      suggestions: ['ep216794 推荐词', 'ep216794 番剧'],
    }
    const epWrapper = mount(SearchPageView, { props: { model: withSuggestions } })
    expect(epWrapper.find('[data-testid="search-quick-jump"]').exists()).toBe(true)
    expect(epWrapper.find('#search-suggest-list').exists()).toBe(false)
    expect(epWrapper.get('input[aria-label="搜索关键词"]').attributes('aria-expanded')).toBe('false')
    epWrapper.unmount()

    // Live room URL also suppresses suggest-panel
    const liveWrapper = mount(SearchPageView, {
      props: {
        model: {
          ...page.vm.value,
          query: 'https://live.bilibili.com/7777',
          quickJump: null,
          suggestOpen: true,
          suggestions: ['live 7777'],
        },
      },
    })
    expect(liveWrapper.find('#search-suggest-list').exists()).toBe(false)
    liveWrapper.unmount()

    // Normal keyword still shows suggest-panel normally
    const normalWrapper = mount(SearchPageView, {
      props: {
        model: {
          ...page.vm.value,
          query: '林俊杰',
          quickJump: null,
          suggestOpen: true,
          suggestions: ['林俊杰 现场'],
        },
      },
    })
    expect(normalWrapper.find('#search-suggest-list').exists()).toBe(true)
    normalWrapper.unmount()
  })
})
