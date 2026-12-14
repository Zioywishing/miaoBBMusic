<script setup lang="ts">
import { ref, watch } from 'vue'
import { Radio, RefreshCw } from '@lucide/vue'
import { UiButton, UiDrawer, UiSkeleton, UiSpinner } from '@/components/ui'
import { useInfiniteScroll } from '@/composables/useInfiniteScroll'
import type { LiveRoomSummary } from '@/types/live'

defineOptions({ name: 'LiveFollowedDrawer' })

const props = defineProps<{
  open: boolean
  currentRoomId: number
  status: 'idle' | 'loading' | 'ready' | 'error'
  refreshing: boolean
  loadingMore: boolean
  hasMore: boolean
  items: LiveRoomSummary[]
  errorMessage: string | null
}>()

const emit = defineEmits<{
  close: []
  refresh: []
  loadMore: []
  selectRoom: [roomId: number]
}>()

const bodyRef = ref<HTMLElement | null>(null)
const scrollerEl = ref<HTMLElement | undefined>(undefined)
const brokenThumbs = ref<Record<number, boolean>>({})

watch(
  bodyRef,
  (el) => {
    const modalBody = el?.closest('.modal-body')
    scrollerEl.value = modalBody instanceof HTMLElement ? modalBody : undefined
  },
  { flush: 'post' },
)

function markThumbBroken(roomId: number) {
  if (brokenThumbs.value[roomId]) return
  brokenThumbs.value = { ...brokenThumbs.value, [roomId]: true }
}

function streamerInitial(name: string): string {
  const trimmed = name.trim()
  return trimmed ? trimmed.slice(0, 1).toUpperCase() : 'L'
}

function formatOnline(value: number): string {
  if (!Number.isFinite(value) || value < 0) return '0'
  if (value >= 100_000_000) return `${(value / 100_000_000).toFixed(1)}亿`
  if (value >= 10_000) return `${(value / 10_000).toFixed(1)}万`
  return String(Math.floor(value))
}

function onRefresh() {
  brokenThumbs.value = {}
  infinite.resetAutoFills()
  emit('refresh')
}

function onSelectRoom(room: LiveRoomSummary) {
  if (room.roomId === props.currentRoomId) return
  emit('selectRoom', room.roomId)
}

const infinite = useInfiniteScroll({
  scrollerEl,
  rootMargin: '200px 0px',
  hasMore: () => props.open && props.hasMore && props.status === 'ready',
  loading: () => props.loadingMore || props.status === 'loading',
  refreshing: () => props.refreshing,
  onLoadMore: () => {
    emit('loadMore')
  },
})
</script>

