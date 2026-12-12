import { mockWebPipeline } from '@test/mockWebPipeline'
import { MockNativeTransport } from '@test/MockNativeTransport'
import { mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { defineComponent, h } from 'vue'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { useAppBootstrap } from '@/app/bootstrap/useAppBootstrap'
import PracticeStudioPanel from '@/components/player/PracticeStudioPanel.vue'
import { useHomePage } from '@/pages/home/hooks/useHomePage'
import PlayerView from '@/pages/player/components/PlayerView.vue'
import { useWebPlayerPage } from '@/pages/player/hooks/useWebPlayerPage'
import type { PlayerSessionView } from '@/pages/player/types'
import SpacePageView from '@/pages/space/components/SpacePageView.vue'
import { useSpacePage } from '@/pages/space/hooks/useSpacePage'
import { NativeServices } from '@/services/NativeServices'
import { useAppStore } from '@/stores/app'
import { usePlayerStore } from '@/stores/player'
import { useQueueStore } from '@/stores/queue'
import { useSettingsStore } from '@/stores/settings'
import type { AppEvent } from '@/types/app'

const baseSession: PlayerSessionView = {
  sessionId: 'sprint5-session',
  videoId: 'video-1',
  partId: 'part-1',
  title: '晴天 · 不插电现场',
  authorName: '音乐现场',
  durationMs: 180_000,
  positionMs: 30_000,
  playing: true,
  quality: 80,
  positionLabel: '0:30',
  durationLabel: '3:00',
  qualityLabel: '1080P',
  nextQuality: 64,
}

const basePlayerProps = {
  session: baseSession,
  epoch: 1,
  desiredPlaying: true,
  playbackBuffering: false,
  volume: 1,
  volumeLabel: '100%',
  playbackRateLabel: '1×',
}

beforeEach(() => {
  setActivePinia(createPinia())
})

afterEach(() => {
  vi.useRealTimers()
  vi.restoreAllMocks()
  document.body.replaceChildren()
})

describe('Sprint 5 Dev 3: Plugin-Agnostic Practice Studio, Desktop PiP, Media Keys & Page Polish', () => {
  it('renders plugin-agnostic PracticeStudioPanel tabs (plugins|loop|lyrics|sleep) and hides lyrics when showSubtitles is false (Law 1 & Law 5)', async () => {
    const view = mount(PracticeStudioPanel, {
      props: {
        modelValue: 'plugins',
        showSubtitles: false,
        activePluginCount: 1,
        loopA: 10_000,
        loopB: 25_000,
        loopCount: 2,
        positionMs: 15_000,
        durationMs: 180_000,
        rate: 1,
        sleepMode: 'countdown',
        sleepPreset: 15,
        sleepFormattedRemaining: '14:50',
      },
      slots: {
        plugins: '<div data-testid="dynamic-plugin-list">人声分离 · 均衡器与声场</div>',
      },
    })

    // Strictly plugin-agnostic: NO hardcoded EQ tab, hides 歌词 when showSubtitles === false
    const tabsOff = view.findAll('[role="tab"]').map((el) => el.text())
    expect(tabsOff).toEqual(['插件', '循环', '定时'])
    expect(view.text()).toContain('人声分离 · 均衡器与声场')
    expect(view.find('[data-studio-tab="plugins"] .tab-dot').exists()).toBe(true)
    expect(view.find('[data-studio-tab="loop"] .tab-dot').exists()).toBe(true)
    expect(view.find('[data-studio-tab="sleep"] .tab-dot').exists()).toBe(true)

    // Turning showSubtitles ON dynamically reveals 歌词 as the 4th symmetrical 2-char tab
    await view.setProps({ showSubtitles: true, subtitleEnabled: true, subtitleActiveTrackId: 'zh' })
    const tabsOn = view.findAll('[role="tab"]').map((el) => el.text())
    expect(tabsOn).toEqual(['插件', '循环', '歌词', '定时'])
    await view.get('[data-studio-tab="lyrics"]').trigger('click')
    expect(view.emitted('update:modelValue')?.[0]).toEqual(['lyrics'])

    // Turning showSubtitles back OFF while on lyrics falls back cleanly to plugins
    await view.setProps({ modelValue: 'lyrics', showSubtitles: false })
    expect(view.emitted('update:modelValue')?.slice(-1)[0]).toEqual(['plugins'])

    view.unmount()
  })

  it('keeps A/B/X/ArrowLeft/ArrowRight shortcuts unblocked inside .plugin-panel (UXO #6), enables fullscreen Split-View, and renders dark-anchored A-B capsule (UXO #7)', async () => {
    const view = mount(PlayerView, {
      props: {
        ...basePlayerProps,
        fullscreen: true,
        showSubtitles: true,
        loopA: 10_000,
        loopB: 25_000,
        loopCount: 3,
      },
      global: { stubs: { WebVideoSurface: true } },
      slots: {
        plugins: '<button type="button" data-testid="plugin-focus-target">人声分离</button>',
      },
      attachTo: document.body,
    })

    // Dark-anchored stage A-B capsule renders with clear button & opens PracticeStudioPanel on 'loop'
    const abPill = view.get('.ab-stage-pill')
    expect(abPill.classes()).toContain('is-fullscreen-pill')
    expect(abPill.text()).toContain('A-B')
    expect(abPill.text()).toContain('×3')
    await view.get('[aria-label="管理区间循环"]').trigger('click')
    expect(view.get('[role="dialog"]').attributes('aria-label')).toBe('唱练与工具')
    expect(view.classes()).toContain('has-split-panel')
    expect(view.emitted('updateStudioTab')?.slice(-1)[0]).toEqual(['loop'])

    // UXO Amendment #6: dispatch A/B/X/ArrowLeft/ArrowRight directly INSIDE aside.plugin-panel
    const insideButton = view.get('aside.plugin-panel button')
    await insideButton.trigger('keydown', { key: 'a' })
    await insideButton.trigger('keydown', { key: 'b' })
    await insideButton.trigger('keydown', { key: 'x' })
    await insideButton.trigger('keydown', { key: 'ArrowLeft' })
    await insideButton.trigger('keydown', { key: 'ArrowRight' })

    expect(view.emitted('setLoopA')).toHaveLength(1)
    expect(view.emitted('setLoopB')).toHaveLength(1)
    expect(view.emitted('clearLoop')).toHaveLength(1)
    expect(view.emitted('seek')).toEqual([[25_000], [35_000]])

    // Escape inside aside.plugin-panel closes drawer and restores focus cleanly
    await insideButton.trigger('keydown', { key: 'Escape' })
    expect(view.find('aside.plugin-panel').exists()).toBe(false)

    // Clearing via stage A-B capsule × button emits clearLoop directly
    await view.get('[aria-label="清除 A-B 循环"]').trigger('click')
    expect(view.emitted('clearLoop')).toHaveLength(2)

    // When loopA === null, A-B stage capsule is completely absent (Law 4: 0 chrome at rest)
    await view.setProps({ loopA: null, loopB: null })
    expect(view.find('.ab-stage-pill').exists()).toBe(false)

    view.unmount()
  })

  it('renders Desktop-only PiP trigger, handles Ctrl+Shift+M & Escape exit, and clamps PiP SubtitleOverlay to single line (UXO #5)', async () => {
    // Non-desktop platforms render ZERO PiP trigger
    const webView = mount(PlayerView, {
      props: { ...basePlayerProps, embedded: true, desktopMiniSupported: false },
      global: { stubs: { WebVideoSurface: true } },
    })
    expect(webView.find('[aria-label="小窗置顶"]').exists()).toBe(false)
    webView.unmount()

    // Desktop renders subtle PiP trigger & responds to Ctrl+Shift+M
    const desktopView = mount(PlayerView, {
      props: {
        ...basePlayerProps,
        embedded: true,
        desktopMiniSupported: true,
        desktopMini: false,
        canNext: true,
        showSubtitles: true,
        subtitleEnabled: true,
        activeSubtitleText: '童年的荡秋千随记忆一直晃到现在这是一段很长的测试歌词',
      },
      global: { stubs: { WebVideoSurface: true } },
      attachTo: document.body,
    })
    expect(desktopView.find('[aria-label="小窗置顶"]').exists()).toBe(true)

    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'M', ctrlKey: true, shiftKey: true, bubbles: true, cancelable: true }))
    expect(desktopView.emitted('toggleMiniMode')).toHaveLength(1)

    // Enter Desktop PiP mode
    await desktopView.setProps({ desktopMini: true })
    expect(desktopView.classes()).toContain('is-desktop-mini')
    expect(desktopView.find('.pip-top').exists()).toBe(true)
    expect(desktopView.find('.pip-controls').exists()).toBe(true)
    expect(desktopView.find('.overlay-top').exists()).toBe(false)
    expect(desktopView.find('.overlay-controls').exists()).toBe(false)
    expect(desktopView.find('[aria-label="还原主窗口"]').exists()).toBe(true)
    expect(desktopView.find('.subtitle-overlay.is-compact').exists()).toBe(true)

    // Escape exits PiP cleanly
    await desktopView.trigger('keydown', { key: 'Escape' })
    expect(desktopView.emitted('toggleMiniMode')).toHaveLength(2)

    // Clicking 还原主窗口 also exits PiP
    await desktopView.get('[aria-label="还原主窗口"]').trigger('click')
    expect(desktopView.emitted('toggleMiniMode')).toHaveLength(3)

    desktopView.unmount()
  })

  it('bridges desktop.mediaKey IPC + navigator.mediaSession with 250ms deduplication, setMediaKeysActive lifecycle, and toggleMiniMode', async () => {
    vi.useFakeTimers()
    const appStore = useAppStore()
    const playerStore = usePlayerStore()
    const queueStore = useQueueStore()

    appStore.replace('desktop', '1')
    playerStore.replace({
      sessionId: 'mk-1',
      videoId: 'v1',
      partId: 'p1',
      title: '晴天',
      authorName: '周杰伦',
      durationMs: 120_000,
      positionMs: 15_000,
      playing: true,
      quality: 80,
    })
    queueStore.setQueue(
      [
        { videoId: 'v1', partId: 'p1', title: '晴天', authorName: '周杰伦', durationMs: 120_000 },
        { videoId: 'v2', partId: 'p2', title: '夜曲', authorName: '周杰伦', durationMs: 140_000 },
      ],
      0,
    )

    // Mock navigator.mediaSession & MediaMetadata cleanly in jsdom
    const handlers = new Map<string, ((details?: Record<string, unknown>) => void) | null>()
    const mediaSessionMock = {
      metadata: null as Record<string, unknown> | null,
      playbackState: 'none',
      setPositionState: vi.fn(),
      setActionHandler: vi.fn((action: string, handler: ((details?: Record<string, unknown>) => void) | null) => {
        handlers.set(action, handler)
      }),
    }
    const origMediaSession = Object.getOwnPropertyDescriptor(navigator, 'mediaSession')
    const origMediaMetadata = globalThis.MediaMetadata
    Object.defineProperty(navigator, 'mediaSession', { value: mediaSessionMock, configurable: true })
    globalThis.MediaMetadata = class MockMediaMetadata {
      title: string
      artist: string
      album: string
      artwork: Array<{ src: string }>
      constructor(init: { title?: string; artist?: string; album?: string; artwork?: Array<{ src: string }> } = {}) {
        this.title = init.title ?? ''
        this.artist = init.artist ?? ''
        this.album = init.album ?? ''
        this.artwork = init.artwork ?? []
      }
    } as unknown as typeof MediaMetadata

    let snap = {
      state: 'playing',
      desired: 'playing',
      epoch: 1,
      graphRevision: 0,
      positionMs: 15_000,
      durationMs: 120_000,
      volume: 1,
      rate: 1,
      nodes: [],
      edges: null,
      error: null,
    }
    const listeners = new Set<(event: AppEvent & { payload?: unknown }) => void>()
    const playerApi = {
      fullscreen: vi.fn(async (fullscreen: boolean) => ({ fullscreen })),
      graph: async () => ({ nodes: [], edges: null }),
      attachVideo: async () => {},
      detachVideo: async () => {},
      pause: vi.fn(async () => (snap = { ...snap, state: 'paused', desired: 'paused' })),
      open: async () => (snap = { ...snap, state: 'paused', desired: 'paused' }),
      play: vi.fn(async () => (snap = { ...snap, state: 'playing', desired: 'playing' })),
      seek: vi.fn(async (positionMs: number) => (snap = { ...snap, positionMs })),
      snapshot: vi.fn(async () => snap),
      stop: vi.fn(async () => (snap = { ...snap, state: 'idle', desired: 'paused' })),
    }
    const windowApi = {
      setMiniMode: vi.fn(async (enabled: boolean) => ({ enabled, supported: true })),
      setMediaKeysActive: vi.fn(async (active: boolean) => ({ active })),
    }
    const eventsApi = {
      subscribe: vi.fn((fn: (event: AppEvent & { payload?: unknown }) => void) => {
        listeners.add(fn)
        return () => listeners.delete(fn)
      }),
    }
    const onNavigateVideo = vi.fn()

    let page!: ReturnType<typeof useWebPlayerPage>
    const view = mount(defineComponent({
      setup() {
        page = useWebPlayerPage(
          { player: playerApi, window: windowApi, events: eventsApi } as unknown as NativeServices,
          { posterUrl: () => 'https://example.com/cover.jpg', onNavigateVideo },
        )
        return () => h('div')
      },
    }))

    try {
      await vi.advanceTimersByTimeAsync(10)
      expect(windowApi.setMediaKeysActive).toHaveBeenCalledWith(true)
      expect(mediaSessionMock.metadata).toMatchObject({
        title: '晴天',
        artist: '周杰伦',
        album: 'MiaoMusic',
        artwork: [{ src: 'https://example.com/cover.jpg' }],
      })
      expect(handlers.get('play')).toBeTypeOf('function')
      expect(handlers.get('pause')).toBeTypeOf('function')
      expect(handlers.get('nexttrack')).toBeTypeOf('function')
      expect(handlers.get('previoustrack')).toBeTypeOf('function')
      expect(handlers.get('seekto')).toBeTypeOf('function')

      // Desktop mediaKey 'toggle' pauses playback
      playerApi.pause.mockClear()
      for (const fn of listeners) {
        fn({ topic: 'desktop.mediaKey', payload: { command: 'toggle' }, sequence: '1' })
      }
      await vi.advanceTimersByTimeAsync(5)
      expect(playerApi.pause).toHaveBeenCalledTimes(1)

      // Immediate duplicate via navigator.mediaSession within 250ms is deduplicated!
      playerApi.play.mockClear()
      handlers.get('play')?.()
      await vi.advanceTimersByTimeAsync(5)
      expect(playerApi.play).not.toHaveBeenCalled()

      // After >250ms, play command executes cleanly
      await vi.advanceTimersByTimeAsync(260)
      handlers.get('play')?.()
      await vi.advanceTimersByTimeAsync(5)
      expect(playerApi.play).toHaveBeenCalledTimes(1)

      // desktop.mediaKey 'next' advances to v2
      for (const fn of listeners) {
        fn({ topic: 'desktop.mediaKey', payload: { command: 'next' }, sequence: '2' })
      }
      expect(onNavigateVideo).toHaveBeenCalledWith('v2', { partId: 'p2', keepFullscreen: false })

      // toggleMiniMode toggles desktopMiniMode via services.window.setMiniMode
      await page.actions.toggleMiniMode()
      expect(windowApi.setMiniMode).toHaveBeenCalledWith(true)
      expect(playerStore.desktopMiniMode).toBe(true)

      await page.actions.toggleMiniMode()
      expect(windowApi.setMiniMode).toHaveBeenCalledWith(false)
      expect(playerStore.desktopMiniMode).toBe(false)
    } finally {
      view.unmount()
      expect(windowApi.setMediaKeysActive).toHaveBeenLastCalledWith(false)
      expect(listeners.size).toBe(0)
      if (origMediaSession) Object.defineProperty(navigator, 'mediaSession', origMediaSession)
      else Reflect.deleteProperty(navigator, 'mediaSession')
      globalThis.MediaMetadata = origMediaMetadata
    }
  })

  it('persists lastFeedCategory on HomePage when categories are enabled while keeping default pure rcmd, and de-duplicates UP author on SpacePage', async () => {
    const services = new NativeServices(new MockNativeTransport({ jobTickMs: 1 }), mockWebPipeline)
    await useAppBootstrap(services).start()
    const settingsStore = useSettingsStore()
    const updateSpy = vi.spyOn(services.settings, 'update')

    // Pre-seed saved lastFeedCategory='music', but showHomeCategories defaults to false -> stays 'rcmd'
    settingsStore.patch({ lastFeedCategory: 'music', showHomeCategories: false })
    const homeDefault = useHomePage(services, vi.fn())
    await homeDefault.actions.ensureLoaded()
    expect(homeDefault.vm.value.activeCategory).toBe('rcmd')

    // Enable showHomeCategories -> restores saved lastFeedCategory ('music') immediately
    settingsStore.setSwitch('showHomeCategories', true)
    const homeWithCats = useHomePage(services, vi.fn())
    expect(homeWithCats.vm.value.activeCategory).toBe('music')

    // Switching category persists via services.settings.update (persisted via SQLite settings)
    await homeWithCats.actions.selectCategory('live')
    expect(homeWithCats.vm.value.activeCategory).toBe('live')
    expect(settingsStore.settings.lastFeedCategory).toBe('live')
    expect(updateSpy).toHaveBeenCalledWith({ lastFeedCategory: 'live' })

    // SpacePage formats pubdateLabel and hides repeated UP author name on VideoTile
    const spacePage = useSpacePage(services, '10001', vi.fn())
    await spacePage.actions.load()
    expect(spacePage.vm.value.videos.length).toBeGreaterThan(0)
    const first = spacePage.vm.value.videos[0]!
    expect(first.pubdateLabel).toMatch(/^\d{4}-\d{2}-\d{2}$/)

    const spaceView = mount(SpacePageView, {
      props: {
        model: spacePage.vm.value,
        loadMoreTrigger: () => undefined,
      },
    })
    const card = spaceView.get('[data-testid="video-card"]')
    expect(card.find('.author-link').exists()).toBe(false)
    expect(card.find('.author-name').exists()).toBe(false)
    expect(card.get('.meta-row').text()).toContain(first.pubdateLabel!)
    spaceView.unmount()
  })
})
