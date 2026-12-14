import { mockWebPipeline } from '@test/mockWebPipeline'
import { MockNativeTransport } from '@test/MockNativeTransport'
import { flushPromises, mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { defineComponent, h, nextTick } from 'vue'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import VideoTileContextMenu from '@/components/media/VideoTileContextMenu.vue'
import CloudFavoritesView from '@/pages/favorites/components/CloudFavoritesView.vue'
import WatchLaterView from '@/pages/favorites/components/WatchLaterView.vue'
import { useCloudFavoritesPage } from '@/pages/favorites/hooks/useCloudFavoritesPage'
import { useWatchLaterPage } from '@/pages/favorites/hooks/useWatchLaterPage'
import { SERVICES_KEY } from '@/services/context'
import { NativeServices } from '@/services/NativeServices'
import { useAuthStore } from '@/stores/auth'
import { useCloudFavoriteStore } from '@/stores/cloudFavorites'
import { useTileMenuStore } from '@/stores/tileMenu'
import { AppError } from '@/types/app'

async function createAuthenticatedServices() {
  const transport = new MockNativeTransport({ jobTickMs: 1, includeCollectedCloudFolders: true })
  const services = new NativeServices(transport, mockWebPipeline)
  const snapshot = await services.app.getBootstrapSnapshot()
  useAuthStore().replace(snapshot.authStatus, snapshot.user)
  return services
}

describe('Sprint 20 Pillar 3 — Cloud Favorites Organize & Watch Later Clear All', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
    if (typeof HTMLDialogElement !== 'undefined') {
      HTMLDialogElement.prototype.showModal ??= function () { this.setAttribute('open', '') }
      HTMLDialogElement.prototype.close ??= function () { this.removeAttribute('open') }
    }
  })

  it('shows 清理失效视频 strictly on created folders (0 DOM on collected), locks default focus on 取消, and cleans invalid items', async () => {
    const pinia = createPinia()
    setActivePinia(pinia)
    const services = await createAuthenticatedServices()
    const cleanSpy = vi.spyOn(services.cloudFavorites, 'cleanInvalid')
    const page = useCloudFavoritesPage(services, vi.fn())
    await page.actions.loadFolders(true)

    const defaultCreated = page.vm.value.createdFolders[0]!
    const collected = page.vm.value.collectedFolders[0]!
    expect(defaultCreated).toBeDefined()
    expect(collected).toBeDefined()

    // Collected (subscribed) folder -> strictly 0 DOM for 清理失效视频
    await page.actions.selectFolder(collected.id)
    const collectedWrapper = mount(CloudFavoritesView, {
      attachTo: document.body,
      global: { plugins: [pinia] },
      props: { model: page.vm.value },
    })
    await collectedWrapper.get('[data-testid="cloud-fav-more-popover"] button').trigger('click')
    await nextTick()
    expect(document.body.querySelector('[data-testid="cloud-fav-clean-invalid-btn"]')).toBeNull()
    collectedWrapper.unmount()

    // Created folder -> 清理失效视频 visible inside ··· popover & confirmation dialog defaults focus to 取消
    await page.actions.selectFolder(defaultCreated.id)
    expect(page.vm.value.videos.some((v) => v.invalid)).toBe(true)

    const Host = defineComponent({
      setup() {
        return () =>
          h(CloudFavoritesView, {
            model: page.vm.value,
            onOpenCleanInvalid: () => page.actions.openCleanInvalidDialog(),
            onCloseCleanInvalidDialog: () => page.actions.closeCleanInvalidDialog(),
            onConfirmCleanInvalid: () => { void page.actions.confirmCleanInvalid() },
          })
      },
    })
    const wrapper = mount(Host, {
      attachTo: document.body,
      global: { plugins: [pinia] },
    })

    await wrapper.get('[data-testid="cloud-fav-more-popover"] button').trigger('click')
    await nextTick()
    const cleanBtn = document.body.querySelector<HTMLButtonElement>('[data-testid="cloud-fav-clean-invalid-btn"]')
    expect(cleanBtn).not.toBeNull()
    expect(cleanBtn?.textContent).toContain('清理失效视频')

    cleanBtn!.click()
    await nextTick()
    await flushPromises()

    expect(page.vm.value.cleanInvalidDialog?.open).toBe(true)
    const cancelBtn = document.body.querySelector<HTMLButtonElement>('[data-testid="cloud-fav-clean-invalid-cancel"]')
    expect(cancelBtn).not.toBeNull()
    expect(document.activeElement).toBe(cancelBtn)

    // Failed cleanInvalid with raw English error -> humanized Chinese error, zero English leak
    cleanSpy.mockRejectedValueOnce(new Error('source error: upstream timeout'))
    await page.actions.confirmCleanInvalid()
    expect(page.vm.value.cleanInvalidDialog?.open).toBe(true)
    expect(page.vm.value.cleanInvalidDialog?.error).toBe('清理失效视频失败，请重试')
    expect(page.vm.value.cleanInvalidDialog?.error).not.toContain('source error')

    // Successful cleanInvalid -> refreshes resources & removes invalid videos
    cleanSpy.mockRestore()
    const cleanSpy2 = vi.spyOn(services.cloudFavorites, 'cleanInvalid')
    await page.actions.confirmCleanInvalid()
    await flushPromises()

    expect(cleanSpy2).toHaveBeenCalledWith(defaultCreated.id)
    expect(page.vm.value.cleanInvalidDialog?.open).toBe(false)
    expect(page.vm.value.videos.some((v) => v.invalid)).toBe(false)
    expect(page.vm.value.notice).toBe('已清理当前收藏夹内的失效视频')
    wrapper.unmount()
  })

  it('enforces triple-gate 0 DOM for move/copy in VideoTileContextMenu, rolls back failed move, and handles copy FAV_ALREADY_EXISTS / FAV_LIMIT_EXCEEDED', async () => {
    const pinia = createPinia()
    setActivePinia(pinia)
    const services = await createAuthenticatedServices()
    const page = useCloudFavoritesPage(services, vi.fn())
    await page.actions.loadFolders(true)

    const srcFolder = page.vm.value.createdFolders[0]!
    const targetFolder = page.vm.value.createdFolders[1]!
    const collectedFolder = page.vm.value.collectedFolders[0]!
    expect(srcFolder).toBeDefined()
    expect(targetFolder).toBeDefined()

    const Host = defineComponent({
      setup() {
        return () => [
          h(CloudFavoritesView, {
            model: page.vm.value,
            onOpenMoveVideo: (video) => page.actions.openMoveCopyDialog('move', video),
            onOpenCopyVideo: (video) => page.actions.openMoveCopyDialog('copy', video),
            onCloseMoveCopyDialog: () => page.actions.closeMoveCopyDialog(),
            onConfirmMoveCopy: (targetId) => { void page.actions.confirmMoveCopy(targetId) },
          }),
          h(VideoTileContextMenu),
        ]
      },
    })
    const wrapper = mount(Host, {
      attachTo: document.body,
      global: {
        plugins: [pinia],
        provide: { [SERVICES_KEY as symbol]: services },
      },
    })

    // Gate check 1: Collected folder -> 0 DOM for move/copy in VideoTileContextMenu
    await page.actions.selectFolder(collectedFolder.id)
    await nextTick()
    const collectedTileBtn = wrapper.find('[data-testid="video-card"] button[aria-label="更多操作"]')
    expect(collectedTileBtn.exists()).toBe(true)
    await collectedTileBtn.trigger('click')
    await nextTick()
    expect(document.body.querySelector('[data-testid="tile-menu-move"]')).toBeNull()
    expect(document.body.querySelector('[data-testid="tile-menu-copy"]')).toBeNull()
    useTileMenuStore().close()
    await nextTick()

    // Gate check 2: Created folder with >= 2 created folders -> BOTH move and copy appear in VideoTileContextMenu!
    await page.actions.selectFolder(srcFolder.id)
    await nextTick()
    const createdTileBtn = wrapper.find('[data-testid="video-card"] button[aria-label="更多操作"]')
    expect(createdTileBtn.exists()).toBe(true)
    await createdTileBtn.trigger('click')
    await nextTick()

    const moveMenuBtn = document.body.querySelector<HTMLButtonElement>('[data-testid="tile-menu-move"]')
    const copyMenuBtn = document.body.querySelector<HTMLButtonElement>('[data-testid="tile-menu-copy"]')
    expect(moveMenuBtn?.textContent).toContain('移至其他收藏夹')
    expect(copyMenuBtn?.textContent).toContain('复制到收藏夹')

    // Open Move dialog via menu click -> excludes srcFolder from target rows
    moveMenuBtn!.click()
    await nextTick()
    expect(page.vm.value.moveCopyDialog?.open).toBe(true)
    expect(page.vm.value.moveCopyDialog?.mode).toBe('move')
    const targetRows = Array.from(document.body.querySelectorAll<HTMLButtonElement>('[data-testid="cloud-move-target-row"]'))
    expect(targetRows.length).toBeGreaterThanOrEqual(1)
    expect(targetRows.every((row) => Number(row.dataset.folderId) !== srcFolder.id)).toBe(true)

    const movingVideo = page.vm.value.moveCopyDialog!.video!
    const initialSrcCount = page.vm.value.selectedFolder!.mediaCount
    const initialTargetCount = page.vm.value.createdFolders.find((f) => f.id === targetFolder.id)!.mediaCount

    // Move failure -> atomic rollback restores item & folder count!
    const moveSpy = vi.spyOn(services.cloudFavorites, 'moveResources').mockRejectedValueOnce(new Error('network error'))
    await page.actions.confirmMoveCopy(targetFolder.id)
    expect(page.vm.value.videos.some((v) => v.videoId === movingVideo.videoId)).toBe(true)
    expect(page.vm.value.selectedFolder!.mediaCount).toBe(initialSrcCount)
    expect(page.vm.value.moveCopyDialog?.open).toBe(true)
    expect(page.vm.value.moveCopyDialog?.error).toBe('移动视频失败，请重试')

    // Move success -> removes item from source, updates source & target counts!
    moveSpy.mockRestore()
    const moveSpy2 = vi.spyOn(services.cloudFavorites, 'moveResources')
    await page.actions.confirmMoveCopy(targetFolder.id)
    expect(moveSpy2).toHaveBeenCalledWith({
      srcFolderId: srcFolder.id,
      targetFolderId: targetFolder.id,
      aids: [movingVideo.aid],
    })
    expect(page.vm.value.moveCopyDialog?.open).toBe(false)
    expect(page.vm.value.videos.some((v) => v.videoId === movingVideo.videoId)).toBe(false)
    expect(page.vm.value.selectedFolder!.mediaCount).toBe(initialSrcCount - 1)
    expect(page.vm.value.createdFolders.find((f) => f.id === targetFolder.id)!.mediaCount).toBe(initialTargetCount + 1)
    expect(page.vm.value.notice).toBe(`已移至「${targetFolder.title}」`)

    // Copy flow -> keeps source intact; duplicate triggers FAV_ALREADY_EXISTS humanized message!
    const remainingValid = page.vm.value.videos.find((v) => !v.invalid && v.aid && v.aid > 0)!
    page.actions.openMoveCopyDialog('copy', remainingValid)
    await nextTick()
    expect(page.vm.value.moveCopyDialog?.mode).toBe('copy')

    const copySpy = vi.spyOn(services.cloudFavorites, 'copyResources')
    await page.actions.confirmMoveCopy(targetFolder.id)
    expect(copySpy).toHaveBeenCalledWith({
      srcFolderId: srcFolder.id,
      targetFolderId: targetFolder.id,
      aids: [remainingValid.aid],
    })
    expect(page.vm.value.videos.some((v) => v.videoId === remainingValid.videoId)).toBe(true)
    expect(page.vm.value.notice).toBe(`已复制到「${targetFolder.title}」`)

    // Copying same video again hits mock FAV_ALREADY_EXISTS -> clean Chinese hint
    page.actions.openMoveCopyDialog('copy', remainingValid)
    await page.actions.confirmMoveCopy(targetFolder.id)
    expect(page.vm.value.moveCopyDialog?.open).toBe(true)
    expect(page.vm.value.moveCopyDialog?.error).toBe('该视频已在目标收藏夹中')

    // FAV_LIMIT_EXCEEDED -> clean Chinese hint
    copySpy.mockRejectedValueOnce(new AppError('FAV_LIMIT_EXCEEDED', false, 'limit reached'))
    await page.actions.confirmMoveCopy(targetFolder.id)
    expect(page.vm.value.moveCopyDialog?.error).toBe('目标收藏夹数量已达上限')
    page.actions.closeMoveCopyDialog()

    // Gate check 3: Only 1 created folder -> strictly 0 DOM for move/copy!
    const cloudStore = useCloudFavoriteStore()
    cloudStore.setFolders(cloudStore.mid, [cloudStore.folders.find((f) => f.id === srcFolder.id)!])
    await nextTick()
    const singleCreatedTileBtn = wrapper.find('[data-testid="video-card"] button[aria-label="更多操作"]')
    await singleCreatedTileBtn.trigger('click')
    await nextTick()
    expect(document.body.querySelector('[data-testid="tile-menu-move"]')).toBeNull()
    expect(document.body.querySelector('[data-testid="tile-menu-copy"]')).toBeNull()
    useTileMenuStore().close()

    wrapper.unmount()
  })

  it('tucks 清除已看完 + 清空稍后再看 inside ··· popover, locks confirm default focus on 取消, and executes watchLater.clearAll()', async () => {
    const pinia = createPinia()
    setActivePinia(pinia)
    const services = await createAuthenticatedServices()
    const clearAllSpy = vi.spyOn(services.watchLater, 'clearAll')
    const page = useWatchLaterPage(services, vi.fn())
    await page.actions.load()
    expect(page.vm.value.total).toBeGreaterThan(0)

    const Host = defineComponent({
      setup() {
        return () =>
          h(WatchLaterView, {
            model: page.vm.value,
            refreshHandler: page.actions.refresh,
            onClearViewed: () => { void page.actions.clearViewed() },
            onOpenClearAll: () => page.actions.openClearAllDialog(),
            onCloseClearAll: () => page.actions.closeClearAllDialog(),
            onConfirmClearAll: () => { void page.actions.confirmClearAll() },
          })
      },
    })
    const wrapper = mount(Host, {
      attachTo: document.body,
      global: { plugins: [pinia] },
    })

    // Open ··· popover -> exposes both 清除已看完 and danger 清空稍后再看
    await wrapper.get('[data-testid="watch-later-more-popover"] button').trigger('click')
    await nextTick()
    expect(document.body.querySelector('[data-testid="watch-later-clear-viewed-btn"]')).not.toBeNull()
    const clearAllMenuBtn = document.body.querySelector<HTMLButtonElement>('[data-testid="watch-later-clear-all-btn"]')
    expect(clearAllMenuBtn).not.toBeNull()
    expect(clearAllMenuBtn?.textContent).toContain('清空稍后再看')

    // Open confirmation dialog -> default focus strictly locked on 取消!
    clearAllMenuBtn!.click()
    await nextTick()
    await flushPromises()
    expect(page.vm.value.clearAllDialogOpen).toBe(true)
    const cancelBtn = document.body.querySelector<HTMLButtonElement>('[data-testid="watch-later-clear-all-cancel"]')
    expect(cancelBtn).not.toBeNull()
    expect(document.activeElement).toBe(cancelBtn)

    // Cancelling invokes 0 RPC calls
    cancelBtn!.click()
    await nextTick()
    expect(page.vm.value.clearAllDialogOpen).toBe(false)
    expect(clearAllSpy).toHaveBeenCalledTimes(0)

    // Failed clearAll rolls back all items atomically with humanized Chinese error
    const initialCount = page.vm.value.videos.length
    page.actions.openClearAllDialog()
    clearAllSpy.mockRejectedValueOnce(new Error('Bilibili returned API code -352: risk'))
    await page.actions.confirmClearAll()
    expect(page.vm.value.videos).toHaveLength(initialCount)
    expect(page.vm.value.clearAllDialogOpen).toBe(true)
    expect(page.vm.value.clearAllError).toBe('请求过于频繁或触发安全校验，请稍后再试')
    expect(page.vm.value.clearAllError).not.toContain('-352')

    // Confirmed clearAll empties WatchLater cleanly
    clearAllSpy.mockRestore()
    const clearAllSpy2 = vi.spyOn(services.watchLater, 'clearAll')
    await page.actions.confirmClearAll()
    expect(clearAllSpy2).toHaveBeenCalledTimes(1)
    expect(page.vm.value.clearAllDialogOpen).toBe(false)
    expect(page.vm.value.total).toBe(0)
    expect(page.vm.value.videos).toEqual([])
    expect(page.vm.value.status).toBe('empty')
    expect(page.vm.value.notice).toBe('已清空稍后再看')

    wrapper.unmount()
  })
})
