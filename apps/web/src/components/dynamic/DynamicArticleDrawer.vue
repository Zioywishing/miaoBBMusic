<script setup lang="ts">
import { computed, inject, onBeforeUnmount, onDeactivated, ref, watch } from 'vue'
import { routeLocationKey } from 'vue-router'
import { FileX, MessageSquare, RotateCcw } from '@lucide/vue'
import { parseCommentRichText } from '@/components/comments/richText'
import ImageGalleryLightbox from '@/components/media/ImageGalleryLightbox.vue'
import { UiButton, UiDrawer, UiSkeleton } from '@/components/ui'
import { SERVICES_KEY } from '@/services/context'
import type { DynamicArticleDetail } from '@/types/dynamic'
import { humanizeAppError, isTerminalCommentError } from '@/utils/errorMessage'

defineOptions({ name: 'DynamicArticleDrawer' })

const props = withDefaults(
  defineProps<{
    open: boolean
    dynamicId: string | null
    fallbackTitle?: string | null
    fallbackAuthorMid?: string
    fallbackAuthorName?: string
    fallbackPubTime?: string
    fallbackCommentCount?: number
    canOpenComments?: boolean
  }>(),
  {
    fallbackTitle: null,
    fallbackAuthorMid: '',
    fallbackAuthorName: '',
    fallbackPubTime: '',
    fallbackCommentCount: 0,
    canOpenComments: true,
  },
)

const emit = defineEmits<{
  close: []
  openComments: [detail: DynamicArticleDetail | null]
  openVideoId: [videoId: string]
  openUser: [mid: string]
}>()

const services = inject(SERVICES_KEY, null)
const route = inject(routeLocationKey, null)

const status = ref<'idle' | 'loading' | 'ready' | 'error'>('idle')
const detail = ref<DynamicArticleDetail | null>(null)
const errorMessage = ref('')
const terminalError = ref(false)
const avatarBroken = ref(false)

const lightboxOpen = ref(false)
const lightboxIndex = ref(0)
const lightboxTriggerEl = ref<HTMLElement | null>(null)

let requestVersion = 0

const drawerTitle = computed(() =>
  detail.value?.title?.trim() || props.fallbackTitle?.trim() ? '专栏全文' : '动态全文',
)

const displayTitle = computed(() => detail.value?.title?.trim() || props.fallbackTitle?.trim() || '')
const displayAuthorMid = computed(() => detail.value?.authorMid?.trim() || props.fallbackAuthorMid.trim())
const displayAuthorName = computed(() => detail.value?.authorName?.trim() || props.fallbackAuthorName.trim())
const displayAuthorAvatar = computed(() => detail.value?.authorAvatarUrl?.trim() || '')
const displayPubTime = computed(() => detail.value?.pubTimeLabel?.trim() || props.fallbackPubTime.trim())
const displayCommentCount = computed(() =>
  detail.value ? detail.value.commentCount : Math.max(0, props.fallbackCommentCount || 0),
)

const authorInitial = computed(() => {
  const name = displayAuthorName.value
  return name ? name.slice(0, 1).toUpperCase() : 'U'
})

const articleImages = computed<string[]>(() => {
  const blocks = detail.value?.blocks ?? []
  const urls: string[] = []
  for (const block of blocks) {
    if (block.kind === 'image' && block.url.trim()) {
      urls.push(block.url.trim())
    }
  }
  return urls
})

const showCommentFooter = computed(() => {
  if (status.value !== 'ready') return false
  if (props.canOpenComments) return true
  return Boolean(detail.value?.commentIdStr && detail.value?.commentType)
})

function formatCompactCount(count: number): string {
  if (!count || count <= 0) return ''
  if (count >= 100_000_000) return `${(count / 100_000_000).toFixed(1).replace(/\.0$/, '')}亿`
  if (count >= 10_000) return `${(count / 10_000).toFixed(1).replace(/\.0$/, '')}万`
  return String(count)
}

