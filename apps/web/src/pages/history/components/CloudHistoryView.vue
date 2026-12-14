<script setup lang="ts">
import { computed, nextTick, ref, watch } from 'vue'
import { MoreHorizontal, PauseCircle, Search, Trash2, X } from '@lucide/vue'
import MediaCover from '@/components/media/MediaCover.vue'
import VideoTile from '@/components/media/VideoTile.vue'
import {
  UiButton,
  UiDialog,
  UiInlineMessage,
  UiPopover,
  UiSkeleton,
  UiSpinner,
  UiSwitch,
} from '@/components/ui'
import { useInfiniteScroll } from '@/composables/useInfiniteScroll'
import { usePullToRefresh } from '@/composables/usePullToRefresh'
import type {
  CloudHistoryFilterType,
  CloudHistoryVideoView,
  CloudHistoryViewModel,
} from '@/pages/history/types'

interface FilterTabOption {
  value: CloudHistoryFilterType
  label: string
  ariaLabel?: string
}

const FILTER_TABS: readonly FilterTabOption[] = [
  { value: 'all', label: '全部' },
  { value: 'archive', label: '视频' },
  { value: 'pgc', label: '番剧', ariaLabel: '番剧与影视' },
  { value: 'live', label: '直播' },
]

const props = defineProps<{
  model: CloudHistoryViewModel
  refreshHandler: () => Promise<void> | void
  loadMoreHandler: () => Promise<void> | void
}>()

const emit = defineEmits<{
  openItem: [item: CloudHistoryVideoView]
  openVideo: [videoId: string]
  remove: [key: string]
  retry: []
  goLogin: []
  filterTypeChange: [type: CloudHistoryFilterType]
  searchQueryChange: [query: string]
  submitSearch: []
  clearSearch: []
  toggleShadow: [paused: boolean]
  openClear: []
  closeClear: []
  confirmClear: []
}>()

const tabRefs = ref<Array<HTMLButtonElement | null>>([])
const clearCancelBtnRef = ref<HTMLButtonElement | null>(null)
const searchInputRef = ref<HTMLInputElement | null>(null)
const managePopoverSlotRef = ref<HTMLElement | null>(null)

const ARTICLE_VIDEO_ID_RE = /^cv\d+$/i
const ARTICLE_KID_RE = /^article(?:[-_]|$)/i
const PLAYABLE_VIDEO_ID_RE = /^(?:BV[0-9A-Za-z]+|av\d+|ep\d+|ss\d+)$/i

function isArticleItem(item: CloudHistoryVideoView): boolean {
  const rawBusiness = String(item.business ?? '').trim().toLowerCase()
  if (rawBusiness === 'article' || rawBusiness === 'article-list') return true
  const videoId = item.videoId.trim()
  if (ARTICLE_VIDEO_ID_RE.test(videoId)) return true
  const kid = (item.kid || item.key || '').trim()
  if (ARTICLE_KID_RE.test(kid)) return true
  return item.badge?.trim() === '专栏' && !PLAYABLE_VIDEO_ID_RE.test(videoId)
}

function closeManagePopover() {
  const content = managePopoverSlotRef.value?.querySelector<HTMLElement>('.ui-popover-content')
  if (content) {
    content.click()
    return
  }
  const trigger = managePopoverSlotRef.value?.querySelector<HTMLButtonElement>('.ui-icon-button[aria-expanded="true"]')
  trigger?.click()
}

function onToggleShadow(paused: boolean) {
  emit('toggleShadow', paused)
  closeManagePopover()
}

const pull = usePullToRefresh({
  onRefresh: () => props.refreshHandler(),
  enabled: () =>
    props.model.loggedIn
    && !props.model.authExpired
    && !props.model.clearDialogOpen
    && (props.model.isSearchMode ? props.model.searchStatus !== 'loading' : props.model.status !== 'loading'),
})

const infinite = useInfiniteScroll({
  onLoadMore: () => props.loadMoreHandler(),
  hasMore: () =>
    props.model.loggedIn
    && !props.model.authExpired
    && (props.model.isSearchMode
      ? props.model.searchStatus === 'ready' && props.model.searchHasMore && !props.model.searchError
      : props.model.status === 'ready' && props.model.hasMore && !props.model.errorMessage),
  loading: () =>
    props.model.isSearchMode
      ? props.model.searchLoadingMore || props.model.searchStatus === 'loading'
      : props.model.loadingMore || props.model.status === 'loading',
  refreshing: () => props.model.refreshing || pull.state.value === 'refreshing',
})

const pullIndicatorVisible = computed(
  () => pull.state.value !== 'idle' || props.model.refreshing,
)
const pullLabel = computed(() => {
  if (pull.state.value === 'refreshing' || props.model.refreshing) return '刷新中'
  if (pull.state.value === 'armed') return '松开刷新'
  return '下拉刷新'
})

const emptyTypeLabel = computed(() => {
  if (props.model.filterType === 'archive') return '视频'
  if (props.model.filterType === 'pgc') return '番剧与影视'
  if (props.model.filterType === 'live') return '直播'
  return '云端'
})

