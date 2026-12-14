<script setup lang="ts">
import { computed } from 'vue'
import { BookmarkX, Check, Clock, Film, MoreHorizontal } from '@lucide/vue'
import MediaCover from '@/components/media/MediaCover.vue'
import { UiButton, UiPopover, UiSkeleton, UiSpinner } from '@/components/ui'
import { useInfiniteScroll } from '@/composables/useInfiniteScroll'
import { usePullToRefresh } from '@/composables/usePullToRefresh'
import PgcTimelineView from '@/pages/favorites/components/PgcTimelineView.vue'
import type { PgcFollowViewModel } from '@/pages/favorites/hooks/usePgcFollowPage'
import type {
  PgcTimelineEpisodeView,
  PgcTimelineViewModel,
} from '@/pages/favorites/hooks/usePgcTimeline'
import type {
  PgcFollowStatus,
  PgcFollowStatusFilter,
  PgcFollowType,
  PgcTimelineType,
} from '@/types/pgcFollow'

const STATUS_FILTER_TABS: ReadonlyArray<{ value: PgcFollowStatusFilter; label: string }> = [
  { value: 0, label: '全部' },
  { value: 1, label: '想看' },
  { value: 2, label: '在看' },
  { value: 3, label: '看过' },
]

const STATUS_MENU_OPTIONS: ReadonlyArray<{ value: PgcFollowStatus; label: string }> = [
  { value: 1, label: '标记为想看' },
  { value: 2, label: '标记为在看' },
  { value: 3, label: '标记为看过' },
]

const props = withDefaults(
  defineProps<{
    model: PgcFollowViewModel
    refreshHandler: () => Promise<void> | void
    activeView?: 'follow' | 'timeline'
    timelineModel?: PgcTimelineViewModel | null
    timelineRefreshHandler?: () => Promise<void> | void
  }>(),
  {
    activeView: 'follow',
    timelineModel: null,
  },
)

const emit = defineEmits<{
  selectView: [view: 'follow' | 'timeline']
  selectType: [followType: PgcFollowType]
  selectStatus: [followStatus: PgcFollowStatusFilter]
  updateStatus: [seasonId: number, status: PgcFollowStatus]
  openSeason: [seasonId: number]
  unfollow: [seasonId: number]
  loadMore: []
  retry: []
  goDiscover: []
  goLogin: []
  selectTimelineType: [timelineType: PgcTimelineType]
  selectTimelineDate: [date: string]
  openTimelineEpisode: [episode: PgcTimelineEpisodeView]
  retryTimeline: []
}>()

const isTimelineView = computed(() => props.activeView === 'timeline')
const showFollowMeta = computed(() => !isTimelineView.value && props.model.loggedIn && !props.model.authExpired)

function onSelectFollowType(followType: PgcFollowType) {
  if (isTimelineView.value) {
    emit('selectView', 'follow')
  }
  emit('selectType', followType)
}

const pull = usePullToRefresh({
  onRefresh: () => props.refreshHandler(),
  enabled: () => !isTimelineView.value && props.model.loggedIn && !props.model.authExpired && props.model.status !== 'loading',
})

