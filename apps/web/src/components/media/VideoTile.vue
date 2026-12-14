<script setup lang="ts">
import { computed, inject, ref } from 'vue'
import { routerKey } from 'vue-router'
import { MoreHorizontal } from '@lucide/vue'
import MediaCover from '@/components/media/MediaCover.vue'
import { useMediaStore } from '@/stores/media'
import { useTileMenuStore } from '@/stores/tileMenu'

export interface VideoTileItem {
  videoId: string
  bvid?: string
  aid?: number | null
  partId?: string | null
  title: string
  authorName: string
  coverUrl: string
  durationLabel: string
  durationMs?: number
  playCountLabel?: string
  danmakuLabel?: string
  rcmdReason?: string
  authorId?: string | null
  progressPercent?: number
}

const props = withDefaults(
  defineProps<{
    video: VideoTileItem
    playCountLabel?: string
    danmakuLabel?: string
    rcmdReason?: string
    authorId?: string
    progressPercent?: number
    hideAuthor?: boolean
    subtitle?: string
    metaLabel?: string
    menuMoveLabel?: string
    menuCopyLabel?: string
    menuRemoveLabel?: string
    showMenu?: boolean
    rank?: number
    rankIndex?: number
  }>(),
  {
    hideAuthor: false,
    subtitle: '',
    metaLabel: '',
    menuMoveLabel: '',
    menuCopyLabel: '',
    menuRemoveLabel: '',
    showMenu: true,
  },
)

const emit = defineEmits<{
  open: [videoId: string]
  openAuthor: [authorId: string]
  menuMove: []
  menuCopy: []
  menuRemove: []
}>()

const media = useMediaStore()
const tileMenu = useTileMenuStore()
const router = inject(routerKey, undefined)
const menuBtnRef = ref<HTMLButtonElement | null>(null)

const resolvedAuthorId = computed(() => (props.authorId ?? props.video.authorId ?? '').trim())
const showAuthor = computed(() => !props.hideAuthor && Boolean(props.video.authorName?.trim()))
const resolvedSubtitle = computed(() => (props.subtitle ?? '').trim())
const resolvedPlayCount = computed(() => {
  const raw = (props.playCountLabel ?? props.video.playCountLabel ?? '').trim()
  if (!raw) return ''
  return raw.endsWith('播放') || raw.endsWith('次') ? raw : `${raw}播放`
})
const resolvedMetaLabel = computed(() => props.metaLabel.trim())
const resolvedProgress = computed(() => {
  const raw = props.progressPercent ?? props.video.progressPercent ?? 0
  if (!Number.isFinite(raw) || raw <= 0) return 0
  return Math.min(100, Math.max(0, raw))
})
const resolvedRank = computed<number | null>(() => {
  const raw = props.rank ?? props.rankIndex
  return typeof raw === 'number' && Number.isFinite(raw) && raw >= 1 ? Math.floor(raw) : null
})
const rankLabel = computed(() => (resolvedRank.value !== null ? String(resolvedRank.value).padStart(2, '0') : ''))
const isMenuOpen = computed(() => tileMenu.isOpenFor(props.video.videoId, menuBtnRef.value))

function parseDurationMs(label: string): number {
  const parts = label.trim().split(':').map((part) => Number.parseInt(part, 10))
  if (parts.some((n) => !Number.isFinite(n) || n < 0)) return 0
  if (parts.length === 2) return (parts[0]! * 60 + parts[1]!) * 1000
  if (parts.length === 3) return (parts[0]! * 3600 + parts[1]! * 60 + parts[2]!) * 1000
  return 0
}

function open() {
  media.remember({
    mediaKey: props.video.videoId,
    title: props.video.title,
    authorName: props.video.authorName,
    coverUrl: props.video.coverUrl,
  })
  emit('open', props.video.videoId)
}

function openAuthor() {
  const mid = resolvedAuthorId.value
  if (!mid) return
  emit('openAuthor', mid)
  if (router) void router.push(`/space/${encodeURIComponent(mid)}`)
}

const CONTEXT_MENU_ESTIMATED_WIDTH = 196
const CONTEXT_MENU_MARGIN = 8

