<script setup lang="ts">
import { computed, nextTick, onActivated, onBeforeUnmount, onDeactivated, onMounted, reactive, ref, watch } from 'vue'
import { ArrowRight, ArrowUpRight, Clock, Flame, Link2, RotateCcw, Search, Tv, X } from '@lucide/vue'
import VideoTile from '@/components/media/VideoTile.vue'
import { EditorialTabs, UiButton, UiIconButton, UiSkeleton, UiSpinner, UiTextField } from '@/components/ui'
import { useInfiniteScroll } from '@/composables/useInfiniteScroll'
import SearchLiveCard from '@/pages/search/components/SearchLiveCard.vue'
import SearchPgcCard from '@/pages/search/components/SearchPgcCard.vue'
import SearchUserCard from '@/pages/search/components/SearchUserCard.vue'
import type { SearchPageViewModel } from '@/pages/search/types'
import { SEARCH_VIDEO_TIDS, type SearchDuration, type SearchOrder, type SearchPubtimeRange, type SearchTab, type SearchTid, type SearchUserOrder, type SearchUserType } from '@/types/app'
import { parseBilibiliLiveInput, parseBilibiliShortLinkInput } from '@/utils/bilibiliUrl'
import { scrollElementWithinContainer } from '@/utils/scrollSurface'

const SEARCH_TABS = [
  { value: 'video', label: '视频' },
  { value: 'bangumi', label: '番剧' },
  { value: 'ft', label: '影视' },
  { value: 'live', label: '直播' },
  { value: 'user', label: 'UP 主' },
]

const SORT_OPTIONS: ReadonlyArray<{ value: SearchOrder; label: string }> = [
  { value: 'totalrank', label: '综合' },
  { value: 'click', label: '最多播放' },
  { value: 'pubdate', label: '最新发布' },
  { value: 'dm', label: '最多弹幕' },
  { value: 'stow', label: '最多收藏' },
]

const DURATION_OPTIONS: ReadonlyArray<{ value: SearchDuration; label: string }> = [
  { value: 0, label: '全部' },
  { value: 1, label: '10分钟内' },
  { value: 2, label: '10-30分钟' },
  { value: 3, label: '30-60分钟' },
  { value: 4, label: '60分钟以上' },
]

const PUBTIME_OPTIONS: ReadonlyArray<{ value: SearchPubtimeRange; label: string }> = [
  { value: 'all', label: '全部时间' },
  { value: '1d', label: '一天内' },
  { value: '7d', label: '一周内' },
  { value: '180d', label: '半年内' },
]

const USER_ORDER_OPTIONS: ReadonlyArray<{ value: SearchUserOrder; label: string }> = [
  { value: 'default', label: '默认排序' },
  { value: 'fans', label: '粉丝数最多' },
  { value: 'level', label: '等级最高' },
]

const BASE_USER_TYPE_OPTIONS: ReadonlyArray<{ value: SearchUserType; label: string }> = [
  { value: 0, label: '全部' },
  { value: 1, label: 'UP 主' },
  { value: 3, label: '认证用户' },
]

const props = defineProps<{
  model: SearchPageViewModel
  loadMoreHandler?: () => Promise<void> | void
}>()

const emit = defineEmits<{
  queryChange: [value: string]
  clearQuery: []
  submit: []
  tabChange: [tab: SearchTab]
  orderChange: [order: SearchOrder]
  durationChange: [duration: SearchDuration]
  pubtimeChange: [range: SearchPubtimeRange]
  tidChange: [tid: SearchTid]
  resetFilters: []
  userOrderChange: [order: SearchUserOrder]
  userTypeChange: [userType: SearchUserType]
  resetUserFilters: []
  openVideo: [videoId: string]
  openPgc: [seasonId: number]
  openLiveRoom: [roomId: number]
  openQuickJump: []
  openLiveJump: []
  resolveShortLink: []
  openSpace: [mid: string]
  toggleFollowUser: [mid: string]
  goLogin: []
  retry: []
  loadMore: []
  selectKeyword: [keyword: string]
  removeHistory: [keyword: string]
  clearHistory: []
  focusInput: []
  dismissSuggestions: []
  moveSuggestion: [delta: 1 | -1]
}>()

const activeStatus = computed(() => {
  if (props.model.activeTab === 'user') return props.model.userStatus
  if (props.model.activeTab === 'bangumi') return props.model.bangumiStatus
  if (props.model.activeTab === 'ft') return props.model.ftStatus
  if (props.model.activeTab === 'live') return props.model.liveStatus
  return props.model.status
})

const isIdle = computed(() => activeStatus.value === 'idle')
const userTypeOptions = computed<ReadonlyArray<{ value: SearchUserType; label: string }>>(() =>
  props.model.userType === 2
    ? [
        BASE_USER_TYPE_OPTIONS[0]!,
        BASE_USER_TYPE_OPTIONS[1]!,
        { value: 2, label: '普通用户' },
        BASE_USER_TYPE_OPTIONS[2]!,
      ]
    : BASE_USER_TYPE_OPTIONS,
)

type FilterRailKey = 'sort' | 'duration' | 'pubtime' | 'tid' | 'userOrder' | 'userType'
const ALL_RAIL_KEYS: ReadonlyArray<FilterRailKey> = ['sort', 'duration', 'pubtime', 'tid', 'userOrder', 'userType']

const RAIL_FADE_GUARD_PX = 24
const suggestPanelRef = ref<HTMLElement | null>(null)
const sortRailRef = ref<HTMLElement | null>(null)
const durationRailRef = ref<HTMLElement | null>(null)
const pubtimeRailRef = ref<HTMLElement | null>(null)
const tidRailRef = ref<HTMLElement | null>(null)
const userOrderRailRef = ref<HTMLElement | null>(null)
const userTypeRailRef = ref<HTMLElement | null>(null)

const railFades = reactive<Record<FilterRailKey, { left: boolean; right: boolean }>>({
  sort: { left: false, right: false },
  duration: { left: false, right: false },
  pubtime: { left: false, right: false },
  tid: { left: false, right: false },
  userOrder: { left: false, right: false },
  userType: { left: false, right: false },
})

function getRailElement(key: FilterRailKey): HTMLElement | null {
  switch (key) {
    case 'sort': return sortRailRef.value
    case 'duration': return durationRailRef.value
    case 'pubtime': return pubtimeRailRef.value
    case 'tid': return tidRailRef.value
    case 'userOrder': return userOrderRailRef.value
    case 'userType': return userTypeRailRef.value
  }
}

function updateRailFade(key: FilterRailKey) {
  const rail = getRailElement(key)
  const fade = railFades[key]
  if (!rail) {
    fade.left = false
    fade.right = false
    return
  }
  const hasLeft = rail.scrollLeft > 1
  const hasRight = rail.scrollLeft + rail.clientWidth < rail.scrollWidth - 1
  if (fade.left !== hasLeft) fade.left = hasLeft
  if (fade.right !== hasRight) fade.right = hasRight
}

function updateAllRailFades() {
  for (const key of ALL_RAIL_KEYS) {
    updateRailFade(key)
  }
}

