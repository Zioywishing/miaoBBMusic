import { mockWebPipeline } from '@test/mockWebPipeline'
import { MockNativeTransport } from '@test/MockNativeTransport'
import { mount } from '@vue/test-utils'
import { defineComponent, h } from 'vue'
import { createPinia, setActivePinia } from 'pinia'
import { createMemoryHistory, createRouter } from 'vue-router'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { useAppBootstrap } from '@/app/bootstrap/useAppBootstrap'
import VideoTile from '@/components/media/VideoTile.vue'
import HomePageView from '@/pages/home/components/HomePageView.vue'
import { useHomePage } from '@/pages/home/hooks/useHomePage'
import { NativeServices } from '@/services/NativeServices'
import { useQueueStore } from '@/stores/queue'
import { useSettingsStore } from '@/stores/settings'

async function setup() {
  const services = new NativeServices(new MockNativeTransport({ jobTickMs: 1 }), mockWebPipeline)
  await useAppBootstrap(services).start()
  return services
}

describe('HomePage', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
  })

  it('loads default rcmd feed, switches categories when enabled, refreshes with freshIdx, and paginates', async () => {
    const services = await setup()
    const spy = vi.spyOn(services.feed, 'recommended')
    const visited: string[] = []
    const page = useHomePage(services, (path) => visited.push(path))

    await page.actions.ensureLoaded()
    expect(page.vm.value.showHomeCategories).toBe(false)
    expect(page.vm.value.activeCategory).toBe('rcmd')
    expect(page.vm.value.status).toBe('ready')
    expect(page.vm.value.videos).toHaveLength(6)
    expect(spy).toHaveBeenLastCalledWith('rcmd', 1, 1)

    // Enable categories via settings store
    useSettingsStore().setSwitch('showHomeCategories', true)
    await page.actions.selectCategory('music')
    expect(page.vm.value.activeCategory).toBe('music')
    expect(page.vm.value.videos).toHaveLength(6)
    expect(spy).toHaveBeenCalledTimes(2)

    await page.actions.selectCategory('rcmd')
    expect(spy).toHaveBeenCalledTimes(2)

    await page.actions.refresh()
    expect(spy).toHaveBeenLastCalledWith('rcmd', 1, 2)
    expect(page.vm.value.refreshing).toBe(false)

    await page.actions.loadMore()
    expect(spy).toHaveBeenLastCalledWith('rcmd', 2, 2)
    expect(page.vm.value.videos.length).toBeGreaterThan(6)

    page.actions.openVideo('video-1')
    expect(visited).toEqual(['/video/video-1'])
  })

  it('shows error state and recovers on retry', async () => {
    const services = await setup()
    vi.spyOn(services.feed, 'recommended').mockRejectedValueOnce(new Error('offline'))
    const page = useHomePage(services, vi.fn())

    await page.actions.ensureLoaded()
    expect(page.vm.value.status).toBe('error')
    expect(page.vm.value.errorMessage).toBeTruthy()

    await page.actions.retry()
    expect(page.vm.value.status).toBe('ready')
    expect(page.vm.value.videos.length).toBeGreaterThan(0)
  })

  it('hides category bar by default, permanently deletes retro buttons, and reveals tabs only when showHomeCategories is true', async () => {
    const pinia = createPinia()
    const router = createRouter({
      history: createMemoryHistory(),
      routes: [
        { path: '/home', component: { template: '<div />' } },
        { path: '/space/:mid', component: { template: '<div />' } },
      ],
    })
    await router.push('/home')
    await router.isReady()

    const baseModel = {
      activeCategory: 'rcmd' as const,
      categories: [
        { id: 'rcmd' as const, label: '推荐' },
        { id: 'music' as const, label: '音乐' },
      ],
      showHomeCategories: false,
      status: 'ready' as const,
      videos: [{
        videoId: 'video-1',
        title: '测试现场',
        authorName: '音乐现场',
        authorId: '10001',
        coverUrl: 'mock-cover-1',
        durationLabel: '04:12',
        playCountLabel: '12.3万',
        rcmdReason: '编辑精选',
      }],
      hasMore: true,
      refreshing: false,
      loadingMore: false,
      errorMessage: null,
    }

    const wrapper = mount(HomePageView, {
      global: { plugins: [pinia, router] },
      props: { model: baseModel },
    })

    // Minimalist default: zero category strip, zero 换一换, zero manual 加载更多
    expect(wrapper.findComponent(VideoTile).exists()).toBe(true)
    expect(wrapper.findAll('[role="tab"]')).toHaveLength(0)
    expect(wrapper.text()).not.toContain('换一换')
    expect(wrapper.text()).not.toContain('加载更多')
    expect(wrapper.find('.rcmd-pill').exists()).toBe(false)
    expect(wrapper.text()).toContain('音乐现场')
    expect(wrapper.text()).toContain('12.3万播放')

    // Opt-in category bar renders cleanly without retro buttons
    await wrapper.setProps({ model: { ...baseModel, showHomeCategories: true } })
    const tabs = wrapper.findAll('[role="tab"]')
    expect(tabs).toHaveLength(2)
    expect(wrapper.text()).not.toContain('换一换')
    await tabs[1]!.trigger('click')
    expect(wrapper.emitted('selectCategory')?.[0]).toEqual(['music'])

    await wrapper.get('.author-link').trigger('click')
    await vi.waitFor(() => expect(router.currentRoute.value.path).toBe('/space/10001'))
    expect(wrapper.emitted('openVideo')).toBeUndefined()
  })

  it('appends >2 loadMore items in 2-card requestIdleCallback slices, defers low-timeRemaining frames, and cancels cleanly on refresh and unmount (S5-UXO-2)', async () => {
    const services = await setup()
    const idleQueue = new Map<number, IdleRequestCallback>()
    let nextIdleId = 1
    const ricMock = vi.fn((cb: IdleRequestCallback, _opts?: IdleRequestOptions) => {
      const id = nextIdleId++
      idleQueue.set(id, cb)
      return id
    })
    const cicMock = vi.fn((id: number) => {
      idleQueue.delete(id)
    })
    vi.stubGlobal('requestIdleCallback', ricMock)
    vi.stubGlobal('cancelIdleCallback', cicMock)

    const flushIdleSlice = (remainingMs = 14, didTimeout = false) => {
      const first = idleQueue.entries().next()
      if (first.done) return false
      const [id, cb] = first.value
      idleQueue.delete(id)
      cb({ didTimeout, timeRemaining: () => remainingMs })
      return true
    }

    const makeBatch = (prefix: string, count: number) =>
      Array.from({ length: count }, (_, idx) => ({
        videoId: `${prefix}-${idx + 1}`,
        bvid: `BV1${prefix}${idx + 1}`,
        title: `${prefix} ${idx + 1}`,
        authorName: 'Band',
        authorId: '10001',
        coverId: 'mock-cover-1',
        durationMs: 180_000,
        plays: 1000 + idx,
        tone: 'neutral',
      }))

    const recSpy = vi.spyOn(services.feed, 'recommended')
      .mockResolvedValueOnce({ category: 'rcmd', items: makeBatch('p1', 6), page: 1, freshIdx: 1, hasMore: true })
      .mockResolvedValueOnce({ category: 'rcmd', items: makeBatch('p2', 6), page: 2, freshIdx: 1, hasMore: true })
      .mockResolvedValueOnce({ category: 'rcmd', items: makeBatch('p3', 6), page: 3, freshIdx: 1, hasMore: true })
      .mockResolvedValueOnce({ category: 'rcmd', items: makeBatch('ref', 6), page: 1, freshIdx: 2, hasMore: true })
      .mockResolvedValueOnce({ category: 'rcmd', items: makeBatch('p4', 6), page: 2, freshIdx: 2, hasMore: true })

    let page!: ReturnType<typeof useHomePage>
    const host = mount(defineComponent({
      setup() {
        page = useHomePage(services, vi.fn())
        return () => h('div')
      },
    }))

    try {
      await page.actions.ensureLoaded()
      expect(page.vm.value.videos).toHaveLength(6)
      const existingRefs = [...page.vm.value.videos]

      // 1. 6-item loadMore schedules requestIdleCallback({ timeout: 120 })
      const loadPromise = page.actions.loadMore()
      await vi.waitFor(() => expect(idleQueue.size).toBe(1))
      expect(ricMock).toHaveBeenCalledWith(expect.any(Function), { timeout: 120 })
      expect(page.vm.value.loadingMore).toBe(true)

      // Low timeRemaining (< 8ms) with didTimeout=false defers without appending!
      expect(flushIdleSlice(3, false)).toBe(true)
      expect(page.vm.value.videos).toHaveLength(6)
      expect(idleQueue.size).toBe(1)

      // Sufficient slack appends 2 cards and preserves existing HomeVideoView references!
      expect(flushIdleSlice(14, false)).toBe(true)
      expect(page.vm.value.videos).toHaveLength(8)
      expect(page.vm.value.loadingMore).toBe(true)
      for (let i = 0; i < existingRefs.length; i++) {
        expect(page.vm.value.videos[i]).toBe(existingRefs[i])
      }

      // didTimeout=true flushes 2 cards even if timeRemaining is 0
      expect(flushIdleSlice(0, true)).toBe(true)
      expect(page.vm.value.videos).toHaveLength(10)
      expect(page.vm.value.loadingMore).toBe(true)

      // Final 2 cards complete the batch
      expect(flushIdleSlice(12, false)).toBe(true)
      await loadPromise
      expect(page.vm.value.videos).toHaveLength(12)
      expect(page.vm.value.loadingMore).toBe(false)
      expect(page.vm.value.videos[0]).toBe(existingRefs[0])

      // 2. Pull-to-refresh mid-slice cancels pending idle callback cleanly
      const loadInterrupted = page.actions.loadMore()
      await vi.waitFor(() => expect(idleQueue.size).toBe(1))
      expect(flushIdleSlice(12, false)).toBe(true)
      expect(page.vm.value.videos).toHaveLength(14)
      expect(idleQueue.size).toBe(1)

      await page.actions.refresh()
      await loadInterrupted
      expect(cicMock).toHaveBeenCalled()
      expect(idleQueue.size).toBe(0)
      expect(page.vm.value.videos).toHaveLength(6)
      expect(page.vm.value.videos[0]!.videoId).toBe('ref-1')

      // 3. Unmount mid-slice cancels pending idle callback cleanly
      const loadBeforeUnmount = page.actions.loadMore()
      await vi.waitFor(() => expect(idleQueue.size).toBe(1))
      host.unmount()
      await loadBeforeUnmount
      expect(idleQueue.size).toBe(0)
      expect(recSpy).toHaveBeenCalledTimes(5)
    } finally {
      if (host.exists()) host.unmount()
      vi.unstubAllGlobals()
    }
  })

  it('supports /home?category=weekly chart mode even when showHomeCategories is false, renders 01-20 ranks, and plays top 20 chart tracks (UXO #4)', async () => {
    const services = await setup()
    const visited: string[] = []
    const page = useHomePage(services, (path) => visited.push(path))

    // showHomeCategories remains false (Law 5 default), yet query jump activates chart sub-strip cleanly
    expect(useSettingsStore().showHomeCategories).toBe(false)
    await page.actions.applyRouteCategory('weekly')
    expect(page.vm.value.chartMode).toBe(true)
    expect(page.vm.value.activeCategory).toBe('weekly')
    expect(page.vm.value.chartLabel).toContain('期')
    expect(page.vm.value.videos.length).toBeGreaterThanOrEqual(6)

    const router = createRouter({
      history: createMemoryHistory(),
      routes: [
        { path: '/home', component: { template: '<div />' } },
        { path: '/space/:mid', component: { template: '<div />' } },
      ],
    })
    await router.push('/home?category=weekly')
    await router.isReady()

    const wrapper = mount(HomePageView, {
      global: { plugins: [router] },
      props: { model: page.vm.value },
    })

    expect(wrapper.find('[data-testid="home-chart-bar"]').exists()).toBe(true)
    expect(wrapper.text()).toContain('全站热门')
    expect(wrapper.text()).toContain('每周必看')
    expect(wrapper.text()).toContain('音乐榜')
    expect(wrapper.text()).toContain('翻唱榜')
    const ranks = wrapper.findAll('[data-testid="chart-rank"]').map((el) => el.text())
    expect(ranks.slice(0, 4)).toEqual(['01', '02', '03', '04'])
    expect(wrapper.findAll('[data-testid="chart-rank"]')[0]!.classes()).toContain('is-top')
    expect(wrapper.findAll('[data-testid="chart-rank"]')[3]!.classes()).not.toContain('is-top')

    await wrapper.get('[data-testid="play-chart-btn"]').trigger('click')
    expect(wrapper.emitted('playChart')).toHaveLength(1)
    wrapper.unmount()

    page.actions.playChart()
    expect(useQueueStore().items.length).toBe(page.vm.value.videos.length)
    expect(visited[0]).toBe(`/video/${encodeURIComponent(page.vm.value.videos[0]!.videoId)}`)

    await page.actions.exitChartView()
    expect(page.vm.value.chartMode).toBe(false)
    expect(page.vm.value.activeCategory).toBe('rcmd')
  })
})
