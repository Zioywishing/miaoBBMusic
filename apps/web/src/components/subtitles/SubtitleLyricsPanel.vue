<script setup lang="ts">
import { computed, getCurrentInstance, inject, nextTick, onBeforeUnmount, ref, watch } from 'vue'
import type { Pinia } from 'pinia'
import { routerKey } from 'vue-router'
import { ArrowDown, Repeat, RotateCcw, Search, X } from '@lucide/vue'
import { UiButton, UiSelect, UiSkeleton, type UiOption } from '@/components/ui'
import { openTextFile, saveTextFile } from '@/hybrid/FileTransfer'
import { SERVICES_KEY } from '@/services/context'
import { usePlayerStore } from '@/stores/player'
import { useSettingsStore } from '@/stores/settings'
import {
  findActiveCueIndex,
  findPairedCueText,
  LOCAL_LYRICS_SECONDARY_TRACK_ID,
  pickPreferredTrack,
  SUBTITLE_OFFSET_MAX_MS,
  SUBTITLE_OFFSET_MIN_MS,
  SUBTITLE_OFFSET_STEP_MS,
  useSubtitlesStore,
  type SubtitleLoadStatus,
  type SubtitleLoopRange,
} from '@/stores/subtitles'
import { AppError } from '@/types/app'
import { humanizeAppError } from '@/utils/errorMessage'
import { findClosestScrollSurface, scrollElementIntoClosestSurface } from '@/utils/scrollSurface'
import type { SubtitleCue, SubtitleTrack } from '@/types/subtitles'
import {
  formatCuesToLrc,
  MAX_SUBTITLE_FILE_BYTES,
  parseSubtitleFile,
  SubtitleParseError,
} from '@/utils/subtitleFormat'

const MANUAL_SCROLL_PAUSE_MS = 4_000
const VIRTUAL_THRESHOLD = 200
const VIRTUAL_OVERSCAN = 60
const VIRTUAL_SCROLL_STEP = 12
const ESTIMATED_ROW_PX = 46
const LYRICS_SEARCH_MIN_CUES = 15
const LOOP_PAD_MS = 200
const LOOP_MIN_SPAN_MS = 600
const LOOP_MATCH_TOLERANCE_MS = 250

const props = withDefaults(
  defineProps<{
    videoId?: string
    bvid?: string
    aid?: number | null
    cid?: string | number | null
    partId?: string | null
    positionMs?: number
    durationMs?: number
    activeLoop?: SubtitleLoopRange | null
    loopA?: number | null
    loopB?: number | null
    compact?: boolean
    controlled?: boolean
    showSubtitles?: boolean
    subtitleTracks?: SubtitleTrack[]
    subtitleCues?: SubtitleCue[]
    subtitleActiveTrackId?: string | null
    subtitleStatus?: SubtitleLoadStatus
    subtitleCuesStatus?: SubtitleLoadStatus
    subtitleNeedLogin?: boolean
    subtitleEnabled?: boolean
    subtitleError?: string
    activeCueIndexProp?: number
    subtitleSecondaryTrackId?: string | null
    subtitleSecondaryCues?: SubtitleCue[]
    subtitleSecondaryCuesStatus?: SubtitleLoadStatus
    subtitleOffsetMs?: number
    hasLocalLyrics?: boolean
    videoTitle?: string
    authorName?: string
    localLyricsError?: string
  }>(),
  {
    videoId: '',
    bvid: '',
    aid: null,
    cid: null,
    partId: null,
    positionMs: undefined,
    durationMs: undefined,
    activeLoop: undefined,
    loopA: undefined,
    loopB: undefined,
    compact: false,
    controlled: false,
    showSubtitles: undefined,
    subtitleTracks: () => [],
    subtitleCues: () => [],
    subtitleActiveTrackId: null,
    subtitleStatus: 'idle',
    subtitleCuesStatus: 'idle',
    subtitleNeedLogin: false,
    subtitleEnabled: false,
    subtitleError: '',
    activeCueIndexProp: undefined,
    subtitleSecondaryTrackId: null,
    subtitleSecondaryCues: () => [],
    subtitleSecondaryCuesStatus: 'idle',
    subtitleOffsetMs: 0,
    hasLocalLyrics: undefined,
    videoTitle: '',
    authorName: '',
    localLyricsError: '',
  },
)

const emit = defineEmits<{
  seek: [ms: number]
  loopLine: [range: SubtitleLoopRange | null]
  toggleCueLoop: [cue: SubtitleCue]
  selectTrack: [trackId: string | null]
  selectSecondaryTrack: [trackId: string | null]
  stepOffset: [deltaMs: number]
  resetOffset: []
  importLocalLyrics: []
  exportLrc: []
  removeLocalLyrics: []
  retry: []
  goLogin: []
}>()

const services = inject(SERVICES_KEY, null)
const activePinia =
  (getCurrentInstance()?.appContext.config.globalProperties.$pinia as Pinia | undefined) ?? null
const subtitlesStore = activePinia ? useSubtitlesStore(activePinia) : null
const playerStore = activePinia ? usePlayerStore(activePinia) : null
const settingsStore = activePinia ? useSettingsStore(activePinia) : null
const router = inject(routerKey, undefined)

const listRef = ref<HTMLElement | null>(null)
const manualScrollPaused = ref(false)
const scrollAnchorIndex = ref(0)
const searchQuery = ref('')
const localFileBusy = ref(false)
const standaloneLocalError = ref('')
let pauseTimer: ReturnType<typeof setTimeout> | null = null
let tracksIntent = 0
let cuesIntent = 0
let secondaryCuesIntent = 0
let disposed = false

