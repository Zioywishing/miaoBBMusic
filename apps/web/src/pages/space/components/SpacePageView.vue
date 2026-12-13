<script setup lang="ts">
import { ref, watch, type ComponentPublicInstance } from 'vue'
import { ArrowLeft, ListPlus, Play, Search, User, UserCheck, UserPlus, X } from '@lucide/vue'
import type { DynamicVideoOpenPayload } from '@/components/dynamic/DynamicFeedCard.vue'
import DynamicFeedList from '@/components/dynamic/DynamicFeedList.vue'
import VideoTile from '@/components/media/VideoTile.vue'
import { EditorialTabs, UiButton, UiIconButton, UiSkeleton, UiSpinner, UiTextField } from '@/components/ui'
import { useInfiniteScroll } from '@/composables/useInfiniteScroll'
import { usePullToRefresh } from '@/composables/usePullToRefresh'
import type { SpaceCollectionCardView, SpacePageViewModel, SpaceTab } from '@/pages/space/types'
import type { DynamicFeedItem } from '@/types/dynamic'
import type { SpaceVideoOrder } from '@/types/space'

const SPACE_TABS = [
  { value: 'videos', label: '投稿' },
  { value: 'collections', label: '合集' },
  { value: 'dynamics', label: '动态' },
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
  unblockUp: []
  orderChange: [order: SpaceVideoOrder]
  keywordChange: [value: string]
  searchVideos: []
  clearKeyword: []
  loadMore: []
  openVideo: [videoId: string]
  openDynamicVideo: [payload: DynamicVideoOpenPayload]
  openDynamicComments: [videoId: string]
  openUser: [mid: string]
  retryCollections: []
  loadMoreCollections: []
  openCollection: [col: SpaceCollectionCardView]
  closeCollection: []
  retryCollectionArchives: []
  loadMoreCollectionArchives: []
  playAllCollection: []
  enqueueCollection: []
  refreshDynamics: []
  retryDynamics: []
  loadMoreDynamics: []
  likeDynamic: [item: DynamicFeedItem]
  goLogin: []
}>()

const avatarBroken = ref(false)
const brokenCovers = ref<Record<string, boolean>>({})

watch(() => props.model.profile?.avatarUrl, () => { avatarBroken.value = false })
watch(() => props.model.mid, () => { brokenCovers.value = {} })

function markCoverBroken(key: string) {
  brokenCovers.value = { ...brokenCovers.value, [key]: true }
}

function onTabChange(value: string | number) {
  const next = String(value)
  if (next === 'videos' || next === 'collections' || next === 'dynamics') {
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
    } else {
      emit('loadMoreDynamics')
    }
  },
})
</script>

<template>
  <section class="space-page" aria-label="UP 主空间">
    <div class="space-nav">
      <UiIconButton class="icon-button" aria-label="返回" @click="emit('back')">
        <ArrowLeft />
      </UiIconButton>
      <span class="nav-title">{{ model.profile?.name || 'UP 主空间' }}</span>
    </div>

    <header class="profile-header" :aria-busy="model.profileStatus === 'loading'">
      <div v-if="model.profileStatus === 'loading'" class="profile-skeleton">
        <UiSkeleton width="3.5rem" height="3.5rem" class="avatar-skeleton" label="正在加载 UP 主信息" />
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
        <div class="profile-main">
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
            <p v-if="model.profile.sign" class="bio">{{ model.profile.sign }}</p>
            <p class="stats-inline" data-testid="space-stats-inline">
              <span>粉丝 {{ model.profile.fansLabel }}</span>
              <span aria-hidden="true">·</span>
              <span>关注 {{ model.profile.followingCountLabel }}</span>
              <span aria-hidden="true">·</span>
              <span>获赞 {{ model.profile.likeNumLabel }}</span>
            </p>
          </div>

          <div class="profile-actions">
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

    <div class="space-primary-tabs-wrap">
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
            placeholder="搜索 TA 的投稿"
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
        <p>{{ model.keyword ? '没有找到匹配的投稿' : '该 UP 主暂无公开投稿' }}</p>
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
          <p>该 UP 主暂无合集或视频列表</p>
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

    <!-- Tab 3: 动态 -->
    <section v-else class="dynamics-section" aria-label="TA 的动态">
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
          empty-text="该 UP 主暂无公开动态"
          :liking-ids="model.likingDynamicIds"
          @open-video="emit('openDynamicVideo', $event)"
          @open-video-id="emit('openVideo', $event)"
          @open-user="emit('openUser', $event)"
          @open-comments="emit('openDynamicComments', $event)"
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
  </section>
