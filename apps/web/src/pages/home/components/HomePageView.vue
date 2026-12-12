<script setup lang="ts">
import { computed, onActivated, onBeforeUnmount, onDeactivated, onMounted } from 'vue'
import { Play } from '@lucide/vue'
import VideoTile from '@/components/media/VideoTile.vue'
import { EditorialTabs, UiButton, UiSkeleton, UiSpinner } from '@/components/ui'
import { useInfiniteScroll } from '@/composables/useInfiniteScroll'
import { usePullToRefresh } from '@/composables/usePullToRefresh'
import type { HomePageViewModel } from '@/pages/home/types'
import { CHART_SUBCATEGORIES, type FeedCategory } from '@/types/feed'

const props = defineProps<{
  model: HomePageViewModel
  refreshHandler?: () => Promise<void> | void
  loadMoreHandler?: () => Promise<void> | void
}>()

const emit = defineEmits<{
  selectCategory: [category: FeedCategory]
  playChart: []
  exitChart: []
  refresh: []
  loadMore: []
  retry: []
  openVideo: [videoId: string]
}>()

const categoryItems = computed(() => props.model.categories.map((item) => ({ value: item.id, label: item.label })))
const showCategories = computed(() => Boolean(props.model.showHomeCategories))
const chartSubcategories = computed(() => props.model.chartSubcategories ?? CHART_SUBCATEGORIES)
const primaryCategory = computed(() => props.model.activePrimaryCategory ?? props.model.activeCategory)

const pull = usePullToRefresh({
  minRefreshMs: 220,
  enabled: () => !(props.model.status === 'loading' && !props.model.videos.length),
  async onRefresh() {
    if (props.refreshHandler) {
      await props.refreshHandler()
    } else {
      emit('refresh')
    }
  },
})

