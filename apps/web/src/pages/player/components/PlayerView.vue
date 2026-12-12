<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import {
  ArrowLeft,
  Check,
  ChevronRight,
  CircleHelp,
  ListMusic,
  Maximize2,
  MessageSquare,
  MessageSquareOff,
  Minimize2,
  MoreHorizontal,
  Pause,
  Play,
  Repeat,
  Settings,
  SkipBack,
  SkipForward,
  SlidersHorizontal,
  Volume2,
  VolumeX,
  X,
} from '@lucide/vue'
import { registerBackHandler } from '@/app/navigation/back'
import WebVideoSurface from '@/components/media/WebVideoSurface.vue'
import DanmakuComposer from '@/components/player/DanmakuComposer.vue'
import DanmakuOverlay from '@/components/player/DanmakuOverlay.vue'
import DanmakuPanel from '@/components/player/DanmakuPanel.vue'
import EqPanel from '@/components/player/EqPanel.vue'
import LoopPanel from '@/components/player/LoopPanel.vue'
import PlayerQueuePanel from '@/components/player/PlayerQueuePanel.vue'
import ShortcutHelpDialog from '@/components/player/ShortcutHelpDialog.vue'
import { UiSlider } from '@/components/ui'
import { usePlayerShortcuts } from '@/pages/player/hooks/usePlayerShortcuts'
import type { AutoNextTarget, PlayerSessionView } from '@/pages/player/types'
import { DEFAULT_AUDIO_EFFECTS } from '@/playback/AudioEffectsChain'
import type { VideoPartModel } from '@/types/app'
import {
  DEFAULT_DANMAKU_SETTINGS,
  type DanmakuMode,
  type DanmakuOverlayItem,
  type DanmakuSettings,
} from '@/types/danmaku'
import type { PlayMode, QueueItem } from '@/types/queue'
import type { AudioEffectsConfig } from '@contracts/player'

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
    qualityPending?: boolean
    playbackBuffering: boolean
    waitReason?: string
    playbackError?: string
    playbackFailed?: boolean
    covered?: boolean
    backgroundHidden?: boolean
    pluginDetail?: boolean
    fullscreen?: boolean
    posterUrl?: string
    embedded?: boolean
    desiredPlaying?: boolean
    volume: number
    volumeLabel: string
    rate?: number
    playbackRates?: readonly number[]
    playbackRateLabel: string
    bufferedMs?: number
    danmakuItems?: DanmakuOverlayItem[]
    danmakuCount?: number
    danmakuSettings?: DanmakuSettings
    latestSentDanmaku?: DanmakuOverlayItem | null
    danmakuSending?: boolean
    danmakuError?: string
    danmakuRestoreDraft?: { token: number; text: string } | null
    authenticated?: boolean
    audioEffects?: AudioEffectsConfig
    loopA?: number | null
    loopB?: number | null
    loopCount?: number
    parts?: VideoPartModel[]
    queueItems?: QueueItem[]
    currentQueueIndex?: number
    playMode?: PlayMode
    autoNext?: boolean
    autoNextTarget?: AutoNextTarget | null
    autoNextSeconds?: number
    canPrev?: boolean
    canNext?: boolean
    hudToast?: string | null
  }>(),
  {
    desiredPlaying: false,
    backgroundHidden: false,
    rate: 1,
    playbackRates: () => [0.5, 0.75, 1, 1.25, 1.5, 2],
    bufferedMs: 0,
    danmakuItems: () => [],
    danmakuCount: undefined,
    latestSentDanmaku: null,
    danmakuSending: false,
    danmakuError: '',
    danmakuRestoreDraft: null,
    authenticated: true,
    loopA: null,
    loopB: null,
    loopCount: 0,
    parts: () => [],
    queueItems: () => [],
    currentQueueIndex: -1,
    playMode: 'order',
    autoNext: true,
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
  closePlugin: []
  error: [error: unknown]
  toggleDanmaku: []
  updateDanmaku: [patch: Partial<DanmakuSettings>]
  sendDanmaku: [payload: { text: string; color: string; mode: DanmakuMode }]
  login: []
  updateAudioEffects: [patch: Partial<AudioEffectsConfig>]
  setLoopA: []
  setLoopB: []
  clearLoop: []
  nudgeLoopA: [deltaMs: number]
  nudgeLoopB: [deltaMs: number]
  selectPart: [partId: string]
  selectQueueItem: [index: number]
  removeQueueItem: [index: number]
  cyclePlayMode: []
  toggleAutoNext: [enabled: boolean]
  clearQueue: []
  nextTrack: []
  prevTrack: []
  confirmAutoNext: []
  cancelAutoNext: []
}>()

type Panel = 'hub' | 'plugins' | 'quality' | 'audio' | 'speed' | 'danmaku' | 'eq' | 'loop' | 'queue'

const root = ref<HTMLElement>()
const stageSurface = ref<HTMLElement>()
const panel = ref<HTMLElement>()
const pluginButton = ref<HTMLButtonElement>()
const pluginList = ref<HTMLElement>()

const sidebar = ref<Panel | null>(props.pluginDetail ? 'plugins' : null)
const sidebarFromHub = ref(false)
const helpOpen = ref(false)
const visible = ref(true)
const loadingVisible = ref(false)
const localToast = ref<string | null>(null)
const containerWidth = ref(0)
const composerFocused = ref(false)

let widthObserver: ResizeObserver | null = null
let trigger: HTMLElement | undefined
let sidebarFocus: HTMLElement | undefined
let pluginScroll = 0
let hideTimer: ReturnType<typeof setTimeout> | undefined
let tapTimer: ReturnType<typeof setTimeout> | undefined
let localToastTimer: ReturnType<typeof setTimeout> | undefined
let seekPendingTimer: ReturnType<typeof setTimeout> | undefined
let dragReleaseTimer: ReturnType<typeof setTimeout> | undefined

