import { flushPromises, mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { defineComponent, nextTick } from 'vue'
import { createMemoryHistory, createRouter } from 'vue-router'
import { mockWebPipeline } from '@test/mockWebPipeline'
import { MockNativeTransport } from '@test/MockNativeTransport'
import CommentSection from '@/components/comments/CommentSection.vue'
import ModalDialog from '@/components/ModalDialog.vue'
import { UiPopover } from '@/components/ui'
import { SERVICES_KEY } from '@/services/context'
import { NativeServices } from '@/services/NativeServices'
import { useAuthStore } from '@/stores/auth'
import { QUICK_EMOJIS } from '@/stores/emotes'
import { AppError } from '@/types/app'

async function createTestContext(authenticated = true) {
  const pinia = createPinia()
  setActivePinia(pinia)
  const transport = new MockNativeTransport({ jobTickMs: 1 })
  const services = new NativeServices(transport, mockWebPipeline)
  const authStore = useAuthStore(pinia)
  if (authenticated) {
    authStore.replace('authenticated', {
      userId: '10086',
      displayName: '测试用户',
      avatarId: '',
    })
  } else {
    authStore.replace('anonymous', null)
  }

  const router = createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: '/', component: defineComponent({ template: '<div />' }) },
      { path: '/login', component: defineComponent({ template: '<div />' }) },
      { path: '/space/:mid', component: defineComponent({ template: '<div />' }) },
    ],
  })
  await router.push('/')
  await router.isReady()

  return { pinia, services, authStore, router }
}

