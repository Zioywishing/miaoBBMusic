<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import {
  ArrowDown,
  ArrowLeft,
  Maximize,
  MessageSquare,
  Minimize,
  Pause,
  Play,
  RotateCw,
  Send,
  User,
  UserCheck,
  UserPlus,
  Volume2,
  VolumeX,
} from '@lucide/vue'
import DanmakuOverlay from '@/components/player/DanmakuOverlay.vue'
import { UiButton, UiIconButton, UiSkeleton, UiSpinner } from '@/components/ui'
import type { LiveRoomViewModel } from '@/pages/live/hooks/useLiveRoomPage'

const CONTROLS_IDLE_MS = 2500

const props = defineProps<{
  model: LiveRoomViewModel
  attachVideo: (el: HTMLVideoElement | null) => void
}>()

const emit = defineEmits<{
  back: []
  retry: []
  togglePause: []
  reloadStream: []
  selectQuality: [qn: number]
  setVolume: [volume: number]
  toggleMute: []
  toggleDanmaku: []
  toggleFullscreen: []
  updateChatDraft: [value: string]
  sendChat: []
  toggleFollow: []
  openAnchorSpace: []
  goLogin: []
}>()

const videoRef = ref<HTMLVideoElement | null>(null)
const chatListRef = ref<HTMLElement | null>(null)
const stageRef = ref<HTMLElement | null>(null)
const pinnedToBottom = ref(true)
const avatarBroken = ref(false)
const qualityMenuOpen = ref(false)
const controlsVisible = ref(true)
const controlsFocused = ref(false)

let hideTimer: ReturnType<typeof setTimeout> | null = null

const effectiveVolume = computed(() => (props.model.muted ? 0 : Math.max(0, Math.min(1, props.model.volume))))
const volumeFillPercent = computed(() => `${Math.round(effectiveVolume.value * 100)}%`)