const effectiveTracks = computed<SubtitleTrack[]>(() =>
  props.controlled ? props.subtitleTracks : (subtitlesStore?.tracks ?? []),
)
const primaryTrackTabs = computed<SubtitleTrack[]>(() =>
  effectiveTracks.value.filter((track) => track.id !== LOCAL_LYRICS_SECONDARY_TRACK_ID),
)
const effectiveEnabled = computed<boolean>(() =>
  props.controlled ? props.subtitleEnabled : Boolean(subtitlesStore?.enabled),
)
const effectiveActiveTrackId = computed<string | null>(() =>
  props.controlled ? props.subtitleActiveTrackId : (subtitlesStore?.activeTrackId ?? null),
)
const effectiveTrackStatus = computed<SubtitleLoadStatus>(() =>
  props.controlled ? props.subtitleStatus : (subtitlesStore?.status ?? 'idle'),
)
const effectiveCuesStatus = computed<SubtitleLoadStatus>(() =>
  props.controlled ? props.subtitleCuesStatus : (subtitlesStore?.cuesStatus ?? 'idle'),
)
const effectiveNeedLogin = computed<boolean>(() =>
  props.controlled ? props.subtitleNeedLogin : Boolean(subtitlesStore?.needLogin),
)
const effectiveError = computed<string>(() =>
  props.controlled ? props.subtitleError : (subtitlesStore?.error ?? ''),
)
const effectiveSecondaryTrackId = computed<string | null>(() =>
  props.controlled ? props.subtitleSecondaryTrackId : (subtitlesStore?.secondaryTrackId ?? null),
)
const effectiveSecondaryCues = computed<SubtitleCue[]>(() =>
  effectiveEnabled.value && effectiveActiveTrackId.value && effectiveSecondaryTrackId.value
    ? (props.controlled ? props.subtitleSecondaryCues : (subtitlesStore?.secondaryCues ?? []))
    : [],
)
const effectiveSecondaryCuesStatus = computed<SubtitleLoadStatus>(() =>
  props.controlled ? props.subtitleSecondaryCuesStatus : (subtitlesStore?.secondaryCuesStatus ?? 'idle'),
)
const effectiveOffsetMs = computed<number>(() =>
  props.controlled ? props.subtitleOffsetMs : (subtitlesStore?.offsetMs ?? 0),
)
const effectiveHasLocalLyrics = computed<boolean>(() =>
  props.hasLocalLyrics !== undefined ? props.hasLocalLyrics : Boolean(subtitlesStore?.hasLocalLyrics),
)
const effectiveLocalError = computed<string>(() =>
  props.controlled ? props.localLyricsError : standaloneLocalError.value,
)

const effectiveCidKey = computed(() => {
  const rawCid = props.cid !== null && props.cid !== undefined ? String(props.cid).trim() : ''
  if (rawCid) return rawCid
  const rawPart = props.partId ? props.partId.trim() : ''
  if (rawPart) return rawPart
  if (playerStore?.session?.videoId === props.videoId && playerStore.session.partId) {
    return playerStore.session.partId
  }
  return props.videoId
})

const effectivePositionMs = computed(() => {
  if (typeof props.positionMs === 'number' && Number.isFinite(props.positionMs)) {
    return props.positionMs
  }
  if (playerStore?.session?.videoId === props.videoId) {
    return playerStore.session.positionMs
  }
  return 0
})

const effectiveDurationMs = computed(() => {
  if (typeof props.durationMs === 'number' && Number.isFinite(props.durationMs) && props.durationMs > 0) {
    return props.durationMs
  }
  if (playerStore?.session?.videoId === props.videoId && playerStore.session.durationMs > 0) {
    return playerStore.session.durationMs
  }
  return 0
})

const effectiveLoopRange = computed<SubtitleLoopRange | null>(() => {
  if (props.activeLoop !== undefined) return props.activeLoop
  if (props.loopA !== undefined || props.loopB !== undefined) {
    if (
      props.loopA !== null &&
      props.loopA !== undefined &&
      props.loopB !== null &&
      props.loopB !== undefined &&
      props.loopB > props.loopA
    ) {
      return { startMs: props.loopA, endMs: props.loopB }
    }
    return null
  }
  return subtitlesStore?.activeLoopRange ?? null
})

const isTrackLoading = computed(() => effectiveTrackStatus.value === 'loading')
const isCuesLoading = computed(() => effectiveCuesStatus.value === 'loading')
const isLoading = computed(() => isTrackLoading.value || isCuesLoading.value)

const showLoginCta = computed(
  () =>
    effectiveTrackStatus.value !== 'loading' &&
    effectiveNeedLogin.value &&
    effectiveTracks.value.length === 0,
)

const showEmptyState = computed(
  () =>
    !isTrackLoading.value &&
    !showLoginCta.value &&
    effectiveTrackStatus.value !== 'error' &&
    effectiveTracks.value.length === 0 &&
    (props.controlled || effectiveTrackStatus.value !== 'idle'),
)

const showDisabledState = computed(
  () =>
    !isLoading.value &&
    effectiveTracks.value.length > 0 &&
    (!effectiveEnabled.value || !effectiveActiveTrackId.value),
)

const showErrorState = computed(
  () =>
    effectiveTrackStatus.value === 'error' ||
    (effectiveTracks.value.length > 0 && effectiveCuesStatus.value === 'error'),
)

const cues = computed(() =>
  effectiveEnabled.value && effectiveActiveTrackId.value
    ? (props.controlled ? props.subtitleCues : (subtitlesStore?.cues ?? []))
    : [],
)

const activeCueIndex = computed(() => {
  if (!effectiveEnabled.value || !effectiveActiveTrackId.value) return -1
  if (props.controlled && typeof props.activeCueIndexProp === 'number') {
    return props.activeCueIndexProp
  }
  return findActiveCueIndex(cues.value, effectivePositionMs.value - effectiveOffsetMs.value)
})

const showSubtitlesFlag = computed(() =>
  props.showSubtitles !== undefined ? props.showSubtitles : (settingsStore?.showSubtitles ?? true),
)

const secondaryTrackOptions = computed<UiOption[]>(() => {
  const primaryId = effectiveActiveTrackId.value
  const others = effectiveTracks.value.filter((track) => track.id !== primaryId)
  if (!others.length) return []
  return [
    { value: '', label: '关闭' },
    ...others.map((track) => ({
      value: track.id,
      label: formatTrackLabel(track),
    })),
  ]
})

const showSecondaryPicker = computed(
  () =>
    showSubtitlesFlag.value &&
    effectiveEnabled.value &&
    Boolean(effectiveActiveTrackId.value) &&
    effectiveTracks.value.length >= 2 &&
    secondaryTrackOptions.value.length > 1,
)

const showOffsetControls = computed(
  () =>
    showSubtitlesFlag.value &&
    effectiveEnabled.value &&
    Boolean(effectiveActiveTrackId.value) &&
    cues.value.length > 0,
)

