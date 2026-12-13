<script setup lang="ts">
import { computed, defineAsyncComponent, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { navigateBack, registerBackHandler } from '@/app/navigation/back'
import PlayerPluginList from '@/components/PlayerPluginList.vue'
import PlayerView from '@/pages/player/components/PlayerView.vue'
import { useWebPlayerPage } from '@/pages/player/hooks/useWebPlayerPage'
import { useServices } from '@/services/context'
import { useAuthStore } from '@/stores/auth'
import { useMediaStore } from '@/stores/media'
import { usePlayerStore } from '@/stores/player'
import { useSettingsStore } from '@/stores/settings'
import type { VideoCardModel, VideoPartModel, VideoSeason } from '@/types/app'

const PlaybackPluginDetail = defineAsyncComponent(() => import('@/pages/plugin-detail/index.vue'))

const props = withDefaults(
  defineProps<{
    videoId?: string
    posterUrl?: string
    parts?: VideoPartModel[]
    season?: VideoSeason | null
    nextRelated?: VideoCardModel | null
    autoExpand?: boolean
  }>(),
  {
    videoId: '',
    posterUrl: '',
    parts: () => [],
    season: null,
    nextRelated: null,
    autoExpand: false,
  },
)

const emit = defineEmits<{
  close: []
  selectPart: [partId: string]
  autoExpanded: []
}>()

const services = useServices()
const router = useRouter()
const route = useRoute()
const player = usePlayerStore()
const mediaStore = useMediaStore()
const authStore = useAuthStore()
const settingsStore = useSettingsStore()

const activeVideoId = computed(() => props.videoId || player.session?.videoId || '')
const activePosterUrl = computed(
  () =>
    props.posterUrl ||
    (player.videoContext?.videoId === activeVideoId.value ? player.videoContext.posterUrl : '') ||
    mediaStore.previews[activeVideoId.value]?.coverUrl ||
    '',
)
const activeParts = computed<VideoPartModel[]>(() =>
  props.parts.length
    ? props.parts
    : player.videoContext?.videoId === activeVideoId.value
      ? player.videoContext.parts
      : [],
)
const activeSeason = computed<VideoSeason | null>(
  () =>
    props.season ??
    (player.videoContext?.videoId === activeVideoId.value
      ? (player.videoContext.season ?? player.videoContext.detail?.season ?? null)
      : null),
)
const activeNextRelated = computed<VideoCardModel | null>(() =>
  props.nextRelated ??
  (player.videoContext?.videoId === activeVideoId.value ? player.videoContext.nextRelated : null),
)

const slot = ref<HTMLElement>()
const stage = ref<HTMLElement>()
const moving = ref(false)
let animation: Animation | undefined
let revision = 0
let bgNavIntent = 0

const canDock = computed(
  () =>
    !!player.session &&
    !!player.dockHost &&
    player.dockHost.isConnected &&
    player.dockVideoId === player.session.videoId,
)

async function switchTrackInBackground(videoId: string, preferredPartId?: string) {
  const intent = ++bgNavIntent
  try {
    const existingDetail =
      player.videoContext?.videoId === videoId ? player.videoContext.detail : null
    const detail = existingDetail ?? (await services.catalog.getVideo(videoId))
    if (intent !== bgNavIntent || !player.session) return
    const targetPartId =
      (preferredPartId && detail.parts.some((p) => p.partId === preferredPartId)
        ? preferredPartId
        : detail.parts[0]?.partId) ?? ''
    if (!targetPartId) return
    const nextSession = await services.playback.create({ videoId, partId: targetPartId }, detail)
    if (intent !== bgNavIntent || !player.session) return
    const poster = detail.coverId || mediaStore.previews[videoId]?.coverUrl || ''
    if (poster) {
      mediaStore.remember({
        mediaKey: videoId,
        title: detail.title,
        authorName: detail.authorName,
        coverUrl: poster,
      })
    }
    player.setVideoContext({
      videoId,
      posterUrl: poster,
      parts: detail.parts,
      nextRelated: null,
      detail,
      season: detail.season ?? null,
    })
    player.replace(nextSession)
    if (settingsStore.showRelated) {
      void services.catalog
        .related(videoId)
        .then((items) => {
          if (player.videoContext?.videoId === videoId) {
            player.setVideoContext({
              ...player.videoContext,
              nextRelated: items[0] ?? null,
            })
          }
        })
        .catch(() => undefined)
    }
  } catch {
    // Keep current session intact on background load failure
  }
}

const { vm, actions } = useWebPlayerPage(services, {
  posterUrl: () => activePosterUrl.value,
  parts: () => activeParts.value,
  season: () => activeSeason.value,
  nextRelated: () => activeNextRelated.value,
  isBackground: () => isBackground.value,
  onRememberMedia(item) {
    mediaStore.remember({
      mediaKey: item.videoId,
      title: item.title,
      authorName: item.authorName,
      coverUrl: item.coverId,
    })
  },
  onNavigateVideo(videoId, options) {
    if (isBackground.value) {
      void switchTrackInBackground(videoId, options?.partId)
      return
    }
    const query: Record<string, string> = { play: '1' }
    if (options?.partId) query.part = options.partId
    if (options?.keepFullscreen) query.fs = '1'
    void router.push({ path: `/video/${encodeURIComponent(videoId)}`, query })
  },
})

const isBackground = computed(
  () => !vm.value.fullscreen && !player.desktopMiniMode && !moving.value && !canDock.value,
)
const teleportTarget = computed<string | HTMLElement>(() =>
  vm.value.fullscreen || player.desktopMiniMode || moving.value
    ? 'body'
    : canDock.value
      ? player.dockHost!
      : 'body',
)
const teleportDisabled = computed(() => isBackground.value)

const showPluginDetail = computed(
  () =>
    route.meta.pluginMode === 'playback' &&
    Boolean(route.params.pluginId) &&
    (!isBackground.value || vm.value.fullscreen),
)

const entryPath = () => `/video/${encodeURIComponent(activeVideoId.value)}`

function back() {
  if (player.expanded) {
    void actions.exitFullscreen()
  } else {
    emit('close')
    navigateBack(router)
  }
}

function handleSelectPart(partId: string) {
  emit('selectPart', partId)
  void actions.selectPart(partId)
}

function handleLogin() {
  if (player.expanded) void actions.exitFullscreen()
  void router.push('/login')
}

const removeBack = registerBackHandler(() => {
  if (player.desktopMiniMode) {
    void actions.toggleMiniMode()
    return true
  }
  if (!player.expanded) return false
  void actions.exitFullscreen()
  return true
})

// Zero-audio-dropout visibility sync with WebPipeline (background OR pure audio focus pauses video decode)
const stageNeedsVideo = computed(() => !isBackground.value && !player.audioFocusMode)
watch(
  stageNeedsVideo,
  (visible) => {
    void actions.setVisibility(visible)
  },
  { immediate: true },
)

// Auto-expand when ?fs=1 or pendingAutoExpand is requested
watch(
  () => [props.autoExpand, player.pendingAutoExpand, !!vm.value.session, vm.value.fullscreen] as const,
  ([propAuto, storeAuto, hasSession, isFullscreen]) => {
    if (!hasSession) return
    if (!propAuto && !storeAuto) return
    if (storeAuto) player.consumeAutoExpand()
    if (!isFullscreen) {
      void actions.fullscreen().finally(() => emit('autoExpanded'))
    } else {
      emit('autoExpanded')
    }
  },
  { immediate: true },
)

watch(
  () => player.expanded,
  async (expanded) => {
    if (!expanded && !canDock.value) {
      settle()
      return
    }
    const element = stage.value
    const placeholder = canDock.value ? player.dockHost : slot.value
    if (!element || !placeholder || !placeholder.isConnected) {
      settle()
      return
    }
    const current = ++revision
    const start = element.getBoundingClientRect()
    animation?.cancel()
    moving.value = true
    await nextTick()
    if (current !== revision || !stage.value) return
    const end = expanded ? element.getBoundingClientRect() : placeholder.getBoundingClientRect()
    const style = getComputedStyle(element)
    const time = style.getPropertyValue('--motion-duration').trim()
    const duration = (parseFloat(time) || 0) * (time.endsWith('ms') ? 1 : 1000) * 2
    const frame = (rect: { x: number; y: number; width: number; height: number }, radius: string) => ({
      left: `${rect.x}px`,
      top: `${rect.y}px`,
      width: `${rect.width}px`,
      height: `${rect.height}px`,
      borderRadius: radius,
    })
    const finish = () => {
      if (current !== revision) return
      animation?.cancel()
      animation = undefined
      moving.value = false
      void nextTick(() => stage.value?.querySelector<HTMLElement>('.player-page')?.focus({ preventScroll: true }))
    }
    if (!duration || !element.animate || (!start.width && !start.height)) {
      finish()
      return
    }
    // Animate the live stage's bounds; the canvas is never replaced or stretched.
    animation = element.animate(
      [frame(start, expanded ? '.25rem' : '0px'), frame(end, expanded ? '0px' : '.25rem')],
      { duration, easing: style.getPropertyValue('--motion-easing').trim() || 'ease', fill: 'both' },
    )
    animation.onfinish = finish
  },
  { flush: 'sync' },
)

function settle() {
  revision++
  animation?.cancel()
  animation = undefined
  moving.value = false
}

const reducedMotion = window.matchMedia?.('(prefers-reduced-motion: reduce)')
onMounted(() => {
  window.addEventListener('resize', settle)
  reducedMotion?.addEventListener('change', settle)
})
onBeforeUnmount(() => {
  bgNavIntent++
  settle()
  removeBack()
  window.removeEventListener('resize', settle)
  reducedMotion?.removeEventListener('change', settle)
})

defineExpose({
  togglePlayback: actions.togglePlayback,
  playNext: actions.playNext,
  playPrev: actions.playPrev,
  selectPart: handleSelectPart,
  selectSeasonEpisode: actions.selectSeasonEpisode,
  enqueueSeason: actions.enqueueSeason,
  selectQueueItem: actions.selectQueueItem,
  removeQueueItem: actions.removeQueueItem,
  moveQueueItem: actions.moveQueueItem,
  cyclePlayMode: actions.cyclePlayMode,
  toggleAutoNext: actions.toggleAutoNext,
  clearQueue: actions.clearQueue,
  toggleDanmaku: actions.toggleDanmaku,
  toggleSubtitles: actions.toggleSubtitles,
  toggleAudioFocus: actions.toggleAudioFocus,
  selectSleepPreset: actions.selectSleepPreset,
  fullscreen: actions.fullscreen,
  exitFullscreen: actions.exitFullscreen,
  toggleMiniMode: actions.toggleMiniMode,
  setNodes: actions.setNodes,
  getActiveNodes: actions.getActiveNodes,
})
</script>

<template>
  <div ref="slot" class="media-player-slot">
    <Teleport :to="teleportTarget" :disabled="teleportDisabled">
      <div
        ref="stage"
        class="media-player-stage"
        :class="{ expanded: vm.fullscreen || player.desktopMiniMode || moving, 'is-desktop-mini': player.desktopMiniMode, 'is-background': isBackground }"
      >
        <PlayerView
          v-if="vm.session"
          embedded
          :covered="isBackground"
          :background-hidden="isBackground"
          :command-palette-open="player.commandPaletteOpen"
          :poster-url="activePosterUrl"
          :session="vm.session"
          :epoch="vm.epoch"
          :fullscreen="vm.fullscreen"
          :desktop-mini="vm.desktopMiniMode"
          :desktop-mini-supported="vm.desktopMiniSupported"
          :plugin-detail="showPluginDetail"
          :output-generation="vm.outputGeneration"
          :video-width="vm.videoWidth"
          :video-height="vm.videoHeight"
          :video-qualities="vm.videoQualities"
          :audio-qualities="vm.audioQualities"
          :audio-quality="vm.audioQuality"
          :quality-pending="vm.qualityPending"
          :playback-buffering="vm.playbackBuffering"
          :wait-reason="vm.waitReason"
          :playback-error="vm.playbackError"
          :playback-failed="vm.playbackFailed"
          :desired-playing="vm.desiredPlaying"
          :volume="vm.volume"
          :volume-label="vm.volumeLabel"
          :rate="vm.rate"
          :boost-active="vm.boostActive"
          :videoshot="vm.videoshot"
          :aspect-ratio="vm.aspectRatio"
          :mirror-horizontal="vm.mirrorHorizontal"
          :audio-only="vm.audioOnly"
          :download-pending="vm.downloadPending"
          :download-candidates="vm.downloadCandidates"
          :download-feedback="vm.downloadFeedback"
          :playback-rates="vm.playbackRates"
          :playback-rate-label="vm.playbackRateLabel"
          :buffered-ms="vm.bufferedMs"
          :danmaku-items="vm.danmakuItems"
          :danmaku-count="vm.danmakuCount"
          :danmaku-settings="vm.danmakuSettings"
          :latest-sent-danmaku="vm.latestSentDanmaku"
          :danmaku-sending="vm.danmakuSending"
          :danmaku-error="vm.danmakuError"
          :danmaku-restore-draft="vm.danmakuRestoreDraft"
          :authenticated="authStore.status === 'authenticated'"
          :loop-a="vm.loopA"
          :loop-b="vm.loopB"
          :loop-count="vm.loopCount"
          :parts="vm.parts"
          :season="vm.season"
          :queue-items="vm.queueItems"
          :current-queue-index="vm.currentQueueIndex"
          :play-mode="vm.playMode"
          :auto-next="vm.autoNext"
          :auto-next-target="vm.autoNextTarget"
          :auto-next-seconds="vm.autoNextSeconds"
          :can-prev="vm.canPrev"
          :can-next="vm.canNext"
          :hud-toast="vm.hudToast"
          :active-plugin-count="vm.activePluginCount"
          :stream-info="vm.streamInfo"
          :active-plugin-names="vm.activePluginNames"
          :vocal-active="vm.vocalActive"
          :audio-focus-mode="vm.audioFocusMode"
          :show-danmaku="vm.showDanmaku"
          :show-subtitles="vm.showSubtitles"
          :show-video-chapters="vm.showVideoChapters"
          :chapters="vm.chapters"
          :has-local-lyrics="vm.hasLocalLyrics"
          :local-lyrics-error="vm.localLyricsError"
          :subtitle-tracks="vm.subtitleTracks"
          :subtitle-cues="vm.subtitleCues"
          :subtitle-active-track-id="vm.subtitleActiveTrackId"
          :subtitle-status="vm.subtitleStatus"
          :subtitle-cues-status="vm.subtitleCuesStatus"
          :subtitle-need-login="vm.subtitleNeedLogin"
          :subtitle-enabled="vm.subtitleEnabled"
          :subtitle-error="vm.subtitleError"
          :subtitle-secondary-track-id="vm.subtitleSecondaryTrackId"
          :subtitle-secondary-cues="vm.subtitleSecondaryCues"
          :subtitle-secondary-cues-status="vm.subtitleSecondaryCuesStatus"
          :subtitle-offset-ms="vm.subtitleOffsetMs"
          :active-cue-index="vm.activeCueIndex"
          :active-subtitle-text="vm.activeSubtitleText"
          :active-secondary-subtitle-text="vm.activeSecondarySubtitleText"
          :sleep-mode="vm.sleepMode"
          :sleep-preset="vm.sleepPreset"
          :sleep-formatted-remaining="vm.sleepFormattedRemaining"
          :sleep-fading="vm.sleepFading"
          :bookmarks="vm.bookmarks"
          :bookmarks-loading="vm.bookmarksLoading"
          :bookmark-saving="vm.bookmarkSaving"
          :bookmark-error="vm.bookmarkError"
          :enable-player-gestures="vm.enablePlayerGestures"
          :is-preview="vm.isPreview"
          @back="back"
          @retry="actions.retryPlayback"
          @toggle="actions.togglePlayback"
          @seek="actions.seek"
          @volume="actions.setVolume"
          @toggle-mute="actions.toggleMute"
          @adjust-volume="actions.adjustVolume"
          @rate="actions.setPlaybackRate"
          @boost="actions.setBoostRate"
          @request-videoshot="actions.requestVideoshot"
          @capture-screenshot="actions.captureScreenshot"
          @aspect-ratio="actions.setAspectRatio"
          @mirror-horizontal="actions.setMirrorHorizontal"
          @open-download-panel="actions.ensureDownloadsLoaded"
          @start-download="actions.startOfflineDownload"
          @start-batch-download="actions.startBatchOfflineDownload"
          @step-rate="actions.stepPlaybackRate"
          @quality="actions.changeQuality"
          @audio-quality="actions.changeAudioQuality"
          @fullscreen="actions.fullscreen"
          @toggle-mini-mode="actions.toggleMiniMode"
          @error="actions.report"
          @close-plugin="router.replace(entryPath())"
          @toggle-danmaku="actions.toggleDanmaku"
          @update-danmaku="actions.updateDanmaku"
          @send-danmaku="actions.sendDanmaku"
          @login="handleLogin"
          @set-loop-a="actions.setLoopA()"
          @set-loop-b="actions.setLoopB()"
          @clear-loop="actions.clearLoop"
          @nudge-loop-a="actions.nudgeLoopA"
          @nudge-loop-b="actions.nudgeLoopB"
          @select-part="handleSelectPart"
          @select-season-episode="actions.selectSeasonEpisode"
          @enqueue-season="actions.enqueueSeason"
          @select-queue-item="actions.selectQueueItem"
          @remove-queue-item="actions.removeQueueItem"
          @move-queue-item="actions.moveQueueItem"
          @cycle-play-mode="actions.cyclePlayMode"
          @toggle-auto-next="actions.toggleAutoNext"
          @clear-queue="actions.clearQueue"
          @next-track="actions.playNext"
          @prev-track="actions.playPrev"
          @toggle-audio-focus="actions.toggleAudioFocus"
          @set-audio-focus="actions.setAudioFocusMode"
          @toggle-subtitles="actions.toggleSubtitles"
          @select-subtitle-track="actions.selectSubtitleTrack"
          @select-secondary-subtitle-track="actions.selectSecondarySubtitleTrack"
          @step-subtitle-offset="actions.stepSubtitleOffset"
          @reset-subtitle-offset="actions.resetSubtitleOffset"
          @import-local-lyrics="actions.importLocalLyrics"
          @export-lrc="actions.exportLrc"
          @remove-local-lyrics="actions.removeLocalLyrics"
          @retry-subtitles="actions.retrySubtitles"
          @toggle-cue-loop="actions.toggleCueLoop"
          @toggle-chapter-loop="actions.toggleChapterLoop"
          @select-sleep-preset="actions.selectSleepPreset"
          @save-bookmark="actions.saveBookmark"
          @apply-bookmark="actions.applyBookmark"
          @remove-bookmark="actions.removeBookmark"
          @confirm-auto-next="actions.confirmAutoNext"
          @cancel-auto-next="actions.cancelAutoNext"
        >
          <template #plugins>
            <PlayerPluginList :entry-path="entryPath()" :nodes="vm.nodes" :apply-nodes="actions.setNodes" />
          </template>
          <template #plugin-detail>
            <PlaybackPluginDetail v-if="showPluginDetail" :key="String(route.params.pluginId)" />
          </template>
        </PlayerView>
      </div>
    </Teleport>
  </div>
</template>

<style scoped>
.media-player-slot { position: relative; width: 100%; aspect-ratio: 16/9; background: #000; border-radius: 0.25rem; }
.media-player-stage { position: absolute; inset: 0; width: 100%; height: 100%; overflow: clip; border-radius: 0.25rem; background: #000; color: #fff; }
.media-player-stage.expanded { position: fixed; inset: auto; top: 0; left: 0; width: 100vw; height: 100dvh; z-index: 1000; border-radius: 0; }
.media-player-stage.is-background { pointer-events: none; }
</style>
