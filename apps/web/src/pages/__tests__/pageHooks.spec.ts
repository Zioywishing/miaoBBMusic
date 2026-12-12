import { mockWebPipeline } from '@test/mockWebPipeline'
import { createPinia, setActivePinia } from 'pinia'
import { effectScope, ref } from 'vue'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { useAppBootstrap } from '@/app/bootstrap/useAppBootstrap'
import { MockNativeTransport } from '@test/MockNativeTransport'
import { useFavoritesPage } from '@/pages/favorites/hooks/useFavoritesPage'
import { useLoginPage } from '@/pages/login/hooks/useLoginPage'
import { useInfiniteScroll } from '@/composables/useInfiniteScroll'
import { useSearchPage } from '@/pages/search/hooks/useSearchPage'
import { useSettingsPage } from '@/pages/settings/hooks/useSettingsPage'
import { useVideoDetailPage } from '@/pages/video-detail/hooks/useVideoDetailPage'
import { NativeServices } from '@/services/NativeServices'
import { useFavoriteStore } from '@/stores/favorites'
import { useAuthStore } from '@/stores/auth'
import { useCatalogStore } from '@/stores/catalog'
import { usePlayerStore } from '@/stores/player'
import { useStorageStore } from '@/stores/storage'
import { useMediaStore } from '@/stores/media'

async function setup() {
  const services = new NativeServices(new MockNativeTransport({ jobTickMs: 1 }), mockWebPipeline)
  await useAppBootstrap(services).start()
  return services
}

