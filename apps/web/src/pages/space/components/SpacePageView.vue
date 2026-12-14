<script setup lang="ts">
import { computed, getCurrentInstance, inject, nextTick, onBeforeUnmount, onMounted, ref, watch, type ComponentPublicInstance } from 'vue'
import { ArrowLeft, BookmarkCheck, BookmarkPlus, ChevronDown, ChevronUp, Folder, FolderCog, ListPlus, Lock, Play, Search, User, UserCheck, UserPlus, X } from '@lucide/vue'
import type { DynamicVideoOpenPayload } from '@/components/dynamic/DynamicFeedCard.vue'
import DynamicFeedList, {
  DYNAMIC_COMMENT_COUNT_ADJUST_KEY,
  type DynamicCommentCountDeltaPayload,
} from '@/components/dynamic/DynamicFeedList.vue'
import VideoTile from '@/components/media/VideoTile.vue'
import { EditorialTabs, UiButton, UiIconButton, UiSkeleton, UiSpinner, UiTextField } from '@/components/ui'
import { useInfiniteScroll } from '@/composables/useInfiniteScroll'
import { usePullToRefresh } from '@/composables/usePullToRefresh'
import type {
  SpaceCollectionCardView,
  SpaceFavoriteFolderCardView,
  SpacePageViewModel,
  SpaceTab,
  SpaceVideoCollectionBucketView,
} from '@/pages/space/types'
import type { DynamicFeedItem } from '@/types/dynamic'
import type { SpaceRelationTab, SpaceVideoOrder } from '@/types/space'

const SPACE_TABS = [
  { value: 'videos', label: '投稿' },
  { value: 'collections', label: '合集' },
  { value: 'favorites', label: '收藏' },
  { value: 'dynamics', label: '动态' },
  { value: 'coins', label: '投币' },
  { value: 'likes', label: '点赞' },
]

const ORDER_ITEMS = [
  { value: 'pubdate', label: '最新发布' },
  { value: 'click', label: '最多播放' },
  { value: 'stow', label: '最多收藏' },
]

const props = defineProps<{
  model: SpacePageViewModel
  loadMoreTrigger?: (element: Element | ComponentPublicInstance | null) => void
  refreshDynamicsHandler?: () => Promise<void> | void
}>()

const emit = defineEmits<{
  back: []
  tabChange: [tab: SpaceTab]
  retryProfile: []
  retryVideos: []
  toggleFollow: []
  openFollowGroup: []
  openRelations: [tab: SpaceRelationTab]
  unblockUp: []
  orderChange: [order: SpaceVideoOrder]
  keywordChange: [value: string]
  searchVideos: []
  clearKeyword: []
  loadMore: []
  openVideo: [videoId: string]
  openDynamicVideo: [payload: DynamicVideoOpenPayload]
  openDynamicComments: [videoId: string]
  commentCountDelta: [payload: DynamicCommentCountDeltaPayload]
  openUser: [mid: string]
  retryCollections: []
  loadMoreCollections: []
  openCollection: [col: SpaceCollectionCardView]
  closeCollection: []
  retryCollectionArchives: []
  loadMoreCollectionArchives: []
  playAllCollection: []
  enqueueCollection: []
  retryFavorites: []
  loadMoreFavorites: []
  openFavorite: [folder: SpaceFavoriteFolderCardView]
  closeFavorite: []
  retryFavoriteResources: []
  loadMoreFavoriteResources: []
  playAllFavorite: []
  enqueueFavorite: []
  toggleFavoriteSubscribe: []
  refreshDynamics: []
  retryDynamics: []
  loadMoreDynamics: []
  likeDynamic: [item: DynamicFeedItem]
  retryCoins: []
  retryLikes: []
  goLogin: []
}>()

const avatarBroken = ref(false)
const instance = getCurrentInstance()
const injectedAdjustCommentCount = inject(DYNAMIC_COMMENT_COUNT_ADJUST_KEY, null)

function handleCommentCountDelta(payload: DynamicCommentCountDeltaPayload) {
  emit('commentCountDelta', payload)
  if (!instance?.vnode.props?.onCommentCountDelta) {
    injectedAdjustCommentCount?.(payload)
  }
}
const brokenCovers = ref<Record<string, boolean>>({})
const bioTextRef = ref<HTMLElement | null>(null)
const bioExpanded = ref(false)
const bioOverflowing = ref(false)
const primaryTabsWrapRef = ref<HTMLElement | null>(null)
const primaryTabsOverflowLeft = ref(false)
const primaryTabsOverflowRight = ref(false)

let bioResizeObserver: ResizeObserver | null = null
let tabsResizeObserver: ResizeObserver | null = null
let primaryTabsScroller: HTMLElement | null = null

function measureBioOverflow() {
  const el = bioTextRef.value
  if (!el || bioExpanded.value) return
  if (el.clientHeight > 0) {
    bioOverflowing.value = el.scrollHeight > el.clientHeight + 1
  } else {
    bioOverflowing.value = false
  }
}

function toggleBioExpanded() {
  bioExpanded.value = !bioExpanded.value
  if (!bioExpanded.value) {
    void nextTick(() => {
      measureBioOverflow()
    })
  }
}

function updatePrimaryTabsOverflow() {
  const el = primaryTabsScroller
  if (!el) {
    primaryTabsOverflowLeft.value = false
    primaryTabsOverflowRight.value = false
    return
  }
  const maxScroll = el.scrollWidth - el.clientWidth
  if (maxScroll <= 1) {
    primaryTabsOverflowLeft.value = false
    primaryTabsOverflowRight.value = false
    return
  }
  primaryTabsOverflowLeft.value = el.scrollLeft > 1
  primaryTabsOverflowRight.value = el.scrollLeft < maxScroll - 1
}

function detachPrimaryTabsScroller() {
  if (primaryTabsScroller) {
    primaryTabsScroller.removeEventListener('scroll', updatePrimaryTabsOverflow)
    primaryTabsScroller = null
  }
  tabsResizeObserver?.disconnect()
}

function attachPrimaryTabsScroller() {
  detachPrimaryTabsScroller()
  const el = primaryTabsWrapRef.value?.querySelector<HTMLElement>('.editorial-tabs') ?? null
  if (!el) {
    primaryTabsOverflowLeft.value = false
    primaryTabsOverflowRight.value = false
    return
  }
  primaryTabsScroller = el
  el.addEventListener('scroll', updatePrimaryTabsOverflow, { passive: true })
  if (typeof ResizeObserver !== 'undefined') {
    if (!tabsResizeObserver) {
      tabsResizeObserver = new ResizeObserver(() => {
        updatePrimaryTabsOverflow()
      })
    }
    tabsResizeObserver.observe(el)
  }
  updatePrimaryTabsOverflow()
}

watch(() => props.model.profile?.avatarUrl, () => { avatarBroken.value = false })
watch(() => props.model.mid, () => {
  brokenCovers.value = {}
  bioExpanded.value = false
})
watch(() => props.model.profile?.sign, () => {
  bioExpanded.value = false
  bioOverflowing.value = false
  void nextTick(() => {
    measureBioOverflow()
  })
})
watch(
  [bioTextRef, () => props.model.profile?.sign] as const,
  ([el]) => {
    bioResizeObserver?.disconnect()
    if (el && typeof ResizeObserver !== 'undefined') {
      if (!bioResizeObserver) {
        bioResizeObserver = new ResizeObserver(() => {
          measureBioOverflow()
        })
      }
      bioResizeObserver.observe(el)
    }
    void nextTick(() => {
      measureBioOverflow()
    })
  },
  { immediate: true },
)

onMounted(() => {
  void nextTick(() => {
    measureBioOverflow()
    attachPrimaryTabsScroller()
  })
  if (typeof window !== 'undefined') {
    window.addEventListener('resize', updatePrimaryTabsOverflow)
  }
})

onBeforeUnmount(() => {
  bioResizeObserver?.disconnect()
  bioResizeObserver = null
  detachPrimaryTabsScroller()
  tabsResizeObserver = null
  if (typeof window !== 'undefined') {
    window.removeEventListener('resize', updatePrimaryTabsOverflow)
  }
})

function markCoverBroken(key: string) {
  brokenCovers.value = { ...brokenCovers.value, [key]: true }
}

const EMPTY_VIDEO_COLLECTION: SpaceVideoCollectionBucketView = {
  status: 'idle',
  items: [],
  privacyHidden: false,
  requiresLogin: false,
  error: null,
}

const activeVideoCollectionKind = computed<'coins' | 'likes' | null>(() => {
  if (props.model.activeTab === 'coins') return 'coins'
  if (props.model.activeTab === 'likes') return 'likes'
  return null
})

