import { flushPromises, mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { nextTick, ref } from 'vue'
import { mockWebPipeline } from '@test/mockWebPipeline'
import { MockNativeTransport } from '@test/MockNativeTransport'
import VideoAiSummaryPanel from '@/pages/video-detail/components/VideoAiSummaryPanel.vue'
import VideoDetailView from '@/pages/video-detail/components/VideoDetailView.vue'
import { useVideoDetailPage } from '@/pages/video-detail/hooks/useVideoDetailPage'
import { SERVICES_KEY } from '@/services/context'
import { NativeServices } from '@/services/NativeServices'
import { useAuthStore } from '@/stores/auth'
import { useHistoryStore } from '@/stores/history'
import { usePlayerStore } from '@/stores/player'
import { useSettingsStore } from '@/stores/settings'
import type { VideoAiSummary, VideoDetailModel } from '@/types/app'

function createContext(options?: { authenticated?: boolean }) {
  const pinia = createPinia()
  setActivePinia(pinia)
  const transport = new MockNativeTransport({ jobTickMs: 1 })
  const services = new NativeServices(transport, mockWebPipeline)
  const authStore = useAuthStore(pinia)
  const settingsStore = useSettingsStore(pinia)
  const historyStore = useHistoryStore(pinia)
  const playerStore = usePlayerStore(pinia)

  if (options?.authenticated !== false) {
    authStore.replace('authenticated', {
      userId: 'user-1',
      displayName: '喵春',
      avatarId: 'mock-avatar-1',
    })
  } else {
    authStore.replace('anonymous', null)
  }

  historyStore.setWatchHistory([])
  settingsStore.patch({
    showComments: false,
    showRelated: false,
    showSubtitles: false,
  })

  return { pinia, transport, services, authStore, settingsStore, historyStore, playerStore }
}

function buildUgcDetail(overrides: Partial<VideoDetailModel> = {}): VideoDetailModel {
  return {
    videoId: overrides.videoId ?? 'BV1AI0000001',
    bvid: overrides.bvid ?? 'BV1AI0000001',
    aid: overrides.aid ?? 880_001,
    title: overrides.title ?? '不插电编曲与混音详解',
    authorId: overrides.authorId ?? '10001',
    authorName: overrides.authorName ?? '音乐现场',
    authorAvatar: overrides.authorAvatar ?? 'mock-avatar-1',
    coverId: overrides.coverId ?? 'mock-cover-1',
    durationMs: overrides.durationMs ?? 360_000,
    plays: overrides.plays ?? 120_000,
    danmakuCount: overrides.danmakuCount ?? 640,
    pubdate: overrides.pubdate ?? 1_710_000_000,
    tone: overrides.tone ?? 'blue',
    description: overrides.description ?? '完整编曲讲解',
    parts: overrides.parts ?? [
      { partId: '200101', label: 'P1 前奏编配', durationMs: 180_000 },
      { partId: '200102', label: 'P2 副歌混音', durationMs: 180_000 },
    ],
    stats: overrides.stats ?? null,
    relation: overrides.relation ?? null,
    season: overrides.season ?? null,
    pgc: overrides.pgc ?? null,
  }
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
    attachTo: document.body,
  })
}

async function syncView(
  wrapper: ReturnType<typeof mountDetailView>,
  page: ReturnType<typeof useVideoDetailPage>,
  videoId: string,
) {
  await wrapper.setProps({
    videoId,
    status: page.vm.value.status,
    detail: page.vm.value.detail,
    activePartId: page.vm.value.activePartId,
    aiSummary: page.vm.value.aiSummary,
  })
  await nextTick()
}

