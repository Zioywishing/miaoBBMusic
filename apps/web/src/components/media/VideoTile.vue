<script setup lang="ts">
import { computed, inject } from 'vue'
import { routerKey } from 'vue-router'
import MediaCover from '@/components/media/MediaCover.vue'
import { useMediaStore } from '@/stores/media'

export interface VideoTileItem {
  videoId: string
  title: string
  authorName: string
  coverUrl: string
  durationLabel: string
  playCountLabel?: string
  danmakuLabel?: string
  rcmdReason?: string
  authorId?: string | null
  progressPercent?: number
}

const props = defineProps<{
  video: VideoTileItem
  playCountLabel?: string
  danmakuLabel?: string
  rcmdReason?: string
  authorId?: string
  progressPercent?: number
}>()

const emit = defineEmits<{ open: [videoId: string]; openAuthor: [authorId: string] }>()
const media = useMediaStore()
const router = inject(routerKey, undefined)

const resolvedAuthorId = computed(() => (props.authorId ?? props.video.authorId ?? '').trim())
const resolvedPlayCount = computed(() => {
  const raw = (props.playCountLabel ?? props.video.playCountLabel ?? '').trim()
  if (!raw) return ''
  return raw.endsWith('播放') || raw.endsWith('次') ? raw : `${raw}播放`
})
const resolvedDanmaku = computed(() => {
  const raw = (props.danmakuLabel ?? props.video.danmakuLabel ?? '').trim()
  if (!raw) return ''
  return raw.endsWith('弹幕') ? raw : `${raw}弹幕`
})
const resolvedRcmdReason = computed(() => (props.rcmdReason ?? props.video.rcmdReason ?? '').trim())
const resolvedProgress = computed(() => {
  const raw = props.progressPercent ?? props.video.progressPercent ?? 0
  if (!Number.isFinite(raw) || raw <= 0) return 0
  return Math.min(100, Math.max(0, raw))
})

function open() {
  media.remember({
    mediaKey: props.video.videoId,
    title: props.video.title,
    authorName: props.video.authorName,
    coverUrl: props.video.coverUrl,
  })
  emit('open', props.video.videoId)
}

function openAuthor() {
  const mid = resolvedAuthorId.value
  if (!mid) return
  emit('openAuthor', mid)
  if (router) void router.push(`/space/${encodeURIComponent(mid)}`)
}
</script>
<template>
  <article class="video-tile" :class="{ 'has-actions': !!$slots.actions }" data-testid="video-card" @click="open">
    <button type="button" class="video-cover-btn" tabindex="-1" :aria-label="video.title" @click.stop="open">
      <MediaCover class="cover" :media-key="video.videoId" :src="video.coverUrl" lazy>
        <span v-if="video.durationLabel" class="duration-badge" :class="{ 'above-progress': resolvedProgress > 0 }">{{ video.durationLabel }}</span>
        <span v-if="resolvedProgress > 0" class="cover-progress" aria-hidden="true">
          <span class="cover-progress-fill" :style="{ width: `${resolvedProgress}%` }"></span>
        </span>
      </MediaCover>
    </button>
    <div class="caption">
      <button type="button" class="title-btn" @click.stop="open">
        <strong>{{ video.title }}</strong>
      </button>
      <div class="meta-row">
        <button
          v-if="resolvedAuthorId"
          type="button"
          class="author-link"
          :aria-label="`查看 ${video.authorName} 的空间`"
          @click.stop="openAuthor"
        >{{ video.authorName }}</button>
        <small v-else class="author-name">{{ video.authorName }}</small>
        <span v-if="resolvedPlayCount" class="meta-stat">{{ resolvedPlayCount }}</span>
        <span v-if="resolvedDanmaku" class="meta-stat">{{ resolvedDanmaku }}</span>
        <span v-if="resolvedRcmdReason" class="rcmd-pill">{{ resolvedRcmdReason }}</span>
      </div>
      <div v-if="$slots.meta" class="tile-meta"><slot name="meta" /></div>
    </div>
    <div v-if="$slots.actions" class="tile-actions" @click.stop><slot name="actions" /></div>
  </article>
</template>
<style scoped>
.video-tile { position: relative; min-width: 0; display: flex; flex-direction: column; cursor: pointer; contain: layout style; content-visibility: auto; contain-intrinsic-size: auto 16rem; overflow-clip-margin: 6px; }
.video-cover-btn { display: block; width: 100%; min-height: 0; padding: 0; border: 0; background: transparent; border-radius: 0; }
.video-cover-btn:hover { background: transparent; }
.cover { position: relative; display: block; width: 100%; aspect-ratio: 16/9; overflow: hidden; border-radius: .25rem; background: var(--soft); contain: layout paint; }
.duration-badge { position: absolute; bottom: .35rem; right: .35rem; padding: .05rem .25rem; border-radius: .15rem; color: #fff; background: #000a; font-size: .65rem; font-variant-numeric: tabular-nums; line-height: 1.4; }
.duration-badge.above-progress { bottom: .55rem; }
.cover-progress { position: absolute; left: 0; right: 0; bottom: 0; height: 4px; background: rgba(0, 0, 0, .45); }
.cover-progress-fill { display: block; height: 100%; background: #fff; box-shadow: 0 0 1px rgba(0, 0, 0, .35); }
.caption { display: grid; gap: .3rem; padding: .6rem 0 0; min-width: 0; }
.title-btn { display: block; width: 100%; min-height: 0; padding: 0; border: 0; border-radius: 0; background: transparent; text-align: left; justify-content: flex-start; }
.title-btn:hover { background: transparent; }
.title-btn strong { display: -webkit-box; -webkit-line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden; font-size: .85rem; font-weight: 500; line-height: 1.5; color: var(--ink); }
.meta-row { display: flex; flex-wrap: wrap; align-items: center; gap: .2rem .5rem; min-width: 0; font-size: .75rem; color: var(--muted); line-height: 1.4; }
.author-link { display: inline; min-height: 0; padding: 0; border: 0; border-radius: .15rem; background: transparent; color: var(--muted); font-size: .75rem; line-height: 1.4; max-width: 100%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.author-link:hover { background: transparent; color: var(--ink); text-decoration: underline; }
.author-name { font-size: .75rem; color: var(--muted); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; max-width: 100%; }
.meta-stat { font-size: .72rem; color: var(--muted); font-variant-numeric: tabular-nums; white-space: nowrap; }
.rcmd-pill { display: inline-block; padding: .02rem .35rem; border: 1px solid var(--line); border-radius: .2rem; background: var(--soft); color: var(--muted); font-size: .65rem; line-height: 1.45; white-space: nowrap; max-width: 100%; overflow: hidden; text-overflow: ellipsis; }
.tile-meta { display: flex; flex-wrap: wrap; align-items: center; gap: .35rem; font-size: .72rem; color: var(--muted); }
.tile-actions { position: absolute; right: .25rem; top: .25rem; }
@media (max-width: 600px) {
  .video-tile { display: grid; grid-template-columns: 7.5rem minmax(0, 1fr); gap: .75rem; align-items: start; contain-intrinsic-size: auto 5.5rem; }
  .caption { padding-top: .05rem; gap: .25rem; }
  .title-btn strong { font-size: .8rem; }
  .meta-row, .author-link, .author-name { font-size: .7rem; }
  .meta-stat { font-size: .68rem; }
  .has-actions .caption { padding-right: 2.75rem; }
  .tile-actions { top: auto; bottom: 0; right: 0; }
}
@media (max-width: 360px) {
  .video-tile { grid-template-columns: 6.5rem minmax(0, 1fr); gap: .6rem; }
}
</style>
