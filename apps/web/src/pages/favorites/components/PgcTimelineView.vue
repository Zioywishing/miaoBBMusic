<script setup lang="ts">
import { computed, nextTick, ref, watch, type ComponentPublicInstance } from 'vue'
import { Calendar } from '@lucide/vue'
import MediaCover from '@/components/media/MediaCover.vue'
import { UiButton, UiSkeleton, UiSpinner } from '@/components/ui'
import { usePullToRefresh } from '@/composables/usePullToRefresh'
import type {
  PgcTimelineEpisodeView,
  PgcTimelineViewModel,
} from '@/pages/favorites/hooks/usePgcTimeline'
import type { PgcTimelineType } from '@/types/pgcFollow'

defineOptions({ name: 'PgcTimelineView' })

const props = defineProps<{
  model: PgcTimelineViewModel
  refreshHandler?: () => Promise<void> | void
}>()

const emit = defineEmits<{
  selectType: [timelineType: PgcTimelineType]
  selectDate: [date: string]
  openEpisode: [episode: PgcTimelineEpisodeView]
  retry: []
}>()

const daysRailRef = ref<HTMLElement | null>(null)
const dayBtnMap = new Map<string, HTMLButtonElement>()

function setDayBtnRef(date: string, el: Element | ComponentPublicInstance | null) {
  if (el instanceof HTMLButtonElement) {
    dayBtnMap.set(date, el)
  } else {
    dayBtnMap.delete(date)
  }
}

const pull = usePullToRefresh({
  onRefresh: async () => {
    if (props.refreshHandler) {
      await props.refreshHandler()
    } else {
      emit('retry')
    }
  },
  enabled: () => props.model.status !== 'loading',
})

const showPullIndicator = computed(
  () =>
    pull.state.value === 'pulling'
    || pull.state.value === 'armed'
    || pull.state.value === 'refreshing'
    || props.model.refreshing,
)

const pullLabel = computed(() => {
  if (pull.state.value === 'refreshing' || props.model.refreshing) return '正在刷新'
  if (pull.state.value === 'armed') return '释放刷新'
  return '下拉刷新'
})

const pullFillStyle = computed(() => ({
  transform: `scaleX(${pull.progress.value})`,
}))

function centerTodayButton() {
  const today = props.model.days.find((day) => day.isToday)
  if (!today) return
  const btn = dayBtnMap.get(today.date)
  if (btn && typeof btn.scrollIntoView === 'function') {
    btn.scrollIntoView({ inline: 'center', block: 'nearest', behavior: 'instant' as ScrollBehavior })
  }
}

watch(
  () => [props.model.timelineType, props.model.days.length] as const,
  ([, count]) => {
    if (count > 0) {
      void nextTick(centerTodayButton)
    }
  },
  { immediate: true },
)

function onDaysRailWheel(event: WheelEvent) {
  const rail = daysRailRef.value
  if (!rail || rail.scrollWidth <= rail.clientWidth) return
  if (Math.abs(event.deltaY) > Math.abs(event.deltaX) && event.deltaY !== 0) {
    event.preventDefault()
    rail.scrollLeft += event.deltaY
  }
}
</script>

