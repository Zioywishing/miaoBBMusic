<script setup lang="ts">
import { Clock3, Music2, Play, RefreshCw, Search } from '@lucide/vue'
import type { ComponentPublicInstance } from 'vue'
import type { SearchPageViewModel } from '@/pages/search/types'
import searchEmptyUrl from '@/assets/search-empty.svg'

defineProps<{ model: SearchPageViewModel; loadMoreTrigger: (element: Element | ComponentPublicInstance | null) => void }>()
const emit = defineEmits<{
  queryChange: [value: string]
  submit: []
  openVideo: [videoId: string]
  retry: []
}>()
</script>

<template>
  <section class="search-page">
    <header><span>发现音乐视频</span><h1>搜索视频</h1></header>
    <form class="search-box" @submit.prevent="emit('submit')">
      <Search aria-hidden="true" />
      <input :value="model.query" aria-label="搜索关键词" placeholder="搜索视频、UP 主或歌名" @input="emit('queryChange', ($event.target as HTMLInputElement).value)" />
      <button type="submit" :disabled="model.status === 'loading'">搜索</button>
    </form>
    <div class="filter-row"><b>综合</b><span v-if="model.totalLabel">{{ model.totalLabel }}</span></div>

    <div v-if="model.status === 'idle'" class="state-card welcome-state" data-testid="search-idle">
      <img :src="searchEmptyUrl" alt="等待搜索音乐视频" />
      <h2>从一首喜欢的歌开始</h2><p>输入歌名、UP 主或视频标题，结果会显示在这里。</p>
    </div>
    <div v-else-if="model.status === 'error'" class="state-card">
      <RefreshCw /><h2>暂时无法加载搜索结果</h2><p>网络或内容服务暂时不可用。</p>
      <button v-if="model.canRetry" @click="emit('retry')">重试</button>
    </div>
    <div v-else-if="model.status === 'empty'" class="state-card"><Search /><h2>没有找到相关视频</h2><p>换个歌名或 UP 主试试。</p></div>
    <div v-else class="video-grid" :class="{ loading: model.status === 'loading' }" aria-label="搜索结果">
      <button v-for="(video, index) in model.videos" :key="video.videoId" class="video-card" data-testid="video-card" @click="emit('openVideo', video.videoId)">
        <span class="thumb" :class="video.tone"><i :class="`shape-${index % 3}`"></i><Music2 /><img :src="video.coverUrl" alt="" loading="lazy" /><em>{{ video.durationLabel }}</em><span><Play fill="currentColor" /></span></span>
        <span class="card-body"><strong>{{ video.title }}</strong><small>{{ video.authorName }}</small><span class="meta"><span><Play />{{ video.playCountLabel }}</span><span><Clock3 />{{ video.durationLabel }}</span></span></span>
      </button>
    </div>
    <div v-if="model.hasMore" :ref="loadMoreTrigger" class="load-more" role="status" data-testid="load-more-trigger">继续下滑，自动加载更多</div>
  </section>
</template>

