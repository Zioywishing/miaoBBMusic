<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { FileText, MessageSquare, Radio, Repeat2, ThumbsUp, Tv } from '@lucide/vue'
import MediaCover from '@/components/media/MediaCover.vue'
import { parseCommentRichText } from '@/components/comments/richText'
import type { VideoCardModel } from '@/types/app'
import type { DynamicFeedItem, DynamicImage, DynamicLiveCard, DynamicPgcCard } from '@/types/dynamic'

defineOptions({ name: 'DynamicFeedCard' })

export interface DynamicVideoOpenPayload {
  videoId: string
  title: string
  authorName: string
  coverUrl: string
}

export interface DynamicImagePreviewPayload {
  images: string[]
  index: number
  triggerEl?: HTMLElement | null
}

const props = withDefaults(
  defineProps<{
    item: DynamicFeedItem
    liking?: boolean
    showAuthorHeader?: boolean
  }>(),
  {
    liking: false,
    showAuthorHeader: true,
  },
)

const emit = defineEmits<{
  openVideo: [payload: DynamicVideoOpenPayload]
  openVideoId: [videoId: string]
  openLive: [roomId: number]
  openArticle: [item: DynamicFeedItem]
  openUser: [mid: string]
  openComments: [videoId: string]
  openDynamicComments: [item: DynamicFeedItem]
  like: [item: DynamicFeedItem]
  previewImages: [payload: DynamicImagePreviewPayload]
}>()

const avatarBroken = ref(false)
const brokenEmotes = ref(new Set<string>())
const brokenMedia = ref<Record<string, boolean>>({})
const expandedText = ref(false)
const bodyTextRef = ref<HTMLParagraphElement | null>(null)
const isBodyOverflowing = ref(false)

let lastMeasuredWidth = -1
let bodyResizeObserver: ResizeObserver | null = null

watch(
  () => props.item.authorAvatarUrl,
  () => {
    avatarBroken.value = false
  },
)

watch(
  () => props.item.id,
  () => {
    expandedText.value = false
    brokenEmotes.value = new Set()
    brokenMedia.value = {}
  },
)

function markMediaBroken(key: string) {
  brokenMedia.value = { ...brokenMedia.value, [key]: true }
}

function markEmoteBroken(url: string) {
  if (brokenEmotes.value.has(url)) return
  const next = new Set(brokenEmotes.value)
  next.add(url)
  brokenEmotes.value = next
}

const authorInitial = computed(() => {
  const name = props.item.authorName.trim()
  return name ? name.slice(0, 1).toUpperCase() : 'U'
})

const timeLabel = computed(() => {
  if (props.item.pubTimeLabel?.trim()) return props.item.pubTimeLabel.trim()
  return formatRelativeTime(props.item.pubTs)
})

const showOpusTitle = computed(() => {
  const title = props.item.title?.trim() ?? ''
  if (!title) return false
  if (props.item.video && props.item.video.title.trim() === title) return false
  return true
})

const bodySegments = computed(() =>
  parseCommentRichText(props.item.text, {
    emotes: props.item.emotes,
    allowLinks: true,
    allowVideoRefs: true,
  }),
)

function detachBodyResizeObserver() {
  if (bodyResizeObserver) {
    bodyResizeObserver.disconnect()
    bodyResizeObserver = null
  }
}

function measureBodyOverflow(force = false) {
  const el = bodyTextRef.value
  if (!el || !bodySegments.value.length) {
    isBodyOverflowing.value = false
    lastMeasuredWidth = -1
    return
  }
  const currentWidth = el.clientWidth
  if (!force && expandedText.value && currentWidth === lastMeasuredWidth) {
    return
  }
  lastMeasuredWidth = currentWidth
  const wasExpanded = expandedText.value
  if (wasExpanded) {
    el.classList.add('is-clamped')
  }
  const overflows = el.scrollHeight > el.clientHeight + 1
  if (wasExpanded) {
    el.classList.remove('is-clamped')
  }
  isBodyOverflowing.value = overflows
  if (!overflows && expandedText.value) {
    expandedText.value = false
  }
}

function attachBodyResizeObserver(el: HTMLParagraphElement | null) {
  detachBodyResizeObserver()
  if (!el || typeof ResizeObserver === 'undefined') return
  bodyResizeObserver = new ResizeObserver(() => {
    measureBodyOverflow(false)
  })
  bodyResizeObserver.observe(el)
}

watch(bodyTextRef, (el) => {
  attachBodyResizeObserver(el)
  void nextTick(() => measureBodyOverflow(true))
})

watch(
  [() => props.item.id, () => props.item.text] as const,
  () => {
    lastMeasuredWidth = -1
    void nextTick(() => measureBodyOverflow(true))
  },
)

onMounted(() => {
  attachBodyResizeObserver(bodyTextRef.value)
  void nextTick(() => measureBodyOverflow(true))
})

onBeforeUnmount(() => {
  detachBodyResizeObserver()
})

const SINGLE_IMAGE_MAX_WIDTH_REM = 22
const SINGLE_IMAGE_MAX_HEIGHT_REM = 20
const SINGLE_IMAGE_BASE_PX_PER_REM = 16
const SINGLE_IMAGE_MIN_RATIO = 0.15
const SINGLE_IMAGE_MAX_RATIO = 6

