import { flushPromises, mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { defineComponent, nextTick } from 'vue'
import { createMemoryHistory, createRouter } from 'vue-router'
import { mockWebPipeline } from '@test/mockWebPipeline'
import { MockNativeTransport } from '@test/MockNativeTransport'
import { useAppBootstrap } from '@/app/bootstrap/useAppBootstrap'
import CommentSection from '@/components/comments/CommentSection.vue'
import DynamicFeedCard from '@/components/dynamic/DynamicFeedCard.vue'
import DynamicFeedList from '@/components/dynamic/DynamicFeedList.vue'
import { SERVICES_KEY } from '@/services/context'
import { NativeServices } from '@/services/NativeServices'
import { useAuthStore } from '@/stores/auth'
import { AppError } from '@/types/app'
import type { DynamicArticleDetail, DynamicFeedItem } from '@/types/dynamic'

let showModalSpy: ReturnType<typeof vi.spyOn> | null = null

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

async function createEnv() {
  const pinia = createPinia()
  setActivePinia(pinia)
  const transport = new MockNativeTransport({ jobTickMs: 1 })
  const services = new NativeServices(transport, mockWebPipeline)
  await useAppBootstrap(services).start()
  useAuthStore(pinia).replace('authenticated', {
    userId: 'user-self-1',
    displayName: '测试用户',
    avatarId: '',
  })
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: '/', component: defineComponent({ template: '<div />' }) },
      { path: '/live/:roomId', component: defineComponent({ template: '<div />' }) },
      { path: '/video/:videoId', component: defineComponent({ template: '<div />' }) },
      { path: '/space/:mid', component: defineComponent({ template: '<div />' }) },
    ],
  })
  await router.push('/')
  await router.isReady()
  if (typeof HTMLDialogElement !== 'undefined') {
    showModalSpy = vi.spyOn(HTMLDialogElement.prototype, 'showModal')
  }
  return { pinia, services, router }
}

function makeRichItems(): DynamicFeedItem[] {
  return [
    {
      id: '1001001',
      kind: 'live',
      authorMid: '10001',
      authorName: '夜宵电台',
      authorAvatarUrl: '',
      pubTs: 1_710_000_000,
      pubTimeLabel: '10分钟前',
      text: '今晚开播聊天啦',
      emotes: {},
      title: null,
      video: null,
      images: [],
      live: {
        roomId: 21452505,
        title: '深夜吉他点歌房',
        coverUrl: 'data:image/svg+xml,%3Csvg xmlns="http://www.w3.org/2000/svg"/%3E',
        areaName: '音乐台',
        liveStatus: 1,
        online: 18500,
        watchedText: '1.8万人看过',
      },
      pgc: null,
      hasFullArticle: false,
      forwardCount: 4,
      commentCount: 12,
      likeCount: 88,
      liked: false,
      orig: null,
      commentIdStr: '1001001',
      commentType: 17,
    },
    {
      id: '1001002',
      kind: 'pgc',
      authorMid: '10002',
      authorName: '番剧情报官',
      authorAvatarUrl: '',
      pubTs: 1_710_000_100,
      pubTimeLabel: '1小时前',
      text: '第 5 话已更新',
      emotes: {},
      title: null,
      video: null,
      images: [],
      live: null,
      pgc: {
        epId: 778899,
        seasonId: 44556,
        title: '孤独摇滚！第 5 话',
        coverUrl: 'data:image/svg+xml,%3Csvg xmlns="http://www.w3.org/2000/svg"/%3E',
        badge: '番剧',
        playText: '12.4万播放',
        durationText: '24:10',
      },
      hasFullArticle: false,
      forwardCount: 10,
      commentCount: 30,
      likeCount: 240,
      liked: false,
      orig: null,
      commentIdStr: '1001002',
      commentType: 17,
    },
    {
      id: '1001003',
      kind: 'forward',
      authorMid: '10003',
      authorName: '转发君',
      authorAvatarUrl: '',
      pubTs: 1_710_000_200,
      pubTimeLabel: '2小时前',
      text: '分享两个嵌套附卡',
      emotes: {},
      title: null,
      video: null,
      images: [],
      live: null,
      pgc: null,
      hasFullArticle: false,
      forwardCount: 1,
      commentCount: 5,
      likeCount: 12,
      liked: false,
      orig: {
        deleted: false,
        deletedReason: null,
        id: '1000999',
        kind: 'live',
        authorMid: '10009',
        authorName: '原主播',
        text: '昨晚复盘直播',
        emotes: {},
        video: null,
        images: [],
        live: {
          roomId: 889900,
          title: '混音复盘直播',
          coverUrl: '',
          areaName: '虚拟主播',
          liveStatus: 0,
          online: 0,
          watchedText: '',
        },
        pgc: {
          epId: null,
          seasonId: 5566,
          title: '古典乐纪录片',
          coverUrl: '',
          badge: '纪录片',
          playText: '8.5万播放',
          durationText: '',
        },
      },
      commentIdStr: '1001003',
      commentType: 17,
    },
    {
      id: '300011',
      kind: 'word',
      authorMid: '10002',
      authorName: '城市留声机',
      authorAvatarUrl: '',
      pubTs: 1_710_000_300,
      pubTimeLabel: '3小时前',
      text: '巡演后台试音手记摘要...',
      emotes: {},
      title: '巡演后台试音完整手记',
      video: null,
      images: [],
      live: null,
      pgc: null,
      hasFullArticle: true,
      forwardCount: 9,
      commentCount: 28,
      likeCount: 164,
      liked: false,
      orig: null,
      commentIdStr: '300011',
      commentType: 17,
    },
  ]
}

