<script setup lang="ts">
import { computed, onActivated, onBeforeUnmount, onDeactivated, onUnmounted, ref, toRef, watch } from 'vue'
import { onBeforeRouteLeave, useRoute, useRouter } from 'vue-router'
import { navigateBack } from '@/app/navigation/back'
import PageFrame from '@/components/app-shell/PageFrame.vue'
import VideoDetailView from '@/pages/video-detail/components/VideoDetailView.vue'
import { useVideoDetailPage } from '@/pages/video-detail/hooks/useVideoDetailPage'
import { useServices } from '@/services/context'
import { useMediaStore } from '@/stores/media'
import { usePlayerStore } from '@/stores/player'
import { useQueueStore } from '@/stores/queue'
import { useSettingsStore } from '@/stores/settings'
import type { PgcSeasonRef, VideoCardModel, VideoSeasonEpisodeModel } from '@/types/app'
import type { QueueItem } from '@/types/queue'
import { parseTimestampSeconds } from '@/utils/bilibiliUrl'

defineOptions({ name: 'VideoDetailPage' })
const props = defineProps<{ videoId: string }>()
const router = useRouter()
const route = useRoute()
const player = usePlayerStore()
const queueStore = useQueueStore()
const mediaStore = useMediaStore()
const settingsStore = useSettingsStore()
const videoId = toRef(props, 'videoId')
const stageHost = ref<HTMLElement | null>(null)
const routeActive = ref(true)
const leavingDocked = ref(false)

const preferredPartId = computed(() =>
  typeof route.query.part === 'string' && route.query.part.trim() ? route.query.part : null,
)
const preferredPartNumber = computed<number | null>(() => {
  if (route.params.videoId !== props.videoId) return null
  const raw = Array.isArray(route.query.p) ? route.query.p[0] : route.query.p
  if (typeof raw !== 'string' || !raw.trim()) return null
  const parsed = Number.parseInt(raw.trim(), 10)
  return Number.isFinite(parsed) && parsed >= 1 ? parsed : null
})
const requestedStartMs = computed<number | null>(() => {
  if (route.params.videoId !== props.videoId) return null
  const raw = Array.isArray(route.query.t) ? route.query.t[0] : route.query.t
  if (typeof raw !== 'string' || !raw.trim()) return null
  const sec = parseTimestampSeconds(raw.trim())
  return sec !== null && sec > 0 ? sec * 1_000 : null
})
function parsePositiveIntQuery(raw: unknown): number | null {
  const single = Array.isArray(raw) ? raw[0] : raw
  if (typeof single !== 'string') return null
  const trimmed = single.trim()
  if (!/^[1-9]\d*$/.test(trimmed)) return null
  const parsed = Number(trimmed)
  return Number.isSafeInteger(parsed) && parsed > 0 ? parsed : null
}

const focusRpid = computed<number | null>(() => {
  if (route.params.videoId !== props.videoId) return null
  return parsePositiveIntQuery(route.query.rpid)
})
const focusRootRpid = computed<number | null>(() => {
  if (route.params.videoId !== props.videoId) return null
  return parsePositiveIntQuery(route.query.root)
})

function clearCommentFocusQuery() {
  if (route.params.videoId !== props.videoId) return
  if (route.query.rpid === undefined && route.query.root === undefined) return
  const nextQuery = { ...route.query }
  delete nextQuery.rpid
  delete nextQuery.root
  void router.replace({ path: route.path, query: nextQuery })
}

const wantFullscreen = computed(
  () => route.params.videoId === props.videoId && route.query.fs === '1',
)

function clearDeepLinkQuery() {
  if (route.params.videoId !== props.videoId) return
  if (route.query.p === undefined && route.query.t === undefined) return
  const nextQuery = { ...route.query }
  delete nextQuery.p
  delete nextQuery.t
  void router.replace({ path: route.path, query: nextQuery })
}

const { vm, actions } = useVideoDetailPage(
  useServices(),
  videoId,
  (path) => {
    void router.push(path)
  },
  preferredPartId,
  {
    preferredPartNumber,
    requestedStartMs,
    onDeepLinkConsumed: clearDeepLinkQuery,
  },
)

