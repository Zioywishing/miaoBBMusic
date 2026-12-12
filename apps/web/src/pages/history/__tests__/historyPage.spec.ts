import { mockWebPipeline } from '@test/mockWebPipeline'
import { MockNativeTransport } from '@test/MockNativeTransport'
import { mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { useAppBootstrap } from '@/app/bootstrap/useAppBootstrap'
import HistoryPageView from '@/pages/history/components/HistoryPageView.vue'
import { normalizeTimestampMs, useHistoryPage } from '@/pages/history/hooks/useHistoryPage'
import { NativeServices } from '@/services/NativeServices'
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
    expect(page.vm.value.groups.map((g) => g.label)).toEqual(['今天', '昨天', '更早'])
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
  })
})
