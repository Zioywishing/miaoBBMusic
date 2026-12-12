<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { ListOrdered, Repeat, Repeat1, Shuffle, X } from '@lucide/vue'
import { UiButton, UiEmptyState, UiIconButton } from '@/components/ui'
import { useServices } from '@/services/context'
import { useQueueStore } from '@/stores/queue'
import { useSettingsStore } from '@/stores/settings'
import type { PlayMode, QueueItem } from '@/types/queue'

export interface WatchPartItem {
  partId: string
  label: string
  durationLabel: string
}

const props = withDefaults(
  defineProps<{
    videoId: string
    parts: WatchPartItem[]
    activePartId?: string
    playPending?: string
    alwaysShow?: boolean
  }>(),
  {
    activePartId: '',
    playPending: '',
    alwaysShow: false,
  },
)

const emit = defineEmits<{
  playPart: [partId: string]
  openQueueItem: [item: QueueItem, index: number]
}>()

const services = useServices()
const queueStore = useQueueStore()
const settingsStore = useSettingsStore()

const hasMultipart = computed(() => props.parts.length > 1)
const hasQueue = computed(() => queueStore.items.length > 0)
const showPanel = computed(() => props.alwaysShow || hasMultipart.value || hasQueue.value)
const showToggle = computed(() => hasMultipart.value && hasQueue.value)

const activeTab = ref<'parts' | 'queue'>(hasMultipart.value ? 'parts' : 'queue')
const modePending = ref(false)
const modeError = ref('')

watch(
  [hasMultipart, hasQueue],
  ([multi, queued]) => {
    if (multi && !queued) {
      activeTab.value = 'parts'
    } else if (!multi && queued) {
      activeTab.value = 'queue'
    }
  },
  { immediate: true },
)

const effectiveTab = computed<'parts' | 'queue'>(() => {
  if (showToggle.value) return activeTab.value
  if (hasMultipart.value) return 'parts'
  if (hasQueue.value) return 'queue'
  return props.parts.length > 0 ? 'parts' : 'queue'
})

const displayQueuePosition = computed(() => {
  if (!queueStore.items.length) return '0/0'
  const index = queueStore.currentIndex >= 0 ? queueStore.currentIndex + 1 : 0
  return `${index}/${queueStore.items.length}`
})

const playModeLabel = computed(() => {
  switch (queueStore.playMode) {
    case 'loop':
      return '列表循环'
    case 'single':
      return '单曲循环'
    case 'shuffle':
      return '随机'
    default:
      return '顺序'
  }
})

async function handleCyclePlayMode() {
  if (modePending.value) return
  const previous: PlayMode = queueStore.playMode
  modeError.value = ''
  const next = queueStore.cyclePlayMode()
  settingsStore.patch({ playMode: next })
  modePending.value = true
  try {
    await services.settings.update({ playMode: next })
  } catch {
    queueStore.setPlayMode(previous)
    settingsStore.patch({ playMode: previous })
    modeError.value = '播放模式保存失败'
  } finally {
    modePending.value = false
  }
}

function isQueueItemActive(item: QueueItem, index: number): boolean {
  if (queueStore.currentIndex === index) return true
  if (item.videoId !== props.videoId) return false
  return !item.partId || !props.activePartId || item.partId === props.activePartId
}

function formatDuration(ms: number): string {
  const totalSec = Math.max(0, Math.floor(ms / 1000))
  const hours = Math.floor(totalSec / 3600)
  const mins = Math.floor((totalSec % 3600) / 60)
  const secs = totalSec % 60
  if (hours > 0) {
    return `${hours}:${String(mins).padStart(2, '0')}:${String(secs).padStart(2, '0')}`
  }
  return `${String(mins).padStart(2, '0')}:${String(secs).padStart(2, '0')}`
}
</script>

