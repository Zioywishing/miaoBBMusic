<script setup lang="ts">
import { computed, ref } from 'vue'
import { Pause, Play, RotateCcw, Trash2, X } from '@lucide/vue'
import ModalDialog from '@/components/ModalDialog.vue'
import { UiButton, UiSelect, UiSkeleton } from '@/components/ui'
import {
  QUOTA_PRESETS,
  type DownloadsPageViewModel,
  type DownloadsTab,
} from '@/pages/downloads/hooks/useDownloadsPage'
import type { OfflineDownloadRecord } from '@/types/downloads'

const props = defineProps<{
  model: DownloadsPageViewModel
}>()

const emit = defineEmits<{
  selectTab: [tab: DownloadsTab]
  refresh: []
  pause: [id: string]
  resume: [id: string]
  cancel: [id: string]
  remove: [id: string]
  clearAll: []
  setQuota: [bytes: number]
  playOffline: [record: OfflineDownloadRecord]
  playAllCompleted: []
}>()

const clearDialogOpen = ref(false)
const brokenCovers = ref<Record<string, boolean>>({})

const quotaOptions = computed(() => {
  const list = QUOTA_PRESETS.map((item) => ({
    value: String(item.bytes),
    label: `上限 ${item.label}`,
  }))
  if (!list.some((item) => Number(item.value) === props.model.quotaBytes)) {
    list.unshift({
      value: String(props.model.quotaBytes),
      label: `上限 ${props.model.quotaLabel}`,
    })
  }
  return list
})

function markCoverBroken(id: string) {
  brokenCovers.value = { ...brokenCovers.value, [id]: true }
}

function onQuotaChange(raw: string | number) {
  const parsed = Number(raw)
  if (Number.isFinite(parsed) && parsed > 0) {
    emit('setQuota', parsed)
  }
}

function confirmClearAll() {
  clearDialogOpen.value = false
  emit('clearAll')
}
</script>

