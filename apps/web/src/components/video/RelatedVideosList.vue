<script setup lang="ts">
import { ref } from 'vue'
import { RotateCcw } from '@lucide/vue'
import MediaCover from '@/components/media/MediaCover.vue'
import { UiButton, UiSkeleton, UiSwitch } from '@/components/ui'
import { useServices } from '@/services/context'
import { useMediaStore } from '@/stores/media'
import { useQueueStore } from '@/stores/queue'
import { useSettingsStore } from '@/stores/settings'
import type { VideoCardModel } from '@/types/app'

defineProps<{
  items: VideoCardModel[]
  status: 'loading' | 'ready' | 'error'
}>()

const emit = defineEmits<{
  retry: []
  openVideo: [video: VideoCardModel]
  openSpace: [mid: string]
}>()

const services = useServices()
const queueStore = useQueueStore()
const settingsStore = useSettingsStore()
const mediaStore = useMediaStore()

const autoNextPending = ref(false)
const toggleError = ref('')

async function handleAutoNextChange(enabled: boolean) {
  if (autoNextPending.value) return
  const previous = queueStore.autoNext
  toggleError.value = ''
  queueStore.setAutoNext(enabled)
  settingsStore.patch({ autoNext: enabled })
  autoNextPending.value = true
  try {
    await services.settings.update({ autoNext: enabled })
  } catch {
    queueStore.setAutoNext(previous)
    settingsStore.patch({ autoNext: previous })
    toggleError.value = '自动连播设置保存失败'
  } finally {
    autoNextPending.value = false
  }
}

function openRelated(item: VideoCardModel) {
  mediaStore.remember({
    mediaKey: item.videoId,
    title: item.title,
    authorName: item.authorName,
    coverUrl: item.coverId,
  })
  emit('openVideo', item)
}

function openAuthor(item: VideoCardModel) {
  if (!item.authorId) return
  emit('openSpace', item.authorId)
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

function formatPlayCount(count: number): string {
  if (count >= 100_000_000) return `${(count / 100_000_000).toFixed(1).replace(/\.0$/, '')}亿`
  if (count >= 10_000) return `${(count / 10_000).toFixed(1).replace(/\.0$/, '')}万`
  return String(count)
}
</script>

<template>
  <section class="related-panel" aria-label="相关推荐">
    <header class="related-header">
      <h2>相关推荐</h2>
      <label class="auto-next-control">
        <span>自动连播</span>
        <UiSwitch
          aria-label="自动连播"
          :model-value="queueStore.autoNext"
          :disabled="autoNextPending"
          @update:model-value="handleAutoNextChange"
        />
      </label>
    </header>

    <p v-if="toggleError" class="toggle-error" role="alert">{{ toggleError }}</p>

    <div v-if="status === 'loading'" class="related-skeletons" aria-busy="true">
      <div v-for="i in 5" :key="i" class="related-skeleton-row">
        <UiSkeleton cover label="正在加载相关推荐" />
        <UiSkeleton :lines="2" label="正在加载视频标题" />
      </div>
    </div>

    <div v-else-if="status === 'error'" class="related-error" role="alert">
      <p>相关推荐加载失败</p>
      <UiButton @click="emit('retry')">
        <RotateCcw />
        <span>重试</span>
      </UiButton>
    </div>

    <p v-else-if="!items.length" class="related-empty">暂无相关推荐</p>

    <ul v-else class="related-list">
      <li v-for="item in items" :key="item.videoId" class="related-card">
        <button
          type="button"
          class="cover-trigger"
          :aria-label="`播放 ${item.title}`"
          @click="openRelated(item)"
        >
          <MediaCover
            class="related-cover"
            presentation="preview"
            :media-key="item.videoId"
            :src="item.coverId"
            :alt="item.title"
            lazy
          >
            <span class="duration-badge">{{ formatDuration(item.durationMs) }}</span>
          </MediaCover>
        </button>

        <div class="related-info">
          <button
            type="button"
            class="title-trigger"
            @click="openRelated(item)"
          >
            <span class="title-clamp">{{ item.title }}</span>
          </button>

          <div class="related-meta">
            <button
              v-if="item.authorId"
              type="button"
              class="author-trigger"
              @click="openAuthor(item)"
            >
              {{ item.authorName }}
            </button>
            <span v-else class="author-plain">{{ item.authorName }}</span>
            <span class="meta-dot" aria-hidden="true">·</span>
            <span class="play-meta">{{ formatPlayCount(item.plays) }}播放</span>
          </div>
        </div>
      </li>
    </ul>
  </section>
</template>

<style scoped>
.related-panel {
  display: grid;
  gap: .5rem;
  min-width: 0;
}

.related-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: .75rem;
  min-height: 2.25rem;
  padding-bottom: .35rem;
  border-bottom: 1px solid var(--border-subtle);
}