</template>

<style scoped>
.space-page { display: grid; gap: 1.25rem; align-content: start; min-width: 0; }
.space-nav { display: flex; align-items: center; gap: .5rem; }
.nav-title { font-size: .88rem; font-weight: 550; color: var(--muted); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.profile-header { display: grid; gap: .85rem; padding-bottom: 1.25rem; background: var(--surface); }
.profile-main { display: grid; grid-template-columns: auto minmax(0, 1fr) auto; align-items: start; gap: 1.15rem; }
.avatar-wrap { width: 3.5rem; height: 3.5rem; border-radius: 50%; overflow: hidden; border: 1px solid var(--line); background: var(--soft); display: grid; place-items: center; flex-shrink: 0; }
.avatar { display: block; width: 100%; height: 100%; object-fit: cover; }
.avatar-fallback { color: var(--muted); display: grid; place-items: center; }
.profile-info { display: grid; gap: .35rem; min-width: 0; }
.bio { font-size: .84rem; color: var(--muted); line-height: 1.55; overflow-wrap: anywhere; }
.stats-inline { display: flex; flex-wrap: wrap; align-items: center; gap: .35rem; margin: .15rem 0 0; font-size: .78rem; color: var(--muted); font-variant-numeric: tabular-nums; }
.profile-actions { flex-shrink: 0; }
.follow-btn { min-height: 2.5rem; min-width: 5rem; }
.follow-message,
.blocked-banner { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: .75rem; padding-top: .75rem; border-top: 1px solid var(--line); font-size: .8rem; color: var(--muted); }
.inline-link-btn { display: inline-flex; align-items: center; min-height: 2.5rem; padding: 0 .25rem; border: 0; background: transparent; color: var(--ink); font-size: .8rem; font-weight: 500; text-decoration: underline; text-underline-offset: .25em; }
.inline-link-btn:hover { background: transparent; opacity: .78; }
.inline-link-btn:active { background: var(--soft); opacity: .72; }
.profile-skeleton { display: flex; align-items: center; gap: 1.15rem; padding: .25rem 0; }
.avatar-skeleton { border-radius: 50%; overflow: hidden; flex-shrink: 0; }
.profile-skeleton-body { flex: 1; display: grid; gap: .55rem; min-width: 0; }
.profile-error { display: grid; justify-items: center; gap: .85rem; padding: 2rem 1rem; color: var(--muted); font-size: .85rem; text-align: center; }

.space-primary-tabs-wrap { border-bottom: 1px solid var(--line); min-width: 0; }
.space-primary-tabs { min-width: 0; }

.videos-section,
.collections-section { display: grid; gap: 1.25rem; min-width: 0; }
.videos-controls { display: flex; flex-wrap: wrap; align-items: flex-end; justify-content: space-between; gap: .85rem; border-bottom: 1px solid var(--line); }
.order-tabs { flex: 0 1 auto; }
.space-search { display: flex; align-items: center; flex: 0 1 17rem; min-width: min(100%, 13rem); border-bottom: 1px solid var(--line); transition: border-color var(--motion-duration) var(--motion-easing); }
.space-search:focus-within { border-bottom-color: var(--ink); }
.search-icon { width: .92rem; height: .92rem; color: var(--muted); flex-shrink: 0; }
.space-search-input { border: 0; border-radius: 0; background: transparent; padding: .45rem .45rem; min-height: 2.5rem; font-size: .82rem; }
.space-search-input:focus { outline: none; border-color: transparent; }
.clear-btn { width: 2.5rem; min-width: 2.5rem; min-height: 2.5rem; padding: .4rem; color: var(--muted); }
.space-grid,
.collection-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(15.25rem, 1fr)); gap: 2rem 1.25rem; }
.space-skeleton { display: grid; gap: .6rem; min-width: 0; align-content: start; }
.videos-error { display: grid; justify-items: center; align-content: center; gap: 1rem; min-height: 14rem; padding: 2rem 1rem; color: var(--muted); font-size: .88rem; text-align: center; }
.error-actions { display: flex; flex-wrap: wrap; justify-content: center; gap: .75rem; }
.inline-error { display: flex; align-items: center; justify-content: center; gap: .5rem; padding: .5rem; font-size: .8rem; color: var(--muted); }
.infinite-sentinel { height: 1px; width: 100%; pointer-events: none; }
.stream-loading { display: flex; align-items: center; justify-content: center; height: 2rem; padding: .5rem 0; }
.stream-spinner { width: .875rem; height: .875rem; border-width: 1.5px; color: var(--muted); opacity: .75; }
.space-end { text-align: center; padding: 1rem 0 .5rem; font-size: .75rem; color: var(--muted); font-variant-numeric: tabular-nums; }

