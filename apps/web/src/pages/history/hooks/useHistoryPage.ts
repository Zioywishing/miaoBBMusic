import { computed, ref } from 'vue'
import type { NativeServices } from '@/services/NativeServices'
import { useHistoryStore } from '@/stores/history'
import { useMediaStore } from '@/stores/media'
import type { HistoryGroupView, HistoryPageViewModel, HistoryVideoView } from '@/pages/history/types'

export function normalizeTimestampMs(value: number): number {
  if (!Number.isFinite(value) || value <= 0) return 0
  return value < 10_000_000_000 ? value * 1000 : value
}

export function useHistoryPage(services: NativeServices, navigate: (path: string) => void) {
  const historyStore = useHistoryStore()
  const mediaStore = useMediaStore()
  const loading = ref(false)
  const keyword = ref('')
  const clearDialogOpen = ref(false)
  const clearing = ref(false)
  const removingId = ref('')
  const errorMessage = ref<string | null>(null)
  const message = ref('')

  const actions = {
    async load() {
      if (loading.value) return
      loading.value = true
      errorMessage.value = null
      try {
        const items = await services.history.list()
        historyStore.setWatchHistory(items)
      } catch {
        errorMessage.value = '无法读取观看历史，请重试。'
      } finally {
        loading.value = false
      }
    },
    setKeyword(value: string) {
      keyword.value = value
    },
    clearKeyword() {
      keyword.value = ''
    },
    openVideo(videoId: string) {
      const found = historyStore.watchHistory.find((item) => item.videoId === videoId)
      if (found) {
        mediaStore.remember({
          mediaKey: found.videoId,
          title: found.title,
          authorName: found.authorName,
          coverUrl: found.coverId,
        })
      }
      navigate(`/video/${videoId}`)
    },
    async remove(videoId: string) {
      if (removingId.value || clearing.value) return
      const previous = [...historyStore.watchHistory]
      removingId.value = videoId
      message.value = ''
      historyStore.removeWatchHistory(videoId)
      try {
        const items = await services.history.remove(videoId)
        historyStore.setWatchHistory(items)
      } catch {
        historyStore.setWatchHistory(previous)
        message.value = '删除历史记录失败，请重试。'
      } finally {
        removingId.value = ''
      }
    },
    openClearDialog() {
      if (!historyStore.watchHistory.length || clearing.value) return
      clearDialogOpen.value = true
    },
    closeClearDialog() {
      if (clearing.value) return
      clearDialogOpen.value = false
    },
    async confirmClear() {
      if (clearing.value) return
      const previous = [...historyStore.watchHistory]
      clearing.value = true
      message.value = ''
      historyStore.clearWatchHistory()
      try {
        const items = await services.history.clear()
        historyStore.setWatchHistory(items)
        clearDialogOpen.value = false
        message.value = '已清空观看历史'
      } catch {
        historyStore.setWatchHistory(previous)
        message.value = '清空历史失败，请重试。'
      } finally {
        clearing.value = false
      }
    },
  }

  const vm = computed<HistoryPageViewModel>(() => {
    const query = keyword.value.trim().toLowerCase()
    const sorted = [...historyStore.watchHistory].sort(
      (a, b) => normalizeTimestampMs(b.watchedAt) - normalizeTimestampMs(a.watchedAt),
    )
    const filtered = query
      ? sorted.filter(
          (item) => item.title.toLowerCase().includes(query) || item.authorName.toLowerCase().includes(query),
        )
      : sorted

    const now = new Date()
    const startOfToday = new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime()
    const startOfYesterday = startOfToday - 86_400_000

    const buckets: Record<HistoryGroupView['key'], HistoryVideoView[]> = {
      today: [],
      yesterday: [],
      earlier: [],
    }

    for (const item of filtered) {
      const ts = normalizeTimestampMs(item.watchedAt)
      const groupKey: HistoryGroupView['key'] =
        ts >= startOfToday ? 'today' : ts >= startOfYesterday ? 'yesterday' : 'earlier'
      const progressPercent = item.durationMs > 0
        ? Math.min(100, Math.max(0, Math.round((item.positionMs / item.durationMs) * 100)))
        : 0

      buckets[groupKey].push({
        videoId: item.videoId,
        partId: item.partId,
        title: item.title,
        authorName: item.authorName,
        authorId: item.authorId ?? undefined,
        coverUrl: item.coverId,
        durationLabel: formatDuration(item.durationMs),
        progressPercent,
        positionLabel: formatPositionLabel(item.positionMs, item.durationMs),
        watchedTimeLabel: formatWatchedTime(ts, groupKey),
      })
    }

    const groups: HistoryGroupView[] = []
    if (buckets.today.length) groups.push({ key: 'today', label: '今天', items: buckets.today })
    if (buckets.yesterday.length) groups.push({ key: 'yesterday', label: '昨天', items: buckets.yesterday })
    if (buckets.earlier.length) groups.push({ key: 'earlier', label: '更早', items: buckets.earlier })

    return {
      loading: loading.value,
      loaded: historyStore.loaded,
      keyword: keyword.value,
      totalCount: historyStore.watchHistory.length,
      filteredCount: filtered.length,
      groups,
      clearDialogOpen: clearDialogOpen.value,
      clearing: clearing.value,
      removingId: removingId.value,
      errorMessage: errorMessage.value,
      message: message.value,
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

function formatPositionLabel(positionMs: number, durationMs: number): string {
  if (durationMs > 0 && positionMs >= durationMs - 1_500) return '已看完'
  if (positionMs > 0) return `看到 ${formatDuration(positionMs)}`
  return '刚刚开始'
}

function formatWatchedTime(timestampMs: number, groupKey: HistoryGroupView['key']): string {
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