<template>
  <div class="pgc-timeline-view" data-testid="pgc-timeline-view">
    <div
      class="pull-indicator"
      :class="{ 'is-visible': showPullIndicator, 'is-armed': pull.state.value === 'armed' }"
      :aria-hidden="!showPullIndicator"
      role="status"
      aria-live="polite"
    >
      <UiSpinner v-if="pull.state.value === 'refreshing' || model.refreshing" class="pull-spinner" />
      <span v-else class="pull-track" aria-hidden="true">
        <span class="pull-fill" :style="pullFillStyle"></span>
      </span>
      <span class="pull-label">{{ pullLabel }}</span>
    </div>

    <div class="timeline-content" :style="pull.contentStyle.value">
      <div class="timeline-subbar">
        <div class="timeline-type-tabs" role="tablist" aria-label="时间表分区">
          <button
            type="button"
            role="tab"
            class="timeline-type-tab"
            :class="{ 'is-active': model.timelineType === 1 }"
            :aria-selected="model.timelineType === 1"
            data-testid="timeline-type-anime"
            @click="emit('selectType', 1)"
          >
            番剧
          </button>
          <button
            type="button"
            role="tab"
            class="timeline-type-tab"
            :class="{ 'is-active': model.timelineType === 4 }"
            :aria-selected="model.timelineType === 4"
            data-testid="timeline-type-guochuang"
            @click="emit('selectType', 4)"
          >
            国创
          </button>
        </div>

        <span
          v-if="model.status === 'ready'"
          class="timeline-day-count"
          data-testid="pgc-timeline-day-count"
        >
          当日 {{ model.episodes.length }} 部
        </span>
      </div>

      <div
        v-if="model.errorMessage && model.days.length > 0"
        class="timeline-inline-error"
        role="alert"
      >
        <span>{{ model.errorMessage }}</span>
        <UiButton class="text-button timeline-retry-inline" @click="emit('retry')">重试</UiButton>
      </div>

      <div v-if="model.days.length > 0" class="timeline-days-wrap">
        <div
          ref="daysRailRef"
          class="timeline-days-rail"
          role="tablist"
          aria-label="选择日期"
          data-no-pull-refresh="true"
          data-testid="pgc-timeline-days"
          @wheel="onDaysRailWheel"
        >
          <button
            v-for="day in model.days"
            :key="day.date"
            :ref="(el) => setDayBtnRef(day.date, el)"
            type="button"
            role="tab"
            class="timeline-day-btn"
            :class="{
              'is-active': model.selectedDate === day.date,
              'is-today': day.isToday,
            }"
            :aria-selected="model.selectedDate === day.date"
            :data-testid="`timeline-day-btn-${day.date}`"
            @click="emit('selectDate', day.date)"
          >
            <span class="timeline-day-week">{{ day.weekLabel }}</span>
            <span class="timeline-day-date">{{ day.date }}</span>
          </button>
        </div>
      </div>

      <div
        v-if="(model.status === 'loading' || model.status === 'idle') && model.days.length === 0"
        class="timeline-grid"
        aria-busy="true"
        aria-label="正在加载新番时间表"
      >
        <article v-for="slot in 4" :key="slot" class="timeline-skeleton-card">
          <UiSkeleton class="timeline-skeleton-cover" radius="8px" />
          <div class="timeline-skeleton-body">
            <UiSkeleton width="55%" height="0.8rem" />
            <UiSkeleton :lines="2" />
            <UiSkeleton width="40%" height="0.75rem" class="timeline-skeleton-bottom" />
          </div>
        </article>
      </div>

      <div
        v-else-if="model.status === 'error' && model.days.length === 0"
        class="timeline-state-card"
        role="alert"
        data-testid="pgc-timeline-error"
      >
        <p>{{ model.errorMessage || '新番时间表加载失败，请重试' }}</p>
        <UiButton class="timeline-retry-btn" @click="emit('retry')">重试</UiButton>
      </div>

      <div
        v-else-if="model.episodes.length === 0"
        class="timeline-state-card"
        data-testid="pgc-timeline-empty"
      >
        <Calendar class="timeline-empty-icon" aria-hidden="true" />
        <p>当天暂无排期更新</p>
      </div>

      <div
        v-else
        class="timeline-grid"
        data-testid="pgc-timeline-list"
      >
        <button
          v-for="ep in model.episodes"
          :key="`${ep.seasonId}-${ep.epId}-${ep.pubTs}`"
          type="button"
          class="timeline-card"
          :class="{ 'is-upcoming': !ep.published || ep.delayed }"
          data-testid="pgc-timeline-card"
          :data-season-id="ep.seasonId"
          :data-ep-id="ep.epId"
          @click="emit('openEpisode', ep)"
        >
          <MediaCover
            class="timeline-card-cover"
            :media-key="ep.published && !ep.delayed && ep.epId > 0 ? `ep${ep.epId}` : `ss${ep.seasonId}`"
            :src="ep.coverUrl"
            lazy
          />
          <div class="timeline-card-body">
            <p class="timeline-card-status">
              <span
                class="timeline-card-time"
                :class="{ 'is-published': ep.published && !ep.delayed }"
              >
                {{ ep.pubTime }}
              </span>
              <span class="timeline-card-dot" aria-hidden="true">·</span>
              <span
                class="timeline-card-state"
                :class="{ 'is-published': ep.published && !ep.delayed }"
              >
                {{ ep.statusLabel }}
              </span>
            </p>
            <h3 class="timeline-card-title">{{ ep.title }}</h3>
            <p v-if="ep.follows" class="timeline-card-follows">{{ ep.follows }}</p>
          </div>
        </button>
      </div>
    </div>
  </div>
</template>

<style scoped>
.pgc-timeline-view {
  position: relative;
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  align-content: start;
  min-width: 0;
}

.pull-indicator {
  position: absolute;
  top: 0;
  left: 0;
  right: 0;
  height: 2.5rem;
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 0.5rem;
  pointer-events: none;
  opacity: 0;
  transition: opacity var(--motion-duration) var(--motion-easing);
}

.pull-indicator.is-visible {
  opacity: 1;
}

