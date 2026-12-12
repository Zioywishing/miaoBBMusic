<script setup lang="ts">
import { computed } from 'vue'
import { Folder, ListPlus, MoreHorizontal, Play, Plus, Trash2 } from '@lucide/vue'
import VideoTile from '@/components/media/VideoTile.vue'
import ModalDialog from '@/components/ModalDialog.vue'
import { UiButton, UiIconButton, UiPopover, UiSelect, UiTextField } from '@/components/ui'
import type { FavoriteNodeView, FavoriteVideoView } from '@/pages/favorites/types'

const props = defineProps<{
  tree: FavoriteNodeView
  selectedNode: FavoriteNodeView | null
  selectedVideos: FavoriteVideoView[]
  selectedNodeId: string
  dialogOpen: boolean
  dialogMode: 'create' | 'rename'
  deleteDialogOpen: boolean
  folderName: string
  pending?: string
  message?: string
  notice?: string
}>()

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
  exportM3u8: []
  exportJson: []
  importJson: []
}>()

function flatten(node: FavoriteNodeView, path = ''): { id: string; label: string }[] {
  const label = path ? `${path} / ${node.label}` : node.label
  return [{ id: node.nodeId, label }, ...node.nodes.flatMap((child) => flatten(child, label))]
}

const folders = computed(() => flatten(props.tree))
</script>

<template>
  <section aria-label="本地收藏">
    <p v-if="message" class="message error" role="alert">{{ message }}</p>
    <p v-if="notice" class="notice" role="status">{{ notice }}</p>

    <header class="folder-toolbar">
      <UiSelect
        aria-label="选择收藏夹"
        :model-value="selectedNodeId"
        :items="folders.map((folder) => ({ value: folder.id, label: folder.label }))"
        @change="(value) => emit('select', String(value))"
      />

      <div class="folder-tools">
        <template v-if="selectedVideos.length">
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
          <UiButton aria-label="导出当前歌单" :disabled="!!pending || !selectedVideos.length" @click="emit('exportM3u8')">导出当前歌单 (.m3u8)</UiButton>
          <UiButton aria-label="导出全部备份" :disabled="!!pending" @click="emit('exportJson')">导出全部备份 (.json)</UiButton>
          <UiButton aria-label="导入备份" :disabled="!!pending" @click="emit('importJson')">导入备份 (.json)</UiButton>
        </UiPopover>

        <UiIconButton class="icon-button" aria-label="新建子收藏夹" @click="emit('openCreate')">
          <Plus />
        </UiIconButton>
      </div>
    </header>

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
      >
        <template #actions>
          <UiButton
            class="remove-video"
            :loading="pending === `remove:${video.videoId}`"
            :disabled="!!pending"
            :aria-label="`从收藏夹移除 ${video.title}`"
            @click="emit('removeVideo', video.videoId)"
          >
            <Trash2 v-if="pending !== `remove:${video.videoId}`" />
          </UiButton>
        </template>
      </VideoTile>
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
              {{ dialogMode === 'rename' ? '保存' : '创建' }}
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
  padding: .45rem 0;
  border-bottom: 1px solid var(--line);
  font-size: .8rem;
  color: var(--ink);
}

.folder-toolbar {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: .75rem 1rem;
  padding-bottom: .75rem;
  margin-bottom: 1.75rem;
  border-bottom: 1px solid var(--line);
}

.folder-toolbar > :deep(m-select) {
  max-width: 100%;
  padding-left: 0;
  font-size: .88rem;
  font-weight: 550;
}

.folder-tools {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: .4rem;
}

.queue-action {
  min-height: 2.5rem;
  font-size: .8rem;
  padding: .35rem .8rem;
}

.ghost-action {
  min-height: 2.5rem;
  font-size: .8rem;
  padding: .35rem .6rem;
  color: var(--muted);
}

.ghost-action:hover:not(:disabled) {
  color: var(--ink);
  background: var(--soft);
}

.queue-action svg,
.ghost-action svg {
  width: .95rem;
  height: .95rem;
}

.child-folders {
  display: flex;
  flex-wrap: wrap;
  gap: .25rem 1.25rem;
  margin-bottom: 1.75rem;
}

.child-folder-btn {
  padding: .45rem .25rem;
  font-size: .84rem;
  color: var(--ink);
}

.child-folder-btn:hover {
  background: var(--soft);
}

.child-folder-btn svg {
  color: var(--muted);
}

.favorites-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(15.5rem, 1fr));
  gap: 2rem 1.25rem;
  contain: layout style;
}

.favorites-grid > :deep(.video-tile) {
  content-visibility: auto;
  contain-intrinsic-size: auto 16rem;
  overflow-clip-margin: 6px;
}

.remove-video {
  width: 2.5rem;
  min-width: 2.5rem;
  min-height: 2.5rem;
  padding: .5rem;
  background: var(--surface);
  background: color-mix(in srgb, var(--surface) 90%, transparent);
  color: var(--ink);
  border: 0;
  opacity: 0;
  transition: opacity var(--motion-duration) var(--motion-easing), background var(--motion-duration) var(--motion-easing);
}

:deep(.video-tile:hover) .remove-video,
:deep(.video-tile:focus-within) .remove-video,
.remove-video:focus-visible {
  opacity: 1;
}

.remove-video svg {
  width: 1rem;
  height: 1rem;
}

@media (hover: none), (pointer: coarse), (max-width: 600px) {
  .remove-video {
    opacity: .82;
  }

  .remove-video:hover,
  .remove-video:focus-visible,
  .remove-video:active {
    opacity: 1;
  }
}

.name-field {
  display: grid;
  gap: .5rem;
  font-size: .85rem;
}

.dialog-actions {
  display: flex;
  justify-content: flex-end;
  gap: .5rem;
  margin-top: 1.5rem;
}

.delete-message {
  font-size: .9rem;
  color: var(--muted);
}

@media (max-width: 600px) {
  .queue-action,
  .ghost-action {
    min-height: 2.75rem;
  }

  .favorites-grid {
    grid-template-columns: 1fr;
    gap: 1.25rem;
  }

  .favorites-grid > :deep(.video-tile) {
    contain-intrinsic-size: auto 5.5rem;
  }

  .remove-video {
    width: 2.75rem;
    min-width: 2.75rem;
    min-height: 2.75rem;
    background: var(--surface);
    color: var(--ink);
  }

  .folder-toolbar {
    margin-bottom: 1.25rem;
  }
}
</style>
