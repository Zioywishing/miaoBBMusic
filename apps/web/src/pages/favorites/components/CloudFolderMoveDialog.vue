<script setup lang="ts">
import { computed } from 'vue'
import { Folder, Lock } from '@lucide/vue'
import { UiDialog, UiSpinner } from '@/components/ui'
import type {
  CloudFolderView,
  CloudMoveCopyDialogState,
} from '@/pages/favorites/hooks/useCloudFavoritesPage'

const props = defineProps<{
  dialog: CloudMoveCopyDialogState
  folders: CloudFolderView[]
}>()

const emit = defineEmits<{
  close: []
  selectTarget: [targetFolderId: number]
}>()

const dialogTitle = computed(() =>
  props.dialog.mode === 'move' ? '移动至收藏夹' : '复制至收藏夹',
)

const targetFolders = computed(() =>
  props.folders.filter(
    (folder) => folder.ownership === 'created' && folder.id !== props.dialog.srcFolderId,
  ),
)

const isPending = computed(() => props.dialog.pendingTargetId !== null)
</script>

<template>
  <Transition name="dialog-motion">
    <UiDialog
      v-if="dialog.open"
      :title="dialogTitle"
      data-testid="cloud-folder-move-dialog"
      @close="emit('close')"
    >
      <div class="move-dialog-body">
        <p
          v-if="dialog.video"
          class="target-video-hint"
          data-testid="cloud-move-source-hint"
        >
          {{ dialog.video.title }}
        </p>

        <p
          v-if="dialog.error"
          class="message error"
          role="alert"
          data-testid="cloud-move-error"
        >
          {{ dialog.error }}
        </p>

        <div
          v-if="targetFolders.length > 0"
          class="target-folder-list"
          role="list"
          aria-label="选择目标收藏夹"
          data-scroll-surface="y"
          data-testid="cloud-move-target-list"
        >
          <button
            v-for="folder in targetFolders"
            :key="folder.id"
            type="button"
            role="listitem"
            class="target-folder-row"
            :class="{ 'is-pending': dialog.pendingTargetId === folder.id }"
            :disabled="isPending"
            data-testid="cloud-move-target-row"
            :data-folder-id="folder.id"
            @click="emit('selectTarget', folder.id)"
          >
            <Folder class="target-folder-icon" aria-hidden="true" />
            <span class="target-folder-title-wrap">
              <span class="target-folder-name">{{ folder.title }}</span>
              <Lock
                v-if="folder.isPrivate"
                class="target-lock-icon"
                aria-hidden="true"
              />
            </span>
            <UiSpinner
              v-if="dialog.pendingTargetId === folder.id"
              class="target-spinner"
              aria-label="正在处理"
            />
            <span v-else class="target-folder-count">{{ folder.mediaCount }} 个视频</span>
          </button>
        </div>

        <p v-else class="target-empty-hint">暂无其他自建收藏夹</p>
      </div>
    </UiDialog>
  </Transition>
</template>

<style scoped>
.move-dialog-body {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 0.65rem;
  min-width: 0;
}

.target-video-hint {
  margin: 0;
  font-size: 0.78rem;
  color: var(--muted);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  min-width: 0;
}

.message.error {
  margin: 0;
  padding: 0.5rem 0.75rem;
  border-radius: var(--radius-xs, 8px);
  background: var(--danger-soft);
  color: var(--danger);
  font-size: var(--text-meta, 0.8125rem);
  line-height: 1.45;
}

.target-folder-list {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 0.25rem;
  max-height: min(20rem, 48dvh);
  overflow-y: auto;
  overflow-x: clip;
  overscroll-behavior: contain;
  padding: 0.15rem 0;
  min-width: 0;
}

.target-folder-row {
  display: grid;
  grid-template-columns: 1rem minmax(0, 1fr) auto;
  align-items: center;
  gap: 0.625rem;
  width: 100%;
  min-width: 0;
  min-height: 2.75rem;
  padding: 0.5rem 0.75rem;
  border: 0;
  border-bottom: 1px solid var(--border-subtle);
  border-radius: var(--radius-xs, 8px);
  background: transparent;
  color: var(--ink);
  font: inherit;
  text-align: left;
  cursor: pointer;
  transition:
    background var(--motion-duration) var(--motion-easing),
    opacity var(--motion-duration) var(--motion-easing);
}

.target-folder-row:last-child {
  border-bottom-color: transparent;
}

.target-folder-row:hover:not(:disabled),
.target-folder-row:focus-visible {
  background: var(--surface-hover);
  outline: none;
}

.target-folder-row:focus-visible {
  box-shadow: inset 0 0 0 1.5px var(--focus);
}

.target-folder-row:active:not(:disabled) {
  opacity: 0.78;
}

.target-folder-row:disabled {
  opacity: 0.55;
  cursor: default;
}

.target-folder-row.is-pending {
  opacity: 1;
  background: var(--surface-2);
}

.target-folder-icon {
  width: 1rem;
  height: 1rem;
  color: var(--muted);
  flex-shrink: 0;
}

.target-folder-title-wrap {
  display: inline-flex;
  align-items: center;
  gap: 0.35rem;
  min-width: 0;
}

.target-folder-name {
  font-size: var(--text-body, 0.875rem);
  font-weight: 500;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  min-width: 0;
}

.target-lock-icon {
  width: 0.75rem;
  height: 0.75rem;
  color: var(--muted);
  flex-shrink: 0;
}

.target-folder-count {
  font-size: var(--text-micro, 0.75rem);
  color: var(--muted);
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
  flex-shrink: 0;
}

.target-spinner {
  width: 0.875rem;
  height: 0.875rem;
  border-width: 1.5px;
  color: var(--muted);
}

.target-empty-hint {
  margin: 0.75rem 0;
  font-size: var(--text-meta, 0.8125rem);
  color: var(--muted);
  text-align: center;
}
</style>
