import { flushPromises, mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { ref } from 'vue'
import { createMemoryHistory, createRouter } from 'vue-router'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { useAppBootstrap } from '@/app/bootstrap/useAppBootstrap'
import CommentItem from '@/components/comments/CommentItem.vue'
import CommentSection, { formatSubReplyMessage } from '@/components/comments/CommentSection.vue'
import { parseCommentRichText } from '@/components/comments/richText'
import VideoDetailPage from '@/pages/video-detail/index.vue'
import VideoDetailView from '@/pages/video-detail/components/VideoDetailView.vue'
import { useVideoDetailPage } from '@/pages/video-detail/hooks/useVideoDetailPage'
import type { VideoDetailViewModel } from '@/pages/video-detail/types'
import { NativeServices } from '@/services/NativeServices'
import { SERVICES_KEY } from '@/services/context'
import { useAuthStore } from '@/stores/auth'
import { useSettingsStore } from '@/stores/settings'
import type { CommentModel } from '@/types/comments'
import { MockNativeTransport } from '@test/MockNativeTransport'
import { mockWebPipeline } from '@test/mockWebPipeline'

function createTestRouter() {
  return createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: '/', component: { template: '<div />' } },
      { path: '/login', component: { template: '<div />' } },
      { path: '/search', component: { template: '<div />' } },
      { path: '/video/:videoId', component: { template: '<div />' } },
      { path: '/space/:mid', component: { template: '<div />' } },
    ],
  })
}

function mockDesktopMatchMedia(matches: boolean) {
  vi.stubGlobal(
    'matchMedia',
    vi.fn().mockImplementation((query: string) => ({
      matches,
      media: query,
      onchange: null,
      addEventListener: vi.fn(),
      removeEventListener: vi.fn(),
      addListener: vi.fn(),
      removeListener: vi.fn(),
      dispatchEvent: vi.fn(),
    })),
  )
}

function makeDetail(overrides: Partial<VideoDetailViewModel> = {}): VideoDetailViewModel {
  return {
    videoId: 'video-1',
    bvid: 'BV1miao00001',
    aid: 100_001,
    title: 'Demo Live Performance',
    coverUrl: 'mock-cover-1',
    authorId: '10001',
    authorName: '音乐现场',
    authorAvatar: '',
    plays: 12_800,
    danmakuCount: 120,
    pubdate: 1_710_000_000,
    durationLabel: '04:12',
    tone: 'neutral',
    description: '01:23 副歌切入\n完整现场版',
    partCountLabel: '共 1 P',
    multipart: false,
    parts: [{ partId: 'p1', label: '完整版', durationLabel: '04:12' }],
    stats: { view: 12_800, danmaku: 120, like: 320, coin: 45, favorite: 88, share: 10, reply: 3 },
    ...overrides,
  }
}

function makeComment(overrides: Partial<CommentModel> = {}): CommentModel {
  return {
    rpid: 1001,
    root: 0,
    parent: 0,
    memberMid: '20001',
    memberName: '乐迷小安',
    memberAvatar: '',
    memberLevel: 4,
    isUp: false,
    isPinned: false,
    message: '普通表情 [doge] 和大表情 [热词系列_妙啊]',
    emotes: {
      '[doge]': { text: '[doge]', url: 'https://example.invalid/doge.png', size: 1 },
      '[热词系列_妙啊]': { text: '[热词系列_妙啊]', url: 'https://example.invalid/miao.png', size: 2 },
    },
    pictures: [],
    likeCount: 66,
    liked: false,
    upLiked: true,
    replyCount: 1,
    ctime: Math.floor(Date.now() / 1000) - 120,
    location: 'IP属地：广东',
    repliesPreview: [],
    ...overrides,
  }
}

async function createContext() {
  const pinia = createPinia()
  setActivePinia(pinia)
  const services = new NativeServices(new MockNativeTransport({ jobTickMs: 1 }), mockWebPipeline)
  await useAppBootstrap(services).start()
  const router = createTestRouter()
  await router.push('/video/video-1')
  await router.isReady()
  return { pinia, services, router }
}