<template>
  <section class="downloads-page" aria-label="离线缓存">
    <header class="downloads-header">
      <div class="header-top">
        <div class="header-title-group">
          <h1>离线缓存</h1>
          <p class="quota-summary" data-testid="downloads-quota-summary">
            已用 {{ model.usedLabel }} / {{ model.quotaLabel }}
          </p>
        </div>

        <div class="header-controls">
          <UiSelect
            class="quota-select"
            aria-label="缓存空间上限"
            :model-value="String(model.quotaBytes)"
            :items="quotaOptions"
            @update:model-value="onQuotaChange"
          />
          <button
            v-if="model.totalItemsCount > 0"
            type="button"
            class="clear-all-btn"
            :disabled="model.clearingAll"
            data-testid="downloads-clear-all-trigger"
            @click="clearDialogOpen = true"
          >
            清空全部
          </button>
        </div>
      </div>

      <div class="quota-bar-track" role="progressbar" :aria-valuenow="model.usagePercent" aria-valuemin="0" aria-valuemax="100" aria-label="缓存空间使用率">
        <div
          class="quota-bar-fill"
          :class="{ 'is-warning': model.nearQuotaLimit }"
          data-testid="downloads-quota-fill"
          :style="{ width: `${Math.min(100, Math.max(0, model.usagePercent))}%` }"
        />
      </div>
      <p v-if="model.nearQuotaLimit" class="quota-warning" role="status" data-testid="downloads-quota-warning">
        缓存空间接近上限
      </p>
    </header>

    <div class="downloads-tabs-wrap">
      <div class="downloads-tabs" role="tablist" aria-label="离线缓存分类">
        <button
          type="button"
          role="tab"
          class="downloads-tab"
          :class="{ 'is-active': model.activeTab === 'completed' }"
          :aria-selected="model.activeTab === 'completed'"
          data-testid="downloads-tab-completed"
          @click="emit('selectTab', 'completed')"
        >
          <span>已完成</span>
          <span class="tab-count">{{ model.completedCount }}</span>
        </button>
        <button
          type="button"
          role="tab"
          class="downloads-tab"
          :class="{ 'is-active': model.activeTab === 'active' }"
          :aria-selected="model.activeTab === 'active'"
          data-testid="downloads-tab-active"
          @click="emit('selectTab', 'active')"
        >
          <span>下载中</span>
          <span class="tab-count">{{ model.activeCount }}</span>
        </button>
      </div>

      <button
        v-if="model.activeTab === 'completed' && model.completedCount >= 2"
        type="button"
        class="play-all-offline-btn"
        data-testid="downloads-play-all-btn"
        @click="emit('playAllCompleted')"
      >
        <Play aria-hidden="true" />
        <span>全部连播</span>
      </button>
    </div>

    <div v-if="model.errorMessage" class="inline-error" role="alert">
      <span>{{ model.errorMessage }}</span>
      <button type="button" class="retry-inline" @click="emit('refresh')">重试</button>
    </div>

    <div v-if="model.loading && model.rows.length === 0" class="skeleton-list" aria-busy="true">
      <div v-for="i in 4" :key="i" class="skeleton-row">
        <UiSkeleton width="6rem" height="3.375rem" label="正在加载离线缓存" />
        <UiSkeleton :lines="2" />
      </div>
    </div>

    <div v-else-if="model.rows.length === 0" class="empty-state">
      <p>{{ model.activeTab === 'completed' ? '暂无已完成的离线缓存' : '当前没有进行中的下载任务' }}</p>
      <p class="empty-hint">可在视频播放页「···」菜单中选择「缓存到本地」</p>
    </div>

    <div v-else class="download-list" data-testid="downloads-list">
      <article
        v-for="row in model.rows"
        :key="row.id"
        class="download-row"
        :class="{ 'is-completed': row.status === 'completed' }"
        :data-testid="`download-row-${row.id}`"
      >
        <button
          type="button"
          class="row-thumb-btn"
          tabindex="-1"
          aria-hidden="true"
          :disabled="row.status !== 'completed'"
          @click="row.status === 'completed' && emit('playOffline', row.raw)"
        >
          <span class="row-thumb">
            <img
              v-if="row.coverUrl && !brokenCovers[row.id]"
              :src="row.coverUrl"
              alt=""
              loading="lazy"
              @error="markCoverBroken(row.id)"
            />
          </span>
        </button>

        <button
          type="button"
          class="row-title-btn"
          :disabled="row.status !== 'completed'"
          :aria-label="row.status === 'completed' ? `离线播放 ${row.title}` : row.title"
          @click="row.status === 'completed' && emit('playOffline', row.raw)"
        >
          <span class="row-title">{{ row.title }}</span>
        </button>

        <div class="row-status">
          <span
            class="row-meta"
            :class="{ 'is-error': row.isError }"
            :title="row.isError ? row.metaLine : undefined"
          >
            {{ row.metaLine }}
          </span>
          <span
            v-if="row.status !== 'completed' && !row.isError"
            class="row-progress-track"
            aria-hidden="true"
          >
            <span
              class="row-progress-fill"
              data-testid="download-progress-fill"
              :style="{ width: `${row.progressPercent}%` }"
            />
          </span>
        </div>

        <div class="row-actions">
          <template v-if="row.status === 'completed'">
            <button
              type="button"
              class="row-icon-btn"
              aria-label="删除离线缓存"
              :disabled="model.busyIds.has(row.id)"
              :data-testid="`download-remove-${row.id}`"
              @click="emit('remove', row.id)"
            >
              <Trash2 aria-hidden="true" />
            </button>
          </template>

          <template v-else-if="row.status === 'failed'">
            <button
              type="button"
              class="row-text-btn"
              :disabled="model.busyIds.has(row.id)"
              :data-testid="`download-retry-${row.id}`"
              @click="emit('resume', row.id)"
            >
              <RotateCcw aria-hidden="true" />
              <span>重试</span>
            </button>
            <button
              type="button"
              class="row-icon-btn"
              aria-label="取消下载任务"
              :disabled="model.busyIds.has(row.id)"
              :data-testid="`download-cancel-${row.id}`"
              @click="emit('cancel', row.id)"
            >
              <X aria-hidden="true" />
            </button>
          </template>

          <template v-else>
            <button
              v-if="row.status === 'paused'"
              type="button"
              class="row-icon-btn"
              aria-label="继续下载"
              :disabled="model.busyIds.has(row.id)"
              :data-testid="`download-resume-${row.id}`"
              @click="emit('resume', row.id)"
            >
              <Play aria-hidden="true" />
            </button>
            <button
              v-else
              type="button"
              class="row-icon-btn"
              aria-label="暂停下载"
              :disabled="model.busyIds.has(row.id)"
              :data-testid="`download-pause-${row.id}`"
              @click="emit('pause', row.id)"
            >
              <Pause aria-hidden="true" />
            </button>
            <button
              type="button"
              class="row-icon-btn"
              aria-label="取消下载任务"
              :disabled="model.busyIds.has(row.id)"
              :data-testid="`download-cancel-${row.id}`"
              @click="emit('cancel', row.id)"
            >
              <X aria-hidden="true" />
            </button>
          </template>
        </div>
      </article>
    </div>

    <Transition name="dialog-motion">
      <ModalDialog
        v-if="clearDialogOpen"
        title="清空离线缓存"
        data-testid="downloads-clear-dialog"
        @close="clearDialogOpen = false"
      >
        <div class="confirm-body">
          <p>将删除全部 {{ model.totalItemsCount }} 项本地离线缓存与未完成任务，释放 {{ model.usedLabel }} 存储空间。此操作不可恢复。</p>
          <div class="confirm-actions">
            <UiButton @click="clearDialogOpen = false">取消</UiButton>
            <UiButton class="primary" data-testid="downloads-clear-confirm" @click="confirmClearAll">
              确认清空
            </UiButton>
          </div>
        </div>
      </ModalDialog>
    </Transition>
  </section>
