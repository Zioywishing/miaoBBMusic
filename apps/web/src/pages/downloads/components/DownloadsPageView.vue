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
          class="row-main"
          :disabled="row.status !== 'completed'"
          :aria-label="row.status === 'completed' ? `离线播放 ${row.title}` : row.title"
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

          <span class="row-info">
            <span class="row-title">{{ row.title }}</span>
            <span class="row-meta" :class="{ 'is-error': row.isError }">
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
          </span>
        </button>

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
  margin: 0 auto;
  display: grid;
  gap: 1.15rem;
  align-content: start;
  min-width: 0;
}

.downloads-header {
  display: grid;
  gap: .65rem;
  min-width: 0;
}
.header-top {
  display: flex;
  flex-wrap: wrap;
  align-items: flex-end;
  justify-content: space-between;
  gap: .65rem 1rem;
  min-width: 0;
}
.header-title-group {
  display: grid;
  gap: .2rem;
  min-width: 0;
}
.quota-summary {
  font-size: .78rem;
  color: var(--muted);
  font-variant-numeric: tabular-nums;
}
.header-controls {
  display: inline-flex;
  align-items: center;
  gap: .65rem;
  flex-shrink: 0;
}
.quota-select {
  min-width: 6.5rem;
  font-size: .8rem;
}
.clear-all-btn {
  display: inline-flex;
  align-items: center;
  min-height: 2.5rem;
  padding: 0 .35rem;
  border: 0;
  background: transparent;
  color: var(--muted);
  font-size: .82rem;
  white-space: nowrap;
}
.clear-all-btn:hover:not(:disabled) { background: var(--soft); color: var(--ink); }
.clear-all-btn:active:not(:disabled) { opacity: .78; }

