<script setup lang="ts">
import { ref, watch } from 'vue'
import { UserCheck, UserPlus } from '@lucide/vue'
import { UiButton } from '@/components/ui'
import type { SearchUserView } from '@/pages/search/types'

const props = defineProps<{
  user: SearchUserView
  followPending?: boolean
}>()

const emit = defineEmits<{
  openSpace: [mid: string]
  toggleFollow: [mid: string]
}>()

const avatarBroken = ref(false)
watch(() => props.user.avatarUrl, () => { avatarBroken.value = false })
</script>

<template>
  <article class="user-card" data-testid="search-user-card" @click="emit('openSpace', user.mid)">
    <div class="avatar-wrap" aria-hidden="true">
      <img
        v-if="user.avatarUrl && !avatarBroken"
        :src="user.avatarUrl"
        alt=""
        class="avatar"
        loading="lazy"
        @error="avatarBroken = true"
      />
      <span v-else class="avatar-fallback">{{ user.initial }}</span>
    </div>

    <div class="user-body">
      <div class="user-head">
        <button type="button" class="user-name" @click.stop="emit('openSpace', user.mid)">
          {{ user.name }}
        </button>
        <span v-if="user.level > 0" class="level-badge">LV{{ user.level }}</span>
        <span v-if="user.isLive" class="live-badge">直播中</span>
      </div>
      <p v-if="user.officialDesc" class="official-desc">{{ user.officialDesc }}</p>
      <p class="user-sign">{{ user.sign }}</p>
      <p class="user-stats">{{ user.fansLabel }}粉丝 · {{ user.videosLabel }} 视频</p>
    </div>

    <div class="user-action" @click.stop>
      <UiButton
        class="follow-btn"
        :class="{ primary: !user.isFollowing }"
        :loading="followPending"
        :aria-label="user.isFollowing ? `取消关注 ${user.name}` : `关注 ${user.name}`"
        @click.stop="emit('toggleFollow', user.mid)"
      >
        <template v-if="!followPending">
          <UserCheck v-if="user.isFollowing" aria-hidden="true" />
          <UserPlus v-else aria-hidden="true" />
        </template>
        <span>{{ user.isFollowing ? '已关注' : '关注' }}</span>
      </UiButton>
    </div>
  </article>
</template>

<style scoped>
.user-card { display: grid; grid-template-columns: 3rem minmax(0, 1fr) auto; align-items: start; gap: .85rem; padding: 1rem; border: 1px solid var(--line); border-radius: .25rem; background: var(--surface); cursor: pointer; transition: background var(--motion-duration) var(--motion-easing), border-color var(--motion-duration) var(--motion-easing); }
.user-card:hover { background: var(--soft); }
.avatar-wrap { width: 3rem; height: 3rem; border-radius: 50%; overflow: hidden; border: 1px solid var(--line); background: var(--soft); display: grid; place-items: center; flex-shrink: 0; }
.avatar { display: block; width: 100%; height: 100%; object-fit: cover; }
.avatar-fallback { font-size: .95rem; font-weight: 600; color: var(--muted); }
.user-body { display: grid; gap: .25rem; min-width: 0; }
.user-head { display: flex; flex-wrap: wrap; align-items: center; gap: .4rem; min-width: 0; }
.user-name { display: inline; min-height: 0; padding: 0; border: 0; border-radius: .15rem; background: transparent; font-size: .9rem; font-weight: 600; color: var(--ink); text-align: left; max-width: 100%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.user-name:hover { background: transparent; text-decoration: underline; }
.level-badge, .live-badge { padding: .02rem .32rem; border: 1px solid var(--line); border-radius: .2rem; font-size: .65rem; line-height: 1.45; white-space: nowrap; flex-shrink: 0; }
.level-badge { background: var(--soft); color: var(--muted); font-weight: 600; font-variant-numeric: tabular-nums; }
.live-badge { background: var(--ink); border-color: var(--ink); color: var(--surface); font-weight: 550; }
.official-desc { font-size: .72rem; color: var(--muted); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.user-sign { display: -webkit-box; -webkit-line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden; font-size: .78rem; color: var(--muted); line-height: 1.45; }
.user-stats { font-size: .74rem; color: var(--muted); font-variant-numeric: tabular-nums; }
.user-action { flex-shrink: 0; align-self: center; }
.follow-btn { min-width: 5.25rem; font-size: .78rem; padding: .35rem .7rem; white-space: nowrap; }
@media (max-width: 480px) {
  .user-card { grid-template-columns: 2.75rem minmax(0, 1fr); gap: .75rem; padding: .85rem; }
  .avatar-wrap { width: 2.75rem; height: 2.75rem; }
  .user-action { grid-column: 1 / -1; justify-self: end; }
}
</style>
