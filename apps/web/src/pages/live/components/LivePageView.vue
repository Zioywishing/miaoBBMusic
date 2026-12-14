<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { RotateCcw, Tv } from '@lucide/vue'
import { EditorialTabs, UiButton, UiSkeleton, UiSpinner } from '@/components/ui'
import { useInfiniteScroll } from '@/composables/useInfiniteScroll'
import { usePullToRefresh } from '@/composables/usePullToRefresh'
import type { LiveHubTab, LivePageViewModel } from '@/pages/live/hooks/useLivePage'

const LIVE_TABS = [
  { value: 'followed', label: '关注主播' },
  { value: 'popular', label: '热门直播' },
]

const RAIL_FADE_GUARD_PX = 24

const props = defineProps<{
  model: LivePageViewModel
  refreshHandler?: () => Promise<void> | void
  loadMoreHandler?: () => Promise<void> | void
}>()

const emit = defineEmits<{
  selectTab: [tab: LiveHubTab]
  selectArea: [areaId: number]
  selectSubArea: [subAreaId: number]
  refresh: []
  loadMore: []
  retry: []
  openRoom: [roomId: number]
  openAnchor: [uid: string]
  goLogin: []
}>()

const brokenCovers = ref<Record<number, boolean>>({})
const areaRailRef = ref<HTMLElement | null>(null)
const subAreaRailRef = ref<HTMLElement | null>(null)
const areaOverflowLeft = ref(false)
const areaOverflowRight = ref(false)
const subAreaOverflowLeft = ref(false)
const subAreaOverflowRight = ref(false)
let railResizeObserver: ResizeObserver | null = null

const activeSubAreaId = computed(() => props.model.activeSubAreaId ?? 0)
const activeSubAreas = computed(() => props.model.activeSubAreas ?? [])
const showSubAreaStrip = computed(
  () => props.model.activeTab === 'popular' && props.model.activeAreaId > 0 && activeSubAreas.value.length > 0,
)
const subAreaOptions = computed(() =>
  showSubAreaStrip.value
    ? [
        { id: 0, parentId: props.model.activeAreaId, name: '全部', hot: false },
        ...activeSubAreas.value,
      ]
    : [],
)

function markCoverBroken(roomId: number) {
  brokenCovers.value = { ...brokenCovers.value, [roomId]: true }
}

function scrollRailPillIntoView(rail: HTMLElement | null, isDefault: boolean) {
  if (!rail) return
  if (isDefault) {
    if (rail.scrollLeft > 0) {
      rail.scrollLeft = 0
    }
    return
  }
  const activePill = rail.querySelector<HTMLElement>('.is-active')
  if (!activePill) return
  const maxScroll = Math.max(0, rail.scrollWidth - rail.clientWidth)
  if (maxScroll <= 0) return

  const railRect = rail.getBoundingClientRect()
  const pillRect = activePill.getBoundingClientRect()
  const hasLayoutRects = pillRect.width > 0 && railRect.width > 0
  const pillLeft = hasLayoutRects
    ? pillRect.left - railRect.left + rail.scrollLeft
    : activePill.offsetLeft
  const pillWidth = hasLayoutRects ? pillRect.width : activePill.offsetWidth
  if (pillWidth <= 0) return
  const pillRight = pillLeft + pillWidth

  // Center active pill horizontally and guarantee >= 24px clearance from right fade mask
  // using direct rail.scrollLeft mutation (zero vertical viewport jump).
  const centeredLeft = pillLeft - (rail.clientWidth - pillWidth) / 2
  const minLeftForRightFade = pillRight + RAIL_FADE_GUARD_PX - rail.clientWidth
  const desiredLeft = Math.min(pillLeft, Math.max(centeredLeft, minLeftForRightFade))
  rail.scrollLeft = Math.round(Math.max(0, Math.min(maxScroll, desiredLeft)))
}

