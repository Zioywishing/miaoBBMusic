import { computed, getCurrentInstance, onBeforeUnmount, ref, watch } from 'vue'
import type { PgcFollowCardView, PgcFollowViewModel } from '@/pages/favorites/types'
import type { NativeServices } from '@/services/NativeServices'
import { useAuthStore } from '@/stores/auth'
import { useMediaStore } from '@/stores/media'
import { usePgcFollowStore } from '@/stores/pgcFollow'
import { AppError } from '@/types/app'
import { humanizeAppError } from '@/utils/errorMessage'
import type { PgcFollowItem, PgcFollowType } from '@/types/pgcFollow'

const PAGE_SIZE = 15
const NOTICE_DURATION_MS = 2_400

function isAuthError(error: unknown): boolean {
  return error instanceof AppError && (error.code === 'AUTH_REQUIRED' || error.code === 'UNAUTHENTICATED')
}

function formatMetaLabel(item: PgcFollowItem): string {
  const parts = [item.seasonTypeName.trim(), item.indexShow.trim()].filter(Boolean)
  return parts.join(' · ')
}

function formatProgress(raw: string): { progressLabel: string; hasProgress: boolean } {
  const trimmed = raw.trim()
  if (!trimmed) {
    return { progressLabel: '尚未观看', hasProgress: false }
  }
  return { progressLabel: trimmed, hasProgress: true }
}