watch(
  () => props.model.clearDialogOpen,
  (isOpen) => {
    if (!isOpen) return
    void nextTick(() => {
      clearCancelBtnRef.value?.focus()
    })
  },
  { immediate: true },
)

function onTabKeydown(event: KeyboardEvent, index: number) {
  let nextIndex = -1
  if (event.key === 'ArrowRight') nextIndex = (index + 1) % FILTER_TABS.length
  else if (event.key === 'ArrowLeft') nextIndex = (index - 1 + FILTER_TABS.length) % FILTER_TABS.length
  else if (event.key === 'Home') nextIndex = 0
  else if (event.key === 'End') nextIndex = FILTER_TABS.length - 1
  if (nextIndex < 0) return
  event.preventDefault()
  const nextTab = FILTER_TABS[nextIndex]
  if (!nextTab) return
  emit('filterTypeChange', nextTab.value)
  void nextTick(() => {
    tabRefs.value[nextIndex]?.focus()
  })
}

function onSearchInput(event: Event) {
  emit('searchQueryChange', (event.target as HTMLInputElement).value)
}

function onSearchClear() {
  emit('clearSearch')
  void nextTick(() => {
    searchInputRef.value?.focus()
  })
}

function onSearchEscape() {
  if (!props.model.searchQuery) return
  emit('clearSearch')
}

function toTileVideo(item: CloudHistoryVideoView) {
  if (item.business === 'pgc') {
    const pgcId = item.epId ? `ep${item.epId}` : item.seasonId ? `ss${item.seasonId}` : item.videoId
    return {
      videoId: pgcId,
      aid: item.aid,
      partId: item.partId,
      title: item.title,
      authorName: item.pgcSubtitle,
      coverUrl: item.coverUrl,
      durationLabel: item.durationLabel,
      progressPercent: item.progressPercent,
    }
  }
  return {
    videoId: item.videoId,
    aid: item.aid,
    partId: item.partId,
    title: item.title,
    authorName: item.authorName,
    authorId: item.authorId,
    coverUrl: item.coverUrl,
    durationLabel: item.durationLabel,
    progressPercent: item.progressPercent,
  }
}

function onTileOpen(item: CloudHistoryVideoView) {
  emit('openItem', item)
  if (!isArticleItem(item)) {
    emit('openVideo', item.videoId)
  }
}
</script>

