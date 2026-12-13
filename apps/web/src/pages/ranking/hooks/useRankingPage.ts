import { computed, reactive, ref } from 'vue'
import type { NativeServices } from '@/services/NativeServices'
import { useBlocklistStore } from '@/stores/blocklist'
import { useMediaStore } from '@/stores/media'
import { useQueueStore } from '@/stores/queue'
import type { VideoCardModel } from '@/types/app'
import type { QueueItem } from '@/types/queue'
import { RANKING_BOARDS, RANKING_BOARD_IDS, type RankingBoardId } from '@/types/ranking'

export type RankingStatus = 'idle' | 'loading' | 'ready' | 'empty' | 'error'

interface BoardBucket {
  status: RankingStatus
  items: VideoCardModel[]
  page: number
  hasMore: boolean
  chartLabel: string
  loadingMore: boolean
  refreshing: boolean
  error: string | null
  loadMoreError: string | null
  loaded: boolean
}

function createBucket(): BoardBucket {
  return {
    status: 'idle',
    items: [],
    page: 0,
    hasMore: false,
    chartLabel: '',
    loadingMore: false,
    refreshing: false,
    error: null,
    loadMoreError: null,
    loaded: false,
  }
}

export interface RankingVideoItemView {
  videoId: string
  bvid?: string
  aid?: number | null
  title: string
  authorName: string
  authorId?: string
  coverUrl: string
  durationLabel: string
  durationMs: number
  playCountLabel: string
  danmakuLabel?: string
  editorialNote?: string
  rank: number
}

export interface RankingPageViewModel {
  activeBoard: RankingBoardId
  activeBoardLabel: string
  chartLabel: string
  status: RankingStatus
  items: RankingVideoItemView[]
  hasMore: boolean
  loadingMore: boolean
  refreshing: boolean
  errorMessage: string | null
  loadMoreError: string | null
}

export function normalizeRankingBoard(raw: unknown): RankingBoardId {
  const value = typeof raw === 'string' ? raw.trim() : ''
  return RANKING_BOARD_IDS.has(value as RankingBoardId) ? (value as RankingBoardId) : 'popular'
}

