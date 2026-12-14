import { flushPromises, mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { defineComponent } from 'vue'
import { createMemoryHistory, createRouter, RouterView } from 'vue-router'
import { mockWebPipeline } from '@test/mockWebPipeline'
import { MockNativeTransport } from '@test/MockNativeTransport'
import { useAppBootstrap } from '@/app/bootstrap/useAppBootstrap'
import CommentSection from '@/components/comments/CommentSection.vue'
import { parseCommentRichText } from '@/components/comments/richText'
import PlayerQueuePanel from '@/components/player/PlayerQueuePanel.vue'
import VideoInteractBar from '@/components/video/VideoInteractBar.vue'
import WatchQueuePanel from '@/components/video/WatchQueuePanel.vue'
import VideoDetailView from '@/pages/video-detail/components/VideoDetailView.vue'
import VideoDetailPage from '@/pages/video-detail/index.vue'
import { SERVICES_KEY } from '@/services/context'
import { NativeServices } from '@/services/NativeServices'
import { useAuthStore } from '@/stores/auth'
import { usePlayerStore } from '@/stores/player'
import { useSettingsStore } from '@/stores/settings'
import { AppError, type PgcMeta, type VideoSeasonModel } from '@/types/app'

if (typeof HTMLDialogElement !== 'undefined') {
  if (!HTMLDialogElement.prototype.showModal) {
    HTMLDialogElement.prototype.showModal = function showModal() {
      this.setAttribute('open', '')
    }
  }
  if (!HTMLDialogElement.prototype.close) {
    HTMLDialogElement.prototype.close = function close() {
      this.removeAttribute('open')
    }
  }
}

async function createPgcTestHost(initialUrl: string, options?: { authenticated?: boolean }) {
  const pinia = createPinia()
  setActivePinia(pinia)
  const transport = new MockNativeTransport({ jobTickMs: 1 })
  const services = new NativeServices(transport, mockWebPipeline)
  await useAppBootstrap(services).start()

  const settings = useSettingsStore(pinia)
  settings.patch({ showComments: true, showRelated: true })
  const auth = useAuthStore(pinia)
  if (options?.authenticated) {
    auth.replace('authenticated', { userId: 'user-1', displayName: '测试用户', avatarId: '' })
    await transport.request('auth.startQrLogin', {})
  }

  const router = createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: '/', component: defineComponent({ template: '<div data-testid="home-view">home</div>' }) },
      { path: '/login', component: defineComponent({ template: '<div data-testid="login-view">login</div>' }) },
      {
        path: '/video/:videoId',
        component: VideoDetailPage,
        props: true,
        meta: { mediaEntry: true },
      },
    ],
  })

  await router.push('/')
  await router.push(initialUrl)
  await router.isReady()

  const Host = defineComponent({
    components: { RouterView },
    template: '<RouterView />',
  })

  const wrapper = mount(Host, {
    global: {
      plugins: [pinia, router],
      provide: { [SERVICES_KEY as symbol]: services },
    },
  })

  await flushPromises()
  return { wrapper, router, services, pinia, transport }
}

const SAMPLE_PGC_SEASON: VideoSeasonModel = {
  seasonId: 24439,
  title: '人生一串',
  coverId: 'mock-cover-1',
  epCount: 3,
  sections: [
    {
      sectionId: 0,
      title: '正片',
      episodes: [
        {
          epId: 216794,
          aid: 25241484,
          videoId: 'BV16s411j727',
          partId: '44308001',
          title: '第1集 无肉不欢',
          durationMs: 1_869_000,
          coverId: 'mock-cover-1',
          badge: null,
          isPgc: true,
        },
        {
          epId: 216795,
          aid: 25241485,
          videoId: 'BV16s411j728',
          partId: '44308002',
          title: '第2集 暗黑料理',
          durationMs: 1_845_000,
          coverId: 'mock-cover-2',
          badge: '限免',
          isPgc: true,
        },
      ],
    },
    {
      sectionId: 301,
      title: '预告与花絮',
      episodes: [
        {
          epId: 216799,
          aid: 25241499,
          videoId: 'BV16s411j799',
          partId: '44308099',
          title: '终极预告',
          durationMs: 95_000,
          coverId: 'mock-cover-3',
          badge: '超长大会员预告',
          isPgc: true,
        },
      ],
    },
  ],
}

afterEach(() => {
  vi.restoreAllMocks()
})