describe('Sprint 23 Pillar 2 — Official AI Video Summary Lazy Accordion', () => {
  afterEach(() => {
    vi.restoreAllMocks()
    document.body.innerHTML = ''
  })

  it('enforces strict 0 DOM and 0 RPC for unauthenticated guests and PGC episodes', async () => {
    // 1. Guest viewing UGC video -> strictly 0 DOM & 0 RPC
    const guestCtx = createContext({ authenticated: false })
    const guestSummarySpy = vi.spyOn(guestCtx.services.catalog, 'aiSummary')
    const guestVid = ref('video-1')
    const guestPage = useVideoDetailPage(guestCtx.services, guestVid, () => undefined)
    await guestPage.actions.load()
    expect(guestPage.vm.value.aiSummary.visible).toBe(false)

    // Imperative toggle must also remain a 0-RPC no-op
    guestPage.actions.toggleAiSummary(true)
    await flushPromises()
    expect(guestSummarySpy).not.toHaveBeenCalled()

    const guestView = mountDetailView(guestPage, guestCtx.services, guestVid.value)
    try {
      expect(guestView.find('[data-testid="ai-summary-accordion"]').exists()).toBe(false)
    } finally {
      guestView.unmount()
    }

    // 2. Authenticated user viewing PGC episode -> strictly 0 DOM & 0 RPC
    const pgcCtx = createContext({ authenticated: true })
    const pgcSummarySpy = vi.spyOn(pgcCtx.services.catalog, 'aiSummary')
    const pgcVid = ref('ep199612')
    const pgcPage = useVideoDetailPage(pgcCtx.services, pgcVid, () => undefined)
    await pgcPage.actions.load()
    expect(pgcPage.vm.value.detail?.pgc).toBeTruthy()
    expect(pgcPage.vm.value.aiSummary.visible).toBe(false)

    pgcPage.actions.toggleAiSummary(true)
    await flushPromises()
    expect(pgcSummarySpy).not.toHaveBeenCalled()

    const pgcView = mountDetailView(pgcPage, pgcCtx.services, pgcVid.value)
    try {
      expect(pgcView.find('[data-testid="ai-summary-accordion"]').exists()).toBe(false)
    } finally {
      pgcView.unmount()
    }
  })

  it('lazy-loads only on expand (0 RPC while collapsed), renders available summary + outline, and seeks to ts * 1000', async () => {
    const ctx = createContext({ authenticated: true })
    const summarySpy = vi.spyOn(ctx.services.catalog, 'aiSummary')
    const seekSpy = vi.spyOn(ctx.services.player, 'seek').mockResolvedValue(undefined as never)
    const vid = ref('video-1')
    const page = useVideoDetailPage(ctx.services, vid, () => undefined)

    await page.actions.load()
    expect(page.vm.value.aiSummary.visible).toBe(true)
    expect(page.vm.value.aiSummary.open).toBe(false)
    expect(page.vm.value.aiSummary.status).toBe('idle')
    // Collapsed by default -> strictly 0 RPC!
    expect(summarySpy).not.toHaveBeenCalled()

    const wrapper = mountDetailView(page, ctx.services, vid.value)
    try {
      expect(wrapper.find('[data-testid="ai-summary-accordion"]').exists()).toBe(true)
      expect(wrapper.find('[data-testid="ai-summary-content"]').exists()).toBe(false)

      // Expand -> triggers single lazy RPC
      page.actions.toggleAiSummary(true)
      await syncView(wrapper, page, vid.value)
      await flushPromises()
      await syncView(wrapper, page, vid.value)

      expect(summarySpy).toHaveBeenCalledTimes(1)
      expect(summarySpy).toHaveBeenCalledWith({
        bvid: 'BV1MOCK001',
        videoId: 'video-1',
        partId: 'video-1-part-1',
        upMid: '10001',
      })
      expect(page.vm.value.aiSummary.status).toBe('available')
      expect(wrapper.get('[data-testid="ai-summary-content"]').text()).toContain('不插电现场编曲')

      const tsButtons = wrapper.findAll('[data-testid="ai-summary-ts-btn"]')
      expect(tsButtons.length).toBeGreaterThanOrEqual(4)
      expect(tsButtons.map((b) => b.text().trim())).toContain('01:04')

      // Attach active playback session first, then click 01:04 (64s) -> emits seek(64000) -> direct services.player.seek(64000)
      await page.actions.play('video-1-part-1')
      const targetBtn = tsButtons.find((b) => b.text().trim() === '01:04')!
      await targetBtn.trigger('click')
      expect(wrapper.emitted('seek')).toEqual([[64_000]])
      await page.actions.seekTo(64_000)
      expect(seekSpy).toHaveBeenCalledWith(64_000)

      // Collapse & re-expand on same video+part -> reuses loaded state with 0 extra RPC
      page.actions.toggleAiSummary(false)
      await syncView(wrapper, page, vid.value)
      page.actions.toggleAiSummary(true)
      await flushPromises()
      expect(summarySpy).toHaveBeenCalledTimes(1)

      // Logging out immediately hides accordion (0 DOM) and resets state
      ctx.authStore.replace('anonymous', null)
      await nextTick()
      await syncView(wrapper, page, vid.value)
      expect(page.vm.value.aiSummary.visible).toBe(false)
      expect(wrapper.find('[data-testid="ai-summary-accordion"]').exists()).toBe(false)
    } finally {
      wrapper.unmount()
    }
  })

  it('renders calm empty/unsupported copy, humanizes errors without raw API leak, recovers on retry, and formats >= 1h timestamps', async () => {
    const ctx = createContext({ authenticated: true })
    const summarySpy = vi.spyOn(ctx.services.catalog, 'aiSummary')
    const vid = ref('video-1')
    const page = useVideoDetailPage(ctx.services, vid, () => undefined)
    await page.actions.load()

    // 1. Empty state
    summarySpy.mockResolvedValueOnce({ status: 'empty', summary: '', outline: [] })
    page.actions.toggleAiSummary(true)
    await flushPromises()
    const wrapper = mountDetailView(page, ctx.services, vid.value)
    try {
      expect(wrapper.get('[data-testid="ai-summary-empty"]').text()).toBe('该视频暂未生成 AI 总结')
      expect(wrapper.find('[data-testid="ai-summary-retry-btn"]').exists()).toBe(false)
      expect(wrapper.find('[data-testid="ai-summary-error"]').exists()).toBe(false)

      // 2. Unsupported state
      summarySpy.mockResolvedValueOnce({ status: 'unsupported', summary: '', outline: [] })
      page.actions.retryAiSummary()
      await flushPromises()
      await syncView(wrapper, page, vid.value)
      expect(wrapper.get('[data-testid="ai-summary-empty"]').text()).toBe('当前视频暂不支持 AI 总结')
      expect(wrapper.find('[data-testid="ai-summary-retry-btn"]').exists()).toBe(false)

      // 3. Error state: humanized Chinese error (0 raw API code leak) + retry recovery
      summarySpy.mockRejectedValueOnce(new Error('Bilibili returned API code -352: risk control'))
      page.actions.retryAiSummary()
      await flushPromises()
      await syncView(wrapper, page, vid.value)

      const errEl = wrapper.get('[data-testid="ai-summary-error"]')
      expect(errEl.text()).not.toContain('Bilibili returned API code')
      expect(errEl.text()).not.toContain('-352')

      summarySpy.mockResolvedValueOnce({
        status: 'available',
        summary: '重试恢复后的核心摘要',
        outline: [
          {
            title: '长视频一小时后分段',
            timestamp: 3_860,
            partOutline: [{ timestamp: 3_860, content: '1小时4分20秒关键演示' }],
          },
        ],
      })
      await wrapper.get('[data-testid="ai-summary-retry-btn"]').trigger('click')
      expect(wrapper.emitted('retryAiSummary')).toHaveLength(1)
      page.actions.retryAiSummary()
      await flushPromises()
      await syncView(wrapper, page, vid.value)

      expect(wrapper.get('[data-testid="ai-summary-content"]').text()).toContain('重试恢复后的核心摘要')
      expect(wrapper.findAll('[data-testid="ai-summary-ts-btn"]')[0]!.text().trim()).toBe('1:04:20')
    } finally {
      wrapper.unmount()
    }
  })

  it('auto-collapses, resets, and discards stale in-flight responses when switching multi-P parts or switching videos', async () => {
    const ctx = createContext({ authenticated: true })
    const multiPart = buildUgcDetail()
    vi.spyOn(ctx.services.catalog, 'getVideo').mockImplementation(async (requestedId) =>
      requestedId === multiPart.videoId
        ? multiPart
        : buildUgcDetail({
            videoId: requestedId,
            bvid: requestedId,
            title: '另一个视频',
            parts: [{ partId: '300101', label: 'P1', durationMs: 120_000 }],
          }),
    )

    let resolveP1: ((value: VideoAiSummary) => void) | null = null
    const summarySpy = vi.spyOn(ctx.services.catalog, 'aiSummary')
      .mockImplementationOnce(
        () =>
          new Promise((resolve) => {
            resolveP1 = resolve
          }),
      )
      .mockResolvedValueOnce({
        status: 'available',
        summary: 'P2 副歌混音专属总结',
        outline: [],
      })

    const vid = ref(multiPart.videoId)
    const page = useVideoDetailPage(ctx.services, vid, () => undefined)
    await page.actions.load()

    // Expand P1 -> sends numeric cid=200101
    page.actions.toggleAiSummary(true)
    await nextTick()
    expect(page.vm.value.aiSummary.open).toBe(true)
    expect(page.vm.value.aiSummary.status).toBe('loading')
    expect(summarySpy).toHaveBeenLastCalledWith({
      bvid: 'BV1AI0000001',
      videoId: 'BV1AI0000001',
      cid: 200101,
      partId: '200101',
      upMid: '10001',
    })

    // Switch to P2 while P1 request is still in-flight -> auto-collapses & resets!
    vi.spyOn(ctx.services.playback, 'create').mockResolvedValueOnce({
      sessionId: 'sess-p2',
      videoId: multiPart.videoId,
      partId: '200102',
      title: multiPart.title,
      authorName: multiPart.authorName,
      durationMs: 180_000,
      positionMs: 0,
      playing: true,
      quality: 80,
      rate: 1,
    })
    await page.actions.play('200102')
    await nextTick()
    expect(page.vm.value.aiSummary.open).toBe(false)
    expect(page.vm.value.aiSummary.status).toBe('idle')

    // Late P1 response MUST be discarded cleanly (zero bleed into P2!)
    resolveP1!({
      status: 'available',
      summary: '过期的 P1 总结绝不能污染 P2',
      outline: [],
    })
    await flushPromises()
    expect(page.vm.value.aiSummary.status).toBe('idle')
    expect(page.vm.value.aiSummary.data).toBeNull()

    // Expand on P2 -> requests fresh summary for cid=200102
    page.actions.toggleAiSummary(true)
    await flushPromises()
    expect(summarySpy).toHaveBeenLastCalledWith({
      bvid: 'BV1AI0000001',
      videoId: 'BV1AI0000001',
      cid: 200102,
      partId: '200102',
      upMid: '10001',
    })
    expect(page.vm.value.aiSummary.status).toBe('available')
    expect(page.vm.value.aiSummary.data?.summary).toBe('P2 副歌混音专属总结')

    // Switch to a different video -> auto-collapses and resets cleanly
    vid.value = 'BV1AI0000002'
    await page.actions.load()
    expect(page.vm.value.aiSummary.open).toBe(false)
    expect(page.vm.value.aiSummary.status).toBe('idle')
    expect(page.vm.value.aiSummary.data).toBeNull()
  })

  it('renders VideoAiSummaryPanel loading skeleton when open and loading', () => {
    const wrapper = mount(VideoAiSummaryPanel, {
      props: {
        open: true,
        status: 'loading',
        data: null,
        errorMessage: null,
      },
    })
    try {
      expect(wrapper.find('[data-testid="ai-summary-loading"]').exists()).toBe(true)
      expect(wrapper.find('[data-testid="ai-summary-content"]').exists()).toBe(false)
    } finally {
      wrapper.unmount()
    }
  })

  it('S23-UX1-01: recovers via play(partId, targetMs) when initial stream failed or session belongs to another video, and seeks directly when cleanly attached', async () => {
    const ctx = createContext({ authenticated: true })
    const vid = ref('video-1')
    const page = useVideoDetailPage(ctx.services, vid, () => undefined)
    await page.actions.load()

    const seekSpy = vi.spyOn(ctx.services.player, 'seek').mockResolvedValue(undefined as never)
    const createSpy = vi.spyOn(ctx.services.playback, 'create')

    // 1. Initial stream load failure -> playError is true, session unattached
    createSpy.mockRejectedValueOnce(new Error('STREAM_INIT_FAILED'))
    await page.actions.play('video-1-part-1')
    expect(page.vm.value.playError).toBe(true)
    createSpy.mockClear()

    // Clicking AI summary timestamp recovers via play(partId, 64_000) instead of silent no-op!
    await page.actions.seekTo(64_000)
    expect(createSpy).toHaveBeenCalledTimes(1)
    expect(createSpy).toHaveBeenCalledWith({ videoId: 'video-1', partId: 'video-1-part-1' }, expect.anything())
    expect(page.vm.value.playError).toBe(false)
    expect(ctx.playerStore.session?.videoId).toBe('video-1')
    expect(ctx.playerStore.session?.positionMs).toBe(64_000)
    expect(seekSpy).not.toHaveBeenCalled()

    // 2. Cleanly attached (playing & paused): calls services.player.seek directly with 0 extra playback.create calls!
    createSpy.mockClear()
    await page.actions.seekTo(90_000)
    expect(seekSpy).toHaveBeenCalledWith(90_000)
    expect(createSpy).not.toHaveBeenCalled()

    // Paused attached state still seeks directly without reopening/auto-playing
    ctx.playerStore.replace({ ...ctx.playerStore.session!, playing: false })
    seekSpy.mockClear()
    await page.actions.seekTo(105_000)
    expect(seekSpy).toHaveBeenCalledWith(105_000)
    expect(createSpy).not.toHaveBeenCalled()
    expect(ctx.playerStore.session?.playing).toBe(false)

    // 3. Cross-video session (session belongs to another video): reopens current video at targetMs
    ctx.playerStore.replace({
      ...ctx.playerStore.session!,
      videoId: 'video-2',
      partId: 'video-2-part-1',
    })
    seekSpy.mockClear()
    await page.actions.seekTo(128_000)
    expect(createSpy).toHaveBeenCalledTimes(1)
    expect(ctx.playerStore.session?.videoId).toBe('video-1')
    expect(ctx.playerStore.session?.positionMs).toBe(128_000)
    expect(seekSpy).not.toHaveBeenCalled()

    // 4. Player playbackError present -> reopens cleanly via play(partId, targetMs)
    ctx.playerStore.playbackError = 'DECODE_ERROR'
    createSpy.mockClear()
    await page.actions.seekTo(42_000)
    expect(createSpy).toHaveBeenCalledTimes(1)
    expect(ctx.playerStore.session?.positionMs).toBe(42_000)

    // 5. If services.player.seek throws on an attached session, falls back cleanly to play(partId, targetMs)
    ctx.playerStore.playbackError = ''
    createSpy.mockClear()
    seekSpy.mockRejectedValueOnce(new Error('NOT_ATTACHED'))
    await page.actions.seekTo(55_000)
    expect(seekSpy).toHaveBeenCalledWith(55_000)
    expect(createSpy).toHaveBeenCalledTimes(1)
    expect(ctx.playerStore.session?.positionMs).toBe(55_000)
  })
})
