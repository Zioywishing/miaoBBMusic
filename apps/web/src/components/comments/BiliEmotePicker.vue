<script setup lang="ts">
import { computed, nextTick, onMounted, ref, watch } from 'vue'
import { UiSkeleton } from '@/components/ui'
import { useServices } from '@/services/context'
import { useAuthStore } from '@/stores/auth'
import {
  QUICK_EMOJIS,
  buildEmoteAuthSignature,
  useEmotesStore,
} from '@/stores/emotes'
import type { EmoteBusiness, EmoteItem } from '@/types/comments'

defineOptions({ name: 'BiliEmotePicker' })

const props = withDefaults(
  defineProps<{
    business?: EmoteBusiness
  }>(),
  {
    business: 'reply',
  },
)

const emit = defineEmits<{
  select: [token: string]
  layoutChange: []
}>()

const LOADING_QUICK_TOKENS = QUICK_EMOJIS.slice(0, 4)

const services = useServices()
const authStore = useAuthStore()
const emotesStore = useEmotesStore()

const scrollRef = ref<HTMLElement | null>(null)
const pkgBarRef = ref<HTMLElement | null>(null)
const brokenEmoteIds = ref<Set<number>>(new Set())
const brokenPkgIds = ref<Set<number>>(new Set())

const authSignature = computed(() =>
  buildEmoteAuthSignature(authStore.status, authStore.user?.userId),
)

const activePackage = computed(() => emotesStore.activePackage)

const isLoading = computed(
  () => emotesStore.status === 'loading' || emotesStore.status === 'idle',
)

const isFallback = computed(
  () => emotesStore.status === 'error' || (emotesStore.status === 'ready' && !activePackage.value),
)

const gridMode = computed<'small' | 'large' | 'text'>(() => {
  const pkg = activePackage.value
  if (!pkg) return 'small'
  if (pkg.packageType === 4 || pkg.emotes.every((item) => item.isText || !item.url)) {
    return 'text'
  }
  if (pkg.emotes.some((item) => !item.isText && Boolean(item.url) && item.size === 2)) {
    return 'large'
  }
  return 'small'
})

const showRecentSection = computed(
  () =>
    emotesStore.status === 'ready'
    && emotesStore.isFirstPackageActive
    && emotesStore.recent.length > 0,
)

function notifyLayoutChange() {
  void nextTick(() => {
    emit('layoutChange')
  })
}

async function loadPanel(forceReload = false) {
  if (typeof services.comments?.emotePanel !== 'function') {
    await emotesStore.ensureLoaded(
      async () => ({ business: props.business, packages: [] }),
      authSignature.value,
      { business: props.business, forceReload },
    )
    notifyLayoutChange()
    return
  }
  await emotesStore.ensureLoaded(
    (business) => services.comments.emotePanel(business),
    authSignature.value,
    { business: props.business, forceReload },
  )
  notifyLayoutChange()
}

function markEmoteBroken(id: number) {
  if (brokenEmoteIds.value.has(id)) return
  const next = new Set(brokenEmoteIds.value)
  next.add(id)
  brokenEmoteIds.value = next
}

function markPkgIconBroken(id: number) {
  if (brokenPkgIds.value.has(id)) return
  const next = new Set(brokenPkgIds.value)
  next.add(id)
  brokenPkgIds.value = next
}

function isImageRenderable(emote: EmoteItem): boolean {
  return !emote.isText && Boolean(emote.url) && !brokenEmoteIds.value.has(emote.id)
}

function formatLargeCaption(text: string): string {
  const stripped = text.replace(/^\[/, '').replace(/\]$/, '').trim()
  const underscoreIdx = stripped.lastIndexOf('_')
  if (underscoreIdx > 0 && underscoreIdx < stripped.length - 1) {
    return stripped.slice(underscoreIdx + 1)
  }
  return stripped || text
}

function shortPackageLabel(name: string): string {
  const trimmed = name.trim()
  if (!trimmed) return '表情'
  return trimmed.length > 4 ? trimmed.slice(0, 4) : trimmed
}

