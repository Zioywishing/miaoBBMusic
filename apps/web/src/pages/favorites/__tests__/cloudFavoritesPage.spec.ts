import { mockWebPipeline } from '@test/mockWebPipeline'
import { MockNativeTransport } from '@test/MockNativeTransport'
import { mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { useAppBootstrap } from '@/app/bootstrap/useAppBootstrap'
import CloudFavoritesView from '@/pages/favorites/components/CloudFavoritesView.vue'
import FavoritesPageView from '@/pages/favorites/components/FavoritesPageView.vue'
import WatchLaterView from '@/pages/favorites/components/WatchLaterView.vue'
import { useCloudFavoritesPage } from '@/pages/favorites/hooks/useCloudFavoritesPage'
import { useFavoritesPage } from '@/pages/favorites/hooks/useFavoritesPage'
import { useWatchLaterPage } from '@/pages/favorites/hooks/useWatchLaterPage'
import { NativeServices } from '@/services/NativeServices'
import { useAuthStore } from '@/stores/auth'
import { useFavoriteStore } from '@/stores/favorites'
import { useQueueStore } from '@/stores/queue'
import { useWatchLaterStore } from '@/stores/watchLater'

async function setup() {
  const services = new NativeServices(new MockNativeTransport({ jobTickMs: 1 }), mockWebPipeline)
  await useAppBootstrap(services).start()
  return services
}

describe('CloudFavoritesPage', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
    if (typeof HTMLDialogElement !== 'undefined') {
      HTMLDialogElement.prototype.showModal ??= function () { this.setAttribute('open', '') }
      HTMLDialogElement.prototype.close ??= function () { this.removeAttribute('open') }
    }
  })

  it('shows login prompt when anonymous and navigates to /login', async () => {
    const services = await setup()
    useAuthStore().replace('anonymous', null)
    const visited: string[] = []
    const page = useCloudFavoritesPage(services, (path) => visited.push(path))

    await page.actions.loadFolders()
    expect(page.vm.value.loggedIn).toBe(false)
    expect(page.vm.value.folders).toEqual([])

    const wrapper = mount(CloudFavoritesView, {
      props: {
        model: page.vm.value,
        loadMoreTrigger: () => undefined,
      },
    })
    expect(wrapper.find('[data-testid="cloud-fav-login-gate"]').exists()).toBe(true)
    expect(wrapper.text()).toContain('登录后可同步浏览 B 站云端收藏夹')
    await wrapper.findAll('button').find((btn) => btn.text() === '去登录')!.trigger('click')
    expect(wrapper.emitted('goLogin')).toHaveLength(1)
    page.actions.goLogin()
    expect(visited).toEqual(['/login'])
    wrapper.unmount()
  })

  it('loads folders, switches folders, skips invalid videos in Play All / Enqueue All, and renders 已失效 badge', async () => {
    const services = await setup()
    const visited: string[] = []
    const page = useCloudFavoritesPage(services, (path) => visited.push(path))

    await page.actions.loadFolders()
    expect(page.vm.value.folders).toHaveLength(3)
    expect(page.vm.value.selectedFolder?.title).toBe('默认收藏夹')
    // Default folder has 3 valid + 1 invalid video
    expect(page.vm.value.videos).toHaveLength(4)
    expect(page.vm.value.validCount).toBe(3)
    expect(page.vm.value.videos.some((v) => v.invalid)).toBe(true)

    const wrapper = mount(CloudFavoritesView, {
      props: {
        model: page.vm.value,
        loadMoreTrigger: () => undefined,
      },
    })
    expect(wrapper.find('[data-testid="invalid-cloud-video"]').text()).toContain('已失效')
    // CUT-10: ZERO manual 加载更多 button; infinite scroll sentinel handles pagination
    expect(wrapper.findAll('button').some((btn) => btn.text().includes('加载更多'))).toBe(false)
    wrapper.unmount()

    // Enqueue All skips invalid video
    page.actions.enqueueAll()
    expect(useQueueStore().items).toHaveLength(3)
    expect(page.vm.value.notice).toContain('已加入 3 个视频')

    // Play All sets only valid videos and navigates to first valid bvid
    page.actions.playAll()
    expect(useQueueStore().items).toHaveLength(3)
    expect(visited[0]).toBe(`/video/${encodeURIComponent(page.vm.value.videos[0]!.videoId)}`)

    // Switch to private folder
    const privateFolder = page.vm.value.folders.find((f) => f.isPrivate)!
    await page.actions.selectFolder(privateFolder.id)
    expect(page.vm.value.selectedFolderId).toBe(privateFolder.id)
    expect(page.vm.value.mobileDetailOpen).toBe(true)
    expect(page.vm.value.validCount).toBe(2)
  })

  it('paginates all cloud resources when importing to local folder and skips invalid items', async () => {
    const services = await setup()
    const page = useCloudFavoritesPage(services, vi.fn())
    await page.actions.loadFolders()

    const folderId = page.vm.value.selectedFolderId!
    const resourcesSpy = vi.spyOn(services.cloudFavorites, 'resources')
      .mockResolvedValueOnce({
        folderId,
        title: '多页云端夹',
        coverId: null,
        mediaCount: 3,
        page: 1,
        pageSize: 2,
        hasMore: true,
        items: [
          { videoId: 'video-1', bvid: 'BV1MOCK001', title: 'T1', authorName: 'A1', durationMs: 120_000, plays: 100, coverId: 'c1', tone: 'blue', invalid: false },
          { videoId: 'invalid-1', bvid: '', title: '已失效视频', authorName: '未知', durationMs: 0, plays: 0, coverId: '', tone: 'gray', invalid: true },
        ],
      })
      .mockResolvedValueOnce({
        folderId,
        title: '多页云端夹',
        coverId: null,
        mediaCount: 3,
        page: 2,
        pageSize: 2,
        hasMore: false,
        items: [
          { videoId: 'video-2', bvid: 'BV1MOCK002', title: 'T2', authorName: 'A2', durationMs: 140_000, plays: 200, coverId: 'c2', tone: 'pink', invalid: false },
        ],
      })

    // Refresh folder to load page 1 (hasMore = true), then import all pages
    await page.actions.refreshFolder()
    const createSpy = vi.spyOn(services.favorites, 'createFolder')
    const addSpy = vi.spyOn(services.favorites, 'addVideo')

    page.actions.openImportDialog()
    expect(page.vm.value.importDialogOpen).toBe(true)
    page.actions.setImportFolderName('云端导入歌单')
    await page.actions.confirmImport()

    expect(resourcesSpy).toHaveBeenCalledTimes(2)
    expect(createSpy).toHaveBeenCalledWith({ label: '云端导入歌单', parentNodeId: useFavoriteStore().tree.nodeId })
    expect(addSpy).toHaveBeenCalledTimes(2)
    expect(addSpy).toHaveBeenNthCalledWith(1, expect.objectContaining({ videoId: 'BV1MOCK001' }))
    expect(addSpy).toHaveBeenNthCalledWith(2, expect.objectContaining({ videoId: 'BV1MOCK002' }))
    expect(page.vm.value.importDialogOpen).toBe(false)
    expect(page.vm.value.notice).toContain('已导入 2 个视频')
    expect(page.vm.value.notice).toContain('跳过 1 个已失效')
  })
})


