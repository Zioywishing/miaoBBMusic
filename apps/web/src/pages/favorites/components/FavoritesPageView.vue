<script setup lang="ts">
import { computed } from 'vue'
import { Folder, ListPlus, MoreHorizontal, Play, Plus, Search, X } from '@lucide/vue'
import VideoTile from '@/components/media/VideoTile.vue'
import ModalDialog from '@/components/ModalDialog.vue'
import { UiButton, UiIconButton, UiPopover, UiSelect, UiTextField } from '@/components/ui'
import type { FavoriteNodeView, FavoriteVideoView, LocalFavoriteSortKey } from '@/pages/favorites/types'

const LOCAL_SORT_ITEMS: Array<{ value: LocalFavoriteSortKey; label: string }> = [
  { value: 'added', label: '默认顺序' },
  { value: 'title', label: '标题' },
  { value: 'author', label: 'UP 主' },
  { value: 'duration', label: '时长' },
]

const props = withDefaults(
  defineProps<{
    tree: FavoriteNodeView
    selectedNode: FavoriteNodeView | null
    selectedVideos: FavoriteVideoView[]
    selectedNodeId: string
    totalVideoCount?: number
    showLocalControls?: boolean
    localQuery?: string
    localSort?: LocalFavoriteSortKey
    dialogOpen: boolean
    dialogMode: 'create' | 'rename'
    deleteDialogOpen: boolean
    folderName: string
    pending?: string
    message?: string
    notice?: string
  }>(),
  {
    totalVideoCount: undefined,
    showLocalControls: undefined,
    localQuery: '',
    localSort: 'added',
  },
)

const emit = defineEmits<{
  select: [nodeId: string]
  openCreate: []
  openRename: []
  openDelete: []
  closeDialog: []
  closeDelete: []
  folderNameChange: [value: string]
  submitFolder: []
  confirmDelete: []
  openVideo: [videoId: string]
  removeVideo: [videoId: string]
  playAll: []
  enqueueAll: []
  exportJson: []
  importJson: []
  localQueryChange: [value: string]
  clearLocalQuery: []
  localSortChange: [value: LocalFavoriteSortKey]
}>()

function flatten(node: FavoriteNodeView, path = ''): { id: string; label: string }[] {
  const label = path ? `${path} / ${node.label}` : node.label
  return [{ id: node.nodeId, label }, ...node.nodes.flatMap((child) => flatten(child, label))]
}

const folders = computed(() => flatten(props.tree))
const rawCount = computed(() => props.totalVideoCount ?? props.selectedVideos.length)
const controlsVisible = computed(
  () => props.showLocalControls ?? (rawCount.value >= 12 || props.localQuery.trim().length > 0),
)

function onSortChange(value: string | number) {
  const next = String(value)
  if (next === 'title' || next === 'author' || next === 'duration' || next === 'added') {
    emit('localSortChange', next)
  }
}

function onSearchEscape(event: KeyboardEvent) {
  if (props.localQuery) {
    event.preventDefault()
    event.stopPropagation()
    emit('clearLocalQuery')
  }
}
</script>

