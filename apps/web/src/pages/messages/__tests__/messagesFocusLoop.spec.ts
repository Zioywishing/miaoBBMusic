import { defineComponent, nextTick } from 'vue'
import { createMemoryHistory, createRouter } from 'vue-router'
import { mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { useAppBootstrap } from '@/app/bootstrap/useAppBootstrap'
import CommentSection from '@/components/comments/CommentSection.vue'
import MessagesPageView from '@/pages/messages/components/MessagesPageView.vue'
import { useMessagesPage } from '@/pages/messages/hooks/useMessagesPage'
import VideoDetailPage from '@/pages/video-detail/index.vue'
import { SERVICES_KEY } from '@/services/context'
import { NativeServices } from '@/services/NativeServices'
import { useSettingsStore } from '@/stores/settings'
import { AppError } from '@/types/app'
import type { CommentModel } from '@/types/comments'
import type { MessageItem } from '@/types/messages'
import { mockWebPipeline } from '@test/mockWebPipeline'
import { MockNativeTransport } from '@test/MockNativeTransport'

function ensureDomPolyfills() {
  if (typeof HTMLDialogElement !== 'undefined') {
    if (!HTMLDialogElement.prototype.showModal) {
      HTMLDialogElement.prototype.showModal = function showModal(this: HTMLDialogElement) {
        this.setAttribute('open', '')
      }
    }
    if (!HTMLDialogElement.prototype.close) {
      HTMLDialogElement.prototype.close = function close(this: HTMLDialogElement) {
        this.removeAttribute('open')
      }
    }
  }
  if (typeof HTMLElement !== 'undefined' && !HTMLElement.prototype.scrollIntoView) {
    HTMLElement.prototype.scrollIntoView = vi.fn()
  }
}

function makeComment(overrides: Partial<CommentModel> & { rpid: number; message: string }): CommentModel {
  return {
    root: 0,
    parent: 0,
    memberMid: '10002',
    memberName: '吉他手小王',
    memberAvatar: '',
    memberLevel: 5,
    isUp: false,
    isPinned: false,
    emotes: {},
    pictures: [],
    likeCount: 12,
    liked: false,
    replyCount: 0,
    ctime: Math.floor(Date.now() / 1000) - 300,
    location: null,
    repliesPreview: [],
    ...overrides,
  }
}

async function setup() {
  setActivePinia(createPinia())
  ensureDomPolyfills()
  const transport = new MockNativeTransport({ jobTickMs: 1 })
  const services = new NativeServices(transport, mockWebPipeline)
  await useAppBootstrap(services).start()
  return { services, transport }
}

describe('Sprint 18 Pillar 1: Message Focus Loop & Dynamic Comment Drawer', () => {
  beforeEach(() => {
    vi.useRealTimers()
  })

  afterEach(() => {
    vi.useRealTimers()
    vi.restoreAllMocks()
    document.body.innerHTML = ''
  })

  it('Path A: highlights first-page root comment and auto-expands sub-replies to highlight child comment without Path B card', async () => {
    vi.useFakeTimers()
    const { services } = await setup()
    const rawScrollIntoViewSpy = vi.spyOn(HTMLElement.prototype, 'scrollIntoView').mockImplementation(() => {})

    const childReply = makeComment({
      rpid: 3002,
      root: 3001,
      parent: 3001,
      memberName: '排练室鼓手',
      message: '这段副歌鼓点确实干净！',
    })
    const rootComment = makeComment({
      rpid: 3001,
      message: '现场收音质感绝了',
      replyCount: 2,
      repliesPreview: [],
    })

    vi.spyOn(services.comments, 'list').mockResolvedValueOnce({
      aid: 100_001,
      oidStr: '100001',
      replyType: 1,
      total: 1,
      next: 1,
      nextOffset: null,
      isEnd: true,
      pinned: null,
      items: [rootComment],
    })
    const repliesSpy = vi.spyOn(services.comments, 'replies').mockResolvedValueOnce({
      aid: 100_001,
      oidStr: '100001',
      replyType: 1,
      root: rootComment,
      items: [childReply],
      page: 1,
      pageSize: 10,
      total: 1,
      hasMore: false,
    })

    const outerClipped = document.createElement('div')
    outerClipped.style.overflow = 'clip'
    Object.defineProperty(outerClipped, 'clientHeight', { configurable: true, value: 400 })
    Object.defineProperty(outerClipped, 'scrollHeight', { configurable: true, value: 1200 })
    outerClipped.scrollTop = 0

    const scrollSurface = document.createElement('div')
    scrollSurface.setAttribute('data-scroll-surface', 'y')
    scrollSurface.style.overflowY = 'auto'
    scrollSurface.style.overflowX = 'clip'
    Object.defineProperty(scrollSurface, 'clientHeight', { configurable: true, value: 240 })
    Object.defineProperty(scrollSurface, 'scrollHeight', { configurable: true, value: 900 })
    scrollSurface.scrollTop = 0
    const surfaceScrollTo = vi.fn((opts?: ScrollToOptions | number, y?: number) => {
      if (typeof opts === 'object' && opts && typeof opts.top === 'number') {
        scrollSurface.scrollTop = opts.top
      } else if (typeof y === 'number') {
        scrollSurface.scrollTop = y
      }
    })
    scrollSurface.scrollTo = surfaceScrollTo as unknown as typeof scrollSurface.scrollTo
    outerClipped.appendChild(scrollSurface)
    document.body.appendChild(outerClipped)

    const origGetRect = HTMLElement.prototype.getBoundingClientRect
    vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockImplementation(function (this: HTMLElement) {
      if (this === scrollSurface) {
        return { top: 0, bottom: 240, left: 0, right: 320, width: 320, height: 240, x: 0, y: 0, toJSON: () => ({}) } as DOMRect
      }
      if (this.getAttribute('data-comment-rpid') === '3002') {
        return { top: 520, bottom: 560, left: 0, right: 300, width: 300, height: 40, x: 0, y: 520, toJSON: () => ({}) } as DOMRect
      }
      return origGetRect.call(this)
    })

    const wrapper = mount(CommentSection, {
      props: {
        videoId: 'video-path-a',
        aid: 100_001,
        focusRpid: '3002',
        focusRootRpid: '3001',
        forceShow: true,
      },
      global: { provide: { [SERVICES_KEY as symbol]: services } },
      attachTo: scrollSurface,
    })

    await vi.advanceTimersByTimeAsync(0)
    await nextTick()
    await vi.advanceTimersByTimeAsync(0)
    await nextTick()

    expect(repliesSpy).toHaveBeenCalledTimes(1)
    expect(wrapper.find('[data-testid="located-comment-card"]').exists()).toBe(false)

    const targetChildEl = wrapper.get('[data-comment-rpid="3002"]')
    expect(targetChildEl.classes()).toContain('is-focused')
    // Strictly uses closest [data-scroll-surface="y"] and NEVER calls native scrollIntoView()
    expect(rawScrollIntoViewSpy).not.toHaveBeenCalled()
    expect(scrollSurface.scrollTop).toBeGreaterThan(0)
    expect(outerClipped.scrollTop).toBe(0)

    // Focus highlight auto-fades cleanly after 2400ms
    await vi.advanceTimersByTimeAsync(2_400)
    await nextTick()
    expect(targetChildEl.classes()).not.toContain('is-focused')

    wrapper.unmount()
  })

  it('Path B: fetches off-page comment directly via comments.replies (ZERO fake pagination scan), renders heading-free located card, supports like & dismiss', async () => {
    const { services } = await setup()
    const firstPageComment = makeComment({ rpid: 1001, message: '首屏热评' })
    const locatedSub = makeComment({
      rpid: 8802,
      root: 8801,
      parent: 8801,
      memberName: '深夜乐评',
      message: '来自消息通知的目标子回复',
    })
    const locatedRoot = makeComment({
      rpid: 8801,
      message: '来自消息通知的目标主评',
      replyCount: 1,
      likeCount: 5,
      liked: false,
    })

    const listSpy = vi.spyOn(services.comments, 'list').mockResolvedValueOnce({
      aid: 100_001,
      oidStr: '100001',
      replyType: 1,
      total: 100,
      next: 1,
      nextOffset: '1',
      isEnd: false,
      pinned: null,
      items: [firstPageComment],
    })
    const repliesSpy = vi.spyOn(services.comments, 'replies').mockResolvedValueOnce({
      aid: 100_001,
      oidStr: '100001',
      replyType: 1,
      root: locatedRoot,
      items: [locatedSub],
      page: 1,
      pageSize: 20,
      total: 1,
      hasMore: false,
    })
    const likeSpy = vi.spyOn(services.comments, 'like').mockResolvedValueOnce({ rpid: 8801, liked: true })

    const wrapper = mount(CommentSection, {
      props: {
        videoId: 'video-path-b',
        aid: 100_001,
        focusRpid: 8802,
        focusRootRpid: 8801,
        forceShow: true,
      },
      global: { provide: { [SERVICES_KEY as symbol]: services } },
      attachTo: document.body,
    })

    await vi.waitFor(() => {
      expect(wrapper.find('[data-testid="located-comment-card"]').exists()).toBe(true)
    })

    // Strict zero fake pagination scan: list called ONLY ONCE
    expect(listSpy).toHaveBeenCalledTimes(1)
    expect(repliesSpy).toHaveBeenCalledWith(
      expect.objectContaining({ videoId: 'video-path-b', aid: 100_001, root: 8801, page: 1, pageSize: 20 }),
    )

    const card = wrapper.get('[data-testid="located-comment-card"]')
    // Strict zero heading inside located card header
    expect(card.find('.located-comment-head').findAll('h1, h2, h3').length).toBe(0)
    expect(card.text()).toContain('定位评论')
    expect(card.text()).toContain('来自消息通知')
    expect(card.text()).toContain('来自消息通知的目标主评')
    expect(card.get('[data-comment-rpid="8802"]').classes()).toContain('is-focused')

    // Interactive like inside located card works optimistically
    const likeBtn = card.get('[data-comment-rpid="8801"] button[aria-label*="点赞"]')
    await likeBtn.trigger('click')
    await vi.waitFor(() => expect(likeSpy).toHaveBeenCalledWith(expect.objectContaining({ rpid: 8801, liked: true })))
    expect(likeBtn.text()).toContain('6')

    // Dismiss emits dismissFocus & clearFocus and removes located card
    await card.get('[data-testid="located-comment-dismiss"]').trigger('click')
    await nextTick()
    expect(wrapper.find('[data-testid="located-comment-card"]').exists()).toBe(false)
    expect(wrapper.emitted('dismissFocus')).toHaveLength(1)
    expect(wrapper.emitted('clearFocus')).toHaveLength(1)

    wrapper.unmount()
  })

  it('Path C: shows muted dismissible missing notice on COMMENT_NOT_FOUND without blocking main comments', async () => {
    const { services } = await setup()
    vi.spyOn(services.comments, 'list').mockResolvedValueOnce({
      aid: 100_001,
      oidStr: '100001',
      replyType: 1,
      total: 1,
      next: 1,
      nextOffset: null,
      isEnd: true,
      pinned: null,
      items: [makeComment({ rpid: 1001, message: '正常首屏评论不受阻断' })],
    })
    vi.spyOn(services.comments, 'replies').mockRejectedValueOnce(
      new AppError('COMMENT_NOT_FOUND', false, '没有该评论'),
    )

    const wrapper = mount(CommentSection, {
      props: {
        videoId: 'video-path-c',
        aid: 100_001,
        focusRpid: 999_999_999,
        forceShow: true,
      },
      global: { provide: { [SERVICES_KEY as symbol]: services } },
      attachTo: document.body,
    })

    await vi.waitFor(() => {
      expect(wrapper.find('[data-testid="located-comment-missing"]').exists()).toBe(true)
    })
    expect(wrapper.get('[data-testid="located-comment-missing"]').text()).toContain('原评论可能已被删除或折叠')
    // Normal comments still rendered cleanly below
    expect(wrapper.text()).toContain('正常首屏评论不受阻断')

    await wrapper.get('[data-testid="located-missing-dismiss"]').trigger('click')
    await nextTick()
    expect(wrapper.find('[data-testid="located-comment-missing"]').exists()).toBe(false)
    expect(wrapper.emitted('dismissFocus')).toHaveLength(1)

    wrapper.unmount()
  })

  it('opens in-place UiDrawer for 19-digit dynamic notification with single heading and zero ghost backdrop on navigateAway, and handles video/PGC & other safely', async () => {
    const { services } = await setup()
    const router = createRouter({
      history: createMemoryHistory(),
      routes: [
        { path: '/messages', component: { template: '<div />' } },
        { path: '/space/:mid', component: { template: '<div />' } },
        { path: '/video/:videoId', component: { template: '<div />' } },
      ],
    })
    await router.push('/messages')
    await router.isReady()

    const visited: Array<string | { path: string; query?: Record<string, string> }> = []
    const Harness = defineComponent({
      components: { MessagesPageView },
      setup() {
        const page = useMessagesPage(services, (to) => {
          visited.push(to)
        })
        return { page }
      },
      template: `
        <MessagesPageView
          :model="page.vm.value"
          :refresh-handler="page.actions.refresh"
          :load-more-handler="page.actions.loadMore"
          @select-tab="page.actions.selectTab"
          @open-message="page.actions.openMessage"
          @open-actor="page.actions.openActor"
          @go-login="page.actions.goLogin"
          @close-dynamic-drawer="page.actions.closeDynamicDrawer"
          @dismiss-notice="page.actions.dismissFeedbackNotice"
        />
      `,
    })

    const listSpy = vi.spyOn(services.comments, 'list')
    const repliesSpy = vi.spyOn(services.comments, 'replies')

    const wrapper = mount(Harness, {
      global: {
        plugins: [router],
        provide: { [SERVICES_KEY as symbol]: services },
      },
      attachTo: document.body,
    })

    await wrapper.vm.page.actions.onEnter()
    await nextTick()

    // 1. Video/PGC notification with distinct rootRpid -> /video/:id?tab=comments&rpid=...&root=...
    const pgcMsg: MessageItem = {
      id: 9801,
      kind: 'reply',
      actorMid: '10002',
      actorName: '番剧同好',
      actorAvatarUrl: null,
      extraActorsCount: 0,
      title: null,
      content: '这集演出封神了',
      sourceExcerpt: '人生一串',
      time: Math.floor(Date.now() / 1000) - 60,
      target: {
        kind: 'video',
        bvid: 'ep216794',
        aid: 24_439,
        oidStr: '24439',
        replyType: 1,
        rpid: 5502,
        rootRpid: 5501,
        title: '人生一串 第1集',
        coverUrl: null,
        uri: 'https://www.bilibili.com/bangumi/play/ep216794',
      },
    }
    wrapper.vm.page.actions.openMessage(pgcMsg)
    expect(visited[0]).toEqual({
      path: '/video/ep216794',
      query: { tab: 'comments', rpid: '5502', root: '5501' },
    })

    // 2. Dynamic notification (19-digit snowflake oidStr + replyType=17) -> opens in-place UiDrawer!
    const dynamicRow = wrapper.get('[data-testid="message-row-9003"]')
    await dynamicRow.trigger('click')
    await nextTick()

    // Must NOT navigate away
    expect(visited).toHaveLength(1)
    const drawer = wrapper.get('[data-testid="messages-dynamic-drawer"]')
    // Strict single heading (UiDrawer h2 ONLY, 0 headings in CommentSection/located card)
    expect(drawer.findAll('h1, h2, h3')).toHaveLength(1)

    await vi.waitFor(() => {
      expect(listSpy).toHaveBeenCalledWith(
        expect.objectContaining({
          oidStr: '9876543210123456789',
          replyType: 17,
        }),
      )
    })
    await vi.waitFor(() => {
      expect(repliesSpy).toHaveBeenCalledWith(
        expect.objectContaining({
          oidStr: '9876543210123456789',
          replyType: 17,
          root: 2001,
        }),
      )
    })

    // Clicking commenter avatar inside drawer closes drawer BEFORE routing (zero ghost backdrop)
    await vi.waitFor(() => {
      expect(drawer.find('.comment-item .author-name').exists()).toBe(true)
    })
    await drawer.get('.comment-item .author-name').trigger('click')
    await nextTick()
    expect(wrapper.find('[data-testid="messages-dynamic-drawer"]').exists()).toBe(false)

    // 3. Other non-commentable notification (article/专栏) -> honest notice, NEVER hijacks to stranger's space
    const otherMsg: MessageItem = {
      id: 9802,
      kind: 'reply',
      actorMid: '998877',
      actorName: '专栏读者',
      actorAvatarUrl: null,
      extraActorsCount: 0,
      title: null,
      content: '写得太好了',
      sourceExcerpt: '某专栏文章',
      time: Math.floor(Date.now() / 1000) - 120,
      target: {
        kind: 'other',
        bvid: null,
        aid: null,
        oidStr: '123456',
        replyType: 12,
        rpid: 7001,
        rootRpid: 7001,
        title: '音频评测专栏',
        coverUrl: null,
        uri: 'https://www.bilibili.com/read/cv123456',
      },
    }
    const beforeVisited = visited.length
    wrapper.vm.page.actions.openMessage(otherMsg)
    await nextTick()
    expect(visited).toHaveLength(beforeVisited)
    expect(wrapper.get('[data-testid="messages-feedback-notice"]').text()).toContain('暂不支持站内查看')

    wrapper.unmount()
  })

  it('VideoDetailPage forwards ?tab=comments&rpid=&root= (even when showComments is OFF) and cleans URL on dismiss', async () => {
    const { services } = await setup()
    // Simulate user having showComments OFF by default — message jump must still temporarily display comments!
    useSettingsStore().setSwitch('showComments', false)

    const locatedRoot = makeComment({
      rpid: 8801,
      message: '路由定位主评论',
      replyCount: 1,
    })
    const locatedSub = makeComment({
      rpid: 8802,
      root: 8801,
      parent: 8801,
      message: '路由定位目标子回复',
    })

    vi.spyOn(services.comments, 'list').mockResolvedValue({
      aid: 100_001,
      oidStr: '100001',
      replyType: 1,
      total: 10,
      next: 1,
      nextOffset: '1',
      isEnd: false,
      pinned: null,
      items: [makeComment({ rpid: 1001, message: '首屏其他评论' })],
    })
    vi.spyOn(services.comments, 'replies').mockResolvedValue({
      aid: 100_001,
      oidStr: '100001',
      replyType: 1,
      root: locatedRoot,
      items: [locatedSub],
      page: 1,
      pageSize: 20,
      total: 1,
      hasMore: false,
    })

    const router = createRouter({
      history: createMemoryHistory(),
      routes: [
        {
          path: '/video/:videoId',
          component: VideoDetailPage,
          props: true,
          meta: { mediaEntry: true },
        },
      ],
    })
    await router.push({
      path: '/video/video-1',
      query: { tab: 'comments', rpid: '8802', root: '8801' },
    })
    await router.isReady()

    const wrapper = mount(VideoDetailPage, {
      props: { videoId: 'video-1' },
      global: {
        plugins: [router],
        provide: { [SERVICES_KEY as symbol]: services },
      },
      attachTo: document.body,
    })

    await vi.waitFor(() => {
      expect(wrapper.find('[data-testid="located-comment-card"]').exists()).toBe(true)
    })
    expect(wrapper.get('[data-testid="located-comment-card"]').text()).toContain('路由定位目标子回复')

    // Dismissing located card cleans rpid & root via router.replace while preserving tab=comments
    await wrapper.get('[data-testid="located-comment-dismiss"]').trigger('click')
    await vi.waitFor(() => {
      expect(router.currentRoute.value.query.rpid).toBeUndefined()
      expect(router.currentRoute.value.query.root).toBeUndefined()
    })
    expect(router.currentRoute.value.query.tab).toBe('comments')

    wrapper.unmount()
  })

  it('UXC-02: disables content-visibility: auto while focusing target and re-verifies alignment after post-paint layout expansion', async () => {
    vi.useFakeTimers()
    const { services } = await setup()
    const targetComment = makeComment({ rpid: 4010, message: '位于列表深处的目标评论' })
    const items = [
      ...Array.from({ length: 8 }, (_, idx) => makeComment({ rpid: 4001 + idx, message: `前置长评论 ${idx + 1}` })),
      targetComment,
    ]
    vi.spyOn(services.comments, 'list').mockResolvedValueOnce({
      aid: 100_002,
      oidStr: '100002',
      replyType: 1,
      total: items.length,
      next: 1,
      nextOffset: null,
      isEnd: true,
      pinned: null,
      items,
    })

    const scrollSurface = document.createElement('div')
    scrollSurface.setAttribute('data-scroll-surface', 'y')
    scrollSurface.style.overflowY = 'auto'
    scrollSurface.style.overflowX = 'clip'
    Object.defineProperty(scrollSurface, 'clientHeight', { configurable: true, value: 300 })
    Object.defineProperty(scrollSurface, 'scrollHeight', { configurable: true, value: 1800 })
    scrollSurface.scrollTop = 0
    document.body.appendChild(scrollSurface)

    // Simulate preceding comments expanding after initial paint (shifting target down by +320px!)
    let targetOffsetTop = 640
    const origGetRect = HTMLElement.prototype.getBoundingClientRect
    vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockImplementation(function (this: HTMLElement) {
      if (this === scrollSurface) {
        return { top: 0, bottom: 300, left: 0, right: 360, width: 360, height: 300, x: 0, y: 0, toJSON: () => ({}) } as DOMRect
      }
      if (this.getAttribute('data-comment-rpid') === '4010') {
        const top = targetOffsetTop - scrollSurface.scrollTop
        return { top, bottom: top + 60, left: 0, right: 340, width: 340, height: 60, x: 0, y: top, toJSON: () => ({}) } as DOMRect
      }
      return origGetRect.call(this)
    })

    const wrapper = mount(CommentSection, {
      props: {
        videoId: 'video-uxc-02',
        aid: 100_002,
        focusRpid: '4010',
        focusRootRpid: '4010',
        forceShow: true,
      },
      global: { provide: { [SERVICES_KEY as symbol]: services } },
      attachTo: scrollSurface,
    })

    await vi.advanceTimersByTimeAsync(0)
    await nextTick()

    // While targeting, .comment-list MUST carry .is-focusing-target (content-visibility: visible)
    expect(wrapper.get('.comment-list').classes()).toContain('is-focusing-target')
    const firstPassTop = scrollSurface.scrollTop
    expect(firstPassTop).toBeGreaterThan(400)

    // Now simulate late image/sub-reply expansion shifting target down by 320px below viewport
    targetOffsetTop = 960
    await vi.advanceTimersByTimeAsync(200)
    await nextTick()

    // Settled verification pass MUST re-align target cleanly into viewport
    const finalTargetTop = targetOffsetTop - scrollSurface.scrollTop
    expect(finalTargetTop).toBeGreaterThanOrEqual(0)
    expect(finalTargetTop + 60).toBeLessThanOrEqual(300)

    // After 2400ms highlight settle, .is-focusing-target is removed to restore content-visibility: auto
    await vi.advanceTimersByTimeAsync(2_400)
    await nextTick()
    expect(wrapper.get('.comment-list').classes()).not.toContain('is-focusing-target')

    wrapper.unmount()
  })
})