function onSelectItem(emote: EmoteItem) {
  emotesStore.recordRecent(emote)
  emit('select', emote.text)
}

function onSelectFallback(token: string) {
  emit('select', token)
}

function onSelectPackage(packageId: number) {
  emotesStore.selectPackage(packageId)
  if (scrollRef.value) {
    scrollRef.value.scrollTop = 0
  }
  notifyLayoutChange()
}

function onPkgBarWheel(event: WheelEvent) {
  const bar = pkgBarRef.value
  if (!bar || bar.scrollWidth <= bar.clientWidth) return
  if (Math.abs(event.deltaY) > Math.abs(event.deltaX) && event.deltaY !== 0) {
    event.preventDefault()
    bar.scrollLeft += event.deltaY
  }
}

watch(authSignature, (next, prev) => {
  if (prev !== undefined && next !== prev) {
    emotesStore.invalidateForAuth(next)
    brokenEmoteIds.value = new Set()
    brokenPkgIds.value = new Set()
    void loadPanel(true)
  }
})

watch(
  () => [emotesStore.status, emotesStore.selectedPackageId] as const,
  () => {
    notifyLayoutChange()
  },
)

onMounted(() => {
  void loadPanel(false)
})
</script>

<template>
  <div
    class="bili-emote-picker"
    data-testid="bili-emote-picker"
    data-no-pull-refresh="true"
    @click.stop
    @mousedown.prevent
  >
    <template v-if="isLoading">
      <div class="emote-grid-scroll" data-scroll-surface="y" data-no-pull-refresh="true">
        <div
          class="emote-skeleton-grid"
          data-testid="emote-loading-skeleton"
          aria-busy="true"
          aria-label="正在加载表情"
        >
          <UiSkeleton
            v-for="slot in 12"
            :key="slot"
            class="emote-skeleton-cell"
            width="2rem"
            height="2rem"
            radius="8px"
          />
        </div>
      </div>
      <div class="emote-loading-quick" data-scroll-surface="x" role="group" aria-label="快捷表情">
        <button
          v-for="token in LOADING_QUICK_TOKENS"
          :key="token"
          type="button"
          class="emote-quick-btn emoji-option"
          @click="onSelectFallback(token)"
        >
          {{ token }}
        </button>
      </div>
    </template>

    <template v-else-if="isFallback">
      <div class="emote-grid-scroll" data-scroll-surface="y" data-no-pull-refresh="true">
        <div
          class="emote-fallback-grid"
          data-testid="emote-fallback-grid"
          role="group"
          aria-label="快捷表情"
        >
          <button
            v-for="token in QUICK_EMOJIS"
            :key="token"
            type="button"
            class="emote-text-btn emoji-option"
            data-testid="emote-item"
            :data-emote-text="token"
            :title="token"
            :aria-label="token"
            @click="onSelectFallback(token)"
          >
            {{ token }}
          </button>
        </div>
      </div>
      <div class="emote-fallback-bar">
        <span class="emote-fallback-note">
          {{ emotesStore.errorMessage || '官方表情暂不可用' }}
        </span>
        <button
          type="button"
          class="emote-retry-btn"
          data-testid="emote-retry-btn"
          @click="loadPanel(true)"
        >
          重试
        </button>
      </div>
    </template>

    <template v-else-if="activePackage">
      <div ref="scrollRef" class="emote-grid-scroll" data-scroll-surface="y" data-no-pull-refresh="true">
        <section
          v-if="showRecentSection"
          class="emote-recent-section"
          data-testid="emote-recent-section"
          aria-label="最近使用"
        >
          <p class="emote-section-label">最近使用</p>
          <div class="emote-recent-grid">
            <button
              v-for="emote in emotesStore.recent"
              :key="`recent-${emote.id}-${emote.text}`"
              type="button"
              class="emote-recent-item"
              :class="{ 'is-text': !isImageRenderable(emote) }"
              :title="emote.text"
              :aria-label="emote.text"
              @click="onSelectItem(emote)"
            >
              <img
                v-if="isImageRenderable(emote)"
                class="emote-img is-small"
                :src="emote.url!"
                :alt="emote.text"
                referrerpolicy="no-referrer"
                loading="lazy"
                decoding="async"
                @error="markEmoteBroken(emote.id)"
              />
              <span v-else class="emote-text-fallback">{{ emote.text }}</span>
            </button>
          </div>
        </section>

        <div
          class="emote-grid"
          :class="`is-${gridMode}`"
          data-testid="emote-grid"
          role="group"
          :aria-label="activePackage.name"
        >
          <button
            v-for="emote in activePackage.emotes"
            :key="`${activePackage.id}-${emote.id}-${emote.text}`"
            type="button"
            :class="[
              gridMode === 'text' ? 'emote-text-btn' : 'emote-item',
              `is-${gridMode}`,
              'emoji-option',
            ]"
            data-testid="emote-item"
            :data-emote-text="emote.text"
            :title="emote.text"
            :aria-label="emote.text"
            @click="onSelectItem(emote)"
          >
            <template v-if="gridMode === 'text' || !isImageRenderable(emote)">
              <span class="emote-text-fallback">{{ emote.text }}</span>
            </template>
            <template v-else-if="gridMode === 'large'">
              <img
                class="emote-img is-large"
                :src="emote.url!"
                :alt="emote.text"
                referrerpolicy="no-referrer"
                loading="lazy"
                decoding="async"
                @error="markEmoteBroken(emote.id)"
              />
              <span class="emote-large-label">{{ formatLargeCaption(emote.text) }}</span>
            </template>
            <template v-else>
              <img
                class="emote-img is-small"
                :src="emote.url!"
                :alt="emote.text"
                referrerpolicy="no-referrer"
                loading="lazy"
                decoding="async"
                @error="markEmoteBroken(emote.id)"
              />
            </template>
          </button>
        </div>
      </div>

      <div class="emote-pkg-bar-wrap">
        <div
          ref="pkgBarRef"
          class="emote-pkg-bar"
          data-scroll-surface="x"
          data-testid="emote-pkg-bar"
          data-no-pull-refresh="true"
          role="tablist"
          aria-label="表情包列表"
          @wheel="onPkgBarWheel"
        >
          <button
            v-for="pkg in emotesStore.packages"
            :key="pkg.id"
            type="button"
            role="tab"
            class="emote-pkg-tab"
            :class="{ 'is-active': activePackage.id === pkg.id }"
            :aria-selected="activePackage.id === pkg.id"
            :aria-label="pkg.name"
            :title="pkg.name"
            :data-testid="`emote-pkg-tab-${pkg.id}`"
            @click="onSelectPackage(pkg.id)"
          >
            <img
              v-if="pkg.iconUrl && !brokenPkgIds.has(pkg.id)"
              class="emote-pkg-icon"
              :src="pkg.iconUrl"
              :alt="pkg.name"
              referrerpolicy="no-referrer"
              loading="lazy"
              decoding="async"
              @error="markPkgIconBroken(pkg.id)"
            />
            <span v-else class="emote-pkg-label">{{ shortPackageLabel(pkg.name) }}</span>
          </button>
        </div>
      </div>
    </template>
  </div>
