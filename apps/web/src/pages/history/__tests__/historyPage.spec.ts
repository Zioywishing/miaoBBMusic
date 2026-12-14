import { mockWebPipeline } from '@test/mockWebPipeline'
import { MockNativeTransport } from '@test/MockNativeTransport'
import { mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { useAppBootstrap } from '@/app/bootstrap/useAppBootstrap'
import CloudHistoryView from '@/pages/history/components/CloudHistoryView.vue'
import HistoryPageView from '@/pages/history/components/HistoryPageView.vue'
import { useCloudHistoryPage } from '@/pages/history/hooks/useCloudHistoryPage'
import { normalizeTimestampMs, useHistoryPage } from '@/pages/history/hooks/useHistoryPage'
import { NativeServices } from '@/services/NativeServices'
import { useAuthStore } from '@/stores/auth'
import { useHistoryStore } from '@/stores/history'
import { useMediaStore } from '@/stores/media'

async function setup() {
  const services = new NativeServices(new MockNativeTransport({ jobTickMs: 1 }), mockWebPipeline)
  await useAppBootstrap(services).start()
  return services
}

describe('HistoryPage', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
  })

  it('groups items by 今天 / 昨天 / 更早, handles seconds and ms timestamps, filters, removes, and clears', async () => {
    const services = await setup()
    const now = Date.now()
    const todaySec = Math.floor(now / 1000)
    const yesterdayMs = now - 86_400_000
    const earlierSec = Math.floor((now - 5 * 86_400_000) / 1000)

    vi.spyOn(services.history, 'list').mockResolvedValueOnce([
      { videoId: 'v-today', partId: 'p1', title: '今日吉他现场', authorName: '吉他手', authorId: '101', coverId: 'c1', durationMs: 200_000, positionMs: 135_000, watchedAt: todaySec },
      { videoId: 'v-yest', partId: 'p1', title: '昨日钢琴独奏', authorName: '钢琴家', authorId: '102', coverId: 'c2', durationMs: 180_000, positionMs: 180_000, watchedAt: yesterdayMs },
      { videoId: 'v-old', partId: null, title: '早期黑胶录音', authorName: '唱片馆', authorId: null, coverId: 'c3', durationMs: 300_000, positionMs: 60_000, watchedAt: earlierSec },
    ])

    const visited: string[] = []
    const page = useHistoryPage(services, (path) => visited.push(path))
    await page.actions.load()

    expect(normalizeTimestampMs(todaySec)).toBe(todaySec * 1000)
    expect(normalizeTimestampMs(yesterdayMs)).toBe(yesterdayMs)
    expect(page.vm.value.groups.map((g) => g.label)).toEqual(['今天', '昨天', '本周'])
    expect(page.vm.value.groups[0]!.items[0]).toMatchObject({ positionLabel: '看到 02:15', progressPercent: 68 })
    expect(page.vm.value.groups[1]!.items[0]).toMatchObject({ positionLabel: '已看完', progressPercent: 100 })

    page.actions.setKeyword('钢琴')
    expect(page.vm.value.filteredCount).toBe(1)
    expect(page.vm.value.groups).toHaveLength(1)
    page.actions.clearKeyword()
    expect(page.vm.value.filteredCount).toBe(3)

    page.actions.openVideo('v-today')
    expect(visited).toEqual(['/video/v-today'])
    expect(useMediaStore().previews['v-today']).toMatchObject({ title: '今日吉他现场', coverUrl: 'c1' })

    vi.spyOn(services.history, 'remove').mockResolvedValueOnce([
      { videoId: 'v-yest', partId: 'p1', title: '昨日钢琴独奏', authorName: '钢琴家', authorId: '102', coverId: 'c2', durationMs: 180_000, positionMs: 180_000, watchedAt: yesterdayMs },
    ])
    await page.actions.remove('v-today')
    expect(page.vm.value.totalCount).toBe(1)

    page.actions.openClearDialog()
    expect(page.vm.value.clearDialogOpen).toBe(true)
    await page.actions.confirmClear()
    expect(page.vm.value.clearDialogOpen).toBe(false)
    expect(page.vm.value.totalCount).toBe(0)
  })

  it('renders progress bar and last-position badge in HistoryPageView', () => {
    const pinia = createPinia()
    const wrapper = mount(HistoryPageView, {
      global: { plugins: [pinia] },
      props: {
        model: {
          loading: false,
          loaded: true,
          keyword: '',
          totalCount: 1,
          filteredCount: 1,
          groups: [{
            key: 'today',
            label: '今天',
            items: [{
              videoId: 'video-1',
              partId: 'part-1',
              title: '夜曲现场',
              authorName: '音乐现场',
              authorId: '10001',
              coverUrl: 'mock-cover-1',
              durationLabel: '04:00',
              progressPercent: 50,
              positionLabel: '看到 02:00',
              watchedTimeLabel: '18:00',
            }],
          }],
          clearDialogOpen: false,
          clearing: false,
          removingId: '',
          errorMessage: null,
          message: '',
        },
      },
    })

    expect(wrapper.text()).toContain('今天')
    expect(wrapper.text()).toContain('看到 02:00')
    expect(wrapper.find('.cover-progress-fill').attributes('style')).toContain('50%')
    // CUT-05: no duplicate <h1>观看历史</h1> on HistoryPageView
    expect(wrapper.find('h1').exists()).toBe(false)
    // REF-01: local search bar hidden when totalCount < 10 and keyword is empty
    expect(wrapper.find('[data-testid="local-history-search"]').exists()).toBe(false)
    wrapper.unmount()
  })

  it('shows local history search bar only when totalCount >= 10 or keyword is non-empty (REF-01)', async () => {
    const pinia = createPinia()
    const baseModel = {
      loading: false,
      loaded: true,
      keyword: '',
      totalCount: 9,
      filteredCount: 9,
      groups: [],
      clearDialogOpen: false,
      clearing: false,
      removingId: '',
      errorMessage: null,
      message: '',
    }
    const wrapper = mount(HistoryPageView, {
      global: { plugins: [pinia] },
      props: { model: baseModel },
    })
    expect(wrapper.find('[data-testid="local-history-search"]').exists()).toBe(false)
    expect(wrapper.get('.history-header').classes()).not.toContain('has-search')
    await wrapper.setProps({ model: { ...baseModel, totalCount: 10, filteredCount: 10 } })
    expect(wrapper.find('[data-testid="local-history-search"]').exists()).toBe(true)
    expect(wrapper.get('.history-header').classes()).toContain('has-search')
    expect(wrapper.find('.filter-field input.ui-field.filter-input').exists()).toBe(true)
    await wrapper.setProps({ model: { ...baseModel, totalCount: 3, filteredCount: 0, keyword: 'test' } })
    expect(wrapper.find('[data-testid="local-history-search"]').exists()).toBe(true)
    await wrapper.get('button[aria-label="清除筛选关键词"]').trigger('click')
    expect(wrapper.emitted('clearKeyword')).toHaveLength(1)
    wrapper.unmount()
  })
})