function triggerMenu(openedByKeyboard: boolean, pointer?: { x: number; y: number }) {
  const anchor = menuBtnRef.value
  if (!anchor) return
  if (pointer && isMenuOpen.value) {
    tileMenu.close({ restoreFocus: false })
  }
  const moveLabel = props.menuMoveLabel.trim()
  const copyLabel = props.menuCopyLabel.trim()
  const removeLabel = props.menuRemoveLabel.trim()
  tileMenu.open(
    {
      videoId: props.video.videoId,
      bvid: props.video.bvid ?? props.video.videoId,
      aid: props.video.aid ?? null,
      partId: props.video.partId ?? null,
      title: props.video.title,
      authorName: props.video.authorName,
      authorId: resolvedAuthorId.value || null,
      coverUrl: props.video.coverUrl,
      durationMs: props.video.durationMs ?? parseDurationMs(props.video.durationLabel),
      moveLabel: moveLabel || null,
      onMove: moveLabel ? () => emit('menuMove') : null,
      copyLabel: copyLabel || null,
      onCopy: copyLabel ? () => emit('menuCopy') : null,
      removeLabel: removeLabel || null,
      onRemove: removeLabel ? () => emit('menuRemove') : null,
    },
    anchor,
    { openedByKeyboard },
  )
  if (pointer && tileMenu.active) {
    const vw = typeof window !== 'undefined' ? window.innerWidth || 1024 : 1024
    const vh = typeof window !== 'undefined' ? window.innerHeight || 768 : 768
    const x = Math.max(CONTEXT_MENU_MARGIN, Math.min(pointer.x, Math.max(CONTEXT_MENU_MARGIN, vw - CONTEXT_MENU_MARGIN)))
    const y = Math.max(CONTEXT_MENU_MARGIN, Math.min(pointer.y, Math.max(CONTEXT_MENU_MARGIN, vh - CONTEXT_MENU_MARGIN)))
    tileMenu.active.anchorRect = {
      top: y,
      right: x + CONTEXT_MENU_ESTIMATED_WIDTH,
      bottom: y,
      left: x,
      width: CONTEXT_MENU_ESTIMATED_WIDTH,
      height: 0,
    }
  }
}

function handleMenuClick(event: MouseEvent) {
  triggerMenu(event.detail === 0)
}

function handleContextMenu(event: MouseEvent) {
  if (!props.showMenu || !menuBtnRef.value) return
  event.preventDefault()
  event.stopPropagation()
  if (event.clientX === 0 && event.clientY === 0) {
    triggerMenu(true)
    return
  }
  triggerMenu(false, { x: event.clientX, y: event.clientY })
}

function handleMenuArrowDown(event: KeyboardEvent) {
  if (isMenuOpen.value) return
  event.stopPropagation()
  event.preventDefault()
  triggerMenu(true)
}
</script>
<template>
  <article
    class="video-tile"
    data-testid="video-card"
    @click="open"
    @contextmenu="handleContextMenu"
  >
    <button type="button" class="video-cover-btn" tabindex="-1" :aria-label="video.title" @click.stop="open">
      <MediaCover class="cover" :media-key="video.videoId" :src="video.coverUrl" lazy>
        <span v-if="video.durationLabel" class="duration-badge" :class="{ 'above-progress': resolvedProgress > 0 }">{{ video.durationLabel }}</span>
        <span v-if="resolvedProgress > 0" class="cover-progress" aria-hidden="true">
          <span class="cover-progress-fill" :style="{ width: `${resolvedProgress}%` }"></span>
        </span>
      </MediaCover>
    </button>
    <div class="caption">
      <div class="caption-head">
        <button type="button" class="title-btn" @click.stop="open">
          <strong><span v-if="rankLabel" class="rank-numeral" :class="{ 'is-top': (resolvedRank ?? 99) <= 3 }" data-testid="chart-rank">{{ rankLabel }}</span>{{ video.title }}</strong>
        </button>
        <button
          v-if="showMenu"
          ref="menuBtnRef"
          type="button"
          class="tile-menu-btn"
          aria-label="更多操作"
          aria-haspopup="menu"
          :aria-expanded="isMenuOpen"
          @click.stop="handleMenuClick"
          @keydown.down="handleMenuArrowDown"
        >
          <MoreHorizontal />
        </button>
      </div>
      <div v-if="showAuthor || resolvedSubtitle || resolvedPlayCount || resolvedMetaLabel" class="meta-row">
        <template v-if="showAuthor">
          <button
            v-if="resolvedAuthorId"
            type="button"
            class="author-link"
            :aria-label="`查看 ${video.authorName} 的空间`"
            @click.stop="openAuthor"
          >{{ video.authorName }}</button>
          <span v-else class="author-name">{{ video.authorName }}</span>
        </template>
        <span v-else-if="resolvedSubtitle" class="meta-stat">{{ resolvedSubtitle }}</span>
        <span v-if="(showAuthor || resolvedSubtitle) && (resolvedPlayCount || resolvedMetaLabel)" class="meta-dot" aria-hidden="true">·</span>
        <span v-if="resolvedPlayCount" class="meta-stat">{{ resolvedPlayCount }}</span>
        <span v-if="resolvedPlayCount && resolvedMetaLabel" class="meta-dot" aria-hidden="true">·</span>
        <span v-if="resolvedMetaLabel" class="meta-stat">{{ resolvedMetaLabel }}</span>
      </div>
      <div v-if="$slots.meta" class="tile-meta"><slot name="meta" /></div>
    </div>
  </article>