<template>
  <section class="cloud-history-page" aria-label="B 站云端观看历史">
    <div
      class="pull-indicator"
      :class="{
        'is-visible': pullIndicatorVisible,
        'is-armed': pull.state.value === 'armed',
        'is-refreshing': pull.state.value === 'refreshing' || model.refreshing,
      }"
      :aria-hidden="!pullIndicatorVisible"
      role="status"
      aria-live="polite"
    >
      <UiSpinner
        v-if="pull.state.value === 'refreshing' || model.refreshing"
        class="pull-spinner"
      />
      <span v-else class="pull-track" aria-hidden="true">
        <span class="pull-fill" :style="{ transform: `scaleX(${pull.progress.value})` }"></span>
      </span>
      <span class="pull-label">{{ pullLabel }}</span>
    </div>

    <div class="cloud-history-content" :style="pull.contentStyle.value">
      <div
        v-if="!model.loggedIn"
        class="empty-state login-gate"
        data-testid="cloud-history-login-gate"
      >
        <p>{{ model.authExpired ? '登录状态已失效，请重新登录 B 站账号查看云端历史。' : '登录后同步查看 B 站云端观看历史，支持跨设备断点续播。' }}</p>
        <UiButton class="primary login-cta" @click="emit('goLogin')">去登录</UiButton>
      </div>

      <template v-else>
        <div class="cloud-toolbar" data-testid="cloud-history-toolbar">
          <div
            class="filter-tabs"
            role="tablist"
            aria-label="云端历史类型筛选"
            data-scroll-surface="x"
            data-no-pull-refresh
            data-testid="cloud-history-filter-tabs"
          >
            <button
              v-for="(tab, index) in FILTER_TABS"
              :key="tab.value"
              :ref="(el) => { tabRefs[index] = el as HTMLButtonElement | null }"
              type="button"
              role="tab"
              class="filter-tab"
              :class="{ 'is-active': model.filterType === tab.value }"
              :aria-selected="model.filterType === tab.value"
              :aria-label="tab.ariaLabel"
              :tabindex="model.filterType === tab.value ? 0 : -1"
              :data-testid="`cloud-filter-${tab.value}`"
              @click="emit('filterTypeChange', tab.value)"
              @keydown="onTabKeydown($event, index)"
            >
              {{ tab.label }}
            </button>
          </div>

          <form
            class="server-search-field"
            role="search"
            @submit.prevent="emit('submitSearch')"
          >
            <Search class="server-search-icon" aria-hidden="true" />
            <input
              ref="searchInputRef"
              type="search"
              class="server-search-input"
              :value="model.searchQuery"
              placeholder="搜索 B 站云端历史…"
              aria-label="搜索 B 站云端历史"
              autocomplete="off"
              enterkeyhint="search"
              data-testid="cloud-history-search-input"
              @input="onSearchInput"
              @keydown.enter.prevent="emit('submitSearch')"
              @keydown.escape="onSearchEscape"
              @keydown.space.stop
            />
            <button
              v-if="model.searchQuery"
              type="button"
              class="server-search-clear"
              aria-label="清空搜索"
              data-testid="cloud-history-search-clear"
              @click="onSearchClear"
            >
              <X class="clear-icon" aria-hidden="true" />
            </button>
          </form>

          <div ref="managePopoverSlotRef" class="cloud-more-slot">
            <UiPopover label="云端历史管理" align="right" data-testid="cloud-history-manage-popover">
              <template #trigger>
                <MoreHorizontal class="more-icon" aria-hidden="true" />
              </template>
              <div class="cloud-manage-menu">
                <div
                  class="cloud-menu-switch-row"
                  :class="{ 'is-disabled': model.shadowPending }"
                  @click.stop
                >
                  <div class="cloud-menu-switch-copy">
                    <span class="cloud-menu-switch-title">暂停记录云端历史</span>
                    <span class="cloud-menu-switch-hint">开启后不再同步新播放</span>
                  </div>
                  <UiSwitch
                    :model-value="model.shadowPaused"
                    :disabled="model.shadowPending"
                    aria-label="暂停记录云端历史"
                    data-testid="cloud-history-shadow-switch"
                    @update:model-value="onToggleShadow"
                  />
                </div>
                <div class="cloud-menu-divider" role="separator" />
                <button
                  type="button"
                  class="cloud-menu-danger-item"
                  data-testid="cloud-history-clear-trigger"
                  @click="emit('openClear')"
                >
                  <Trash2 class="menu-item-icon" aria-hidden="true" />
                  <span>清空云端历史</span>
                </button>
              </div>
            </UiPopover>
          </div>
        </div>

        <div
          v-if="model.shadowPaused"
          class="shadow-paused-banner"
          role="status"
          data-testid="cloud-history-shadow-banner"
        >
          <div class="shadow-paused-copy">
            <PauseCircle class="paused-icon" aria-hidden="true" />
            <span>已暂停记录 B 站云端观看历史</span>
          </div>
          <button
            type="button"
            class="shadow-resume-btn"
            :disabled="model.shadowPending"
            data-testid="cloud-history-resume-shadow-btn"
            @click="emit('toggleShadow', false)"
          >
            恢复记录
          </button>
        </div>

        <div
          v-if="model.notice"
          class="notice-banner"
          role="status"
          data-testid="cloud-history-notice"
        >
          <span>{{ model.notice }}</span>
        </div>

        <div
          v-if="model.errorMessage && (model.isSearchMode ? model.searchStatus !== 'error' : model.status !== 'error')"
          class="inline-banner"
          role="alert"
          data-testid="cloud-history-inline-error"
        >
          <span>{{ model.errorMessage }}</span>
          <UiButton class="retry-inline" @click="emit('retry')">重试</UiButton>
        </div>

        <!-- Real Server-Side Search Mode -->
        <template v-if="model.isSearchMode">
          <div class="search-status-bar" data-testid="cloud-history-search-status">
            <span class="search-status-text">
              关键词“{{ model.activeSearchKeyword }}”的云端历史结果
            </span>
            <button
              type="button"
              class="search-reset-btn"
              data-testid="cloud-history-search-reset"
              @click="emit('clearSearch')"
            >
              清除搜索
            </button>
          </div>

          <div
            v-if="model.searchStatus === 'loading' || model.searchStatus === 'idle'"
            class="cloud-history-grid"
            aria-label="正在搜索云端观看历史"
          >
            <article v-for="n in 6" :key="'search-skeleton-' + n" class="history-skeleton">
              <UiSkeleton cover />
              <UiSkeleton :lines="2" />
            </article>
          </div>

          <div
            v-else-if="model.searchStatus === 'error'"
            class="empty-state"
            role="alert"
            data-testid="cloud-history-search-error"
          >
            <p>{{ model.searchError || '云端历史搜索失败，请稍后重试。' }}</p>
            <div class="empty-actions">
              <UiButton class="retry-btn" @click="emit('retry')">重试</UiButton>
              <UiButton class="retry-btn" @click="emit('clearSearch')">返回列表</UiButton>
            </div>
          </div>

          <div
            v-else-if="model.searchStatus === 'empty' || model.searchItems.length === 0"
            class="empty-state"
            data-testid="cloud-history-search-empty"
          >
            <p>未找到与“{{ model.activeSearchKeyword }}”匹配的云端历史记录。</p>
            <UiButton class="retry-btn" @click="emit('clearSearch')">清除搜索</UiButton>
          </div>

          <template v-else>
            <div class="cloud-history-grid" data-testid="cloud-history-search-results">
              <template v-for="item in model.searchItems" :key="item.key">
                <article
                  v-if="item.business === 'live'"
                  class="live-history-card"
                  :class="{ 'is-removing': model.removingId === item.key }"
                  data-testid="cloud-live-history-card"
                  data-business="live"
                  @click="emit('openItem', item)"
                >
                  <button
                    type="button"
                    class="live-cover-btn"
                    tabindex="-1"
                    :aria-label="item.title"
                    @click.stop="emit('openItem', item)"
                  >
                    <MediaCover class="live-cover" :media-key="item.key" :src="item.coverUrl" lazy />
                  </button>
                  <div class="live-caption">
                    <div class="live-caption-head">
                      <button
                        type="button"
                        class="live-title-btn"
                        @click.stop="emit('openItem', item)"
                      >
                        <strong>{{ item.title }}</strong>
                      </button>
                      <div class="live-menu-wrap" @click.stop>
                        <UiPopover label="更多操作" align="right">
                          <template #trigger>
                            <MoreHorizontal class="live-menu-icon" aria-hidden="true" />
                          </template>
                          <div class="live-manage-menu"><button
                            type="button"
                            class="cloud-menu-danger-item"
                            data-testid="live-history-remove-btn"
                            @click="emit('remove', item.key)"
                          >
                            <Trash2 class="menu-item-icon" aria-hidden="true" />
                            <span>删除云端历史</span>
                          </button></div>
                        </UiPopover>
                      </div>
                    </div>
                    <div class="live-meta-row">
                      <span class="live-status" :class="{ 'is-live': item.liveStatus === 1 }">
                        <span class="live-dot" aria-hidden="true" />
                        <span>{{ item.liveStatus === 1 ? '直播中' : '未开播' }}</span>
                      </span>
                      <span v-if="item.authorName" class="meta-dot" aria-hidden="true">·</span>
                      <span v-if="item.authorName" class="live-author">{{ item.authorName }}</span>
                    </div>
                    <div v-if="item.watchedTimeLabel" class="live-time-row">
                      <span class="watched-time">{{ item.watchedTimeLabel }}</span>
                    </div>
                  </div>
                </article>

                <VideoTile
                  v-else
                  :video="toTileVideo(item)"
                  :progress-percent="item.progressPercent"
                  menu-remove-label="删除云端历史"
                  :class="{ 'is-removing': model.removingId === item.key }"
                  :data-business="isArticleItem(item) ? 'article' : item.business"
                  @open="onTileOpen(item)"
                  @menu-remove="emit('remove', item.key)"
                >
                  <template #meta>
                    <span class="position-meta">{{ item.positionLabel }}</span>
                    <span v-if="item.watchedTimeLabel" class="meta-dot" aria-hidden="true">·</span>
                    <span v-if="item.watchedTimeLabel" class="watched-time">{{ item.watchedTimeLabel }}</span>
                  </template>
                </VideoTile>
              </template>
            </div>

            <div :ref="infinite.setSentinel" class="infinite-sentinel" aria-hidden="true"></div>

            <div v-if="model.searchLoadingMore" class="feed-loading" role="status" aria-label="正在加载更多搜索结果">
              <UiSpinner class="feed-spinner" />
            </div>
            <div v-else-if="!model.searchHasMore" class="feed-end">已显示全部搜索结果</div>
          </template>
        </template>

        <!-- Default Date-Grouped Cursor Feed Mode -->
        <template v-else>
          <div
            v-if="model.status === 'loading' || model.status === 'idle'"
            class="cloud-history-grid"
            aria-label="正在加载云端观看历史"
          >
            <article v-for="n in 8" :key="'cloud-skeleton-' + n" class="history-skeleton">
              <UiSkeleton cover />
              <UiSkeleton :lines="2" />
            </article>
          </div>

          <div v-else-if="model.status === 'error'" class="empty-state" role="alert">
            <p>{{ model.errorMessage || '云端观看历史加载失败，请稍后重试。' }}</p>
            <UiButton class="retry-btn" @click="emit('retry')">重试</UiButton>
          </div>

          <div
            v-else-if="model.status === 'empty' || model.groups.length === 0"
            class="empty-state"
            data-testid="cloud-history-empty"
          >
            <p>暂无{{ emptyTypeLabel }}观看历史</p>
          </div>

          <template v-else>
            <div class="history-groups">
              <section
                v-for="group in model.groups"
                :key="group.key"
                class="history-group"
                :aria-label="group.label"
              >
                <h2 class="group-heading">
                  <span>{{ group.label }}</span>
                  <span class="group-count">{{ group.items.length }}</span>
                </h2>
                <div class="cloud-history-grid">
                  <template v-for="item in group.items" :key="item.key">
                    <article
                      v-if="item.business === 'live'"
                      class="live-history-card"
                      :class="{ 'is-removing': model.removingId === item.key }"
                      data-testid="cloud-live-history-card"
                      data-business="live"
                      @click="emit('openItem', item)"
                    >
                      <button
                        type="button"
                        class="live-cover-btn"
                        tabindex="-1"
                        :aria-label="item.title"
                        @click.stop="emit('openItem', item)"
                      >
                        <MediaCover class="live-cover" :media-key="item.key" :src="item.coverUrl" lazy />
                      </button>
                      <div class="live-caption">
                        <div class="live-caption-head">
                          <button
                            type="button"
                            class="live-title-btn"
                            @click.stop="emit('openItem', item)"
                          >
                            <strong>{{ item.title }}</strong>
                          </button>
                          <div class="live-menu-wrap" @click.stop>
                            <UiPopover label="更多操作" align="right">
                              <template #trigger>
                                <MoreHorizontal class="live-menu-icon" aria-hidden="true" />
                              </template>
                              <div class="live-manage-menu">
                                <button
                                  type="button"
                                  class="cloud-menu-danger-item"
                                  data-testid="live-history-remove-btn"
                                  @click="emit('remove', item.key)"
                                >
                                  <Trash2 class="menu-item-icon" aria-hidden="true" />
                                  <span>删除云端历史</span>
                                </button>
                              </div>
                            </UiPopover>
                          </div>
                        </div>
                        <div class="live-meta-row">
                          <span class="live-status" :class="{ 'is-live': item.liveStatus === 1 }">
                            <span class="live-dot" aria-hidden="true" />
                            <span>{{ item.liveStatus === 1 ? '直播中' : '未开播' }}</span>
                          </span>
                          <span v-if="item.authorName" class="meta-dot" aria-hidden="true">·</span>
                          <span v-if="item.authorName" class="live-author">{{ item.authorName }}</span>
                        </div>
                        <div v-if="item.watchedTimeLabel" class="live-time-row">
                          <span class="watched-time">{{ item.watchedTimeLabel }}</span>
                        </div>
                      </div>
                    </article>

                    <VideoTile
                      v-else
                      :video="toTileVideo(item)"
                      :progress-percent="item.progressPercent"
                      menu-remove-label="删除云端历史"
                      :class="{ 'is-removing': model.removingId === item.key }"
                      :data-business="isArticleItem(item) ? 'article' : item.business"
                      @open="onTileOpen(item)"
                      @menu-remove="emit('remove', item.key)"
                    >
                      <template #meta>
                        <span class="position-meta">{{ item.positionLabel }}</span>
                        <span v-if="item.watchedTimeLabel" class="meta-dot" aria-hidden="true">·</span>
                        <span v-if="item.watchedTimeLabel" class="watched-time">{{ item.watchedTimeLabel }}</span>
                      </template>
                    </VideoTile>
                  </template>
                </div>
              </section>
            </div>

            <div :ref="infinite.setSentinel" class="infinite-sentinel" aria-hidden="true"></div>

            <div v-if="model.loadingMore" class="feed-loading" role="status" aria-label="正在加载更多云端历史">
              <UiSpinner class="feed-spinner" />
            </div>
            <div v-else-if="!model.hasMore" class="feed-end">已显示全部云端历史</div>
          </template>
        </template>
      </template>
    </div>

    <Transition name="dialog-motion">
      <UiDialog
        v-if="model.clearDialogOpen"
        title="清空 B 站云端历史"
        data-testid="cloud-history-clear-dialog"
        @close="emit('closeClear')"
      >
        <div class="clear-dialog-body">
          <p class="clear-dialog-copy">
            确定永久清空你 B 站账号下的全部云端观看历史吗？此操作将同步至 B 站且不可撤销。
          </p>

          <UiInlineMessage
            v-if="model.clearError"
            error
            data-testid="cloud-clear-dialog-error"
          >
            {{ model.clearError }}
          </UiInlineMessage>

          <div class="clear-dialog-actions">
            <button
              ref="clearCancelBtnRef"
              type="button"
              class="ui-button"
              autofocus
              :disabled="model.clearing"
              data-testid="cloud-clear-cancel-btn"
              @click="emit('closeClear')"
            >
              取消
            </button>
            <UiButton
              class="danger"
              :loading="model.clearing"
              :disabled="model.clearing"
              data-testid="cloud-clear-confirm-btn"
              @click="emit('confirmClear')"
            >
              确认清空
            </UiButton>
          </div>
        </div>
      </UiDialog>
    </Transition>
  </section>
