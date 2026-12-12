<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch, watchEffect } from 'vue'
import { RouterView, useRoute, useRouter } from 'vue-router'
import { useAppBootstrap } from '@/app/bootstrap/useAppBootstrap'
import { useMobileNavigation } from '@/app/navigation/useMobileNavigation'
import AppShell from '@/components/app-shell/AppShell.vue'
import PageTransition from '@/components/app-shell/PageTransition.vue'
import CommandPalette from '@/components/command/CommandPalette.vue'
import MediaPlayer from '@/components/media/MediaPlayer.vue'
import MiniPlayerBar from '@/components/media/MiniPlayerBar.vue'
import VideoTileContextMenu from '@/components/media/VideoTileContextMenu.vue'
import { UiSpinner } from '@/components/ui'
import { useServices } from '@/services/context'
import { useAppStore } from '@/stores/app'
import { useAuthStore } from '@/stores/auth'
import { useMediaStore } from '@/stores/media'
import { usePlayerStore } from '@/stores/player'
import { useQueueStore } from '@/stores/queue'
import { useSettingsStore } from '@/stores/settings'
import { useSleepTimerStore, type SleepTimerPreset } from '@/stores/sleepTimer'
import { useSubtitlesStore } from '@/stores/subtitles'
import type { MediaPlayerExposed } from '@/types/app'

type MediaPlayerBridge = Partial<MediaPlayerExposed> & {
  removeQueueItem?: (index: number) => void
  cyclePlayMode?: () => void
  toggleAutoNext?: (enabled: boolean) => void
  clearQueue?: () => void
  selectSleepTimer?: (preset: SleepTimerPreset) => void
  selectSleepPreset?: (preset: SleepTimerPreset) => void
  openPlugins?: () => void
}

const services = useServices()
const app = useAppStore()
const auth = useAuthStore()
const player = usePlayerStore()
const mediaStore = useMediaStore()
const queueStore = useQueueStore()
const settings = useSettingsStore()
const sleepTimer = useSleepTimerStore()
const subtitles = useSubtitlesStore()
const route = useRoute()
const router = useRouter()
const bootstrap = useAppBootstrap(services)

const mediaPlayerRef = ref<InstanceType<typeof MediaPlayer> | null>(null)
const playerBridge = computed<MediaPlayerBridge | null>(
  () => mediaPlayerRef.value as unknown as MediaPlayerBridge | null,
)
const immersive = computed(() => player.expanded || player.desktopMiniMode)

const onActiveWatchPage = computed(
  () => Boolean(player.session) && route.meta.mediaEntry === true && route.params.videoId === player.session?.videoId,
)

const showMiniPlayer = computed(
  () =>
    settings.settings.enableMiniPlayer &&
    !!player.session &&
    !player.expanded &&
    !player.desktopMiniMode &&
    route.path !== '/login' &&
    !onActiveWatchPage.value,
)

const miniPosterUrl = computed(() => {
  const session = player.session
  if (!session) return ''
  if (player.videoContext?.videoId === session.videoId && player.videoContext.posterUrl) {
    return player.videoContext.posterUrl
  }
  return mediaStore.previews[session.videoId]?.coverUrl ?? ''
})

const miniParts = computed(() => {
  const session = player.session
  if (!session || player.videoContext?.videoId !== session.videoId) return []
  return player.videoContext.parts
})

function openMiniPlayerVideo() {
  if (!player.session) return
  void router.push(`/video/${encodeURIComponent(player.session.videoId)}`)
}

function closeMiniPlayer() {
  if (sleepTimer.mode !== 'off') {
    handleSelectSleepTimer(0)
  }
  player.replace(null)
}

function handleToggleAudioFocus() {
  if (playerBridge.value?.toggleAudioFocus) {
    playerBridge.value.toggleAudioFocus()
    return
  }
  player.toggleAudioFocusMode()
}

function handleToggleDanmaku() {
  if (!settings.settings.showDanmaku) return
  if (playerBridge.value?.toggleDanmaku) {
    playerBridge.value.toggleDanmaku()
    return
  }
  const previous = settings.settings
  const nextDanmaku = { ...previous.danmaku, enabled: !previous.danmaku.enabled }
  settings.replace({ ...previous, danmaku: nextDanmaku })
  void services.settings
    .update({ danmaku: nextDanmaku })
    .then((next) => settings.replace(next))
    .catch(() => settings.replace(previous))
}

