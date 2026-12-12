<script setup lang="ts">
import { computed, inject, nextTick, onBeforeUnmount, ref, watch } from 'vue'
import { routerKey } from 'vue-router'
import { ArrowDown, Repeat, RotateCcw } from '@lucide/vue'
import { UiButton, UiSkeleton } from '@/components/ui'
import { useServices } from '@/services/context'
import { usePlayerStore } from '@/stores/player'
import { useSettingsStore } from '@/stores/settings'
import {
  findActiveCueIndex,
  pickPreferredTrack,
  useSubtitlesStore,
  type SubtitleLoopRange,
} from '@/stores/subtitles'
import type { SubtitleCue, SubtitleTrack } from '@/types/subtitles'

const MANUAL_SCROLL_PAUSE_MS = 4_000
const VIRTUAL_THRESHOLD = 200
const VIRTUAL_OVERSCAN = 60
const VIRTUAL_SCROLL_STEP = 12
const ESTIMATED_ROW_PX = 46
const LOOP_PAD_MS = 200
const LOOP_MIN_SPAN_MS = 600
const LOOP_MATCH_TOLERANCE_MS = 250

const props = withDefaults(
  defineProps<{
    videoId: string
    bvid?: string
    aid?: number | null
    cid?: string | number | null
    partId?: string | null
    positionMs?: number
    durationMs?: number
    activeLoop?: SubtitleLoopRange | null
    compact?: boolean
  }>(),
  {
    bvid: '',
    aid: null,
    cid: null,
    partId: null,
    positionMs: undefined,
    durationMs: undefined,
    activeLoop: undefined,
    compact: false,
  },
)

const emit = defineEmits<{
  seek: [ms: number]
  loopLine: [range: SubtitleLoopRange | null]
  goLogin: []
}>()

const services = useServices()
const subtitlesStore = useSubtitlesStore()
const playerStore = usePlayerStore()
const settingsStore = useSettingsStore()
const router = inject(routerKey, undefined)

const listRef = ref<HTMLElement | null>(null)
const manualScrollPaused = ref(false)
const scrollAnchorIndex = ref(0)
let pauseTimer: ReturnType<typeof setTimeout> | null = null
let tracksIntent = 0
let cuesIntent = 0
let disposed = false

const effectiveCidKey = computed(() => {
  const rawCid = props.cid !== null && props.cid !== undefined ? String(props.cid).trim() : ''
  if (rawCid) return rawCid
  const rawPart = props.partId ? props.partId.trim() : ''
  if (rawPart) return rawPart
  if (playerStore.session?.videoId === props.videoId && playerStore.session.partId) {
    return playerStore.session.partId
  }
  return props.videoId
})

const effectivePositionMs = computed(() => {
  if (typeof props.positionMs === 'number' && Number.isFinite(props.positionMs)) {
    return props.positionMs
  }
  if (playerStore.session?.videoId === props.videoId) {
    return playerStore.session.positionMs
  }
  return 0
})

const effectiveDurationMs = computed(() => {
  if (typeof props.durationMs === 'number' && Number.isFinite(props.durationMs) && props.durationMs > 0) {
    return props.durationMs
  }
  if (playerStore.session?.videoId === props.videoId && playerStore.session.durationMs > 0) {
    return playerStore.session.durationMs
  }
  return 0
})

const effectiveLoopRange = computed<SubtitleLoopRange | null>(() => {
  if (props.activeLoop !== undefined) return props.activeLoop
  return subtitlesStore.activeLoopRange
})

const isTrackLoading = computed(() => subtitlesStore.status === 'loading')
const isCuesLoading = computed(() => subtitlesStore.cuesStatus === 'loading')
const isLoading = computed(() => isTrackLoading.value || isCuesLoading.value)

const showLoginCta = computed(
  () =>
    subtitlesStore.status !== 'loading' &&
    subtitlesStore.needLogin &&
    subtitlesStore.tracks.length === 0,
)

