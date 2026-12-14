<script setup lang="ts">
import { Search, Trash2, X } from '@lucide/vue'
import VideoTile from '@/components/media/VideoTile.vue'
import { UiButton, UiDialog, UiIconButton, UiSkeleton, UiTextField } from '@/components/ui'
import type { HistoryPageViewModel } from '@/pages/history/types'

defineProps<{ model: HistoryPageViewModel }>()
const emit = defineEmits<{
  keywordChange: [value: string]
  clearKeyword: []
  openVideo: [videoId: string]
  remove: [videoId: string]
  openClear: []
  closeClear: []
  confirmClear: []
  retry: []
}>()
</script>
<template>
  <section class="history-page" aria-label="观看历史">
    <header class="history-header" :class="{ 'has-search': model.totalCount >= 10 || Boolean(model.keyword) }">
      <div class="header-title">
        <span v-if="model.totalCount" class="count-label">{{ model.totalCount }} 条记录</span>
      </div>
      <div v-if="model.totalCount >= 10 || Boolean(model.keyword)" class="filter-field" data-testid="local-history-search">
        <Search class="filter-icon" aria-hidden="true" />
        <UiTextField
          class="filter-input"
          type="search"
          aria-label="筛选历史记录"
          placeholder="搜索历史记录"
          :model-value="model.keyword"
          @update:model-value="emit('keywordChange', $event)"
        />
        <UiIconButton
          v-if="model.keyword"
          class="clear-filter-btn"
          aria-label="清除筛选关键词"
          @click="emit('clearKeyword')"
        >
          <X />
        </UiIconButton>
      </div>
      <div class="header-tools">
        <UiButton
          class="text-button clear-btn"
          :disabled="!model.totalCount || model.clearing"
          :loading="model.clearing"
          @click="emit('openClear')"
        >
          <Trash2 v-if="!model.clearing" aria-hidden="true" />
          <span>清空历史</span>
        </UiButton>
      </div>
    </header>

    <p v-if="model.message" class="message" role="status">{{ model.message }}</p>

    <div v-if="model.loading && !model.loaded" class="history-grid" aria-busy="true" aria-label="正在加载观看历史">
      <article v-for="index in 6" :key="`skeleton-${index}`" class="history-skeleton">
        <UiSkeleton cover />
        <UiSkeleton :lines="2" />
      </article>
    </div>

    <div v-else-if="model.errorMessage && !model.totalCount" class="empty-state" role="alert">
      <p>{{ model.errorMessage }}</p>
      <UiButton @click="emit('retry')">重试</UiButton>
    </div>

    <div v-else-if="!model.totalCount" class="empty-state">
      <p>还没有观看历史</p>
    </div>

    <div v-else-if="!model.filteredCount" class="empty-state">
      <p>没有找到匹配的观看记录</p>
      <UiButton class="text-button" @click="emit('clearKeyword')">清除筛选</UiButton>
    </div>

    <div v-else class="history-groups">
      <section v-for="group in model.groups" :key="group.key" class="history-group" :aria-label="group.label">
        <h2 class="group-heading">
          <span>{{ group.label }}</span>
          <span class="group-count">{{ group.items.length }}</span>
        </h2>
        <div class="history-grid">
          <VideoTile
            v-for="item in group.items"
            :key="item.videoId"
            :class="{ 'is-removing': model.removingId === item.videoId }"
            :video="item"
            :author-id="item.authorId"
            :progress-percent="item.progressPercent"
            menu-remove-label="删除历史记录"
            @open="emit('openVideo', $event)"
            @menu-remove="emit('remove', item.videoId)"
          >
            <template #meta>
              <span class="position-meta">{{ item.positionLabel }}</span>
              <span v-if="item.watchedTimeLabel" class="meta-dot" aria-hidden="true">·</span>
              <span v-if="item.watchedTimeLabel" class="watched-time">{{ item.watchedTimeLabel }}</span>
            </template>
          </VideoTile>
        </div>
      </section>
    </div>

    <Transition name="dialog-motion">
      <UiDialog v-if="model.clearDialogOpen" title="清空观看历史" @close="emit('closeClear')">
        <p class="dialog-copy">确定清空全部 {{ model.totalCount }} 条观看历史吗？此操作不可撤销。</p>
        <div class="dialog-actions">
          <UiButton :disabled="model.clearing" @click="emit('closeClear')">取消</UiButton>
          <UiButton class="primary" :loading="model.clearing" @click="emit('confirmClear')">确认清空</UiButton>
        </div>
      </UiDialog>
    </Transition>
  </section>
</template>
<style scoped>
.history-page {
  display: grid;
  gap: 1.35rem;
  align-content: start;
}

.history-header {
  display: grid;
  grid-template-columns: auto minmax(0, 1fr) auto;
  grid-template-areas: 'title search actions';
  align-items: center;
  gap: 0.75rem 0.65rem;
  min-width: 0;
}

.history-header:not(.has-search) {
  grid-template-columns: minmax(0, 1fr) auto;
  grid-template-areas: 'title actions';
}

.header-title {
  grid-area: title;
  display: flex;
  align-items: baseline;
  gap: 0.5rem;
  min-width: 0;
}

.count-label {
  font-size: var(--text-meta, 0.8125rem);
  font-weight: 500;
  color: var(--muted);
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}