function resolveSingleImageBox(img: DynamicImage): { widthRem: number; ratio: number } | null {
  if (!(img.width > 0 && img.height > 0)) return null
  const naturalWidthRem = img.width / SINGLE_IMAGE_BASE_PX_PER_REM
  const naturalHeightRem = img.height / SINGLE_IMAGE_BASE_PX_PER_REM
  const ratio = Math.min(
    SINGLE_IMAGE_MAX_RATIO,
    Math.max(SINGLE_IMAGE_MIN_RATIO, naturalWidthRem / naturalHeightRem),
  )
  const fittedWidthRem = Math.min(
    SINGLE_IMAGE_MAX_WIDTH_REM,
    Math.max(naturalWidthRem, naturalHeightRem * ratio),
  )
  const widthRem = Math.min(fittedWidthRem, SINGLE_IMAGE_MAX_HEIGHT_REM * ratio)
  return {
    widthRem: Number(widthRem.toFixed(4)),
    ratio: Number(ratio.toFixed(4)),
  }
}

function getSingleImageButtonStyle(img: DynamicImage): Record<string, string> | undefined {
  const box = resolveSingleImageBox(img)
  if (!box) return undefined
  return { width: `${box.widthRem}rem` }
}

function getSingleImageStyle(img: DynamicImage): Record<string, string> | undefined {
  const box = resolveSingleImageBox(img)
  if (!box) return undefined
  return {
    width: '100%',
    aspectRatio: String(box.ratio),
  }
}

const origSegments = computed(() => {
  const orig = props.item.orig
  if (!orig || orig.deleted || !orig.text) return []
  return parseCommentRichText(orig.text, {
    emotes: orig.emotes,
    allowLinks: true,
    allowVideoRefs: true,
  })
})

const primaryImageGridClass = computed(() => resolveImageGridClass(props.item.images.length))
const origImageGridClass = computed(() => resolveImageGridClass(props.item.orig?.images.length ?? 0))

const isPureVideoDynamic = computed(
  () =>
    props.item.kind === 'av' &&
    Boolean(props.item.video?.videoId) &&
    (props.item.commentType === 1 || props.item.commentType == null),
)

const dynamicCommentOid = computed(() => {
  const explicit = props.item.commentIdStr?.trim() ?? ''
  if (explicit) return explicit
  if (
    (props.item.kind === 'forward' || props.item.kind === 'word') &&
    /^\d+$/.test(props.item.id.trim())
  ) {
    return props.item.id.trim()
  }
  return ''
})

const dynamicCommentType = computed<number | null>(() => {
  if (typeof props.item.commentType === 'number' && Number.isFinite(props.item.commentType) && props.item.commentType > 0) {
    return Math.floor(props.item.commentType)
  }
  if (
    (props.item.kind === 'forward' || props.item.kind === 'word') &&
    /^\d+$/.test(props.item.id.trim())
  ) {
    return 17
  }
  return null
})

const canOpenDynamicCommentDrawer = computed(
  () => !isPureVideoDynamic.value && Boolean(dynamicCommentOid.value && dynamicCommentType.value),
)

const canOpenComments = computed(
  () => isPureVideoDynamic.value || canOpenDynamicCommentDrawer.value,
)

function resolveImageGridClass(count: number): string {
  if (count <= 1) return 'is-single'
  if (count === 2 || count === 4) return 'is-two'
  return 'is-three'
}

function handleOpenVideo(video: VideoCardModel) {
  emit('openVideo', {
    videoId: video.videoId,
    title: video.title,
    authorName: video.authorName || props.item.authorName,
    coverUrl: video.coverId,
  })
}

function resolvePgcTarget(pgc: DynamicPgcCard): string {
  if (typeof pgc.epId === 'number' && pgc.epId > 0) return `ep${pgc.epId}`
  if (typeof pgc.seasonId === 'number' && pgc.seasonId > 0) return `ss${pgc.seasonId}`
  return ''
}

function handleOpenLive(live: DynamicLiveCard) {
  if (!live.roomId || live.roomId <= 0) return
  emit('openLive', live.roomId)
}

function handleOpenPgc(pgc: DynamicPgcCard) {
  const target = resolvePgcTarget(pgc)
  if (!target) return
  emit('openVideo', {
    videoId: target,
    title: pgc.title,
    authorName: pgc.badge || props.item.authorName,
    coverUrl: pgc.coverUrl,
  })
}

function liveWatchedLabel(live: DynamicLiveCard): string {
  const watched = live.watchedText?.trim()
  if (watched) return watched
  if (live.online > 0) return `${formatCompactCount(live.online)}人气`
  return ''
}

function buildPgcMeta(pgc: DynamicPgcCard): string {
  const parts: string[] = [pgc.badge?.trim() || '番剧']
  if (pgc.playText?.trim()) parts.push(pgc.playText.trim())
  if (pgc.durationText?.trim()) parts.push(pgc.durationText.trim())
  return parts.join(' · ')
}

function handlePreviewImages(images: DynamicImage[], index: number, event: MouseEvent) {
  const urls = images.map((img) => img.url).filter(Boolean)
  if (!urls.length) return
  emit('previewImages', {
    images: urls,
    index,
    triggerEl: (event.currentTarget as HTMLElement | null) ?? null,
  })
}

