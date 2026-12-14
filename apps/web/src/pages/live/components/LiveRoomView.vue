<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import {
  ArrowDown,
  ArrowLeft,
  ChevronDown,
  ChevronUp,
  Maximize,
  MessageSquare,
  Minimize,
  Pause,
  Play,
  Radio,
  RotateCw,
  Send,
  Sun,
  User,
  UserCheck,
  UserPlus,
  Volume2,
  VolumeX,
  X,
} from '@lucide/vue'
import DanmakuOverlay from '@/components/player/DanmakuOverlay.vue'
import { UiButton, UiIconButton, UiSkeleton, UiSpinner } from '@/components/ui'
import LiveFollowedDrawer from '@/pages/live/components/LiveFollowedDrawer.vue'
import type { LiveRoomViewModel } from '@/pages/live/hooks/useLiveRoomPage'

const CONTROLS_IDLE_MS = 2500
const GESTURE_EDGE_GUARD_PX = 28
const GESTURE_MOVE_THRESHOLD_PX = 12
const GESTURE_AXIS_RATIO = 1.25
const GESTURE_HUD_FADE_MS = 400
const MIN_STAGE_BRIGHTNESS = 0.15

type LiveGestureMode = 'idle' | 'pending' | 'brightness' | 'volume'

interface LiveGestureStart {
  pointerId: number
  x: number
  y: number
  startVolume: number
  startBrightness: number
  stageHeight: number
  relX: number
}

const props = defineProps<{
  model: LiveRoomViewModel
  attachVideo: (el: HTMLVideoElement | null) => void
}>()

const emit = defineEmits<{
  back: []
  retry: []
  togglePause: []
  reloadStream: []
  switchLine: [index: number]
  selectQuality: [qn: number]
  setVolume: [volume: number]
  toggleMute: []
  toggleDanmaku: []
  toggleFullscreen: []
  updateChatDraft: [value: string]
  sendChat: []
  toggleFollow: []
  openAnchorSpace: []
  openFollowedDrawer: []
  closeFollowedDrawer: []
  refreshFollowedDrawer: []
  loadMoreFollowedRooms: []
  switchFollowedRoom: [roomId: number]
  goLogin: []
}>()

const NARROW_SHEET_MEDIA = '(max-width: 600px)'

const videoRef = ref<HTMLVideoElement | null>(null)
const chatListRef = ref<HTMLElement | null>(null)
const stageRef = ref<HTMLElement | null>(null)
const sheetRef = ref<HTMLElement | null>(null)
const descTextRef = ref<HTMLElement | null>(null)
const pinnedToBottom = ref(true)
const avatarBroken = ref(false)
const qualityMenuOpen = ref(false)
const lineMenuOpen = ref(false)
const descExpanded = ref(false)
const descOverflowing = ref(false)
const isNarrowViewport = ref(false)
const controlsVisible = ref(true)
const controlsFocused = ref(false)
const stageBrightness = ref(1)
const gestureMode = ref<LiveGestureMode>('idle')
const gestureHud = ref<{ kind: 'brightness' | 'volume'; percent: number } | null>(null)

let hideTimer: ReturnType<typeof setTimeout> | null = null
let gestureHudTimer: ReturnType<typeof setTimeout> | null = null
let gestureStart: LiveGestureStart | null = null
let gestureCapturedPointerId: number | null = null
let suppressVideoClickUntil = 0
let lastEmittedGestureVolume = -1
const activePointers = new Set<number>()
let windowKeydownAttached = false
let narrowMql: MediaQueryList | null = null
let descResizeObserver: ResizeObserver | null = null

const effectiveVolume = computed(() => (props.model.muted ? 0 : Math.max(0, Math.min(1, props.model.volume))))
const volumeFillPercent = computed(() => `${Math.round(effectiveVolume.value * 100)}%`)
const trimmedDescription = computed(() => (props.model.detail?.description ?? '').trim())
const stageDimmerOpacity = computed(() =>
  props.model.fullscreen
    ? Math.max(0, Math.min(0.78, (1 - stageBrightness.value) * 0.78))
    : 0,
)

const shouldKeepControlsVisible = computed(
  () =>
    !props.model.isLive
    || props.model.paused
    || qualityMenuOpen.value
    || lineMenuOpen.value
    || controlsFocused.value,
)

const controlsShown = computed(() => controlsVisible.value || shouldKeepControlsVisible.value)

function clearHideTimer() {
  if (hideTimer !== null) {
    clearTimeout(hideTimer)
    hideTimer = null
  }
}

function scheduleHide(delayMs = CONTROLS_IDLE_MS) {
  clearHideTimer()
  if (shouldKeepControlsVisible.value) return
  hideTimer = setTimeout(() => {
    hideTimer = null
    if (!shouldKeepControlsVisible.value) {
      controlsVisible.value = false
    }
  }, delayMs)
}

function revealControls() {
  controlsVisible.value = true
  scheduleHide()
}

function clearGestureHudTimer() {
  if (gestureHudTimer !== null) {
    clearTimeout(gestureHudTimer)
    gestureHudTimer = null
  }
}

function scheduleGestureHudFade() {
  clearGestureHudTimer()
  gestureHudTimer = setTimeout(() => {
    gestureHud.value = null
    gestureHudTimer = null
  }, GESTURE_HUD_FADE_MS)
}

function releaseStageGestureCapture(pointerId?: number) {
  const targetId = pointerId ?? gestureCapturedPointerId
  if (targetId === null) return
  if (gestureCapturedPointerId === targetId) {
    gestureCapturedPointerId = null
  }
  const el = stageRef.value
  if (el && typeof el.releasePointerCapture === 'function') {
    try {
      if (typeof el.hasPointerCapture !== 'function' || el.hasPointerCapture(targetId)) {
        el.releasePointerCapture(targetId)
      }
    } catch {
      // Ignore synthetic PointerEvent capture mismatch
    }
  }
}

function cancelStageGesture(hideHud = false) {
  releaseStageGestureCapture()
  gestureStart = null
  gestureMode.value = 'idle'
  lastEmittedGestureVolume = -1
  if (hideHud) {
    clearGestureHudTimer()
    gestureHud.value = null
  } else if (gestureHud.value) {
    scheduleGestureHudFade()
  }
}

function isInEdgeGuard(clientX: number, clientY: number, rect: DOMRect | null): boolean {
  if (!rect || rect.width <= 0 || rect.height <= 0) return false
  return (
    clientX - rect.left < GESTURE_EDGE_GUARD_PX
    || rect.right - clientX < GESTURE_EDGE_GUARD_PX
    || clientY - rect.top < GESTURE_EDGE_GUARD_PX
    || rect.bottom - clientY < GESTURE_EDGE_GUARD_PX
  )
}

function onStagePointerDown(event: PointerEvent) {
  if (event.pointerType !== 'touch' && event.pointerType !== 'pen') return
  activePointers.add(event.pointerId)
  if (activePointers.size > 1) {
    cancelStageGesture(true)
    return
  }
  if (
    !props.model.fullscreen
    || !props.model.enablePlayerGestures
    || !props.model.isLive
    || Boolean(props.model.streamError)
  ) {
    return
  }
  const target = event.target as Element | null
  if (target?.closest('.live-controls, .stage-offline-overlay, button, input, a, [role="menu"]')) {
    return
  }
  const rect = stageRef.value?.getBoundingClientRect() ?? null
  if (isInEdgeGuard(event.clientX, event.clientY, rect)) {
    return
  }

  clearGestureHudTimer()
  const stageHeight =
    rect && rect.height > 0
      ? rect.height
      : typeof window !== 'undefined' && window.innerHeight > 0
        ? window.innerHeight
        : 360
  const relX =
    rect && rect.width > 0
      ? Math.max(0, Math.min(1, (event.clientX - rect.left) / rect.width))
      : 0.5
  gestureMode.value = 'pending'
  gestureStart = {
    pointerId: event.pointerId,
    x: event.clientX,
    y: event.clientY,
    startVolume: effectiveVolume.value,
    startBrightness: stageBrightness.value,
    stageHeight,
    relX,
  }
  lastEmittedGestureVolume = -1
}