function scrollActiveRailPillIntoView(rail: HTMLElement | null, isDefault: boolean, key?: FilterRailKey) {
  if (!rail) {
    if (key) updateRailFade(key)
    return
  }
  if (isDefault) {
    if (rail.scrollLeft > 0) {
      rail.scrollLeft = 0
    }
    if (key) updateRailFade(key)
    return
  }
  const activePill = rail.querySelector<HTMLElement>('.filter-pill.active')
  if (!activePill) {
    if (key) updateRailFade(key)
    return
  }
  const maxScroll = Math.max(0, rail.scrollWidth - rail.clientWidth)
  if (maxScroll <= 0) {
    if (key) updateRailFade(key)
    return
  }

  const railRect = rail.getBoundingClientRect()
  const pillRect = activePill.getBoundingClientRect()
  const hasLayoutRects = pillRect.width > 0 && railRect.width > 0
  const pillLeft = hasLayoutRects
    ? pillRect.left - railRect.left + rail.scrollLeft
    : activePill.offsetLeft
  const pillWidth = hasLayoutRects ? pillRect.width : activePill.offsetWidth
  if (pillWidth <= 0) {
    if (key) updateRailFade(key)
    return
  }
  const pillRight = pillLeft + pillWidth

  // Center active pill horizontally and guarantee >= 24px clearance from the right fade mask
  // using direct rail.scrollLeft mutation (zero vertical viewport jump).
  const centeredLeft = pillLeft - (rail.clientWidth - pillWidth) / 2
  const minLeftForRightFade = pillRight + RAIL_FADE_GUARD_PX - rail.clientWidth
  const desiredLeft = Math.min(pillLeft, Math.max(centeredLeft, minLeftForRightFade))
  rail.scrollLeft = Math.round(Math.max(0, Math.min(maxScroll, desiredLeft)))
  if (key) updateRailFade(key)
}

function scrollActiveVideoRailsIntoView() {
  void nextTick(() => {
    scrollActiveRailPillIntoView(sortRailRef.value, props.model.order === 'totalrank', 'sort')
    scrollActiveRailPillIntoView(durationRailRef.value, props.model.duration === 0, 'duration')
    scrollActiveRailPillIntoView(pubtimeRailRef.value, props.model.pubtimeRange === 'all', 'pubtime')
    scrollActiveRailPillIntoView(tidRailRef.value, props.model.tid === 0, 'tid')
  })
}

function scrollActiveUserPillsIntoView() {
  void nextTick(() => {
    scrollActiveRailPillIntoView(userOrderRailRef.value, props.model.userOrder === 'default', 'userOrder')
    scrollActiveRailPillIntoView(userTypeRailRef.value, props.model.userType === 0, 'userType')
  })
}

function syncActiveRails() {
  if (!isIdle.value && props.model.activeTab === 'video') {
    scrollActiveVideoRailsIntoView()
  } else if (!isIdle.value && props.model.activeTab === 'user') {
    scrollActiveUserPillsIntoView()
  } else {
    void nextTick(updateAllRailFades)
  }
}

let railResizeObserver: ResizeObserver | null = null
let resizeBound = false

function disconnectRailObserver() {
  if (railResizeObserver) {
    railResizeObserver.disconnect()
    railResizeObserver = null
  }
}

function observeMountedRails() {
  disconnectRailObserver()
  if (typeof ResizeObserver === 'undefined') return
  const mounted = ALL_RAIL_KEYS.map(getRailElement).filter((el): el is HTMLElement => Boolean(el))
  if (!mounted.length) return
  railResizeObserver = new ResizeObserver(() => {
    updateAllRailFades()
  })
  for (const el of mounted) {
    railResizeObserver.observe(el)
  }
}

function bindRailListeners() {
  if (!resizeBound && typeof window !== 'undefined') {
    window.addEventListener('resize', updateAllRailFades, { passive: true })
    resizeBound = true
  }
  observeMountedRails()
  syncActiveRails()
}

function unbindRailListeners() {
  if (resizeBound && typeof window !== 'undefined') {
    window.removeEventListener('resize', updateAllRailFades)
    resizeBound = false
  }
  disconnectRailObserver()
}

onMounted(bindRailListeners)
onActivated(bindRailListeners)
onDeactivated(unbindRailListeners)
onBeforeUnmount(unbindRailListeners)

watch(
  [sortRailRef, durationRailRef, pubtimeRailRef, tidRailRef, userOrderRailRef, userTypeRailRef] as const,
  () => {
    observeMountedRails()
    void nextTick(updateAllRailFades)
  },
)

watch(
  [
    () => props.model.order,
    () => props.model.duration,
    () => props.model.pubtimeRange,
    () => props.model.tid,
    () => props.model.activeTab,
    () => isIdle.value,
  ] as const,
  ([, , , , tab, idle]) => {
    if (!idle && tab === 'video') {
      scrollActiveVideoRailsIntoView()
    }
  },
)

watch(
  [
    () => props.model.userOrder,
    () => props.model.userType,
    () => props.model.activeTab,
    () => isIdle.value,
  ] as const,
  ([, , tab, idle]) => {
    if (!idle && tab === 'user') {
      scrollActiveUserPillsIntoView()
    }
  },
)
const showDiscovery = computed(() => Boolean(props.model.showSearchDiscovery))
const showTypeTabs = computed(() => !isIdle.value || props.model.query.trim().length > 0)

const activeHasMore = computed(() => {
  if (props.model.activeTab === 'user') return props.model.userHasMore
  if (props.model.activeTab === 'bangumi') return props.model.bangumiHasMore
  if (props.model.activeTab === 'ft') return props.model.ftHasMore
  if (props.model.activeTab === 'live') return props.model.liveHasMore
  return props.model.hasMore
})

const activePgcState = computed(() => {
  if (props.model.activeTab === 'ft') {
    return {
      kindLabel: '影视',
      status: props.model.ftStatus,
      items: props.model.ftItems,
      totalLabel: props.model.ftTotalLabel,
      hasMore: props.model.ftHasMore,
      canRetry: props.model.ftCanRetry,
    }
  }
  return {
    kindLabel: '番剧',
    status: props.model.bangumiStatus,
    items: props.model.bangumiItems,
    totalLabel: props.model.bangumiTotalLabel,
    hasMore: props.model.bangumiHasMore,
    canRetry: props.model.bangumiCanRetry,
  }
})

const showSuggestions = computed(
  () => Boolean(
    props.model.suggestOpen
    && props.model.suggestions.length
    && !props.model.quickJump
    && !props.model.liveQuickJump
    && !props.model.shortLink
    && !parseBilibiliLiveInput(props.model.query)
    && !parseBilibiliShortLinkInput(props.model.query),
  ),
)

watch(
  [() => props.model.activeSuggestionIndex, showSuggestions] as const,
  ([idx, open]) => {
    if (!open || idx < 0) return
    void nextTick(() => {
      const panel = suggestPanelRef.value
      if (!panel) return
      const activeEl = panel.querySelector<HTMLElement>('.suggest-item.active')
      if (activeEl) {
        scrollElementWithinContainer(activeEl, panel, { block: 'nearest', paddingTop: 6, paddingBottom: 6 })
      }
    })
  },
)

