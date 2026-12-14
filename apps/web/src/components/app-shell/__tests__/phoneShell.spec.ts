import { mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { createMemoryHistory, createRouter } from 'vue-router'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { nextTick } from 'vue'
import AppShell from '@/components/app-shell/AppShell.vue'
import MiniPlayerBar from '@/components/media/MiniPlayerBar.vue'
import ModalDialog from '@/components/ModalDialog.vue'
import { useSettingsStore } from '@/stores/settings'
import type { PlayerSession } from '@/types/app'

function makePointerEvent(type: string, init: { clientX: number; clientY: number; pointerId?: number; button?: number; pointerType?: string }): Event {
  const event = new MouseEvent(type, {
    bubbles: true,
    cancelable: true,
    clientX: init.clientX,
    clientY: init.clientY,
    button: init.button ?? 0,
  })
  Object.defineProperty(event, 'pointerId', { value: init.pointerId ?? 1 })
  Object.defineProperty(event, 'pointerType', { value: init.pointerType ?? 'touch' })
  return event
}

async function createTestRouter(initialPath = '/home') {
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: '/home', component: { template: '<div />' } },
      { path: '/following', component: { template: '<div />' } },
      { path: '/search', component: { template: '<div />' } },
      { path: '/history', component: { template: '<div />' } },
      { path: '/favorites', component: { template: '<div />' } },
      { path: '/ranking', component: { template: '<div />' } },
      { path: '/live', component: { template: '<div />' } },
      { path: '/downloads', component: { template: '<div />' } },
      { path: '/messages', component: { template: '<div />' } },
      { path: '/settings', component: { template: '<div />' } },
      { path: '/login', component: { template: '<div />' } },
      { path: '/space/:mid', component: { template: '<div />' } },
      { path: '/video/:videoId', component: { template: '<div />' }, meta: { mediaEntry: true } },
      { path: '/player', component: { template: '<div />' }, meta: { player: true } },
    ],
  })
  await router.push(initialPath)
  await router.isReady()
  return router
}

const SAMPLE_SESSION: PlayerSession = {
  sessionId: 'session-1',
  videoId: 'video-1',
  partId: 'video-1-part-1',
  title: '晴天不插电现场版',
  authorName: '声学现场',
  durationMs: 240_000,
  positionMs: 60_000,
  playing: true,
  quality: 80,
}

