<script setup lang="ts">
import { computed, nextTick, onActivated, onBeforeUnmount, onDeactivated, onMounted, ref, watch } from 'vue'
import { Play, RotateCcw } from '@lucide/vue'
import VideoTile from '@/components/media/VideoTile.vue'
import { UiButton, UiSelect, UiSkeleton, UiSpinner, type UiOption } from '@/components/ui'
import { useInfiniteScroll } from '@/composables/useInfiniteScroll'
import { usePullToRefresh } from '@/composables/usePullToRefresh'
import type { RankingPageViewModel } from '@/pages/ranking/hooks/useRankingPage'
import { RANKING_BOARDS, type RankingBoardId } from '@/types/ranking'
import { scrollElementWithinContainer } from '@/utils/scrollSurface'

const FEATURED_BOARDS = RANKING_BOARDS.filter((board) => board.group === 'featured')
const PARTITION_BOARDS = RANKING_BOARDS.filter((board) => board.group === 'partition')

const props = defineProps<{
  model: RankingPageViewModel
  refreshHandler?: () => Promise<void> | void
  loadMoreHandler?: () => Promise<void> | void
}>()

const emit = defineEmits<{
  selectBoard: [board: RankingBoardId]
  selectWeeklyIssue: [issueNumber: number]
  refresh: []
  loadMore: []
  retry: []
  openVideo: [videoId: string]
  playChart: []
}>()

function extractIssueDateSpan(name: string): string {
  const match = name.match(/\d{2}\.\d{2}\s*-\s*\d{2}\.\d{2}/)
  return match ? match[0].replace(/\s*-\s*/, ' - ') : ''
}

const showWeeklyIssuePicker = computed(() =>
  props.model.activeBoard === 'weekly' && props.model.weeklyIssues.length > 0,
)

const weeklySelectItems = computed<UiOption[]>(() =>
  props.model.weeklyIssues.map((issue) => {
    const detail = (issue.subject || issue.name || '').trim()
    const label = detail ? `第 ${issue.number} 期 · ${detail}` : `第 ${issue.number} 期`
    return { value: issue.number, label }
  }),
)

const activeWeeklyValue = computed<number | string>(() =>
  props.model.selectedWeeklyNumber ?? props.model.weeklyIssues[0]?.number ?? '',
)

const selectedWeeklyIssue = computed(() => {
  if (!showWeeklyIssuePicker.value) return null
  const num = props.model.selectedWeeklyNumber
  if (num) {
    return props.model.weeklyIssues.find((issue) => issue.number === num) ?? null
  }
  return props.model.weeklyIssues[0] ?? null
})

const weeklyMetaLine = computed(() => {
  const parts: string[] = []
  const dateSpan = extractIssueDateSpan(selectedWeeklyIssue.value?.name ?? '')
  if (dateSpan) parts.push(dateSpan)
  if (props.model.items.length > 0) {
    parts.push(`共 ${props.model.items.length} 个视频`)
  }
  return parts.join(' · ')
})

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

function onSelectWeeklyIssue(raw: string | number) {
  const parsed = typeof raw === 'number' ? raw : Number.parseInt(String(raw), 10)
  if (!Number.isSafeInteger(parsed) || parsed <= 0) return
  infinite.resetAutoFills()
  emit('selectWeeklyIssue', parsed)
}

const boardStripRef = ref<HTMLElement | null>(null)
const stripHasLeftFade = ref(false)
const stripHasRightFade = ref(false)

function updateBoardStripFade() {
  const el = boardStripRef.value
  if (!el) {
    stripHasLeftFade.value = false
    stripHasRightFade.value = false
    return
  }
  const hasLeft = el.scrollLeft > 1
  const hasRight = el.scrollLeft + el.clientWidth < el.scrollWidth - 1
  if (stripHasLeftFade.value !== hasLeft) stripHasLeftFade.value = hasLeft
  if (stripHasRightFade.value !== hasRight) stripHasRightFade.value = hasRight
}

function scrollActiveBoardTabIntoView() {
  void nextTick(() => {
    const stripEl = boardStripRef.value
    if (!stripEl) return
    const activeBtn = stripEl.querySelector<HTMLElement>('.board-tab.is-active')
    if (activeBtn) {
      scrollElementWithinContainer(activeBtn, stripEl, { inline: 'nearest', paddingInline: 32 })
    }
    updateBoardStripFade()
  })
}

let boardStripObserver: ResizeObserver | null = null
let resizeBound = false

function detachBoardStripObserver() {
  if (boardStripObserver) {
    boardStripObserver.disconnect()
    boardStripObserver = null
  }
}

function attachBoardStripObserver(el: HTMLElement | null) {
  detachBoardStripObserver()
  if (!el || typeof ResizeObserver === 'undefined') return
  boardStripObserver = new ResizeObserver(() => {
    updateBoardStripFade()
  })
  boardStripObserver.observe(el)
}

