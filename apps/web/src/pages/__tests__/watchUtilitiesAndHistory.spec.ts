import { flushPromises, mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { defineComponent, h, nextTick } from 'vue'
import { createMemoryHistory, createRouter } from 'vue-router'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { useAppBootstrap } from '@/app/bootstrap/useAppBootstrap'
import WebVideoSurface from '@/components/media/WebVideoSurface.vue'
import MediaInfoPanel from '@/components/player/MediaInfoPanel.vue'
import CloudHistoryView from '@/pages/history/components/CloudHistoryView.vue'
import { useCloudHistoryPage } from '@/pages/history/hooks/useCloudHistoryPage'
import { useHistoryPage } from '@/pages/history/hooks/useHistoryPage'
import PlayerView from '@/pages/player/components/PlayerView.vue'
import { SHORTCUT_GROUPS, usePlayerShortcuts } from '@/pages/player/hooks/usePlayerShortcuts'
import { useWebPlayerPage } from '@/pages/player/hooks/useWebPlayerPage'
import SettingsPageView from '@/pages/settings/components/SettingsPageView.vue'
import { NativeServices } from '@/services/NativeServices'
import { SERVICES_KEY } from '@/services/context'
import { useAuthStore } from '@/stores/auth'
import { useDownloadsStore } from '@/stores/downloads'
import { useHistoryStore } from '@/stores/history'
import { usePlayerStore } from '@/stores/player'
import { useSettingsStore } from '@/stores/settings'
import { MockNativeTransport } from '@test/MockNativeTransport'
import { mockWebPipeline } from '@test/mockWebPipeline'

function createTestRouter() {
  return createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: '/', component: { template: '<div />' } },
      { path: '/login', component: { template: '<div />' } },
      { path: '/plugins', component: { template: '<div />' } },
      { path: '/downloads', component: { template: '<div />' } },
      { path: '/settings', component: { template: '<div />' } },
      { path: '/video/:videoId', component: { template: '<div />' } },
    ],
  })
}

function makePlayerMocks(overrides: Partial<Record<string, unknown>> = {}) {
  const baseSnap = {
    state: 'playing' as 'playing' | 'paused' | 'ended',
    desired: 'playing' as 'playing' | 'paused',
    epoch: 1,
    graphRevision: 0,
    positionMs: 12_000,
    durationMs: 120_000,
    volume: 1,
    rate: 1,
    nodes: [],
    edges: null,
    error: null,
    streamInfo: null as Record<string, unknown> | null,
    offline: false,
    audioOnly: false,
    ...overrides,
  }
  const snapshot = vi.fn(async () => ({ ...baseSnap }))
  const pause = vi.fn(async () => {
    baseSnap.state = 'paused'
    baseSnap.desired = 'paused'
    return { ...baseSnap }
  })
  const play = vi.fn(async () => {
    baseSnap.state = 'playing'
    baseSnap.desired = 'playing'
    return { ...baseSnap }
  })
  const captureFramePng = vi.fn(async (): Promise<Blob | null> => new Blob(['pngdata'], { type: 'image/png' }))
  const player = {
    fullscreen: vi.fn(async (fullscreen: boolean) => ({ fullscreen })),
    graph: async () => ({ nodes: [], edges: null }),
    attachVideo: async () => {},
    detachVideo: async () => {},
    open: async () => ({ ...baseSnap }),
    play,
    pause,
    snapshot,
    stop: async () => ({ ...baseSnap, state: 'idle', desired: 'paused' }),
    captureFramePng,
  }
  return { baseSnap, player, snapshot, pause, play, captureFramePng }
}