const isDocked = computed(
  () =>
    !!stageHost.value &&
    player.session?.videoId === props.videoId &&
    (leavingDocked.value ||
      (routeActive.value &&
        route.meta.mediaEntry === true &&
        route.params.videoId === props.videoId)),
)

let deferredDockRelease: { videoId: string; host: HTMLElement } | null = null

function releaseDockWhenDisconnected(targetVideoId: string, host: HTMLElement | null) {
  if (!host || !host.isConnected) {
    player.clearDockTarget(targetVideoId, host)
    return
  }

  const pageFrame = host.closest<HTMLElement>('.page-frame')
  const observeTarget = pageFrame?.parentElement ?? document.body
  let observer: MutationObserver | null = null
  let fallbackTimer: ReturnType<typeof setTimeout> | undefined

  const finish = () => {
    observer?.disconnect()
    observer = null
    if (fallbackTimer !== undefined) {
      clearTimeout(fallbackTimer)
      fallbackTimer = undefined
    }
    player.clearDockTarget(targetVideoId, host)
  }

  if (typeof MutationObserver !== 'undefined' && observeTarget) {
    observer = new MutationObserver(() => {
      if (!host.isConnected || player.dockHost !== host || player.dockVideoId !== targetVideoId) {
        finish()
      }
    })
    observer.observe(observeTarget, {
      childList: true,
      subtree: observeTarget === document.body,
    })
  }

  fallbackTimer = setTimeout(finish, 900)
}

function handleStageHostChange(el: HTMLElement | null) {
  if (leavingDocked.value && el === null) {
    return
  }
  if (stageHost.value && stageHost.value !== el) {
    player.clearDockTarget(props.videoId, stageHost.value)
  }
  stageHost.value = el
}

watch(
  [isDocked, stageHost, () => props.videoId] as const,
  ([docked, host, id], prev) => {
    if (prev && prev[2] && (prev[2] !== id || prev[1] !== host)) {
      player.clearDockTarget(prev[2], prev[1])
    }
    if (docked && host) {
      player.setDockTarget(id, host)
    } else {
      player.clearDockTarget(id, host)
    }
  },
  { immediate: true },
)

watch(
  () =>
    [
      player.session?.videoId,
      props.videoId,
      vm.value.detail?.coverUrl,
      vm.value.preview?.coverUrl,
      vm.value.parts,
      vm.value.nextRelated,
      vm.value.rawDetail,
    ] as const,
  ([sessionVideoId, id, detailCover, previewCover, parts, nextRelated, rawDetail]) => {
    if (sessionVideoId !== id) return
    player.setVideoContext({
      videoId: id,
      posterUrl: detailCover ?? previewCover ?? '',
      parts,
      nextRelated,
      detail: rawDetail,
    })
  },
  { immediate: true },
)

watch(
  videoId,
  () => {
    leavingDocked.value = false
    void actions.load()
  },
  { immediate: true },
)

function finalizeLeave() {
  leavingDocked.value = false
  routeActive.value = false
  player.clearDockTarget(props.videoId, stageHost.value)
  actions.deactivate()
  if (!settingsStore.enableMiniPlayer && player.session?.videoId === props.videoId) {
    player.replace(null)
  }
}

onDeactivated(finalizeLeave)
onBeforeRouteLeave((to) => {
  if (to.meta.mediaEntry === true && to.params.videoId === props.videoId) return
  const preserveDockForTransition =
    isDocked.value &&
    !player.expanded &&
    settingsStore.enableMiniPlayer &&
    !to.path.startsWith('/live/') &&
    to.path !== '/login'
  if (preserveDockForTransition) {
    // Keep the docked live surface & data-media-live="true" intact while Vue <Transition>
    // captures anchors and runs mediaTransition; finalizeLeave clears the dock once the
    // departing page actually deactivates or unmounts.
    actions.deactivate()
    leavingDocked.value = true
    routeActive.value = false
    return
  }
  finalizeLeave()
})
onBeforeUnmount(() => {
  if (leavingDocked.value && stageHost.value) {
    deferredDockRelease = { videoId: props.videoId, host: stageHost.value }
    return
  }
  finalizeLeave()
})
onUnmounted(() => {
  if (!deferredDockRelease) return
  const pending = deferredDockRelease
  deferredDockRelease = null
  leavingDocked.value = false
  releaseDockWhenDisconnected(pending.videoId, pending.host)
})