const showToolsBar = computed(() => showSecondaryPicker.value || showOffsetControls.value)

const formattedOffset = computed(() => {
  const ms = effectiveOffsetMs.value
  if (ms === 0) return '0.0s'
  const sec = (ms / 1000).toFixed(1)
  return ms > 0 ? `+${sec}s` : `${sec}s`
})

const showLyricsSearch = computed(
  () => showSubtitlesFlag.value && cues.value.length >= LYRICS_SEARCH_MIN_CUES,
)
const normalizedSearchQuery = computed(() => searchQuery.value.trim().toLowerCase())
const isSearchFiltering = computed(
  () => showLyricsSearch.value && normalizedSearchQuery.value.length > 0,
)

const displayedCues = computed<Array<{ cue: SubtitleCue; idx: number; secondaryText: string }>>(() => {
  const list = cues.value
  const secList = effectiveSecondaryCues.value
  const hasSecondary = Boolean(effectiveSecondaryTrackId.value && secList.length > 0)
  const filtering = isSearchFiltering.value
  const needle = normalizedSearchQuery.value
  const result: Array<{ cue: SubtitleCue; idx: number; secondaryText: string }> = []
  for (let idx = 0; idx < list.length; idx++) {
    const cue = list[idx]!
    const secondaryText = hasSecondary ? findPairedCueText(secList, cue) : ''
    if (
      !filtering ||
      cue.text.toLowerCase().includes(needle) ||
      (secondaryText && secondaryText.toLowerCase().includes(needle))
    ) {
      result.push({ cue, idx, secondaryText })
    }
  }
  return result
})

const isVirtualized = computed(() => displayedCues.value.length > VIRTUAL_THRESHOLD)

const virtualWindow = computed(() => {
  const total = displayedCues.value.length
  if (total <= VIRTUAL_THRESHOLD) {
    return { start: 0, end: total, topPadPx: 0, bottomPadPx: 0 }
  }
  const center = manualScrollPaused.value
    ? scrollAnchorIndex.value
    : !isSearchFiltering.value && activeCueIndex.value >= 0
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
  return displayedCues.value.slice(start, end)
})

function splitHighlightSegments(text: string): Array<{ text: string; hit: boolean }> {
  const q = searchQuery.value.trim()
  if (!isSearchFiltering.value || !q) return [{ text, hit: false }]
  const lowerText = text.toLowerCase()
  const lowerQ = q.toLowerCase()
  const segments: Array<{ text: string; hit: boolean }> = []
  let cursor = 0
  while (cursor < text.length) {
    const hitIdx = lowerText.indexOf(lowerQ, cursor)
    if (hitIdx === -1) {
      segments.push({ text: text.slice(cursor), hit: false })
      break
    }
    if (hitIdx > cursor) {
      segments.push({ text: text.slice(cursor, hitIdx), hit: false })
    }
    segments.push({ text: text.slice(hitIdx, hitIdx + q.length), hit: true })
    cursor = hitIdx + q.length
  }
  return segments
}

function clearSearch() {
  searchQuery.value = ''
}

function handleSearchKeydown(event: KeyboardEvent) {
  if (event.key === 'Escape') {
    if (searchQuery.value.length > 0) {
      event.preventDefault()
      event.stopPropagation()
      searchQuery.value = ''
    standaloneLocalError.value = ''
    }
    return
  }
  event.stopPropagation()
  if (event.key === 'Enter') {
    event.preventDefault()
    const first = displayedCues.value[0]
    if (first) {
      handleSeekCue(first.cue)
    }
  }
}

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
  const offset = effectiveOffsetMs.value
  const startMs = Math.max(0, Math.round(cue.fromMs + offset - LOOP_PAD_MS))
  const paddedEnd = Math.max(startMs + LOOP_MIN_SPAN_MS, Math.round(cue.toMs + offset + LOOP_PAD_MS))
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
  if (props.controlled || !subtitlesStore || !track.subtitleUrl || typeof services?.subtitles?.load !== 'function') return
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

async function loadSecondaryTrackCues(track: SubtitleTrack, cidValue?: number | string) {
  if (props.controlled || !subtitlesStore || !track.subtitleUrl || typeof services?.subtitles?.load !== 'function') return
  const intent = ++secondaryCuesIntent
  try {
    const result = await services.subtitles.load({
      url: track.subtitleUrl,
      cid: cidValue ?? effectiveCidKey.value,
      trackId: track.id,
    })
    if (disposed || intent !== secondaryCuesIntent) return
    subtitlesStore.completeSecondaryCues(track.subtitleUrl, result.cues)
  } catch {
    if (disposed || intent !== secondaryCuesIntent) return
    subtitlesStore.failSecondaryCues()
  }
}

async function loadTracks(force = false) {
  if (props.controlled || !subtitlesStore) return
  const id = props.videoId
  const cidKey = effectiveCidKey.value
  if (!id || !cidKey || typeof services?.subtitles?.list !== 'function') return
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
  const localPromise =
    showSubtitlesFlag.value && typeof services.subtitles?.getLocal === 'function'
      ? services.subtitles
          .getLocal({ videoId: id, partId: props.partId || undefined })
          .catch(() => null)
      : Promise.resolve(null)
  try {
    const [response, localEntry] = await Promise.all([
      services.subtitles.list({
        videoId: id,
        bvid: props.bvid || undefined,
        aid: props.aid ?? undefined,
        cid: props.cid ?? undefined,
        partId: props.partId ?? undefined,
      }),
      localPromise,
    ])
    if (disposed || intent !== tracksIntent || cidKey !== effectiveCidKey.value) return
    if (localEntry) {
      subtitlesStore.setLocalLyrics(localEntry)
    }
    const chosen = subtitlesStore.setTracks(cidKey, response.tracks, response.needLogin)
    if (settingsStore?.showVideoChapters && Array.isArray(response.chapters)) {
      subtitlesStore.setChapters(String(response.cid || cidKey), response.chapters)
    }
    if (chosen && subtitlesStore.cuesStatus === 'idle') {
      void loadTrackCues(chosen, response.cid || cidKey)
    }
  } catch {
    if (disposed || intent !== tracksIntent || cidKey !== effectiveCidKey.value) return
    const localEntry = await localPromise
    if (disposed || intent !== tracksIntent || cidKey !== effectiveCidKey.value) return
    if (localEntry) {
      subtitlesStore.setLocalLyrics(localEntry, { activate: true })
      return
    }
    subtitlesStore.failTracks('字幕加载失败，请稍后重试')
  }
}