describe('Sprint 23 Pillar 3: BiliEmotePicker official graphical emote panel (main + sub-reply)', () => {
  afterEach(() => {
    vi.restoreAllMocks()
    document.body.innerHTML = ''
  })

  it('issues 0 emotePanel RPCs on initial mount, lazy-loads on first Smile click, and reuses stored packages on reopen', async () => {
    const { pinia, services, router } = await createTestContext(true)
    const emoteSpy = vi.spyOn(services.comments, 'emotePanel')

    const wrapper = mount(CommentSection, {
      props: { videoId: 'video-1', aid: 100_001 },
      global: {
        plugins: [pinia, router],
        provide: { [SERVICES_KEY as symbol]: services },
      },
      attachTo: document.body,
    })
    await flushPromises()

    // Strict lazy-loading gate: 0 DOM & 0 RPC before clicking Smile trigger
    expect(emoteSpy).not.toHaveBeenCalled()
    expect(wrapper.find('[data-testid="bili-emote-picker"]').exists()).toBe(false)

    // First click opens picker and triggers exactly 1 emotePanel('reply') RPC
    const trigger = wrapper.get('button[aria-label="选择表情"]')
    await trigger.trigger('click')
    expect(wrapper.find('[data-testid="bili-emote-picker"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="emote-loading-skeleton"]').exists()).toBe(true)

    await flushPromises()
    expect(emoteSpy).toHaveBeenCalledTimes(1)
    expect(emoteSpy).toHaveBeenCalledWith('reply')
    expect(wrapper.find('[data-testid="emote-grid"]').exists()).toBe(true)
    expect(wrapper.findAll('[data-testid="emote-item"]').length).toBe(5)

    // Close and reopen -> reuses store cache with 0 additional RPCs
    await trigger.trigger('click')
    expect(wrapper.find('[data-testid="bili-emote-picker"]').exists()).toBe(false)
    await trigger.trigger('click')
    await flushPromises()
    expect(wrapper.find('[data-testid="emote-grid"]').exists()).toBe(true)
    expect(emoteSpy).toHaveBeenCalledTimes(1)

    wrapper.unmount()
  })

  it('renders small/large/kaomoji packages without closing popover on tab switch and degrades broken images to text', async () => {
    const { pinia, services, router } = await createTestContext(true)

    const wrapper = mount(CommentSection, {
      props: { videoId: 'video-1', aid: 100_001 },
      global: {
        plugins: [pinia, router],
        provide: { [SERVICES_KEY as symbol]: services },
      },
      attachTo: document.body,
    })
    await flushPromises()

    await wrapper.get('button[aria-label="选择表情"]').trigger('click')
    await flushPromises()

    // Package 1: 小黄脸 (size === 1) with no-referrer + lazy + async attributes
    const smallGrid = wrapper.get('[data-testid="emote-grid"]')
    expect(smallGrid.classes()).toContain('is-small')
    const firstImg = smallGrid.get('img.emote-img')
    expect(firstImg.attributes('referrerpolicy')).toBe('no-referrer')
    expect(firstImg.attributes('loading')).toBe('lazy')
    expect(firstImg.attributes('decoding')).toBe('async')
    expect(firstImg.attributes('alt')).toBe('[doge]')

    // Simulate broken image -> degrades cleanly to emote.text without leaving broken <img>
    await firstImg.trigger('error')
    await nextTick()
    const firstItem = smallGrid.findAll('[data-testid="emote-item"]')[0]!
    expect(firstItem.find('img').exists()).toBe(false)
    expect(firstItem.text()).toContain('[doge]')

    // Switch to Package 2 (热词系列, size === 2): popover MUST stay open (@click.stop)
    const largeTab = wrapper.get('[data-testid="emote-pkg-tab-2"]')
    await largeTab.trigger('click')
    await nextTick()
    expect(wrapper.find('[data-testid="bili-emote-picker"]').exists()).toBe(true)
    expect(largeTab.attributes('aria-selected')).toBe('true')
    const largeGrid = wrapper.get('[data-testid="emote-grid"]')
    expect(largeGrid.classes()).toContain('is-large')
    expect(largeGrid.findAll('img.emote-img.is-large')).toHaveLength(2)
    expect(largeGrid.text()).toContain('妙啊')

    // Switch to Package 4 (颜文字, isText === true): renders pure text chips & stays open
    const kaomojiTab = wrapper.get('[data-testid="emote-pkg-tab-4"]')
    await kaomojiTab.trigger('click')
    await nextTick()
    expect(wrapper.find('[data-testid="bili-emote-picker"]').exists()).toBe(true)
    const textGrid = wrapper.get('[data-testid="emote-grid"]')
    expect(textGrid.classes()).toContain('is-text')
    expect(textGrid.findAll('img')).toHaveLength(0)
    expect(textGrid.text()).toContain('( ゜- ゜)つロ')

    wrapper.unmount()
  })

  it('inserts selected emote at exact main composer cursor position and populates recent section', async () => {
    const { pinia, services, router } = await createTestContext(true)

    const wrapper = mount(CommentSection, {
      props: { videoId: 'video-1', aid: 100_001 },
      global: {
        plugins: [pinia, router],
        provide: { [SERVICES_KEY as symbol]: services },
      },
      attachTo: document.body,
    })
    await flushPromises()

    const composer = wrapper.get('textarea[aria-label="发表评论"]')
    const textareaEl = composer.element as HTMLTextAreaElement
    await composer.setValue('你好世界')
    textareaEl.focus()
    textareaEl.setSelectionRange(2, 2)

    await wrapper.get('button[aria-label="选择表情"]').trigger('click')
    await flushPromises()

    // Click [doge] -> inserts cleanly between 你好 and 世界, keeps picker open & records recent
    const dogeBtn = wrapper.get('[data-testid="emote-item"][data-emote-text="[doge]"]')
    await dogeBtn.trigger('click')
    await nextTick()

    expect(textareaEl.value).toBe('你好[doge]世界')
    expect(textareaEl.selectionStart).toBe(2 + '[doge]'.length)
    expect(wrapper.find('[data-testid="bili-emote-picker"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="emote-recent-section"]').exists()).toBe(true)

    // Consecutive selection inserts right after previous emote
    const miaoBtn = wrapper.get('[data-testid="emote-item"][data-emote-text="[妙啊]"]')
    await miaoBtn.trigger('click')
    await nextTick()
    expect(textareaEl.value).toBe('你好[doge][妙啊]世界')

    wrapper.unmount()
  })

  it('integrates BiliEmotePicker into sub-reply composer with cursor insertion and Escape isolation', async () => {
    const { pinia, services, router } = await createTestContext(true)

    const wrapper = mount(CommentSection, {
      props: { videoId: 'video-1', aid: 100_001 },
      global: {
        plugins: [pinia, router],
        provide: { [SERVICES_KEY as symbol]: services },
      },
      attachTo: document.body,
    })
    await flushPromises()

    // Open sub-reply composer on first comment
    const replyBtns = wrapper.findAll('button[aria-label="回复评论"]')
    await replyBtns[0]!.trigger('click')
    await nextTick()

    const replyComposer = wrapper.get('form.reply-composer')
    const replyTextarea = replyComposer.get('textarea.reply-textarea')
    const replyEl = replyTextarea.element as HTMLTextAreaElement
    await replyTextarea.setValue('赞同观点')
    replyEl.focus()
    replyEl.setSelectionRange(2, 2)

    // Open reply emoji popover
    const replyEmojiTrigger = replyComposer.get('[data-testid="reply-emoji-popover"] button[aria-label="选择回复表情"]')
    await replyEmojiTrigger.trigger('click')
    await flushPromises()

    const picker = replyComposer.get('[data-testid="bili-emote-picker"]')
    const smileItem = picker.get('[data-testid="emote-item"][data-emote-text="[笑哭]"]')
    await smileItem.trigger('click')
    await nextTick()

    expect(replyEl.value).toBe('赞同[笑哭]观点')
    expect(replyEl.selectionStart).toBe(2 + '[笑哭]'.length)

    // Pressing Escape closes ONLY the emote popover, NEVER destroying the reply composer or draft
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }))
    await nextTick()
    expect(replyComposer.find('[data-testid="bili-emote-picker"]').exists()).toBe(false)
    expect(wrapper.find('form.reply-composer').exists()).toBe(true)
    expect((wrapper.get('textarea.reply-textarea').element as HTMLTextAreaElement).value).toBe('赞同[笑哭]观点')

    wrapper.unmount()
  })

  it('falls back seamlessly to 12 QUICK_EMOJIS on network failure and recovers on retry', async () => {
    const { pinia, services, router } = await createTestContext(true)
    const emoteSpy = vi.spyOn(services.comments, 'emotePanel')
    emoteSpy.mockRejectedValueOnce(new AppError('NETWORK_OFFLINE', true, 'network failed'))

    const wrapper = mount(CommentSection, {
      props: { videoId: 'video-1', aid: 100_001 },
      global: {
        plugins: [pinia, router],
        provide: { [SERVICES_KEY as symbol]: services },
      },
      attachTo: document.body,
    })
    await flushPromises()

    await wrapper.get('button[aria-label="选择表情"]').trigger('click')
    await flushPromises()

    // Fallback renders all 12 QUICK_EMOJIS and humanized Chinese text (no raw code)
    const fallbackGrid = wrapper.get('[data-testid="emote-fallback-grid"]')
    const fallbackItems = fallbackGrid.findAll('[data-testid="emote-item"]')
    expect(fallbackItems).toHaveLength(QUICK_EMOJIS.length)
    expect(wrapper.get('[data-testid="bili-emote-picker"]').text()).not.toContain('NETWORK_OFFLINE')

    // Fallback item still inserts into comment draft cleanly
    await fallbackItems[0]!.trigger('click')
    await nextTick()
    expect((wrapper.get('textarea[aria-label="发表评论"]').element as HTMLTextAreaElement).value).toBe('[doge]')

    // Clicking retry stays open (@click.stop) and recovers official graphical emotes
    await wrapper.get('[data-testid="emote-retry-btn"]').trigger('click')
    await flushPromises()
    expect(emoteSpy).toHaveBeenCalledTimes(2)
    expect(wrapper.find('[data-testid="bili-emote-picker"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="emote-grid"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="emote-fallback-grid"]').exists()).toBe(false)

    wrapper.unmount()
  })

  it('invalidates cached emote packages automatically when auth user changes', async () => {
    const { pinia, services, authStore, router } = await createTestContext(true)
    const emoteSpy = vi.spyOn(services.comments, 'emotePanel')

    const wrapper = mount(CommentSection, {
      props: { videoId: 'video-1', aid: 100_001 },
      global: {
        plugins: [pinia, router],
        provide: { [SERVICES_KEY as symbol]: services },
      },
      attachTo: document.body,
    })
    await flushPromises()

    // Load once as user 10086
    const trigger = wrapper.get('button[aria-label="选择表情"]')
    await trigger.trigger('click')
    await flushPromises()
    expect(emoteSpy).toHaveBeenCalledTimes(1)

    // Switch authenticated user while picker is open -> invalidates cache and reloads
    authStore.replace('authenticated', {
      userId: '20099',
      displayName: '新账号',
      avatarId: '',
    })
    await flushPromises()
    expect(emoteSpy).toHaveBeenCalledTimes(2)

    // Close picker, switch to user 30011 while closed -> 0 background RPC until reopened
    await trigger.trigger('click')
    expect(wrapper.find('[data-testid="bili-emote-picker"]').exists()).toBe(false)
    authStore.replace('authenticated', {
      userId: '30011',
      displayName: '第三个账号',
      avatarId: '',
    })
    await flushPromises()
    expect(emoteSpy).toHaveBeenCalledTimes(2)

    // Reopen -> detects auth signature change and fetches fresh packages
    await trigger.trigger('click')
    await flushPromises()
    expect(emoteSpy).toHaveBeenCalledTimes(3)

    wrapper.unmount()
  })

  it('S23-UI-01 / S23-UX2-01: toggles .is-replying on root comment-item for both root and nested sub-reply composers', async () => {
    const { pinia, services, router } = await createTestContext(true)

    const wrapper = mount(CommentSection, {
      props: { videoId: 'video-1', aid: 100_001 },
      global: {
        plugins: [pinia, router],
        provide: { [SERVICES_KEY as symbol]: services },
      },
      attachTo: document.body,
    })
    await flushPromises()

    const rootItem = wrapper.get('.comment-list > article.comment-item')
    expect(rootItem.classes()).not.toContain('is-replying')

    // 1. Click reply on root comment -> root article receives .is-replying
    const rootReplyBtn = rootItem.get(':scope > .comment-body > footer button[aria-label="回复评论"]')
    await rootReplyBtn.trigger('click')
    await nextTick()
    expect(rootItem.classes()).toContain('is-replying')

    // Cancel reply -> removes .is-replying
    await rootItem.get('form.reply-composer button.text-button').trigger('click')
    await nextTick()
    expect(rootItem.classes()).not.toContain('is-replying')

    // 2. Click reply on nested sub-reply -> ancestor root article ALSO receives .is-replying
    const subItem = rootItem.get('.sub-replies article.comment-item.is-sub')
    const subReplyBtn = subItem.get('button[aria-label="回复评论"]')
    await subReplyBtn.trigger('click')
    await nextTick()
    expect(subItem.classes()).toContain('is-replying')
    expect(rootItem.classes()).toContain('is-replying')

    // Cancel nested reply -> clears .is-replying on both
    await subItem.get('form.reply-composer button.text-button').trigger('click')
    await nextTick()
    expect(subItem.classes()).not.toContain('is-replying')
    expect(rootItem.classes()).not.toContain('is-replying')

    wrapper.unmount()
  })

  it('S23-UX2-02: marks BiliEmotePicker root and scroll container data-no-pull-refresh=true and prevents ModalDialog swipe-dismiss', async () => {
    const { pinia, services, router } = await createTestContext(true)
    const emoteSpy = vi.spyOn(services.comments, 'emotePanel')

    // 1. Loading & Ready states carry data-no-pull-refresh="true" on root and scroll container
    const wrapper = mount(CommentSection, {
      props: { videoId: 'video-1', aid: 100_001 },
      global: {
        plugins: [pinia, router],
        provide: { [SERVICES_KEY as symbol]: services },
      },
      attachTo: document.body,
    })
    await flushPromises()

    await wrapper.get('button[aria-label="选择表情"]').trigger('click')
    expect(wrapper.get('[data-testid="bili-emote-picker"]').attributes('data-no-pull-refresh')).toBe('true')
    expect(wrapper.get('.emote-grid-scroll').attributes('data-no-pull-refresh')).toBe('true')

    await flushPromises()
    expect(wrapper.get('[data-testid="bili-emote-picker"]').attributes('data-no-pull-refresh')).toBe('true')
    expect(wrapper.get('.emote-grid-scroll').attributes('data-no-pull-refresh')).toBe('true')
    wrapper.unmount()

    // 2. Fallback error state also carries data-no-pull-refresh="true"
    const ctxErr = await createTestContext(true)
    vi.spyOn(ctxErr.services.comments, 'emotePanel').mockRejectedValueOnce(
      new AppError('NETWORK_OFFLINE', true, 'network failed'),
    )
    const errWrapper = mount(CommentSection, {
      props: { videoId: 'video-1', aid: 100_001 },
      global: {
        plugins: [ctxErr.pinia, ctxErr.router],
        provide: { [SERVICES_KEY as symbol]: ctxErr.services },
      },
      attachTo: document.body,
    })
    await flushPromises()
    await errWrapper.get('button[aria-label="选择表情"]').trigger('click')
    await flushPromises()
    expect(errWrapper.get('[data-testid="bili-emote-picker"]').attributes('data-no-pull-refresh')).toBe('true')
    expect(errWrapper.get('.emote-grid-scroll').attributes('data-no-pull-refresh')).toBe('true')
    errWrapper.unmount()

    // 3. ModalDialog swipe-dismiss ignores downward pointer drag starting inside .ui-popover-content / [data-no-pull-refresh],
    //    while normal header handle drag still dismisses the drawer
    const prevWidth = window.innerWidth
    const dialogProto = HTMLDialogElement.prototype as unknown as Record<string, unknown>
    const prevShowModal = dialogProto.showModal
    const prevClose = dialogProto.close
    dialogProto.showModal = function (this: HTMLDialogElement) {
      this.setAttribute('open', '')
    }
    dialogProto.close = function (this: HTMLDialogElement) {
      this.removeAttribute('open')
    }
    const dispatchPointer = (target: Element, type: string, clientX: number, clientY: number) => {
      const evt = new MouseEvent(type, { bubbles: true, cancelable: true, clientX, clientY })
      Object.defineProperty(evt, 'pointerId', { value: 1 })
      Object.defineProperty(evt, 'pointerType', { value: 'touch' })
      target.dispatchEvent(evt)
    }
    Object.defineProperty(window, 'innerWidth', { value: 390, configurable: true })
    try {
      const dialogWrapper = mount(ModalDialog, {
        props: { title: '动态评论', swipeDismiss: true },
        slots: {
          default: '<div class="ui-popover-content"><div class="emote-grid-scroll" data-no-pull-refresh="true"><button type="button" class="drag-origin">[doge]</button></div></div>',
        },
        attachTo: document.body,
      })
      const origin = dialogWrapper.get('.drag-origin').element
      dispatchPointer(origin, 'pointerdown', 120, 100)
      dispatchPointer(origin, 'pointermove', 120, 220)
      dispatchPointer(origin, 'pointerup', 120, 220)
      await nextTick()
      expect(dialogWrapper.emitted('close')).toBeFalsy()

      // Sanity check: dragging the drawer handle itself still emits close
      const handle = dialogWrapper.get('.drawer-handle').element
      dispatchPointer(handle, 'pointerdown', 120, 40)
      dispatchPointer(handle, 'pointermove', 120, 140)
      dispatchPointer(handle, 'pointerup', 120, 140)
      await nextTick()
      expect(dialogWrapper.emitted('close')).toHaveLength(1)

      dialogWrapper.unmount()
    } finally {
      Object.defineProperty(window, 'innerWidth', { value: prevWidth, configurable: true })
      if (prevShowModal !== undefined) {
        dialogProto.showModal = prevShowModal
      } else {
        delete dialogProto.showModal
      }
      if (prevClose !== undefined) {
        dialogProto.close = prevClose
      } else {
        delete dialogProto.close
      }
    }
    expect(emoteSpy).toHaveBeenCalledTimes(1)
  })

  it('S23-UI-02: UiPopover ignores external scroll within 200ms open settle window and closes after 200ms', async () => {
    let nowMs = 1_000
    vi.spyOn(performance, 'now').mockImplementation(() => nowMs)

    const wrapper = mount(UiPopover, {
      props: { label: '选择表情', align: 'left' },
      slots: {
        trigger: '<span>😀</span>',
        default: '<div data-testid="popover-inner">面板内容</div>',
      },
      attachTo: document.body,
    })

    await wrapper.get('button[aria-label="选择表情"]').trigger('click')
    await nextTick()
    expect(wrapper.find('[data-testid="popover-inner"]').exists()).toBe(true)

    // External scroll at +28ms (within 200ms layout settle window) MUST NOT close popover
    nowMs = 1_028
    document.dispatchEvent(new Event('scroll', { bubbles: true }))
    await nextTick()
    expect(wrapper.find('[data-testid="popover-inner"]').exists()).toBe(true)

    // External scroll at +199ms still within settle window -> stays open
    nowMs = 1_199
    document.dispatchEvent(new Event('scroll', { bubbles: true }))
    await nextTick()
    expect(wrapper.find('[data-testid="popover-inner"]').exists()).toBe(true)

    // External scroll at +250ms (after 200ms settle window) -> closes cleanly
    nowMs = 1_250
    document.dispatchEvent(new Event('scroll', { bubbles: true }))
    await nextTick()
    expect(wrapper.find('[data-testid="popover-inner"]').exists()).toBe(false)

    wrapper.unmount()
  })
})
