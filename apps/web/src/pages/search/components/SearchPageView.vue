<script setup lang="ts">
import { computed, type ComponentPublicInstance } from 'vue'
import { ArrowRight, Clock, Flame, RotateCcw, Search, X } from '@lucide/vue'
import VideoTile from '@/components/media/VideoTile.vue'
import { UiButton, UiIconButton, UiSegmented, UiSkeleton, UiTextField } from '@/components/ui'
import SearchUserCard from '@/pages/search/components/SearchUserCard.vue'
import type { SearchPageViewModel } from '@/pages/search/types'
import type { SearchDuration, SearchOrder, SearchTab } from '@/types/app'

const SEARCH_TABS = [
  { value: 'video', label: '视频' },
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

const props = defineProps<{ model: SearchPageViewModel; loadMoreTrigger: (element: Element | ComponentPublicInstance | null) => void }>()
const emit = defineEmits<{
  queryChange: [value: string]
  clearQuery: []
  submit: []
  tabChange: [tab: SearchTab]
  orderChange: [order: SearchOrder]
  durationChange: [duration: SearchDuration]
  resetFilters: []
  openVideo: [videoId: string]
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

const activeStatus = computed(() => (props.model.activeTab === 'user' ? props.model.userStatus : props.model.status))
const isIdle = computed(() => activeStatus.value === 'idle')

function onTabChange(value: string | number) {
  emit('tabChange', value === 'user' ? 'user' : 'video')
}

function onKeydown(event: KeyboardEvent) {
  if (event.key === 'ArrowDown') {
    event.preventDefault()
    emit('moveSuggestion', 1)
  } else if (event.key === 'ArrowUp') {
    event.preventDefault()
    emit('moveSuggestion', -1)
  } else if (event.key === 'Escape') {
    emit('dismissSuggestions')
  }
}
</script>
<template>
  <section :class="['search-page', { idle: isIdle }]" aria-label="搜索视频与 UP 主">
    <div class="search-position">
      <form class="search-field" role="search" @submit.prevent="emit('submit')">
        <Search aria-hidden="true" />
        <UiTextField
          :model-value="model.query"
          type="search"
          aria-label="搜索关键词"
          placeholder="搜索视频、音乐或 UP 主"
          autocomplete="off"
          role="combobox"
          :aria-expanded="model.suggestOpen"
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
          class="icon-button"
          type="submit"
          aria-label="搜索"
          :disabled="activeStatus === 'loading'"
          :aria-busy="activeStatus === 'loading'"
        >
          <ArrowRight />
        </UiIconButton>
      </form>

      <div
        v-if="model.suggestOpen && model.suggestions.length"
        id="search-suggest-list"
        class="suggest-panel"
        role="listbox"
        aria-label="搜索建议"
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

      <div class="search-type-row">
        <UiSegmented
          class="search-type-tabs"
          aria-label="搜索类型"
          :model-value="model.activeTab"
          :items="SEARCH_TABS"
          @change="onTabChange"
        />
      </div>
    </div>

    <div v-if="isIdle" class="idle-discovery" data-testid="search-idle">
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

    <div v-else-if="model.activeTab === 'video'" class="search-content">
      <div class="filter-panel" aria-label="视频筛选">
        <div class="filter-row">
          <span class="filter-label">排序</span>
          <div class="filter-pills" role="group" aria-label="视频排序">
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
          <div class="filter-pills" role="group" aria-label="视频时长">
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
          <UiButton
            v-if="model.hasActiveFilters"
            class="text-button reset-filter-btn"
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
        <UiButton v-if="model.hasActiveFilters" class="text-button" @click="emit('resetFilters')">重置筛选条件</UiButton>
      </div>
      <div v-else class="results" aria-label="搜索结果" :aria-busy="model.status === 'loading'">
        <VideoTile
          v-for="video in model.videos"
          :key="video.videoId"
          :video="video"
          :play-count-label="video.playCountLabel"
          :danmaku-label="video.danmakuLabel"
          :rcmd-reason="video.rcmdReason"
          :author-id="video.authorId"
          @open="emit('openVideo', $event)"
        />
        <article v-for="index in model.status === 'loading' ? 6 : 0" :key="`pending-${index}`" class="result-skeleton">
          <UiSkeleton cover />
          <UiSkeleton :lines="2" />
        </article>
      </div>
      <UiButton v-if="model.status === 'error' && model.videos.length && model.canRetry" class="text-button" @click="emit('retry')">重试</UiButton>
      <div v-if="model.hasMore" :ref="loadMoreTrigger" class="load-more" role="status" data-testid="load-more-trigger">继续下滑，加载更多</div>
    </div>

    <div v-else class="search-content">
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
        <p>没有找到相关 UP 主</p>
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

      <UiButton v-if="model.userStatus === 'error' && model.users.length && model.userCanRetry" class="text-button" @click="emit('retry')">重试</UiButton>
      <div v-if="model.userHasMore" :ref="loadMoreTrigger" class="load-more" role="status" data-testid="load-more-trigger">
        <UiButton class="text-button" :loading="model.userStatus === 'loading'" @click="emit('loadMore')">加载更多</UiButton>
      </div>
    </div>
  </section>
</template>
<style scoped>
.search-page { position: relative; min-height: var(--page-height, calc(100svh - 10rem)); padding-top: 0; transition: padding-top var(--motion-duration) var(--motion-easing); }
.search-page.idle { padding-top: clamp(.5rem, 5vh, 2.5rem); }
.search-position { position: relative; z-index: 10; width: 100%; max-width: 38rem; margin: 0 auto; display: grid; gap: .85rem; }
.search-field { display: flex; align-items: center; gap: .6rem; width: 100%; margin: 0; border-bottom: 1px solid var(--line); }
.search-field > svg { color: var(--muted); }
.search-field input { flex: 1; width: 100%; padding: .75rem 0; border: 0; outline: none; background: transparent; font-size: .9rem; }
.search-field:focus-within { border-bottom-color: var(--ink); }
.search-field button { color: var(--muted); }
.clear-query-btn { width: 2.5rem; min-width: 2.5rem; min-height: 2.5rem; padding: .4rem; }
.clear-query-btn svg { width: .9rem; height: .9rem; }
.search-type-row { display: flex; justify-content: center; }
.search-type-tabs { width: min(100%, 16rem); font-size: .82rem; }
.suggest-panel { position: absolute; left: 0; right: 0; top: 3.25rem; z-index: 20; display: grid; padding: .25rem; background: var(--surface); border: 1px solid var(--line); border-radius: .25rem; }
.suggest-item { display: flex; align-items: center; justify-content: flex-start; gap: .55rem; width: 100%; min-height: 2.5rem; padding: .45rem .65rem; border: 0; border-radius: .2rem; background: transparent; color: var(--ink); font-size: .85rem; text-align: left; }
.suggest-item:hover, .suggest-item.active { background: var(--soft); }
.suggest-icon { width: .9rem; height: .9rem; color: var(--muted); }
.idle-discovery { width: 100%; max-width: 38rem; margin: 1.75rem auto 0; display: grid; gap: 2rem; }
.discovery-block { display: grid; gap: .85rem; }
.block-head { display: flex; align-items: center; justify-content: space-between; gap: 1rem; }
.block-head h2 { display: inline-flex; align-items: center; gap: .4rem; font-size: .82rem; font-weight: 550; color: var(--muted); }
.head-icon { width: .9rem; height: .9rem; }
.clear-history-btn { min-height: 2.5rem; padding: .35rem .45rem; font-size: .78rem; }
.chip-list { display: flex; flex-wrap: wrap; gap: .5rem; }
.history-chip { display: inline-flex; align-items: center; max-width: 100%; border: 1px solid var(--line); border-radius: .25rem; background: var(--soft); overflow: hidden; }
.chip-main { min-width: 0; min-height: 2.5rem; padding: .35rem .75rem; border: 0; border-radius: 0; background: transparent; color: var(--ink); font-size: .8rem; max-width: 14rem; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.chip-main:hover { background: var(--surface); }
.chip-remove { min-height: 2.5rem; min-width: 2.5rem; width: 2.5rem; padding: .4rem; border: 0; border-left: 1px solid var(--line); border-radius: 0; background: transparent; color: var(--muted); }
.chip-remove:hover { color: var(--ink); background: var(--surface); }
.chip-remove svg { width: .85rem; height: .85rem; }
.hot-list { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: .5rem .75rem; }
.hot-chip { display: flex; align-items: center; justify-content: flex-start; gap: .6rem; width: 100%; min-height: 2.5rem; padding: .45rem .65rem; border: 1px solid var(--line); border-radius: .25rem; background: var(--surface); color: var(--ink); font-size: .82rem; text-align: left; }
.hot-chip:hover { background: var(--soft); }
.hot-rank { width: 1.2rem; flex-shrink: 0; text-align: center; font-size: .75rem; font-variant-numeric: tabular-nums; color: var(--muted); }
.hot-rank.top { color: var(--ink); font-weight: 600; }
.hot-label { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.search-content { margin-top: 1rem; display: grid; gap: .5rem; }
.filter-panel { display: grid; gap: .55rem; padding: .75rem 0; border-top: 1px solid var(--line); border-bottom: 1px solid var(--line); min-width: 0; }
.filter-row { display: flex; align-items: center; gap: .65rem; min-width: 0; }
.filter-label { font-size: .76rem; color: var(--muted); flex-shrink: 0; width: 2.25rem; }
.filter-pills { display: flex; align-items: center; gap: .35rem; flex: 1; min-width: 0; overflow-x: auto; scrollbar-width: none; }
.filter-pills::-webkit-scrollbar { display: none; }
.filter-pill { min-height: 2.5rem; padding: .35rem .8rem; border: 1px solid transparent; border-radius: .25rem; background: transparent; color: var(--muted); font-size: .78rem; white-space: nowrap; flex-shrink: 0; }
.filter-pill:hover { background: var(--soft); color: var(--ink); }
.filter-pill.active { background: var(--ink); border-color: var(--ink); color: var(--surface); }
.reset-filter-btn { flex-shrink: 0; min-height: 2.5rem; padding: .35rem .45rem; font-size: .76rem; white-space: nowrap; }
.reset-filter-btn svg { width: .82rem; height: .82rem; }
.inline-banner { display: flex; align-items: center; justify-content: space-between; gap: 1rem; padding: .6rem .85rem; border: 1px solid var(--line); border-radius: .25rem; background: var(--soft); font-size: .8rem; color: var(--muted); }
.search-status { min-height: 2.5rem; margin: 0; padding: .5rem 0; font-size: .75rem; color: var(--muted); }
.result-skeleton { display: grid; gap: .65rem; min-width: 0; align-content: start; }
.results { display: grid; grid-template-columns: repeat(auto-fill, minmax(15.5rem, 1fr)); gap: 1.75rem 1.25rem; }
.users-grid { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 1rem; }
.user-skeleton { display: flex; align-items: center; gap: .85rem; padding: 1rem; border: 1px solid var(--line); border-radius: .25rem; }
.user-avatar-skeleton { border-radius: 50%; overflow: hidden; flex-shrink: 0; }
.user-skeleton-lines { flex: 1; min-width: 0; }
.load-more { padding: 1.75rem 0; color: var(--muted); font-size: .75rem; text-align: center; }
@media (max-width: 719px) {
  .users-grid { grid-template-columns: 1fr; }
}
@media (max-width: 600px) {
  .search-page.idle { padding-top: .5rem; }
  .search-type-tabs { width: 100%; }
  .hot-list { grid-template-columns: 1fr; }
  .results { grid-template-columns: 1fr; gap: 1.25rem; }
  .result-skeleton { grid-template-columns: 7.5rem minmax(0, 1fr); gap: .75rem; align-items: start; }
  .search-field input { font-size: 1rem; }
}
</style>
