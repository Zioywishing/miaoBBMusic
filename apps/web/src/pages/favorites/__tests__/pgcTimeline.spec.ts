import { flushPromises, mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { defineComponent } from 'vue'
import { createMemoryHistory, createRouter, RouterView } from 'vue-router'
import { mockWebPipeline } from '@test/mockWebPipeline'
import { MockNativeTransport } from '@test/MockNativeTransport'
import { useAppBootstrap } from '@/app/bootstrap/useAppBootstrap'
import PgcTimelineView from '@/pages/favorites/components/PgcTimelineView.vue'
import { resolveTimelineEpisodePath, usePgcTimeline } from '@/pages/favorites/hooks/usePgcTimeline'
import FavoritesPage from '@/pages/favorites/index.vue'
import { SERVICES_KEY } from '@/services/context'
import { NativeServices } from '@/services/NativeServices'
import { useAuthStore } from '@/stores/auth'

async function mountFavoritesHost(
  initialPath: string,
  options: { authenticated?: boolean } = {},
) {
  const pinia = createPinia()
  setActivePinia(pinia)
  const transport = new MockNativeTransport({ jobTickMs: 1 })
  const services = new NativeServices(transport, mockWebPipeline)
  await useAppBootstrap(services).start()

  if (options.authenticated === false) {
    useAuthStore(pinia).replace('anonymous', null)
  }

  const router = createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: '/favorites', component: FavoritesPage },
      { path: '/video/:id', component: defineComponent({ template: '<div data-testid="video-route" />' }) },
      { path: '/login', component: defineComponent({ template: '<div data-testid="login-route" />' }) },
      { path: '/search', component: defineComponent({ template: '<div data-testid="search-route" />' }) },
    ],
  })

  await router.push(initialPath)
  await router.isReady()

  const wrapper = mount(RouterView, {
    attachTo: document.body,
    global: {
      plugins: [pinia, router],
      provide: { [SERVICES_KEY as symbol]: services },
    },
  })
  await flushPromises()
  return { wrapper, services, router, pinia }
}