export function useRankingPage(
  services: NativeServices,
  navigate: (to: string | { path: string; query?: Record<string, string> }) => void,
  initialBoard: RankingBoardId = 'popular',
) {
  const blocklistStore = useBlocklistStore()
  const mediaStore = useMediaStore()
  const queueStore = useQueueStore()

  const activeBoard = ref<RankingBoardId>(initialBoard)
  const buckets = reactive<Record<string, BoardBucket>>({})
  const tokens: Record<string, number> = {}

  for (const board of RANKING_BOARDS) {
    buckets[board.id] = createBucket()
    tokens[board.id] = 0
  }

  function bucketOf(board: RankingBoardId): BoardBucket {
    return buckets[board] ?? (buckets[board] = createBucket())
  }

  async function requestBoard(
    board: RankingBoardId,
    options: { append?: boolean; refresh?: boolean } = {},
  ) {
    const bucket = bucketOf(board)
    const append = Boolean(options.append)
    const refresh = Boolean(options.refresh)
    if (append && (bucket.loadingMore || !bucket.hasMore || bucket.status === 'loading')) return

    const nextPage = append ? Math.max(1, bucket.page) + 1 : 1
    const token = (tokens[board] = (tokens[board] ?? 0) + 1)
    bucket.error = null
    bucket.loadMoreError = null

    if (append) {
      bucket.loadingMore = true
    } else if (refresh && bucket.items.length > 0) {
      bucket.refreshing = true
    } else {
      bucket.status = 'loading'
      bucket.items = []
      bucket.page = 0
      bucket.hasMore = false
    }

    try {
      const result = await services.feed.ranking(board, nextPage)
      if (token !== tokens[board]) return
      bucket.loaded = true
      if (append) {
        const seen = new Set(bucket.items.map((item) => item.videoId))
        bucket.items = [...bucket.items, ...result.items.filter((item) => !seen.has(item.videoId))]
      } else {
        bucket.items = [...result.items]
      }
      bucket.page = result.page
      bucket.hasMore = result.hasMore
      bucket.chartLabel = result.chartLabel ?? ''
      bucket.status = bucket.items.length > 0 ? 'ready' : 'empty'
    } catch {
      if (token !== tokens[board]) return
      const msg = '排行榜加载失败，请重试'
      if (append && bucket.items.length > 0) {
        bucket.loadMoreError = msg
      } else {
        bucket.error = msg
        if (bucket.items.length === 0) bucket.status = 'error'
      }
    } finally {
      if (token === tokens[board]) {
        bucket.loadingMore = false
        bucket.refreshing = false
      }
    }
  }

  const actions = {
    async ensureLoaded(board?: RankingBoardId) {
      const target = board ?? activeBoard.value
      activeBoard.value = target
      const bucket = bucketOf(target)
      if (bucket.loaded && bucket.items.length > 0) return
      if (bucket.status === 'loading') return
      await requestBoard(target)
    },
    async selectBoard(board: RankingBoardId) {
      if (activeBoard.value === board) return
      activeBoard.value = board
      const bucket = bucketOf(board)
      if (!bucket.loaded && bucket.status !== 'loading') {
        await requestBoard(board)
      }
    },
    async refresh() {
      await requestBoard(activeBoard.value, { refresh: true })
    },
    async loadMore() {
      await requestBoard(activeBoard.value, { append: true })
    },
    async retry() {
      const bucket = bucketOf(activeBoard.value)
      await requestBoard(activeBoard.value, { refresh: bucket.items.length > 0 })
    },
    openVideo(videoId: string) {
      const bucket = bucketOf(activeBoard.value)
      const found = bucket.items.find((item) => item.videoId === videoId)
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
    playChart() {
      const bucket = bucketOf(activeBoard.value)
      const visible = bucket.items.filter((item) => !blocklistStore.isVideoBlocked(item))
      if (visible.length === 0) return
      const queueItems: QueueItem[] = visible.map((video) => ({
        videoId: video.videoId,
        partId: `${video.videoId}-part-1`,
        title: video.title,
        authorName: video.authorName,
        coverId: video.coverId,
        durationMs: video.durationMs,
      }))
      queueStore.setQueue(queueItems, 0)
      const first = visible[0]!
      mediaStore.remember({
        mediaKey: first.videoId,
        title: first.title,
        authorName: first.authorName,
        coverUrl: first.coverId,
      })
      navigate(`/video/${encodeURIComponent(first.videoId)}`)
    },
  }

  const vm = computed<RankingPageViewModel>(() => {
    const board = activeBoard.value
    const bucket = bucketOf(board)
    const meta = RANKING_BOARDS.find((item) => item.id === board) ?? RANKING_BOARDS[0]!
    const filtered = bucket.items.filter((video) => !blocklistStore.isVideoBlocked(video))
    const items: RankingVideoItemView[] = filtered.map((video, index) => ({
      videoId: video.videoId,
      bvid: video.bvid,
      aid: video.aid,
      title: video.title,
      authorName: video.authorName,
      authorId: video.authorId ?? undefined,
      coverUrl: video.coverId,
      durationLabel: formatDuration(video.durationMs),
      durationMs: video.durationMs,
      playCountLabel: formatCount(video.plays),
      danmakuLabel: typeof video.danmakuCount === 'number' && video.danmakuCount > 0 ? formatCount(video.danmakuCount) : undefined,
      editorialNote: video.editorialNote?.trim() || undefined,
      rank: index + 1,
    }))

    return {
      activeBoard: board,
      activeBoardLabel: meta.label,
      chartLabel: bucket.chartLabel,
      status: bucket.status,
      items,
      hasMore: bucket.hasMore,
      loadingMore: bucket.loadingMore,
      refreshing: bucket.refreshing,
      errorMessage: bucket.error,
      loadMoreError: bucket.loadMoreError,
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
