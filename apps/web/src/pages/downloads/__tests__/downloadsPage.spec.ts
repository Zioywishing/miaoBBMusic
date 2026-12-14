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
import { useQueueStore } from '@/stores/queue'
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

  it('Sprint 19 Pillar 3: renders 全部连播 strictly on completed tab with >= 2 items, queues all completed offline records, and supports multi-P single-tap continuity', async () => {
    const transport = new MockNativeTransport({ jobTickMs: 1 })
    const services = new NativeServices(transport, mockWebPipeline)
    const visited: Array<string | { path: string; query?: Record<string, string> }> = []
    const page = useDownloadsPage(services, (to) => visited.push(to))
    const dlStore = useDownloadsStore()
    const queueStore = useQueueStore()

    const mkCompleted = (id: string, videoId: string, partId: string, title: string, partTitle: string) => ({
      id,
      videoId,
      bvid: videoId,
      aid: 1001,
      partId,
      partTitle,
      title,
      authorName: '离线作者',
      authorId: '88',
      coverUrl: `cover-${id}`,
      durationMs: 180_000,
      mode: 'video' as const,
      quality: 80,
      qualityLabel: '1080P',
      audioQuality: 30280,
      status: 'completed' as const,
      downloadedBytes: 10_000_000,
      totalBytes: 10_000_000,
      speedBytesPerSec: 0,
      error: null,
      createdAt: 1000,
      updatedAt: 2000,
      completedAt: 2000,
    })

    // 1 completed item -> 0 DOM for 全部连播
    dlStore.applySnapshot({
      items: [mkCompleted('c1', 'BV1OFF01', 'p1', '单曲离线', 'P1')],
      totalBytes: 10_000_000,
      quotaBytes: 2 * 1024 * 1024 * 1024,
    })
    const singleWrapper = mount(DownloadsPageView, { props: { model: page.vm.value } })
    expect(singleWrapper.find('[data-testid="downloads-play-all-btn"]').exists()).toBe(false)
    singleWrapper.unmount()

    // 3 completed items (including 2 parts of same video + 1 PGC episode)
    dlStore.applySnapshot({
      items: [
        mkCompleted('c1', 'BV1MULTI', 'cid-1', '多P现场', 'P1 序曲'),
        mkCompleted('c2', 'BV1MULTI', 'cid-2', '多P现场', 'P2 终章'),
        mkCompleted('c3', 'ep199612', 'cid-ep1', '番剧第1话', '第1话'),
      ],
      totalBytes: 30_000_000,
      quotaBytes: 2 * 1024 * 1024 * 1024,
    })

    // Active tab -> strictly 0 DOM for 全部连播 even when completedCount >= 2
    page.actions.selectTab('active')
    const activeTabWrapper = mount(DownloadsPageView, { props: { model: page.vm.value } })
    expect(activeTabWrapper.find('[data-testid="downloads-play-all-btn"]').exists()).toBe(false)
    activeTabWrapper.unmount()

    // Completed tab with >= 2 items -> renders 全部连播 button & emits playAllCompleted
    page.actions.selectTab('completed')
    const readyWrapper = mount(DownloadsPageView, { props: { model: page.vm.value } })
    const playAllBtn = readyWrapper.find('[data-testid="downloads-play-all-btn"]')
    expect(playAllBtn.exists()).toBe(true)
    expect(playAllBtn.text()).toContain('全部连播')
    await playAllBtn.trigger('click')
    expect(readyWrapper.emitted('playAllCompleted')).toHaveLength(1)
    readyWrapper.unmount()

    // Calling playAllCompleted replaces queueStore with all 3 completed items and plays #1
    page.actions.playAllCompleted()
    expect(queueStore.items).toHaveLength(3)
    expect(queueStore.items.map((item) => `${item.videoId}:${item.partId}`)).toEqual([
      'BV1MULTI:cid-1',
      'BV1MULTI:cid-2',
      'ep199612:cid-ep1',
    ])
    expect(queueStore.currentIndex).toBe(0)
    expect(visited[0]).toEqual({ path: '/video/BV1MULTI', query: { part: 'cid-1' } })

    // Single-tap playOffline on P2 of multi-P video replaces queue with its 2 completed parts starting at index 1
    page.actions.playOffline(dlStore.completedItems[1]!)
    expect(queueStore.items.map((item) => item.partId)).toEqual(['cid-1', 'cid-2'])
    expect(queueStore.currentIndex).toBe(1)
    expect(visited[1]).toEqual({ path: '/video/BV1MULTI', query: { part: 'cid-2' } })
  })

  it('UXD-11: exposes full error tooltip via title on failed download rows while omitting title on normal rows', () => {
    const transport = new MockNativeTransport({ jobTickMs: 1 })
    const services = new NativeServices(transport, mockWebPipeline)
    const page = useDownloadsPage(services, () => undefined)
    const dlStore = useDownloadsStore()

    dlStore.applySnapshot({
      items: [
        {
          id: 'fail-1',
          videoId: 'BV1FAIL01',
          bvid: 'BV1FAIL01',
          aid: 2001,
          partId: 'p1',
          partTitle: 'P1',
          title: '下载失败测试视频',
          authorName: '测试作者',
          authorId: '1',
          coverUrl: '',
          durationMs: 120_000,
          mode: 'video',
          quality: 80,
          qualityLabel: '1080P',
          audioQuality: 30280,
          status: 'failed',
          downloadedBytes: 0,
          totalBytes: 20_000_000,
          speedBytesPerSec: 0,
          error: '网络连接超时，请检查代理或稍后重试',
          createdAt: 1000,
          updatedAt: 2000,
          completedAt: null,
        },
        {
          id: 'done-1',
          videoId: 'BV1DONE01',
          bvid: 'BV1DONE01',
          aid: 2002,
          partId: 'p1',
          partTitle: 'P1',
          title: '已完成测试视频',
          authorName: '测试作者',
          authorId: '1',
          coverUrl: '',
          durationMs: 120_000,
          mode: 'video',
          quality: 80,
          qualityLabel: '1080P',
          audioQuality: 30280,
          status: 'completed',
          downloadedBytes: 15_000_000,
          totalBytes: 15_000_000,
          speedBytesPerSec: 0,
          error: null,
          createdAt: 1000,
          updatedAt: 2000,
          completedAt: 2000,
        },
      ],
      totalBytes: 15_000_000,
      quotaBytes: 2 * 1024 * 1024 * 1024,
    })

    page.actions.selectTab('active')
    const failedWrapper = mount(DownloadsPageView, { props: { model: page.vm.value } })
    const errorMeta = failedWrapper.get('[data-testid="download-row-fail-1"] .row-meta.is-error')
    expect(errorMeta.text()).toContain('网络连接超时，请检查代理或稍后重试')
    expect(errorMeta.attributes('title')).toContain('网络连接超时，请检查代理或稍后重试')
    failedWrapper.unmount()

    page.actions.selectTab('completed')
    const okWrapper = mount(DownloadsPageView, { props: { model: page.vm.value } })
    const okMeta = okWrapper.get('[data-testid="download-row-done-1"] .row-meta')
    expect(okMeta.attributes('title')).toBeUndefined()
    okWrapper.unmount()
  })
})
