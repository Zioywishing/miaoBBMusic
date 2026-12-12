<script setup lang="ts">
import { ref, watch, type ComponentPublicInstance } from 'vue'
import { ArrowLeft, Search, User, UserCheck, UserPlus, X } from '@lucide/vue'
import VideoTile from '@/components/media/VideoTile.vue'
import { EditorialTabs, UiButton, UiIconButton, UiSkeleton, UiTextField } from '@/components/ui'
import type { SpacePageViewModel } from '@/pages/space/types'
import type { SpaceVideoOrder } from '@/types/space'

const ORDER_ITEMS = [
  { value: 'pubdate', label: '最新发布' },
  { value: 'click', label: '最多播放' },
  { value: 'stow', label: '最多收藏' },
]

type SpaceVideoItem = SpacePageViewModel['videos'][number] & { pubdateLabel?: string }

const props = defineProps<{
  model: Omit<SpacePageViewModel, 'videos'> & { videos: SpaceVideoItem[] }
  loadMoreTrigger: (element: Element | ComponentPublicInstance | null) => void
}>()

const emit = defineEmits<{
  back: []
  retryProfile: []
  retryVideos: []
  toggleFollow: []
  orderChange: [order: SpaceVideoOrder]
  keywordChange: [value: string]
  searchVideos: []
  clearKeyword: []
  loadMore: []
  openVideo: [videoId: string]
  goLogin: []
}>()

const bannerBroken = ref(false)
const avatarBroken = ref(false)

watch(() => props.model.profile?.topPhotoUrl, () => { bannerBroken.value = false })
watch(() => props.model.profile?.avatarUrl, () => { avatarBroken.value = false })