const commentButtonLabel = computed(() => {
  const formatted = formatCompactCount(displayCommentCount.value)
  return formatted ? `查看评论 (${formatted})` : '查看评论'
})

function parseParagraph(text: string) {
  return parseCommentRichText(text, {
    allowLinks: true,
    allowVideoRefs: true,
  })
}

async function loadArticle(id: string) {
  const trimmed = id.trim()
  if (!trimmed) return
  const version = ++requestVersion
  status.value = 'loading'
  detail.value = null
  errorMessage.value = ''
  terminalError.value = false
  avatarBroken.value = false
  lightboxOpen.value = false

  try {
    if (!services) {
      status.value = 'error'
      errorMessage.value = '全文服务暂不可用'
      return
    }
    const result = await services.dynamic.detail(trimmed)
    if (version !== requestVersion || !props.open || props.dynamicId?.trim() !== trimmed) return
    detail.value = result
    status.value = 'ready'
  } catch (caught) {
    if (version !== requestVersion || !props.open || props.dynamicId?.trim() !== trimmed) return
    terminalError.value = isTerminalCommentError(caught)
    errorMessage.value = humanizeAppError(caught, '暂时无法加载全文内容，请重试')
    status.value = 'error'
  }
}

function handleRetry() {
  if (props.dynamicId) {
    void loadArticle(props.dynamicId)
  }
}

function handleClose() {
  requestVersion++
  lightboxOpen.value = false
  lightboxTriggerEl.value = null
  emit('close')
}

function handleOpenUser() {
  const mid = displayAuthorMid.value
  if (!mid) return
  handleClose()
  emit('openUser', mid)
}

function handleOpenVideoRef(videoId: string) {
  const trimmed = videoId.trim()
  if (!trimmed) return
  handleClose()
  emit('openVideoId', trimmed)
}

function handleSwitchToComments() {
  const snapshot = detail.value
  lightboxOpen.value = false
  lightboxTriggerEl.value = null
  emit('openComments', snapshot)
}

function openArticleLightbox(url: string, event: MouseEvent) {
  const idx = articleImages.value.indexOf(url.trim())
  if (idx < 0) return
  lightboxIndex.value = idx
  lightboxTriggerEl.value = (event.currentTarget as HTMLElement | null) ?? null
  lightboxOpen.value = true
}

function closeLightbox() {
  lightboxOpen.value = false
  lightboxTriggerEl.value = null
}

watch(
  () => [props.open, props.dynamicId] as const,
  ([isOpen, id]) => {
    if (!isOpen || !id?.trim()) {
      requestVersion++
      lightboxOpen.value = false
      lightboxTriggerEl.value = null
      status.value = 'idle'
      detail.value = null
      errorMessage.value = ''
      terminalError.value = false
      return
    }
    void loadArticle(id)
  },
  { immediate: true },
)

if (route) {
  watch(
    () => route.fullPath,
    () => {
      if (props.open) {
        handleClose()
      }
    },
  )
}

onDeactivated(() => {
  if (props.open) {
    handleClose()
  }
})

onBeforeUnmount(() => {
  requestVersion++
  lightboxOpen.value = false
  lightboxTriggerEl.value = null
})
</script>

