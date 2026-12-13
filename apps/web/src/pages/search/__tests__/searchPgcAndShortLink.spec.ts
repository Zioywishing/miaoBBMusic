import { mockWebPipeline } from '@test/mockWebPipeline'
import { MockNativeTransport } from '@test/MockNativeTransport'
import { mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { nextTick } from 'vue'
import { createMemoryHistory, createRouter } from 'vue-router'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { useAppBootstrap } from '@/app/bootstrap/useAppBootstrap'
import CommandPalette from '@/components/command/CommandPalette.vue'
import { buildCommandItems, filterCommands } from '@/components/command/commandRegistry'
import SearchPageView from '@/pages/search/components/SearchPageView.vue'
import SearchPgcCard from '@/pages/search/components/SearchPgcCard.vue'
import { useSearchPage } from '@/pages/search/hooks/useSearchPage'
import { SERVICES_KEY } from '@/services/context'
import { NativeServices } from '@/services/NativeServices'
import { useCatalogStore } from '@/stores/catalog'
import { AppError, type ResolvedShortLink, type SearchPgcPage } from '@/types/app'

async function setup() {
  const services = new NativeServices(new MockNativeTransport({ jobTickMs: 1 }), mockWebPipeline)
  await useAppBootstrap(services).start()
  return services
}

async function createTestRouter() {
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: '/home', component: { template: '<div />' } },
      { path: '/search', component: { template: '<div />' } },
      { path: '/favorites', component: { template: '<div />' } },
      { path: '/video/:videoId', component: { template: '<div />' } },
      { path: '/live/:roomId', component: { template: '<div />' } },
      { path: '/space/:mid', component: { template: '<div />' } },
      { path: '/settings', component: { template: '<div />' } },
    ],
  })
  await router.push('/home')
  await router.isReady()
  return router
}

