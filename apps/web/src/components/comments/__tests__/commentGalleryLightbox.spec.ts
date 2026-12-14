import { mockWebPipeline } from '@test/mockWebPipeline'
import { MockNativeTransport } from '@test/MockNativeTransport'
import { flushPromises, mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { nextTick } from 'vue'
import { createMemoryHistory, createRouter } from 'vue-router'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { useAppBootstrap } from '@/app/bootstrap/useAppBootstrap'
import CommentSection from '@/components/comments/CommentSection.vue'
import { NativeServices } from '@/services/NativeServices'
import { SERVICES_KEY } from '@/services/context'
import { useSettingsStore } from '@/stores/settings'
import type { CommentModel } from '@/types/comments'

function firePointer(el: Element, type: string, init: { pointerId: number; clientX: number; clientY: number; pointerType?: string }) {
  const ev = new MouseEvent(type, { bubbles: true, cancelable: true, clientX: init.clientX, clientY: init.clientY })
  Object.defineProperty(ev, 'pointerId', { value: init.pointerId })
  Object.defineProperty(ev, 'pointerType', { value: init.pointerType ?? 'touch' })
  el.dispatchEvent(ev)
}

function makeComment(rpid: number, pictures: string[]): CommentModel {
  return {
    rpid,
    root: 0,
    parent: 0,
    memberMid: '1001',
    memberName: '吉他谱分享',
    memberAvatar: '',
    memberLevel: 6,
    isUp: false,
    isPinned: false,
    message: '附上高清和弦谱',
    ctime: Math.floor(Date.now() / 1000) - 60,
    likeCount: 12,
    liked: false,
    replyCount: 0,
    location: '',
    emotes: {},
    pictures,
    repliesPreview: [],
  }
}

async function mountComments(items: CommentModel[]) {
  const pinia = createPinia()
  setActivePinia(pinia)
  const services = new NativeServices(new MockNativeTransport({ jobTickMs: 1 }), mockWebPipeline)
  await useAppBootstrap(services).start()
  useSettingsStore(pinia).setSwitch('showComments', true)

  vi.spyOn(services.comments, 'list').mockResolvedValue({
    aid: 1001,
    total: items.length,
    next: 0,
    nextOffset: null,
    isEnd: true,
    pinned: null,
    items,
  })

  const router = createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: '/', component: { template: '<div />' } },
      { path: '/space/:mid', component: { template: '<div />' } },
    ],
  })
  await router.push('/')
  await router.isReady()

  const wrapper = mount(CommentSection, {
    props: { videoId: 'BV1gallery01', aid: 1001 },
    global: {
      plugins: [pinia, router],
      provide: { [SERVICES_KEY as symbol]: services },
    },
    attachTo: document.body,
  })
  await flushPromises()
  return { wrapper, services }
}