</template>

<style scoped>
.cloud-history-page {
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

.cloud-history-content {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 1.25rem;
  align-content: start;
  min-width: 0;
}

.cloud-toolbar {
  display: grid;
  grid-template-columns: minmax(0, 1fr) minmax(11rem, 16rem) auto;
  grid-template-areas: 'tabs search more';
  align-items: center;
  gap: 0.75rem;
  min-width: 0;
}

.filter-tabs {
  grid-area: tabs;
  display: inline-flex;
  align-items: center;
  gap: 0.25rem;
  min-width: 0;
  max-width: 100%;
  overflow-x: auto;
  overflow-y: clip;
  scrollbar-width: none;
}

.filter-tabs::-webkit-scrollbar {
  display: none;
}

.filter-tab {
  flex: 0 0 auto;
  min-width: max-content;
  white-space: nowrap;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-height: 2.25rem;
  padding: 0 0.75rem;
  border: 0;
  border-radius: var(--radius-pill, 999px);
  background: transparent;
  color: var(--muted);
  font-size: var(--text-meta, 0.8125rem);
  font-weight: 500;
  cursor: pointer;
  transition:
    background var(--motion-duration) var(--motion-easing),
    color var(--motion-duration) var(--motion-easing),
    opacity var(--motion-duration) var(--motion-easing);
}

.filter-tab:hover:not(.is-active) {
  background: var(--surface-hover);
  color: var(--ink);
}

.filter-tab:active {
  opacity: 0.78;
}

.filter-tab.is-active {
  background: var(--surface-active);
  color: var(--ink);
  font-weight: 600;
}

.filter-tab:focus-visible {
  outline: 2px solid var(--focus);
  outline-offset: -2px;
}

.server-search-field {
  grid-area: search;
  display: flex;
  align-items: center;
  gap: 0.45rem;
  min-width: 0;
  max-width: 100%;
  height: 2.25rem;
  padding: 0 0.65rem 0 0.75rem;
  background: var(--surface-2);
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-sm, 10px);
  transition:
    border-color var(--motion-duration) var(--motion-easing),
    box-shadow var(--motion-duration) var(--motion-easing);
}

