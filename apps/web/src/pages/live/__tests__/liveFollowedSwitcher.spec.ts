import { mockWebPipeline } from '@test/mockWebPipeline'
import { MockNativeTransport } from '@test/MockNativeTransport'
import { flushPromises, mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { defineComponent, nextTick, provide, ref } from 'vue'
import { createMemoryHistory, createRouter } from 'vue-router'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { useAppBootstrap } from '@/app/bootstrap/useAppBootstrap'
import liveFollowedDrawerSource from '@/pages/live/components/LiveFollowedDrawer.vue?raw'
import LiveRoomView from '@/pages/live/components/LiveRoomView.vue'
import {
  useLiveRoomPage,
  type LiveStreamPlayerLike,
} from '@/pages/live/hooks/useLiveRoomPage'
import LiveRoomPage from '@/pages/live/room.vue'
import type { LiveDanmakuClientOptions } from '@/playback/LiveDanmakuClient'
import type { LiveStreamPlayerOptions, LiveStreamPlayerState } from '@/playback/LiveStreamPlayer'
import { SERVICES_KEY } from '@/services/context'
import { NativeServices } from '@/services/NativeServices'
import { useAuthStore } from '@/stores/auth'
import { AppError } from '@/types/app'
import type { LiveRoomSummary, LiveRoomsPage } from '@/types/live'

if (typeof HTMLDialogElement !== 'undefined' && !HTMLDialogElement.prototype.showModal) {
  HTMLDialogElement.prototype.showModal = function showModal(this: HTMLDialogElement) {
    this.setAttribute('open', '')
  }
}

class FakeLiveSocket {
  static instances: FakeLiveSocket[] = []
  readonly url: string
  binaryType = 'arraybuffer'
  readyState = 1
  closed = false
  onopen: (() => void) | null = null
  onmessage: ((event: MessageEvent) => void) | null = null
  onerror: (() => void) | null = null
  onclose: (() => void) | null = null

  constructor(url: string) {
    this.url = url
    FakeLiveSocket.instances.push(this)
    queueMicrotask(() => {
      if (!this.closed) this.onopen?.()
    })
  }

  send(_data: unknown) {}

  close() {
    this.closed = true
    this.readyState = 3
  }
}

class FakeStreamPlayer implements LiveStreamPlayerLike {
  static instances: FakeStreamPlayer[] = []
  state: LiveStreamPlayerState = 'idle'
  hasActiveTimer = false
  destroyed = false
  loadedUrls: string[] = []
  readonly options: LiveStreamPlayerOptions

  constructor(options: LiveStreamPlayerOptions) {
    this.options = options
    FakeStreamPlayer.instances.push(this)
  }

  async load(playlistUrl: string): Promise<void> {
    this.loadedUrls.push(playlistUrl)
    this.hasActiveTimer = true
    this.state = 'playing'
    this.options.onStateChange?.('playing')
  }

  async reload(): Promise<void> {
    this.state = 'playing'
    this.options.onStateChange?.('playing')
  }

  pause(): void {}

  async play(): Promise<void> {
    this.state = 'playing'
  }

  destroy(): void {
    this.destroyed = true
    this.hasActiveTimer = false
    this.state = 'idle'
  }
}

const FOLLOWED_FIXTURE: LiveRoomSummary[] = [
  {
    roomId: 21452505,
    uid: '10001',
    title: '深夜黑胶试听室',
    uname: '音乐现场',
    avatarUrl: 'mock-avatar-1',
    coverUrl: 'mock-cover-1',
    online: 18_400,
    areaName: '电台',
    parentAreaName: '音乐',
    liveStatus: 1,
  },
  {
    roomId: 7734200,
    uid: '10002',
    title: '城市霓虹合成器现场',
    uname: '城市留声机',
    avatarUrl: 'mock-avatar-2',
    coverUrl: 'mock-cover-2',
    online: 9_650,
    areaName: '电子音乐',
    parentAreaName: '音乐',
    liveStatus: 1,
  },
]

async function setup() {
  const transport = new MockNativeTransport({ jobTickMs: 1 })
  const services = new NativeServices(transport, mockWebPipeline)
  await useAppBootstrap(services).start()
  return { transport, services }
}

function mountLiveRoomHarness(
  services: NativeServices,
  initialRoomId: string | number,
  callbacks: {
    onPush?: (path: string) => void
    onReplace?: (path: string) => void
  } = {},
) {
  const roomIdRef = ref<string | number>(initialRoomId)
  let roomApi!: ReturnType<typeof useLiveRoomPage>

  const Host = defineComponent({
    components: { LiveRoomView },
    setup() {
      roomApi = useLiveRoomPage(
        services,
        roomIdRef,
        (path) => callbacks.onPush?.(path),
        {
          webSocketCtor: FakeLiveSocket as unknown as LiveDanmakuClientOptions['webSocketCtor'],
          heartbeatIntervalMs: 5_000,
          createStreamPlayer: (opts) => new FakeStreamPlayer(opts),
          replaceNavigate: (path) => {
            callbacks.onReplace?.(path)
            const match = /^\/live\/(\d+)$/.exec(path)
            if (match?.[1]) {
              roomIdRef.value = match[1]
            }
          },
        },
      )
      return { roomApi }
    },
    template: `
      <LiveRoomView
        :model="roomApi.vm.value"
        :attach-video="roomApi.actions.attachVideo"
        @open-followed-drawer="roomApi.actions.openFollowedDrawer"
        @close-followed-drawer="roomApi.actions.closeFollowedDrawer"
        @refresh-followed-drawer="roomApi.actions.refreshFollowedDrawer"
        @load-more-followed-rooms="roomApi.actions.loadMoreFollowedRooms"
        @switch-followed-room="roomApi.actions.switchFollowedRoom"
        @toggle-fullscreen="roomApi.actions.toggleFullscreen"
      />
    `,
  })

  const wrapper = mount(Host)
  return { wrapper, roomApi, roomIdRef }
}

describe('LiveRoom followed streamer quick-switcher drawer (Pillar 2)', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
    FakeLiveSocket.instances = []
    FakeStreamPlayer.instances = []
  })

  it('renders strictly 0 DOM in guest mode and in fullscreen mode, with 0 live.followed RPC calls', async () => {
    const { services } = await setup()
    const followedSpy = vi.spyOn(services.live, 'followed')
    const authStore = useAuthStore()

    // 1. Guest mode -> 0 DOM, 0 RPC
    authStore.status = 'anonymous'
    authStore.user = null
    const guest = mountLiveRoomHarness(services, 21452505)
    await guest.roomApi.actions.load()
    await nextTick()

    expect(followedSpy).not.toHaveBeenCalled()
    expect(guest.wrapper.find('[data-testid="live-followed-switcher"]').exists()).toBe(false)
    expect(guest.wrapper.find('[data-testid="live-followed-drawer"]').exists()).toBe(false)

    // Imperative open in guest mode stays no-op
    guest.roomApi.actions.openFollowedDrawer()
    await flushPromises()
    expect(followedSpy).not.toHaveBeenCalled()
    expect(guest.wrapper.find('[data-testid="live-followed-drawer"]').exists()).toBe(false)
    guest.wrapper.unmount()

    // 2. Authenticated mode -> switcher exists, still 0 RPC before click; fullscreen -> 0 DOM
    authStore.status = 'authenticated'
    authStore.user = { userId: '10000', displayName: 'Tester', avatarId: '' }
    const authed = mountLiveRoomHarness(services, 21452505)
    await authed.roomApi.actions.load()
    await nextTick()

    expect(followedSpy).not.toHaveBeenCalled()
    expect(authed.wrapper.find('[data-testid="live-followed-switcher"]').exists()).toBe(true)

    await authed.roomApi.actions.toggleFullscreen()
    await nextTick()
    expect(authed.roomApi.vm.value.fullscreen).toBe(true)
    expect(authed.wrapper.find('[data-testid="live-followed-switcher"]').exists()).toBe(false)
    expect(authed.wrapper.find('[data-testid="live-followed-drawer"]').exists()).toBe(false)
    expect(followedSpy).not.toHaveBeenCalled()

    authed.wrapper.unmount()
  })

  it('lazy-loads services.live.followed(1) only on click, shows loading skeleton then list, highlights and disables current room', async () => {
    const { services } = await setup()
    let resolveFollowed!: (page: LiveRoomsPage) => void
    const followedSpy = vi
      .spyOn(services.live, 'followed')
      .mockImplementationOnce(
        () => new Promise<LiveRoomsPage>((resolve) => { resolveFollowed = resolve }),
      )

    const pushPaths: string[] = []
    const replacePaths: string[] = []
    const { wrapper, roomApi } = mountLiveRoomHarness(services, 21452505, {
      onPush: (p) => pushPaths.push(p),
      onReplace: (p) => replacePaths.push(p),
    })

    await roomApi.actions.load()
    await nextTick()

    // Initial room entry -> 0 live.followed RPCs
    expect(followedSpy).not.toHaveBeenCalled()
    expect(wrapper.find('[data-testid="live-followed-drawer"]').exists()).toBe(false)

    // Click topbar switcher -> triggers lazy RPC & shows 5-row skeleton
    await wrapper.find('[data-testid="live-followed-switcher"]').trigger('click')
    await nextTick()

    expect(followedSpy).toHaveBeenCalledTimes(1)
    expect(followedSpy).toHaveBeenCalledWith(1)
    expect(wrapper.find('[data-testid="live-followed-drawer"]').exists()).toBe(true)
    // Single drawer title (zero duplicate headings)
    expect(wrapper.findAll('h2').filter((el) => el.text().trim() === '在播关注')).toHaveLength(1)
    expect(wrapper.findAll('.followed-skeleton-row')).toHaveLength(5)

    // Resolve with 2 followed live rooms
    resolveFollowed({
      items: FOLLOWED_FIXTURE,
      page: 1,
      hasMore: false,
    })
    await flushPromises()

    const rows = wrapper.findAll('[data-testid="live-followed-row"]')
    expect(rows).toHaveLength(2)

    const currentRow = rows[0]!
    const otherRow = rows[1]!
    expect(currentRow.classes()).toContain('is-current')
    expect(currentRow.attributes('disabled')).toBeDefined()
    expect(currentRow.attributes('aria-current')).toBe('page')
    expect(currentRow.text()).toContain('当前播放')

    expect(otherRow.classes()).not.toContain('is-current')
    expect(otherRow.attributes('disabled')).toBeUndefined()
    expect(otherRow.attributes('aria-current')).toBeUndefined()

    // Pure 16:9 thumbnail without any badge/text overlay
    expect(currentRow.find('.followed-live-thumb img').exists()).toBe(true)
    expect(currentRow.find('.followed-live-thumb').text().trim()).toBe('')

    // Clicking current room is disabled / no-op (zero navigation, zero reload)
    const detailSpy = vi.spyOn(services.live, 'roomDetail')
    await currentRow.trigger('click')
    roomApi.actions.switchFollowedRoom(21452505)
    await flushPromises()
    expect(pushPaths).toEqual([])
    expect(replacePaths).toEqual([])
    expect(detailSpy).not.toHaveBeenCalled()

    wrapper.unmount()
  })

  it('handles empty state, humanized Chinese error state, retry recovery, and manual refresh', async () => {
    const { services } = await setup()
    const followedSpy = vi
      .spyOn(services.live, 'followed')
      .mockResolvedValueOnce({ items: [], page: 1, hasMore: false })
      .mockRejectedValueOnce(new AppError('RATE_LIMITED', true))
      .mockResolvedValueOnce({ items: FOLLOWED_FIXTURE, page: 1, hasMore: false })

    const { wrapper, roomApi } = mountLiveRoomHarness(services, 21452505)
    await roomApi.actions.load()
    await nextTick()

    // 1. Empty state
    await wrapper.find('[data-testid="live-followed-switcher"]').trigger('click')
    await flushPromises()
    expect(wrapper.find('[data-testid="live-followed-empty"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="live-followed-empty"]').text()).toContain('暂无关注的 UP 主正在直播')

    // 2. Refresh -> Error state with humanized Chinese message (no raw error code)
    await wrapper.find('[data-testid="live-followed-refresh"]').trigger('click')
    await flushPromises()
    const errorBox = wrapper.find('[data-testid="live-followed-error"]')
    expect(errorBox.exists()).toBe(true)
    expect(errorBox.text()).not.toContain('RATE_LIMITED')
    expect(errorBox.text()).toContain('请求过于频繁')

    // 3. Click Retry -> recovers cleanly to list
    await errorBox.find('button').trigger('click')
    await flushPromises()
    expect(followedSpy).toHaveBeenCalledTimes(3)
    expect(wrapper.find('[data-testid="live-followed-error"]').exists()).toBe(false)
    expect(wrapper.findAll('[data-testid="live-followed-row"]')).toHaveLength(2)

    wrapper.unmount()
  })

  it('closes drawer immediately, navigates via replaceNavigate (/live/{target}), and destroys old stream player, timers, danmaku WS, and proxy handles before entering new room', async () => {
    const { services } = await setup()
    vi.spyOn(services.live, 'followed').mockResolvedValue({
      items: FOLLOWED_FIXTURE,
      page: 1,
      hasMore: false,
    })
    const releasePlaySpy = vi.spyOn(services.live, 'releasePlay')

    const pushPaths: string[] = []
    const replacePaths: string[] = []
    const { wrapper, roomApi } = mountLiveRoomHarness(services, 21452505, {
      onPush: (p) => pushPaths.push(p),
      onReplace: (p) => replacePaths.push(p),
    })

    await roomApi.actions.load()
    await flushPromises()

    expect(FakeStreamPlayer.instances).toHaveLength(1)
    const oldPlayer = FakeStreamPlayer.instances[0]!
    expect(oldPlayer.destroyed).toBe(false)
    expect(oldPlayer.hasActiveTimer).toBe(true)
    expect(FakeLiveSocket.instances).toHaveLength(1)
    const oldSocket = FakeLiveSocket.instances[0]!
    expect(oldSocket.closed).toBe(false)
    expect(roomApi.getActiveSocketCount()).toBe(1)

    // Open drawer & click second live room (7734200)
    await wrapper.find('[data-testid="live-followed-switcher"]').trigger('click')
    await flushPromises()
    expect(roomApi.vm.value.followedDrawer.open).toBe(true)

    const targetRow = wrapper.find('[data-testid="live-followed-row"][data-room-id="7734200"]')
    expect(targetRow.exists()).toBe(true)
    await targetRow.trigger('click')

    // Drawer closes immediately & uses replace (NOT push!)
    expect(roomApi.vm.value.followedDrawer.open).toBe(false)
    expect(replacePaths).toEqual(['/live/7734200'])
    expect(pushPaths).toEqual([])

    await flushPromises()

    // Old room resources are 100% cleaned up before/during entering room 7734200
    expect(oldPlayer.destroyed).toBe(true)
    expect(oldPlayer.hasActiveTimer).toBe(false)
    expect(oldSocket.closed).toBe(true)
    expect(releasePlaySpy).toHaveBeenCalled()

    // New room loaded cleanly with exactly 1 active socket & 1 live player
    expect(roomApi.vm.value.roomId).toBe(7734200)
    expect(roomApi.getActiveSocketCount()).toBe(1)
    expect(FakeStreamPlayer.instances).toHaveLength(2)
    expect(FakeStreamPlayer.instances[1]!.destroyed).toBe(false)

    wrapper.unmount()
    expect(FakeStreamPlayer.instances[1]!.destroyed).toBe(true)
    expect(roomApi.getActiveSocketCount()).toBe(0)
    expect(roomApi.hasActiveTimers()).toBe(false)
  })

  it('room.vue delegates quick room switching to router.replace rather than router.push', async () => {
    const { services } = await setup()
    vi.spyOn(services.live, 'followed').mockResolvedValue({
      items: FOLLOWED_FIXTURE,
      page: 1,
      hasMore: false,
    })

    const router = createRouter({
      history: createMemoryHistory(),
      routes: [
        { path: '/live/:roomId', name: 'live-room', component: LiveRoomPage, props: true },
        { path: '/login', name: 'login', component: { template: '<div />' } },
      ],
    })
    await router.push('/live/21452505')
    await router.isReady()

    const pushSpy = vi.spyOn(router, 'push')
    const replaceSpy = vi.spyOn(router, 'replace')

    const Shell = defineComponent({
      components: { LiveRoomPage },
      setup() {
        provide(SERVICES_KEY, services)
        return {}
      },
      template: '<LiveRoomPage :room-id="String($route.params.roomId)" />',
    })

    const wrapper = mount(Shell, {
      global: {
        plugins: [router],
      },
    })
    await flushPromises()

    await wrapper.find('[data-testid="live-followed-switcher"]').trigger('click')
    await flushPromises()

    const targetRow = wrapper.find('[data-testid="live-followed-row"][data-room-id="7734200"]')
    expect(targetRow.exists()).toBe(true)
    await targetRow.trigger('click')
    await flushPromises()

    expect(replaceSpy).toHaveBeenCalledWith('/live/7734200')
    expect(pushSpy).not.toHaveBeenCalled()
    expect(router.currentRoute.value.fullPath).toBe('/live/7734200')

    wrapper.unmount()
  })

  it('keeps current-playing drawer row at full opacity: 1 even when disabled and adheres to CSS redlines (S24-UI-01 / S24-UX2-01)', () => {
    expect(liveFollowedDrawerSource).toMatch(
      /\.followed-live-row\.is-current,\s*\.followed-live-row\.is-current:disabled\s*\{[^}]*opacity:\s*1;/,
    )
    expect(liveFollowedDrawerSource).not.toMatch(/:global\(\s*(?::root|html)\b/)
    expect(liveFollowedDrawerSource).not.toMatch(/backdrop-filter/i)
    expect(liveFollowedDrawerSource).not.toMatch(/box-sizing|boxSizing/)
  })
})