let touchStart: { x: number; y: number; wasVisible: boolean } | null = null
let lastTouchTapTime = 0
let lastTouchTime = 0

const playing = computed(() => props.desiredPlaying)
const isWidePlayer = computed(() => Boolean(props.fullscreen) || containerWidth.value >= 760)
const showTopHeader = computed(() => !props.embedded || Boolean(props.fullscreen))
const showControls = computed(
  () =>
    visible.value ||
    !playing.value ||
    props.playbackBuffering ||
    !!props.playbackError ||
    !!sidebar.value ||
    composerFocused.value,
)
const activeHudToast = computed(() => props.hudToast || localToast.value)
const effectiveDanmakuCount = computed(() => props.danmakuCount ?? props.danmakuItems.length)

const seekDraft = ref<number>()
const seekPhase = ref<'idle' | 'dragging' | 'pending'>('idle')
const position = computed(() => seekDraft.value ?? props.session.positionMs)
const positionLabel = computed(() =>
  seekDraft.value === undefined
    ? props.session.positionLabel
    : `${Math.floor(position.value / 60000)}:${String(Math.floor(position.value / 1000) % 60).padStart(2, '0')}`,
)
const progress = computed(() =>
  props.session.durationMs > 0 ? Math.max(0, Math.min(100, (position.value / props.session.durationMs) * 100)) : 0,
)
const bufferedPercent = computed(() =>
  props.session.durationMs > 0 && props.bufferedMs > 0
    ? Math.max(0, Math.min(100, (props.bufferedMs / props.session.durationMs) * 100))
    : 0,
)
const loopAPercent = computed(() =>
  props.loopA !== null && props.session.durationMs > 0
    ? Math.max(0, Math.min(100, (props.loopA / props.session.durationMs) * 100))
    : null,
)
const loopBPercent = computed(() =>
  props.loopB !== null && props.session.durationMs > 0
    ? Math.max(0, Math.min(100, (props.loopB / props.session.durationMs) * 100))
    : null,
)

const resolvedAudioEffects = computed<AudioEffectsConfig>(() => props.audioEffects ?? { ...DEFAULT_AUDIO_EFFECTS, bands: [...DEFAULT_AUDIO_EFFECTS.bands] })
const resolvedDanmakuSettings = computed<DanmakuSettings>(() => props.danmakuSettings ?? { ...DEFAULT_DANMAKU_SETTINGS })
const loopActive = computed(() => props.loopA !== null || props.loopB !== null)
const activeAudioQualityLabel = computed(
  () => props.audioQualities?.find((item) => item.value === props.audioQuality)?.label.split(' · ')[0] ?? '音质',
)

const title = computed(
  () =>
    ({
      hub: '播放器设置',
      plugins: '插件',
      quality: '画质',
      audio: '音质',
      speed: '播放速度',
      danmaku: '弹幕设置',
      eq: '均衡器',
      loop: '区间循环',
      queue: '播放队列',
    })[sidebar.value ?? 'plugins'],
)

function showLocalToast(text: string) {
  localToast.value = text
  clearTimeout(localToastTimer)
  localToastTimer = setTimeout(() => {
    localToast.value = null
    localToastTimer = undefined
  }, 1400)
}

function onComposerFocusChange(focused: boolean) {
  composerFocused.value = focused
  if (focused) {
    visible.value = true
    clearTimeout(hideTimer)
  } else {
    reveal()
  }
}

function removeDragWindowListeners() {
  window.removeEventListener('pointerup', onWindowPointerUp)
  window.removeEventListener('blur', cancelSeek)
  clearTimeout(dragReleaseTimer)
  dragReleaseTimer = undefined
}

function onWindowPointerUp() {
  clearTimeout(dragReleaseTimer)
  dragReleaseTimer = setTimeout(() => {
    dragReleaseTimer = undefined
    if (seekPhase.value === 'dragging') cancelSeek()
  }, 50)
}

function startDragSeek(event: Event) {
  previewSeek(event)
  window.addEventListener('pointerup', onWindowPointerUp, { once: true })
  window.addEventListener('blur', cancelSeek, { once: true })
}

function previewSeek(event: Event) {
  clearTimeout(seekPendingTimer)
  seekPendingTimer = undefined
  seekPhase.value = 'dragging'
  seekDraft.value = Number((event.currentTarget as HTMLInputElement).value)
}

function commitSeek(event: Event) {
  removeDragWindowListeners()
  const target = seekDraft.value ?? Number((event.currentTarget as HTMLInputElement).value)
  seekDraft.value = target
  seekPhase.value = 'pending'
  clearTimeout(seekPendingTimer)
  seekPendingTimer = setTimeout(() => {
    seekPendingTimer = undefined
    if (seekPhase.value === 'pending') cancelSeek()
  }, 1200)
  emit('seek', target)
}

function cancelSeek() {
  removeDragWindowListeners()
  clearTimeout(seekPendingTimer)
  seekPendingTimer = undefined
  seekDraft.value = undefined
  seekPhase.value = 'idle'
}

// Any pipeline epoch transition (own seek settling OR external comment-timestamp jump) clears draft immediately
watch(
  () => props.epoch,
  (nextEpoch, prevEpoch) => {
    if (nextEpoch !== prevEpoch && seekPhase.value !== 'idle') {
      cancelSeek()
    }
  },
)

watch(
  () => props.session.positionMs,
  (pos) => {
    if (seekPhase.value === 'pending' && seekDraft.value !== undefined && Math.abs(pos - seekDraft.value) <= 1000) {
      cancelSeek()
    }
  },
)

watch(
  () => props.playbackError,
  (error) => {
    if (error) cancelSeek()
  },
)

function reveal() {
  visible.value = true
  clearTimeout(hideTimer)
  if (playing.value && !sidebar.value && !composerFocused.value) {
    hideTimer = setTimeout(() => {
      if (!composerFocused.value && !root.value?.querySelector('.overlay-controls:focus-within')) visible.value = false
    }, 2400)
  }
}

