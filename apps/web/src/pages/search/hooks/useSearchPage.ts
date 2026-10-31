import { computed, getCurrentInstance, onActivated, onDeactivated, onBeforeUnmount, ref, type ComponentPublicInstance } from 'vue'
import type { NativeServices } from '@/services/NativeServices'
import { AppError } from '@/types/app'
import { useCatalogStore } from '@/stores/catalog'

export function useSearchPage(services: NativeServices, navigate: (path: string) => void) {
  const store = useCatalogStore()
  const query = ref(store.keyword)
  let observer: IntersectionObserver | null = null
  let visibilityCheck = 0
  let trigger: Element | null = null
  let active = true

  function disconnect() { observer?.disconnect(); observer = null; window.clearTimeout(visibilityCheck) }

  async function run(append: boolean) {
    if (store.status === 'loading') return
    const keyword = query.value.trim()
    if (!keyword) return
    store.begin(keyword, append)
    try {
      const result = await services.catalog.search({ keyword, cursor: append ? store.nextCursor : '' })
      store.complete(result.videos, result.nextCursor, result.total, append)
    } catch (error) {
      const appError = error instanceof AppError ? error : new AppError('UNEXPECTED_ERROR', false)
      store.fail(appError.code, appError.canRetry)
    }
  }

  const actions = {
    setQuery(value: string) {
      query.value = value
    },
    search: () => run(false),
    loadMore: () => store.nextCursor ? run(true) : Promise.resolve(),
    openVideo(videoId: string) {
      navigate(`/video/${videoId}`)
    },
    retry: () => run(false),
    setLoadMoreTrigger(element: Element | ComponentPublicInstance | null) {
      disconnect()
      trigger = element instanceof Element ? element : null
      if (!trigger || !active) return
      observer = new IntersectionObserver((entries) => {
        if (active && entries.some((entry) => entry.isIntersecting) && store.nextCursor && store.status === 'ready') {
          void run(true)
        }
      }, { rootMargin: '360px 0px' })
      observer.observe(trigger)
      visibilityCheck = window.setTimeout(() => {
        const bounds = trigger?.getBoundingClientRect()
        if (active && bounds && bounds.top <= window.innerHeight + 360 && bounds.bottom >= -360 && store.nextCursor && store.status === 'ready') {
          void run(true)
        }
      })
    },
  }

  if (getCurrentInstance()) {
    onActivated(() => { active = true; actions.setLoadMoreTrigger(trigger) })
    onDeactivated(() => { active = false; disconnect() })
    onBeforeUnmount(disconnect)
  }

  const vm = computed(() => ({
    query: query.value,
    status: store.status,
    videos: store.videos.map((video) => ({
      videoId: video.videoId,
      title: video.title,
      authorName: video.authorName,
      coverUrl: video.coverId,
      durationLabel: formatDuration(video.durationMs),
      playCountLabel: video.plays >= 10_000 ? `${(video.plays / 10_000).toFixed(1)}万` : String(video.plays),
      tone: video.tone,
    })),
    totalLabel: store.total ? `${store.total} 个结果` : '',
    hasMore: Boolean(store.nextCursor),
    errorCode: store.errorCode,
    canRetry: store.canRetry,
  }))

  return { vm, actions }
}

function formatDuration(value: number): string {
  const minutes = Math.floor(value / 60_000)
  return `${String(minutes).padStart(2, '0')}:${String(Math.floor(value % 60_000 / 1_000)).padStart(2, '0')}`
}