.pull-track {
  width: 3rem;
  height: 2px;
  border-radius: var(--radius-pill, 999px);
  background: var(--border-subtle);
  overflow: hidden;
}

.pull-fill {
  display: block;
  width: 100%;
  height: 100%;
  background: var(--ink);
  transform-origin: left center;
}

.pull-spinner {
  width: 0.9rem;
  height: 0.9rem;
}

.pull-label {
  font-size: var(--text-micro, 0.75rem);
  color: var(--muted);
}

.timeline-content {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 0.9rem;
  align-content: start;
  min-width: 0;
}

.timeline-subbar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 0.75rem;
  border-bottom: 1px solid var(--border-subtle);
  min-width: 0;
}

.timeline-type-tabs {
  display: inline-flex;
  align-items: center;
  gap: 0.25rem;
  min-width: 0;
}

.timeline-type-tab {
  position: relative;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-height: 2.25rem;
  padding: 0 0.65rem;
  border: 0;
  background: transparent;
  color: var(--muted);
  font: inherit;
  font-size: var(--text-body, 0.875rem);
  font-weight: 500;
  white-space: nowrap;
  cursor: pointer;
  transition: color var(--motion-duration) var(--motion-easing);
}

.timeline-type-tab:hover {
  color: var(--ink);
}

.timeline-type-tab.is-active {
  color: var(--ink);
  font-weight: 600;
}

.timeline-type-tab.is-active::after {
  content: '';
  position: absolute;
  left: 0.65rem;
  right: 0.65rem;
  bottom: 0;
  height: 2px;
  border-radius: var(--radius-pill, 999px);
  background: var(--ink);
}

.timeline-type-tab:focus-visible {
  outline: 2px solid var(--focus);
  outline-offset: -2px;
  border-radius: var(--radius-xs, 6px);
}

.timeline-day-count {
  font-size: 0.78rem;
  color: var(--muted);
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
  flex-shrink: 0;
}

.timeline-inline-error {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 0.75rem;
  padding: 0.55rem 0.85rem;
  border-radius: var(--radius-md, 12px);
  background: var(--danger-soft);
  color: var(--danger);
  font-size: var(--text-meta, 0.8125rem);
}

.timeline-retry-inline {
  min-height: 2rem;
  padding: 0 0.65rem;
  color: var(--danger);
  flex-shrink: 0;
}

.timeline-days-wrap {
  position: relative;
  min-width: 0;
  overflow: hidden;
}

.timeline-days-rail {
  display: flex;
  align-items: center;
  gap: 0.45rem;
  overflow-x: auto;
  overscroll-behavior-x: contain;
  scrollbar-width: none;
  padding: 0.1rem 1.5rem 0.1rem 0;
  -webkit-mask-image: linear-gradient(to right, #000 0%, #000 calc(100% - 1.5rem), transparent 100%);
  mask-image: linear-gradient(to right, #000 0%, #000 calc(100% - 1.5rem), transparent 100%);
}

.timeline-days-rail::-webkit-scrollbar {
  display: none;
}

.timeline-day-btn {
  position: relative;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 0.12rem;
  flex: 0 0 auto;
  min-width: 3.85rem;
  min-height: 3.125rem;
  padding: 0.35rem 0.65rem;
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-md, 12px);
  background: var(--surface-1);
  color: var(--ink-secondary);
  font: inherit;
  white-space: nowrap;
  cursor: pointer;
  transition:
    background var(--motion-duration) var(--motion-easing),
    border-color var(--motion-duration) var(--motion-easing),
    color var(--motion-duration) var(--motion-easing);
}

.timeline-day-btn:hover:not(.is-active) {
  background: var(--surface-2);
  border-color: var(--border-strong);
  color: var(--ink);
}

.timeline-day-btn.is-today:not(.is-active) {
  border-color: var(--border-strong);
  color: var(--ink);
}

.timeline-day-btn.is-active {
  background: #181A1F;
  border-color: transparent;
  color: #FFFFFF;
}

:global(:root[data-appearance="dark"]) .timeline-day-btn.is-active {
  background: #EDEEF0;
  color: #111216;
}

@media (prefers-color-scheme: dark) {
  :global(:root[data-appearance="system"]) .timeline-day-btn.is-active {
    background: #EDEEF0;
    color: #111216;
  }
}

.timeline-day-btn:focus-visible {
  outline: 2px solid var(--focus);
  outline-offset: 2px;
}

.timeline-day-week {
  font-size: 0.78125rem;
  font-weight: 600;
  line-height: 1.25;
}

.timeline-day-date {
  font-size: 0.7rem;
  font-variant-numeric: tabular-nums;
  line-height: 1.2;
  opacity: 0.72;
}

.timeline-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 0.85rem;
  min-width: 0;
  contain: style;
}