const infinite = useInfiniteScroll({
  hasMore: () => !isTimelineView.value && props.model.loggedIn && !props.model.authExpired && props.model.hasMore && !props.model.loadMoreError,
  loading: () => props.model.loadingMore || props.model.status === 'loading',
  refreshing: () => props.model.refreshing,
  onLoadMore: () => emit('loadMore'),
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

const unfollowLabel = computed(() => (props.model.followType === 2 ? '取消追剧' : '取消追番'))

const emptyHeading = computed(() => {
  const status = props.model.followStatus
  const noun = props.model.followType === 2 ? '影视' : '番剧'
  if (status === 1) return `暂无「想看」的${noun}`
  if (status === 2) return `暂无「在看」的${noun}`
  if (status === 3) return `暂无「看过」的${noun}`
  return props.model.followType === 2 ? '还没有追剧记录' : '还没有追番记录'
})

const emptyHint = computed(() =>
  props.model.followStatus === 0
    ? '可在搜索页「番剧 / 影视」或播放页一键加入'
    : '可在卡片更多菜单或播放页调整观影状态',
)

const activeErrorBanner = computed(() => {
  if (props.model.actionError) return props.model.actionError
  if (props.model.errorMessage && props.model.items.length > 0) return props.model.errorMessage
  return null
})
</script>

<template>
  <section class="pgc-follow-page" aria-label="追番追剧">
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

    <div class="pgc-follow-content" :style="isTimelineView ? undefined : pull.contentStyle.value">
      <header class="pgc-follow-toolbar" :class="{ 'is-compact': !showFollowMeta }" data-testid="pgc-follow-toolbar">
        <div class="follow-type-switch" role="tablist" aria-label="追番追剧与时间表切换">
          <button
            type="button"
            role="tab"
            class="follow-type-pill"
            :class="{ 'is-active': !isTimelineView && model.followType === 1 }"
            :aria-selected="!isTimelineView && model.followType === 1"
            data-testid="pgc-type-bangumi"
            @click="onSelectFollowType(1)"
          >
            追番
          </button>
          <button
            type="button"
            role="tab"
            class="follow-type-pill"
            :class="{ 'is-active': !isTimelineView && model.followType === 2 }"
            :aria-selected="!isTimelineView && model.followType === 2"
            data-testid="pgc-type-cinema"
            @click="onSelectFollowType(2)"
          >
            追剧
          </button>
          <button
            type="button"
            role="tab"
            class="follow-type-pill"
            :class="{ 'is-active': isTimelineView }"
            :aria-selected="isTimelineView"
            data-testid="pgc-type-timeline"
            @click="emit('selectView', 'timeline')"
          >
            时间表
          </button>
        </div>

        <div
          v-if="showFollowMeta"
          class="follow-status-tabs"
          role="tablist"
          aria-label="追番状态筛选"
          data-testid="pgc-status-filter-tabs"
        >
          <button
            v-for="tab in STATUS_FILTER_TABS"
            :key="tab.value"
            type="button"
            role="tab"
            class="follow-status-tab"
            :class="{ 'is-active': model.followStatus === tab.value }"
            :aria-selected="model.followStatus === tab.value"
            :data-testid="`pgc-status-tab-${tab.value}`"
            @click="emit('selectStatus', tab.value)"
          >
            {{ tab.label }}
          </button>
        </div>

        <span
          v-if="showFollowMeta && (model.status !== 'loading' || model.items.length > 0)"
          class="follow-total"
          data-testid="pgc-follow-total"
        >
          共 {{ model.total }} 部
        </span>
      </header>

      <PgcTimelineView
        v-if="isTimelineView && timelineModel"
        :model="timelineModel"
        :refresh-handler="timelineRefreshHandler"
        @select-type="emit('selectTimelineType', $event)"
        @select-date="emit('selectTimelineDate', $event)"
        @open-episode="emit('openTimelineEpisode', $event)"
        @retry="emit('retryTimeline')"
      />

      <div
        v-else-if="!model.loggedIn || model.authExpired"
        class="login-gate"
        data-testid="pgc-follow-login-gate"
      >
        <Film class="gate-icon" aria-hidden="true" />
        <h2>未登录 B 站账号</h2>
        <p>
          {{
            model.authExpired
              ? '登录状态已失效，请重新登录 B 站账号'
              : '登录后同步查看你的追番与追剧清单及续看进度，也可切至上方「时间表」免登录浏览本周新番排期'
          }}
        </p>
        <UiButton class="primary login-cta" @click="emit('goLogin')">去登录</UiButton>
      </div>

      <template v-else>

        <div
          v-if="activeErrorBanner"
          class="notice-banner is-error"
          data-testid="pgc-follow-error-banner"
          role="alert"
        >
          <span>{{ activeErrorBanner }}</span>
          <UiButton
            v-if="!model.actionError && model.errorMessage"
            class="text-button retry-inline"
            @click="emit('retry')"
          >
            重试
          </UiButton>
        </div>

        <p
          v-else-if="model.notice"
          class="notice-banner"
          data-testid="pgc-follow-notice"
          role="status"
          aria-live="polite"
        >
          {{ model.notice }}
        </p>

        <div
          v-if="model.status === 'loading' && !model.items.length"
          class="pgc-follow-grid"
          aria-busy="true"
          aria-label="正在加载追番追剧清单"
        >
          <article v-for="idx in 6" :key="idx" class="pgc-skeleton-card">
            <UiSkeleton class="pgc-skeleton-poster" radius="10px" />
            <div class="pgc-skeleton-body">
              <UiSkeleton width="78%" height="1rem" />
              <UiSkeleton width="52%" height="0.82rem" />
              <UiSkeleton width="62%" height="0.82rem" class="pgc-skeleton-bottom" />
            </div>
          </article>
        </div>

        <div
          v-else-if="model.status === 'error' && !model.items.length"
          class="empty-state"
          data-testid="pgc-follow-error"
          role="alert"
        >
          <Film class="gate-icon" aria-hidden="true" />
          <p>{{ model.errorMessage || '暂时无法加载清单，请稍后重试。' }}</p>
          <UiButton class="primary" @click="emit('retry')">重试</UiButton>
        </div>

        <div
          v-else-if="model.status === 'empty' || (model.status === 'ready' && !model.items.length)"
          class="empty-state"
          data-testid="pgc-follow-empty"
        >
          <Film class="gate-icon" aria-hidden="true" />
          <h2>{{ emptyHeading }}</h2>
          <p>{{ emptyHint }}</p>
          <UiButton
            v-if="model.followStatus === 0"
            class="discover-btn"
            data-testid="pgc-discover-btn"
            @click="emit('goDiscover')"
          >
            去搜索发现
          </UiButton>
          <UiButton
            v-else
            class="discover-btn"
            data-testid="pgc-reset-status-btn"
            @click="emit('selectStatus', 0)"
          >
            查看全部
          </UiButton>
        </div>

        <template v-else-if="model.items.length">
          <div class="pgc-follow-grid" data-testid="pgc-follow-grid">
            <article
              v-for="item in model.items"
              :key="item.seasonId"
              class="pgc-follow-card"
              :class="{ 'is-removing': item.removing }"
              data-testid="pgc-follow-card"
              :data-season-id="item.seasonId"
              @click="emit('openSeason', item.seasonId)"
            >
              <div class="pgc-cover-frame">
                <MediaCover
                  class="pgc-cover"
                  :media-key="`ss${item.seasonId}`"
                  :src="item.coverUrl"
                  :alt="item.title"
                  lazy
                />
              </div>

              <div class="pgc-follow-body">
                <div class="pgc-follow-head">
                  <button
                    type="button"
                    class="pgc-follow-title-btn"
                    @click.stop="emit('openSeason', item.seasonId)"
                  >
                    {{ item.title }}
                  </button>
                  <div class="pgc-follow-menu-wrap" @click.stop>
                    <UiPopover label="更多操作" align="right">
                      <template #trigger>
                        <MoreHorizontal class="more-icon" aria-hidden="true" />
                      </template>
                      <div class="pgc-card-menu" role="menu" aria-label="追番状态与操作">
                        <button
                          v-for="opt in STATUS_MENU_OPTIONS"
                          :key="opt.value"
                          type="button"
                          role="menuitemradio"
                          class="popover-status-item"
                          :class="{ 'is-selected': item.followStatus === opt.value }"
                          :aria-checked="item.followStatus === opt.value"
                          :disabled="item.updatingStatus || item.removing"
                          :data-testid="`pgc-card-status-${opt.value}`"
                          @click="emit('updateStatus', item.seasonId, opt.value)"
                        >
                          <Check
                            v-if="item.followStatus === opt.value"
                            class="menu-check-icon"
                            aria-hidden="true"
                          />
                          <span v-else class="menu-check-spacer" aria-hidden="true" />
                          <span>{{ opt.label }}</span>
                        </button>
                        <hr class="popover-divider" />
                        <button
                          type="button"
                          role="menuitem"
                          class="popover-danger-item"
                          :disabled="item.removing || item.updatingStatus"
                          data-testid="pgc-card-unfollow"
                          @click="emit('unfollow', item.seasonId)"
                        >
                          <BookmarkX class="menu-item-icon" aria-hidden="true" />
                          <span>{{ unfollowLabel }}</span>
                        </button>
                      </div>
                    </UiPopover>
                  </div>
                </div>

                <p v-if="item.metaLabel" class="pgc-follow-meta" data-testid="pgc-follow-meta">
                  {{ item.metaLabel }}
                </p>

                <p
                  class="pgc-follow-progress"
                  :class="{ 'is-unwatched': !item.hasProgress }"
                  data-testid="pgc-follow-progress"
                >
                  <Clock v-if="item.hasProgress" class="progress-icon" aria-hidden="true" />
                  <span>{{ item.progressLabel }}</span>
                </p>
              </div>
            </article>
          </div>

          <div
            v-if="model.hasMore || model.loadingMore || model.loadMoreError"
            :ref="infinite.setSentinel"
            class="infinite-footer"
            data-testid="pgc-follow-sentinel"
          >
            <div v-if="model.loadingMore" class="infinite-loading" role="status" aria-live="polite">
              <UiSpinner />
              <span>正在加载更多…</span>
            </div>
            <div v-else-if="model.loadMoreError" class="infinite-error" role="alert">
              <span>{{ model.loadMoreError }}</span>
              <UiButton class="text-button retry-inline" @click="emit('loadMore')">重试</UiButton>
            </div>
          </div>

          <p v-else-if="model.status === 'ready'" class="list-end-note">
            已显示全部 {{ model.total }} 部
          </p>
        </template>
      </template>
    </div>
  </section>
</template>

<style scoped>
.pgc-follow-page {
  position: relative;
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  align-content: start;
  min-width: 0;
}

.pull-indicator {
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 0.5rem;
  height: 0;
  overflow: hidden;
  opacity: 0;
  color: var(--muted);
  font-size: var(--text-micro, 0.75rem);
  transition: height 160ms var(--motion-easing), opacity 160ms var(--motion-easing);
}

.pull-indicator.is-visible {
  height: 2.25rem;
  opacity: 1;
}

.pull-indicator.is-armed {
  color: var(--ink);
}

.pull-track {
  width: 2.5rem;
  height: 3px;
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

.pgc-follow-content {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 1rem;
  align-content: start;
  min-width: 0;
}

.pgc-follow-toolbar {
  display: grid;
  grid-template-columns: auto auto minmax(0, 1fr);
  grid-template-areas: "type status total";
  align-items: center;
  gap: 0.5rem 1rem;
  min-height: 2.5rem;
  min-width: 0;
}

.pgc-follow-toolbar.is-compact {
  grid-template-columns: auto;
  grid-template-areas: "type";
}

.follow-type-switch {
  grid-area: type;
  justify-self: start;
  display: inline-flex;
  align-items: center;
  gap: 0.15rem;
  padding: 3px;
  border-radius: var(--radius-pill, 999px);
  background: var(--surface-2);
  border: 1px solid var(--border-subtle);
}

.follow-type-pill {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-height: 2rem;
  padding: 0 0.9rem;
  border: 1px solid transparent;
  border-radius: var(--radius-pill, 999px);
  background: transparent;
  color: var(--muted);
  font-size: var(--text-meta, 0.8125rem);
  font-weight: 500;
  line-height: 1.3;
  white-space: nowrap;
  cursor: pointer;
  transition:
    color var(--motion-duration) var(--motion-easing),
    background var(--motion-duration) var(--motion-easing),
    border-color var(--motion-duration) var(--motion-easing),
    box-shadow var(--motion-duration) var(--motion-easing);
}

.follow-type-pill:hover:not(.is-active) {
  color: var(--ink);
}

.follow-type-pill.is-active {
  background: var(--surface-1);
  color: var(--ink);
  font-weight: 600;
  border-color: var(--border-subtle);
  box-shadow: var(--shadow-sm);
}

.follow-type-pill:focus-visible {
  outline: 2px solid var(--focus);
  outline-offset: 2px;
}

.follow-status-tabs {
  grid-area: status;
  display: flex;
  align-items: center;
  flex-wrap: nowrap;
  gap: 0.25rem;
  min-width: 0;
}

.follow-status-tab {
  position: relative;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  flex: 0 0 auto;
  min-height: 2.25rem;
  padding: 0 0.65rem;
  border: 0;
  border-radius: var(--radius-xs, 8px);
  background: transparent;
  color: var(--muted);
  font: inherit;
  font-size: var(--text-meta, 0.8125rem);
  font-weight: 500;
  line-height: 1.3;
  white-space: nowrap;
  cursor: pointer;
  transition:
    color var(--motion-duration) var(--motion-easing),
    background var(--motion-duration) var(--motion-easing);
}

.follow-status-tab:hover:not(.is-active) {
  color: var(--ink);
  background: var(--surface-hover);
}

.follow-status-tab.is-active {
  color: var(--ink);
  font-weight: 600;
}

.follow-status-tab.is-active::after {
  content: '';
  position: absolute;
  left: 50%;
  bottom: 0.15rem;
  width: 1rem;
  height: 2px;
  border-radius: var(--radius-pill, 999px);
  background: var(--ink);
  transform: translateX(-50%);
}

.follow-status-tab:focus-visible {
  outline: 2px solid var(--focus);
  outline-offset: 2px;
}

.follow-total {
  grid-area: total;
  justify-self: end;
  font-size: var(--text-micro, 0.75rem);
  color: var(--muted);
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}

.notice-banner {
  margin: 0;
  padding: 0.65rem 1rem;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 0.75rem;
  border-radius: var(--radius-md, 12px);
  background: var(--surface-1);
  border: 1px solid var(--border-subtle);
  box-shadow: var(--shadow-sm);
  font-size: var(--text-meta, 0.8125rem);
  color: var(--ink);
}

.notice-banner.is-error {
  background: var(--danger-soft, rgba(220, 38, 38, 0.08));
  border-color: color-mix(in srgb, var(--danger) 30%, transparent);
  color: var(--danger);
  box-shadow: none;
}

.retry-inline {
  min-height: 2rem;
  padding: 0.15rem 0.65rem;
  color: inherit;
  flex-shrink: 0;
}

.pgc-follow-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(19rem, 1fr));
  gap: 1rem;
  min-width: 0;
  contain: style;
}

.pgc-follow-card,
.pgc-skeleton-card {
  display: grid;
  grid-template-columns: 5.5rem minmax(0, 1fr);
  gap: 0.9rem;
  padding: 0.85rem;
  border-radius: var(--radius-md, 12px);
  background: var(--surface-1);
  border: 1px solid var(--border-subtle);
  box-shadow: var(--shadow-sm);
  min-width: 0;
  transition:
    border-color var(--motion-duration) var(--motion-easing),
    background var(--motion-duration) var(--motion-easing),
    opacity var(--motion-duration) var(--motion-easing);
}

.pgc-follow-card {
  cursor: pointer;
}

.pgc-follow-card:hover {
  border-color: var(--border-strong);
  background: var(--surface-hover, var(--surface-1));
}

.pgc-follow-card.is-removing {
  opacity: 0.48;
  pointer-events: none;
}

.pgc-cover-frame {
  position: relative;
  width: 100%;
  aspect-ratio: 3 / 4;
  border-radius: 10px;
  overflow: hidden;
  background: var(--surface-2);
  box-shadow: inset 0 0 0 1px var(--border-inner);
}

.pgc-cover {
  width: 100%;
  height: 100%;
  border-radius: 0;
  aspect-ratio: 3 / 4;
}

.pgc-follow-body {
  display: flex;
  flex-direction: column;
  gap: 0.35rem;
  min-width: 0;
}

.pgc-follow-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 0.4rem;
  min-width: 0;
}

