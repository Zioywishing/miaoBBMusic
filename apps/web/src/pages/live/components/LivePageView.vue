<script setup lang="ts">
import { ref } from 'vue'
import { RotateCcw, Tv } from '@lucide/vue'
import { EditorialTabs, UiButton, UiSkeleton, UiSpinner } from '@/components/ui'
import { useInfiniteScroll } from '@/composables/useInfiniteScroll'
import { usePullToRefresh } from '@/composables/usePullToRefresh'
import type { LiveHubTab, LivePageViewModel } from '@/pages/live/hooks/useLivePage'

const LIVE_TABS = [
  { value: 'followed', label: '关注主播' },
  { value: 'popular', label: '热门直播' },
]

const props = defineProps<{
  model: LivePageViewModel
  refreshHandler?: () => Promise<void> | void
  loadMoreHandler?: () => Promise<void> | void
}>()

const emit = defineEmits<{
  selectTab: [tab: LiveHubTab]
  selectArea: [areaId: number]
  refresh: []
  loadMore: []
  retry: []
  openRoom: [roomId: number]
  openAnchor: [uid: string]
  goLogin: []
}>()

const brokenCovers = ref<Record<number, boolean>>({})

function markCoverBroken(roomId: number) {
  brokenCovers.value = { ...brokenCovers.value, [roomId]: true }
}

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
        class="live-area-rail"
        role="tablist"
        aria-label="直播分区"
        data-testid="live-area-rail"
        data-no-pull-refresh="true"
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

.live-area-rail {
  display: flex;
  align-items: center;
  gap: 0.375rem;
  min-width: 0;
  max-width: 100%;
  height: 2.25rem;
  padding-right: 2rem;
  overflow-x: auto;
  overscroll-behavior-x: contain;
  scrollbar-width: none;
  white-space: nowrap;
  -webkit-mask-image: linear-gradient(to right, #000 0%, #000 calc(100% - 2rem), transparent 100%);
  mask-image: linear-gradient(to right, #000 0%, #000 calc(100% - 2rem), transparent 100%);
}

.live-area-rail::-webkit-scrollbar {
  display: none;
}

.live-area-pill {
  display: inline-flex;
  align-items: center;
  justify-content: center;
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

@media (max-width: 600px), (pointer: coarse) {
  .live-area-rail {
    height: 2.5rem;
  }

  .live-area-pill {
    height: 2.125rem;
    padding: 0 0.8rem;
    font-size: 0.8rem;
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
  contain: layout style;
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
  min-height: 0;
  padding: 0;
  border: 0;
  border-radius: var(--radius-md, 12px);
  background: transparent;
  cursor: pointer;
  transition: opacity var(--motion-duration) var(--motion-easing);
}

.live-cover-btn:active {
  opacity: 0.84;
}

.live-cover-btn:focus-visible,
.live-title-btn:focus-visible,
.anchor-link:focus-visible,
.retry-inline:focus-visible {
  outline: 2px solid var(--focus);
  outline-offset: 2px;
}

.live-cover {
  position: relative;
  display: block;
  width: 100%;
  aspect-ratio: 16 / 9;
  border-radius: var(--radius-md, 12px);
  overflow: hidden;
  background: var(--surface-2);
}

.live-cover::after {
  content: '';
  position: absolute;
  inset: 0;
  border-radius: inherit;
  box-shadow: inset 0 0 0 1px var(--border-inner);
  pointer-events: none;
  z-index: 1;
}

.live-cover img {
  display: block;
  width: 100%;
  height: 100%;
  object-fit: cover;
  transition: transform 240ms var(--motion-easing);
}

@media (hover: hover) and (pointer: fine) {
  .live-card:hover .live-cover img {
    transform: scale(1.025);
  }
}

.live-caption {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 0.25rem;
  min-width: 0;
}

.live-title-btn {
  display: block;
  width: 100%;
  min-height: 0;
  padding: 0;
  border: 0;
  border-radius: var(--radius-xs, 6px);
  background: transparent;
  text-align: left;
  color: var(--ink);
  cursor: pointer;
}

.live-title-btn:active {
  opacity: 0.78;
}

.live-title-btn strong {
  display: -webkit-box;
  -webkit-box-orient: vertical;
  -webkit-line-clamp: 2;
  overflow: hidden;
  font-size: var(--text-body, 0.875rem);
  font-weight: 500;
  line-height: 1.45;
  color: var(--ink);
}

.live-anchor-row {
  display: flex;
  align-items: center;
  min-width: 0;
  max-width: 100%;
  font-size: var(--text-meta, 0.8125rem);
  color: var(--muted);
  line-height: 1.4;
}

.live-meta-row {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.3125rem;
  font-size: var(--text-meta, 0.8125rem);
  color: var(--muted);
  font-variant-numeric: tabular-nums;
  line-height: 1.45;
}

.live-dot {
  width: 0.4375rem;
  height: 0.4375rem;
  border-radius: 50%;
  background: var(--live);
  box-shadow: 0 0 0 2px var(--live-soft);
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
    grid-template-columns: 1fr;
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
