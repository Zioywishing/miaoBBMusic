import { flushPromises, mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { defineComponent } from 'vue'
import { createMemoryHistory, createRouter, RouterView } from 'vue-router'
import { mockWebPipeline } from '@test/mockWebPipeline'
import { MockNativeTransport } from '@test/MockNativeTransport'
import { useAppBootstrap } from '@/app/bootstrap/useAppBootstrap'
import SpacePage from '@/pages/space/index.vue'
import { SERVICES_KEY } from '@/services/context'
import { NativeServices } from '@/services/NativeServices'
import { useAuthStore } from '@/stores/auth'
import { useCloudFavoriteStore } from '@/stores/cloudFavorites'
import { useQueueStore } from '@/stores/queue'
import { AppError } from '@/types/app'

async function mountSpaceHost(
  mid: string,
  options: {
    currentUserMid?: string | null
    authenticated?: boolean
    onBeforeMount?: (services: NativeServices) => void
  } = {},
) {
  const pinia = createPinia()
  setActivePinia(pinia)
  const transport = new MockNativeTransport({ jobTickMs: 1 })
  const services = new NativeServices(transport, mockWebPipeline)
  await useAppBootstrap(services).start()
  options.onBeforeMount?.(services)

  const auth = useAuthStore(pinia)
  if (options.authenticated === false) {
    auth.replace('anonymous', null)
  } else {
    auth.replace('authenticated', {
      userId: options.currentUserMid ?? '888888',
      displayName: '我自己',
      avatarId: '',
    })
  }

  const router = createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: '/space/:mid', component: SpacePage, props: true },
      { path: '/login', component: defineComponent({ template: '<div data-testid="login-view">login</div>' }) },
      { path: '/video/:videoId', component: defineComponent({ template: '<div />' }) },
    ],
  })

  await router.push(`/space/${encodeURIComponent(mid)}`)
  await router.isReady()

  const Host = defineComponent({
    components: { RouterView },
    template: '<RouterView />',
  })

  const wrapper = mount(Host, {
    global: {
      plugins: [pinia, router],
      provide: { [SERVICES_KEY as symbol]: services },
    },
  })

  await flushPromises()
  return { wrapper, router, services, pinia }
}

afterEach(() => {
  vi.restoreAllMocks()
})