.pgc-follow-title-btn {
  display: -webkit-box;
  -webkit-line-clamp: 2;
  -webkit-box-orient: vertical;
  overflow: hidden;
  padding: 0;
  border: 0;
  background: transparent;
  color: var(--ink);
  font: inherit;
  font-size: 0.92rem;
  font-weight: 600;
  line-height: 1.4;
  text-align: left;
  cursor: pointer;
  word-break: break-word;
}

.pgc-follow-title-btn:focus-visible {
  outline: 2px solid var(--focus);
  outline-offset: 2px;
  border-radius: 4px;
}

.pgc-follow-menu-wrap {
  margin: -0.25rem -0.25rem 0 0;
  flex-shrink: 0;
}

.pgc-follow-menu-wrap :deep(.ui-icon-button) {
  width: 2rem;
  height: 2rem;
  min-width: 2rem;
  min-height: 2rem;
  padding: 0;
  border-radius: 999px;
  display: inline-grid;
  place-items: center;
  color: var(--muted);
}

.pgc-follow-menu-wrap :deep(.ui-icon-button:hover) {
  color: var(--ink);
  background: var(--surface-2);
}

.more-icon {
  width: 1rem;
  height: 1rem;
}

.pgc-card-menu {
  display: grid;
  gap: 0.125rem;
  min-width: 9rem;
}