const activeVideoCollection = computed<SpaceVideoCollectionBucketView>(() => {
  if (props.model.activeTab === 'coins') return props.model.coins ?? EMPTY_VIDEO_COLLECTION
  if (props.model.activeTab === 'likes') return props.model.likes ?? EMPTY_VIDEO_COLLECTION
  return EMPTY_VIDEO_COLLECTION
})

function onTabChange(value: string | number) {
  const next = String(value)
  if (
    next === 'videos'
    || next === 'collections'
    || next === 'favorites'
    || next === 'dynamics'
    || next === 'coins'
    || next === 'likes'
  ) {
    infinite.resetAutoFills()
    emit('tabChange', next)
  }
}

function onOrderChange(value: string | number) {
  const next = String(value)
  if (next === 'click' || next === 'stow' || next === 'pubdate') {
    infinite.resetAutoFills()
    emit('orderChange', next)
  }
}

function formatEpisodeIndex(index: number): string {
  return String(index + 1).padStart(2, '0')
}

const pull = usePullToRefresh({
  minRefreshMs: 220,
  enabled: () =>
    props.model.activeTab === 'dynamics'
    && !(props.model.dynamicsStatus === 'loading' && props.model.dynamics.length === 0),
  async onRefresh() {
    if (props.refreshDynamicsHandler) {
      await props.refreshDynamicsHandler()
    } else {
      emit('refreshDynamics')
    }
  },
})

const infinite = useInfiniteScroll({
  hasMore: () => {
    if (props.model.activeTab === 'videos') {
      return props.model.hasMore && !props.model.videosError
    }
    if (props.model.activeTab === 'collections') {
      if (props.model.activeCollection) {
        return props.model.activeCollection.hasMore && !props.model.activeCollection.error
      }
      return props.model.collectionsHasMore && !props.model.collectionsError
    }
    if (props.model.activeTab === 'favorites') {
      if (props.model.activeFavorite) {
        return props.model.activeFavorite.hasMore && !props.model.activeFavorite.error
      }
      return (
        props.model.favoritesHasMore
        && !props.model.favoritesError
        && !props.model.favoritesPrivacyHidden
      )
    }
    return props.model.dynamicsHasMore && !props.model.dynamicsError
  },
  loading: () => {
    if (props.model.activeTab === 'videos') {
      return props.model.loadingMore || props.model.videosStatus === 'loading'
    }
    if (props.model.activeTab === 'collections') {
      if (props.model.activeCollection) {
        return props.model.activeCollection.loadingMore || props.model.activeCollection.status === 'loading'
      }
      return props.model.collectionsLoadingMore || props.model.collectionsStatus === 'loading'
    }
    if (props.model.activeTab === 'favorites') {
      if (props.model.activeFavorite) {
        return props.model.activeFavorite.loadingMore || props.model.activeFavorite.status === 'loading'
      }
      return props.model.favoritesLoadingMore || props.model.favoritesStatus === 'loading'
    }
    return props.model.dynamicsLoadingMore || props.model.dynamicsStatus === 'loading'
  },
  refreshing: () =>
    props.model.activeTab === 'dynamics'
    && (props.model.dynamicsRefreshing || pull.state.value === 'refreshing'),
  onLoadMore() {
    if (props.model.activeTab === 'videos') {
      emit('loadMore')
    } else if (props.model.activeTab === 'collections') {
      if (props.model.activeCollection) emit('loadMoreCollectionArchives')
      else emit('loadMoreCollections')
    } else if (props.model.activeTab === 'favorites') {
      if (props.model.activeFavorite) emit('loadMoreFavoriteResources')
      else emit('loadMoreFavorites')
    } else {
      emit('loadMoreDynamics')
    }
  },
})
</script>