<style scoped>
header { margin-bottom: 24px; }
header span { color: var(--pink); font-size: 13px; font-weight: 800; letter-spacing: .07em; }
h1 { margin: 5px 0 0; font-size: 42px; line-height: 1.15; letter-spacing: -.045em; }
.search-box { height: 58px; display: grid; grid-template-columns: auto 1fr auto; align-items: center; gap: 12px; padding: 6px 7px 6px 18px; background: #fff; border: 1px solid var(--line); border-radius: 18px; box-shadow: var(--shadow); }
.search-box svg { width: 21px; color: var(--muted); }
.search-box input { min-width: 0; height: 100%; border: 0; outline: 0; color: var(--ink); font-size: 16px; }
.search-box button, .state-card button { min-height: 44px; padding: 0 24px; color: #fff; background: var(--blue); border: 0; border-radius: 13px; font-weight: 800; }
.filter-row { min-height: 54px; display: flex; align-items: center; gap: 12px; color: var(--muted); }
.filter-row b { padding: 7px 14px; color: var(--blue); background: var(--blue-soft); border-radius: 999px; }
.filter-row span { margin-left: auto; font-size: 13px; }
.video-grid { display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); gap: 20px; transition: opacity .2s; }
.video-grid.loading { opacity: .45; pointer-events: none; }
.video-card { min-width: 0; padding: 0; overflow: hidden; color: inherit; background: #fff; border: 1px solid var(--line); border-radius: var(--radius); box-shadow: 0 8px 24px rgb(39 77 135 / 6%); text-align: left; transition: transform .18s, box-shadow .18s; }
.video-card:hover { transform: translateY(-3px); box-shadow: var(--shadow); }
.thumb { position: relative; aspect-ratio: 16 / 10; display: grid; place-items: center; overflow: hidden; color: #fff; background: linear-gradient(135deg, #168fff, #2457dd); }
.thumb.pink { background: linear-gradient(135deg, #ff2d6f, #ff7355); }.thumb.yellow { background: linear-gradient(135deg, #ffbd16, #ff7528); }.thumb.cyan { background: linear-gradient(135deg, #14bfc8, #1581e8); }.thumb.violet { background: linear-gradient(135deg, #7d4be7, #ec4fba); }.thumb.orange { background: linear-gradient(135deg, #ff7a1a, #ef3c61); }
.thumb > svg { width: 42px; height: 42px; z-index: 1; }
.thumb > img { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; z-index: 2; }
.thumb > i { position: absolute; width: 100px; height: 100px; background: rgb(255 255 255 / 12%); border-radius: 28px; transform: rotate(32deg); }
.thumb em { position: absolute; right: 9px; bottom: 8px; padding: 3px 6px; color: #fff; background: rgb(16 24 40 / 60%); border-radius: 6px; font-size: 11px; font-style: normal; z-index: 3; }
.thumb > span { position: absolute; width: 42px; height: 42px; display: grid; place-items: center; color: var(--blue); background: #fff; border-radius: 50%; opacity: 0; transform: scale(.8); transition: .18s; z-index: 4; }
.thumb > span svg { width: 17px; }
.video-card:hover .thumb > span { opacity: 1; transform: scale(1); }
.card-body { display: grid; gap: 7px; padding: 14px; }
.card-body strong { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: 15px; }
.card-body small { color: var(--muted); font-size: 12px; }
.meta { display: flex; gap: 13px; color: var(--faint); font-size: 11px; }
.meta span { display: flex; align-items: center; gap: 4px; }.meta svg { width: 13px; height: 13px; }
.state-card { min-height: 340px; display: grid; place-items: center; align-content: center; gap: 8px; padding: 32px; color: var(--muted); background: #fff; border: 1px solid var(--line); border-radius: var(--radius); text-align: center; }
.state-card > svg { width: 44px; height: 44px; color: var(--blue); }.state-card h2 { margin: 8px 0 0; color: var(--ink); }.state-card p { margin: 0 0 12px; }
.welcome-state > img { width: 180px; height: 140px; object-fit: contain; }
.load-more { min-height: 44px; display: grid; place-items: center; margin: 28px auto 0; color: var(--muted); font-size: 13px; }

@media (max-width: 1120px) and (min-width: 751px) { .video-grid { grid-template-columns: repeat(3, minmax(0, 1fr)); } }
@media (max-width: 750px) {
  header { margin-bottom: 4.2667rem; }
  header span { font-size: 3.2rem; letter-spacing: .07em; }
  h1 { margin: 1.0667rem 0 0; font-size: 7.4667rem; line-height: 1.15; letter-spacing: -.045em; }
  .search-box { height: 13.3333rem; gap: 2.1333rem; padding: 1.0667rem 1.0667rem 1.0667rem 3.2rem; border-width: .1333rem; border-radius: 3.2rem; }
  .search-box svg { width: 5.3333rem; height: 5.3333rem; }
  .search-box input { font-size: 4rem; }
  .search-box button, .state-card button { min-height: 10.6667rem; padding: 0 4.2667rem; border-radius: 2.4rem; font-size: 3.4667rem; }
  .filter-row { min-height: 12rem; gap: 2.1333rem; }
  .filter-row b { padding: 1.6rem 3.2rem; border-radius: 999rem; font-size: 3.2rem; }
  .filter-row span { font-size: 3.2rem; }
  .video-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 2.6667rem; }
  .video-card { border-width: .1333rem; box-shadow: 0 1.0667rem 3.2rem rgb(39 77 135 / 6%); }
  .video-card:hover { transform: translateY(-.4rem); }
  .thumb > svg { width: 8rem; height: 8rem; }
  .thumb > i { width: 18.6667rem; height: 18.6667rem; border-radius: 5.3333rem; }
  .thumb em { right: 1.6rem; bottom: 1.3333rem; padding: .8rem 1.3333rem; border-radius: 1.3333rem; font-size: 2.6667rem; }
  .thumb > span { display: none; }
  .card-body { gap: 1.3333rem; padding: 2.6667rem; }
  .card-body strong { font-size: 3.7333rem; }
  .card-body small { font-size: 2.9333rem; }
  .meta { gap: 2.1333rem; font-size: 2.6667rem; }.meta span { gap: .8rem; }.meta svg { width: 3.2rem; height: 3.2rem; }
  .state-card { min-height: 53.3333rem; gap: 1.6rem; padding: 5.3333rem; border-width: .1333rem; }.state-card > svg { width: 9.6rem; height: 9.6rem; }.state-card h2 { margin: 1.6rem 0 0; font-size: 4.8rem; }.state-card p { margin: 0 0 2.1333rem; font-size: 3.4667rem; }
  .welcome-state > img { width: 38.4rem; height: 29.8667rem; }
  .load-more { min-height: 10.6667rem; margin: 5.3333rem auto 0; font-size: 3.2rem; }
}
</style>
