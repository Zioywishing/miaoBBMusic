<script setup lang="ts">
import { ArrowLeft, Check, Clock3, Heart, ListMusic, Play, RefreshCw, UserRound, X } from '@lucide/vue'
import type { FavoriteFolderOption, VideoDetailViewModel } from '@/pages/video-detail/types'

defineProps<{ status: 'loading' | 'ready' | 'error'; detail: VideoDetailViewModel | null; favoriteDialogOpen: boolean; favoriteFolders: FavoriteFolderOption[]; selectedFavoriteNodeId: string; alreadyFavorite: boolean }>()
const emit = defineEmits<{ back: []; retry: []; play: [partId: string]; openFavorite: []; closeFavorite: []; selectFavoriteFolder: [nodeId: string]; addFavorite: [] }>()
</script>

<template>
  <section>
    <button class="back" @click="emit('back')"><ArrowLeft />返回搜索</button>
    <div v-if="status === 'error'" class="state"><RefreshCw /><h2>视频信息加载失败</h2><button @click="emit('retry')">重试</button></div>
    <div v-else-if="detail" class="detail">
      <div class="hero" :class="detail.tone"><img :src="detail.coverUrl" :alt="detail.title" /><button aria-label="播放视频" @click="emit('play', detail.parts[0].partId)"><Play fill="currentColor" /></button></div>
      <div class="copy"><span class="chip">{{ detail.multipart ? '多 P 视频' : '单 P 视频' }}</span><h1>{{ detail.title }}</h1><p class="creator"><i><UserRound /></i>{{ detail.authorName }}</p><p class="meta"><Clock3 />{{ detail.durationLabel }}</p><p class="description">{{ detail.description }}</p><div class="primary-actions"><button class="primary" aria-label="立即播放" @click="emit('play', detail.parts[0].partId)"><Play fill="currentColor" />立即播放</button><button class="favorite" :class="{ saved: alreadyFavorite }" @click="emit('openFavorite')"><Check v-if="alreadyFavorite" /><Heart v-else />{{ alreadyFavorite ? '已收藏，可继续添加' : '收藏到…' }}</button></div></div>
      <div class="parts"><header><div><span>{{ detail.partCountLabel }}</span><h2>分 P 列表</h2></div><ListMusic /></header><button v-for="(part, index) in detail.parts" :key="part.partId" :aria-label="`播放分P ${part.label}`" @click="emit('play', part.partId)"><b>P{{ index + 1 }}</b><span><strong>{{ part.label }}</strong><small>{{ detail.authorName }}</small></span><em>{{ part.durationLabel }}</em><Play /></button></div>
    </div>
    <div v-if="favoriteDialogOpen" class="backdrop" @click.self="emit('closeFavorite')"><form class="dialog" @submit.prevent="emit('addFavorite')"><button type="button" class="close" aria-label="关闭" @click="emit('closeFavorite')"><X /></button><div class="dialog-icon"><Heart /></div><h2>收藏到</h2><p>选择当前设备上的收藏夹。</p><div class="folder-options"><label v-for="folder in favoriteFolders" :key="folder.nodeId" :style="{ '--depth': folder.depth }"><input type="radio" name="favorite-folder" :value="folder.nodeId" :checked="selectedFavoriteNodeId === folder.nodeId" @change="emit('selectFavoriteFolder', folder.nodeId)" /><span>{{ folder.label }}</span></label></div><div class="dialog-actions"><button type="button" @click="emit('closeFavorite')">取消</button><button type="submit" class="primary">确认收藏</button></div></form></div>
  </section>
</template>