function updateRailOverflow(
  rail: HTMLElement | null,
  leftState: { value: boolean },
  rightState: { value: boolean },
) {
  if (!rail) {
    leftState.value = false
    rightState.value = false
    return
  }
  const maxScroll = rail.scrollWidth - rail.clientWidth
  if (maxScroll <= 1) {
    leftState.value = false
    rightState.value = false
    return
  }
  leftState.value = rail.scrollLeft > 1
  rightState.value = rail.scrollLeft < maxScroll - 1
}

function updateAreaRailOverflow() {
  updateRailOverflow(areaRailRef.value, areaOverflowLeft, areaOverflowRight)
}

function updateSubAreaRailOverflow() {
  updateRailOverflow(subAreaRailRef.value, subAreaOverflowLeft, subAreaOverflowRight)
}

function updateAllRailsOverflow() {
  updateAreaRailOverflow()
  updateSubAreaRailOverflow()
}

function observeRails() {
  railResizeObserver?.disconnect()
  if (typeof ResizeObserver === 'undefined') return
  if (!railResizeObserver) {
    railResizeObserver = new ResizeObserver(() => {
      updateAllRailsOverflow()
    })
  }
  if (areaRailRef.value) railResizeObserver.observe(areaRailRef.value)
  if (subAreaRailRef.value) railResizeObserver.observe(subAreaRailRef.value)
}

function syncAreaRailsScroll() {
  if (props.model.activeTab !== 'popular') {
    areaOverflowLeft.value = false
    areaOverflowRight.value = false
    subAreaOverflowLeft.value = false
    subAreaOverflowRight.value = false
    return
  }
  void nextTick(() => {
    scrollRailPillIntoView(areaRailRef.value, props.model.activeAreaId === 0)
    if (showSubAreaStrip.value) {
      scrollRailPillIntoView(subAreaRailRef.value, activeSubAreaId.value === 0)
    }
    observeRails()
    updateAllRailsOverflow()
  })
}

onMounted(() => {
  syncAreaRailsScroll()
  if (typeof window !== 'undefined') {
    window.addEventListener('resize', updateAllRailsOverflow)
  }
})

onBeforeUnmount(() => {
  railResizeObserver?.disconnect()
  railResizeObserver = null
  if (typeof window !== 'undefined') {
    window.removeEventListener('resize', updateAllRailsOverflow)
  }
})

watch(
  [
    () => props.model.activeTab,
    () => props.model.areas.length,
    () => props.model.activeAreaId,
    () => activeSubAreaId.value,
    () => activeSubAreas.value.length,
  ] as const,
  ([tab]) => {
    if (tab === 'popular') {
      syncAreaRailsScroll()
    } else {
      areaOverflowLeft.value = false
      areaOverflowRight.value = false
      subAreaOverflowLeft.value = false
      subAreaOverflowRight.value = false
    }
  },
)

const pull = usePullToRefresh({
  minRefreshMs: 220,
  enabled: () => !props.model.requiresLogin && !(props.model.status === 'loading' && props.model.rooms.length === 0),
  async onRefresh() {
    if (props.refreshHandler) {
      await props.refreshHandler()
    } else {
      emit('refresh')
    }
  },
})

