<script setup lang="ts">
import { computed, ref, watch } from 'vue'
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

const bioLine = computed(() => props.user.officialDesc || props.user.sign)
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
        <span v-if="user.isLive" class="live-indicator">
          <span class="live-dot" aria-hidden="true" />
          <span>直播中</span>
        </span>
      </div>
      <p class="user-sign">{{ bioLine }}</p>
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
.user-card { display: grid; grid-template-columns: 2.75rem minmax(0, 1fr) auto; align-items: center; gap: .85rem; padding: .9rem .25rem; border: 0; border-bottom: 1px solid var(--line); border-radius: 0; background: transparent; cursor: pointer; transition: background var(--motion-duration) var(--motion-easing), opacity var(--motion-duration) var(--motion-easing); }
.user-card:hover { background: var(--soft); }
.user-card:active { background: var(--soft); opacity: .78; }
.avatar-wrap { width: 2.75rem; height: 2.75rem; border-radius: 50%; overflow: hidden; border: 1px solid var(--line); background: var(--soft); display: grid; place-items: center; flex-shrink: 0; }
.avatar { display: block; width: 100%; height: 100%; object-fit: cover; }
.avatar-fallback { font-size: .92rem; font-weight: 600; color: var(--muted); }
.user-body { display: grid; gap: .18rem; min-width: 0; }
.user-head { display: flex; align-items: center; gap: .45rem; min-width: 0; }
.user-name { display: inline; min-height: 0; padding: 0; border: 0; border-radius: .15rem; background: transparent; font-size: .9rem; font-weight: 600; color: var(--ink); text-align: left; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.user-name:hover { background: transparent; text-decoration: underline; }
.live-indicator { display: inline-flex; align-items: center; gap: .3rem; font-size: .72rem; color: var(--muted); white-space: nowrap; flex-shrink: 0; }
.live-dot { width: 5px; height: 5px; border-radius: 50%; background: var(--ink); flex-shrink: 0; }
.user-sign { font-size: .78rem; color: var(--muted); line-height: 1.4; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.user-stats { font-size: .74rem; color: var(--muted); font-variant-numeric: tabular-nums; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.user-action { flex-shrink: 0; align-self: center; }
.follow-btn { min-width: 4.5rem; min-height: 2.5rem; font-size: .78rem; padding: .35rem .65rem; white-space: nowrap; }
.follow-btn svg { width: .9rem; height: .9rem; }
@media (max-width: 420px) {
  .user-card { gap: .65rem; padding: .85rem .15rem; }
  .follow-btn { min-width: 4.25rem; padding: .35rem .55rem; font-size: .76rem; }
}
</style>
