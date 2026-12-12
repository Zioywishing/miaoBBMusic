<script setup lang="ts">
import { ref, watch, type ComponentPublicInstance } from 'vue'
import { ArrowLeft, Search, User, UserCheck, UserPlus, X } from '@lucide/vue'
import VideoTile from '@/components/media/VideoTile.vue'
import { UiButton, UiIconButton, UiSegmented, UiSkeleton, UiTextField } from '@/components/ui'
import type { SpacePageViewModel } from '@/pages/space/types'
import type { SpaceVideoOrder } from '@/types/space'

const ORDER_ITEMS = [
  { value: 'pubdate', label: '最新发布' },
  { value: 'click', label: '最多播放' },
  { value: 'stow', label: '最多收藏' },
]

const props = defineProps<{
  model: SpacePageViewModel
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

    <header class="profile-card" :aria-busy="model.profileStatus === 'loading'">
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
            <div class="name-row">
              <h1>{{ model.profile.name }}</h1>
              <span v-if="model.profile.level > 0" class="level-badge">LV{{ model.profile.level }}</span>
            </div>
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
        <UiSegmented
          class="order-segmented"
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
        <p>{{ model.keyword.trim() ? '没有找到匹配的投稿' : '暂无公开投稿' }}</p>
        <UiButton v-if="model.keyword.trim()" class="text-button" @click="emit('clearKeyword')">查看全部投稿</UiButton>
      </div>

      <template v-else>
        <div class="space-grid" :aria-busy="model.loadingMore" aria-label="投稿视频列表">
          <VideoTile
            v-for="video in model.videos"
            :key="video.videoId"
            :video="video"
            :play-count-label="video.playCountLabel"
            :danmaku-label="video.danmakuLabel"
            @open="emit('openVideo', $event)"
          />
        </div>

        <div v-if="model.videosError" class="inline-error" role="alert">
          <span>{{ model.videosError }}</span>
          <UiButton v-if="model.videosRequireLogin" class="text-button" @click="emit('goLogin')">去登录</UiButton>
          <UiButton class="text-button" @click="emit('loadMore')">重试</UiButton>
        </div>

        <div v-if="model.hasMore" :ref="loadMoreTrigger" class="space-footer">
          <UiButton :loading="model.loadingMore" @click="emit('loadMore')">
            {{ model.loadingMore ? '加载中…' : '加载更多' }}
          </UiButton>
        </div>
        <p v-else class="space-end">共 {{ model.total || model.videos.length }} 个投稿</p>
      </template>
    </section>
  </section>
</template>
<style scoped>
.space-page { display: grid; gap: 1.5rem; align-content: start; }
.space-nav { display: flex; align-items: center; gap: .5rem; margin-left: -.5rem; }
.nav-title { font-size: .9rem; font-weight: 550; color: var(--muted); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.profile-card { position: relative; overflow: hidden; border: 1px solid var(--line); border-radius: .25rem; background: var(--surface); }
.profile-banner { position: relative; height: 6.5rem; overflow: hidden; background: var(--soft); border-bottom: 1px solid var(--line); }
.profile-banner img { display: block; width: 100%; height: 100%; object-fit: cover; filter: grayscale(.65); opacity: .55; }
.banner-scrim { position: absolute; inset: 0; background: linear-gradient(to bottom, transparent, var(--surface)); }
.profile-main { display: grid; grid-template-columns: auto minmax(0, 1fr) auto; align-items: start; gap: 1.25rem; padding: 1.25rem 1.5rem; }
.avatar-wrap { width: 4.25rem; height: 4.25rem; border-radius: 50%; overflow: hidden; border: 1px solid var(--line); background: var(--soft); display: grid; place-items: center; flex-shrink: 0; }
.avatar { display: block; width: 100%; height: 100%; object-fit: cover; }
.avatar-fallback { color: var(--muted); display: grid; place-items: center; }
.profile-info { display: grid; gap: .45rem; min-width: 0; }
.name-row { display: flex; flex-wrap: wrap; align-items: center; gap: .5rem; }
.level-badge { padding: .05rem .35rem; border: 1px solid var(--line); border-radius: .2rem; background: var(--soft); font-size: .68rem; font-weight: 600; color: var(--muted); font-variant-numeric: tabular-nums; }
.bio { font-size: .82rem; color: var(--muted); line-height: 1.55; overflow-wrap: anywhere; }
.stats-row { display: flex; flex-wrap: wrap; gap: .5rem 1.5rem; margin: .25rem 0 0; }
.stats-row > div { display: inline-flex; align-items: baseline; gap: .35rem; }
.stats-row dt { font-size: .75rem; color: var(--muted); }
.stats-row dd { margin: 0; font-size: .85rem; font-weight: 600; color: var(--ink); font-variant-numeric: tabular-nums; }
.profile-actions { flex-shrink: 0; }
.follow-message { display: flex; align-items: center; justify-content: space-between; gap: 1rem; padding: .6rem 1.5rem; border-top: 1px solid var(--line); background: var(--soft); font-size: .78rem; color: var(--muted); }
.profile-skeleton { display: flex; align-items: center; gap: 1.25rem; padding: 1.5rem; }
.avatar-skeleton { border-radius: 50%; overflow: hidden; flex-shrink: 0; }
.profile-skeleton-body { flex: 1; display: grid; gap: .6rem; min-width: 0; }
.profile-error { display: grid; justify-items: center; gap: .85rem; padding: 2rem 1.5rem; color: var(--muted); font-size: .85rem; text-align: center; }
.videos-section { display: grid; gap: 1.25rem; }
.videos-controls { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: .85rem; }
.order-segmented { font-size: .82rem; }
.space-search { display: flex; align-items: center; flex: 0 1 18rem; min-width: min(100%, 14rem); border: 1px solid var(--line); border-radius: .25rem; background: var(--surface); padding: 0 .25rem 0 .65rem; }
.space-search:focus-within { border-color: var(--focus); }
.search-icon { width: .95rem; height: .95rem; color: var(--muted); flex-shrink: 0; }
.space-search-input { border: 0; background: transparent; padding: .45rem .5rem; min-height: 2.35rem; font-size: .82rem; }
.space-search-input:focus { outline: none; border-color: transparent; }
.clear-btn { width: 2rem; min-height: 2rem; padding: .25rem; color: var(--muted); }
.space-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(15.5rem, 1fr)); gap: 1.75rem 1.25rem; }
.space-skeleton { display: grid; gap: .6rem; min-width: 0; align-content: start; }
.videos-error { display: grid; justify-items: center; align-content: center; gap: 1rem; min-height: 14rem; padding: 2rem 1rem; border: 1px solid var(--line); border-radius: .25rem; background: var(--soft); color: var(--muted); font-size: .88rem; text-align: center; }
.error-actions { display: flex; flex-wrap: wrap; justify-content: center; gap: .75rem; }
.inline-error { display: flex; align-items: center; justify-content: center; gap: .75rem; padding: .75rem; font-size: .8rem; color: var(--muted); }
.space-footer { display: flex; justify-content: center; padding: 1rem 0 .5rem; }
.space-end { text-align: center; padding: 1rem 0 .5rem; font-size: .75rem; color: var(--muted); font-variant-numeric: tabular-nums; }
@media (max-width: 680px) {
  .profile-banner { height: 4.5rem; }
  .profile-main { grid-template-columns: auto minmax(0, 1fr); padding: 1rem; gap: .85rem; }
  .avatar-wrap { width: 3.5rem; height: 3.5rem; }
  .profile-actions { grid-column: 1 / -1; }
  .profile-actions :deep(button) { width: 100%; }
  .follow-message { padding: .6rem 1rem; }
}
@media (max-width: 600px) {
  .videos-controls { gap: .65rem; }
  .order-segmented { width: 100%; }
  .space-search { flex: 1 1 100%; max-width: none; }
  .space-grid { grid-template-columns: 1fr; gap: 1.25rem; }
  .space-skeleton { grid-template-columns: 7.5rem minmax(0, 1fr); gap: .75rem; align-items: start; }
}
</style>