function onRootPointerMove(event: PointerEvent) {
  if (event.pointerType === 'touch') return
  reveal()
}

function onRootPointerDown(event: PointerEvent) {
  if (event.pointerType === 'touch') return
  reveal()
}

function onStagePointerDown(event: PointerEvent) {
  if (event.pointerType !== 'touch') return
  lastTouchTime = Date.now()
  touchStart = {
    x: event.clientX,
    y: event.clientY,
    wasVisible: showControls.value,
  }
}

function onStagePointerUp(event: PointerEvent) {
  if (event.pointerType !== 'touch' || !touchStart) return
  const start = touchStart
  touchStart = null
  lastTouchTime = Date.now()

  const moved = Math.hypot(event.clientX - start.x, event.clientY - start.y)
  if (moved > 14) return

  const now = Date.now()
  if (now - lastTouchTapTime <= 280) {
    clearTimeout(tapTimer)
    tapTimer = undefined
    lastTouchTapTime = 0
    const rect = stageSurface.value?.getBoundingClientRect()
    const ratio = rect && rect.width > 0 ? (event.clientX - rect.left) / rect.width : 0.5
    if (ratio < 0.33) {
      const target = Math.max(0, position.value - 10_000)
      emit('seek', target)
      showLocalToast('快退 10s')
      reveal()
    } else if (ratio > 0.67) {
      const target = Math.min(props.session.durationMs, position.value + 10_000)
      emit('seek', target)
      showLocalToast('快进 10s')
      reveal()
    } else {
      emit('toggle')
      reveal()
    }
    return
  }

  lastTouchTapTime = now
  if (!start.wasVisible) {
    // First tap when controls are hidden ONLY reveals controls, never pauses video
    reveal()
    return
  }

  clearTimeout(tapTimer)
  tapTimer = setTimeout(() => {
    tapTimer = undefined
    if (playing.value && !sidebar.value && !composerFocused.value) {
      visible.value = false
      clearTimeout(hideTimer)
    }
  }, 240)
}

function onStageClick() {
  if (Date.now() - lastTouchTime < 450) return
  emit('toggle')
}

function onStageDblClick() {
  if (Date.now() - lastTouchTime < 450) return
  emit('fullscreen')
}

function onMuteClick() {
  emit('toggleMute')
}

function focusSidebar() {
  const target = sidebarFocus && panel.value?.contains(sidebarFocus) ? sidebarFocus : panel.value?.querySelector<HTMLElement>('button')
  target?.focus({ preventScroll: true })
  sidebarFocus = undefined
}

async function openSidebar(kind: Panel = 'plugins', event?: Event, fromHub = false) {
  if (event?.currentTarget instanceof HTMLElement) trigger = event.currentTarget
  sidebarFromHub.value = fromHub
  sidebar.value = kind
  reveal()
  await nextTick()
  if (sidebar.value && !props.covered) focusSidebar()
}

function backToHub() {
  sidebarFromHub.value = false
  sidebar.value = 'hub'
  void nextTick(() => { if (sidebar.value && !props.covered) focusSidebar() })
}

function closeSidebar() {
  sidebar.value = null
  sidebarFromHub.value = false
  sidebarFocus = undefined
  if (props.pluginDetail) emit('closePlugin')
  reveal()
  ;(trigger?.isConnected ? trigger : pluginButton.value)?.focus({ preventScroll: true })
}

function documentKeydown(event: KeyboardEvent) {
  if (event.key === 'Escape' && !event.defaultPrevented && sidebar.value && !props.covered && !props.pluginDetail && !document.querySelector('dialog[open]')) {
    event.preventDefault()
    closeSidebar()
  }
}

function keydown(event: KeyboardEvent) {
  if (props.covered || event.defaultPrevented) return
  if (sidebar.value) {
    if (event.key === 'Escape' && !props.pluginDetail) {
      event.preventDefault()
      closeSidebar()
      return
    }
    if (event.key === 'Tab') {
      const items = [...(panel.value?.querySelectorAll<HTMLElement>('button:not(:disabled), input:not(:disabled), a[href], iframe') ?? [])].filter(
        (item) => item.tabIndex >= 0 && !item.closest('[inert], [hidden]') && item.getClientRects().length,
      )
      const first = items[0]
      const last = items.at(-1)
      if (event.shiftKey && document.activeElement === first) {
        event.preventDefault()
        last?.focus()
      } else if (!event.shiftKey && document.activeElement === last) {
        event.preventDefault()
        first?.focus()
      }
    }
  }
}

// Keep A/B/X/Space shortcuts working while LoopPanel or EqPanel is open!
usePlayerShortcuts({
  active: () =>
    !props.covered &&
    !helpOpen.value &&
    !composerFocused.value &&
    (!sidebar.value || sidebar.value === 'loop' || sidebar.value === 'eq'),
  togglePlay: () => {
    reveal()
    emit('toggle')
  },
  seekBy: (deltaMs) => {
    reveal()
    const target = Math.max(0, Math.min(props.session.durationMs, position.value + deltaMs))
    emit('seek', target)
    showLocalToast(deltaMs > 0 ? `快进 ${Math.round(deltaMs / 1000)}s` : `快退 ${Math.round(Math.abs(deltaMs) / 1000)}s`)
  },
  seekPercent: (ratio) => {
    reveal()
    emit('seek', Math.round(props.session.durationMs * ratio))
  },
  adjustVolume: (delta) => {
    reveal()
    emit('adjustVolume', delta)
  },
  toggleMute: () => {
    reveal()
    emit('toggleMute')
  },
  toggleFullscreen: () => {
    reveal()
    emit('fullscreen')
  },
  onEscape: () => {
    if (sidebar.value) {
      if (!props.pluginDetail) closeSidebar()
      return
    }
    if (props.fullscreen) emit('fullscreen')
  },
  stepSpeed: (delta) => {
    reveal()
    emit('stepRate', delta)
  },
  toggleDanmaku: () => {
    reveal()
    emit('toggleDanmaku')
  },
  setLoopA: () => {
    reveal()
    emit('setLoopA')
  },
  setLoopB: () => {
    reveal()
    emit('setLoopB')
  },
  clearLoop: () => {
    reveal()
    emit('clearLoop')
  },
  nextTrack: () => {
    reveal()
    emit('nextTrack')
  },
  prevTrack: () => {
    reveal()
    emit('prevTrack')
  },
  toggleHelp: () => {
    helpOpen.value = !helpOpen.value
  },
})

