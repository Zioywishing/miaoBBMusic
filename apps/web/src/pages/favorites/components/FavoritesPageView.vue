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
    <p v-if="notice" class="message notice" role="status">{{ notice }}</p>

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
          <UiButton class="queue-action" @click="emit('enqueueAll')">
            <ListPlus />
            <span>加入队列</span>
          </UiButton>
        </template>

        <UiPopover v-if="selectedNodeId !== tree.nodeId" label="收藏夹操作">
          <template #trigger><MoreHorizontal /></template>
          <UiButton aria-label="重命名收藏夹" @click="emit('openRename')">重命名</UiButton>
          <UiButton aria-label="删除收藏夹" @click="emit('openDelete')">删除</UiButton>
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
        @click="emit('select', folder.nodeId)"
      >
        <Folder />{{ folder.label }}
      </UiButton>
    </div>

    <div v-if="selectedVideos.length" class="favorites-grid">
      <VideoTile
        v-for="video in selectedVideos"
        :key="video.videoId"
        :video="video"
        @open="emit('openVideo', $event)"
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
  padding: .55rem .8rem;
  border: 1px solid var(--line);
  border-radius: var(--ui-radius, .25rem);
  background: var(--soft);
  color: var(--ink);
}

.folder-toolbar {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: .75rem 1rem;
  margin-bottom: 2rem;
}

.folder-toolbar > :deep(m-select) {
  max-width: 100%;
  padding-left: 0;
  font-size: .85rem;
}

.folder-tools {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: .45rem;
}

.queue-action {
  font-size: .82rem;
  padding: .35rem .75rem;
}

.queue-action svg {
  width: .95rem;
  height: .95rem;
}

.child-folders {
  display: flex;
  flex-wrap: wrap;
  gap: 1rem;
  margin-bottom: 2rem;
}

.child-folders button {
  border: 0;
  padding: .5rem 0;
  font-size: .85rem;
}

.child-folders svg {
  color: var(--muted);
}

.favorites-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(15.5rem, 1fr));
  gap: 2rem 1.5rem;
}

.remove-video {
  width: 2.5rem;
  min-width: 2.5rem;
  min-height: 2.5rem;
  padding: .5rem;
  background: var(--surface);
  background: color-mix(in srgb, var(--surface) 88%, transparent);
  color: var(--ink);
  border: 1px solid var(--line);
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
    opacity: .78;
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
  .favorites-grid {
    grid-template-columns: 1fr;
    gap: 1.25rem;
  }

  .remove-video {
    background: var(--surface);
    color: var(--ink);
  }

  .folder-toolbar {
    margin-bottom: 1.5rem;
  }
}
</style>