function onStagePointerMove(event: PointerEvent) {
  if (event.pointerType === 'mouse') {
    revealControls()
    return
  }

  if (!gestureStart || event.pointerId !== gestureStart.pointerId) {
    revealControls()
    return
  }

  const dx = event.clientX - gestureStart.x
  const dy = event.clientY - gestureStart.y

  if (gestureMode.value === 'pending') {
    if (Math.hypot(dx, dy) <= GESTURE_MOVE_THRESHOLD_PX) return
    // Live streams have NO horizontal seek: only vertical brightness (left) / volume (right)
    if (Math.abs(dy) >= Math.abs(dx) * GESTURE_AXIS_RATIO) {
      gestureMode.value = gestureStart.relX < 0.5 ? 'brightness' : 'volume'
      suppressVideoClickUntil = Date.now() + 400
      lineMenuOpen.value = false
      qualityMenuOpen.value = false
      const el = stageRef.value
      if (el && typeof el.setPointerCapture === 'function') {
        try {
          el.setPointerCapture(event.pointerId)
          gestureCapturedPointerId = event.pointerId
        } catch {
          // Ignore synthetic PointerEvent capture rejection
        }
      }
    } else {
      cancelStageGesture(false)
      return
    }
  }

  const dragDistance = Math.max(140, gestureStart.stageHeight * 0.65)
  const deltaRatio = -dy / dragDistance

  if (gestureMode.value === 'brightness') {
    const next = Math.max(MIN_STAGE_BRIGHTNESS, Math.min(1, gestureStart.startBrightness + deltaRatio))
    stageBrightness.value = next
    gestureHud.value = { kind: 'brightness', percent: Math.round(next * 100) }
  } else if (gestureMode.value === 'volume') {
    const next = Math.max(0, Math.min(1, gestureStart.startVolume + deltaRatio))
    const rounded = Math.round(next * 100) / 100
    gestureHud.value = { kind: 'volume', percent: Math.round(rounded * 100) }
    if (Math.abs(rounded - lastEmittedGestureVolume) >= 0.01) {
      lastEmittedGestureVolume = rounded
      emit('setVolume', rounded)
    }
  }
}

function onStagePointerUp(event: PointerEvent) {
  activePointers.delete(event.pointerId)
  if (!gestureStart || event.pointerId !== gestureStart.pointerId) return
  const wasActiveDrag = gestureMode.value === 'brightness' || gestureMode.value === 'volume'
  if (wasActiveDrag) {
    suppressVideoClickUntil = Date.now() + 350
  }
  cancelStageGesture(!wasActiveDrag)
}

function onStagePointerCancel(event: PointerEvent) {
  activePointers.delete(event.pointerId)
  if (!gestureStart || event.pointerId !== gestureStart.pointerId) return
  cancelStageGesture(false)
}

function onStageLostPointerCapture(event: PointerEvent) {
  // Sprint 15 S15-UX1-01 guard: ignore bubbled child capture loss (e.g. volume slider)
  if (event.target !== event.currentTarget) return
  if (gestureCapturedPointerId !== null && event.pointerId === gestureCapturedPointerId) {
    activePointers.delete(event.pointerId)
    cancelStageGesture(false)
  }
}

function onStagePointerLeave(event: PointerEvent) {
  if (event.pointerType === 'mouse' && !shouldKeepControlsVisible.value) {
    scheduleHide(550)
  }
}

function onStageFocusIn() {
  controlsFocused.value = true
  controlsVisible.value = true
  clearHideTimer()
}

const activeMenuSheetKind = computed<'quality' | 'line' | null>(() => {
  if (!isNarrowViewport.value) return null
  if (qualityMenuOpen.value) return 'quality'
  if (lineMenuOpen.value) return 'line'
  return null
})

function hasBlockingModalOnTop(): boolean {
  if (props.model.followedDrawer?.open) return true
  if (typeof document === 'undefined') return false
  return Boolean(document.querySelector('dialog[open], [role="dialog"][aria-modal="true"]'))
}

function closeStageMenus(reschedule = true) {
  qualityMenuOpen.value = false
  lineMenuOpen.value = false
  if (reschedule) scheduleHide()
}

function onStageFocusOut(event: FocusEvent) {
  const nextTarget = event.relatedTarget
  if (
    nextTarget instanceof Node
    && (stageRef.value?.contains(nextTarget) || sheetRef.value?.contains(nextTarget))
  ) {
    return
  }
  controlsFocused.value = false
  if (activeMenuSheetKind.value !== null) {
    return
  }
  closeStageMenus(true)
}

function onStageKeydown(event: KeyboardEvent) {
  if (event.key !== 'Escape' || event.defaultPrevented) return
  if (qualityMenuOpen.value || lineMenuOpen.value) {
    event.preventDefault()
    event.stopPropagation()
    closeStageMenus(true)
    return
  }
  if (props.model.fullscreen && !hasBlockingModalOnTop()) {
    event.preventDefault()
    event.stopPropagation()
    emit('toggleFullscreen')
  }
}

function onWindowKeydown(event: KeyboardEvent) {
  if (event.key !== 'Escape' || event.defaultPrevented) return
  if (qualityMenuOpen.value || lineMenuOpen.value) {
    event.preventDefault()
    event.stopPropagation()
    closeStageMenus(true)
    return
  }
  if (!props.model.fullscreen) return
  if (hasBlockingModalOnTop()) return
  event.preventDefault()
  event.stopPropagation()
  emit('toggleFullscreen')
}

function syncWindowKeydownListener() {
  if (typeof window === 'undefined') return
  const shouldListen = props.model.fullscreen || qualityMenuOpen.value || lineMenuOpen.value
  if (shouldListen && !windowKeydownAttached) {
    window.addEventListener('keydown', onWindowKeydown)
    windowKeydownAttached = true
  } else if (!shouldListen && windowKeydownAttached) {
    window.removeEventListener('keydown', onWindowKeydown)
    windowKeydownAttached = false
  }
}

function updateNarrowViewport() {
  if (typeof window === 'undefined') {
    isNarrowViewport.value = false
    return
  }
  const mqlMatch = narrowMql ? narrowMql.matches : false
  const widthMatch = Number.isFinite(window.innerWidth) && window.innerWidth > 0 && window.innerWidth <= 600
  isNarrowViewport.value = mqlMatch || widthMatch
}

function measureDescOverflow() {
  const text = trimmedDescription.value
  if (!text) {
    descOverflowing.value = false
    return
  }
  if (text.includes('\n')) {
    descOverflowing.value = true
    return
  }
  const el = descTextRef.value
  if (!el || descExpanded.value) return
  if (el.clientHeight > 0 || el.clientWidth > 0) {
    descOverflowing.value = el.scrollHeight > el.clientHeight + 1 || el.scrollWidth > el.clientWidth + 1
  } else {
    descOverflowing.value = false
  }
}

function toggleDescExpanded() {
  descExpanded.value = !descExpanded.value
  if (!descExpanded.value) {
    void nextTick(() => {
      measureDescOverflow()
    })
  }
}

function toggleLineMenu() {
  const next = !lineMenuOpen.value
  lineMenuOpen.value = next
  if (next) qualityMenuOpen.value = false
  revealControls()
}

function toggleQualityMenu() {
  const next = !qualityMenuOpen.value
  qualityMenuOpen.value = next
  if (next) lineMenuOpen.value = false
  revealControls()
}

function chooseLine(index: number) {
  lineMenuOpen.value = false
  emit('switchLine', index)
  scheduleHide()
}

function onVideoClick() {
  if (Date.now() < suppressVideoClickUntil) return
  if (qualityMenuOpen.value || lineMenuOpen.value) {
    qualityMenuOpen.value = false
    lineMenuOpen.value = false
    scheduleHide()
    return
  }
  if (!controlsShown.value) {
    revealControls()
  } else if (!shouldKeepControlsVisible.value) {
    clearHideTimer()
    controlsVisible.value = false
  }
}

watch(videoRef, (el) => {
  props.attachVideo(el)
}, { immediate: true })

watch(() => props.model.detail?.avatarUrl, () => {
  avatarBroken.value = false
})

watch(() => props.model.roomId, () => {
  descExpanded.value = false
  lineMenuOpen.value = false
  qualityMenuOpen.value = false
  stageBrightness.value = 1
  cancelStageGesture(true)
})

watch(() => props.model.fullscreen, (isFs) => {
  if (!isFs) {
    stageBrightness.value = 1
    cancelStageGesture(true)
  }
})

watch(
  [() => props.model.fullscreen, () => qualityMenuOpen.value, () => lineMenuOpen.value] as const,
  () => {
    syncWindowKeydownListener()
  },
  { immediate: true },
)

watch(
  [trimmedDescription, descTextRef, () => props.model.fullscreen] as const,
  ([, el]) => {
    descResizeObserver?.disconnect()
    if (el && typeof ResizeObserver !== 'undefined') {
      if (!descResizeObserver) {
        descResizeObserver = new ResizeObserver(() => {
          measureDescOverflow()
        })
      }
      descResizeObserver.observe(el)
    }
    void nextTick(() => {
      measureDescOverflow()
    })
  },
  { immediate: true },
)

watch(shouldKeepControlsVisible, (keep) => {
  if (keep) {
    clearHideTimer()
    controlsVisible.value = true
  } else {
    scheduleHide()
  }
})

watch(
  () => props.model.messages.length,
  () => {
    if (!pinnedToBottom.value) return
    void nextTick(() => {
      const el = chatListRef.value
      if (el) el.scrollTop = el.scrollHeight
    })
  },
)

onMounted(() => {
  if (typeof window !== 'undefined') {
    if (typeof window.matchMedia === 'function') {
      narrowMql = window.matchMedia(NARROW_SHEET_MEDIA)
      if (typeof narrowMql.addEventListener === 'function') {
        narrowMql.addEventListener('change', updateNarrowViewport)
      }
    }
    window.addEventListener('resize', updateNarrowViewport)
    updateNarrowViewport()
  }
  syncWindowKeydownListener()
  void nextTick(() => {
    measureDescOverflow()
  })
  scheduleHide()
})

