import { computed, getCurrentInstance, ref, watch } from 'vue'
import type { NativeServices } from '@/services/NativeServices'
import { useFeedStore } from '@/stores/feed'
import { useSettingsStore } from '@/stores/settings'
import { AppError } from '@/types/app'
import { FEED_CATEGORIES, type FeedCategory } from '@/types/feed'
import type { HomePageViewModel, HomeVideoView } from '@/pages/home/types'

export function useHomePage(services: NativeServices, navigate: (path: string) => void) {
  const store = useFeedStore()
  const settingsStore = useSettingsStore()
  const refreshingCategory = ref<FeedCategory | null>(null)
  const loadingMoreCategory = ref<FeedCategory | null>(null)
  const inlineError = ref<string | null>(null)
  const loadMoreError = ref<string | null>(null)
  const inFlight = new Set<FeedCategory>()
  const tokens = new Map<FeedCategory, number>()

  function nextToken(category: FeedCategory): number {
    const token = (tokens.get(category) ?? 0) + 1
    tokens.set(category, token)
    return token
  }

  function resolveActiveCategory(): FeedCategory {
    return settingsStore.settings.showHomeCategories ? store.activeCategory : 'rcmd'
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
      store.complete(category, result, mode === 'append')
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
      inFlight.delete(category)
      if (refreshingCategory.value === category) refreshingCategory.value = null
      if (loadingMoreCategory.value === category) loadingMoreCategory.value = null
    }
  }

  const actions = {
    async ensureLoaded(category: FeedCategory = resolveActiveCategory()) {
      const bucket = store.bucket(category)
      if (bucket.status === 'idle' || (bucket.status === 'error' && bucket.items.length === 0)) {
        await requestFeed(category, 1, Math.max(1, bucket.freshIdx || 1), 'initial')
      }
    },
    async selectCategory(category: FeedCategory) {
      store.setCategory(category)
      inlineError.value = null
      loadMoreError.value = null
      await actions.ensureLoaded(category)
    },
    async refresh() {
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
      const category = resolveActiveCategory()
      const bucket = store.bucket(category)
      await requestFeed(category, 1, Math.max(1, bucket.freshIdx || 1), bucket.items.length > 0 ? 'refresh' : 'initial')
    },
    openVideo(videoId: string) {
      navigate(`/video/${videoId}`)
    },
  }

  if (getCurrentInstance()) {
    watch(
      () => settingsStore.settings.showHomeCategories,
      (visible) => {
        if (!visible && store.activeCategory !== 'rcmd') {
          store.setCategory('rcmd')
          void actions.ensureLoaded('rcmd')
        }
      },
    )
  }

  const vm = computed<HomePageViewModel>(() => {
    const category = resolveActiveCategory()
    const bucket = store.bucket(category)
    const videos: HomeVideoView[] = bucket.items.map((video) => ({
      videoId: video.videoId,
      title: video.title,
      authorName: video.authorName,
      authorId: video.authorId ?? undefined,
      coverUrl: video.coverId,
      durationLabel: formatDuration(video.durationMs),
      playCountLabel: formatCount(video.plays),
      danmakuLabel: typeof video.danmakuCount === 'number' && video.danmakuCount > 0 ? formatCount(video.danmakuCount) : undefined,
      rcmdReason: video.rcmdReason ?? undefined,
    }))
    return {
      activeCategory: category,
      categories: FEED_CATEGORIES,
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
