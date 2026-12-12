<script setup lang="ts">
import { computed, onActivated, onDeactivated, toRef, watch } from 'vue'
import { onBeforeRouteLeave, useRoute, useRouter } from 'vue-router'
import { navigateBack } from '@/app/navigation/back'
import PageFrame from '@/components/app-shell/PageFrame.vue'
import MediaPlayer from '@/components/media/MediaPlayer.vue'
import VideoDetailView from '@/pages/video-detail/components/VideoDetailView.vue'
import { useVideoDetailPage } from '@/pages/video-detail/hooks/useVideoDetailPage'
import { useServices } from '@/services/context'
import { useMediaStore } from '@/stores/media'
import { usePlayerStore } from '@/stores/player'
import { useQueueStore } from '@/stores/queue'
import type { VideoCardModel } from '@/types/app'
import type { QueueItem } from '@/types/queue'

defineOptions({ name: 'VideoDetailPage' })
const props = defineProps<{ videoId: string }>()
const router = useRouter()
const route = useRoute()
const player = usePlayerStore()
const queueStore = useQueueStore()
const mediaStore = useMediaStore()
const videoId = toRef(props, 'videoId')
const preferredPartId = computed(() =>
  typeof route.query.part === 'string' && route.query.part.trim() ? route.query.part : null,
)
const wantFullscreen = computed(
  () => route.params.videoId === props.videoId && route.query.fs === '1',
)
const { vm, actions } = useVideoDetailPage(
  useServices(),
  videoId,
  (path) => {
    void router.push(path)
  },
  preferredPartId,
)

watch(
  videoId,
  () => {
    void actions.load()
  },
  { immediate: true },
)

onDeactivated(actions.deactivate)
onBeforeRouteLeave(actions.deactivate)

function autoplay() {
  if (route.meta.mediaEntry && route.params.videoId === props.videoId) void actions.autoplay()
}

watch(() => [vm.value.status, route.params.videoId], autoplay, { immediate: true })
onActivated(autoplay)

watch(preferredPartId, (nextPartId) => {
  if (!nextPartId || route.params.videoId !== props.videoId || vm.value.status !== 'ready') return
  if (!vm.value.parts.some((part) => part.partId === nextPartId)) return
  if (player.session?.videoId === props.videoId && player.session.partId === nextPartId) return
  void actions.play(nextPartId)
})

function clearFullscreenQuery() {
  if (route.params.videoId !== props.videoId || route.query.fs === undefined) return
  const nextQuery = { ...route.query }
  delete nextQuery.fs
  void router.replace({ path: route.path, query: nextQuery })
}

function openRelatedVideo(video: VideoCardModel) {
  void router.push(`/video/${encodeURIComponent(video.videoId)}`)
}

function openQueueItem(item: QueueItem, index: number) {
  if (index >= 0 && index < queueStore.items.length) {
    queueStore.currentIndex = index
  }
  if (item.videoId === props.videoId) {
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

function openSpace(mid: string) {
  if (!mid) return
  void router.push(`/space/${encodeURIComponent(mid)}`)
}
</script>

<template>
  <PageFrame wide :ready="vm.status !== 'loading'">
    <VideoDetailView
      :video-id="props.videoId"
      :status="vm.status"
      :preview="vm.preview"
      :play-pending="vm.playPending"
      :play-error="vm.playError"
      :favorite-pending="vm.favoritePending"
      :message="vm.message"
      :expanded="player.expanded"
      :detail="vm.detail"
      :favorite-dialog-open="vm.favoriteDialogOpen"
      :favorite-folders="vm.favoriteFolders"
      :selected-favorite-node-id="vm.selectedFavoriteNodeId"
      :already-favorite="vm.alreadyFavorite"
      :related="vm.related"
      :related-status="vm.relatedStatus"
      :resume-position-ms="vm.resumePositionMs"
      :resume-label="vm.resumeLabel"
      :active-part-id="vm.activePartId"
      @back="navigateBack(router)"
      @retry="actions.load"
      @retry-play="actions.retryAutoplay"
      @retry-related="actions.loadRelated"
      @play="actions.play"
      @open-favorite="actions.openFavorite"
      @close-favorite="actions.closeFavorite"
      @select-favorite-folder="actions.selectFavoriteFolder"
      @add-favorite="actions.addFavorite"
      @seek="actions.seekTo"
      @resume-watch="actions.resumeFromHistory"
      @dismiss-resume="actions.dismissResume"
      @open-video="openRelatedVideo"
      @open-queue-item="openQueueItem"
      @open-space="openSpace"
      @relation-change="actions.syncRelation"
    >
      <template v-if="vm.playbackStarted && player.session?.videoId === props.videoId" #player>
        <MediaPlayer
          :video-id="props.videoId"
          :poster-url="vm.detail?.coverUrl ?? vm.preview?.coverUrl"
          :parts="vm.parts"
          :next-related="vm.nextRelated"
          :auto-expand="wantFullscreen"
          @close="navigateBack(router)"
          @select-part="actions.play"
          @auto-expanded="clearFullscreenQuery"
        />
      </template>
    </VideoDetailView>
  </PageFrame>
</template>