</template>

<style scoped>
.bili-emote-picker {
  display: flex;
  flex-direction: column;
  width: min(20.5rem, calc(100vw - 2rem));
  max-width: 100%;
  max-height: min(19.5rem, 48dvh);
  min-width: 0;
  overflow: clip;
  color: var(--ink);
}

.emote-grid-scroll {
  flex: 1 1 auto;
  min-height: 6rem;
  max-height: min(13.5rem, 34dvh);
  overflow-y: auto;
  overflow-x: clip;
  overscroll-behavior: contain;
  padding: 0.35rem;
  scrollbar-width: thin;
}

.emote-skeleton-grid {
  display: grid;
  grid-template-columns: repeat(6, minmax(0, 1fr));
  justify-items: center;
  gap: 0.4rem;
  padding: 0.25rem 0.1rem;
}

.emote-skeleton-cell {
  flex-shrink: 0;
}

.emote-loading-quick {
  display: flex;
  align-items: center;
  gap: 0.25rem;
  padding: 0.35rem;
  border-top: 1px solid var(--border-subtle);
  overflow-x: auto;
  overflow-y: clip;
  overscroll-behavior-x: contain;
  scrollbar-width: none;
}

.emote-loading-quick::-webkit-scrollbar {
  display: none;
}

.bili-emote-picker .emote-quick-btn {
  width: auto;
  flex: 0 0 auto;
  min-height: 2.125rem;
  padding: 0.2rem 0.5rem;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  border: 0;
  border-radius: 8px;
  background: var(--surface-2);
  color: var(--ink-secondary);
  font-size: 0.74rem;
  white-space: nowrap;
  cursor: pointer;
}

