<script setup lang="ts">
import { ref, watch } from 'vue'
import { Play, Star, Check, ArrowLeft } from '@lucide/vue'
import type { FavoriteFolderOption, VideoDetailViewModel } from '@/pages/video-detail/types'
import ModalDialog from '@/components/ModalDialog.vue'
const props = defineProps<{ status: 'loading' | 'ready' | 'error'; detail: VideoDetailViewModel | null; favoriteDialogOpen: boolean; favoriteFolders: FavoriteFolderOption[]; selectedFavoriteNodeId: string; alreadyFavorite: boolean }>()
const coverLoaded = ref(false)
watch(() => props.detail?.coverUrl, () => { coverLoaded.value = false })
const emit = defineEmits<{ back: []; retry: []; play: [partId: string]; openFavorite: []; closeFavorite: []; selectFavoriteFolder: [nodeId: string]; addFavorite: [] }>()
</script>
<template>
  <section class="detail-page"><button class="text-button back" aria-label="返回上一页" @click="emit('back')"><ArrowLeft />返回</button>
    <div v-if="status === 'error'" class="empty-state"><p>视频信息加载失败</p><button @click="emit('retry')">重试</button></div>
    <div v-else-if="!detail" class="empty-state" role="status">加载中…</div>
    <template v-else>
      <button class="cover" aria-label="播放视频" :disabled="!detail.parts.length" @click="emit('play', detail.parts[0]!.partId)"><img :src="detail.coverUrl" :class="{ loaded: coverLoaded }" :alt="detail.title" @load="coverLoaded = true" @error="coverLoaded = false" /><Play fill="currentColor" /></button>
      <h1>{{ detail.title }}</h1><p class="uploader">{{ detail.authorName }}</p>
      <div class="actions"><button class="primary" aria-label="立即播放" :disabled="!detail.parts.length" @click="emit('play', detail.parts[0]!.partId)"><Play />播放</button><button @click="emit('openFavorite')"><Check v-if="alreadyFavorite" /><Star v-else />{{ alreadyFavorite ? '已收藏' : '收藏' }}</button></div>
      <details v-if="detail.description" class="description"><summary>简介</summary><p>{{ detail.description }}</p></details>
      <div class="parts" aria-label="分 P 列表"><button v-for="(part, i) in detail.parts" :key="part.partId" :aria-label="`播放分P ${part.label}`" @click="emit('play', part.partId)"><span class="part-index">{{ i + 1 }}</span><span class="part-title">{{ part.label }}</span><span class="part-time">{{ part.durationLabel }}</span></button></div>
    </template>
    <Transition name="dialog-motion"><ModalDialog v-if="favoriteDialogOpen" title="收藏到" @close="emit('closeFavorite')"><form @submit.prevent="emit('addFavorite')"><div class="folder-options"><label v-for="folder in favoriteFolders" :key="folder.nodeId" :style="{ paddingLeft: `${folder.depth}rem` }"><input type="radio" name="favorite-folder" :checked="selectedFavoriteNodeId === folder.nodeId" @change="emit('selectFavoriteFolder', folder.nodeId)" />{{ folder.label }}</label></div><div class="dialog-actions"><button type="button" @click="emit('closeFavorite')">取消</button><button type="submit" class="primary">确认收藏</button></div></form></ModalDialog></Transition>
  </section>
</template>
<style scoped>
.detail-page { max-width: 48rem; margin: 0 auto; }.back { margin: -1rem 0 1rem; font-size: .8rem; }.cover { position: relative; display: grid; place-items: center; width: 100%; aspect-ratio: 16/9; padding: 0; overflow: hidden; border: 0; border-radius: .25rem; background: var(--soft); }.cover img { width: 100%; height: 100%; object-fit: cover; opacity: 0; transition: opacity var(--motion-duration) var(--motion-easing); }.cover img.loaded { opacity: 1; }.cover svg { position: absolute; width: 3rem; height: 3rem; color: white; filter: drop-shadow(0 1px 5px #0005); }.detail-page h1 { margin-top: 1.25rem; font-size: 1.2rem; }.uploader { margin-top: .5rem; font-size: .8rem; color: var(--muted); }.actions { display: flex; gap: .5rem; margin: 1.25rem 0; font-size: .85rem; }.description { margin: 1.5rem 0; font-size: .85rem; }.description summary { cursor: pointer; }.description p { margin-top: 1rem; color: var(--muted); white-space: pre-wrap; overflow-wrap: anywhere; }.parts { margin-top: 1.25rem; }.parts button { width: 100%; min-height: 3.5rem; display: grid; grid-template-columns: 1.5rem minmax(0, 1fr) auto; text-align: left; padding: .75rem .5rem; border: 0; border-bottom: 1px solid var(--line); border-radius: 0; font-size: .85rem; }.part-index, .part-time { color: var(--muted); font-size: .75rem; }.folder-options { display: grid; gap: .85rem; max-height: 50vh; overflow: auto; margin-bottom: 1.5rem; }.folder-options label { display: flex; gap: .6rem; font-size: .9rem; }.dialog-actions { display: flex; justify-content: flex-end; gap: .5rem; }
@media (max-width: 600px) { .detail-page h1 { font-size: 1.05rem; }.parts button { font-size: .8rem; } }
</style>