const infinite = useInfiniteScroll({
  hasMore: () => activeHasMore.value && activeStatus.value !== 'error',
  loading: () => activeStatus.value === 'loading',
  async onLoadMore() {
    if (props.loadMoreHandler) {
      await props.loadMoreHandler()
    } else {
      emit('loadMore')
    }
  },
})

function onTabChange(value: string | number) {
  infinite.resetAutoFills()
  const next: SearchTab =
    value === 'bangumi' || value === 'ft' || value === 'live' || value === 'user' ? value : 'video'
  emit('tabChange', next)
}

function onKeydown(event: KeyboardEvent) {
  if (event.key === 'ArrowDown') {
    if (!showSuggestions.value) return
    event.preventDefault()
    emit('moveSuggestion', 1)
  } else if (event.key === 'ArrowUp') {
    if (!showSuggestions.value) return
    event.preventDefault()
    emit('moveSuggestion', -1)
  } else if (event.key === 'Escape') {
    emit('dismissSuggestions')
  }
}
</script>
<template>
  <section :class="['search-page', { idle: isIdle, 'idle-zen': isIdle && !showDiscovery }]" aria-label="搜索视频、番剧、影视与 UP 主">
    <div class="search-position">
      <form class="search-field" role="search" @submit.prevent="emit('submit')">
        <Search class="search-lead-icon" aria-hidden="true" />
        <UiTextField
          class="search-input"
          :model-value="model.query"
          type="search"
          aria-label="搜索关键词"
          placeholder="搜索视频、番剧、影视或粘贴链接"
          autocomplete="off"
          role="combobox"
          :aria-expanded="showSuggestions"
          aria-controls="search-suggest-list"
          @update:model-value="emit('queryChange', $event)"
          @focus="emit('focusInput')"
          @blur="emit('dismissSuggestions')"
          @keydown="onKeydown"
        />
        <UiIconButton
          v-if="model.query"
          class="clear-query-btn"
          aria-label="清空搜索词"
          @mousedown.prevent
          @click="emit('clearQuery')"
        >
          <X />
        </UiIconButton>
        <UiIconButton
          class="icon-button submit-btn"
          type="submit"
          aria-label="搜索"
          :disabled="activeStatus === 'loading' || Boolean(model.shortLinkResolving)"
          :aria-busy="activeStatus === 'loading' || Boolean(model.shortLinkResolving)"
        >
          <ArrowRight />
        </UiIconButton>
      </form>

      <button
        v-if="model.quickJump"
        type="button"
        class="quick-jump-row"
        data-testid="search-quick-jump"
        @click="emit('openQuickJump')"
      >
        <ArrowUpRight class="quick-jump-icon" aria-hidden="true" />
        <span class="quick-jump-label">{{ model.quickJump.label }}</span>
        <span class="quick-jump-hint">{{ model.quickJump.isUrl ? 'Enter 直达' : '点击直达' }}</span>
      </button>

      <button
        v-else-if="model.liveQuickJump"
        type="button"
        class="quick-jump-row"
        data-testid="search-live-jump"
        @click="emit('openLiveJump')"
      >
        <Tv class="quick-jump-icon is-muted" aria-hidden="true" />
        <span class="quick-jump-label">{{ model.liveQuickJump.label }}</span>
        <span class="quick-jump-hint">Enter 直达</span>
      </button>

      <div v-else-if="model.shortLink" class="short-link-block">
        <button
          type="button"
          class="quick-jump-row"
          data-testid="search-short-link-jump"
          :disabled="Boolean(model.shortLinkResolving)"
          :aria-busy="Boolean(model.shortLinkResolving)"
          @click="emit('resolveShortLink')"
        >
          <UiSpinner v-if="model.shortLinkResolving" class="quick-jump-spinner" />
          <Link2 v-else class="quick-jump-icon is-muted" aria-hidden="true" />
          <span class="quick-jump-label">
            {{ model.shortLinkResolving ? '正在解析 B 站短链…' : model.shortLink.label }}
          </span>
          <span class="quick-jump-hint">{{ model.shortLinkResolving ? '解析中' : 'Enter 直达' }}</span>
        </button>

        <div
          v-if="model.shortLinkError"
          class="quick-jump-error"
          role="alert"
          data-testid="search-short-link-error"
        >
          <span>{{ model.shortLinkError }}</span>
          <button
            v-if="model.shortLinkCanRetry"
            type="button"
            class="quick-jump-retry"
            data-testid="search-short-link-retry"
            @click="emit('resolveShortLink')"
          >
            重试
          </button>
        </div>
      </div>

      <div
        v-if="showSuggestions"
        id="search-suggest-list"
        ref="suggestPanelRef"
        class="suggest-panel"
        role="listbox"
        aria-label="搜索建议"
        data-scroll-surface="y"
        data-no-pull-refresh="true"
      >
        <button
          v-for="(item, index) in model.suggestions"
          :key="item"
          type="button"
          role="option"
          class="suggest-item"
          :class="{ active: index === model.activeSuggestionIndex }"
          :aria-selected="index === model.activeSuggestionIndex"
          @mousedown.prevent="emit('selectKeyword', item)"
        >
          <Search class="suggest-icon" aria-hidden="true" />
          <span>{{ item }}</span>
        </button>
      </div>

      <div v-if="showTypeTabs" class="search-type-row">
        <EditorialTabs
          class="search-type-tabs"
          borderless
          aria-label="搜索类型"
          :model-value="model.activeTab"
          :items="SEARCH_TABS"
          @change="onTabChange"
        />
      </div>
    </div>

    <div v-if="isIdle && showDiscovery" class="idle-discovery" data-testid="search-idle">
      <section v-if="model.searchHistory.length" class="discovery-block" aria-label="搜索历史">
        <div class="block-head">
          <h2><Clock class="head-icon" aria-hidden="true" /><span>搜索历史</span></h2>
          <UiButton class="text-button clear-history-btn" @click="emit('clearHistory')">清空</UiButton>
        </div>
        <div class="chip-list">
          <span v-for="term in model.searchHistory" :key="term" class="history-chip">
            <button type="button" class="chip-main" @click="emit('selectKeyword', term)">{{ term }}</button>
            <button type="button" class="chip-remove" :aria-label="`删除搜索历史 ${term}`" @click.stop="emit('removeHistory', term)">
              <X aria-hidden="true" />
            </button>
          </span>
        </div>
      </section>

      <section v-if="model.hotSearch.length" class="discovery-block" aria-label="热门搜索">
        <div class="block-head">
          <h2><Flame class="head-icon" aria-hidden="true" /><span>热门搜索</span></h2>
        </div>
        <div class="hot-list">
          <button
            v-for="(item, index) in model.hotSearch"
            :key="item.keyword"
            type="button"
            class="hot-chip"
            @click="emit('selectKeyword', item.keyword)"
          >
            <span class="hot-rank" :class="{ top: index < 3 }">{{ item.position || index + 1 }}</span>
            <span class="hot-label">{{ item.showName || item.keyword }}</span>
          </button>
        </div>
      </section>
    </div>

    <div v-else-if="!isIdle && model.activeTab === 'video'" class="search-content">
      <div class="filter-panel" aria-label="视频筛选">
        <div class="filter-row">
          <span class="filter-label">排序</span>
          <div
            ref="sortRailRef"
            class="filter-pills"
            :class="{ 'has-left-fade': railFades.sort.left, 'has-right-fade': railFades.sort.right }"
            role="group"
            aria-label="视频排序"
            data-scroll-surface="x"
            data-testid="search-sort-rail"
            data-no-pull-refresh="true"
            @scroll.passive="updateRailFade('sort')"
          >
            <button
              v-for="item in SORT_OPTIONS"
              :key="item.value"
              type="button"
              class="filter-pill"
              :class="{ active: model.order === item.value }"
              :aria-pressed="model.order === item.value"
              @click="emit('orderChange', item.value)"
            >{{ item.label }}</button>
          </div>
        </div>
        <div class="filter-row">
          <span class="filter-label">时长</span>
          <div
            ref="durationRailRef"
            class="filter-pills"
            :class="{ 'has-left-fade': railFades.duration.left, 'has-right-fade': railFades.duration.right }"
            role="group"
            aria-label="视频时长"
            data-scroll-surface="x"
            data-testid="search-duration-rail"
            data-no-pull-refresh="true"
            @scroll.passive="updateRailFade('duration')"
          >
            <button
              v-for="item in DURATION_OPTIONS"
              :key="item.value"
              type="button"
              class="filter-pill"
              :class="{ active: model.duration === item.value }"
              :aria-pressed="model.duration === item.value"
              @click="emit('durationChange', item.value)"
            >{{ item.label }}</button>
          </div>
        </div>
        <div class="filter-row">
          <span class="filter-label">时间</span>
          <div
            ref="pubtimeRailRef"
            class="filter-pills pubtime-pills"
            :class="{ 'has-left-fade': railFades.pubtime.left, 'has-right-fade': railFades.pubtime.right }"
            role="group"
            aria-label="发布时间"
            data-scroll-surface="x"
            data-testid="search-pubtime-rail"
            data-no-pull-refresh="true"
            @scroll.passive="updateRailFade('pubtime')"
          >
            <button
              v-for="item in PUBTIME_OPTIONS"
              :key="item.value"
              type="button"
              class="filter-pill"
              :class="{ active: model.pubtimeRange === item.value }"
              :aria-pressed="model.pubtimeRange === item.value"
              data-testid="search-pubtime-pill"
              :data-pubtime="item.value"
              @click="emit('pubtimeChange', item.value)"
            >{{ item.label }}</button>
          </div>
        </div>
        <div class="filter-row filter-row-tid">
          <span class="filter-label">分区</span>
          <div
            ref="tidRailRef"
            class="filter-pills tid-pills"
            :class="{ 'has-left-fade': railFades.tid.left, 'has-right-fade': railFades.tid.right }"
            role="group"
            aria-label="视频分区"
            data-scroll-surface="x"
            data-testid="search-tid-rail"
            data-no-pull-refresh="true"
            @scroll.passive="updateRailFade('tid')"
          >
            <button
              v-for="item in SEARCH_VIDEO_TIDS"
              :key="item.id"
              type="button"
              class="filter-pill"
              :class="{ active: model.tid === item.id }"
              :aria-pressed="model.tid === item.id"
              data-testid="search-tid-pill"
              :data-tid="item.id"
              @click="emit('tidChange', item.id)"
            >{{ item.label }}</button>
          </div>
          <UiButton
            v-if="model.hasActiveFilters"
            class="text-button reset-filter-btn"
            data-testid="search-reset-filters"
            @click="emit('resetFilters')"
          >
            <RotateCcw aria-hidden="true" />
            <span>重置筛选</span>
          </UiButton>
        </div>
      </div>

      <p class="search-status" role="status">{{ model.status === 'loading' ? '搜索中…' : model.status === 'error' && model.videos.length ? '暂时无法加载，请重试' : model.totalLabel }}</p>
      <div v-if="model.status === 'error' && !model.videos.length" class="empty-state" role="alert"><p>暂时无法加载搜索结果</p><UiButton v-if="model.canRetry" @click="emit('retry')">重试</UiButton></div>
      <div v-else-if="model.status === 'empty'" class="empty-state">
        <p>没有找到相关视频</p>
        <UiButton v-if="model.hasActiveFilters" @click="emit('resetFilters')">重置筛选条件</UiButton>
      </div>
      <div v-else class="results" aria-label="搜索结果" :aria-busy="model.status === 'loading'">
        <VideoTile
          v-for="video in model.videos"
          :key="video.videoId"
          :video="video"
          :play-count-label="video.playCountLabel"
          :author-id="video.authorId"
          @open="emit('openVideo', $event)"
        />
        <article v-for="index in model.status === 'loading' ? 6 : 0" :key="`pending-${index}`" class="result-skeleton">
          <UiSkeleton cover />
          <UiSkeleton :lines="2" />
        </article>
      </div>
      <div v-if="model.status === 'error' && model.videos.length && model.canRetry" class="load-error" role="alert">
        <span>加载失败</span>
        <button type="button" class="retry-inline" @click="emit('retry')">点击重试</button>
      </div>
      <div v-else-if="model.hasMore && model.status === 'loading' && model.videos.length" class="load-loading" role="status" aria-label="正在加载更多">
        <UiSpinner class="load-spinner" />
      </div>
      <div v-if="model.hasMore" :ref="infinite.setSentinel" class="infinite-sentinel" aria-hidden="true" data-testid="load-more-trigger" />
      <p v-else-if="model.videos.length" class="load-end">已浏览全部内容</p>
    </div>

    <div
      v-else-if="!isIdle && (model.activeTab === 'bangumi' || model.activeTab === 'ft')"
      class="search-content"
      :data-testid="`search-pgc-${model.activeTab}`"
    >
      <p class="search-status" role="status">
        {{
          activePgcState.status === 'loading'
            ? `搜索${activePgcState.kindLabel}中…`
            : activePgcState.status === 'error' && activePgcState.items.length
              ? `暂时无法加载更多${activePgcState.kindLabel}，请重试`
              : activePgcState.totalLabel
        }}
      </p>

      <div v-if="activePgcState.status === 'error' && !activePgcState.items.length" class="empty-state" role="alert">
        <p>暂时无法加载{{ activePgcState.kindLabel }}搜索结果</p>
        <UiButton v-if="activePgcState.canRetry" @click="emit('retry')">重试</UiButton>
      </div>
      <div v-else-if="activePgcState.status === 'empty'" class="empty-state">
        <p>没有找到相关{{ activePgcState.kindLabel }}</p>
      </div>
      <div
        v-else
        class="pgc-results"
        :aria-label="`${activePgcState.kindLabel}搜索结果`"
        :aria-busy="activePgcState.status === 'loading'"
      >
        <SearchPgcCard
          v-for="item in activePgcState.items"
          :key="item.seasonId"
          :item="item"
          @open="emit('openPgc', $event)"
        />
        <article
          v-for="index in activePgcState.status === 'loading' ? 4 : 0"
          :key="`pgc-pending-${index}`"
          class="pgc-skeleton"
        >
          <UiSkeleton class="pgc-poster-skeleton" />
          <div class="pgc-skeleton-lines">
            <UiSkeleton :lines="3" />
          </div>
        </article>
      </div>

      <div v-if="activePgcState.status === 'error' && activePgcState.items.length && activePgcState.canRetry" class="load-error" role="alert">
        <span>加载失败</span>
        <button type="button" class="retry-inline" @click="emit('retry')">点击重试</button>
      </div>
      <div v-else-if="activePgcState.hasMore && activePgcState.status === 'loading' && activePgcState.items.length" class="load-loading" role="status" aria-label="正在加载更多">
        <UiSpinner class="load-spinner" />
      </div>
      <div v-if="activePgcState.hasMore" :ref="infinite.setSentinel" class="infinite-sentinel" aria-hidden="true" data-testid="load-more-trigger" />
      <p v-else-if="activePgcState.items.length" class="load-end">已浏览全部内容</p>
    </div>

    <div v-else-if="!isIdle && model.activeTab === 'live'" class="search-content" data-testid="search-live-results">
      <p class="search-status" role="status">{{ model.liveStatus === 'loading' ? '搜索直播间中…' : model.liveStatus === 'error' && model.liveItems.length ? '暂时无法加载更多直播间，请重试' : model.liveTotalLabel }}</p>

      <div v-if="model.liveStatus === 'error' && !model.liveItems.length" class="empty-state" role="alert">
        <p>暂时无法加载直播搜索结果</p>
        <UiButton v-if="model.liveCanRetry" @click="emit('retry')">重试</UiButton>
      </div>
      <div v-else-if="model.liveStatus === 'empty' || (model.liveStatus === 'ready' && !model.liveItems.length && !model.liveHasMore)" class="empty-state">
        <p>没有找到相关直播间</p>
      </div>
      <div v-else class="results" aria-label="直播搜索结果" :aria-busy="model.liveStatus === 'loading'">
        <SearchLiveCard
          v-for="room in model.liveItems"
          :key="room.roomId"
          :room="room"
          @open="emit('openLiveRoom', $event)"
          @open-space="emit('openSpace', $event)"
        />
        <article v-for="index in model.liveStatus === 'loading' ? 8 : 0" :key="`live-pending-${index}`" class="result-skeleton">
          <UiSkeleton cover />
          <UiSkeleton :lines="2" />
        </article>
      </div>

      <div v-if="model.liveStatus === 'error' && model.liveItems.length && model.liveCanRetry" class="load-error" role="alert">
        <span>加载失败</span>
        <button type="button" class="retry-inline" @click="emit('retry')">点击重试</button>
      </div>
      <div v-else-if="model.liveHasMore && model.liveStatus === 'loading' && model.liveItems.length" class="load-loading" role="status" aria-label="正在加载更多">
        <UiSpinner class="load-spinner" />
      </div>
      <div v-if="model.liveHasMore" :ref="infinite.setSentinel" class="infinite-sentinel" aria-hidden="true" data-testid="load-more-trigger" />
      <p v-else-if="model.liveItems.length" class="load-end">已浏览全部内容</p>
    </div>

    <div v-else-if="!isIdle && model.activeTab === 'user'" class="search-content">
      <div class="filter-panel search-user-filters" aria-label="UP 主筛选" data-testid="search-user-filters">
        <div class="filter-row">
          <span class="filter-label">排序</span>
          <div
            ref="userOrderRailRef"
            class="filter-pills user-filter-pills"
            :class="{ 'has-left-fade': railFades.userOrder.left, 'has-right-fade': railFades.userOrder.right }"
            role="group"
            aria-label="UP 主排序"
            data-scroll-surface="x"
            data-testid="search-user-order-rail"
            data-no-pull-refresh="true"
            @scroll.passive="updateRailFade('userOrder')"
          >
            <button
              v-for="item in USER_ORDER_OPTIONS"
              :key="item.value"
              type="button"
              class="filter-pill"
              :class="{ active: model.userOrder === item.value }"
              :aria-pressed="model.userOrder === item.value"
              data-testid="search-user-order-pill"
              :data-user-order="item.value"
              @click="emit('userOrderChange', item.value)"
            >{{ item.label }}</button>
          </div>
        </div>
        <div class="filter-row filter-row-user-type">
          <span class="filter-label">身份</span>
          <div
            ref="userTypeRailRef"
            class="filter-pills user-filter-pills"
            :class="{ 'has-left-fade': railFades.userType.left, 'has-right-fade': railFades.userType.right }"
            role="group"
            aria-label="UP 主身份"
            data-scroll-surface="x"
            data-testid="search-user-type-rail"
            data-no-pull-refresh="true"
            @scroll.passive="updateRailFade('userType')"
          >
            <button
              v-for="item in userTypeOptions"
              :key="item.value"
              type="button"
              class="filter-pill"
              :class="{ active: model.userType === item.value }"
              :aria-pressed="model.userType === item.value"
              data-testid="search-user-type-pill"
              :data-user-type="item.value"
              @click="emit('userTypeChange', item.value)"
            >{{ item.label }}</button>
          </div>
          <UiButton
            v-if="model.hasActiveUserFilters"
            class="text-button reset-filter-btn"
            data-testid="search-user-reset-btn"
            @click="emit('resetUserFilters')"
          >
            <RotateCcw aria-hidden="true" />
            <span>重置筛选</span>
          </UiButton>
        </div>
      </div>

      <div v-if="model.followError" class="inline-banner" role="alert">
        <span>{{ model.followError }}</span>
        <UiButton v-if="model.followRequiresLogin" class="text-button" @click="emit('goLogin')">去登录</UiButton>
      </div>

      <p class="search-status" role="status">{{ model.userStatus === 'loading' ? '搜索 UP 主中…' : model.userStatus === 'error' && model.users.length ? '暂时无法加载更多 UP 主，请重试' : model.userTotalLabel }}</p>

      <div v-if="model.userStatus === 'error' && !model.users.length" class="empty-state" role="alert">
        <p>暂时无法加载 UP 主搜索结果</p>
        <UiButton v-if="model.userCanRetry" @click="emit('retry')">重试</UiButton>
      </div>
      <div v-else-if="model.userStatus === 'empty'" class="empty-state">
        <p>{{ model.hasActiveUserFilters ? '当前筛选条件下没有找到相关 UP 主' : '没有找到相关 UP 主' }}</p>
        <UiButton v-if="model.hasActiveUserFilters" @click="emit('resetUserFilters')">重置筛选条件</UiButton>
      </div>
      <div v-else class="users-grid" aria-label="UP 主搜索结果" :aria-busy="model.userStatus === 'loading'">
        <SearchUserCard
          v-for="user in model.users"
          :key="user.mid"
          :user="user"
          :follow-pending="model.followPendingMid === user.mid"
          @open-space="emit('openSpace', $event)"
          @toggle-follow="emit('toggleFollowUser', $event)"
        />
        <article v-for="index in model.userStatus === 'loading' ? 6 : 0" :key="`user-pending-${index}`" class="user-skeleton">
          <UiSkeleton width="3rem" height="3rem" class="user-avatar-skeleton" />
          <div class="user-skeleton-lines"><UiSkeleton :lines="2" /></div>
        </article>
      </div>

      <div v-if="model.userStatus === 'error' && model.users.length && model.userCanRetry" class="load-error" role="alert">
        <span>加载失败</span>
        <button type="button" class="retry-inline" @click="emit('retry')">点击重试</button>
      </div>
      <div v-else-if="model.userHasMore && model.userStatus === 'loading' && model.users.length" class="load-loading" role="status" aria-label="正在加载更多">
        <UiSpinner class="load-spinner" />
      </div>
      <div v-if="model.userHasMore" :ref="infinite.setSentinel" class="infinite-sentinel" aria-hidden="true" data-testid="load-more-trigger" />
      <p v-else-if="model.users.length" class="load-end">已浏览全部内容</p>
    </div>
  </section>