function handleOpenComments() {
  if (isPureVideoDynamic.value && props.item.video?.videoId) {
    emit('openComments', props.item.video.videoId)
    return
  }
  if (canOpenDynamicCommentDrawer.value) {
    emit('openDynamicComments', props.item)
  }
}

function formatCompactCount(count: number): string {
  if (!count || count <= 0) return ''
  if (count >= 100_000_000) return `${(count / 100_000_000).toFixed(1).replace(/\.0$/, '')}亿`
  if (count >= 10_000) return `${(count / 10_000).toFixed(1).replace(/\.0$/, '')}万`
  return String(count)
}

function formatDuration(durationMs: number): string {
  if (!durationMs || durationMs <= 0) return ''
  const totalSec = Math.floor(durationMs / 1000)
  const h = Math.floor(totalSec / 3600)
  const m = Math.floor((totalSec % 3600) / 60)
  const s = totalSec % 60
  if (h > 0) return `${h}:${String(m).padStart(2, '0')}:${String(s).padStart(2, '0')}`
  return `${String(m).padStart(2, '0')}:${String(s).padStart(2, '0')}`
}

function formatRelativeTime(ts: number): string {
  if (!ts) return ''
  const ms = ts > 1_000_000_000_000 ? ts : ts * 1000
  const diffSec = Math.floor((Date.now() - ms) / 1000)
  if (diffSec < 60) return '刚刚'
  if (diffSec < 3600) return `${Math.floor(diffSec / 60)}分钟前`
  if (diffSec < 86400) return `${Math.floor(diffSec / 3600)}小时前`
  if (diffSec < 86400 * 7) return `${Math.floor(diffSec / 86400)}天前`
  const date = new Date(ms)
  return `${date.getFullYear()}-${String(date.getMonth() + 1).padStart(2, '0')}-${String(date.getDate()).padStart(2, '0')}`
}

function buildVideoMeta(video: VideoCardModel): string {
  const parts: string[] = []
  const dur = formatDuration(video.durationMs)
  if (dur) parts.push(dur)
  const plays = formatCompactCount(video.plays)
  if (plays) parts.push(`${plays}播放`)
  if (typeof video.danmakuCount === 'number' && video.danmakuCount > 0) {
    parts.push(`${formatCompactCount(video.danmakuCount)}弹幕`)
  }
  return parts.join(' · ')
}
</script>

