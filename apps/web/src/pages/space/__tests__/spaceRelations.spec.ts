import { flushPromises, mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { defineComponent } from 'vue'
import { createMemoryHistory, createRouter, RouterView } from 'vue-router'
import { mockWebPipeline } from '@test/mockWebPipeline'
import { MockNativeTransport } from '@test/MockNativeTransport'
import { useAppBootstrap } from '@/app/bootstrap/useAppBootstrap'
import SpacePage from '@/pages/space/index.vue'
import { SERVICES_KEY } from '@/services/context'
import { NativeServices } from '@/services/NativeServices'
import { useAuthStore } from '@/stores/auth'
import { AppError } from '@/types/app'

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

async function mountSpaceHost(
  mid: string,
  options: {
    currentUserMid?: string | null
    authenticated?: boolean
    onBeforeMount?: (services: NativeServices) => void
  } = {},
) {
  const pinia = createPinia()
  setActivePinia(pinia)
  const transport = new MockNativeTransport({ jobTickMs: 1 })
  const services = new NativeServices(transport, mockWebPipeline)
  await useAppBootstrap(services).start()
  options.onBeforeMount?.(services)

  const auth = useAuthStore(pinia)
  if (options.authenticated === false) {
    auth.replace('anonymous', null)
  } else {
    auth.replace('authenticated', {
      userId: options.currentUserMid ?? 'user-self-1',
      displayName: '我自己',
      avatarId: '',
    })
  }

  const router = createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: '/space/:mid', component: SpacePage, props: true },
      { path: '/login', component: defineComponent({ template: '<div data-testid="login-view">login</div>' }) },
      { path: '/video/:videoId', component: defineComponent({ template: '<div />' }) },
    ],
  })

  await router.push(`/space/${encodeURIComponent(mid)}`)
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
  return { wrapper, router, services, pinia }
}

afterEach(() => {
  vi.useRealTimers()
  vi.restoreAllMocks()
})