</template>
<style scoped>
.search-page { position: relative; min-height: var(--page-height, calc(100svh - 10rem)); padding-top: 0; transition: padding-top var(--motion-duration) var(--motion-easing); }
.search-page.idle { padding-top: clamp(.75rem, 6vh, 3rem); }
.search-page.idle-zen { padding-top: clamp(4.5rem, 22vh, 10rem); }
.search-position { position: relative; z-index: 10; width: 100%; max-width: 40rem; min-width: 0; margin: 0 auto; display: grid; grid-template-columns: minmax(0, 1fr); gap: .75rem; }
.search-page.idle-zen .search-position { max-width: 36rem; }

.search-field {
  display: flex;
  align-items: center;
  gap: .5rem;
  width: 100%;
  min-height: 2.875rem;
  margin: 0;
  padding: .25rem .35rem .25rem 1.05rem;
  border-radius: var(--radius-pill, 999px);
  background: var(--surface-1, var(--surface));
  border: 1px solid var(--border-subtle, var(--line));
  box-shadow: var(--shadow-sm);
  transition:
    border-color var(--motion-duration) var(--motion-easing),
    background var(--motion-duration) var(--motion-easing),
    box-shadow var(--motion-duration) var(--motion-easing);
}
.search-field:focus-within {
  border-color: var(--border-strong, var(--focus));
  box-shadow: var(--shadow-sm), 0 0 0 3px var(--surface-2, var(--soft));
}

