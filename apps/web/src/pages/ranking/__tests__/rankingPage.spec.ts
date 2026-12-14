import { mockWebPipeline } from '@test/mockWebPipeline'
import { MockNativeTransport } from '@test/MockNativeTransport'
import { mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { nextTick } from 'vue'
import RankingPageView from '@/pages/ranking/components/RankingPageView.vue'
import { useRankingPage } from '@/pages/ranking/hooks/useRankingPage'
import { NativeServices } from '@/services/NativeServices'
import { useQueueStore } from '@/stores/queue'
import { RANKING_BOARDS } from '@/types/ranking'

describe('Sprint 13 14-Board All-Category Rankings (/ranking)', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
  })

  it('loads all 14 boards cleanly, displays editorialNote on precious, replaces queue on Play Chart, and renders zero retro buttons', async () => {
    const transport = new MockNativeTransport({ jobTickMs: 1 })
    const services = new NativeServices(transport, mockWebPipeline)
    const rankingSpy = vi.spyOn(services.feed, 'ranking')
    const visited: Array<string | { path: string; query?: Record<string, string> }> = []

    const page = useRankingPage(services, (to) => visited.push(to), 'popular')
    await page.actions.ensureLoaded()
    expect(rankingSpy).toHaveBeenCalledWith('popular', 1)
    expect(page.vm.value.status).toBe('ready')
    expect(page.vm.value.items.length).toBeGreaterThan(0)
    expect(page.vm.value.items[0]!.rank).toBe(1)

    // Switch to 入站必刷 (precious) -> displays official editorialNote
    await page.actions.selectBoard('precious')
    expect(rankingSpy).toHaveBeenCalledWith('precious', 1)
    expect(page.vm.value.items.some((item) => Boolean(item.editorialNote))).toBe(true)

    const wrapper = mount(RankingPageView, {
      global: { plugins: [createPinia()] },
      props: { model: page.vm.value },
    })
    // Single horizontal strip exposes all 14 boards
    expect(wrapper.findAll('[role="tab"]')).toHaveLength(RANKING_BOARDS.length)
    expect(wrapper.findAll('[role="tab"]')).toHaveLength(14)
    expect(wrapper.findAll('[data-testid="chart-rank"]').length).toBe(page.vm.value.items.length)
    expect(wrapper.find('[data-testid="ranking-editorial-note"]').exists()).toBe(true)
    expect(wrapper.text()).not.toContain('换一换')
    expect(wrapper.text()).not.toContain('加载更多')
    wrapper.unmount()

    // Switch to partition board (动画 / rank_anime)
    await page.actions.selectBoard('rank_anime')
    expect(rankingSpy).toHaveBeenCalledWith('rank_anime', 1)
    expect(page.vm.value.items.length).toBeGreaterThan(0)

    // Play Chart replaces queue & navigates to #1 video
    page.actions.playChart()
    expect(useQueueStore().items).toHaveLength(page.vm.value.items.length)
    expect(useQueueStore().currentIndex).toBe(0)
    expect(visited[0]).toBe(`/video/${encodeURIComponent(page.vm.value.items[0]!.videoId)}`)
  })

  it('auto-scrolls active board tab horizontally without vertical scrollIntoView and dynamically toggles fade masks at scroll end (UXB-09b)', async () => {
    const transport = new MockNativeTransport({ jobTickMs: 1 })
    const services = new NativeServices(transport, mockWebPipeline)
    const page = useRankingPage(services, vi.fn(), 'popular')
    await page.actions.ensureLoaded()

    const wrapper = mount(RankingPageView, {
      global: { plugins: [createPinia()] },
      props: { model: { ...page.vm.value, activeBoard: 'popular' } },
    })

    const strip = wrapper.get('[data-testid="ranking-board-strip"]')
    const stripEl = strip.element as HTMLElement
    Object.defineProperty(stripEl, 'clientWidth', { configurable: true, value: 340 })
    Object.defineProperty(stripEl, 'scrollWidth', { configurable: true, value: 1000 })
    stripEl.scrollLeft = 0
    stripEl.getBoundingClientRect = () => ({
      left: 0,
      right: 340,
      top: 0,
      bottom: 40,
      width: 340,
      height: 40,
      x: 0,
      y: 0,
      toJSON: () => ({}),
    })

    const scrollIntoViewSpies: ReturnType<typeof vi.fn>[] = []
    wrapper.findAll('.board-tab').forEach((tab, idx) => {
      const el = tab.element as HTMLElement
      const left = idx * 72
      el.getBoundingClientRect = () => ({
        left: left - stripEl.scrollLeft,
        right: left + 68 - stripEl.scrollLeft,
        top: 0,
        bottom: 36,
        width: 68,
        height: 36,
        x: left - stripEl.scrollLeft,
        y: 0,
        toJSON: () => ({}),
      })
      const spy = vi.fn()
      el.scrollIntoView = spy
      scrollIntoViewSpies.push(spy)
    })

    // Initial state at left edge -> right fade only
    await strip.trigger('scroll')
    await nextTick()
    expect(strip.classes()).not.toContain('has-left-fade')
    expect(strip.classes()).toContain('has-right-fade')

    // Switch to rightmost board (纪录片 / rank_doc) -> scrolls horizontally to end, right fade turns OFF!
    await wrapper.setProps({
      model: { ...page.vm.value, activeBoard: 'rank_doc' },
    })
    await nextTick()
    await nextTick()

    expect(stripEl.scrollLeft).toBe(660)
    expect(strip.classes()).toContain('has-left-fade')
    expect(strip.classes()).not.toContain('has-right-fade')
    expect(scrollIntoViewSpies.every((s) => s.mock.calls.length === 0)).toBe(true)

    wrapper.unmount()
  })
})