.server-search-field:focus-within {
  border-color: var(--focus);
  box-shadow: 0 0 0 2px color-mix(in srgb, var(--focus) 22%, transparent);
}

.server-search-icon {
  flex-shrink: 0;
  width: 0.9375rem;
  height: 0.9375rem;
  color: var(--ink-tertiary, var(--muted));
}

.server-search-input {
  flex: 1 1 auto;
  min-width: 0;
  width: 100%;
  height: 100%;
  padding: 0;
  border: 0;
  background: transparent;
  color: var(--ink);
  font-size: var(--text-meta, 0.8125rem);
  outline: none;
}

.server-search-input::placeholder {
  color: var(--ink-tertiary, var(--muted));
}

.server-search-input::-webkit-search-cancel-button,
.server-search-input::-webkit-search-decoration {
  -webkit-appearance: none;
  appearance: none;
  display: none;
}

.server-search-clear {
  flex-shrink: 0;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 1.5rem;
  height: 1.5rem;
  min-width: 1.5rem;
  min-height: 1.5rem;
  padding: 0;
  border: 0;
  border-radius: var(--radius-pill, 999px);
  background: transparent;
  color: var(--muted);
  cursor: pointer;
}

.server-search-clear:hover {
  background: var(--surface-hover);
  color: var(--ink);
}

