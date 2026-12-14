<script lang="ts">
import { ref as vueRef } from 'vue'

const sessionStageBrightness = vueRef(1)

export function resetSessionStageBrightness() {
  sessionStageBrightness.value = 1
}
</script>

<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import {
  ArrowLeft,
  Captions,
  Check,
  ChevronRight,
  Clock,
  Maximize2,
  MessageSquare,
  MessageSquareOff,
  Minimize2,
  MoreHorizontal,
  Pause,
  PictureInPicture2,
  Play,
  SkipBack,
  SkipForward,
  Sun,
  Volume2,
  VolumeX,
  X,
} from '@lucide/vue'
import { registerBackHandler } from '@/app/navigation/back'
import WebVideoSurface, { type VideoAspectRatio } from '@/components/media/WebVideoSurface.vue'
import AudioFocusStage from '@/components/player/AudioFocusStage.vue'
import DanmakuOverlay from '@/components/player/DanmakuOverlay.vue'
import DanmakuPanel from '@/components/player/DanmakuPanel.vue'
import LoopPanel from '@/components/player/LoopPanel.vue'
import MediaInfoPanel from '@/components/player/MediaInfoPanel.vue'
import PlayerQueuePanel from '@/components/player/PlayerQueuePanel.vue'
import SleepTimerPanel from '@/components/player/SleepTimerPanel.vue'
import SubtitleOverlay from '@/components/player/SubtitleOverlay.vue'
import SubtitleLyricsPanel from '@/components/subtitles/SubtitleLyricsPanel.vue'
import { UiSlider, UiSwitch } from '@/components/ui'
import { getActivePinia } from 'pinia'
import { usePlayerShortcuts } from '@/pages/player/hooks/usePlayerShortcuts'
import {
  buildBatchDownloadCandidates,
  MAX_BATCH_DOWNLOAD,
  type BatchDownloadCandidate,
  type BatchDownloadSelectionItem,
} from '@/pages/player/hooks/useWebPlayerPage'
import type { AutoNextTarget, PlayerSessionView } from '@/pages/player/types'
import { useDownloadsStore } from '@/stores/downloads'
import type { SleepTimerMode, SleepTimerPreset } from '@/stores/sleepTimer'
import { findActiveChapterIndex, type SubtitleLoadStatus } from '@/stores/subtitles'
import type { MediaStreamInfo } from '@contracts/player'
import type { VideoPartModel, VideoSeason, VideoSeasonEpisode, VideoShotData } from '@/types/app'
import type { OfflineDownloadMode } from '@/types/downloads'
import { resolveVideoshotTile, type VideoshotSpriteTile } from '@/utils/videoshot'
import type { PracticeBookmark } from '@/types/bookmarks'
import {
  DEFAULT_DANMAKU_SETTINGS,
  type DanmakuMode,
  type DanmakuOverlayItem,
  type DanmakuSettings,
} from '@/types/danmaku'
import type { PlayMode, QueueItem } from '@/types/queue'
import type { SubtitleCue, SubtitleTrack, VideoChapter } from '@/types/subtitles'

const props = withDefaults(
  defineProps<{
    session: PlayerSessionView
    epoch: number
    outputGeneration?: number
    videoWidth?: number
    videoHeight?: number
    videoQualities?: { value: number; label: string }[]
    audioQualities?: { value: number; label: string }[]
    audioQuality?: number
    streamInfo?: (MediaStreamInfo & { offline?: boolean; audioOnly?: boolean }) | null
    activePluginNames?: string[]
    qualityPending?: boolean
    playbackBuffering: boolean
    waitReason?: string
    playbackError?: string
    playbackFailed?: boolean
    covered?: boolean
    backgroundHidden?: boolean
    commandPaletteOpen?: boolean
    pluginDetail?: boolean
    fullscreen?: boolean
    desktopMini?: boolean
    desktopMiniSupported?: boolean
    posterUrl?: string
    embedded?: boolean
    desiredPlaying?: boolean
    volume: number
    volumeLabel: string
    rate?: number
    boostActive?: boolean
    videoshot?: VideoShotData | null
    playbackRates?: readonly number[]
    playbackRateLabel: string
    bufferedMs?: number
    activePluginCount?: number
    vocalActive?: boolean
    audioFocusMode?: boolean
    showDanmaku?: boolean
    showSubtitles?: boolean
    showVideoChapters?: boolean
    chapters?: VideoChapter[]
    hasLocalLyrics?: boolean
    localLyricsError?: string
    danmakuItems?: DanmakuOverlayItem[]
    danmakuCount?: number
    danmakuSettings?: DanmakuSettings
    latestSentDanmaku?: DanmakuOverlayItem | null
    danmakuSending?: boolean
    danmakuError?: string
    danmakuRestoreDraft?: { token: number; text: string } | null
    authenticated?: boolean
    subtitleTracks?: SubtitleTrack[]
    subtitleCues?: SubtitleCue[]
    subtitleActiveTrackId?: string | null
    subtitleStatus?: SubtitleLoadStatus
    subtitleCuesStatus?: SubtitleLoadStatus
    subtitleNeedLogin?: boolean
    subtitleEnabled?: boolean
    subtitleError?: string
    subtitleSecondaryTrackId?: string | null
    subtitleSecondaryCues?: SubtitleCue[]
    subtitleSecondaryCuesStatus?: SubtitleLoadStatus
    subtitleOffsetMs?: number
    activeCueIndex?: number
    activeSubtitleText?: string
    activeSecondarySubtitleText?: string
    sleepMode?: SleepTimerMode
    sleepPreset?: SleepTimerPreset
    sleepFormattedRemaining?: string
    sleepFading?: boolean
    loopA?: number | null
    loopB?: number | null
    loopCount?: number
    bookmarks?: PracticeBookmark[]
    bookmarksLoading?: boolean
    bookmarkSaving?: boolean
    bookmarkError?: string
    parts?: VideoPartModel[]
    season?: VideoSeason | null
    queueItems?: QueueItem[]
    currentQueueIndex?: number
    playMode?: PlayMode
    autoNext?: boolean
    autoNextTarget?: AutoNextTarget | null
    autoNextSeconds?: number
    canPrev?: boolean
    canNext?: boolean
    hudToast?: string | null
    aspectRatio?: VideoAspectRatio
    mirrorHorizontal?: boolean
    audioOnly?: boolean
    downloadPending?: boolean
    downloadCandidates?: BatchDownloadCandidate[]
    downloadFeedback?: string
    enablePlayerGestures?: boolean
    isPreview?: boolean
  }>(),
  {
    desiredPlaying: false,
    backgroundHidden: false,
    commandPaletteOpen: false,
    desktopMini: false,
    desktopMiniSupported: false,
    rate: 1,
    boostActive: false,
    videoshot: null,
    aspectRatio: 'fit',
    mirrorHorizontal: false,
    audioOnly: false,
    downloadPending: false,
    downloadFeedback: '',
    enablePlayerGestures: true,
    isPreview: false,
    playbackRates: () => [0.5, 0.75, 1, 1.25, 1.5, 2],
    bufferedMs: 0,
    activePluginCount: 0,
    streamInfo: null,
    activePluginNames: () => [],
    vocalActive: false,
    audioFocusMode: false,
    showDanmaku: false,
    showSubtitles: false,
    showVideoChapters: false,
    chapters: () => [],
    hasLocalLyrics: false,
    localLyricsError: '',
    danmakuItems: () => [],
    danmakuCount: undefined,
    latestSentDanmaku: null,
    danmakuSending: false,
    danmakuError: '',
    danmakuRestoreDraft: null,
    authenticated: true,
    subtitleTracks: () => [],
    subtitleCues: () => [],
    subtitleActiveTrackId: null,
    subtitleStatus: 'idle',
    subtitleCuesStatus: 'idle',
    subtitleNeedLogin: false,
    subtitleEnabled: true,
    subtitleError: '',
    subtitleSecondaryTrackId: null,
    subtitleSecondaryCues: () => [],
    subtitleSecondaryCuesStatus: 'idle',
    subtitleOffsetMs: 0,
    activeCueIndex: -1,
    activeSubtitleText: '',
    activeSecondarySubtitleText: '',
    sleepMode: 'off',
    sleepPreset: 0,
    sleepFormattedRemaining: '',
    sleepFading: false,
    loopA: null,
    loopB: null,
    loopCount: 0,
    bookmarks: () => [],
    bookmarksLoading: false,
    bookmarkSaving: false,
    bookmarkError: '',
    parts: () => [],
    season: null,
    queueItems: () => [],
    currentQueueIndex: -1,
    playMode: 'order',
    autoNext: false,
    autoNextTarget: null,
    autoNextSeconds: 0,
    canPrev: false,
    canNext: false,
    hudToast: null,
  },
)

const emit = defineEmits<{
  back: []
  retry: []
  toggle: []
  quality: [value: number]
  audioQuality: [value: number]
  seek: [value: number]
  volume: [value: number]
  toggleMute: []
  adjustVolume: [delta: number]
  playbackRate: []
  rate: [value: number]
  stepRate: [delta: -1 | 1]
  fullscreen: []
  toggleMiniMode: []
  closePlugin: []
  error: [error: unknown]
  toggleAudioFocus: []
  setAudioFocus: [enabled: boolean]
  toggleDanmaku: []
  updateDanmaku: [patch: Partial<DanmakuSettings>]
  sendDanmaku: [payload: { text: string; color: string; mode: DanmakuMode }]
  toggleSubtitles: []
  selectSubtitleTrack: [trackId: string | null]
  selectSecondarySubtitleTrack: [trackId: string | null]
  stepSubtitleOffset: [deltaMs: number]
  resetSubtitleOffset: []
  importLocalLyrics: []
  exportLrc: []
  removeLocalLyrics: []
  retrySubtitles: []
  toggleCueLoop: [cue: SubtitleCue]
  toggleChapterLoop: [chapter: VideoChapter]
  selectSleepPreset: [preset: SleepTimerPreset]
  login: []
  setLoopA: []
  setLoopB: []
  clearLoop: []
  nudgeLoopA: [deltaMs: number]
  nudgeLoopB: [deltaMs: number]
  saveBookmark: [label: string]
  applyBookmark: [bookmark: PracticeBookmark]
  removeBookmark: [id: string]
  selectPart: [partId: string]
  selectSeasonEpisode: [episode: VideoSeasonEpisode]
  enqueueSeason: [season: VideoSeason]
  selectQueueItem: [index: number]
  removeQueueItem: [index: number]
  moveQueueItem: [fromIndex: number, toIndex: number]
  cyclePlayMode: []
  toggleAutoNext: [enabled: boolean]
  clearQueue: []
  nextTrack: []
  prevTrack: []
  confirmAutoNext: []
  cancelAutoNext: []
  boost: [active: boolean]
  requestVideoshot: []
  captureScreenshot: []
  aspectRatio: [value: VideoAspectRatio]
  mirrorHorizontal: [value: boolean]
  openDownloadPanel: []
  startDownload: [mode: OfflineDownloadMode, quality?: number]
  startBatchDownload: [items: BatchDownloadSelectionItem[], mode: OfflineDownloadMode, quality?: number]
}>()

type Panel =
  | 'hub'
  | 'plugins'
  | 'subtitles'
  | 'loop'
  | 'sleep'
  | 'danmaku'
  | 'queue'
  | 'quality'
  | 'audio'
  | 'speed'
  | 'info'
  | 'display'
  | 'download'

const root = ref<HTMLElement>()
const stageSurface = ref<HTMLElement>()
const panel = ref<HTMLElement>()
const pluginButton = ref<HTMLButtonElement>()
const pluginList = ref<HTMLElement>()

const sidebar = ref<Panel | null>(null)
const sidebarFromHub = ref(false)
const sidebarTrigger = ref<HTMLElement | null>(null)
const visible = ref(true)
const composerFocused = ref(false)
const pipHovered = ref(false)
const pipFocused = ref(false)
const containerHeight = ref(0)
const containerWidth = ref(0)
const embeddedStageBottomPx = ref(0)
const seekDraft = ref<number | null>(null)
const seekPhase = ref<'idle' | 'dragging' | 'pending'>('idle')
const seekEpoch = ref(0)
const localToast = ref<string | null>(null)

let pluginScroll = 0
let hideTimer: ReturnType<typeof setTimeout> | undefined
let tapTimer: ReturnType<typeof setTimeout> | undefined
let localToastTimer: ReturnType<typeof setTimeout> | undefined
let seekPendingTimer: ReturnType<typeof setTimeout> | undefined
let dragReleaseTimer: ReturnType<typeof setTimeout> | undefined

type StageGestureMode = 'idle' | 'pending' | 'seek' | 'volume' | 'brightness' | 'boost'

interface StageGestureHudState {
  mode: 'seek' | 'volume' | 'brightness'
  targetMs?: number
  deltaMs?: number
  durationMs?: number
  ratio?: number
  value?: number
  percent?: number
}

interface StageGestureStart {
  pointerId: number
  x: number
  y: number
  startPosMs: number
  startVolume: number
  startBrightness: number
  stageWidth: number
  stageHeight: number
  relX: number
}

const LONG_PRESS_DELAY_MS = 350
const LONG_PRESS_MOVE_LIMIT_PX = 12
const GESTURE_EDGE_GUARD_PX = 28
const GESTURE_AXIS_RATIO = 1.25
const GESTURE_HUD_FADE_MS = 400
const MIN_STAGE_BRIGHTNESS = 0.15

const stageBrightness = sessionStageBrightness
const stageDimmerOpacity = computed(() =>
  Math.max(0, Math.min(0.78, (1 - stageBrightness.value) * 0.78)),
)
const gestureMode = ref<StageGestureMode>('idle')
const gestureHud = ref<StageGestureHudState | null>(null)

let touchStart: { x: number; y: number; wasVisible: boolean } | null = null
let lastTouchTapTime = 0
let lastTouchTime = 0
const activePointers = new Set<number>()
let longPressTimer: ReturnType<typeof setTimeout> | undefined
let longPressPointerId: number | null = null
let longPressOrigin: { x: number; y: number } | null = null
let localBoostActive = false
let suppressClickUntil = 0
let boostWindowBound = false
let gestureStart: StageGestureStart | null = null
let gestureCapturedPointerId: number | null = null
let gestureHudTimer: ReturnType<typeof setTimeout> | undefined
let lastGestureEmittedVolume = -1

const playing = computed(() => props.desiredPlaying)
const effectiveWidth = computed(() =>
  containerWidth.value > 0
    ? containerWidth.value
    : typeof window !== 'undefined'
      ? window.innerWidth
      : 1024,
)
const useBottomSheet = computed(
  () =>
    !props.covered &&
    !props.desktopMini &&
    (effectiveWidth.value < 600 ||
      (!props.fullscreen && containerHeight.value > 0 && containerHeight.value < 300)),
)
const hasSplitPanel = computed(
  () =>
    props.fullscreen &&
    !!sidebar.value &&
    !props.desktopMini &&
    !useBottomSheet.value &&
    effectiveWidth.value >= 768,
)
const showTopHeader = computed(() => !props.embedded || Boolean(props.fullscreen))
const showTopOverlay = computed(
  () =>
    !props.desktopMini &&
    !(Boolean(sidebar.value) && !props.fullscreen) &&
    (showTopHeader.value ||
      props.loopA !== null ||
      Boolean(props.sleepFormattedRemaining) ||
      Boolean(props.desktopMiniSupported)),
)
const resolvedDanmakuSettings = computed<DanmakuSettings>(
  () => props.danmakuSettings ?? DEFAULT_DANMAKU_SETTINGS,
)
const showControls = computed(() => {
  if (props.desktopMini) {
    return (
      visible.value ||
      !playing.value ||
      props.playbackBuffering ||
      !!props.playbackError ||
      pipHovered.value ||
      pipFocused.value
    )
  }
  return (
    visible.value ||
    !playing.value ||
    props.playbackBuffering ||
    !!props.playbackError ||
    !!sidebar.value ||
    composerFocused.value
  )
})
const hasActivePracticeTool = computed(
  () =>
    props.activePluginCount > 0 ||
    loopActive.value ||
    (props.showSubtitles && props.subtitleEnabled && Boolean(props.subtitleActiveTrackId)) ||
    props.sleepMode !== 'off',
)
const activeHudToast = computed(() => props.hudToast || localToast.value)
const effectiveDanmakuCount = computed(() => props.danmakuCount ?? props.danmakuItems.length)
const sessionKey = computed(() => `${props.session.videoId}:${props.session.partId}`)

const position = computed(() =>
  seekPhase.value === 'idle' || seekDraft.value === null
    ? props.session.positionMs
    : seekDraft.value,
)

const progress = computed(() =>
  props.session.durationMs > 0
    ? Math.min(100, Math.max(0, (position.value / props.session.durationMs) * 100))
    : 0,
)

const bufferedPercent = computed(() =>
  props.session.durationMs > 0
    ? Math.min(100, Math.max(0, (props.bufferedMs / props.session.durationMs) * 100))
    : 0,
)

const loopAPercent = computed(() =>
  props.loopA !== null && props.session.durationMs > 0
    ? Math.min(100, Math.max(0, (props.loopA / props.session.durationMs) * 100))
    : null,
)

const loopBPercent = computed(() =>
  props.loopB !== null && props.session.durationMs > 0
    ? Math.min(100, Math.max(0, (props.loopB / props.session.durationMs) * 100))
    : null,
)

const loopActive = computed(() => props.loopA !== null && props.loopB !== null)

const loopRangeLabel = computed(() => {
  if (props.loopA === null) return ''
  if (props.loopB === null) return `${formatTime(props.loopA)}–`
  return `${formatTime(props.loopA)}–${formatTime(props.loopB)}`
})

const activeSubtitleTrack = computed(
  () => props.subtitleTracks.find((t) => t.id === props.subtitleActiveTrackId) ?? null,
)

const subtitleHubMeta = computed(() => {
  if (props.subtitleStatus === 'loading') return '加载中'
  if (props.subtitleNeedLogin && !props.subtitleTracks.length) return '需登录'
  if (!props.subtitleTracks.length) return '暂无'
  if (!props.subtitleEnabled || !activeSubtitleTrack.value) return '已关'
  return activeSubtitleTrack.value.lanDoc
})

const ccButtonActive = computed(
  () => props.subtitleEnabled && Boolean(activeSubtitleTrack.value),
)

const activeAudioQualityLabel = computed(
  () => props.audioQualities?.find((q) => q.value === props.audioQuality)?.label ?? '默认',
)

const title = computed(() => {
  switch (sidebar.value) {
    case 'hub':
      return '播放器设置'
    case 'plugins':
      return '音效与插件'
    case 'subtitles':
      return '字幕'
    case 'loop':
      return '区间循环与书签'
    case 'sleep':
      return '定时关闭'
    case 'danmaku':
      return '弹幕设置'
    case 'info':
      return '媒体信息'
    case 'display':
      return '画面设置'
    case 'download':
      return '缓存到本地'
    case 'queue':
      return props.season ? '合集与队列' : '播放队列'
    case 'quality':
      return '画质'
    case 'audio':
      return '音轨质量'
    case 'speed':
      return '播放速度'
    default:
      return ''
  }
})

const ASPECT_RATIO_OPTIONS: ReadonlyArray<{ value: VideoAspectRatio; label: string }> = [
  { value: 'fit', label: '适应' },
  { value: 'fill', label: '填充' },
  { value: '16:9', label: '16:9' },
  { value: '4:3', label: '4:3' },
]

const displayHubMeta = computed(() => {
  const ratioLabel = ASPECT_RATIO_OPTIONS.find((item) => item.value === props.aspectRatio)?.label ?? '适应'
  return props.mirrorHorizontal ? `${ratioLabel} · 镜像` : ratioLabel
})