.popover-status-item {
  display: inline-flex;
  align-items: center;
  gap: 0.5rem;
  width: 100%;
  min-height: 2.25rem;
  padding: 0.4rem 0.65rem;
  border: 0;
  border-radius: var(--radius-sm, 8px);
  background: transparent;
  color: var(--ink-secondary);
  font: inherit;
  font-size: var(--text-meta, 0.8125rem);
  font-weight: 500;
  text-align: left;
  white-space: nowrap;
  cursor: pointer;
  transition:
    background var(--motion-duration) var(--motion-easing),
    color var(--motion-duration) var(--motion-easing);
}

.popover-status-item:hover:not(:disabled) {
  background: var(--surface-hover);
  color: var(--ink);
}

.popover-status-item.is-selected {
  color: var(--ink);
  font-weight: 600;
}

.popover-status-item:disabled {
  cursor: default;
}

.popover-status-item:disabled:not(.is-selected) {
  opacity: 0.55;
}

.menu-check-icon {
  width: 0.9375rem;
  height: 0.9375rem;
  flex-shrink: 0;
  color: var(--ink);
}

.menu-check-spacer {
  display: inline-block;
  width: 0.9375rem;
  height: 0.9375rem;
  flex-shrink: 0;
}

.popover-divider {
  margin: 0.25rem 0.35rem;
  border: 0;
  border-top: 1px solid var(--border-subtle);
}