const infinite = useInfiniteScroll({
  hasMore: () => !props.model.requiresLogin && props.model.hasMore && !props.model.loadMoreError,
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

function onTabChange(value: string | number) {
  const next = String(value)
  if (next === 'followed' || next === 'popular') {
    infinite.resetAutoFills()
    emit('selectTab', next)
  }
}

function onAreaSelect(areaId: number) {
  if (areaId === props.model.activeAreaId) return
  infinite.resetAutoFills()
  emit('selectArea', areaId)
}

function onSubAreaSelect(subAreaId: number) {
  if (subAreaId === activeSubAreaId.value) return
  infinite.resetAutoFills()
  emit('selectSubArea', subAreaId)
}
</script>

<template>
  <section class="live-page" aria-label="直播广场">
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

    <div class="live-content" :style="pull.contentStyle.value">
      <div class="live-tabs-wrap">
        <EditorialTabs
          variant="pill"
          aria-label="直播广场分类"
          :model-value="model.activeTab"
          :items="LIVE_TABS"
          @change="onTabChange"
        />
      </div>

      <div
        v-if="model.activeTab === 'popular' && model.areas.length > 0"
        class="live-area-cluster"
      >
        <div
          ref="areaRailRef"
          class="live-area-rail"
          :class="{
            'is-overflow-left': areaOverflowLeft,
            'is-overflow-right': areaOverflowRight,
          }"
          role="tablist"
          aria-label="直播分区"
          data-scroll-surface="x"
          data-testid="live-area-rail"
          data-no-pull-refresh="true"
          @scroll.passive="updateAreaRailOverflow"
        >
          <button
            v-for="area in model.areas"
            :key="area.id"
            type="button"
            role="tab"
            class="live-area-pill"
            :class="{ 'is-active': model.activeAreaId === area.id }"
            :aria-selected="model.activeAreaId === area.id"
            :data-area-id="area.id"
            data-testid="live-area-pill"
            @click="onAreaSelect(area.id)"
          >
            {{ area.name }}
          </button>
        </div>

        <div
          v-if="showSubAreaStrip"
          ref="subAreaRailRef"
          class="live-sub-area-strip"
          :class="{
            'is-overflow-left': subAreaOverflowLeft,
            'is-overflow-right': subAreaOverflowRight,
          }"
          role="tablist"
          aria-label="细分直播分区"
          data-scroll-surface="x"
          data-testid="live-sub-area-strip"
          data-no-pull-refresh="true"
          @scroll.passive="updateSubAreaRailOverflow"
        >
          <button
            v-for="sub in subAreaOptions"
            :key="sub.id"
            type="button"
            role="tab"
            class="live-sub-area-pill"
            :class="{ 'is-active': activeSubAreaId === sub.id }"
            :aria-selected="activeSubAreaId === sub.id"
            :data-sub-area-id="sub.id"
            data-testid="live-sub-area-pill"
            @click="onSubAreaSelect(sub.id)"
          >
            {{ sub.name }}
          </button>
        </div>
      </div>

      <div v-if="model.requiresLogin" class="guest-gate" data-testid="live-login-gate">
        <div class="guest-card">
          <Tv class="guest-icon" aria-hidden="true" />
          <p class="guest-copy">登录后查看关注的开播主播</p>
          <UiButton class="primary" @click="emit('goLogin')">去登录</UiButton>
        </div>
      </div>

      <div
        v-else-if="(model.status === 'loading' || model.status === 'idle') && model.rooms.length === 0"
        class="live-grid"
        aria-busy="true"
        aria-label="正在加载直播列表"
      >
        <article v-for="i in 8" :key="i" class="live-skeleton">
          <UiSkeleton cover />
          <UiSkeleton :lines="2" />
        </article>
      </div>

      <div v-else-if="model.status === 'error' && model.rooms.length === 0" class="live-error" role="alert">
        <p>{{ model.errorMessage || '直播列表加载失败，请重试' }}</p>
        <UiButton @click="emit('retry')">
          <RotateCcw aria-hidden="true" />
          <span>重试</span>
        </UiButton>
      </div>

      <div v-else-if="model.status === 'empty' && model.rooms.length === 0" class="empty-state">
        <p>{{ model.activeTab === 'followed' ? '关注的主播当前均未开播' : model.activeAreaId > 0 ? '当前分区暂时没有直播' : '暂时没有推荐直播' }}</p>
      </div>

      <template v-else>
        <div class="live-grid" data-testid="live-room-grid" aria-label="直播间列表">
          <article
            v-for="room in model.rooms"
            :key="room.roomId"
            class="live-card"
            data-testid="live-room-card"
            @click="emit('openRoom', room.roomId)"
          >
            <button
              type="button"
              class="live-cover-btn"
              tabindex="-1"
              :aria-label="room.title"
              @click.stop="emit('openRoom', room.roomId)"
            >
              <span class="live-cover">
                <img
                  v-if="room.coverUrl && !brokenCovers[room.roomId]"
                  :src="room.coverUrl"
                  alt=""
                  loading="lazy"
                  @error="markCoverBroken(room.roomId)"
                />
              </span>
            </button>

            <div class="live-caption">
              <button
                type="button"
                class="live-title-btn"
                @click.stop="emit('openRoom', room.roomId)"
              >
                <strong>{{ room.title }}</strong>
              </button>
              <div class="live-anchor-row">
                <button
                  v-if="room.uid"
                  type="button"
                  class="anchor-link"
                  @click.stop="emit('openAnchor', room.uid)"
                >
                  {{ room.uname }}
                </button>
                <span v-else class="anchor-name">{{ room.uname }}</span>
              </div>
              <div class="live-meta-row">
                <span class="live-dot" aria-hidden="true" />
                <span class="live-online">{{ room.onlineLabel }}</span>
                <template v-if="room.areaName">
                  <span class="meta-sep" aria-hidden="true">·</span>
                  <span class="live-area">{{ room.areaName }}</span>
                </template>
              </div>
            </div>
          </article>
        </div>

        <div :ref="infinite.setSentinel" class="infinite-sentinel" aria-hidden="true" />

        <div v-if="model.loadingMore" class="stream-loading" role="status" aria-label="正在加载更多直播">
          <UiSpinner class="stream-spinner" />
        </div>
        <div v-else-if="model.loadMoreError" class="stream-error" role="alert">
          <span>{{ model.loadMoreError }}</span>
          <button type="button" class="retry-inline" @click="emit('loadMore')">点击重试</button>
        </div>
        <p v-else-if="!model.hasMore" class="stream-end">已浏览全部直播</p>
      </template>
    </div>
  </section>