<template>
  <article
    class="dynamic-card"
    :data-dynamic-id="item.id"
    :data-dynamic-kind="item.kind"
  >
    <header v-if="showAuthorHeader" class="card-header">
      <button
        type="button"
        class="avatar-btn"
        :aria-label="`查看 ${item.authorName} 的空间`"
        :disabled="!item.authorMid"
        @click="item.authorMid && emit('openUser', item.authorMid)"
      >
        <img
          v-if="item.authorAvatarUrl && !avatarBroken"
          :src="item.authorAvatarUrl"
          :alt="item.authorName"
          loading="lazy"
          decoding="async"
          class="avatar-img"
          @error="avatarBroken = true"
        />
        <span v-else class="avatar-fallback" aria-hidden="true">{{ authorInitial }}</span>
      </button>

      <div class="author-meta">
        <button
          type="button"
          class="author-name"
          :disabled="!item.authorMid"
          @click="item.authorMid && emit('openUser', item.authorMid)"
        >
          {{ item.authorName }}
        </button>
        <span v-if="timeLabel" class="pub-time">· {{ timeLabel }}</span>
      </div>
    </header>

    <div class="card-content" :class="{ 'is-indented': showAuthorHeader }">
      <h3 v-if="showOpusTitle" class="opus-title">{{ item.title }}</h3>

      <p
        v-if="bodySegments.length"
        ref="bodyTextRef"
        class="dynamic-text"
        :class="{ 'is-clamped': !expandedText }"
      >
        <template v-for="(seg, idx) in bodySegments" :key="idx">
          <span v-if="seg.type === 'text'">{{ seg.text }}</span>
          <template v-else-if="seg.type === 'emote'">
            <img
              v-if="!brokenEmotes.has(seg.url)"
              class="seg-emote"
              :class="{ 'is-large': seg.size === 2 }"
              :src="seg.url"
              :alt="seg.text"
              :title="seg.text"
              loading="lazy"
              decoding="async"
              @load="measureBodyOverflow(true)"
              @error="markEmoteBroken(seg.url)"
            />
            <span v-else class="seg-emote-fallback">{{ seg.text }}</span>
          </template>
          <span v-else-if="seg.type === 'mention'" class="seg-mention">{{ seg.text }}</span>
          <button
            v-else-if="seg.type === 'videoRef'"
            type="button"
            class="rich-ref-btn"
            :aria-label="`打开视频 ${seg.videoId}`"
            @click="emit('openVideoId', seg.videoId)"
          >
            {{ seg.text }}
          </button>
          <a
            v-else-if="seg.type === 'link'"
            class="rich-ext-link"
            :href="seg.href"
            target="_blank"
            rel="noopener noreferrer"
          >
            {{ seg.text }}
          </a>
          <span v-else>{{ seg.text }}</span>
        </template>
      </p>

      <button
        v-if="isBodyOverflowing && !item.hasFullArticle"
        type="button"
        class="expand-text-btn"
        :aria-expanded="expandedText"
        @click="expandedText = !expandedText"
      >
        {{ expandedText ? '收起' : '展开全文' }}
      </button>

      <button
        v-if="item.hasFullArticle"
        type="button"
        class="read-full-btn"
        data-testid="dynamic-read-full-btn"
        @click="emit('openArticle', item)"
      >
        <FileText class="read-full-icon" aria-hidden="true" />
        <span>阅读全文</span>
      </button>

      <button
        v-if="item.video"
        type="button"
        class="video-attachment"
        data-testid="dynamic-video-card"
        @click="handleOpenVideo(item.video)"
      >
        <MediaCover
          class="video-cover"
          :media-key="item.video.videoId"
          :src="item.video.coverId"
          :alt="item.video.title"
          presentation="preview"
          lazy
        />
        <span class="video-info">
          <span class="video-title">{{ item.video.title }}</span>
          <span v-if="buildVideoMeta(item.video)" class="video-meta">{{ buildVideoMeta(item.video) }}</span>
        </span>
      </button>

      <button
        v-if="item.live && item.live.roomId > 0"
        type="button"
        class="rich-attachment live-attachment"
        data-testid="dynamic-live-card"
        @click="handleOpenLive(item.live)"
      >
        <span class="rich-cover">
          <img
            v-if="item.live.coverUrl && !brokenMedia[`live-${item.id}`]"
            :src="item.live.coverUrl"
            :alt="item.live.title"
            loading="lazy"
            decoding="async"
            @error="markMediaBroken(`live-${item.id}`)"
          />
          <Radio v-else class="rich-cover-fallback" aria-hidden="true" />
        </span>
        <span class="rich-info">
          <span class="rich-title">{{ item.live.title }}</span>
          <span class="rich-meta live-meta">
            <span
              class="live-status-dot"
              :class="{ 'is-live': item.live.liveStatus === 1 }"
              aria-hidden="true"
            />
            <span :class="{ 'live-status-active': item.live.liveStatus === 1 }">
              {{ item.live.liveStatus === 1 ? '直播中' : '已下播' }}
            </span>
            <template v-if="item.live.areaName">
              <span aria-hidden="true">·</span>
              <span class="meta-truncate">{{ item.live.areaName }}</span>
            </template>
            <template v-if="item.live.liveStatus === 1 && liveWatchedLabel(item.live)">
              <span aria-hidden="true">·</span>
              <span>{{ liveWatchedLabel(item.live) }}</span>
            </template>
          </span>
        </span>
      </button>

      <button
        v-if="item.pgc && resolvePgcTarget(item.pgc)"
        type="button"
        class="rich-attachment pgc-attachment"
        data-testid="dynamic-pgc-card"
        @click="handleOpenPgc(item.pgc)"
      >
        <span class="rich-cover">
          <MediaCover
            v-if="item.pgc.coverUrl && !brokenMedia[`pgc-${item.id}`]"
            class="rich-cover-media"
            :media-key="resolvePgcTarget(item.pgc)"
            :src="item.pgc.coverUrl"
            :alt="item.pgc.title"
            presentation="preview"
            lazy
          />
          <Tv v-else class="rich-cover-fallback" aria-hidden="true" />
        </span>
        <span class="rich-info">
          <span class="rich-title">{{ item.pgc.title }}</span>
          <span class="rich-meta">{{ buildPgcMeta(item.pgc) }}</span>
        </span>
      </button>

      <div
        v-if="item.images.length"
        class="image-grid"
        :class="primaryImageGridClass"
        data-testid="dynamic-image-grid"
      >
        <button
          v-for="(img, idx) in item.images"
          :key="`${img.url}-${idx}`"
          type="button"
          class="grid-image-btn"
          :style="item.images.length === 1 ? getSingleImageButtonStyle(img) : undefined"
          :aria-label="`查看动态图片 ${idx + 1}`"
          data-testid="dynamic-image-thumb"
          @click="handlePreviewImages(item.images, idx, $event)"
        >
          <img
            :src="img.url"
            :alt="`动态配图 ${idx + 1}`"
            :width="img.width > 0 ? img.width : undefined"
            :height="img.height > 0 ? img.height : undefined"
            :style="item.images.length === 1 ? getSingleImageStyle(img) : undefined"
            loading="lazy"
            decoding="async"
            class="grid-image"
          />
        </button>
      </div>

      <div
        v-if="item.kind === 'forward' && item.orig"
        class="forward-quote"
        data-testid="dynamic-forward-quote"
      >
        <p
          v-if="item.orig.deleted"
          class="orig-deleted"
          data-testid="dynamic-orig-deleted"
        >
          {{ item.orig.deletedReason || '原动态已失效' }}
        </p>

        <template v-else>
          <button
            v-if="item.orig.authorName"
            type="button"
            class="orig-author"
            :disabled="!item.orig.authorMid"
            @click="item.orig.authorMid && emit('openUser', item.orig.authorMid)"
          >
            @{{ item.orig.authorName }}
          </button>

          <p v-if="origSegments.length" class="orig-text">
            <template v-for="(seg, idx) in origSegments" :key="idx">
              <span v-if="seg.type === 'text'">{{ seg.text }}</span>
              <template v-else-if="seg.type === 'emote'">
                <img
                  v-if="!brokenEmotes.has(seg.url)"
                  class="seg-emote"
                  :class="{ 'is-large': seg.size === 2 }"
                  :src="seg.url"
                  :alt="seg.text"
                  :title="seg.text"
                  loading="lazy"
                  decoding="async"
                  @error="markEmoteBroken(seg.url)"
                />
                <span v-else class="seg-emote-fallback">{{ seg.text }}</span>
              </template>
              <span v-else-if="seg.type === 'mention'" class="seg-mention">{{ seg.text }}</span>
              <button
                v-else-if="seg.type === 'videoRef'"
                type="button"
                class="rich-ref-btn"
                @click="emit('openVideoId', seg.videoId)"
              >
                {{ seg.text }}
              </button>
              <a
                v-else-if="seg.type === 'link'"
                class="rich-ext-link"
                :href="seg.href"
                target="_blank"
                rel="noopener noreferrer"
              >
                {{ seg.text }}
              </a>
              <span v-else>{{ seg.text }}</span>
            </template>
          </p>

          <button
            v-if="item.orig.video"
            type="button"
            class="video-attachment is-orig"
            data-testid="dynamic-orig-video"
            @click="handleOpenVideo(item.orig.video)"
          >
            <MediaCover
              class="video-cover"
              :media-key="item.orig.video.videoId"
              :src="item.orig.video.coverId"
              :alt="item.orig.video.title"
              presentation="preview"
              lazy
            />
            <span class="video-info">
              <span class="video-title">{{ item.orig.video.title }}</span>
              <span v-if="buildVideoMeta(item.orig.video)" class="video-meta">{{ buildVideoMeta(item.orig.video) }}</span>
            </span>
          </button>

          <button
            v-if="item.orig.live && item.orig.live.roomId > 0"
            type="button"
            class="rich-attachment live-attachment is-orig"
            data-testid="dynamic-orig-live-card"
            @click="handleOpenLive(item.orig.live)"
          >
            <span class="rich-cover">
              <img
                v-if="item.orig.live.coverUrl && !brokenMedia[`orig-live-${item.id}`]"
                :src="item.orig.live.coverUrl"
                :alt="item.orig.live.title"
                loading="lazy"
                decoding="async"
                @error="markMediaBroken(`orig-live-${item.id}`)"
              />
              <Radio v-else class="rich-cover-fallback" aria-hidden="true" />
            </span>
            <span class="rich-info">
              <span class="rich-title">{{ item.orig.live.title }}</span>
              <span class="rich-meta live-meta">
                <span
                  class="live-status-dot"
                  :class="{ 'is-live': item.orig.live.liveStatus === 1 }"
                  aria-hidden="true"
                />
                <span :class="{ 'live-status-active': item.orig.live.liveStatus === 1 }">
                  {{ item.orig.live.liveStatus === 1 ? '直播中' : '已下播' }}
                </span>
                <template v-if="item.orig.live.areaName">
                  <span aria-hidden="true">·</span>
                  <span class="meta-truncate">{{ item.orig.live.areaName }}</span>
                </template>
                <template v-if="item.orig.live.liveStatus === 1 && liveWatchedLabel(item.orig.live)">
                  <span aria-hidden="true">·</span>
                  <span>{{ liveWatchedLabel(item.orig.live) }}</span>
                </template>
              </span>
            </span>
          </button>

          <button
            v-if="item.orig.pgc && resolvePgcTarget(item.orig.pgc)"
            type="button"
            class="rich-attachment pgc-attachment is-orig"
            data-testid="dynamic-orig-pgc-card"
            @click="handleOpenPgc(item.orig.pgc)"
          >
            <span class="rich-cover">
              <MediaCover
                v-if="item.orig.pgc.coverUrl && !brokenMedia[`orig-pgc-${item.id}`]"
                class="rich-cover-media"
                :media-key="resolvePgcTarget(item.orig.pgc)"
                :src="item.orig.pgc.coverUrl"
                :alt="item.orig.pgc.title"
                presentation="preview"
                lazy
              />
              <Tv v-else class="rich-cover-fallback" aria-hidden="true" />
            </span>
            <span class="rich-info">
              <span class="rich-title">{{ item.orig.pgc.title }}</span>
              <span class="rich-meta">{{ buildPgcMeta(item.orig.pgc) }}</span>
            </span>
          </button>

          <div
            v-if="item.orig.images.length"
            class="image-grid is-orig"
            :class="origImageGridClass"
          >
            <button
              v-for="(img, idx) in item.orig.images"
              :key="`${img.url}-${idx}`"
              type="button"
              class="grid-image-btn"
              :style="item.orig.images.length === 1 ? getSingleImageButtonStyle(img) : undefined"
              :aria-label="`查看原动态图片 ${idx + 1}`"
              @click="handlePreviewImages(item.orig.images, idx, $event)"
            >
              <img
                :src="img.url"
                :alt="`原动态配图 ${idx + 1}`"
                :width="img.width > 0 ? img.width : undefined"
                :height="img.height > 0 ? img.height : undefined"
                :style="item.orig.images.length === 1 ? getSingleImageStyle(img) : undefined"
                loading="lazy"
                decoding="async"
                class="grid-image"
              />
            </button>
          </div>
        </template>
      </div>

      <footer class="card-footer">
        <button
          type="button"
          class="footer-btn"
          :class="{ 'is-active': item.liked }"
          :aria-pressed="item.liked"
          :aria-label="item.liked ? '取消点赞动态' : '点赞动态'"
          :disabled="liking"
          data-testid="dynamic-like-btn"
          @click="emit('like', item)"
        >
          <ThumbsUp :fill="item.liked ? 'currentColor' : 'none'" aria-hidden="true" />
          <span>{{ formatCompactCount(item.likeCount) || '赞' }}</span>
        </button>

        <button
          v-if="canOpenComments"
          type="button"
          class="footer-btn"
          aria-label="查看评论"
          data-testid="dynamic-comment-btn"
          @click="handleOpenComments"
        >
          <MessageSquare aria-hidden="true" />
          <span>{{ formatCompactCount(item.commentCount) || '评论' }}</span>
        </button>
        <span v-else class="footer-stat">
          <MessageSquare aria-hidden="true" />
          <span>{{ formatCompactCount(item.commentCount) || '0' }}</span>
        </span>

        <span class="footer-stat">
          <Repeat2 aria-hidden="true" />
          <span>{{ formatCompactCount(item.forwardCount) || '0' }}</span>
        </span>
      </footer>
    </div>
  </article>