:root[data-appearance="dark"] .search-field {
  background: var(--surface-2, #1F2128);
}
:root[data-appearance="dark"] .search-field:focus-within {
  background: var(--surface-3, #272932);
  box-shadow: 0 0 0 3px rgba(255, 255, 255, .06);
}
@media (prefers-color-scheme: dark) {
  :root[data-appearance="system"] .search-field {
    background: var(--surface-2, #1F2128);
  }
  :root[data-appearance="system"] .search-field:focus-within {
    background: var(--surface-3, #272932);
    box-shadow: 0 0 0 3px rgba(255, 255, 255, .06);
  }
}

.search-lead-icon { width: 1.05rem; height: 1.05rem; color: var(--muted); flex-shrink: 0; }
.search-input,
.search-field :deep(input) {
  flex: 1;
  min-width: 0;
  width: 100%;
  min-height: 2.25rem;
  padding: .4rem .25rem;
  border: 0;
  border-radius: 0;
  outline: none;
  background: transparent;
  box-shadow: none;
  font-size: .92rem;
  color: var(--ink);
}
.search-input:focus,
.search-field :deep(input:focus) {
  border: 0;
  outline: none;
  box-shadow: none;
  background: transparent;
}
.search-input::-webkit-search-cancel-button,
.search-input::-webkit-search-decoration,
.search-field :deep(input::-webkit-search-cancel-button),
.search-field :deep(input::-webkit-search-decoration) {
  -webkit-appearance: none;
  appearance: none;
}

.clear-query-btn {
  width: 2.25rem;
  min-width: 2.25rem;
  min-height: 2.25rem;
  padding: 0;
  border-radius: 50%;
  color: var(--muted);
}
.clear-query-btn:hover { background: var(--surface-hover, var(--soft)); color: var(--ink); }
.clear-query-btn svg { width: .9rem; height: .9rem; }

.submit-btn {
  width: 2.25rem;
  min-width: 2.25rem;
  min-height: 2.25rem;
  padding: 0;
  border-radius: 50%;
  background: var(--surface-2, var(--soft));
  color: var(--ink);
}
.submit-btn:hover:not(:disabled) {
  background: var(--cta-bg, var(--ink));
  color: var(--cta-fg, var(--surface));
}
:root[data-appearance="dark"] .submit-btn {
  background: var(--surface-3, #272932);
}
@media (prefers-color-scheme: dark) {
  :root[data-appearance="system"] .submit-btn {
    background: var(--surface-3, #272932);
  }
}

.short-link-block {
  position: relative;
  z-index: 21;
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: .45rem;
  min-width: 0;
  max-width: 100%;
}

.quick-jump-row {
  position: relative;
  z-index: 21;
  display: flex;
  align-items: center;
  gap: .6rem;
  width: 100%;
  min-width: 0;
  max-width: 100%;
  overflow: hidden;
  min-height: 2.75rem;
  padding: .5rem .9rem;
  border: 1px solid var(--border-subtle, var(--line));
  border-radius: var(--radius-md, .75rem);
  background: var(--surface-1, var(--surface));
  box-shadow: var(--shadow-sm);
  color: var(--ink);
  font-size: .84rem;
  text-align: left;
  cursor: pointer;
  transition: background var(--motion-duration) var(--motion-easing), border-color var(--motion-duration) var(--motion-easing);
}
.quick-jump-row:hover:not(:disabled) {
  background: var(--surface-2, var(--soft));
  border-color: var(--border-strong, var(--line));
}
.quick-jump-row:active:not(:disabled) { opacity: .8; }
.quick-jump-row:disabled { opacity: .78; cursor: default; }
.quick-jump-icon { width: .95rem; height: .95rem; color: var(--accent, var(--ink)); flex-shrink: 0; }
.quick-jump-icon.is-muted { color: var(--ink-secondary, var(--muted)); }
.quick-jump-spinner { width: .875rem; height: .875rem; border-width: 1.5px; color: var(--muted); flex-shrink: 0; }
.quick-jump-label { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-weight: 550; }
.quick-jump-hint {
  padding: .15rem .55rem;
  border-radius: var(--radius-pill, 999px);
  background: var(--surface-2, var(--soft));
  font-size: .72rem;
  color: var(--muted);
  white-space: nowrap;
  flex-shrink: 0;
}

.quick-jump-error {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: .65rem;
  min-width: 0;
  max-width: 100%;
  overflow: hidden;
  padding: .55rem .85rem;
  border-radius: var(--radius-sm, 10px);
  background: var(--danger-soft);
  border: 1px solid color-mix(in srgb, var(--danger) 24%, transparent);
  color: var(--danger);
  font-size: var(--text-meta, .8125rem);
  line-height: 1.45;
}
.quick-jump-error > span {
  flex: 1 1 auto;
  min-width: 0;
  overflow-wrap: anywhere;
}
.quick-jump-retry {
  flex-shrink: 0;
  min-height: 2rem;
  padding: 0 .65rem;
  border: 1px solid color-mix(in srgb, var(--danger) 28%, transparent);
  border-radius: var(--radius-pill, 999px);
  background: transparent;
  color: var(--danger);
  font: inherit;
  font-size: var(--text-micro, .75rem);
  font-weight: 500;
  cursor: pointer;
}
.quick-jump-retry:hover { background: color-mix(in srgb, var(--danger) 10%, transparent); }

.search-type-row { display: flex; justify-content: flex-start; width: 100%; min-width: 0; }
.search-type-tabs { width: 100%; }
.search-type-tabs :deep(.editorial-tab) {
  padding: 0 .9rem;
  font-size: .85rem;
}

.suggest-panel {
  position: absolute;
  left: 0;
  right: 0;
  top: 3.35rem;
  z-index: 20;
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  align-content: start;
  gap: .15rem;
  max-height: min(22rem, calc(100dvh - 9.5rem - var(--bottom-chrome-offset, 0px)));
  overflow-y: auto;
  overflow-x: clip;
  overscroll-behavior: contain;
  padding: .375rem;
  background: var(--surface-3, var(--surface));
  border: 1px solid var(--border-subtle, var(--line));
  border-radius: var(--radius-lg, 1rem);
  box-shadow: var(--shadow-md);
}
.suggest-item {
  display: flex;
  align-items: center;
  justify-content: flex-start;
  gap: .65rem;
  width: 100%;
  min-width: 0;
  min-height: 2.5rem;
  padding: .45rem .75rem;
  border: 0;
  border-radius: var(--radius-sm, .5rem);
  background: transparent;
  color: var(--ink);
  font-size: .86rem;
  text-align: left;
  transition: background var(--motion-duration) var(--motion-easing);
}
.suggest-item span {
  flex: 1 1 auto;
  min-width: 0;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
.suggest-item:hover,
.suggest-item.active {
  background: var(--surface-hover, var(--soft));
}
.suggest-item:active:not(:disabled) { opacity: .78; }
.suggest-icon { width: .9rem; height: .9rem; color: var(--muted); flex-shrink: 0; }

.idle-discovery { width: 100%; max-width: 40rem; margin: 1.75rem auto 0; display: grid; gap: 1.75rem; }
.discovery-block { display: grid; gap: .75rem; }
.block-head { display: flex; align-items: center; justify-content: space-between; gap: 1rem; padding: 0 .15rem; }
.block-head h2 { display: inline-flex; align-items: center; gap: .4rem; font-size: .82rem; font-weight: 600; color: var(--muted); }
.head-icon { width: .9rem; height: .9rem; }
.clear-history-btn { min-height: 2.25rem; padding: .25rem .6rem; font-size: .78rem; }

.chip-list { display: flex; flex-wrap: wrap; gap: .5rem; }
.history-chip {
  display: inline-flex;
  align-items: center;
  max-width: 100%;
  border: 1px solid var(--border-subtle, var(--line));
  border-radius: var(--radius-pill, 999px);
  background: var(--surface-2, var(--soft));
  overflow: hidden;
  transition: background var(--motion-duration) var(--motion-easing), border-color var(--motion-duration) var(--motion-easing);
}
.history-chip:hover,
.history-chip:focus-within {
  border-color: var(--border-strong, var(--line));
  background: var(--surface-hover, var(--soft));
}
.chip-main {
  min-width: 0;
  min-height: 2.125rem;
  padding: .25rem .2rem .25rem .85rem;
  border: 0;
  border-radius: 0;
  background: transparent;
  color: var(--ink);
  font-size: .82rem;
  max-width: 14rem;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.chip-main:hover { background: transparent; }
.chip-main:active:not(:disabled) { opacity: .78; }
.chip-remove {
  display: grid;
  place-items: center;
  min-height: 2.125rem;
  min-width: 2rem;
  width: 2rem;
  padding: 0;
  border: 0;
  border-radius: 50%;
  background: transparent;
  color: var(--muted);
}
.chip-remove:hover { color: var(--ink); background: transparent; }
.chip-remove:active:not(:disabled) { opacity: .78; }
.chip-remove svg { width: .8rem; height: .8rem; }

.hot-list {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: .15rem .5rem;
  padding: .5rem;
  border-radius: var(--radius-lg, 1rem);
  background: var(--surface-1, var(--surface));
  border: 1px solid var(--border-subtle, var(--line));
  box-shadow: var(--shadow-sm);
}
.hot-chip {
  display: flex;
  align-items: center;
  justify-content: flex-start;
  gap: .65rem;
  width: 100%;
  min-height: 2.625rem;
  padding: .45rem .65rem;
  border: 0;
  border-radius: var(--radius-sm, .5rem);
  background: transparent;
  color: var(--ink);
  font-size: .84rem;
  text-align: left;
  transition: background var(--motion-duration) var(--motion-easing);
}
.hot-chip:hover { background: var(--surface-hover, var(--soft)); }
.hot-chip:active:not(:disabled) { opacity: .78; }
.hot-rank { width: 1.25rem; flex-shrink: 0; text-align: center; font-size: .78rem; font-weight: 500; font-variant-numeric: tabular-nums; color: var(--muted-2, var(--muted)); }
.hot-rank.top { color: var(--accent, var(--ink)); font-weight: 700; }
.hot-label { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }

.search-content {
  margin-top: 1.25rem;
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: .85rem;
  min-width: 0;
}

.filter-panel {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: .45rem;
  padding: .65rem .85rem;
  border-radius: var(--radius-md, .75rem);
  background: var(--surface-1, var(--surface));
  border: 1px solid var(--border-subtle, var(--line));
  box-shadow: var(--shadow-sm);
  min-width: 0;
}
.filter-row { display: flex; align-items: center; gap: .65rem; min-width: 0; }
.filter-label { font-size: .76rem; font-weight: 500; color: var(--muted); flex-shrink: 0; width: 2.25rem; }
.filter-pills {
  display: flex;
  align-items: center;
  gap: .25rem;
  flex: 1;
  min-width: 0;
  max-width: 100%;
  overflow-x: auto;
  overflow-y: clip;
  overscroll-behavior-x: contain;
  scrollbar-width: none;
}
.filter-pills::-webkit-scrollbar { display: none; }
.filter-pills.has-right-fade {
  -webkit-mask-image: linear-gradient(to right, #000 0, #000 calc(100% - 1.5rem), transparent 100%);
  mask-image: linear-gradient(to right, #000 0, #000 calc(100% - 1.5rem), transparent 100%);
}
.filter-pills.has-left-fade {
  -webkit-mask-image: linear-gradient(to right, transparent 0, #000 1.5rem, #000 100%);
  mask-image: linear-gradient(to right, transparent 0, #000 1.5rem, #000 100%);
}
.filter-pills.has-left-fade.has-right-fade {
  -webkit-mask-image: linear-gradient(to right, transparent 0, #000 1.25rem, #000 calc(100% - 1.25rem), transparent 100%);
  mask-image: linear-gradient(to right, transparent 0, #000 1.25rem, #000 calc(100% - 1.25rem), transparent 100%);
}
.filter-pill {
  min-height: 2rem;
  padding: 0 .75rem;
  border: 0;
  border-radius: var(--radius-pill, 999px);
  background: transparent;
  color: var(--muted);
  font-size: .8rem;
  font-weight: 500;
  white-space: nowrap;
  flex-shrink: 0;
  transition:
    color var(--motion-duration) var(--motion-easing),
    background var(--motion-duration) var(--motion-easing),
    box-shadow var(--motion-duration) var(--motion-easing),
    opacity var(--motion-duration) var(--motion-easing);
}
.filter-pill:hover { background: var(--surface-hover, var(--soft)); color: var(--ink); }
.filter-pill:active:not(:disabled) { opacity: .78; }
.filter-pill.active {
  background: var(--surface-2, var(--soft));
  color: var(--ink);
  font-weight: 600;
}
:root[data-appearance="dark"] .filter-pill.active {
  background: var(--surface-3, #272932);
  box-shadow: inset 0 0 0 1px var(--border-subtle);
}
@media (prefers-color-scheme: dark) {
  :root[data-appearance="system"] .filter-pill.active {
    background: var(--surface-3, #272932);
    box-shadow: inset 0 0 0 1px var(--border-subtle);
  }
}

.reset-filter-btn { flex-shrink: 0; min-height: 2rem; padding: .25rem .6rem; font-size: .76rem; white-space: nowrap; }
.reset-filter-btn svg { width: .82rem; height: .82rem; }

.inline-banner {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 1rem;
  padding: .65rem 1rem;
  border-radius: var(--radius-md, .75rem);
  background: var(--surface-1, var(--soft));
  border: 1px solid var(--border-subtle, var(--line));
  font-size: .82rem;
  color: var(--muted);
}

.search-status { min-height: 1.5rem; margin: 0; padding: 0 .2rem; font-size: .78rem; color: var(--muted); font-variant-numeric: tabular-nums; }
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

.result-skeleton { display: grid; gap: .625rem; min-width: 0; align-content: start; }
.results { display: grid; grid-template-columns: repeat(auto-fill, minmax(15.5rem, 1fr)); gap: 1.5rem 1.125rem; contain: style; }

.pgc-results {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: .95rem;
  contain: style;
}
.pgc-skeleton {
  display: grid;
  grid-template-columns: 5.5rem minmax(0, 1fr);
  align-items: start;
  gap: .95rem;
  padding: .85rem;
  border-radius: var(--radius-md, 12px);
  background: var(--surface-1);
  border: 1px solid var(--border-subtle);
  box-shadow: var(--shadow-sm);
}
.pgc-poster-skeleton {
  width: 100%;
  aspect-ratio: 3 / 4;
  border-radius: var(--radius-sm, 10px);
}
.pgc-skeleton-lines {
  min-width: 0;
  padding-top: .15rem;
}

.users-grid { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: .75rem; contain: style; }
.user-skeleton {
  display: flex;
  align-items: center;
  gap: .85rem;
  padding: .95rem 1.05rem;
  border-radius: var(--radius-md, .75rem);
  background: var(--surface-1, var(--surface));
  border: 1px solid var(--border-subtle, var(--line));
}
.user-avatar-skeleton { border-radius: 50%; overflow: hidden; flex-shrink: 0; }
.user-skeleton-lines { flex: 1; min-width: 0; }

.infinite-sentinel { height: 1px; width: 100%; pointer-events: none; }
.load-loading { display: flex; align-items: center; justify-content: center; height: 2rem; padding: .5rem 0; }
.load-spinner { width: .875rem; height: .875rem; border-width: 1.5px; color: var(--muted); opacity: .75; }
.load-error { display: flex; align-items: center; justify-content: center; gap: .5rem; min-height: 2.75rem; font-size: .8rem; color: var(--muted); }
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
.load-end { padding: 1.5rem 0 .5rem; color: var(--muted-2, var(--muted)); font-size: .75rem; text-align: center; }

@media (max-width: 1023px) {
  .pgc-results {
    grid-template-columns: repeat(auto-fill, minmax(21rem, 1fr));
    gap: .85rem;
  }
}
@media (max-width: 719px) {
  .users-grid { grid-template-columns: 1fr; }
}
@media (max-width: 680px) {
  .pgc-results {
    grid-template-columns: 1fr;
    gap: .75rem;
  }
}
@media (max-width: 600px) {
  .search-page.idle { padding-top: .5rem; }
  .search-page.idle-zen { padding-top: clamp(3rem, 18vh, 7rem); }
  .search-type-tabs { width: 100%; }
  .clear-history-btn { min-height: 2.5rem; }
  .chip-remove { min-width: 2.5rem; width: 2.5rem; min-height: 2.5rem; }
  .chip-main { min-height: 2.5rem; }
  .hot-list { grid-template-columns: 1fr; padding: .35rem; }
  .filter-panel { padding: .6rem .7rem; }
  .filter-pill { min-height: 2.25rem; }
  .results { grid-template-columns: 1fr; gap: 1rem; }
  .result-skeleton { grid-template-columns: 7.5rem minmax(0, 1fr); gap: .75rem; align-items: start; }
  .search-input,
  .search-field :deep(input) { font-size: 1rem; }
  .retry-inline { min-height: 2.75rem; }
}
@media (max-width: 600px), (pointer: coarse) {
  .search-user-filters .filter-pill {
    min-height: 2.75rem;
  }
  .search-user-filters .reset-filter-btn {
    min-height: 2.75rem;
  }
}
@media (max-width: 480px) {
  .filter-row-tid {
    flex-wrap: wrap;
  }
  .filter-row-tid .tid-pills {
    flex: 1 1 calc(100% - 2.9rem);
  }
  .filter-row-tid .reset-filter-btn {
    margin-left: 2.9rem;
  }
}
@media (max-width: 420px) {
  .filter-row-user-type {
    flex-wrap: wrap;
  }
  .filter-row-user-type .user-filter-pills {
    flex: 1 1 calc(100% - 2.9rem);
  }
  .filter-row-user-type .reset-filter-btn {
    margin-left: 2.9rem;
  }
  .search-type-row :deep(.editorial-tabs.is-pill) {
    width: 100%;
    gap: .15rem;
  }
  .search-type-row :deep(.editorial-tabs.is-pill .editorial-tab) {
    flex: 1 1 auto;
    min-width: max-content;
    padding: 0 .5rem;
    font-size: .78rem;
    min-height: 2.375rem;
  }
  .pgc-skeleton {
    grid-template-columns: 4.5rem minmax(0, 1fr);
    gap: .75rem;
    padding: .7rem;
  }
}
@media (max-width: 360px) {
  .search-type-row :deep(.editorial-tabs.is-pill) {
    width: 100%;
    gap: .125rem;
  }
  .search-type-row :deep(.editorial-tabs.is-pill .editorial-tab) {
    flex: 1 1 auto;
    min-width: max-content;
    padding: 0 .45rem;
    font-size: .75rem;
    min-height: 2.375rem;
  }
}
</style>
