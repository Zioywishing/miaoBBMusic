<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, ref, watch, type ComponentPublicInstance } from 'vue'
import { Check, Folder, Pencil, Star, Trash2, Users, X } from '@lucide/vue'
import { UiButton, UiCheckbox, UiDialog, UiSkeleton } from '@/components/ui'
import { RELATION_TAG_NAME_MAX } from '@/pages/space/hooks/useSpaceRelations'
import type { FollowGroupDialogState } from '@/pages/space/types'
import type { RelationTag } from '@/types/space'

defineOptions({ name: 'FollowGroupDialog' })

const props = defineProps<{
  dialog: FollowGroupDialogState
  tags: RelationTag[]
  createHandler?: (name: string) => Promise<boolean>
  renameHandler?: (tagId: number, name: string) => Promise<boolean>
}>()

const emit = defineEmits<{
  close: []
  toggleTag: [tagId: number]
  createTag: [name: string]
  save: []
  renameTag: [payload: { tagId: number; name: string }]
  requestDelete: [tag: RelationTag]
  cancelDelete: []
  confirmDelete: []
}>()

const inlineName = ref('')
const editingTagId = ref<number | null>(null)
const renameDraft = ref('')
let renameInputEl: HTMLInputElement | null = null

function setRenameInputRef(el: Element | ComponentPublicInstance | null) {
  renameInputEl = el instanceof HTMLInputElement ? el : null
}
const cancelDeleteBtnRef = ref<ComponentPublicInstance | HTMLElement | null>(null)
const dialogBodyRef = ref<HTMLElement | null>(null)

const dialogTitle = computed(() =>
  props.dialog.mode === 'assign' ? '设置关注分组' : '管理关注分组',
)

const isBusy = computed(
  () =>
    props.dialog.loading
    || props.dialog.saving
    || props.dialog.creating
    || props.dialog.deleting
    || props.dialog.mutatingTagId !== null,
)

const specialTag = computed<RelationTag | null>(
  () => props.tags.find((tag) => tag.isSpecial || tag.tagId === -10) ?? null,
)

const systemTags = computed<RelationTag[]>(() =>
  props.tags.filter((tag) => tag.tagId <= 0),
)

const customTags = computed<RelationTag[]>(() =>
  props.tags.filter((tag) => tag.tagId > 0),
)

function isChecked(tagId: number): boolean {
  return props.dialog.selectedTagIds.includes(tagId)
}

function onRenameEscapeCapture(event: KeyboardEvent) {
  if (event.key !== 'Escape') return
  if (!props.dialog.open || props.dialog.deleteTarget || editingTagId.value === null) return
  cancelRename(event)
}

watch(
  () => props.dialog.open && editingTagId.value !== null,
  (active) => {
    if (typeof document === 'undefined') return
    if (active) {
      document.addEventListener('keydown', onRenameEscapeCapture, true)
    } else {
      document.removeEventListener('keydown', onRenameEscapeCapture, true)
    }
  },
  { immediate: true },
)

onBeforeUnmount(() => {
  if (typeof document !== 'undefined') {
    document.removeEventListener('keydown', onRenameEscapeCapture, true)
  }
})

watch(
  () => props.dialog.open,
  (isOpen) => {
    if (!isOpen) {
      inlineName.value = ''
      editingTagId.value = null
      renameDraft.value = ''
    }
  },
)

watch(
  () => props.dialog.deleteTarget,
  (target) => {
    if (!target) return
    void nextTick(() => {
      const raw = cancelDeleteBtnRef.value
      const btn = raw instanceof HTMLElement ? raw : (raw?.$el as HTMLElement | undefined)
      btn?.focus({ preventScroll: true })
    })
  },
  { immediate: true },
)

async function submitInlineCreate() {
  const trimmed = inlineName.value.trim()
  if (!trimmed || isBusy.value) return
  if (props.createHandler) {
    const ok = await props.createHandler(trimmed)
    if (ok) inlineName.value = ''
    return
  }
  emit('createTag', trimmed)
}