function autoplay() {
  if (routeActive.value && route.meta.mediaEntry && route.params.videoId === props.videoId) {
    void actions.autoplay()
  }
}

watch(() => [vm.value.status, route.params.videoId], autoplay, { immediate: true })
onActivated(() => {
  leavingDocked.value = false
  routeActive.value = true
  autoplay()
})

watch(preferredPartId, (nextPartId) => {
  if (!nextPartId || route.params.videoId !== props.videoId || vm.value.status !== 'ready') return
  if (!vm.value.parts.some((part) => part.partId === nextPartId)) return
  if (player.session?.videoId === props.videoId && player.session.partId === nextPartId) return
  void actions.play(nextPartId)
})

watch(
  () => [preferredPartNumber.value, requestedStartMs.value] as const,
  ([partNum, startMs]) => {
    if (partNum === null && startMs === null) return
    if (route.params.videoId !== props.videoId || vm.value.status !== 'ready') return
    if (!player.session || player.session.videoId !== props.videoId) return
    const parts = vm.value.parts
    if (!parts.length) return
    const targetPart =
      partNum !== null
        ? parts[Math.max(0, Math.min(parts.length - 1, partNum - 1))]
        : parts.find((part) => part.partId === player.session?.partId) ?? parts[0]
    if (!targetPart) return
    if (targetPart.partId !== player.session.partId) {
      void actions.play(targetPart.partId, startMs)
    } else if (startMs !== null) {
      void actions.seekTo(startMs)
    }
    clearDeepLinkQuery()
  },
)

function clearFullscreenQuery() {
  if (route.params.videoId !== props.videoId || route.query.fs === undefined) return
  const nextQuery = { ...route.query }
  delete nextQuery.fs
  void router.replace({ path: route.path, query: nextQuery })
}

watch(
  () => [wantFullscreen.value, player.session?.videoId === props.videoId] as const,
  ([want, matching]) => {
    if (want && matching) {
      player.requestAutoExpand()
    }
  },
  { immediate: true },
)

watch(
  () => [player.expanded, wantFullscreen.value] as const,
  ([expanded, want]) => {
    if (expanded && want) {
      clearFullscreenQuery()
    }
  },
  { immediate: true },
)

function openRelatedVideo(video: VideoCardModel) {
  void router.push(`/video/${encodeURIComponent(video.videoId)}`)
}

function openVideoRef(targetVideoId: string) {
  const id = targetVideoId.trim()
  if (!id || id.toLowerCase() === props.videoId.toLowerCase()) return
  void router.push(`/video/${encodeURIComponent(id)}`)
}

function openQueueItem(item: QueueItem, index: number) {
  if (index >= 0 && index < queueStore.items.length) {
    queueStore.currentIndex = index
  }
  const currentPgcId = vm.value.detail?.pgc?.epId ? `ep${vm.value.detail.pgc.epId}` : ''
  if (
    item.videoId.toLowerCase() === props.videoId.toLowerCase() ||
    (currentPgcId && item.videoId.toLowerCase() === currentPgcId.toLowerCase())
  ) {
    const targetPartId = item.partId || vm.value.detail?.parts[0]?.partId
    if (targetPartId) void actions.play(targetPartId)
    return
  }
  if (item.coverId) {
    mediaStore.remember({
      mediaKey: item.videoId,
      title: item.title,
      authorName: item.authorName,
      coverUrl: item.coverId,
    })
  }
  void router.push({
    path: `/video/${encodeURIComponent(item.videoId)}`,
    query: item.partId ? { part: item.partId } : undefined,
  })
}

function openSeasonEpisode(episode: VideoSeasonEpisodeModel) {
  if (episode.isPgc && episode.epId > 0) {
    const targetId = `ep${episode.epId}`
    const currentEpId = vm.value.detail?.pgc?.epId ?? null
    if (currentEpId === episode.epId || targetId.toLowerCase() === props.videoId.toLowerCase()) {
      if (episode.partId) void actions.play(episode.partId)
      return
    }
    if (episode.coverId) {
      mediaStore.remember({
        mediaKey: targetId,
        title: episode.title,
        authorName: vm.value.detail?.authorName ?? '',
        coverUrl: episode.coverId,
      })
    }
    void router.replace({
      path: `/video/${encodeURIComponent(targetId)}`,
    })
    return
  }
  if (episode.videoId === props.videoId) {
    if (episode.partId) void actions.play(episode.partId)
    return
  }
  if (episode.coverId) {
    mediaStore.remember({
      mediaKey: episode.videoId,
      title: episode.title,
      authorName: vm.value.detail?.authorName ?? '',
      coverUrl: episode.coverId,
    })
  }
  void router.push({
    path: `/video/${encodeURIComponent(episode.videoId)}`,
    query: episode.partId ? { part: episode.partId } : undefined,
  })
}

