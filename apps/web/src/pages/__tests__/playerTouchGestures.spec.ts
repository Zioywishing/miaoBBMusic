import { defineComponent, nextTick } from 'vue'
import { mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { MockNativeTransport } from '@test/MockNativeTransport'
import { mockWebPipeline } from '@test/mockWebPipeline'
import PlayerView, { resetSessionStageBrightness } from '@/pages/player/components/PlayerView.vue'
import { findAdjacentSeasonEpisode, useWebPlayerPage } from '@/pages/player/hooks/useWebPlayerPage'
import SettingsPageView from '@/pages/settings/components/SettingsPageView.vue'
import { useSettingsPage } from '@/pages/settings/hooks/useSettingsPage'
import { WebPipeline } from '@/playback/WebPipeline'
import { NativeServices } from '@/services/NativeServices'
import { usePlayerStore } from '@/stores/player'
import { useSettingsStore } from '@/stores/settings'
import type { VideoSeason, VideoShotData } from '@/types/app'

function makeSession(overrides: Partial<{ videoId: string; partId: string; durationMs: number; positionMs: number }> = {}) {
  return {
    sessionId: 'sess-touch-1',
    videoId: overrides.videoId ?? 'BV1gesture001',
    partId: overrides.partId ?? 'cid-1',
    title: '影院手势测试视频',
    authorName: '测试频道',
    durationMs: overrides.durationMs ?? 240_000,
    positionMs: overrides.positionMs ?? 60_000,
    durationLabel: '4:00',
    positionLabel: '1:00',
    playing: true,
    quality: 80,
    qualityLabel: '1080P',
    nextQuality: 80,
  }
}

function makeVideoshot(overrides: Partial<VideoShotData> = {}): VideoShotData {
  return {
    available: true,
    imgXLen: 10,
    imgYLen: 10,
    imgXSize: 160,
    imgYSize: 90,
    images: ['http://127.0.0.1:12345/api/media-proxy?url=gesture-sheet-0.jpg'],
    index: [0, 20, 40, 60, 80, 100, 120, 140, 160, 180, 200, 220],
    ...overrides,
  }
}

function dispatchPointer(
  target: EventTarget,
  type: string,
  init: { pointerId?: number; pointerType?: string; clientX?: number; clientY?: number; button?: number } = {},
) {
  const evt = new MouseEvent(type, {
    bubbles: true,
    cancelable: true,
    clientX: init.clientX ?? 0,
    clientY: init.clientY ?? 0,
    button: init.button ?? 0,
  })
  Object.defineProperty(evt, 'pointerId', { value: init.pointerId ?? 1 })
  Object.defineProperty(evt, 'pointerType', { value: init.pointerType ?? 'touch' })
  target.dispatchEvent(evt)
  return evt
}

function mockStageRect(el: Element, width = 800, height = 450, left = 0, top = 0) {
  return vi.spyOn(el, 'getBoundingClientRect').mockReturnValue({
    left,
    top,
    right: left + width,
    bottom: top + height,
    width,
    height,
    x: left,
    y: top,
    toJSON: () => ({}),
  })
}

function mountPlayerView(extraProps: Record<string, unknown> = {}) {
  return mount(PlayerView, {
    props: {
      session: makeSession(),
      desiredPlaying: true,
      fullscreen: false,
      volume: 0.5,
      volumeLabel: '50%',
      rate: 1,
      playbackRateLabel: '1×',
      videoQualities: [{ value: 80, label: '1080P' }],
      audioQualities: [],
      audioQuality: 30280,
      qualityPending: false,
      activePluginCount: 0,
      playbackBuffering: false,
      playbackError: '',
      epoch: 1,
      outputGeneration: 1,
      videoWidth: 1280,
      videoHeight: 720,
      posterUrl: '',
      boostActive: false,
      videoshot: null,
      enablePlayerGestures: true,
      ...extraProps,
    },
    global: {
      stubs: {
        WebVideoSurface: true,
      },
    },
    attachTo: document.body,
  })
}

describe('Sprint 15 Pillar 2 — Cinema Touch Gestures, enablePlayerGestures, S3-07 Dedup & Player PGC', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
    resetSessionStageBrightness()
    Object.defineProperty(window, 'innerWidth', { value: 1024, configurable: true })
    Object.defineProperty(window, 'innerHeight', { value: 768, configurable: true })
  })

  afterEach(() => {
    vi.useRealTimers()
    vi.restoreAllMocks()
    resetSessionStageBrightness()
  })

  it('enforces the 28px four-edge system gesture moat so Android edge-back & notification shade never conflict', async () => {
    const wrapper = mountPlayerView({ fullscreen: true })
    try {
      const stage = wrapper.get('.stage-surface')
      mockStageRect(stage.element, 1024, 768, 0, 0)

      // Left edge (clientX = 20 <= 28)
      dispatchPointer(stage.element, 'pointerdown', { pointerId: 1, pointerType: 'touch', clientX: 20, clientY: 300 })
      dispatchPointer(stage.element, 'pointermove', { pointerId: 1, pointerType: 'touch', clientX: 220, clientY: 300 })
      dispatchPointer(stage.element, 'pointerup', { pointerId: 1, pointerType: 'touch', clientX: 220, clientY: 300 })
      await nextTick()

      // Right edge (clientX = 1004 >= 1024 - 28)
      dispatchPointer(stage.element, 'pointerdown', { pointerId: 2, pointerType: 'touch', clientX: 1004, clientY: 300 })
      dispatchPointer(stage.element, 'pointermove', { pointerId: 2, pointerType: 'touch', clientX: 800, clientY: 300 })
      dispatchPointer(stage.element, 'pointerup', { pointerId: 2, pointerType: 'touch', clientX: 800, clientY: 300 })
      await nextTick()

      // Top edge (clientY = 20 <= 28)
      dispatchPointer(stage.element, 'pointerdown', { pointerId: 3, pointerType: 'touch', clientX: 250, clientY: 20 })
      dispatchPointer(stage.element, 'pointermove', { pointerId: 3, pointerType: 'touch', clientX: 250, clientY: 220 })
      dispatchPointer(stage.element, 'pointerup', { pointerId: 3, pointerType: 'touch', clientX: 250, clientY: 220 })
      await nextTick()

      // Bottom edge (clientY = 750 >= 768 - 28)
      dispatchPointer(stage.element, 'pointerdown', { pointerId: 4, pointerType: 'touch', clientX: 800, clientY: 750 })
      dispatchPointer(stage.element, 'pointermove', { pointerId: 4, pointerType: 'touch', clientX: 800, clientY: 500 })
      dispatchPointer(stage.element, 'pointerup', { pointerId: 4, pointerType: 'touch', clientX: 800, clientY: 500 })
      await nextTick()

      expect(wrapper.find('[data-testid="gesture-hud"]').exists()).toBe(false)
      expect(wrapper.find('[data-testid="stage-brightness-dimmer"]').exists()).toBe(false)
      expect(wrapper.emitted('seek')).toBeUndefined()
      expect(wrapper.emitted('volume')).toBeUndefined()
    } finally {
      wrapper.unmount()
    }
  })

  it('strictly isolates desktop mouse drags from touch slide gestures while preserving click/dblclick', async () => {
    const wrapper = mountPlayerView({ fullscreen: true })
    try {
      const stage = wrapper.get('.stage-surface')
      mockStageRect(stage.element, 800, 450, 0, 0)

      // Horizontal mouse drag must NEVER enter seek gesture
      dispatchPointer(stage.element, 'pointerdown', { pointerId: 1, pointerType: 'mouse', button: 0, clientX: 200, clientY: 220 })
      dispatchPointer(stage.element, 'pointermove', { pointerId: 1, pointerType: 'mouse', button: 0, clientX: 380, clientY: 220 })
      await nextTick()
      expect(wrapper.find('[data-testid="gesture-hud"]').exists()).toBe(false)
      dispatchPointer(stage.element, 'pointerup', { pointerId: 1, pointerType: 'mouse', button: 0, clientX: 380, clientY: 220 })
      await nextTick()
      expect(wrapper.emitted('seek')).toBeUndefined()

      // Vertical mouse drag on left/right half in fullscreen must NEVER change brightness or volume
      dispatchPointer(stage.element, 'pointerdown', { pointerId: 2, pointerType: 'mouse', button: 0, clientX: 180, clientY: 160 })
      dispatchPointer(stage.element, 'pointermove', { pointerId: 2, pointerType: 'mouse', button: 0, clientX: 180, clientY: 360 })
      dispatchPointer(stage.element, 'pointerup', { pointerId: 2, pointerType: 'mouse', button: 0, clientX: 180, clientY: 360 })
      await nextTick()
      expect(wrapper.find('[data-testid="stage-brightness-dimmer"]').exists()).toBe(false)
      expect(wrapper.emitted('volume')).toBeUndefined()

      // Desktop click/dblclick remain intact
      await stage.trigger('click')
      expect(wrapper.emitted('toggle')).toHaveLength(1)
      await stage.trigger('dblclick')
      expect(wrapper.emitted('fullscreen')).toHaveLength(1)
    } finally {
      wrapper.unmount()
    }
  })

  it('allows vertical scroll passthrough in non-fullscreen and commits horizontal seek once on pointerup without revealing hidden controls', async () => {
    vi.useFakeTimers()
    const wrapper = mountPlayerView({ fullscreen: false })
    try {
      const stage = wrapper.get('.stage-surface')
      mockStageRect(stage.element, 600, 338, 0, 100)

      // Hide controls via inactivity timer first
      await vi.advanceTimersByTimeAsync(2500)
      expect(wrapper.get('.player-page').classes()).toContain('controls-hidden')

      // Vertical swipe in non-fullscreen yields immediately to native pan-y scroll
      dispatchPointer(stage.element, 'pointerdown', { pointerId: 1, pointerType: 'touch', clientX: 150, clientY: 260 })
      dispatchPointer(stage.element, 'pointermove', { pointerId: 1, pointerType: 'touch', clientX: 152, clientY: 160 })
      await nextTick()
      expect(wrapper.find('[data-testid="gesture-hud"]').exists()).toBe(false)
      expect(wrapper.find('[data-testid="stage-brightness-dimmer"]').exists()).toBe(false)
      expect(wrapper.emitted('volume')).toBeUndefined()
      dispatchPointer(stage.element, 'pointerup', { pointerId: 1, pointerType: 'touch', clientX: 152, clientY: 160 })
      await nextTick()

      // Horizontal swipe in non-fullscreen locks seek, requests videoshot lazily, and does NOT pop open .overlay-controls
      // durationMs = 240_000 -> spanMs = 60_000; dx = +150 / 600 = +0.25 -> +15_000ms -> targetMs = 75_000ms
      dispatchPointer(stage.element, 'pointerdown', { pointerId: 2, pointerType: 'touch', clientX: 200, clientY: 250 })
      dispatchPointer(stage.element, 'pointermove', { pointerId: 2, pointerType: 'touch', clientX: 350, clientY: 252 })
      await nextTick()

      expect(wrapper.get('.player-page').classes()).toContain('controls-hidden')
      expect(wrapper.emitted('requestVideoshot')).toHaveLength(1)
      expect(wrapper.emitted('seek')).toBeUndefined()
      const hud = wrapper.get('[data-testid="gesture-hud"]')
      expect(hud.attributes('data-gesture-mode')).toBe('seek')
      expect(hud.text()).toContain('01:15')
      expect(hud.text()).toContain('+00:15')

      // Commit once on pointerup & suppress follow-up synthetic click
      dispatchPointer(stage.element, 'pointerup', { pointerId: 2, pointerType: 'touch', clientX: 350, clientY: 252 })
      await nextTick()
      expect(wrapper.emitted('seek')).toEqual([[75_000]])

      await stage.trigger('click')
      expect(wrapper.emitted('toggle')).toBeUndefined()

      // HUD fades out cleanly after 400ms
      await vi.advanceTimersByTimeAsync(410)
      expect(wrapper.find('[data-testid="gesture-hud"]').exists()).toBe(false)
    } finally {
      wrapper.unmount()
    }
  })

  it('supports fullscreen left-half brightness (15% floor + dimmer + session persistence), right-half volume, and videoshot seek sprite', async () => {
    vi.useFakeTimers()
    const wrapper = mountPlayerView({ fullscreen: true, volume: 0.5, videoshot: makeVideoshot() })
    try {
      const stage = wrapper.get('.stage-surface')
      mockStageRect(stage.element, 800, 450, 0, 0)

      // 1. Left half vertical drag down -> clamps brightness at 15% (0.15), opacity = (1 - 0.15) * 0.78 = 0.663
      dispatchPointer(stage.element, 'pointerdown', { pointerId: 1, pointerType: 'touch', clientX: 160, clientY: 100 })
      dispatchPointer(stage.element, 'pointermove', { pointerId: 1, pointerType: 'touch', clientX: 160, clientY: 420 })
      await nextTick()

      const brightHud = wrapper.get('[data-testid="gesture-hud"]')
      expect(brightHud.attributes('data-gesture-mode')).toBe('brightness')
      expect(brightHud.text()).toContain('15%')
      const dimmer = wrapper.get('[data-testid="stage-brightness-dimmer"]')
      expect(dimmer.attributes('style')).toContain('opacity: 0.663')
      dispatchPointer(stage.element, 'pointerup', { pointerId: 1, pointerType: 'touch', clientX: 160, clientY: 420 })
      await vi.advanceTimersByTimeAsync(420)

      // 2. Right half vertical drag up -> increases volume smoothly up to 100%
      dispatchPointer(stage.element, 'pointerdown', { pointerId: 2, pointerType: 'touch', clientX: 640, clientY: 360 })
      dispatchPointer(stage.element, 'pointermove', { pointerId: 2, pointerType: 'touch', clientX: 640, clientY: 160 })
      await nextTick()

      const volHud = wrapper.get('[data-testid="gesture-hud"]')
      expect(volHud.attributes('data-gesture-mode')).toBe('volume')
      expect(volHud.text()).toContain('100%')
      const volEmits = wrapper.emitted('volume')
      expect(volEmits && volEmits.length).toBeGreaterThan(0)
      expect(volEmits![volEmits!.length - 1]![0]).toBe(1)
      dispatchPointer(stage.element, 'pointerup', { pointerId: 2, pointerType: 'touch', clientX: 640, clientY: 160 })
      await vi.advanceTimersByTimeAsync(420)

      // 3. Horizontal seek with videoshot sprite preloader -> thumb appears cleanly once sheet @load fires
      dispatchPointer(stage.element, 'pointerdown', { pointerId: 3, pointerType: 'touch', clientX: 300, clientY: 220 })
      dispatchPointer(stage.element, 'pointermove', { pointerId: 3, pointerType: 'touch', clientX: 500, clientY: 220 })
      await nextTick()
      const preload = wrapper.get('[data-testid="gesture-hud"] img.scrub-preload-img')
      await preload.trigger('load')
      await nextTick()

      const thumb = wrapper.get('[data-testid="gesture-seek-thumb"]')
      const sprite = thumb.get('img.gesture-seek-sprite')
      expect(sprite.attributes('style')).toContain('translate3d(')
      expect(sprite.attributes('style')).toContain('height: auto')
      expect(wrapper.emitted('seek')).toBeUndefined()
      dispatchPointer(stage.element, 'pointerup', { pointerId: 3, pointerType: 'touch', clientX: 500, clientY: 220 })
      await nextTick()
      expect(wrapper.emitted('seek')).toEqual([[75_000]])
    } finally {
      wrapper.unmount()
    }

    // Brightness persists across episode remount within the same app session
    const remounted = mountPlayerView({ fullscreen: false })
    try {
      expect(remounted.get('[data-testid="stage-brightness-dimmer"]').attributes('style')).toContain('opacity: 0.663')
    } finally {
      remounted.unmount()
    }
  })

  it('aborts uncommitted seek on multi-touch, pointercancel, and window blur without leaking timers', async () => {
    const wrapper = mountPlayerView({ fullscreen: true })
    try {
      const stage = wrapper.get('.stage-surface')
      mockStageRect(stage.element, 800, 450, 0, 0)

      // Case 1: Multi-touch aborts active seek
      dispatchPointer(stage.element, 'pointerdown', { pointerId: 1, pointerType: 'touch', clientX: 200, clientY: 200 })
      dispatchPointer(stage.element, 'pointermove', { pointerId: 1, pointerType: 'touch', clientX: 350, clientY: 200 })
      await nextTick()
      expect(wrapper.find('[data-testid="gesture-hud"]').exists()).toBe(true)

      dispatchPointer(stage.element, 'pointerdown', { pointerId: 2, pointerType: 'touch', clientX: 400, clientY: 200 })
      await nextTick()
      expect(wrapper.find('[data-testid="gesture-hud"]').exists()).toBe(false)
      dispatchPointer(stage.element, 'pointerup', { pointerId: 1, pointerType: 'touch', clientX: 350, clientY: 200 })
      dispatchPointer(stage.element, 'pointerup', { pointerId: 2, pointerType: 'touch', clientX: 400, clientY: 200 })
      expect(wrapper.emitted('seek')).toBeUndefined()

      // Case 2: pointercancel discards uncommitted seek
      dispatchPointer(stage.element, 'pointerdown', { pointerId: 3, pointerType: 'touch', clientX: 200, clientY: 200 })
      dispatchPointer(stage.element, 'pointermove', { pointerId: 3, pointerType: 'touch', clientX: 360, clientY: 200 })
      await nextTick()
      dispatchPointer(stage.element, 'pointercancel', { pointerId: 3, pointerType: 'touch', clientX: 360, clientY: 200 })
      await nextTick()
      expect(wrapper.find('[data-testid="gesture-hud"]').exists()).toBe(false)
      expect(wrapper.emitted('seek')).toBeUndefined()

      // Case 3: window blur discards uncommitted seek
      dispatchPointer(stage.element, 'pointerdown', { pointerId: 4, pointerType: 'touch', clientX: 200, clientY: 200 })
      dispatchPointer(stage.element, 'pointermove', { pointerId: 4, pointerType: 'touch', clientX: 360, clientY: 200 })
      await nextTick()
      window.dispatchEvent(new Event('blur'))
      await nextTick()
      expect(wrapper.find('[data-testid="gesture-hud"]').exists()).toBe(false)
      expect(wrapper.emitted('seek')).toBeUndefined()
    } finally {
      wrapper.unmount()
    }
  })

  it('enforces mutual exclusion between 12px slide lock and 350ms 2.0× long-press boost', async () => {
    vi.useFakeTimers()
    const wrapper = mountPlayerView({ fullscreen: true })
    try {
      const stage = wrapper.get('.stage-surface')
      mockStageRect(stage.element, 800, 450, 0, 0)

      // Path A: Sliding > 12px at 100ms cancels long-press; holding past 500ms never triggers boost
      dispatchPointer(stage.element, 'pointerdown', { pointerId: 1, pointerType: 'touch', clientX: 250, clientY: 220 })
      await vi.advanceTimersByTimeAsync(100)
      dispatchPointer(stage.element, 'pointermove', { pointerId: 1, pointerType: 'touch', clientX: 350, clientY: 220 })
      await vi.advanceTimersByTimeAsync(500)
      expect(wrapper.emitted('boost')).toBeUndefined()
      expect(wrapper.get('[data-testid="gesture-hud"]').attributes('data-gesture-mode')).toBe('seek')
      dispatchPointer(stage.element, 'pointerup', { pointerId: 1, pointerType: 'touch', clientX: 350, clientY: 220 })
      await vi.advanceTimersByTimeAsync(450)

      // Path B: Holding 350ms locks boost; dragging 140px afterward never enters seek/volume/brightness
      dispatchPointer(stage.element, 'pointerdown', { pointerId: 2, pointerType: 'touch', clientX: 250, clientY: 220 })
      await vi.advanceTimersByTimeAsync(360)
      expect(wrapper.emitted('boost')).toEqual([[true]])
      dispatchPointer(stage.element, 'pointermove', { pointerId: 2, pointerType: 'touch', clientX: 400, clientY: 220 })
      await nextTick()
      expect(wrapper.find('[data-testid="gesture-hud"]').exists()).toBe(false)
      dispatchPointer(stage.element, 'pointerup', { pointerId: 2, pointerType: 'touch', clientX: 400, clientY: 220 })
      expect(wrapper.emitted('boost')).toEqual([[true], [false]])
      expect(wrapper.emitted('seek')).toHaveLength(1)
    } finally {
      wrapper.unmount()
    }
  })

  it('disables slide gestures cleanly when enablePlayerGestures is false while keeping 2.0× boost and ±10s double-tap', async () => {
    vi.useFakeTimers()
    const wrapper = mountPlayerView({ fullscreen: true, enablePlayerGestures: false })
    try {
      const stage = wrapper.get('.stage-surface')
      mockStageRect(stage.element, 800, 450, 0, 0)

      // Horizontal & vertical swipes do nothing
      dispatchPointer(stage.element, 'pointerdown', { pointerId: 1, pointerType: 'touch', clientX: 200, clientY: 220 })
      dispatchPointer(stage.element, 'pointermove', { pointerId: 1, pointerType: 'touch', clientX: 380, clientY: 220 })
      dispatchPointer(stage.element, 'pointerup', { pointerId: 1, pointerType: 'touch', clientX: 380, clientY: 220 })
      dispatchPointer(stage.element, 'pointerdown', { pointerId: 2, pointerType: 'touch', clientX: 160, clientY: 120 })
      dispatchPointer(stage.element, 'pointermove', { pointerId: 2, pointerType: 'touch', clientX: 160, clientY: 360 })
      dispatchPointer(stage.element, 'pointerup', { pointerId: 2, pointerType: 'touch', clientX: 160, clientY: 360 })
      await nextTick()

      expect(wrapper.find('[data-testid="gesture-hud"]').exists()).toBe(false)
      expect(wrapper.find('[data-testid="stage-brightness-dimmer"]').exists()).toBe(false)
      expect(wrapper.emitted('seek')).toBeUndefined()
      expect(wrapper.emitted('volume')).toBeUndefined()

      // Long-press 2.0× still works when enablePlayerGestures is false
      dispatchPointer(stage.element, 'pointerdown', { pointerId: 3, pointerType: 'touch', clientX: 400, clientY: 220 })
      await vi.advanceTimersByTimeAsync(360)
      expect(wrapper.emitted('boost')).toEqual([[true]])
      dispatchPointer(stage.element, 'pointerup', { pointerId: 3, pointerType: 'touch', clientX: 400, clientY: 220 })
      expect(wrapper.emitted('boost')).toEqual([[true], [false]])

      // Double-tap right third still seeks +10s
      await vi.advanceTimersByTimeAsync(500)
      dispatchPointer(stage.element, 'pointerdown', { pointerId: 4, pointerType: 'touch', clientX: 700, clientY: 220 })
      dispatchPointer(stage.element, 'pointerup', { pointerId: 4, pointerType: 'touch', clientX: 700, clientY: 220 })
      await vi.advanceTimersByTimeAsync(120)
      dispatchPointer(stage.element, 'pointerdown', { pointerId: 5, pointerType: 'touch', clientX: 700, clientY: 220 })
      dispatchPointer(stage.element, 'pointerup', { pointerId: 5, pointerType: 'touch', clientX: 700, clientY: 220 })
      expect(wrapper.emitted('seek')).toEqual([[70_000]])
    } finally {
      wrapper.unmount()
    }
  })

  it('persists enablePlayerGestures via settings store and SettingsPageView switch with rollback on error', async () => {
    const transport = new MockNativeTransport({ jobTickMs: 1 })
    const services = new NativeServices(transport, mockWebPipeline)
    const settingsStore = useSettingsStore()
    expect(settingsStore.enablePlayerGestures).toBe(true)

    const page = useSettingsPage(services)
    expect(page.vm.value.enablePlayerGestures).toBe(true)

    const updateSpy = vi.spyOn(services.settings, 'update')
    await page.actions.setFeatureSwitch('enablePlayerGestures', false)
    expect(updateSpy).toHaveBeenCalledWith({ enablePlayerGestures: false })
    expect(settingsStore.enablePlayerGestures).toBe(false)

    // Rollback on failure
    updateSpy.mockRejectedValueOnce(new Error('NETWORK_FAIL'))
    await page.actions.setFeatureSwitch('enablePlayerGestures', true)
    expect(settingsStore.enablePlayerGestures).toBe(false)

    // SettingsPageView renders the switch in 播放体验
    const wrapper = mount(SettingsPageView, {
      props: {
        userName: '测试用户',
        loggedIn: true,
        message: '',
        mediaStorage: { label: '播放缓存', sizeLabel: '0 B', widthStyle: '0%' },
        totalStorageLabel: '0 B',
        enablePlayerGestures: false,
      },
      global: {
        stubs: { RouterLink: true },
      },
    })
    try {
      const sw = wrapper.get('[data-testid="settings-player-gestures"]')
      expect(sw.attributes('aria-label')).toBe('播放器触控手势')
      ;(sw.element as HTMLElement & { checked: boolean }).checked = true
      sw.element.dispatchEvent(new Event('change', { bubbles: true }))
      await nextTick()
      expect(wrapper.emitted('featureSwitch')).toEqual([['enablePlayerGestures', true]])
    } finally {
      wrapper.unmount()
    }
  })

  it('deduplicates S3-07 burst plugins.list calls (5 -> 1) and invalidates immediately on mutation or TTL expiry', async () => {
    vi.useFakeTimers()
    const transport = new MockNativeTransport({ jobTickMs: 1 })
    let listCalls = 0
    const origRequest = transport.request.bind(transport)
    vi.spyOn(transport, 'request').mockImplementation(((method: string, payload?: unknown) => {
      if (method === 'plugins.list') {
        listCalls += 1
        return Promise.resolve({ items: [{ manifest: { id: 'p1', name: 'Plugin 1', version: '1.0.0' }, enabled: true }] })
      }
      if (method === 'plugins.addRepository') {
        return Promise.resolve({ added: true })
      }
      return origRequest(method as never, payload as never)
    }) as typeof transport.request)

    const services = new NativeServices(transport)

    // 5 concurrent / burst calls across NativeServices.plugins.list & WebPipeline.activate -> 1 single IPC!
    await Promise.all([
      services.plugins.list(),
      services.plugins.list(),
      services.plugins.list(),
      services.webPipeline.activate('startup'),
      services.webPipeline.activate('player.changed'),
    ])
    expect(listCalls).toBe(1)

    // Still cached within 2000ms window
    await vi.advanceTimersByTimeAsync(1_500)
    await services.plugins.list()
    expect(listCalls).toBe(1)

    // Mutation immediately invalidates cache
    await services.plugins.addRepository('miaomusic', 'demo-plugin')
    await services.plugins.list()
    expect(listCalls).toBe(2)

    // After TTL > 2000ms, refreshes cleanly
    await vi.advanceTimersByTimeAsync(2_100)
    await services.plugins.list()
    expect(listCalls).toBe(3)
  })

  it('invalidates S3-07 plugins.list cache immediately upon receiving a transport plugins event', async () => {
    const listeners = new Set<(event: { topic: string }) => void>()
    let listCalls = 0
    const fakeTransport = {
      request: vi.fn(async (method: string) => {
        if (method === 'plugins.list') {
          listCalls += 1
          return { items: [] }
        }
        return {}
      }),
      subscribe: (cb: (event: { topic: string }) => void) => {
        listeners.add(cb)
        return () => { listeners.delete(cb) }
      },
    }
    const services = new NativeServices(fakeTransport as never)

    await services.plugins.list()
    await services.plugins.list()
    expect(listCalls).toBe(1)

    // Transport pushes 'plugins' event -> cache invalidated immediately!
    listeners.forEach((cb) => cb({ topic: 'plugins' }))
    await Promise.resolve()
    await services.plugins.list()
    expect(listCalls).toBe(2)
  })

  it('protects PGC auto-next within the same section (never crossing into trailers) while keeping UGC cross-section navigation', () => {
    const pgcSeason: VideoSeason = {
      seasonId: 24439,
      title: '人生一串',
      coverId: null,
      epCount: 4,
      sections: [
        {
          sectionId: 1,
          title: '正片',
          episodes: [
            { epId: 216794, aid: 10001, videoId: 'ep216794', partId: 'cid-1', title: '第1集 无肉不欢', durationMs: 1800_000, coverId: '', badge: null, isPgc: true },
            { epId: 216795, aid: 10002, videoId: 'ep216795', partId: 'cid-2', title: '第2集 比夜更黑', durationMs: 1800_000, coverId: '', badge: '会员', isPgc: true },
          ],
        },
        {
          sectionId: 2,
          title: '预告与花絮',
          episodes: [
            { epId: 216900, aid: 10003, videoId: 'ep216900', partId: 'cid-3', title: '定档预告', durationMs: 90_000, coverId: '', badge: '预告', isPgc: true },
          ],
        },
      ],
    }

    expect(findAdjacentSeasonEpisode(pgcSeason, 'ep216794', 1)?.videoId).toBe('ep216795')
    expect(findAdjacentSeasonEpisode(pgcSeason, 'ep216795', 1)).toBeNull()
    expect(findAdjacentSeasonEpisode(pgcSeason, 'ep216900', -1)).toBeNull()

    const ugcSeason: VideoSeason = {
      seasonId: 100,
      title: 'UGC 合集',
      coverId: null,
      epCount: 2,
      sections: [
        {
          sectionId: 1,
          title: '第一部',
          episodes: [
            { epId: 1, aid: 20001, videoId: 'BV1ugc0001', partId: 'p1', title: 'UGC 1', durationMs: 60_000, coverId: '' },
          ],
        },
        {
          sectionId: 2,
          title: '第二部',
          episodes: [
            { epId: 2, aid: 20002, videoId: 'BV1ugc0002', partId: 'p2', title: 'UGC 2', durationMs: 60_000, coverId: '' },
          ],
        },
      ],
    }
    expect(findAdjacentSeasonEpisode(ugcSeason, 'BV1ugc0001', 1)?.videoId).toBe('BV1ugc0002')
  })

  it('forwards epId and surfaces isPreview in WebPipeline and shows the subtle preview HUD toast once in useWebPlayerPage', async () => {
    // 1. WebPipeline epId forwarding & isPreview snapshot exposure
    const resolvedPayloads: Array<Record<string, unknown>> = []
    class MockWorker {
      onmessage: ((event: { data: any }) => void) | null = null
      onerror: ((event: any) => void) | null = null
      postMessage(msg: any) {
        if (msg.type === 'prepare') {
          queueMicrotask(() => {
            this.onmessage?.({ data: { type: 'result', id: msg.id, value: { nodes: msg.nodes ?? [], resolvedGraph: { nodes: [], edges: [] } } } })
          })
        } else if (['open', 'stop', 'parameters', 'activate', 'unload'].includes(msg.type)) {
          queueMicrotask(() => {
            this.onmessage?.({ data: { type: 'result', id: msg.id, value: { ok: true } } })
          })
        }
      }
      terminate = vi.fn()
    }
    class MockAudioWorkletNode {
      port = { postMessage: vi.fn(), onmessage: null as any }
      connect = vi.fn((target: any) => target)
      disconnect = vi.fn()
    }
    class MockAudioContext {
      sampleRate = 48000
      state = 'running'
      currentTime = 1.0
      baseLatency = 0.005
      outputLatency = 0.005
      destination = { connect: vi.fn(), disconnect: vi.fn() }
      audioWorklet = { addModule: vi.fn(async () => undefined) }
      resume = vi.fn(async () => undefined)
      getOutputTimestamp = () => ({ contextTime: 1.0, performanceTime: performance.now() })
      createAnalyser = () => ({ fftSize: 8, connect: vi.fn((target: any) => target), disconnect: vi.fn() })
    }
    vi.stubGlobal('Worker', MockWorker)
    vi.stubGlobal('AudioWorkletNode', MockAudioWorkletNode)
    vi.stubGlobal('AudioContext', MockAudioContext)

    const host = {
      request: vi.fn(async (method: string, payload?: Record<string, unknown>) => {
        if (method === 'plugins.list') return { items: [] }
        if (method === 'media.release') return { released: true }
        if (method === 'media.resolve') {
          resolvedPayloads.push(payload ?? {})
          return {
            sourceId: 'pgc-src-1',
            audioUrl: 'https://example.invalid/preview.mp4',
            durationMs: 360_000,
            isPreview: true,
            contentIdentity: { videoId: 'ep199612', partId: 'cid-preview' },
            selection: { videoQuality: 80, audioQuality: 30280, videoQualities: [80], audioQualities: [30280] },
          }
        }
        return {}
      }),
    }
    const pipeline = new WebPipeline(host)
    try {
      const opened = await pipeline.request('player.open', {
        videoId: 'ep199612',
        partId: 'cid-preview',
        epId: 199612,
        quality: 80,
        positionMs: 0,
        autoplay: false,
      })
      expect(resolvedPayloads[0]?.epId).toBe(199612)
      expect(opened.isPreview).toBe(true)
      expect(pipeline.snapshot().isPreview).toBe(true)

      const stopped = await pipeline.request('player.stop', {})
      expect(stopped.isPreview).toBe(false)
    } finally {
      pipeline.dispose()
      vi.unstubAllGlobals()
    }

    // 2. useWebPlayerPage forwards epId, exposes vm.isPreview + vm.enablePlayerGestures, and toasts preview notice
    const previewSnapshot = {
      epoch: 1,
      graphRevision: 1,
      graphState: 'ready',
      state: 'playing',
      desired: 'playing',
      positionMs: 0,
      durationMs: 360_000,
      volume: 1,
      rate: 1,
      renderedFrames: 1,
      droppedFrames: 0,
      audioFramesSubmitted: 1,
      bufferingCount: 0,
      reconnectCount: 0,
      backend: 'webcodecs-webaudio',
      nodes: [],
      edges: null,
      error: null,
      isPreview: true,
      selection: { videoQuality: 80, audioQuality: 30280, videoQualities: [80], audioQualities: [30280] },
    }
    const openSpy = vi.fn(async (_req: Record<string, unknown>) => previewSnapshot)
    const services = {
      player: {
        graph: async () => ({ nodes: [], edges: null }),
        attachVideo: async () => ({}),
        detachVideo: async () => ({}),
        pause: async () => ({ ...previewSnapshot, state: 'paused', desired: 'paused' }),
        open: openSpy,
        play: async () => previewSnapshot,
        snapshot: async () => previewSnapshot,
        stop: async () => ({ ...previewSnapshot, state: 'idle', desired: 'paused', isPreview: false }),
        fullscreen: async (fullscreen: boolean) => ({ fullscreen }),
        volume: async (volume: number) => ({ ...previewSnapshot, volume }),
      },
    } as unknown as NativeServices

    const playerStore = usePlayerStore()
    playerStore.replace({
      sessionId: 'pgc-sess-1',
      videoId: 'ep199612',
      partId: 'cid-preview',
      title: '人生一串 VIP 集',
      authorName: '纪录片',
      durationMs: 360_000,
      positionMs: 0,
      playing: true,
      quality: 80,
      rate: 1,
    })

    const settingsStore = useSettingsStore()
    settingsStore.setSwitch('enablePlayerGestures', false)

    let exposed: ReturnType<typeof useWebPlayerPage> | null = null
    const Host = defineComponent({
      setup() {
        exposed = useWebPlayerPage(services)
        return () => null
      },
    })
    const wrapper = mount(Host)
    try {
      await vi.waitFor(() => {
        expect(openSpy).toHaveBeenCalled()
      })
      expect(openSpy.mock.calls[0]![0]).toMatchObject({ videoId: 'ep199612', epId: 199612 })
      expect(exposed!.vm.value.isPreview).toBe(true)
      expect(exposed!.vm.value.enablePlayerGestures).toBe(false)
      expect(exposed!.vm.value.hudToast).toContain('大会员专享，当前试看前段')
    } finally {
      wrapper.unmount()
    }
  })

  it('S15-UX1-01: ignores bubbling lostpointercapture from child <canvas> during Chromium capture transfer and only cancels on stage-surface self lostpointercapture', async () => {
    vi.useFakeTimers()
    const StubCanvasSurface = defineComponent({
      template: '<div class="video-surface"><canvas class="aspect-fit" data-testid="stage-canvas" /></div>',
    })
    const wrapper = mount(PlayerView, {
      props: {
        session: makeSession(),
        desiredPlaying: true,
        fullscreen: true,
        volume: 0.5,
        volumeLabel: '50%',
        rate: 1,
        playbackRateLabel: '1×',
        videoQualities: [{ value: 80, label: '1080P' }],
        audioQualities: [],
        audioQuality: 30280,
        qualityPending: false,
        activePluginCount: 0,
        playbackBuffering: false,
        playbackError: '',
        epoch: 1,
        outputGeneration: 1,
        videoWidth: 1280,
        videoHeight: 720,
        posterUrl: '',
        boostActive: false,
        videoshot: null,
        enablePlayerGestures: true,
      },
      global: {
        stubs: {
          WebVideoSurface: StubCanvasSurface,
        },
      },
      attachTo: document.body,
    })

    try {
      const stage = wrapper.get('.stage-surface')
      const canvas = wrapper.get('[data-testid="stage-canvas"]')
      mockStageRect(stage.element, 800, 450, 0, 0)

      // Simulate Chromium transferring implicit pointer capture from child <canvas> -> stageSurface:
      // setPointerCapture synchronously bubbles lostpointercapture from <canvas>!
      ;(stage.element as HTMLElement & { setPointerCapture: (id: number) => void }).setPointerCapture = (pid: number) => {
        const bubbling = new Event('lostpointercapture', { bubbles: true, cancelable: false })
        Object.defineProperty(bubbling, 'pointerId', { value: pid })
        canvas.element.dispatchEvent(bubbling)
      }
      // Also simulate synchronous lostpointercapture on stageSurface itself when releasePointerCapture runs on pointerup
      ;(stage.element as HTMLElement & { releasePointerCapture: (id: number) => void }).releasePointerCapture = (pid: number) => {
        const selfLost = new Event('lostpointercapture', { bubbles: true, cancelable: false })
        Object.defineProperty(selfLost, 'pointerId', { value: pid })
        stage.element.dispatchEvent(selfLost)
      }

      // 1. Seek gesture survives child <canvas> bubbling lostpointercapture and commits cleanly on pointerup
      dispatchPointer(canvas.element, 'pointerdown', { pointerId: 11, pointerType: 'touch', clientX: 200, clientY: 220 })
      dispatchPointer(canvas.element, 'pointermove', { pointerId: 11, pointerType: 'touch', clientX: 300, clientY: 220 })
      await nextTick()
      dispatchPointer(stage.element, 'pointermove', { pointerId: 11, pointerType: 'touch', clientX: 400, clientY: 220 })
      await nextTick()
      expect(wrapper.get('[data-testid="gesture-hud"]').attributes('data-gesture-mode')).toBe('seek')
      dispatchPointer(stage.element, 'pointerup', { pointerId: 11, pointerType: 'touch', clientX: 400, clientY: 220 })
      await nextTick()
      expect(wrapper.emitted('seek')).toEqual([[75_000]])
      // HUD stays alive for its 400ms fade even though releasePointerCapture fired lostpointercapture on stageSurface
      expect(wrapper.find('[data-testid="gesture-hud"]').exists()).toBe(true)
      await vi.advanceTimersByTimeAsync(420)
      expect(wrapper.find('[data-testid="gesture-hud"]').exists()).toBe(false)

      // 2. Brightness gesture (left half) survives child <canvas> bubbling lostpointercapture
      dispatchPointer(canvas.element, 'pointerdown', { pointerId: 12, pointerType: 'touch', clientX: 160, clientY: 120 })
      dispatchPointer(canvas.element, 'pointermove', { pointerId: 12, pointerType: 'touch', clientX: 160, clientY: 300 })
      await nextTick()
      expect(wrapper.get('[data-testid="gesture-hud"]').attributes('data-gesture-mode')).toBe('brightness')
      expect(wrapper.find('[data-testid="stage-brightness-dimmer"]').exists()).toBe(true)
      dispatchPointer(stage.element, 'pointerup', { pointerId: 12, pointerType: 'touch', clientX: 160, clientY: 300 })
      await vi.advanceTimersByTimeAsync(420)

      // 3. Volume gesture (right half) survives child <canvas> bubbling lostpointercapture
      dispatchPointer(canvas.element, 'pointerdown', { pointerId: 13, pointerType: 'touch', clientX: 640, clientY: 320 })
      dispatchPointer(canvas.element, 'pointermove', { pointerId: 13, pointerType: 'touch', clientX: 640, clientY: 180 })
      await nextTick()
      expect(wrapper.get('[data-testid="gesture-hud"]').attributes('data-gesture-mode')).toBe('volume')
      expect(wrapper.emitted('volume')?.length).toBeGreaterThan(0)
      dispatchPointer(stage.element, 'pointerup', { pointerId: 13, pointerType: 'touch', clientX: 640, clientY: 180 })
      await vi.advanceTimersByTimeAsync(420)

      // 4. Genuine lostpointercapture directly on stageSurface itself DOES cancel active seek without committing
      dispatchPointer(canvas.element, 'pointerdown', { pointerId: 14, pointerType: 'touch', clientX: 200, clientY: 220 })
      dispatchPointer(canvas.element, 'pointermove', { pointerId: 14, pointerType: 'touch', clientX: 350, clientY: 220 })
      await nextTick()
      expect(wrapper.find('[data-testid="gesture-hud"]').exists()).toBe(true)

      const selfLostEvt = new Event('lostpointercapture', { bubbles: true, cancelable: false })
      Object.defineProperty(selfLostEvt, 'pointerId', { value: 14 })
      stage.element.dispatchEvent(selfLostEvt)
      await nextTick()
      expect(wrapper.find('[data-testid="gesture-hud"]').exists()).toBe(false)
      dispatchPointer(stage.element, 'pointerup', { pointerId: 14, pointerType: 'touch', clientX: 350, clientY: 220 })
      expect(wrapper.emitted('seek')).toHaveLength(1)
    } finally {
      wrapper.unmount()
    }
  })

  it('S15-UX1-02: maps PLAYBACK_CHEESE_UNSUPPORTED to exact classroom message and keeps MockNativeTransport BV1CHEESE001 detail/resolve consistent', async () => {
    const transport = new MockNativeTransport({ jobTickMs: 1 })
    const detail = await transport.request('video.getDetail', { videoId: 'BV1CHEESE001' })
    expect(detail.bvid).toBe('BV1CHEESE001')
    await expect(
      transport.request('media.resolve', { videoId: 'BV1CHEESE001', partId: 'cheese-cid-1', quality: 80 }),
    ).rejects.toMatchObject({ code: 'PLAYBACK_CHEESE_UNSUPPORTED' })

    const cheeseErr = Object.assign(new Error('PLAYBACK_CHEESE_UNSUPPORTED: 课堂内容暂不支持站内播放'), {
      code: 'PLAYBACK_CHEESE_UNSUPPORTED',
    })
    const services = {
      player: {
        graph: async () => ({ nodes: [], edges: null }),
        attachVideo: async () => ({}),
        detachVideo: async () => ({}),
        pause: async () => ({ state: 'paused', desired: 'paused', epoch: 1, graphRevision: 1, positionMs: 0, durationMs: 0, volume: 1, rate: 1, nodes: [], edges: null, error: null }),
        open: vi.fn(async () => { throw cheeseErr }),
        play: async () => ({}),
        snapshot: async () => ({}),
        stop: async () => ({}),
        fullscreen: async (fullscreen: boolean) => ({ fullscreen }),
        volume: async () => ({}),
      },
    } as unknown as NativeServices

    const playerStore = usePlayerStore()
    playerStore.replace({
      sessionId: 'cheese-sess-1',
      videoId: 'BV1CHEESE001',
      partId: 'cheese-cid-1',
      title: 'B 站课堂课程示例',
      authorName: '哔哩哔哩课堂',
      durationMs: 1_440_000,
      positionMs: 0,
      playing: true,
      quality: 80,
      rate: 1,
    })

    let exposed: ReturnType<typeof useWebPlayerPage> | null = null
    const Host = defineComponent({
      setup() {
        exposed = useWebPlayerPage(services)
        return () => null
      },
    })
    const wrapper = mount(Host)
    try {
      await vi.waitFor(() => {
        expect(exposed!.vm.value.playbackError).toBe('B 站课堂内容暂不支持站内播放')
      })
    } finally {
      wrapper.unmount()
    }
  })

  it('S15-UX1-03: clears VIP preview HUD toast immediately when switching to a free episode within 3s', async () => {
    vi.useFakeTimers()
    const makeSnap = (isPreview: boolean) => ({
      epoch: 1,
      graphRevision: 1,
      graphState: 'ready' as const,
      state: 'playing' as const,
      desired: 'playing' as const,
      positionMs: 0,
      durationMs: 360_000,
      volume: 1,
      rate: 1,
      renderedFrames: 1,
      droppedFrames: 0,
      audioFramesSubmitted: 1,
      bufferingCount: 0,
      reconnectCount: 0,
      backend: 'webcodecs-webaudio' as const,
      nodes: [],
      edges: null,
      error: null,
      isPreview,
      selection: { videoQuality: 80, audioQuality: 30280, videoQualities: [80], audioQualities: [30280] },
    })
    let currentSnap = makeSnap(true)
    const services = {
      player: {
        graph: async () => ({ nodes: [], edges: null }),
        attachVideo: async () => ({}),
        detachVideo: async () => ({}),
        pause: async () => ({ ...currentSnap, state: 'paused', desired: 'paused' }),
        open: vi.fn(async (req: { videoId: string }) => {
          currentSnap = makeSnap(req.videoId === 'ep199612')
          return currentSnap
        }),
        play: async () => currentSnap,
        snapshot: async () => currentSnap,
        stop: async () => ({ ...currentSnap, state: 'idle', desired: 'paused', isPreview: false }),
        fullscreen: async (fullscreen: boolean) => ({ fullscreen }),
        volume: async (volume: number) => ({ ...currentSnap, volume }),
      },
    } as unknown as NativeServices

    const playerStore = usePlayerStore()
    playerStore.replace({
      sessionId: 'vip-ep-1',
      videoId: 'ep199612',
      partId: 'cid-vip',
      title: '《经典番剧》第1话 序章',
      authorName: '哔哩哔哩番剧',
      durationMs: 360_000,
      positionMs: 0,
      playing: true,
      quality: 80,
      rate: 1,
    })

    let exposed: ReturnType<typeof useWebPlayerPage> | null = null
    const Host = defineComponent({
      setup() {
        exposed = useWebPlayerPage(services)
        return () => null
      },
    })
    const wrapper = mount(Host)
    try {
      await vi.advanceTimersByTimeAsync(10)
      expect(exposed!.vm.value.isPreview).toBe(true)
      expect(exposed!.vm.value.hudToast).toBe('大会员专享，当前试看前段')

      // Switch to free episode ep999001 within 500ms (< 3000ms preview toast duration)
      await vi.advanceTimersByTimeAsync(500)
      playerStore.replace({
        sessionId: 'free-ep-2',
        videoId: 'ep999001',
        partId: 'cid-free',
        title: '《怀旧经典老番》第1话',
        authorName: '哔哩哔哩番剧',
        durationMs: 360_000,
        positionMs: 0,
        playing: true,
        quality: 80,
        rate: 1,
      })
      await nextTick()
      // Cleared immediately on session switch before 3s timer expires!
      expect(exposed!.vm.value.hudToast).toBeNull()

      await vi.advanceTimersByTimeAsync(20)
      expect(exposed!.vm.value.isPreview).toBe(false)
      expect(exposed!.vm.value.hudToast).toBeNull()
    } finally {
      wrapper.unmount()
    }
  })
})