</template>

<style scoped>
.dynamic-card {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: .65rem;
  min-width: 0;
  padding: 1rem 1.25rem;
  border-radius: var(--radius-lg, 1rem);
  background: var(--surface-1, var(--surface));
  border: 1px solid var(--border-subtle, var(--line));
  box-shadow: var(--shadow-sm);
  contain: style;
}

.card-header {
  display: flex;
  align-items: center;
  gap: .7rem;
  min-width: 0;
}

.avatar-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 2.375rem;
  height: 2.375rem;
  padding: 0;
  border: 1px solid var(--border-subtle, var(--line));
  border-radius: 50%;
  background: var(--surface-2, var(--soft));
  color: var(--ink);
  overflow: hidden;
  flex-shrink: 0;
  cursor: pointer;
}

.avatar-btn:disabled {
  cursor: default;
}

.avatar-img {
  display: block;
  width: 100%;
  height: 100%;
  object-fit: cover;
}

.avatar-fallback {
  font-size: .84rem;
  font-weight: 600;
  color: var(--muted);
}

.author-meta {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  gap: .15rem .45rem;
  min-width: 0;
}

.author-name {
  min-height: 2.25rem;
  padding: 0;
  border: 0;
  background: transparent;
  color: var(--ink);
  font: inherit;
  font-size: .9rem;
  font-weight: 600;
  cursor: pointer;
  text-align: left;
}