describe('WatchLaterPage', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
  })

  it('shows login gate when anonymous and routes to /login', async () => {
    const services = await setup()
    useAuthStore().replace('anonymous', null)
    const visited: string[] = []
    const page = useWatchLaterPage(services, (path) => visited.push(path))

    await page.actions.load()
    expect(page.vm.value.loggedIn).toBe(false)
    expect(page.vm.value.videos).toEqual([])

    const wrapper = mount(WatchLaterView, {
      props: {
        model: page.vm.value,
        refreshHandler: page.actions.refresh,
      },
    })
    expect(wrapper.find('[data-testid="watch-later-login-gate"]').exists()).toBe(true)
    expect(wrapper.text()).toContain('登录后管理 B 站稍后再看')
    await wrapper.findAll('button').find((btn) => btn.text() === '去登录')!.trigger('click')
    expect(wrapper.emitted('goLogin')).toHaveLength(1)
    page.actions.goLogin()
    expect(visited).toEqual(['/login'])
    wrapper.unmount()
  })

  it('renders watched / progress / invalid videos, skips invalid in Play All & Enqueue All, and omits retro refresh buttons', async () => {
    const services = await setup()
    const visited: string[] = []
    const page = useWatchLaterPage(services, (path) => visited.push(path))

    await page.actions.load()
    expect(page.vm.value.videos).toHaveLength(4)
    expect(page.vm.value.validCount).toBe(3)
    expect(page.vm.value.watchedCount).toBe(1)

    const wrapper = mount(WatchLaterView, {
      props: {
        model: page.vm.value,
        refreshHandler: page.actions.refresh,
      },
    })
    expect(wrapper.find('[data-testid="invalid-watch-later-video"]').text()).toContain('已失效')
    expect(wrapper.text()).toContain('已看完')
    expect(wrapper.text()).toContain('看到 01:25')
    // Law 4: zero retro manual refresh buttons
    expect(wrapper.find('button[aria-label*="刷新"]').exists()).toBe(false)
    wrapper.unmount()

    page.actions.enqueueAll()
    expect(useQueueStore().items).toHaveLength(3)
    expect(page.vm.value.notice).toContain('已加入 3 个视频')

    page.actions.playAll()
    expect(useQueueStore().items).toHaveLength(3)
    expect(visited[0]).toBe(`/video/${encodeURIComponent(page.vm.value.videos[0]!.videoId)}`)
  })

  it('removes single item optimistically with rollback on error and clears viewed items', async () => {
    const services = await setup()
    const page = useWatchLaterPage(services, vi.fn())
    await page.actions.load()
    expect(page.vm.value.videos).toHaveLength(4)

    // Rollback on remove error
    const removeSpy = vi.spyOn(services.watchLater, 'remove').mockRejectedValueOnce(new Error('network fail'))
    await page.actions.remove('video-1')
    expect(removeSpy).toHaveBeenCalledTimes(1)
    expect(page.vm.value.videos).toHaveLength(4)
    expect(page.vm.value.errorMessage).toContain('network fail')

    // Successful single removal
    removeSpy.mockRestore()
    await page.actions.remove('invalid-wl-1')
    expect(page.vm.value.videos).toHaveLength(3)
    expect(page.vm.value.videos.some((v) => v.videoId === 'invalid-wl-1')).toBe(false)

    // Clear viewed items
    await page.actions.clearViewed()
    expect(page.vm.value.watchedCount).toBe(0)
    expect(page.vm.value.videos).toHaveLength(2)
    expect(page.vm.value.notice).toContain('已清除 1 个已看完视频')
  })


  it('returns removed item from watchLaterStore.markRemoved so failed removals restore full item & status cleanly', () => {
    const store = useWatchLaterStore()
    const item = {
      videoId: 'video-1',
      bvid: 'BV1MOCK001',
      aid: 1001,
      partId: 'video-1-part-1',
      title: 'Night Live',
      authorName: 'UP A',
      authorId: '100',
      coverId: 'cover-1',
      durationMs: 180_000,
      plays: 1200,
      tone: 'blue',
      progressMs: 0,
      progressPercent: 0,
      watched: false,
      addAt: 1_710_000_000,
      invalid: false,
    }
    store.setItems([item], 1)
    expect(store.status).toBe('ready')

    const removed = store.markRemoved('video-1')
    expect(removed).toEqual(item)
    expect(store.items).toEqual([])
    expect(store.total).toBe(0)
    expect(store.status).toBe('empty')
    expect(store.hasVideo('video-1')).toBe(false)

    store.markAdded('video-1', removed)
    expect(store.items).toEqual([item])
    expect(store.total).toBe(1)
    expect(store.status).toBe('ready')
    expect(store.hasVideo('video-1')).toBe(true)
    expect(store.hasVideo('BV1MOCK001')).toBe(true)
  })
})