</template>

<style scoped>
.live-page {
  position: relative;
  min-width: 0;
  max-width: 100%;
}

.pull-indicator {
  position: absolute;
  top: -2.25rem;
  left: 0;
  right: 0;
  height: 2rem;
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
  display: block;
  width: 3rem;
  height: 2px;
  border-radius: var(--radius-pill, 999px);
  background: var(--border-strong);
  overflow: hidden;
}

.pull-fill {
  display: block;
  width: 100%;
  height: 100%;
  background: var(--ink);
  transform-origin: center;
}

.pull-spinner {
  width: 0.875rem;
  height: 0.875rem;
  border-width: 1.5px;
  color: var(--muted);
}

.pull-label {
  font-size: var(--text-micro, 0.75rem);
  color: var(--muted);
}

.pull-indicator.is-armed .pull-label {
  color: var(--ink);
}

.live-content {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 1rem;
  align-content: start;
  min-width: 0;
}

.live-area-cluster {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 0.45rem;
  min-width: 0;
}

.live-area-rail {
  display: flex;
  align-items: center;
  gap: 0.375rem;
  min-width: 0;
  max-width: 100%;
  height: auto;
  min-height: 2.25rem;
  padding-block: 0.15rem;
  padding-right: 0.25rem;
  overflow-x: auto;
  overflow-y: clip;
  overscroll-behavior-x: contain;
  scrollbar-width: none;
  white-space: nowrap;
}

.live-area-rail::-webkit-scrollbar {
  display: none;
}