onBeforeUnmount(() => {
  clearHideTimer()
  cancelStageGesture(true)
  activePointers.clear()
  if (typeof window !== 'undefined') {
    if (windowKeydownAttached) {
      window.removeEventListener('keydown', onWindowKeydown)
      windowKeydownAttached = false
    }
    window.removeEventListener('resize', updateNarrowViewport)
  }
  if (narrowMql && typeof narrowMql.removeEventListener === 'function') {
    narrowMql.removeEventListener('change', updateNarrowViewport)
  }
  narrowMql = null
  descResizeObserver?.disconnect()
  descResizeObserver = null
})

function onChatScroll() {
  const el = chatListRef.value
  if (!el) return
  const distanceFromBottom = el.scrollHeight - el.scrollTop - el.clientHeight
  pinnedToBottom.value = distanceFromBottom <= 36
}

function scrollToBottom() {
  const el = chatListRef.value
  if (el) el.scrollTop = el.scrollHeight
  pinnedToBottom.value = true
}

function currentQualityLabel(): string {
  const found = props.model.acceptQn.find((opt) => opt.qn === props.model.currentQn)
  return found?.label ?? '原画'
}

function chooseQuality(qn: number) {
  qualityMenuOpen.value = false
  emit('selectQuality', qn)
  scheduleHide()
}
</script>