describe('Local Favorites Portability (UXO #1 Root Popover + M3U8/JSON)', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
  })

  it('always mounts more-actions popover on root folder while gating rename/delete, and exports/imports cleanly', async () => {
    const services = await setup()
    const page = useFavoritesPage(services, vi.fn())
    const vm = page.vm.value

    const wrapper = mount(FavoritesPageView, {
      props: {
        tree: vm.tree,
        selectedNode: vm.selectedNode,
        selectedVideos: vm.selectedVideos,
        selectedNodeId: vm.tree.nodeId,
        dialogOpen: false,
        dialogMode: 'create',
        deleteDialogOpen: false,
        folderName: '',
      },
    })

    // Root folder ALWAYS renders the ⋯ popover (UXO #1), hides rename/delete, exposes export/import
    const popoverTrigger = wrapper.find('[aria-label="收藏夹操作"]')
    expect(popoverTrigger.exists()).toBe(true)
    await popoverTrigger.trigger('click')
    expect(wrapper.find('[aria-label="重命名收藏夹"]').exists()).toBe(false)
    expect(wrapper.find('[aria-label="删除收藏夹"]').exists()).toBe(false)
    // CUT-11: legacy music .m3u8 export removed; pure JSON backup remains
    expect(wrapper.find('[aria-label="导出当前歌单"]').exists()).toBe(false)
    expect(wrapper.find('[aria-label="导出全部备份"]').exists()).toBe(true)
    expect(wrapper.find('[aria-label="导入备份"]').exists()).toBe(true)
    wrapper.unmount()

    // Export JSON + Import JSON roundtrip through MockNativeTransport
    await page.actions.exportJson()
    expect(page.vm.value.notice).toContain('已导出备份')

    await page.actions.importJson()
    expect(page.vm.value.notice).toContain('已导入')

    // Malformed backup surfaces calm inline error
    vi.spyOn(services.system, 'openTextFile').mockResolvedValueOnce({
      canceled: false,
      filename: 'bad.json',
      content: 'not-valid-json',
      supported: true,
    })
    await page.actions.importJson()
    expect(page.vm.value.message).toContain('格式无效')
  })
})