function onOrderChange(value: string | number) {
  const next = String(value)
  if (next === 'click' || next === 'stow' || next === 'pubdate') {
    emit('orderChange', next)
  }
}
</script>
<template>
  <section class="space-page" aria-label="UP 主空间">
    <div class="space-nav">
      <UiIconButton class="icon-button" aria-label="返回" @click="emit('back')">
        <ArrowLeft />
      </UiIconButton>
      <span class="nav-title">{{ model.profile?.name || 'UP 主空间' }}</span>
    </div>

    <header class="profile-header" :aria-busy="model.profileStatus === 'loading'">
      <div v-if="model.profileStatus === 'loading'" class="profile-skeleton">
        <UiSkeleton width="4.25rem" height="4.25rem" class="avatar-skeleton" label="正在加载 UP 主信息" />
        <div class="profile-skeleton-body">
          <UiSkeleton width="10rem" height="1.2rem" />
          <UiSkeleton :lines="2" />
        </div>
      </div>

      <div v-else-if="model.profileStatus === 'error' || !model.profile" class="profile-error" role="alert">
        <p>{{ model.profileError || '暂时无法加载 UP 主信息' }}</p>
        <UiButton @click="emit('retryProfile')">重试</UiButton>
      </div>

      <template v-else>
        <div v-if="model.profile.topPhotoUrl && !bannerBroken" class="profile-banner" aria-hidden="true">
          <img :src="model.profile.topPhotoUrl" alt="" @error="bannerBroken = true" />
          <div class="banner-scrim"></div>
        </div>

        <div class="profile-main">
          <div class="avatar-wrap">
            <img
              v-if="model.profile.avatarUrl && !avatarBroken"
              :src="model.profile.avatarUrl"
              :alt="model.profile.name"
              class="avatar"
              @error="avatarBroken = true"
            />
            <span v-else class="avatar-fallback" aria-hidden="true"><User /></span>
          </div>

          <div class="profile-info">
            <h1>{{ model.profile.name }}</h1>
            <p v-if="model.profile.sign" class="bio">{{ model.profile.sign }}</p>
            <dl class="stats-row">
              <div><dt>粉丝</dt><dd>{{ model.profile.fansLabel }}</dd></div>
              <div><dt>关注</dt><dd>{{ model.profile.followingCountLabel }}</dd></div>
              <div><dt>投稿</dt><dd>{{ model.profile.archiveCountLabel }}</dd></div>
              <div><dt>获赞</dt><dd>{{ model.profile.likeNumLabel }}</dd></div>
            </dl>
          </div>

          <div class="profile-actions">
            <UiButton
              class="follow-btn"
              :class="{ primary: !model.profile.following }"
              :loading="model.followPending"
              @click="emit('toggleFollow')"
            >
              <template v-if="!model.followPending">
                <UserCheck v-if="model.profile.following" aria-hidden="true" />
                <UserPlus v-else aria-hidden="true" />
              </template>
              <span>{{ model.profile.following ? '已关注' : '关注' }}</span>
            </UiButton>
          </div>
        </div>

        <div v-if="model.followMessage" class="follow-message" role="status">
          <span>{{ model.followMessage }}</span>
          <UiButton v-if="model.followRequiresLogin" class="text-button" @click="emit('goLogin')">去登录</UiButton>
        </div>
      </template>
    </header>

    <section class="videos-section" aria-label="UP 主投稿">
      <div class="videos-controls">
        <EditorialTabs
          class="order-tabs"
          borderless
          aria-label="投稿排序"
          :model-value="model.order"
          :items="ORDER_ITEMS"
          @change="onOrderChange"
        />
        <form class="space-search" role="search" @submit.prevent="emit('searchVideos')">
          <Search class="search-icon" aria-hidden="true" />
          <UiTextField
            class="space-search-input"
            type="search"
            aria-label="在空间内搜索投稿"
            placeholder="搜索 TA 的投稿"
            :model-value="model.keyword"
            @update:model-value="emit('keywordChange', $event)"
          />
          <UiIconButton
            v-if="model.keyword"
            class="clear-btn"
            aria-label="清空空间搜索词"
            @click="emit('clearKeyword')"
          >
            <X />
          </UiIconButton>
        </form>
      </div>

      <div v-if="model.videosStatus === 'loading'" class="space-grid" aria-busy="true" aria-label="正在加载投稿列表">
        <article v-for="index in 8" :key="`skeleton-${index}`" class="space-skeleton">
          <UiSkeleton cover />
          <UiSkeleton :lines="2" />
        </article>
      </div>

      <div v-else-if="model.videosStatus === 'error'" class="videos-error" role="alert">
        <p>{{ model.videosError || '暂时无法加载投稿列表' }}</p>
        <div class="error-actions">
          <UiButton v-if="model.videosRequireLogin" class="primary" @click="emit('goLogin')">去登录</UiButton>
          <UiButton @click="emit('retryVideos')">重试</UiButton>
        </div>
      </div>

      <div v-else-if="model.videosStatus === 'empty'" class="empty-state">
        <p>{{ model.keyword ? '没有找到匹配的投稿' : '该 UP 主暂无公开投稿' }}</p>
        <UiButton v-if="model.keyword" class="text-button" @click="emit('clearKeyword')">清除搜索词</UiButton>
      </div>

      <template v-else>
        <div class="space-grid" :aria-busy="model.loadingMore" aria-label="UP 主投稿视频">
          <VideoTile
            v-for="video in model.videos"
            :key="video.videoId"
            :video="video"
            hide-author
            :subtitle="video.pubdateLabel"
            :play-count-label="video.playCountLabel"
            @open="emit('openVideo', $event)"
          />
        </div>

        <div v-if="model.videosError && model.videos.length" class="inline-error" role="alert">
          <span>{{ model.videosError }}</span>
          <UiButton class="text-button" @click="emit('loadMore')">重试</UiButton>
        </div>

        <div v-if="model.hasMore" :ref="loadMoreTrigger" class="space-footer">
          <UiButton class="text-button" :loading="model.loadingMore" @click="emit('loadMore')">
            {{ model.loadingMore ? '加载中…' : '加载更多' }}
          </UiButton>
        </div>
        <p v-else class="space-end">共 {{ model.total || model.videos.length }} 条投稿</p>
      </template>
    </section>
  </section>