function bindBoardStrip() {
  if (!resizeBound && typeof window !== 'undefined') {
    window.addEventListener('resize', updateBoardStripFade, { passive: true })
    resizeBound = true
  }
  attachBoardStripObserver(boardStripRef.value)
  scrollActiveBoardTabIntoView()
}

function unbindBoardStrip() {
  if (resizeBound && typeof window !== 'undefined') {
    window.removeEventListener('resize', updateBoardStripFade)
    resizeBound = false
  }
  detachBoardStripObserver()
}

watch(boardStripRef, (el) => {
  attachBoardStripObserver(el)
  void nextTick(updateBoardStripFade)
})

watch(() => props.model.activeBoard, () => {
  scrollActiveBoardTabIntoView()
})

onMounted(bindBoardStrip)
onActivated(bindBoardStrip)
onDeactivated(unbindBoardStrip)
onBeforeUnmount(unbindBoardStrip)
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
      <div class="ranking-subbar">
        <div
          ref="boardStripRef"
          class="board-strip"
          :class="{ 'has-left-fade': stripHasLeftFade, 'has-right-fade': stripHasRightFade }"
          role="tablist"
          aria-label="排行榜分区"
          data-scroll-surface="x"
          data-testid="ranking-board-strip"
          data-no-pull-refresh
          @scroll.passive="updateBoardStripFade"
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

      <div class="ranking-meta-row">
        <div v-if="showWeeklyIssuePicker" class="weekly-issue-picker" data-testid="ranking-weekly-issue-picker">
          <UiSelect
            class="weekly-issue-select"
            aria-label="选择每周必看期数"
            data-testid="ranking-weekly-issue-select"
            :model-value="activeWeeklyValue"
            :items="weeklySelectItems"
            @change="onSelectWeeklyIssue"
          />
          <p v-if="weeklyMetaLine" class="weekly-issue-meta" data-testid="ranking-summary">{{ weeklyMetaLine }}</p>
        </div>
        <p v-else class="ranking-summary" data-testid="ranking-summary">{{ summaryLine }}</p>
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
.pull-indicator { position: absolute; top: 0; left: 0; right: 0; height: 2.25rem; display: flex; align-items: center; justify-content: center; gap: .5rem; pointer-events: none; opacity: 0; transition: opacity var(--motion-duration) var(--motion-easing); }
.pull-indicator.is-visible { opacity: 1; }
.pull-track { display: block; width: 3rem; height: 2px; border-radius: var(--radius-pill, 999px); background: var(--border-subtle, var(--line)); overflow: hidden; }
.pull-fill { display: block; width: 100%; height: 100%; background: var(--ink); transform-origin: center; }
.pull-spinner { width: .875rem; height: .875rem; border-width: 1.5px; color: var(--muted); }
.pull-label { font-size: .72rem; color: var(--muted); }
.pull-indicator.is-armed .pull-label { color: var(--ink); }

.ranking-content {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 1.125rem;
  align-content: start;
  min-width: 0;
}

.ranking-subbar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: .75rem;
  min-width: 0;
  padding: .5rem .625rem;
  border-radius: var(--radius-lg, 1rem);
  background: var(--surface-1, var(--surface));
  border: 1px solid var(--border-subtle, var(--line));
  box-shadow: var(--shadow-sm);
}