describe('CloudHistoryPage', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
  })

  it('shows login gate when anonymous and navigates to /login', async () => {
    const services = await setup()
    useAuthStore().replace('anonymous', null)
    const visited: string[] = []
    const page = useCloudHistoryPage(services, (path) => visited.push(path))

    await page.actions.load()
    expect(page.vm.value.loggedIn).toBe(false)
    expect(page.vm.value.totalCount).toBe(0)

    const wrapper = mount(CloudHistoryView, {
      props: {
        model: page.vm.value,
        refreshHandler: page.actions.refresh,
        loadMoreHandler: page.actions.loadMore,
      },
    })
    expect(wrapper.find('[data-testid="cloud-history-login-gate"]').exists()).toBe(true)
    expect(wrapper.text()).toContain('登录后同步查看 B 站云端观看历史')
    await wrapper.findAll('button').find((btn) => btn.text() === '去登录')!.trigger('click')
    expect(wrapper.emitted('goLogin')).toHaveLength(1)
    page.actions.goLogin()
    expect(visited).toEqual(['/login'])
    wrapper.unmount()
  })

  it('groups cloud history, omits manual load-more/refresh buttons, and sets cloudResumeHint only for unfinished videos', async () => {
    const services = await setup()
    const visited: string[] = []
    const page = useCloudHistoryPage(services, (path) => visited.push(path))

    await page.actions.load()
    expect(page.vm.value.totalCount).toBe(4)
    expect(page.vm.value.groups.map((g) => g.label)).toEqual(['今天', '昨天', '本周'])

    const wrapper = mount(CloudHistoryView, {
      props: {
        model: page.vm.value,
        refreshHandler: page.actions.refresh,
        loadMoreHandler: page.actions.loadMore,
      },
    })
    expect(wrapper.text()).toContain('今天')
    expect(wrapper.text()).toContain('看到 01:32')
    expect(wrapper.text()).toContain('已看完')
    // Law 4: zero manual load-more or refresh buttons
    expect(wrapper.findAll('button').some((btn) => btn.text().includes('加载更多'))).toBe(false)
    expect(wrapper.find('button[aria-label*="刷新"]').exists()).toBe(false)
    wrapper.unmount()

    // Unfinished cloud item (video-4, 92_000ms) -> sets cloudResumeHint before navigating
    const historyStore = useHistoryStore()
    page.actions.openVideo('video-4')
    expect(historyStore.getProgress('video-4')).toEqual({
      positionMs: 92_000,
      partId: 'video-4-part-1',
    })
    expect(visited[0]).toBe('/video/video-4')

    // Finished cloud item (video-5) -> must NOT set a cloudResumeHint
    page.actions.openVideo('video-5')
    expect(historyStore.cloudResumeHints['video-5']).toBeUndefined()
    expect(visited[1]).toBe('/video/video-5')
  })

  it('supports cursor pagination and optimistic cloud removal with rollback on error', async () => {
    const services = await setup()
    const nowSec = Math.floor(Date.now() / 1000)
    const cloudListSpy = vi.spyOn(services.history, 'cloudList')
      .mockResolvedValueOnce({
        max: 201,
        viewAt: nowSec - 1200,
        hasMore: true,
        items: [{
          videoId: 'video-1',
          aid: 201,
          partId: 'video-1-part-1',
          title: 'Page 1 Cloud Video',
          authorName: 'UP A',
          authorId: '1001',
          coverId: 'cover-1',
          durationMs: 240_000,
          positionMs: 30_000,
          progressPercent: 13,
          finished: false,
          watchedAt: nowSec - 600,
        }],
      })
      .mockResolvedValueOnce({
        max: 202,
        viewAt: nowSec - 7200,
        hasMore: false,
        items: [{
          videoId: 'video-2',
          aid: 202,
          partId: 'video-2-part-1',
          title: 'Page 2 Cloud Video',
          authorName: 'UP B',
          authorId: '1002',
          coverId: 'cover-2',
          durationMs: 200_000,
          positionMs: 50_000,
          progressPercent: 25,
          finished: false,
          watchedAt: nowSec - 3600,
        }],
      })

    const page = useCloudHistoryPage(services, vi.fn())
    await page.actions.load()
    expect(page.vm.value.totalCount).toBe(1)
    expect(page.vm.value.hasMore).toBe(true)

    await page.actions.loadMore()
    expect(cloudListSpy).toHaveBeenNthCalledWith(2, { max: 201, viewAt: nowSec - 1200, pageSize: 20 })
    expect(page.vm.value.totalCount).toBe(2)
    expect(page.vm.value.hasMore).toBe(false)

    // Rollback on cloudRemove failure
    const removeSpy = vi.spyOn(services.history, 'cloudRemove').mockRejectedValueOnce(new Error('cloud fail'))
    await page.actions.remove('video-1')
    expect(removeSpy).toHaveBeenCalledTimes(1)
    expect(page.vm.value.totalCount).toBe(2)
    expect(page.vm.value.errorMessage).toContain('删除云端历史失败')
    expect(page.vm.value.errorMessage).not.toContain('cloud fail')

    // Successful cloudRemove
    removeSpy.mockResolvedValueOnce({ removed: true })
    await page.actions.remove('video-1')
    expect(page.vm.value.totalCount).toBe(1)
  })
})
