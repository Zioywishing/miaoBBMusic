import { mockWebPipeline } from '@test/mockWebPipeline'
import { MockNativeTransport } from '@test/MockNativeTransport'
import { mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { useAppBootstrap } from '@/app/bootstrap/useAppBootstrap'
import FollowingPageView from '@/pages/following/components/FollowingPageView.vue'
import { useFollowingPage } from '@/pages/following/hooks/useFollowingPage'
import { NativeServices } from '@/services/NativeServices'
import { useAuthStore } from '@/stores/auth'
import { useMediaStore } from '@/stores/media'
import type { FollowingFeedPageModel } from '@/types/following'

async function setup() {
  const services = new NativeServices(new MockNativeTransport({ jobTickMs: 1 }), mockWebPipeline)
  await useAppBootstrap(services).start()
  return services
}

describe('FollowingPage', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
  })

  it('loads portal UPs and feed, filters by UP with race guard, toggles back to all, and paginates', async () => {
    const services = await setup()
    const visited: string[] = []
    const page = useFollowingPage(services, (path) => visited.push(path))

    await page.actions.ensureLoaded()
    expect(page.vm.value.loggedIn).toBe(true)
    expect(page.vm.value.ups).toHaveLength(3)
    expect(page.vm.value.videos).toHaveLength(6)
    expect(page.vm.value.hasMore).toBe(true)

    await page.actions.loadMore()
    expect(page.vm.value.videos).toHaveLength(12)
    expect(page.vm.value.hasMore).toBe(false)

    // Race guard on rapid UP switch
    let resolveFirst!: (page: FollowingFeedPageModel) => void
    let resolveSecond!: (page: FollowingFeedPageModel) => void
    vi.spyOn(services.following, 'feed')
      .mockImplementationOnce(() => new Promise((r) => { resolveFirst = r }))
      .mockImplementationOnce(() => new Promise((r) => { resolveSecond = r }))

    const req1 = page.actions.selectUp('10001')
    const req2 = page.actions.selectUp('10002')
    expect(page.vm.value.selectedMid).toBe('10002')

    resolveSecond({
      items: [{
        dynamicId: 'dyn-second',
        videoId: 'video-2',
        bvid: 'BV2',
        title: '第二位 UP 最新视频',
        authorName: '城市留声机',
        authorId: '10002',
        durationMs: 200_000,
        plays: 5_000,
        coverId: 'mock-cover-2',
        tone: 'pink',
        pubTs: 1_710_000_000,
        pubTimeLabel: '1小时前',
      }],
      offset: '',
      hasMore: false,
    })
    await req2
    expect(page.vm.value.videos[0]!.videoId).toBe('video-2')

    // Stale response ignored
    resolveFirst({
      items: [{
        dynamicId: 'dyn-stale',
        videoId: 'video-1',
        bvid: 'BV1',
        title: '过期动态',
        authorName: '音乐现场',
        authorId: '10001',
        durationMs: 200_000,
        plays: 1_000,
        coverId: 'mock-cover-1',
        tone: 'blue',
        pubTs: 1_710_000_000,
        pubTimeLabel: '2小时前',
      }],
      offset: '',
      hasMore: false,
    })
    await req1
    expect(page.vm.value.videos[0]!.videoId).toBe('video-2')

    // Open video remembers preview in mediaStore
    page.actions.openVideo('video-2')
    expect(visited).toEqual(['/video/video-2'])
    expect(useMediaStore().previews['video-2']).toMatchObject({ title: '第二位 UP 最新视频' })

    // Re-selecting same UP toggles back to all (null)
    await page.actions.selectUp('10002')
    expect(page.vm.value.selectedMid).toBeNull()
  })

  it('shows guest CTA when anonymous and renders zero retro buttons when authenticated', async () => {
    const services = await setup()
    useAuthStore().replace('anonymous', null)
    const visited: string[] = []
    const page = useFollowingPage(services, (path) => visited.push(path))
    await page.actions.ensureLoaded()

    const guestWrapper = mount(FollowingPageView, {
      props: { model: page.vm.value },
    })
    expect(guestWrapper.find('[data-testid="following-login-gate"]').exists()).toBe(true)
    expect(guestWrapper.text()).toContain('登录后查看关注 UP 主的最新投稿')
    await guestWrapper.find('button').trigger('click')
    expect(guestWrapper.emitted('goLogin')).toHaveLength(1)
    guestWrapper.unmount()

    const readyWrapper = mount(FollowingPageView, {
      global: { plugins: [createPinia()] },
      props: {
        model: {
          loggedIn: true,
          ups: [{ mid: '10001', name: '音乐现场', avatarUrl: 'mock-avatar-1', initial: '音', hasUpdate: true }],
          selectedMid: null,
          selectedUpName: '',
          status: 'ready',
          videos: [{
            dynamicId: 'dyn-1',
            videoId: 'video-1',
            title: '晴天 Live',
            authorName: '音乐现场',
            authorId: '10001',
            coverUrl: 'mock-cover-1',
            durationLabel: '04:00',
            playCountLabel: '12.3万',
            pubTimeLabel: '20分钟前',
          }],
          hasMore: true,
          refreshing: false,
          loadingMore: false,
          errorMessage: null,
          loadMoreError: null,
        },
      },
    })

    expect(readyWrapper.text()).not.toContain('换一换')
    expect(readyWrapper.text()).not.toContain('加载更多')
    expect(readyWrapper.text()).toContain('20分钟前')
    expect(readyWrapper.findAll('[role="tab"]')).toHaveLength(2)
    await readyWrapper.findAll('[role="tab"]')[1]!.trigger('click')
    expect(readyWrapper.emitted('selectUp')?.[0]).toEqual(['10001'])
    readyWrapper.unmount()
  })
})
