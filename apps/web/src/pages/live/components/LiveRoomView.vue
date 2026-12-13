<script setup lang="ts">
import { nextTick, ref, watch } from 'vue'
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
const pinnedToBottom = ref(true)
const avatarBroken = ref(false)
const qualityMenuOpen = ref(false)

watch(videoRef, (el) => {
  props.attachVideo(el)
}, { immediate: true })

watch(() => props.model.detail?.avatarUrl, () => {
  avatarBroken.value = false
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
}
</script>

<template>
  <section class="live-room-page" :class="{ 'is-fullscreen': model.fullscreen }" aria-label="直播间">
    <div v-if="!model.fullscreen" class="room-topbar">
      <UiIconButton class="icon-button" aria-label="返回" @click="emit('back')">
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
        <div class="stage-box" data-testid="live-stage-box">
          <template v-if="model.isLive">
            <video
              ref="videoRef"
              class="live-video"
              playsinline
              autoplay
              :poster="model.detail.keyframeUrl || model.detail.coverUrl"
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

            <div class="live-controls" role="toolbar" aria-label="直播控制栏">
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
                    :value="model.muted ? 0 : model.volume"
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
              <span aria-hidden="true">·</span>
              <span>{{ model.onlineLabel }}</span>
              <template v-if="model.detail.areaName">
                <span aria-hidden="true">·</span>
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
            <UserCheck v-if="model.following" aria-hidden="true" />
            <UserPlus v-else aria-hidden="true" />
            <span>{{ model.following ? '已关注' : '关注' }}</span>
          </UiButton>
        </header>
      </div>

      <!-- Right / Bottom Independent Monochrome Chat Column -->
      <aside v-if="!model.fullscreen" class="chat-col" aria-label="实时聊天" data-testid="live-chat-panel">
        <div class="chat-header">
          <h2>实时聊天</h2>
          <span class="chat-status">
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
            <ArrowDown aria-hidden="true" />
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
              <Send aria-hidden="true" />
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
.live-room-page { display: grid; gap: .75rem; min-width: 0; }
.live-room-page.is-fullscreen { position: fixed; inset: 0; z-index: 60; background: #000; gap: 0; }
.live-room-page.is-fullscreen .room-layout,
.live-room-page.is-fullscreen .room-stage-col,
.live-room-page.is-fullscreen .stage-box { height: 100%; max-height: none; border-radius: 0; }

.room-topbar { display: flex; align-items: center; gap: .5rem; min-width: 0; }
.room-topbar-title { font-size: .88rem; font-weight: 550; color: var(--muted); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }

.room-loading { display: grid; gap: 1rem; }
.room-error { display: grid; justify-items: center; gap: .85rem; padding: 3rem 1rem; color: var(--muted); text-align: center; }

.room-layout {
  display: grid;
  grid-template-columns: minmax(0, 1fr) 22.5rem;
  gap: 1.5rem;
  align-items: start;
  min-width: 0;
}

.room-stage-col {
  display: grid;
  gap: 1rem;
  min-width: 0;
}

.stage-box {
  position: relative;
  width: 100%;
  aspect-ratio: 16 / 9;
  background: #0d0d0d;
  border-radius: var(--ui-radius, .25rem);
  overflow: hidden;
}

.live-video {
  display: block;
  width: 100%;
  height: 100%;
  object-fit: contain;
  background: #0d0d0d;
}

.stage-center-status {
  position: absolute;
  inset: 0;
  display: grid;
  place-items: center;
  color: #f5f5f5;
  pointer-events: none;
}

.stage-offline-overlay {
  position: absolute;
  inset: 0;
  display: grid;
  justify-items: center;
  align-content: center;
  gap: .85rem;
  padding: 1.5rem;
  background: rgba(14, 14, 14, .88);
  color: #f5f5f5;
  text-align: center;
  font-size: .9rem;
}
.offline-heading { margin: 0; font-size: 1rem; font-weight: 550; color: #f5f5f5; }
.offline-actions { display: flex; flex-wrap: wrap; justify-content: center; gap: .75rem; }
.stage-action-btn {
  min-height: 2.5rem;
  padding: .4rem 1rem;
  border: 1px solid rgba(255, 255, 255, .28);
  border-radius: .25rem;
  background: transparent;
  color: #f5f5f5;
  font-size: .84rem;
}
.stage-action-btn:hover { background: rgba(255, 255, 255, .12); }
.stage-link-btn {
  min-height: 2.5rem;
  padding: .4rem .5rem;
  border: 0;
  background: transparent;
  color: #d4d4d4;
  font-size: .84rem;
  text-decoration: underline;
  text-underline-offset: .25em;
}
.stage-link-btn:hover { background: transparent; color: #ffffff; }

.live-controls {
  position: absolute;
  left: 0;
  right: 0;
  bottom: 0;
  z-index: 4;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: .5rem;
  padding: 1rem .65rem .45rem;
  background: linear-gradient(to top, rgba(0, 0, 0, .78), transparent);
  color: #f5f5f5;
}
.controls-left,
.controls-right {
  display: flex;
  align-items: center;
  gap: .25rem;
  min-width: 0;
}
.ctrl-btn {
  display: grid;
  place-items: center;
  width: 2.5rem;
  min-width: 2.5rem;
  min-height: 2.5rem;
  padding: 0;
  border: 0;
  border-radius: .25rem;
  background: transparent;
  color: #f5f5f5;
}
.ctrl-btn:hover { background: rgba(255, 255, 255, .14); }
.ctrl-btn.is-off { opacity: .5; }
.ctrl-text-btn {
  min-height: 2.5rem;
  padding: 0 .5rem;
  border: 0;
  border-radius: .25rem;
  background: transparent;
  color: #f5f5f5;
  font-size: .78rem;
  font-variant-numeric: tabular-nums;
}
.ctrl-text-btn:hover { background: rgba(255, 255, 255, .14); }
.live-status-label {
  display: inline-flex;
  align-items: center;
  gap: .35rem;
  padding: 0 .35rem;
  font-size: .76rem;
  color: #e5e5e5;
  white-space: nowrap;
}
.live-status-dot {
  width: 5px;
  height: 5px;
  border-radius: 50%;
  background: #f5f5f5;
}
.volume-control {
  display: inline-flex;
  align-items: center;
  gap: .25rem;
}
.volume-slider {
  width: 4.25rem;
  accent-color: #ffffff;
}
.quality-wrap { position: relative; }
.quality-menu {
  position: absolute;
  right: 0;
  bottom: calc(100% + .35rem);
  display: grid;
  min-width: 5.5rem;
  padding: .25rem;
  border: 1px solid rgba(255, 255, 255, .16);
  border-radius: .25rem;
  background: #141414;
}
.quality-opt {
  justify-content: flex-start;
  min-height: 2.25rem;
  padding: .25rem .6rem;
  border: 0;
  border-radius: .2rem;
  background: transparent;
  color: #bdbdbd;
  font-size: .78rem;
  white-space: nowrap;
}
.quality-opt:hover { background: rgba(255, 255, 255, .1); color: #ffffff; }
.quality-opt.is-active { color: #ffffff; font-weight: 600; }

.anchor-strip {
  display: grid;
  grid-template-columns: auto minmax(0, 1fr) auto;
  align-items: center;
  gap: .85rem;
  padding-bottom: .75rem;
  border-bottom: 1px solid var(--line);
}
.anchor-avatar {
  width: 2.25rem;
  height: 2.25rem;
  min-height: 2.25rem;
  padding: 0;
  border: 1px solid var(--line);
  border-radius: 50%;
  background: var(--soft);
  color: var(--muted);
  overflow: hidden;
  display: grid;
  place-items: center;
  flex-shrink: 0;
}
.anchor-avatar img { display: block; width: 100%; height: 100%; object-fit: cover; }
.anchor-meta { display: grid; gap: .2rem; min-width: 0; }
.anchor-meta h1 { font-size: 1rem; font-weight: 600; line-height: 1.35; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.anchor-sub {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: .3rem;
  font-size: .78rem;
  color: var(--muted);
  font-variant-numeric: tabular-nums;
}
.anchor-name-btn {
  display: inline;
  min-height: 0;
  padding: 0;
  border: 0;
  background: transparent;
  color: var(--ink);
  font-size: inherit;
  font-weight: 500;
}
.anchor-name-btn:hover { background: transparent; text-decoration: underline; }
.anchor-follow-btn { min-height: 2.5rem; flex-shrink: 0; }

/* Independent Monochrome Chat Column */
.chat-col {
  display: grid;
  grid-template-rows: auto minmax(0, 1fr) auto;
  height: min(36rem, calc(100svh - var(--bar-height) - 6.5rem));
  padding-left: 1.25rem;
  border-left: 1px solid var(--line);
  min-width: 0;
}
.chat-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: .5rem;
  padding-bottom: .65rem;
  border-bottom: 1px solid var(--line);
}
.chat-header h2 { font-size: .88rem; font-weight: 600; }
.chat-status { font-size: .74rem; color: var(--muted); }

.chat-scroll-wrap {
  position: relative;
  min-height: 0;
  display: grid;
}
.chat-list {
  overflow-y: auto;
  overscroll-behavior: contain;
  padding: .65rem 0;
  display: flex;
  flex-direction: column;
  gap: .2rem;
  min-width: 0;
}
.chat-empty {
  margin: auto 0;
  text-align: center;
  font-size: .8rem;
  color: var(--muted);
}
.chat-row {
  padding: .24rem 0;
  font-size: .82rem;
  line-height: 1.55;
  overflow-wrap: anywhere;
  user-select: text;
  -webkit-user-select: text;
}
.chat-user {
  color: var(--muted);
  font-weight: 500;
  margin-right: .35rem;
}
.chat-text { color: var(--ink); }

.scroll-bottom-btn {
  position: absolute;
  right: .25rem;
  bottom: .5rem;
  display: inline-flex;
  align-items: center;
  gap: .25rem;
  min-height: 2.5rem;
  padding: 0 .65rem;
  border: 1px solid var(--line);
  border-radius: 999px;
  background: var(--surface);
  color: var(--ink);
  font-size: .76rem;
}

.chat-composer {
  display: grid;
  gap: .35rem;
  padding-top: .6rem;
  border-top: 1px solid var(--line);
}
.chat-feedback { margin: 0; font-size: .75rem; color: var(--error, #b44137); }
.composer-form {
  display: flex;
  align-items: center;
  gap: .5rem;
  min-width: 0;
}
.composer-input {
  flex: 1;
  min-width: 0;
  min-height: 2.5rem;
  padding: .4rem 0;
  border: 0;
  border-bottom: 1px solid var(--line);
  border-radius: 0;
  background: transparent;
  color: var(--ink);
  font-size: .84rem;
}
.composer-input:focus { outline: none; border-bottom-color: var(--ink); }
.composer-send-btn {
  min-height: 2.5rem;
  padding: .35rem .7rem;
  border: 0;
  background: transparent;
  color: var(--ink);
  font-size: .82rem;
  font-weight: 550;
  flex-shrink: 0;
}
.composer-send-btn:hover:not(:disabled) { background: var(--soft); }
.composer-guest {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: .5rem;
  min-height: 2.5rem;
  font-size: .8rem;
  color: var(--muted);
}
.guest-login-link {
  min-height: 2.5rem;
  padding: 0 .35rem;
  border: 0;
  background: transparent;
  color: var(--ink);
  font-size: .8rem;
  text-decoration: underline;
  text-underline-offset: .25em;
}

@media (max-width: 999px) {
  .room-layout {
    grid-template-columns: minmax(0, 1fr);
    gap: .85rem;
  }
  .stage-box {
    position: sticky;
    top: 0;
    z-index: 10;
    max-height: 44svh;
    border-radius: 0;
  }
  .chat-col {
    height: auto;
    min-height: 18rem;
    padding-left: 0;
    border-left: 0;
  }
  .chat-list {
    max-height: 42svh;
  }
  .chat-composer {
    padding-bottom: max(.5rem, env(safe-area-inset-bottom, 0px));
  }
}

@media (max-width: 600px) {
  .volume-control { display: none; }
  .ctrl-btn,
  .ctrl-text-btn,
  .anchor-follow-btn,
  .scroll-bottom-btn,
  .composer-input,
  .composer-send-btn,
  .guest-login-link { min-height: 2.75rem; }
  .ctrl-btn { width: 2.75rem; min-width: 2.75rem; }
}
</style>
