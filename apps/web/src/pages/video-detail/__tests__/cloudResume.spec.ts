import { flushPromises, mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { ref } from 'vue'
import { mockWebPipeline } from '@test/mockWebPipeline'
import { MockNativeTransport } from '@test/MockNativeTransport'
import VideoDetailView from '@/pages/video-detail/components/VideoDetailView.vue'
import { useVideoDetailPage } from '@/pages/video-detail/hooks/useVideoDetailPage'
import { SERVICES_KEY } from '@/services/context'
import { NativeServices } from '@/services/NativeServices'
import { useAuthStore } from '@/stores/auth'
import { useHistoryStore } from '@/stores/history'
import { usePlayerStore } from '@/stores/player'
import { useSettingsStore } from '@/stores/settings'
import type { VideoDetailModel } from '@/types/app'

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

  // Mark historyStore loaded with empty local history by default so tests explicitly control local vs cloud state
  historyStore.setWatchHistory([])
  settingsStore.patch({
    resumePlayback: true,
    showResumePrompt: false,
    syncCloudHistory: true,
    showRelated: false,
    showSubtitles: false,
  })

  return { pinia, transport, services, authStore, settingsStore, historyStore, playerStore }
}

function buildMultiPartUgcDetail(videoId = 'BV1MULTI001'): VideoDetailModel {
  return {
    videoId,
    bvid: videoId,
    aid: 880_001,
    title: '三小时音乐制作全流程',
    authorId: '10001',
    authorName: '音乐现场',
    authorAvatar: 'mock-avatar-1',
    coverId: 'mock-cover-1',
    durationMs: 3_600_000,
    plays: 120_000,
    tone: 'slate',
    description: '多 P 长视频教程',
    parts: [
      { partId: '1001', label: 'P1 编曲思路', durationMs: 1_200_000 },
      { partId: '1002', label: 'P2 混音细节', durationMs: 1_200_000 },
      { partId: '1003', label: 'P3 母带输出', durationMs: 1_200_000 },
    ],
  }
}

