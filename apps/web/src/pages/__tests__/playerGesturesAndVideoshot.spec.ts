import { defineComponent, nextTick } from 'vue'
import { mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { MockNativeTransport } from '@test/MockNativeTransport'
import { mockWebPipeline } from '@test/mockWebPipeline'
import PlayerView from '@/pages/player/components/PlayerView.vue'
import { usePlayerShortcuts } from '@/pages/player/hooks/usePlayerShortcuts'
import { useWebPlayerPage } from '@/pages/player/hooks/useWebPlayerPage'
import { NativeServices } from '@/services/NativeServices'
import { usePlayerStore } from '@/stores/player'
import type { VideoShotData } from '@/types/app'

function makeSession(overrides: Partial<{ videoId: string; partId: string; durationMs: number; positionMs: number }> = {}) {
  return {
    sessionId: 'sess-1',
    videoId: overrides.videoId ?? 'video-1',
    partId: overrides.partId ?? 'video-1-part-1',
    title: '测试现场视频',
    authorName: '音乐现场',
    durationMs: overrides.durationMs ?? 240_000,
    positionMs: overrides.positionMs ?? 20_000,
    durationLabel: '4:00',
    positionLabel: '0:20',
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
    images: ['http://127.0.0.1:12345/api/media-proxy?url=sheet-0.jpg'],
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
  Object.defineProperty(evt, 'pointerType', { value: init.pointerType ?? 'mouse' })
  target.dispatchEvent(evt)
  return evt
}

function mountPlayerView(extraProps: Record<string, unknown> = {}) {
  return mount(PlayerView, {
    props: {
      session: makeSession(),
      desiredPlaying: true,
      fullscreen: false,
      volume: 1,
      volumeLabel: '100%',
      rate: 1,
      playbackRateLabel: '1×',
      qualities: [{ quality: 80, label: '1080P' }],
      audioQualities: [],
      audioQualityLabel: '默认',
      qualityPending: false,
      activePluginCount: 0,
      playbackBuffering: false,
      playbackError: '',
      epoch: 1,
      outputGeneration: 1,
      sessionKey: 'sess-1',
      videoWidth: 1280,
      videoHeight: 720,
      posterUrl: '',
      boostActive: false,
      videoshot: null,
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

describe('Sprint 11 Long-Press 2.0× Boost, ArrowRight Hold, Videoshot Scrub & Error Mapping', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
  })

  it('activates 2.0× boost after 350ms hold, suppresses post-release click/dblclick, and recovers on off-stage window pointerup (UXO #1)', async () => {
    vi.useFakeTimers()
    const wrapper = mountPlayerView()
    try {
      const stage = wrapper.get('.stage-surface')

      // Hold mouse pointer down for 350ms -> emits boost(true)
      dispatchPointer(stage.element, 'pointerdown', { pointerId: 1, pointerType: 'mouse', button: 0, clientX: 100, clientY: 100 })
      vi.advanceTimersByTime(349)
      expect(wrapper.emitted('boost')).toBeUndefined()
      vi.advanceTimersByTime(2)
      expect(wrapper.emitted('boost')).toEqual([[true]])

      // Drag off stage and release via window pointerup -> never sticks at 2.0×!
      dispatchPointer(window, 'pointerup', { pointerId: 1, pointerType: 'mouse', clientX: 900, clientY: 900 })
      expect(wrapper.emitted('boost')).toEqual([[true], [false]])

      // Immediate post-release click AND dblclick must be suppressed (never pauses or toggles fullscreen!)
      await stage.trigger('click')
      await stage.trigger('dblclick')
      expect(wrapper.emitted('toggle')).toBeUndefined()
      expect(wrapper.emitted('fullscreen')).toBeUndefined()

      // Moving >12px before 350ms cancels long-press cleanly
      vi.advanceTimersByTime(500)
      dispatchPointer(stage.element, 'pointerdown', { pointerId: 2, pointerType: 'touch', clientX: 50, clientY: 50 })
      dispatchPointer(stage.element, 'pointermove', { pointerId: 2, pointerType: 'touch', clientX: 80, clientY: 50 })
      vi.advanceTimersByTime(400)
      expect(wrapper.emitted('boost')).toHaveLength(2)

      // Multi-touch cancels pending long-press cleanly
      dispatchPointer(stage.element, 'pointerdown', { pointerId: 3, pointerType: 'touch', clientX: 50, clientY: 50 })
      dispatchPointer(stage.element, 'pointerdown', { pointerId: 4, pointerType: 'touch', clientX: 120, clientY: 50 })
      vi.advanceTimersByTime(400)
      expect(wrapper.emitted('boost')).toHaveLength(2)

      // Visual pill + .is-boosting overlay fade when boostActive prop is true
      await wrapper.setProps({ boostActive: true })
      expect(wrapper.get('.player-page').classes()).toContain('is-boosting')
      expect(wrapper.get('[data-testid="boost-pill"]').text()).toContain('2.0× 快进中')
    } finally {
      wrapper.unmount()
      vi.useRealTimers()
    }
  })

  it('keeps single-tap ArrowRight as instant +5s seek while repeat hold activates/releases 2.0× boost cleanly', () => {
    const seekBy = vi.fn()
    const setBoost = vi.fn()
    const Host = defineComponent({
      setup() {
        usePlayerShortcuts({
          active: () => true,
          seekBy,
          setBoost,
        })
        return () => null
      },
    })
    const wrapper = mount(Host, { attachTo: document.body })
    try {
      // Single tap -> instant +5s, no boost
      window.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowRight', repeat: false, cancelable: true }))
      expect(seekBy).toHaveBeenCalledWith(5000)
      expect(setBoost).not.toHaveBeenCalled()

      // Held repeat -> enters boost once without extra seeks
      window.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowRight', repeat: true, cancelable: true }))
      window.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowRight', repeat: true, cancelable: true }))
      expect(seekBy).toHaveBeenCalledTimes(1)
      expect(setBoost).toHaveBeenCalledTimes(1)
      expect(setBoost).toHaveBeenCalledWith(true)

      // Keyup restores rate
      window.dispatchEvent(new KeyboardEvent('keyup', { key: 'ArrowRight' }))
      expect(setBoost).toHaveBeenCalledWith(false)

      // Window blur also restores if held
      window.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowRight', repeat: true, cancelable: true }))
      window.dispatchEvent(new Event('blur'))
      expect(setBoost).toHaveBeenLastCalledWith(false)
    } finally {
      wrapper.unmount()
    }
  })

  it('renders lazy videoshot preview with UXO #2 partial-sheet height:auto math, zero black flash before @load, unified chapter caption, and @error text fallback', async () => {
    const wrapper = mountPlayerView({
      showVideoChapters: true,
      chapters: [
        { title: '前奏', fromMs: 0, toMs: 60_000 },
        { title: '副歌 夜曲', fromMs: 60_000, toMs: 140_000 },
      ],
    })
    try {
      // 0 requestVideoshot emits at rest!
      expect(wrapper.emitted('requestVideoshot')).toBeUndefined()
      expect(wrapper.find('[data-testid="timeline-scrub-preview"]').exists()).toBe(false)

      const timeline = wrapper.get('.timeline')
      vi.spyOn(timeline.element, 'getBoundingClientRect').mockReturnValue({
        left: 0,
        top: 0,
        right: 480,
        bottom: 24,
        width: 480,
        height: 24,
        x: 0,
        y: 0,
        toJSON: () => ({}),
      })

      // First hover triggers exactly 1 lazy requestVideoshot (100s / 240s = 200px / 480px)
      dispatchPointer(timeline.element, 'pointermove', { pointerType: 'mouse', clientX: 200, clientY: 12 })
      await nextTick()
      dispatchPointer(timeline.element, 'pointermove', { pointerType: 'mouse', clientX: 200, clientY: 12 })
      await nextTick()
      expect(wrapper.emitted('requestVideoshot')).toHaveLength(1)

      // Provide videoshot data: before sheet @load, thumb frame stays hidden (0 black flash!) while caption renders cleanly
      await wrapper.setProps({ videoshot: makeVideoshot() })
      await nextTick()
      expect(wrapper.find('[data-testid="scrub-thumb-frame"]').exists()).toBe(false)
      expect(wrapper.get('[data-testid="timeline-chapter-preview"]').text()).toBe('1:40 · 副歌 夜曲')

      // Preloader fires @load -> thumb frame appears with UXO #2 partial-sheet safe width & height:auto + pixel translate3d!
      const preloader = wrapper.get('.scrub-sheet-preload')
      await preloader.trigger('load')
      await nextTick()

      const thumbFrame = wrapper.find('[data-testid="scrub-thumb-frame"]')
      expect(thumbFrame.exists()).toBe(true)
      const sprite = wrapper.get('.scrub-thumb-sprite')
      expect(sprite.attributes('style')).toContain('width: 1000%')
      expect(sprite.attributes('style')).toContain('height: auto')
      expect(sprite.attributes('style')).toContain('translate3d(-800px, -0px, 0)')
      // Only ONE unified scrub preview exists (never 2 stacked popovers!)
      expect(wrapper.findAll('[data-testid="timeline-scrub-preview"]')).toHaveLength(1)

      // Sprite @error hides thumb frame cleanly while preserving chapter caption
      await sprite.trigger('error')
      await nextTick()
      expect(wrapper.find('[data-testid="scrub-thumb-frame"]').exists()).toBe(false)
      expect(wrapper.get('[data-testid="timeline-chapter-preview"]').text()).toBe('1:40 · 副歌 夜曲')

      // Hidden in desktopMini
      await wrapper.setProps({ desktopMini: true })
      expect(wrapper.find('[data-testid="timeline-scrub-preview"]').exists()).toBe(false)
    } finally {
      wrapper.unmount()
    }
  })

  it('silently boosts/restores exact rate, memoizes lazy videoshot, and maps specific playback errors cleanly in useWebPlayerPage', async () => {
    const pinia = createPinia()
    setActivePinia(pinia)
    const transport = new MockNativeTransport()
    const services = new NativeServices(transport, mockWebPipeline)
    const rateSpy = vi.spyOn(services.player, 'rate')
    const videoshotSpy = vi.spyOn(services.catalog, 'videoshot')

    const playerStore = usePlayerStore(pinia)
    playerStore.replace({
      sessionId: 'sess-s11',
      videoId: 'video-1',
      partId: 'video-1-part-1',
      title: '晴天 · 现场版',
      authorName: '音乐现场',
      durationMs: 240_000,
      positionMs: 10_000,
      playing: true,
      quality: 80,
    })
    playerStore.playbackIntent = true

    let api!: ReturnType<typeof useWebPlayerPage>
    const Host = defineComponent({
      setup() {
        api = useWebPlayerPage(services)
        return () => null
      },
    })
    const wrapper = mount(Host, { global: { plugins: [pinia] } })
    try {
      await vi.waitFor(() => expect(api.vm.value.qualityPending).toBe(false))

      // 0 videoshot requests at rest!
      expect(videoshotSpy).not.toHaveBeenCalled()

      // Explicit lazy request -> resolves once and serves subsequent calls from cache
      await api.actions.requestVideoshot()
      await api.actions.requestVideoshot()
      expect(videoshotSpy).toHaveBeenCalledTimes(1)
      expect(api.vm.value.videoshot?.available).toBe(true)

      // Silent 2.0× boost from 1.25× and exact restore without noisy HUD toast
      await api.actions.setPlaybackRate(1.25)
      rateSpy.mockClear()
      await api.actions.setBoostRate(true)
      expect(api.vm.value.boostActive).toBe(true)
      expect(api.vm.value.rate).toBe(2)
      expect(rateSpy).toHaveBeenCalledWith(2)

      await api.actions.setBoostRate(false)
      expect(api.vm.value.boostActive).toBe(false)
      expect(api.vm.value.rate).toBe(1.25)
      expect(rateSpy).toHaveBeenCalledWith(1.25)
      // Videoshot remains cached across rate mutations (not wiped!)
      expect(api.vm.value.videoshot?.available).toBe(true)

      // Specific playback failure messages
      const cases: Array<[string, string]> = [
        ['PLAYBACK_VIP_OR_CHARGING_REQUIRED', '该视频需大会员或充电专属观看。'],
        ['PLAYBACK_PGC_UNSUPPORTED', '番剧或影视剧集暂不支持站内直接播放。'],
        ['PLAYBACK_REGION_RESTRICTED', '该视频受地区版权限制，当前无法播放。'],
        ['PLAYBACK_VIDEO_UNAVAILABLE', '该视频已失效或已被 UP 主删除。'],
        ['MEDIA_HTTP_STATUS:403', '视频流链接已失效或节点拒绝访问，请点击重试刷新节点。'],
        ['MEDIA_HTTP_STATUS:503', '视频节点连接异常，请点击重试。'],
        ['Failed to f' + 'etch', '视频节点连接异常，请点击重试。'],
        ['UnsupportedCodec: av01', '当前设备暂不支持该视频的音视频编码格式。'],
      ]
      for (const [errCode, expected] of cases) {
        await api.actions.report(new Error(errCode))
        expect(api.vm.value.playbackError).toBe(expected)
      }
    } finally {
      wrapper.unmount()
    }
  })
})
