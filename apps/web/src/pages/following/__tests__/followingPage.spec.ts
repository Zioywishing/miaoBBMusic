import { mockWebPipeline } from '@test/mockWebPipeline'
import { MockNativeTransport } from '@test/MockNativeTransport'
import { mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { nextTick } from 'vue'
import { useAppBootstrap } from '@/app/bootstrap/useAppBootstrap'
import FollowingPageView from '@/pages/following/components/FollowingPageView.vue'
import { useFollowingPage } from '@/pages/following/hooks/useFollowingPage'
import { NativeServices } from '@/services/NativeServices'
import { useAuthStore } from '@/stores/auth'
import { useMediaStore } from '@/stores/media'
import { AppError } from '@/types/app'
import type { RichFollowingFeedPageModel } from '@/types/dynamic'

async function setup() {
  const services = new NativeServices(new MockNativeTransport({ jobTickMs: 1 }), mockWebPipeline)
  await useAppBootstrap(services).start()
  return services
}

describe('FollowingPage', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
  })

  it('loads portal UPs and rich dynamics across 全部/视频/图文, filters by UP with race guard, toggles back to all, and paginates', async () => {
    const services = await setup()
    const visited: Array<string | { path: string; query?: Record<string, string> }> = []
    const page = useFollowingPage(services, (to) => visited.push(to))

    await page.actions.ensureLoaded()
    expect(page.vm.value.loggedIn).toBe(true)
    expect(page.vm.value.feedType).toBe('all')
    expect(page.vm.value.ups).toHaveLength(3)
    expect(page.vm.value.dynamics).toHaveLength(6)
    expect(page.vm.value.hasMore).toBe(true)

    // Paginate rich dynamics
    await page.actions.loadMore()
    expect(page.vm.value.dynamics).toHaveLength(7)
    expect(page.vm.value.hasMore).toBe(false)

    // Switch to 视频 tab -> pure video feed with pagination
    await page.actions.selectFeedType('video')
    expect(page.vm.value.feedType).toBe('video')
    expect(page.vm.value.videos).toHaveLength(6)
    expect(page.vm.value.hasMore).toBe(true)
    await page.actions.loadMore()
    expect(page.vm.value.videos).toHaveLength(12)
    expect(page.vm.value.hasMore).toBe(false)

    // Switch to 图文 tab -> only draw/word items
    await page.actions.selectFeedType('draw')
    expect(page.vm.value.dynamics.length).toBeGreaterThan(0)
    expect(page.vm.value.dynamics.every((item) => item.kind === 'draw' || item.kind === 'word')).toBe(true)

    // Race guard on rapid UP switch
    await page.actions.selectFeedType('video')
    let resolveFirst!: (page: RichFollowingFeedPageModel) => void
    let resolveSecond!: (page: RichFollowingFeedPageModel) => void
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
      dynamics: [],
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
      dynamics: [],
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

  it('renders all 4 dynamic types (av/draw+Lightbox/forward+deleted/word) and handles optimistic like + rollback', async () => {
    const services = await setup()
    const visited: Array<string | { path: string; query?: Record<string, string> }> = []
    const page = useFollowingPage(services, (to) => visited.push(to))
    await page.actions.ensureLoaded()

    // Optimistic like + rollback
    const target = page.vm.value.dynamics[0]!
    const baseLikes = target.likeCount
    await page.actions.toggleLike(target)
    expect(page.vm.value.dynamics[0]!.liked).toBe(true)
    expect(page.vm.value.dynamics[0]!.likeCount).toBe(baseLikes + 1)

    vi.spyOn(services.dynamic, 'like').mockRejectedValueOnce(new AppError('NETWORK_ERROR', true))
    await page.actions.toggleLike(page.vm.value.dynamics[0]!)
    expect(page.vm.value.dynamics[0]!.liked).toBe(true)
    expect(page.vm.value.dynamics[0]!.likeCount).toBe(baseLikes + 1)
    expect(page.vm.value.likeFeedback).toBe('点赞失败，请重试')

    const wrapper = mount(FollowingPageView, {
      global: { plugins: [createPinia()] },
      props: { model: page.vm.value },
      attachTo: document.body,
    })
    try {
      // All 4 dynamic kinds rendered, including deleted forward copy
      expect(wrapper.find('[data-testid="dynamic-feed-list"]').exists()).toBe(true)
      expect(wrapper.text()).toContain('原动态已被作者删除')
      expect(wrapper.text()).not.toContain('换一换')
      expect(wrapper.text()).not.toContain('加载更多')

      // Click draw image -> opens shared Lightbox!
      const drawBtn = wrapper.find('.grid-image-btn')
      expect(drawBtn.exists()).toBe(true)
      await drawBtn.trigger('click')
      expect(document.body.querySelector('[data-testid="dynamic-lightbox"]')).not.toBeNull()
    } finally {
      wrapper.unmount()
    }
  })

  it('shows guest CTA when anonymous and renders zero retro buttons in video grid mode', async () => {
    const services = await setup()
    useAuthStore().replace('anonymous', null)
    const visited: Array<string | { path: string; query?: Record<string, string> }> = []
    const page = useFollowingPage(services, (to) => visited.push(to))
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
          feedType: 'video',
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
          dynamics: [],
          hasMore: true,
          refreshing: false,
          loadingMore: false,
          errorMessage: null,
          loadMoreError: null,
          likingIds: new Set<string>(),
          likeFeedback: '',
        },
      },
    })

    expect(readyWrapper.text()).not.toContain('换一换')
    expect(readyWrapper.text()).not.toContain('加载更多')
    expect(readyWrapper.text()).toContain('20分钟前')
    const upTabs = readyWrapper.findAll('.up-strip [role="tab"]')
    expect(upTabs).toHaveLength(2)
    await upTabs[1]!.trigger('click')
    expect(readyWrapper.emitted('selectUp')?.[0]).toEqual(['10001'])
    readyWrapper.unmount()
  })

  it('toggles .up-strip has-left-fade / has-right-fade dynamically from actual horizontal overflow (UXB-15a)', async () => {
    const wrapper = mount(FollowingPageView, {
      global: { plugins: [createPinia()] },
      props: {
        model: {
          loggedIn: true,
          ups: [
            { mid: '10001', name: '音乐现场', avatarUrl: '', initial: '音', hasUpdate: true },
            { mid: '10002', name: '城市留声机', avatarUrl: '', initial: '城', hasUpdate: false },
            { mid: '10003', name: '独立声场', avatarUrl: '', initial: '独', hasUpdate: false },
          ],
          selectedMid: null,
          selectedUpName: '',
          feedType: 'all',
          status: 'ready',
          videos: [],
          dynamics: [],
          hasMore: false,
          refreshing: false,
          loadingMore: false,
          errorMessage: null,
          loadMoreError: null,
          likingIds: new Set<string>(),
          likeFeedback: '',
        },
      },
    })

    const strip = wrapper.get('.up-strip')
    const el = strip.element as HTMLElement

    // 1. Non-overflowing -> neither fade class applied
    Object.defineProperty(el, 'clientWidth', { configurable: true, value: 400 })
    Object.defineProperty(el, 'scrollWidth', { configurable: true, value: 320 })
    el.scrollLeft = 0
    await strip.trigger('scroll')
    await nextTick()
    expect(strip.classes()).not.toContain('has-left-fade')
    expect(strip.classes()).not.toContain('has-right-fade')

    // 2. Overflowing at left edge -> right fade only
    Object.defineProperty(el, 'scrollWidth', { configurable: true, value: 640 })
    el.scrollLeft = 0
    await strip.trigger('scroll')
    await nextTick()
    expect(strip.classes()).not.toContain('has-left-fade')
    expect(strip.classes()).toContain('has-right-fade')

    // 3. Scrolled to middle -> both fades
    el.scrollLeft = 100
    await strip.trigger('scroll')
    await nextTick()
    expect(strip.classes()).toContain('has-left-fade')
    expect(strip.classes()).toContain('has-right-fade')

    // 4. Scrolled to right end -> left fade only (rightmost avatar sharp)
    el.scrollLeft = 240
    await strip.trigger('scroll')
    await nextTick()
    expect(strip.classes()).toContain('has-left-fade')
    expect(strip.classes()).not.toContain('has-right-fade')

    wrapper.unmount()
  })
})