<template>
  <section class="space-page" aria-label="UP 主空间">
    <div class="space-nav">
      <UiButton class="text-button space-back-btn" aria-label="返回" @click="emit('back')">
        <ArrowLeft aria-hidden="true" />
        <span>返回</span>
      </UiButton>
    </div>

    <header class="profile-header" :aria-busy="model.profileStatus === 'loading'">
      <div v-if="model.profileStatus === 'loading'" class="profile-skeleton">
        <UiSkeleton width="4rem" height="4rem" class="avatar-skeleton" label="正在加载 UP 主信息" />
        <div class="profile-skeleton-body">
          <UiSkeleton width="10rem" height="1.2rem" />
          <UiSkeleton :lines="2" />
        </div>
      </div>

      <div v-else-if="model.profileStatus === 'error' || !model.profile" class="profile-error" role="alert">
        <p>{{ model.profileError || '暂时无法加载 UP 主信息' }}</p>
        <UiButton @click="emit('retryProfile')">重试</UiButton>
      </div>

      <template v-else>
        <div class="profile-main" :class="{ 'is-self': model.isSelf }">
          <div class="avatar-wrap">
            <img
              v-if="model.profile.avatarUrl && !avatarBroken"
              :src="model.profile.avatarUrl"
              :alt="model.profile.name"
              class="avatar"
              @error="avatarBroken = true"
            />
            <span v-else class="avatar-fallback" aria-hidden="true"><User /></span>
          </div>

          <div class="profile-info">
            <h1>{{ model.profile.name }}</h1>
            <div
              v-if="model.profile.sign"
              class="bio-wrap"
              :class="{ 'is-expanded': bioExpanded }"
            >
              <p ref="bioTextRef" class="bio">{{ model.profile.sign }}</p>
              <button
                v-if="bioOverflowing || bioExpanded"
                type="button"
                class="bio-toggle"
                :aria-expanded="bioExpanded"
                data-testid="space-bio-toggle"
                @click="toggleBioExpanded"
              >
                <span>{{ bioExpanded ? '收起' : '展开' }}</span>
                <ChevronUp v-if="bioExpanded" class="bio-toggle-icon" aria-hidden="true" />
                <ChevronDown v-else class="bio-toggle-icon" aria-hidden="true" />
              </button>
            </div>
            <p class="stats-inline" data-testid="space-stats-inline">
              <button
                type="button"
                class="stat-trigger"
                data-testid="space-fans-trigger"
                :aria-label="`查看粉丝列表，共 ${model.profile.fansLabel} 位粉丝`"
                @click="emit('openRelations', 'followers')"
              >
                <span class="stat-label">粉丝</span>
                <span class="stat-value">{{ model.profile.fansLabel }}</span>
              </button>
              <span class="stat-dot" aria-hidden="true">·</span>
              <button
                type="button"
                class="stat-trigger"
                data-testid="space-following-trigger"
                :aria-label="`查看关注列表，共关注 ${model.profile.followingCountLabel} 位 UP 主`"
                @click="emit('openRelations', 'followings')"
              >
                <span class="stat-label">关注</span>
                <span class="stat-value">{{ model.profile.followingCountLabel }}</span>
              </button>
              <span class="stat-dot" aria-hidden="true">·</span>
              <span class="stat-static">获赞 <span class="stat-value-static">{{ model.profile.likeNumLabel }}</span></span>
            </p>
          </div>

          <div v-if="!model.isSelf" class="profile-actions">
            <UiButton
              class="follow-btn"
              :class="{ primary: !model.profile.following }"
              :disabled="model.followPending"
              @click="emit('toggleFollow')"
            >
              <UserCheck v-if="model.profile.following" />
              <UserPlus v-else />
              <span>{{ model.profile.following ? '已关注' : '关注' }}</span>
            </UiButton>
            <UiButton
              v-if="model.isAuthenticated && model.profile.following"
              class="space-group-btn"
              aria-label="设置关注分组"
              title="设置关注分组"
              data-testid="space-follow-group-btn"
              :disabled="model.followPending"
              @click="emit('openFollowGroup')"
            >
              <FolderCog aria-hidden="true" />
              <span>分组</span>
            </UiButton>
          </div>
        </div>

        <div v-if="model.followMessage" class="follow-message" role="status">
          <span>{{ model.followMessage }}</span>
          <UiButton v-if="model.followRequiresLogin" class="text-button" @click="emit('goLogin')">去登录</UiButton>
        </div>

        <div v-if="model.isBlocked" class="blocked-banner" role="status" data-testid="space-blocked-banner">
          <span>已屏蔽此 UP 主（推荐与搜索中将隐藏其内容）</span>
          <button
            type="button"
            class="inline-link-btn"
            :disabled="model.unblockPending"
            data-testid="space-unblock-btn"
            @click="emit('unblockUp')"
          >
            取消屏蔽
          </button>
        </div>
      </template>
    </header>

    <div
      ref="primaryTabsWrapRef"
      class="space-primary-tabs-wrap"
      :class="{
        'is-overflow-left': primaryTabsOverflowLeft,
        'is-overflow-right': primaryTabsOverflowRight,
      }"
      data-no-pull-refresh="true"
    >
      <EditorialTabs
        class="space-primary-tabs"
        borderless
        aria-label="UP 主空间分类"
        :model-value="model.activeTab"
        :items="SPACE_TABS"
        @change="onTabChange"
      />
    </div>

    <!-- Tab 1: 投稿 -->
    <section v-if="model.activeTab === 'videos'" class="videos-section" aria-label="TA 的投稿">
      <div class="videos-controls">
        <EditorialTabs
          class="order-tabs"
          borderless
          aria-label="投稿排序"
          :model-value="model.order"
          :items="ORDER_ITEMS"
          @change="onOrderChange"
        />
        <form class="space-search" role="search" @submit.prevent="emit('searchVideos')">
          <Search class="search-icon" aria-hidden="true" />
          <UiTextField
            class="space-search-input"
            type="search"
            aria-label="在空间内搜索投稿"
            :placeholder="model.isSelf ? '搜索我的投稿' : '搜索 TA 的投稿'"
            :model-value="model.keyword"
            @update:model-value="emit('keywordChange', $event)"
          />
          <UiIconButton
            v-if="model.keyword"
            class="clear-btn"
            aria-label="清空空间搜索词"
            @click="emit('clearKeyword')"
          >
            <X />
          </UiIconButton>
        </form>
      </div>

      <div v-if="model.videosStatus === 'loading'" class="space-grid" aria-busy="true" aria-label="正在加载投稿列表">
        <article v-for="index in 8" :key="`skeleton-${index}`" class="space-skeleton">
          <UiSkeleton cover />
          <UiSkeleton :lines="2" />
        </article>
      </div>

      <div v-else-if="model.videosStatus === 'error'" class="videos-error" role="alert">
        <p>{{ model.videosError || '暂时无法加载投稿列表' }}</p>
        <div class="error-actions">
          <UiButton v-if="model.videosRequireLogin" class="primary" @click="emit('goLogin')">去登录</UiButton>
          <UiButton @click="emit('retryVideos')">重试</UiButton>
        </div>
      </div>

      <div v-else-if="model.videosStatus === 'empty'" class="empty-state">
        <p>{{ model.keyword ? '没有找到匹配的投稿' : (model.isSelf ? '暂无公开投稿' : '该 UP 主暂无公开投稿') }}</p>
        <UiButton v-if="model.keyword" class="text-button" @click="emit('clearKeyword')">清除搜索词</UiButton>
      </div>

      <template v-else>
        <div class="space-grid" :aria-busy="model.loadingMore" aria-label="UP 主投稿视频">
          <VideoTile
            v-for="video in model.videos"
            :key="video.videoId"
            :video="video"
            hide-author
            :subtitle="video.pubdateLabel"
            :play-count-label="video.playCountLabel"
            @open="emit('openVideo', $event)"
          />
        </div>

        <div v-if="model.videosError && model.videos.length" class="inline-error" role="alert">
          <span>{{ model.videosError }}</span>
          <button type="button" class="inline-link-btn" @click="emit('loadMore')">点击重试</button>
        </div>

        <div :ref="infinite.setSentinel" class="infinite-sentinel" aria-hidden="true" />
        <div v-if="model.loadingMore" class="stream-loading" role="status" aria-label="正在加载更多投稿">
          <UiSpinner class="stream-spinner" />
        </div>
        <p v-else-if="!model.hasMore" class="space-end">共 {{ model.total || model.videos.length }} 条投稿</p>
      </template>
    </section>

    <!-- Tab 2: 合集 -->
    <section v-else-if="model.activeTab === 'collections'" class="collections-section" aria-label="TA 的合集">
      <template v-if="model.activeCollection">
        <div class="collection-detail" data-testid="space-collection-detail">
          <button
            type="button"
            class="collection-back-btn"
            data-testid="collection-back-btn"
            @click="emit('closeCollection')"
          >
            <ArrowLeft aria-hidden="true" />
            <span>返回合集列表</span>
          </button>

          <div class="collection-detail-head">
            <div class="collection-detail-meta">
              <h2>{{ model.activeCollection.title }}</h2>
              <p class="collection-detail-sub">共 {{ model.activeCollection.total }} 集</p>
              <p v-if="model.activeCollection.description" class="collection-detail-desc">
                {{ model.activeCollection.description }}
              </p>
            </div>
            <div class="collection-detail-actions">
              <UiButton
                class="primary collection-action-btn"
                :disabled="model.activeCollection.items.length === 0"
                data-testid="collection-play-all"
                @click="emit('playAllCollection')"
              >
                <Play aria-hidden="true" />
                <span>播放全部</span>
              </UiButton>
              <button
                type="button"
                class="collection-enqueue-btn"
                :disabled="model.activeCollection.items.length === 0"
                data-testid="collection-enqueue-all"
                @click="emit('enqueueCollection')"
              >
                <ListPlus aria-hidden="true" />
                <span>加入队列</span>
              </button>
            </div>
          </div>

          <p v-if="model.collectionFeedback" class="collection-feedback" role="status">
            {{ model.collectionFeedback }}
          </p>

          <div v-if="model.activeCollection.status === 'loading'" class="episode-skeletons" aria-busy="true">
            <UiSkeleton v-for="i in 5" :key="i" height="3.25rem" label="正在加载合集剧集" />
          </div>

          <div v-else-if="model.activeCollection.status === 'error'" class="videos-error" role="alert">
            <p>{{ model.activeCollection.error || '暂时无法加载合集剧集' }}</p>
            <UiButton @click="emit('retryCollectionArchives')">重试</UiButton>
          </div>

          <div v-else-if="model.activeCollection.status === 'empty'" class="empty-state">
            <p>该合集暂无公开剧集</p>
          </div>

          <template v-else>
            <ol class="episode-list" aria-label="合集剧集列表">
              <li v-for="(ep, idx) in model.activeCollection.items" :key="ep.videoId" class="episode-item">
                <button
                  type="button"
                  class="episode-row"
                  @click="emit('openVideo', ep.videoId)"
                >
                  <span class="episode-num">{{ formatEpisodeIndex(idx) }}</span>
                  <span class="episode-thumb">
                    <img
                      v-if="ep.coverUrl && !brokenCovers[`ep-${ep.videoId}`]"
                      :src="ep.coverUrl"
                      alt=""
                      loading="lazy"
                      @error="markCoverBroken(`ep-${ep.videoId}`)"
                    />
                  </span>
                  <span class="episode-body">
                    <span class="episode-title">{{ ep.title }}</span>
                    <span v-if="ep.playCountLabel" class="episode-meta">{{ ep.playCountLabel }}播放</span>
                  </span>
                  <span class="episode-duration">{{ ep.durationLabel }}</span>
                </button>
              </li>
            </ol>

            <div
              v-if="model.activeCollection.error && model.activeCollection.items.length"
              class="inline-error"
              role="alert"
            >
              <span>{{ model.activeCollection.error }}</span>
              <button type="button" class="inline-link-btn" @click="emit('loadMoreCollectionArchives')">
                点击重试
              </button>
            </div>

            <div :ref="infinite.setSentinel" class="infinite-sentinel" aria-hidden="true" />
            <div v-if="model.activeCollection.loadingMore" class="stream-loading" role="status">
              <UiSpinner class="stream-spinner" />
            </div>
            <p v-else-if="!model.activeCollection.hasMore" class="space-end">
              共 {{ model.activeCollection.total || model.activeCollection.items.length }} 集
            </p>
          </template>
        </div>
      </template>

      <template v-else>
        <div
          v-if="model.collectionsStatus === 'loading' || model.collectionsStatus === 'idle'"
          class="space-grid"
          aria-busy="true"
          aria-label="正在加载合集列表"
        >
          <article v-for="index in 4" :key="`col-sk-${index}`" class="space-skeleton">
            <UiSkeleton cover />
            <UiSkeleton :lines="2" />
          </article>
        </div>

        <div v-else-if="model.collectionsStatus === 'error'" class="videos-error" role="alert">
          <p>{{ model.collectionsError || '暂时无法加载合集列表' }}</p>
          <UiButton @click="emit('retryCollections')">重试</UiButton>
        </div>

        <div v-else-if="model.collectionsStatus === 'empty'" class="empty-state">
          <p>{{ model.isSelf ? '暂无合集或视频列表' : '该 UP 主暂无合集或视频列表' }}</p>
        </div>

        <template v-else>
          <div class="collection-grid" data-testid="space-collection-grid">
            <button
              v-for="col in model.collections"
              :key="`${col.kind}-${col.id}`"
              type="button"
              class="collection-card"
              data-testid="space-collection-card"
              @click="emit('openCollection', col)"
            >
              <span class="collection-cover">
                <img
                  v-if="col.coverUrl && !brokenCovers[`col-${col.kind}-${col.id}`]"
                  :src="col.coverUrl"
                  alt=""
                  loading="lazy"
                  @error="markCoverBroken(`col-${col.kind}-${col.id}`)"
                />
                <span class="collection-count-badge">共 {{ col.total }} 集</span>
              </span>
              <span class="collection-info">
                <span class="collection-title">{{ col.title }}</span>
                <span class="collection-sub">
                  {{ col.updatedLabel || (col.kind === 'season' ? '合集' : '视频列表') }}
                </span>
              </span>
            </button>
          </div>

          <div :ref="infinite.setSentinel" class="infinite-sentinel" aria-hidden="true" />
          <div v-if="model.collectionsLoadingMore" class="stream-loading" role="status">
            <UiSpinner class="stream-spinner" />
          </div>
          <p v-else-if="!model.collectionsHasMore" class="space-end">
            共 {{ model.collections.length }} 个合集
          </p>
        </template>
      </template>
    </section>

    <!-- Tab 3: 收藏 -->
    <section
      v-else-if="model.activeTab === 'favorites'"
      class="favorites-section"
      aria-label="TA 的公开收藏夹"
      data-testid="space-favorites-section"
    >
      <template v-if="model.activeFavorite">
        <div class="space-fav-detail" data-testid="space-favorite-detail">
          <button
            type="button"
            class="collection-back-btn"
            data-testid="favorite-back-btn"
            @click="emit('closeFavorite')"
          >
            <ArrowLeft aria-hidden="true" />
            <span>返回收藏夹列表</span>
          </button>

          <div class="collection-detail-head space-fav-detail-head">
            <div class="collection-detail-meta">
              <h2>{{ model.activeFavorite.title }}</h2>
              <p class="collection-detail-sub">共 {{ model.activeFavorite.mediaCount }} 个视频</p>
              <p v-if="model.activeFavorite.intro" class="collection-detail-desc space-fav-detail-desc">
                {{ model.activeFavorite.intro }}
              </p>
            </div>
            <div class="collection-detail-actions space-fav-detail-actions">
              <UiButton
                class="primary collection-action-btn"
                :disabled="model.activeFavorite.items.length === 0"
                data-testid="favorite-play-all"
                @click="emit('playAllFavorite')"
              >
                <Play aria-hidden="true" />
                <span>播放全部</span>
              </UiButton>
              <button
                type="button"
                class="collection-enqueue-btn"
                :disabled="model.activeFavorite.items.length === 0"
                data-testid="favorite-enqueue-all"
                @click="emit('enqueueFavorite')"
              >
                <ListPlus aria-hidden="true" />
                <span>加入队列</span>
              </button>
              <button
                v-if="!model.isSelf"
                type="button"
                class="space-fav-subscribe-btn"
                :class="{ 'is-subscribed': model.activeFavorite.isSubscribed }"
                :disabled="model.activeFavorite.subscribePending"
                :aria-pressed="model.activeFavorite.isSubscribed"
                data-testid="space-fav-subscribe-btn"
                @click="emit('toggleFavoriteSubscribe')"
              >
                <BookmarkCheck v-if="model.activeFavorite.isSubscribed" aria-hidden="true" />
                <BookmarkPlus v-else aria-hidden="true" />
                <span>{{ model.activeFavorite.isSubscribed ? '已订阅' : '订阅收藏夹' }}</span>
              </button>
            </div>
          </div>

          <div
            v-if="model.activeFavorite.subscribeFeedback"
            class="follow-message space-fav-subscribe-feedback"
            role="status"
            data-testid="space-fav-subscribe-feedback"
          >
            <span>{{ model.activeFavorite.subscribeFeedback }}</span>
            <UiButton
              v-if="model.activeFavorite.subscribeRequiresLogin"
              class="text-button"
              data-testid="space-fav-subscribe-login"
              @click="emit('goLogin')"
            >
              去登录
            </UiButton>
          </div>

          <p v-if="model.favoriteFeedback" class="collection-feedback" role="status" data-testid="space-fav-feedback">
            {{ model.favoriteFeedback }}
          </p>

          <div
            v-if="model.activeFavorite.status === 'loading'"
            class="space-grid"
            aria-busy="true"
            aria-label="正在加载收藏夹视频"
          >
            <article v-for="index in 6" :key="`fav-vid-sk-${index}`" class="space-skeleton">
              <UiSkeleton cover />
              <UiSkeleton :lines="2" />
            </article>
          </div>

          <div v-else-if="model.activeFavorite.status === 'error'" class="videos-error" role="alert">
            <p>{{ model.activeFavorite.error || '暂时无法加载收藏夹视频' }}</p>
            <UiButton @click="emit('retryFavoriteResources')">重试</UiButton>
          </div>

          <div v-else-if="model.activeFavorite.status === 'empty'" class="empty-state">
            <p>该收藏夹暂无公开视频</p>
          </div>

          <template v-else>
            <div class="space-grid" data-testid="space-favorite-videos-grid">
              <VideoTile
                v-for="video in model.activeFavorite.items"
                :key="video.videoId"
                :video="video"
                menu-remove-label=""
                :play-count-label="video.playCountLabel"
                @open="emit('openVideo', $event)"
              />
            </div>

            <div v-if="model.activeFavorite.error && model.activeFavorite.items.length" class="inline-error" role="alert">
              <span>{{ model.activeFavorite.error }}</span>
              <button type="button" class="inline-link-btn" @click="emit('loadMoreFavoriteResources')">
                点击重试
              </button>
            </div>

            <div :ref="infinite.setSentinel" class="infinite-sentinel" aria-hidden="true" />
            <div v-if="model.activeFavorite.loadingMore" class="stream-loading" role="status">
              <UiSpinner class="stream-spinner" />
            </div>
            <p v-else-if="!model.activeFavorite.hasMore" class="space-end">
              共 {{ model.activeFavorite.mediaCount || model.activeFavorite.items.length }} 个视频
            </p>
          </template>
        </div>
      </template>

      <template v-else>
        <div
          v-if="model.favoritesStatus === 'loading' || model.favoritesStatus === 'idle'"
          class="space-fav-grid"
          aria-busy="true"
          aria-label="正在加载公开收藏夹"
        >
          <article v-for="index in 4" :key="`fav-sk-${index}`" class="space-skeleton">
            <UiSkeleton cover />
            <UiSkeleton :lines="2" />
          </article>
        </div>

        <div v-else-if="model.favoritesStatus === 'error'" class="videos-error" role="alert">
          <p>{{ model.favoritesError || '暂时无法加载公开收藏夹' }}</p>
          <UiButton @click="emit('retryFavorites')">重试</UiButton>
        </div>

        <div
          v-else-if="model.favoritesPrivacyHidden"
          class="space-fav-privacy-card"
          role="status"
          data-testid="space-favorites-privacy"
        >
          <Lock class="space-fav-privacy-icon" aria-hidden="true" />
          <p class="space-fav-privacy-title">该 UP 主未公开收藏夹</p>
          <p class="space-fav-privacy-hint">该用户已隐藏收藏夹，受隐私设置保护</p>
        </div>

        <div v-else-if="model.favoritesStatus === 'empty' || model.favorites.length === 0" class="empty-state" data-testid="space-favorites-empty">
          <p>{{ model.isSelf ? '暂无公开收藏夹' : '该 UP 主暂无公开收藏夹' }}</p>
        </div>

        <template v-else>
          <div class="space-fav-grid" data-testid="space-favorites-grid">
            <button
              v-for="folder in model.favorites"
              :key="folder.id"
              type="button"
              class="space-fav-card"
              data-testid="space-favorite-card"
              @click="emit('openFavorite', folder)"
            >
              <span class="space-fav-cover">
                <img
                  v-if="folder.coverUrl && !brokenCovers[`fav-${folder.id}`]"
                  :src="folder.coverUrl"
                  alt=""
                  loading="lazy"
                  decoding="async"
                  @error="markCoverBroken(`fav-${folder.id}`)"
                />
                <Folder v-else class="space-fav-cover-fallback" aria-hidden="true" />
              </span>
              <span class="space-fav-info">
                <span class="space-fav-title">{{ folder.title }}</span>
                <span class="space-fav-sub">共 {{ folder.mediaCount }} 个视频</span>
              </span>
            </button>
          </div>

          <div v-if="model.favoritesError && model.favorites.length" class="inline-error" role="alert">
            <span>{{ model.favoritesError }}</span>
            <button type="button" class="inline-link-btn" @click="emit('loadMoreFavorites')">
              点击重试
            </button>
          </div>

          <div :ref="infinite.setSentinel" class="infinite-sentinel" aria-hidden="true" />
          <div v-if="model.favoritesLoadingMore" class="stream-loading" role="status">
            <UiSpinner class="stream-spinner" />
          </div>
          <p v-else-if="!model.favoritesHasMore" class="space-end">
            共 {{ model.favorites.length }} 个公开收藏夹
          </p>
        </template>
      </template>
    </section>

    <!-- Tab 4: 动态 -->
    <section v-else-if="model.activeTab === 'dynamics'" class="dynamics-section" aria-label="TA 的动态">
      <div
        class="pull-indicator"
        :class="{ 'is-visible': pull.state.value !== 'idle', 'is-armed': pull.state.value === 'armed' }"
        role="status"
        aria-live="polite"
      >
        <template v-if="pull.state.value === 'refreshing'">
          <UiSpinner class="pull-spinner" />
          <span class="pull-label">{{ pull.indicatorText.value }}</span>
        </template>
        <template v-else-if="pull.state.value !== 'idle'">
          <span class="pull-track" aria-hidden="true">
            <span class="pull-fill" :style="{ transform: `scaleX(${pull.progress.value})` }" />
          </span>
          <span class="pull-label">{{ pull.indicatorText.value }}</span>
        </template>
      </div>

      <div class="dynamics-content" :style="pull.contentStyle.value">
        <p v-if="model.dynamicFeedback" class="collection-feedback" role="status">
          {{ model.dynamicFeedback }}
        </p>

        <DynamicFeedList
          :items="model.dynamics"
          :loading="model.dynamicsStatus === 'loading' || model.dynamicsStatus === 'idle'"
          :loading-more="model.dynamicsLoadingMore"
          :has-more="model.dynamicsHasMore"
          :error="model.dynamicsError"
          :empty-text="model.isSelf ? '暂无公开动态' : '该 UP 主暂无公开动态'"
          :liking-ids="model.likingDynamicIds"
          @open-video="emit('openDynamicVideo', $event)"
          @open-video-id="emit('openVideo', $event)"
          @open-user="emit('openUser', $event)"
          @open-comments="emit('openDynamicComments', $event)"
          @comment-count-delta="handleCommentCountDelta"
          @like="emit('likeDynamic', $event)"
          @retry="emit('retryDynamics')"
        >
          <template #footer>
            <div v-if="model.dynamicsError && model.dynamics.length" class="inline-error" role="alert">
              <span>{{ model.dynamicsError }}</span>
              <button type="button" class="inline-link-btn" @click="emit('loadMoreDynamics')">点击重试</button>
            </div>
            <div :ref="infinite.setSentinel" class="infinite-sentinel" aria-hidden="true" />
          </template>
        </DynamicFeedList>
      </div>
    </section>

    <!-- Tab 5 & 6: 投币 / 点赞 (official lazy video collections) -->
    <section
      v-else-if="activeVideoCollectionKind"
      class="videos-section"
      :aria-label="activeVideoCollectionKind === 'coins' ? '最近投币' : '最近点赞'"
    >
      <div
        v-if="activeVideoCollection.status === 'loading' || activeVideoCollection.status === 'idle'"
        class="space-grid"
        aria-busy="true"
        :aria-label="activeVideoCollectionKind === 'coins' ? '正在加载最近投币视频' : '正在加载最近点赞视频'"
      >
        <article v-for="index in 8" :key="`${activeVideoCollectionKind}-sk-${index}`" class="space-skeleton">
          <UiSkeleton cover />
          <UiSkeleton :lines="2" />
        </article>
      </div>

      <div
        v-else-if="activeVideoCollection.status === 'privacy' || activeVideoCollection.privacyHidden"
        class="space-fav-privacy-card"
        role="status"
        :data-testid="`space-${activeVideoCollectionKind}-privacy`"
      >
        <Lock class="space-fav-privacy-icon" aria-hidden="true" />
        <p class="space-fav-privacy-title">
          {{ activeVideoCollectionKind === 'coins' ? '该用户已隐藏最近投币的视频' : '该用户已隐藏最近点赞的视频' }}
        </p>
        <p class="space-fav-privacy-hint">受对方空间隐私设置保护</p>
      </div>

      <div
        v-else-if="activeVideoCollection.status === 'auth' || activeVideoCollection.requiresLogin"
        class="space-fav-privacy-card"
        role="status"
        :data-testid="`space-${activeVideoCollectionKind}-login`"
      >
        <Lock class="space-fav-privacy-icon" aria-hidden="true" />
        <p class="space-fav-privacy-title">
          {{ activeVideoCollectionKind === 'coins' ? '登录后可查看最近投币的视频' : '登录后可查看最近点赞的视频' }}
        </p>
        <UiButton
          class="primary space-collection-login-btn"
          @click="emit('goLogin')"
        >
          去登录
        </UiButton>
      </div>

      <div
        v-else-if="activeVideoCollection.status === 'error'"
        class="videos-error"
        role="alert"
        :data-testid="`space-${activeVideoCollectionKind}-error`"
      >
        <p>
          {{
            activeVideoCollection.error
              || (activeVideoCollectionKind === 'coins' ? '暂时无法加载最近投币视频' : '暂时无法加载最近点赞视频')
          }}
        </p>
        <UiButton @click="activeVideoCollectionKind === 'coins' ? emit('retryCoins') : emit('retryLikes')">
          重试
        </UiButton>
      </div>

      <div
        v-else-if="activeVideoCollection.status === 'empty' || activeVideoCollection.items.length === 0"
        class="empty-state"
        :data-testid="`space-${activeVideoCollectionKind}-empty`"
      >
        <p v-if="model.isSelf">
          {{ activeVideoCollectionKind === 'coins' ? '你近期还没有投币记录' : '你近期还没有点赞记录' }}
        </p>
        <p v-else>
          {{ activeVideoCollectionKind === 'coins' ? '暂无公开的最近投币视频' : '暂无公开的最近点赞视频' }}
        </p>
      </div>

      <template v-else>
        <div
          class="space-grid"
          :data-testid="`space-${activeVideoCollectionKind}-grid`"
          :aria-label="activeVideoCollectionKind === 'coins' ? '最近投币视频' : '最近点赞视频'"
        >
          <VideoTile
            v-for="video in activeVideoCollection.items"
            :key="video.videoId"
            :video="video"
            :author-id="video.authorId"
            :play-count-label="video.playCountLabel"
            @open="emit('openVideo', $event)"
          />
        </div>
        <p class="space-end">
          共 {{ activeVideoCollection.items.length }} 个{{ activeVideoCollectionKind === 'coins' ? '最近投币' : '最近点赞' }}视频
        </p>
      </template>
    </section>
  </section>
