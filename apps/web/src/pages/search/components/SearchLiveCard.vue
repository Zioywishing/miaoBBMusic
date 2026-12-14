<script setup lang="ts">
import { ref } from 'vue'
import type { SearchLiveCardView } from '@/pages/search/types'

const props = defineProps<{
  room: SearchLiveCardView
}>()

const emit = defineEmits<{
  open: [roomId: number]
  openSpace: [uid: string]
}>()

const coverBroken = ref(false)
const avatarBroken = ref(false)

function openRoom() {
  emit('open', props.room.roomId)
}

function openAnchor() {
  const uid = props.room.uid.trim()
  if (!uid) return
  emit('openSpace', uid)
}
</script>

<template>
  <article
    class="search-live-card"
    data-testid="search-live-card"
    :data-room-id="room.roomId"
    @click="openRoom"
  >
    <button
      type="button"
      class="live-cover-btn"
      tabindex="-1"
      :aria-label="room.title"
      @click.stop="openRoom"
    >
      <span class="live-search-cover">
        <img
          v-if="room.coverUrl && !coverBroken"
          :src="room.coverUrl"
          alt=""
          loading="lazy"
          decoding="async"
          @error="coverBroken = true"
        />
      </span>
    </button>

    <div class="live-search-caption">
      <button
        type="button"
        class="live-title-btn"
        @click.stop="openRoom"
      >
        <strong class="live-title">{{ room.title }}</strong>
      </button>

      <div class="live-search-anchor">
        <img
          v-if="room.avatarUrl && !avatarBroken"
          class="anchor-avatar"
          :src="room.avatarUrl"
          alt=""
          loading="lazy"
          decoding="async"
          @error="avatarBroken = true"
        />
        <button
          v-if="room.uid"
          type="button"
          class="anchor-link"
          data-testid="search-live-anchor"
          @click.stop="openAnchor"
        >
          {{ room.uname }}
        </button>
        <span v-else class="anchor-name">{{ room.uname }}</span>
      </div>

      <div class="live-search-meta" data-testid="search-live-meta">
        <span
          class="live-status-dot"
          :class="{ 'is-live': room.liveStatus === 1 }"
          aria-hidden="true"
        />
        <span class="live-status-text" :class="{ 'is-live': room.liveStatus === 1 }">
          {{ room.liveStatus === 1 ? '直播中' : '未开播' }}
        </span>
        <template v-if="room.liveStatus === 1">
          <span class="meta-sep" aria-hidden="true">·</span>
          <span class="live-online">{{ room.onlineLabel }}</span>
        </template>
        <template v-if="room.cateName">
          <span class="meta-sep" aria-hidden="true">·</span>
          <span class="cate-name">{{ room.cateName }}</span>
        </template>
      </div>
    </div>
  </article>
</template>

<style scoped>
.search-live-card {
  display: grid;
  gap: 0.625rem;
  align-content: start;
  min-width: 0;
  cursor: pointer;
}

.live-cover-btn {
  display: block;
  width: 100%;
  min-height: 0;
  padding: 0;
  border: 0;
  border-radius: var(--radius-md, 12px);
  background: transparent;
  cursor: pointer;
  transition: opacity var(--motion-duration) var(--motion-easing);
}

.live-cover-btn:active {
  opacity: 0.84;
}

.live-cover-btn:focus-visible,
.live-title-btn:focus-visible,
.anchor-link:focus-visible {
  outline: 2px solid var(--focus);
  outline-offset: 2px;
}

.live-search-cover {
  position: relative;
  display: block;
  width: 100%;
  aspect-ratio: 16 / 9;
  overflow: hidden;
  border-radius: var(--radius-md, 12px);
  background: var(--surface-2);
}

.live-search-cover::after {
  content: '';
  position: absolute;
  inset: 0;
  border-radius: inherit;
  box-shadow: inset 0 0 0 1px var(--border-inner);
  pointer-events: none;
}

.live-search-cover img {
  display: block;
  width: 100%;
  height: 100%;
  object-fit: cover;
  transition: transform 240ms var(--motion-easing);
}

@media (hover: hover) and (pointer: fine) {
  .search-live-card:hover .live-search-cover img {
    transform: scale(1.025);
  }
}

.live-search-caption {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 0.25rem;
  min-width: 0;
}

.live-title-btn {
  display: block;
  width: 100%;
  min-height: 0;
  padding: 0;
  border: 0;
  background: transparent;
  color: var(--ink);
  text-align: left;
  cursor: pointer;
}

.live-title {
  display: -webkit-box;
  -webkit-line-clamp: 2;
  -webkit-box-orient: vertical;
  overflow: hidden;
  font-size: var(--text-body, 0.875rem);
  font-weight: 500;
  line-height: 1.45;
  color: var(--ink);
  word-break: break-word;
}

.live-search-anchor {
  display: flex;
  align-items: center;
  gap: 0.375rem;
  min-width: 0;
}

.anchor-avatar {
  width: 1.125rem;
  height: 1.125rem;
  border-radius: 50%;
  border: 1px solid var(--border-subtle);
  object-fit: cover;
  flex-shrink: 0;
  background: var(--surface-2);
}

.anchor-link,
.anchor-name {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-size: var(--text-meta, 0.8125rem);
  line-height: 1.4;
  color: var(--ink-secondary);
}

.anchor-link {
  display: inline-block;
  min-height: 0;
  padding: 0;
  border: 0;
  background: transparent;
  font: inherit;
  font-size: var(--text-meta, 0.8125rem);
  color: var(--ink-secondary);
  cursor: pointer;
  transition: color var(--motion-duration) var(--motion-easing);
}

.anchor-link:hover {
  color: var(--ink);
  text-decoration: underline;
  text-underline-offset: 2px;
}

.live-search-meta {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.3125rem;
  min-width: 0;
  font-size: var(--text-micro, 0.75rem);
  line-height: 1.4;
  color: var(--muted);
  font-variant-numeric: tabular-nums;
}

.live-status-dot {
  width: 0.375rem;
  height: 0.375rem;
  border-radius: 50%;
  flex-shrink: 0;
  background: color-mix(in srgb, var(--ink-tertiary, var(--muted)) 55%, transparent);
}

.live-status-dot.is-live {
  background: var(--live);
  box-shadow: 0 0 0 2px var(--live-soft);
}

.live-status-text {
  flex-shrink: 0;
  white-space: nowrap;
}

.live-status-text.is-live {
  color: var(--ink-secondary);
  font-weight: 500;
}

.live-online {
  flex-shrink: 0;
  white-space: nowrap;
}

.meta-sep {
  flex-shrink: 0;
  opacity: 0.6;
}

.cate-name {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

@media (max-width: 600px) {
  .search-live-card {
    grid-template-columns: 7.5rem minmax(0, 1fr);
    gap: 0.75rem;
    align-items: start;
  }

  .live-cover-btn,
  .live-search-cover {
    border-radius: var(--radius-sm, 8px);
  }
}

@media (max-width: 420px) {
  .live-search-meta {
    flex-wrap: nowrap;
    min-width: 0;
    max-width: 100%;
    overflow: hidden;
  }
}

@media (max-width: 360px) {
  .search-live-card {
    grid-template-columns: 6.5rem minmax(0, 1fr);
    gap: 0.625rem;
  }
}

@media (prefers-reduced-motion: reduce) {
  .live-search-cover img {
    transition: none;
  }
}
</style>