<template>
  <UiDrawer
    v-if="open"
    title="在播关注"
    class="live-followed-drawer-dialog"
    @close="emit('close')"
  >
    <div ref="bodyRef" class="followed-drawer-body" data-testid="live-followed-drawer">
      <div class="followed-drawer-bar">
        <span class="followed-drawer-count">
          <template v-if="status === 'ready' && items.length > 0">
            {{ items.length }} 位正在直播
          </template>
          <template v-else-if="status === 'loading'">
            正在获取在播列表…
          </template>
          <template v-else>
            关注主播开播状态
          </template>
        </span>
        <button
          type="button"
          class="followed-refresh-btn"
          data-testid="live-followed-refresh"
          aria-label="刷新在播关注"
          :disabled="refreshing || status === 'loading'"
          @click="onRefresh"
        >
          <RefreshCw
            class="refresh-icon"
            :class="{ 'is-spinning': refreshing }"
            aria-hidden="true"
          />
        </button>
      </div>

      <div
        v-if="(status === 'loading' || status === 'idle') && items.length === 0"
        class="followed-skeleton-list"
        aria-busy="true"
        aria-label="正在加载在播关注"
      >
        <div v-for="slot in 5" :key="slot" class="followed-skeleton-row">
          <UiSkeleton class="followed-skeleton-thumb" width="100%" height="3.5rem" />
          <div class="followed-skeleton-lines">
            <UiSkeleton width="55%" height="0.85rem" />
            <UiSkeleton width="86%" height="0.75rem" />
          </div>
        </div>
      </div>

      <div
        v-else-if="status === 'error' && items.length === 0"
        class="followed-state-card"
        role="alert"
        data-testid="live-followed-error"
      >
        <p class="followed-state-title">{{ errorMessage || '无法加载在播关注，请重试' }}</p>
        <UiButton class="followed-retry-btn" @click="onRefresh">重试</UiButton>
      </div>

      <div
        v-else-if="items.length === 0"
        class="followed-state-card"
        data-testid="live-followed-empty"
      >
        <Radio class="followed-empty-icon" aria-hidden="true" />
        <p class="followed-state-title">暂无关注的 UP 主正在直播</p>
        <p class="followed-state-sub">关注的主播开播后会显示在这里</p>
      </div>

      <template v-else>
        <div v-if="errorMessage" class="followed-inline-error" role="alert">
          <span>{{ errorMessage }}</span>
          <button type="button" class="followed-inline-retry" @click="onRefresh">重试</button>
        </div>

        <ul class="followed-live-list">
          <li v-for="room in items" :key="room.roomId" class="followed-live-item">
            <button
              type="button"
              class="followed-live-row"
              :class="{ 'is-current': room.roomId === currentRoomId }"
              :disabled="room.roomId === currentRoomId"
              :aria-current="room.roomId === currentRoomId ? 'page' : undefined"
              data-testid="live-followed-row"
              :data-room-id="room.roomId"
              @click="onSelectRoom(room)"
            >
              <span class="followed-live-thumb" aria-hidden="true">
                <img
                  v-if="(room.coverUrl || room.avatarUrl) && !brokenThumbs[room.roomId]"
                  :src="room.coverUrl || room.avatarUrl"
                  alt=""
                  referrerpolicy="no-referrer"
                  loading="lazy"
                  decoding="async"
                  @error="markThumbBroken(room.roomId)"
                />
                <span v-else class="followed-thumb-fallback">{{ streamerInitial(room.uname) }}</span>
              </span>

              <span class="followed-live-meta">
                <span class="followed-live-head">
                  <span class="followed-live-uname">{{ room.uname }}</span>
                  <span v-if="room.roomId === currentRoomId" class="followed-current-badge">
                    当前播放
                  </span>
                </span>
                <span class="followed-live-title">{{ room.title || `直播间 ${room.roomId}` }}</span>
                <span class="followed-live-sub">
                  <span class="followed-live-dot" aria-hidden="true" />
                  <span class="followed-live-sub-text">
                    <template v-if="room.areaName">{{ room.areaName }} · </template>{{ formatOnline(room.online) }}人气
                  </span>
                </span>
              </span>
            </button>
          </li>
        </ul>

        <div
          v-if="hasMore || loadingMore"
          :ref="infinite.setSentinel"
          class="followed-more-footer"
        >
          <div v-if="loadingMore" class="followed-more-loading" role="status" aria-live="polite">
            <UiSpinner class="followed-more-spinner" />
            <span>正在加载更多…</span>
          </div>
          <button
            v-else
            type="button"
            class="followed-more-btn"
            @click="emit('loadMore')"
          >
            加载更多
          </button>
        </div>
      </template>
    </div>
  </UiDrawer>
</template>

<style scoped>
@media (min-width: 601px) {
  dialog.live-followed-drawer-dialog[open] {
    width: min(22.5rem, 90vw);
  }
}

.followed-drawer-body {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  align-content: start;
  gap: 0.65rem;
  min-width: 0;
}

.followed-drawer-bar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 0.5rem;
  padding-bottom: 0.45rem;
  border-bottom: 1px solid var(--border-subtle);
  min-width: 0;
}

