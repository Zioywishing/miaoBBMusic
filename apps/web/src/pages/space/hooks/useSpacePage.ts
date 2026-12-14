import { computed, getCurrentInstance, isRef, onActivated, onBeforeUnmount, onDeactivated, provide, ref, watch, type ComponentPublicInstance, type Ref } from 'vue'
import type { DynamicVideoOpenPayload } from '@/components/dynamic/DynamicFeedCard.vue'
import {
  DYNAMIC_COMMENT_COUNT_ADJUST_KEY,
  type DynamicCommentCountDeltaPayload,
} from '@/components/dynamic/DynamicFeedList.vue'
import type {
  SpaceCollectionCardView,
  SpaceCollectionDetailView,
  SpaceFavoriteDetailView,
  SpaceFavoriteFolderCardView,
  SpacePageViewModel,
  SpaceProfileView,
  SpaceTab,
  SpaceVideoCollectionBucketView,
  SpaceVideoCollectionStatus,
  SpaceVideoView,
} from '@/pages/space/types'
import type { NativeServices } from '@/services/NativeServices'
import { useAuthStore } from '@/stores/auth'
import { useBlocklistStore } from '@/stores/blocklist'
import { useCloudFavoriteStore } from '@/stores/cloudFavorites'
import { useMediaStore } from '@/stores/media'
import { useQueueStore } from '@/stores/queue'
import { AppError, type SpaceCollectionSummary, type VideoCardModel } from '@/types/app'
import type { CloudFavoriteFolder, CloudFavoriteResourceItem } from '@/types/cloudFavorites'
import type { DynamicFeedItem } from '@/types/dynamic'
import type { QueueItem } from '@/types/queue'
import type { SpaceProfileModel, SpaceVideoOrder } from '@/types/space'
import { humanizeAppError } from '@/utils/errorMessage'

export function parseSpaceTab(raw: unknown): SpaceTab | null {
  const first = Array.isArray(raw) ? raw[0] : raw
  const value = typeof first === 'string' ? first.trim() : ''
  if (
    value === 'videos'
    || value === 'collections'
    || value === 'favorites'
    || value === 'dynamics'
    || value === 'coins'
    || value === 'likes'
  ) {
    return value
  }
  return null
}

function isAuthError(caught: unknown): boolean {
  if (caught instanceof AppError) {
    return caught.code === 'AUTH_REQUIRED' || caught.code === 'UNAUTHENTICATED'
  }
  if (caught && typeof caught === 'object') {
    const code = (caught as { code?: unknown }).code
    if (code === 'AUTH_REQUIRED' || code === 'UNAUTHENTICATED') return true
    const message = (caught as { message?: unknown }).message
    if (typeof message === 'string' && /-101/.test(message)) return true
  }
  return false
}

function isPrivacyError(caught: unknown): boolean {
  if (caught instanceof AppError) {
    return caught.code === 'SPACE_PRIVACY_RESTRICTED'
  }
  if (caught && typeof caught === 'object') {
    const code = (caught as { code?: unknown }).code
    if (code === 'SPACE_PRIVACY_RESTRICTED') return true
  }
  return false
}

export type SpaceVideoItemView = SpaceVideoView
export type SpacePageViewModelWithDates = SpacePageViewModel

const PAGE_SIZE = 20