function handleToggleSubtitles() {
  if (!settings.settings.showSubtitles) return
  if (playerBridge.value?.toggleSubtitles) {
    playerBridge.value.toggleSubtitles()
    return
  }
  const previous = settings.settings
  const nextEnabled = !previous.subtitleEnabled
  settings.replace({ ...previous, subtitleEnabled: nextEnabled, showSubtitles: nextEnabled })
  subtitles.setPreference(nextEnabled)
  void services.settings
    .update({ subtitleEnabled: nextEnabled, showSubtitles: nextEnabled })
    .then((next) => settings.replace(next))
    .catch(() => {
      settings.replace(previous)
      subtitles.setPreference(previous.subtitleEnabled)
    })
}

function handleSelectSleepTimer(preset: SleepTimerPreset) {
  const selectFn = playerBridge.value?.selectSleepTimer ?? playerBridge.value?.selectSleepPreset
  if (selectFn) {
    selectFn(preset)
    return
  }
  if (preset === 0) {
    sleepTimer.cancel()
  } else if (preset === 'end-of-track') {
    sleepTimer.startEndOfTrack()
  } else {
    sleepTimer.startCountdown(preset)
  }
}

function handleOpenPlugins() {
  if (playerBridge.value?.openPlugins) {
    playerBridge.value.openPlugins()
    return
  }
  void router.push('/plugins')
}

// UXO #2: Disabling enableMiniPlayer while off the active Watch Page immediately stops background playback & cancels any fading sleep timer (0 zombie audio).
watch(
  () => settings.settings.enableMiniPlayer,
  (enabled) => {
    if (enabled || !player.session) return
    if (!onActiveWatchPage.value && !player.expanded) {
      if (sleepTimer.mode !== 'off') {
        handleSelectSleepTimer(0)
      }
      player.replace(null)
    }
  },
)

watch(
  () => player.commandPaletteOpen,
  (open) => {
    if (!open || !player.desktopMiniMode) return
    if (playerBridge.value?.toggleMiniMode) {
      void playerBridge.value.toggleMiniMode()
    } else {
      player.setCommandPaletteOpen(false)
    }
  },
)

watch(
  () => player.desktopMiniMode,
  (mini) => {
    if (mini && player.commandPaletteOpen) {
      player.setCommandPaletteOpen(false)
    }
  },
)

useMobileNavigation()
watchEffect(() => {
  document.documentElement.dataset.appearance = settings.settings.themeMode ?? (settings.settings.followSystem ? 'system' : 'light')
})
void bootstrap.start().catch(() => undefined)
onBeforeUnmount(bootstrap.stop)
</script>