</template>

<style scoped>
.downloads-page {
  width: min(100%, 48rem);
  margin: 0.5rem auto 1.5rem;
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 1.15rem;
  align-content: start;
  min-width: 0;
}

.downloads-header {
  display: grid;
  gap: 0.85rem;
  padding: 1.1rem 1.25rem;
  background: var(--surface-1);
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-lg, 16px);
  box-shadow: var(--shadow-sm);
  min-width: 0;
}

.header-top {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 0.65rem 1rem;
  min-width: 0;
}

.header-title-group {
  display: grid;
  gap: 0.25rem;
  min-width: 0;
}

.header-title-group h1 {
  margin: 0;
  font-size: var(--text-title, 1.25rem);
  font-weight: 600;
  letter-spacing: -0.015em;
  color: var(--ink);
}

.quota-summary {
  margin: 0;
  font-size: var(--text-meta, 0.8125rem);
  font-weight: 500;
  color: var(--muted);
  font-variant-numeric: tabular-nums;
}

.header-controls {
  display: inline-flex;
  align-items: center;
  gap: 0.5rem;
  flex-shrink: 0;
}

.quota-select {
  min-width: 6.75rem;
  font-size: var(--text-meta, 0.8125rem);
}

.clear-all-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-height: var(--ui-control-height, 2.25rem);
  padding: 0.35rem 0.75rem;
  border: 1px solid transparent;
  border-radius: var(--radius-pill, 999px);
  background: var(--danger-soft);
  color: var(--danger);
  font: inherit;
  font-size: var(--text-meta, 0.8125rem);
  font-weight: 500;
  white-space: nowrap;
  cursor: pointer;
  transition:
    background var(--motion-duration) var(--motion-easing),
    border-color var(--motion-duration) var(--motion-easing),
    opacity var(--motion-duration) var(--motion-easing);
}

