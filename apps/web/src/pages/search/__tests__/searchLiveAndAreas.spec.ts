import { nextTick } from 'vue'
import { mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { createMemoryHistory, createRouter } from 'vue-router'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { MockNativeTransport } from '@test/MockNativeTransport'
import { mockWebPipeline } from '@test/mockWebPipeline'
import { useAppBootstrap } from '@/app/bootstrap/useAppBootstrap'
import { buildCommandItems } from '@/components/command/commandRegistry'
import LivePageView from '@/pages/live/components/LivePageView.vue'
import { useLivePage } from '@/pages/live/hooks/useLivePage'
import SearchLiveCard from '@/pages/search/components/SearchLiveCard.vue'
import SearchPageView from '@/pages/search/components/SearchPageView.vue'
import { useSearchPage } from '@/pages/search/hooks/useSearchPage'
import SearchPage from '@/pages/search/index.vue'
import { NativeServices } from '@/services/NativeServices'
import { SERVICES_KEY } from '@/services/context'
import { useBlocklistStore } from '@/stores/blocklist'
import type { SearchLiveRoomItem } from '@/types/app'

async function setup() {
  const transport = new MockNativeTransport({ jobTickMs: 1 })
  const services = new NativeServices(transport, mockWebPipeline)
  await useAppBootstrap(services).start()
  return { transport, services }
}

function makeLiveRoom(overrides: Partial<SearchLiveRoomItem> = {}): SearchLiveRoomItem {
  return {
    roomId: overrides.roomId ?? 25_009_001,
    uid: overrides.uid ?? '10004',
    title: overrides.title ?? '虚拟歌姬深夜歌回 · 原创翻唱',
    uname: overrides.uname ?? '原声吉他社',
    avatarUrl: overrides.avatarUrl ?? 'mock-avatar-1',
    coverUrl: overrides.coverUrl ?? 'mock-cover-5',
    online: overrides.online ?? 24_300,
    cateName: overrides.cateName ?? '虚拟Singer',
    liveStatus: overrides.liveStatus ?? 1,
  }
}

describe('Sprint 17 Pillar 2 — Search 5-Tab Live (live_room), SearchLiveCard, Ctrl+K & Live Plaza Official Areas', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
  })

  afterEach(() => {
    vi.restoreAllMocks()
  })

  it('supports 5 search tabs with lazy live search, ?tab=live query routing, stale guard, pagination dedupe, and blocklist filtering', async () => {
    const { services } = await setup()
    const searchLiveSpy = vi.spyOn(services.catalog, 'searchLive')

    const router = createRouter({
      history: createMemoryHistory(),
      routes: [
        { path: '/search', component: SearchPage },
        { path: '/live/:roomId', component: { template: '<div />' } },
        { path: '/space/:mid', component: { template: '<div />' } },
      ],
    })
    await router.push('/search?q=%E8%99%9A%E6%8B%9F&tab=live')
    await router.isReady()

    const wrapper = mount(SearchPage, {
      global: {
        plugins: [router],
        provide: { [SERVICES_KEY as symbol]: services },
      },
    })
    try {
      await vi.waitFor(() => {
        expect(searchLiveSpy).toHaveBeenCalledWith({ keyword: '虚拟', page: 1 })
        expect(wrapper.findAll('[data-testid="search-live-card"]').length).toBeGreaterThan(0)
      })
      const tabs = wrapper.findAll('[role="tab"]').map((el) => el.text())
      expect(tabs).toEqual(['视频', '番剧', '影视', '直播', 'UP 主'])
      expect(wrapper.find('[data-testid="search-live-results"]').exists()).toBe(true)

      // Click card navigates to /live/:roomId
      await wrapper.get('[data-testid="search-live-card"]').trigger('click')
      await vi.waitFor(() => {
        expect(router.currentRoute.value.path).toMatch(/^\/live\/\d+$/)
      })
    } finally {
      wrapper.unmount()
    }

    // Hook-level stale response guard + page 2 append dedupe + blocklist filtering
    const navigated: string[] = []
    const page = useSearchPage(services, (path) => navigated.push(path))
    page.actions.clearQuery()
    expect(page.vm.value.liveStatus).toBe('idle')
    expect(page.vm.value.liveItems).toEqual([])

    let resolveSlow!: (v: { items: SearchLiveRoomItem[]; page: number; total: number; hasMore: boolean }) => void
    const slowPromise = new Promise<{ items: SearchLiveRoomItem[]; page: number; total: number; hasMore: boolean }>((r) => {
      resolveSlow = r
    })
    searchLiveSpy.mockReset()
    searchLiveSpy
      .mockReturnValueOnce(slowPromise)
      .mockResolvedValueOnce({
        items: [makeLiveRoom({ roomId: 9001, uid: 'u-1', title: '新词直播间 A' })],
        page: 1,
        total: 2,
        hasMore: true,
      })
      .mockResolvedValueOnce({
        items: [
          makeLiveRoom({ roomId: 9001, uid: 'u-1', title: '新词直播间 A' }), // duplicate
          makeLiveRoom({ roomId: 9002, uid: 'u-blocked', title: '屏蔽主播直播间' }),
          makeLiveRoom({ roomId: 9003, uid: 'u-3', title: '新词直播间 B', liveStatus: 0, online: 0 }),
        ],
        page: 2,
        total: 3,
        hasMore: false,
      })

    await page.actions.setActiveTab('live')
    const req1 = page.actions.selectKeyword('旧词')
    const req2 = page.actions.selectKeyword('新词')
    await req2
    resolveSlow({
      items: [makeLiveRoom({ roomId: 8888, title: '过期旧词直播间' })],
      page: 1,
      total: 1,
      hasMore: false,
    })
    await req1

    // Out-of-order stale response must be discarded
    expect(page.vm.value.liveItems.map((r) => r.roomId)).toEqual([9001])
    expect(page.vm.value.liveHasMore).toBe(true)

    // Block u-blocked and load page 2
    const blocklist = useBlocklistStore()
    blocklist.replace({
      ups: [{ mid: 'u-blocked', name: 'Blocked UP', createdAt: Date.now() }],
      keywords: [],
    })
    await page.actions.loadMore()
    expect(page.vm.value.liveHasMore).toBe(false)
    expect(page.vm.value.liveItems.map((r) => r.roomId)).toEqual([9001, 9003])

    // Navigation helpers
    page.actions.openLiveRoom(9001)
    page.actions.openSpace('u-1')
    expect(navigated).toEqual(['/live/9001', '/space/u-1'])
  })

  it('renders SearchLiveCard safely with zero v-html, pure 16:9 cover, live/offline dots, and independent anchor link', async () => {
    const liveCard = mount(SearchLiveCard, {
      props: {
        room: {
          roomId: 25_009_001,
          uid: '10004',
          title: '<em>虚拟歌姬</em>深夜歌回',
          uname: '原声吉他社',
          avatarUrl: 'mock-avatar-1',
          coverUrl: 'mock-cover-5',
          onlineLabel: '2.4万人气',
          cateName: '虚拟Singer',
          liveStatus: 1,
        },
      },
    })
    try {
      // Zero v-html injection: raw <em> stays plain text
      expect(liveCard.find('.live-title em').exists()).toBe(false)
      expect(liveCard.get('.live-title').text()).toBe('<em>虚拟歌姬</em>深夜歌回')
      // Pure cover: zero text stamped inside .live-search-cover
      expect(liveCard.get('.live-search-cover').text()).toBe('')
      expect(liveCard.find('.live-status-dot.is-live').exists()).toBe(true)
      expect(liveCard.get('[data-testid="search-live-meta"]').text()).toContain('直播中')
      expect(liveCard.get('[data-testid="search-live-meta"]').text()).toContain('2.4万人气')
      expect(liveCard.get('[data-testid="search-live-meta"]').text()).toContain('虚拟Singer')

      // Anchor click emits openSpace without triggering room open
      await liveCard.get('[data-testid="search-live-anchor"]').trigger('click')
      expect(liveCard.emitted('openSpace')).toEqual([['10004']])
      expect(liveCard.emitted('open')).toBeUndefined()

      // Card click emits open(roomId)
      await liveCard.trigger('click')
      expect(liveCard.emitted('open')).toEqual([[25_009_001]])
    } finally {
      liveCard.unmount()
    }

    const offlineCard = mount(SearchLiveCard, {
      props: {
        room: {
          roomId: 25_009_002,
          uid: '10005',
          title: '英雄联盟 S 赛复盘直播间',
          uname: '黑胶唱片馆',
          avatarUrl: '',
          coverUrl: 'mock-cover-6',
          onlineLabel: '0人气',
          cateName: '英雄联盟',
          liveStatus: 0,
        },
      },
    })
    try {
      expect(offlineCard.find('.live-status-dot.is-live').exists()).toBe(false)
      expect(offlineCard.get('[data-testid="search-live-meta"]').text()).toContain('未开播')
      expect(offlineCard.get('[data-testid="search-live-meta"]').text()).not.toContain('0人气')
      expect(offlineCard.get('[data-testid="search-live-meta"]').text()).toContain('英雄联盟')
    } finally {
      offlineCard.unmount()
    }
  })

  it('wires Ctrl+K commandRegistry search:live shortcut routing to /search?q=...&tab=live', () => {
    const navigated: unknown[] = []
    const items = buildCommandItems({
      query: '英雄联盟',
      currentPath: '/home',
      hasSession: false,
      playing: false,
      canNext: false,
      audioFocusMode: false,
      showDanmaku: false,
      showSubtitles: false,
      danmakuEnabled: false,
      subtitleEnabled: false,
      sleepTimerMode: 'off',
      sleepTimerFormatted: '',
      themeMode: 'light',
      navigate: (to) => navigated.push(to),
      setThemeMode: vi.fn(),
      togglePlayback: vi.fn(),
      playNext: vi.fn(),
      toggleAudioFocus: vi.fn(),
      toggleDanmaku: vi.fn(),
      toggleSubtitles: vi.fn(),
      selectSleepTimer: vi.fn(),
      openPlugins: vi.fn(),
      openShortcuts: vi.fn(),
    })

    const liveCmd = items.find((item) => item.id === 'search:live')
    expect(liveCmd).toBeDefined()
    expect(liveCmd!.title).toBe('搜索直播：「英雄联盟」')
    expect(liveCmd!.icon).toBe('tv')
    liveCmd!.run()
    expect(navigated).toEqual([{ path: '/search', query: { q: '英雄联盟', tab: 'live' } }])
  })

  it('renders official Live Plaza parent areas only on popular tab (0 DOM on followed), reuses per-area cache, prevents rapid-switch race, and degrades gracefully on area error', async () => {
    const { services } = await setup()
    const areasSpy = vi.spyOn(services.live, 'areas')
    const popularSpy = vi.spyOn(services.live, 'popular')

    const page = useLivePage(services, vi.fn())
    await page.actions.ensureLoaded()

    // 1. Followed tab: 0 DOM for area rail!
    expect(page.vm.value.activeTab).toBe('followed')
    const wrapper = mount(LivePageView, {
      props: { model: page.vm.value },
    })
    try {
      expect(wrapper.find('[data-testid="live-area-rail"]').exists()).toBe(false)

      // 2. Switch to popular tab -> concurrently loads areas + parentAreaId: 0
      await page.actions.selectTab('popular')
      await wrapper.setProps({ model: page.vm.value })
      expect(areasSpy).toHaveBeenCalledTimes(1)
      expect(popularSpy).toHaveBeenCalledWith({ page: 1, parentAreaId: 0 })

      const rail = wrapper.get('[data-testid="live-area-rail"]')
      expect(rail.attributes('data-no-pull-refresh')).toBe('true')
      const pills = wrapper.findAll('[data-testid="live-area-pill"]')
      expect(pills[0]!.text()).toBe('全部')
      expect(pills.some((p) => p.text() === '虚拟主播')).toBe(true)

      // 3. Select area 9 (虚拟主播) -> calls live.popular({ page: 1, parentAreaId: 9 })
      await page.actions.selectArea(9)
      await wrapper.setProps({ model: page.vm.value })
      expect(popularSpy).toHaveBeenCalledWith({ page: 1, parentAreaId: 9 })
      expect(page.vm.value.activeAreaId).toBe(9)
      expect(page.vm.value.rooms[0]!.title).toContain('虚拟歌姬')

      // 4. Switch back to area 0 (全部) -> hits cache, zero extra network call!
      const callsBeforeCacheHit = popularSpy.mock.calls.length
      await page.actions.selectArea(0)
      expect(popularSpy).toHaveBeenCalledTimes(callsBeforeCacheHit)
      expect(page.vm.value.activeAreaId).toBe(0)

      // 5. Rapid switch race protection (area 2 slow vs area 5 fast)
      let resolveArea2!: (v: { items: any[]; page: number; hasMore: boolean }) => void
      const area2Promise = new Promise<{ items: any[]; page: number; hasMore: boolean }>((r) => {
        resolveArea2 = r
      })
      popularSpy.mockReturnValueOnce(area2Promise)
      const pArea2 = page.actions.selectArea(2)
      const pArea5 = page.actions.selectArea(5)
      await pArea5
      resolveArea2({
        items: [{
          roomId: 999999,
          uid: 'stale',
          title: '过期网游房间',
          uname: 'Stale',
          avatarUrl: '',
          coverUrl: '',
          online: 100,
          areaName: '英雄联盟',
          parentAreaName: '网游',
          liveStatus: 1,
        }],
        page: 1,
        hasMore: false,
      })
      await pArea2
      expect(page.vm.value.activeAreaId).toBe(5)
      expect(page.vm.value.rooms.some((r) => r.roomId === 999999)).toBe(false)

      // 6. Per-area error shows honest error state (never leaks rooms from previous area)
      popularSpy.mockRejectedValueOnce(new Error('AREA_FAILED'))
      await page.actions.selectArea(6)
      await wrapper.setProps({ model: page.vm.value })
      expect(page.vm.value.activeAreaId).toBe(6)
      expect(page.vm.value.status).toBe('error')
      expect(page.vm.value.rooms).toEqual([])
      expect(wrapper.find('.live-error').exists()).toBe(true)

      // 7. Switching back to followed tab hides .live-area-rail (0 DOM)
      await page.actions.selectTab('followed')
      await wrapper.setProps({ model: page.vm.value })
      expect(wrapper.find('[data-testid="live-area-rail"]').exists()).toBe(false)
    } finally {
      wrapper.unmount()
    }

    // 8. Graceful degradation when services.live.areas() rejects
    const { services: degradedServices } = await setup()
    vi.spyOn(degradedServices.live, 'areas').mockRejectedValueOnce(new Error('AREAS_DOWN'))
    const degradedPage = useLivePage(degradedServices, vi.fn())
    await degradedPage.actions.selectTab('popular')
    await nextTick()
    expect(degradedPage.vm.value.areas).toEqual([])
    expect(degradedPage.vm.value.rooms.length).toBeGreaterThan(0)
  })
})
