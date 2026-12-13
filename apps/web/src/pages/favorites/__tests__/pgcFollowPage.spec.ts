import { nextTick } from 'vue'
import { mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { createMemoryHistory, createRouter } from 'vue-router'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { MockNativeTransport } from '@test/MockNativeTransport'
import { mockWebPipeline } from '@test/mockWebPipeline'
import { useAppBootstrap } from '@/app/bootstrap/useAppBootstrap'
import VideoInteractBar from '@/components/video/VideoInteractBar.vue'
import PgcFollowView from '@/pages/favorites/components/PgcFollowView.vue'
import { usePgcFollowPage } from '@/pages/favorites/hooks/usePgcFollowPage'
import FavoritesPage from '@/pages/favorites/index.vue'
import { NativeServices } from '@/services/NativeServices'
import { SERVICES_KEY } from '@/services/context'
import { useAuthStore } from '@/stores/auth'
import { useMediaStore } from '@/stores/media'
import { usePgcFollowStore } from '@/stores/pgcFollow'
import type { PgcFollowItem } from '@/types/pgcFollow'

async function createAuthedServices() {
  const transport = new MockNativeTransport({ jobTickMs: 1 })
  const services = new NativeServices(transport, mockWebPipeline)
  await useAppBootstrap(services).start()
  return { transport, services }
}

function makeFollowItem(overrides: Partial<PgcFollowItem> = {}): PgcFollowItem {
  return {
    seasonId: overrides.seasonId ?? 23850,
    mediaId: overrides.mediaId ?? 100850,
    title: overrides.title ?? '经典番剧',
    coverId: overrides.coverId ?? 'mock-cover-2',
    seasonType: overrides.seasonType ?? 1,
    seasonTypeName: overrides.seasonTypeName ?? '番剧',
    areas: overrides.areas ?? ['日本'],
    badge: overrides.badge ?? '会员',
    isFinish: overrides.isFinish ?? true,
    totalCount: overrides.totalCount ?? 12,
    indexShow: overrides.indexShow ?? '全12话',
    progress: overrides.progress ?? '看到第3话 05:12',
    firstEpId: overrides.firstEpId ?? 199612,
  }
}

describe('Sprint 16 Pillar 2 — PGC Follow List (追番追剧) & Cross-Page Sync', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
  })

  afterEach(() => {
    vi.restoreAllMocks()
    vi.useRealTimers()
  })

  it('renders 4 compact tabs in FavoritesPage, supports ?tab=pgc-follow and ?tab=bangumi, and lazy-loads only on tab activation', async () => {
    const { services } = await createAuthedServices()
    const followListSpy = vi.spyOn(services.pgc, 'followList')

    const router = createRouter({
      history: createMemoryHistory(),
      routes: [
        { path: '/favorites', component: FavoritesPage },
        { path: '/video/:videoId', component: { template: '<div />' } },
        { path: '/search', component: { template: '<div />' } },
        { path: '/login', component: { template: '<div />' } },
      ],
    })
    await router.push('/favorites')
    await router.isReady()

    const wrapper = mount(FavoritesPage, {
      global: {
        plugins: [router],
        provide: { [SERVICES_KEY as symbol]: services },
      },
    })
    try {
      const tabs = wrapper.findAll('[role="tab"]').map((el) => el.text().trim())
      expect(tabs).toEqual(['本地收藏', 'B 站收藏', '稍后再看', '追番追剧'])
      // Lazy-load discipline: 0 calls while on default 本地收藏 tab
      expect(followListSpy).not.toHaveBeenCalled()

      // Legacy alias ?tab=bangumi activates pgc-follow seamlessly
      await router.push('/favorites?tab=bangumi')
      await vi.waitFor(() => {
        expect(followListSpy).toHaveBeenCalledWith({ followType: 1, page: 1, pageSize: 15 })
        expect(wrapper.findAll('[data-testid="pgc-follow-card"]')).toHaveLength(2)
      })
      expect(wrapper.find('[data-testid="pgc-follow-toolbar"]').exists()).toBe(true)

      // Zero fake local search input & zero retro "加载更多" button
      expect(wrapper.find('.pgc-follow-page input').exists()).toBe(false)
      expect(wrapper.find('.pgc-follow-page').text()).not.toContain('加载更多')
    } finally {
      wrapper.unmount()
    }
  })

  it('shows login gate when unauthenticated and routes to /login on CTA click', async () => {
    const { services } = await createAuthedServices()
    const authStore = useAuthStore()
    authStore.replace('anonymous', null)

    const navigated: string[] = []
    const page = usePgcFollowPage(services, (path) => navigated.push(path))
    await page.actions.ensureLoaded()

    const wrapper = mount(PgcFollowView, {
      props: {
        model: page.vm.value,
        refreshHandler: page.actions.refresh,
      },
    })
    try {
      expect(wrapper.find('[data-testid="pgc-follow-login-gate"]').exists()).toBe(true)
      expect(wrapper.text()).toContain('未登录 B 站账号')
      await wrapper.get('[data-testid="pgc-follow-login-gate"] .login-cta').trigger('click')
      expect(wrapper.emitted('goLogin')).toHaveLength(1)
      page.actions.goLogin()
      expect(navigated).toEqual(['/login'])
    } finally {
      wrapper.unmount()
    }
  })

  it('switches cleanly between 追番 (type=1) and 追剧 (type=2), navigates to /video/ss<seasonId>, and remembers media preview', async () => {
    const { services } = await createAuthedServices()
    const navigated: string[] = []
    const page = usePgcFollowPage(services, (path) => navigated.push(path))
    const mediaStore = useMediaStore()

    await page.actions.ensureLoaded()
    expect(page.vm.value.followType).toBe(1)
    expect(page.vm.value.total).toBe(2)
    expect(page.vm.value.items.map((item) => item.title)).toEqual(['经典番剧', '凡人修仙传'])
    expect(page.vm.value.items[0]!.metaLabel).toBe('番剧 · 全12话')
    expect(page.vm.value.items[0]!.progressLabel).toBe('看到第3话 05:12')

    // Switch to 追剧 (type=2)
    page.actions.selectType(2)
    await vi.waitFor(() => {
      expect(page.vm.value.status).toBe('ready')
      expect(page.vm.value.followType).toBe(2)
    })
    expect(page.vm.value.total).toBe(1)
    expect(page.vm.value.items[0]!.title).toBe('人生一串')
    expect(page.vm.value.items[0]!.metaLabel).toBe('纪录片 · 全6集')
    expect(page.vm.value.items[0]!.progressLabel).toBe('看到第2集 12:34')

    // Render view & click card -> emits openSeason(24439) -> navigates to /video/ss24439
    const wrapper = mount(PgcFollowView, {
      props: {
        model: page.vm.value,
        refreshHandler: page.actions.refresh,
      },
      attachTo: document.body,
    })
    try {
      // Clicking ··· menu button must NOT trigger openSeason navigation
      await wrapper.get('.pgc-follow-menu-wrap button[aria-label="更多操作"]').trigger('click')
      expect(wrapper.emitted('openSeason')).toBeUndefined()
      expect(wrapper.get('[data-testid="pgc-unfollow-btn"]').text()).toContain('取消追剧')

      // Clicking card opens /video/ss24439
      await wrapper.get('[data-testid="pgc-follow-card"]').trigger('click')
      expect(wrapper.emitted('openSeason')).toEqual([[24439]])
      page.actions.openSeason(24439)
      expect(navigated).toEqual(['/video/ss24439'])
      expect(mediaStore.previews['ss24439']).toMatchObject({
        mediaKey: 'ss24439',
        title: '人生一串',
        coverUrl: 'mock-cover-1',
      })
    } finally {
      wrapper.unmount()
    }
  })

  it('performs optimistic unfollow and atomically rolls back item, index, and total on server failure', async () => {
    const { services } = await createAuthedServices()
    const page = usePgcFollowPage(services, () => undefined)
    await page.actions.ensureLoaded()
    expect(page.vm.value.items.map((i) => i.seasonId)).toEqual([23850, 28747])
    expect(page.vm.value.total).toBe(2)

    // 1. Failure rollback: restores item to exact index 0 and total = 2 + surfaces actionError
    const followSpy = vi.spyOn(services.pgc, 'follow').mockRejectedValueOnce(new Error('NETWORK_DOWN'))
    await page.actions.unfollow(23850)
    expect(followSpy).toHaveBeenCalledWith({ seasonId: 23850, follow: false })
    expect(page.vm.value.items.map((i) => i.seasonId)).toEqual([23850, 28747])
    expect(page.vm.value.total).toBe(2)
    expect(page.vm.value.actionError).toContain('取消追番失败')

    // 2. Success: removes item optimistically, updates total, and shows subtle notice
    followSpy.mockResolvedValueOnce({ seasonId: 23850, following: false })
    await page.actions.unfollow(23850)
    expect(page.vm.value.items.map((i) => i.seasonId)).toEqual([28747])
    expect(page.vm.value.total).toBe(1)
    expect(page.vm.value.actionError).toBeNull()
    expect(page.vm.value.notice).toBe('已取消追番')
  })

  it('supports true multi-page infinite scroll append with deduplication and inline retry on page-2 error', async () => {
    const { services } = await createAuthedServices()
    const listSpy = vi.spyOn(services.pgc, 'followList')
    listSpy
      .mockResolvedValueOnce({
        followType: 1,
        items: [makeFollowItem({ seasonId: 101, title: '第一页番剧' })],
        page: 1,
        pageSize: 1,
        total: 2,
        hasMore: true,
      })
      .mockRejectedValueOnce(new Error('TIMEOUT'))
      .mockResolvedValueOnce({
        followType: 1,
        items: [
          makeFollowItem({ seasonId: 101, title: '第一页番剧' }), // duplicate should be deduped
          makeFollowItem({ seasonId: 102, title: '第二页番剧', progress: '' }),
        ],
        page: 2,
        pageSize: 1,
        total: 2,
        hasMore: false,
      })

    const page = usePgcFollowPage(services, () => undefined)
    await page.actions.ensureLoaded()
    expect(page.vm.value.items).toHaveLength(1)
    expect(page.vm.value.hasMore).toBe(true)

    // Page 2 fails -> keeps page 1 items intact & exposes loadMoreError
    await page.actions.loadMore()
    expect(page.vm.value.items).toHaveLength(1)
    expect(page.vm.value.loadMoreError).toBeTruthy()

    // Retry page 2 succeeds -> appends deduped item with "尚未观看" fallback
    await page.actions.loadMore()
    expect(page.vm.value.loadMoreError).toBeNull()
    expect(page.vm.value.hasMore).toBe(false)
    expect(page.vm.value.items.map((i) => i.seasonId)).toEqual([101, 102])
    expect(page.vm.value.items[1]!.progressLabel).toBe('尚未观看')
    expect(page.vm.value.items[1]!.hasProgress).toBe(false)
  })

  it('renders empty state and routes 去搜索发现 to /search?tab=bangumi or /search?tab=ft', async () => {
    const { services } = await createAuthedServices()
    vi.spyOn(services.pgc, 'followList').mockImplementation(async (input = {}) => ({
      followType: input.followType ?? 1,
      items: [],
      page: 1,
      pageSize: 15,
      total: 0,
      hasMore: false,
    }))

    const navigated: string[] = []
    const page = usePgcFollowPage(services, (path) => navigated.push(path))
    await page.actions.ensureLoaded()

    const wrapper = mount(PgcFollowView, {
      props: {
        model: page.vm.value,
        refreshHandler: page.actions.refresh,
      },
    })
    try {
      expect(wrapper.get('[data-testid="pgc-follow-empty"]').text()).toContain('还没有追番记录')
      await wrapper.get('[data-testid="pgc-discover-btn"]').trigger('click')
      expect(wrapper.emitted('goDiscover')).toHaveLength(1)
      page.actions.goDiscover()
      expect(navigated[0]).toBe('/search?tab=bangumi')

      // Switch to 追剧 empty state -> /search?tab=ft
      page.actions.selectType(2)
      await vi.waitFor(() => {
        expect(page.vm.value.followType).toBe(2)
        expect(page.vm.value.status).toBe('empty')
      })
      await wrapper.setProps({ model: page.vm.value })
      expect(wrapper.get('[data-testid="pgc-follow-empty"]').text()).toContain('还没有追剧记录')
      page.actions.goDiscover()
      expect(navigated[1]).toBe('/search?tab=ft')
    } finally {
      wrapper.unmount()
    }
  })

  it('syncs cross-page state: VideoInteractBar PGC follow marks pgcFollowStore stale and triggers auto-refresh on return', async () => {
    const { services } = await createAuthedServices()
    const pgcFollowStore = usePgcFollowStore()
    const followListSpy = vi.spyOn(services.pgc, 'followList')

    // 1. Pre-load both buckets on Favorites -> 追番追剧
    const page = usePgcFollowPage(services, () => undefined)
    await page.actions.ensureLoaded()
    page.actions.selectType(2)
    await vi.waitFor(() => expect(page.vm.value.status).toBe('ready'))
    expect(followListSpy).toHaveBeenCalledTimes(2)
    expect(pgcFollowStore.stale).toBe(false)

    // Subsequent ensureLoaded without stale hits cache (no extra network call)
    await page.actions.ensureLoaded()
    expect(followListSpy).toHaveBeenCalledTimes(2)

    // 2. User toggles 追剧 on Watch Page via VideoInteractBar
    const bar = mount(VideoInteractBar, {
      props: {
        videoId: 'ep216794',
        authorName: '哔哩哔哩纪录片',
        alreadyFavorite: false,
        pgc: {
          seasonId: 24439,
          epId: 216794,
          mediaId: 102392,
          seasonType: 3,
          seasonTitle: '人生一串',
          epTitle: '第1集 无肉不欢',
          badge: null,
          publishStatus: '已完结',
          ratingScore: '9.8',
          following: false,
          isPreview: false,
          canInteract: true,
        },
      },
      global: {
        provide: { [SERVICES_KEY as symbol]: services },
      },
    })
    try {
      const followBtn = bar.get('[data-testid="pgc-follow-btn"]')
      await followBtn.trigger('click')
      await vi.waitFor(() => {
        expect(pgcFollowStore.stale).toBe(true)
      })
      expect(pgcFollowStore.staleTypes[1]).toBe(true)
      expect(pgcFollowStore.staleTypes[2]).toBe(true)

      // 3. Returning to Favorites -> 追番追剧 calls ensureLoaded() -> auto-refreshes active bucket (type=2)
      await page.actions.ensureLoaded()
      expect(followListSpy).toHaveBeenCalledTimes(3)
      expect(pgcFollowStore.staleTypes[2]).toBe(false)
      // Other bucket (type=1) stays stale until user switches to it!
      expect(pgcFollowStore.staleTypes[1]).toBe(true)

      page.actions.selectType(1)
      await vi.waitFor(() => {
        expect(followListSpy).toHaveBeenCalledTimes(4)
        expect(pgcFollowStore.stale).toBe(false)
      })
    } finally {
      bar.unmount()
    }
  })
})