<template>
  <section class="live-room-page" :class="{ 'is-fullscreen': model.fullscreen }" aria-label="直播间">
    <div v-if="!model.fullscreen" class="room-topbar">
      <UiIconButton class="icon-button room-back-btn" aria-label="返回" @click="emit('back')">
        <ArrowLeft aria-hidden="true" />
      </UiIconButton>
      <span class="room-topbar-title">{{ model.detail?.title || `直播间 ${model.roomId}` }}</span>
      <button
        v-if="model.authenticated"
        type="button"
        class="room-followed-btn"
        data-testid="live-followed-switcher"
        aria-label="在播关注"
        @click="emit('openFollowedDrawer')"
      >
        <Radio class="room-followed-icon" aria-hidden="true" />
        <span>在播关注</span>
      </button>
    </div>

    <div v-if="model.status === 'loading'" class="room-loading" aria-busy="true">
      <UiSkeleton cover label="正在加载直播间" />
      <UiSkeleton :lines="3" />
    </div>

    <div v-else-if="model.status === 'error' || !model.detail" class="room-error" role="alert">
      <p>{{ model.errorMessage || '无法加载直播间信息' }}</p>
      <UiButton @click="emit('retry')">重试</UiButton>
    </div>

    <div v-else class="room-layout">
      <!-- Left / Sticky Top Stage Column -->
      <div class="room-stage-col">
        <div
          ref="stageRef"
          class="stage-box"
          :class="{ 'controls-hidden': !controlsShown, 'gestures-active': model.fullscreen && model.enablePlayerGestures }"
          data-testid="live-stage-box"
          @pointerdown="onStagePointerDown"
          @pointermove="onStagePointerMove"
          @pointerup="onStagePointerUp"
          @pointercancel="onStagePointerCancel"
          @lostpointercapture.self="onStageLostPointerCapture"
          @pointerleave="onStagePointerLeave"
          @focusin="onStageFocusIn"
          @focusout="onStageFocusOut"
          @keydown="onStageKeydown"
        >
          <template v-if="model.isLive">
            <video
              ref="videoRef"
              class="live-video"
              playsinline
              autoplay
              :poster="model.detail.keyframeUrl || model.detail.coverUrl"
              @click="onVideoClick"
            />

            <DanmakuOverlay
              v-if="model.showDanmakuFeature && model.danmakuEnabled"
              :items="[]"
              :position-ms="0"
              :playing="!model.paused"
              :settings="model.danmakuSettings"
              :latest-sent="model.latestOverlayItem"
            />

            <div
              v-if="model.fullscreen && stageDimmerOpacity > 0"
              class="stage-brightness-dimmer"
              :style="{ opacity: stageDimmerOpacity }"
              aria-hidden="true"
              data-testid="live-brightness-dimmer"
            />

            <div v-if="model.playerState === 'loading' || model.playerState === 'buffering'" class="stage-center-status">
              <UiSpinner />
            </div>

            <div v-else-if="model.streamError" class="stage-offline-overlay" role="alert" data-testid="live-stream-error">
              <p>{{ model.streamError }}</p>
              <div class="offline-actions">
                <button
                  v-if="model.nextFallbackLine"
                  type="button"
                  class="stage-action-btn"
                  data-testid="live-error-switch-line"
                  @click="emit('switchLine', model.nextFallbackLine.index)"
                >
                  切换至{{ model.nextFallbackLine.label }}
                </button>
                <button
                  type="button"
                  :class="model.nextFallbackLine ? 'stage-link-btn' : 'stage-action-btn'"
                  data-testid="live-error-reload"
                  @click="emit('reloadStream')"
                >
                  刷新流
                </button>
              </div>
            </div>

            <div
              v-if="model.isLive && model.autoSwitchNotice && !model.streamError"
              class="stage-auto-notice"
              role="status"
              aria-live="polite"
              data-testid="live-auto-notice"
            >
              <UiSpinner v-if="model.autoSwitching" class="stage-auto-notice-spinner" />
              <span class="stage-auto-notice-text">{{ model.autoSwitchNotice }}</span>
            </div>

            <div
              v-if="model.fullscreen && gestureHud"
              class="live-gesture-hud"
              role="status"
              aria-live="polite"
              data-testid="live-gesture-hud"
            >
              <Sun v-if="gestureHud.kind === 'brightness'" class="hud-icon" aria-hidden="true" />
              <VolumeX v-else-if="gestureHud.percent === 0" class="hud-icon" aria-hidden="true" />
              <Volume2 v-else class="hud-icon" aria-hidden="true" />
              <span class="hud-track" aria-hidden="true">
                <span class="hud-fill" :style="{ width: `${gestureHud.percent}%` }" />
              </span>
              <span class="hud-value">{{ gestureHud.percent }}%</span>
            </div>

            <div
              class="live-controls"
              :class="{ 'is-hidden': !controlsShown || Boolean(model.streamError) || !model.isLive }"
              role="toolbar"
              aria-label="直播控制栏"
              @pointerdown.stop="revealControls"
            >
              <div class="controls-left">
                <button
                  type="button"
                  class="ctrl-btn"
                  :aria-label="model.paused ? '继续播放' : '暂停直播'"
                  @click="emit('togglePause')"
                >
                  <Play v-if="model.paused" aria-hidden="true" />
                  <Pause v-else aria-hidden="true" />
                </button>
                <button
                  type="button"
                  class="ctrl-btn"
                  aria-label="刷新直播流"
                  @click="emit('reloadStream')"
                >
                  <RotateCw aria-hidden="true" />
                </button>
                <span class="live-status-label">
                  <span class="live-status-dot" aria-hidden="true" />
                  <span>直播中</span>
                </span>
              </div>

              <div class="controls-right">
                <div class="volume-control">
                  <button
                    type="button"
                    class="ctrl-btn"
                    :aria-label="model.muted ? '取消静音' : '静音'"
                    @click="emit('toggleMute')"
                  >
                    <VolumeX v-if="model.muted || model.volume === 0" aria-hidden="true" />
                    <Volume2 v-else aria-hidden="true" />
                  </button>
                  <input
                    class="volume-slider"
                    type="range"
                    min="0"
                    max="1"
                    step="0.05"
                    aria-label="直播音量"
                    :value="effectiveVolume"
                    :style="{ '--vol': volumeFillPercent }"
                    @input="emit('setVolume', Number(($event.target as HTMLInputElement).value))"
                  />
                </div>

                <button
                  v-if="model.showDanmakuFeature"
                  type="button"
                  class="ctrl-btn"
                  :class="{ 'is-off': !model.danmakuEnabled }"
                  :aria-label="model.danmakuEnabled ? '关闭弹幕' : '开启弹幕'"
                  @click="emit('toggleDanmaku')"
                >
                  <MessageSquare aria-hidden="true" />
                </button>

                <div v-if="model.lines.length > 1" class="line-wrap quality-wrap" data-testid="live-line-switcher">
                  <button
                    type="button"
                    class="ctrl-text-btn"
                    aria-label="直播线路"
                    :aria-expanded="lineMenuOpen"
                    data-testid="live-line-btn"
                    @click="toggleLineMenu"
                  >
                    {{ model.currentLineLabel }}
                  </button>
                  <div v-if="lineMenuOpen && !isNarrowViewport" class="quality-menu line-menu" role="menu" data-scroll-surface="y" data-testid="live-line-menu">
                    <button
                      v-for="line in model.lines"
                      :key="line.sourceId"
                      type="button"
                      role="menuitemradio"
                      class="quality-opt"
                      :class="{ 'is-active': line.index === model.currentLineIndex }"
                      :aria-checked="line.index === model.currentLineIndex"
                      :data-testid="`live-line-opt-${line.index}`"
                      @click="chooseLine(line.index)"
                    >
                      {{ line.label }}
                    </button>
                  </div>
                </div>

                <div v-if="model.acceptQn.length > 0" class="quality-wrap">
                  <button
                    type="button"
                    class="ctrl-text-btn"
                    aria-label="直播画质"
                    :aria-expanded="qualityMenuOpen"
                    @click="toggleQualityMenu"
                  >
                    {{ currentQualityLabel() }}
                  </button>
                  <div v-if="qualityMenuOpen && !isNarrowViewport" class="quality-menu" role="menu" data-scroll-surface="y" data-testid="live-quality-menu">
                    <button
                      v-for="opt in model.acceptQn"
                      :key="opt.qn"
                      type="button"
                      role="menuitemradio"
                      class="quality-opt"
                      :class="{ 'is-active': opt.qn === model.currentQn }"
                      :aria-checked="opt.qn === model.currentQn"
                      @click="chooseQuality(opt.qn)"
                    >
                      {{ opt.label }}
                    </button>
                  </div>
                </div>

                <button
                  type="button"
                  class="ctrl-btn"
                  :aria-label="model.fullscreen ? '退出全屏' : '全屏'"
                  @click="emit('toggleFullscreen')"
                >
                  <Minimize v-if="model.fullscreen" aria-hidden="true" />
                  <Maximize v-else aria-hidden="true" />
                </button>
              </div>
            </div>
          </template>

          <div v-else class="stage-offline-overlay" data-testid="live-offline-stage">
            <p class="offline-heading">当前主播未开播</p>
            <div class="offline-actions">
              <button type="button" class="stage-action-btn" @click="emit('retry')">刷新状态</button>
              <button type="button" class="stage-link-btn" @click="emit('openAnchorSpace')">前往主播空间</button>
            </div>
          </div>

          <div
            v-if="model.fullscreen && (Boolean(model.streamError) || !model.isLive)"
            class="stage-fs-exit-bar"
            data-testid="live-fs-exit-bar"
            @pointerdown.stop
          >
            <button
              type="button"
              class="stage-fs-exit-btn"
              aria-label="退出全屏"
              data-testid="live-fs-exit-btn"
              @click="emit('toggleFullscreen')"
            >
              <Minimize class="stage-fs-exit-icon" aria-hidden="true" />
              <span>退出全屏</span>
            </button>
          </div>
        </div>

        <header v-if="!model.fullscreen" class="anchor-strip">
          <button
            type="button"
            class="anchor-avatar"
            :aria-label="`前往 ${model.detail.uname} 空间`"
            @click="emit('openAnchorSpace')"
          >
            <img
              v-if="model.detail.avatarUrl && !avatarBroken"
              :src="model.detail.avatarUrl"
              alt=""
              @error="avatarBroken = true"
            />
            <User v-else aria-hidden="true" />
          </button>

          <div class="anchor-meta">
            <h1>{{ model.detail.title }}</h1>
            <p class="anchor-sub">
              <button type="button" class="anchor-name-btn" @click="emit('openAnchorSpace')">
                {{ model.detail.uname }}
              </button>
              <span class="meta-sep" aria-hidden="true">·</span>
              <span>{{ model.onlineLabel }}</span>
              <template v-if="model.detail.areaName">
                <span class="meta-sep" aria-hidden="true">·</span>
                <span>{{ model.detail.areaName }}</span>
              </template>
              <template v-if="model.isLive && model.uptimeLabel">
                <span class="meta-sep" aria-hidden="true">·</span>
                <span class="live-uptime" data-testid="live-uptime">已播 {{ model.uptimeLabel }}</span>
              </template>
            </p>
          </div>

          <UiButton
            class="anchor-follow-btn"
            :class="{ primary: !model.following }"
            :disabled="model.followPending"
            @click="emit('toggleFollow')"
          >
            <UserCheck v-if="model.following" class="follow-icon" aria-hidden="true" />
            <UserPlus v-else class="follow-icon" aria-hidden="true" />
            <span>{{ model.following ? '已关注' : '关注' }}</span>
          </UiButton>
        </header>

        <div
          v-if="!model.fullscreen && trimmedDescription"
          class="room-desc-card"
          :class="{ 'is-expanded': descExpanded }"
          data-testid="live-room-description"
        >
          <div class="room-desc-row">
            <p ref="descTextRef" class="room-desc-text">{{ trimmedDescription }}</p>
            <button
              v-if="descOverflowing || descExpanded"
              type="button"
              class="room-desc-toggle"
              :aria-expanded="descExpanded"
              data-testid="live-desc-toggle"
              @click="toggleDescExpanded"
            >
              <span>{{ descExpanded ? '收起' : '展开' }}</span>
              <ChevronUp v-if="descExpanded" class="desc-chevron" aria-hidden="true" />
              <ChevronDown v-else class="desc-chevron" aria-hidden="true" />
            </button>
          </div>
        </div>
      </div>

      <!-- Right / Bottom Elevated Live Chat Panel -->
      <aside v-if="!model.fullscreen" class="chat-col" aria-label="实时聊天" data-testid="live-chat-panel">
        <div class="chat-header">
          <h2>实时聊天</h2>
          <span
            class="chat-status"
            :class="{
              'is-connected': model.isLive && model.danmakuStatus === 'connected',
              'is-connecting': model.isLive && model.danmakuStatus === 'connecting',
            }"
          >
            <span class="chat-status-dot" aria-hidden="true" />
            <span>
              {{
                !model.isLive
                  ? '未开播'
                  : model.danmakuStatus === 'connected'
                    ? '已连接'
                    : model.danmakuStatus === 'connecting'
                      ? '连接中…'
                      : '离线'
              }}
            </span>
          </span>
        </div>

        <div class="chat-scroll-wrap">
          <div
            ref="chatListRef"
            class="chat-list"
            :class="{ 'has-scroll-bottom': !pinnedToBottom && model.messages.length > 0 }"
            data-scroll-surface="y"
            data-testid="live-chat-list"
            @scroll.passive="onChatScroll"
          >
            <p v-if="model.messages.length === 0" class="chat-empty">
              {{ model.isLive ? '等待新的弹幕消息…' : '开播后实时弹幕将在此显示' }}
            </p>
            <template v-for="msg in model.messages" :key="msg.id">
              <div
                v-if="msg.kind === 'superchat'"
                class="chat-sc-card"
                data-testid="live-chat-sc"
              >
                <div class="chat-sc-head">
                  <span class="chat-sc-author">{{ msg.uname }}</span>
                  <span class="chat-sc-price">¥{{ msg.price ?? 0 }}</span>
                </div>
                <p class="chat-sc-body">{{ msg.text }}</p>
              </div>
              <div
                v-else
                class="chat-row"
                data-testid="live-chat-row"
              >
                <span class="chat-user">{{ msg.uname }}</span>
                <span class="chat-text">{{ msg.text }}</span>
              </div>
            </template>
          </div>

          <button
            v-if="!pinnedToBottom && model.messages.length > 0"
            type="button"
            class="scroll-bottom-btn"
            data-testid="live-chat-scroll-bottom"
            @click="scrollToBottom"
          >
            <ArrowDown class="scroll-bottom-icon" aria-hidden="true" />
            <span>回到底部</span>
          </button>
        </div>

        <div class="chat-composer">
          <p v-if="model.chatFeedback" class="chat-feedback" role="status">{{ model.chatFeedback }}</p>
          <form
            v-if="model.authenticated"
            class="composer-form"
            :class="{ 'is-disabled': !model.isLive }"
            @submit.prevent="model.isLive && emit('sendChat')"
          >
            <input
              type="text"
              class="composer-input"
              aria-label="发送直播弹幕"
              :placeholder="model.isLive ? '发一条弹幕…' : '主播未开播，开播后可发送弹幕'"
              maxlength="40"
              :disabled="!model.isLive || model.sendingChat"
              :value="model.chatDraft"
              @input="emit('updateChatDraft', ($event.target as HTMLInputElement).value)"
              @keydown.stop
            />
            <button
              type="submit"
              class="composer-send-btn"
              aria-label="发送弹幕"
              :disabled="!model.isLive || model.sendingChat || !model.chatDraft.trim()"
            >
              <Send class="send-icon" aria-hidden="true" />
              <span>发送</span>
            </button>
          </form>
          <div v-else class="composer-guest">
            <span>登录后参与直播聊天</span>
            <button type="button" class="guest-login-link" @click="emit('goLogin')">去登录</button>
          </div>
        </div>
      </aside>
    </div>

    <LiveFollowedDrawer
      v-if="!model.fullscreen && model.authenticated && model.followedDrawer"
      :open="model.followedDrawer.open"
      :current-room-id="model.activeRoomId || model.roomId"
      :status="model.followedDrawer.status"
      :refreshing="model.followedDrawer.refreshing"
      :loading-more="model.followedDrawer.loadingMore"
      :has-more="model.followedDrawer.hasMore"
      :items="model.followedDrawer.items"
      :error-message="model.followedDrawer.errorMessage"
      @close="emit('closeFollowedDrawer')"
      @refresh="emit('refreshFollowedDrawer')"
      @load-more="emit('loadMoreFollowedRooms')"
      @select-room="emit('switchFollowedRoom', $event)"
    />

    <Teleport to="body">
      <div
        v-if="activeMenuSheetKind"
        ref="sheetRef"
        class="live-sheet-backdrop"
        data-testid="live-menu-sheet-backdrop"
        @click.self="closeStageMenus(true)"
      >
        <div
          class="live-sheet-panel"
          role="dialog"
          aria-modal="true"
          :aria-label="activeMenuSheetKind === 'quality' ? '选择直播画质' : '选择直播线路'"
          data-testid="live-menu-sheet"
        >
          <div class="live-sheet-head">
            <span class="live-sheet-title">{{ activeMenuSheetKind === 'quality' ? '画质' : '线路' }}</span>
            <button
              type="button"
              class="live-sheet-close"
              aria-label="关闭菜单"
              data-testid="live-menu-sheet-close"
              @click="closeStageMenus(true)"
            >
              <X aria-hidden="true" />
            </button>
          </div>
          <div
            v-if="activeMenuSheetKind === 'line'"
            class="live-sheet-list line-menu"
            role="menu"
            data-scroll-surface="y"
            data-testid="live-line-menu"
          >
            <button
              v-for="line in model.lines"
              :key="line.sourceId"
              type="button"
              role="menuitemradio"
              class="live-sheet-opt quality-opt"
              :class="{ 'is-active': line.index === model.currentLineIndex }"
              :aria-checked="line.index === model.currentLineIndex"
              :data-testid="`live-line-opt-${line.index}`"
              @click="chooseLine(line.index)"
            >
              {{ line.label }}
            </button>
          </div>
          <div
            v-else
            class="live-sheet-list quality-menu"
            role="menu"
            data-scroll-surface="y"
            data-testid="live-quality-menu"
          >
            <button
              v-for="opt in model.acceptQn"
              :key="opt.qn"
              type="button"
              role="menuitemradio"
              class="live-sheet-opt quality-opt"
              :class="{ 'is-active': opt.qn === model.currentQn }"
              :aria-checked="opt.qn === model.currentQn"
              :data-testid="`live-quality-opt-${opt.qn}`"
              @click="chooseQuality(opt.qn)"
            >
              {{ opt.label }}
            </button>
          </div>
        </div>
      </div>
    </Teleport>
  </section>
