import { nextTick } from 'vue'
import { mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { MockNativeTransport } from '@test/MockNativeTransport'
import { mockWebPipeline } from '@test/mockWebPipeline'
import { useAppBootstrap } from '@/app/bootstrap/useAppBootstrap'
import messagesPageViewSource from '@/pages/messages/components/MessagesPageView.vue?raw'
import MessagesPageView from '@/pages/messages/components/MessagesPageView.vue'
import {
  canQuickAction,
  formatQuickReplyMessage,
  useMessagesPage,
} from '@/pages/messages/hooks/useMessagesPage'
import { NativeServices } from '@/services/NativeServices'
import { SERVICES_KEY } from '@/services/context'
import { AppError } from '@/types/app'
import type { MessageItem } from '@/types/messages'

async function setup() {
  setActivePinia(createPinia())
  const transport = new MockNativeTransport({ jobTickMs: 1 })
  const services = new NativeServices(transport, mockWebPipeline)
  await useAppBootstrap(services).start()
  const navigated: Array<string | { path: string; query?: Record<string, string> }> = []
  const page = useMessagesPage(services, (to) => {
    navigated.push(to)
  })
  return { services, transport, page, navigated }
}

function mountMessagesView(
  page: ReturnType<typeof useMessagesPage>,
  services: NativeServices,
) {
  return mount(MessagesPageView, {
    props: {
      model: page.vm.value,
      refreshHandler: page.actions.refresh,
      loadMoreHandler: page.actions.loadMore,
    },
    global: {
      provide: { [SERVICES_KEY as symbol]: services },
    },
    attachTo: document.body,
  })
}

async function syncModel(
  wrapper: ReturnType<typeof mountMessagesView>,
  page: ReturnType<typeof useMessagesPage>,
) {
  await wrapper.setProps({ model: page.vm.value })
  await nextTick()
}

describe('Sprint 22 Pillar 2 — Messages In-Place Quick Like & Accordion Quick Reply', () => {
  beforeEach(() => {
    vi.useRealTimers()
  })

  afterEach(() => {
    vi.useRealTimers()
    vi.restoreAllMocks()
    document.body.innerHTML = ''
  })

  it('enforces strict 0 DOM gating for like tab, system tab, and invalid/non-commentable reply targets', async () => {
    const { services, page } = await setup()

    // Inject an invalid article target + missing rpid target into reply feed alongside valid row
    const invalidOther: MessageItem = {
      id: 9901,
      kind: 'reply',
      actorMid: '10002',
      actorName: '专栏作者',
      actorAvatarUrl: null,
      extraActorsCount: 0,
      title: null,
      content: '专栏评论',
      sourceExcerpt: null,
      time: Math.floor(Date.now() / 1000) - 60,
      target: {
        kind: 'other',
        bvid: null,
        aid: null,
        oidStr: '55555',
        replyType: 12,
        rpid: 7701,
        rootRpid: 7701,
        title: '专栏文章',
        coverUrl: null,
        uri: null,
        liked: false,
      },
    }
    const missingRpid: MessageItem = {
      id: 9902,
      kind: 'reply',
      actorMid: '10002',
      actorName: '失效评论',
      actorAvatarUrl: null,
      extraActorsCount: 0,
      title: null,
      content: '缺少 rpid',
      sourceExcerpt: null,
      time: Math.floor(Date.now() / 1000) - 60,
      target: {
        kind: 'video',
        bvid: 'video-1',
        aid: 100_001,
        oidStr: '100001',
        replyType: 1,
        rpid: 0,
        rootRpid: null,
        title: '视频',
        coverUrl: null,
        uri: null,
        liked: false,
      },
    }
    expect(canQuickAction(invalidOther)).toBe(false)
    expect(canQuickAction(missingRpid)).toBe(false)

    const origReply = services.messages.reply.bind(services.messages)
    vi.spyOn(services.messages, 'reply').mockImplementationOnce(async (input) => {
      const res = await origReply(input)
      return { ...res, items: [...res.items, invalidOther, missingRpid] }
    })

    await page.actions.onEnter()
    const wrapper = mountMessagesView(page, services)
    try {
      // Valid reply rows (9001, 9002, 9003) render inline actions; invalid 9901 & 9902 render strictly 0 DOM
      expect(wrapper.get('[data-testid="message-row-9001"]').find('[data-testid="message-inline-actions"]').exists()).toBe(true)
      expect(wrapper.get('[data-testid="message-row-9003"]').find('[data-testid="message-inline-actions"]').exists()).toBe(true)
      expect(wrapper.get('[data-testid="message-row-9901"]').find('[data-testid="message-inline-actions"]').exists()).toBe(false)
      expect(wrapper.get('[data-testid="message-row-9902"]').find('[data-testid="message-inline-actions"]').exists()).toBe(false)

      // @我的 tab renders inline actions for valid target
      await page.actions.selectTab('at')
      await syncModel(wrapper, page)
      expect(wrapper.get('[data-testid="message-row-9101"]').find('[data-testid="message-inline-actions"]').exists()).toBe(true)

      // 收到的赞 tab: strictly 0 DOM even when row has valid video target + rpid
      await page.actions.selectTab('like')
      await syncModel(wrapper, page)
      expect(wrapper.findAll('[data-testid="message-inline-actions"]')).toHaveLength(0)
      expect(wrapper.findAll('[data-testid="message-quick-like-btn"]')).toHaveLength(0)
      expect(wrapper.findAll('[data-testid="message-quick-reply-btn"]')).toHaveLength(0)
      expect(wrapper.findAll('[data-testid="message-quick-reply-box"]')).toHaveLength(0)

      // 系统通知 tab: strictly 0 DOM
      await page.actions.selectTab('system')
      await syncModel(wrapper, page)
      expect(wrapper.findAll('[data-testid="message-inline-actions"]')).toHaveLength(0)
      expect(wrapper.findAll('[data-testid="message-quick-reply-box"]')).toHaveLength(0)
    } finally {
      wrapper.unmount()
    }
  })

  it('handles quick like with initial liked state, 19-digit dynamic oidStr, concurrency lock, zero row navigation, and atomic rollback with humanized error', async () => {
    const { services, page, navigated } = await setup()
    await page.actions.onEnter()
    const wrapper = mountMessagesView(page, services)

    try {
      // Initial server liked state: 9001=false (赞), 9002=true (已赞)
      const like9001 = wrapper.get('[data-testid="message-row-9001"] [data-testid="message-quick-like-btn"]')
      const like9002 = wrapper.get('[data-testid="message-row-9002"] [data-testid="message-quick-like-btn"]')
      expect(like9001.text()).toContain('赞')
      expect(like9001.attributes('aria-pressed')).toBe('false')
      expect(like9002.text()).toContain('已赞')
      expect(like9002.attributes('aria-pressed')).toBe('true')

      // Concurrency lock: 2 rapid calls while first is pending send only 1 RPC
      let resolveLike: ((val: { rpid: number; liked: boolean }) => void) | null = null
      const likeSpy = vi.spyOn(services.comments, 'like').mockImplementationOnce(
        () =>
          new Promise((resolve) => {
            resolveLike = resolve
          }),
      )

      const row9001 = page.vm.value.items.find((r) => r.id === 9001)!.raw
      // Clicking button emits toggleLike without triggering openMessage navigation
      await like9001.trigger('click')
      expect(wrapper.emitted('openMessage')).toBeUndefined()
      expect(wrapper.emitted('toggleLike')).toHaveLength(1)

      const firstPromise = page.actions.toggleQuickLike(row9001)
      const secondPromise = page.actions.toggleQuickLike(row9001)
      await syncModel(wrapper, page)
      // Optimistically flipped to 已赞 while pending
      expect(wrapper.get('[data-testid="message-row-9001"] [data-testid="message-quick-like-btn"]').attributes('aria-pressed')).toBe('true')
      expect(wrapper.get('[data-testid="message-row-9001"] [data-testid="message-quick-like-btn"]').attributes('disabled')).toBeDefined()
      expect(likeSpy).toHaveBeenCalledTimes(1)
      expect(likeSpy).toHaveBeenCalledWith({
        videoId: 'video-1',
        oidStr: '100001',
        replyType: 1,
        rpid: 1001,
        liked: true,
      })

      resolveLike!({ rpid: 1001, liked: true })
      await Promise.all([firstPromise, secondPromise])
      await syncModel(wrapper, page)
      expect(wrapper.get('[data-testid="message-row-9001"] [data-testid="message-quick-like-btn"]').text()).toContain('已赞')
      expect(navigated).toEqual([])

      // 19-digit dynamic snowflake oidStr (9003): preserves exact string without precision loss
      likeSpy.mockClear()
      const row9003 = page.vm.value.items.find((r) => r.id === 9003)!.raw
      await page.actions.toggleQuickLike(row9003)
      await syncModel(wrapper, page)
      expect(likeSpy).toHaveBeenCalledWith({
        oidStr: '9876543210123456789',
        replyType: 17,
        rpid: 2002,
        liked: true,
      })
      expect(wrapper.get('[data-testid="message-row-9003"] [data-testid="message-quick-like-btn"]').attributes('aria-pressed')).toBe('true')

      // Failure atomic rollback + humanized Chinese notice (0 raw API code leak)
      likeSpy.mockRejectedValueOnce(new Error('Bilibili returned API code -352: risk control'))
      const row9002 = page.vm.value.items.find((r) => r.id === 9002)!.raw
      await page.actions.toggleQuickLike(row9002)
      await syncModel(wrapper, page)
      expect(wrapper.get('[data-testid="message-row-9002"] [data-testid="message-quick-like-btn"]').attributes('aria-pressed')).toBe('true')
      expect(page.vm.value.feedbackNotice).toBeTruthy()
      expect(page.vm.value.feedbackNotice).not.toContain('Bilibili returned API code')
      expect(page.vm.value.feedbackNotice).not.toContain('-352')
    } finally {
      wrapper.unmount()
    }
  })

  it('enforces accordion single-row expansion, tab-switch collapse, Space isolation, and Escape focus restore', async () => {
    const { services, page } = await setup()
    await page.actions.onEnter()
    const wrapper = mountMessagesView(page, services)

    const windowSpaceSpy = vi.fn()
    const onWindowKeydown = (e: KeyboardEvent) => {
      if (e.key === ' ') windowSpaceSpy()
    }
    window.addEventListener('keydown', onWindowKeydown)

    try {
      const row9001 = page.vm.value.items.find((r) => r.id === 9001)!.raw
      const row9003 = page.vm.value.items.find((r) => r.id === 9003)!.raw

      // Clicking 回复 emits toggleQuickReply without opening message
      await wrapper.get('[data-testid="message-row-9001"] [data-testid="message-quick-reply-btn"]').trigger('click')
      expect(wrapper.emitted('openMessage')).toBeUndefined()
      expect(wrapper.emitted('toggleQuickReply')).toHaveLength(1)

      page.actions.toggleQuickReply(row9001)
      await syncModel(wrapper, page)
      expect(wrapper.findAll('[data-testid="message-quick-reply-box"]')).toHaveLength(1)
      expect(wrapper.get('[data-testid="message-row-9001"] [data-testid="message-quick-reply-input"]').element).toBe(
        document.activeElement,
      )

      // Pressing Space inside input MUST NOT bubble to window (MiniPlayerBar) or trigger openMessage
      const inputEl = wrapper.get('[data-testid="message-quick-reply-input"]')
      await inputEl.trigger('keydown', { key: ' ' })
      expect(windowSpaceSpy).not.toHaveBeenCalled()
      expect(wrapper.emitted('openMessage')).toBeUndefined()

      // Accordion: opening 9003 auto-collapses 9001 so strictly 1 box is open
      page.actions.toggleQuickReply(row9003)
      await syncModel(wrapper, page)
      expect(wrapper.findAll('[data-testid="message-quick-reply-box"]')).toHaveLength(1)
      expect(wrapper.get('[data-testid="message-row-9001"]').find('[data-testid="message-quick-reply-box"]').exists()).toBe(false)
      expect(wrapper.get('[data-testid="message-row-9003"]').find('[data-testid="message-quick-reply-box"]').exists()).toBe(true)

      // Escape collapses quick reply and restores focus back to row 9003 trigger button
      await wrapper.get('[data-testid="message-quick-reply-input"]').trigger('keydown', { key: 'Escape' })
      expect(wrapper.emitted('cancelQuickReply')).toHaveLength(1)
      page.actions.cancelQuickReply()
      await syncModel(wrapper, page)
      expect(wrapper.findAll('[data-testid="message-quick-reply-box"]')).toHaveLength(0)
      expect(document.activeElement).toBe(
        wrapper.get('[data-testid="message-row-9003"] [data-testid="message-quick-reply-btn"]').element,
      )

      // Tab switch auto-collapses open quick reply
      page.actions.toggleQuickReply(row9001)
      page.actions.updateReplyDraft('还没发完')
      await syncModel(wrapper, page)
      expect(page.vm.value.activeReplyId).toBe(9001)
      await page.actions.selectTab('at')
      await syncModel(wrapper, page)
      expect(page.vm.value.activeReplyId).toBeNull()
      expect(page.vm.value.replyDraft).toBe('')
    } finally {
      window.removeEventListener('keydown', onWindowKeydown)
      wrapper.unmount()
    }
  })

  it('computes exact root/parent & sub-reply @actorName prefix, supports 19-digit dynamic reply, and preserves draft on failure', async () => {
    // Pure helper checks
    expect(formatQuickReplyMessage('谢谢', '吉他手小王', 1001, 1001)).toBe('谢谢')
    expect(formatQuickReplyMessage('收到！', '城市留声机', 2001, 2002)).toBe('回复 @城市留声机 :收到！')
    expect(formatQuickReplyMessage('回复 @城市留声机 :收到！', '城市留声机', 2001, 2002)).toBe(
      '回复 @城市留声机 :收到！',
    )

    const { services, page } = await setup()
    const postSpy = vi.spyOn(services.comments, 'post')
    await page.actions.onEnter()
    const wrapper = mountMessagesView(page, services)

    try {
      // 1. Top-level video comment reply (9001): root=1001, parent=1001, no @ prefix
      const row9001 = page.vm.value.items.find((r) => r.id === 9001)!.raw
      page.actions.toggleQuickReply(row9001)
      page.actions.updateReplyDraft('感谢认可！')
      await syncModel(wrapper, page)

      // IME composing Enter must NOT submit
      await wrapper.get('[data-testid="message-quick-reply-input"]').trigger('keydown', {
        key: 'Enter',
        isComposing: true,
      })
      expect(wrapper.emitted('submitQuickReply')).toBeUndefined()

      // Real Enter emits submitQuickReply
      await wrapper.get('[data-testid="message-quick-reply-input"]').trigger('keydown', {
        key: 'Enter',
        isComposing: false,
      })
      expect(wrapper.emitted('submitQuickReply')).toHaveLength(1)

      await page.actions.submitQuickReply(row9001)
      await syncModel(wrapper, page)
      expect(postSpy).toHaveBeenCalledWith({
        videoId: 'video-1',
        oidStr: '100001',
        replyType: 1,
        message: '感谢认可！',
        root: 1001,
        parent: 1001,
      })
      expect(page.vm.value.activeReplyId).toBeNull()
      expect(page.vm.value.replyDraft).toBe('')
      expect(page.vm.value.feedbackNotice).toBe('已回复')
      expect(wrapper.get('[data-testid="message-row-9001"] [data-testid="message-replied-badge"]').text()).toBe('已回复')

      // 2. Dynamic sub-reply (9003, 19-digit oidStr, rootRpid=2001 !== rpid=2002):
      // First fail -> MUST keep draft intact and render humanized Chinese inline error!
      const row9003 = page.vm.value.items.find((r) => r.id === 9003)!.raw
      page.actions.toggleQuickReply(row9003)
      page.actions.updateReplyDraft('太治愈啦')
      await syncModel(wrapper, page)

      postSpy.mockRejectedValueOnce(new AppError('COMMENTS_DISABLED', false))
      await page.actions.submitQuickReply(row9003)
      await syncModel(wrapper, page)
      expect(page.vm.value.activeReplyId).toBe(9003)
      expect(page.vm.value.replyDraft).toBe('太治愈啦')
      expect((wrapper.get('[data-testid="message-quick-reply-input"]').element as HTMLInputElement).value).toBe('太治愈啦')
      expect(wrapper.get('[data-testid="message-quick-reply-error"]').text()).toContain('已关闭评论区')

      // Editing draft clears stale inline error
      page.actions.updateReplyDraft('太治愈啦！')
      await syncModel(wrapper, page)
      expect(wrapper.find('[data-testid="message-quick-reply-error"]').exists()).toBe(false)

      // Retry succeeds with exact 19-digit oidStr, replyType=17, root=2001, parent=2002, and 回复 @城市留声机 : prefix
      postSpy.mockClear()
      await page.actions.submitQuickReply(row9003)
      await syncModel(wrapper, page)
      expect(postSpy).toHaveBeenCalledWith({
        oidStr: '9876543210123456789',
        replyType: 17,
        message: '回复 @城市留声机 :太治愈啦！',
        root: 2001,
        parent: 2002,
      })
      expect(page.vm.value.activeReplyId).toBeNull()
      expect(wrapper.get('[data-testid="message-row-9003"] [data-testid="message-replied-badge"]').text()).toBe('已回复')
    } finally {
      wrapper.unmount()
    }
  })

  it('uses focus({ preventScroll: true }) + closest scroll surface on quick reply, clears feedback on selectTab, auto-dismisses success in 3000ms, and enforces accent-ink contrast (UXC-09/10/14c/UXD-12a)', async () => {
    vi.useFakeTimers()
    const { services, page } = await setup()
    await page.actions.onEnter()
    const replyItem = page.vm.value.items.find((row) => row.canInlineInteract)!.raw

    const scrollSurface = document.createElement('div')
    scrollSurface.setAttribute('data-scroll-surface', 'y')
    scrollSurface.style.overflowY = 'auto'
    Object.defineProperty(scrollSurface, 'clientHeight', { configurable: true, value: 400 })
    Object.defineProperty(scrollSurface, 'scrollHeight', { configurable: true, value: 1200 })
    scrollSurface.scrollTop = 100
    document.body.appendChild(scrollSurface)

    const focusSpy = vi.spyOn(HTMLInputElement.prototype, 'focus')
    const wrapper = mount(MessagesPageView, {
      props: {
        model: page.vm.value,
        refreshHandler: page.actions.refresh,
        loadMoreHandler: page.actions.loadMore,
      },
      global: {
        provide: { [SERVICES_KEY as symbol]: services },
      },
      attachTo: scrollSurface,
    })

    try {
      // UXC-09: opening quick reply must call focus({ preventScroll: true })
      page.actions.toggleQuickReply(replyItem)
      await syncModel(wrapper, page)
      await nextTick()
      expect(focusSpy).toHaveBeenCalledWith({ preventScroll: true })

      // UXC-09: tabs rail dynamically toggles overflow fade classes
      const tabsRail = wrapper.get('.messages-tabs')
      const railEl = tabsRail.element as HTMLElement
      Object.defineProperty(railEl, 'clientWidth', { configurable: true, value: 240 })
      Object.defineProperty(railEl, 'scrollWidth', { configurable: true, value: 360 })
      railEl.scrollLeft = 0
      await tabsRail.trigger('scroll')
      expect(tabsRail.classes()).not.toContain('is-overflow-left')
      expect(tabsRail.classes()).toContain('is-overflow-right')

      railEl.scrollLeft = 120
      await tabsRail.trigger('scroll')
      expect(tabsRail.classes()).toContain('is-overflow-left')
      expect(tabsRail.classes()).not.toContain('is-overflow-right')

      // UXC-10: transient success feedback auto-dismisses after 3000ms
      page.actions.updateReplyDraft('收到')
      await page.actions.submitQuickReply(replyItem)
      expect(page.vm.value.feedbackNotice).toBe('已回复')
      vi.advanceTimersByTime(2999)
      expect(page.vm.value.feedbackNotice).toBe('已回复')
      vi.advanceTimersByTime(1)
      expect(page.vm.value.feedbackNotice).toBe('')

      // UXC-10: switching tab immediately clears active feedbackNotice
      page.actions.toggleQuickReply(replyItem)
      page.actions.updateReplyDraft('再回一条')
      await page.actions.submitQuickReply(replyItem)
      expect(page.vm.value.feedbackNotice).toBe('已回复')
      await page.actions.selectTab('at')
      expect(page.vm.value.feedbackNotice).toBe('')

      // UXD-12a: 已赞 color uses var(--accent-ink) for WCAG AA Light Mode contrast
      expect(messagesPageViewSource).toMatch(/\.msg-action-btn\.is-liked\s*\{\s*color:\s*var\(--accent-ink\);/)
    } finally {
      wrapper.unmount()
      scrollSurface.remove()
      vi.useRealTimers()
    }
  })
})
