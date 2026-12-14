import { computed, ref, watch } from 'vue'
import type { WatchLaterVideoView, WatchLaterViewModel } from '@/pages/favorites/types'
import type { NativeServices } from '@/services/NativeServices'
import { useAuthStore } from '@/stores/auth'
import { useHistoryStore } from '@/stores/history'
import { useMediaStore } from '@/stores/media'
import { useQueueStore } from '@/stores/queue'
import { useWatchLaterStore } from '@/stores/watchLater'
import { AppError } from '@/types/app'
import type { QueueItem } from '@/types/queue'
import type { WatchLaterItem } from '@/types/watchLater'
import { humanizeAppError } from '@/utils/errorMessage'

export interface WatchLaterPageViewModel extends WatchLaterViewModel {
  clearingAll: boolean
  clearAllDialogOpen: boolean
  clearAllError: string
}

function isAuthError(error: unknown): boolean {
  return error instanceof AppError && (error.code === 'AUTH_REQUIRED' || error.code === 'UNAUTHENTICATED')
}

function isInvalidWatchLaterItem(item: WatchLaterItem): boolean {
  return item.invalid || !item.videoId || (!item.bvid && item.title === '已失效视频')
}

const RESUME_MIN_MS = 5_000
const RESUME_END_MARGIN_MS = 10_000

