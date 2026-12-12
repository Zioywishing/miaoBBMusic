import { computed, getCurrentInstance, isRef, onActivated, onBeforeUnmount, onDeactivated, ref, watch, type ComponentPublicInstance, type Ref } from 'vue'
import type { NativeServices } from '@/services/NativeServices'
import { useAuthStore } from '@/stores/auth'
import { AppError, type VideoCardModel } from '@/types/app'
import type { SpaceProfileModel, SpaceVideoOrder } from '@/types/space'
import type { SpacePageViewModel, SpaceProfileView, SpaceVideoView } from '@/pages/space/types'

export interface SpaceVideoItemView extends SpaceVideoView {
  pubdateLabel?: string
}

export interface SpacePageViewModelWithDates extends Omit<SpacePageViewModel, 'videos'> {
  videos: SpaceVideoItemView[]
}

const PAGE_SIZE = 20

export function useSpacePage(services: NativeServices, midSource: string | Ref<string>, navigate: (path: string) => void) {
  const authStore = useAuthStore()
  const midRef = isRef(midSource) ? midSource : ref(midSource)

  const profileStatus = ref<'loading' | 'ready' | 'error'>('loading')
  const profile = ref<SpaceProfileModel | null>(null)
  const profileError = ref<string | null>(null)
  const followPending = ref(false)
  const followMessage = ref('')
  const followRequiresLogin = ref(false)

  const order = ref<SpaceVideoOrder>('pubdate')
  const keyword = ref('')
  const videosStatus = ref<'loading' | 'ready' | 'empty' | 'error'>('loading')
  const videos = ref<VideoCardModel[]>([])
  const page = ref(0)
  const total = ref(0)
  const hasMore = ref(false)
  const loadingMore = ref(false)
  const videosError = ref<string | null>(null)
  const videosRequireLogin = ref(false)

  let profileToken = 0
  let videosToken = 0
  let observer: IntersectionObserver | null = null
  let trigger: Element | null = null
  let active = true

  function disconnect() {
    observer?.disconnect()
    observer = null
  }

  async function loadProfile() {
    const mid = midRef.value.trim()
    if (!mid) {
      profileStatus.value = 'error'
      profileError.value = '无效的 UP 主 ID'
      return
    }
    const token = ++profileToken
    profileStatus.value = 'loading'
    profileError.value = null
    try {
      const result = await services.space.profile(mid)
      if (token !== profileToken || midRef.value.trim() !== mid) return
      profile.value = result
      profileStatus.value = 'ready'
    } catch (error) {
      if (token !== profileToken || midRef.value.trim() !== mid) return
      const appError = error instanceof AppError ? error : new AppError('UNEXPECTED_ERROR', true)
      profileStatus.value = 'error'
      profileError.value = appError.code === 'SPACE_NOT_FOUND'
        ? '未找到该 UP 主主页'
        : '暂时无法加载 UP 主信息，请重试'
    }
  }

  async function loadVideos(append = false) {
    const mid = midRef.value.trim()
    if (!mid) return
    if (append && (loadingMore.value || !hasMore.value || videosStatus.value === 'loading')) return
    const token = ++videosToken
    const nextPage = append ? Math.max(1, page.value) + 1 : 1
    videosError.value = null
    videosRequireLogin.value = false

    if (append) {
      loadingMore.value = true
    } else {
      videosStatus.value = 'loading'
      videos.value = []
      page.value = 0
      total.value = 0
      hasMore.value = false
    }

    try {
      const result = await services.space.videos({
        mid,
        page: nextPage,
        pageSize: PAGE_SIZE,
        order: order.value,
        keyword: keyword.value.trim() || undefined,
      })
      if (token !== videosToken || midRef.value.trim() !== mid) return
      if (append) {
        const seen = new Set(videos.value.map((item) => item.videoId))
        videos.value = [...videos.value, ...result.items.filter((item) => !seen.has(item.videoId))]
      } else {
        videos.value = [...result.items]
      }
      page.value = result.page
      total.value = result.total
      hasMore.value = result.hasMore
      videosStatus.value = videos.value.length > 0 ? 'ready' : 'empty'
    } catch (error) {
      if (token !== videosToken || midRef.value.trim() !== mid) return
      const appError = error instanceof AppError ? error : new AppError('UNEXPECTED_ERROR', true)
      const requiresLogin =
        appError.code === 'AUTH_REQUIRED'
        || authStore.status !== 'authenticated'
        || /(-352|-799|-101|412|auth|login|rate|风控|频繁|登录)/i.test(appError.message ?? '')
      videosRequireLogin.value = requiresLogin
      videosError.value = requiresLogin ? '登录后查看该 UP 主全部投稿' : '暂时无法加载投稿列表，请重试'
      if (!append) {
        videosStatus.value = 'error'
      }
    } finally {
      if (token === videosToken) loadingMore.value = false
    }
  }

  const actions = {
    async load() {
      followMessage.value = ''
      followRequiresLogin.value = false
      await Promise.all([loadProfile(), loadVideos(false)])
    },
    retryProfile: loadProfile,
    retryVideos: () => loadVideos(false),
    async toggleFollow() {
      const current = profile.value
      if (!current || followPending.value) return
      const previousFollowing = current.following
      const previousFans = current.fans
      const nextFollowing = !previousFollowing

      followPending.value = true
      followMessage.value = ''
      followRequiresLogin.value = false
      profile.value = {
        ...current,
        following: nextFollowing,
        fans: Math.max(0, previousFans + (nextFollowing ? 1 : -1)),
      }

      try {
        const result = await services.catalog.interact({
          action: nextFollowing ? 'follow' : 'unfollow',
          targetMid: current.mid,
        })
        if (profile.value && profile.value.mid === current.mid && typeof result.following === 'boolean') {
          profile.value = { ...profile.value, following: result.following }
        }
      } catch (error) {
        if (profile.value && profile.value.mid === current.mid) {
          profile.value = { ...profile.value, following: previousFollowing, fans: previousFans }
        }
        const appError = error instanceof AppError ? error : new AppError('UNEXPECTED_ERROR', true)
        if (appError.code === 'AUTH_REQUIRED') {
          followRequiresLogin.value = true
          followMessage.value = '请先登录后再关注 UP 主'
        } else {
          followMessage.value = '操作失败，请重试。'
        }
      } finally {
        followPending.value = false
      }
    },
    setOrder(nextOrder: SpaceVideoOrder) {
      if (order.value === nextOrder) return
      order.value = nextOrder
      void loadVideos(false)
    },
    setKeyword(value: string) {
      keyword.value = value
    },
    searchVideos() {
      return loadVideos(false)
    },
    clearKeyword() {
      if (!keyword.value) return
      keyword.value = ''
      void loadVideos(false)
    },
    loadMore: () => loadVideos(true),
    openVideo(videoId: string) {
      navigate(`/video/${videoId}`)
    },
    goLogin() {
      navigate('/login')
    },
    setLoadMoreTrigger(element: Element | ComponentPublicInstance | null) {
      disconnect()
      trigger = element instanceof Element ? element : null
      if (!trigger || !active || typeof IntersectionObserver === 'undefined') return
      observer = new IntersectionObserver((entries) => {
        if (active && entries.some((entry) => entry.isIntersecting) && hasMore.value && videosStatus.value === 'ready' && !loadingMore.value) {
          void loadVideos(true)
        }
      }, { rootMargin: '360px 0px' })
      observer.observe(trigger)
    },
  }

  watch(midRef, (nextMid, prevMid) => {
    if (nextMid !== prevMid) {
      order.value = 'pubdate'
      keyword.value = ''
      profile.value = null
      void actions.load()
    }
  })

  if (getCurrentInstance()) {
    onActivated(() => { active = true; actions.setLoadMoreTrigger(trigger) })
    onDeactivated(() => { active = false; disconnect() })
    onBeforeUnmount(disconnect)
  }

  const vm = computed<SpacePageViewModelWithDates>(() => {
    const p = profile.value
    const profileView: SpaceProfileView | null = p
      ? {
          mid: p.mid,
          name: p.name,
          avatarUrl: p.avatarId,
          topPhotoUrl: p.topPhotoId,
          sign: p.sign,
          level: p.level,
          fansLabel: formatCount(p.fans),
          followingCountLabel: formatCount(p.followingCount),
          archiveCountLabel: formatCount(p.archiveCount),
          likeNumLabel: formatCount(p.likeNum),
          following: p.following,
        }
      : null

    const videoViews: SpaceVideoItemView[] = videos.value.map((video) => ({
      videoId: video.videoId,
      title: video.title,
      authorName: video.authorName || p?.name || '',
      authorId: video.authorId ?? undefined,
      coverUrl: video.coverId,
      durationLabel: formatDuration(video.durationMs),
      playCountLabel: formatCount(video.plays),
      danmakuLabel: typeof video.danmakuCount === 'number' && video.danmakuCount > 0 ? formatCount(video.danmakuCount) : undefined,
      pubdateLabel: formatPubdate(video.pubdate),
    }))

    return {
      mid: midRef.value,
      profileStatus: profileStatus.value,
      profile: profileView,
      profileError: profileError.value,
      followPending: followPending.value,
      followMessage: followMessage.value,
      followRequiresLogin: followRequiresLogin.value,
      order: order.value,
      keyword: keyword.value,
      videosStatus: videosStatus.value,
      videos: videoViews,
      total: total.value,
      hasMore: hasMore.value,
      loadingMore: loadingMore.value,
      videosError: videosError.value,
      videosRequireLogin: videosRequireLogin.value,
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

function formatPubdate(pubdate?: number | null): string | undefined {
  if (!pubdate || !Number.isFinite(pubdate) || pubdate <= 0) return undefined
  const ms = pubdate > 1_000_000_000_000 ? pubdate : pubdate * 1_000
  const date = new Date(ms)
  if (Number.isNaN(date.getTime())) return undefined
  const y = date.getFullYear()
  const m = String(date.getMonth() + 1).padStart(2, '0')
  const d = String(date.getDate()).padStart(2, '0')
  return `${y}-${m}-${d}`
}