describe('Sprint 22 Pillar 3 — Official PGC Daily Timeline (番剧 / 国创)', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
    document.body.innerHTML = ''
  })

  it('lazy-loads pgc.timeline with 0 RPC while on follow tabs, syncs ?view=timeline bidirectionally, and hides status tabs in timeline view', async () => {
    const { wrapper, services, router } = await mountFavoritesHost('/favorites?tab=pgc-follow')
    const timelineSpy = vi.spyOn(services.pgc, 'timeline')

    // On follow view: strictly 0 pgc.timeline RPC & 0 DOM for timeline view
    expect(timelineSpy).toHaveBeenCalledTimes(0)
    expect(wrapper.find('[data-testid="pgc-timeline-view"]').exists()).toBe(false)
    expect(wrapper.find('[data-testid="pgc-status-filter-tabs"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="pgc-type-timeline"]').exists()).toBe(true)

    // Click 时间表 -> syncs URL ?view=timeline, hides status tabs (0 DOM), triggers 1 timeline RPC
    await wrapper.get('[data-testid="pgc-type-timeline"]').trigger('click')
    await flushPromises()

    expect(router.currentRoute.value.query).toEqual({ tab: 'pgc-follow', view: 'timeline' })
    expect(wrapper.find('[data-testid="pgc-status-filter-tabs"]').exists()).toBe(false)
    expect(wrapper.find('[data-testid="pgc-timeline-view"]').exists()).toBe(true)
    expect(timelineSpy).toHaveBeenCalledTimes(1)
    expect(timelineSpy).toHaveBeenLastCalledWith({ timelineType: 1, before: 6, after: 6 })

    // Switch back to 追番 -> removes ?view from URL and hides timeline
    await wrapper.get('[data-testid="pgc-type-bangumi"]').trigger('click')
    await flushPromises()
    expect(router.currentRoute.value.query).toEqual({ tab: 'pgc-follow' })
    expect(wrapper.find('[data-testid="pgc-timeline-view"]').exists()).toBe(false)
    expect(wrapper.find('[data-testid="pgc-status-filter-tabs"]').exists()).toBe(true)

    wrapper.unmount()
  })

  it('allows unauthenticated guests to browse the timeline without login wall while keeping login gate on 追番 / 追剧', async () => {
    const { wrapper, services } = await mountFavoritesHost('/favorites?tab=pgc-follow', {
      authenticated: false,
    })
    const timelineSpy = vi.spyOn(services.pgc, 'timeline')

    // Guest on 追番 -> top switch visible above login gate, 0 status tabs, 0 timeline RPC
    expect(wrapper.find('[data-testid="pgc-follow-toolbar"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="pgc-follow-login-gate"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="pgc-status-filter-tabs"]').exists()).toBe(false)
    expect(timelineSpy).toHaveBeenCalledTimes(0)

    // Guest switches to 时间表 -> bypasses login wall and loads public schedule!
    await wrapper.get('[data-testid="pgc-type-timeline"]').trigger('click')
    await flushPromises()

    expect(wrapper.find('[data-testid="pgc-follow-login-gate"]').exists()).toBe(false)
    expect(wrapper.find('[data-testid="pgc-timeline-view"]').exists()).toBe(true)
    expect(timelineSpy).toHaveBeenCalledTimes(1)
    expect(wrapper.findAll('[data-testid="pgc-timeline-card"]').length).toBeGreaterThan(0)

    // Guest switches back to 追剧 -> login gate returns
    await wrapper.get('[data-testid="pgc-type-cinema"]').trigger('click')
    await flushPromises()
    expect(wrapper.find('[data-testid="pgc-follow-login-gate"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="pgc-timeline-view"]').exists()).toBe(false)

    wrapper.unmount()
  })

  it('highlights today by default, switches 7 days with 0 extra RPC, switches 番剧 (1) / 国创 (4) independently, and supports forceRefresh', async () => {
    const { wrapper, services } = await mountFavoritesHost('/favorites?tab=pgc-follow&view=timeline')
    const timelineSpy = vi.spyOn(services.pgc, 'timeline')

    // Already loaded via deep-link ?view=timeline -> 7-day window rendered & today is active
    const dayBtns = wrapper.findAll('[data-testid="pgc-timeline-days"] button[role="tab"]')
    expect(dayBtns).toHaveLength(7)
    const todayBtn = dayBtns.find((btn) => btn.classes().includes('is-today'))
    expect(todayBtn).toBeDefined()
    expect(todayBtn!.classes()).toContain('is-active')
    expect(todayBtn!.text()).toContain('今天')
    expect(wrapper.findAll('[data-testid="pgc-timeline-card"]').length).toBeGreaterThan(0)

    // Switching days inside loaded bucket makes 0 network calls
    const otherDay = dayBtns.find((btn) => !btn.classes().includes('is-today'))!
    await otherDay.trigger('click')
    await flushPromises()
    expect(otherDay.classes()).toContain('is-active')
    expect(timelineSpy).toHaveBeenCalledTimes(0)

    // Switch to 国创 (4) -> fetches timelineType=4 and renders delayed & published cards
    await wrapper.get('[data-testid="timeline-type-guochuang"]').trigger('click')
    await flushPromises()
    expect(timelineSpy).toHaveBeenCalledTimes(1)
    expect(timelineSpy).toHaveBeenLastCalledWith({ timelineType: 4, before: 6, after: 6 })
    expect(wrapper.text()).toContain('凡人修仙传')
    expect(wrapper.text()).toContain('本周停更一期')

    // Switch back to 番剧 (1) -> instant in-memory hit, 0 extra RPC
    await wrapper.get('[data-testid="timeline-type-anime"]').trigger('click')
    await flushPromises()
    expect(timelineSpy).toHaveBeenCalledTimes(1)

    // Hook refresh() passes forceRefresh: true
    const page = usePgcTimeline(services, vi.fn())
    await page.actions.ensureLoaded()
    await page.actions.refresh()
    expect(timelineSpy).toHaveBeenLastCalledWith({
      timelineType: 1,
      before: 6,
      after: 6,
      forceRefresh: true,
    })

    wrapper.unmount()
  })

  it('routes published episodes to /video/ep{epId}, upcoming/delayed episodes to /video/ss{seasonId}, keeps pure covers, and humanizes errors', async () => {
    expect(resolveTimelineEpisodePath({ published: true, delayed: false, epId: 700001, seasonId: 28747 })).toBe('/video/ep700001')
    expect(resolveTimelineEpisodePath({ published: false, delayed: false, epId: 700002, seasonId: 40002 })).toBe('/video/ss40002')
    expect(resolveTimelineEpisodePath({ published: true, delayed: true, epId: 700005, seasonId: 40005 })).toBe('/video/ss40005')
    expect(resolveTimelineEpisodePath({ published: true, delayed: false, epId: 0, seasonId: 40009 })).toBe('/video/ss40009')

    const { wrapper, router } = await mountFavoritesHost('/favorites?tab=pgc-follow&view=timeline')

    // Switch to 国创 where MockNativeTransport provides 1 published + 1 upcoming + 1 delayed episode on today
    await wrapper.get('[data-testid="timeline-type-guochuang"]').trigger('click')
    await flushPromises()

    const cards = wrapper.findAll('[data-testid="pgc-timeline-card"]')
    expect(cards).toHaveLength(3)
    // Pure photography cover: 0 overlay text/stickers inside MediaCover
    for (const card of cards) {
      expect(card.get('.timeline-card-cover').text().trim()).toBe('')
    }

    // 1. Published episode -> /video/ep700001
    await cards[0]!.trigger('click')
    await flushPromises()
    expect(router.currentRoute.value.path).toBe('/video/ep700001')

    // Navigate back & test upcoming episode -> /video/ss40002
    await router.push('/favorites?tab=pgc-follow&view=timeline')
    await flushPromises()
    await wrapper.get('[data-testid="timeline-type-guochuang"]').trigger('click')
    await flushPromises()
    const cards2 = wrapper.findAll('[data-testid="pgc-timeline-card"]')
    await cards2[1]!.trigger('click')
    await flushPromises()
    expect(router.currentRoute.value.path).toBe('/video/ss40002')

    // Navigate back & test delayed episode -> /video/ss40005
    await router.push('/favorites?tab=pgc-follow&view=timeline')
    await flushPromises()
    await wrapper.get('[data-testid="timeline-type-guochuang"]').trigger('click')
    await flushPromises()
    const cards3 = wrapper.findAll('[data-testid="pgc-timeline-card"]')
    await cards3[2]!.trigger('click')
    await flushPromises()
    expect(router.currentRoute.value.path).toBe('/video/ss40005')
    wrapper.unmount()

    // Error state humanizes raw English error cleanly (zero raw English leak)
    const pinia = createPinia()
    setActivePinia(pinia)
    const services = new NativeServices(new MockNativeTransport({ jobTickMs: 1 }), mockWebPipeline)
    vi.spyOn(services.pgc, 'timeline').mockRejectedValueOnce(new Error('source error: upstream 502'))
    const tl = usePgcTimeline(services, vi.fn())
    await tl.actions.ensureLoaded()
    expect(tl.vm.value.status).toBe('error')
    expect(tl.vm.value.errorMessage).toBe('新番时间表加载失败，请重试')
    expect(tl.vm.value.errorMessage).not.toContain('source error')

    const errWrapper = mount(PgcTimelineView, {
      global: { plugins: [pinia] },
      props: { model: tl.vm.value },
    })
    expect(errWrapper.get('[data-testid="pgc-timeline-error"]').text()).toContain('新番时间表加载失败，请重试')
    errWrapper.unmount()
  })
})
