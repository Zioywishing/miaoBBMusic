import { flushPromises, mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { createMemoryHistory, createRouter } from 'vue-router'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { useAppBootstrap } from '@/app/bootstrap/useAppBootstrap'
import CommentSection from '@/components/comments/CommentSection.vue'
import RelatedVideosList from '@/components/video/RelatedVideosList.vue'
import VideoInteractBar from '@/components/video/VideoInteractBar.vue'
import WatchQueuePanel from '@/components/video/WatchQueuePanel.vue'
import { useFavoritesPage } from '@/pages/favorites/hooks/useFavoritesPage'
import VideoDetailView from '@/pages/video-detail/components/VideoDetailView.vue'
import { useVideoDetailPage } from '@/pages/video-detail/hooks/useVideoDetailPage'
import { NativeServices } from '@/services/NativeServices'
import { SERVICES_KEY } from '@/services/context'
import { useAuthStore } from '@/stores/auth'
import { useHistoryStore } from '@/stores/history'
import { useMediaStore } from '@/stores/media'
import { useQueueStore } from '@/stores/queue'
import { AppError } from '@/types/app'
import { MockNativeTransport, mockVideoFixtures } from '@test/MockNativeTransport'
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

async function createTestContext() {
  const pinia = createPinia()
  setActivePinia(pinia)
  const services = new NativeServices(new MockNativeTransport({ jobTickMs: 1 }), mockWebPipeline)
  await useAppBootstrap(services).start()
  const router = createTestRouter()
  await router.push('/video/video-1')
  await router.isReady()
  return { pinia, services, router }
}

describe('CommentSection and Watch Page editorial components', () => {
  beforeEach(() => {
    vi.restoreAllMocks()
  })

  afterEach(() => {
    document.body.innerHTML = ''
  })

  it('renders comments safely without v-html, parses emotes/mentions/timestamps, and emits seek on timestamp click', async () => {
    const { pinia, services, router } = await createTestContext()
    const originalList = services.comments.list
    vi.spyOn(services.comments, 'list').mockImplementation(async (params) => {
      const page = await originalList(params)
      page.items[0]!.message = '高能 02:05 <script>alert(1)</script><img src=x onerror=alert(1)>'
      return page
    })

    const wrapper = mount(CommentSection, {
      props: { videoId: 'video-1', aid: 100_001 },
      global: {
        plugins: [pinia, router],
        provide: { [SERVICES_KEY as symbol]: services },
      },
      attachTo: document.body,
    })

    await flushPromises()

    expect(wrapper.text()).toContain('评论 3')
    expect(wrapper.text()).toContain('UP')
    expect(wrapper.text()).toContain('置顶')
    expect(wrapper.text()).toContain('LV6')
    expect(wrapper.text()).toContain('IP属地：北京')

    // Emote image rendered safely from structured emote map
    const emoteImg = wrapper.find('img.seg-emote')
    expect(emoteImg.exists()).toBe(true)
    expect(emoteImg.attributes('alt')).toBe('[doge]')

    // Mention rendered as styled span
    expect(wrapper.find('.seg-mention').text()).toBe('@乐迷小安')

    // Untrusted HTML in comment text must stay escaped text, never injected elements
    expect(wrapper.find('script').exists()).toBe(false)
    expect(wrapper.find('img[src="x"]').exists()).toBe(false)
    expect(wrapper.text()).toContain('<script>alert(1)</script>')

    // Timestamp click emits seek with exact ms (01:23 -> 83000ms)
    const timestampButtons = wrapper.findAll('button.timestamp-jump')
    expect(timestampButtons.length).toBeGreaterThanOrEqual(2)
    expect(timestampButtons[0]!.text()).toBe('01:23')
    await timestampButtons[0]!.trigger('click')
    expect(wrapper.emitted('seek')).toEqual([[83_000]])

    wrapper.unmount()
  })

  it('toggles comment like optimistically and rolls back cleanly on error', async () => {
    const { pinia, services, router } = await createTestContext()
    let rejectLike!: (error: Error) => void
    let resolveLike!: (value: { rpid: number; liked: boolean }) => void

    const likeSpy = vi
      .spyOn(services.comments, 'like')
      .mockImplementationOnce(
        () =>
          new Promise((resolve) => {
            resolveLike = resolve
          }),
      )
      .mockImplementationOnce(
        () =>
          new Promise((_resolve, reject) => {
            rejectLike = reject
          }),
      )

    const wrapper = mount(CommentSection, {
      props: { videoId: 'video-1', aid: 100_001 },
      global: {
        plugins: [pinia, router],
        provide: { [SERVICES_KEY as symbol]: services },
      },
      attachTo: document.body,
    })

    await flushPromises()

    const firstLikeBtn = wrapper.findAll('button[aria-label*="点赞评论"]')[0]!
    expect(firstLikeBtn.text()).toContain('320')
    expect(firstLikeBtn.attributes('aria-pressed')).toBe('false')

    // Optimistic update happens immediately before network settles
    await firstLikeBtn.trigger('click')
    expect(firstLikeBtn.attributes('aria-pressed')).toBe('true')
    expect(firstLikeBtn.text()).toContain('321')
    expect(likeSpy).toHaveBeenCalledWith({
      videoId: 'video-1',
      aid: 100_001,
      rpid: 10_000_101,
      liked: true,
    })

    resolveLike({ rpid: 10_000_101, liked: true })
    await flushPromises()
    expect(firstLikeBtn.text()).toContain('321')

    // Second toggle (unlike) fails and rolls back
    await firstLikeBtn.trigger('click')
    expect(firstLikeBtn.attributes('aria-pressed')).toBe('false')
    expect(firstLikeBtn.text()).toContain('320')

    rejectLike(new AppError('NETWORK_ERROR', true))
    await flushPromises()
    expect(firstLikeBtn.attributes('aria-pressed')).toBe('true')
    expect(firstLikeBtn.text()).toContain('321')
    expect(wrapper.text()).toContain('点赞操作失败')

    wrapper.unmount()
  })

  it('expands bottom-hairline composer on focus-within or draft content, posts comments/replies, and switches sort tabs', async () => {
    const { pinia, services, router } = await createTestContext()
    const listSpy = vi.spyOn(services.comments, 'list')
    const postSpy = vi.spyOn(services.comments, 'post')
    const repliesSpy = vi.spyOn(services.comments, 'replies')

    const wrapper = mount(CommentSection, {
      props: { videoId: 'video-1', aid: 100_001 },
      global: {
        plugins: [pinia, router],
        provide: { [SERVICES_KEY as symbol]: services },
      },
      attachTo: document.body,
    })

    await flushPromises()

    // UXO #3: Composer starts collapsed, expands on focusin and stays expanded when focusing submit or holding draft text
    const form = wrapper.get('form.composer')
    const composer = wrapper.get('textarea[aria-label="发表评论"]')
    expect(form.classes()).not.toContain('is-expanded')

    await composer.trigger('focusin')
    expect(form.classes()).toContain('is-expanded')

    // Moving focus to emoji popover button inside form keeps composer expanded
    const emojiTrigger = wrapper.get('button[aria-label="选择表情"]')
    await form.trigger('focusout', { relatedTarget: emojiTrigger.element })
    expect(form.classes()).toContain('is-expanded')

    await emojiTrigger.trigger('click')
    const emojiButtons = wrapper.findAll('button.emoji-option')
    expect(emojiButtons.length).toBeGreaterThan(0)
    await emojiButtons[0]!.trigger('click')

    expect((composer.element as HTMLTextAreaElement).value).toBe('[doge]')
    // Even after focus leaves form, non-empty draft keeps composer expanded
    await form.trigger('focusout', { relatedTarget: document.body })
    expect(form.classes()).toContain('has-content')
    expect(form.classes()).toContain('is-expanded')

    await composer.setValue('[doge] 这场现场太顶了')
    await form.trigger('submit')
    await flushPromises()

    expect(postSpy).toHaveBeenCalledWith({
      videoId: 'video-1',
      aid: 100_001,
      message: '[doge] 这场现场太顶了',
    })
    expect(wrapper.text()).toContain('[doge] 这场现场太顶了')
    expect(wrapper.text()).toContain('评论 4')

    // Inline reply posting on pinned root comment
    const replyButtons = wrapper.findAll('button[aria-label="回复评论"]')
    await replyButtons[0]!.trigger('click')
    const replyInput = wrapper.get('textarea.reply-textarea')
    await replyInput.setValue('完全同意，副歌太稳了')
    await wrapper.get('form.reply-composer').trigger('submit')
    await flushPromises()

    expect(postSpy).toHaveBeenLastCalledWith({
      videoId: 'video-1',
      aid: 100_001,
      message: '完全同意，副歌太稳了',
      root: 10_000_101,
      parent: 10_000_101,
    })
    expect(wrapper.text()).toContain('完全同意，副歌太稳了')

    // Expand sub-replies and collapse
    const expandBtn = wrapper.get('button.sub-toggle-btn')
    expect(expandBtn.text()).toContain('查看全部')
    await expandBtn.trigger('click')
    await flushPromises()
    expect(repliesSpy).toHaveBeenCalledWith({
      videoId: 'video-1',
      aid: 100_001,
      root: 10_000_101,
      page: 1,
      pageSize: 10,
    })
    const collapseBtn = wrapper
      .findAll('button.sub-toggle-btn')
      .find((btn) => btn.text().includes('收起'))
    expect(collapseBtn).toBeTruthy()
    await collapseBtn!.trigger('click')

    // Switch sort from hot -> time via borderless editorial underline tabs
    const sortButtons = wrapper.findAll('.sort-tabs button[role="tab"]')
    expect(sortButtons.map((btn) => btn.text())).toEqual(['按热度', '按时间'])
    await sortButtons[1]!.trigger('click')
    await flushPromises()

    expect(listSpy).toHaveBeenLastCalledWith(
      expect.objectContaining({
        videoId: 'video-1',
        sort: 'time',
      }),
    )

    wrapper.unmount()
  })

  it('prompts unauthenticated visitors to log in instead of posting or liking comments', async () => {
    const { pinia, services, router } = await createTestContext()
    useAuthStore().replace('anonymous', null)
    const likeSpy = vi.spyOn(services.comments, 'like')

    const wrapper = mount(CommentSection, {
      props: { videoId: 'video-1', aid: 100_001 },
      global: {
        plugins: [pinia, router],
        provide: { [SERVICES_KEY as symbol]: services },
      },
      attachTo: document.body,
    })

    await flushPromises()

    expect(wrapper.find('textarea[aria-label="发表评论"]').exists()).toBe(false)
    expect(wrapper.text()).toContain('登录后即可发表评论、点赞和回复')

    const firstLikeBtn = wrapper.findAll('button[aria-label*="点赞评论"]')[0]!
    await firstLikeBtn.trigger('click')
    expect(likeSpy).not.toHaveBeenCalled()

    await wrapper.get('.login-prompt button').trigger('click')
    await flushPromises()
    expect(router.currentRoute.value.path).toBe('/login')

    wrapper.unmount()
  })

  it('handles VideoInteractBar borderless actions, inline BV copy, enqueue, triple, follow, and AUTH_REQUIRED prompt', async () => {
    const { pinia, services, router } = await createTestContext()
    const interactSpy = vi.spyOn(services.catalog, 'interact')
    const writeText = vi.fn().mockResolvedValue(undefined)
    Object.defineProperty(navigator, 'clipboard', {
      value: { writeText },
      configurable: true,
    })

    const wrapper = mount(VideoInteractBar, {
      props: {
        videoId: 'video-1',
        bvid: 'BV1MOCK001',
        authorId: '10001',
        authorName: '音乐现场',
        authorAvatar: 'mock-avatar-1',
        plays: 125_000,
        danmakuCount: 560,
        pubdate: 1_710_000_000,
        stats: { view: 125_000, like: 99, coin: 20, favorite: 30, reply: 3, danmaku: 560, share: 10 },
        relation: { liked: false, coined: 0, favorited: false, following: false },
        alreadyFavorite: false,
      },
      global: {
        plugins: [pinia, router],
        provide: { [SERVICES_KEY as symbol]: services },
      },
      attachTo: document.body,
    })

    expect(wrapper.text()).toContain('12.5万播放')
    expect(wrapper.text()).toContain('560弹幕')
    expect(wrapper.text()).toContain('BV1MOCK001')

    // UXO #6: Inline BV copy button
    const bvidBtn = wrapper.get('button.bvid-copy-btn')
    await bvidBtn.trigger('click')
    await flushPromises()
    expect(writeText).toHaveBeenCalledWith('BV1MOCK001')
    expect(bvidBtn.text()).toContain('已复制')

    // Add to queue action
    await wrapper.get('button[aria-label="加入队列"]').trigger('click')
    expect(wrapper.emitted('addQueue')).toHaveLength(1)

    // Optimistic like
    const likeBtn = wrapper.get('button[aria-label="点赞"]')
    await likeBtn.trigger('click')
    expect(likeBtn.attributes('aria-pressed')).toBe('true')
    expect(likeBtn.text()).toContain('100')
    await flushPromises()
    expect(interactSpy).toHaveBeenCalledWith({ videoId: 'video-1', action: 'like' })

    // Triple
    const tripleBtn = wrapper.get('button[aria-label="一键三连"]')
    await tripleBtn.trigger('click')
    await flushPromises()
    expect(interactSpy).toHaveBeenCalledWith({ videoId: 'video-1', action: 'triple' })
    expect(tripleBtn.text()).toContain('已三连')

    // AUTH_REQUIRED rolls back follow and shows 去登录
    interactSpy.mockRejectedValueOnce(new AppError('AUTH_REQUIRED', false))
    const followBtn = wrapper.get('button.follow-btn')
    await followBtn.trigger('click')
    await flushPromises()
    expect(followBtn.text()).toContain('关注')
    expect(wrapper.text()).toContain('去登录')

    wrapper.unmount()
  })

  it('seeds MediaStore on related video click and persists autoNext toggle', async () => {
    const { pinia, services, router } = await createTestContext()
    const settingsSpy = vi.spyOn(services.settings, 'update')
    const relatedItem = {
      videoId: mockVideoFixtures[1]!.id,
      bvid: mockVideoFixtures[1]!.bvid,
      title: mockVideoFixtures[1]!.title,
      authorName: mockVideoFixtures[1]!.creator,
      authorId: mockVideoFixtures[1]!.authorId,
      durationMs: mockVideoFixtures[1]!.durationMs,
      plays: mockVideoFixtures[1]!.playCount,
      coverId: mockVideoFixtures[1]!.coverResourceId,
      tone: mockVideoFixtures[1]!.tone,
    }

    const wrapper = mount(RelatedVideosList, {
      props: { items: [relatedItem], status: 'ready' },
      global: {
        plugins: [pinia, router],
        provide: { [SERVICES_KEY as symbol]: services },
      },
      attachTo: document.body,
    })

    const cover = wrapper.get('[data-media-key="video-2"]')
    expect(cover.attributes('data-media-kind')).toBe('preview')
    await wrapper.get('button.cover-trigger').trigger('click')
    expect(useMediaStore().previews['video-2']).toEqual({
      mediaKey: 'video-2',
      title: relatedItem.title,
      authorName: relatedItem.authorName,
      coverUrl: relatedItem.coverId,
    })
    expect(wrapper.emitted('openVideo')).toEqual([[relatedItem]])

    // Auto-next switch persists via settings.update
    const switchInput = wrapper.get('m-switch input')
    await switchInput.setValue(false)
    await flushPromises()
    expect(useQueueStore().autoNext).toBe(false)
    expect(settingsSpy).toHaveBeenCalledWith({ autoNext: false })

    wrapper.unmount()
  })

  it('cycles playMode and manages queue items in borderless WatchQueuePanel', async () => {
    const { pinia, services, router } = await createTestContext()
    const settingsSpy = vi.spyOn(services.settings, 'update')
    const queue = useQueueStore()
    queue.setQueue(
      [
        { videoId: 'video-1', partId: 'p1', title: '歌曲一', authorName: 'UP1', durationMs: 180_000 },
        { videoId: 'video-2', partId: 'p2', title: '歌曲二', authorName: 'UP2', durationMs: 210_000 },
      ],
      0,
    )

    const wrapper = mount(WatchQueuePanel, {
      props: {
        videoId: 'video-1',
        parts: [
          { partId: 'p1', label: 'P1 现场', durationLabel: '3:00' },
          { partId: 'p2', label: 'P2 返场', durationLabel: '3:30' },
        ],
        activePartId: 'p1',
      },
      global: {
        plugins: [pinia, router],
        provide: { [SERVICES_KEY as symbol]: services },
      },
      attachTo: document.body,
    })

    // Switch borderless underline tab from parts to queue
    const tabs = wrapper.findAll('.editorial-tabs button[role="tab"]')
    expect(tabs).toHaveLength(2)
    await tabs[1]!.trigger('click')
    await flushPromises()

    expect(wrapper.text()).toContain('1/2')
    await wrapper.get('button.mode-btn').trigger('click')
    await flushPromises()
    expect(queue.playMode).toBe('loop')
    expect(settingsSpy).toHaveBeenCalledWith({ playMode: 'loop' })

    // Remove second queue item
    const removeButtons = wrapper.findAll('button.remove-btn')
    await removeButtons[1]!.trigger('click')
    expect(queue.items).toHaveLength(1)

    wrapper.unmount()
  })

  it('supports Favorites play-all and enqueue-all and VideoDetail resume banner seek', async () => {
    const { services } = await createTestContext()
    const visited: string[] = []
    const favPage = useFavoritesPage(services, (path) => visited.push(path))
    favPage.actions.selectNode('folder-ktv')

    favPage.actions.enqueueAll()
    expect(useQueueStore().items.map((item) => item.videoId)).toEqual(['video-1', 'video-3'])
    expect(favPage.vm.value.notice).toBe('已加入 2 个视频到播放队列')

    favPage.actions.playAll()
    expect(useQueueStore().currentIndex).toBe(0)
    expect(useMediaStore().previews['video-1']?.title).toBe('晴天 · 现场版')
    expect(visited).toEqual(['/video/video-1'])

    // VideoDetail resume banner from historyStore
    useHistoryStore().setWatchHistory([
      {
        videoId: 'video-1',
        partId: 'video-1-part-1',
        title: '晴天 · 现场版',
        authorName: '音乐现场',
        authorId: '10001',
        coverId: 'mock-cover-1',
        durationMs: 240_000,
        positionMs: 42_000,
        watchedAt: 1_710_100_000,
      },
    ])
    const seekSpy = vi.spyOn(services.player, 'seek').mockResolvedValue(undefined as never)
    const detailPage = useVideoDetailPage(services, 'video-1', () => undefined)
    await detailPage.actions.load()
    await flushPromises()

    expect(detailPage.vm.value.related.length).toBeGreaterThan(0)
    expect(detailPage.vm.value.resumePositionMs).toBe(42_000)
    expect(detailPage.vm.value.resumeLabel).toBe('00:42')

    await detailPage.actions.resumeFromHistory()
    expect(seekSpy).toHaveBeenCalledWith(42_000)
    expect(detailPage.vm.value.resumePositionMs).toBeNull()
  })
})

describe('VideoDetailView layout, lightbox, coin dialog, and 4-tab bar', () => {
  afterEach(() => {
    document.body.innerHTML = ''
    vi.restoreAllMocks()
  })

  it('opens a lightbox modal for comment pictures and submits coin modal choices', async () => {
    if (typeof HTMLDialogElement !== 'undefined' && !HTMLDialogElement.prototype.showModal) {
      HTMLDialogElement.prototype.showModal = function showModal() {
        this.setAttribute('open', '')
      }
    }

    const { pinia, services, router } = await createTestContext()
    const originalList = services.comments.list
    vi.spyOn(services.comments, 'list').mockImplementation(async (params) => {
      const page = await originalList(params)
      page.items[0]!.pictures = ['https://example.com/pic-1.jpg']
      return page
    })

    const commentsView = mount(CommentSection, {
      props: { videoId: 'video-1', aid: 100_001 },
      global: {
        plugins: [pinia, router],
        provide: { [SERVICES_KEY as symbol]: services },
      },
      attachTo: document.body,
    })
    await flushPromises()

    await commentsView.get('button.picture-thumb').trigger('click')
    await flushPromises()
    const lightbox = commentsView.find('img.lightbox-image')
    expect(lightbox.exists()).toBe(true)
    expect(lightbox.attributes('src')).toBe('https://example.com/pic-1.jpg')
    commentsView.unmount()

    const interactSpy = vi.spyOn(services.catalog, 'interact')
    const interactView = mount(VideoInteractBar, {
      props: {
        videoId: 'video-1',
        bvid: 'BV1MOCK001',
        authorId: '10001',
        authorName: '音乐现场',
        stats: { view: 1000, like: 10, coin: 5, favorite: 2, reply: 1, danmaku: 10, share: 0 },
        relation: { liked: false, coined: 0, favorited: false, following: false },
        alreadyFavorite: false,
      },
      global: {
        plugins: [pinia, router],
        provide: { [SERVICES_KEY as symbol]: services },
      },
      attachTo: document.body,
    })

    await interactView.get('button[aria-label="投币"]').trigger('click')
    await flushPromises()
    const coinButtons = interactView.findAll('button.coin-choice')
    expect(coinButtons).toHaveLength(2)
    await coinButtons[1]!.trigger('click')
    await interactView.get('form.coin-dialog').trigger('submit')
    await flushPromises()

    expect(interactSpy).toHaveBeenCalledWith({
      videoId: 'video-1',
      action: 'coin',
      multiply: 2,
      selectLike: true,
    })
    interactView.unmount()
  })

  it('keeps stable 2-column desktop layout with subtitles rail switcher and renders single-row 4-tab mobile layout under 1000px', async () => {
    const { pinia, services, router } = await createTestContext()
    const mockMatchMedia = (matches: boolean) =>
      vi.fn().mockImplementation((query: string) => ({
        matches,
        media: query,
        onchange: null,
        addEventListener: vi.fn(),
        removeEventListener: vi.fn(),
        addListener: vi.fn(),
        removeListener: vi.fn(),
        dispatchEvent: vi.fn(),
      }))

    const baseProps = {
      videoId: 'video-1',
      status: 'ready' as const,
      detail: {
        videoId: 'video-1',
        bvid: 'BV1MOCK001',
        aid: 100_001,
        title: '晴天 · 现场版',
        coverUrl: 'mock-cover-1',
        authorId: '10001',
        authorName: '音乐现场',
        authorAvatar: 'mock-avatar-1',
        plays: 120_000,
        danmakuCount: 560,
        pubdate: 1_710_000_000,
        durationLabel: '4:00',
        tone: 'blue',
        description: '现场版简介内容',
        partCountLabel: '共 2 P',
        multipart: true,
        parts: [
          { partId: 'p1', label: '完整版', durationLabel: '4:00' },
          { partId: 'p2', label: '纯享版', durationLabel: '4:10' },
        ],
        stats: { view: 120_000, like: 500, coin: 200, favorite: 150, reply: 3, danmaku: 560, share: 30 },
        relation: { liked: false, coined: 0, favorited: false, following: false },
      },
      favoriteDialogOpen: false,
      favoriteFolders: [{ nodeId: 'root', label: '本地收藏', depth: 0 }],
      selectedFavoriteNodeId: 'root',
      alreadyFavorite: false,
      related: [],
      relatedStatus: 'ready' as const,
      resumePositionMs: 42_000,
      resumeLabel: '00:42',
      activePartId: 'p1',
    }

    // Desktop (>= 1000px): 2-column grid with watch-side switcher (相关与选集 | 字幕)
    vi.stubGlobal('matchMedia', mockMatchMedia(true))
    const desktopView = mount(VideoDetailView, {
      props: baseProps,
      global: {
        plugins: [pinia, router],
        provide: { [SERVICES_KEY as symbol]: services },
      },
      attachTo: document.body,
    })
    await flushPromises()

    expect(desktopView.find('.watch-grid.is-desktop').exists()).toBe(true)
    expect(desktopView.find('aside.watch-side').exists()).toBe(true)
    expect(desktopView.find('.media-entry').attributes('data-media-key')).toBe('video-1')
    expect(desktopView.find('.media-entry').attributes('data-media-kind')).toBe('detail')
    expect(desktopView.text()).not.toContain('立即播放')
    expect(desktopView.text()).toContain('上次看到 00:42')
    await desktopView.get('button.resume-btn').trigger('click')
    expect(desktopView.emitted('resumeWatch')).toHaveLength(1)

    const sideTabs = desktopView.findAll('.side-tab-bar button[role="tab"]')
    expect(sideTabs.map((tab) => tab.text())).toEqual(['相关与选集', '字幕'])
    await sideTabs[1]!.trigger('click')
    await flushPromises()
    expect(desktopView.find('.subtitle-lyrics-panel').exists()).toBe(true)
    desktopView.unmount()

    // Mobile (< 1000px): single column with 4 borderless underline tabs (简介 / 评论 / 选集 / 字幕)
    vi.stubGlobal('matchMedia', mockMatchMedia(false))
    const mobileView = mount(VideoDetailView, {
      props: baseProps,
      global: {
        plugins: [pinia, router],
        provide: { [SERVICES_KEY as symbol]: services },
      },
      attachTo: document.body,
    })
    await flushPromises()

    expect(mobileView.find('aside.watch-side').exists()).toBe(false)
    const mobileTabs = mobileView.findAll('.mobile-tab-bar button[role="tab"]')
    expect(mobileTabs.map((btn) => btn.text())).toEqual(['简介', '评论3', '选集', '字幕'])
    await mobileTabs[1]!.trigger('click')
    await flushPromises()
    expect(mobileView.find('.comment-section').exists()).toBe(true)
    await mobileTabs[2]!.trigger('click')
    await flushPromises()
    expect(mobileView.find('.queue-panel').exists()).toBe(true)
    await mobileTabs[3]!.trigger('click')
    await flushPromises()
    expect(mobileView.find('.subtitle-lyrics-panel').exists()).toBe(true)

    mobileView.unmount()
    vi.unstubAllGlobals()
  })
})