describe('Sprint 21 Pillar 1: Cross-device Bilibili cloud resume arbitration', () => {
  afterEach(() => {
    vi.useRealTimers()
    vi.restoreAllMocks()
    document.body.innerHTML = ''
  })

  it('prioritizes explicit ?t= and ?p= deep links over CloudResumeHint and cloudProgress with 0 cloud RPCs', async () => {
    const { services, transport, historyStore, playerStore } = createContext()
    transport.setCloudProgress('video-1', { positionMs: 150_000, cid: null, finished: false })
    historyStore.setCloudResumeHint('video-1', { partId: 'video-1-part-1', positionMs: 120_000 })

    const cloudSpy = vi.spyOn(services.catalog, 'cloudProgress')
    const consumed = vi.fn()
    const page = useVideoDetailPage(services, 'video-1', vi.fn(), undefined, {
      preferredPartNumber: 2,
      requestedStartMs: 83_000,
      onDeepLinkConsumed: consumed,
    })

    await page.actions.load()
    await page.actions.autoplay()

    expect(cloudSpy).not.toHaveBeenCalled()
    expect(playerStore.session?.partId).toBe('video-1-part-2')
    expect(playerStore.session?.positionMs).toBe(83_000)
    expect(page.vm.value.resumeToast).toBe('')
    expect(page.vm.value.resumePositionMs).toBeNull()
    expect(consumed).toHaveBeenCalledTimes(1)
  })

  it('does not interrupt or query cloudProgress when seamlessly re-docking an active MiniPlayerBar session', async () => {
    const { services, transport, playerStore } = createContext()
    transport.setCloudProgress('video-1', { positionMs: 150_000, cid: null, finished: false })

    playerStore.replace({
      sessionId: 'live-mini-1',
      videoId: 'video-1',
      partId: 'video-1-part-1',
      title: '晴天 · 现场版',
      authorName: '音乐现场',
      durationMs: 240_000,
      positionMs: 64_000,
      playing: true,
      quality: 80,
    })
    playerStore.attached = true

    const cloudSpy = vi.spyOn(services.catalog, 'cloudProgress')
    const createSpy = vi.spyOn(services.playback, 'create')
    const page = useVideoDetailPage(services, 'video-1', vi.fn())

    await page.actions.load()
    await page.actions.autoplay()

    expect(cloudSpy).not.toHaveBeenCalled()
    expect(createSpy).not.toHaveBeenCalled()
    expect(playerStore.session?.sessionId).toBe('live-mini-1')
    expect(playerStore.session?.positionMs).toBe(64_000)
    expect(page.vm.value.resumeToast).toBe('')
  })

  it('prioritizes CloudResumeHint over local SQLite and skips extra cloudProgress RPC, then clears hint and fades toast', async () => {
    vi.useFakeTimers()
    const { services, transport, historyStore, playerStore } = createContext()
    transport.setCloudProgress('video-1', { positionMs: 60_000, cid: null, finished: false })
    historyStore.setWatchHistory([
      {
        videoId: 'video-1',
        partId: 'video-1-part-1',
        title: '晴天 · 现场版',
        authorName: '音乐现场',
        authorId: '10001',
        coverId: 'mock-cover-1',
        durationMs: 240_000,
        positionMs: 42_000,
        watchedAt: Math.floor(Date.now() / 1000) - 5,
      },
    ])
    historyStore.setCloudResumeHint('video-1', { partId: 'video-1-part-2', positionMs: 112_000 })

    const cloudSpy = vi.spyOn(services.catalog, 'cloudProgress')
    const page = useVideoDetailPage(services, 'video-1', vi.fn())

    await page.actions.load()
    await page.actions.autoplay()

    expect(cloudSpy).not.toHaveBeenCalled()
    expect(playerStore.session?.partId).toBe('video-1-part-2')
    expect(playerStore.session?.positionMs).toBe(112_000)
    expect(historyStore.cloudResumeHints['video-1']).toBeUndefined()
    expect(page.vm.value.resumeToast).toBe('已续播至 P2 01:52')

    vi.advanceTimersByTime(2_800)
    expect(page.vm.value.resumeToast).toBe('')
  })

  it('issues strictly 0 cloudProgress RPCs when unauthenticated or when syncCloudHistory is false', async () => {
    // 1. Anonymous user
    const anonCtx = createContext({ authenticated: false })
    anonCtx.transport.setCloudProgress('video-1', { positionMs: 140_000, cid: null, finished: false })
    const anonCloudSpy = vi.spyOn(anonCtx.services.catalog, 'cloudProgress')
    const anonPage = useVideoDetailPage(anonCtx.services, 'video-1', vi.fn())
    await anonPage.actions.load()
    await anonPage.actions.autoplay()
    expect(anonCloudSpy).not.toHaveBeenCalled()
    expect(anonCtx.playerStore.session?.positionMs).toBe(0)

    // 2. Authenticated user with syncCloudHistory = false
    const syncOffCtx = createContext({ authenticated: true })
    syncOffCtx.settingsStore.patch({ syncCloudHistory: false })
    syncOffCtx.transport.setCloudProgress('video-1', { positionMs: 140_000, cid: null, finished: false })
    const syncOffSpy = vi.spyOn(syncOffCtx.services.catalog, 'cloudProgress')
    const syncOffPage = useVideoDetailPage(syncOffCtx.services, 'video-1', vi.fn())
    await syncOffPage.actions.load()
    await syncOffPage.actions.autoplay()
    expect(syncOffSpy).not.toHaveBeenCalled()
    expect(syncOffCtx.playerStore.session?.positionMs).toBe(0)
  })

  it('silently degrades after 1500ms cloudProgress timeout or RPC error without blocking playback or showing errors', async () => {
    vi.useFakeTimers()
    const { services, playerStore } = createContext()
    vi.spyOn(services.catalog, 'cloudProgress').mockImplementation(
      () => new Promise(() => undefined),
    )

    const page = useVideoDetailPage(services, 'video-1', vi.fn())
    await page.actions.load()

    let settled = false
    const autoplayPromise = page.actions.autoplay().then(() => {
      settled = true
    })
    await Promise.resolve()
    expect(settled).toBe(false)

    await vi.advanceTimersByTimeAsync(1_500)
    await autoplayPromise

    expect(settled).toBe(true)
    expect(playerStore.session?.videoId).toBe('video-1')
    expect(playerStore.session?.positionMs).toBe(0)
    expect(page.vm.value.message).toBe('')
    expect(page.vm.value.playError).toBe(false)
    expect(page.vm.value.resumeToast).toBe('')

    // Also verify rejected cloudProgress degrades silently with zero raw error leak
    vi.useRealTimers()
    const errCtx = createContext()
    vi.spyOn(errCtx.services.catalog, 'cloudProgress').mockRejectedValue(
      new Error('ECONNRESET upstream timeout'),
    )
    const errPage = useVideoDetailPage(errCtx.services, 'video-1', vi.fn())
    await errPage.actions.load()
    await errPage.actions.autoplay()
    expect(errCtx.playerStore.session?.positionMs).toBe(0)
    expect(errPage.vm.value.message).toBe('')
    expect(errPage.vm.value.playError).toBe(false)
  })

  it('switches to matched multi-part cid from cloudProgress and enforces >= 5s, > 10s before end, and !finished thresholds', async () => {
    const { services, playerStore } = createContext()
    const multiDetail = buildMultiPartUgcDetail()
    vi.spyOn(services.catalog, 'getVideo').mockResolvedValue(multiDetail)
    vi.spyOn(services.playback, 'create').mockImplementation(async (input) => ({
      sessionId: `s-${input.partId}`,
      videoId: input.videoId,
      partId: input.partId,
      title: multiDetail.title,
      authorName: multiDetail.authorName,
      durationMs: 1_200_000,
      positionMs: 0,
      playing: true,
      quality: 80,
    }))
    vi.spyOn(services.catalog, 'cloudProgress').mockResolvedValue({
      positionMs: 860_000,
      cid: 1003,
      finished: false,
    })

    const page = useVideoDetailPage(services, multiDetail.videoId, vi.fn())
    await page.actions.load()
    await page.actions.autoplay()

    expect(playerStore.session?.partId).toBe('1003')
    expect(playerStore.session?.positionMs).toBe(860_000)
    expect(page.vm.value.resumeToast).toBe('已续播至 P3 14:20')

    // Threshold rejections: < 5_000ms, within 10_000ms of end, and finished === true
    for (const rejected of [
      { positionMs: 4_999, cid: 1002, finished: false },
      { positionMs: 1_190_000, cid: 1002, finished: false },
      { positionMs: 600_000, cid: 1002, finished: true },
    ]) {
      const ctx = createContext()
      vi.spyOn(ctx.services.catalog, 'getVideo').mockResolvedValue(multiDetail)
      vi.spyOn(ctx.services.playback, 'create').mockImplementation(async (input) => ({
        sessionId: `s-${input.partId}`,
        videoId: input.videoId,
        partId: input.partId,
        title: multiDetail.title,
        authorName: multiDetail.authorName,
        durationMs: 1_200_000,
        positionMs: 0,
        playing: true,
        quality: 80,
      }))
      vi.spyOn(ctx.services.catalog, 'cloudProgress').mockResolvedValue(rejected)
      const p = useVideoDetailPage(ctx.services, multiDetail.videoId, vi.fn())
      await p.actions.load()
      await p.actions.autoplay()
      expect(ctx.playerStore.session?.partId).toBe('1001')
      expect(ctx.playerStore.session?.positionMs).toBe(0)
      expect(p.vm.value.resumeToast).toBe('')
    }
  })

  it('protects fresh local history (< 60s) from stale cloud overwrite while allowing older local history to merge ahead with cloud', async () => {
    const nowSec = Math.floor(Date.now() / 1000)

    // Case A: Local written 10s ago at 42s, cloud still shows 180s -> local wins
    const freshCtx = createContext()
    freshCtx.transport.setCloudProgress('video-1', { positionMs: 180_000, cid: null, finished: false })
    freshCtx.historyStore.setWatchHistory([
      {
        videoId: 'video-1',
        partId: 'video-1-part-1',
        title: '晴天 · 现场版',
        authorName: '音乐现场',
        authorId: '10001',
        coverId: 'mock-cover-1',
        durationMs: 240_000,
        positionMs: 42_000,
        watchedAt: nowSec - 10,
      },
    ])
    const freshPage = useVideoDetailPage(freshCtx.services, 'video-1', vi.fn())
    await freshPage.actions.load()
    await freshPage.actions.autoplay()
    expect(freshCtx.playerStore.session?.positionMs).toBe(42_000)
    expect(freshPage.vm.value.resumeToast).toBe('')

    // Case B: Local written 5 minutes ago at 42s, cloud leads at 180s (> +10s) -> cloud wins
    const staleCtx = createContext()
    staleCtx.transport.setCloudProgress('video-1', { positionMs: 180_000, cid: null, finished: false })
    staleCtx.historyStore.setWatchHistory([
      {
        videoId: 'video-1',
        partId: 'video-1-part-1',
        title: '晴天 · 现场版',
        authorName: '音乐现场',
        authorId: '10001',
        coverId: 'mock-cover-1',
        durationMs: 240_000,
        positionMs: 42_000,
        watchedAt: nowSec - 300,
      },
    ])
    const stalePage = useVideoDetailPage(staleCtx.services, 'video-1', vi.fn())
    await stalePage.actions.load()
    await stalePage.actions.autoplay()
    expect(staleCtx.playerStore.session?.positionMs).toBe(180_000)
    expect(stalePage.vm.value.resumeToast).toBe('已续播至 03:00')
  })

  it('resumes PGC same episode via detail.pgc.lastTimeMs with 0 cloudProgress RPCs and blocks cross-episode bleed', async () => {
    // 1. Same episode: ep216794 has lastEpId === 216794, lastTimeMs === 125_000, lastFinished === false
    const sameCtx = createContext()
    const sameCloudSpy = vi.spyOn(sameCtx.services.catalog, 'cloudProgress')
    const samePage = useVideoDetailPage(sameCtx.services, 'ep216794', vi.fn())
    await samePage.actions.load()
    await samePage.actions.autoplay()

    expect(sameCloudSpy).not.toHaveBeenCalled()
    expect(sameCtx.playerStore.session?.positionMs).toBe(125_000)
    expect(samePage.vm.value.resumeToast).toBe('已续播至 02:05')

    // 2. Cross-episode guard: ep216795 has epId === 216795 but lastEpId === 216794 -> MUST start at 0
    const diffCtx = createContext()
    const diffCloudSpy = vi.spyOn(diffCtx.services.catalog, 'cloudProgress')
    const diffPage = useVideoDetailPage(diffCtx.services, 'ep216795', vi.fn())
    await diffPage.actions.load()
    await diffPage.actions.autoplay()

    expect(diffCloudSpy).not.toHaveBeenCalled()
    expect(diffCtx.playerStore.session?.positionMs).toBe(0)
    expect(diffPage.vm.value.resumeToast).toBe('')

    // 3. Finished PGC episode: ep999001 has lastFinished === true -> starts at 0
    const doneCtx = createContext()
    const donePage = useVideoDetailPage(doneCtx.services, 'ep999001', vi.fn())
    await donePage.actions.load()
    await donePage.actions.autoplay()
    expect(doneCtx.playerStore.session?.positionMs).toBe(0)

    // 4. syncCloudHistory = false suppresses PGC cloud resume cleanly
    const syncOffCtx = createContext()
    syncOffCtx.settingsStore.patch({ syncCloudHistory: false })
    const syncOffPage = useVideoDetailPage(syncOffCtx.services, 'ep216794', vi.fn())
    await syncOffPage.actions.load()
    await syncOffPage.actions.autoplay()
    expect(syncOffCtx.playerStore.session?.positionMs).toBe(0)
  })

  it('shows cloud multi-part .resume-banner when resumePlayback is off and showResumePrompt is on, and switches part on click', async () => {
    const { pinia, services, settingsStore, playerStore } = createContext()
    settingsStore.patch({ resumePlayback: false, showResumePrompt: true })

    const multiDetail = buildMultiPartUgcDetail()
    vi.spyOn(services.catalog, 'getVideo').mockResolvedValue(multiDetail)
    vi.spyOn(services.playback, 'create').mockImplementation(async (input) => ({
      sessionId: `s-${input.partId}`,
      videoId: input.videoId,
      partId: input.partId,
      title: multiDetail.title,
      authorName: multiDetail.authorName,
      durationMs: 1_200_000,
      positionMs: 0,
      playing: true,
      quality: 80,
    }))
    vi.spyOn(services.catalog, 'cloudProgress').mockResolvedValue({
      positionMs: 860_000,
      cid: 1003,
      finished: false,
    })

    const videoIdRef = ref(multiDetail.videoId)
    const page = useVideoDetailPage(services, videoIdRef, vi.fn())
    await page.actions.load()
    await page.actions.autoplay()
    await flushPromises()

    // Autoplay started at P1 00:00 (no auto-jump)
    expect(playerStore.session?.partId).toBe('1001')
    expect(playerStore.session?.positionMs).toBe(0)
    // Banner exposes multi-part cloud resume label
    expect(page.vm.value.resumePositionMs).toBe(860_000)
    expect(page.vm.value.resumeLabel).toBe('P3 14:20')

    // Render VideoDetailView to confirm .resume-banner & .stage-resume-toast DOM rendering
    const view = mount(VideoDetailView, {
      props: {
        videoId: multiDetail.videoId,
        status: 'ready',
        detail: page.vm.value.detail,
        favoriteDialogOpen: false,
        favoriteFolders: [],
        alreadyFavorite: false,
        related: [],
        relatedStatus: 'ready',
        resumePositionMs: page.vm.value.resumePositionMs,
        resumeLabel: page.vm.value.resumeLabel,
        resumeToast: '已续播至 P3 14:20',
        activePartId: page.vm.value.activePartId,
      },
      global: {
        plugins: [pinia],
        provide: { [SERVICES_KEY as symbol]: services },
      },
    })
    expect(view.get('.resume-banner').text()).toContain('上次看到 P3 14:20')
    expect(view.get('[data-testid="cloud-resume-toast"]').text()).toBe('已续播至 P3 14:20')
    view.unmount()

    // Clicking "继续播放" switches to P3 at 860_000ms and hides banner
    await page.actions.resumeFromHistory()
    expect(playerStore.session?.partId).toBe('1003')
    expect(playerStore.session?.positionMs).toBe(860_000)
    expect(page.vm.value.resumePositionMs).toBeNull()
  })
})
