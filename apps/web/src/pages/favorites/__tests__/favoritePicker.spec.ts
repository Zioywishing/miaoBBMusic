import { mockWebPipeline } from '@test/mockWebPipeline'
import { MockNativeTransport } from '@test/MockNativeTransport'
import { mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { nextTick } from 'vue'
import { createMemoryHistory, createRouter } from 'vue-router'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { useAppBootstrap } from '@/app/bootstrap/useAppBootstrap'
import FavoritePickerDialog from '@/components/video/FavoritePickerDialog.vue'
import { SERVICES_KEY } from '@/services/context'
import { NativeServices } from '@/services/NativeServices'
import { useAuthStore } from '@/stores/auth'
import { useCatalogStore } from '@/stores/catalog'
import { useCloudFavoriteStore } from '@/stores/cloudFavorites'
import { AppError } from '@/types/app'

async function setup() {
  const services = new NativeServices(new MockNativeTransport({ jobTickMs: 1 }), mockWebPipeline)
  await useAppBootstrap(services).start()
  return services
}

describe('Step 3A: cloudFavorites store, catalog store, and FavoritePickerDialog', () => {
  beforeEach(() => {
    if (typeof HTMLDialogElement !== 'undefined') {
      HTMLDialogElement.prototype.showModal ??= function () { this.setAttribute('open', '') }
      HTMLDialogElement.prototype.close ??= function () { this.removeAttribute('open') }
    }
    setActivePinia(createPinia())
  })

  it('tracks cloud favorites folders, resources pagination, and deal mutations', () => {
    const store = useCloudFavoriteStore()
    store.setFolders('user-1', [
      { id: 1, fid: 10, mid: 'user-1', title: '默认收藏夹', coverId: null, mediaCount: 2, attr: 0, isPrivate: false, isDefault: true, favState: true },
      { id: 2, fid: 20, mid: 'user-1', title: '私密歌单', coverId: null, mediaCount: 0, attr: 3, isPrivate: true, isDefault: false, favState: false },
    ])
    expect(store.selectedFolder?.id).toBe(1)

    store.completeResources({
      folderId: 1,
      title: '默认收藏夹',
      coverId: 'c1',
      mediaCount: 2,
      items: [{ videoId: 'v1', bvid: 'BV1', title: 'T1', authorName: 'A1', durationMs: 1000, plays: 10, coverId: 'c1', tone: 'blue', invalid: false }],
      page: 1,
      pageSize: 20,
      hasMore: true,
    }, false)
    store.completeResources({
      folderId: 1,
      title: '默认收藏夹',
      coverId: 'c1',
      mediaCount: 2,
      items: [
        { videoId: 'v1', bvid: 'BV1', title: 'T1', authorName: 'A1', durationMs: 1000, plays: 10, coverId: 'c1', tone: 'blue', invalid: false },
        { videoId: 'v2', bvid: 'BV2', title: 'T2', authorName: 'A2', durationMs: 2000, plays: 20, coverId: 'c2', tone: 'pink', invalid: false },
      ],
      page: 2,
      pageSize: 20,
      hasMore: false,
    }, true)
    expect(store.selectedBucket?.items).toHaveLength(2)

    store.applyDeal('v1', [2], [1])
    expect(store.folders[0]!.mediaCount).toBe(1)
    expect(store.folders[1]!.mediaCount).toBe(1)
    expect(store.bucket(1)?.items.map((i) => i.videoId)).toEqual(['v2'])
  })

  it('tracks catalog search filters and UP user search state', () => {
    const catalog = useCatalogStore()
    catalog.setActiveTab('user')
    catalog.setOrder('click')
    catalog.setDuration(2)
    expect(catalog.activeTab).toBe('user')
    expect(catalog.order).toBe('click')
    expect(catalog.duration).toBe(2)

    catalog.beginUsers('音乐', false)
    catalog.completeUsers([
      { mid: '10001', name: '音乐现场', avatarId: 'a1', sign: 's', fans: 100, videos: 10, level: 6, officialDesc: null, isLive: false, isFollowing: false },
    ], 'page-2', 8, false)
    catalog.setUserFollowing('10001', true, 1)
    expect(catalog.users[0]).toMatchObject({ isFollowing: true, fans: 101 })

    catalog.resetFilters()
    expect(catalog.order).toBe('totalrank')
    expect(catalog.duration).toBe(0)
  })

  it('combines local checkbox diff and cloud folder deal with optimistic update and rollback on failure', async () => {
    const pinia = createPinia()
    setActivePinia(pinia)
    const services = await setup()
    const router = createRouter({
      history: createMemoryHistory(),
      routes: [{ path: '/', component: { template: '<div />' } }, { path: '/login', component: { template: '<div />' } }],
    })
    await router.push('/')
    await router.isReady()

    const dealSpy = vi.spyOn(services.cloudFavorites, 'deal')
    const wrapper = mount(FavoritePickerDialog, {
      attachTo: document.body,
      global: {
        plugins: [pinia, router],
        provide: { [SERVICES_KEY as symbol]: services },
      },
      props: {
        open: true,
        videoId: 'video-8',
        aid: 100_008,
        favoriteFolders: [
          { nodeId: 'root', label: '本地收藏', depth: 0 },
          { nodeId: 'folder-ktv', label: 'KTV 必点', depth: 1 },
        ],
        localCheckedIds: ['folder-ktv'],
      },
    })

    await vi.waitFor(() => expect(wrapper.text()).toContain('私密练唱歌单'))

    const checkboxes = wrapper.findAll('input[type="checkbox"]')
    await checkboxes[0]!.setValue(true)
    await checkboxes[4]!.setValue(true)

    dealSpy.mockRejectedValueOnce(new AppError('SOURCE_ERROR', true, 'network'))
    await wrapper.findAll('button').find((btn) => btn.text() === '完成')!.trigger('click')
    await nextTick()

    expect(wrapper.emitted('saveLocal')?.[0]).toEqual([{ addNodeIds: ['root'], removeNodeIds: [] }])
    expect(wrapper.emitted('cloudChanged')).toEqual([
      [{ favorited: true, delta: 1 }],
      [{ favorited: false, delta: -1 }],
    ])
    expect(wrapper.text()).toContain('云端收藏保存失败')

    await wrapper.findAll('button').find((btn) => btn.text() === '重试')!.trigger('click')
    await vi.waitFor(() => expect(wrapper.emitted('close')).toHaveLength(1))
    expect(wrapper.emitted('cloudChanged')?.at(-1)).toEqual([{ favorited: true, delta: 1 }])
    wrapper.unmount()
  })

  it('shows login prompt in cloud section when anonymous without blocking local favorites', async () => {
    const pinia = createPinia()
    setActivePinia(pinia)
    const services = await setup()
    useAuthStore(pinia).replace('anonymous', null)
    const router = createRouter({
      history: createMemoryHistory(),
      routes: [{ path: '/', component: { template: '<div />' } }, { path: '/login', component: { template: '<div />' } }],
    })
    await router.push('/')
    await router.isReady()

    const wrapper = mount(FavoritePickerDialog, {
      attachTo: document.body,
      global: {
        plugins: [pinia, router],
        provide: { [SERVICES_KEY as symbol]: services },
      },
      props: {
        open: true,
        videoId: 'video-1',
        favoriteFolders: [{ nodeId: 'root', label: '本地收藏', depth: 0 }],
        localCheckedIds: [],
      },
    })

    expect(wrapper.text()).toContain('登录后可同步到 B 站云端收藏夹')
    expect(wrapper.text()).toContain('去登录')
    await wrapper.findAll('button').find((btn) => btn.text() === '去登录')!.trigger('click')
    await vi.waitFor(() => expect(router.currentRoute.value.path).toBe('/login'))
    wrapper.unmount()
  })

  it('defensively filters out collected (subscribed) folders from the cloud picker list', async () => {
    const pinia = createPinia()
    setActivePinia(pinia)
    const transport = new MockNativeTransport({ jobTickMs: 1, includeCollectedCloudFolders: true })
    const services = new NativeServices(transport, mockWebPipeline)
    await useAppBootstrap(services).start()
    const router = createRouter({
      history: createMemoryHistory(),
      routes: [{ path: '/', component: { template: '<div />' } }, { path: '/login', component: { template: '<div />' } }],
    })
    await router.push('/')
    await router.isReady()

    // Even if backend/mock ever returned a collected folder, FavoritePickerDialog MUST filter it out
    vi.spyOn(services.cloudFavorites, 'folders').mockResolvedValueOnce({
      mid: 'user-1',
      folders: [
        { id: 101, fid: 1, mid: 'user-1', title: '默认收藏夹', intro: null, coverId: null, mediaCount: 4, attr: 0, isPrivate: false, isDefault: true, favState: false, ownership: 'created' },
        { id: 901, fid: 9, mid: 'other-1', title: '公开古典音乐收藏', intro: null, coverId: null, mediaCount: 2, attr: 0, isPrivate: false, isDefault: false, favState: true, ownership: 'collected', ownerName: '古典乐策展人' },
      ],
    })

    const wrapper = mount(FavoritePickerDialog, {
      attachTo: document.body,
      global: {
        plugins: [pinia, router],
        provide: { [SERVICES_KEY as symbol]: services },
      },
      props: {
        open: true,
        videoId: 'video-1',
        aid: 100_001,
        favoriteFolders: [{ nodeId: 'root', label: '本地收藏', depth: 0 }],
        localCheckedIds: [],
      },
    })

    await vi.waitFor(() => expect(wrapper.text()).toContain('默认收藏夹'))
    expect(wrapper.text()).not.toContain('公开古典音乐收藏')
    wrapper.unmount()
  })
})
