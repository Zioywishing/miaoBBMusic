import { flushPromises, mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { defineComponent, h } from 'vue'
import { createMemoryHistory, createRouter } from 'vue-router'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { useAppBootstrap } from '@/app/bootstrap/useAppBootstrap'
import CommentItem from '@/components/comments/CommentItem.vue'
import CommentSection from '@/components/comments/CommentSection.vue'
import LoopPanel from '@/components/player/LoopPanel.vue'
import PracticeStudioPanel from '@/components/player/PracticeStudioPanel.vue'
import { useWebPlayerPage } from '@/pages/player/hooks/useWebPlayerPage'
import VideoDetailView from '@/pages/video-detail/components/VideoDetailView.vue'
import type { VideoDetailViewModel } from '@/pages/video-detail/types'
import { NativeServices } from '@/services/NativeServices'
import { SERVICES_KEY } from '@/services/context'
import { usePlayerStore } from '@/stores/player'
import { useQueueStore } from '@/stores/queue'
import type { CommentModel } from '@/types/comments'
import { MockNativeTransport } from '@test/MockNativeTransport'
import { mockWebPipeline } from '@test/mockWebPipeline'

function createTestRouter() {
  return createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: '/', component: { template: '<div />' } },
      { path: '/login', component: { template: '<div />' } },
      { path: '/video/:videoId', component: { template: '<div />' } },
      { path: '/space/:mid', component: { template: '<div />' } },
    ],
  })
}

function makeDetail(overrides: Partial<VideoDetailViewModel> = {}): VideoDetailViewModel {
  return {
    videoId: 'BV1miao00001',
    bvid: 'BV1miao00001',
    aid: 100_001,
    title: 'Demo Track',
    coverUrl: '',
    authorId: 'up-1',
    authorName: 'Tester',
    authorAvatar: '',
    plays: 1200,
    danmakuCount: 34,
    pubdate: 1_700_000_000,
    durationLabel: '04:00',
    tone: 'neutral',
    description:
      '01:23 副歌切入\n参考 BV1miao00002 与 https://www.bilibili.com/video/BV1miao00003 以及 av123456\n当前视频 BV1miao00001\n官网 https://example.com/score_(v2).pdf，禁用 javascript:alert(1) 与 <script>alert(1)</script>',
    partCountLabel: '1P',
    multipart: false,
    parts: [{ partId: 'p1', label: 'P1', durationLabel: '04:00' }],
    stats: { view: 1200, danmaku: 34, like: 56, coin: 12, favorite: 23, share: 5, reply: 8 },
    ...overrides,
  }
}

function makeComment(overrides: Partial<CommentModel> = {}): CommentModel {
  return {
    rpid: 501,
    root: 0,
    parent: 0,
    memberMid: '1001',
    memberName: '听众A',
    memberAvatar: '',
    memberLevel: 5,
    isUp: false,
    isPinned: false,
    message: '第一行 01:23 [doge]\n第二行参考 BV1miao00002',
    ctime: Math.floor(Date.now() / 1000) - 60,
    location: null,
    likeCount: 12,
    liked: false,
    replyCount: 0,
    repliesPreview: [],
    emotes: {},
    pictures: [],
    ...overrides,
  }
}