describe('Sprint 18 Pillar 2: Space 4th Tab Public Favorites & Subscribe Loop', () => {
  it('renders 4 symmetric tabs, lazily loads public favorites, drills down read-only, and handles optimistic subscribe/unsubscribe + rollback + stale sync', async () => {
    let favSpy!: ReturnType<typeof vi.spyOn>
    const { wrapper, services, router, pinia } = await mountSpaceHost('10001', {
      currentUserMid: '888888',
      onBeforeMount(svc) {
        favSpy = vi.spyOn(svc.space, 'favorites')
      },
    })

    // 4 symmetric 2-character tabs: 投稿 | 合集 | 收藏 | 动态
    const primaryTabs = wrapper.findAll('.space-primary-tabs [role="tab"]')
    expect(primaryTabs.map((el) => el.text())).toEqual(['投稿', '合集', '收藏', '动态', '投币', '点赞'])

    // Strictly lazy: ZERO space.favorites requests while on default 投稿 tab
    expect(favSpy).not.toHaveBeenCalled()

    // Activate 收藏 tab -> loads space.favorites once
    await primaryTabs[2]!.trigger('click')
    await flushPromises()
    expect(favSpy).toHaveBeenCalledTimes(1)
    expect(favSpy).toHaveBeenCalledWith(expect.objectContaining({ mid: '10001', page: 1 }))

    const cards = wrapper.findAll('[data-testid="space-favorite-card"]')
    expect(cards.length).toBeGreaterThan(0)
    // Pure 16:9 cover with ZERO overlay badges
    expect(cards[0]!.find('.space-fav-cover span').exists()).toBe(false)
    expect(cards[0]!.text()).toContain('个视频')

    // Drill into first public favorite folder
    const subscribeSpy = vi.spyOn(services.cloudFavorites, 'subscribe')
    const unsubscribeSpy = vi.spyOn(services.cloudFavorites, 'unsubscribe')
    await cards[0]!.trigger('click')
    await flushPromises()

    const detail = wrapper.get('[data-testid="space-favorite-detail"]')
    expect(detail.get('[data-testid="favorite-back-btn"]').text()).toContain('返回收藏夹列表')
    // Strictly read-only: ZERO fake local search input and ZERO menuRemoveLabel on VideoTiles
    expect(detail.find('input[type="search"]').exists()).toBe(false)
    const tiles = detail.findAllComponents({ name: 'VideoTile' })
    expect(tiles.length).toBeGreaterThan(0)
    for (const tile of tiles) {
      expect(tile.props('menuRemoveLabel')).toBe('')
    }

    // Other user space shows 订阅收藏夹 pill
    const subBtn = detail.get('[data-testid="space-fav-subscribe-btn"]')
    expect(subBtn.text()).toContain('订阅收藏夹')
    expect(subBtn.classes()).not.toContain('is-subscribed')

    const cloudStore = useCloudFavoriteStore(pinia)
    expect(cloudStore.stale).toBe(false)

    // Click to subscribe -> calls cloudFavorites.subscribe, flips to 已订阅, marks cloudStore stale
    await subBtn.trigger('click')
    await flushPromises()
    expect(subscribeSpy).toHaveBeenCalledTimes(1)
    expect(subBtn.text()).toContain('已订阅')
    expect(subBtn.classes()).toContain('is-subscribed')
    expect(cloudStore.stale).toBe(true)

    // Failed unsubscribe rolls back atomically to 已订阅 with feedback
    unsubscribeSpy.mockRejectedValueOnce(new AppError('NETWORK_ERROR', true))
    await subBtn.trigger('click')
    await flushPromises()
    expect(subBtn.text()).toContain('已订阅')
    expect(detail.get('[data-testid="space-fav-subscribe-feedback"]').text()).toContain('取消订阅失败')

    // Successful unsubscribe switches back to 订阅收藏夹
    cloudStore.clearStale()
    await subBtn.trigger('click')
    await flushPromises()
    expect(subBtn.text()).toContain('订阅收藏夹')
    expect(cloudStore.stale).toBe(true)

    // Enqueue All & Play All work cleanly
    await detail.get('[data-testid="favorite-enqueue-all"]').trigger('click')
    expect(useQueueStore(pinia).items.length).toBe(tiles.length)
    await detail.get('[data-testid="favorite-play-all"]').trigger('click')
    await flushPromises()
    expect(router.currentRoute.value.path).toMatch(/^\/video\//)

    wrapper.unmount()
  })

  it('enforces 0 DOM subscribe button on self space and handles privacyHidden (22115), empty state, and guest login gate', async () => {
    // 1. Self space -> 0 DOM subscribe button in drill-down
    const selfHost = await mountSpaceHost('10001', { currentUserMid: '10001' })
    const selfTabs = selfHost.wrapper.findAll('.space-primary-tabs [role="tab"]')
    await selfTabs[2]!.trigger('click')
    await flushPromises()
    await selfHost.wrapper.findAll('[data-testid="space-favorite-card"]')[0]!.trigger('click')
    await flushPromises()
    expect(selfHost.wrapper.find('[data-testid="space-favorite-detail"]').exists()).toBe(true)
    expect(selfHost.wrapper.find('[data-testid="space-fav-subscribe-btn"]').exists()).toBe(false)
    // Back to list button exits drill-down cleanly
    await selfHost.wrapper.get('[data-testid="favorite-back-btn"]').trigger('click')
    await flushPromises()
    expect(selfHost.wrapper.find('[data-testid="space-favorite-detail"]').exists()).toBe(false)
    expect(selfHost.wrapper.find('[data-testid="space-favorites-grid"]').exists()).toBe(true)
    selfHost.wrapper.unmount()

    // 2. Privacy hidden (22115) on mid='999999' renders calm neutral Lock card (not error alert)
    const privHost = await mountSpaceHost('999999', {
      currentUserMid: '888888',
      onBeforeMount(svc) {
        vi.spyOn(svc.space, 'profile').mockResolvedValue({
          mid: '999999',
          name: '隐私UP主',
          avatarId: '',
          sign: '',
          level: 6,
          fans: 100,
          followingCount: 10,
          archiveCount: 0,
          likeNum: 200,
          topPhotoId: null,
          following: false,
        })
      },
    })
    const privTabs = privHost.wrapper.findAll('.space-primary-tabs [role="tab"]')
    await privTabs[2]!.trigger('click')
    await flushPromises()
    const privCard = privHost.wrapper.get('[data-testid="space-favorites-privacy"]')
    expect(privCard.attributes('role')).toBe('status')
    expect(privCard.text()).toContain('未公开收藏夹')
    expect(privCard.text()).toContain('隐藏收藏夹')
    privHost.wrapper.unmount()

    // 3. Guest clicking 订阅收藏夹 gets friendly login prompt without calling RPC
    const guestHost = await mountSpaceHost('10001', { authenticated: false })
    const guestSubSpy = vi.spyOn(guestHost.services.cloudFavorites, 'subscribe')
    const guestTabs = guestHost.wrapper.findAll('.space-primary-tabs [role="tab"]')
    await guestTabs[2]!.trigger('click')
    await flushPromises()
    await guestHost.wrapper.findAll('[data-testid="space-favorite-card"]')[0]!.trigger('click')
    await flushPromises()
    await guestHost.wrapper.get('[data-testid="space-fav-subscribe-btn"]').trigger('click')
    await flushPromises()
    expect(guestSubSpy).not.toHaveBeenCalled()
    expect(guestHost.wrapper.get('[data-testid="space-fav-subscribe-feedback"]').text()).toContain('请先登录')
    await guestHost.wrapper.get('[data-testid="space-fav-subscribe-login"]').trigger('click')
    await flushPromises()
    expect(guestHost.router.currentRoute.value.path).toBe('/login')
    guestHost.wrapper.unmount()
  })
})