<template>
  <div v-if="!app.ready && bootstrap.error.value" class="launch-state" role="alert">
    <h1>暂时无法启动</h1>
    <p>请重试，或重新打开应用。</p>
    <button @click="bootstrap.refresh">重试</button>
  </div>
  <div v-else-if="!app.ready" class="launch-state"><UiSpinner /></div>
  <template v-else>
    <AppShell
      :has-player="settings.settings.enableMiniPlayer && !!player.session && !onActiveWatchPage"
      :mini-player-visible="showMiniPlayer"
      :immersive="immersive"
      :authenticated="auth.status === 'authenticated'"
      :user-name="auth.user?.displayName ?? ''"
      :user-avatar-url="auth.user?.avatarId ?? ''"
      :user-id="auth.user?.userId ?? ''"
      :mobile-nav-position="settings.settings.mobileNavPosition"
      :session-expired="auth.sessionExpired"
      @dismiss-session-expired="auth.clearSessionExpired()"
    >
      <RouterView v-slot="{ Component, route: pageRoute }">
        <PageTransition>
          <KeepAlive
            :include="['HomePage', 'FollowingPage', 'SearchPage', 'HistoryPage', 'FavoritesPage', 'SpacePage', 'SettingsPage']"
            :max="7"
          >
            <component
              :is="Component"
              :key="pageRoute.meta.mediaEntry ? `/video/${pageRoute.params.videoId}` : pageRoute.meta.player ? 'player' : pageRoute.path"
            />
          </KeepAlive>
        </PageTransition>
      </RouterView>

      <template #overlay>
        <Transition name="mini-player-motion">
          <MiniPlayerBar
            v-if="showMiniPlayer && player.session"
            :session="player.session"
            :poster-url="miniPosterUrl"
            :buffering="player.buffering"
            :playback-error="player.playbackError"
            :loop-active="player.loopActive"
            :parts="miniParts"
            :queue-items="queueStore.items"
            :current-queue-index="queueStore.currentIndex"
            :play-mode="queueStore.playMode"
            :auto-next="queueStore.autoNext"
            :can-prev="player.canPrev"
            :can-next="player.canNext"
            :sleep-timer-mode="sleepTimer.mode"
            :sleep-timer-preset="sleepTimer.preset"
            :sleep-timer-formatted="sleepTimer.formattedRemaining"
            :sleep-timer-fading="sleepTimer.fading"
            @open="openMiniPlayerVideo"
            @toggle="playerBridge?.togglePlayback?.()"
            @prev="playerBridge?.playPrev?.()"
            @next="playerBridge?.playNext?.()"
            @close="closeMiniPlayer"
            @select-part="playerBridge?.selectPart?.($event)"
            @select-queue-item="playerBridge?.selectQueueItem?.($event)"
            @remove-queue-item="playerBridge?.removeQueueItem?.($event)"
            @cycle-play-mode="playerBridge?.cyclePlayMode?.()"
            @toggle-auto-next="playerBridge?.toggleAutoNext?.($event)"
            @clear-queue="playerBridge?.clearQueue?.()"
            @select-sleep-timer="handleSelectSleepTimer"
            @start-radio="() => playerBridge?.startSimilarRadio?.()"
            @stop-radio="() => playerBridge?.stopSimilarRadio?.()"
          />
        </Transition>
      </template>
    </AppShell>

    <CommandPalette
      :on-toggle-playback="() => playerBridge?.togglePlayback?.()"
      :on-play-next="() => playerBridge?.playNext?.()"
      :on-toggle-audio-focus="handleToggleAudioFocus"
      :on-toggle-danmaku="handleToggleDanmaku"
      :on-toggle-subtitles="handleToggleSubtitles"
      :on-select-sleep-timer="handleSelectSleepTimer"
      :on-open-plugins="handleOpenPlugins"
    />

    <VideoTileContextMenu />

    <div
      v-if="player.session"
      class="player-background-dock"
      inert
      aria-hidden="true"
    >
      <MediaPlayer ref="mediaPlayerRef" />
    </div>
  </template>
</template>