.followed-drawer-count {
  font-size: var(--text-micro, 0.75rem);
  color: var(--muted);
  font-variant-numeric: tabular-nums;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.followed-refresh-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  flex-shrink: 0;
  min-width: 2.25rem;
  min-height: 2.25rem;
  padding: 0;
  border: 0;
  border-radius: var(--radius-pill, 999px);
  background: transparent;
  color: var(--muted);
  cursor: pointer;
  transition:
    background var(--motion-duration) var(--motion-easing),
    color var(--motion-duration) var(--motion-easing);
}

.followed-refresh-btn:hover:not(:disabled) {
  background: var(--surface-2);
  color: var(--ink);
}

.followed-refresh-btn:disabled {
  opacity: 0.5;
  cursor: default;
}

.followed-refresh-btn:focus-visible {
  outline: 2px solid var(--focus);
  outline-offset: 2px;
}

.refresh-icon {
  width: 1rem;
  height: 1rem;
}

.refresh-icon.is-spinning {
  animation: followed-refresh-spin 0.8s linear infinite;
}

@keyframes followed-refresh-spin {
  from {
    transform: rotate(0deg);
  }
  to {
    transform: rotate(360deg);
  }
}

.followed-skeleton-list,
.followed-live-list {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 0.35rem;
  min-width: 0;
  contain: style;
}

.followed-live-list {
  list-style: none;
  margin: 0;
  padding: 0;
}

.followed-live-item {
  min-width: 0;
}

.followed-skeleton-row {
  display: grid;
  grid-template-columns: 6.25rem minmax(0, 1fr);
  gap: 0.75rem;
  align-items: center;
  padding: 0.55rem 0.65rem;
  min-width: 0;
}

.followed-skeleton-thumb :deep(.ui-skeleton-line) {
  border-radius: 8px;
}

.followed-skeleton-lines {
  display: grid;
  gap: 0.45rem;
  min-width: 0;
}

.followed-live-row {
  display: grid;
  grid-template-columns: 6.25rem minmax(0, 1fr);
  gap: 0.75rem;
  align-items: center;
  width: 100%;
  min-height: 4rem;
  padding: 0.55rem 0.65rem;
  border: 1px solid transparent;
  border-radius: var(--radius-md, 12px);
  background: transparent;
  color: inherit;
  font: inherit;
  text-align: left;
  cursor: pointer;
  min-width: 0;
  transition:
    background var(--motion-duration) var(--motion-easing),
    border-color var(--motion-duration) var(--motion-easing),
    opacity var(--motion-duration) var(--motion-easing);
}

.followed-live-row:hover:not(:disabled) {
  background: var(--surface-hover);
}

.followed-live-row:active:not(:disabled) {
  opacity: 0.8;
}

.followed-live-row.is-current,
.followed-live-row.is-current:disabled {
  background: var(--surface-2);
  border-color: var(--border-subtle);
  opacity: 1;
  cursor: default;
}

.followed-live-row:focus-visible {
  outline: 2px solid var(--focus);
  outline-offset: -2px;
}

.followed-live-thumb {
  position: relative;
  display: grid;
  place-items: center;
  width: 100%;
  aspect-ratio: 16 / 9;
  border-radius: 8px;
  overflow: hidden;
  background: var(--surface-2);
  box-shadow: inset 0 0 0 1px var(--border-inner);
  flex-shrink: 0;
}

.followed-live-thumb img {
  display: block;
  width: 100%;
  height: 100%;
  object-fit: cover;
}

.followed-thumb-fallback {
  font-size: 0.9rem;
  font-weight: 600;
  color: var(--muted);
}

.followed-live-meta {
  display: flex;
  flex-direction: column;
  gap: 0.22rem;
  min-width: 0;
}

.followed-live-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 0.4rem;
  min-width: 0;
}

.followed-live-uname {
  font-size: 0.84rem;
  font-weight: 600;
  line-height: 1.3;
  color: var(--ink);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  min-width: 0;
}

.followed-current-badge {
  flex-shrink: 0;
  padding: 0.1rem 0.45rem;
  border-radius: var(--radius-pill, 999px);
  background: var(--surface-3);
  border: 1px solid var(--border-subtle);
  color: var(--muted);
  font-size: 0.68rem;
  font-weight: 500;
  line-height: 1.3;
  white-space: nowrap;
}