describe('Sprint 8 Large Favorites Search, Sort & 100% Pure Covers (UXO #5)', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
  })

  it('hides cloud search bar below 12 items, shows & preserves it on >= 12 folders including 0-hit queries, and supersedes stale requests', async () => {
    vi.useFakeTimers()
    try {
      const services = await setup()
      const page = useCloudFavoritesPage(services, vi.fn())
      await page.actions.loadFolders()

      // Small folder (默认收藏夹 has 4 items) -> 0 DOM search bar
      expect(page.vm.value.showSearch).toBe(false)
      const smallWrapper = mount(CloudFavoritesView, {
        props: { model: page.vm.value, loadMoreTrigger: () => undefined },
      })
      expect(smallWrapper.find('[data-testid="cloud-fav-search"]').exists()).toBe(false)
      smallWrapper.unmount()

      // Large folder (现场音乐精选 has 16 items >= 12) -> shows search bar
      const largeFolder = page.vm.value.folders.find((f) => f.title === '现场音乐精选')!
      expect(largeFolder.mediaCount).toBeGreaterThanOrEqual(15)
      await page.actions.selectFolder(largeFolder.id)
      expect(page.vm.value.showSearch).toBe(true)
      expect(page.vm.value.videos.length).toBeGreaterThanOrEqual(15)

      // Search with keyword narrows results WITHOUT overwriting folder.mediaCount
      page.actions.setSearchQuery('红豆')
      await vi.advanceTimersByTimeAsync(260)
      expect(page.vm.value.videos).toHaveLength(1)
      expect(page.vm.value.videos[0]!.title).toContain('红豆')
      expect(page.vm.value.selectedFolder!.mediaCount).toBe(16)
      expect(page.vm.value.showSearch).toBe(true)

      // 0-hit search STILL keeps search bar mounted (no threshold flicker!)
      page.actions.setSearchQuery('绝对不存在的关键词XYZ')
      await vi.advanceTimersByTimeAsync(260)
      expect(page.vm.value.videos).toHaveLength(0)
      expect(page.vm.value.resourcesStatus).toBe('empty')
      expect(page.vm.value.showSearch).toBe(true)
      expect(page.vm.value.selectedFolder!.mediaCount).toBe(16)

      // Escape clears non-empty search & stops propagation; Escape on empty bubbles
      const searchWrapper = mount(CloudFavoritesView, {
        props: { model: page.vm.value, loadMoreTrigger: () => undefined },
      })
      expect(searchWrapper.find('[data-testid="cloud-fav-search"]').exists()).toBe(true)
      expect(searchWrapper.text()).toContain('未找到包含「绝对不存在的关键词XYZ」的收藏视频')
      const input = searchWrapper.get('[data-testid="cloud-fav-search"] input')
      await input.trigger('keydown', { key: 'Escape' })
      expect(searchWrapper.emitted('clearSearch')).toHaveLength(1)
      searchWrapper.unmount()

      // Superseding race guard: slow search "A" resolves AFTER fast search "B" -> "B" wins!
      let resolveSlow!: (value: Awaited<ReturnType<typeof services.cloudFavorites.resources>>) => void
      const slowPromise = new Promise<Awaited<ReturnType<typeof services.cloudFavorites.resources>>>((resolve) => {
        resolveSlow = resolve
      })
      const spy = vi.spyOn(services.cloudFavorites, 'resources')
        .mockReturnValueOnce(slowPromise)
        .mockResolvedValueOnce({
          folderId: largeFolder.id,
          title: largeFolder.title,
          coverId: null,
          mediaCount: 1,
          page: 1,
          pageSize: 20,
          hasMore: false,
          items: [
            { videoId: 'video-14', bvid: 'BV1MOCK014', title: '稻香 · 吉他弹唱', authorName: '城市留声机', durationMs: 224_000, plays: 100, coverId: 'c2', tone: 'pink', invalid: false },
          ],
        })

      page.actions.setSearchQuery('A')
      await vi.advanceTimersByTimeAsync(260)
      page.actions.setSearchQuery('稻香')
      await vi.advanceTimersByTimeAsync(260)
      expect(page.vm.value.videos).toHaveLength(1)
      expect(page.vm.value.videos[0]!.title).toContain('稻香')

      // Now stale slow "A" resolves — MUST be ignored!
      resolveSlow({
        folderId: largeFolder.id,
        title: largeFolder.title,
        coverId: null,
        mediaCount: 1,
        page: 1,
        pageSize: 20,
        hasMore: false,
        items: [
          { videoId: 'video-99', bvid: 'BV1STALE', title: '过期结果', authorName: '旧', durationMs: 100_000, plays: 1, coverId: 'c1', tone: 'blue', invalid: false },
        ],
      })
      await Promise.resolve()
      expect(page.vm.value.videos[0]!.title).toContain('稻香')
      expect(spy).toHaveBeenCalledTimes(2)
    } finally {
      vi.useRealTimers()
    }
  })

  it('gates local favorites search+sort at >= 12 items, sorts non-mutatingly, and removes cover delete overlay for 100% pure covers', async () => {
    const services = await setup()
    const favoriteStore = useFavoriteStore()
    const page = useFavoritesPage(services, vi.fn())

    // Small folder (< 12) -> 0 DOM controls & 0 cover .remove-video buttons
    expect(page.vm.value.showLocalControls).toBe(false)
    const smallView = mount(FavoritesPageView, {
      props: {
        tree: page.vm.value.tree,
        selectedNode: page.vm.value.selectedNode,
        selectedVideos: page.vm.value.selectedVideos,
        selectedNodeId: page.vm.value.selectedNodeId,
        totalVideoCount: page.vm.value.totalVideoCount,
        showLocalControls: page.vm.value.showLocalControls,
        localQuery: page.vm.value.localQuery,
        localSort: page.vm.value.localSort,
        dialogOpen: false,
        dialogMode: 'create',
        deleteDialogOpen: false,
        folderName: '',
      },
    })
    expect(smallView.find('[data-testid="local-fav-controls"]').exists()).toBe(false)
    expect(smallView.find('.remove-video').exists()).toBe(false)
    smallView.unmount()

    // Populate >= 12 videos in a local folder
    const videoIds = Array.from({ length: 12 }, (_, idx) => `local-v-${idx + 1}`)
    const videosList = videoIds.map((id, idx) => ({
      videoId: id,
      bvid: `BV1LOCAL${String(idx + 1).padStart(3, '0')}`,
      title: idx === 0 ? '夜曲' : idx === 1 ? '安河桥' : `晴天 ${String(idx + 1).padStart(2, '0')}`,
      authorName: idx === 0 ? '周歌手' : idx === 1 ? '安歌手' : `林歌手 ${idx}`,
      coverId: `cover-${idx}`,
      durationMs: (idx + 1) * 60_000,
    }))
    favoriteStore.replace(
      {
        nodeId: 'root',
        label: '本地收藏',
        videoIds,
        nodes: [],
      },
      'rev-12',
      videosList,
    )
    page.actions.selectNode('root')

    expect(page.vm.value.showLocalControls).toBe(true)
    expect(page.vm.value.selectedVideos).toHaveLength(12)

    // Sort by duration (descending) without mutating underlying store videoIds order
    page.actions.setLocalSort('duration')
    expect(page.vm.value.selectedVideos[0]!.videoId).toBe('local-v-12')
    expect(favoriteStore.tree.videoIds[0]).toBe('local-v-1')

    // Sort by title (zh-CN collation: 安河桥 < 晴天 < 夜曲)
    page.actions.setLocalSort('title')
    expect(page.vm.value.selectedVideos[0]!.title).toBe('安河桥')
    expect(page.vm.value.selectedVideos.at(-1)!.title).toBe('夜曲')

    // Sort by author (zh-CN collation: 安歌手 < 林歌手 < 周歌手)
    page.actions.setLocalSort('author')
    expect(page.vm.value.selectedVideos[0]!.authorName).toBe('安歌手')
    expect(page.vm.value.selectedVideos.at(-1)!.authorName).toBe('周歌手')

    // Filter by query
    page.actions.setLocalQuery('安歌手')
    expect(page.vm.value.selectedVideos).toHaveLength(1)
    expect(page.vm.value.selectedVideos[0]!.videoId).toBe('local-v-2')
    expect(page.vm.value.showLocalControls).toBe(true)

    const largeView = mount(FavoritesPageView, {
      props: {
        tree: page.vm.value.tree,
        selectedNode: page.vm.value.selectedNode,
        selectedVideos: page.vm.value.selectedVideos,
        selectedNodeId: page.vm.value.selectedNodeId,
        totalVideoCount: page.vm.value.totalVideoCount,
        showLocalControls: page.vm.value.showLocalControls,
        localQuery: page.vm.value.localQuery,
        localSort: page.vm.value.localSort,
        dialogOpen: false,
        dialogMode: 'create',
        deleteDialogOpen: false,
        folderName: '',
      },
    })
    expect(largeView.find('[data-testid="local-fav-controls"]').exists()).toBe(true)
    expect(largeView.find('.remove-video').exists()).toBe(false)
    largeView.unmount()
  })
})