/* Collections grid */
.collection-card { display: grid; gap: .6rem; align-content: start; width: 100%; padding: 0; border: 0; background: transparent; text-align: left; color: inherit; cursor: pointer; transition: opacity var(--motion-duration) var(--motion-easing); }
.collection-card:hover { background: transparent; }
.collection-card:hover .collection-title { text-decoration: underline; }
.collection-card:active { background: transparent; opacity: .78; }
.collection-cover { position: relative; display: block; width: 100%; aspect-ratio: 16 / 9; border-radius: var(--ui-radius, .25rem); overflow: hidden; background: var(--soft); border: 1px solid var(--line); }
.collection-cover img { display: block; width: 100%; height: 100%; object-fit: cover; }
.collection-count-badge { position: absolute; right: .4rem; bottom: .4rem; padding: .12rem .38rem; border-radius: .2rem; background: rgba(14, 14, 14, .76); color: #f5f5f5; font-size: .7rem; line-height: 1.3; font-variant-numeric: tabular-nums; }
.collection-info { display: grid; gap: .25rem; min-width: 0; }
.collection-title { font-size: .88rem; font-weight: 550; color: var(--ink); line-height: 1.45; display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 2; overflow: hidden; }
.collection-sub { font-size: .76rem; color: var(--muted); font-variant-numeric: tabular-nums; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }

/* Collection detail drill-down */
.collection-detail { display: grid; gap: 1rem; min-width: 0; }
.collection-back-btn { justify-self: start; display: inline-flex; align-items: center; gap: .4rem; min-height: 2.5rem; padding: 0 .2rem; border: 0; background: transparent; color: var(--muted); font-size: .84rem; }
.collection-back-btn:hover { background: transparent; color: var(--ink); }
.collection-back-btn:active { background: var(--soft); opacity: .78; }
.collection-detail-head { display: flex; flex-wrap: wrap; align-items: flex-start; justify-content: space-between; gap: .85rem 1.25rem; padding-bottom: 1rem; border-bottom: 1px solid var(--line); }
.collection-detail-meta { display: grid; gap: .3rem; min-width: 0; flex: 1 1 14rem; }
.collection-detail-sub { font-size: .78rem; color: var(--muted); font-variant-numeric: tabular-nums; }
.collection-detail-desc { font-size: .82rem; color: var(--muted); line-height: 1.5; }
.collection-detail-actions { display: flex; flex-wrap: wrap; align-items: center; gap: .6rem; flex-shrink: 0; }
.collection-action-btn { min-height: 2.5rem; }
.collection-enqueue-btn { display: inline-flex; align-items: center; gap: .35rem; min-height: 2.5rem; padding: .4rem .6rem; border: 0; background: transparent; color: var(--muted); font-size: .84rem; }
.collection-enqueue-btn:hover:not(:disabled) { background: var(--soft); color: var(--ink); }
.collection-enqueue-btn:active:not(:disabled) { opacity: .78; }
.collection-feedback { margin: 0; font-size: .8rem; color: var(--muted); }
.episode-skeletons { display: grid; gap: .65rem; }
.episode-list { list-style: none; margin: 0; padding: 0; display: grid; }
.episode-item { border-bottom: 1px solid var(--line); }
.episode-row { display: grid; grid-template-columns: 1.75rem 5.5rem minmax(0, 1fr) auto; align-items: center; gap: .75rem; width: 100%; min-height: 3.75rem; padding: .55rem .25rem; border: 0; border-radius: 0; background: transparent; text-align: left; color: inherit; cursor: pointer; }
.episode-row:hover { background: var(--soft); }
.episode-row:active { opacity: .78; }
.episode-num { font-size: .78rem; color: var(--muted); font-variant-numeric: tabular-nums; text-align: center; }
.episode-thumb { display: block; width: 5.5rem; height: 3.125rem; border-radius: .2rem; overflow: hidden; background: var(--soft); border: 1px solid var(--line); flex-shrink: 0; }
.episode-thumb img { display: block; width: 100%; height: 100%; object-fit: cover; }
.episode-body { display: grid; gap: .2rem; min-width: 0; }
.episode-title { font-size: .86rem; font-weight: 500; color: var(--ink); line-height: 1.4; display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 2; overflow: hidden; }
.episode-meta { font-size: .74rem; color: var(--muted); font-variant-numeric: tabular-nums; }
.episode-duration { font-size: .76rem; color: var(--muted); font-variant-numeric: tabular-nums; white-space: nowrap; }

/* Dynamics tab */
.dynamics-section { position: relative; min-width: 0; }
.pull-indicator { position: absolute; top: -2.25rem; left: 0; right: 0; height: 2rem; display: flex; align-items: center; justify-content: center; gap: .5rem; pointer-events: none; opacity: 0; transition: opacity var(--motion-duration) var(--motion-easing); }
.pull-indicator.is-visible { opacity: 1; }
.pull-track { display: block; width: 3rem; height: 1.5px; background: var(--line); overflow: hidden; }
.pull-fill { display: block; width: 100%; height: 100%; background: var(--ink); transform-origin: center; }
.pull-spinner { width: .875rem; height: .875rem; border-width: 1.5px; color: var(--muted); }
.pull-label { font-size: .72rem; color: var(--muted); }
.pull-indicator.is-armed .pull-label { color: var(--ink); }
.dynamics-content { display: grid; gap: .75rem; min-width: 0; }

@media (max-width: 680px) {
  .profile-main { grid-template-columns: auto minmax(0, 1fr); gap: .85rem; }
  .profile-actions { grid-column: 1 / -1; }
  .profile-actions :deep(button) { width: 100%; }
}
@media (max-width: 600px) {
  .avatar-wrap { width: 3rem; height: 3rem; }
  .follow-btn,
  .inline-link-btn,
  .collection-back-btn,
  .collection-action-btn,
  .collection-enqueue-btn { min-height: 2.75rem; }
  .videos-controls { gap: .35rem; border-bottom: 0; }
  .order-tabs { width: 100%; border-bottom: 1px solid var(--line); }
  .space-search { flex: 1 1 100%; max-width: none; }
  .space-grid,
  .collection-grid { grid-template-columns: 1fr; gap: 1.25rem; }
  .collection-card { grid-template-columns: 7.5rem minmax(0, 1fr); gap: .75rem; align-items: start; }
  .space-skeleton { grid-template-columns: 7.5rem minmax(0, 1fr); gap: .75rem; align-items: start; }
}
@media (max-width: 420px) {
  .episode-row { grid-template-columns: 1.4rem 4.5rem minmax(0, 1fr) auto; gap: .5rem; }
  .episode-thumb { width: 4.5rem; height: 2.5rem; }
}
@media (prefers-reduced-motion: reduce) {
  .pull-indicator { position: static; height: auto; }
  .pull-indicator.is-visible { padding-bottom: .5rem; }
}
</style>
