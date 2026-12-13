import { mockWebPipeline } from '@test/mockWebPipeline'
import { MockNativeTransport } from '@test/MockNativeTransport'
import { flushPromises, mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { defineComponent, h, nextTick } from 'vue'
import { createMemoryHistory, createRouter } from 'vue-router'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { useAppBootstrap } from '@/app/bootstrap/useAppBootstrap'
import SubtitleLyricsPanel from '@/components/subtitles/SubtitleLyricsPanel.vue'
import WatchQueuePanel from '@/components/video/WatchQueuePanel.vue'
import PlayerView from '@/pages/player/components/PlayerView.vue'
import { useWebPlayerPage } from '@/pages/player/hooks/useWebPlayerPage'
import type { PlayerSessionView } from '@/pages/player/types'
import { NativeServices } from '@/services/NativeServices'
import { SERVICES_KEY } from '@/services/context'
import { usePlayerStore } from '@/stores/player'
import { useSettingsStore } from '@/stores/settings'
import {
  LOCAL_LYRICS_SECONDARY_TRACK_ID,
  LOCAL_LYRICS_TRACK_ID,
  useSubtitlesStore,
} from '@/stores/subtitles'
import type { VideoChapter } from '@/types/subtitles'

const CHAPTERS: VideoChapter[] = [
  { title: '序幕 Intro', fromMs: 0, toMs: 60_000 },
  { title: '副歌 夜曲', fromMs: 60_000, toMs: 150_000 },
  { title: '尾声 Outro', fromMs: 150_000, toMs: 240_000 },
]

const baseSession: PlayerSessionView = {
  sessionId: 's-ch',
  videoId: 'BV1ch001',
  partId: 'p-ch-1',
  title: '现场演唱会',
  authorName: '音乐现场',
  durationMs: 240_000,
  positionMs: 75_000,
  playing: true,
  quality: 80,
  positionLabel: '1:15',
  durationLabel: '4:00',
  qualityLabel: '1080P',
  nextQuality: 64,
}

function makePlayerMock(initialSnap?: Record<string, unknown>) {
  let snap: Record<string, unknown> = {
    state: 'playing',
    desired: 'playing',
    epoch: 1,
    graphRevision: 0,
    positionMs: 75_000,
    durationMs: 240_000,
    volume: 1,
    rate: 1,
    reconnectCount: 0,
    nodes: [{ pluginId: 'org.miaobb.equalizer', nodeId: 'eq', parameters: { bass: 2 }, configuration: { preset: 'warm' } }],
    edges: null,
    error: null,
    ...initialSnap,
  }
  return {
    getSnap: () => snap,
    setSnap: (next: Record<string, unknown>) => {
      snap = { ...snap, ...next }
    },
    player: {
      fullscreen: vi.fn(async (fullscreen: boolean) => ({ fullscreen })),
      graph: async () => ({ nodes: snap.nodes, edges: null }),
      attachVideo: async () => {},
      detachVideo: async () => {},
      pause: async () => ({ ...snap, state: 'paused', desired: 'paused' }),
      open: async () => ({ ...snap, state: 'paused', desired: 'paused' }),
      play: vi.fn(async () => snap),
      seek: vi.fn(async (ms: number) => ({ ...snap, positionMs: ms })),
      snapshot: vi.fn(async () => snap),
      stop: async () => ({ ...snap, state: 'idle', desired: 'paused' }),
      setVolume: async (v: number) => ({ ...snap, volume: v }),
      setNodes: vi.fn(async (nodes: unknown[]) => ({ ...snap, nodes })),
    },
  }
}

describe('Sprint 9 — Video Chapters (UXO #3), External .lrc/.srt (UXO #2) & CDN Reconnect Toast (UXO #5)', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
  })

  afterEach(() => {
    vi.useRealTimers()
    vi.restoreAllMocks()
    document.body.innerHTML = ''
  })

  it('enforces Law 5 zero-RPC chapter gating, shared player/wbi/v2 hydration, chapter loop toggle, CDN reconnect toast, and getActiveNodes', async () => {
    vi.useFakeTimers()
    const pinia = createPinia()
    setActivePinia(pinia)
    const settingsStore = useSettingsStore(pinia)
    const playerStore = usePlayerStore(pinia)

    playerStore.replace({
      sessionId: 's-ch',
      videoId: 'BV1ch001',
      partId: 'p-ch-1',
      title: '现场演唱会',
      authorName: '音乐现场',
      durationMs: 240_000,
      positionMs: 75_000,
      playing: true,
      quality: 80,
    })

    const mock = makePlayerMock()
    const chaptersSpy = vi.fn().mockResolvedValue({ cid: 1001, chapters: CHAPTERS })
    const listSubSpy = vi.fn().mockResolvedValue({
      cid: 1001,
      needLogin: false,
      tracks: [
        { id: 'tr-zh', lan: 'zh-CN', lanDoc: '中文', isAi: false, subtitleUrl: 'https://mock/zh.json' },
      ],
      chapters: CHAPTERS,
    })
    const loadSubSpy = vi.fn().mockResolvedValue({ url: 'https://mock/zh.json', cues: [] })
    const getLocalSpy = vi.fn().mockResolvedValue(null)

    const services = {
      player: mock.player,
      catalog: { chapters: chaptersSpy },
      subtitles: { list: listSubSpy, load: loadSubSpy, getLocal: getLocalSpy },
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
      await vi.advanceTimersByTimeAsync(1)
      // Default: showVideoChapters === false & showSubtitles === false -> 0 RPCs
      expect(settingsStore.showVideoChapters).toBe(false)
      expect(chaptersSpy).not.toHaveBeenCalled()
      expect(listSubSpy).not.toHaveBeenCalled()
      expect(getLocalSpy).not.toHaveBeenCalled()
      expect(page.vm.value.chapters).toEqual([])

      // Enable showVideoChapters ONLY -> calls catalog.chapters once (0 subtitle calls)
      settingsStore.setSwitch('showVideoChapters', true)
      await nextTick()
      await vi.advanceTimersByTimeAsync(1)
      expect(chaptersSpy).toHaveBeenCalledTimes(1)
      expect(listSubSpy).not.toHaveBeenCalled()
      expect(page.vm.value.chapters).toHaveLength(3)

      // Toggle showVideoChapters OFF -> clears chapters immediately (0 DOM)
      settingsStore.setSwitch('showVideoChapters', false)
      await nextTick()
      expect(page.vm.value.chapters).toEqual([])

      // Enable BOTH showVideoChapters and showSubtitles -> shared subtitles.list hydrates chapters with 0 extra catalog.chapters call!
      chaptersSpy.mockClear()
      settingsStore.setSwitch('showSubtitles', true)
      settingsStore.setSwitch('showVideoChapters', true)
      await nextTick()
      await vi.advanceTimersByTimeAsync(1)
      expect(listSubSpy).toHaveBeenCalledTimes(1)
      expect(getLocalSpy).toHaveBeenCalledTimes(1)
      expect(page.vm.value.chapters).toHaveLength(3)

      // toggleChapterLoop sets [60_000, 150_000] with chapter-specific toast on 1st call and clears on 2nd call
      page.actions.toggleChapterLoop(CHAPTERS[1]!)
      expect(page.vm.value.loopA).toBe(60_000)
      expect(page.vm.value.loopB).toBe(150_000)
      expect(page.vm.value.hudToast).toBe('已循环此章节（副歌 夜曲）')
      page.actions.toggleChapterLoop(CHAPTERS[1]!)
      expect(page.vm.value.loopA).toBeNull()
      expect(page.vm.value.loopB).toBeNull()

      // UXO #5: CDN reconnectCount increment surfaces calm 1.6s HUD toast with 0 error flash
      mock.setSnap({ reconnectCount: 1 })
      await vi.advanceTimersByTimeAsync(100)
      expect(page.vm.value.hudToast).toBe('已重新连接媒体流')
      expect(page.vm.value.playbackError).toBe('')
      await vi.advanceTimersByTimeAsync(1_600)
      expect(page.vm.value.hudToast).toBeNull()

      // UXO #5 + Architect Minor: getActiveNodes returns cloned active chain including configuration
      expect(page.actions.getActiveNodes()).toEqual([
        { pluginId: 'org.miaobb.equalizer', nodeId: 'eq', parameters: { bass: 2 }, configuration: { preset: 'warm' } },
      ])

      // Architect Blocker #3: switching from chaptered Video A to Video B (both switches ON, Video B fails/no chapters) leaves 0 stale chapters
      listSubSpy.mockRejectedValueOnce(new Error('NETWORK_ERR'))
      playerStore.replace({
        sessionId: 's-ch-2',
        videoId: 'BV1ch002',
        partId: 'p-ch-2',
        title: '无章节视频 B',
        authorName: '音乐现场',
        durationMs: 180_000,
        positionMs: 0,
        playing: true,
        quality: 80,
      })
      await nextTick()
      await vi.advanceTimersByTimeAsync(1)
      expect(page.vm.value.chapters).toEqual([])
    } finally {
      host.unmount()
    }
  })

  it('renders 1px chapter ticks, clamped scrub preview, and 章节 tab with 1-tap 循环此章节 in PlayerView and WatchQueuePanel', async () => {
    const pv = mount(PlayerView, {
      props: {
        session: baseSession,
        epoch: 1,
        desiredPlaying: true,
        playbackBuffering: false,
        volume: 1,
        volumeLabel: '100%',
        playbackRateLabel: '1×',
        embedded: true,
        showVideoChapters: false,
        chapters: CHAPTERS,
      },
      global: { stubs: { WebVideoSurface: true } },
    })

    // Law 5: showVideoChapters === false -> 0 timeline chapter ticks
    expect(pv.findAll('[data-testid="timeline-chapter-tick"]')).toHaveLength(0)

    // Enable showVideoChapters -> renders 2 ticks (skipping fromMs === 0)
    await pv.setProps({ showVideoChapters: true })
    expect(pv.findAll('[data-testid="timeline-chapter-tick"]')).toHaveLength(2)

    // Scrubbing to 90_000ms displays clamped chapter preview "1:30 · 副歌 夜曲"
    const range = pv.get('[aria-label="播放进度"]')
    await range.trigger('pointerdown')
    ;(range.element as HTMLInputElement).value = '90000'
    await range.trigger('input')
    expect(pv.get('[data-testid="timeline-chapter-preview"]').text()).toBe('1:30 · 副歌 夜曲')

    // Open Hub -> 章节与队列 -> click seek & 循环此章节
    await pv.get('[aria-label="播放器设置"]').trigger('click')
    expect(pv.get('[aria-label="播放队列"]').text()).toContain('章节 · 3 章')
    await pv.get('[aria-label="播放队列"]').trigger('click')
    const chapterRows = pv.findAll('[data-testid="chapter-row"]')
    expect(chapterRows).toHaveLength(3)
    expect(chapterRows[1]!.classes()).toContain('active')

    await chapterRows[2]!.get('[data-testid="chapter-seek-btn"]').trigger('click')
    expect(pv.emitted('seek')?.[0]).toEqual([150_000])
    await chapterRows[1]!.get('[data-testid="chapter-loop-btn"]').trigger('click')
    expect(pv.emitted('toggleChapterLoop')?.[0]?.[0]).toMatchObject({ title: '副歌 夜曲', fromMs: 60_000 })
    pv.unmount()

    // WatchQueuePanel: renders 章节 tab & dispatches seek + toggleChapterLoop
    const pinia = createPinia()
    setActivePinia(pinia)
    const wqp = mount(WatchQueuePanel, {
      props: {
        videoId: 'BV1ch001',
        parts: [{ partId: 'p-ch-1', label: 'P1', durationLabel: '4:00' }],
        chapters: CHAPTERS,
        showVideoChapters: true,
        positionMs: 75_000,
        durationMs: 240_000,
      },
      global: {
        plugins: [pinia],
        provide: { [SERVICES_KEY as symbol]: { settings: { update: vi.fn() }, catalog: { related: vi.fn() } } },
      },
    })
    expect(wqp.find('[data-testid="watch-chapters-section"]').exists()).toBe(true)
    await wqp.findAll('[data-testid="chapter-seek-btn"]')[1]!.trigger('click')
    expect(wqp.emitted('seek')?.[0]).toEqual([60_000])
    await wqp.findAll('[data-testid="chapter-loop-btn"]')[1]!.trigger('click')
    expect(wqp.emitted('toggleChapterLoop')?.[0]?.[0]).toMatchObject({ title: '副歌 夜曲' })
    wqp.unmount()
  })

  it('gates external .lrc/.srt UI under showSubtitles, isolates local-lyrics-secondary (UXO #2), and exports/removes cleanly', async () => {
    const pinia = createPinia()
    setActivePinia(pinia)
    const services = new NativeServices(new MockNativeTransport({ jobTickMs: 1 }), mockWebPipeline)
    await useAppBootstrap(services).start()

    // Store UXO #2: local-lyrics-secondary ONLY exposed while local-lyrics is active primary
    const store = useSubtitlesStore(pinia)
    store.beginTracks('cid-local')
    store.setTracks(
      'cid-local',
      [{ id: 'tr-zh', lan: 'zh-CN', lanDoc: '中文', isAi: false, subtitleUrl: 'https://mock/zh.json' }],
      false,
    )
    store.setLocalLyrics(
      {
        scopeKey: 'BV1lrc::p1',
        videoId: 'BV1lrc',
        partId: 'p1',
        label: '晴天双语',
        format: 'lrc',
        cues: [{ index: 0, fromMs: 1_000, toMs: 4_000, text: '故事的小黄花' }],
        secondaryCues: [{ index: 0, fromMs: 1_000, toMs: 4_000, text: 'Little yellow flower' }],
        updatedAt: Date.now(),
      },
      { activate: true },
    )
    expect(store.activeTrackId).toBe(LOCAL_LYRICS_TRACK_ID)
    expect(store.secondaryTrackId).toBe(LOCAL_LYRICS_SECONDARY_TRACK_ID)
    expect(store.tracks.some((t) => t.id === LOCAL_LYRICS_SECONDARY_TRACK_ID)).toBe(true)

    // Switching primary to official CC track hides local-lyrics-secondary and clears secondaryTrackId
    store.selectTrack('tr-zh')
    expect(store.activeTrackId).toBe('tr-zh')
    expect(store.secondaryTrackId).toBeNull()
    expect(store.tracks.some((t) => t.id === LOCAL_LYRICS_SECONDARY_TRACK_ID)).toBe(false)

    // SubtitleLyricsPanel component: Law 5 gating + export .lrc + remove local lyrics
    const router = createRouter({
      history: createMemoryHistory(),
      routes: [{ path: '/', component: { template: '<div />' } }],
    })
    await router.push('/')
    await router.isReady()

    // showSubtitles === false -> 0 file bar DOM & 0 getLocal RPC
    useSettingsStore(pinia).setSwitch('showSubtitles', false)
    const getLocalSpy = vi.spyOn(services.subtitles, 'getLocal').mockResolvedValue(null)
    vi.spyOn(services.subtitles, 'list').mockResolvedValue({ cid: 501, needLogin: false, tracks: [] })

    const viewOff = mount(SubtitleLyricsPanel, {
      props: { videoId: 'BV1lrc', partId: 'p1', showSubtitles: false },
      global: {
        plugins: [pinia, router],
        provide: { [SERVICES_KEY as symbol]: services },
      },
    })
    await flushPromises()
    expect(getLocalSpy).not.toHaveBeenCalled()
    expect(viewOff.find('[data-testid="lyrics-file-bar"]').exists()).toBe(false)
    expect(viewOff.find('[data-testid="empty-import-lyrics-btn"]').exists()).toBe(false)
    viewOff.unmount()

    // showSubtitles === true with local lyrics -> file bar displays 导入歌词, 导出 .lrc, 移除
    useSettingsStore(pinia).setSwitch('showSubtitles', true)
    getLocalSpy.mockResolvedValue({
      scopeKey: 'BV1lrc::p2',
      videoId: 'BV1lrc',
      partId: 'p2',
      label: '晴天双语',
      format: 'lrc',
      cues: [{ index: 0, fromMs: 1_000, toMs: 4_000, text: '故事的小黄花' }],
      secondaryCues: [{ index: 0, fromMs: 1_000, toMs: 4_000, text: 'Little yellow flower' }],
      updatedAt: Date.now(),
    })
    const saveFileSpy = vi
      .spyOn(services.system, 'saveTextFile')
      .mockResolvedValue({ saved: true, canceled: false, supported: true })
    const removeLocalSpy = vi
      .spyOn(services.subtitles, 'removeLocal')
      .mockResolvedValue({ removed: true })

    const viewOn = mount(SubtitleLyricsPanel, {
      props: {
        videoId: 'BV1lrc',
        partId: 'p2',
        videoTitle: '晴天 Live',
        authorName: '音乐现场',
        showSubtitles: true,
      },
      global: {
        plugins: [pinia, router],
        provide: { [SERVICES_KEY as symbol]: services },
      },
    })
    await flushPromises()

    expect(viewOn.find('[data-testid="lyrics-file-bar"]').exists()).toBe(true)
    expect(viewOn.find('[data-testid="import-local-lyrics-btn"]').exists()).toBe(true)
    expect(viewOn.find('[data-testid="export-lrc-btn"]').exists()).toBe(true)
    expect(viewOn.find('[data-testid="remove-local-lyrics-btn"]').exists()).toBe(true)
    expect(viewOn.get('[data-testid="cue-secondary-text"]').text()).toBe('Little yellow flower')

    // Architect Blocker #2: primary .track-tab must NOT render 本地译文, while 双语 <UiSelect> still offers it
    const primaryTabLabels = viewOn.findAll('.track-tab').map((tab) => tab.text())
    expect(primaryTabLabels).not.toContain('本地译文')
    const secondarySelect = viewOn.get('[data-testid="subtitle-secondary-select"]')
    const secondaryItems = (secondarySelect.element as HTMLElement & { items?: Array<{ label: string }> }).items ?? []
    expect(secondaryItems.some((opt) => opt.label === '本地译文')).toBe(true)

    // Sprint 8 micro-polish: offset buttons use clean − / + distinct from readout
    expect(viewOn.get('[data-testid="subtitle-offset-down"]').text()).toBe('−')
    expect(viewOn.get('[data-testid="subtitle-offset-up"]').text()).toBe('+')

    // Export .lrc calls saveTextFile with bilingual LRC content
    await viewOn.get('[data-testid="export-lrc-btn"]').trigger('click')
    await flushPromises()
    expect(saveFileSpy).toHaveBeenCalledWith(
      expect.objectContaining({
        suggestedName: '晴天 Live.lrc',
        content: expect.stringContaining('[00:01.00]故事的小黄花'),
      }),
    )

    // Remove local lyrics clears track and surfaces empty-state 1-tap import button
    await viewOn.get('[data-testid="remove-local-lyrics-btn"]').trigger('click')
    await flushPromises()
    expect(removeLocalSpy).toHaveBeenCalledWith({ videoId: 'BV1lrc', partId: 'p2' })
    expect(viewOn.find('[data-testid="empty-import-lyrics-btn"]').exists()).toBe(true)
    viewOn.unmount()
  })
})