const shouldKeepControlsVisible = computed(
  () =>
    !props.model.isLive
    || props.model.paused
    || Boolean(props.model.streamError)
    || qualityMenuOpen.value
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

function onStagePointerMove() {
  revealControls()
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

function onStageFocusOut(event: FocusEvent) {
  const nextTarget = event.relatedTarget
  if (nextTarget instanceof Node && stageRef.value?.contains(nextTarget)) return
  controlsFocused.value = false
  qualityMenuOpen.value = false
  scheduleHide()
}

function onVideoClick() {
  if (qualityMenuOpen.value) {
    qualityMenuOpen.value = false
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
  scheduleHide()
})

onBeforeUnmount(() => {
  clearHideTimer()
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
        <ArrowLeft />
      </UiIconButton>
      <span class="room-topbar-title">{{ model.detail?.title || `直播间 ${model.roomId}` }}</span>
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
          :class="{ 'controls-hidden': !controlsShown }"
          data-testid="live-stage-box"
          @pointermove="onStagePointerMove"
          @pointerleave="onStagePointerLeave"
          @focusin="onStageFocusIn"
          @focusout="onStageFocusOut"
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

            <div v-if="model.playerState === 'loading' || model.playerState === 'buffering'" class="stage-center-status">
              <UiSpinner />
            </div>

            <div v-else-if="model.streamError" class="stage-offline-overlay" role="alert">
              <p>{{ model.streamError }}</p>
              <button type="button" class="stage-action-btn" @click="emit('reloadStream')">刷新流</button>
            </div>

            <div
              class="live-controls"
              :class="{ 'is-hidden': !controlsShown }"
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

                <div v-if="model.acceptQn.length > 0" class="quality-wrap">
                  <button
                    type="button"
                    class="ctrl-text-btn"
                    aria-label="直播画质"
                    :aria-expanded="qualityMenuOpen"
                    @click="qualityMenuOpen = !qualityMenuOpen"
                  >
                    {{ currentQualityLabel() }}
                  </button>
                  <div v-if="qualityMenuOpen" class="quality-menu" role="menu">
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
            data-testid="live-chat-list"
            @scroll.passive="onChatScroll"
          >
            <p v-if="model.messages.length === 0" class="chat-empty">
              {{ model.isLive ? '等待新的弹幕消息…' : '开播后实时弹幕将在此显示' }}
            </p>
            <div
              v-for="msg in model.messages"
              :key="msg.id"
              class="chat-row"
              data-testid="live-chat-row"
            >
              <span class="chat-user">{{ msg.uname }}</span>
              <span class="chat-text">{{ msg.text }}</span>
            </div>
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
            @submit.prevent="emit('sendChat')"
          >
            <input
              type="text"
              class="composer-input"
              aria-label="发送直播弹幕"
              placeholder="发一条弹幕…"
              maxlength="40"
              :value="model.chatDraft"
              @input="emit('updateChatDraft', ($event.target as HTMLInputElement).value)"
              @keydown.stop
            />
            <button
              type="submit"
              class="composer-send-btn"
              aria-label="发送弹幕"
              :disabled="model.sendingChat || !model.chatDraft.trim()"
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
  </section>
</template>

<style scoped>
.live-room-page {
  display: grid;
  gap: 0.75rem;
  min-width: 0;
}

.live-room-page.is-fullscreen {
  position: fixed;
  inset: 0;
  z-index: 60;
  background: #000000;
  gap: 0;
}

.live-room-page.is-fullscreen .room-layout {
  grid-template-columns: minmax(0, 1fr);
  gap: 0;
  max-width: none;
  width: 100%;
  height: 100%;
  padding: 0;
}

.live-room-page.is-fullscreen .room-stage-col {
  width: 100%;
  height: 100%;
  gap: 0;
}

.live-room-page.is-fullscreen .stage-box {
  position: relative;
  top: auto;
  width: 100%;
  height: 100%;
  max-height: none;
  aspect-ratio: auto;
  border: 0;
  border-radius: 0;
  box-shadow: none;
}

.room-topbar {
  display: flex;
  align-items: center;
  gap: 0.5rem;
  min-height: 2.25rem;
  min-width: 0;
}

.room-back-btn {
  margin-left: -0.35rem;
}

.room-topbar-title {
  font-size: var(--text-meta, 0.8125rem);
  font-weight: 500;
  color: var(--muted);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.room-loading {
  display: grid;
  gap: 1rem;
}

.room-error {
  display: grid;
  justify-items: center;
  gap: 0.85rem;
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
  overflow: hidden;
}

.stage-box.controls-hidden .live-video {
  cursor: none;
}

.live-video {
  display: block;
  width: 100%;
  height: 100%;
  object-fit: contain;
  background: #0B0C0F;
}

.stage-center-status {
  position: absolute;
  inset: 0;
  display: grid;
  place-items: center;
  color: #F2F3F5;
  pointer-events: none;
}

.stage-offline-overlay {
  position: absolute;
  inset: 0;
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
  z-index: 4;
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

.quality-menu {
  position: absolute;
  right: 0;
  bottom: calc(100% + 0.5rem);
  display: grid;
  gap: 0.125rem;
  min-width: 6rem;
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
  overflow: hidden;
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
  overscroll-behavior: contain;
  padding: 0.75rem 1rem;
  display: flex;
  flex-direction: column;
  gap: 0.25rem;
  min-width: 0;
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
  right: 0.75rem;
  bottom: 0.75rem;
  display: inline-flex;
  align-items: center;
  gap: 0.3rem;
  min-height: 2.25rem;
  padding: 0 0.8rem;
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-pill, 999px);
  background: var(--surface-3);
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

@media (max-width: 999px) {
  .room-layout {
    grid-template-columns: minmax(0, 1fr);
    gap: 0.875rem;
  }

  .stage-box {
    position: sticky;
    top: 0;
    z-index: 10;
    max-height: 44svh;
    border-radius: 0;
    box-shadow: none;
    border-bottom: 1px solid var(--border-subtle);
  }

  .chat-col {
    height: auto;
    min-height: 18rem;
  }

  .chat-list {
    max-height: 42svh;
  }

  .chat-composer {
    padding-bottom: max(0.625rem, env(safe-area-inset-bottom, 0px));
  }
}

@media (max-width: 600px), (pointer: coarse) {
  .volume-control {
    display: none;
  }

  .ctrl-btn,
  .ctrl-text-btn,
  .anchor-follow-btn,
  .scroll-bottom-btn,
  .composer-send-btn,
  .guest-login-link {
    min-height: 2.75rem;
  }

  .ctrl-btn {
    width: 2.75rem;
    min-width: 2.75rem;
  }

  .composer-input {
    min-height: 2.5rem;
  }
}

@media (max-width: 420px) {
  .live-controls {
    gap: 0.2rem;
    padding: 1.5rem 0.35rem 0.35rem;
  }

  .controls-left,
  .controls-right {
    gap: 0.125rem;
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

  .live-status-label {
    margin-left: 0.125rem;
    padding: 0.15rem 0.45rem;
    gap: 0.25rem;
    font-size: 0.7rem;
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