</template>

<style scoped>
.live-room-page {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 0.75rem;
  min-width: 0;
}

.live-room-page.is-fullscreen {
  position: fixed;
  inset: 0;
  z-index: 60;
  height: 100dvh;
  max-height: 100dvh;
  grid-template-rows: minmax(0, 1fr);
  overflow: clip;
  background: #000000;
  gap: 0;
}

.live-room-page.is-fullscreen .room-layout {
  grid-template-columns: minmax(0, 1fr);
  grid-template-rows: minmax(0, 1fr);
  gap: 0;
  max-width: none;
  width: 100%;
  height: 100%;
  max-height: 100%;
  min-height: 0;
  overflow: clip;
  padding: 0;
}

.live-room-page.is-fullscreen .room-stage-col {
  grid-template-rows: minmax(0, 1fr);
  width: 100%;
  height: 100%;
  max-height: 100%;
  min-height: 0;
  overflow: clip;
  gap: 0;
}

.live-room-page.is-fullscreen .stage-box {
  position: relative;
  top: auto;
  width: 100%;
  height: 100%;
  max-height: 100%;
  min-height: 0;
  aspect-ratio: auto;
  overflow: clip;
  border: 0;
  border-radius: 0;
  box-shadow: none;
}

.live-room-page.is-fullscreen .live-video {
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
  object-fit: contain;
}

.room-topbar {
  display: flex;
  align-items: center;
  gap: 0.5rem;
  min-height: 2.25rem;
  min-width: 0;
}

.room-back-btn {
  flex-shrink: 0;
  margin-left: -0.35rem;
  color: var(--ink);
}

.room-back-btn :deep(svg) {
  display: block;
  width: 1.125rem;
  height: 1.125rem;
  flex-shrink: 0;
}

.room-topbar-title {
  flex: 1 1 auto;
  min-width: 0;
  font-size: var(--text-meta, 0.8125rem);
  font-weight: 500;
  color: var(--muted);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.room-followed-btn {
  display: inline-flex;
  align-items: center;
  gap: 0.35rem;
  flex-shrink: 0;
  min-height: var(--ui-control-height, 2.25rem);
  padding: 0 0.75rem;
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-pill, 999px);
  background: transparent;
  color: var(--ink-secondary);
  font: inherit;
  font-size: var(--text-meta, 0.8125rem);
  font-weight: 500;
  line-height: 1;
  white-space: nowrap;
  cursor: pointer;
  transition:
    background var(--motion-duration) var(--motion-easing),
    border-color var(--motion-duration) var(--motion-easing),
    color var(--motion-duration) var(--motion-easing),
    opacity var(--motion-duration) var(--motion-easing);
}

.room-followed-btn:hover {
  background: var(--surface-2);
  border-color: var(--border-strong);
  color: var(--ink);
}

.room-followed-btn:active {
  opacity: 0.8;
}

.room-followed-btn:focus-visible {
  outline: 2px solid var(--focus);
  outline-offset: 2px;
}

.room-followed-icon {
  width: 0.9375rem;
  height: 0.9375rem;
  flex-shrink: 0;
}

.room-loading {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 1rem;
  min-width: 0;
}

.room-error {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  justify-items: center;
  gap: 0.85rem;
  min-width: 0;
  padding: 2.5rem 1.25rem;
  border-radius: var(--radius-lg, 16px);
  border: 1px solid var(--border-subtle);
  background: var(--surface-1);
  color: var(--muted);
  text-align: center;
}

.room-layout {
  display: grid;
  grid-template-columns: minmax(0, 1fr) 23rem;
  gap: 1.5rem;
  align-items: start;
  min-width: 0;
}

.room-stage-col {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 0.875rem;
  min-width: 0;
}

.stage-box {
  position: relative;
  width: 100%;
  aspect-ratio: 16 / 9;
  background: #0B0C0F;
  border-radius: var(--radius-md, 12px);
  box-shadow: 0 0 0 1px var(--border-inner);
  overflow: clip;
}

.stage-box.gestures-active {
  touch-action: none;
}

.stage-box.controls-hidden .live-video {
  cursor: none;
}

.live-video {
  position: relative;
  z-index: 0;
  display: block;
  width: 100%;
  height: 100%;
  object-fit: contain;
  background: #0B0C0F;
}

.stage-box :deep(.danmaku-overlay) {
  z-index: 1;
}

.stage-brightness-dimmer {
  position: absolute;
  inset: 0;
  z-index: 2;
  background: #000;
  pointer-events: none;
}

.stage-center-status {
  position: absolute;
  inset: 0;
  z-index: 3;
  display: grid;
  place-items: center;
  color: #F2F3F5;
  pointer-events: none;
}

.stage-offline-overlay {
  position: absolute;
  inset: 0;
  z-index: 7;
  display: grid;
  justify-items: center;
  align-content: center;
  gap: 0.9rem;
  padding: 1.5rem;
  background: rgba(14, 15, 18, 0.9);
  color: #F2F3F5;
  text-align: center;
  font-size: var(--text-body, 0.875rem);
}

.stage-fs-exit-bar {
  position: absolute;
  top: max(0.75rem, env(safe-area-inset-top, 0px));
  left: max(0.75rem, env(safe-area-inset-left, 0px));
  z-index: 9;
  display: inline-flex;
  align-items: center;
}

.stage-fs-exit-btn {
  display: inline-flex;
  align-items: center;
  gap: 0.4rem;
  min-height: 2.5rem;
  padding: 0 0.95rem;
  border: 1px solid rgba(255, 255, 255, 0.18);
  border-radius: var(--radius-pill, 999px);
  background: rgba(22, 23, 28, 0.88);
  color: #F2F3F5;
  font: inherit;
  font-size: var(--text-meta, 0.8125rem);
  font-weight: 500;
  white-space: nowrap;
  cursor: pointer;
  box-shadow: 0 6px 20px rgba(0, 0, 0, 0.38);
  transition: background var(--motion-duration) var(--motion-easing), border-color var(--motion-duration) var(--motion-easing);
}

.stage-fs-exit-btn:hover {
  background: rgba(34, 36, 44, 0.94);
  border-color: rgba(255, 255, 255, 0.3);
}

.stage-fs-exit-btn:focus-visible {
  outline: 2px solid var(--focus);
  outline-offset: 2px;
}

.stage-fs-exit-icon {
  width: 0.95rem;
  height: 0.95rem;
  flex-shrink: 0;
}

.stage-auto-notice {
  position: absolute;
  top: 0.75rem;
  left: 50%;
  transform: translateX(-50%);
  z-index: 5;
  display: inline-flex;
  align-items: center;
  gap: 0.45rem;
  max-width: calc(100% - 2rem);
  padding: 0.35rem 0.85rem;
  border-radius: var(--radius-pill, 999px);
  border: 1px solid rgba(255, 255, 255, 0.12);
  background: rgba(22, 23, 28, 0.86);
  color: #F2F3F5;
  font-size: var(--text-micro, 0.75rem);
  font-weight: 500;
  line-height: 1.35;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
  box-shadow: 0 6px 18px rgba(0, 0, 0, 0.36);
  pointer-events: none;
  user-select: none;
}

