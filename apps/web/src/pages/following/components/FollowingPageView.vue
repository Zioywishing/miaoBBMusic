<script setup lang="ts">
import { computed, getCurrentInstance, inject, nextTick, onActivated, onBeforeUnmount, onDeactivated, onMounted, ref, watch } from 'vue'
import { Users } from '@lucide/vue'
import type { DynamicVideoOpenPayload } from '@/components/dynamic/DynamicFeedCard.vue'
import DynamicFeedList, {
  DYNAMIC_COMMENT_COUNT_ADJUST_KEY,
  type DynamicCommentCountDeltaPayload,
} from '@/components/dynamic/DynamicFeedList.vue'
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
  commentCountDelta: [payload: DynamicCommentCountDeltaPayload]
  openUser: [mid: string]
  openLiveRoom: [roomId: number]
  likeDynamic: [item: DynamicFeedItem]
  goLogin: []
}>()

const brokenAvatars = ref<Record<string, boolean>>({})
const upStripRef = ref<HTMLElement | null>(null)
const upStripHasLeftFade = ref(false)
const upStripHasRightFade = ref(false)
const instance = getCurrentInstance()
const injectedAdjustCommentCount = inject(DYNAMIC_COMMENT_COUNT_ADJUST_KEY, null)

function handleCommentCountDelta(payload: DynamicCommentCountDeltaPayload) {
  emit('commentCountDelta', payload)
  if (!instance?.vnode.props?.onCommentCountDelta) {
    injectedAdjustCommentCount?.(payload)
  }
}

const isVideoGrid = computed(() => props.model.feedType === 'video')
const liveUsers = computed(() => (props.model.loggedIn ? (props.model.liveUsers ?? []) : []))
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

function updateUpStripFade() {
  const el = upStripRef.value
  if (!el) {
    upStripHasLeftFade.value = false
    upStripHasRightFade.value = false
    return
  }
  const hasLeft = el.scrollLeft > 1
  const hasRight = el.scrollLeft + el.clientWidth < el.scrollWidth - 1
  if (upStripHasLeftFade.value !== hasLeft) upStripHasLeftFade.value = hasLeft
  if (upStripHasRightFade.value !== hasRight) upStripHasRightFade.value = hasRight
}

let upStripObserver: ResizeObserver | null = null
function detachUpStripObserver() {
  if (upStripObserver) {
    upStripObserver.disconnect()
    upStripObserver = null
  }
}
function attachUpStripObserver(el: HTMLElement | null) {
  detachUpStripObserver()
  if (!el || typeof ResizeObserver === 'undefined') return
  upStripObserver = new ResizeObserver(() => {
    updateUpStripFade()
  })
  upStripObserver.observe(el)
}

watch(upStripRef, (el) => {
  attachUpStripObserver(el)
  void nextTick(updateUpStripFade)
})

watch(
  [() => props.model.loggedIn, () => props.model.ups.length, () => liveUsers.value.length] as const,
  () => {
    void nextTick(updateUpStripFade)
  },
)