const infinite = useInfiniteScroll({
  hasMore: () => props.model.hasMore && !props.model.loadMoreError,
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



function onCategoryChange(value: string | number) {
  infinite.resetAutoFills()
  emit('selectCategory', String(value) as FeedCategory)
}

function onHomeReclick() {
  void pull.scrollToTopOrRefresh()
}

let listeningReclick = false
function bindReclick() {
  if (listeningReclick || typeof window === 'undefined') return
  window.addEventListener('miaomusic:home-reclick', onHomeReclick)
  listeningReclick = true
}
function unbindReclick() {
  if (!listeningReclick || typeof window === 'undefined') return
  window.removeEventListener('miaomusic:home-reclick', onHomeReclick)
  listeningReclick = false
}

onMounted(bindReclick)
onActivated(bindReclick)
onDeactivated(unbindReclick)
onBeforeUnmount(unbindReclick)
</script>
<template>
  <section class="home-page" aria-label="发现音乐与视频">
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

    <div class="home-content" :style="pull.contentStyle.value">
      <header v-if="showCategories" class="home-toolbar">
        <EditorialTabs
          class="category-tabs"
          borderless
          aria-label="发现分区"
          :model-value="primaryCategory"
          :items="categoryItems"
          @change="onCategoryChange"
        />
      </header>

      <div v-if="model.chartMode" class="chart-subbar" data-testid="home-chart-bar">
        <div class="chart-subtabs" role="tablist" aria-label="音乐榜单">
          <button
            v-for="sub in chartSubcategories"
            :key="sub.id"
            type="button"
            role="tab"
            class="chart-subtab"
            :class="{ 'is-active': model.activeCategory === sub.id }"
            :aria-selected="model.activeCategory === sub.id"
            @click="onCategoryChange(sub.id)"
          >
            {{ sub.label }}
          </button>
        </div>
        <div class="chart-meta-row">
          <div class="chart-meta-left">
            <span v-if="model.chartLabel" class="chart-label">{{ model.chartLabel }}</span>
            <button
              v-if="!showCategories"
              type="button"
              class="chart-exit-btn"
              @click="emit('exitChart')"
            >
              返回推荐
            </button>
          </div>
          <button
            type="button"
            class="play-chart-btn"
            :disabled="!model.videos.length"
            data-testid="play-chart-btn"
            @click="emit('playChart')"
          >
            <Play aria-hidden="true" />
            <span>播放榜单</span>
          </button>
        </div>
      </div>

      <div v-if="model.errorMessage && model.videos.length" class="inline-banner" role="alert">
        <span>{{ model.errorMessage }}</span>
        <UiButton class="text-button" @click="emit('retry')">重试</UiButton>
      </div>

      <div v-if="(model.status === 'loading' || model.status === 'idle') && !model.videos.length" class="feed-grid" aria-busy="true" aria-label="正在加载推荐视频">
        <article v-for="index in 8" :key="`skeleton-${index}`" class="feed-skeleton">
          <UiSkeleton cover />
          <UiSkeleton :lines="2" />
        </article>
      </div>

      <div v-else-if="model.status === 'error' && !model.videos.length" class="empty-state" role="alert">
        <p>{{ model.errorMessage || '暂时无法加载推荐内容' }}</p>
        <UiButton @click="emit('retry')">重试</UiButton>
      </div>

      <div v-else-if="model.status === 'empty'" class="empty-state">
        <p>当前暂无内容，下拉可刷新</p>
      </div>

      <template v-else>
        <div class="feed-grid" :aria-busy="model.refreshing || model.loadingMore" aria-label="推荐视频列表">
          <VideoTile
            v-for="(video, index) in model.videos"
            :key="video.videoId"
            v-memo="[video.videoId, video.title, video.coverUrl, video.playCountLabel, video.durationLabel, model.chartMode ? index + 1 : 0]"
            :video="video"
            :rank="model.chartMode ? index + 1 : undefined"
            :play-count-label="video.playCountLabel"
            :author-id="video.authorId"
            @open="emit('openVideo', $event)"
          />
        </div>

        <div v-if="model.loadMoreError" class="feed-error" role="alert">
          <span>加载失败 ·</span>
          <button type="button" class="retry-inline" @click="emit('loadMore')">点击重试</button>
        </div>
        <div v-else-if="model.loadingMore" class="feed-loading" role="status" aria-label="正在加载更多">
          <UiSpinner class="feed-spinner" />
        </div>
        <div v-if="model.hasMore" :ref="infinite.setSentinel" class="infinite-sentinel" aria-hidden="true" data-testid="home-load-more" />
        <p v-else class="feed-end">已浏览全部内容</p>
      </template>
    </div>
  </section>
</template>
<style scoped>
.home-page { position: relative; min-width: 0; }
.pull-indicator { position: absolute; top: 0; left: 0; right: 0; height: 2.25rem; display: flex; align-items: center; justify-content: center; gap: .5rem; pointer-events: none; opacity: 0; transition: opacity var(--motion-duration) var(--motion-easing); }
.pull-indicator.is-visible { opacity: 1; }
.pull-track { display: block; width: 3rem; height: 1.5px; background: var(--line); overflow: hidden; }
.pull-fill { display: block; width: 100%; height: 100%; background: var(--ink); transform-origin: center; }
.pull-spinner { width: .875rem; height: .875rem; border-width: 1.5px; color: var(--muted); }
.pull-label { font-size: .72rem; color: var(--muted); }
.pull-indicator.is-armed .pull-label { color: var(--ink); }
.home-content { display: grid; gap: 1.5rem; align-content: start; min-width: 0; }
.home-toolbar { display: flex; align-items: flex-end; min-width: 0; border-bottom: 1px solid var(--line); }
.category-tabs { flex: 1; min-width: 0; }
.chart-subbar { display: grid; gap: .35rem; padding-bottom: .5rem; border-bottom: 1px solid var(--line); min-width: 0; }
.chart-subtabs { display: flex; align-items: center; gap: 1rem; min-width: 0; overflow-x: auto; scrollbar-width: none; }
.chart-subtabs::-webkit-scrollbar { display: none; }
.chart-subtab { position: relative; min-height: 2.5rem; padding: .35rem .1rem; border: 0; border-radius: 0; background: transparent; color: var(--muted); font-size: .8rem; font-weight: 450; white-space: nowrap; flex-shrink: 0; transition: color var(--motion-duration) var(--motion-easing), opacity var(--motion-duration) var(--motion-easing); }
.chart-subtab::after { content: ''; position: absolute; left: 0; right: 0; bottom: .25rem; height: 1px; background: var(--ink); transform: scaleX(0); transition: transform var(--motion-duration) var(--motion-easing); }
.chart-subtab:hover { background: transparent; color: var(--ink); }
.chart-subtab:active { background: var(--soft); opacity: .72; }
.chart-subtab.is-active { color: var(--ink); font-weight: 600; }
.chart-subtab.is-active::after { transform: scaleX(1); }
.chart-meta-row { display: flex; align-items: center; justify-content: space-between; gap: .75rem; min-width: 0; }
.chart-meta-left { display: flex; align-items: center; gap: .75rem; min-width: 0; }
.chart-label { font-size: .74rem; color: var(--muted); font-variant-numeric: tabular-nums; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.chart-exit-btn { min-height: 2.5rem; padding: 0 .25rem; border: 0; border-radius: .25rem; background: transparent; color: var(--muted); font-size: .76rem; text-decoration: underline; text-underline-offset: .25em; white-space: nowrap; }
.chart-exit-btn:hover { background: var(--soft); color: var(--ink); }
.chart-exit-btn:active { background: var(--soft); opacity: .72; }
.play-chart-btn { display: inline-flex; align-items: center; gap: .35rem; min-height: 2.5rem; padding: .25rem .45rem; border: 0; border-radius: .25rem; background: transparent; color: var(--ink); font-size: .8rem; font-weight: 550; white-space: nowrap; flex-shrink: 0; }
.play-chart-btn svg { width: .88rem; height: .88rem; }
.play-chart-btn:hover:not(:disabled) { background: var(--soft); }
.play-chart-btn:active:not(:disabled) { background: var(--soft); opacity: .72; }
.inline-banner { display: flex; align-items: center; justify-content: space-between; gap: 1rem; padding: .5rem 0; border-bottom: 1px solid var(--line); font-size: .8rem; color: var(--muted); }
.feed-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(15.5rem, 1fr)); gap: 2rem 1.25rem; contain: layout style; }
.feed-grid > :deep(.video-tile) { content-visibility: auto; contain-intrinsic-size: auto 16rem; }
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
  .chart-subtabs { gap: .85rem; }
  .chart-subtab, .play-chart-btn, .chart-exit-btn { min-height: 2.75rem; }
  .home-content { gap: 1.15rem; }
  .feed-grid { grid-template-columns: 1fr; gap: 1.25rem; }
  .feed-grid > :deep(.video-tile) { contain-intrinsic-size: auto 5.5rem; }
  .feed-skeleton { grid-template-columns: 7.5rem minmax(0, 1fr); gap: .75rem; align-items: start; contain-intrinsic-size: auto 5.5rem; }
}
@media (prefers-reduced-motion: reduce) {
  .pull-indicator { position: static; height: auto; }
  .pull-indicator.is-visible { padding-bottom: .5rem; }
}
</style>