<template>
  <section v-if="showPanel" class="queue-panel" aria-label="分P与播放队列">
    <header class="panel-header">
      <div v-if="showToggle" class="editorial-tabs" role="tablist" aria-label="切换分P与播放队列">
        <button
          type="button"
          role="tab"
          class="editorial-tab"
          :class="{ 'is-active': activeTab === 'parts' }"
          :aria-selected="activeTab === 'parts'"
          @click="activeTab = 'parts'"
        >
          分 P <span class="tab-count">{{ parts.length }}</span>
        </button>
        <button
          type="button"
          role="tab"
          class="editorial-tab"
          :class="{ 'is-active': activeTab === 'queue' }"
          :aria-selected="activeTab === 'queue'"
          @click="activeTab = 'queue'"
        >
          播放队列 <span class="tab-count">{{ queueStore.items.length }}</span>
        </button>
      </div>
      <template v-else-if="effectiveTab === 'parts'">
        <h2>分 P 列表</h2>
        <span class="panel-count">共 {{ parts.length }} P</span>
      </template>
      <template v-else>
        <h2>播放队列</h2>
        <span class="panel-count">{{ displayQueuePosition }}</span>
      </template>
    </header>

    <div v-if="effectiveTab === 'parts'" class="parts-list" aria-label="分 P 列表">
      <UiButton
        v-for="(part, index) in parts"
        :key="part.partId"
        class="part-row"
        :class="{ active: part.partId === activePartId }"
        :aria-label="`播放分P ${part.label}`"
        :aria-current="part.partId === activePartId ? 'true' : undefined"
        :loading="playPending === part.partId"
        @click="emit('playPart', part.partId)"
      >
        <span class="row-index">{{ index + 1 }}</span>
        <span class="row-title">{{ part.label }}</span>
        <span class="row-time">{{ part.durationLabel }}</span>
      </UiButton>
    </div>

    <div v-else class="queue-content">
      <div v-if="hasQueue" class="queue-toolbar">
        <span class="queue-progress">{{ displayQueuePosition }}</span>
        <div class="queue-controls">
          <UiButton
            class="text-button mode-btn"
            :disabled="modePending"
            :aria-label="`切换播放模式，当前${playModeLabel}`"
            @click="handleCyclePlayMode"
          >
            <Repeat v-if="queueStore.playMode === 'loop'" />
            <Repeat1 v-else-if="queueStore.playMode === 'single'" />
            <Shuffle v-else-if="queueStore.playMode === 'shuffle'" />
            <ListOrdered v-else />
            <span>{{ playModeLabel }}</span>
          </UiButton>
          <UiButton
            class="text-button clear-btn"
            aria-label="清空播放队列"
            @click="queueStore.clear()"
          >
            清空
          </UiButton>
        </div>
      </div>

      <p v-if="modeError" class="mode-error" role="alert">{{ modeError }}</p>

      <ul v-if="hasQueue" class="queue-list">
        <li
          v-for="(item, index) in queueStore.items"
          :key="`${item.videoId}-${item.partId}-${index}`"
          class="queue-row"
          :class="{ active: isQueueItemActive(item, index) }"
        >
          <button
            type="button"
            class="queue-select"
            :aria-current="isQueueItemActive(item, index) ? 'true' : undefined"
            @click="emit('openQueueItem', item, index)"
          >
            <span class="row-index">{{ index + 1 }}</span>
            <span class="queue-text">
              <strong class="row-title">{{ item.title }}</strong>
              <small class="row-sub">{{ item.authorName }}</small>
            </span>
            <span v-if="item.durationMs > 0" class="row-time">{{ formatDuration(item.durationMs) }}</span>
          </button>
          <UiIconButton
            class="remove-btn"
            :aria-label="`从队列移除 ${item.title}`"
            @click="queueStore.removeAt(index)"
          >
            <X />
          </UiIconButton>
        </li>
      </ul>

      <UiEmptyState v-else>
        播放队列为空，可在收藏夹或视频互动栏点击“队列”添加
      </UiEmptyState>
    </div>
  </section>
</template>

<style scoped>
.queue-panel {
  display: grid;
  gap: .5rem;
  min-width: 0;
}

.panel-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: .75rem;
  min-height: 2.5rem;
  border-bottom: 1px solid var(--line);
}

.panel-header h2 {
  font-size: .88rem;
  font-weight: 550;
  color: var(--ink);
}

.panel-count {
  font-size: .75rem;
  color: var(--muted);
  font-variant-numeric: tabular-nums;
}

.editorial-tabs {
  display: flex;
  align-items: center;
  gap: 1.25rem;
  min-width: 0;
}

.editorial-tab {
  position: relative;
  display: inline-flex;
  align-items: center;
  gap: .3rem;
  min-height: 2.5rem;
  padding: .45rem 0;
  border: 0;
  border-radius: 0;
  background: transparent;
  color: var(--muted);
  font-size: .84rem;
  font-weight: 450;
  white-space: nowrap;
  transition: color var(--motion-duration) var(--motion-easing);
}

.editorial-tab:hover {
  background: transparent;
  color: var(--ink);
}

.editorial-tab:active:not(:disabled) {
  background: var(--soft);
  opacity: .78;
}

.editorial-tab.is-active {
  color: var(--ink);
  font-weight: 550;
}

