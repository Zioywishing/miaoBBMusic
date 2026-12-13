import { mockWebPipeline } from '@test/mockWebPipeline'
import { MockNativeTransport } from '@test/MockNativeTransport'
import { mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { createMemoryHistory, createRouter } from 'vue-router'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { useAppBootstrap } from '@/app/bootstrap/useAppBootstrap'
import AppShell from '@/components/app-shell/AppShell.vue'
import { buildCommandItems, filterCommands } from '@/components/command/commandRegistry'
import MessagesPageView from '@/pages/messages/components/MessagesPageView.vue'
import { useMessagesPage } from '@/pages/messages/hooks/useMessagesPage'
import { NativeServices } from '@/services/NativeServices'
import { useAuthStore } from '@/stores/auth'
import { useMessagesStore } from '@/stores/messages'
import { useSettingsStore } from '@/stores/settings'

async function setup() {
  const transport = new MockNativeTransport({ jobTickMs: 1 })
  const services = new NativeServices(transport, mockWebPipeline)
  await useAppBootstrap(services).start()
  return { transport, services }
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

describe('Sprint 12 Messages Inbox & Law 5 Bell Entry', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
  })

  it('enforces Law 5 default-OFF: 0 bell DOM in AppShell when showMessagesNav is false, shows bell + 5px monochrome dot when enabled, and Ctrl+K always reaches /messages', async () => {
    const pinia = createPinia()
    setActivePinia(pinia)
    const router = await createTestRouter('/home')
    const settingsStore = useSettingsStore(pinia)

    expect(settingsStore.showMessagesNav).toBe(false)
    const wrapper = mount(AppShell, {
      global: { plugins: [pinia, router] },
      props: { unreadMessagesCount: 3 },
    })
    // Law 5 default OFF -> 0 Bell DOM!
    expect(wrapper.find('[data-testid="topbar-messages-link"]').exists()).toBe(false)
    expect(wrapper.find('[data-testid="messages-unread-dot"]').exists()).toBe(false)

    // Opt-in ON -> Bell appears with 5px monochrome dot and accessible unread label
    settingsStore.patch({ showMessagesNav: true })
    await wrapper.vm.$nextTick()
    const bellLink = wrapper.get('[data-testid="topbar-messages-link"]')
    expect(bellLink.attributes('aria-label')).toBe('消息中心（有新消息）')
    expect(wrapper.find('[data-testid="messages-unread-dot"]').exists()).toBe(true)

    await wrapper.setProps({ unreadMessagesCount: 0 })
    expect(bellLink.attributes('aria-label')).toBe('消息中心')
    expect(wrapper.find('[data-testid="messages-unread-dot"]').exists()).toBe(false)
    wrapper.unmount()

    // Ctrl+K command palette always exposes 打开消息中心 regardless of showMessagesNav!
    const navigated: Array<string | { path: string; query?: Record<string, string> }> = []
    const cmds = buildCommandItems({
      query: '消息',
      currentPath: '/home',
      themeMode: 'system',
      hasSession: false,
      playing: false,
      canNext: false,
      audioFocusMode: false,
      danmakuEnabled: false,
      subtitleEnabled: false,
      sleepTimerMode: 'off',
      sleepTimerFormatted: '',
      navigate: (to) => navigated.push(to),
      setThemeMode: () => undefined,
      togglePlayback: () => undefined,
      playNext: () => undefined,
      toggleAudioFocus: () => undefined,
      toggleDanmaku: () => undefined,
      toggleSubtitles: () => undefined,
      selectSleepTimer: () => undefined,
      openPlugins: () => undefined,
    })
    const matched = filterCommands(cmds, '消息')
    const msgCmd = matched.find((item) => item.id === 'nav:messages')
    expect(msgCmd?.title).toBe('打开消息中心')
    await msgCmd?.run()
    expect(navigated).toEqual(['/messages'])
  })

  it('lazy-loads 4 tabs (回复我的/@我的/收到的赞/系统通知), clears unread dot on entry, and navigates video messages to /video/:bvid?tab=comments', async () => {
    const { services } = await setup()
    const replySpy = vi.spyOn(services.messages, 'reply')
    const atSpy = vi.spyOn(services.messages, 'at')
    const likeSpy = vi.spyOn(services.messages, 'like')
    const sysSpy = vi.spyOn(services.messages, 'system')

    // Seed unread count before entering /messages
    const messagesStore = useMessagesStore()
    messagesStore.setUnread({ reply: 2, at: 1, like: 0, system: 1, total: 4 })
    expect(messagesStore.totalUnread).toBe(4)

    const visited: Array<string | { path: string; query?: Record<string, string> }> = []
    const page = useMessagesPage(services, (to) => visited.push(to))

    // Entering /messages clears unread dot optimistically and loads ONLY reply tab
    await page.actions.onEnter()
    expect(messagesStore.totalUnread).toBe(0)
    expect(replySpy).toHaveBeenCalledTimes(1)
    expect(atSpy).not.toHaveBeenCalled()
    expect(likeSpy).not.toHaveBeenCalled()
    expect(sysSpy).not.toHaveBeenCalled()
    expect(page.vm.value.items.length).toBeGreaterThan(0)

    // Clicking video reply message navigates to /video/:bvid?tab=comments (+ rpid)
    const firstMsg = page.vm.value.items[0]!.raw
    page.actions.openMessage(firstMsg)
    expect(visited[0]).toEqual({
      path: `/video/${encodeURIComponent(firstMsg.target!.bvid!)}`,
      query: { tab: 'comments', rpid: String(firstMsg.target!.rpid!) },
    })

    // Lazy load @我的, 收到的赞, 系统通知 on click
    await page.actions.selectTab('at')
    expect(atSpy).toHaveBeenCalledTimes(1)
    expect(page.vm.value.items.length).toBeGreaterThan(0)

    await page.actions.selectTab('like')
    expect(likeSpy).toHaveBeenCalledTimes(1)
    expect(page.vm.value.items.length).toBeGreaterThan(0)

    await page.actions.selectTab('system')
    expect(sysSpy).toHaveBeenCalledTimes(1)
    expect(page.vm.value.items.length).toBeGreaterThan(0)

    // Re-selecting reply uses cached bucket (no extra RPC!)
    await page.actions.selectTab('reply')
    expect(replySpy).toHaveBeenCalledTimes(1)

    // View renders 4 tabs and 0 retro buttons
    const wrapper = mount(MessagesPageView, {
      props: { model: page.vm.value },
    })
    expect(wrapper.findAll('[role="tab"]')).toHaveLength(4)
    expect(wrapper.text()).toContain('回复我的')
    expect(wrapper.text()).toContain('@我的')
    expect(wrapper.text()).toContain('收到的赞')
    expect(wrapper.text()).toContain('系统通知')
    expect(wrapper.text()).not.toContain('换一换')
    expect(wrapper.text()).not.toContain('加载更多')
    wrapper.unmount()
  })

  it('shows unauthenticated empty prompt when logged out and navigates to /login on CTA click', async () => {
    const { services } = await setup()
    useAuthStore().replace('anonymous', null)
    const visited: Array<string | { path: string; query?: Record<string, string> }> = []
    const page = useMessagesPage(services, (to) => visited.push(to))
    await page.actions.onEnter()

    const wrapper = mount(MessagesPageView, {
      props: { model: page.vm.value },
    })
    expect(wrapper.find('[data-testid="messages-login-gate"]').exists()).toBe(true)
    expect(wrapper.text()).toContain('登录后查看 B 站回复、@ 与点赞通知')
    await wrapper.get('button').trigger('click')
    expect(wrapper.emitted('goLogin')).toHaveLength(1)
    wrapper.unmount()
  })
})