describe('Phone Thumb Shell, Auth Deduplication, MiniPlayer Swipe & Drawer Swipe-Down', () => {
  const originalInnerWidth = window.innerWidth

  beforeEach(() => {
    setActivePinia(createPinia())
    Object.defineProperty(window, 'innerWidth', { configurable: true, writable: true, value: 390 })
    if (typeof HTMLDialogElement !== 'undefined') {
      HTMLDialogElement.prototype.showModal ??= function () { this.setAttribute('open', '') }
      HTMLDialogElement.prototype.close ??= function () { this.removeAttribute('open') }
    }
  })

  afterEach(() => {
    Object.defineProperty(window, 'innerWidth', { configurable: true, writable: true, value: originalInnerWidth })
    vi.restoreAllMocks()
  })

  it('respects Law 5 (4-tab default -> 5-tab opt-in), hides bottom nav on Watch/Immersive, and honors mobileNavPosition', async () => {
    const pinia = createPinia()
    setActivePinia(pinia)
    const settingsStore = useSettingsStore(pinia)
    const router = await createTestRouter('/home')

    const wrapper = mount(AppShell, {
      global: { plugins: [pinia, router] },
      props: {
        miniPlayerVisible: true,
        mobileNavPosition: 'auto',
      },
    })

    // Cold-start readiness marker + default 4-tab Law 5 bottom nav
    expect(wrapper.find('[data-testid="app-ready"]').exists()).toBe(true)
    expect(wrapper.classes()).toContain('nav-mode-auto')
    expect(wrapper.classes()).toContain('has-bottom-nav')
    expect(wrapper.classes()).toContain('has-mini-player')

    const bottomNav = wrapper.find('[data-testid="phone-bottom-nav"]')
    expect(bottomNav.exists()).toBe(true)
    expect(bottomNav.classes()).toContain('cols-4')
    expect(bottomNav.findAll('a.bottom-tab').map((el) => el.text())).toEqual(['首页', '搜索', '历史', '收藏'])
    expect(bottomNav.classes()).not.toContain('is-hidden')

    // Opt-in showFollowingNav: true -> expands cleanly to 5 tabs
    settingsStore.setSwitch('showFollowingNav', true)
    await nextTick()
    expect(bottomNav.classes()).toContain('cols-5')
    expect(bottomNav.findAll('a.bottom-tab').map((el) => el.text())).toEqual(['首页', '动态', '搜索', '历史', '收藏'])

    // Watch Stage (/video/:id) hides bottom nav cleanly
    await router.push('/video/BV123')
    await nextTick()
    expect(wrapper.find('[data-testid="phone-bottom-nav"]').classes()).toContain('is-hidden')
    expect(wrapper.classes()).not.toContain('has-bottom-nav')

    // Back to /home + immersive=true (Fullscreen or Desktop PiP) hides bottom nav
    await router.push('/home')
    await nextTick()
    expect(wrapper.find('[data-testid="phone-bottom-nav"]').classes()).not.toContain('is-hidden')
    await wrapper.setProps({ immersive: true })
    expect(wrapper.find('[data-testid="phone-bottom-nav"]').classes()).toContain('is-hidden')

    // mobileNavPosition: top removes bottom nav & restores classic top mode
    await wrapper.setProps({ immersive: false, mobileNavPosition: 'top' })
    expect(wrapper.classes()).toContain('nav-mode-top')
    expect(wrapper.find('[data-testid="phone-bottom-nav"]').exists()).toBe(false)
    wrapper.unmount()
  })

  it('routes topbar auth indicator to /space/:uid when logged in (no Settings duplication) and /login when guest', async () => {
    const pinia = createPinia()
    setActivePinia(pinia)
    const router = await createTestRouter('/home')

    const wrapper = mount(AppShell, {
      global: { plugins: [pinia, router] },
      props: {
        authenticated: false,
      },
    })

    const guestLink = wrapper.find('[data-testid="topbar-auth-link"]')
    expect(guestLink.attributes('href')).toBe('/login')
    expect(guestLink.attributes('aria-label')).toBe('登录 B 站账号')

    await wrapper.setProps({
      authenticated: true,
      userName: '喵春',
      userId: '10001',
      userAvatarUrl: 'avatar-1',
    })
    const authLink = wrapper.find('[data-testid="topbar-auth-link"]')
    expect(authLink.attributes('href')).toBe('/space/10001')
    expect(authLink.attributes('aria-label')).toBe('个人空间：喵春')

    await wrapper.setProps({ userId: '' })
    expect(wrapper.find('[data-testid="topbar-auth-link"]').attributes('href')).toBe('/settings')
    wrapper.unmount()
  })

  it('enforces 28px Android edge back-swipe guard and triggers next/prev on horizontal MiniPlayerBar swipe', async () => {
    const wrapper = mount(MiniPlayerBar, {
      global: { plugins: [createPinia()] },
      props: {
        session: SAMPLE_SESSION,
        canPrev: true,
        canNext: true,
      },
    })
    const mainBtn = wrapper.find('.mini-main').element

    // Left edge guard (clientX = 12 < 28) -> ignored
    mainBtn.dispatchEvent(makePointerEvent('pointerdown', { clientX: 12, clientY: 20 }))
    mainBtn.dispatchEvent(makePointerEvent('pointermove', { clientX: 110, clientY: 22 }))
    mainBtn.dispatchEvent(makePointerEvent('pointerup', { clientX: 110, clientY: 22 }))
    expect(wrapper.emitted('prev')).toBeUndefined()

    // Right edge guard (clientX = 374 > 390 - 28 = 362) -> ignored
    mainBtn.dispatchEvent(makePointerEvent('pointerdown', { clientX: 374, clientY: 20 }))
    mainBtn.dispatchEvent(makePointerEvent('pointermove', { clientX: 280, clientY: 22 }))
    mainBtn.dispatchEvent(makePointerEvent('pointerup', { clientX: 280, clientY: 22 }))
    expect(wrapper.emitted('next')).toBeUndefined()

    // Valid swipe left (-64px) -> emits next and suppresses click open
    mainBtn.dispatchEvent(makePointerEvent('pointerdown', { clientX: 220, clientY: 20 }))
    mainBtn.dispatchEvent(makePointerEvent('pointermove', { clientX: 156, clientY: 22 }))
    mainBtn.dispatchEvent(makePointerEvent('pointerup', { clientX: 156, clientY: 22 }))
    mainBtn.dispatchEvent(new MouseEvent('click', { bubbles: true }))
    expect(wrapper.emitted('next')).toHaveLength(1)
    expect(wrapper.emitted('open')).toBeUndefined()

    // Valid swipe right (+64px) -> emits prev
    mainBtn.dispatchEvent(makePointerEvent('pointerdown', { clientX: 120, clientY: 20 }))
    mainBtn.dispatchEvent(makePointerEvent('pointermove', { clientX: 184, clientY: 22 }))
    mainBtn.dispatchEvent(makePointerEvent('pointerup', { clientX: 184, clientY: 22 }))
    expect(wrapper.emitted('prev')).toHaveLength(1)

    // pointercancel resets cleanly without emitting
    mainBtn.dispatchEvent(makePointerEvent('pointerdown', { clientX: 200, clientY: 20 }))
    mainBtn.dispatchEvent(makePointerEvent('pointermove', { clientX: 130, clientY: 22 }))
    mainBtn.dispatchEvent(makePointerEvent('pointercancel', { clientX: 130, clientY: 22 }))
    expect(wrapper.emitted('next')).toHaveLength(1)
    wrapper.unmount()
  })

  it('dismisses ModalDialog bottom sheet on handle swipe-down while ignoring sliders and scrolled inner containers', async () => {
    const wrapper = mount(ModalDialog, {
      props: { title: '播放队列', swipeDismiss: true },
      slots: {
        default: '<div class="inner-scroll"><p class="scroll-item">Line</p><input type="range" class="plugin-slider" /></div>',
      },
    })

    const dialog = wrapper.find('dialog').element as HTMLDialogElement
    const slider = wrapper.find('.plugin-slider').element
    const innerScroll = wrapper.find('.inner-scroll').element as HTMLElement
    const scrollItem = wrapper.find('.scroll-item').element
    const handle = wrapper.find('[data-testid="drawer-handle"]').element

    // Slider drag must NOT dismiss sheet
    slider.dispatchEvent(makePointerEvent('pointerdown', { clientX: 100, clientY: 100 }))
    dialog.dispatchEvent(makePointerEvent('pointermove', { clientX: 100, clientY: 210 }))
    dialog.dispatchEvent(makePointerEvent('pointerup', { clientX: 100, clientY: 210 }))
    expect(wrapper.emitted('close')).toBeUndefined()

    // Scrolled inner container (scrollTop > 0) must NOT dismiss sheet
    Object.defineProperty(innerScroll, 'scrollHeight', { configurable: true, value: 400 })
    Object.defineProperty(innerScroll, 'clientHeight', { configurable: true, value: 150 })
    innerScroll.scrollTop = 48
    scrollItem.dispatchEvent(makePointerEvent('pointerdown', { clientX: 100, clientY: 100 }))
    dialog.dispatchEvent(makePointerEvent('pointermove', { clientX: 100, clientY: 210 }))
    dialog.dispatchEvent(makePointerEvent('pointerup', { clientX: 100, clientY: 210 }))
    expect(wrapper.emitted('close')).toBeUndefined()

    // Swipe down >= 60px on drawer handle dismisses sheet cleanly
    handle.dispatchEvent(makePointerEvent('pointerdown', { clientX: 195, clientY: 20 }))
    dialog.dispatchEvent(makePointerEvent('pointermove', { clientX: 196, clientY: 105 }))
    dialog.dispatchEvent(makePointerEvent('pointerup', { clientX: 196, clientY: 105 }))
    expect(wrapper.emitted('close')).toHaveLength(1)
    wrapper.unmount()
  })

  it('renders non-blocking -101 session expiry hairline banner when expired, hides in immersive, and emits dismiss (UXO #6)', async () => {
    const pinia = createPinia()
    setActivePinia(pinia)
    const router = await createTestRouter('/home')

    const wrapper = mount(AppShell, {
      global: { plugins: [pinia, router] },
      props: {
        sessionExpired: false,
      },
    })
    expect(wrapper.find('[data-testid="session-expiry-banner"]').exists()).toBe(false)

    await wrapper.setProps({ sessionExpired: true })
    const banner = wrapper.find('[data-testid="session-expiry-banner"]')
    expect(banner.exists()).toBe(true)
    expect(wrapper.classes()).toContain('has-expiry-banner')
    expect(banner.find('a[href="/login"]').exists()).toBe(true)

    await banner.get('button[aria-label="关闭登录过期提示"]').trigger('click')
    expect(wrapper.emitted('dismissSessionExpired')).toHaveLength(1)

    await wrapper.setProps({ immersive: true })
    expect(wrapper.find('[data-testid="session-expiry-banner"]').exists()).toBe(false)
    wrapper.unmount()
  })

  it('keeps /ranking hidden by default (Law 5) and renders Desktop + Phone topbar triggers when showRankingNav is enabled (REF-02)', async () => {
    const pinia = createPinia()
    setActivePinia(pinia)
    const router = await createTestRouter('/home')
    const settingsStore = useSettingsStore(pinia)

    const wrapper = mount(AppShell, {
      global: { plugins: [pinia, router] },
    })

    expect(wrapper.find('[data-testid="topnav-ranking-link"]').exists()).toBe(false)
    expect(wrapper.find('[data-testid="topbar-ranking-link"]').exists()).toBe(false)

    settingsStore.setSwitch('showRankingNav', true)
    await nextTick()

    expect(wrapper.find('[data-testid="topnav-ranking-link"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="topbar-ranking-link"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="topbar-more-optins"]').exists()).toBe(false)
    expect(wrapper.findAll('[data-testid="phone-bottom-nav"] a.bottom-tab').length).toBeLessThanOrEqual(5)
    wrapper.unmount()
  })

  it('folds >= 2 optional mobile topbar entries into a single 更多入口 popover with unread dot and closes on Escape / route change (S3-01)', async () => {
    const pinia = createPinia()
    setActivePinia(pinia)
    const router = await createTestRouter('/home')
    const settingsStore = useSettingsStore(pinia)

    settingsStore.setSwitch('showFollowingNav', true)
    settingsStore.setSwitch('showRankingNav', true)
    settingsStore.setSwitch('showLiveNav', true)
    settingsStore.setSwitch('showDownloadsNav', true)
    settingsStore.setSwitch('showMessagesNav', true)

    const wrapper = mount(AppShell, {
      global: { plugins: [pinia, router] },
      props: {
        mobileNavPosition: 'auto',
        unreadMessagesCount: 3,
      },
    })

    // Single compact trigger in .utilities + desktop messages icon marked folded for mobile
    const trigger = wrapper.find('[data-testid="topbar-more-optins"]')
    expect(trigger.exists()).toBe(true)
    expect(trigger.attributes('aria-expanded')).toBe('false')
    expect(wrapper.find('[data-testid="topbar-more-unread-dot"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="topbar-messages-link"]').classes()).toContain('is-folded-mobile')
    expect(wrapper.findAll('.mobile-optin-link')).toHaveLength(0)

    const menu = wrapper.find('[data-testid="topbar-more-menu"]')
    expect(menu.exists()).toBe(true)
    expect(menu.attributes('aria-hidden')).toBe('true')
    expect(menu.find('[data-testid="topbar-ranking-link"]').exists()).toBe(true)
    expect(menu.find('[data-testid="topbar-live-link"]').exists()).toBe(true)
    expect(menu.find('[data-testid="topbar-downloads-link"]').exists()).toBe(true)
    expect(menu.find('[data-testid="mobile-more-messages-link"]').text()).toContain('消息中心')
    expect(menu.find('.mobile-more-badge').text()).toBe('3')

    // Open menu -> Escape closes it
    await trigger.trigger('click')
    expect(trigger.attributes('aria-expanded')).toBe('true')
    expect(menu.attributes('aria-hidden')).toBe('false')

    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))
    await nextTick()
    expect(trigger.attributes('aria-expanded')).toBe('false')

    // Open menu -> route navigation closes it automatically
    await trigger.trigger('click')
    expect(trigger.attributes('aria-expanded')).toBe('true')
    await router.push('/ranking')
    await nextTick()
    expect(trigger.attributes('aria-expanded')).toBe('false')
    expect(trigger.classes()).toContain('is-active')

    wrapper.unmount()
  })

  it('keeps auth link mounted in nav-mode-top and hides inactive 返回播放 via .unavailable (S3-02, S3-03)', async () => {
    const pinia = createPinia()
    setActivePinia(pinia)
    const router = await createTestRouter('/home')
    const settingsStore = useSettingsStore(pinia)
    settingsStore.setSwitch('showRankingNav', true)
    settingsStore.setSwitch('showLiveNav', true)
    settingsStore.setSwitch('showDownloadsNav', true)

    const wrapper = mount(AppShell, {
      global: { plugins: [pinia, router] },
      props: {
        hasPlayer: false,
        mobileNavPosition: 'top',
        authenticated: true,
        userName: 'MiaoUser',
        userId: '10001',
      },
    })

    expect(wrapper.classes()).toContain('nav-mode-top')
    expect(wrapper.find('[data-testid="topbar-auth-link"]').exists()).toBe(true)
    expect(wrapper.find('a[aria-label="返回播放"]').classes()).toContain('unavailable')

    // Simulate horizontal overflow on .top-nav and verify fade-mask classes toggle reactively
    const topNav = wrapper.find('.top-nav').element as HTMLElement
    Object.defineProperty(topNav, 'clientWidth', { configurable: true, value: 200 })
    Object.defineProperty(topNav, 'scrollWidth', { configurable: true, value: 360 })
    topNav.scrollLeft = 0
    await wrapper.find('.top-nav').trigger('scroll')
    expect(wrapper.find('.top-nav').classes()).toContain('is-overflow-right')
    expect(wrapper.find('.top-nav').classes()).toContain('has-right-fade')
    expect(wrapper.find('.top-nav').classes()).not.toContain('is-overflow-left')
    expect(wrapper.find('.top-nav').classes()).not.toContain('has-left-fade')

    topNav.scrollLeft = 80
    await wrapper.find('.top-nav').trigger('scroll')
    expect(wrapper.find('.top-nav').classes()).toContain('is-overflow-left')
    expect(wrapper.find('.top-nav').classes()).toContain('has-left-fade')
    expect(wrapper.find('.top-nav').classes()).toContain('is-overflow-right')
    expect(wrapper.find('.top-nav').classes()).toContain('has-right-fade')

    topNav.scrollLeft = 160
    await wrapper.find('.top-nav').trigger('scroll')
    expect(wrapper.find('.top-nav').classes()).toContain('is-overflow-left')
    expect(wrapper.find('.top-nav').classes()).toContain('has-left-fade')
    expect(wrapper.find('.top-nav').classes()).not.toContain('is-overflow-right')
    expect(wrapper.find('.top-nav').classes()).not.toContain('has-right-fade')

    wrapper.unmount()
  })

  it('folds even a single opt-in entry into 更多入口 in nav-mode-top so narrow phones preserve all 5 core links (R2-S2-03)', async () => {
    const pinia = createPinia()
    setActivePinia(pinia)
    const router = await createTestRouter('/home')
    const settingsStore = useSettingsStore(pinia)
    settingsStore.setSwitch('showFollowingNav', true)
    settingsStore.setSwitch('showRankingNav', true)

    const wrapper = mount(AppShell, {
      global: { plugins: [pinia, router] },
      props: {
        mobileNavPosition: 'top',
      },
    })

    expect(wrapper.find('[data-testid="topbar-more-optins"]').exists()).toBe(true)
    expect(wrapper.get('[data-testid="topnav-ranking-link"]').classes()).toContain('is-folded-mobile')
    expect(wrapper.find('[data-testid="topbar-more-menu"] [data-testid="topbar-ranking-link"]').exists()).toBe(true)

    // Turning off the single opt-in removes the 更多入口 trigger cleanly
    settingsStore.setSwitch('showRankingNav', false)
    await nextTick()
    expect(wrapper.find('[data-testid="topbar-more-optins"]').exists()).toBe(false)

    wrapper.unmount()
  })
})