.quota-bar-track {
  width: 100%;
  height: 2px;
  background: var(--line);
  overflow: hidden;
}
.quota-bar-fill {
  height: 100%;
  background: var(--ink);
  transition: width var(--motion-duration) var(--motion-easing);
}
.quota-bar-fill.is-warning {
  background: var(--error, #b44137);
}
.quota-warning {
  margin: 0;
  font-size: .76rem;
  color: var(--error, #b44137);
}

.downloads-tabs-wrap {
  border-bottom: 1px solid var(--line);
  min-width: 0;
}
.downloads-tabs {
  display: flex;
  align-items: center;
  gap: 1.5rem;
}
.downloads-tab {
  position: relative;
  display: inline-flex;
  align-items: center;
  gap: .35rem;
  min-height: 2.5rem;
  padding: .45rem .05rem;
  border: 0;
  border-radius: 0;
  background: transparent;
  color: var(--muted);
  font-size: .88rem;
  font-weight: 450;
  white-space: nowrap;
}
.downloads-tab:hover { background: transparent; color: var(--ink); }
.downloads-tab:active { background: transparent; opacity: .78; }
.downloads-tab.is-active { color: var(--ink); font-weight: 600; }
.downloads-tab::after {
  content: '';
  position: absolute;
  left: 0;
  right: 0;
  bottom: 0;
  height: 1.5px;
  background: var(--ink);
  transform: scaleX(0);
  transform-origin: center;
  transition: transform var(--motion-duration) var(--motion-easing);
}
.downloads-tab.is-active::after { transform: scaleX(1); }
.tab-count {
  font-size: .76rem;
  color: var(--muted);
  font-variant-numeric: tabular-nums;
}

.inline-error {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: .75rem;
  padding: .5rem 0;
  border-bottom: 1px solid var(--line);
  font-size: .8rem;
  color: var(--error, #b44137);
}
.retry-inline {
  min-height: 2.5rem;
  padding: 0 .35rem;
  border: 0;
  background: transparent;
  color: var(--ink);
  font-size: .8rem;
  text-decoration: underline;
  text-underline-offset: .25em;
}

.skeleton-list { display: grid; }
.skeleton-row {
  display: grid;
  grid-template-columns: 6rem minmax(0, 1fr);
  gap: .85rem;
  padding: .85rem 0;
  border-bottom: 1px solid var(--line);
}

.empty-hint {
  font-size: .78rem;
  color: var(--muted);
}

.download-list { display: grid; min-width: 0; }
.download-row {
  display: grid;
  grid-template-columns: minmax(0, 1fr) auto;
  align-items: center;
  gap: .6rem;
  padding: .85rem 0;
  border-bottom: 1px solid var(--line);
  min-width: 0;
}

.row-main {
  display: grid;
  grid-template-columns: 6rem minmax(0, 1fr);
  align-items: center;
  gap: .85rem;
  width: 100%;
  min-width: 0;
  padding: .15rem .2rem .15rem 0;
  border: 0;
  border-radius: var(--ui-radius, .25rem);
  background: transparent;
  color: inherit;
  text-align: left;
}
.row-main:disabled { opacity: 1; cursor: default; }
.download-row.is-completed .row-main { cursor: pointer; }
.download-row.is-completed .row-main:hover { background: var(--soft); }
.download-row.is-completed .row-main:active { opacity: .78; }

.row-thumb {
  display: block;
  width: 6rem;
  height: 3.375rem;
  border-radius: .2rem;
  overflow: hidden;
  background: var(--soft);
  border: 1px solid var(--line);
  flex-shrink: 0;
}
.row-thumb img { display: block; width: 100%; height: 100%; object-fit: cover; }

.row-info {
  display: grid;
  gap: .3rem;
  min-width: 0;
  overflow: hidden;
}
.row-title {
  font-size: .88rem;
  font-weight: 550;
  color: var(--ink);
  line-height: 1.4;
  display: -webkit-box;
  -webkit-box-orient: vertical;
  -webkit-line-clamp: 2;
  overflow: hidden;
  overflow-wrap: anywhere;
}
.row-meta {
  font-size: .76rem;
  color: var(--muted);
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
.row-meta.is-error {
  color: var(--error, #b44137);
}

.row-progress-track {
  display: block;
  width: 100%;
  height: 1.5px;
  background: var(--line);
  overflow: hidden;
  margin-top: .1rem;
}
.row-progress-fill {
  display: block;
  height: 100%;
  background: var(--ink);
  transition: width var(--motion-duration) var(--motion-easing);
}

.row-actions {
  display: inline-flex;
  align-items: center;
  gap: .15rem;
  flex-shrink: 0;
}
.row-icon-btn {
  display: grid;
  place-items: center;
  width: 2.5rem;
  min-width: 2.5rem;
  min-height: 2.5rem;
  padding: 0;
  border: 0;
  border-radius: .25rem;
  background: transparent;
  color: var(--muted);
}
.row-icon-btn:hover:not(:disabled) { background: var(--soft); color: var(--ink); }
.row-icon-btn:active:not(:disabled) { background: var(--soft); opacity: .78; }

.row-text-btn {
  display: inline-flex;
  align-items: center;
  gap: .25rem;
  min-height: 2.5rem;
  padding: 0 .45rem;
  border: 0;
  background: transparent;
  color: var(--ink);
  font-size: .78rem;
  text-decoration: underline;
  text-underline-offset: .25em;
}
.row-text-btn:hover:not(:disabled) { background: var(--soft); }

.confirm-body {
  display: grid;
  gap: 1.25rem;
  font-size: .86rem;
  color: var(--muted);
  line-height: 1.55;
}
.confirm-actions {
  display: flex;
  justify-content: flex-end;
  gap: .65rem;
}

@media (max-width: 600px) {
  .clear-all-btn,
  .downloads-tab,
  .retry-inline,
  .row-text-btn,
  .row-icon-btn { min-height: 2.75rem; }
  .row-icon-btn { width: 2.75rem; min-width: 2.75rem; }
}

@media (max-width: 360px) {
  .download-row { gap: .3rem; }
  .row-main { grid-template-columns: 4.5rem minmax(0, 1fr); gap: .55rem; }
  .row-thumb { width: 4.5rem; height: 2.5rem; }
  .row-actions { gap: 0; }
}

@media (prefers-reduced-motion: reduce) {
  .quota-bar-fill,
  .row-progress-fill,
  .downloads-tab::after { transition: none; }
}
</style>