export function usePgcFollowPage(services: NativeServices, navigate: (path: string) => void) {
  const authStore = useAuthStore()
  const pgcFollowStore = usePgcFollowStore()
  const mediaStore = useMediaStore()

  const notice = ref('')
  const actionError = ref<string | null>(null)
  const removingIds = ref<Record<number, boolean>>({})

  let noticeTimer: ReturnType<typeof setTimeout> | undefined
  const requestTokens: Record<PgcFollowType, number> = { 1: 0, 2: 0 }
  const inFlight: Record<PgcFollowType, boolean> = { 1: false, 2: false }

  function clearNoticeTimer() {
    if (noticeTimer !== undefined) {
      clearTimeout(noticeTimer)
      noticeTimer = undefined
    }
  }

  function flashNotice(text: string) {
    clearNoticeTimer()
    notice.value = text
    noticeTimer = setTimeout(() => {
      notice.value = ''
      noticeTimer = undefined
    }, NOTICE_DURATION_MS)
  }

  if (getCurrentInstance()) {
    onBeforeUnmount(clearNoticeTimer)
  }

  async function load(followType: PgcFollowType = pgcFollowStore.activeType, forceRefresh = false) {
    if (authStore.status !== 'authenticated') {
      pgcFollowStore.reset()
      return
    }
    const bucket = pgcFollowStore.buckets[followType]
    const needsRefresh = forceRefresh || pgcFollowStore.staleTypes[followType]
    if (!needsRefresh && bucket.loaded && bucket.status !== 'error') {
      return
    }
    if (inFlight[followType] && !needsRefresh) {
      return
    }

    inFlight[followType] = true
    const token = ++requestTokens[followType]
    actionError.value = null
    const mode: 'initial' | 'refresh' = bucket.loaded && bucket.items.length > 0 ? 'refresh' : 'initial'
    pgcFollowStore.beginLoad(followType, mode)

    try {
      const page = await services.pgc.followList({
        followType,
        page: 1,
        pageSize: PAGE_SIZE,
      })
      if (token !== requestTokens[followType]) return
      pgcFollowStore.applyPage(page, false)
    } catch (error) {
      if (token !== requestTokens[followType]) return
      if (isAuthError(error)) {
        pgcFollowStore.failLoad(followType, mode, '登录状态已失效，请重新登录 B 站账号。', true)
      } else {
        const label = followType === 2 ? '追剧' : '追番'
        pgcFollowStore.failLoad(
          followType,
          mode,
          humanizeAppError(error, `暂时无法加载${label}清单，请稍后重试。`),
          false,
        )
      }
    } finally {
      if (token === requestTokens[followType]) {
        inFlight[followType] = false
      }
    }
  }

  async function loadMore() {
    if (authStore.status !== 'authenticated') return
    const followType = pgcFollowStore.activeType
    const bucket = pgcFollowStore.buckets[followType]
    if (!bucket.hasMore || bucket.loadingMore || bucket.refreshing || bucket.status === 'loading') {
      return
    }
    if (inFlight[followType]) return

    inFlight[followType] = true
    const token = ++requestTokens[followType]
    pgcFollowStore.beginLoad(followType, 'more')

    try {
      const nextPage = await services.pgc.followList({
        followType,
        page: Math.max(1, bucket.page) + 1,
        pageSize: bucket.pageSize || PAGE_SIZE,
      })
      if (token !== requestTokens[followType]) return
      pgcFollowStore.applyPage(nextPage, true)
    } catch (error) {
      if (token !== requestTokens[followType]) return
      if (isAuthError(error)) {
        pgcFollowStore.failLoad(followType, 'more', '登录状态已失效，请重新登录 B 站账号。', true)
      } else {
        pgcFollowStore.failLoad(
          followType,
          'more',
          humanizeAppError(error, '加载更多失败，请重试。'),
          false,
        )
      }
    } finally {
      if (token === requestTokens[followType]) {
        inFlight[followType] = false
      }
    }
  }

  async function unfollow(seasonId: number) {
    if (!seasonId || removingIds.value[seasonId]) return
    if (authStore.status !== 'authenticated') {
      navigate('/login')
      return
    }
    const followType = pgcFollowStore.activeType
    const verb = followType === 2 ? '追剧' : '追番'
    actionError.value = null
    removingIds.value = { ...removingIds.value, [seasonId]: true }

    const snapshot = pgcFollowStore.removeItemOptimistic(followType, seasonId)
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
        pgcFollowStore.failLoad(followType, 'refresh', '登录状态已失效，请重新登录 B 站账号。', true)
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
        requestTokens[1] += 1
        requestTokens[2] += 1
        inFlight[1] = false
        inFlight[2] = false
        pgcFollowStore.reset()
        clearNoticeTimer()
        notice.value = ''
        actionError.value = null
      }
    },
  )

  const actions = {
    ensureLoaded: () => load(pgcFollowStore.activeType, false),
    refresh: () => load(pgcFollowStore.activeType, true),
    retry: () => load(pgcFollowStore.activeType, true),
    loadMore,
    selectType(followType: PgcFollowType) {
      const normalized: PgcFollowType = followType === 2 ? 2 : 1
      if (normalized === pgcFollowStore.activeType) {
        if (pgcFollowStore.staleTypes[normalized]) {
          void load(normalized, true)
        }
        return
      }
      pgcFollowStore.setActiveType(normalized)
      actionError.value = null
      clearNoticeTimer()
      notice.value = ''
      void load(normalized, false)
    },
    unfollow,
    openSeason(seasonId: number) {
      if (!seasonId) return
      const active = pgcFollowStore.buckets[pgcFollowStore.activeType].items.find((entry) => entry.seasonId === seasonId)
      const fallback = active
        ?? pgcFollowStore.buckets[pgcFollowStore.activeType === 1 ? 2 : 1].items.find((entry) => entry.seasonId === seasonId)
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
    const bucket = pgcFollowStore.buckets[followType]
    const items: PgcFollowCardView[] = bucket.items.map((item) => {
      const { progressLabel, hasProgress } = formatProgress(item.progress)
      return {
        seasonId: item.seasonId,
        mediaId: item.mediaId,
        title: item.title,
        coverUrl: item.coverId,
        seasonTypeName: item.seasonTypeName,
        badge: item.badge,
        metaLabel: formatMetaLabel(item),
        progressLabel,
        hasProgress,
        removing: Boolean(removingIds.value[item.seasonId]),
      }
    })
    return {
      loggedIn: authStore.status === 'authenticated',
      authExpired: bucket.authExpired,
      followType,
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

  return { vm, actions }
}