describe('Sprint 15 Pillar 1: PGC playback, Watch page integration, interact bar, comments & queues', () => {
  it('upgrades bilibili.com/bangumi/play/ep & ss URLs to in-app videoRef in richText.ts without v-html', () => {
    const segments = parseCommentRichText(
      '强烈推荐 https://www.bilibili.com/bangumi/play/ep216794?t=83 和 https://m.bilibili.com/bangumi/play/SS24439/！',
    )
    expect(segments).toEqual([
      { type: 'text', text: '强烈推荐 ' },
      { type: 'videoRef', text: 'ep216794', videoId: 'ep216794' },
      { type: 'text', text: ' 和 ' },
      { type: 'videoRef', text: 'ss24439', videoId: 'ss24439' },
      { type: 'text', text: '！' },
    ])

    // Foreign domains & /cheese/play/ stay plain text when allowLinks is false
    expect(
      parseCommentRichText('课程 https://www.bilibili.com/cheese/play/ep12345 非剧集'),
    ).toEqual([
      { type: 'text', text: '课程 https://www.bilibili.com/cheese/play/ep12345 非剧集' },
    ])
  })

  it('preserves .media-entry data-media-key for BV-redirected PGC and switches episodes via router.replace', async () => {
    const { wrapper, router, pinia } = await createPgcTestHost('/video/BV16s411j727')

    // 1. Cover fly-back animation redline: data-media-key MUST remain exact BV16s411j727
    const mediaEntry = wrapper.get('.media-entry')
    expect(mediaEntry.attributes('data-media-key')).toBe('BV16s411j727')
    expect(mediaEntry.attributes('data-media-kind')).toBe('detail')

    // Title & creator render cleanly without duplicate season title
    expect(wrapper.get('h1.video-title').text()).toBe('《人生一串》第1集 无肉不欢')
    // Non-preview episode must render ZERO trial banner DOM
    expect(wrapper.find('[data-testid="pgc-trial-banner"]').exists()).toBe(false)

    // Switch to right-rail browse tab on desktop to inspect WatchQueuePanel
    const browseTab = wrapper.findAll('.side-tab').find((btn) => btn.text().includes('相关') || btn.text().includes('选集'))
    expect(browseTab).toBeDefined()
    await browseTab!.trigger('click')
    await flushPromises()

    const badges = wrapper.findAll('[data-testid="episode-badge"]').map((b) => b.text())
    expect(badges).toContain('限免')

    // Episode 1 is active
    const epRows = wrapper.findAll('.season-row')
    expect(epRows[0]!.classes()).toContain('active')

    // Clicking Episode 2 MUST use router.replace('/video/ep216795') without bloating history
    const replaceSpy = vi.spyOn(router, 'replace')
    const pushSpy = vi.spyOn(router, 'push')
    await epRows[1]!.trigger('click')
    await flushPromises()

    expect(replaceSpy).toHaveBeenCalledWith({ path: '/video/ep216795' })
    expect(pushSpy).not.toHaveBeenCalled()
    expect(router.currentRoute.value.path).toBe('/video/ep216795')
    expect(wrapper.get('h1.video-title').text()).toBe('《人生一串》第2集 暗黑料理')

    const player = usePlayerStore(pinia)
    expect(player.session?.videoId).toBe('ep216795')
    expect(player.session?.partId).toBe('44308002')
    wrapper.unmount()
  })

  it('shows restrained Surface-1 .pgc-trial-banner for VIP preview episodes (ep199612) and anime 追番 button', async () => {
    const { wrapper } = await createPgcTestHost('/video/ep199612')

    const banner = wrapper.get('[data-testid="pgc-trial-banner"]')
    expect(banner.text()).toContain('大会员专享，当前试看前段')
    // Strictly no VIP upsell CTA button inside the restrained banner
    expect(banner.findAll('button').length).toBe(0)

    const followBtn = wrapper.get('[data-testid="pgc-follow-btn"]')
    expect(followBtn.text()).toContain('追番')
    wrapper.unmount()
  })

  it('supports 追剧/已追剧 and 追番/已追番 optimistic toggle, rollback on failure, guest gate, and /bangumi/play/ep... share URL', async () => {
    const pinia = createPinia()
    setActivePinia(pinia)
    const services = new NativeServices(new MockNativeTransport({ jobTickMs: 1 }), mockWebPipeline)
    await useAppBootstrap(services).start()
    const auth = useAuthStore(pinia)
    auth.replace('anonymous', null)

    const pgcDoc: PgcMeta = {
      seasonId: 24439,
      epId: 216794,
      mediaId: 102392,
      seasonType: 3,
      seasonTitle: '人生一串',
      epTitle: '第1集 无肉不欢',
      badge: null,
      publishStatus: '已完结, 全6集',
      ratingScore: '9.8',
      following: false,
      isPreview: false,
      canInteract: true,
    }

    const followSpy = vi.spyOn(services.pgc, 'follow')
    const writeText = vi.fn().mockResolvedValue(undefined)
    Object.defineProperty(navigator, 'clipboard', {
      configurable: true,
      value: { writeText },
    })

    const bar = mount(VideoInteractBar, {
      props: {
        videoId: 'BV16s411j727',
        bvid: 'BV16s411j727',
        aid: 25241484,
        title: '《人生一串》第1集 无肉不欢',
        authorName: '哔哩哔哩纪录片',
        authorId: '7584632',
        plays: 142_000_000,
        alreadyFavorite: false,
        pgc: pgcDoc,
      },
      global: {
        plugins: [pinia],
        provide: { [SERVICES_KEY as symbol]: services },
      },
    })

    // Comma in publishStatus is normalized to clean middot separator
    expect(bar.get('.up-sub').text()).toBe('纪录片 · 已完结 · 全6集')

    // Guest clicking 追剧 prompts login without calling pgc.follow
    const followBtn = bar.get('[data-testid="pgc-follow-btn"]')
    expect(followBtn.text()).toContain('追剧')
    await followBtn.trigger('click')
    expect(followSpy).not.toHaveBeenCalled()
    expect(bar.text()).toContain('登录后即可追剧')

    // Authenticated user toggles 追剧 -> 已追剧
    auth.replace('authenticated', { userId: 'user-1', displayName: '测试用户', avatarId: '' })
    followSpy.mockResolvedValueOnce({ seasonId: 24439, following: true })
    await followBtn.trigger('click')
    await flushPromises()
    expect(followSpy).toHaveBeenCalledWith({ seasonId: 24439, follow: true })
    expect(followBtn.text()).toContain('在看')
    expect(bar.emitted('pgcFollowChange')?.[0]).toEqual([true])

    // Clicking followed button opens the Sprint 21 status menu with 在看 pre-checked; unfollow failure rolls back cleanly
    followSpy.mockRejectedValueOnce(new AppError('NETWORK_ERROR', true))
    await followBtn.trigger('click')
    expect(bar.get('[data-testid="pgc-status-option-2"]').attributes('aria-checked')).toBe('true')
    await bar.get('[data-testid="pgc-status-unfollow"]').trigger('click')
    await flushPromises()
    expect(followBtn.text()).toContain('在看')
    expect(bar.text()).toContain('取消追剧失败')

    // Share link copies canonical /bangumi/play/ep216794 (even though videoId is BV16s411j727!)
    await bar.get('[aria-label="更多互动操作"]').trigger('click')
    await bar.get('[data-testid="interact-copy-link"]').trigger('click')
    await flushPromises()
    expect(writeText).toHaveBeenCalledWith('https://www.bilibili.com/bangumi/play/ep216794')
    bar.unmount()
  })

  it('guards old PGC episodes with aid == null (canInteract: false) in both VideoInteractBar and CommentSection', async () => {
    const { wrapper, services } = await createPgcTestHost('/video/ep999001')
    const commentsListSpy = vi.spyOn(services.comments, 'list')
    await flushPromises()

    // CommentSection renders calm empty state and fires ZERO comments.list RPCs
    expect(wrapper.get('[data-testid="comments-unavailable"]').text()).toContain('该剧集暂未开放评论')
    expect(commentsListSpy).not.toHaveBeenCalled()

    // Like / coin / favorite disabled; 追番 & more menu remain enabled
    expect(wrapper.get('[aria-label="点赞"]').attributes('disabled')).toBeDefined()
    expect(wrapper.get('[aria-label="投币"]').attributes('disabled')).toBeDefined()
    expect(wrapper.get('[aria-label="收藏"]').attributes('disabled')).toBeDefined()
    expect(wrapper.get('[data-testid="pgc-follow-btn"]').attributes('disabled')).toBeUndefined()
    expect(wrapper.get('[data-testid="pgc-follow-btn"]').text()).toContain('追番')

    // More menu disables 三连 & 稍后再看 but keeps 分享链接 enabled
    await wrapper.get('[aria-label="更多互动操作"]').trigger('click')
    expect(wrapper.get('[aria-label="一键三连"]').attributes('disabled')).toBeDefined()
    expect(wrapper.get('[data-testid="interact-watch-later"]').attributes('disabled')).toBeDefined()
    expect(wrapper.get('[data-testid="interact-copy-link"]').attributes('disabled')).toBeUndefined()
    wrapper.unmount()
  })

  it('renders honest readable errors for PLAYBACK_CHEESE_UNSUPPORTED and -10403 while keeping episode selector interactive', async () => {
    // 1. Detail-level PLAYBACK_CHEESE_UNSUPPORTED error card (no raw error codes, no dead retry button)
    const pinia = createPinia()
    setActivePinia(pinia)
    const services = new NativeServices(new MockNativeTransport({ jobTickMs: 1 }), mockWebPipeline)
    await useAppBootstrap(services).start()

    const cheeseView = mount(VideoDetailView, {
      props: {
        videoId: 'BV1CHEESE001',
        status: 'error',
        loadErrorKind: 'cheese',
        detail: null,
        favoriteDialogOpen: false,
        favoriteFolders: [],
        alreadyFavorite: false,
        related: [],
        relatedStatus: 'ready',
      },
      global: {
        plugins: [pinia],
        provide: { [SERVICES_KEY as symbol]: services },
      },
    })

    const errCard = cheeseView.get('[data-testid="detail-error-card"]')
    expect(errCard.text()).toContain('B 站课堂内容暂不支持站内播放')
    expect(errCard.text()).not.toContain('PLAYBACK_CHEESE_UNSUPPORTED')
    expect(errCard.text()).toContain('返回上一页')
    expect(errCard.text()).not.toContain('重试')
    cheeseView.unmount()

    // 2. Stream-level -10403 region restriction keeps WatchQueuePanel interactive to switch episodes
    const player = usePlayerStore(pinia)
    player.replace({
      sessionId: 's-geo',
      videoId: 'ep216794',
      partId: '44308001',
      title: '《人生一串》第1集 无肉不欢',
      authorName: '哔哩哔哩纪录片',
      durationMs: 1_869_000,
      positionMs: 0,
      playing: false,
      quality: 80,
    })
    player.syncRuntime({ playbackError: 'PLAYBACK_REGION_RESTRICTED: -10403 当前地区不可看' })

    const regionView = mount(VideoDetailView, {
      props: {
        videoId: 'ep216794',
        status: 'ready',
        detail: {
          videoId: 'ep216794',
          bvid: 'ep216794',
          aid: 25241484,
          title: '《人生一串》第1集 无肉不欢',
          coverUrl: 'mock-cover-1',
          authorId: '7584632',
          authorName: '哔哩哔哩纪录片',
          plays: 142_000_000,
          durationLabel: '31:09',
          tone: 'amber',
          description: '市井烟火气',
          partCountLabel: '共 1 P',
          multipart: false,
          parts: [{ partId: '44308001', label: '第1集 无肉不欢', durationLabel: '31:09' }],
          season: SAMPLE_PGC_SEASON,
          pgc: {
            seasonId: 24439,
            epId: 216794,
            mediaId: 102392,
            seasonType: 3,
            seasonTitle: '人生一串',
            epTitle: '第1集 无肉不欢',
            badge: null,
            publishStatus: '已完结, 全6集',
            ratingScore: '9.8',
            following: false,
            isPreview: false,
            canInteract: true,
          },
        },
        favoriteDialogOpen: false,
        favoriteFolders: [],
        alreadyFavorite: false,
        related: [],
        relatedStatus: 'ready',
      },
      global: {
        plugins: [pinia],
        provide: { [SERVICES_KEY as symbol]: services },
      },
    })

    // Stream-level error renders as dark stage overlay INSIDE .media-entry (above fold on 1138x710 Pad)
    const mediaEntry = regionView.get('.media-entry')
    expect(mediaEntry.attributes('data-media-key')).toBe('ep216794')
    const streamErr = mediaEntry.get('[data-testid="pgc-stream-error"]')
    expect(streamErr.classes()).toContain('stage-error-overlay')
    expect(streamErr.text()).toContain('当前地区暂无播放版权')
    expect(streamErr.text()).not.toContain('-10403')
    expect(streamErr.text()).not.toContain('PLAYBACK_REGION_RESTRICTED')

    // Right-rail episode list remains clickable!
    const browseTab = regionView.findAll('.side-tab').find((b) => b.text().includes('选集') || b.text().includes('相关'))
    await browseTab!.trigger('click')
    const ep2Btn = regionView.findAll('.season-row')[1]!
    await ep2Btn.trigger('click')
    expect(regionView.emitted('selectSeasonEpisode')?.[0]?.[0]).toMatchObject({ epId: 216795, isPgc: true })
    regionView.unmount()
  })

  it('renders muted episode badges (capped to 4 chars) & active matching in WatchQueuePanel and PlayerQueuePanel', async () => {
    const pinia = createPinia()
    setActivePinia(pinia)
    const services = new NativeServices(new MockNativeTransport({ jobTickMs: 1 }), mockWebPipeline)

    // WatchQueuePanel: matches by activePgcEpId even when videoId is ss24439
    const wqp = mount(WatchQueuePanel, {
      props: {
        videoId: 'ss24439',
        activePgcEpId: 216795,
        isPgc: true,
        parts: [{ partId: '44308002', label: '第2集 暗黑料理', durationLabel: '30:45' }],
        season: SAMPLE_PGC_SEASON,
      },
      global: {
        plugins: [pinia],
        provide: { [SERVICES_KEY as symbol]: services },
      },
    })

    const wRows = wqp.findAll('.season-row')
    // Must never call scrollIntoView() which propagates to outer .page-frame
    const scrollIntoViewSpy = vi.fn()
    wRows[1]!.element.scrollIntoView = scrollIntoViewSpy
    await wqp.setProps({ activePgcEpId: 216794 })
    await flushPromises()
    expect(scrollIntoViewSpy).not.toHaveBeenCalled()
    await wqp.setProps({ activePgcEpId: 216795 })
    await flushPromises()
    expect(wRows[1]!.classes()).toContain('active')
    expect(wRows[1]!.get('[data-testid="episode-badge"]').text()).toBe('限免')
    wqp.unmount()

    // PlayerQueuePanel: highlights active ep216799 in section 2, labels tab 选集, caps badge > 4 chars
    const pqp = mount(PlayerQueuePanel, {
      props: {
        season: SAMPLE_PGC_SEASON,
        activeVideoId: 'ep216799',
        parts: [
          { partId: 'p1', label: 'P1', durationMs: 60_000 },
          { partId: 'p2', label: 'P2', durationMs: 60_000 },
        ],
        queueItems: [],
        currentQueueIndex: -1,
        playMode: 'order',
        autoNext: true,
      },
      global: { plugins: [pinia] },
    })

    expect(pqp.findAll('[role="tablist"] [role="tab"]')[0]!.text()).toContain('选集')
    const pRows = pqp.findAll('.season-row')
    expect(pRows).toHaveLength(1)
    expect(pRows[0]!.classes()).toContain('active')
    // Badge capped to 4 chars so long badges never squeeze episode title
    expect(pRows[0]!.get('[data-testid="episode-badge"]').text()).toBe('超长大会')
    await pRows[0]!.trigger('click')
    expect(pqp.emitted('selectSeasonEpisode')?.[0]?.[0]).toMatchObject({ epId: 216799, isPgc: true })
    pqp.unmount()
  })

  it('opens in-app /video/ep... route when clicking a bangumi link inside CommentSection', async () => {
    const pinia = createPinia()
    setActivePinia(pinia)
    const services = new NativeServices(new MockNativeTransport({ jobTickMs: 1 }), mockWebPipeline)
    await useAppBootstrap(services).start()
    useSettingsStore(pinia).patch({ showComments: true })

    vi.spyOn(services.comments, 'list').mockResolvedValueOnce({
      aid: 1001,
      total: 1,
      next: 0,
      nextOffset: null,
      isEnd: true,
      items: [
        {
          rpid: 5001,
          parent: 0,
          root: 0,
          memberMid: '888',
          memberName: '番剧推荐官',
          memberAvatar: '',
          memberLevel: 5,
          isUp: false,
          isPinned: false,
          upLiked: false,
          message: '正片在这里 https://www.bilibili.com/bangumi/play/ep216794 快去看！',
          likeCount: 12,
          liked: false,
          replyCount: 0,
          ctime: 1_700_000_000,
          location: '',
          emotes: {},
          pictures: [],
          repliesPreview: [],
        },
      ],
      pinned: null,
    })

    const router = createRouter({
      history: createMemoryHistory(),
      routes: [
        { path: '/video/:videoId', component: defineComponent({ template: '<div />' }) },
      ],
    })
    await router.push('/video/video-1')
    await router.isReady()
    const pushSpy = vi.spyOn(router, 'push')

    const section = mount(CommentSection, {
      props: { videoId: 'video-1', aid: 1001 },
      global: {
        plugins: [pinia, router],
        provide: { [SERVICES_KEY as symbol]: services },
      },
    })
    await flushPromises()

    const linkBtn = section.get('[data-testid="comment-video-ref"]')
    expect(linkBtn.text()).toBe('ep216794')
    await linkBtn.trigger('click')
    expect(section.emitted('openVideo')?.[0]).toEqual(['ep216794'])
    expect(pushSpy).toHaveBeenCalledWith('/video/ep216794')
    section.unmount()
  })
})