.live-area-rail.is-overflow-right {
  -webkit-mask-image: linear-gradient(to right, #000 0%, #000 calc(100% - 1.75rem), transparent 100%);
  mask-image: linear-gradient(to right, #000 0%, #000 calc(100% - 1.75rem), transparent 100%);
}

.live-area-rail.is-overflow-left {
  -webkit-mask-image: linear-gradient(to right, transparent 0%, #000 1.5rem, #000 100%);
  mask-image: linear-gradient(to right, transparent 0%, #000 1.5rem, #000 100%);
}

.live-area-rail.is-overflow-left.is-overflow-right {
  -webkit-mask-image: linear-gradient(to right, transparent 0%, #000 1.5rem, #000 calc(100% - 1.75rem), transparent 100%);
  mask-image: linear-gradient(to right, transparent 0%, #000 1.5rem, #000 calc(100% - 1.75rem), transparent 100%);
}

.live-area-pill {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-height: 2rem;
  height: 2rem;
  padding: 0 0.875rem;
  border-radius: var(--radius-pill, 999px);
  border: 1px solid var(--border-subtle);
  background: var(--surface-2);
  color: var(--ink-secondary);
  font: inherit;
  font-size: var(--text-meta, 0.8125rem);
  font-weight: 500;
  line-height: 1;
  white-space: nowrap;
  flex-shrink: 0;
  cursor: pointer;
  transition:
    background var(--motion-duration) var(--motion-easing),
    color var(--motion-duration) var(--motion-easing),
    border-color var(--motion-duration) var(--motion-easing);
}

.live-area-pill:hover:not(.is-active) {
  background: var(--surface-hover);
  border-color: var(--border-strong);
  color: var(--ink);
}

.live-area-pill.is-active {
  background: var(--cta-bg);
  color: var(--cta-ink);
  border-color: transparent;
  font-weight: 600;
}

.live-area-pill:focus-visible {
  outline: 2px solid var(--focus);
  outline-offset: 2px;
}

.live-sub-area-strip {
  display: flex;
  align-items: center;
  gap: 0.25rem;
  min-width: 0;
  max-width: 100%;
  height: auto;
  min-height: 2rem;
  padding-block: 0.15rem;
  padding-right: 0.25rem;
  overflow-x: auto;
  overflow-y: clip;
  overscroll-behavior-x: contain;
  scrollbar-width: none;
  white-space: nowrap;
}

.live-sub-area-strip::-webkit-scrollbar {
  display: none;
}

.live-sub-area-strip.is-overflow-right {
  -webkit-mask-image: linear-gradient(to right, #000 0%, #000 calc(100% - 1.5rem), transparent 100%);
  mask-image: linear-gradient(to right, #000 0%, #000 calc(100% - 1.5rem), transparent 100%);
}

.live-sub-area-strip.is-overflow-left {
  -webkit-mask-image: linear-gradient(to right, transparent 0%, #000 1.25rem, #000 100%);
  mask-image: linear-gradient(to right, transparent 0%, #000 1.25rem, #000 100%);
}

.live-sub-area-strip.is-overflow-left.is-overflow-right {
  -webkit-mask-image: linear-gradient(to right, transparent 0%, #000 1.25rem, #000 calc(100% - 1.5rem), transparent 100%);
  mask-image: linear-gradient(to right, transparent 0%, #000 1.25rem, #000 calc(100% - 1.5rem), transparent 100%);
}

.live-sub-area-pill {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  height: auto;
  min-height: 1.875rem;
  padding: 0 0.7rem;
  border-radius: var(--radius-pill, 999px);
  border: 1px solid transparent;
  background: transparent;
  color: var(--muted);
  font: inherit;
  font-size: 0.78rem;
  font-weight: 500;
  line-height: 1;
  white-space: nowrap;
  flex-shrink: 0;
  cursor: pointer;
  transition:
    background var(--motion-duration) var(--motion-easing),
    color var(--motion-duration) var(--motion-easing),
    border-color var(--motion-duration) var(--motion-easing),
    opacity var(--motion-duration) var(--motion-easing);
}

.live-sub-area-pill:hover:not(.is-active) {
  background: var(--surface-hover);
  color: var(--ink);
}

.live-sub-area-pill:active:not(.is-active) {
  opacity: 0.8;
}

.live-sub-area-pill.is-active {
  background: var(--surface-2, #ECEEF2);
  border-color: var(--border-subtle);
  color: var(--ink);
  font-weight: 600;
}

:root[data-appearance="dark"] .live-sub-area-pill.is-active {
  background: var(--surface-3, #272932);
  border-color: var(--border-subtle);
  color: var(--ink);
}

@media (prefers-color-scheme: dark) {
  :root[data-appearance="system"] .live-sub-area-pill.is-active {
    background: var(--surface-3, #272932);
    border-color: var(--border-subtle);
    color: var(--ink);
  }
}

.live-sub-area-pill:focus-visible {
  outline: 2px solid var(--focus);
  outline-offset: 2px;
}

@media (max-width: 600px), (pointer: coarse) {
  .live-area-rail {
    height: auto;
    min-height: 2.75rem;
  }

  .live-area-pill {
    height: auto;
    min-height: 2.5rem;
    padding: 0 0.875rem;
    font-size: 0.8125rem;
  }

  .live-sub-area-strip {
    height: auto;
    min-height: 2.5rem;
  }

  .live-sub-area-pill {
    height: auto;
    min-height: 2.25rem;
    padding: 0 0.75rem;
    font-size: 0.78rem;
  }
}

.live-tabs-wrap {
  display: flex;
  align-items: center;
  min-width: 0;
}

.guest-gate {
  display: grid;
  place-items: center;
  min-height: 46vh;
  padding: 1.5rem 0;
}

.guest-card {
  display: grid;
  justify-items: center;
  gap: 1rem;
  width: min(100%, 24rem);
  padding: 2rem 1.5rem;
  border-radius: var(--radius-lg, 16px);
  border: 1px solid var(--border-subtle);
  background: var(--surface-1);
  box-shadow: var(--shadow-sm);
  text-align: center;
}

.guest-icon {
  width: 2rem;
  height: 2rem;
  color: var(--muted);
}

.guest-copy {
  margin: 0;
  color: var(--ink-secondary);
  font-size: var(--text-body, 0.875rem);
  line-height: 1.5;
}

.live-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(15.5rem, 1fr));
  gap: 1.5rem 1.125rem;
  contain: style;
}

.live-skeleton {
  display: grid;
  gap: 0.625rem;
  min-width: 0;
  align-content: start;
}

.live-card {
  display: grid;
  gap: 0.625rem;
  align-content: start;
  min-width: 0;
  cursor: pointer;
}

.live-cover-btn {
  display: block;
  width: 100%;
  padding: 0;
  border: 0;
  border-radius: var(--radius-md, 12px);
  background: transparent;
  cursor: pointer;
}

.live-cover {
  display: block;
  width: 100%;
  aspect-ratio: 16 / 9;
  border-radius: var(--radius-md, 12px);
  background: var(--surface-2);
  box-shadow: inset 0 0 0 1px var(--border-inner);
  overflow: hidden;
}

.live-cover img {
  display: block;
  width: 100%;
  height: 100%;
  object-fit: cover;
  transition: transform var(--motion-duration) var(--motion-easing);
}

.live-card:hover .live-cover img {
  transform: scale(1.02);
}

.live-caption {
  display: grid;
  gap: 0.25rem;
  min-width: 0;
}

.live-title-btn {
  display: block;
  width: 100%;
  min-height: 0;
  padding: 0;
  border: 0;
  background: transparent;
  color: var(--ink);
  text-align: left;
  cursor: pointer;
}

.live-title-btn strong {
  display: -webkit-box;
  -webkit-line-clamp: 2;
  -webkit-box-orient: vertical;
  overflow: hidden;
  font-size: var(--text-body, 0.875rem);
  font-weight: 500;
  line-height: 1.4;
  color: var(--ink);
}

.live-anchor-row {
  display: flex;
  align-items: center;
  min-width: 0;
  font-size: var(--text-meta, 0.8125rem);
  line-height: 1.35;
  color: var(--muted);
}

.live-meta-row {
  display: flex;
  align-items: center;
  gap: 0.35rem;
  min-width: 0;
  max-width: 100%;
  font-size: var(--text-micro, 0.75rem);
  line-height: 1.35;
  color: var(--muted);
  font-variant-numeric: tabular-nums;
}

.live-dot {
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: var(--live);
  opacity: 1;
  flex-shrink: 0;
}

.meta-sep {
  flex-shrink: 0;
  color: var(--ink-tertiary);
}

.live-online {
  flex-shrink: 0;
  white-space: nowrap;
}

.live-area {
  min-width: 0;
  flex: 0 1 auto;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.anchor-link {
  display: inline-block;
  min-width: 0;
  max-width: 100%;
  min-height: 0;
  padding: 0;
  border: 0;
  border-radius: 4px;
  background: transparent;
  color: var(--muted);
  font: inherit;
  cursor: pointer;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  transition: color var(--motion-duration) var(--motion-easing);
}

.anchor-link:hover {
  color: var(--ink);
}

.anchor-name {
  min-width: 0;
  flex: 0 1 auto;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.live-error,
.empty-state {
  display: grid;
  justify-items: center;
  gap: 0.85rem;
  padding: 2.5rem 1.25rem;
  border-radius: var(--radius-lg, 16px);
  border: 1px solid var(--border-subtle);
  background: var(--surface-1);
  color: var(--muted);
  font-size: var(--text-body, 0.875rem);
  text-align: center;
}

.live-error p,
.empty-state p {
  margin: 0;
}

.infinite-sentinel {
  height: 1px;
  width: 100%;
  pointer-events: none;
}

.stream-loading {
  display: flex;
  align-items: center;
  justify-content: center;
  height: 2.25rem;
  padding: 0.5rem 0;
}

.stream-spinner {
  width: 0.95rem;
  height: 0.95rem;
  border-width: 1.5px;
  color: var(--muted);
  opacity: 0.78;
}

.stream-error {
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 0.45rem;
  min-height: 2.75rem;
  font-size: var(--text-meta, 0.8125rem);
  color: var(--muted);
}

.retry-inline {
  min-height: 2.25rem;
  padding: 0 0.75rem;
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-pill, 999px);
  background: var(--surface-2);
  color: var(--ink);
  font: inherit;
  font-size: var(--text-meta, 0.8125rem);
  font-weight: 500;
  cursor: pointer;
  transition: background var(--motion-duration) var(--motion-easing);
}

.retry-inline:hover {
  background: var(--surface-hover);
}

.retry-inline:active {
  opacity: 0.78;
}

.stream-end {
  margin: 0;
  text-align: center;
  padding: 1rem 0 0.5rem;
  font-size: var(--text-micro, 0.75rem);
  color: var(--muted);
}

@media (max-width: 600px) {
  .live-grid {
    grid-template-columns: minmax(0, 1fr);
    min-width: 0;
    gap: 0.875rem;
  }

  .live-card,
  .live-skeleton {
    grid-template-columns: 7.5rem minmax(0, 1fr);
    gap: 0.75rem;
    align-items: start;
  }

  .live-cover-btn,
  .live-cover {
    border-radius: 8px;
  }

  .live-anchor-row,
  .live-meta-row {
    font-size: var(--text-micro, 0.75rem);
  }

  .retry-inline {
    min-height: 2.75rem;
  }
}

@media (max-width: 420px) {
  .live-meta-row {
    flex-wrap: nowrap;
    min-width: 0;
    max-width: 100%;
    overflow: hidden;
  }
}

@media (max-width: 360px) {
  .live-card,
  .live-skeleton {
    grid-template-columns: 6.5rem minmax(0, 1fr);
    gap: 0.625rem;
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

  .live-cover img {
    transition: none;
  }

  .live-card:hover .live-cover img {
    transform: none;
  }

  .live-dot {
    animation: none;
  }
}
</style>
