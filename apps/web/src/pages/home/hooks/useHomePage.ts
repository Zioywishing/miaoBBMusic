import { computed, getCurrentInstance, onBeforeUnmount, onDeactivated, ref, toRaw, watch } from 'vue'
import type { NativeServices } from '@/services/NativeServices'
import { useBlocklistStore } from '@/stores/blocklist'
import { useFeedStore } from '@/stores/feed'
import { useMediaStore } from '@/stores/media'
import { useQueueStore } from '@/stores/queue'
import { useSettingsStore } from '@/stores/settings'
import { AppError, type VideoCardModel } from '@/types/app'
import { CHART_SUBCATEGORIES, FEED_CATEGORIES, type ChartFeedCategory, type FeedCategory, type FeedPageModel } from '@/types/feed'
import type { HomePageViewModel, HomeVideoView } from '@/pages/home/types'

const APPEND_CHUNK_SIZE = 2
const APPEND_IDLE_MIN_MS = 8
const APPEND_IDLE_TIMEOUT_MS = 120
const APPEND_FALLBACK_DELAY_MS = 32

export function useHomePage(services: NativeServices, navigate: (path: string) => void) {
  const store = useFeedStore()
  const blocklistStore = useBlocklistStore()
  const settingsStore = useSettingsStore()
  const queueStore = useQueueStore()
  const mediaStore = useMediaStore()
  const queryCategory = ref<FeedCategory | null>(null)
  const refreshingCategory = ref<FeedCategory | null>(null)
  const loadingMoreCategory = ref<FeedCategory | null>(null)
  const inlineError = ref<string | null>(null)
  const loadMoreError = ref<string | null>(null)
  const inFlight = new Set<FeedCategory>()
  const tokens = new Map<FeedCategory, number>()

  let appendIdleId: number | null = null
  let appendTimerId: ReturnType<typeof setTimeout> | null = null
  let appendCategory: FeedCategory | null = null
  let appendResolve: (() => void) | null = null

  function nextToken(category: FeedCategory): number {
    const token = (tokens.get(category) ?? 0) + 1
    tokens.set(category, token)
    return token
  }

  function scheduleIdleChunk(callback: (deadline?: IdleDeadline) => void) {
    if (typeof requestIdleCallback === 'function') {
      appendIdleId = requestIdleCallback(
        (deadline) => {
          appendIdleId = null
          callback(deadline)
        },
        { timeout: APPEND_IDLE_TIMEOUT_MS },
      )
    } else {
      appendTimerId = setTimeout(() => {
        appendTimerId = null
        callback(undefined)
      }, APPEND_FALLBACK_DELAY_MS)
    }
  }

  function cancelPendingAppend(invalidateCategory = true) {
    if (appendIdleId !== null && typeof cancelIdleCallback === 'function') {
      cancelIdleCallback(appendIdleId)
    }
    appendIdleId = null
    if (appendTimerId !== null) {
      clearTimeout(appendTimerId)
    }
    appendTimerId = null
    const category = appendCategory
    appendCategory = null
    if (category) {
      if (invalidateCategory) nextToken(category)
      inFlight.delete(category)
      if (loadingMoreCategory.value === category) loadingMoreCategory.value = null
    }
    const done = appendResolve
    appendResolve = null
    done?.()
  }

  function appendInChunks(
    category: FeedCategory,
    token: number,
    result: FeedPageModel,
    uniqueIncoming: VideoCardModel[],
  ): Promise<void> {
    if (uniqueIncoming.length <= APPEND_CHUNK_SIZE) {
      store.complete(category, { ...result, items: uniqueIncoming }, true)
      return Promise.resolve()
    }
    cancelPendingAppend(false)
    return new Promise<void>((resolve) => {
      let offset = 0
      appendCategory = category
      appendResolve = resolve

      const flushChunk = (deadline?: IdleDeadline) => {
        if (tokens.get(category) !== token) {
          if (appendCategory === category) appendCategory = null
          const done = appendResolve
          appendResolve = null
          done?.()
          return
        }
        if (deadline && !deadline.didTimeout && deadline.timeRemaining() < APPEND_IDLE_MIN_MS) {
          scheduleIdleChunk(flushChunk)
          return
        }
        const slice = uniqueIncoming.slice(offset, offset + APPEND_CHUNK_SIZE)
        offset += slice.length
        store.complete(category, { ...result, items: slice }, true)
        if (offset < uniqueIncoming.length) {
          scheduleIdleChunk(flushChunk)
        } else {
          if (appendCategory === category) appendCategory = null
          const done = appendResolve
          appendResolve = null
          done?.()
        }
      }

      scheduleIdleChunk(flushChunk)
    })
  }

  const ALL_CATEGORIES = new Set<FeedCategory>([
    'rcmd',
    'popular',
    'weekly',
    'rank_music',
    'rank_cover',
    'music',
    'cover',
    'performance',
    'live',
  ])

  function isValidFeedCategory(value: unknown): value is FeedCategory {
    return typeof value === 'string' && ALL_CATEGORIES.has(value as FeedCategory)
  }

  function isChartCategory(value: FeedCategory): value is ChartFeedCategory {
    return value === 'popular' || value === 'weekly' || value === 'rank_music' || value === 'rank_cover'
  }

  function preferredSavedCategory(): FeedCategory {
    const saved = settingsStore.settings.lastFeedCategory
    return isValidFeedCategory(saved) ? saved : 'rcmd'
  }

  function resolveActiveCategory(): FeedCategory {
    if (queryCategory.value) return queryCategory.value
    return settingsStore.settings.showHomeCategories ? store.activeCategory : 'rcmd'
  }

  // Restore saved category immediately when Home categories are opt-in enabled (Law 5: default stays 'rcmd')
  if (settingsStore.settings.showHomeCategories) {
    const saved = preferredSavedCategory()
    if (store.activeCategory !== saved) {
      store.setCategory(saved)
    }
  }

  async function requestFeed(category: FeedCategory, page: number, freshIdx: number, mode: 'initial' | 'refresh' | 'append') {
    if (inFlight.has(category)) return
    const bucket = store.bucket(category)
    const token = nextToken(category)
    inFlight.add(category)
    inlineError.value = null
    if (mode !== 'append') loadMoreError.value = null

    if (mode === 'initial' || (mode === 'refresh' && bucket.items.length === 0)) {
      store.begin(category, false)
    }
    if (mode === 'refresh') refreshingCategory.value = category
    if (mode === 'append') {
      loadMoreError.value = null
      loadingMoreCategory.value = category
    }

    try {
      const result = await services.feed.recommended(category, page, freshIdx)
      if (tokens.get(category) !== token) return
      if (mode === 'append') {
        const existingIds = new Set(store.bucket(category).items.map((item) => item.videoId))
        const uniqueIncoming: VideoCardModel[] = []
        for (const item of result.items) {
          if (!existingIds.has(item.videoId)) {
            existingIds.add(item.videoId)
            uniqueIncoming.push(item)
          }
        }
        await appendInChunks(category, token, result, uniqueIncoming)
      } else {
        store.complete(category, result, false)
      }
    } catch (error) {
      if (tokens.get(category) !== token) return
      const appError = error instanceof AppError ? error : new AppError('UNEXPECTED_ERROR', true)
      const text = appError.message && appError.message !== appError.code
        ? appError.message
        : '暂时无法加载推荐内容，请重试'
      if (mode === 'append' && store.bucket(category).items.length > 0) {
        loadMoreError.value = text
      } else if (store.bucket(category).items.length > 0) {
        inlineError.value = text
      } else {
        store.fail(category, text)
      }
    } finally {
      if (tokens.get(category) === token) {
        inFlight.delete(category)
        if (refreshingCategory.value === category) refreshingCategory.value = null
        if (loadingMoreCategory.value === category) loadingMoreCategory.value = null
      }
    }
  }

  const actions = {
    async ensureLoaded(category: FeedCategory = resolveActiveCategory()) {
      const bucket = store.bucket(category)
      if (bucket.status === 'idle' || (bucket.status === 'error' && bucket.items.length === 0)) {
        await requestFeed(category, 1, Math.max(1, bucket.freshIdx || 1), 'initial')
      }
    },
    async applyRouteCategory(rawCategory: unknown) {
      if (isValidFeedCategory(rawCategory)) {
        queryCategory.value = rawCategory
        store.setCategory(rawCategory)
        inlineError.value = null
        loadMoreError.value = null
        await actions.ensureLoaded(rawCategory)
        return
      }
      if (queryCategory.value !== null) {
        queryCategory.value = null
        const fallback = settingsStore.settings.showHomeCategories ? preferredSavedCategory() : 'rcmd'
        store.setCategory(fallback)
        await actions.ensureLoaded(fallback)
      }
    },
    async exitChartView() {
      queryCategory.value = null
      store.setCategory('rcmd')
      inlineError.value = null
      loadMoreError.value = null
      await actions.ensureLoaded('rcmd')
    },
    async selectCategory(category: FeedCategory) {
      cancelPendingAppend(true)
      const keepCategoriesVisible = settingsStore.settings.showHomeCategories
      if (queryCategory.value !== null) {
        queryCategory.value = category === 'rcmd' ? null : category
      }
      store.setCategory(category)
      if (keepCategoriesVisible) {
        settingsStore.patch({ lastFeedCategory: category })
      }
      const persist =
        keepCategoriesVisible && typeof services.settings?.update === 'function'
          ? services.settings
              .update({ lastFeedCategory: category })
              .then(() => {
                if (keepCategoriesVisible && !settingsStore.settings.showHomeCategories) {
                  settingsStore.setSwitch('showHomeCategories', true)
                }
              })
              .catch(() => undefined)
          : null
      inlineError.value = null
      loadMoreError.value = null
      await actions.ensureLoaded(category)
      if (persist) await persist
    },
    playChart() {
      const category = resolveActiveCategory()
      const items = store.bucket(category).items.slice(0, 20)
      if (!items.length) return
      const queueItems = items.map((video) => ({
        videoId: video.videoId,
        partId: '',
        title: video.title,
        authorName: video.authorName,
        authorId: video.authorId ?? undefined,
        coverId: video.coverId,
        durationMs: video.durationMs,
      }))
      queueStore.setQueue(queueItems, 0)
      const first = items[0]!
      mediaStore.remember({
        mediaKey: first.videoId,
        title: first.title,
        authorName: first.authorName,
        coverUrl: first.coverId,
      })
      navigate(`/video/${encodeURIComponent(first.videoId)}`)
    },
    async refresh() {
      cancelPendingAppend(true)
      const category = resolveActiveCategory()
      const bucket = store.bucket(category)
      const nextFreshIdx = Math.max(1, bucket.freshIdx || 1) + 1
      await requestFeed(category, 1, nextFreshIdx, 'refresh')
    },
    async loadMore() {
      const category = resolveActiveCategory()
      const bucket = store.bucket(category)
      if (!bucket.hasMore || bucket.status === 'loading' || inFlight.has(category)) return
      const nextPage = Math.max(1, bucket.page || 1) + 1
      await requestFeed(category, nextPage, Math.max(1, bucket.freshIdx || 1), 'append')
    },
    async retry() {
      cancelPendingAppend(true)
      const category = resolveActiveCategory()
      const bucket = store.bucket(category)
      await requestFeed(category, 1, Math.max(1, bucket.freshIdx || 1), bucket.items.length > 0 ? 'refresh' : 'initial')
    },
    openVideo(videoId: string) {
      navigate(`/video/${videoId}`)
    },
  }

  if (getCurrentInstance()) {
    onDeactivated(() => cancelPendingAppend(true))
    onBeforeUnmount(() => cancelPendingAppend(true))
    watch(
      () => settingsStore.settings.showHomeCategories,
      (visible) => {
        if (!visible) {
          if (store.activeCategory !== 'rcmd') {
            cancelPendingAppend(true)
            store.setCategory('rcmd')
            void actions.ensureLoaded('rcmd')
          }
        } else {
          const saved = preferredSavedCategory()
          if (store.activeCategory !== saved) {
            cancelPendingAppend(true)
            store.setCategory(saved)
            void actions.ensureLoaded(saved)
          }
        }
      },
    )
    watch(
      () => settingsStore.settings.lastFeedCategory,
      (saved) => {
        if (!settingsStore.settings.showHomeCategories || !isValidFeedCategory(saved)) return
        if (store.activeCategory !== saved) {
          cancelPendingAppend(true)
          store.setCategory(saved)
          void actions.ensureLoaded(saved)
        }
      },
    )
  }

  const videoViewCache = new WeakMap<VideoCardModel, HomeVideoView>()

  function mapVideoView(video: VideoCardModel): HomeVideoView {
    const raw = toRaw(video)
    const cached = videoViewCache.get(raw)
    if (cached && cached.coverUrl === video.coverId && cached.title === video.title) {
      return cached
    }
    const mapped: HomeVideoView = {
      videoId: video.videoId,
      title: video.title,
      authorName: video.authorName,
      authorId: video.authorId ?? undefined,
      coverUrl: video.coverId,
      durationLabel: formatDuration(video.durationMs),
      playCountLabel: formatCount(video.plays),
      danmakuLabel:
        typeof video.danmakuCount === 'number' && video.danmakuCount > 0
          ? formatCount(video.danmakuCount)
          : undefined,
      rcmdReason: video.rcmdReason ?? undefined,
    }
    videoViewCache.set(raw, mapped)
    return mapped
  }

  const vm = computed<HomePageViewModel>(() => {
    const category = resolveActiveCategory()
    const bucket = store.bucket(category)
    const videos: HomeVideoView[] = bucket.items
      .filter((item) => !blocklistStore.isVideoBlocked(item))
      .map(mapVideoView)
    const chartMode = isChartCategory(category)
    return {
      activeCategory: category,
      activePrimaryCategory: chartMode ? 'popular' : category,
      categories: FEED_CATEGORIES,
      chartMode,
      chartSubcategories: CHART_SUBCATEGORIES,
      chartLabel: bucket.chartLabel,
      showHomeCategories: settingsStore.settings.showHomeCategories,
      status: bucket.status,
      videos,
      hasMore: bucket.hasMore,
      refreshing: refreshingCategory.value === category,
      loadingMore: loadingMoreCategory.value === category,
      errorMessage: inlineError.value ?? bucket.error,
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