function openPgcSeason(season: PgcSeasonRef) {
  if (!season.seasonId) return
  const currentSeasonId = vm.value.detail?.pgc?.seasonId ?? null
  if (currentSeasonId === season.seasonId) return
  const targetId = `ss${season.seasonId}`
  if (targetId.toLowerCase() === props.videoId.toLowerCase()) return
  if (season.coverUrl || season.seasonTitle) {
    mediaStore.remember({
      mediaKey: targetId,
      title: season.seasonTitle,
      authorName: vm.value.detail?.authorName ?? '',
      coverUrl: season.coverUrl,
    })
  }
  void router.push({
    path: `/video/${encodeURIComponent(targetId)}`,
  })
}

function openSpace(mid: string) {
  if (!mid) return
  void router.push(`/space/${encodeURIComponent(mid)}`)
}

function openTagSearch(tagName: string) {
  const q = tagName.trim()
  if (!q) return
  void router.push({ path: '/search', query: { q } })
}
</script>

<template>
  <PageFrame wide :watch-page="true" :ready="vm.status !== 'loading'">
    <VideoDetailView
      :video-id="props.videoId"
      :status="vm.status"
      :preview="vm.preview"
      :play-pending="vm.playPending"
      :play-error="vm.playError"
      :play-error-kind="vm.playErrorKind"
      :play-error-retryable="vm.playErrorRetryable"
      :load-error-kind="vm.loadErrorKind"
      :favorite-pending="vm.favoritePending"
      :message="vm.message"
      :expanded="player.expanded"
      :docked="isDocked"
      :detail="vm.detail"
      :favorite-dialog-open="vm.favoriteDialogOpen"
      :favorite-folders="vm.favoriteFolders"
      :local-checked-ids="vm.localCheckedIds"
      :selected-favorite-node-id="vm.selectedFavoriteNodeId"
      :already-favorite="vm.alreadyFavorite"
      :related="vm.related"
      :related-status="vm.relatedStatus"
      :tags="vm.tags"
      :resume-position-ms="vm.resumePositionMs"
      :resume-label="vm.resumeLabel"
      :resume-toast="vm.resumeToast"
      :active-part-id="vm.activePartId"
      :focus-rpid="focusRpid"
      :focus-root-rpid="focusRootRpid"
      :ai-summary="vm.aiSummary"
      @back="navigateBack(router)"
      @retry="actions.load"
      @retry-play="actions.retryAutoplay"
      @retry-related="actions.loadRelated"
      @play="actions.play"
      @open-favorite="actions.openFavorite"
      @close-favorite="actions.closeFavorite"
      @save-local-favorites="actions.saveLocalFavorites"
      @cloud-favorite-changed="actions.handleCloudFavoriteChanged"
      @add-queue="actions.enqueueCurrentVideo"
      @stage-host-change="handleStageHostChange"
      @seek="actions.seekTo"
      @resume-watch="actions.resumeFromHistory"
      @dismiss-resume="actions.dismissResume"
      @open-video="openRelatedVideo"
      @open-video-ref="openVideoRef"
      @open-queue-item="openQueueItem"
      @select-season-episode="openSeasonEpisode"
      @select-pgc-season="openPgcSeason"
      @open-space="openSpace"
      @request-tags="actions.loadTags"
      @search-tag="openTagSearch"
      @relation-change="actions.syncRelation"
      @clear-focus-comment="clearCommentFocusQuery"
      @pgc-follow-change="actions.syncPgcFollow"
      @toggle-ai-summary="actions.toggleAiSummary"
      @retry-ai-summary="actions.retryAiSummary"
    />
  </PageFrame>
</template>
