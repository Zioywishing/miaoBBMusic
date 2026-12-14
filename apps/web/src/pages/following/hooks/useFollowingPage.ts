import { computed, getCurrentInstance, provide, ref } from 'vue'
import type { DynamicVideoOpenPayload } from '@/components/dynamic/DynamicFeedCard.vue'
import {
  DYNAMIC_COMMENT_COUNT_ADJUST_KEY,
  type DynamicCommentCountDeltaPayload,
} from '@/components/dynamic/DynamicFeedList.vue'
import type { FollowingLiveUserView, FollowingPageViewModel, FollowingUpView, FollowingVideoView } from '@/pages/following/types'
import type { NativeServices } from '@/services/NativeServices'
import { useAuthStore } from '@/stores/auth'
import { useBlocklistStore } from '@/stores/blocklist'
import { useFollowingStore } from '@/stores/following'
import { useMediaStore } from '@/stores/media'
import { AppError } from '@/types/app'
import type { DynamicFeedItem, DynamicFeedType } from '@/types/dynamic'

export function useFollowingPage(
  services: NativeServices,
  navigate: (to: string | { path: string; query?: Record<string, string> }) => void,
) {
  const authStore = useAuthStore()
  const blocklistStore = useBlocklistStore()
  const store = useFollowingStore()
  const mediaStore = useMediaStore()
  const feedType = ref<DynamicFeedType>('all')
  const dynamics = ref<DynamicFeedItem[]>([])
  const likingIds = ref<Set<string>>(new Set())
  const likeFeedback = ref('')
  const loadMoreError = ref<string | null>(null)

  let feedToken = 0
  let inFlightAppend = false

  function isAuthenticated(): boolean {
    return authStore.status === 'authenticated' && !store.authRequired
  }

  let portalToken = 0

  async function loadPortal() {
    if (authStore.status !== 'authenticated') {
      store.setLiveUsers([])
      return
    }
    const token = ++portalToken
    try {
      if (typeof services.following.portalWithLive === 'function') {
        const result = await services.following.portalWithLive()
        if (token !== portalToken || authStore.status !== 'authenticated') return
        store.setPortal(result.ups, result.liveUsers)
      } else {
        const ups = await services.following.portal()
        if (token !== portalToken || authStore.status !== 'authenticated') return
        store.setPortal(ups, [])
      }
    } catch (error) {
      if (token !== portalToken) return
      const appError = error instanceof AppError ? error : null
      if (appError?.code === 'AUTH_REQUIRED') {
        store.setLiveUsers([])
        store.failFeed('登录后查看关注 UP 主的最新投稿', true)
      }
    }
  }

  async function requestFeed(options: {
    append?: boolean
    refresh?: boolean
    hostMid?: string | null
    feedType?: DynamicFeedType
  } = {}) {
    if (authStore.status !== 'authenticated') {
      store.reset()
      dynamics.value = []
      return
    }
    const append = Boolean(options.append)
    const refresh = Boolean(options.refresh)
    const activeType = options.feedType ?? feedType.value
    if (append && (inFlightAppend || !store.hasMore || store.status === 'loading')) return

    const hostMid = options.hostMid !== undefined ? options.hostMid : store.selectedMid
    const token = ++feedToken
    if (append) {
      inFlightAppend = true
      loadMoreError.value = null
    } else {
      loadMoreError.value = null
      if (!refresh) {
        dynamics.value = []
      }
    }

    const hasExisting = activeType === 'video' ? store.items.length > 0 : dynamics.value.length > 0
    store.beginFeed({ append, refresh: refresh && hasExisting })
    if (refresh && hasExisting && activeType !== 'video') {
      store.refreshing = true
    }

    try {
      const page = await services.following.feed({
        offset: append ? store.offset : '',
        feedType: activeType,
        ...(hostMid ? { hostMid } : {}),
      })
      if (token !== feedToken) return
      const incomingDynamics = page.dynamics ?? []
      if (append) {
        const seen = new Set(dynamics.value.map((item) => item.id))
        dynamics.value = [...dynamics.value, ...incomingDynamics.filter((item) => !seen.has(item.id))]
      } else {
        dynamics.value = [...incomingDynamics]
      }
      store.completeFeed(page, append)
    } catch (error) {
      if (token !== feedToken) return
      const appError = error instanceof AppError ? error : new AppError('UNEXPECTED_ERROR', true)
      if (appError.code === 'AUTH_REQUIRED') {
        dynamics.value = []
        store.failFeed('登录后查看关注 UP 主的最新投稿', true)
        return
      }
      const message = '动态加载失败，请重试'
      const loadedCount = activeType === 'video' ? store.items.length : dynamics.value.length
      if (append && loadedCount > 0) {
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
        dynamics.value = []
        return
      }
      const hasData = feedType.value === 'video' ? store.items.length > 0 : dynamics.value.length > 0
      if (store.status === 'ready' && hasData) {
        if (!store.portalLoaded) void loadPortal()
        return
      }
      await Promise.all([loadPortal(), requestFeed()])
    },
    async refresh() {
      if (authStore.status !== 'authenticated') {
        store.reset()
        dynamics.value = []
        return
      }
      await Promise.all([loadPortal(), requestFeed({ refresh: true })])
    },
    async selectUp(mid: string | null) {
      const nextMid = mid && store.selectedMid === mid ? null : mid
      store.selectMid(nextMid)
      await requestFeed({ hostMid: nextMid })
    },
    async selectFeedType(nextType: DynamicFeedType) {
      if (feedType.value === nextType) return
      feedType.value = nextType
      likeFeedback.value = ''
      await requestFeed({ feedType: nextType })
    },
    async loadMore() {
      await requestFeed({ append: true })
    },
    async retry() {
      const hasData = feedType.value === 'video' ? store.items.length > 0 : dynamics.value.length > 0
      await Promise.all([
        store.portalLoaded ? Promise.resolve() : loadPortal(),
        requestFeed({ refresh: hasData }),
      ])
    },
    async toggleLike(item: DynamicFeedItem) {
      if (likingIds.value.has(item.id) || typeof services.dynamic?.like !== 'function') return
      const prevLiked = item.liked
      const prevCount = item.likeCount
      const nextLiked = !prevLiked
      const nextCount = Math.max(0, prevCount + (nextLiked ? 1 : -1))

      const pending = new Set(likingIds.value)
      pending.add(item.id)
      likingIds.value = pending
      likeFeedback.value = ''

      dynamics.value = dynamics.value.map((entry) =>
        entry.id === item.id ? { ...entry, liked: nextLiked, likeCount: nextCount } : entry,
      )

      try {
        const res = await services.dynamic.like(item.id, nextLiked)
        dynamics.value = dynamics.value.map((entry) =>
          entry.id === item.id ? { ...entry, liked: res.liked } : entry,
        )
      } catch (error) {
        dynamics.value = dynamics.value.map((entry) =>
          entry.id === item.id ? { ...entry, liked: prevLiked, likeCount: prevCount } : entry,
        )
        const appError = error instanceof AppError ? error : new AppError('UNEXPECTED_ERROR', true)
        likeFeedback.value = appError.code === 'AUTH_REQUIRED' ? '请先登录后再点赞' : '点赞失败，请重试'
      } finally {
        const done = new Set(likingIds.value)
        done.delete(item.id)
        likingIds.value = done
      }
    },
    openVideo(videoId: string) {
      const foundVideo = store.items.find((item) => item.videoId === videoId)
      if (foundVideo) {
        mediaStore.remember({
          mediaKey: foundVideo.videoId,
          title: foundVideo.title,
          authorName: foundVideo.authorName,
          coverUrl: foundVideo.coverId,
        })
      } else {
        const foundDyn = dynamics.value.find(
          (item) => item.video?.videoId === videoId || item.orig?.video?.videoId === videoId,
        )
        const v = foundDyn?.video?.videoId === videoId ? foundDyn.video : foundDyn?.orig?.video
        if (v) {
          mediaStore.remember({
            mediaKey: v.videoId,
            title: v.title,
            authorName: v.authorName,
            coverUrl: v.coverId,
          })
        }
      }
      navigate(`/video/${encodeURIComponent(videoId)}`)
    },
    openDynamicVideo(payload: DynamicVideoOpenPayload) {
      if (payload.coverUrl || payload.title) {
        mediaStore.remember({
          mediaKey: payload.videoId,
          title: payload.title,
          authorName: payload.authorName,
          coverUrl: payload.coverUrl,
        })
      }
      navigate(`/video/${encodeURIComponent(payload.videoId)}`)
    },
    openComments(videoId: string) {
      navigate({ path: `/video/${encodeURIComponent(videoId)}`, query: { tab: 'comments' } })
    },
    adjustCommentCount(payload: DynamicCommentCountDeltaPayload) {
      if (!payload.dynamicId || !payload.delta) return
      dynamics.value = dynamics.value.map((entry) =>
        entry.id === payload.dynamicId
          ? { ...entry, commentCount: Math.max(0, entry.commentCount + payload.delta) }
          : entry,
      )
    },
    openUser(mid: string) {
      const trimmed = mid.trim()
      if (!trimmed) return
      navigate(`/space/${encodeURIComponent(trimmed)}`)
    },
    openLiveRoom(roomId: number) {
      if (!Number.isSafeInteger(roomId) || roomId <= 0) return
      navigate(`/live/${roomId}`)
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
    const liveUsers: FollowingLiveUserView[] = isAuthenticated()
      ? store.liveUsers
          .filter((up) => up.roomId > 0 && !blocklistStore.isUpBlocked(up.mid))
          .map((up) => ({
            mid: up.mid,
            name: up.name,
            avatarUrl: up.avatarId,
            initial: (up.name.trim()[0] ?? 'L').toUpperCase(),
            roomId: up.roomId,
            title: up.title.trim() || `${up.name} 的直播间`,
          }))
      : []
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
    const status = (() => {
      if (feedType.value === 'video') return store.status
      if (store.status === 'idle' || store.status === 'loading' || store.status === 'error') {
        return store.status
      }
      return dynamics.value.length > 0 ? 'ready' : 'empty'
    })()

    return {
      loggedIn: isAuthenticated(),
      ups,
      liveUsers,
      selectedMid: store.selectedMid,
      selectedUpName: store.selectedUp?.name ?? '',
      feedType: feedType.value,
      status,
      videos,
      dynamics: dynamics.value,
      hasMore: store.hasMore,
      refreshing: store.refreshing,
      loadingMore: store.loadingMore,
      errorMessage: store.error,
      loadMoreError: loadMoreError.value,
      likingIds: likingIds.value,
      likeFeedback: likeFeedback.value,
    }
  })

  if (getCurrentInstance()) {
    provide(DYNAMIC_COMMENT_COUNT_ADJUST_KEY, actions.adjustCommentCount)
  }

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
