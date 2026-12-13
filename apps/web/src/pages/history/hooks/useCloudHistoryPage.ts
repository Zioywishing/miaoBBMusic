import { computed, ref, watch } from 'vue'
import type {
  CloudHistoryGroupView,
  CloudHistoryVideoView,
  CloudHistoryViewModel,
} from '@/pages/history/types'
import type { NativeServices } from '@/services/NativeServices'
import { useAuthStore } from '@/stores/auth'
import { useHistoryStore } from '@/stores/history'
import { useMediaStore } from '@/stores/media'
import { AppError } from '@/types/app'
import { groupHistoryByDate, normalizeHistoryTimestampMs } from '@/utils/historyGroups'

const PAGE_SIZE = 20
const RESUME_THRESHOLD_MS = 5_000

function isAuthError(error: unknown): boolean {
  return error instanceof AppError && (error.code === 'AUTH_REQUIRED' || error.code === 'UNAUTHENTICATED')
}

function normalizeTimestampMs(value: number): number {
  if (!Number.isFinite(value) || value <= 0) return 0
  return value < 1_000_000_000_000 ? value * 1_000 : value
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

function formatPositionLabel(positionMs: number, durationMs: number, finished: boolean): string {
  if (finished || (durationMs > 0 && positionMs >= durationMs - 1_500)) return '已看完'
  if (positionMs > 0) return `看到 ${formatDuration(positionMs)}`
  return '刚刚开始'
}

function formatWatchedTime(timestampMs: number, groupKey: CloudHistoryGroupView['key']): string {
  if (!timestampMs) return ''
  const date = new Date(timestampMs)
  const hh = String(date.getHours()).padStart(2, '0')
  const mm = String(date.getMinutes()).padStart(2, '0')
  if (groupKey === 'today') return `${hh}:${mm}`
  if (groupKey === 'yesterday') return `昨天 ${hh}:${mm}`
  const month = String(date.getMonth() + 1).padStart(2, '0')
  const day = String(date.getDate()).padStart(2, '0')
  return `${month}-${day}`
}

export function useCloudHistoryPage(services: NativeServices, navigate: (path: string) => void) {
  const authStore = useAuthStore()
  const historyStore = useHistoryStore()
  const mediaStore = useMediaStore()

  const refreshing = ref(false)
  const removingId = ref('')
  const actionError = ref<string | null>(null)
  const keyword = ref('')

  let inFlight = false
  let requestToken = 0

  async function requestPage(mode: 'initial' | 'refresh' | 'append') {
    if (authStore.status !== 'authenticated') {
      historyStore.resetCloudHistory()
      return
    }
    if (inFlight && mode !== 'refresh') return
    if (mode === 'initial' && historyStore.cloudStatus === 'ready' && historyStore.cloudItems.length > 0) return
    if (mode === 'append' && !historyStore.cloudHasMore) return

    inFlight = true
    const token = ++requestToken
    actionError.value = null

    if (mode === 'refresh') {
      if (historyStore.cloudItems.length > 0) {
        refreshing.value = true
      } else {
        historyStore.beginCloudHistory(false)
      }
    } else if (mode === 'append') {
      historyStore.beginCloudHistory(true)
    } else {
      historyStore.beginCloudHistory(false)
    }

    try {
      const page = await services.history.cloudList(
        mode === 'append'
          ? { max: historyStore.cloudMax, viewAt: historyStore.cloudViewAt, pageSize: PAGE_SIZE }
          : { pageSize: PAGE_SIZE },
      )
      if (token !== requestToken) return
      historyStore.completeCloudHistory(page, mode === 'append')
    } catch (error) {
      if (token !== requestToken) return
      if (isAuthError(error)) {
        historyStore.failCloudHistory('登录状态已失效，请重新登录 B 站账号。', true)
      } else if (mode === 'refresh' && historyStore.cloudItems.length > 0) {
        actionError.value = error instanceof Error ? error.message : '云端历史刷新失败，请稍后重试。'
      } else {
        historyStore.failCloudHistory(
          error instanceof Error ? error.message : '云端观看历史加载失败，请稍后重试。',
          false,
        )
      }
    } finally {
      if (token === requestToken) {
        inFlight = false
        refreshing.value = false
      }
    }
  }

  watch(
    () => authStore.status,
    (status) => {
      if (status !== 'authenticated') {
        historyStore.resetCloudHistory()
        actionError.value = null
      }
    },
  )

  const actions = {
    load: () => requestPage('initial'),
    setKeyword(value: string) {
      keyword.value = value
    },
    clearKeyword() {
      keyword.value = ''
    },
    refresh: () => requestPage('refresh'),
    loadMore: () => requestPage('append'),
    retry: () => requestPage(historyStore.cloudItems.length > 0 ? 'append' : 'refresh'),
    goLogin() {
      navigate('/login')
    },
    openVideo(videoId: string) {
      const item = historyStore.cloudItems.find((entry) => entry.videoId === videoId)
      if (item) {
        mediaStore.remember({
          mediaKey: item.videoId,
          title: item.title,
          authorName: item.authorName,
          coverUrl: item.coverId,
        })
        if (item.positionMs > RESUME_THRESHOLD_MS && !item.finished) {
          historyStore.setCloudResumeHint(item.videoId, {
            partId: item.partId,
            positionMs: item.positionMs,
          })
        }
      }
      navigate(`/video/${encodeURIComponent(videoId)}`)
    },
    async remove(videoId: string) {
      if (removingId.value) return
      const previous = [...historyStore.cloudItems]
      const prevMax = historyStore.cloudMax
      const prevViewAt = historyStore.cloudViewAt
      const prevHasMore = historyStore.cloudHasMore
      const prevHint = historyStore.cloudResumeHints[videoId]
      const target = previous.find((entry) => entry.videoId === videoId)
      if (!target) return

      removingId.value = videoId
      actionError.value = null
      historyStore.removeCloudHistoryItem(videoId)

      try {
        await services.history.cloudRemove({ videoId: target.videoId, aid: target.aid })
      } catch (error) {
        historyStore.completeCloudHistory(
          {
            items: previous,
            max: prevMax,
            viewAt: prevViewAt,
            hasMore: prevHasMore,
          },
          false,
        )
        if (prevHint) {
          historyStore.setCloudResumeHint(videoId, prevHint)
        }
        actionError.value = error instanceof Error ? error.message : '删除云端历史失败，请重试。'
      } finally {
        removingId.value = ''
      }
    },
  }

  const vm = computed<CloudHistoryViewModel>(() => {
    const loggedIn = authStore.status === 'authenticated' && !historyStore.cloudAuthRequired
    const query = keyword.value.trim().toLowerCase()
    const sorted = [...historyStore.cloudItems].sort(
      (a, b) => normalizeHistoryTimestampMs(b.watchedAt) - normalizeHistoryTimestampMs(a.watchedAt),
    )
    const filtered = query
      ? sorted.filter(
          (item) =>
            item.title.toLowerCase().includes(query) ||
            item.authorName.toLowerCase().includes(query),
        )
      : sorted

    const groups: CloudHistoryGroupView[] = groupHistoryByDate(
      filtered,
      (item) => normalizeHistoryTimestampMs(item.watchedAt),
    ).map((group) => ({
      key: group.key,
      label: group.label,
      items: group.items.map<CloudHistoryVideoView>((item) => {
        const ts = normalizeHistoryTimestampMs(item.watchedAt)
        const progressPercent = item.finished
          ? 100
          : Math.min(100, Math.max(0, Math.round(item.progressPercent)))
        return {
          videoId: item.videoId,
          aid: item.aid,
          partId: item.partId,
          title: item.title,
          authorName: item.authorName,
          authorId: item.authorId ?? undefined,
          coverUrl: item.coverId,
          durationLabel: item.durationMs > 0 ? formatDuration(item.durationMs) : '',
          progressPercent,
          finished: item.finished,
          positionLabel: formatPositionLabel(item.positionMs, item.durationMs, item.finished),
          watchedTimeLabel: formatWatchedTime(ts, group.key),
        }
      }),
    }))

    return {
      loggedIn,
      status: loggedIn ? historyStore.cloudStatus : 'idle',
      keyword: keyword.value,
      filteredCount: filtered.length,
      groups,
      totalCount: sorted.length,
      hasMore: historyStore.cloudHasMore,
      loadingMore: historyStore.cloudLoadingMore,
      refreshing: refreshing.value,
      removingId: removingId.value,
      errorMessage: actionError.value ?? historyStore.cloudError,
      authExpired: historyStore.cloudAuthRequired,
    }
  })

  return { vm, actions }
}