afterEach(() => {
  vi.restoreAllMocks()
  showModalSpy = null
})

describe('Sprint 19 Pillar 2: Dynamic Rich Attachments, Full-Text Article Drawer & Comment Terminal Errors', () => {
  it('renders live/pgc primary & forwarded attachments, gates 阅读全文 strictly to hasFullArticle, and routes clicks cleanly', async () => {
    const { pinia, services, router } = await createEnv()
    const pushSpy = vi.spyOn(router, 'push')
    const items = makeRichItems()

    const wrapper = mount(DynamicFeedList, {
      props: { items },
      global: {
        plugins: [pinia, router],
        provide: { [SERVICES_KEY as symbol]: services },
      },
    })

    const cards = wrapper.findAll('.dynamic-card')
    expect(cards).toHaveLength(4)

    // Short dynamics MUST have 0 DOM 阅读全文 button
    expect(cards[0]!.find('[data-testid="dynamic-read-full-btn"]').exists()).toBe(false)
    expect(cards[1]!.find('[data-testid="dynamic-read-full-btn"]').exists()).toBe(false)
    expect(cards[2]!.find('[data-testid="dynamic-read-full-btn"]').exists()).toBe(false)
    // Article dynamic has 阅读全文
    expect(cards[3]!.find('[data-testid="dynamic-read-full-btn"]').text()).toContain('阅读全文')

    // Primary live card -> liveStatus=1 dot + 直播中 + area + watchedText + click navigates /live/21452505
    const liveCard = cards[0]!.get('[data-testid="dynamic-live-card"]')
    expect(liveCard.find('.live-status-dot.is-live').exists()).toBe(true)
    expect(liveCard.text()).toContain('深夜吉他点歌房')
    expect(liveCard.text()).toContain('直播中')
    expect(liveCard.text()).toContain('音乐台')
    expect(liveCard.text()).toContain('1.8万人看过')
    await liveCard.trigger('click')
    expect(pushSpy).toHaveBeenCalledWith('/live/21452505')

    // Primary PGC card -> muted badge + playText + click navigates /video/ep778899
    const pgcCard = cards[1]!.get('[data-testid="dynamic-pgc-card"]')
    expect(pgcCard.text()).toContain('孤独摇滚！第 5 话')
    expect(pgcCard.text()).toContain('番剧')
    expect(pgcCard.text()).toContain('12.4万播放')
    await pgcCard.trigger('click')
    expect(pushSpy).toHaveBeenCalledWith('/video/ep778899')

    // Forwarded orig.live (已下播) & orig.pgc (ss5566) both render and navigate cleanly
    const origLive = cards[2]!.get('[data-testid="dynamic-orig-live-card"]')
    expect(origLive.text()).toContain('已下播')
    expect(origLive.find('.live-status-dot.is-live').exists()).toBe(false)
    await origLive.trigger('click')
    expect(pushSpy).toHaveBeenCalledWith('/live/889900')

    const origPgc = cards[2]!.get('[data-testid="dynamic-orig-pgc-card"]')
    expect(origPgc.text()).toContain('古典乐纪录片')
    expect(origPgc.text()).toContain('纪录片')
    await origPgc.trigger('click')
    expect(pushSpy).toHaveBeenCalledWith('/video/ss5566')

    wrapper.unmount()
  })

  it('renders all 7 DynamicArticleBlock kinds safely with 0 v-html, supports Top-Layer Lightbox 2-step Escape, and switches smoothly to comments drawer', async () => {
    const { pinia, services, router } = await createEnv()
    const items = makeRichItems()

    const xssPayload = '<img src=x onerror=alert(1)> 正文参考 BV1xx411c7mD'
    const customDetail: DynamicArticleDetail = {
      id: '300011',
      title: '巡演后台试音完整手记',
      authorMid: '10002',
      authorName: '城市留声机',
      authorAvatarUrl: '',
      pubTimeLabel: '2026年12月13日 19:30',
      blocks: [
        { kind: 'heading', text: '一、场地拾音与话筒摆位' },
        { kind: 'paragraph', text: xssPayload },
        { kind: 'quote', text: '好听的现场，是把房间里的呼吸感原封不动留下来。' },
        { kind: 'list', ordered: false, items: ['人声话筒：U87', '吉他拾音：立体声 XY'] },
        {
          kind: 'image',
          url: 'data:image/svg+xml,%3Csvg xmlns="http://www.w3.org/2000/svg"/%3E',
          width: 1280,
          height: 720,
          caption: '彩排拾音实拍',
        },
        { kind: 'code', lang: 'json', content: '{"sampleRate":48000}' },
        { kind: 'divider' },
      ],
      commentIdStr: '300011',
      commentType: 17,
      commentCount: 28,
      likeCount: 164,
    }
    const detailSpy = vi.spyOn(services.dynamic, 'detail').mockResolvedValue(customDetail)

    const wrapper = mount(DynamicFeedList, {
      props: { items },
      global: {
        plugins: [pinia, router],
        provide: { [SERVICES_KEY as symbol]: services },
      },
    })

    // Lazy: dynamic.detail is NOT called until user clicks 阅读全文
    expect(detailSpy).not.toHaveBeenCalled()

    await wrapper.get('[data-testid="dynamic-read-full-btn"]').trigger('click')
    await flushPromises()
    expect(detailSpy).toHaveBeenCalledTimes(1)
    expect(detailSpy).toHaveBeenCalledWith('300011')

    const drawer = wrapper.get('[data-testid="dynamic-article-drawer"]')
    // Strictly single heading in UiDrawer (zero duplicate h1/h2/h3 inside body)
    expect(drawer.findAll('h1, h2, h3').map((el) => el.text())).toEqual(['专栏全文'])
    expect(drawer.get('[data-testid="article-headline"]').text()).toBe('巡演后台试音完整手记')

    // All 7 structured block kinds rendered cleanly
    expect(drawer.get('[data-testid="article-block-heading"]').text()).toBe('一、场地拾音与话筒摆位')
    expect(drawer.get('[data-testid="article-block-paragraph"]').text()).toContain('<img src=x onerror=alert(1)>')
    expect(drawer.find('img[src="x"]').exists()).toBe(false) // 0 v-html XSS!
    expect(drawer.get('[data-testid="article-block-quote"]').text()).toContain('呼吸感')
    expect(drawer.get('[data-testid="article-block-list"]').findAll('li')).toHaveLength(2)
    expect(drawer.get('[data-testid="article-block-image"]').text()).toContain('彩排拾音实拍')
    expect(drawer.get('[data-testid="article-block-code"]').text()).toContain('"sampleRate":48000')
    expect(drawer.find('[data-testid="article-block-divider"]').exists()).toBe(true)

    // Clicking article image opens Top-Layer Lightbox ABOVE UiDrawer; 1st Escape/cancel closes ONLY Lightbox!
    const callsBefore = showModalSpy?.mock.calls.length ?? 0
    await drawer.get('[data-testid="article-image-btn"]').trigger('click')
    await flushPromises()
    const lightbox = wrapper.get('[data-testid="article-lightbox"]')
    expect(lightbox.element.tagName).toBe('DIALOG')
    expect(lightbox.attributes('open')).toBeDefined()
    expect(showModalSpy?.mock.calls.length ?? 0).toBeGreaterThan(callsBefore)

    await lightbox.trigger('cancel')
    await flushPromises()
    expect(wrapper.find('[data-testid="article-lightbox"]').exists()).toBe(false)
    expect(wrapper.find('[data-testid="dynamic-article-drawer"]').exists()).toBe(true)

    // Sticky footer "查看评论 (28)" switches seamlessly from article drawer to comments drawer!
    const commentBtn = drawer.get('[data-testid="article-open-comments-btn"]')
    expect(commentBtn.text()).toContain('查看评论 (28)')
    await commentBtn.trigger('click')
    await flushPromises()
    expect(wrapper.find('[data-testid="dynamic-article-drawer"]').exists()).toBe(false)
    expect(wrapper.find('[data-testid="dynamic-comments-drawer"]').exists()).toBe(true)

    // Re-open article drawer and click rich BV1xx411c7mD link -> closes drawer BEFORE navigating!
    await wrapper.get('[data-testid="dynamic-read-full-btn"]').trigger('click')
    await flushPromises()
    const pushSpy = vi.spyOn(router, 'push')
    await wrapper.get('[data-testid="article-video-ref"]').trigger('click')
    await flushPromises()
    expect(wrapper.find('[data-testid="dynamic-article-drawer"]').exists()).toBe(false)
    expect(pushSpy).toHaveBeenCalledWith('/video/BV1xx411c7mD')

    wrapper.unmount()
  })

  it('humanizes CommentSection terminal errors (hiding retry & composer) and suppresses raw Bilibili API strings', async () => {
    const { pinia, services, router } = await createEnv()

    // 1. COMMENT_AREA_NOT_FOUND -> calm terminal state, 0 retry button, 0 composer, 0 raw API leak
    const listSpy = vi.spyOn(services.comments, 'list')
    listSpy.mockRejectedValueOnce(
      new AppError('COMMENT_AREA_NOT_FOUND', false, 'Bilibili returned API code -404: 啥都木有'),
    )

    const w1 = mount(CommentSection, {
      props: { oid: '999000111', replyType: 17, forceShow: true, hideHeading: true },
      global: {
        plugins: [pinia, router],
        provide: { [SERVICES_KEY as symbol]: services },
      },
    })
    await flushPromises()

    const term1 = w1.get('[data-testid="comments-terminal-state"]')
    expect(term1.attributes('role')).toBe('status')
    expect(term1.text()).toContain('原动态或评论区已不存在')
    expect(w1.text()).not.toContain('Bilibili returned API code')
    expect(w1.text()).not.toContain('啥都木有')
    expect(w1.findAll('button').some((b) => b.text().includes('重试'))).toBe(false)
    expect(w1.find('textarea.composer-input').exists()).toBe(false)
    w1.unmount()

    // 2. COMMENTS_DISABLED (12002) -> calm terminal state, 0 retry button, 0 composer
    listSpy.mockRejectedValueOnce(
      new AppError('COMMENTS_DISABLED', false, 'Bilibili returned API code 12002: 评论区已关闭'),
    )
    const w2 = mount(CommentSection, {
      props: { oid: '999000222', replyType: 17, forceShow: true, hideHeading: true },
      global: {
        plugins: [pinia, router],
        provide: { [SERVICES_KEY as symbol]: services },
      },
    })
    await flushPromises()
    const term2 = w2.get('[data-testid="comments-terminal-state"]')
    expect(term2.text()).toContain('该内容已关闭评论区')
    expect(w2.text()).not.toContain('Bilibili returned API code')
    expect(w2.findAll('button').some((b) => b.text().includes('重试'))).toBe(false)
    expect(w2.find('textarea.composer-input').exists()).toBe(false)
    w2.unmount()

    // 3. Transient internal error -> humanized Chinese fallback (NO raw English leak) AND keeps retry button!
    listSpy.mockRejectedValueOnce(
      new AppError('SOURCE_ERROR', true, 'Bilibili returned API code -500: internal server error'),
    )
    const w3 = mount(CommentSection, {
      props: { oid: '999000333', replyType: 17, forceShow: true, hideHeading: true },
      global: {
        plugins: [pinia, router],
        provide: { [SERVICES_KEY as symbol]: services },
      },
    })
    await flushPromises()
    const errBox = w3.get('[data-testid="comments-error-state"]')
    expect(errBox.text()).toContain('评论加载失败')
    expect(w3.text()).not.toContain('Bilibili returned API code')
    expect(errBox.findAll('button').some((b) => b.text().includes('重试'))).toBe(true)
    w3.unmount()
  })

  it('measures real clamped visual overflow via ResizeObserver for 展开全文 and preserves portrait aspect ratio on single images (UXB-11, UXB-12)', async () => {
    const callbacks: Array<() => void> = []
    const OriginalResizeObserver = globalThis.ResizeObserver
    class MockResizeObserver {
      private cb: () => void
      constructor(cb: ResizeObserverCallback) {
        this.cb = () => cb([], this as unknown as ResizeObserver)
        callbacks.push(this.cb)
      }
      observe() {}
      unobserve() {}
      disconnect() {}
    }
    vi.stubGlobal('ResizeObserver', MockResizeObserver)

    try {
      const baseItem: DynamicFeedItem = {
        id: 'dyn-overflow-1',
        kind: 'draw',
        authorMid: '10001',
        authorName: '声场实验室',
        authorAvatarUrl: '',
        pubTs: 1_710_000_000,
        pubTimeLabel: '10分钟前',
        text: '这是一段超过220字的桌面端测试文本，在宽屏卡片里实际只占四行不会溢出，但在窄屏手机下会超过六行需要折叠展开。'.repeat(5),
        emotes: {},
        images: [{ url: 'https://example.com/poster-portrait.jpg', width: 500, height: 1000 }],
        video: null,
        live: null,
        pgc: null,
        hasFullArticle: false,
        title: null,
        orig: null,
        commentIdStr: '1001',
        commentType: 11,
        likeCount: 12,
        commentCount: 3,
        forwardCount: 1,
        liked: false,
      }

      const wrapper = mount(DynamicFeedCard, {
        props: { item: baseItem },
      })
      await nextTick()

      // Single portrait image (1:2) reserves exact bounded width + aspect ratio before lazy decode (UXB-12, R2-S2-06)
      const grid = wrapper.get('[data-testid="dynamic-image-grid"]')
      expect(grid.classes()).toContain('is-single')
      const thumbBtn = wrapper.get('[data-testid="dynamic-image-thumb"]')
      expect(thumbBtn.attributes('style')).toContain('width: 10rem')
      const img = wrapper.get('[data-testid="dynamic-image-thumb"] img')
      expect(img.attributes('width')).toBe('500')
      expect(img.attributes('height')).toBe('1000')
      expect(img.attributes('style')).toContain('width: 100%')
      expect(img.attributes('style')).toContain('aspect-ratio: 0.5')

      // Desktop wide layout: >220 chars fits in 4 lines -> scrollHeight === clientHeight -> NO 展开全文 no-op button
      const textEl = wrapper.get('.dynamic-text').element as HTMLElement
      let simulatedClientHeight = 96
      let simulatedScrollHeight = 96
      let simulatedClientWidth = 620
      Object.defineProperty(textEl, 'clientHeight', { configurable: true, get: () => simulatedClientHeight })
      Object.defineProperty(textEl, 'scrollHeight', { configurable: true, get: () => simulatedScrollHeight })
      Object.defineProperty(textEl, 'clientWidth', { configurable: true, get: () => simulatedClientWidth })

      callbacks.forEach((cb) => cb())
      await nextTick()
      expect(wrapper.find('.expand-text-btn').exists()).toBe(false)

      // Phone 320px/390px layout: wraps to 9 lines clamped at 6 -> scrollHeight > clientHeight + 1 -> shows 展开全文
      simulatedClientWidth = 310
      simulatedClientHeight = 142
      simulatedScrollHeight = 214
      callbacks.forEach((cb) => cb())
      await nextTick()

      const expandBtn = wrapper.get('.expand-text-btn')
      expect(expandBtn.text()).toBe('展开全文')
      expect(wrapper.get('.dynamic-text').classes()).toContain('is-clamped')

      await expandBtn.trigger('click')
      await nextTick()
      expect(wrapper.get('.expand-text-btn').text()).toBe('收起')
      expect(wrapper.get('.dynamic-text').classes()).not.toContain('is-clamped')

      wrapper.unmount()
    } finally {
      if (OriginalResizeObserver) {
        vi.stubGlobal('ResizeObserver', OriginalResizeObserver)
      } else {
        vi.unstubAllGlobals()
      }
    }
  })

  it('reserves exact bounded box dimensions on single portrait, landscape, small, and forwarded images before decode (R2-S2-06)', async () => {
    const makeSingleImageItem = (
      id: string,
      image: { url: string; width: number; height: number },
    ): DynamicFeedItem => ({
      id,
      kind: 'draw',
      authorMid: '10001',
      authorName: '声场实验室',
      authorAvatarUrl: '',
      pubTs: 1_710_000_000,
      pubTimeLabel: '刚刚',
      text: '单图测试',
      emotes: {},
      images: [image],
      video: null,
      live: null,
      pgc: null,
      hasFullArticle: false,
      title: null,
      orig: null,
      commentIdStr: id,
      commentType: 11,
      likeCount: 1,
      commentCount: 0,
      forwardCount: 0,
      liked: false,
    })

    // 600x1200 portrait -> height-capped at 20rem => width 10rem, ratio 0.5 (160x320)
    const portrait = mount(DynamicFeedCard, {
      props: { item: makeSingleImageItem('dyn-p', { url: 'https://example.com/p.jpg', width: 600, height: 1200 }) },
    })
    expect(portrait.get('[data-testid="dynamic-image-thumb"]').attributes('style')).toContain('width: 10rem')
    expect(portrait.get('[data-testid="dynamic-image-thumb"] img').attributes('style')).toContain('aspect-ratio: 0.5')
    portrait.unmount()

    // 1920x1080 landscape -> width-capped at 22rem, ratio 1.7778
    const landscape = mount(DynamicFeedCard, {
      props: { item: makeSingleImageItem('dyn-l', { url: 'https://example.com/l.jpg', width: 1920, height: 1080 }) },
    })
    expect(landscape.get('[data-testid="dynamic-image-thumb"]').attributes('style')).toContain('width: 22rem')
    expect(landscape.get('[data-testid="dynamic-image-thumb"] img').attributes('style')).toContain('aspect-ratio: 1.7778')
    landscape.unmount()

    // 200x150 small image -> preserved at natural 12.5rem without upscaling
    const small = mount(DynamicFeedCard, {
      props: { item: makeSingleImageItem('dyn-s', { url: 'https://example.com/s.jpg', width: 200, height: 150 }) },
    })
    expect(small.get('[data-testid="dynamic-image-thumb"]').attributes('style')).toContain('width: 12.5rem')
    expect(small.get('[data-testid="dynamic-image-thumb"] img').attributes('style')).toContain('aspect-ratio: 1.3333')
    small.unmount()

    // Forwarded card single portrait image also reserves bounded box
    const forward = mount(DynamicFeedCard, {
      props: {
        item: {
          ...makeSingleImageItem('dyn-f', { url: 'https://example.com/ignored.jpg', width: 0, height: 0 }),
          kind: 'forward',
          images: [],
          orig: {
            id: 'orig-1',
            kind: 'draw',
            authorMid: '10002',
            authorName: '原作者',
            text: '原动态',
            emotes: {},
            video: null,
            images: [{ url: 'https://example.com/orig-p.jpg', width: 600, height: 1200 }],
            live: null,
            pgc: null,
            hasFullArticle: false,
            deleted: false,
            deletedReason: null,
          },
        },
      },
    })
    expect(forward.get('.image-grid.is-orig .grid-image-btn').attributes('style')).toContain('width: 10rem')
    expect(forward.get('.image-grid.is-orig .grid-image').attributes('style')).toContain('aspect-ratio: 0.5')
    forward.unmount()
  })
})