.header-tools {
  grid-area: actions;
  display: flex;
  align-items: center;
  gap: 0.65rem;
  justify-content: flex-end;
  flex-shrink: 0;
  min-width: 0;
}

.filter-field {
  grid-area: search;
  position: relative;
  display: flex;
  align-items: center;
  gap: 0.45rem;
  width: 100%;
  max-width: 18rem;
  justify-self: end;
  min-width: 0;
  min-height: 2.35rem;
  padding: 0 0.35rem 0 0.85rem;
  background: var(--surface-2);
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-pill, 999px);
  transition:
    border-color var(--motion-duration) var(--motion-easing),
    background var(--motion-duration) var(--motion-easing);
}

.filter-field:focus-within {
  border-color: var(--focus);
  background: var(--surface-1);
}

.filter-icon {
  width: 0.92rem;
  height: 0.92rem;
  color: var(--muted);
  flex-shrink: 0;
}

.filter-field :deep(input),
.filter-field :deep(.ui-field) {
  flex: 1 1 0;
  min-width: 0;
  width: 100%;
  border: 0;
  border-radius: 0;
  background: transparent;
  box-shadow: none;
  padding: 0.25rem 0;
  min-height: 2.25rem;
  font-size: var(--text-meta, 0.8125rem);
  color: var(--ink);
}

.filter-field :deep(input:hover),
.filter-field :deep(.ui-field:hover:not(:disabled)),
.filter-field :deep(input:focus),
.filter-field :deep(input:focus-visible),
.filter-field :deep(.ui-field:focus),
.filter-field :deep(.ui-field:focus-visible) {
  outline: none;
  border: 0;
  border-color: transparent;
  background: transparent;
  box-shadow: none;
}

.filter-field :deep(input::-webkit-search-cancel-button),
.filter-field :deep(input::-webkit-search-decoration),
.filter-field :deep(.ui-field::-webkit-search-cancel-button),
.filter-field :deep(.ui-field::-webkit-search-decoration) {
  -webkit-appearance: none;
  appearance: none;
  display: none;
}

.clear-filter-btn {
  width: 1.9rem;
  min-width: 1.9rem;
  min-height: 1.9rem;
  padding: 0.25rem;
  color: var(--muted);
  flex-shrink: 0;
}

.clear-btn {
  flex-shrink: 0;
  min-height: var(--ui-control-height, 2.25rem);
  padding: 0.35rem 0.85rem;
  font-size: var(--text-meta, 0.8125rem);
  color: var(--muted);
  white-space: nowrap;
}

.clear-btn:hover:not(:disabled) {
  color: var(--danger);
  background: var(--danger-soft);
}

.clear-btn svg {
  width: 0.9rem;
  height: 0.9rem;
}

.message {
  margin: 0;
  padding: 0.65rem 1rem;
  border-radius: var(--radius-md, 12px);
  background: var(--surface-1);
  border: 1px solid var(--border-subtle);
  font-size: var(--text-meta, 0.8125rem);
  color: var(--muted);
}

.empty-state {
  display: grid;
  justify-items: center;
  gap: 0.75rem;
  padding: 3rem 1.25rem;
  background: var(--surface-1);
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-lg, 16px);
  box-shadow: var(--shadow-sm);
  text-align: center;
  color: var(--muted);
  font-size: var(--text-body, 0.875rem);
}

.history-groups {
  display: grid;
  gap: 1.85rem;
}

.history-group {
  display: grid;
  gap: 0.9rem;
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

.history-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(13.5rem, 1fr));
  gap: 1.75rem 1.25rem;
  contain: layout style;
}

.history-grid > :deep(.video-tile) {
  content-visibility: auto;
  contain-intrinsic-size: auto 16rem;
  overflow-clip-margin: 6px;
}

.history-skeleton {
  display: grid;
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

.history-grid > :deep(.video-tile.is-removing) {
  opacity: 0.42;
  pointer-events: none;
}

.dialog-copy {
  font-size: var(--text-body, 0.875rem);
  color: var(--muted);
  line-height: 1.6;
}

.dialog-actions {
  display: flex;
  justify-content: flex-end;
  gap: 0.5rem;
  margin-top: 1.5rem;
}

@media (max-width: 600px) {
  .history-header {
    gap: 0.65rem 0.55rem;
  }
  .clear-btn {
    min-height: 2.65rem;
  }
  .filter-field {
    max-width: none;
    min-height: 2.65rem;
  }
  .filter-field :deep(input),
  .filter-field :deep(.ui-field) {
    min-height: 2.5rem;
  }
  .clear-filter-btn {
    width: 2.25rem;
    min-width: 2.25rem;
    min-height: 2.25rem;
  }
  .history-grid {
    grid-template-columns: 1fr;
    gap: 1.15rem;
  }
  .history-grid > :deep(.video-tile) {
    contain-intrinsic-size: auto 5.5rem;
  }
  .history-skeleton {
    grid-template-columns: 7.5rem minmax(0, 1fr);
    gap: 0.75rem;
    align-items: start;
  }
}

@media (max-width: 480px) {
  .history-header.has-search {
    grid-template-columns: minmax(0, 1fr) auto;
    grid-template-areas:
      'title actions'
      'search search';
    gap: 0.6rem 0.5rem;
  }
  .filter-field {
    justify-self: stretch;
    width: 100%;
    max-width: none;
  }
}
</style>