<template>
  <UiDrawer
    v-if="open"
    class="dynamic-article-drawer"
    :title="drawerTitle"
    data-testid="dynamic-article-drawer"
    @close="handleClose"
  >
    <div class="article-drawer-body">
      <div v-if="status === 'loading'" class="article-skeleton" aria-busy="true" data-testid="article-loading">
        <UiSkeleton width="78%" height="1.35rem" label="正在加载文章标题" />
        <div class="article-skeleton-byline">
          <UiSkeleton width="1.75rem" height="1.75rem" class="skeleton-avatar" />
          <UiSkeleton width="8rem" height="0.85rem" />
        </div>
        <UiSkeleton :lines="4" label="正在加载正文内容" />
        <UiSkeleton width="100%" height="10rem" />
        <UiSkeleton :lines="3" />
      </div>

      <div
        v-else-if="status === 'error'"
        class="article-error-card"
        :role="terminalError ? 'status' : 'alert'"
        data-testid="article-error"
      >
        <FileX class="article-error-icon" aria-hidden="true" />
        <p class="article-error-text">{{ errorMessage || '暂时无法加载全文内容' }}</p>
        <UiButton v-if="!terminalError" data-testid="article-retry-btn" @click="handleRetry">
          <RotateCcw aria-hidden="true" />
          <span>重试</span>
        </UiButton>
      </div>

      <article v-else-if="detail" class="article-content" data-testid="article-content">
        <p v-if="displayTitle" class="article-headline" data-testid="article-headline">
          {{ displayTitle }}
        </p>

        <div v-if="displayAuthorName || displayPubTime" class="article-byline">
          <button
            v-if="displayAuthorName"
            type="button"
            class="article-author-btn"
            :disabled="!displayAuthorMid"
            @click="handleOpenUser"
          >
            <span class="article-avatar" aria-hidden="true">
              <img
                v-if="displayAuthorAvatar && !avatarBroken"
                :src="displayAuthorAvatar"
                alt=""
                loading="lazy"
                decoding="async"
                @error="avatarBroken = true"
              />
              <span v-else class="article-avatar-initial">{{ authorInitial }}</span>
            </span>
            <span class="article-author-name">{{ displayAuthorName }}</span>
          </button>
          <span v-if="displayPubTime" class="article-pub-time">· {{ displayPubTime }}</span>
        </div>

        <div class="article-blocks">
          <template v-for="(block, idx) in detail.blocks" :key="idx">
            <p
              v-if="block.kind === 'heading'"
              class="article-subheading"
              role="heading"
              aria-level="4"
              data-testid="article-block-heading"
            >
              {{ block.text }}
            </p>

            <p
              v-else-if="block.kind === 'paragraph'"
              class="article-paragraph"
              data-testid="article-block-paragraph"
            >
              <template v-for="(seg, segIdx) in parseParagraph(block.text)" :key="segIdx">
                <span v-if="seg.type === 'text'">{{ seg.text }}</span>
                <span v-else-if="seg.type === 'mention'" class="seg-mention">{{ seg.text }}</span>
                <button
                  v-else-if="seg.type === 'videoRef'"
                  type="button"
                  class="rich-ref-btn"
                  data-testid="article-video-ref"
                  @click="handleOpenVideoRef(seg.videoId)"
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

            <blockquote
              v-else-if="block.kind === 'quote'"
              class="article-quote"
              data-testid="article-block-quote"
            >
              {{ block.text }}
            </blockquote>

            <ol
              v-else-if="block.kind === 'list' && block.ordered"
              class="article-list is-ordered"
              data-testid="article-block-list"
            >
              <li v-for="(li, liIdx) in block.items" :key="liIdx">{{ li }}</li>
            </ol>

            <ul
              v-else-if="block.kind === 'list'"
              class="article-list"
              data-testid="article-block-list"
            >
              <li v-for="(li, liIdx) in block.items" :key="liIdx">{{ li }}</li>
            </ul>

            <figure
              v-else-if="block.kind === 'image' && block.url"
              class="article-figure"
              data-testid="article-block-image"
            >
              <button
                type="button"
                class="article-image-btn"
                :aria-label="block.caption ? `查看大图：${block.caption}` : '查看大图'"
                data-testid="article-image-btn"
                @click="openArticleLightbox(block.url, $event)"
              >
                <img
                  :src="block.url"
                  :alt="block.caption || '正文插图'"
                  loading="lazy"
                  decoding="async"
                  class="article-image"
                />
              </button>
              <figcaption v-if="block.caption" class="article-caption">{{ block.caption }}</figcaption>
            </figure>

            <pre
              v-else-if="block.kind === 'code'"
              class="article-code"
              data-scroll-surface="x"
              data-testid="article-block-code"
            ><code :data-lang="block.lang || undefined">{{ block.content }}</code></pre>

            <hr
              v-else-if="block.kind === 'divider'"
              class="article-divider"
              data-testid="article-block-divider"
            />
          </template>
        </div>
      </article>

      <div v-if="showCommentFooter" class="article-drawer-footer">
        <button
          type="button"
          class="article-comments-btn"
          data-testid="article-open-comments-btn"
          @click="handleSwitchToComments"
        >
          <MessageSquare aria-hidden="true" />
          <span>{{ commentButtonLabel }}</span>
        </button>
      </div>
    </div>
  </UiDrawer>

  <ImageGalleryLightbox
    :images="articleImages"
    :initial-index="lightboxIndex"
    :open="lightboxOpen"
    :return-focus-el="lightboxTriggerEl"
    aria-label="全文插图预览"
    image-alt="文章原图"
    test-id="article-lightbox"
    @close="closeLightbox"
  />