.clear-all-btn:hover:not(:disabled) {
  border-color: var(--danger);
}

.clear-all-btn:active:not(:disabled) {
  opacity: 0.78;
}

.quota-bar-track {
  width: 100%;
  height: 0.375rem;
  border-radius: var(--radius-pill, 999px);
  background: var(--surface-2);
  overflow: hidden;
}

.quota-bar-fill {
  height: 100%;
  border-radius: var(--radius-pill, 999px);
  background: var(--cta-bg);
  transition: width var(--motion-duration) var(--motion-easing);
}

.quota-bar-fill.is-warning {
  background: var(--danger);
}

.quota-warning {
  margin: 0;
  font-size: var(--text-micro, 0.75rem);
  color: var(--danger);
}

.downloads-tabs-wrap {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 0.5rem;
  min-width: 0;
}

.play-all-offline-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 0.35rem;
  min-height: 2.25rem;
  padding: 0 0.85rem;
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-pill, 999px);
  background: var(--surface-2);
  color: var(--ink);
  font: inherit;
  font-size: var(--text-meta, 0.8125rem);
  font-weight: 500;
  white-space: nowrap;
  flex-shrink: 0;
  cursor: pointer;
  transition:
    background var(--motion-duration) var(--motion-easing),
    border-color var(--motion-duration) var(--motion-easing),
    opacity var(--motion-duration) var(--motion-easing);
}

.play-all-offline-btn:hover {
  background: var(--surface-hover);
  border-color: var(--border-strong);
}

.play-all-offline-btn:active {
  opacity: 0.8;
}

.play-all-offline-btn svg {
  width: 0.85rem;
  height: 0.85rem;
  flex-shrink: 0;
}

.downloads-tabs {
  display: inline-flex;
  align-items: center;
  gap: 0.2rem;
  padding: 0.2rem;
  background: var(--surface-2);
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-pill, 999px);
}

.downloads-tab {
  display: inline-flex;
  align-items: center;
  gap: 0.35rem;
  min-height: 2.125rem;
  padding: 0 0.9rem;
  border: 1px solid transparent;
  border-radius: var(--radius-pill, 999px);
  background: transparent;
  color: var(--muted);
  font: inherit;
  font-size: var(--text-meta, 0.8125rem);
  font-weight: 500;
  white-space: nowrap;
  cursor: pointer;
  transition:
    background var(--motion-duration) var(--motion-easing),
    color var(--motion-duration) var(--motion-easing),
    border-color var(--motion-duration) var(--motion-easing),
    box-shadow var(--motion-duration) var(--motion-easing);
}

.downloads-tab:hover {
  color: var(--ink);
}

.downloads-tab:active {
  opacity: 0.78;
}

.downloads-tab.is-active {
  background: var(--surface-1);
  color: var(--ink);
  font-weight: 600;
  border-color: var(--border-subtle);
  box-shadow: var(--shadow-sm);
}

:root[data-appearance="dark"] .downloads-tab.is-active {
  background: var(--surface-3);
  border-color: var(--border-strong);
}

@media (prefers-color-scheme: dark) {
  :root[data-appearance="system"] .downloads-tab.is-active {
    background: var(--surface-3);
    border-color: var(--border-strong);
  }
}

.tab-count {
  font-size: 0.74rem;
  color: var(--muted);
  font-variant-numeric: tabular-nums;
}

.inline-error {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 0.75rem;
  padding: 0.75rem 1rem;
  border-radius: var(--radius-md, 12px);
  background: var(--danger-soft);
  font-size: var(--text-meta, 0.8125rem);
  color: var(--danger);
}

.retry-inline {
  min-height: 2.25rem;
  padding: 0 0.75rem;
  border: 0;
  border-radius: var(--radius-pill, 999px);
  background: var(--surface-1);
  color: var(--ink);
  font: inherit;
  font-size: var(--text-micro, 0.75rem);
  font-weight: 500;
  cursor: pointer;
}

