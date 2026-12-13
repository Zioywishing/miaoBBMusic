import { computed, getCurrentInstance, onActivated, onBeforeUnmount, onDeactivated, ref } from 'vue'
import type { NativeServices } from '@/services/NativeServices'
import { useDownloadsStore } from '@/stores/downloads'
import { useMediaStore } from '@/stores/media'
import { useQueueStore } from '@/stores/queue'
import type { OfflineDownloadRecord, OfflineDownloadsSnapshot } from '@/types/downloads'
import type { QueueItem } from '@/types/queue'
import { humanizeAppError } from '@/utils/errorMessage'

export type DownloadsTab = 'completed' | 'active'

export const QUOTA_PRESETS: ReadonlyArray<{ label: string; bytes: number }> = [
  { label: '1 GB', bytes: 1 * 1024 * 1024 * 1024 },
  { label: '2 GB', bytes: 2 * 1024 * 1024 * 1024 },
  { label: '5 GB', bytes: 5 * 1024 * 1024 * 1024 },
  { label: '10 GB', bytes: 10 * 1024 * 1024 * 1024 },
  { label: '20 GB', bytes: 20 * 1024 * 1024 * 1024 },
]

export interface DownloadRowView {
  id: string
  videoId: string
  partId: string
  title: string
  partTitle: string
  coverUrl: string
  mode: OfflineDownloadRecord['mode']
  status: OfflineDownloadRecord['status']
  qualityLabel: string
  progressPercent: number
  metaLine: string
  isError: boolean
  errorText: string
  raw: OfflineDownloadRecord
}

export interface DownloadsPageViewModel {
  activeTab: DownloadsTab
  loading: boolean
  errorMessage: string | null
  completedCount: number
  activeCount: number
  totalItemsCount: number
  rows: DownloadRowView[]
  usedLabel: string
  quotaLabel: string
  quotaBytes: number
  usagePercent: number
  nearQuotaLimit: boolean
  busyIds: ReadonlySet<string>
  clearingAll: boolean
}

function recordToQueueItem(record: OfflineDownloadRecord): QueueItem {
  const partSuffix = record.partTitle.trim()
  const title =
    partSuffix && partSuffix !== record.title && !record.title.includes(partSuffix)
      ? `${record.title} · ${partSuffix}`
      : record.title
  return {
    videoId: record.videoId,
    partId: record.partId || `${record.videoId}-part-1`,
    title,
    authorName: record.authorName,
    authorId: record.authorId ?? null,
    coverId: record.coverUrl || undefined,
    durationMs: record.durationMs,
  }
}

function isSnapshotLike(payload: unknown): payload is OfflineDownloadsSnapshot {
  if (!payload || typeof payload !== 'object') return false
  const rec = payload as Record<string, unknown>
  return Array.isArray(rec.items) && typeof rec.totalBytes === 'number'
}