describe('page hooks', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
    vi.useRealTimers()
  })

  it('exposes the clicked media preview before detail I/O and starts playback inline without reloading detail', async () => {
    const services = await setup()
    useMediaStore().remember({ mediaKey: 'video-1', title: '立即呈现', authorName: 'UP', coverUrl: 'search-proxy-url' })
    const load = vi.spyOn(services.catalog, 'getVideo')
    const navigate = vi.fn(), page = useVideoDetailPage(services, 'video-1', navigate)
    expect(page.vm.value).toMatchObject({ status: 'loading', preview: { title: '立即呈现', coverUrl: 'search-proxy-url' } })
    await page.actions.load()
    expect(page.vm.value.detail?.coverUrl).toBe('search-proxy-url')
    const calls = load.mock.calls.length
    await page.actions.play('video-1-part-1')
    expect(load).toHaveBeenCalledTimes(calls)
    expect(page.vm.value.playbackStarted).toBe(true)
    expect(usePlayerStore().expanded).toBe(false)
    expect(navigate).not.toHaveBeenCalled()
  })

  it('responds to pending playback immediately and clears busy state with an actionable failure', async () => {
    const services = await setup()
    let reject!: (error: Error) => void
    vi.spyOn(services.playback, 'create').mockImplementation(() => new Promise((_resolve, failed) => { reject = failed }))
    const page = useVideoDetailPage(services, 'video-1', vi.fn())
    const pending = page.actions.play('part')
    expect(page.vm.value.playPending).toBe('part')
    reject(new Error('offline')); await pending
    expect(page.vm.value).toMatchObject({ playPending: '', playbackStarted: false, message: '暂时无法开始播放，请重试。' })
  })

  it('autoplays once after metadata is ready and never expands the player automatically', async () => {
    const services = await setup(), create = vi.spyOn(services.playback, 'create')
    const page = useVideoDetailPage(services, 'video-1', vi.fn())
    await page.actions.autoplay()
    expect(create).not.toHaveBeenCalled()
    await page.actions.load()
    await Promise.all([page.actions.autoplay(), page.actions.autoplay()])
    expect(create).toHaveBeenCalledOnce()
    expect(page.vm.value.playbackStarted).toBe(true)
    expect(usePlayerStore().expanded).toBe(false)
  })

  it('resumes the existing selected part on return without replacing its session or losing position', async () => {
    const services = await setup(), page = useVideoDetailPage(services, 'video-1', vi.fn())
    await page.actions.load(); await page.actions.autoplay()
    const player = usePlayerStore(), id = player.session!.sessionId
    player.session!.positionMs = 42000
    page.actions.deactivate()
    await page.actions.autoplay()
    expect(player.session).toMatchObject({ sessionId: id, positionMs: 42000 })
    expect(player.playbackIntent).toBe(true)
  })

  it('does not loop failed automatic playback and allows an explicit retry', async () => {
    const services = await setup(), page = useVideoDetailPage(services, 'video-1', vi.fn())
    await page.actions.load()
    const create = vi.spyOn(services.playback, 'create').mockRejectedValueOnce(new Error('offline'))
    await page.actions.autoplay(); await page.actions.autoplay()
    expect(create).toHaveBeenCalledOnce()
    expect(page.vm.value.playError).toBe(true)
    await page.actions.retryAutoplay()
    expect(create).toHaveBeenCalledTimes(2)
    expect(page.vm.value.playbackStarted).toBe(true)
  })

  it('applies appearance changes immediately and rolls them back if saving fails', async () => {
    const services = await setup()
    let reject!: (error: Error) => void
    vi.spyOn(services.settings, 'update').mockImplementation(() => new Promise((_resolve, failed) => { reject = failed }))
    const page = useSettingsPage(services), original = page.vm.value.followSystem
    const pending = page.actions.setAppearance(!original)
    expect(page.vm.value).toMatchObject({ followSystem: !original, appearancePending: true })
    reject(new Error('offline')); await pending
    expect(page.vm.value).toMatchObject({ followSystem: original, appearancePending: false, message: '外观设置保存失败，请重试。' })
  })

  it('blocks duplicate favorite removals while exposing immediate progress and clearing it on failure', async () => {
    const services = await setup()
    let reject!: (error: Error) => void
    const remove = vi.spyOn(services.favorites, 'removeVideo').mockImplementation(() => new Promise((_resolve, failed) => { reject = failed }))
    const page = useFavoritesPage(services)
    const pending = page.actions.removeVideo('root', 'video-1')
    expect(page.vm.value.pending).toBe('remove:video-1')
    await page.actions.removeVideo('root', 'video-1')
    expect(remove).toHaveBeenCalledOnce()
    reject(new Error('offline')); await pending
    expect(page.vm.value).toMatchObject({ pending: '', message: '移除收藏失败，请重试。' })
  })

  it('drives search success, pagination, empty, error and navigation', async () => {
    const services = await setup()
    const visited: string[] = []
    const page = useSearchPage(services, (path) => visited.push(path))

    expect(page.vm.value).toMatchObject({ query: '', status: 'idle', videos: [] })

    page.actions.setQuery('周杰伦')
    await page.actions.search()
    expect(page.vm.value.status).toBe('ready')
    expect(page.vm.value.videos).toHaveLength(6)
    expect(page.vm.value.videos[0].coverUrl).toBe('mock-cover-1')

    await page.actions.loadMore()
    expect(page.vm.value.videos).toHaveLength(12)
    page.actions.openVideo('video-1')
    expect(visited).toEqual(['/video/video-1'])

    page.actions.setQuery('empty')
    await page.actions.search()
    expect(page.vm.value.status).toBe('empty')

    page.actions.setQuery('error')
    await page.actions.search()
    expect(page.vm.value).toMatchObject({ status: 'error', canRetry: true })
    await page.actions.retry()
    page.actions.setQuery('   ')
    await page.actions.search()
    await page.actions.loadMore()
  })

  it('loads the next search page when the scroll sentinel intersects', async () => {
    const services = await setup()
    let callback: IntersectionObserverCallback | null = null
    const observe = vi.fn()
    const disconnect = vi.fn()
    class TestIntersectionObserver {
      constructor(value: IntersectionObserverCallback) { callback = value }
      observe = observe
      disconnect = disconnect
      unobserve = vi.fn()
      takeRecords = () => []
      root = null
      rootMargin = '420px 0px'
      thresholds = [0]
    }
    vi.stubGlobal('IntersectionObserver', TestIntersectionObserver)
    const page = useSearchPage(services, () => undefined)
    const infinite = useInfiniteScroll({
      hasMore: () => page.vm.value.hasMore,
      loading: () => page.vm.value.status === 'loading',
      onLoadMore: () => page.actions.loadMore(),
    })
    infinite.setSentinel(null)
    page.actions.setQuery('自动翻页')
    await page.actions.search()
    const sentinel = document.createElement('div')
    document.body.appendChild(sentinel)
    vi.spyOn(sentinel, 'getBoundingClientRect').mockReturnValue({
      x: 0, y: 5_000, width: 100, height: 20, top: 5_000, right: 100, bottom: 5_020, left: 0,
      toJSON: () => ({}),
    })
    infinite.setSentinel(sentinel)
    expect(observe).toHaveBeenCalledWith(sentinel)
    const invoke = callback as unknown as IntersectionObserverCallback
    invoke([{ isIntersecting: false } as IntersectionObserverEntry], {} as IntersectionObserver)
    invoke([{ isIntersecting: true } as IntersectionObserverEntry], {} as IntersectionObserver)
    await vi.waitFor(() => expect(page.vm.value.videos).toHaveLength(12))
    infinite.setSentinel(null)
    expect(disconnect).toHaveBeenCalled()
    sentinel.remove()
    vi.unstubAllGlobals()
  })

  it('loads more when a short result list leaves the sentinel already visible', async () => {
    const services = await setup()
    class TestIntersectionObserver {
      observe = vi.fn()
      disconnect = vi.fn()
      unobserve = vi.fn()
      takeRecords = () => []
      root = null
      rootMargin = '420px 0px'
      thresholds = [0]
    }
    vi.stubGlobal('IntersectionObserver', TestIntersectionObserver)
    const page = useSearchPage(services, () => undefined)
    const infinite = useInfiniteScroll({
      hasMore: () => page.vm.value.hasMore,
      loading: () => page.vm.value.status === 'loading',
      onLoadMore: () => page.actions.loadMore(),
    })
    page.actions.setQuery('自动补满')
    await page.actions.search()
    const sentinel = document.createElement('div')
    document.body.appendChild(sentinel)
    vi.spyOn(sentinel, 'getBoundingClientRect').mockReturnValue({
      x: 0, y: 100, width: 100, height: 20, top: 100, right: 100, bottom: 120, left: 0,
      toJSON: () => ({}),
    })
    infinite.setSentinel(sentinel)
    await vi.waitFor(() => expect(page.vm.value.videos).toHaveLength(12))
    infinite.setSentinel(null)
    sentinel.remove()
    vi.unstubAllGlobals()
  })

  it('ignores a duplicate search while the first request is pending', async () => {
    const services = await setup()
    let release!: () => void
    const original = services.catalog.search
    services.catalog.search = vi.fn(async (input) => {
      await new Promise<void>((resolve) => { release = resolve })
      return original(input)
    })
    const page = useSearchPage(services, () => undefined)
    page.actions.setQuery('并发保护')
    const first = page.actions.search()
    await Promise.resolve()
    await page.actions.search()
    expect(services.catalog.search).toHaveBeenCalledTimes(1)
    release()
    await first
  })

  it('runs the QR login state machine and logout', async () => {
    const services = await setup()
    const visited: string[] = []
    const page = useLoginPage(services, (path) => visited.push(path))

    await page.actions.start()
    expect(page.vm.value.status).toBe('waiting')
    expect(page.vm.value.qrImageUrl).toContain('data:image/svg+xml')
    await page.actions.poll()
    expect(page.vm.value.status).toBe('authenticated')
    expect(visited.at(-1)).toBe('/search')

    await page.actions.logout()
    expect(page.vm.value.status).toBe('anonymous')
    page.actions.stop()
  })

  it('does not navigate when QR polling remains unauthenticated', async () => {
    const services = await setup()
    const visited: string[] = []
    services.auth.pollQrLogin = vi.fn().mockResolvedValue({ status: 'waiting', user: null })
    const page = useLoginPage(services, (path) => visited.push(path))

    await page.actions.poll()
    expect(visited).toEqual([])
  })

  it('stops polling and clears an expired QR code before allowing a restart', async () => {
    vi.useFakeTimers()
    const services = await setup()
    const page = useLoginPage(services, () => undefined)
    await page.actions.start()
    services.auth.pollQrLogin = vi.fn().mockResolvedValue({ status: 'expired', user: null })
    await page.actions.poll()
    expect(page.vm.value).toMatchObject({ status: 'expired', qrImageUrl: '' })
    expect(page.vm.value.errorMessage).toContain('已过期')
    await vi.advanceTimersByTimeAsync(4_000)
    expect(services.auth.pollQrLogin).toHaveBeenCalledTimes(1)
    vi.useRealTimers()
  })

  it('keeps login transport failures inside the page state', async () => {
    const services = await setup()
    const page = useLoginPage(services, () => undefined)
    services.auth.startQrLogin = vi.fn().mockRejectedValue(new Error('offline'))
    await expect(page.actions.start()).resolves.toBeUndefined()
    expect(page.vm.value.errorMessage).toContain('二维码')
    services.auth.pollQrLogin = vi.fn().mockRejectedValue(new Error('offline'))
    await expect(page.actions.poll()).resolves.toBeUndefined()
    expect(page.vm.value.errorMessage).toContain('登录状态')
  })

  it('automatically polls a displayed QR code', async () => {
    vi.useFakeTimers()
    const services = await setup()
    const visited: string[] = []
    const page = useLoginPage(services, (path) => visited.push(path))
    await page.actions.start()
    await vi.advanceTimersByTimeAsync(2_000)
    expect(visited).toContain('/search')
    page.actions.stop()
  })

  it('does not restart polling when QR generation finishes after leaving login', async () => {
    vi.useFakeTimers()
    const services = await setup()
    let resolve!: (value: Awaited<ReturnType<typeof services.auth.startQrLogin>>) => void
    vi.spyOn(services.auth, 'startQrLogin').mockImplementation(() => new Promise(done => { resolve = done }))
    const poll = vi.spyOn(services.auth, 'pollQrLogin')
    const page = useLoginPage(services, vi.fn())
    const request = page.actions.start()
    page.actions.stop()
    resolve({ qrResourceId: 'late-qr', expiresAtMs: 10000 })
    await request
    await vi.advanceTimersByTimeAsync(4000)
    expect(page.vm.value.qrImageUrl).toBe('')
    expect(poll).not.toHaveBeenCalled()
    expect(vi.getTimerCount()).toBe(0)
  })

  it('creates nested favorites and attaches videos', async () => {
    const services = await setup()
    const page = useFavoritesPage(services)

    page.actions.selectNode('folder-ktv')
    await page.actions.createFolder('练唱')
    const child = page.vm.value.selectedNode?.nodes[0]
    expect(child?.label).toBe('练唱')

    await page.actions.addVideo(child!.nodeId, 'video-4')
    page.actions.selectNode(child!.nodeId)
    expect(page.vm.value.selectedNode?.videoIds).toContain('video-4')
    expect(page.vm.value.selectedVideos[0]).toMatchObject({ title: '最长的电影', authorName: '音乐现场' })

    page.actions.openCreate()
    page.actions.setFolderName('待创建')
    await page.actions.createPendingFolder()
    page.actions.openCreate()
    page.actions.setFolderName('   ')
    await page.actions.createPendingFolder()
    page.actions.closeCreate()
    await page.actions.renameNode(child!.nodeId, '改名')
    await page.actions.removeVideo(child!.nodeId, 'video-4')
    await page.actions.deleteNode(child!.nodeId)
    page.actions.selectNode('missing')
    expect(page.vm.value.selectedNode).toBeNull()
  })

  it('selects the favorite root when the tree has no child folders', async () => {
    const services = await setup()
    const favoriteStore = useFavoriteStore()
    favoriteStore.replace({ nodeId: 'root', label: '本地收藏', nodes: [], videoIds: [] }, '2')
    const page = useFavoritesPage(services)
    expect(page.vm.value.selectedNodeId).toBe('root')
    page.actions.openRename()
    page.actions.openDelete()
    expect(page.vm.value).toMatchObject({ dialogOpen: false, deleteDialogOpen: false })
  })

  it('renames and confirms deletion from the favorites page dialogs', async () => {
    const services = await setup()
    const page = useFavoritesPage(services)
    page.actions.selectNode('missing')
    page.actions.openRename()
    page.actions.selectNode('folder-ktv')
    page.actions.openRename()
    expect(page.vm.value).toMatchObject({ dialogOpen: true, dialogMode: 'rename', folderName: 'KTV 必点' })
    page.actions.setFolderName('重新命名')
    await page.actions.submitFolder()
    expect(page.vm.value.selectedNode?.label).toBe('重新命名')
    page.actions.openDelete()
    expect(page.vm.value.deleteDialogOpen).toBe(true)
    page.actions.closeDelete()
    page.actions.openDelete()
    await page.actions.confirmDelete()
    expect(page.vm.value).toMatchObject({ selectedNodeId: 'root', deleteDialogOpen: false })
  })

  it('omits legacy favorite ids that have no persisted real metadata', async () => {
    const services = await setup()
    const store = useFavoriteStore()
    store.tree.videoIds.push('legacy-without-metadata')
    const page = useFavoritesPage(services)
    page.actions.selectNode('root')
    expect(page.vm.value.selectedVideos).toEqual([])
  })

  // Single-video playback, intent races and task independence are exercised by
  // segmentedPlayerPage.spec.ts and ResourcePlaybackController.spec.ts.
  it('updates the settings user view and logs out through navigation', async () => {
    const services = await setup()
    const visited: string[] = []
    const page = useSettingsPage(services, (path) => visited.push(path))
    expect(page.vm.value).toMatchObject({ userName: '喵春', loggedIn: true })
    await page.actions.logout()
    expect(visited).toEqual(['/login'])

    useFavoriteStore()
    const defaultNavigatePage = useSettingsPage(services)
    await expect(defaultNavigatePage.actions.logout()).resolves.toBeUndefined()
    useAuthStore().replace('anonymous', null)
    expect(defaultNavigatePage.vm.value).toMatchObject({ userName: '未登录', loggedIn: false })
    page.actions.login()
    expect(visited.at(-1)).toBe('/login')
  })

  it('formats empty and gigabyte-scale native storage accurately', async () => {
    const services = await setup()
    const storage = useStorageStore()
    const page = useSettingsPage(services)
    await page.actions.load()
    storage.replace({ mediaCacheBytes: 0, totalBytes: 0 })
    expect(page.vm.value).toMatchObject({ totalStorageLabel: '0 KB', mediaStorage: { widthStyle: '0%' } })
    storage.replace({ mediaCacheBytes: 2_000_000_000, totalBytes: 3_000_000_000 })
    expect(page.vm.value).toMatchObject({ totalStorageLabel: '3.00 GB', mediaStorage: { sizeLabel: '2.00 GB' } })
  })

  it('normalizes an unexpected search hook failure', async () => {
    const services = await setup()
    services.catalog.search = vi.fn().mockRejectedValue(new Error('unexpected'))
    const page = useSearchPage(services, () => undefined)
    page.actions.setQuery('异常搜索')
    await page.actions.search()
    expect(page.vm.value).toMatchObject({ status: 'error', errorCode: 'UNEXPECTED_ERROR', canRetry: false })
  })

  it('formats small play counts without a ten-thousand suffix', async () => {
    const services = await setup()
    const store = useCatalogStore()
    store.begin('小众现场', false)
    store.complete([{
      videoId: 'small', bvid: 'BVSMALL', title: '小众现场', authorName: 'UP',
      durationMs: 9_000, plays: 9_999, coverId: 'cover', tone: 'blue',
    }], '', 1, false)
    const page = useSearchPage(services, () => undefined)
    expect(page.vm.value.videos[0]).toMatchObject({ playCountLabel: '9999', durationLabel: '00:09' })
  })

  it('loads video detail, starts a selected part and navigates back', async () => {
    const services = await setup()
    const visited: string[] = []
    const page = useVideoDetailPage(services, 'video-1', (path) => visited.push(path))

    await page.actions.load()
    expect(page.vm.value).toMatchObject({ status: 'ready', alreadyFavorite: true })
    expect(page.vm.value.detail?.coverUrl).toBe('mock-cover-1')
    page.actions.openFavorite()
    page.actions.closeFavorite()
    page.actions.openFavorite()
    page.actions.selectFavoriteFolder('folder-live')
    await page.actions.addFavorite()
    expect(page.vm.value.favoriteDialogOpen).toBe(false)
    await page.actions.play('video-1-part-2')
    page.actions.back()
    expect(visited).toEqual(['/search'])
    expect(page.vm.value.playbackStarted).toBe(true)
  })

  it('surfaces a video detail loading failure', async () => {
    const services = await setup()
    const page = useVideoDetailPage(services, 'missing', () => undefined)
    await page.actions.load()
    expect(page.vm.value.status).toBe('error')
  })

  it('keeps the latest of 100 part selections when session responses arrive in reverse order', async () => {
    const services = await setup()
    const seed = await services.playback.create({ videoId: 'video-1', partId: 'video-1-part-1' })
    const replies: (() => void)[] = []
    vi.spyOn(services.playback, 'create').mockImplementation(input => new Promise(done => {
      replies.push(() => done({ ...seed, partId: input.partId }))
    }))
    const visited: string[] = []
    const scope = effectScope()
    const page = scope.run(() => useVideoDetailPage(services, 'video-1', path => visited.push(path)))!
    const pending = Array.from({ length: 100 }, (_, i) => page.actions.play('part-' + i))
    replies.reverse().forEach(reply => reply())
    await Promise.all(pending)
    expect(usePlayerStore().session?.partId).toBe('part-99')
    expect(visited).toEqual([])
    expect(page.vm.value.playbackStarted).toBe(true)
    scope.stop()
  })

  it('discards a pending detail play after leaving the page or replacing its route identity', async () => {
    const services = await setup()
    const seed = await services.playback.create({ videoId: 'video-1', partId: 'video-1-part-1' })
    let reply!: () => void
    vi.spyOn(services.playback, 'create').mockImplementation(() => new Promise(done => { reply = () => done(seed) }))
    const visited = vi.fn(), id = ref('video-1'), scope = effectScope()
    const page = scope.run(() => useVideoDetailPage(services, id, visited))!
    const first = page.actions.play('video-1-part-1')
    id.value = 'video-2'; reply(); await first
    expect(visited).not.toHaveBeenCalled()
    const second = page.actions.play('video-2-part-1')
    scope.stop(); reply(); await second
    expect(visited).not.toHaveBeenCalled()
  })

  it('reuses a live attached session on return without overwriting paused playbackIntent', async () => {
    const services = await setup()
    const playerStore = usePlayerStore()
    const seed = await services.playback.create({ videoId: 'video-1', partId: 'video-1-part-2' })
    playerStore.replace({ ...seed, playing: false, positionMs: 22_000 })
    playerStore.attached = true
    playerStore.playbackIntent = false
    const createSpy = vi.spyOn(services.playback, 'create')

    const page = useVideoDetailPage(services, 'video-1', () => undefined)
    await page.actions.load()
    await page.actions.autoplay()

    expect(createSpy).not.toHaveBeenCalled()
    expect(page.vm.value.playbackStarted).toBe(true)
    expect(playerStore.playbackIntent).toBe(false)
    expect(playerStore.session?.positionMs).toBe(22_000)
  })
})