.skeleton-list,
.download-list {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  background: var(--surface-1);
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-lg, 16px);
  box-shadow: var(--shadow-sm);
  overflow: hidden;
  min-width: 0;
  contain: style;
}

.skeleton-row {
  display: grid;
  grid-template-columns: 6.5rem minmax(0, 1fr);
  gap: 0.9rem;
  padding: 0.9rem 1rem;
  border-top: 1px solid var(--border-subtle);
}

.skeleton-row:first-child {
  border-top: 0;
}

.empty-state {
  display: grid;
  justify-items: center;
  gap: 0.45rem;
  padding: 3rem 1.25rem;
  background: var(--surface-1);
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-lg, 16px);
  box-shadow: var(--shadow-sm);
  text-align: center;
  color: var(--ink-secondary);
  font-size: var(--text-body, 0.875rem);
}

.empty-hint {
  margin: 0;
  font-size: var(--text-micro, 0.75rem);
  color: var(--muted);
}

.download-row {
  position: relative;
  display: grid;
  grid-template-columns: 6.5rem minmax(0, 1fr) auto;
  grid-template-rows: auto auto;
  grid-template-areas:
    "thumb title actions"
    "thumb status actions";
  align-items: center;
  column-gap: 0.9rem;
  row-gap: 0.25rem;
  padding: 0.85rem 1rem;
  min-width: 0;
  transition: background var(--motion-duration) var(--motion-easing);
}

.download-row + .download-row::before {
  content: '';
  position: absolute;
  top: 0;
  left: 1rem;
  right: 0;
  height: 1px;
  background: var(--border-subtle);
  pointer-events: none;
}

.download-row.is-completed:hover {
  background: var(--surface-hover);
}

.row-thumb-btn,
.row-title-btn {
  display: block;
  padding: 0;
  border: 0;
  background: transparent;
  color: inherit;
  text-align: left;
  min-width: 0;
}

.row-thumb-btn {
  grid-area: thumb;
}

.row-title-btn {
  grid-area: title;
  align-self: end;
}

.row-thumb-btn:disabled,
.row-title-btn:disabled {
  opacity: 1;
  cursor: default;
}

.download-row.is-completed .row-thumb-btn,
.download-row.is-completed .row-title-btn {
  cursor: pointer;
}

.download-row.is-completed .row-thumb-btn:active,
.download-row.is-completed .row-title-btn:active {
  opacity: 0.8;
}

.row-thumb {
  position: relative;
  display: block;
  width: 6.5rem;
  aspect-ratio: 16 / 9;
  border-radius: var(--radius-sm, 10px);
  overflow: hidden;
  background: var(--surface-2);
  box-shadow: inset 0 0 0 1px var(--border-inner);
  flex-shrink: 0;
}

.row-thumb img {
  display: block;
  width: 100%;
  height: 100%;
  object-fit: cover;
}

.row-status {
  grid-area: status;
  align-self: start;
  display: grid;
  gap: 0.3rem;
  min-width: 0;
  overflow: hidden;
}

.row-title {
  font-size: var(--text-body, 0.875rem);
  font-weight: 500;
  color: var(--ink);
  line-height: 1.42;
  display: -webkit-box;
  -webkit-box-orient: vertical;
  -webkit-line-clamp: 2;
  overflow: hidden;
  overflow-wrap: anywhere;
}