</template>

<style scoped>
.article-drawer-body {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  align-content: start;
  min-width: 0;
}

.article-skeleton {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 0.9rem;
  padding-top: 0.25rem;
}

.article-skeleton-byline {
  display: flex;
  align-items: center;
  gap: 0.5rem;
}

.skeleton-avatar :deep(.ui-skeleton-line) {
  border-radius: 50%;
}

.article-error-card {
  display: grid;
  justify-items: center;
  text-align: center;
  gap: 0.65rem;
  margin-top: 1rem;
  padding: 2rem 1.25rem;
  border-radius: var(--radius-md, 12px);
  background: var(--surface-2);
  border: 1px solid var(--border-subtle);
}

.article-error-icon {
  width: 1.375rem;
  height: 1.375rem;
  color: var(--ink-tertiary, var(--muted));
}

.article-error-text {
  margin: 0;
  font-size: var(--text-body, 0.875rem);
  color: var(--muted);
  line-height: 1.5;
}

.article-content {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  min-width: 0;
}

.article-headline {
  margin: 0 0 0.65rem;
  font-size: 1.0625rem;
  font-weight: 600;
  line-height: 1.45;
  color: var(--ink);
  overflow-wrap: anywhere;
}

.article-byline {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.35rem 0.45rem;
  margin-bottom: 1rem;
  padding-bottom: 0.85rem;
  border-bottom: 1px solid var(--border-subtle);
  font-size: 0.78rem;
  color: var(--muted);
}

.article-author-btn {
  display: inline-flex;
  align-items: center;
  gap: 0.45rem;
  padding: 0;
  border: 0;
  background: transparent;
  color: var(--ink-secondary);
  font: inherit;
  font-weight: 550;
  cursor: pointer;
}

.article-author-btn:hover:not(:disabled) {
  color: var(--ink);
  text-decoration: underline;
  text-underline-offset: 2px;
}

.article-author-btn:disabled {
  cursor: default;
}

.article-avatar {
  display: grid;
  place-items: center;
  width: 1.5rem;
  height: 1.5rem;
  border-radius: 50%;
  border: 1px solid var(--border-subtle);
  background: var(--surface-2);
  color: var(--muted);
  overflow: clip;
  flex-shrink: 0;
}

.article-avatar img {
  display: block;
  width: 100%;
  height: 100%;
  object-fit: cover;
}

.article-avatar-initial {
  font-size: 0.7rem;
  font-weight: 600;
}

.article-pub-time {
  font-variant-numeric: tabular-nums;
}

.article-blocks {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  min-width: 0;
}

.article-subheading {
  margin: 1.1rem 0 0.55rem;
  font-size: 0.96rem;
  font-weight: 600;
  line-height: 1.45;
  color: var(--ink);
  overflow-wrap: anywhere;
}

.article-subheading:first-child {
  margin-top: 0;
}

.article-paragraph {
  margin: 0 0 0.9rem;
  font-size: 0.9375rem;
  line-height: 1.7;
  color: var(--ink);
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}

.seg-mention {
  color: var(--ink-secondary);
  font-weight: 500;
}