const showEmptyState = computed(
  () =>
    !isTrackLoading.value &&
    !showLoginCta.value &&
    subtitlesStore.status !== 'error' &&
    subtitlesStore.tracks.length === 0 &&
    subtitlesStore.status !== 'idle',
)

const showDisabledState = computed(
  () =>
    !isLoading.value &&
    subtitlesStore.tracks.length > 0 &&
    (!subtitlesStore.enabled || !subtitlesStore.activeTrackId),
)

const showErrorState = computed(
  () =>
    subtitlesStore.status === 'error' ||
    (subtitlesStore.tracks.length > 0 && subtitlesStore.cuesStatus === 'error'),
)

const cues = computed(() =>
  subtitlesStore.enabled && subtitlesStore.activeTrackId ? subtitlesStore.cues : [],
)

const activeCueIndex = computed(() => {
  if (!subtitlesStore.enabled || !subtitlesStore.activeTrackId) return -1
  return findActiveCueIndex(cues.value, effectivePositionMs.value)
})

const isVirtualized = computed(() => cues.value.length > VIRTUAL_THRESHOLD)

const virtualWindow = computed(() => {
  const total = cues.value.length
  if (total <= VIRTUAL_THRESHOLD) {
    return { start: 0, end: total, topPadPx: 0, bottomPadPx: 0 }
  }
  const center = manualScrollPaused.value
    ? scrollAnchorIndex.value
    : activeCueIndex.value >= 0
      ? activeCueIndex.value
      : scrollAnchorIndex.value
  const clampedCenter = Math.max(0, Math.min(total - 1, center))
  const start = Math.max(0, clampedCenter - VIRTUAL_OVERSCAN)
  const end = Math.min(total, clampedCenter + VIRTUAL_OVERSCAN + 1)
  return {
    start,
    end,
    topPadPx: start * ESTIMATED_ROW_PX,
    bottomPadPx: Math.max(0, total - end) * ESTIMATED_ROW_PX,
  }
})

const visibleCues = computed(() => {
  const { start, end } = virtualWindow.value
  return cues.value.slice(start, end).map((cue, offset) => ({
    cue,
    idx: start + offset,
  }))
})

const progressCounter = computed(() => {
  if (!cues.value.length) return ''
  if (activeCueIndex.value >= 0) {
    return `${activeCueIndex.value + 1} / ${cues.value.length}`
  }
  return `共 ${cues.value.length} 句`
})

function formatTrackLabel(track: SubtitleTrack): string {
  const doc = track.lanDoc.trim() || track.lan
  if (track.isAi && !/ai|自动/i.test(doc)) {
    return `AI ${doc}`
  }
  return doc
}

function formatCueTime(ms: number): string {
  const totalSec = Math.max(0, Math.floor(ms / 1_000))
  const hours = Math.floor(totalSec / 3_600)
  const mins = Math.floor((totalSec % 3_600) / 60)
  const secs = totalSec % 60
  if (hours > 0) {
    return `${hours}:${String(mins).padStart(2, '0')}:${String(secs).padStart(2, '0')}`
  }
  return `${String(mins).padStart(2, '0')}:${String(secs).padStart(2, '0')}`
}

function computeCueLoopRange(cue: SubtitleCue): SubtitleLoopRange {
  const startMs = Math.max(0, Math.round(cue.fromMs - LOOP_PAD_MS))
  const paddedEnd = Math.max(startMs + LOOP_MIN_SPAN_MS, Math.round(cue.toMs + LOOP_PAD_MS))
  const endMs =
    effectiveDurationMs.value > 0
      ? Math.min(effectiveDurationMs.value, paddedEnd)
      : paddedEnd
  return {
    startMs,
    endMs: Math.max(startMs + LOOP_MIN_SPAN_MS, endMs),
  }
}