<style scoped>
.back { display: flex; align-items: center; gap: 7px; margin-bottom: 24px; padding: 0; color: var(--muted); background: none; border: 0; font-weight: 700; }.back svg { width: 18px; }
.detail { display: grid; grid-template-columns: minmax(420px, 1.45fr) minmax(320px, 1fr); gap: 38px 54px; align-items: center; }
.hero { position: relative; aspect-ratio: 16 / 9; display: grid; place-items: center; color: #fff; background: #07111f; border-radius: 24px; box-shadow: 0 24px 60px rgb(15 23 42 / 15%); overflow: hidden; }.hero > img { width: 100%; height: 100%; object-fit: cover; }.hero button { position: absolute; width: 72px; height: 72px; display: grid; place-items: center; color: var(--blue); background: #fff; border: 0; border-radius: 50%; box-shadow: 0 15px 40px rgb(15 23 42 / 22%); }.hero button svg { width: 28px; }
.chip { display: inline-flex; padding: 6px 10px; color: #6d5700; background: #fff6bd; border-radius: 999px; font-size: 12px; font-weight: 800; }
h1 { margin: 15px 0 12px; font-size: 44px; line-height: 1.12; letter-spacing: -.04em; }
.creator { display: flex; align-items: center; gap: 9px; font-weight: 700; }.creator i { width: 32px; height: 32px; display: grid; place-items: center; color: var(--pink); background: var(--pink-soft); border-radius: 50%; }.creator svg { width: 17px; }
.meta { display: flex; gap: 6px; color: var(--muted); }.meta svg { width: 16px; }
.description { color: var(--muted); line-height: 1.8; font-size: 14px; }
.primary, .state button { min-height: 46px; display: inline-flex; align-items: center; gap: 8px; padding: 0 20px; color: #fff; background: var(--blue); border: 0; border-radius: 13px; font-weight: 800; }.primary svg { width: 18px; }
.primary-actions { display: flex; flex-wrap: wrap; gap: 10px; }.favorite { min-height: 46px; display: inline-flex; align-items: center; gap: 8px; padding: 0 18px; color: var(--pink); background: var(--pink-soft); border: 0; border-radius: 13px; font-weight: 800; }.favorite.saved { color: #138761; background: #eefcf7; }.favorite svg { width: 18px; }.backdrop { position: fixed; inset: 0; z-index: 80; display: grid; place-items: center; padding: 20px; background: rgb(16 24 40 / 42%); backdrop-filter: blur(4px); }.dialog { position: relative; width: min(440px, 100%); padding: 26px; background: #fff; border-radius: 22px; box-shadow: 0 30px 90px rgb(15 23 42 / 30%); }.close { position: absolute; top: 18px; right: 18px; width: 36px; height: 36px; display: grid; place-items: center; border: 0; border-radius: 50%; }.close svg { width: 18px; }.dialog-icon { width: 48px; height: 48px; display: grid; place-items: center; color: var(--pink); background: var(--pink-soft); border-radius: 15px; }.dialog-icon svg { width: 24px; }.dialog h2 { margin: 16px 0 6px; }.dialog p { color: var(--muted); }.folder-options { max-height: 280px; overflow: auto; margin: 20px 0; border: 1px solid var(--line); border-radius: 13px; }.folder-options label { min-height: 46px; display: flex; align-items: center; gap: 10px; padding: 0 14px 0 calc(14px + var(--depth) * 18px); border-top: 1px solid #edf1f5; }.folder-options label:first-child { border-top: 0; }.dialog-actions { display: flex; justify-content: flex-end; gap: 10px; }.dialog-actions button { min-height: 42px; padding: 0 17px; border: 0; border-radius: 11px; }
.parts { grid-column: 1 / -1; padding: 24px; background: #fff; border: 1px solid var(--line); border-radius: var(--radius); }
.parts header { display: flex; align-items: center; justify-content: space-between; margin-bottom: 12px; }.parts header span { color: var(--pink); font-size: 12px; font-weight: 800; }.parts h2 { margin: 4px 0 0; }
.parts > button { width: 100%; min-height: 64px; display: grid; grid-template-columns: 48px 1fr auto 24px; align-items: center; gap: 12px; color: #344054; background: #fff; border: 0; border-top: 1px solid #edf1f5; text-align: left; }.parts > button:hover { background: #f4f9ff; }.parts > button > span { display: grid; }.parts small { margin-top: 3px; color: var(--faint); }.parts em { font-size: 13px; font-style: normal; }.parts > button svg { width: 16px; }
.state { min-height: 420px; display: grid; place-items: center; align-content: center; gap: 12px; }.state > svg { width: 46px; height: 46px; color: var(--blue); }

@media (max-width: 750px) {
  .back { gap: 1.3333rem; margin-bottom: 4.2667rem; font-size: 3.4667rem; }.back svg { width: 4.8rem; height: 4.8rem; }
  .detail { grid-template-columns: 1fr; gap: 5.3333rem; }
  .hero { border-radius: 3.7333rem; box-shadow: 0 3.2rem 8rem rgb(15 23 42 / 15%); }.hero > svg { width: 14.9333rem; height: 14.9333rem; }.hero button { width: 13.3333rem; height: 13.3333rem; box-shadow: 0 2.6667rem 6.4rem rgb(15 23 42 / 22%); }.hero button svg { width: 5.3333rem; height: 5.3333rem; }
  .chip { padding: 1.0667rem 2.1333rem; border-radius: 999rem; font-size: 2.9333rem; }
  h1 { margin: 2.4rem 0 2.1333rem; font-size: 7.2rem; line-height: 1.12; }
  .creator { gap: 1.6rem; font-size: 3.7333rem; }.creator i { width: 7.4667rem; height: 7.4667rem; }.creator svg { width: 4rem; height: 4rem; }
  .meta { gap: 1.3333rem; font-size: 3.2rem; }.meta svg { width: 4rem; height: 4rem; }
  .description { font-size: 3.4667rem; line-height: 1.8; }
  .primary, .state button { min-height: 11.7333rem; gap: 1.6rem; padding: 0 4.2667rem; border-radius: 2.4rem; font-size: 3.7333rem; }.primary svg { width: 4.8rem; height: 4.8rem; }
  .primary-actions { gap: 2.1333rem; }.favorite { min-height: 11.7333rem; gap: 1.6rem; padding: 0 3.7333rem; border-radius: 2.4rem; font-size: 3.4667rem; }.favorite svg { width: 4.8rem; height: 4.8rem; }.backdrop { padding: 4.2667rem; backdrop-filter: blur(.8rem); }.dialog { width: 100%; padding: 5.3333rem; border-radius: 4.2667rem; box-shadow: 0 5.3333rem 14.9333rem rgb(15 23 42 / 30%); }.close { top: 3.2rem; right: 3.2rem; width: 8rem; height: 8rem; }.close svg { width: 4.2667rem; height: 4.2667rem; }.dialog-icon { width: 10.6667rem; height: 10.6667rem; border-radius: 3.2rem; }.dialog-icon svg { width: 5.3333rem; height: 5.3333rem; }.dialog h2 { margin: 3.2rem 0 1.0667rem; font-size: 5.3333rem; }.dialog p { font-size: 3.2rem; }.folder-options { max-height: 64rem; margin: 4.2667rem 0; border-width: .1333rem; border-radius: 2.6667rem; }.folder-options label { min-height: 10.6667rem; gap: 2.1333rem; padding: 0 2.6667rem 0 calc(2.6667rem + var(--depth) * 4.2667rem); border-top-width: .1333rem; font-size: 3.4667rem; }.folder-options input { width: 4.2667rem; height: 4.2667rem; }.dialog-actions { gap: 2.1333rem; }.dialog-actions button { min-height: 10.6667rem; padding: 0 3.7333rem; border-radius: 2.1333rem; font-size: 3.2rem; }
  .parts { grid-column: auto; padding: 3.2rem; border-width: .1333rem; }.parts header { margin-bottom: 2.1333rem; }.parts header span { font-size: 2.9333rem; }.parts h2 { margin: .8rem 0 0; font-size: 4.8rem; }
  .parts > button { min-height: 14.9333rem; grid-template-columns: 8rem 1fr auto 4.8rem; gap: 2.1333rem; border-top-width: .1333rem; }.parts > button b { font-size: 3.2rem; }.parts strong { font-size: 3.7333rem; }.parts small { margin-top: .8rem; font-size: 2.9333rem; }.parts em { font-size: 3.2rem; }.parts > button svg { width: 4.2667rem; height: 4.2667rem; }
  .state { min-height: 64rem; gap: 2.1333rem; }.state > svg { width: 9.6rem; height: 9.6rem; }.state h2 { font-size: 4.8rem; }
}
</style>