function handleSelectOff() {
  searchQuery.value = ''
  emit('selectTrack', null)
  if (props.controlled || !subtitlesStore) return
  subtitlesStore.setPreference(false)
  settingsStore?.patch({ subtitleEnabled: false })
  if (typeof services?.settings?.update === 'function') {
    void services.settings.update({ subtitleEnabled: false }).catch(() => undefined)
  }
}

function handleSelectTrack(track: SubtitleTrack) {
  searchQuery.value = ''
  emit('selectTrack', track.id)
  if (props.controlled || !subtitlesStore) return
  const selected = subtitlesStore.selectTrack(track.id)
  if (!selected) return
  settingsStore?.patch({
    subtitleEnabled: true,
    subtitlePreferredLan: selected.lan,
  })
  if (typeof services?.settings?.update === 'function') {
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
  const chosen = pickPreferredTrack(effectiveTracks.value, subtitlesStore?.preferredLan ?? 'zh-CN')
  if (chosen) {
    handleSelectTrack(chosen)
  }
}

function retryLoad() {
  emit('retry')
  if (props.controlled || !subtitlesStore) return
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
  if (!props.controlled && router) {
    void router.push('/login')
  }
}

function handleSelectSecondary(value: string | number) {
  const raw = String(value ?? '').trim()
  const nextId = raw ? raw : null
  emit('selectSecondaryTrack', nextId)
  if (props.controlled || !subtitlesStore) return
  secondaryCuesIntent++
  const trackToLoad = subtitlesStore.selectSecondaryTrack(nextId)
  if (trackToLoad) {
    void loadSecondaryTrackCues(trackToLoad, effectiveCidKey.value)
  }
}

function handleStepOffset(deltaMs: number) {
  emit('stepOffset', deltaMs)
  if (props.controlled || !subtitlesStore) return
  subtitlesStore.stepOffsetMs(deltaMs)
}

function handleResetOffset() {
  emit('resetOffset')
  if (props.controlled || !subtitlesStore) return
  subtitlesStore.resetOffset()
}

function sanitizeFilename(raw: string): string {
  const cleaned = raw.replace(/[\\/:*?"<>|\r\n]+/g, ' ').trim()
  return (cleaned || props.videoId || 'lyrics').slice(0, 64)
}

async function handleImportLocalLyrics() {
  if (!showSubtitlesFlag.value) return
  if (props.controlled) {
    emit('importLocalLyrics')
    return
  }
  if (localFileBusy.value || !services || !subtitlesStore || !props.videoId) return
  standaloneLocalError.value = ''
  localFileBusy.value = true
  try {
    const picked = await openTextFile(services, {
      accept: '.lrc,.srt,text/plain',
      filters: [{ name: '字幕文件', extensions: ['lrc', 'srt'] }],
      maxBytes: MAX_SUBTITLE_FILE_BYTES,
      tooLargeCode: 'SUBTITLE_TOO_LARGE',
      tooLargeMessage: '字幕文件不能超过 1 MB',
    })
    if (picked.canceled || !picked.content) return
    const parsed = parseSubtitleFile(
      picked.content,
      picked.filename,
      effectiveDurationMs.value > 0 ? effectiveDurationMs.value : undefined,
    )
    const fallbackLabel = (picked.filename ?? '外挂字幕').replace(/\.(lrc|srt|txt)$/i, '').trim()
    const label = parsed.title?.trim() || fallbackLabel || '外挂字幕'
    const saved = await services.subtitles.saveLocal({
      videoId: props.videoId,
      partId: props.partId || undefined,
      label,
      format: parsed.format,
      cues: parsed.cues,
      secondaryCues: parsed.secondaryCues,
    })
    subtitlesStore.setLocalLyrics(saved, { activate: true })
    emit('importLocalLyrics')
  } catch (caught) {
    standaloneLocalError.value =
      caught instanceof SubtitleParseError
        ? caught.message
        : humanizeAppError(caught, '无法解析字幕文件，请检查 UTF-8 .srt / .lrc 格式')
  } finally {
    localFileBusy.value = false
  }
}

async function handleExportLrc() {
  if (!showSubtitlesFlag.value || !cues.value.length) return
  if (props.controlled) {
    emit('exportLrc')
    return
  }
  if (localFileBusy.value || !services) return
  standaloneLocalError.value = ''
  localFileBusy.value = true
  try {
    const content = formatCuesToLrc(cues.value, {
      title: props.videoTitle || playerStore?.session?.title || props.videoId,
      creator: props.authorName || playerStore?.session?.authorName || '',
      secondaryCues: effectiveSecondaryCues.value,
      offsetMs: effectiveOffsetMs.value,
    })
    const suggestedName = `${sanitizeFilename(props.videoTitle || playerStore?.session?.title || props.videoId)}.lrc`
    await saveTextFile(services, {
      suggestedName,
      content,
      mimeType: 'text/plain;charset=utf-8',
      filters: [{ name: 'SRT / VTT / ASS / LRC 字幕', extensions: ['lrc'] }],
    })
    emit('exportLrc')
  } catch {
    standaloneLocalError.value = '导出字幕失败，请重试'
  } finally {
    localFileBusy.value = false
  }
}

async function handleRemoveLocalLyrics() {
  if (!showSubtitlesFlag.value || !effectiveHasLocalLyrics.value) return
  if (props.controlled) {
    emit('removeLocalLyrics')
    return
  }
  if (localFileBusy.value || !services || !subtitlesStore || !props.videoId) return
  standaloneLocalError.value = ''
  localFileBusy.value = true
  try {
    await services.subtitles.removeLocal({
      videoId: props.videoId,
      partId: props.partId || undefined,
    })
    const fallbackTrack = subtitlesStore.clearLocalLyrics()
    if (fallbackTrack && subtitlesStore.cuesStatus === 'idle') {
      void loadTrackCues(fallbackTrack, effectiveCidKey.value)
    }
    emit('removeLocalLyrics')
  } catch {
    standaloneLocalError.value = '移除本地字幕失败，请重试'
  } finally {
    localFileBusy.value = false
  }
}

function handleSeekCue(cue: SubtitleCue) {
  emit('seek', Math.max(0, Math.round(cue.fromMs + effectiveOffsetMs.value)))
}

function handleToggleLoopLine(cue: SubtitleCue) {
  emit('toggleCueLoop', cue)
  if (props.controlled) return
  if (isCueLooping(cue)) {
    subtitlesStore?.requestLoopRange(null)
    emit('loopLine', null)
    return
  }
  const range = computeCueLoopRange(cue)
  subtitlesStore?.requestLoopRange(range)
  emit('loopLine', range)
}

let boundScrollSurface: HTMLElement | null = null

function handleSurfaceScroll() {
  if (!isVirtualized.value || !manualScrollPaused.value) return
  const container = listRef.value
  if (!container) return
  const surface = boundScrollSurface ?? findClosestScrollSurface(container, 'y')
  const offsetPx =
    surface && surface !== container
      ? Math.max(0, surface.getBoundingClientRect().top - container.getBoundingClientRect().top)
      : Math.max(0, container.scrollTop)
  const approxIndex = Math.max(
    0,
    Math.min(displayedCues.value.length - 1, Math.floor(offsetPx / ESTIMATED_ROW_PX)),
  )
  if (Math.abs(approxIndex - scrollAnchorIndex.value) >= VIRTUAL_SCROLL_STEP) {
    scrollAnchorIndex.value = approxIndex
  }
}

function detachScrollSurfaceListener() {
  if (boundScrollSurface) {
    boundScrollSurface.removeEventListener('scroll', handleSurfaceScroll)
    boundScrollSurface = null
  }
}

function attachScrollSurfaceListener(container: HTMLElement | null) {
  detachScrollSurfaceListener()
  if (!container) return
  const surface = findClosestScrollSurface(container, 'y')
  if (!surface) return
  boundScrollSurface = surface
  boundScrollSurface.addEventListener('scroll', handleSurfaceScroll, { passive: true })
}

watch(
  listRef,
  (el) => {
    attachScrollSurfaceListener(el)
  },
  { flush: 'post' },
)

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
  const behavior: ScrollBehavior = smooth && !prefersReducedMotion() ? 'smooth' : 'auto'
  scrollElementIntoClosestSurface(row, {
    block: 'center',
    behavior,
  })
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
    searchQuery.value = ''
    if (!props.controlled) {
      void loadTracks(false)
    }
  },
  { immediate: true },
)

watch(effectiveActiveTrackId, () => {
  searchQuery.value = ''
})

watch(activeCueIndex, (index) => {
  if (index < 0 || manualScrollPaused.value || isSearchFiltering.value) return
  scrollAnchorIndex.value = index
  void nextTick(() => {
    scrollToActiveCue(true)
  })
})

onBeforeUnmount(() => {
  disposed = true
  tracksIntent++
  cuesIntent++
  secondaryCuesIntent++
  detachScrollSurfaceListener()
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
    aria-label="字幕"
  >
    <header v-if="effectiveTracks.length > 0" class="lyrics-header">
      <div class="track-tabs" role="tablist" aria-label="选择字幕轨道" data-scroll-surface="x">
        <button
          type="button"
          role="tab"
          class="track-tab"
          :class="{ 'is-active': !effectiveEnabled || !effectiveActiveTrackId }"
          :aria-selected="!effectiveEnabled || !effectiveActiveTrackId"
          @click="handleSelectOff"
        >
          关闭
        </button>
        <button
          v-for="track in primaryTrackTabs"
          :key="track.id"
          type="button"
          role="tab"
          class="track-tab"
          :class="{ 'is-active': effectiveEnabled && effectiveActiveTrackId === track.id }"
          :aria-selected="effectiveEnabled && effectiveActiveTrackId === track.id"
          @click="handleSelectTrack(track)"
        >
          {{ formatTrackLabel(track) }}
        </button>
      </div>
      <span v-if="progressCounter" class="cue-counter">{{ progressCounter }}</span>
    </header>

    <div
      v-if="showToolsBar"
      class="lyrics-tools-bar"
      data-testid="lyrics-tools-bar"
    >
      <label v-if="showSecondaryPicker" class="secondary-picker">
        <span class="tools-label">双语</span>
        <UiSelect
          class="secondary-select"
          aria-label="双语副字幕"
          data-testid="subtitle-secondary-select"
          :model-value="effectiveSecondaryTrackId ?? ''"
          :items="secondaryTrackOptions"
          :disabled="effectiveSecondaryCuesStatus === 'loading'"
          @update:model-value="handleSelectSecondary"
        />
      </label>

      <div v-if="showOffsetControls" class="offset-controls" role="group" aria-label="字幕时间轴偏移">
        <span class="tools-label">偏移</span>
        <button
          type="button"
          class="offset-btn"
          aria-label="字幕提前 0.5 秒"
          data-testid="subtitle-offset-down"
          :disabled="effectiveOffsetMs <= SUBTITLE_OFFSET_MIN_MS"
          @click="handleStepOffset(-SUBTITLE_OFFSET_STEP_MS)"
        >
          −
        </button>
        <button
          type="button"
          class="offset-readout-btn"
          :class="{ 'is-shifted': effectiveOffsetMs !== 0 }"
          :aria-label="`当前字幕偏移 ${formattedOffset}，点击重置为 0.0 秒`"
          data-testid="subtitle-offset-reset"
          :disabled="effectiveOffsetMs === 0"
          @click="handleResetOffset"
        >
          {{ formattedOffset }}
        </button>
        <button
          type="button"
          class="offset-btn"
          aria-label="字幕延后 0.5 秒"
          data-testid="subtitle-offset-up"
          :disabled="effectiveOffsetMs >= SUBTITLE_OFFSET_MAX_MS"
          @click="handleStepOffset(SUBTITLE_OFFSET_STEP_MS)"
        >
          +
        </button>
      </div>
    </div>

    <div
      v-if="showSubtitlesFlag && (effectiveTracks.length > 0 || effectiveHasLocalLyrics)"
      class="lyrics-file-bar"
      data-testid="lyrics-file-bar"
    >
      <div class="lyrics-file-actions">
        <button
          type="button"
          class="lyrics-file-btn"
          aria-label="导入本地字幕"
          data-testid="import-local-lyrics-btn"
          :disabled="localFileBusy"
          @click="handleImportLocalLyrics"
        >
          导入字幕
        </button>
        <button
          v-if="cues.length > 0"
          type="button"
          class="lyrics-file-btn"
          aria-label="导出字幕"
          data-testid="export-lrc-btn"
          :disabled="localFileBusy"
          @click="handleExportLrc"
        >
          导出字幕
        </button>
      </div>
      <button
        v-if="effectiveHasLocalLyrics"
        type="button"
        class="lyrics-file-btn is-danger"
        aria-label="移除本地字幕"
        data-testid="remove-local-lyrics-btn"
        :disabled="localFileBusy"
        @click="handleRemoveLocalLyrics"
      >
        移除
      </button>
    </div>

    <p
      v-if="showSubtitlesFlag && effectiveLocalError"
      class="lyrics-file-error"
      role="alert"
      data-testid="lyrics-file-error"
    >
      {{ effectiveLocalError }}
    </p>

    <div v-if="isLoading" class="lyrics-skeletons" aria-busy="true">
      <UiSkeleton v-for="i in 6" :key="i" :lines="1" label="正在加载字幕" />
    </div>

    <div v-else-if="showLoginCta" class="lyrics-state" data-testid="subtitles-login-cta">
      <p class="state-copy">登录后加载官方 / AI 字幕</p>
      <div class="state-actions">
        <UiButton class="primary" @click="handleGoLogin">去登录</UiButton>
        <button
          v-if="showSubtitlesFlag"
          type="button"
          class="empty-import-btn"
          data-testid="empty-import-lyrics-btn"
          :disabled="localFileBusy"
          @click="handleImportLocalLyrics"
        >
          导入本地字幕 (.srt / .lrc)
        </button>
      </div>
    </div>

    <div v-else-if="showErrorState" class="lyrics-state" role="alert">
      <p class="state-copy">{{ effectiveError || '字幕加载失败，请稍后重试' }}</p>
      <UiButton @click="retryLoad">
        <RotateCcw />
        <span>重试</span>
      </UiButton>
    </div>

    <div v-else-if="showEmptyState" class="lyrics-state" data-testid="subtitles-empty">
      <p class="state-copy">当前视频暂无字幕</p>
      <button
        v-if="showSubtitlesFlag"
        type="button"
        class="empty-import-btn"
        data-testid="empty-import-lyrics-btn"
        :disabled="localFileBusy"
        @click="handleImportLocalLyrics"
      >
        导入本地字幕 (.srt / .lrc)
      </button>
    </div>

    <div v-else-if="showDisabledState" class="lyrics-state" data-testid="subtitles-off">
      <p class="state-copy">字幕已关闭</p>
      <UiButton class="text-button enable-btn" @click="handleEnableDefault">开启字幕</UiButton>
    </div>

    <div v-else-if="cues.length === 0" class="lyrics-state" data-testid="subtitles-empty">
      <p class="state-copy">当前视频暂无字幕</p>
      <button
        v-if="showSubtitlesFlag"
        type="button"
        class="empty-import-btn"
        data-testid="empty-import-lyrics-btn"
        :disabled="localFileBusy"
        @click="handleImportLocalLyrics"
      >
        导入本地字幕 (.srt / .lrc)
      </button>
    </div>

    <div v-else class="lyrics-stage">
      <div
        v-if="showLyricsSearch"
        class="lyrics-search-row"
        data-testid="lyrics-search-row"
      >
        <Search class="lyrics-search-icon" aria-hidden="true" />
        <input
          v-model="searchQuery"
          type="text"
          class="lyrics-search-input"
          placeholder="搜索字幕…"
          aria-label="搜索字幕"
          data-testid="lyrics-search-input"
          @keydown="handleSearchKeydown"
        />
        <span
          v-if="isSearchFiltering"
          class="lyrics-match-count"
          data-testid="lyrics-match-count"
        >
          {{ displayedCues.length }}/{{ cues.length }}
        </span>
        <button
          v-if="searchQuery.length > 0"
          type="button"
          class="lyrics-search-clear"
          aria-label="清空字幕搜索"
          data-testid="lyrics-search-clear"
          @click="clearSearch"
        >
          <X />
        </button>
      </div>

      <div
        v-if="isSearchFiltering && displayedCues.length === 0"
        class="lyrics-no-match"
        data-testid="lyrics-no-match"
      >
        未找到包含「{{ searchQuery.trim() }}」的字幕
      </div>

      <div
        v-else
        ref="listRef"
        class="lyrics-list"
        role="list"
        aria-label="字幕列表"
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
          v-for="{ cue, idx, secondaryText } in visibleCues"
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
            class="lyric-line-btn cue-seek-btn"
            :aria-current="idx === activeCueIndex ? 'true' : undefined"
            @click="handleSeekCue(cue)"
          >
            <span class="cue-time">{{ formatCueTime(Math.max(0, cue.fromMs + effectiveOffsetMs)) }}</span>
            <span class="cue-content">
              <span class="cue-text"><span v-for="(seg, sIdx) in splitHighlightSegments(cue.text)" :key="sIdx" :class="{ 'is-match': seg.hit }">{{ seg.text }}</span></span>
              <span
                v-if="secondaryText"
                class="cue-text-secondary"
                data-testid="cue-secondary-text"
              ><span v-for="(seg, sIdx) in splitHighlightSegments(secondaryText)" :key="sIdx" :class="{ 'is-match': seg.hit }">{{ seg.text }}</span></span>
              <span v-if="isCueLooping(cue)" class="loop-tag">循环中</span>
            </span>
          </button>

          <button
            type="button"
            class="loop-line-btn cue-loop-btn"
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
.lyrics-panel {
  display: grid;
  gap: .625rem;
  min-width: 0;
  color: var(--ink);
}

.lyrics-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: .5rem;
  min-width: 0;
  padding-bottom: .45rem;
  border-bottom: 1px solid var(--border-subtle);
}

.track-tabs {
  display: flex;
  align-items: center;
  gap: .3rem;
  min-width: 0;
  overflow-x: auto;
  overflow-y: clip;
  scrollbar-width: none;
}

.track-tabs::-webkit-scrollbar {
  display: none;
}

.track-tab {
  position: relative;
  display: inline-flex;
  align-items: center;
  min-height: 2rem;
  padding: .28rem .75rem;
  border: 0;
  border-radius: var(--radius-pill, 999px);
  background: transparent;
  color: var(--muted);
  font-size: var(--text-meta, .8125rem);
  font-weight: 500;
  white-space: nowrap;
  flex-shrink: 0;
  cursor: pointer;
  transition:
    color var(--motion-duration) var(--motion-easing),
    background var(--motion-duration) var(--motion-easing);
}

.track-tab:hover {
  background: var(--surface-2);
  color: var(--ink);
}

.track-tab:active:not(:disabled) {
  opacity: .76;
}

.track-tab.is-active {
  background: var(--surface-2);
  color: var(--ink);
  font-weight: 600;
}

.cue-counter {
  flex-shrink: 0;
  font-size: .72rem;
  color: var(--muted);
  font-variant-numeric: tabular-nums;
}

.lyrics-tools-bar {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: .35rem .75rem;
  min-width: 0;
  padding-bottom: .4rem;
  border-bottom: 1px solid var(--border-subtle);
}

.tools-label {
  font-size: var(--text-micro, .75rem);
  color: var(--muted);
  white-space: nowrap;
  flex-shrink: 0;
}

.secondary-picker {
  display: inline-flex;
  align-items: center;
  gap: .4rem;
  min-width: 0;
}

.secondary-select {
  min-width: 5.5rem;
  max-width: 10.5rem;
  min-height: 2.125rem;
  font-size: var(--text-micro, .75rem);
  color-scheme: inherit;
}

.offset-controls {
  display: inline-flex;
  align-items: center;
  gap: .2rem;
  flex-shrink: 0;
}

.offset-btn,
.offset-readout-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-width: 2rem;
  min-height: 2rem;
  padding: 0 .45rem;
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-pill, 999px);
  background: var(--surface-2);
  color: var(--ink-secondary);
  font: inherit;
  font-size: var(--text-micro, .75rem);
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
  cursor: pointer;
  transition:
    background var(--motion-duration) var(--motion-easing),
    border-color var(--motion-duration) var(--motion-easing),
    color var(--motion-duration) var(--motion-easing);
}

