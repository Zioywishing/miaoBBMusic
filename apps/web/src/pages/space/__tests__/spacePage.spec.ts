import { mockWebPipeline } from '@test/mockWebPipeline'
import { MockNativeTransport } from '@test/MockNativeTransport'
import { mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { nextTick, ref } from 'vue'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { useAppBootstrap } from '@/app/bootstrap/useAppBootstrap'
import SpacePageView from '@/pages/space/components/SpacePageView.vue'
import { useSpacePage } from '@/pages/space/hooks/useSpacePage'
import { NativeServices } from '@/services/NativeServices'
import { useAuthStore } from '@/stores/auth'
import { useBlocklistStore } from '@/stores/blocklist'
import { useQueueStore } from '@/stores/queue'
import { AppError } from '@/types/app'

async function setup() {
  const services = new NativeServices(new MockNativeTransport({ jobTickMs: 1 }), mockWebPipeline)
  await useAppBootstrap(services).start()
  return services
}

describe('SpacePage', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
  })

  it('loads UP profile and videos with strict lazy loading of collections and dynamics, sorts, and filters', async () => {
    const services = await setup()
    const interactSpy = vi.spyOn(services.catalog, 'interact')
    const videosSpy = vi.spyOn(services.space, 'videos')
    const collectionsSpy = vi.spyOn(services.space, 'collections')
    const dynamicsSpy = vi.spyOn(services.space, 'dynamics')
    const visited: Array<string | { path: string; query?: Record<string, string> }> = []
    const page = useSpacePage(services, '10001', (to) => visited.push(to))

    await page.actions.load()
    expect(page.vm.value.profileStatus).toBe('ready')
    expect(page.vm.value.profile?.name).toBeTruthy()
    expect(page.vm.value.videosStatus).toBe('ready')
    expect(page.vm.value.videos.length).toBeGreaterThan(0)
    // Strict lazy loading: 0 calls to collections or dynamics on initial load!
    expect(collectionsSpy).not.toHaveBeenCalled()
    expect(dynamicsSpy).not.toHaveBeenCalled()

    const initialFollowing = page.vm.value.profile!.following
    await page.actions.toggleFollow()
    expect(interactSpy).toHaveBeenCalledWith({
      action: initialFollowing ? 'unfollow' : 'follow',
      targetMid: '10001',
    })
    expect(page.vm.value.profile!.following).toBe(!initialFollowing)

    page.actions.setOrder('click')
    await vi.waitFor(() => expect(videosSpy).toHaveBeenLastCalledWith(expect.objectContaining({ mid: '10001', order: 'click' })))

    page.actions.setKeyword('不存在的关键词xyz')
    await page.actions.searchVideos()
    expect(page.vm.value.videosStatus).toBe('empty')
  })

  it('renders dot-separated stats, concise 3 tabs (投稿|合集|动态), collection drill-down Play All/Enqueue, lazy dynamics like+rollback, and blocked-UP banner', async () => {
    const services = await setup()
    const collectionsSpy = vi.spyOn(services.space, 'collections')
    const archivesSpy = vi.spyOn(services.space, 'collectionArchives')
    const dynamicsSpy = vi.spyOn(services.space, 'dynamics')
    const visited: Array<string | { path: string; query?: Record<string, string> }> = []
    const midRef = ref('10001')
    const page = useSpacePage(services, midRef, (to) => visited.push(to))

    await page.actions.load()
    // Block UP -> quiet hairline banner visible + unblock calls blocklist.removeUp
    const updatedBlocklist = await services.blocklist.addUp({ mid: '10001', name: '音乐现场' })
    useBlocklistStore().replace(updatedBlocklist)
    expect(page.vm.value.isBlocked).toBe(true)

    const wrapper = mount(SpacePageView, {
      props: { model: page.vm.value },
    })
    expect(wrapper.get('[data-testid="space-stats-inline"]').text()).toContain('粉丝')
    expect(wrapper.get('[data-testid="space-stats-inline"]').text()).toContain('关注')
    expect(wrapper.get('[data-testid="space-stats-inline"]').text()).toContain('获赞')
    expect(wrapper.text()).not.toContain('加载更多')
    expect(wrapper.text()).not.toContain('合集/系列')
    expect(wrapper.find('[data-testid="space-blocked-banner"]').exists()).toBe(true)
    await wrapper.get('[data-testid="space-unblock-btn"]').trigger('click')
    expect(wrapper.emitted('unblockUp')).toHaveLength(1)
    wrapper.unmount()

    await page.actions.unblockUp()
    expect(page.vm.value.isBlocked).toBe(false)

    // First switch to 合集 triggers space.collections once
    page.actions.setTab('collections')
    await vi.waitFor(() => expect(page.vm.value.collectionsStatus).toBe('ready'))
    expect(collectionsSpy).toHaveBeenCalledTimes(1)
    expect(page.vm.value.collections.length).toBeGreaterThan(0)

    // Drill into collection -> loads archives -> Play All replaces queue & navigates to ep 1
    page.actions.openCollection(page.vm.value.collections[0]!)
    await vi.waitFor(() => expect(page.vm.value.activeCollection?.status).toBe('ready'))
    expect(archivesSpy).toHaveBeenCalledTimes(1)
    const epCount = page.vm.value.activeCollection!.items.length
    expect(epCount).toBeGreaterThan(0)

    page.actions.playAllCollection()
    expect(useQueueStore().items).toHaveLength(epCount)
    expect(useQueueStore().currentIndex).toBe(0)
    expect(visited[0]).toBe(`/video/${encodeURIComponent(page.vm.value.activeCollection!.items[0]!.videoId)}`)

    page.actions.enqueueCollection()
    expect(page.vm.value.collectionFeedback).toContain(`${epCount}`)

    // First switch to 动态 triggers space.dynamics once + optimistic like & rollback
    page.actions.setTab('dynamics')
    await vi.waitFor(() => expect(page.vm.value.dynamicsStatus).toBe('ready'))
    expect(dynamicsSpy).toHaveBeenCalledTimes(1)
    const firstDyn = page.vm.value.dynamics[0]!
    const prevLikes = firstDyn.likeCount

    await page.actions.toggleDynamicLike(firstDyn)
    expect(page.vm.value.dynamics[0]!.liked).toBe(!firstDyn.liked)
    expect(page.vm.value.dynamics[0]!.likeCount).toBe(prevLikes + (firstDyn.liked ? -1 : 1))

    // Failed like rolls back cleanly
    const likedNow = page.vm.value.dynamics[0]!.liked
    const countNow = page.vm.value.dynamics[0]!.likeCount
    vi.spyOn(services.dynamic, 'like').mockRejectedValueOnce(new AppError('NETWORK_ERROR', true))
    await page.actions.toggleDynamicLike(page.vm.value.dynamics[0]!)
    expect(page.vm.value.dynamics[0]!.liked).toBe(likedNow)
    expect(page.vm.value.dynamics[0]!.likeCount).toBe(countNow)
    expect(page.vm.value.dynamicFeedback).toBe('点赞失败，请重试')

    // Changing mid resets tabs & lazy states cleanly back to 投稿
    midRef.value = '10002'
    await vi.waitFor(() => expect(page.vm.value.profile?.mid).toBe('10002'))
    expect(page.vm.value.activeTab).toBe('videos')
    expect(page.vm.value.collectionsStatus).toBe('idle')
    expect(page.vm.value.dynamicsStatus).toBe('idle')
    expect(page.vm.value.activeCollection).toBeNull()
  })

  it('keeps profile visible and shows login prompt when space.videos returns guest auth/rate-limit error', async () => {
    const services = await setup()
    useAuthStore().replace('anonymous', null)
    vi.spyOn(services.space, 'videos').mockRejectedValueOnce(new AppError('AUTH_REQUIRED', false, 'guest rate limit -352'))
    const visited: Array<string | { path: string; query?: Record<string, string> }> = []
    const page = useSpacePage(services, '10001', (to) => visited.push(to))

    await page.actions.load()
    expect(page.vm.value.profileStatus).toBe('ready')
    expect(page.vm.value.profile).not.toBeNull()
    expect(page.vm.value.videosStatus).toBe('error')
    expect(page.vm.value.videosRequireLogin).toBe(true)
    expect(page.vm.value.videosError).toBe('登录后查看该 UP 主全部投稿')

    const wrapper = mount(SpacePageView, {
      props: {
        model: page.vm.value,
        loadMoreTrigger: () => undefined,
      },
    })
    expect(wrapper.text()).toContain(page.vm.value.profile!.name)
    expect(wrapper.text()).toContain('登录后查看该 UP 主全部投稿')
    expect(wrapper.text()).toContain('去登录')
    expect(wrapper.text()).toContain('重试')
  })

  it('clamps overflowing bio with real overflow toggle, toggles dynamic tab fade masks, and uses concise self-space empty copy (UXC-08/13b/14a)', async () => {
    const services = await setup()
    vi.spyOn(services.space, 'videos').mockResolvedValue({ mid: '10001', items: [], total: 0, page: 1, pageSize: 20, hasMore: false })

    // Own space (mid 10001 matches mock authenticated user)
    const selfPage = useSpacePage(services, '10001', () => undefined)
    await selfPage.actions.load()

    const wrapper = mount(SpacePageView, {
      props: {
        model: { ...selfPage.vm.value, isSelf: true },
        loadMoreTrigger: () => undefined,
      },
      attachTo: document.body,
    })
    await nextTick()

    // UXC-14a: own-space empty copy says 暂无公开投稿 (never 该 UP 主暂无公开投稿)
    expect(wrapper.get('.empty-state').text()).toBe('暂无公开投稿')

    // Other-space empty copy retains 该 UP 主暂无公开投稿
    await wrapper.setProps({ model: { ...selfPage.vm.value, isSelf: false } })
    await nextTick()
    expect(wrapper.get('.empty-state').text()).toBe('该 UP 主暂无公开投稿')

    // UXC-08: non-overflowing bio renders NO toggle; overflowing bio renders 展开/收起 toggle
    expect(wrapper.find('[data-testid="space-bio-toggle"]').exists()).toBe(false)
    const bioEl = wrapper.get('.bio').element as HTMLElement
    Object.defineProperty(bioEl, 'clientHeight', { configurable: true, value: 60 })
    Object.defineProperty(bioEl, 'scrollHeight', { configurable: true, value: 120 })
    await wrapper.setProps({
      model: {
        ...selfPage.vm.value,
        profile: { ...selfPage.vm.value.profile!, sign: '很长的个人简介文案，用于测试三行截断后的展开与收起交互体验。' },
      },
    })
    await nextTick()
    await nextTick()

    const bioToggle = wrapper.get('[data-testid="space-bio-toggle"]')
    expect(bioToggle.attributes('aria-expanded')).toBe('false')
    expect(bioToggle.text()).toContain('展开')
    await bioToggle.trigger('click')
    expect(bioToggle.attributes('aria-expanded')).toBe('true')
    expect(bioToggle.text()).toContain('收起')
    expect(wrapper.get('.bio-wrap').classes()).toContain('is-expanded')

    // UXC-13b: primary tabs wrap dynamically toggles overflow fade classes
    const tabsWrap = wrapper.get('.space-primary-tabs-wrap')
    const tabsEl = tabsWrap.get('.editorial-tabs').element as HTMLElement
    Object.defineProperty(tabsEl, 'clientWidth', { configurable: true, value: 260 })
    Object.defineProperty(tabsEl, 'scrollWidth', { configurable: true, value: 340 })
    tabsEl.scrollLeft = 0
    tabsEl.dispatchEvent(new Event('scroll'))
    await nextTick()
    expect(tabsWrap.classes()).not.toContain('is-overflow-left')
    expect(tabsWrap.classes()).toContain('is-overflow-right')

    tabsEl.scrollLeft = 80
    tabsEl.dispatchEvent(new Event('scroll'))
    await nextTick()
    expect(tabsWrap.classes()).toContain('is-overflow-left')
    expect(tabsWrap.classes()).not.toContain('is-overflow-right')

    wrapper.unmount()
  })
})