function startRename(tag: RelationTag) {
  if (tag.tagId <= 0 || isBusy.value) return
  editingTagId.value = tag.tagId
  renameDraft.value = tag.name
  void nextTick(() => {
    renameInputEl?.focus({ preventScroll: true })
    renameInputEl?.select()
  })
}

function cancelRename(event?: KeyboardEvent) {
  if (event) {
    event.preventDefault()
    event.stopPropagation()
    const hostDialog = dialogBodyRef.value?.closest('dialog')
    if (hostDialog instanceof HTMLElement) {
      hostDialog.dataset.popoverEscTs = String(Date.now())
    }
  }
  editingTagId.value = null
  renameDraft.value = ''
}

async function submitRename(tagId: number) {
  const trimmed = renameDraft.value.trim()
  if (!trimmed || tagId <= 0 || isBusy.value) return
  if (props.renameHandler) {
    const ok = await props.renameHandler(tagId, trimmed)
    if (ok) {
      editingTagId.value = null
      renameDraft.value = ''
    } else {
      await nextTick()
      renameInputEl?.focus({ preventScroll: true })
    }
    return
  }
  emit('renameTag', { tagId, name: trimmed })
  editingTagId.value = null
  renameDraft.value = ''
}

function onInlineInputKeydown(event: KeyboardEvent) {
  if (event.key === 'Escape') {
    if (inlineName.value.length > 0) {
      event.preventDefault()
      event.stopPropagation()
      const hostDialog = dialogBodyRef.value?.closest('dialog')
      if (hostDialog instanceof HTMLElement) {
        hostDialog.dataset.popoverEscTs = String(Date.now())
      }
      inlineName.value = ''
    }
    return
  }
  if (event.key === 'Enter') {
    event.preventDefault()
    void submitInlineCreate()
  }
}
</script>