.offset-btn {
  font-size: .9rem;
  font-weight: 500;
}

.offset-btn:hover:not(:disabled),
.offset-readout-btn:hover:not(:disabled) {
  background: var(--surface-hover);
  border-color: var(--border-strong);
  color: var(--ink);
}

.offset-btn:active:not(:disabled),
.offset-readout-btn:active:not(:disabled) {
  opacity: .76;
}

.offset-btn:disabled,
.offset-readout-btn:disabled {
  opacity: .38;
  cursor: default;
}

.offset-readout-btn {
  min-width: 3.1rem;
}

.offset-readout-btn.is-shifted {
  background: var(--accent-soft);
  border-color: var(--accent-border);
  color: var(--accent-ink);
  font-weight: 600;
}

.lyrics-file-bar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: .5rem;
  min-width: 0;
  padding-bottom: .35rem;
  border-bottom: 1px solid var(--border-subtle);
}

.lyrics-file-actions {
  display: inline-flex;
  align-items: center;
  gap: .4rem;
  min-width: 0;
}

.lyrics-file-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-height: 2rem;
  padding: .2rem .65rem;
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-pill, 999px);
  background: var(--surface-2);
  color: var(--ink-secondary);
  font: inherit;
  font-size: var(--text-micro, .75rem);
  white-space: nowrap;
  cursor: pointer;
  transition:
    background var(--motion-duration) var(--motion-easing),
    border-color var(--motion-duration) var(--motion-easing),
    color var(--motion-duration) var(--motion-easing);
}