describe('Sprint 17 Pillar 3: Space Following / Followers Relations Drawer & Self Server Search', () => {
  it('upgrades 粉丝/关注 to semantic buttons (leaving 获赞 plain text) and enforces 0 DOM search box on other users & followers tab', async () => {
    const { wrapper, services } = await mountSpaceHost('10001', { currentUserMid: '888888' })
    const followingsSpy = vi.spyOn(services.space, 'followings')
    const followersSpy = vi.spyOn(services.space, 'followers')

    expect(wrapper.find('.profile-actions').exists()).toBe(true)
    const stats = wrapper.get('[data-testid="space-stats-inline"]')
    const fansTrigger = stats.get('[data-testid="space-fans-trigger"]')
    const followTrigger = stats.get('[data-testid="space-following-trigger"]')
    expect(fansTrigger.element.tagName).toBe('BUTTON')
    expect(followTrigger.element.tagName).toBe('BUTTON')
    expect(fansTrigger.attributes('aria-label')).toContain('查看粉丝列表')
    expect(followTrigger.attributes('aria-label')).toContain('查看关注列表')
    // 获赞 MUST remain plain static text (not a button)
    expect(stats.findAll('button')).toHaveLength(2)
    expect(stats.text()).toContain('获赞')

    // Click 粉丝 -> opens drawer directly on followers tab with single heading & 0 search DOM
    await fansTrigger.trigger('click')
    await flushPromises()

    const drawer = wrapper.get('[data-testid="space-relations-drawer"]')
    expect(drawer.findAll('h1, h2, h3').map((el) => el.text())).toEqual(['音乐现场的社交关系'])
    expect(followersSpy).toHaveBeenCalledWith(expect.objectContaining({ mid: '10001', page: 1 }))
    expect(drawer.find('[data-testid="relations-search-box"]').exists()).toBe(false)
    expect(drawer.findAll('[data-testid="relation-user-row"]').length).toBeGreaterThan(0)

    // Switch to 关注 tab on another user's space -> STILL 0 search box DOM!
    const tabs = drawer.findAll('[role="tab"]')
    await tabs[0]!.trigger('click')
    await flushPromises()
    expect(followingsSpy).toHaveBeenCalledWith(expect.objectContaining({ mid: '10001', page: 1 }))
    expect(drawer.find('[data-testid="relations-search-box"]').exists()).toBe(false)

    wrapper.unmount()
  })

  it('shows debounced server search ONLY on self followings tab, isolates Space key, keeps unfollowed row for 1-tap undo, hides self button, and syncs header count', async () => {
    vi.useFakeTimers()
    const { wrapper, services } = await mountSpaceHost('10001', { currentUserMid: '10001' })

    const followingsSpy = vi.spyOn(services.space, 'followings')
    const interactSpy = vi.spyOn(services.catalog, 'interact')

    // Include self row ('10001') in a response to assert self follow button is hidden
    followingsSpy.mockResolvedValueOnce({
      items: [
        {
          mid: '10002',
          name: '原声吉他社',
          avatarId: '',
          sign: '指弹吉他教程',
          following: true,
          mutual: true,
          mtime: 1_700_000_000,
        },
        {
          mid: '10001',
          name: '我自己',
          avatarId: '',
          sign: '本人账号',
          following: false,
          mutual: false,
          mtime: 1_699_999_000,
        },
      ],
      page: 1,
      total: 2,
      hasMore: false,
      privacyHidden: false,
      limitedByPrivacy: false,
    })

    // S17-UX2-01: self space header MUST NOT render follow action button (0 DOM)
    expect(wrapper.find('.profile-actions').exists()).toBe(false)

    const initialFollowText = wrapper.get('[data-testid="space-following-trigger"]').text()
    expect(initialFollowText).toContain('42')

    // Click 关注 -> opens self drawer with single title '我的关注与粉丝' & search input
    await wrapper.get('[data-testid="space-following-trigger"]').trigger('click')
    await flushPromises()

    const drawer = wrapper.get('[data-testid="space-relations-drawer"]')
    expect(drawer.findAll('h1, h2, h3').map((el) => el.text())).toEqual(['我的关注与粉丝'])
    const searchInput = drawer.get('[data-testid="relations-search-input"]')

    // Space key inside search input MUST stopPropagation so global player shortcut is never triggered
    const parentKeydownSpy = vi.fn()
    wrapper.element.addEventListener('keydown', parentKeydownSpy)
    await searchInput.trigger('keydown', { key: ' ' })
    expect(parentKeydownSpy).not.toHaveBeenCalled()

    // Self row ('10001') has NO follow button; other row ('10002') shows 互相关注
    const rows = drawer.findAll('[data-testid="relation-user-row"]')
    expect(rows).toHaveLength(2)
    expect(rows[1]!.find('[data-testid="relation-follow-btn"]').exists()).toBe(false)
    const followBtn = rows[0]!.get('[data-testid="relation-follow-btn"]')
    expect(followBtn.text()).toBe('互相关注')

    // Unfollow -> keeps row in place with 关注 label AND syncs Space header 42 -> 41!
    interactSpy.mockResolvedValueOnce({
      action: 'unfollow',
      liked: false,
      coined: 0,
      favorited: false,
      following: false,
      message: '已取消关注',
    })
    await followBtn.trigger('click')
    await flushPromises()
    expect(interactSpy).toHaveBeenCalledWith({ action: 'unfollow', targetMid: '10002' })
    expect(drawer.findAll('[data-testid="relation-user-row"]')).toHaveLength(2)
    expect(followBtn.text()).toBe('关注')
    expect(wrapper.get('[data-testid="space-following-trigger"]').text()).toContain('41')

    // 1-tap undo re-follow -> restores 互相关注 AND header 41 -> 42!
    interactSpy.mockResolvedValueOnce({
      action: 'follow',
      liked: false,
      coined: 0,
      favorited: false,
      following: true,
      message: '已关注',
    })
    await followBtn.trigger('click')
    await flushPromises()
    expect(followBtn.text()).toBe('互相关注')
    expect(wrapper.get('[data-testid="space-following-trigger"]').text()).toContain('42')

    // Failed unfollow rolls back atomically and shows feedback
    interactSpy.mockRejectedValueOnce(new AppError('NETWORK_ERROR', true))
    await followBtn.trigger('click')
    await flushPromises()
    expect(followBtn.text()).toBe('互相关注')
    expect(drawer.get('[data-testid="relations-feedback"]').text()).toContain('取消关注失败')

    // Debounced 350ms server search on self followings tab
    followingsSpy.mockResolvedValueOnce({
      items: [
        {
          mid: '10002',
          name: '原声吉他社',
          avatarId: '',
          sign: '指弹吉他教程',
          following: true,
          mutual: true,
          mtime: 1_700_000_000,
        },
      ],
      page: 1,
      total: 1,
      hasMore: false,
      privacyHidden: false,
      limitedByPrivacy: false,
    })
    await searchInput.setValue('吉他')
    expect(followingsSpy).toHaveBeenCalledTimes(1) // debounced
    vi.advanceTimersByTime(360)
    await flushPromises()
    expect(followingsSpy).toHaveBeenLastCalledWith(
      expect.objectContaining({ mid: '10001', keyword: '吉他', page: 1 }),
    )

    // Pressing Escape while search is non-empty clears search WITHOUT closing drawer (CloseWatcher-safe)
    await searchInput.trigger('keydown', { key: 'Escape' })
    drawer.element.dispatchEvent(new Event('cancel', { cancelable: true }))
    await flushPromises()
    expect(wrapper.find('[data-testid="space-relations-drawer"]').exists()).toBe(true)
    expect((searchInput.element as HTMLInputElement).value).toBe('')

    // Switching to 粉丝 tab removes search box completely (0 DOM)
    const tabs = drawer.findAll('[role="tab"]')
    await tabs[1]!.trigger('click')
    await flushPromises()
    expect(drawer.find('[data-testid="relations-search-box"]').exists()).toBe(false)

    wrapper.unmount()
  })

  it('honestly renders privacyHidden (22115), 5-page limit (22007), auth required (-101), and closes drawer cleanly before navigating to another space', async () => {
    // 1. Privacy hidden (22115) on mid='999999' (hits real MockNativeTransport privacyHidden branch)
    const privHost = await mountSpaceHost('999999', {
      currentUserMid: '888888',
      onBeforeMount(services) {
        vi.spyOn(services.space, 'profile').mockResolvedValue({
          mid: '999999',
          name: '私密UP主',
          avatarId: '',
          sign: '已隐藏社交关系',
          level: 6,
          fans: 1200,
          followingCount: 15,
          archiveCount: 0,
          likeNum: 5000,
          topPhotoId: null,
          following: false,
        })
      },
    })
    await privHost.wrapper.get('[data-testid="space-following-trigger"]').trigger('click')
    await flushPromises()
    const privCard = privHost.wrapper.get('[data-testid="relations-privacy-hidden"]')
    expect(privCard.text()).toContain('该用户已隐藏关注列表')
    privHost.wrapper.unmount()

    // 2. 5-page privacy cap (22007) + closing drawer cleanly on clicking a user row
    const capHost = await mountSpaceHost('10001', { currentUserMid: '888888' })
    vi.spyOn(capHost.services.space, 'followings').mockResolvedValueOnce({
      items: [
        {
          mid: '10002',
          name: '原声吉他社',
          avatarId: '',
          sign: '吉他教学',
          following: false,
          mutual: false,
          mtime: 1_700_000_000,
        },
      ],
      page: 5,
      total: 500,
      hasMore: false,
      privacyHidden: false,
      limitedByPrivacy: true,
    })

    await capHost.wrapper.get('[data-testid="space-following-trigger"]').trigger('click')
    await flushPromises()
    expect(capHost.wrapper.get('[data-testid="relations-privacy-limit"]').text()).toContain('仅可查看前 5 页')

    // Clicking user row closes drawer FIRST and navigates to /space/10002 with 0 ghost drawer
    await capHost.wrapper.get('[data-testid="relation-user-link"]').trigger('click')
    await flushPromises()
    expect(capHost.router.currentRoute.value.path).toBe('/space/10002')
    expect(capHost.wrapper.find('[data-testid="space-relations-drawer"]').exists()).toBe(false)
    capHost.wrapper.unmount()

    // 3. Unauthenticated (-101) shows login prompt and closes drawer before navigating to /login
    const guestHost = await mountSpaceHost('10001', { authenticated: false })
    vi.spyOn(guestHost.services.space, 'followers').mockRejectedValueOnce(new AppError('AUTH_REQUIRED', false))
    await guestHost.wrapper.get('[data-testid="space-fans-trigger"]').trigger('click')
    await flushPromises()
    const authCard = guestHost.wrapper.get('[data-testid="relations-auth-required"]')
    expect(authCard.text()).toContain('去登录')
    await authCard.get('button').trigger('click')
    await flushPromises()
    expect(guestHost.router.currentRoute.value.path).toBe('/login')
    expect(guestHost.wrapper.find('[data-testid="space-relations-drawer"]').exists()).toBe(false)
    guestHost.wrapper.unmount()
  })

  it('clears search state on drawer close+reopen (S17-UX2-04) and allows fast 2nd Escape to close drawer after clearing search (S17-UX2-03)', async () => {
    vi.useFakeTimers()
    const { wrapper, services } = await mountSpaceHost('10001', { currentUserMid: '10001' })
    const followingsSpy = vi.spyOn(services.space, 'followings')

    await wrapper.get('[data-testid="space-following-trigger"]').trigger('click')
    await flushPromises()
    expect(followingsSpy).toHaveBeenCalledTimes(1)

    // Perform server search
    const searchInput = wrapper.get('[data-testid="relations-search-input"]')
    await searchInput.setValue('吉他')
    vi.advanceTimersByTime(360)
    await flushPromises()
    expect(followingsSpy).toHaveBeenCalledTimes(2)
    expect(followingsSpy).toHaveBeenLastCalledWith(
      expect.objectContaining({ mid: '10001', keyword: '吉他', page: 1 }),
    )

    // Close drawer via close button -> must clear search keyword & reset filtered bucket
    await wrapper.get('[data-testid="space-relations-drawer"] [aria-label="关闭"]').trigger('click')
    await flushPromises()
    expect(wrapper.find('[data-testid="space-relations-drawer"]').exists()).toBe(false)

    // Reopen drawer -> search input is empty AND full list (without keyword) is reloaded!
    await wrapper.get('[data-testid="space-following-trigger"]').trigger('click')
    await flushPromises()
    expect(followingsSpy).toHaveBeenCalledTimes(3)
    const lastCallArg = followingsSpy.mock.calls[2]?.[0]
    expect(lastCallArg).toEqual(expect.objectContaining({ mid: '10001', page: 1 }))
    expect(lastCallArg?.keyword).toBeUndefined()
    const reopenedInput = wrapper.get('[data-testid="relations-search-input"]')
    expect((reopenedInput.element as HTMLInputElement).value).toBe('')

    // S17-UX2-03: Type search, press Escape (1st Escape prevented cancel -> keyup clears stale popoverEscTs), then fast 2nd Escape (< 40ms) closes drawer!
    await reopenedInput.setValue('民谣')
    await reopenedInput.trigger('keydown', { key: 'Escape' })
    const dialogEl = wrapper.get('[data-testid="space-relations-drawer"]').element as HTMLDialogElement
    dialogEl.dispatchEvent(new KeyboardEvent('keyup', { key: 'Escape', bubbles: true }))
    vi.advanceTimersByTime(20)
    await flushPromises()
    expect(wrapper.find('[data-testid="space-relations-drawer"]').exists()).toBe(true)
    expect((reopenedInput.element as HTMLInputElement).value).toBe('')

    // Fast 2nd Escape fires native cancel on <dialog> -> drawer MUST close immediately!
    dialogEl.dispatchEvent(new Event('cancel', { cancelable: true }))
    await flushPromises()
    expect(wrapper.find('[data-testid="space-relations-drawer"]').exists()).toBe(false)

    wrapper.unmount()
  })

  it('resets drawer .modal-body scrollTop to 0 when activeTab, search keyword, or follow group changes (UXC-06)', async () => {
    vi.useFakeTimers()
    const { wrapper } = await mountSpaceHost('10001', { currentUserMid: '10001' })
    await flushPromises()

    // Open followings drawer
    await wrapper.get('[data-testid="space-following-trigger"]').trigger('click')
    await flushPromises()

    const drawerEl = wrapper.get('[data-testid="space-relations-drawer"]').element as HTMLElement
    const modalBody = drawerEl.querySelector('.modal-body') as HTMLElement
    expect(modalBody).not.toBeNull()

    // Scroll down, then switch tab -> scrollTop resets to 0
    modalBody.scrollTop = 260
    const tabs = wrapper.get('[data-testid="space-relations-drawer"]').findAll('[role="tab"]')
    await tabs[1]!.trigger('click')
    await flushPromises()
    expect(modalBody.scrollTop).toBe(0)

    // Switch back to followings, scroll down, submit search -> scrollTop resets to 0
    await tabs[0]!.trigger('click')
    await flushPromises()
    modalBody.scrollTop = 180
    const searchInput = wrapper.get('[data-testid="relations-search-input"]')
    await searchInput.setValue('民谣')
    await searchInput.trigger('keydown', { key: 'Enter' })
    await flushPromises()
    expect(modalBody.scrollTop).toBe(0)

    // Clear search, scroll down, select a follow group pill if present -> scrollTop resets to 0
    await wrapper.get('.relations-clear-cta').trigger('click')
    await flushPromises()
    const tagPills = wrapper.findAll('[data-testid^="relations-tag-pill-"]')
    const nonAllPill = tagPills.find((p) => p.attributes('data-testid') !== 'relations-tag-pill-all')
    if (nonAllPill) {
      modalBody.scrollTop = 210
      await nonAllPill.trigger('click')
      await flushPromises()
      expect(modalBody.scrollTop).toBe(0)
    }

    wrapper.unmount()
  })
})