<template>
  <Transition name="dialog-motion">
    <UiDialog
      v-if="dialog.open"
      :title="dialogTitle"
      data-testid="follow-group-dialog"
      @close="emit('close')"
    >
      <div ref="dialogBodyRef" class="follow-group-body">
        <p
          v-if="dialog.mode === 'assign' && dialog.targetName"
          class="group-target-hint"
          data-testid="follow-group-target-hint"
        >
          为「{{ dialog.targetName }}」选择关注分组
        </p>

        <p
          v-if="dialog.error"
          class="group-error"
          role="alert"
          data-testid="follow-group-error"
        >
          {{ dialog.error }}
        </p>

        <!-- Loading Skeleton -->
        <div
          v-if="dialog.loading && (dialog.mode === 'assign' || tags.length === 0)"
          class="group-skeleton-list"
          aria-busy="true"
          aria-label="正在加载关注分组"
        >
          <UiSkeleton v-for="slot in 4" :key="slot" height="2.75rem" />
        </div>

        <!-- Mode A: Assign follow groups to a specific UP -->
        <template v-else-if="dialog.mode === 'assign'">
          <div class="group-list" role="group" aria-label="关注分组多选列表" data-scroll-surface="y">
            <label
              v-if="specialTag"
              class="group-check-row is-special"
              :class="{ 'is-checked': isChecked(specialTag.tagId) }"
              data-testid="follow-group-special-row"
            >
              <UiCheckbox
                :model-value="isChecked(specialTag.tagId)"
                :disabled="isBusy"
                :aria-label="specialTag.name"
                @change="emit('toggleTag', specialTag.tagId)"
              />
              <Star
                class="group-row-icon is-star"
                :class="{ 'is-active': isChecked(specialTag.tagId) }"
                aria-hidden="true"
              />
              <span class="group-row-name">{{ specialTag.name }}</span>
              <span class="group-row-count">{{ specialTag.count }}</span>
            </label>

            <label
              v-for="tag in customTags"
              :key="tag.tagId"
              class="group-check-row"
              :class="{ 'is-checked': isChecked(tag.tagId) }"
              data-testid="follow-group-option-row"
              :data-tag-id="tag.tagId"
            >
              <UiCheckbox
                :model-value="isChecked(tag.tagId)"
                :disabled="isBusy"
                :aria-label="tag.name"
                @change="emit('toggleTag', tag.tagId)"
              />
              <Folder class="group-row-icon" aria-hidden="true" />
              <span class="group-row-name">{{ tag.name }}</span>
              <span class="group-row-count">{{ tag.count }}</span>
            </label>
          </div>

          <p class="group-default-note">未勾选任何分组时，将自动归入默认分组</p>
        </template>

        <!-- Mode B: Manage follow groups (system tags strictly 0 DOM edit/delete) -->
        <template v-else>
          <div class="group-list is-manage" role="list" aria-label="全部关注分组" data-scroll-surface="y">
            <div
              v-for="tag in systemTags"
              :key="tag.tagId"
              role="listitem"
              class="group-manage-row is-system"
              data-testid="follow-group-system-row"
              :data-tag-id="tag.tagId"
            >
              <Star v-if="tag.isSpecial || tag.tagId === -10" class="group-row-icon" aria-hidden="true" />
              <Users v-else class="group-row-icon" aria-hidden="true" />
              <span class="group-row-name">{{ tag.name }}</span>
              <span class="group-row-count">{{ tag.count }}</span>
              <span class="group-system-tag">系统</span>
            </div>

            <div
              v-for="tag in customTags"
              :key="tag.tagId"
              role="listitem"
              class="group-manage-row"
              :class="{ 'is-editing': editingTagId === tag.tagId }"
              data-testid="follow-group-manage-row"
              :data-tag-id="tag.tagId"
            >
              <template v-if="editingTagId === tag.tagId">
                <input
                  :ref="setRenameInputRef"
                  v-model="renameDraft"
                  type="text"
                  class="group-inline-input"
                  :maxlength="RELATION_TAG_NAME_MAX"
                  aria-label="新分组名称"
                  placeholder="输入分组名称"
                  data-testid="follow-group-rename-input"
                  :disabled="dialog.mutatingTagId === tag.tagId"
                  @keydown.enter.prevent="submitRename(tag.tagId)"
                  @keydown.escape="cancelRename($event)"
                />
                <div class="group-row-actions">
                  <button
                    type="button"
                    class="group-icon-btn is-confirm"
                    aria-label="保存分组名称"
                    data-testid="follow-group-rename-confirm"
                    :disabled="!renameDraft.trim() || dialog.mutatingTagId === tag.tagId"
                    @click="submitRename(tag.tagId)"
                  >
                    <Check aria-hidden="true" />
                  </button>
                  <button
                    type="button"
                    class="group-icon-btn"
                    aria-label="取消重命名"
                    data-testid="follow-group-rename-cancel"
                    :disabled="dialog.mutatingTagId === tag.tagId"
                    @click="cancelRename()"
                  >
                    <X aria-hidden="true" />
                  </button>
                </div>
              </template>
              <template v-else>
                <Folder class="group-row-icon" aria-hidden="true" />
                <span class="group-row-name">{{ tag.name }}</span>
                <span class="group-row-count">{{ tag.count }}</span>
                <div class="group-row-actions">
                  <button
                    type="button"
                    class="group-icon-btn"
                    aria-label="重命名分组"
                    title="重命名分组"
                    data-testid="follow-group-rename-btn"
                    :disabled="isBusy"
                    @click="startRename(tag)"
                  >
                    <Pencil aria-hidden="true" />
                  </button>
                  <button
                    type="button"
                    class="group-icon-btn is-danger"
                    aria-label="删除分组"
                    title="删除分组"
                    data-testid="follow-group-delete-btn"
                    :disabled="isBusy"
                    @click="emit('requestDelete', tag)"
                  >
                    <Trash2 aria-hidden="true" />
                  </button>
                </div>
              </template>
            </div>
          </div>
        </template>

        <!-- Shared bottom inline "+ 新建分组" row -->
        <div class="group-inline-create" data-testid="follow-group-inline-create">
          <input
            v-model="inlineName"
            type="text"
            class="group-inline-input"
            :maxlength="RELATION_TAG_NAME_MAX"
            :placeholder="`+ 新建分组（最多 ${RELATION_TAG_NAME_MAX} 字）`"
            aria-label="新建关注分组名称"
            data-testid="follow-group-inline-input"
            :disabled="isBusy"
            @keydown="onInlineInputKeydown"
          />
          <UiButton
            class="group-inline-submit"
            data-testid="follow-group-inline-submit"
            :disabled="!inlineName.trim() || isBusy"
            :loading="dialog.creating"
            @click="submitInlineCreate"
          >
            添加
          </UiButton>
        </div>

        <!-- Mode A Footer -->
        <div v-if="dialog.mode === 'assign'" class="dialog-footer">
          <UiButton :disabled="isBusy" @click="emit('close')">取消</UiButton>
          <UiButton
            class="primary"
            data-testid="follow-group-save-btn"
            :disabled="dialog.loading || dialog.creating"
            :loading="dialog.saving"
            @click="emit('save')"
          >
            保存
          </UiButton>
        </div>
      </div>
    </UiDialog>
  </Transition>

  <!-- Delete custom tag secondary confirmation UiDialog (default focus locked on 取消!) -->
  <Transition name="dialog-motion">
    <UiDialog
      v-if="dialog.deleteTarget"
      title="删除分组"
      data-testid="follow-group-delete-dialog"
      @close="emit('cancelDelete')"
    >
      <div class="group-delete-body">
        <p class="group-delete-copy">
          确定删除分组「{{ dialog.deleteTarget.name }}」吗？删除分组不会取消关注 UP 主，原成员将自动归入默认分组。
        </p>
        <p
          v-if="dialog.deleteError"
          class="group-error"
          role="alert"
          data-testid="follow-group-delete-error"
        >
          {{ dialog.deleteError }}
        </p>
        <div class="dialog-footer">
          <UiButton
            ref="cancelDeleteBtnRef"
            autofocus
            data-testid="follow-group-delete-cancel"
            :disabled="dialog.deleting"
            @click="emit('cancelDelete')"
          >
            取消
          </UiButton>
          <UiButton
            class="danger confirm-delete-tag-btn"
            data-testid="follow-group-delete-confirm"
            :loading="dialog.deleting"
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
.follow-group-body,
.group-delete-body {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 0.65rem;
  min-width: 0;
}

