import { defineComponent, nextTick } from 'vue'
import { mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import CloudHistoryView from '@/pages/history/components/CloudHistoryView.vue'
import { useCloudHistoryPage } from '@/pages/history/hooks/useCloudHistoryPage'
import { useAppBootstrap } from '@/app/bootstrap/useAppBootstrap'
import { NativeServices } from '@/services/NativeServices'
import { getCloudHistoryItemKey, useHistoryStore } from '@/stores/history'
import type { CloudHistoryItem } from '@/types/history'
import { mockWebPipeline } from '@test/mockWebPipeline'
import { MockNativeTransport } from '@test/MockNativeTransport'

function ensureDialogPolyfill() {
  if (typeof HTMLDialogElement === 'undefined') return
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

async function setupAuthenticatedServices() {
  setActivePinia(createPinia())
  ensureDialogPolyfill()
  const transport = new MockNativeTransport({ jobTickMs: 1 })
  const services = new NativeServices(transport, mockWebPipeline)
  await useAppBootstrap(services).start()
  return { services, transport }
}

function mountConnectedCloudView(services: NativeServices, visited: string[]) {
  const Harness = defineComponent({
    setup() {
      const cloud = useCloudHistoryPage(services, (path) => visited.push(path))
      return { cloud }
    },
    template: `
      <CloudHistoryView
        :model="cloud.vm.value"
        :refresh-handler="cloud.actions.refresh"
        :load-more-handler="cloud.actions.loadMore"
        @open-item="cloud.actions.openItem"
        @remove="cloud.actions.remove"
        @retry="cloud.actions.retry"
        @go-login="cloud.actions.goLogin"
        @filter-type-change="cloud.actions.setFilterType"
        @search-query-change="cloud.actions.setSearchQuery"
        @submit-search="cloud.actions.submitSearch"
        @clear-search="cloud.actions.clearSearch"
        @toggle-shadow="cloud.actions.toggleShadow"
        @open-clear="cloud.actions.openClearDialog"
        @close-clear="cloud.actions.closeClearDialog"
        @confirm-clear="cloud.actions.confirmClear"
      />
    `,
    components: { CloudHistoryView },
  })

  const wrapper = mount(Harness, { attachTo: document.body })
  return { wrapper, cloud: wrapper.vm.cloud }
}

describe('Sprint 17 Pillar 1: Full Cloud History (types, server search, shadow, clear)', () => {
  beforeEach(() => {
    vi.useRealTimers()
  })

  afterEach(() => {
    vi.useRealTimers()
    vi.restoreAllMocks()
    document.body.innerHTML = ''
  })

  it('supports symmetrical 2-char filter tabs, cursorBusiness pagination, and discards stale tab responses', async () => {
    const { services } = await setupAuthenticatedServices()
    const visited: string[] = []
    const { wrapper, cloud } = mountConnectedCloudView(services, visited)

    await cloud.actions.load()
    await nextTick()

    // Symmetrical 2-char short labels + accessible aria-label on 番剧
    const tabs = wrapper.findAll('[role="tab"]')
    expect(tabs.map((tab) => tab.text())).toEqual(['全部', '视频', '番剧', '直播'])
    expect(wrapper.get('[data-testid="cloud-filter-pgc"]').attributes('aria-label')).toBe('番剧与影视')

    // Law 4: zero manual load-more or refresh buttons
    expect(wrapper.findAll('button').some((btn) => btn.text().includes('加载更多'))).toBe(false)
    expect(wrapper.find('button[aria-label*="刷新"]').exists()).toBe(false)

    // Switch to 番剧 -> calls cloudList with type: 'pgc'
    const cloudListSpy = vi.spyOn(services.history, 'cloudList')
    await wrapper.get('[data-testid="cloud-filter-pgc"]').trigger('click')
    await vi.waitFor(() => {
      expect(cloud.vm.value.filterType).toBe('pgc')
      expect(cloud.vm.value.status).toBe('ready')
      expect(cloud.vm.value.totalCount).toBe(1)
    })
    expect(cloudListSpy).toHaveBeenCalledWith({ type: 'pgc', pageSize: 20 })

    // Cursor pagination passes cursorBusiness cleanly
    const nowSec = Math.floor(Date.now() / 1000)
    cloudListSpy
      .mockResolvedValueOnce({
        items: [
          {
            videoId: 'live_888',
            aid: 0,
            business: 'live',
            kid: 'live_888',
            partId: null,
            title: 'Page 1 Live',
            authorName: 'Live UP 1',
            authorId: '3001',
            coverId: 'cover-live-1',
            durationMs: 0,
            positionMs: 0,
            progressPercent: 0,
            finished: false,
            watchedAt: nowSec - 100,
            roomId: 888,
            liveStatus: 1,
          },
        ],
        max: 888,
        viewAt: nowSec - 100,
        cursorBusiness: 'live',
        hasMore: true,
      })
      .mockResolvedValueOnce({
        items: [
          {
            videoId: 'live_999',
            aid: 0,
            business: 'live',
            kid: 'live_999',
            partId: null,
            title: 'Page 2 Live',
            authorName: 'Live UP 2',
            authorId: '3002',
            coverId: 'cover-live-2',
            durationMs: 0,
            positionMs: 0,
            progressPercent: 0,
            finished: false,
            watchedAt: nowSec - 600,
            roomId: 999,
            liveStatus: 0,
          },
        ],
        max: 999,
        viewAt: nowSec - 600,
        cursorBusiness: 'live',
        hasMore: false,
      })

    await cloud.actions.setFilterType('live')
    await cloud.actions.loadMore()
    expect(cloudListSpy).toHaveBeenLastCalledWith({
      type: 'live',
      max: 888,
      viewAt: nowSec - 100,
      cursorBusiness: 'live',
      pageSize: 20,
    })
    expect(cloud.vm.value.totalCount).toBe(2)

    // Stale out-of-order response guard
    let resolveArchive!: (value: Awaited<ReturnType<typeof services.history.cloudList>>) => void
    const archivePromise = new Promise<Awaited<ReturnType<typeof services.history.cloudList>>>((resolve) => {
      resolveArchive = resolve
    })
    cloudListSpy.mockReturnValueOnce(archivePromise).mockResolvedValueOnce({
      items: [
        {
          videoId: 'ep777',
          aid: 77,
          business: 'pgc',
          kid: 'pgc_77',
          partId: 'ep777',
          title: 'Latest PGC Win',
          authorName: '番剧官方',
          authorId: null,
          coverId: 'cover-pgc',
          durationMs: 1_200_000,
          positionMs: 60_000,
          progressPercent: 5,
          finished: false,
          watchedAt: nowSec - 20,
          epId: 777,
          seasonId: 77,
          badge: '番剧',
          showTitle: '第 1 话',
        },
      ],
      max: 77,
      viewAt: nowSec - 20,
      cursorBusiness: 'pgc',
      hasMore: false,
    })

    const slowTab = cloud.actions.setFilterType('archive')
    const fastTab = cloud.actions.setFilterType('pgc')
    await fastTab
    resolveArchive({
      items: [
        {
          videoId: 'BVstale',
          aid: 1,
          business: 'archive',
          kid: 'archive_1',
          partId: null,
          title: 'Stale Archive Lose',
          authorName: 'Stale',
          authorId: null,
          coverId: 'cover-stale',
          durationMs: 100_000,
          positionMs: 10_000,
          progressPercent: 10,
          finished: false,
          watchedAt: nowSec - 50,
        },
      ],
      max: 1,
      viewAt: nowSec - 50,
      cursorBusiness: 'archive',
      hasMore: false,
    })
    await slowTab
    expect(cloud.vm.value.groups[0]?.items[0]?.title).toBe('Latest PGC Win')

    wrapper.unmount()
  })

  it('renders archive, pgc, and live cards distinctly and routes each type accurately with proper resume hints', async () => {
    const { services } = await setupAuthenticatedServices()
    const visited: string[] = []
    const { wrapper, cloud } = mountConnectedCloudView(services, visited)

    await cloud.actions.load()
    await nextTick()

    // PGC card: muted subtitle, zero colorful cover sticker, routes to /video/ep216794 + sets resume hint
    const pgcCard = wrapper.get('[data-business="pgc"]')
    expect(pgcCard.text()).toContain('人生一串')
    expect(pgcCard.text()).toContain('纪录片 · 第 1 集 无肉不欢')
    expect(pgcCard.find('.cover').text()).not.toContain('纪录片')

    await pgcCard.trigger('click')
    expect(visited[0]).toBe('/video/ep216794')
    const historyStore = useHistoryStore()
    expect(historyStore.getProgress('ep216794')).toEqual({
      positionMs: 420_000,
      partId: 'ep216794',
    })

    // PGC seasonId fallback when epId is missing
    cloud.actions.openItem({
      key: 'pgc_999',
      videoId: 'ss999',
      business: 'pgc',
      epId: null,
      seasonId: 999,
      roomId: null,
    })
    expect(visited[1]).toBe('/video/ss999')

    // Live card: pure cover, status dot '直播中', routes to /live/21452505 (NEVER /video/), no resume hint
    const liveCard = wrapper.get('[data-testid="cloud-live-history-card"]')
    expect(liveCard.text()).toContain('深夜木吉他不插电现场')
    expect(liveCard.text()).toContain('直播中')
    expect(liveCard.find('.live-cover').text()).toBe('')
    await liveCard.trigger('click')
    expect(visited[2]).toBe('/live/21452505')
    expect(historyStore.cloudResumeHints['live_21452505']).toBeUndefined()

    // Live card popover contains ONLY 删除云端历史 (never queue/watch-later actions)
    await liveCard.get('button[aria-label="更多操作"]').trigger('click')
    await nextTick()
    const liveMenuButtons = liveCard.findAll('.ui-popover-content button')
    expect(liveMenuButtons).toHaveLength(1)
    expect(liveMenuButtons[0]!.text()).toContain('删除云端历史')

    // Clicking live card delete does NOT trigger card navigation
    expect(visited).toHaveLength(3)
    const removeSpy = vi.spyOn(services.history, 'cloudRemove')
    await liveMenuButtons[0]!.trigger('click')
    await vi.waitFor(() => expect(removeSpy).toHaveBeenCalledTimes(1))
    expect(removeSpy).toHaveBeenCalledWith({ kid: 'live_21452505' })
    expect(visited).toHaveLength(3)
    expect(wrapper.find('[data-testid="cloud-live-history-card"]').exists()).toBe(false)

    wrapper.unmount()
  })

  it('performs honest server-side search with 350ms debounce, Enter submit, zero client fallback on error, and 0-request clear restore', async () => {
    vi.useFakeTimers()
    const { services } = await setupAuthenticatedServices()
    const visited: string[] = []
    const { wrapper, cloud } = mountConnectedCloudView(services, visited)

    await cloud.actions.load()
    await nextTick()

    const cloudListSpy = vi.spyOn(services.history, 'cloudList')
    const cloudSearchSpy = vi.spyOn(services.history, 'cloudSearch')
    const input = wrapper.get('[data-testid="cloud-history-search-input"]')

    // Typing debounces 350ms
    await input.setValue('人生')
    expect(cloudSearchSpy).not.toHaveBeenCalled()
    await vi.advanceTimersByTimeAsync(349)
    expect(cloudSearchSpy).not.toHaveBeenCalled()
    await vi.advanceTimersByTimeAsync(1)
    await nextTick()
    expect(cloudSearchSpy).toHaveBeenCalledTimes(1)
    expect(cloudSearchSpy).toHaveBeenCalledWith({
      keyword: '人生',
      business: 'all',
      page: 1,
      pageSize: 20,
    })
    expect(wrapper.get('[data-testid="cloud-history-search-results"]').text()).toContain('人生一串')

    // Pressing Space in search input does not bubble up to global shortcut listeners
    const parentSpaceSpy = vi.fn()
    document.body.addEventListener('keydown', parentSpaceSpy)
    await input.trigger('keydown.space')
    expect(parentSpaceSpy).not.toHaveBeenCalled()
    document.body.removeEventListener('keydown', parentSpaceSpy)

    // Clearing search restores original date-grouped feed with ZERO extra cloudList requests
    await wrapper.get('[data-testid="cloud-history-search-clear"]').trigger('click')
    await nextTick()
    expect(cloudListSpy).not.toHaveBeenCalled()
    expect(cloud.vm.value.isSearchMode).toBe(false)
    expect(cloud.vm.value.totalCount).toBe(4)

    // Enter submits immediately without waiting 350ms; error shows honest error box with ZERO client .filter() fallback
    cloudSearchSpy.mockRejectedValueOnce(new Error('B 站搜索接口超时'))
    await input.setValue('吉他')
    await input.trigger('keydown.enter')
    await vi.advanceTimersByTimeAsync(0)
    await nextTick()
    expect(wrapper.get('[data-testid="cloud-history-search-error"]').text()).toContain('B 站搜索接口超时')
    expect(wrapper.find('[data-testid="cloud-history-search-results"]').exists()).toBe(false)
    expect(wrapper.text()).not.toContain('深夜木吉他不插电现场')

    wrapper.unmount()
  })

  it('syncs multi-business removal across both cursor and search buckets with atomic rollback on failure', async () => {
    const { services } = await setupAuthenticatedServices()
    const page = useCloudHistoryPage(services, vi.fn())
    await page.actions.load()
    await page.actions.submitSearch('人生')

    expect(page.vm.value.totalCount).toBe(4)
    expect(page.vm.value.searchItems).toHaveLength(1)
    const pgcKey = page.vm.value.searchItems[0]!.key
    expect(pgcKey).toBe('pgc_24439')

    // Failed removal rolls back BOTH cursor list AND search results atomically
    const removeSpy = vi.spyOn(services.history, 'cloudRemove').mockRejectedValueOnce(new Error('network boom'))
    await page.actions.remove(pgcKey)
    expect(removeSpy).toHaveBeenCalledWith({ kid: 'pgc_24439', aid: 24439, videoId: 'ep216794' })
    expect(page.vm.value.totalCount).toBe(4)
    expect(page.vm.value.searchItems).toHaveLength(1)
    expect(page.vm.value.errorMessage).toContain('删除云端历史失败')
    expect(page.vm.value.errorMessage).not.toContain('network boom')

    // Successful removal removes from BOTH buckets
    removeSpy.mockResolvedValueOnce({ removed: true })
    await page.actions.remove(pgcKey)
    expect(page.vm.value.totalCount).toBe(3)
    expect(page.vm.value.searchItems).toHaveLength(0)
    expect(page.vm.value.searchStatus).toBe('empty')
  })

  it('manages pause-recording shadow toggle with banner, rollback, and safe clear dialog focusing Cancel by default', async () => {
    const { services } = await setupAuthenticatedServices()
    const visited: string[] = []
    const { wrapper, cloud } = mountConnectedCloudView(services, visited)

    await cloud.actions.load()
    await nextTick()

    // 0 DOM for paused banner when recording is active
    expect(wrapper.find('[data-testid="cloud-history-shadow-banner"]').exists()).toBe(false)

    // Open ··· management popover and toggle pause switch
    await wrapper.get('button[aria-label="云端历史管理"]').trigger('click')
    await nextTick()

    const shadowSetSpy = vi.spyOn(services.history, 'cloudShadowSet')
    const shadowSwitch = wrapper.get('[data-testid="cloud-history-shadow-switch"]')
    await shadowSwitch.trigger('click')
    // Emit update directly as m-switch dispatches change event
    shadowSwitch.element.setAttribute('checked', '')
    ;(shadowSwitch.element as HTMLElement & { checked: boolean }).checked = true
    await shadowSwitch.trigger('change')
    await vi.waitFor(() => {
      expect(shadowSetSpy).toHaveBeenCalledWith({ paused: true })
      expect(cloud.vm.value.shadowPending).toBe(false)
    })
    await nextTick()

    // UXD-07: Manage popover MUST close immediately after toggling pause so banner & 恢复记录 CTA stay unobstructed
    expect(wrapper.get('button[aria-label="云端历史管理"]').attributes('aria-expanded')).toBe('false')
    expect(wrapper.find('[data-testid="cloud-history-clear-trigger"]').exists()).toBe(false)

    // Paused banner appears with 恢复记录 button and does NOT render a duplicate notice banner (S17-UX1-02)
    const banner = wrapper.get('[data-testid="cloud-history-shadow-banner"]')
    expect(banner.text()).toContain('已暂停记录 B 站云端观看历史')
    expect(cloud.vm.value.notice).toBe('')
    expect(wrapper.find('[data-testid="cloud-history-notice"]').exists()).toBe(false)

    // Rollback on cloudShadowSet failure when resuming
    shadowSetSpy.mockRejectedValueOnce(new Error('shadow failed'))
    await wrapper.get('[data-testid="cloud-history-resume-shadow-btn"]').trigger('click')
    await vi.waitFor(() => {
      expect(cloud.vm.value.shadowPending).toBe(false)
      expect(cloud.vm.value.errorMessage).toContain('更新云端历史记录状态失败')
      expect(cloud.vm.value.errorMessage).not.toContain('shadow failed')
    })
    expect(cloud.vm.value.shadowPaused).toBe(true)

    // Successful resume hides paused banner completely (0 DOM) and shows recovery notice
    shadowSetSpy.mockResolvedValueOnce({ paused: false })
    await wrapper.get('[data-testid="cloud-history-resume-shadow-btn"]').trigger('click')
    await vi.waitFor(() => {
      expect(cloud.vm.value.shadowPaused).toBe(false)
      expect(cloud.vm.value.shadowPending).toBe(false)
    })
    await nextTick()
    expect(wrapper.find('[data-testid="cloud-history-shadow-banner"]').exists()).toBe(false)
    expect(wrapper.get('[data-testid="cloud-history-notice"]').text()).toContain('已恢复记录 B 站云端观看历史')

    // Open clear dialog from popover -> Cancel button MUST receive default focus
    if (!wrapper.find('[data-testid="cloud-history-clear-trigger"]').exists()) {
      await wrapper.get('button[aria-label="云端历史管理"]').trigger('click')
      await nextTick()
    }
    await wrapper.get('[data-testid="cloud-history-clear-trigger"]').trigger('click')
    await nextTick()

    expect(wrapper.find('[data-testid="cloud-history-clear-dialog"]').exists()).toBe(true)
    const cancelBtn = wrapper.get('[data-testid="cloud-clear-cancel-btn"]').element
    expect(document.activeElement).toBe(cancelBtn)

    // Failed clear keeps dialog open with inline error
    const clearSpy = vi.spyOn(services.history, 'cloudClear').mockRejectedValueOnce(new Error('clear denied'))
    await wrapper.get('[data-testid="cloud-clear-confirm-btn"]').trigger('click')
    await vi.waitFor(() => expect(clearSpy).toHaveBeenCalledTimes(1))
    await nextTick()
    expect(wrapper.find('[data-testid="cloud-history-clear-dialog"]').exists()).toBe(true)
    expect(wrapper.get('[data-testid="cloud-clear-dialog-error"]').text()).toContain('清空云端历史失败')
    expect(wrapper.get('[data-testid="cloud-clear-dialog-error"]').text()).not.toContain('clear denied')

    // Confirm clear succeeds -> closes dialog, clears store, shows empty state + notice
    clearSpy.mockResolvedValueOnce({ cleared: true })
    await wrapper.get('[data-testid="cloud-clear-confirm-btn"]').trigger('click')
    await vi.waitFor(() => expect(cloud.vm.value.clearDialogOpen).toBe(false))
    await nextTick()
    expect(cloud.vm.value.totalCount).toBe(0)
    expect(wrapper.get('[data-testid="cloud-history-empty"]').text()).toContain('暂无云端观看历史')
    expect(wrapper.get('[data-testid="cloud-history-notice"]').text()).toContain('已清空云端观看历史')

    wrapper.unmount()
  })

  it('deduplicates mixed-business items by canonical kid in useHistoryStore', () => {
    setActivePinia(createPinia())
    const store = useHistoryStore()
    const itemA: CloudHistoryItem = {
      videoId: 'ep216794',
      aid: 24439,
      business: 'pgc',
      kid: 'pgc_24439',
      partId: 'ep216794',
      title: '人生一串',
      authorName: '纪录片',
      authorId: null,
      coverId: 'c1',
      durationMs: 1_800_000,
      positionMs: 100_000,
      progressPercent: 6,
      finished: false,
      watchedAt: 1_710_000_000,
      epId: 216794,
      seasonId: 24439,
    }
    const itemLive: CloudHistoryItem = {
      videoId: 'live_100',
      aid: 0,
      business: 'live',
      kid: 'live_100',
      partId: null,
      title: 'Live Room',
      authorName: 'Streamer',
      authorId: '1',
      coverId: 'c2',
      durationMs: 0,
      positionMs: 0,
      progressPercent: 0,
      finished: false,
      watchedAt: 1_710_000_100,
      roomId: 100,
      liveStatus: 1,
    }
    expect(getCloudHistoryItemKey(itemA)).toBe('pgc_24439')
    expect(getCloudHistoryItemKey(itemLive)).toBe('live_100')

    store.completeCloudHistory({ items: [itemA], max: 24439, viewAt: 1_710_000_000, cursorBusiness: 'pgc', hasMore: true }, false)
    store.completeCloudHistory({ items: [itemA, itemLive], max: 100, viewAt: 1_710_000_100, cursorBusiness: 'live', hasMore: false }, true)
    expect(store.cloudItems).toHaveLength(2)
    expect(store.cloudCursorBusiness).toBe('live')
  })

  it('UXD-04: blocks routing Bilibili column/article items (business=article / cv*) to /video and shows calm notice', async () => {
    const { services } = await setupAuthenticatedServices()
    const nowSec = Math.floor(Date.now() / 1000)
    vi.spyOn(services.history, 'cloudList').mockResolvedValueOnce({
      max: 556677,
      viewAt: nowSec - 60,
      hasMore: false,
      items: [
        {
          videoId: 'cv556677',
          aid: 556677,
          business: 'article' as unknown as CloudHistoryItem['business'],
          kid: 'article_556677',
          partId: null,
          title: '音频工程混音笔记专栏',
          authorName: '声学专栏作者',
          authorId: '9001',
          coverId: 'cover-article-1',
          durationMs: 0,
          positionMs: 0,
          progressPercent: 0,
          finished: false,
          watchedAt: nowSec - 60,
          badge: '专栏',
        },
      ],
    })

    const visited: string[] = []
    const { wrapper, cloud } = mountConnectedCloudView(services, visited)
    await cloud.actions.load()
    await nextTick()

    const articleVm = cloud.vm.value.groups[0]!.items[0]!
    expect(articleVm.positionLabel).toBe('专栏文章')
    expect(articleVm.progressPercent).toBe(0)

    const articleTile = wrapper.get('[data-business="article"]')
    await articleTile.get('.video-cover-btn').trigger('click')
    await nextTick()

    expect(visited).toEqual([])
    expect(wrapper.get('[data-testid="cloud-history-notice"]').text()).toContain('专栏暂不支持在应用内直接播放')

    // Direct openItem / openVideo with cv* IDs also never route to /video/cv...
    cloud.actions.openItem({
      key: 'article_998877',
      videoId: 'cv998877',
      business: 'article',
      epId: null,
      seasonId: null,
      roomId: null,
    })
    cloud.actions.openVideo('cv112233')
    expect(visited).toEqual([])
    expect(cloud.vm.value.notice).toContain('专栏暂不支持在应用内直接播放')

    wrapper.unmount()
  })
})
