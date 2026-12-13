import { flushPromises, mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { defineComponent, h, nextTick } from 'vue'
import { createMemoryHistory, createRouter } from 'vue-router'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { useAppBootstrap } from '@/app/bootstrap/useAppBootstrap'
import CommentSection from '@/components/comments/CommentSection.vue'
import VideoTileContextMenu from '@/components/media/VideoTileContextMenu.vue'
import DanmakuOverlay from '@/components/player/DanmakuOverlay.vue'
import DanmakuPanel from '@/components/player/DanmakuPanel.vue'
import { useHomePage } from '@/pages/home/hooks/useHomePage'
import { useWebPlayerPage } from '@/pages/player/hooks/useWebPlayerPage'
import { useSearchPage } from '@/pages/search/hooks/useSearchPage'
import BlocklistSettingsSection from '@/pages/settings/components/BlocklistSettingsSection.vue'
import SettingsPageView from '@/pages/settings/components/SettingsPageView.vue'
import VideoDetailView from '@/pages/video-detail/components/VideoDetailView.vue'
import type { VideoDetailViewModel } from '@/pages/video-detail/types'
import { NativeServices } from '@/services/NativeServices'
import { SERVICES_KEY } from '@/services/context'
import { useBlocklistStore } from '@/stores/blocklist'
import { useFeedStore } from '@/stores/feed'
import { usePlayerStore } from '@/stores/player'
import { useCatalogStore } from '@/stores/catalog'
import { useSettingsStore } from '@/stores/settings'
import { useTileMenuStore } from '@/stores/tileMenu'
import type { CommentModel } from '@/types/comments'
import { DEFAULT_DANMAKU_SETTINGS, type DanmakuOverlayItem } from '@/types/danmaku'
import { MockNativeTransport } from '@test/MockNativeTransport'
import { mockWebPipeline } from '@test/mockWebPipeline'

function createTestRouter() {
  return createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: '/', component: { template: '<div />' } },
      { path: '/login', component: { template: '<div />' } },
      { path: '/settings', component: { template: '<div />' } },
      { path: '/plugins', component: { template: '<div />' } },
      { path: '/space/:mid', component: { template: '<div />' } },
      { path: '/video/:videoId', component: { template: '<div />' } },
    ],
  })
}

async function createContext(initialPath = '/') {
  const pinia = createPinia()
  setActivePinia(pinia)
  const services = new NativeServices(new MockNativeTransport({ jobTickMs: 1 }), mockWebPipeline)
  await useAppBootstrap(services).start()
  const router = createTestRouter()
  await router.push(initialPath)
  await router.isReady()
  return { pinia, services, router }
}

function makeDetail(overrides: Partial<VideoDetailViewModel> = {}): VideoDetailViewModel {
  return {
    videoId: 'video-1',
    bvid: 'BV1miao00001',
    aid: 100_001,
    title: 'Demo Live',
    coverUrl: 'mock-cover-1',
    authorId: '10001',
    authorName: '音乐现场',
    authorAvatar: '',
    plays: 10_000,
    danmakuCount: 50,
    pubdate: 1_710_000_000,
    durationLabel: '04:00',
    tone: 'neutral',
    description: '现场版',
    partCountLabel: '共 1 P',
    multipart: false,
    parts: [{ partId: 'p1', label: 'P1', durationLabel: '04:00' }],
    stats: { view: 10_000, danmaku: 50, like: 100, coin: 20, favorite: 30, share: 5, reply: 2 },
    ...overrides,
  }
}