export function useSpacePage(
  services: NativeServices,
  midSource: string | Ref<string>,
  navigate: (to: string | { path: string; query?: Record<string, string> }) => void,
) {
  const authStore = useAuthStore()
  const isSelf = computed(() => {
    const targetMid = (profile.value?.mid || midRef.value).trim()
    return Boolean(
      authStore.status === 'authenticated' &&
        authStore.user?.userId &&
        authStore.user.userId.trim() === targetMid,
    )
  })
  const blocklistStore = useBlocklistStore()
  const cloudFavoriteStore = useCloudFavoriteStore()
  const mediaStore = useMediaStore()
  const queueStore = useQueueStore()
  const midRef = isRef(midSource) ? midSource : ref(midSource)

  const activeTab = ref<SpaceTab>('videos')

  const profileStatus = ref<'loading' | 'ready' | 'error'>('loading')
  const profile = ref<SpaceProfileModel | null>(null)
  const profileError = ref<string | null>(null)
  const followPending = ref(false)
  const followMessage = ref('')
  const followRequiresLogin = ref(false)
  const unblockPending = ref(false)

  // Tab 1: Videos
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

  // Tab 2: Collections (strictly lazy)
  const collectionsStatus = ref<'idle' | 'loading' | 'ready' | 'empty' | 'error'>('idle')
  const collections = ref<SpaceCollectionSummary[]>([])
  const collectionsPage = ref(0)
  const collectionsHasMore = ref(false)
  const collectionsLoadingMore = ref(false)
  const collectionsError = ref<string | null>(null)
  let collectionsLoaded = false

  // Collection drill-down
  const activeCollectionMeta = ref<SpaceCollectionSummary | null>(null)
  const collectionArchivesStatus = ref<'loading' | 'ready' | 'empty' | 'error'>('loading')
  const collectionArchives = ref<VideoCardModel[]>([])
  const collectionArchivesPage = ref(0)
  const collectionArchivesTotal = ref(0)
  const collectionArchivesHasMore = ref(false)
  const collectionArchivesLoadingMore = ref(false)
  const collectionArchivesError = ref<string | null>(null)
  const collectionFeedback = ref('')

  // Tab 3: Public Favorites (strictly lazy)
  const favoritesStatus = ref<'idle' | 'loading' | 'ready' | 'empty' | 'error'>('idle')
  const favorites = ref<CloudFavoriteFolder[]>([])
  const favoritesPage = ref(0)
  const favoritesHasMore = ref(false)
  const favoritesLoadingMore = ref(false)
  const favoritesPrivacyHidden = ref(false)
  const favoritesError = ref<string | null>(null)
  let favoritesLoaded = false

  // Public Favorite drill-down
  const activeFavoriteMeta = ref<CloudFavoriteFolder | null>(null)
  const favoriteResourcesStatus = ref<'loading' | 'ready' | 'empty' | 'error'>('loading')
  const favoriteResources = ref<CloudFavoriteResourceItem[]>([])
  const favoriteResourcesPage = ref(0)
  const favoriteResourcesTotal = ref(0)
  const favoriteResourcesHasMore = ref(false)
  const favoriteResourcesLoadingMore = ref(false)
  const favoriteResourcesError = ref<string | null>(null)
  const favoriteIntro = ref('')
  const favoriteSubscribed = ref(false)
  const favoriteSubscribePending = ref(false)
  const favoriteSubscribeFeedback = ref('')
  const favoriteSubscribeRequiresLogin = ref(false)
  const favoriteFeedback = ref('')

  // Tab 4: Dynamics (strictly lazy)
  const dynamicsStatus = ref<'idle' | 'loading' | 'ready' | 'empty' | 'error'>('idle')
  const dynamics = ref<DynamicFeedItem[]>([])
  const dynamicsOffset = ref('')
  const dynamicsHasMore = ref(false)
  const dynamicsLoadingMore = ref(false)
  const dynamicsRefreshing = ref(false)
  const dynamicsError = ref<string | null>(null)
  const likingDynamicIds = ref<Set<string>>(new Set())
  const dynamicFeedback = ref('')
  let dynamicsLoaded = false

  // Tab 5 & 6: Recent Coined / Liked videos (strictly lazy)
  const coinsStatus = ref<SpaceVideoCollectionStatus>('idle')
  const coins = ref<VideoCardModel[]>([])
  const coinsPrivacyHidden = ref(false)
  const coinsRequireLogin = ref(false)
  const coinsError = ref<string | null>(null)
  let coinsLoaded = false

  const likesStatus = ref<SpaceVideoCollectionStatus>('idle')
  const likes = ref<VideoCardModel[]>([])
  const likesPrivacyHidden = ref(false)
  const likesRequireLogin = ref(false)
  const likesError = ref<string | null>(null)
  let likesLoaded = false

  let profileToken = 0
  let videosToken = 0
  let collectionsToken = 0
  let collectionArchivesToken = 0
  let favoritesToken = 0
  let favoriteResourcesToken = 0
  let dynamicsToken = 0
  let coinsToken = 0
  let likesToken = 0
  let observer: IntersectionObserver | null = null
  let trigger: Element | null = null
  let active = true

  function disconnect() {
    observer?.disconnect()
    observer = null
  }

  function resetLazyTabs() {
    collectionsToken++
    collectionArchivesToken++
    favoritesToken++
    favoriteResourcesToken++
    dynamicsToken++

    favoritesStatus.value = 'idle'
    favorites.value = []
    favoritesPage.value = 0
    favoritesHasMore.value = false
    favoritesLoadingMore.value = false
    favoritesPrivacyHidden.value = false
    favoritesError.value = null
    favoritesLoaded = false

    activeFavoriteMeta.value = null
    favoriteResourcesStatus.value = 'loading'
    favoriteResources.value = []
    favoriteResourcesPage.value = 0
    favoriteResourcesTotal.value = 0
    favoriteResourcesHasMore.value = false
    favoriteResourcesLoadingMore.value = false
    favoriteResourcesError.value = null
    favoriteIntro.value = ''
    favoriteSubscribed.value = false
    favoriteSubscribePending.value = false
    favoriteSubscribeFeedback.value = ''
    favoriteSubscribeRequiresLogin.value = false
    favoriteFeedback.value = ''

    collectionsStatus.value = 'idle'
    collections.value = []
    collectionsPage.value = 0
    collectionsHasMore.value = false
    collectionsLoadingMore.value = false
    collectionsError.value = null
    collectionsLoaded = false

    activeCollectionMeta.value = null
    collectionArchivesStatus.value = 'loading'
    collectionArchives.value = []
    collectionArchivesPage.value = 0
    collectionArchivesTotal.value = 0
    collectionArchivesHasMore.value = false
    collectionArchivesLoadingMore.value = false
    collectionArchivesError.value = null
    collectionFeedback.value = ''

    dynamicsStatus.value = 'idle'
    dynamics.value = []
    dynamicsOffset.value = ''
    dynamicsHasMore.value = false
    dynamicsLoadingMore.value = false
    dynamicsRefreshing.value = false
    dynamicsError.value = null
    likingDynamicIds.value = new Set()
    dynamicFeedback.value = ''
    dynamicsLoaded = false

    resetCoinsAndLikes()
  }

  function resetCoinsAndLikes() {
    coinsToken++
    likesToken++

    coinsStatus.value = 'idle'
    coins.value = []
    coinsPrivacyHidden.value = false
    coinsRequireLogin.value = false
    coinsError.value = null
    coinsLoaded = false

    likesStatus.value = 'idle'
    likes.value = []
    likesPrivacyHidden.value = false
    likesRequireLogin.value = false
    likesError.value = null
    likesLoaded = false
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

  async function loadCollections(append = false) {
    const mid = midRef.value.trim()
    if (!mid || typeof services.space?.collections !== 'function') return
    if (append && (collectionsLoadingMore.value || !collectionsHasMore.value || collectionsStatus.value === 'loading')) return
    const token = ++collectionsToken
    const nextPage = append ? Math.max(1, collectionsPage.value) + 1 : 1
    collectionsError.value = null

    if (append) {
      collectionsLoadingMore.value = true
    } else {
      collectionsStatus.value = 'loading'
      collections.value = []
      collectionsPage.value = 0
      collectionsHasMore.value = false
    }

    try {
      const result = await services.space.collections({
        mid,
        page: nextPage,
        pageSize: PAGE_SIZE,
      })
      if (token !== collectionsToken || midRef.value.trim() !== mid) return
      collectionsLoaded = true
      if (append) {
        const seen = new Set(collections.value.map((item) => `${item.kind}:${item.id}`))
        collections.value = [
          ...collections.value,
          ...result.items.filter((item) => !seen.has(`${item.kind}:${item.id}`)),
        ]
      } else {
        collections.value = [...result.items]
      }
      collectionsPage.value = result.page
      collectionsHasMore.value = result.hasMore
      collectionsStatus.value = collections.value.length > 0 ? 'ready' : 'empty'
    } catch {
      if (token !== collectionsToken || midRef.value.trim() !== mid) return
      collectionsError.value = '暂时无法加载合集列表，请重试'
      if (!append) {
        collectionsStatus.value = 'error'
      }
    } finally {
      if (token === collectionsToken) collectionsLoadingMore.value = false
    }
  }

  async function loadCollectionArchives(append = false) {
    const mid = midRef.value.trim()
    const col = activeCollectionMeta.value
    if (!mid || !col || typeof services.space?.collectionArchives !== 'function') return
    if (append && (collectionArchivesLoadingMore.value || !collectionArchivesHasMore.value || collectionArchivesStatus.value === 'loading')) {
      return
    }
    const token = ++collectionArchivesToken
    const nextPage = append ? Math.max(1, collectionArchivesPage.value) + 1 : 1
    collectionArchivesError.value = null

    if (append) {
      collectionArchivesLoadingMore.value = true
    } else {
      collectionArchivesStatus.value = 'loading'
      collectionArchives.value = []
      collectionArchivesPage.value = 0
      collectionArchivesTotal.value = col.total
      collectionArchivesHasMore.value = false
    }

    try {
      const result = await services.space.collectionArchives({
        mid,
        kind: col.kind,
        id: col.id,
        page: nextPage,
        pageSize: PAGE_SIZE,
      })
      if (token !== collectionArchivesToken || midRef.value.trim() !== mid) return
      if (append) {
        const seen = new Set(collectionArchives.value.map((item) => item.videoId))
        collectionArchives.value = [
          ...collectionArchives.value,
          ...result.items.filter((item) => !seen.has(item.videoId)),
        ]
      } else {
        collectionArchives.value = [...result.items]
      }
      collectionArchivesPage.value = result.page
      collectionArchivesTotal.value = result.total || collectionArchives.value.length
      collectionArchivesHasMore.value = result.hasMore
      collectionArchivesStatus.value = collectionArchives.value.length > 0 ? 'ready' : 'empty'
    } catch {
      if (token !== collectionArchivesToken || midRef.value.trim() !== mid) return
      collectionArchivesError.value = '暂时无法加载合集剧集，请重试'
      if (!append) {
        collectionArchivesStatus.value = 'error'
      }
    } finally {
      if (token === collectionArchivesToken) collectionArchivesLoadingMore.value = false
    }
  }

  async function loadFavorites(append = false) {
    const mid = midRef.value.trim()
    if (!mid || typeof services.space?.favorites !== 'function') return
    if (
      append
      && (favoritesLoadingMore.value || !favoritesHasMore.value || favoritesStatus.value === 'loading' || favoritesPrivacyHidden.value)
    ) {
      return
    }
    const token = ++favoritesToken
    const nextPage = append ? Math.max(1, favoritesPage.value) + 1 : 1
    favoritesError.value = null

    if (append) {
      favoritesLoadingMore.value = true
    } else {
      favoritesStatus.value = 'loading'
      favorites.value = []
      favoritesPage.value = 0
      favoritesHasMore.value = false
      favoritesPrivacyHidden.value = false
    }

    try {
      const result = await services.space.favorites({ mid, page: nextPage, pageSize: PAGE_SIZE })
      if (token !== favoritesToken || midRef.value.trim() !== mid) return
      favoritesLoaded = true
      if (result.privacyHidden) {
        favoritesPrivacyHidden.value = true
        favorites.value = []
        favoritesPage.value = result.page || nextPage
        favoritesHasMore.value = false
        favoritesStatus.value = 'ready'
        return
      }
      if (append) {
        const seen = new Set(favorites.value.map((item) => item.id))
        favorites.value = [
          ...favorites.value,
          ...result.items.filter((item) => !seen.has(item.id)),
        ]
      } else {
        favorites.value = [...result.items]
      }
      favoritesPage.value = result.page || nextPage
      favoritesHasMore.value = Boolean(result.hasMore)
      favoritesStatus.value = favorites.value.length > 0 ? 'ready' : 'empty'
    } catch (caught) {
      if (token !== favoritesToken || midRef.value.trim() !== mid) return
      const appError = caught instanceof AppError ? caught : new AppError('UNEXPECTED_ERROR', true)
      if (appError.code === 'RELATION_PRIVACY_RESTRICTED') {
        favoritesLoaded = true
        favoritesPrivacyHidden.value = true
        favorites.value = []
        favoritesHasMore.value = false
        favoritesStatus.value = 'ready'
        return
      }
      favoritesError.value = '暂时无法加载公开收藏夹，请重试'
      if (!append) {
        favoritesStatus.value = 'error'
      }
    } finally {
      if (token === favoritesToken) favoritesLoadingMore.value = false
    }
  }

  async function loadFavoriteResources(append = false) {
    const folder = activeFavoriteMeta.value
    const mid = midRef.value.trim()
    if (!folder || !mid || typeof services.cloudFavorites?.resources !== 'function') return
    if (append && (favoriteResourcesLoadingMore.value || !favoriteResourcesHasMore.value || favoriteResourcesStatus.value === 'loading')) {
      return
    }
    const token = ++favoriteResourcesToken
    const nextPage = append ? Math.max(1, favoriteResourcesPage.value) + 1 : 1
    favoriteResourcesError.value = null

    if (append) {
      favoriteResourcesLoadingMore.value = true
    } else {
      favoriteResourcesStatus.value = 'loading'
      favoriteResources.value = []
      favoriteResourcesPage.value = 0
      favoriteResourcesTotal.value = folder.mediaCount
      favoriteResourcesHasMore.value = false
    }

    try {
      const result = await services.cloudFavorites.resources({
        folderId: folder.id,
        page: nextPage,
        pageSize: PAGE_SIZE,
      })
      if (
        token !== favoriteResourcesToken
        || midRef.value.trim() !== mid
        || activeFavoriteMeta.value?.id !== folder.id
      ) {
        return
      }
      const playable = result.items.filter((item) => !item.invalid && Boolean(item.bvid || item.videoId))
      if (append) {
        const seen = new Set(favoriteResources.value.map((item) => item.bvid || item.videoId))
        favoriteResources.value = [
          ...favoriteResources.value,
          ...playable.filter((item) => !seen.has(item.bvid || item.videoId)),
        ]
      } else {
        favoriteResources.value = [...playable]
        if (typeof result.intro === 'string' && result.intro.trim()) {
          favoriteIntro.value = result.intro.trim()
        }
        if (typeof result.isSubscribed === 'boolean') {
          favoriteSubscribed.value = result.isSubscribed
          favorites.value = favorites.value.map((item) =>
            item.id === folder.id ? { ...item, favState: result.isSubscribed! } : item,
          )
        }
      }
      favoriteResourcesPage.value = result.page || nextPage
      favoriteResourcesTotal.value = result.mediaCount || favoriteResources.value.length
      favoriteResourcesHasMore.value = Boolean(result.hasMore)
      favoriteResourcesStatus.value = favoriteResources.value.length > 0 ? 'ready' : 'empty'
    } catch {
      if (
        token !== favoriteResourcesToken
        || midRef.value.trim() !== mid
        || activeFavoriteMeta.value?.id !== folder.id
      ) {
        return
      }
      favoriteResourcesError.value = '暂时无法加载收藏夹视频，请重试'
      if (!append) {
        favoriteResourcesStatus.value = 'error'
      }
    } finally {
      if (token === favoriteResourcesToken) favoriteResourcesLoadingMore.value = false
    }
  }

  async function loadDynamics(options: { append?: boolean; refresh?: boolean } = {}) {
    const mid = midRef.value.trim()
    if (!mid || typeof services.space?.dynamics !== 'function') return
    const append = Boolean(options.append)
    const refresh = Boolean(options.refresh)
    if (append && (dynamicsLoadingMore.value || !dynamicsHasMore.value || dynamicsStatus.value === 'loading')) {
      return
    }
    const token = ++dynamicsToken
    dynamicsError.value = null

    if (append) {
      dynamicsLoadingMore.value = true
    } else if (refresh && dynamics.value.length > 0) {
      dynamicsRefreshing.value = true
    } else {
      dynamicsStatus.value = 'loading'
      dynamics.value = []
      dynamicsOffset.value = ''
      dynamicsHasMore.value = false
    }

    try {
      const result = await services.space.dynamics({
        mid,
        offset: append ? dynamicsOffset.value : '',
      })
      if (token !== dynamicsToken || midRef.value.trim() !== mid) return
      dynamicsLoaded = true
      if (append) {
        const seen = new Set(dynamics.value.map((item) => item.id))
        dynamics.value = [...dynamics.value, ...result.items.filter((item) => !seen.has(item.id))]
      } else {
        dynamics.value = [...result.items]
      }
      dynamicsOffset.value = result.offset
      dynamicsHasMore.value = result.hasMore
      dynamicsStatus.value = dynamics.value.length > 0 ? 'ready' : 'empty'
    } catch {
      if (token !== dynamicsToken || midRef.value.trim() !== mid) return
      dynamicsError.value = '暂时无法加载 UP 主动态，请重试'
      if (!append && dynamics.value.length === 0) {
        dynamicsStatus.value = 'error'
      }
    } finally {
      if (token === dynamicsToken) {
        dynamicsLoadingMore.value = false
        dynamicsRefreshing.value = false
      }
    }
  }

  async function loadVideoCollection(kind: 'coins' | 'likes', force = false) {
    const mid = midRef.value.trim()
    if (!mid) return
    const isCoins = kind === 'coins'
    const statusRef = isCoins ? coinsStatus : likesStatus
    const itemsRef = isCoins ? coins : likes
    const privacyRef = isCoins ? coinsPrivacyHidden : likesPrivacyHidden
    const authRef = isCoins ? coinsRequireLogin : likesRequireLogin
    const errorRef = isCoins ? coinsError : likesError
    const alreadyLoaded = isCoins ? coinsLoaded : likesLoaded

    if (!force && alreadyLoaded && statusRef.value !== 'error' && statusRef.value !== 'auth') {
      return
    }
    if (!force && statusRef.value === 'loading') return

    const token = isCoins ? ++coinsToken : ++likesToken
    statusRef.value = 'loading'
    errorRef.value = null
    privacyRef.value = false
    authRef.value = false

    try {
      const result = isCoins
        ? await services.space.coinedVideos(mid)
        : await services.space.likedVideos(mid)
      const currentToken = isCoins ? coinsToken : likesToken
      if (token !== currentToken || midRef.value.trim() !== mid) return
      if (isCoins) {
        coinsLoaded = true
      } else {
        likesLoaded = true
      }
      if (result.privacyHidden) {
        itemsRef.value = []
        privacyRef.value = true
        authRef.value = false
        errorRef.value = null
        statusRef.value = 'privacy'
        return
      }
      itemsRef.value = [...result.items]
      privacyRef.value = false
      authRef.value = false
      errorRef.value = null
      statusRef.value = result.items.length > 0 ? 'ready' : 'empty'
    } catch (caught) {
      const currentToken = isCoins ? coinsToken : likesToken
      if (token !== currentToken || midRef.value.trim() !== mid) return
      if (isAuthError(caught)) {
        if (isCoins) {
          coinsLoaded = false
        } else {
          likesLoaded = false
        }
        itemsRef.value = []
        privacyRef.value = false
        authRef.value = true
        errorRef.value = null
        statusRef.value = 'auth'
        return
      }
      if (isPrivacyError(caught)) {
        if (isCoins) {
          coinsLoaded = true
        } else {
          likesLoaded = true
        }
        itemsRef.value = []
        privacyRef.value = true
        authRef.value = false
        errorRef.value = null
        statusRef.value = 'privacy'
        return
      }
      if (isCoins) {
        coinsLoaded = false
      } else {
        likesLoaded = false
      }
      privacyRef.value = false
      authRef.value = false
      errorRef.value = humanizeAppError(
        caught,
        isCoins ? '暂时无法加载最近投币视频，请重试。' : '暂时无法加载最近点赞视频，请重试。',
      )
      statusRef.value = 'error'
    }
  }

  function mapToQueueItems(items: VideoCardModel[]): QueueItem[] {
    const fallbackAuthor = profile.value?.name ?? ''
    return items.map((video) => ({
      videoId: video.videoId,
      partId: `${video.videoId}-part-1`,
      title: video.title,
      authorName: video.authorName || fallbackAuthor,
      coverId: video.coverId,
      durationMs: video.durationMs,
    }))
  }

  const actions = {
    async load() {
      followMessage.value = ''
      followRequiresLogin.value = false
      await Promise.all([loadProfile(), loadVideos(false)])
    },
    setTab(tab: SpaceTab) {
      if (activeTab.value === tab) return
      activeTab.value = tab
      if (tab === 'collections' && !collectionsLoaded && collectionsStatus.value !== 'loading') {
        void loadCollections(false)
      } else if (tab === 'favorites' && !favoritesLoaded && favoritesStatus.value !== 'loading') {
        void loadFavorites(false)
      } else if (tab === 'dynamics' && !dynamicsLoaded && dynamicsStatus.value !== 'loading') {
        void loadDynamics()
      } else if (tab === 'coins') {
        void loadVideoCollection('coins', false)
      } else if (tab === 'likes') {
        void loadVideoCollection('likes', false)
      }
    },
    retryCoins: () => loadVideoCollection('coins', true),
    retryLikes: () => loadVideoCollection('likes', true),
    retryProfile: loadProfile,
    retryVideos: () => loadVideos(false),
    retryCollections: () => loadCollections(false),
    loadMoreCollections: () => loadCollections(true),
    openCollection(col: SpaceCollectionCardView) {
      const found = collections.value.find((item) => item.kind === col.kind && item.id === col.id)
      activeCollectionMeta.value = found ?? {
        kind: col.kind,
        id: col.id,
        mid: col.mid,
        title: col.title,
        coverUrl: col.coverUrl,
        coverId: col.coverUrl,
        description: col.description,
        total: col.total,
        updatedAt: 0,
      }
      collectionFeedback.value = ''
      void loadCollectionArchives(false)
    },
    closeCollection() {
      collectionArchivesToken++
      activeCollectionMeta.value = null
      collectionFeedback.value = ''
    },
    retryCollectionArchives: () => loadCollectionArchives(false),
    loadMoreCollectionArchives: () => loadCollectionArchives(true),
    playAllCollection() {
      const list = collectionArchives.value
      if (list.length === 0) return
      const queueItems = mapToQueueItems(list)
      queueStore.setQueue(queueItems, 0)
      const first = list[0]!
      mediaStore.remember({
        mediaKey: first.videoId,
        title: first.title,
        authorName: first.authorName || profile.value?.name || '',
        coverUrl: first.coverId,
      })
      navigate(`/video/${encodeURIComponent(first.videoId)}`)
    },
    enqueueCollection() {
      const list = collectionArchives.value
      if (list.length === 0) return
      queueStore.enqueueAll(mapToQueueItems(list))
      collectionFeedback.value = `已将 ${list.length} 个视频加入播放队列`
    },
    retryFavorites: () => loadFavorites(false),
    loadMoreFavorites: () => loadFavorites(true),
    openFavorite(folder: SpaceFavoriteFolderCardView) {
      const found = favorites.value.find((item) => item.id === folder.id)
      activeFavoriteMeta.value = found ?? {
        id: folder.id,
        fid: 0,
        mid: folder.mid,
        title: folder.title,
        intro: folder.intro || null,
        coverId: folder.coverUrl || null,
        mediaCount: folder.mediaCount,
        attr: 0,
        isPrivate: false,
        isDefault: false,
        favState: folder.isSubscribed,
        ownership: 'created',
        ownerName: profile.value?.name ?? null,
      }
      favoriteIntro.value = (found?.intro ?? folder.intro ?? '').trim()
      favoriteSubscribed.value = Boolean(found?.favState ?? folder.isSubscribed)
      favoriteSubscribePending.value = false
      favoriteSubscribeFeedback.value = ''
      favoriteSubscribeRequiresLogin.value = false
      favoriteFeedback.value = ''
      void loadFavoriteResources(false)
    },
    closeFavorite() {
      favoriteResourcesToken++
      activeFavoriteMeta.value = null
      favoriteSubscribeFeedback.value = ''
      favoriteSubscribeRequiresLogin.value = false
      favoriteFeedback.value = ''
    },
    retryFavoriteResources: () => loadFavoriteResources(false),
    loadMoreFavoriteResources: () => loadFavoriteResources(true),
    playAllFavorite() {
      const list = favoriteResources.value.filter((item) => !item.invalid && Boolean(item.bvid || item.videoId))
      if (list.length === 0) return
      const queueItems = mapToQueueItems(list)
      queueStore.setQueue(queueItems, 0)
      const first = list[0]!
      const key = first.bvid || first.videoId
      mediaStore.remember({
        mediaKey: key,
        title: first.title,
        authorName: first.authorName || profile.value?.name || '',
        coverUrl: first.coverId,
      })
      navigate(`/video/${encodeURIComponent(key)}`)
    },
    enqueueFavorite() {
      const list = favoriteResources.value.filter((item) => !item.invalid && Boolean(item.bvid || item.videoId))
      if (list.length === 0) return
      queueStore.enqueueAll(mapToQueueItems(list))
      favoriteFeedback.value = `已将 ${list.length} 个视频加入播放队列`
    },
    async toggleFavoriteSubscribe() {
      if (isSelf.value) return
      const current = activeFavoriteMeta.value
      if (!current || favoriteSubscribePending.value) return
      favoriteSubscribeFeedback.value = ''
      favoriteSubscribeRequiresLogin.value = false
      favoriteFeedback.value = ''

      if (authStore.status !== 'authenticated') {
        favoriteSubscribeRequiresLogin.value = true
        favoriteSubscribeFeedback.value = '请先登录后再订阅收藏夹'
        return
      }

      const prev = favoriteSubscribed.value
      const next = !prev
      favoriteSubscribePending.value = true
      favoriteSubscribed.value = next
      favorites.value = favorites.value.map((item) =>
        item.id === current.id ? { ...item, favState: next } : item,
      )

      try {
        if (next) {
          await services.cloudFavorites.subscribe(current.id)
        } else {
          await services.cloudFavorites.unsubscribe(current.id)
        }
        cloudFavoriteStore.markStale()
        favoriteFeedback.value = next ? '已订阅该收藏夹' : '已取消订阅'
      } catch (caught) {
        favoriteSubscribed.value = prev
        favorites.value = favorites.value.map((item) =>
          item.id === current.id ? { ...item, favState: prev } : item,
        )
        const appError = caught instanceof AppError ? caught : new AppError('UNEXPECTED_ERROR', true)
        if (appError.code === 'AUTH_REQUIRED') {
          favoriteSubscribeRequiresLogin.value = true
          favoriteSubscribeFeedback.value = '请先登录后再订阅收藏夹'
        } else {
          favoriteSubscribeFeedback.value = next ? '订阅失败，请重试' : '取消订阅失败，请重试'
        }
      } finally {
        favoriteSubscribePending.value = false
      }
    },
    refreshDynamics: () => loadDynamics({ refresh: true }),
    retryDynamics: () => loadDynamics({ refresh: dynamics.value.length > 0 }),
    loadMoreDynamics: () => loadDynamics({ append: true }),
    async toggleDynamicLike(item: DynamicFeedItem) {
      if (likingDynamicIds.value.has(item.id) || typeof services.dynamic?.like !== 'function') return
      const prevLiked = item.liked
      const prevCount = item.likeCount
      const nextLiked = !prevLiked
      const nextCount = Math.max(0, prevCount + (nextLiked ? 1 : -1))

      const nextSet = new Set(likingDynamicIds.value)
      nextSet.add(item.id)
      likingDynamicIds.value = nextSet
      dynamicFeedback.value = ''

      dynamics.value = dynamics.value.map((entry) =>
        entry.id === item.id ? { ...entry, liked: nextLiked, likeCount: nextCount } : entry,
      )

      try {
        const res = await services.dynamic.like(item.id, nextLiked)
        dynamics.value = dynamics.value.map((entry) =>
          entry.id === item.id ? { ...entry, liked: res.liked } : entry,
        )
      } catch (error) {
        dynamics.value = dynamics.value.map((entry) =>
          entry.id === item.id ? { ...entry, liked: prevLiked, likeCount: prevCount } : entry,
        )
        const appError = error instanceof AppError ? error : new AppError('UNEXPECTED_ERROR', true)
        dynamicFeedback.value = appError.code === 'AUTH_REQUIRED' ? '请先登录后再点赞' : '点赞失败，请重试'
      } finally {
        const done = new Set(likingDynamicIds.value)
        done.delete(item.id)
        likingDynamicIds.value = done
      }
    },
    async toggleFollow() {
      if (isSelf.value) return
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
    async unblockUp() {
      const targetMid = (profile.value?.mid || midRef.value).trim()
      if (!targetMid || unblockPending.value || typeof services.blocklist?.removeUp !== 'function') return
      unblockPending.value = true
      try {
        const updated = await services.blocklist.removeUp(targetMid)
        blocklistStore.replace(updated)
      } finally {
        unblockPending.value = false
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
      const found =
        videos.value.find((item) => item.videoId === videoId)
        ?? collectionArchives.value.find((item) => item.videoId === videoId)
        ?? favoriteResources.value.find((item) => (item.bvid || item.videoId) === videoId || item.videoId === videoId)
        ?? coins.value.find((item) => item.videoId === videoId)
        ?? likes.value.find((item) => item.videoId === videoId)
      if (found) {
        mediaStore.remember({
          mediaKey: found.videoId,
          title: found.title,
          authorName: found.authorName || profile.value?.name || '',
          coverUrl: found.coverId,
        })
      }
      navigate(`/video/${encodeURIComponent(videoId)}`)
    },
    openDynamicVideo(payload: DynamicVideoOpenPayload) {
      if (payload.coverUrl || payload.title) {
        mediaStore.remember({
          mediaKey: payload.videoId,
          title: payload.title,
          authorName: payload.authorName,
          coverUrl: payload.coverUrl,
        })
      }
      navigate(`/video/${encodeURIComponent(payload.videoId)}`)
    },
    openDynamicComments(videoId: string) {
      navigate({ path: `/video/${encodeURIComponent(videoId)}`, query: { tab: 'comments' } })
    },
    adjustCommentCount(payload: DynamicCommentCountDeltaPayload) {
      if (!payload.dynamicId || !payload.delta) return
      dynamics.value = dynamics.value.map((entry) =>
        entry.id === payload.dynamicId
          ? { ...entry, commentCount: Math.max(0, entry.commentCount + payload.delta) }
          : entry,
      )
    },
    adjustFollowingCount(delta: number) {
      if (!profile.value || !delta) return
      profile.value = {
        ...profile.value,
        followingCount: Math.max(0, profile.value.followingCount + delta),
      }
    },
    setFollowMessage(message: string) {
      followRequiresLogin.value = false
      followMessage.value = message
    },
    openUser(mid: string) {
      const trimmed = mid.trim()
      if (!trimmed || trimmed === midRef.value.trim()) return
      navigate(`/space/${encodeURIComponent(trimmed)}`)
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
      activeTab.value = 'videos'
      order.value = 'pubdate'
      keyword.value = ''
      profile.value = null
      resetLazyTabs()
      void actions.load()
    }
  })

  watch(
    () => authStore.status,
    (nextAuth, prevAuth) => {
      if (nextAuth === prevAuth) return
      resetCoinsAndLikes()
      if (activeTab.value === 'coins') {
        void loadVideoCollection('coins', true)
      } else if (activeTab.value === 'likes') {
        void loadVideoCollection('likes', true)
      }
    },
  )

  if (getCurrentInstance()) {
    onActivated(() => { active = true; actions.setLoadMoreTrigger(trigger) })
    onDeactivated(() => { active = false; disconnect() })
    onBeforeUnmount(disconnect)
  }

  const vm = computed<SpacePageViewModel>(() => {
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

    const mapVideoView = (video: VideoCardModel): SpaceVideoView => ({
      videoId: video.videoId,
      title: video.title,
      authorName: video.authorName || p?.name || '',
      authorId: video.authorId ?? undefined,
      coverUrl: video.coverId,
      durationLabel: formatDuration(video.durationMs),
      playCountLabel: formatCount(video.plays),
      danmakuLabel: typeof video.danmakuCount === 'number' && video.danmakuCount > 0 ? formatCount(video.danmakuCount) : undefined,
      pubdateLabel: formatPubdate(video.pubdate),
    })

    const collectionViews: SpaceCollectionCardView[] = collections.value.map((item) => ({
      kind: item.kind,
      id: item.id,
      mid: item.mid,
      title: item.title,
      coverUrl: item.coverUrl,
      description: item.description,
      total: item.total,
      updatedLabel: formatYearMonth(item.updatedAt),
    }))

    const activeCollection: SpaceCollectionDetailView | null = activeCollectionMeta.value
      ? {
          kind: activeCollectionMeta.value.kind,
          id: activeCollectionMeta.value.id,
          title: activeCollectionMeta.value.title,
          description: activeCollectionMeta.value.description,
          total: collectionArchivesTotal.value || activeCollectionMeta.value.total,
          status: collectionArchivesStatus.value,
          items: collectionArchives.value.map(mapVideoView),
          hasMore: collectionArchivesHasMore.value,
          loadingMore: collectionArchivesLoadingMore.value,
          error: collectionArchivesError.value,
        }
      : null

    const favoriteViews: SpaceFavoriteFolderCardView[] = favorites.value.map((item) => ({
      id: item.id,
      mid: item.mid,
      title: item.title,
      intro: item.intro?.trim() ?? '',
      coverUrl: item.coverId ?? '',
      mediaCount: item.mediaCount,
      isSubscribed: Boolean(item.favState),
    }))

    const activeFavorite: SpaceFavoriteDetailView | null = activeFavoriteMeta.value
      ? {
          id: activeFavoriteMeta.value.id,
          mid: activeFavoriteMeta.value.mid,
          title: activeFavoriteMeta.value.title,
          intro: favoriteIntro.value,
          mediaCount: favoriteResourcesTotal.value || activeFavoriteMeta.value.mediaCount,
          isSubscribed: favoriteSubscribed.value,
          subscribePending: favoriteSubscribePending.value,
          subscribeFeedback: favoriteSubscribeFeedback.value,
          subscribeRequiresLogin: favoriteSubscribeRequiresLogin.value,
          status: favoriteResourcesStatus.value,
          items: favoriteResources.value.map((item) => ({
            ...mapVideoView(item),
            videoId: item.bvid || item.videoId,
          })),
          hasMore: favoriteResourcesHasMore.value,
          loadingMore: favoriteResourcesLoadingMore.value,
          error: favoriteResourcesError.value,
        }
      : null

    return {
      mid: midRef.value,
      isSelf: isSelf.value,
      isAuthenticated: authStore.status === 'authenticated',
      activeTab: activeTab.value,
      profileStatus: profileStatus.value,
      profile: profileView,
      profileError: profileError.value,
      followPending: followPending.value,
      followMessage: followMessage.value,
      followRequiresLogin: followRequiresLogin.value,
      isBlocked: blocklistStore.isUpBlocked(p?.mid || midRef.value),
      unblockPending: unblockPending.value,
      order: order.value,
      keyword: keyword.value,
      videosStatus: videosStatus.value,
      videos: videos.value.map(mapVideoView),
      total: total.value,
      hasMore: hasMore.value,
      loadingMore: loadingMore.value,
      videosError: videosError.value,
      videosRequireLogin: videosRequireLogin.value,
      collectionsStatus: collectionsStatus.value,
      collections: collectionViews,
      collectionsHasMore: collectionsHasMore.value,
      collectionsLoadingMore: collectionsLoadingMore.value,
      collectionsError: collectionsError.value,
      activeCollection,
      collectionFeedback: collectionFeedback.value,
      favoritesStatus: favoritesStatus.value,
      favorites: favoriteViews,
      favoritesHasMore: favoritesHasMore.value,
      favoritesLoadingMore: favoritesLoadingMore.value,
      favoritesPrivacyHidden: favoritesPrivacyHidden.value,
      favoritesError: favoritesError.value,
      activeFavorite,
      favoriteFeedback: favoriteFeedback.value,
      dynamicsStatus: dynamicsStatus.value,
      dynamics: dynamics.value,
      dynamicsHasMore: dynamicsHasMore.value,
      dynamicsLoadingMore: dynamicsLoadingMore.value,
      dynamicsRefreshing: dynamicsRefreshing.value,
      dynamicsError: dynamicsError.value,
      likingDynamicIds: likingDynamicIds.value,
      dynamicFeedback: dynamicFeedback.value,
      coins: {
        status: coinsStatus.value,
        items: coins.value.filter((item) => !blocklistStore.isVideoBlocked(item)).map(mapVideoView),
        privacyHidden: coinsPrivacyHidden.value,
        requiresLogin: coinsRequireLogin.value,
        error: coinsError.value,
      } satisfies SpaceVideoCollectionBucketView,
      likes: {
        status: likesStatus.value,
        items: likes.value.filter((item) => !blocklistStore.isVideoBlocked(item)).map(mapVideoView),
        privacyHidden: likesPrivacyHidden.value,
        requiresLogin: likesRequireLogin.value,
        error: likesError.value,
      } satisfies SpaceVideoCollectionBucketView,
    }
  })

  if (getCurrentInstance()) {
    provide(DYNAMIC_COMMENT_COUNT_ADJUST_KEY, actions.adjustCommentCount)
  }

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

function formatYearMonth(ts?: number | null): string {
  if (!ts || !Number.isFinite(ts) || ts <= 0) return ''
  const ms = ts > 1_000_000_000_000 ? ts : ts * 1_000
  const date = new Date(ms)
  if (Number.isNaN(date.getTime())) return ''
  const y = date.getFullYear()
  const m = String(date.getMonth() + 1).padStart(2, '0')
  return `更新于 ${y}-${m}`
}