.author-name:hover:not(:disabled) {
  text-decoration: underline;
}

.author-name:disabled {
  cursor: default;
}

.pub-time {
  color: var(--muted-2, var(--muted));
  font-size: .76rem;
  font-variant-numeric: tabular-nums;
}

.card-content {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: .7rem;
  min-width: 0;
}

.card-content.is-indented {
  padding-left: 3.075rem;
}

.opus-title {
  margin: 0;
  color: var(--ink);
  font-size: .95rem;
  font-weight: 600;
  line-height: 1.45;
  user-select: text;
  -webkit-user-select: text;
}

.dynamic-text,
.orig-text {
  margin: 0;
  color: var(--ink);
  font-size: .9rem;
  line-height: 1.65;
  white-space: pre-wrap;
  word-break: break-word;
  user-select: text;
  -webkit-user-select: text;
}

.orig-text {
  font-size: .84rem;
  line-height: 1.55;
}

.dynamic-text.is-clamped {
  display: -webkit-box;
  -webkit-box-orient: vertical;
  -webkit-line-clamp: 6;
  overflow: hidden;
}

.seg-emote {
  display: inline-block;
  width: 1.25em;
  height: 1.25em;
  vertical-align: -0.2em;
  margin: 0 .08em;
  object-fit: contain;
}

.seg-emote.is-large {
  width: 2.5rem;
  height: 2.5rem;
  vertical-align: middle;
}

.seg-emote-fallback {
  color: var(--muted);
}

.seg-mention {
  color: var(--accent-ink, var(--ink));
  font-weight: 500;
}

.rich-ref-btn,
.rich-ext-link {
  display: inline;
  padding: 0;
  border: 0;
  background: transparent;
  color: var(--accent-ink, var(--ink));
  font: inherit;
  text-decoration: underline;
  text-underline-offset: 2px;
  cursor: pointer;
}

.rich-ref-btn:hover,
.rich-ext-link:hover {
  opacity: .8;
}

.expand-text-btn {
  justify-self: start;
  display: inline-flex;
  align-items: center;
  min-height: 2.25rem;
  padding: 0 .65rem;
  margin-left: -.65rem;
  border: 0;
  border-radius: var(--radius-pill, 999px);
  background: transparent;
  color: var(--muted);
  font: inherit;
  font-size: .82rem;
  font-weight: 500;
  cursor: pointer;
  transition: background var(--motion-duration) var(--motion-easing), color var(--motion-duration) var(--motion-easing);
}

.expand-text-btn:hover {
  background: var(--surface-2, var(--soft));
  color: var(--ink);
}

.expand-text-btn:active {
  opacity: .75;
}