.editorial-tab::after {
  content: '';
  position: absolute;
  left: 0;
  right: 0;
  bottom: -1px;
  height: 1.5px;
  background: var(--ink);
  transform: scaleX(0);
  transform-origin: center;
  transition: transform var(--motion-duration) var(--motion-easing);
}

.editorial-tab.is-active::after {
  transform: scaleX(1);
}

.tab-count {
  font-size: .74rem;
  color: var(--muted);
  font-variant-numeric: tabular-nums;
}

.parts-list {
  display: grid;
  max-height: 20rem;
  overflow-y: auto;
}

.part-row {
  width: 100%;
  min-height: 2.75rem;
  display: grid;
  grid-template-columns: 1.5rem minmax(0, 1fr) auto;
  align-items: center;
  text-align: left;
  justify-content: start;
  gap: .5rem;
  padding: .45rem .5rem;
  border: 0;
  border-left: 2px solid transparent;
  border-bottom: 1px solid var(--line);
  border-radius: 0;
  background: transparent;
  font-size: .83rem;
}

.part-row:hover:not(:disabled) {
  background: var(--soft);
}

.part-row:active:not(:disabled) {
  background: var(--soft);
  opacity: .78;
}

.part-row.active {
  border-left-color: var(--ink);
  background: var(--soft);
  font-weight: 600;
}

.row-index {
  color: var(--muted);
  font-size: .74rem;
  font-variant-numeric: tabular-nums;
}

.row-title {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-weight: inherit;
}

.row-time {
  color: var(--muted);
  font-size: .72rem;
  font-variant-numeric: tabular-nums;
}

.queue-content {
  display: grid;
  gap: .35rem;
}

.queue-toolbar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: .5rem;
  padding-bottom: .25rem;
  border-bottom: 1px solid var(--line);
}

.queue-progress {
  font-size: .75rem;
  color: var(--muted);
  font-variant-numeric: tabular-nums;
}

.queue-controls {
  display: inline-flex;
  align-items: center;
  gap: .25rem;
}

.mode-btn,
.clear-btn {
  min-height: 2.5rem;
  padding: .35rem .5rem;
  font-size: .78rem;
  color: var(--muted);
}

.mode-btn:hover:not(:disabled),
.clear-btn:hover:not(:disabled) {
  background: var(--soft);
  color: var(--ink);
}

.mode-btn:active:not(:disabled),
.clear-btn:active:not(:disabled) {
  background: var(--soft);
  opacity: .78;
}

.mode-btn svg {
  width: .9rem;
  height: .9rem;
}

.mode-error {
  font-size: .76rem;
  color: #b44137;
}

.queue-list {
  display: grid;
  margin: 0;
  padding: 0;
  list-style: none;
  max-height: 20rem;
  overflow-y: auto;
}

.queue-row {
  display: grid;
  grid-template-columns: minmax(0, 1fr) auto;
  align-items: center;
  border-left: 2px solid transparent;
  border-bottom: 1px solid var(--line);
}

.queue-row.active {
  border-left-color: var(--ink);
  background: var(--soft);
}

.queue-select {
  display: grid;
  grid-template-columns: 1.4rem minmax(0, 1fr) auto;
  align-items: center;
  gap: .5rem;
  width: 100%;
  min-height: 3rem;
  padding: .45rem .5rem;
  border: 0;
  border-radius: 0;
  background: transparent;
  text-align: left;
  justify-content: start;
}

.queue-select:hover {
  background: var(--soft);
}

.queue-select:active:not(:disabled) {
  background: var(--soft);
  opacity: .78;
}

.queue-text {
  min-width: 0;
  display: grid;
  gap: .1rem;
}

.queue-text .row-title {
  font-size: .82rem;
  font-weight: 500;
}

.queue-row.active .queue-text .row-title {
  font-weight: 600;
}

.row-sub {
  font-size: .72rem;
  color: var(--muted);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.remove-btn {
  width: 2.5rem;
  min-width: 2.5rem;
  min-height: 2.5rem;
  padding: .45rem;
  color: var(--muted);
}

.remove-btn:hover {
  color: var(--ink);
}

.remove-btn:active:not(:disabled) {
  background: var(--soft);
  opacity: .78;
}

.remove-btn svg {
  width: .9rem;
  height: .9rem;
}

@media (max-width: 600px) {
  .editorial-tab,
  .remove-btn {
    min-height: 2.75rem;
  }

  .remove-btn {
    width: 2.75rem;
    min-width: 2.75rem;
  }
}
</style>