describe('Sprint 12 — Danmaku 6-Axis preventOverlap, Settings Blocklist, TileMenu Undo & Full-Site Silent Filtering', () => {
  beforeEach(() => {
    vi.restoreAllMocks()
  })

  afterEach(() => {
    document.body.innerHTML = ''
    vi.unstubAllGlobals()
    vi.useRealTimers()
  })

  it('renders 防重叠 switch in DanmakuPanel and enforces preventOverlap true vs false in DanmakuOverlay', async () => {
    const panel = mount(DanmakuPanel, {
      props: {
        modelValue: { ...DEFAULT_DANMAKU_SETTINGS, enabled: true, preventOverlap: true },
        count: 12,
      },
      attachTo: document.body,
    })

    const overlapSwitch = panel.get('m-switch[aria-label="弹幕防重叠"]')
    expect(overlapSwitch.attributes('checked')).toBeDefined()
    await overlapSwitch.trigger('click')
    expect(panel.emitted('update:modelValue')?.[0]).toEqual([{ preventOverlap: false }])
    panel.unmount()

    // Mock Canvas 2D + ResizeObserver + rAF to deterministically assert lane dropping vs dense overlap
    const drawnTexts: string[] = []
    const fakeCtx = {
      font: '',
      globalAlpha: 1,
      fillStyle: '',
      strokeStyle: '',
      lineWidth: 2,
      lineJoin: 'round',
      textBaseline: 'top',
      save: vi.fn(),
      restore: vi.fn(),
      setTransform: vi.fn(),
      clearRect: vi.fn(),
      strokeRect: vi.fn(),
      measureText: vi.fn((text: string) => ({ width: Math.max(80, text.length * 16) })),
      strokeText: vi.fn(),
      fillText: vi.fn((text: string) => {
        drawnTexts.push(text)
      }),
    }
    vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue(fakeCtx as unknown as CanvasRenderingContext2D)
    vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockReturnValue({
      x: 0,
      y: 0,
      top: 0,
      left: 0,
      bottom: 112,
      right: 600,
      width: 600,
      height: 112,
      toJSON: () => ({}),
    })
    const rafCallbacks: FrameRequestCallback[] = []
    vi.stubGlobal('requestAnimationFrame', (cb: FrameRequestCallback) => {
      rafCallbacks.push(cb)
      return rafCallbacks.length
    })
    vi.stubGlobal('cancelAnimationFrame', vi.fn())

    const denseItems: DanmakuOverlayItem[] = [
      { id: 's1', timeMs: 1000, mode: 1, fontSize: 25, color: '#ffffff', text: 'SCROLL_ONE' },
      { id: 's2', timeMs: 1000, mode: 1, fontSize: 25, color: '#ffffff', text: 'SCROLL_TWO' },
      { id: 't1', timeMs: 1000, mode: 5, fontSize: 25, color: '#ffffff', text: 'TOP_ONE' },
      { id: 't2', timeMs: 1000, mode: 5, fontSize: 25, color: '#ffffff', text: 'TOP_TWO' },
    ]

    // 1. preventOverlap: true with 1 lane (height 112 * area 0.25 = 28px -> 1 lane) drops 2nd overlapping scroll & top bullets
    const strictOverlay = mount(DanmakuOverlay, {
      props: {
        items: denseItems,
        positionMs: 1050,
        playing: true,
        settings: { ...DEFAULT_DANMAKU_SETTINGS, enabled: true, area: 0.25, fontSize: 24, preventOverlap: true },
        latestSent: null,
      },
      attachTo: document.body,
    })
    await nextTick()
    drawnTexts.length = 0
    rafCallbacks.at(-1)?.(16)
    expect(drawnTexts).toContain('SCROLL_ONE')
    expect(drawnTexts).not.toContain('SCROLL_TWO')
    expect(drawnTexts).toContain('TOP_ONE')
    expect(drawnTexts).not.toContain('TOP_TWO')

    // Sending isSelf forces render even when the single lane is occupied!
    await strictOverlay.setProps({
      latestSent: { id: 'self1', timeMs: 1050, mode: 1, fontSize: 25, color: '#ffffff', text: 'SELF_MSG', isSelf: true },
    })
    await nextTick()
    drawnTexts.length = 0
    rafCallbacks.at(-1)?.(32)
    expect(drawnTexts).toContain('SCROLL_ONE')
    expect(drawnTexts).toContain('SELF_MSG')
    strictOverlay.unmount()

    // 2. preventOverlap: false allows dense overlap on the single lane
    const denseOverlay = mount(DanmakuOverlay, {
      props: {
        items: denseItems,
        positionMs: 1050,
        playing: true,
        settings: { ...DEFAULT_DANMAKU_SETTINGS, enabled: true, area: 0.25, fontSize: 24, preventOverlap: false },
      },
      attachTo: document.body,
    })
    await nextTick()
    drawnTexts.length = 0
    rafCallbacks.at(-1)?.(16)
    expect(drawnTexts).toContain('SCROLL_ONE')
    expect(drawnTexts).toContain('SCROLL_TWO')
    expect(drawnTexts).toContain('TOP_ONE')
    expect(drawnTexts).toContain('TOP_TWO')
    denseOverlay.unmount()
  })

  it('renders showMessagesNav switch, calm collapsed 屏蔽管理 accordion, ReDoS validation, and keyword/UP CRUD', async () => {
    const { pinia, services, router } = await createContext('/settings')
    const blocklistStore = useBlocklistStore(pinia)
    blocklistStore.hydrate({
      keywords: [],
      ups: [{ mid: '8888', name: '营销号A', createdAt: 1 }],
    })

    const settingsView = mount(SettingsPageView, {
      props: {
        userName: '听众',
        loggedIn: true,
        message: '',
        mediaStorage: { label: '播放缓存', sizeLabel: '1 MB', widthStyle: '10%' },
        totalStorageLabel: '1 MB',
        showMessagesNav: false,
      },
      global: {
        plugins: [pinia, router],
        provide: { [SERVICES_KEY as symbol]: services },
      },
      attachTo: document.body,
    })

    // Law 5 showMessagesNav toggle + polished backup hint
    const msgSwitch = settingsView.get('m-switch[aria-label="显示消息中心入口"]')
    await msgSwitch.trigger('click')
    expect(settingsView.emitted('featureSwitch')?.[0]).toEqual(['showMessagesNav', true])
    expect(settingsView.text()).toContain('.miaobili.json / .miaomusic.json')

    // UXO #4: 屏蔽管理 starts collapsed (0 DOM inside at rest!)
    const blocklistAccordion = settingsView.get('[data-testid="settings-blocklist-section"] m-accordion')
    expect(blocklistAccordion.attributes('label')).toBe('屏蔽管理 · 共 1 条规则')
    expect(settingsView.find('[data-testid="blocklist-settings-section"]').exists()).toBe(false)

    // Expand accordion -> BlocklistSettingsSection mounts cleanly
    await blocklistAccordion.get('button.ui-accordion-trigger').trigger('click')
    await flushPromises()
    expect(settingsView.find('[data-testid="blocklist-settings-section"]').exists()).toBe(true)
    settingsView.unmount()

    // Direct CRUD & ReDoS validation test on BlocklistSettingsSection
    const addKeywordSpy = vi.spyOn(services.blocklist, 'addKeyword')
    const removeKeywordSpy = vi.spyOn(services.blocklist, 'removeKeyword')
    const removeUpSpy = vi.spyOn(services.blocklist, 'removeUp')

    const section = mount(BlocklistSettingsSection, {
      global: {
        plugins: [pinia, router],
        provide: { [SERVICES_KEY as symbol]: services },
      },
      attachTo: document.body,
    })

    // ReDoS pattern rejected client-side BEFORE RPC
    await section.get('[data-testid="blocklist-regex-switch"]').trigger('click')
    await section.get('[data-testid="blocklist-keyword-input"]').setValue('(a+)+')
    await section.get('form.keyword-form').trigger('submit')
    await flushPromises()
    expect(addKeywordSpy).not.toHaveBeenCalled()
    expect(section.get('[data-testid="blocklist-keyword-error"]').text()).toBeTruthy()

    // Valid keyword succeeds and updates store & list
    await section.get('[data-testid="blocklist-regex-switch"]').trigger('click') // back to substring mode
    await section.get('[data-testid="blocklist-keyword-input"]').setValue('剧透')
    await section.get('form.keyword-form').trigger('submit')
    await flushPromises()
    expect(addKeywordSpy).toHaveBeenCalledWith({ pattern: '剧透', isRegex: false })
    expect(section.get('[data-testid="blocklist-keyword-list"]').text()).toContain('剧透')

    // Remove keyword
    await section.get('[data-testid="remove-keyword-btn"]').trigger('click')
    await flushPromises()
    expect(removeKeywordSpy).toHaveBeenCalledTimes(1)
    expect(section.find('[data-testid="blocklist-keyword-list"]').exists()).toBe(false)

    // Seed an UP rule via service and remove via button
    blocklistStore.replace(await services.blocklist.addUp({ mid: '8888', name: '营销号A' }))
    await nextTick()
    expect(section.get('[data-testid="blocklist-up-list"]').text()).toContain('营销号A')
    expect(section.get('[data-testid="blocklist-up-list"]').text()).toContain('UID 8888')
    await section.get('[data-testid="remove-up-btn"]').trigger('click')
    await flushPromises()
    expect(removeUpSpy).toHaveBeenCalledWith({ mid: '8888' })
    expect(blocklistStore.isUpBlocked('8888')).toBe(false)
    section.unmount()
  })

  it('blocks UP from VideoTileContextMenu and restores cleanly via interactive 5s 撤回 toast', async () => {
    vi.useFakeTimers()
    const { pinia, services, router } = await createContext('/')
    const blocklistStore = useBlocklistStore(pinia)
    const tileMenu = useTileMenuStore(pinia)
    const addUpSpy = vi.spyOn(services.blocklist, 'addUp')
    const removeUpSpy = vi.spyOn(services.blocklist, 'removeUp')

    const wrapper = mount(VideoTileContextMenu, {
      global: {
        plugins: [pinia, router],
        provide: { [SERVICES_KEY as symbol]: services },
      },
      attachTo: document.body,
    })

    const anchor = document.createElement('button')
    document.body.appendChild(anchor)
    tileMenu.open(
      {
        videoId: 'video-2',
        title: 'Demo',
        authorName: '干扰UP',
        authorId: '55555',
        coverUrl: '',
      },
      anchor,
    )
    await nextTick()

    const blockBtn = document.body.querySelector<HTMLButtonElement>('[data-testid="tile-menu-block-up"]')!
    expect(blockBtn.textContent).toContain('屏蔽此 UP 主')
    blockBtn.click()
    await flushPromises()

    expect(addUpSpy).toHaveBeenCalledWith({ mid: '55555', name: '干扰UP' })
    expect(blocklistStore.isUpBlocked('55555')).toBe(true)

    // Interactive 5s undo toast renders with 撤回 action button
    const toast = document.body.querySelector<HTMLElement>('[data-testid="tile-menu-toast"]')!
    expect(toast.classList.contains('has-action')).toBe(true)
    expect(toast.textContent).toContain('已屏蔽 UP 主「干扰UP」')
    const undoBtn = document.body.querySelector<HTMLButtonElement>('[data-testid="tile-menu-toast-action"]')!
    expect(undoBtn.textContent?.trim()).toBe('撤回')

    // Clicking 撤回 within 5s immediately unblocks UP
    await vi.advanceTimersByTimeAsync(2_000)
    undoBtn.click()
    await flushPromises()

    expect(removeUpSpy).toHaveBeenCalledWith({ mid: '55555' })
    expect(blocklistStore.isUpBlocked('55555')).toBe(false)
    wrapper.unmount()
  })

  it('silently filters Home, Search (videos & UPs), Related, Danmaku (isSelf exempt), Comments + sub-replies, and honors ?tab=comments', async () => {
    const { pinia, services, router } = await createContext('/video/video-1?tab=comments')
    const blocklistStore = useBlocklistStore(pinia)
    blocklistStore.hydrate({
      keywords: [{ id: 'k1', pattern: '剧透', isRegex: false, createdAt: 1 }],
      ups: [{ mid: 'bad-up', name: '坏UP', createdAt: 1 }],
    })

    // 1. Home feed silent filtering preserves hasMore sentinel even when entire page filtered
    const feedStore = useFeedStore(pinia)
    feedStore.complete(feedStore.activeCategory, {
      category: feedStore.activeCategory,
      items: [
        { videoId: 'h1', bvid: 'BV1a', title: '高能剧透合集', authorId: 'ok-1', authorName: 'OK', coverId: '', durationMs: 60_000, plays: 100, tone: 'neutral' },
        { videoId: 'h2', bvid: 'BV1b', title: '普通视频', authorId: 'bad-up', authorName: '坏UP', coverId: '', durationMs: 60_000, plays: 100, tone: 'neutral' },
      ],
      page: 1,
      freshIdx: 1,
      hasMore: true,
    })
    const homePage = useHomePage(services, vi.fn())
    expect(homePage.vm.value.videos).toHaveLength(0)
    expect(homePage.vm.value.hasMore).toBe(true)

    // 2. Search silent filtering on both videos & UP users
    const searchStore = useCatalogStore(pinia)
    searchStore.videos = [
      { videoId: 's1', bvid: 'BV1c', title: '剧透慎入', authorId: 'ok-1', authorName: 'OK', coverId: '', durationMs: 60_000, plays: 100, tone: 'neutral' },
      { videoId: 's2', bvid: 'BV1d', title: '纯净现场', authorId: 'ok-2', authorName: 'OK2', coverId: '', durationMs: 60_000, plays: 100, tone: 'neutral' },
    ]
    searchStore.users = [
      { mid: 'bad-up', name: '坏UP', avatarId: '', sign: '', level: 4, fans: 10, videos: 2, officialDesc: '', isLive: false, isFollowing: false },
      { mid: 'good-up', name: '好UP', avatarId: '', sign: '', level: 6, fans: 999, videos: 40, officialDesc: '', isLive: false, isFollowing: false },
    ]
    const searchPage = useSearchPage(services, vi.fn())
    expect(searchPage.vm.value.videos.map((v) => v.videoId)).toEqual(['s2'])
    expect(searchPage.vm.value.users.map((u) => u.mid)).toEqual(['good-up'])

    // 3. Player danmaku silent filtering (isSelf exempt!)
    const settingsStore = useSettingsStore(pinia)
    settingsStore.setSwitch('showDanmaku', true)
    const playerStore = usePlayerStore(pinia)
    playerStore.replace({
      sessionId: 'dm-filter',
      videoId: 'video-1',
      partId: 'p1',
      title: 'Song',
      authorName: 'UP',
      durationMs: 60_000,
      positionMs: 0,
      playing: false,
      quality: 80,
    })
    const dmSnap = {
      state: 'paused',
      desired: 'paused',
      epoch: 1,
      graphRevision: 0,
      positionMs: 0,
      durationMs: 60_000,
      volume: 1,
      rate: 1,
      nodes: [],
      edges: null,
      error: null,
    }
    const mockServices = {
      player: {
        fullscreen: vi.fn(async (fs: boolean) => ({ fullscreen: fs })),
        graph: async () => ({ nodes: [], edges: null }),
        attachVideo: async () => {},
        detachVideo: async () => {},
        open: async () => dmSnap,
        pause: async () => dmSnap,
        snapshot: async () => dmSnap,
        stop: async () => dmSnap,
      },
      danmaku: {
        list: vi.fn(async () => ({
          cid: 'p1',
          items: [
            { id: 'd1', timeMs: 1000, mode: 1, fontSize: 25, color: '#fff', text: '这里有剧透' },
            { id: 'd2', timeMs: 1200, mode: 1, fontSize: 25, color: '#fff', text: '自己的剧透弹幕', isSelf: true },
            { id: 'd3', timeMs: 1400, mode: 1, fontSize: 25, color: '#fff', text: '太好听了' },
          ],
        })),
      },
    } as unknown as NativeServices
    let playerVm!: ReturnType<typeof useWebPlayerPage>
    const playerHost = mount(
      defineComponent({
        setup() {
          playerVm = useWebPlayerPage(mockServices)
          return () => h('div')
        },
      }),
      { global: { plugins: [pinia] } },
    )
    await flushPromises()
    expect(playerVm.vm.value.danmakuItems.map((d) => d.id)).toEqual(['d2', 'd3'])
    playerHost.unmount()

    // 4. CommentSection filters top-level + sub-replies AND uses shared ImageGalleryLightbox
    const commentsFixture: CommentModel[] = [
      {
        rpid: 1,
        root: 0,
        parent: 0,
        memberMid: 'bad-up',
        memberName: '坏UP',
        memberAvatar: '',
        memberLevel: 4,
        isUp: false,
        isPinned: false,
        message: '被屏蔽UP的评论',
        emotes: {},
        pictures: [],
        likeCount: 1,
        liked: false,
        replyCount: 0,
        ctime: 1_710_000_000,
        location: null,
        repliesPreview: [],
      },
      {
        rpid: 2,
        root: 0,
        parent: 0,
        memberMid: 'ok-1',
        memberName: '听众甲',
        memberAvatar: '',
        memberLevel: 5,
        isUp: false,
        isPinned: false,
        message: '干净主评论',
        emotes: {},
        pictures: ['https://example.invalid/pic1.jpg'],
        likeCount: 10,
        liked: false,
        replyCount: 2,
        ctime: 1_710_000_000,
        location: null,
        repliesPreview: [
          {
            rpid: 21,
            root: 2,
            parent: 2,
            memberMid: 'ok-2',
            memberName: '楼中楼剧透君',
            memberAvatar: '',
            memberLevel: 3,
            isUp: false,
            isPinned: false,
            message: '剧透结尾了',
            emotes: {},
            pictures: [],
            likeCount: 0,
            liked: false,
            replyCount: 0,
            ctime: 1_710_000_100,
            location: null,
            repliesPreview: [],
          },
          {
            rpid: 22,
            root: 2,
            parent: 2,
            memberMid: 'ok-3',
            memberName: '正常回复者',
            memberAvatar: '',
            memberLevel: 4,
            isUp: false,
            isPinned: false,
            message: '现场氛围超赞',
            emotes: {},
            pictures: [],
            likeCount: 3,
            liked: false,
            replyCount: 0,
            ctime: 1_710_000_200,
            location: null,
            repliesPreview: [],
          },
        ],
      },
    ]
    vi.spyOn(services.comments, 'list').mockResolvedValue({
      aid: 100_001,
      total: 2,
      next: 0,
      nextOffset: null,
      isEnd: true,
      pinned: null,
      items: commentsFixture,
    })

    const commentView = mount(CommentSection, {
      props: { videoId: 'video-1', aid: 100_001 },
      global: {
        plugins: [pinia, router],
        provide: { [SERVICES_KEY as symbol]: services },
      },
      attachTo: document.body,
    })
    await flushPromises()
    expect(commentView.text()).not.toContain('被屏蔽UP的评论')
    expect(commentView.text()).not.toContain('剧透结尾了')
    expect(commentView.text()).toContain('干净主评论')
    expect(commentView.text()).toContain('正常回复者')

    // Shared ImageGalleryLightbox opens on comment thumbnail click
    await commentView.get('button.picture-thumb').trigger('click')
    expect(commentView.find('[data-testid="comment-lightbox"]').exists()).toBe(true)
    commentView.unmount()

    // 5. VideoDetailView silently filters related videos AND opens comments tab on ?tab=comments on Phone
    vi.stubGlobal(
      'matchMedia',
      vi.fn().mockImplementation((query: string) => ({
        matches: false, // Phone/Portrait < 1000px
        media: query,
        onchange: null,
        addEventListener: vi.fn(),
        removeEventListener: vi.fn(),
        addListener: vi.fn(),
        removeListener: vi.fn(),
        dispatchEvent: vi.fn(),
      })),
    )

    const detailView = mount(VideoDetailView, {
      props: {
        videoId: 'video-1',
        status: 'ready',
        detail: makeDetail(),
        favoriteDialogOpen: false,
        favoriteFolders: [],
        alreadyFavorite: false,
        related: [
          { videoId: 'r1', bvid: 'BV1r1', title: '剧透剪辑', authorId: 'ok-1', authorName: 'OK', coverId: '', durationMs: 60_000, plays: 100, tone: 'neutral' },
          { videoId: 'r2', bvid: 'BV1r2', title: '高音质现场', authorId: 'ok-2', authorName: 'OK2', coverId: '', durationMs: 60_000, plays: 100, tone: 'neutral' },
        ],
        relatedStatus: 'ready',
        activePartId: 'p1',
      },
      global: {
        plugins: [pinia, router],
        provide: { [SERVICES_KEY as symbol]: services },
      },
      attachTo: document.body,
    })
    await flushPromises()

    // ?tab=comments activates mobile 评论 tab immediately
    const activeMobileTab = detailView.get('.mobile-tab.is-active')
    expect(activeMobileTab.text()).toContain('评论')

    // Switch to 简介 tab and check filtered related list
    const infoTab = detailView.findAll('.mobile-tab').find((b) => b.text().includes('简介'))!
    await infoTab.trigger('click')
    await flushPromises()
    expect(detailView.text()).not.toContain('剧透剪辑')
    expect(detailView.text()).toContain('高音质现场')
    detailView.unmount()
  })

  it('mounts VideoDetailView directly with ?tab=comments on mobile (360px) with 0 TDZ/uncaught errors (S12-UXO-1)', async () => {
    Object.defineProperty(window, 'innerWidth', { configurable: true, writable: true, value: 360 })
    vi.stubGlobal(
      'matchMedia',
      vi.fn().mockImplementation((query: string) => ({
        matches: false,
        media: query,
        onchange: null,
        addEventListener: vi.fn(),
        removeEventListener: vi.fn(),
        addListener: vi.fn(),
        removeListener: vi.fn(),
        dispatchEvent: vi.fn(),
      })),
    )

    const { pinia, services, router } = await createContext('/video/video-1?tab=comments')
    expect(router.currentRoute.value.query.tab).toBe('comments')

    const caughtErrors: unknown[] = []
    const consoleErrorSpy = vi.spyOn(console, 'error').mockImplementation((...args) => {
      caughtErrors.push(args)
    })

    const detailView = mount(VideoDetailView, {
      props: {
        videoId: 'video-1',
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
        config: {
          errorHandler: (err) => {
            caughtErrors.push(err)
          },
        },
      },
      attachTo: document.body,
    })
    await flushPromises()

    expect(caughtErrors).toHaveLength(0)
    expect(consoleErrorSpy).not.toHaveBeenCalled()
    const selectedTab = detailView.get('[role="tab"][aria-selected="true"]')
    expect(selectedTab.text()).toContain('评论')
    expect(detailView.find('.comment-section').exists()).toBe(true)
    detailView.unmount()
  })
})