</template>

<style scoped>
.space-page { display: grid; grid-template-columns: minmax(0, 1fr); gap: 1.25rem; align-content: start; min-width: 0; }
.space-nav { display: flex; align-items: center; gap: .5rem; }
.space-back-btn { padding: .35rem .8rem .35rem .55rem; min-height: 2.25rem; border-radius: var(--radius-pill, 999px); }

.profile-header {
  display: grid;
  gap: .95rem;
  padding: 1.25rem 1.5rem;
  border-radius: var(--radius-lg, 1rem);
  background: var(--surface-1, var(--surface));
  border: 1px solid var(--border-subtle, var(--line));
  box-shadow: var(--shadow-sm);
}
.profile-main { display: grid; grid-template-columns: auto minmax(0, 1fr) auto; align-items: start; gap: 1.25rem; }
.profile-main.is-self { grid-template-columns: auto minmax(0, 1fr); }
.avatar-wrap {
  width: 4rem;
  height: 4rem;
  border-radius: 50%;
  overflow: hidden;
  border: 2px solid var(--border-subtle, var(--line));
  background: var(--surface-2, var(--soft));
  display: grid;
  place-items: center;
  flex-shrink: 0;
}
.avatar { display: block; width: 100%; height: 100%; object-fit: cover; }
.avatar-fallback { color: var(--muted); display: grid; place-items: center; }
.profile-info { display: grid; gap: .3rem; min-width: 0; }
.profile-info h1 { font-size: 1.25rem; font-weight: 650; letter-spacing: -.02em; line-height: 1.3; }
.bio-wrap {
  display: grid;
  gap: .25rem;
  min-width: 0;
}
.bio {
  margin: 0;
  font-size: .84rem;
  color: var(--muted);
  line-height: 1.55;
  overflow-wrap: anywhere;
  display: -webkit-box;
  -webkit-line-clamp: 3;
  -webkit-box-orient: vertical;
  overflow: hidden;
}
.bio-wrap.is-expanded .bio {
  display: block;
  -webkit-line-clamp: unset;
  overflow: visible;
  white-space: pre-wrap;
}
.bio-toggle {
  justify-self: start;
  display: inline-flex;
  align-items: center;
  gap: .18rem;
  min-height: 1.75rem;
  padding: .1rem .4rem;
  margin-left: -.4rem;
  border: 0;
  border-radius: var(--radius-pill, 999px);
  background: transparent;
  color: var(--muted);
  font: inherit;
  font-size: var(--text-micro, .75rem);
  font-weight: 500;
  cursor: pointer;
  transition: color var(--motion-duration) var(--motion-easing), background var(--motion-duration) var(--motion-easing);
}
.bio-toggle:hover {
  background: var(--surface-hover, var(--soft));
  color: var(--ink);
}
.bio-toggle:focus-visible {
  outline: 2px solid var(--focus);
  outline-offset: 2px;
}
.bio-toggle-icon {
  width: .85rem;
  height: .85rem;
}
.stats-inline { display: flex; flex-wrap: wrap; align-items: center; gap: .45rem; margin: .1rem 0 0; font-size: .8rem; color: var(--muted-2, var(--muted)); font-variant-numeric: tabular-nums; }
.stat-trigger {
  position: relative;
  display: inline-flex;
  align-items: baseline;
  gap: .25rem;
  min-height: 0;
  padding: .125rem .35rem;
  margin: -.125rem -.35rem;
  border: 0;
  border-radius: var(--radius-xs, 6px);
  background: transparent;
  color: inherit;
  font: inherit;
  font-variant-numeric: tabular-nums;
  cursor: pointer;
  transition:
    background var(--motion-duration) var(--motion-easing),
    color var(--motion-duration) var(--motion-easing),
    opacity var(--motion-duration) var(--motion-easing);
}
.stat-value {
  font-weight: 600;
  color: var(--ink);
  font-variant-numeric: tabular-nums;
}
.stat-value-static {
  font-weight: 550;
  color: var(--ink-secondary);
  font-variant-numeric: tabular-nums;
}
.stat-trigger:hover {
  background: var(--surface-2);
  color: var(--ink);
}
.stat-trigger:hover .stat-label {
  text-decoration: underline;
  text-underline-offset: 3px;
}
.stat-trigger:active {
  opacity: .78;
}
.stat-trigger:focus-visible {
  outline: 2px solid var(--focus);
  outline-offset: 2px;
}
@media (max-width: 600px), (pointer: coarse) {
  .stats-inline {
    row-gap: .75rem;
    column-gap: .45rem;
  }
  .stat-trigger {
    min-height: 1.75rem;
    align-items: center;
    margin: 0 -.35rem;
  }
  .stat-static {
    display: inline-flex;
    align-items: center;
    gap: .25rem;
    min-height: 1.75rem;
  }
  .stat-trigger::after {
    content: '';
    position: absolute;
    inset: -.5rem 0;
  }
}
@media (max-width: 480px) {
  .stats-inline {
    column-gap: .5rem;
    row-gap: .25rem;
  }
  .stat-trigger::after {
    inset: -.25rem 0;
  }
}
@media (max-width: 420px) {
  .stats-inline {
    column-gap: .65rem;
    row-gap: .25rem;
  }
  .stat-dot {
    display: none;
  }
}
.profile-actions {
  display: inline-flex;
  align-items: center;
  gap: .5rem;
  flex-shrink: 0;
}
.follow-btn { min-height: 2.375rem; min-width: 5.5rem; padding: .4rem 1.05rem; }
.space-group-btn {
  min-height: 2.375rem;
  min-width: 2.375rem;
  padding: 0 .75rem;
  border-radius: var(--radius-pill, 999px);
  background: var(--surface-2);
  border: 1px solid var(--border-subtle);
  color: var(--ink-secondary);
  white-space: nowrap;
  flex-shrink: 0;
}
.space-group-btn:hover:not(:disabled) {
  background: var(--surface-hover);
  border-color: var(--border-strong);
  color: var(--ink);
}
.space-group-btn svg {
  width: .95rem;
  height: .95rem;
  flex-shrink: 0;
}
.follow-message,
.blocked-banner {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: .75rem;
  padding-top: .85rem;
  border-top: 1px solid var(--border-subtle, var(--line));
  font-size: .82rem;
  color: var(--muted);
}
.inline-link-btn {
  display: inline-flex;
  align-items: center;
  min-height: 2.25rem;
  padding: 0 .75rem;
  border: 1px solid var(--border-subtle, var(--line));
  border-radius: var(--radius-pill, 999px);
  background: var(--surface-2, transparent);
  color: var(--ink);
  font-size: .78rem;
  font-weight: 500;
}
.inline-link-btn:hover { background: var(--surface-hover, var(--soft)); border-color: var(--border-strong, var(--line)); }
.inline-link-btn:active { opacity: .78; }
.profile-skeleton { display: flex; align-items: center; gap: 1.15rem; padding: .25rem 0; }
.avatar-skeleton { border-radius: 50%; overflow: hidden; flex-shrink: 0; }
.profile-skeleton-body { flex: 1; display: grid; gap: .55rem; min-width: 0; }
.profile-error { display: grid; justify-items: center; gap: .85rem; padding: 1.75rem 1rem; color: var(--muted); font-size: .85rem; text-align: center; }

