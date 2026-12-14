import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { nextTick } from 'vue'
import { createMemoryHistory, createRouter } from 'vue-router'
import { flushPromises, mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { useAppBootstrap } from '@/app/bootstrap/useAppBootstrap'
import PageFrame from '@/components/app-shell/PageFrame.vue'
import BiliEmotePicker from '@/components/comments/BiliEmotePicker.vue'
import VideoDetailView from '@/pages/video-detail/components/VideoDetailView.vue'
import type { VideoDetailViewModel } from '@/pages/video-detail/types'
import { SERVICES_KEY } from '@/services/context'
import { NativeServices } from '@/services/NativeServices'
import { useEmotesStore } from '@/stores/emotes'
import WatchQueuePanel from '@/components/video/WatchQueuePanel.vue'
import { usePlayerStore } from '@/stores/player'
import { useSettingsStore } from '@/stores/settings'
import type { CommentModel } from '@/types/comments'
import { mockWebPipeline } from '@test/mockWebPipeline'
import { MockNativeTransport } from '@test/MockNativeTransport'

function mockMatchMedia(matchesDesktop: boolean) {
  return vi.fn().mockImplementation((query: string) => ({
    matches: query.includes('min-width: 1000px') ? matchesDesktop : false,
    media: query,
    onchange: null,
    addEventListener: vi.fn(),
    removeEventListener: vi.fn(),
    addListener: vi.fn(),
    removeListener: vi.fn(),
    dispatchEvent: vi.fn(),
  }))
}

function makeDetail(overrides: Partial<VideoDetailViewModel> = {}): VideoDetailViewModel {
  return {
    videoId: 'video-scroll-1',
    bvid: 'BV1scroll001',
    aid: 200_001,
    title: 'Watch Page 滚动契约回归测试视频',
    coverUrl: 'https://example.com/cover.jpg',
    authorId: 'up-100',
    authorName: '声学实验室',
    authorAvatar: '',
    plays: 12_345,
    danmakuCount: 88,
    pubdate: 1_700_000_000,
    durationLabel: '04:20',
    tone: 'neutral',
    description: '一段包含多个时间戳 01:20 的测试简介。',
    partCountLabel: '共 2 P',
    multipart: true,
    parts: [
      { partId: 'p1', label: '第一部分', durationLabel: '02:10' },
      { partId: 'p2', label: '第二部分', durationLabel: '02:10' },
    ],
    stats: { view: 12_345, like: 120, coin: 30, favorite: 45, reply: 9_200, danmaku: 88, share: 10 },
    relation: { liked: false, coined: 0, favorited: false, following: false },
    staff: [
      { mid: 'up-100', name: '声学实验室', title: 'UP主', avatarUrl: '', follower: 1000 },
      { mid: 'up-101', name: '混音师小李', title: '混音', avatarUrl: '', follower: 500 },
    ],
    ...overrides,
  }
}

function makeComment(rpid: number, message: string): CommentModel {
  return {
    rpid,
    root: 0,
    parent: 0,
    memberMid: '20002',
    memberName: `听众${rpid}`,
    memberAvatar: '',
    memberLevel: 5,
    isUp: false,
    isPinned: false,
    emotes: {},
    pictures: [],
    likeCount: 18,
    liked: false,
    replyCount: 0,
    ctime: Math.floor(Date.now() / 1000) - 120,
    location: null,
    repliesPreview: [],
    message,
  }
}

async function createContext(initialPath = '/video/video-scroll-1') {
  const pinia = createPinia()
  setActivePinia(pinia)
  const transport = new MockNativeTransport({ jobTickMs: 1 })
  const services = new NativeServices(transport, mockWebPipeline)
  await useAppBootstrap(services).start()
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: '/', component: { template: '<div />' } },
      { path: '/video/:videoId', component: { template: '<div />' } },
    ],
  })
  await router.push(initialPath)
  await router.isReady()
  return { pinia, services, router }
}