describe('Sprint 10 general-purpose features (rich-text, copy, mobile media commands, neutral copy)', () => {
  beforeEach(() => {
    vi.restoreAllMocks()
  })

  afterEach(() => {
    document.body.innerHTML = ''
    delete window.__miaoMobileMediaCommand
    vi.useRealTimers()
  })

  it('renders rich-text description with timestamp seek, BV/av navigation, self-video no-op, and safe links without raw HTML injection', async () => {
    const pinia = createPinia()
    setActivePinia(pinia)
    const services = new NativeServices(new MockNativeTransport({ jobTickMs: 1 }), mockWebPipeline)
    await useAppBootstrap(services).start()
    const router = createTestRouter()
    await router.push('/video/BV1miao00001')
    await router.isReady()

    const wrapper = mount(VideoDetailView, {
      props: {
        videoId: 'BV1miao00001',
        status: 'ready',
        detail: makeDetail(),
        favoriteDialogOpen: false,
        favoriteFolders: [],
        alreadyFavorite: false,
        related: [],
        relatedStatus: 'ready',
        activePartId: 'p1',
      },
      global: {
        plugins: [pinia, router],
        provide: { [SERVICES_KEY as symbol]: services },
        stubs: {
          CommentSection: true,
          RelatedVideosList: true,
          WatchQueuePanel: true,
          VideoInteractBar: true,
          SubtitleLyricsPanel: true,
        },
      },
    })

    const summaryBtn = wrapper.findAll('button').find((btn) => btn.text().includes('简介'))
    if (summaryBtn && !wrapper.find('[data-testid="description-body"]').exists()) {
      await summaryBtn.trigger('click')
    }

    const body = wrapper.get('[data-testid="description-body"]')
    expect(body.find('script').exists()).toBe(false)
    expect(body.text()).toContain('<script>alert(1)</script>')

    // Safe https link only; Bilibili video URL upgraded to videoRef; javascript: is never an <a>
    const links = body.findAll('a.rich-inline-link')
    expect(links).toHaveLength(1)
    expect(links[0]!.attributes('href')).toBe('https://example.com/score_(v2).pdf')
    expect(links[0]!.attributes('rel')).toBe('noopener noreferrer')
    expect(links[0]!.attributes('target')).toBe('_blank')
    expect(body.findAll('a').some((a) => (a.attributes('href') ?? '').includes('javascript'))).toBe(false)

    // Timestamp click emits seek(83_000)
    const tsBtn = body.get('button.rich-inline-btn.is-timestamp')
    expect(tsBtn.text()).toBe('01:23')
    await tsBtn.trigger('click')
    expect(wrapper.emitted('seek')?.[0]).toEqual([83_000])

    // Video ref clicks: external BV/av emit openVideoRef; active videoId silently no-ops
    const refButtons = body.findAll('button.rich-inline-btn.is-video-ref')
    expect(refButtons.map((b) => b.text())).toEqual([
      'BV1miao00002',
      'BV1miao00003',
      'av123456',
      'BV1miao00001',
    ])

    await refButtons[0]!.trigger('click')
    await refButtons[1]!.trigger('click')
    await refButtons[2]!.trigger('click')
    await refButtons[3]!.trigger('click') // same as active videoId -> no-op

    expect(wrapper.emitted('openVideoRef')).toEqual([
      ['BV1miao00002'],
      ['BV1miao00003'],
      ['av123456'],
    ])
  })

  it('copies raw multiline comment text with 1500ms feedback reset and cleans up timer on unmount', async () => {
    vi.useFakeTimers()
    const writeText = vi.fn().mockResolvedValue(undefined)
    Object.defineProperty(navigator, 'clipboard', {
      configurable: true,
      value: { writeText },
    })

    const comment = makeComment()
    const wrapper = mount(CommentItem, {
      props: {
        comment,
        isAuthenticated: true,
      },
    })

    const copyBtn = wrapper.get('[data-testid="comment-copy-btn"]')
    expect(copyBtn.text()).toBe('复制')

    await copyBtn.trigger('click')
    await flushPromises()

    expect(writeText).toHaveBeenCalledWith(comment.message)
    expect(copyBtn.text()).toBe('已复制')

    await vi.advanceTimersByTimeAsync(1_500)
    expect(copyBtn.text()).toBe('复制')

    // Failure path resets cleanly too
    writeText.mockRejectedValueOnce(new Error('denied'))
    const execSpy = vi.fn().mockReturnValue(false)
    Object.defineProperty(document, 'execCommand', {
      configurable: true,
      value: execSpy,
    })
    await copyBtn.trigger('click')
    await flushPromises()
    expect(copyBtn.text()).toBe('复制失败')

    // Unmount before timer fires causes zero errors
    wrapper.unmount()
    await vi.advanceTimersByTimeAsync(2_000)
  })

  it('navigates in-app on comment BV ref click and ignores self-video BV ref', async () => {
    const pinia = createPinia()
    setActivePinia(pinia)
    const services = new NativeServices(new MockNativeTransport({ jobTickMs: 1 }), mockWebPipeline)
    await useAppBootstrap(services).start()
    const router = createTestRouter()
    await router.push('/video/BV1miao00001')
    await router.isReady()
    const pushSpy = vi.spyOn(router, 'push')

    const originalList = services.comments.list
    vi.spyOn(services.comments, 'list').mockImplementation(async (params) => {
      const page = await originalList(params)
      page.items[0]!.message = '看看 BV1miao00002 以及当前视频 BV1miao00001'
      return page
    })

    const wrapper = mount(CommentSection, {
      props: { videoId: 'BV1miao00001', aid: 100_001 },
      global: {
        plugins: [pinia, router],
        provide: { [SERVICES_KEY as symbol]: services },
      },
    })

    await flushPromises()
    const refBtns = wrapper.findAll('[data-testid="comment-video-ref"]')
    expect(refBtns.map((b) => b.text())).toEqual(['BV1miao00002', 'BV1miao00001'])

    // Clicking own BV no-ops
    await refBtns[1]!.trigger('click')
    expect(pushSpy).not.toHaveBeenCalled()
    expect(wrapper.emitted('openVideo')).toBeUndefined()

    // Clicking other BV navigates cleanly
    await refBtns[0]!.trigger('click')
    expect(wrapper.emitted('openVideo')?.[0]).toEqual(['BV1miao00002'])
    expect(pushSpy).toHaveBeenCalledWith('/video/BV1miao00002')
  })

  it('routes Android next/prev/pauseNoisy with 250ms mediaSession dedup and syncs PlayerSession.rate', async () => {
    vi.useFakeTimers()
    setActivePinia(createPinia())
    const playerStore = usePlayerStore()
    const queueStore = useQueueStore()

    queueStore.setQueue(
      [
        { videoId: 'v1', partId: 'p1', title: 'Song 1', authorName: 'A', durationMs: 60_000 },
        { videoId: 'v2', partId: 'p2', title: 'Song 2', authorName: 'B', durationMs: 60_000 },
        { videoId: 'v3', partId: 'p3', title: 'Song 3', authorName: 'C', durationMs: 60_000 },
      ],
      1,
    )
    playerStore.replace({
      sessionId: 's-mobile',
      videoId: 'v2',
      partId: 'p2',
      title: 'Song 2',
      authorName: 'B',
      durationMs: 60_000,
      positionMs: 10_000,
      playing: true,
      quality: 80,
      rate: 1,
    })

    const mediaHandlers = new Map<string, () => void>()
    Object.defineProperty(navigator, 'mediaSession', {
      configurable: true,
      value: {
        metadata: null,
        playbackState: 'none',
        setActionHandler: vi.fn((action: string, handler: (() => void) | null) => {
          if (handler) mediaHandlers.set(action, handler)
          else mediaHandlers.delete(action)
        }),
        setPositionState: vi.fn(),
      },
    })

    let currentRate = 1
    let currentState: 'playing' | 'paused' = 'playing'
    const makeSnap = () => ({
      state: currentState,
      desired: currentState,
      epoch: 1,
      graphRevision: 0,
      positionMs: 10_000,
      durationMs: 60_000,
      volume: 1,
      rate: currentRate,
      nodes: [],
      edges: null,
      error: null,
    })

    const pause = vi.fn(async () => {
      currentState = 'paused'
      return makeSnap()
    })
    const play = vi.fn(async () => {
      currentState = 'playing'
      return makeSnap()
    })
    const setRate = vi.fn(async (next: number) => {
      currentRate = next
      return makeSnap()
    })
    const player = {
      fullscreen: vi.fn(async (fullscreen: boolean) => ({ fullscreen })),
      graph: async () => ({ nodes: [], edges: null }),
      attachVideo: async () => {},
      detachVideo: async () => {},
      open: async () => makeSnap(),
      play,
      pause,
      rate: setRate,
      snapshot: vi.fn(async () => makeSnap()),
      stop: async () => ({ ...makeSnap(), state: 'idle', desired: 'paused' }),
    }

    const onNavigateVideo = vi.fn()
    let backgroundFlag = false
    let page!: ReturnType<typeof useWebPlayerPage>
    const view = mount(
      defineComponent({
        setup() {
          page = useWebPlayerPage({ player } as unknown as NativeServices, {
            onNavigateVideo,
            isBackground: () => backgroundFlag,
          })
          return () => h('div')
        },
      }),
    )

    try {
      await vi.advanceTimersByTimeAsync(10)

      // 1. Playback rate syncs to playerStore.session.rate
      await page.actions.setPlaybackRate(0.75)
      expect(setRate).toHaveBeenCalledWith(0.75)
      expect(playerStore.session?.rate).toBe(0.75)

      // 2. Android next + Chromium mediaSession nexttrack within 250ms deduplicates to 1 navigation
      window.__miaoMobileMediaCommand?.('next')
      mediaHandlers.get('nexttrack')?.()
      expect(onNavigateVideo).toHaveBeenCalledTimes(1)
      expect(onNavigateVideo).toHaveBeenCalledWith('v3', { partId: 'p3', keepFullscreen: false })

      // After 300ms, prev fires cleanly
      await vi.advanceTimersByTimeAsync(300)
      window.__miaoMobileMediaCommand?.('prev')
      expect(onNavigateVideo).toHaveBeenCalledTimes(2)
      expect(onNavigateVideo).toHaveBeenLastCalledWith('v2', { partId: 'p2', keepFullscreen: false })

      // 3. Foreground pauseNoisy pauses and shows calm HUD toast for 2200ms
      await vi.advanceTimersByTimeAsync(300)
      pause.mockClear()
      window.__miaoMobileMediaCommand?.('pauseNoisy')
      await flushPromises()
      expect(pause).toHaveBeenCalledTimes(1)
      expect(page.vm.value.hudToast).toBe('音频设备已断开，已暂停')

      await vi.advanceTimersByTimeAsync(2_300)
      expect(page.vm.value.hudToast).toBeNull()

      // 4. Background pauseNoisy pauses silently with zero HUD toast
      backgroundFlag = true
      window.__miaoMobileMediaCommand?.('play')
      await vi.advanceTimersByTimeAsync(300)
      pause.mockClear()
      window.__miaoMobileMediaCommand?.('pauseNoisy')
      await flushPromises()
      expect(pause).toHaveBeenCalledTimes(1)
      expect(page.vm.value.hudToast).toBeNull()
    } finally {
      view.unmount()
    }
  })

  it('uses neutral general-purpose copy across LoopPanel and PracticeStudioPanel (Law 6)', () => {
    const loopWrapper = mount(LoopPanel, {
      props: {
        loopA: null,
        loopB: null,
        loopCount: 0,
        positionMs: 0,
        durationMs: 120_000,
        rate: 1,
        bookmarks: [],
      },
    })
    expect(loopWrapper.text()).toContain('播放倍速')
    expect(loopWrapper.text()).toContain('片段书签')
    expect(loopWrapper.text()).toContain('设定 A-B 区间后可保存常用片段')
    expect(loopWrapper.text()).not.toContain('练唱')
    expect(loopWrapper.text()).not.toContain('唱练')

    const studioWrapper = mount(PracticeStudioPanel, {
      props: {
        modelValue: 'loop',
        showSubtitles: false,
        loopA: null,
        loopB: null,
        loopCount: 0,
        positionMs: 0,
        durationMs: 120_000,
        rate: 1,
        bookmarks: [],
        nodes: [],
        activePluginCount: 0,
        subtitleTracks: [],
        subtitleCues: [],
        subtitleActiveTrackId: null,
        subtitleStatus: 'idle',
        subtitleCuesStatus: 'idle',
        subtitleNeedLogin: false,
        subtitleError: '',
        sleepMode: 'off',
        sleepRemainingSec: 0,
        sleepFormattedRemaining: '',
      },
      global: {
        stubs: {
          LoopPanel: true,
          PlayerPluginList: true,
          SubtitleLyricsPanel: true,
          SleepTimerPanel: true,
        },
      },
    })
    expect(studioWrapper.get('section').attributes('aria-label')).toBe('扩展与工具')
    expect(studioWrapper.get('[role="tablist"]').attributes('aria-label')).toBe('工具切换')
  })
})
