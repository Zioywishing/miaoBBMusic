import { computed, reactive, ref } from 'vue'
import type { NativeServices } from '@/services/NativeServices'
import { useAuthStore } from '@/stores/auth'
import { useBlocklistStore } from '@/stores/blocklist'
import { AppError } from '@/types/app'
import type { LiveParentArea, LiveRoomSummary, LiveSubArea } from '@/types/live'

export type LiveHubTab = 'followed' | 'popular'
export type LiveHubStatus = 'idle' | 'loading' | 'ready' | 'empty' | 'error'

const MAX_AREA_CACHE = 24
const DEFAULT_BUCKET_KEY = '0:0'
const ALL_AREA_OPTION: LiveParentArea = { id: 0, name: '全部', subAreas: [] }

interface LiveBucket {
  status: LiveHubStatus
  items: LiveRoomSummary[]
  page: number
  hasMore: boolean
  loadingMore: boolean
  refreshing: boolean
  error: string | null
  loadMoreError: string | null
  loaded: boolean
  token: number
}

function createBucket(): LiveBucket {
  return {
    status: 'idle',
    items: [],
    page: 0,
    hasMore: false,
    loadingMore: false,
    refreshing: false,
    error: null,
    loadMoreError: null,
    loaded: false,
    token: 0,
  }
}

function normalizeAreaId(value: number): number {
  return Math.max(0, Math.trunc(Number(value) || 0))
}

export function makeLiveAreaBucketKey(parentAreaId: number, subAreaId = 0): string {
  const parent = normalizeAreaId(parentAreaId)
  const sub = parent > 0 ? normalizeAreaId(subAreaId) : 0
  return `${parent}:${sub}`
}

export interface LiveRoomCardView {
  roomId: number
  uid: string
  title: string
  uname: string
  coverUrl: string
  onlineLabel: string
  areaName: string
}

export interface LivePageViewModel {
  loggedIn: boolean
  activeTab: LiveHubTab
  requiresLogin: boolean
  areas: LiveParentArea[]
  activeAreaId: number
  activeSubAreaId: number
  activeSubAreas: LiveSubArea[]
  status: LiveHubStatus
  rooms: LiveRoomCardView[]
  hasMore: boolean
  loadingMore: boolean
  refreshing: boolean
  errorMessage: string | null
  loadMoreError: string | null
}

