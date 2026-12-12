import { mockWebPipeline } from '@test/mockWebPipeline'
import { MockNativeTransport } from '@test/MockNativeTransport'
import { mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { useAppBootstrap } from '@/app/bootstrap/useAppBootstrap'
import CloudFavoritesView from '@/pages/favorites/components/CloudFavoritesView.vue'
import { useCloudFavoritesPage } from '@/pages/favorites/hooks/useCloudFavoritesPage'
import { NativeServices } from '@/services/NativeServices'
import { useAuthStore } from '@/stores/auth'
import { useFavoriteStore } from '@/stores/favorites'
import { useQueueStore } from '@/stores/queue'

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