.clear-icon {
  width: 0.875rem;
  height: 0.875rem;
}

.cloud-more-slot {
  grid-area: more;
  display: inline-flex;
  align-items: center;
  justify-content: flex-end;
  flex-shrink: 0;
}

.cloud-more-slot :deep(.ui-icon-button) {
  min-width: 2.5rem;
  min-height: 2.5rem;
  width: 2.5rem;
  height: 2.5rem;
  color: var(--muted);
}

.cloud-more-slot :deep(.ui-icon-button:hover) {
  color: var(--ink);
}

.more-icon {
  width: 1.125rem;
  height: 1.125rem;
}

.cloud-manage-menu {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 0.15rem;
  width: min(15.5rem, calc(100vw - 2rem));
  min-width: 0;
}

.cloud-menu-switch-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 0.75rem;
  padding: 0.55rem 0.65rem;
  border-radius: 8px;
}

.cloud-menu-switch-row.is-disabled {
  opacity: 0.56;
  pointer-events: none;
}

.cloud-menu-switch-copy {
  display: grid;
  gap: 0.125rem;
  min-width: 0;
}

.cloud-menu-switch-title {
  font-size: var(--text-meta, 0.8125rem);
  font-weight: 500;
  color: var(--ink);
  line-height: 1.3;
}

.cloud-menu-switch-hint {
  font-size: 0.6875rem;
  color: var(--ink-tertiary, var(--muted));
  line-height: 1.35;
}

.cloud-menu-divider {
  height: 1px;
  margin: 0.2rem 0.35rem;
  background: var(--border-subtle);
}

.cloud-manage-menu button.cloud-menu-danger-item,
.live-manage-menu button.cloud-menu-danger-item {
  display: inline-flex;
  align-items: center;
  gap: 0.5rem;
  color: var(--danger);
  font-size: var(--text-meta, 0.8125rem);
  font-weight: 500;
}

.cloud-manage-menu button.cloud-menu-danger-item:hover:not(:disabled),
.live-manage-menu button.cloud-menu-danger-item:hover:not(:disabled) {
  background: var(--danger-soft);
  color: var(--danger);
}

.menu-item-icon {
  width: 0.9375rem;
  height: 0.9375rem;
  flex-shrink: 0;
}

.shadow-paused-banner {
  display: flex;
  align-items: center;
  justify-content: space-between;
  flex-wrap: wrap;
  gap: 0.65rem;
  padding: 0.65rem 0.95rem;
  background: var(--surface-1);
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-md, 12px);
  box-shadow: var(--shadow-sm);
  font-size: var(--text-meta, 0.8125rem);
  color: var(--ink);
}

.shadow-paused-copy {
  display: inline-flex;
  align-items: center;
  gap: 0.5rem;
  min-width: 0;
}

.paused-icon {
  width: 1rem;
  height: 1rem;
  color: var(--muted);
  flex-shrink: 0;
}

.shadow-resume-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-height: 2rem;
  padding: 0.25rem 0.8rem;
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-pill, 999px);
  background: var(--surface-1);
  color: var(--ink);
  font-size: var(--text-micro, 0.75rem);
  font-weight: 500;
  cursor: pointer;
  flex-shrink: 0;
  transition: background var(--motion-duration) var(--motion-easing);
}