let listeningReclick = false
function bindReclick() {
  if (!listeningReclick && typeof window !== 'undefined') {
    window.addEventListener('miaomusic:following-reclick', onFollowingReclick)
    window.addEventListener('resize', updateUpStripFade, { passive: true })
    listeningReclick = true
  }
  attachUpStripObserver(upStripRef.value)
  void nextTick(updateUpStripFade)
}
function unbindReclick() {
  if (listeningReclick && typeof window !== 'undefined') {
    window.removeEventListener('miaomusic:following-reclick', onFollowingReclick)
    window.removeEventListener('resize', updateUpStripFade)
    listeningReclick = false
  }
  detachUpStripObserver()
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

      <div class="following-content" :class="{ 'is-video-grid': isVideoGrid }" :style="pull.contentStyle.value">
        <header v-if="model.ups.length || liveUsers.length" class="following-header">
          <div
            ref="upStripRef"
            class="up-strip"
            :class="{ 'has-left-fade': upStripHasLeftFade, 'has-right-fade': upStripHasRightFade }"
            data-scroll-surface="x"
            data-no-pull-refresh="true"
            @scroll.passive="updateUpStripFade"
          >
            <div
              v-if="liveUsers.length"
              class="up-live-group"
              role="group"
              aria-label="正在直播的关注主播"
              data-testid="following-live-strip"
            >
              <button
                v-for="up in liveUsers"
                :key="`live-${up.mid}-${up.roomId}`"
                type="button"
                class="up-chip is-live-anchor"
                data-testid="following-live-item"
                :aria-label="`进入 ${up.name} 的直播间：${up.title}`"
                :title="up.title"
                @click="emit('openLiveRoom', up.roomId)"
              >
                <span class="up-avatar" aria-hidden="true">
                  <img
                    v-if="up.avatarUrl && !brokenAvatars[`live:${up.mid}`]"
                    :src="up.avatarUrl"
                    alt=""
                    loading="lazy"
                    decoding="async"
                    @error="markAvatarBroken(`live:${up.mid}`)"
                  />
                  <span v-else class="up-initial">{{ up.initial }}</span>
                  <span class="up-live-dot" />
                </span>
                <span class="up-name">{{ up.name }}</span>
                <span class="up-live-sub">直播中</span>
              </button>
            </div>

            <span
              v-if="liveUsers.length && model.ups.length"
              class="up-strip-divider"
              aria-hidden="true"
              data-testid="following-live-divider"
            />

            <div
              v-if="model.ups.length"
              class="up-filter-group"
              role="tablist"
              aria-label="关注 UP 主筛选"
            >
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
                    decoding="async"
                    @error="markAvatarBroken(up.mid)"
                  />
                  <span v-else class="up-initial">{{ up.initial }}</span>
                  <span v-if="up.hasUpdate" class="up-dot" />
                </span>
                <span class="up-name">{{ up.name }}</span>
              </button>
            </div>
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
            @comment-count-delta="handleCommentCountDelta"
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

.pull-indicator { position: absolute; top: 0; left: 0; right: 0; height: 2.25rem; display: flex; align-items: center; justify-content: center; gap: .5rem; pointer-events: none; opacity: 0; transition: opacity var(--motion-duration) var(--motion-easing); }
.pull-indicator.is-visible { opacity: 1; }
.pull-track { display: block; width: 3rem; height: 2px; border-radius: var(--radius-pill, 999px); background: var(--border-subtle, var(--line)); overflow: hidden; }
.pull-fill { display: block; width: 100%; height: 100%; background: var(--ink); transform-origin: center; }
.pull-spinner { width: .875rem; height: .875rem; border-width: 1.5px; color: var(--muted); }
.pull-label { font-size: .72rem; color: var(--muted); }
.pull-indicator.is-armed .pull-label { color: var(--ink); }

.following-content { display: grid; grid-template-columns: minmax(0, 1fr); gap: 1.15rem; align-content: start; min-width: 0; }
.following-header { min-width: 0; max-width: 100%; }

.up-strip {
  display: flex;
  align-items: flex-start;
  gap: .85rem;
  min-width: 0;
  max-width: 100%;
  overflow-x: auto;
  overflow-y: clip;
  overscroll-behavior-x: contain;
  scrollbar-width: none;
  padding: .35rem .25rem;
}
.up-strip::-webkit-scrollbar { display: none; }
.up-strip.has-right-fade {
  -webkit-mask-image: linear-gradient(to right, #000 0, #000 calc(100% - 1.5rem), transparent 100%);
  mask-image: linear-gradient(to right, #000 0, #000 calc(100% - 1.5rem), transparent 100%);
}
.up-strip.has-left-fade {
  -webkit-mask-image: linear-gradient(to right, transparent 0, #000 1.5rem, #000 100%);
  mask-image: linear-gradient(to right, transparent 0, #000 1.5rem, #000 100%);
}
.up-strip.has-left-fade.has-right-fade {
  -webkit-mask-image: linear-gradient(to right, transparent 0, #000 1.25rem, #000 calc(100% - 1.25rem), transparent 100%);
  mask-image: linear-gradient(to right, transparent 0, #000 1.25rem, #000 calc(100% - 1.25rem), transparent 100%);
}
.up-live-group,
.up-filter-group {
  display: flex;
  align-items: flex-start;
  gap: .85rem;
  flex-shrink: 0;
}
.up-strip-divider {
  width: 1px;
  height: 2.5rem;
  margin: .35rem .1rem 0;
  flex-shrink: 0;
  background: var(--border-subtle, var(--line));
}

.up-chip {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: .4rem;
  min-width: 4rem;
  max-width: 4.75rem;
  min-height: 4.5rem;
  padding: .2rem;
  border: 0;
  border-radius: var(--radius-md, .75rem);
  background: transparent;
  color: var(--muted);
  cursor: pointer;
  flex-shrink: 0;
  transition: color var(--motion-duration) var(--motion-easing), opacity var(--motion-duration) var(--motion-easing);
}
.up-chip:hover { background: transparent; color: var(--ink); }
.up-chip:active { background: transparent; opacity: .8; }
.up-chip:active .up-avatar { transform: scale(.94); }
.up-chip.is-active { color: var(--ink); }

.up-avatar {
  position: relative;
  display: grid;
  place-items: center;
  width: 3rem;
  height: 3rem;
  border-radius: 50%;
  background: var(--surface-2, var(--soft));
  border: 1px solid var(--border-subtle, var(--line));
  color: var(--muted);
  transition:
    border-color var(--motion-duration) var(--motion-easing),
    transform var(--motion-duration) var(--motion-easing),
    background var(--motion-duration) var(--motion-easing);
}
.up-avatar img { display: block; width: 100%; height: 100%; border-radius: 50%; object-fit: cover; }
.up-avatar.is-all svg { width: 1.15rem; height: 1.15rem; }
.up-chip:hover .up-avatar { border-color: var(--border-strong, var(--focus)); }
.up-chip.is-active .up-avatar {
  border: 1.5px solid var(--border-strong, var(--line));
  background: var(--surface-2, var(--soft));
  box-shadow: 0 0 0 2px var(--bg-canvas, var(--surface)), 0 0 0 3.5px var(--cta-bg, var(--ink));
  color: var(--ink);
}
.up-initial { font-size: .92rem; font-weight: 600; color: var(--muted); }
.up-dot {
  position: absolute;
  top: 0;
  right: 0;
  width: 8px;
  height: 8px;
  border-radius: 50%;
  background: var(--accent, var(--ink));
  border: 2px solid var(--bg-canvas, var(--surface));
}
.up-name {
  font-size: .74rem;
  line-height: 1.3;
  max-width: 4.5rem;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  text-align: center;
}
.up-chip.is-active .up-name { font-weight: 600; }
.up-chip.is-live-anchor .up-avatar {
  border: 2px solid var(--bg-canvas, var(--surface));
  box-shadow: 0 0 0 2px var(--accent);
}
.up-chip.is-live-anchor .up-name {
  color: var(--ink);
}
.up-live-dot {
  position: absolute;
  right: -1px;
  bottom: -1px;
  width: 10px;
  height: 10px;
  border-radius: 50%;
  background: var(--live);
  border: 2px solid var(--bg-canvas, var(--surface));
}
.up-live-sub {
  font-size: .66rem;
  line-height: 1.2;
  color: var(--accent-ink, var(--accent));
  font-weight: 500;
  margin-top: -.2rem;
}

.feed-type-bar {
  display: flex;
  align-items: center;
  width: 100%;
  margin: 0;
  min-width: 0;
}
.following-header {
  width: 100%;
  margin: 0;
}
.like-feedback { margin: 0; font-size: .8rem; color: var(--muted); text-align: center; }

.inline-banner {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 1rem;
  padding: .65rem 1rem;
  border-radius: var(--radius-md, .75rem);
  background: var(--surface-1, var(--soft));
  border: 1px solid var(--border-subtle, var(--line));
  font-size: .82rem;
  color: var(--muted);
}

.feed-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(13.5rem, 1fr));
  gap: 1.35rem 1rem;
  contain: style;
}
.feed-skeleton { display: grid; gap: .625rem; min-width: 0; align-content: start; contain: style; }

.empty-state {
  display: grid;
  justify-items: center;
  align-content: center;
  gap: .85rem;
  min-height: 14rem;
  padding: 2rem 1rem;
  color: var(--muted);
  font-size: .86rem;
  text-align: center;
}

.infinite-sentinel { height: 1px; width: 100%; pointer-events: none; }
.feed-loading { display: flex; align-items: center; justify-content: center; height: 2rem; padding: .5rem 0; }
.feed-spinner { width: .875rem; height: .875rem; border-width: 1.5px; color: var(--muted); opacity: .75; }
.feed-error { display: flex; align-items: center; justify-content: center; gap: .5rem; min-height: 2.75rem; font-size: .8rem; color: var(--muted); }
.retry-inline {
  min-height: 2.25rem;
  padding: 0 .75rem;
  border: 1px solid var(--border-subtle, var(--line));
  border-radius: var(--radius-pill, 999px);
  background: var(--surface-1, transparent);
  color: var(--ink);
  font-size: .78rem;
  font-weight: 500;
}
.retry-inline:hover { background: var(--surface-2, var(--soft)); border-color: var(--border-strong, var(--line)); }
.retry-inline:active { opacity: .78; }
.feed-end { text-align: center; padding: 1.5rem 0 .5rem; font-size: .75rem; color: var(--muted-2, var(--muted)); }

@media (max-width: 600px) {
  .following-content { gap: 1rem; }
  .up-strip,
  .up-live-group,
  .up-filter-group { gap: .6rem; }
  .up-avatar { width: 2.75rem; height: 2.75rem; }
  .feed-grid { grid-template-columns: minmax(0, 1fr); min-width: 0; gap: 1rem; }
  .feed-skeleton { grid-template-columns: 7.5rem minmax(0, 1fr); gap: .75rem; align-items: start; }
  .retry-inline { min-height: 2.75rem; }
}
@media (prefers-reduced-motion: reduce) {
  .pull-indicator { position: static; height: auto; }
  .pull-indicator.is-visible { padding-bottom: .5rem; }
  .up-chip:active .up-avatar { transform: none; }
}
</style>