watch(playing, reveal)
watch(
  () => props.playbackBuffering,
  (buffering) => {
    loadingVisible.value = buffering
  },
  { immediate: true },
)
watch(
  () => props.covered,
  async (covered) => {
    if (covered) {
      composerFocused.value = false
      const active = document.activeElement
      sidebarFocus = active instanceof HTMLElement && panel.value?.contains(active) ? active : undefined
    } else if (sidebar.value) {
      await nextTick()
      if (sidebar.value && !props.covered) focusSidebar()
    }
  },
)
watch(
  () => props.pluginDetail,
  async (detail) => {
    if (detail) {
      const active = document.activeElement
      sidebarFocus = active instanceof HTMLElement && pluginList.value?.contains(active) ? active : undefined
      pluginScroll = panel.value?.scrollTop ?? 0
      sidebar.value = 'plugins'
      await nextTick()
      if (panel.value) panel.value.scrollTop = 0
    } else if (sidebar.value === 'plugins') {
      await nextTick()
      if (panel.value) panel.value.scrollTop = pluginScroll
      focusSidebar()
    }
  },
)
watch(
  () => props.session.sessionId,
  () => {
    cancelSeek()
    closeSidebar()
    reveal()
  },
)

onMounted(() => {
  document.addEventListener('keydown', documentKeydown)
  if (root.value) {
    containerWidth.value = Math.round(root.value.getBoundingClientRect().width)
    if (typeof ResizeObserver !== 'undefined') {
      widthObserver = new ResizeObserver((entries) => {
        const entry = entries[0]
        if (entry) containerWidth.value = Math.round(entry.contentRect.width)
      })
      widthObserver.observe(root.value)
    }
  }
  if (!props.covered) root.value?.focus({ preventScroll: true })
  reveal()
})

const removeBack = registerBackHandler(() => {
  if (props.covered) return false
  if (helpOpen.value) {
    helpOpen.value = false
    return true
  }
  if (props.pluginDetail || !sidebar.value) return false
  closeSidebar()
  return true
})

onBeforeUnmount(() => {
  document.removeEventListener('keydown', documentKeydown)
  removeDragWindowListeners()
  widthObserver?.disconnect()
  widthObserver = null
  clearTimeout(hideTimer)
  clearTimeout(tapTimer)
  clearTimeout(localToastTimer)
  clearTimeout(seekPendingTimer)
  removeBack()
})
</script>