.popover-danger-item {
  display: inline-flex;
  align-items: center;
  gap: 0.5rem;
  width: 100%;
  min-height: 2.25rem;
  padding: 0.4rem 0.65rem;
  border: 0;
  border-radius: var(--radius-sm, 8px);
  background: transparent;
  color: var(--danger);
  font: inherit;
  font-size: var(--text-meta, 0.8125rem);
  font-weight: 500;
  text-align: left;
  white-space: nowrap;
  cursor: pointer;
  transition: background var(--motion-duration) var(--motion-easing), color var(--motion-duration) var(--motion-easing);
}

.popover-danger-item:hover:not(:disabled) {
  background: var(--danger-soft, rgba(220, 38, 38, 0.1));
  color: var(--danger);
}

.popover-danger-item:disabled {
  opacity: 0.55;
  cursor: default;
}

.menu-item-icon {
  width: 0.9375rem;
  height: 0.9375rem;
  flex-shrink: 0;
}

.pgc-follow-meta {
  margin: 0;
  font-size: 0.78125rem;
  line-height: 1.4;
  color: var(--muted);
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.pgc-follow-progress {
  margin: 0;
  margin-top: auto;
  padding-top: 0.35rem;
  display: inline-flex;
  align-items: center;
  gap: 0.35rem;
  font-size: 0.78rem;
  font-weight: 500;
  line-height: 1.35;
  color: var(--ink-secondary);
  font-variant-numeric: tabular-nums;
  min-width: 0;
}

.pgc-follow-progress span {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.pgc-follow-progress.is-unwatched {
  color: var(--muted);
  font-weight: 400;
}

.progress-icon {
  width: 0.8125rem;
  height: 0.8125rem;
  flex-shrink: 0;
  color: var(--muted);
}

.pgc-skeleton-poster {
  width: 100%;
  aspect-ratio: 3 / 4;
}

.pgc-skeleton-body {
  display: flex;
  flex-direction: column;
  gap: 0.5rem;
  min-width: 0;
}

.pgc-skeleton-bottom {
  margin-top: auto;
}

.login-gate,
.empty-state {
  width: min(100%, 28rem);
  margin: 2rem auto;
  display: grid;
  justify-items: center;
  align-content: center;
  gap: 0.85rem;
  padding: 2.5rem 1.75rem;
  background: var(--surface-1);
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-lg, 16px);
  box-shadow: var(--shadow-sm);
  text-align: center;
}

.gate-icon {
  width: 2.15rem;
  height: 2.15rem;
  color: var(--muted);
}

.login-gate h2,
.empty-state h2 {
  margin: 0;
  font-size: var(--text-section, 0.9375rem);
  font-weight: 600;
  color: var(--ink);
}

.login-gate p,
.empty-state p {
  margin: 0;
  color: var(--muted);
  font-size: var(--text-meta, 0.8125rem);
  line-height: 1.55;
  max-width: 22rem;
}

.discover-btn {
  min-height: 2.25rem;
  padding: 0 1.1rem;
  border-radius: var(--radius-pill, 999px);
  background: var(--surface-2);
  border: 1px solid var(--border-subtle);
  color: var(--ink);
}

.discover-btn:hover {
  border-color: var(--border-strong);
}

.infinite-footer {
  display: flex;
  align-items: center;
  justify-content: center;
  min-height: 2.5rem;
  padding: 0.5rem 0;
}

.infinite-loading,
.infinite-error {
  display: inline-flex;
  align-items: center;
  gap: 0.5rem;
  font-size: var(--text-meta, 0.8125rem);
  color: var(--muted);
}

.infinite-error {
  color: var(--danger);
}

.list-end-note {
  margin: 0;
  padding: 0.35rem 0 0.75rem;
  text-align: center;
  font-size: var(--text-micro, 0.75rem);
  color: var(--muted);
  font-variant-numeric: tabular-nums;
}

@media (max-width: 680px) {
  .pgc-follow-toolbar {
    grid-template-columns: auto minmax(0, 1fr);
    grid-template-areas:
      "type total"
      "status status";
    gap: 0.45rem 0.75rem;
  }

  .pgc-follow-toolbar.is-compact {
    grid-template-columns: auto;
    grid-template-areas: "type";
  }

  .follow-status-tabs {
    width: 100%;
    border-bottom: 1px solid var(--border-subtle);
    gap: 0.35rem;
  }

  .follow-status-tab {
    min-height: 2.75rem;
    padding: 0 0.625rem;
  }

  .pgc-follow-grid {
    grid-template-columns: 1fr;
    gap: 0.75rem;
  }

  .follow-type-pill {
    min-height: 2.25rem;
  }
}

@media (max-width: 600px), (pointer: coarse) {
  .pgc-follow-menu-wrap :deep(.ui-icon-button) {
    width: 2.5rem;
    height: 2.5rem;
    min-width: 2.5rem;
    min-height: 2.5rem;
  }

  .popover-status-item,
  .popover-danger-item {
    min-height: 2.75rem;
  }
}

@media (max-width: 420px) {
  .pgc-follow-card,
  .pgc-skeleton-card {
    grid-template-columns: 4.5rem minmax(0, 1fr);
    gap: 0.75rem;
    padding: 0.75rem;
  }

  .pgc-follow-title-btn {
    font-size: 0.875rem;
  }
}

@media (max-width: 360px) {
  .follow-type-pill {
    padding: 0 0.625rem;
    font-size: 0.78125rem;
  }

  .follow-total {
    font-size: 0.75rem;
  }
}
</style>
