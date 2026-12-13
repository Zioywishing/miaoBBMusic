<script setup lang="ts">
import { computed, onActivated, onBeforeUnmount, onDeactivated, onMounted, ref } from 'vue'
import { Users } from '@lucide/vue'
import type { DynamicVideoOpenPayload } from '@/components/dynamic/DynamicFeedCard.vue'
import DynamicFeedList from '@/components/dynamic/DynamicFeedList.vue'
import VideoTile from '@/components/media/VideoTile.vue'
import { EditorialTabs, UiButton, UiSkeleton, UiSpinner } from '@/components/ui'
import { useInfiniteScroll } from '@/composables/useInfiniteScroll'
import { usePullToRefresh } from '@/composables/usePullToRefresh'
import type { FollowingPageViewModel } from '@/pages/following/types'
import type { DynamicFeedItem, DynamicFeedType } from '@/types/dynamic'

const FEED_TYPE_TABS = [
  { value: 'all', label: '全部' },
  { value: 'video', label: '视频' },
  { value: 'draw', label: '图文' },
]

const props = defineProps<{
  model: FollowingPageViewModel
  refreshHandler?: () => Promise<void> | void
  loadMoreHandler?: () => Promise<void> | void
}>()

const emit = defineEmits<{
  selectUp: [mid: string | null]
  selectFeedType: [feedType: DynamicFeedType]
  refresh: []
  loadMore: []
  retry: []
  openVideo: [videoId: string]
  openDynamicVideo: [payload: DynamicVideoOpenPayload]
  openComments: [videoId: string]
  openUser: [mid: string]
  likeDynamic: [item: DynamicFeedItem]
  goLogin: []
}>()

const brokenAvatars = ref<Record<string, boolean>>({})

const isVideoGrid = computed(() => props.model.feedType === 'video')
const hasItems = computed(() =>
  isVideoGrid.value ? props.model.videos.length > 0 : props.model.dynamics.length > 0,
)

function markAvatarBroken(mid: string) {
  brokenAvatars.value = { ...brokenAvatars.value, [mid]: true }
}

const pull = usePullToRefresh({
  minRefreshMs: 220,
  enabled: () => props.model.loggedIn && !(props.model.status === 'loading' && !hasItems.value),
  async onRefresh() {
    if (props.refreshHandler) {
      await props.refreshHandler()
    } else {
      emit('refresh')
    }
  },
})

const infinite = useInfiniteScroll({
  hasMore: () => props.model.loggedIn && props.model.hasMore && !props.model.loadMoreError,
  loading: () => props.model.loadingMore || props.model.status === 'loading',
  refreshing: () => props.model.refreshing || pull.state.value === 'refreshing',
  async onLoadMore() {
    if (props.loadMoreHandler) {
      await props.loadMoreHandler()
    } else {
      emit('loadMore')
    }
  },
})

function onSelectUp(mid: string | null) {
  infinite.resetAutoFills()
  emit('selectUp', mid)
}

function onSelectFeedType(value: string | number) {
  const next = String(value)
  if (next === 'all' || next === 'video' || next === 'draw') {
    infinite.resetAutoFills()
    emit('selectFeedType', next)
  }
}

function onFollowingReclick() {
  void pull.scrollToTopOrRefresh()
}

let listeningReclick = false
function bindReclick() {
  if (listeningReclick || typeof window === 'undefined') return
  window.addEventListener('miaomusic:following-reclick', onFollowingReclick)
  listeningReclick = true
}
function unbindReclick() {
  if (!listeningReclick || typeof window === 'undefined') return
  window.removeEventListener('miaomusic:following-reclick', onFollowingReclick)
  listeningReclick = false
}

onMounted(bindReclick)
onActivated(bindReclick)
onDeactivated(unbindReclick)
onBeforeUnmount(unbindReclick)
</script>

