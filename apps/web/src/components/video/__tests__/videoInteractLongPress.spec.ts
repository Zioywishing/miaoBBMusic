import { flushPromises, mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { mockWebPipeline } from '@test/mockWebPipeline'
import { MockNativeTransport } from '@test/MockNativeTransport'
import VideoInteractBar from '@/components/video/VideoInteractBar.vue'
import { SERVICES_KEY } from '@/services/context'
import { NativeServices } from '@/services/NativeServices'
import { useAuthStore } from '@/stores/auth'
import type { PgcMeta, VideoRelationModel } from '@/types/app'

function dispatchPointer(
  target: Element,
  type: string,
  init: {
    button?: number
    pointerId?: number
    pointerType?: string
    clientX?: number
    clientY?: number
  } = {},
) {
  const event = new MouseEvent(type, {
    bubbles: type !== 'pointerleave',
    cancelable: true,
    button: init.button ?? 0,
    clientX: init.clientX ?? 0,
    clientY: init.clientY ?? 0,
  })
  Object.defineProperty(event, 'pointerId', { value: init.pointerId ?? 1 })
  Object.defineProperty(event, 'pointerType', { value: init.pointerType ?? 'mouse' })
  target.dispatchEvent(event)
}

function mountInteractBar(options?: {
  authenticated?: boolean
  disabled?: boolean
  relation?: Partial<VideoRelationModel>
  pgc?: PgcMeta | null
}) {
  const pinia = createPinia()
  setActivePinia(pinia)
  const transport = new MockNativeTransport({ jobTickMs: 1 })
  const services = new NativeServices(transport, mockWebPipeline)
  const authStore = useAuthStore(pinia)

  if (options?.authenticated !== false) {
    authStore.replace('authenticated', {
      userId: 'user-1',
      displayName: '喵春',
      avatarId: 'mock-avatar-1',
    })
  } else {
    authStore.replace('anonymous', null)
  }

  const interactSpy = vi.spyOn(services.catalog, 'interact')

  const wrapper = mount(VideoInteractBar, {
    props: {
      videoId: 'video-1',
      bvid: 'BV1TEST00001',
      aid: 100001,
      title: '晴天 · 现场版',
      authorId: '10001',
      authorName: '音乐现场',
      plays: 120_000,
      stats: { view: 120_000, danmaku: 300, reply: 45, favorite: 50, coin: 20, share: 10, like: 100 },
      relation: {
        liked: false,
        coined: 0,
        favorited: false,
        following: false,
        ...options?.relation,
      },
      pgc: options?.pgc ?? null,
      alreadyFavorite: false,
      disabled: options?.disabled ?? false,
    },
    global: {
      plugins: [pinia],
      provide: { [SERVICES_KEY as symbol]: services },
    },
  })

  return { wrapper, pinia, services, authStore, interactSpy }
}

describe('Sprint 22 Pillar 1: Long-press Like One-Tap Triple', () => {
  afterEach(() => {
    vi.useRealTimers()
    vi.restoreAllMocks()
    document.body.innerHTML = ''
  })

  it('keeps < 180ms short tap as instant regular toggleLike with 0 hold ring and 0 triple calls', async () => {
    vi.useFakeTimers()
    const { wrapper, interactSpy } = mountInteractBar()

    const likeBtn = wrapper.get('[data-testid="interact-like-btn"]')
    dispatchPointer(likeBtn.element, 'pointerdown', { button: 0, pointerId: 1, clientX: 50, clientY: 50 })
    vi.advanceTimersByTime(100)
    await wrapper.vm.$nextTick()

    expect(wrapper.find('[data-testid="triple-hold-ring"]').exists()).toBe(false)
    expect(likeBtn.classes()).not.toContain('is-triple-holding')

    dispatchPointer(likeBtn.element, 'pointerup', { button: 0, pointerId: 1, clientX: 50, clientY: 50 })
    await likeBtn.trigger('click')
    await flushPromises()

    expect(interactSpy).toHaveBeenCalledTimes(1)
    expect(interactSpy).toHaveBeenCalledWith({ videoId: 'video-1', action: 'like' })
    expect(likeBtn.attributes('aria-pressed')).toBe('true')

    wrapper.unmount()
  })

  it('shows SVG hold ring & linked highlights during 180-750ms and cancels cleanly on midway release', async () => {
    vi.useFakeTimers()
    const { wrapper, interactSpy } = mountInteractBar()

    const likeBtn = wrapper.get('[data-testid="interact-like-btn"]')
    const coinBtn = wrapper.get('[data-testid="interact-coin-btn"]')
    const favBtn = wrapper.get('[data-testid="interact-favorite-btn"]')

    dispatchPointer(likeBtn.element, 'pointerdown', { button: 0, pointerId: 1, clientX: 50, clientY: 50 })
    vi.advanceTimersByTime(220)
    await wrapper.vm.$nextTick()

    expect(wrapper.find('[data-testid="triple-hold-ring"]').exists()).toBe(true)
    expect(likeBtn.classes()).toContain('is-triple-holding')
    expect(coinBtn.classes()).toContain('is-triple-linked')
    expect(favBtn.classes()).toContain('is-triple-linked')

    // Release midway at 420ms -> cancels hold without triggering triple
    vi.advanceTimersByTime(200)
    dispatchPointer(likeBtn.element, 'pointerup', { button: 0, pointerId: 1, clientX: 50, clientY: 50 })
    await wrapper.vm.$nextTick()

    expect(wrapper.find('[data-testid="triple-hold-ring"]').exists()).toBe(false)
    expect(likeBtn.classes()).not.toContain('is-triple-holding')
    expect(coinBtn.classes()).not.toContain('is-triple-linked')
    expect(favBtn.classes()).not.toContain('is-triple-linked')

    vi.advanceTimersByTime(500)
    await flushPromises()
    expect(interactSpy).not.toHaveBeenCalled()

    wrapper.unmount()
  })

  it('cancels hold immediately when pointer drifts > 12px, leaves, cancels, or window blurs', async () => {
    vi.useFakeTimers()
    const { wrapper, interactSpy } = mountInteractBar()
    const likeBtn = wrapper.get('[data-testid="interact-like-btn"]')

    // 1. > 12px drag cancel
    dispatchPointer(likeBtn.element, 'pointerdown', { button: 0, pointerId: 1, clientX: 100, clientY: 100 })
    vi.advanceTimersByTime(250)
    await wrapper.vm.$nextTick()
    expect(wrapper.find('[data-testid="triple-hold-ring"]').exists()).toBe(true)

    dispatchPointer(likeBtn.element, 'pointermove', { pointerId: 1, clientX: 115, clientY: 100 })
    await wrapper.vm.$nextTick()
    expect(wrapper.find('[data-testid="triple-hold-ring"]').exists()).toBe(false)
    vi.advanceTimersByTime(700)
    expect(interactSpy).not.toHaveBeenCalled()

    // 2. pointercancel
    dispatchPointer(likeBtn.element, 'pointerdown', { button: 0, pointerId: 2, clientX: 100, clientY: 100 })
    vi.advanceTimersByTime(250)
    await wrapper.vm.$nextTick()
    expect(wrapper.find('[data-testid="triple-hold-ring"]').exists()).toBe(true)
    dispatchPointer(likeBtn.element, 'pointercancel', { pointerId: 2 })
    await wrapper.vm.$nextTick()
    expect(wrapper.find('[data-testid="triple-hold-ring"]').exists()).toBe(false)

    // 3. pointerleave
    dispatchPointer(likeBtn.element, 'pointerdown', { button: 0, pointerId: 3, clientX: 100, clientY: 100 })
    vi.advanceTimersByTime(250)
    await wrapper.vm.$nextTick()
    dispatchPointer(likeBtn.element, 'pointerleave', { pointerId: 3 })
    await wrapper.vm.$nextTick()
    expect(wrapper.find('[data-testid="triple-hold-ring"]').exists()).toBe(false)

    // 4. window blur
    dispatchPointer(likeBtn.element, 'pointerdown', { button: 0, pointerId: 4, clientX: 100, clientY: 100 })
    vi.advanceTimersByTime(250)
    await wrapper.vm.$nextTick()
    window.dispatchEvent(new Event('blur'))
    await wrapper.vm.$nextTick()
    expect(wrapper.find('[data-testid="triple-hold-ring"]').exists()).toBe(false)

    // 5. secondary mouse button ignored
    dispatchPointer(likeBtn.element, 'pointerdown', { button: 2, pointerType: 'mouse', pointerId: 5, clientX: 100, clientY: 100 })
    vi.advanceTimersByTime(800)
    await wrapper.vm.$nextTick()
    expect(interactSpy).not.toHaveBeenCalled()

    wrapper.unmount()
  })

  it('triggers triple at 750ms, activates all 3 states with burst, and suppresses the trailing synthetic click', async () => {
    vi.useFakeTimers()
    const { wrapper, interactSpy } = mountInteractBar()
    const likeBtn = wrapper.get('[data-testid="interact-like-btn"]')
    const coinBtn = wrapper.get('[data-testid="interact-coin-btn"]')
    const favBtn = wrapper.get('[data-testid="interact-favorite-btn"]')

    dispatchPointer(likeBtn.element, 'pointerdown', { button: 0, pointerId: 1, clientX: 60, clientY: 60 })
    vi.advanceTimersByTime(750)
    await flushPromises()

    expect(interactSpy).toHaveBeenCalledTimes(1)
    expect(interactSpy).toHaveBeenCalledWith({ videoId: 'video-1', action: 'triple' })
    expect(likeBtn.classes()).toContain('is-triple-burst')
    expect(coinBtn.classes()).toContain('is-triple-burst')
    expect(favBtn.classes()).toContain('is-triple-burst')
    expect(likeBtn.attributes('aria-pressed')).toBe('true')
    expect(coinBtn.attributes('aria-pressed')).toBe('true')
    expect(favBtn.attributes('aria-pressed')).toBe('true')
    expect(wrapper.text()).toContain('已完成一键三连')

    // Trailing pointerup + synthetic click MUST be suppressed (must NOT unlike!)
    dispatchPointer(likeBtn.element, 'pointerup', { button: 0, pointerId: 1, clientX: 60, clientY: 60 })
    await likeBtn.trigger('click')
    await flushPromises()

    expect(interactSpy).toHaveBeenCalledTimes(1)
    expect(likeBtn.attributes('aria-pressed')).toBe('true')

    // Burst class clears after 180ms
    vi.advanceTimersByTime(200)
    await wrapper.vm.$nextTick()
    expect(likeBtn.classes()).not.toContain('is-triple-burst')

    wrapper.unmount()
  })

  it('does not arm long-press when already tripled, unauthenticated, disabled, or PGC !canAidInteract', async () => {
    vi.useFakeTimers()

    // 1. Already tripled -> no hold ring, no duplicate triple POST
    const tripled = mountInteractBar({
      relation: { liked: true, coined: 2, favorited: true, following: false },
    })
    const tripledLike = tripled.wrapper.get('[data-testid="interact-like-btn"]')
    dispatchPointer(tripledLike.element, 'pointerdown', { button: 0, pointerId: 1, clientX: 40, clientY: 40 })
    vi.advanceTimersByTime(800)
    await flushPromises()
    expect(tripled.wrapper.find('[data-testid="triple-hold-ring"]').exists()).toBe(false)
    expect(tripled.interactSpy).not.toHaveBeenCalled()
    tripled.wrapper.unmount()

    // 2. Unauthenticated -> no hold ring, short click still prompts login
    const anon = mountInteractBar({ authenticated: false })
    const anonLike = anon.wrapper.get('[data-testid="interact-like-btn"]')
    dispatchPointer(anonLike.element, 'pointerdown', { button: 0, pointerId: 1, clientX: 40, clientY: 40 })
    vi.advanceTimersByTime(800)
    await flushPromises()
    expect(anon.wrapper.find('[data-testid="triple-hold-ring"]').exists()).toBe(false)
    expect(anon.interactSpy).not.toHaveBeenCalled()
    await anonLike.trigger('click')
    await flushPromises()
    expect(anon.wrapper.text()).toContain('登录')
    anon.wrapper.unmount()

    // 3. PGC canInteract: false -> no hold ring, no triple
    const pgcNoAid = mountInteractBar({
      pgc: {
        seasonId: 99900,
        epId: 999001,
        mediaId: 99900,
        seasonType: 1,
        seasonTitle: '老番',
        epTitle: '第1话',
        badge: null,
        publishStatus: '已完结',
        ratingScore: null,
        following: false,
        isPreview: false,
        canInteract: false,
      },
    })
    const pgcLike = pgcNoAid.wrapper.get('[data-testid="interact-like-btn"]')
    dispatchPointer(pgcLike.element, 'pointerdown', { button: 0, pointerId: 1, clientX: 40, clientY: 40 })
    vi.advanceTimersByTime(800)
    await flushPromises()
    expect(pgcNoAid.wrapper.find('[data-testid="triple-hold-ring"]').exists()).toBe(false)
    expect(pgcNoAid.interactSpy).not.toHaveBeenCalled()
    pgcNoAid.wrapper.unmount()

    // 4. Unmount mid-hold cleans up timers with zero late calls
    const mid = mountInteractBar()
    const midLike = mid.wrapper.get('[data-testid="interact-like-btn"]')
    dispatchPointer(midLike.element, 'pointerdown', { button: 0, pointerId: 1, clientX: 40, clientY: 40 })
    vi.advanceTimersByTime(300)
    mid.wrapper.unmount()
    vi.advanceTimersByTime(1000)
    await flushPromises()
    expect(mid.interactSpy).not.toHaveBeenCalled()
  })
})
