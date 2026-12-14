import { nextTick, ref } from 'vue'
import { createMemoryHistory, createRouter } from 'vue-router'
import { flushPromises, mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { MockNativeTransport } from '@test/MockNativeTransport'
import { mockWebPipeline } from '@test/mockWebPipeline'
import WatchQueuePanel from '@/components/video/WatchQueuePanel.vue'
import VideoDetailView from '@/pages/video-detail/components/VideoDetailView.vue'
import { useVideoDetailPage } from '@/pages/video-detail/hooks/useVideoDetailPage'
import VideoDetailPage from '@/pages/video-detail/index.vue'
import { SERVICES_KEY } from '@/services/context'
import { NativeServices } from '@/services/NativeServices'
import { useAuthStore } from '@/stores/auth'
import { useMediaStore } from '@/stores/media'
import { useSettingsStore } from '@/stores/settings'
import type { PgcSeasonRef, VideoSeasonModel } from '@/types/app'

function createContext() {
  const pinia = createPinia()
  setActivePinia(pinia)
  const transport = new MockNativeTransport({ jobTickMs: 1 })
  const services = new NativeServices(transport, mockWebPipeline)
  useAuthStore(pinia).replace('authenticated', {
    userId: 'user-1',
    displayName: '喵春',
    avatarId: 'mock-avatar-1',
  })
  useSettingsStore(pinia).patch({
    showComments: false,
    showRelated: false,
    showSubtitles: false,
    resumePlayback: false,
  })
  return { pinia, transport, services }
}

function mountDetailView(
  page: ReturnType<typeof useVideoDetailPage>,
  services: NativeServices,
  videoId: string,
) {
  return mount(VideoDetailView, {
    props: {
      videoId,
      status: page.vm.value.status,
      detail: page.vm.value.detail,
      favoriteDialogOpen: false,
      favoriteFolders: [],
      alreadyFavorite: false,
      related: [],
      relatedStatus: 'ready',
      activePartId: page.vm.value.activePartId,
      aiSummary: page.vm.value.aiSummary,
    },
    global: {
      provide: { [SERVICES_KEY as symbol]: services },
    },
  })
}

describe('Sprint 25 Pillar 1 — Joint Creators Staff Strip & PGC Multi-Season Switcher', () => {
  afterEach(() => {
    vi.restoreAllMocks()
    document.body.innerHTML = ''
  })

  it('renders staff strip for multi-creator UGC (0 extra RPC), navigates to /space/:mid, and falls back single broken avatar to initial', async () => {
    const { services } = createContext()
    const getVideoSpy = vi.spyOn(services.catalog, 'getVideo')
    const spaceProfileSpy = vi.spyOn(services.space, 'profile')

    const vid = ref('video-2')
    const page = useVideoDetailPage(services, vid, () => undefined)
    await page.actions.load()

    // Zero extra HTTP requests beyond getVideo
    expect(getVideoSpy).toHaveBeenCalledTimes(1)
    expect(spaceProfileSpy).not.toHaveBeenCalled()
    expect(page.vm.value.detail?.staff?.length).toBe(3)

    const wrapper = mountDetailView(page, services, vid.value)
    try {
      const strip = wrapper.get('[data-testid="video-staff-strip"]')
      expect(strip.attributes('data-no-pull-refresh')).toBe('true')

      const items = strip.findAll('[data-testid="video-staff-item"]')
      expect(items).toHaveLength(3)
      expect(items[0]!.text()).toContain('UP主')
      expect(items[1]!.text()).toContain('剪辑')
      expect(items[2]!.text()).toContain('混音')
      // No follow buttons cluttered inside staff strip
      expect(strip.text()).not.toContain('关注')

      // Lazy image attributes + single-image broken fallback to initial
      const firstImg = items[0]!.get('img')
      expect(firstImg.attributes('loading')).toBe('lazy')
      expect(firstImg.attributes('decoding')).toBe('async')
      await firstImg.trigger('error')
      await nextTick()
      expect(items[0]!.find('img').exists()).toBe(false)
      expect(items[0]!.find('.staff-initial').exists()).toBe(true)
      // Second member avatar remains unaffected
      expect(items[1]!.find('img').exists()).toBe(true)

      // Clicking 2nd staff member emits openSpace with exact mid
      const secondMid = page.vm.value.detail!.staff![1]!.mid
      await items[1]!.trigger('click')
      expect(wrapper.emitted('openSpace')).toEqual([[secondMid]])
    } finally {
      wrapper.unmount()
    }
  })

  it('enforces strict 0 DOM for staff strip on single-UP videos, single-entry staff, and PGC episodes', async () => {
    const { services, transport } = createContext()

    // 1. Ordinary single-UP video-1 (staff: []) -> 0 DOM
    const vid1 = ref('video-1')
    const page1 = useVideoDetailPage(services, vid1, () => undefined)
    await page1.actions.load()
    const view1 = mountDetailView(page1, services, vid1.value)
    try {
      expect(view1.find('[data-testid="video-staff-strip"]').exists()).toBe(false)
    } finally {
      view1.unmount()
    }

    // 2. Single-entry staff array (length === 1) -> 0 DOM
    transport.setVideoStaff('video-3', [
      { mid: '10001', title: 'UP主', name: '音乐现场', avatarUrl: 'mock-avatar-1', follower: 1000 },
    ])
    const vid3 = ref('video-3')
    const page3 = useVideoDetailPage(services, vid3, () => undefined)
    await page3.actions.load()
    const view3 = mountDetailView(page3, services, vid3.value)
    try {
      expect(view3.find('[data-testid="video-staff-strip"]').exists()).toBe(false)
    } finally {
      view3.unmount()
    }

    // 3. PGC episode -> 0 DOM for staff strip
    const vidPgc = ref('ss24439')
    const pagePgc = useVideoDetailPage(services, vidPgc, () => undefined)
    await pagePgc.actions.load()
    const viewPgc = mountDetailView(pagePgc, services, vidPgc.value)
    try {
      expect(viewPgc.find('[data-testid="video-staff-strip"]').exists()).toBe(false)
    } finally {
      viewPgc.unmount()
    }
  })

  it('renders multi-season PGC switcher (disabled current pill, 0 extra RPC, horizontal scrollLeft guard) and switches via /video/ss<id>', async () => {
    const { pinia, services } = createContext()
    const getVideoSpy = vi.spyOn(services.catalog, 'getVideo')

    const router = createRouter({
      history: createMemoryHistory(),
      routes: [
        { path: '/video/:videoId', component: VideoDetailPage, props: true },
        { path: '/space/:mid', component: { template: '<div />' } },
        { path: '/search', component: { template: '<div />' } },
      ],
    })
    await router.push('/video/ss24439')
    await router.isReady()

    // Simulate desktop viewport so right-rail browse panel renders WatchQueuePanel
    Object.defineProperty(window, 'innerWidth', { value: 1280, configurable: true })

    const wrapper = mount(VideoDetailPage, {
      props: { videoId: 'ss24439' },
      global: {
        plugins: [pinia, router],
        provide: { [SERVICES_KEY as symbol]: services },
      },
    })
    try {
      await flushPromises()
      await nextTick()

      // Only 1 getVideo call for initial load — 0 extra season metadata RPCs!
      expect(getVideoSpy).toHaveBeenCalledTimes(1)

      const switcher = wrapper.get('[data-testid="pgc-season-switcher"]')
      expect(switcher.attributes('data-no-pull-refresh')).toBe('true')

      const pills = switcher.findAll('[data-testid="pgc-season-pill"]')
      expect(pills).toHaveLength(3)
      expect(pills.map((p) => p.text().trim())).toEqual(['第一季', '第二季', '第三季'])
      // No VIP stickers inside switcher
      expect(switcher.text()).not.toContain('会员')

      // Current season (24439): is-current, disabled, aria-current="page"
      expect(pills[0]!.classes()).toContain('is-current')
      expect(pills[0]!.attributes('disabled')).toBeDefined()
      expect(pills[0]!.attributes('aria-current')).toBe('page')
      expect(pills[0]!.attributes('data-season-id')).toBe('24439')

      // Clicking current season is a strict no-op
      await pills[0]!.trigger('click')
      await flushPromises()
      expect(router.currentRoute.value.fullPath).toBe('/video/ss24439')

      // Clicking 第二季 (28199) remembers cover preview and navigates to /video/ss28199
      await pills[1]!.trigger('click')
      await flushPromises()
      expect(router.currentRoute.value.fullPath).toBe('/video/ss28199')
      expect(useMediaStore().previews['ss28199']?.title).toBe('第二季')
    } finally {
      wrapper.unmount()
    }
  })

  it('enforces strict 0 DOM for pgc-season-switcher on single-season PGC and UGC videos, and aligns active pill via rail.scrollLeft', async () => {
    const { services } = createContext()
    const sampleSeason: VideoSeasonModel = {
      seasonId: 23850,
      title: '经典番剧',
      coverId: 'mock-cover-1',
      epCount: 1,
      sections: [
        {
          sectionId: 1,
          title: '正片',
          episodes: [
            {
              epId: 199612,
              aid: 25000001,
              videoId: 'ep199612',
              partId: 'part-1',
              title: '第1话 序章',
              durationMs: 1440_000,
              coverId: 'mock-cover-1',
              badge: null,
              isPgc: true,
            },
          ],
        },
      ],
    }

    // 1. Single-season PGC (seasons length <= 1) -> 0 DOM
    const singlePgc = mount(WatchQueuePanel, {
      props: {
        videoId: 'ep199612',
        parts: [{ partId: 'part-1', label: '第1话', durationLabel: '24:00' }],
        season: sampleSeason,
        activePgcEpId: 199612,
        isPgc: true,
        pgcSeasons: [{ seasonId: 23850, seasonTitle: '第一季', badge: '', coverUrl: 'mock-cover-1' }],
        activePgcSeasonId: 23850,
        alwaysShow: true,
      },
      global: { provide: { [SERVICES_KEY as symbol]: services } },
    })
    try {
      expect(singlePgc.find('[data-testid="pgc-season-switcher"]').exists()).toBe(false)
    } finally {
      singlePgc.unmount()
    }

    // 2. Ordinary UGC video (isPgc === false, even with >1 pgcSeasons passed) -> 0 DOM
    const ugcPanel = mount(WatchQueuePanel, {
      props: {
        videoId: 'video-1',
        parts: [{ partId: 'part-1', label: 'P1', durationLabel: '04:00' }],
        season: sampleSeason,
        isPgc: false,
        pgcSeasons: [
          { seasonId: 24439, seasonTitle: '第一季', badge: '', coverUrl: 'mock-cover-1' },
          { seasonId: 28199, seasonTitle: '第二季', badge: '', coverUrl: 'mock-cover-2' },
        ],
        activePgcSeasonId: 24439,
        alwaysShow: true,
      },
      global: { provide: { [SERVICES_KEY as symbol]: services } },
    })
    try {
      expect(ugcPanel.find('[data-testid="pgc-season-switcher"]').exists()).toBe(false)
    } finally {
      ugcPanel.unmount()
    }

    // 3. Multi-season PGC horizontal scrollLeft auto-alignment (clears right 24px fade mask)
    const manySeasons: PgcSeasonRef[] = [
      { seasonId: 1, seasonTitle: '第一季', badge: '', coverUrl: '' },
      { seasonId: 2, seasonTitle: '第二季', badge: '', coverUrl: '' },
      { seasonId: 3, seasonTitle: '第三季', badge: '', coverUrl: '' },
      { seasonId: 4, seasonTitle: '第四季', badge: '', coverUrl: '' },
    ]
    const multiPgc = mount(WatchQueuePanel, {
      props: {
        videoId: 'ss4',
        parts: [{ partId: 'part-1', label: '第1话', durationLabel: '24:00' }],
        season: sampleSeason,
        activePgcEpId: 199612,
        isPgc: true,
        pgcSeasons: manySeasons,
        activePgcSeasonId: 1,
        alwaysShow: true,
      },
      global: { provide: { [SERVICES_KEY as symbol]: services } },
    })
    try {
      const rail = multiPgc.get('[data-testid="pgc-season-switcher"]').element as HTMLElement
      Object.defineProperty(rail, 'clientWidth', { value: 240, configurable: true })
      Object.defineProperty(rail, 'scrollWidth', { value: 440, configurable: true })
      const pill4 = multiPgc.get('[data-testid="pgc-season-pill"][data-season-id="4"]').element as HTMLElement
      Object.defineProperty(pill4, 'offsetLeft', { value: 330, configurable: true })
      Object.defineProperty(pill4, 'offsetWidth', { value: 84, configurable: true })

      await multiPgc.setProps({ activePgcSeasonId: 4 })
      await nextTick()
      await nextTick()
      // 330 + 84 - (240 - 24) = 198 -> clamped within maxScroll 200
      expect(rail.scrollLeft).toBeGreaterThanOrEqual(198)
      expect(rail.scrollLeft).toBeLessThanOrEqual(200)
    } finally {
      multiPgc.unmount()
    }
  })
})