.related-header h2 {
  margin: 0;
  font-size: var(--text-body, .875rem);
  font-weight: 600;
  color: var(--ink);
}

.auto-next-control {
  display: inline-flex;
  align-items: center;
  gap: .45rem;
  font-size: var(--text-micro, .75rem);
  color: var(--muted);
  cursor: pointer;
}

.toggle-error {
  font-size: var(--text-micro, .75rem);
  color: var(--danger);
}

.related-skeletons {
  display: grid;
  gap: .25rem;
}

.related-skeleton-row {
  display: grid;
  grid-template-columns: 7.5rem minmax(0, 1fr);
  gap: .65rem;
  align-items: start;
  padding: .5rem;
}

.related-error {
  display: grid;
  justify-items: center;
  gap: .65rem;
  padding: 1.5rem .75rem;
  color: var(--muted);
  font-size: var(--text-meta, .8125rem);
  text-align: center;
}

.related-empty {
  padding: 1.25rem 0;
  color: var(--muted);
  font-size: var(--text-meta, .8125rem);
  text-align: center;
}

.related-list {
  display: grid;
  gap: .25rem;
  margin: 0 -.5rem;
  padding: 0;
  list-style: none;
}

.related-card {
  display: grid;
  grid-template-columns: 7.5rem minmax(0, 1fr);
  gap: .65rem;
  align-items: start;
  padding: .5rem;
  border: 0;
  border-radius: var(--radius-sm, 10px);
  transition: background var(--motion-duration) var(--motion-easing);
}

.related-card:hover {
  background: var(--surface-2);
}

.cover-trigger {
  display: block;
  width: 100%;
  min-height: 0;
  padding: 0;
  border: 0;
  border-radius: 8px;
  background: transparent;
  cursor: pointer;
}

.cover-trigger:hover {
  background: transparent;
}

.related-cover {
  position: relative;
  display: block;
  width: 100%;
  aspect-ratio: 16 / 9;
  overflow: hidden;
  border-radius: 8px;
  background: var(--surface-2);
  box-shadow: 0 0 0 1px var(--border-inner);
  contain: layout paint;
}

.duration-badge {
  position: absolute;
  right: .3rem;
  bottom: .3rem;
  padding: .08rem .35rem;
  border-radius: 5px;
  background: var(--media-badge-bg, rgba(14, 15, 18, 0.78));
  color: #fff;
  font-size: .6875rem;
  font-weight: 500;
  font-variant-numeric: tabular-nums;
  line-height: 1.3;
}

.related-info {
  min-width: 0;
  display: grid;
  gap: .28rem;
  align-content: start;
}

.title-trigger {
  display: flex;
  align-items: flex-start;
  justify-content: flex-start;
  width: 100%;
  min-height: 2.5rem;
  margin: -.15rem 0;
  padding: .15rem 0;
  border: 0;
  border-radius: 0;
  background: transparent;
  color: var(--ink);
  font-size: var(--text-meta, .8125rem);
  font-weight: 500;
  line-height: 1.42;
  text-align: left;
  cursor: pointer;
}

.title-clamp {
  display: -webkit-box;
  -webkit-line-clamp: 2;
  -webkit-box-orient: vertical;
  overflow: hidden;
  min-width: 0;
}

.title-trigger:hover {
  background: transparent;
  color: var(--ink);
}

.title-trigger:active:not(:disabled) {
  opacity: .76;
}

.related-meta {
  position: relative;
  z-index: 1;
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: .15rem .35rem;
  min-width: 0;
  font-size: var(--text-micro, .75rem);
  color: var(--muted);
  line-height: 1.4;
}

.author-trigger,
.author-plain {
  font-size: var(--text-micro, .75rem);
  color: var(--muted);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  max-width: 9rem;
}

.author-trigger {
  display: inline-flex;
  align-items: center;
  min-height: 2.5rem;
  margin: -.55rem 0;
  padding: 0;
  border: 0;
  border-radius: 0;
  background: transparent;
  text-align: left;
  justify-content: flex-start;
  cursor: pointer;
}

.author-trigger:hover {
  background: transparent;
  color: var(--ink);
}

.author-trigger:active:not(:disabled) {
  opacity: .78;
  color: var(--ink);
}

@media (max-width: 600px), (pointer: coarse) {
  .related-list {
    margin: 0;
  }

  .title-trigger {
    min-height: 2.75rem;
    margin: -.25rem 0;
    padding: .25rem 0;
  }

  .author-trigger {
    min-height: 2.75rem;
    margin: -.65rem 0;
  }
}

.meta-dot {
  color: var(--ink-tertiary);
}

.play-meta {
  font-size: var(--text-micro, .75rem);
  color: var(--muted);
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}
</style>
