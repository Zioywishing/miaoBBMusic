import { mockWebPipeline } from '@test/mockWebPipeline'
import { MockNativeTransport } from '@test/MockNativeTransport'
import { mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { createMemoryHistory, createRouter } from 'vue-router'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { useAppBootstrap } from '@/app/bootstrap/useAppBootstrap'
import VideoTile from '@/components/media/VideoTile.vue'
import HomePageView from '@/pages/home/components/HomePageView.vue'
import { useHomePage } from '@/pages/home/hooks/useHomePage'
import { NativeServices } from '@/services/NativeServices'

async function setup() {
  const services = new NativeServices(new MockNativeTransport({ jobTickMs: 1 }), mockWebPipeline)
  await useAppBootstrap(services).start()
  return services
}

describe('HomePage', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
  })

  it('loads categories, keeps per-category buckets, refreshes with freshIdx, and paginates', async () => {
    const services = await setup()
    const spy = vi.spyOn(services.feed, 'recommended')
    const visited: string[] = []
    const page = useHomePage(services, (path) => visited.push(path))

    await page.actions.ensureLoaded()
    expect(page.vm.value.activeCategory).toBe('rcmd')
    expect(page.vm.value.status).toBe('ready')
    expect(page.vm.value.videos).toHaveLength(6)
    expect(spy).toHaveBeenLastCalledWith('rcmd', 1, 1)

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

  it('renders editorial underline tabs, quiet VideoTile metadata without badge soup, and navigates to UP space', async () => {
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

    const wrapper = mount(HomePageView, {
      global: { plugins: [pinia, router] },
      props: {
        loadMoreTrigger: () => undefined,
        model: {
          activeCategory: 'rcmd',
          categories: [
            { id: 'rcmd', label: '推荐' },
            { id: 'music', label: '音乐' },
          ],
          status: 'ready',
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
          hasMore: false,
          refreshing: false,
          loadingMore: false,
          errorMessage: null,
        },
      },
    })

    expect(wrapper.findComponent(VideoTile).exists()).toBe(true)
    expect(wrapper.find('.rcmd-pill').exists()).toBe(false)
    expect(wrapper.text()).toContain('音乐现场')
    expect(wrapper.text()).toContain('12.3万播放')

    const tabs = wrapper.findAll('[role="tab"]')
    expect(tabs).toHaveLength(2)
    await tabs[1]!.trigger('click')
    expect(wrapper.emitted('selectCategory')?.[0]).toEqual(['music'])

    await wrapper.get('.author-link').trigger('click')
    await vi.waitFor(() => expect(router.currentRoute.value.path).toBe('/space/10001'))
    expect(wrapper.emitted('openVideo')).toBeUndefined()
  })
})