const selectedDownloadQuality = ref<number>(props.session.quality || 80)

watch(
  () => props.session.quality,
  (q) => {
    if (q) selectedDownloadQuality.value = q
  },
)

const downloadQualityOptions = computed(() => {
  if (props.videoQualities && props.videoQualities.length > 0) return props.videoQualities
  return [
    { value: 80, label: '1080P' },
    { value: 64, label: '720P' },
    { value: 32, label: '480P' },
  ]
})

function triggerHubScreenshot() {
  closeSidebar()
  emit('captureScreenshot')
}

const resolvedDownloadCandidates = computed<BatchDownloadCandidate[]>(() => {
  if (props.downloadCandidates !== undefined) return props.downloadCandidates
  if (props.parts.length <= 1 && (!props.season || props.season.sections.length === 0)) return []
  const activePinia = getActivePinia()
  const downloadsStore = activePinia ? useDownloadsStore(activePinia) : null
  return buildBatchDownloadCandidates({
    session: props.session,
    parts: props.parts,
    season: props.season,
    findDownload: (videoId, partId) => downloadsStore?.findByVideoPart(videoId, partId) ?? null,
  })
})

const isBatchDownload = computed(() => resolvedDownloadCandidates.value.length > 1)
const batchDownloadMode = ref<OfflineDownloadMode>('video')
const selectedBatchKeys = ref<Set<string>>(new Set())
const batchLimitNotice = ref('')

const selectableBatchCandidates = computed(() =>
  resolvedDownloadCandidates.value.filter((item) => item.status === 'none' || item.status === 'failed'),
)

const selectedBatchItems = computed(() =>
  resolvedDownloadCandidates.value.filter(
    (item) => (item.status === 'none' || item.status === 'failed') && selectedBatchKeys.value.has(item.key),
  ),
)

const selectedBatchCount = computed(() => selectedBatchItems.value.length)
const maxSelectableBatchCount = computed(() => Math.min(selectableBatchCandidates.value.length, MAX_BATCH_DOWNLOAD))
const allSelectableBatchSelected = computed(
  () => maxSelectableBatchCount.value > 0 && selectedBatchCount.value >= maxSelectableBatchCount.value,
)

const batchFooterNotice = computed(() => {
  if (props.downloadFeedback) return props.downloadFeedback
  if (batchLimitNotice.value) return batchLimitNotice.value
  if (selectableBatchCandidates.value.length > MAX_BATCH_DOWNLOAD) {
    return `单批最多同时缓存 ${MAX_BATCH_DOWNLOAD} 集`
  }
  return ''
})

function initBatchSelection() {
  batchLimitNotice.value = ''
  const current = resolvedDownloadCandidates.value.find(
    (item) => item.isCurrent && (item.status === 'none' || item.status === 'failed'),
  )
  selectedBatchKeys.value = current ? new Set([current.key]) : new Set()
}

function syncEmbeddedStageBottom(rect?: DOMRect | null) {
  const measured = rect ?? root.value?.getBoundingClientRect()
  if (!measured || props.fullscreen || measured.height <= 0 || measured.bottom <= 0) {
    embeddedStageBottomPx.value = 0
    return
  }
  embeddedStageBottomPx.value = Math.ceil(measured.bottom)
}

function syncStageGeometry() {
  const el = root.value
  if (!el) return
  const rect = el.getBoundingClientRect()
  containerHeight.value = rect.height
  containerWidth.value = rect.width
  syncEmbeddedStageBottom(rect)
}

watch(sidebar, (next) => {
  if (next) {
    syncStageGeometry()
  }
  if (next === 'download') {
    emit('openDownloadPanel')
    initBatchSelection()
  }
})

watch(
  resolvedDownloadCandidates,
  (list) => {
    if (selectedBatchKeys.value.size === 0) return
    const selectableKeySet = new Set(
      list.filter((item) => item.status === 'none' || item.status === 'failed').map((item) => item.key),
    )
    let changed = false
    const next = new Set<string>()
    for (const key of selectedBatchKeys.value) {
      if (selectableKeySet.has(key)) next.add(key)
      else changed = true
    }
    if (changed) selectedBatchKeys.value = next
  },
)

function toggleBatchItem(item: BatchDownloadCandidate) {
  if (props.downloadPending || item.status === 'completed' || item.status === 'active') return
  const next = new Set(selectedBatchKeys.value)
  if (next.has(item.key)) {
    next.delete(item.key)
    batchLimitNotice.value = ''
    selectedBatchKeys.value = next
    return
  }
  if (next.size >= MAX_BATCH_DOWNLOAD) {
    batchLimitNotice.value = `单批最多选择 ${MAX_BATCH_DOWNLOAD} 集`
    return
  }
  next.add(item.key)
  batchLimitNotice.value = ''
  selectedBatchKeys.value = next
}

function toggleSelectAllBatch() {
  if (props.downloadPending || selectableBatchCandidates.value.length === 0) return
  if (allSelectableBatchSelected.value) {
    selectedBatchKeys.value = new Set()
    batchLimitNotice.value = ''
    return
  }
  const picked = selectableBatchCandidates.value.slice(0, MAX_BATCH_DOWNLOAD)
  selectedBatchKeys.value = new Set(picked.map((item) => item.key))
  batchLimitNotice.value =
    selectableBatchCandidates.value.length > MAX_BATCH_DOWNLOAD
      ? `已选前 ${MAX_BATCH_DOWNLOAD} 集（单批上限 ${MAX_BATCH_DOWNLOAD} 集）`
      : ''
}

function submitBatchDownload() {
  if (props.downloadPending || selectedBatchItems.value.length === 0) return
  const payload: BatchDownloadSelectionItem[] = selectedBatchItems.value
    .slice(0, MAX_BATCH_DOWNLOAD)
    .map((item) => ({
      videoId: item.videoId,
      partId: item.partId,
      title: item.title,
      partTitle: item.partTitle,
      coverUrl: item.coverUrl,
      durationMs: item.durationMs,
    }))
  selectedBatchKeys.value = new Set()
  batchLimitNotice.value = ''
  emit(
    'startBatchDownload',
    payload,
    batchDownloadMode.value,
    batchDownloadMode.value === 'video' ? selectedDownloadQuality.value : undefined,
  )
}

function triggerOfflineDownload(mode: OfflineDownloadMode) {
  closeSidebar()
  emit('startDownload', mode, mode === 'video' ? selectedDownloadQuality.value : undefined)
}

const queueHubMeta = computed(() => {
  if (props.queueItems.length > 0) return `${props.queueItems.length} 首`
  if (props.showVideoChapters && props.chapters.length > 0 && !props.season) {
    return `章节 · ${props.chapters.length} 章`
  }
  if (props.season && props.season.epCount > 0) return `合集 · ${props.season.epCount} 集`
  return `${props.parts.length} P`
})