.lyrics-file-btn:hover:not(:disabled) {
  background: var(--surface-hover);
  border-color: var(--border-strong);
  color: var(--ink);
}

.lyrics-file-btn:active:not(:disabled) {
  opacity: .76;
}

.lyrics-file-btn.is-danger {
  border-color: transparent;
  background: transparent;
  color: var(--muted);
}

.lyrics-file-btn.is-danger:hover:not(:disabled) {
  background: var(--danger-soft);
  color: var(--danger);
}

.lyrics-file-btn:disabled {
  opacity: .4;
  cursor: default;
}

.lyrics-file-error {
  margin: 0;
  padding: .4rem .7rem;
  border-radius: var(--radius-sm, 10px);
  background: var(--danger-soft);
  color: var(--danger);
  font-size: var(--text-micro, .75rem);
  line-height: 1.45;
}

.lyrics-skeletons {
  display: grid;
  gap: .85rem;
  padding: .6rem 0;
}

.lyrics-state {
  display: grid;
  justify-items: center;
  gap: .75rem;
  padding: 2rem 1rem;
  text-align: center;
}

.state-copy {
  margin: 0;
  color: var(--muted);
  font-size: var(--text-meta, .8125rem);
  line-height: 1.55;
}

.state-actions {
  display: grid;
  justify-items: center;
  gap: .55rem;
}