function isCueLooping(cue: SubtitleCue): boolean {
  const active = effectiveLoopRange.value
  if (!active) return false
  const target = computeCueLoopRange(cue)
  return (
    Math.abs(active.startMs - target.startMs) <= LOOP_MATCH_TOLERANCE_MS &&
    Math.abs(active.endMs - target.endMs) <= LOOP_MATCH_TOLERANCE_MS
  )
}

async function loadTrackCues(track: SubtitleTrack, cidValue?: number | string) {
  if (!track.subtitleUrl || typeof services.subtitles?.load !== 'function') return
  const intent = ++cuesIntent
  subtitlesStore.beginCues()
  try {
    const result = await services.subtitles.load({
      url: track.subtitleUrl,
      cid: cidValue ?? effectiveCidKey.value,
      trackId: track.id,
    })
    if (disposed || intent !== cuesIntent) return
    subtitlesStore.setCues(track.subtitleUrl, result.cues)
  } catch {
    if (disposed || intent !== cuesIntent) return
    subtitlesStore.failCues('字幕内容加载失败，请稍后重试')
  }
}

async function loadTracks(force = false) {
  const id = props.videoId
  const cidKey = effectiveCidKey.value
  if (!id || !cidKey || typeof services.subtitles?.list !== 'function') return
  if (!force && subtitlesStore.cid === cidKey && subtitlesStore.status !== 'idle' && subtitlesStore.status !== 'error') {
    const active = subtitlesStore.activeTrack
    if (active && subtitlesStore.enabled && subtitlesStore.cuesStatus === 'idle') {
      void loadTrackCues(active, cidKey)
    }
    return
  }

  const intent = ++tracksIntent
  cuesIntent++
  subtitlesStore.beginTracks(cidKey)
  try {
    const response = await services.subtitles.list({
      videoId: id,
      bvid: props.bvid || undefined,
      aid: props.aid ?? undefined,
      cid: props.cid ?? undefined,
      partId: props.partId ?? undefined,
    })
    if (disposed || intent !== tracksIntent || cidKey !== effectiveCidKey.value) return
    const chosen = subtitlesStore.setTracks(cidKey, response.tracks, response.needLogin)
    if (chosen && subtitlesStore.cuesStatus === 'idle') {
      void loadTrackCues(chosen, response.cid || cidKey)
    }
  } catch {
    if (disposed || intent !== tracksIntent || cidKey !== effectiveCidKey.value) return
    subtitlesStore.failTracks('字幕加载失败，请稍后重试')
  }
}

function handleSelectOff() {
  subtitlesStore.setPreference(false)
  settingsStore.patch({ subtitleEnabled: false })
  if (typeof services.settings?.update === 'function') {
    void services.settings.update({ subtitleEnabled: false }).catch(() => undefined)
  }
}

function handleSelectTrack(track: SubtitleTrack) {
  const selected = subtitlesStore.selectTrack(track.id)
  if (!selected) return
  settingsStore.patch({
    subtitleEnabled: true,
    subtitlePreferredLan: selected.lan,
  })
  if (typeof services.settings?.update === 'function') {
    void services.settings
      .update({
        subtitleEnabled: true,
        subtitlePreferredLan: selected.lan,
      })
      .catch(() => undefined)
  }
  if (subtitlesStore.cuesStatus === 'idle') {
    void loadTrackCues(selected, effectiveCidKey.value)
  }
}

function handleEnableDefault() {
  const chosen = pickPreferredTrack(subtitlesStore.tracks, subtitlesStore.preferredLan)
  if (chosen) {
    handleSelectTrack(chosen)
  }
}

function retryLoad() {
  if (subtitlesStore.status === 'error') {
    void loadTracks(true)
    return
  }
  const active = subtitlesStore.activeTrack
  if (active) {
    void loadTrackCues(active, effectiveCidKey.value)
  } else {
    void loadTracks(true)
  }
}