.space-primary-tabs-wrap { min-width: 0; }
.space-primary-tabs { min-width: 0; }
.space-primary-tabs-wrap :deep(.editorial-tabs) {
  overscroll-behavior-x: contain;
}
.space-primary-tabs-wrap.is-overflow-right :deep(.editorial-tabs.is-pill) {
  -webkit-mask-image: linear-gradient(to right, #000 0%, #000 calc(100% - 1.25rem), transparent 100%);
  mask-image: linear-gradient(to right, #000 0%, #000 calc(100% - 1.25rem), transparent 100%);
}
.space-primary-tabs-wrap.is-overflow-left :deep(.editorial-tabs.is-pill) {
  -webkit-mask-image: linear-gradient(to right, transparent 0%, #000 1.25rem, #000 100%);
  mask-image: linear-gradient(to right, transparent 0%, #000 1.25rem, #000 100%);
}
.space-primary-tabs-wrap.is-overflow-left.is-overflow-right :deep(.editorial-tabs.is-pill) {
  -webkit-mask-image: linear-gradient(to right, transparent 0%, #000 1.125rem, #000 calc(100% - 1.125rem), transparent 100%);
  mask-image: linear-gradient(to right, transparent 0%, #000 1.125rem, #000 calc(100% - 1.125rem), transparent 100%);
}
.space-collection-login-btn {
  margin-top: .4rem;
}

.videos-section,
.collections-section { display: grid; gap: 1.125rem; min-width: 0; }
.videos-controls { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: .75rem; }
.order-tabs { flex: 0 1 auto; }

.space-search {
  display: flex;
  align-items: center;
  gap: .4rem;
  flex: 0 1 17.5rem;
  min-width: min(100%, 13.5rem);
  min-height: 2.375rem;
  padding: 0 .3rem 0 .85rem;
  border-radius: var(--radius-pill, 999px);
  background: var(--surface-2, var(--soft));
  border: 1px solid var(--border-subtle, var(--line));
  transition: border-color var(--motion-duration) var(--motion-easing), background var(--motion-duration) var(--motion-easing);
}
.space-search:focus-within {
  border-color: var(--border-strong, var(--focus));
  background: var(--surface-1, var(--surface));
}
:root[data-appearance="dark"] .space-search:focus-within {
  background: var(--surface-3, #272932);
}
@media (prefers-color-scheme: dark) {
  :root[data-appearance="system"] .space-search:focus-within {
    background: var(--surface-3, #272932);
  }
}

.search-icon { width: .92rem; height: .92rem; color: var(--muted); flex-shrink: 0; }
.space-search-input,
.space-search :deep(input) {
  flex: 1;
  min-width: 0;
  border: 0;
  border-radius: 0;
  background: transparent;
  box-shadow: none;
  padding: .35rem .25rem;
  min-height: 2rem;
  font-size: .82rem;
}
.space-search-input:focus,
.space-search :deep(input:focus) {
  outline: none;
  border: 0;
  box-shadow: none;
  background: transparent;
}
.clear-btn { width: 2rem; min-width: 2rem; min-height: 2rem; padding: 0; border-radius: 50%; color: var(--muted); }

.space-primary-tabs-wrap {
  min-width: 0;
  max-width: 100%;
}
.space-primary-tabs-wrap :deep(.editorial-tabs.is-pill .editorial-tab) {
  min-width: max-content;
  flex-shrink: 0;
}

.space-grid,
.collection-grid,
.space-fav-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(15.25rem, 1fr));
  gap: 1.5rem 1.125rem;
  contain: style;
}
.space-skeleton { display: grid; gap: .625rem; min-width: 0; align-content: start; }
.videos-error,
.empty-state { display: grid; justify-items: center; align-content: center; gap: .85rem; min-height: 14rem; padding: 2rem 1rem; color: var(--muted); font-size: .88rem; text-align: center; }
.error-actions { display: flex; flex-wrap: wrap; justify-content: center; gap: .75rem; }
.inline-error { display: flex; align-items: center; justify-content: center; gap: .5rem; padding: .5rem; font-size: .8rem; color: var(--muted); }
.infinite-sentinel { height: 1px; width: 100%; pointer-events: none; }
.stream-loading { display: flex; align-items: center; justify-content: center; height: 2rem; padding: .5rem 0; }
.stream-spinner { width: .875rem; height: .875rem; border-width: 1.5px; color: var(--muted); opacity: .75; }
.space-end { text-align: center; padding: 1.25rem 0 .5rem; font-size: .75rem; color: var(--muted-2, var(--muted)); font-variant-numeric: tabular-nums; }

/* Collections grid */
.collection-card {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  justify-content: stretch;
  justify-items: stretch;
  gap: .6rem;
  align-content: start;
  width: 100%;
  min-width: 0;
  padding: 0;
  border: 0;
  background: transparent;
  text-align: left;
  color: inherit;
  cursor: pointer;
  transition: opacity var(--motion-duration) var(--motion-easing);
}
.collection-card:hover { background: transparent; }
.collection-card:active { background: transparent; opacity: .82; }
.collection-cover {
  position: relative;
  display: block;
  width: 100%;
  aspect-ratio: 16 / 9;
  border-radius: var(--radius-md, .75rem);
  overflow: hidden;
  background: var(--surface-2, var(--soft));
  box-shadow: inset 0 0 0 1px var(--border-inner, var(--line));
}
.collection-cover img {
  display: block;
  width: 100%;
  height: 100%;
  object-fit: cover;
  transition: transform var(--motion-duration) var(--motion-easing);
}
@media (hover: hover) and (pointer: fine) {
  .collection-card:hover .collection-cover img { transform: scale(1.02); }
}
.collection-count-badge {
  position: absolute;
  right: .45rem;
  bottom: .45rem;
  padding: .15rem .45rem;
  border-radius: var(--radius-xs, .375rem);
  background: var(--media-badge-bg, rgba(0, 0, 0, .72));
  color: #fff;
  font-size: .7rem;
  font-weight: 500;
  line-height: 1.3;
  font-variant-numeric: tabular-nums;
}
.collection-info { display: grid; gap: .22rem; min-width: 0; }
.collection-title { font-size: .88rem; font-weight: 550; color: var(--ink); line-height: 1.45; display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 2; overflow: hidden; }
.collection-sub { font-size: .76rem; color: var(--muted); font-variant-numeric: tabular-nums; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }

/* Collection detail drill-down */
.collection-detail { display: grid; grid-template-columns: minmax(0, 1fr); gap: 1rem; min-width: 0; }
.collection-back-btn {
  justify-self: start;
  display: inline-flex;
  align-items: center;
  gap: .4rem;
  min-height: 2.25rem;
  padding: 0 .75rem 0 .5rem;
  border: 1px solid var(--border-subtle, var(--line));
  border-radius: var(--radius-pill, 999px);
  background: var(--surface-1, transparent);
  color: var(--muted);
  font-size: .82rem;
  font-weight: 500;
  transition: background var(--motion-duration) var(--motion-easing), color var(--motion-duration) var(--motion-easing);
}
.collection-back-btn:hover { background: var(--surface-2, var(--soft)); color: var(--ink); }
.collection-back-btn:active { opacity: .78; }
.collection-back-btn svg { width: .95rem; height: .95rem; }

.collection-detail-head {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: .85rem 1.25rem;
  min-width: 0;
  max-width: 100%;
  padding: 1.15rem 1.25rem;
  border-radius: var(--radius-lg, 1rem);
  background: var(--surface-1, var(--surface));
  border: 1px solid var(--border-subtle, var(--line));
  box-shadow: var(--shadow-sm);
}
.collection-detail-meta { display: grid; gap: .3rem; min-width: 0; flex: 1 1 14rem; }
.collection-detail-meta h2 { font-size: 1.05rem; font-weight: 600; line-height: 1.35; }
.collection-detail-sub { font-size: .78rem; color: var(--muted); font-variant-numeric: tabular-nums; }
.collection-detail-desc { font-size: .82rem; color: var(--muted); line-height: 1.5; }
.collection-detail-actions { display: flex; flex-wrap: wrap; align-items: center; gap: .55rem; flex: 0 1 auto; min-width: 0; max-width: 100%; }
.collection-action-btn { min-height: 2.375rem; }
.collection-enqueue-btn {
  display: inline-flex;
  align-items: center;
  gap: .35rem;
  min-height: 2.375rem;
  padding: .4rem .9rem;
  border: 1px solid var(--border-subtle, var(--line));
  border-radius: var(--radius-pill, 999px);
  background: var(--surface-2, transparent);
  color: var(--ink);
  font-size: .82rem;
  font-weight: 500;
  transition: background var(--motion-duration) var(--motion-easing), border-color var(--motion-duration) var(--motion-easing);
}
.collection-enqueue-btn:hover:not(:disabled) { background: var(--surface-hover, var(--soft)); border-color: var(--border-strong, var(--line)); }
.collection-enqueue-btn:active:not(:disabled) { opacity: .78; }
.collection-enqueue-btn:disabled { opacity: .45; cursor: not-allowed; }
.collection-enqueue-btn svg { width: .92rem; height: .92rem; }
.collection-feedback { margin: 0; font-size: .8rem; color: var(--muted); padding: 0 .2rem; }
.episode-skeletons { display: grid; gap: .65rem; }

.episode-list {
  list-style: none;
  margin: 0;
  padding: 0;
  display: grid;
  border-radius: var(--radius-lg, 1rem);
  background: var(--surface-1, var(--surface));
  border: 1px solid var(--border-subtle, var(--line));
  box-shadow: var(--shadow-sm);
  overflow: hidden;
}
.episode-item + .episode-item { border-top: 1px solid var(--border-subtle, var(--line)); }
.episode-row {
  display: grid;
  grid-template-columns: 1.75rem 5.5rem minmax(0, 1fr) auto;
  align-items: center;
  gap: .75rem;
  width: 100%;
  min-height: 4rem;
  padding: .65rem 1rem;
  border: 0;
  border-radius: 0;
  background: transparent;
  text-align: left;
  color: inherit;
  cursor: pointer;
  transition: background var(--motion-duration) var(--motion-easing);
}
.episode-row:hover { background: var(--surface-hover, var(--soft)); }
.episode-row:active { opacity: .8; }
.episode-num { font-size: .78rem; color: var(--muted); font-variant-numeric: tabular-nums; text-align: center; }
.episode-thumb {
  display: block;
  width: 5.5rem;
  height: 3.125rem;
  border-radius: var(--radius-sm, .5rem);
  overflow: hidden;
  background: var(--surface-2, var(--soft));
  box-shadow: inset 0 0 0 1px var(--border-inner, var(--line));
  flex-shrink: 0;
}
.episode-thumb img { display: block; width: 100%; height: 100%; object-fit: cover; }
.episode-body { display: grid; gap: .2rem; min-width: 0; }
.episode-title { font-size: .86rem; font-weight: 550; color: var(--ink); line-height: 1.4; display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 2; overflow: hidden; }
.episode-meta { font-size: .74rem; color: var(--muted); font-variant-numeric: tabular-nums; }
.episode-duration { font-size: .76rem; color: var(--muted); font-variant-numeric: tabular-nums; white-space: nowrap; }

/* Public Favorites tab (Pillar 2) */
.favorites-section,
.space-fav-detail {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 1rem;
  align-content: start;
  min-width: 0;
}

.space-fav-card {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  justify-content: stretch;
  justify-items: stretch;
  gap: .6rem;
  align-content: start;
  width: 100%;
  min-width: 0;
  padding: 0;
  border: 0;
  background: transparent;
  text-align: left;
  color: inherit;
  cursor: pointer;
  transition: opacity var(--motion-duration) var(--motion-easing);
}
.space-fav-card:hover { background: transparent; }
.space-fav-card:active { background: transparent; opacity: .82; }

.space-fav-cover {
  position: relative;
  display: grid;
  place-items: center;
  width: 100%;
  aspect-ratio: 16 / 9;
  border-radius: var(--radius-md, .75rem);
  overflow: hidden;
  background: var(--surface-2, var(--soft));
  box-shadow: inset 0 0 0 1px var(--border-inner, var(--line));
}
.space-fav-cover img {
  display: block;
  width: 100%;
  height: 100%;
  object-fit: cover;
  transition: transform var(--motion-duration) var(--motion-easing);
}
@media (hover: hover) and (pointer: fine) {
  .space-fav-card:hover .space-fav-cover img { transform: scale(1.02); }
}
.space-fav-cover-fallback {
  width: 1.5rem;
  height: 1.5rem;
  color: var(--ink-tertiary, var(--muted));
}
.space-fav-info {
  display: grid;
  gap: .22rem;
  min-width: 0;
}
.space-fav-title {
  font-size: var(--text-body, .875rem);
  font-weight: 550;
  color: var(--ink);
  line-height: 1.45;
  display: -webkit-box;
  -webkit-box-orient: vertical;
  -webkit-line-clamp: 2;
  overflow: hidden;
}
.space-fav-sub {
  font-size: .78rem;
  color: var(--muted);
  font-variant-numeric: tabular-nums;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.space-fav-privacy-card {
  width: min(100%, 24rem);
  margin: 1.5rem auto;
  padding: 2rem 1.25rem;
  display: grid;
  justify-items: center;
  text-align: center;
  gap: .45rem;
  border-radius: var(--radius-lg, 1rem);
  background: var(--surface-1);
  border: 1px solid var(--border-subtle, var(--line));
  box-shadow: var(--shadow-sm);
}
.space-fav-privacy-icon {
  width: 1.375rem;
  height: 1.375rem;
  color: var(--muted);
  margin-bottom: .15rem;
}
.space-fav-privacy-title {
  margin: 0;
  font-size: var(--text-body, .875rem);
  font-weight: 500;
  color: var(--ink-secondary);
  line-height: 1.5;
}
.space-fav-privacy-hint {
  margin: 0;
  font-size: .78rem;
  color: var(--muted);
  line-height: 1.45;
}

.space-fav-detail-desc {
  display: -webkit-box;
  -webkit-box-orient: vertical;
  -webkit-line-clamp: 3;
  overflow: hidden;
}
.space-fav-detail-actions {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: .5rem;
}
.space-fav-subscribe-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: .35rem;
  min-height: 2.25rem;
  padding: 0 .9rem;
  border: 1px solid var(--border-strong, var(--line));
  border-radius: var(--radius-pill, 999px);
  background: var(--surface-2);
  color: var(--ink);
  font: inherit;
  font-size: .82rem;
  font-weight: 500;
  white-space: nowrap;
  cursor: pointer;
  transition:
    background var(--motion-duration) var(--motion-easing),
    border-color var(--motion-duration) var(--motion-easing),
    color var(--motion-duration) var(--motion-easing),
    opacity var(--motion-duration) var(--motion-easing);
}
.space-fav-subscribe-btn svg {
  width: .95rem;
  height: .95rem;
  flex-shrink: 0;
}
.space-fav-subscribe-btn:hover:not(:disabled) {
  background: var(--surface-hover);
}
.space-fav-subscribe-btn.is-subscribed {
  background: var(--accent-soft);
  color: var(--accent-ink, var(--accent));
  border-color: var(--accent-border);
}
.space-fav-subscribe-btn:active:not(:disabled) {
  opacity: .78;
}
.space-fav-subscribe-btn:disabled {
  opacity: .55;
  cursor: default;
}
.space-fav-subscribe-btn:focus-visible {
  outline: 2px solid var(--focus);
  outline-offset: 2px;
}
.space-fav-subscribe-feedback {
  padding: .65rem .9rem;
  border: 1px solid var(--border-subtle, var(--line));
  border-radius: var(--radius-md, .75rem);
  background: var(--surface-1);
}

/* Dynamics tab */
.dynamics-section { position: relative; min-width: 0; }
.pull-indicator { position: absolute; top: -2.25rem; left: 0; right: 0; height: 2rem; display: flex; align-items: center; justify-content: center; gap: .5rem; pointer-events: none; opacity: 0; transition: opacity var(--motion-duration) var(--motion-easing); }
.pull-indicator.is-visible { opacity: 1; }
.pull-track { display: block; width: 3rem; height: 2px; border-radius: var(--radius-pill, 999px); background: var(--border-subtle, var(--line)); overflow: hidden; }
.pull-fill { display: block; width: 100%; height: 100%; background: var(--ink); transform-origin: center; }
.pull-spinner { width: .875rem; height: .875rem; border-width: 1.5px; color: var(--muted); }
.pull-label { font-size: .72rem; color: var(--muted); }
.pull-indicator.is-armed .pull-label { color: var(--ink); }
.dynamics-content { display: grid; gap: .75rem; min-width: 0; }

@media (max-width: 680px) {
  .profile-header { padding: 1.1rem 1.15rem; }
  .profile-main { grid-template-columns: auto minmax(0, 1fr); gap: .85rem; }
  .profile-actions {
    grid-column: 1 / -1;
    display: flex;
    width: 100%;
  }
  .follow-btn {
    flex: 1 1 auto;
    min-height: 2.75rem;
  }
  .space-group-btn {
    flex: 0 0 auto;
    min-height: 2.75rem;
  }
}
@media (max-width: 600px) {
  .space-primary-tabs-wrap :deep(.editorial-tabs.is-pill) {
    gap: .25rem;
  }
  .space-primary-tabs-wrap :deep(.editorial-tabs.is-pill .editorial-tab) {
    padding: 0 .65rem;
    min-height: 2.75rem;
  }
  .avatar-wrap { width: 3.25rem; height: 3.25rem; }
  .follow-btn,
  .inline-link-btn,
  .collection-back-btn,
  .collection-action-btn,
  .collection-enqueue-btn,
  .space-fav-subscribe-btn { min-height: 2.75rem; }
  .collection-detail-actions { width: 100%; flex: 1 1 100%; }
  .videos-controls { gap: .6rem; }
  .order-tabs { width: 100%; }
  .space-search { flex: 1 1 100%; max-width: none; min-height: 2.625rem; }
  .space-grid,
  .collection-grid,
  .space-fav-grid { grid-template-columns: 1fr; gap: 1rem; }
  .collection-card,
  .space-fav-card { grid-template-columns: 7.5rem minmax(0, 1fr); gap: .75rem; align-items: start; }
  .space-fav-cover { border-radius: var(--radius-sm, .5rem); }
  .space-skeleton { grid-template-columns: 7.5rem minmax(0, 1fr); gap: .75rem; align-items: start; }
  .episode-row { padding: .6rem .75rem; }
}
@media (max-width: 420px) {
  .episode-row { grid-template-columns: 1.4rem 4.5rem minmax(0, 1fr) auto; gap: .5rem; }
  .episode-thumb { width: 4.5rem; height: 2.5rem; }
}
@media (max-width: 380px) {
  .space-primary-tabs-wrap :deep(.editorial-tabs.is-pill) {
    gap: .2rem;
    padding-right: .25rem;
  }
  .space-primary-tabs-wrap :deep(.editorial-tabs.is-pill .editorial-tab) {
    padding: 0 .55rem;
    font-size: .8rem;
    min-height: 2.75rem;
  }
}
@media (max-width: 360px) {
  .space-primary-tabs-wrap :deep(.editorial-tabs.is-pill) {
    gap: .15rem;
    padding-right: .25rem;
  }
  .space-primary-tabs-wrap :deep(.editorial-tabs.is-pill .editorial-tab) {
    padding: 0 .5rem;
    font-size: .78rem;
    min-height: 2.75rem;
  }
  .space-fav-card {
    grid-template-columns: 6.5rem minmax(0, 1fr);
    gap: .65rem;
  }
}
@media (prefers-reduced-motion: reduce) {
  .pull-indicator { position: static; height: auto; }
  .pull-indicator.is-visible { padding-bottom: .5rem; }
  .collection-cover img,
  .space-fav-cover img { transition: none; }
}
</style>