.video-attachment {
  display: grid;
  grid-template-columns: 13.5rem minmax(0, 1fr);
  gap: .85rem;
  align-items: center;
  width: 100%;
  padding: .625rem;
  border: 1px solid var(--border-subtle, var(--line));
  background: var(--surface-2, var(--soft));
  color: inherit;
  text-align: left;
  cursor: pointer;
  border-radius: var(--radius-md, .75rem);
  transition:
    background var(--motion-duration, 160ms) var(--motion-easing, ease),
    border-color var(--motion-duration, 160ms) var(--motion-easing, ease),
    opacity var(--motion-duration, 160ms) var(--motion-easing, ease);
}

.video-attachment:hover {
  border-color: var(--border-strong, var(--line));
}

.video-attachment:active {
  opacity: .82;
}

.video-cover {
  display: block;
  width: 100%;
  aspect-ratio: 16 / 9;
  border-radius: var(--radius-sm, .5rem);
  overflow: hidden;
  background: var(--surface-3, var(--soft));
  box-shadow: inset 0 0 0 1px var(--border-inner, var(--line));
}

.video-info {
  display: grid;
  gap: .35rem;
  align-content: center;
  min-width: 0;
  padding-right: .25rem;
}

.video-title {
  color: var(--ink);
  font-size: .88rem;
  font-weight: 550;
  line-height: 1.45;
  display: -webkit-box;
  -webkit-box-orient: vertical;
  -webkit-line-clamp: 2;
  overflow: hidden;
}

.video-meta {
  color: var(--muted);
  font-size: .76rem;
  font-variant-numeric: tabular-nums;
}

.image-grid {
  display: grid;
  gap: .4rem;
}

.image-grid.is-single {
  grid-template-columns: minmax(0, 1fr);
  justify-items: start;
  max-width: min(22rem, 100%);
}

.image-grid.is-two {
  grid-template-columns: repeat(2, minmax(0, 1fr));
  max-width: min(24rem, 100%);
}

.image-grid.is-three {
  grid-template-columns: repeat(3, minmax(0, 1fr));
  max-width: min(28rem, 100%);
}

.grid-image-btn {
  display: block;
  width: 100%;
  padding: 0;
  border: 1px solid var(--border-inner, var(--line));
  border-radius: var(--radius-md, .75rem);
  background: var(--surface-2, var(--soft));
  overflow: hidden;
  cursor: zoom-in;
}

.image-grid.is-two .grid-image-btn,
.image-grid.is-three .grid-image-btn {
  aspect-ratio: 1 / 1;
}

.grid-image {
  display: block;
  width: 100%;
  height: 100%;
  object-fit: cover;
  transition: transform var(--motion-duration, 160ms) var(--motion-easing, ease);
}

@media (hover: hover) and (pointer: fine) {
  .grid-image-btn:hover .grid-image {
    transform: scale(1.02);
  }
}

.image-grid.is-single .grid-image-btn {
  width: auto;
  max-width: 100%;
  min-width: 0;
}

.image-grid.is-single .grid-image {
  width: auto;
  height: auto;
  max-width: 100%;
  max-height: 20rem;
  object-fit: contain;
}

.grid-image-btn:active {
  opacity: .84;
}

.forward-quote {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: .55rem;
  margin-top: .1rem;
  padding: .85rem 1rem;
  border-radius: var(--radius-md, .75rem);
  background: var(--surface-2, var(--soft));
  border: 1px solid var(--border-subtle, var(--line));
  min-width: 0;
}

.forward-quote .video-attachment {
  background: var(--surface-1, var(--surface));
}

.orig-author {
  justify-self: start;
  padding: 0;
  border: 0;
  background: transparent;
  color: var(--ink);
  font: inherit;
  font-size: .82rem;
  font-weight: 600;
  cursor: pointer;
}

.orig-author:hover:not(:disabled) {
  text-decoration: underline;
}

.orig-author:disabled {
  cursor: default;
}

.orig-deleted {
  margin: 0;
  padding: .25rem 0;
  color: var(--muted);
  font-size: .84rem;
}

.card-footer {
  display: flex;
  align-items: center;
  gap: .35rem;
  margin-top: .15rem;
}

.footer-btn,
.footer-stat {
  display: inline-flex;
  align-items: center;
  gap: .35rem;
  min-height: 2rem;
  padding: 0 .7rem;
  border: 1px solid transparent;
  border-radius: var(--radius-pill, 999px);
  background: transparent;
  color: var(--muted);
  font: inherit;
  font-size: .8rem;
  font-variant-numeric: tabular-nums;
  transition:
    background var(--motion-duration, 160ms) var(--motion-easing, ease),
    color var(--motion-duration, 160ms) var(--motion-easing, ease),
    border-color var(--motion-duration, 160ms) var(--motion-easing, ease),
    opacity var(--motion-duration, 160ms) var(--motion-easing, ease);
}

.footer-btn {
  cursor: pointer;
}

.footer-btn:hover:not(:disabled) {
  color: var(--ink);
  background: var(--surface-2, var(--soft));
}

.footer-btn:active:not(:disabled) {
  background: var(--surface-2, var(--soft));
  opacity: .78;
}

.footer-btn.is-active {
  background: var(--accent-soft, var(--surface-2));
  color: var(--ink);
  border-color: transparent;
  font-weight: 550;
}

