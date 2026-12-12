<script setup lang="ts">
import { UiButton, UiAccordion, UiSkeleton, UiRadio } from '@/components/ui'
import { computed } from 'vue'
import type { MediaPreview } from '@/stores/media'
import MediaCover from '@/components/media/MediaCover.vue'
import { Star, Check, ArrowLeft } from '@lucide/vue'
import type { FavoriteFolderOption, VideoDetailViewModel } from '@/pages/video-detail/types'
import ModalDialog from '@/components/ModalDialog.vue'
const props = defineProps<{ status: 'loading' | 'ready' | 'error'; detail: VideoDetailViewModel | null; preview?: MediaPreview | null; playPending?: string; playError?: boolean; favoritePending?: boolean; expanded?: boolean; message?: string; favoriteDialogOpen: boolean; favoriteFolders: FavoriteFolderOption[]; selectedFavoriteNodeId: string; alreadyFavorite: boolean }>()
const presentation = computed(() => props.detail ?? (props.preview ? { ...props.preview, videoId: props.preview.mediaKey, parts: [] } : null))
const emit = defineEmits<{ back: []; retry: []; retryPlay: []; play: [partId: string]; openFavorite: []; closeFavorite: []; selectFavoriteFolder: [nodeId: string]; addFavorite: [] }>()
</script>
<template>
  <section class="detail-page" :inert="expanded" :aria-busy="status === 'loading'"><UiButton class="text-button back" aria-label="返回上一页" @click="emit('back')"><ArrowLeft />返回</UiButton>
    <div v-if="status === 'error'" class="empty-state"><p>视频信息加载失败</p><UiButton @click="emit('retry')">重试</UiButton></div>
    <template v-else>
      <div class="media-entry" :data-media-key="presentation?.videoId" data-media-kind="detail"><slot name="player"><MediaCover v-if="presentation" class="cover" presentation="detail" :media-key="presentation.videoId" :src="presentation.coverUrl" :alt="presentation.title" :aria-busy="!!playPending" /><UiSkeleton v-else cover /></slot></div>
      <template v-if="presentation"><h1>{{ presentation.title }}</h1><p class="uploader">{{ presentation.authorName }}</p></template><UiSkeleton v-else class="detail-title-skeleton" :lines="2" />
      <div class="actions"><UiButton :disabled="status === 'loading'" @click="emit('openFavorite')"><Check v-if="alreadyFavorite" /><Star v-else />{{ alreadyFavorite ? '已收藏' : '收藏' }}</UiButton></div>
      <UiSkeleton v-if="status === 'loading'" class="detail-content-skeleton" :lines="5" />
      <template v-else-if="detail">
      <UiAccordion v-if="detail.description" class="description" label="简介"><p>{{ detail.description }}</p></UiAccordion>
      <div class="parts" aria-label="分 P 列表"><UiButton v-for="(part, i) in detail.parts" :key="part.partId" :aria-label="`播放分P ${part.label}`" :loading="playPending === part.partId" @click="emit('play', part.partId)"><span class="part-index">{{ i + 1 }}</span><span class="part-title">{{ part.label }}</span><span class="part-time">{{ part.durationLabel }}</span></UiButton></div>
      </template>
    </template>
    <p v-if="message" class="message error" role="alert">{{ message }}</p>
    <UiButton v-if="playError" class="text-button" :loading="!!playPending" @click="emit('retryPlay')">重试播放</UiButton>
    <Transition name="dialog-motion"><ModalDialog v-if="favoriteDialogOpen" title="收藏到" @close="emit('closeFavorite')"><form @submit.prevent="emit('addFavorite')"><p v-if="message" class="message error" role="alert">{{ message }}</p><div class="folder-options"><label v-for="folder in favoriteFolders" :key="folder.nodeId" :style="{ paddingLeft: `${folder.depth}rem` }"><UiRadio name="favorite-folder" :model-value="selectedFavoriteNodeId" :value="folder.nodeId" @change="emit('selectFavoriteFolder', folder.nodeId)" />{{ folder.label }}</label></div><div class="dialog-actions"><UiButton type="button" @click="emit('closeFavorite')">取消</UiButton><UiButton type="submit" class="primary" :loading="favoritePending">确认收藏</UiButton></div></form></ModalDialog></Transition>
  </section>
</template>
<style scoped>
.detail-title-skeleton{margin-top:1.25rem}.detail-content-skeleton{margin:1.5rem 0}.detail-page { max-width: 48rem; margin: 0 auto; }.back { margin: -1rem 0 1rem; font-size: .8rem; }.media-entry{position:relative;display:flow-root;width:100%;aspect-ratio:16/9;overflow:clip;border-radius:.25rem;background:var(--soft)}.media-entry>:deep(.media-player-slot){position:absolute;inset:0;height:100%;aspect-ratio:auto}.cover { position: absolute; inset:0;height:100%; display: grid; place-items: center; width: 100%; aspect-ratio: 16/9; padding: 0; overflow: hidden; border: 0; border-radius: .25rem; background: var(--soft); }.cover svg { position: absolute; width: 3rem; height: 3rem; color: white; filter: drop-shadow(0 1px 5px #0005); }.detail-page h1 { margin-top: 1.25rem; font-size: 1.2rem; }.uploader { margin-top: .5rem; font-size: .8rem; color: var(--muted); }.actions { display: flex; gap: .5rem; margin: 1.25rem 0; font-size: .85rem; }.description { margin: 1.5rem 0; font-size: .85rem; }.description summary { cursor: pointer; }.description p { margin-top: 1rem; color: var(--muted); white-space: pre-wrap; overflow-wrap: anywhere; }.parts { margin-top: 1.25rem; }.parts button { width: 100%; min-height: 3.5rem; display: grid; grid-template-columns: 1.5rem minmax(0, 1fr) auto; text-align: left; padding: .75rem .5rem; border: 0; border-bottom: 1px solid var(--line); border-radius: 0; font-size: .85rem; }.part-index, .part-time { color: var(--muted); font-size: .75rem; }.folder-options { display: grid; gap: .85rem; max-height: 50vh; overflow: auto; margin-bottom: 1.5rem; }.folder-options label { display: flex; gap: .6rem; font-size: .9rem; }.dialog-actions { display: flex; justify-content: flex-end; gap: .5rem; }
@media (max-width: 600px) { .detail-page h1 { font-size: 1.05rem; }.parts button { font-size: .8rem; } }
</style>
