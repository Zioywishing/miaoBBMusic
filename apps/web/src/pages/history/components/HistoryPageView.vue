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
    <header class="history-header">
      <div class="header-title">
        <h1>观看历史</h1>
        <span v-if="model.totalCount" class="count-label">{{ model.totalCount }} 条</span>
      </div>
      <div class="header-tools">
        <div class="filter-field">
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
        <h2 class="group-heading">{{ group.label }}</h2>
        <div class="history-grid">
          <VideoTile
            v-for="item in group.items"
            :key="item.videoId"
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
            <template #actions>
              <UiButton
                class="remove-history"
                :loading="model.removingId === item.videoId"
                :disabled="!!model.removingId || model.clearing"
                :aria-label="`删除历史记录 ${item.title}`"
                @click="emit('remove', item.videoId)"
              >
                <X v-if="model.removingId !== item.videoId" />
              </UiButton>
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
.history-page { display: grid; gap: 1.5rem; align-content: start; }
.history-header { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 1rem; padding-bottom: .85rem; border-bottom: 1px solid var(--line); }
.header-title { display: flex; align-items: baseline; gap: .6rem; }
.count-label { font-size: .78rem; color: var(--muted); font-variant-numeric: tabular-nums; }
.header-tools { display: flex; align-items: center; gap: 1rem; flex: 1; justify-content: flex-end; min-width: min(100%, 18rem); }
.filter-field { position: relative; display: flex; align-items: center; flex: 1; max-width: 17rem; min-width: 0; border-bottom: 1px solid var(--line); transition: border-color var(--motion-duration) var(--motion-easing); }
.filter-field:focus-within { border-bottom-color: var(--ink); }
.filter-icon { width: .92rem; height: .92rem; color: var(--muted); flex-shrink: 0; }
.filter-input { border: 0; border-radius: 0; background: transparent; padding: .45rem .45rem; min-height: 2.5rem; font-size: .82rem; }
.filter-input:focus { outline: none; border-color: transparent; }
.clear-filter-btn { width: 2.5rem; min-width: 2.5rem; min-height: 2.5rem; padding: .4rem; color: var(--muted); }
.clear-btn { flex-shrink: 0; min-height: 2.5rem; padding: .35rem .45rem; font-size: .8rem; color: var(--muted); white-space: nowrap; }
.clear-btn:hover:not(:disabled) { color: var(--error, #b44137); background: var(--soft); }
.clear-btn svg { width: .92rem; height: .92rem; }
.history-groups { display: grid; gap: 2rem; }
.history-group { display: grid; gap: 1rem; }
.group-heading { font-size: .84rem; font-weight: 550; color: var(--muted); letter-spacing: .02em; }
.history-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(13.5rem, 1fr)); gap: 1.75rem 1.25rem; contain: layout style; }
.history-grid > :deep(.video-tile) { content-visibility: auto; contain-intrinsic-size: auto 16rem; overflow-clip-margin: 6px; }
.history-skeleton { display: grid; gap: .6rem; min-width: 0; align-content: start; }
.position-meta, .watched-time, .meta-dot { font-size: .72rem; color: var(--muted); font-variant-numeric: tabular-nums; }
.remove-history { width: 2.5rem; min-width: 2.5rem; min-height: 2.5rem; padding: .5rem; background: var(--surface); background: color-mix(in srgb, var(--surface) 90%, transparent); color: var(--ink); border: 0; opacity: 0; transition: opacity var(--motion-duration) var(--motion-easing), background var(--motion-duration) var(--motion-easing); }
.remove-history svg { width: 1rem; height: 1rem; }
:deep(.video-tile:hover) .remove-history, :deep(.video-tile:focus-within) .remove-history, .remove-history:focus-visible { opacity: 1; }
.dialog-copy { font-size: .88rem; color: var(--muted); line-height: 1.6; }
.dialog-actions { display: flex; justify-content: flex-end; gap: .5rem; margin-top: 1.5rem; }
@media (hover: none), (pointer: coarse), (max-width: 600px) {
  .remove-history { opacity: .82; }
  .remove-history:hover, .remove-history:focus-visible, .remove-history:active { opacity: 1; }
}
@media (max-width: 600px) {
  .history-header { gap: .75rem; }
  .clear-btn { min-height: 2.75rem; }
  .header-tools { width: 100%; justify-content: space-between; gap: .65rem; }
  .filter-field { max-width: none; }
  .history-grid { grid-template-columns: 1fr; gap: 1.25rem; }
  .history-grid > :deep(.video-tile) { contain-intrinsic-size: auto 5.5rem; }
  .history-skeleton { grid-template-columns: 7.5rem minmax(0, 1fr); gap: .75rem; align-items: start; }
  .remove-history { width: 2.75rem; min-width: 2.75rem; min-height: 2.75rem; background: var(--surface); color: var(--ink); }
}
</style>