.group-target-hint {
  margin: 0;
  font-size: 0.78rem;
  color: var(--muted);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  min-width: 0;
}

.group-error {
  margin: 0;
  padding: 0.5rem 0.75rem;
  border-radius: var(--radius-xs, 8px);
  background: var(--danger-soft);
  color: var(--danger);
  font-size: var(--text-meta, 0.8125rem);
  line-height: 1.45;
}

.group-skeleton-list {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 0.35rem;
}

.group-list {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  max-height: min(19rem, 44dvh);
  overflow-y: auto;
  overflow-x: clip;
  overscroll-behavior: contain;
  min-width: 0;
}

.group-list.is-manage {
  max-height: min(21rem, 48dvh);
}

.group-check-row {
  display: grid;
  grid-template-columns: auto 1rem minmax(0, 1fr) auto;
  align-items: center;
  gap: 0.5rem;
  min-height: 2.75rem;
  padding: 0.45rem 0.5rem;
  border-bottom: 1px solid var(--border-subtle);
  border-radius: var(--radius-xs, 8px);
  color: var(--ink);
  cursor: pointer;
  min-width: 0;
  transition: background var(--motion-duration) var(--motion-easing);
}

.group-check-row:last-child {
  border-bottom-color: transparent;
}

.group-check-row.is-special {
  border-bottom: 1px solid var(--border-strong);
  font-weight: 550;
}

.group-check-row:hover {
  background: var(--surface-hover);
}

.group-check-row:focus-within {
  outline: 1.5px solid var(--focus);
  outline-offset: -1.5px;
}

.group-manage-row {
  display: grid;
  grid-template-columns: 1rem minmax(0, 1fr) auto auto;
  align-items: center;
  gap: 0.5rem;
  min-height: 2.75rem;
  padding: 0.4rem 0.35rem;
  border-bottom: 1px solid var(--border-subtle);
  border-radius: var(--radius-xs, 8px);
  color: var(--ink);
  min-width: 0;
}

