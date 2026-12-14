import { computed, getCurrentInstance, onBeforeUnmount, ref, watch } from 'vue'
import type { NativeServices } from '@/services/NativeServices'
import { useAuthStore } from '@/stores/auth'
import { useMediaStore } from '@/stores/media'
import { makePgcFollowBucketKey, usePgcFollowStore, type PgcFollowBucketKey } from '@/stores/pgcFollow'
import { AppError } from '@/types/app'
import { humanizeAppError } from '@/utils/errorMessage'
import type {
  PgcFollowItem,
  PgcFollowStatus,
  PgcFollowStatusFilter,
  PgcFollowType,
} from '@/types/pgcFollow'

export interface PgcFollowCardView {
  seasonId: number
  mediaId: number
  title: string
  coverUrl: string
  seasonTypeName: string
  badge: string | null
  metaLabel: string
  progressLabel: string
  hasProgress: boolean
  followStatus: PgcFollowStatusFilter
  removing: boolean
  updatingStatus: boolean
}

export interface PgcFollowViewModel {
  loggedIn: boolean
  authExpired: boolean
  followType: PgcFollowType
  followStatus: PgcFollowStatusFilter
  status: 'idle' | 'loading' | 'ready' | 'empty' | 'error'
  items: PgcFollowCardView[]
  total: number
  hasMore: boolean
  refreshing: boolean
  loadingMore: boolean
  errorMessage: string | null
  loadMoreError: string | null
  actionError: string | null
  notice: string
}

const PAGE_SIZE = 15
const NOTICE_DURATION_MS = 2_400

const FOLLOW_STATUS_LABELS: Record<PgcFollowStatus, string> = {
  1: '想看',
  2: '在看',
  3: '看过',
}

function isAuthError(error: unknown): boolean {
  return error instanceof AppError && (error.code === 'AUTH_REQUIRED' || error.code === 'UNAUTHENTICATED')
}

function normalizeStatusFilter(value: unknown): PgcFollowStatusFilter {
  return value === 1 || value === 2 || value === 3 ? value : 0
}

function formatProgress(raw: string): { progressLabel: string; hasProgress: boolean } {
  const trimmed = (raw ?? '').trim()
  if (!trimmed || trimmed === '尚未观看') {
    return { progressLabel: '尚未观看', hasProgress: false }
  }
  return { progressLabel: trimmed, hasProgress: true }
}

function formatMetaLabel(item: PgcFollowItem, activeFilter: PgcFollowStatusFilter): string {
  const parts: string[] = []
  const typeName = item.seasonTypeName?.trim()
  if (typeName) parts.push(typeName)
  const indexShow = item.indexShow?.trim()
  if (indexShow) parts.push(indexShow)
  if (activeFilter === 0) {
    const status = item.followStatus
    if (status === 1 || status === 2 || status === 3) {
      parts.push(FOLLOW_STATUS_LABELS[status])
    }
  }
  return parts.join(' · ')
}

