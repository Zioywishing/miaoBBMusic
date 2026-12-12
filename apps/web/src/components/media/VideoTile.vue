<script setup lang="ts">
import MediaCover from '@/components/media/MediaCover.vue'
import { useMediaStore } from '@/stores/media'
interface VideoTileItem { videoId: string; title: string; authorName: string; coverUrl: string; durationLabel: string }
const props = defineProps<{ video: VideoTileItem }>()
const media = useMediaStore()
const emit = defineEmits<{ open: [videoId: string] }>()
function open() { media.remember({ mediaKey: props.video.videoId, title: props.video.title, authorName: props.video.authorName, coverUrl: props.video.coverUrl }); emit('open', props.video.videoId) }
</script>
<template>
  <article class="video-tile">
    <button class="video-open" data-testid="video-card" @click="open">
      <MediaCover class="cover" :media-key="video.videoId" :src="video.coverUrl" lazy><span>{{ video.durationLabel }}</span></MediaCover>
      <span class="caption"><strong>{{ video.title }}</strong><small>{{ video.authorName }}</small></span>
    </button>
    <div v-if="$slots.actions" class="tile-actions"><slot name="actions" /></div>
  </article>
</template>
<style scoped>
.video-tile { position: relative; min-width: 0; }.video-open { display: block; width: 100%; padding: 0; border: 0; background: transparent; text-align: left; border-radius: 0; }.cover { position: relative; display: block; width: 100%; aspect-ratio: 16/9; overflow: hidden; border-radius: .25rem; background: var(--soft); }.cover > span { position: absolute; bottom: .35rem; right: .35rem; padding: .05rem .25rem; border-radius: .15rem; color: #fff; background: #000a; font-size: .65rem; font-variant-numeric: tabular-nums; }.caption { display: grid; gap: .35rem; padding: .65rem 0 0; }.caption strong { display: -webkit-box; -webkit-line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden; font-size: .85rem; font-weight: 500; line-height: 1.55; }.caption small { font-size: .75rem; color: var(--muted); }.tile-actions { position: absolute; right: .25rem; top: .25rem; }
@media (max-width: 600px) { .video-open { display: grid; grid-template-columns: 7.5rem minmax(0, 1fr); gap: .75rem; align-items: start; }.caption { padding-top: .1rem; }.caption strong { font-size: .8rem; }.caption small { font-size: .7rem; }.tile-actions { top: auto; bottom: 0; } }
</style>