.followed-live-title {
  font-size: 0.78rem;
  line-height: 1.35;
  color: var(--ink-secondary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.followed-live-sub {
  display: inline-flex;
  align-items: center;
  gap: 0.35rem;
  min-width: 0;
  font-size: 0.72rem;
  line-height: 1.3;
  color: var(--muted);
  font-variant-numeric: tabular-nums;
}

.followed-live-dot {
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: var(--live);
  flex-shrink: 0;
}

.followed-live-sub-text {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  min-width: 0;
}

.followed-state-card {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  justify-items: center;
  align-content: center;
  gap: 0.55rem;
  padding: 2.5rem 1rem;
  text-align: center;
  min-width: 0;
}

.followed-empty-icon {
  width: 1.75rem;
  height: 1.75rem;
  color: var(--muted);
}

.followed-state-title {
  margin: 0;
  font-size: var(--text-body, 0.875rem);
  font-weight: 500;
  color: var(--ink-secondary);
  line-height: 1.5;
}

.followed-state-sub {
  margin: 0;
  font-size: var(--text-micro, 0.75rem);
  color: var(--muted);
  line-height: 1.45;
}

.followed-retry-btn {
  min-height: 2.25rem;
  padding: 0 1rem;
  border-radius: var(--radius-pill, 999px);
  background: var(--surface-2);
  border: 1px solid var(--border-subtle);
  color: var(--ink);
}

.followed-retry-btn:hover {
  border-color: var(--border-strong);
}

.followed-inline-error {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 0.5rem;
  padding: 0.5rem 0.7rem;
  border-radius: var(--radius-sm, 10px);
  background: var(--surface-2);
  border: 1px solid var(--border-subtle);
  font-size: var(--text-micro, 0.75rem);
  color: var(--muted);
}

.followed-inline-retry {
  flex-shrink: 0;
  min-height: 2rem;
  padding: 0 0.5rem;
  border: 0;
  border-radius: 6px;
  background: transparent;
  color: var(--ink);
  font: inherit;
  font-weight: 500;
  cursor: pointer;
}

.followed-inline-retry:hover {
  background: var(--surface-hover);
}

.followed-more-footer {
  display: flex;
  align-items: center;
  justify-content: center;
  min-height: 2rem;
  padding: 0.35rem 0;
}

.followed-more-loading {
  display: inline-flex;
  align-items: center;
  gap: 0.45rem;
  font-size: var(--text-micro, 0.75rem);
  color: var(--muted);
}

.followed-more-spinner {
  width: 0.875rem;
  height: 0.875rem;
}

.followed-more-btn {
  min-height: 2.25rem;
  padding: 0 0.9rem;
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-pill, 999px);
  background: transparent;
  color: var(--muted);
  font: inherit;
  font-size: var(--text-micro, 0.75rem);
  font-weight: 500;
  cursor: pointer;
  transition:
    background var(--motion-duration) var(--motion-easing),
    border-color var(--motion-duration) var(--motion-easing),
    color var(--motion-duration) var(--motion-easing);
}

.followed-more-btn:hover {
  background: var(--surface-2);
  border-color: var(--border-strong);
  color: var(--ink);
}

@media (max-width: 600px), (pointer: coarse) {
  .followed-refresh-btn {
    min-width: 2.75rem;
    min-height: 2.75rem;
  }

  .followed-retry-btn,
  .followed-more-btn,
  .followed-inline-retry {
    min-height: 2.75rem;
  }
}

@media (max-width: 360px) {
  .followed-live-row,
  .followed-skeleton-row {
    grid-template-columns: 5.5rem minmax(0, 1fr);
    gap: 0.6rem;
    padding: 0.5rem;
  }
}

@media (prefers-reduced-motion: reduce) {
  .refresh-icon.is-spinning {
    animation: none;
  }
}
</style>
