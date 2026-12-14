import { defineComponent, nextTick } from 'vue'
import { mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { useAppBootstrap } from '@/app/bootstrap/useAppBootstrap'
import liveRoomViewSource from '@/pages/live/components/LiveRoomView.vue?raw'
import LiveRoomView from '@/pages/live/components/LiveRoomView.vue'
import { formatLiveUptime, useLiveRoomPage } from '@/pages/live/hooks/useLiveRoomPage'
import {
  encodeLivePacket,
  LIVE_WS_OP_NOTIFICATION,
  type LiveDanmakuClientOptions,
} from '@/playback/LiveDanmakuClient'
import type { LiveStreamPlayerState } from '@/playback/LiveStreamPlayer'
import { NativeServices } from '@/services/NativeServices'
import { useAuthStore } from '@/stores/auth'
import { useBlocklistStore } from '@/stores/blocklist'
import { usePlayerStore } from '@/stores/player'
import { useSettingsStore } from '@/stores/settings'
import { mockWebPipeline } from '@test/mockWebPipeline'
import { MockNativeTransport } from '@test/MockNativeTransport'

class FakeLiveSocket {
  static instances: FakeLiveSocket[] = []
  static readonly OPEN = 1
  static readonly CLOSED = 3
  readyState = 0
  binaryType = 'arraybuffer'
  onopen: (() => void) | null = null
  onmessage: ((event: { data: unknown }) => void) | null = null
  onerror: (() => void) | null = null
  onclose: (() => void) | null = null
  closed = false

  constructor(public readonly url: string) {
    FakeLiveSocket.instances.push(this)
  }

  send(_data: unknown) {}

  close() {
    this.closed = true
    this.readyState = FakeLiveSocket.CLOSED
  }

  open() {
    this.readyState = FakeLiveSocket.OPEN
    this.onopen?.()
  }

  pushCommand(payload: Record<string, unknown>) {
    const packet = encodeLivePacket(LIVE_WS_OP_NOTIFICATION, JSON.stringify(payload), 0)
    this.onmessage?.({ data: packet.slice().buffer as ArrayBuffer })
  }
}

function makePointerEvent(
  type: string,
  init: {
    pointerId?: number
    pointerType?: string
    clientX?: number
    clientY?: number
    bubbles?: boolean
  } = {},
): Event {
  const event = new Event(type, { bubbles: init.bubbles ?? true, cancelable: true })
  Object.defineProperties(event, {
    pointerId: { value: init.pointerId ?? 1 },
    pointerType: { value: init.pointerType ?? 'touch' },
    clientX: { value: init.clientX ?? 100 },
    clientY: { value: init.clientY ?? 100 },
  })
  return event
}

async function setup() {
  setActivePinia(createPinia())
  FakeLiveSocket.instances = []
  const transport = new MockNativeTransport({ jobTickMs: 1 })
  const services = new NativeServices(transport, mockWebPipeline)
  await useAppBootstrap(services).start()
  return { services, transport }
}

describe('Sprint 19 Pillar 1: Live Room Multi-CDN, Real Follow, Uptime, Gestures, SC & Description', () => {
  beforeEach(() => {
    vi.useRealTimers()
  })

  afterEach(() => {
    vi.useRealTimers()
    vi.restoreAllMocks()
    document.body.innerHTML = ''
  })

  it('syncs real detail.following state, formats uptime cleanly, ticks every 60s, and cleans timer on unmount', async () => {
    vi.useFakeTimers()
    const baseNow = 1_750_000_000_000
    vi.setSystemTime(baseNow)

    expect(formatLiveUptime(Math.floor(baseNow / 1000) - 30, baseNow)).toBe('不足 1 分')
    expect(formatLiveUptime(Math.floor(baseNow / 1000) - 45 * 60, baseNow)).toBe('45 分')
    expect(formatLiveUptime(Math.floor(baseNow / 1000) - 120 * 60, baseNow)).toBe('2 小时')
    expect(formatLiveUptime(Math.floor(baseNow / 1000) - (2 * 60 + 14) * 60, baseNow)).toBe('2 小时 14 分')
    expect(formatLiveUptime(null, baseNow)).toBe('')

    const { services } = await setup()
    vi.spyOn(services.live, 'roomDetail').mockResolvedValueOnce({
      roomId: 21452505,
      shortId: 0,
      uid: '10001',
      title: '深夜排练室现场',
      uname: '音乐现场',
      avatarUrl: '',
      coverUrl: '',
      keyframeUrl: null,
      areaName: '音乐现场',
      online: 12_500,
      liveStatus: 1,
      description: '今晚不插电试音',
      liveStartTs: Math.floor(baseNow / 1000) - (2 * 60 + 14) * 60,
      following: true,
    })

    let roomApi!: ReturnType<typeof useLiveRoomPage>
    const Host = defineComponent({
      components: { LiveRoomView },
      setup() {
        roomApi = useLiveRoomPage(services, 21452505, () => undefined, {
          webSocketCtor: FakeLiveSocket as unknown as LiveDanmakuClientOptions['webSocketCtor'],
          heartbeatIntervalMs: 60_000,
        })
        return { roomApi }
      },
      template: `<LiveRoomView :model="roomApi.vm.value" :attach-video="roomApi.actions.attachVideo" />`,
    })

    const wrapper = mount(Host, { attachTo: document.body })
    await roomApi.actions.load()
    await nextTick()

    expect(roomApi.vm.value.following).toBe(true)
    expect(wrapper.get('.anchor-follow-btn').text()).toContain('已关注')
    expect(wrapper.get('[data-testid="live-uptime"]').text()).toBe('已播 2 小时 14 分')

    // Advances 1 minute -> updates uptime label
    await vi.advanceTimersByTimeAsync(60_000)
    await nextTick()
    expect(wrapper.get('[data-testid="live-uptime"]').text()).toBe('已播 2 小时 15 分')

    // Unmount cleans uptime interval & sockets (0 active timers)
    wrapper.unmount()
    expect(roomApi.hasActiveTimers()).toBe(false)
    expect(roomApi.getActiveSocketCount()).toBe(0)

    // Guest room (following: null) shows unfollowed and redirects to /login on toggleFollow
    useAuthStore().replace('anonymous', null)
    const visited: string[] = []
    vi.spyOn(services.live, 'roomDetail').mockResolvedValueOnce({
      roomId: 21452505,
      shortId: 0,
      uid: '10001',
      title: '游客进入测试',
      uname: '音乐现场',
      avatarUrl: '',
      coverUrl: '',
      keyframeUrl: null,
      areaName: '音乐',
      online: 500,
      liveStatus: 1,
      description: '',
      liveStartTs: null,
      following: null,
    })
    const guestRoom = useLiveRoomPage(services, 21452505, (path) => visited.push(path), {
      webSocketCtor: FakeLiveSocket as unknown as LiveDanmakuClientOptions['webSocketCtor'],
    })
    await guestRoom.actions.load()
    expect(guestRoom.vm.value.following).toBe(false)
    await guestRoom.actions.toggleFollow()
    expect(visited).toEqual(['/login'])
    guestRoom.actions.cleanup()
  })

  it('switches multi-CDN lines without disconnecting danmaku WS, releases ALL sourceIds atomically, and renders 0 DOM for single-line rooms', async () => {
    const { services } = await setup()
    const releaseSpy = vi.spyOn(services.live, 'releasePlay')

    let roomApi!: ReturnType<typeof useLiveRoomPage>
    const Host = defineComponent({
      components: { LiveRoomView },
      setup() {
        roomApi = useLiveRoomPage(services, 21452505, () => undefined, {
          webSocketCtor: FakeLiveSocket as unknown as LiveDanmakuClientOptions['webSocketCtor'],
        })
        return { roomApi }
      },
      template: `
        <LiveRoomView
          :model="roomApi.vm.value"
          :attach-video="roomApi.actions.attachVideo"
          @switch-line="roomApi.actions.switchLine"
          @select-quality="roomApi.actions.selectQuality"
          @reload-stream="roomApi.actions.reloadStream"
        />
      `,
    })

    const wrapper = mount(Host, { attachTo: document.body })
    await roomApi.actions.load()
    await nextTick()

    expect(roomApi.vm.value.lines).toHaveLength(3)
    expect(FakeLiveSocket.instances).toHaveLength(1)
    const ws = FakeLiveSocket.instances[0]!
    ws.open()

    // Mutual exclusion between line menu and quality menu
    await wrapper.get('button[aria-label="直播画质"]').trigger('click')
    expect(wrapper.find('.quality-menu:not(.line-menu)').exists()).toBe(true)
    await wrapper.get('[data-testid="live-line-btn"]').trigger('click')
    expect(wrapper.find('[data-testid="live-line-menu"]').exists()).toBe(true)
    expect(wrapper.find('.quality-menu:not(.line-menu)').exists()).toBe(false)

    // Switching to 线路 2 swaps stream ONLY — WS stays connected!
    const initialSourceIds = roomApi.vm.value.lines.map((l) => l.sourceId)
    await wrapper.get('[data-testid="live-line-opt-1"]').trigger('click')
    await nextTick()
    expect(roomApi.vm.value.currentLineIndex).toBe(1)
    expect(roomApi.vm.value.currentLineLabel).toBe('线路 2')
    expect(ws.closed).toBe(false)
    expect(FakeLiveSocket.instances).toHaveLength(1)
    expect(releaseSpy).not.toHaveBeenCalled()

    // Switching quality releases ALL 3 old proxy handles atomically
    await roomApi.actions.selectQuality(400)
    expect(releaseSpy).toHaveBeenCalledTimes(1)
    expect(releaseSpy).toHaveBeenLastCalledWith(
      expect.objectContaining({
        sourceId: initialSourceIds[0],
        sourceIds: expect.arrayContaining(initialSourceIds),
      }),
    )

    // Unmount releases ALL 3 new proxy handles atomically
    const secondSourceIds = roomApi.vm.value.lines.map((l) => l.sourceId)
    wrapper.unmount()
    expect(releaseSpy).toHaveBeenCalledTimes(2)
    expect(releaseSpy).toHaveBeenLastCalledWith(
      expect.objectContaining({
        sourceId: secondSourceIds[0],
        sourceIds: expect.arrayContaining(secondSourceIds),
      }),
    )

    // Single-line room: strict 0 DOM for line switcher!
    vi.spyOn(services.live, 'playInfo').mockResolvedValueOnce({
      sourceId: 'single-src',
      roomId: 21452505,
      currentQn: 10_000,
      acceptQn: [{ qn: 10_000, label: '原画' }],
      streamKind: 'hls-fmp4',
      streamUrl: 'http://127.0.0.1:0/live-hls/single/playlist.m3u8',
      lines: [
        { index: 0, label: '主线', sourceId: 'single-src', streamUrl: 'http://127.0.0.1:0/live-hls/single/playlist.m3u8' },
      ],
    })
    const singleRoom = useLiveRoomPage(services, 21452505, () => undefined, {
      webSocketCtor: FakeLiveSocket as unknown as LiveDanmakuClientOptions['webSocketCtor'],
    })
    await singleRoom.actions.load()
    const singleWrapper = mount(LiveRoomView, {
      props: { model: singleRoom.vm.value, attachVideo: () => undefined },
    })
    expect(singleWrapper.find('[data-testid="live-line-switcher"]').exists()).toBe(false)
    singleWrapper.unmount()
    singleRoom.actions.cleanup()
  })

  it('handles fullscreen touch gestures (left brightness >=15%, right volume, 28px edge moat, mouse isolation, S15-UX1-01 lostpointercapture.self)', async () => {
    vi.useFakeTimers()
    const { services } = await setup()
    useSettingsStore().setSwitch('enablePlayerGestures', true)

    const room = useLiveRoomPage(services, 21452505, () => undefined, {
      webSocketCtor: FakeLiveSocket as unknown as LiveDanmakuClientOptions['webSocketCtor'],
    })
    await room.actions.load()
    await room.actions.toggleFullscreen()
    expect(room.vm.value.fullscreen).toBe(true)

    const setVolumeSpy = vi.fn()
    const wrapper = mount(LiveRoomView, {
      props: { model: room.vm.value, attachVideo: () => undefined },
      attrs: { onSetVolume: setVolumeSpy },
      attachTo: document.body,
    })

    const stage = wrapper.get('[data-testid="live-stage-box"]').element as HTMLElement
    vi.spyOn(stage, 'getBoundingClientRect').mockReturnValue({
      left: 0,
      top: 0,
      right: 400,
      bottom: 600,
      width: 400,
      height: 600,
      x: 0,
      y: 0,
      toJSON: () => ({}),
    })

    // 1. Mouse drag MUST NOT trigger gesture
    stage.dispatchEvent(makePointerEvent('pointerdown', { pointerId: 1, pointerType: 'mouse', clientX: 100, clientY: 300 }))
    stage.dispatchEvent(makePointerEvent('pointermove', { pointerId: 1, pointerType: 'mouse', clientX: 100, clientY: 450 }))
    stage.dispatchEvent(makePointerEvent('pointerup', { pointerId: 1, pointerType: 'mouse', clientX: 100, clientY: 450 }))
    await nextTick()
    expect(wrapper.find('[data-testid="live-gesture-hud"]').exists()).toBe(false)
    expect(setVolumeSpy).not.toHaveBeenCalled()

    // 2. Touch starting inside 28px edge moat MUST be ignored
    stage.dispatchEvent(makePointerEvent('pointerdown', { pointerId: 2, pointerType: 'touch', clientX: 14, clientY: 300 }))
    stage.dispatchEvent(makePointerEvent('pointermove', { pointerId: 2, pointerType: 'touch', clientX: 14, clientY: 450 }))
    stage.dispatchEvent(makePointerEvent('pointerup', { pointerId: 2, pointerType: 'touch', clientX: 14, clientY: 450 }))
    await nextTick()
    expect(wrapper.find('[data-testid="live-gesture-hud"]').exists()).toBe(false)

    // 3. Touch horizontal swipe MUST NOT trigger seek or HUD
    stage.dispatchEvent(makePointerEvent('pointerdown', { pointerId: 3, pointerType: 'touch', clientX: 120, clientY: 300 }))
    stage.dispatchEvent(makePointerEvent('pointermove', { pointerId: 3, pointerType: 'touch', clientX: 240, clientY: 302 }))
    stage.dispatchEvent(makePointerEvent('pointerup', { pointerId: 3, pointerType: 'touch', clientX: 240, clientY: 302 }))
    await nextTick()
    expect(wrapper.find('[data-testid="live-gesture-hud"]').exists()).toBe(false)

    // 4. Touch vertical swipe on LEFT half -> brightness dimmer (clamped at 15% floor!)
    stage.dispatchEvent(makePointerEvent('pointerdown', { pointerId: 4, pointerType: 'touch', clientX: 100, clientY: 150 }))
    stage.dispatchEvent(makePointerEvent('pointermove', { pointerId: 4, pointerType: 'touch', clientX: 100, clientY: 560 }))
    await nextTick()
    expect(wrapper.get('[data-testid="live-gesture-hud"]').text()).toContain('15%')
    expect(wrapper.find('[data-testid="live-brightness-dimmer"]').exists()).toBe(true)

    // S15-UX1-01 regression: child lostpointercapture bubbling MUST NOT cancel active stage gesture
    const videoEl = wrapper.get('video').element
    videoEl.dispatchEvent(makePointerEvent('lostpointercapture', { pointerId: 4, pointerType: 'touch', bubbles: true }))
    stage.dispatchEvent(makePointerEvent('pointermove', { pointerId: 4, pointerType: 'touch', clientX: 100, clientY: 300 }))
    await nextTick()
    expect(wrapper.find('[data-testid="live-gesture-hud"]').exists()).toBe(true)

    stage.dispatchEvent(makePointerEvent('pointerup', { pointerId: 4, pointerType: 'touch', clientX: 100, clientY: 300 }))
    await vi.advanceTimersByTimeAsync(450)
    await nextTick()
    expect(wrapper.find('[data-testid="live-gesture-hud"]').exists()).toBe(false)

    // 5. Touch vertical swipe on RIGHT half -> volume adjustment
    stage.dispatchEvent(makePointerEvent('pointerdown', { pointerId: 5, pointerType: 'touch', clientX: 300, clientY: 200 }))
    stage.dispatchEvent(makePointerEvent('pointermove', { pointerId: 5, pointerType: 'touch', clientX: 300, clientY: 395 }))
    await nextTick()
    expect(setVolumeSpy).toHaveBeenCalled()
    expect(wrapper.get('[data-testid="live-gesture-hud"]').text()).toMatch(/%/)
    stage.dispatchEvent(makePointerEvent('pointerup', { pointerId: 5, pointerType: 'touch', clientX: 300, clientY: 395 }))

    wrapper.unmount()
    room.actions.cleanup()
  })

  it('renders SUPER_CHAT_MESSAGE cards with blocklist filtering and collapsible plain-text description (0 DOM when empty, 0 v-html)', async () => {
    const { services } = await setup()
    useBlocklistStore().hydrate({
      keywords: [{ id: 'kw-1', pattern: '广告屏蔽词', isRegex: false, createdAt: 1 }],
      ups: [],
    })

    vi.spyOn(services.live, 'roomDetail').mockResolvedValueOnce({
      roomId: 21452505,
      shortId: 0,
      uid: '10001',
      title: '不插电排练',
      uname: '音乐现场',
      avatarUrl: '',
      coverUrl: '',
      keyframeUrl: null,
      areaName: '音乐现场',
      online: 9_800,
      liveStatus: 1,
      description: '第一行简介\n<img src=x onerror=alert(1)>纯文本安全测试',
      liveStartTs: Math.floor(Date.now() / 1000) - 900,
      following: false,
    })

    const room = useLiveRoomPage(services, 21452505, () => undefined, {
      webSocketCtor: FakeLiveSocket as unknown as LiveDanmakuClientOptions['webSocketCtor'],
    })
    await room.actions.load()
    const ws = FakeLiveSocket.instances[0]!
    ws.open()

    // Push 1 allowed SC + 1 blocked SC
    ws.pushCommand({
      cmd: 'SUPER_CHAT_MESSAGE',
      data: {
        id: 777,
        uid: 8001,
        price: 50,
        ts: Math.floor(Date.now() / 1000),
        message: '这段木吉他独奏太舒服了',
        user_info: { uname: '乐迷甲' },
      },
    })
    ws.pushCommand({
      cmd: 'SUPER_CHAT_MESSAGE',
      data: {
        id: 778,
        uid: 8002,
        price: 100,
        ts: Math.floor(Date.now() / 1000),
        message: '这里包含广告屏蔽词不应渲染',
        user_info: { uname: '推广号' },
      },
    })

    const wrapper = mount(LiveRoomView, {
      props: { model: room.vm.value, attachVideo: () => undefined },
      attachTo: document.body,
    })
    await nextTick()

    // Only allowed SC renders; blocked SC filtered out; SC does NOT flood scrolling danmaku overlay
    const scCards = wrapper.findAll('[data-testid="live-chat-sc"]')
    expect(scCards).toHaveLength(1)
    expect(scCards[0]!.text()).toContain('乐迷甲')
    expect(scCards[0]!.text()).toContain('¥50')
    expect(scCards[0]!.text()).toContain('这段木吉他独奏太舒服了')
    expect(room.vm.value.latestOverlayItem).toBeNull()

    // Collapsible description: default collapsed, toggles expand/collapse, strictly escaped plain text (0 <img> XSS)
    const descCard = wrapper.get('[data-testid="live-room-description"]')
    const toggleBtn = wrapper.get('[data-testid="live-desc-toggle"]')
    expect(toggleBtn.attributes('aria-expanded')).toBe('false')
    expect(toggleBtn.text()).toContain('展开')
    expect(descCard.find('img').exists()).toBe(false)
    expect(descCard.text()).toContain('<img src=x onerror=alert(1)>')

    await toggleBtn.trigger('click')
    expect(toggleBtn.attributes('aria-expanded')).toBe('true')
    expect(toggleBtn.text()).toContain('收起')
    expect(descCard.classes()).toContain('is-expanded')

    wrapper.unmount()
    room.actions.cleanup()

    // Empty description -> strict 0 DOM!
    vi.spyOn(services.live, 'roomDetail').mockResolvedValueOnce({
      roomId: 21452505,
      shortId: 0,
      uid: '10001',
      title: '无简介房间',
      uname: '音乐现场',
      avatarUrl: '',
      coverUrl: '',
      keyframeUrl: null,
      areaName: '音乐',
      online: 100,
      liveStatus: 1,
      description: '   ',
      liveStartTs: null,
      following: false,
    })
    const emptyDescRoom = useLiveRoomPage(services, 21452505, () => undefined, {
      webSocketCtor: FakeLiveSocket as unknown as LiveDanmakuClientOptions['webSocketCtor'],
    })
    await emptyDescRoom.actions.load()
    const emptyWrapper = mount(LiveRoomView, {
      props: { model: emptyDescRoom.vm.value, attachVideo: () => undefined },
    })
    expect(emptyWrapper.find('[data-testid="live-room-description"]').exists()).toBe(false)
    emptyWrapper.unmount()
    emptyDescRoom.actions.cleanup()
  })

  it('hides .live-controls and keeps stream-error fallback line CTA clickable when streamError occurs (S19-UX1-01)', async () => {
    const { services } = await setup()
    const room = useLiveRoomPage(services, 21452505, () => undefined, {
      webSocketCtor: FakeLiveSocket as unknown as LiveDanmakuClientOptions['webSocketCtor'],
    })
    await room.actions.load()

    const switchLineSpy = vi.fn()
    const errorModel = {
      ...room.vm.value,
      streamError: '直播流加载失败，请切换线路或刷新重试',
    }
    const wrapper = mount(LiveRoomView, {
      props: { model: errorModel, attachVideo: () => undefined },
      attrs: { onSwitchLine: switchLineSpy },
    })

    expect(wrapper.get('.live-controls').classes()).toContain('is-hidden')
    const switchBtn = wrapper.get('[data-testid="live-error-switch-line"]')
    expect(switchBtn.text()).toContain('切换至线路 2')
    expect(wrapper.get('[data-testid="live-error-reload"]').text()).toContain('刷新流')

    await switchBtn.trigger('click')
    expect(switchLineSpy).toHaveBeenCalledWith(1)

    wrapper.unmount()
    room.actions.cleanup()
  })

  it('exits live fullscreen cleanly on Android locked host where fullscreen() always returns { fullscreen: true, locked: true } (Gate 4 Blocker #1)', async () => {
    const { services } = await setup()
    const playerStore = usePlayerStore()
    const fullscreenSpy = vi
      .spyOn(services.player, 'fullscreen')
      .mockResolvedValue({ fullscreen: true, locked: true })

    const room = useLiveRoomPage(services, 21452505, () => undefined, {
      webSocketCtor: FakeLiveSocket as unknown as LiveDanmakuClientOptions['webSocketCtor'],
    })
    await room.actions.load()

    // 1st toggle -> enter fullscreen
    await room.actions.toggleFullscreen()
    expect(fullscreenSpy).toHaveBeenNthCalledWith(1, true, false)
    expect(room.vm.value.fullscreen).toBe(true)
    expect(playerStore.liveFullscreen).toBe(true)

    // 2nd toggle -> MUST exit fullscreen even though Android host replies { fullscreen: true, locked: true }
    await room.actions.toggleFullscreen()
    expect(fullscreenSpy).toHaveBeenNthCalledWith(2, false, true)
    expect(room.vm.value.fullscreen).toBe(false)
    expect(playerStore.liveFullscreen).toBe(false)

    room.actions.cleanup()
  })

  it('executes 3-tier silent auto-failover (Tier 1 line -> Tier 2 max-1 quality downgrade without overwriting preferredLiveQuality -> Tier 3 humanized error) while keeping WS alive and releasing all 6 line sourceIds', async () => {
    vi.useFakeTimers()
    const { services } = await setup()
    const settingsStore = useSettingsStore()
    const settingsUpdateSpy = vi.spyOn(services.settings, 'update')
    const playInfoSpy = vi.spyOn(services.live, 'playInfo')
    const releaseSpy = vi.spyOn(services.live, 'releasePlay')

    const createdPlayers: Array<{
      loadedUrl: string
      loadedOpts: { streamKind?: string; codec?: string } | undefined
      triggerPlaying: () => void
      triggerError: (msg: string, code?: 'LIVE_FORMAT_UNSUPPORTED' | 'LIVE_STREAM_HTTP_ERROR' | 'LIVE_PLAYBACK_TIMEOUT') => void
    }> = []

    const videoEl = document.createElement('video')
    Object.defineProperty(videoEl, 'canPlayType', { value: vi.fn(() => ''), configurable: true })

    // Room 7734200 returns 6 lines in MockNativeTransport (4 fmp4/avc + 1 hls-ts/avc + 1 fmp4/hevc)
    const room = useLiveRoomPage(services, 7_734_200, () => undefined, {
      webSocketCtor: FakeLiveSocket as unknown as LiveDanmakuClientOptions['webSocketCtor'],
      createStreamPlayer: (opts) => {
        const entry = {
          loadedUrl: '',
          loadedOpts: undefined as { streamKind?: string; codec?: string } | undefined,
          triggerPlaying: () => opts.onStateChange?.('playing'),
          triggerError: (
            msg: string,
            code?: 'LIVE_FORMAT_UNSUPPORTED' | 'LIVE_STREAM_HTTP_ERROR' | 'LIVE_PLAYBACK_TIMEOUT',
          ) => opts.onError?.(msg, code),
        }
        createdPlayers.push(entry)
        return {
          state: 'loading',
          hasActiveTimer: false,
          async load(url, loadOpts) {
            entry.loadedUrl = url
            entry.loadedOpts = loadOpts
          },
          async reload() {},
          pause() {},
          async play() {},
          destroy() {},
        }
      },
    })
    room.actions.attachVideo(videoEl)
    await room.actions.load()

    expect(room.vm.value.lines).toHaveLength(6)
    // Zero protocol jargon exposed in UI labels
    for (const line of room.vm.value.lines) {
      expect(line.label).not.toMatch(/fmp4|hls|mse|avc|hevc|flv|ts/i)
    }
    const ws = FakeLiveSocket.instances[0]!
    ws.open()
    const firstSixIds = room.vm.value.lines.map((l) => l.sourceId)

    const wrapper = mount(LiveRoomView, {
      props: { model: room.vm.value, attachVideo: () => undefined },
    })

    // Tier 1: line 0 fails -> silently switches to line 1 (线路 2) with muted top capsule, 0 error overlay, 0 WS close
    createdPlayers[0]!.triggerError('直播流暂时中断，请尝试切换线路或刷新', 'LIVE_STREAM_HTTP_ERROR')
    await wrapper.setProps({ model: room.vm.value })
    expect(room.vm.value.currentLineIndex).toBe(1)
    expect(room.vm.value.streamError).toBe('')
    expect(room.vm.value.autoSwitching).toBe(true)
    expect(wrapper.get('[data-testid="live-auto-notice"]').text()).toContain('正在切换至线路 2')
    expect(ws.closed).toBe(false)
    expect(FakeLiveSocket.instances).toHaveLength(1)

    // Exhaust remaining compatible lines at qn=10000 (lines 1, 2, 3, and 5; line 4 hls-ts skipped on non-native video!)
    createdPlayers[createdPlayers.length - 1]!.triggerError('fail', 'LIVE_STREAM_HTTP_ERROR')
    expect(room.vm.value.currentLineIndex).toBe(2)
    createdPlayers[createdPlayers.length - 1]!.triggerError('fail', 'LIVE_STREAM_HTTP_ERROR')
    expect(room.vm.value.currentLineIndex).toBe(3)
    createdPlayers[createdPlayers.length - 1]!.triggerError('fail', 'LIVE_STREAM_HTTP_ERROR')
    // Line 4 is hls-ts & canPlayType('') -> skipped directly to line 5 (兼容线路 6)!
    expect(room.vm.value.currentLineIndex).toBe(5)

    // Fail line 5 -> Tier 2: automatic quality downgrade ONCE from 10000 (原画) -> 400 (蓝光), releasing all 6 old sourceIds!
    createdPlayers[createdPlayers.length - 1]!.triggerError('fail', 'LIVE_STREAM_HTTP_ERROR')
    await vi.advanceTimersByTimeAsync(0)
    await nextTick()

    expect(playInfoSpy).toHaveBeenLastCalledWith(7_734_200, 400)
    expect(room.vm.value.currentQn).toBe(400)
    expect(room.vm.value.streamError).toBe('')
    expect(room.vm.value.autoSwitchNotice).toContain('蓝光')
    // Tier 2 MUST NOT overwrite user's preferredLiveQuality!
    expect(settingsStore.preferredLiveQuality).toBe(0)
    expect(settingsUpdateSpy).not.toHaveBeenCalled()
    // All 6 old proxy handles released atomically
    expect(releaseSpy).toHaveBeenCalledWith(
      expect.objectContaining({
        sourceIds: expect.arrayContaining(firstSixIds),
      }),
    )

    // When downgraded stream starts playing -> 3s confirmation notice then auto-clears!
    createdPlayers[createdPlayers.length - 1]!.triggerPlaying()
    expect(room.vm.value.autoSwitching).toBe(false)
    expect(room.vm.value.autoSwitchNotice).toBe('已自动切换至蓝光画质')
    await vi.advanceTimersByTimeAsync(3_050)
    expect(room.vm.value.autoSwitchNotice).toBe('')

    // Fail all remaining lines on downgraded qn=400 -> Tier 3 terminal Chinese error (NO 2nd auto-downgrade!)
    const playInfoCallsBeforeTier3 = playInfoSpy.mock.calls.length
    for (let i = 0; i < 6 && !room.vm.value.streamError; i++) {
      createdPlayers[createdPlayers.length - 1]!.triggerError('HLS_PLAYLIST_HTTP_502', 'LIVE_STREAM_HTTP_ERROR')
      await vi.advanceTimersByTimeAsync(0)
    }
    expect(playInfoSpy.mock.calls.length).toBe(playInfoCallsBeforeTier3)
    expect(room.vm.value.streamError).toBeTruthy()
    expect(room.vm.value.streamError).not.toMatch(/HLS_PLAYLIST_HTTP_|HTTP_|Error:/i)
    expect(ws.closed).toBe(false)

    // Cleanup releases all 6 new sourceIds & leaves 0 active timers
    const secondSixIds = room.vm.value.lines.map((l) => l.sourceId)
    wrapper.unmount()
    room.actions.cleanup()
    expect(room.hasActiveTimers()).toBe(false)
    expect(releaseSpy).toHaveBeenLastCalledWith(
      expect.objectContaining({
        sourceIds: expect.arrayContaining(secondSixIds),
      }),
    )
  })

  it('persists preferredLiveQuality on manual selectQuality and reuses it as initial qn on subsequent room entry', async () => {
    const { services } = await setup()
    const settingsStore = useSettingsStore()
    const settingsUpdateSpy = vi.spyOn(services.settings, 'update')
    const playInfoSpy = vi.spyOn(services.live, 'playInfo')

    const room1 = useLiveRoomPage(services, 21452505, () => undefined, {
      webSocketCtor: FakeLiveSocket as unknown as LiveDanmakuClientOptions['webSocketCtor'],
    })
    await room1.actions.load()
    expect(playInfoSpy).toHaveBeenLastCalledWith(21452505, undefined)

    // Explicit manual switch -> persists preferredLiveQuality = 400
    await room1.actions.selectQuality(400)
    expect(settingsStore.preferredLiveQuality).toBe(400)
    expect(settingsUpdateSpy).toHaveBeenCalledWith({ preferredLiveQuality: 400 })
    room1.actions.cleanup()

    // Entering next room reads preferredLiveQuality = 400 as initial qn
    const room2 = useLiveRoomPage(services, 7_734_200, () => undefined, {
      webSocketCtor: FakeLiveSocket as unknown as LiveDanmakuClientOptions['webSocketCtor'],
    })
    await room2.actions.load()
    expect(playInfoSpy).toHaveBeenLastCalledWith(7_734_200, 400)
    room2.actions.cleanup()
  })

  it('keeps fullscreen exit button clickable over streamError/offline overlays and exits on window Escape unless blocked by modal (UXC-01)', async () => {
    const { services } = await setup()
    const room = useLiveRoomPage(services, 21452505, () => undefined, {
      webSocketCtor: FakeLiveSocket as unknown as LiveDanmakuClientOptions['webSocketCtor'],
    })
    await room.actions.load()
    room.actions.toggleFullscreen()

    const toggleSpy = vi.fn()
    const wrapper = mount(LiveRoomView, {
      props: {
        model: { ...room.vm.value, fullscreen: true, isLive: true, streamError: '直播流暂时中断' },
        attachVideo: () => undefined,
        onToggleFullscreen: toggleSpy,
      },
      attachTo: document.body,
    })
    await nextTick()

    // Stream error overlay while fullscreen -> always renders clickable 退出全屏 button
    const fsExitBtn = wrapper.get('[data-testid="live-fs-exit-btn"]')
    expect(fsExitBtn.attributes('aria-label')).toBe('退出全屏')
    await fsExitBtn.trigger('click')
    expect(toggleSpy).toHaveBeenCalledTimes(1)

    // Window-level Escape exits fullscreen even when focus is on document.body (outside .stage-box)
    document.body.focus()
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))
    expect(toggleSpy).toHaveBeenCalledTimes(2)

    // When a modal dialog is open on top, window Escape does NOT exit fullscreen
    const topDialog = document.createElement('dialog')
    topDialog.setAttribute('open', '')
    document.body.appendChild(topDialog)
    try {
      window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))
      expect(toggleSpy).toHaveBeenCalledTimes(2)
    } finally {
      topDialog.remove()
    }

    // Offline overlay while fullscreen ALSO renders clickable 退出全屏 button
    await wrapper.setProps({
      model: { ...room.vm.value, fullscreen: true, isLive: false, streamError: '' },
    })
    await nextTick()
    expect(wrapper.find('[data-testid="live-offline-stage"]').exists()).toBe(true)
    const offlineExitBtn = wrapper.get('[data-testid="live-fs-exit-btn"]')
    await offlineExitBtn.trigger('click')
    expect(toggleSpy).toHaveBeenCalledTimes(3)

    wrapper.unmount()
    // After unmount, window Escape listener is cleaned up
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))
    expect(toggleSpy).toHaveBeenCalledTimes(3)
    room.actions.cleanup()
  })

  it('teleports quality/line menus to body bottom sheet on narrow screens (<=600px) and dismisses cleanly (UXC-07)', async () => {
    const { services } = await setup()
    const room = useLiveRoomPage(services, 21452505, () => undefined, {
      webSocketCtor: FakeLiveSocket as unknown as LiveDanmakuClientOptions['webSocketCtor'],
    })
    await room.actions.load()

    const prevInnerWidth = window.innerWidth
    Object.defineProperty(window, 'innerWidth', { configurable: true, value: 375 })
    const selectQualitySpy = vi.fn()
    const switchLineSpy = vi.fn()
    const wrapper = mount(LiveRoomView, {
      props: {
        model: room.vm.value,
        attachVideo: () => undefined,
        onSelectQuality: selectQualitySpy,
        onSwitchLine: switchLineSpy,
      },
      attachTo: document.body,
    })
    await nextTick()

    try {
      await wrapper.get('button[aria-label="直播画质"]').trigger('click')
      await nextTick()

      const sheet = document.body.querySelector('[data-testid="live-menu-sheet"]')
      expect(sheet).not.toBeNull()
      const qualityMenu = document.body.querySelector('[data-testid="live-quality-menu"]')
      expect(qualityMenu?.getAttribute('data-scroll-surface')).toBe('y')
      expect(qualityMenu?.querySelectorAll('[role="menuitemradio"]').length).toBe(room.vm.value.acceptQn.length)

      // Escape dismisses teleported sheet
      window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))
      await nextTick()
      expect(document.body.querySelector('[data-testid="live-menu-sheet"]')).toBeNull()

      // Open line sheet -> select line option -> emits switchLine and closes sheet
      await wrapper.get('[data-testid="live-line-btn"]').trigger('click')
      await nextTick()
      const lineOpt1 = document.body.querySelector('[data-testid="live-line-opt-1"]') as HTMLButtonElement | null
      expect(lineOpt1).not.toBeNull()
      lineOpt1?.click()
      await nextTick()
      expect(switchLineSpy).toHaveBeenCalledWith(1)
      expect(document.body.querySelector('[data-testid="live-menu-sheet"]')).toBeNull()

      // Backdrop click dismisses sheet
      await wrapper.get('button[aria-label="直播画质"]').trigger('click')
      await nextTick()
      const backdrop = document.body.querySelector('[data-testid="live-menu-sheet-backdrop"]') as HTMLElement | null
      backdrop?.click()
      await nextTick()
      expect(document.body.querySelector('[data-testid="live-menu-sheet"]')).toBeNull()
    } finally {
      wrapper.unmount()
      Object.defineProperty(window, 'innerWidth', { configurable: true, value: prevInnerWidth })
      room.actions.cleanup()
    }
  })

  it('hides description toggle unless overflowing, disables offline chat composer, and enforces sticky/responsive CSS redlines (UXC-03/11/12/14b)', async () => {
    const { services } = await setup()
    vi.spyOn(services.live, 'roomDetail').mockResolvedValueOnce({
      roomId: 21452505,
      shortId: 0,
      uid: '10001',
      title: '短简介测试',
      uname: '音乐现场',
      avatarUrl: '',
      coverUrl: '',
      keyframeUrl: null,
      areaName: '音乐',
      online: 100,
      liveStatus: 0,
      description: '单行简短简介',
      liveStartTs: null,
      following: false,
    })

    const room = useLiveRoomPage(services, 21452505, () => undefined, {
      webSocketCtor: FakeLiveSocket as unknown as LiveDanmakuClientOptions['webSocketCtor'],
    })
    await room.actions.load()

    const wrapper = mount(LiveRoomView, {
      props: { model: room.vm.value, attachVideo: () => undefined },
      attachTo: document.body,
    })
    await nextTick()

    // Non-overflowing single-line description -> no 展开 button
    expect(wrapper.find('[data-testid="live-room-description"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="live-desc-toggle"]').exists()).toBe(false)

    // Offline room disables composer input & send button with clear placeholder
    const input = wrapper.get('.composer-input').element as HTMLInputElement
    const sendBtn = wrapper.get('.composer-send-btn').element as HTMLButtonElement
    expect(input.disabled).toBe(true)
    expect(input.placeholder).toBe('主播未开播，开播后可发送弹幕')
    expect(sendBtn.disabled).toBe(true)

    // Overflowing single-line description shows toggle
    const descEl = wrapper.get('.room-desc-text').element as HTMLElement
    Object.defineProperty(descEl, 'clientHeight', { configurable: true, value: 20 })
    Object.defineProperty(descEl, 'scrollHeight', { configurable: true, value: 44 })
    await wrapper.setProps({
      model: {
        ...room.vm.value,
        detail: { ...room.vm.value.detail!, description: '这是一段非常长需要被截断为单行并展示展开按钮的直播间简介文案' },
      },
    })
    await nextTick()
    await nextTick()
    expect(wrapper.find('[data-testid="live-desc-toggle"]').exists()).toBe(true)

    // Static CSS redlines for UXC-03, UXC-14b, and architecture rules
    expect(liveRoomViewSource).toContain('.live-room-page:not(.is-fullscreen) .room-stage-col')
    expect(liveRoomViewSource).toContain('display: contents;')
    expect(liveRoomViewSource).toContain('width: calc(100% + 4rem);')
    expect(liveRoomViewSource).not.toMatch(/\.anchor-sub\s+\.meta-sep\s*\{\s*display:\s*none/)
    expect(liveRoomViewSource).not.toMatch(/backdrop-filter/i)
    expect(liveRoomViewSource).not.toMatch(/box-sizing|boxSizing/)

    wrapper.unmount()
    room.actions.cleanup()
  })

  it('transitions playerState to error on selectQuality() & reloadStream() failures and never masks live-stream-error behind loading spinner (R2-S1-02)', async () => {
    const { services } = await setup()
    const createdPlayers: Array<{
      load: ReturnType<typeof vi.fn>
      reload: ReturnType<typeof vi.fn>
      destroy: ReturnType<typeof vi.fn>
      emitState: (s: LiveStreamPlayerState) => void
    }> = []

    const room = useLiveRoomPage(services, 21452505, () => undefined, {
      webSocketCtor: FakeLiveSocket as unknown as LiveDanmakuClientOptions['webSocketCtor'],
      createStreamPlayer: (opts) => {
        let state: LiveStreamPlayerState = 'idle'
        const emitState = (next: LiveStreamPlayerState) => {
          state = next
          opts.onStateChange?.(next)
        }
        const player = {
          get state() {
            return state
          },
          hasActiveTimer: false,
          load: vi.fn(async () => {
            emitState('loading')
          }),
          reload: vi.fn(async () => {
            emitState('loading')
            throw new Error('reload boom')
          }),
          pause: vi.fn(),
          play: vi.fn(async () => undefined),
          destroy: vi.fn(),
          emitState,
        }
        createdPlayers.push(player)
        return player
      },
    })

    const Host = defineComponent({
      components: { LiveRoomView },
      setup() {
        return { room }
      },
      template: `<LiveRoomView :model="room.vm.value" :attach-video="room.actions.attachVideo" />`,
    })

    const wrapper = mount(Host, { attachTo: document.body })
    try {
      await room.actions.load()
      await nextTick()
      expect(room.vm.value.playerState).toBe('loading')
      expect(wrapper.find('.stage-center-status').exists()).toBe(true)

      // 1. selectQuality() rejects while playerState is 'loading' -> MUST transition to 'error' and show live-stream-error
      vi.spyOn(services.live, 'playInfo').mockRejectedValueOnce(new Error('network error'))
      await room.actions.selectQuality(400)
      await nextTick()

      expect(room.vm.value.playerState).toBe('error')
      expect(room.vm.value.streamError).toBeTruthy()
      expect(wrapper.find('[data-testid="live-stream-error"]').exists()).toBe(true)
      expect(wrapper.find('.stage-center-status').exists()).toBe(false)

      // 2. reloadStream() via startStream rejects -> MUST transition back to 'error' (not stuck in 'loading')
      vi.spyOn(services.live, 'playInfo').mockRejectedValueOnce(new Error('reload playInfo failed'))
      await room.actions.reloadStream()
      await nextTick()

      expect(room.vm.value.playerState).toBe('error')
      expect(room.vm.value.streamError).toBeTruthy()
      expect(wrapper.find('[data-testid="live-stream-error"]').exists()).toBe(true)
      expect(wrapper.find('.stage-center-status').exists()).toBe(false)

      // 3. Reload succeeds to recreate player, then livePlayer.reload() rejects -> MUST transition to 'error'
      await room.actions.reloadStream()
      await nextTick()
      expect(createdPlayers.length).toBeGreaterThanOrEqual(2)
      await room.actions.reloadStream()
      await nextTick()

      expect(room.vm.value.playerState).toBe('error')
      expect(room.vm.value.streamError).toBeTruthy()
      expect(wrapper.find('[data-testid="live-stream-error"]').exists()).toBe(true)
      expect(wrapper.find('.stage-center-status').exists()).toBe(false)

      // 4. Direct view guard: even if playerState === 'loading' alongside an active streamError, error overlay takes precedence over spinner
      const directWrapper = mount(LiveRoomView, {
        props: {
          model: {
            ...room.vm.value,
            isLive: true,
            playerState: 'loading',
            streamError: '切换画质失败，请重试',
          },
          attachVideo: () => undefined,
        },
        attachTo: document.body,
      })
      try {
        expect(directWrapper.find('[data-testid="live-stream-error"]').exists()).toBe(true)
        expect(directWrapper.find('.stage-center-status').exists()).toBe(false)
      } finally {
        directWrapper.unmount()
      }
    } finally {
      wrapper.unmount()
      room.actions.cleanup()
    }
  })
})