describe('Sprint 9 UXO #4 — Multi-Image Comment Gallery Lightbox', () => {
  afterEach(() => {
    vi.restoreAllMocks()
    document.body.innerHTML = ''
  })

  it('hides counter and nav chevrons on single-image comment, toggles 2x via button/dblclick, and closes on backdrop with focus restore', async () => {
    const { wrapper } = await mountComments([makeComment(1, ['https://example.com/solo.jpg'])])
    try {
      const thumb = wrapper.get('button.picture-thumb')
      await thumb.trigger('click')

      expect(wrapper.find('[data-testid="comment-lightbox"]').exists()).toBe(true)
      expect(wrapper.get('img.lightbox-image').attributes('src')).toBe('https://example.com/solo.jpg')
      // Single image: strictly 0 counter and 0 nav chevrons
      expect(wrapper.find('[data-testid="lightbox-counter"]').exists()).toBe(false)
      expect(wrapper.find('[data-testid="lightbox-prev"]').exists()).toBe(false)
      expect(wrapper.find('[data-testid="lightbox-next"]').exists()).toBe(false)

      // Single tap on image neither zooms nor closes
      await wrapper.get('img.lightbox-image').trigger('click')
      expect(wrapper.find('[data-testid="comment-lightbox"]').exists()).toBe(true)
      expect(wrapper.get('img.lightbox-image').classes()).not.toContain('is-zoomed')

      // Double-click toggles 2x zoom cleanly
      await wrapper.get('img.lightbox-image').trigger('dblclick')
      expect(wrapper.get('img.lightbox-image').classes()).toContain('is-zoomed')
      expect(wrapper.get('[data-testid="lightbox-zoom-btn"]').attributes('aria-pressed')).toBe('true')

      // Zoom button restores 1x
      await wrapper.get('[data-testid="lightbox-zoom-btn"]').trigger('click')
      expect(wrapper.get('img.lightbox-image').classes()).not.toContain('is-zoomed')

      // Clicking backdrop closes lightbox and restores focus to exact clicked thumbnail
      await wrapper.get('[data-testid="comment-lightbox"]').trigger('click')
      await nextTick()
      expect(wrapper.find('[data-testid="comment-lightbox"]').exists()).toBe(false)
      expect(document.activeElement).toBe(thumb.element)
    } finally {
      wrapper.unmount()
    }
  })

  it('opens multi-image gallery at exact index, supports capture-phase keyboard isolation, swipe with 28px edge guard, and zoomed pan lock', async () => {
    const pics = [
      'https://example.com/chord-1.jpg',
      'https://example.com/chord-2.jpg',
      'https://example.com/chord-3.jpg',
    ]
    const { wrapper } = await mountComments([makeComment(2, pics)])
    const playerBubbleSpy = vi.fn()
    window.addEventListener('keydown', playerBubbleSpy)

    try {
      const thumbs = wrapper.findAll('button.picture-thumb')
      expect(thumbs).toHaveLength(3)

      // Open directly at index 1 -> shows 2 / 3
      await thumbs[1]!.trigger('click')
      expect(wrapper.get('[data-testid="lightbox-counter"]').text()).toBe('2 / 3')
      expect(wrapper.get('img.lightbox-image').attributes('src')).toBe(pics[1])

      // Capture-phase ArrowLeft navigates to 1 / 3 without leaking to Watch Page player shortcuts
      window.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowLeft', bubbles: true, cancelable: true }))
      await nextTick()
      expect(wrapper.get('[data-testid="lightbox-counter"]').text()).toBe('1 / 3')
      expect(playerBubbleSpy).not.toHaveBeenCalled()
      expect((wrapper.get('[data-testid="lightbox-prev"]').element as HTMLButtonElement).disabled).toBe(true)

      // 28px edge-guard: swipe starting at clientX=10 must NOT flip image
      const stage = wrapper.get('[data-testid="lightbox-stage"]')
      firePointer(stage.element, 'pointerdown', { pointerId: 1, clientX: 10, clientY: 200 }); await nextTick()
      firePointer(stage.element, 'pointermove', { pointerId: 1, clientX: 100, clientY: 202 }); await nextTick()
      firePointer(stage.element, 'pointerup', { pointerId: 1, clientX: 100, clientY: 202 }); await nextTick()
      expect(wrapper.get('[data-testid="lightbox-counter"]').text()).toBe('1 / 3')

      // Valid touch swipe left (>= 48px away from edges) advances to 2 / 3
      firePointer(stage.element, 'pointerdown', { pointerId: 2, clientX: 220, clientY: 200 }); await nextTick()
      firePointer(stage.element, 'pointermove', { pointerId: 2, clientX: 140, clientY: 205 }); await nextTick()
      firePointer(stage.element, 'pointerup', { pointerId: 2, clientX: 140, clientY: 205 }); await nextTick()
      expect(wrapper.get('[data-testid="lightbox-counter"]').text()).toBe('2 / 3')

      // Zoomed mode disables gallery swipe and pans image instead
      await wrapper.get('[data-testid="lightbox-zoom-btn"]').trigger('click')
      expect(wrapper.get('img.lightbox-image').classes()).toContain('is-zoomed')
      firePointer(stage.element, 'pointerdown', { pointerId: 3, clientX: 220, clientY: 200 }); await nextTick()
      firePointer(stage.element, 'pointermove', { pointerId: 3, clientX: 100, clientY: 170 }); await nextTick()
      firePointer(stage.element, 'pointerup', { pointerId: 3, clientX: 100, clientY: 170 }); await nextTick()
      expect(wrapper.get('[data-testid="lightbox-counter"]').text()).toBe('2 / 3')
      expect(wrapper.get('img.lightbox-image').attributes('style')).toContain('scale(2)')

      // Capture-phase ArrowRight resets zoom and advances to 3 / 3
      window.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowRight', bubbles: true, cancelable: true }))
      await nextTick()
      expect(wrapper.get('[data-testid="lightbox-counter"]').text()).toBe('3 / 3')
      expect(wrapper.get('img.lightbox-image').classes()).not.toContain('is-zoomed')
      expect((wrapper.get('[data-testid="lightbox-next"]').element as HTMLButtonElement).disabled).toBe(true)

      // Capture-phase Escape closes cleanly and restores focus to thumbnail 1 (without leaking to player)
      window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }))
      await nextTick()
      expect(wrapper.find('[data-testid="comment-lightbox"]').exists()).toBe(false)
      expect(playerBubbleSpy).not.toHaveBeenCalled()
      expect(document.activeElement).toBe(thumbs[1]!.element)

      // Auto-closes on videoId change
      await thumbs[0]!.trigger('click')
      expect(wrapper.find('[data-testid="comment-lightbox"]').exists()).toBe(true)
      await wrapper.setProps({ videoId: 'BV1gallery02' })
      await flushPromises()
      expect(wrapper.find('[data-testid="comment-lightbox"]').exists()).toBe(false)
    } finally {
      window.removeEventListener('keydown', playerBubbleSpy)
      wrapper.unmount()
    }
  })

  it('UXB-13: applies is-dragging class, captures pointer on pan, passes preventScroll on focus restore, and defers dialog.close for leave transition', async () => {
    const { wrapper } = await mountComments([makeComment(3, ['https://example.com/pan.jpg'])])
    try {
      const thumb = wrapper.get('button.picture-thumb')
      const focusSpy = vi.spyOn(thumb.element as HTMLElement, 'focus')
      await thumb.trigger('click')

      const dialog = wrapper.get('[data-testid="comment-lightbox"]').element as HTMLDialogElement
      const closeSpy = vi.fn()
      dialog.close = closeSpy
      const stage = wrapper.get('[data-testid="lightbox-stage"]')
      const captureSpy = vi.fn()
      ;(stage.element as HTMLElement).setPointerCapture = captureSpy

      await wrapper.get('[data-testid="lightbox-zoom-btn"]').trigger('click')
      firePointer(stage.element, 'pointerdown', { pointerId: 7, clientX: 200, clientY: 200, pointerType: 'mouse' })
      await nextTick()
      expect(captureSpy).toHaveBeenCalledWith(7)
      expect(wrapper.get('img.lightbox-image').classes()).toContain('is-dragging')
      expect(stage.classes()).toContain('is-dragging')

      firePointer(stage.element, 'pointermove', { pointerId: 7, clientX: 260, clientY: 240, pointerType: 'mouse' })
      firePointer(stage.element, 'pointerup', { pointerId: 7, clientX: 260, clientY: 240, pointerType: 'mouse' })
      await nextTick()
      expect(wrapper.get('img.lightbox-image').classes()).not.toContain('is-dragging')

      // Closing must NOT call dialog.close() synchronously before Transition leave runs
      await wrapper.get('[data-testid="lightbox-close-btn"]').trigger('click')
      expect(closeSpy).not.toHaveBeenCalled()
      await nextTick()
      expect(focusSpy).toHaveBeenCalledWith({ preventScroll: true })
    } finally {
      wrapper.unmount()
    }
  })
})
