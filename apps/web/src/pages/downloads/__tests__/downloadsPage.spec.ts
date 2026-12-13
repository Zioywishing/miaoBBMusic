import { mockWebPipeline } from '@test/mockWebPipeline'
import { MockNativeTransport } from '@test/MockNativeTransport'
import { mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { createMemoryHistory, createRouter } from 'vue-router'
import { beforeEach, describe, expect, it } from 'vitest'
import AppShell from '@/components/app-shell/AppShell.vue'
import { buildCommandItems, filterCommands } from '@/components/command/commandRegistry'
import DownloadsPageView from '@/pages/downloads/components/DownloadsPageView.vue'
import { useDownloadsPage } from '@/pages/downloads/hooks/useDownloadsPage'
import { NativeServices } from '@/services/NativeServices'
import { useDownloadsStore } from '@/stores/downloads'
import { useSettingsStore } from '@/stores/settings'

async function createTestRouter(initialPath = '/home') {
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: '/home', component: { template: '<div />' } },
      { path: '/ranking', component: { template: '<div />' } },
      { path: '/live', component: { template: '<div />' } },
      { path: '/live/:roomId', component: { template: '<div />' } },
      { path: '/following', component: { template: '<div />' } },
      { path: '/search', component: { template: '<div />' } },
      { path: '/history', component: { template: '<div />' } },
      { path: '/favorites', component: { template: '<div />' } },
      { path: '/messages', component: { template: '<div />' } },
      { path: '/downloads', component: { template: '<div />' } },
      { path: '/settings', component: { template: '<div />' } },
      { path: '/login', component: { template: '<div />' } },
      { path: '/player', component: { template: '<div />' }, meta: { player: true } },
    ],
  })
  await router.push(initialPath)
  await router.isReady()
  return router
}