<template>
  <section aria-label="本地收藏">
    <p v-if="message" class="message error" role="alert">{{ message }}</p>
    <p v-if="notice" class="notice" role="status">{{ notice }}</p>

    <header class="folder-toolbar" :class="{ 'has-items': rawCount > 0 }">
      <div class="folder-selector-group">
        <UiSelect
          aria-label="选择收藏夹"
          :model-value="selectedNodeId"
          :items="folders.map((folder) => ({ value: folder.id, label: folder.label }))"
          @change="(value) => emit('select', String(value))"
        />

        <UiIconButton class="icon-button create-folder-btn" aria-label="新建子收藏夹" @click="emit('openCreate')">
          <Plus />
        </UiIconButton>
      </div>

      <div class="folder-tools">
        <template v-if="rawCount > 0">
          <UiButton class="primary queue-action" @click="emit('playAll')">
            <Play />
            <span>播放全部</span>
          </UiButton>
          <UiButton class="text-button ghost-action" @click="emit('enqueueAll')">
            <ListPlus />
            <span>加入队列</span>
          </UiButton>
        </template>

        <UiPopover label="收藏夹操作" data-testid="favorites-more-popover">
          <template #trigger><MoreHorizontal /></template>
          <UiButton v-if="selectedNodeId !== tree.nodeId" aria-label="重命名收藏夹" @click="emit('openRename')">重命名</UiButton>
          <UiButton v-if="selectedNodeId !== tree.nodeId" aria-label="删除收藏夹" @click="emit('openDelete')">删除</UiButton>
          <UiButton aria-label="导出全部备份" :disabled="!!pending" @click="emit('exportJson')">导出全部备份 (.json)</UiButton>
          <UiButton aria-label="导入备份" :disabled="!!pending" @click="emit('importJson')">导入备份 (.json)</UiButton>
        </UiPopover>
      </div>
    </header>

    <div v-if="controlsVisible" class="local-filter-row" data-testid="local-fav-controls">
      <div class="filter-pill">
        <Search class="filter-icon" aria-hidden="true" />
        <input
          type="search"
          class="filter-input"
          aria-label="筛选当前收藏夹"
          placeholder="搜收藏夹…"
          :value="localQuery"
          @input="emit('localQueryChange', ($event.target as HTMLInputElement).value)"
          @keydown.escape="onSearchEscape"
        />
        <button
          v-if="localQuery"
          type="button"
          class="filter-clear-btn"
          aria-label="清除筛选"
          @click="emit('clearLocalQuery')"
        >
          <X aria-hidden="true" />
        </button>
      </div>
      <UiSelect
        class="local-sort-select"
        aria-label="排序方式"
        :model-value="localSort"
        :items="LOCAL_SORT_ITEMS"
        @change="onSortChange"
      />
    </div>

    <div v-if="selectedNode?.nodes.length" class="child-folders">
      <UiButton
        v-for="folder in selectedNode.nodes"
        :key="folder.nodeId"
        class="text-button child-folder-btn"
        @click="emit('select', folder.nodeId)"
      >
        <Folder /><span>{{ folder.label }}</span>
      </UiButton>
    </div>

    <div v-if="selectedVideos.length" class="favorites-grid">
      <VideoTile
        v-for="video in selectedVideos"
        :key="video.videoId"
        :video="video"
        menu-remove-label="从收藏夹移除"
        @open="emit('openVideo', $event)"
        @menu-remove="emit('removeVideo', video.videoId)"
      />
    </div>

    <div v-else-if="localQuery.trim().length > 0" class="empty-state">
      <p>当前收藏夹中没有匹配「{{ localQuery.trim() }}」的视频</p>
      <UiButton class="text-button clear-filter-link" @click="emit('clearLocalQuery')">清除筛选</UiButton>
    </div>

    <div v-else-if="!selectedNode?.nodes.length" class="empty-state">这个收藏夹还是空的</div>

    <Transition name="dialog-motion">
      <ModalDialog
        v-if="dialogOpen"
        :title="dialogMode === 'rename' ? '重命名收藏夹' : '新建子收藏夹'"
        @close="emit('closeDialog')"
      >
        <form @submit.prevent="emit('submitFolder')">
          <p v-if="message" class="message error" role="alert">{{ message }}</p>
          <label class="name-field">
            名称
            <UiTextField
              autofocus
              :model-value="folderName"
              aria-label="收藏夹名称"
              @update:model-value="emit('folderNameChange', $event)"
            />
          </label>
          <div class="dialog-actions">
            <UiButton type="button" @click="emit('closeDialog')">取消</UiButton>
            <UiButton
              type="submit"
              class="primary"
              :loading="pending === 'folder'"
              :disabled="!folderName.trim()"
            >
              保存
            </UiButton>
          </div>
        </form>
      </ModalDialog>
    </Transition>

    <Transition name="dialog-motion">
      <ModalDialog v-if="deleteDialogOpen" title="删除收藏夹" @close="emit('closeDelete')">
        <p v-if="message" class="message error" role="alert">{{ message }}</p>
        <p class="delete-message">删除“{{ selectedNode?.label }}”及其中的子收藏夹？</p>
        <div class="dialog-actions">
          <UiButton @click="emit('closeDelete')">取消</UiButton>
          <UiButton class="primary" :loading="pending === 'delete'" @click="emit('confirmDelete')">
            确认删除
          </UiButton>
        </div>
      </ModalDialog>
    </Transition>
  </section>
