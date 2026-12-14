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
import { nextTick, ref } from 'vue'
import { PAGE_SCROLLER_KEY } from '@/components/app-shell/PageFrame.vue'
import { useAuthStore } from '@/stores/auth'
import { useCloudFavoriteStore } from '@/stores/cloudFavorites'
import { useFavoriteStore } from '@/stores/favorites'
import { AppError } from '@/types/app'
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
    expect(page.vm.value.errorMessage).toBe('移出稍后再看失败，请重试')
    expect(page.vm.value.errorMessage).not.toContain('network fail')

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


describe('Sprint 15 Pillar 3: Cloud Favorites Full CRUD, Ownership Isolation & Subtraction UI', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
    if (typeof HTMLDialogElement !== 'undefined') {
      HTMLDialogElement.prototype.showModal ??= function () { this.setAttribute('open', '') }
      HTMLDialogElement.prototype.close ??= function () { this.removeAttribute('open') }
    }
  })

  it('supports pure store upsertFolder, removeFolder, removeResourceOptimistic and atomic restoreResource', () => {
    const store = useCloudFavoriteStore()
    store.setFolders('user-1', [
      { id: 10, fid: 1, mid: 'user-1', title: '默认收藏夹', intro: '', coverId: 'c-default', mediaCount: 5, attr: 0, isPrivate: false, isDefault: true, favState: false, ownership: 'created' },
      { id: 20, fid: 2, mid: 'user-1', title: '音乐现场', intro: '旧简介', coverId: 'c-music', mediaCount: 2, attr: 2, isPrivate: false, isDefault: false, favState: false, ownership: 'created' },
      { id: 90, fid: 9, mid: 'other-1', title: '他人歌单', intro: null, coverId: 'c-other', mediaCount: 8, attr: 0, isPrivate: false, isDefault: false, favState: false, ownership: 'collected', ownerName: '策展人' },
    ])

    // Insert new created folder BEFORE collected folders
    store.upsertFolder({
      id: 30,
      fid: 3,
      mid: 'user-1',
      title: '新建收藏夹',
      intro: '新简介',
      coverId: null,
      mediaCount: 0,
      attr: 3,
      isPrivate: true,
      isDefault: false,
      favState: false,
      ownership: 'created',
    })
    expect(store.folders.map((f) => f.id)).toEqual([10, 20, 30, 90])

    // Partial edit response on default folder preserves isDefault, mediaCount and coverId
    store.upsertFolder({
      id: 10,
      fid: 0,
      mid: '',
      title: '默认收藏夹',
      intro: '更新后的简介',
      coverId: null,
      mediaCount: 0,
      attr: 1,
      isPrivate: true,
      isDefault: false,
      favState: false,
      ownership: 'created',
    })
    expect(store.folders[0]).toMatchObject({
      id: 10,
      isDefault: true,
      mediaCount: 5,
      coverId: 'c-default',
      isPrivate: true,
      intro: '更新后的简介',
    })

    // Optimistic resource removal + atomic rollback
    store.completeResources({
      folderId: 20,
      title: '音乐现场',
      coverId: 'c-music',
      mediaCount: 2,
      page: 1,
      pageSize: 20,
      hasMore: false,
      items: [
        { videoId: 'v1', bvid: 'BV1A', aid: 101, title: 'Song 1', authorName: 'A', durationMs: 1000, plays: 10, coverId: 'c1', tone: 'blue', invalid: false },
        { videoId: 'invalid-20', bvid: '', aid: 999_001, title: '已失效视频', authorName: '未知', durationMs: 0, plays: 0, coverId: '', tone: 'gray', invalid: true },
      ],
    }, false)

    const snap = store.removeResourceOptimistic(20, { aid: 999_001, videoId: 'invalid-20' })
    expect(snap).not.toBeNull()
    expect(store.bucket(20)?.items).toHaveLength(1)
    expect(store.bucket(20)?.mediaCount).toBe(1)
    expect(store.folders.find((f) => f.id === 20)?.mediaCount).toBe(1)

    store.restoreResource(20, snap!)
    expect(store.bucket(20)?.items).toHaveLength(2)
    expect(store.bucket(20)?.items[1]?.aid).toBe(999_001)
    expect(store.bucket(20)?.mediaCount).toBe(2)
    expect(store.folders.find((f) => f.id === 20)?.mediaCount).toBe(2)

    // Remove selected folder -> falls back to default folder
    store.selectFolder(30)
    store.removeFolder(30)
    expect(store.folders.map((f) => f.id)).toEqual([10, 20, 90])
    expect(store.selectedFolderId).toBe(10)
  })

  it('creates, edits (with isDefault readonly guard), and deletes created cloud folders with validation and failure preservation', async () => {
    const services = await setup()
    const page = useCloudFavoritesPage(services, vi.fn())
    await page.actions.loadFolders()
    expect(page.vm.value.createdFolders).toHaveLength(3)
    expect(page.vm.value.collectedFolders).toHaveLength(0)

    // Default folder: ⋯ popover shows Edit, hides Delete; zero collected header DOM
    const defaultView = mount(CloudFavoritesView, {
      props: { model: page.vm.value, loadMoreTrigger: () => undefined },
    })
    expect(defaultView.find('[data-testid="cloud-fav-collected-header"]').exists()).toBe(false)
    expect(defaultView.find('[data-testid="cloud-fav-create-btn"]').exists()).toBe(true)
    await defaultView.get('[data-testid="cloud-fav-more-popover"] button').trigger('click')
    expect(defaultView.find('[data-testid="cloud-fav-edit-btn"]').exists()).toBe(true)
    expect(defaultView.find('[data-testid="cloud-fav-delete-btn"]').exists()).toBe(false)
    // Created folder passes menuRemoveLabel="移出此收藏夹" to VideoTile and renders invalid remove btn
    const createdTiles = defaultView.findAllComponents({ name: 'VideoTile' })
    expect(createdTiles.length).toBe(3)
    for (const tile of createdTiles) {
      expect(tile.props('menuRemoveLabel')).toBe('移出此收藏夹')
    }
    const invalidRemoveBtn = defaultView.get('[data-testid="invalid-cloud-remove-btn"]')
    // S15-SQ2-03: remove button must NOT inherit aria-disabled="true" from any ancestor
    expect(invalidRemoveBtn.element.closest('[aria-disabled="true"]')).toBeNull()
    expect(invalidRemoveBtn.attributes('disabled')).toBeUndefined()
    await invalidRemoveBtn.trigger('click')
    expect(defaultView.emitted('removeVideo')?.[0]?.[0]).toMatchObject({ invalid: true, aid: 999_001 })
    defaultView.unmount()

    // Editing default folder marks name readonly and shows hint
    page.actions.openEditDialog()
    expect(page.vm.value.folderDialog.open).toBe(true)
    expect(page.vm.value.folderDialog.isDefault).toBe(true)
    const editDefaultView = mount(CloudFavoritesView, {
      props: { model: page.vm.value, loadMoreTrigger: () => undefined },
    })
    const titleField = editDefaultView.get('[data-testid="cloud-folder-title-input"]')
    expect(titleField.classes()).toContain('ui-field')
    expect(titleField.attributes('readonly')).toBeDefined()
    expect(editDefaultView.get('[data-testid="cloud-folder-intro-input"]').classes()).toContain('ui-field')
    expect(editDefaultView.get('[data-testid="cloud-folder-title-count"]').text()).toBe('5 / 20')
    expect(editDefaultView.find('[data-testid="default-folder-readonly-hint"]').text()).toContain('默认收藏夹名称不可修改')
    editDefaultView.unmount()

    // Attempting to change default folder title is ignored, intro & privacy save cleanly
    page.actions.setFolderDialogTitle('试图改名')
    expect(page.vm.value.folderDialog.title).toBe('默认收藏夹')
    page.actions.setFolderDialogIntro('我的默认简介')
    page.actions.setFolderDialogPrivate(true)
    await page.actions.submitFolderDialog()
    expect(page.vm.value.folderDialog.open).toBe(false)
    expect(page.vm.value.selectedFolder?.title).toBe('默认收藏夹')
    expect(page.vm.value.selectedFolder?.intro).toBe('我的默认简介')
    expect(page.vm.value.selectedFolder?.isPrivate).toBe(true)

    // Attempting to open delete dialog on default folder is blocked
    page.actions.openDeleteDialog()
    expect(page.vm.value.deleteDialog.open).toBe(false)

    // Create folder: validates empty & >20 title & >200 intro
    page.actions.openCreateDialog()
    await page.actions.submitFolderDialog()
    expect(page.vm.value.folderDialog.open).toBe(true)
    expect(page.vm.value.folderDialog.error).toContain('请输入收藏夹名称')

    page.actions.setFolderDialogTitle('一二三四五六七八九十一二三四五六七八九十一')
    await page.actions.submitFolderDialog()
    expect(page.vm.value.folderDialog.error).toContain('不能超过 20 个字符')

    page.actions.setFolderDialogTitle('深夜歌单')
    page.actions.setFolderDialogIntro('a'.repeat(201))
    await page.actions.submitFolderDialog()
    expect(page.vm.value.folderDialog.error).toContain('不能超过 200 个字符')

    // Server failure preserves dialog open and drafted inputs
    page.actions.setFolderDialogIntro('安静听歌专用')
    page.actions.setFolderDialogPrivate(true)
    const createSpy = vi.spyOn(services.cloudFavorites, 'create').mockRejectedValueOnce(new AppError('SOURCE_ERROR', true, '服务端限流'))
    await page.actions.submitFolderDialog()
    expect(page.vm.value.folderDialog.open).toBe(true)
    expect(page.vm.value.folderDialog.title).toBe('深夜歌单')
    expect(page.vm.value.folderDialog.intro).toBe('安静听歌专用')
    expect(page.vm.value.folderDialog.error).toContain('服务端限流')

    // Retry create succeeds and auto-selects newly created folder
    createSpy.mockRestore()
    await page.actions.submitFolderDialog()
    expect(page.vm.value.folderDialog.open).toBe(false)
    expect(page.vm.value.createdFolders).toHaveLength(4)
    expect(page.vm.value.selectedFolder?.title).toBe('深夜歌单')
    expect(page.vm.value.selectedFolder?.isPrivate).toBe(true)
    expect(page.vm.value.selectedFolder?.intro).toBe('安静听歌专用')
    expect(page.vm.value.notice).toContain('已创建收藏夹「深夜歌单」')

    // Non-default created folder shows BOTH Edit and Delete inside ⋯ popover
    const createdView = mount(CloudFavoritesView, {
      props: { model: page.vm.value, loadMoreTrigger: () => undefined },
    })
    await createdView.get('[data-testid="cloud-fav-more-popover"] button').trigger('click')
    expect(createdView.find('[data-testid="cloud-fav-edit-btn"]').exists()).toBe(true)
    expect(createdView.find('[data-testid="cloud-fav-delete-btn"]').exists()).toBe(true)
    createdView.unmount()

    // Delete failure keeps confirmation dialog open with inline error
    const createdId = page.vm.value.selectedFolder!.id
    page.actions.openDeleteDialog()
    expect(page.vm.value.deleteDialog.open).toBe(true)
    const delSpy = vi.spyOn(services.cloudFavorites, 'delete').mockRejectedValueOnce(new AppError('SOURCE_ERROR', true, '网络中断'))
    await page.actions.confirmDeleteFolder()
    expect(page.vm.value.deleteDialog.open).toBe(true)
    expect(page.vm.value.deleteDialog.error).toContain('网络中断')

    // Retry delete removes folder and switches cleanly back to default folder
    delSpy.mockRestore()
    await page.actions.confirmDeleteFolder()
    expect(page.vm.value.deleteDialog.open).toBe(false)
    expect(page.vm.value.createdFolders).toHaveLength(3)
    expect(page.vm.value.createdFolders.some((f) => f.id === createdId)).toBe(false)
    expect(page.vm.value.selectedFolder?.isDefault).toBe(true)
    expect(page.vm.value.notice).toContain('已删除收藏夹「深夜歌单」')
  })

  it('removes valid and invalid videos optimistically via aid and rolls back atomically on failure', async () => {
    const services = await setup()
    const page = useCloudFavoritesPage(services, vi.fn())
    await page.actions.loadFolders()

    const defaultFolder = page.vm.value.selectedFolder!
    const initialCount = defaultFolder.mediaCount
    expect(page.vm.value.videos).toHaveLength(4)
    const invalidVideo = page.vm.value.videos.find((v) => v.invalid)!
    expect(invalidVideo.aid).toBe(999_001)

    // Rollback on failure restores exact item, order and folder mediaCount
    const dealSpy = vi.spyOn(services.cloudFavorites, 'deal').mockRejectedValueOnce(new AppError('SOURCE_ERROR', true, '移出超时'))
    await page.actions.removeVideoFromFolder(invalidVideo)
    expect(dealSpy).toHaveBeenCalledWith(expect.objectContaining({ aid: 999_001, addFolderIds: [], delFolderIds: [defaultFolder.id] }))
    expect(page.vm.value.videos).toHaveLength(4)
    expect(page.vm.value.videos.some((v) => v.invalid)).toBe(true)
    expect(page.vm.value.selectedFolder?.mediaCount).toBe(initialCount)
    expect(page.vm.value.noticeIsError).toBe(true)
    expect(page.vm.value.notice).toContain('移出超时')

    // Successful removal of invalid video and normal video
    dealSpy.mockRestore()
    const successSpy = vi.spyOn(services.cloudFavorites, 'deal')
    await page.actions.removeVideoFromFolder(invalidVideo)
    expect(successSpy).toHaveBeenCalledWith(expect.objectContaining({ aid: 999_001, addFolderIds: [], delFolderIds: [defaultFolder.id] }))
    expect(page.vm.value.videos).toHaveLength(3)
    expect(page.vm.value.videos.some((v) => v.invalid)).toBe(false)
    expect(page.vm.value.selectedFolder?.mediaCount).toBe(initialCount - 1)
    expect(page.vm.value.noticeIsError).toBe(false)

    const validVideo = page.vm.value.videos[0]!
    await page.actions.removeVideoFromFolder(validVideo)
    expect(page.vm.value.videos).toHaveLength(2)
    expect(page.vm.value.selectedFolder?.mediaCount).toBe(initialCount - 2)
  })

  it('separates collected folders in the left rail and strictly enforces read-only gating across UI and actions', async () => {
    const transport = new MockNativeTransport({ jobTickMs: 1, includeCollectedCloudFolders: true })
    const services = new NativeServices(transport, mockWebPipeline)
    await useAppBootstrap(services).start()

    const page = useCloudFavoritesPage(services, vi.fn())
    await page.actions.loadFolders()

    expect(page.vm.value.createdFolders).toHaveLength(3)
    expect(page.vm.value.collectedFolders).toHaveLength(1)
    const collected = page.vm.value.collectedFolders[0]!
    expect(collected.ownership).toBe('collected')
    expect(collected.title).toBe('公开古典音乐收藏')

    vi.spyOn(services.cloudFavorites, 'resources').mockResolvedValueOnce({
      folderId: collected.id,
      title: collected.title,
      coverId: collected.coverUrl,
      mediaCount: 2,
      page: 1,
      pageSize: 20,
      hasMore: false,
      items: [
        { videoId: 'video-1', bvid: 'BV1MOCK001', aid: 100_001, title: '古典演奏会', authorName: '交响乐团', durationMs: 240_000, plays: 8000, coverId: 'c1', tone: 'blue', invalid: false },
        { videoId: 'invalid-collected-1', bvid: '', aid: 999_002, title: '已失效视频', authorName: '未知 UP 主', durationMs: 0, plays: 0, coverId: '', tone: 'gray', invalid: true },
      ],
    })

    await page.actions.selectFolder(collected.id)
    await nextTick()

    const wrapper = mount(CloudFavoritesView, {
      props: { model: page.vm.value, loadMoreTrigger: () => undefined },
    })

    // Left rail displays both sections cleanly
    expect(wrapper.get('[data-testid="cloud-fav-collected-header"]').text()).toContain('订阅的收藏夹 (1)')
    expect(wrapper.find('[data-testid="cloud-fav-collected-list"]').text()).toContain('公开古典音乐收藏')
    expect(wrapper.find('.detail-subtitle').text()).toContain('订阅')

    // ⋯ popover has Import & Refresh ONLY — ZERO Edit / Delete buttons
    await wrapper.get('[data-testid="cloud-fav-more-popover"] button').trigger('click')
    expect(wrapper.find('[aria-label="导入到本地"]').exists()).toBe(true)
    expect(wrapper.find('[aria-label="刷新收藏夹"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="cloud-fav-edit-btn"]').exists()).toBe(false)
    expect(wrapper.find('[data-testid="cloud-fav-delete-btn"]').exists()).toBe(false)

    // Normal VideoTile has empty menuRemoveLabel (read-only), zero invalid remove buttons
    const tiles = wrapper.findAllComponents({ name: 'VideoTile' })
    expect(tiles.length).toBeGreaterThan(0)
    for (const tile of tiles) {
      expect(tile.props('menuRemoveLabel')).toBe('')
    }
    // Even with an invalid video present in a collected folder, ZERO remove buttons render
    expect(wrapper.find('[data-testid="invalid-cloud-video"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="invalid-cloud-remove-btn"]').exists()).toBe(false)
    wrapper.unmount()

    // Direct action guards block edit, delete, and video removal with zero RPC calls
    const editSpy = vi.spyOn(services.cloudFavorites, 'edit')
    const delSpy = vi.spyOn(services.cloudFavorites, 'delete')
    const dealSpy = vi.spyOn(services.cloudFavorites, 'deal')

    page.actions.openEditDialog(collected.id)
    page.actions.openDeleteDialog(collected.id)
    await page.actions.removeVideoFromFolder(page.vm.value.videos[0]!)
    expect(page.vm.value.folderDialog.open).toBe(false)
    expect(page.vm.value.deleteDialog.open).toBe(false)
    expect(editSpy).not.toHaveBeenCalled()
    expect(delSpy).not.toHaveBeenCalled()
    expect(dealSpy).not.toHaveBeenCalled()
  })

  it('supports collected folder unsubscribe via ⋯ popover with Cancel-focused confirmation dialog, atomic failure rollback, and markStale() cross-page refresh', async () => {
    const transport = new MockNativeTransport({ jobTickMs: 1, includeCollectedCloudFolders: true })
    const services = new NativeServices(transport, mockWebPipeline)
    await useAppBootstrap(services).start()

    const page = useCloudFavoritesPage(services, vi.fn())
    await page.actions.loadFolders()
    const collected = page.vm.value.collectedFolders[0]!
    expect(collected).toBeDefined()

    // Created folder MUST NOT show unsubscribe item inside ⋯ popover
    const createdWrapper = mount(CloudFavoritesView, {
      props: { model: page.vm.value, loadMoreTrigger: () => undefined },
    })
    await createdWrapper.get('[data-testid="cloud-fav-more-popover"] button').trigger('click')
    expect(createdWrapper.find('[data-testid="cloud-fav-unsubscribe-btn"]').exists()).toBe(false)
    createdWrapper.unmount()

    // Select collected folder -> ⋯ popover shows danger 取消订阅
    await page.actions.selectFolder(collected.id)
    const wrapper = mount(CloudFavoritesView, {
      attachTo: document.body,
      props: { model: page.vm.value, loadMoreTrigger: () => undefined },
    })
    await wrapper.get('[data-testid="cloud-fav-more-popover"] button').trigger('click')
    const unsubBtn = wrapper.get('[data-testid="cloud-fav-unsubscribe-btn"]')
    expect(unsubBtn.text()).toContain('取消订阅')
    await unsubBtn.trigger('click')
    expect(wrapper.emitted('openUnsubscribe')).toHaveLength(1)

    // Open confirmation dialog -> default focus MUST lock on 取消 button (preventing accidental Enter unsubscribe)
    page.actions.openUnsubscribeDialog()
    await wrapper.setProps({ model: page.vm.value })
    await nextTick()
    const dialog = wrapper.get('[data-testid="cloud-fav-unsubscribe-dialog"]')
    expect(dialog.text()).toContain(`确定取消订阅「${collected.title}」吗`)
    const cancelBtn = dialog.get('[data-testid="cloud-fav-unsubscribe-cancel"]').element
    expect(document.activeElement).toBe(cancelBtn)

    // Failed unsubscribe rolls back folder atomically and displays error
    const unsubSpy = vi.spyOn(services.cloudFavorites, 'unsubscribe')
    unsubSpy.mockRejectedValueOnce(new AppError('NETWORK_ERROR', true, '退订网络超时'))
    await page.actions.confirmUnsubscribeFolder()
    await wrapper.setProps({ model: page.vm.value })
    expect(page.vm.value.collectedFolders.some((f) => f.id === collected.id)).toBe(true)
    expect(page.vm.value.selectedFolderId).toBe(collected.id)
    expect(wrapper.get('[data-testid="cloud-fav-unsubscribe-error"]').text()).toContain('退订网络超时')

    // Successful unsubscribe removes folder, switches to next available folder, and closes dialog
    await page.actions.confirmUnsubscribeFolder()
    await wrapper.setProps({ model: page.vm.value })
    expect(unsubSpy).toHaveBeenLastCalledWith(collected.id)
    expect(page.vm.value.collectedFolders.some((f) => f.id === collected.id)).toBe(false)
    expect(page.vm.value.selectedFolderId).not.toBe(collected.id)
    expect(page.vm.value.unsubscribeDialog.open).toBe(false)
    expect(page.vm.value.notice).toContain(`已取消订阅「${collected.title}」`)
    wrapper.unmount()

    // Cross-page markStale() triggers fresh folders reload on next loadFolders() and clears stale flag
    const cloudStore = useCloudFavoriteStore()
    const foldersSpy = vi.spyOn(services.cloudFavorites, 'folders')
    await page.actions.loadFolders()
    expect(foldersSpy).not.toHaveBeenCalled()

    cloudStore.markStale()
    expect(cloudStore.stale).toBe(true)
    await page.actions.loadFolders()
    expect(foldersSpy).toHaveBeenCalledTimes(1)
    expect(cloudStore.stale).toBe(false)
  })

  it('UXD-03 & UXD-10: annotates CloudFavorites rail scroll surface, scrolls desktop detail back into view on folder select, and keeps Local Favorites + inline with selector', async () => {
    const services = await setup()
    const cloudPage = useCloudFavoritesPage(services, vi.fn())
    await cloudPage.actions.loadFolders()

    const scrollerEl = document.createElement('div')
    scrollerEl.setAttribute('data-scroll-surface', 'y')
    scrollerEl.style.overflowY = 'auto'
    Object.defineProperty(scrollerEl, 'scrollHeight', { value: 2400, configurable: true })
    Object.defineProperty(scrollerEl, 'clientHeight', { value: 800, configurable: true })
    scrollerEl.scrollTop = 900
    const scrollToSpy = vi.fn()
    scrollerEl.scrollTo = scrollToSpy
    scrollerEl.getBoundingClientRect = () => ({
      top: 60,
      bottom: 860,
      left: 0,
      right: 1200,
      width: 1200,
      height: 800,
      x: 0,
      y: 60,
      toJSON: () => ({}),
    })

    const cloudWrapper = mount(CloudFavoritesView, {
      props: { model: cloudPage.vm.value },
      global: {
        provide: {
          [PAGE_SCROLLER_KEY as symbol]: ref(scrollerEl),
        },
      },
    })

    // Rail scroll wrapper is explicitly annotated with data-scroll-surface="y"
    const railScroll = cloudWrapper.get('.folder-rail .rail-scroll')
    expect(railScroll.attributes('data-scroll-surface')).toBe('y')

    // Simulate desktop detail scrolled above viewport top
    const detailEl = cloudWrapper.get('.folder-detail').element as HTMLElement
    detailEl.getBoundingClientRect = () => ({
      top: -640,
      bottom: 960,
      left: 300,
      right: 1180,
      width: 880,
      height: 1600,
      x: 300,
      y: -640,
      toJSON: () => ({}),
    })

    const folderButtons = cloudWrapper.findAll('.folder-rail .folder-item')
    expect(folderButtons.length).toBeGreaterThanOrEqual(2)
    await folderButtons[1]!.trigger('click')
    expect(cloudWrapper.emitted('selectFolder')).toHaveLength(1)
    expect(scrollToSpy).toHaveBeenCalledWith(expect.objectContaining({ behavior: 'smooth', top: 188 }))
    cloudWrapper.unmount()

    // UXD-10: Local Favorites places 新建子收藏夹 (+) inline inside .folder-selector-group alongside folder UiSelect
    const localPage = useFavoritesPage(services, vi.fn())
    const favWrapper = mount(FavoritesPageView, {
      props: {
        tree: localPage.vm.value.tree,
        selectedNode: localPage.vm.value.selectedNode,
        selectedVideos: localPage.vm.value.selectedVideos,
        selectedNodeId: localPage.vm.value.selectedNodeId,
        totalVideoCount: 3,
        dialogOpen: false,
        dialogMode: 'create',
        deleteDialogOpen: false,
        folderName: '',
      },
    })
    expect(favWrapper.get('.folder-toolbar').classes()).toContain('has-items')
    expect(favWrapper.find('.folder-selector-group [aria-label="选择收藏夹"]').exists()).toBe(true)
    expect(favWrapper.find('.folder-selector-group [aria-label="新建子收藏夹"]').exists()).toBe(true)
    expect(favWrapper.find('.folder-tools [aria-label="新建子收藏夹"]').exists()).toBe(false)
    favWrapper.unmount()
  })
})
