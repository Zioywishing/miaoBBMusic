import { flushPromises, mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { mockWebPipeline } from '@test/mockWebPipeline'
import { MockNativeTransport } from '@test/MockNativeTransport'
import CloudFavoritesView from '@/pages/favorites/components/CloudFavoritesView.vue'
import { useCloudFavoritesPage } from '@/pages/favorites/hooks/useCloudFavoritesPage'
import { SERVICES_KEY } from '@/services/context'
import { NativeServices } from '@/services/NativeServices'
import { useAuthStore } from '@/stores/auth'
import { useCloudFavoriteStore } from '@/stores/cloudFavorites'
import type { CloudFavoriteResourcesPageModel } from '@/types/cloudFavorites'

function createCloudContext(authenticated = true) {
  const pinia = createPinia()
  setActivePinia(pinia)
  const transport = new MockNativeTransport({ jobTickMs: 1 })
  const services = new NativeServices(transport, mockWebPipeline)
  const authStore = useAuthStore(pinia)
  const cloudStore = useCloudFavoriteStore(pinia)

  if (authenticated) {
    authStore.replace('authenticated', {
      userId: 'user-1',
      displayName: '喵春',
      avatarId: 'mock-avatar-1',
    })
  } else {
    authStore.replace('anonymous', null)
  }

  return { pinia, transport, services, authStore, cloudStore }
}

describe('Sprint 24 Pillar 1: Cloud Favorites server-side sorting (mtime | view | pubtime)', () => {
  afterEach(() => {
    vi.useRealTimers()
    vi.restoreAllMocks()
    document.body.innerHTML = ''
  })

  it('switches mtime -> view -> pubtime with keyword stacking, pagination preservation, and folder/logout reset', async () => {
    vi.useFakeTimers()
    const { services, authStore, cloudStore } = createCloudContext(true)
    const resourcesSpy = vi.spyOn(services.cloudFavorites, 'resources')
    const page = useCloudFavoritesPage(services, vi.fn())

    await page.actions.loadFolders()
    expect(page.vm.value.sortOrder).toBe('mtime')
    expect(page.vm.value.showSort).toBe(true)

    const folderId = page.vm.value.selectedFolderId!
    expect(resourcesSpy).toHaveBeenLastCalledWith(
      expect.objectContaining({ folderId, page: 1, order: 'mtime' }),
    )

    // Switch to view sort
    await page.actions.setSortOrder('view')
    expect(page.vm.value.sortOrder).toBe('view')
    expect(resourcesSpy).toHaveBeenLastCalledWith(
      expect.objectContaining({ folderId, page: 1, order: 'view' }),
    )

    // Stack search keyword + pubtime sort (must keep searchQuery intact!)
    page.actions.setSearchQuery('现场')
    await vi.advanceTimersByTimeAsync(260)
    await flushPromises()
    expect(resourcesSpy).toHaveBeenLastCalledWith(
      expect.objectContaining({ folderId, page: 1, keyword: '现场', order: 'view' }),
    )

    await page.actions.setSortOrder('pubtime')
    expect(page.vm.value.sortOrder).toBe('pubtime')
    expect(page.vm.value.searchQuery).toBe('现场')
    expect(resourcesSpy).toHaveBeenLastCalledWith(
      expect.objectContaining({ folderId, page: 1, keyword: '现场', order: 'pubtime' }),
    )

    // Load more page 2 preserves pubtime sort order
    const bucket = cloudStore.bucket(folderId)
    if (bucket) {
      bucket.hasMore = true
      bucket.status = 'ready'
    }
    await page.actions.loadMore()
    expect(resourcesSpy).toHaveBeenLastCalledWith(
      expect.objectContaining({ folderId, page: 2, keyword: '现场', order: 'pubtime' }),
    )

    // Switching folder resets sortOrder back to mtime
    const otherFolder = page.vm.value.folders.find((f) => f.id !== folderId)!
    await page.actions.selectFolder(otherFolder.id)
    expect(page.vm.value.sortOrder).toBe('mtime')
    expect(resourcesSpy).toHaveBeenLastCalledWith(
      expect.objectContaining({ folderId: otherFolder.id, page: 1, order: 'mtime' }),
    )

    // Logout resets sortOrder to mtime
    await page.actions.setSortOrder('view')
    expect(page.vm.value.sortOrder).toBe('view')
    authStore.replace('anonymous', null)
    await flushPromises()
    expect(page.vm.value.sortOrder).toBe('mtime')
    expect(page.vm.value.showSort).toBe(false)
  })

  it('discards stale out-of-order sort responses when switching quickly', async () => {
    const { services } = createCloudContext(true)
    const page = useCloudFavoritesPage(services, vi.fn())
    await page.actions.loadFolders()
    const folderId = page.vm.value.selectedFolderId!

    let resolveView!: (value: CloudFavoriteResourcesPageModel) => void
    let resolvePubtime!: (value: CloudFavoriteResourcesPageModel) => void

    const spy = vi.spyOn(services.cloudFavorites, 'resources')
    spy.mockImplementationOnce(
      () => new Promise<CloudFavoriteResourcesPageModel>((resolve) => { resolveView = resolve }),
    )
    spy.mockImplementationOnce(
      () => new Promise<CloudFavoriteResourcesPageModel>((resolve) => { resolvePubtime = resolve }),
    )

    const pView = page.actions.setSortOrder('view')
    const pPubtime = page.actions.setSortOrder('pubtime')

    // Latest pubtime response resolves FIRST
    resolvePubtime({
      folderId,
      title: '默认收藏夹',
      coverId: null,
      mediaCount: 1,
      items: [
        {
          videoId: 'BV1NEWEST01',
          bvid: 'BV1NEWEST01',
          aid: 501,
          title: '最新投稿置顶视频',
          authorName: '音乐现场',
          coverId: 'mock-cover-1',
          durationMs: 180_000,
          plays: 1000,
          tone: 'slate',
          invalid: false,
        },
      ],
      page: 1,
      pageSize: 20,
      hasMore: false,
    })
    await pPubtime

    // Stale view response resolves LATER -> must be ignored!
    resolveView({
      folderId,
      title: '默认收藏夹',
      coverId: null,
      mediaCount: 1,
      items: [
        {
          videoId: 'BV1STALE001',
          bvid: 'BV1STALE001',
          aid: 502,
          title: '过期最多播放响应',
          authorName: '音乐现场',
          coverId: 'mock-cover-2',
          durationMs: 180_000,
          plays: 999999,
          tone: 'slate',
          invalid: false,
        },
      ],
      page: 1,
      pageSize: 20,
      hasMore: false,
    })
    await pView

    expect(page.vm.value.sortOrder).toBe('pubtime')
    expect(page.vm.value.videos.map((v) => v.bvid)).toEqual(['BV1NEWEST01'])
  })

  it('enforces strict 0 DOM when unauthenticated or empty folder, and emits sortChange on populated folder', async () => {
    const { pinia, services, cloudStore } = createCloudContext(true)
    const page = useCloudFavoritesPage(services, vi.fn())
    await page.actions.loadFolders()

    // 1. Populated folder renders cloud-fav-sort with 3 options
    const wrapper = mount(CloudFavoritesView, {
      props: { model: page.vm.value },
      global: {
        plugins: [pinia],
        provide: { [SERVICES_KEY as symbol]: services },
      },
    })
    const sortTabs = wrapper.get('[data-testid="cloud-fav-sort"]')
    expect(sortTabs.text()).toContain('最近收藏')
    expect(sortTabs.text()).toContain('最多播放')
    expect(sortTabs.text()).toContain('最新投稿')

    const viewBtn = sortTabs.findAll('button').find((btn) => btn.text().includes('最多播放'))!
    await viewBtn.trigger('click')
    expect(wrapper.emitted('sortChange')).toEqual([['view']])
    wrapper.unmount()

    // 2. Empty folder (mediaCount === 0, no keyword) -> strictly 0 DOM
    cloudStore.setFolders('user-1', [
      {
        id: 9901,
        fid: 99,
        mid: 'user-1',
        title: '空收藏夹',
        coverId: null,
        mediaCount: 0,
        attr: 0,
        isPrivate: false,
        isDefault: false,
        favState: false,
        ownership: 'created',
      },
    ])
    const emptyWrapper = mount(CloudFavoritesView, {
      props: { model: page.vm.value },
      global: {
        plugins: [pinia],
        provide: { [SERVICES_KEY as symbol]: services },
      },
    })
    expect(emptyWrapper.find('[data-testid="cloud-fav-sort"]').exists()).toBe(false)
    emptyWrapper.unmount()

    // 3. Unauthenticated -> strictly 0 DOM
    const anonCtx = createCloudContext(false)
    const anonPage = useCloudFavoritesPage(anonCtx.services, vi.fn())
    const anonWrapper = mount(CloudFavoritesView, {
      props: { model: anonPage.vm.value },
      global: {
        plugins: [anonCtx.pinia],
        provide: { [SERVICES_KEY as symbol]: anonCtx.services },
      },
    })
    expect(anonWrapper.find('[data-testid="cloud-fav-sort"]').exists()).toBe(false)
    anonWrapper.unmount()
  })
})