</template>

<style scoped>
.notice {
  margin: 0 0 1rem;
  padding: 0.65rem 1rem;
  border-radius: var(--radius-md, 12px);
  background: var(--surface-1);
  border: 1px solid var(--border-subtle);
  box-shadow: var(--shadow-sm);
  font-size: var(--text-meta, 0.8125rem);
  color: var(--ink);
}

.message.error {
  margin: 0 0 1rem;
  padding: 0.65rem 1rem;
  border-radius: var(--radius-md, 12px);
  background: var(--danger-soft);
  font-size: var(--text-meta, 0.8125rem);
  color: var(--danger);
}

.folder-toolbar {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 0.75rem 1rem;
  padding: 0.65rem 0.9rem;
  margin-bottom: 1.25rem;
  background: var(--surface-1);
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-lg, 16px);
  box-shadow: var(--shadow-sm);
}

.folder-selector-group {
  display: flex;
  align-items: center;
  gap: 0.4rem;
  min-width: 0;
  max-width: 100%;
}

.folder-selector-group > :deep(m-select) {
  min-width: 0;
  max-width: 100%;
  font-size: var(--text-body, 0.875rem);
  font-weight: 550;
}

.create-folder-btn {
  flex-shrink: 0;
}

.folder-tools {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.45rem;
}

.queue-action {
  min-height: var(--ui-control-height, 2.25rem);
  font-size: var(--text-meta, 0.8125rem);
  padding: 0.35rem 0.95rem;
}

.ghost-action {
  min-height: var(--ui-control-height, 2.25rem);
  font-size: var(--text-meta, 0.8125rem);
  padding: 0.35rem 0.75rem;
  color: var(--ink-secondary);
}

.queue-action svg,
.ghost-action svg {
  width: 0.92rem;
  height: 0.92rem;
}

.local-filter-row {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 0.65rem;
  margin-bottom: 1.25rem;
  min-width: 0;
}

.filter-pill {
  flex: 1 1 14rem;
  max-width: 24rem;
  display: flex;
  align-items: center;
  gap: 0.5rem;
  min-height: 2.35rem;
  padding: 0 0.35rem 0 0.85rem;
  background: var(--surface-2);
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-pill, 999px);
  min-width: 0;
  transition:
    border-color var(--motion-duration) var(--motion-easing),
    background var(--motion-duration) var(--motion-easing);
}

.filter-pill:focus-within {
  border-color: var(--focus);
  background: var(--surface-1);
}

.filter-icon {
  width: 0.92rem;
  height: 0.92rem;
  color: var(--muted);
  flex-shrink: 0;
}

.filter-input {
  flex: 1 1 0;
  min-width: 0;
  min-height: 2.25rem;
  padding: 0.25rem 0;
  border: 0;
  background: transparent;
  color: var(--ink);
  font: inherit;
  font-size: var(--text-meta, 0.8125rem);
  outline: none;
}

.filter-input::placeholder {
  color: var(--ink-tertiary);
}

.filter-input::-webkit-search-cancel-button,
.filter-input::-webkit-search-decoration {
  -webkit-appearance: none;
  appearance: none;
  display: none;
}

.filter-clear-btn {
  display: grid;
  place-items: center;
  width: 1.85rem;
  height: 1.85rem;
  padding: 0;
  border: 0;
  border-radius: var(--radius-pill, 999px);
  background: transparent;
  color: var(--muted);
  cursor: pointer;
  flex-shrink: 0;
  transition: background var(--motion-duration) var(--motion-easing), color var(--motion-duration) var(--motion-easing);
}

.filter-clear-btn:hover {
  background: var(--surface-hover);
  color: var(--ink);
}