.stage-auto-notice-spinner {
  width: 0.75rem;
  height: 0.75rem;
  border-width: 1.5px;
  color: #B4B8C2;
  flex-shrink: 0;
}

.stage-auto-notice-text {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
}

.live-gesture-hud {
  position: absolute;
  top: clamp(3.5rem, 30%, 40%);
  left: 50%;
  transform: translate(-50%, -50%);
  z-index: 5;
  display: flex;
  align-items: center;
  gap: 0.625rem;
  min-width: 9.5rem;
  padding: 0.625rem 0.9rem;
  border-radius: var(--radius-md, 12px);
  border: 1px solid rgba(255, 255, 255, 0.12);
  background: rgba(22, 23, 28, 0.88);
  color: #F2F3F5;
  box-shadow: 0 12px 32px rgba(0, 0, 0, 0.48);
  pointer-events: none;
}

.hud-icon {
  width: 1rem;
  height: 1rem;
  flex-shrink: 0;
  color: #F2F3F5;
}

.hud-track {
  flex: 1 1 auto;
  height: 4px;
  border-radius: var(--radius-pill, 999px);
  background: rgba(255, 255, 255, 0.2);
  overflow: hidden;
}

.hud-fill {
  display: block;
  height: 100%;
  border-radius: inherit;
  background: #F2F3F5;
}

.hud-value {
  min-width: 2.5rem;
  text-align: right;
  font-size: 0.78rem;
  font-variant-numeric: tabular-nums;
  color: #F2F3F5;
}

.stage-offline-overlay p {
  margin: 0;
}

.offline-heading {
  font-size: 1rem;
  font-weight: 600;
  color: #F2F3F5;
}

.offline-actions {
  display: flex;
  flex-wrap: wrap;
  justify-content: center;
  align-items: center;
  gap: 0.625rem;
}

.stage-action-btn {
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
  transition: background var(--motion-duration) var(--motion-easing), opacity var(--motion-duration) var(--motion-easing);
}

.stage-action-btn:hover {
  background: #DCDFE4;
}

.stage-action-btn:active {
  opacity: 0.84;
}

.stage-link-btn {
  min-height: 2.375rem;
  padding: 0 1rem;
  border: 1px solid rgba(255, 255, 255, 0.16);
  border-radius: var(--radius-pill, 999px);
  background: rgba(255, 255, 255, 0.08);
  color: #F2F3F5;
  font: inherit;
  font-size: var(--text-meta, 0.8125rem);
  font-weight: 500;
  cursor: pointer;
  transition: background var(--motion-duration) var(--motion-easing);
}

.stage-link-btn:hover {
  background: rgba(255, 255, 255, 0.16);
}

/* Auto-hiding Live Stage Controls */
.live-controls {
  position: absolute;
  left: 0;
  right: 0;
  bottom: 0;
  z-index: 6;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 0.5rem;
  padding: 2rem 0.75rem 0.5rem;
  background: linear-gradient(to top, rgba(10, 11, 14, 0.84) 0%, rgba(10, 11, 14, 0.36) 56%, transparent 100%);
  color: #F2F3F5;
  transition: opacity var(--motion-duration) var(--motion-easing);
}

.live-controls.is-hidden {
  opacity: 0;
  pointer-events: none;
}

.controls-left,
.controls-right {
  display: flex;
  align-items: center;
  gap: 0.25rem;
  min-width: 0;
}

.ctrl-btn {
  display: grid;
  place-items: center;
  width: 2.25rem;
  min-width: 2.25rem;
  min-height: 2.25rem;
  padding: 0;
  border: 0;
  border-radius: var(--radius-pill, 999px);
  background: transparent;
  color: #F2F3F5;
  cursor: pointer;
  transition: background var(--motion-duration) var(--motion-easing), opacity var(--motion-duration) var(--motion-easing);
}

.ctrl-btn svg {
  width: 1.05rem;
  height: 1.05rem;
}

.ctrl-btn:hover {
  background: rgba(255, 255, 255, 0.14);
}

.ctrl-btn:active {
  opacity: 0.78;
}

.ctrl-btn.is-off {
  opacity: 0.52;
}

.ctrl-text-btn {
  min-height: 1.75rem;
  padding: 0 0.65rem;
  border: 1px solid rgba(255, 255, 255, 0.14);
  border-radius: var(--radius-pill, 999px);
  background: rgba(14, 15, 18, 0.62);
  color: #F2F3F5;
  font: inherit;
  font-size: var(--text-micro, 0.75rem);
  font-weight: 500;
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
  flex-shrink: 0;
  cursor: pointer;
  transition: background var(--motion-duration) var(--motion-easing);
}

.ctrl-text-btn:hover {
  background: rgba(14, 15, 18, 0.8);
}

.live-status-label {
  display: inline-flex;
  align-items: center;
  gap: 0.375rem;
  margin-left: 0.25rem;
  padding: 0.1875rem 0.625rem;
  border: 1px solid rgba(255, 255, 255, 0.12);
  border-radius: var(--radius-pill, 999px);
  background: rgba(14, 15, 18, 0.64);
  font-size: var(--text-micro, 0.75rem);
  font-weight: 550;
  color: #F2F3F5;
  white-space: nowrap;
}

.live-status-dot {
  width: 0.375rem;
  height: 0.375rem;
  border-radius: 50%;
  background: var(--live);
  flex-shrink: 0;
  animation: live-status-pulse 2.2s ease-in-out infinite;
}

@keyframes live-status-pulse {
  0%, 100% { opacity: 1; }
  50% { opacity: 0.45; }
}

.volume-control {
  display: inline-flex;
  align-items: center;
  gap: 0.25rem;
  padding-right: 0.35rem;
}

.volume-slider {
  -webkit-appearance: none;
  appearance: none;
  width: 4.25rem;
  height: 1.5rem;
  margin: 0;
  background: transparent;
  cursor: pointer;
}

.volume-slider::-webkit-slider-runnable-track {
  height: 3px;
  border-radius: var(--radius-pill, 999px);
  background: linear-gradient(
    to right,
    #F2F3F5 var(--vol, 100%),
    rgba(255, 255, 255, 0.24) var(--vol, 100%)
  );
}

.volume-slider::-webkit-slider-thumb {
  -webkit-appearance: none;
  width: 0.7rem;
  height: 0.7rem;
  margin-top: -0.26rem;
  border: 0;
  border-radius: 50%;
  background: #F2F3F5;
  box-shadow: 0 1px 3px rgba(0, 0, 0, 0.4);
}

.volume-slider::-moz-range-track {
  height: 3px;
  border-radius: var(--radius-pill, 999px);
  background: rgba(255, 255, 255, 0.24);
}

.volume-slider::-moz-range-progress {
  height: 3px;
  border-radius: var(--radius-pill, 999px);
  background: #F2F3F5;
}

.volume-slider::-moz-range-thumb {
  width: 0.7rem;
  height: 0.7rem;
  border: 0;
  border-radius: 50%;
  background: #F2F3F5;
  box-shadow: 0 1px 3px rgba(0, 0, 0, 0.4);
}

.quality-wrap {
  position: relative;
}

.quality-menu,
.line-menu {
  position: absolute;
  right: 0;
  bottom: calc(100% + 0.5rem);
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 0.125rem;
  min-width: 6rem;
  max-height: min(14rem, 48dvh);
  overflow-y: auto;
  overflow-x: clip;
  overscroll-behavior: contain;
  padding: 0.25rem;
  border: 1px solid rgba(255, 255, 255, 0.13);
  border-radius: var(--radius-md, 12px);
  background: #22242C;
  box-shadow: var(--shadow-lg);
}

.quality-opt {
  display: flex;
  align-items: center;
  justify-content: flex-start;
  min-height: 2.25rem;
  padding: 0.35rem 0.65rem;
  border: 0;
  border-radius: 8px;
  background: transparent;
  color: #B4B8C2;
  font: inherit;
  font-size: var(--text-meta, 0.8125rem);
  white-space: nowrap;
  cursor: pointer;
  transition: background var(--motion-duration) var(--motion-easing), color var(--motion-duration) var(--motion-easing);
}

.quality-opt:hover {
  background: rgba(255, 255, 255, 0.08);
  color: #F2F3F5;
}

.quality-opt.is-active {
  background: rgba(255, 255, 255, 0.12);
  color: #F2F3F5;
  font-weight: 600;
}

.live-sheet-backdrop {
  position: fixed;
  inset: 0;
  z-index: 90;
  display: flex;
  align-items: flex-end;
  justify-content: center;
  padding: 0.75rem;
  padding-bottom: max(0.75rem, env(safe-area-inset-bottom, 0px));
  background: rgba(0, 0, 0, 0.56);
}

