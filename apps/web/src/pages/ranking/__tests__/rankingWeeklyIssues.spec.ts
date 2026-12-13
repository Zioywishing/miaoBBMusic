import { mockWebPipeline } from '@test/mockWebPipeline'
import { MockNativeTransport } from '@test/MockNativeTransport'
import { flushPromises, mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { createMemoryHistory, createRouter } from 'vue-router'
import RankingPageView from '@/pages/ranking/components/RankingPageView.vue'
import { parseWeeklyIssueNumber, useRankingPage } from '@/pages/ranking/hooks/useRankingPage'
import RankingPage from '@/pages/ranking/index.vue'
import { SERVICES_KEY } from '@/services/context'
import { NativeServices } from '@/services/NativeServices'
import { useQueueStore } from '@/stores/queue'
import type { VideoCardModel } from '@/types/app'
import { RANKING_BOARDS, type RankingFeedPageModel } from '@/types/ranking'

function makeWeeklyVideo(id: string, title: string): VideoCardModel {
  return {
    videoId: id,
    bvid: id,
    aid: 1001,
    title,
    authorName: '测试作者',
    authorId: '100',
    coverId: 'cover-weekly',
    durationMs: 240_000,
    plays: 54_000,
    danmakuCount: 320,
    tone: '#181818',
  }
}

describe('Sprint 18 Pillar 3 — Ranking Weekly Past Issues Selector (/ranking?board=weekly)', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
  })

  it('parses valid positive integer weekly issue numbers and rejects invalid values', () => {
    expect(parseWeeklyIssueNumber(371)).toBe(371)
    expect(parseWeeklyIssueNumber('370')).toBe(370)
    expect(parseWeeklyIssueNumber(' 295 ')).toBe(295)
    expect(parseWeeklyIssueNumber(0)).toBeNull()
    expect(parseWeeklyIssueNumber(-5)).toBeNull()
    expect(parseWeeklyIssueNumber('0')).toBeNull()
    expect(parseWeeklyIssueNumber('abc')).toBeNull()
    expect(parseWeeklyIssueNumber(undefined)).toBeNull()
  })

  it('makes 0 weeklyIssues RPC calls and renders 0 picker DOM on all 13 non-weekly boards', async () => {
    const transport = new MockNativeTransport({ jobTickMs: 1 })
    const services = new NativeServices(transport, mockWebPipeline)
    const weeklyIssuesSpy = vi.spyOn(services.feed, 'weeklyIssues')
    const page = useRankingPage(services, vi.fn(), 'popular')

    const nonWeeklyBoards = RANKING_BOARDS.filter((board) => board.id !== 'weekly')
    expect(nonWeeklyBoards).toHaveLength(13)

    await page.actions.ensureLoaded('popular')
    for (const board of nonWeeklyBoards) {
      await page.actions.selectBoard(board.id)
      const wrapper = mount(RankingPageView, {
        global: { plugins: [createPinia()] },
        props: { model: page.vm.value },
      })
      expect(wrapper.find('[data-testid="ranking-weekly-issue-select"]').exists()).toBe(false)
      expect(wrapper.find('[data-testid="ranking-weekly-issue-picker"]').exists()).toBe(false)
      expect(wrapper.find('[data-testid="ranking-summary"]').exists()).toBe(true)
      wrapper.unmount()
    }

    expect(weeklyIssuesSpy).toHaveBeenCalledTimes(0)
  })

  it('lazy-loads weeklyIssues on entering weekly, formats options in-place, and switches issues with URL sync', async () => {
    const pinia = createPinia()
    setActivePinia(pinia)
    const transport = new MockNativeTransport({ jobTickMs: 1 })
    const services = new NativeServices(transport, mockWebPipeline)
    const weeklyIssuesSpy = vi.spyOn(services.feed, 'weeklyIssues')
    const rankingSpy = vi.spyOn(services.feed, 'ranking')

    const router = createRouter({
      history: createMemoryHistory(),
      routes: [
        { path: '/ranking', component: RankingPage },
        { path: '/video/:id', component: { template: '<div />' } },
      ],
    })
    await router.push('/ranking?board=popular')
    await router.isReady()

    const wrapper = mount(RankingPage, {
      attachTo: document.body,
      global: {
        plugins: [pinia, router],
        provide: { [SERVICES_KEY as symbol]: services },
      },
    })
    await flushPromises()

    expect(weeklyIssuesSpy).toHaveBeenCalledTimes(0)
    expect(wrapper.find('[data-testid="ranking-weekly-issue-select"]').exists()).toBe(false)

    // Switch to 每周必看 (weekly)
    await wrapper.find('[data-testid="ranking-tab-weekly"]').trigger('click')
    await flushPromises()

    expect(weeklyIssuesSpy).toHaveBeenCalledTimes(1)
    expect(router.currentRoute.value.query.board).toBe('weekly')
    const selectEl = wrapper.find('[data-testid="ranking-weekly-issue-select"]')
    expect(selectEl.exists()).toBe(true)
    const options = selectEl.findAll('[role="option"]')
    expect(options).toHaveLength(3)
    expect(options[0]!.text()).toBe('第 371 期 · 春季现场好歌精选')
    expect(options[1]!.text()).toBe('第 370 期 · 深夜不插电合辑')
    expect(options[2]!.text()).toBe('第 369 期 · 乐队排练室特辑')

    // Select past issue 370 -> passes weeklyNumber: 370 and syncs URL ?board=weekly&issue=370
    await options[1]!.trigger('click')
    await flushPromises()

    expect(rankingSpy).toHaveBeenLastCalledWith({ board: 'weekly', page: 1, weeklyNumber: 370 })
    expect(router.currentRoute.value.query).toEqual({ board: 'weekly', issue: '370' })

    // Switching away to popular omits issue query and hides picker (0 DOM)
    await wrapper.find('[data-testid="ranking-tab-popular"]').trigger('click')
    await flushPromises()

    expect(router.currentRoute.value.query).toEqual({ board: 'popular' })
    expect(wrapper.find('[data-testid="ranking-weekly-issue-select"]').exists()).toBe(false)

    wrapper.unmount()
  })

  it('loads deep-linked /ranking?board=weekly&issue=370 directly and enqueues active issue on playChart', async () => {
    const transport = new MockNativeTransport({ jobTickMs: 1 })
    const services = new NativeServices(transport, mockWebPipeline)
    const rankingSpy = vi.spyOn(services.feed, 'ranking')
    const visited: Array<string | { path: string; query?: Record<string, string> }> = []

    const page = useRankingPage(services, (to) => visited.push(to), 'weekly', 370)
    await page.actions.ensureLoaded()

    expect(rankingSpy).toHaveBeenCalledWith({ board: 'weekly', page: 1, weeklyNumber: 370 })
    expect(page.vm.value.selectedWeeklyNumber).toBe(370)
    expect(page.vm.value.status).toBe('ready')
    expect(page.vm.value.items.length).toBeGreaterThan(0)

    page.actions.playChart()
    expect(useQueueStore().items).toHaveLength(page.vm.value.items.length)
    expect(visited[0]).toBe(`/video/${encodeURIComponent(page.vm.value.items[0]!.videoId)}`)
  })

  it('isolates rapid issue switches so stale slow responses never overwrite the newer issue', async () => {
    const transport = new MockNativeTransport({ jobTickMs: 1 })
    const services = new NativeServices(transport, mockWebPipeline)

    let resolve370!: (value: RankingFeedPageModel) => void
    let resolve369!: (value: RankingFeedPageModel) => void

    vi.spyOn(services.feed, 'ranking').mockImplementation((input) => {
      const weeklyNumber = typeof input === 'object' ? input.weeklyNumber : undefined
      if (weeklyNumber === 370) {
        return new Promise<RankingFeedPageModel>((resolve) => { resolve370 = resolve })
      }
      if (weeklyNumber === 369) {
        return new Promise<RankingFeedPageModel>((resolve) => { resolve369 = resolve })
      }
      return Promise.resolve({
        board: 'weekly',
        items: [makeWeeklyVideo('BV1W371', '第371期视频')],
        page: 1,
        hasMore: false,
        chartLabel: '第371期',
      })
    })

    const page = useRankingPage(services, vi.fn(), 'weekly')
    await page.actions.ensureLoaded()
    expect(page.vm.value.items[0]!.videoId).toBe('BV1W371')

    const req370 = page.actions.selectWeeklyIssue(370)
    const req369 = page.actions.selectWeeklyIssue(369)

    // 369 resolves first
    resolve369({
      board: 'weekly',
      items: [makeWeeklyVideo('BV1W369', '第369期视频')],
      page: 1,
      hasMore: false,
      chartLabel: '第369期',
    })
    await req369
    expect(page.vm.value.selectedWeeklyNumber).toBe(369)
    expect(page.vm.value.items[0]!.videoId).toBe('BV1W369')

    // Stale 370 resolves late -> MUST be discarded!
    resolve370({
      board: 'weekly',
      items: [makeWeeklyVideo('BV1W370', '第370期过期视频')],
      page: 1,
      hasMore: false,
      chartLabel: '第370期',
    })
    await req370
    expect(page.vm.value.selectedWeeklyNumber).toBe(369)
    expect(page.vm.value.items[0]!.videoId).toBe('BV1W369')
  })

  it('shows honest error + retry state without falling back when a specific past issue fails', async () => {
    const transport = new MockNativeTransport({ jobTickMs: 1 })
    const services = new NativeServices(transport, mockWebPipeline)
    let fail369 = true

    const rankingSpy = vi.spyOn(services.feed, 'ranking').mockImplementation((input) => {
      const weeklyNumber = typeof input === 'object' ? input.weeklyNumber : undefined
      if (weeklyNumber === 369) {
        if (fail369) {
          return Promise.reject(new Error('ISSUE_369_UNAVAILABLE'))
        }
        return Promise.resolve({
          board: 'weekly',
          items: [makeWeeklyVideo('BV1W369OK', '第369期恢复成功')],
          page: 1,
          hasMore: false,
          chartLabel: '第369期',
        })
      }
      return Promise.resolve({
        board: 'weekly',
        items: [makeWeeklyVideo('BV1W371', '第371期最新')],
        page: 1,
        hasMore: false,
        chartLabel: '第371期',
      })
    })

    const page = useRankingPage(services, vi.fn(), 'weekly')
    await page.actions.ensureLoaded()
    expect(page.vm.value.items[0]!.videoId).toBe('BV1W371')

    // Switch to failing historical issue 369 -> MUST NOT display 371 or popular items
    await page.actions.selectWeeklyIssue(369)
    expect(page.vm.value.selectedWeeklyNumber).toBe(369)
    expect(page.vm.value.status).toBe('error')
    expect(page.vm.value.items).toHaveLength(0)
    expect(page.vm.value.errorMessage).toContain('加载失败')

    const wrapper = mount(RankingPageView, {
      global: { plugins: [createPinia()] },
      props: { model: page.vm.value },
    })
    expect(wrapper.find('[role="alert"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="ranking-weekly-issue-select"]').exists()).toBe(true)
    expect(wrapper.text()).toContain('重试')
    wrapper.unmount()

    // Retry re-requests weeklyNumber: 369 and recovers cleanly
    fail369 = false
    await page.actions.retry()
    expect(rankingSpy).toHaveBeenLastCalledWith({ board: 'weekly', page: 1, weeklyNumber: 369 })
    expect(page.vm.value.status).toBe('ready')
    expect(page.vm.value.items[0]!.videoId).toBe('BV1W369OK')
  })

  it('does not fall back to the latest issue date span when an unknown issue number like 99999 is requested (S18-UX1-01)', async () => {
    const pinia = createPinia()
    setActivePinia(pinia)
    const transport = new MockNativeTransport({ jobTickMs: 1 })
    const services = new NativeServices(transport, mockWebPipeline)
    vi.spyOn(services.feed, 'weeklyIssues').mockResolvedValueOnce([
      { number: 371, label: '第371期', name: '2026第371期 05.01 - 05.07', subject: '最新一期主题' },
      { number: 370, label: '第370期', name: '2026第370期 04.24 - 04.30', subject: '上期主题' },
    ])
    vi.spyOn(services.feed, 'ranking').mockRejectedValueOnce(new Error('WEEKLY_ISSUE_NOT_FOUND'))

    const router = createRouter({
      history: createMemoryHistory(),
      routes: [
        { path: '/ranking', component: RankingPage },
        { path: '/video/:id', component: { template: '<div />' } },
      ],
    })
    await router.push('/ranking?board=weekly&issue=99999')
    await router.isReady()

    const wrapper = mount(RankingPage, {
      attachTo: document.body,
      global: {
        plugins: [pinia, router],
        provide: { [SERVICES_KEY as symbol]: services },
      },
    })
    await flushPromises()

    expect(wrapper.find('[role="alert"]').exists()).toBe(true)
    expect(wrapper.text()).not.toContain('05.01 - 05.07')
    const summary = wrapper.find('[data-testid="ranking-summary"]')
    expect(summary.exists() ? summary.text() : '').not.toContain('05.01 - 05.07')
    wrapper.unmount()
  })
})
