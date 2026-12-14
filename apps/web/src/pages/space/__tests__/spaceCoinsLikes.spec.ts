import { nextTick, ref } from 'vue'
import { createMemoryHistory, createRouter } from 'vue-router'
import { flushPromises, mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { MockNativeTransport } from '@test/MockNativeTransport'
import { mockWebPipeline } from '@test/mockWebPipeline'
import { useAppBootstrap } from '@/app/bootstrap/useAppBootstrap'
import SpacePageView from '@/pages/space/components/SpacePageView.vue'
import { parseSpaceTab, useSpacePage } from '@/pages/space/hooks/useSpacePage'
import SpacePage from '@/pages/space/index.vue'
import { NativeServices } from '@/services/NativeServices'
import { SERVICES_KEY } from '@/services/context'
import { useAuthStore } from '@/stores/auth'
import { useBlocklistStore } from '@/stores/blocklist'
import { useMediaStore } from '@/stores/media'
import { AppError } from '@/types/app'
import type { SpaceVideoCollectionPage } from '@/types/space'

async function setupSpace(initialMid = '10001', options?: { authenticated?: boolean }) {
  setActivePinia(createPinia())
  const transport = new MockNativeTransport({ jobTickMs: 1 })
  const services = new NativeServices(transport, mockWebPipeline)
  await useAppBootstrap(services).start()
  const authStore = useAuthStore()
  if (options?.authenticated === false) {
    authStore.replace('anonymous', null)
  }
  const mid = ref(initialMid)
  const navigated: Array<string | { path: string; query?: Record<string, string> }> = []
  const page = useSpacePage(services, mid, (to) => {
    navigated.push(to)
  })
  return { services, transport, authStore, mid, page, navigated }
}

function mountSpaceView(page: ReturnType<typeof useSpacePage>, services: NativeServices) {
  return mount(SpacePageView, {
    props: { model: page.vm.value },
    global: { provide: { [SERVICES_KEY as symbol]: services } },
  })
}

async function syncView(
  wrapper: ReturnType<typeof mountSpaceView>,
  page: ReturnType<typeof useSpacePage>,
) {
  await wrapper.setProps({ model: page.vm.value })
  await nextTick()
}

describe('Sprint 24 Pillar 3 — Space Page Coins & Likes Official Lazy Tabs', () => {
  beforeEach(() => {
    vi.useRealTimers()
  })

  afterEach(() => {
    vi.restoreAllMocks()
    document.body.innerHTML = ''
  })

  it('renders 6 symmetric tabs, enforces 0 pre-requests, lazy-loads & reuses cached coins/likes, filters blocklist, and opens videos', async () => {
    const { services, page, navigated } = await setupSpace('10001')
    const coinsSpy = vi.spyOn(services.space, 'coinedVideos')
    const likesSpy = vi.spyOn(services.space, 'likedVideos')

    await page.actions.load()
    // Strictly 0 requests before switching to coins / likes
    expect(coinsSpy).not.toHaveBeenCalled()
    expect(likesSpy).not.toHaveBeenCalled()

    const wrapper = mountSpaceView(page, services)
    try {
      expect(wrapper.get('.space-primary-tabs-wrap').attributes('data-no-pull-refresh')).toBe('true')
      const tabs = wrapper.findAll('.space-primary-tabs [role="tab"]')
      expect(tabs.map((t) => t.text())).toEqual(['投稿', '合集', '收藏', '动态', '投币', '点赞'])

      // Activate 投币 tab -> single RPC call, renders VideoTile grid with original author name
      page.actions.setTab('coins')
      await flushPromises()
      await syncView(wrapper, page)
      expect(coinsSpy).toHaveBeenCalledTimes(1)
      expect(coinsSpy).toHaveBeenCalledWith('10001')
      expect(likesSpy).not.toHaveBeenCalled()

      const coinsGrid = wrapper.get('[data-testid="space-coins-grid"]')
      const firstCard = page.vm.value.coins!.items[0]!
      expect(coinsGrid.text()).toContain(firstCard.title)
      expect(coinsGrid.text()).toContain(firstCard.authorName)

      // Opening a coined video remembers media preview & navigates to /video/:id
      page.actions.openVideo(firstCard.videoId)
      expect(navigated).toEqual([`/video/${encodeURIComponent(firstCard.videoId)}`])
      expect(useMediaStore().previews[firstCard.videoId]?.title).toBe(firstCard.title)

      // Activate 点赞 tab -> single RPC call
      page.actions.setTab('likes')
      await flushPromises()
      await syncView(wrapper, page)
      expect(likesSpy).toHaveBeenCalledTimes(1)
      expect(likesSpy).toHaveBeenCalledWith('10001')
      expect(wrapper.find('[data-testid="space-likes-grid"]').exists()).toBe(true)

      // Switching back to 投币 & 点赞 reuses session cache with 0 extra RPC calls
      page.actions.setTab('coins')
      await flushPromises()
      page.actions.setTab('likes')
      await flushPromises()
      expect(coinsSpy).toHaveBeenCalledTimes(1)
      expect(likesSpy).toHaveBeenCalledTimes(1)

      // Blocklist filtering hides blocked videos cleanly
      const blockedTarget = page.vm.value.likes!.items[0]!
      const updatedBlocklist = await services.blocklist.addKeyword({ pattern: blockedTarget.title, isRegex: false })
      useBlocklistStore().replace(updatedBlocklist)
      await nextTick()
      expect(page.vm.value.likes!.items.some((v) => v.videoId === blockedTarget.videoId)).toBe(false)
    } finally {
      wrapper.unmount()
    }
  })

  it('renders calm privacy-hidden cards (zero red alert, zero retry button) for 53013/privacyHidden responses', async () => {
    const { services, page } = await setupSpace('999999')
    await page.actions.load()
    const wrapper = mountSpaceView(page, services)

    try {
      // MockNativeTransport returns privacyHidden: true for mid=999999
      page.actions.setTab('coins')
      await flushPromises()
      await syncView(wrapper, page)

      const coinsPrivacy = wrapper.get('[data-testid="space-coins-privacy"]')
      expect(coinsPrivacy.text()).toContain('该用户已隐藏最近投币的视频')
      expect(coinsPrivacy.text()).toContain('受对方空间隐私设置保护')
      expect(wrapper.get('.videos-section').find('[role="alert"]').exists()).toBe(false)
      expect(coinsPrivacy.find('button').exists()).toBe(false)

      // Also verify SPACE_PRIVACY_RESTRICTED error fallback maps to calm privacy state on likes tab
      vi.spyOn(services.space, 'likedVideos').mockRejectedValueOnce(
        new AppError('SPACE_PRIVACY_RESTRICTED', false),
      )
      page.actions.setTab('likes')
      await flushPromises()
      await syncView(wrapper, page)

      const likesPrivacy = wrapper.get('[data-testid="space-likes-privacy"]')
      expect(likesPrivacy.text()).toContain('该用户已隐藏最近点赞的视频')
      expect(wrapper.get('.videos-section').find('[role="alert"]').exists()).toBe(false)
      expect(likesPrivacy.find('button').exists()).toBe(false)
    } finally {
      wrapper.unmount()
    }
  })

  it('renders calm empty state copy distinguishing self vs other user space', async () => {
    // Other user space
    const other = await setupSpace('10001')
    vi.spyOn(other.services.space, 'coinedVideos').mockResolvedValueOnce({
      mid: '10001',
      items: [],
      privacyHidden: false,
    })
    await other.page.actions.load()
    other.page.actions.setTab('coins')
    await flushPromises()
    const otherView = mountSpaceView(other.page, other.services)
    try {
      expect(otherView.get('[data-testid="space-coins-empty"]').text()).toContain('暂无公开的最近投币视频')
    } finally {
      otherView.unmount()
    }

    // Self space
    const self = await setupSpace('user-1')
    vi.spyOn(self.services.space, 'likedVideos').mockResolvedValueOnce({
      mid: 'user-1',
      items: [],
      privacyHidden: false,
    })
    await self.page.actions.load()
    self.page.actions.setTab('likes')
    await flushPromises()
    const selfView = mountSpaceView(self.page, self.services)
    try {
      expect(self.page.vm.value.isSelf).toBe(true)
      expect(selfView.get('[data-testid="space-likes-empty"]').text()).toContain('你近期还没有点赞记录')
    } finally {
      selfView.unmount()
    }
  })

  it('renders calm login prompt on -101/AUTH_REQUIRED, routes to /login, and auto-reloads active tab on auth change', async () => {
    const { services, authStore, page, navigated } = await setupSpace('10001', { authenticated: false })
    const coinsSpy = vi.spyOn(services.space, 'coinedVideos')
      .mockRejectedValueOnce(new AppError('AUTH_REQUIRED', false))

    await page.actions.load()
    page.actions.setTab('coins')
    await flushPromises()

    const wrapper = mountSpaceView(page, services)
    try {
      const loginCard = wrapper.get('[data-testid="space-coins-login"]')
      expect(loginCard.text()).toContain('登录后可查看最近投币的视频')
      expect(wrapper.get('.videos-section').find('[role="alert"]').exists()).toBe(false)

      await loginCard.get('button').trigger('click')
      expect(wrapper.emitted('goLogin')).toHaveLength(1)
      page.actions.goLogin()
      expect(navigated).toEqual(['/login'])

      // Logging in resets stale auth state and reloads active coins tab cleanly
      authStore.replace('authenticated', {
        userId: 'user-1',
        displayName: '喵春',
        avatarId: 'mock-avatar-1',
      })
      await flushPromises()
      await syncView(wrapper, page)
      expect(coinsSpy).toHaveBeenCalledTimes(2)
      expect(wrapper.find('[data-testid="space-coins-grid"]').exists()).toBe(true)
    } finally {
      wrapper.unmount()
    }
  })

  it('humanizes network errors without raw API code leaks and recovers cleanly on retry', async () => {
    const { services, page } = await setupSpace('10001')
    const likesSpy = vi.spyOn(services.space, 'likedVideos')
      .mockRejectedValueOnce(new Error('Bilibili returned API code -352: risk control'))

    await page.actions.load()
    page.actions.setTab('likes')
    await flushPromises()

    const wrapper = mountSpaceView(page, services)
    try {
      const errBox = wrapper.get('[data-testid="space-likes-error"]')
      expect(errBox.text()).not.toContain('Bilibili returned API code')
      expect(errBox.text()).not.toContain('-352')

      await errBox.get('button').trigger('click')
      expect(wrapper.emitted('retryLikes')).toHaveLength(1)
      await page.actions.retryLikes()
      await syncView(wrapper, page)
      expect(likesSpy).toHaveBeenCalledTimes(2)
      expect(wrapper.find('[data-testid="space-likes-grid"]').exists()).toBe(true)
    } finally {
      wrapper.unmount()
    }
  })

  it('discards stale cross-mid responses and supports ?tab=coins and ?tab=likes deep links', async () => {
    expect(parseSpaceTab('coins')).toBe('coins')
    expect(parseSpaceTab('likes')).toBe('likes')
    expect(parseSpaceTab('unknown')).toBeNull()

    // 1. Cross-mid race protection
    const { services, mid, page } = await setupSpace('10001')
    let resolveSlow: ((page: SpaceVideoCollectionPage) => void) | null = null
    vi.spyOn(services.space, 'coinedVideos').mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          resolveSlow = resolve
        }),
    )

    await page.actions.load()
    page.actions.setTab('coins')
    expect(page.vm.value.coins!.status).toBe('loading')

    // Switch UP before 10001 response arrives -> resets cleanly back to videos & idle
    mid.value = '10002'
    await nextTick()
    expect(page.vm.value.activeTab).toBe('videos')
    expect(page.vm.value.coins!.status).toBe('idle')

    // Late 10001 response MUST be discarded (zero contamination!)
    resolveSlow!({
      mid: '10001',
      items: [],
      privacyHidden: true,
    })
    await flushPromises()
    expect(page.vm.value.coins!.status).toBe('idle')
    expect(page.vm.value.coins!.privacyHidden).toBe(false)

    // 2. Deep-link ?tab=likes via SpacePage index.vue
    const likesSpy = vi.spyOn(services.space, 'likedVideos')
    const coinsSpy = vi.spyOn(services.space, 'coinedVideos')
    likesSpy.mockClear()
    coinsSpy.mockClear()
    const router = createRouter({
      history: createMemoryHistory(),
      routes: [
        { path: '/space/:mid', component: SpacePage, props: true },
        { path: '/video/:videoId', component: { template: '<div />' } },
        { path: '/login', component: { template: '<div />' } },
      ],
    })
    await router.push('/space/10001?tab=likes')
    await router.isReady()

    const pageWrapper = mount(SpacePage, {
      props: { mid: '10001' },
      global: {
        plugins: [router],
        provide: { [SERVICES_KEY as symbol]: services },
      },
    })
    try {
      await flushPromises()
      expect(likesSpy).toHaveBeenCalledWith('10001')
      expect(coinsSpy).not.toHaveBeenCalled()
      expect(pageWrapper.find('[data-testid="space-likes-grid"]').exists()).toBe(true)
    } finally {
      pageWrapper.unmount()
    }
  })
})