describe('Sprint 11 — Pinned-Video Watch Layout, Lazy Video Tags & Complete Bilibili Comments', () => {
  beforeEach(() => {
    vi.restoreAllMocks()
  })

  afterEach(() => {
    document.body.innerHTML = ''
    vi.unstubAllGlobals()
  })

  it('keeps video pinned on Desktop with 评论/相关/字幕 in independently scrollable right rail and single unambiguous data-media-key', async () => {
    mockDesktopMatchMedia(true)
    const { pinia, services, router } = await createContext()
    const settingsStore = useSettingsStore(pinia)

    const wrapper = mount(VideoDetailView, {
      props: {
        videoId: 'video-1',
        status: 'ready',
        detail: makeDetail(),
        favoriteDialogOpen: false,
        favoriteFolders: [],
        alreadyFavorite: false,
        related: [
          {
            videoId: 'video-2',
            bvid: 'BV1miao00002',
            title: 'Related Live',
            authorId: '10002',
            authorName: '音乐人B',
            coverId: 'mock-cover-2',
            durationMs: 180_000,
            plays: 5200,
            tone: 'neutral',
            pubdate: 1_710_000_000,
          },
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

    // Single unambiguous data-media-key on .media-entry (inner MediaCover has empty mediaKey)
    const anchors = wrapper.findAll('[data-media-key="video-1"]')
    expect(anchors).toHaveLength(1)
    expect(anchors[0]!.classes()).toContain('media-entry')

    // Comments live inside sticky scrollable .watch-side (NOT in .watch-main below video!)
    expect(wrapper.find('.watch-main .comment-section').exists()).toBe(false)
    expect(wrapper.find('aside.watch-side [data-testid="watch-side-scroll"] .comment-section').exists()).toBe(true)

    // Right rail tabs default to 评论 alongside 相关; switching to 相关 keeps video stage intact
    const tabs = wrapper.findAll('.side-tab-bar button[role="tab"]')
    expect(tabs.map((t) => t.text())).toEqual(['评论3', '相关'])
    expect(tabs[0]!.attributes('aria-selected')).toBe('true')

    await tabs[1]!.trigger('click')
    await flushPromises()
    expect(wrapper.find('aside.watch-side .related-list').exists()).toBe(true)
    expect(wrapper.find('.media-entry').exists()).toBe(true)

    // Disabling comments omits single-tab bar when only 相关 remains
    settingsStore.setSwitch('showComments', false)
    await flushPromises()
    expect(wrapper.find('.side-tab-bar').exists()).toBe(false)
    expect(wrapper.find('aside.watch-side .related-list').exists()).toBe(true)

    wrapper.unmount()
  })

  it('passes watchPage to PageFrame and lazily loads up to 12 deduplicated tags only when 简介 expands, jumping to /search?q=<tag>', async () => {
    mockDesktopMatchMedia(true)
    const { pinia, services, router } = await createContext()
    const tagsSpy = vi.spyOn(services.catalog, 'tags').mockResolvedValue([
      { tagId: 1, tagName: '原创音乐' },
      { tagId: 2, tagName: '原创音乐' }, // duplicate -> deduped
      { tagId: 3, tagName: '   ' }, // blank -> stripped
      ...Array.from({ length: 14 }, (_, idx) => ({ tagId: idx + 10, tagName: `标签${idx + 1}` })),
    ])
    const pushSpy = vi.spyOn(router, 'push')

    const wrapper = mount(VideoDetailPage, {
      props: { videoId: 'video-1' },
      global: {
        plugins: [pinia, router],
        provide: { [SERVICES_KEY as symbol]: services },
      },
      attachTo: document.body,
    })
    await flushPromises()

    // PageFrame receives watchPage=true
    expect(wrapper.find('.page-frame.is-watch-page').exists()).toBe(true)

    // Strictly lazy: 0 video.tags RPCs & 0 DOM while 简介 is collapsed
    expect(tagsSpy).not.toHaveBeenCalled()
    expect(wrapper.find('[data-testid="video-tags"]').exists()).toBe(false)

    // Expand 简介 accordion -> triggers exactly 1 video.tags request and renders max 12 unique tags
    const accordionTrigger = wrapper.get('m-accordion.description button.ui-accordion-trigger')
    await accordionTrigger.trigger('click')
    await flushPromises()

    expect(tagsSpy).toHaveBeenCalledTimes(1)
    const tagsContainer = wrapper.get('[data-testid="video-tags"]')
    const tagButtons = tagsContainer.findAll('button.video-tag-link')
    expect(tagButtons).toHaveLength(12)
    expect(tagButtons[0]!.attributes('aria-label')).toBe('搜索标签 原创音乐')
    expect(tagButtons[0]!.get('.video-tag-hash').attributes('aria-hidden')).toBe('true')

    // Collapse & re-expand makes 0 additional RPC calls (cached)
    await accordionTrigger.trigger('click')
    await flushPromises()
    expect(wrapper.find('[data-testid="video-tags"]').exists()).toBe(false)
    await accordionTrigger.trigger('click')
    await flushPromises()
    expect(tagsSpy).toHaveBeenCalledTimes(1)
    expect(wrapper.findAll('[data-testid="video-tags"] button.video-tag-link')).toHaveLength(12)

    // Clicking tag jumps directly to /search?q=<tagName>
    await wrapper.findAll('[data-testid="video-tags"] button.video-tag-link')[0]!.trigger('click')
    expect(pushSpy).toHaveBeenCalledWith({ path: '/search', query: { q: '原创音乐' } })

    wrapper.unmount()
  })

  it('handles video.tags errors silently in useVideoDetailPage without surfacing error banners', async () => {
    const { services } = await createContext()
    vi.spyOn(services.catalog, 'tags').mockRejectedValue(new Error('network fail'))
    const videoId = ref('video-1')
    const page = useVideoDetailPage(services, videoId, vi.fn())
    await page.actions.load()
    await page.actions.loadTags()
    expect(page.vm.value.tags).toEqual([])
    expect(page.vm.value.message).toBe('')
  })

  it('propagates emote size in richText, handles emote @error fallback cleanly, and renders monochrome UP 觉得很赞 independent of showCommentBadges', async () => {
    const segs = parseCommentRichText('Hi [doge] [热词系列_妙啊]', {
      '[doge]': { text: '[doge]', url: 'https://example.invalid/doge.png', size: 1 },
      '[热词系列_妙啊]': { text: '[热词系列_妙啊]', url: 'https://example.invalid/miao.png', size: 2 },
    })
    expect(segs).toEqual([
      { type: 'text', text: 'Hi ' },
      { type: 'emote', text: '[doge]', url: 'https://example.invalid/doge.png', size: 1 },
      { type: 'text', text: ' ' },
      { type: 'emote', text: '[热词系列_妙啊]', url: 'https://example.invalid/miao.png', size: 2 },
    ])

    const comment = makeComment()
    const wrapper = mount(CommentItem, {
      props: {
        comment,
        showBadges: false,
      },
    })

    // Emote sizing: size 1 regular, size 2 large
    const imgs = wrapper.findAll('img.seg-emote')
    expect(imgs).toHaveLength(2)
    expect(imgs[0]!.classes()).not.toContain('is-large')
    expect(imgs[1]!.classes()).toContain('is-large')

    // Monochrome UP 觉得很赞 is rendered even when showBadges === false
    const upLiked = wrapper.get('[data-testid="comment-up-liked"]')
    expect(upLiked.text()).toContain('UP 觉得很赞')
    expect(wrapper.find('.tag-lv').exists()).toBe(false)

    // Emote @error gracefully falls back to plain [doge] text span (0 broken icons)
    await imgs[0]!.trigger('error')
    expect(wrapper.findAll('img.seg-emote')).toHaveLength(1)
    const fallback = wrapper.get('.seg-emote-fallback')
    expect(fallback.text()).toBe('[doge]')

    // Changing comment.rpid resets brokenEmotes and hides upLiked when false
    await wrapper.setProps({
      comment: makeComment({ rpid: 2002, upLiked: false }),
    })
    expect(wrapper.findAll('img.seg-emote')).toHaveLength(2)
    expect(wrapper.find('[data-testid="comment-up-liked"]').exists()).toBe(false)
  })

  it('formats nested sub-reply @mention cleanly without double-prefixing, guarantees non-zero root, and isolates Escape in reply composer', async () => {
    // Pure helper unit assertions
    expect(formatSubReplyMessage('同感', { root: 100, parent: 100, memberName: '音乐现场' })).toBe('同感')
    expect(formatSubReplyMessage('太强了！', { root: 100, parent: 111, memberName: '吉他手阿哲' })).toBe(
      '回复 @吉他手阿哲 :太强了！',
    )
    expect(
      formatSubReplyMessage('回复 @吉他手阿哲 :已经带前缀', { root: 100, parent: 111, memberName: '吉他手阿哲' }),
    ).toBe('回复 @吉他手阿哲 :已经带前缀')
    expect(
      formatSubReplyMessage('回复 @吉他手阿哲：中文冒号前缀', { root: 100, parent: 111, memberName: '吉他手阿哲' }),
    ).toBe('回复 @吉他手阿哲：中文冒号前缀')

    // Sub-reply root-rpid fallback when sub.root === 0 + Escape isolation
    const parentKeydownSpy = vi.fn()
    const subNoRoot = makeComment({
      rpid: 555,
      root: 0,
      parent: 1001,
      memberName: '吉他手阿哲',
      message: '前奏很稳',
      emotes: {},
      upLiked: false,
      replyCount: 0,
    })
    const rootWithSub = makeComment({
      rpid: 1001,
      replyCount: 1,
      repliesPreview: [subNoRoot],
    })

    const itemWrapper = mount(CommentItem, {
      props: {
        comment: rootWithSub,
        activeReplyParent: 555,
        replyDraft: '草稿',
      },
      attrs: {
        onKeydown: parentKeydownSpy,
      },
    })

    const subItem = itemWrapper.get('article.comment-item.is-sub')
    const subReplyBtn = subItem.findAll('button.action-btn').find((btn) => btn.text().includes('回复'))!
    await subReplyBtn.trigger('click')
    expect(itemWrapper.emitted('reply')?.[0]).toEqual([
      { root: 1001, parent: 555, memberName: '吉他手阿哲' },
    ])

    // Reply context hint & Escape cancels without bubbling to parent shortcuts
    expect(subItem.get('[data-testid="reply-context-hint"]').text()).toBe('回复 @吉他手阿哲')
    const textarea = subItem.get('textarea.reply-textarea')
    expect(textarea.attributes('placeholder')).toBe('写下你的回复…')
    await textarea.trigger('keydown', { key: 'Escape' })
    expect(itemWrapper.emitted('cancelReply')).toHaveLength(1)
    expect(parentKeydownSpy).not.toHaveBeenCalled()

    // Full CommentSection sub-reply submission passes exact root, parent, and formatted message
    const { pinia, services, router } = await createContext()
    useAuthStore(pinia).replace('authenticated', {
      userId: '99999',
      displayName: '当前用户',
      avatarId: '',
    })
    const postSpy = vi.spyOn(services.comments, 'post')

    const section = mount(CommentSection, {
      props: { videoId: 'video-1', aid: 100_001 },
      global: {
        plugins: [pinia, router],
        provide: { [SERVICES_KEY as symbol]: services },
      },
      attachTo: document.body,
    })
    await flushPromises()

    const subReplyArticle = section.get('article.comment-item.is-sub')
    const replyTrigger = subReplyArticle
      .findAll('button.action-btn')
      .find((btn) => btn.text().includes('回复'))!
    await replyTrigger.trigger('click')
    await flushPromises()

    expect(subReplyArticle.get('[data-testid="reply-context-hint"]').text()).toBe('回复 @吉他手阿哲')
    await subReplyArticle.get('textarea.reply-textarea').setValue('太强了！')
    await subReplyArticle.get('form.reply-composer').trigger('submit')
    await flushPromises()

    expect(postSpy).toHaveBeenCalledWith({
      videoId: 'video-1',
      aid: 100_001,
      message: '回复 @吉他手阿哲 :太强了！',
      root: 10_000_101,
      parent: 10_000_111,
    })
    section.unmount()
  })
})