describe('Sprint 16 Pillar 1: Search 4 Tabs (番剧/影视), SearchPgcCard, b23.tv Short Link & CommandPalette', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
    if (typeof HTMLDialogElement !== 'undefined') {
      HTMLDialogElement.prototype.showModal ??= function () { this.setAttribute('open', '') }
      HTMLDialogElement.prototype.close ??= function () { this.removeAttribute('open') }
    }
  })

  it('maintains isolated bangumi and ft buckets with lazy loading, pagination dedup, and stale response guard', async () => {
    const services = await setup()
    const visited: string[] = []
    const page = useSearchPage(services, (path) => visited.push(path))
    const searchPgcSpy = vi.spyOn(services.catalog, 'searchPgc')

    // Default video search does NOT prematurely query bangumi or ft
    page.actions.setQuery('人生一串')
    await page.actions.search()
    expect(searchPgcSpy).not.toHaveBeenCalled()
    expect(page.vm.value.bangumiStatus).toBe('idle')
    expect(page.vm.value.ftStatus).toBe('idle')

    // Switching to 影视 (ft) lazily fetches media_ft ONLY
    await page.actions.setActiveTab('ft')
    expect(searchPgcSpy).toHaveBeenCalledWith({ keyword: '人生一串', searchType: 'media_ft', page: 1 })
    expect(page.vm.value.ftStatus).toBe('ready')
    expect(page.vm.value.ftItems[0]).toMatchObject({
      seasonId: 24439,
      title: '人生一串',
      score: '9.8',
      indexShow: '全6集',
      badge: '出品',
    })
    expect(page.vm.value.bangumiStatus).toBe('idle')

    // Clicking PGC card routes cleanly to /video/ss<seasonId>
    page.actions.openPgc(24439)
    expect(visited).toEqual(['/video/ss24439'])

    // Switching to 番剧 (bangumi) fetches media_bangumi independently without clobbering ft bucket
    await page.actions.setActiveTab('bangumi')
    expect(searchPgcSpy).toHaveBeenLastCalledWith({ keyword: '人生一串', searchType: 'media_bangumi', page: 1 })
    expect(page.vm.value.bangumiStatus).toBe('ready')
    expect(page.vm.value.bangumiItems.length).toBeGreaterThan(0)
    expect(page.vm.value.ftItems).toHaveLength(1)
    expect(page.vm.value.ftItems[0]!.seasonId).toBe(24439)

    // Pagination append + deduplication in bangumi bucket
    const store = useCatalogStore()
    store.completePgc(
      'bangumi',
      [
        {
          seasonId: 1001,
          mediaId: 1,
          title: '第一页番剧',
          orgTitle: '',
          coverId: 'c1',
          seasonType: 1,
          seasonTypeName: '番剧',
          areas: '日本',
          styles: ['奇幻', '冒险'],
          pubtime: 1_700_000_000,
          indexShow: '全12话',
          epCount: 12,
          score: '9.5',
          scoreUsers: 1000,
          desc: '简介',
          badge: null,
        },
      ],
      1,
      2,
      true,
      false,
    )
    searchPgcSpy.mockResolvedValueOnce({
      searchType: 'media_bangumi',
      page: 2,
      total: 2,
      hasMore: false,
      items: [
        {
          seasonId: 1001,
          mediaId: 1,
          title: '第一页番剧',
          orgTitle: '',
          coverId: 'c1',
          seasonType: 1,
          seasonTypeName: '番剧',
          areas: '日本',
          styles: ['奇幻'],
          pubtime: 1_700_000_000,
          indexShow: '全12话',
          epCount: 12,
          score: '9.5',
          scoreUsers: 1000,
          desc: '简介',
          badge: null,
        },
        {
          seasonId: 1002,
          mediaId: 2,
          title: '第二页番剧',
          orgTitle: '',
          coverId: 'c2',
          seasonType: 4,
          seasonTypeName: '国创',
          areas: '中国大陆',
          styles: ['玄幻'],
          pubtime: 1_710_000_000,
          indexShow: '更新至第24话',
          epCount: 24,
          score: null,
          scoreUsers: 0,
          desc: '第二页简介',
          badge: '独播',
        },
      ],
    })
    await page.actions.loadMore()
    expect(page.vm.value.bangumiItems.map((i) => i.seasonId)).toEqual([1001, 1002])
    expect(page.vm.value.bangumiHasMore).toBe(false)

    // Stale out-of-order response guard on bangumi tab
    let resolveSlow!: (v: SearchPgcPage) => void
    searchPgcSpy
      .mockImplementationOnce(() => new Promise((r) => { resolveSlow = r }))
      .mockResolvedValueOnce({
        searchType: 'media_bangumi',
        page: 1,
        total: 1,
        hasMore: false,
        items: [
          {
            seasonId: 3001,
            mediaId: 3,
            title: '最新番剧',
            orgTitle: '',
            coverId: 'c3',
            seasonType: 1,
            seasonTypeName: '番剧',
            areas: '日本',
            styles: [],
            pubtime: 0,
            indexShow: '全12话',
            epCount: 12,
            score: '9.6',
            scoreUsers: 500,
            desc: '',
            badge: null,
          },
        ],
      })

    const reqSlow = page.actions.selectKeyword('旧词')
    const reqFast = page.actions.selectKeyword('新词')
    await reqFast
    expect(page.vm.value.bangumiItems[0]!.seasonId).toBe(3001)

    resolveSlow({
      searchType: 'media_bangumi',
      page: 1,
      total: 1,
      hasMore: false,
      items: [
        {
          seasonId: 9999,
          mediaId: 9,
          title: '过期结果',
          orgTitle: '',
          coverId: 'c9',
          seasonType: 1,
          seasonTypeName: '番剧',
          areas: '日本',
          styles: [],
          pubtime: 0,
          indexShow: '全1话',
          epCount: 1,
          score: null,
          scoreUsers: 0,
          desc: '',
          badge: null,
        },
      ],
    })
    await reqSlow
    expect(page.vm.value.bangumiItems[0]!.seasonId).toBe(3001)

    // clearQuery resets all 4 tabs cleanly
    page.actions.clearQuery()
    expect(page.vm.value.bangumiStatus).toBe('idle')
    expect(page.vm.value.ftStatus).toBe('idle')
    expect(page.vm.value.bangumiItems).toEqual([])
    expect(page.vm.value.ftItems).toEqual([])
  })

  it('renders SearchPgcCard with pure text (zero v-html), zero cover overlays, monochrome score, and 4 search tabs', async () => {
    const card = mount(SearchPgcCard, {
      props: {
        item: {
          seasonId: 24439,
          title: '<em>人生一串</em>',
          coverUrl: 'https://example.com/poster.jpg',
          metaLine: '纪录片 · 2018 · 中国大陆 · 美食/社会',
          indexShow: '全6集',
          score: '9.8',
          desc: '市井烟火气，最抚凡人心。',
          badge: '出品',
        },
      },
    })

    // Strict zero v-html: raw HTML tag stays literal text, never injected as <em>
    expect(card.find('.pgc-title em').exists()).toBe(false)
    expect(card.get('.pgc-title').text()).toBe('<em>人生一串</em>')
    // Pure photography poster: zero text overlays inside .pgc-poster
    expect(card.get('.pgc-poster').text()).toBe('')
    expect(card.get('[data-testid="pgc-card-score"]').text()).toBe('9.8分')
    expect(card.get('.pgc-badge').text()).toBe('出品')

    await card.trigger('click')
    expect(card.emitted('open')).toEqual([[24439]])
    card.unmount()

    // SearchPageView renders all 4 tabs: 视频 | 番剧 | 影视 | UP 主
    const services = await setup()
    const page = useSearchPage(services, vi.fn())
    page.actions.setQuery('人生一串')
    await page.actions.setActiveTab('ft')

    const view = mount(SearchPageView, { props: { model: page.vm.value } })
    const tabs = view.findAll('[role="tab"]').map((t) => t.text())
    expect(tabs).toEqual(['视频', '番剧', '影视', '直播', 'UP 主'])
    expect(view.find('[data-testid="search-pgc-ft"]').exists()).toBe(true)
    expect(view.findAll('[data-testid="search-pgc-card"]')).toHaveLength(1)
    view.unmount()
  })

  it('resolves b23.tv short links in SearchPageView with suggest suppression, loading anti-replay, and honest error states', async () => {
    const services = await setup()
    const visited: string[] = []
    const page = useSearchPage(services, (path) => visited.push(path))

    page.actions.setQuery('【人生一串】 https://b23.tv/ep216794')
    expect(page.vm.value.shortLink).toMatchObject({
      url: 'https://b23.tv/ep216794',
      displayHostPath: 'b23.tv/ep216794',
    })

    // Suggest panel MUST be suppressed even if suggestions are populated
    const view = mount(SearchPageView, {
      props: {
        model: {
          ...page.vm.value,
          suggestOpen: true,
          suggestions: ['b23.tv 推荐词'],
        },
      },
    })
    expect(view.find('[data-testid="search-short-link-jump"]').exists()).toBe(true)
    expect(view.find('#search-suggest-list').exists()).toBe(false)
    view.unmount()

    // In-flight resolving state disables button & prevents duplicate RPC calls
    let finishResolve!: (v: ResolvedShortLink) => void
    const resolveSpy = vi.spyOn(services.link, 'resolveShort').mockImplementationOnce(
      () => new Promise((r) => { finishResolve = r }),
    )
    const p1 = page.actions.submitForm()
    const p2 = page.actions.resolveShortLink()
    expect(page.vm.value.shortLinkResolving).toBe(true)
    expect(resolveSpy).toHaveBeenCalledTimes(1)

    const loadingView = mount(SearchPageView, { props: { model: page.vm.value } })
    const btn = loadingView.get('[data-testid="search-short-link-jump"]')
    expect(btn.attributes('disabled')).toBeDefined()
    expect(btn.text()).toContain('正在解析 B 站短链')
    loadingView.unmount()

    finishResolve({
      resolvedUrl: 'https://www.bilibili.com/bangumi/play/ep216794?t=83',
      targetKind: 'pgc',
      epId: 216794,
      startSeconds: 83,
    })
    await Promise.all([p1, p2])
    expect(page.vm.value.shortLinkResolving).toBe(false)
    expect(visited).toEqual(['/video/ep216794?t=83'])

    // Unsupported short link (e.g. cheese) -> honest error WITHOUT retry button
    resolveSpy.mockRestore()
    page.actions.setQuery('https://b23.tv/cheese123')
    await page.actions.resolveShortLink()
    expect(page.vm.value.shortLinkError).toBe('该短链指向暂不支持的 B 站页面')
    expect(page.vm.value.shortLinkCanRetry).toBe(false)
    const unsupView = mount(SearchPageView, { props: { model: page.vm.value } })
    expect(unsupView.get('[data-testid="search-short-link-error"]').text()).toContain('暂不支持的 B 站页面')
    expect(unsupView.find('[data-testid="search-short-link-retry"]').exists()).toBe(false)
    unsupView.unmount()

    // Transient network error -> honest error WITH retry button
    vi.spyOn(services.link, 'resolveShort').mockRejectedValueOnce(new AppError('NETWORK_ERROR', true))
    page.actions.setQuery('https://b23.tv/ss24439')
    await page.actions.resolveShortLink()
    expect(page.vm.value.shortLinkError).toBe('短链已失效或解析超时')
    expect(page.vm.value.shortLinkCanRetry).toBe(true)
    const retryView = mount(SearchPageView, { props: { model: page.vm.value } })
    expect(retryView.find('[data-testid="search-short-link-retry"]').exists()).toBe(true)
    retryView.unmount()
  })

  it('wires 前往追番追剧 and async b23.tv short-link resolution with inline error in CommandPalette', async () => {
    // 1. Registry command 前往追番追剧 routes to /favorites?tab=pgc-follow
    const navigated: Array<string | { path: string; query?: Record<string, string> }> = []
    const followItems = filterCommands(
      buildCommandItems({
        query: '追番',
        currentPath: '/home',
        themeMode: 'light',
        hasSession: false,
        playing: false,
        canNext: false,
        audioFocusMode: false,
        danmakuEnabled: false,
        subtitleEnabled: false,
        sleepTimerMode: 'off',
        sleepTimerFormatted: '',
        navigate: (to) => navigated.push(to),
        setThemeMode: vi.fn(),
        togglePlayback: vi.fn(),
        playNext: vi.fn(),
        toggleAudioFocus: vi.fn(),
        toggleDanmaku: vi.fn(),
        toggleSubtitles: vi.fn(),
        selectSleepTimer: vi.fn(),
        openPlugins: vi.fn(),
      }),
      '追番',
    )
    expect(followItems[0]!.id).toBe('nav:pgc-follow')
    followItems[0]!.run()
    expect(navigated[0]).toEqual({ path: '/favorites', query: { tab: 'pgc-follow' } })

    // 2. CommandPalette async b23.tv resolution keeps palette open during loading, shows error on unsupported, and jumps on success
    const pinia = createPinia()
    setActivePinia(pinia)
    const services = await setup()
    const router = await createTestRouter()

    const wrapper = mount(CommandPalette, {
      attachTo: document.body,
      global: {
        plugins: [pinia, router],
        provide: { [SERVICES_KEY as symbol]: services },
      },
    })

    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'k', ctrlKey: true, cancelable: true }))
    await nextTick()

    const input = wrapper.get('input[aria-label="快捷命令搜索"]')
    await input.setValue('https://b23.tv/cheese99')
    await nextTick()

    // First row is short-link jump; Enter keeps palette open and surfaces inline error for unsupported link
    expect(wrapper.findAll('.command-row')[0]!.text()).toContain('解析并打开 B 站短链 b23.tv/cheese99')
    await input.trigger('keydown', { key: 'Enter' })
    await vi.waitFor(() => expect(wrapper.find('[data-testid="command-short-link-error"]').exists()).toBe(true))
    expect(wrapper.get('[data-testid="command-short-link-error"]').text()).toContain('暂不支持的 B 站页面')
    expect(wrapper.find('[data-testid="command-palette"]').exists()).toBe(true)

    // Changing query clears error; pasting valid b23.tv/ep216794 resolves, closes palette, and navigates!
    await input.setValue('分享给你 https://b23.tv/ep216794')
    await nextTick()
    expect(wrapper.find('[data-testid="command-short-link-error"]').exists()).toBe(false)

    await input.trigger('keydown', { key: 'Enter' })
    await vi.waitFor(() => expect(router.currentRoute.value.fullPath).toBe('/video/ep216794?t=83'))
    expect(wrapper.find('[data-testid="command-palette"]').exists()).toBe(false)

    wrapper.unmount()
  })
})