.rich-ref-btn {
  display: inline;
  padding: 0;
  border: 0;
  background: transparent;
  color: var(--ink);
  font: inherit;
  font-weight: 550;
  text-decoration: underline;
  text-underline-offset: 2px;
  cursor: pointer;
}

.rich-ext-link {
  color: var(--ink-secondary);
  text-decoration: underline;
  text-underline-offset: 2px;
}

.article-quote {
  margin: 0.85rem 0;
  padding: 0.65rem 0.9rem;
  border-left: 2px solid var(--border-strong);
  border-radius: 0 var(--radius-xs, 6px) var(--radius-xs, 6px) 0;
  background: var(--surface-2);
  color: var(--ink-secondary);
  font-size: 0.875rem;
  line-height: 1.65;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}

.article-list {
  margin: 0.6rem 0 0.9rem;
  padding-left: 1.25rem;
  display: grid;
  gap: 0.45rem;
  font-size: 0.9rem;
  line-height: 1.68;
  color: var(--ink);
  overflow-wrap: anywhere;
}

.article-figure {
  margin: 0.75rem 0;
  display: grid;
  gap: 0.35rem;
  min-width: 0;
}

.article-image-btn {
  display: block;
  width: 100%;
  padding: 0;
  border: 1px solid var(--border-inner);
  border-radius: var(--radius-sm, 10px);
  background: var(--surface-2);
  overflow: clip;
  cursor: zoom-in;
}

.article-image-btn:active {
  opacity: 0.84;
}

.article-image {
  display: block;
  width: 100%;
  height: auto;
  max-height: 28rem;
  object-fit: contain;
}

.article-caption {
  font-size: 0.75rem;
  color: var(--muted);
  text-align: center;
  line-height: 1.45;
}

.article-code {
  margin: 0.75rem 0 0.9rem;
  padding: 0.75rem 0.9rem;
  border-radius: var(--radius-sm, 10px);
  border: 1px solid var(--border-subtle);
  background: var(--surface-2);
  color: var(--ink);
  font-family: ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace;
  font-size: 0.8rem;
  line-height: 1.55;
  overflow-x: auto;
  overflow-y: clip;
  max-width: 100%;
}

.article-divider {
  border: 0;
  height: 1px;
  background: var(--border-subtle);
  margin: 1.15rem 0;
}

.article-drawer-footer {
  position: sticky;
  bottom: -1.5rem;
  z-index: 2;
  margin: 1.25rem -1.5rem -1.5rem;
  padding: 0.75rem 1.5rem calc(1.25rem + env(safe-area-inset-bottom, 0px));
  background: var(--surface-1);
  border-top: 1px solid var(--border-subtle);
}

.article-comments-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 0.45rem;
  width: 100%;
  min-height: 2.5rem;
  padding: 0 1rem;
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-pill, 999px);
  background: var(--surface-2);
  color: var(--ink);
  font: inherit;
  font-size: var(--text-meta, 0.8125rem);
  font-weight: 550;
  font-variant-numeric: tabular-nums;
  cursor: pointer;
  transition:
    background var(--motion-duration) var(--motion-easing),
    border-color var(--motion-duration) var(--motion-easing),
    opacity var(--motion-duration) var(--motion-easing);
}

.article-comments-btn svg {
  width: 0.95rem;
  height: 0.95rem;
  flex-shrink: 0;
}

.article-comments-btn:hover {
  background: var(--surface-hover);
  border-color: var(--border-strong);
}

.article-comments-btn:active {
  opacity: 0.78;
}

.article-comments-btn:focus-visible {
  outline: 2px solid var(--focus);
  outline-offset: 2px;
}

@media (max-width: 600px) {
  .article-drawer-footer {
    bottom: -1.25rem;
    margin: 1rem -1.25rem -1.25rem;
    padding: 0.75rem 1.25rem calc(1rem + env(safe-area-inset-bottom, 0px));
  }
}

@media (max-width: 360px) {
  .article-paragraph {
    font-size: 0.875rem;
  }
}
</style>