.footer-btn.is-active svg {
  color: var(--accent, var(--ink));
}

.footer-btn:disabled {
  opacity: .55;
  cursor: default;
}

.footer-btn svg,
.footer-stat svg {
  width: .92rem;
  height: .92rem;
  flex-shrink: 0;
}

.read-full-btn {
  justify-self: start;
  display: inline-flex;
  align-items: center;
  gap: .32rem;
  padding: .25rem 0;
  border: 0;
  background: transparent;
  color: var(--ink-secondary);
  font: inherit;
  font-size: var(--text-meta, .8125rem);
  font-weight: 500;
  cursor: pointer;
  transition: color var(--motion-duration, 160ms) var(--motion-easing, ease), opacity var(--motion-duration, 160ms) var(--motion-easing, ease);
}

.read-full-btn:hover {
  color: var(--ink);
  text-decoration: underline;
  text-underline-offset: 3px;
}

.read-full-btn:active {
  opacity: .76;
}

.read-full-icon {
  width: .875rem;
  height: .875rem;
  flex-shrink: 0;
}

.rich-attachment {
  display: grid;
  grid-template-columns: 10rem minmax(0, 1fr);
  justify-content: stretch;
  justify-items: stretch;
  align-items: center;
  gap: .85rem;
  width: 100%;
  min-width: 0;
  padding: .6rem;
  border-radius: var(--radius-sm, 10px);
  background: var(--surface-2, var(--soft));
  border: 1px solid var(--border-subtle, var(--line));
  color: inherit;
  font: inherit;
  text-align: left;
  cursor: pointer;
  transition:
    background var(--motion-duration, 160ms) var(--motion-easing, ease),
    border-color var(--motion-duration, 160ms) var(--motion-easing, ease),
    opacity var(--motion-duration, 160ms) var(--motion-easing, ease);
}

.rich-attachment:hover {
  background: var(--surface-hover, var(--surface-2));
  border-color: var(--border-strong, var(--line));
}

.rich-attachment:active {
  opacity: .82;
}

.rich-attachment.is-orig {
  grid-template-columns: 8.5rem minmax(0, 1fr);
  background: var(--surface-1, var(--surface));
}

.rich-cover {
  position: relative;
  display: grid;
  place-items: center;
  width: 100%;
  aspect-ratio: 16 / 9;
  border-radius: var(--radius-xs, 6px);
  overflow: hidden;
  background: var(--surface-3, var(--soft));
  box-shadow: inset 0 0 0 1px var(--border-inner, var(--line));
}

.rich-cover img,
.rich-cover-media {
  display: block;
  width: 100%;
  height: 100%;
  object-fit: cover;
}

.rich-cover-fallback {
  width: 1.35rem;
  height: 1.35rem;
  color: var(--ink-tertiary, var(--muted));
}

.rich-info {
  display: grid;
  gap: .35rem;
  align-content: center;
  min-width: 0;
  padding-right: .2rem;
}

.rich-title {
  color: var(--ink);
  font-size: .875rem;
  font-weight: 550;
  line-height: 1.45;
  display: -webkit-box;
  -webkit-box-orient: vertical;
  -webkit-line-clamp: 2;
  overflow: hidden;
  overflow-wrap: anywhere;
}

.rich-meta {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: .25rem .35rem;
  min-width: 0;
  color: var(--muted);
  font-size: .75rem;
  font-variant-numeric: tabular-nums;
  line-height: 1.4;
}

.live-status-dot {
  width: 6px;
  height: 6px;
  border-radius: 50%;
  flex-shrink: 0;
  background: var(--ink-tertiary, var(--muted));
}

.live-status-dot.is-live {
  background: var(--live, #FB5A7A);
  box-shadow: 0 0 0 2px var(--live-soft, rgba(251, 90, 122, 0.14));
}

.live-status-active {
  color: var(--ink-secondary);
  font-weight: 500;
}

.meta-truncate {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

@media (max-width: 600px) {
  .dynamic-card {
    padding: .9rem 1rem;
    border-radius: var(--radius-md, .75rem);
  }

  .avatar-btn {
    width: 2.125rem;
    height: 2.125rem;
  }

  .card-content.is-indented {
    padding-left: 0;
  }

  .author-name,
  .expand-text-btn,
  .read-full-btn,
  .footer-btn,
  .footer-stat {
    min-height: 2.5rem;
  }
}

@media (max-width: 480px) {
  .video-attachment {
    grid-template-columns: minmax(0, 1fr);
    gap: .55rem;
  }

  .rich-attachment {
    grid-template-columns: 6.75rem minmax(0, 1fr);
    gap: .65rem;
    padding: .5rem;
  }

  .rich-attachment.is-orig {
    grid-template-columns: 6rem minmax(0, 1fr);
    gap: .55rem;
    padding: .45rem;
  }
}

@media (max-width: 360px) {
  .rich-attachment {
    grid-template-columns: 6rem minmax(0, 1fr);
    gap: .55rem;
    padding: .45rem;
  }

  .rich-attachment.is-orig {
    grid-template-columns: 5.25rem minmax(0, 1fr);
    gap: .5rem;
    padding: .45rem;
  }

  .rich-title {
    font-size: .825rem;
  }
}

@media (prefers-reduced-motion: reduce) {
  .grid-image {
    transition: none;
  }
}
</style>