export function useLivePage(
  services: NativeServices,
  navigate: (to: string) => void,
) {
  const authStore = useAuthStore()
  const blocklistStore = useBlocklistStore()

  const activeTab = ref<LiveHubTab>(authStore.status === 'authenticated' ? 'followed' : 'popular')
  const followedAuthRequired = ref(false)
  const followedBucket = reactive<LiveBucket>(createBucket())

  const areas = ref<LiveParentArea[]>([])
  const areasLoaded = ref(false)
  let areasInFlight: Promise<void> | null = null
  const activeAreaId = ref<number>(0)
  const activeSubAreaId = ref<number>(0)
  const areaBuckets = reactive<Record<string, LiveBucket>>({
    [DEFAULT_BUCKET_KEY]: createBucket(),
  })
  const areaOrder: string[] = [DEFAULT_BUCKET_KEY]
  let popularRequestVersion = 0

  function touchAreaOrder(key: string) {
    const idx = areaOrder.indexOf(key)
    if (idx >= 0) areaOrder.splice(idx, 1)
    areaOrder.push(key)
  }

  function getAreaBucket(parentAreaId: number, subAreaId = 0): LiveBucket {
    const key = makeLiveAreaBucketKey(parentAreaId, subAreaId)
    const activeKey = makeLiveAreaBucketKey(activeAreaId.value, activeSubAreaId.value)
    touchAreaOrder(key)
    let bucket = areaBuckets[key]
    if (!bucket) {
      bucket = createBucket()
      areaBuckets[key] = bucket
      while (areaOrder.length > MAX_AREA_CACHE) {
        const candidate = areaOrder.find(
          (entry) => entry !== DEFAULT_BUCKET_KEY && entry !== activeKey && entry !== key,
        )
        if (candidate === undefined) break
        const removeIdx = areaOrder.indexOf(candidate)
        if (removeIdx >= 0) areaOrder.splice(removeIdx, 1)
        delete areaBuckets[candidate]
      }
    }
    return bucket
  }

  function ensureAreasLoaded(): Promise<void> {
    if (areasLoaded.value) return Promise.resolve()
    if (areasInFlight) return areasInFlight
    if (typeof services.live.areas !== 'function') return Promise.resolve()

    const request = services.live.areas()
      .then((list) => {
        const valid: LiveParentArea[] = (list ?? [])
          .filter((item) => item && item.id > 0 && item.name.trim().length > 0)
          .map((item) => ({
            id: item.id,
            name: item.name.trim(),
            subAreas: (item.subAreas ?? [])
              .filter((sub) => sub && sub.id > 0 && sub.name.trim().length > 0)
              .map((sub) => ({
                id: sub.id,
                parentId: sub.parentId || item.id,
                name: sub.name.trim(),
                hot: Boolean(sub.hot),
              })),
          }))
        if (valid.length > 0) {
          areas.value = [ALL_AREA_OPTION, ...valid]
        } else {
          areas.value = []
        }
        areasLoaded.value = true
      })
      .catch(() => {
        areas.value = []
      })
      .finally(() => {
        if (areasInFlight === request) areasInFlight = null
      })

    areasInFlight = request
    return request
  }

  function resolveValidSubAreaId(parentId: number, subId: number): number {
    if (parentId <= 0 || subId <= 0) return 0
    if (!areasLoaded.value || areas.value.length === 0) return subId
    const parent = areas.value.find((area) => area.id === parentId)
    if (!parent) return 0
    return parent.subAreas?.some((sub) => sub.id === subId) ? subId : 0
  }

  async function requestFollowed(options: { append?: boolean; refresh?: boolean } = {}) {
    const bucket = followedBucket
    if (authStore.status !== 'authenticated') {
      followedAuthRequired.value = true
      bucket.status = 'idle'
      bucket.items = []
      bucket.loaded = false
      return
    }

    const append = Boolean(options.append)
    const refresh = Boolean(options.refresh)
    if (append && (bucket.loadingMore || !bucket.hasMore || bucket.status === 'loading')) return

    const token = ++bucket.token
    const nextPage = append ? Math.max(1, bucket.page) + 1 : 1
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
      const result = await services.live.followed(nextPage)
      if (token !== bucket.token) return
      followedAuthRequired.value = false
      bucket.loaded = true
      if (append) {
        const seen = new Set(bucket.items.map((item) => item.roomId))
        bucket.items = [...bucket.items, ...result.items.filter((item) => !seen.has(item.roomId))]
      } else {
        bucket.items = [...result.items]
      }
      bucket.page = result.page
      bucket.hasMore = result.hasMore
      bucket.status = bucket.items.length > 0 ? 'ready' : 'empty'
    } catch (error) {
      if (token !== bucket.token) return
      const appError = error instanceof AppError ? error : new AppError('UNEXPECTED_ERROR', true)
      if (appError.code === 'AUTH_REQUIRED') {
        followedAuthRequired.value = true
        bucket.status = 'idle'
        return
      }
      const message = '直播列表加载失败，请重试'
      if (append && bucket.items.length > 0) {
        bucket.loadMoreError = message
      } else {
        bucket.error = message
        if (bucket.items.length === 0) bucket.status = 'error'
      }
    } finally {
      if (token === bucket.token) {
        bucket.loadingMore = false
        bucket.refreshing = false
      }
    }
  }

  async function requestPopularArea(
    parentAreaId: number,
    subAreaId = 0,
    options: { append?: boolean; refresh?: boolean } = {},
  ) {
    const parentId = normalizeAreaId(parentAreaId)
    const subId = parentId > 0 ? normalizeAreaId(subAreaId) : 0
    const bucket = getAreaBucket(parentId, subId)
    const append = Boolean(options.append)
    const refresh = Boolean(options.refresh)
    if (append && (bucket.loadingMore || !bucket.hasMore || bucket.status === 'loading')) return

    const version = ++popularRequestVersion
    const token = ++bucket.token
    const nextPage = append ? Math.max(1, bucket.page) + 1 : 1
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
      const result = await services.live.popular({
        page: nextPage,
        parentAreaId: parentId,
        ...(subId > 0 ? { areaId: subId } : {}),
      })
      if (token !== bucket.token || version !== popularRequestVersion) return
      bucket.loaded = true
      if (append) {
        const seen = new Set(bucket.items.map((item) => item.roomId))
        bucket.items = [...bucket.items, ...result.items.filter((item) => !seen.has(item.roomId))]
      } else {
        bucket.items = [...result.items]
      }
      bucket.page = result.page
      bucket.hasMore = result.hasMore
      bucket.status = bucket.items.length > 0 ? 'ready' : 'empty'
    } catch {
      if (token !== bucket.token || version !== popularRequestVersion) return
      const message = '直播列表加载失败，请重试'
      if (append && bucket.items.length > 0) {
        bucket.loadMoreError = message
      } else {
        bucket.error = message
        if (bucket.items.length === 0) bucket.status = 'error'
      }
    } finally {
      if (token === bucket.token) {
        bucket.loadingMore = false
        bucket.refreshing = false
        if (version !== popularRequestVersion && bucket.status === 'loading') {
          bucket.status = bucket.loaded ? (bucket.items.length > 0 ? 'ready' : 'empty') : 'idle'
        }
      }
    }
  }

  const actions = {
    async ensureLoaded() {
      const tab = activeTab.value
      if (tab === 'followed') {
        if (authStore.status !== 'authenticated') {
          followedAuthRequired.value = true
          return
        }
        if (followedBucket.loaded && followedBucket.items.length > 0) return
        if (followedBucket.status === 'loading') return
        await requestFollowed()
        return
      }
      const parentId = activeAreaId.value
      const subId = parentId > 0 ? activeSubAreaId.value : 0
      const bucket = getAreaBucket(parentId, subId)
      const tasks: Promise<void>[] = [ensureAreasLoaded()]
      if (!(bucket.loaded && bucket.items.length > 0) && bucket.status !== 'loading') {
        tasks.push(requestPopularArea(parentId, subId))
      }
      await Promise.all(tasks)
    },
    async selectTab(tab: LiveHubTab) {
      if (activeTab.value === tab) return
      activeTab.value = tab
      if (tab === 'followed') {
        if (!followedBucket.loaded && followedBucket.status !== 'loading') {
          await requestFollowed()
        }
        return
      }
      const parentId = activeAreaId.value
      const subId = parentId > 0 ? activeSubAreaId.value : 0
      const bucket = getAreaBucket(parentId, subId)
      const tasks: Promise<void>[] = [ensureAreasLoaded()]
      if (!bucket.loaded && bucket.status !== 'loading') {
        tasks.push(requestPopularArea(parentId, subId))
      }
      await Promise.all(tasks)
    },
    async selectArea(areaId: number) {
      const normalized = normalizeAreaId(areaId)
      activeTab.value = 'popular'
      const changed = activeAreaId.value !== normalized || activeSubAreaId.value !== 0
      activeAreaId.value = normalized
      activeSubAreaId.value = 0
      const bucket = getAreaBucket(normalized, 0)
      if (!changed && bucket.loaded && bucket.status !== 'error') return
      if (bucket.loaded && bucket.status !== 'error') {
        popularRequestVersion += 1
        return
      }
      await requestPopularArea(normalized, 0)
    },
    async selectSubArea(subAreaId: number) {
      const parentId = activeAreaId.value
      if (parentId <= 0) return
      const normalized = resolveValidSubAreaId(parentId, normalizeAreaId(subAreaId))
      activeTab.value = 'popular'
      const changed = activeSubAreaId.value !== normalized
      activeSubAreaId.value = normalized
      const bucket = getAreaBucket(parentId, normalized)
      if (!changed && bucket.loaded && bucket.status !== 'error') return
      if (bucket.loaded && bucket.status !== 'error') {
        popularRequestVersion += 1
        return
      }
      await requestPopularArea(parentId, normalized)
    },
    async applyAreaSelection(parentAreaId: number, subAreaId = 0) {
      const parentId = normalizeAreaId(parentAreaId)
      const rawSubId = parentId > 0 ? normalizeAreaId(subAreaId) : 0
      const initialSubId = resolveValidSubAreaId(parentId, rawSubId)
      activeTab.value = 'popular'
      const changed = activeAreaId.value !== parentId || activeSubAreaId.value !== initialSubId
      activeAreaId.value = parentId
      activeSubAreaId.value = initialSubId

      const bucket = getAreaBucket(parentId, initialSubId)
      const areasTask = ensureAreasLoaded()
      let popularTask: Promise<void> = Promise.resolve()
      if (changed || !bucket.loaded || bucket.status === 'error') {
        if (bucket.loaded && bucket.status !== 'error') {
          popularRequestVersion += 1
        } else {
          popularTask = requestPopularArea(parentId, initialSubId)
        }
      }

      await areasTask
      if (
        activeTab.value === 'popular'
        && activeAreaId.value === parentId
        && activeSubAreaId.value === initialSubId
        && initialSubId > 0
      ) {
        const validatedSubId = resolveValidSubAreaId(parentId, initialSubId)
        if (validatedSubId !== initialSubId) {
          activeSubAreaId.value = validatedSubId
          const fallbackBucket = getAreaBucket(parentId, validatedSubId)
          if (fallbackBucket.loaded && fallbackBucket.status !== 'error') {
            popularRequestVersion += 1
            return
          }
          await requestPopularArea(parentId, validatedSubId)
          return
        }
      }
      await popularTask
    },
    async refresh() {
      if (activeTab.value === 'followed') {
        await requestFollowed({ refresh: true })
        return
      }
      await requestPopularArea(activeAreaId.value, activeSubAreaId.value, { refresh: true })
    },
    async loadMore() {
      if (activeTab.value === 'followed') {
        await requestFollowed({ append: true })
        return
      }
      await requestPopularArea(activeAreaId.value, activeSubAreaId.value, { append: true })
    },
    async retry() {
      if (activeTab.value === 'followed') {
        await requestFollowed({ refresh: followedBucket.items.length > 0 })
        return
      }
      const bucket = getAreaBucket(activeAreaId.value, activeSubAreaId.value)
      await requestPopularArea(activeAreaId.value, activeSubAreaId.value, {
        refresh: bucket.items.length > 0,
      })
    },
    openRoom(roomId: number) {
      navigate(`/live/${roomId}`)
    },
    openAnchor(uid: string) {
      const trimmed = uid.trim()
      if (!trimmed) return
      navigate(`/space/${encodeURIComponent(trimmed)}`)
    },
    goLogin() {
      navigate('/login')
    },
  }

  const vm = computed<LivePageViewModel>(() => {
    const tab = activeTab.value
    const parentId = activeAreaId.value
    const subId = parentId > 0 ? activeSubAreaId.value : 0
    const bucketKey = makeLiveAreaBucketKey(parentId, subId)
    const bucket = tab === 'followed' ? followedBucket : (areaBuckets[bucketKey] ?? getAreaBucket(parentId, subId))
    const requiresLogin = tab === 'followed' && (authStore.status !== 'authenticated' || followedAuthRequired.value)
    const activeParent = parentId > 0 ? areas.value.find((area) => area.id === parentId) : undefined
    const activeSubAreas: LiveSubArea[] = activeParent?.subAreas ? [...activeParent.subAreas] : []
    const rooms: LiveRoomCardView[] = bucket.items
      .filter((item) => !blocklistStore.isUpBlocked(item.uid) && !blocklistStore.isTextBlocked(item.title))
      .map((item) => ({
        roomId: item.roomId,
        uid: item.uid,
        title: item.title,
        uname: item.uname,
        coverUrl: item.coverUrl,
        onlineLabel: `${formatOnline(item.online)}人气`,
        areaName: item.areaName,
      }))

    return {
      loggedIn: authStore.status === 'authenticated',
      activeTab: tab,
      requiresLogin,
      areas: areas.value,
      activeAreaId: parentId,
      activeSubAreaId: subId,
      activeSubAreas,
      status: bucket.status,
      rooms,
      hasMore: bucket.hasMore,
      loadingMore: bucket.loadingMore,
      refreshing: bucket.refreshing,
      errorMessage: bucket.error,
      loadMoreError: bucket.loadMoreError,
    }
  })

  return { vm, actions }
}

function formatOnline(value: number): string {
  if (!Number.isFinite(value) || value < 0) return '0'
  if (value >= 100_000_000) return `${(value / 100_000_000).toFixed(1)}亿`
  if (value >= 10_000) return `${(value / 10_000).toFixed(1)}万`
  return String(Math.floor(value))
}