function handleGoLogin() {
  emit('goLogin')
  if (router) {
    void router.push('/login')
  }
}

function handleSeekCue(cue: SubtitleCue) {
  emit('seek', cue.fromMs)
}

function handleToggleLoopLine(cue: SubtitleCue) {
  if (isCueLooping(cue)) {
    subtitlesStore.requestLoopRange(null)
    emit('loopLine', null)
    return
  }
  const range = computeCueLoopRange(cue)
  subtitlesStore.requestLoopRange(range)
  emit('loopLine', range)
}

function handleListScroll() {
  if (!isVirtualized.value || !manualScrollPaused.value) return
  const container = listRef.value
  if (!container) return
  const approxIndex = Math.max(
    0,
    Math.min(cues.value.length - 1, Math.floor(container.scrollTop / ESTIMATED_ROW_PX)),
  )
  if (Math.abs(approxIndex - scrollAnchorIndex.value) >= VIRTUAL_SCROLL_STEP) {
    scrollAnchorIndex.value = approxIndex
  }
}

function markManualScroll() {
  if (!manualScrollPaused.value && activeCueIndex.value >= 0) {
    scrollAnchorIndex.value = activeCueIndex.value
  }
  manualScrollPaused.value = true
  if (pauseTimer) clearTimeout(pauseTimer)
  pauseTimer = setTimeout(() => {
    manualScrollPaused.value = false
    pauseTimer = null
  }, MANUAL_SCROLL_PAUSE_MS)
}

function prefersReducedMotion(): boolean {
  if (typeof window === 'undefined' || typeof window.matchMedia !== 'function') return false
  return window.matchMedia('(prefers-reduced-motion: reduce)').matches
}

function scrollToActiveCue(smooth = true) {
  const index = activeCueIndex.value
  const container = listRef.value
  if (index < 0 || !container) return
  const row = container.querySelector<HTMLElement>(`[data-cue-index="${index}"]`)
  if (!row) return
  const targetTop = Math.max(
    0,
    row.offsetTop - container.clientHeight / 2 + row.clientHeight / 2,
  )
  const behavior: ScrollBehavior = smooth && !prefersReducedMotion() ? 'smooth' : 'auto'
  if (typeof container.scrollTo === 'function') {
    container.scrollTo({ top: targetTop, behavior })
  } else {
    container.scrollTop = targetTop
  }
}

function resumeAutoScroll() {
  if (pauseTimer) {
    clearTimeout(pauseTimer)
    pauseTimer = null
  }
  manualScrollPaused.value = false
  if (activeCueIndex.value >= 0) {
    scrollAnchorIndex.value = activeCueIndex.value
  }
  void nextTick(() => {
    scrollToActiveCue(true)
  })
}

watch(
  [() => props.videoId, effectiveCidKey] as const,
  () => {
    if (pauseTimer) {
      clearTimeout(pauseTimer)
      pauseTimer = null
    }
    manualScrollPaused.value = false
    scrollAnchorIndex.value = 0
    void loadTracks(false)
  },
  { immediate: true },
)

watch(activeCueIndex, (index) => {
  if (index < 0 || manualScrollPaused.value) return
  scrollAnchorIndex.value = index
  void nextTick(() => {
    scrollToActiveCue(true)
  })
})

onBeforeUnmount(() => {
  disposed = true
  tracksIntent++
  cuesIntent++
  if (pauseTimer) {
    clearTimeout(pauseTimer)
    pauseTimer = null
  }
})
</script>

