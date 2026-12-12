import { computed, ref } from 'vue'
import type { NativeServices } from '@/services/NativeServices'
import { useAuthStore } from '@/stores/auth'
import { useFollowingStore } from '@/stores/following'
import { useMediaStore } from '@/stores/media'
import { AppError } from '@/types/app'
import type { FollowingPageViewModel, FollowingUpView, FollowingVideoView } from '@/pages/following/types'

export function useFollowingPage(services: NativeServices, navigate: (path: string) => void) {
  const authStore = useAuthStore()
  const store = useFollowingStore()
  const mediaStore = useMediaStore()
  const loadMoreError = ref<string | null>(null)

  let feedToken = 0
  let inFlightAppend = false

  function isAuthenticated(): boolean {
    return authStore.status === 'authenticated' && !store.authRequired
  }

  async function loadPortal() {
    if (authStore.status !== 'authenticated') return
    try {
      const ups = await services.following.portal()
      store.setUps(ups)
    } catch (error) {
      const appError = error instanceof AppError ? error : null
      if (appError?.code === 'AUTH_REQUIRED') {
        store.failFeed('登录后查看关注 UP 主的最新投稿', true)
      }
    }
  }

  async function requestFeed(options: { append?: boolean; refresh?: boolean; hostMid?: string | null } = {}) {
    if (authStore.status !== 'authenticated') {
      store.reset()
      return
    }
    const append = Boolean(options.append)
    const refresh = Boolean(options.refresh)
    if (append && (inFlightAppend || !store.hasMore || store.status === 'loading')) return

    const hostMid = options.hostMid !== undefined ? options.hostMid : store.selectedMid
    const token = ++feedToken
    if (append) {
      inFlightAppend = true
      loadMoreError.value = null
    } else {
      loadMoreError.value = null
    }

    store.beginFeed({ append, refresh })

    try {
      const page = await services.following.feed({
        offset: append ? store.offset : '',
        ...(hostMid ? { hostMid } : {}),
      })
      if (token !== feedToken) return
      store.completeFeed(page, append)
    } catch (error) {
      if (token !== feedToken) return
      const appError = error instanceof AppError ? error : new AppError('UNEXPECTED_ERROR', true)
      if (appError.code === 'AUTH_REQUIRED') {
        store.failFeed('登录后查看关注 UP 主的最新投稿', true)
        return
      }
      const message = '动态加载失败，请重试'
      if (append && store.items.length > 0) {
        store.loadingMore = false
        loadMoreError.value = message
      } else {
        store.failFeed(message, false)
      }
    } finally {
      if (append) inFlightAppend = false
    }
  }

  const actions = {
    async ensureLoaded() {
      if (authStore.status !== 'authenticated') {
        store.reset()
        return
      }
      if (store.status === 'ready' && store.items.length > 0) {
        if (!store.portalLoaded) void loadPortal()
        return
      }
      await Promise.all([loadPortal(), requestFeed()])
    },
    async refresh() {
      if (authStore.status !== 'authenticated') {
        store.reset()
        return
      }
      await Promise.all([loadPortal(), requestFeed({ refresh: true })])
    },
    async selectUp(mid: string | null) {
      const nextMid = mid && store.selectedMid === mid ? null : mid
      store.selectMid(nextMid)
      await requestFeed({ hostMid: nextMid })
    },
    async loadMore() {
      await requestFeed({ append: true })
    },
    async retry() {
      await Promise.all([
        store.portalLoaded ? Promise.resolve() : loadPortal(),
        requestFeed({ refresh: store.items.length > 0 }),
      ])
    },
    openVideo(videoId: string) {
      const found = store.items.find((item) => item.videoId === videoId)
      if (found) {
        mediaStore.remember({
          mediaKey: found.videoId,
          title: found.title,
          authorName: found.authorName,
          coverUrl: found.coverId,
        })
      }
      navigate(`/video/${encodeURIComponent(videoId)}`)
    },
    goLogin() {
      navigate('/login')
    },
  }

  const vm = computed<FollowingPageViewModel>(() => {
    const ups: FollowingUpView[] = store.ups.map((up) => ({
      mid: up.mid,
      name: up.name,
      avatarUrl: up.avatarId,
      initial: (up.name.trim()[0] ?? 'U').toUpperCase(),
      hasUpdate: up.hasUpdate,
    }))
    const videos: FollowingVideoView[] = store.items.map((video) => ({
      dynamicId: video.dynamicId,
      videoId: video.videoId,
      title: video.title,
      authorName: video.authorName,
      authorId: video.authorId ?? undefined,
      coverUrl: video.coverId,
      durationLabel: formatDuration(video.durationMs),
      playCountLabel: formatCount(video.plays),
      pubTimeLabel: video.pubTimeLabel,
    }))
    return {
      loggedIn: isAuthenticated(),
      ups,
      selectedMid: store.selectedMid,
      selectedUpName: store.selectedUp?.name ?? '',
      status: store.status,
      videos,
      hasMore: store.hasMore,
      refreshing: store.refreshing,
      loadingMore: store.loadingMore,
      errorMessage: store.error,
      loadMoreError: loadMoreError.value,
    }
  })

  return { vm, actions }
}

function formatDuration(value: number): string {
  const totalSeconds = Math.max(0, Math.floor(value / 1_000))
  const hours = Math.floor(totalSeconds / 3_600)
  const minutes = Math.floor((totalSeconds % 3_600) / 60)
  const seconds = totalSeconds % 60
  if (hours > 0) {
    return `${hours}:${String(minutes).padStart(2, '0')}:${String(seconds).padStart(2, '0')}`
  }
  return `${String(minutes).padStart(2, '0')}:${String(seconds).padStart(2, '0')}`
}

function formatCount(value: number): string {
  if (!Number.isFinite(value) || value < 0) return '0'
  if (value >= 100_000_000) return `${(value / 100_000_000).toFixed(1)}亿`
  if (value >= 10_000) return `${(value / 10_000).toFixed(1)}万`
  return String(Math.floor(value))
}