</template>
<style scoped>
.video-tile {
  position: relative;
  min-width: 0;
  display: flex;
  flex-direction: column;
  cursor: pointer;
  contain: layout style;
  transition: opacity var(--motion-duration) var(--motion-easing);
}

.video-tile:active {
  opacity: 0.88;
}

.video-cover-btn {
  display: block;
  width: 100%;
  min-height: 0;
  padding: 0;
  border: 0;
  background: transparent;
  border-radius: 0;
}

.video-cover-btn:hover,
.video-cover-btn:active {
  background: transparent;
}

.cover {
  position: relative;
  display: block;
  width: 100%;
  aspect-ratio: 16 / 9;
  overflow: hidden;
  border-radius: var(--radius-md, 12px);
  background: var(--surface-2);
  contain: layout paint;
}

.cover::after {
  content: '';
  position: absolute;
  inset: 0;
  z-index: 2;
  border-radius: inherit;
  box-shadow: inset 0 0 0 1px var(--border-inner);
  pointer-events: none;
}

.duration-badge {
  position: absolute;
  bottom: 0.375rem;
  right: 0.375rem;
  z-index: 1;
  padding: 0.125rem 0.375rem;
  border-radius: var(--radius-xs, 6px);
  color: #F2F3F5;
  background: var(--media-badge-bg, rgba(14, 15, 18, 0.78));
  font-size: 0.6875rem;
  font-weight: 550;
  font-variant-numeric: tabular-nums;
  line-height: 1.35;
}

.duration-badge.above-progress {
  bottom: 0.5625rem;
}

.cover-progress {
  position: absolute;
  left: 0;
  right: 0;
  bottom: 0;
  z-index: 1;
  height: 3px;
  background: rgba(14, 15, 18, 0.58);
}