<template>
  <section
    class="subtitle-lyrics-panel"
    :class="{ 'is-compact': compact }"
    aria-label="字幕与歌词"
  >
    <header v-if="subtitlesStore.tracks.length > 0" class="lyrics-header">
      <div class="track-tabs" role="tablist" aria-label="选择字幕轨道">
        <button
          type="button"
          role="tab"
          class="track-tab"
          :class="{ 'is-active': !subtitlesStore.enabled || !subtitlesStore.activeTrackId }"
          :aria-selected="!subtitlesStore.enabled || !subtitlesStore.activeTrackId"
          @click="handleSelectOff"
        >
          关闭
        </button>
        <button
          v-for="track in subtitlesStore.tracks"
          :key="track.id"
          type="button"
          role="tab"
          class="track-tab"
          :class="{ 'is-active': subtitlesStore.enabled && subtitlesStore.activeTrackId === track.id }"
          :aria-selected="subtitlesStore.enabled && subtitlesStore.activeTrackId === track.id"
          @click="handleSelectTrack(track)"
        >
          {{ formatTrackLabel(track) }}
        </button>
      </div>
      <span v-if="progressCounter" class="cue-counter">{{ progressCounter }}</span>
    </header>

    <div v-if="isLoading" class="lyrics-skeletons" aria-busy="true">
      <UiSkeleton v-for="i in 6" :key="i" :lines="1" label="正在加载字幕" />
    </div>

    <div v-else-if="showLoginCta" class="lyrics-state" data-testid="subtitles-login-cta">
      <p class="state-copy">登录后加载官方 / AI 字幕与歌词练唱</p>
      <UiButton class="primary" @click="handleGoLogin">去登录</UiButton>
    </div>

    <div v-else-if="showErrorState" class="lyrics-state" role="alert">
      <p class="state-copy">{{ subtitlesStore.error || '字幕加载失败，请稍后重试' }}</p>
      <UiButton @click="retryLoad">
        <RotateCcw />
        <span>重试</span>
      </UiButton>
    </div>

    <div v-else-if="showEmptyState" class="lyrics-state" data-testid="subtitles-empty">
      <p class="state-copy">当前视频暂无字幕</p>
    </div>

    <div v-else-if="showDisabledState" class="lyrics-state" data-testid="subtitles-off">
      <p class="state-copy">字幕已关闭</p>
      <UiButton class="text-button enable-btn" @click="handleEnableDefault">开启字幕</UiButton>
    </div>

    <div v-else-if="cues.length === 0" class="lyrics-state" data-testid="subtitles-empty">
      <p class="state-copy">当前视频暂无字幕</p>
    </div>

    <div v-else class="lyrics-stage">
      <div
        ref="listRef"
        class="lyrics-list"
        role="list"
        aria-label="字幕歌词列表"
        @scroll.passive="handleListScroll"
        @wheel.passive="markManualScroll"
        @touchstart.passive="markManualScroll"
        @pointerdown.passive="markManualScroll"
      >
        <div
          v-if="virtualWindow.topPadPx > 0"
          class="virtual-spacer"
          aria-hidden="true"
          :style="{ height: `${virtualWindow.topPadPx}px` }"
        />
        <div
          v-for="{ cue, idx } in visibleCues"
          :key="`${cue.index}-${cue.fromMs}`"
          role="listitem"
          class="lyric-row"
          :class="{
            'is-active': idx === activeCueIndex,
            'is-looping': isCueLooping(cue),
          }"
          :data-cue-index="idx"
        >
          <button
            type="button"
            class="lyric-line-btn"
            :aria-current="idx === activeCueIndex ? 'true' : undefined"
            @click="handleSeekCue(cue)"
          >
            <span class="cue-time">{{ formatCueTime(cue.fromMs) }}</span>
            <span class="cue-content">
              <span class="cue-text">{{ cue.text }}</span>
              <span v-if="isCueLooping(cue)" class="loop-tag">循环中</span>
            </span>
          </button>

          <button
            type="button"
            class="loop-line-btn"
            :class="{ 'is-looping': isCueLooping(cue) }"
            :aria-label="isCueLooping(cue) ? '取消循环此句' : '循环此句'"
            :aria-pressed="isCueLooping(cue)"
            title="循环此句"
            @click.stop="handleToggleLoopLine(cue)"
          >
            <Repeat />
          </button>
        </div>
        <div
          v-if="virtualWindow.bottomPadPx > 0"
          class="virtual-spacer"
          aria-hidden="true"
          :style="{ height: `${virtualWindow.bottomPadPx}px` }"
        />
      </div>

      <Transition name="fade">
        <button
          v-if="manualScrollPaused && activeCueIndex >= 0"
          type="button"
          class="return-current-btn"
          data-testid="return-current-cue"
          @click="resumeAutoScroll"
        >
          <ArrowDown />
          <span>回到当前句</span>
        </button>
      </Transition>
    </div>
  </section>
