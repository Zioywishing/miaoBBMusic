<script setup lang="ts">
import { computed } from 'vue'
import { Play, RotateCcw } from '@lucide/vue'
import VideoTile from '@/components/media/VideoTile.vue'
import { UiButton, UiSkeleton, UiSpinner } from '@/components/ui'
import { useInfiniteScroll } from '@/composables/useInfiniteScroll'
import { usePullToRefresh } from '@/composables/usePullToRefresh'
import type { RankingPageViewModel } from '@/pages/ranking/hooks/useRankingPage'
import { RANKING_BOARDS, type RankingBoardId } from '@/types/ranking'

const FEATURED_BOARDS = RANKING_BOARDS.filter((board) => board.group === 'featured')
const PARTITION_BOARDS = RANKING_BOARDS.filter((board) => board.group === 'partition')

const props = defineProps<{
  model: RankingPageViewModel
  refreshHandler?: () => Promise<void> | void
  loadMoreHandler?: () => Promise<void> | void
}>()

const emit = defineEmits<{
  selectBoard: [board: RankingBoardId]
  refresh: []
  loadMore: []
  retry: []
  openVideo: [videoId: string]
  playChart: []
}>()

const summaryLine = computed(() => {
  const parts: string[] = [props.model.chartLabel || props.model.activeBoardLabel]
  if (props.model.items.length > 0) {
    parts.push(`共 ${props.model.items.length} 个视频`)
  }
  return parts.join(' · ')
})

const pull = usePullToRefresh({
  minRefreshMs: 220,
  enabled: () => !(props.model.status === 'loading' && props.model.items.length === 0),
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

function onSelectBoard(board: RankingBoardId) {
  infinite.resetAutoFills()
  emit('selectBoard', board)
}
</script>

<template>
  <section class="ranking-page" aria-label="全站排行榜">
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

    <div class="ranking-content" :style="pull.contentStyle.value">
      <div class="board-strip-wrap">
        <div
          class="board-strip"
          role="tablist"
          aria-label="排行榜分区"
          data-testid="ranking-board-strip"
          data-no-pull-refresh
        >
          <button
            v-for="board in FEATURED_BOARDS"
            :key="board.id"
            type="button"
            role="tab"
            class="board-tab"
            :class="{ 'is-active': model.activeBoard === board.id }"
            :aria-selected="model.activeBoard === board.id"
            :data-testid="`ranking-tab-${board.id}`"
            @click="onSelectBoard(board.id)"
          >
            {{ board.label }}
          </button>

          <span class="board-divider" aria-hidden="true" />

          <button
            v-for="board in PARTITION_BOARDS"
            :key="board.id"
            type="button"
            role="tab"
            class="board-tab"
            :class="{ 'is-active': model.activeBoard === board.id }"
            :aria-selected="model.activeBoard === board.id"
            :data-testid="`ranking-tab-${board.id}`"
            @click="onSelectBoard(board.id)"
          >
            {{ board.label }}
          </button>
        </div>
      </div>

      <div class="ranking-toolbar">
        <p class="ranking-summary" data-testid="ranking-summary">{{ summaryLine }}</p>
        <UiButton
          v-if="model.items.length > 0"
          class="primary play-chart-btn"
          data-testid="ranking-play-chart"
          @click="emit('playChart')"
        >
          <Play aria-hidden="true" />
          <span>播放榜单</span>
        </UiButton>
      </div>

      <div
        v-if="(model.status === 'loading' || model.status === 'idle') && model.items.length === 0"
        class="ranking-grid"
        aria-busy="true"
        aria-label="正在加载排行榜"
      >
        <article v-for="index in 8" :key="`rank-sk-${index}`" class="ranking-skeleton">
          <UiSkeleton cover />
          <UiSkeleton :lines="2" />
        </article>
      </div>

      <div v-else-if="model.status === 'error' && model.items.length === 0" class="ranking-error" role="alert">
        <p>{{ model.errorMessage || '排行榜加载失败，请重试' }}</p>
        <UiButton @click="emit('retry')">
          <RotateCcw aria-hidden="true" />
          <span>重试</span>
        </UiButton>
      </div>

      <div v-else-if="model.status === 'empty' && model.items.length === 0" class="empty-state">
        <p>该榜单暂无数据</p>
      </div>

      <template v-else>
        <div class="ranking-grid" data-testid="ranking-grid" aria-label="排行榜视频列表">
          <VideoTile
            v-for="video in model.items"
            :key="video.videoId"
            :video="video"
            :rank="video.rank"
            :play-count-label="video.playCountLabel"
            :author-id="video.authorId"
            @open="emit('openVideo', $event)"
          >
            <template v-if="video.editorialNote" #meta>
              <p class="editorial-note" data-testid="ranking-editorial-note">{{ video.editorialNote }}</p>
            </template>
          </VideoTile>
        </div>

        <div :ref="infinite.setSentinel" class="infinite-sentinel" aria-hidden="true" />

        <div v-if="model.loadingMore" class="stream-loading" role="status" aria-label="正在加载更多榜单视频">
          <UiSpinner class="stream-spinner" />
        </div>
        <div v-else-if="model.loadMoreError" class="stream-error" role="alert">
          <span>{{ model.loadMoreError }}</span>
          <button type="button" class="retry-inline" @click="emit('loadMore')">点击重试</button>
        </div>
        <p v-else-if="!model.hasMore" class="stream-end">已浏览全部内容</p>
      </template>
    </div>
  </section>
</template>

<style scoped>
.ranking-page { position: relative; min-width: 0; }
.pull-indicator { position: absolute; top: -2.25rem; left: 0; right: 0; height: 2rem; display: flex; align-items: center; justify-content: center; gap: .5rem; pointer-events: none; opacity: 0; transition: opacity var(--motion-duration) var(--motion-easing); }
.pull-indicator.is-visible { opacity: 1; }
.pull-track { display: block; width: 3rem; height: 1.5px; background: var(--line); overflow: hidden; }
.pull-fill { display: block; width: 100%; height: 100%; background: var(--ink); transform-origin: center; }
.pull-spinner { width: .875rem; height: .875rem; border-width: 1.5px; color: var(--muted); }
.pull-label { font-size: .72rem; color: var(--muted); }
.pull-indicator.is-armed .pull-label { color: var(--ink); }

.ranking-content { display: grid; gap: 1.25rem; align-content: start; min-width: 0; }
.board-strip-wrap { border-bottom: 1px solid var(--line); min-width: 0; max-width: 100%; }
.board-strip {
  display: flex;
  align-items: center;
  gap: 1.15rem;
  min-width: 0;
  max-width: 100%;
  overflow-x: auto;
  overscroll-behavior-x: contain;
  scrollbar-width: none;
  white-space: nowrap;
}
.board-strip::-webkit-scrollbar { display: none; }

.board-tab {
  position: relative;
  display: inline-flex;
  align-items: center;
  min-height: 2.5rem;
  padding: .45rem .05rem;
  border: 0;
  border-radius: 0;
  background: transparent;
  color: var(--muted);
  font-size: .86rem;
  font-weight: 450;
  white-space: nowrap;
  flex-shrink: 0;
  transition: color var(--motion-duration) var(--motion-easing), opacity var(--motion-duration) var(--motion-easing);
}
.board-tab:hover { background: transparent; color: var(--ink); }
.board-tab:active { background: var(--soft); opacity: .78; }
.board-tab.is-active { color: var(--ink); font-weight: 600; }
.board-tab::after {
  content: '';
  position: absolute;
  left: 0;
  right: 0;
  bottom: 0;
  height: 1.5px;
  background: var(--ink);
  transform: scaleX(0);
  transform-origin: center;
  transition: transform var(--motion-duration) var(--motion-easing);
}
.board-tab.is-active::after { transform: scaleX(1); }

.board-divider {
  width: 1px;
  height: .75rem;
  background: var(--line);
  flex-shrink: 0;
}

.ranking-toolbar {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: .75rem;
}
.ranking-summary {
  margin: 0;
  font-size: .8rem;
  color: var(--muted);
  font-variant-numeric: tabular-nums;
}
.play-chart-btn { min-height: 2.5rem; }

.ranking-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(15.25rem, 1fr));
  gap: 2rem 1.25rem;
  contain: layout style;
}
.ranking-grid > :deep(.video-tile) {
  content-visibility: auto;
  contain-intrinsic-size: auto 16rem;
  overflow-clip-margin: 6px;
}
.ranking-skeleton {
  display: grid;
  gap: .6rem;
  min-width: 0;
  align-content: start;
}
.editorial-note {
  margin: .15rem 0 0;
  font-size: .74rem;
  line-height: 1.45;
  color: var(--muted);
  display: -webkit-box;
  -webkit-box-orient: vertical;
  -webkit-line-clamp: 2;
  overflow: hidden;
}