function formatTime(ms: number) {
  const s = Math.max(0, Math.floor(ms / 1000))
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`
}

const currentTimeLabel = computed(() =>
  seekPhase.value === 'idle' || seekDraft.value === null
    ? props.session.positionLabel
    : formatTime(seekDraft.value),
)

function flashLocalToast(text: string) {
  localToast.value = text
  clearTimeout(localToastTimer)
  localToastTimer = setTimeout(() => {
    localToast.value = null
    localToastTimer = undefined
  }, 1200)
}

function scheduleHide() {
  clearTimeout(hideTimer)
  if (
    !playing.value ||
    sidebar.value ||
    props.playbackBuffering ||
    props.playbackError ||
    composerFocused.value ||
    (props.desktopMini && (pipHovered.value || pipFocused.value))
  ) {
    return
  }
  hideTimer = setTimeout(() => {
    visible.value = false
  }, props.desktopMini ? 1800 : 2400)
}

function reveal(event?: Event) {
  if (props.boostActive || localBoostActive) return
  if (
    gestureMode.value === 'seek'
    || gestureMode.value === 'volume'
    || gestureMode.value === 'brightness'
  ) {
    return
  }
  if (
    event
    && event.type === 'pointermove'
    && 'pointerType' in event
    && ((event as PointerEvent).pointerType === 'touch' || (event as PointerEvent).pointerType === 'pen')
  ) {
    return
  }
  visible.value = true
  scheduleHide()
}

function openSidebar(next: Panel, trigger?: HTMLElement | null, fromHub = false) {
  if (sidebar.value === next && !fromHub) {
    closeSidebar()
    return
  }
  syncStageGeometry()
  if (!fromHub && sidebar.value === null) {
    sidebarTrigger.value = trigger ?? pluginButton.value ?? null
  }
  sidebarFromHub.value = fromHub
  sidebar.value = next
}

function returnToHub() {
  if (props.pluginDetail) {
    emit('closePlugin')
    return
  }
  sidebarFromHub.value = false
  sidebar.value = 'hub'
}

function closeSidebar(restore = true) {
  const hadPluginHost = sidebar.value === 'plugins'
  const trigger = sidebarTrigger.value ?? pluginButton.value
  sidebar.value = null
  sidebarFromHub.value = false
  sidebarTrigger.value = null
  if (hadPluginHost && props.pluginDetail) emit('closePlugin')
  if (restore) {
    void nextTick(() => {
      if (trigger && trigger.isConnected) {
        trigger.focus({ preventScroll: true })
      } else {
        pluginButton.value?.focus({ preventScroll: true })
      }
    })
  }
}

function onComposerFocusChange(focused: boolean) {
  composerFocused.value = focused
  if (focused) {
    clearTimeout(hideTimer)
    visible.value = true
  } else {
    scheduleHide()
  }
}

function clearSeekTimers() {
  clearTimeout(seekPendingTimer)
  seekPendingTimer = undefined
  clearTimeout(dragReleaseTimer)
  dragReleaseTimer = undefined
}

const timelineRef = ref<HTMLElement>()
const timelineHover = ref<{ ms: number; ratio: number } | null>(null)

const chapterTicks = computed(() => {
  if (!props.showVideoChapters || !props.chapters.length || props.session.durationMs <= 0) return []
  const dur = props.session.durationMs
  const ticks: Array<{ fromMs: number; percent: number; title: string }> = []
  for (const ch of props.chapters) {
    if (ch.fromMs <= 0 || ch.fromMs >= dur) continue
    ticks.push({
      fromMs: ch.fromMs,
      percent: Math.max(0.5, Math.min(99.5, (ch.fromMs / dur) * 100)),
      title: ch.title,
    })
  }
  return ticks
})

const loadedSheets = ref<Record<string, true>>({})
const failedSheets = ref<Record<string, true>>({})
let requestedVideoshotKey = ''

function markSheetLoaded(url: string) {
  if (!url || loadedSheets.value[url]) return
  loadedSheets.value = { ...loadedSheets.value, [url]: true }
}

function markSheetFailed(url: string) {
  if (!url || failedSheets.value[url]) return
  failedSheets.value = { ...failedSheets.value, [url]: true }
}

function ensureVideoshotRequested() {
  if (props.desktopMini || props.session.durationMs <= 0) return
  const key = `${props.session.videoId}::${props.session.partId}`
  if (!key || requestedVideoshotKey === key) return
  requestedVideoshotKey = key
  emit('requestVideoshot')
}

const isCompactScrubThumb = computed(() => {
  if (containerWidth.value > 0) return containerWidth.value <= 600
  return typeof window !== 'undefined' && window.innerWidth <= 600
})

const isCompactGestureThumb = computed(() => containerHeight.value > 0 && containerHeight.value <= 259)

function formatGestureClock(ms: number): string {
  const safeSec = Math.max(0, Math.floor(ms / 1000))
  const hours = Math.floor(safeSec / 3600)
  const mins = Math.floor((safeSec % 3600) / 60)
  const secs = safeSec % 60
  if (hours > 0) {
    return `${hours}:${String(mins).padStart(2, '0')}:${String(secs).padStart(2, '0')}`
  }
  return `${String(mins).padStart(2, '0')}:${String(secs).padStart(2, '0')}`
}

function formatSignedDelta(deltaMs: number): string {
  const roundedSec = Math.round(deltaMs / 1000)
  if (roundedSec === 0) return '±00:00'
  const sign = roundedSec > 0 ? '+' : '-'
  const absSec = Math.abs(roundedSec)
  const mins = Math.floor(absSec / 60)
  const secs = absSec % 60
  return `${sign}${String(mins).padStart(2, '0')}:${String(secs).padStart(2, '0')}`
}

const gestureSeekPreview = computed<{
  targetLabel: string
  durationLabel: string
  deltaLabel: string
  ratio: number
  tile: VideoshotSpriteTile | null
  thumbReady: boolean
  preloadUrl: string | null
  spriteStyle: Record<string, string>
} | null>(() => {
  const hud = gestureHud.value
  if (!hud || hud.mode !== 'seek') return null
  const targetMs = hud.targetMs ?? 0
  const durationMs = hud.durationMs ?? props.session.durationMs
  const deltaMs = hud.deltaMs ?? 0
  const rawTile = durationMs > 0 ? resolveVideoshotTile(props.videoshot, targetMs, durationMs) : null
  const tile = rawTile && !failedSheets.value[rawTile.sheetUrl] ? rawTile : null
  const thumbReady = Boolean(tile && loadedSheets.value[tile.sheetUrl])
  const preloadUrl = tile && !thumbReady ? tile.sheetUrl : null
  const frameW = isCompactGestureThumb.value ? 112 : 160
  const frameH = isCompactGestureThumb.value ? 63 : 90
  const rowPitch =
    tile && tile.imgXSize > 0 && tile.imgYSize > 0
      ? Math.round((frameW * tile.imgYSize) / tile.imgXSize)
      : frameH
  const spriteStyle: Record<string, string> = tile
    ? {
        width: `${tile.imgXLen * 100}%`,
        height: 'auto',
        maxWidth: 'none',
        transform: `translate3d(-${tile.col * frameW}px, -${tile.row * rowPitch}px, 0)`,
      }
    : {}
  return {
    targetLabel: formatGestureClock(targetMs),
    durationLabel: formatGestureClock(durationMs),
    deltaLabel: formatSignedDelta(deltaMs),
    ratio: durationMs > 0 ? Math.max(0, Math.min(1, targetMs / durationMs)) : 0,
    tile,
    thumbReady,
    preloadUrl,
    spriteStyle,
  }
})

const scrubPreview = computed<{
  ms: number
  timeLabel: string
  chapterTitle: string | null
  caption: string
  tile: VideoshotSpriteTile | null
  thumbReady: boolean
  preloadUrl: string | null
  spriteStyle: Record<string, string>
  style: Record<string, string>
} | null>(() => {
  if (props.desktopMini || props.session.durationMs <= 0) return null
  let ms: number | null = null
  let ratio = 0
  if (seekPhase.value === 'dragging' && seekDraft.value !== null) {
    ms = seekDraft.value
    ratio = Math.max(0, Math.min(1, ms / props.session.durationMs))
  } else if (timelineHover.value) {
    ms = timelineHover.value.ms
    ratio = timelineHover.value.ratio
  }
  if (ms === null) return null

  const chapterIdx =
    props.showVideoChapters && props.chapters.length > 0
      ? findActiveChapterIndex(props.chapters, ms)
      : -1
  const chapterTitle = chapterIdx >= 0 ? props.chapters[chapterIdx]!.title : null
  const rawTile = resolveVideoshotTile(props.videoshot, ms, props.session.durationMs)
  const tile = rawTile && !failedSheets.value[rawTile.sheetUrl] ? rawTile : null
  const thumbReady = Boolean(tile && loadedSheets.value[tile.sheetUrl])
  const preloadUrl = tile && !thumbReady ? tile.sheetUrl : null

  // If neither thumbnail nor chapter is available and user is only hovering (not dragging), skip empty tooltip unless videoshot exists
  if (!chapterTitle && !tile && seekPhase.value !== 'dragging') {
    // Still render quiet timestamp readout on hover when duration is valid
  }

  const frameW = isCompactScrubThumb.value ? 128 : 160
  const frameH = isCompactScrubThumb.value ? 72 : 90
  const rowPitch =
    tile && tile.imgXSize > 0 && tile.imgYSize > 0
      ? Math.round((frameW * tile.imgYSize) / tile.imgXSize)
      : frameH
  // UXO #2: width = imgXLen * 100%, height = auto + pixel translate3d so partial final sheets NEVER stretch!
  const spriteStyle: Record<string, string> = tile
    ? {
        width: `${tile.imgXLen * 100}%`,
        height: 'auto',
        maxWidth: 'none',
        transform: `translate3d(-${tile.col * frameW}px, -${tile.row * rowPitch}px, 0)`,
      }
    : {}

  const trackWidth = timelineRef.value?.getBoundingClientRect().width ?? 0
  let style: Record<string, string>
  if (trackWidth > 0) {
    const halfWidth = (thumbReady ? frameW : 88) / 2 + 4
    const minLeft = Math.min(trackWidth / 2, halfWidth + 8)
    const maxLeft = Math.max(minLeft, trackWidth - halfWidth - 8)
    const clamped = Math.max(minLeft, Math.min(maxLeft, ratio * trackWidth))
    style = { left: `${clamped.toFixed(1)}px`, transform: 'translateX(-50%)' }
  } else {
    style =
      ratio < 0.18
        ? { left: '0.5rem', transform: 'none' }
        : ratio > 0.82
          ? { right: '0.5rem', left: 'auto', transform: 'none' }
          : { left: `${(ratio * 100).toFixed(2)}%`, transform: 'translateX(-50%)' }
  }

  const timeLabel = formatTime(ms)
  return {
    ms,
    timeLabel,
    chapterTitle,
    caption: chapterTitle ? `${timeLabel} · ${chapterTitle}` : timeLabel,
    tile,
    thumbReady,
    preloadUrl,
    spriteStyle,
    style,
  }
})

function onTimelinePointerMove(event: PointerEvent) {
  if (event.pointerType === 'touch') return
  if (props.desktopMini || props.session.durationMs <= 0) {
    timelineHover.value = null
    return
  }
  const el = timelineRef.value
  if (!el) return
  const rect = el.getBoundingClientRect()
  if (rect.width <= 0) return
  ensureVideoshotRequested()
  const ratio = Math.max(0, Math.min(1, (event.clientX - rect.left) / rect.width))
  timelineHover.value = {
    ms: Math.round(ratio * props.session.durationMs),
    ratio,
  }
}

function onTimelinePointerLeave() {
  timelineHover.value = null
}

function cancelSeek() {
  clearSeekTimers()
  seekDraft.value = null
  seekPhase.value = 'idle'
}

function beginSeek() {
  clearSeekTimers()
  seekPhase.value = 'dragging'
  seekDraft.value = props.session.positionMs
  ensureVideoshotRequested()
  reveal()
}

function previewSeek(event: Event) {
  const value = Number((event.target as HTMLInputElement).value)
  seekDraft.value = value
  if (seekPhase.value === 'idle') seekPhase.value = 'dragging'
  ensureVideoshotRequested()
  reveal()
}

function commitSeek(event: Event) {
  const value = Number((event.target as HTMLInputElement).value)
  clearSeekTimers()
  seekDraft.value = value
  seekEpoch.value = props.epoch
  seekPhase.value = 'pending'
  emit('seek', value)
  reveal()
  // UXO P0-4: Safety fallback so seekPhase can NEVER freeze indefinitely
  seekPendingTimer = setTimeout(() => {
    if (seekPhase.value === 'pending') {
      cancelSeek()
    }
  }, 1200)
}

function onWindowPointerEnd() {
  if (seekPhase.value !== 'dragging') return
  clearTimeout(dragReleaseTimer)
  dragReleaseTimer = setTimeout(() => {
    if (seekPhase.value === 'dragging') {
      cancelSeek()
    }
  }, 80)
}

function detachBoostWindowListeners() {
  if (!boostWindowBound) return
  boostWindowBound = false
  window.removeEventListener('pointerup', onBoostWindowRelease)
  window.removeEventListener('pointercancel', onBoostWindowRelease)
  window.removeEventListener('blur', onBoostWindowAbort)
  if (typeof document !== 'undefined') {
    document.removeEventListener('visibilitychange', onBoostVisibilityChange)
  }
}

function attachBoostWindowListeners() {
  if (boostWindowBound) return
  boostWindowBound = true
  window.addEventListener('pointerup', onBoostWindowRelease)
  window.addEventListener('pointercancel', onBoostWindowRelease)
  window.addEventListener('blur', onBoostWindowAbort)
  if (typeof document !== 'undefined') {
    document.addEventListener('visibilitychange', onBoostVisibilityChange)
  }
}

function isInEdgeGuard(clientX: number, clientY: number, rect?: DOMRect | null): boolean {
  if (typeof window !== 'undefined') {
    if (
      window.innerWidth > GESTURE_EDGE_GUARD_PX * 2
      && (clientX <= GESTURE_EDGE_GUARD_PX || clientX >= window.innerWidth - GESTURE_EDGE_GUARD_PX)
    ) {
      return true
    }
    if (
      window.innerHeight > GESTURE_EDGE_GUARD_PX * 2
      && (clientY <= GESTURE_EDGE_GUARD_PX || clientY >= window.innerHeight - GESTURE_EDGE_GUARD_PX)
    ) {
      return true
    }
  }
  if (rect) {
    if (
      rect.width > GESTURE_EDGE_GUARD_PX * 2
      && (clientX - rect.left <= GESTURE_EDGE_GUARD_PX || rect.right - clientX <= GESTURE_EDGE_GUARD_PX)
    ) {
      return true
    }
    if (
      rect.height > GESTURE_EDGE_GUARD_PX * 2
      && (clientY - rect.top <= GESTURE_EDGE_GUARD_PX || rect.bottom - clientY <= GESTURE_EDGE_GUARD_PX)
    ) {
      return true
    }
  }
  return false
}

function releaseGestureCapture() {
  if (gestureCapturedPointerId === null) return
  const pid = gestureCapturedPointerId
  gestureCapturedPointerId = null
  try {
    stageSurface.value?.releasePointerCapture?.(pid)
  } catch {}
}

function clearGestureHudTimer() {
  clearTimeout(gestureHudTimer)
  gestureHudTimer = undefined
}

function scheduleGestureHudFade() {
  clearGestureHudTimer()
  gestureHudTimer = setTimeout(() => {
    gestureHud.value = null
    gestureHudTimer = undefined
  }, GESTURE_HUD_FADE_MS)
}

function applyGestureUpdate(mode: 'seek' | 'volume' | 'brightness', clientX: number, clientY: number) {
  const start = gestureStart
  if (!start) return
  if (mode === 'seek') {
    const dur = props.session.durationMs
    if (dur <= 0) return
    const dx = clientX - start.x
    const spanMs = Math.min(180_000, Math.max(45_000, Math.round(dur * 0.25)))
    const targetMs = Math.round(Math.max(0, Math.min(dur, start.startPosMs + (dx / start.stageWidth) * spanMs)))
    gestureHud.value = {
      mode: 'seek',
      targetMs,
      deltaMs: targetMs - start.startPosMs,
      durationMs: dur,
      ratio: dur > 0 ? targetMs / dur : 0,
    }
    return
  }
  if (mode === 'volume') {
    const dy = clientY - start.y
    const nextVol = Math.max(0, Math.min(1, start.startVolume - dy / (start.stageHeight * 0.6)))
    const normalized = Math.round(nextVol * 1000) / 1000
    gestureHud.value = {
      mode: 'volume',
      value: normalized,
      percent: Math.round(normalized * 100),
    }
    if (
      lastGestureEmittedVolume < 0
      || Math.abs(normalized - lastGestureEmittedVolume) >= 0.005
      || normalized === 0
      || normalized === 1
    ) {
      lastGestureEmittedVolume = normalized
      emit('volume', normalized)
    }
    return
  }
  const dy = clientY - start.y
  const nextBrightness = Math.max(
    MIN_STAGE_BRIGHTNESS,
    Math.min(1, start.startBrightness - dy / (start.stageHeight * 0.6)),
  )
  stageBrightness.value = nextBrightness
  gestureHud.value = {
    mode: 'brightness',
    value: nextBrightness,
    percent: Math.round(nextBrightness * 100),
  }
}

function finishSlideGesture(commitSeek: boolean, suppressFollowup = true): boolean {
  const activeMode = gestureMode.value
  const wasSlide = activeMode === 'seek' || activeMode === 'volume' || activeMode === 'brightness'
  if (!wasSlide) {
    if (activeMode === 'pending') {
      gestureMode.value = 'idle'
      gestureStart = null
      lastGestureEmittedVolume = -1
    }
    releaseGestureCapture()
    return false
  }
  if (commitSeek && activeMode === 'seek' && gestureHud.value?.mode === 'seek' && typeof gestureHud.value.targetMs === 'number') {
    emit('seek', gestureHud.value.targetMs)
  }
  gestureMode.value = 'idle'
  gestureStart = null
  lastGestureEmittedVolume = -1
  releaseGestureCapture()
  clearTimeout(longPressTimer)
  longPressTimer = undefined
  longPressPointerId = null
  longPressOrigin = null
  detachBoostWindowListeners()
  if (suppressFollowup) {
    suppressClickUntil = Date.now() + 450
    lastTouchTime = Date.now()
    touchStart = null
    lastTouchTapTime = 0
    clearTimeout(tapTimer)
    tapTimer = undefined
  }
  if (commitSeek) {
    scheduleGestureHudFade()
  } else {
    clearGestureHudTimer()
    gestureHud.value = null
  }
  return true
}

function endLongPress(suppressFollowup = true): boolean {
  clearTimeout(longPressTimer)
  longPressTimer = undefined
  longPressPointerId = null
  longPressOrigin = null
  if (gestureMode.value === 'idle' || gestureMode.value === 'boost') {
    detachBoostWindowListeners()
  }
  if (localBoostActive) {
    localBoostActive = false
    if (gestureMode.value === 'boost') {
      gestureMode.value = 'idle'
    }
    if (suppressFollowup) {
      suppressClickUntil = Date.now() + 450
      touchStart = null
      lastTouchTapTime = 0
      clearTimeout(tapTimer)
      tapTimer = undefined
    }
    emit('boost', false)
    return true
  }
  return false
}

function cancelStageGesture(suppressFollowup = true) {
  finishSlideGesture(false, suppressFollowup)
  gestureMode.value = 'idle'
  gestureStart = null
  lastGestureEmittedVolume = -1
  endLongPress(suppressFollowup)
  detachBoostWindowListeners()
  touchStart = null
}

function onBoostWindowRelease(event: PointerEvent) {
  activePointers.delete(event.pointerId)
  if (gestureStart && event.pointerId === gestureStart.pointerId) {
    if (event.type === 'pointerup') {
      const handled = finishSlideGesture(true, true)
      if (handled) return
    } else {
      cancelStageGesture(true)
      return
    }
  }
  if (longPressPointerId === event.pointerId || localBoostActive) {
    endLongPress(true)
  }
}

function onBoostWindowAbort() {
  activePointers.clear()
  cancelStageGesture(true)
}

function onBoostVisibilityChange() {
  if (typeof document !== 'undefined' && document.hidden) {
    activePointers.clear()
    cancelStageGesture(true)
  }
}

function onWindowBlur() {
  if (seekPhase.value !== 'idle') cancelSeek()
  if (
    localBoostActive
    || longPressTimer !== undefined
    || gestureMode.value !== 'idle'
  ) {
    activePointers.clear()
    cancelStageGesture(true)
  }
}

function onStagePointerDown(event: PointerEvent) {
  activePointers.add(event.pointerId)
  if (activePointers.size > 1) {
    cancelStageGesture(true)
    return
  }

  const target = event.target as Element | null
  if (target?.closest('.overlay-controls, .overlay-top, button, input, a, [role="dialog"], .plugin-panel')) {
    return
  }

  const isMouse = event.pointerType === 'mouse'
  const rect = stageSurface.value?.getBoundingClientRect() ?? null

  if (!isMouse) {
    // 28px four-edge system gesture moat (Android edge-back & notification shade)
    if (isInEdgeGuard(event.clientX, event.clientY, rect)) {
      return
    }
    lastTouchTime = Date.now()
    touchStart = { x: event.clientX, y: event.clientY, wasVisible: showControls.value }
  } else if (event.button !== 0) {
    return
  }

  if (sidebar.value || props.desktopMini || props.covered || props.audioFocusMode) {
    return
  }

  if (!isMouse && props.enablePlayerGestures) {
    clearGestureHudTimer()
    const stageWidth =
      rect && rect.width > 0
        ? rect.width
        : typeof window !== 'undefined' && window.innerWidth > 0
          ? window.innerWidth
          : 360
    const stageHeight =
      rect && rect.height > 0
        ? rect.height
        : typeof window !== 'undefined' && window.innerHeight > 0
          ? window.innerHeight
          : 202
    const relX = rect && rect.width > 0 ? Math.max(0, Math.min(1, (event.clientX - rect.left) / rect.width)) : 0.5
    gestureMode.value = 'pending'
    gestureStart = {
      pointerId: event.pointerId,
      x: event.clientX,
      y: event.clientY,
      startPosMs: position.value,
      startVolume: props.volume,
      startBrightness: stageBrightness.value,
      stageWidth,
      stageHeight,
      relX,
    }
    lastGestureEmittedVolume = -1
    attachBoostWindowListeners()
  }

  if (!playing.value) return

  clearTimeout(longPressTimer)
  longPressPointerId = event.pointerId
  longPressOrigin = { x: event.clientX, y: event.clientY }
  attachBoostWindowListeners()
  longPressTimer = setTimeout(() => {
    longPressTimer = undefined
    if (gestureMode.value === 'seek' || gestureMode.value === 'volume' || gestureMode.value === 'brightness') {
      return
    }
    clearTimeout(tapTimer)
    tapTimer = undefined
    touchStart = null
    lastTouchTapTime = 0
    gestureStart = null
    gestureMode.value = 'boost'
    localBoostActive = true
    suppressClickUntil = Date.now() + 450
    emit('boost', true)
  }, LONG_PRESS_DELAY_MS)
}

function onStagePointerMove(event: PointerEvent) {
  if (localBoostActive || gestureMode.value === 'boost') return

  if (event.pointerType === 'mouse') {
    if (longPressOrigin && event.pointerId === longPressPointerId) {
      if (Math.hypot(event.clientX - longPressOrigin.x, event.clientY - longPressOrigin.y) > LONG_PRESS_MOVE_LIMIT_PX) {
        endLongPress(false)
      }
    }
    return
  }

  // Handle touch/pen long-press move cancel when gestures are disabled
  if (!gestureStart || event.pointerId !== gestureStart.pointerId) {
    if (longPressOrigin && event.pointerId === longPressPointerId) {
      if (Math.hypot(event.clientX - longPressOrigin.x, event.clientY - longPressOrigin.y) > LONG_PRESS_MOVE_LIMIT_PX) {
        endLongPress(false)
      }
    }
    return
  }

  if (gestureMode.value === 'pending') {
    const dx = event.clientX - gestureStart.x
    const dy = event.clientY - gestureStart.y
    if (Math.hypot(dx, dy) <= LONG_PRESS_MOVE_LIMIT_PX) return

    // Axis lock threshold reached: immediately cancel long-press & single/double-tap
    clearTimeout(longPressTimer)
    longPressTimer = undefined
    longPressPointerId = null
    longPressOrigin = null
    clearTimeout(tapTimer)
    tapTimer = undefined
    touchStart = null
    lastTouchTapTime = 0

    const absDx = Math.abs(dx)
    const absDy = Math.abs(dy)
    if (absDx >= absDy * GESTURE_AXIS_RATIO && props.session.durationMs > 0) {
      gestureMode.value = 'seek'
      ensureVideoshotRequested()
      try {
        stageSurface.value?.setPointerCapture?.(event.pointerId)
        gestureCapturedPointerId = event.pointerId
      } catch {}
      applyGestureUpdate('seek', event.clientX, event.clientY)
      return
    }
    if (props.fullscreen && absDy >= absDx * GESTURE_AXIS_RATIO) {
      const nextMode: 'brightness' | 'volume' = gestureStart.relX < 0.5 ? 'brightness' : 'volume'
      gestureMode.value = nextMode
      try {
        stageSurface.value?.setPointerCapture?.(event.pointerId)
        gestureCapturedPointerId = event.pointerId
      } catch {}
      applyGestureUpdate(nextMode, event.clientX, event.clientY)
      return
    }

    // Non-fullscreen vertical drag or ambiguous diagonal -> release to native pan-y scroll
    gestureMode.value = 'idle'
    gestureStart = null
    lastGestureEmittedVolume = -1
    detachBoostWindowListeners()
    return
  }

  if (gestureMode.value === 'seek' || gestureMode.value === 'volume' || gestureMode.value === 'brightness') {
    applyGestureUpdate(gestureMode.value, event.clientX, event.clientY)
  }
}

function onStagePointerUp(event: PointerEvent) {
  activePointers.delete(event.pointerId)

  if (
    gestureStart
    && event.pointerId === gestureStart.pointerId
    && (gestureMode.value === 'seek' || gestureMode.value === 'volume' || gestureMode.value === 'brightness')
  ) {
    finishSlideGesture(true, true)
    return
  }

  if (gestureStart && event.pointerId === gestureStart.pointerId && gestureMode.value === 'pending') {
    gestureMode.value = 'idle'
    gestureStart = null
    lastGestureEmittedVolume = -1
  }

  if (longPressPointerId === event.pointerId || localBoostActive) {
    const wasBoosting = endLongPress(true)
    if (wasBoosting) return
  } else if (gestureMode.value === 'idle') {
    detachBoostWindowListeners()
  }

  if (event.pointerType !== 'touch' || !touchStart) return
  const start = touchStart
  touchStart = null
  lastTouchTime = Date.now()

  const moved = Math.hypot(event.clientX - start.x, event.clientY - start.y)
  if (moved > 18) return

  if (sidebar.value) {
    closeSidebar(false)
    return
  }

  const now = Date.now()
  const rect = stageSurface.value?.getBoundingClientRect()
  const relX = rect && rect.width > 0 ? (event.clientX - rect.left) / rect.width : 0.5

  if (now - lastTouchTapTime < 280) {
    clearTimeout(tapTimer)
    tapTimer = undefined
    lastTouchTapTime = 0
    if (relX < 0.34) {
      const target = Math.max(0, position.value - 10_000)
      emit('seek', target)
      flashLocalToast('快退 10s')
      reveal()
      return
    }
    if (relX > 0.66) {
      const maxDur = props.session.durationMs || position.value + 10_000
      const target = Math.min(maxDur, position.value + 10_000)
      emit('seek', target)
      flashLocalToast('快进 10s')
      reveal()
      return
    }
  }

  lastTouchTapTime = now

  if (!start.wasVisible) {
    reveal()
    return
  }

  clearTimeout(tapTimer)
  tapTimer = setTimeout(() => {
    tapTimer = undefined
    if (playing.value && !sidebar.value && !composerFocused.value) {
      visible.value = false
    }
  }, 240)
}

function onStagePointerCancel(event: PointerEvent) {
  if (event.type === 'lostpointercapture' && event.target !== event.currentTarget) {
    return
  }
  activePointers.delete(event.pointerId)
  if (
    (gestureStart && event.pointerId === gestureStart.pointerId)
    || gestureMode.value !== 'idle'
    || longPressPointerId === event.pointerId
    || localBoostActive
  ) {
    cancelStageGesture(true)
  }
  touchStart = null
}

function onStageContextMenu(event: MouseEvent) {
  if (
    localBoostActive
    || longPressTimer !== undefined
    || props.boostActive
    || gestureMode.value === 'seek'
    || gestureMode.value === 'volume'
    || gestureMode.value === 'brightness'
  ) {
    event.preventDefault()
  }
}

function onStageClick() {
  if (Date.now() < suppressClickUntil || Date.now() - lastTouchTime < 450) return
  if (sidebar.value) {
    closeSidebar(false)
    return
  }
  emit('toggle')
  reveal()
}

function onStageDoubleClick() {
  if (Date.now() < suppressClickUntil || Date.now() - lastTouchTime < 450) return
  emit('fullscreen')
}

function handleEscape() {
  if (props.desktopMini) {
    emit('toggleMiniMode')
    return
  }
  if (sidebar.value) {
    if (props.pluginDetail) {
      emit('closePlugin')
      return
    }
    closeSidebar()
    return
  }
  if (props.fullscreen) {
    emit('fullscreen')
  }
}

usePlayerShortcuts({
  active: () => !props.covered && !composerFocused.value && !props.commandPaletteOpen,
  allowDanmaku: () => props.showDanmaku,
  allowSubtitles: () => props.showSubtitles,
  togglePlay: () => {
    emit('toggle')
    reveal()
  },
  seekBy: (deltaMs) => {
    const maxDur = props.session.durationMs || Math.max(0, position.value + deltaMs)
    const next = Math.max(0, Math.min(maxDur, position.value + deltaMs))
    emit('seek', next)
    flashLocalToast(`${deltaMs > 0 ? '快进' : '快退'} ${Math.abs(deltaMs / 1000)}s`)
    reveal()
  },
  seekPercent: (ratio) => {
    if (props.session.durationMs <= 0) return
    const next = Math.round(props.session.durationMs * ratio)
    emit('seek', next)
    flashLocalToast(`跳转 ${Math.round(ratio * 100)}%`)
    reveal()
  },
  adjustVolume: (delta) => {
    emit('adjustVolume', delta)
    reveal()
  },
  toggleMute: () => {
    emit('toggleMute')
    reveal()
  },
  toggleFullscreen: () => {
    emit('fullscreen')
  },
  onEscape: handleEscape,
  stepSpeed: (delta) => {
    emit('stepRate', delta)
    reveal()
  },
  toggleDanmaku: () => {
    emit('toggleDanmaku')
    reveal()
  },
  toggleSubtitles: () => {
    emit('toggleSubtitles')
    reveal()
  },
  setLoopA: () => {
    emit('setLoopA')
    reveal()
  },
  setLoopB: () => {
    emit('setLoopB')
    reveal()
  },
  clearLoop: () => {
    emit('clearLoop')
    reveal()
  },
  nextTrack: () => {
    if (props.canNext) emit('nextTrack')
  },
  prevTrack: () => {
    if (props.canPrev) emit('prevTrack')
  },
  setBoost: (active) => {
    if (active && (!playing.value || sidebar.value || props.desktopMini || props.covered || props.audioFocusMode)) {
      return
    }
    emit('boost', active)
  },
  toggleHelp: () => {
    if (typeof window !== 'undefined') {
      window.dispatchEvent(new CustomEvent('miaomusic:open-shortcuts'))
    }
  },
  captureScreenshot: () => {
    if (props.desktopMini) return
    emit('captureScreenshot')
  },
})

function isInteractiveOrPanelTarget(target: HTMLElement | null): boolean {
  if (!target) return false
  if (['INPUT', 'TEXTAREA', 'SELECT', 'BUTTON', 'A'].includes(target.tagName)) return true
  return Boolean(
    target.closest(
      'button, a[href], [role="switch"], [role="menuitem"], [role="menuitemradio"], [role="option"], [role="radio"], [role="tab"], [contenteditable]:not([contenteditable="false"]), aside.plugin-panel, dialog[open]',
    ),
  )
}

function onPanelKeydown(event: KeyboardEvent) {
  if (event.altKey && (event.key === 'ArrowUp' || event.key === 'ArrowDown')) return
  if (event.key === 'Escape') {
    event.preventDefault()
    event.stopPropagation()
    if (props.pluginDetail) {
      emit('closePlugin')
    } else {
      closeSidebar()
    }
    return
  }
  // UX1-06: Let Space activate focused Hub/panel controls without hijacking VOD pause
  if (event.key === ' ' && !event.metaKey && !event.ctrlKey && !event.altKey) {
    event.stopPropagation()
  }
}

function onKeydown(event: KeyboardEvent) {
  if (event.altKey && (event.key === 'ArrowUp' || event.key === 'ArrowDown')) return
  if (typeof document !== 'undefined' && document.querySelector('dialog[open]')) return
  if (event.key === 'Escape') {
    if (props.desktopMini) {
      event.preventDefault()
      event.stopPropagation()
      emit('toggleMiniMode')
      return
    }
    if (sidebar.value) {
      event.preventDefault()
      event.stopPropagation()
      if (props.pluginDetail) {
        emit('closePlugin')
      } else {
        closeSidebar()
      }
    }
    return
  }
  const target = event.target as HTMLElement | null
  if (isInteractiveOrPanelTarget(target)) {
    if (event.key === ' ' && !event.metaKey && !event.ctrlKey && !event.altKey) {
      event.stopPropagation()
    }
    return
  }
  if (event.key === ' ' && !event.metaKey && !event.ctrlKey && !event.altKey) {
    event.preventDefault()
    emit('toggle')
    reveal()
  }
}

function onWindowMiniShortcut(event: KeyboardEvent) {
  if (props.covered || !props.desktopMiniSupported || event.defaultPrevented) return
  if ((event.ctrlKey || event.metaKey) && event.shiftKey && !event.altKey && event.key.toLowerCase() === 'm') {
    event.preventDefault()
    emit('toggleMiniMode')
  }
}

function onPipPointerEnter() {
  if (!props.desktopMini) return
  pipHovered.value = true
  reveal()
}

function onPipPointerLeave() {
  if (!props.desktopMini) return
  pipHovered.value = false
  scheduleHide()
}

function onPipFocusIn() {
  if (!props.desktopMini) return
  pipFocused.value = true
  clearTimeout(hideTimer)
  visible.value = true
}

function onPipFocusOut(event: FocusEvent) {
  if (!props.desktopMini) return
  const nextTarget = event.relatedTarget as Node | null
  if (nextTarget && root.value?.contains(nextTarget)) return
  pipFocused.value = false
  scheduleHide()
}

const removeBack = registerBackHandler(() => {
  if (!sidebar.value) return false
  if (sidebar.value === 'plugins' && props.pluginDetail) {
    emit('closePlugin')
    return true
  }
  if (sidebarFromHub.value && sidebar.value !== 'hub') {
    returnToHub()
    return true
  }
  closeSidebar()
  return true
})

watch([playing, sidebar, () => props.playbackBuffering, () => props.playbackError, composerFocused], () => {
  if (showControls.value) scheduleHide()
})

watch(
  () => `${props.session.sessionId}::${props.session.videoId}::${props.session.partId}`,
  () => {
    cancelSeek()
    endLongPress(false)
    timelineHover.value = null
    requestedVideoshotKey = ''
    loadedSheets.value = {}
    failedSheets.value = {}
  },
)

watch(
  [playing, sidebar, () => props.covered, () => props.desktopMini, () => props.audioFocusMode],
  ([isPlaying, panelOpen, isCovered, isMini, isAudioFocus]) => {
    if (!isPlaying || panelOpen || isCovered || isMini || isAudioFocus) {
      const ended = endLongPress(false)
      if (!ended && props.boostActive) {
        emit('boost', false)
      }
    }
  },
)
watch(() => props.playbackError, (error) => {
  if (error) cancelSeek()
})

// UXO P0-4: Immediately settle pending seek when epoch changes (even to a distant external timestamp!)
watch(
  () => [props.epoch, props.session.positionMs] as const,
  ([epoch, pos]) => {
    if (seekPhase.value !== 'pending' || seekDraft.value === null) return
    if (epoch !== seekEpoch.value) {
      cancelSeek()
      return
    }
    if (Math.abs(pos - seekDraft.value) <= 1000) {
      cancelSeek()
    }
  },
)

watch(
  () => props.desktopMini,
  (mini) => {
    if (mini) {
      if (sidebar.value) closeSidebar(false)
      reveal()
    } else {
      pipHovered.value = false
      pipFocused.value = false
    }
  },
)

watch(
  () => props.pluginDetail,
  (detail, was) => {
    if (detail) {
      sidebar.value = 'plugins'
      pluginScroll = panel.value?.scrollTop ?? 0
    } else if (was && sidebar.value === 'plugins') {
      void nextTick(() => {
        if (panel.value) panel.value.scrollTop = pluginScroll
      })
    }
  },
  { immediate: true },
)

watch(
  () => props.covered,
  (isCovered) => {
    if (isCovered) {
      composerFocused.value = false
      if (sidebar.value) closeSidebar(false)
    }
  },
)

watch(
  () => [props.showDanmaku, props.showSubtitles] as const,
  ([dm, sub]) => {
    if (!dm && sidebar.value === 'danmaku') sidebar.value = 'hub'
    if (!sub && sidebar.value === 'subtitles') sidebar.value = 'hub'
  },
)

let resizeObserver: ResizeObserver | undefined
onMounted(() => {
  if (root.value) {
    syncStageGeometry()
    if (typeof ResizeObserver !== 'undefined') {
      resizeObserver = new ResizeObserver((entries) => {
        const entry = entries[0]
        const rect = root.value?.getBoundingClientRect()
        if (entry) {
          containerHeight.value = entry.contentRect.height
          containerWidth.value = entry.contentRect.width
        } else if (rect) {
          containerHeight.value = rect.height
          containerWidth.value = rect.width
        }
        syncEmbeddedStageBottom(rect)
      })
      resizeObserver.observe(root.value)
    }
  }
  window.addEventListener('resize', syncStageGeometry)
  window.addEventListener('pointerup', onWindowPointerEnd)
  window.addEventListener('pointercancel', onWindowPointerEnd)
  window.addEventListener('blur', onWindowBlur)
  window.addEventListener('keydown', onWindowMiniShortcut)
  scheduleHide()
})

watch(
  () => props.fullscreen,
  () => {
    void nextTick(() => {
      syncStageGeometry()
    })
  },
)

watch(
  () => Boolean(sidebar.value || props.covered || props.desktopMini || props.audioFocusMode),
  (blocked) => {
    if (blocked && gestureMode.value !== 'idle') {
      cancelStageGesture(false)
    }
  },
)

onBeforeUnmount(() => {
  resizeObserver?.disconnect()
  window.removeEventListener('resize', syncStageGeometry)
  window.removeEventListener('pointerup', onWindowPointerEnd)
  window.removeEventListener('pointercancel', onWindowPointerEnd)
  window.removeEventListener('blur', onWindowBlur)
  window.removeEventListener('keydown', onWindowMiniShortcut)
  clearTimeout(hideTimer)
  clearTimeout(tapTimer)
  clearTimeout(localToastTimer)
  clearGestureHudTimer()
  cancelStageGesture(false)
  activePointers.clear()
  clearSeekTimers()
  removeBack()
})
</script>

<template>
  <section
    ref="root"
    class="player-page"
    :class="{
      embedded,
      'is-fullscreen': fullscreen,
      'is-desktop-mini': desktopMini,
      'has-sidebar': !!sidebar && !desktopMini && !useBottomSheet,
      'has-split-panel': hasSplitPanel,
      'controls-hidden': !showControls,
      'is-boosting': boostActive,
    }"
    :data-media-key="session.videoId"
    data-media-kind="player"
    :inert="covered"
    tabindex="0"
    aria-label="视频播放器"
    @pointermove="reveal"
    @pointerenter="onPipPointerEnter"
    @pointerleave="onPipPointerLeave"
    @focusin="onPipFocusIn"
    @focusout="onPipFocusOut"
    @keydown="onKeydown"
  >
    <div class="player-stage-column">
    <div
      ref="stageSurface"
      class="stage-surface"
      @pointerdown="onStagePointerDown"
      @pointermove="onStagePointerMove"
      @pointerup="onStagePointerUp"
      @pointercancel="onStagePointerCancel"
      @lostpointercapture.self="onStagePointerCancel"
      @contextmenu="onStageContextMenu"
      @click="onStageClick"
      @dblclick="onStageDoubleClick"
    >
      <WebVideoSurface
        :poster-url="posterUrl"
        :epoch="epoch"
        :output-generation="outputGeneration"
        :session-key="sessionKey"
        :fullscreen="fullscreen"
        :width="videoWidth"
        :height="videoHeight"
        :aspect-ratio="aspectRatio"
        :mirror-horizontal="mirrorHorizontal"
        :audio-only="audioOnly || Boolean(streamInfo?.audioOnly)"
        @error="emit('error', $event)"
      />
      <DanmakuOverlay
        v-if="showDanmaku && danmakuSettings && !audioFocusMode"
        :items="danmakuItems"
        :latest-sent="latestSentDanmaku"
        :position-ms="position"
        :settings="danmakuSettings"
        :playing="playing && !playbackBuffering"
        :rate="rate"
        :background-hidden="backgroundHidden"
      />
      <AudioFocusStage
        :active="audioFocusMode"
        :background-hidden="backgroundHidden"
        :playing="playing && !playbackBuffering"
        :title="session.title"
        :author-name="session.authorName"
        :poster-url="posterUrl"
        :active-cue-text="showSubtitles ? activeSubtitleText : ''"
        :secondary-cue-text="showSubtitles ? activeSecondarySubtitleText : ''"
        :loop-active="loopActive"
        :sleep-label="sleepFormattedRemaining || null"
        :vocal-active="vocalActive"
        @exit="emit('setAudioFocus', false)"
      />
      <SubtitleOverlay
        v-if="showSubtitles"
        :text="activeSubtitleText"
        :secondary-text="activeSecondarySubtitleText"
        :visible="!audioFocusMode && !(Boolean(sidebar) && !fullscreen)"
        :buffering="playbackBuffering"
        :show-controls="showControls"
        :composer-inline-visible="false"
        :compact="desktopMini"
      />
      <div
        v-if="stageBrightness < 0.999 && !audioFocusMode"
        class="stage-brightness-dimmer"
        data-testid="stage-brightness-dimmer"
        :style="{ opacity: stageDimmerOpacity.toFixed(3) }"
        aria-hidden="true"
      />
    </div>

    <div
      v-if="desktopMini"
      class="pip-top"
      :inert="!showControls"
      @pointerdown.stop="reveal"
    >
      <span class="pip-title" :title="session.title">{{ session.title }}</span>
      <button
        type="button"
        class="pip-button"
        aria-label="还原主窗口"
        title="还原主窗口 (Esc)"
        @click="emit('toggleMiniMode')"
      >
        <Maximize2 />
      </button>
    </div>

    <div
      v-if="showTopOverlay"
      class="overlay-top"
      :class="{ 'is-minimal': !showTopHeader }"
      :inert="!showControls"
      @pointerdown.stop="reveal"
    >
      <template v-if="showTopHeader">
        <button type="button" class="player-button" aria-label="返回" @click="emit('back')">
          <ArrowLeft aria-hidden="true" />
        </button>
        <span class="top-title">{{ session.title }}</span>
      </template>
      <div v-else class="spacer" />

      <div v-if="loopA !== null || sleepFormattedRemaining || desktopMiniSupported" class="top-actions">
        <div
          v-if="loopA !== null"
          class="ab-stage-pill"
          :class="{ 'is-fullscreen-pill': fullscreen }"
        >
          <button
            type="button"
            class="ab-pill-main"
            aria-label="管理区间循环"
            @click="openSidebar('loop', $event.currentTarget as HTMLElement)"
          >
            <span class="pill-full">
              {{
                loopB !== null
                  ? `A-B ${loopRangeLabel}${loopCount > 0 ? ` · ×${loopCount}` : ''}`
                  : `A ${formatTime(loopA)} – …`
              }}
            </span>
            <span class="pill-short">
              {{ loopB !== null ? (loopCount > 0 ? `A-B · ×${loopCount}` : 'A-B') : 'A' }}
            </span>
          </button>
          <button
            type="button"
            class="ab-pill-clear"
            aria-label="清除 A-B 循环"
            @click.stop="emit('clearLoop')"
          >
            <X />
          </button>
        </div>

        <button
          v-if="sleepFormattedRemaining"
          type="button"
          class="top-pill"
          aria-label="管理定时关闭"
          @click="openSidebar('sleep', $event.currentTarget as HTMLElement)"
        >
          <Clock class="pill-icon" aria-hidden="true" />
          <span class="pill-full">{{ sleepFormattedRemaining }}</span>
          <span class="pill-short">{{ sleepMode === 'end-of-track' ? '终' : sleepFormattedRemaining }}</span>
        </button>

        <button
          v-if="desktopMiniSupported"
          type="button"
          class="player-button pip-trigger-btn"
          aria-label="小窗置顶"
          title="小窗置顶 (Ctrl+Shift+M)"
          @click="emit('toggleMiniMode')"
        >
          <PictureInPicture2 />
        </button>
      </div>
    </div>

    <Transition name="fade">
      <div
        v-if="boostActive"
        class="fast-forward-pill"
        data-testid="boost-pill"
        role="status"
        aria-live="polite"
      >
        <span class="ff-chevrons" aria-hidden="true">▸▸</span>
        <span>2.0× 快进中</span>
      </div>
    </Transition>

    <Transition name="fade">
      <div
        v-if="gestureHud && !boostActive"
        class="gesture-hud"
        :class="{
          'is-seek': gestureHud.mode === 'seek',
          'has-thumb': gestureHud.mode === 'seek' && Boolean(gestureSeekPreview?.thumbReady),
          'is-meter': gestureHud.mode === 'volume' || gestureHud.mode === 'brightness',
          'is-volume': gestureHud.mode === 'volume',
          'is-brightness': gestureHud.mode === 'brightness',
        }"
        :data-gesture-mode="gestureHud.mode"
        data-testid="gesture-hud"
        role="status"
        aria-live="polite"
      >
        <template v-if="gestureHud.mode === 'seek' && gestureSeekPreview">
          <img
            v-if="gestureSeekPreview.preloadUrl"
            class="scrub-preload-img"
            :src="gestureSeekPreview.preloadUrl"
            alt=""
            aria-hidden="true"
            @load="markSheetLoaded(gestureSeekPreview.preloadUrl)"
            @error="markSheetFailed(gestureSeekPreview.preloadUrl)"
          />
          <template v-if="gestureSeekPreview.thumbReady && gestureSeekPreview.tile">
            <div class="gesture-seek-thumb" data-testid="gesture-seek-thumb" aria-hidden="true">
              <img
                class="gesture-seek-sprite"
                :src="gestureSeekPreview.tile.sheetUrl"
                :style="gestureSeekPreview.spriteStyle"
                alt=""
                @error="markSheetFailed(gestureSeekPreview.tile.sheetUrl)"
              />
            </div>
            <div class="gesture-seek-meta">
              <span class="gesture-seek-time">
                <strong class="gesture-seek-current">{{ gestureSeekPreview.targetLabel }}</strong>
                <span class="gesture-seek-total"> / {{ gestureSeekPreview.durationLabel }}</span>
              </span>
              <span class="gesture-seek-delta">{{ gestureSeekPreview.deltaLabel }}</span>
            </div>
          </template>
          <template v-else>
            <div class="gesture-seek-compact-delta">{{ gestureSeekPreview.deltaLabel }}</div>
            <div class="gesture-seek-compact-time">
              <strong class="gesture-seek-current">{{ gestureSeekPreview.targetLabel }}</strong>
              <span class="gesture-seek-total"> / {{ gestureSeekPreview.durationLabel }}</span>
            </div>
            <div class="gesture-seek-bar" aria-hidden="true">
              <span
                class="gesture-seek-bar-fill"
                :style="{ '--meter-ratio': gestureSeekPreview.ratio.toFixed(4) }"
              />
            </div>
          </template>
        </template>

        <template v-else-if="gestureHud.mode === 'volume' || gestureHud.mode === 'brightness'">
          <Sun v-if="gestureHud.mode === 'brightness'" class="gesture-meter-icon" aria-hidden="true" />
          <VolumeX v-else-if="(gestureHud.percent ?? 0) === 0" class="gesture-meter-icon" aria-hidden="true" />
          <Volume2 v-else class="gesture-meter-icon" aria-hidden="true" />
          <div class="gesture-meter-track" aria-hidden="true">
            <span
              class="gesture-meter-fill"
              :style="{ '--meter-ratio': (gestureHud.value ?? 0).toFixed(4) }"
            />
          </div>
          <span class="gesture-meter-value">{{ gestureHud.percent ?? 0 }}%</span>
        </template>
      </div>
    </Transition>

    <Transition name="fade">
      <div v-if="activeHudToast" class="hud-toast" role="status" aria-live="polite">
        {{ activeHudToast }}
      </div>
    </Transition>

    <Transition name="fade">
      <div
        v-if="playbackBuffering && !playbackError"
        class="playback-wait"
        role="status"
        :aria-label="waitReason || '正在加载'"
      >
        <span class="player-spinner" aria-hidden="true" />
        <span v-if="waitReason">{{ waitReason }}</span>
      </div>
    </Transition>

    <button
      v-if="!playing && !playbackError && !playbackBuffering && !sidebar"
      class="center-play"
      aria-label="播放"
      @click.stop="emit('toggle')"
    >
      <Play />
    </button>

    <div v-if="playbackError" class="playback-error" role="alert">
      <p>{{ playbackError }}</p>
      <button v-if="playbackFailed" @click="emit('retry')">重试</button>
    </div>

    <Transition name="fade">
      <div
        v-if="!desktopMini && autoNextTarget && autoNextSeconds > 0"
        class="auto-next-pill"
        role="status"
        @pointerdown.stop
      >
        <span class="auto-next-label">即将播放：{{ autoNextTarget.title }} ({{ autoNextSeconds }}s)</span>
        <button type="button" class="pill-btn primary" @click="emit('confirmAutoNext')">立即播放</button>
        <button type="button" class="pill-btn" @click="emit('cancelAutoNext')">取消</button>
      </div>
    </Transition>

    <div
      v-if="desktopMini"
      class="pip-controls"
      :inert="!showControls"
      @pointerdown.stop="reveal"
    >
      <div
        class="timeline pip-timeline"
        :style="{ '--played': `${progress}%`, '--buffered': `${bufferedPercent}%` }"
      >
        <div class="timeline-track" aria-hidden="true">
          <div v-if="bufferedPercent > 0" class="timeline-buffered" />
          <div class="timeline-fill" />
        </div>
        <input
          type="range"
          min="0"
          :max="session.durationMs"
          step="1000"
          :value="position"
          aria-label="播放进度"
          :aria-valuetext="`${currentTimeLabel} / ${session.durationLabel}`"
          @pointerdown="beginSeek"
          @pointercancel="cancelSeek"
          @input="previewSeek"
          @change="commitSeek"
          @keydown.stop
        />
      </div>
      <div class="pip-row">
        <button
          type="button"
          class="pip-button"
          :aria-label="playing ? '暂停' : '播放'"
          @click="emit('toggle')"
        >
          <Pause v-if="playing" />
          <Play v-else />
        </button>
        <button
          v-if="canNext"
          type="button"
          class="pip-button"
          aria-label="下一个"
          @click="emit('nextTrack')"
        >
          <SkipForward />
        </button>
        <span class="pip-time">{{ currentTimeLabel }} / {{ session.durationLabel }}</span>
        <div class="spacer" />
        <button
          type="button"
          class="pip-button"
          :aria-label="volume === 0 ? '取消静音' : '静音'"
          @click="emit('toggleMute')"
        >
          <VolumeX v-if="volume === 0" />
          <Volume2 v-else />
        </button>
      </div>
    </div>

    <div v-else class="overlay-controls" :inert="!showControls">
      <div
        ref="timelineRef"
        class="timeline"
        :style="{ '--played': `${progress}%`, '--buffered': `${bufferedPercent}%` }"
        @pointerdown.stop="reveal"
        @pointermove="onTimelinePointerMove"
        @pointerleave="onTimelinePointerLeave"
      >
        <div
          v-if="scrubPreview"
          class="timeline-scrub-preview"
          :class="{ 'has-thumb': scrubPreview.thumbReady }"
          data-testid="timeline-scrub-preview"
          :style="scrubPreview.style"
          aria-hidden="true"
        >
          <img
            v-if="scrubPreview.preloadUrl"
            class="scrub-sheet-preload"
            :src="scrubPreview.preloadUrl"
            alt=""
            @load="markSheetLoaded(scrubPreview.preloadUrl)"
            @error="markSheetFailed(scrubPreview.preloadUrl)"
          />
          <div v-if="scrubPreview.thumbReady && scrubPreview.tile" class="scrub-thumb-frame" data-testid="scrub-thumb-frame">
            <img
              class="scrub-thumb-sprite"
              :src="scrubPreview.tile.sheetUrl"
              :style="scrubPreview.spriteStyle"
              alt=""
              @error="markSheetFailed(scrubPreview.tile.sheetUrl)"
            />
          </div>
          <span
            class="scrub-preview-caption"
            :data-testid="scrubPreview.chapterTitle ? 'timeline-chapter-preview' : 'timeline-time-preview'"
          >{{ scrubPreview.caption }}</span>
        </div>
        <div class="timeline-track" aria-hidden="true">
          <div v-if="bufferedPercent > 0" class="timeline-buffered" />
          <div class="timeline-fill" />
          <span
            v-for="(tick, idx) in chapterTicks"
            :key="`${tick.fromMs}-${idx}`"
            class="timeline-chapter-tick"
            data-testid="timeline-chapter-tick"
            :style="{ left: `${tick.percent}%` }"
          />
          <div
            v-if="loopAPercent !== null && loopBPercent !== null"
            class="timeline-loop-range"
            :style="{ left: `${loopAPercent}%`, width: `${Math.max(0.5, loopBPercent - loopAPercent)}%` }"
          />
          <span
            v-if="loopAPercent !== null"
            class="timeline-marker marker-a"
            :style="{ left: `${loopAPercent}%` }"
          >A</span>
          <span
            v-if="loopBPercent !== null"
            class="timeline-marker marker-b"
            :style="{ left: `${loopBPercent}%` }"
          >B</span>
        </div>
        <input
          type="range"
          min="0"
          :max="session.durationMs"
          step="1000"
          :value="position"
          aria-label="播放进度"
          :aria-valuetext="`${currentTimeLabel} / ${session.durationLabel}`"
          @pointerdown="beginSeek"
          @pointercancel="cancelSeek"
          @input="previewSeek"
          @change="commitSeek"
          @keydown.stop
        />
      </div>

      <div class="control-row" @pointerdown.stop="reveal">
        <button
          v-if="canPrev"
          type="button"
          class="player-button track-nav"
          aria-label="上一个"
          @click="emit('prevTrack')"
        >
          <SkipBack />
        </button>

        <button
          type="button"
          class="player-button"
          :aria-label="playing ? '暂停' : '播放'"
          @click="emit('toggle')"
        >
          <Pause v-if="playing" />
          <Play v-else />
        </button>

        <button
          v-if="canNext"
          type="button"
          class="player-button track-nav"
          aria-label="下一个"
          @click="emit('nextTrack')"
        >
          <SkipForward />
        </button>

        <span class="time">
          {{ currentTimeLabel }}<span class="total-time"> / {{ session.durationLabel }}</span>
        </span>

        <div class="spacer" />

        <div class="volume">
          <button
            type="button"
            class="player-button"
            :aria-label="volume ? '静音' : '取消静音'"
            @click="emit('toggleMute')"
          >
            <VolumeX v-if="!volume" />
            <Volume2 v-else />
          </button>
          <input
            type="range"
            min="0"
            max="1"
            step="0.05"
            :value="volume"
            :style="{ '--vol': `${Math.round(volume * 100)}%` }"
            aria-label="音量"
            @input="emit('volume', Number(($event.target as HTMLInputElement).value))"
            @keydown.stop
          />
        </div>

        <button
          v-if="showDanmaku"
          type="button"
          class="player-button danmaku-toggle"
          :class="{ 'is-off': !resolvedDanmakuSettings.enabled }"
          aria-label="开关弹幕"
          :aria-pressed="resolvedDanmakuSettings.enabled"
          @click="emit('toggleDanmaku')"
        >
          <MessageSquare v-if="resolvedDanmakuSettings.enabled" />
          <MessageSquareOff v-else />
        </button>

        <button
          v-if="showSubtitles"
          type="button"
          class="player-button cc-btn"
          :class="{ 'is-active': ccButtonActive }"
          aria-label="开关字幕"
          :aria-pressed="ccButtonActive"
          @click="emit('toggleSubtitles')"
        >
          <Captions />
        </button>

        <button
          ref="pluginButton"
          type="button"
          class="player-button hub-trigger"
          :class="{ 'is-active': hasActivePracticeTool }"
          aria-label="播放器设置"
          :aria-expanded="sidebar !== null"
          @click="openSidebar('hub', pluginButton)"
        >
          <MoreHorizontal />
        </button>

        <button
          type="button"
          class="player-button"
          :aria-label="fullscreen ? '退出全屏' : '全屏'"
          @click="emit('fullscreen')"
        >
          <Minimize2 v-if="fullscreen" />
          <Maximize2 v-else />
        </button>
      </div>
    </div>
    </div>

    <Teleport to="body" :disabled="!useBottomSheet">
      <Transition name="fade">
        <div
          v-if="sidebar && !desktopMini"
          class="sidebar-dismiss"
          :class="{ 'is-sheet-backdrop': useBottomSheet }"
          aria-hidden="true"
          @click="closeSidebar()"
        />
      </Transition>

      <Transition :name="useBottomSheet ? 'sheet-motion' : 'panel'">
        <aside
          v-if="sidebar && !desktopMini"
          ref="panel"
          class="plugin-panel"
          :class="{ 'is-sheet': useBottomSheet, 'is-embedded-sheet': useBottomSheet && !fullscreen, 'is-batch-panel': sidebar === 'download' && isBatchDownload }"
          :style="useBottomSheet && !fullscreen && embeddedStageBottomPx > 0 ? { '--embedded-stage-bottom': `${Math.ceil(embeddedStageBottomPx)}px` } : undefined"
          :data-scroll-surface="sidebar === 'download' && isBatchDownload ? undefined : 'y'"
          role="dialog"
          :aria-label="title"
          @pointerdown.stop
          @keydown="onPanelKeydown"
        >
          <div v-if="useBottomSheet" class="sheet-handle" aria-hidden="true" />

          <header class="plugin-header">
            <div class="plugin-header-left">
              <button
                v-if="sidebar !== 'hub' && (sidebarFromHub || (sidebar === 'plugins' && pluginDetail))"
                type="button"
                class="player-button hub-back-btn"
                aria-label="返回设置列表"
                @click="returnToHub"
              >
                <ArrowLeft />
              </button>
              <h2>{{ title }}</h2>
            </div>
            <button
              type="button"
              class="player-button"
              aria-label="关闭插件"
              @click="closeSidebar()"
            >
              <X />
            </button>
          </header>

          <div v-if="sidebar === 'hub'" class="hub-list">
            <div class="hub-group">
              <p class="hub-group-label">音效与插件</p>
              <div class="hub-card">
                <button
                  type="button"
                  class="hub-row"
                  aria-label="插件列表"
                  @click="openSidebar('plugins', undefined, true)"
                >
                  <span>音效与音频插件</span>
                  <span class="hub-meta">
                    {{ activePluginCount > 0 ? `已启用 ${activePluginCount} 项` : '未启用' }}
                  </span>
                  <ChevronRight />
                </button>
              </div>
            </div>

            <div class="hub-group">
              <p class="hub-group-label">扩展与工具</p>
              <div class="hub-card">
                <div class="hub-row hub-switch-row">
                  <span>纯听省电模式</span>
                  <UiSwitch
                    :model-value="audioFocusMode"
                    aria-label="纯听省电模式"
                    @update:model-value="emit('setAudioFocus', $event)"
                  />
                </div>
                <button
                  v-if="showSubtitles"
                  type="button"
                  class="hub-row"
                  aria-label="字幕"
                  @click="openSidebar('subtitles', undefined, true)"
                >
                  <span>字幕</span>
                  <span class="hub-meta">{{ subtitleHubMeta }}</span>
                  <ChevronRight />
                </button>
                <button
                  type="button"
                  class="hub-row"
                  aria-label="区间循环"
                  @click="openSidebar('loop', undefined, true)"
                >
                  <span>区间循环与书签</span>
                  <span class="hub-meta">
                    {{ loopActive ? loopRangeLabel : bookmarks.length ? `${bookmarks.length} 个书签` : '未设置' }}
                  </span>
                  <ChevronRight />
                </button>
                <button
                  type="button"
                  class="hub-row"
                  aria-label="定时关闭"
                  @click="openSidebar('sleep', undefined, true)"
                >
                  <span>定时关闭</span>
                  <span class="hub-meta">{{ sleepFormattedRemaining || '关闭' }}</span>
                  <ChevronRight />
                </button>
              </div>
            </div>

            <div class="hub-group">
              <p class="hub-group-label">播放与弹幕</p>
              <div class="hub-card">
                <div class="hub-volume">
                  <div class="hub-volume-header">
                    <span>音量</span>
                    <span class="hub-meta">{{ volumeLabel }}</span>
                  </div>
                  <UiSlider
                    :model-value="volume"
                    :min="0"
                    :max="1"
                    :step="0.05"
                    aria-label="音量调节"
                    @input="emit('volume', $event)"
                    @change="emit('volume', $event)"
                  />
                </div>
                <button
                  v-if="showDanmaku"
                  type="button"
                  class="hub-row"
                  aria-label="弹幕设置"
                  @click="openSidebar('danmaku', undefined, true)"
                >
                  <span>弹幕设置与发送</span>
                  <span class="hub-meta">
                    {{ resolvedDanmakuSettings.enabled ? `已开 · ${effectiveDanmakuCount}` : '已关' }}
                  </span>
                  <ChevronRight />
                </button>
                <button
                  type="button"
                  class="hub-row"
                  aria-label="播放队列"
                  @click="openSidebar('queue', undefined, true)"
                >
                  <span>{{ showVideoChapters && chapters.length > 0 && !season ? '章节与队列' : season ? '合集与队列' : '播放队列与分 P' }}</span>
                  <span class="hub-meta">
                    {{ queueHubMeta }}
                  </span>
                  <ChevronRight />
                </button>
                <button
                  type="button"
                  class="hub-row"
                  aria-label="分辨率"
                  :disabled="qualityPending || !videoQualities?.length"
                  @click="openSidebar('quality', undefined, true)"
                >
                  <span>画质</span>
                  <span class="hub-meta">{{ session.qualityLabel }}</span>
                  <ChevronRight />
                </button>
                <button
                  type="button"
                  class="hub-row"
                  aria-label="音轨质量"
                  :disabled="qualityPending || !audioQualities?.length"
                  @click="openSidebar('audio', undefined, true)"
                >
                  <span>音质</span>
                  <span class="hub-meta">{{ activeAudioQualityLabel }}</span>
                  <ChevronRight />
                </button>
                <button
                  type="button"
                  class="hub-row"
                  aria-label="播放速度"
                  @click="openSidebar('speed', undefined, true)"
                >
                  <span>倍速</span>
                  <span class="hub-meta">{{ playbackRateLabel }}</span>
                  <ChevronRight />
                </button>
                <button
                  type="button"
                  class="hub-row"
                  aria-label="截取当前画面"
                  data-testid="hub-screenshot-btn"
                  @click="triggerHubScreenshot"
                >
                  <span>截取当前画面</span>
                  <span class="hub-meta hub-key-hint">S</span>
                  <ChevronRight />
                </button>
                <button
                  type="button"
                  class="hub-row"
                  aria-label="画面设置"
                  data-testid="hub-display-btn"
                  @click="openSidebar('display', undefined, true)"
                >
                  <span>画面设置</span>
                  <span class="hub-meta">{{ displayHubMeta }}</span>
                  <ChevronRight />
                </button>
                <button
                  type="button"
                  class="hub-row"
                  aria-label="缓存到本地"
                  data-testid="hub-download-btn"
                  :disabled="downloadPending"
                  @click="openSidebar('download', undefined, true)"
                >
                  <span>缓存到本地</span>
                  <span class="hub-meta">{{ downloadPending ? '添加中' : '视频 / 音频' }}</span>
                  <ChevronRight />
                </button>
                <button
                  type="button"
                  class="hub-row"
                  aria-label="媒体信息"
                  data-testid="hub-media-info"
                  @click="openSidebar('info', undefined, true)"
                >
                  <span>媒体信息</span>
                  <span class="hub-meta">{{ streamInfo?.offline ? '本地缓存' : streamInfo?.audioQuality === 30251 ? 'Hi-Res FLAC' : session.qualityLabel }}</span>
                  <ChevronRight />
                </button>
              </div>
            </div>
          </div>

          <div v-else-if="sidebar === 'plugins'" class="plugin-content" :class="{ 'is-detail': pluginDetail }">
            <Transition name="content-motion">
              <div v-show="!pluginDetail" ref="pluginList" :inert="pluginDetail" :aria-hidden="pluginDetail">
                <slot name="plugins" />
              </div>
            </Transition>
            <Transition name="content-motion">
              <div v-if="pluginDetail" class="plugin-detail">
                <slot name="plugin-detail" />
              </div>
            </Transition>
          </div>

          <div v-else-if="sidebar === 'subtitles' && showSubtitles" class="subtitles-panel">
            <slot name="subtitles">
              <SubtitleLyricsPanel
                compact
                controlled
                :video-id="session.videoId"
                :part-id="session.partId"
                :show-subtitles="showSubtitles"
                :position-ms="position"
                :duration-ms="session.durationMs"
                :loop-a="loopA"
                :loop-b="loopB"
                :subtitle-tracks="subtitleTracks"
                :subtitle-cues="subtitleCues"
                :subtitle-active-track-id="subtitleActiveTrackId"
                :subtitle-status="subtitleStatus"
                :subtitle-cues-status="subtitleCuesStatus"
                :subtitle-need-login="subtitleNeedLogin"
                :subtitle-enabled="subtitleEnabled"
                :subtitle-error="subtitleError"
                :active-cue-index-prop="activeCueIndex"
                :subtitle-secondary-track-id="subtitleSecondaryTrackId"
                :subtitle-secondary-cues="subtitleSecondaryCues"
                :subtitle-secondary-cues-status="subtitleSecondaryCuesStatus"
                :subtitle-offset-ms="subtitleOffsetMs"
                :video-title="session.title"
                :author-name="session.authorName"
                :has-local-lyrics="hasLocalLyrics"
                :local-lyrics-error="localLyricsError"
                @select-track="emit('selectSubtitleTrack', $event)"
                @select-secondary-track="emit('selectSecondarySubtitleTrack', $event)"
                @step-offset="emit('stepSubtitleOffset', $event)"
                @reset-offset="emit('resetSubtitleOffset')"
                @import-local-lyrics="emit('importLocalLyrics')"
                @export-lrc="emit('exportLrc')"
                @remove-local-lyrics="emit('removeLocalLyrics')"
                @retry="emit('retrySubtitles')"
                @go-login="emit('login')"
                @seek="emit('seek', $event)"
                @toggle-cue-loop="emit('toggleCueLoop', $event)"
              />
            </slot>
          </div>

          <SleepTimerPanel
            v-else-if="sidebar === 'sleep'"
            :mode="sleepMode"
            :preset="sleepPreset"
            :formatted-remaining="sleepFormattedRemaining"
            :fading="sleepFading"
            :queue-length="queueItems.length"
            @select="emit('selectSleepPreset', $event)"
          />

          <DanmakuPanel
            v-else-if="sidebar === 'danmaku' && showDanmaku"
            :model-value="resolvedDanmakuSettings"
            :count="effectiveDanmakuCount"
            :show-composer="true"
            :authenticated="authenticated"
            :sending="danmakuSending"
            :error="danmakuError"
            :restore-draft="danmakuRestoreDraft"
            @update:model-value="emit('updateDanmaku', $event)"
            @send-danmaku="emit('sendDanmaku', $event)"
            @composer-focus-change="onComposerFocusChange"
            @login="emit('login')"
          />

          <LoopPanel
            v-else-if="sidebar === 'loop'"
            :loop-a="loopA"
            :loop-b="loopB"
            :loop-count="loopCount"
            :position-ms="position"
            :duration-ms="session.durationMs"
            :rate="rate"
            :bookmarks="bookmarks"
            :bookmarks-loading="bookmarksLoading"
            :bookmark-saving="bookmarkSaving"
            :bookmark-error="bookmarkError"
            @set-a="emit('setLoopA')"
            @set-b="emit('setLoopB')"
            @clear="emit('clearLoop')"
            @nudge-a="emit('nudgeLoopA', $event)"
            @nudge-b="emit('nudgeLoopB', $event)"
            @rate="emit('rate', $event)"
            @save-bookmark="emit('saveBookmark', $event)"
            @apply-bookmark="emit('applyBookmark', $event)"
            @remove-bookmark="emit('removeBookmark', $event)"
          />

          <PlayerQueuePanel
            v-else-if="sidebar === 'queue'"
            :season="season"
            :active-video-id="session.videoId"
            :parts="parts"
            :active-part-id="session.partId"
            :queue-items="queueItems"
            :current-queue-index="currentQueueIndex"
            :play-mode="playMode"
            :auto-next="autoNext"
            :show-video-chapters="showVideoChapters"
            :chapters="chapters"
            :position-ms="position"
            :duration-ms="session.durationMs"
            :loop-a="loopA"
            :loop-b="loopB"
            @select-part="emit('selectPart', $event)"
            @select-season-episode="emit('selectSeasonEpisode', $event)"
            @enqueue-season="emit('enqueueSeason', $event)"
            @select-queue-item="emit('selectQueueItem', $event)"
            @remove-queue-item="emit('removeQueueItem', $event)"
            @cycle-play-mode="emit('cyclePlayMode')"
            @toggle-auto-next="emit('toggleAutoNext', $event)"
            @clear-queue="emit('clearQueue')"
            @move-queue-item="(from: number, to: number) => emit('moveQueueItem', from, to)"
            @seek="emit('seek', $event)"
            @toggle-chapter-loop="emit('toggleChapterLoop', $event)"
          />

          <MediaInfoPanel
            v-else-if="sidebar === 'info'"
            :stream-info="streamInfo"
            :audio-focus-mode="audioFocusMode"
            :active-plugin-names="activePluginNames"
            :quality-label="session.qualityLabel"
            :audio-quality-label="activeAudioQualityLabel"
          />

          <div
            v-else-if="sidebar === 'display'"
            class="display-settings-panel"
            data-testid="display-settings-panel"
          >
            <div class="display-block">
              <p class="display-section-label">画面比例</p>
              <div class="aspect-ratio-bar" role="radiogroup" aria-label="画面比例">
                <button
                  v-for="opt in ASPECT_RATIO_OPTIONS"
                  :key="opt.value"
                  type="button"
                  role="radio"
                  class="aspect-ratio-option"
                  :class="{ 'is-active': aspectRatio === opt.value }"
                  :aria-checked="aspectRatio === opt.value"
                  data-testid="aspect-ratio-option"
                  @click="emit('aspectRatio', opt.value)"
                >
                  {{ opt.label }}
                </button>
              </div>
            </div>

            <label class="display-switch-row">
              <span class="display-switch-label">
                <span>水平镜像</span>
                <small class="display-hint">仅翻转视频画面，不倒置弹幕与字幕</small>
              </span>
              <UiSwitch
                :model-value="mirrorHorizontal"
                aria-label="水平镜像"
                data-testid="mirror-horizontal-switch"
                @update:model-value="emit('mirrorHorizontal', $event)"
              />
            </label>
          </div>

          <div
            v-else-if="sidebar === 'download' && !isBatchDownload"
            class="download-panel"
            data-testid="download-panel"
          >
            <div class="display-block">
              <p class="display-section-label">选择清晰度</p>
              <div class="download-quality-list" role="radiogroup" aria-label="缓存画质">
                <button
                  v-for="q in downloadQualityOptions"
                  :key="q.value"
                  type="button"
                  role="radio"
                  class="download-quality-option"
                  :class="{ 'is-active': selectedDownloadQuality === q.value }"
                  :aria-checked="selectedDownloadQuality === q.value"
                  @click="selectedDownloadQuality = q.value"
                >
                  {{ q.label }}
                </button>
              </div>
            </div>

            <div class="download-actions">
              <button
                type="button"
                class="download-action-btn is-primary"
                :disabled="downloadPending"
                data-testid="download-video-btn"
                @click="triggerOfflineDownload('video')"
              >
                缓存完整视频
              </button>
              <button
                type="button"
                class="download-action-btn"
                :disabled="downloadPending"
                data-testid="download-audio-btn"
                @click="triggerOfflineDownload('audio')"
              >
                仅缓存音频
              </button>
            </div>
          </div>

          <div
            v-else-if="sidebar === 'download'"
            class="download-panel is-batch"
            data-testid="download-panel"
            data-batch="true"
          >
            <div class="batch-dl-head">
              <div class="aspect-ratio-bar" role="radiogroup" aria-label="缓存模式">
                <button
                  type="button"
                  role="radio"
                  class="aspect-ratio-option"
                  :class="{ 'is-active': batchDownloadMode === 'video' }"
                  :aria-checked="batchDownloadMode === 'video'"
                  data-testid="batch-dl-mode-video"
                  @click="batchDownloadMode = 'video'"
                >
                  视频
                </button>
                <button
                  type="button"
                  role="radio"
                  class="aspect-ratio-option"
                  :class="{ 'is-active': batchDownloadMode === 'audio' }"
                  :aria-checked="batchDownloadMode === 'audio'"
                  data-testid="batch-dl-mode-audio"
                  @click="batchDownloadMode = 'audio'"
                >
                  仅音频
                </button>
              </div>

              <div v-if="batchDownloadMode === 'video'" class="download-quality-list" role="radiogroup" aria-label="缓存画质">
                <button
                  v-for="q in downloadQualityOptions"
                  :key="q.value"
                  type="button"
                  role="radio"
                  class="download-quality-option"
                  :class="{ 'is-active': selectedDownloadQuality === q.value }"
                  :aria-checked="selectedDownloadQuality === q.value"
                  @click="selectedDownloadQuality = q.value"
                >
                  {{ q.label }}
                </button>
              </div>

              <div class="batch-dl-toolbar">
                <button
                  type="button"
                  class="batch-dl-select-all"
                  :disabled="selectableBatchCandidates.length === 0 || downloadPending"
                  data-testid="batch-dl-select-all"
                  @click="toggleSelectAllBatch"
                >
                  {{ allSelectableBatchSelected ? '取消全选' : '全选未缓存' }}
                </button>
                <span class="batch-dl-counter" data-testid="batch-dl-counter">
                  已选 {{ selectedBatchCount }} / {{ MAX_BATCH_DOWNLOAD }}
                </span>
              </div>
            </div>

            <div class="batch-dl-list" role="group" aria-label="选择要缓存的分集" data-scroll-surface="y" data-testid="batch-dl-list">
              <button
                v-for="item in resolvedDownloadCandidates"
                :key="item.key"
                type="button"
                role="checkbox"
                class="batch-dl-item"
                :class="{
                  'is-selected': (item.status === 'none' || item.status === 'failed') && selectedBatchKeys.has(item.key),
                  'is-disabled': item.status === 'completed' || item.status === 'active',
                }"
                :aria-checked="(item.status === 'none' || item.status === 'failed') && selectedBatchKeys.has(item.key)"
                :disabled="item.status === 'completed' || item.status === 'active' || downloadPending"
                data-testid="batch-dl-item"
                :data-item-key="item.key"
                :data-status="item.status"
                @click="toggleBatchItem(item)"
              >
                <span
                  class="batch-dl-checkbox"
                  :class="{ 'is-checked': (item.status === 'none' || item.status === 'failed') && selectedBatchKeys.has(item.key) }"
                  aria-hidden="true"
                >
                  <Check
                    v-if="(item.status === 'none' || item.status === 'failed') && selectedBatchKeys.has(item.key)"
                    class="batch-dl-check-icon"
                  />
                </span>
                <span class="batch-dl-title">{{ item.displayTitle }}</span>
                <span v-if="item.status === 'completed'" class="batch-dl-badge is-completed">已缓存</span>
                <span v-else-if="item.status === 'active'" class="batch-dl-badge is-active">下载中</span>
                <span v-else class="batch-dl-duration">{{ formatTime(item.durationMs) }}</span>
              </button>
            </div>

            <div class="batch-dl-footer">
              <button
                type="button"
                class="download-action-btn is-primary"
                :disabled="selectedBatchCount === 0 || downloadPending"
                data-testid="batch-dl-submit"
                @click="submitBatchDownload"
              >
                {{ downloadPending ? '正在加入队列…' : `开始缓存 (${selectedBatchCount})` }}
              </button>
              <p v-if="batchFooterNotice" class="batch-dl-notice" role="status" data-testid="batch-dl-notice">
                {{ batchFooterNotice }}
              </p>
            </div>
          </div>

          <div v-else class="player-options" role="listbox" :aria-label="title">
            <button
              v-for="item in sidebar === 'quality'
                ? videoQualities
                : sidebar === 'audio'
                  ? audioQualities
                  : playbackRates.map(value => ({ value, label: `${value}×` }))"
              :key="item.value"
              class="player-option"
              role="option"
              :aria-selected="
                sidebar === 'quality'
                  ? item.value === session.quality
                  : sidebar === 'audio'
                    ? item.value === audioQuality
                    : item.label === playbackRateLabel
              "
              @click="
                sidebar === 'quality'
                  ? emit('quality', item.value)
                  : sidebar === 'audio'
                    ? emit('audioQuality', item.value)
                    : emit('rate', item.value)
              "
            >
              <span>{{ item.label }}</span>
              <Check
                v-if="
                  sidebar === 'quality'
                    ? item.value === session.quality
                    : sidebar === 'audio'
                      ? item.value === audioQuality
                      : item.label === playbackRateLabel
                "
              />
            </button>
          </div>
        </aside>
      </Transition>
    </Teleport>

  </section>
</template>

<style scoped>
.player-page {
  position: fixed;
  inset: 0;
  width: 100%;
  height: 100dvh;
  overflow: clip;
  outline: none;
  color: #F2F3F5;
  background: #0B0C0F;
}

.player-page.embedded {
  position: absolute;
  height: 100%;
}

.player-stage-column {
  position: relative;
  width: 100%;
  height: 100%;
  min-width: 0;
  min-height: 0;
  container: player / size;
  overflow: clip;
}

.stage-surface {
  position: absolute;
  inset: 0;
  touch-action: pan-y;
}

.player-page.is-fullscreen .stage-surface {
  touch-action: none;
}

.stage-brightness-dimmer {
  position: absolute;
  inset: 0;
  z-index: 2;
  background: #000000;
  pointer-events: none;
  will-change: opacity;
}

.controls-hidden .stage-surface {
  cursor: none;
}

.overlay-top,
.overlay-controls {
  position: absolute;
  left: 0;
  right: 0;
  z-index: 3;
  transition: opacity var(--motion-duration) var(--motion-easing);
}

.overlay-controls {
  z-index: 6;
}

.controls-hidden .overlay-top,
.controls-hidden .overlay-controls,
.controls-hidden .overlay-controls > .timeline,
.controls-hidden .overlay-controls > .control-row {
  opacity: 0;
  pointer-events: none;
}

.overlay-top {
  top: 0;
  display: flex;
  align-items: center;
  gap: 0.5rem;
  padding: 0.75rem 1rem 2rem;
  background: linear-gradient(to bottom, rgba(10, 11, 14, 0.78) 0%, rgba(10, 11, 14, 0.24) 65%, transparent 100%);
}

/* Embedded stage without title header: zero rectangular gray corner gradient! */
.overlay-top.is-minimal {
  padding: 0.65rem 0.75rem;
  background: none;
  pointer-events: none;
}

.overlay-top.is-minimal .top-actions {
  pointer-events: auto;
}

.top-title {
  flex: 1;
  min-width: 0;
  font-size: var(--text-body, 0.875rem);
  font-weight: 500;
  color: rgba(242, 243, 245, 0.92);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.top-actions {
  display: flex;
  align-items: center;
  gap: 0.5rem;
  flex-shrink: 0;
}

.top-pill {
  display: inline-flex;
  align-items: center;
  gap: 0.35rem;
  min-height: 2.25rem;
  padding: 0.25rem 0.75rem;
  border: 1px solid rgba(255, 255, 255, 0.14);
  border-radius: var(--radius-pill, 999px);
  background: rgba(14, 15, 18, 0.66);
  color: #F2F3F5;
  font: inherit;
  font-size: var(--text-micro, 0.75rem);
  font-weight: 500;
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
  cursor: pointer;
  transition: background var(--motion-duration) var(--motion-easing), border-color var(--motion-duration) var(--motion-easing);
}

.top-pill:hover {
  background: rgba(14, 15, 18, 0.84);
  border-color: rgba(255, 255, 255, 0.26);
}

.pill-icon {
  width: 0.85rem;
  height: 0.85rem;
  flex-shrink: 0;
}

.pill-short {
  display: none;
}

.overlay-controls {
  bottom: 0;
  padding: 2.75rem 1.125rem max(0.625rem, env(safe-area-inset-bottom));
  background: linear-gradient(to top, rgba(10, 11, 14, 0.84) 0%, rgba(10, 11, 14, 0.38) 55%, transparent 100%);
  pointer-events: none;
}

.overlay-controls > .timeline,
.overlay-controls > .control-row {
  pointer-events: auto;
}

.timeline {
  position: relative;
  display: grid;
  align-items: center;
  height: 2.25rem;
  margin-bottom: -0.25rem;
}

.timeline-track {
  position: relative;
  height: 3px;
  border-radius: var(--radius-pill, 999px);
  background: rgba(255, 255, 255, 0.22);
  transition: height 0.14s var(--motion-easing);
}

.timeline:hover .timeline-track,
.timeline:focus-within .timeline-track {
  height: 5px;
}

.timeline-buffered {
  position: absolute;
  inset: 0 auto 0 0;
  width: var(--buffered);
  border-radius: var(--radius-pill, 999px);
  background: rgba(255, 255, 255, 0.34);
}

.timeline-fill {
  position: relative;
  width: var(--played);
  height: 100%;
  border-radius: var(--radius-pill, 999px);
  background: #F2F3F5;
}

.timeline-chapter-tick {
  position: absolute;
  top: 50%;
  width: 1.5px;
  height: 0.45rem;
  border-radius: 1px;
  transform: translate(-50%, -50%);
  background: rgba(14, 15, 18, 0.72);
  pointer-events: none;
}

.timeline-scrub-preview {
  position: absolute;
  bottom: calc(100% + 0.5rem);
  z-index: 4;
  display: grid;
  justify-items: center;
  gap: 0.3rem;
  max-width: min(14rem, 78%);
  padding: 0.25rem 0.65rem;
  border: 1px solid rgba(255, 255, 255, 0.16);
  border-radius: var(--radius-sm, 10px);
  background: rgba(18, 19, 24, 0.94);
  color: #F2F3F5;
  font-size: var(--text-micro, 0.75rem);
  font-weight: 500;
  font-variant-numeric: tabular-nums;
  line-height: 1.35;
  box-shadow: var(--shadow-lg);
  pointer-events: none;
}

.timeline-scrub-preview.has-thumb {
  padding: 0.25rem;
  max-width: none;
}

.scrub-sheet-preload {
  position: absolute;
  width: 1px;
  height: 1px;
  opacity: 0;
  pointer-events: none;
}

.scrub-thumb-frame {
  position: relative;
  width: 160px;
  height: 90px;
  overflow: hidden;
  border-radius: 7px;
  background: #0B0C0F;
}

.scrub-thumb-sprite {
  display: block;
  max-width: none;
  height: auto;
  will-change: transform;
}

.scrub-preview-caption {
  max-width: 10rem;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
  padding: 0 0.25rem 0.1rem;
}

@media (max-width: 600px) {
  .scrub-thumb-frame {
    width: 128px;
    height: 72px;
  }

  .scrub-preview-caption {
    max-width: 8rem;
  }
}

.timeline-loop-range {
  position: absolute;
  top: -1px;
  bottom: -1px;
  border-radius: var(--radius-pill, 999px);
  background: rgba(237, 238, 240, 0.68);
}

.timeline-marker {
  position: absolute;
  top: -1.2rem;
  transform: translateX(-50%);
  padding: 0 0.3rem;
  border-radius: 4px;
  background: #EDEEF0;
  color: #0E0F12;
  font-size: 0.65rem;
  font-weight: 700;
  line-height: 1.35;
  pointer-events: none;
}

.timeline input {
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
  margin: 0;
  appearance: none;
  background: transparent;
  cursor: pointer;
}

.timeline input::-webkit-slider-runnable-track {
  height: 4px;
  background: transparent;
}

.timeline input::-webkit-slider-thumb {
  appearance: none;
  width: 0.75rem;
  height: 0.75rem;
  margin-top: -0.25rem;
  border: 0;
  border-radius: 50%;
  background: #FFFFFF;
  box-shadow: 0 1px 4px rgba(0, 0, 0, 0.48);
  opacity: 0;
  transform: scale(0.85);
  transition: opacity 0.14s var(--motion-easing), transform 0.14s var(--motion-easing);
}

.timeline:hover input::-webkit-slider-thumb,
.timeline input:focus-visible::-webkit-slider-thumb {
  opacity: 1;
  transform: scale(1);
}

.timeline input::-moz-range-track {
  height: 4px;
  background: transparent;
}

.timeline input::-moz-range-thumb {
  width: 0.75rem;
  height: 0.75rem;
  border: 0;
  border-radius: 50%;
  background: #FFFFFF;
  box-shadow: 0 1px 4px rgba(0, 0, 0, 0.48);
}

.control-row {
  display: flex;
  align-items: center;
  gap: 0.2rem;
  min-width: 0;
}

.spacer {
  flex: 1;
  min-width: 0;
}

.time {
  flex-shrink: 0;
  margin: 0 0.4rem;
  font-size: var(--text-micro, 0.75rem);
  font-weight: 500;
  color: rgba(242, 243, 245, 0.88);
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}

.total-time {
  color: rgba(242, 243, 245, 0.62);
}

.volume {
  display: flex;
  align-items: center;
  gap: 0.25rem;
  padding-right: 0.35rem;
}

.volume input {
  -webkit-appearance: none;
  appearance: none;
  width: 4.5rem;
  height: 1.5rem;
  margin: 0;
  background: transparent;
  cursor: pointer;
}

.volume input::-webkit-slider-runnable-track {
  height: 3px;
  border-radius: var(--radius-pill, 999px);
  background: linear-gradient(
    to right,
    #F2F3F5 var(--vol, 100%),
    rgba(255, 255, 255, 0.24) var(--vol, 100%)
  );
}

.volume input::-webkit-slider-thumb {
  -webkit-appearance: none;
  width: 0.6875rem;
  height: 0.6875rem;
  margin-top: -0.25rem;
  border: 0;
  border-radius: 50%;
  background: #F2F3F5;
  box-shadow: 0 1px 3px rgba(0, 0, 0, 0.45);
}

.volume input::-moz-range-track {
  height: 3px;
  border-radius: var(--radius-pill, 999px);
  background: rgba(255, 255, 255, 0.24);
}

.volume input::-moz-range-progress {
  height: 3px;
  border-radius: var(--radius-pill, 999px);
  background: #F2F3F5;
}

.volume input::-moz-range-thumb {
  width: 0.6875rem;
  height: 0.6875rem;
  border: 0;
  border-radius: 50%;
  background: #F2F3F5;
  box-shadow: 0 1px 3px rgba(0, 0, 0, 0.45);
}

.player-button {
  position: relative;
  display: inline-flex;
  justify-content: center;
  align-items: center;
  flex-shrink: 0;
  min-width: 2.375rem;
  min-height: 2.375rem;
  padding: 0 0.45rem;
  border: 0;
  border-radius: var(--radius-pill, 999px);
  background: transparent;
  color: #F2F3F5;
  font: inherit;
  cursor: pointer;
  transition:
    background var(--motion-duration) var(--motion-easing),
    opacity var(--motion-duration) var(--motion-easing),
    transform var(--motion-duration) var(--motion-easing);
}

.player-button:hover {
  background: rgba(255, 255, 255, 0.14);
}

.player-button:active:not(:disabled) {
  transform: scale(0.94);
  opacity: 0.84;
}

.player-button:disabled {
  opacity: 0.42;
  cursor: default;
}

.player-button svg {
  display: block;
  width: 1.125rem;
  height: 1.125rem;
  flex-shrink: 0;
}

.danmaku-toggle.is-off {
  opacity: 0.58;
}

.cc-btn {
  opacity: 0.72;
}

.cc-btn.is-active {
  opacity: 1;
}

.cc-btn.is-active::after {
  content: '';
  position: absolute;
  left: 32%;
  right: 32%;
  bottom: 0.3rem;
  height: 2px;
  border-radius: var(--radius-pill, 999px);
  background: #F2F3F5;
}

.hub-trigger.is-active::after {
  content: '';
  position: absolute;
  top: 0.45rem;
  right: 0.45rem;
  width: 5px;
  height: 5px;
  border-radius: 50%;
  background: var(--accent, #FB7299);
}

.player-button:focus-visible,
.player-option:focus-visible,
.pill-btn:focus-visible,
.top-pill:focus-visible,
.hub-row:focus-visible,
.track-chip:focus-visible,
.cue-seek-btn:focus-visible,
.cue-loop-btn:focus-visible,
.aspect-ratio-option:focus-visible,
.download-quality-option:focus-visible,
.download-action-btn:focus-visible,
.batch-dl-select-all:focus-visible,
.batch-dl-item:focus-visible {
  outline: 2px solid rgba(255, 255, 255, 0.78);
  outline-offset: 2px;
}

.center-play {
  position: absolute;
  inset: 0;
  z-index: 3;
  margin: auto;
  width: 3.75rem;
  height: 3.75rem;
  display: grid;
  place-items: center;
  border: 1px solid rgba(255, 255, 255, 0.16);
  border-radius: 50%;
  background: rgba(14, 15, 18, 0.68);
  color: #F2F3F5;
  box-shadow: var(--shadow-md);
  cursor: pointer;
  transition: background var(--motion-duration) var(--motion-easing), transform var(--motion-duration) var(--motion-easing);
}

.center-play:hover {
  background: rgba(14, 15, 18, 0.86);
  transform: scale(1.04);
}

.center-play:active {
  transform: scale(0.96);
}

.center-play svg {
  width: 1.5rem;
  height: 1.5rem;
  transform: translateX(1px);
}

.player-page.is-boosting .overlay-top,
.player-page.is-boosting .hud-toast {
  opacity: 0;
  pointer-events: none;
}

.fast-forward-pill {
  position: absolute;
  top: max(0.85rem, env(safe-area-inset-top));
  left: 50%;
  z-index: 5;
  display: inline-flex;
  align-items: center;
  gap: 0.35rem;
  transform: translateX(-50%);
  padding: 0.35rem 0.85rem;
  border: 1px solid rgba(255, 255, 255, 0.14);
  border-radius: var(--radius-pill, 999px);
  background: rgba(18, 19, 24, 0.88);
  color: #F2F3F5;
  font-size: var(--text-meta, 0.8125rem);
  font-weight: 550;
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
  box-shadow: var(--shadow-md);
  pointer-events: none;
}

.ff-chevrons {
  letter-spacing: -0.05em;
  animation: ff-pulse 0.9s ease-in-out infinite;
}

@keyframes ff-pulse {
  0%, 100% { opacity: 0.55; }
  50% { opacity: 1; }
}

@media (prefers-reduced-motion: reduce) {
  .ff-chevrons {
    animation: none;
    opacity: 0.9;
  }
}

.hud-toast {
  position: absolute;
  top: max(1rem, env(safe-area-inset-top));
  left: 50%;
  z-index: 4;
  transform: translateX(-50%);
  max-width: calc(100% - 1.5rem);
  overflow: hidden;
  text-overflow: ellipsis;
  padding: 0.35rem 0.9rem;
  border: 1px solid rgba(255, 255, 255, 0.14);
  border-radius: var(--radius-pill, 999px);
  background: rgba(18, 19, 24, 0.88);
  color: #F2F3F5;
  font-size: var(--text-meta, 0.8125rem);
  font-weight: 500;
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
  box-shadow: var(--shadow-md);
  pointer-events: none;
}

.player-page.has-sidebar .hud-toast {
  left: calc((100% - min(22rem, 88%)) / 2);
  max-width: calc(100% - min(22rem, 88%) - 1rem);
}

/* Cinema Touch Gesture HUD Capsule (z-index: 5, opaque dark surface with zero blur filter) */
.gesture-hud {
  position: absolute;
  top: clamp(3.5rem, 30%, 40%);
  left: 50%;
  z-index: 5;
  transform: translate(-50%, -50%);
  border: 1px solid rgba(255, 255, 255, 0.12);
  border-radius: var(--radius-md, 12px);
  background: rgba(22, 23, 28, 0.88);
  color: #F2F3F5;
  box-shadow: 0 12px 32px rgba(0, 0, 0, 0.48), 0 2px 6px rgba(0, 0, 0, 0.32);
  font-variant-numeric: tabular-nums;
  pointer-events: none;
  user-select: none;
  will-change: opacity;
}

.player-page.has-sidebar .gesture-hud {
  left: calc((100% - min(22rem, 88%)) / 2);
  max-width: calc(100% - min(22rem, 88%) - 1rem);
}

.gesture-hud.is-seek {
  display: flex;
  flex-direction: column;
  align-items: center;
  min-width: 10.5rem;
  padding: 0.6rem 1rem;
  gap: 0.2rem;
}

.gesture-hud.is-seek.has-thumb {
  align-items: stretch;
  min-width: auto;
  padding: 6px;
  gap: 0;
}

.gesture-seek-thumb {
  position: relative;
  width: 160px;
  height: 90px;
  border-radius: 8px;
  overflow: hidden;
  background: #0B0C0F;
  box-shadow: inset 0 0 0 1px rgba(255, 255, 255, 0.08);
}

.gesture-seek-sprite {
  display: block;
  pointer-events: none;
  will-change: transform;
}

.gesture-seek-meta {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: 0.75rem;
  padding: 0.45rem 0.4rem 0.2rem;
  white-space: nowrap;
}

.gesture-seek-time {
  font-size: 0.75rem;
}

.gesture-seek-current {
  font-size: 0.8125rem;
  font-weight: 600;
  color: #F2F3F5;
}

.gesture-seek-total {
  font-size: 0.75rem;
  font-weight: 500;
  color: rgba(242, 243, 245, 0.62);
}

.gesture-seek-delta {
  font-size: 0.75rem;
  font-weight: 600;
  color: rgba(242, 243, 245, 0.88);
}

.gesture-seek-compact-delta {
  font-size: 0.9375rem;
  font-weight: 650;
  line-height: 1.25;
  color: #F2F3F5;
}

.gesture-seek-compact-time {
  font-size: 0.75rem;
  font-weight: 500;
  color: rgba(242, 243, 245, 0.68);
  white-space: nowrap;
}

.gesture-seek-bar {
  width: 100%;
  height: 3px;
  margin-top: 0.35rem;
  border-radius: 999px;
  background: rgba(255, 255, 255, 0.16);
  overflow: hidden;
}

.gesture-seek-bar-fill {
  display: block;
  width: 100%;
  height: 100%;
  border-radius: 999px;
  background: #EDEEF0;
  transform-origin: left center;
  transform: scaleX(var(--meter-ratio, 0));
  will-change: transform;
}

.gesture-hud.is-meter {
  display: inline-flex;
  align-items: center;
  gap: 0.65rem;
  min-width: 11.25rem;
  height: 2.75rem;
  padding: 0 0.9rem;
}

.gesture-meter-icon {
  width: 1rem;
  height: 1rem;
  flex-shrink: 0;
  color: #F2F3F5;
}

.gesture-meter-track {
  flex: 1 1 auto;
  min-width: 5.5rem;
  height: 4px;
  border-radius: 999px;
  background: rgba(255, 255, 255, 0.18);
  overflow: hidden;
}

.gesture-meter-fill {
  display: block;
  width: 100%;
  height: 100%;
  border-radius: 999px;
  background: #EDEEF0;
  transform-origin: left center;
  transform: scaleX(var(--meter-ratio, 0));
  will-change: transform;
}

.gesture-meter-value {
  min-width: 2.4rem;
  text-align: right;
  font-size: 0.78rem;
  font-weight: 600;
  color: #F2F3F5;
}

.playback-wait,
.playback-error {
  position: absolute;
  inset: 0;
  z-index: 4;
  display: grid;
  place-content: center;
  justify-items: center;
  gap: 0.85rem;
  text-align: center;
  font-size: var(--text-body, 0.875rem);
}

.playback-wait {
  color: rgba(242, 243, 245, 0.84);
  pointer-events: none;
}

.playback-error {
  padding: 1.5rem;
  background: rgba(14, 15, 18, 0.84);
}

.playback-error p {
  margin: 0;
}

.playback-error button {
  min-height: 2.375rem;
  padding: 0 1.125rem;
  border: 0;
  border-radius: var(--radius-pill, 999px);
  background: #EDEEF0;
  color: #0E0F12;
  font: inherit;
  font-size: var(--text-meta, 0.8125rem);
  font-weight: 550;
  cursor: pointer;
}

.playback-error button:hover {
  background: #DCDFE4;
}

.player-spinner {
  width: 1.5rem;
  height: 1.5rem;
  border: 2px solid rgba(242, 243, 245, 0.82);
  border-right-color: transparent;
  border-radius: 50%;
  animation: player-spin var(--motion-loading-duration, 0.9s) linear infinite;
}

.auto-next-pill {
  position: absolute;
  right: 1.125rem;
  bottom: 5.5rem;
  z-index: 6;
  display: flex;
  align-items: center;
  gap: 0.5rem;
  max-width: calc(100% - 2.25rem);
  padding: 0.5rem 0.65rem 0.5rem 0.9rem;
  border: 1px solid rgba(255, 255, 255, 0.14);
  border-radius: var(--radius-md, 12px);
  background: rgba(22, 23, 28, 0.95);
  color: #F2F3F5;
  font-size: var(--text-meta, 0.8125rem);
  box-shadow: var(--shadow-lg);
}

.auto-next-label {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-variant-numeric: tabular-nums;
}

.pill-btn {
  flex-shrink: 0;
  min-height: 2.125rem;
  padding: 0 0.8rem;
  border: 1px solid rgba(255, 255, 255, 0.16);
  border-radius: var(--radius-pill, 999px);
  background: rgba(255, 255, 255, 0.08);
  color: #F2F3F5;
  font: inherit;
  font-size: var(--text-micro, 0.75rem);
  font-weight: 500;
  cursor: pointer;
  transition: background var(--motion-duration) var(--motion-easing), opacity var(--motion-duration) var(--motion-easing);
}

.pill-btn:hover {
  background: rgba(255, 255, 255, 0.16);
}

.pill-btn.primary {
  background: #EDEEF0;
  border-color: transparent;
  color: #0E0F12;
  font-weight: 550;
}

.pill-btn.primary:hover {
  background: #DCDFE4;
}

.sidebar-dismiss {
  position: absolute;
  inset: 0;
  z-index: 5;
  background: transparent;
}

.sidebar-dismiss.is-sheet-backdrop {
  position: fixed;
  z-index: 1199;
  background: rgba(7, 8, 10, 0.62);
}

/* Obsidian Dark Player Sidebar — complete v3 dark token ladder isolated from app Light mode */
.plugin-panel {
  position: absolute;
  top: 0;
  right: 0;
  bottom: 0;
  z-index: 7;
  width: min(22rem, 88%);
  overflow-y: auto;
  overflow-x: clip;
  padding: 1rem 1.125rem 1.25rem;
  border-left: 1px solid rgba(255, 255, 255, 0.08);
  background: rgba(17, 19, 24, 0.96);
  color-scheme: dark;
  color: #F2F3F5;
  --bg-canvas: #0E0F12;
  --surface-1: #16171C;
  --surface-2: #1F2128;
  --surface-3: #272932;
  --surface-hover: #242630;
  --border-subtle: rgba(255, 255, 255, 0.07);
  --border-strong: rgba(255, 255, 255, 0.14);
  --border-inner: rgba(255, 255, 255, 0.08);
  --ink: #F2F3F5;
  --ink-secondary: #B4B8C2;
  --muted: #9498A3;
  --ink-tertiary: #878C99;
  --cta-bg: #EDEEF0;
  --cta-hover: #DCDFE4;
  --cta-ink: #0E0F12;
  --focus: #A5ACB8;
  --accent: #FB7299;
  --accent-ink: #FB7299;
  --accent-soft: rgba(251, 114, 153, 0.13);
  --accent-border: rgba(251, 114, 153, 0.28);
  --danger: #F07A74;
  --danger-soft: rgba(240, 122, 116, 0.13);
  --shadow-sm: 0 1px 2px rgba(0, 0, 0, 0.28);
  --shadow-md: 0 8px 24px rgba(0, 0, 0, 0.44);
  --shadow-lg: 0 20px 48px rgba(0, 0, 0, 0.58);
  --surface: #16171C;
  --soft: #1F2128;
  --line: rgba(255, 255, 255, 0.07);
  --error: #F07A74;
}

/* Phone Inline Bottom Sheet via Teleport to body */
.plugin-panel.is-sheet {
  position: fixed;
  top: auto;
  left: 0;
  right: 0;
  bottom: 0;
  z-index: 1200;
  width: 100%;
  max-width: 100%;
  max-height: 74dvh;
  border-left: 0;
  border-top: 1px solid rgba(255, 255, 255, 0.12);
  border-radius: var(--radius-lg, 16px) var(--radius-lg, 16px) 0 0;
  padding: 0.65rem 1rem max(1.25rem, env(safe-area-inset-bottom));
  box-shadow: var(--shadow-lg);
}

.plugin-panel.is-sheet.is-embedded-sheet {
  max-height: min(62dvh, calc(100dvh - var(--embedded-stage-bottom, 18.5rem)));
}

.sheet-handle {
  width: 2.25rem;
  height: 4px;
  margin: 0 auto 0.65rem;
  border-radius: var(--radius-pill, 999px);
  background: rgba(255, 255, 255, 0.24);
}

.plugin-panel.is-batch-panel {
  display: flex;
  flex-direction: column;
  overflow: clip;
  max-height: 100%;
  padding: 0.75rem 1rem 0.85rem;
}

.plugin-panel.is-sheet.is-batch-panel {
  height: min(74dvh, 34rem);
  max-height: 78dvh;
  padding: 0.5rem 0.9rem max(0.75rem, env(safe-area-inset-bottom));
}

.plugin-panel.is-sheet.is-embedded-sheet.is-batch-panel {
  height: min(62dvh, calc(100dvh - var(--embedded-stage-bottom, 18.5rem)));
  max-height: min(62dvh, calc(100dvh - var(--embedded-stage-bottom, 18.5rem)));
}

.plugin-panel.is-batch-panel .sheet-handle {
  flex-shrink: 0;
  margin-bottom: 0.4rem;
}

.plugin-panel.is-batch-panel .plugin-header {
  flex-shrink: 0;
  margin-bottom: 0.5rem;
}

.plugin-header {
  display: flex;
  justify-content: space-between;
  align-items: center;
  gap: 0.5rem;
  margin-bottom: 0.875rem;
}

.plugin-header-left {
  display: flex;
  align-items: center;
  gap: 0.25rem;
  min-width: 0;
}

.plugin-header h2 {
  font-size: var(--text-section, 0.9375rem);
  font-weight: 600;
  margin: 0;
  color: var(--ink);
}

.hub-back-btn {
  margin-left: -0.4rem;
}

.plugin-header .player-button {
  margin-right: -0.4rem;
}

.hub-list {
  display: grid;
  gap: 0.875rem;
}

.hub-group {
  display: grid;
  gap: 0.375rem;
}

.hub-group-label {
  margin: 0;
  padding: 0 0.25rem;
  font-size: var(--text-micro, 0.75rem);
  font-weight: 500;
  letter-spacing: 0.02em;
  color: var(--muted);
}

.hub-card {
  display: grid;
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-md, 12px);
  background: var(--surface-2);
  overflow: clip;
}

.hub-volume {
  position: relative;
  display: grid;
  gap: 0.15rem;
  padding: 0.625rem 0.875rem 0.5rem;
}

.hub-volume-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  font-size: var(--text-meta, 0.8125rem);
  color: var(--ink);
}

.hub-row {
  position: relative;
  display: flex;
  align-items: center;
  gap: 0.55rem;
  width: 100%;
  min-height: 2.875rem;
  padding: 0.45rem 0.75rem 0.45rem 0.875rem;
  border: 0;
  background: transparent;
  color: var(--ink);
  font: inherit;
  font-size: var(--text-meta, 0.8125rem);
  text-align: left;
  cursor: pointer;
  transition: background var(--motion-duration) var(--motion-easing);
}

.hub-card > * + *::before {
  content: '';
  position: absolute;
  top: 0;
  left: 0.875rem;
  right: 0;
  height: 1px;
  background: var(--border-subtle);
  pointer-events: none;
}

.hub-row:hover:not(:disabled) {
  background: var(--surface-hover);
}

.hub-switch-row {
  justify-content: space-between;
  cursor: default;
}

.hub-switch-row:hover {
  background: transparent;
}

.hub-row:disabled {
  opacity: 0.4;
  cursor: default;
}

.hub-row > span:first-child {
  flex: 1;
  min-width: 0;
}

.hub-row svg {
  width: 0.95rem;
  height: 0.95rem;
  color: var(--muted);
  flex-shrink: 0;
}

.hub-meta {
  color: var(--muted);
  font-size: var(--text-micro, 0.75rem);
  font-variant-numeric: tabular-nums;
}

.subtitles-panel {
  display: grid;
  gap: 0.85rem;
}

.subtitle-track-strip {
  display: flex;
  flex-wrap: wrap;
  gap: 0.35rem;
  padding-bottom: 0.75rem;
  border-bottom: 1px solid var(--border-subtle);
}

.track-chip {
  display: inline-flex;
  align-items: center;
  gap: 0.3rem;
  min-height: 2.125rem;
  padding: 0.25rem 0.75rem;
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-pill, 999px);
  background: var(--surface-2);
  color: var(--muted);
  font: inherit;
  font-size: var(--text-micro, 0.75rem);
  cursor: pointer;
}

.track-chip.active {
  background: var(--cta-bg);
  border-color: transparent;
  color: var(--cta-ink);
  font-weight: 600;
}

.track-ai {
  font-size: 0.6875rem;
  opacity: 0.75;
}

.subtitle-empty {
  display: grid;
  justify-items: center;
  gap: 0.85rem;
  padding: 2rem 0.5rem;
  text-align: center;
  font-size: var(--text-meta, 0.8125rem);
  color: var(--muted);
}

.subtitle-empty-line {
  padding: 1.5rem 0;
  text-align: center;
  font-size: var(--text-meta, 0.8125rem);
  color: var(--muted);
}

.subtitle-cue-list {
  display: grid;
  gap: 0.2rem;
}

.subtitle-cue-row {
  display: grid;
  grid-template-columns: minmax(0, 1fr) auto;
  align-items: center;
  gap: 0.35rem;
  padding: 0.25rem 0.35rem 0.25rem 0.75rem;
  border: 1px solid transparent;
  border-radius: var(--radius-sm, 10px);
}

.subtitle-cue-row.is-active,
.subtitle-cue-row.is-looping {
  background: var(--surface-2);
  border-color: var(--border-strong);
}

.cue-seek-btn {
  display: grid;
  gap: 0.15rem;
  min-height: 2.5rem;
  padding: 0.3rem 0;
  border: 0;
  background: transparent;
  color: inherit;
  text-align: left;
  font: inherit;
  cursor: pointer;
}

.cue-time {
  font-size: var(--text-micro, 0.75rem);
  color: var(--muted);
  font-variant-numeric: tabular-nums;
}

.cue-text {
  font-size: var(--text-meta, 0.8125rem);
  line-height: 1.48;
  color: var(--ink);
}

.subtitle-cue-row.is-active .cue-text {
  font-weight: 600;
}

.cue-loop-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 2.25rem;
  height: 2.25rem;
  padding: 0;
  border: 0;
  border-radius: var(--radius-pill, 999px);
  background: transparent;
  color: var(--muted);
  cursor: pointer;
  opacity: 0.48;
}

.subtitle-cue-row:hover .cue-loop-btn,
.subtitle-cue-row.is-active .cue-loop-btn,
.subtitle-cue-row.is-looping .cue-loop-btn,
.cue-loop-btn:focus-visible {
  opacity: 1;
  color: var(--ink);
}

.cue-loop-btn svg {
  width: 0.95rem;
  height: 0.95rem;
}

.player-options {
  display: grid;
  gap: 0.25rem;
}

.player-option {
  display: flex;
  align-items: center;
  justify-content: space-between;
  width: 100%;
  min-height: 2.875rem;
  padding: 0.55rem 0.875rem;
  border: 1px solid transparent;
  border-radius: var(--radius-sm, 10px);
  background: transparent;
  color: var(--ink-secondary);
  text-align: left;
  font: inherit;
  font-size: var(--text-body, 0.875rem);
  font-variant-numeric: tabular-nums;
  cursor: pointer;
  transition: background var(--motion-duration) var(--motion-easing), border-color var(--motion-duration) var(--motion-easing), color var(--motion-duration) var(--motion-easing);
}

.player-option:hover {
  background: var(--surface-2);
  color: var(--ink);
}

.player-option[aria-selected="true"] {
  background: var(--surface-2);
  border-color: var(--border-strong);
  color: var(--ink);
  font-weight: 600;
}

.player-option svg {
  width: 1rem;
  height: 1rem;
  color: var(--ink);
}

.plugin-content {
  display: grid;
  min-width: 0;
}

.plugin-content > div {
  grid-area: 1/1;
  min-width: 0;
  align-self: start;
}

.plugin-content:not(.is-detail) .content-motion-enter-from {
  transform: translateX(-0.5rem);
}

.plugin-content:not(.is-detail) .content-motion-leave-to {
  transform: translateX(0.75rem);
}

.sheet-motion-enter-active,
.sheet-motion-leave-active {
  transition: transform var(--motion-duration, 0.2s) var(--motion-easing, ease);
}

.sheet-motion-enter-from,
.sheet-motion-leave-to {
  transform: translateY(100%);
}

@keyframes player-spin {
  to {
    transform: rotate(360deg);
  }
}

@media (prefers-reduced-motion: reduce) {
  .player-spinner {
    animation: none;
  }
}

@media (pointer: coarse) {
  .timeline input::-webkit-slider-thumb {
    opacity: 1;
    transform: scale(1);
  }
}

/* Medium / Pad Inline (<= 860px): 5-6 serene controls, 0px overflow */
@container player (max-width: 860px) {
  .overlay-controls {
    padding: 2.5rem 0.75rem max(0.5rem, env(safe-area-inset-bottom));
  }

  .control-row {
    gap: 0.1rem;
  }

  .time {
    font-size: 0.75rem;
  }

  .volume input,
  .track-nav {
    display: none;
  }

  .top-title {
    font-size: var(--text-meta, 0.8125rem);
  }
}

@container player (max-width: 639px) {
  .cc-btn {
    display: none;
  }
}

/* Phone (<= 520px): 4 serene controls, 44x44px touch targets, 0px overflow down to 320px */
@container player (max-width: 520px) {
  .overlay-controls {
    padding: 0.5rem 0.5rem max(0.35rem, env(safe-area-inset-bottom));
  }

  .player-button {
    min-width: 2.75rem;
    min-height: 2.75rem;
  }

  .volume {
    display: none;
  }
}

@container player (max-width: 319px) {
  .total-time {
    display: none;
  }
}

/* Compact embedded phone stage (<= 259px tall): keep gesture HUD clear of 63px bottom controls */
@container player (max-height: 259px) {
  .gesture-hud {
    top: 40%;
  }

  .gesture-seek-thumb {
    width: 112px;
    height: 63px;
    border-radius: 6px;
  }
}

/* Short paused phone stage (<= 240px tall): lift center play cleanly above lifted subtitles */
@container player (max-height: 240px) {
  .center-play {
    width: 3rem;
    height: 3rem;
    transform: translateY(-0.55rem);
  }
}

/* Ultra-compact 320x180 phone stage (<= 195px tall): hide videoshot thumb so 0px clipping occurs */
@container player (max-height: 195px) {
  .gesture-hud {
    top: 38%;
  }

  .gesture-hud.is-seek.has-thumb {
    padding: 0.45rem 0.85rem;
    min-width: 9.75rem;
  }

  .gesture-hud.is-seek .gesture-seek-thumb {
    display: none;
  }

  .gesture-hud.is-seek .gesture-seek-meta {
    padding: 0;
  }
}

/* 320px-480px top overlay pill abbreviation */
@container player (max-width: 480px) {
  .pill-full {
    display: none;
  }

  .pill-short {
    display: inline;
  }
}

/* Always Dark-Anchored Stage A-B Capsule */
.ab-stage-pill {
  display: inline-flex;
  align-items: stretch;
  border: 1px solid rgba(255, 255, 255, 0.14);
  border-radius: var(--radius-pill, 999px);
  background: rgba(14, 15, 18, 0.72);
  color: #F2F3F5;
  overflow: hidden;
  font-size: var(--text-micro, 0.75rem);
  font-weight: 500;
  font-variant-numeric: tabular-nums;
}

.ab-pill-main {
  display: inline-flex;
  align-items: center;
  min-height: 2.25rem;
  height: 2.25rem;
  padding: 0 0.65rem 0 0.75rem;
  border: 0;
  background: transparent;
  color: inherit;
  font: inherit;
  white-space: nowrap;
  cursor: pointer;
}

.ab-pill-clear {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-width: 2.25rem;
  min-height: 2.25rem;
  height: 2.25rem;
  padding: 0;
  border: 0;
  border-left: 1px solid rgba(255, 255, 255, 0.12);
  background: transparent;
  color: rgba(242, 243, 245, 0.74);
  cursor: pointer;
}

.ab-pill-clear svg {
  width: 0.85rem;
  height: 0.85rem;
}

.ab-stage-pill.is-fullscreen-pill .ab-pill-main,
.ab-stage-pill.is-fullscreen-pill .ab-pill-clear {
  min-height: 2.5rem;
  height: 2.5rem;
}

.ab-stage-pill.is-fullscreen-pill .ab-pill-clear {
  min-width: 2.5rem;
}

.ab-pill-main:hover,
.ab-pill-clear:hover {
  background: rgba(255, 255, 255, 0.14);
  color: #FFFFFF;
}

.ab-pill-main:active,
.ab-pill-clear:active {
  opacity: 0.74;
}

/* Crisp Circular Floating PiP Trigger (Zero ugly corner gradient) */
.pip-trigger-btn {
  width: 2.25rem;
  height: 2.25rem;
  min-width: 2.25rem;
  min-height: 2.25rem;
  padding: 0;
  border: 1px solid rgba(255, 255, 255, 0.14);
  border-radius: var(--radius-pill, 999px);
  background: rgba(14, 15, 18, 0.58);
  color: rgba(242, 243, 245, 0.92);
}

.pip-trigger-btn:hover {
  background: rgba(14, 15, 18, 0.84);
  border-color: rgba(255, 255, 255, 0.26);
  color: #FFFFFF;
}

.pip-trigger-btn:active {
  transform: scale(0.94);
}

/* Desktop Electron Compact PiP (420x276 / min 360x240) */
.pip-top,
.pip-controls {
  position: absolute;
  left: 0;
  right: 0;
  z-index: 6;
  transition: opacity var(--motion-duration, 0.16s) var(--motion-easing, ease);
}

.pip-top {
  top: 0;
  display: flex;
  align-items: center;
  gap: 0.35rem;
  padding: 0.45rem 0.55rem 1.25rem;
  background: linear-gradient(to bottom, rgba(10, 11, 14, 0.76), transparent);
}

.pip-title {
  flex: 1;
  min-width: 0;
  font-size: var(--text-micro, 0.75rem);
  font-weight: 500;
  color: rgba(242, 243, 245, 0.9);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.pip-controls {
  bottom: 0;
  display: grid;
  gap: 0.1rem;
  padding: 1.35rem 0.55rem 0.45rem;
  background: linear-gradient(to top, rgba(10, 11, 14, 0.84), transparent);
}

.pip-timeline {
  height: 1.75rem;
  margin-bottom: -0.25rem;
}

.pip-row {
  display: flex;
  align-items: center;
  gap: 0.2rem;
  min-width: 0;
}

.pip-button {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 2.25rem;
  height: 2.25rem;
  min-width: 2.25rem;
  min-height: 2.25rem;
  padding: 0;
  border: 0;
  border-radius: var(--radius-pill, 999px);
  background: transparent;
  color: #F2F3F5;
  cursor: pointer;
  flex-shrink: 0;
  transition: background var(--motion-duration) var(--motion-easing), opacity var(--motion-duration) var(--motion-easing);
}

.pip-button:hover {
  background: rgba(255, 255, 255, 0.14);
}

.pip-button:active {
  opacity: 0.74;
}

.pip-button svg {
  width: 1rem;
  height: 1rem;
}

.pip-time {
  font-size: var(--text-micro, 0.75rem);
  color: rgba(242, 243, 245, 0.88);
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
  padding: 0 0.25rem;
}

.controls-hidden .pip-top,
.controls-hidden .pip-controls {
  opacity: 0;
  pointer-events: none;
}

.player-page.is-desktop-mini:hover .pip-top,
.player-page.is-desktop-mini:hover .pip-controls,
.player-page.is-desktop-mini:focus-within .pip-top,
.player-page.is-desktop-mini:focus-within .pip-controls {
  opacity: 1;
  pointer-events: auto;
}

/* Pad Landscape & Desktop Fullscreen Split-View (>= 960px) — Matte Obsidian Surface-1 */
@media (min-width: 960px) {
  .player-page.is-fullscreen.has-split-panel {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 22.5rem;
  }

  .player-page.is-fullscreen.has-split-panel .hud-toast,
  .player-page.is-fullscreen.has-split-panel .gesture-hud {
    left: 50%;
    max-width: calc(100% - 2rem);
  }

  .player-page.is-fullscreen.has-split-panel .sidebar-dismiss {
    display: none;
  }

  .player-page.is-fullscreen.has-split-panel .plugin-panel {
    position: relative;
    top: auto;
    right: auto;
    bottom: auto;
    width: 22.5rem;
    background: #16171C;
    border-left: 1px solid rgba(255, 255, 255, 0.08);
    --surface: #16171C;
  }
}

@media (prefers-reduced-motion: reduce) {
  .pip-top,
  .pip-controls,
  .overlay-top,
  .overlay-controls {
    transition: none;
  }
}

.hub-key-hint {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-width: 1.45rem;
  padding: 0.08rem 0.35rem;
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-xs, 6px);
  background: var(--surface-3);
  color: var(--ink-secondary);
  font-family: var(--font-mono);
  font-size: 0.7rem;
  line-height: 1.3;
}

.display-settings-panel,
.download-panel {
  display: grid;
  gap: 1rem;
  min-width: 0;
}

.display-block {
  display: grid;
  gap: 0.5rem;
  min-width: 0;
}

.display-section-label {
  margin: 0;
  padding: 0 0.25rem;
  font-size: var(--text-micro, 0.75rem);
  font-weight: 500;
  color: var(--muted);
  letter-spacing: 0.02em;
}

.aspect-ratio-bar {
  display: flex;
  flex-wrap: nowrap;
  align-items: center;
  gap: 0.2rem;
  width: 100%;
  min-width: 0;
  padding: 0.2rem;
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-sm, 10px);
  background: var(--surface-2);
}

.aspect-ratio-option {
  position: relative;
  flex: 1 1 auto;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-width: 0;
  min-height: 2.25rem;
  padding: 0.3rem 0.25rem;
  border: 1px solid transparent;
  border-radius: 7px;
  background: transparent;
  color: var(--muted);
  font: inherit;
  font-size: var(--text-micro, 0.75rem);
  font-weight: 500;
  white-space: nowrap;
  cursor: pointer;
  transition: background var(--motion-duration) var(--motion-easing), color var(--motion-duration) var(--motion-easing), border-color var(--motion-duration) var(--motion-easing);
}

.aspect-ratio-option:hover {
  color: var(--ink);
}

.aspect-ratio-option:active {
  opacity: 0.76;
}

.aspect-ratio-option.is-active {
  background: var(--surface-3);
  border-color: var(--border-strong);
  color: var(--ink);
  font-weight: 600;
}

.display-switch-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 0.75rem;
  min-height: 3.25rem;
  padding: 0.7rem 0.875rem;
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-md, 12px);
  background: var(--surface-2);
  font-size: var(--text-meta, 0.8125rem);
  cursor: pointer;
}

.display-switch-label {
  display: grid;
  gap: 0.15rem;
  min-width: 0;
}

.display-hint {
  font-size: var(--text-micro, 0.75rem);
  color: var(--muted);
  line-height: 1.45;
}

.download-quality-list {
  display: flex;
  flex-wrap: wrap;
  gap: 0.375rem;
}

.download-quality-option {
  min-height: 2.125rem;
  padding: 0.25rem 0.75rem;
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-pill, 999px);
  background: var(--surface-2);
  color: var(--muted);
  font: inherit;
  font-size: var(--text-micro, 0.75rem);
  font-weight: 500;
  white-space: nowrap;
  cursor: pointer;
  transition: background var(--motion-duration) var(--motion-easing), color var(--motion-duration) var(--motion-easing), border-color var(--motion-duration) var(--motion-easing);
}

.download-quality-option:hover {
  background: var(--surface-hover);
  color: var(--ink);
}

.download-quality-option.is-active {
  background: var(--surface-3);
  border-color: var(--border-strong);
  color: var(--ink);
  font-weight: 600;
}

.download-actions {
  display: grid;
  gap: 0.5rem;
}

.download-action-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 100%;
  min-height: 2.5rem;
  padding: 0.5rem 1rem;
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-pill, 999px);
  background: var(--surface-2);
  color: var(--ink);
  font: inherit;
  font-size: var(--text-body, 0.875rem);
  font-weight: 500;
  cursor: pointer;
  transition: background var(--motion-duration) var(--motion-easing), border-color var(--motion-duration) var(--motion-easing), opacity var(--motion-duration) var(--motion-easing);
}

.download-action-btn:hover:not(:disabled) {
  background: var(--surface-hover);
  border-color: var(--border-strong);
}

.download-action-btn.is-primary {
  border-color: transparent;
  background: var(--cta-bg);
  color: var(--cta-ink);
  font-weight: 550;
}

.download-action-btn.is-primary:hover:not(:disabled) {
  background: var(--cta-hover);
}

.download-action-btn:disabled {
  opacity: 0.45;
  cursor: default;
}

.download-action-btn:active:not(:disabled) {
  opacity: 0.78;
}

.download-panel.is-batch {
  display: flex;
  flex-direction: column;
  flex: 1 1 auto;
  min-height: 0;
  overflow: clip;
  gap: 0.5rem;
  min-width: 0;
}

.batch-dl-head {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 0.45rem;
  flex-shrink: 0;
  min-width: 0;
}

.download-panel.is-batch .aspect-ratio-option {
  min-height: 2rem;
  padding: 0.2rem 0.25rem;
}

.download-panel.is-batch .download-quality-option {
  min-height: 1.95rem;
  padding: 0.2rem 0.65rem;
}

.batch-dl-toolbar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 0.5rem;
  padding-top: 0;
  min-width: 0;
}

.batch-dl-select-all {
  display: inline-flex;
  align-items: center;
  min-height: 2rem;
  padding: 0 0.35rem;
  border: 0;
  border-radius: var(--radius-xs, 6px);
  background: transparent;
  color: var(--ink-secondary);
  font: inherit;
  font-size: 0.8rem;
  font-weight: 500;
  white-space: nowrap;
  cursor: pointer;
  transition: background var(--motion-duration) var(--motion-easing), color var(--motion-duration) var(--motion-easing);
}

.batch-dl-select-all:hover:not(:disabled) {
  background: var(--surface-hover);
  color: var(--ink);
}

.batch-dl-select-all:disabled {
  opacity: 0.45;
  cursor: default;
}

.batch-dl-counter {
  font-size: 0.75rem;
  color: var(--muted);
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
  flex-shrink: 0;
}

.batch-dl-list {
  flex: 1 1 auto;
  min-height: 4.5rem;
  max-height: none;
  overflow-y: auto;
  overflow-x: clip;
  overscroll-behavior: contain;
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  align-content: start;
  gap: 0.2rem;
  padding: 0.25rem;
  border-radius: var(--radius-sm, 10px);
  background: var(--surface-2);
  border: 1px solid var(--border-subtle);
  min-width: 0;
}

.batch-dl-item {
  display: grid;
  grid-template-columns: 1.125rem minmax(0, 1fr) auto;
  align-items: center;
  gap: 0.55rem;
  width: 100%;
  min-width: 0;
  min-height: 2.625rem;
  padding: 0.45rem 0.6rem;
  border: 0;
  border-radius: 7px;
  background: transparent;
  color: var(--ink);
  font: inherit;
  text-align: left;
  cursor: pointer;
  transition:
    background var(--motion-duration) var(--motion-easing),
    box-shadow var(--motion-duration) var(--motion-easing),
    opacity var(--motion-duration) var(--motion-easing);
}

.batch-dl-item:hover:not(:disabled) {
  background: var(--surface-hover);
}

.batch-dl-item.is-selected {
  background: var(--surface-1);
  box-shadow: inset 0 0 0 1px var(--border-strong);
}

.batch-dl-item.is-disabled,
.batch-dl-item:disabled {
  opacity: 0.52;
  cursor: default;
}

.batch-dl-checkbox {
  display: grid;
  place-items: center;
  width: 1.125rem;
  height: 1.125rem;
  border-radius: 5px;
  border: 1px solid var(--border-strong);
  background: transparent;
  color: var(--cta-ink);
  flex-shrink: 0;
  transition:
    background var(--motion-duration) var(--motion-easing),
    border-color var(--motion-duration) var(--motion-easing);
}

.batch-dl-checkbox.is-checked {
  border-color: transparent;
  background: var(--cta-bg);
}

.batch-dl-check-icon {
  width: 0.75rem;
  height: 0.75rem;
  stroke-width: 2.6;
}

.batch-dl-title {
  font-size: 0.8125rem;
  line-height: 1.35;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  min-width: 0;
}

.batch-dl-duration {
  font-size: 0.72rem;
  color: var(--ink-tertiary);
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
  flex-shrink: 0;
}

.batch-dl-badge {
  display: inline-flex;
  align-items: center;
  padding: 0.12rem 0.45rem;
  border-radius: var(--radius-pill, 999px);
  background: var(--surface-1);
  border: 1px solid var(--border-subtle);
  font-size: 0.7rem;
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
  flex-shrink: 0;
}

.batch-dl-badge.is-completed {
  color: var(--muted);
}

.batch-dl-badge.is-active {
  color: var(--ink-secondary);
}

.batch-dl-footer {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 0.35rem;
  flex-shrink: 0;
  padding-top: 0.45rem;
  border-top: 1px solid var(--border-subtle);
  min-width: 0;
}

.batch-dl-notice {
  margin: 0;
  font-size: 0.75rem;
  line-height: 1.4;
  color: var(--muted);
  text-align: center;
  overflow-wrap: anywhere;
}

@media (max-width: 600px) {
  .overlay-controls {
    padding-top: 0.5rem;
  }
}

@media (max-width: 380px) {
  .overlay-controls {
    padding: 0.125rem 0.5rem 0.2rem;
    gap: 0.05rem;
  }

  .overlay-controls .timeline {
    height: 1.35rem;
    min-height: 1.35rem;
  }

  .overlay-controls .control-row {
    min-height: 2.25rem;
  }

  .overlay-controls .control-row .player-button {
    width: 2.25rem;
    height: 2.25rem;
    min-width: 2.25rem;
    min-height: 2.25rem;
  }
}

@media (hover: none), (max-width: 600px) {
  .hub-key-hint {
    display: none;
  }

  .aspect-ratio-option,
  .download-quality-option,
  .download-action-btn,
  .batch-dl-item {
    min-height: 2.75rem;
  }

  .download-panel.is-batch .aspect-ratio-option {
    min-height: 2.25rem;
  }

  .download-panel.is-batch .download-quality-option {
    min-height: 2.125rem;
  }

  .download-panel.is-batch .download-action-btn {
    min-height: 2.5rem;
  }

  .batch-dl-select-all {
    min-height: 2.25rem;
  }
}
</style>