.row-meta {
  font-size: var(--text-micro, 0.75rem);
  color: var(--muted);
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.row-meta.is-error {
  color: var(--danger);
  white-space: normal;
  line-height: 1.4;
  display: -webkit-box;
  -webkit-line-clamp: 2;
  -webkit-box-orient: vertical;
  overflow: hidden;
  overflow-wrap: anywhere;
}

.row-progress-track {
  display: block;
  width: 100%;
  height: 3px;
  border-radius: var(--radius-pill, 999px);
  background: var(--surface-2);
  overflow: hidden;
  margin-top: 0.15rem;
}

.row-progress-fill {
  display: block;
  height: 100%;
  border-radius: var(--radius-pill, 999px);
  background: var(--cta-bg);
  transition: width var(--motion-duration) var(--motion-easing);
}

.row-actions {
  grid-area: actions;
  display: inline-flex;
  align-items: center;
  justify-content: flex-end;
  gap: 0.25rem;
  flex-shrink: 0;
}

.row-icon-btn {
  display: grid;
  place-items: center;
  width: 2.25rem;
  min-width: 2.25rem;
  min-height: 2.25rem;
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

.row-icon-btn:hover:not(:disabled) {
  background: var(--surface-2);
  color: var(--ink);
}

.row-icon-btn:active:not(:disabled) {
  opacity: 0.75;
}

.row-icon-btn svg {
  width: 1rem;
  height: 1rem;
}

.row-text-btn {
  display: inline-flex;
  align-items: center;
  gap: 0.25rem;
  min-height: 2.25rem;
  padding: 0 0.75rem;
  border: 0;
  border-radius: var(--radius-pill, 999px);
  background: var(--surface-2);
  color: var(--ink);
  font: inherit;
  font-size: var(--text-micro, 0.75rem);
  font-weight: 500;
  cursor: pointer;
}

.row-text-btn:hover:not(:disabled) {
  background: var(--surface-hover);
}

.confirm-body {
  display: grid;
  gap: 1.25rem;
  font-size: var(--text-body, 0.875rem);
  color: var(--muted);
  line-height: 1.55;
}

.confirm-actions {
  display: flex;
  justify-content: flex-end;
  gap: 0.65rem;
}

@media (max-width: 750px) {
  .header-title-group h1 {
    position: absolute;
    width: 1px;
    height: 1px;
    padding: 0;
    margin: -1px;
    overflow: hidden;
    clip: rect(0, 0, 0, 0);
    white-space: nowrap;
    border: 0;
  }
}

@media (max-width: 600px) {
  .downloads-header {
    padding: 0.95rem 1rem;
  }
  .download-row {
    padding: 0.8rem 0.9rem;
  }
  .clear-all-btn,
  .downloads-tab,
  .play-all-offline-btn,
  .retry-inline,
  .row-text-btn,
  .row-icon-btn {
    min-height: 2.75rem;
  }
  .row-icon-btn {
    width: 2.75rem;
    min-width: 2.75rem;
  }
}

@media (max-width: 420px) {
  .header-controls {
    width: 100%;
    justify-content: space-between;
  }
  .download-row {
    grid-template-columns: 4.5rem minmax(0, 1fr) auto;
    grid-template-rows: auto auto;
    grid-template-areas:
      "thumb title title"
      "status status actions";
    column-gap: 0.65rem;
    row-gap: 0.5rem;
    padding: 0.85rem 0.9rem;
  }
  .row-title-btn {
    align-self: center;
  }
  .row-status {
    align-self: center;
  }
  .row-thumb {
    width: 4.5rem;
    border-radius: 8px;
  }
  .row-actions {
    gap: 0.15rem;
  }
}

@media (max-width: 380px) {
  .downloads-tabs-wrap {
    gap: 0.375rem;
  }
  .downloads-tabs {
    padding: 0.15rem;
    gap: 0.125rem;
  }
  .downloads-tab {
    padding: 0 0.55rem;
    gap: 0.25rem;
    font-size: 0.75rem;
    min-height: 2.25rem;
  }
  .play-all-offline-btn {
    padding: 0 0.65rem;
    gap: 0.25rem;
    font-size: 0.75rem;
    min-height: 2.25rem;
  }
}

@media (prefers-reduced-motion: reduce) {
  .quota-bar-fill,
  .row-progress-fill {
    transition: none;
  }
}
</style>