describe('Sprint 13 Offline Downloads Manager (/downloads) & Law 5 Shell / Ctrl+K', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
    if (typeof HTMLDialogElement !== 'undefined') {
      HTMLDialogElement.prototype.showModal ??= function () { this.setAttribute('open', '') }
      HTMLDialogElement.prototype.close ??= function () { this.removeAttribute('open') }
    }
  })

  it('enforces Law 5 default-OFF for showLiveNav & showDownloadsNav, keeps Phone bottom bar <= 5 items (UXO #1), and routes via Ctrl+K including live URL jump', async () => {
    const pinia = createPinia()
    setActivePinia(pinia)
    const router = await createTestRouter('/home')
    const settingsStore = useSettingsStore(pinia)

    expect(settingsStore.showLiveNav).toBe(false)
    expect(settingsStore.showDownloadsNav).toBe(false)

    const shell = mount(AppShell, {
      global: { plugins: [pinia, router] },
    })
    // Default OFF -> 0 Live & Downloads DOM!
    expect(shell.find('[data-testid="topnav-live-link"]').exists()).toBe(false)
    expect(shell.find('[data-testid="topnav-downloads-link"]').exists()).toBe(false)
    expect(shell.find('[data-testid="topbar-live-link"]').exists()).toBe(false)
    expect(shell.find('[data-testid="topbar-downloads-link"]').exists()).toBe(false)
    expect(shell.findAll('[data-testid="phone-bottom-nav"] .bottom-tab')).toHaveLength(4)

    // Enable ALL opt-in navs -> Phone bottom bar stays STRICTLY <= 5 items (never 6–7 crammed into 320px!)
    settingsStore.patch({ showFollowingNav: true, showLiveNav: true, showDownloadsNav: true, showMessagesNav: true })
    await shell.vm.$nextTick()
    expect(shell.find('[data-testid="topnav-live-link"]').exists()).toBe(true)
    expect(shell.find('[data-testid="topnav-downloads-link"]').exists()).toBe(true)
    expect(shell.find('[data-testid="topbar-live-link"]').exists()).toBe(true)
    expect(shell.find('[data-testid="topbar-downloads-link"]').exists()).toBe(true)
    expect(shell.findAll('[data-testid="phone-bottom-nav"] .bottom-tab')).toHaveLength(5)
    shell.unmount()

    // Ctrl+K exposes /ranking, /live, /downloads AND live.bilibili.com/<roomId> instant jump!
    const navigated: Array<string | { path: string; query?: Record<string, string> }> = []
    const baseCtx = {
      currentPath: '/home',
      themeMode: 'system' as const,
      hasSession: false,
      playing: false,
      canNext: false,
      audioFocusMode: false,
      danmakuEnabled: false,
      subtitleEnabled: false,
      sleepTimerMode: 'off' as const,
      sleepTimerFormatted: '',
      navigate: (to: string | { path: string; query?: Record<string, string> }) => navigated.push(to),
      setThemeMode: () => undefined,
      togglePlayback: () => undefined,
      playNext: () => undefined,
      toggleAudioFocus: () => undefined,
      toggleDanmaku: () => undefined,
      toggleSubtitles: () => undefined,
      selectSleepTimer: () => undefined,
      openPlugins: () => undefined,
    }

    const rankingCmd = filterCommands(buildCommandItems({ ...baseCtx, query: '排行榜' }), '排行榜').find((c) => c.id === 'nav:ranking')
    const liveCmd = filterCommands(buildCommandItems({ ...baseCtx, query: '直播' }), '直播').find((c) => c.id === 'nav:live')
    const dlCmd = filterCommands(buildCommandItems({ ...baseCtx, query: '离线缓存' }), '离线缓存').find((c) => c.id === 'nav:downloads')
    const liveJumpCmd = buildCommandItems({ ...baseCtx, query: 'https://live.bilibili.com/21452505' }).find((c) => c.id === 'jump:bilibili-live')

    expect(rankingCmd?.title).toBe('打开全站排行榜')
    expect(liveCmd?.title).toBe('打开直播广场')
    expect(dlCmd?.title).toBe('打开离线缓存')
    expect(liveJumpCmd?.title).toContain('21452505')

    await rankingCmd?.run()
    await liveCmd?.run()
    await dlCmd?.run()
    await liveJumpCmd?.run()
    expect(navigated).toEqual(['/ranking', '/live', '/downloads', '/live/21452505'])
  })

  it('lists offline downloads, manages pause/resume/cancel/remove/quota, warns at >=90% quota, plays offline on tap, and confirms clearAll via dialog', async () => {
    const transport = new MockNativeTransport({ jobTickMs: 1 })
    const services = new NativeServices(transport, mockWebPipeline)
    const visited: Array<string | { path: string; query?: Record<string, string> }> = []

    const page = useDownloadsPage(services, (to) => visited.push(to))
    await page.actions.start()

    expect(page.vm.value.completedCount).toBeGreaterThan(0)

    // Starting a new download pushes a native 'downloads' event that updates activeCount reactively!
    await services.downloads.start({
      videoId: 'video-3',
      partId: 'video-3-part-1',
      mode: 'video',
      quality: 80,
      title: '夜曲乐队排练现场',
    })
    await Promise.resolve()
    expect(page.vm.value.activeCount).toBeGreaterThan(0)

    // 1-tap offline play navigates to /video/:videoId?part=:partId
    const completed = page.vm.value.rows[0]!
    expect(completed.metaLine).toMatch(/离线可用|离线音频/)
    page.actions.playOffline(completed.raw)
    expect(visited[0]).toEqual({
      path: `/video/${encodeURIComponent(completed.videoId)}`,
      query: { part: completed.partId },
    })

    // Switch to active tab -> pause & resume download
    page.actions.selectTab('active')
    const activeRow = page.vm.value.rows[0]!
    await page.actions.pause(activeRow.id)
    expect(page.vm.value.rows.find((r) => r.id === activeRow.id)?.status).toBe('paused')
    await page.actions.resume(activeRow.id)
    expect(page.vm.value.rows.find((r) => r.id === activeRow.id)?.status).toBe('downloading')

    // Default 2 GiB quota selector renders "上限 2 GB" with all 5 preset options and emits setQuota!
    const quotaWrapper = mount(DownloadsPageView, {
      props: { model: page.vm.value },
      attachTo: document.body,
    })
    const quotaCombo = quotaWrapper.get('[aria-label="缓存空间上限"] [role="combobox"]')
    expect(quotaCombo.text()).toContain('上限 2 GB')
    await quotaCombo.trigger('click')
    const presetOptions = quotaWrapper.findAll('[aria-label="缓存空间上限"] [role="option"]')
    expect(presetOptions).toHaveLength(5)
    expect(presetOptions.map((opt) => opt.text().trim())).toEqual([
      '上限 1 GB',
      '上限 2 GB',
      '上限 5 GB',
      '上限 10 GB',
      '上限 20 GB',
    ])
    await presetOptions[2]!.trigger('click')
    expect(quotaWrapper.emitted('setQuota')).toEqual([[5 * 1024 * 1024 * 1024]])
    quotaWrapper.unmount()

    await page.actions.setQuota(5 * 1024 * 1024 * 1024)
    expect(page.vm.value.quotaBytes).toBe(5 * 1024 * 1024 * 1024)
    expect(page.vm.value.quotaLabel).toBe('5 GB')

    // Quota >= 90% triggers warning hairline & notice
    const dlStore = useDownloadsStore()
    dlStore.setQuotaBytes(Math.max(1, Math.floor(dlStore.totalBytes * 1.05)))
    expect(page.vm.value.nearQuotaLimit).toBe(true)

    const wrapper = mount(DownloadsPageView, {
      props: { model: page.vm.value },
    })
    expect(wrapper.find('[data-testid="downloads-quota-warning"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="downloads-quota-fill"]').classes()).toContain('is-warning')
    expect(wrapper.find('[data-testid="download-progress-fill"]').exists()).toBe(true)

    // Clear all requires confirmation dialog!
    await wrapper.get('[data-testid="downloads-clear-all-trigger"]').trigger('click')
    expect(wrapper.find('[data-testid="downloads-clear-dialog"]').exists()).toBe(true)
    await wrapper.get('[data-testid="downloads-clear-confirm"]').trigger('click')
    expect(wrapper.emitted('clearAll')).toHaveLength(1)
    wrapper.unmount()

    await page.actions.clearAll()
    expect(page.vm.value.totalItemsCount).toBe(0)
    page.actions.stop()
  })
})