.timeline-card,
.timeline-skeleton-card {
  display: grid;
  grid-template-columns: 4.5rem minmax(0, 1fr);
  gap: 0.85rem;
  padding: 0.8rem;
  border-radius: var(--radius-md, 12px);
  background: var(--surface-1);
  border: 1px solid var(--border-subtle);
  box-shadow: var(--shadow-sm);
  min-width: 0;
}

.timeline-card {
  width: 100%;
  font: inherit;
  color: inherit;
  text-align: left;
  cursor: pointer;
  transition:
    background var(--motion-duration) var(--motion-easing),
    border-color var(--motion-duration) var(--motion-easing),
    opacity var(--motion-duration) var(--motion-easing);
}

.timeline-card:hover {
  background: var(--surface-hover);
  border-color: var(--border-strong);
}

.timeline-card:active {
  opacity: 0.8;
}

.timeline-card:focus-visible {
  outline: 2px solid var(--focus);
  outline-offset: 2px;
}

.timeline-card-cover {
  width: 100%;
  aspect-ratio: 3 / 4;
  border-radius: 8px;
  overflow: hidden;
  background: var(--surface-2);
  box-shadow: inset 0 0 0 1px var(--border-inner);
}

.timeline-card-body {
  display: flex;
  flex-direction: column;
  gap: 0.3rem;
  min-width: 0;
}

.timeline-card-status {
  margin: 0;
  display: flex;
  align-items: center;
  gap: 0.3rem;
  min-width: 0;
  font-size: 0.78125rem;
  line-height: 1.35;
}

.timeline-card-time {
  font-weight: 600;
  font-variant-numeric: tabular-nums;
  color: var(--muted);
  white-space: nowrap;
  flex-shrink: 0;
}

.timeline-card-time.is-published {
  color: var(--ink);
}

.timeline-card-dot {
  color: var(--muted);
  flex-shrink: 0;
}

.timeline-card-state {
  color: var(--muted);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  min-width: 0;
}

.timeline-card-state.is-published {
  color: var(--ink-secondary);
}

.timeline-card-title {
  margin: 0;
  font-size: 0.92rem;
  font-weight: 600;
  line-height: 1.4;
  color: var(--ink);
  display: -webkit-box;
  -webkit-line-clamp: 2;
  -webkit-box-orient: vertical;
  overflow: hidden;
  overflow-wrap: anywhere;
}

.timeline-card-follows {
  margin: 0;
  margin-top: auto;
  padding-top: 0.2rem;
  font-size: 0.75rem;
  color: var(--muted);
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.timeline-skeleton-cover {
  width: 100%;
  aspect-ratio: 3 / 4;
}

.timeline-skeleton-body {
  display: flex;
  flex-direction: column;
  gap: 0.45rem;
  min-width: 0;
}

.timeline-skeleton-bottom {
  margin-top: auto;
}

.timeline-state-card {
  width: min(100%, 28rem);
  margin: 1.5rem auto;
  display: grid;
  justify-items: center;
  align-content: center;
  gap: 0.75rem;
  padding: 2.25rem 1.5rem;
  background: var(--surface-1);
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-lg, 16px);
  box-shadow: var(--shadow-sm);
  text-align: center;
}

.timeline-empty-icon {
  width: 1.85rem;
  height: 1.85rem;
  color: var(--muted);
}

.timeline-state-card p {
  margin: 0;
  font-size: var(--text-meta, 0.8125rem);
  color: var(--muted);
  line-height: 1.55;
}

.timeline-retry-btn {
  min-height: 2.25rem;
  padding: 0 1.1rem;
  border-radius: var(--radius-pill, 999px);
  background: var(--surface-2);
  border: 1px solid var(--border-subtle);
  color: var(--ink);
}

.timeline-retry-btn:hover {
  border-color: var(--border-strong);
}

@media (max-width: 680px) {
  .timeline-type-tab {
    min-height: 2.75rem;
  }

  .timeline-grid {
    grid-template-columns: minmax(0, 1fr);
    gap: 0.7rem;
  }
}

@media (max-width: 420px) {
  .timeline-card,
  .timeline-skeleton-card {
    grid-template-columns: 4rem minmax(0, 1fr);
    gap: 0.65rem;
    padding: 0.7rem;
  }

  .timeline-card-title {
    font-size: 0.875rem;
  }
}

@media (prefers-reduced-motion: reduce) {
  .pull-indicator {
    position: static;
    height: auto;
  }
  .pull-indicator.is-visible {
    padding-bottom: 0.5rem;
  }
}
</style>
