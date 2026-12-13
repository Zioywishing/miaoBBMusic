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
          borderless
          aria-label="直播广场分类"
          :model-value="model.activeTab"
          :items="LIVE_TABS"
          @change="onTabChange"
        />
      </div>

      <div v-if="model.requiresLogin" class="guest-gate" data-testid="live-login-gate">
        <Tv class="guest-icon" aria-hidden="true" />
        <p>登录后查看关注的开播主播</p>
        <UiButton class="primary" @click="emit('goLogin')">去登录</UiButton>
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
        <p>{{ model.activeTab === 'followed' ? '关注的主播当前均未开播' : '暂时没有推荐直播' }}</p>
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
              <div class="live-meta-row">
                <span class="live-dot" aria-hidden="true" />
                <button
                  v-if="room.uid"
                  type="button"
                  class="anchor-link"
                  @click.stop="emit('openAnchor', room.uid)"
                >
                  {{ room.uname }}
                </button>
                <span v-else>{{ room.uname }}</span>
                <span aria-hidden="true">·</span>
                <span>{{ room.onlineLabel }}</span>
                <template v-if="room.areaName">
                  <span aria-hidden="true">·</span>
                  <span>{{ room.areaName }}</span>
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
.live-page { position: relative; min-width: 0; }
.pull-indicator { position: absolute; top: -2.25rem; left: 0; right: 0; height: 2rem; display: flex; align-items: center; justify-content: center; gap: .5rem; pointer-events: none; opacity: 0; transition: opacity var(--motion-duration) var(--motion-easing); }
.pull-indicator.is-visible { opacity: 1; }
.pull-track { display: block; width: 3rem; height: 1.5px; background: var(--line); overflow: hidden; }
.pull-fill { display: block; width: 100%; height: 100%; background: var(--ink); transform-origin: center; }
.pull-spinner { width: .875rem; height: .875rem; border-width: 1.5px; color: var(--muted); }
.pull-label { font-size: .72rem; color: var(--muted); }
.pull-indicator.is-armed .pull-label { color: var(--ink); }

.live-content { display: grid; gap: 1.25rem; align-content: start; min-width: 0; }
.live-tabs-wrap { border-bottom: 1px solid var(--line); min-width: 0; }

.guest-gate { display: grid; justify-items: center; align-content: center; gap: .85rem; min-height: 45vh; text-align: center; padding: 2rem 1rem; color: var(--muted); font-size: .86rem; }
.guest-icon { width: 2rem; height: 2rem; color: var(--muted); }

.live-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(15.25rem, 1fr));
  gap: 2rem 1.25rem;
  contain: layout style;
}
.live-skeleton { display: grid; gap: .6rem; min-width: 0; align-content: start; }

.live-card { display: grid; gap: .55rem; align-content: start; min-width: 0; cursor: pointer; }
.live-cover-btn { display: block; width: 100%; min-height: 0; padding: 0; border: 0; background: transparent; cursor: pointer; }
.live-cover-btn:hover { background: transparent; }
.live-cover-btn:active { background: transparent; opacity: .82; }
.live-cover {
  display: block;
  width: 100%;
  aspect-ratio: 16 / 9;
  border-radius: var(--ui-radius, .25rem);
  overflow: hidden;
  background: var(--soft);
  border: 1px solid var(--line);
}
.live-cover img { display: block; width: 100%; height: 100%; object-fit: cover; }

.live-caption { display: grid; gap: .3rem; min-width: 0; }
.live-title-btn {
  display: block;
  width: 100%;
  min-height: 0;
  padding: 0;
  border: 0;
  background: transparent;
  text-align: left;
  color: var(--ink);
  cursor: pointer;
}
.live-title-btn:hover { background: transparent; text-decoration: underline; }
.live-title-btn:active { background: transparent; opacity: .78; }
.live-title-btn strong {
  display: -webkit-box;
  -webkit-box-orient: vertical;
  -webkit-line-clamp: 2;
  overflow: hidden;
  font-size: .88rem;
  font-weight: 550;
  line-height: 1.42;
}

.live-meta-row {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: .3rem;
  font-size: .75rem;
  color: var(--muted);
  font-variant-numeric: tabular-nums;
  line-height: 1.4;
}
.live-dot {
  width: 5px;
  height: 5px;
  border-radius: 50%;
  background: var(--ink);
  flex-shrink: 0;
}
.anchor-link {
  display: inline;
  min-height: 0;
  padding: 0;
  border: 0;
  background: transparent;
  color: var(--muted);
  font-size: inherit;
  cursor: pointer;
}
.anchor-link:hover { background: transparent; color: var(--ink); text-decoration: underline; }

.live-error {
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
  .live-grid { grid-template-columns: 1fr; gap: 1.25rem; }
  .live-card { grid-template-columns: 7.5rem minmax(0, 1fr); gap: .75rem; align-items: start; }
  .live-skeleton { grid-template-columns: 7.5rem minmax(0, 1fr); gap: .75rem; align-items: start; }
}

@media (prefers-reduced-motion: reduce) {
  .pull-indicator { position: static; height: auto; }
  .pull-indicator.is-visible { padding-bottom: .5rem; }
}
</style>