.bili-emote-picker .emote-quick-btn:hover {
  background: var(--surface-hover);
  color: var(--ink);
}

.emote-recent-section {
  margin-bottom: 0.45rem;
  padding-bottom: 0.45rem;
  border-bottom: 1px solid var(--border-subtle);
}

.emote-section-label {
  margin: 0;
  padding: 0.15rem 0.25rem 0.3rem;
  font-size: 0.7rem;
  line-height: 1.3;
  color: var(--muted);
}

.emote-recent-grid {
  display: flex;
  flex-wrap: wrap;
  gap: 0.2rem;
}

.bili-emote-picker .emote-recent-item {
  width: 2.5rem;
  height: 2.5rem;
  min-height: 2.5rem;
  padding: 0.2rem;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  border: 0;
  border-radius: 8px;
  background: transparent;
  color: var(--ink);
  cursor: pointer;
}

.bili-emote-picker .emote-recent-item.is-text {
  width: auto;
  height: auto;
  min-height: 2.125rem;
  padding: 0.2rem 0.5rem;
  background: var(--surface-2);
}

.bili-emote-picker .emote-recent-item:hover {
  background: var(--surface-hover);
}

.emote-grid {
  min-width: 0;
}

.emote-grid.is-small {
  display: grid;
  grid-template-columns: repeat(7, minmax(0, 1fr));
  gap: 0.15rem;
}

.emote-grid.is-large {
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  gap: 0.25rem;
}

.emote-grid.is-text,
.emote-fallback-grid {
  display: flex;
  flex-wrap: wrap;
  gap: 0.3rem;
}

.bili-emote-picker .emote-item {
  width: 100%;
  min-width: 0;
  padding: 0.25rem;
  display: inline-flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 0.2rem;
  border: 0;
  border-radius: 8px;
  background: transparent;
  color: var(--ink);
  text-align: center;
  cursor: pointer;
  transition:
    background var(--motion-duration) var(--motion-easing),
    opacity var(--motion-duration) var(--motion-easing);
}

.bili-emote-picker .emote-item.is-small {
  min-height: 2.75rem;
}

.bili-emote-picker .emote-item.is-large {
  min-height: 4.1rem;
  padding: 0.35rem 0.2rem;
}

.bili-emote-picker .emote-item:hover {
  background: var(--surface-hover);
}

.bili-emote-picker .emote-item:active {
  opacity: 0.76;
}

.bili-emote-picker .emote-text-btn {
  width: auto;
  max-width: 100%;
  min-height: 2.25rem;
  padding: 0.25rem 0.55rem;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  border: 0;
  border-radius: 8px;
  background: var(--surface-2);
  color: var(--ink);
  font-size: 0.78rem;
  line-height: 1.3;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
  cursor: pointer;
  transition:
    background var(--motion-duration) var(--motion-easing),
    opacity var(--motion-duration) var(--motion-easing);
}

.bili-emote-picker .emote-text-btn:hover {
  background: var(--surface-hover);
}

.bili-emote-picker .emote-text-btn:active {
  opacity: 0.76;
}

.emote-img {
  display: block;
  object-fit: contain;
  flex-shrink: 0;
  pointer-events: none;
}

.emote-img.is-small {
  width: 2rem;
  height: 2rem;
}

.emote-img.is-large {
  width: 2.75rem;
  height: 2.75rem;
}