function shouldSetWatchLaterResumeHint(item: WatchLaterItem): boolean {
  if (item.watched) return false
  if (!Number.isFinite(item.progressMs) || item.progressMs < RESUME_MIN_MS) return false
  if (item.durationMs > 0 && item.progressMs >= item.durationMs - RESUME_END_MARGIN_MS) return false
  return true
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

function formatPlayCount(value: number): string {
  if (!Number.isFinite(value) || value <= 0) return ''
  if (value >= 100_000_000) return `${(value / 100_000_000).toFixed(1).replace(/\.0$/, '')}亿播放`
  if (value >= 10_000) return `${(value / 10_000).toFixed(1).replace(/\.0$/, '')}万播放`
  return `${Math.round(value)}播放`
}

function formatStatusLabel(item: WatchLaterItem): string {
  if (item.watched) return '已看完'
  if (item.progressMs > 0) return `看到 ${formatDuration(item.progressMs)}`
  return ''
}

function toQueueItem(item: WatchLaterItem): QueueItem {
  return {
    videoId: item.videoId,
    partId: item.partId ?? '',
    title: item.title,
    authorName: item.authorName,
    authorId: item.authorId ?? undefined,
    coverId: item.coverId,
    durationMs: item.durationMs,
  }
}

export function useWatchLaterPage(services: NativeServices, navigate: (path: string) => void) {
  const authStore = useAuthStore()
  const historyStore = useHistoryStore()
  const watchLaterStore = useWatchLaterStore()
  const queueStore = useQueueStore()
  const mediaStore = useMediaStore()

  const notice = ref('')
  const actionError = ref<string | null>(null)
  const removingId = ref('')
  const clearingViewed = ref(false)
  const clearingAll = ref(false)
  const clearAllDialogOpen = ref(false)
  const clearAllError = ref('')

  let inFlight = false
  let requestToken = 0

  async function load(refresh = false) {
    if (authStore.status !== 'authenticated') {
      watchLaterStore.reset()
      return
    }
    if (inFlight && !refresh) return
    if (!refresh && watchLaterStore.loaded && watchLaterStore.status !== 'error') return

    inFlight = true
    const token = ++requestToken
    actionError.value = null
    watchLaterStore.beginLoad(refresh)

    try {
      const result = await services.watchLater.list()
      if (token !== requestToken) return
      watchLaterStore.setItems(result.items, result.total)
    } catch (error) {
      if (token !== requestToken) return
      if (isAuthError(error)) {
        watchLaterStore.failLoad('登录状态已失效，请重新登录 B 站账号。', true)
      } else {
        watchLaterStore.failLoad(
          humanizeAppError(error, '稍后再看加载失败，请稍后重试'),
          false,
        )
      }
    } finally {
      if (token === requestToken) inFlight = false
    }
  }

  watch(
    () => authStore.status,
    (status) => {
      if (status !== 'authenticated') {
        watchLaterStore.reset()
        notice.value = ''
        actionError.value = null
        clearAllDialogOpen.value = false
        clearAllError.value = ''
      }
    },
  )

  const actions = {
    load: () => load(false),
    refresh: () => load(true),
    retry: () => load(true),
    clearNotice() {
      notice.value = ''
      actionError.value = null
    },
    goLogin() {
      navigate('/login')
    },
    openVideo(videoId: string) {
      const item = watchLaterStore.items.find((entry) => entry.videoId === videoId)
      if (!item || isInvalidWatchLaterItem(item)) return
      mediaStore.remember({
        mediaKey: item.videoId,
        title: item.title,
        authorName: item.authorName,
        coverUrl: item.coverId,
      })
      if (shouldSetWatchLaterResumeHint(item)) {
        historyStore.setCloudResumeHint(item.videoId, {
          partId: item.partId ?? null,
          positionMs: item.progressMs,
        })
      }
      navigate(`/video/${encodeURIComponent(item.videoId)}`)
    },
    playAll() {
      const valid = watchLaterStore.items.filter((item) => !isInvalidWatchLaterItem(item))
      if (!valid.length) {
        notice.value = '当前没有可播放的有效视频'
        return
      }
      const items = valid.map(toQueueItem)
      queueStore.setQueue(items, 0)
      const first = valid[0]!
      mediaStore.remember({
        mediaKey: first.videoId,
        title: first.title,
        authorName: first.authorName,
        coverUrl: first.coverId,
      })
      navigate(`/video/${encodeURIComponent(first.videoId)}`)
    },
    enqueueAll() {
      const valid = watchLaterStore.items.filter((item) => !isInvalidWatchLaterItem(item))
      if (!valid.length) {
        notice.value = '当前没有可加入队列的有效视频'
        return
      }
      queueStore.enqueueAll(valid.map(toQueueItem))
      notice.value = `已加入 ${valid.length} 个视频到播放队列`
    },
    async remove(videoId: string) {
      if (removingId.value || clearingViewed.value || clearingAll.value) return
      const previous = [...watchLaterStore.items]
      const prevTotal = watchLaterStore.total
      const target = previous.find((entry) => entry.videoId === videoId || entry.bvid === videoId)
      if (!target) return

      removingId.value = target.videoId
      notice.value = ''
      actionError.value = null
      watchLaterStore.markRemoved(target.videoId)

      try {
        await services.watchLater.remove({
          videoId: target.videoId,
          aid: target.aid ?? undefined,
        })
      } catch (error) {
        watchLaterStore.setItems(previous, prevTotal)
        actionError.value = humanizeAppError(error, '移出稍后再看失败，请重试')
      } finally {
        removingId.value = ''
      }
    },
    async clearViewed() {
      if (clearingViewed.value || removingId.value || clearingAll.value) return
      const watchedTotal = watchLaterStore.watchedCount
      if (watchedTotal <= 0) return

      clearingViewed.value = true
      notice.value = ''
      actionError.value = null
      const prevTotal = watchLaterStore.total
      const previous = watchLaterStore.clearViewedLocal()

      try {
        await services.watchLater.clearViewed()
        notice.value = `已清除 ${watchedTotal} 个已看完视频`
      } catch (error) {
        watchLaterStore.setItems(previous, prevTotal)
        actionError.value = humanizeAppError(error, '清除已看完视频失败，请重试')
      } finally {
        clearingViewed.value = false
      }
    },
    openClearAllDialog() {
      if (clearingAll.value || clearingViewed.value || removingId.value) return
      if (watchLaterStore.total <= 0 && watchLaterStore.items.length === 0) return
      clearAllError.value = ''
      clearAllDialogOpen.value = true
    },
    closeClearAllDialog() {
      if (clearingAll.value) return
      clearAllDialogOpen.value = false
      clearAllError.value = ''
    },
    async confirmClearAll() {
      if (clearingAll.value || clearingViewed.value || removingId.value) return
      if (watchLaterStore.total <= 0 && watchLaterStore.items.length === 0) {
        clearAllDialogOpen.value = false
        return
      }

      clearingAll.value = true
      clearAllError.value = ''
      notice.value = ''
      actionError.value = null
      const prevTotal = watchLaterStore.total
      const previous = watchLaterStore.clearAllLocal()

      try {
        await services.watchLater.clearAll()
        clearAllDialogOpen.value = false
        notice.value = '已清空稍后再看'
      } catch (error) {
        watchLaterStore.setItems(previous, prevTotal)
        const message = humanizeAppError(error, '清空稍后再看失败，请重试')
        clearAllError.value = message
        actionError.value = message
      } finally {
        clearingAll.value = false
      }
    },
  }

  const vm = computed<WatchLaterPageViewModel>(() => {
    const loggedIn = authStore.status === 'authenticated' && !watchLaterStore.authRequired
    const videos: WatchLaterVideoView[] = watchLaterStore.items.map((item) => {
      const invalid = isInvalidWatchLaterItem(item)
      const watched = !invalid && item.watched
      const progressPercent = invalid
        ? 0
        : watched
          ? 100
          : Math.min(100, Math.max(0, Math.round(item.progressPercent)))
      return {
        videoId: item.videoId,
        bvid: item.bvid,
        aid: item.aid ?? null,
        partId: item.partId,
        title: item.title,
        authorName: item.authorName,
        authorId: item.authorId ?? undefined,
        coverUrl: item.coverId,
        durationLabel: invalid || item.durationMs <= 0 ? '' : formatDuration(item.durationMs),
        playCountLabel: invalid ? '' : formatPlayCount(item.plays),
        progressPercent,
        watched,
        statusLabel: invalid ? '' : formatStatusLabel(item),
        invalid,
      }
    })
    const validCount = videos.filter((item) => !item.invalid).length
    const watchedCount = videos.filter((item) => !item.invalid && item.watched).length

    return {
      loggedIn,
      status: loggedIn ? watchLaterStore.status : 'idle',
      videos,
      total: watchLaterStore.total || videos.length,
      validCount,
      watchedCount,
      refreshing: watchLaterStore.refreshing,
      clearingViewed: clearingViewed.value,
      clearingAll: clearingAll.value,
      clearAllDialogOpen: clearAllDialogOpen.value,
      clearAllError: clearAllError.value,
      removingId: removingId.value,
      errorMessage: actionError.value ?? watchLaterStore.error,
      authExpired: watchLaterStore.authRequired,
      notice: notice.value,
    }
  })

  return { vm, actions }
}