.shadow-resume-btn:hover:not(:disabled) {
  background: var(--surface-hover);
}

.shadow-resume-btn:disabled {
  opacity: 0.55;
  cursor: default;
}

.notice-banner {
  position: sticky;
  top: 0.5rem;
  z-index: var(--z-page-chrome, 25);
  display: flex;
  align-items: center;
  padding: 0.6rem 0.95rem;
  background: var(--surface-3);
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-md, 12px);
  box-shadow: var(--shadow-sm);
  font-size: var(--text-meta, 0.8125rem);
  color: var(--ink);
}

.search-status-bar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 0.75rem;
  min-width: 0;
  font-size: var(--text-meta, 0.8125rem);
  color: var(--muted);
}

.search-status-text {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.search-reset-btn {
  flex-shrink: 0;
  min-height: 2rem;
  padding: 0.2rem 0.65rem;
  border: 0;
  border-radius: var(--radius-pill, 999px);
  background: transparent;
  color: var(--ink);
  font-size: var(--text-micro, 0.75rem);
  font-weight: 500;
  cursor: pointer;
}

.search-reset-btn:hover {
  background: var(--surface-hover);
}

.empty-state {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  justify-items: center;
  gap: 0.85rem;
  padding: 3rem 1.25rem;
  background: var(--surface-1);
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-lg, 16px);
  box-shadow: var(--shadow-sm);
  text-align: center;
  color: var(--muted);
  font-size: var(--text-body, 0.875rem);
}

.empty-actions {
  display: flex;
  flex-wrap: wrap;
  justify-content: center;
  gap: 0.6rem;
}

.login-gate {
  width: min(100%, 28rem);
  margin: 2rem auto;
  padding: 2.5rem 1.75rem;
}

.login-cta,
.retry-btn {
  min-height: var(--ui-control-height, 2.25rem);
  padding: 0.45rem 1.25rem;
}

.inline-banner {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 1rem;
  padding: 0.65rem 1rem;
  border-radius: var(--radius-md, 12px);
  background: var(--danger-soft);
  font-size: var(--text-meta, 0.8125rem);
  color: var(--danger);
}

.retry-inline {
  min-height: 2.25rem;
  padding: 0 0.75rem;
  font-size: var(--text-micro, 0.75rem);
  flex-shrink: 0;
}

.history-groups {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 1.85rem;
  min-width: 0;
}

.history-group {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 0.9rem;
  min-width: 0;
}

.group-heading {
  margin: 0;
  display: inline-flex;
  align-items: baseline;
  gap: 0.45rem;
  font-size: var(--text-meta, 0.8125rem);
  font-weight: 600;
  color: var(--muted);
  letter-spacing: 0.01em;
}

.group-count {
  font-size: var(--text-micro, 0.75rem);
  font-weight: 450;
  color: var(--ink-tertiary);
  font-variant-numeric: tabular-nums;
}

.cloud-history-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(13.5rem, 1fr));
  gap: 1.75rem 1.25rem;
  min-width: 0;
  contain: style;
}

.history-skeleton {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 0.6rem;
  min-width: 0;
  align-content: start;
}

.position-meta,
.watched-time,
.meta-dot {
  font-size: var(--text-micro, 0.75rem);
  color: var(--muted);
  font-variant-numeric: tabular-nums;
}

.cloud-history-grid > :deep(.video-tile.is-removing),
.live-history-card.is-removing {
  opacity: 0.42;
  pointer-events: none;
}

/* Live History Card (Design System v3.0 — pure cover + quiet status dot, 100% VideoTile rhythm parity) */
.live-history-card {
  position: relative;
  min-width: 0;
  display: flex;
  flex-direction: column;
  cursor: pointer;
  contain: style;
  transition: opacity var(--motion-duration) var(--motion-easing);
}

.live-history-card:active {
  opacity: 0.88;
}

.live-cover-btn {
  display: block;
  width: 100%;
  min-height: 0;
  padding: 0;
  border: 0;
  background: transparent;
  border-radius: 0;
  cursor: pointer;
}

.live-cover {
  position: relative;
  display: block;
  width: 100%;
  aspect-ratio: 16 / 9;
  overflow: hidden;
  border-radius: var(--radius-md, 12px);
  background: var(--surface-2);
  contain: layout paint;
}

.live-cover::after {
  content: '';
  position: absolute;
  inset: 0;
  z-index: 2;
  border-radius: inherit;
  box-shadow: inset 0 0 0 1px var(--border-inner);
  pointer-events: none;
}

.live-caption {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 0.25rem;
  padding: 0.625rem 0 0;
  min-width: 0;
}

.live-caption-head {
  display: grid;
  grid-template-columns: minmax(0, 1fr) auto;
  align-items: start;
  gap: 0.25rem;
  min-width: 0;
}

.live-title-btn {
  display: block;
  width: 100%;
  min-height: 0;
  padding: 0;
  border: 0;
  border-radius: 0;
  background: transparent;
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
  line-height: 1.45;
  color: var(--ink);
}

.live-menu-wrap {
  flex-shrink: 0;
}

