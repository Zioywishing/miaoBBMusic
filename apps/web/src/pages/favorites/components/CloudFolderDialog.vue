<script setup lang="ts">
import { computed } from 'vue'
import { UiButton, UiDialog, UiInlineMessage, UiSwitch, UiTextField } from '@/components/ui'
import {
  CLOUD_FOLDER_INTRO_MAX,
  CLOUD_FOLDER_TITLE_MAX,
  type CloudDeleteDialogState,
  type CloudFolderDialogState,
} from '@/pages/favorites/hooks/useCloudFavoritesPage'

const props = defineProps<{
  folderDialog: CloudFolderDialogState
  deleteDialog: CloudDeleteDialogState
}>()

const emit = defineEmits<{
  closeFolder: []
  updateTitle: [value: string]
  updateIntro: [value: string]
  updatePrivate: [value: boolean]
  submitFolder: []
  closeDelete: []
  confirmDelete: []
}>()

const dialogTitle = computed(() =>
  props.folderDialog.mode === 'edit' ? '编辑收藏夹' : '新建 B 站收藏夹',
)

const titleCharCount = computed(() => Array.from(props.folderDialog.title).length)
const introCharCount = computed(() => Array.from(props.folderDialog.intro).length)

const isTitleInvalid = computed(
  () =>
    titleCharCount.value > CLOUD_FOLDER_TITLE_MAX
    || (Boolean(props.folderDialog.error) && !props.folderDialog.isDefault && !props.folderDialog.title.trim()),
)

const isIntroInvalid = computed(() => introCharCount.value > CLOUD_FOLDER_INTRO_MAX)

function onIntroInput(event: Event) {
  emit('updateIntro', (event.target as HTMLTextAreaElement).value)
}
</script>

<template>
  <Transition name="dialog-motion">
    <UiDialog
      v-if="folderDialog.open"
      :title="dialogTitle"
      data-testid="cloud-folder-dialog"
      @close="emit('closeFolder')"
    >
      <form class="folder-crud-form" @submit.prevent="emit('submitFolder')">
        <div class="crud-field-group">
          <div class="field-label-row">
            <label class="field-label" for="cloud-folder-title-input">名称</label>
            <span
              class="field-counter"
              :class="{ 'is-error': isTitleInvalid }"
              data-testid="cloud-folder-title-count"
            >
              {{ titleCharCount }} / {{ CLOUD_FOLDER_TITLE_MAX }}
            </span>
          </div>
          <UiTextField
            id="cloud-folder-title-input"
            :autofocus="!folderDialog.isDefault"
            :model-value="folderDialog.title"
            :maxlength="CLOUD_FOLDER_TITLE_MAX"
            :disabled="folderDialog.pending || folderDialog.isDefault"
            :readonly="folderDialog.isDefault"
            :class="{ 'is-readonly': folderDialog.isDefault }"
            aria-label="收藏夹名称"
            placeholder="输入收藏夹名称"
            data-testid="cloud-folder-title-input"
            @update:model-value="emit('updateTitle', $event)"
          />
          <p
            v-if="folderDialog.isDefault"
            class="field-hint"
            data-testid="default-folder-readonly-hint"
          >
            默认收藏夹名称不可修改
          </p>
        </div>

        <div class="crud-field-group">
          <div class="field-label-row">
            <label class="field-label" for="cloud-folder-intro-input">简介（选填）</label>
            <span
              class="field-counter"
              :class="{ 'is-error': isIntroInvalid }"
              data-testid="cloud-folder-intro-count"
            >
              {{ introCharCount }} / {{ CLOUD_FOLDER_INTRO_MAX }}
            </span>
          </div>
          <textarea
            id="cloud-folder-intro-input"
            class="ui-field crud-textarea"
            :value="folderDialog.intro"
            :maxlength="CLOUD_FOLDER_INTRO_MAX"
            :disabled="folderDialog.pending"
            rows="3"
            aria-label="收藏夹简介"
            placeholder="为这个收藏夹写一段简介…"
            data-testid="cloud-folder-intro-input"
            @input="onIntroInput"
          />
        </div>

        <label class="privacy-switch-row" :class="{ 'is-disabled': folderDialog.pending }">
          <span class="privacy-switch-copy">
            <span class="privacy-switch-title">私密收藏夹</span>
            <span class="privacy-switch-hint">仅自己可见，他人无法访问</span>
          </span>
          <UiSwitch
            :model-value="folderDialog.isPrivate"
            :disabled="folderDialog.pending"
            aria-label="私密收藏夹"
            data-testid="cloud-folder-private-switch"
            @update:model-value="emit('updatePrivate', $event)"
          />
        </label>

        <UiInlineMessage
          v-if="folderDialog.error"
          error
          class="crud-error"
          data-testid="cloud-folder-dialog-error"
        >
          {{ folderDialog.error }}
        </UiInlineMessage>

        <div class="dialog-actions">
          <UiButton
            type="button"
            :disabled="folderDialog.pending"
            @click="emit('closeFolder')"
          >
            取消
          </UiButton>
          <UiButton
            type="submit"
            class="primary"
            :loading="folderDialog.pending"
            :disabled="folderDialog.pending"
            data-testid="cloud-folder-submit-btn"
          >
            {{ folderDialog.mode === 'edit' ? '保存' : '创建' }}
          </UiButton>
        </div>
      </form>
    </UiDialog>
  </Transition>

  <Transition name="dialog-motion">
    <UiDialog
      v-if="deleteDialog.open"
      title="删除收藏夹"
      data-testid="cloud-delete-dialog"
      @close="emit('closeDelete')"
    >
      <div class="delete-confirm-body">
        <p class="delete-confirm-copy">
          确定删除 B 站云端收藏夹「{{ deleteDialog.title }}」吗？该操作会同步从你的 B 站账号中永久删除此收藏夹，不可恢复。
        </p>

        <UiInlineMessage
          v-if="deleteDialog.error"
          error
          class="crud-error"
          data-testid="cloud-delete-dialog-error"
        >
          {{ deleteDialog.error }}
        </UiInlineMessage>

        <div class="dialog-actions">
          <UiButton
            type="button"
            autofocus
            :disabled="deleteDialog.pending"
            @click="emit('closeDelete')"
          >
            取消
          </UiButton>
          <UiButton
            type="button"
            class="danger confirm-delete-btn"
            :loading="deleteDialog.pending"
            :disabled="deleteDialog.pending"
            data-testid="cloud-delete-confirm-btn"
            @click="emit('confirmDelete')"
          >
            确认删除
          </UiButton>
        </div>
      </div>
    </UiDialog>
  </Transition>