describe('Sprint 13 — Watch Power Utilities, Offline UX, 4-Tier History Grouping & Settings Switches', () => {
  beforeEach(() => {
    vi.restoreAllMocks()
  })

  afterEach(() => {
    document.body.innerHTML = ''
    vi.unstubAllGlobals()
    vi.useRealTimers()
  })

  it('throttles cloud progress heartbeat at 15s when authenticated & syncCloudHistory ON, and skips guest / switch OFF / offline', async () => {
    vi.useFakeTimers()
    vi.setSystemTime(new Date('2026-12-13T10:00:00.000Z'))
    const pinia = createPinia()
    setActivePinia(pinia)
    const authStore = useAuthStore(pinia)
    const settingsStore = useSettingsStore(pinia)
    const playerStore = usePlayerStore(pinia)

    authStore.replace('authenticated', { userId: '10001', displayName: '听众', avatarId: '' })
    settingsStore.setSwitch('syncCloudHistory', true)
    playerStore.replace({
      sessionId: 'hb-1',
      videoId: 'BV1miao00001',
      partId: '137649199',
      title: 'Live',
      authorName: 'UP',
      durationMs: 120_000,
      positionMs: 12_000,
      playing: true,
      quality: 80,
    })

    const { baseSnap, player } = makePlayerMocks({ positionMs: 12_000 })
    const reportProgress = vi.fn(async () => ({ reported: true }))
    const services = {
      player,
      history: { reportProgress, upsert: vi.fn(async () => []) },
    } as unknown as NativeServices

    let page!: ReturnType<typeof useWebPlayerPage>
    const host = mount(
      defineComponent({
        setup() {
          page = useWebPlayerPage(services)
          return () => h('div')
        },
      }),
      { global: { plugins: [pinia] } },
    )

    try {
      // Initial playback snapshot triggers 1st heartbeat
      await vi.advanceTimersByTimeAsync(20)
      expect(reportProgress).toHaveBeenCalledTimes(1)
      expect(reportProgress).toHaveBeenLastCalledWith({
        videoId: 'BV1miao00001',
        cid: 137649199,
        playedTimeSec: 12,
      })

      // Within 15s -> strictly throttled (0 extra heartbeats)
      baseSnap.positionMs = 20_000
      await vi.advanceTimersByTimeAsync(10_000)
      expect(reportProgress).toHaveBeenCalledTimes(1)

      // Past 15s -> 2nd heartbeat fires cleanly
      baseSnap.positionMs = 28_000
      await vi.advanceTimersByTimeAsync(6_000)
      expect(reportProgress).toHaveBeenCalledTimes(2)
      expect(reportProgress).toHaveBeenLastCalledWith({
        videoId: 'BV1miao00001',
        cid: 137649199,
        playedTimeSec: 28,
      })

      // Pause flushes immediately with updated position
      baseSnap.positionMs = 31_000
      await vi.advanceTimersByTimeAsync(150)
      page.actions.togglePlayback()
      await flushPromises()
      expect(reportProgress).toHaveBeenCalledTimes(3)
      expect(reportProgress).toHaveBeenLastCalledWith({
        videoId: 'BV1miao00001',
        cid: 137649199,
        playedTimeSec: 31,
      })

      // Ended reports ended: true
      baseSnap.state = 'ended'
      baseSnap.desired = 'paused'
      baseSnap.positionMs = 120_000
      await vi.advanceTimersByTimeAsync(600)
      expect(reportProgress).toHaveBeenLastCalledWith({
        videoId: 'BV1miao00001',
        cid: 137649199,
        playedTimeSec: 120,
        ended: true,
      })

      // Guest or syncCloudHistory OFF or offline -> 0 heartbeats
      reportProgress.mockClear()
      settingsStore.setSwitch('syncCloudHistory', false)
      baseSnap.state = 'playing'
      baseSnap.desired = 'playing'
      baseSnap.positionMs = 45_000
      await vi.advanceTimersByTimeAsync(20_000)
      expect(reportProgress).not.toHaveBeenCalled()

      settingsStore.setSwitch('syncCloudHistory', true)
      authStore.replace('anonymous', null)
      baseSnap.positionMs = 60_000
      await vi.advanceTimersByTimeAsync(20_000)
      expect(reportProgress).not.toHaveBeenCalled()

      authStore.replace('authenticated', { userId: '10001', displayName: '听众', avatarId: '' })
      baseSnap.offline = true
      baseSnap.positionMs = 75_000
      await vi.advanceTimersByTimeAsync(20_000)
      expect(reportProgress).not.toHaveBeenCalled()
    } finally {
      host.unmount()
    }
  })

  it('guards S screenshot shortcut against modifiers/inputs/palette and shows honest screenshot toasts (saved, canceled, unsupported, audioOnly)', async () => {
    // 1. Shortcut isolation + SHORTCUT_GROUPS registration
    expect(SHORTCUT_GROUPS.some((g) => g.items.some((item) => item.keys.includes('S')))).toBe(true)
    const onShot = vi.fn()
    let activeFlag = true
    const shortcutHost = mount(
      defineComponent({
        setup() {
          usePlayerShortcuts({
            active: () => activeFlag,
            captureScreenshot: onShot,
          })
          return () => h('div', [h('input', { type: 'text' })])
        },
      }),
      { attachTo: document.body },
    )

    window.dispatchEvent(new KeyboardEvent('keydown', { key: 's', bubbles: true, cancelable: true }))
    expect(onShot).toHaveBeenCalledTimes(1)

    // Ctrl+S / Meta+S / Alt+S ignored
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 's', ctrlKey: true, bubbles: true }))
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 's', metaKey: true, bubbles: true }))
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 's', altKey: true, bubbles: true }))
    expect(onShot).toHaveBeenCalledTimes(1)

    // Focused input ignored
    const inputEl = shortcutHost.get('input').element
    inputEl.dispatchEvent(new KeyboardEvent('keydown', { key: 's', bubbles: true }))
    expect(onShot).toHaveBeenCalledTimes(1)

    // Inactive (CommandPalette open) ignored
    activeFlag = false
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 's', bubbles: true }))
    expect(onShot).toHaveBeenCalledTimes(1)
    shortcutHost.unmount()

    // 2. Honest captureScreenshot toasts
    const pinia = createPinia()
    setActivePinia(pinia)
    const playerStore = usePlayerStore(pinia)
    playerStore.replace({
      sessionId: 'shot-1',
      videoId: 'BV1miao00001',
      partId: 'p1',
      title: 'Shot Video',
      authorName: 'UP',
      durationMs: 120_000,
      positionMs: 65_000,
      playing: false,
      quality: 80,
    })

    const { baseSnap, player, captureFramePng } = makePlayerMocks({ state: 'paused', desired: 'paused', positionMs: 65_000 })
    const saveBinaryFileNative = vi.fn()
    const services = {
      player,
      system: { saveBinaryFile: saveBinaryFileNative },
    } as unknown as NativeServices

    let page!: ReturnType<typeof useWebPlayerPage>
    const host = mount(
      defineComponent({
        setup() {
          page = useWebPlayerPage(services)
          return () => h('div')
        },
      }),
      { global: { plugins: [pinia] } },
    )
    await flushPromises()

    // A) audioOnly blocks blank PNG export with honest toast
    baseSnap.audioOnly = true
    await page.actions.togglePlayback() // refresh snapshot
    await flushPromises()
    await page.actions.captureScreenshot()
    expect(captureFramePng).not.toHaveBeenCalled()
    expect(page.vm.value.hudToast).toBe('纯音频模式暂不支持截帧')

    // B) Normal video + native saved: true -> 已保存画面截图
    baseSnap.audioOnly = false
    await page.actions.togglePlayback()
    await flushPromises()
    saveBinaryFileNative.mockResolvedValueOnce({ supported: true, saved: true, canceled: false })
    await page.actions.captureScreenshot()
    expect(captureFramePng).toHaveBeenCalledTimes(1)
    expect(saveBinaryFileNative).toHaveBeenCalledWith(
      expect.objectContaining({
        suggestedName: 'BV1miao00001_01-05.png',
        mimeType: 'image/png',
      }),
    )
    expect(page.vm.value.hudToast).toBe('已保存画面截图')

    // C) Canceled -> NO fake saved toast!
    page.actions.showHudToast('', 1)
    await new Promise((r) => setTimeout(r, 15))
    saveBinaryFileNative.mockResolvedValueOnce({ supported: true, saved: false, canceled: true })
    await page.actions.captureScreenshot()
    expect(page.vm.value.hudToast).toBeNull()

    // D) Unsupported (Android WebView without native handler) -> honest unsupported toast
    const origUA = navigator.userAgent
    Object.defineProperty(navigator, 'userAgent', {
      configurable: true,
      value: 'Mozilla/5.0 (Linux; Android 13; wv) AppleWebKit/537.36',
    })
    saveBinaryFileNative.mockResolvedValueOnce({ supported: false, saved: false })
    await page.actions.captureScreenshot()
    expect(page.vm.value.hudToast).toBe('当前浏览器不支持直接保存截图')
    Object.defineProperty(navigator, 'userAgent', { configurable: true, value: origUA })
    host.unmount()
  })

  it('isolates aspectRatio/scaleX(-1) strictly to WebVideoSurface canvas, keeps audioOnly poster visible, shows offline source in MediaInfoPanel, and starts offline downloads', async () => {
    const pinia = createPinia()
    setActivePinia(pinia)
    const services = new NativeServices(new MockNativeTransport({ jobTickMs: 1 }), mockWebPipeline)
    await useAppBootstrap(services).start()

    // 1. WebVideoSurface audioOnly keeps poster visible even after frame dimensions appear
    const attach = vi.fn()
    const detach = vi.fn()
    const surface = mount(WebVideoSurface, {
      props: {
        epoch: 1,
        posterUrl: '/cover.jpg',
        aspectRatio: '16:9',
        mirrorHorizontal: true,
        audioOnly: true,
      },
      global: { provide: { [SERVICES_KEY as symbol]: { webPipeline: { attach, detach } } } },
    })
    const canvas = surface.get('canvas')
    expect(canvas.classes()).toContain('aspect-16-9')
    expect(canvas.classes()).toContain('is-mirrored')
    expect(canvas.attributes('data-mirrored')).toBe('true')
    ;(canvas.element as HTMLCanvasElement).width = 1280
    ;(canvas.element as HTMLCanvasElement).height = 720
    await Promise.resolve()
    await nextTick()
    expect(surface.get('.video-poster').classes()).not.toContain('is-painted')
    surface.unmount()

    // 2. PlayerView mirrors ONLY WebVideoSurface canvas (NOT DanmakuOverlay or SubtitleOverlay) + Hub 画面设置 & 缓存到本地
    const playerView = mount(PlayerView, {
      props: {
        session: {
          sessionId: 'pv-1',
          videoId: 'video-1',
          partId: 'video-1-part-1',
          title: 'Demo',
          authorName: 'UP',
          durationMs: 120_000,
          positionMs: 10_000,
          durationLabel: '02:00',
          positionLabel: '00:10',
          playing: true,
          quality: 80,
          qualityLabel: '1080P',
          nextQuality: 80,
        },
        epoch: 1,
        playbackBuffering: false,
        volume: 1,
        volumeLabel: '100%',
        playbackRateLabel: '1×',
        posterUrl: '/cover.jpg',
        aspectRatio: '4:3',
        mirrorHorizontal: true,
        showDanmaku: true,
        showSubtitles: true,
        subtitleEnabled: true,
        activeSubtitleText: '测试字幕',
        videoQualities: [
          { value: 80, label: '1080P' },
          { value: 64, label: '720P' },
        ],
      },
      global: {
        plugins: [pinia],
        provide: { [SERVICES_KEY as symbol]: services },
      },
      attachTo: document.body,
    })

    // Strictly video canvas mirrored; Danmaku & Subtitle overlays NEVER flipped
    expect(playerView.get('.web-video-surface canvas').classes()).toContain('is-mirrored')
    expect(playerView.get('.web-video-surface canvas').classes()).toContain('aspect-4-3')
    expect(playerView.find('.danmaku-overlay.is-mirrored').exists()).toBe(false)
    expect(playerView.find('.subtitle-overlay.is-mirrored').exists()).toBe(false)

    // Open [ ··· ] Hub -> 画面设置 & 缓存到本地 & 截取当前画面 (sidebar is teleported to body)
    await playerView.get('button[aria-label="播放器设置"]').trigger('click')
    await nextTick()
    document.body.querySelector<HTMLButtonElement>('[data-testid="hub-display-btn"]')!.click()
    await nextTick()
    const ratioButtons = Array.from(document.body.querySelectorAll<HTMLButtonElement>('[data-testid="aspect-ratio-option"]'))
    expect(ratioButtons.map((b) => b.textContent?.trim())).toEqual(['适应', '填充', '16:9', '4:3'])
    ratioButtons[1]!.click()
    await nextTick()
    expect(playerView.emitted('aspectRatio')?.[0]).toEqual(['fill'])
    document.body.querySelector<HTMLElement>('[data-testid="mirror-horizontal-switch"]')!.click()
    await nextTick()
    expect(playerView.emitted('mirrorHorizontal')?.[0]).toEqual([false])

    // Hub -> 缓存到本地 -> 仅缓存音频
    document.body.querySelector<HTMLButtonElement>('button[aria-label="返回设置列表"]')!.click()
    await nextTick()
    document.body.querySelector<HTMLButtonElement>('[data-testid="hub-download-btn"]')!.click()
    await nextTick()
    document.body.querySelector<HTMLButtonElement>('[data-testid="download-audio-btn"]')!.click()
    await nextTick()
    expect(playerView.emitted('startDownload')?.[0]).toEqual(['audio', undefined])
    playerView.unmount()

    // 3. MediaInfoPanel shows 本地离线缓存 when streamInfo.offline === true
    const infoPanel = mount(MediaInfoPanel, {
      props: {
        streamInfo: {
          videoQuality: 80,
          videoCodec: 'avc1',
          videoCodecLabel: 'H.264',
          videoWidth: 1920,
          videoHeight: 1080,
          fps: 60,
          videoBitrateKbps: 3000,
          audioQuality: 30280,
          audioCodec: 'mp4a',
          audioCodecLabel: 'AAC',
          audioBitrateKbps: 192,
          offline: true,
        },
      },
    })
    expect(infoPanel.get('[data-testid="media-info-source"]').text()).toBe('本地离线缓存')
    infoPanel.unmount()

    // 4. useWebPlayerPage.actions.startOfflineDownload syncs downloadsStore & shows toast
    const playerStore = usePlayerStore(pinia)
    const downloadsStore = useDownloadsStore(pinia)
    playerStore.replace({
      sessionId: 'dl-1',
      videoId: 'video-1',
      partId: 'video-1-part-1',
      title: 'Offline Song',
      authorName: 'UP',
      durationMs: 120_000,
      positionMs: 0,
      playing: false,
      quality: 80,
    })
    const startSpy = vi.spyOn(services.downloads, 'start')
    let wp!: ReturnType<typeof useWebPlayerPage>
    const wpHost = mount(
      defineComponent({
        setup() {
          wp = useWebPlayerPage(services)
          return () => h('div')
        },
      }),
      { global: { plugins: [pinia] } },
    )
    await flushPromises()
    await wp.actions.startOfflineDownload('video', 80)
    expect(startSpy).toHaveBeenCalledWith(expect.objectContaining({ videoId: 'video-1', mode: 'video', quality: 80 }))
    expect(downloadsStore.items.some((item) => item.videoId === 'video-1')).toBe(true)
    expect(wp.vm.value.hudToast).toBe('已加入离线缓存队列')
    wpHost.unmount()
  })

  it('groups Local and Cloud History into 4 tiers (今天/昨天/本周/更早), filters Cloud History by keyword, and emits Sprint 13 Settings switches', async () => {
    const pinia = createPinia()
    setActivePinia(pinia)
    const services = new NativeServices(new MockNativeTransport({ jobTickMs: 1 }), mockWebPipeline)
    await useAppBootstrap(services).start()
    const router = createTestRouter()
    await router.push('/settings')
    await router.isReady()

    const nowMs = Date.now()
    const DAY = 86_400_000
    const historyStore = useHistoryStore(pinia)
    historyStore.setWatchHistory([
      { videoId: 'v-today', partId: 'p1', title: '今日现场', authorName: 'A', authorId: null, coverId: '', durationMs: 60_000, positionMs: 10_000, watchedAt: Math.floor((nowMs - 60_000) / 1000) },
      { videoId: 'v-yest', partId: 'p1', title: '昨日练习', authorName: 'B', authorId: null, coverId: '', durationMs: 60_000, positionMs: 10_000, watchedAt: Math.floor((nowMs - DAY - 60_000) / 1000) },
      { videoId: 'v-week', partId: 'p1', title: '本周精选', authorName: 'C', authorId: null, coverId: '', durationMs: 60_000, positionMs: 10_000, watchedAt: Math.floor((nowMs - 3 * DAY) / 1000) },
      { videoId: 'v-early', partId: 'p1', title: '更早经典', authorName: 'D', authorId: null, coverId: '', durationMs: 60_000, positionMs: 10_000, watchedAt: Math.floor((nowMs - 14 * DAY) / 1000) },
    ])

    const localHistory = useHistoryPage(services, vi.fn())
    expect(localHistory.vm.value.groups.map((g) => g.label)).toEqual(['今天', '昨天', '本周', '更早'])

    // Cloud History 4-tier grouping + keyword filter
    useAuthStore(pinia).replace('authenticated', { userId: '10001', displayName: '听众', avatarId: '' })
    historyStore.completeCloudHistory(
      {
        items: [
          { videoId: 'c1', aid: 1, partId: 'p1', title: '云端今日吉他', authorName: 'UP1', authorId: '1', coverId: '', durationMs: 60_000, positionMs: 10_000, progressPercent: 20, finished: false, watchedAt: Math.floor((nowMs - 60_000) / 1000) },
          { videoId: 'c2', aid: 2, partId: 'p1', title: '云端昨日钢琴', authorName: 'UP2', authorId: '2', coverId: '', durationMs: 60_000, positionMs: 10_000, progressPercent: 20, finished: false, watchedAt: Math.floor((nowMs - DAY - 60_000) / 1000) },
          { videoId: 'c3', aid: 3, partId: 'p1', title: '云端本周现场', authorName: 'UP3', authorId: '3', coverId: '', durationMs: 60_000, positionMs: 10_000, progressPercent: 20, finished: false, watchedAt: Math.floor((nowMs - 4 * DAY) / 1000) },
          { videoId: 'c4', aid: 4, partId: 'p1', title: '云端更早回顾', authorName: 'UP4', authorId: '4', coverId: '', durationMs: 60_000, positionMs: 10_000, progressPercent: 20, finished: false, watchedAt: Math.floor((nowMs - 20 * DAY) / 1000) },
        ],
        max: 0,
        viewAt: 0,
        hasMore: false,
      },
      false,
    )
    const cloudHistory = useCloudHistoryPage(services, vi.fn())
    expect(cloudHistory.vm.value.groups.map((g) => g.label)).toEqual(['今天', '昨天', '本周', '更早'])

    // CUT-03: Cloud History is cursor-paginated and MUST NOT render fake client-side keyword filtering
    const cloudView = mount(CloudHistoryView, {
      props: {
        model: cloudHistory.vm.value,
        refreshHandler: vi.fn(),
        loadMoreHandler: vi.fn(),
      },
      global: { plugins: [pinia, router], provide: { [SERVICES_KEY as symbol]: services } },
    })
    expect(cloudView.find('[data-testid="cloud-history-search"]').exists()).toBe(false)
    expect(cloudView.find('[data-testid="cloud-history-filter-empty"]').exists()).toBe(false)
    cloudView.unmount()

    // Settings nav accordion + syncCloudHistory switches (REF-02)
    const settingsView = mount(SettingsPageView, {
      props: {
        userName: '听众',
        loggedIn: true,
        message: '',
        mediaStorage: { label: '播放缓存', sizeLabel: '1 MB', widthStyle: '10%' },
        totalStorageLabel: '1 MB',
        showRankingNav: false,
        showLiveNav: false,
        showDownloadsNav: false,
        syncCloudHistory: true,
      },
      global: { plugins: [pinia, router], provide: { [SERVICES_KEY as symbol]: services } },
      attachTo: document.body,
    })
    await settingsView.get('m-switch[aria-label="显示排行榜入口"]').trigger('click')
    await settingsView.get('m-switch[aria-label="显示直播入口"]').trigger('click')
    await settingsView.get('m-switch[aria-label="显示离线缓存入口"]').trigger('click')
    await settingsView.get('m-switch[aria-label="同步 B 站云端播放进度"]').trigger('click')
    expect(settingsView.emitted('featureSwitch')).toEqual([
      ['showRankingNav', true],
      ['showLiveNav', true],
      ['showDownloadsNav', true],
      ['syncCloudHistory', false],
    ])
    settingsView.unmount()
  })
})