<template>
  <section class="following-page" aria-label="关注动态">
    <div v-if="!model.loggedIn" class="guest-gate" data-testid="following-login-gate">
      <Users class="guest-icon" aria-hidden="true" />
      <h2>登录后查看关注动态</h2>
      <p>登录后查看关注 UP 主的最新投稿</p>
      <UiButton class="primary" @click="emit('goLogin')">去登录</UiButton>
    </div>

    <template v-else>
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

      <div class="following-content" :style="pull.contentStyle.value">
        <header v-if="model.ups.length" class="following-header">
          <div class="up-strip" role="tablist" aria-label="关注 UP 主筛选" data-no-pull-refresh>
            <button
              type="button"
              role="tab"
              class="up-chip"
              :class="{ 'is-active': model.selectedMid === null }"
              :aria-selected="model.selectedMid === null"
              @click="onSelectUp(null)"
            >
              <span class="up-avatar is-all" aria-hidden="true"><Users /></span>
              <span class="up-name">全部</span>
            </button>

            <button
              v-for="up in model.ups"
              :key="up.mid"
              type="button"
              role="tab"
              class="up-chip"
              :class="{ 'is-active': model.selectedMid === up.mid }"
              :aria-selected="model.selectedMid === up.mid"
              @click="onSelectUp(up.mid)"
            >
              <span class="up-avatar" aria-hidden="true">
                <img
                  v-if="up.avatarUrl && !brokenAvatars[up.mid]"
                  :src="up.avatarUrl"
                  alt=""
                  loading="lazy"
                  @error="markAvatarBroken(up.mid)"
                />
                <span v-else class="up-initial">{{ up.initial }}</span>
                <span v-if="up.hasUpdate" class="up-dot" />
              </span>
              <span class="up-name">{{ up.name }}</span>
            </button>
          </div>
        </header>

        <div class="feed-type-bar" data-testid="following-type-tabs">
          <EditorialTabs
            borderless
            aria-label="动态类型筛选"
            :model-value="model.feedType"
            :items="FEED_TYPE_TABS"
            @change="onSelectFeedType"
          />
        </div>

        <p v-if="model.likeFeedback" class="like-feedback" role="status">
          {{ model.likeFeedback }}
        </p>

        <!-- Rich Dynamic Stream (全部 / 图文) -->
        <template v-if="!isVideoGrid">
          <DynamicFeedList
            :items="model.dynamics"
            :loading="(model.status === 'loading' || model.status === 'idle') && !model.dynamics.length"
            :loading-more="model.loadingMore"
            :has-more="model.hasMore"
            :error="model.errorMessage"
            :empty-text="model.selectedUpName ? `${model.selectedUpName} 近期暂无动态` : '关注动态暂时为空'"
            :liking-ids="model.likingIds"
            @open-video="emit('openDynamicVideo', $event)"
            @open-video-id="emit('openVideo', $event)"
            @open-user="emit('openUser', $event)"
            @open-comments="emit('openComments', $event)"
            @like="emit('likeDynamic', $event)"
            @retry="emit('retry')"
          >
            <template #footer>
              <div :ref="infinite.setSentinel" class="infinite-sentinel" aria-hidden="true" />
              <div v-if="model.loadMoreError" class="feed-error" role="alert">
                <span>{{ model.loadMoreError }}</span>
                <button type="button" class="retry-inline" @click="emit('loadMore')">点击重试</button>
              </div>
            </template>
          </DynamicFeedList>
        </template>

        <!-- Pure Video Grid (视频) -->
        <template v-else>
          <div v-if="model.errorMessage && model.videos.length" class="inline-banner" role="alert">
            <span>{{ model.errorMessage }}</span>
            <UiButton class="text-button" @click="emit('retry')">重试</UiButton>
          </div>

          <div
            v-if="(model.status === 'loading' || model.status === 'idle') && !model.videos.length"
            class="feed-grid"
            aria-busy="true"
            aria-label="正在加载关注动态"
          >
            <article v-for="index in 8" :key="`following-sk-${index}`" class="feed-skeleton">
              <UiSkeleton cover />
              <UiSkeleton :lines="2" />
            </article>
          </div>

          <div v-else-if="model.status === 'error' && !model.videos.length" class="empty-state" role="alert">
            <p>{{ model.errorMessage || '动态加载失败，请重试' }}</p>
            <UiButton @click="emit('retry')">重试</UiButton>
          </div>

          <div v-else-if="model.status === 'empty' && !model.videos.length" class="empty-state">
            <p>{{ model.selectedUpName ? `${model.selectedUpName} 近期暂无新投稿` : '关注列表暂时没有新的视频投稿' }}</p>
          </div>

          <template v-else>
            <div class="feed-grid" aria-label="关注动态视频">
              <VideoTile
                v-for="video in model.videos"
                :key="video.dynamicId || video.videoId"
                :video="video"
                :hide-author="model.selectedMid !== null"
                :play-count-label="video.playCountLabel"
                :meta-label="video.pubTimeLabel"
                :author-id="video.authorId"
                @open="emit('openVideo', $event)"
              />
            </div>

            <div :ref="infinite.setSentinel" class="infinite-sentinel" aria-hidden="true" />

            <div v-if="model.loadingMore" class="feed-loading" role="status" aria-label="正在加载更多动态">
              <UiSpinner class="feed-spinner" />
            </div>
            <div v-else-if="model.loadMoreError" class="feed-error" role="alert">
              <span>{{ model.loadMoreError }}</span>
              <button type="button" class="retry-inline" @click="emit('loadMore')">点击重试</button>
            </div>
            <p v-else-if="!model.hasMore" class="feed-end">已浏览全部内容</p>
          </template>
        </template>
      </div>
    </template>
  </section>