.emote-large-label {
  display: block;
  max-width: 100%;
  font-size: 0.68rem;
  line-height: 1.25;
  color: var(--muted);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.emote-text-fallback {
  display: block;
  max-width: 100%;
  font-size: 0.72rem;
  line-height: 1.3;
  color: var(--ink-secondary);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.emote-grid.is-text .emote-text-fallback {
  font-size: 0.78rem;
  color: var(--ink);
}

.emote-pkg-bar-wrap {
  position: relative;
  min-width: 0;
  border-top: 1px solid var(--border-subtle);
  overflow: clip;
}

.emote-pkg-bar {
  display: flex;
  align-items: center;
  gap: 0.25rem;
  padding: 0.35rem 1.25rem 0.35rem 0.35rem;
  overflow-x: auto;
  overflow-y: clip;
  overscroll-behavior-x: contain;
  scrollbar-width: none;
  -webkit-mask-image: linear-gradient(to right, #000 0%, #000 calc(100% - 1.25rem), transparent 100%);
  mask-image: linear-gradient(to right, #000 0%, #000 calc(100% - 1.25rem), transparent 100%);
}

.emote-pkg-bar::-webkit-scrollbar {
  display: none;
}

.bili-emote-picker .emote-pkg-tab {
  width: auto;
  flex: 0 0 auto;
  min-width: 2.375rem;
  min-height: 2.25rem;
  padding: 0 0.45rem;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  border: 0;
  border-radius: 8px;
  background: transparent;
  color: var(--muted);
  font-size: 0.75rem;
  font-weight: 500;
  white-space: nowrap;
  cursor: pointer;
  transition:
    background var(--motion-duration) var(--motion-easing),
    color var(--motion-duration) var(--motion-easing);
}

.bili-emote-picker .emote-pkg-tab:hover:not(.is-active) {
  background: var(--surface-hover);
  color: var(--ink);
}

.bili-emote-picker .emote-pkg-tab.is-active {
  background: var(--chip-active-bg, var(--surface-2));
  box-shadow: var(--chip-active-shadow, inset 0 0 0 1px var(--border-subtle));
  color: var(--ink);
  font-weight: 600;
}

.emote-pkg-icon {
  display: block;
  width: 1.375rem;
  height: 1.375rem;
  object-fit: contain;
  pointer-events: none;
}

.emote-pkg-label {
  line-height: 1.2;
}

.emote-fallback-bar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 0.5rem;
  padding: 0.35rem 0.5rem;
  border-top: 1px solid var(--border-subtle);
  min-width: 0;
}

.emote-fallback-note {
  font-size: 0.72rem;
  color: var(--muted);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  min-width: 0;
}

.bili-emote-picker .emote-retry-btn {
  width: auto;
  flex: 0 0 auto;
  min-height: 2rem;
  padding: 0 0.55rem;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  border: 0;
  border-radius: 8px;
  background: transparent;
  color: var(--ink);
  font-size: 0.75rem;
  font-weight: 500;
  white-space: nowrap;
  cursor: pointer;
}

.bili-emote-picker .emote-retry-btn:hover {
  background: var(--surface-hover);
}

.bili-emote-picker .emote-item:focus-visible,
.bili-emote-picker .emote-text-btn:focus-visible,
.bili-emote-picker .emote-pkg-tab:focus-visible,
.bili-emote-picker .emote-retry-btn:focus-visible,
.bili-emote-picker .emote-quick-btn:focus-visible,
.bili-emote-picker .emote-recent-item:focus-visible {
  outline: 2px solid var(--focus);
  outline-offset: -2px;
}

@media (max-width: 600px), (pointer: coarse) {
  .bili-emote-picker .emote-text-btn {
    min-height: 2.5rem;
  }

  .bili-emote-picker .emote-pkg-tab {
    min-height: 2.5rem;
  }

  .bili-emote-picker .emote-retry-btn {
    min-height: 2.25rem;
  }
}

@media (max-width: 420px) {
  .emote-grid.is-small {
    grid-template-columns: repeat(6, minmax(0, 1fr));
  }
}
</style>