.live-sheet-panel {
  width: min(100%, 26rem);
  max-height: min(65dvh, 24rem);
  display: grid;
  grid-template-rows: auto minmax(0, 1fr);
  border: 1px solid rgba(255, 255, 255, 0.14);
  border-radius: var(--radius-lg, 16px);
  background: #1A1C23;
  color: #F2F3F5;
  box-shadow: 0 18px 48px rgba(0, 0, 0, 0.52);
  overflow: clip;
}

.live-sheet-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 0.5rem;
  padding: 0.625rem 0.75rem 0.625rem 1rem;
  border-bottom: 1px solid rgba(255, 255, 255, 0.1);
}

.live-sheet-title {
  font-size: var(--text-section, 0.9375rem);
  font-weight: 600;
  color: #F2F3F5;
}

.live-sheet-close {
  display: grid;
  place-items: center;
  width: 2.25rem;
  height: 2.25rem;
  min-width: 2.25rem;
  min-height: 2.25rem;
  padding: 0;
  border: 0;
  border-radius: var(--radius-pill, 999px);
  background: transparent;
  color: #B4B8C2;
  cursor: pointer;
}

.live-sheet-close:hover {
  background: rgba(255, 255, 255, 0.1);
  color: #F2F3F5;
}

.live-sheet-close:focus-visible {
  outline: 2px solid var(--focus);
  outline-offset: 2px;
}

.live-sheet-close svg {
  width: 1rem;
  height: 1rem;
}

.live-sheet-list {
  position: static;
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 0.25rem;
  min-width: 0;
  max-height: none;
  overflow-y: auto;
  overflow-x: clip;
  overscroll-behavior: contain;
  padding: 0.45rem;
  border: 0;
  border-radius: 0;
  background: transparent;
  box-shadow: none;
}

.live-sheet-opt {
  width: 100%;
  min-height: 2.75rem;
  padding: 0.5rem 0.875rem;
  border-radius: var(--radius-sm, 10px);
  font-size: var(--text-body, 0.875rem);
}

/* Elevated Anchor Info Strip */
.anchor-strip {
  display: grid;
  grid-template-columns: auto minmax(0, 1fr) auto;
  align-items: center;
  gap: 0.875rem;
  padding: 0.75rem 1rem;
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-md, 12px);
  background: var(--surface-1);
  box-shadow: var(--shadow-sm);
}

.anchor-avatar {
  width: 2.5rem;
  height: 2.5rem;
  min-height: 2.5rem;
  padding: 0;
  border: 1px solid var(--border-inner);
  border-radius: 50%;
  background: var(--surface-2);
  color: var(--muted);
  overflow: hidden;
  display: grid;
  place-items: center;
  flex-shrink: 0;
  cursor: pointer;
}

.anchor-avatar img {
  display: block;
  width: 100%;
  height: 100%;
  object-fit: cover;
}

.anchor-meta {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 0.2rem;
  min-width: 0;
}

.anchor-meta h1 {
  margin: 0;
  font-size: 1rem;
  font-weight: 600;
  line-height: 1.38;
  letter-spacing: -0.01em;
  color: var(--ink);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.anchor-sub {
  margin: 0;
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.3rem;
  font-size: var(--text-meta, 0.8125rem);
  color: var(--muted);
  font-variant-numeric: tabular-nums;
}

.meta-sep {
  color: var(--ink-tertiary);
}

.anchor-name-btn {
  display: inline;
  min-height: 0;
  padding: 0;
  border: 0;
  border-radius: 4px;
  background: transparent;
  color: var(--ink);
  font: inherit;
  font-weight: 500;
  cursor: pointer;
}

.anchor-name-btn:hover {
  text-decoration: underline;
  text-underline-offset: 0.2em;
}

.anchor-follow-btn {
  min-height: 2.25rem;
  padding: 0 1rem;
  border-radius: var(--radius-pill, 999px);
  flex-shrink: 0;
}

.follow-icon {
  width: 0.95rem;
  height: 0.95rem;
}

/* Elevated Surface-1 Live Chat Panel */
.chat-col {
  display: grid;
  grid-template-rows: auto minmax(0, 1fr) auto;
  height: min(37.5rem, calc(100svh - var(--bar-height, 3.5rem) - 6.5rem));
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-lg, 16px);
  background: var(--surface-1);
  box-shadow: var(--shadow-sm);
  overflow: clip;
  min-width: 0;
}

.chat-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 0.5rem;
  min-height: 2.875rem;
  padding: 0 1rem;
  border-bottom: 1px solid var(--border-subtle);
}

.chat-header h2 {
  margin: 0;
  font-size: var(--text-section, 0.9375rem);
  font-weight: 600;
  color: var(--ink);
}

.chat-status {
  display: inline-flex;
  align-items: center;
  gap: 0.375rem;
  padding: 0.1875rem 0.625rem;
  border-radius: var(--radius-pill, 999px);
  background: var(--surface-2);
  font-size: var(--text-micro, 0.75rem);
  font-weight: 500;
  color: var(--muted);
}

.chat-status-dot {
  width: 0.375rem;
  height: 0.375rem;
  border-radius: 50%;
  background: var(--ink-tertiary);
  flex-shrink: 0;
}

.chat-status.is-connected .chat-status-dot {
  background: #38B27A;
}

.chat-status.is-connecting .chat-status-dot {
  background: var(--muted);
  animation: live-status-pulse 1.2s ease-in-out infinite;
}

.chat-scroll-wrap {
  position: relative;
  min-height: 0;
  display: grid;
}

.chat-list {
  overflow-y: auto;
  overflow-x: clip;
  overscroll-behavior: contain;
  padding: 0.75rem 1rem;
  display: flex;
  flex-direction: column;
  gap: 0.25rem;
  min-width: 0;
}

.chat-list.has-scroll-bottom {
  padding-bottom: 2.75rem;
}

.chat-empty {
  margin: auto 0;
  text-align: center;
  font-size: var(--text-meta, 0.8125rem);
  color: var(--muted);
}

.chat-row {
  padding: 0.25rem 0;
  font-size: var(--text-body, 0.875rem);
  line-height: 1.55;
  overflow-wrap: anywhere;
  user-select: text;
  -webkit-user-select: text;
}

.chat-user {
  color: var(--muted);
  font-weight: 500;
  margin-right: 0.4rem;
}

.chat-text {
  color: var(--ink);
}

.scroll-bottom-btn {
  position: absolute;
  right: 0.625rem;
  bottom: 0.625rem;
  z-index: 2;
  display: inline-flex;
  align-items: center;
  gap: 0.25rem;
  min-height: 2rem;
  padding: 0 0.7rem;
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-pill, 999px);
  background: var(--surface-2);
  background: color-mix(in srgb, var(--surface-1, var(--surface)) 88%, transparent);
  color: var(--ink);
  font: inherit;
  font-size: var(--text-micro, 0.75rem);
  font-weight: 500;
  box-shadow: var(--shadow-md);
  cursor: pointer;
  transition: background var(--motion-duration) var(--motion-easing);
}

.scroll-bottom-btn:hover {
  background: var(--surface-hover);
}

.scroll-bottom-icon {
  width: 0.875rem;
  height: 0.875rem;
}

.chat-composer {
  display: grid;
  gap: 0.45rem;
  padding: 0.625rem 0.75rem;
  border-top: 1px solid var(--border-subtle);
}

.chat-feedback {
  margin: 0;
  padding: 0 0.25rem;
  font-size: var(--text-micro, 0.75rem);
  color: var(--danger);
}

.composer-form {
  display: flex;
  align-items: center;
  gap: 0.375rem;
  min-width: 0;
  padding: 0.2rem 0.25rem 0.2rem 0.95rem;
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-pill, 999px);
  background: var(--surface-2);
  transition: border-color var(--motion-duration) var(--motion-easing);
}

.composer-form:focus-within {
  border-color: var(--border-strong);
}

.composer-form.is-disabled {
  opacity: 0.72;
}

.composer-input:disabled {
  color: var(--muted);
  cursor: not-allowed;
}

.composer-input {
  flex: 1;
  min-width: 0;
  min-height: 2.125rem;
  padding: 0.25rem 0;
  border: 0;
  background: transparent;
  color: var(--ink);
  font: inherit;
  font-size: var(--text-body, 0.875rem);
}

.composer-input::placeholder {
  color: var(--ink-tertiary);
}

.composer-input:focus {
  outline: none;
}

.composer-send-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 0.3rem;
  min-height: 2rem;
  padding: 0 0.85rem;
  border: 0;
  border-radius: var(--radius-pill, 999px);
  background: var(--cta-bg);
  color: var(--cta-ink);
  font: inherit;
  font-size: var(--text-meta, 0.8125rem);
  font-weight: 550;
  flex-shrink: 0;
  cursor: pointer;
  transition: background var(--motion-duration) var(--motion-easing), opacity var(--motion-duration) var(--motion-easing);
}

.composer-send-btn:hover:not(:disabled) {
  background: var(--cta-hover);
}

.composer-send-btn:active:not(:disabled) {
  opacity: 0.84;
}

.composer-send-btn:disabled {
  background: transparent;
  color: var(--muted);
  opacity: 0.5;
  cursor: default;
}

.send-icon {
  width: 0.85rem;
  height: 0.85rem;
}