</template>

<style scoped>
.subtitle-lyrics-panel {
  display: grid;
  gap: .65rem;
  min-width: 0;
}

.lyrics-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: .75rem;
  border-bottom: 1px solid var(--line);
  padding-bottom: .45rem;
  margin-bottom: .35rem;
  min-width: 0;
}

.track-tabs {
  display: flex;
  align-items: center;
  gap: 1rem;
  min-width: 0;
  overflow-x: auto;
  scrollbar-width: none;
}

.track-tabs::-webkit-scrollbar {
  display: none;
}

.track-tab {
  position: relative;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-height: 2.5rem;
  padding: .45rem .05rem;
  border: 0;
  border-radius: 0;
  background: transparent;
  color: var(--muted);
  font-size: .82rem;
  font-weight: 450;
  white-space: nowrap;
  flex-shrink: 0;
  transition: color var(--motion-duration) var(--motion-easing);
}

.track-tab:hover {
  background: transparent;
  color: var(--ink);
}

.track-tab:active:not(:disabled) {
  background: var(--soft);
  opacity: .78;
}

.track-tab.is-active {
  color: var(--ink);
  font-weight: 550;
}

.track-tab::after {
  content: '';
  position: absolute;
  left: 0;
  right: 0;
  bottom: 0;
  height: 1.5px;
  background: var(--ink);
  transform: scaleX(0);
  transform-origin: center;
  transition: transform var(--motion-duration) var(--motion-easing);
}

.track-tab.is-active::after {
  transform: scaleX(1);
}

.cue-counter {
  flex-shrink: 0;
  font-size: .72rem;
  color: var(--muted);
  font-variant-numeric: tabular-nums;
}

.lyrics-skeletons {
  display: grid;
  gap: .95rem;
  padding: .6rem 0;
}

.lyrics-state {
  display: grid;
  justify-items: center;
  align-content: center;
  gap: .85rem;
  padding: 2.25rem 1rem;
  text-align: center;
}

.state-copy {
  font-size: .84rem;
  color: var(--muted);
  line-height: 1.6;
}

.enable-btn {
  color: var(--ink);
  font-weight: 550;
  min-height: 2.5rem;
  padding: .4rem .8rem;
}

.lyrics-stage {
  position: relative;
  min-width: 0;
}

.lyrics-list {
  display: grid;
  gap: .15rem;
  max-height: min(28rem, calc(100svh - 14rem));
  overflow-y: auto;
  overscroll-behavior: contain;
  position: relative;
  padding-bottom: 2.75rem;
  contain: layout style;
}

.virtual-spacer {
  width: 100%;
  pointer-events: none;
}

.is-compact .lyrics-list {
  max-height: min(22rem, 62dvh);
}

.lyric-row {
  display: grid;
  grid-template-columns: minmax(0, 1fr) auto;
  align-items: center;
  gap: .35rem;
  border-left: 2px solid transparent;
  border-radius: 0 var(--ui-radius, .25rem) var(--ui-radius, .25rem) 0;
  contain: layout style;
  content-visibility: auto;
  contain-intrinsic-size: auto 2.75rem;
  overflow-clip-margin: 6px;
  transition: background var(--motion-duration) var(--motion-easing), border-color var(--motion-duration) var(--motion-easing);
}