</template>
<style scoped>
.space-page { display: grid; gap: 1.5rem; align-content: start; }
.space-nav { display: flex; align-items: center; gap: .5rem; }
.nav-title { font-size: .88rem; font-weight: 550; color: var(--muted); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.profile-header { position: relative; padding-bottom: 1.5rem; border-bottom: 1px solid var(--line); background: var(--surface); }
.profile-banner { position: relative; height: 5.5rem; margin-bottom: .75rem; border-radius: .25rem; overflow: hidden; background: var(--soft); }
.profile-banner img { display: block; width: 100%; height: 100%; object-fit: cover; filter: grayscale(1); opacity: .35; }
.banner-scrim { position: absolute; inset: 0; background: linear-gradient(to bottom, transparent, var(--surface)); }
.profile-main { display: grid; grid-template-columns: auto minmax(0, 1fr) auto; align-items: start; gap: 1.25rem; }
.avatar-wrap { width: 4.25rem; height: 4.25rem; border-radius: 50%; overflow: hidden; border: 1px solid var(--line); background: var(--soft); display: grid; place-items: center; flex-shrink: 0; }
.avatar { display: block; width: 100%; height: 100%; object-fit: cover; }
.avatar-fallback { color: var(--muted); display: grid; place-items: center; }
.profile-info { display: grid; gap: .45rem; min-width: 0; }
.bio { font-size: .84rem; color: var(--muted); line-height: 1.55; overflow-wrap: anywhere; }
.stats-row { display: flex; flex-wrap: wrap; gap: .45rem 1.5rem; margin: .25rem 0 0; }
.stats-row > div { display: inline-flex; align-items: baseline; gap: .35rem; }
.stats-row dt { font-size: .75rem; color: var(--muted); }
.stats-row dd { margin: 0; font-size: .84rem; font-weight: 600; color: var(--ink); font-variant-numeric: tabular-nums; }
.profile-actions { flex-shrink: 0; }
.follow-btn { min-height: 2.5rem; min-width: 5rem; }
.follow-message { display: flex; align-items: center; justify-content: space-between; gap: 1rem; margin-top: 1rem; padding-top: .75rem; border-top: 1px solid var(--line); font-size: .78rem; color: var(--muted); }
.profile-skeleton { display: flex; align-items: center; gap: 1.25rem; padding: .5rem 0; }
.avatar-skeleton { border-radius: 50%; overflow: hidden; flex-shrink: 0; }
.profile-skeleton-body { flex: 1; display: grid; gap: .6rem; min-width: 0; }
.profile-error { display: grid; justify-items: center; gap: .85rem; padding: 2rem 1rem; color: var(--muted); font-size: .85rem; text-align: center; }
.videos-section { display: grid; gap: 1.25rem; }
.videos-controls { display: flex; flex-wrap: wrap; align-items: flex-end; justify-content: space-between; gap: .85rem; border-bottom: 1px solid var(--line); }
.order-tabs { flex: 0 1 auto; }
.space-search { display: flex; align-items: center; flex: 0 1 17rem; min-width: min(100%, 13rem); border-bottom: 1px solid transparent; transition: border-color var(--motion-duration) var(--motion-easing); }
.space-search:focus-within { border-bottom-color: var(--ink); }
.search-icon { width: .92rem; height: .92rem; color: var(--muted); flex-shrink: 0; }
.space-search-input { border: 0; border-radius: 0; background: transparent; padding: .45rem .45rem; min-height: 2.5rem; font-size: .82rem; }
.space-search-input:focus { outline: none; border-color: transparent; }
.clear-btn { width: 2.5rem; min-width: 2.5rem; min-height: 2.5rem; padding: .4rem; color: var(--muted); }
.space-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(15.5rem, 1fr)); gap: 2rem 1.25rem; }
.space-skeleton { display: grid; gap: .6rem; min-width: 0; align-content: start; }
.videos-error { display: grid; justify-items: center; align-content: center; gap: 1rem; min-height: 14rem; padding: 2rem 1rem; color: var(--muted); font-size: .88rem; text-align: center; }
.error-actions { display: flex; flex-wrap: wrap; justify-content: center; gap: .75rem; }
.inline-error { display: flex; align-items: center; justify-content: center; gap: .75rem; padding: .75rem; font-size: .8rem; color: var(--muted); }
.space-footer { display: flex; justify-content: center; padding: 1rem 0 .5rem; }
.space-end { text-align: center; padding: 1rem 0 .5rem; font-size: .75rem; color: var(--muted); font-variant-numeric: tabular-nums; }
@media (max-width: 680px) {
  .profile-banner { height: 4.25rem; }
  .profile-main { grid-template-columns: auto minmax(0, 1fr); gap: .85rem; }
  .avatar-wrap { width: 3.5rem; height: 3.5rem; }
  .profile-actions { grid-column: 1 / -1; }
  .profile-actions :deep(button) { width: 100%; }
}
@media (max-width: 600px) {
  .follow-btn { min-height: 2.75rem; }
  .videos-controls { gap: .35rem; border-bottom: 0; }
  .order-tabs { width: 100%; border-bottom: 1px solid var(--line); }
  .space-search { flex: 1 1 100%; max-width: none; border-bottom: 1px solid var(--line); }
  .space-grid { grid-template-columns: 1fr; gap: 1.25rem; }
  .space-skeleton { grid-template-columns: 7.5rem minmax(0, 1fr); gap: .75rem; align-items: start; }
}
</style>
