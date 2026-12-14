import { mockWebPipeline } from '@test/mockWebPipeline'
import { MockNativeTransport } from '@test/MockNativeTransport'
import { flushPromises, mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { defineComponent, nextTick } from 'vue'
import { createMemoryHistory, createRouter } from 'vue-router'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { useAppBootstrap } from '@/app/bootstrap/useAppBootstrap'
import livePageViewSource from '@/pages/live/components/LivePageView.vue?raw'
import LivePageView from '@/pages/live/components/LivePageView.vue'
import { makeLiveAreaBucketKey, useLivePage } from '@/pages/live/hooks/useLivePage'
import LivePage from '@/pages/live/index.vue'
import { SERVICES_KEY } from '@/services/context'
import { NativeServices } from '@/services/NativeServices'
import type { LiveRoomsPage } from '@/types/live'

async function setup() {
  const transport = new MockNativeTransport({ jobTickMs: 1 })
  const services = new NativeServices(transport, mockWebPipeline)
  await useAppBootstrap(services).start()
  return { transport, services }
}

describe('Sprint 25 Pillar 2: Live Plaza official sub-areas & composite LRU buckets', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
  })

  it('enforces strict 0 DOM on followed tab, popular root (area 0), and parent areas with no sub-areas (e.g. 赛事)', async () => {
    const { services } = await setup()
    const page = useLivePage(services, vi.fn())
    await page.actions.ensureLoaded()

    const wrapper = mount(LivePageView, {
      props: { model: page.vm.value },
    })

    // 1. Followed tab -> 0 DOM for both primary and secondary rails
    expect(page.vm.value.activeTab).toBe('followed')
    expect(wrapper.find('[data-testid="live-area-rail"]').exists()).toBe(false)
    expect(wrapper.find('[data-testid="live-sub-area-strip"]').exists()).toBe(false)

    // 2. Popular root (全部 / activeAreaId === 0) -> primary rail exists, sub-area strip is 0 DOM
    await page.actions.selectTab('popular')
    await wrapper.setProps({ model: page.vm.value })
    expect(page.vm.value.activeAreaId).toBe(0)
    expect(page.vm.value.activeSubAreaId).toBe(0)
    expect(page.vm.value.activeSubAreas).toEqual([])
    expect(wrapper.find('[data-testid="live-area-rail"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="live-sub-area-strip"]').exists()).toBe(false)

    // 3. Parent area with empty subAreas (赛事 id=13, 电台 id=5) -> strictly 0 DOM
    await page.actions.selectArea(13)
    await wrapper.setProps({ model: page.vm.value })
    expect(page.vm.value.activeAreaId).toBe(13)
    expect(page.vm.value.activeSubAreas).toEqual([])
    expect(wrapper.find('[data-testid="live-sub-area-strip"]').exists()).toBe(false)

    await page.actions.selectArea(5)
    await wrapper.setProps({ model: page.vm.value })
    expect(page.vm.value.activeAreaId).toBe(5)
    expect(wrapper.find('[data-testid="live-sub-area-strip"]').exists()).toBe(false)

    wrapper.unmount()
  })

  it('renders sub-area strip with 0 extra live.areas requests, forwards areaId across loadMore/refresh, reuses composite ${parent}:${sub} LRU cache, and resets subAreaId on parent switch', async () => {
    const { services } = await setup()
    const areasSpy = vi.spyOn(services.live, 'areas')
    const popularSpy = vi.spyOn(services.live, 'popular')

    const page = useLivePage(services, vi.fn())
    await page.actions.selectTab('popular')
    expect(areasSpy).toHaveBeenCalledTimes(1)
    expect(popularSpy).toHaveBeenCalledWith({ page: 1, parentAreaId: 0 })

    // Select 网游 (parentAreaId = 2) -> 0 extra live.areas calls, shows sub-area strip
    await page.actions.selectArea(2)
    expect(areasSpy).toHaveBeenCalledTimes(1)
    expect(popularSpy).toHaveBeenLastCalledWith({ page: 1, parentAreaId: 2 })
    expect(page.vm.value.activeSubAreaId).toBe(0)
    expect(page.vm.value.activeSubAreas.map((s) => s.id)).toEqual([86, 329, 87])

    const wrapper = mount(LivePageView, {
      props: { model: page.vm.value },
    })
    const strip = wrapper.get('[data-testid="live-sub-area-strip"]')
    expect(strip.attributes('data-no-pull-refresh')).toBe('true')
    expect(strip.attributes('role')).toBe('tablist')
    const subPills = wrapper.findAll('[data-testid="live-sub-area-pill"]')
    expect(subPills.map((p) => p.text())).toEqual(['全部', '英雄联盟', '无畏契约', '守望先锋'])
    expect(subPills[0]!.attributes('data-sub-area-id')).toBe('0')
    expect(subPills[0]!.classes()).toContain('is-active')

    // Select 英雄联盟 (subAreaId = 86) with pagination support
    popularSpy.mockResolvedValueOnce({
      items: [
        {
          roomId: 200_086_1,
          uid: 'u1',
          title: '英雄联盟 S 赛复盘',
          uname: '峡谷解说',
          avatarUrl: 'mock-avatar-1',
          coverUrl: 'mock-cover-1',
          online: 35_000,
          areaName: '英雄联盟',
          parentAreaName: '网游',
          liveStatus: 1,
        },
      ],
      page: 1,
      hasMore: true,
    })
    await page.actions.selectSubArea(86)
    await wrapper.setProps({ model: page.vm.value })
    expect(areasSpy).toHaveBeenCalledTimes(1)
    expect(popularSpy).toHaveBeenLastCalledWith({ page: 1, parentAreaId: 2, areaId: 86 })
    expect(page.vm.value.activeSubAreaId).toBe(86)
    expect(page.vm.value.rooms.map((r) => r.roomId)).toEqual([200_086_1])
    expect(wrapper.get('[data-testid="live-sub-area-pill"][data-sub-area-id="86"]').classes()).toContain('is-active')

    // loadMore preserves (parentAreaId=2, areaId=86)
    popularSpy.mockResolvedValueOnce({
      items: [
        {
          roomId: 200_086_2,
          uid: 'u2',
          title: '英雄联盟高分上单',
          uname: '上单导师',
          avatarUrl: 'mock-avatar-2',
          coverUrl: 'mock-cover-2',
          online: 19_000,
          areaName: '英雄联盟',
          parentAreaName: '网游',
          liveStatus: 1,
        },
      ],
      page: 2,
      hasMore: false,
    })
    await page.actions.loadMore()
    expect(popularSpy).toHaveBeenLastCalledWith({ page: 2, parentAreaId: 2, areaId: 86 })
    expect(page.vm.value.rooms.map((r) => r.roomId)).toEqual([200_086_1, 200_086_2])

    // refresh preserves (parentAreaId=2, areaId=86)
    await page.actions.refresh()
    expect(popularSpy).toHaveBeenLastCalledWith({ page: 1, parentAreaId: 2, areaId: 86 })

    // Switch to 无畏契约 (329) -> distinct composite bucket 2:329
    await page.actions.selectSubArea(329)
    expect(popularSpy).toHaveBeenLastCalledWith({ page: 1, parentAreaId: 2, areaId: 329 })
    expect(page.vm.value.activeSubAreaId).toBe(329)
    expect(page.vm.value.rooms[0]!.areaName).toBe('无畏契约')

    // Switch back to 英雄联盟 (86) -> hits 2:86 cache (0 extra RPC!)
    const callsBeforeHit = popularSpy.mock.calls.length
    await page.actions.selectSubArea(86)
    expect(popularSpy).toHaveBeenCalledTimes(callsBeforeHit)
    expect(page.vm.value.activeSubAreaId).toBe(86)
    expect(page.vm.value.rooms[0]!.areaName).toBe('英雄联盟')

    // Switch back to 全部 (0) -> hits 2:0 cache (0 extra RPC!)
    await page.actions.selectSubArea(0)
    expect(popularSpy).toHaveBeenCalledTimes(callsBeforeHit)
    expect(page.vm.value.activeSubAreaId).toBe(0)

    // Switch parent area to 手游 (3) -> resets activeSubAreaId to 0 & omits areaId
    await page.actions.selectSubArea(86)
    expect(page.vm.value.activeSubAreaId).toBe(86)
    await page.actions.selectArea(3)
    await wrapper.setProps({ model: page.vm.value })
    expect(page.vm.value.activeAreaId).toBe(3)
    expect(page.vm.value.activeSubAreaId).toBe(0)
    expect(popularSpy).toHaveBeenLastCalledWith({ page: 1, parentAreaId: 3 })
    expect(wrapper.findAll('[data-testid="live-sub-area-pill"]').map((p) => p.text())).toEqual([
      '全部',
      '王者荣耀',
      '原神',
    ])
    expect(makeLiveAreaBucketKey(0, 86)).toBe('0:0')
    expect(makeLiveAreaBucketKey(2, 86)).toBe('2:86')

    wrapper.unmount()
  })

  it('guards against out-of-order responses when rapidly switching between sub-areas', async () => {
    const { services } = await setup()
    const popularSpy = vi.spyOn(services.live, 'popular')
    const page = useLivePage(services, vi.fn())
    await page.actions.selectTab('popular')
    await page.actions.selectArea(2)

    let resolveSlow86!: (v: LiveRoomsPage) => void
    const slow86Promise = new Promise<LiveRoomsPage>((resolve) => {
      resolveSlow86 = resolve
    })
    popularSpy.mockReturnValueOnce(slow86Promise)
    popularSpy.mockResolvedValueOnce({
      items: [
        {
          roomId: 329_001,
          uid: 'fast-329',
          title: '无畏契约最新赛况',
          uname: '瓦罗兰特官播',
          avatarUrl: 'mock-avatar-2',
          coverUrl: 'mock-cover-2',
          online: 51_200,
          areaName: '无畏契约',
          parentAreaName: '网游',
          liveStatus: 1,
        },
      ],
      page: 1,
      hasMore: false,
    })

    const req86 = page.actions.selectSubArea(86)
    const req329 = page.actions.selectSubArea(329)
    await req329

    expect(page.vm.value.activeSubAreaId).toBe(329)
    expect(page.vm.value.rooms.map((r) => r.roomId)).toEqual([329_001])

    // Late stale response for 86 must NOT overwrite 329
    resolveSlow86({
      items: [
        {
          roomId: 86_999,
          uid: 'stale-86',
          title: '过期英雄联盟房间',
          uname: 'Stale',
          avatarUrl: '',
          coverUrl: '',
          online: 100,
          areaName: '英雄联盟',
          parentAreaName: '网游',
          liveStatus: 1,
        },
      ],
      page: 1,
      hasMore: false,
    })
    await req86

    expect(page.vm.value.activeSubAreaId).toBe(329)
    expect(page.vm.value.rooms.map((r) => r.roomId)).toEqual([329_001])

    // Re-selecting 86 later must reload cleanly rather than staying stuck in loading
    await page.actions.selectSubArea(86)
    expect(page.vm.value.activeSubAreaId).toBe(86)
    expect(page.vm.value.status).toBe('ready')
    expect(page.vm.value.rooms.some((r) => r.roomId === 86_999)).toBe(false)
  })

  it('restores and syncs ?area=&subArea= URL queries in live/index.vue and strips orphan ?subArea=', async () => {
    const { services } = await setup()
    const popularSpy = vi.spyOn(services.live, 'popular')

    const router = createRouter({
      history: createMemoryHistory(),
      routes: [
        { path: '/', component: defineComponent({ template: '<div />' }) },
        { path: '/live', component: LivePage },
      ],
    })
    await router.push('/live?area=2&subArea=86')
    await router.isReady()

    const wrapper = mount(LivePage, {
      global: {
        plugins: [router],
        provide: { [SERVICES_KEY as symbol]: services },
      },
    })
    await flushPromises()

    // Deep-link loads 2:86 directly without wasted 2:0 call
    expect(popularSpy).toHaveBeenCalledWith({ page: 1, parentAreaId: 2, areaId: 86 })
    expect(popularSpy).not.toHaveBeenCalledWith({ page: 1, parentAreaId: 2 })
    expect(wrapper.get('[data-testid="live-area-pill"][data-area-id="2"]').classes()).toContain('is-active')
    expect(wrapper.get('[data-testid="live-sub-area-pill"][data-sub-area-id="86"]').classes()).toContain('is-active')

    // Click 手游 (3) -> resets subArea in URL
    await wrapper.get('[data-testid="live-area-pill"][data-area-id="3"]').trigger('click')
    await flushPromises()
    expect(router.currentRoute.value.query).toEqual({ area: '3' })

    // Click 原神 (321) -> syncs ?area=3&subArea=321
    await wrapper.get('[data-testid="live-sub-area-pill"][data-sub-area-id="321"]').trigger('click')
    await flushPromises()
    expect(router.currentRoute.value.query).toEqual({ area: '3', subArea: '321' })

    // Navigate to orphan ?subArea=86 -> stripped cleanly
    await router.push('/live?subArea=86')
    await flushPromises()
    expect(router.currentRoute.value.query.subArea).toBeUndefined()

    wrapper.unmount()
  })

  it('auto-scrolls narrow sub-area rail horizontally via rail.scrollLeft with >= 24px right fade clearance and honors CSS/watch redlines', async () => {
    const { services } = await setup()
    const page = useLivePage(services, vi.fn())
    await page.actions.selectTab('popular')
    await page.actions.selectArea(2)

    const wrapper = mount(LivePageView, {
      props: { model: page.vm.value },
    })

    const stripEl = wrapper.get('[data-testid="live-sub-area-strip"]').element as HTMLElement
    Object.defineProperty(stripEl, 'clientWidth', { configurable: true, value: 220 })
    Object.defineProperty(stripEl, 'scrollWidth', { configurable: true, value: 340 })
    stripEl.scrollLeft = 0

    const pills = wrapper.findAll('[data-testid="live-sub-area-pill"]')
    const geometries = [
      { left: 0, width: 52 },
      { left: 56, width: 76 },
      { left: 136, width: 76 },
      { left: 216, width: 76 },
    ]
    const scrollIntoViewSpies: ReturnType<typeof vi.fn>[] = []
    pills.forEach((pill, idx) => {
      const el = pill.element as HTMLElement
      const geo = geometries[idx]!
      Object.defineProperty(el, 'offsetLeft', { configurable: true, value: geo.left })
      Object.defineProperty(el, 'offsetWidth', { configurable: true, value: geo.width })
      const spy = vi.fn()
      el.scrollIntoView = spy
      scrollIntoViewSpies.push(spy)
    })

    // Select far-right sub-area (87): right edge 292 -> scrollLeft >= 96 so 292 - scrollLeft <= 220 - 24 (196)
    await page.actions.selectSubArea(87)
    await wrapper.setProps({ model: page.vm.value })
    await nextTick()
    await nextTick()
    expect(stripEl.scrollLeft).toBe(120)
    expect(292 - stripEl.scrollLeft).toBeLessThanOrEqual(220 - 24)
    expect(scrollIntoViewSpies.every((s) => s.mock.calls.length === 0)).toBe(true)

    // Back to 全部 (0) -> scrollLeft resets cleanly to 0
    await page.actions.selectSubArea(0)
    await wrapper.setProps({ model: page.vm.value })
    await nextTick()
    await nextTick()
    expect(stripEl.scrollLeft).toBe(0)

    // Static CSS & Vue watch redlines check
    expect(livePageViewSource).not.toMatch(/:global\(\s*(?::root|html)\b/)
    expect(livePageViewSource).not.toMatch(/backdrop-filter/i)
    expect(livePageViewSource).not.toMatch(/contain\s*:\s*[^;]*layout/)
    expect(livePageViewSource).not.toMatch(/box-sizing|boxSizing/)
    expect(livePageViewSource).not.toMatch(/\bv-html\b/)
    expect(livePageViewSource).not.toMatch(/watch\(\s*\(\)\s*=>\s*\[/)

    wrapper.unmount()
  })

  it('validates mismatched (?area=1&subArea=86) and sub-area-less (?area=13&subArea=86) deep links back to subArea=0, cleans URL, and reloads parent:0 while keeping valid (?area=2&subArea=86) zero-overhead (S25-UX2-01)', async () => {
    // 1. Cold mount with mismatched subArea (86 belongs to 网游 2, NOT 娱乐 1)
    const { services: s1 } = await setup()
    const popularSpy1 = vi.spyOn(s1.live, 'popular')
    const router1 = createRouter({
      history: createMemoryHistory(),
      routes: [{ path: '/live', component: LivePage }],
    })
    await router1.push('/live?area=1&subArea=86')
    await router1.isReady()

    const w1 = mount(LivePage, {
      global: { plugins: [router1], provide: { [SERVICES_KEY as symbol]: s1 } },
    })
    await flushPromises()

    expect(router1.currentRoute.value.query).toEqual({ area: '1' })
    expect(popularSpy1).toHaveBeenLastCalledWith({ page: 1, parentAreaId: 1 })
    expect(w1.get('[data-testid="live-area-pill"][data-area-id="1"]').classes()).toContain('is-active')
    expect(w1.get('[data-testid="live-sub-area-pill"][data-sub-area-id="0"]').classes()).toContain('is-active')

    // Warm navigation to another mismatch (?area=1&subArea=329) after areas are cached:
    // MUST immediately normalize to subArea=0 without even firing a bogus areaId=329 RPC
    popularSpy1.mockClear()
    await router1.push('/live?area=1&subArea=329')
    await flushPromises()
    expect(router1.currentRoute.value.query).toEqual({ area: '1' })
    expect(popularSpy1).not.toHaveBeenCalledWith(expect.objectContaining({ areaId: 329 }))
    w1.unmount()

    // 2. Cold mount on parent area with NO subAreas (赛事 13 + bogus subArea=86)
    setActivePinia(createPinia())
    const { services: s2 } = await setup()
    const popularSpy2 = vi.spyOn(s2.live, 'popular')
    const router2 = createRouter({
      history: createMemoryHistory(),
      routes: [{ path: '/live', component: LivePage }],
    })
    await router2.push('/live?area=13&subArea=86')
    await router2.isReady()

    const w2 = mount(LivePage, {
      global: { plugins: [router2], provide: { [SERVICES_KEY as symbol]: s2 } },
    })
    await flushPromises()

    expect(router2.currentRoute.value.query).toEqual({ area: '13' })
    expect(popularSpy2).toHaveBeenLastCalledWith({ page: 1, parentAreaId: 13 })
    expect(w2.find('[data-testid="live-sub-area-strip"]').exists()).toBe(false)
    w2.unmount()

    // 3. Valid deep link (?area=2&subArea=86) still preserves URL & makes 0 redundant 2:0 calls
    setActivePinia(createPinia())
    const { services: s3 } = await setup()
    const popularSpy3 = vi.spyOn(s3.live, 'popular')
    const router3 = createRouter({
      history: createMemoryHistory(),
      routes: [{ path: '/live', component: LivePage }],
    })
    await router3.push('/live?area=2&subArea=86')
    await router3.isReady()

    const w3 = mount(LivePage, {
      global: { plugins: [router3], provide: { [SERVICES_KEY as symbol]: s3 } },
    })
    await flushPromises()

    expect(router3.currentRoute.value.query).toEqual({ area: '2', subArea: '86' })
    expect(popularSpy3).toHaveBeenCalledWith({ page: 1, parentAreaId: 2, areaId: 86 })
    expect(popularSpy3).not.toHaveBeenCalledWith({ page: 1, parentAreaId: 2 })
    expect(w3.get('[data-testid="live-sub-area-pill"][data-sub-area-id="86"]').classes()).toContain('is-active')
    w3.unmount()
  })

  it('resets activeAreaId & activeSubAreaId to 0 when navigating back to /live without area query (UXC-05)', async () => {
    const { services } = await setup()
    const popularSpy = vi.spyOn(services.live, 'popular')
    const router = createRouter({
      history: createMemoryHistory(),
      routes: [{ path: '/live', component: LivePage }],
    })
    await router.push('/live?area=3&subArea=321')
    await router.isReady()

    const wrapper = mount(LivePage, {
      global: { plugins: [router], provide: { [SERVICES_KEY as symbol]: services } },
    })
    await flushPromises()
    expect(wrapper.get('[data-testid="live-area-pill"][data-area-id="3"]').classes()).toContain('is-active')
    expect(wrapper.get('[data-testid="live-sub-area-pill"][data-sub-area-id="321"]').classes()).toContain('is-active')

    // Navigating to /live with no area query must reset to 全部 (0)
    await router.push('/live')
    await flushPromises()
    expect(wrapper.get('[data-testid="live-area-pill"][data-area-id="0"]').classes()).toContain('is-active')
    expect(wrapper.find('[data-testid="live-sub-area-strip"]').exists()).toBe(false)
    expect(popularSpy).toHaveBeenLastCalledWith({ page: 1, parentAreaId: 0 })
    wrapper.unmount()
  })

  it('toggles dynamic left/right overflow fade masks on area & sub-area rails and prevents capsule shearing (UXC-04 & UXC-13a)', async () => {
    const { services } = await setup()
    const page = useLivePage(services, vi.fn())
    await page.actions.selectTab('popular')
    await page.actions.selectArea(2)

    const wrapper = mount(LivePageView, {
      props: { model: page.vm.value },
    })
    await nextTick()

    const areaRail = wrapper.get('[data-testid="live-area-rail"]')
    const railEl = areaRail.element as HTMLElement

    // Not overflowing -> neither fade class applied
    Object.defineProperty(railEl, 'clientWidth', { configurable: true, value: 400 })
    Object.defineProperty(railEl, 'scrollWidth', { configurable: true, value: 360 })
    railEl.scrollLeft = 0
    await areaRail.trigger('scroll')
    expect(areaRail.classes()).not.toContain('is-overflow-left')
    expect(areaRail.classes()).not.toContain('is-overflow-right')

    // Overflowing right at scrollLeft=0 -> right fade only
    Object.defineProperty(railEl, 'scrollWidth', { configurable: true, value: 600 })
    railEl.scrollLeft = 0
    await areaRail.trigger('scroll')
    expect(areaRail.classes()).not.toContain('is-overflow-left')
    expect(areaRail.classes()).toContain('is-overflow-right')

    // Mid-scroll -> both fades
    railEl.scrollLeft = 100
    await areaRail.trigger('scroll')
    expect(areaRail.classes()).toContain('is-overflow-left')
    expect(areaRail.classes()).toContain('is-overflow-right')

    // End-scroll -> left fade only
    railEl.scrollLeft = 200
    await areaRail.trigger('scroll')
    expect(areaRail.classes()).toContain('is-overflow-left')
    expect(areaRail.classes()).not.toContain('is-overflow-right')

    // UXC-04 CSS check: desktop explicit min-height: 2rem & height: auto rail
    expect(livePageViewSource).toContain('min-height: 2rem;')
    expect(livePageViewSource).toContain('padding-block: 0.15rem;')

    wrapper.unmount()
  })
})