export function usePgcFollowPage(services: NativeServices, navigate: (path: string) => void) {
  const authStore = useAuthStore()
  const pgcFollowStore = usePgcFollowStore()
  const mediaStore = useMediaStore()

  const removingIds = ref<Record<number, boolean>>({})
  const updatingStatusIds = ref<Record<number, boolean>>({})
  const actionError = ref<string | null>(null)
  const notice = ref('')
  let noticeTimer: ReturnType<typeof setTimeout> | null = null

  const requestTokens: Record<PgcFollowBucketKey, number> = {
    '1:0': 0, '1:1': 0, '1:2': 0, '1:3': 0,
    '2:0': 0, '2:1': 0, '2:2': 0, '2:3': 0,
  }
  const inFlight: Record<PgcFollowBucketKey, boolean> = {
    '1:0': false, '1:1': false, '1:2': false, '1:3': false,
    '2:0': false, '2:1': false, '2:2': false, '2:3': false,
  }

  function clearNoticeTimer() {
    if (noticeTimer !== null) {
      clearTimeout(noticeTimer)
      noticeTimer = null
    }
  }

  function flashNotice(text: string) {
    clearNoticeTimer()
    notice.value = text
    noticeTimer = setTimeout(() => {
      notice.value = ''
      noticeTimer = null
    }, NOTICE_DURATION_MS)
  }

  async function load(
    followType: PgcFollowType,
    followStatus: PgcFollowStatusFilter = pgcFollowStore.activeStatus,
    forceRefresh = false,
  ) {
    if (authStore.status !== 'authenticated') return
    const key = makePgcFollowBucketKey(followType, followStatus)
    const bucket = pgcFollowStore.bucketFor(followType, followStatus)
    const needsRefresh = forceRefresh || pgcFollowStore.isBucketStale(followType, followStatus)
    if (!needsRefresh && bucket.loaded && bucket.status !== 'error') {
      return
    }
    if (inFlight[key] && !forceRefresh) return

    inFlight[key] = true
    const token = ++requestTokens[key]
    actionError.value = null
    const mode = bucket.loaded && bucket.items.length > 0 ? 'refresh' : 'initial'
    pgcFollowStore.beginLoad(followType, mode, followStatus)

    try {
      const page = await services.pgc.followList({
        followType,
        followStatus,
        page: 1,
        pageSize: PAGE_SIZE,
      })
      if (token !== requestTokens[key]) return
      pgcFollowStore.applyPage(page, false, followStatus)
    } catch (error) {
      if (token !== requestTokens[key]) return
      if (isAuthError(error)) {
        pgcFollowStore.failLoad(followType, mode, '登录状态已失效，请重新登录 B 站账号。', true, followStatus)
      } else {
        const label = followType === 2 ? '追剧' : '追番'
        pgcFollowStore.failLoad(
          followType,
          mode,
          humanizeAppError(error, `暂时无法加载${label}清单，请稍后重试。`),
          false,
          followStatus,
        )
      }
    } finally {
      if (token === requestTokens[key]) {
        inFlight[key] = false
      }
    }
  }

  async function loadMore() {
    if (authStore.status !== 'authenticated') return
    const followType = pgcFollowStore.activeType
    const followStatus = pgcFollowStore.activeStatus
    const key = makePgcFollowBucketKey(followType, followStatus)
    const bucket = pgcFollowStore.bucketFor(followType, followStatus)
    if (!bucket.hasMore || bucket.loadingMore || bucket.refreshing || bucket.status === 'loading') {
      return
    }
    if (inFlight[key]) return

    inFlight[key] = true
    const token = ++requestTokens[key]
    pgcFollowStore.beginLoad(followType, 'more', followStatus)

    try {
      const nextPage = await services.pgc.followList({
        followType,
        followStatus,
        page: Math.max(1, bucket.page) + 1,
        pageSize: bucket.pageSize || PAGE_SIZE,
      })
      if (token !== requestTokens[key]) return
      pgcFollowStore.applyPage(nextPage, true, followStatus)
    } catch (error) {
      if (token !== requestTokens[key]) return
      if (isAuthError(error)) {
        pgcFollowStore.failLoad(followType, 'more', '登录状态已失效，请重新登录 B 站账号。', true, followStatus)
      } else {
        pgcFollowStore.failLoad(
          followType,
          'more',
          humanizeAppError(error, '加载更多失败，请重试。'),
          false,
          followStatus,
        )
      }
    } finally {
      if (token === requestTokens[key]) {
        inFlight[key] = false
      }
    }
  }

  async function updateFollowStatus(seasonId: number, nextStatus: PgcFollowStatus) {
    if (!seasonId || removingIds.value[seasonId] || updatingStatusIds.value[seasonId]) return
    if (authStore.status !== 'authenticated') {
      navigate('/login')
      return
    }
    const followType = pgcFollowStore.activeType
    const activeFilter = pgcFollowStore.activeStatus
    const bucket = pgcFollowStore.bucketFor(followType, activeFilter)
    const currentItem = bucket.items.find((entry) => entry.seasonId === seasonId)
    if (!currentItem) return
    if (currentItem.followStatus === nextStatus) return

    actionError.value = null
    updatingStatusIds.value = { ...updatingStatusIds.value, [seasonId]: true }
    const snapshot = pgcFollowStore.updateItemStatusOptimistic(followType, activeFilter, seasonId, nextStatus)
    if (!snapshot) {
      const next = { ...updatingStatusIds.value }
      delete next[seasonId]
      updatingStatusIds.value = next
      return
    }

    try {
      await services.pgc.updateFollowStatus({ seasonId, status: nextStatus })
      flashNotice(`已标记为「${FOLLOW_STATUS_LABELS[nextStatus]}」`)
    } catch (error) {
      pgcFollowStore.rollbackItemStatus(snapshot)
      if (isAuthError(error)) {
        pgcFollowStore.failLoad(followType, 'refresh', '登录状态已失效，请重新登录 B 站账号。', true, activeFilter)
      } else {
        actionError.value = humanizeAppError(error, '更新追番状态失败，请稍后重试。')
      }
    } finally {
      const next = { ...updatingStatusIds.value }
      delete next[seasonId]
      updatingStatusIds.value = next
    }
  }

  async function unfollow(seasonId: number) {
    if (!seasonId || removingIds.value[seasonId] || updatingStatusIds.value[seasonId]) return
    if (authStore.status !== 'authenticated') {
      navigate('/login')
      return
    }
    const followType = pgcFollowStore.activeType
    const activeFilter = pgcFollowStore.activeStatus
    const verb = followType === 2 ? '追剧' : '追番'
    actionError.value = null
    removingIds.value = { ...removingIds.value, [seasonId]: true }

    const snapshot = pgcFollowStore.removeItemOptimistic(followType, seasonId, activeFilter)
    if (!snapshot) {
      const next = { ...removingIds.value }
      delete next[seasonId]
      removingIds.value = next
      return
    }

    try {
      await services.pgc.follow({ seasonId, follow: false })
      flashNotice(`已取消${verb}`)
    } catch (error) {
      pgcFollowStore.restoreItem(snapshot)
      if (isAuthError(error)) {
        pgcFollowStore.failLoad(followType, 'refresh', '登录状态已失效，请重新登录 B 站账号。', true, activeFilter)
      } else {
        actionError.value = humanizeAppError(error, `取消${verb}失败，请稍后重试。`)
      }
    } finally {
      const next = { ...removingIds.value }
      delete next[seasonId]
      removingIds.value = next
    }
  }

  watch(
    () => authStore.status,
    (status) => {
      if (status !== 'authenticated') {
        for (const k of Object.keys(requestTokens) as PgcFollowBucketKey[]) {
          requestTokens[k] += 1
          inFlight[k] = false
        }
        pgcFollowStore.reset()
        clearNoticeTimer()
        notice.value = ''
        actionError.value = null
      }
    },
  )

  const actions = {
    ensureLoaded: () => load(pgcFollowStore.activeType, pgcFollowStore.activeStatus, false),
    refresh: () => load(pgcFollowStore.activeType, pgcFollowStore.activeStatus, true),
    retry: () => load(pgcFollowStore.activeType, pgcFollowStore.activeStatus, true),
    loadMore,
    selectType(followType: PgcFollowType) {
      const normalized: PgcFollowType = followType === 2 ? 2 : 1
      const activeStatus = pgcFollowStore.activeStatus
      if (normalized === pgcFollowStore.activeType) {
        if (pgcFollowStore.isBucketStale(normalized, activeStatus)) {
          void load(normalized, activeStatus, true)
        }
        return
      }
      pgcFollowStore.setActiveType(normalized)
      actionError.value = null
      clearNoticeTimer()
      notice.value = ''
      void load(normalized, activeStatus, false)
    },
    selectStatus(nextStatus: PgcFollowStatusFilter) {
      const normalized = normalizeStatusFilter(nextStatus)
      const activeType = pgcFollowStore.activeType
      if (normalized === pgcFollowStore.activeStatus) {
        if (pgcFollowStore.isBucketStale(activeType, normalized)) {
          void load(activeType, normalized, true)
        }
        return
      }
      pgcFollowStore.setActiveStatus(normalized)
      actionError.value = null
      clearNoticeTimer()
      notice.value = ''
      void load(activeType, normalized, false)
    },
    updateFollowStatus,
    unfollow,
    openSeason(seasonId: number) {
      if (!seasonId) return
      const active = pgcFollowStore.activeBucket.items.find((entry) => entry.seasonId === seasonId)
      const fallback = active
        ?? Object.values(pgcFollowStore.buckets)
          .flatMap((b) => b.items)
          .find((entry) => entry.seasonId === seasonId)
      const mediaKey = `ss${seasonId}`
      if (fallback) {
        mediaStore.remember({
          mediaKey,
          title: fallback.title,
          authorName: fallback.seasonTypeName || '',
          coverUrl: fallback.coverId,
        })
      }
      navigate(`/video/${encodeURIComponent(mediaKey)}`)
    },
    goDiscover() {
      const tab = pgcFollowStore.activeType === 2 ? 'ft' : 'bangumi'
      navigate(`/search?tab=${tab}`)
    },
    goLogin() {
      navigate('/login')
    },
    clearNotice() {
      clearNoticeTimer()
      notice.value = ''
      actionError.value = null
    },
  }

  const vm = computed<PgcFollowViewModel>(() => {
    const followType = pgcFollowStore.activeType
    const followStatus = pgcFollowStore.activeStatus
    const bucket = pgcFollowStore.bucketFor(followType, followStatus)
    const items: PgcFollowCardView[] = bucket.items.map((item) => {
      const { progressLabel, hasProgress } = formatProgress(item.progress)
      return {
        seasonId: item.seasonId,
        mediaId: item.mediaId,
        title: item.title,
        coverUrl: item.coverId,
        seasonTypeName: item.seasonTypeName,
        badge: item.badge,
        metaLabel: formatMetaLabel(item, followStatus),
        progressLabel,
        hasProgress,
        followStatus: normalizeStatusFilter(item.followStatus ?? followStatus),
        removing: Boolean(removingIds.value[item.seasonId]),
        updatingStatus: Boolean(updatingStatusIds.value[item.seasonId]),
      }
    })
    return {
      loggedIn: authStore.status === 'authenticated',
      authExpired: bucket.authExpired,
      followType,
      followStatus,
      status: bucket.status,
      items,
      total: bucket.total,
      hasMore: bucket.hasMore,
      refreshing: bucket.refreshing,
      loadingMore: bucket.loadingMore,
      errorMessage: bucket.errorMessage,
      loadMoreError: bucket.loadMoreError,
      actionError: actionError.value,
      notice: notice.value,
    }
  })

  if (getCurrentInstance()) {
    onBeforeUnmount(() => {
      clearNoticeTimer()
    })
  }

  return { vm, actions }
}