.board-strip {
  display: flex;
  align-items: center;
  gap: .25rem;
  flex: 1 1 auto;
  min-width: 0;
  max-width: 100%;
  overflow-x: auto;
  overflow-y: clip;
  overscroll-behavior-x: contain;
  scrollbar-width: none;
  white-space: nowrap;
}
.board-strip::-webkit-scrollbar { display: none; }
.board-strip.has-right-fade {
  -webkit-mask-image: linear-gradient(to right, #000 0, #000 calc(100% - 2rem), transparent 100%);
  mask-image: linear-gradient(to right, #000 0, #000 calc(100% - 2rem), transparent 100%);
}
.board-strip.has-left-fade {
  -webkit-mask-image: linear-gradient(to right, transparent 0, #000 2rem, #000 100%);
  mask-image: linear-gradient(to right, transparent 0, #000 2rem, #000 100%);
}
.board-strip.has-left-fade.has-right-fade {
  -webkit-mask-image: linear-gradient(to right, transparent 0, #000 1.5rem, #000 calc(100% - 1.5rem), transparent 100%);
  mask-image: linear-gradient(to right, transparent 0, #000 1.5rem, #000 calc(100% - 1.5rem), transparent 100%);
}

.board-tab {
  position: relative;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-height: 2.25rem;
  padding: 0 .875rem;
  border: 0;
  border-radius: var(--radius-pill, 999px);
  background: transparent;
  color: var(--muted);
  font-size: .84rem;
  font-weight: 500;
  white-space: nowrap;
  flex-shrink: 0;
  transition:
    color var(--motion-duration) var(--motion-easing),
    background var(--motion-duration) var(--motion-easing),
    box-shadow var(--motion-duration) var(--motion-easing),
    opacity var(--motion-duration) var(--motion-easing);
}
.board-tab:hover {
  background: var(--surface-hover, var(--soft));
  color: var(--ink);
}
.board-tab:active { opacity: .78; }
.board-tab.is-active {
  background: var(--surface-2, var(--soft));
  color: var(--ink);
  font-weight: 600;
}

:root[data-appearance="dark"] .board-tab.is-active {
  background: var(--surface-3, #272932);
  box-shadow: inset 0 0 0 1px var(--border-subtle);
}
@media (prefers-color-scheme: dark) {
  :root[data-appearance="system"] .board-tab.is-active {
    background: var(--surface-3, #272932);
    box-shadow: inset 0 0 0 1px var(--border-subtle);
  }
}

.board-divider {
  width: 1px;
  height: .95rem;
  margin: 0 .25rem;
  background: var(--border-subtle, var(--line));
  flex-shrink: 0;
}

.play-chart-btn {
  flex-shrink: 0;
  min-height: 2.25rem;
  padding: .4rem 1.05rem;
  font-size: .82rem;
}

.ranking-meta-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  flex-wrap: wrap;
  gap: .5rem .75rem;
  padding: 0 .2rem;
  min-width: 0;
}
.weekly-issue-picker {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: .45rem .65rem;
  min-width: 0;
  max-width: 100%;
}
.weekly-issue-select {
  width: auto;
  min-width: min(11.5rem, 100%);
  max-width: min(22rem, 100%);
}
.weekly-issue-select :deep(.ui-select-trigger) {
  min-height: 2.125rem;
  padding: .3rem .8rem;
  font-size: var(--text-meta, .8125rem);
  font-variant-numeric: tabular-nums;
}
.weekly-issue-select :deep(.ui-select-menu) {
  max-height: min(20rem, 50dvh);
  overflow-y: auto;
  overflow-x: clip;
}
.weekly-issue-select :deep(.ui-select-option) {
  white-space: normal;
  overflow-wrap: anywhere;
  font-variant-numeric: tabular-nums;
}
.weekly-issue-meta {
  margin: 0;
  font-size: .78rem;
  color: var(--muted);
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}
.ranking-summary {
  margin: 0;
  font-size: .8rem;
  color: var(--muted);
  font-variant-numeric: tabular-nums;
}

.ranking-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(15.25rem, 1fr));
  gap: 1.5rem 1.125rem;
  contain: style;
}
.ranking-skeleton {
  display: grid;
  gap: .625rem;
  min-width: 0;
  align-content: start;
}

.editorial-note {
  margin: .15rem 0 0;
  font-size: .74rem;
  line-height: 1.45;
  color: var(--muted-2, var(--muted));
  display: -webkit-box;
  -webkit-box-orient: vertical;
  -webkit-line-clamp: 2;
  overflow: hidden;
}

.ranking-error,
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
.stream-loading { display: flex; align-items: center; justify-content: center; height: 2rem; padding: .5rem 0; }
.stream-spinner { width: .875rem; height: .875rem; border-width: 1.5px; color: var(--muted); opacity: .75; }
.stream-error { display: flex; align-items: center; justify-content: center; gap: .5rem; min-height: 2.75rem; font-size: .8rem; color: var(--muted); }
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
.stream-end { text-align: center; padding: 1.5rem 0 .5rem; font-size: .75rem; color: var(--muted-2, var(--muted)); }

@media (max-width: 640px) {
  .ranking-subbar {
    flex-wrap: wrap;
    padding: .5rem;
    gap: .5rem;
    border-radius: var(--radius-md, .75rem);
  }
  .board-strip {
    width: 100%;
  }
  .board-tab { min-height: 2.5rem; padding: 0 .75rem; font-size: .82rem; }
  .play-chart-btn {
    min-height: 2.5rem;
    width: 100%;
  }
}

@media (max-width: 600px) {
  .ranking-content { gap: 1rem; }
  .weekly-issue-picker {
    width: 100%;
    flex-direction: column;
    align-items: flex-start;
    gap: .35rem;
  }
  .weekly-issue-select {
    width: 100%;
    max-width: 100%;
  }
  .weekly-issue-select :deep(.ui-select-trigger) {
    min-height: 2.5rem;
    width: 100%;
  }
  .ranking-grid { grid-template-columns: 1fr; gap: 1rem; }
  .ranking-skeleton { grid-template-columns: 7.5rem minmax(0, 1fr); gap: .75rem; align-items: start; }
  .retry-inline { min-height: 2.75rem; }
}

@media (prefers-reduced-motion: reduce) {
  .pull-indicator { position: static; height: auto; }
  .pull-indicator.is-visible { padding-bottom: .5rem; }
}
</style>