.composer-guest {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 0.625rem;
  min-height: 2.5rem;
  padding: 0.25rem 0.25rem 0.25rem 0.875rem;
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-pill, 999px);
  background: var(--surface-2);
  font-size: var(--text-meta, 0.8125rem);
  color: var(--muted);
}

.guest-login-link {
  min-height: 2rem;
  padding: 0 0.875rem;
  border: 0;
  border-radius: var(--radius-pill, 999px);
  background: var(--cta-bg);
  color: var(--cta-ink);
  font: inherit;
  font-size: var(--text-meta, 0.8125rem);
  font-weight: 550;
  cursor: pointer;
  flex-shrink: 0;
  transition: background var(--motion-duration) var(--motion-easing);
}

.guest-login-link:hover {
  background: var(--cta-hover);
}

.ctrl-btn:focus-visible,
.ctrl-text-btn:focus-visible,
.quality-opt:focus-visible,
.stage-action-btn:focus-visible,
.stage-link-btn:focus-visible,
.anchor-avatar:focus-visible,
.anchor-name-btn:focus-visible,
.scroll-bottom-btn:focus-visible,
.composer-send-btn:focus-visible,
.guest-login-link:focus-visible {
  outline: 2px solid var(--focus);
  outline-offset: 2px;
}


.live-uptime {
  font-variant-numeric: tabular-nums;
  color: var(--muted);
  white-space: nowrap;
}

.room-desc-card {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 0.4rem;
  min-width: 0;
  padding: 0.625rem 0.9rem;
  border-radius: var(--radius-md, 12px);
  border: 1px solid var(--border-subtle);
  background: var(--surface-1);
  box-shadow: var(--shadow-sm);
}

.room-desc-row {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 0.625rem;
  min-width: 0;
}

.room-desc-text {
  margin: 0;
  flex: 1 1 auto;
  min-width: 0;
  font-size: var(--text-meta, 0.8125rem);
  line-height: 1.5;
  color: var(--muted);
  display: -webkit-box;
  -webkit-line-clamp: 1;
  -webkit-box-orient: vertical;
  overflow: hidden;
  overflow-wrap: anywhere;
}

.room-desc-card.is-expanded .room-desc-text {
  display: block;
  -webkit-line-clamp: unset;
  line-height: 1.6;
  color: var(--ink-secondary);
  white-space: pre-wrap;
}

.room-desc-toggle {
  flex-shrink: 0;
  display: inline-flex;
  align-items: center;
  gap: 0.2rem;
  min-height: 1.75rem;
  padding: 0.15rem 0.45rem;
  border: 0;
  border-radius: var(--radius-pill, 999px);
  background: transparent;
  color: var(--muted);
  font: inherit;
  font-size: var(--text-micro, 0.75rem);
  font-weight: 500;
  cursor: pointer;
  white-space: nowrap;
  transition: color var(--motion-duration) var(--motion-easing), background var(--motion-duration) var(--motion-easing);
}

.room-desc-toggle:hover {
  background: var(--surface-hover);
  color: var(--ink);
}

.room-desc-toggle:focus-visible {
  outline: 2px solid var(--focus);
  outline-offset: 2px;
}

.desc-chevron {
  width: 0.875rem;
  height: 0.875rem;
}

/* Read-Only SUPER_CHAT_MESSAGE Card (Design System v3.0 restrained monochrome + 2px accent hairline) */
.chat-sc-card {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 0.3rem;
  margin: 0.25rem 0;
  padding: 0.55rem 0.7rem;
  border-radius: var(--radius-sm, 10px);
  background: var(--surface-2);
  border: 1px solid var(--border-subtle);
  box-shadow: inset 2px 0 0 var(--accent);
  min-width: 0;
}

.chat-sc-head {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: 0.5rem;
  min-width: 0;
}

.chat-sc-author {
  font-size: 0.78rem;
  font-weight: 600;
  color: var(--ink);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  min-width: 0;
}

.chat-sc-price {
  font-size: var(--text-micro, 0.75rem);
  font-weight: 600;
  color: var(--accent-ink, var(--accent));
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
  flex-shrink: 0;
}

.chat-sc-body {
  margin: 0;
  font-size: var(--text-meta, 0.8125rem);
  line-height: 1.5;
  color: var(--ink-secondary);
  overflow-wrap: anywhere;
}

@media (max-width: 999px) {
  .live-room-page {
    gap: 0;
  }

  .room-loading,
  .room-error {
    margin-top: 0.75rem;
  }

  .room-topbar {
    position: sticky;
    top: 0;
    z-index: var(--z-page-chrome, 25);
    height: 2.5rem;
    min-height: 2.5rem;
    width: calc(100% + 4rem);
    margin-inline: -2rem;
    padding-inline: 2rem;
    background: var(--bg-canvas, var(--surface));
    border-bottom: 1px solid var(--border-subtle);
  }

  .room-back-btn {
    width: 2.5rem;
    height: 2.5rem;
    min-height: 2.5rem;
  }

  .room-layout {
    grid-template-columns: minmax(0, 1fr);
    gap: 0;
  }

  .live-room-page:not(.is-fullscreen) .room-stage-col {
    display: contents;
  }

  .live-room-page:not(.is-fullscreen) .stage-box {
    position: sticky;
    top: 2.5rem;
    z-index: var(--z-sticky-media, 10);
    width: calc(100% + 4rem);
    margin-inline: -2rem;
    max-height: 44svh;
    border-radius: 0;
    box-shadow: none;
    border-bottom: 1px solid var(--border-subtle);
  }

  .anchor-strip,
  .room-desc-card,
  .chat-col {
    margin-top: 0.75rem;
  }

  .chat-col {
    height: auto;
    min-height: 16rem;
  }

  .chat-list {
    max-height: max(10rem, min(42svh, calc(100dvh - 20rem)));
  }

  .chat-composer {
    padding-bottom: max(0.625rem, env(safe-area-inset-bottom, 0px));
  }
}

@media (max-width: 750px) {
  .room-topbar {
    width: calc(100% + 2.5rem);
    margin-inline: -1.25rem;
    padding-inline: 1.25rem;
  }

  .live-room-page:not(.is-fullscreen) .stage-box {
    width: calc(100% + 2.5rem);
    margin-inline: -1.25rem;
  }
}

@media (max-width: 600px), (pointer: coarse) {
  .volume-slider {
    display: none;
  }

  .room-followed-btn {
    min-height: 2.25rem;
    padding: 0 0.65rem;
    font-size: 0.78rem;
  }

  .ctrl-btn,
  .anchor-follow-btn,
  .composer-send-btn,
  .guest-login-link,
  .stage-fs-exit-btn {
    min-height: 2.75rem;
  }

  .ctrl-btn {
    width: 2.75rem;
    min-width: 2.75rem;
  }

  .ctrl-text-btn {
    min-height: 2.25rem;
    padding: 0 0.75rem;
    font-size: var(--text-micro, 0.75rem);
  }

  .scroll-bottom-btn {
    min-height: 2.125rem;
    padding: 0 0.75rem;
  }

  .composer-input {
    min-height: 2.5rem;
  }
}

@media (max-width: 480px) {
  .room-topbar {
    width: calc(100% + 1.75rem);
    margin-inline: -0.875rem;
    padding-inline: 0.875rem;
  }

  .live-room-page:not(.is-fullscreen) .stage-box {
    width: calc(100% + 1.75rem);
    margin-inline: -0.875rem;
  }

  .volume-slider {
    display: none;
  }

  .stage-offline-overlay {
    padding: 1rem;
    gap: 0.625rem;
  }

  .live-controls {
    gap: 0.2rem;
    padding: 1.5rem 0.45rem 0.35rem;
  }

  .ctrl-text-btn {
    min-height: 2.25rem;
    padding: 0 0.6rem;
    font-size: 0.75rem;
  }
}

@media (max-width: 420px) {
  .anchor-strip {
    grid-template-columns: auto minmax(0, 1fr);
    gap: 0.625rem 0.75rem;
    padding: 0.75rem 0.85rem;
  }

  .anchor-follow-btn {
    grid-column: 1 / -1;
    width: 100%;
  }

  .anchor-sub {
    column-gap: 0.35rem;
    row-gap: 0.2rem;
  }
}

@media (max-width: 380px) {
  .stage-auto-notice {
    top: 0.5rem;
    padding: 0.25rem 0.65rem;
    font-size: 0.7rem;
  }

  .live-controls {
    gap: 0.125rem;
    padding: 1.5rem 0.35rem 0.35rem;
  }

  .controls-left,
  .controls-right {
    gap: 0.125rem;
  }

  .live-status-label {
    display: none;
  }

  .ctrl-btn {
    width: 2.25rem;
    min-width: 2.25rem;
    height: 2.25rem;
    min-height: 2.25rem;
  }

  .ctrl-text-btn {
    min-height: 2.25rem;
    padding: 0 0.5rem;
    font-size: 0.72rem;
  }
}

@media (prefers-reduced-motion: reduce) {
  .live-status-dot,
  .chat-status.is-connecting .chat-status-dot {
    animation: none;
  }

  .live-controls {
    transition: none;
  }
}
</style>