</template>

<style scoped>
.following-page { position: relative; min-width: 0; }
.guest-gate { display: grid; justify-items: center; align-content: center; gap: .85rem; min-height: 50vh; text-align: center; padding: 2rem 1rem; }
.guest-icon { width: 2rem; height: 2rem; color: var(--muted); }
.guest-gate p { color: var(--muted); font-size: .86rem; }
.pull-indicator { position: absolute; top: -2.25rem; left: 0; right: 0; height: 2rem; display: flex; align-items: center; justify-content: center; gap: .5rem; pointer-events: none; opacity: 0; transition: opacity var(--motion-duration) var(--motion-easing); }
.pull-indicator.is-visible { opacity: 1; }
.pull-track { display: block; width: 3rem; height: 1.5px; background: var(--line); overflow: hidden; }
.pull-fill { display: block; width: 100%; height: 100%; background: var(--ink); transform-origin: center; }
.pull-spinner { width: .875rem; height: .875rem; border-width: 1.5px; color: var(--muted); }
.pull-label { font-size: .72rem; color: var(--muted); }
.pull-indicator.is-armed .pull-label { color: var(--ink); }
.following-content { display: grid; gap: 1.15rem; align-content: start; min-width: 0; }
.following-header { min-width: 0; max-width: 100%; padding-bottom: .5rem; }
.up-strip { display: flex; align-items: flex-start; gap: .75rem; min-width: 0; max-width: 100%; overflow-x: auto; overscroll-behavior-x: contain; scrollbar-width: none; padding: .2rem .1rem; }
.up-strip::-webkit-scrollbar { display: none; }
.up-chip { display: flex; flex-direction: column; align-items: center; gap: .35rem; min-width: 3.75rem; max-width: 4.5rem; min-height: 4.25rem; padding: .25rem; border: 0; border-radius: var(--ui-radius, .25rem); background: transparent; color: var(--muted); cursor: pointer; flex-shrink: 0; transition: color var(--motion-duration) var(--motion-easing), opacity var(--motion-duration) var(--motion-easing); }
.up-chip:hover { background: transparent; color: var(--ink); }
.up-chip:active { background: transparent; opacity: .78; }
.up-chip:active .up-avatar { transform: scale(.94); }
.up-chip.is-active { color: var(--ink); }
.up-avatar { position: relative; display: grid; place-items: center; width: 2.5rem; height: 2.5rem; border-radius: 50%; background: var(--soft); border: 1px solid var(--line); color: var(--muted); transition: border-color var(--motion-duration) var(--motion-easing), transform var(--motion-duration) var(--motion-easing); }
.up-avatar img { display: block; width: 100%; height: 100%; border-radius: 50%; object-fit: cover; }
.up-avatar.is-all svg { width: 1.05rem; height: 1.05rem; }
.up-chip:hover .up-avatar { border-color: var(--focus); }
.up-chip.is-active .up-avatar { outline: 2px solid var(--ink); outline-offset: 2px; border-color: transparent; color: var(--ink); }
.up-initial { font-size: .88rem; font-weight: 600; color: var(--muted); }
.up-dot { position: absolute; top: 1px; right: 1px; width: 6px; height: 6px; border-radius: 50%; background: var(--ink); border: 1.5px solid var(--surface); }
.up-name { font-size: .72rem; line-height: 1.3; max-width: 4.25rem; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; text-align: center; }
.up-chip.is-active .up-name { font-weight: 600; }
.feed-type-bar { border-bottom: 1px solid var(--line); min-width: 0; }
.like-feedback { margin: 0; font-size: .8rem; color: var(--muted); text-align: center; }
.inline-banner { display: flex; align-items: center; justify-content: space-between; gap: 1rem; padding: .5rem 0; border-bottom: 1px solid var(--line); font-size: .8rem; color: var(--muted); }
.feed-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(15.25rem, 1fr)); gap: 2rem 1.25rem; contain: layout style; }
.feed-grid > :deep(.video-tile) { content-visibility: auto; contain-intrinsic-size: auto 16rem; overflow-clip-margin: 6px; }
.feed-skeleton { display: grid; gap: .6rem; min-width: 0; align-content: start; contain: layout style; content-visibility: auto; contain-intrinsic-size: auto 16rem; }
.infinite-sentinel { height: 1px; width: 100%; pointer-events: none; }
.feed-loading { display: flex; align-items: center; justify-content: center; height: 2rem; padding: .5rem 0; }
.feed-spinner { width: .875rem; height: .875rem; border-width: 1.5px; color: var(--muted); opacity: .7; }
.feed-error { display: flex; align-items: center; justify-content: center; gap: .35rem; min-height: 2.75rem; font-size: .78rem; color: var(--muted); }
.retry-inline { min-height: 2.75rem; padding: 0 .35rem; border: 0; background: transparent; color: var(--ink); font-size: .78rem; text-decoration: underline; text-underline-offset: .25em; }
.retry-inline:hover { background: transparent; opacity: .78; }
.retry-inline:active { background: var(--soft); opacity: .72; }
.feed-end { text-align: center; padding: 1.5rem 0 .5rem; font-size: .74rem; color: var(--muted); }
@media (max-width: 600px) {
  .following-content { gap: 1rem; }
  .up-strip { gap: .5rem; }
  .up-avatar { width: 2.75rem; height: 2.75rem; }
  .feed-grid { grid-template-columns: 1fr; gap: 1.25rem; }
  .feed-grid > :deep(.video-tile) { contain-intrinsic-size: auto 5.5rem; }
  .feed-skeleton { grid-template-columns: 7.5rem minmax(0, 1fr); gap: .75rem; align-items: start; contain-intrinsic-size: auto 5.5rem; }
}
@media (prefers-reduced-motion: reduce) {
  .pull-indicator { position: static; height: auto; }
  .pull-indicator.is-visible { padding-bottom: .5rem; }
  .up-chip:active .up-avatar { transform: none; }
}
</style>