.group-manage-row:last-child {
  border-bottom-color: transparent;
}

.group-manage-row.is-editing {
  grid-template-columns: minmax(0, 1fr) auto;
}

.group-row-icon {
  width: 0.95rem;
  height: 0.95rem;
  color: var(--muted);
  flex-shrink: 0;
}

.group-row-icon.is-star.is-active {
  color: var(--accent, var(--ink));
}

.group-row-name {
  font-size: var(--text-body, 0.875rem);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  min-width: 0;
}

.group-row-count {
  font-size: var(--text-micro, 0.75rem);
  color: var(--muted);
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
  flex-shrink: 0;
}

.group-system-tag {
  font-size: 0.72rem;
  color: var(--muted);
  white-space: nowrap;
  flex-shrink: 0;
}

.group-row-actions {
  display: inline-flex;
  align-items: center;
  gap: 0.25rem;
  flex-shrink: 0;
}

.group-icon-btn {
  display: grid;
  place-items: center;
  width: 2rem;
  height: 2rem;
  min-width: 2rem;
  min-height: 2rem;
  padding: 0;
  border: 0;
  border-radius: var(--radius-pill, 999px);
  background: transparent;
  color: var(--muted);
  cursor: pointer;
  transition:
    background var(--motion-duration) var(--motion-easing),
    color var(--motion-duration) var(--motion-easing),
    opacity var(--motion-duration) var(--motion-easing);
}

.group-icon-btn:hover:not(:disabled) {
  background: var(--surface-hover);
  color: var(--ink);
}

.group-icon-btn.is-danger:hover:not(:disabled) {
  background: var(--danger-soft);
  color: var(--danger);
}

.group-icon-btn.is-confirm {
  color: var(--ink);
  background: var(--surface-2);
}

.group-icon-btn:disabled {
  opacity: 0.45;
  cursor: default;
}

.group-icon-btn:focus-visible {
  outline: 2px solid var(--focus);
  outline-offset: 1px;
}

.group-icon-btn svg {
  width: 0.9rem;
  height: 0.9rem;
}

.group-default-note {
  margin: 0;
  font-size: 0.72rem;
  color: var(--muted);
  line-height: 1.4;
}

.group-inline-create {
  display: grid;
  grid-template-columns: minmax(0, 1fr) auto;
  align-items: center;
  gap: 0.5rem;
  padding-top: 0.55rem;
  border-top: 1px solid var(--border-subtle);
  min-width: 0;
}

.group-inline-input {
  width: 100%;
  min-width: 0;
  min-height: 2.375rem;
  padding: 0 0.75rem;
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-sm, 10px);
  background: var(--surface-2);
  color: var(--ink);
  font: inherit;
  font-size: var(--text-meta, 0.8125rem);
  transition:
    border-color var(--motion-duration) var(--motion-easing),
    background var(--motion-duration) var(--motion-easing);
}

.group-inline-input:focus {
  outline: none;
  border-color: var(--focus);
  background: var(--surface-1);
}

.group-inline-input::placeholder {
  color: var(--muted);
}

.group-inline-submit {
  min-height: 2.375rem;
  padding: 0 0.85rem;
  border-radius: var(--radius-pill, 999px);
  background: var(--surface-2);
  border: 1px solid var(--border-subtle);
  font-size: var(--text-meta, 0.8125rem);
  white-space: nowrap;
}

.dialog-footer {
  display: flex;
  justify-content: flex-end;
  gap: 0.5rem;
  padding-top: 0.25rem;
}

.group-delete-copy {
  margin: 0;
  font-size: var(--text-body, 0.875rem);
  line-height: 1.6;
  color: var(--ink-secondary);
}

.confirm-delete-tag-btn {
  border: 1px solid color-mix(in srgb, var(--danger) 28%, transparent);
}

@media (max-width: 600px), (pointer: coarse) {
  .group-icon-btn {
    width: 2.125rem;
    height: 2.125rem;
    min-width: 2.125rem;
    min-height: 2.125rem;
  }
}
</style>