<template>
  <section
    ref="root"
    class="player-page"
    :data-media-key="session.videoId"
    data-media-kind="player"
    :inert="covered"
    :class="{ 'controls-hidden': !showControls, embedded }"
    tabindex="0"
    aria-label="视频播放器"
    @pointermove="onRootPointerMove"
    @pointerdown="onRootPointerDown"
    @keydown="keydown"
    @focusin="reveal"
  >
    <div
      ref="stageSurface"
      class="stage-surface"
      @pointerdown="onStagePointerDown"
      @pointerup="onStagePointerUp"
      @click="onStageClick"
      @dblclick="onStageDblClick"
    >
      <WebVideoSurface
        :poster-url="posterUrl"
        :fullscreen="fullscreen"
        :epoch="epoch"
        :output-generation="outputGeneration"
        :width="videoWidth"
        :height="videoHeight"
        :session-key="`${session.videoId}:${session.partId}`"
        @error="emit('error', $event)"
      />
      <DanmakuOverlay
        v-if="danmakuSettings"
        :items="danmakuItems"
        :position-ms="session.positionMs"
        :playing="playing && !playbackBuffering"
        :rate="rate"
        :settings="danmakuSettings"
        :background-hidden="backgroundHidden"
        :latest-sent="latestSentDanmaku"
      />
    </div>

    <div
      class="overlay-top"
      :class="{ 'is-minimal': !showTopHeader }"
      :inert="!showControls || !!sidebar"
      @pointerdown.stop="reveal"
    >
      <template v-if="showTopHeader">
        <button class="player-button" aria-label="返回" @click="emit('back')"><ArrowLeft /></button>
        <span class="top-title">{{ session.title }}</span>
      </template>
      <div class="spacer"></div>
      <button class="player-button" aria-label="快捷键" @click="helpOpen = true"><CircleHelp /></button>
    </div>

    <Transition name="fade">
      <div v-if="loadingVisible" class="buffering" role="status" aria-label="正在加载">
        <span class="player-spinner" aria-hidden="true"></span>
      </div>
    </Transition>

    <Transition name="fade">
      <div v-if="activeHudToast" class="hud-toast" role="status" aria-live="polite">{{ activeHudToast }}</div>
    </Transition>

    <button
      v-if="!playbackBuffering && !playing && !playbackFailed && !sidebar"
      class="center-play"
      aria-label="播放"
      @click="emit('toggle')"
    >
      <Play fill="currentColor" />
    </button>

    <div v-if="playbackError" class="playback-error" role="alert">
      <span>{{ playbackError }}</span>
      <button v-if="playbackFailed" class="player-button" @click="emit('retry')">重试</button>
    </div>

    <Transition name="fade">
      <div
        v-if="autoNextTarget && autoNextSeconds > 0"
        class="auto-next-pill"
        role="status"
        @pointerdown.stop
      >
        <span class="auto-next-label">即将播放：{{ autoNextTarget.title }} ({{ autoNextSeconds }}s)</span>
        <button type="button" class="pill-btn primary" @click="emit('confirmAutoNext')">立即播放</button>
        <button type="button" class="pill-btn" @click="emit('cancelAutoNext')">取消</button>
      </div>
    </Transition>

    <div class="overlay-controls" :inert="!showControls" @pointerdown.stop="reveal">
      <div v-if="isWidePlayer" class="composer-inline-row">
        <DanmakuComposer
          variant="inline"
          :authenticated="authenticated"
          :sending="danmakuSending"
          :error="danmakuError"
          :restore-draft="danmakuRestoreDraft"
          @send="emit('sendDanmaku', $event)"
          @focus-change="onComposerFocusChange"
          @login="emit('login')"
        />
      </div>

      <div class="timeline" :style="{ '--played': `${progress}%`, '--buffered': `${bufferedPercent}%` }">
        <div class="timeline-track" aria-hidden="true">
          <div v-if="bufferedPercent > 0" class="timeline-buffered"></div>
          <div class="timeline-fill"></div>
          <div
            v-if="loopAPercent !== null && loopBPercent !== null"
            class="timeline-loop-range"
            :style="{ left: `${loopAPercent}%`, width: `${Math.max(0.5, loopBPercent - loopAPercent)}%` }"
          ></div>
          <span
            v-if="loopAPercent !== null"
            class="timeline-pin pin-a"
            :style="{ left: `${loopAPercent}%` }"
          ></span>
          <span
            v-if="loopBPercent !== null"
            class="timeline-pin pin-b"
            :style="{ left: `${loopBPercent}%` }"
          ></span>
        </div>
        <input
          type="range"
          min="0"
          :max="session.durationMs"
          :value="position"
          step="1000"
          aria-label="播放进度"
          :aria-valuetext="`${positionLabel} / ${session.durationLabel}`"
          @pointerdown="startDragSeek"
          @input="previewSeek"
          @change="commitSeek"
          @pointercancel="cancelSeek"
        />
      </div>

      <div class="control-row">
        <button
          v-if="canPrev"
          class="player-button track-nav"
          aria-label="上一首"
          @click="emit('prevTrack')"
        >
          <SkipBack />
        </button>
        <button class="player-button" :aria-label="playing ? '暂停' : '播放'" @click="emit('toggle')">
          <Pause v-if="playing" />
          <Play v-else />
        </button>
        <button
          v-if="canNext"
          class="player-button track-nav"
          aria-label="下一首"
          @click="emit('nextTrack')"
        >
          <SkipForward />
        </button>
        <span class="time">{{ positionLabel }}<span class="total-time"> / {{ session.durationLabel }}</span></span>
        <div class="spacer"></div>

        <div class="volume">
          <button
            class="player-button"
            :aria-label="volume > 0 ? '静音' : '取消静音'"
            @click="onMuteClick"
          >
            <Volume2 v-if="volume > 0" />
            <VolumeX v-else />
          </button>
          <input
            type="range"
            min="0"
            max="1"
            step="0.05"
            :value="volume"
            aria-label="音量"
            @input="emit('volume', Number(($event.target as HTMLInputElement).value))"
          />
        </div>

        <button
          class="player-button danmaku-toggle"
          aria-label="开关弹幕"
          :aria-pressed="resolvedDanmakuSettings.enabled"
          @click="emit('toggleDanmaku')"
        >
          <MessageSquare v-if="resolvedDanmakuSettings.enabled" />
          <MessageSquareOff v-else />
        </button>
        <button
          class="player-button danmaku-settings-btn"
          aria-label="弹幕设置"
          :aria-expanded="sidebar === 'danmaku'"
          @click="openSidebar('danmaku', $event)"
        >
          弹幕
        </button>
        <button
          class="player-button studio-eq-btn"
          :class="{ 'is-active': resolvedAudioEffects.enabled }"
          aria-label="均衡器"
          :aria-expanded="sidebar === 'eq'"
          @click="openSidebar('eq', $event)"
        >
          <SlidersHorizontal />
        </button>
        <button
          class="player-button studio-loop-btn"
          :class="{ 'is-active': loopActive }"
          aria-label="区间循环"
          :aria-expanded="sidebar === 'loop'"
          @click="openSidebar('loop', $event)"
        >
          <Repeat />
        </button>
        <button
          class="player-button queue-btn"
          aria-label="播放队列"
          :aria-expanded="sidebar === 'queue'"
          @click="openSidebar('queue', $event)"
        >
          <ListMusic />
        </button>
        <button
          class="player-button quality"
          aria-label="分辨率"
          :disabled="qualityPending || !videoQualities?.length"
          @click="openSidebar('quality', $event)"
        >
          {{ session.qualityLabel }}
        </button>
        <button
          class="player-button audio-quality"
          aria-label="音轨质量"
          :disabled="qualityPending || !audioQualities?.length"
          @click="openSidebar('audio', $event)"
        >
          {{ activeAudioQualityLabel }}
        </button>
        <button
          class="player-button speed"
          aria-label="播放速度"
          @click="openSidebar('speed', $event)"
        >
          {{ playbackRateLabel }}
        </button>
        <button
          class="player-button hub-btn"
          aria-label="播放器设置"
          :aria-expanded="sidebar === 'hub'"
          @click="openSidebar('hub', $event)"
        >
          <Settings />
        </button>
        <button
          ref="pluginButton"
          class="player-button"
          aria-label="插件列表"
          :aria-expanded="sidebar === 'plugins'"
          @click="openSidebar('plugins', $event)"
        >
          <MoreHorizontal />
        </button>
        <button
          class="player-button"
          :aria-label="fullscreen ? '退出全屏' : '全屏'"
          @click="emit('fullscreen')"
        >
          <Minimize2 v-if="fullscreen" />
          <Maximize2 v-else />
        </button>
      </div>

      <span v-if="qualityPending" class="quality-pending" role="status" aria-label="正在切换画质">
        <span class="player-spinner" aria-hidden="true"></span>
      </span>
    </div>

    <Transition name="fade">
      <button
        v-if="sidebar"
        class="sidebar-dismiss"
        tabindex="-1"
        aria-label="关闭播放器设置"
        @click="closeSidebar"
      ></button>
    </Transition>

    <Transition name="panel">
      <aside
        v-if="sidebar"
        ref="panel"
        class="plugin-panel"
        role="dialog"
        aria-modal="true"
        :aria-label="sidebar === 'plugins' ? '播放器插件' : title"
      >
        <header v-if="!pluginDetail || sidebar !== 'plugins'">
          <div class="sidebar-title-group">
            <button
              v-if="sidebarFromHub && sidebar !== 'hub'"
              type="button"
              class="player-button hub-back-btn"
              aria-label="返回设置列表"
              @click="backToHub"
            >
              <ArrowLeft />
            </button>
            <h2>{{ title }}</h2>
          </div>
          <button class="player-button" aria-label="关闭插件" @click="closeSidebar"><X /></button>
        </header>
        <button v-else class="player-button detail-close" aria-label="关闭插件" @click="closeSidebar">
          <X />
        </button>

        <div v-if="sidebar === 'hub'" class="hub-list">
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
              aria-label="侧栏音量"
              @update:model-value="emit('volume', $event)"
            />
          </div>

          <button type="button" class="hub-row" @click="openSidebar('danmaku', undefined, true)">
            <span>弹幕设置与发送</span>
            <span class="hub-meta">{{ resolvedDanmakuSettings.enabled ? `已开 · ${effectiveDanmakuCount}` : '已关' }}</span>
            <ChevronRight />
          </button>
          <button type="button" class="hub-row" @click="openSidebar('eq', undefined, true)">
            <span>均衡器与音效</span>
            <span class="hub-meta">{{ resolvedAudioEffects.enabled ? '已开启' : '未开启' }}</span>
            <ChevronRight />
          </button>
          <button type="button" class="hub-row" @click="openSidebar('loop', undefined, true)">
            <span>A-B 区间循环</span>
            <span class="hub-meta">{{ loopActive ? `已循环 ${loopCount} 次` : '未设置' }}</span>
            <ChevronRight />
          </button>
          <button type="button" class="hub-row" @click="openSidebar('queue', undefined, true)">
            <span>播放队列与分 P</span>
            <span class="hub-meta">{{ queueItems.length ? `${queueItems.length} 首` : `${parts.length} P` }}</span>
            <ChevronRight />
          </button>
          <button
            type="button"
            class="hub-row"
            :disabled="qualityPending || !videoQualities?.length"
            @click="openSidebar('quality', undefined, true)"
          >
            <span>分辨率</span>
            <span class="hub-meta">{{ session.qualityLabel }}</span>
            <ChevronRight />
          </button>
          <button
            type="button"
            class="hub-row"
            :disabled="qualityPending || !audioQualities?.length"
            @click="openSidebar('audio', undefined, true)"
          >
            <span>音轨质量</span>
            <span class="hub-meta">{{ activeAudioQualityLabel }}</span>
            <ChevronRight />
          </button>
          <button type="button" class="hub-row" @click="openSidebar('speed', undefined, true)">
            <span>播放速度</span>
            <span class="hub-meta">{{ playbackRateLabel }}</span>
            <ChevronRight />
          </button>
          <button type="button" class="hub-row" @click="openSidebar('plugins', undefined, true)">
            <span>播放器插件</span>
            <span class="hub-meta">人声分离等</span>
            <ChevronRight />
          </button>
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

        <EqPanel
          v-else-if="sidebar === 'eq'"
          :model-value="resolvedAudioEffects"
          @update:model-value="emit('updateAudioEffects', $event)"
        />

        <DanmakuPanel
          v-else-if="sidebar === 'danmaku'"
          :model-value="resolvedDanmakuSettings"
          :count="effectiveDanmakuCount"
          :show-composer="!isWidePlayer"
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
          @set-a="emit('setLoopA')"
          @set-b="emit('setLoopB')"
          @clear="emit('clearLoop')"
          @nudge-a="emit('nudgeLoopA', $event)"
          @nudge-b="emit('nudgeLoopB', $event)"
          @rate="emit('rate', $event)"
        />

        <PlayerQueuePanel
          v-else-if="sidebar === 'queue'"
          :parts="parts"
          :active-part-id="session.partId"
          :queue-items="queueItems"
          :current-queue-index="currentQueueIndex"
          :play-mode="playMode"
          :auto-next="autoNext"
          @select-part="emit('selectPart', $event)"
          @select-queue-item="emit('selectQueueItem', $event)"
          @remove-queue-item="emit('removeQueueItem', $event)"
          @cycle-play-mode="emit('cyclePlayMode')"
          @toggle-auto-next="emit('toggleAutoNext', $event)"
          @clear-queue="emit('clearQueue')"
        />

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

    <Transition name="dialog-motion">
      <ShortcutHelpDialog v-if="helpOpen" @close="helpOpen = false" />
    </Transition>
  </section>