.live-menu-wrap :deep(.ui-icon-button) {
  width: 1.875rem;
  height: 1.875rem;
  min-width: 1.875rem;
  min-height: 1.875rem;
  margin: -0.25rem -0.25rem 0 0;
  padding: 0;
  border-radius: var(--radius-pill, 999px);
  color: var(--muted);
}

.live-menu-icon {
  width: 1rem;
  height: 1rem;
}

@media (hover: hover) and (pointer: fine) {
  .live-history-card:hover .live-cover :deep(img) {
    transform: scale(1.02);
  }

  .live-menu-wrap :deep(.ui-icon-button) {
    opacity: 0;
  }

  .live-history-card:hover .live-menu-wrap :deep(.ui-icon-button),
  .live-history-card:focus-within .live-menu-wrap :deep(.ui-icon-button),
  .live-menu-wrap :deep(.ui-icon-button[aria-expanded='true']) {
    opacity: 0.85;
  }

  .live-menu-wrap :deep(.ui-icon-button:hover),
  .live-menu-wrap :deep(.ui-icon-button[aria-expanded='true']) {
    opacity: 1;
  }
}

.live-meta-row {
  display: flex;
  align-items: center;
  gap: 0.35rem;
  min-width: 0;
  font-size: var(--text-meta, 0.8125rem);
  color: var(--muted);
  line-height: 1.4;
}

.live-status {
  display: inline-flex;
  align-items: center;
  gap: 0.3rem;
  flex-shrink: 0;
  white-space: nowrap;
  color: var(--muted);
}

.live-status.is-live {
  color: var(--ink);
  font-weight: 500;
}

.live-dot {
  width: 0.375rem;
  height: 0.375rem;
  border-radius: var(--radius-pill, 999px);
  background: var(--border-strong);
  flex-shrink: 0;
}

.live-status.is-live .live-dot {
  background: var(--live);
}

.live-author {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.live-time-row {
  display: flex;
  align-items: center;
  gap: 0.35rem;
  min-width: 0;
}

.infinite-sentinel {
  height: 1px;
  width: 100%;
  pointer-events: none;
}

.feed-loading {
  display: flex;
  align-items: center;
  justify-content: center;
  height: 2rem;
  padding: 0.5rem 0;
}

.feed-spinner {
  width: 0.875rem;
  height: 0.875rem;
  border-width: 1.5px;
  color: var(--muted);
  opacity: 0.75;
}

.feed-end {
  text-align: center;
  padding: 1.25rem 0 0.5rem;
  font-size: var(--text-micro, 0.75rem);
  color: var(--muted);
}

.clear-dialog-body {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 1rem;
  min-width: 0;
}

.clear-dialog-copy {
  margin: 0;
  font-size: var(--text-body, 0.875rem);
  line-height: 1.6;
  color: var(--muted);
}

.clear-dialog-actions {
  display: flex;
  align-items: center;
  justify-content: flex-end;
  gap: 0.65rem;
  margin-top: 0.25rem;
}

@media (max-width: 750px) {
  .cloud-toolbar {
    grid-template-columns: minmax(0, 1fr) auto;
    grid-template-areas:
      'tabs more'
      'search search';
    gap: 0.625rem 0.5rem;
  }

  .server-search-field {
    height: 2.5rem;
  }
}

@media (max-width: 600px) {
  .cloud-history-content {
    gap: 1rem;
  }

  .login-cta,
  .retry-btn,
  .retry-inline {
    min-height: 2.65rem;
  }

  .cloud-history-grid {
    grid-template-columns: minmax(0, 1fr);
    gap: 1.15rem;
  }

  .history-skeleton {
    grid-template-columns: 7.5rem minmax(0, 1fr);
    gap: 0.75rem;
    align-items: start;
  }

  .live-history-card {
    display: grid;
    grid-template-columns: 7.5rem minmax(0, 1fr);
    gap: 0.75rem;
    align-items: start;
  }

  .live-cover {
    border-radius: 8px;
  }

  .live-caption {
    padding-top: 0.05rem;
    gap: 0.25rem;
  }

  .live-title-btn strong {
    font-size: 0.84rem;
    line-height: 1.42;
  }

  .live-meta-row {
    font-size: var(--text-micro, 0.75rem);
  }

  .live-menu-wrap :deep(.ui-icon-button) {
    opacity: 0.78;
    width: 2.75rem;
    height: 2.75rem;
    min-width: 2.75rem;
    min-height: 2.75rem;
    margin: -0.625rem -0.5rem -0.5rem 0;
  }
}

@media (max-width: 360px) {
  .filter-tabs {
    gap: 0.15rem;
  }

  .filter-tab {
    padding: 0 0.5rem;
    font-size: 0.75rem;
  }

  .live-history-card {
    grid-template-columns: 6.5rem minmax(0, 1fr);
    gap: 0.625rem;
  }
}

@media (hover: none), (pointer: coarse) {
  .live-menu-wrap :deep(.ui-icon-button) {
    opacity: 0.78;
    width: 2.75rem;
    height: 2.75rem;
    min-width: 2.75rem;
    min-height: 2.75rem;
    margin: -0.625rem -0.5rem -0.5rem 0;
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

  .live-history-card:hover .live-cover :deep(img) {
    transform: none;
  }
}
</style>