.lyric-row:hover {
  background: var(--soft);
}

.lyric-row.is-active {
  border-left-color: var(--ink);
  background: var(--soft);
}

.lyric-row.is-looping {
  border-left-color: var(--ink);
}

.lyric-line-btn {
  display: grid;
  grid-template-columns: 2.7rem minmax(0, 1fr);
  align-items: start;
  justify-content: start;
  gap: .5rem;
  width: 100%;
  min-height: 2.5rem;
  padding: .5rem .4rem .5rem .65rem;
  border: 0;
  border-radius: 0;
  background: transparent;
  color: var(--muted);
  font-size: .85rem;
  line-height: 1.55;
  text-align: left;
}

.lyric-line-btn:hover {
  background: transparent;
  color: var(--ink);
}

.lyric-line-btn:active:not(:disabled) {
  background: var(--soft);
  opacity: .78;
}

.lyric-row.is-active .lyric-line-btn {
  color: var(--ink);
  font-weight: 600;
}

.cue-time {
  align-self: start;
  padding-top: .14rem;
  font-size: .72rem;
  color: var(--muted);
  font-variant-numeric: tabular-nums;
  font-weight: 400;
}

.cue-content {
  display: inline-flex;
  flex-wrap: wrap;
  align-items: baseline;
  gap: .4rem;
  min-width: 0;
}

.cue-text {
  overflow-wrap: anywhere;
}

.loop-tag {
  font-size: .7rem;
  font-weight: 550;
  color: var(--ink);
  letter-spacing: .02em;
}

.loop-line-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-width: 2.75rem;
  width: 2.75rem;
  min-height: 2.75rem;
  padding: .5rem;
  border: 0;
  border-radius: var(--ui-radius, .25rem);
  background: transparent;
  color: var(--muted);
  opacity: 0;
  transition: opacity var(--motion-duration) var(--motion-easing), color var(--motion-duration) var(--motion-easing), background var(--motion-duration) var(--motion-easing);
}

.loop-line-btn svg {
  width: .95rem;
  height: .95rem;
}

.lyric-row:hover .loop-line-btn,
.lyric-row:focus-within .loop-line-btn,
.lyric-row.is-active .loop-line-btn,
.loop-line-btn:focus-visible {
  opacity: .75;
}

.loop-line-btn:hover {
  background: transparent;
  color: var(--ink);
  opacity: 1;
}

.loop-line-btn:active:not(:disabled) {
  background: var(--soft);
  opacity: .78;
}

.loop-line-btn.is-looping {
  color: var(--ink);
  opacity: 1;
}

@media (hover: none), (pointer: coarse) {
  .loop-line-btn {
    opacity: .7;
  }

  .lyric-row.is-active .loop-line-btn,
  .loop-line-btn.is-looping {
    opacity: 1;
  }
}

.return-current-btn {
  position: absolute;
  right: .5rem;
  bottom: .5rem;
  z-index: 2;
  display: inline-flex;
  align-items: center;
  gap: .35rem;
  min-height: 2.5rem;
  padding: .35rem .8rem;
  border: 1px solid var(--line);
  border-radius: var(--ui-radius, .25rem);
  background: var(--surface);
  color: var(--ink);
  font-size: .78rem;
  font-weight: 500;
}

.return-current-btn:hover {
  background: var(--soft);
}

.return-current-btn:active:not(:disabled) {
  background: var(--soft);
  opacity: .78;
}

.return-current-btn svg {
  width: .85rem;
  height: .85rem;
}

@media (max-width: 600px) {
  .track-tab,
  .lyric-line-btn,
  .return-current-btn {
    min-height: 2.75rem;
  }

  .lyrics-list {
    max-height: min(26rem, 62svh);
  }

  .lyric-row {
    contain-intrinsic-size: auto 3rem;
  }
}
</style>