.ranking-error {
  display: grid;
  justify-items: center;
  gap: .85rem;
  padding: 2.5rem 1rem;
  color: var(--muted);
  font-size: .86rem;
  text-align: center;
}

.infinite-sentinel { height: 1px; width: 100%; pointer-events: none; }
.stream-loading { display: flex; align-items: center; justify-content: center; height: 2rem; padding: .5rem 0; }
.stream-spinner { width: .875rem; height: .875rem; border-width: 1.5px; color: var(--muted); opacity: .75; }
.stream-error { display: flex; align-items: center; justify-content: center; gap: .35rem; min-height: 2.75rem; font-size: .78rem; color: var(--muted); }
.retry-inline { min-height: 2.75rem; padding: 0 .35rem; border: 0; background: transparent; color: var(--ink); font-size: .78rem; text-decoration: underline; text-underline-offset: .25em; }
.retry-inline:hover { background: transparent; opacity: .78; }
.retry-inline:active { background: var(--soft); opacity: .72; }
.stream-end { text-align: center; padding: 1.25rem 0 .5rem; font-size: .74rem; color: var(--muted); }

@media (max-width: 600px) {
  .board-tab,
  .play-chart-btn { min-height: 2.75rem; }
  .ranking-grid { grid-template-columns: 1fr; gap: 1.25rem; }
  .ranking-grid > :deep(.video-tile) { contain-intrinsic-size: auto 5.5rem; }
  .ranking-skeleton { grid-template-columns: 7.5rem minmax(0, 1fr); gap: .75rem; align-items: start; }
}

@media (prefers-reduced-motion: reduce) {
  .pull-indicator { position: static; height: auto; }
  .pull-indicator.is-visible { padding-bottom: .5rem; }
  .board-tab::after { transition: none; }
}
</style>