</template>

<style scoped>
.player-page { position: fixed; inset: 0; width: 100%; height: 100dvh; container: player / inline-size; overflow: clip; outline: none; color: #fff; background: #000; }
.player-page.embedded { position: absolute; height: 100%; }
.stage-surface { position: absolute; inset: 0; width: 100%; height: 100%; }
.overlay-top { position: absolute; z-index: 2; top: 0; left: 0; right: 0; display: flex; align-items: center; gap: 0.75rem; padding: max(0.75rem, env(safe-area-inset-top)) max(1rem, env(safe-area-inset-right)) 3rem max(1rem, env(safe-area-inset-left)); background: linear-gradient(to bottom, #000c, transparent); }
.overlay-top.is-minimal { background: transparent; padding-bottom: 0.5rem; pointer-events: none; }
.overlay-top.is-minimal .player-button { pointer-events: auto; }
.top-title { max-width: 72%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: 0.8rem; opacity: 0.85; }
.player-button { position: relative; display: inline-flex; align-items: center; justify-content: center; min-width: 2.5rem; min-height: 2.5rem; padding: 0.4rem; border: 0; border-radius: 0.25rem; color: inherit; background: transparent; font: inherit; font-size: 0.75rem; cursor: pointer; flex-shrink: 0; transition: background var(--motion-duration) var(--motion-easing); }
.player-button:hover { background: #ffffff18; }
.player-button:disabled { opacity: 0.45; cursor: default; }
.player-button svg { width: 1.15rem; height: 1.15rem; }
.player-button.is-active::after { content: ''; position: absolute; bottom: 0.3rem; left: 50%; width: 0.28rem; height: 0.28rem; transform: translateX(-50%); border-radius: 50%; background: #fff; }
.player-button:focus-visible, .player-option:focus-visible, .pill-btn:focus-visible, .hub-row:focus-visible { outline: 2px solid #fffa; outline-offset: 2px; }
.overlay-controls { pointer-events: none; position: absolute; z-index: 6; bottom: 0; left: 0; right: 0; padding: 3.75rem max(1.25rem, env(safe-area-inset-right)) max(0.5rem, env(safe-area-inset-bottom)) max(1.25rem, env(safe-area-inset-left)); background: linear-gradient(to bottom, transparent, #000d); }
.overlay-controls > .composer-inline-row, .overlay-controls > .timeline, .overlay-controls > .control-row, .overlay-controls > .quality-pending { pointer-events: auto; }
.controls-hidden .overlay-controls > .composer-inline-row, .controls-hidden .overlay-controls > .timeline, .controls-hidden .overlay-controls > .control-row, .controls-hidden .overlay-controls > .quality-pending { pointer-events: none; }
.composer-inline-row { display: flex; justify-content: center; margin-bottom: 0.3rem; }
.timeline { position: relative; height: 2.5rem; width: 100%; margin-bottom: -0.25rem; }
.timeline-track { position: absolute; inset: calc(50% - 0.1rem) 0 auto; height: 0.2rem; border-radius: 1rem; overflow: visible; background: #ffffff38; }
.timeline-buffered { position: absolute; inset: 0 auto 0 0; width: var(--buffered, 0%); border-radius: 1rem; background: #ffffff4a; }
.timeline-fill { position: relative; width: 100%; height: 100%; border-radius: 1rem; background: linear-gradient(to right, #24cfd0 0%, #34d481 100%); clip-path: inset(0 calc(100% - var(--played)) 0 0); }
.timeline-loop-range { position: absolute; top: -0.05rem; height: 0.3rem; border-radius: 1rem; background: #ffffffcc; pointer-events: none; }
.timeline-pin { position: absolute; top: 50%; width: 0.15rem; height: 0.7rem; transform: translate(-50%, -50%); border-radius: 1px; background: #fff; pointer-events: none; }
.timeline input { -webkit-appearance: none; appearance: none; position: absolute; inset: 0; width: 100%; height: 100%; margin: 0; cursor: pointer; background: transparent; }
.timeline input::-webkit-slider-runnable-track { height: 0.2rem; background: transparent; }
.timeline input::-webkit-slider-thumb { -webkit-appearance: none; width: 0.85rem; height: 0.85rem; margin-top: -0.325rem; border: 0; border-radius: 50%; background: #fff; opacity: 0; transition: opacity var(--motion-duration) var(--motion-easing); }
.timeline:hover input::-webkit-slider-thumb, .timeline input:focus-visible::-webkit-slider-thumb { opacity: 1; }
.timeline input::-moz-range-track { height: 0.2rem; background: transparent; }
.timeline input::-moz-range-thumb { width: 0.85rem; height: 0.85rem; border: 0; border-radius: 50%; background: #fff; }
.control-row { display: flex; align-items: center; gap: 0.2rem; min-width: 0; overflow: hidden; }
.time { display: inline-block; width: 6.5rem; font-size: 0.75rem; white-space: nowrap; font-variant-numeric: tabular-nums; color: #eee; flex-shrink: 0; }
.spacer { flex: 1; min-width: 0.25rem; }
.volume { display: flex; align-items: center; flex-shrink: 0; }
.volume input { width: 4rem; accent-color: #fff; }
.hub-btn { display: none; }
.center-play { position: absolute; z-index: 2; inset: 50% auto auto 50%; transform: translate(-50%, -50%); width: 4rem; height: 4rem; padding: 0; display: grid; place-items: center; color: #fff; background: #0005; border: 0; border-radius: 50%; cursor: pointer; }
.center-play svg { width: 1.8rem; height: 1.8rem; }
.buffering { position: absolute; z-index: 3; inset: 0; display: grid; place-items: center; pointer-events: none; }
.player-spinner { display: inline-block; width: 2rem; height: 2rem; border: 2px solid #ffffff50; border-top-color: #fff; border-radius: 50%; animation: player-spin var(--motion-loading-duration, 0.9s) linear infinite; }
.quality-pending { position: absolute; right: 1rem; bottom: 5rem; }
.quality-pending .player-spinner { width: 1rem; height: 1rem; }
.playback-error { position: absolute; z-index: 4; top: 5rem; left: 50%; transform: translateX(-50%); display: flex; align-items: center; gap: 1rem; width: max-content; max-width: 85%; padding: 0.5rem 1rem; background: #191919eb; color: #eee; border-radius: 0.25rem; font-size: 0.8rem; }
.hud-toast { position: absolute; z-index: 4; top: 50%; left: 50%; transform: translate(-50%, -50%); padding: 0.45rem 0.9rem; border: 1px solid #ffffff24; border-radius: 0.25rem; background: #000000cc; color: #f5f5f5; font-size: 0.82rem; font-variant-numeric: tabular-nums; pointer-events: none; white-space: nowrap; }
.auto-next-pill { position: absolute; z-index: 7; right: max(1.25rem, env(safe-area-inset-right)); bottom: 5.5rem; display: flex; align-items: center; gap: 0.55rem; max-width: calc(100% - 2.5rem); padding: 0.5rem 0.75rem; border: 1px solid #ffffff28; border-radius: 0.25rem; background: #111111e6; color: #f5f5f5; font-size: 0.78rem; }
.auto-next-label { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; max-width: 15rem; font-variant-numeric: tabular-nums; }
.pill-btn { min-height: 2rem; padding: 0.2rem 0.6rem; border: 1px solid #ffffff38; border-radius: 0.25rem; background: transparent; color: #f5f5f5; font: inherit; font-size: 0.74rem; cursor: pointer; white-space: nowrap; }
.pill-btn.primary { background: #f5f5f5; border-color: #f5f5f5; color: #111; }
.overlay-top, .overlay-controls { transition: opacity var(--motion-duration) var(--motion-easing), translate var(--motion-duration) var(--motion-easing); }
.controls-hidden .overlay-top { translate: 0 -0.5rem; }
.controls-hidden .overlay-controls { translate: 0 0.5rem; }
.controls-hidden { cursor: none; }
.controls-hidden .overlay-top, .controls-hidden .overlay-controls { opacity: 0; pointer-events: none; }
.sidebar-dismiss { position: absolute; z-index: 5; inset: 0; width: 100%; border: 0; border-radius: 0; background: #0002; cursor: default; }
.sidebar-dismiss:hover { background: #0002; }
.plugin-panel { --ink: #f5f5f5; --muted: #b4b4b4; --line: #ffffff20; --surface: #191919; --soft: #ffffff12; --focus: #ddd; position: absolute; z-index: 7; top: 0; bottom: 0; right: 0; width: min(22rem, 90%); overflow: auto; overscroll-behavior: contain; scrollbar-gutter: stable; padding: max(1.5rem, env(safe-area-inset-top)) 1.5rem max(1.5rem, env(safe-area-inset-bottom)); background: #000d; color: var(--ink); color-scheme: dark; }
.plugin-panel > header { display: flex; align-items: center; justify-content: space-between; margin-bottom: 1.25rem; }
.sidebar-title-group { display: flex; align-items: center; gap: 0.35rem; min-width: 0; }
.hub-back-btn { margin-left: -0.5rem; }
.plugin-panel h2 { font-size: 0.95rem; margin: 0; }
.plugin-panel > header button:last-child { margin-right: -0.5rem; }
.detail-close { position: absolute; z-index: 2; right: 1rem; top: max(1.25rem, env(safe-area-inset-top)); }
.plugin-detail { min-width: 0; }
.hub-list { display: grid; gap: 0.25rem; }
.hub-volume { display: grid; gap: 0.2rem; padding-bottom: 0.75rem; border-bottom: 1px solid var(--line); }
.hub-volume-header { display: flex; align-items: center; justify-content: space-between; font-size: 0.82rem; }
.hub-row { display: flex; align-items: center; gap: 0.65rem; width: 100%; min-height: 3.1rem; padding: 0.5rem 0.25rem; border: 0; border-bottom: 1px solid var(--line); background: transparent; color: var(--ink); font: inherit; font-size: 0.85rem; text-align: left; cursor: pointer; }
.hub-row:hover { background: var(--soft); }
.hub-row:disabled { opacity: 0.45; cursor: default; }
.hub-row > span:first-child { flex: 1; }
.hub-row svg { width: 1rem; height: 1rem; color: var(--muted); flex-shrink: 0; }
.hub-meta { color: var(--muted); font-size: 0.75rem; font-variant-numeric: tabular-nums; }
.player-option { display: flex; align-items: center; justify-content: space-between; width: 100%; min-height: 3.5rem; padding: 0.75rem 0; border: 0; border-bottom: 1px solid var(--line); background: transparent; color: inherit; text-align: left; font: inherit; font-size: 0.85rem; cursor: pointer; }
.player-option:hover { background: var(--soft); }
.player-option svg { width: 1rem; height: 1rem; }
@keyframes player-spin { to { transform: rotate(360deg); } }
.plugin-content { display: grid; min-width: 0; }
.plugin-content > div { grid-area: 1/1; min-width: 0; align-self: start; }
.plugin-content:not(.is-detail) .content-motion-enter-from { transform: translateX(-0.5rem); }
.plugin-content:not(.is-detail) .content-motion-leave-to { transform: translateX(0.75rem); }
@media (prefers-reduced-motion: reduce) { .player-spinner { animation: none; } }
@media (pointer: coarse) { .timeline input::-webkit-slider-thumb { opacity: 1; } }

/* Inline Pad & Laptop Medium (<= 860px): <= 8 crisp controls, ZERO overflow even with prev/next; secondary controls via Settings Hub */
@container player (max-width: 860px) {
  .overlay-controls { padding: 3.25rem 0.75rem max(0.45rem, env(safe-area-inset-bottom)); }
  .control-row { gap: 0.1rem; }
  .time { width: 5.4rem; font-size: 0.7rem; }
  .volume input,
  .danmaku-settings-btn,
  .studio-loop-btn,
  .queue-btn,
  .quality,
  .audio-quality,
  .speed,
  .track-nav { display: none; }
  .hub-btn { display: inline-flex; }
  .plugin-panel { padding: 1.25rem; }
  .top-title { font-size: 0.75rem; }
}

/* Phone (<= 520px): <= 6 crisp controls, ZERO horizontal overflow even at 320px */
@container player (max-width: 520px) {
  .overlay-controls { padding: 2.75rem 0.5rem max(0.35rem, env(safe-area-inset-bottom)); }
  .time { width: 2.6rem; }
  .total-time,
  .volume,
  .studio-eq-btn { display: none; }
}
</style>