</template>

<style scoped>
.folder-crud-form,
.delete-confirm-body {
  display: grid;
  gap: 1rem;
  min-width: 0;
}

.crud-field-group {
  display: grid;
  gap: 0.4rem;
  min-width: 0;
}

.field-label-row {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: 0.5rem;
}

.field-label {
  font-size: var(--text-meta, 0.8125rem);
  font-weight: 500;
  color: var(--ink-secondary);
}

.field-counter {
  font-size: var(--text-micro, 0.75rem);
  color: var(--muted);
  font-variant-numeric: tabular-nums;
}

.field-counter.is-error {
  color: var(--danger);
}

.is-readonly {
  opacity: 0.65;
  cursor: not-allowed;
  background: var(--surface-2);
}

.field-hint {
  margin: 0;
  font-size: var(--text-micro, 0.75rem);
  color: var(--muted);
  line-height: 1.4;
}

.crud-textarea {
  min-height: 4.75rem;
  max-height: 8rem;
  padding: 0.6rem 0.85rem;
  line-height: 1.55;
  resize: vertical;
}

.privacy-switch-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 0.85rem;
  padding: 0.75rem 0.9rem;
  border-radius: var(--radius-md, 12px);
  background: var(--surface-2);
  border: 1px solid var(--border-subtle);
  cursor: pointer;
}

.privacy-switch-row.is-disabled {
  opacity: 0.65;
  cursor: default;
}

.privacy-switch-copy {
  display: grid;
  gap: 0.15rem;
  min-width: 0;
}

.privacy-switch-title {
  display: block;
  font-size: var(--text-body, 0.875rem);
  font-weight: 500;
  color: var(--ink);
}

.privacy-switch-hint {
  display: block;
  font-size: var(--text-micro, 0.75rem);
  color: var(--muted);
  line-height: 1.4;
}

.crud-error {
  margin: 0;
  padding: 0.55rem 0.8rem;
  border-radius: var(--radius-sm, 10px);
  background: var(--danger-soft);
  color: var(--danger);
  font-size: var(--text-meta, 0.8125rem);
  line-height: 1.45;
}

.delete-confirm-copy {
  margin: 0;
  font-size: var(--text-body, 0.875rem);
  line-height: 1.6;
  color: var(--ink-secondary);
}

.confirm-delete-btn {
  border: 1px solid color-mix(in srgb, var(--danger) 28%, transparent);
}

.dialog-actions {
  display: flex;
  flex-wrap: wrap;
  justify-content: flex-end;
  gap: 0.5rem;
  margin-top: 0.25rem;
}

@media (pointer: coarse), (max-width: 600px) {
  .crud-textarea {
    resize: none;
  }
}

@media (max-width: 600px) {
  .dialog-actions :deep(.ui-button) {
    min-height: 2.5rem;
  }
}
</style>