.empty-import-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-height: 2.25rem;
  padding: .35rem .9rem;
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-pill, 999px);
  background: var(--surface-2);
  color: var(--ink);
  font: inherit;
  font-size: var(--text-meta, .8125rem);
  cursor: pointer;
  transition:
    background var(--motion-duration) var(--motion-easing),
    border-color var(--motion-duration) var(--motion-easing);
}

.empty-import-btn:hover:not(:disabled) {
  background: var(--surface-hover);
  border-color: var(--border-strong);
}

.empty-import-btn:active:not(:disabled) {
  opacity: .76;
}

.enable-btn {
  min-height: 2.25rem;
  padding: .35rem .9rem;
  color: var(--ink);
  font-weight: 550;
}

.lyrics-stage {
  position: relative;
  min-width: 0;
}

/* ── Rounded Surface-2 Pill Search Bar (Zero bare underline inputs) ── */
.lyrics-search-row {
  display: flex;
  align-items: center;
  gap: .4rem;
  min-width: 0;
  min-height: 2.25rem;
  margin-bottom: .5rem;
  padding: 0 .25rem 0 .8rem;
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-pill, 999px);
  background: var(--surface-2);
  transition:
    border-color var(--motion-duration) var(--motion-easing),
    background var(--motion-duration) var(--motion-easing);
}