describe('Watch Page P0 Architecture & Explicit Scroll Surface Contract', () => {
  afterEach(() => {
    vi.unstubAllGlobals()
    vi.restoreAllMocks()
    document.body.innerHTML = ''
  })

  it('removes .media-sticky-shell::before curtain permanently and enforces z-index hierarchy tokens', () => {
    const viewPath = resolve(process.cwd(), 'src/pages/video-detail/components/VideoDetailView.vue')
    const source = readFileSync(viewPath, 'utf8')
    expect(source).not.toMatch(/\.media-sticky-shell::?before/)
    expect(source).toContain('z-index: var(--z-page-chrome, 25)')
    expect(source).toContain('z-index: var(--z-sticky-media, 10)')
    expect(source).not.toMatch(/\.scrollIntoView\s*\(/)
  })

  it('PageFrame omits data-scroll-surface for watchPage and immersive pages, and sets data-scroll-surface="y" for normal pages', async () => {
    const { pinia, router } = await createContext('/')

    const normalFrame = mount(PageFrame, {
      props: { watchPage: false, immersive: false },
      slots: { default: '<div class="content">Home</div>' },
      global: { plugins: [pinia, router] },
    })
    expect(normalFrame.get('.page-frame').attributes('data-scroll-surface')).toBe('y')
    normalFrame.unmount()

    const watchFrame = mount(PageFrame, {
      props: { watchPage: true, wide: true },
      slots: { default: '<div class="content">Watch</div>' },
      global: { plugins: [pinia, router] },
    })
    expect(watchFrame.get('.page-frame').classes()).toContain('is-watch-page')
    expect(watchFrame.get('.page-frame').attributes('data-scroll-surface')).toBeUndefined()
    watchFrame.unmount()

    const immersiveFrame = mount(PageFrame, {
      props: { immersive: true },
      slots: { default: '<div class="content">Player</div>' },
      global: { plugins: [pinia, router] },
    })
    expect(immersiveFrame.get('.page-frame').classes()).toContain('is-immersive')
    expect(immersiveFrame.get('.page-frame').attributes('data-scroll-surface')).toBeUndefined()
    immersiveFrame.unmount()
  })

  it('annotates every Desktop Watch Page scroll surface explicitly and preserves mediaTransition anchor + error scroll surface', async () => {
    vi.stubGlobal('matchMedia', mockMatchMedia(true))
    const { pinia, services, router } = await createContext()
    const settingsStore = useSettingsStore(pinia)
    settingsStore.setSwitch('showComments', true)
    settingsStore.setSwitch('showRelated', true)
    settingsStore.setSwitch('showSubtitles', true)

    vi.spyOn(services.comments, 'list').mockResolvedValue({
      aid: 200_001,
      oidStr: '200001',
      replyType: 1,
      total: 1,
      next: 1,
      nextOffset: null,
      isEnd: true,
      pinned: null,
      items: [makeComment(9001, '桌面端测试评论')],
    })

    const wrapper = mount(VideoDetailView, {
      props: {
        videoId: 'video-scroll-1',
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
      },
      attachTo: document.body,
    })
    await flushPromises()

    // Pinned top back bar exists outside any scroll container
    const topbar = wrapper.get('.detail-topbar')
    expect(topbar.find('button[aria-label="返回上一页"]').exists()).toBe(true)
    expect(topbar.element.closest('[data-scroll-surface]')).toBeNull()

    // mediaTransition anchor intact and unnested from scroll surfaces
    const mediaEntry = wrapper.get('.media-entry')
    expect(mediaEntry.attributes('data-media-key')).toBe('video-scroll-1')
    expect(mediaEntry.attributes('data-media-kind')).toBe('detail')
    expect(mediaEntry.element.closest('[data-scroll-surface]')).toBeNull()

    // Explicit desktop scroll surfaces
    expect(wrapper.get('.watch-main-scroll').attributes('data-scroll-surface')).toBe('y')
    expect(wrapper.get('.watch-side-scroll').attributes('data-scroll-surface')).toBe('y')
    expect(wrapper.get('.composer-input').attributes('data-scroll-surface')).toBe('y')
    expect(wrapper.get('.side-tab-bar').attributes('data-scroll-surface')).toBe('x')
    expect(wrapper.get('[data-testid="video-staff-strip"]').attributes('data-scroll-surface')).toBe('x')

    // Non-scrolling layout rail must NOT carry data-scroll-surface
    expect(wrapper.get('aside.watch-side').attributes('data-scroll-surface')).toBeUndefined()

    // Video change resets scrollTop on desktop scroll surfaces
    const mainScrollEl = wrapper.get('.watch-main-scroll').element as HTMLElement
    const sideScrollEl = wrapper.get('.watch-side-scroll').element as HTMLElement
    mainScrollEl.scrollTop = 260
    sideScrollEl.scrollTop = 410
    await wrapper.setProps({
      videoId: 'video-scroll-2',
      detail: makeDetail({ videoId: 'video-scroll-2', bvid: 'BV1scroll002', aid: 200_002 }),
    })
    await flushPromises()
    expect(mainScrollEl.scrollTop).toBe(0)
    expect(sideScrollEl.scrollTop).toBe(0)

    // Error state wraps error card inside an explicit y scroll surface
    await wrapper.setProps({ status: 'error' })
    await flushPromises()
    expect(wrapper.get('.detail-error-scroll').attributes('data-scroll-surface')).toBe('y')
    expect(wrapper.find('[data-testid="detail-error-card"]').exists()).toBe(true)

    wrapper.unmount()
  })

  it('keeps Mobile Watch Page back bar & video pinned, renders title/interact inside info tab, and saves/restores .mobile-tab-panel scroll without touching .page-frame', async () => {
    vi.stubGlobal('matchMedia', mockMatchMedia(false))
    const { pinia, services, router } = await createContext()
    const settingsStore = useSettingsStore(pinia)
    settingsStore.setSwitch('showComments', true)
    settingsStore.setSwitch('showRelated', true)

    vi.spyOn(services.comments, 'list').mockResolvedValue({
      aid: 200_001,
      oidStr: '200001',
      replyType: 1,
      total: 1,
      next: 1,
      nextOffset: null,
      isEnd: true,
      pinned: null,
      items: [makeComment(9101, '移动端测试评论')],
    })

    const wrapper = mount(PageFrame, {
      props: { watchPage: true, wide: true },
      slots: {
        default: () => null,
      },
      global: { plugins: [pinia, router] },
    })
    wrapper.unmount()

    const detailWrapper = mount(VideoDetailView, {
      props: {
        videoId: 'video-scroll-1',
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
      },
      attachTo: document.body,
    })
    await flushPromises()

    const panel = detailWrapper.get('.mobile-tab-panel')
    expect(panel.attributes('data-scroll-surface')).toBe('y')
    expect(panel.find('h1.video-title').exists()).toBe(true)
    expect(panel.find('[data-testid="video-staff-strip"]').attributes('data-scroll-surface')).toBe('x')

    // Simulate scrolling info tab, switching to comments, and switching back
    const panelEl = panel.element as HTMLElement
    Object.defineProperty(panelEl, 'scrollHeight', { configurable: true, value: 1200 })
    Object.defineProperty(panelEl, 'clientHeight', { configurable: true, value: 400 })
    panelEl.scrollTop = 320

    const tabs = detailWrapper.findAll('.mobile-tab-bar button[role="tab"]')
    const commentsTab = tabs.find((b) => b.text().includes('评论'))!
    const infoTab = tabs.find((b) => b.text().includes('简介'))!

    await commentsTab.trigger('click')
    await flushPromises()
    expect(panelEl.scrollTop).toBe(0)
    expect(panel.find('.comment-section').exists()).toBe(true)

    // Scroll comments tab, switch back to info -> restores 320
    panelEl.scrollTop = 180
    await infoTab.trigger('click')
    await flushPromises()
    expect(panelEl.scrollTop).toBe(320)

    // Switch back to comments -> restores 180
    await commentsTab.trigger('click')
    await flushPromises()
    expect(panelEl.scrollTop).toBe(180)

    detailWrapper.unmount()
  })

  it('Comment reply open scrolls ONLY .watch-side-scroll and NEVER mutates .watch-side or .page-frame or calls native scrollIntoView', async () => {
    vi.stubGlobal('matchMedia', mockMatchMedia(true))
    const { pinia, services, router } = await createContext()
    const settingsStore = useSettingsStore(pinia)
    settingsStore.setSwitch('showComments', true)

    vi.spyOn(services.comments, 'list').mockResolvedValue({
      aid: 200_001,
      oidStr: '200001',
      replyType: 1,
      total: 1,
      next: 1,
      nextOffset: null,
      isEnd: true,
      pinned: null,
      items: [makeComment(9501, '点击回复测试不会拉动外层容器')],
    })

    if (!HTMLElement.prototype.scrollIntoView) {
      HTMLElement.prototype.scrollIntoView = vi.fn()
    }
    const rawScrollIntoViewSpy = vi.spyOn(HTMLElement.prototype, 'scrollIntoView').mockImplementation(() => {})

    const pageFrame = document.createElement('div')
    pageFrame.className = 'page-frame is-watch-page'
    pageFrame.style.overflow = 'clip'
    Object.defineProperty(pageFrame, 'clientHeight', { configurable: true, value: 800 })
    Object.defineProperty(pageFrame, 'scrollHeight', { configurable: true, value: 1600 })
    pageFrame.scrollTop = 0
    document.body.appendChild(pageFrame)

    const wrapper = mount(VideoDetailView, {
      props: {
        videoId: 'video-scroll-1',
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
      },
      attachTo: pageFrame,
    })
    await flushPromises()

    const watchSideEl = wrapper.get('aside.watch-side').element as HTMLElement
    watchSideEl.style.overflow = 'clip'
    Object.defineProperty(watchSideEl, 'clientHeight', { configurable: true, value: 600 })
    Object.defineProperty(watchSideEl, 'scrollHeight', { configurable: true, value: 1400 })
    watchSideEl.scrollTop = 0

    const sideScrollEl = wrapper.get('.watch-side-scroll').element as HTMLElement
    sideScrollEl.style.overflowY = 'auto'
    sideScrollEl.style.overflowX = 'clip'
    Object.defineProperty(sideScrollEl, 'clientHeight', { configurable: true, value: 300 })
    Object.defineProperty(sideScrollEl, 'scrollHeight', { configurable: true, value: 1200 })
    sideScrollEl.scrollTop = 0

    const origRect = HTMLElement.prototype.getBoundingClientRect
    vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockImplementation(function (this: HTMLElement) {
      if (this === sideScrollEl) {
        return { top: 100, bottom: 400, left: 900, right: 1280, width: 380, height: 300, x: 900, y: 100, toJSON: () => ({}) } as DOMRect
      }
      if (this.classList.contains('reply-composer')) {
        return { top: 620, bottom: 720, left: 910, right: 1260, width: 350, height: 100, x: 910, y: 620, toJSON: () => ({}) } as DOMRect
      }
      return origRect.call(this)
    })

    const replyBtn = wrapper.get('button[aria-label="回复评论"]')
    await replyBtn.trigger('click')
    await nextTick()
    await flushPromises()

    expect(rawScrollIntoViewSpy).not.toHaveBeenCalled()
    expect(sideScrollEl.scrollTop).toBeGreaterThan(0)
    expect(watchSideEl.scrollTop).toBe(0)
    expect(pageFrame.scrollTop).toBe(0)

    wrapper.unmount()
  })

  it('BiliEmotePicker annotates all vertical and horizontal scroll surfaces explicitly', async () => {
    const { pinia, services } = await createContext()
    const emotesStore = useEmotesStore(pinia)
    vi.spyOn(services.comments, 'emotePanel').mockResolvedValue({
      business: 'reply',
      packages: [
        {
          id: 1,
          name: '小黄脸',
          packageType: 1,
          iconUrl: null,
          emotes: [
            { id: 10, text: '[doge]', url: 'https://example.com/doge.png', size: 1, isText: false },
          ],
        },
      ],
    })
    emotesStore.packages = [
      {
        id: 1,
        name: '小黄脸',
        packageType: 1,
        iconUrl: null,
        emotes: [
          { id: 10, text: '[doge]', url: 'https://example.com/doge.png', size: 1, isText: false },
        ],
      },
    ]
    emotesStore.status = 'ready'
    emotesStore.selectedPackageId = 1

    const picker = mount(BiliEmotePicker, {
      global: {
        plugins: [pinia],
        provide: { [SERVICES_KEY as symbol]: services },
      },
    })
    await flushPromises()

    expect(picker.get('.emote-grid-scroll').attributes('data-scroll-surface')).toBe('y')
    expect(picker.get('.emote-pkg-bar').attributes('data-scroll-surface')).toBe('x')
    picker.unmount()
  })

  it('UXA-01/UXA-05/UXA-10: WatchQueuePanel lists flow inline without nested y scroll traps and left-align chapters', () => {
    const panelPath = resolve(process.cwd(), 'src/components/video/WatchQueuePanel.vue')
    const source = readFileSync(panelPath, 'utf8')
    expect(source).not.toMatch(/data-scroll-surface="y"/)
    expect(source).toMatch(/\.season-list,\s*\.parts-list,\s*\.chapters-list,\s*\.queue-list\s*\{[\s\S]*?max-height:\s*none;[\s\S]*?overflow-y:\s*visible;[\s\S]*?overscroll-behavior:\s*auto;/)
    expect(source).toMatch(/\.chapter-select\s*\{[\s\S]*?justify-content:\s*flex-start;/)
  })

  it('UXA-02: auto-scrolls active Ep 20 into closest parent scroll surface on Desktop and Mobile without calling native scrollIntoView', async () => {
    const episodes = Array.from({ length: 24 }, (_, idx) => ({
      epId: 1000 + idx + 1,
      aid: 2000 + idx + 1,
      cid: 3000 + idx + 1,
      videoId: `ep${1000 + idx + 1}`,
      partId: String(3000 + idx + 1),
      title: `第${idx + 1}集 章节标题`,
      durationMs: 1_440_000,
      coverId: '',
      isPgc: true,
    }))
    const season = {
      seasonId: 99,
      title: '测试番剧',
      coverId: '',
      epCount: 24,
      sections: [{ sectionId: 1, title: '正片', episodes }],
    }

    if (!HTMLElement.prototype.scrollIntoView) {
      HTMLElement.prototype.scrollIntoView = vi.fn()
    }
    const rawScrollIntoViewSpy = vi.spyOn(HTMLElement.prototype, 'scrollIntoView').mockImplementation(() => {})

    // Standalone parent scroll surface (mirrors .watch-side-scroll / .mobile-tab-panel)
    const { pinia, services } = await createContext('/video/ep1020')
    const outerSurface = document.createElement('div')
    outerSurface.setAttribute('data-scroll-surface', 'y')
    outerSurface.style.overflowY = 'auto'
    outerSurface.style.overflowX = 'clip'
    Object.defineProperty(outerSurface, 'clientHeight', { configurable: true, value: 360 })
    Object.defineProperty(outerSurface, 'scrollHeight', { configurable: true, value: 1400 })
    outerSurface.scrollTop = 0
    document.body.appendChild(outerSurface)

    const origRect = HTMLElement.prototype.getBoundingClientRect
    vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockImplementation(function (this: HTMLElement) {
      if (this === outerSurface) {
        return { top: 100, bottom: 460, left: 0, right: 360, width: 360, height: 360, x: 0, y: 100, toJSON: () => ({}) } as DOMRect
      }
      if (this.classList.contains('season-row') && this.classList.contains('active')) {
        return { top: 960, bottom: 1004, left: 0, right: 340, width: 340, height: 44, x: 0, y: 960, toJSON: () => ({}) } as DOMRect
      }
      return origRect.call(this)
    })

    const wqp = mount(WatchQueuePanel, {
      props: {
        videoId: 'ep1020',
        activePgcEpId: 1020,
        isPgc: true,
        parts: [{ partId: '3020', label: '第20集', durationLabel: '24:00' }],
        season,
      },
      global: {
        plugins: [pinia],
        provide: { [SERVICES_KEY as symbol]: services },
      },
      attachTo: outerSurface,
    })
    await nextTick()
    await flushPromises()

    expect(wqp.get('.season-list').attributes('data-scroll-surface')).toBeUndefined()
    expect(rawScrollIntoViewSpy).not.toHaveBeenCalled()
    expect(outerSurface.scrollTop).toBeGreaterThan(500)
    wqp.unmount()

    // Mobile Watch Page: tapping 选集 tab scrolls .mobile-tab-panel to Ep 20 cleanly
    vi.stubGlobal('matchMedia', mockMatchMedia(false))
    const mobileCtx = await createContext('/video/ep1020')
    const mobileWrapper = mount(VideoDetailView, {
      props: {
        videoId: 'ep1020',
        status: 'ready',
        detail: makeDetail({
          videoId: 'ep1020',
          season,
          pgc: {
            epId: 1020,
            seasonId: 99,
            mediaId: 9901,
            seasonTitle: '测试番剧',
            seasonType: 1,
            epTitle: '第20集',
            badge: null,
            publishStatus: '已完结',
            ratingScore: null,
            following: false,
            isPreview: false,
            canInteract: true,
            followStatus: null,
            seasons: [],
          },
        }),
        favoriteDialogOpen: false,
        favoriteFolders: [],
        alreadyFavorite: false,
        related: [],
        relatedStatus: 'ready',
        activePartId: '3020',
      },
      global: {
        plugins: [mobileCtx.pinia, mobileCtx.router],
        provide: { [SERVICES_KEY as symbol]: mobileCtx.services },
      },
      attachTo: document.body,
    })
    await flushPromises()

    const mobilePanel = mobileWrapper.get('[data-testid="mobile-tab-panel"]').element as HTMLElement
    mobilePanel.style.overflowY = 'auto'
    mobilePanel.style.overflowX = 'clip'
    Object.defineProperty(mobilePanel, 'clientHeight', { configurable: true, value: 360 })
    Object.defineProperty(mobilePanel, 'scrollHeight', { configurable: true, value: 1400 })
    mobilePanel.scrollTop = 0

    vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockImplementation(function (this: HTMLElement) {
      if (this === mobilePanel) {
        return { top: 300, bottom: 660, left: 0, right: 390, width: 390, height: 360, x: 0, y: 300, toJSON: () => ({}) } as DOMRect
      }
      if (this.classList.contains('season-row') && this.classList.contains('active')) {
        return { top: 1120, bottom: 1168, left: 0, right: 370, width: 370, height: 48, x: 0, y: 1120, toJSON: () => ({}) } as DOMRect
      }
      return origRect.call(this)
    })

    const queueTabBtn = mobileWrapper.findAll('[role="tab"]').find((btn) => btn.text().includes('选集'))
    expect(queueTabBtn).toBeDefined()
    await queueTabBtn!.trigger('click')
    await nextTick()
    await flushPromises()

    expect(rawScrollIntoViewSpy).not.toHaveBeenCalled()
    expect(mobilePanel.scrollTop).toBeGreaterThan(400)
    mobileWrapper.unmount()
  })

  it('UXA-13b & UXA-14: enforces 2.75rem touch target on mobile .detail-topbar .back and sets data-media-live only when docked & playing', async () => {
    const viewPath = resolve(process.cwd(), 'src/pages/video-detail/components/VideoDetailView.vue')
    const source = readFileSync(viewPath, 'utf8')
    expect(source).toMatch(/@media \(max-width: 600px\), \(pointer: coarse\) \{[\s\S]*?\.detail-topbar \.back \{[\s\S]*?min-height:\s*2\.75rem;/)

    vi.stubGlobal('matchMedia', mockMatchMedia(true))
    const { pinia, services, router } = await createContext()
    const playerStore = usePlayerStore(pinia)
    playerStore.replace({
      sessionId: 'sess-1',
      videoId: 'video-scroll-1',
      partId: 'p1',
      title: 'Test',
      authorName: 'Author',
      durationMs: 60_000,
      positionMs: 10_000,
      playing: true,
      quality: 80,
    })

    const wrapper = mount(VideoDetailView, {
      props: {
        videoId: 'video-scroll-1',
        status: 'ready',
        docked: true,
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
      },
      attachTo: document.body,
    })
    await flushPromises()

    expect(wrapper.get('.media-entry').attributes('data-media-live')).toBe('true')

    // Paused -> data-media-live omitted
    playerStore.session!.playing = false
    await nextTick()
    expect(wrapper.get('.media-entry').attributes('data-media-live')).toBeUndefined()

    // Playing but undocked -> data-media-live omitted
    playerStore.session!.playing = true
    await wrapper.setProps({ docked: false })
    await nextTick()
    expect(wrapper.get('.media-entry').attributes('data-media-live')).toBeUndefined()

    wrapper.unmount()
  })
})
