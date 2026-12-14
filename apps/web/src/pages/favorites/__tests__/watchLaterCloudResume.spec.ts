import { createPinia, setActivePinia } from 'pinia'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { mockWebPipeline } from '@test/mockWebPipeline'
import { MockNativeTransport } from '@test/MockNativeTransport'
import { useWatchLaterPage } from '@/pages/favorites/hooks/useWatchLaterPage'
import { useVideoDetailPage } from '@/pages/video-detail/hooks/useVideoDetailPage'
import { NativeServices } from '@/services/NativeServices'
import { useAuthStore } from '@/stores/auth'
import { useHistoryStore } from '@/stores/history'
import { usePlayerStore } from '@/stores/player'
import { useSettingsStore } from '@/stores/settings'
import { useWatchLaterStore } from '@/stores/watchLater'

function createWatchLaterContext() {
  const pinia = createPinia()
  setActivePinia(pinia)
  const transport = new MockNativeTransport({ jobTickMs: 1 })
  const services = new NativeServices(transport, mockWebPipeline)
  const authStore = useAuthStore(pinia)
  const historyStore = useHistoryStore(pinia)
  const playerStore = usePlayerStore(pinia)
  const settingsStore = useSettingsStore(pinia)
  const watchLaterStore = useWatchLaterStore(pinia)

  authStore.replace('authenticated', {
    userId: 'user-1',
    displayName: '喵春',
    avatarId: 'mock-avatar-1',
  })
  historyStore.setWatchHistory([])
  settingsStore.patch({
    resumePlayback: true,
    showResumePrompt: false,
    syncCloudHistory: true,
    showRelated: false,
    showSubtitles: false,
  })

  return { pinia, transport, services, authStore, historyStore, playerStore, settingsStore, watchLaterStore }
}

describe('Sprint 21 Pillar 1: Watch Later CloudResumeHint integration', () => {
  afterEach(() => {
    vi.restoreAllMocks()
  })

  it('injects CloudResumeHint on valid watch-later item with progress >= 5s and resumes directly on VideoDetailPage', async () => {
    const { services, historyStore, playerStore } = createWatchLaterContext()
    const visited: string[] = []
    const watchLater = useWatchLaterPage(services, (path) => visited.push(path))

    await watchLater.actions.load()
    // Fixture index 1 is video-2 with progressMs: 85_000, watched: false
    watchLater.actions.openVideo('video-2')

    expect(visited).toEqual(['/video/video-2'])
    expect(historyStore.cloudResumeHints['video-2']).toEqual({
      partId: 'video-2-part-1',
      positionMs: 85_000,
    })

    // End-to-end: opening video-2 immediately resumes at 85_000ms with 0 extra cloudProgress RPCs
    const cloudSpy = vi.spyOn(services.catalog, 'cloudProgress')
    const detailPage = useVideoDetailPage(services, 'video-2', vi.fn())
    await detailPage.actions.load()
    await detailPage.actions.autoplay()

    expect(cloudSpy).not.toHaveBeenCalled()
    expect(playerStore.session?.videoId).toBe('video-2')
    expect(playerStore.session?.positionMs).toBe(85_000)
    expect(detailPage.vm.value.resumeToast).toBe('已续播至 01:25')
    expect(historyStore.cloudResumeHints['video-2']).toBeUndefined()
  })

  it('skips CloudResumeHint for 0ms, < 5s, near-end (<= 10s left), watched, and invalid items', async () => {
    const { services, historyStore, watchLaterStore } = createWatchLaterContext()
    const visited: string[] = []
    const watchLater = useWatchLaterPage(services, (path) => visited.push(path))

    watchLaterStore.setItems(
      [
        {
          videoId: 'wl-zero',
          bvid: 'BV1ZERO001',
          aid: 1,
          title: '未观看视频',
          authorName: 'UP',
          coverId: 'mock-cover-1',
          durationMs: 240_000,
          plays: 100,
          tone: 'slate',
          partId: 'p1',
          progressMs: 0,
          progressPercent: 0,
          watched: false,
          addAt: 1_710_000_000,
          invalid: false,
        },
        {
          videoId: 'wl-short',
          bvid: 'BV1SHORT01',
          aid: 2,
          title: '刚开始观看',
          authorName: 'UP',
          coverId: 'mock-cover-1',
          durationMs: 240_000,
          plays: 100,
          tone: 'slate',
          partId: 'p1',
          progressMs: 4_999,
          progressPercent: 2,
          watched: false,
          addAt: 1_710_000_000,
          invalid: false,
        },
        {
          videoId: 'wl-nearend',
          bvid: 'BV1END0001',
          aid: 3,
          title: '接近片尾',
          authorName: 'UP',
          coverId: 'mock-cover-1',
          durationMs: 240_000,
          plays: 100,
          tone: 'slate',
          partId: 'p1',
          progressMs: 230_000,
          progressPercent: 96,
          watched: false,
          addAt: 1_710_000_000,
          invalid: false,
        },
        {
          videoId: 'wl-watched',
          bvid: 'BV1DONE001',
          aid: 4,
          title: '已看完视频',
          authorName: 'UP',
          coverId: 'mock-cover-1',
          durationMs: 240_000,
          plays: 100,
          tone: 'slate',
          partId: 'p1',
          progressMs: 120_000,
          progressPercent: 100,
          watched: true,
          addAt: 1_710_000_000,
          invalid: false,
        },
        {
          videoId: 'wl-invalid',
          bvid: '',
          aid: 5,
          title: '已失效视频',
          authorName: 'UP',
          coverId: '',
          durationMs: 0,
          plays: 0,
          tone: 'gray',
          partId: null,
          progressMs: 60_000,
          progressPercent: 50,
          watched: false,
          addAt: 1_710_000_000,
          invalid: true,
        },
      ],
      5,
    )

    watchLater.actions.openVideo('wl-zero')
    watchLater.actions.openVideo('wl-short')
    watchLater.actions.openVideo('wl-nearend')
    watchLater.actions.openVideo('wl-watched')
    watchLater.actions.openVideo('wl-invalid')

    expect(historyStore.cloudResumeHints).toEqual({})
    expect(visited).toEqual(['/video/wl-zero', '/video/wl-short', '/video/wl-nearend', '/video/wl-watched'])
  })
})
