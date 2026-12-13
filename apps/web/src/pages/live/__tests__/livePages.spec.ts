import { mockWebPipeline } from '@test/mockWebPipeline'
import { MockNativeTransport } from '@test/MockNativeTransport'
import { mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { defineComponent } from 'vue'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { useAppBootstrap } from '@/app/bootstrap/useAppBootstrap'
import { buildCommandItems } from '@/components/command/commandRegistry'
import { encodeLivePacket, LIVE_WS_OP_NOTIFICATION, type LiveDanmakuClientOptions } from '@/playback/LiveDanmakuClient'
import LivePageView from '@/pages/live/components/LivePageView.vue'
import LiveRoomView from '@/pages/live/components/LiveRoomView.vue'
import { useLivePage } from '@/pages/live/hooks/useLivePage'
import { useSearchPage } from '@/pages/search/hooks/useSearchPage'
import { MAX_LIVE_CHAT_MESSAGES, useLiveRoomPage } from '@/pages/live/hooks/useLiveRoomPage'
import { NativeServices } from '@/services/NativeServices'
import { useAuthStore } from '@/stores/auth'
import { usePlayerStore } from '@/stores/player'

class FakeLiveSocket {
  static instances: FakeLiveSocket[] = []
  readonly url: string
  binaryType = 'arraybuffer'
  readyState = 1
  closed = false
  sent: unknown[] = []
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

  send(data: unknown) {
    this.sent.push(data)
  }

  close() {
    this.closed = true
    this.readyState = 3
  }

  emitDanmaku(uname: string, text: string, uid = 20001) {
    const payload = JSON.stringify({
      cmd: 'DANMU_MSG',
      info: [[0, 1, 25, 0xffffff], text, [uid, uname]],
    })
    const frame = encodeLivePacket(LIVE_WS_OP_NOTIFICATION, payload, 0)
    const ab = frame.buffer.slice(frame.byteOffset, frame.byteOffset + frame.byteLength)
    this.onmessage?.({ data: ab } as MessageEvent)
  }
}

async function setup() {
  const transport = new MockNativeTransport({ jobTickMs: 1 })
  const services = new NativeServices(transport, mockWebPipeline)
  await useAppBootstrap(services).start()
  return { transport, services }
}

describe('Sprint 13 Bilibili Live Hub (/live) & Live Room (/live/:roomId)', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
    FakeLiveSocket.instances = []
  })

  it('loads followed and popular live rooms, shows guest CTA when logged out, and renders pure covers without red LIVE stamps', async () => {
    const { services } = await setup()
    const visited: string[] = []
    const page = useLivePage(services, (path) => visited.push(path))

    await page.actions.ensureLoaded()
    expect(page.vm.value.activeTab).toBe('followed')
    expect(page.vm.value.rooms.length).toBeGreaterThan(0)

    await page.actions.selectTab('popular')
    expect(page.vm.value.activeTab).toBe('popular')
    expect(page.vm.value.rooms.length).toBeGreaterThan(0)

    const wrapper = mount(LivePageView, {
      props: { model: page.vm.value },
    })
    expect(wrapper.findAll('[data-testid="live-room-card"]').length).toBe(page.vm.value.rooms.length)
    expect(wrapper.text()).not.toContain('换一换')
    expect(wrapper.text()).not.toContain('加载更多')
    expect(wrapper.text()).not.toContain('LIVE')
    await wrapper.find('[data-testid="live-room-card"]').trigger('click')
    expect(wrapper.emitted('openRoom')?.[0]).toEqual([page.vm.value.rooms[0]!.roomId])
    wrapper.unmount()

    // Logged-out followed tab shows calm login prompt
    useAuthStore().replace('anonymous', null)
    await page.actions.selectTab('followed')
    const guestWrapper = mount(LivePageView, {
      props: { model: page.vm.value },
    })
    expect(guestWrapper.find('[data-testid="live-login-gate"]').exists()).toBe(true)
    expect(guestWrapper.text()).toContain('登录后查看关注的开播主播')
    guestWrapper.unmount()
  })

  it('pauses active VOD on room entry (UXO #2), caps chat ring buffer at 200, and tears down WS/timers/releasePlay with 0 leaks on unmount', async () => {
    const { services } = await setup()
    const pauseSpy = vi.spyOn(services.player, 'pause').mockResolvedValue({} as never)
    const releaseSpy = vi.spyOn(services.live, 'releasePlay')

    // Pre-populate active playing VOD session
    const playerStore = usePlayerStore()
    playerStore.replace({
      sessionId: 'vod-1',
      videoId: 'video-1',
      partId: 'video-1-part-1',
      title: '正在播放的 VOD',
      authorName: '音乐现场',
      durationMs: 240_000,
      positionMs: 12_000,
      playing: true,
      quality: 80,
    })

    let roomApi!: ReturnType<typeof useLiveRoomPage>
    const Host = defineComponent({
      setup() {
        roomApi = useLiveRoomPage(
          services,
          21452505,
          () => undefined,
          { webSocketCtor: FakeLiveSocket as unknown as LiveDanmakuClientOptions['webSocketCtor'], heartbeatIntervalMs: 5_000 },
        )
        return () => null
      },
    })
    const hostWrapper = mount(Host)
    await roomApi.actions.load()

    // UXO #2 Dual-Audio Guard: active VOD paused immediately!
    expect(playerStore.playbackIntent).toBe(false)
    expect(playerStore.session?.playing).toBe(false)
    expect(pauseSpy).toHaveBeenCalled()

    // Live danmaku WS connected
    await vi.waitFor(() => expect(FakeLiveSocket.instances.length).toBe(1))
    const ws = FakeLiveSocket.instances[0]!
    expect(roomApi.getActiveSocketCount()).toBe(1)

    // Flood 235 chat messages -> strictly capped at MAX_LIVE_CHAT_MESSAGES (200)!
    for (let i = 1; i <= 235; i++) {
      ws.emitDanmaku(`观众${i}`, `弹幕消息 ${i}`, 30_000 + i)
    }
    expect(roomApi.vm.value.messages).toHaveLength(MAX_LIVE_CHAT_MESSAGES)
    expect(roomApi.vm.value.messages[0]!.text).toBe('弹幕消息 36')
    expect(roomApi.vm.value.messages[MAX_LIVE_CHAT_MESSAGES - 1]!.text).toBe('弹幕消息 235')

    // Send live danmaku appends self message
    roomApi.actions.setChatDraft('声音很稳')
    await roomApi.actions.sendChat()
    expect(roomApi.vm.value.chatDraft).toBe('')
    expect(roomApi.vm.value.messages[roomApi.vm.value.messages.length - 1]!.text).toBe('声音很稳')

    // Unmount -> 0 open WS, 0 active timers, live.releasePlay called!
    hostWrapper.unmount()
    expect(ws.closed).toBe(true)
    expect(roomApi.getActiveSocketCount()).toBe(0)
    expect(roomApi.hasActiveTimers()).toBe(false)
    expect(releaseSpy).toHaveBeenCalledTimes(1)
  })

  it('renders calm matte-dark offline state when liveStatus !== 1 without opening stream or WS', async () => {
    const { services } = await setup()
    const playSpy = vi.spyOn(services.live, 'playInfo')
    const danmuSpy = vi.spyOn(services.live, 'danmuInfo')

    // MockNativeTransport treats roomId 999999 (or odd offline room) — mock offline detail explicitly
    vi.spyOn(services.live, 'roomDetail').mockResolvedValueOnce({
      roomId: 999999,
      shortId: 0,
      uid: '10001',
      title: '深夜电台',
      uname: '音乐现场',
      avatarUrl: 'mock-avatar-1',
      coverUrl: 'mock-cover-1',
      keyframeUrl: null,
      areaName: '电台',
      online: 0,
      liveStatus: 0,
      description: '',
    })

    const room = useLiveRoomPage(services, 999999, () => undefined, {
      webSocketCtor: FakeLiveSocket as unknown as LiveDanmakuClientOptions['webSocketCtor'],
    })
    await room.actions.load()
    expect(room.vm.value.isLive).toBe(false)
    expect(playSpy).not.toHaveBeenCalled()
    expect(danmuSpy).not.toHaveBeenCalled()

    const wrapper = mount(LiveRoomView, {
      props: { model: room.vm.value, attachVideo: () => undefined },
    })
    expect(wrapper.find('[data-testid="live-offline-stage"]').exists()).toBe(true)
    expect(wrapper.text()).toContain('当前主播未开播')
    wrapper.unmount()
  })

  it('jumps directly to /live/:roomId when pasting a live.bilibili.com URL into search', async () => {
    const { services } = await setup()
    const visited: string[] = []
    const search = useSearchPage(services, (path) => visited.push(path))
    search.actions.setQuery('https://live.bilibili.com/21452505?from=share')
    await search.actions.submitForm()
    expect(visited).toEqual(['/live/21452505'])
  })

  it('syncs playerStore.liveActive/liveFullscreen on room lifecycle and hides VOD playback:toggle in CommandPalette on /live/:roomId (UX1-01, UX1-02)', async () => {
    const { services } = await setup()
    const playerStore = usePlayerStore()
    let roomApi!: ReturnType<typeof useLiveRoomPage>
    const Host = defineComponent({
      setup() {
        roomApi = useLiveRoomPage(services, 21452505, () => undefined, {
          webSocketCtor: FakeLiveSocket as unknown as LiveDanmakuClientOptions['webSocketCtor'],
          heartbeatIntervalMs: 5_000,
        })
        return () => null
      },
    })
    const hostWrapper = mount(Host)
    await roomApi.actions.load()

    expect(playerStore.liveActive).toBe(true)
    expect(playerStore.liveFullscreen).toBe(false)
    await roomApi.actions.toggleFullscreen()
    expect(playerStore.liveFullscreen).toBe(true)

    const liveCmds = buildCommandItems({
      query: '',
      currentPath: '/live/21452505',
      themeMode: 'dark',
      hasSession: true,
      playing: false,
      canNext: true,
      audioFocusMode: false,
      danmakuEnabled: true,
      subtitleEnabled: true,
      sleepTimerMode: 'off',
      sleepTimerFormatted: '',
      navigate: () => undefined,
      setThemeMode: () => undefined,
      togglePlayback: () => undefined,
      playNext: () => undefined,
      toggleAudioFocus: () => undefined,
      toggleDanmaku: () => undefined,
      toggleSubtitles: () => undefined,
      selectSleepTimer: () => undefined,
      openPlugins: () => undefined,
    })
    expect(liveCmds.some((c) => c.id === 'playback:toggle')).toBe(false)
    expect(liveCmds.some((c) => c.id === 'playback:next')).toBe(false)

    // Live plaza (/live) still allows controlling background VOD
    const plazaCmds = buildCommandItems({
      query: '',
      currentPath: '/live',
      themeMode: 'dark',
      hasSession: true,
      playing: false,
      canNext: true,
      audioFocusMode: false,
      danmakuEnabled: true,
      subtitleEnabled: true,
      sleepTimerMode: 'off',
      sleepTimerFormatted: '',
      navigate: () => undefined,
      setThemeMode: () => undefined,
      togglePlayback: () => undefined,
      playNext: () => undefined,
      toggleAudioFocus: () => undefined,
      toggleDanmaku: () => undefined,
      toggleSubtitles: () => undefined,
      selectSleepTimer: () => undefined,
      openPlugins: () => undefined,
    })
    expect(plazaCmds.some((c) => c.id === 'playback:toggle')).toBe(true)

    hostWrapper.unmount()
    expect(playerStore.liveActive).toBe(false)
    expect(playerStore.liveFullscreen).toBe(false)
  })
})