<style>
:root { font-family: "Inter", "Noto Sans SC", "Microsoft YaHei", system-ui, sans-serif; font-synthesis: none; line-height: 1.5; color: var(--ink); background: var(--surface); color-scheme: light; --error: #b44137; }
:root { --bottom-nav-offset: 0px; --mini-player-offset: 0px; --bottom-chrome-offset: 0px; }
:root:has(.shell.has-mini-player) { --mini-player-offset: calc(3.5rem + env(safe-area-inset-bottom, 0px)); --bottom-chrome-offset: var(--mini-player-offset); }
@media (max-width: 600px) {
  :root:has(.shell.nav-mode-auto.has-bottom-nav) { --bottom-nav-offset: calc(3.25rem + env(safe-area-inset-bottom, 0px)); --bottom-chrome-offset: var(--bottom-nav-offset); }
  :root:has(.shell.nav-mode-auto.has-bottom-nav.has-mini-player) { --mini-player-offset: 3.5rem; --bottom-chrome-offset: calc(var(--bottom-nav-offset) + var(--mini-player-offset)); }
}
@media (max-width: 750px) {
  :root:has(.shell.nav-mode-bottom.has-bottom-nav) { --bottom-nav-offset: calc(3.25rem + env(safe-area-inset-bottom, 0px)); --bottom-chrome-offset: var(--bottom-nav-offset); }
  :root:has(.shell.nav-mode-bottom.has-bottom-nav.has-mini-player) { --mini-player-offset: 3.5rem; --bottom-chrome-offset: calc(var(--bottom-nav-offset) + var(--mini-player-offset)); }
}
:root:has(.shell.immersive) { background: #000; }
body { margin: 0; }
html, body, #app { min-width: 320px; height: 100%; overflow: hidden; }
button, input, select { font: inherit; }
button, a, input, select, summary { -webkit-tap-highlight-color: transparent; }
button { display: inline-flex; justify-content: center; align-items: center; gap: .45rem; min-height: 2.5rem; padding: .4rem .9rem; border: 1px solid var(--line); border-radius: .25rem; background: var(--surface); color: var(--ink); cursor: pointer; }
button:hover { background: var(--soft); }
button:active:not(:disabled) { background: var(--soft); opacity: .78; }
button:disabled { opacity: .45; cursor: default; }
button:focus-visible, a:focus-visible, input:focus-visible, select:focus-visible, summary:focus-visible { outline: 2px solid var(--focus); outline-offset: 4px; }
a { color: inherit; text-underline-offset: .25em; }svg { width: 1.1rem; height: 1.1rem; flex-shrink: 0; stroke-width: 1.5; }
input, select { min-width: 0; color: inherit; accent-color: var(--ink); }select { max-width: 100%; background: var(--surface); border: 0; padding: .5rem; }
input[type=text] { padding: .65rem .75rem; border: 1px solid var(--line); border-radius: .25rem; background: var(--surface); }
h1, h2, h3, p { margin: 0; }h1 { font-size: 1.3rem; line-height: 1.5; font-weight: 600; }h2 { font-size: 1rem; font-weight: 550; }
.primary { background: var(--ink); color: var(--surface); border-color: var(--ink); }
.primary:hover { opacity: .85; background: var(--ink); }
.primary:active:not(:disabled) { background: var(--ink); opacity: .78; }
.icon-button { width: 2.5rem; padding: .5rem; border: 0; background: transparent; }
.text-button { padding: .5rem 0; background: transparent; border: 0; color: var(--muted); }
.empty-state { display: grid; justify-items: center; align-content: center; gap: 1rem; min-height: 45vh; color: var(--muted); font-size: .85rem; text-align: center; }
.message { margin-top: 1rem; color: var(--muted); font-size: .8rem; }.error { color: var(--error, #b44137); }
.launch-state { display: grid; justify-items: center; align-content: center; gap: 1rem; min-height: 100dvh; font-size: .85rem; }.launch-state p { color: var(--muted); }
.sr-only { position: absolute; width: 1px; height: 1px; padding: 0; overflow: hidden; clip: rect(0,0,0,0); white-space: nowrap; border: 0; }
.player-background-dock { position: fixed; left: -9999px; top: 0; width: 1px; height: 1px; opacity: 0; pointer-events: none; visibility: hidden; overflow: hidden; }
.mini-player-motion-enter-active, .mini-player-motion-leave-active { transition: opacity var(--motion-duration) var(--motion-easing), transform var(--motion-duration) var(--motion-easing); }
.mini-player-motion-enter-from, .mini-player-motion-leave-to { opacity: 0; transform: translateY(1rem); }
.fade-enter-active, .fade-leave-active { transition: opacity var(--motion-duration) var(--motion-easing); }
.fade-enter-from, .fade-leave-to { opacity: 0; }
.panel-enter-active, .panel-leave-active { transition: transform var(--motion-duration) var(--motion-easing); }
.panel-enter-from, .panel-leave-to { transform: translateX(100%); }
.content-motion-enter-active, .content-motion-leave-active, .popover-motion-enter-active, .popover-motion-leave-active { transition: opacity var(--motion-duration) var(--motion-easing), transform var(--motion-duration) var(--motion-easing); }
.content-motion-enter-from { opacity: 0; transform: translateX(.75rem); }
.content-motion-leave-to { opacity: 0; transform: translateX(-.5rem); }
.popover-motion-enter-from, .popover-motion-leave-to { opacity: 0; transform: translateY(-.25rem) scale(.98); }
.popover-motion-enter-active, .popover-motion-leave-active { transform-origin: top right; }
.dialog-motion-enter-active, .dialog-motion-leave-active { transition: opacity var(--motion-duration) var(--motion-easing), transform var(--motion-duration) var(--motion-easing); }
.dialog-motion-enter-active::backdrop, .dialog-motion-leave-active::backdrop { transition: opacity var(--motion-duration) var(--motion-easing); }
.dialog-motion-enter-from, .dialog-motion-leave-to { opacity: 0; transform: translateY(.5rem) scale(.98); }
.dialog-motion-enter-from::backdrop, .dialog-motion-leave-to::backdrop { opacity: 0; }
.dialog-motion-leave-active { pointer-events: none; }
:root[data-appearance="dark"] { color-scheme: dark; --ink: #eeeeee; --muted: #9a9a9a; --line: #2b2b2b; --surface: #141414; --soft: #202020; --focus: #b8b8b8; --error: #e07a70; }
@media (prefers-color-scheme: dark) { :root[data-appearance="system"] { color-scheme: dark; --ink: #eeeeee; --muted: #9a9a9a; --line: #2b2b2b; --surface: #141414; --soft: #202020; --focus: #b8b8b8; --error: #e07a70; } }
@media (prefers-reduced-motion: reduce) { :root { --motion-duration: 0s; } *, *::before, *::after { scroll-behavior: auto !important; } }
</style>