export function useDownloadsPage(
  services: NativeServices,
  navigate: (to: string | { path: string; query?: Record<string, string> }) => void,
) {
  const store = useDownloadsStore()
  const mediaStore = useMediaStore()
  const queueStore = useQueueStore()

  const activeTab = ref<DownloadsTab>('completed')
  const loading = ref(false)
  const errorMessage = ref<string | null>(null)
  const busyIds = ref<Set<string>>(new Set())
  const clearingAll = ref(false)

  let unsubscribe: (() => void) | null = null
  let loadToken = 0

  function setBusy(id: string, busy: boolean) {
    const next = new Set(busyIds.value)
    if (busy) next.add(id)
    else next.delete(id)
    busyIds.value = next
  }

  async function refresh() {
    if (typeof services.downloads?.list !== 'function') return
    const token = ++loadToken
    loading.value = !store.loaded
    errorMessage.value = null
    try {
      const snap = await services.downloads.list()
      if (token !== loadToken) return
      store.applySnapshot(snap)
      if (activeTab.value === 'completed' && store.completedItems.length === 0 && store.activeItems.length > 0) {
        activeTab.value = 'active'
      }
    } catch {
      if (token !== loadToken) return
      errorMessage.value = '无法读取离线缓存列表，请重试'
    } finally {
      if (token === loadToken) loading.value = false
    }
  }

  function subscribeEvents() {
    if (unsubscribe || typeof services.events?.subscribe !== 'function') return
    unsubscribe = services.events.subscribe((event) => {
      if (event.topic !== 'downloads' && !event.topic.startsWith('downloads.')) return
      if (isSnapshotLike(event.payload)) {
        store.applySnapshot(event.payload)
      } else {
        void refresh()
      }
    })
  }

  function unsubscribeEvents() {
    if (!unsubscribe) return
    unsubscribe()
    unsubscribe = null
  }

  const actions = {
    async start() {
      subscribeEvents()
      await refresh()
    },
    stop: unsubscribeEvents,
    refresh,
    selectTab(tab: DownloadsTab) {
      activeTab.value = tab
    },
    async pause(id: string) {
      if (busyIds.value.has(id)) return
      setBusy(id, true)
      try {
        const snap = await services.downloads.pause(id)
        store.applySnapshot(snap)
      } catch {
        errorMessage.value = '暂停任务失败，请重试'
      } finally {
        setBusy(id, false)
      }
    },
    async resume(id: string) {
      if (busyIds.value.has(id)) return
      setBusy(id, true)
      try {
        const snap = await services.downloads.resume(id)
        store.applySnapshot(snap)
      } catch {
        errorMessage.value = '恢复下载失败，请重试'
      } finally {
        setBusy(id, false)
      }
    },
    async cancel(id: string) {
      if (busyIds.value.has(id)) return
      setBusy(id, true)
      try {
        const snap = await services.downloads.cancel(id)
        store.applySnapshot(snap)
      } catch {
        errorMessage.value = '取消任务失败，请重试'
      } finally {
        setBusy(id, false)
      }
    },
    async remove(id: string) {
      if (busyIds.value.has(id)) return
      setBusy(id, true)
      try {
        const snap = await services.downloads.remove(id)
        store.applySnapshot(snap)
      } catch {
        errorMessage.value = '删除缓存失败，请重试'
      } finally {
        setBusy(id, false)
      }
    },
    async clearAll() {
      if (clearingAll.value) return
      clearingAll.value = true
      errorMessage.value = null
      try {
        const snap = await services.downloads.clearAll()
        store.applySnapshot(snap)
      } catch {
        errorMessage.value = '清空缓存失败，请重试'
      } finally {
        clearingAll.value = false
      }
    },
    async setQuota(bytes: number) {
      if (!Number.isFinite(bytes) || bytes <= 0) return
      try {
        const snap = await services.downloads.setQuota(bytes)
        store.applySnapshot(snap)
      } catch {
        errorMessage.value = '更新缓存上限失败，请重试'
      }
    },
    playOffline(record: OfflineDownloadRecord) {
      const sameVideoParts = store.completedItems.filter(
        (item) => item.videoId === record.videoId && Boolean(item.partId),
      )
      if (sameVideoParts.length >= 2) {
        const startIdx = Math.max(0, sameVideoParts.findIndex((item) => item.id === record.id))
        queueStore.replaceQueue(sameVideoParts.map(recordToQueueItem), startIdx)
      }
      if (record.coverUrl || record.title) {
        mediaStore.remember({
          mediaKey: record.videoId,
          title: record.title,
          authorName: record.authorName,
          coverUrl: record.coverUrl,
        })
      }
      const path = `/video/${encodeURIComponent(record.videoId)}`
      navigate(record.partId ? { path, query: { part: record.partId } } : path)
    },
    playAllCompleted() {
      const completed = store.completedItems
      if (completed.length < 2) return
      const queueItems = completed.map(recordToQueueItem)
      queueStore.replaceQueue(queueItems, 0)
      const first = completed[0]!
      if (first.coverUrl || first.title) {
        mediaStore.remember({
          mediaKey: first.videoId,
          title: first.title,
          authorName: first.authorName,
          coverUrl: first.coverUrl,
        })
      }
      const path = `/video/${encodeURIComponent(first.videoId)}`
      navigate(first.partId ? { path, query: { part: first.partId } } : path)
    },
  }

  if (getCurrentInstance()) {
    onActivated(() => {
      subscribeEvents()
      void refresh()
    })
    onDeactivated(unsubscribeEvents)
    onBeforeUnmount(unsubscribeEvents)
  }

  const vm = computed<DownloadsPageViewModel>(() => {
    const source = activeTab.value === 'completed' ? store.completedItems : store.activeItems
    const rows: DownloadRowView[] = source.map((record) => {
      const progressPercent = record.status === 'completed'
        ? 100
        : record.totalBytes > 0
          ? Math.min(100, Math.max(0, Math.round((record.downloadedBytes / record.totalBytes) * 100)))
          : 0

      let metaLine = ''
      if (record.status === 'completed') {
        const sizeLabel = formatBytes(Math.max(record.totalBytes, record.downloadedBytes))
        metaLine = record.mode === 'audio'
          ? `离线音频 · ${sizeLabel}`
          : `离线可用 · ${record.qualityLabel || '默认'} · ${sizeLabel}`
      } else if (record.status === 'downloading') {
        const speed = record.speedBytesPerSec > 0 ? `${formatBytes(record.speedBytesPerSec)}/s` : '准备中'
        const q = record.mode === 'audio' ? '仅音频' : (record.qualityLabel || '默认')
        metaLine = `${progressPercent}% · ${speed} · ${q}`
      } else if (record.status === 'queued') {
        const q = record.mode === 'audio' ? '仅音频' : (record.qualityLabel || '默认')
        metaLine = `等待下载 · ${q}`
      } else if (record.status === 'paused') {
        const q = record.mode === 'audio' ? '仅音频' : (record.qualityLabel || '默认')
        metaLine = `已暂停 · ${progressPercent}% · ${q}`
      } else {
        metaLine = record.error
          ? humanizeAppError(new Error(record.error), '下载中断')
          : '下载中断'
      }

      return {
        id: record.id,
        videoId: record.videoId,
        partId: record.partId,
        title: record.title,
        partTitle: record.partTitle,
        coverUrl: record.coverUrl,
        mode: record.mode,
        status: record.status,
        qualityLabel: record.qualityLabel,
        progressPercent,
        metaLine,
        isError: record.status === 'failed',
        errorText: record.error || '',
        raw: record,
      }
    })

    const ratio = store.usageRatio
    const usagePercent = Math.round(ratio * 100)

    return {
      activeTab: activeTab.value,
      loading: loading.value,
      errorMessage: errorMessage.value,
      completedCount: store.completedItems.length,
      activeCount: store.activeItems.length,
      totalItemsCount: store.items.length,
      rows,
      usedLabel: formatBytes(store.totalBytes),
      quotaLabel: formatQuota(store.quotaBytes),
      quotaBytes: store.quotaBytes,
      usagePercent,
      nearQuotaLimit: ratio >= 0.9,
      busyIds: busyIds.value,
      clearingAll: clearingAll.value,
    }
  })

  return { vm, actions }
}

export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return '0 B'
  const units = ['B', 'KB', 'MB', 'GB', 'TB']
  let value = bytes
  let idx = 0
  while (value >= 1024 && idx < units.length - 1) {
    value /= 1024
    idx++
  }
  const fixed = idx >= 3 ? 2 : idx >= 2 ? 1 : 0
  return `${value.toFixed(fixed)} ${units[idx]}`
}

function formatQuota(bytes: number): string {
  const gb = bytes / (1024 * 1024 * 1024)
  if (Number.isInteger(gb) && gb >= 1) return `${gb} GB`
  return formatBytes(bytes)
}