.cover-progress-fill {
  display: block;
  height: 100%;
  background: var(--accent, #FB7299);
}

.caption {
  display: grid;
  gap: 0.25rem;
  padding: 0.625rem 0 0;
  min-width: 0;
}

.caption-head {
  display: grid;
  grid-template-columns: minmax(0, 1fr) auto;
  align-items: start;
  gap: 0.25rem;
  min-width: 0;
}

.title-btn {
  display: block;
  width: 100%;
  min-height: 0;
  padding: 0;
  border: 0;
  border-radius: 0;
  background: transparent;
  text-align: left;
  justify-content: flex-start;
}

.title-btn:hover,
.title-btn:active {
  background: transparent;
}

.rank-numeral {
  display: inline-block;
  margin-right: 0.375rem;
  font-size: 0.9375rem;
  font-variant-numeric: tabular-nums;
  font-weight: 500;
  color: var(--muted);
}

.rank-numeral.is-top {
  font-weight: 650;
  color: var(--ink);
}

.title-btn strong {
  display: -webkit-box;
  -webkit-line-clamp: 2;
  -webkit-box-orient: vertical;
  overflow: hidden;
  font-size: var(--text-body, 0.875rem);
  font-weight: 500;
  line-height: 1.45;
  color: var(--ink);
}

.tile-menu-btn {
  position: relative;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 1.875rem;
  height: 1.875rem;
  min-width: 1.875rem;
  min-height: 1.875rem;
  margin: -0.25rem -0.25rem 0 0;
  padding: 0;
  border: 0;
  border-radius: var(--radius-pill, 999px);
  background: transparent;
  color: var(--muted);
  cursor: pointer;
  flex-shrink: 0;
  transition:
    opacity var(--motion-duration) var(--motion-easing),
    background var(--motion-duration) var(--motion-easing),
    color var(--motion-duration) var(--motion-easing);
}

.tile-menu-btn::after {
  content: '';
  position: absolute;
  inset: -0.3125rem;
}

.tile-menu-btn svg {
  width: 1rem;
  height: 1rem;
}

.tile-menu-btn:hover {
  background: var(--surface-2);
  color: var(--ink);
}

.tile-menu-btn:active {
  background: var(--surface-hover);
  color: var(--ink);
  opacity: 1;
}

.tile-menu-btn:focus-visible {
  outline: 2px solid var(--focus);
  outline-offset: 1px;
}

@media (hover: hover) and (pointer: fine) {
  .video-tile:hover .cover :deep(img) {
    transform: scale(1.02);
  }

  .tile-menu-btn {
    opacity: 0;
  }

  .video-tile:hover .tile-menu-btn,
  .video-tile:focus-within .tile-menu-btn,
  .tile-menu-btn[aria-expanded="true"] {
    opacity: 0.85;
  }

  .tile-menu-btn:hover,
  .tile-menu-btn[aria-expanded="true"] {
    opacity: 1;
  }
}

@media (prefers-reduced-motion: reduce) {
  .video-tile:hover .cover :deep(img) {
    transform: none;
  }
}

@media (hover: none), (pointer: coarse) {
  .tile-menu-btn {
    opacity: 0.78;
    width: 2.75rem;
    height: 2.75rem;
    min-width: 2.75rem;
    min-height: 2.75rem;
    margin: -0.625rem -0.5rem -0.5rem 0;
  }

  .tile-menu-btn::after {
    inset: 0;
  }
}

.meta-row {
  display: flex;
  align-items: center;
  gap: 0.35rem;
  min-width: 0;
  font-size: var(--text-meta, 0.8125rem);
  color: var(--muted);
  line-height: 1.4;
}

.author-link {
  display: inline;
  min-height: 0;
  padding: 0;
  border: 0;
  border-radius: var(--radius-xs, 6px);
  background: transparent;
  color: var(--muted);
  font-size: var(--text-meta, 0.8125rem);
  line-height: 1.4;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  transition:
    color var(--motion-duration) var(--motion-easing),
    opacity var(--motion-duration) var(--motion-easing);
}

.author-link:hover {
  background: transparent;
  color: var(--ink);
  text-decoration: underline;
}

.author-link:active:not(:disabled) {
  background: transparent;
  opacity: 0.72;
}

.author-name {
  font-size: var(--text-meta, 0.8125rem);
  color: var(--muted);
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.meta-dot {
  flex-shrink: 0;
  color: var(--ink-tertiary, var(--muted));
}

.meta-stat {
  font-size: var(--text-meta, 0.8125rem);
  color: var(--muted);
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
  flex-shrink: 0;
}

.tile-meta {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.35rem;
  font-size: var(--text-micro, 0.75rem);
  color: var(--muted);
  font-variant-numeric: tabular-nums;
}

@media (max-width: 600px) {
  .video-tile {
    display: grid;
    grid-template-columns: 7.5rem minmax(0, 1fr);
    gap: 0.75rem;
    align-items: start;
  }

  .cover {
    border-radius: 8px;
  }

  .caption {
    padding-top: 0.05rem;
    gap: 0.25rem;
  }

  .title-btn strong {
    font-size: 0.84rem;
    line-height: 1.42;
  }

  .rank-numeral {
    font-size: 0.875rem;
  }

  .tile-menu-btn {
    width: 2.75rem;
    height: 2.75rem;
    min-width: 2.75rem;
    min-height: 2.75rem;
    margin: -0.625rem -0.5rem -0.5rem 0;
  }

  .tile-menu-btn::after {
    inset: 0;
  }

  .meta-row,
  .author-link,
  .author-name,
  .meta-stat {
    font-size: var(--text-micro, 0.75rem);
  }
}

@media (max-width: 360px) {
  .video-tile {
    grid-template-columns: 6.5rem minmax(0, 1fr);
    gap: 0.625rem;
  }
}
</style>