.lyrics-search-row:focus-within {
  border-color: var(--focus);
  background: var(--surface-1);
}

.lyrics-search-icon {
  width: .88rem;
  height: .88rem;
  color: var(--muted);
  flex-shrink: 0;
}

.lyrics-search-input {
  flex: 1;
  min-width: 0;
  min-height: 2.125rem;
  padding: .25rem 0;
  border: 0;
  border-radius: 0;
  background: transparent;
  color: var(--ink);
  font: inherit;
  font-size: var(--text-meta, .8125rem);
}

.lyrics-search-input:focus {
  outline: none;
}

.lyrics-search-input::placeholder {
  color: var(--ink-tertiary);
}

.lyrics-match-count {
  flex-shrink: 0;
  font-size: .72rem;
  color: var(--muted);
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}

.lyrics-search-clear {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 2rem;
  min-width: 2rem;
  min-height: 2rem;
  padding: 0;
  border: 0;
  border-radius: var(--radius-pill, 999px);
  background: transparent;
  color: var(--muted);
  cursor: pointer;
  flex-shrink: 0;
}

.lyrics-search-clear:hover {
  background: var(--surface-hover);
  color: var(--ink);
}

.lyrics-search-clear svg {
  width: .85rem;
  height: .85rem;
}

.lyrics-no-match {
  padding: 1.5rem .5rem;
  text-align: center;
  font-size: var(--text-meta, .8125rem);
  color: var(--muted);
}

.is-match {
  color: var(--accent-ink);
  font-weight: 600;
  text-decoration: underline;
  text-underline-offset: .2em;
}

.lyrics-list {
  display: grid;
  gap: .2rem;
  max-height: none;
  overflow-y: visible;
  overflow-x: clip;
  overscroll-behavior: auto;
  position: relative;
  padding-bottom: 2.75rem;
  contain: layout style;
}

.virtual-spacer {
  width: 100%;
  pointer-events: none;
}

/* ── Rounded 10px Synced Subtitle Rows ────────────────────────────── */
.lyric-row {
  display: grid;
  grid-template-columns: minmax(0, 1fr) auto;
  align-items: center;
  gap: .35rem;
  border: 1px solid transparent;
  border-radius: var(--radius-sm, 10px);
  contain: layout style;
  content-visibility: auto;
  contain-intrinsic-size: auto 2.75rem;
  overflow-clip-margin: 6px;
  transition:
    background var(--motion-duration) var(--motion-easing),
    border-color var(--motion-duration) var(--motion-easing);
}

.lyric-row:hover {
  background: var(--surface-2);
}

.lyric-row.is-active {
  background: var(--surface-2);
  border-color: var(--border-subtle);
}

.lyric-row.is-looping {
  background: var(--accent-soft);
  border-color: var(--accent-border);
}

.lyric-line-btn {
  display: grid;
  grid-template-columns: 2.7rem minmax(0, 1fr);
  align-items: start;
  justify-content: start;
  gap: .5rem;
  width: 100%;
  min-height: 2.5rem;
  padding: .48rem .4rem .48rem .7rem;
  border: 0;
  border-radius: var(--radius-sm, 10px);
  background: transparent;
  color: var(--muted);
  font-size: .84375rem;
  line-height: 1.55;
  text-align: left;
  cursor: pointer;
}

.lyric-line-btn:hover {
  background: transparent;
  color: var(--ink);
}

.lyric-line-btn:active:not(:disabled) {
  opacity: .76;
}

.lyric-row.is-active .lyric-line-btn {
  color: var(--ink);
  font-weight: 600;
}

.lyric-row.is-active .cue-time {
  color: var(--accent);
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

.cue-text-secondary {
  display: block;
  margin-top: .14rem;
  font-size: var(--text-micro, .75rem);
  font-weight: 400;
  line-height: 1.45;
  color: var(--muted);
  overflow-wrap: anywhere;
}

.loop-tag {
  padding: .05rem .4rem;
  border-radius: var(--radius-pill, 999px);
  background: var(--accent-soft);
  font-size: .6875rem;
  font-weight: 600;
  color: var(--accent-ink);
}

.loop-line-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-width: 2.375rem;
  width: 2.375rem;
  min-height: 2.375rem;
  padding: .4rem;
  border: 0;
  border-radius: var(--radius-pill, 999px);
  background: transparent;
  color: var(--muted);
  opacity: 0;
  cursor: pointer;
  transition:
    opacity var(--motion-duration) var(--motion-easing),
    color var(--motion-duration) var(--motion-easing),
    background var(--motion-duration) var(--motion-easing);
}

.loop-line-btn svg {
  width: .92rem;
  height: .92rem;
}

.lyric-row:hover .loop-line-btn,
.lyric-row:focus-within .loop-line-btn,
.lyric-row.is-active .loop-line-btn,
.loop-line-btn:focus-visible {
  opacity: .75;
}

.loop-line-btn:hover {
  background: var(--surface-hover);
  color: var(--ink);
  opacity: 1;
}

.loop-line-btn.is-looping {
  color: var(--accent);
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
  min-height: 2.25rem;
  padding: .35rem .85rem;
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-pill, 999px);
  background: var(--surface-3);
  color: var(--ink);
  font-size: var(--text-micro, .75rem);
  font-weight: 550;
  box-shadow: var(--shadow-md);
  cursor: pointer;
}

.return-current-btn:hover {
  background: var(--surface-hover);
}

.return-current-btn svg {
  width: .85rem;
  height: .85rem;
}

@media (max-width: 600px), (pointer: coarse) {
  .track-tab,
  .lyric-line-btn,
  .return-current-btn,
  .lyrics-search-row,
  .lyrics-search-input,
  .lyrics-search-clear,
  .secondary-select,
  .offset-btn,
  .offset-readout-btn,
  .lyrics-file-btn,
  .empty-import-btn,
  .loop-line-btn {
    min-height: 2.75rem;
  }

  .lyrics-search-clear,
  .loop-line-btn {
    width: 2.75rem;
    min-width: 2.75rem;
  }

  .lyric-row {
    contain-intrinsic-size: auto 3rem;
  }
}
</style>