.filter-clear-btn svg {
  width: 0.88rem;
  height: 0.88rem;
}

.local-sort-select {
  flex-shrink: 0;
  font-size: var(--text-meta, 0.8125rem);
}

.child-folders {
  display: flex;
  flex-wrap: wrap;
  gap: 0.5rem;
  margin-bottom: 1.25rem;
}

.child-folder-btn {
  min-height: 2.25rem;
  padding: 0.35rem 0.85rem;
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-pill, 999px);
  background: var(--surface-1);
  color: var(--ink-secondary);
  box-shadow: var(--shadow-sm);
  font-size: var(--text-meta, 0.8125rem);
}

.child-folder-btn:hover:not(:disabled) {
  background: var(--surface-2);
  border-color: var(--border-strong);
  color: var(--ink);
}

.child-folder-btn svg {
  width: 0.92rem;
  height: 0.92rem;
  color: var(--muted);
}

.favorites-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(13.5rem, 1fr));
  gap: 1.35rem 1rem;
  contain: layout style;
}

.favorites-grid > :deep(.video-tile) {
  content-visibility: auto;
  contain-intrinsic-size: auto 16rem;
  overflow-clip-margin: 6px;
}

.empty-state {
  display: grid;
  justify-items: center;
  gap: 0.65rem;
  padding: 3rem 1.25rem;
  background: var(--surface-1);
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-lg, 16px);
  box-shadow: var(--shadow-sm);
  text-align: center;
  color: var(--muted);
  font-size: var(--text-body, 0.875rem);
}

.clear-filter-link {
  font-size: var(--text-meta, 0.8125rem);
}

.name-field {
  display: grid;
  gap: 0.5rem;
  font-size: var(--text-body, 0.875rem);
  color: var(--ink-secondary);
}

.dialog-actions {
  display: flex;
  justify-content: flex-end;
  gap: 0.5rem;
  margin-top: 1.5rem;
}

.delete-message {
  font-size: var(--text-body, 0.875rem);
  color: var(--muted);
  line-height: 1.55;
}

@media (max-width: 600px) {
  .folder-toolbar {
    padding: 0.65rem 0.75rem;
    gap: 0.55rem 0.5rem;
    margin-bottom: 1rem;
  }

  .folder-toolbar.has-items .folder-selector-group {
    flex: 1 1 100%;
    width: 100%;
    justify-content: space-between;
  }

  .folder-toolbar:not(.has-items) {
    flex-wrap: nowrap;
  }

  .folder-toolbar:not(.has-items) .folder-selector-group {
    flex: 1 1 0;
    min-width: 0;
  }

  .folder-selector-group > :deep(m-select) {
    flex: 1 1 0;
    min-width: 0;
  }

  .folder-toolbar.has-items .folder-tools {
    width: 100%;
    flex-wrap: nowrap;
    gap: 0.4rem;
  }

  .folder-toolbar.has-items .folder-tools > :deep(.ui-popover) {
    margin-left: auto;
  }

  .filter-pill {
    max-width: none;
    min-height: 2.65rem;
  }

  .queue-action,
  .ghost-action,
  .filter-input,
  .clear-filter-link {
    min-height: 2.65rem;
  }

  .filter-clear-btn {
    width: 2.25rem;
    height: 2.25rem;
  }

  .favorites-grid {
    grid-template-columns: 1fr;
    gap: 1.15rem;
  }

  .favorites-grid > :deep(.video-tile) {
    contain-intrinsic-size: auto 5.5rem;
  }

  .local-filter-row {
    margin-bottom: 1rem;
  }
}

@media (max-width: 360px) {
  .folder-toolbar {
    padding: 0.55rem 0.65rem;
    gap: 0.5rem 0.35rem;
  }

  .folder-toolbar.has-items .folder-tools {
    gap: 0.35rem;
  }

  .queue-action {
    padding: 0.35rem 0.7rem;
    font-size: 0.78rem;
    white-space: nowrap;
  }

  .ghost-action {
    padding: 0.35rem 0.6rem;
    font-size: 0.78rem;
    white-space: nowrap;
  }
}
</style>
